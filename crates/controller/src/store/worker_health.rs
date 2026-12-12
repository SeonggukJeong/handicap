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
}

/// INSERT OR IGNORE — 다시 와도 첫 줄 유지.
pub async fn insert_run_worker(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    reports_health: bool,
) -> sqlx::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO run_workers(run_id,worker_id,reports_health) VALUES(?,?,?)")
        .bind(run_id)
        .bind(worker_id)
        .bind(reports_health)
        .execute(db)
        .await?;
    Ok(())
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
    Ok(rows
        .iter()
        .map(|r| HealthSecondRow {
            worker_id: r.get("worker_id"),
            ts_second: r.get("ts_second"),
            delay_max_us: r.get("delay_max_us"),
            proc_cpu_permille: r.get("proc_cpu_permille"),
            sys_cpu_permille: r.get("sys_cpu_permille"),
            proc_mem_bytes: r.get("proc_mem_bytes"),
            used_mem_bytes: r.get("used_mem_bytes"),
            swap_used_bytes: r.get("swap_used_bytes"),
        })
        .collect())
}

pub async fn run_workers(db: &Db, run_id: &str) -> sqlx::Result<Vec<RunWorkerRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,reports_health,hostname,cpu_count,total_mem_bytes FROM run_workers \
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
        })
        .collect())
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
    async fn host_does_not_flip_reports_health() {
        let db = connect("sqlite::memory:").await.unwrap();
        insert_run_worker(&db, "R", "w0", false).await.unwrap();
        set_worker_host(&db, "R", "w0", "a", 4, 8).await.unwrap();
        let got = run_workers(&db, "R").await.unwrap();
        assert!(!got[0].reports_health);
        assert_eq!(got[0].hostname.as_deref(), Some("a"));
    }
}
