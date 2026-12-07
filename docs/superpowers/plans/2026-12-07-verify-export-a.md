# verify-export 조각 A 구현 계획 — 파일 받기 · CSV · 보고서 절

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`가 시험마다 그 run의 `report.csv`를 받아 리포트 JSON과 묶음마다 맞대고, 그 판정을 보고서의 「내보낸 파일」 소제목과 `raw.json`·`--dump-exports`에 싣는다.

**Architecture:** 새 모듈 `crates/verify/src/exports.rs`가 셋을 갖는다 — CSV 글자를 줄·칸으로 읽기, 리포트 JSON에서 「이 묶음에 있어야 하는 줄·칸·값」을 만들어 읽은 것과 양쪽 방향으로 맞대기, 맞댄 칸을 CSV로 적기. 맞대기는 입출력 없는 순수 함수다. 구동부(`driver.rs`)는 리포트를 받은 뒤 파일과(필요하면) 표본 인자 없는 리포트를 더 받아 그 함수에 넘기고, 나온 줄을 그 시험의 줄 뒤에 붙인다. `Item`에 칸 둘(`cells`·`details`)을 더해 보고서가 「맞댄 칸 n」과 어긋난 칸 목록을 그린다.

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json, clap. 새 의존 없음(`calamine`·`zip`은 조각 B). `handicap-*`·`hyper`·`hdrhistogram`·`csv` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-07-verify-export-design.md`(US 블록·R 번호의 원천). 이 plan은 §3.0의 조각 A — R1–R4, R5의 CSV 묶음 셋, R7–R13·R13a의 CSV 몫, R15–R19, R23–R25의 CSV 몫, R27–R29, §5, §7·§8의 CSV 몫. XLSX는 받지도 읽지도 않는다.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). CSV 읽기는 `crates/verify` 안에 직접 쓴다 — `csv` 크레이트를 더하지 않는다(spec §2).
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 허용 폭이 없다. 모든 칸은 정확히 같아야 한다. 구현·실측에서 파일과 리포트가 어긋나면 **규칙을 느슨하게 하거나 그 칸을 빼서 덮지 말고 멈춰서** `--dump-exports` 결과와 함께 사용자에게 보고한다(spec R27).
- 이미 있는 줄의 라벨·순서·판정·허용 폭은 바뀌지 않는다. 새 줄은 시험마다 지금 줄들의 **뒤**에 붙는다. 기존 테스트에서 허용하는 변화는 셋뿐이다: ① `Item` 구조체 리터럴에 새 칸 둘(`cells: None`, `details: Vec::new()`) 채우기, `CaseResult` 리터럴에 새 칸 채우기 ② 보고서 「이 결과만으로 판단할 수 없는 것」 문장을 통째로 단언하는 줄(Task 4에 적은 글로) ③ 시험의 항목 수·`summary_line`의 수를 단언하는 줄(새 줄 수만큼). 그 밖의 기대값을 고쳐야 하면 멈춰 보고한다.
- 보고서·`raw.json`·`exports-*.csv`·터미널에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다. 파일에서 온 글자는 `exports::clip_text`(64자, 제어 문자는 `?`)를 거쳐서만 적는다. 받은 파일 자체는 저장하지 않는다.
- 대상이 준 줄 수만큼 보고서 줄을 만들지 않는다 — 묶음마다 한 줄, 어긋난 칸은 `EXTRA_ROWS`(20)개까지.
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」·「돌리지 않음」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.
- 새 CSS 규칙을 더하지 않는다. 필요해지면 멈춰 보고한다(spec 머리 — 목업부터).

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-export`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 코드는 Edit 도구로 고친다(python으로 고치지 않는다).
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. 파일이 리포트와 같은 숫자인데 **줄이 통째로 빠지거나 더 있을 때** 「일치」로 끝나지 않는다 — 빠진 스텝 줄은 그 줄의 칸 11개, 남는 줄은 1칸으로 어긋난다(Task 2 `steps_row_missing`·`steps_row_extra`).
2. 대상이 CSV 대신 **다른 것을 돌려줄 때**(JSON 글자, 빈 본문, 따옴표가 안 닫힌 글, UTF-8이 아닌 바이트, 16 MiB를 넘는 본문, HTTP 404) 죽지 않고 그 파일에 「파일을 읽지 못함」 불일치 줄 하나가 나며 시험의 다른 줄은 그대로다(Task 1 `parse_csv_*`, Task 2 `json_text_is_all_mismatch`·`empty_body_is_mismatch`, Task 3 `export_items_unreadable`·`get_bytes_*`).
3. **통과한 요청이 하나도 없는 스텝**(건수 = 오류 수)에서 통계 칸이 비어 있는 것이 옳고, 차 있으면 불일치다. 반대로 차 있어야 할 칸이 비면 불일치다(Task 2 `blank_stats_when_all_failed`·`filled_where_blank_expected`·`blank_where_value_expected`).
4. 파일의 글자가 **아주 길거나 제어 문자·HTML을 담을 때** 보고서·터미널·`raw.json`에 64자까지만(자르면 `…`), 제어 문자는 `?`로, HTML은 이스케이프되어 실린다(Task 1 `clip_text_*`, Task 4 `export_details_are_escaped`).
5. 어긋난 칸이 **수천 개**여도 보고서 줄은 묶음마다 하나이고 덧말은 20줄 + 「보이지 않은 나머지 n칸」이다(Task 2 `details_are_capped`).

## 파일 구조

```
crates/verify/src/exports.rs     (새 파일) parse_csv, clip_text, compare_csv, export_items, exports_csv, 타입
crates/verify/src/lib.rs         pub mod exports;
crates/verify/src/compare.rs     Item.cells · Item.details (구조체 리터럴 세 곳에 새 칸)
crates/verify/src/driver.rs      export_plan, 파일·리포트 더 받기, Executed.exports, CaseResult.export_checks, Bounds.dump_exports
crates/verify/src/main.rs        --dump-exports, exports-<시험 id>.csv 쓰기
crates/verify/src/report.rs      「맞댄 칸 n」·어긋난 칸 덧말 줄, raw.json cells·details, 보고서 글
crates/verify/tests/exports_test.rs   (새 파일) Task 1–3의 단위 테스트
crates/verify/tests/report_test.rs · compare_test.rs · compare_structured_test.rs · driver_test.rs · cli_test.rs
crates/controller/tests/measurement_truth_test.rs   짧은 판의 CSV 줄, 실제 report_to_csv → 검증 도구
docs/dev/measurement-verification.md · crates/verify/CLAUDE.md
```

## 공유 정본 — 테스트가 쓰는 맞는 한 벌 (Task 2·3·4가 그대로 쓴다, byte-exact)

`exports_test.rs`에 두 도우미로 둔다. 리포트:

```rust
fn stats() -> serde_json::Value {
    serde_json::json!({
        "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
        "p95_us": 5000, "p99_us": 6000, "max_us": 7001, "stdev_us": 1234, "capped": false
    })
}

fn report() -> serde_json::Value {
    serde_json::json!({
        "summary": { "count": 30, "errors": 13, "rps": 10.0, "duration_seconds": 3, "stats": stats() },
        "steps": [
            { "step_id": "01HX0000000000000000000011", "count": 20, "error_count": 3, "stats": stats() },
            { "step_id": "01HX0000000000000000000012", "count": 10, "error_count": 10, "stats": stats() }
        ],
        "sample": { "selected": "passed", "default": "passed", "split": true },
        "latency_basis": { "selected": "body" },
        "setup": {
            "ok": 5, "failed": 1, "interrupted": 0,
            "steps": [{
                "step_id": "01HX0000000000000000000021", "count": 6, "errors": 1,
                "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                "status_counts": {}, "failure_kinds": {}
            }]
        }
    })
}
```

그 리포트와 맞는 CSV(줄 끝은 `\n`):

```rust
const CSV: &str = "\
step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped
01HX0000000000000000000011,20,3,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false
01HX0000000000000000000012,10,10,,,,,,,,,
*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false

setup_ok,setup_failed,setup_interrupted
5,1,0
setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped
01HX0000000000000000000021,6,1,12,60000,60000,true

latency_basis,body
";
```

이 한 벌의 묶음별 칸 수: 「스텝 표와 전체 줄」 33(줄 셋 × 11) · 「준비 스텝 블록」 9(3 + 6) · 「응답 시간 기준 줄」 1.

---

### Task 1: CSV 읽기와 글자 자르기

**Files:**
- Create: `crates/verify/tests/exports_test.rs`
- Create: `crates/verify/src/exports.rs`
- Modify: `crates/verify/src/lib.rs`(`pub mod exports;`를 `driver` 다음 줄에)

**Interfaces:**
- Produces:
  - `pub enum ReadError { NotUtf8, UnclosedQuote, TooManyRows }`(`Debug`, `PartialEq`, `Eq`, `Clone`, `Copy`)
  - `pub fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, ReadError>` — 줄마다 칸의 목록. 글자가 하나도 없는 줄(빈 줄)은 빈 `Vec`. 줄 끝은 `\n`과 `\r\n` 둘 다 받는다. 마지막 줄 끝의 줄바꿈 하나는 줄을 더 만들지 않는다. 따옴표는 칸의 첫 글자일 때만 따옴표 칸을 연다(칸 가운데의 `"`는 그냥 글자다). 따옴표 칸을 닫은 뒤 쉼표·줄 끝 전에 오는 글자는 그 칸에 그대로 이어 붙인다(오류가 아니다). 따옴표 밖에서 `\n`이 뒤따르지 않는 `\r`은 그냥 글자다. 따옴표 안의 `""`는 `"` 하나, 따옴표 안의 줄바꿈·쉼표는 칸의 글자다. 맨 앞의 UTF-8 BOM은 버린다.
  - `pub fn clip_text(s: &str) -> String` — `driver::echo_text`와 같은 방식이되 줄바꿈·탭도 바꾼다(덧말은 한 줄이다): 제어 문자(`char::is_control` — `\n`·`\r`·`\t` 포함)를 `?`로 바꾸고, 64자(글자 수)를 넘으면 64자까지 남기고 `…`를 붙인다.
  - `pub const MAX_CSV_ROWS: usize = 1_000_000;` — 줄이 이보다 많으면 `ReadError::TooManyRows`(대상이 준 줄 수만큼 메모리를 잡지 않는다. 16 MiB 본문에서 줄당 평균 16바이트다 — 값만 올리면 되는 상수).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/exports_test.rs`

