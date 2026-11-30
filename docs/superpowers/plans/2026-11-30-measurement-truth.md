# measurement-truth 구현 계획

REVIEW-GATE: APPROVED

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 정답 서버가 직접 기록한 값과 Handicap 리포트 API의 값을 항목별로 맞대는 검증 실행 파일 `handicap-verify`와 결과 보고서, 그리고 커밋·CI에서 도는 짧은 판 테스트를 만든다.

**Architecture:** 새 크레이트 `crates/verify`(lib `handicap_verify` + 실행 파일 `handicap-verify`). `TcpStream` 위에 직접 구현한 HTTP/1.1 정답 서버가 요청마다 원본 기록을 남기고, 구동 모듈이 REST로 실제 컨트롤러에 시나리오·run을 만들어 리포트를 받아, 비교 모듈이 항목별로 판정한다. 짧은 판은 컨트롤러 통합 테스트가 같은 lib을 dev-dependency로 써서 돈다.

**Tech Stack:** Rust(edition 2024), tokio, reqwest(REST 구동), serde/serde_json, clap, anyhow, chrono. hyper·hdrhistogram·`handicap-*` 크레이트 금지.

**Spec:** `docs/superpowers/specs/2026-11-30-measurement-truth-design.md` (US 블록·R 번호의 원천). 시각 기준: `docs/superpowers/mockups/2026-11-30-measurement-truth-report.html`의 「합친 안」(`#c`) — 그 CSS·마크업이 기준이다. 「측정 정의」·「결과 해석의 범위와 한계」 절의 모양은 같은 파일 안 A의 것.

## Global Constraints

