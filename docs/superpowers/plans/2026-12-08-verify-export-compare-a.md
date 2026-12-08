# verify-export-compare 조각 A 구현 계획 — 비교 시험 · `compare.csv` · 보고서

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`가 같은 시나리오로 run을 둘이나 셋 만드는 비교 시험 넷을 돌리고, 기준 run을 바꿔 가며 받은 `compare.csv`의 run별 값과 변화율을 run마다의 리포트 JSON과 맞대어 보고서·`raw.json`·`--dump-exports`에 싣는다.

**Architecture:** 새 모듈 `crates/verify/src/exports_compare.rs`가 입출력 없는 순수 함수 셋을 갖는다 — 리포트 JSON에서 지표 값 읽기, 변화율 가르기(약속한 식을 `f64`로 따로 계산), 읽은 CSV 줄을 기다리는 줄·칸과 양쪽 방향으로 맞대기. 읽기(`exports::parse_csv`)와 맞대기 그릇(`Bundle`·`CellCheck`·`Budget`)은 조각 A·B의 것을 그대로 쓴다. 시험 정의는 `CaseSpec`에 `compare: Option<CompareDef>`를 더해 나타내고, 구동부(`driver.rs`)는 그 칸이 있으면 run 여럿을 차례로 돌린 뒤 정답 서버 대조 없이 파일 줄만 낸다.

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json. 새 의존 없음. `handicap-*`·`hyper`·`hdrhistogram`·`csv` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md`(US 블록·R 번호의 원천). 이 plan은 §3.0의 조각 A — R1–R9, R10의 CSV 묶음, R11–R19의 CSV 몫, R20, R21의 CSV 몫, R22–R24, R25의 A 갈래, §5. `compare.xlsx`는 받지도 읽지도 않는다. 앞 spec = `docs/superpowers/specs/2026-12-07-verify-export-design.md`.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). 새 의존을 더하지 않는다.
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 허용 폭이 없다. 모든 칸은 정확히 같아야 한다. 구현·실측에서 파일과 리포트가 어긋나면 **규칙을 느슨하게 하거나 그 칸을 빼서 덮지 말고 멈춰서** `--dump-exports` 결과와 함께 사용자에게 보고한다(spec R23).
- 이미 있는 시험의 줄(라벨·순서·판정·허용 폭)은 바뀌지 않는다. 기존 테스트에서 허용하는 변화는 여섯뿐이다: ① `CaseSpec`·`CaseResult` 구조체 리터럴에 새 칸 채우기 ② 판의 시험 id 목록 단언에 `cmp_*` 넣기(P5의 여섯 곳) ③ 보고서 「이 결과만으로 판단할 수 없는 것」 문장을 통째로 단언하는 줄(Task 5의 글로) ④ 판의 항목 수·시험 수·`run_posts` 수를 단언하는 줄(Task 3·4에 적은 값으로) ⑤ 시험을 자리 번호로 집는 줄(`r.cases[5]`·`short[5]`)을 id로 찾게 바꾸기 ⑥ 정답 서버 대조를 전제로 판의 모든 시험을 도는 고리에서 비교 시험을 빼는 조건(`c.compare.is_none()`) 또는 그 고리의 예외 목록에 `cmp_*` 넣기. 그 밖의 기대값을 고쳐야 하면 멈춰 보고한다.
- 보고서·`raw.json`·`exports-*.csv`·터미널에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다. 파일에서 온 글자는 `exports::clip_text`를 거쳐서만 적는다(`Bundle`·`CellCheck::new`가 한다). 받은 파일 자체는 저장하지 않는다.
- 보고서의 줄 이름·덧말·덤프에서 run은 만든 순서의 자리(「run 1」)로 부른다. run id는 머리글에서 칸을 찾는 데 쓰고, 붙기 방식에서만 시험 블록 머리의 「· run …」와 `raw.json`의 `run_ids`에 싣는다(spec R22). 그 밖의 어디에도 싣지 않는다.
- 묶음마다 한 줄, 어긋난 칸은 `EXTRA_ROWS`(20)개까지.
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」·「돌리지 않음」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.
- 새 CSS 규칙을 더하지 않는다. 필요해지면 멈춰 보고한다(spec 머리 — 목업부터).

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-export-compare`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 코드는 Edit 도구로 고친다(python으로 고치지 않는다).
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. **기준 run이 가운데일 때의 칸 자리** — run 셋에서 기준이 run 2면 변화율 칸은 run 1·run 3의 것이고 run 2의 것은 없어야 한다. 칸을 자리가 아니라 머리글 글자로 찾는다(Task 2 `base_in_middle_matches`·`delta_header_for_base_is_extra`).
2. **대상이 CSV 대신 다른 것을 돌려줄 때** 죽지 않는다. HTTP 404·16 MiB를 넘는 본문은 그 기준의 파일에 「파일을 읽지 못함」 불일치 줄 하나가 나고 다른 기준의 줄은 그대로다(Task 2 `unreadable_file_one_line`, Task 4 `compare_file_404_is_one_line`). JSON 글자·빈 본문은 CSV로는 읽히므로 그 기준의 묶음 줄이 모두 불일치로 난다(Task 2 `json_text_is_all_mismatch`·`empty_body_is_mismatch`).
3. **run 하나가 `completed`가 아니게 끝날 때** 그 뒤 run을 만들지 않고 시험이 「실행 실패」가 되며 파일 줄은 없고 다음 시험은 돈다(Task 4 `second_run_failed_is_exec_failure`).
4. **리포트에 `summary`가 없거나 `steps`가 배열이 아닐 때** 죽지 않고 그 묶음에 불일치 한 줄(맞댄 칸 0)이 난다(Task 2 `report_without_summary`·`report_steps_not_array`).
5. **파일이 리포트와 같은 숫자인데 변화율이 다른 run을 기준으로 계산됐을 때** 「일치」로 끝나지 않는다(Task 2 `delta_from_wrong_base_is_mismatch`).

---

## 사실 확인 (plan을 쓰며 돌린 명령 — 디스패치 전에 다시 돌린다)

| # | 사실 | 명령 |
|---|---|---|
| P1 | `Bundle::new`는 라벨을 `file_label(basis, "CSV"\|"XLSX", name)`로 만든다. `Bundle`의 `file`·`name`·`basis`는 `&'static str`이다. | `grep -n 'pub(crate) struct Bundle' -A 16 crates/verify/src/exports.rs`, `grep -n 'pub(crate) fn new' -A 12 crates/verify/src/exports.rs` |
| P2 | 통계 칸 이름 ↔ 리포트 `stats`의 키는 `STAT_COLUMNS`(여덟)에 있다. 값 없음 규칙의 지금 구현은 `step_cells`다. | `grep -n 'pub(crate) const STAT_COLUMNS' -A 10 crates/verify/src/exports.rs`, `grep -n 'fn step_cells' -A 28 crates/verify/src/exports.rs` |
| P3 | 시나리오 만들기·고치기 응답은 `id`·`version`(정수)을 준다. 고치기 본문은 `yaml`·`version`. | `grep -n 'pub struct ScenarioResponse' -A 8 crates/controller/src/api/scenarios.rs`, `grep -n 'pub struct UpdateRequest' -A 4 crates/controller/src/api/scenarios.rs` |
| P4 | `http_yaml`은 시험 id가 `setup`일 때만 본 스텝 주소에 `&k={{token}}`을 붙인다. | `grep -n 'spec.id == "setup"' crates/verify/src/cases.rs` |
| P5 | 판의 시험 id 목록을 단언하는 곳은 여섯이다: 짧은 판 넷(`cases_test.rs:209`·`compare_test.rs:830`·`driver_test.rs:333`·`measurement_truth_test.rs:100`) + 전체 판 둘(`cases_test.rs`의 전체 목록, `compare_test.rs` `suite_shapes`의 전체 목록 — 짧은 판과 같은 테스트 안). | `grep -rn '"steady", "fanout_vu"' crates/verify/tests crates/controller/tests`, `grep -rn -B3 '"redirect",$' crates/verify/tests` |
| P9 | 판의 시험을 자리 번호로 집는 곳: `driver_test.rs`의 `r.cases[5]` 둘, `compare_test.rs` `condition_texts`의 `short[..]`. `run_posts == 5`를 단언하는 곳은 `driver_test.rs` 둘. | `grep -n 'r.cases\[5\]\|run_posts.load' crates/verify/tests/driver_test.rs`, `grep -n 'short\[' crates/verify/tests/compare_test.rs` |
| P10 | 보고서의 `has_exports`는 「내보낸 파일」 소제목의 항목이 있는 시험이 하나라도 있으면 참이고, 풀이 글·「말해 주는 것」 덧말·`export_phrase` 셋이 이것 하나로 갈린다. 덧말(`confirmed_extra`)은 판 전체가 일치일 때만 나온다. | `grep -n 'has_exports' crates/verify/src/report.rs`, `grep -n 'fn confirmed_text' -A 28 crates/verify/src/report.rs` |
| P11 | `parse_csv`는 `{"error":"x"}`를 칸 하나짜리 한 줄로, 빈 바이트를 빈 목록으로 **읽어 낸다**(실패가 아니다). | `grep -n 'pub fn parse_csv' -A 100 crates/verify/src/exports.rs` |
| P12 | `exports.rs`의 `header_index`·`lookup`·`REST_ROW`·`analyze_header`·`run_table`·`compare_row`는 비공개다. | `grep -n 'fn header_index\|fn lookup\|const REST_ROW\|fn analyze_header\|fn run_table\|fn compare_row' crates/verify/src/exports.rs` |
| P13 | `just`의 측정 검증 레시피는 `verify-measurement` 하나이고 짧은 판은 `just verify-measurement --suite short`다. | `grep -n 'verify-measurement' Justfile`, `grep -n 'suite short' docs/dev/measurement-verification.md` |
| P6 | `CaseSpec`을 필드를 모두 적어 만드는 곳은 `base` 하나다. | `grep -n 'CaseSpec {' crates/verify/src/*.rs crates/verify/tests/*.rs crates/controller/tests/*.rs` |
| P7 | `CaseResult`를 만드는 곳. | `grep -n 'CaseResult {' crates/verify/src/*.rs crates/verify/tests/*.rs crates/controller/tests/*.rs` |
| P8 | 구동부 테스트는 손으로 쓴 TCP 대역(`run_stub_with`)으로 컨트롤러를 흉내 낸다. | `grep -n 'async fn run_stub_with' -A 40 crates/verify/tests/driver_test.rs` |