```rust
use handicap_verify::exports::{ReadError, clip_text, parse_csv};

fn rows(s: &str) -> Vec<Vec<String>> {
    parse_csv(s.as_bytes()).unwrap()
}

#[test]
fn parse_csv_plain_rows_and_blank_line() {
    assert_eq!(
        rows("a,b\n1,2\n\nx,y\n"),
        vec![vec!["a", "b"], vec!["1", "2"], vec![], vec!["x", "y"]]
    );
}

#[test]
fn parse_csv_crlf_and_no_trailing_newline() {
    assert_eq!(rows("a,b\r\n1,2"), vec![vec!["a", "b"], vec!["1", "2"]]);
}

#[test]
fn parse_csv_empty_fields_are_kept() {
    assert_eq!(rows("a,,c\n,,\n"), vec![vec!["a", "", "c"], vec!["", "", ""]]);
}

#[test]
fn parse_csv_quotes() {
    assert_eq!(
        rows("\"a,b\",\"say \"\"hi\"\"\",\"line1\nline2\"\n"),
        vec![vec!["a,b", "say \"hi\"", "line1\nline2"]]
    );
}

#[test]
fn parse_csv_quoted_empty_is_a_field_not_a_blank_line() {
    assert_eq!(rows("\"\"\n"), vec![vec![""]]);
}

#[test]
fn parse_csv_bom_is_dropped() {
    assert_eq!(rows("\u{feff}a,b\n"), vec![vec!["a", "b"]]);
}

#[test]
fn parse_csv_empty_input_has_no_rows() {
    assert_eq!(rows(""), Vec::<Vec<String>>::new());
}

#[test]
fn parse_csv_unclosed_quote() {
    assert_eq!(parse_csv(b"a,\"b\n"), Err(ReadError::UnclosedQuote));
}

#[test]
fn parse_csv_not_utf8() {
    assert_eq!(parse_csv(&[0x61, 0xff, 0xfe]), Err(ReadError::NotUtf8));
}

#[test]
fn clip_text_cuts_at_64_chars() {
    let long: String = "가".repeat(100);
    assert_eq!(clip_text(&long), format!("{}…", "가".repeat(64)));
    assert_eq!(clip_text(&"가".repeat(64)), "가".repeat(64));
    assert_eq!(clip_text("짧은 글"), "짧은 글");
}

#[test]
fn clip_text_replaces_control_chars() {
    assert_eq!(clip_text("a\u{1b}[31mb\r\nc\u{0}"), "a?[31mb??c?");
}

#[test]
fn parse_csv_text_after_closing_quote_is_kept() {
    assert_eq!(rows("\"a\":1,b\n"), vec![vec!["a:1", "b"]]);
}

#[test]
fn parse_csv_lone_cr_is_text() {
    assert_eq!(rows("a\rb,c\n"), vec![vec!["a\rb", "c"]]);
}

#[test]
fn parse_csv_too_many_rows() {
    use handicap_verify::exports::MAX_CSV_ROWS;
    let ok = "x\n".repeat(MAX_CSV_ROWS);
    assert_eq!(parse_csv(ok.as_bytes()).unwrap().len(), MAX_CSV_ROWS);
    let over = "x\n".repeat(MAX_CSV_ROWS + 1);
    assert_eq!(parse_csv(over.as_bytes()), Err(ReadError::TooManyRows));
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 컴파일 실패(`exports` 모듈 없음).

- [ ] **Step 3: `exports.rs`에 `ReadError`·`parse_csv`·`clip_text`를 쓰고 `lib.rs`에 모듈을 더한다**

`parse_csv`는 `std::str::from_utf8`로 먼저 UTF-8을 보고(실패 = `NotUtf8`), 글자를 하나씩 읽는 상태 기계로 쓴다(따옴표 밖 / 따옴표 안). 줄이 끝날 때 「칸이 하나뿐이고 그 칸이 빈 글자이며 따옴표로 시작하지 않았다」면 빈 `Vec`를 넣는다.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 모두 통과(14개).

Run: `cargo clippy -p handicap-verify --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 5: 커밋**

`git add crates/verify/src/exports.rs crates/verify/src/lib.rs crates/verify/tests/exports_test.rs`, 메시지 `feat(verify): 내보낸 CSV를 줄·칸으로 읽기 (verify-export A1)`.

---

### Task 2: CSV를 리포트와 맞대기

**Files:**
- Modify: `crates/verify/tests/exports_test.rs`
- Modify: `crates/verify/tests/report_test.rs`(`Item {` 리터럴 한 곳에 새 칸 둘만)
- Modify: `crates/verify/src/compare.rs`(`Item`에 칸 둘, 구조체 리터럴 세 곳)
- Modify: `crates/verify/src/exports.rs`

**Interfaces:**
- Consumes: Task 1의 `parse_csv`·`clip_text`, `compare::{Item, Unit, Verdict, Reference, Source, EXTRA_ROWS}`.
- Produces:
  - `compare::Item`에 `pub cells: Option<u64>`(맞댄 칸 수 — 묶음 줄만 `Some`), `pub details: Vec<String>`(어긋난 칸 목록 — 그 밖의 줄은 빈 `Vec`).
  - `pub const SECTION_EXPORTS: &str = "내보낸 파일";`(`exports.rs`)
  - `pub const BUNDLE_STEPS: &str = "스텝 표와 전체 줄";` · `pub const BUNDLE_SETUP: &str = "준비 스텝 블록";` · `pub const BUNDLE_LATENCY_BASIS: &str = "응답 시간 기준 줄";`
  - `pub struct CellCheck { pub file: &'static str, pub basis: &'static str, pub bundle: &'static str, pub row: String, pub column: String, pub got: String, pub want: String, pub same: bool }` — `file`은 `"csv"`, `basis`는 `""`·`"whole"`·`"steady"`. `got`·`want`는 `clip_text`를 거친 글자(파일·리포트에 없으면 빈 글자). 같은지(`same`·어긋난 칸 수·`verdict`)는 자르기 **전**의 글자로 본다.
  - `pub struct Compared { pub items: Vec<Item>, pub checks: Vec<CellCheck> }`
  - `pub fn compare_csv(rows: &[Vec<String>], report: &serde_json::Value, basis: &'static str, over60: bool, keep_checks: bool) -> Compared` — `keep_checks`가 거짓이면 `checks`는 빈 `Vec`.
  - `pub fn unreadable_item(file: &str, basis: &'static str, reason: &str) -> Item`

**줄의 모양(모든 묶음 줄 공통):**

- `label` = `"{앞말}CSV · {묶음 이름}"`. 앞말은 `basis`가 `""`이면 없음, `"whole"`이면 `"run 전체 기준 "`, `"steady"`이면 `"유지 구간 기준 "`.
- `unit: Unit::Count`, `truth: 0.0`, `measured:` 어긋난 칸 수, `lower: None`, `upper: None`, `band: None`, `reference: Reference::Expected`, `measured_by: Source::Handicap`, `section: Some(SECTION_EXPORTS.to_string())`.
- `cells: Some(기다린 칸 수)`, `note: Some(format!("맞댄 칸 {n}"))`(n은 `cells`와 같은 수, 쉼표 없이).
- `verdict`: 어긋난 칸이 0이고 기다린 칸이 1 이상이면 `Match`, 아니면 `Mismatch`(spec R8).
- `details`: 어긋난 것마다 한 줄, `EXTRA_ROWS`개까지. 순서는 모르는 머리글 → 파일의 줄 순서대로(값이 다른 칸·남는 줄·같은 줄이 둘·모르는 줄) → 파일에 없는 줄(리포트의 순서). 넘으면 끝에 `"보이지 않은 나머지 {n}칸"` 한 줄을 더한다 — `n`은 어긋난 칸 수에서 적힌 줄들이 덮는 칸 수를 뺀 값이다.
  - 값이 다른 칸: `"{row} · {column}: 파일 {got}, 리포트 {want}"`
  - 파일에 없는 줄: `"{row}: 파일에 없는 줄"`(어긋난 칸 수는 그 줄에 기다리던 칸 수만큼 는다 — `details`에는 한 줄)
  - 리포트가 기다리지 않는 줄: `"{row}: 리포트에 없는 줄"`(1칸). `row`는 그 줄 첫 칸을 `clip_text`한 것.
  - 같은 열쇠의 줄이 둘: `"{row}: 같은 줄이 둘"`(1칸, 둘째 줄부터).
  - 모르는 머리글: `"머리글 {이름}: 리포트에 없는 칸"`(1칸). 없는 머리글: 그 칸을 기다리던 줄마다 어긋난 칸으로 센다 — 빈 칸을 기다리던 줄도 센다(`got`은 빈 글자, `details`의 글은 `"{row} · {column}: 파일에 없는 칸"`).
  - 기다리지 않는 블록·블록 밖의 줄: `"모르는 줄: {첫 칸}"`(1칸, 「스텝 표와 전체 줄」 묶음에 — spec R16).
- `unreadable_item`: `label` = `"{앞말}CSV · 파일을 읽지 못함"`, `measured: f64::NAN`, `truth: 0.0`, `verdict: Mismatch`, `note: Some(reason)`, `cells: None`, `details` 빈 `Vec`, 나머지는 위와 같다. `file` 인자는 `"CSV"`를 넘긴다(조각 B가 `"XLSX"`를 넘긴다).

**묶음별로 기다리는 칸(spec R5·R10–R13·R16):**