- `handicap-verify`의 `[dependencies]`·`[dev-dependencies]`·`[build-dependencies]`에 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`을 넣지 않는다(R1·R2).
- 엔진·워커·proto·DB·`ui/` 파일을 고치지 않는다. `crates/controller`는 `Cargo.toml`의 dev-dependency 한 줄과 `tests/measurement_truth_test.rs`만 건드린다.
- 건수 항목의 허용 폭은 0이다. 구현·실측에서 건수가 어긋나거나 응답 시간이 허용 폭을 넘으면 **허용 폭을 올리거나 시험 조건을 바꿔 덮지 말고 멈춰서** 재현 명령·`--dump-requests` 결과와 함께 보고한다(R10·R20).
- 정답 서버는 `127.0.0.1`에만 붙는다(R3).
- 보고서·`raw.json`에 호스트 이름·사용자 이름·IP·파일 경로를 넣지 않는다(R24).
- 보고서 글은 보고서 문체(질문형·말투 금지), 판정 낱말은 「일치」·「불일치」·「실행 실패」(R25). 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로(§10-1).
- `crates/*/src` 편집은 테스트 파일(`crates/*/tests/*.rs`)이 먼저 바뀌어 있어야 한다(tdd-guard). 각 task의 첫 스텝이 테스트 파일인 이유다.
- 커밋은 task마다 하나, 단일 FOREGROUND 호출로(`git commit -F <파일>`; 파이프·`--no-verify` 금지). cargo 게이트가 수 분 걸린다. 의존을 더한 task(1·4)는 `Cargo.lock`도 함께 stage한다. 태스크 러너 파일 이름은 `Justfile`이다(`justfile`로 `git add`하면 macOS에서 조용히 0건).
- 테스트의 ULID는 `I`·`L`·`O`·`U`가 없는 26자(`crates/engine/CLAUDE.md`).

## Review Focus

1. 붙은 대상이 0.17.0 미만이거나 주소가 틀렸다 → 시험을 하나도 돌리지 않고 이유를 찍고 종료 코드 2 (Task 4 `version_floor_*`·`attach_unreachable_exits_2`).
2. run이 끝나지 않는다(워커가 멈춤) → 그 시험만 「실행 실패: run이 끝나지 않음」, 다음 시험으로 (Task 4 `poll_timeout_is_exec_failure`).
3. 부하기가 정답 서버에 닿지 못했다 → 「불일치」가 아니라 「실행 실패: 부하기가 정답 서버에 닿지 않음」 (Task 3 `zero_requests_is_exec_failure`).
4. 큰 수·작은 수의 글자: 1,234,567건, 86µs, 20.118ms, 59,950.000ms가 보고서에서 단위와 함께 그대로 읽힌다 (Task 5 `format_*`).
5. 유휴 연결을 상대가 닫는 것은 기록을 남기지 않는다 — 남기면 모든 시험이 실행 실패가 된다 (Task 2 `idle_close_leaves_no_record`).

---

## 파일 구조

```
crates/verify/
  Cargo.toml
  src/lib.rs          모듈 선언과 재공개
  src/record.rs       Record·Ending·CaseLog
  src/stats.rs        정답 통계(정렬 + 가장 가까운 순위)
  src/server.rs       정답 서버(HTTP/1.1 직접 구현)
  src/cases.rs        시험 정의(전체 판·짧은 판), 시나리오 YAML·run 설정
  src/tolerance.rs    허용 폭 표(운영체제별)
  src/compare.rs      항목별 판정
  src/driver.rs       띄우기·붙기, REST 구동, 시험 묶음 실행
  src/report.rs       report.html·raw.json·요청별 CSV
  src/main.rs         CLI
  tests/stats_test.rs · server_test.rs · compare_test.rs · driver_test.rs · report_test.rs · deps_test.rs
crates/controller/tests/measurement_truth_test.rs   짧은 판(R15)
docs/dev/measurement-verification.md                쓰는 법·허용 폭 근거·릴리즈 절차
```

---

### Task 1: 크레이트 뼈대, 기록 타입, 정답 통계

**Files:**
- Create: `crates/verify/Cargo.toml`, `crates/verify/src/lib.rs`, `src/record.rs`, `src/stats.rs`
- Test: `crates/verify/tests/stats_test.rs`, `crates/verify/tests/deps_test.rs`

**Interfaces — Produces:**

```rust
// record.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending { Responded, ClosedBeforeResponse, ClosedDuringBody, OutOfProtocol }
#[derive(Clone, Debug)]
pub struct Record {
    pub seq: u64,
    pub first_on_conn: bool,
    pub t_read: std::time::Instant,
    pub t_head: Option<std::time::Instant>,   // 응답 헤더를 쓰기 직전
    pub t_last: Option<std::time::Instant>,   // 본문 마지막 조각을 쓰기 직전
    pub status: u16,                          // 응답을 쓰지 않았으면 0
    pub body_bytes: u64,
    pub ending: Ending,
}
impl Record {
    pub fn head_us(&self) -> Option<u64>;     // t_head − t_read
    pub fn body_us(&self) -> Option<u64>;     // t_last − t_head
}
pub struct CaseLog { pub records: Vec<Record>, pub overflowed: bool }

// stats.rs
#[derive(Clone, Debug, PartialEq)]
pub struct TruthStats { pub n: u64, pub min_us: u64, pub mean_us: u64,
    pub p50_us: u64, pub p90_us: u64, pub p95_us: u64, pub p99_us: u64, pub max_us: u64 }
/// 정렬된 표본에서 ceil(q_milli/1000 × n)번째(1부터) 값. n ≥ 1.
pub fn nearest_rank(sorted: &[u64], q_milli: u32) -> u64;
/// 표본을 정렬해 통계를 낸다. 비어 있으면 None. 평균 = (합 + n/2) / n (반올림).
pub fn truth_stats(samples_us: Vec<u64>) -> Option<TruthStats>;
```

`Cargo.toml`: package `handicap-verify`, `version.workspace`·`edition.workspace`·`rust-version.workspace`, `publish = false`, `[lib] name = "handicap_verify"`, `[[bin]] name = "handicap-verify" path = "src/main.rs"`. 의존은 워크스페이스 것(`tokio`, `reqwest`, `serde`, `serde_json`, `clap`, `anyhow`, `chrono`)만. 이 task에서는 `src/main.rs`를 `fn main() {}` 한 줄로 둔다(Task 5가 채운다).

- [ ] **Step 1: 실패하는 테스트 작성** — 테스트 파일을 먼저 쓰고(tdd-guard가 `src/` 편집을 여는 조건), 이어서 `Cargo.toml`과 빈 `src/lib.rs`·`src/main.rs`(`fn main() {}`)를 만들어 패키지가 잡히게 한다. `tests/stats_test.rs`:

```rust
use handicap_verify::stats::{nearest_rank, truth_stats};
#[test] fn rank_single() { assert_eq!(nearest_rank(&[7], 500), 7); assert_eq!(nearest_rank(&[7], 990), 7); }
#[test] fn rank_ten() {
    let s: Vec<u64> = (1..=10).collect();
    assert_eq!(nearest_rank(&s, 500), 5);   // ceil(5.0) = 5번째
    assert_eq!(nearest_rank(&s, 900), 9);
    assert_eq!(nearest_rank(&s, 950), 10);  // ceil(9.5) = 10번째
    assert_eq!(nearest_rank(&s, 990), 10);
}
#[test] fn rank_odd() { assert_eq!(nearest_rank(&[1, 2, 3], 500), 2); }   // ceil(1.5) = 2번째
#[test] fn stats_unsorted_and_ties() {
    let t = truth_stats(vec![30, 10, 10, 20]).unwrap();
    assert_eq!((t.n, t.min_us, t.max_us, t.mean_us, t.p50_us), (4, 10, 30, 18, 10)); // 70/4 = 17.5 → 18
}
#[test] fn stats_empty() { assert!(truth_stats(vec![]).is_none()); }
```

`tests/deps_test.rs`: `include_str!("../Cargo.toml")`을 `[dependencies]`·`[dev-dependencies]`·`[build-dependencies]` 절로 나눠, 어느 절에도 줄 머리가 `handicap-`·`hyper`·`hdrhistogram`인 키가 없음을 단언(`deps_have_no_handicap_or_hyper`).

- [ ] **Step 2:** `cargo test -p handicap-verify` → 컴파일 실패(모듈 없음) 확인.
- [ ] **Step 3:** `record.rs`·`stats.rs`·`lib.rs` 구현.
- [ ] **Step 4:** `cargo test -p handicap-verify` 통과, `cargo tree -p handicap-verify --prefix none`의 출력에서 `handicap-verify` 말고 `handicap-`으로 시작하는 줄이 없는지 눈으로 확인하고 결과를 보고에 적는다.
- [ ] **Step 5: 되돌려 확인** — `nearest_rank`의 올림을 내림으로 바꿔 `rank_ten`·`rank_odd`가 실패하는지 보고 원복.
- [ ] **Step 6: Commit** — `feat(verify): 크레이트 뼈대와 정답 통계`.

---

### Task 2: 정답 서버

**Files:**
- Create: `crates/verify/src/server.rs` (+ `lib.rs`에 모듈)
- Test: `crates/verify/tests/server_test.rs`

**Interfaces — Consumes:** `Record`·`Ending`·`CaseLog`(Task 1). **Produces:**

```rust
#[derive(Clone, Debug)]
pub struct Behavior {
    pub head_delay: std::time::Duration,  // 요청을 읽은 뒤 헤더를 쓰기까지 붙잡는 시간
    pub status: u16,
    pub body_bytes: u64,                  // 0이면 본문 없음(Content-Length: 0)
    pub body_spread: std::time::Duration, // 0이면 헤더와 함께 한 번에. 아니면 16조각으로 고르게
    pub close: bool,                      // true면 `Connection: close` 후 닫음
}
pub type BehaviorFn = std::sync::Arc<dyn Fn(u64) -> Behavior + Send + Sync>;  // 인자 = 그 시험의 순번(0부터)
pub const RECORD_CAP: usize = 2_000_000;
pub struct TruthServer { /* … */ }
impl TruthServer {
    pub async fn start() -> std::io::Result<TruthServer>;        // 127.0.0.1:0, 상한 RECORD_CAP
    pub async fn start_with_cap(cap: usize) -> std::io::Result<TruthServer>;   // 시험별 기록 상한을 바꾼다(테스트용)
    pub fn addr(&self) -> std::net::SocketAddr;
    pub fn register(&self, case_id: &str, f: BehaviorFn);        // 경로 `/t/<case_id>`
    pub fn take(&self, case_id: &str) -> CaseLog;                // 기록을 꺼내고 비운다(순번 순서)
}
```

동작(spec R3–R5b):
- 요청 = 머리(`\r\n\r\n`까지) + `Content-Length`만큼의 본문. 순번은 요청을 끝까지 읽은 순서로 시험마다 `AtomicU64`.
- 붙잡는 동안 `tokio::select!`로 `sleep(head_delay)`와 그 연결의 읽기를 함께 기다린다. 읽기가 EOF·오류면 `ClosedBeforeResponse`(status 0)로 기록하고 닫는다. 읽기가 바이트를 내면 그 요청을 `OutOfProtocol`로 기록하고 닫는다.
- `t_head`는 헤더 `write_all` 직전, `t_last`는 마지막 본문 조각 `write_all` 직전에 잰다. 본문이 한 번에 나가면 `t_last = t_head`. 쓰기가 실패하면 헤더 전이면 `ClosedBeforeResponse`, 본문 도중이면 `ClosedDuringBody`.
- 요청 머리의 첫 바이트 전 EOF·오류는 기록 없이 연결을 끝낸다. `Transfer-Encoding: chunked`·깨진 머리·등록 안 된 경로는 `OutOfProtocol`(등록 안 된 경로는 기록할 시험이 없으므로 404를 쓰고 닫기만 한다).
- 기록이 `RECORD_CAP`에 닿으면 더 넣지 않고 `overflowed = true`.
- 응답은 `HTTP/1.1 <status> X\r\nContent-Length: <n>\r\n[Connection: close\r\n]\r\n` + 본문(`b'x'` 반복). 유휴·머리 읽기 타임아웃 없음.

- [ ] **Step 1: 실패하는 테스트 작성** — `tests/server_test.rs`, 테스트 안의 클라이언트는 `tokio::net::TcpStream`으로 직접 쓴다(헬퍼 `async fn get(stream, path) -> (u16, Vec<u8>)`):
  - `seq_drives_behavior`: `|seq| status = if seq % 2 == 0 { 200 } else { 500 }`로 등록, 한 연결로 4번 요청 → 상태 `[200, 500, 200, 500]`, `take`의 기록 4건이 `seq` 0..3, 모두 `Responded`.
  - `first_on_conn_flag`: 한 연결 3요청 + 다른 연결 1요청 → `first_on_conn`이 true인 기록 2건.
  - `head_delay_is_measured_not_nominal`: `head_delay` 30ms → `head_us() >= 30_000`.
  - `closed_before_response`: `head_delay` 3초로 등록, 요청을 보내고 100ms 뒤 연결을 drop → 500ms 안에 `take`가 1건, `ending == ClosedBeforeResponse`, `status == 0`, `t_head == None`.
  - `idle_close_leaves_no_record`: 요청 1건을 끝낸 뒤 연결을 drop → 기록은 그 1건뿐.
  - `bytes_during_hold_is_out_of_protocol`: 붙잡힌 동안 같은 연결에 두 번째 요청을 쓴다 → 첫 요청 기록이 `OutOfProtocol`.
  - `chunked_request_is_out_of_protocol`.
  - `slow_body_times`: `body_bytes` 65536, `body_spread` 160ms → 받은 본문 65536바이트, `body_us() >= 150_000`(조각 i는 `t_head + i × spread/16`에 쓴다, i = 0..15 — 마지막 조각이 150ms 자리).
  - `cap_stops_recording`: `start_with_cap(3)`에 5번 요청 → `take`가 3건, `overflowed == true`, 5번 모두 응답은 받는다.
  - `connection_close`: `close: true` → 응답에 `Connection: close`, 그 뒤 읽기가 EOF.
  - `take_clears`: `take` 뒤 다시 `take`하면 0건.
- [ ] **Step 2:** `cargo test -p handicap-verify --test server_test` → 컴파일 실패 확인.
- [ ] **Step 3:** `server.rs` 구현.
- [ ] **Step 4:** 통과 확인. 같은 테스트를 `for i in 1 2 3 4 5` 다섯 번 돌려 모두 통과하는지 확인(시간에 기대는 테스트라서).
- [ ] **Step 5: 되돌려 확인** — `select!`에서 읽기 가지를 빼면 `closed_before_response`가 실패하는지, 유휴 EOF를 기록하게 바꾸면 `idle_close_leaves_no_record`가 실패하는지 보고 원복.
- [ ] **Step 6: Commit** — `feat(verify): 정답 서버`.

---

### Task 3: 시험 정의, 허용 폭 표, 판정

**Files:**
- Create: `crates/verify/src/cases.rs`, `src/tolerance.rs`, `src/compare.rs`
- Test: `crates/verify/tests/compare_test.rs`

**Interfaces — Consumes:** Task 1·2의 타입. **Produces:**

```rust
// cases.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Suite { Full, Short }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum LatencyMode { Judged, LowerOnly }
pub struct CaseSpec {
    pub id: &'static str,            // fixed, mixed, errors, slow_body, arrival, submilli, timeout, conn_close
    pub title: &'static str,         // 「고정 지연」 등 spec §3.3의 이름
    pub condition: String,           // 보고서 조건 글
    pub behavior: crate::server::BehaviorFn,
    pub profile: serde_json::Value,  // POST /api/runs 의 profile
    pub duration_secs: u64,
    pub step_timeout_secs: Option<u32>,
    pub samples: &'static [&'static str],   // [""](기본 표본) 또는 ["passed","failed","all"]
    pub latency: LatencyMode,
    pub check_download: bool, pub check_dropped: bool, pub check_rate: bool,
}
pub fn suite(kind: Suite) -> Vec<CaseSpec>;
/// 스텝 하나짜리 시나리오. url = `http://<addr>/t/<id>`, 상태 검사 없음, step id는 고정 ULID.
pub fn scenario_yaml(spec: &CaseSpec, addr: std::net::SocketAddr, stamp: &str) -> String;