## 파일 구성

| 파일 | 일 |
|---|---|
| `crates/verify/src/exports_compare.rs` (새로) | 지표 값 읽기 · 변화율 가르기 · `compare.csv` 맞대기 · 「기다린 갈래」 줄 |
| `crates/verify/src/exports.rs` | `Bundle::with_label` 하나 더하기, `header_index`·`lookup`·`REST_ROW`를 `pub(crate)`로 |
| `crates/verify/src/main.rs` | 붙기 방식 안내 글의 시나리오·run 수 |
| `crates/verify/src/cases.rs` | `CompareDef`, 비교 시험 넷, 판에 넣기 |
| `crates/verify/src/driver.rs` | `execute_compare`, `run_suite_with`의 갈래, `CaseResult` 새 칸 |
| `crates/verify/src/report.rs` | 비교 시험 블록 · 풀이 글 · 두 문장 · `raw.json`의 `run_ids` |
| `crates/verify/src/lib.rs` | `pub mod exports_compare;` |
| `crates/verify/tests/exports_compare_test.rs` (새로) | Task 1·2의 테스트 |
| `crates/verify/tests/cases_test.rs`·`driver_test.rs`·`report_test.rs` | Task 3·4·5의 테스트 |
| `crates/controller/tests/measurement_truth_test.rs` | Task 6 |
| `docs/dev/measurement-verification.md`·`crates/verify/CLAUDE.md` | Task 7 |

---

### Task 1: 지표 값과 변화율 (순수 함수)

**Files:**
- Create: `crates/verify/src/exports_compare.rs`, `crates/verify/tests/exports_compare_test.rs`
- Modify: `crates/verify/src/lib.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const SUMMARY_METRICS: [&str; 10]; // p50_ms p90_ms p95_ms p99_ms mean_ms min_ms max_ms stdev_ms rps error_rate
  pub const STEP_METRICS: [&str; 6];     // p95_ms mean_ms min_ms max_ms stdev_ms p90_ms
  pub const CAP_US: u64 = 60_000_000;

  /// 리포트에서 읽은 지표 하나.
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum Val {
      /// 값 없음(통과한 요청 없음 · `stats` 없음 · 그 run에 스텝 없음).
      Missing,
      /// `us`는 시간 지표일 때만. `cut` = 60초로 잘린 값.
      Num { v: f64, us: Option<u64>, cut: bool },
      /// 리포트의 값을 읽지 못함 — 어떤 파일 값과도 같지 않다.
      Unreadable,
  }

  /// 변화율의 갈래.
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum Change {
      /// 한쪽이라도 값 없음.
      Blank,
      /// 한쪽이라도 잘림. `Up` = 비교 쪽만 잘렸고 값 ≥ 기준, `Down` = 기준 쪽만 잘렸고 기준 ≥ 값, `Flat` = 그 밖.
      Capped(Dir),
      /// 기준이 0. `grew` = 값 > 0.
      NoBase { grew: bool },
      Pct(f64),
      /// 한쪽이 `Unreadable`이거나 `p`가 유한하지 않음.
      Unreadable,
  }
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum Dir { Up, Down, Flat }

  pub fn summary_val(report: &Value, metric: &str) -> Val;
  pub fn step_val(report: &Value, step_id: &str, metric: &str) -> Val;
  /// `check_cut`이 거짓이면 잘림을 보지 않는다(CSV 준비 줄).
  pub fn change(base: Val, val: Val, check_cut: bool) -> Change;
  /// CSV 값 칸이 기다리는 글자. `Unreadable`이면 None.
  pub fn csv_value_text(v: Val) -> Option<String>;
  /// CSV `delta_pct` 칸이 기다리는 글자. `Unreadable`이면 None.
  pub fn csv_change_text(c: Change) -> Option<String>;
  ```
- 규칙(spec F5·F6·R14·R15):
  - 시간 지표: `stats`의 µs 키는 `exports::STAT_COLUMNS`로 찾는다. `v = us as f64 / 1000.0`. 잘림: `p50`·`p90`·`p95`·`p99`·`min`·`max`는 `us >= CAP_US`, `mean`·`stdev`는 `exports::capped_flag(stats) == Some(true)`. `mean`·`stdev`에서 `capped_flag`가 None(참거짓이 아님)이면 `Unreadable` — 다른 여섯 시간 지표는 `capped`를 읽지 않는다.
  - 값 없음: `stats`가 객체가 아니거나, 리포트 `sample.default`가 `"passed"`(`sample`이 없으면 `all`로 본다)이고 그 줄의 건수 = 오류 수(요약은 `summary.count`·`summary.errors`, 스텝은 `count`·`error_count`). 스텝이 그 리포트의 `steps`에 없으면 값 없음. 같은 `step_id`가 둘이면 `Unreadable`.
  - `rps` = `summary.rps`(유한한 수가 아니면 `Unreadable`). `error_rate` = 건수 0이면 `0.0`, 아니면 `errors as f64 / count as f64`. 건수·오류 수가 정수가 아니거나 2^53을 넘으면 `Unreadable`. 둘 다 `us: None, cut: false`.
  - `change`: 한쪽이 `Unreadable` → `Unreadable`. 한쪽이 `Missing` → `Blank`. `check_cut`이고 한쪽이라도 `cut` → `Capped`(방향은 위 주석). `b == 0.0` → `NoBase { grew: v > 0.0 }`. 그 밖 `p = (v - b) / b`, 유한하지 않으면 `Unreadable`, 아니면 `Pct(p)`.
  - `csv_value_text`: `Missing` → `""`. 시간(`us` 있음) → `format!("{}.{:03}", us / 1000, us % 1000)`. 그 밖 → `v.to_string()`.
  - `csv_change_text`: `Blank`·`NoBase` → `""`. `Capped(_)` → `"capped"`. `Pct(p)` → `format!("{p:.6}")`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/exports_compare_test.rs`. 리포트 픽스처 도우미 `report(count, errors, stats: Option<Value>, steps: Value) -> Value`를 두고(`sample.default`는 `"passed"`, `summary.rps`는 `12.5`) 아래를 단언한다. 기대값은 손으로 계산한 것이다.

  | 테스트 | 입력 | 기대 |
  |---|---|---|
  | `pct_up` | 기준 `p95_us` 100000, 비교 150000 | `change` = `Pct(0.5)`, 글자 `0.500000` |
  | `pct_down` | 기준 150000, 비교 100000 | 글자 `-0.333333` |
  | `pct_same` | 둘 다 100000 | 글자 `0.000000` |
  | `pct_tiny_negative` | `change(Num{v:10000000.0,..}, Num{v:9999999.0,..}, true)` | 글자 `-0.000000` |
  | `pct_tiny_positive` | `change(Num{v:10000.0,..}, Num{v:10001.0,..}, true)` | 글자 `0.000100` |
  | `no_base_grew` | `error_rate` 기준 0건 오류, 비교 오류 3 / 건수 10 | `NoBase { grew: true }`, 글자 `""` |
  | `no_base_flat` | 둘 다 오류 0 | `NoBase { grew: false }`, 글자 `""` |
  | `capped_up` | 기준 `max_us` 50000, 비교 60000000 | `Capped(Dir::Up)`, 글자 `capped` |
  | `capped_down` | 기준 60000000, 비교 50000 | `Capped(Dir::Down)` |
  | `capped_both` | 둘 다 60000000 | `Capped(Dir::Flat)` |
  | `mean_cut_by_flag` | 기준 = `mean_us` 20000·`stats.capped` 거짓, 비교 = `mean_us` 30000·`stats.capped` 참 | `Capped(Dir::Up)` |
  | `setup_rows_ignore_cut` | `change(Num{v:1.0,us:None,cut:true}, Num{v:2.0,us:None,cut:false}, false)` | `Pct(1.0)` |
  | `missing_when_no_passed` | 건수 = 오류 수, `stats` 있음 | `summary_val(.., "p95_ms")` = `Missing`, 글자 `""` |
  | `missing_step_absent` | `steps`에 없는 id | `step_val` = `Missing` |
  | `old_report_without_sample` | `sample` 키 없음, 건수 = 오류 수, `stats` 있음 | `Num`(값 없음이 아니다) |
  | `value_texts` | `p95_us` 1234567 / `rps` 12.5 / 오류 1·건수 3 | `1234.567` / `12.5` / `0.3333333333333333` |
  | `unreadable_inputs` | `stats.p95_us`가 글자 / `capped`가 글자 / `rps`가 글자 / 같은 스텝 id 둘 | 모두 `Unreadable`, 글자 None |
  | `metric_orders` | — | `SUMMARY_METRICS`·`STEP_METRICS`가 위 순서와 같다 |

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_test`. 기대: 컴파일 실패(모듈 없음).
- [ ] **Step 3: `crates/verify/src/exports_compare.rs`에 위 Interfaces를 구현하고 `lib.rs`에 `pub mod exports_compare;`를 더한다.**
- [ ] **Step 4: 통과를 확인한다** — 같은 명령. 기대: 18개 통과. 이어 `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — `change`의 나눗셈을 `(v - b) / v`로 바꿔 `pct_up`·`pct_down`이 실패하는 것을 보고 되돌린다. `us >= CAP_US`를 `us > CAP_US`로 바꿔 `capped_up`이 실패하는 것을 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): 비교 내보내기의 지표 값·변화율 계산 (verify-export-compare A)`.

