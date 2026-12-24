use sqlx::Row;

use super::Db;

/// 쓰기용 한 줄 — 부하기·run은 `insert_health_seconds`의 인자로 준다.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthSecondValues {
    pub ts_second: i64,
    pub delay_max_us: i64,
    pub proc_cpu_permille: Option<i64>,
    pub sys_cpu_permille: Option<i64>,
    pub proc_mem_bytes: Option<i64>,
    pub used_mem_bytes: Option<i64>,
    pub swap_used_bytes: Option<i64>,
}

/// `health_seconds`가 돌려주는 읽기용 한 줄.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthSecondRow {
    pub worker_id: String,
    pub ts_second: i64,
    pub delay_max_us: i64,
    pub proc_cpu_permille: Option<i64>,
    pub sys_cpu_permille: Option<i64>,
    pub proc_mem_bytes: Option<i64>,
    pub used_mem_bytes: Option<i64>,
    pub swap_used_bytes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunWorkerRow {
    pub worker_id: String,
    pub reports_health: bool,
    pub hostname: Option<String>,
    pub cpu_count: Option<i64>,
    pub total_mem_bytes: Option<i64>,
    pub clock_offset_ms: Option<i64>,
    pub clock_error_ms: Option<i64>,
    pub clock_applied_ms: Option<i64>,
}

/// INSERT OR IGNORE — 다시 와도 첫 줄 유지. 새 연결 수는 세지 않고 시계 적용 값은 `None`(맞추지 않음).
pub async fn insert_run_worker(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    reports_health: bool,
) -> sqlx::Result<()> {
    insert_run_member(db, run_id, worker_id, reports_health, false, None).await
}

/// INSERT OR IGNORE — 다시 와도 첫 줄(첫 `clock_applied_ms` 포함) 유지.
pub async fn insert_run_member(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    reports_health: bool,
    counts_connections: bool,
    clock_applied_ms: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO \
         run_workers(run_id,worker_id,reports_health,counts_connections,clock_applied_ms) \
         VALUES(?,?,?,?,?)",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(reports_health)
    .bind(counts_connections)
    .bind(clock_applied_ms)
    .execute(db)
    .await?;
    Ok(())
}

/// 그 부하기 줄의 시계 차이·오차를 쓴다. 이미 저장된 오차(`clock_error_ms`)보다 작을 때만
/// 덮어쓴다 — 같은 run의 다른 스트림이 쓴 더 정확한 값을 나쁜 표본이 밀어내지 못한다.
/// 줄이 없거나 덮지 않았으면 아무것도 바꾸지 않고 `0`을 돌려준다.
pub async fn set_worker_clock(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    offset_ms: i64,
    err_ms: i64,
) -> sqlx::Result<u64> {
    let r = sqlx::query(
        "UPDATE run_workers SET clock_offset_ms = ?, clock_error_ms = ? \
         WHERE run_id = ? AND worker_id = ? AND (clock_error_ms IS NULL OR ? < clock_error_ms)",
    )
    .bind(offset_ms)
    .bind(err_ms)
    .bind(run_id)
    .bind(worker_id)
    .bind(err_ms)
    .execute(db)
    .await?;
    Ok(r.rows_affected())
}

/// 줄이 없으면 `reports_health = 1`로 만들고, 있으면 `hostname IS NULL`일 때만 세 칸을 채운다
/// (`reports_health`는 건드리지 않는다).
pub async fn set_worker_host(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    hostname: &str,
    cpu_count: i64,
    total_mem_bytes: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO run_workers(run_id,worker_id,reports_health,hostname,cpu_count,total_mem_bytes) \
         VALUES(?,?,1,?,?,?) \
         ON CONFLICT(run_id,worker_id) DO UPDATE SET \
           hostname = excluded.hostname, \
           cpu_count = excluded.cpu_count, \
           total_mem_bytes = excluded.total_mem_bytes \
         WHERE run_workers.hostname IS NULL",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(hostname)
    .bind(cpu_count)
    .bind(total_mem_bytes)
    .execute(db)
    .await?;
    Ok(())
}