// tolerance.rs
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub enum Stat { Min, Mean, P50, P90, P95, P99, Max }
pub struct Tolerances { /* … */ }
impl Tolerances {
    pub fn for_os(os: &str, kind: Suite) -> Tolerances;      // 표에 없는 os는 "macos" 표 + measured_here = false
    pub fn uniform(a_us: u64, b_ms: u64, rate_rel: f64) -> Tolerances;   // 모든 칸이 Some(a_us)인 표(테스트용)
    pub fn a_us(&self, case_id: &str, stat: Stat) -> Option<u64>;   // 위쪽 여유 A. None = 이 칸의 위쪽은 판정하지 않음
    pub fn b_ms(&self) -> u64;                               // 본문 시간 띠 B
    pub fn rate_rel(&self) -> f64;                           // 처리량 상대 허용 폭
    pub fn measured_here(&self) -> bool;
}

// compare.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Unit { Count, Micros, Millis, PerSec }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Verdict { Match, Mismatch }
#[derive(Clone, Debug)]
pub struct Item {
    pub label: String, pub unit: Unit,
    pub truth: f64, pub measured: f64,            // diff = measured − truth
    pub lower: Option<f64>, pub upper: Option<f64>, // 판정한 한계(차이 기준). None = 그쪽은 판정하지 않음
    pub verdict: Verdict, pub note: Option<String>,
}
pub enum CaseOutcome { Compared(Vec<Item>), ExecFailed(String) }
/// reports: 표본 이름("" = 기본) → 리포트 JSON.
pub fn compare_case(spec: &CaseSpec, log: &crate::record::CaseLog,
    reports: &std::collections::BTreeMap<String, serde_json::Value>, tol: &Tolerances) -> CaseOutcome;
