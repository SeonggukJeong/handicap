use std::collections::HashMap;

use serde::Serialize;
use sqlx::Row;

use super::Db;

pub struct MetricRow {
    pub run_id: String,
    pub ts_second: i64,
    pub step_id: String,
    pub worker_id: String, // A3b: per-worker keying so N workers' windows coexist
    pub count: i64,
    pub error_count: i64,
    pub hdr_histogram: Vec<u8>,
    pub status_counts: String,
    /// None = 옛 워커(칸 NULL), Some(빈 벡터) = 실패 없음(길이 0 BLOB), Some(bytes) = V2 직렬화.
    pub failed_hdr_histogram: Option<Vec<u8>>,
    /// None = 옛 부하기·걸러진 창(기록 없음), Some = JSON 객체 글자(빈 맵 `{}` = 실패 없음).
    pub failure_kinds: Option<String>,
    /// 거른 `FailureFields`의 prost 바이트. None = 칸 없는 스텝·실패 없는 창·옛 부하기·걸러진 창.
    /// (`WindowWithHdr`에는 두지 않는다 — 읽기는 `failure_field_cells` 스트림으로만.)
    pub failure_fields: Option<Vec<u8>>,
}

/// 값 사전 한 줄 — 부하기가 처음 본 값에 붙인 번호와 글자. 열쇠 `(run_id, step_id, worker_id, slot, id)`.
#[derive(Clone, PartialEq, Eq)]
pub struct FailureValueRow {
    pub run_id: String,
    pub worker_id: String,
    pub step_id: String,
    pub slot: i64,
    pub id: i64,
    pub text: String,
    pub truncated: bool,
}

/// 값 글자는 서버가 돌려준 것이라 로그에 나오면 안 된다 — 글자 수만.
impl std::fmt::Debug for FailureValueRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FailureValueRow")
            .field("run_id", &self.run_id)
            .field("worker_id", &self.worker_id)
            .field("step_id", &self.step_id)
            .field("slot", &self.slot)
            .field("id", &self.id)
            .field("chars", &self.text.chars().count())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// `failure_field_cells`가 흘려 주는 창 한 칸.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldCellRow {
    pub ts_second: i64,
    pub step_id: String,
    pub worker_id: String,
    pub error_count: i64,
    pub failure_fields: Option<Vec<u8>>,
}

/// 창마다 한 행 — `run_metrics`와 같은 열쇠. 본문까지 응답 시간 분포(와이어 `body_hdr_histogram`).
pub struct BodyMetricRow {
    pub run_id: String,
    pub ts_second: i64,
    pub step_id: String,
    pub worker_id: String,
    pub hdr_histogram: Vec<u8>,
    /// None = 칸 NULL, Some(빈 벡터) = 실패 없음, Some(bytes) = V2 직렬화.
    pub failed_hdr_histogram: Option<Vec<u8>>,
}

pub async fn insert_batch(db: &Db, rows: &[MetricRow]) -> sqlx::Result<()> {
    insert_batch_with_body(db, rows, &[]).await
}

pub async fn insert_batch_with_body(
    db: &Db,
    rows: &[MetricRow],
    body_rows: &[BodyMetricRow],
) -> sqlx::Result<()> {
    insert_batch_with_fields(db, rows, body_rows, &[]).await
}

/// `insert_batch_with_body` + 값 사전 항목 — 창과 사전은 한 트랜잭션(둘 중 하나만 남지 않는다).
/// 사전 항목만 든 배치(창 없음)도 저장한다.
pub async fn insert_batch_with_fields(
    db: &Db,
    rows: &[MetricRow],
    body_rows: &[BodyMetricRow],
    values: &[FailureValueRow],
) -> sqlx::Result<()> {
    if rows.is_empty() && body_rows.is_empty() && values.is_empty() {
        return Ok(());
    }
    // Each window is a complete per-second snapshot emitted once per worker. A duplicate
    // (run_id,ts_second,step_id,worker_id) key can only come from an at-least-once gRPC
    // resend after reconnect (Slice 6) and carries identical data — keep-first per worker
    // is idempotent. Distinct worker_id rows coexist; read-time merge (report.rs /
    // metrics::summary) sums them. (Contrast run_loop_metrics, which accumulates because
    // those are incremental deltas, not snapshots.)
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,worker_id,count,error_count,hdr_histogram,status_counts,failed_hdr_histogram,failure_kinds,failure_fields) \
             VALUES(?,?,?,?,?,?,?,?,?,?,?) \
             ON CONFLICT(run_id,ts_second,step_id,worker_id) DO NOTHING",
        )
        .bind(&r.run_id)
        .bind(r.ts_second)
        .bind(&r.step_id)
        .bind(&r.worker_id)
        .bind(r.count)
        .bind(r.error_count)
        .bind(&r.hdr_histogram)
        .bind(&r.status_counts)
        .bind(r.failed_hdr_histogram.as_deref())
        .bind(r.failure_kinds.as_deref())
        .bind(r.failure_fields.as_deref())
        .execute(&mut *tx)
        .await?;
    }
    for b in body_rows {
        sqlx::query(
            "INSERT INTO run_metrics_body(run_id,ts_second,step_id,worker_id,hdr_histogram,failed_hdr_histogram) \
             VALUES(?,?,?,?,?,?) \
             ON CONFLICT(run_id,ts_second,step_id,worker_id) DO NOTHING",
        )
        .bind(&b.run_id)
        .bind(b.ts_second)
        .bind(&b.step_id)
        .bind(&b.worker_id)
        .bind(&b.hdr_histogram)
        .bind(b.failed_hdr_histogram.as_deref())
        .execute(&mut *tx)
        .await?;
    }
    for v in values {
        // 같은 열쇠는 부하기가 다시 보낸 같은 값(at-least-once)이라 처음 것을 둔다.
        sqlx::query(
            "INSERT OR IGNORE INTO run_failure_field_values(run_id,worker_id,step_id,slot,id,text,truncated) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind(&v.run_id)
        .bind(&v.worker_id)
        .bind(&v.step_id)
        .bind(v.slot)
        .bind(v.id)
        .bind(&v.text)
        .bind(v.truncated)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// 창 칸을 `(ts_second, step_id, worker_id)` 순으로 한 행씩 흘려 보낸다 — 행을 쌓지 않는다
/// (칸이 run 길이 × 스텝 수만큼 있어 `fetch_all`이면 한꺼번에 메모리에 오른다).
/// `range` = `[lo, hi)`(초). 호출자는 스냅샷이 있을 때만 부른다.
pub fn failure_field_cells<'a>(
    db: &'a Db,
    run_id: &'a str,
    range: Option<(i64, i64)>,
) -> impl futures::Stream<Item = sqlx::Result<FieldCellRow>> + 'a {
    use futures::StreamExt;
    let sql = if range.is_some() {
        "SELECT ts_second, step_id, worker_id, error_count, failure_fields FROM run_metrics \
         WHERE run_id = ? AND ts_second >= ? AND ts_second < ? \
         ORDER BY ts_second, step_id, worker_id"
    } else {
        "SELECT ts_second, step_id, worker_id, error_count, failure_fields FROM run_metrics \
         WHERE run_id = ? ORDER BY ts_second, step_id, worker_id"
    };
    let mut q = sqlx::query(sql).bind(run_id);
    if let Some((lo, hi)) = range {
        q = q.bind(lo).bind(hi);
    }
    q.fetch(db).map(|r| {
        r.map(|row| FieldCellRow {
            ts_second: row.get("ts_second"),
            step_id: row.get("step_id"),
            worker_id: row.get("worker_id"),
            error_count: row.get("error_count"),
            failure_fields: row.get("failure_fields"),
        })
    })
}

/// 한 스텝의 값 사전 전부(두 슬롯) — `worker_id, slot, id` 순.
pub async fn failure_values_for_step(
    db: &Db,
    run_id: &str,
    step_id: &str,
) -> sqlx::Result<Vec<FailureValueRow>> {
    let rows = sqlx::query(
        "SELECT run_id, worker_id, step_id, slot, id, text, truncated FROM run_failure_field_values \
         WHERE run_id = ? AND step_id = ? ORDER BY worker_id, slot, id",
    )
    .bind(run_id)
    .bind(step_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| FailureValueRow {
            run_id: r.get("run_id"),
            worker_id: r.get("worker_id"),
            step_id: r.get("step_id"),
            slot: r.get("slot"),
            id: r.get("id"),
            text: r.get("text"),
            truncated: r.get("truncated"),
        })
        .collect())
}