/// `(run_id, worker_id)` 구성원 줄이 있으면 `Some(호스트가 아직 비었나)`, 없으면 `None`.
pub async fn member_host_missing(
    db: &Db,
    run_id: &str,
    worker_id: &str,
) -> sqlx::Result<Option<bool>> {
    let row = sqlx::query(
        "SELECT hostname IS NULL AS missing FROM run_workers WHERE run_id = ? AND worker_id = ?",
    )
    .bind(run_id)
    .bind(worker_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| r.get::<i64, _>("missing") != 0))
}

/// 한 트랜잭션, 같은 키는 keep-first.
pub async fn insert_health_seconds(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    rows: &[HealthSecondValues],
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_worker_health_seconds(run_id,worker_id,ts_second,delay_max_us,\
             proc_cpu_permille,sys_cpu_permille,proc_mem_bytes,used_mem_bytes,swap_used_bytes) \
             VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(run_id,worker_id,ts_second) DO NOTHING",
        )
        .bind(run_id)
        .bind(worker_id)
        .bind(r.ts_second)
        .bind(r.delay_max_us)
        .bind(r.proc_cpu_permille)
        .bind(r.sys_cpu_permille)
        .bind(r.proc_mem_bytes)
        .bind(r.used_mem_bytes)
        .bind(r.swap_used_bytes)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn health_seconds(db: &Db, run_id: &str) -> sqlx::Result<Vec<HealthSecondRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,\
         proc_mem_bytes,used_mem_bytes,swap_used_bytes FROM run_worker_health_seconds \
         WHERE run_id = ? ORDER BY worker_id, ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(health_row).collect())
}

/// 그 부하기의 줄 — `ts_second` 오름차순, `end_ts`가 있으면 그 초까지. 한 줄씩 읽는다.
/// 돌려주는 줄의 `worker_id`는 빈 글자다.
pub async fn health_seconds_of(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    end_ts: Option<i64>,
) -> sqlx::Result<Vec<HealthSecondRow>> {
    use futures::TryStreamExt;
    let mut stream = sqlx::query(
        "SELECT ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,\
         proc_mem_bytes,used_mem_bytes,swap_used_bytes FROM run_worker_health_seconds \
         WHERE run_id = ?1 AND worker_id = ?2 AND ts_second <= ?3 ORDER BY ts_second",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(end_ts.unwrap_or(i64::MAX))
    .fetch(db);
    let mut out = Vec::new();
    while let Some(r) = stream.try_next().await? {
        out.push(HealthSecondRow {
            worker_id: String::new(),
            ts_second: r.get("ts_second"),
            delay_max_us: r.get("delay_max_us"),
            proc_cpu_permille: r.get("proc_cpu_permille"),
            sys_cpu_permille: r.get("sys_cpu_permille"),
            proc_mem_bytes: r.get("proc_mem_bytes"),
            used_mem_bytes: r.get("used_mem_bytes"),
            swap_used_bytes: r.get("swap_used_bytes"),
        });
    }
    Ok(out)
}

/// 그 부하기의 `proc_cpu_permille`이 있는 줄을 `(ts_second, 값)`으로 하나씩 `f`에 넘긴다 — 모아 두지 않는다.
pub async fn for_each_proc_cpu(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    end_ts: Option<i64>,
    mut f: impl FnMut(i64, i64),
) -> sqlx::Result<()> {
    use futures::TryStreamExt;
    let mut stream = sqlx::query(
        "SELECT ts_second,proc_cpu_permille FROM run_worker_health_seconds \
         WHERE run_id = ?1 AND worker_id = ?2 AND ts_second <= ?3 \
         AND proc_cpu_permille IS NOT NULL",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(end_ts.unwrap_or(i64::MAX))
    .fetch(db);
    while let Some(r) = stream.try_next().await? {
        f(r.get("ts_second"), r.get("proc_cpu_permille"));
    }
    Ok(())
}

pub async fn run_workers(db: &Db, run_id: &str) -> sqlx::Result<Vec<RunWorkerRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,reports_health,hostname,cpu_count,total_mem_bytes,\
         clock_offset_ms,clock_error_ms,clock_applied_ms FROM run_workers \
         WHERE run_id = ? ORDER BY worker_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RunWorkerRow {
            worker_id: r.get("worker_id"),
            reports_health: r.get::<i64, _>("reports_health") != 0,
            hostname: r.get("hostname"),
            cpu_count: r.get("cpu_count"),
            total_mem_bytes: r.get("total_mem_bytes"),
            clock_offset_ms: r.get("clock_offset_ms"),
            clock_error_ms: r.get("clock_error_ms"),
            clock_applied_ms: r.get("clock_applied_ms"),
        })
        .collect())
}