- 칸 수가 머리글 수와 다른 줄: 모자란 칸은 「파일에 없는 칸」이다 — 그 칸을 기다렸으면(빈 칸을 기다렸어도) 어긋난 칸이고 `details`의 글은 `"{row} · {column}: 파일에 없는 칸"`. 남는 칸이 있으면 그 줄에 1칸, `"{row}: 남는 칸"`. 같은 이름의 머리글이 둘이면 1칸, `"머리글 {이름}: 같은 칸이 둘"`이고 첫째 것을 쓴다. 이 규칙은 머리가 있는 모든 표(스텝 표, 준비 스텝 블록의 두 머리)와 `latency_basis` 줄(칸 둘)에 똑같이 적용한다.
- 블록 나누기: 빈 `Vec` 줄이 블록을 나눈다. 준비 스텝 블록·`latency_basis` 블록이 둘 이상이면 둘째부터는 「모르는 줄」이다. 준비 스텝 블록에서 값 줄이 없으면 3칸이 어긋나고, 값 줄과 일곱 칸 머리 사이·스텝 줄 뒤의 기다리지 않는 줄은 「모르는 줄」이다. 일곱 칸 머리가 없으면 준비 스텝 줄의 칸이 모두 어긋난다(파일에 없는 줄로 센다 — 머리 없이 남은 줄들은 「모르는 줄」로 한 번씩만 세고 두 번 세지 않는다). 첫 블록이 스텝 표다. 첫 칸이 `setup_ok`인 줄로 시작하는 블록이 준비 스텝 블록, 첫 칸이 `latency_basis`인 한 줄짜리 블록이 응답 시간 기준 줄이다. 그 밖의 블록은 「모르는 줄」이다.
- **스텝 표와 전체 줄** — 머리글 집합은 `step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped`. 칸은 머리글 이름으로 찾는다(순서 무관). 기다리는 줄: 리포트 `steps[]`마다 `step_id`가 열쇠인 줄, 그리고 열쇠 `*`인 줄(`summary`의 `count`·`errors`·`stats`). 줄마다 칸 11개:
  - `count`·`error_count`: 글자가 `^[0-9]+$`이고 리포트 정수의 십진 글자와 같다.
  - 통계 여덟 칸: 리포트 `stats`의 µs 정수 `u`에서 `format!("{}.{:03}", u / 1000, u % 1000)`과 글자가 같다. 머리글 → `stats` 열쇠: `min_ms`→`min_us`, `mean_ms`→`mean_us`, `p50_ms`→`p50_us`, `p90_ms`→`p90_us`, `p95_ms`→`p95_us`, `p99_ms`→`p99_us`, `max_ms`→`max_us`, `stdev_ms`→`stdev_us`.
  - `capped`: `stats.capped`가 참이면 `true`, 거짓이거나 없으면 `false`.
  - 값 없음: 「그 줄에 `stats`가 없음, 또는 리포트 `sample.default`가 `"passed"`이고 그 줄의 건수 = 오류 수」이면 아홉 칸 모두 빈 글자를 기다린다. 리포트에 `sample`이 없으면 기본 표본을 `"all"`로 본다(spec R12).
  - 리포트에 `steps`가 배열이 아니거나 `summary`가 없으면: 줄을 만들지 못하므로 `cells: Some(0)`, `measured: f64::NAN`, `Mismatch`, `note: Some("리포트에 summary·steps가 없음")`(spec R9).
  - 리포트 `steps[]`에 같은 `step_id`가 둘이면 그 열쇠의 줄 칸 11개를 모두 어긋난 칸으로 세고 `details`에 `"{row}: 리포트에 같은 줄이 둘"`(spec R7).
- **준비 스텝 블록** — 리포트에 `setup`이 있을 때만 기다린다. 없는데 파일에 있으면 그 블록의 줄들은 「모르는 줄」이다. 있는데 파일에 없으면 줄 하나(`cells` = 기다린 칸 수, 모두 어긋남, `details`에 `"준비 스텝 블록: 파일에 없는 줄"`).
  - 첫 줄 머리 `setup_ok,setup_failed,setup_interrupted`와 다음 줄의 값 셋 = `setup.ok`·`failed`·`interrupted`(열쇠 `요약`, 3칸).
  - 그다음 줄 머리 `setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped`. `setup.steps[]`마다 열쇠 `setup_step_id`인 줄, 칸 6개: `count` = `count`, `error_count` = `errors`, `p50_ms`·`p95_ms`·`max_ms` = `min(리포트 값, 60000)`의 십진 글자, `capped` = 세 값 가운데 하나라도 60,000 이상이면 `true`, 아니면 `false`.
- **응답 시간 기준 줄** — 리포트에 `latency_basis`가 있을 때만 기다린다. 줄은 `latency_basis,<값>`이고 값이 `latency_basis.selected` 글자와 같다(열쇠 `latency_basis`, 칸 이름 `값`, 1칸). 없는데 파일에 있으면 「모르는 줄」.
- **`over60`가 참일 때 더하는 줄 둘**(spec R13a) — 묶음 줄 뒤에:
  - `"{앞말}CSV · 전체 줄의 최대"`: `unit: Unit::Millis`, `truth: 60000.0`, `measured:` `*` 줄 `max_ms` 칸을 `f64`로 읽은 값(칸이 없거나 숫자가 아니거나 유한하지 않으면 `NaN`), `lower: Some(0.0)`, `upper: Some(0.0)`, `reference: Reference::Expected`, `measured_by: Source::Handicap`, `section: Some(SECTION_EXPORTS…)`, `verdict`는 칸의 글자가 정확히 `60000.000`일 때만 `Match`.
  - `"{앞말}CSV · 전체 줄의 잘림 표시"`: `unit: Unit::Count`, `truth: 1.0`, `measured:` `capped` 칸이 `true`면 1.0, `false`면 0.0, 그 밖이면 `NaN`. 나머지는 위와 같다.
- `checks`: 기다린 칸마다 하나(`same` = 같음). 기다리지 않는 것(「모르는 줄」·「리포트에 없는 줄」·「같은 줄이 둘」·「남는 칸」·모르는 머리글)은 묶음마다 `EXTRA_ROWS`개까지 하나씩(`column` 빈 글자, `want` 빈 글자, `same: false`), 넘으면 `row: "보이지 않은 나머지"`·`got: <나머지 수>`인 줄 하나로 묶는다 — 대상이 준 줄 수만큼 늘지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_test.rs`에 「공유 정본」의 `stats()`·`report()`·`CSV`와 아래를 더한다.

```rust
use handicap_verify::compare::{Item, Verdict};
use handicap_verify::exports::{
    BUNDLE_LATENCY_BASIS, BUNDLE_SETUP, BUNDLE_STEPS, SECTION_EXPORTS, compare_csv, unreadable_item,
};

fn run(csv: &str, report: &serde_json::Value) -> Vec<Item> {
    compare_csv(&parse_csv(csv.as_bytes()).unwrap(), report, "", false, false).items
}

fn bundle<'a>(items: &'a [Item], name: &str) -> &'a Item {
    let label = format!("CSV · {name}");
    items.iter().find(|i| i.label == label).unwrap_or_else(|| panic!("줄 없음: {label}"))
}

#[test]
fn matching_pair_is_all_match() {
    let items = run(CSV, &report());
    assert_eq!(items.len(), 3);
    for (name, cells) in [(BUNDLE_STEPS, 33), (BUNDLE_SETUP, 9), (BUNDLE_LATENCY_BASIS, 1)] {
        let i = bundle(&items, name);
        assert_eq!(i.verdict, Verdict::Match, "{name}");
        assert_eq!(i.measured, 0.0, "{name}");
        assert_eq!(i.cells, Some(cells), "{name}");
        assert_eq!(i.note.as_deref(), Some(format!("맞댄 칸 {cells}").as_str()));
        assert!(i.details.is_empty(), "{name}");
        assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
        assert_eq!((i.lower, i.upper), (None, None));
    }
}

/// 맞는 CSV에서 한 곳을 바꾼다.
fn mutated(from: &str, to: &str) -> String {
    assert_eq!(CSV.matches(from).count(), 1, "한 번만 나와야 한다: {from}");
    CSV.replace(from, to)
}