```

시험 값은 spec §3.3 표 그대로(전체 판). 짧은 판은 `fixed`·`errors`·`timeout` 셋, 각각 `duration_seconds` 3·VU 5, `timeout`은 붙잡는 시간 3초·스텝 타임아웃 1초 그대로.
- `slow_body`의 profile에 `"measure_phases": true`. `arrival`·`submilli`는 `{"target_rps": N, "max_in_flight": 20, "duration_seconds": S}`. 닫힌 루프는 `{"vus": N, "duration_seconds": S}`.
- 짧은 판은 VU를 5로 줄인다(spec R15는 시간만 줄인다고 적었다 — CI 러너 부하를 낮추려는 것이고 판정 기준은 같다).
- `Tolerances`의 **이 task 초기값**(Task 6이 실측으로 바꾼다 — 그때까지의 값이라는 것을 표 위 주석 한 줄로 적는다): 전체 판 `a_us` = `Stat::Max` 칸과 `timeout`·`conn_close` 시험의 모든 칸은 `None`, 나머지는 `Some(2_000)`; `b_ms` 5, `rate_rel` 0.02. 짧은 판 `a_us` = `fixed`·`errors`의 `P50`만 `Some(100_000)`, 나머지는 전부 `None`(spec R15).
- `compare_test.rs`의 판정 테스트는 `Tolerances::uniform(2_000, 5, 0.02)`를 쓴다(운영 표의 값이 바뀌어도 테스트가 따라 바뀌지 않게).

`compare_case` 규칙(spec R9·R11–R14, R5b, R8, R16 마지막 불릿):
1. `log.overflowed` → `ExecFailed("정답 서버 기록 상한 초과")`. 기록 0건 → `ExecFailed("부하기가 정답 서버에 닿지 않음")`. `OutOfProtocol` ≥ 1 → `ExecFailed("정답 서버가 다루지 않는 요청을 받음")`.
2. 건수(모두 `Count`, 한계 0·0): 요청 수(`summary.count` ↔ 기록 수), 상태 코드별(`status_distribution`의 키와 정답 쪽 코드의 합집합마다; 정답 쪽 코드 `0` = `ClosedBeforeResponse` 수), 오류 수(`summary.errors` ↔ 상태 ≥ 400 + `ClosedBeforeResponse`), 본문 도중 끊김(정답 수 ↔ 0), `Σ status_distribution` ↔ `summary.count`, `Σ windows[].count` ↔ `summary.count`. `check_dropped`면 `dropped` ↔ 0. `check_download`면 `steps[0].download.count` ↔ 상태 200 `Responded` 수.
3. 응답 시간: `samples`마다 리포트 `summary.stats`의 7칸 ↔ 그 표본에 해당하는 기록(`all` = `head_us`가 있는 전부, `passed` = 상태 < 400, `failed` = 상태 ≥ 400)의 `truth_stats`. 이름이 `""`(기본 표본)이면 리포트의 `sample.selected` 값(`passed`·`failed`·`all`)을 읽어 그 부분집합을 쓴다. 아래 한계 = −(정답 × 0.001 + 1). 위 한계 = `a_us` + 정답 × 0.001, 단 다음이면 `None`: `a_us`가 `None`, `spec.latency == LowerOnly`, `Stat::Max`, 백분위 q에서 k/n ≥ (1 − q)/2(k = 그 표본 안의 `first_on_conn` 수; `Min`·`Mean`은 이 규칙을 타지 않는다). 위 한계가 `None`이면 `note = "위쪽은 판정하지 않음(새 연결 요청 포함)"`. `stats`가 없으면: 정답 표본도 비었으면 항목 없음, 아니면 그 표본의 「요청 수」 불일치 항목 1개.
4. `check_download`: `steps[0].download`의 `p50_ms`·`p95_ms`·`max_ms` ↔ `body_us` 통계(ms로 나눈 실수). 한계 = ±(`b_ms` + 1).
5. `check_rate`: `summary.rps` ↔ 기록 수 ÷ (마지막 `t_read` − 첫 `t_read`, 초). 한계 = ±(정답 × `rate_rel`).
6. 라벨은 한국어: 「요청 수」·「오류 수」·「상태 코드 200」·「응답 없음(상태 0)」·「본문 도중 끊김」·「상태 코드 합계 = 요청 수」·「초별 합계 = 요청 수」·「보내지 못한 도착」·「평균」·「최소」·「p50」…·「최대」(표본이 셋인 시험은 앞에 「통과한 요청 」·「실패한 요청 」·「모든 요청 」)·「본문 p50」…·「초당 요청 수」.

- [ ] **Step 1: 실패하는 테스트 작성** — `tests/compare_test.rs`. 헬퍼 `fn log_of(n, head_us, status)`로 기록을 손으로 만들고(`Instant::now()` + `Duration`), 헬퍼 `fn report(count, errors, dist, stats)`로 리포트 JSON을 만든다:
  - `counts_match_and_mismatch`: 기록 100건(200) ↔ `count` 100 → 요청 수 `Match`; `count` 99 → `Mismatch`(diff −1).
  - `errors_formula`: 기록 = 200×90, 500×5, `ClosedBeforeResponse`×5 → 오류 수 정답 10, 상태 0 정답 5.
  - `lower_bound_catches_smaller_measured`: 정답 p50 20,000µs, 측정 2,000 → `Mismatch`. 측정 19,990(= 20,000 − 10, 한계 −21 안) → `Match`.
  - `upper_bound_catches_10x`: 정답 p50 20,000, 측정 200,000 → `Mismatch`. 측정 21,000(`a_us` 2,000 + 20 안) → `Match`.
  - `max_is_lower_only`: 최대가 정답의 5배여도 `Match`, `upper == None`, note 있음. 최대가 정답의 절반이면 `Mismatch`.
  - `first_conn_share_gates_upper`: n = 1,000, `first_on_conn` 10건(1%) → `P99` `upper == None`(0.01 ≥ 0.005), `P95` `upper.is_some()`(0.01 < 0.025).
  - `sample_subsets`: `samples = ["passed","failed","all"]`, 통과 30,000µs·실패 2,000µs 기록 → 각 표본의 정답 p50이 30,000 / 2,000 / 30,000이고 k·n이 표본 안에서 세어진다.
  - `zero_requests_is_exec_failure`, `overflow_is_exec_failure`, `out_of_protocol_is_exec_failure`.
  - `download_two_sided`: 정답 본문 p50 300ms, 한계 ±6(`b_ms` 5 + 1). 측정 294(차이 −6) → `Match`, 293(차이 −7) → `Mismatch`, 306 → `Match`, 307 → `Mismatch`.
  - `default_sample_follows_selected`: `samples = [""]`, 리포트 `sample.selected = "passed"`, 기록에 500이 섞임 → 정답 표본이 상태 < 400만.
  - `none_a_means_upper_unjudged`: `a_us`가 `None`인 칸은 측정이 정답의 100배여도 `Match`, `upper == None`.
  - `tables`: `Tolerances::for_os("macos", Suite::Short)`에서 `a_us("fixed", P50)`·`a_us("errors", P50)`만 `Some`이고 `fixed`의 값 < 160,000; `for_os("macos", Suite::Full)`에서 `Max`·`timeout`·`conn_close` 칸은 `None`, 나머지 칸은 `Some(300..=100_000)`; `for_os("windows", Suite::Full).measured_here() == false`.
  - `suite_shapes`: `suite(Full)` id 8개가 spec 순서, `suite(Short)` 3개. `mixed`의 behavior가 순번 0·8에서 200ms, 1–7에서 5ms. `timeout`의 behavior가 순번 0에서 3초.
  - `scenario_yaml_shape`: `version: 1`, url이 `/t/fixed`로 끝남, `timeout` 시험만 `timeout_seconds: 1`.
- [ ] **Step 2:** 컴파일 실패 확인. **Step 3:** 구현. **Step 4:** `cargo test -p handicap-verify` 통과.
- [ ] **Step 5: 되돌려 확인** — 위 한계 식에서 `a_us`를 `u64::MAX`로 바꾸면 `upper_bound_catches_10x`가, 아래 한계를 빼면 `lower_bound_catches_smaller_measured`가 실패하는지 보고 원복.
- [ ] **Step 6: Commit** — `feat(verify): 시험 정의와 항목별 판정`.

---

### Task 4: 구동과 짧은 판 테스트

**Files:**
- Create: `crates/verify/src/driver.rs`
- Modify: `crates/controller/Cargo.toml`(`[dev-dependencies]`에 `handicap-verify = { path = "../verify" }`)
- Test: `crates/verify/tests/driver_test.rs`, `crates/controller/tests/measurement_truth_test.rs`

**Interfaces — Consumes:** Task 1–3. **Produces:**

```rust
pub const MIN_VERSION: (u64, u64, u64) = (0, 17, 0);
pub struct Target { pub base: String, pub version: String, pub attached: bool, /* 자식 프로세스 핸들 */ }
impl Target {
    /// 시스템 임시 폴더 아래 새 폴더에 DB·controller.log를 두고 빈 포트로 컨트롤러를 띄워 /api/health를 기다린다(최대 30초).
    /// 버전은 /api/version에서 읽는다. 실패하면 Err에 로그의 마지막 20줄을 싣는다.
    pub async fn spawn(controller: &std::path::Path, worker: &std::path::Path) -> anyhow::Result<Target>;
    /// /api/version을 읽어 MIN_VERSION 미만이면 Err.
    pub async fn attach(base_url: &str) -> anyhow::Result<Target>;
}   // Drop이 띄운 자식을 내리고 그 임시 폴더를 지운다(spec R16·R17 — 띄우기 방식의 DB는 남지 않는다).
/// REST 오류를 글자로. 주소가 들어가지 않게 `reqwest::Error::without_url()`을 거친다(R24 — 이 글이 「실행 실패」 사유로 보고서에 들어간다).
pub fn rest_error_text(e: reqwest::Error) -> String;
pub struct CaseResult { pub id: &'static str, pub title: &'static str, pub condition: String,
    pub run_id: Option<String>,                 // 붙기 방식만 Some
    pub new_conn_requests: u64, pub endings: [u64; 4],   // Ending 순서
    pub outcome: crate::compare::CaseOutcome,
    pub log: Option<crate::record::CaseLog>,    // keep_records일 때만
    pub reports: std::collections::BTreeMap<String, serde_json::Value> }  // keep_records일 때만 채움(표본 이름 → 리포트)
