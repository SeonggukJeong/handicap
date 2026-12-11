//! 부하기 상태 메시지(`WorkerHealth`) 받기 — 구성원 확인·값 걸러내기·두 표에 쓰기.
//! 지표 묶음 경로(`ingest_and_forward`)를 지나지 않는다: `first_load`·계단 감시·
//! `last_metric_ts`에 닿지 않는다.

use tracing::{debug, warn};

use handicap_proto::v1 as pb;

use super::{CoordinatorState, plausible_second};
use crate::store::worker_health::{HealthSecondRow, insert_health_seconds, set_worker_host};

/// 호스트 이름 최대 글자 수(`char` 단위).
const HOSTNAME_MAX_CHARS: usize = 255;

impl CoordinatorState {
    /// run이 메모리 표에 없거나 그 부하기가 `workers`에 없으면 `None`. 있으면 `Some(first)`:
    /// 그 부하기의 `health_seen`이 거짓이었으면 참으로 바꾸고 `true`, 이미 참이면 `false`.
    /// `first_load`·`monitor`는 만지지 않는다. 락은 이 함수 안에서 풀린다.
    pub(super) async fn note_health_sender(&self, run_id: &str, worker_id: &str) -> Option<bool> {
        let mut g = self.runs.lock().await;
        let entry = g.get_mut(run_id)?.workers.get_mut(worker_id)?;
        let first = !entry.health_seen;
        entry.health_seen = true;
        Some(first)
    }
}

fn cut_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn clamp_u64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn health_row(worker_id: &str, s: &pb::WorkerHealthSecond) -> HealthSecondRow {
    HealthSecondRow {
        worker_id: worker_id.to_string(),
        ts_second: s.ts_second,
        delay_max_us: clamp_u64(s.delay_max_us),
        proc_cpu_permille: s.proc_cpu_permille.map(i64::from),
        sys_cpu_permille: s.sys_cpu_permille.map(i64::from),
        proc_mem_bytes: s.proc_mem_bytes.map(clamp_u64),
        used_mem_bytes: s.used_mem_bytes.map(clamp_u64),
        swap_used_bytes: s.swap_used_bytes.map(clamp_u64),
    }
}