/// 메모리 표를 떠난 run의 스냅샷 글자. `Ok(None)` = run 행이 없거나 스냅샷 NULL.
pub async fn stored_failure_fields_snapshot(db: &Db, run_id: &str) -> sqlx::Result<Option<String>> {
    let v: Option<Option<String>> =
        sqlx::query_scalar("SELECT failure_fields_snapshot FROM runs WHERE id = ?")
            .bind(run_id)
            .fetch_optional(db)
            .await?;
    Ok(v.flatten())
}

#[derive(Debug, Serialize)]
pub struct MetricSummary {
    pub run_id: String,
    pub windows: Vec<WindowSummary>,
}

#[derive(Debug, Serialize)]
pub struct WindowSummary {
    pub ts_second: i64,
    pub step_id: String,
    pub count: i64,
    pub error_count: i64,
    pub status_counts: HashMap<String, u64>,
}

pub async fn summary(db: &Db, run_id: &str) -> sqlx::Result<MetricSummary> {
    // Per-worker rows (A3b): merge by (ts_second, step_id). status_counts is per-row
    // JSON so it can't be SUMmed in SQL — fold in Rust. ORDER guarantees deterministic
    // grouping; output shape is unchanged (no worker_id exposed — UI MetricSummarySchema).
    let rows = sqlx::query(
        "SELECT ts_second, step_id, count, error_count, status_counts \
         FROM run_metrics WHERE run_id = ? ORDER BY ts_second, step_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;

    use std::collections::BTreeMap;
    let mut acc: BTreeMap<(i64, String), WindowSummary> = BTreeMap::new();
    for r in rows {
        let ts: i64 = r.get("ts_second");
        let step: String = r.get("step_id");
        let count: i64 = r.get("count");
        let errors: i64 = r.get("error_count");
        let status_json: String = r.get("status_counts");
        let parsed: HashMap<String, u64> = serde_json::from_str(&status_json).unwrap_or_default();
        let w = acc
            .entry((ts, step.clone()))
            .or_insert_with(|| WindowSummary {
                ts_second: ts,
                step_id: step,
                count: 0,
                error_count: 0,
                status_counts: HashMap::new(),
            });
        w.count += count;
        w.error_count += errors;
        for (k, v) in parsed {
            *w.status_counts.entry(k).or_insert(0) += v;
        }
    }

    Ok(MetricSummary {
        run_id: run_id.to_string(),
        windows: acc.into_values().collect(),
    })
}

#[derive(Debug)]
pub struct WindowWithHdr {
    pub ts_second: i64,
    pub step_id: String,
    pub worker_id: String, // A3b: separate row per worker; build_report merges by (ts,step)
    pub count: i64,
    pub error_count: i64,
    pub status_counts: String, // raw JSON text — same as the column
    pub hdr_histogram: Vec<u8>,
    pub failed_hdr_histogram: Option<Vec<u8>>,
    /// DB 글자 그대로(NULL = 기록 없음).
    pub failure_kinds: Option<String>,
}

pub async fn windows_with_hdr(
    db: &Db,
    run_id: &str,
    basis: crate::latency_basis::LatencyBasis,
) -> sqlx::Result<Vec<WindowWithHdr>> {
    use crate::latency_basis::LatencyBasis;
    if basis == LatencyBasis::Body {
        return windows_with_body_hdr(db, run_id).await;
    }
    let rows = sqlx::query(
        "SELECT ts_second, step_id, worker_id, count, error_count, status_counts, hdr_histogram, failed_hdr_histogram, failure_kinds \
         FROM run_metrics WHERE run_id = ? ORDER BY ts_second, step_id, worker_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| WindowWithHdr {
            ts_second: r.get("ts_second"),
            step_id: r.get("step_id"),
            worker_id: r.get("worker_id"),
            count: r.get("count"),
            error_count: r.get("error_count"),
            status_counts: r.get("status_counts"),
            hdr_histogram: r.get("hdr_histogram"),
            failed_hdr_histogram: r.get("failed_hdr_histogram"),
            failure_kinds: r.get("failure_kinds"),
        })
        .collect())
}

/// 본문까지 기준: 건수·상태 코드는 `run_metrics`, 분포 둘은 `run_metrics_body`. 본문까지 행이 없는 창은
/// 빈 분포 + 빈 실패 분포(옛 워커 행이 아님)로 돌려주고 호출당 한 번 경고한다.
async fn windows_with_body_hdr(db: &Db, run_id: &str) -> sqlx::Result<Vec<WindowWithHdr>> {
    let rows = sqlx::query(
        "SELECT m.ts_second AS ts_second, m.step_id AS step_id, m.worker_id AS worker_id, \
                m.count AS count, m.error_count AS error_count, m.status_counts AS status_counts, \
                m.failure_kinds AS failure_kinds, \
                b.hdr_histogram AS body_hdr, b.failed_hdr_histogram AS body_failed, \
                (b.run_id IS NOT NULL) AS has_body \
         FROM run_metrics m LEFT JOIN run_metrics_body b \
           ON b.run_id = m.run_id AND b.ts_second = m.ts_second \
          AND b.step_id = m.step_id AND b.worker_id = m.worker_id \
         WHERE m.run_id = ? ORDER BY m.ts_second, m.step_id, m.worker_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    let mut missing = 0usize;
    let out: Vec<WindowWithHdr> = rows
        .into_iter()
        .map(|r| {
            let has_body: bool = r.get("has_body");
            let (hdr, failed) = if has_body {
                (r.get("body_hdr"), r.get("body_failed"))
            } else {
                missing += 1;
                (Vec::new(), Some(Vec::new()))
            };
            WindowWithHdr {
                ts_second: r.get("ts_second"),
                step_id: r.get("step_id"),
                worker_id: r.get("worker_id"),
                count: r.get("count"),
                error_count: r.get("error_count"),
                status_counts: r.get("status_counts"),
                hdr_histogram: hdr,
                failed_hdr_histogram: failed,
                failure_kinds: r.get("failure_kinds"),
            }
        })
        .collect();
    if missing > 0 {
        tracing::warn!(
            run_id,
            missing,
            "본문까지 분포가 없는 창이 있어 빈 분포로 읽는다"
        );
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyCoverage {
    None,
    Partial,
    Full,
}

/// `run_metrics_body` 행 수와 `run_metrics` 행 수 비교(행은 읽어 오지 않는다).
pub async fn body_coverage(db: &Db, run_id: &str) -> sqlx::Result<BodyCoverage> {
    let (body, all): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM run_metrics_body WHERE run_id = ?1), \
                (SELECT COUNT(*) FROM run_metrics WHERE run_id = ?1)",
    )
    .bind(run_id)
    .fetch_one(db)
    .await?;
    Ok(if body == 0 {
        BodyCoverage::None
    } else if body == all {
        BodyCoverage::Full
    } else {
        BodyCoverage::Partial
    })
}

/// 그 run의 가장 이른 메트릭 초(`run_metrics`). 행이 없으면 `None`.
pub async fn first_metric_second(db: &Db, run_id: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT MIN(ts_second) FROM run_metrics WHERE run_id = ?")
        .bind(run_id)
        .fetch_one(db)
        .await
}

/// 그 run에 `run_metrics_body` 행이 하나라도 있는가(`body_coverage`가 `None`이 아닌 것과 같다).
pub async fn has_body_rows(db: &Db, run_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM run_metrics_body WHERE run_id = ?1)")
        .bind(run_id)
        .fetch_one(db)
        .await
}

#[derive(Debug, Clone)]
pub struct LoopMetricRow {
    pub run_id: String,
    pub step_id: String,
    pub loop_index: i64, // u32 stored as i64 (SQLite INTEGER); overflow = 4294967295
    pub count: i64,
    pub error_count: i64,
}