pub struct SuiteResult { pub version: String, pub started_utc: String, pub os: &'static str,
    pub cores: usize, pub elapsed_secs: u64, pub tolerances_measured_here: bool, pub cases: Vec<CaseResult> }
pub async fn run_suite(target: &Target, kind: crate::cases::Suite, keep_records: bool) -> anyhow::Result<SuiteResult>;
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)>;
```

구동 순서(시험마다, 차례로): `server.register` → `POST /api/scenarios {"yaml": …}`(이름 `측정 검증 · <title> · <UTC 시각>`) → `POST /api/runs {"scenario_id", "profile", "env": {}}` → `GET /api/runs/{id}`를 250ms마다, `status`가 `completed`·`failed`·`aborted`가 될 때까지(상한 = `duration_secs` + 120초) → `completed`가 아니면 `ExecFailed("run이 <status>로 끝남")`, 상한을 넘으면 `ExecFailed("run이 끝나지 않음")` → 500ms 기다린 뒤 `server.take` → `samples`마다 `GET /api/runs/{id}/report`(이름이 비지 않으면 `?sample=<이름>`) → `compare_case`. 띄우기 인자: `--db <임시 폴더>/verify.db --rest 127.0.0.1:<p1> --grpc 127.0.0.1:<p2> --worker-bin <절대경로> --worker-mode subprocess`(빈 포트는 `TcpListener::bind("127.0.0.1:0")`으로 받아 닫고 쓴다).

- [ ] **Step 1: 실패하는 테스트 작성**
  - `crates/verify/tests/driver_test.rs`: `parse_version("0.17.0") == Some((0,17,0))`, `"0.18.0-rc1"` → `Some((0,18,0))`, `"x"` → `None`; `version_floor_rejects_old`(테스트 안에 `/api/version`에 `{"version":"0.16.3"}`만 답하는 작은 TCP 서버를 띄워 `attach`가 Err이고 메시지에 `0.17.0`이 든다); `attach_unreachable_is_err`(닫힌 포트); `poll_timeout_is_exec_failure`는 상한을 인자로 받는 내부 함수 `wait_run(base, id, limit)`를 `pub`으로 두고, 늘 `{"status":"running"}`을 답하는 작은 서버에 `limit` 1초로 불러 「끝나지 않음」을 본다; `rest_error_has_no_address`(닫힌 포트 `http://127.0.0.1:9/x`에 실제로 요청해 받은 `reqwest::Error`를 `rest_error_text`에 넣은 글자에 `127.0.0.1`이 없다 — `without_url()`을 빼면 실패하는지 되돌려 확인).
  - `crates/controller/tests/measurement_truth_test.rs`:
    ```rust
    // 컨트롤러 = env!("CARGO_BIN_EXE_controller"), 워커 = e2e_test.rs의 worker_bin_path()와 같은 방식(절대 경로).
    #[tokio::test(flavor = "multi_thread")]
    async fn short_suite_matches_truth() {
        let r = run_suite(&target, Suite::Short, true).await.unwrap();
        for c in &r.cases {
            let CaseOutcome::Compared(items) = &c.outcome else { panic!("{}: 실행 실패", c.id) };
            for it in items { assert_eq!(it.verdict, Verdict::Match, "{} / {}: 정답 {} 측정 {}", c.id, it.label, it.truth, it.measured); }
        }
    }
    ```
    짧은 판은 **한 번만** 돈다(테스트 함수 하나, `keep_records = true`). 위 단언 뒤 같은 함수 안에서 그 결과로 **되돌려 확인을 남긴다** — Handicap을 망가뜨리는 대신 비교의 한쪽을 어긋나게 해 같은 비교 길(`compare_case`)을 다시 탄다. `fixed` 시험의 `log`·`reports`를 복사해:
    - 건수: 기록에 1건을 더한다 → 「요청 수」 `Mismatch`.
    - 아래 한계: 기록마다 `t_head = t_read + 10 × (t_head − t_read)`로 정답을 10배로 → 「p50」 `Mismatch`.
    - 위 한계: 리포트 JSON의 `summary.stats.p50_us`를 10배로(Handicap이 10배로 잰 모양 — 정답 20ms에 측정 200ms, 차이 180ms) → 「p50」 `Mismatch`. 정답을 1/10로 줄이는 방법은 쓰지 않는다(차이가 18ms뿐이라 위 한계 안이다).
