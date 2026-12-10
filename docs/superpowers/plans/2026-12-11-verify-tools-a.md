# verify-tools 조각 A (k6) Implementation Plan

REVIEW-GATE: APPROVED

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify --suite tools`(= `just verify-tools`)가 다섯 시험마다 같은 조건의 부하를 Handicap과 k6로 차례로 정답 서버에 걸고, 도구마다의 정답·값·차이와 「Handicap의 차이가 가장 큼」 표시를 `raw.json`·터미널에 낸다.

**Architecture:** 순수 계산(차례·줄·표시)은 `tools.rs`, k6에만 매인 것(스크립트·결과 읽기)은 `tools_k6.rs`, 바깥 프로세스(묶음째 끝내기·시간 제한·임시 폴더)는 `tools_proc.rs`, 한 도구의 한 시험 돌리기는 `tools_run.rs`에 둔다. `driver.rs`의 시험 루프는 `Suite::Tools`일 때만 Handicap 실행 앞뒤로 다른 도구를 차례대로 부른다. 도구는 `ToolKind`와 「값 묶음」(`Values`)만으로 오가므로 조각 B가 JMeter를 더할 때 줄 만들기·표시·`raw.json`은 손대지 않는다.

**Tech Stack:** Rust(edition 2024), tokio(`process`·`signal`), serde_json. 새 크레이트 없음.

**Spec:** `docs/superpowers/specs/2026-12-10-verify-tools-design.md` — 이 계획은 그 문서의 조각 A다(§3.0). R 번호·T 번호는 그 문서의 것이다. 실측 스크립트와 받아 둔 k6 결과는 `docs/superpowers/specs/2026-12-10-verify-tools-probe/`(결과는 그 아래 `out/`).

## Global Constraints

- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다. **새 크레이트를 더하지 않는다**(`Cargo.toml` 변화 없음). `just verify-measurement-deps`가 그대로 통과해야 한다.
- 보고서·`raw.json`·터미널에 k6 실행 파일의 경로, 임시 폴더의 경로, 호스트 이름, 사용자 이름, 절대 시각을 싣지 않는다. **도구가 낸 글자(표준 출력·표준 오류)는 어디에도 싣지 않는다** — 이유 글은 이 계획이 정한 상수와 종료 코드 숫자뿐이다.
- 전체 판·짧은 판·인쇄 판의 시험 목록·조건·허용 폭·보고서 글은 그대로다. `cargo nextest run -p handicap-verify`의 기존 테스트는 **단언을 하나도 고치지 않고** 통과해야 한다. 고쳐도 되는 것은 둘뿐이다 — 새 `Suite` 갈래 때문에 컴파일이 깨지는 `match`에 갈래 더하기, 구조체에 칸이 늘어 깨지는 테스트의 구조체 리터럴에 새 칸(`None`·빈 벡터) 넣기.
- k6를 띄울 때는 부른 쪽 환경 변수 가운데 이름이 `K6_`로 시작하는 것을 모두 뺀다 — k6는 환경 변수를 스크립트의 설정보다 앞세우므로 `K6_VUS`·`K6_DURATION`이 부하를 바꾸고 `K6_OUT`·`K6_CLOUD_*`가 결과를 이 PC 밖으로 보낼 수 있다(R7·R23).
- k6·JMeter·Java를 내려받거나 설치하는 코드를 넣지 않는다. 커밋 게이트·CI에서 도는 테스트는 k6 없이 돈다.
- 허용 폭·시험 조건·표시의 여유(`정답 × 0.001 + 1 + 자릿수`)는 실측 결과를 보고 바꾸지 않는다. 어긋나면 멈춰 보고한다(Task 9의 멈춤 규칙).
- 유닉스 전용 코드는 `#[cfg(unix)]`로 가르고, Windows에서도 빌드된다(CI가 Windows에서 `--help`를 돌린다). Windows에서 자식의 자식 끝내기는 하지 않는다(spec §5).
- 화면·터미널 글은 한국어, 쉬운 말. 「머지」(「합류」 금지).
- 커밋은 `git commit -F <파일>` 단독 호출(파이프·`;`·`&&` 금지), `--no-verify` 금지. 커밋 메시지 끝에 세션이 주는 `Co-Authored-By`·`Claude-Session` 줄.

## Review Focus

1. **k6가 정한 시간 안에 끝나지 않을 때** — 검증 도구는 k6와 그 자식을 모두 끝내고, 정답 기록이 정착했으면 다음으로 가고, 정착하지 않았으면 뒤를 모두 돌리지 않아야 한다(Task 5·6·7의 테스트).
2. **Ctrl-C** — 도는 중에 끊으면 k6가 남지 않고 임시 폴더가 지워져야 한다. k6는 자기 프로세스 묶음에 있어 터미널의 Ctrl-C를 직접 받지 않는다 — 끝내는 길은 `Drop`뿐이다(Task 5의 `drop_kills_group` 테스트).
3. **k6 결과 파일이 깨졌거나 거대할 때** — 읽지 않고 「실행 실패: 결과를 읽지 못함」이어야 하고, 다른 도구·다음 시험은 돈다(Task 4·6).
4. **k6가 `PATH`에 없을 때** — 종료 코드 0, 표의 표시는 「견줄 수 없음」, Handicap의 기존 줄은 전체 판과 같은 판정(Task 7·8, Task 9의 실측).
5. **응답을 못 받은 요청이 있는 k6 실행** — k6가 0ms를 표본에 넣으므로(T10) k6 응답 시간 칸은 「해당 없음」이어야 하고 값으로 견주지 않는다(Task 4).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/cases.rs` | `Suite::Tools`, `arrival_case()`·`slow_body_case()` 떼어 내기 |
| `crates/verify/src/tools.rs` (새) | `ToolKind`·차례·`Values`·`Truth`·줄 만들기·「가장 큼」 표시·판 번호 읽기·이유 글 상수 |
| `crates/verify/src/tools_k6.rs` (새) | 부하 조건 읽기(`Load`)·k6 스크립트·인자·결과 JSON 읽기 |
| `crates/verify/src/tools_proc.rs` (새) | 프로세스 띄우기(묶음)·시간 제한·묶음째 끝내기·출력 상한·임시 폴더 |
| `crates/verify/src/tools_run.rs` (새) | 판 번호 묻기(`probe`)·한 도구의 한 시험 돌리기(`run_k6_case`) |
| `crates/verify/src/compare.rs` | `handicap_tool_values`(리포트 → `Values`), 정답 함수 셋을 `pub(crate)` |
| `crates/verify/src/driver.rs` | `Bounds::tools`, 루프에 도구 차례, `CaseResult::tools`, `SuiteResult::tools` |
| `crates/verify/src/report.rs` | `raw.json`의 `tools`, 터미널 줄, 종료 코드, 판 이름·글(R18a) |
| `crates/verify/src/tolerance.rs`·`main.rs` | `Tools` 갈래, 플래그 |
| `crates/verify/tests/tools_test.rs`·`tools_k6_test.rs`·`tools_proc_test.rs`·`tools_run_test.rs` (새) | 위 모듈의 테스트 |
| `crates/verify/tests/fixtures/tools/` (새) | 실제 k6 결과 넷 + 판 번호 글 |
| `justfile` | `verify-tools` |

---

### Task 1: `Suite::Tools` — 판·시험 다섯·명령

**Files:**
- Modify: `crates/verify/src/cases.rs`(`Suite`, `suite()`, `full_cases()`), `crates/verify/src/tolerance.rs`(F1의 두 `match`), `crates/verify/src/report.rs`(`suite_title`, `confirmed_text`, 909·977·993줄 근처 갈래, `raw_json`의 `suite`), `crates/verify/src/main.rs`(`SuiteArg`, 플래그), `justfile`
- Test: `crates/verify/tests/cases_test.rs`, `crates/verify/tests/cli_test.rs`

**Interfaces:**
- Produces: `Suite::Tools`; `pub fn arrival_case() -> CaseSpec`; `pub fn slow_body_case() -> CaseSpec`; `suite(Suite::Tools)` = id `["fixed","errors","slow_body","arrival","spread"]`; CLI `--suite tools`, `--k6-bin <경로>`.

- [ ] **Step 1: 실패하는 테스트** — `cases_test.rs`에 더한다.

```rust
#[test]
fn tools_suite_is_the_five_single_url_cases() {
    let ids: Vec<&str> = suite(Suite::Tools).iter().map(|c| c.id).collect();
    assert_eq!(ids, ["fixed", "errors", "slow_body", "arrival", "spread"]);
}

#[test]
fn tools_cases_are_the_full_suite_cases() {
    let full = suite(Suite::Full);
    for t in suite(Suite::Tools) {
        let f = full.iter().find(|c| c.id == t.id).expect("전체 판에 같은 id");
        assert_eq!(t.condition, f.condition, "{}", t.id);
        assert_eq!(t.profile, f.profile, "{}", t.id);
        assert_eq!(t.duration_secs, f.duration_secs, "{}", t.id);
        assert_eq!(t.samples, f.samples, "{}", t.id);
        assert_eq!((t.check_download, t.check_dropped, t.check_rate, t.seconds, t.stdev),
                   (f.check_download, f.check_dropped, f.check_rate, f.seconds, f.stdev), "{}", t.id);
    }
}
```

`cli_test.rs`에 더한다(모두 종료 코드 2, 아무 run도 만들지 않는다 — `--controller http://127.0.0.1:9`는 닿지 않는 주소다):