---

### Task 2: `compare.csv` 맞대기

**Files:**
- Modify: `crates/verify/src/exports_compare.rs`, `crates/verify/src/exports.rs`
- Test: `crates/verify/tests/exports_compare_test.rs`

**Interfaces:**
- Consumes: Task 1의 것, `exports::{parse_csv, Bundle, Budget, Compared, CellCheck, export_item, no_rows_item, too_many_steps, REPORT_STEPS_TOO_MANY, MAX_CASE_CHECKS, SECTION_EXPORTS}`.
- Produces:
  ```rust
  // exports.rs — `Bundle::new`와 같되 라벨과 파일 꼬리표를 부르는 쪽이 준다.
  pub(crate) fn with_label(file: &'static str, name: &'static str, basis: &'static str,
                           label: String, keep: bool, budget: &'a Budget) -> Bundle<'a>;

  // exports_compare.rs
  pub const MAX_RUNS: usize = 3;
  /// `CellCheck.file`에 싣는 글자(spec R20: 파일 종류 + 기준 run의 자리). 번호는 기준 run의 자리(0부터). `CellCheck.basis`는 빈 글자.
  pub const FILE_TAGS: [&str; MAX_RUNS] = ["비교 CSV(기준 run 1)", "비교 CSV(기준 run 2)", "비교 CSV(기준 run 3)"];

  pub const BUNDLE_SUMMARY_VALUES: &str = "요약 지표의 run별 값";
  pub const BUNDLE_SUMMARY_CHANGES: &str = "요약 지표의 변화율";
  pub const BUNDLE_STEP_VALUES: &str = "스텝 통계의 run별 값";
  pub const BUNDLE_STEP_CHANGES: &str = "스텝 통계의 변화율";
  pub const BUNDLE_SETUP_VALUES: &str = "준비 줄의 run별 값";
  pub const BUNDLE_SETUP_CHANGES: &str = "준비 줄의 변화율";
  pub const BUNDLE_BASIS: &str = "기준 줄";
  pub const BRANCH_LABEL: &str = "기다린 갈래";

  /// 줄 이름: 「비교 CSV(기준 run N) · <묶음>」. `base`는 0부터.
  pub fn csv_label(base: usize, name: &str) -> String;

  /// 받은 파일들에 한 번이라도 나온 갈래(spec R25의 A 몫).
  #[derive(Clone, Copy, Debug, Default, PartialEq)]
  pub struct Seen {
      pub nonzero_pct: bool,      // 값이 든 변화율 칸 가운데 `0.000000`·`-0.000000`·`capped`가 아닌 것
      pub missing_time: bool,     // 리포트로 값 없음(`Val::Missing`이고 그 run에 그 줄이 있음)인 시간 칸이 비어 있음
      pub zero_base_rate: bool,   // `error_rate`의 `NoBase` 변화율 칸이 비어 있음
      pub one_sided_step: bool,   // 리포트 가운데 일부에만 있는 스텝 id의 줄이 파일에 있음
      pub mixed_basis: bool,      // `basis` 줄에 `steady`와 `whole`이 함께 있음
      pub no_setup_blank: bool,   // 리포트에 `setup`이 없는 run의 준비 칸이 비어 있음
      pub capped: bool,           // `capped` 칸
  }
  impl Seen { pub fn merge(&mut self, o: Seen); }

  /// CSV 한 파일을 맞댄다. `rows` = `parse_csv`의 출력, `reports`·`run_ids`는 만든 순서(길이 2..=MAX_RUNS, 같아야 한다).
  /// 안에서 `Budget::new()` 하나를 만들어 그 파일의 묶음들이 함께 쓴다(`exports::compare_csv`와 같다).
  pub fn compare_compare_csv(rows: &[Vec<String>], reports: &[Value], run_ids: &[String],
                             base: usize, keep_checks: bool) -> (Compared, Seen);

  /// 받은 파일 하나. `Err`는 보고서에 적을 사유 글.
  pub struct CompareFile { pub base: usize, pub csv: Result<Vec<u8>, String> }

  /// 기준 순서대로 파일마다 줄을 잇고, 끝에 「기다린 갈래」 줄을 붙인다(`case_id`가 아는 넷일 때).
  pub fn compare_export_items(files: &[CompareFile], reports: &[Value], run_ids: &[String],
                              case_id: &str, keep_checks: bool) -> Compared;

  /// 시험 id가 기다리는 갈래 가운데 `seen`에 없는 것으로 줄을 만든다. 아는 id가 아니면 None.
  pub fn branch_item(case_id: &str, seen: &Seen) -> Option<Item>;
  ```
