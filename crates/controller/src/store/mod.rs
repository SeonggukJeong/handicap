pub mod connections;
pub mod datasets;
pub mod environments;
pub mod jennifer;
pub mod metrics;
pub mod monitor_boards;
pub mod open_loop;
pub mod pool_overrides;
pub mod presets;
pub mod runs;
pub mod scenarios;
pub mod schedules;
pub mod section;
pub mod settings;
pub mod step_templates;
pub mod worker_health;

use std::path::Path;
use std::str::FromStr;

/// Wall-clock milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};

pub type Db = Pool<Sqlite>;

const MIGRATION_SQL_0001: &str = include_str!("migrations/0001_initial.sql");
const MIGRATION_SQL_0002: &str = include_str!("migrations/0002_run_message.sql");
const MIGRATION_SQL_0003: &str = include_str!("migrations/0003_run_loop_metrics.sql");
const MIGRATION_SQL_0004: &str = include_str!("migrations/0004_datasets.sql");
const MIGRATION_SQL_0005: &str = include_str!("migrations/0005_run_presets.sql");
const MIGRATION_SQL_0006: &str = include_str!("migrations/0006_run_if_metrics.sql");
const MIGRATION_SQL_0007: &str = include_str!("migrations/0007_environments.sql");
const MIGRATION_SQL_0010: &str = include_str!("migrations/0010_run_group_metrics.sql");
const MIGRATION_SQL_0011: &str = include_str!("migrations/0011_schedules.sql");
const MIGRATION_SQL_0013: &str = include_str!("migrations/0013_run_phase_metrics.sql");
const MIGRATION_SQL_0015: &str = include_str!("migrations/0015_step_templates.sql");
const MIGRATION_SQL_0016: &str = include_str!("migrations/0016_run_active_vu_metrics.sql");
const MIGRATION_SQL_0019: &str = include_str!("migrations/0019_pool_worker_overrides.sql");
const MIGRATION_SQL_0020: &str = include_str!("migrations/0020_run_error_kind_metrics.sql");
const MIGRATION_SQL_0022: &str = include_str!("migrations/0022_monitor_boards.sql");
const MIGRATION_SQL_0023: &str = include_str!("migrations/0023_run_loop_exit_metrics.sql");
const MIGRATION_SQL_0024: &str = include_str!("migrations/0024_run_open_loop_seconds.sql");
const MIGRATION_SQL_0027: &str = include_str!("migrations/0027_run_section_metrics.sql");
const MIGRATION_SQL_0031: &str = include_str!("migrations/0031_jennifer.sql");
const MIGRATION_SQL_0032: &str = include_str!("migrations/0032_run_metrics_body.sql");
const MIGRATION_SQL_0033: &str = include_str!("migrations/0033_run_worker_health.sql");
const MIGRATION_SQL_0039: &str = include_str!("migrations/0039_run_connection_seconds.sql");
// Inline literal (no migrations/*.sql file) — single trivial statement; grep MIGRATION_SQL_0017 to find it.
const MIGRATION_SQL_0017: &str = "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL)";

