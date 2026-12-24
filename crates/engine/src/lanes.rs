//! 연결 방식 — 사용자(쿠키 통·vu_id·데이터 행·준비 상태)와 연결(HTTP 클라이언트)을 나눈다.
//!
//! 「통로」는 클라이언트 하나다. 도착 하나가 통로를 빌려 사용자의 쿠키 통을 끼워 쓰고 돌려준다.
//! VU는 [`VuConn`] 하나를 쥔다. 반복마다 새 연결이면 통로도 VU도 클라이언트를 반복마다 새로
//! 만들고, 쿠키 통만 이어 간다.

use std::ops::Deref;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::HeaderValue;

use crate::conn_counter::ConnCounter;
use crate::error::Result;
use crate::executor::VuClient;
use crate::scenario::CookieJarMode;
use crate::setup_bundle::{SetCookie, SetupBundle};

/// HTTP 연결을 언제까지 쓰는지.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionMode {
    /// 열린 연결을 다음 요청에 이어 쓴다.
    #[default]
    Reuse,
    /// 반복마다 새 연결.
    PerIteration,
}

/// `Auto`면 `cookies`를 순서대로 `set_cookies`로 넣은 새 쿠키 통, `Off`면 `None`.
/// 읽을 수 없는 주소·헤더는 건너뛴다.
pub(crate) fn jar_with(cookie_mode: CookieJarMode, cookies: &[SetCookie]) -> Option<Arc<Jar>> {
    if let CookieJarMode::Off = cookie_mode {
        return None;
    }
    let jar = Arc::new(Jar::default());
    for c in cookies {
        let (Ok(url), Ok(value)) = (
            reqwest::Url::parse(&c.url),
            HeaderValue::from_bytes(&c.header),
        ) else {
            continue;
        };
        jar.set_cookies(&mut std::iter::once(&value), &url);
    }
    Some(jar)
}

/// run의 부하용 클라이언트를 만드는 설정.
#[derive(Debug, Clone)]
pub(crate) struct ClientSpec {
    pub cookie_mode: CookieJarMode,
    pub http_timeout: Duration,
    pub measure_phases: bool,
    pub connect_timeout: Option<Duration>,
    /// 이 설정으로 만든 클라이언트가 새로 맺은 연결을 기록하는 곳.
    pub counter: Arc<ConnCounter>,
}

impl ClientSpec {
    /// 사용자 한 명의 새 쿠키 통(벌이 있으면 그 쿠키를 담아). `Off`면 `None`.
    pub(crate) fn jar(&self, bundle: Option<&SetupBundle>) -> Option<Arc<Jar>> {
        jar_with(self.cookie_mode, bundle.map_or(&[], |b| &b.cookies))
    }