#[test]
fn stat_cell_off_by_one_micro() {
    let items = run(&mutated("11,20,3,1.000", "11,20,3,1.001"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.measured, 1.0);
    assert_eq!(
        i.details,
        ["01HX0000000000000000000011 · min_ms: 파일 1.001, 리포트 1.000"]
    );
    assert_eq!(bundle(&items, BUNDLE_SETUP).verdict, Verdict::Match);
}

#[test]
fn count_off_by_one() {
    let items = run(&mutated("*,30,13", "*,31,13"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["* · count: 파일 31, 리포트 30"]);
}

#[test]
fn steps_row_missing() {
    let items = run(
        &mutated("01HX0000000000000000000012,10,10,,,,,,,,,\n", ""),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 11.0);
    assert_eq!(i.cells, Some(33));
    assert_eq!(i.details, ["01HX0000000000000000000012: 파일에 없는 줄"]);
}

#[test]
fn steps_row_extra() {
    let items = run(&mutated("*,30,13", "ghost,1,0,,,,,,,,,\n*,30,13"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["ghost: 리포트에 없는 줄"]);
}

#[test]
fn short_row_is_mismatch() {
    // 칸이 잘린 줄은 빈 칸을 기다리던 줄이어도 일치가 아니다.
    let items = run(
        &mutated("01HX0000000000000000000012,10,10,,,,,,,,,\n", "01HX0000000000000000000012,10,10\n"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 9.0);
    assert_eq!(i.details[0], "01HX0000000000000000000012 · min_ms: 파일에 없는 칸");
}

#[test]
fn long_row_is_mismatch() {
    let items = run(
        &mutated("01HX0000000000000000000012,10,10,,,,,,,,,\n", "01HX0000000000000000000012,10,10,,,,,,,,,,x\n"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["01HX0000000000000000000012: 남는 칸"]);
}

#[test]
fn latency_basis_extra_field() {
    let items = run(&mutated("latency_basis,body\n", "latency_basis,body,x\n"), &report());
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!(i.measured, 1.0);
}

#[test]
fn same_looking_clipped_values_still_mismatch() {
    // 65자째에서만 다른 두 글자는 잘린 글자가 같아 보여도 어긋난 칸이다.
    let mut r = report();
    let long_a = format!("{}a", "s".repeat(64));
    let long_b = format!("{}b", "s".repeat(64));
    r["latency_basis"]["selected"] = serde_json::json!(long_a);
    let items = run(&mutated("latency_basis,body", &format!("latency_basis,{long_b}")), &r);
    assert_eq!(bundle(&items, BUNDLE_LATENCY_BASIS).measured, 1.0);
}

#[test]
fn steps_row_twice() {
    let line = "01HX0000000000000000000012,10,10,,,,,,,,,\n";
    let items = run(&mutated(line, &format!("{line}{line}")), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["01HX0000000000000000000012: 같은 줄이 둘"]);
}

#[test]
fn header_renamed() {
    let items = run(&mutated("p95_ms,p99_ms,max_ms,stdev_ms", "p95,p99_ms,max_ms,stdev_ms"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    // 모르는 머리글 1 + p95_ms를 기다리던 줄 셋.
    assert_eq!(i.measured, 4.0);
    assert_eq!(i.details[0], "머리글 p95: 리포트에 없는 칸");
}

#[test]
fn blank_stats_when_all_failed() {
    // 맞는 한 벌의 둘째 스텝(건수 = 오류 수)은 빈 칸이 옳다.
    assert_eq!(bundle(&run(CSV, &report()), BUNDLE_STEPS).verdict, Verdict::Match);
}

#[test]
fn filled_where_blank_expected() {
    let items = run(
        &mutated("12,10,10,,,,,,,,,", "12,10,10,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false"),
        &report(),
    );
    assert_eq!(bundle(&items, BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn blank_where_value_expected() {
    let items = run(
        &mutated("11,20,3,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false", "11,20,3,,,,,,,,,"),
        &report(),
    );
    assert_eq!(bundle(&items, BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn sample_all_never_blanks() {
    let mut r = report();
    r["sample"]["default"] = serde_json::json!("all");
    // 기본 표본이 all이면 건수 = 오류 수여도 칸이 차 있어야 한다 — 빈 칸 아홉이 어긋난다.
    assert_eq!(bundle(&run(CSV, &r), BUNDLE_STEPS).measured, 9.0);
    r.as_object_mut().unwrap().remove("sample");
    assert_eq!(bundle(&run(CSV, &r), BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn capped_flipped() {
    let items = run(&mutated("*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false", "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,true"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.details, ["* · capped: 파일 true, 리포트 false"]);
}

#[test]
fn setup_ms_not_capped() {
    let items = run(&mutated("6,1,12,60000,60000,true", "6,1,12,70000,60000,true"), &report());
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!(i.measured, 1.0);
    assert_eq!(
        i.details,
        ["01HX0000000000000000000021 · p95_ms: 파일 70000, 리포트 60000"]
    );
}

#[test]
fn setup_block_missing() {
    let cut = "setup_ok,setup_failed,setup_interrupted\n5,1,0\nsetup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n01HX0000000000000000000021,6,1,12,60000,60000,true\n\n";
    let items = run(&mutated(cut, ""), &report());
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!((i.cells, i.measured), (Some(9), 9.0));
}

#[test]
fn setup_block_unexpected() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    let items = run(CSV, &r);
    assert!(items.iter().all(|i| i.label != format!("CSV · {BUNDLE_SETUP}")));
    let i = bundle(&items, BUNDLE_STEPS);
    // 준비 스텝 블록의 네 줄이 모르는 줄이다.
    assert_eq!(i.measured, 4.0);
    assert_eq!(i.details[0], "모르는 줄: setup_ok");
}

#[test]
fn latency_basis_wrong_value() {
    let items = run(&mutated("latency_basis,body", "latency_basis,header"), &report());
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!(i.details, ["latency_basis · 값: 파일 header, 리포트 body"]);
}

#[test]
fn latency_basis_line_missing() {
    let items = run(&mutated("\nlatency_basis,body\n", ""), &report());
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!((i.verdict, i.cells, i.measured), (Verdict::Mismatch, Some(1), 1.0));
}

#[test]
fn report_without_steps_is_mismatch_without_value() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("steps");
    let i = bundle(&run(CSV, &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.cells, Some(0));
}

#[test]
fn report_duplicate_step_id() {
    let mut r = report();
    let first = r["steps"][0].clone();
    r["steps"].as_array_mut().unwrap().push(first);
    let i = bundle(&run(CSV, &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.details.iter().any(|d| d == "01HX0000000000000000000011: 리포트에 같은 줄이 둘"));
}

#[test]
fn report_without_summary_is_mismatch() {
    // summary가 없으면 줄을 만들지 못한다(R9). CSV에서는 summary가 있으면 `*` 줄 11칸이 늘 있어
    // 「기다린 칸 0」(R8)에 닿는 다른 길이 없다.
    let r = serde_json::json!({ "steps": [], "sample": { "default": "passed" } });
    let i = bundle(&run("step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n", &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
}

#[test]
fn json_text_is_all_mismatch() {
    let items = run("{\"id\":\"x\",\"status\":\"completed\"}\n", &report());
    assert!(items.iter().all(|i| i.verdict == Verdict::Mismatch));
    assert_eq!(items.len(), 3);
}

#[test]
fn empty_body_is_mismatch() {
    let items = run("", &report());
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|i| i.verdict == Verdict::Mismatch));
}

#[test]
fn details_are_capped() {
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    for n in 0..5000 {
        csv.push_str(&format!("ghost{n},1,0,,,,,,,,,\n"));
    }
    let i = bundle(&run(&csv, &report()), BUNDLE_STEPS).clone();
    // 남는 줄 5,000 + 빠진 줄 셋(33칸).
    assert_eq!(i.measured, 5033.0);
    assert_eq!(i.details.len(), 21);
    // 적힌 20줄은 남는 줄 20개(1칸씩)다.
    assert_eq!(i.details[20], "보이지 않은 나머지 5013칸");
}

#[test]
fn long_and_control_text_is_clipped_in_details() {
    let evil = format!("<b>{}\u{1b}[31m", "x".repeat(200));
    let items = run(&mutated("*,30,13", &format!("{evil},1,0,,,,,,,,,\n*,30,13")), &report());
    let d = &bundle(&items, BUNDLE_STEPS).details[0];
    assert!(!d.contains('\u{1b}'));
    assert!(d.chars().count() <= 65 + ": 리포트에 없는 줄".chars().count());
    assert!(d.contains('…'));
}

#[test]
fn basis_prefix_in_labels() {
    let rows = parse_csv(CSV.as_bytes()).unwrap();
    let whole = compare_csv(&rows, &report(), "whole", false, false).items;
    assert_eq!(whole[0].label, format!("run 전체 기준 CSV · {BUNDLE_STEPS}"));
    let steady = compare_csv(&rows, &report(), "steady", false, false).items;
    assert_eq!(steady[0].label, format!("유지 구간 기준 CSV · {BUNDLE_STEPS}"));
}

#[test]
fn over60_rows() {
    let mut r = report();
    r["summary"]["stats"]["max_us"] = serde_json::json!(60_000_000);
    r["summary"]["stats"]["capped"] = serde_json::json!(true);
    let csv = mutated(
        "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
        "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,60000.000,1.234,true",
    );
    let rows = parse_csv(csv.as_bytes()).unwrap();
    let items = compare_csv(&rows, &r, "", true, false).items;
    assert_eq!(items.len(), 5);
    let max = items.iter().find(|i| i.label == "CSV · 전체 줄의 최대").unwrap();
    assert_eq!((max.truth, max.measured, max.verdict), (60000.0, 60000.0, Verdict::Match));
    let cap = items.iter().find(|i| i.label == "CSV · 전체 줄의 잘림 표시").unwrap();
    assert_eq!((cap.truth, cap.measured, cap.verdict), (1.0, 1.0, Verdict::Match));

    // 잘림이 걸리지 않은 파일은 묶음 줄이 일치여도 이 두 줄이 불일치다.
    let plain = compare_csv(&parse_csv(CSV.as_bytes()).unwrap(), &report(), "", true, false).items;
    let max = plain.iter().find(|i| i.label == "CSV · 전체 줄의 최대").unwrap();
    assert_eq!((max.measured, max.verdict), (7.001, Verdict::Mismatch));
    let cap = plain.iter().find(|i| i.label == "CSV · 전체 줄의 잘림 표시").unwrap();
    assert_eq!((cap.measured, cap.verdict), (0.0, Verdict::Mismatch));
}

#[test]
fn checks_are_kept_only_when_asked() {
    let rows = parse_csv(CSV.as_bytes()).unwrap();
    assert!(compare_csv(&rows, &report(), "", false, false).checks.is_empty());
    let checks = compare_csv(&rows, &report(), "whole", false, true).checks;
    assert_eq!(checks.len(), 33 + 9 + 1);
    assert!(checks.iter().all(|c| c.same && c.file == "csv" && c.basis == "whole"));
    let c = checks
        .iter()
        .find(|c| c.row == "*" && c.column == "max_ms")
        .unwrap();
    assert_eq!((c.bundle, c.got.as_str(), c.want.as_str()), (BUNDLE_STEPS, "7.001", "7.001"));
}

#[test]
fn checks_for_unexpected_rows_are_capped() {
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    for n in 0..5000 {
        csv.push_str(&format!("ghost{n},1,0,,,,,,,,,\n"));
    }
    let rows = parse_csv(csv.as_bytes()).unwrap();
    let r = serde_json::json!({
        "summary": { "count": 1, "errors": 0 }, "steps": [], "sample": { "default": "all" }
    });
    let checks = compare_csv(&rows, &r, "", false, true).checks;
    // 기다린 칸 11(`*` 줄) + 기다리지 않는 줄 20 + 나머지 한 줄.
    assert_eq!(checks.len(), 11 + 20 + 1);
    let rest = checks.iter().find(|c| c.row == "보이지 않은 나머지").unwrap();
    assert_eq!(rest.got, "4980");
    assert_eq!(checks.iter().filter(|c| c.row.starts_with("ghost")).count(), 20);
}

#[test]
fn unreadable_item_shape() {
    let i = unreadable_item("CSV", "steady", "CSV를 읽지 못함");
    assert_eq!(i.label, "유지 구간 기준 CSV · 파일을 읽지 못함");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some("CSV를 읽지 못함"));
    assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 컴파일 실패(`compare_csv` 없음, `Item`에 `cells` 없음).

- [ ] **Step 3: `Item`에 칸 둘을 더한다** — `crates/verify/src/compare.rs`의 `pub struct Item`에 `pub cells: Option<u64>`·`pub details: Vec<String>`. 구조체 리터럴은 `compare.rs`에 세 곳, `report_test.rs`에 한 곳이다(`grep -n 'Item {' <파일>`에서 반환 타입 `-> Item {`·`-> &'a Item {`을 뺀 것) — 거기에 `cells: None, details: Vec::new(),`을 채운다. 다른 값은 건드리지 않는다. 컴파일러가 더 가리키면 그 자리도 같은 두 칸만 채운다.

- [ ] **Step 4: `exports.rs`에 상수·`CellCheck`·`Compared`·`compare_csv`·`unreadable_item`을 쓴다**

위 「줄의 모양」·「묶음별로 기다리는 칸」대로. 리포트의 정수는 `Value::as_u64`로 읽고, 정수가 아니면 그 칸의 `want`를 빈 글자로 두고 어긋난 칸으로 센다.

- [ ] **Step 5: 통과를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 모두 통과.

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0(리터럴만 채웠으므로 기존 테스트의 기대값은 그대로다).

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 6: 되돌려 확인** — `compare_csv`에서 「파일에 없는 줄」을 세는 자리를 Edit으로 잠깐 0칸으로 바꾸고 `cargo test -p handicap-verify --test exports_test steps_row_missing`이 실패하는 것을 본 뒤 Edit으로 되돌려 통과를 본다. 같은 방식으로 「리포트에 없는 줄」(`steps_row_extra`)도 한 번. 보고에 두 번의 실패 출력 첫 줄을 적는다.

- [ ] **Step 7: 커밋**

`git add crates/verify/src/compare.rs crates/verify/src/exports.rs crates/verify/tests/exports_test.rs crates/verify/tests/report_test.rs`, 메시지 `feat(verify): 내보낸 CSV를 리포트와 묶음마다 맞대기 (verify-export A2)`.

---

### Task 3: 파일 받기 · 묶음 줄 붙이기 · `--dump-exports`

**Files:**
- Modify: `crates/verify/tests/exports_test.rs`, `crates/verify/tests/driver_test.rs`, `crates/verify/tests/cli_test.rs`, `crates/verify/tests/report_test.rs`(`CaseResult {` 리터럴 한 곳에 `export_checks: Vec::new()`)
- Modify: `crates/controller/tests/measurement_truth_test.rs`
- Modify: `crates/verify/src/exports.rs`, `crates/verify/src/driver.rs`, `crates/verify/src/main.rs`

**Interfaces:**
- Consumes: Task 2의 `compare_csv`·`unreadable_item`·`CellCheck`.
- Produces:
  - `exports.rs`:
    - `pub struct ExportFile { pub basis: &'static str, pub csv: Result<Vec<u8>, String>, pub report: serde_json::Value }` — `csv`의 `Err`는 보고서에 적을 사유 글.
    - `pub fn export_items(files: &[ExportFile], over60: bool, keep_checks: bool) -> Compared` — 파일마다: `Err(reason)` → `unreadable_item("CSV", basis, reason)` 한 줄, `Ok(bytes)` → `parse_csv`가 실패하면 `unreadable_item("CSV", basis, REASON_CSV_UNREADABLE)`(줄이 너무 많으면 `REASON_CSV_TOO_MANY_ROWS`), 성공하면 `compare_csv`. 파일 순서대로 잇는다.
    - `pub fn exports_csv(checks: &[CellCheck]) -> String` — 머리 `file,basis,bundle,row,column,file_value,report_value,same`, 칸에 쉼표·따옴표·줄바꿈이 있으면 따옴표로 싸고 따옴표는 겹쳐 쓴다. `same`은 `true`·`false`.
    - `pub const REASON_CSV_UNREADABLE: &str = "CSV를 읽지 못함";` · `pub const REASON_CSV_TOO_MANY_ROWS: &str = "CSV 줄이 너무 많음";`(`ReadError::TooManyRows`일 때)
    - `exports_csv`는 `=`·`+`·`-`·`@`·탭·CR로 시작하는 칸 앞에 `'`를 붙인다(대상이 준 글자가 스프레드시트에서 수식으로 읽히지 않게).
  - `driver.rs`:
    - `pub fn export_plan(spec: &CaseSpec) -> Vec<ExportFetch>`, `pub struct ExportFetch { pub basis: &'static str, pub query: &'static str, pub reuse: Option<String> }` — 유지 구간이 없는 시험: `[{ basis: "", query: "", reuse }]`. 유지 구간 시험: `[{ "whole", "?basis=whole", reuse }, { "steady", "?basis=steady", reuse }]`. `reuse`는 `report_queries(spec)`에 같은 질의 글을 가진 열쇠가 있으면 그 열쇠, 없으면 `None`(없는 시험은 그 질의로 리포트를 더 받는다 — spec R2).
    - `pub async fn get_bytes(c: &reqwest::Client, url: &str) -> Result<Vec<u8>, String>` — 상태가 성공이 아니면 `Err(format!("HTTP {}", code))`, 본문은 지금의 `read_body`로 읽는다(`MAX_BODY`를 넘으면 `TOO_LARGE`의 글 = `응답이 너무 큼`), 연결 오류는 `rest_error_text`의 글.
    - `Bounds`에 `pub dump_exports: bool`(기본 거짓).
    - `CaseResult`에 `pub export_checks: Vec<CellCheck>`(`Bounds::dump_exports`가 참이고 비교한 시험일 때만 찬다).
  - `main.rs`: `--dump-exports`(도움말: `시험별로 내보낸 파일과 리포트를 맞댄 칸을 exports-<시험 id>.csv로 함께 쓴다.`). 플래그가 있으면 비교한 시험마다 `exports-<시험 id>.csv`를 쓴다.

**구동부의 순서(`execute`와 `run_suite_with`):**

1. `execute`가 리포트를 다 받은 뒤 `export_plan(spec)`을 돈다. 항목마다: `reuse`가 `None`이면 `GET {base}/api/runs/{run_id}/report{query}`로 리포트를 더 받는다(실패는 지금의 리포트 실패와 같게 `fail(Some(&run_id), "리포트를 읽지 못함: …")` — 시험이 「실행 실패」가 된다. 고른 결정이다: 맞댈 리포트가 없으면 파일 줄을 만들 수 없고, 리포트를 못 받는 것은 지금도 실행 실패다. spec R4는 파일만 다룬다). 이어서 `GET {base}/api/runs/{run_id}/report.csv{query}`를 받는다. 이 실패는 시험을 실패시키지 않는다 — `Err(사유)`로 담는다: `get_bytes`가 준 `Err` 글 그대로.
2. `Executed`에 `exports: Vec<ExportFile>`를 더한다. 더 받은 리포트는 `Executed::reports`에 넣지 않는다(기존 비교가 보는 맵을 바꾸지 않는다).
3. `run_suite_with`에서 비교 결과가 `CaseOutcome::Compared(items)`일 때만 `export_items(&e.exports, spec.over60, bounds.dump_exports)`의 `items`를 `items` 뒤에 잇고 `checks`를 `CaseResult::export_checks`에 둔다. 「실행 실패」·「돌리지 않음」은 줄도 `checks`도 없다(spec R3).
4. 파일을 받는 클라이언트는 `execute`가 받은 `c`(= `client_with_timeout`으로 만든 것) 그대로다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`exports_test.rs`에(공유 정본의 `report()`·`CSV`를 쓴다):

```rust
use handicap_verify::exports::{ExportFile, REASON_CSV_UNREADABLE, export_items, exports_csv};

fn file(basis: &'static str, csv: Result<&str, &str>) -> ExportFile {
    ExportFile {
        basis,
        csv: csv.map(|s| s.as_bytes().to_vec()).map_err(str::to_string),
        report: report(),
    }
}

#[test]
fn export_items_two_bases_in_order() {
    let out = export_items(&[file("whole", Ok(CSV)), file("steady", Ok(CSV))], false, true);
    let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 CSV · 스텝 표와 전체 줄",
            "run 전체 기준 CSV · 준비 스텝 블록",
            "run 전체 기준 CSV · 응답 시간 기준 줄",
            "유지 구간 기준 CSV · 스텝 표와 전체 줄",
            "유지 구간 기준 CSV · 준비 스텝 블록",
            "유지 구간 기준 CSV · 응답 시간 기준 줄",
        ]
    );
    assert!(out.items.iter().all(|i| i.verdict == Verdict::Match));
    assert_eq!(out.checks.len(), 2 * 43);
}

#[test]
fn export_items_unreadable() {
    for (csv, reason) in [
        (Err("HTTP 404"), "HTTP 404"),
        (Ok("a,\"b\n"), REASON_CSV_UNREADABLE),
    ] {
        let out = export_items(&[file("", csv)], true, true);
        assert_eq!(out.items.len(), 1, "{reason}");
        assert_eq!(out.items[0].label, "CSV · 파일을 읽지 못함");
        assert_eq!(out.items[0].note.as_deref(), Some(reason));
        assert!(out.checks.is_empty());
    }
}

#[test]
fn exports_csv_text() {
    let out = export_items(&[file("", Ok(CSV))], false, true);
    let text = exports_csv(&out.checks);
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("file,basis,bundle,row,column,file_value,report_value,same")
    );
    assert_eq!(text.lines().count(), 1 + 43);
    assert!(text.contains("csv,,스텝 표와 전체 줄,*,max_ms,7.001,7.001,true\n"));
}

#[test]
fn exports_csv_guards_formula_cells() {
    let csv = CSV.replace("*,30,13", "=HYPERLINK(1),1,0,,,,,,,,,\n*,30,13");
    let out = export_items(&[file("", Ok(&csv))], false, true);
    let text = exports_csv(&out.checks);
    assert!(text.contains(",'=HYPERLINK(1),"), "{text}");
    assert!(!text.contains(",=HYPERLINK"), "{text}");
}

#[test]
fn export_items_too_many_rows() {
    use handicap_verify::exports::{MAX_CSV_ROWS, REASON_CSV_TOO_MANY_ROWS};
    let big = "x\n".repeat(MAX_CSV_ROWS + 1);
    let out = export_items(&[file("", Ok(&big))], false, true);
    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].note.as_deref(), Some(REASON_CSV_TOO_MANY_ROWS));
}

#[test]
fn exports_csv_quotes_fields() {
    let evil = "a,b\"c";
    let csv = CSV.replace("*,30,13", &format!("\"a,b\"\"c\",1,0,,,,,,,,,\n*,30,13"));
    let out = export_items(&[file("", Ok(&csv))], false, true);
    let text = exports_csv(&out.checks);
    assert!(text.contains("\"a,b\"\"c\""), "{text}");
    assert_eq!(parse_csv(text.as_bytes()).unwrap().iter().filter(|r| r.first().is_some_and(|c| c == "csv") && r[3] == evil).count(), 1);
}
```

`driver_test.rs`에(`cases::{suite, Suite}`는 이미 들여와 있다 — 없으면 더한다):

```rust
#[test]
fn export_plan_reuses_or_fetches() {
    use handicap_verify::driver::export_plan;
    let short = suite(Suite::Short);
    let by = |id: &str| short.iter().find(|s| s.id == id).unwrap();

    let fixed = export_plan(by("fixed"));
    assert_eq!(fixed.len(), 1);
    assert_eq!((fixed[0].basis, fixed[0].query), ("", ""));
    assert_eq!(fixed[0].reuse.as_deref(), Some(""));

    // 표본을 이름 붙여 받는 시험은 표본 인자 없는 리포트를 더 받는다.
    let errors = export_plan(by("errors"));
    assert_eq!((errors[0].basis, errors[0].query), ("", ""));
    assert_eq!(errors[0].reuse, None);

    let steady = export_plan(by("steady"));
    let got: Vec<(&str, &str, Option<&str>)> = steady
        .iter()
        .map(|f| (f.basis, f.query, f.reuse.as_deref()))
        .collect();
    assert_eq!(
        got,
        [("whole", "?basis=whole", None), ("steady", "?basis=steady", None)]
    );
}
```

(`fixed`의 표본 목록에 `""`가 있고 `errors`·`steady`에 없다는 것은 `grep -n 'samples' crates/verify/src/cases.rs`로 본다. 테스트가 다르게 나오면 테스트를 고치지 말고 멈춰 보고한다.)

`driver_test.rs`에 받기 경로 테스트 셋(응답 하나를 돌려주고 닫는 작은 서버 — 이 파일에 이미 있는 스텁 도우미로 같은 일을 할 수 있으면 그것을 쓴다):

```rust
async fn serve_once(head: String, body_len: usize) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = s.read(&mut buf).await;
        let _ = s.write_all(head.as_bytes()).await;
        let chunk = vec![b'x'; 64 * 1024];
        let mut left = body_len;
        while left > 0 {
            let n = left.min(chunk.len());
            if s.write_all(&chunk[..n]).await.is_err() {
                break;
            }
            left -= n;
        }
        let _ = s.shutdown().await;
    });
    format!("http://{addr}/api/runs/x/report.csv")
}

#[tokio::test]
async fn get_bytes_http_error_is_a_reason() {
    use handicap_verify::driver::get_bytes;
    let url = serve_once(
        "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string(),
        0,
    )
    .await;
    assert_eq!(get_bytes(&reqwest::Client::new(), &url).await, Err("HTTP 404".to_string()));
}

#[tokio::test]
async fn get_bytes_reads_a_body() {
    use handicap_verify::driver::get_bytes;
    let url = serve_once(
        "HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\n".to_string(),
        5,
    )
    .await;
    assert_eq!(get_bytes(&reqwest::Client::new(), &url).await, Ok(b"xxxxx".to_vec()));
}

#[tokio::test]
async fn get_bytes_stops_at_max_body() {
    use handicap_verify::driver::{MAX_BODY, get_bytes};
    // 길이를 알리지 않고 MAX_BODY + 1바이트를 흘려보낸다 — 읽으면서 세는 상한이 걸려야 한다.
    let url = serve_once(
        "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n".to_string(),
        MAX_BODY + 1,
    )
    .await;
    assert_eq!(
        get_bytes(&reqwest::Client::new(), &url).await,
        Err("응답이 너무 큼".to_string())
    );
}
```

`cli_test.rs`의 `help_exits_0`에 한 줄: `assert!(text.contains("--dump-exports"), "{text}");`

`crates/controller/tests/measurement_truth_test.rs`의 `short_suite_matches_truth` 안, `for c in &r.cases {` 고리의 맨 앞에:

```rust
        let exports: Vec<&Item> = compared(c)
            .iter()
            .filter(|i| i.section.as_deref() == Some(handicap_verify::exports::SECTION_EXPORTS))
            .collect();
        let want: &[&str] = if c.id == "steady" {
            &[
                "run 전체 기준 CSV · 스텝 표와 전체 줄",
                "run 전체 기준 CSV · 응답 시간 기준 줄",
                "유지 구간 기준 CSV · 스텝 표와 전체 줄",
                "유지 구간 기준 CSV · 응답 시간 기준 줄",
            ]
        } else {
            &["CSV · 스텝 표와 전체 줄", "CSV · 응답 시간 기준 줄"]
        };
        let labels: Vec<&str> = exports.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, want, "{}", c.id);
        for i in &exports {
            assert_eq!(i.verdict, Verdict::Match, "{}: {} {:?}", c.id, i.label, i.details);
            assert!(i.cells.is_some_and(|n| n > 0), "{}: {}", c.id, i.label);
        }
```

(짧은 판 여섯 시험에는 준비 스텝이 없으므로 「준비 스텝 블록」 줄이 없다. `Verdict`가 이 파일에 들여와 있지 않으면 `use`에 더한다.)

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 컴파일 실패(`ExportFile` 없음).

- [ ] **Step 3: `exports.rs`에 `ExportFile`·`export_items`·`exports_csv`·`REASON_CSV_UNREADABLE`을 쓴다**

- [ ] **Step 4: `driver.rs`에 `ExportFetch`·`export_plan`·`Bounds::dump_exports`·`CaseResult::export_checks`·`Executed::exports`를 더하고 위 「구동부의 순서」대로 잇는다**

`get_bytes`는 `get_json` 옆에 둔다. `CaseResult {` 리터럴은 `run_suite_with` 한 곳과 `report_test.rs` 한 곳이다 — 테스트 쪽은 `export_checks: Vec::new()`를 채운다. 테스트의 `Bounds {` 리터럴은 모두 `..Bounds::default()`라 고칠 것이 없다.

- [ ] **Step 5: `main.rs`에 `--dump-exports`를 더한다**

`Args`에 `dump_exports: bool`, `Bounds { dump_exports: args.dump_exports, .. }`로 넘긴다. `write_outputs`에서 `c.export_checks`가 비지 않은 시험마다 `out.join(format!("exports-{}.csv", c.id))`에 `exports_csv(&c.export_checks)`를 쓴다. `Bounds`를 만드는 자리는 `grep -n 'Bounds {' crates/verify/src/main.rs`로 찾는다.

- [ ] **Step 6: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0. `driver_test.rs`의 가짜 대상은 부하를 내지 않아 그 테스트들의 비교 결과는 「실행 실패」다 — 내보낸 파일 줄은 「비교한 시험」에만 붙으므로 거기에는 줄이 붙지 않고 기존 단언도 그대로여야 한다. 깨지는 단언이 있으면 멈춰 보고한다. 줄이 실제로 붙는 것은 아래 컨트롤러 테스트가 본다.

Run: `cargo build -p handicap-worker`, 이어서 `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: 종료 코드 0 — 짧은 판 여섯 시험 모두에서 CSV 줄이 「일치」.

여기서 CSV 줄이 「불일치」로 나오면 **고치려 들지 말고 멈춘다.** `details`의 글(어느 줄·어느 칸·두 값)을 그대로 보고한다. 검증 도구의 규칙이 spec과 다르게 쓰였는지, 컨트롤러의 파일이 리포트와 실제로 다른지를 orchestrator가 가른다.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 7: 커밋**

`git add crates/verify/src/exports.rs crates/verify/src/driver.rs crates/verify/src/main.rs crates/verify/tests/exports_test.rs crates/verify/tests/driver_test.rs crates/verify/tests/cli_test.rs crates/verify/tests/report_test.rs crates/controller/tests/measurement_truth_test.rs`, 메시지 `feat(verify): 시험마다 report.csv를 받아 맞대고 --dump-exports로 남기기 (verify-export A3)`.

---

### Task 4: 보고서와 `raw.json`

**Files:**
- Modify: `crates/verify/tests/report_test.rs`
- Modify: `crates/verify/src/report.rs`

**Interfaces:**
- Consumes: `Item::cells`·`Item::details`, `exports::SECTION_EXPORTS`.
- Produces: 보고서의 「내보낸 파일」 소제목 아래 줄 모양, `raw.json` 항목의 `cells`·`details`, 보고서 글 셋.

**그리는 법:**

- 소제목 줄은 지금 코드가 `section`이 바뀔 때 그리는 `<tr class="sub">` 그대로다 — 새 코드가 필요 없다.
- 묶음 줄(`cells`가 `Some`)과 읽지 못한 파일 줄은 `lower`·`upper`가 없으므로 지금의 「한계 칸 둘을 합친 칸에 `note`」 경로를 탄다 — 「맞댄 칸 n」 또는 사유 글이 그 칸에 놓인다. 새 코드가 필요 없다.
- `details`가 비지 않은 줄은 그 줄 바로 아래에 덧말 줄을 그린다: 지금 `second_note`가 그리는 것과 같은 `<tr class="note-row[ fail]"><td colspan="…">` 한 줄이고, 그 안에 `details`의 글마다 `<div class="note">…</div>` 하나씩(각각 `esc`). 윗줄의 `<tr>`에는 `has-note` 클래스가 붙는다. `second_note`와 `details`가 둘 다 있는 줄은 없다.
- `raw.json`: 항목마다 `"cells": i.cells`(없으면 `null`), `"details": i.details`(빈 배열 포함).
- 「결과 해석의 범위와 한계」의 첫 문장에 붙는 `confirmed_extra`에, 내보낸 파일 줄이 하나 이상 있으면 ` 내려받은 CSV의 숫자가 리포트의 값과 같았다.`를 더한다(다른 덧붙임들 뒤에). 불일치가 하나라도 있는 보고서에서는 `confirmed_text`가 덧붙임 글을 통째로 쓰지 않으므로 「모두 일치」를 따로 보지 않는다.
- 「측정 정의」에 한 항목을 더한다(내보낸 파일 줄이 하나라도 있는 보고서에만) — 이름 `내보낸 파일`, 글:
  `시험마다 그 run의 CSV를 내려받아 같은 기준의 리포트 값과 칸 하나하나 맞댄다. 허용 폭은 없다. 행 하나는 파일의 한 묶음이고 값은 어긋난 칸 수이다. 리포트에 있는 줄이 파일에 없거나 리포트에 없는 줄이 파일에 있어도 어긋난 칸으로 센다. 파일은 늘 그 run의 기본 표본(통과한 요청) 기준이다. 맞댄 칸 하나하나는 --dump-exports를 주면 exports-<시험 id>.csv에 남는다.`
- 「이 결과만으로 판단할 수 없는 것」 문장의 `CSV·XLSX·인쇄 숫자와 리포트 API의 일치` 자리를 `{export_phrase}`로 바꾼다. 내보낸 파일 줄이 하나라도 있으면:
  `XLSX·비교 내보내기·계단 내보내기·진단 내보내기·인쇄 숫자와 리포트의 일치, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)`
  하나도 없으면 지금 글 그대로(`CSV·XLSX·인쇄 숫자와 리포트 API의 일치`).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `report_test.rs`

이 파일의 기존 도우미(`item(…)`과 `SuiteResult`를 짓는 함수 — `grep -n '^fn ' crates/verify/tests/report_test.rs`로 이름을 본다)로 시험 하나짜리 결과를 짓고, 그 시험의 줄 끝에 아래 세 줄을 붙여 `render_html`·`raw_json`을 부른다.

```rust
fn export_rows() -> Vec<Item> {
    use handicap_verify::exports::{compare_csv, parse_csv, unreadable_item};
    let report = serde_json::json!({
        "summary": { "count": 2, "errors": 0 },
        "steps": [{ "step_id": "01HX0000000000000000000011", "count": 2, "error_count": 0 }],
        "sample": { "default": "all" }
    });
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let good = format!("{head}01HX0000000000000000000011,2,0,,,,,,,,,\n*,2,0,,,,,,,,,\n");
    let bad = format!("{head}01HX0000000000000000000011,3,0,,,,,,,,,\n<script>x</script>,1,0,,,,,,,,,\n*,2,0,,,,,,,,,\n");
    let mut rows = compare_csv(&parse_csv(good.as_bytes()).unwrap(), &report, "", false, false).items;
    rows.extend(compare_csv(&parse_csv(bad.as_bytes()).unwrap(), &report, "steady", false, false).items);
    rows.push(unreadable_item("CSV", "whole", "HTTP 404"));
    rows
}
```

(리포트에 `stats`가 없으므로 통계 칸은 빈 칸이 옳다. `good`은 묶음 줄 하나 「일치」·맞댄 칸 22, `bad`는 어긋난 칸 2.)

단언:

```rust
#[test]
fn export_section_rows() {
    let html = /* export_rows()를 붙인 결과의 render_html */;
    assert!(html.contains(">내보낸 파일</td></tr>"));
    assert!(html.contains("맞댄 칸 22"));
    assert!(html.contains("<div class=\"note\">01HX0000000000000000000011 · count: 파일 3, 리포트 2</div>"));
    assert!(html.contains("HTTP 404"));
}

#[test]
fn export_details_are_escaped() {
    let html = /* 같은 결과 */;
    assert!(!html.contains("<script>x</script>"));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;: 리포트에 없는 줄"));
}

#[test]
fn export_rows_in_raw_json() {
    let raw = /* 같은 결과의 raw_json */;
    let items = raw["cases"][0]["items"].as_array().unwrap();
    let good = items.iter().find(|i| i["label"] == "CSV · 스텝 표와 전체 줄").unwrap();
    assert_eq!(good["cells"], 22);
    assert_eq!(good["details"], serde_json::json!([]));
    let bad = items.iter().find(|i| i["label"] == "유지 구간 기준 CSV · 스텝 표와 전체 줄").unwrap();
    assert_eq!(bad["details"].as_array().unwrap().len(), 2);
    // 내보낸 파일 줄이 아닌 줄에는 cells가 null, details가 빈 배열이다.
    assert!(items[0].as_object().unwrap().contains_key("cells"));
    assert_eq!(items[0]["cells"], serde_json::Value::Null);
    assert_eq!(items[0]["details"], serde_json::json!([]));
}

#[test]
fn export_texts() {
    let with = /* export_rows()를 붙인 결과의 render_html */;
    assert!(with.contains("<dt>내보낸 파일</dt>"));
    assert!(with.contains("XLSX·비교 내보내기·계단 내보내기·진단 내보내기·인쇄 숫자와 리포트의 일치, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)"));
    assert!(!with.contains("CSV·XLSX·인쇄 숫자와 리포트 API의 일치"));
    let all_match = /* 「일치」인 내보낸 파일 줄만 붙인 결과(export_rows()의 첫 줄만)의 render_html */;
    assert!(all_match.contains(" 내려받은 CSV의 숫자가 리포트의 값과 같았다."));
    let without = /* `all_match`와 같은 바탕(모든 줄이 「일치」)에서 내보낸 파일 줄만 뺀 결과의 render_html */;
    assert!(!without.contains("<dt>내보낸 파일</dt>"));
    assert!(without.contains("CSV·XLSX·인쇄 숫자와 리포트 API의 일치"));
    assert!(!without.contains("내려받은 CSV의 숫자가"));
}
```

`raw["cases"][0]["items"]`의 경로는 지금 `raw_json`의 모양을 따른다(`grep -n '"cases"' crates/verify/src/report.rs`로 확인하고 다르면 경로만 맞춘다). `/* … */` 자리는 이 파일의 기존 도우미로 채운다 — 기존 테스트가 `render_html`을 부르는 모양을 그대로 따른다.

표본 보고서(`VERIFY_SAMPLE_OUT` — `grep -n 'VERIFY_SAMPLE_OUT' crates/verify/tests/report_test.rs`)에도 시험 하나에 내보낸 파일 줄을 넣는다: 「일치」 묶음 줄 셋, 어긋난 칸이 25개인 묶음 줄 하나(덧말 20줄 + 「보이지 않은 나머지 5칸」, 그 가운데 한 줄은 64자를 꽉 채운 글), 읽지 못한 파일 줄 하나. 줄은 `compare_csv`·`unreadable_item`으로 만든다(손으로 `Item`을 짓지 않는다).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test report_test export_`
Expected: `export_section_rows`·`export_details_are_escaped`·`export_rows_in_raw_json`·`export_texts` 실패(덧말 줄·`cells`·글이 없음).

- [ ] **Step 3: `report.rs`를 고친다** — 위 「그리는 법」대로. 덧말 줄은 `item_row`의 `second_note`를 그리는 자리에 `details` 갈래를 더한다.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0. 「판단할 수 없는 것」 문장을 통째로 단언하는 기존 테스트는 내보낸 파일 줄이 없는 결과를 쓰므로 그대로 통과해야 한다 — 깨지면 멈춰 보고한다.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 5: 커밋**

`git add crates/verify/src/report.rs crates/verify/tests/report_test.rs`, 메시지 `feat(verify): 보고서의 「내보낸 파일」 줄과 raw.json (verify-export A4)`.

---

### Task 5: 실제 내보내기 함수와 맞대기 · 문서

**Files:**
- Modify: `crates/controller/tests/measurement_truth_test.rs`
- Modify: `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`

**Interfaces:**
- Consumes: `handicap_controller::export::report_to_csv`, `handicap_controller::report::ReportJson`, `handicap_verify::exports::{parse_csv, compare_csv}`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `measurement_truth_test.rs`

spec R25 ②가 꼽은 모양 가운데 CSV에 실리는 것(준비 스텝 · 60초 넘는 정수 ms · 통과한 요청이 없는 스텝 · 잘림 표시)을 담은 — 분기·진단·유지 구간의 다른 기준은 CSV에 실리지 않으므로 조각 B의 XLSX 테스트가 맡는다 — 리포트를 JSON으로 짓고 `serde_json::from_value::<ReportJson>`으로 읽어 컨트롤러의 `report_to_csv`에 넣는다. 같은 리포트를 `serde_json::to_value`로 되돌린 것과 그 CSV를 검증 도구에 넣는다.

```rust
fn export_fixture() -> handicap_controller::report::ReportJson {
    // Step 3에서 채운다.
    todo!()
}

#[test]
fn real_report_to_csv_matches_verify() {
    use handicap_verify::exports::{compare_csv, parse_csv};
    let report = export_fixture();
    let bytes = handicap_controller::export::report_to_csv(&report);
    let rows = parse_csv(&bytes).expect("컨트롤러가 낸 CSV를 읽는다");
    let json = serde_json::to_value(&report).unwrap();
    let items = compare_csv(&rows, &json, "", true, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "CSV · 스텝 표와 전체 줄",
            "CSV · 준비 스텝 블록",
            "CSV · 응답 시간 기준 줄",
            "CSV · 전체 줄의 최대",
            "CSV · 전체 줄의 잘림 표시",
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }

    // 리포트 쪽 값 하나를 바꾸면 그 묶음이 불일치다.
    let mut other = json.clone();
    other["steps"][0]["count"] = serde_json::json!(json["steps"][0]["count"].as_u64().unwrap() + 1);
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(items[0].verdict, Verdict::Mismatch);
    assert_eq!(items[0].measured, 1.0);
    let mut other = json.clone();
    other["setup"]["steps"][0]["p95_ms"] = serde_json::json!(59_999);
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(items[1].verdict, Verdict::Mismatch);
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-controller --test measurement_truth_test real_report_to_csv_matches_verify`
Expected: `todo!()`에서 패닉.

- [ ] **Step 3: `export_fixture`를 채운다**

리포트는 `serde_json::json!`으로 짓는다. `ReportJson`·`ReportSummary`·`ReportStep`·`SetupReport`·`SetupStepReport`·`LatencyStats`·`SampleBlock`·`LatencyBasisBlock`·`ReportRun`의 필수 칸은 `crates/controller/src/report.rs`·`latency_stats.rs`·`sample.rs`·`latency_basis.rs`의 구조체 정의에서 읽는다(`#[serde(default)]`가 없는 칸은 모두 준다). 담아야 하는 값:

- 스텝 둘: 첫째는 `count` 20·`error_count` 3·`stats` 있음, 둘째는 `count` 10·`error_count` 10·`stats` 있음(통과한 요청이 없어 파일에서 빈 칸).
- `summary`: `count` 30·`errors` 13, `stats.max_us` 60,000,000·`stats.capped` 참.
- `sample`: `selected`·`default` 모두 `passed`, `split` 참.
- `latency_basis.selected`: `body`.
- `setup`: `ok` 5·`failed` 1·`interrupted` 0, 스텝 하나(`count` 6·`errors` 1·`p50_ms` 12·`p95_ms` 70,000·`max_ms` 70,000).
- `windows`·`status_distribution`·`if_breakdown` 등 CSV에 안 실리는 칸은 빈 값으로.

`from_value`가 실패하면 그 오류 글이 빠진 칸 이름을 알려 준다 — 그 칸을 채운다.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo test -p handicap-controller --test measurement_truth_test real_report_to_csv_matches_verify`
Expected: PASS.

여기서 「불일치」가 나오면 **검증 도구의 규칙이나 테스트의 기대값을 고쳐 맞추지 말고 멈춘다** — 실제 내보내기 코드와 spec이 적은 약속이 다르다는 뜻이다. `details`를 그대로 보고한다.

- [ ] **Step 5: 문서를 쓴다**

`docs/dev/measurement-verification.md` 끝에 절 「내보낸 파일(verify-export 조각 A)」을 더한다. 담는 것: 무엇을 맞대는가(spec §2의 사슬 한 문단) · 묶음 셋과 칸을 맞대는 약속(spec R10–R13의 CSV 몫을 표로) · 줄·칸이 어긋나는 여섯 가지와 세는 법 · 읽지 못한 파일의 사유 글(「HTTP <코드>」·「응답이 너무 큼」·「CSV를 읽지 못함」·「CSV 줄이 너무 많음」, 연결 오류는 `rest_error_text`의 글) · `--dump-exports`와 `exports-<시험 id>.csv`의 칸 · 보지 않는 것(spec §6). 실측 숫자 자리는 `<!-- 실측: Task 6 -->` 한 줄로 비워 둔다(Task 6이 채운다).

`crates/verify/CLAUDE.md`에 두 줄을 더한다:

- `**내보낸 파일은 정답 서버가 아니라 리포트 JSON과 맞대고 허용 폭이 없다** — 파일은 리포트 값을 옮겨 적은 것이다. 어긋나면 규칙을 느슨하게 하지 말고 `--dump-exports`로 그 칸을 떼어 보고한다. 파일은 늘 기본 표본이라 표본 인자 없는 리포트와 맞댄다(`export_plan`). (verify-export)`
- `**파일에서 온 글자는 `clip_text`를 거쳐서만 보고서·터미널·`raw.json`에 싣는다** — 묶음마다 한 줄이고 어긋난 칸은 `EXTRA_ROWS`개까지다. 라이브러리의 오류 글자는 싣지 않고 정해 둔 사유 글만 쓴다. (verify-export)`

- [ ] **Step 6: 커밋**

`git add crates/controller/tests/measurement_truth_test.rs docs/dev/measurement-verification.md crates/verify/CLAUDE.md`, 메시지 `test(verify): 실제 report_to_csv와 맞대기, 문서 (verify-export A5)`.

---

### Task 6: 실측 · 라이브 · 모양 (orchestrator가 직접 한다 — subagent에 넘기지 않는다)

**Files:**
- Modify: `docs/dev/measurement-verification.md`(실측 숫자)

- [ ] **Step 1: 전체 판 3번** — `just verify-measurement --out <스크래치 폴더>/export-a-1`(2·3도). 각각 종료 코드 0, 터미널 한 줄의 항목 수가 세 번 같은지, 내보낸 파일 줄이 모두 「일치」인지(`raw.json`에서 `section`이 「내보낸 파일」인 항목의 `verdict`를 센다). 길이(초)를 적는다. 한 번은 `--dump-exports`를 준다.

  어긋나면 덮지 않고 멈춰 `exports-<시험 id>.csv`와 함께 사용자에게 보고한다(spec R27).

- [ ] **Step 2: `--dump-exports` 결과를 연다** —
  - `exports-over60.csv`: `*` 줄 `max_ms`가 `60000.000`·`capped`가 `true`(US5). 보고서의 `over60` 시험에 「CSV · 전체 줄의 최대」·「CSV · 전체 줄의 잘림 표시」가 「일치」.
  - `exports-steady.csv`: `basis` 칸에 `whole`·`steady` 둘 다(US3). 두 기준의 `*` 줄 `count`가 서로 다른 값인지 본다(같으면 두 파일이 같은 기준을 담은 것일 수 있다 — 리포트 두 기준의 `summary.count`와 맞대어 확인).
  - `exports-setup.csv`: 묶음 `준비 스텝 블록`의 줄이 있다.
  - 세 파일과 `report.html`·`raw.json`에 절대 시각·호스트 이름·경로가 없는지 `grep`으로 본다(이 PC의 호스트 이름·사용자 이름·`/Users/`·`17[0-9]{8}`).

- [ ] **Step 3: 짧은 판 5번** — `cargo nextest run -p handicap-controller --test measurement_truth_test`를 5번. 모두 종료 코드 0.

- [ ] **Step 4: 붙기 방식 한 번** — `cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify` 뒤 워크트리 자체 바이너리로 컨트롤러를 띄우고(`./target/release/controller --db <스크래치>/attach.db --rest 127.0.0.1:<빈 포트> --grpc 127.0.0.1:<빈 포트> --worker-bin target/release/worker` — 포트는 `lsof`로 빈 것을 확인) `./target/release/handicap-verify --controller http://127.0.0.1:<포트> --suite short --out <스크래치 폴더>/export-a-attach`. 내보낸 파일 줄이 「일치」. 끝나면 `pgrep -f "target/release/controller --db <스크래치>/attach.db"`로 내 프로세스만 끈다.

- [ ] **Step 5: 되돌려 확인(라이브, US4)** — `crates/controller/src/export.rs`의 `report_to_csv`에서 스텝 줄의 `s.count.to_string()`을 Edit으로 `(s.count + 1).to_string()`으로 바꾸고 릴리즈 빌드해 `./target/release/handicap-verify --spawn … --worker-bin … --suite short --out <스크래치 폴더>/export-a-teeth`를 돌린다. 기대: 종료 코드 1, 모든 시험의 「CSV · 스텝 표와 전체 줄」이 「불일치」, 덧말에 `count: 파일 <n+1>, 리포트 <n>`. Edit으로 되돌리고 `git diff --stat crates/controller/src`가 비었는지 본 뒤 다시 빌드한다. **커밋하지 않는다.**

- [ ] **Step 6: 모양** — Step 1의 `report.html` 하나와 Step 5의 불일치 보고서, 표본 보고서(`VERIFY_SAMPLE_OUT=<폴더> cargo test -p handicap-verify --test report_test -- --ignored`)를 인쇄 규칙을 입힌 폭 718px 창과 화면 규칙 폭 718px·1,280px 창에서 연다. 잰다: `scrollWidth > clientWidth`인 칸 수, 판 오른쪽을 넘는 요소 수, 표 수와 가장 많은 행 수, 덧말 20줄 + 나머지 줄의 높이. 넘치면 멈춰 보고한다(새 CSS는 목업부터).

- [ ] **Step 7: 문서에 실측을 적는다** — `docs/dev/measurement-verification.md`의 `<!-- 실측: Task 6 -->` 자리에: 전체 판 3번의 항목 수·일치 수·길이, 짧은 판 5번의 결과, 붙기 방식 결과, 되돌려 확인의 종료 코드와 덧말 한 줄, 모양을 잰 숫자. 지금 값(830항목 · 502초)과의 차이를 적는다. 1절의 「전체 판 … 항목」 숫자가 있으면 새 값으로 고친다.

- [ ] **Step 8: 커밋**

`git add docs/dev/measurement-verification.md`, 메시지 `docs(verify): 내보낸 파일 실측값 (verify-export A6)`.

---

## 마무리에서 할 것 (`/finish-slice` — task가 아니다)

- `security-reviewer`를 grep 결과와 상관없이 돌린다(spec §7 — 대상이 준 파일을 읽는 새 자리).
- roadmap §B에 적는다: 화면에서 표본을 바꿔도 내려받은 파일은 늘 기본 표본이라는 제품 쪽 물음(spec §6) · 조각 B(XLSX)가 남았다는 것 · ③c의 다음 슬라이스 둘(비교 내보내기 → 인쇄) · 더 받는 리포트의 실패를 「실행 실패」로 둔 결정.
- 이 조각의 결과(`raw.json`)를 `scripts/measurement-tolerances.py`에 넣지 않는다 — 허용 폭 상수가 없고, 「CSV · 전체 줄의 최대」(ms 단위 기대값 줄)가 불일치한 실행에서는 본문 차이 모음에 섞인다.
- spec R29의 전제(v0.19.0에 `report.csv` 주소가 있다)는 v0.19.0의 `crates/controller/src/app.rs` 75행으로 확인했다. `MIN_VERSION`은 올리지 않는다.