- [ ] **Step 2:** 컴파일 실패 확인. **Step 3:** `driver.rs` 구현.
- [ ] **Step 4:** `cargo test -p handicap-verify` 통과. `cargo test -p handicap-controller --test measurement_truth_test` 통과(spec F11 — run 끝에 보내던 요청이 세어지는지가 여기서 처음 실측된다) — **건수가 어긋나면 고치려 들지 말고 멈춰 보고**(Global Constraints). 이 테스트를 3번 이어 돌려 모두 통과하고 걸린 시간을 보고에 적는다(게이트에 더해지는 시간).
- [ ] **Step 5: Commit** — `feat(verify): 구동과 짧은 판 테스트`.

---

### Task 5: 보고서와 명령줄

**Files:**
- Create: `crates/verify/src/report.rs`; Modify: `crates/verify/src/main.rs`, `.gitignore`(`verify-report/` 추가), `Justfile`(`verify-measurement` 레시피)
- Test: `crates/verify/tests/report_test.rs`

**Interfaces — Consumes:** `SuiteResult`·`CaseResult`·`Item`. **Produces:**

```rust
pub fn fmt_value(v: f64, unit: Unit) -> String;   // Count "29,412" · Micros "86µs"(1ms 미만) 또는 "20.118ms" · Millis "300.2ms" · PerSec "199.87/초"
pub fn fmt_diff(v: f64, unit: Unit) -> String;    // 부호를 붙인다: "+0.279ms", "−3", "0"
pub fn render_html(r: &SuiteResult) -> String;
pub fn raw_json(r: &SuiteResult) -> serde_json::Value;
pub fn requests_csv(log: &CaseLog) -> String;     // seq,first_on_conn,head_us,body_us,status,body_bytes,ending
```

CLI(clap): `handicap-verify (--spawn <컨트롤러> --worker-bin <워커> | --controller <주소>) [--suite full|short] [--out <폴더>] [--dump-requests]`. 기본 `--suite full`, 기본 `--out verify-report/<UTC yyyyMMdd-HHmmss>`. 결과물 `report.html`·`raw.json`(+ `--dump-requests`면 `requests-<id>.csv`). 끝에 한 줄 요약과 보고서 경로를 찍는다. 종료 코드: 모든 항목 일치 0 / 불일치·실행 실패 있음 1 / 대상에 붙지 못함·인자 오류 2(R18). 붙기 방식은 시작 전에 대상 주소와 만들 시나리오·run 수를 찍는다(spec §8).