    pub(crate) fn build<C: CookieStore + 'static>(
        &self,
        provider: Option<Arc<C>>,
    ) -> Result<VuClient> {
        VuClient::with_provider(
            provider,
            self.http_timeout,
            self.measure_phases,
            self.connect_timeout,
            Some(self.counter.clone()),
        )
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 통로의 클라이언트에 달아 두고, 빌려 가는 사용자의 쿠키 통을 바꿔 끼운다.
pub(crate) struct LaneJar {
    jar: Mutex<Arc<Jar>>,
}

impl LaneJar {
    pub(crate) fn new(jar: Arc<Jar>) -> Self {
        Self {
            jar: Mutex::new(jar),
        }
    }

    pub(crate) fn set(&self, jar: Arc<Jar>) {
        *lock(&self.jar) = jar;
    }
}

impl CookieStore for LaneJar {
    fn set_cookies(
        &self,
        cookie_headers: &mut dyn Iterator<Item = &HeaderValue>,
        url: &reqwest::Url,
    ) {
        lock(&self.jar).set_cookies(cookie_headers, url);
    }

    fn cookies(&self, url: &reqwest::Url) -> Option<HeaderValue> {
        lock(&self.jar).cookies(url)
    }
}

/// 통로 하나: 클라이언트와 거기 달린 바꿔 끼우는 쿠키 자리(`Off`이거나 반복마다 새 연결이면 없음).
struct Channel {
    client: VuClient,
    jar: Option<Arc<LaneJar>>,
}

impl Channel {
    fn open(spec: &ClientSpec) -> Result<Self> {
        let jar = match spec.cookie_mode {
            CookieJarMode::Auto => Some(Arc::new(LaneJar::new(Arc::new(Jar::default())))),
            CookieJarMode::Off => None,
        };
        let client = spec.build(jar.clone())?;
        Ok(Self { client, jar })
    }
}

/// 쉬는 통로 보관. 가장 최근에 돌려받은 통로를 먼저 내준다. 반복마다 새 연결이면 보관하지 않는다.
pub(crate) struct LanePool {
    spec: ClientSpec,
    mode: ConnectionMode,
    idle: Mutex<Vec<Channel>>,
}

impl LanePool {
    /// 클라이언트를 만들 수 없는 설정이면 부하 전에 실패한다.
    pub(crate) fn new(spec: ClientSpec, mode: ConnectionMode) -> Result<Arc<Self>> {
        let first = Channel::open(&spec)?;
        let idle = match mode {
            ConnectionMode::Reuse => vec![first],
            ConnectionMode::PerIteration => Vec::new(),
        };
        Ok(Arc::new(Self {
            spec,
            mode,
            idle: Mutex::new(idle),
        }))
    }

    /// 이어 쓰기: 쉬는 통로를 꺼내고(없으면 새로 만든다) `jar`를 끼운다(`None`이면 빈 통).
    /// 반복마다 새 연결: `jar`를 단 새 클라이언트를 만든다.
    pub(crate) fn checkout(self: &Arc<Self>, jar: Option<&Arc<Jar>>) -> Result<Lane> {
        let channel = match self.mode {
            ConnectionMode::Reuse => {
                let idle = lock(&self.idle).pop();
                let channel = match idle {
                    Some(channel) => channel,
                    None => Channel::open(&self.spec)?,
                };
                if let Some(lane_jar) = &channel.jar {
                    lane_jar.set(jar.cloned().unwrap_or_default());
                }
                channel
            }
            ConnectionMode::PerIteration => Channel {
                client: self.spec.build(jar.cloned())?,
                jar: None,
            },
        };
        Ok(Lane {
            channel: Some(channel),
            pool: self.clone(),
        })
    }
}

/// 빌린 통로. 버려지면 보관소로 돌아간다(반복마다 새 연결이거나 패닉 중이면 통로를 버린다).
pub(crate) struct Lane {
    /// `drop`에서만 `None`이 된다.
    channel: Option<Channel>,
    pool: Arc<LanePool>,
}

impl Deref for Lane {
    type Target = VuClient;

    fn deref(&self) -> &VuClient {
        &self
            .channel
            .as_ref()
            .expect("channel held until drop")
            .client
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if std::thread::panicking() || self.pool.mode == ConnectionMode::PerIteration {
            return;
        }
        if let Some(channel) = self.channel.take() {
            lock(&self.pool.idle).push(channel);
        }
    }
}

/// VU 한 명의 연결. 쿠키 통은 run 내내 같고, 클라이언트의 수명은 [`ConnectionMode`]가 정한다.
pub(crate) struct VuConn {
    spec: ClientSpec,
    mode: ConnectionMode,
    jar: Option<Arc<Jar>>,
    client: Option<VuClient>,
    /// `client`를 `begin`이 내준 적이 있다.
    used: bool,
}

impl VuConn {
    /// 클라이언트를 만들 수 없는 설정이면 첫 반복 전에 실패한다.
    pub(crate) fn new(
        spec: ClientSpec,
        mode: ConnectionMode,
        jar: Option<Arc<Jar>>,
    ) -> Result<Self> {
        let client = spec.build(jar.clone())?;
        Ok(Self {
            spec,
            mode,
            jar,
            client: Some(client),
            used: false,
        })
    }

    /// 이번 반복이 쓸 클라이언트. 반복마다 새 연결이면 앞 반복에서 쓴 것은 버린다.
    pub(crate) fn begin(&mut self) -> Result<&VuClient> {
        if self.used && self.mode == ConnectionMode::PerIteration {
            self.client = None;
        }
        let client = match self.client.take() {
            Some(client) => client,
            None => self.spec.build(self.jar.clone())?,
        };
        self.used = true;
        Ok(self.client.insert(client))
    }

    /// 반복이 끝났다. 반복마다 새 연결이면 클라이언트를 버려 연결을 닫는다.
    pub(crate) fn end(&mut self) {
        if self.mode == ConnectionMode::PerIteration {
            self.client = None;
        }
    }
}

/// 도착 하나가 쥔 통로와 칸. 필드는 선언 순서로 버려지므로 통로가 먼저 돌아간다.
pub(crate) struct ArrivalGuard<S> {
    pub lane: Lane,
    _slot: S,
}

impl<S> ArrivalGuard<S> {
    pub(crate) fn new(lane: Lane, slot: S) -> Self {
        Self { lane, _slot: slot }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::executor::execute_step;
    use crate::template::TemplateContext;

    fn spec() -> ClientSpec {
        ClientSpec {
            cookie_mode: CookieJarMode::Auto,
            http_timeout: Duration::from_secs(1),
            measure_phases: false,
            connect_timeout: None,
            counter: Arc::new(ConnCounter::new(crate::run_clock::RunClock::default())),
        }
    }

    fn pool() -> Arc<LanePool> {
        LanePool::new(spec(), ConnectionMode::Reuse).unwrap()
    }

    fn idle_count(pool: &LanePool) -> usize {
        lock(&pool.idle).len()
    }

    fn lane_jar(lane: &Lane) -> Arc<LaneJar> {
        lane.channel.as_ref().unwrap().jar.clone().unwrap()
    }

    fn url() -> reqwest::Url {
        reqwest::Url::parse("http://example.test/").unwrap()
    }

    fn put(store: &impl CookieStore, cookie: &'static str) {
        let value = HeaderValue::from_static(cookie);
        store.set_cookies(&mut std::iter::once(&value), &url());
    }

    #[test]
    fn last_returned_lane_is_reused_first() {
        let pool = pool();
        let (jar_a, jar_b) = (Arc::new(Jar::default()), Arc::new(Jar::default()));
        let a = pool.checkout(Some(&jar_a)).unwrap();
        let b = pool.checkout(Some(&jar_b)).unwrap();
        let lane_b = lane_jar(&b);
        drop(a);
        drop(b);
        let next = pool.checkout(Some(&jar_a)).unwrap();
        assert!(Arc::ptr_eq(&lane_jar(&next), &lane_b));
    }

    #[test]
    fn lane_borrowed_without_a_jar_starts_with_no_cookies() {
        let pool = pool();
        let jar_a = Arc::new(Jar::default());
        let lane = pool.checkout(Some(&jar_a)).unwrap();
        put(&*lane_jar(&lane), "sid=a");
        drop(lane);

        let next = lane_jar(&pool.checkout(None).unwrap());
        assert_eq!(next.cookies(&url()), None);
        put(&*next, "other=b");
        assert_eq!(jar_a.cookies(&url()).unwrap(), "sid=a");
    }

    #[test]
    fn lane_jar_reads_and_writes_only_the_current_jar() {
        let (a, b) = (Arc::new(Jar::default()), Arc::new(Jar::default()));
        let lane_jar = LaneJar::new(a.clone());
        put(&lane_jar, "sid=a");
        assert_eq!(lane_jar.cookies(&url()).unwrap(), "sid=a");

        lane_jar.set(b.clone());
        assert!(lane_jar.cookies(&url()).is_none());
        put(&lane_jar, "other=b");
        assert_eq!(b.cookies(&url()).unwrap(), "other=b");
        assert_eq!(a.cookies(&url()).unwrap(), "sid=a");
    }

    #[tokio::test]
    async fn panicked_task_drops_its_lane() {
        let pool = pool();
        let lane = pool.checkout(None).unwrap();
        assert_eq!(idle_count(&pool), 0);
        let task = tokio::spawn(async move {
            let _lane = lane;
            panic!("boom");
        });
        assert!(task.await.unwrap_err().is_panic());
        assert_eq!(idle_count(&pool), 0);
    }

    #[test]
    fn arrival_guard_returns_lane_before_slot() {
        struct Probe {
            pool: Arc<LanePool>,
            idle_at_drop: Arc<Mutex<Option<usize>>>,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                *lock(&self.idle_at_drop) = Some(idle_count(&self.pool));
            }
        }
        let pool = pool();
        let idle_at_drop = Arc::new(Mutex::new(None));
        let probe = Probe {
            pool: pool.clone(),
            idle_at_drop: idle_at_drop.clone(),
        };
        drop(ArrivalGuard::new(pool.checkout(None).unwrap(), probe));
        assert_eq!(*lock(&idle_at_drop), Some(1));
    }

    /// 요청이 온 연결 번호(받은 순서)를 차례로 적는 keep-alive 수신기.
    async fn receiver() -> (crate::scenario::HttpStep, Arc<Mutex<Vec<u32>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let conns = Arc::new(Mutex::new(Vec::new()));
        let log = conns.clone();
        tokio::spawn(async move {
            for conn in 0.. {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let log = log.clone();
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut chunk = [0u8; 1024];
                    while let Ok(n @ 1..) = sock.read(&mut chunk).await {
                        head.extend_from_slice(&chunk[..n]);
                        if !head.ends_with(b"\r\n\r\n") {
                            continue;
                        }
                        head.clear();
                        lock(&log).push(conn);
                        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
                        if sock.write_all(ok).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        let step = serde_yaml::from_str(&format!(
            "id: 01HX0000000000000000000001\nname: x\nrequest:\n  method: GET\n  url: \"http://{addr}/\"\n"
        ))
        .unwrap();
        (step, conns)
    }

    async fn send(client: &VuClient, step: &crate::scenario::HttpStep) {
        let (vars, env) = (BTreeMap::new(), BTreeMap::new());
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let outcome = execute_step(client, step, &ctx).await.unwrap();
        assert_eq!(outcome.status, 200);
    }

    #[tokio::test]
    async fn per_iteration_vu_conn_replaces_only_a_used_client() {
        let (step, conns) = receiver().await;
        let mut conn = VuConn::new(spec(), ConnectionMode::PerIteration, None).unwrap();
        // `new`가 만든 클라이언트로 연결을 열어 둔다.
        send(conn.client.as_ref().unwrap(), &step).await;
        send(conn.begin().unwrap(), &step).await;
        assert_eq!(*lock(&conns), [0, 0], "첫 begin은 그 클라이언트를 준다");
        // `end` 없이 다시 `begin`.
        send(conn.begin().unwrap(), &step).await;
        assert_eq!(*lock(&conns), [0, 0, 1]);
        conn.end();
        send(conn.begin().unwrap(), &step).await;
        assert_eq!(*lock(&conns), [0, 0, 1, 2]);
    }

    #[tokio::test]
    async fn reuse_vu_conn_keeps_its_client() {
        let (step, conns) = receiver().await;
        let mut conn = VuConn::new(spec(), ConnectionMode::Reuse, None).unwrap();
        send(conn.begin().unwrap(), &step).await;
        conn.end();
        send(conn.begin().unwrap(), &step).await;
        send(conn.begin().unwrap(), &step).await;
        assert_eq!(*lock(&conns), [0, 0, 0]);
    }
}
