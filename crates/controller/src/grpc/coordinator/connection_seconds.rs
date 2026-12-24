//! 새 연결 수 메시지(`ConnectionSeconds`) 받기 — 구성원 확인·값 걸러내기·저장.
//! 지표 묶음 경로(`ingest_and_forward`)를 지나지 않는다: `first_load`·계단 감시·
//! `last_metric_ts`에 닿지 않는다.

use tracing::{debug, warn};

use handicap_proto::CONNECTION_SECONDS_MAX;
use handicap_proto::v1 as pb;

use super::{CoordinatorState, plausible_second};
use crate::store::connections::insert_connection_seconds;
use crate::store::worker_health::member_host_missing;

/// 살아 있는 run은 메모리의 구성원 표로, 표를 떠난 run은 `run_workers` 줄로 구성원을 확인한다.
/// runs 락은 DB를 부르기 전에 풀린다.
async fn is_member(state: &CoordinatorState, run_id: &str, worker_id: &str) -> bool {
    if state
        .runs
        .lock()
        .await
        .get(run_id)
        .is_some_and(|r| r.workers.contains_key(worker_id))
    {
        return true;
    }
    match member_host_missing(&state.db, run_id, worker_id).await {
        Ok(row) => row.is_some(),
        Err(e) => {
            warn!(run_id = ?run_id, worker_id = ?worker_id, error = %e, "connection seconds member lookup failed");
            false
        }
    }
}

/// 구성원이 보낸 새 연결 수를 저장한다. 쓰기 실패는 `warn!`만 — run을 막지 않는다.
pub(crate) async fn ingest_connection_seconds(state: &CoordinatorState, m: pb::ConnectionSeconds) {
    if !is_member(state, &m.run_id, &m.worker_id).await {
        debug!(run_id = ?m.run_id, worker_id = ?m.worker_id, "dropping connection seconds: not a member");
        return;
    }
    if m.seconds.len() > CONNECTION_SECONDS_MAX {
        warn!(
            run_id = ?m.run_id,
            worker_id = ?m.worker_id,
            lines = m.seconds.len(),
            "connection seconds message over the line cap — reading the first lines only"
        );
    }
    let now_s = crate::store::now_ms() / 1000;
    let rows: Vec<(i64, i64)> = m
        .seconds
        .iter()
        .take(CONNECTION_SECONDS_MAX)
        .filter(|s| s.opened != 0 && plausible_second(s.ts_second, now_s))
        // 상한이 없으면 합이 i64를 넘쳐 SQLite `SUM`이 오류를 낸다.
        .map(|s| {
            (
                s.ts_second,
                i64::from(u32::try_from(s.opened).unwrap_or(u32::MAX)),
            )
        })
        .collect();
    if let Err(e) = insert_connection_seconds(&state.db, &m.run_id, &m.worker_id, &rows).await {
        warn!(run_id = ?m.run_id, worker_id = ?m.worker_id, error = %e, "connection seconds write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grpc::coordinator::RegisterOutcome;
    use crate::store::connections::{ConnectionSecondRow, connection_seconds};
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(3600);

    fn now_s() -> i64 {
        crate::store::now_ms() / 1000
    }

    fn message(worker: &str, run: &str, seconds: &[(i64, u64)]) -> pb::ConnectionSeconds {
        pb::ConnectionSeconds {
            run_id: run.into(),
            worker_id: worker.into(),
            seconds: seconds
                .iter()
                .map(|&(ts_second, opened)| pb::ConnectionSecond { ts_second, opened })
                .collect(),
        }
    }

    fn row(worker: &str, ts_second: i64, opened: i64) -> ConnectionSecondRow {
        ConnectionSecondRow {
            worker_id: worker.into(),
            ts_second,
            opened,
        }
    }

    /// 구성원 `w1`·`w2`가 등록된 run과 그 상태.
    async fn member_run() -> (CoordinatorState, crate::store::Db, String) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db.clone());
        let run_id = "run-connections".to_string();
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
            st.note_run_member(&run_id, w, true, true, None).await;
        }
        (st, db, run_id)
    }

    #[tokio::test]
    async fn member_seconds_are_stored() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_connection_seconds(&st, message("w1", &run, &[(t, 3), (t + 1, 2)])).await;
        assert_eq!(
            connection_seconds(&db, &run).await.unwrap(),
            vec![row("w1", t, 3), row("w1", t + 1, 2)]
        );
    }

    #[tokio::test]
    async fn connection_seconds_do_not_cancel_first_load() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_connection_seconds(&st, message("w1", &run, &[(t, 3)])).await;
        assert_eq!(
            connection_seconds(&db, &run).await.unwrap(),
            vec![row("w1", t, 3)]
        );
        let g = st.runs.lock().await;
        assert!(!g.get(&run).unwrap().first_load.is_cancelled());
    }

    #[tokio::test]
    async fn non_member_seconds_are_dropped() {
        let (st, db, run) = member_run().await;
        ingest_connection_seconds(&st, message("w9", &run, &[(now_s(), 3)])).await;
        assert_eq!(connection_seconds(&db, &run).await.unwrap(), vec![]);
    }

    #[tokio::test]
    async fn seconds_after_the_run_left_memory_are_stored() {
        let (st, db, run) = member_run().await;
        st.record_phase(&run, "w1", pb::run_status::Phase::Failed as i32, "x")
            .await;
        assert!(st.runs.lock().await.get(&run).is_none());
        let t = now_s();
        ingest_connection_seconds(&st, message("w1", &run, &[(t, 3)])).await;
        ingest_connection_seconds(&st, message("w9", &run, &[(t, 5)])).await;
        assert_eq!(
            connection_seconds(&db, &run).await.unwrap(),
            vec![row("w1", t, 3)]
        );
    }

    #[tokio::test]
    async fn implausible_seconds_and_zero_are_dropped() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_connection_seconds(
            &st,
            message(
                "w1",
                &run,
                // 미래 쪽은 86_402: 여기서 t를 읽은 뒤 ingest가 시계를 다시 읽을 때
                // 다음 초로 넘어가 있어도 차이가 86_400을 넘는다.
                &[(t + 86_402, 1), (t - 86_401, 1), (t + 1, 0), (t, 4)],
            ),
        )
        .await;
        assert_eq!(
            connection_seconds(&db, &run).await.unwrap(),
            vec![row("w1", t, 4)]
        );
    }

    #[tokio::test]
    async fn huge_count_is_clamped() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        ingest_connection_seconds(&st, message("w1", &run, &[(t, u64::MAX)])).await;
        assert_eq!(
            connection_seconds(&db, &run).await.unwrap(),
            vec![row("w1", t, 4_294_967_295)]
        );
    }

    #[tokio::test]
    async fn lines_over_the_cap_are_not_read() {
        let (st, db, run) = member_run().await;
        let t = now_s();
        // 시각이 서로 다른 601줄.
        let seconds: Vec<(i64, u64)> = (0..601).map(|i| (t - i, 1)).collect();
        ingest_connection_seconds(&st, message("w1", &run, &seconds)).await;
        // 저장된 것은 앞의 600줄(t-599..=t)이고 601번째 줄의 초(t-600)는 없다.
        let stored: Vec<i64> = connection_seconds(&db, &run)
            .await
            .unwrap()
            .iter()
            .map(|r| r.ts_second)
            .collect();
        assert_eq!(stored, (t - 599..=t).collect::<Vec<_>>());
    }
}