`render_html`(spec §5, R22–R25): 목업 `#c`의 `<style>`과 마크업을 그대로 옮긴다(클래스 이름 포함). 절 순서 = 머리(제목 「Handicap 측정 검증 결과 보고서」, 환경 줄: 버전·UTC 시각·운영체제 이름·논리 코어 수·소요) → 종합(「N / M 항목 일치」, 불일치·실행 실패가 있으면 시험과 항목 이름) → 「시험별 요약」 표 → 「시험별 상세」(시험마다 표: `항목 · 정답 서버 · Handicap · 차이 · 허용 폭 · 허용 폭 대비 · 판정`, 접지 않음, 붙기 방식이면 조건 줄에 run id) → 「측정 정의」 → 「결과 해석의 범위와 한계」. 막대 폭 = |차이| ÷ 차이가 놓인 쪽 한계, 100%에서 자름; 그쪽 한계가 `None`이거나 `Unit::Count`면 막대 없음. 「허용 폭」 칸: 건수는 `0`, 위·아래가 다르면 차이가 놓인 쪽 한계, 판정하지 않는 쪽이면 note 글. 실행 실패한 시험은 표 대신 사유 한 줄. `tolerances_measured_here == false`면 「측정 정의」에 「이 운영체제에서는 허용 폭의 근거 실측이 없어 macOS에서 잰 값을 썼다」. 「측정 정의」·「한계」의 글은 목업 안 A의 문장을 쓰되 「허용 폭의 근거」는 `docs/dev/measurement-verification.md`를 가리키고, 「한계」에는 spec §6의 목록과 「새 연결 요청에는 연결을 맺는 시간이 들어가 최대값의 위쪽은 판정하지 않는다」를 넣는다. 외부 자원(글꼴·스크립트·이미지) 없음, `<script>` 없음.

`Justfile`(기존 레시피의 들여쓰기·인자 꼴을 따른다 — `grep -n -A4 '^bench-throughput' Justfile`):

```
# 측정 검증 전체 판. 뒤에 붙인 인자는 handicap-verify로 넘어간다(예: just verify-measurement --dump-requests).
verify-measurement *ARGS:
    ! cargo tree -p handicap-verify --prefix none | grep -v '^handicap-verify ' | grep '^handicap-'
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    ./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" {{ARGS}}
```

첫 줄이 R1의 검사다(`handicap-verify` 말고 `handicap-`으로 시작하는 의존이 있으면 그 줄을 찍고 실패). 구현 뒤 `Cargo.toml`에 `handicap-engine` 의존을 임시로 넣어 이 줄이 실패하는지 되돌려 확인하고 원복한다.

- [ ] **Step 1: 실패하는 테스트 작성** — `tests/report_test.rs`(손으로 만든 `SuiteResult` 사용):
  - `format_values`: `fmt_value(1_234_567.0, Count) == "1,234,567"`, `fmt_value(86.0, Micros) == "86µs"`, `fmt_value(20_118.0, Micros) == "20.118ms"`, `fmt_value(59_950_000.0, Micros) == "59,950.000ms"`, `fmt_diff(279.0, Micros) == "+0.279ms"`, `fmt_diff(-3.0, Count) == "−3"`, `fmt_diff(0.0, Count) == "0"`.
  - `html_has_all_sections`: 「시험별 요약」·「시험별 상세」·「측정 정의」·「결과 해석의 범위와 한계」가 이 순서로 있다.
  - `html_is_self_contained`: `http://`·`https://`·`<script`·`<link`·`@import`·`url(`이 없다.
  - `html_has_no_details`: `<details`가 없다.
  - `html_mismatch_is_named`: 불일치 항목이 든 결과 → 종합에 그 시험 title과 항목 label, 종합 숫자가 「41 / 42 항목 일치」 꼴.
  - `html_exec_failure_row`: 실행 실패 시험 → 사유 글이 있고 판정 「실행 실패」.
  - `html_unmeasured_os_notice`.
  - `gauge_width`: 차이 +500·위 한계 1,000 → `width:50%`; 위 한계 `None` → 그 줄에 `class="gauge"` 없음; 차이가 한계를 넘으면 `width:100%`.
  - `no_identifying_values`: 실행 실패 사유가 든 결과를 그린 `render_html`·`raw_json` 글자에 `std::env::var("USER")`(있으면)·현재 작업 폴더 경로·`127.0.0.1`이 없다. 주소가 새는 실제 길(REST 오류 글)은 Task 4 `rest_error_has_no_address`가 막는다.
  - `raw_json_shape`: `cases[0]`에 `id`·`condition`·`items[].{label,truth,measured,lower,upper,verdict}`·`endings`·`new_conn_requests`가 있고, 붙기 방식이 아니면 `run_id`가 없다.
  - `csv_header`.
- [ ] **Step 2:** 컴파일 실패 확인. **Step 3:** 구현.
- [ ] **Step 4:** `cargo test -p handicap-verify` 통과. `cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify` 뒤 `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --suite short --out /tmp/measurement-truth-short`를 돌려 종료 코드와 `report.html` 생성을 확인(경로와 종료 코드를 보고에 적는다). `--controller http://127.0.0.1:9`(닫힌 포트)의 종료 코드가 2인지 확인.
- [ ] **Step 5: Commit** — `feat(verify): 결과 보고서와 명령줄`.

**이 task 직후(orchestrator, 구현자 아님):** 짧은 판 `report.html`과 목업 `#c`를 브라우저에서 나란히 스크린샷으로 대조한다(working-rules §4). 어긋난 모양은 이 task의 fix로 되돌려 보낸다. 가장 긴 조건 글·1,234,567건·불일치 줄·실행 실패 줄이 든 손으로 만든 결과로도 한 번 그려 A4 세로 인쇄 미리보기에서 표가 잘리지 않는지 본다.

---

### Task 6: 전체 판 실측, 허용 폭 확정, 문서

**Files:**
- Modify: `crates/verify/src/tolerance.rs`(실측값으로 교체), `docs/dev/live-verify-backend.md`(15줄째의 「검사 없는 4xx·5xx는 오류 0」 옛 서술을 ADR-0064에 맞게), `docs/dev/tauri-desktop-build.md`(릴리즈 절차에서 새 문서를 가리키는 한 줄)
- Create: `docs/dev/measurement-verification.md`, `scripts/measurement-tolerances.py`

이 task는 측정이다. 숫자는 구현 중 실측으로 확정한다(spec R19).