fn health_row(r: &sqlx::sqlite::SqliteRow) -> HealthSecondRow {
    HealthSecondRow {
        worker_id: r.get("worker_id"),
        ts_second: r.get("ts_second"),
        delay_max_us: r.get("delay_max_us"),
        proc_cpu_permille: r.get("proc_cpu_permille"),
        sys_cpu_permille: r.get("sys_cpu_permille"),
        proc_mem_bytes: r.get("proc_mem_bytes"),
        used_mem_bytes: r.get("used_mem_bytes"),
        swap_used_bytes: r.get("swap_used_bytes"),
    }
}

/// 그 부하기의 가장 새 줄부터 `span_s`초 안의 줄(`ts_second > 가장 새 초 − span_s`), 오름차순.
pub async fn recent_health_seconds(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    span_s: i64,
) -> sqlx::Result<Vec<HealthSecondRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,\
         proc_mem_bytes,used_mem_bytes,swap_used_bytes FROM run_worker_health_seconds \
         WHERE run_id = ?1 AND worker_id = ?2 AND ts_second > \
           (SELECT MAX(ts_second) FROM run_worker_health_seconds WHERE run_id = ?1 AND worker_id = ?2) - ?3 \
         ORDER BY ts_second",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(span_s)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(health_row).collect())
}

/// `ts_second ≥ from_ts`이고 (`sys_cpu_permille ≥ cpu_permille` 또는 `delay_max_us ≥ stall_us`)인 줄 수.
pub async fn count_hot_seconds(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    from_ts: i64,
    cpu_permille: i64,
    stall_us: i64,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM run_worker_health_seconds \
         WHERE run_id = ? AND worker_id = ? AND ts_second >= ? \
           AND (sys_cpu_permille >= ? OR delay_max_us >= ?)",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(from_ts)
    .bind(cpu_permille)
    .bind(stall_us)
    .fetch_one(db)
    .await
}

/// `ts_second ≥ from_ts`인 첫 줄의 스왑(줄이 없거나 값이 없으면 `None`).
pub async fn first_swap_since(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    from_ts: i64,
) -> sqlx::Result<Option<i64>> {
    let row = sqlx::query(
        "SELECT swap_used_bytes FROM run_worker_health_seconds \
         WHERE run_id = ? AND worker_id = ? AND ts_second >= ? ORDER BY ts_second LIMIT 1",
    )
    .bind(run_id)
    .bind(worker_id)
    .bind(from_ts)
    .fetch_optional(db)
    .await?;
    Ok(row.and_then(|r| r.get::<Option<i64>, _>("swap_used_bytes")))
}

