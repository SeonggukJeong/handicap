use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use super::Db;
use crate::jennifer::config::{Baselines, MAX_BASELINE_DOMAINS};

#[derive(Clone)]
pub struct ConnectionRow {
    pub id: i64,
    pub name: String,
    pub base_url: String,
    pub token: String,
    pub node_cores: Option<u32>,
    pub poll_seconds: u32,
    pub baselines: Baselines,
    pub updated_at: i64,
}

impl std::fmt::Debug for ConnectionRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionRow")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("base_url", &"***")
            .field("token", &"***")
            .field("node_cores", &self.node_cores)
            .field("poll_seconds", &self.poll_seconds)
            .field("baselines", &self.baselines)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

const CONNECTION_COLUMNS: &str =
    "id, name, base_url, token, node_cores, poll_seconds, baselines_json, updated_at";

fn decode_baselines(raw: &str) -> sqlx::Result<Baselines> {
    serde_json::from_str(raw).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

fn decode_u32(n: i64) -> sqlx::Result<u32> {
    u32::try_from(n).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

fn connection_from_row(r: &SqliteRow) -> sqlx::Result<ConnectionRow> {
    let node_cores: Option<i64> = r.try_get("node_cores")?;
    let poll_seconds: i64 = r.try_get("poll_seconds")?;
    let baselines_json: String = r.try_get("baselines_json")?;
    Ok(ConnectionRow {
        id: r.try_get("id")?,
        name: r.try_get("name")?,
        base_url: r.try_get("base_url")?,
        token: r.try_get("token")?,
        node_cores: node_cores.map(decode_u32).transpose()?,
        poll_seconds: decode_u32(poll_seconds)?,
        baselines: decode_baselines(&baselines_json)?,
        updated_at: r.try_get("updated_at")?,
    })
}

/// 행 하나(가장 작은 id).
pub async fn get_connection(db: &Db) -> sqlx::Result<Option<ConnectionRow>> {
    let row = sqlx::query(&format!(
        "SELECT {CONNECTION_COLUMNS} FROM jennifer_connections ORDER BY id LIMIT 1"
    ))
    .fetch_optional(db)
    .await?;
    row.as_ref().map(connection_from_row).transpose()
}

pub async fn get_connection_by_id(db: &Db, id: i64) -> sqlx::Result<Option<ConnectionRow>> {
    let row = sqlx::query(&format!(
        "SELECT {CONNECTION_COLUMNS} FROM jennifer_connections WHERE id = ?"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(connection_from_row).transpose()
}

/// 수집 차례마다 다시 읽는 두 칸(R27). `Debug`는 둘 다 가린다.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectionEndpoint {
    pub base_url: String,
    pub token: String,
}

impl std::fmt::Debug for ConnectionEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionEndpoint")
            .field("base_url", &"***")
            .field("token", &"***")
            .finish()
    }
}

/// 주소와 토큰만 읽는다(기준선 JSON을 풀지 않는다).
pub async fn get_connection_endpoint(db: &Db, id: i64) -> sqlx::Result<Option<ConnectionEndpoint>> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT base_url, token FROM jennifer_connections WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await?;
    Ok(row.map(|(base_url, token)| ConnectionEndpoint { base_url, token }))
}

/// 토큰 없이는 저장할 수 없는 경우(처음 등록, 또는 저장된 주소와 다른 주소).
#[derive(Debug, PartialEq, Eq)]
pub struct TokenRequired;