```rust
#[tokio::test]
async fn tools_suite_refuses_remote_and_pool_flags() {
    for flag in ["--allow-remote-controller", "--allow-pool"] {
        let mut cmd = bin();
        cmd.args(["--controller", "http://127.0.0.1:9", "--suite", "tools", flag]);
        let out = run(cmd).await;
        assert_eq!(out.status.code(), Some(2), "{flag}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("도구 견주기 판"), "{err}");
    }
}

#[tokio::test]
async fn k6_bin_flag_needs_tools_suite() {
    let mut cmd = bin();
    cmd.args(["--controller", "http://127.0.0.1:9", "--k6-bin", "/nonexistent/k6"]);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--suite tools"));
}
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-verify -E 'test(tools_suite) | test(tools_cases) | test(k6_bin_flag)'` → 컴파일 오류(`Suite::Tools` 없음).

- [ ] **Step 3: 구현**
  - `full_cases()`의 지역 변수 `slow_body`·`arrival`을 글자 그대로 `pub fn slow_body_case() -> CaseSpec`·`pub fn arrival_case() -> CaseSpec`로 옮기고 `full_cases()`는 그 함수를 부른다(목록의 순서는 그대로).
  - `suite()`에 `Suite::Tools => vec![fixed(20, 30), errors(20, 30), slow_body_case(), arrival_case(), spread_case(20, 20)]`.
  - `tolerance.rs`: `default_edge_margin_ms`는 `Tools`도 10, 허용 폭 표는 `Tools`도 `Table::Full`.
  - `report.rs`: `suite_title(Tools)` = `"도구 견주기 판"`, `raw_json`의 `suite` = `"tools"`, 나머지 갈래는 `Full`과 같은 갈래에 넣는다(글 고치기는 Task 8).
  - `main.rs`: `SuiteArg::Tools`; `#[arg(long)] k6_bin: Option<PathBuf>`(도움말: 「k6 실행 파일(도구 견주기 판). 안 주면 PATH에서 찾는다.」). `Args::parse()` 직후, 대상에 붙기 전에: `--suite tools`인데 `allow_remote_controller || allow_pool`이면 `eprintln!("도구 견주기 판은 --allow-remote-controller·--allow-pool과 함께 쓸 수 없다(다른 PC의 부하기는 이 PC의 정답 서버에 닿지 못한다).")` 뒤 `USAGE_EXIT`; `k6_bin`이 있는데 `tools`가 아니면 `eprintln!("--k6-bin은 --suite tools와만 쓴다.")` 뒤 `USAGE_EXIT`. (`k6_bin` 값은 Task 7에서 쓴다 — 그때까지 `let _ = &args.k6_bin;` 없이 clippy가 통과하도록 이 검사에서 읽는다.)
  - `justfile`: `verify-measurement` 아래에

```just
# 도구 견주기 판(k6와 같은 정답으로 견주기). k6는 쓰는 사람이 마련한다. 뒤에 붙인 인자는 handicap-verify로 넘어간다.
verify-tools *ARGS: verify-measurement-deps
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    ./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --suite tools {{ARGS}}
```

- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`(모두 통과 — 기존 판 목록 테스트 포함) · `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — `suite()`의 `Tools` 목록에서 `arrival_case()`를 `fixed(20,30)`로 잠깐 바꿔 `tools_suite_is_the_five_single_url_cases`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): 도구 견주기 판과 시험 다섯 (verify-tools A)`

---

### Task 2: `tools.rs` — 차례·값 묶음·줄·「가장 큼」 표시

**Files:**
- Create: `crates/verify/src/tools.rs`, `crates/verify/tests/tools_test.rs`
- Modify: `crates/verify/src/lib.rs`(`pub mod tools;`), `crates/verify/src/compare.rs`(`truth_codes`·`in_sample_record`·`capped_last_us`·`capped`를 `pub(crate)`로)

**Interfaces:**
- Produces(모두 `pub`):

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind { Handicap, K6 }   // 아래 Lat·Values·CellState와 Task 6의 RunState는 Debug·PartialEq를 단다
impl ToolKind {
    pub fn name(self) -> &'static str;          // "handicap" · "k6"  (raw.json)
    pub fn title(self) -> &'static str;         // "Handicap" · "k6"  (터미널·보고서)
    pub fn resolution_us(self) -> f64;          // 둘 다 0.0  (조각 B: JMeter 1000.0)
    pub fn case_key(self, id: &str) -> String;  // Handicap → id, K6 → "{id}-k6"
}
pub const ALL_TOOLS: [ToolKind; 2] = [ToolKind::Handicap, ToolKind::K6];
/// `tools`를 `position % tools.len()`칸 왼쪽으로 돌린다.
pub fn order_for(position: usize, tools: &[ToolKind]) -> Vec<ToolKind>;

#[derive(Clone, Debug, PartialEq)]
pub enum Lat { Stats([f64; 7]), NotApplicable }   // 최소·평균·p50·p90·p95·p99·최대, µs
#[derive(Clone, Debug, PartialEq)]
pub struct Values { pub requests: f64, pub codes: [f64; 5], pub body: Lat, pub header: Lat }
// codes = [200, 404, 500, 응답 없음(0), 그 밖]

pub struct Truth { pub requests: u64, pub codes: [u64; 5], pub body: TruthStats, pub header: TruthStats,
                   pub error_responses: u64, pub new_conn_requests: u64 }
pub const NO_ANSWER_REASON: &str = "정답 기록에 응답이 없음";
/// 기록에서 정답을 낸다. 본문까지·헤더까지 표본 가운데 하나라도 0건이면 Err(NO_ANSWER_REASON)
/// (응답 머리를 쓴 기록이 없거나, 모두 본문 도중에 끊겨 본문까지 시간이 없는 경우).
pub fn truth_of(log: &CaseLog) -> Result<Truth, &'static str>;

#[derive(Clone, Debug, PartialEq)]
pub enum CellState { Value { truth: f64, measured: f64 }, NotApplicable }
pub struct Cell { pub tool: ToolKind, pub state: CellState }
pub struct ToolRow { pub label: String, pub unit: Unit, pub cells: Vec<Cell>, pub handicap_largest: Option<bool> }
pub struct Side { pub tool: ToolKind, pub truth: Truth, pub values: Values }
/// `sides` = 이 시험에서 끝까지 돈 도구(차례 무관, 줄 안의 칸은 `ALL_TOOLS` 순서).
/// `complete` = 돌리기로 한 도구가 이 시험에서 모두 끝까지 돌았다.
pub fn build_rows(sides: &[Side], complete: bool) -> Vec<ToolRow>;

/// 글자의 앞 4,096바이트에서 숫자와 점으로 된 첫 `N.N.N`.
pub fn first_version(text: &[u8]) -> Option<String>;
```

- 줄의 순서·이름(글자 그대로): `요청 수` · `상태 코드 200` · `상태 코드 404` · `상태 코드 500` · `응답 없음(상태 0)` · `그 밖의 상태 코드` · `본문까지 최소`·`본문까지 평균`·`본문까지 p50`·`본문까지 p90`·`본문까지 p95`·`본문까지 p99`·`본문까지 최대` · `헤더까지 …`(같은 일곱). 건수 줄 `Unit::Count`, 응답 시간 줄 `Unit::Micros`.
- 상태 코드 줄 다섯 가운데 **모든 `sides`의 정답과 값이 0인 줄은 만들지 않는다**(R9).
- `truth_of`: `requests` = 기록 수, `codes` = `compare::truth_codes`를 다섯 칸으로 접은 것(0·200·404·500이 아닌 코드는 `그 밖`에 더한다), `body` = `in_sample_record(r, "all")`인 기록의 `capped_last_us`를 `truth_stats`에, `header` = 같은 기록의 `head_us().map(capped)`를 `truth_stats`에, `error_responses` = `Ending::Responded`이고 `status >= 400`인 기록 수 + `ClosedBeforeResponse` 수, `new_conn_requests` = `first_on_conn` 수.
- 표시(R11) — 줄마다:
  - `complete`가 거짓이거나, Handicap 칸이 `Value`가 아니거나, 다른 도구의 `Value` 칸이 하나도 없으면 `None`.
  - 건수 줄: 모든 상대 `T`에 대해 `|H| > |T|`이면 `Some(true)`, 아니면 `Some(false)`. (`H`·`T` = `measured − truth`)
  - 응답 시간 줄: 모든 상대 `T`에 대해 `|H| > |T| + H의 정답 × 0.001 + 1.0 + T.tool.resolution_us()`.

- [ ] **Step 1: 실패하는 테스트** — `tools_test.rs`. `Truth`·`Values`를 손으로 만드는 도우미 `side(tool, requests_truth, requests_measured, body_truth_p50, body_measured_p50, header: Lat)`를 테스트 파일 안에 두고(나머지 통계는 같은 값으로 채운다) 아래를 단언한다.

```rust
#[test]
fn order_rotates_by_position() {
    use ToolKind::*;
    assert_eq!(order_for(0, &ALL_TOOLS), [Handicap, K6]);
    assert_eq!(order_for(1, &ALL_TOOLS), [K6, Handicap]);
    assert_eq!(order_for(2, &ALL_TOOLS), [Handicap, K6]);
    assert_eq!(order_for(4, &ALL_TOOLS), [Handicap, K6]);
}

#[test]
fn version_is_first_dotted_triple() {
    assert_eq!(first_version(b"k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)").as_deref(), Some("2.4.0"));
    assert_eq!(first_version(b"no digits here"), None);
    assert_eq!(first_version(b"1.2 then 3.4.5"), Some("3.4.5".into()));
    let mut far = vec![b' '; 4096]; far.extend_from_slice(b"9.9.9");
    assert_eq!(first_version(&far), None);
}

#[test]
fn count_mark_is_strict() {            // 정답 100 / H 103(차이 3) / k6 102(차이 2) → true
    // H 102 / k6 102 → false(같으면 표시하지 않는다) · H 100 / k6 100 → false
}

#[test]
fn latency_mark_has_margin() {         // 정답 p50 20,000µs → 여유 = 20 + 1 = 21
    // k6 차이 +100: H 차이 +121 → false(딱 여유), H 차이 +122 → true, H 차이 −122 → true(절댓값)
}

#[test]
fn mark_is_none_when_it_cannot_be_compared() {
    // complete=false → 모든 줄 None · sides가 Handicap뿐 → None
    // Handicap body = NotApplicable → 본문까지 줄 None, 요청 수 줄은 Some
    // k6 body·header = NotApplicable → 응답 시간 줄 None
}

#[test]
fn status_rows_only_when_something_is_nonzero() {
    // 정답·값 모두 200만 있는 두 side → 「상태 코드 200」 줄만, 404·500·응답 없음·그 밖 줄 없음
    // k6 값에만 그 밖 1 → 「그 밖의 상태 코드」 줄이 생기고 Handicap 칸은 Value{0,0}
}

#[test]
fn rows_are_in_the_fixed_order_with_fixed_labels() {
    // 모든 코드가 0이 아닌 두 side → 라벨 20개가 위 목록과 글자까지 같다. 칸은 [Handicap, K6] 순서.
}
```

