//! 부하기 상태 메시지(`WorkerHealth`) 받기 — 구성원 확인·값 걸러내기·두 표에 쓰기.
//! 지표 묶음 경로(`ingest_and_forward`)를 지나지 않는다: `first_load`·계단 감시·
//! `last_metric_ts`에 닿지 않는다.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::Instant;
use tracing::{debug, warn};

use handicap_proto::v1 as pb;

use super::{CoordinatorState, plausible_second};
use crate::store::worker_health::{
    HealthSecondValues, insert_health_seconds, member_host_missing, set_worker_host,
};
use handicap_proto::WORKER_HEALTH_MAX_SECONDS;

/// 호스트 이름 최대 글자 수(`char` 단위).
const HOSTNAME_MAX_CHARS: usize = 255;

/// 부하기 하나의 상태 메시지 수신 현황.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthLiveness {
    /// `None` = 아직 한 번도 못 받음.
    pub silent_for: Option<Duration>,
    pub finished: bool,
}

impl CoordinatorState {
    /// run이 메모리 표에 없거나 그 부하기가 `workers`에 없으면 `None`. 있으면 `Some(first)`:
    /// 그 부하기의 호스트를 아직 못 적었으면 `true`. 표시는 바꾸지 않는다 — 호스트 쓰기가
    /// 성공한 뒤에 `mark_health_seen`을 부른다. `first_load`·`monitor`는 만지지 않는다.
    /// 락은 이 함수 안에서 풀린다.
    /// 구성원이면 받은 때(`now`)를 적는다 — 이미 잡은 runs 락 안에서.
    pub(super) async fn note_health_sender(
        &self,
        run_id: &str,
        worker_id: &str,
        now: Instant,
    ) -> Option<bool> {
        let mut g = self.runs.lock().await;
        let entry = g.get_mut(run_id)?.workers.get_mut(worker_id)?;
        entry.health_last = Some(now);
        Some(!entry.health_seen)
    }

    /// run이 메모리 표에 없으면 `None`. runs 락을 한 번 잡아 값을 복사해 내고 풀어서 돌려준다.
    pub async fn health_liveness(
        &self,
        run_id: &str,
        now: Instant,
    ) -> Option<HashMap<String, HealthLiveness>> {
        use pb::run_status::Phase;
        let g = self.runs.lock().await;
        let rw = g.get(run_id)?;
        Some(
            rw.workers
                .iter()
                .map(|(id, e)| {
                    (
                        id.clone(),
                        HealthLiveness {
                            silent_for: e.health_last.map(|t| now.saturating_duration_since(t)),
                            finished: matches!(
                                e.phase,
                                Phase::Completed | Phase::Failed | Phase::Aborted
                            ),
                        },
                    )
                })
                .collect(),
        )
    }

    pub(super) async fn mark_health_seen(&self, run_id: &str, worker_id: &str) {
        let mut g = self.runs.lock().await;
        if let Some(entry) = g.get_mut(run_id).and_then(|r| r.workers.get_mut(worker_id)) {
            entry.health_seen = true;
        }
    }
}