/// 구성원이 보낸 상태 메시지를 저장한다. 두 쓰기의 실패는 `warn!`만 — run을 막지 않는다.
pub(crate) async fn ingest_health(state: &CoordinatorState, h: pb::WorkerHealth) {
    let Some(first) = state.note_health_sender(&h.run_id, &h.worker_id).await else {
        debug!(run_id = %h.run_id, worker_id = %h.worker_id, "dropping health: not a member of a live run");
        return;
    };
    if first {
        if let Err(e) = set_worker_host(
            &state.db,
            &h.run_id,
            &h.worker_id,
            &cut_chars(&h.hostname, HOSTNAME_MAX_CHARS),
            i64::from(h.cpu_count),
            clamp_u64(h.total_mem_bytes),
        )
        .await
        {
            warn!(run_id = %h.run_id, worker_id = %h.worker_id, error = %e, "worker host write failed");
        }
    }
    let now_s = crate::store::now_ms() / 1000;
    let rows: Vec<HealthSecondRow> = h
        .seconds
        .iter()
        .filter(|s| plausible_second(s.ts_second, now_s))
        .map(|s| health_row(&h.worker_id, s))
        .collect();
    if let Err(e) = insert_health_seconds(&state.db, &h.run_id, &h.worker_id, &rows).await {
        warn!(run_id = %h.run_id, worker_id = %h.worker_id, error = %e, "health seconds write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grpc::coordinator::RegisterOutcome;
    use crate::store::worker_health::{health_seconds, run_workers};
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(3600);

    fn now_s() -> i64 {
        crate::store::now_ms() / 1000
    }

    fn second(ts: i64) -> pb::WorkerHealthSecond {
        pb::WorkerHealthSecond {
            ts_second: ts,
            delay_max_us: 10,
            proc_cpu_permille: Some(100),
            sys_cpu_permille: Some(200),
            proc_mem_bytes: Some(300),
            used_mem_bytes: Some(400),
            swap_used_bytes: Some(500),
        }
    }

    fn health(worker: &str, run: &str, seconds: Vec<pb::WorkerHealthSecond>) -> pb::WorkerHealth {
        pb::WorkerHealth {
            run_id: run.into(),
            worker_id: worker.into(),
            hostname: "host-a".into(),
            cpu_count: 8,
            total_mem_bytes: 16_000,
            seconds,
        }
    }

    /// 구성원 `w1`·`w2`가 등록된 run과 그 상태.
    async fn member_run() -> (CoordinatorState, crate::store::Db, String) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db.clone());
        let run_id = "run-health".to_string();
        st.enqueue(
            run_id.clone(),
            crate::grpc::coordinator::tests::base_assignment(),
            2,
            4,
            None,
            LONG,
            LONG,
        )
        .await;
        for w in ["w1", "w2"] {
            let (tx, _rx) = tokio::sync::mpsc::channel(8);
            assert!(matches!(
                st.register(&run_id, w, tx).await,
                RegisterOutcome::Assigned { .. }
            ));
            st.note_run_member(&run_id, w, true).await;
        }
        (st, db, run_id)
    }

    #[tokio::test]
    async fn member_health_is_stored() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        let mut none_second = second(t + 1);
        none_second.proc_cpu_permille = None;
        none_second.sys_cpu_permille = None;
        none_second.proc_mem_bytes = None;
        none_second.used_mem_bytes = None;
        none_second.swap_used_bytes = None;
        ingest_health(&st, health("w1", &run, vec![second(t), none_second])).await;
        let rows = health_seconds(&db, &run).await.unwrap();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].proc_cpu_permille, Some(100));
        assert_eq!(rows[0].swap_used_bytes, Some(500));
        assert_eq!(rows[1].proc_cpu_permille, None);
        assert_eq!(rows[1].sys_cpu_permille, None);
        assert_eq!(rows[1].proc_mem_bytes, None);
        assert_eq!(rows[1].used_mem_bytes, None);
        assert_eq!(rows[1].swap_used_bytes, None);
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname.as_deref(), Some("host-a"));
        assert_eq!(w1.cpu_count, Some(8));
        assert_eq!(w1.total_mem_bytes, Some(16_000));
    }

    #[tokio::test]
    async fn host_written_once() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_health(&st, health("w1", &run, vec![second(t)])).await;
        let mut again = health("w1", &run, vec![second(t + 1)]);
        again.hostname = "host-b".into();
        again.cpu_count = 2;
        ingest_health(&st, again).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname.as_deref(), Some("host-a"));
        assert_eq!(w1.cpu_count, Some(8));
    }

    #[tokio::test]
    async fn health_from_non_member_is_dropped() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        // ① 없는 run
        ingest_health(&st, health("w1", "no-such-run", vec![second(t)])).await;
        // ② 그 run의 구성원이 아닌 worker_id
        ingest_health(&st, health("stranger", &run, vec![second(t)])).await;
        for r in ["no-such-run", run.as_str()] {
            assert!(health_seconds(&db, r).await.unwrap().is_empty());
        }
        let members = run_workers(&db, &run).await.unwrap();
        assert!(members.iter().all(|m| m.worker_id != "stranger"));
        assert!(run_workers(&db, "no-such-run").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn implausible_second_is_dropped() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_health(
            &st,
            health(
                "w1",
                &run,
                // 미래 쪽은 402: 테스트가 t를 읽은 뒤 ingest가 시계를 다시 읽을 때
                // 다음 초로 넘어가 있어도 차이가 86_400을 넘는다.
                vec![second(t + 86_402), second(t - 86_401), second(t)],
            ),
        )
        .await;
        let rows = health_seconds(&db, &run).await.unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].ts_second, t);
    }

    #[tokio::test]
    async fn hostname_cut_at_255_chars_on_char_boundary() {
        let (st, db, run) = member_run().await;
        let mut h = health("w1", &run, vec![second(now_s())]);
        h.hostname = "가".repeat(300);
        ingest_health(&st, h).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname.as_ref().unwrap().chars().count(), 255);
    }

    #[tokio::test]
    async fn huge_byte_values_clamp() {
        let (st, db, run) = member_run().await;
        let mut s = second(now_s());
        s.used_mem_bytes = Some(u64::MAX);
        ingest_health(&st, health("w1", &run, vec![s])).await;
        let rows = health_seconds(&db, &run).await.unwrap();
        assert_eq!(rows[0].used_mem_bytes, Some(i64::MAX));
    }

    #[tokio::test]
    async fn health_does_not_cancel_first_load() {
        let (st, _db, run) = member_run().await;
        ingest_health(&st, health("w1", &run, vec![second(now_s())])).await;
        let g = st.runs.lock().await;
        assert!(!g.get(&run).unwrap().first_load.is_cancelled());
    }
}