주석으로 적은 단언은 구현자가 그 값 그대로 `assert_eq!`로 쓴다. `truth_of`의 테스트는 `CaseLog`를 손으로 만드는 기존 도우미가 `compare_test.rs`에 있다 — 그 파일 맨 위의 기록 만들기 도우미(`rec`류)를 읽고 같은 방식으로 기록 6개(200 넷[그중 하나 `first_on_conn`], 500 하나, 응답 전 끊김 하나, 418 하나는 따로)를 만들어 `requests`·`codes`·`error_responses`·`new_conn_requests`·`body.n`을 단언하고, 응답 머리를 쓴 기록이 없는 로그 → `Err(NO_ANSWER_REASON)`.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-verify --test tools_test` → 컴파일 오류.
- [ ] **Step 3: 구현** — 위 Interfaces대로. `first_version`은 바이트를 훑어 `숫자+ '.' 숫자+ '.' 숫자+`의 첫 무리를 찾는다(정규식 크레이트 없이).
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_test`, `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — 응답 시간 표시의 `>`를 `>=`로 바꿔 `latency_mark_has_margin`이, 건수 표시의 `>`를 `>=`로 바꿔 `count_mark_is_strict`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): 차례·줄·가장 큼 표시 (verify-tools A)`

---

### Task 3: Handicap의 값 묶음 — 리포트에서 `Values`

**Files:**
- Modify: `crates/verify/src/compare.rs`
- Test: `crates/verify/tests/tools_test.rs`

**Interfaces:**
- Consumes: `tools::{Values, Lat}`, `compare`의 기존 `stat_key`·`STATS`·`basis_step`·`non_null`·`num`.
- Produces:

```rust
pub const NO_REPORT_VALUE: &str = "리포트에 값이 없음";
/// 도구 견주기의 Handicap 열. 리포트에 있어야 할 값이 없으면 Err(NO_REPORT_VALUE).
pub fn handicap_tool_values(
    spec: &CaseSpec,
    reports: &BTreeMap<String, Value>,
    truth_error_responses: u64,
) -> Result<Values, &'static str>;
```

- 규칙(R9):
  - 읽을 리포트 = `spec.samples`에 `"all"`이 있으면 `reports["all"]`, 없으면 `reports[""]`. 없으면 Err.
  - `requests` = `summary.count`. `codes` = `status_distribution`의 열쇠를 `u16`으로 읽어 200·404·500·0은 제 칸에, 나머지 정수 열쇠는 `그 밖`에 더한다(정수가 아닌 열쇠는 더하지 않는다). `status_distribution`이 객체가 아니면 Err.
  - `"all"`이 없는 시험에서 `truth_error_responses > 0`이면 `body`·`header` 모두 `Lat::NotApplicable`.
  - 그 밖에는 `body` = `summary.stats`의 `STATS` 순서 일곱(열쇠는 `stat_key`), `header` = `basis_step(report)`의 `header`의 같은 일곱. 하나라도 없거나 수가 아니거나 유한하지 않거나 음수면 Err.
  - 기존 맞대기(`latency_items`)가 읽는 자리와 같은 자리다 — 새 읽기 길을 만들지 말고 같은 도우미를 부른다.

- [ ] **Step 1: 실패하는 테스트** — `tools_test.rs`. 리포트 JSON을 손으로 만든다. 기존 `compare_test.rs`의 리포트 만들기 도우미가 쓰는 꼴(`summary.count`·`summary.stats`·`status_distribution`·`latency_basis.steps[0].header`·`latency_basis.selected = "body"`)을 그대로 따른다 — 그 파일에서 `"latency_basis"`를 grep해 꼴을 확인하고 쓴다. `basis_step`은 줄을 자리(`steps[0]`)가 아니라 `step_id == cases::STEP_ID`로 찾으므로 손으로 만든 리포트의 그 줄에 `step_id`를 넣는다.

```rust
#[test] fn handicap_values_read_all_sample_when_case_has_it() { /* errors 시험: reports에 ""·"all" 둘 → "all"의 수를 읽는다 */ }
#[test] fn handicap_values_fold_other_codes() { /* dist {"200":7,"404":1,"418":2,"503":3,"abc":9} → codes [7,1,0,0,5] */ }
#[test] fn handicap_latency_is_not_applicable_when_default_sample_case_saw_errors() { /* fixed 시험 + truth_error_responses=1 → body·header NotApplicable, requests는 값 */ }
#[test] fn handicap_values_missing_stat_is_err() { /* summary.stats.p99 빼기 → Err(NO_REPORT_VALUE) · header 블록 null → Err · stats.p50 = -1 → Err */ }
```

