//! 새로 맺은 연결을 초마다 센다. reqwest 연결기에 `tower::Layer`를 더해, 연결이 맺어질 때마다
//! (DNS+TCP+TLS 성공) 그 초에 1을 더한다. 주기 flusher가 끝난 초만, 최종 flush가 나머지를 꺼낸다.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use tower::{Layer, Service};

use crate::run_clock::RunClock;
use crate::runner::ConnectionSecond;

/// run 하나의 새 연결 수. run의 부하용 클라이언트가 모두 이 하나에 기록한다.
#[derive(Debug)]
pub(crate) struct ConnCounter {
    seconds: Mutex<BTreeMap<i64, u64>>,
    clock: RunClock,
}

impl ConnCounter {
    pub(crate) fn new(clock: RunClock) -> Self {
        Self {
            seconds: Mutex::new(BTreeMap::new()),
            clock,
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<i64, u64>> {
        self.seconds.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 지금 초는 잠금 안에서 읽는다 — 이미 내보낸 초에 더하지 않기 위해서다.
    pub(crate) fn record(&self) {
        let mut seconds = self.lock();
        *seconds.entry(self.clock.now_s()).or_insert(0) += 1;
    }

    /// `ts < now_s`인 초만 꺼낸다.
    pub(crate) fn drain_completed(&self, now_s: i64) -> Vec<ConnectionSecond> {
        let done = {
            let mut seconds = self.lock();
            let rest = seconds.split_off(&now_s);
            std::mem::replace(&mut *seconds, rest)
        };
        rows(done)
    }

    pub(crate) fn drain_all(&self) -> Vec<ConnectionSecond> {
        let done = std::mem::take(&mut *self.lock());
        rows(done)
    }
}

fn rows(seconds: BTreeMap<i64, u64>) -> Vec<ConnectionSecond> {
    seconds
        .into_iter()
        .map(|(ts_second, opened)| ConnectionSecond { ts_second, opened })
        .collect()
}

#[derive(Clone)]
struct CountingConnectorLayer {
    counter: Arc<ConnCounter>,
}

impl<S> Layer<S> for CountingConnectorLayer {
    type Service = CountingConnector<S>;
    fn layer(&self, inner: S) -> Self::Service {
        CountingConnector {
            inner,
            counter: self.counter.clone(),
        }
    }
}

/// reqwest의 연결기 타입(crate-private)을 이름 짓지 않고 감싼다.
#[derive(Clone)]
struct CountingConnector<S> {
    inner: S,
    counter: Arc<ConnCounter>,
}

impl<S, Req> Service<Req> for CountingConnector<S>
where
    S: Service<Req>,
    S::Future: Send + 'static,
    S::Response: Send,
    S::Error: Send,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let fut = self.inner.call(req);
        let counter = self.counter.clone();
        Box::pin(async move {
            let out = fut.await;
            if out.is_ok() {
                counter.record();
            }
            out
        })
    }
}

/// `builder`의 연결기에 `counter`로 세는 층을 더한다.
pub(crate) fn install(
    builder: reqwest::ClientBuilder,
    counter: Arc<ConnCounter>,
) -> reqwest::ClientBuilder {
    builder.connector_layer(CountingConnectorLayer { counter })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ts_second: i64, opened: u64) -> ConnectionSecond {
        ConnectionSecond { ts_second, opened }
    }

    impl ConnCounter {
        fn record_at(&self, ts: i64) {
            *self.lock().entry(ts).or_insert(0) += 1;
        }
    }

    #[test]
    fn drain_completed_keeps_the_current_second() {
        let c = ConnCounter::new(RunClock::default());
        c.record_at(10);
        c.record_at(10);
        c.record_at(11);
        assert_eq!(c.drain_completed(11), vec![row(10, 2)]);
        assert_eq!(c.drain_all(), vec![row(11, 1)]);
        assert_eq!(c.drain_all(), vec![]);
    }
}
