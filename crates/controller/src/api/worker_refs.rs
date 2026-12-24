//! 화면에 부하기를 가리키는 값(번호·이름) — `live_edge`의 늦은 부하기 목록과 run 응답의
//! `reports_pending`이 쓴다(usage-fixes 2c). 번호는 `run_workers`의 `worker_id` 순서 자리 + 1, 리포트의 부하기 번호와 같다.

use serde::Serialize;

use crate::store::Db;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkerRef {
    pub worker_id: String,
    /// 1부터. `run_workers`에 줄이 없거나 읽지 못하면 `None`.
    pub number: Option<u32>,
    /// 빈 호스트 이름은 `None`.
    pub hostname: Option<String>,
}

/// `ids` 순서대로 돌려준다. `ids`가 비면 DB를 읽지 않는다. 읽기 실패는 `warn!` 뒤 번호·이름 없이.
pub(crate) async fn worker_refs(db: &Db, run_id: &str, ids: &[String]) -> Vec<WorkerRef> {
    if ids.is_empty() {
        return Vec::new();
    }
    let rows = match crate::store::worker_health::run_workers(db, run_id).await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(run_id, error = %e, "run_workers read failed; workers without number");
            Vec::new()
        }
    };
    ids.iter()
        .map(|id| {
            let pos = rows.iter().position(|r| &r.worker_id == id);
            WorkerRef {
                worker_id: id.clone(),
                number: pos.map(|i| i as u32 + 1),
                hostname: pos
                    .and_then(|i| rows[i].hostname.clone())
                    .filter(|h| !h.is_empty()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::worker_health::{insert_run_member, set_worker_host};

    async fn db_with_rows() -> Db {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        for w in ["b", "a", "c"] {
            insert_run_member(&db, "R", w, true, false, None)
                .await
                .unwrap();
        }
        set_worker_host(&db, "R", "b", "HOST-B", 4, 1)
            .await
            .unwrap();
        set_worker_host(&db, "R", "c", "", 4, 1).await.unwrap();
        db
    }

    #[tokio::test]
    async fn numbers_follow_worker_id_order_and_ids_order_is_kept() {
        let db = db_with_rows().await;
        let ids = vec!["c".to_string(), "b".to_string(), "zz".to_string()];
        let got = worker_refs(&db, "R", &ids).await;
        assert_eq!(
            got,
            vec![
                WorkerRef {
                    worker_id: "c".into(),
                    number: Some(3),
                    hostname: None
                },
                WorkerRef {
                    worker_id: "b".into(),
                    number: Some(2),
                    hostname: Some("HOST-B".into())
                },
                WorkerRef {
                    worker_id: "zz".into(),
                    number: None,
                    hostname: None
                },
            ]
        );
    }

    #[tokio::test]
    async fn empty_ids_do_not_read_the_db() {
        let db = db_with_rows().await;
        db.close().await;
        assert!(worker_refs(&db, "R", &[]).await.is_empty());
    }

    #[tokio::test]
    async fn read_failure_gives_ids_without_number() {
        let db = db_with_rows().await;
        db.close().await;
        let got = worker_refs(&db, "R", &["a".to_string()]).await;
        assert_eq!(
            got,
            vec![WorkerRef {
                worker_id: "a".into(),
                number: None,
                hostname: None
            }]
        );
    }
}