- [ ] **Step 2: 실패 확인** → 컴파일 오류.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`, clippy.
- [ ] **Step 5: 커밋** — `feat(verify-tools): 리포트에서 Handicap 열의 값 (verify-tools A)`

---

### Task 4: `tools_k6.rs` — 부하 조건·스크립트·결과 읽기

**Files:**
- Create: `crates/verify/src/tools_k6.rs`, `crates/verify/tests/tools_k6_test.rs`, `crates/verify/tests/fixtures/tools/`(아래 다섯 파일)
- Modify: `crates/verify/src/lib.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load { Vus { vus: u32, secs: u64 }, Rate { rps: u32, slots: u32, secs: u64 } }
/// 시험의 run 설정에서 부하 조건. `vus`+`duration_seconds` 또는 `target_rps`+`max_in_flight`+`duration_seconds`
/// 꼴이 아니면 None(곡선·계단은 이 판에 없다).
pub fn load_of(profile: &Value) -> Option<Load>;
pub const SCRIPT_NAME: &str = "script.js";
pub const SUMMARY_NAME: &str = "summary.json";
pub const K6_ARGS: [&str; 5] = ["run", "--quiet", "--no-color", "--no-usage-report", SCRIPT_NAME];
pub fn script(addr: SocketAddr, case_key: &str, load: Load) -> String;
pub const UNREADABLE: &str = "결과를 읽지 못함";
/// k6 `handleSummary` JSON → 값 묶음(응답 시간은 µs로). 읽지 못하면 Err(UNREADABLE).
pub fn parse_summary(bytes: &[u8]) -> Result<Values, &'static str>;
```

- 스크립트(글자 그대로 — `{…}`만 채운다. `{SCENARIO}`는 아래 둘 가운데 하나):

```js
import http from 'k6/http';
import { Counter } from 'k6/metrics';
const st200 = new Counter('st_200');
const st404 = new Counter('st_404');
const st500 = new Counter('st_500');
const st0 = new Counter('st_0');
const stOther = new Counter('st_other');
export const options = {
  scenarios: { main: {SCENARIO} },
  summaryTrendStats: ['min', 'avg', 'med', 'p(90)', 'p(95)', 'p(99)', 'max', 'count'],
};
export default function () {
  const r = http.get('http://{ADDR}/t/{CASE_KEY}', { redirects: 0 });
  if (r.status === 200) st200.add(1);
  else if (r.status === 404) st404.add(1);
  else if (r.status === 500) st500.add(1);
  else if (r.status === 0) st0.add(1);
  else stOther.add(1);
}
export function handleSummary(data) {
  return { 'summary.json': JSON.stringify(data) };
}
```

  - `Vus` → `{ executor: 'constant-vus', vus: {vus}, duration: '{secs}s' }`
  - `Rate` → `{ executor: 'constant-arrival-rate', rate: {rps}, timeUnit: '1s', duration: '{secs}s', preAllocatedVUs: {slots}, maxVUs: {slots} }`
  - `case_key`는 `[A-Za-z0-9_-]`만 받는다 — 다른 글자가 있으면 `script`는 `panic!`하지 말고 `debug_assert!` 뒤 그 글자를 `_`로 바꾼다(값은 모두 이 크레이트가 만든 것이다, R8).
- `parse_summary` 규칙(R9·R10·R22, T2·T10):
  - `bytes.len() > MAX_BODY`면 Err. JSON이 아니거나 `metrics`가 객체가 아니면 Err.
  - `requests` = `metrics.http_reqs.values.count`. `codes` = `st_200`·`st_404`·`st_500`·`st_0`·`st_other`의 `values.count` — **열쇠가 없으면 0**, 있는데 수가 아니면 Err.
  - `body` = `metrics.http_req_duration.values`의 `min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max`, `header` = `metrics.http_req_waiting.values`의 같은 일곱. 값은 `(ms × 1000.0).round()`.
  - 있어야 할 값이 없거나 `null`이거나 유한하지 않거나 음수면 Err.
  - **`st_0`이 1 이상이면 `body`·`header` 모두 `Lat::NotApplicable`**(그 값들을 읽어 검사는 하되 싣지 않는다).

- [ ] **Step 1: 표본 파일 싣기** — `docs/superpowers/specs/2026-12-10-verify-tools-probe/out/`의 `k6-slow.json`·`k6-rate.json`·`k6-err.json`·`k6-closed.json`·`k6-version.txt`를 `crates/verify/tests/fixtures/tools/`로 복사한다(같은 이름). `grep -l '/Users\|/private\|/home' crates/verify/tests/fixtures/tools/*`의 출력이 비어 있어야 한다.

- [ ] **Step 2: 실패하는 테스트** — `tools_k6_test.rs`(표본은 `include_bytes!`).

```rust
#[test]
fn slow_summary_values() {
    let v = parse_summary(include_bytes!("fixtures/tools/k6-slow.json")).unwrap();
    assert_eq!(v.requests, 12.0);
    assert_eq!(v.codes, [12.0, 0.0, 0.0, 0.0, 0.0]);
    let Lat::Stats(b) = v.body else { panic!() };
    assert_eq!((b[0], b[3], b[4], b[6]), (342_916.0, 346_932.0, 347_085.0, 347_206.0)); // 최소·p90·p95·최대
    let Lat::Stats(h) = v.header else { panic!() };
    assert_eq!((h[0], h[3], h[6]), (12_078.0, 12_476.0, 12_545.0));
}
#[test]
fn missing_counter_is_zero() {
    let v = parse_summary(include_bytes!("fixtures/tools/k6-err.json")).unwrap();
    assert_eq!(v.requests, 63_109.0);
    assert_eq!(v.codes, [0.0, 0.0, 63_109.0, 0.0, 0.0]);
}
#[test]
fn no_response_run_has_no_latency() {
    let v = parse_summary(include_bytes!("fixtures/tools/k6-closed.json")).unwrap();
    assert_eq!(v.codes, [0.0, 0.0, 0.0, 69_362.0, 0.0]);
    assert_eq!((v.body, v.header), (Lat::NotApplicable, Lat::NotApplicable));
}
#[test]
fn broken_summaries_are_unreadable() {
    // 아래마다 Err(UNREADABLE): b"" · b"{" · b"[]" · {"metrics":[]} ·
    // k6-slow.json에서 http_reqs를 뺀 것 · http_req_duration.values.max를 뺀 것 · 그 값을 null로 · -1로 ·
    // "p(99)"를 1e400(= 유한하지 않음으로 읽히거나 읽기 오류)으로 · st_200.values.count를 "12"(글자)로 ·
    // MAX_BODY + 1 바이트의 공백
}
#[test]
fn version_fixture_reads_as_2_4_0() {
    assert_eq!(first_version(include_bytes!("fixtures/tools/k6-version.txt")).as_deref(), Some("2.4.0"));
}
#[test]
fn load_of_reads_the_five_cases() {
    let loads: Vec<_> = suite(Suite::Tools).iter().map(|c| load_of(&c.profile)).collect();
    assert_eq!(loads, [
        Some(Load::Vus { vus: 20, secs: 30 }), Some(Load::Vus { vus: 20, secs: 30 }),
        Some(Load::Vus { vus: 10, secs: 30 }), Some(Load::Rate { rps: 200, slots: 20, secs: 30 }),
        Some(Load::Vus { vus: 20, secs: 20 }),
    ]);
    assert_eq!(load_of(&json!({"vus": 5, "duration_seconds": 3, "vu_stages": []})), None);
}
#[test]
fn script_text_for_both_loads() {
    let addr: SocketAddr = "127.0.0.1:4567".parse().unwrap();
    let s = script(addr, "fixed-k6", Load::Vus { vus: 20, secs: 30 });
    assert!(s.contains("main: { executor: 'constant-vus', vus: 20, duration: '30s' }"), "{s}");
    assert!(s.contains("http.get('http://127.0.0.1:4567/t/fixed-k6', { redirects: 0 })"), "{s}");
    assert!(s.contains("return { 'summary.json': JSON.stringify(data) };"), "{s}");
    assert!(!s.contains("discardResponseBodies"));
    let r = script(addr, "arrival-k6", Load::Rate { rps: 200, slots: 20, secs: 30 });
    assert!(r.contains("main: { executor: 'constant-arrival-rate', rate: 200, timeUnit: '1s', duration: '30s', preAllocatedVUs: 20, maxVUs: 20 }"), "{r}");
}
```

  깨진 표본은 `serde_json::Value`로 읽어 고친 뒤 다시 바이트로 만든다.

- [ ] **Step 3: 실패 확인** → 컴파일 오류.
- [ ] **Step 4: 구현.** `load_of`는 `vu_stages`·`stages`·`ramp_up_seconds`·`ramp_down_seconds` 열쇠가 하나라도 있으면 None.
- [ ] **Step 5: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_k6_test`, clippy.
- [ ] **Step 6: 되돌려 확인** — 「열쇠가 없으면 0」을 Err로 바꿔 `missing_counter_is_zero`가, `st_0` 갈래를 빼 `no_response_run_has_no_latency`가 실패하는지 보고 원복.
- [ ] **Step 7: 커밋** — `feat(verify-tools): k6 스크립트와 결과 읽기 (verify-tools A)`

---

### Task 5: `tools_proc.rs` — 프로세스를 묶음째 띄우고 끝내기

**Files:**
- Create: `crates/verify/src/tools_proc.rs`, `crates/verify/tests/tools_proc_test.rs`
- Modify: `crates/verify/src/lib.rs`

**Interfaces:**
- Produces:

```rust
/// 판이 끝나거나 끊기면 지워지는 임시 폴더(0700).
pub struct ScratchDir(PathBuf);
impl ScratchDir {
    pub fn create() -> std::io::Result<ScratchDir>;   // create_private_dir(temp_dir(), "handicap-verify-tools-<pid>-<nanos>")
    pub fn path(&self) -> &Path;
}
impl Drop for ScratchDir { /* remove_dir_all */ }

#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),        // 끝남(신호로 끝났으면 Code(-1))
    TimedOut,         // 시간을 넘겨 끝냄, 끝난 것을 확인함
    KillFailed,       // 끝내려 했으나 끝났는지 확인하지 못함
    SpawnFailed,      // 띄우지 못함
}
pub struct Finished { pub exit: Exit, pub stdout: Vec<u8> }   // stdout은 앞 `keep_stdout` 바이트만

