//! 준비 결과 벌을 부하기에 나눠 보낸다(spec D6): 몫 계산, 묶음 만들기, 보내기.
//!
//! 벌에는 추출한 값과 쿠키가 들어 있다. prost 타입은 `Debug`가 값을 다 찍으므로 이 모듈은
//! 메시지를 로그에 싣지 않는다 — 로그에는 run id와 개수만 나온다.
use std::sync::Arc;
use std::time::Duration;

use handicap_engine::SetupBundle;
use handicap_proto::v1 as pb;
use pb::ServerMessage;
use pb::server_message::Payload as ServerPayload;
use prost::Message;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::grpc::coordinator::WorkerTx;

/// 묶음 하나의 인코딩 크기 상한. tonic이 받는 메시지는 기본 4 MiB까지다.
pub const SETUP_BATCH_MAX_BYTES: usize = 1 << 20;

/// 다음 묶음을 만들어도 되는, 줄에 남은 메시지 수의 최댓값.
const QUEUE_LEFT_MAX: usize = 1;
/// 줄이 비기를 기다리는 동안 다시 보는 간격.
const QUEUE_POLL: Duration = Duration::from_millis(5);

/// 벌 `k`개 중 이 부하기의 몫: (첫 벌 번호, 벌 수). `i`번째 슬롯은 받은 목록의
/// `i mod 벌 수`번째를 쓰고, 그것은 전역 슬롯 `vu_offset + i`의 벌 `(vu_offset + i) mod k`다.
pub fn bundle_share(k: u32, vu_offset: u32, vu_count: u32) -> (u32, u32) {
    (vu_offset.checked_rem(k).unwrap_or(0), vu_count.min(k))
}

/// 부하기 하나에 보낼 벌: `first`번부터 돌아가며 `count`개. 벌은 나눠 가리키기만 한다.
pub struct SetupSend {
    pub bundles: Arc<[Arc<SetupBundle>]>,
    pub first: u32,
    pub count: u32,
    /// run이 끝나면 켜지는 토큰 — 읽지 않는 부하기를 기다리던 보내기를 끝낸다.
    pub done: CancellationToken,
}

impl SetupSend {
    /// 인코딩 크기가 `max_bytes`를 넘기 직전에 끊은 묶음들. `next()`마다 하나만 만든다.
    /// 벌 하나가 상한보다 크면 혼자 한 묶음이 된다.
    pub fn batches<'a>(
        &'a self,
        run_id: &'a str,
        max_bytes: usize,
    ) -> impl Iterator<Item = pb::SetupBundleBatch> + 'a {
        let mut order = self
            .bundles
            .iter()
            .cycle()
            .skip(self.first as usize)
            .take(self.count as usize)
            .peekable();
        std::iter::from_fn(move || {
            order.peek()?;
            let mut batch = pb::SetupBundleBatch {
                run_id: run_id.to_string(),
                bundles: Vec::new(),
            };
            let mut size = batch.encoded_len();
            while let Some(next) = order.peek() {
                let empty = batch.bundles.is_empty();
                // `byte_len`은 인코딩 크기를 넘지 않는다 — 확실히 넘칠 벌은 복사하지 않는다.
                if !empty && size + next.byte_len() > max_bytes {
                    break;
                }
                let bundle = to_proto(next);
                let len = bundle.encoded_len();
                // 칸 번호 1바이트 + 길이 + 내용.
                let added = 1 + prost::length_delimiter_len(len) + len;
                if !empty && size + added > max_bytes {
                    break;
                }
                size += added;
                batch.bundles.push(bundle);
                order.next();
            }
            Some(batch)
        })
    }
}

fn to_proto(b: &SetupBundle) -> pb::SetupBundle {
    pb::SetupBundle {
        values: b
            .values
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        cookies: b
            .cookies
            .iter()
            .map(|c| pb::SetCookie {
                url: c.url.clone(),
                header: c.header.clone(),
            })
            .collect(),
    }
}

/// 다 보내지 못하고 멈춘 까닭.
enum Stop {
    WorkerLeft,
    RunEnded,
}

/// 부하기가 줄을 `QUEUE_LEFT_MAX`개까지 비울 때까지 기다린다. 줄이 닫히거나 run이 끝나면
/// 멈춘다.
async fn wait_for_room(tx: &WorkerTx, done: &CancellationToken) -> Result<(), Stop> {
    loop {
        if tx.is_closed() {
            return Err(Stop::WorkerLeft);
        }
        if done.is_cancelled() {
            return Err(Stop::RunEnded);
        }
        if tx.max_capacity() - tx.capacity() <= QUEUE_LEFT_MAX {
            return Ok(());
        }
        tokio::select! {
            _ = done.cancelled() => {}
            _ = tokio::time::sleep(QUEUE_POLL) => {}
        }
    }
}