/// 부하기별 구성원 줄과 초별 줄(부하기 `worker_id` 순, 줄은 `ts_second` 순). `run_workers`에 없는
/// `worker_id`의 줄은 버린다. 두 조회 모두 `worker_id` 순이라 한 번 훑어 묶는다.
pub(crate) async fn load_worker_rows(
    db: &Db,
    run_id: &str,
) -> sqlx::Result<Vec<crate::worker_health::WorkerRows>> {
    let workers = run_workers(db, run_id).await?;
    if workers.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows = health_seconds(db, run_id).await?.into_iter().peekable();
    let mut out = Vec::with_capacity(workers.len());
    for worker in workers {
        // 이 부하기보다 앞선 id(구성원이 아님)의 줄은 버린다.
        while rows
            .next_if(|r| r.worker_id.as_str() < worker.worker_id.as_str())
            .is_some()
        {}
        let mut mine = Vec::new();
        while let Some(r) = rows.next_if(|r| r.worker_id == worker.worker_id) {
            mine.push(r);
        }
        out.push(crate::worker_health::WorkerRows { worker, rows: mine });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::connect;

    fn row(ts: i64, delay: i64, cpu: Option<i64>) -> HealthSecondValues {
        HealthSecondValues {
            ts_second: ts,
            delay_max_us: delay,
            proc_cpu_permille: cpu,
            sys_cpu_permille: None,
            proc_mem_bytes: None,
            used_mem_bytes: None,
            swap_used_bytes: None,
        }
    }

    #[tokio::test]
    async fn insert_run_member_stores_clock_applied() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_member(&db, "R1", "w1", true, false, Some(2000))
            .await
            .unwrap();
        insert_run_member(&db, "R1", "w2", true, false, None)
            .await
            .unwrap();
        // 같은 줄을 다시 넣어도 첫 값 유지(OR IGNORE).
        insert_run_member(&db, "R1", "w1", true, false, Some(5))
            .await
            .unwrap();
        let rows = run_workers(&db, "R1").await.unwrap();
        assert_eq!(rows[0].clock_applied_ms, Some(2000));
        assert_eq!(rows[1].clock_applied_ms, None);
        // 4인자 래퍼는 None.
        insert_run_worker(&db, "R1", "w3", true).await.unwrap();
        let rows = run_workers(&db, "R1").await.unwrap();
        assert_eq!(rows[2].clock_applied_ms, None);
    }

    #[tokio::test]
    async fn set_worker_clock_updates_existing_row() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R1", "w1", true).await.unwrap();
        let before = run_workers(&db, "R1").await.unwrap();
        assert_eq!(before[0].clock_offset_ms, None);
        assert_eq!(before[0].clock_error_ms, None);
        assert_eq!(set_worker_clock(&db, "R1", "w1", 2310, 3).await.unwrap(), 1);
        let after = run_workers(&db, "R1").await.unwrap();
        assert_eq!(after[0].clock_offset_ms, Some(2310));
        assert_eq!(after[0].clock_error_ms, Some(3));
    }

    #[tokio::test]
    async fn set_worker_clock_never_replaces_with_larger_error() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R1", "w1", true).await.unwrap();
        assert_eq!(set_worker_clock(&db, "R1", "w1", 2310, 3).await.unwrap(), 1);
        assert_eq!(set_worker_clock(&db, "R1", "w1", 100, 5).await.unwrap(), 0);
        let rows = run_workers(&db, "R1").await.unwrap();
        assert_eq!(rows[0].clock_offset_ms, Some(2310));
        assert_eq!(rows[0].clock_error_ms, Some(3));
        assert_eq!(set_worker_clock(&db, "R1", "w1", 50, 2).await.unwrap(), 1);
        let rows = run_workers(&db, "R1").await.unwrap();
        assert_eq!(rows[0].clock_offset_ms, Some(50));
        assert_eq!(rows[0].clock_error_ms, Some(2));
    }

    #[tokio::test]
    async fn set_worker_clock_without_row_creates_nothing() {
        let db = connect("sqlite::memory:").await.unwrap();
        assert_eq!(set_worker_clock(&db, "R1", "w1", 5, 1).await.unwrap(), 0);
        assert!(run_workers(&db, "R1").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn seconds_keep_first_and_keep_null() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(&db, "R", "w0", &[row(5, 100, Some(0))])
            .await
            .unwrap();
        insert_health_seconds(&db, "R", "w0", &[row(5, 999, Some(500))])
            .await
            .unwrap();
        let got = health_seconds(&db, "R").await.unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].worker_id, "w0");
        assert_eq!(got[0].delay_max_us, 100);
        assert_eq!(got[0].proc_cpu_permille, Some(0));
        assert_eq!(got[0].sys_cpu_permille, None);
        assert_eq!(got[0].swap_used_bytes, None);
    }

    #[tokio::test]
    async fn seconds_ordered_by_worker_then_second() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(&db, "R", "w1", &[row(3, 1, None), row(1, 1, None)])
            .await
            .unwrap();
        insert_health_seconds(&db, "R", "w0", &[row(2, 1, None), row(0, 1, None)])
            .await
            .unwrap();
        let got: Vec<(String, i64)> = health_seconds(&db, "R")
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.worker_id, r.ts_second))
            .collect();
        assert_eq!(
            got,
            vec![
                ("w0".to_string(), 0),
                ("w0".to_string(), 2),
                ("w1".to_string(), 1),
                ("w1".to_string(), 3),
            ]
        );
    }

    #[tokio::test]
    async fn run_worker_insert_is_keep_first() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R", "w0", false).await.unwrap();
        insert_run_worker(&db, "R", "w0", true).await.unwrap();
        let got = run_workers(&db, "R").await.unwrap();
        assert_eq!(got.len(), 1);
        assert!(!got[0].reports_health);
    }

    #[tokio::test]
    async fn host_fills_once() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R", "w0", true).await.unwrap();
        set_worker_host(&db, "R", "w0", "a", 12, 100).await.unwrap();
        set_worker_host(&db, "R", "w0", "b", 1, 1).await.unwrap();
        let got = run_workers(&db, "R").await.unwrap();
        assert_eq!(got[0].hostname.as_deref(), Some("a"));
        assert_eq!(got[0].cpu_count, Some(12));
        assert_eq!(got[0].total_mem_bytes, Some(100));
    }

    #[tokio::test]
    async fn member_host_missing_reads_row() {
        let db = connect("sqlite::memory:").await.unwrap();
        assert_eq!(member_host_missing(&db, "R", "w0").await.unwrap(), None);
        insert_run_worker(&db, "R", "w0", true).await.unwrap();
        assert_eq!(
            member_host_missing(&db, "R", "w0").await.unwrap(),
            Some(true)
        );
        set_worker_host(&db, "R", "w0", "a", 1, 1).await.unwrap();
        assert_eq!(
            member_host_missing(&db, "R", "w0").await.unwrap(),
            Some(false)
        );
    }

    #[tokio::test]
    async fn host_creates_row_when_missing() {
        let db = connect("sqlite::memory:").await.unwrap();
        set_worker_host(&db, "R", "w0", "a", 4, 8).await.unwrap();
        let got = run_workers(&db, "R").await.unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].reports_health);
        assert_eq!(got[0].hostname.as_deref(), Some("a"));
    }

    #[tokio::test]
    async fn load_worker_rows_groups_by_worker_and_drops_strays() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R", "w0", true).await.unwrap();
        insert_run_worker(&db, "R", "w1", false).await.unwrap();
        insert_health_seconds(&db, "R", "w0", &[row(7, 1, None), row(5, 1, None)])
            .await
            .unwrap();
        insert_health_seconds(&db, "R", "w1", &[row(6, 2, None)])
            .await
            .unwrap();
        // run_workers에 없는 부하기의 줄
        insert_health_seconds(&db, "R", "stray", &[row(9, 3, None)])
            .await
            .unwrap();
        // 다른 run의 줄
        insert_health_seconds(&db, "OTHER", "w0", &[row(1, 4, None)])
            .await
            .unwrap();
        let got = load_worker_rows(&db, "R").await.unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].worker.worker_id, "w0");
        assert_eq!(
            got[0].rows.iter().map(|r| r.ts_second).collect::<Vec<_>>(),
            vec![5, 7]
        );
        assert_eq!(got[1].worker.worker_id, "w1");
        assert!(!got[1].worker.reports_health);
        assert_eq!(got[1].rows.len(), 1);
        assert!(load_worker_rows(&db, "NONE").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn recent_reads_only_the_newest_span() {
        let db = connect("sqlite::memory:").await.unwrap();
        let rows: Vec<_> = (1..=100).map(|t| row(t, 1, None)).collect();
        insert_health_seconds(&db, "R", "w0", &rows).await.unwrap();
        let got = recent_health_seconds(&db, "R", "w0", 25).await.unwrap();
        assert_eq!(got.len(), 25);
        assert_eq!(got.first().unwrap().ts_second, 76);
        assert_eq!(got.last().unwrap().ts_second, 100);
        assert!(got.windows(2).all(|p| p[0].ts_second < p[1].ts_second));
        assert!(
            recent_health_seconds(&db, "R", "none", 25)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn recent_is_per_worker() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(&db, "R", "w0", &[row(10, 1, None), row(11, 1, None)])
            .await
            .unwrap();
        insert_health_seconds(&db, "R", "w1", &[row(500, 1, None)])
            .await
            .unwrap();
        insert_health_seconds(&db, "OTHER", "w0", &[row(9_000, 1, None)])
            .await
            .unwrap();
        let got = recent_health_seconds(&db, "R", "w0", 25).await.unwrap();
        assert_eq!(
            got.iter().map(|r| r.ts_second).collect::<Vec<_>>(),
            vec![10, 11]
        );
        assert_eq!(got[0].worker_id, "w0");
    }

    fn full(ts: i64, delay: i64, sys: Option<i64>, swap: Option<i64>) -> HealthSecondValues {
        HealthSecondValues {
            ts_second: ts,
            delay_max_us: delay,
            proc_cpu_permille: None,
            sys_cpu_permille: sys,
            proc_mem_bytes: None,
            used_mem_bytes: None,
            swap_used_bytes: swap,
        }
    }

    #[tokio::test]
    async fn count_hot_seconds_uses_bound_thresholds() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(
            &db,
            "R",
            "w0",
            &[
                full(1, 60_000, Some(1000), None), // from_ts 앞 — 세지 않는다
                full(10, 0, Some(900), None),      // sys 900 → 센다
                full(11, 0, Some(899), None),      // 아니다
                full(12, 50_000, None, None),      // delay 50_000 → 센다
                full(13, 49_999, None, None),      // 아니다
            ],
        )
        .await
        .unwrap();
        let n = count_hot_seconds(&db, "R", "w0", 10, 900, 50_000)
            .await
            .unwrap();
        assert_eq!(n, 2);
        // 기준값은 bind — 다른 값을 주면 다른 수가 나온다
        let n = count_hot_seconds(&db, "R", "w0", 10, 899, 49_999)
            .await
            .unwrap();
        assert_eq!(n, 4);
        assert_eq!(
            count_hot_seconds(&db, "R", "none", 0, 900, 50_000)
                .await
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn first_swap_since_is_first_row_not_first_value() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(
            &db,
            "R",
            "w0",
            &[
                full(1, 0, None, Some(99)),
                full(10, 0, None, None),
                full(11, 0, None, Some(5)),
            ],
        )
        .await
        .unwrap();
        assert_eq!(first_swap_since(&db, "R", "w0", 10).await.unwrap(), None);
        assert_eq!(first_swap_since(&db, "R", "w0", 11).await.unwrap(), Some(5));
        assert_eq!(first_swap_since(&db, "R", "w0", 1).await.unwrap(), Some(99));
        assert_eq!(first_swap_since(&db, "R", "w0", 12).await.unwrap(), None);
    }

    #[tokio::test]
    async fn for_each_proc_cpu_cuts_at_end_ts_and_skips_null() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(
            &db,
            "R",
            "w0",
            &[
                row(101, 1, Some(10)),
                row(102, 1, None),
                row(103, 1, Some(30)),
                row(104, 1, Some(40)),
            ],
        )
        .await
        .unwrap();
        insert_health_seconds(&db, "R", "w1", &[row(101, 1, Some(99))])
            .await
            .unwrap();
        let mut cut = Vec::new();
        for_each_proc_cpu(&db, "R", "w0", Some(103), |ts, cpu| cut.push((ts, cpu)))
            .await
            .unwrap();
        cut.sort();
        assert_eq!(cut, vec![(101, 10), (103, 30)]);
        let mut all = Vec::new();
        for_each_proc_cpu(&db, "R", "w0", None, |ts, cpu| all.push((ts, cpu)))
            .await
            .unwrap();
        all.sort();
        assert_eq!(all, vec![(101, 10), (103, 30), (104, 40)]);
    }

    #[tokio::test]
    async fn health_seconds_of_cuts_at_end_ts_ascending() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_health_seconds(
            &db,
            "R",
            "w0",
            &[
                row(104, 1, None),
                row(102, 1, None),
                row(103, 1, None),
                row(101, 1, None),
            ],
        )
        .await
        .unwrap();
        insert_health_seconds(&db, "R", "w1", &[row(100, 1, None)])
            .await
            .unwrap();
        let ts = |rows: Vec<HealthSecondRow>| rows.iter().map(|r| r.ts_second).collect::<Vec<_>>();
        assert_eq!(
            ts(health_seconds_of(&db, "R", "w0", Some(103)).await.unwrap()),
            vec![101, 102, 103]
        );
        assert_eq!(
            ts(health_seconds_of(&db, "R", "w0", None).await.unwrap()),
            vec![101, 102, 103, 104]
        );
    }

    #[tokio::test]
    async fn host_does_not_flip_reports_health() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R", "w0", false).await.unwrap();
        set_worker_host(&db, "R", "w0", "a", 4, 8).await.unwrap();
        let got = run_workers(&db, "R").await.unwrap();
        assert!(!got[0].reports_health);
        assert_eq!(got[0].hostname.as_deref(), Some("a"));
    }
}