/// `program args…`를 `cwd`에서 띄우고 `limit` 안에 끝나기를 기다린다.
/// 표준 입력은 닫고, 표준 오류는 버리고, 표준 출력은 앞 `keep_stdout` 바이트만 남기고 나머지는 읽어 버린다.
/// 환경 변수는 `env_clear()` 뒤 `kept_env(std::env::vars_os(), drop_env_prefixes)`.
pub struct Launch<'a> {
    pub program: &'a Path, pub args: &'a [&'a str], pub cwd: &'a Path, pub limit: Duration, pub keep_stdout: usize,
    /// 이 글자로 시작하는 이름의 환경 변수는 물려주지 않는다(k6: `["K6_"]`).
    pub drop_env_prefixes: &'a [&'a str],
    /// 정상으로 끝난 뒤에도 묶음에 끝내기를 보낸다(자식을 따로 띄우는 도구용 — k6는 거짓, 조각 B의 JMeter는 참).
    pub kill_leftovers: bool,
}
pub async fn run_bounded(l: Launch<'_>) -> Finished;
/// 물려줄 환경 변수(이름이 `drop_prefixes`의 어느 것으로 시작하면 뺀다, 대소문자를 가린다).
pub fn kept_env(vars: impl Iterator<Item = (OsString, OsString)>, drop_prefixes: &[&str]) -> Vec<(OsString, OsString)>;
```

- 띄우는 법: `tokio::process::Command`, 유닉스에서는 `process_group(0)`(자기 묶음). 띄운 직후 **묶음을 끝내는 지킴이**(`struct GroupGuard { pgid: Option<i32> }`, `Drop`에서 `/bin/kill -KILL -- -<pgid>`를 `std::process::Command`로 띄우고 `wait`)를 만든다 — `run_bounded`의 future가 버려져도(Ctrl-C의 `select!`) `Drop`이 돈다. 지킴이가 끝내기를 보내는 때: 자식이 아직 거둬지지 않았을 때(시간 넘김·future가 버려짐)는 늘, 자식이 정상으로 끝나 거둬진 뒤에는 `kill_leftovers`가 참일 때만. 묶음의 맏이가 거둬진 뒤에는 묶음에 남은 프로세스가 없으면 그 번호가 다른 묶음에 다시 쓰일 수 있어서다(틈은 ms지만 남의 프로세스를 끝내게 된다) — 이 남는 위험(`kill_leftovers`가 참이고 남은 자식이 없을 때)은 Task 9에서 roadmap §B에 적는다. 이미 없는 묶음에 보낸 `kill`의 실패는 무시한다.
- 시간 넘김: 묶음에 끝내기를 보낸 뒤 자식을 5초까지 `wait` — 끝나면 `TimedOut`, 아니면 `KillFailed`.
- Windows(`#[cfg(not(unix))]`): `kill_on_drop(true)`와 `child.kill()`만 쓴다(자식의 자식은 남을 수 있다 — 주석이 아니라 spec §5에 적혀 있다).
- `kill`의 `--`와 음수 묶음 번호 꼴이 macOS·Linux `/bin/kill`에서 듣는지는 Step 1의 테스트가 본다. 안 들으면 `sh -c 'kill -KILL -- -"$1"' sh <pgid>`로 바꾼다(셸 내장 `kill`).

- [ ] **Step 1: 실패하는 테스트** — `tools_proc_test.rs`, 파일 전체 `#![cfg(unix)]`. 가짜 도구는 테스트가 `ScratchDir`에 쓰는 `sh` 스크립트(0700)다. 「프로세스가 끝났는가」는 `ps -o stat= -p <pid>`로 본다 — 출력이 비었거나 `Z`로 시작하면(끝났지만 아직 거둬지지 않음) 끝난 것이다(`kill -0`은 그런 프로세스에도 성공한다). pid는 가짜 도구가 `echo $$ > pid`·`echo $! > child.pid`로 남긴다. `Launch`의 나머지 칸은 따로 적지 않으면 `drop_env_prefixes: &[]`, `kill_leftovers: false`다.

```rust
#[tokio::test] async fn exit_code_and_stdout_head() { /* `echo hello; exit 3` → Exit::Code(3), stdout == b"hello\n" */ }
#[tokio::test] async fn stdout_is_capped_but_drained() { /* `yes | head -c 3000000` + keep_stdout 16 → 끝나고(막히지 않음) stdout.len() == 16 */ }
#[tokio::test] async fn stderr_is_discarded_without_blocking() { /* 표준 오류로 3MB → Exit::Code(0) */ }
#[tokio::test] async fn timeout_kills_the_whole_group() {
    // 스크립트: `sleep 300 & echo $! > child.pid; echo $$ > pid; wait` · limit 1초
    // → Exit::TimedOut, 2초 안에 pid·child.pid 둘 다 끝남
}
#[tokio::test] async fn drop_kills_group() {
    // 같은 스크립트 · limit 300초 · `tokio::time::timeout(1초, run_bounded(...))`로 future를 버린다
    // → 2초 안에 pid·child.pid 둘 다 끝남
}
#[tokio::test] async fn leftover_child_is_killed_after_normal_exit() {
    // 스크립트: `sleep 300 & echo $! > child.pid; exit 0` · kill_leftovers 참 → Exit::Code(0), 2초 안에 child.pid 끝남
    // kill_leftovers 거짓이면 child.pid가 살아 있다(테스트가 끝에 직접 끝낸다)
}
#[test] fn kept_env_drops_by_prefix() { /* [("K6_VUS","9"),("K6_OUT","x"),("PLAIN_X","1"),("k6_lower","2")] + ["K6_"] → PLAIN_X·k6_lower만 */ }
#[tokio::test] async fn dropped_env_does_not_reach_the_tool() { /* 가짜 `/usr/bin/env > env.txt` · drop_env_prefixes ["PATH"] → env.txt에 `PATH=`로 시작하는 줄이 없다 */ }
#[tokio::test] async fn missing_program_is_spawn_failed() { /* 없는 경로 → Exit::SpawnFailed */ }
#[test] fn scratch_dir_is_removed_on_drop() { /* create → 파일 하나 쓰기 → drop → 폴더 없음 · 모드 0700 */ }
```

- [ ] **Step 2: 실패 확인** → 컴파일 오류.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_proc_test`를 **세 번** 돌려 세 번 모두 통과(프로세스·시간에 기대는 테스트다). clippy. `cargo check -p handicap-verify --target x86_64-pc-windows-msvc`는 이 맥에 그 타깃이 없으면 건너뛰고 그 사실을 보고에 적는다(CI가 본다).
- [ ] **Step 5: 되돌려 확인** — `process_group(0)`을 빼고(= 직접 띄운 자식만 끝냄) `timeout_kills_the_whole_group`이 `child.pid`에서 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): 도구 프로세스를 묶음째 띄우고 끝내기 (verify-tools A)`

---

### Task 6: `tools_run.rs` — 판 번호 묻기, k6로 시험 하나 돌리기

**Files:**
- Create: `crates/verify/src/tools_run.rs`, `crates/verify/tests/tools_run_test.rs`
- Modify: `crates/verify/src/lib.rs`, `crates/verify/src/driver.rs`(`SETTLE_SLEEP`·`SETTLE_WITHIN`·`RUN_EXTRA_SECS`를 `pub(crate)`로)

**Interfaces:**
- Consumes: Task 2 `ToolKind`·`Truth`·`truth_of`·`Side`·`first_version`·`NO_ANSWER_REASON`; Task 4 `load_of`·`script`·`K6_ARGS`·`SCRIPT_NAME`·`SUMMARY_NAME`·`parse_summary`·`UNREADABLE`; Task 5 `run_bounded`·`Launch`·`Exit`·`ScratchDir`; `seconds::request_span`; `server::TruthServer`; `wake::WakeProbe`.
- Produces:

```rust
pub struct ToolBin { pub kind: ToolKind, pub path: PathBuf, pub version: String }

pub const NOT_FOUND: &str = "PATH에서 찾지 못함";
pub const NOT_RUNNABLE: &str = "띄우지 못함";
pub const NO_VERSION: &str = "판 번호를 읽지 못함";
/// 판 번호를 물어 쓸 수 있는지 본다(R4): `<path> version`이 30초 안에 종료 코드 0, 출력 앞 4,096바이트에서 `first_version`.
/// `path`가 None이면 이름 `k6`로 띄운다(운영체제가 PATH에서 찾는다). 띄우지 못하면 `path`가 None일 때 Err(NOT_FOUND),
/// Some일 때 Err(NOT_RUNNABLE). 그 밖은 Err(NO_VERSION). `path`는 절대 경로여야 한다(부른 쪽이 `canonicalize`한다 —
/// 작업 폴더를 임시 폴더로 바꿔 띄우므로 상대 경로는 다른 파일을 가리킨다). 이때도 `K6_` 환경 변수는 뺀다.
pub async fn probe_k6(path: Option<&Path>, cwd: &Path) -> Result<ToolBin, &'static str>;

pub enum RunState { Ran, Failed(String), Skipped(String) }
pub struct ToolRun {
    pub kind: ToolKind,
    pub state: RunState,
    pub requests: u64,            // 그 도구의 등록에 남은 기록 수(실패해도 센 만큼)
    pub new_conn_requests: u64,
    pub wake: Option<WakeDelay>,
    /// 멈춤 — 그 도구의 요청 구간으로 번호를 매긴 것(`StallLog::numbered(limit, seconds::request_span(&log))`).
    /// 벽시계 초가 든 `StallLog`는 `run_k6_case` 밖으로 내보내지 않는다.
    pub stalls: Option<Stalls>,
    /// 끝까지 돌았을 때만 Some.
    pub side: Option<Side>,
    pub log: Option<CaseLog>,     // keep_records일 때만
    /// 부하가 아직 돌고 있을 수 있다(R15) — 뒤를 모두 돌리지 않는다.
    pub may_still_run: bool,
}
pub const LOAD_UNSUPPORTED: &str = "이 시험의 부하 조건을 k6로 옮길 수 없음";
pub const TIMED_OUT: &str = "정한 시간 안에 끝나지 않아 끝냄";
pub const KILL_FAILED: &str = "끝내지 못함";
pub const SPAWN_FAILED: &str = "띄우지 못함";
pub const UNSETTLED: &str = "정답 기록이 정착하지 않음";
pub fn exit_reason(code: i32) -> String;   // format!("종료 코드 {code}")

/// k6로 시험 하나를 돌린다. `limit` = 프로세스를 기다릴 시간.
pub async fn run_k6_case(
    server: &TruthServer, bin: &ToolBin, spec: &CaseSpec, scratch: &ScratchDir,
    limit: Duration, os: &str, keep_records: bool,
) -> ToolRun;
```

- `run_k6_case`의 순서:
  1. `load_of(&spec.profile)`가 None → `Failed(LOAD_UNSUPPORTED)`.
  2. `key = ToolKind::K6.case_key(spec.id)`; `server.register(&key, spec.behavior.clone())`.
  3. `scratch.path()/<key>/` 폴더를 만들고(이미 있으면 지우고 다시) `script.js`를 쓴다.
  4. `WakeProbe::start(stall_limit_us(os))` → `run_bounded(Launch { program: &bin.path, args: &K6_ARGS, cwd: 그 폴더, limit, keep_stdout: 0, drop_env_prefixes: &["K6_"], kill_leftovers: false })` → `probe.finish()`.
  5. `tokio::time::sleep(SETTLE_SLEEP)` → `server.take_settled(&key, SETTLE_WITHIN)`.
  6. 판정(위에서부터 처음 맞는 것):
     - `Exit::KillFailed` → `Failed(KILL_FAILED)`, `may_still_run = true`.
     - `unsettled > 0` → `Failed(UNSETTLED)`, `may_still_run = true`. (프로세스가 정상으로 끝났어도 같다 — 정답 서버에 진행 중인 요청이 남아 있으면 부하가 끝났다고 말할 수 없다. spec R15.)
     - `Exit::SpawnFailed` → `Failed(SPAWN_FAILED)`.
     - `Exit::TimedOut` → `Failed(TIMED_OUT)`.
     - `Exit::Code(c)`, `c != 0` → `Failed(exit_reason(c))`.
     - `log.overflowed` → `Failed("정답 서버 기록 상한 초과")`.
     - `summary.json`을 읽는다: 파일 크기를 먼저 보고(`metadata().len() > MAX_BODY` → `UNREADABLE`) 읽어 `parse_summary` → Err면 `Failed(UNREADABLE)`.
     - `truth_of(&log)` → Err면 `Failed(NO_ANSWER_REASON)`.
     - 그 밖 → `Ran`, `side = Some(Side { tool: K6, truth, values })`.
  7. `requests`·`new_conn_requests`는 어느 갈래든 `log`에서 센다.

- [ ] **Step 1: 실패하는 테스트** — `tools_run_test.rs`, `#![cfg(unix)]`. 테스트마다 `TruthServer::start()`와 `ScratchDir`를 만들고, 가짜 k6(`sh` 스크립트)를 `ToolBin { kind: K6, path, version: "0.0.0" }`로 준다. 가짜 k6는 작업 폴더(= `<scratch>/<key>/`)에서 돌므로 `summary.json`을 상대 경로로 쓴다. 시험은 `suite(Suite::Tools)`의 `fixed`(20ms 고정 응답)를 쓴다.

```rust
const SUMMARY_3: &str = /* requests 3, st_200 3, duration·waiting 일곱 값이 모두 20.0(ms)인 최소 JSON */;

/// 가짜 도구가 도는 동안 정답 서버의 `<id>-k6`로 요청 n개를 보낸다(연결 하나, 차례로).
async fn send(server: &TruthServer, key: &str, n: usize);

#[tokio::test] async fn ran_builds_a_side() {
    // 가짜: `while [ ! -e go ]; do sleep 0.05; done; cat > summary.json <<EOF … EOF` · 테스트는 send(&server, "fixed-k6", 3)이 끝난 뒤
    // <scratch>/fixed-k6/go 파일을 만든다(고정 시간에 기대지 않는다)
    // → state Ran, requests 3, new_conn_requests 1, side.truth.requests 3, side.values.requests 3.0,
    //   side.truth.body.p50_us가 20_000 이상 60_000 미만, wake는 Some
}
#[tokio::test] async fn nonzero_exit_is_failed_with_code_only() {
    // 가짜: `echo /secret/path >&2; echo /secret/path; exit 7` → Failed("종료 코드 7"), 사유에 "secret" 없음, may_still_run false
}
#[tokio::test] async fn timeout_is_failed_and_continues() {
    // 가짜: `sleep 300` · limit 1초 → Failed(TIMED_OUT), may_still_run false
}
#[tokio::test] async fn unreadable_summary_is_failed() {
    // 가짜: `echo '{' > summary.json` + 요청 3 → Failed(UNREADABLE) · summary.json을 안 쓰는 가짜도 같다
}
#[tokio::test] async fn no_requests_is_no_answer() {
    // 가짜: 올바른 summary.json을 쓰지만 테스트가 요청을 보내지 않음 → Failed(NO_ANSWER_REASON), requests 0
}
#[tokio::test] async fn unsettled_records_stop_everything_after() {
    // spec = fixed의 behavior만 8초 지연으로 바꾼 것(아래 글) · 가짜: `exit 0` · 테스트가 요청 하나를 보내고 응답을 기다리지 않음
    // → Failed(UNSETTLED), may_still_run true
}
#[tokio::test] async fn probe_reads_version_or_says_why() {
    // 가짜 `echo "k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)"` → Ok(version "2.4.0")
    // 가짜 `echo hello` → Err(NO_VERSION) · 가짜 `exit 1` → Err(NO_VERSION) · 없는 절대 경로 → Err(NOT_RUNNABLE)
}
#[tokio::test] async fn script_file_is_written_where_the_tool_runs() {
    // 가짜: `cp script.js seen.js; exit 1` → <scratch>/fixed-k6/seen.js가 `script(addr, "fixed-k6", Vus{20,30})`와 같다
}
```

  `unsettled_records_stop_everything_after`에 대하여: 정답 서버의 `in_flight`는 요청을 다 읽은 뒤부터 응답을 끝낼 때까지 센다. 「정착하지 않음」은 응답이 `SETTLE_SLEEP + SETTLE_WITHIN`(5.5초)보다 오래 걸려야 난다. `run_k6_case`가 등록을 덮으므로 테스트는 `spec`을 바꿔 준다: `suite(Suite::Tools)`에서 꺼낸 `fixed`의 `behavior` 칸을 8초 지연 동작으로 바꾼다(`CaseSpec`은 `Clone`이 아니지만 칸은 `pub`이다). 이 테스트는 6초쯤 걸린다.

- [ ] **Step 2: 실패 확인** → 컴파일 오류.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_run_test` 세 번, clippy.
- [ ] **Step 5: 되돌려 확인** — 판정 순서에서 `unsettled` 갈래를 빼 `unsettled_records_stop_everything_after`가, 종료 코드 갈래를 결과 읽기 뒤로 옮겨 `nonzero_exit_is_failed_with_code_only`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): k6로 시험 하나 돌리기 (verify-tools A)`

---

### Task 7: 판에 끼우기 — `driver.rs`·`main.rs`

**Files:**
- Modify: `crates/verify/src/driver.rs`, `crates/verify/src/main.rs`
- Test: `crates/verify/tests/tools_run_test.rs`(순수 함수), `crates/verify/tests/cli_test.rs`

**Interfaces:**
- Consumes: Task 2·3·6의 것. 멈춤 번호 매기기는 지금 루프가 Handicap에 쓰는 것(`stall_log.numbered(limit, request_span(&log))`)과 같다.
- Produces:

```rust
// driver.rs
pub enum ToolPlan { Use(ToolBin), Skip(&'static str) }       // 판 전체에서 그 도구를 돌리는가
pub struct ToolStatus { pub kind: ToolKind, pub version: Option<String>, pub skipped: Option<&'static str> }
pub struct CaseTools { pub order: Vec<ToolKind>, pub runs: Vec<ToolRun>, pub rows: Vec<ToolRow> }
// Bounds에 더한다:      pub tools: Option<Vec<(ToolKind, ToolPlan)>>   // None = 도구 견주기 판이 아님. Handicap은 넣지 않는다.
// CaseResult에 더한다:  pub tools: Option<CaseTools>
// SuiteResult에 더한다: pub tools: Vec<ToolStatus>               // 도구 견주기 판이 아니면 빈 벡터

pub const TOOL_HALTED: &str = "앞에서 돈 것이 끝났는지 알 수 없어 돌리지 않음";
/// Handicap의 그 시험을 도구 견주기의 한 실행으로(순수 함수 — 테스트가 직접 부른다).
/// `outcome`이 `Compared`면 `truth_of` + `handicap_tool_values`로 `Side`를 만들고, 어느 쪽이든 Err면 `Failed(그 사유)`.
/// `ExecFailed(m)` → `Failed(m)` — 다만 `m`이 「돌리지 않음」 사유 상수(`HALTED_REASON`·`NOT_REACHED_REASON`·
/// `SETTING_DIRTY_REASON`·`TOOL_HALTED`) 가운데 하나면 `Skipped(m)`이다(기존 루프는 이 넷을 `ExecFailed`로 낸다 —
/// 기존 `CaseOutcome`은 그대로 둔다, R12). `Skipped(m)` → `Skipped(m)`. `requests`·`new_conn_requests`는 어느 갈래든 `log`에서 센다.
pub fn handicap_run(
    spec: &CaseSpec, outcome: &CaseOutcome, log: &CaseLog, reports: &BTreeMap<String, Value>,
    wake: Option<WakeDelay>, stalls: Option<Stalls>,
) -> ToolRun;
/// 시험 하나의 실행들에서 줄을 만든다(순수 함수). `runs`는 돌리기로 한 도구 전부(Handicap 포함), 순서 무관.
pub fn case_tools(order: Vec<ToolKind>, runs: Vec<ToolRun>) -> CaseTools;
```

- `run_suite_with`의 바뀌는 점. **`bounds.tools`가 None이면 지금과 같은 길이다** — 아래는 모두 `bounds.tools`가 Some일 때만 돈다.
  - 판 처음에 `ScratchDir::create()` 하나(판이 끝나거나 future가 버려지면 지워진다). 못 만들면 `anyhow::bail!`.
  - `--only`로 거르기 **전에** 시험마다의 자리(`position`)를 적어 둔다(R5).
  - 시험마다 `order = order_for(position, &ALL_TOOLS)`에서 `ToolPlan::Skip`인 도구를 뺀 차례. 목록을 돌린 것이므로 **Handicap 앞의 도구들과 뒤의 도구들이 저마다 한 무리**다(도구가 셋이 돼도 같다). 루프의 본문은 이렇게 된다:
    1. **앞 무리** — 루프 본문 맨 위에서 차례대로 `run_k6_case(&server, bin, &spec, &scratch, Duration::from_secs(spec.duration_secs + RUN_EXTRA_SECS), os, keep_records)`.
    2. **Handicap 덩어리** — 지금의 본문(precheck·`execute`·비교·`cases.push`)을 그대로 둔다. 더하는 것은 하나뿐이다: `cases.push` 바로 앞, `log`·`reports`가 `CaseResult`로 옮겨지기 전에 `handicap_run(&spec, &outcome, &log, &reports, wake.clone(), stalls.clone())`을 불러 지역 변수에 둔다(`WakeDelay`·`Stalls`에 `Clone`이 없으면 단다).
    3. **뒤 무리** — `cases.push` 뒤에 차례대로 `run_k6_case`.
    4. `cases.last_mut()`의 `tools = Some(case_tools(order, runs))`.
  - **멈춤(R15)**: 새 지역 변수 `tool_halted: bool`.
    - `ToolRun::may_still_run`이면 켠다. Handicap 덩어리가 기존 `halted`를 켰으면 이것도 켠다.
    - 켜진 뒤 도구(k6)는 그 시험의 남은 것과 뒤 시험의 모든 것이 `Skipped(TOOL_HALTED)`다(`run_k6_case`를 부르지 않는다).
    - 켜진 뒤 Handicap의 시험은 돌리지 않는다. 사유는 원인을 따른다: 기존 `halted`가 원인이면 기존 `HALTED_REASON`, 도구가 원인이면 `TOOL_HALTED` — 기존 `if halted || not_reached` 갈래 앞에 `if tool_halted && !halted` 갈래를 하나 더해 `Failure { reason: TOOL_HALTED, still_running: false, run_id: None }`을 낸다(`halted`는 건드리지 않는다 — 「앞 시험의 run을 멈추지 못해」라는 글이 거짓이 된다).
    - 기존 `not_reached`는 Handicap만 막는다(k6는 계속 돈다).
  - `SuiteResult::tools` = `bounds.tools`의 도구마다 `ToolStatus`.
- `case_tools`의 규칙:
  - `runs`를 `ALL_TOOLS` 순서로 늘어놓는다.
  - `complete` = `runs`가 모두 `RunState::Ran`. `rows = build_rows(&끝까지 돈 sides, complete)`(`side`는 `ToolRun`에서 꺼낸다). 끝까지 돈 도구가 하나도 없으면 `rows`는 빈 벡터.
- `main.rs`:
  - `--suite tools`면 대상에 붙기·띄우기 **전에**: `--k6-bin`을 줬으면 `std::fs::canonicalize`(실패하면 아래 사용법 오류, 사유 `NOT_RUNNABLE`). 그 뒤 `ScratchDir` 하나를 만들어 그 안에서 `probe_k6(…)`:
    - `--k6-bin`을 줬는데 Err → `eprintln!("--k6-bin으로 준 k6를 쓸 수 없음: {사유}")` 뒤 `USAGE_EXIT`(경로를 찍지 않는다).
    - 안 줬는데 Err → `ToolPlan::Skip(사유)`.
  - `Bounds { tools: Some(vec![(ToolKind::K6, plan)]), .. }`.
  - 끊김: 지금의 `select!`는 Ctrl-C만 듣는다. 유닉스에서는 `SIGTERM`·`SIGHUP`(`tokio::signal::unix`)도 같은 갈래로 듣는다 — k6는 자기 묶음에 있어 검증 도구가 그 신호로 그냥 죽으면 `Drop`이 돌지 않아 k6가 남는다(R16). 세 신호 모두 지금의 「중단됨」 길(진행 중인 run 멈추기 → `drop(target)` → 종료 코드 130)을 탄다. `tokio::select!`의 갈래에는 `#[cfg]`를 붙일 수 없으므로 `async fn interrupted()`를 두고 본문을 `#[cfg(unix)]`(Ctrl-C·`SIGTERM`·`SIGHUP` 가운데 먼저 온 것)와 `#[cfg(not(unix))]`(Ctrl-C)로 가른다. `signal(...)`을 만들지 못하면(`Err`) 패닉하지 않고 그 신호만 빼고 듣는다. 이 변화는 모든 판에 걸린다(기존 판에서는 띄운 컨트롤러와 임시 폴더가 정리되는 쪽으로만 달라진다).
  - `--dump-requests`: 시험의 `tools`에 `log`가 있는 `ToolRun`마다 `requests-<id>-<도구 name>.csv`를 쓴다(R21; Handicap의 파일 이름은 그대로 `requests-<id>.csv`).

- [ ] **Step 1: 실패하는 테스트**
  - `tools_run_test.rs`에 `case_tools`의 테스트(리포트 JSON·기록은 Task 2·3의 테스트 도우미를 `tests/common/` 없이 이 파일에 다시 쓴다 — 통합 테스트는 파일마다 따로 빌드된다):

```rust
#[test] fn both_ran_gives_rows_with_marks() { /* handicap_run(Compared) + k6 Ran → rows 비어 있지 않음, 「요청 수」 줄의 handicap_largest가 Some */ }
#[test] fn k6_failed_keeps_handicap_rows_without_marks() { /* k6 Failed → runs 둘, rows의 칸은 Handicap 하나, 모든 handicap_largest None */ }
#[test] fn handicap_exec_failed_keeps_its_counts() { /* outcome ExecFailed("run이 failed로 끝남") + 기록 3건 → Handicap run Failed(그 글), requests 3, side None · k6 칸만 있는 rows, 표시 None */ }
#[test] fn handicap_skipped_is_skipped_not_failed() {
    // outcome Skipped("…") → RunState::Skipped
    // outcome ExecFailed(TOOL_HALTED)·ExecFailed(HALTED_REASON)·ExecFailed(NOT_REACHED_REASON)·ExecFailed(SETTING_DIRTY_REASON) → 넷 다 RunState::Skipped(그 글)
}
#[test] fn handicap_report_without_stats_is_failed_run() { /* Compared인데 reports의 summary.stats 빼기 → Failed(NO_REPORT_VALUE) */ }
#[test] fn k6_not_planned_is_absent_and_marks_are_none() { /* runs가 Handicap 하나 → rows는 Handicap 칸만, 표시 None(상대 없음) */ }
#[test] fn runs_are_listed_in_tool_order_whatever_the_run_order() { /* case_tools(order [K6, Handicap], runs [k6, handicap]) → runs[0].kind == Handicap, order는 준 그대로 */ }
```

  - `cli_test.rs`:

```rust
#[tokio::test]
async fn bad_k6_bin_is_usage_error_before_any_run() {
    // 스텁 컨트롤러 없이: --controller http://127.0.0.1:9 --suite tools --k6-bin /nonexistent/k6
    // → 종료 코드 2, stderr에 "--k6-bin으로 준 k6를 쓸 수 없음", stderr에 "/nonexistent" 없음
}
#[cfg(unix)]
#[tokio::test]
async fn relative_k6_bin_is_resolved_before_the_probe() {
    // 임시 폴더에 가짜 k6(`echo "k6 v9.9.9"`)를 두고, 그 폴더를 작업 폴더로 해 `--k6-bin ./k6 --suite tools --controller http://127.0.0.1:9`
    // → stderr에 "--k6-bin으로 준 k6를 쓸 수 없음"이 **없다**(그 뒤 닿지 않는 대상 때문에 종료 코드 2로 끝나는 것은 기존 동작)
}
```

- [ ] **Step 2: 실패 확인** → 컴파일 오류.
- [ ] **Step 3: 구현.** `CaseResult`·`SuiteResult`·`Bounds`를 만드는 기존 테스트 코드(`report_test.rs` 등의 구조체 리터럴)가 깨지면 새 칸에 `None`·빈 벡터를 넣는다 — **단언은 고치지 않는다**. 고쳐야 한 파일과 줄 수를 보고에 적는다.
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`(전체), `cargo nextest run -p handicap-controller --test measurement_truth_test`(짧은 판이 실제 컨트롤러로 그대로 도는지), clippy, `just verify-measurement-deps`.
- [ ] **Step 5: 커밋** — `feat(verify-tools): 판에 도구 차례를 끼우기 (verify-tools A)`