pub async fn connect(db_url: &str) -> anyhow::Result<Db> {
    let opts = SqliteConnectOptions::from_str(db_url)?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(5))
        // sqlx 0.8 enables foreign_keys ON by default, but we set it explicitly so
        // that enforcement is a documented invariant of this pool, not a library default
        // that could silently change under us.
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;
    sqlx::query(MIGRATION_SQL_0001).execute(&pool).await?;
    // ALTER TABLE ADD COLUMN is not idempotent on SQLite. Detect first.
    let has_message: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'message'")
            .fetch_one(&pool)
            .await?;
    if has_message == 0 {
        sqlx::query(MIGRATION_SQL_0002).execute(&pool).await?;
    }
    sqlx::query(MIGRATION_SQL_0003).execute(&pool).await?;
    sqlx::query(MIGRATION_SQL_0004).execute(&pool).await?;
    sqlx::query(MIGRATION_SQL_0005).execute(&pool).await?;
    sqlx::query(MIGRATION_SQL_0006).execute(&pool).await?;
    sqlx::query(MIGRATION_SQL_0007).execute(&pool).await?;
    ensure_run_metrics_worker_id(&pool).await?; // migration 0008 (Rust-guarded; see fn)
    ensure_runs_dropped(&pool).await?; // migration 0009 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0010).execute(&pool).await?; // migration 0010: run_group_metrics
    sqlx::query(MIGRATION_SQL_0011).execute(&pool).await?; // migration 0011: schedules + schedule_events
    ensure_runs_verdict_json(&pool).await?; // migration 0012 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0013).execute(&pool).await?; // migration 0013: run_phase_metrics
    ensure_run_group_metrics_branch(&pool).await?; // migration 0014 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0015).execute(&pool).await?; // migration 0015: step_templates
    sqlx::query(MIGRATION_SQL_0016).execute(&pool).await?; // migration 0016: run_active_vu_metrics
    sqlx::query(MIGRATION_SQL_0017).execute(&pool).await?; // migration 0017: settings overrides
    ensure_active_vu_worker_id(&pool).await?; // migration 0018 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0019).execute(&pool).await?; // migration 0019: pool_worker_overrides
    sqlx::query(MIGRATION_SQL_0020).execute(&pool).await?; // migration 0020: run_error_kind_metrics
    ensure_runs_label(&pool).await?; // migration 0021 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0022).execute(&pool).await?; // migration 0022: monitor_boards
    sqlx::query(MIGRATION_SQL_0023).execute(&pool).await?; // migration 0023: run_loop_exit_metrics
    sqlx::query(MIGRATION_SQL_0024).execute(&pool).await?; // migration 0024: run_open_loop_seconds
    ensure_runs_auto_stop_json(&pool).await?; // migration 0025 (Rust-guarded; see fn)
    ensure_scenarios_group_name(&pool).await?; // migration 0026 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0027).execute(&pool).await?; // migration 0027: run_section_metrics
    ensure_run_metrics_failed_hdr(&pool).await?; // migration 0028 (Rust-guarded; see fn)
    ensure_runs_status_rule(&pool).await?; // migration 0029 (Rust-guarded; see fn)
    ensure_runs_latency_rule(&pool).await?; // migration 0030 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0031).execute(&pool).await?; // migration 0031: jennifer
    sqlx::query(MIGRATION_SQL_0032).execute(&pool).await?; // migration 0032: run_metrics_body
    sqlx::query(MIGRATION_SQL_0033).execute(&pool).await?; // migration 0033: run_worker_health
    ensure_run_workers_clock(&pool).await?; // migration 0034 (Rust-guarded; see fn)
    ensure_run_workers_clock_applied(&pool).await?; // migration 0035 (Rust-guarded; see fn)
    ensure_run_metrics_failure_kinds(&pool).await?; // migration 0036 (Rust-guarded; see fn)
    ensure_failure_fields(&pool).await?; // migration 0037 (Rust-guarded; see fn)
    ensure_runs_request_mix_snapshot(&pool).await?; // migration 0038 (Rust-guarded; see fn)
    sqlx::query(MIGRATION_SQL_0039).execute(&pool).await?; // migration 0039: run_connection_seconds
    ensure_run_workers_counts_connections(&pool).await?; // migration 0040 (Rust-guarded; see fn)
    Ok(pool)
}

/// migration 0029: runs.status_rule (NOT NULL DEFAULT 1). 그 run이 어떤 상태 코드 규칙으로
/// 오류를 셌는지(1 = 옛 규칙, 2 = 검사 없는 스텝의 400 이상도 오류). 옛 행은 1.
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드.
async fn ensure_runs_status_rule(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'status_rule'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query(&format!(
            "ALTER TABLE runs ADD COLUMN status_rule INTEGER NOT NULL DEFAULT {}",
            runs::STATUS_RULE_LEGACY
        ))
        .execute(db)
        .await?;
    }
    Ok(())
}

/// migration 0030: runs.latency_rule (NOT NULL DEFAULT 1). 그 run의 응답 시간 판정이 어떤
/// 규칙으로 비교됐는지(1 = 내린 ms 비교, 2 = µs 비교). 옛 행은 1.
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드.
async fn ensure_runs_latency_rule(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'latency_rule'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query(&format!(
            "ALTER TABLE runs ADD COLUMN latency_rule INTEGER NOT NULL DEFAULT {}",
            runs::LATENCY_RULE_LEGACY
        ))
        .execute(db)
        .await?;
    }
    Ok(())
}

