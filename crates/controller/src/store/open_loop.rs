use std::collections::HashSet;

use sqlx::Row;

use super::Db;

#[derive(Debug, Clone, PartialEq)]
pub struct OpenLoopSecondRow {
    pub worker_id: String,
    pub ts_second: i64,
    pub launched: i64,
    pub completed: i64,
    pub dropped: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkerStartRow {
    pub worker_id: String,
    pub started_at_ms: i64,
}

/// rows = (ts_second, launched, completed, dropped). 끝난 초만 한 번 오므로 같은 키는
/// 재연결 재전송뿐 — keep-first (`metrics::insert_batch`와 같은 규칙).
pub async fn insert_open_loop_seconds(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    rows: &[(i64, i64, i64, i64)],
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    for (ts, launched, completed, dropped) in rows {
        sqlx::query(
            "INSERT INTO run_open_loop_seconds(run_id,worker_id,ts_second,launched,completed,dropped) \
             VALUES(?,?,?,?,?,?) ON CONFLICT(run_id,worker_id,ts_second) DO NOTHING",
        )
        .bind(run_id)
        .bind(worker_id)
        .bind(ts)
        .bind(launched)
        .bind(completed)
        .bind(dropped)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn insert_worker_start(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    started_at_ms: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO run_worker_starts(run_id,worker_id,started_at_ms) VALUES(?,?,?)",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(started_at_ms)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn open_loop_seconds(db: &Db, run_id: &str) -> sqlx::Result<Vec<OpenLoopSecondRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,ts_second,launched,completed,dropped FROM run_open_loop_seconds \
         WHERE run_id = ? ORDER BY worker_id, ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OpenLoopSecondRow {
            worker_id: r.get("worker_id"),
            ts_second: r.get("ts_second"),
            launched: r.get("launched"),
            completed: r.get("completed"),
            dropped: r.get("dropped"),
        })
        .collect())
}

/// 초별 합계(모든 워커 합). 간헐 멈춤(stall)과 슬롯 부족을 가르는 진단 입력.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenLoopTotal {
    pub ts_second: i64,
    pub launched: i64,
    pub completed: i64,
    pub dropped: i64,
}

/// 워커별 행을 초별로 더한다(`ts_second` 오름차순).
pub fn sum_by_second<'a>(
    rows: impl IntoIterator<Item = &'a OpenLoopSecondRow>,
) -> Vec<OpenLoopTotal> {
    let mut acc: std::collections::BTreeMap<i64, OpenLoopTotal> = std::collections::BTreeMap::new();
    for r in rows {
        let e = acc.entry(r.ts_second).or_insert(OpenLoopTotal {
            ts_second: r.ts_second,
            launched: 0,
            completed: 0,
            dropped: 0,
        });
        e.launched += r.launched;
        e.completed += r.completed;
        e.dropped += r.dropped;
    }
    acc.into_values().collect()
}

pub async fn open_loop_totals(db: &Db, run_id: &str) -> sqlx::Result<Vec<OpenLoopTotal>> {
    let rows = sqlx::query(
        "SELECT ts_second, SUM(launched) AS launched, SUM(completed) AS completed, \
         SUM(dropped) AS dropped FROM run_open_loop_seconds \
         WHERE run_id = ? GROUP BY ts_second ORDER BY ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OpenLoopTotal {
            ts_second: r.get("ts_second"),
            launched: r.get("launched"),
            completed: r.get("completed"),
            dropped: r.get("dropped"),
        })
        .collect())
}

/// 초별 행이 있는 부하기 id.
pub async fn open_loop_workers(db: &Db, run_id: &str) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query("SELECT DISTINCT worker_id FROM run_open_loop_seconds WHERE run_id = ?")
        .bind(run_id)
        .fetch_all(db)
        .await?;
    Ok(rows.iter().map(|r| r.get("worker_id")).collect())
}

/// 이미 읽은 초별 행에 있는 부하기 id.
pub fn worker_ids(rows: &[OpenLoopSecondRow]) -> HashSet<&str> {
    rows.iter().map(|r| r.worker_id.as_str()).collect()
}

/// 메트릭 행이 있는 부하기 모두에 초별 시작 기록이 있는가. 아니면 초별 합계로 버림을 셀 수 없다.
pub fn all_workers_counted<'a>(
    metric_workers: impl IntoIterator<Item = &'a str>,
    counted: &HashSet<&str>,
) -> bool {
    metric_workers.into_iter().all(|w| counted.contains(w))
}

pub async fn worker_starts(db: &Db, run_id: &str) -> sqlx::Result<Vec<WorkerStartRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,started_at_ms FROM run_worker_starts WHERE run_id = ? ORDER BY worker_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| WorkerStartRow {
            worker_id: r.get("worker_id"),
            started_at_ms: r.get("started_at_ms"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn open_loop_insert_is_idempotent() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        insert_open_loop_seconds(&db, "r", "w0", &[(5, 10, 9, 1)])
            .await
            .unwrap();
        insert_open_loop_seconds(&db, "r", "w0", &[(5, 99, 99, 99), (6, 1, 1, 0)])
            .await
            .unwrap();
        let rows = open_loop_seconds(&db, "r").await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[0].ts_second,
                rows[0].launched,
                rows[0].completed,
                rows[0].dropped
            ),
            (5, 10, 9, 1),
            "first value wins"
        );
        assert_eq!(rows[1].ts_second, 6);
    }

    #[tokio::test]
    async fn worker_start_first_wins() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        insert_worker_start(&db, "r", "w0", 1_000).await.unwrap();
        insert_worker_start(&db, "r", "w0", 2_000).await.unwrap();
        let s = worker_starts(&db, "r").await.unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].started_at_ms, 1_000);
    }
}