- 맞대는 규칙(spec F8·F9·R10–R13):
  - **머리글**: 첫 줄. 기다리는 집합 = `metric`, run마다 `<id>`(기준은 `<id> (base)`), 기준이 아닌 run마다 `delta_pct <id>`. 모르는 머리글·같은 머리글 둘은 「요약 지표의 run별 값」 묶음의 어긋난 칸(`extra`, 하나에 1칸)이다. 빠진 머리글은 따로 세지 않는다 — 그 칸이 줄마다 「파일에 없는 칸」으로 어긋난다(`cell(.., None, ..)`).
  - **칸 이름에 run id를 쓰지 않는다**(spec R22): `Bundle::cell`의 `column` 인자(= `CellCheck.column`·덧말)는 값 칸 `run N`, 변화율 칸 `delta_pct run N`(N = 만든 순서, 1부터)이다. 머리글의 이상을 적는 덧말과 `extra`의 줄 이름, 파일에만 있는 줄의 열쇠는 `mask_ids(text, run_ids)`를 거친다 — 글 안의 run id를 그 run의 `run N`으로 바꾼다. `exports::analyze_header`는 머리글 글자를 그대로 적으므로 쓰지 않는다.
  - **다시 쓰는 것**: `exports.rs`의 `header_index`·`lookup`·`REST_ROW`만 `pub(crate)`로 열어 쓴다. 줄을 맞대는 고리는 이 모듈에 새로 쓴다(한 줄의 칸이 두 묶음으로 갈리므로 `run_table`·`compare_row`는 맞지 않는다).
  - **줄의 열쇠** = 첫 칸. 기다리는 줄: 요약 열 줄(`SUMMARY_METRICS`) → 스텝 id 합집합(정렬·중복 없음) × `STEP_METRICS`, 열쇠 `step:<id>:<지표>` → 준비가 있는 리포트가 하나라도 있으면 `setup_ok`·`setup_failed` → `basis` 객체가 있는 리포트가 하나라도 있으면 `basis` → `latency_basis` 객체가 있는 리포트가 하나라도 있으면 `latency_basis`. 줄의 순서는 보지 않는다.
  - **묶음에 넣기**: 요약 줄의 값 칸 → 요약 값, 변화율 칸 → 요약 변화율. 스텝 줄도 같다. 준비 줄: 값 = `setup.ok`·`setup.failed`의 십진 정수 글자(`setup`이 없는 run은 `""`, 정수가 아니거나 2^53 초과면 기다리는 글자 없음), 변화율 = `change(.., check_cut: false)`. 기준 줄: `basis` = `basis.selected == "steady"`면 `steady`·그 밖은 `whole`, `latency_basis` = `latency_basis.selected` 글자·블록이 없으면 `header`, 두 줄 모두 변화율 칸은 `""`.
  - **양쪽 방향**: 기다리는 줄이 파일에 없으면 `missing_rows`(그 줄의 칸 수만큼). 파일에만 있는 줄·같은 열쇠의 둘째 줄·빈 줄은 「요약 지표의 run별 값」 묶음의 `extra`(1칸). 파일에만 있는 줄이 스텝 줄(`step:`으로 시작)이면 「스텝 통계의 run별 값」, 준비 줄 이름이면 「준비 줄의 run별 값」에 넣는다 — 그 묶음이 없는 파일이면 요약 값에 넣는다.
  - **있어야 하는 때**(spec R10): 스텝 묶음 둘은 스텝 id 합집합이 비지 않을 때, 준비 묶음 둘은 준비가 있는 리포트가 있을 때, 기준 줄은 `basis`·`latency_basis` 블록이 있는 리포트가 있을 때만 줄을 낸다.
  - **줄·머리글 이상을 담을 묶음이 없을 때**: 「그 묶음이 없는 파일」은 R10으로 그 묶음의 줄을 낼 까닭이 없는 경우(스텝 없음·준비 없음)다 — 그때 파일의 `step:` 줄·준비 줄은 요약 값 묶음의 `extra`다. 묶음이 `no_rows_item`이 된 경우(아래)는 다르다: 그 묶음에 속하는 파일 줄(`step:`으로 시작하는 줄 / 요약 열 지표 이름의 줄)은 **어디에도 세지 않는다**(리포트를 못 읽어 맞댈 수 없다는 한 줄로 충분하다). 요약 두 묶음이 `no_rows_item`이면 머리글 이상과 그 밖의 모르는 줄은 살아 있는 첫 묶음(스텝 값 → 준비 값 → 기준 줄 순)에 넣고, 살아 있는 묶음이 없으면 세지 않는다. 요약이 `no_rows_item`이면서 스텝·준비 묶음이 R10으로 없는 파일이면 그 `step:` 줄·준비 줄도 이 규칙(살아 있는 첫 묶음)을 따른다. R13이 R10보다 먼저다 — 어느 리포트의 `steps`가 배열이 아니면 나머지 리포트의 스텝이 비어 있어도 스텝 두 묶음은 `no_rows_item`이다.
  - **리포트를 못 쓸 때**(spec R13): 어느 리포트에 `summary` 객체가 없으면 요약 두 묶음은 `no_rows_item`(사유 「리포트에 summary가 없음」). 어느 리포트의 `steps`가 배열이 아니면 스텝 두 묶음은 `no_rows_item`(「리포트에 steps가 없음」), `too_many_steps`면 `REPORT_STEPS_TOO_MANY`. `no_rows_item`의 `file` 인자에는 `FILE_TAGS[base]`를 넣어 라벨이 `csv_label`과 같게 한다(`basis`는 `""`).
  - **읽지 못한 파일**: `CompareFile.csv`가 `Err(사유)`이거나 `parse_csv`가 실패하면 그 기준에 줄 하나 — 라벨 `csv_label(base, "파일을 읽지 못함")`, 불일치, 값 없음(NaN), 덧말 = 사유. `parse_csv` 실패의 사유 글은 `exports::REASON_CSV_UNREADABLE`·`REASON_CSV_TOO_MANY_ROWS`·`REASON_CSV_TOO_MANY_CELLS`.
  - **`Seen`**은 파일의 그 칸이 기다린 글자와 같을 때만 켠다.
  - **`branch_item`**: 시험 id별 갈래 — `cmp_change`: `nonzero_pct`(「0이 아닌 변화율」)·`missing_time`(「값 없음으로 빈 시간 칸」)·`zero_base_rate`(「기준이 0이라 빈 오류율 변화율」) / `cmp_steps`: `one_sided_step`(「한쪽 run에만 있는 스텝 줄」) / `cmp_setup`: `mixed_basis`(「steady와 whole이 함께 든 기준 줄」)·`no_setup_blank`(「준비 없는 run의 빈 준비 칸」) / `cmp_over60`: `capped`(「capped 칸」). 줄: 라벨 `BRANCH_LABEL`, `export_item(.., Unit::Count, 0.0, 나오지 않은 갈래 수, ..)`, 덧말 칸 「기다린 갈래 n」, `cells = Some(n)`, `details` = 나오지 않은 갈래마다 「나오지 않음: <이름>」.
  - **`compare_export_items`**: `CellCheck`는 시험 하나에 `MAX_CASE_CHECKS`개까지(넘으면 `exports::export_items`와 같은 「보이지 않은 나머지」 `CellCheck` 하나).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_compare_test.rs`에 더한다. 도우미 `file(reports, run_ids, base) -> Vec<Vec<String>>`는 **테스트 안에서 spec F8·F9를 손으로 옮겨** 일치하는 줄들을 만든다(Task 1의 `csv_value_text`·`csv_change_text`를 부르지 않고 글자를 직접 적는 고정 픽스처 둘: run 둘짜리와 셋짜리). 픽스처 리포트: run 1 = 스텝 `a`·`b`, 오류 0, `p95_us` 100000 / run 2 = 스텝 `a`·`b`, 오류 3 / 건수 10, `p95_us` 150000 / run 3 = 스텝 `a`만(`b` 없음), 요약과 스텝 `a` 모두 건수 = 오류 수. 세 리포트 모두 `max_us`는 60,000,000 미만·`capped` 거짓, `latency_basis.selected` = `body`. 잘림을 보는 테스트는 따로 「잘림 픽스처」를 쓴다: run 둘짜리에서 run 2의 `summary.stats.max_us`만 60,000,000으로 바꾼 리포트와 그에 맞게 손으로 적은 파일(`max_ms`의 run 2 값 `60000.000`, 변화율 `capped`).

  | 테스트 | 바꾼 곳 | 기대 |
  |---|---|---|
  | `matching_file_all_match` | 없음(run 둘, 기준 0) | 줄 라벨이 순서대로 `비교 CSV(기준 run 1) · 요약 지표의 run별 값`·`… · 요약 지표의 변화율`·`… · 스텝 통계의 run별 값`·`… · 스텝 통계의 변화율`·`… · 기준 줄`, 모두 일치, 맞댄 칸 = 20·10·24·12·3 |
  | `base_in_middle_matches` | run 셋, 기준 1 | 모두 일치, 라벨이 `(기준 run 2)` |
  | `value_off_by_one_us` | run 2의 `p95_ms` 칸 `150.000` → `150.001` | 요약 값 줄만 불일치(1칸) |
  | `delta_last_digit` | `0.500000` → `0.500001` | 요약 변화율 줄만 불일치 |
  | `delta_sign_flipped` | `0.500000` → `-0.500000` | 요약 변화율 불일치 |
  | `delta_from_wrong_base_is_mismatch` | run 셋·기준 0인 파일의 run 3 변화율을 run 2 기준으로 계산한 글자로 | 변화율 줄 불일치 |
  | `capped_expected_but_number` | 잘림 픽스처에서 `max_ms`의 `capped` → `0.100000` | 요약 변화율 불일치. 바꾸지 않은 잘림 픽스처는 모두 일치이고 `Seen.capped` 참 |
  | `blank_expected_but_value` | 값 없음 run의 시간 변화율 `""` → `0.000000` | 불일치 |
  | `one_sided_step_has_value` | run 셋 픽스처에서 run 3의 `step:b:p95_ms` 빈 칸에 `1.000` | 스텝 값 불일치 |
  | `step_row_missing` | 스텝 줄 하나 지움 | 스텝 값 2칸 + 스텝 변화율 1칸 불일치 |
  | `step_row_extra` | `step:zz:p95_ms` 줄 더함 | 스텝 값 1칸 불일치 |
  | `base_mark_on_wrong_run` | 머리글의 ` (base)`를 run 2로 옮김 | 요약 값 불일치·어긋난 칸 22(모르는 머리글 2 + 값 칸 20), 스텝 값 24칸 불일치, 기준 줄 2칸 불일치, 변화율 두 줄은 일치. 덧말 어디에도 run id 글자가 없다 |
  | `notes_and_checks_have_no_run_id` | 값 하나를 틀리게 + 머리글 하나 더함, `keep_checks` 참 | 모든 항목의 `details`·`CellCheck`의 `row`·`column`에 두 run id가 들어 있지 않고 `run 2`가 들어 있다 |
  | `delta_header_for_base_is_extra` | 머리글에 `delta_pct <기준 id>` 더함 | 요약 값 1칸 불일치 |
  | `duplicate_header` | run 2 머리글을 두 번 | 요약 값 불일치 |
  | `report_without_summary` | 리포트 하나에서 `summary` 지움 | 요약 두 줄이 불일치·값 NaN·`cells == Some(0)`·덧말 `리포트에 summary가 없음`. 스텝 두 줄과 기준 줄은 일치 |
  | `report_steps_not_array` | 리포트 하나의 `steps`를 글자로(파일은 그대로 — `step:` 줄 12개가 있다) | 스텝 두 줄이 같은 모양, 덧말 `리포트에 steps가 없음`. 요약 두 줄과 기준 줄은 일치(파일의 `step:` 줄이 요약으로 새지 않는다) |
  | `json_text_is_all_mismatch` | 파일 본문 `{"error":"x"}`(P11: CSV로 읽힌다) | 죽지 않고, 그 기준의 묶음 줄 다섯이 모두 불일치(「파일을 읽지 못함」 줄은 없다) |
  | `empty_body_is_mismatch` | 파일 본문 빈 바이트 | 위와 같다 |
  | `unreadable_file_one_line` | `CompareFile.csv = Err("HTTP 404")` | 그 기준에 `비교 CSV(기준 run 1) · 파일을 읽지 못함` 한 줄, 다른 기준의 줄은 일치 |
  | `setup_and_basis_rows` | 리포트 1에 `setup {ok: 8, failed: 2}`·`basis.selected = steady`, 리포트 2에 `setup {ok: 4, failed: 1}`, 리포트 3에 `setup` 없음 | 준비 값·준비 변화율·기준 줄이 일치, 준비 변화율 글자 `-0.500000`·`-0.500000`, `Seen.mixed_basis`·`Seen.no_setup_blank` 참 |
  | `seen_branches` | 일치하는 run 셋 파일(기준 0) | `nonzero_pct`·`missing_time`·`zero_base_rate`·`one_sided_step` 참, `capped`·`mixed_basis`·`no_setup_blank` 거짓 |
  | `seen_not_set_on_mismatch` | 빈 `error_rate` 변화율 칸에 `1.000000` | `zero_base_rate` 거짓 |
  | `branch_item_counts_missing` | `branch_item("cmp_change", &Seen::default())` | 값 3·불일치·`details` 3줄. `Seen` 셋이 다 참이면 값 0·일치. `branch_item("fixed", ..)`는 None |
  | `checks_carry_base_tag` | `keep_checks` 참, 기준 1 | 모든 `CellCheck.file == "비교 CSV(기준 run 2)"`, `basis == ""` |

  맞댄 칸 수의 계산(run 둘, 기준 0): 요약 값 10줄 × 2 = 20, 요약 변화율 10 × 1 = 10, 스텝 값 2 × 6 × 2 = 24, 스텝 변화율 12, 기준 줄 `latency_basis` 한 줄 × (2 + 1) = 3.

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_test`. 기대: 컴파일 실패.
- [ ] **Step 3: 구현한다** — `exports.rs`에 `Bundle::with_label`(`Bundle::new`가 이것을 부르게 한다), `exports_compare.rs`에 위 Interfaces.
- [ ] **Step 4: 통과를 확인한다** — 같은 명령 + `cargo nextest run -p handicap-verify`(기존 테스트 그대로 통과) + clippy.
- [ ] **Step 5: 되돌려 확인** — 변화율 칸을 맞대는 줄을 지워(값 칸만 맞대게) `delta_last_digit`·`delta_from_wrong_base_is_mismatch`가 실패하는 것을 보고 되돌린다. 파일에만 있는 줄을 세는 줄을 지워 `step_row_extra`가 실패하는 것을 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): compare.csv를 리포트와 맞댄다 (verify-export-compare A)`.

---

### Task 3: 비교 시험 정의

**Files:**
- Modify: `crates/verify/src/cases.rs`
- Test: `crates/verify/tests/cases_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/driver_test.rs`(id 목록)

**Interfaces:**
- Produces:
  ```rust
  /// 비교 시험: 같은 시나리오로 차례로 만드는 run들. run마다의 `CaseSpec`은 부모와 `id`·`title`이 같다.
  pub struct CompareDef { pub runs: Vec<CaseSpec> }
  // CaseSpec에 칸 하나: pub compare: Option<CompareDef>  (`base`는 None)

  pub fn cmp_change_case(secs: u64) -> CaseSpec;
  pub fn cmp_steps_case() -> CaseSpec;
  pub fn cmp_setup_case() -> CaseSpec;
  pub fn cmp_over60_case() -> CaseSpec;
  ```
- 조건(스텝 id는 `01HX0000000000000000000011`·`…12`·`…13`, 이름 `a`·`b`·`c`):

  | 시험 | run | 시나리오 | 응답 | 프로필 |
  |---|---|---|---|---|
  | `cmp_change`「달라진 run 셋」 | 1 | 스텝 a·b | a 5ms·b 20ms, 모두 200 | `closed_loop(5, secs)` |
  | | 2 | 같다 | a 15ms·b 40ms, b는 `step_seq % 10 == 0`이면 500 | 같다 |
  | | 3 | 같다 | a·b 모두 500(2ms) | 같다 |
  | `cmp_steps`「스텝 구성이 다른 run」 | 1 | 스텝 a·b | a 5ms·b 20ms, 200 | `closed_loop(5, 5)` |
  | | 2 | 스텝 a·c | a 5ms·c 40ms, 200 | 같다 |
  | `cmp_setup`「준비 스텝·유지 구간」 | 1 | 준비 s + 본 스텝 m(`Shape::Setup`, 지금 `setup` 시험과 같은 스텝 정의) | s 20ms(`v % 5 == 0`이면 500, 아니면 `{"token":"t<v>"}`)·m 10ms | `{"vus":10,"ramp_up_seconds":0,"duration_seconds":6,"latency_basis":"body","steady":{"ramp_seconds":0,"hold_seconds":6,"discard_seconds":1}}` |
  | | 2 | 같다 | 같다 | `closed_loop(5, 5)` |
  | | 3 | 본 스텝 m만(`Shape::Steps`) | m 10ms | `closed_loop(5, 5)` |
  | `cmp_over60`「60초로 잘린 값」 | 1 | 스텝 하나(구조 없음) | 모두 10ms | `{"vus":3,"duration_seconds":10,"latency_basis":"body","http_timeout_seconds":90}` |
  | | 2 | 같다 | `seq == 0`이면 61초, 나머지 10ms | 같다 |

  - 조건 글(부모의 `condition`, 글자 그대로):
    - `cmp_change`: `run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · {secs}초`
    - `cmp_steps`: `run 1: a 5ms → b 20ms · run 2: a 5ms → c 40ms · VU 5 · 5초`
    - `cmp_setup`: `run 1: 준비 s 20ms(VU 10 중 2는 500) 뒤 m 10ms · VU 10 · 유지 6초(앞 1초 버림) · run 2: 같은 시나리오 · VU 5 · 5초 · run 3: 준비 없이 m 10ms · VU 5 · 5초`
    - `cmp_over60`: `run 1: 모두 10ms · run 2: 첫 요청은 61초, 나머지는 10ms · VU 3 · 10초 · HTTP 타임아웃 90초`
  - 부모 `CaseSpec`: `behavior`·`profile`·`structure`·`duration_secs`는 run 1의 것, `condition`은 위 글, `compare: Some(..)`. run의 `condition`은 부모와 같은 글.
  - `pub fn attach_counts(cases: &[CaseSpec]) -> (usize, usize)` — 붙기 방식에서 만들 (시나리오 수, run 수). `Prep::CapacityVus`인 시험은 세지 않고, 비교 시험은 시나리오 1·run은 `runs.len()`. `cmp_over60`만 `prep: Prep::BackstopGrace(60)`. 넷 모두 `over60`·`seconds`·`stdev`·`steady`는 기본값(거짓·None) — 부모의 그 칸들은 정답 서버 대조 줄과 풀이 글을 만든다(spec R2).
  - run의 `CaseSpec`: `id`·`title`은 부모와 같고 `compare`는 None.
  - **판에서의 자리**(spec R2a): 짧은 판 = `fixed`·`errors`·`timeout`·`steps`·`steady`·`cmp_change`(3)·`fanout_vu`. 전체 판 = … `over60` → `cmp_change`(5)·`cmp_steps`·`cmp_setup`·`cmp_over60` → `piece_b_cases()`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `cases_test.rs`:
  - `short_suite_ids`(지금 id 목록 단언을 고친다): `["fixed","errors","timeout","steps","steady","cmp_change","fanout_vu"]`.
  - `full_suite_ends_with_compare_then_piece_b`: 전체 판 id의 끝 여덟이 `["over60","cmp_change","cmp_steps","cmp_setup","cmp_over60","redirect","fanout_rate","fanout_vu"]`, 전체 길이 24.
  - `compare_runs_share_id`: 네 시험의 모든 run이 부모와 `id`가 같고 `compare.is_none()`, run 수는 3·2·3·2.
  - `compare_parents_have_no_truth_flags`: 네 부모 모두 `!over60 && !seconds && !stdev && steady.is_none()`, `cmp_over60.prep == Prep::BackstopGrace(60)`, 나머지는 `Prep::None`.
  - `cmp_steps_yaml_differs`: `scenario_yaml(run1)`에 `/t/cmp_steps/b?`가 있고 `/t/cmp_steps/c?`가 없다, run 2는 반대.
  - `compare_condition_texts`: 네 시험의 `condition`이 위 글과 같다(`cmp_change_case(3)`은 `3초`).
  - `attach_counts_cases`: `attach_counts(&suite(Suite::Short))` = (6, 8), `attach_counts(&[cmp_steps_case()])` = (1, 2).
  - **이미 있는 테스트 고치기**(Global Constraints ②④⑤⑥):
    - `cases_test.rs`: 전체·짧은 판 id 목록, `piece_b_ids_and_shapes`의 예외 목록(`"redirect" | "fanout_rate" | "fanout_vu" | "steady" | "over60"`)에 `"cmp_over60"`.
    - `compare_test.rs`: `suite_shapes`의 두 id 목록, `condition_texts`의 `want`에 네 시험(위 글, `cmp_change`는 `5초`)과 `short[..]`를 id로 찾기, `tables`의 전체 판 고리 `.filter(|s| s.structure.is_none())`에 `&& s.compare.is_none()`.
    - `driver_test.rs`: `:333`의 id 목록, `r.cases[5]`(둘)를 `fanout_vu`를 id로 찾게, `run_posts == 5`(둘)를 6으로. 기존 대역(`run_stub_with`)은 run 상태가 `running`이라 `cmp_change`가 run 1 하나를 만든 뒤 「run이 끝나지 않음」으로 끝난다 — 구동부가 `compare`를 모르는 이 시점에도, Task 4 뒤에도 6이다. `unconfirmed_stop_skips_remaining_cases`의 `run_posts == 1`과 `bad_scenario_id_requests_nothing_with_it`의 `run_posts == 0`은 그대로다. 실제 값이 이와 다르면 고치지 말고 멈춰 보고한다.
    - 이 밖에 `cargo nextest run -p handicap-verify`에서 깨지는 테스트가 Global Constraints의 여섯에 들지 않으면 멈춰 보고한다.
  - `cmp_setup_yaml`: run 1·2의 YAML에 `setup:`이 있고 run 3에는 없다. 세 YAML 어디에도 `{{token}}`이 없다.
  - `cmp_change_run3_all_errors`: run 3의 `behavior`를 `a`·`b` 요청으로 불러 상태가 500.
  - `cmp_over60_first_is_61s`: run 2의 `behavior`가 `seq == 0`에서 `head_delay == 61초`, `seq == 1`에서 10ms. run 1은 `seq == 0`에서 10ms.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test cases_test`. 기대: 컴파일 실패.