/// migration 0037 (Rust-guarded): 실패 응답 칸. `runs.failure_fields_snapshot`(nullable TEXT — run 생성 때
/// 고정한 상한·칸 스냅샷 JSON, NULL = 칸 없음·옛 run) · `run_metrics.failure_fields`(nullable BLOB — 거른
/// 창 칸, NULL = 칸 없음·실패 없음·옛 부하기·걸러진 창) · 표 `run_failure_field_values`(값 사전).
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드; 표는 `CREATE TABLE IF NOT EXISTS`.
async fn ensure_failure_fields(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'failure_fields_snapshot'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN failure_fields_snapshot TEXT")
            .execute(db)
            .await?;
    }
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'failure_fields'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE run_metrics ADD COLUMN failure_fields BLOB")
            .execute(db)
            .await?;
    }
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS run_failure_field_values(\
         run_id TEXT NOT NULL, worker_id TEXT NOT NULL, step_id TEXT NOT NULL, \
         slot INTEGER NOT NULL, id INTEGER NOT NULL, text TEXT NOT NULL, truncated INTEGER NOT NULL, \
         PRIMARY KEY(run_id, step_id, worker_id, slot, id))",
    )
    .execute(db)
    .await?;
    Ok(())
}

/// migration 0038 (Rust-guarded): runs.request_mix_snapshot (nullable TEXT). run을 만들 때 고정한
/// 요청별 목표의 계산 결과. NULL = 그 방식이 아닌 run·옛 run.
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드.
async fn ensure_runs_request_mix_snapshot(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'request_mix_snapshot'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN request_mix_snapshot TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0036: run_metrics.failure_kinds (nullable TEXT). 창마다 실패 종류별 건수의 JSON
/// 객체 글자(빈 맵 `{}` = 실패 없음). NULL = 옛 부하기가 보낸 행·받을 때 걸러진 행(기록 없음).
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드.
async fn ensure_run_metrics_failure_kinds(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'failure_kinds'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE run_metrics ADD COLUMN failure_kinds TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0028: run_metrics.failed_hdr_histogram (nullable BLOB). 창마다 실패한 요청만의
/// 응답 시간 분포. NULL = 옛 워커가 보낸 행(나눌 수 없음), 길이 0 BLOB = 실패 없음.
/// ADD COLUMN은 SQLite에서 멱등이 아니므로 pragma로 가드.
async fn ensure_run_metrics_failed_hdr(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'failed_hdr_histogram'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE run_metrics ADD COLUMN failed_hdr_histogram BLOB")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0008 (Rust-guarded): add `worker_id` to the `run_metrics` PRIMARY KEY
/// so N workers' windows for the same (run_id, ts_second, step_id) coexist as
/// separate rows (read-time merge in report.rs / metrics::summary). SQLite can't
/// ALTER a table's PK, and run_metrics is `CREATE TABLE IF NOT EXISTS` (0001), so
/// we rebuild: new table -> copy -> drop -> rename. Guarded on the worker_id column
/// so the second startup skips entirely (idempotent; existing rows kept with the
/// sentinel worker_id ''). Same shape as the runs.message column guard in connect().
async fn ensure_run_metrics_worker_id(db: &Db) -> anyhow::Result<()> {
    let has_col: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'worker_id'",
    )
    .fetch_one(db)
    .await?;
    if has_col != 0 {
        return Ok(());
    }
    // Rebuild atomically on one connection. SAFETY (why this is correct with
    // foreign_keys=ON, not a hand-wave):
    //   (1) This runs inside connect() during single-threaded startup, BEFORE the pool
    //       is handed to the app — no other pooled connection observes the transient
    //       state, so max_connections(8) is irrelevant here.
    //   (2) run_metrics is referenced by NO other table (grep: zero `REFERENCES
    //       run_metrics`), so `ALTER ... RENAME` rewrites no foreign-key clauses
    //       elsewhere — the documented hazard of table rebuilds under FKs.
    //   (3) The copied rows already satisfy run_metrics.run_id -> runs(id) (same FK as
    //       the old table), so COMMIT's FK check passes.
    // DDL is transactional in SQLite, so the CREATE/INSERT/DROP/RENAME commit or roll
    // back as a unit.
    let mut tx = db.begin().await?;
    sqlx::query(
        "CREATE TABLE run_metrics_v2 ( \
           run_id        TEXT NOT NULL REFERENCES runs(id), \
           ts_second     INTEGER NOT NULL, \
           step_id       TEXT NOT NULL, \
           worker_id     TEXT NOT NULL DEFAULT '', \
           count         INTEGER NOT NULL, \
           error_count   INTEGER NOT NULL, \
           hdr_histogram BLOB NOT NULL, \
           status_counts TEXT NOT NULL, \
           PRIMARY KEY (run_id, ts_second, step_id, worker_id) \
         )",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO run_metrics_v2 \
           (run_id, ts_second, step_id, worker_id, count, error_count, hdr_histogram, status_counts) \
         SELECT run_id, ts_second, step_id, '', count, error_count, hdr_histogram, status_counts \
         FROM run_metrics",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("DROP TABLE run_metrics")
        .execute(&mut *tx)
        .await?;
    sqlx::query("ALTER TABLE run_metrics_v2 RENAME TO run_metrics")
        .execute(&mut *tx)
        .await?;
    // The DROP took idx_metrics_run with it; recreate so the live /metrics query stays
    // indexed within this same startup (0001's CREATE INDEX IF NOT EXISTS only re-runs
    // on the NEXT connect()).
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_metrics_run ON run_metrics(run_id)")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// migration 0009 (Rust-guarded): add the `dropped` column to `runs` (open-loop
/// run-total arrivals dropped). Idempotent — SQLite ADD COLUMN isn't, so detect first.
async fn ensure_runs_dropped(db: &Db) -> anyhow::Result<()> {
    let has: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'dropped'")
            .fetch_one(db)
            .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN dropped INTEGER NOT NULL DEFAULT 0")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0012: runs.verdict_json (nullable). A4a SLO verdict를 완료 시점에
/// 영속화해 목록/타임라인 배지에 쓴다. dropped(0009) 가드와 동형 — ADD COLUMN은
/// SQLite에서 멱등이 아니므로 pragma로 가드. 별도 .sql 파일 없음.
async fn ensure_runs_verdict_json(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'verdict_json'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN verdict_json TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0021: runs.label (nullable). 사용자 run 라벨(run-identity spec §3).
/// verdict_json(0012) 가드와 동형 — pragma로 가드, 별도 .sql 파일 없음.
async fn ensure_runs_label(db: &Db) -> anyhow::Result<()> {
    let has: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'label'")
            .fetch_one(db)
            .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN label TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0025 (Rust-guarded): runs.auto_stop_json (nullable). 계단 자동 정지 기록
/// (`AutoStopRecord` JSON) — status가 `completed`일 때만 의미가 있다. 기존 행 NULL.
async fn ensure_runs_auto_stop_json(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'auto_stop_json'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE runs ADD COLUMN auto_stop_json TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0026 (Rust-guarded): scenarios.group_name (nullable).
async fn ensure_scenarios_group_name(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('scenarios') WHERE name = 'group_name'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE scenarios ADD COLUMN group_name TEXT")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0014 (Rust-guarded): add `branch` to `run_group_metrics` for per-branch
/// parallel latency breakdown (branch="" = page). SQLite ADD COLUMN isn't idempotent,
/// so detect first (same pattern as ensure_runs_dropped). run_group_metrics is created
/// by MIGRATION_SQL_0010, so this must run after that.
async fn ensure_run_group_metrics_branch(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_group_metrics') WHERE name = 'branch'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE run_group_metrics ADD COLUMN branch TEXT NOT NULL DEFAULT ''")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0018 (Rust-guarded): add worker_id to run_active_vu_metrics PK so
/// multi-worker VU curves don't clobber (read-time SUM merges). Mirrors
/// ensure_run_metrics_worker_id (0008). Idempotent — detect column first.
async fn ensure_active_vu_worker_id(db: &Db) -> anyhow::Result<()> {
    let has_col: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_active_vu_metrics') WHERE name = 'worker_id'",
    )
    .fetch_one(db)
    .await?;
    if has_col != 0 {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    sqlx::query(
        "CREATE TABLE run_active_vu_metrics_v2 ( \
           run_id    TEXT    NOT NULL, \
           ts_second INTEGER NOT NULL, \
           worker_id TEXT    NOT NULL DEFAULT '', \
           desired   INTEGER NOT NULL, \
           actual    INTEGER NOT NULL, \
           PRIMARY KEY (run_id, ts_second, worker_id) \
         )",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO run_active_vu_metrics_v2 (run_id, ts_second, worker_id, desired, actual) \
         SELECT run_id, ts_second, '', desired, actual FROM run_active_vu_metrics",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("DROP TABLE run_active_vu_metrics")
        .execute(&mut *tx)
        .await?;
    sqlx::query("ALTER TABLE run_active_vu_metrics_v2 RENAME TO run_active_vu_metrics")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// migration 0034 (Rust-guarded): run_workers에 부하기 시계 차이(offset)·오차(err) 두 칸. NULL = 모름.
/// SQLite ADD COLUMN은 비멱등이라 열마다 먼저 감지.
async fn ensure_run_workers_clock(db: &Db) -> anyhow::Result<()> {
    for col in ["clock_offset_ms", "clock_error_ms"] {
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_workers') WHERE name = ?",
        )
        .bind(col)
        .fetch_one(db)
        .await?;
        if has == 0 {
            sqlx::query(&format!("ALTER TABLE run_workers ADD COLUMN {col} INTEGER"))
                .execute(db)
                .await?;
        }
    }
    Ok(())
}

/// migration 0035 (Rust-guarded): run_workers에 컨트롤러가 이 부하기 run에 적용하라고 준 시계 값(ms) 한 칸.
/// NULL = 맞추지 않음. SQLite ADD COLUMN은 비멱등이라 먼저 감지.
async fn ensure_run_workers_clock_applied(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_workers') WHERE name = 'clock_applied_ms'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query("ALTER TABLE run_workers ADD COLUMN clock_applied_ms INTEGER")
            .execute(db)
            .await?;
    }
    Ok(())
}

/// migration 0040 (Rust-guarded): run_workers.counts_connections — 그 부하기가 새 연결 수를 세는가.
/// 옛 행은 0. SQLite ADD COLUMN은 비멱등이라 먼저 감지.
async fn ensure_run_workers_counts_connections(db: &Db) -> anyhow::Result<()> {
    let has: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('run_workers') WHERE name = 'counts_connections'",
    )
    .fetch_one(db)
    .await?;
    if has == 0 {
        sqlx::query(
            "ALTER TABLE run_workers ADD COLUMN counts_connections INTEGER NOT NULL DEFAULT 0",
        )
        .execute(db)
        .await?;
    }
    Ok(())
}

pub fn url_from_path(path: &str) -> String {
    if path.starts_with("sqlite:") {
        path.to_string()
    } else {
        format!("sqlite://{}", Path::new(path).display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn run_metrics_worker_id_migration_is_idempotent_and_preserves_rows() {
        // Build a pool with the OLD run_metrics schema only (no 0008 guard yet), so
        // we exercise the OLD->NEW rebuild path. max_connections(1) pins one shared
        // in-memory db (avoids the `:memory:` per-connection footgun in tests).
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();

        // Seed scenario + run (FK: run_metrics.run_id REFERENCES runs(id)).
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1").bind("S1").bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}").bind("{}").bind("completed").bind(1_i64)
        .execute(&pool).await.unwrap();

        // One OLD-schema metric row (no worker_id column exists yet).
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,count,error_count,hdr_histogram,status_counts) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1").bind(7_i64).bind("s").bind(4_i64).bind(0_i64)
        .bind(vec![1u8, 2, 3]).bind("{}")
        .execute(&pool).await.unwrap();

        // First call: rebuild (adds worker_id to PK, copies row with sentinel '').
        ensure_run_metrics_worker_id(&pool).await.unwrap();

        let has_col: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'worker_id'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has_col, 1, "worker_id column must exist after rebuild");

        let (cnt, wid): (i64, String) = sqlx::query_as(
            "SELECT count, worker_id FROM run_metrics WHERE run_id='R1' AND ts_second=7 AND step_id='s'",
        )
        .fetch_one(&pool).await.unwrap();
        assert_eq!(cnt, 4, "existing row must be preserved");
        assert_eq!(wid, "", "migrated row gets sentinel worker_id ''");

        // Second call: guard sees worker_id present -> no-op (idempotent), row intact.
        ensure_run_metrics_worker_id(&pool).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 1, "second call must not duplicate or drop rows");
    }

    #[tokio::test]
    async fn runs_dropped_column_guard_is_idempotent() {
        // Build a pool with the OLD schema (no `dropped` column), mirroring how the
        // worker_id idempotency test builds its old-schema pool.
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();

        // Seed scenario + run so we can assert the existing row is preserved.
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1")
        .bind("S1")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();

        // First call: adds the `dropped` column.
        ensure_runs_dropped(&pool).await.unwrap();
        // Second call: no-op (idempotent).
        ensure_runs_dropped(&pool).await.unwrap();

        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'dropped'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "dropped column must exist after guard");

        // Existing row gets DEFAULT 0 backfill (ADD COLUMN with DEFAULT 0).
        let dropped: i64 = sqlx::query_scalar("SELECT dropped FROM runs WHERE id='R1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(dropped, 0, "existing run row must get dropped=0 default");
    }

    // Catches the "guard defined but never wired into connect()" regression.
    #[tokio::test]
    async fn connect_applies_runs_dropped_migration() {
        let pool = connect("sqlite::memory:").await.expect("connect");
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'dropped'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            has, 1,
            "connect() must apply migration 0009 (dropped column)"
        );
    }

    #[tokio::test]
    async fn connect_applies_runs_verdict_json_migration() {
        let pool = connect("sqlite::memory:").await.expect("connect");
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'verdict_json'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            has, 1,
            "connect() must apply migration 0012 (verdict_json column)"
        );
    }

    #[tokio::test]
    async fn ensure_runs_verdict_json_is_idempotent() {
        // Build a pool with the OLD schema (no `verdict_json` column), mirroring
        // `runs_dropped_column_guard_is_idempotent` — so the FIRST guard call exercises
        // the real `ALTER TABLE` branch and the second exercises the no-op branch.
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();

        // Seed scenario + run so we can assert the existing row is preserved.
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1")
        .bind("S1")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();

        // First call: adds the `verdict_json` column.
        ensure_runs_verdict_json(&pool).await.expect("first call");
        // Second call: no-op (idempotent).
        ensure_runs_verdict_json(&pool)
            .await
            .expect("idempotent second call");

        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'verdict_json'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "guard must not duplicate the column");

        // Existing row gets NULL (nullable ADD COLUMN, no DEFAULT) — verdict is
        // forward-only, pre-feature runs stay NULL.
        let verdict: Option<String> =
            sqlx::query_scalar("SELECT verdict_json FROM runs WHERE id='R1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(
            verdict.is_none(),
            "existing run row must get NULL verdict_json"
        );
    }

    #[tokio::test]
    async fn migration_0034_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        let url = url_from_path(path.to_str().unwrap());
        connect(&url).await.unwrap();
        let db = connect(&url).await.unwrap();
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_workers') \
             WHERE name IN ('clock_offset_ms','clock_error_ms')",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, 2);
    }

    #[tokio::test]
    async fn migration_0035_is_idempotent() {
        use sqlx::Connection;
        let dir = tempfile::tempdir().unwrap();
        let url = url_from_path(dir.path().join("m.db").to_str().unwrap());
        let db = connect(&url).await.unwrap();
        // 칸이 생기기 전의 옛 스키마를 흉내낸다: 풀을 닫고 단일 연결로 칸을 지우고 옛 줄을 넣는다
        // (풀 연결마다 스키마 캐시가 달라 DROP이 간헐 실패했다 — controller/CLAUDE.md).
        db.close().await;
        let mut c = sqlx::SqliteConnection::connect(&url).await.unwrap();
        sqlx::query("ALTER TABLE run_workers DROP COLUMN clock_applied_ms")
            .execute(&mut c)
            .await
            .unwrap();
        sqlx::query("INSERT INTO run_workers(run_id,worker_id,reports_health) VALUES('R','w',1)")
            .execute(&mut c)
            .await
            .unwrap();
        c.close().await.unwrap();
        // 첫 connect = 진짜 ALTER 가지, 둘째 = 이미 있어 no-op 가지.
        let db = connect(&url).await.unwrap();
        db.close().await;
        let db = connect(&url).await.unwrap();
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_workers') WHERE name = 'clock_applied_ms'",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, 1);
        let v: Option<i64> = sqlx::query_scalar("SELECT clock_applied_ms FROM run_workers")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(v, None, "옛 줄은 NULL");
    }

    #[tokio::test]
    async fn migration_0040_is_idempotent() {
        use sqlx::Connection;
        let dir = tempfile::tempdir().unwrap();
        let url = url_from_path(dir.path().join("m.db").to_str().unwrap());
        let db = connect(&url).await.unwrap();
        // 칸이 생기기 전의 옛 스키마를 흉내낸다: 풀을 닫고 단일 연결로 칸을 지우고 옛 줄을 넣는다.
        db.close().await;
        let mut c = sqlx::SqliteConnection::connect(&url).await.unwrap();
        sqlx::query("ALTER TABLE run_workers DROP COLUMN counts_connections")
            .execute(&mut c)
            .await
            .unwrap();
        sqlx::query("INSERT INTO run_workers(run_id,worker_id,reports_health) VALUES('R','w',1)")
            .execute(&mut c)
            .await
            .unwrap();
        c.close().await.unwrap();
        // 첫 connect = 진짜 ALTER 가지, 둘째 = 이미 있어 no-op 가지.
        let db = connect(&url).await.unwrap();
        db.close().await;
        let db = connect(&url).await.unwrap();
        let v: i64 = sqlx::query_scalar("SELECT counts_connections FROM run_workers")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(v, 0, "옛 줄은 0");
    }

    #[tokio::test]
    async fn connection_seconds_table_survives_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let url = url_from_path(dir.path().join("m.db").to_str().unwrap());
        let db = connect(&url).await.unwrap();
        connections::insert_connection_seconds(&db, "R", "w", &[(10, 3)])
            .await
            .unwrap();
        db.close().await;
        let db = connect(&url).await.unwrap();
        let rows = connections::connection_seconds(&db, "R").await.unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].opened, 3);
    }

    #[tokio::test]
    async fn ensure_run_metrics_failure_kinds_is_idempotent_and_null_for_old_rows() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();
        // 칸 없는 옛 모양: 0001 뒤 worker_id 재구성(0008)까지.
        ensure_run_metrics_worker_id(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES('S1','n','y',1,1,1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES('R1','S1','y','{}','{}','completed',1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,worker_id,count,error_count,hdr_histogram,status_counts) \
             VALUES('R1',1,'_all','w',1,0,x'00','{}')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let has = |pool: sqlx::SqlitePool| async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'failure_kinds'",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        assert_eq!(has(pool.clone()).await, 0);
        ensure_run_metrics_failure_kinds(&pool).await.unwrap();
        ensure_run_metrics_failure_kinds(&pool).await.unwrap();
        assert_eq!(has(pool.clone()).await, 1);
        let v: Option<String> =
            sqlx::query_scalar("SELECT failure_kinds FROM run_metrics WHERE run_id='R1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, None);
    }

    #[tokio::test]
    async fn ensure_runs_label_is_idempotent() {
        // Build a pool with the OLD schema (no `label` column), mirroring
        // `ensure_runs_verdict_json_is_idempotent` — so the FIRST guard call exercises
        // the real `ALTER TABLE` branch and the second exercises the no-op branch.
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();

        // Seed scenario + run so we can assert the existing row is preserved.
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1")
        .bind("S1")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&pool)
        .await
        .unwrap();

        // First call: adds the `label` column.
        ensure_runs_label(&pool).await.expect("first call");
        // Second call: no-op (idempotent).
        ensure_runs_label(&pool)
            .await
            .expect("idempotent second call");

        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'label'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "guard must not duplicate the column");

        // Existing row gets NULL (nullable ADD COLUMN, no DEFAULT) — label is
        // forward-only, pre-feature runs stay NULL.
        let label: Option<String> = sqlx::query_scalar("SELECT label FROM runs WHERE id='R1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(label.is_none(), "existing run row must get NULL label");
    }

    // Catches the "guard defined but never wired into connect()" regression — the test
    // above calls the guard directly and would pass even if Step 4's one-line wiring is
    // forgotten. This goes through the real connect() path instead.
    #[tokio::test]
    async fn connect_applies_run_metrics_worker_id_migration() {
        let pool = connect("sqlite::memory:").await.expect("connect");
        let has_col: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'worker_id'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            has_col, 1,
            "connect() must apply migration 0008 (worker_id column)"
        );
    }

    #[tokio::test]
    async fn connect_applies_settings_migration() {
        let pool = connect("sqlite::memory:").await.expect("connect");
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='settings'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            has, 1,
            "connect() must create the settings table (migration 0017)"
        );
    }

    /// migration 0014: add `branch` to `run_group_metrics` (Rust-guarded ADD COLUMN).
    /// Verifies:
    ///   (1) the real ALTER TABLE branch runs on first call,
    ///   (2) the no-op branch runs on second call (idempotent),
    ///   (3) a pre-existing 4-column row reads back with branch == '' (backfill semantics).
    #[tokio::test]
    async fn ensure_run_group_metrics_branch_is_idempotent_and_backfills() {
        // Build a pool with only migration 0010 applied (run_group_metrics without branch),
        // so the first guard call takes the real ALTER TABLE path.
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0010)
            .execute(&pool)
            .await
            .unwrap();

        // Insert one 4-column row (the pre-migration shape: no branch column).
        sqlx::query(
            "INSERT INTO run_group_metrics(run_id, step_id, hdr_histogram, count) VALUES(?,?,?,?)",
        )
        .bind("R1")
        .bind("p1")
        .bind(vec![0u8]) // minimal blob placeholder
        .bind(3_i64)
        .execute(&pool)
        .await
        .unwrap();

        // First call: adds the `branch` column with DEFAULT ''.
        ensure_run_group_metrics_branch(&pool)
            .await
            .expect("first call");
        // Second call: guard sees column present → no-op (idempotent).
        ensure_run_group_metrics_branch(&pool)
            .await
            .expect("idempotent second call");

        // Column must exist exactly once.
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_group_metrics') WHERE name = 'branch'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "branch column must exist exactly once after guard");

        // Pre-existing row must read back with branch == '' (backfill = page semantics).
        let (count, branch): (i64, String) = sqlx::query_as(
            "SELECT count, branch FROM run_group_metrics WHERE run_id='R1' AND step_id='p1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 3, "pre-existing row count must be preserved");
        assert_eq!(
            branch, "",
            "pre-existing row must get branch='' (page, backfill)"
        );
    }

    #[tokio::test]
    async fn migration_0016_is_idempotent() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query(MIGRATION_SQL_0016)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0016)
            .execute(&pool)
            .await
            .unwrap(); // CREATE IF NOT EXISTS: no-op
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_active_vu_metrics")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn migration_0027_is_idempotent() {
        let pool = connect("sqlite::memory:").await.unwrap();
        sqlx::query(MIGRATION_SQL_0027)
            .execute(&pool)
            .await
            .unwrap(); // connect()가 이미 한 번 적용 — CREATE IF NOT EXISTS: no-op
        for table in ["run_section_step_metrics", "run_section_outcomes"] {
            let n: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(n, 0);
        }
    }

    #[tokio::test]
    async fn opens_and_migrates_in_memory() {
        let pool = connect("sqlite::memory:").await.expect("connect");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scenarios")
            .fetch_one(&pool)
            .await
            .expect("query");
        assert_eq!(count, 0);
    }

    #[test]
    fn now_ms_is_positive_and_recent() {
        let t = super::now_ms();
        assert!(
            t > 1_700_000_000_000,
            "now_ms should be a ms-epoch timestamp"
        );
    }

    /// FK enforcement must be ON: inserting a run with a non-existent scenario_id must fail.
    #[tokio::test]
    async fn foreign_keys_enforced() {
        let db = connect("sqlite::memory:").await.unwrap();
        // Verify the pragma is actually ON.
        let fk_on: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(fk_on, 1, "PRAGMA foreign_keys must be 1 after connect()");
        // scenario_id 'NOPE' does not exist in scenarios — only the FK should cause failure.
        let res = sqlx::query(
            "INSERT INTO runs \
             (id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES ('r1', 'NOPE', '', '{}', '{}', 'pending', 0)",
        )
        .execute(&db)
        .await;
        assert!(
            res.is_err(),
            "FK violation should be rejected when foreign_keys=ON"
        );
    }

    #[tokio::test]
    async fn ensure_runs_auto_stop_json_is_idempotent() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();
        ensure_runs_auto_stop_json(&pool).await.expect("first call");
        ensure_runs_auto_stop_json(&pool)
            .await
            .expect("idempotent second call");
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'auto_stop_json'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "guard must not duplicate the column");
    }

    #[tokio::test]
    async fn ensure_scenarios_group_name_is_idempotent() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();
        ensure_scenarios_group_name(&pool)
            .await
            .expect("first call");
        ensure_scenarios_group_name(&pool)
            .await
            .expect("idempotent second call");
        let has: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('scenarios') WHERE name = 'group_name'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(has, 1, "guard must not duplicate the column");
    }

    #[tokio::test]
    async fn ensure_failure_fields_is_idempotent_and_null_for_old_rows() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES('S1','n','y',1,1,1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES('R1','S1','y','{}','{}','completed',1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        // 옛 창 행 — 칸을 더하기 전에 만든다.
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,count,error_count,hdr_histogram,status_counts) \
             VALUES('R1',1,'S',1,0,x'00','{}')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let has = |pool: sqlx::SqlitePool| async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'failure_fields_snapshot'",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        assert_eq!(has(pool.clone()).await, 0);
        ensure_failure_fields(&pool).await.unwrap();
        ensure_failure_fields(&pool).await.unwrap();
        assert_eq!(has(pool.clone()).await, 1);
        let v: Option<String> =
            sqlx::query_scalar("SELECT failure_fields_snapshot FROM runs WHERE id='R1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, None, "옛 줄은 NULL");
        // 창 칸 열과 값 사전 표 — 두 번 불러도 열 하나·표 하나, 옛 창 행은 NULL.
        let n_col: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name = 'failure_fields'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n_col, 1);
        let n_tab: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='run_failure_field_values'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n_tab, 1);
        let w: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT failure_fields FROM run_metrics WHERE run_id='R1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(w, None, "옛 창 행은 NULL");
    }

    #[tokio::test]
    async fn ensure_request_mix_snapshot_is_idempotent_and_null_for_old_rows() {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::query(MIGRATION_SQL_0001)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES('S1','n','y',1,1,1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES('R1','S1','y','{}','{}','completed',1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        ensure_runs_request_mix_snapshot(&pool).await.unwrap();
        ensure_runs_request_mix_snapshot(&pool).await.unwrap();
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'request_mix_snapshot'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n, 1);
        let v: Option<String> =
            sqlx::query_scalar("SELECT request_mix_snapshot FROM runs WHERE id='R1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, None, "옛 줄은 NULL");
    }
}
