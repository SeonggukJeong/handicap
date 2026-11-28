# jennifer-metrics 조각 A — 연결·고르기·수집·저장 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Jennifer 연결을 등록하고, 실행 창·예약 폼에서 도메인을 고르면, run이 도는 동안 컨트롤러가 Jennifer를 주기적으로 불러 응답 원문을 run과 함께 DB에 저장한다(리포트 화면은 조각 B).

**Architecture:** 컨트롤러에 새 모듈 `jennifer/`(설정 타입·HTTP 클라이언트·수집 작업)와 새 store·REST 파일을 더한다. 수집 작업은 `spawn_run`이 run 행을 넣은 직후 띄우는 독립 tokio 작업이고 자기 `reqwest::Client`와 `Db`만 쥔다(`AppState` 칸 추가 없음). UI는 설정 화면에 등록 칸, 실행 창·예약 폼에 공용 컴포넌트 `JenniferCollectFields`를 더한다. 엔진·워커·proto는 손대지 않는다.

**Tech Stack:** Rust(axum 0.8 · sqlx/SQLite · reqwest 0.12 · flate2 · wiremock 테스트), TypeScript/React(Zod · React Query · vitest/RTL).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` — 이 plan은 §5·§6(R1–R28)을 구현한다. R29 이후는 조각 B1·B2.

**시각 기준(목업):** `docs/superpowers/mockups/2026-11-28-jennifer-settings-run.html` — ① 안 A(설정 칸), ② 안 C(실행 창 칸), ③ 그 밖의 상태. **이 파일의 CSS·마크업이 시각 기준이다**(구조만 맞추고 기본 버튼으로 채우지 않는다). 목업 틀의 색은 앱의 Tailwind 값(slate·indigo)을 옮긴 것이므로 구현은 앱 프리미티브(`Section`·`Segmented`·`Badge`·`Callout`·`Field`·`Input`·`Button`)와 같은 Tailwind 클래스로 맞춘다.

## Global Constraints

- 토큰 글자는 API 응답·로그·`note`·`error_kind`·`snapshot_json`·오류 문구·테스트 스냅샷 어디에도 나가지 않는다(R1·R18). 토큰을 쥔 Rust 타입은 `Debug`에서 토큰을 `"***"`로 가린다.
- Jennifer로 나가는 요청은 고정 경로 둘(`/api/domain`, `/api/realtime/instance?domain_id=<i64>`)뿐, 리다이렉트 안 따라감, 시스템 프록시 안 씀, `Authorization` 헤더 민감 표시(R7).
- 수집의 어떤 실패도 run 상태·판정·메트릭을 바꾸지 않는다(R26). `spawn_run`은 수집 작업을 기다리지 않는다(R16).
- `profile.jennifer`가 없는 run·프리셋·예약은 저장 바이트와 동작이 지금과 같다(§5.2).
- 연결이 없고 불러온 설정에도 `jennifer`가 없으면 실행 창·예약 폼에 Jennifer 관련 DOM이 없다(R9).
- UI 문구는 모두 `ui/src/i18n/ko.ts`의 새 `jennifer` 묶음을 거친다(ADR-0035). 번역투 명사구를 만들지 않는다(working-rules §8).
- 공개 리포: 픽스처·테스트·스크립트의 도메인 이름·pod 이름·주소·토큰은 지어낸 값만(`테스트서비스A`, `app-7b7c7946df-aaaaa`, `tok-test-1`).
- Rust 인라인 코드는 clippy `-D warnings`를 통과해야 한다. 커밋·게이트 명령에 `| tail`·`| head`를 붙이지 않는다. `--no-verify` 금지.
- 결함을 설명하는 주석을 달지 않는다 — 코드로 고친다(working-rules §7).
- 값 범위(spec에서 그대로): `poll_seconds` 5–60(기본 5) · `node_cores` 1–1024 또는 없음 · 기준선 네 값 각 1–10,000,000 · `domain_ids` 1–64개, 겹침 없음 · `targets` 정확히 1개 · 토큰 1–4096자(0x20–0x7E) · 연결 이름 1–40자(기본 `Jennifer`) · 응답 본문 상한 8 MiB(8,388,608 바이트) · 도메인 목록 제한 시간 10초 · 수집 요청 제한 시간 `poll_seconds − 1`초 · 수명 상한 `run_duration_secs + max(run_startup_grace_seconds, http_timeout_seconds + 15) + run_backstop_grace_seconds + 180`초.
- 고정 문구(`note`, 글자 그대로):
  - `NOTE_NO_CONNECTION` = `Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다`
  - `NOTE_NEVER_POLLED` = `run이 수집을 시작하기 전에 끝나 모은 값이 없습니다`
  - `NOTE_NO_DOMAIN_LIST` = `Jennifer 도메인 목록을 받지 못해 수집하지 못했습니다`
  - `NOTE_LIFETIME_CAP` = `수집 시간이 상한을 넘어 멈췄습니다`
  - `NOTE_CONNECTION_CHANGED` = `수집 도중 Jennifer 연결이 바뀌어 멈췄습니다`
  - `NOTE_STATUS_READ_FAILED` = `run 상태를 읽지 못해 수집을 멈췄습니다`

## Review Focus

1. **토큰이 새는 경로** — `reqwest::Error`의 `Display`/`Debug`에는 URL이 들어 있고, 구조체 `Debug`·`tracing` 필드·502 본문이 토큰이나 주소를 실을 수 있다. 기대: 어떤 실패에서도 토큰 글자가 응답·로그에 없다(Task 3·4·5의 토큰 누출 테스트).
2. **Jennifer가 매우 느리거나 멈춘 채 run이 끝남** — 기대: run은 정상 종료하고, 수집 작업은 진행 중 요청이 끝나거나 제한 시간에 걸린 뒤 `ended_ms`를 쓰고 끝난다. 영원히 도는 작업이 남지 않는다(Task 5).
3. **`profile.jennifer`를 UI가 조용히 떨어뜨림** — `ProfileSchema`가 모르는 키를 지운다. 기대: 프리셋 저장→불러오기, 「다시 실행」, 예약 수정 뒤에도 값이 같다(Task 6·8·9의 round-trip 테스트).
4. **연결을 지우고 다시 등록** — 기대: 새 `id`가 옛 `id`와 다르고, 옛 프리셋·예약은 「연결 없음」 안내를 받는다(Task 2 store 테스트, Task 8 UI 테스트).
5. **보이지 않는 값이 나감** — 기억에서 채운 선택이 「간단」 보기에서 숨은 채 제출되는 경우. 기대: 값이 있으면 「상세」로 열리고 칸이 펼쳐진다(Task 8).

## File Structure

| 파일 | 역할 |
|---|---|
| `crates/controller/src/jennifer/mod.rs` (새) | 모듈 루트. `pub mod` 줄은 그 파일을 만드는 task가 더한다(Task 1 `config`, Task 3 `client`, Task 5 `collector` + 고정 문구 상수) |
| `crates/controller/src/jennifer/config.rs` (새) | `JenniferRunConfig`·`JenniferTarget`·`TargetMode`·`Baseline` 타입과 검증 |
| `crates/controller/src/jennifer/client.rs` (새) | 주소·토큰 검증, `JenniferClient`(도메인 목록·pod 값 원문), 실패 종류 |
| `crates/controller/src/jennifer/collector.rs` (새) | 수집 작업(R16–R28) |
| `crates/controller/src/store/jennifer.rs` (새) | 연결·기준선·`run_jennifer`·표본 행의 DB 함수 |
| `crates/controller/src/store/migrations/0031_jennifer.sql` (새) | 표 셋 |
| `crates/controller/src/api/jennifer.rs` (새) | REST R1–R5 |
| `crates/controller/src/store/runs.rs` | `Profile.jennifer` 칸 |
| `crates/controller/src/api/runs.rs` | `validate_run_config`에 R15, `spawn_run`에 수집 시작 |
| `crates/controller/src/dispatcher/{mod,subprocess}.rs` | `workers_local()` |
| `crates/controller/src/store/{mod,scenarios}.rs`, `api/mod.rs`, `app.rs`, `lib.rs` | 배선 |
| `crates/controller/tests/jennifer_api_test.rs`·`jennifer_collector_test.rs` (새) | 통합 테스트 |
| `ui/src/api/jennifer.ts` (새) | Zod 스키마·fetch 함수 |
| `ui/src/api/schemas.ts`·`hooks.ts` | `ProfileSchema.jennifer`, 훅·쿼리 키 |
| `ui/src/jennifer/selection.ts` (새) | 선택 ↔ `profile.jennifer` 변환, 요약 글자, 브라우저 기억(순수 함수 + prefs) |
| `ui/src/components/jennifer/JenniferConnectionSection.tsx` (새) | 설정 화면 칸 |
| `ui/src/components/jennifer/JenniferCollectFields.tsx` (새) | 실행 창·예약 폼 공용 칸(안 C) |
| `ui/src/pages/SettingsPage.tsx`, `components/Layout.tsx`, `components/run/{RunDialog,ScheduleForm,profileForm}.tsx/ts`, `i18n/ko.ts` | 끼워 넣기 |
| `scripts/fake-jennifer.py` (새) | 라이브 검증용 가짜 서버 |
| `docs/adr/0066-jennifer-metrics-collection.md` (새) | 결정 기록 |

---

### Task 1: `Profile.jennifer` 타입과 검증 (R15)

**Files:**
- Create: `crates/controller/src/jennifer/mod.rs`, `crates/controller/src/jennifer/config.rs`
- Modify: `crates/controller/src/lib.rs`(`pub mod jennifer;`), `crates/controller/src/store/runs.rs`(`Profile`), `crates/controller/src/api/runs.rs`(`validate_run_config`), `Profile {` 리터럴이 있는 모든 파일
- Test: `crates/controller/src/jennifer/config.rs` 인라인 `#[cfg(test)]`, `crates/controller/tests/api_test.rs`

**Interfaces:**
- Produces:
  ```rust
  // jennifer/config.rs
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct JenniferRunConfig { pub targets: Vec<JenniferTarget> }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct JenniferTarget {
      pub connection_id: i64,
      pub mode: TargetMode,
      #[serde(default, skip_serializing_if = "Vec::is_empty")]
      pub domain_ids: Vec<i64>,
  }
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "snake_case")]
  pub enum TargetMode { All, Selected }
  pub const MAX_DOMAIN_IDS: usize = 64;
  /// 실패하면 사용자에게 보일 한국어 사유.
  pub fn validate(cfg: &JenniferRunConfig) -> Result<(), String>;
  // store/runs.rs — Profile
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub jennifer: Option<crate::jennifer::config::JenniferRunConfig>,
  ```

- [ ] **Step 1: 실패하는 단위 테스트 쓰기** — `config.rs` 인라인 테스트:

  ```rust
  #[test] fn selected_one_domain_ok()            // targets 1, Selected, [10000] → Ok
  #[test] fn all_without_ids_ok()                 // All, [] → Ok
  #[test] fn targets_must_be_exactly_one()        // 0개·2개 → Err
  #[test] fn selected_needs_ids()                 // Selected, [] → Err
  #[test] fn selected_rejects_65_ids()            // 65개 → Err, 64개 → Ok
  #[test] fn selected_rejects_duplicate_ids()     // [1,1] → Err
  #[test] fn all_rejects_ids()                    // All, [1] → Err
  #[test] fn profile_without_jennifer_serializes_without_key() // serde_json::to_value(profile) 객체에 "jennifer" 키 없음
  #[test] fn profile_roundtrips_jennifer()        // {"jennifer":{"targets":[{"connection_id":1,"mode":"selected","domain_ids":[10000]}]}} ↔ 타입
  #[test] fn all_mode_serializes_without_domain_ids() // All이면 JSON에 "domain_ids" 키 없음
  ```
  마지막 셋은 `Profile` 최소 JSON(`{"vus":1,"duration_seconds":1}`)을 `serde_json::from_value`로 만들어 쓴다.

- [ ] **Step 2: 실행해 실패 확인** — `cargo nextest run -p handicap-controller jennifer::config` → 컴파일 에러(타입 없음).

- [ ] **Step 3: 타입·`validate`·`Profile.jennifer` 구현.** `Profile {` 리터럴마다 `jennifer: None`을 더한다 — 사이트는 `cargo build --workspace --tests`의 "missing field `jennifer`" 에러로 찾는다(수십 곳 — 수는 컴파일러가 센다). **`..Default::default()`를 붙여 에러를 피하지 않는다.** `grpc/profile.rs::to_proto_profile`은 `jennifer`를 읽지 않는다(proto로 안 나간다) — 그 테스트 픽스처에도 `jennifer: None`만 더한다.

- [ ] **Step 4: `validate_run_config`에 연결** — 함수 앞부분(ramp_down 검사 근처)에:

  ```rust
  if let Some(j) = &profile.jennifer {
      crate::jennifer::config::validate(j).map_err(ApiError::BadRequest)?;
  }
  ```
  `api_test.rs`에 통합 테스트 둘: `run_create_rejects_bad_jennifer_config`(Selected + 빈 `domain_ids` → 400), `run_create_accepts_jennifer_without_connection`(연결 없음 + 올바른 설정 → 201 — R15 「연결이 없어도 거부하지 않는다」).

- [ ] **Step 5: 전체 확인** — `cargo build --workspace --tests` 에러 0, `cargo nextest run -p handicap-controller` 통과.

- [ ] **Step 6: 커밋** — `feat(controller): Profile.jennifer 실행 설정과 검증`

---

### Task 2: 마이그레이션 0031과 store

**Files:**
- Create: `crates/controller/src/store/migrations/0031_jennifer.sql`, `crates/controller/src/store/jennifer.rs`
- Modify: `crates/controller/src/store/mod.rs`(`pub mod jennifer;`, `MIGRATION_SQL_0031` const + `connect()` 끝 execute), `crates/controller/src/store/scenarios.rs`(`delete_cascade` 표 목록에 `run_jennifer_samples`·`run_jennifer`)
- Test: `store/jennifer.rs` 인라인, `crates/controller/tests/scenario_delete_api_test.rs`

**Interfaces:**
- Consumes: `jennifer::config::Baseline`(이 task에서 `config.rs`에 더한다)
- Produces:
  ```rust
  // jennifer/config.rs
  #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct Baseline {
      #[serde(default, skip_serializing_if = "Option::is_none")] pub mem_request_mb: Option<u32>,
      #[serde(default, skip_serializing_if = "Option::is_none")] pub mem_limit_mb: Option<u32>,
      #[serde(default, skip_serializing_if = "Option::is_none")] pub cpu_request_m: Option<u32>,
      #[serde(default, skip_serializing_if = "Option::is_none")] pub cpu_limit_m: Option<u32>,
  }
  impl Baseline { pub fn is_empty(&self) -> bool; }
  pub type Baselines = std::collections::BTreeMap<i64, Baseline>; // JSON 키는 문자열 "10000"

  // store/jennifer.rs
  #[derive(Clone)]                       // Debug는 손으로: token → "***"
  pub struct ConnectionRow { pub id: i64, pub name: String, pub base_url: String, pub token: String,
      pub node_cores: Option<u32>, pub poll_seconds: u32, pub baselines: Baselines, pub updated_at: i64 }
  pub async fn get_connection(db: &Db) -> sqlx::Result<Option<ConnectionRow>>;            // 행 하나(가장 작은 id)
  pub async fn get_connection_by_id(db: &Db, id: i64) -> sqlx::Result<Option<ConnectionRow>>;
  /// 행이 없으면 만들고(name = "Jennifer") 있으면 그 행을 고친다(id 유지). token None = 그대로.
  pub async fn upsert_connection(db: &Db, base_url: &str, token: Option<&str>,
      node_cores: Option<u32>, poll_seconds: u32, now_ms: i64) -> sqlx::Result<ConnectionRow>;
  /// patch에 적힌 도메인만 통째로 바꾼다. is_empty()면 그 도메인을 지운다. 연결이 없으면 Ok(None).
  pub async fn patch_baselines(db: &Db, patch: &Baselines, now_ms: i64) -> sqlx::Result<Option<Baselines>>;
  pub async fn delete_connection(db: &Db) -> sqlx::Result<()>;

  pub struct RunJenniferRow { pub run_id: String, pub snapshot_json: Option<String>, pub domains_json: Option<String>,
      pub started_ms: i64, pub ended_ms: Option<i64>, pub skipped: i64, pub note: Option<String> }
  pub async fn insert_run(db: &Db, run_id: &str, snapshot_json: Option<&str>, started_ms: i64,
      ended_ms: Option<i64>, note: Option<&str>) -> sqlx::Result<()>;
  pub async fn set_domains(db: &Db, run_id: &str, domains_json: &str) -> sqlx::Result<()>;
  pub async fn add_skipped(db: &Db, run_id: &str, n: i64) -> sqlx::Result<()>;
  pub async fn set_note(db: &Db, run_id: &str, note: &str) -> sqlx::Result<()>;
  pub async fn finish_run(db: &Db, run_id: &str, ended_ms: i64) -> sqlx::Result<()>;
  pub async fn get_run(db: &Db, run_id: &str) -> sqlx::Result<Option<RunJenniferRow>>;

  pub struct SampleInsert<'a> { pub run_id: &'a str, pub connection_id: i64, pub domain_id: i64, pub seq: i64,
      pub sent_ms: i64, pub recv_ms: i64, pub ok: bool, pub error_kind: Option<&'a str>,
      pub http_status: Option<u16>, pub body_gz: Option<&'a [u8]> }
  pub async fn insert_sample(db: &Db, s: &SampleInsert<'_>) -> sqlx::Result<()>;
  pub async fn count_samples(db: &Db, run_id: &str) -> sqlx::Result<i64>;   // 테스트·조각 B용
  ```

- [ ] **Step 1: 마이그레이션 SQL 쓰기** — `/new-migration` 스킬의 3a 경로(`.sql` + const + `connect()` 끝 execute, const 수 = execute 수 교차검증):

  ```sql
  CREATE TABLE IF NOT EXISTS jennifer_connections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    base_url TEXT NOT NULL,
    token TEXT NOT NULL,
    node_cores INTEGER,
    poll_seconds INTEGER NOT NULL,
    baselines_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
  );
  CREATE TABLE IF NOT EXISTS run_jennifer (
    run_id TEXT PRIMARY KEY,
    snapshot_json TEXT,
    domains_json TEXT,
    started_ms INTEGER NOT NULL,
    ended_ms INTEGER,
    skipped INTEGER NOT NULL DEFAULT 0,
    note TEXT
  );
  CREATE TABLE IF NOT EXISTS run_jennifer_samples (
    run_id TEXT NOT NULL,
    connection_id INTEGER NOT NULL,
    domain_id INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    sent_ms INTEGER NOT NULL,
    recv_ms INTEGER NOT NULL,
    ok INTEGER NOT NULL,
    error_kind TEXT,
    http_status INTEGER,
    body_gz BLOB,
    PRIMARY KEY (run_id, connection_id, domain_id, seq)
  );
  ```
  `sqlx::query`는 한 번에 여러 문장을 실행한다(기존 다문장 마이그레이션 `0027_run_section_metrics.sql`과 같은 방식인지 그 파일로 확인하고 따른다).

- [ ] **Step 2: 실패하는 store 테스트 쓰기**(인라인, `store::connect(":memory:")` 계열 기존 헬퍼 사용):

  ```rust
  #[tokio::test] async fn upsert_creates_then_updates_same_id()   // 두 번 upsert → id 같음, base_url 바뀜
  #[tokio::test] async fn upsert_without_token_keeps_token()      // token None → 옛 토큰 그대로
  #[tokio::test] async fn delete_then_register_gives_new_id()     // upsert→delete→upsert: 새 id > 옛 id (AUTOINCREMENT)
  #[tokio::test] async fn patch_baselines_replaces_only_named()   // {1:{mem 2048}} 뒤 {2:{cpu 500}} → 둘 다 있음
  #[tokio::test] async fn patch_baselines_empty_entry_removes()   // {1:{}} → 도메인 1 항목 없음
  #[tokio::test] async fn patch_baselines_without_connection_is_none()
  #[tokio::test] async fn connection_debug_hides_token()          // format!("{:?}", row)에 "tok-test-1" 없음, "***" 있음
  #[tokio::test] async fn run_row_lifecycle()                     // insert_run→set_domains→add_skipped(2)→set_note→finish_run → get_run 값
  #[tokio::test] async fn sample_insert_and_count()               // ok 1행(body_gz Some) + 실패 1행 → count 2
  #[tokio::test] async fn migration_is_idempotent()               // tempfile 경로의 같은 DB 파일에 connect 두 번 → 에러 없음, 첫 연결에서 넣은 연결 행이 둘째 연결에서 읽힌다(`:memory:`는 연결마다 새 DB라 쓰지 않는다)
  #[tokio::test] async fn concurrent_first_upserts_make_one_row() // tempfile DB(운영과 같은 파일 DB)에서 upsert 둘을 동시에(tokio::join!) → 행 수 1
  ```
  토큰 픽스처는 `tok-test-1`(따옴표·비ASCII 없음 — working-rules §3).

- [ ] **Step 3: 실패 확인** — `cargo nextest run -p handicap-controller store::jennifer` → 컴파일 에러.

- [ ] **Step 4: 구현.** `upsert_connection`·`patch_baselines`는 읽고-고쳐-쓰기이므로 `db.begin_with("BEGIN IMMEDIATE")` 트랜잭션으로 묶는다(선례 `api/monitor_transfer.rs`의 `state.db.begin_with("BEGIN IMMEDIATE")` — 동시 첫 등록이 행 둘을 만들지 않게). 되돌려 확인: 그냥 `begin()`으로 바꾸면 `concurrent_first_upserts_make_one_row`가 RED(행 2)인지 한 번 본다 — RED가 안 나면 그 테스트로는 못 잡는 것이니 그 사실을 보고한다. `baselines_json`은 `Baselines`의 `serde_json` 문자열. 키 `i64` ↔ JSON 문자열 키는 `BTreeMap<i64, _>`의 serde 기본 동작(정수 키를 문자열로 쓰고 읽는다)에 맡기고, 테스트 `patch_baselines_replaces_only_named`에서 저장된 JSON 글자가 `{"1":…,"2":…}`임을 단언한다.

- [ ] **Step 5: 삭제 연쇄** — `scenario_delete_api_test.rs`에 `delete_cascades_jennifer_tables`(run 하나에 `run_jennifer` 행 + 표본 1행을 넣고 시나리오 삭제 → 두 표 0행). 실패 확인 뒤 `delete_cascade` 목록에 두 표를 더한다.

- [ ] **Step 6: 확인·커밋** — `cargo nextest run -p handicap-controller` 통과. `feat(controller): Jennifer 연결·수집 기록 표와 store (migration 0031)`

---

### Task 3: Jennifer HTTP 클라이언트 (R6·R7·R25)

**Files:**
- Modify: `Cargo.toml`(워크스페이스 `flate2 = "1"`), `crates/controller/Cargo.toml`(`flate2.workspace = true`)
- Create: `crates/controller/src/jennifer/client.rs`
- Modify: `crates/controller/src/jennifer/mod.rs`(`pub mod client;`)
- Test: 인라인(검증 함수), `crates/controller/tests/jennifer_client_test.rs`(wiremock)

**Interfaces:**
- Produces:
  ```rust
  pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
  pub const DOMAIN_LIST_TIMEOUT: Duration = Duration::from_secs(10);
  /// R6. 성공하면 끝의 "/"를 뗀 정규화 주소("http://10.0.0.10:7900").
  pub fn validate_base_url(raw: &str) -> Result<String, String>;
  pub fn validate_token(raw: &str) -> Result<(), String>;
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum FetchErrorKind { Timeout, Connect, HttpStatus, BadBody }
  impl FetchErrorKind { pub fn as_str(self) -> &'static str; } // "timeout"|"connect"|"http_status"|"bad_body"
  #[derive(Debug)]                    // 주소·토큰·원인 글자를 담지 않는다
  pub struct FetchError { pub kind: FetchErrorKind, pub http_status: Option<u16> }
  #[derive(Debug, Clone, PartialEq, Serialize)]
  pub struct DomainInfo { pub domain_id: i64, pub name: String, pub instances_total: u32, pub instances_live: u32 }
  pub struct JenniferClient { /* reqwest::Client, base_url, token */ }   // Debug 손으로: token "***"
  impl JenniferClient {
      pub fn new(base_url: &str, token: &str) -> Result<Self, String>;
      pub async fn list_domains(&self, timeout: Duration) -> Result<Vec<DomainInfo>, FetchError>;
      /// 응답 본문 원문(검증: JSON 객체 + `result` 배열).
      pub async fn fetch_instances(&self, domain_id: i64, timeout: Duration) -> Result<Vec<u8>, FetchError>;
  }
  pub fn gzip(raw: &[u8]) -> Vec<u8>;                         // flate2, 압축 단계 6
  pub fn gunzip(gz: &[u8]) -> std::io::Result<Vec<u8>>;       // 조각 B·테스트용
  ```

- [ ] **Step 1: 검증 함수 테스트(인라인)**

  ```rust
  // validate_base_url
  ok:  "http://10.0.0.10:7900" → 그대로 · "https://jennifer.example/" → "https://jennifer.example"
  err: "ftp://h" · "http://" · "http://h/path" · "http://h?x=1" · "http://h#f" · "http://user:pw@h" · "h:7900" · ""
  // validate_token
  ok:  "tok-test-1" · "Bearer abc def" · 4096자
  err: "" · 4097자 · "a\nb" · "a\rb" · "a\tb" · "토큰"
  ```
  주소 파싱은 `reqwest::Url`로 하고, 가린 값이 아니라 **파싱 결과의 `username()`·`password()`·`path()`·`query()`·`fragment()`**로 판정한다(컨트롤러 CLAUDE.md 「URL 사용자정보 가림은 문자열 스캔만으론 샌다」).

- [ ] **Step 2: wiremock 테스트(`jennifer_client_test.rs`)**

  ```rust
  list_domains_parses_sample()         // {"result":[{"domainId":10000,"name":"테스트서비스A","instanceCount":{"total":24,"live":24,"stopped":0,"unlicensed":0}}]} → DomainInfo{10000,"테스트서비스A",24,24}
  list_domains_sends_token_header()    // wiremock header("authorization","tok-test-1") 매치
  fetch_instances_returns_raw_body()   // 받은 바이트 == 보낸 바이트, query_param("domain_id","10000")
  fetch_non_2xx_is_http_status()       // 401 → kind HttpStatus, http_status Some(401)
  fetch_not_json_object_is_bad_body()  // "[]" · "hello" · {"x":1}(result 없음) · {"result":3}
  fetch_over_8mib_is_bad_body()        // 8 MiB + 1 바이트 본문 → BadBody
  fetch_timeout_is_timeout()           // set_delay(300ms), timeout 50ms → Timeout
  fetch_refused_is_connect()           // 닫힌 포트(서버를 drop한 뒤 주소) → Connect
  redirect_is_not_followed()           // 302 Location: 다른 wiremock → HttpStatus(302), 둘째 서버 요청 0건
  errors_never_contain_token_or_url()  // 위 실패 각각 format!("{:?}", err)에 "tok-test-1"·서버 주소 없음
  client_debug_hides_token()
  gzip_roundtrip()                     // gunzip(gzip(x)) == x
  ```

- [ ] **Step 3: 실패 확인** — `cargo nextest run -p handicap-controller --test jennifer_client_test` → 컴파일 에러.

- [ ] **Step 4: 구현.** `reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy()`. 헤더 값은 `HeaderValue::from_str` 뒤 `set_sensitive(true)`. 본문은 `Response::chunk()` 반복으로 읽으며(컨트롤러의 reqwest에는 `stream` 기능이 없다) 누적이 `MAX_BODY_BYTES`를 넘는 순간 멈춘다. `reqwest::Error` → `FetchErrorKind` 매핑: `is_timeout()` → `Timeout`, 그 밖의 전송 실패 → `Connect`, 본문 읽기 실패 → `BadBody`. **`reqwest::Error`를 `FetchError`에 담거나 글자로 바꾸지 않는다.** 전체 요청(헤더 + 본문)에 `timeout`을 건다(`tokio::time::timeout`으로 감싼다 — reqwest의 요청 타임아웃은 본문 스트림 도중을 덮지 않을 수 있으므로).

- [ ] **Step 5: 확인·커밋** — 통과. `feat(controller): Jennifer HTTP 클라이언트 (고정 경로·토큰 가림·본문 상한)`

---

### Task 4: REST API (R1–R5)

**Files:**
- Create: `crates/controller/src/api/jennifer.rs`, `crates/controller/tests/jennifer_api_test.rs`
- Modify: `crates/controller/src/api/mod.rs`, `crates/controller/src/app.rs`(라우트)

**Interfaces:**
- Consumes: Task 2 store 함수, Task 3 `JenniferClient`·`validate_*`·`DomainInfo`
- Produces(와이어 — Task 6의 Zod가 1:1로 맞춘다):
  - `GET /api/jennifer/connection` → `{"registered":false}` 또는 `{"registered":true,"id":1,"name":"Jennifer","base_url":"http://…","node_cores":8|null,"poll_seconds":5,"baselines":{"10000":{"mem_request_mb":2048}}}`
  - `PUT /api/jennifer/connection` 본문 `{"base_url":string,"token"?:string,"node_cores":number|null,"poll_seconds":number}` → 200 + GET과 같은 `registered:true` 모양
  - `PUT /api/jennifer/baselines` 본문 `{"<domain_id>":{…}}` → 200 `{"baselines":{…}}`, 연결 없음 404
  - `DELETE /api/jennifer/connection` → 204(없어도 204)
  - `GET /api/jennifer/domains` → 200 `{"domains":[{"domain_id","name","instances_total","instances_live"}]}`, 연결 없음 404, Jennifer 실패 502 `{"error":"…"}`

- [ ] **Step 1: 실패하는 통합 테스트 쓰기**(`jennifer_api_test.rs`, `settings_api_test.rs`의 `make_app` 모양을 따르고 Jennifer 쪽은 wiremock):

  ```rust
  get_unregistered()                         // {"registered":false} 정확히
  put_creates_and_get_returns_without_token() // PUT 200 → GET 본문 글자에 "tok-test-1" 없음, 키 "token" 없음
  put_first_time_requires_token()            // token 없이 첫 PUT → 400
  put_same_url_without_token_keeps_token()   // 둘째 PUT(token 없음, 같은 base_url) 200 → domains 호출이 옛 토큰으로 성공
  put_changed_url_requires_token()           // base_url 다름 + token 없음 → 400 (S1)
  put_node_cores_null_clears()               // node_cores 8 → null PUT → GET null
  put_validates()                            // poll_seconds 4·61, node_cores 0·1025, 나쁜 주소, 나쁜 토큰 → 각각 400
  put_wrong_types_are_422()                  // poll_seconds "5"(글자)·node_cores -1(u32에 안 맞음)·모르는 키 → 422 (axum Json 추출기의 답 그대로 — 요청 구조체에 `#[serde(deny_unknown_fields)]`)
  put_normalizes_trailing_slash()            // "http://h:1/" → GET base_url "http://h:1"; 뒤 PUT "http://h:1"(token 없음)은 같은 주소로 취급 → 200
  baselines_put_merges_and_validates()       // 두 번 PUT → 합쳐짐; 값 0·10_000_001 → 400; 키 "abc"·값 글자·모르는 칸 → 422
  baselines_put_without_connection_404()
  delete_removes_and_is_idempotent()         // 204, 204, GET registered:false
  domains_unregistered_404()
  domains_ok()                               // wiremock 목록 → 200 본문
  domains_upstream_failure_is_502_without_secrets() // 401(업스트림 본문에 표식 글자 "UPSTREAM-BODY")·닫힌 포트 → 502, 본문에 토큰·주소·"UPSTREAM-BODY" 없음
  // 인라인 단위 테스트(api/jennifer.rs): upstream_message가 네 종류에 아래 네 문구를 글자 그대로 낸다(타임아웃은 여기서 덮는다 — 10초를 기다리는 통합 테스트는 두지 않는다)
  ```

- [ ] **Step 2: 실패 확인** — 라우트 없음(404 또는 컴파일 에러).

- [ ] **Step 3: 구현.** 본문은 axum `Json<T>`로 받는다(`Content-Type` 검사 유지) — 모양·타입이 틀리면 axum이 422를 낸다. 값 범위·주소·토큰 규칙 위반은 핸들러가 400(`ApiError::BadRequest`, 한국어 사유)을 낸다. 그 밖에 404·502. 문구 함수 `fn upstream_message(e: &FetchError) -> String`. 502용 변형이 `ApiError`에 없으면 `crates/controller/src/error.rs`에 `BadGateway(String)`을 더한다(`{error}` 래핑, 기존 변형 모양 그대로). 502 문구는 `FetchError`만으로 만든다:
  - `Timeout` → `Jennifer가 응답하지 않았습니다(10초)`
  - `Connect` → `Jennifer에 연결하지 못했습니다`
  - `HttpStatus` → `Jennifer가 {status}로 답했습니다`
  - `BadBody` → `Jennifer 응답을 읽지 못했습니다`

  PUT의 토큰 규칙: 저장된 행이 없거나 정규화한 `base_url`이 저장된 값과 다르면 `token` 필수. 핸들러는 store `.await`를 끝낸 값만 돌려준다. `PUT /baselines` 본문은 `Baselines`(`deny_unknown_fields`)로 받고 값 범위 1–10,000,000을 검사한다.

- [ ] **Step 4: 확인·커밋** — 통과. `feat(controller): Jennifer 연결·기준선·도메인 목록 REST`

---

### Task 5: 수집 작업 (R16–R28)

**Files:**
- Create: `crates/controller/src/jennifer/collector.rs`, `crates/controller/tests/jennifer_collector_test.rs`
- Modify: `crates/controller/src/jennifer/mod.rs`(`pub mod collector;` + 문구 상수), `crates/controller/src/dispatcher/mod.rs`·`subprocess.rs`(`workers_local`), `crates/controller/src/api/runs.rs`(`spawn_run`)

**Interfaces:**
- Consumes: Task 1 타입, Task 2 store, Task 3 클라이언트
- Produces:
  ```rust
  // dispatcher/mod.rs — 기본 구현 있는 trait 메서드
  fn workers_local(&self) -> bool { false }        // SubprocessDispatcher만 true로 override

  // jennifer/collector.rs
  pub struct Timing { pub interval: Duration, pub request_timeout: Duration, pub domain_list_timeout: Duration }
  impl Timing { pub fn from_poll_seconds(poll_seconds: u32) -> Self; } // interval = poll초, request_timeout = (poll − 1)초, 목록 10초
  // 수명 상한은 StartArgs.lifetime_cap 하나뿐이다(Timing에는 없다).
  pub fn lifetime_cap(profile: &Profile, startup_grace_s: u64, backstop_grace_s: u64) -> Duration; // Global Constraints의 식
  pub struct StartArgs { pub db: Db, pub run_id: String, pub config: JenniferRunConfig,
                         pub workers_local: bool, pub lifetime_cap: Duration }
  /// spawn_run이 부른다. `tokio::spawn(run_collector(args, None))`만 하고 바로 돌아온다(DB를 읽지 않는다).
  pub fn start(args: StartArgs) -> tokio::task::JoinHandle<()>;
  /// 테스트가 짧은 간격을 넣는 본체. start는 연결의 poll_seconds로 Timing을 만들어 이것을 부른다.
  pub async fn run_collector(args: StartArgs, timing_override: Option<Timing>);
  ```
  `snapshot_json` 모양(조각 B가 읽는다): `{"connection_id":1,"connection_name":"Jennifer","poll_seconds":5,"node_cores":8|null,"mode":"selected"|"all","domain_ids":[10000],"baselines":{"10000":{…}},"workers_local":true}` — `domain_ids`는 늘 있는 배열(`all`이면 `[]`). `domains_json` 모양: `[{"domain_id":10000,"name":"테스트서비스A"|null}]`.

- [ ] **Step 1: 실패하는 테스트 쓰기**(`jennifer_collector_test.rs`). 가짜 Jennifer는 **테스트 파일 안의 작은 axum 서버**(`tokio::net::TcpListener` + `axum::serve`)로 만든다 — wiremock의 `set_delay`는 응답기가 돌아온 뒤에 걸려서 「동시에 걸린 요청 수」를 셀 수 없다. 가짜 서버는 `Arc<FakeState>`로 조절한다: 응답 지연(ms)·상태 코드·목록 실패 횟수·도메인 목록, 그리고 관찰 값(경로별 요청 기록 `(시각, domain_id, authorization 값)`, 도메인별 진행 중 수와 그 최댓값). DB는 임시 파일, run 행은 `runs::insert` 뒤 테스트가 상태를 직접 바꾼다(`set_status`·`mark_failed_if_active`). 타이밍은 `Timing { interval: 100ms, request_timeout: 80ms, domain_list_timeout: 200ms }`, `lifetime_cap` 5초를 기본으로 넣는다. **기다림은 고정 sleep이 아니라 「조건이 될 때까지 20ms마다 확인, 5초 넘으면 실패」 도우미(`wait_until`)로 한다**(느린 CI에서 차례가 밀려도 흔들리지 않게). **가상 시계(`tokio::time::pause`)를 쓰지 않는다**(sqlx 풀과 충돌 — 컨트롤러 CLAUDE.md).

  ```rust
  no_connection_writes_note_only()        // 연결 없음 → run_jennifer: snapshot NULL, note NOTE_NO_CONNECTION, started_ms == ended_ms, 표본 0, Jennifer 요청 0
  unknown_connection_id_is_no_connection()// 연결 id 1인데 config.connection_id 99 → 위와 같음
  pending_run_is_not_polled()             // 상태 pending으로 300ms(여기만 고정 대기) → 가짜 서버가 받은 요청 0건(/api/domain 포함 — pending 동안은 Jennifer를 전혀 부르지 않는다)
  running_run_is_polled_each_interval()   // running → wait_until(표본 3개) → seq가 0,1,2로 연속, ok=1, gunzip(body_gz) == 서버 본문, 이웃한 sent_ms 차이 ≥ 50ms(밀린 차례를 몰아서 돌지 않는지만 본다)
  selected_two_domains_same_seq()         // 도메인 2개 → 같은 seq가 두 domain_id에 각각 있음
  snapshot_written_at_start()             // snapshot_json == 기대 JSON(위 모양, workers_local 인자 반영, baselines는 연결의 것)
  snapshot_not_changed_by_later_edit()    // 수집 중 연결의 node_cores·baselines 고침 → snapshot 그대로
  domains_json_written_when_list_arrives()// 목록 처음 2번 500, 그 뒤 200 → domains_json 채워짐, 그 전에도 selected는 수집됨
  all_mode_waits_for_list()               // all + 목록 계속 500 + running → 표본 0; 끝난 뒤 note NOTE_NO_DOMAIN_LIST
  all_mode_never_running_is_never_polled() // all + pending → failed → note NOTE_NEVER_POLLED(목록 요청 0건)
  all_mode_collects_every_domain()        // 목록 3개 → 도메인 3개 표본
  terminal_then_one_more_poll()           // 가짜 서버가 **둘째 instance 요청을 처리하는 도중(응답하기 전)** run 상태를 completed로 바꾼다(그 차례는 이미 running을 읽었다) → wait_until(ended_ms Some) → 그 바꾼 뒤에 온 instance 요청이 정확히 1건(마지막 차례), 표본 행 3개, 그 뒤 300ms 동안 요청 없음
  never_polled_note()                     // pending → failed(한 번도 running 아님) → 표본 0, note NOTE_NEVER_POLLED, ended_ms Some
  failure_rows_recorded()                 // 서버 500 → ok=0, error_kind "http_status", http_status 500, body_gz NULL
  timeout_rows_recorded()                 // 가짜 서버 지연 200ms > request_timeout 80ms → error_kind "timeout"
  skip_when_previous_in_flight()          // request_timeout 300ms·interval 100ms·서버 지연 250ms → wait_until(skipped ≥ 1), 가짜 서버의 도메인별 진행 중 최댓값 == 1
  ended_after_in_flight_rows_written()    // request_timeout 300ms·서버 지연 150ms 중 completed → wait_until(ended_ms Some) 직후의 표본 수 == 300ms 뒤의 표본 수, 그리고 가짜 서버가 받은 instance 요청 수 == 표본 행 수
  connection_deleted_midrun_stops()       // 수집 중 delete_connection → note NOTE_CONNECTION_CHANGED, 그 뒤 요청 0
  base_url_changed_midrun_stops()         // base_url을 둘째 가짜 서버로 → 같은 note, 둘째 서버 요청 0
  token_changed_midrun_continues()        // 토큰만 바꿈 → 그 뒤 요청이 새 토큰 헤더로 옴, 수집 계속
  lifetime_cap_stops()                    // args.lifetime_cap 300ms + 계속 running → note NOTE_LIFETIME_CAP, ended_ms Some
  status_read_failure_stops()             // 수집 중 db.close() → JoinHandle이 5초 안에 끝난다(닫힌 풀에 계속 매달리지 않는다 — R20)
  run_row_gone_stops_without_final_poll() // 수집 중 runs 행을 지움 → 그 뒤 요청 0, 작업이 끝난다
  sample_insert_failure_continues()       // 수집 중 표본 표를 지움(DROP TABLE) → 작업이 죽지 않고 completed 뒤 ended_ms를 쓴다
  slow_domain_list_does_not_block_polling() // selected + /api/domain 지연 1초(domain_list_timeout 2초) → 그 1초 안에 표본 3개 이상
  run_status_untouched_by_failures()      // 서버가 전부 실패해도 runs.status·message 그대로
  rows_never_contain_token()              // 실패·성공이 섞인 run 뒤 run_jennifer·표본의 모든 TEXT 칸에 "tok-test-1"·가짜 서버 주소 없음(로그는 Task 10 라이브 grep이 본다)
  // collector.rs 인라인 단위 테스트(값은 계산해 둔 것):
  lifetime_cap_formula()                  // duration 60초·http_timeout 30초·startup 90·backstop 120 → 60 + max(90, 45) + 120 + 180 = 450초 / http_timeout 100초면 60 + max(90, 115) + 120 + 180 = 475초
  timing_from_poll_seconds()              // 5 → interval 5초·request_timeout 4초·목록 10초 / 60 → 60초·59초·10초
  ```
  그리고 `api/runs.rs` 인라인 테스트(`state_with_counting` 상태 + `super::spawn_run`을 직접 부른다 — `call_spawn_run`은 늘 `plain_profile`을 만들어 `jennifer`를 넣을 수 없다): `spawn_run_starts_collector_when_profile_has_jennifer`(연결 없음 + `profile.jennifer` → `spawn_run` 뒤 200ms 안에 `run_jennifer` 행이 `NOTE_NO_CONNECTION`으로 생김), `spawn_run_without_jennifer_writes_no_row`.

- [ ] **Step 2: 실패 확인** — 컴파일 에러.

- [ ] **Step 3: 구현.** 루프의 순서(차례마다):
  1. 수명 상한 검사(R21) → 넘었으면 note·마무리.
  2. run 상태 읽기(R20). 실패 → `NOTE_STATUS_READ_FAILED` 쓰기 시도 → 끝.
  3. 연결 다시 읽기(R27). 없거나 `base_url` 다름 → `NOTE_CONNECTION_CHANGED` → 마무리. 토큰이 다르면 새 `JenniferClient`.
  4. 상태가 `pending`이면 여기서 다음 차례로(Jennifer를 전혀 부르지 않는다 — 목록도).
  5. 목록을 아직 못 받았고 목록 요청이 진행 중이 아니면 **목록 요청을 따로 띄운다**(`JoinHandle<Option<Vec<DomainInfo>>>`, 제한 시간 `domain_list_timeout`). 루프는 그 결과를 기다리지 않고, 다음 차례들에서 `is_finished()`면 거둬 `set_domains`를 한다(실패면 다음 차례에 다시 띄운다). `all`은 목록이 올 때까지 대상 도메인이 없다.
  6. `running`이면 도메인마다 요청 작업을 띄운다(진행 중인 도메인은 건너뛰고 `add_skipped`). 끝난 상태면 「한 번이라도 불렀다」일 때 마지막 한 차례를 띄우고 루프를 나온다.
  7. 마무리: 진행 중 작업(도메인 요청·목록 요청)을 모두 기다린 뒤(R20) note를 정하고 `finish_run`. note 규칙(이미 note가 적힌 경우 — 수명 상한·연결 바뀜 — 는 그대로 둔다): `/api/realtime/instance`를 한 번도 안 불렀을 때만 쓴다. 그중 `all`이고 `running` 차례를 한 번 이상 돌았고 목록을 끝내 못 받았으면 `NOTE_NO_DOMAIN_LIST`, 그 밖에는 `NOTE_NEVER_POLLED`(`all`인데 `pending`에서 바로 끝난 run 포함).

  run 행이 없어졌으면(`runs::get`이 `Ok(None)` — 시나리오가 지워졌다) 새 요청을 띄우지 않고, 진행 중 작업만 기다린 뒤 `finish_run` 없이 끝낸다(연쇄 삭제로 `run_jennifer` 행도 이미 없다).

  - 차례 간격은 `tokio::time::interval` + `MissedTickBehavior::Skip` — 밀린 차례를 몰아서 돌지 않는다.
  - 도메인별 「진행 중」은 `HashMap<i64, JoinHandle<()>>`의 `is_finished()`로 본다. 요청 작업 하나 = `fetch_instances` → `gzip` → `insert_sample`(실패하면 `tracing::warn!(run_id, domain_id, seq, "jennifer sample insert failed")` — 토큰·주소·본문 필드 없음).
  - `seq`는 `running` 차례마다 1씩 오른다(`pending` 차례는 세지 않는다).
  - 시각은 `SystemTime` 기준 밀리초(`now_ms` 기존 헬퍼가 있으면 그것).
  - `start`는 `tokio::spawn(run_collector(args, None))`만 한다.

- [ ] **Step 4: `spawn_run`에 연결** — `runs::insert(...)`가 `row`를 돌려준 바로 다음 줄:

  ```rust
  if let Some(cfg) = &profile.jennifer {
      crate::jennifer::collector::start(crate::jennifer::collector::StartArgs {
          db: state.db.clone(),
          run_id: row.id.clone(),
          config: cfg.clone(),
          workers_local: state.dispatcher.workers_local() && !state.coord.is_pool_mode(),
          lifetime_cap: crate::jennifer::collector::lifetime_cap(
              profile,
              state.settings.run_startup_grace_seconds(),
              state.settings.run_backstop_grace_seconds(),
          ),
      });
  }
  ```
  `lifetime_cap`의 예상 run 길이는 `handicap_proto::run_duration_secs(&to_proto_profile(profile))`(이미 `spawn_run`이 쓰는 값과 같은 함수).

- [ ] **Step 5: 되돌려 확인(teeth check)** — 네 테스트가 정말 잡는지 한 번씩 본다: ① `ended_after_in_flight_rows_written`: 마무리의 「진행 중 작업 기다리기」를 빼면 RED ② `skip_when_previous_in_flight`: 건너뛰기 조건을 빼면 RED(동시 요청 2) ③ `rows_never_contain_token`: `note`에 토큰을 일부러 넣으면 RED ④ `terminal_then_one_more_poll`: 마지막 차례를 빼면 RED(바꾼 뒤 요청 0건). 각각 원복 뒤 GREEN.

- [ ] **Step 6: 확인·커밋** — `cargo nextest run -p handicap-controller` 통과(새 통합 테스트 파일 20회 반복 실행으로 흔들림 확인: `cargo nextest run -p handicap-controller --test jennifer_collector_test --stress-count 20` — nextest 버전에 이 옵션이 없으면 셸 반복 없이 같은 명령을 20번 실행). `feat(controller): run 도는 동안 Jennifer 수집 작업`

---

### Task 6: UI — API 클라이언트·스키마·문구·메뉴 이름

**Files:**
- Create: `ui/src/api/jennifer.ts`, `ui/src/api/__tests__/jennifer.test.ts`, `ui/src/jennifer/selection.ts`, `ui/src/jennifer/__tests__/selection.test.ts`
- Modify: `ui/src/api/schemas.ts`(`ProfileSchema`), `ui/src/api/hooks.ts`, `ui/src/i18n/ko.ts`, `ui/src/components/__tests__/Layout.test.tsx`

**Interfaces:**
- Produces:
  ```ts
  // api/schemas.ts
  export const JenniferTargetSchema = z.object({ connection_id: z.number().int(),
    mode: z.enum(["all","selected"]), domain_ids: z.array(z.number().int()).optional() }).strict();
  export const JenniferRunConfigSchema = z.object({ targets: z.array(JenniferTargetSchema) }).strict();
  // ProfileSchema에: jennifer: JenniferRunConfigSchema.optional()
  // api/jennifer.ts
  export const BaselineSchema  // 네 값 모두 z.number().int().optional(), .strict()
  export type Baseline; export type Baselines = Record<string, Baseline>;
  export const JenniferConnectionSchema = z.discriminatedUnion("registered", [
    z.object({ registered: z.literal(false) }).strict(),
    z.object({ registered: z.literal(true), id: z.number().int(), name: z.string(), base_url: z.string(),
      node_cores: z.number().int().nullable(), poll_seconds: z.number().int(), baselines: z.record(z.string(), BaselineSchema) }).strict() ]);
  export const JenniferDomainSchema  // { domain_id, name, instances_total, instances_live } .strict()
  export function getJenniferConnection(): Promise<JenniferConnection>;
  export function putJenniferConnection(body: { base_url: string; token?: string; node_cores: number | null; poll_seconds: number }): Promise<JenniferConnection>;
  export function putJenniferBaselines(patch: Baselines): Promise<Baselines>;
  export function deleteJenniferConnection(): Promise<void>;
  export function getJenniferDomains(): Promise<JenniferDomain[]>;
  // api/hooks.ts
  queryKeys.jenniferConnection = () => ["jennifer","connection"]; queryKeys.jenniferDomains = () => ["jennifer","domains"];  // 기존 queryKeys처럼 평평하게
  export function useJenniferConnection(); usePutJenniferConnection(); useDeleteJenniferConnection();
  export function useJenniferDomains(enabled: boolean);   // retry: false, staleTime 0
  // jennifer/selection.ts — 순수 함수
  export type JenniferSelection = { mode: "none" } | { mode: "all" } | { mode: "selected"; domainIds: number[] };
  export function selectionToConfig(sel: JenniferSelection, connectionId: number): JenniferRunConfig | undefined; // none → undefined
  export function selectionFromConfig(cfg: JenniferRunConfig | undefined, connectionId: number | undefined):
    { kind: "selection"; selection: JenniferSelection } | { kind: "orphan" };  // cfg의 connection_id가 지금 연결과 다르거나 연결 없음 → orphan; cfg 없음 → selection none
  export function selectionHint(sel: JenniferSelection): string | undefined;   // none → undefined, all → ko.jennifer.hintAll, selected → ko.jennifer.hintSelected(n)
  export function baselineSummary(b: Baseline | undefined): string | null;     // 없거나 네 값 다 없으면 null
  export function readRememberedSelection(): JenniferRunConfig | "none" | null; // 키 "handicap:run:jennifer-selection:v1", try/catch, Zod 통과 못 하면 null
  export function writeRememberedSelection(v: JenniferRunConfig | "none"): void;
  ```

- [ ] **Step 1: 실패하는 테스트 쓰기**

  `selection.test.ts`:
  ```ts
  selectionToConfig: none → undefined · all(conn 3) → {targets:[{connection_id:3,mode:"all"}]}(domain_ids 키 없음) · selected [2,1] → domain_ids [2,1]
  selectionFromConfig: undefined → selection none · conn 일치 all → selection all · conn 불일치 → orphan · 연결 undefined + cfg 있음 → orphan · targets 0개/2개 → orphan
  selectionHint: none → undefined · all → "전체 도메인" · selected 3개 → "도메인 3개"
  baselineSummary: undefined → null · {} → null
    · {mem_request_mb:2048,mem_limit_mb:4096,cpu_request_m:500,cpu_limit_m:2000} → "메모리 2,048 / 4,096 MB · CPU 500 / 2,000 m (requests / limits)"
    · {mem_request_mb:1024} → "메모리 1,024 / – MB (requests / limits)"
    · {cpu_limit_m:2000} → "CPU – / 2,000 m (requests / limits)"
  remembered: write {targets…} → read 같은 값 · write "none" → "none" · 깨진 JSON → null · localStorage가 throw → null(던지지 않음)
  ```
  `jennifer.test.ts`: `ProfileSchema.parse({...최소, jennifer:{targets:[{connection_id:1,mode:"selected",domain_ids:[10000]}]}})`가 `jennifer`를 **보존**한다 / `jennifer` 없는 입력의 출력에 키가 없다 / `JenniferConnectionSchema`가 서버의 `node_cores: null`과 `{"registered":false}`를 통과시키고 모르는 키(`token`)를 거부한다.

  `Layout.test.tsx`: 메뉴 글자 기대값 「운영 상한」 → 「설정」.

- [ ] **Step 2: 실패 확인** — `cd ui && pnpm test src/jennifer src/api/__tests__/jennifer.test.ts src/components/__tests__/Layout.test.tsx`(`--`를 붙이면 걸러지지 않고 전체가 돈다).

- [ ] **Step 3: 구현.** `ko.ts`:
  - `nav.settings`: `"설정"`, `opsSettings.title`: `"설정"`. 새 키 `opsSettings.groupLimits: "운영 상한"`, `opsSettings.groupIntegrations: "외부 연동"`. (`grep -rn "운영 상한" ui/src crates --include='*.ts' --include='*.tsx' --include='*.rs'`의 다른 매치 — `ko.ts`의 다른 문구·`crates/engine/src/executor.rs` 주석 — 는 화면 제목이 아니므로 그대로 둔다. 구현자가 그 grep을 돌려 화면 제목으로 쓰인 곳이 더 없는지 확인한다.)
  - 새 묶음 `jennifer`(글자는 목업 그대로):
    ```ts
    jennifer: {
      settingsTitle: "Jennifer 연동",
      settingsHint: "run이 도는 동안 Jennifer의 서버 지표를 모아 리포트에 남깁니다",
      registered: "등록됨", notRegistered: "등록하지 않음",
      urlLabel: "Jennifer 주소",
      urlDesc: "컨트롤러가 도는 PC에서 닿는 주소를 적습니다. 예: http://10.0.0.10:7900",
      tokenLabel: "토큰",
      tokenDesc: "Jennifer Open API 토큰. 저장한 뒤에는 다시 보이지 않습니다. 주소를 바꾸면 토큰도 다시 적어야 합니다.",
      tokenSaved: "저장됨", tokenChange: "토큰 바꾸기", tokenPlaceholder: "토큰을 붙여 넣으세요",
      coresLabel: "노드 코어 수", coresUnit: "코어",
      coresDesc: "적으면 리포트의 CPU가 밀리코어(m)로 보입니다. 비우면 「노드 대비 %」로 보입니다.",
      coresRange: "범위 1–1,024",
      pollLabel: "갱신 주기", pollUnit: "초",
      pollDesc: "Jennifer에 값을 물어보는 간격입니다. 리포트 그래프의 점 간격이 됩니다.",
      pollRange: "범위 5–60 · 기본 5",
      check: "연결 확인", save: "저장", remove: "연결 지우기",
      removeConfirm: "Jennifer 연결을 지울까요? 이미 모은 run의 값은 남습니다.", removeYes: "지우기",
      checkOk: (n: number) => `연결됨 — 도메인 ${n}개를 찾았습니다.`,
      checkNeedsSave: "먼저 저장한 뒤 확인해 주세요.",
      sectionTitle: "Jennifer 지표 수집",
      modeLabel: "Jennifer 지표 수집",
      modeNone: "수집 안 함", modeAll: "전체 도메인", modeSelected: "도메인 선택",
      noneNote: "이 run에서는 Jennifer 지표를 모으지 않습니다.",
      allNote: (domains: number, pods: number) => `run이 시작할 때 Jennifer에 있는 모든 도메인(지금 ${domains}개 · pod ${pods}개)을 모읍니다.`,
      allNoteNoList: "run이 시작할 때 Jennifer에 있는 모든 도메인을 모읍니다.",
      pickedCount: (n: number) => `${n}개 고름`,
      missingBaselines: (m: number) => `기준선 없는 도메인 ${m}개`,
      reload: "목록 다시 불러오기", reloadShort: "다시 불러오기",
      pods: (n: number) => `pod ${n}개`,   // n = instances_total (allNote의 pod 수도 instances_total의 합)
      baselineNone: "기준선 없음", baselineEdit: "고치기", baselineAdd: "적기",
      memRequest: "메모리 requests (MB)", memLimit: "메모리 limits (MB)",
      cpuRequest: "CPU requests (m)", cpuLimit: "CPU limits (m)",
      baselineRange: "1–10,000,000 사이의 정수로 적어 주세요.",
      baselineNote: "requests·limits는 선택 칸입니다. 적으면 리포트 그래프에 기준선으로 그려집니다.",
      baselineSaveOnRun: "「실행」을 누를 때 저장됩니다.", baselineSaveOnSchedule: "「저장」을 누를 때 저장됩니다.",
      listFailed: (reason: string) => `도메인 목록을 불러오지 못했습니다 — ${reason}`,
      allWithoutList: "「전체 도메인」은 목록 없이도 고를 수 있습니다.",
      selectedNeedsOne: "도메인을 하나 이상 골라 주세요.",
      selectedTooMany: "도메인은 64개까지 고를 수 있습니다.",
      orphan: "이 설정에는 Jennifer 지표 수집이 들어 있지만, 연결이 등록되어 있지 않아 수집되지 않습니다.",
      orphanRemove: "수집 설정 빼기",
      baselineSaveFailed: (reason: string) => `기준선을 저장하지 못해 실행하지 않았습니다 — ${reason}`,
      baselineSaveFailedSchedule: (reason: string) => `기준선을 저장하지 못해 예약을 저장하지 않았습니다 — ${reason}`,
      hintAll: "전체 도메인", hintSelected: (n: number) => `도메인 ${n}개`,
      summaryMem: (req: string, lim: string) => `메모리 ${req} / ${lim} MB`,
      summaryCpu: (req: string, lim: string) => `CPU ${req} / ${lim} m`,
      summarySuffix: "(requests / limits)",
    },
    ```
  - fetch 함수는 `api/settings.ts`의 모양(raw `fetch` + 서버 `{error}` 문구 꺼내기)을 따른다. 실패하면 서버의 `error` 글자를 `Error.message`로 던진다(502 문구가 화면에 그대로 보인다).

- [ ] **Step 4: 확인·커밋** — `pnpm lint && pnpm test && pnpm build`. `feat(ui): Jennifer API 클라이언트·실행 설정 스키마·문구, 메뉴 이름 「설정」`

---

### Task 7: UI — 설정 화면의 「Jennifer 연동」 칸 (R8)

**Files:**
- Create: `ui/src/components/jennifer/JenniferConnectionSection.tsx`, `ui/src/components/jennifer/__tests__/JenniferConnectionSection.test.tsx`
- Modify: `ui/src/pages/SettingsPage.tsx`, `ui/src/pages/__tests__/SettingsPage.test.tsx`(있으면 — 없으면 새 테스트 파일에 페이지 수준 단언 둘)

**Interfaces:**
- Consumes: Task 6 훅·문구
- Produces: `export function JenniferConnectionSection(): JSX.Element` — 인자 없음(자기 훅으로 읽고 쓴다)

- [ ] **Step 1: 실패하는 RTL 테스트 쓰기**(fetch는 기존 테스트의 mock 방식 — `vi.spyOn(globalThis, "fetch")` 또는 그 파일들이 쓰는 헬퍼):

  ```
  collapsed_by_default_unregistered     // 제목 버튼 aria-expanded=false, 옆에 「등록하지 않음」, 입력칸 DOM 없음
  shows_registered_badge                // registered:true → 「등록됨」, 접힌 채
  expand_shows_four_fields              // 펼치면 주소·토큰·노드 코어 수·갱신 주기 라벨, 갱신 주기 기본값 5
  token_input_is_password_when_unregistered // input type="password"
  token_hidden_after_save               // registered → 「저장됨」 + 「토큰 바꾸기」, password input 없음; 「토큰 바꾸기」 누르면 input 생김
  save_sends_body_without_token_when_unchanged // registered, 코어만 고쳐 저장 → PUT 본문에 token 키 없음, node_cores 숫자
  save_sends_null_cores_when_blank      // 코어 칸 비움 → node_cores: null
  url_change_requires_token             // registered에서 주소를 고치면 토큰 입력칸이 자동으로 나타나고, 비운 채 저장 → PUT 안 나감 + 토큰 칸에 오류 글자
  range_errors_block_save               // 갱신 주기 4·61, 코어 0·1025 → role=alert 문구, PUT 안 나감
  check_calls_domains_and_shows_count   // 「연결 확인」 → GET /api/jennifer/domains → 「연결됨 — 도메인 12개를 찾았습니다.」
  check_failure_shows_server_reason     // 502 {error:"Jennifer가 401로 답했습니다"} → 그 글자가 보임
  check_disabled_when_dirty             // 저장 안 한 변경이 있으면 「연결 확인」 대신 「먼저 저장한 뒤 확인해 주세요.」
  remove_asks_then_deletes              // 「연결 지우기」 → 되묻는 글과 「지우기」 → DELETE → 「등록하지 않음」
  server_error_on_save_is_shown         // PUT 400 {error:"…"} → 그 글자 role=alert
  ```
  페이지 수준: 제목이 「설정」, 묶음 제목 「운영 상한」과 「외부 연동」이 이 순서로 있다.

- [ ] **Step 2: 실패 확인.** 그리고 기존 `ui/src/pages/__tests__/SettingsPage.test.tsx`가 새 요청(`GET /api/jennifer/connection`) 때문에 깨지지 않게 그 파일 맨 위에서 `useJenniferConnection`을 `{ data: { registered: false }, isSuccess: true }`로 mock한다(이 리포의 factory-spread 방식: `vi.mock("../../api/hooks", async (orig) => ({ ...(await orig()), useJenniferConnection: … }))`. 그 파일은 `mockResolvedValueOnce`를 순서대로 쓰므로 fetch가 하나 더 나가면 순서가 밀린다).

- [ ] **Step 3: 구현.** 목업 ① 안 A의 구조·클래스: 접힘 머리(▸/▾ + 제목 + 배지 + 덧글), 펼치면 기존 `MutableRow`(`SettingsPage.tsx`)와 같은 줄 모양(`flex flex-col gap-1 py-4 border-b border-slate-100`, 라벨 `text-sm font-medium text-slate-800`, 설명 `text-xs text-slate-500`, 범위 `text-xs text-slate-400`). 접힘 머리는 `<button aria-expanded>`(이름 = 제목만, 배지·덧글은 버튼 밖 형제). 「연결 지우기」의 되묻기는 화면 안 확인 줄(브라우저 `confirm()` 쓰지 않음 — 기존 삭제 확인 패턴을 `grep -rn "confirm" ui/src/pages`로 찾아 같은 것을 쓴다). `SettingsPage`: 화면 제목(`h2`) 아래에 `<section>` 둘 — 「운영 상한」(`h3`)과 「외부 연동」(`h3`). 지금의 묶음 제목(`h3`)과 하위 제목(`h4`)은 한 단계씩 내린다(`h4`·`h5`, 클래스는 그대로라 모양은 같다). 적용 안내 Callout과 `settings &&` 게이트 안의 내용은 「운영 상한」 section 안에 남고, **「외부 연동」 section은 그 게이트 밖**에 둔다(운영 상한 목록을 못 불러와도 Jennifer 칸은 보인다).

- [ ] **Step 4: 확인·커밋** — `pnpm lint && pnpm test && pnpm build`. `feat(ui): 설정 화면에 Jennifer 연동 칸`

---

### Task 8: UI — `JenniferCollectFields`와 실행 창 (R9–R14)

**Files:**
- Create: `ui/src/components/jennifer/JenniferCollectFields.tsx`, `ui/src/components/jennifer/__tests__/JenniferCollectFields.test.tsx`
- Modify: `ui/src/components/run/profileForm.ts`(+ 그 테스트), `ui/src/components/run/RunDialog.tsx`(+ `__tests__/RunDialog.jennifer.test.tsx` 새 파일), `ui/src/pages/ScenarioRunsPage.tsx`(+ 그 테스트의 mock)

**Interfaces:**
- Consumes: Task 6의 `selection.ts`·훅·문구
- Produces:
  ```ts
  // JenniferCollectFields.tsx — 제어 컴포넌트. Section 머리는 부모가 그린다(이 컴포넌트는 칸 안쪽만).
  export type JenniferFieldsValue =
    | { kind: "selection"; selection: JenniferSelection; baselineEdits: Baselines }  // baselineEdits = 이번에 고친 도메인만
    | { kind: "orphan"; config: JenniferRunConfig };                                 // 연결 없음 + 값 있음 — 빼기 전까지 config 그대로 나간다
  export function JenniferCollectFields(props: {
    connection: Extract<JenniferConnection, { registered: true }> | null;  // null = 연결 없음
    value: JenniferFieldsValue;
    onChange: (v: JenniferFieldsValue) => void;
    saveNoteKey: "run" | "schedule";      // 「실행」/「저장」 문구 고르기
  }): JSX.Element | null;                 // 연결 없음 + selection none → null (DOM 없음)
  export function jenniferErrors(v: JenniferFieldsValue): string[];   // 제출을 막는 오류(selected 0개·64개 초과·기준선 범위 밖)
  export function initialJenniferValue(cfg: JenniferRunConfig | undefined,
    connection: {id:number} | null): JenniferFieldsValue;              // selectionFromConfig 포장
  export function jenniferConfigOf(v: JenniferFieldsValue, connectionId: number | undefined): JenniferRunConfig | undefined;
  // RunDialog props에 추가: jenniferConnection?: JenniferConnection   (기본 { registered: false })
  //   → 연결은 **페이지가 읽어 prop으로 준다.** RunDialog·ScheduleForm 안에서는 useJenniferConnection을 부르지 않는다.
  // profileForm.ts — ProfileFormInput에 `jennifer?: JenniferRunConfig` 추가, buildProfile이 `...(i.jennifer ? { jennifer: i.jennifer } : {})`
  ```

- [ ] **Step 1: 실패하는 테스트 쓰기**

  `JenniferCollectFields.test.tsx`(목록 12개 픽스처 — 긴 이름 하나 포함, 지어낸 이름):
  ```
  renders_nothing_without_connection_and_value     // connection null + none → container 비어 있음
  orphan_notice_and_remove                          // connection null + config → ko.jennifer.orphan 글 + 「수집 설정 빼기」 → onChange({kind:"selection", selection none})
  three_modes_radiogroup                            // role=radiogroup 이름 「Jennifer 지표 수집」, 라디오 셋, 처음 「수집 안 함」
  none_hides_list                                   // none → 목록 DOM 없음, noneNote 보임; domains 요청 안 나감(useJenniferDomains(enabled=false))
  selected_lists_domains_with_pod_counts            // 12줄, 각 줄 체크박스 이름 = 도메인 이름, 「pod 24개」
  picking_updates_count_line                        // 3개 체크, 그중 1개만 기준선 없음 → 「3개 고름 · 기준선 없는 도메인 1개」; 모두 있으면 뒤쪽 없음
  unchecked_rows_hide_baseline                      // 고르지 않은 줄에 「기준선 없음」·요약 글 없음
  checked_row_shows_summary_or_none                 // 연결 baselines에 값 있는 도메인 → baselineSummary 글, 없는 도메인 → 「기준선 없음」 + 「적기」
  edit_opens_four_inputs_and_reports_edit           // 「고치기」 → 입력 넷(aria-label = 문구 + 도메인 이름) → 2048 입력 → onChange의 baselineEdits에 그 도메인만
  clearing_all_four_reports_empty_entry             // 네 칸 다 비움 → baselineEdits[domain] = {} (지우기 뜻)
  baseline_out_of_range_is_error                    // 0 · 10000001 · 1.5 → role=alert baselineRange, jenniferErrors 비어 있지 않음
  all_mode_checks_everything_disabled               // all → 모든 체크박스 checked + disabled, 요약·「고치기」는 모든 줄에 보임, allNote(12, 91)
  list_failure_shows_reason_and_reload              // domains 502 → listFailed(사유) + 「다시 불러오기」(누르면 다시 요청) + allWithoutList
  selected_zero_is_error                            // selected + 0개 → jenniferErrors에 selectedNeedsOne
  selected_65_is_error
  long_name_has_title                               // 긴 이름 줄: title 속성 = 전체 이름, 클래스 truncate
  ```
  `profileForm` 테스트: `buildProfile({…, jennifer: cfg})` 출력에 `jennifer` 그대로 / `jennifer` 없으면 키 없음.

  `RunDialog.jennifer.test.tsx`:
  ```
  no_section_when_unregistered                      // 연결 registered:false + 빈 창 → 「Jennifer 지표 수집」 글 DOM에 없음(간단·상세 둘 다)
  section_in_detailed_when_registered               // 상세 보기에서 접힌 Section(번호 6, 「선택」 배지) 있음, 간단 보기에는 없음; 「이 설정 저장」 Section의 번호는 7
  numbering_unchanged_when_unregistered             // 연결 없음 → 「이 설정 저장」은 번호 6 그대로
  hidden_selection_counts_in_simple_mode            // 값이 있는 채 「간단」으로 바꾸면 숨은 상세 설정 수(detailedAppliedCount)에 1이 더해진다
  collapsed_hint_shows_selection                    // 값 있는 채 접으면 덧글 「도메인 3개」/「전체 도메인」
  submit_sends_profile_jennifer                     // selected 2개 고르고 실행 → POST /api/runs 본문 profile.jennifer == {targets:[{connection_id,mode:"selected",domain_ids:[…]}]}
  submit_none_omits_key                             // 수집 안 함 → 본문 profile에 jennifer 키 없음
  baselines_saved_before_run_create                 // 기준선 고침 → 실행: PUT /api/jennifer/baselines(고친 도메인만)가 POST /api/runs보다 먼저, 고친 것 없으면 PUT 안 나감
  baseline_save_failure_blocks_run                  // PUT 500 → POST /api/runs 안 나감, baselineSaveFailed 글
  cancel_does_not_save_baselines                    // 고치고 취소 → PUT 0건
  prefill_from_retry_opens_detailed_and_expanded    // initial.profile.jennifer 있음 → 상세 보기 + Section 펼쳐짐 + 선택 반영
  preset_roundtrip_keeps_jennifer                   // 프리셋 저장 본문 profile.jennifer 있음 → loadPreset 뒤 선택 같음
  remembered_selection_prefills_blank_dialog        // localStorage에 selected [1,2](같은 connection_id) → 빈 창이 상세 + 펼침 + 그 선택
  remembered_none_does_not_open_detailed            // "none" 기억 → 간단 보기 그대로
  remembered_other_connection_is_ignored            // connection_id 다름 → 수집 안 함, 간단 보기
  retry_wins_over_remembered
  submit_writes_remembered                          // 실행 성공 뒤 localStorage 값 = 보낸 config 또는 "none"
  pool_conflict_resubmit_saves_baselines_once       // 첫 POST 409(achievable_vus) → 줄여서 다시 제출: PUT baselines는 통틀어 1번, 기억은 두 번째 POST 성공 뒤에만
  load_preset_opens_section_and_drops_edits         // 기준선 고친 뒤 프리셋 불러오기 → Section 펼쳐짐, 그 뒤 실행해도 PUT baselines 0건
  orphan_profile_shows_notice_and_still_submits     // 연결 없음 + initial jennifer → 안내 보임(상세), 그대로 실행 → 본문에 jennifer 그대로; 「수집 설정 빼기」 뒤 실행 → 키 없음
  errors_block_submit                               // selected 0개 → 실행 버튼 눌러도 POST 없음 + 오류 글
  ```

- [ ] **Step 2: 실패 확인.**

- [ ] **Step 3: 구현.** 목업 ② 안 C의 구조·클래스:
  - 모드 고르기 = `Segmented`(radiogroup). 그 아래 안내 한 줄, 목록.
  - 목록 = `border border-slate-200 rounded-md max-h-[300px] overflow-auto`, 줄 = `border-b border-slate-100 px-2.5 py-1.5`. 줄 첫 행: 체크박스 + 이름(`truncate`, `title`) + 「pod N개」(`text-xs text-slate-500 tabular-nums whitespace-nowrap`). 둘째 행(고른 줄만, 들여쓰기 24px): 요약 글 또는 흐린 「기준선 없음」(`text-slate-400`) + 링크 버튼 「고치기」/「적기」(`aria-expanded`). 셋째 행(펼쳤을 때): 입력 넷 격자(`grid` `repeat(auto-fit,minmax(150px,1fr))`).
  - 요약 글은 **연결의 기준선에 이번 편집을 덮은 값**으로 만든다.
  - **연결은 prop으로 온다.** `ScenarioRunsPage`가 `useJenniferConnection()`을 부르고, 그 쿼리가 끝나기 전에는 실행 창을 띄우지 않는다(`open && !jenniferQ.isLoading`; 쿼리가 실패하면 `{ registered: false }`로 본다). 그래서 실행 창은 마운트할 때 연결을 알고, `useState` 초기값에서 한 번에 정한다 — **다시 채우는 effect를 만들지 않는다.** 기존 `ScenarioRunsPage` 테스트는 `useJenniferConnection`을 `{ data: { registered: false }, isLoading: false }`로 mock한다(factory-spread). 기존 RunDialog 테스트는 prop 기본값 덕에 그대로 통과해야 한다.
  - 초기값 순서: `initial.profile.jennifer`(프리셋·「다시 실행」)가 있으면 그것 → 없고 빈 창이면 `readRememberedSelection()`(연결이 있고 `connection_id`가 같을 때만) → 그 밖에는 「수집 안 함」.
  - `RunDialog`: 「판정·고급」(5) 뒤에 `mode === "detailed" && (connection.registered || value.kind === "orphan")`일 때 `<Section index={6} divider collapsible … badge={선택}>`. 그 칸이 그려질 때 「이 설정 저장」 Section은 `index={7}`, 아니면 지금처럼 6. `opensDetailed`에 `profile.jennifer != null`을 더하고, 기억에서 채운 값이 「수집 안 함」이 아니면 같은 판정으로 `mode` 초기값 = detailed, Section open. `detailedAppliedCount`에 「Jennifer 값이 있음」을 1로 더한다. Section 덧글 = `selectionHint`.
  - 제출 순서: 오류 검사 → `baselineEdits`가 비어 있지 않으면 `putJenniferBaselines` → 성공하면 `baselineEdits`를 비우고 연결 쿼리를 무효화 → `createRun` → 성공하면 `writeRememberedSelection`. 풀 용량 부족(409) 뒤의 다시 제출(줄여서·강제)은 같은 길을 타되 `baselineEdits`가 이미 비어 있어 기준선을 두 번 저장하지 않고, 기억은 run이 실제로 만들어진 때 쓴다.
  - `loadPreset`의 다시 채우기에 `jennifer`를 넣는다(R13): 값을 `initialJenniferValue`로 바꾸고, 값이 있으면 Section을 펼치고, `baselineEdits`는 비운다.

- [ ] **Step 4: 확인·커밋** — `pnpm lint && pnpm test && pnpm build`. `feat(ui): 실행 창에 Jennifer 지표 수집 칸`

> **orchestrator 메모(구현자 몫 아님):** 화면이 처음 그려지는 것은 Task 7·8이다. 작업 규칙(§4)의 「첫 렌더 직후 목업 대조」는 가짜 Jennifer가 있어야 하므로, **Task 9를 디스패치하기 전에 Task 10 Step 1(`scripts/fake-jennifer.py`)을 먼저 끝내고** 워크트리 바이너리로 설정 화면·실행 창을 띄워 목업과 나란히 스크린샷으로 본다. 다른 점은 Task 9 전에 고친다.


---

### Task 9: UI — 예약 폼 (R9–R13)

**Files:**
- Modify: `ui/src/components/run/ScheduleForm.tsx`, `ui/src/components/run/__tests__/ScheduleForm.jennifer.test.tsx`(새), `ui/src/pages/SchedulesPage.tsx`(+ 그 테스트)

**Interfaces:**
- Consumes: Task 8의 `JenniferCollectFields`·`initialJenniferValue`·`jenniferConfigOf`·`jenniferErrors`
- Produces: `ScheduleForm` props에 `jenniferConnection?: JenniferConnection`(기본 `{ registered: false }`). `onSubmit`은 동기 그대로 두고 둘째 인자를 더한다: `onSubmit(input, extras: { jenniferBaselines: Baselines })`(고친 것이 없으면 `{}`). **기준선 저장과 실패 표시는 `SchedulesPage`가 한다**(그 페이지가 예약 저장 mutation을 쥐고 있다): `extras.jenniferBaselines`가 비어 있지 않으면 `putJenniferBaselines` → 성공하면 예약 저장, 실패하면 예약을 저장하지 않고 페이지의 기존 오류 자리에 `ko.jennifer.baselineSaveFailedSchedule(사유)`. 기준선을 저장하는 동안에도 폼의 저장 버튼이 눌리지 않게, 페이지가 폼에 주는 「저장 중」 값에 「기준선 저장 중」을 더한다(두 번 눌러 PUT이 둘 나가지 않게 — 테스트 `double_click_sends_one_baseline_put`).

- [ ] **Step 1: 실패하는 테스트 쓰기**

  ```
  no_section_when_unregistered_and_no_value
  section_collapsed_by_default_with_hint          // 기존 「SLO 기준 (선택)」과 같은 접힘 모양, 제목 ko.jennifer.sectionTitle, 값 있으면 덧글
  seeded_value_opens_section                      // init.jennifer 있음 → 펼쳐짐
  save_sends_profile_jennifer                     // 저장 본문 profile.jennifer
  edit_existing_schedule_keeps_jennifer_untouched // 다른 칸만 고쳐 저장 → profile.jennifer 그대로
  submit_passes_baseline_edits                    // (ScheduleForm) onSubmit 둘째 인자 jenniferBaselines == 고친 도메인만; 고친 것 없으면 {}
  page_saves_baselines_before_schedule            // (SchedulesPage) PUT baselines → 그 뒤 예약 저장 요청; PUT 실패면 예약 저장 요청 0건 + baselineSaveFailedSchedule 글
  double_click_sends_one_baseline_put             // (SchedulesPage) 기준선 저장이 끝나기 전에 저장을 두 번 눌러도 PUT baselines 1건
  note_says_save_not_run                          // baselineSaveOnSchedule 문구
  does_not_read_or_write_remembered_selection     // localStorage 키 안 건드림(R14)
  orphan_notice_and_remove
  ```

- [ ] **Step 2: 실패 확인 → Step 3: 구현**(`saveNoteKey="schedule"`). `SchedulesPage`가 `useJenniferConnection()`을 부르고 그 쿼리가 끝난 뒤 폼을 띄운다(Task 8의 실행 창과 같은 규칙). 기존 `SchedulesPage` 테스트는 그 훅을 `{ registered: false }`로 mock한다. 기존 `ScheduleForm` 테스트는 prop 기본값으로 그대로 통과해야 한다. 예약 폼의 기존 접힘 칸과 같은 모양을 쓰되 새 글자는 `ko.jennifer`에서(이 파일의 기존 인라인 한국어는 건드리지 않는다).

- [ ] **Step 4: 확인·커밋** — `pnpm lint && pnpm test && pnpm build`. `feat(ui): 예약 폼에 Jennifer 지표 수집 칸`

---

### Task 10: 가짜 Jennifer·ADR·라이브 검증

**Files:**
- Create: `scripts/fake-jennifer.py`, `docs/adr/0066-jennifer-metrics-collection.md`
- Modify: `CLAUDE.md`(「알아둘 결정들」에 한 줄), `crates/controller/CLAUDE.md`(함정 한 줄 — 구현 중 실제로 겪은 것만)

- [ ] **Step 1: `scripts/fake-jennifer.py`** — 표준 라이브러리만(`http.server`), 인자: `--port`, `--token`(헤더가 다르면 401), `--delay-ms`(기본 1500), `--domains`(기본 12), `--fail-every N`(N번째 요청마다 500), `--pod-swap-after S`(S초 뒤 첫 도메인의 pod 하나를 새 이름으로 바꿈), `--redirect`(모든 요청에 302). `GET /api/domain`과 `GET /api/realtime/instance?domain_id=`를 spec §3 표의 모양으로 답한다(도메인 이름 `테스트서비스A`…, pod 이름 `app-<해시>-<5자>`, 값은 요청마다 조금씩 변함). 다른 경로는 404. 받은 요청을 한 줄씩 표준 출력에 찍는다(토큰 값은 찍지 않고 `auth=ok|bad`만).

- [ ] **Step 2: ADR-0066** — MADR. 결정: 컨트롤러가 run 도는 동안 외부 APM(Jennifer)을 불러 원문을 run과 함께 저장 / 연결 등록 여부로 「필요한 사람만」 / 토큰 평문 저장을 받아들인 위험 / 여러 대는 저장 모양만 준비. 기각한 것: 브라우저·워커·플러그인. 루트 `CLAUDE.md` 인덱스에 한 줄: `- **0066** Jennifer 지표 수집: 컨트롤러가 run 중 외부 APM을 불러 원문 저장 + 연결 등록으로 노출 (플러그인·브라우저 수집 기각)`.

- [ ] **Step 3: 라이브 검증(orchestrator, `/live-verify` 스킬 골격 + 가짜 Jennifer).** 워크트리 자체 바이너리, 격리 DB, 포트는 `lsof`로 확인. US2 행과 조각 A 몫:

  | 무엇 | 절차 | 통과 신호 |
  |---|---|---|
  | US2 — 등록 전 | 연결 없이 실행 창(간단·상세)·예약 폼 열기 | 「Jennifer」 글자가 두 화면 DOM에 없다 |
  | US2 — 등록 | 설정 → Jennifer 연동 → 주소·토큰 저장 → 「연결 확인」 | 「연결됨 — 도메인 12개를 찾았습니다.」, `GET /api/jennifer/connection` 응답에 토큰 없음 |
  | US2 — 고르기 | 실행 창 상세 → 도메인 3개 + 기준선 하나 적고 실행 | `GET /api/runs/{id}`의 `profile.jennifer`, `GET /api/jennifer/connection`의 `baselines`에 그 값 |
  | 수집 | 20초 run | `sqlite3`로 `run_jennifer_samples` 도메인당 3–5행(주기 5초), `ok=1`, `run_jennifer.ended_ms` 있음, `snapshot_json`에 토큰·주소 없음 |
  | 프리셋·다시 실행 | 프리셋 저장→불러오기, 「다시 실행」 | 선택이 같고 상세 + 펼침 |
  | 빈 창 기억 | 실행 뒤 새 실행 창 | 마지막 선택이 채워짐 |
  | 예약 발사 | once 예약(1분 뒤) | 그 run에 표본 행이 있다(실제 바이너리의 스케줄러 경로) |
  | 실패 | 가짜 서버 `--fail-every 3`, 그리고 run 도중 가짜 서버 종료 | run은 `completed`, 실패 행 `ok=0`·`error_kind`, 판정·메트릭 그대로 |
  | 연결 없음 | 연결을 지우고 그 프리셋으로 실행 | 실행 창에 안내, run 정상, `run_jennifer.note` = `NOTE_NO_CONNECTION` |
  | 리다이렉트 | `--redirect` | 표본 `error_kind=http_status`, `http_status=302` |
  | 토큰 누출 | 컨트롤러 로그 전체와 DB 덤프(연결 표 제외)에서 토큰 글자 grep | 0건 |
  | 목업 대조 | 설정 화면·실행 창(안 C)을 목업과 나란히 스크린샷 | 간격·글자 굵기·배지·요약 글 모양이 같다 — 다르면 고친다 |
  | 극단값 | 도메인 12개 전부 선택 · 이름 63자 · 기준선 10,000,000 · 실행 창 폭 390px | 겹침 없음(`getBoundingClientRect` 교차 0), 잘린 글자는 `title`로 보임, 가로 스크롤은 목록 안에서만 |
  | 메뉴 이름 | 내비게이션·화면 제목 | 「설정」, 그 안에 「운영 상한」·「외부 연동」 |

- [ ] **Step 4: 커밋** — `docs: ADR-0066 Jennifer 지표 수집 + 가짜 Jennifer 스크립트`. 마무리 기록(build-log·roadmap §B·상태줄)은 `/finish-slice`가 한다 — 조각 A는 조각 B1·B2와 **사이 릴리즈 금지**임을 roadmap에 적는다.

---

## 이 plan이 덮는 요구사항

| R | Task | R | Task |
|---|---|---|---|
| R1–R5 | 4 | R15 | 1 |
| R6·R7 | 3 (R5는 4) | R16–R28 | 5 |
| R8 | 6(이름)·7 | §5.1–5.3 표 | 2 |
| R9–R14 | 8 | 삭제 연쇄 | 2 |
| R9–R13 예약 폼 | 9 | 보안 리뷰·라이브 | 10 + `/finish-slice` |

R18의 「토큰은 DB에 평문」은 Task 2의 표 정의가, 「새지 않는다」는 Task 2·3·4·5의 누출 테스트와 Task 10의 grep이 덮는다. R22의 「목록에 없는 id도 그대로 부른다」는 Task 5 `domains_json_written_when_list_arrives`가 목록에 없는 id 하나를 포함해 단언한다.

## §B에 옮길 판단(구현 뒤 roadmap에)

- 502 문구 넷·`ApiError::BadGateway` 추가는 plan이 정했다.
- 설정 화면에서 저장 안 한 변경이 있으면 「연결 확인」을 막는다(저장된 연결로만 확인) — spec에 없는 plan 판단.
- 실행 창·예약 폼은 연결 쿼리가 끝난 뒤에 뜬다(다시 채우는 effect를 피하려는 것). 쿼리가 실패하면 연결 없음으로 본다.
- 연결이 등록되어 있으면 실행 창 「이 설정 저장」의 번호가 6에서 7로 밀린다.
- 모양·타입이 틀린 요청 본문은 422(axum 그대로), 값 규칙 위반은 400.
- `pending` 동안은 도메인 목록도 부르지 않는다. 목록 요청은 수집 차례를 막지 않게 따로 돈다.
- 수집 중 run 행이 지워지면(시나리오 삭제) 마지막 차례 없이 멈춘다.
- 데스크톱 모드 전환·TUI처럼 컨트롤러가 같은 프로세스 안에서 다시 뜰 때: 종료 절차가 run을 `aborted`로 만들므로 수집 작업은 마지막 차례를 돌고 `ended_ms`를 쓴다(spec R28의 「`ended_ms` NULL」은 프로세스가 죽은 경우다).