pub async fn insert_loop_batch(db: &Db, rows: &[LoopMetricRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // Single tx, individual upserts to handle late repeated keys.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_loop_metrics(run_id,step_id,loop_index,count,error_count) \
             VALUES(?,?,?,?,?) \
             ON CONFLICT(run_id,step_id,loop_index) DO UPDATE SET \
               count = count + excluded.count, \
               error_count = error_count + excluded.error_count",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(r.loop_index)
        .bind(r.count)
        .bind(r.error_count)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn loop_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<LoopMetricRow>> {
    let rows = sqlx::query(
        "SELECT step_id, loop_index, count, error_count FROM run_loop_metrics \
         WHERE run_id = ? ORDER BY step_id, loop_index",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| LoopMetricRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            loop_index: r.get("loop_index"),
            count: r.get("count"),
            error_count: r.get("error_count"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct IfBranchRow {
    pub run_id: String,
    pub step_id: String, // the `if` node's id
    pub branch: String,  // "then" | "elif_0".. | "else" | "none"
    pub count: i64,
}

pub async fn insert_if_branch_batch(db: &Db, rows: &[IfBranchRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // Single tx, individual upserts: branch deltas are incremental counts (like
    // run_loop_metrics), so accumulate on conflict.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_if_metrics(run_id,step_id,branch,count) \
             VALUES(?,?,?,?) \
             ON CONFLICT(run_id,step_id,branch) DO UPDATE SET \
               count = count + excluded.count",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(&r.branch)
        .bind(r.count)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn if_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<IfBranchRow>> {
    // ORDER BY branch is lexicographic TEXT — fine for counts; the UI re-sorts
    // then < elif_n < else < none for display (BranchStatsTable::branchRank).
    let rows = sqlx::query(
        "SELECT step_id, branch, count FROM run_if_metrics \
         WHERE run_id = ? ORDER BY step_id, branch",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| IfBranchRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            branch: r.get("branch"),
            count: r.get("count"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct ErrorKindRow {
    pub run_id: String,
    pub step_id: String,
    pub kind: String, // spec 2026-08-01 §3.1 snake_case 8종 (connect_refused 등)
    pub count: i64,
}

pub async fn insert_error_kind_batch(db: &Db, rows: &[ErrorKindRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // Single tx, individual upserts: kind deltas are incremental counts (like
    // run_if_metrics), so accumulate on conflict.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_error_kind_metrics(run_id,step_id,kind,count) \
             VALUES(?,?,?,?) \
             ON CONFLICT(run_id,step_id,kind) DO UPDATE SET \
               count = count + excluded.count",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(&r.kind)
        .bind(r.count)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn error_kind_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<ErrorKindRow>> {
    let rows = sqlx::query(
        "SELECT step_id, kind, count FROM run_error_kind_metrics \
         WHERE run_id = ? ORDER BY step_id, kind",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ErrorKindRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            kind: r.get("kind"),
            count: r.get("count"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct LoopExitRow {
    pub run_id: String,
    pub step_id: String,  // loop 스텝 id
    pub pass_bucket: i64, // 1..=20, 21 = "21번째 이후"
    pub outcome: i64,     // 0 완료 · 1 중단 · 2 마치지 못함
    pub count: i64,
    pub pass_sum: i64,
}

pub async fn insert_loop_exit_batch(db: &Db, rows: &[LoopExitRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // 델타 누적(run_error_kind_metrics 동형) — 워커·flush마다의 증분을 더한다.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_loop_exit_metrics(run_id,step_id,pass_bucket,outcome,count,pass_sum) \
             VALUES(?,?,?,?,?,?) \
             ON CONFLICT(run_id,step_id,pass_bucket,outcome) DO UPDATE SET \
               count = count + excluded.count, \
               pass_sum = pass_sum + excluded.pass_sum",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(r.pass_bucket)
        .bind(r.outcome)
        .bind(r.count)
        .bind(r.pass_sum)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn loop_exit_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<LoopExitRow>> {
    let rows = sqlx::query(
        "SELECT step_id, pass_bucket, outcome, count, pass_sum FROM run_loop_exit_metrics \
         WHERE run_id = ? ORDER BY step_id, pass_bucket, outcome",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| LoopExitRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            pass_bucket: r.get("pass_bucket"),
            outcome: r.get("outcome"),
            count: r.get("count"),
            pass_sum: r.get("pass_sum"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct GroupMetricRow {
    pub run_id: String,
    pub step_id: String, // the `parallel` node's id
    pub branch: String,  // "" = page (whole block), else the branch name
    pub hdr_histogram: Vec<u8>,
    pub count: i64,
}

pub async fn insert_group_batch(db: &Db, rows: &[GroupMetricRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // Append-only: each row is a delta HDR; build_report merges by (step_id, branch). No PK —
    // metric batches are delivered once (no mid-run resend), so no dedup key is needed.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_group_metrics(run_id,step_id,branch,hdr_histogram,count) VALUES(?,?,?,?,?)",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(&r.branch)
        .bind(&r.hdr_histogram)
        .bind(r.count)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn group_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<GroupMetricRow>> {
    let rows = sqlx::query(
        "SELECT step_id, branch, hdr_histogram, count FROM run_group_metrics \
         WHERE run_id = ? ORDER BY step_id, branch",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| GroupMetricRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            branch: r.get("branch"),
            hdr_histogram: r.get("hdr_histogram"),
            count: r.get("count"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct PhaseMetricRow {
    pub run_id: String,
    pub step_id: String,
    pub phase: String,
    pub hdr_histogram: Vec<u8>,
    pub count: i64,
}

pub async fn insert_phase_batch(db: &Db, rows: &[PhaseMetricRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    // Append-only: each row is a delta HDR; build_report merges by (step_id, phase). No PK —
    // metric batches are delivered once (no mid-run resend), so no dedup key is needed.
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_phase_metrics(run_id,step_id,phase,hdr_histogram,count) VALUES(?,?,?,?,?)",
        )
        .bind(&r.run_id)
        .bind(&r.step_id)
        .bind(&r.phase)
        .bind(&r.hdr_histogram)
        .bind(r.count)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn phase_breakdown(db: &Db, run_id: &str) -> sqlx::Result<Vec<PhaseMetricRow>> {
    let rows = sqlx::query(
        "SELECT step_id, phase, hdr_histogram, count FROM run_phase_metrics \
         WHERE run_id = ? ORDER BY step_id, phase",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| PhaseMetricRow {
            run_id: run_id.to_string(),
            step_id: r.get("step_id"),
            phase: r.get("phase"),
            hdr_histogram: r.get("hdr_histogram"),
            count: r.get("count"),
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct ActiveVuRow {
    pub run_id: String,
    pub ts_second: i64,
    pub desired: i64,
    pub actual: i64,
    pub worker_id: String, // L5: per-worker keying so N curves' samples coexist; read SUMs.
}

pub async fn insert_active_vu_batch(db: &Db, rows: &[ActiveVuRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO run_active_vu_metrics(run_id,ts_second,worker_id,desired,actual) VALUES(?,?,?,?,?) \
             ON CONFLICT(run_id,ts_second,worker_id) DO UPDATE SET desired=excluded.desired, actual=excluded.actual",
        )
        .bind(&r.run_id)
        .bind(r.ts_second)
        .bind(&r.worker_id)
        .bind(r.desired)
        .bind(r.actual)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Per-worker active-VU rows (NOT SUM-merged), for the curve fan-out breakdown.
/// Excludes the legacy `''` worker_id (migration 0018 backfill / SUM-read output) —
/// production ingest always writes a non-empty worker_id. Ordered worker_id, ts_second.
pub async fn active_vu_by_worker(db: &Db, run_id: &str) -> sqlx::Result<Vec<ActiveVuRow>> {
    let rows = sqlx::query(
        "SELECT ts_second, worker_id, desired, actual \
         FROM run_active_vu_metrics WHERE run_id = ? AND worker_id <> '' \
         ORDER BY worker_id, ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ActiveVuRow {
            run_id: run_id.to_string(),
            ts_second: r.get("ts_second"),
            worker_id: r.get("worker_id"),
            desired: r.get("desired"),
            actual: r.get("actual"),
        })
        .collect())
}

/// running run의 마지막 메트릭 윈도 wall-clock unix초(MAX(ts_second))를 scenario 단위로
/// 한 번에. running 서브쿼리로 좁혀 동적 IN-바인딩을 피한다. running run이 0이거나 그 run의
/// 메트릭이 0이면 맵에 부재(→ 핸들러가 None). G1b 목록 stall 배지의 raw 신호(advisory-only).
pub async fn last_metric_ts_by_scenario(
    db: &Db,
    scenario_id: &str,
) -> sqlx::Result<HashMap<String, i64>> {
    let rows = sqlx::query(
        "SELECT run_id, MAX(ts_second) AS last_ts \
         FROM run_metrics \
         WHERE run_id IN (SELECT id FROM runs WHERE scenario_id = ? AND status = 'running') \
         GROUP BY run_id",
    )
    .bind(scenario_id)
    .fetch_all(db)
    .await?;
    let mut map = HashMap::new();
    for r in rows {
        let run_id: String = r.get("run_id");
        let last_ts: i64 = r.get("last_ts");
        map.insert(run_id, last_ts);
    }
    Ok(map)
}

pub async fn active_vu_series(db: &Db, run_id: &str) -> sqlx::Result<Vec<ActiveVuRow>> {
    let rows = sqlx::query(
        "SELECT ts_second, SUM(desired) AS desired, SUM(actual) AS actual \
         FROM run_active_vu_metrics WHERE run_id = ? GROUP BY ts_second ORDER BY ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ActiveVuRow {
            run_id: run_id.to_string(),
            ts_second: r.get("ts_second"),
            desired: r.get("desired"),
            actual: r.get("actual"),
            worker_id: String::new(), // aggregated rows carry no single worker_id
        })
        .collect())
}

/// 초별 요청 수(모든 워커·스텝 합) — ts_second 오름차순. (ts_second, count)
pub async fn requests_by_second(db: &Db, run_id: &str) -> sqlx::Result<Vec<(i64, i64)>> {
    let rows = sqlx::query(
        "SELECT ts_second, SUM(count) AS n FROM run_metrics \
         WHERE run_id = ? GROUP BY ts_second ORDER BY ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get("ts_second"), r.get("n")))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    #[test]
    fn failure_value_row_debug_has_no_text() {
        let row = FailureValueRow {
            run_id: "R1".into(),
            worker_id: "W1".into(),
            step_id: "S1".into(),
            slot: 2,
            id: 7,
            text: "비밀응답SECRET".into(),
            truncated: true,
        };
        let dbg = format!("{row:?}");
        assert!(!dbg.contains("SECRET"), "{dbg}");
        assert!(!dbg.contains("비밀"), "{dbg}");
        assert!(dbg.contains("chars: 10"), "{dbg}");
    }

    async fn pool() -> Db {
        store::connect("sqlite::memory:")
            .await
            .expect("in-memory pool")
    }

    #[tokio::test]
    async fn has_body_rows_is_true_only_when_the_run_has_a_body_row() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES('S-h','t','version: 1\nname: t\nsteps: []\n',1,1,1)",
        )
        .execute(&db)
        .await
        .unwrap();
        for id in ["R-with", "R-without"] {
            sqlx::query(
                "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
                 VALUES(?,'S-h','y','{}','{}','completed',1)",
            )
            .bind(id)
            .execute(&db)
            .await
            .unwrap();
        }
        let row = |run: &str| MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: run.into(),
            ts_second: 100,
            step_id: "s".into(),
            worker_id: "".into(),
            count: 1,
            error_count: 0,
            hdr_histogram: vec![9],
            status_counts: "{}".into(),
            failed_hdr_histogram: None,
        };
        let body = BodyMetricRow {
            run_id: "R-with".into(),
            ts_second: 100,
            step_id: "s".into(),
            worker_id: "".into(),
            hdr_histogram: vec![9],
            failed_hdr_histogram: None,
        };
        insert_batch_with_body(&db, &[row("R-with"), row("R-without")], &[body])
            .await
            .unwrap();
        assert!(has_body_rows(&db, "R-with").await.unwrap());
        assert!(!has_body_rows(&db, "R-without").await.unwrap());
        assert!(!has_body_rows(&db, "R-absent").await.unwrap());
    }

    #[tokio::test]
    async fn insert_and_read_keep_failure_kinds() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES('S-k','t','version: 1\nname: t\nsteps: []\n',1,1,1)",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES('R-k','S-k','y','{}','{}','completed',1)",
        )
        .execute(&db)
        .await
        .unwrap();
        let mk = |step: &str, fk: Option<&str>| MetricRow {
            failure_fields: None,
            run_id: "R-k".into(),
            ts_second: 100,
            step_id: step.into(),
            worker_id: "".into(),
            count: 1,
            error_count: 1,
            hdr_histogram: vec![9],
            status_counts: "{}".into(),
            failed_hdr_histogram: None,
            failure_kinds: fk.map(str::to_string),
        };
        let body = |step: &str| BodyMetricRow {
            run_id: "R-k".into(),
            ts_second: 100,
            step_id: step.into(),
            worker_id: "".into(),
            hdr_histogram: vec![9],
            failed_hdr_histogram: None,
        };
        insert_batch_with_body(
            &db,
            &[
                mk("a", Some("{\"http_status\":1}")),
                mk("b", Some("{}")),
                mk("c", None),
            ],
            &[body("a"), body("b"), body("c")],
        )
        .await
        .unwrap();
        for basis in [
            crate::latency_basis::LatencyBasis::Header,
            crate::latency_basis::LatencyBasis::Body,
        ] {
            let got: Vec<(String, Option<String>)> = windows_with_hdr(&db, "R-k", basis)
                .await
                .unwrap()
                .into_iter()
                .map(|w| (w.step_id, w.failure_kinds))
                .collect();
            assert_eq!(
                got,
                vec![
                    ("a".to_string(), Some("{\"http_status\":1}".to_string())),
                    ("b".to_string(), Some("{}".to_string())),
                    ("c".to_string(), None),
                ],
                "{basis:?}"
            );
        }
    }

    #[tokio::test]
    async fn failed_hdr_roundtrips_none_empty_and_bytes() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES(?,?,?,?,?,?)",
        )
        .bind("S-f")
        .bind("test")
        .bind("version: 1\nname: test\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R-f")
        .bind("S-f")
        .bind("version: 1\nname: test\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        let mk = |step: &str, failed: Option<Vec<u8>>| MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: "R-f".into(),
            ts_second: 100,
            step_id: step.into(),
            worker_id: "".into(),
            count: 1,
            error_count: 0,
            hdr_histogram: vec![9],
            status_counts: "{}".into(),
            failed_hdr_histogram: failed,
        };
        insert_batch(
            &db,
            &[
                mk("a-none", None),
                mk("b-empty", Some(vec![])),
                mk("c-bytes", Some(vec![1, 2, 3])),
            ],
        )
        .await
        .unwrap();

        let got = windows_with_hdr(&db, "R-f", crate::latency_basis::LatencyBasis::Header)
            .await
            .unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].failed_hdr_histogram, None);
        assert_eq!(got[1].failed_hdr_histogram, Some(vec![]));
        assert_eq!(got[2].failed_hdr_histogram, Some(vec![1, 2, 3]));
        let nulls: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM run_metrics WHERE failed_hdr_histogram IS NULL",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(nulls, 1, "빈 벡터는 NULL이 아니라 길이 0 BLOB이다");
    }

    #[tokio::test]
    async fn requests_by_second_sums_workers_and_steps() {
        let db = pool().await;
        for (sid, rid) in [("S-q1", "R-q1"), ("S-q2", "R-q2")] {
            sqlx::query(
                "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
                 VALUES(?,?,?,?,?,?)",
            )
            .bind(sid)
            .bind("test")
            .bind("version: 1\nname: test\nsteps: []\n")
            .bind(1_i64)
            .bind(1_i64)
            .bind(1_i64)
            .execute(&db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
                 VALUES(?,?,?,?,?,?,?)",
            )
            .bind(rid)
            .bind(sid)
            .bind("version: 1\nname: test\nsteps: []\n")
            .bind("{}")
            .bind("{}")
            .bind("completed")
            .bind(1_i64)
            .execute(&db)
            .await
            .unwrap();
        }
        let mk = |run: &str, ts: i64, worker: &str, step: &str, count: i64| MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: run.into(),
            ts_second: ts,
            step_id: step.into(),
            worker_id: worker.into(),
            count,
            error_count: 0,
            hdr_histogram: vec![9],
            status_counts: "{}".into(),
            failed_hdr_histogram: None,
        };
        insert_batch(
            &db,
            &[
                mk("R-q1", 100, "w1", "a", 3),
                mk("R-q1", 100, "w2", "a", 4),
                mk("R-q1", 100, "w1", "b", 5),
                mk("R-q1", 102, "w1", "a", 7),
                mk("R-q2", 100, "w1", "a", 100),
            ],
        )
        .await
        .unwrap();
        assert_eq!(
            requests_by_second(&db, "R-q1").await.unwrap(),
            vec![(100, 12), (102, 7)]
        );
    }

    #[tokio::test]
    async fn migration_0028_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}?mode=rwc", dir.path().join("m.db").display());
        let first = store::connect(&url).await.unwrap();
        drop(first);
        let db = store::connect(&url).await.expect("second connect");
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('run_metrics') WHERE name='failed_hdr_histogram'",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn windows_with_hdr_returns_rows_in_order_with_hdr_bytes() {
        let db = pool().await;

        // 1) Insert a scenario (schema: id, name, yaml, created_at, updated_at, version)
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("test")
        .bind("version: 1\nname: test\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        // 2) Insert a run (schema: id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at)
        sqlx::query(
            "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R1")
        .bind("S1")
        .bind("version: 1\nname: test\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        // 3) Insert two metric windows out of order (verify ORDER BY).
        let rows = vec![
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R1".into(),
                ts_second: 101,
                step_id: "stepA".into(),
                worker_id: "".into(),
                count: 5,
                error_count: 0,
                hdr_histogram: vec![1, 2, 3, 4],
                status_counts: r#"{"200":5}"#.into(),
            },
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R1".into(),
                ts_second: 100,
                step_id: "stepA".into(),
                worker_id: "".into(),
                count: 3,
                error_count: 1,
                hdr_histogram: vec![5, 6, 7, 8],
                status_counts: r#"{"200":2,"500":1}"#.into(),
            },
        ];
        insert_batch(&db, &rows).await.unwrap();

        // 4) windows_with_hdr returns sorted by (ts_second, step_id) with hdr bytes intact.
        let got = windows_with_hdr(&db, "R1", crate::latency_basis::LatencyBasis::Header)
            .await
            .unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].ts_second, 100);
        assert_eq!(got[0].hdr_histogram, vec![5, 6, 7, 8]);
        assert_eq!(got[1].ts_second, 101);
        assert_eq!(got[1].hdr_histogram, vec![1, 2, 3, 4]);
    }

    #[tokio::test]
    async fn windows_with_hdr_returns_empty_for_unknown_run() {
        let db = pool().await;
        let got = windows_with_hdr(&db, "NOPE", crate::latency_basis::LatencyBasis::Header)
            .await
            .unwrap();
        assert!(got.is_empty());
    }

    #[tokio::test]
    async fn run_metrics_insert_is_idempotent_keep_first() {
        let db = pool().await;

        // FK: run_metrics.run_id REFERENCES runs(id), runs.scenario_id REFERENCES scenarios(id)
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES(?,?,?,?,?,?)",
        )
        .bind("S-idem")
        .bind("idem-scenario")
        .bind("version: 1\nname: idem\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R-idem")
        .bind("S-idem")
        .bind("version: 1\nname: idem\nsteps: []\n")
        .bind("{}")
        .bind("{}")
        .bind("completed")
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        // First insert: count=5, error_count=0
        let first = vec![MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: "R-idem".into(),
            ts_second: 1,
            step_id: "step-x".into(),
            worker_id: "".into(),
            count: 5,
            error_count: 0,
            hdr_histogram: vec![0xAA, 0xBB],
            status_counts: r#"{"200":5}"#.into(),
        }];
        insert_batch(&db, &first).await.unwrap();

        // Duplicate resend (same key, different payload — simulates at-least-once gRPC resend)
        let second = vec![MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: "R-idem".into(),
            ts_second: 1,
            step_id: "step-x".into(),
            worker_id: "".into(),
            count: 99,
            error_count: 7,
            hdr_histogram: vec![0xCC, 0xDD],
            status_counts: r#"{"200":99}"#.into(),
        }];
        insert_batch(&db, &second).await.unwrap();

        // Read back: must see the FIRST row (count=5), not the replaced (99) or accumulated (104)
        let got = summary(&db, "R-idem").await.unwrap();
        assert_eq!(got.windows.len(), 1);
        assert_eq!(
            got.windows[0].count, 5,
            "duplicate window resend must be ignored (keep-first), not summed or replaced"
        );
        assert_eq!(
            got.windows[0].error_count, 0,
            "error_count must remain from first insert"
        );
    }

    #[tokio::test]
    async fn loop_metrics_upsert_accumulates() {
        let db = pool().await;
        let rows = vec![
            LoopMetricRow {
                run_id: "r".into(),
                step_id: "s".into(),
                loop_index: 0,
                count: 3,
                error_count: 1,
            },
            LoopMetricRow {
                run_id: "r".into(),
                step_id: "s".into(),
                loop_index: 0,
                count: 2,
                error_count: 0,
            },
            LoopMetricRow {
                run_id: "r".into(),
                step_id: "s".into(),
                loop_index: 4_294_967_295,
                count: 7,
                error_count: 0,
            },
        ];
        insert_loop_batch(&db, &rows).await.unwrap();
        let got = loop_breakdown(&db, "r").await.unwrap();
        let m: std::collections::HashMap<(String, i64), (i64, i64)> = got
            .into_iter()
            .map(|r| ((r.step_id, r.loop_index), (r.count, r.error_count)))
            .collect();
        assert_eq!(m.get(&("s".into(), 0)), Some(&(5, 1))); // 3+2 / 1+0
        assert_eq!(m.get(&("s".into(), 4_294_967_295)), Some(&(7, 0)));
    }

    #[tokio::test]
    async fn run_metrics_per_worker_rows_coexist() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R").bind("S").bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}").bind("{}").bind("completed").bind(1_i64).execute(&db).await.unwrap();

        // Two workers emit the SAME (run_id, ts_second, step_id) window. Under A3a's
        // 3-column PK keep-first one would be dropped; with worker_id in the PK both
        // rows must survive.
        let rows = vec![
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R".into(),
                ts_second: 1,
                step_id: "s".into(),
                worker_id: "w-a".into(),
                count: 5,
                error_count: 0,
                hdr_histogram: vec![0xAA],
                status_counts: r#"{"200":5}"#.into(),
            },
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R".into(),
                ts_second: 1,
                step_id: "s".into(),
                worker_id: "w-b".into(),
                count: 3,
                error_count: 1,
                hdr_histogram: vec![0xBB],
                status_counts: r#"{"200":3}"#.into(),
            },
        ];
        insert_batch(&db, &rows).await.unwrap();

        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id='R'")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 2, "distinct worker_id rows must coexist");

        // Same worker_id resend (same key, different payload) -> keep-first per worker.
        let resend = vec![MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: "R".into(),
            ts_second: 1,
            step_id: "s".into(),
            worker_id: "w-a".into(),
            count: 99,
            error_count: 7,
            hdr_histogram: vec![0xCC],
            status_counts: r#"{"200":99}"#.into(),
        }];
        insert_batch(&db, &resend).await.unwrap();
        let again: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id='R'")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(
            again, 2,
            "duplicate worker key must be ignored (per-worker keep-first)"
        );
        let a_count: i64 = sqlx::query_scalar(
            "SELECT count FROM run_metrics WHERE run_id='R' AND worker_id='w-a'",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(a_count, 5, "w-a keeps first value, not replaced/summed");
    }

    #[tokio::test]
    async fn summary_merges_worker_rows() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id,name,yaml,created_at,updated_at,version) VALUES(?,?,?,?,?,?)",
        )
        .bind("S")
        .bind("n")
        .bind("version: 1\nname: n\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind("R").bind("S").bind("version: 1\nname: n\nsteps: []\n")
        .bind("{}").bind("{}").bind("running").bind(1_i64).execute(&db).await.unwrap();

        // Two workers, same (ts_second=1, step_id="s"); plus a distinct window.
        let rows = vec![
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R".into(),
                ts_second: 1,
                step_id: "s".into(),
                worker_id: "w-a".into(),
                count: 5,
                error_count: 0,
                hdr_histogram: vec![1],
                status_counts: r#"{"200":5}"#.into(),
            },
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R".into(),
                ts_second: 1,
                step_id: "s".into(),
                worker_id: "w-b".into(),
                count: 3,
                error_count: 2,
                hdr_histogram: vec![2],
                status_counts: r#"{"200":1,"500":2}"#.into(),
            },
            MetricRow {
                failure_fields: None,
                failure_kinds: None,
                failed_hdr_histogram: None,
                run_id: "R".into(),
                ts_second: 2,
                step_id: "s".into(),
                worker_id: "w-a".into(),
                count: 4,
                error_count: 0,
                hdr_histogram: vec![3],
                status_counts: r#"{"200":4}"#.into(),
            },
        ];
        insert_batch(&db, &rows).await.unwrap();

        let s = summary(&db, "R").await.unwrap();
        // ts=1 collapses two workers into one window; ts=2 stays one -> 2 windows total.
        assert_eq!(s.windows.len(), 2);
        let w1 = s.windows.iter().find(|w| w.ts_second == 1).unwrap();
        assert_eq!(w1.count, 8, "summed across workers");
        assert_eq!(w1.error_count, 2);
        assert_eq!(w1.status_counts.get("200").copied(), Some(6));
        assert_eq!(w1.status_counts.get("500").copied(), Some(2));
        let w2 = s.windows.iter().find(|w| w.ts_second == 2).unwrap();
        assert_eq!(w2.count, 4);
    }

    #[tokio::test]
    async fn if_metrics_upsert_accumulates() {
        let db = pool().await;
        let rows = vec![
            IfBranchRow {
                run_id: "r".into(),
                step_id: "if1".into(),
                branch: "then".into(),
                count: 3,
            },
            IfBranchRow {
                run_id: "r".into(),
                step_id: "if1".into(),
                branch: "then".into(),
                count: 2,
            },
            IfBranchRow {
                run_id: "r".into(),
                step_id: "if1".into(),
                branch: "none".into(),
                count: 7,
            },
        ];
        insert_if_branch_batch(&db, &rows).await.unwrap();
        let got = if_breakdown(&db, "r").await.unwrap();
        let m: std::collections::HashMap<(String, String), i64> = got
            .into_iter()
            .map(|r| ((r.step_id, r.branch), r.count))
            .collect();
        assert_eq!(m.get(&("if1".into(), "then".into())), Some(&5)); // 3+2 accumulate
        assert_eq!(m.get(&("if1".into(), "none".into())), Some(&7));
    }

    #[tokio::test]
    async fn phase_batch_inserts_and_reads_back() {
        let db = pool().await;
        let rows = vec![
            PhaseMetricRow {
                run_id: "R1".into(),
                step_id: "s1".into(),
                phase: "download".into(),
                hdr_histogram: vec![1, 2, 3],
                count: 5,
            },
            PhaseMetricRow {
                run_id: "R1".into(),
                step_id: "s1".into(),
                phase: "download".into(),
                hdr_histogram: vec![4, 5],
                count: 2,
            },
        ];
        insert_phase_batch(&db, &rows).await.expect("insert");
        let got = phase_breakdown(&db, "R1").await.expect("read");
        assert_eq!(got.len(), 2, "append-only: both delta rows coexist");
        assert!(got.iter().all(|r| r.phase == "download"));
    }

    #[tokio::test]
    async fn active_vu_insert_and_read_upserts_keep_last() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        insert_active_vu_batch(
            &db,
            &[
                ActiveVuRow {
                    run_id: "r1".into(),
                    ts_second: 100,
                    desired: 3,
                    actual: 2,
                    worker_id: "".into(),
                },
                ActiveVuRow {
                    run_id: "r1".into(),
                    ts_second: 101,
                    desired: 5,
                    actual: 5,
                    worker_id: "".into(),
                },
            ],
        )
        .await
        .unwrap();
        insert_active_vu_batch(
            &db,
            &[ActiveVuRow {
                run_id: "r1".into(),
                ts_second: 100,
                desired: 4,
                actual: 4,
                worker_id: "".into(),
            }],
        )
        .await
        .unwrap();
        let out = active_vu_series(&db, "r1").await.unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(
            (out[0].ts_second, out[0].desired, out[0].actual),
            (100, 4, 4)
        );
        assert_eq!(
            (out[1].ts_second, out[1].desired, out[1].actual),
            (101, 5, 5)
        );
    }

    #[tokio::test]
    async fn active_vu_worker_id_rows_coexist_and_sum() {
        let db = pool().await; // 기존 헬퍼 (metrics.rs:402; 기존 active_vu 테스트 :804가 이걸 씀)
        // run_active_vu_metrics는 FK 없음(0016 sql에 REFERENCES 없음) → run row 선행 불요.
        // 두 워커가 같은 (run, second)에 desired/actual 보고 → 공존 + SUM.
        insert_active_vu_batch(
            &db,
            &[ActiveVuRow {
                run_id: "r1".into(),
                ts_second: 5,
                desired: 12,
                actual: 11,
                worker_id: "w-a".into(),
            }],
        )
        .await
        .unwrap();
        insert_active_vu_batch(
            &db,
            &[ActiveVuRow {
                run_id: "r1".into(),
                ts_second: 5,
                desired: 28,
                actual: 27,
                worker_id: "w-b".into(),
            }],
        )
        .await
        .unwrap();
        let out = active_vu_series(&db, "r1").await.unwrap();
        assert_eq!(out.len(), 1, "SUM merge → one row per ts_second");
        assert_eq!(out[0].ts_second, 5);
        assert_eq!(out[0].desired, 40, "12 + 28");
        assert_eq!(out[0].actual, 38, "11 + 27");
    }

    #[tokio::test]
    async fn active_vu_n1_byte_identical_output() {
        let db = pool().await;
        // single worker → SUM over 1 row == the value itself (byte-identical, R11).
        insert_active_vu_batch(
            &db,
            &[ActiveVuRow {
                run_id: "r1".into(),
                ts_second: 3,
                desired: 7,
                actual: 6,
                worker_id: "w-a".into(),
            }],
        )
        .await
        .unwrap();
        // keep-last per worker: re-send same (run,sec,worker) updates in place.
        insert_active_vu_batch(
            &db,
            &[ActiveVuRow {
                run_id: "r1".into(),
                ts_second: 3,
                desired: 9,
                actual: 8,
                worker_id: "w-a".into(),
            }],
        )
        .await
        .unwrap();
        let out = active_vu_series(&db, "r1").await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(
            (out[0].desired, out[0].actual),
            (9, 8),
            "keep-last per worker"
        );
    }

    #[tokio::test]
    async fn last_metric_ts_by_scenario_returns_max_for_running_only() {
        let db = pool().await;
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES(?,?,?,?,?,?)",
        )
        .bind("S1")
        .bind("t")
        .bind("version: 1\nname: t\nsteps: []\n")
        .bind(1_i64)
        .bind(1_i64)
        .bind(1_i64)
        .execute(&db)
        .await
        .unwrap();

        // RUN_R: running + 메트릭(ts 100,250) / RUN_T: completed + 메트릭(999, 제외) / RUN_N: running + 메트릭 0(부재)
        for (id, status) in [
            ("RUN_R", "running"),
            ("RUN_T", "completed"),
            ("RUN_N", "running"),
        ] {
            sqlx::query(
                "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
                 VALUES(?,?,?,?,?,?,?)",
            )
            .bind(id)
            .bind("S1")
            .bind("version: 1\nname: t\nsteps: []\n")
            .bind("{}")
            .bind("{}")
            .bind(status)
            .bind(1_i64)
            .execute(&db)
            .await
            .unwrap();
        }
        insert_batch(
            &db,
            &[
                MetricRow {
                    failure_fields: None,
                    failure_kinds: None,
                    failed_hdr_histogram: None,
                    run_id: "RUN_R".into(),
                    ts_second: 100,
                    step_id: "s".into(),
                    worker_id: "".into(),
                    count: 5,
                    error_count: 0,
                    hdr_histogram: vec![],
                    status_counts: "{}".into(),
                },
                MetricRow {
                    failure_fields: None,
                    failure_kinds: None,
                    failed_hdr_histogram: None,
                    run_id: "RUN_R".into(),
                    ts_second: 250,
                    step_id: "s".into(),
                    worker_id: "".into(),
                    count: 3,
                    error_count: 0,
                    hdr_histogram: vec![],
                    status_counts: "{}".into(),
                },
                MetricRow {
                    failure_fields: None,
                    failure_kinds: None,
                    failed_hdr_histogram: None,
                    run_id: "RUN_T".into(),
                    ts_second: 999,
                    step_id: "s".into(),
                    worker_id: "".into(),
                    count: 1,
                    error_count: 0,
                    hdr_histogram: vec![],
                    status_counts: "{}".into(),
                },
            ],
        )
        .await
        .unwrap();

        let map = last_metric_ts_by_scenario(&db, "S1").await.unwrap();
        assert_eq!(map.get("RUN_R"), Some(&250)); // MAX over windows, running
        assert_eq!(map.get("RUN_T"), None); // terminal 제외(running 서브쿼리)
        assert_eq!(map.get("RUN_N"), None); // running이나 메트릭 0 → 부재
        assert_eq!(map.len(), 1);
    }

    #[tokio::test]
    async fn group_batch_appends_and_reads_back() {
        let db = pool().await;
        // run_group_metrics has no FK to runs, so no seed needed.
        let rows = vec![
            GroupMetricRow {
                run_id: "r1".into(),
                step_id: "p1".into(),
                branch: "".into(),
                hdr_histogram: vec![1, 2, 3],
                count: 4,
            },
            GroupMetricRow {
                run_id: "r1".into(),
                step_id: "p1".into(),
                branch: "".into(),
                hdr_histogram: vec![4, 5],
                count: 2,
            },
            GroupMetricRow {
                run_id: "r1".into(),
                step_id: "p1".into(),
                branch: "a".into(),
                hdr_histogram: vec![6],
                count: 1,
            },
        ];
        insert_group_batch(&db, &rows).await.unwrap();
        let read = group_breakdown(&db, "r1").await.unwrap();
        assert_eq!(read.len(), 3, "append-only keeps all delta rows");
        assert_eq!(
            read.iter()
                .filter(|r| r.branch.is_empty())
                .map(|r| r.count)
                .sum::<i64>(),
            6,
            "page deltas coexist"
        );
        assert!(
            read.iter().any(|r| r.branch == "a" && r.count == 1),
            "branch row persisted"
        );
        assert!(read.iter().all(|r| r.step_id == "p1"));
    }

    #[tokio::test]
    async fn active_vu_by_worker_groups_per_worker_and_excludes_legacy() {
        let db = pool().await;
        // run_active_vu_metrics는 FK 없음(migration 0016) — 직접 insert.
        insert_active_vu_batch(
            &db,
            &[
                ActiveVuRow {
                    run_id: "R1".into(),
                    ts_second: 100,
                    desired: 3,
                    actual: 2,
                    worker_id: "w-1".into(),
                },
                ActiveVuRow {
                    run_id: "R1".into(),
                    ts_second: 100,
                    desired: 2,
                    actual: 2,
                    worker_id: "w-0".into(),
                },
                ActiveVuRow {
                    run_id: "R1".into(),
                    ts_second: 101,
                    desired: 4,
                    actual: 4,
                    worker_id: "w-0".into(),
                },
                // legacy backfill sentinel (migration 0018) — must be excluded.
                ActiveVuRow {
                    run_id: "R1".into(),
                    ts_second: 100,
                    desired: 9,
                    actual: 9,
                    worker_id: "".into(),
                },
            ],
        )
        .await
        .unwrap();

        let rows = active_vu_by_worker(&db, "R1").await.unwrap();
        // '' excluded; ordered by worker_id then ts_second.
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (rows[0].worker_id.as_str(), rows[0].ts_second),
            ("w-0", 100)
        );
        assert_eq!(
            (rows[1].worker_id.as_str(), rows[1].ts_second),
            ("w-0", 101)
        );
        assert_eq!(
            (rows[2].worker_id.as_str(), rows[2].ts_second),
            ("w-1", 100)
        );
    }

    #[tokio::test]
    async fn error_kind_upsert_accumulates_deltas() {
        let db = pool().await; // 기존 pool() 헬퍼 — in-memory + 마이그레이션 포함이라 신규 테이블 생성됨 (리뷰 P4)
        let r = |c: i64| ErrorKindRow {
            run_id: "r1".into(),
            step_id: "s1".into(),
            kind: "connect_refused".into(),
            count: c,
        };
        insert_error_kind_batch(&db, &[r(2)]).await.unwrap();
        insert_error_kind_batch(&db, &[r(3)]).await.unwrap(); // 두 번째 flush delta
        let rows = error_kind_breakdown(&db, "r1").await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 5, "delta must accumulate on conflict");
        assert!(error_kind_breakdown(&db, "r2").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn loop_exit_upsert_accumulates_count_and_pass_sum() {
        let db = pool().await;
        let r = |bucket: i64, outcome: i64, c: i64, s: i64| LoopExitRow {
            run_id: "r1".into(),
            step_id: "l1".into(),
            pass_bucket: bucket,
            outcome,
            count: c,
            pass_sum: s,
        };
        insert_loop_exit_batch(&db, &[r(2, 0, 3, 6), r(21, 2, 1, 40)])
            .await
            .unwrap();
        insert_loop_exit_batch(&db, &[r(2, 0, 2, 4)]).await.unwrap(); // 다른 flush·다른 워커의 델타
        let rows = loop_exit_breakdown(&db, "r1").await.unwrap();
        let got: Vec<_> = rows
            .iter()
            .map(|x| (x.pass_bucket, x.outcome, x.count, x.pass_sum))
            .collect();
        assert_eq!(got, vec![(2, 0, 5, 10), (21, 2, 1, 40)]);
        assert!(loop_exit_breakdown(&db, "r2").await.unwrap().is_empty());
    }

    async fn seed_run_row(db: &Db, run_id: &str) {
        sqlx::query(
            "INSERT OR IGNORE INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES('S1','t','version: 1\nname: t\nsteps: []\n',1,1,1)",
        )
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO runs(id, scenario_id, scenario_yaml, profile_json, env_json, status, created_at) \
             VALUES(?,'S1','y','{}','{}','completed',1)",
        )
        .bind(run_id)
        .execute(db)
        .await
        .unwrap();
    }

    fn body_mk(run: &str, ts: i64, hdr: Vec<u8>, failed: Option<Vec<u8>>) -> BodyMetricRow {
        BodyMetricRow {
            run_id: run.into(),
            ts_second: ts,
            step_id: "a".into(),
            worker_id: "w".into(),
            hdr_histogram: hdr,
            failed_hdr_histogram: failed,
        }
    }

    fn hdr_mk(run: &str, ts: i64) -> MetricRow {
        MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: run.into(),
            ts_second: ts,
            step_id: "a".into(),
            worker_id: "w".into(),
            count: 4 + ts,
            error_count: 1,
            hdr_histogram: vec![1, 1, ts as u8],
            status_counts: r#"{"200":3,"500":1}"#.into(),
            failed_hdr_histogram: Some(vec![7, ts as u8]),
        }
    }

    #[tokio::test]
    async fn windows_with_hdr_reads_header_or_body_by_basis() {
        use crate::latency_basis::LatencyBasis;
        let db = pool().await;
        seed_run_row(&db, "RB").await;
        insert_batch_with_body(
            &db,
            &[hdr_mk("RB", 10), hdr_mk("RB", 11)],
            &[
                body_mk("RB", 10, vec![9, 9, 10], Some(vec![8, 10])),
                body_mk("RB", 11, vec![9, 9, 11], Some(vec![])),
            ],
        )
        .await
        .unwrap();
        let mut multi_h = [hdr_mk("RB", 12), hdr_mk("RB", 12)];
        multi_h[0].worker_id = String::new();
        multi_h[0].hdr_histogram = vec![1, 2, 3];
        multi_h[1].worker_id = "w2".into();
        multi_h[1].hdr_histogram = vec![4, 5, 6];
        let mut multi_b = [
            body_mk("RB", 12, vec![7, 7, 7], Some(vec![])),
            body_mk("RB", 12, vec![8, 8, 8], Some(vec![5])),
        ];
        multi_b[0].worker_id = String::new();
        multi_b[1].worker_id = "w2".into();
        insert_batch_with_body(&db, &multi_h, &multi_b)
            .await
            .unwrap();
        let h = windows_with_hdr(&db, "RB", LatencyBasis::Header)
            .await
            .unwrap();
        assert_eq!(h[0].hdr_histogram, vec![1, 1, 10]);
        assert_eq!(h[0].failed_hdr_histogram, Some(vec![7, 10]));
        let b = windows_with_hdr(&db, "RB", LatencyBasis::Body)
            .await
            .unwrap();
        assert_eq!(b.len(), 4);
        assert_eq!(b.len(), h.len());
        for (hr, br) in h.iter().zip(b.iter()) {
            assert_eq!(
                (hr.ts_second, &hr.step_id, &hr.worker_id),
                (br.ts_second, &br.step_id, &br.worker_id)
            );
        }
        assert_eq!(b[2].worker_id, "");
        assert_eq!(b[2].hdr_histogram, vec![7, 7, 7]);
        assert_eq!(b[2].failed_hdr_histogram, Some(vec![]));
        assert_eq!(b[3].worker_id, "w2");
        assert_eq!(b[3].hdr_histogram, vec![8, 8, 8]);
        assert_eq!(b[3].failed_hdr_histogram, Some(vec![5]));
        assert_eq!(h[2].hdr_histogram, vec![1, 2, 3]);
        assert_eq!(h[3].hdr_histogram, vec![4, 5, 6]);
        assert_eq!(b[0].ts_second, 10);
        assert_eq!(b[0].hdr_histogram, vec![9, 9, 10]);
        assert_eq!(b[0].failed_hdr_histogram, Some(vec![8, 10]));
        assert_eq!(b[1].hdr_histogram, vec![9, 9, 11]);
        assert_eq!(b[1].failed_hdr_histogram, Some(vec![]));
        assert_eq!(b[0].count, 14);
        assert_eq!(b[0].status_counts, r#"{"200":3,"500":1}"#);
        assert_eq!(b[0].error_count, 1);
    }

    #[tokio::test]
    async fn body_basis_missing_row_reads_as_empty_split_row_and_coverage() {
        use crate::latency_basis::LatencyBasis;
        let db = pool().await;
        for r in ["RP", "RN", "RF", "RZ"] {
            seed_run_row(&db, r).await;
        }
        insert_batch_with_body(
            &db,
            &[hdr_mk("RP", 10), hdr_mk("RP", 11)],
            &[body_mk("RP", 10, vec![9], None)],
        )
        .await
        .unwrap();
        insert_batch(&db, &[hdr_mk("RN", 10), hdr_mk("RN", 11)])
            .await
            .unwrap();
        insert_batch_with_body(
            &db,
            &[hdr_mk("RF", 10), hdr_mk("RF", 11)],
            &[
                body_mk("RF", 10, vec![9], None),
                body_mk("RF", 11, vec![9], None),
            ],
        )
        .await
        .unwrap();
        let b = windows_with_hdr(&db, "RP", LatencyBasis::Body)
            .await
            .unwrap();
        assert_eq!(b[0].hdr_histogram, vec![9]);
        assert!(b[1].hdr_histogram.is_empty());
        assert_eq!(b[1].failed_hdr_histogram, Some(vec![]));
        assert_eq!(
            body_coverage(&db, "RP").await.unwrap(),
            BodyCoverage::Partial
        );
        assert_eq!(body_coverage(&db, "RN").await.unwrap(), BodyCoverage::None);
        assert_eq!(body_coverage(&db, "RF").await.unwrap(), BodyCoverage::Full);
        assert_eq!(body_coverage(&db, "RZ").await.unwrap(), BodyCoverage::None);
    }

    #[tokio::test]
    async fn body_rows_insert_is_idempotent() {
        let db = pool().await;
        seed_run_row(&db, "RI").await;
        for hdr in [vec![1], vec![2]] {
            insert_batch_with_body(&db, &[hdr_mk("RI", 10)], &[body_mk("RI", 10, hdr, None)])
                .await
                .unwrap();
        }
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics_body")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn insert_batch_with_body_is_one_transaction() {
        let db = pool().await;
        seed_run_row(&db, "RT").await;
        let r = insert_batch_with_body(
            &db,
            &[hdr_mk("RT", 10)],
            &[body_mk("NO-SUCH-RUN", 10, vec![9], None)],
        )
        .await;
        assert!(r.is_err());
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn migration_0032_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}?mode=rwc", dir.path().join("m.db").display());
        drop(store::connect(&url).await.unwrap());
        let db = store::connect(&url).await.expect("second connect");
        let n: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('run_metrics_body')")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(n, 6);
    }

    fn frow(run: &str, ts: i64, step: &str, worker: &str, ff: Option<Vec<u8>>) -> MetricRow {
        MetricRow {
            run_id: run.into(),
            ts_second: ts,
            step_id: step.into(),
            worker_id: worker.into(),
            count: 1,
            error_count: 1,
            hdr_histogram: vec![9],
            status_counts: "{}".into(),
            failed_hdr_histogram: None,
            failure_kinds: None,
            failure_fields: ff,
        }
    }

    fn fval(run: &str, step: &str, id: i64, text: &str) -> FailureValueRow {
        FailureValueRow {
            run_id: run.into(),
            worker_id: "w0".into(),
            step_id: step.into(),
            slot: 0,
            id,
            text: text.into(),
            truncated: false,
        }
    }

    #[tokio::test]
    async fn insert_and_stream_failure_fields() {
        use futures::StreamExt;
        let db = pool().await;
        seed_run_row(&db, "R").await;
        seed_run_row(&db, "Q").await;
        insert_batch_with_fields(
            &db,
            &[
                frow("R", 12, "b", "w1", None),
                frow("R", 10, "b", "w0", Some(vec![1, 2])),
                frow("R", 10, "a", "w0", Some(vec![3])),
                frow("R", 11, "a", "w0", Some(vec![4])),
                frow("R", 13, "a", "w0", Some(vec![5])),
                frow("Q", 10, "a", "w0", Some(vec![6])),
            ],
            &[],
            &[],
        )
        .await
        .unwrap();
        let all: Vec<FieldCellRow> = failure_field_cells(&db, "R", None)
            .map(|r| r.unwrap())
            .collect()
            .await;
        let key = |c: &FieldCellRow| (c.ts_second, c.step_id.clone(), c.worker_id.clone());
        assert_eq!(
            all.iter().map(key).collect::<Vec<_>>(),
            vec![
                (10, "a".to_string(), "w0".to_string()),
                (10, "b".to_string(), "w0".to_string()),
                (11, "a".to_string(), "w0".to_string()),
                (12, "b".to_string(), "w1".to_string()),
                (13, "a".to_string(), "w0".to_string()),
            ]
        );
        assert_eq!(all[1].failure_fields, Some(vec![1, 2]));
        assert_eq!(all[3].failure_fields, None);
        assert_eq!(all[0].error_count, 1);
        let ranged: Vec<i64> = failure_field_cells(&db, "R", Some((11, 13)))
            .map(|r| r.unwrap().ts_second)
            .collect()
            .await;
        assert_eq!(ranged, vec![11, 12]);
    }

    #[tokio::test]
    async fn values_insert_or_ignore_first_wins() {
        let db = pool().await;
        seed_run_row(&db, "R").await;
        insert_batch_with_fields(&db, &[], &[], &[fval("R", "s", 0, "첫째")])
            .await
            .unwrap();
        insert_batch_with_fields(
            &db,
            &[],
            &[],
            &[fval("R", "s", 0, "둘째"), fval("R", "s", 1, "다른 번호")],
        )
        .await
        .unwrap();
        let got = failure_values_for_step(&db, "R", "s").await.unwrap();
        assert_eq!(
            got.iter()
                .map(|v| (v.id, v.text.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, "첫째"), (1, "다른 번호")],
            "값만 든 배치도 저장되고, 같은 열쇠는 처음 것"
        );
    }

    #[tokio::test]
    async fn values_and_windows_same_transaction() {
        let db = pool().await;
        seed_run_row(&db, "R").await;
        sqlx::query("DROP TABLE run_failure_field_values")
            .execute(&db)
            .await
            .unwrap();
        let r = insert_batch_with_fields(
            &db,
            &[frow("R", 10, "a", "w0", Some(vec![1]))],
            &[],
            &[fval("R", "a", 0, "x")],
        )
        .await;
        assert!(r.is_err());
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = 'R'")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 0, "사전 쓰기가 실패하면 창 행도 남지 않는다");
    }

    #[tokio::test]
    async fn stored_snapshot_reads_text_or_none() {
        let db = pool().await;
        seed_run_row(&db, "R").await;
        assert_eq!(
            stored_failure_fields_snapshot(&db, "R").await.unwrap(),
            None
        );
        sqlx::query("UPDATE runs SET failure_fields_snapshot = '{\"a\":1}' WHERE id = 'R'")
            .execute(&db)
            .await
            .unwrap();
        assert_eq!(
            stored_failure_fields_snapshot(&db, "R")
                .await
                .unwrap()
                .as_deref(),
            Some("{\"a\":1}")
        );
        assert_eq!(
            stored_failure_fields_snapshot(&db, "nope").await.unwrap(),
            None
        );
    }
}