---

### Task 8: `raw.json`·터미널·종료 코드·보고서 글

**Files:**
- Modify: `crates/verify/src/report.rs`, `crates/verify/src/main.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 7의 `SuiteResult::tools`·`CaseResult::tools`.
- Produces:

```rust
pub fn tools_line(r: &SuiteResult) -> Option<String>;        // 도구 견주기 판이 아니면 None
pub fn largest_lines(r: &SuiteResult) -> Vec<String>;         // 「가장 큼」 줄 목록, 20줄 + 넘으면 나머지 수 한 줄
// all_pass: 기존 규칙 + 어느 시험이든 tools.runs에 Failed가 있으면 false. Skipped와 표시는 바꾸지 않는다.
```

- `raw.json`(R19) — 기존 열쇠는 그대로, 더하는 것:
  - 맨 위 `"tools"`: `[{ "name": "k6", "state": "ran"|"skipped", "version": "2.4.0"|null, "reason": null|"…" }]`. 도구 견주기 판이 아니면 열쇠 자체가 없다.
  - 시험마다 `"tools"`: `{ "order": ["k6","handicap"], "runs": [{ "name", "state": "ran"|"failed"|"skipped", "reason", "requests", "new_conn_requests", "wake_delay": 기존 `wake_delay`와 같은 꼴(멈춤은 `ToolRun::stalls`에서)|null }], "rows": [{ "label", "unit": 기존 `unit_name`의 글자(`raw.json`의 다른 줄과 같은 낱말), "handicap_largest": true|false|null, "cells": [{ "tool": "handicap", "state": "value"|"not_applicable", "truth", "measured", "diff" }] }] }`. `not_applicable`이면 세 수는 `null`.
- 터미널(R20):
  - `tools_line` = `도구 견주기: k6 2.4.0 · Handicap의 차이가 가장 큰 줄 3개 · 실행 실패 0건`. 「실행 실패 N건」 = 모든 시험의 `tools.runs` 가운데 `RunState::Failed`인 것의 수(Handicap 포함, `Skipped`는 세지 않는다). k6를 돌리지 않았으면 `k6 돌리지 않음(PATH에서 찾지 못함)`. 따진 줄(`handicap_largest`가 `Some`)이 하나도 없으면 가운데가 `Handicap의 차이가 가장 큰 줄: 견줄 수 없음`.
  - `largest_lines`의 한 줄 = `  fixed · 본문까지 p99 · Handicap +412µs · k6 +35µs`(차이는 기존 `fmt_diff`).
  - `main.rs`: `summary_line`·`stall_line` 뒤에 `tools_line`과 `largest_lines`를 찍는다.
- 보고서(R18a) — 도구 견주기 판일 때만:
  - 판 이름 「도구 견주기 판」(Task 1에서 됨).
  - 「이 결과만으로 판단할 수 없는 것」 문장에서 `, 다른 도구와의 나란한 비교`를 뺀다.
  - 그 문단 뒤에 한 줄: `도구 견주기의 값(도구마다의 정답·값·차이)은 이 보고서가 아니라 같은 폴더의 raw.json의 tools에 있다.` 그리고 `tools_line`과 같은 글 한 줄.
  - 다른 판의 보고서는 글자 하나 바뀌지 않는다.

- [ ] **Step 1: 실패하는 테스트** — `report_test.rs`. 그 파일의 `SuiteResult` 만들기 도우미를 읽고 같은 방식으로 도구 견주기 판 결과(시험 둘: 하나는 둘 다 `Ran`이고 「본문까지 p99」에 `Some(true)`, 하나는 k6 `Failed("종료 코드 7")`)를 만든다.

```rust
#[test] fn raw_json_tools_shape() { /* 위 꼴의 열쇠·값: order, runs[].state, rows[].handicap_largest(true·null), cells[].diff = measured − truth, not_applicable의 null 셋 */ }
#[test] fn raw_json_of_other_suites_has_no_tools_key() { /* Full 결과 → 맨 위·시험 어디에도 "tools" 없음 */ }
#[test] fn tools_line_variants() {
    // 둘 다 돎, 표시 1 → "도구 견주기: k6 2.4.0 · Handicap의 차이가 가장 큰 줄 1개 · 실행 실패 1건"
    // 거기에 Handicap run이 Failed인 시험 하나를 더하면 "실행 실패 2건", Handicap run이 Skipped인 시험을 더해도 수는 그대로
    // k6 Skip(NOT_FOUND) → "도구 견주기: k6 돌리지 않음(PATH에서 찾지 못함) · Handicap의 차이가 가장 큰 줄: 견줄 수 없음 · 실행 실패 0건"
    // Full 결과 → None
}
#[test] fn largest_lines_are_capped_at_20() { /* 표시 23줄 → 21줄, 마지막이 "  … 그 밖 3줄" */ }
#[test] fn exit_code_rules() {
    // Handicap 모두 일치 + k6 Skip → all_pass true · k6 Failed 하나 → false · 표시 Some(true)만 있음 → true
}
#[test] fn tools_report_text() {
    // 도구 견주기 판 HTML: "도구 견주기 판" 있음, "다른 도구와의 나란한 비교" 없음, "raw.json의 tools" 있음
    // Full 판 HTML: "다른 도구와의 나란한 비교" 있음, "raw.json의 tools" 없음
}
#[test] fn no_paths_or_tool_output_in_outputs() {
    // k6 Failed 사유가 "종료 코드 7"인 결과의 raw.json·HTML·tools_line에 '/'로 시작하는 낱말이 없다(주소·날짜의 '/' 제외:
    // 문자열 "/private"·"/Users"·"/tmp"·"/var" 넷을 찾는다)
}
```

- [ ] **Step 2: 실패 확인.**
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`, clippy. 표본 테스트도 직접 돌린다: `VERIFY_SAMPLE_OUT=<세션 임시 폴더> cargo test -p handicap-verify --test report_test -- --ignored`(통과해야 한다 — 이 조각은 표를 더하지 않으므로 표본은 그대로다).
- [ ] **Step 5: 되돌려 확인** — `all_pass`에서 도구 실패 갈래를 빼 `exit_code_rules`가, `raw_json`의 판 조건을 빼 `raw_json_of_other_suites_has_no_tools_key`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): raw.json의 tools·터미널 줄·종료 코드 (verify-tools A)`

---

### Task 9: 실측·문서·마무리 (orchestrator가 직접 — subagent에 맡기지 않는다)

**Files:**
- Modify: `docs/dev/measurement-verification.md`(「9. 도구 견주기」), `crates/verify/CLAUDE.md`, `docs/roadmap.md`(§A20 ④ 표시, 새 §B 블록 — 번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1), `docs/build-log.md`, `docs/roadmap-status.md`, 루트 `CLAUDE.md` 상태 줄, spec(실측으로 드러난 사실)

- [ ] **Step 1: 먼저 볼 것(spec §6-2·§6-3)** — `just verify-tools --only arrival --dump-requests`와 `--only fixed --dump-requests`를 한 번씩. `raw.json`에서 ① k6의 「요청 수」 값이 그 도구의 정답 기록 수와 같은지 ② `arrival`에서 k6 결과에 `dropped_iterations` 열쇠가 있는지 — 한 번도 오르지 않은 카운터는 열쇠가 없으므로 없으면 0이다(임시 폴더는 지워지므로 이 확인만은 `docs/superpowers/specs/2026-12-10-verify-tools-probe/s.js`를 손으로 `MODE=rate`·정답 서버 대신 `srv.py`에 걸어 본다 — 조건은 초당 200 · VU 20 · 10ms). 요청 수가 다르면 **멈춰 사용자에게 알린다**(R9의 정의를 고칠 일이다). `dropped_iterations`가 0이 아니면 그 수와 함께 사용자에게 「보내지 못한 도착」 줄을 더할지 묻는다.
- [ ] **Step 2: 실측 다섯 번** — 다른 빌드·테스트를 돌리지 않는 상태에서 `just verify-tools`를 다섯 번(한 번에 140초 × 2 + 정착·띄우기). 노트북이 잠들지 않게 하고, 끝난 뒤 `pmset -g log`로 잠든 구간이 걸친 실행을 가려 다시 돌린다. 번마다 적는다: Handicap 판정(`N / N 항목 일치`) · `tools_line` · 표시가 붙은 (시험, 줄)과 두 도구의 차이 · 도구별 깨어남 지연 p99.9·「바빴다」·멈춤.
- [ ] **Step 3: 멈춤 규칙(spec §8)** — 다섯 번 가운데 세 번 이상 같은 (시험, 줄)에 표시가 붙었거나, 건수 줄에 한 번이라도 붙었으면 **마무리하지 않는다**. 그 시험의 `--dump-requests` 자료로 차이가 어디서 오는지(정의 · 도는 차례 · Handicap의 측정)를 가르고 사용자에게 알린다. Handicap의 기존 판정이 불일치인 실행도 기존 규칙대로 알린다. 여유·허용 폭·시험 조건을 고쳐 덮지 않는다.
- [ ] **Step 4: 도구가 없을 때** — `PATH`에서 k6가 안 보이게 하고(`env PATH=/usr/bin:/bin ./target/release/handicap-verify --spawn … --suite tools --only fixed`) 한 번: 종료 코드 0, `k6 돌리지 않음(PATH에서 찾지 못함)`, 「견줄 수 없음」.
- [ ] **Step 5: 끊기** — `just verify-tools --only fixed`를 띄우고 `pgrep -x k6`가 pid를 낼 때까지 기다렸다가 Ctrl-C: `pgrep -x k6`의 출력이 비고, 임시 폴더에 `handicap-verify-tools-*`가 남지 않았는지. 같은 것을 `kill -TERM <handicap-verify의 pid>`로 한 번 더.
- [ ] **Step 6: 기존 판이 그대로인지** — `just verify-measurement` 한 번(1194줄, 기존과 같은 판정).
- [ ] **Step 7: 최종 리뷰** — `handicap-reviewer`(whole-branch, BASE = 이 plan 커밋). 보안 표면 게이트: 이 조각은 바깥 프로세스를 띄우고 바깥에서 온 파일을 읽는다 — `/finish-slice` §0의 grep 결과와 무관하게 `security-reviewer`를 돌린다(초점: 띄우는 명령의 인자에 바깥 값이 섞이는 자리, 결과 파일 읽기의 상한, 임시 폴더 권한·지우기, 출력에 경로가 새는 자리).
- [ ] **Step 8: 문서** — `measurement-verification.md` §9(쓰는 법: k6는 `brew install k6`로 쓰는 사람이 마련 · 무엇을 맞대는지 · k6의 정의와 출처[T1–T10] · 보지 않는 것 · Step 2의 실측 표), `crates/verify/CLAUDE.md`에 함정 줄(도구의 출력은 어디에도 싣지 않는다 · 도구는 자기 묶음에 있어 `Drop`이 유일한 끝내기 길이다 · k6는 응답 못 받은 요청을 0ms로 표본에 넣는다 · JMeter는 작업 폴더에 `jmeter.log`를 남긴다[J10, 조각 B용]), roadmap §B 새 블록(판단과 비용: 표시의 여유 · `st_0`일 때 「해당 없음」 · Windows에서 자식의 자식 · `kill_leftovers`의 묶음 번호 재사용 틈 · 정상 종료 뒤 정착하지 않아도 뒤를 돌리지 않는 것 · 실측에서 드러난 것), build-log 한 단락, 현황판·상태 줄.
- [ ] **Step 9: 도구 지우기(spec §9)** — 조각 B를 이 세션 뒤에 바로 잇지 않으면 `brew uninstall k6` → `brew cleanup -s k6 oha` → `which k6 oha`가 비었는지 → 홈 폴더에 k6 폴더가 없는지 → 세션 임시 폴더의 JMeter 내려받은 것 지우기. 바로 이으면 남기고 그 사실을 §B 블록에 적는다. **어느 쪽인지 사용자에게 묻는다.**
- [ ] **Step 10: `/finish-slice`** — 머지는 사용자 승인 뒤.

---

## 자기 점검 (계획자가 채움)

- spec 조각 A의 요구사항과 task: R1·R2·R3 → Task 1 / R4 → Task 6(`probe_k6`)·7(`main.rs`) / R5 → Task 2(`order_for`)·7 / R6·R7·R8 → Task 4·5·6 / R9·R10 → Task 2·3·4 / R11 → Task 2 / R12 → Task 7(Handicap 길은 그대로) / R13 → Task 6 / R14·R15 → Task 6·7 / R16 → Task 5 / R17 → Task 2 / R18a·R19·R20 → Task 8 / R21 → Task 7 / R22·R23 → Task 4·5·6 / R24 → Task 9. R8b·R18b와 R4·R6·R7·R9·R10·R14의 JMeter 몫은 조각 B·C다.
- 줄번호는 적지 않았다(함수·상수 이름으로 가리킨다).
- 테스트 가운데 주석으로 값만 적은 것은 그 값이 계획의 결정이고, 손으로 만드는 입력의 꼴은 기존 테스트 파일의 도우미를 읽어 따르게 했다(리포트 JSON의 꼴을 이 계획에 옮겨 적으면 두 곳이 어긋난다).