/// 벌을 묶음으로 나눠 보낸다. 다 보냈으면 `true`, 부하기가 떠났거나 run이 끝났으면 `false`.
///
/// 줄에 메시지가 하나 이하일 때만 다음 묶음을 만들어 넣으므로, 넣은 직후에도 줄에는 많아야
/// 둘이다. 부하기가 느려도 묶음이 쌓이지 않고, 남은 칸으로 중단 메시지가 바로 들어간다.
pub(crate) async fn stream_setup_bundles(tx: &WorkerTx, run_id: &str, send: &SetupSend) -> bool {
    let total = send.count as usize;
    let mut sent = 0;
    let mut stop = None;
    let mut batches = send.batches(run_id, SETUP_BATCH_MAX_BYTES);
    while sent < total {
        if let Err(why) = wait_for_room(tx, &send.done).await {
            stop = Some(why);
            break;
        }
        let Some(batch) = batches.next() else { break };
        let n = batch.bundles.len();
        let msg = ServerMessage {
            payload: Some(ServerPayload::SetupBundleBatch(batch)),
        };
        if tx.send(Ok(msg)).await.is_err() {
            stop = Some(Stop::WorkerLeft);
            break;
        }
        sent += n;
    }
    match stop {
        None => {}
        Some(Stop::WorkerLeft) => {
            warn!(
                run_id,
                sent, total, "worker disconnected during setup bundle stream"
            );
            return false;
        }
        Some(Stop::RunEnded) => {
            warn!(
                run_id,
                sent, total, "run ended before all setup bundles were sent"
            );
            return false;
        }
    }
    info!(
        run_id,
        bundles_sent = sent,
        "setup bundles streamed to worker"
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use handicap_engine::SetCookie;
    use std::collections::BTreeMap;

    fn bundle(name: &str, value: String) -> Arc<SetupBundle> {
        Arc::new(SetupBundle {
            values: Arc::new(BTreeMap::from([(name.to_string(), value)])),
            cookies: vec![],
        })
    }

    /// 값이 자기 번호인 벌 `k`개.
    fn numbered(k: u32) -> Arc<[Arc<SetupBundle>]> {
        (0..k).map(|i| bundle("n", i.to_string())).collect()
    }

    fn send_all(bundles: Arc<[Arc<SetupBundle>]>) -> SetupSend {
        let count = bundles.len() as u32;
        SetupSend {
            bundles,
            first: 0,
            count,
            done: CancellationToken::new(),
        }
    }

    fn numbers(batches: &[pb::SetupBundleBatch]) -> Vec<u32> {
        batches
            .iter()
            .flat_map(|b| b.bundles.iter())
            .map(|b| b.values["n"].parse().unwrap())
            .collect()
    }

    #[test]
    fn every_global_slot_gets_g_mod_k() {
        for k in 1..=7u32 {
            let bundles = numbered(k);
            for shares in [vec![3u32, 1, 5], vec![10], vec![2, 2, 2, 2]] {
                let mut vu_offset = 0;
                for vu_count in &shares {
                    let (first, count) = bundle_share(k, vu_offset, *vu_count);
                    let send = SetupSend {
                        bundles: bundles.clone(),
                        first,
                        count,
                        done: CancellationToken::new(),
                    };
                    let got: Vec<_> = send.batches("r", SETUP_BATCH_MAX_BYTES).collect();
                    let got = numbers(&got);
                    let m = got.len() as u32;
                    assert_eq!(m, k.min(*vu_count), "k={k} shares={shares:?}");
                    for i in 0..*vu_count {
                        assert_eq!(
                            got[(i % m) as usize],
                            (vu_offset + i) % k,
                            "k={k} shares={shares:?} vu_offset={vu_offset} i={i}"
                        );
                    }
                    vu_offset += vu_count;
                }
            }
        }
    }

    #[test]
    fn batches_stay_under_limit() {
        // 600 KB 벌 다섯: 둘이면 1 MiB를 넘으므로 하나씩 간다.
        let big: Arc<[Arc<SetupBundle>]> =
            (0..5).map(|_| bundle("v", "x".repeat(600_000))).collect();
        let got: Vec<_> = send_all(big).batches("r", SETUP_BATCH_MAX_BYTES).collect();
        assert_eq!(got.len(), 5);
        for b in &got {
            assert_eq!(b.run_id, "r");
            assert!(b.encoded_len() < 4 << 20, "{}", b.encoded_len());
        }

        // 작은 벌 1,000개: 묶음마다 상한 이하이고, 다음 벌을 넣었다면 넘었으며, 순서가 그대로다.
        let max = 300;
        let got: Vec<_> = send_all(numbered(1_000)).batches("run-id", max).collect();
        assert!(got.len() > 1);
        for (i, b) in got.iter().enumerate() {
            assert!(b.encoded_len() <= max, "batch {i}: {}", b.encoded_len());
            if let Some(next) = got.get(i + 1) {
                let mut more = b.clone();
                more.bundles.push(next.bundles[0].clone());
                assert!(more.encoded_len() > max, "batch {i} was cut early");
            }
        }
        assert_eq!(numbers(&got), (0..1_000).collect::<Vec<_>>());

        // 상한보다 큰 벌은 혼자 한 묶음이다.
        let mixed: Arc<[Arc<SetupBundle>]> = [
            bundle("v", "a".into()),
            bundle("v", "b".repeat(max * 2)),
            bundle("v", "c".into()),
        ]
        .into();
        let got: Vec<_> = send_all(mixed).batches("r", max).collect();
        let sizes: Vec<usize> = got.iter().map(|b| b.bundles.len()).collect();
        assert_eq!(sizes, [1, 1, 1]);
    }

    #[test]
    fn batches_carry_values_and_cookies() {
        let b = Arc::new(SetupBundle {
            values: Arc::new(BTreeMap::from([
                ("token".to_string(), "t".to_string()),
                ("empty".to_string(), String::new()),
            ])),
            cookies: vec![
                SetCookie {
                    url: "http://h/a".into(),
                    header: b"a=1".to_vec(),
                },
                SetCookie {
                    url: "http://h/b".into(),
                    header: vec![b'b', b'=', 0xff],
                },
            ],
        });
        let got: Vec<_> = send_all([b].into())
            .batches("r", SETUP_BATCH_MAX_BYTES)
            .collect();
        let one = &got[0].bundles[0];
        assert_eq!(one.values.len(), 2);
        assert_eq!(one.values["token"], "t");
        assert_eq!(one.values["empty"], "");
        let cookies: Vec<(&str, &[u8])> = one
            .cookies
            .iter()
            .map(|c| (c.url.as_str(), c.header.as_slice()))
            .collect();
        assert_eq!(
            cookies,
            [
                ("http://h/a", b"a=1".as_slice()),
                ("http://h/b", [b'b', b'=', 0xff].as_slice())
            ]
        );
    }

    type Rx = tokio::sync::mpsc::Receiver<Result<ServerMessage, tonic::Status>>;

    /// 1 MiB 벌 하나를 `n`번 가리키는 보내기와 32칸 줄. 묶음마다 벌 하나가 든다.
    fn one_mib_each(n: u32) -> (SetupSend, WorkerTx, Rx) {
        let one = bundle("v", "x".repeat(1 << 20));
        let send = send_all((0..n).map(|_| one.clone()).collect());
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        (send, tx, rx)
    }

    /// 받는 쪽이 느려도 줄에는 메시지가 둘을 넘지 않고, 벌은 모두 간다.
    #[tokio::test]
    async fn slow_worker_does_not_pile_up_batches() {
        let (send, tx, mut rx) = one_mib_each(8);
        let sender = tokio::spawn(async move { stream_setup_bundles(&tx, "r", &send).await });
        let mut got = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(rx.len() <= 2, "queued: {}", rx.len());
            let Some(m) = rx.recv().await else { break };
            let Some(ServerPayload::SetupBundleBatch(b)) = m.unwrap().payload else {
                panic!("expected SetupBundleBatch");
            };
            got += b.bundles.len();
        }
        assert_eq!(got, 8);
        assert!(sender.await.unwrap());
    }

    /// 벌을 보내는 동안 부하기가 읽지 않아도 같은 줄에 중단 메시지가 들어간다. 벌 40개는 32칸
    /// 줄을 채우고도 남으므로, 기다리지 않고 넣는 구현이면 중단이 막힌다.
    #[tokio::test]
    async fn abort_is_not_blocked_by_bundle_queue() {
        let (send, tx, rx) = one_mib_each(40);
        let bundle_tx = tx.clone();
        let sender =
            tokio::spawn(async move { stream_setup_bundles(&bundle_tx, "r", &send).await });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while rx.len() < 2 {
            assert!(tokio::time::Instant::now() < deadline, "no batch queued");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let abort = ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "r".into(),
                reason: "x".into(),
            })),
        };
        tokio::time::timeout(Duration::from_secs(1), tx.send(Ok(abort)))
            .await
            .expect("abort blocked behind bundles")
            .unwrap();
        // 부하기가 떠나면 기다리던 보내기가 실패로 끝난다.
        drop(rx);
        let ok = tokio::time::timeout(Duration::from_secs(10), sender)
            .await
            .expect("sender still waiting on a closed stream")
            .unwrap();
        assert!(!ok);
    }

    /// 스트림은 열려 있지만 읽지 않는 부하기를 기다리던 보내기는 run이 끝나면 끝난다.
    #[tokio::test]
    async fn run_end_stops_waiting_for_a_worker_that_does_not_read() {
        let (send, tx, rx) = one_mib_each(8);
        let done = send.done.clone();
        let sender = tokio::spawn(async move { stream_setup_bundles(&tx, "r", &send).await });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while rx.len() < 2 {
            assert!(tokio::time::Instant::now() < deadline, "no batch queued");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        done.cancel();
        let ok = tokio::time::timeout(Duration::from_secs(10), sender)
            .await
            .expect("sender still waiting after the run ended")
            .unwrap();
        assert!(!ok);
        assert_eq!(rx.len(), 2);
    }
}