/// 행이 없으면 만들고(name = "Jennifer") 있으면 그 행을 고친다(id 유지).
/// token None = 저장된 토큰을 그대로 둔다. 단 행이 없거나 저장된 주소와 `base_url`이 다르면
/// 토큰이 다른 주소로 가지 않도록 `Err(TokenRequired)`를 돌려주고 아무것도 쓰지 않는다.
/// 이 검사는 쓰기와 같은 트랜잭션 안에서 한다.
pub async fn upsert_connection(
    db: &Db,
    base_url: &str,
    token: Option<&str>,
    node_cores: Option<u32>,
    poll_seconds: u32,
    now_ms: i64,
) -> sqlx::Result<Result<ConnectionRow, TokenRequired>> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let existing: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, base_url, token FROM jennifer_connections ORDER BY id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    let id = match existing {
        Some((id, old_url, old_token)) => {
            let token = match token {
                Some(t) => t,
                None if old_url == base_url => old_token.as_str(),
                None => return Ok(Err(TokenRequired)),
            };
            sqlx::query(
                "UPDATE jennifer_connections \
                 SET base_url = ?, token = ?, node_cores = ?, poll_seconds = ?, updated_at = ? \
                 WHERE id = ?",
            )
            .bind(base_url)
            .bind(token)
            .bind(node_cores.map(i64::from))
            .bind(i64::from(poll_seconds))
            .bind(now_ms)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            id
        }
        None => {
            let Some(token) = token else {
                return Ok(Err(TokenRequired));
            };
            sqlx::query(
                "INSERT INTO jennifer_connections \
                 (name, base_url, token, node_cores, poll_seconds, updated_at) \
                 VALUES ('Jennifer', ?, ?, ?, ?, ?)",
            )
            .bind(base_url)
            .bind(token)
            .bind(node_cores.map(i64::from))
            .bind(i64::from(poll_seconds))
            .bind(now_ms)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid()
        }
    };
    let row = sqlx::query(&format!(
        "SELECT {CONNECTION_COLUMNS} FROM jennifer_connections WHERE id = ?"
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let out = connection_from_row(&row)?;
    tx.commit().await?;
    Ok(Ok(out))
}

/// 합친 기준선이 `MAX_BASELINE_DOMAINS`개를 넘는 경우.
#[derive(Debug, PartialEq, Eq)]
pub struct TooManyBaselines;

/// patch에 적힌 도메인만 통째로 바꾼다. is_empty()면 그 도메인을 지운다. 연결이 없으면 Ok(None).
/// 합친 결과가 `MAX_BASELINE_DOMAINS`개를 넘으면 `Err(TooManyBaselines)`를 돌려주고 아무것도 쓰지 않는다.
/// 이 검사는 쓰기와 같은 트랜잭션 안에서 한다.
pub async fn patch_baselines(
    db: &Db,
    patch: &Baselines,
    now_ms: i64,
) -> sqlx::Result<Option<Result<Baselines, TooManyBaselines>>> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let existing: Option<(i64, String)> =
        sqlx::query_as("SELECT id, baselines_json FROM jennifer_connections ORDER BY id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    let Some((id, raw)) = existing else {
        return Ok(None);
    };
    let mut merged = decode_baselines(&raw)?;
    for (domain_id, b) in patch {
        if b.is_empty() {
            merged.remove(domain_id);
        } else {
            merged.insert(*domain_id, b.clone());
        }
    }
    if merged.len() > MAX_BASELINE_DOMAINS {
        return Ok(Some(Err(TooManyBaselines)));
    }
    let json = serde_json::to_string(&merged).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    sqlx::query("UPDATE jennifer_connections SET baselines_json = ?, updated_at = ? WHERE id = ?")
        .bind(json)
        .bind(now_ms)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(Ok(merged)))
}

pub async fn delete_connection(db: &Db) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM jennifer_connections")
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct RunJenniferRow {
    pub run_id: String,
    pub snapshot_json: Option<String>,
    pub domains_json: Option<String>,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub skipped: i64,
    pub note: Option<String>,
}