fn cut_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn clamp_u64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn health_row(s: &pb::WorkerHealthSecond) -> HealthSecondValues {
    HealthSecondValues {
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
/// 살아 있는 run은 메모리의 구성원 표로, 표를 떠난 run은 `run_workers` 줄로 구성원을 확인한다.
pub(crate) async fn ingest_health(state: &CoordinatorState, h: pb::WorkerHealth) {
    let (write_host, live) = match state
        .note_health_sender(&h.run_id, &h.worker_id, Instant::now())
        .await
    {
        Some(first) => (first, true),
        None => match member_host_missing(&state.db, &h.run_id, &h.worker_id).await {
            Ok(Some(missing)) => (missing, false),
            Ok(None) => {
                debug!(run_id = ?h.run_id, worker_id = ?h.worker_id, "dropping health: not a member");
                return;
            }
            Err(e) => {
                warn!(run_id = ?h.run_id, worker_id = ?h.worker_id, error = %e, "health member lookup failed");
                return;
            }
        },
    };
    if write_host {
        match set_worker_host(
            &state.db,
            &h.run_id,
            &h.worker_id,
            &crate::monitor::config::replace_forbidden(&cut_chars(&h.hostname, HOSTNAME_MAX_CHARS)),
            i64::from(h.cpu_count),
            clamp_u64(h.total_mem_bytes),
        )
        .await
        {
            Ok(()) => {
                if live {
                    state.mark_health_seen(&h.run_id, &h.worker_id).await;
                }
            }
            Err(e) => {
                warn!(run_id = ?h.run_id, worker_id = ?h.worker_id, error = %e, "worker host write failed");
            }
        }
    }
    if h.seconds.len() > WORKER_HEALTH_MAX_SECONDS {
        warn!(
            run_id = ?h.run_id,
            worker_id = ?h.worker_id,
            lines = h.seconds.len(),
            "health message over the line cap — reading the first lines only"
        );
    }
    let now_s = crate::store::now_ms() / 1000;
    let rows: Vec<HealthSecondValues> = h
        .seconds
        .iter()
        .take(WORKER_HEALTH_MAX_SECONDS)
        .filter(|s| plausible_second(s.ts_second, now_s))
        .map(health_row)
        .collect();
    if let Err(e) = insert_health_seconds(&state.db, &h.run_id, &h.worker_id, &rows).await {
        warn!(run_id = ?h.run_id, worker_id = ?h.worker_id, error = %e, "health seconds write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grpc::coordinator::RegisterOutcome;
    use crate::store::worker_health::{health_seconds, run_workers};
    use std::time::Duration;
    use tokio::time::Instant;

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
            st.note_run_member(&run_id, w, true, None).await;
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
    async fn hostname_forbidden_chars_replaced() {
        let (st, db, run) = member_run().await;
        let mut h = health("w1", &run, vec![second(now_s())]);
        h.hostname = "pc\u{202E}evil\n1".into();
        ingest_health(&st, h).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname.as_deref(), Some("pc\u{FFFD}evil\u{FFFD}1"));
    }

    #[tokio::test]
    async fn long_hostname_is_cut_to_255_chars_then_replaced() {
        let (st, db, run) = member_run().await;
        let mut chars: Vec<char> = "a".repeat(300).chars().collect();
        chars[10] = '\n';
        chars[280] = '\u{202E}';
        let mut h = health("w1", &run, vec![second(now_s())]);
        h.hostname = chars.into_iter().collect();
        ingest_health(&st, h).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        let stored: Vec<char> = w1.hostname.as_ref().unwrap().chars().collect();
        assert_eq!(stored.len(), 255);
        assert_eq!(stored[10], '\u{FFFD}');
        assert!(stored.iter().skip(11).all(|&c| c == 'a'));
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

    /// `w1`의 Failed로 run이 메모리 표에서 빠진 상태.
    async fn member_run_left_table() -> (CoordinatorState, crate::store::Db, String) {
        let (st, db, run) = member_run().await;
        st.record_phase(&run, "w1", pb::run_status::Phase::Failed as i32, "x")
            .await;
        assert!(st.runs.lock().await.get(&run).is_none());
        (st, db, run)
    }

    #[tokio::test]
    async fn late_health_from_member_after_run_left_table_is_stored() {
        let (st, db, run) = member_run_left_table().await;
        ingest_health(&st, health("w2", &run, vec![second(now_s())])).await;
        let rows = health_seconds(&db, &run).await.unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].worker_id, "w2");
        let members = run_workers(&db, &run).await.unwrap();
        let w2 = members.iter().find(|m| m.worker_id == "w2").unwrap();
        assert_eq!(w2.hostname.as_deref(), Some("host-a"));
        assert_eq!(w2.cpu_count, Some(8));
    }

    #[tokio::test]
    async fn health_from_non_member_after_run_left_table_is_dropped() {
        let (st, db, run) = member_run_left_table().await;
        ingest_health(&st, health("stranger", &run, vec![second(now_s())])).await;
        assert!(health_seconds(&db, &run).await.unwrap().is_empty());
        let members = run_workers(&db, &run).await.unwrap();
        assert!(members.iter().all(|m| m.worker_id != "stranger"));
    }

    #[tokio::test]
    async fn seconds_beyond_message_cap_are_not_read() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        let n = handicap_proto::WORKER_HEALTH_MAX_SECONDS + 5;
        // 시각이 서로 다른 줄 n개 — 상한 뒤의 5줄은 읽히지 않아야 한다.
        let secs: Vec<_> = (0..n as i64).map(|i| second(t - i)).collect();
        ingest_health(&st, health("w1", &run, secs)).await;
        let rows = health_seconds(&db, &run).await.unwrap();
        assert_eq!(rows.len(), handicap_proto::WORKER_HEALTH_MAX_SECONDS);
    }

    /// 호스트 쓰기가 실패한 뒤에는 줄은 그대로 저장되고, 다음 메시지가 호스트를 다시 쓴다.
    #[tokio::test]
    async fn host_write_failure_is_retried_on_next_message() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        sqlx::query(
            "CREATE TRIGGER block_host BEFORE UPDATE ON run_workers \
             BEGIN SELECT RAISE(ABORT,'x'); END",
        )
        .execute(&db)
        .await
        .unwrap();
        ingest_health(&st, health("w1", &run, vec![second(t)])).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname, None);
        assert_eq!(health_seconds(&db, &run).await.unwrap().len(), 1);
        sqlx::query("DROP TRIGGER block_host")
            .execute(&db)
            .await
            .unwrap();
        ingest_health(&st, health("w1", &run, vec![second(t + 1)])).await;
        let members = run_workers(&db, &run).await.unwrap();
        let w1 = members.iter().find(|m| m.worker_id == "w1").unwrap();
        assert_eq!(w1.hostname.as_deref(), Some("host-a"));
    }

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[tokio::test]
    async fn liveness_is_none_before_first_message() {
        let (st, _db, run) = member_run().await;
        let t0 = Instant::now();
        let m = st.health_liveness(&run, t0 + s(60)).await.unwrap();
        assert_eq!(m["w1"].silent_for, None);
        assert!(!m["w1"].finished);
    }

    #[tokio::test]
    async fn liveness_counts_from_last_message() {
        let (st, _db, run) = member_run().await;
        let t0 = Instant::now();
        assert_eq!(
            st.note_health_sender(&run, "w1", t0 + s(10)).await,
            Some(true)
        );
        let m = st.health_liveness(&run, t0 + s(12)).await.unwrap();
        assert_eq!(m["w1"].silent_for, Some(s(2)));
        st.note_health_sender(&run, "w1", t0 + s(20)).await;
        let m = st.health_liveness(&run, t0 + s(21)).await.unwrap();
        assert_eq!(m["w1"].silent_for, Some(s(1)));
    }

    #[tokio::test]
    async fn liveness_unknown_run_is_none() {
        let (st, _db, _run) = member_run().await;
        assert!(
            st.health_liveness("no-such-run", Instant::now())
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn liveness_marks_finished_worker() {
        let (st, _db, run) = member_run().await;
        st.record_phase(&run, "w1", pb::run_status::Phase::Completed as i32, "")
            .await;
        let m = st.health_liveness(&run, Instant::now()).await.unwrap();
        assert!(m["w1"].finished);
        assert!(!m["w2"].finished);
    }

    /// `Failed`는 첫 보고에서 run을 끝내 메모리 표에서 지우므로(`record_phase`의 `phase == failed` 가지)
    /// `health_liveness`로는 볼 수 없다. `Aborted`는 자동 정지 run에서만 전원이 끝날 때까지 표에 남는다.
    #[tokio::test]
    async fn liveness_marks_aborted_worker_finished_and_running_worker_not() {
        let (st, _db, run) = member_run().await;
        let stop = crate::auto_stop::StopInfo {
            kind: crate::auto_stop::StopKind::Saturation,
            mode: None,
            failed_steps: vec![],
            decided_step: 1,
            judged_through: 1,
            phase: None,
            decided_at_ms: 1_000,
            stopped_at_ms: 0,
            emergency: None,
            slot_limited: false,
        };
        assert!(st.auto_stop(&run, stop).await.is_some());
        st.record_phase(&run, "w1", pb::run_status::Phase::Aborted as i32, "")
            .await;
        let m = st
            .health_liveness(&run, Instant::now())
            .await
            .expect("자동 정지 run은 전원이 끝날 때까지 표에 남는다");
        assert!(m["w1"].finished);
        assert!(!m["w2"].finished);
    }

    #[tokio::test]
    async fn liveness_failed_report_removes_run_from_table() {
        let (st, _db, run) = member_run().await;
        st.record_phase(&run, "w1", pb::run_status::Phase::Failed as i32, "x")
            .await;
        assert!(st.health_liveness(&run, Instant::now()).await.is_none());
    }

    #[tokio::test]
    async fn non_member_does_not_touch_liveness() {
        let (st, _db, run) = member_run().await;
        let t0 = Instant::now();
        st.note_health_sender(&run, "w1", t0 + s(10)).await;
        assert_eq!(st.note_health_sender(&run, "ghost", t0 + s(30)).await, None);
        let m = st.health_liveness(&run, t0 + s(40)).await.unwrap();
        assert_eq!(m["w1"].silent_for, Some(s(30)));
        assert!(!m.contains_key("ghost"));
    }

    #[tokio::test]
    async fn ingest_health_records_receipt() {
        let (st, _db, run) = member_run().await;
        ingest_health(&st, health("w1", &run, vec![second(now_s())])).await;
        let m = st.health_liveness(&run, Instant::now()).await.unwrap();
        assert!(m["w1"].silent_for.is_some());
        assert_eq!(m["w2"].silent_for, None);
    }

    #[tokio::test]
    async fn health_does_not_cancel_first_load() {
        let (st, _db, run) = member_run().await;
        ingest_health(&st, health("w1", &run, vec![second(now_s())])).await;
        let g = st.runs.lock().await;
        assert!(!g.get(&run).unwrap().first_load.is_cancelled());
    }
}