- [ ] **Step 1:** `scripts/measurement-tolerances.py`를 쓴다(표준 라이브러리만). 인자 = `raw.json` 파일 여럿. 출력 = (시험, 항목 라벨)마다 차이(`measured − truth`)의 최솟값·최댓값·실행 수를 탭으로 구분한 표, 그리고 아래 한계(`lower`)를 깬 항목이 있으면 그 줄들과 종료 코드 1. 이 스크립트가 spec R19의 「어떤 명령으로」다.
- [ ] **Step 2:** 다른 무거운 프로세스가 없는 상태에서 `just verify-measurement --dump-requests --out /tmp/measurement-truth-full-<n>`을 **5번** 돌린다(n = 1..5). 5번 모두 건수 항목이 일치해야 한다 — 하나라도 어긋나면 **멈추고** 그 실행의 `raw.json`·`requests-*.csv`와 함께 보고한다. 초기 허용 폭 때문에 응답 시간 항목이 불일치로 나오는 것은 이 단계에서는 정상이다(Step 3이 값을 정한다).
- [ ] **Step 3:** `python3 scripts/measurement-tolerances.py /tmp/measurement-truth-full-*/raw.json`의 출력으로 표를 정한다. `a_us`(표에서 `Some`인 칸 전부 — 실행 때 새 연결 요청 비율 때문에 위쪽 판정을 건너뛰는 칸도 실측 차이로 값을 정한다) = 그 칸 최대 차이의 3배를 100µs 단위로 올림(최소 300). 표본이 셋인 `errors`는 세 표본 중 가장 큰 차이를 쓴다(짧은 판의 P50도 같다). `b_ms` = 본문 시간 |차이| 최댓값의 3배 올림(최소 2). `rate_rel` = 상대 차이 최댓값의 3배(최소 0.005, 소수 셋째 자리 올림). 스크립트가 종료 코드 1(아래 한계를 깸)이면 **멈추고 보고**. 짧은 판: `cargo build -p handicap-controller -p handicap-worker -p handicap-verify` 뒤 `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out /tmp/measurement-truth-short-<n>`을 10번(디버그 빌드 — CI와 같은 빌드) 돌려 같은 스크립트로 `fixed`·`errors`의 p50 최대 차이를 뽑고, `a_us(P50)` = 그 10배를 1,000µs 단위로 올림(단 160,000 미만 — 넘으면 멈추고 보고). 출력 표 전체를 문서(Step 5)에 그대로 옮긴다.
- [ ] **Step 4:** 표를 실측값으로 교체하고(Task 3의 `tables` 테스트가 범위를 지킨다) `just verify-measurement`를 3번 더 돌려 3번 모두 종료 코드 0인지 확인.
- [ ] **Step 5:** `docs/dev/measurement-verification.md` 작성 — ① 무엇을 맞대는가(짧게, spec을 가리킴) ② 쓰는 법: `just verify-measurement`, 붙기(`handicap-verify --controller http://127.0.0.1:<포트>` — 데스크톱 앱의 REST 주소를 어디서 보는지는 `grep -rn "rest" desktop/src-tauri/src/role.rs desktop/src-tauri/src/launch.rs`로 확인해 사실만 적고, 확인 못 하면 「확인 못 함」이라고 적는다) ③ 허용 폭 근거 표: 운영체제(macOS 버전·칩), 명령, 횟수, 칸마다 5번의 최대 차이와 정한 상수, 어느 칸의 A가 연결을 맺는 시간을 품는지(spec R13) ④ 판정하지 않는 칸과 이유 ⑤ 넘었을 때 하는 일(R20) ⑥ 릴리즈 때: 전체 판을 돌려 `report.html` **한 파일만** GitHub Release에 붙인다(출력 폴더를 통째로 올리지 않는다).
- [ ] **Step 6:** `cargo test -p handicap-verify` 통과 확인. **Commit** — `feat(verify): 허용 폭 실측 확정과 쓰는 법 문서`.

---

### Task 7: 릴리즈 에셋

**Files:**
- Modify: `.github/workflows/release.yml`, `scripts/publish-release.sh`

- [ ] **Step 1:** `release.yml`에 `windows-verify` job을 `windows-tui` job 바로 뒤에 더한다. `windows-tui`의 스텝을 그대로 본뜨되: 빌드 = `cargo build --release -p handicap-verify --bin handicap-verify`, 스모크 = `target/release/handicap-verify.exe --help`(종료 코드 0), 묶음 이름 `handicap-verify_${ver}_windows-x86_64`, 넣는 파일 = `handicap-verify.exe` + `docs/dev/measurement-verification.md`, artifact 이름 `release-assets-windows-verify`. `publish.needs`에 `windows-verify`를 더하고 `publish.if`에는 더하지 않는다(`windows-tui`와 같은 배선 — `grep -n "windows-tui" .github/workflows/release.yml`로 두 자리를 확인).
- [ ] **Step 2:** `scripts/publish-release.sh`의 `for want in …` 목록에 `handicap-verify_`를 더한다.
- [ ] **Step 3:** 확인 — `grep -n "windows-verify" .github/workflows/release.yml`의 출력이 job 머리 줄, `publish`의 `needs:` 줄, artifact 이름 줄을 담고, `grep -c "if:.*windows-verify" .github/workflows/release.yml`이 `0`이다(`windows-tui`로 같은 두 명령을 돌린 결과와 줄 모양이 같아야 한다). `bash -n scripts/publish-release.sh` 통과. `./target/release/handicap-verify --help`의 종료 코드 0(맥에서).
- [ ] **Step 4: Commit** — `ci(release): handicap-verify Windows 에셋(선택 job)`.

이 job은 태그를 올리기 전에는 돌려 볼 수 없다 — 「확인 못 함」으로 roadmap §B에 적는다(마무리 단계).

---

## 마무리에서 할 것 (task 밖, orchestrator)

- 최종 리뷰 `handicap-reviewer`, `finish-slice` §0 grep(매치하면 `security-reviewer`).
- 라이브: spec §9 — 전체 판 보고서를 열어 확인, 허용 폭을 0으로 준 실행으로 불일치 모양 확인(임시 빌드, 커밋하지 않음), `just run-controller`에 붙기 방식으로 돌려 보고서의 run id를 화면에서 열어 숫자 대조.
- roadmap: 새 §B 블록(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1)에 spec §6의 연기 목록, Windows 미실측, `release.yml` 미확인, 사용자 결정(순서 6단계·합친 안·② 응답 시간 두 가지 동시 기록)을 적는다. 측정값 신뢰 묶음을 §A에 등록한다.