pub async fn insert_run(
    db: &Db,
    run_id: &str,
    snapshot_json: Option<&str>,
    started_ms: i64,
    ended_ms: Option<i64>,
    note: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO run_jennifer (run_id, snapshot_json, started_ms, ended_ms, note) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(run_id)
    .bind(snapshot_json)
    .bind(started_ms)
    .bind(ended_ms)
    .bind(note)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_domains(db: &Db, run_id: &str, domains_json: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_jennifer SET domains_json = ? WHERE run_id = ?")
        .bind(domains_json)
        .bind(run_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn add_skipped(db: &Db, run_id: &str, n: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_jennifer SET skipped = skipped + ? WHERE run_id = ?")
        .bind(n)
        .bind(run_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_note(db: &Db, run_id: &str, note: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_jennifer SET note = ? WHERE run_id = ?")
        .bind(note)
        .bind(run_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn finish_run(db: &Db, run_id: &str, ended_ms: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_jennifer SET ended_ms = ? WHERE run_id = ?")
        .bind(ended_ms)
        .bind(run_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn get_run(db: &Db, run_id: &str) -> sqlx::Result<Option<RunJenniferRow>> {
    let row = sqlx::query(
        "SELECT run_id, snapshot_json, domains_json, started_ms, ended_ms, skipped, note \
         FROM run_jennifer WHERE run_id = ?",
    )
    .bind(run_id)
    .fetch_optional(db)
    .await?;
    row.map(|r| {
        Ok(RunJenniferRow {
            run_id: r.try_get("run_id")?,
            snapshot_json: r.try_get("snapshot_json")?,
            domains_json: r.try_get("domains_json")?,
            started_ms: r.try_get("started_ms")?,
            ended_ms: r.try_get("ended_ms")?,
            skipped: r.try_get("skipped")?,
            note: r.try_get("note")?,
        })
    })
    .transpose()
}

#[derive(Debug, Clone, Copy)]
pub struct SampleInsert<'a> {
    pub run_id: &'a str,
    pub connection_id: i64,
    pub domain_id: i64,
    pub seq: i64,
    pub sent_ms: i64,
    pub recv_ms: i64,
    pub ok: bool,
    pub error_kind: Option<&'a str>,
    pub http_status: Option<u16>,
    pub body_gz: Option<&'a [u8]>,
}

pub async fn insert_sample(db: &Db, s: &SampleInsert<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO run_jennifer_samples \
         (run_id, connection_id, domain_id, seq, sent_ms, recv_ms, ok, error_kind, http_status, body_gz) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(s.run_id)
    .bind(s.connection_id)
    .bind(s.domain_id)
    .bind(s.seq)
    .bind(s.sent_ms)
    .bind(s.recv_ms)
    .bind(i64::from(s.ok))
    .bind(s.error_kind)
    .bind(s.http_status.map(i64::from))
    .bind(s.body_gz)
    .execute(db)
    .await?;
    Ok(())
}

/// run 행이 없어진 뒤 남은 그 run의 수집 기록(`run_jennifer` 행·표본)을 지운다 — 표에 FK가 없어
/// 시나리오 삭제 연쇄가 지난 뒤 쓰인 행은 저절로 지워지지 않는다.
pub async fn delete_run_records(db: &Db, run_id: &str) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM run_jennifer_samples WHERE run_id = ?")
        .bind(run_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM run_jennifer WHERE run_id = ?")
        .bind(run_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn count_samples(db: &Db, run_id: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM run_jennifer_samples WHERE run_id = ?")
        .bind(run_id)
        .fetch_one(db)
        .await
}

#[derive(Debug, Clone)]
pub struct SampleRow {
    pub seq: i64,
    pub sent_ms: i64,
    pub recv_ms: i64,
    pub ok: bool,
    pub body_gz: Option<Vec<u8>>,
}

/// 그 run에 표본이 있는 (connection_id, domain_id) — connection_id, domain_id 오름차순.
pub async fn sample_domains(db: &Db, run_id: &str) -> sqlx::Result<Vec<(i64, i64)>> {
    let rows = sqlx::query(
        "SELECT DISTINCT connection_id, domain_id FROM run_jennifer_samples \
         WHERE run_id = ? ORDER BY connection_id, domain_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get("connection_id"), r.get("domain_id")))
        .collect())
}

/// 그 run의 모든 표본 행(어느 도메인이든) 가운데 가장 늦은 `recv_ms`. 행이 없으면 `None`.
pub async fn latest_recv_ms(db: &Db, run_id: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT MAX(recv_ms) FROM run_jennifer_samples WHERE run_id = ?")
        .bind(run_id)
        .fetch_one(db)
        .await
}

/// 한 도메인의 표본을 seq 오름차순으로 한 행씩 준다(행을 한꺼번에 읽지 않는다 — R37).
pub fn samples_stream<'a>(
    db: &'a Db,
    run_id: &'a str,
    connection_id: i64,
    domain_id: i64,
) -> impl futures::Stream<Item = sqlx::Result<SampleRow>> + 'a {
    use futures::StreamExt;
    sqlx::query(
        "SELECT seq, sent_ms, recv_ms, ok, body_gz FROM run_jennifer_samples \
         WHERE run_id = ? AND connection_id = ? AND domain_id = ? ORDER BY seq",
    )
    .bind(run_id)
    .bind(connection_id)
    .bind(domain_id)
    .fetch(db)
    .map(|r| {
        let r = r?;
        Ok(SampleRow {
            seq: r.try_get("seq")?,
            sent_ms: r.try_get("sent_ms")?,
            recv_ms: r.try_get("recv_ms")?,
            ok: r.try_get::<i64, _>("ok")? != 0,
            body_gz: r.try_get("body_gz")?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jennifer::config::{Baseline, Baselines};
    use crate::store;

    async fn upsert_connection(
        db: &Db,
        base_url: &str,
        token: Option<&str>,
        node_cores: Option<u32>,
        poll_seconds: u32,
        now_ms: i64,
    ) -> sqlx::Result<ConnectionRow> {
        super::upsert_connection(db, base_url, token, node_cores, poll_seconds, now_ms)
            .await
            .map(|r| r.expect("token required"))
    }

    fn bl(mem: Option<u32>, cpu: Option<u32>) -> Baseline {
        Baseline {
            mem_request_mb: mem,
            cpu_request_m: cpu,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn upsert_creates_then_updates_same_id() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let a = upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let b = upsert_connection(&db, "http://j2.test", Some("tok-test-1"), Some(4), 10, 2)
            .await
            .unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(a.name, "Jennifer");
        assert_eq!(b.base_url, "http://j2.test");
        assert_eq!(b.node_cores, Some(4));
        assert_eq!(b.poll_seconds, 10);
        assert_eq!(b.updated_at, 2);
    }

    #[tokio::test]
    async fn upsert_without_token_keeps_token() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let b = upsert_connection(&db, "http://j1.test", None, None, 5, 2)
            .await
            .unwrap();
        assert_eq!(b.token, "tok-test-1");
        let got = get_connection(&db).await.unwrap().unwrap();
        assert_eq!(got.token, "tok-test-1");
    }

    #[tokio::test]
    async fn delete_then_register_gives_new_id() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let a = upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        delete_connection(&db).await.unwrap();
        assert!(get_connection(&db).await.unwrap().is_none());
        let b = upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 2)
            .await
            .unwrap();
        assert!(b.id > a.id);
        assert!(get_connection_by_id(&db, a.id).await.unwrap().is_none());
        assert!(get_connection_by_id(&db, b.id).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn patch_baselines_replaces_only_named() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let mut p1 = Baselines::new();
        p1.insert(1, bl(Some(2048), None));
        patch_baselines(&db, &p1, 2).await.unwrap();
        let mut p2 = Baselines::new();
        p2.insert(2, bl(None, Some(500)));
        let out = patch_baselines(&db, &p2, 3)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[&1].mem_request_mb, Some(2048));
        assert_eq!(out[&2].cpu_request_m, Some(500));
        let raw: String = sqlx::query_scalar("SELECT baselines_json FROM jennifer_connections")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(
            raw,
            r#"{"1":{"mem_request_mb":2048},"2":{"cpu_request_m":500}}"#
        );
    }

    #[tokio::test]
    async fn patch_baselines_empty_entry_removes() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let mut p1 = Baselines::new();
        p1.insert(1, bl(Some(2048), None));
        p1.insert(2, bl(Some(1), None));
        patch_baselines(&db, &p1, 2).await.unwrap();
        let mut p2 = Baselines::new();
        p2.insert(1, Baseline::default());
        let out = patch_baselines(&db, &p2, 3)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(!out.contains_key(&1));
        assert!(out.contains_key(&2));
    }

    #[tokio::test]
    async fn patch_baselines_over_cap_is_rejected_without_writing() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let full: Baselines = (1..=MAX_BASELINE_DOMAINS as i64)
            .map(|i| (i, bl(Some(1), None)))
            .collect();
        patch_baselines(&db, &full, 2)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let mut extra = Baselines::new();
        extra.insert(MAX_BASELINE_DOMAINS as i64 + 1, bl(Some(1), None));
        let r = patch_baselines(&db, &extra, 3).await.unwrap().unwrap();
        assert_eq!(r, Err(TooManyBaselines));
        let got = get_connection(&db).await.unwrap().unwrap();
        assert_eq!(got.baselines, full);
        assert_eq!(got.updated_at, 2);
    }

    #[tokio::test]
    async fn patch_baselines_without_connection_is_none() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let mut p = Baselines::new();
        p.insert(1, bl(Some(1), None));
        assert!(patch_baselines(&db, &p, 1).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn connection_debug_hides_token() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let row = upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let s = format!("{row:?}");
        assert!(!s.contains("tok-test-1"), "{s}");
        assert!(!s.contains("j1.test"), "{s}");
        assert!(s.contains("***"), "{s}");
    }

    #[tokio::test]
    async fn run_row_lifecycle() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        insert_run(&db, "R1", Some("{\"a\":1}"), 100, None, None)
            .await
            .unwrap();
        set_domains(&db, "R1", "[1,2]").await.unwrap();
        add_skipped(&db, "R1", 2).await.unwrap();
        add_skipped(&db, "R1", 1).await.unwrap();
        set_note(&db, "R1", "메모").await.unwrap();
        finish_run(&db, "R1", 900).await.unwrap();
        let r = get_run(&db, "R1").await.unwrap().unwrap();
        assert_eq!(r.snapshot_json.as_deref(), Some("{\"a\":1}"));
        assert_eq!(r.domains_json.as_deref(), Some("[1,2]"));
        assert_eq!(r.started_ms, 100);
        assert_eq!(r.ended_ms, Some(900));
        assert_eq!(r.skipped, 3);
        assert_eq!(r.note.as_deref(), Some("메모"));
        assert!(get_run(&db, "nope").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn sample_insert_and_count() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let ok = SampleInsert {
            run_id: "R1",
            connection_id: 1,
            domain_id: 10000,
            seq: 0,
            sent_ms: 1,
            recv_ms: 2,
            ok: true,
            error_kind: None,
            http_status: Some(200),
            body_gz: Some(&[1, 2, 3]),
        };
        let bad = SampleInsert {
            seq: 1,
            ok: false,
            error_kind: Some("timeout"),
            http_status: None,
            body_gz: None,
            ..ok
        };
        insert_sample(&db, &ok).await.unwrap();
        insert_sample(&db, &bad).await.unwrap();
        assert_eq!(count_samples(&db, "R1").await.unwrap(), 2);
        assert_eq!(count_samples(&db, "R2").await.unwrap(), 0);
    }

    fn sample<'a>(run_id: &'a str, domain_id: i64, seq: i64) -> SampleInsert<'a> {
        SampleInsert {
            run_id,
            connection_id: 1,
            domain_id,
            seq,
            sent_ms: 1,
            recv_ms: 2,
            ok: true,
            error_kind: None,
            http_status: Some(200),
            body_gz: Some(b"x"),
        }
    }

    #[tokio::test]
    async fn sample_domains_are_distinct_and_sorted() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        for s in [
            sample("r1", 10001, 0),
            sample("r1", 10000, 0),
            sample("r1", 10000, 1),
            sample("r2", 10002, 0),
        ] {
            insert_sample(&db, &s).await.unwrap();
        }
        assert_eq!(
            sample_domains(&db, "r1").await.unwrap(),
            vec![(1, 10000), (1, 10001)]
        );
    }

    #[tokio::test]
    async fn samples_stream_orders_by_seq_and_keeps_failures() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let s2 = SampleInsert {
            sent_ms: 30,
            recv_ms: 31,
            body_gz: Some(b"x"),
            ..sample("r1", 10000, 2)
        };
        let s0 = SampleInsert {
            sent_ms: 10,
            recv_ms: 11,
            body_gz: Some(b"y"),
            ..sample("r1", 10000, 0)
        };
        let s1 = SampleInsert {
            sent_ms: 20,
            recv_ms: 21,
            ok: false,
            error_kind: Some("timeout"),
            http_status: None,
            body_gz: None,
            ..sample("r1", 10000, 1)
        };
        for s in [s2, s0, s1, sample("r1", 10001, 0)] {
            insert_sample(&db, &s).await.unwrap();
        }
        use futures::TryStreamExt;
        let got: Vec<SampleRow> = samples_stream(&db, "r1", 1, 10000)
            .try_collect()
            .await
            .unwrap();
        assert_eq!(got.iter().map(|r| r.seq).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(
            got.iter().map(|r| r.ok).collect::<Vec<_>>(),
            [true, false, true]
        );
        assert_eq!(
            got.iter().map(|r| r.body_gz.clone()).collect::<Vec<_>>(),
            [Some(b"y".to_vec()), None, Some(b"x".to_vec())]
        );
        assert_eq!(
            got.iter().map(|r| r.sent_ms).collect::<Vec<_>>(),
            [10, 20, 30]
        );
        assert_eq!(
            got.iter().map(|r| r.recv_ms).collect::<Vec<_>>(),
            [11, 21, 31]
        );
    }

    #[tokio::test]
    async fn endpoint_reads_url_and_token_despite_corrupt_baselines() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let row = upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        sqlx::query("UPDATE jennifer_connections SET baselines_json = 'not json'")
            .execute(&db)
            .await
            .unwrap();
        assert!(get_connection_by_id(&db, row.id).await.is_err());
        let ep = get_connection_endpoint(&db, row.id).await.unwrap().unwrap();
        assert_eq!(ep.base_url, "http://j1.test");
        assert_eq!(ep.token, "tok-test-1");
        assert!(
            get_connection_endpoint(&db, row.id + 1)
                .await
                .unwrap()
                .is_none()
        );
        let s = format!("{ep:?}");
        assert!(!s.contains("tok-test-1"), "{s}");
        assert!(!s.contains("j1.test"), "{s}");
    }

    #[tokio::test]
    async fn delete_run_records_removes_only_that_run() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        insert_run(&db, "R1", None, 1, None, None).await.unwrap();
        insert_run(&db, "R2", None, 1, None, None).await.unwrap();
        let a = SampleInsert {
            run_id: "R1",
            connection_id: 1,
            domain_id: 10000,
            seq: 0,
            sent_ms: 1,
            recv_ms: 2,
            ok: false,
            error_kind: Some("timeout"),
            http_status: None,
            body_gz: None,
        };
        let b = SampleInsert { run_id: "R2", ..a };
        insert_sample(&db, &a).await.unwrap();
        insert_sample(&db, &b).await.unwrap();
        delete_run_records(&db, "R1").await.unwrap();
        assert_eq!(count_samples(&db, "R1").await.unwrap(), 0);
        assert!(get_run(&db, "R1").await.unwrap().is_none());
        assert_eq!(count_samples(&db, "R2").await.unwrap(), 1);
        assert!(get_run(&db, "R2").await.unwrap().is_some());
    }

    #[tokio::test]
    async fn migration_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("t.db").display());
        let db = store::connect(&url).await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        db.close().await;
        let db2 = store::connect(&url).await.unwrap();
        let got = get_connection(&db2).await.unwrap().unwrap();
        assert_eq!(got.base_url, "http://j1.test");
    }

    #[tokio::test]
    async fn concurrent_first_upserts_make_one_row() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("t.db").display());
        let db = store::connect(&url).await.unwrap();
        let (a, b) = tokio::join!(
            upsert_connection(&db, "http://a.test", Some("tok-test-1"), None, 5, 1),
            upsert_connection(&db, "http://b.test", Some("tok-test-1"), None, 5, 2),
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.id, b.id);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jennifer_connections")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn first_upsert_without_token_is_error() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let r = super::upsert_connection(&db, "http://j1.test", None, None, 5, 1)
            .await
            .unwrap();
        assert!(matches!(r, Err(TokenRequired)));
        assert!(get_connection(&db).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn upsert_without_token_to_different_url_is_refused() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://a.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        let r = super::upsert_connection(&db, "http://b.test", None, Some(2), 9, 2)
            .await
            .unwrap();
        assert!(matches!(r, Err(TokenRequired)));
        let got = get_connection(&db).await.unwrap().unwrap();
        assert_eq!(got.base_url, "http://a.test");
        assert_eq!(got.token, "tok-test-1");
        assert_eq!(got.poll_seconds, 5);
        assert_eq!(got.node_cores, None);
    }

    #[tokio::test]
    async fn out_of_range_row_is_decode_error() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        upsert_connection(&db, "http://j1.test", Some("tok-test-1"), None, 5, 1)
            .await
            .unwrap();
        sqlx::query("UPDATE jennifer_connections SET poll_seconds = -1")
            .execute(&db)
            .await
            .unwrap();
        assert!(matches!(
            get_connection(&db).await,
            Err(sqlx::Error::Decode(_))
        ));
        sqlx::query("UPDATE jennifer_connections SET poll_seconds = 5, node_cores = 4294967296")
            .execute(&db)
            .await
            .unwrap();
        assert!(matches!(
            get_connection(&db).await,
            Err(sqlx::Error::Decode(_))
        ));
    }
}