- [ ] **Step 3: 구현한다.** `CaseSpec`에 `compare` 칸을 더하고(`base`에서 None), 네 함수를 쓰고, `suite`에 넣는다.
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify`. 이 시점에 구동부는 `compare`를 모르므로 비교 시험이 run 1만 도는 보통 시험처럼 돈다 — 그래서 **Task 3과 Task 4는 한 커밋으로 낸다**(Task 3만 커밋하면 판이 정답 서버 대조에서 틀린 줄을 낸다). Step 5 없이 Task 4로 간다.

---

### Task 4: 구동부 — run 여럿 돌리기와 파일 받기

**Files:**
- Modify: `crates/verify/src/driver.rs`, `crates/verify/src/main.rs`
- Test: `crates/verify/tests/driver_test.rs`, `crates/controller/tests/measurement_truth_test.rs`(Step 6의 id 목록·임시 `continue`)

**Interfaces:**
- Consumes: Task 2의 `CompareFile`·`compare_export_items`, Task 3의 `CompareDef`.
- Produces:
  - `CaseResult`에 칸 둘: `pub compare: bool`(비교 시험), `pub run_ids: Vec<String>`(붙기 방식의 비교 시험만 찬다. 그 밖은 빈 벡터). 비교 시험의 `run_id`는 None.
  - `execute`의 동작은 바뀌지 않는다(기존 `driver_test` 그대로 통과).
- 흐름(spec R1·R4–R8, F22):
  1. run마다 차례로: `server.register(spec.id, run.behavior.clone())` → `scenario_yaml(run, addr, stamp)` → 첫 run은 `POST /api/scenarios`로 만들고 응답의 `id`(`valid_id`)·`version`(정수)을 기억, 뒤 run은 YAML이 앞 run과 다를 때만 `PUT /api/scenarios/{id}`에 `{"yaml":…,"version":…}`를 보내고 응답의 `version`을 기억 → `POST /api/runs`(`run.profile`) → `in_flight`를 그 run으로 → `wait_run`(한도 = `bounds.run_limit` 또는 `run.duration_secs + RUN_EXTRA_SECS`) → `SETTLE_SLEEP` → `take_settled`(정착하지 않으면 실패).
  2. 실패 글: 시나리오 고치기 실패 = 「시나리오 고치기 실패: <사유>」. `version`은 **`PUT`을 보내야 할 때에만** 요구한다 — 그때 앞 응답(만들기 또는 앞 `PUT`)에 정수 `version`이 없었으면 `PUT`을 보내지 않고 「시나리오 응답에 version이 없음」. 만들기 응답의 `id` 검사(`valid_id`, 「대상이 돌려준 id가 올바르지 않음」)가 먼저다. 그 밖은 `execute`와 같은 글. 끝나지 않은 run을 멈추는 처리(`stop_run`·`still_running`)는 `execute`와 같다. 한 run이 실패하면 뒤 run을 만들지 않는다. run을 만든 응답의 id가 이 시험이 앞서 만든 run의 id와 같으면 기다리지 않고 곧바로 「대상이 같은 run id를 두 번 돌려줌」으로 실패한다 — 방금 만들어진 run을 id로 멈출 수 없으므로 「올바르지 않은 id」와 같이 돌고 있는 run으로 다뤄(`still_running`) 판이 멈춘다. 그 뒤의 `PUT`·run·리포트·파일 요청은 없다(구현 중 리뷰에서 고침, 2026-12-08 — 처음 글은 「모든 run이 끝난 뒤」였다).
  2a. 비교 시험의 `CaseResult`: `run_id`는 성공·실패 모두 None. `run_ids`는 붙기 방식이면 그때까지 만든 run의 id를 만든 순서로(실패한 run 포함, 성공·실패 모두), 붙기 방식이 아니면 빈 벡터. `reports`는 빈 맵, `has_setup`은 거짓, `log`는 None(`--dump-requests`에 빈 `requests-cmp_*.csv`를 만들지 않는다), `new_conn_requests` 0, `endings` `[0; 4]`.
  3. 모든 run이 끝나면 run마다 `GET /api/runs/{id}/report`(인자 없음)를 받고, 기준마다(run 수만큼) `GET /api/scenarios/{sid}/runs/compare.csv?run_ids=<id,…>&baseline=<id>`를 `get_bytes`로 받는다(`Err`는 그대로 `CompareFile.csv`에).
  4. `run_suite_with`: `spec.compare`가 있으면 위 흐름을 부른다(준비 갈래는 `Prep::None`·`BackstopGrace`와 같은 자리). 성공하면 `CaseOutcome::Compared(compare_export_items(..).items)`, `export_checks`는 그 `checks`(`bounds.dump_exports`일 때). `compare_with_seconds_at`·`export_items`·`steady_info`·`structure_summary`는 부르지 않는다 — `seconds`·`steady`는 None, `step_new_conn`은 빈 벡터, `tag_summary`는 None(나머지 칸은 2a). `not_reached`는 건드리지 않는다.
  5. `main.rs`의 붙기 방식 안내 글: `attach_counts`(Task 3)로 센 수를 써서 `붙을 대상: {base} — 시나리오를 최대 {n}개, run을 최대 {m}개 만든다(지우지 않는다). 비교 시험은 만든 시나리오를 고친다.` `--only`면 그 시험 하나로 센다.
  - 중복 줄이기: `execute`와 새 흐름이 함께 쓰는 「run 만들기 → 기다리기 → 정착」은 함수 하나로 뽑는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `driver_test.rs`에 컨트롤러 대역을 더한다(P8의 `run_stub_with` 방식 — 요청 줄을 기록하고 경로별로 답한다). 대역이 답하는 것: `POST /api/scenarios`(`{"id":<26자>,"version":1}`), `PUT /api/scenarios/<id>`(`version` + 1), `POST /api/runs`(부를 때마다 다른 26자 id), `GET /api/runs/<id>`(`completed` 또는 정해 준 상태), `GET /api/runs/<id>/report`(작은 리포트 JSON), `GET …/compare.csv`(정해 준 본문 또는 404), `GET /api/settings`, 그리고 `Target::attach`가 부르는 `GET /api/version`·`GET /api/pool/workers`(기존 대역 `run_stub_with`가 답하는 모양 그대로). 정답 서버에는 요청이 오지 않으므로 `take_settled`는 곧 돌아온다. 시험은 `Bounds::only`로 하나만 고른다.

  | 테스트 | 대역 | 기대 |
  |---|---|---|
  | `compare_case_runs_each_run_and_fetches_per_base` | 모두 정상(`--only cmp_steps`) | 기록된 요청: `POST /api/scenarios` 1 · `PUT /api/scenarios/` 1 · `POST /api/runs` 2 · `/report` 2 · `compare.csv` 2. 두 `compare.csv` 요청의 `run_ids`는 같고 만든 순서, `baseline`은 run 1·run 2. 시험 결과 `compare == true`, `outcome`은 `Compared`, 모든 항목의 `section`이 `내보낸 파일` |
  | `put_carries_version_from_create` | 위와 같다 | `PUT` 본문의 `version`이 1 |
  | `same_yaml_skips_put` | `--only cmp_change` | `PUT` 0번, `POST /api/runs` 3번, `compare.csv` 3번 |
  | `second_run_failed_is_exec_failure` | 둘째 run의 상태가 `failed` | `outcome` = `ExecFailed("run이 failed로 끝남")`, `POST /api/runs` 2번(셋째 없음), `compare.csv` 0번 |
  | `put_failure_is_exec_failure` | `PUT`이 409 | `ExecFailed`, 글이 「시나리오 고치기 실패」로 시작, `POST /api/runs` 1번 |
  | `compare_file_404_is_one_line` | 기준 run 2의 `compare.csv`만 404 | `Compared`, `비교 CSV(기준 run 2) · 파일을 읽지 못함` 줄 하나(덧말 `HTTP 404`), 기준 run 1의 줄들은 그대로 있다 |
  | `attached_compare_case_lists_run_ids` | 붙기 방식(`Target::attach`) | `run_ids`가 만든 순서의 id 둘, `run_id`는 None, `has_setup` 거짓, `log`는 None |
  | `failed_compare_case_lists_created_run_ids` | 붙기 방식, 둘째 run `failed` | `run_ids` 길이 2, `run_id`는 None |
  | `spawned_like_target_hides_run_ids` | `Target::attach`로 얻은 대상의 `pub` 칸 `attached`를 `false`로 바꾼 것 | `run_ids`가 비었다 |
  | `same_run_id_twice_is_exec_failure` | `POST /api/runs`가 늘 같은 id | `--only cmp_change`: `ExecFailed("대상이 같은 run id를 두 번 돌려줌")`, `POST /api/runs` 2번, `PUT` 0번, 리포트·`compare.csv` 0번, 돌고 있는 run으로 기억됨 |
  | `missing_version_fails_only_when_put_needed` | 만들기 응답에 `version` 없음 | `--only cmp_change`는 `Compared`(`PUT` 없음), `--only cmp_steps`는 `ExecFailed("시나리오 응답에 version이 없음")`·`PUT` 0번·`POST /api/runs` 1번 |
  | `dump_exports_keeps_compare_checks` | `Bounds.dump_exports = true` | `export_checks`가 비지 않고 모든 `file`이 `비교 CSV(기준 run `으로 시작한다 |

  **이미 있는 테스트**: `driver_test.rs`의 자리 번호·`run_posts` 수정은 Task 3 Step 1에서 끝났다. 기존 대역은 `version`을 주지 않고 run id가 늘 같다 — 이 task 뒤에도 그 테스트들의 값(6·1·0)이 그대로인지 Step 4에서 확인하고, 다르면 멈춰 보고한다.

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test driver_test`. 기대: 컴파일 실패(`compare`·`run_ids` 칸 없음).
- [ ] **Step 3: 구현한다.** `CaseResult` 리터럴이 있는 다른 테스트 파일(P7)에는 `compare: false, run_ids: Vec::new()`를 채운다.
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + clippy + `cargo build --workspace --tests`.
- [ ] **Step 5: 되돌려 확인** — 「YAML이 같으면 `PUT`을 건너뜀」 조건을 지워 `same_yaml_skips_put`이 실패하는 것, 「한 run이 실패하면 멈춤」을 지워 `second_run_failed_is_exec_failure`가 실패하는 것을 보고 각각 되돌린다.
- [ ] **Step 6: 커밋(Task 3 + Task 4)** — `feat(verify): 비교 시험 넷과 run 여럿을 돌리는 구동부 (verify-export-compare A)`. `crates/controller/tests/measurement_truth_test.rs`의 시험 id 목록 단언(P5)과 시험마다의 줄 이름 단언은 이 커밋에서 **`cmp_change`를 건너뛰게만** 고친다(id 목록에 넣고, 줄 이름 고리에서 `c.id == "cmp_change"`면 `continue`). 제대로 된 단언은 Task 6이 더한다.

---

### Task 5: 보고서와 `raw.json`

**Files:**
- Modify: `crates/verify/src/report.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: `CaseResult.compare`·`run_ids`, Task 2의 줄.
- 바꾸는 것(spec §5, F17·F21):
  1. **시험 블록 머리**: 비교 시험은 「· 새 연결 요청 N건」을 적지 않는다. `run_ids`가 비지 않으면 「· run <id>, <id>, …」를 적는다(지금 `run_id` 자리, 돌리지 않은 시험은 적지 않는다).
  2. **풀이 글**: 비교 시험 가운데 `Compared`인 것이 하나라도 있으면 「내보낸 파일」 풀이 뒤에 더한다. 낱말 `비교 내보내기`, 글:
     > 같은 시나리오로 run을 둘이나 셋 만든 뒤 비교 화면의 CSV 내보내기를 내려받아 맞댄다. run마다의 값은 그 run의 리포트 값과, 변화율은 검증 도구가 두 run의 리포트 값으로 따로 계산한 값과 글자 하나까지 같아야 한다. 기준 run을 바꿔 가며 내려받으므로 같은 run 묶음에서 행이 기준마다 한 벌씩 나온다. 비교 파일은 run마다 기본 기준(유지 구간을 준 run은 유지 구간)과 기본 표본의 값을 담는다. 「기다린 갈래」 행은 그 시험이 확인하려던 경우(기준이 0인 지표, 값이 없는 칸, 한쪽 run에만 있는 스텝, 60초로 잘린 값 등)가 받은 파일에 실제로 있었는지를 세며, 값은 나오지 않은 경우의 수이다.
  0. **변수 둘로 나눈다**(P10): `has_exports` = **비교 시험이 아닌** 시험에 「내보낸 파일」 소제목의 항목이 있음(지금 식에 `!c.compare`를 더한다). `has_compare` = 비교 시험 가운데 `Compared`인 것이 있음. 「내보낸 파일」 풀이 글과 「 내려받은 CSV·XLSX의 숫자가 리포트의 값과 같았다.」 덧말은 `has_exports`로만 갈린다 — `--only cmp_change`에서는 둘 다 나오지 않는다.
  3. **「이 결과가 말해 주는 것」**: `has_compare`이면 덧붙인다(위 덧말을 붙이는 자리 뒤): ` 비교 화면에서 내려받은 CSV의 run별 값과 변화율이 리포트의 값과 같았다.` 덧말은 판 전체가 일치일 때만 보고서에 나온다(`confirmed_text`, P10) — 따로 조건을 두지 않는다.
  3a. **비교 시험만 판정한 판**(`--only cmp_*` — `Compared`인 시험이 모두 비교 시험): 정답 서버와 맞댄 것이 없으므로 `confirmed_text`의 「요청 수·오류 수…를 빠짐없이 세고…」 문장을 쓰지 않는다. 모두 일치이면 그 줄은 글자 그대로 `이 결과로 확인된 것: 비교 화면에서 내려받은 CSV의 run별 값과 변화율이 리포트의 값과 같았다.`이고 뒤에 덧말(`extra`)을 붙이지 않는다(항목 3의 덧말이 같은 문장이라 두 번 나오지 않게). 판정한 항목이 0개인 갈래(`total == 0`)가 이보다 먼저이고, 불일치·실행 실패가 있을 때의 글은 지금 갈래 그대로.
  4. **「이 결과만으로 판단할 수 없는 것」**의 `export_phrase`, (`has_exports`, `has_compare`)마다:
     - (참, 거짓): 지금 글 그대로.
     - (참, 참): 지금 글의 맨 앞 `비교 내보내기·계단 내보내기·진단 내보내기·`를 `비교 XLSX·계단 내보내기·진단 내보내기(run 하나·비교)·`로 바꾼 것. 나머지 글자는 그대로.
     - (거짓, 거짓): 지금 글 그대로(`CSV·XLSX·인쇄 숫자와 리포트 API의 일치`).
     - (거짓, 참): `run 하나의 CSV·XLSX·비교 XLSX·인쇄 숫자와 리포트 API의 일치`.
  5. **`raw.json`**: 비교 시험은 `run_ids`(배열, 비었으면 키 없음)를 싣고 `run_id`는 싣지 않는다. `"compare": true`를 싣는다. 그 밖의 키는 그대로.
  6. **표본 보고서**(`VERIFY_SAMPLE_OUT`): 비교 시험 블록 둘을 더한다 — 모두 일치인 것 하나, 가장 긴 모양 하나(줄 이름 `비교 CSV(기준 run 3) · 스텝 통계의 변화율`에 어긋난 칸 20개 + 「보이지 않은 나머지」 줄, 64자 글자).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `report_test.rs`(도우미 `case(..)`에 `compare`·`run_ids`를 채운다):
  - `compare_block_has_no_new_conn_text`: 비교 시험 블록에 `새 연결 요청`이 없고 보통 시험 블록에는 있다.
  - `compare_block_lists_run_ids`: `run_ids = ["A…","B…"]`이면 `· run A…, B…`가 있다. 비었으면 `· run `이 그 블록에 없다.
  - `compare_definition_present_only_with_compare_cases`: 풀이 낱말 `<dt>비교 내보내기</dt>`가 비교 시험이 있을 때만 있다.
  - `confirmed_sentence_mentions_compare_csv`: 모두 일치이고 비교 시험이 든 판에 위 3의 문장이 있다. 모두 일치이고 비교 시험이 없는 판에는 없다.
  - `compare_only_run_says_nothing_about_single_run_files`: 비교 시험 하나뿐인 모두 일치 판 — `<dt>내보낸 파일</dt>`과 `내려받은 CSV·XLSX의 숫자가`가 없고, `<dt>비교 내보내기</dt>`가 있고, 「확인된 것」 줄이 3a의 문장과 글자까지 같고 `빠짐없이 세고`가 없으며, 「판단할 수 없는 것」에 `run 하나의 CSV·XLSX·비교 XLSX·인쇄 숫자와 리포트 API의 일치`가 있다.
  - `cannot_sentence_with_compare`: 보통 시험(내보낸 파일 줄 있음) + 비교 시험이면 `비교 XLSX·계단 내보내기·진단 내보내기(run 하나·비교)·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치`가 있고 `비교 내보내기·계단`이 없다. 비교 시험이 없으면 지금 글 그대로.
  - `compare_case_with_setup_run_has_no_setup_definition`: 비교 시험만 있는 판에 `<dt>준비 스텝</dt>`이 없다.
  - `raw_json_compare_case`: `run_ids` 배열·`compare: true`가 있고 `run_id` 키가 없다. 보통 시험에는 `compare` 키가 없다.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test report_test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + clippy.
- [ ] **Step 5: 표본 보고서를 만들어 넘침을 잰다** — `VERIFY_SAMPLE_OUT=<스크래치패드 폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 만든 `report.html`을 Playwright로 열어 인쇄 폭 718px(`emulateMedia print`)과 화면 폭에서 `document.documentElement.scrollWidth > clientWidth`인지, 표의 칸마다 `scrollWidth > clientWidth`인 것이 있는지를 잰다. 기대: 둘 다 0. 넘치면 CSS를 더하지 말고 멈춰 보고한다. 스크린샷을 눈으로 훑는다.
- [ ] **Step 6: 커밋** — `feat(verify): 보고서에 비교 내보내기 시험을 싣는다 (verify-export-compare A)`.

---

### Task 6: 실제 컨트롤러의 파일로 확인

**Files:**
- Modify: `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: `handicap_verify::exports_compare::{compare_compare_csv, compare_export_items, CompareFile, Seen}`, `handicap_controller::export::comparison_to_csv`, 지금 있는 `export_fixture()`.

- [ ] **Step 1: 테스트를 쓴다.**
  - `structure_yaml_parses_in_engine`: 지금은 `c.structure.as_ref().unwrap()`을 부른다 — 비교 시험은 run마다의 YAML을 모두 엔진으로 읽고, `setup` 유무는 run의 `structure`로 판단하되 `structure`가 None인 run(`cmp_over60`)은 「준비 없음」으로 본다.
  - `short_suite_matches_truth`(Task 4에서 건너뛰게 한 곳을 채운다). 이 테스트의 시험 고리는 모든 시험에 run 하나의 파일 줄 7개(`steady`는 16개)와 `prefixes` 고리의 정답 서버 대조 줄(「본문까지 표본 수」 등)을 요구한다 — `cmp_change`는 고리 맨 앞에서 아래 단언만 하고 `continue`한다(Global Constraints ⑥): `cmp_change`의 내보낸 파일 줄 이름이 순서대로 아래 16개이고 모두 일치이며 「기다린 갈래」 말고는 `cells > 0`:
    - 기준 run 1·2·3마다 `비교 CSV(기준 run N) · 요약 지표의 run별 값`·`… · 요약 지표의 변화율`·`… · 스텝 통계의 run별 값`·`… · 스텝 통계의 변화율`·`… · 기준 줄`
    - 끝에 `기다린 갈래`(값 0)
    - `cmp_change`의 항목은 이 16개뿐이다(정답 서버 대조 줄 없음). `c.compare`가 참, `c.seconds`·`c.steady`가 None.
  - `real_comparison_to_csv_matches_verify`(spec R19 ②): `export_fixture()`에서 리포트 셋을 만든다. 픽스처의 `summary.stats`는 이미 `max_us` 60,000,000·`capped` 참이다(`grep -n 'fn export_fixture' -A 30 crates/controller/tests/measurement_truth_test.rs`로 확인하고 쓴다). ⓐ 그대로(잘림) ⓑ `summary.stats`의 `max_us`를 50,000,000·`capped`를 거짓으로, `p95_us`를 1,000 올린 것(잘리지 않음 — ⓐ와는 한쪽만 잘림) ⓒ ⓐ에서 `summary.stats.p95_us`만 2,000 올린 것(ⓐ와는 둘 다 잘림). run id는 서로 다른 26자. 기준 0·1·2마다 `comparison_to_csv(&reports, base)`의 바이트를 `parse_csv` → `compare_compare_csv`(리포트는 `serde_json::to_value`)에 넣어 모든 줄이 일치인 것을 본다. 이어 ⓑ의 JSON에서 `summary.stats.p95_us`를 1 올려 넣으면 `요약 지표의 run별 값`과 `요약 지표의 변화율` 줄이 불일치인 것을 본다.
- [ ] **Step 2: 돌린다** — `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --test measurement_truth_test`. 기대: 통과. **`cmp_change`의 어느 줄이든 불일치이거나 「기다린 갈래」가 0이 아니면 테스트·규칙을 고쳐 덮지 말고 멈춰** 그 줄의 `details`와 함께 보고한다(spec R23).
- [ ] **Step 3: 되돌려 확인** — `crates/controller/src/export.rs`의 `delta`에서 `(val - base) / base`를 `(val - base) / val`로 Edit한 뒤 `real_comparison_to_csv_matches_verify`가 「변화율」 줄 불일치로 실패하는 것을 보고 Edit으로 되돌린다. `git diff --stat crates/controller/src`가 비었는지 확인한다.
- [ ] **Step 4: 커밋** — `test(verify): 실제 비교 CSV로 맞대기를 확인한다 (verify-export-compare A)`.

---

### Task 7: 라이브 실측과 문서

**Files:**
- Modify: `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`

이 task는 orchestrator가 직접 한다(실측은 subagent에 맡기지 않는다).

- [ ] **Step 1: 전체 판 3번** — `cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify`(또는 `just verify-measurement`가 쓰는 빌드) 뒤 `just verify-measurement`를 3번. 기대: 종료 코드 0, 모든 줄 일치, 비교 시험 넷의 「기다린 갈래」 값 0. 항목 수·걸린 초를 적는다(앞 값 986항목 · 502초).
  - **`cmp_setup`의 `기다린 갈래`가 0이 아니면**(준비 스텝이 있는 run에 유지 구간이 잡히지 않아 `basis` 줄이 `whole`뿐인 경우 등) 조건을 혼자 바꾸지 말고 멈춰, 그 run의 리포트 `basis` 블록과 함께 사용자에게 보고한다.
  - 어느 줄이든 불일치면 멈춰 `--dump-exports` 결과와 함께 보고한다.
- [ ] **Step 2: 짧은 판 5번** — `just verify-measurement --suite short`를 5번. 기대: 모두 일치. 커밋 게이트(디버그 빌드)가 늘어난 초는 따로 잰다: Task 1을 디스패치하기 전에 orchestrator가 `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth`가 찍는 그 테스트의 걸린 초를 한 번 적어 두고, 여기서 같은 명령을 다시 돌려 차이를 적는다.
- [ ] **Step 3: `--dump-exports` 한 번** — `exports-cmp_change.csv`에서 `error_rate`의 빈 변화율 칸(기준 run 1)과 값이 든 변화율 칸, `exports-cmp_over60.csv`에서 `capped` 칸, `exports-cmp_steps.csv`에서 한쪽에만 있는 스텝의 빈 칸, `exports-cmp_setup.csv`에서 `basis` 줄의 `steady`·`whole`을 연다. 덤프에 절대 시각이 없는지 `grep`으로 본다(run id는 띄우기 방식에서 알 수 없으므로 Step 4에서 본다).
- [ ] **Step 4: 붙기 방식 한 번** — `just run-controller`로 띄운 컨트롤러에 `--only cmp_change`·`--only cmp_steps`로 붙어 돌린다. `--dump-exports`를 함께 준다. `raw.json`에 `run_ids`가 있고 보고서 시험 블록에 `· run …, …`이 있는지 본다. 그 `run_ids`의 id마다 `grep -c`로 센다: `exports-cmp_*.csv`는 0줄, `report.html`은 1줄(그 시험 블록 머리의 「· run …」 한 줄뿐). 띄우기 전 8080 포트의 소유자를 확인한다(루트 `CLAUDE.md`).
- [ ] **Step 5: 되돌려 확인(라이브, US3)** — `crates/controller/src/export.rs`의 `delta`를 Task 6 Step 3처럼 틀리게 고쳐 컨트롤러를 다시 빌드하고 `--only cmp_change`(짧은 판)를 돌린다. 기대: 변화율 줄 불일치, 종료 코드 1. Edit으로 되돌리고 다시 빌드한 뒤 `git diff --stat crates/controller/src`가 비었는지 확인한다. 커밋하지 않는다. 같은 자리에서 `--only cmp_change`만 돌린 보고서에 「내보낸 파일」 풀이 글과 `내려받은 CSV·XLSX의 숫자가` 문장이 없는지도 본다.
- [ ] **Step 6: 실제 전체 판 보고서의 넘침** — Step 1의 `report.html` 하나를 Task 5 Step 5와 같은 방법으로 잰다.
- [ ] **Step 7: 문서** — `docs/dev/measurement-verification.md` 7절에 「비교 내보내기(verify-export-compare 조각 A)」 소절을 더한다: 무엇을 맞대는가(사슬) · 비교 시험 넷의 조건 표 · 묶음과 줄 이름 · 변화율의 약속(식·갈래·글자) · 「기다린 갈래」 · 실측(날짜·커밋·전체 판 3번과 짧은 판 5번의 항목 수·걸린 초·늘어난 커밋 게이트 초) · 보지 않는 것(비교 XLSX는 조각 B, 진단 넷, 색, run 넷 이상, 줄의 순서). 「보지 않는 것」 소절의 「비교 내보내기」를 「비교 XLSX(조각 B)」로 고친다. `crates/verify/CLAUDE.md`에 한 줄: 비교 시험은 정답 서버와 맞대지 않는다 · 변화율은 약속한 식을 따로 계산해 글자까지 맞댄다 · 갈래가 안 나오면 「기다린 갈래」가 불일치다 · 시험 조건을 바꿔 덮지 않는다 (verify-export-compare).
- [ ] **Step 8: `scripts/measurement-tolerances.py`가 새 `raw.json`을 읽는지** — Step 1의 결과 폴더로 스크립트를 한 번 돌려 오류 없이 끝나는지 본다(비교 시험에는 응답 시간 줄이 없다). 오류가 나면 스크립트가 그 시험을 건너뛰게 고치고 같은 커밋에 넣는다.
- [ ] **Step 9: 커밋** — `docs: 비교 내보내기 조각 A 실측과 쓰는 법 (verify-export-compare A)`.

---

## Self-Review 기록

- spec 조각 A의 요구사항 ↔ task: R1·R4–R9 → Task 4 · R2·R2a·R3 → Task 3(+6·7에서 실제 갈래 확인) · R10–R13(CSV)·R20·R21(CSV)·R22·R25(A) → Task 2 · R14–R16(CSV) → Task 1 · R17 → Task 1 · R18 → Task 2 · R19 → Task 6 · R23·R24 → Task 7(R24: 붙기 방식의 404는 Task 4 `compare_file_404_is_one_line`) · §5 → Task 5 · §7 보안 리뷰·§8 → Task 7과 `finish-slice`.
- 조각 B로 넘긴 것: `compare.xlsx` 받기, R21a, XLSX 묶음, R17·R18·R19의 XLSX 몫, R25의 B 갈래, 「판단할 수 없는 것」의 최종 글, `Change`의 XLSX 글자(`▲ +50.0%` 등 — `Change`·`Dir`은 이 조각이 이미 만든다).
