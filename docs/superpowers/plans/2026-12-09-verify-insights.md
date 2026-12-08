# verify-insights — 진단 내보내기 네 곳 맞대기 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`가 진단 CSV 둘(`report-insights.csv`·`compare-insights.csv`)과 두 XLSX의 `Insights` 시트를 리포트 JSON의 `insights`와 줄·칸 하나하나 맞댄다.

**Architecture:** 새 모듈 `crates/verify/src/exports_insights.rs` 하나가 「리포트 진단 → 기다리는 칸」을 만들고 네 곳(CSV·XLSX × run 하나·비교)이 그것을 함께 쓴다. 줄은 열쇠가 아니라 순서로 짝짓는다. 묶음 그릇(`Bundle`)·CSV 읽기(`parse_csv`)·XLSX 읽기(`read_xlsx_sheets`)·가림(`hide_times`·`masked`)은 지금 것을 그대로 쓴다.

**Tech Stack:** Rust(`crates/verify`, `serde_json::Value`), 컨트롤러 통합 테스트(`crates/controller/tests/measurement_truth_test.rs`).

**Spec:** `docs/superpowers/specs/2026-12-09-verify-insights-design.md` (요구사항 번호 R1–R22는 이 spec의 것). 앞 spec: `docs/superpowers/specs/2026-12-07-verify-export-design.md`, `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md`.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다(`just verify-measurement-deps`). 진단 칸 이름 21개는 검증 도구가 **자기 상수로 따로** 가진다(컨트롤러의 `INSIGHT_COLUMNS`를 가져오지 않는다) — 두 목록이 같은지는 Task 6의 실제 파일 테스트가 본다.
- 엔진·워커·컨트롤러 본체(`crates/controller/src`)·proto·DB·UI는 고치지 않는다.
- 허용 폭 없음. 같은지는 늘 **가리기 전 글자**로 본다. 가림(run id → `run N`, 시각으로 보이는 값)은 보이는 글자에만.
- 파일에서 온 글자는 `clip_text`를 거쳐서만 보고서·덤프에 싣는다(`Bundle`·`CellCheck::new`가 한다). 라이브러리 오류 글자는 싣지 않는다.
- 묶음 이름·줄 이름·사유 글은 아래 「글자 표」 그대로(spec R4·R7). 보고서 글(R13·R14)은 spec의 글자 그대로.
- 결함을 변호하는 주석을 쓰지 않는다(working-rules §7). 주석은 사실만.
- 커밋·게이트 명령에 `| tail`/`| head` 금지, `--no-verify` 금지. cargo 커밋 게이트는 수 분 걸린다 — 단일 FOREGROUND 호출(600000ms). 게이트 전에 `cargo build -p handicap-worker`를 끝내 둔다.
- 워크트리 루트에 `.md`를 새로 쓰지 않는다. 구현 보고는 `.superpowers/sdd/`에.

### 글자 표 (모든 task 공통 — brief에 글자 그대로 붙인다)

| 쓰임 | 글자 |
|---|---|
| 묶음 이름(진단 CSV 본문) | `진단 줄` |
| 묶음 이름(진단 CSV 끝 블록) | `응답 시간 기준 줄` (= `exports::BUNDLE_LATENCY_BASIS`) |
| 묶음 이름(XLSX 시트) | `진단 시트` |
| run 하나 진단 CSV의 줄 이름 | `file_label(basis, "진단 CSV", <묶음 이름>)` → `진단 CSV · 진단 줄`, `run 전체 기준 진단 CSV · 진단 줄` 등 |
| run 하나 XLSX 줄 이름 | `file_label(basis, "XLSX", "진단 시트")` |
| 비교 진단 CSV의 줄 이름 | `비교 진단 CSV · 진단 줄`, `비교 진단 CSV · 응답 시간 기준 줄` |
| 비교 XLSX 줄 이름 | `xlsx_label(base, "진단 시트")` → `비교 XLSX(기준 run N) · 진단 시트` |
| 덤프 `file` | run 하나 진단 CSV `insights-csv` · 비교 진단 CSV `비교 진단 CSV` · XLSX는 지금 그대로(`xlsx`, `비교 XLSX(기준 run N)`) |
| 읽지 못한 파일 | `file_label(basis, "진단 CSV", "파일을 읽지 못함")`, `비교 진단 CSV · 파일을 읽지 못함` |
| run 구성이 맞지 않음(비교) | `비교 진단 CSV · run 구성이 맞지 않음` |
| 사유: 진단 목록 없음 | `리포트에 진단 목록이 없음` |
| 사유: 진단이 너무 많음 | `리포트의 진단이 너무 많음` |
| 본문 줄 이름 | `진단 N · <kind>` (kind를 글자로 읽지 못하면 `진단 N`), 비교는 `run N · 진단 M · <kind>` |
| 모르는 run_id의 남는 줄(줄 이름·덧말) | `어느 run의 id와도 같지 않은 run_id` |

## Review Focus

spec이 함의하지만 놓치기 쉬운 입력. 각 줄의 테스트는 괄호 안 task가 가진다.

1. **진단 본문 가운데 빈 줄이 낀 파일** — 빈 줄 뒤의 진단 줄들이 다른 블록이 되어 「남는 줄」이 되고 리포트의 뒤 진단은 「없는 줄」이 되어야 한다. 조용히 이어 붙이지 않는다. (Task 1 `blank_line_inside_body_splits_block`)
2. **쉼표·따옴표·줄바꿈이 든 글자 칸** — CSV 인용을 푼 글자와 리포트 글자가 같아야 일치. (Task 6 실제 파일의 `step_id`)
3. **파일의 남는 진단 줄이 수만 개** — 덧말·덤프는 `EXTRA_ROWS`(20)개까지만, 나머지는 「보이지 않은 나머지」. (Task 1 `many_extra_rows_are_capped`)
4. **비교에서 가운데 run만 진단이 없음** — 그 run은 줄이 0개여야 하고 앞뒤 run의 줄 짝짓기가 밀리지 않는다. (Task 3 `middle_run_without_insights`)
5. **32,767자를 넘는 `step_id`** — XLSX는 앞 32,767자와, CSV는 통째 글자와 같아야 일치. (Task 2 `long_step_id_is_cut_in_xlsx_only`)

## 사실 확인 (plan을 쓰며 돌린 명령 — 디스패치 전에 다시 돌린다)

| # | 사실 | 명령 |
|---|---|---|
| P1 | `lib.rs`의 모듈은 16개이고 `exports_insights`는 없다. | `cat crates/verify/src/lib.rs` |
| P2 | `Bundle::with_label(file, name, basis, label, keep, budget)`·`Bundle::cell`·`cell_shown`·`extra`·`missing_rows`·`bad_line`·`finish`가 `pub(crate)`다. | `grep -n 'pub(crate) fn' crates/verify/src/exports.rs` |
| P3 | `compare_latency`·`analyze_header`는 `exports.rs`의 비공개 함수다(이 plan이 `pub(crate)`로 연다). `guard_ranges`·`float_text`·`BLANK`은 `exports_xlsx.rs`의 비공개다(같다). | `grep -n '^fn compare_latency\|^fn analyze_header' crates/verify/src/exports.rs`, `grep -n '^fn guard_ranges\|^fn float_text\|^const BLANK' crates/verify/src/exports_xlsx.rs` |
| P4 | `READ_SHEETS`는 일곱, `COMPARE_READ_SHEETS`는 다섯이고 `Insights`가 없다. `KNOWN_SHEETS`(아홉)에는 있다. | `grep -n 'READ_SHEETS' -A 9 crates/verify/src/xlsx_read.rs`, `grep -n 'pub const KNOWN_SHEETS' -A 11 crates/verify/src/exports_xlsx.rs` |
| P5 | `ExportFile { … }` 리터럴은 `driver.rs` 1곳·`tests/exports_test.rs` 3곳, `compare_export_items(` 호출은 `driver.rs` 1곳·`tests/exports_compare_test.rs` 4곳이다. | `grep -n 'ExportFile {\|compare_export_items(' crates/verify/src/*.rs crates/verify/tests/*.rs crates/controller/tests/*.rs` |
| P6 | 짧은 판 테스트는 시험마다 줄 이름 목록을 순서까지 맞댄다(`cmp_change` 목록 · `steady` 목록 · 그 밖 목록). | `grep -n '응답 시간 기준 줄\|기다린 갈래' crates/controller/tests/measurement_truth_test.rs` |
| P7 | 보고서 글 테스트에서 진단을 말하는 줄은 넷이다(「판단할 수 없는 것」 셋 + 「내보낸 파일」 풀이 하나). 「비교 내보내기」 풀이는 상수 `COMPARE_DEF`로 통째 단언한다. | `grep -n '진단' crates/verify/tests/report_test.rs`(4줄), `grep -n 'COMPARE_DEF' crates/verify/tests/report_test.rs` |
| P8 | `XCell`은 `Num`·`Bool`·`Text`·`Other`이고 `cell_text(None)`은 `빈 칸`이다. | `grep -n 'pub fn cell_text' -A 9 crates/verify/src/exports_xlsx.rs` |

## 파일 구성

| 파일 | 일 |
|---|---|
| `crates/verify/src/exports_insights.rs` (새로) | 진단 칸 상수 · 기다리는 칸 만들기(CSV 글자·XLSX 글자) · 순서 짝짓기 · 네 곳의 맞대기 함수 |
| `crates/verify/src/lib.rs` | `pub mod exports_insights;` |
| `crates/verify/src/exports.rs` | `compare_latency`·`analyze_header`를 `pub(crate)`로 · `ExportFile`에 `insights_csv` 칸 · `export_items`가 진단 CSV 줄을 잇는다 |
| `crates/verify/src/exports_xlsx.rs` | `guard_ranges`·`float_text`·`BLANK`을 `pub(crate)`로 · `compare_xlsx`가 `진단 시트` 묶음을 잇는다 |
| `crates/verify/src/exports_compare.rs` | `compare_export_items`에 비교 진단 CSV 인자 |
| `crates/verify/src/exports_compare_xlsx.rs` | `compare_compare_xlsx`가 `진단 시트` 묶음을 잇는다 |
| `crates/verify/src/xlsx_read.rs` | 두 읽기 목록에 `Insights` |
| `crates/verify/src/driver.rs` | 진단 CSV 둘 받기 |
| `crates/verify/src/report.rs` | R13·R14 글 |
| `crates/verify/tests/exports_insights_test.rs` (새로) | R15 단위 테스트 |
| `crates/verify/tests/{exports_test,exports_compare_test,exports_xlsx_test,exports_compare_xlsx_test,xlsx_read_test,report_test,driver_test}.rs` | 바뀐 시그니처·글자에 맞춤 |
| `crates/controller/tests/measurement_truth_test.rs` | R16·R17·R18 |
| `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md` | R22 |

## 맞대는 약속 (Task 1–3 공통 — 세 task의 brief에 이 절을 글자 그대로 붙인다)

**칸 21개와 형.** 순서는 컨트롤러의 `INSIGHT_COLUMNS`와 같다.

| 칸 | 형 | CSV 기대 글자 | XLSX 기대 글자(`cell_text` 꼴) |
|---|---|---|---|
| `kind`·`severity`·`metric`·`status_class`·`cause` | 글자 | 그 글자 | `"글자"`(32,767자 넘으면 앞 32,767자), 빈 글자면 `빈 칸` |
| `step_id`·`error_kind` | 글자(가드) | `=`·`+`·`-`·`@`·탭·CR로 시작하면 앞에 `'`를 붙인 글자, 아니면 그 글자 | 위 글자 칸과 같다(`'`를 붙이지 않는다) |
| `value`·`pct`·`recommended`·`recommended_workers`·`achieved_per_sec`·`target_per_sec`·`runner_up_ms` | 소수 | `as_f64()`가 유한하면 `format!("{v}")` | 같은 `format!("{v}")` |
| `count`·`typical_in_flight`·`max_in_flight`·`drop_seconds`·`measured_seconds` | 부호 없는 정수 | `as_u64()`의 십진 글자 | `uint_text`(2^53 넘으면 읽지 못함) |
| `window_seconds`·`onset_second` | 부호 있는 정수 | `as_i64()`의 십진 글자 | `int_text` |

- 키가 없음 → CSV 빈 글자(`Some("")`), XLSX `빈 칸`.
- 키는 있는데 형이 다름(`null`·글자 자리의 수·유한하지 않은 수·정수 자리의 소수) → 읽지 못함(`want: None`) — 어떤 칸과도 같지 않다.
- 진단 원소가 객체가 아니면 21칸 모두 `want: None`.

**리포트를 먼저 본다.** `report.get("insights")`가 배열이 아니면(키 없음 포함) 줄 없는 불일치 한 줄(`no_rows_item`, 사유 `리포트에 진단 목록이 없음`). 배열 길이가 `MAX_REPORT_STEPS`(10,000)를 넘으면 같은 꼴로 사유 `리포트의 진단이 너무 많음`. 비교는 run 가운데 하나라도 그러면 그 묶음 전체가 그렇다(먼저 걸린 사유 — 목록 없음이 먼저).

**머리글.** 기다리는 이름마다 맞댄 칸 하나: `b.cell("머리글", <이름>, Some("있음"|"없음"), Some("있음"))`. 같은 이름 둘·모르는 이름은 지금의 `analyze_header`(CSV)·XLSX 머리글 규칙대로 1칸씩 남는 것. 머리글 줄이 없으면 이름 모두 「없음」.

**본문.** 리포트 i째 진단 ↔ 파일 i째 본문 줄. 칸은 머리글 이름의 자리에서 읽는다(그 이름의 머리글이 없으면 `got: None`). 파일에 줄이 모자라면 모자란 진단마다 `missing_rows`. 남는 줄마다 `extra` 하나. 본문 줄의 칸 수가 머리글보다 많으면(CSV) 그 줄에 `extra` 하나 더(「남는 칸」). XLSX는 `headless_cells`를 쓴다.

**맞댄 칸 수.** 진단 n개, 어긋남 없음: run 하나 `21 × (1 + n)`, 비교 `22 × (1 + 전체 줄 수)`.

---

### Task 1: 기다리는 칸과 run 하나의 진단 CSV

**Files:**
- Create: `crates/verify/src/exports_insights.rs`
- Create: `crates/verify/tests/exports_insights_test.rs`
- Modify: `crates/verify/src/lib.rs`(모듈 한 줄), `crates/verify/src/exports.rs`(`compare_latency`·`analyze_header` → `pub(crate)`), `crates/verify/src/exports_xlsx.rs`(`guard_ranges` → `pub(crate)`)

**Interfaces:**
- Consumes: `exports::{Bundle, Budget, Compared, ExpRow, ExpCell, exp_cell, no_rows_item, file_label, header_index, lookup, clip_text, MAX_REPORT_STEPS, BUNDLE_LATENCY_BASIS}`, `exports_xlsx::{hide_times, guard_ranges}`, `compare::SecondFrame`.
- Produces:
  - `pub const INSIGHT_COLUMNS: [&str; 21]`
  - `pub const BUNDLE_INSIGHT_ROWS: &str = "진단 줄";`
  - `pub const BUNDLE_X_INSIGHTS: &str = "진단 시트";`
  - `pub const INSIGHTS_CSV_TAG: &str = "insights-csv";`
  - `pub(crate) const REASON_NO_INSIGHTS: &str = "리포트에 진단 목록이 없음";`
  - `pub(crate) const REASON_TOO_MANY_INSIGHTS: &str = "리포트의 진단이 너무 많음";`
  - `pub(crate) fn insight_list(report: &Value) -> Result<&[Value], &'static str>` — 배열이 아니면 `Err(REASON_NO_INSIGHTS)`, 10,000개 넘으면 `Err(REASON_TOO_MANY_INSIGHTS)`.
  - `pub(crate) fn insight_csv_cells(insight: &Value) -> Vec<ExpCell>` — 21칸, 위 「맞대는 약속」 표의 CSV 열. (XLSX 쪽은 Task 2가 더한다 — 이 task에서 쓰이지 않는 것을 만들면 `clippy -D warnings`의 dead_code에 걸린다.)
  - `pub(crate) fn insight_row_name(n: usize, insight: &Value) -> String` — `진단 N · <kind>` / `진단 N`.
  - `pub fn compare_insights_csv(rows: &[Vec<String>], report: &Value, basis: &'static str, frame: Option<&SecondFrame>, keep_checks: bool) -> Compared` — 줄: `진단 줄`, 그리고 리포트에 `latency_basis`가 있으면 `응답 시간 기준 줄`. 끝에 `hide_times(.., &guard_ranges(report, frame))`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/exports_insights_test.rs`. 도우미: `fn report(insights: Value) -> Value`(`{"insights": …, "latency_basis": {"selected": "body"}}`), `fn csv(text: &str) -> Vec<Vec<String>>`(`parse_csv`), `fn two() -> Value`(진단 둘: ① `{"kind":"slowest_step","severity":"info","step_id":"s1","metric":"p95_ms","value":12.5,"runner_up_ms":3.0}` ② `{"kind":"status_class","severity":"warning","pct":0.25,"count":7,"status_class":"5xx"}`), `const HEAD: &str`(21개 이름을 쉼표로). 진단 둘의 올바른 파일:

  ```text
  <HEAD>
  slowest_step,info,s1,p95_ms,12.5,,,,,,,,,,,3,,,,,
  status_class,warning,,,,0.25,7,5xx,,,,,,,,,,,,,
  
  latency_basis,body
  ```

  테스트(이름 = 단언):
  - `all_match_counts_cells` — 위 파일 → 줄 이름 `["진단 CSV · 진단 줄", "진단 CSV · 응답 시간 기준 줄"]`, 둘 다 `Verdict::Match`, 첫 줄 `cells == Some(63)`(21 × 3), 둘째 줄 `cells == Some(1)`.
  - `basis_prefix_is_applied` — `basis = "steady"` → 첫 줄 이름 `유지 구간 기준 진단 CSV · 진단 줄`.
  - `no_insights_header_only` — `insights: []`, 파일은 머리글 + 빈 줄 + `latency_basis,body` → 첫 줄 일치, `cells == Some(21)`.
  - `missing_list_is_mismatch_without_cells` — `insights` 키 없음 / `"insights": 3` 각각 → 첫 줄 `Verdict::Mismatch`, `cells == Some(0)`, `note == Some("리포트에 진단 목록이 없음")`.
  - `too_many_insights_is_one_line` — `insights` 10,001개 → 첫 줄 불일치, `cells == Some(0)`, `note == Some("리포트의 진단이 너무 많음")`.
  - `one_cell_differs` — 파일의 `12.5`를 `12.6`으로 → 첫 줄 `measured == 1.0`.
  - `last_row_missing` — 파일에서 둘째 진단 줄을 뺌 → `measured == 21.0`.
  - `extra_row` — 진단 줄 하나를 더 붙임 → `measured == 1.0`.
  - `header_column_missing` — 머리글과 본문에서 `pct` 칸을 뺌 → `measured == 3.0`.
  - `unknown_header` — 머리글 끝에 `zzz`, 본문 줄 끝에 빈 칸 하나씩 → `measured == 1.0`.
  - `row_longer_than_header` — 첫 본문 줄 끝에 `,x` → `measured == 1.0`.
  - `swapped_order_is_mismatch` — 두 본문 줄의 순서를 바꿈 → 불일치(`measured >= 2.0`).
  - `guard_prefix_in_csv` — 진단 `{"kind":"k","severity":"info","step_id":"=1+1","error_kind":"-x"}`: 파일 칸이 `'=1+1`·`'-x`면 일치, `=1+1`이면 불일치.
  - `null_key_is_unreadable` — 진단에 `"pct": null`, 파일 그 칸은 빈 칸 → 불일치 `measured == 1.0`.
  - `non_object_insight` — `insights: [5]`, 파일 본문 한 줄(21칸 빈 칸) → `measured == 21.0`.
  - `latency_value_differs` / `latency_block_missing` — 끝 줄을 `latency_basis,header`로 / 끝 블록을 뺌 → 둘째 줄 불일치.
  - `no_latency_in_report_makes_tail_extra` — 리포트에 `latency_basis` 없음, 파일에는 끝 줄 있음 → 줄은 `진단 줄` 하나뿐이고 `measured == 1.0`.
  - `blank_line_inside_body_splits_block` — 두 진단 줄 사이에 빈 줄 → `measured == 22.0`(없는 줄 21 + 남는 줄 1).
  - `many_extra_rows_are_capped` — 남는 줄 30,000개, `keep_checks = true` → `measured == 30000.0`, `details.len() == 21`(20줄 + `보이지 않은 나머지 …`), 그 묶음의 `checks`에서 `column`이 빈 것은 21개(20 + `보이지 않은 나머지` 행).
  - `empty_file` — 줄 0개 → 첫 줄 `measured == 63.0`(머리글 21 + 진단 둘 42), 둘째 줄 불일치.
  - `dump_file_tag` — `keep_checks = true` → 모든 `checks[i].file == "insights-csv"`, 첫 본문 칸의 `row == "진단 1 · slowest_step"`.

- [ ] **Step 2: 테스트가 실패하는지 본다**

  Run: `cargo nextest run -p handicap-verify --test exports_insights_test`
  Expected: 컴파일 실패(`exports_insights` 모듈 없음).

- [ ] **Step 3: 구현한다** — 위 Produces의 시그니처대로. `Bundle::with_label(INSIGHTS_CSV_TAG, <묶음 이름>, basis, file_label(basis, "진단 CSV", <묶음 이름>), keep_checks, &budget)`. 블록 나누기는 `compare_csv`와 같은 식(`rows.split(|r| r.is_empty()).filter(|b| !b.is_empty())`). 끝 줄 찾기: 리포트에 `latency_basis`가 객체일 때, 첫 블록 뒤의 블록 가운데 줄이 하나이고 첫 칸이 `latency_basis`인 **첫** 블록 → `compare_latency`(기대 값은 `compare_csv`가 쓰는 것과 같은 식 — `report["latency_basis"]["selected"]`의 글자). 그 밖의 뒤 블록의 줄은 `진단 줄` 묶음의 `extra`. `insights`를 읽지 못했을 때(`insight_list`가 `Err`)는 `진단 줄` 자리에 `no_rows_item("진단 CSV", basis, BUNDLE_INSIGHT_ROWS, reason)`만 내고 `응답 시간 기준 줄`은 평소대로 낸다.

- [ ] **Step 4: 테스트가 통과하는지 본다**

  Run: `cargo nextest run -p handicap-verify --test exports_insights_test`
  Expected: PASS.

- [ ] **Step 5: 되돌려 확인** — `insight_csv_cells`에서 `runner_up_ms` 칸의 기대 글자를 빈 글자로 바꾸면 `all_match_counts_cells`가, 본문 짝짓기를 `i + 1`째 줄로 바꾸면 `swapped_order_is_mismatch` 밖의 여러 테스트가 실패하는지 각각 보고 원복한다. 결과(실패한 테스트 이름)를 보고에 적는다.

- [ ] **Step 6: 커밋**

  ```bash
  git add crates/verify/src/exports_insights.rs crates/verify/src/lib.rs crates/verify/src/exports.rs crates/verify/src/exports_xlsx.rs crates/verify/tests/exports_insights_test.rs
  git commit -m "feat(verify): 진단 CSV를 리포트의 진단과 순서대로 맞댄다 (verify-insights)"
  ```

### Task 2: run 하나 XLSX의 `진단 시트`

**Files:**
- Modify: `crates/verify/src/exports_insights.rs`, `crates/verify/src/exports_xlsx.rs`(`float_text`·`BLANK` → `pub(crate)`, `compare_xlsx`에 한 줄), `crates/verify/src/xlsx_read.rs`(`READ_SHEETS`에 `Insights` — 길이 8)
- Test: `crates/verify/tests/exports_insights_test.rs`, 그리고 깨지는 기존 테스트(`crates/verify/tests/exports_xlsx_test.rs`·`xlsx_read_test.rs`, `crates/controller/tests/measurement_truth_test.rs`)

**Interfaces:**
- Consumes: Task 1의 `insight_list`·`insight_row_name`·상수, `exports_xlsx::{Row, sheet_rows, headless_cells, sheet_missing, add_stray, cell_text, uint_text, int_text, float_text, BLANK}`, `xlsx_read::{XBook, XSheet, XCell}`.
- Produces:
  - `pub(crate) fn insight_xlsx_cells(insight: &Value) -> Vec<ExpCell>` — 21칸, 「맞대는 약속」 표의 XLSX 열(`float_text`·`BLANK`을 이 task에서 `pub(crate)`로 연다).
  - `pub(crate) fn insights_sheet_bundle(book: &XBook, report: &Value, basis: &'static str, keep: bool, budget: &Budget) -> Option<(Item, Vec<CellCheck>)>`
  - `insights`를 읽지 못함 → `Some((no_rows_item("XLSX", basis, BUNDLE_X_INSIGHTS, reason), vec![]))`
  - 빈 배열 → `None`(시트가 파일에 있든 없든 — 「시트 구성」 줄이 센다)
  - 비지 않음, 시트 없음 → `sheet_missing`으로 기다린 칸 전부(머리글 21 + 진단마다 21) 어긋남
  - 비지 않음, 시트 있음 → 머리글·본문 맞대기 + `add_stray`
  - `compare_xlsx`는 `branches_bundle` 뒤, `other_bundle` 앞에서 부른다(`hide_times`는 지금처럼 맨 끝에서 모든 묶음에 걸린다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_insights_test.rs`에 더한다. 도우미 `fn sheet(rows: &[&[Option<XCell>]]) -> XBook`(`Insights` 시트 하나, `names = ["Insights"]`; `XSheet`를 만드는 법은 `crates/verify/tests/exports_xlsx_test.rs`의 도우미를 따른다), `fn x_items(book, report) -> Vec<Item>`(`compare_xlsx(&book, &report, None, None, "", false, false).items`에서 이름이 `XLSX · 진단 시트`인 것만). 테스트용 리포트는 `compare_xlsx`의 다른 묶음이 패닉하지 않을 만큼만 채운다(다른 묶음의 판정은 보지 않는다).
  - `xlsx_all_match` — 진단 둘(Task 1의 `two()`), 시트: 머리글 21칸(글자) + 본문 두 줄(글자 칸은 `XCell::Text`, 숫자 칸은 `XCell::Num`, 없는 값은 칸 없음) → 일치, `cells == Some(63)`.
  - `xlsx_empty_list_has_no_line` — `insights: []` → `x_items`가 빔(시트가 있는 책·없는 책 둘 다).
  - `xlsx_missing_list_is_mismatch` — `insights` 키 없음 → 한 줄, 불일치, `cells == Some(0)`, `note == Some("리포트에 진단 목록이 없음")`.
  - `xlsx_sheet_missing` — 진단 둘, 시트 없는 책 → `measured == 63.0`.
  - `xlsx_number_cell_holds_text` — `value` 칸이 `XCell::Text("12.5")` → `measured == 1.0`.
  - `xlsx_text_cell_holds_number` — `kind` 칸이 `XCell::Num(1.0)` → `measured == 1.0`.
  - `xlsx_no_guard_prefix` — `step_id: "=1+1"`: 칸이 `Text("=1+1")`면 일치, `Text("'=1+1")`면 불일치.
  - `long_step_id_is_cut_in_xlsx_only` — `step_id`가 `가` 40,000자: XLSX 칸이 앞 32,767자면 일치·통째면 불일치. 같은 리포트로 `compare_insights_csv`는 통째 글자와 일치.
  - `xlsx_empty_string_is_blank_cell` — `metric: ""`: 칸 없음이면 일치, `Text("")`면 불일치.
  - `xlsx_count_over_2_53_is_unreadable` — `count: 9007199254740993` → 그 칸 불일치.
  - `xlsx_headless_cell_is_extra` — 본문 줄의 22째 열(머리글 없음)에 칸 → `measured == 1.0`.
  - `xlsx_swapped_rows` — 두 본문 줄을 바꿈 → 불일치.
  - `xlsx_extra_row` / `xlsx_last_row_missing` → `1.0` / `21.0`.

- [ ] **Step 2: 실패를 본다** — Run: `cargo nextest run -p handicap-verify --test exports_insights_test` → 새 테스트가 FAIL(`진단 시트` 줄이 없음).

- [ ] **Step 3: 구현한다** — 머리글은 지금 표 시트들과 같이 `sheet_rows(sheet)`의 첫 줄이 **0번 줄일 때만**(`rows.first().filter(|r| r.n == 0)`) 머리글이다. 0번 줄이 없으면 머리글 없음(이름 모두 「없음」)이고 모든 줄이 본문이다. 본문은 그 뒤 줄을 순서대로. 머리글 칸은 `XCell::Text`만 이름으로 본다(글자가 아닌 머리글 칸은 지금 표 맞대기처럼 남는 것 1칸). 칸 글자는 `cell_text`.

- [ ] **Step 4: 기존 테스트를 맞춘다** — `READ_SHEETS`가 8이 되고 진단이 있는 리포트의 줄 목록에 `… XLSX · 진단 시트`가 생긴다. 깨지는 곳을 고친다:
  - `crates/verify/tests/xlsx_read_test.rs`: `read_sheet_names_and_only_compared_sheets`·`single_run_read_ignores_compare_sheets`는 기대 목록에 `Insights`를 더한다. **`read_too_many_cells`의 끝 부분(「읽지 않는 시트의 칸은 세지 않는다」)은 읽지 않는 시트로 `Insights`를 쓰고 있다 — 기대를 `Err`로 뒤집지 말고 그 시트 이름을 `Stairs`로 바꿔 `Ok(1)`을 지킨다**(테스트가 보는 것이 사라지지 않게).
  - `crates/verify/tests/exports_xlsx_test.rs`: 주석·이름이 「Insights·Stairs는 있고 없음만 본다」인 테스트(`grep -n 'Insights' crates/verify/tests/exports_xlsx_test.rs`)는 숫자만 맞추지 말고 지금 사실(「Stairs는 있고 없음만, Insights는 내용을 본다」)로 주석·이름·단언을 고친다. 그 밖에 깨지는 곳은 `cargo nextest run -p handicap-verify`로 찾는다.
  - `crates/controller/tests/measurement_truth_test.rs::real_report_to_xlsx_matches_verify`: 줄 이름 목록에 `run 전체 기준 XLSX · 진단 시트`(와 유지 구간 쪽)를 `분기 시트` 뒤 자리에 더한다.
  - `short_suite_matches_truth`(spec R18): run 하나짜리 시험의 줄 목록을 맞대기 **전에** `label.ends_with(" · 진단 시트")`인 줄을 걸러 내고, 걸러 낸 줄마다 `verdict == Match`이고 `cells.unwrap() >= 1`임을 단언한다. `cmp_change` 목록에도 같은 거르기를 건다(Task 3이 그 줄을 만든다).

- [ ] **Step 5: 통과를 본다**

  Run: `cargo nextest run -p handicap-verify`, 이어서 `cargo nextest run -p handicap-controller --test measurement_truth_test`
  Expected: 둘 다 PASS.

- [ ] **Step 6: 되돌려 확인** — `insights_sheet_bundle`에서 글자 칸 자르기(32,767자)를 빼면 `long_step_id_is_cut_in_xlsx_only`가, `compare_xlsx`의 호출 줄을 빼면 `xlsx_all_match`가 실패하는지 보고 원복.

- [ ] **Step 7: 커밋** — `git add`로 위 파일들, 메시지 `feat(verify): XLSX의 진단 시트를 형까지 맞댄다 (verify-insights)`.

### Task 3: 비교 진단 CSV와 비교 XLSX의 `진단 시트`

**Files:**
- Modify: `crates/verify/src/exports_insights.rs`, `crates/verify/src/exports_compare_xlsx.rs`(`compare_compare_xlsx`에 한 줄), `crates/verify/src/xlsx_read.rs`(`COMPARE_READ_SHEETS`에 `Insights` — 길이 6, 그 위 주석 「`Insights`는 열지 않는다」 삭제)
- Test: `crates/verify/tests/exports_insights_test.rs`, 깨지는 기존 테스트(`xlsx_read_test.rs`·`exports_compare_xlsx_test.rs`, `measurement_truth_test.rs::real_comparison_to_xlsx_matches_verify`)

**Interfaces:**
- Consumes: Task 1·2의 것, `exports_compare::{run_shape_item, masked, latency_text}`, `exports_compare_xlsx::{xlsx_label, x_file_tag}`(비공개면 `pub(crate)`로), `exports_xlsx::guard_ranges_of`.
- Produces:
  - `pub const COMPARE_INSIGHTS_TAG: &str = "비교 진단 CSV";`
  - `pub(crate) const UNKNOWN_RUN_ROW: &str = "어느 run의 id와도 같지 않은 run_id";`
  - `pub fn compare_compare_insights_csv(rows: &[Vec<String>], reports: &[Value], run_ids: &[String], keep_checks: bool) -> Compared` — 줄: `비교 진단 CSV · 진단 줄`, run 가운데 하나라도 `latency_basis`가 객체면 `비교 진단 CSV · 응답 시간 기준 줄`. run 구성이 맞지 않으면(`run_shape_item(reports, run_ids, 0, …)`) `비교 진단 CSV · run 구성이 맞지 않음` 한 줄. 끝에 `hide_times(.., &guard_ranges_of(reports))`.
  - `pub(crate) fn compare_insights_sheet_bundle(book: &XBook, reports: &[Value], run_ids: &[String], base: usize, keep: bool, budget: &Budget) -> Option<(Item, Vec<CellCheck>)>` — 규칙은 Task 2와 같되 「run 가운데 하나라도」. 줄 이름은 늘 `xlsx_label(base, BUNDLE_X_INSIGHTS)`다 — 진단 목록을 읽지 못한 한 줄도 `no_rows_item(x_file_tag(base), "", BUNDLE_X_INSIGHTS, reason)`으로 만든다(Task 2의 `no_rows_item("XLSX", ..)`를 베끼면 `XLSX · 진단 시트`가 된다). `compare_compare_xlsx`는 시트 고리(`for (spec, lines) in &sheets`) 뒤, `hide_times` 앞에서 부른다.

**규칙(spec R7·R11).**
- 본문 줄을 `run_id` 칸의 글자로 run마다 나눈다 — run의 id와 **글자까지 같아야**(대소문자 가림) 그 run의 줄이다. run 안에서 순서대로 짝짓는다. 줄 이름 `run N · 진단 M · <kind>`(kind는 `masked`를 거친다).
- 짝지은 줄의 `run_id` 칸도 맞댄 칸: `b.cell_shown(row, "run_id", same, Some("run N" 또는 가린 파일 글자), Some("run N"))`. 나머지 21칸의 보이는 글자도 `masked`를 거치고 같은지는 가리기 전 글자로(`cell_shown`).
- 어느 run의 id와도 같지 않은 `run_id`의 줄, 머리글에 `run_id`가 없을 때의 모든 본문 줄 → `b.extra(UNKNOWN_RUN_ROW, || UNKNOWN_RUN_ROW.to_string())`.
- 끝 블록: run 가운데 하나라도 `latency_basis`가 객체일 때, 첫 블록 뒤에서 첫 줄이 정확히 `["run_id", "latency_basis"]`인 **첫** 블록. 머리글 2칸을 세고(`머리글` 줄), run마다 `run_id`가 글자까지 같은 첫 줄을 찾아 `run_id` 칸과 값 칸(`latency_text(report)`)을 맞댄다(줄 이름 `run N`). 모르는 `run_id`의 줄·같은 run의 둘째 줄·2칸을 넘는 칸은 `extra`. 블록이 없으면 기다린 칸(2 + 2 × run 수) 모두 어긋남. 그 밖의 뒤 블록의 줄은 `진단 줄` 묶음의 `extra`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — 도우미 `fn ids(n) -> Vec<String>`(`01HX…A`·`…B`·`…C` 꼴 26자 ULID 셋), `fn reports3() -> Vec<Value>`(run 1: `two()`의 진단 둘, run 2: `insights: []`, run 3: 진단 하나 `{"kind":"error_hotspot","severity":"critical","step_id":"s2","pct":0.5,"count":3}`; 셋 다 `latency_basis: {"selected":"body"}` — `run_shape_item`이 통과하도록 `exports_compare_test.rs`의 `fixture_reports`가 채우는 키를 따른다). 올바른 파일: 머리글 22칸, run 1 줄 둘, run 3 줄 하나, 빈 줄, `run_id,latency_basis`, run마다 `<id>,body`.
  - `compare_all_match` — 두 줄 일치, 첫 줄 `cells == Some(88)`(22 × 4), 둘째 줄 `cells == Some(8)`(2 + 2 × 3).
  - `middle_run_without_insights` — 위 파일에서 run 3의 줄이 run 1 줄들 **앞**에 와도 일치(run 사이 순서를 보지 않는다), run 2의 id로 줄이 하나 있으면 `measured == 1.0`.
  - `row_moved_to_other_run` — run 1의 둘째 줄의 `run_id`를 run 3의 id로 → 불일치(`measured >= 22.0`).
  - `unknown_run_id_row` — `run_id`가 `zzz`인 줄 하나 더 → `measured == 1.0`, 그 덧말이 `어느 run의 id와도 같지 않은 run_id`이고 `zzz`를 담지 않는다. `keep_checks = true`의 그 `checks` 행 `row`도 같은 글자.
  - `run_id_case_differs_is_unknown` — run 1 줄의 `run_id`를 소문자로 → 그 줄은 남는 줄, run 1의 진단은 없는 줄.
  - `no_run_id_header` — 머리글에서 `run_id`를 뺌 → 모든 본문 줄이 남는 줄, 머리글 `run_id` 「없음」.
  - `run_ids_are_masked_in_dump` — `keep_checks = true` → 어떤 `checks`의 `row`·`got`·`want`에도 run id 글자가 없다.
  - `compare_missing_list` — run 2의 `insights`를 지움 → 첫 줄 불일치, `cells == Some(0)`, `note == Some("리포트에 진단 목록이 없음")`.
  - `compare_latency_value_differs` / `compare_latency_block_missing` / `compare_latency_unknown_run` → 둘째 줄 불일치(값 다름 `1.0`, 블록 없음 `8.0`, 모르는 run 줄 `1.0`).
  - `compare_latency_header_for_run_without_block` — run 2에서 `latency_basis`를 지우면 그 run의 기대 값은 `header`.
  - `bad_run_shape` — `reports` 둘에 `run_ids` 셋 → 한 줄 `비교 진단 CSV · run 구성이 맞지 않음`.
  - XLSX(`compare_compare_xlsx(&book, &reports, &ids, 0, false)`의 줄 가운데 `비교 XLSX(기준 run 1) · 진단 시트`): `compare_xlsx_all_match`(`cells == Some(88)`), `compare_xlsx_all_empty_has_no_line`(세 run 모두 `insights: []`), `compare_xlsx_sheet_missing`(`measured == 88.0`), `compare_xlsx_missing_list`(불일치 `cells == Some(0)`), `compare_xlsx_run_id_cell_is_text`(`run_id` 칸이 `XCell::Num`이면 불일치).

- [ ] **Step 2: 실패를 본다** — Run: `cargo nextest run -p handicap-verify --test exports_insights_test`.

- [ ] **Step 3: 구현한다.**

- [ ] **Step 4: 기존 테스트를 맞춘다** — `exports_compare_xlsx_test.rs::insights_presence_only`(`names`에만 `Insights`가 있고 시트 내용이 없는 책을 쓴다 — 이제 `진단 시트` 묶음이 그 책에서 기다린 칸을 모두 어긋난 칸으로 센다)는 이름·주석·단언을 지금 사실로 고친다(숫자만 맞추고 거짓 주석을 남기지 않는다). `xlsx_read_test.rs`의 `COMPARE_READ_SHEETS` 개수·상한 숫자(`cargo nextest run -p handicap-verify`로 찾는다 — 상한 숫자는 읽는 시트가 늘어 달라질 수 있다. 달라지면 새 숫자를 **계산해** 넣고 보고에 식을 적는다), `exports_compare_xlsx_test.rs`, `measurement_truth_test.rs::real_comparison_to_xlsx_matches_verify`는 지금 픽스처(`export_fixture` — `insights` 키가 없어 빈 목록)에 진단이 없어 이 task에서는 줄 목록이 바뀌지 않는다(Task 6이 진단을 넣으며 목록에 `비교 XLSX(기준 run N) · 진단 시트`를 더한다).

- [ ] **Step 5: 통과를 본다** — Task 2 Step 5와 같은 두 명령.

- [ ] **Step 6: 되돌려 확인** — run 나누기를 대소문자 무시로 바꾸면 `run_id_case_differs_is_unknown`이, 남는 줄 이름에 파일 글자를 넣으면 `unknown_run_id_row`가 실패하는지 보고 원복.

- [ ] **Step 7: 커밋** — 메시지 `feat(verify): 비교 진단 CSV와 비교 XLSX의 진단 시트를 맞댄다 (verify-insights)`.

### Task 4: 진단 CSV를 받아 줄로 잇기

**Files:**
- Modify: `crates/verify/src/exports.rs`(`ExportFile`·`export_items`), `crates/verify/src/exports_compare.rs`(`compare_export_items`), `crates/verify/src/driver.rs`
- Test: `crates/verify/tests/exports_test.rs`, `exports_compare_test.rs`, `driver_test.rs`, `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: `compare_insights_csv`, `compare_compare_insights_csv`.
- Produces:
  - `ExportFile`에 `pub insights_csv: Result<Vec<u8>, String>` 칸.
  - `export_items(files, frame, over60, keep_checks)`(시그니처 그대로): 파일마다 CSV 줄들 → **진단 CSV 줄들** → XLSX 줄들. 진단 CSV를 받지 못했거나 `parse_csv`가 실패하면 `unreadable_item("진단 CSV", f.basis, &reason)` 한 줄(사유 글은 CSV와 같은 `REASON_CSV_*`).
  - `compare_export_items(files, insights_csv: &Result<Vec<u8>, String>, reports, run_ids, case_id, keep_checks)` — 새 둘째 인자. 기준 run마다의 줄이 모두 끝난 뒤, 「기다린 갈래」 줄 **앞**에 비교 진단 CSV 줄들. 읽지 못하면 `비교 진단 CSV · 파일을 읽지 못함` 한 줄.
  - `driver.rs`: `execute`가 기준마다 `{base}/api/runs/{run_id}/report-insights.csv{query}`를 `get_bytes`로 받아 `ExportFile.insights_csv`에. 비교는 `Fetched`에 `insights_csv: Result<Vec<u8>, String>` 칸 — `{base}/api/scenarios/{scenario_id}/runs/compare-insights.csv?run_ids={all}&baseline={첫 run id}` **한 번**.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `exports_test.rs`: 도우미 `file(..)`과 `ExportFile` 리터럴 3곳에 `insights_csv`를 더한다. 새 테스트 `insights_lines_sit_between_csv_and_xlsx`(올바른 세 파일 → 줄 이름 순서가 CSV 줄들, `진단 CSV · 진단 줄`, `진단 CSV · 응답 시간 기준 줄`, XLSX 줄들), `insights_csv_unreadable`(`Err("HTTP 500".into())` → `진단 CSV · 파일을 읽지 못함`, `note == Some("HTTP 500")`; 깨진 UTF-8 → 같은 줄 이름, 사유는 CSV의 읽지 못함 글).
  - `exports_compare_test.rs`: 호출 4곳에 새 인자. 새 테스트 `compare_insights_lines_before_branch_item`(시험 id `cmp_change`의 올바른 파일들 → 마지막 줄이 `기다린 갈래`, 그 앞 두 줄이 `비교 진단 CSV · 진단 줄`·`비교 진단 CSV · 응답 시간 기준 줄`), `compare_insights_unreadable`.
  - `driver_test.rs`(spec R2): 가짜 컨트롤러 `cmp_stub`에 `compare-insights.csv` 길을 더하고(지금은 길이 없다), `compare_case_runs_each_run_and_fetches_per_base` 옆에 새 테스트 `compare_insights_csv_is_fetched_once`를 쓴다 — 그 주소의 요청이 **정확히 1번**이고 `run_ids`가 만든 run 전부(만든 순서), `baseline`이 `cmp_run_id(1)`이다. run 하나짜리 쪽(spec R1)은 `driver_test.rs`에 받기 테스트가 없다(`grep -n 'report.csv' crates/verify/tests/driver_test.rs`는 `get_bytes` 도우미의 주소 한 줄뿐이고, 가짜 컨트롤러는 run 하나의 `execute` 길을 끝까지 돌리지 않는다) — 새 가짜 컨트롤러를 만들지 않는다. R1은 아래 `short_suite_matches_truth`가 본다: 실제 컨트롤러에서 기준마다 `<머리말>진단 CSV · 진단 줄`이 목록에 있고 「일치」여야 하므로, 받기가 틀리면 그 줄이 「파일을 읽지 못함」이 된다. **기준 질의 글의 잘못은 이 테스트로 드러나지 않을 수 있다**(두 기준의 진단이 같으면 — 대개 그렇다 — 다른 기준의 파일도 일치한다). 그래서 구현은 `report-insights.csv` 주소를 `report.csv`·`report.xlsx`와 **같은 `fetch.query`**로 만들고(같은 고리 안, 같은 변수), 이 task의 리뷰어는 그 한 줄을 눈으로 확인한다(brief에 적는다).
  - `measurement_truth_test.rs::short_suite_matches_truth`(spec R18): run 하나짜리 목록에 기준마다 CSV 줄들 뒤·XLSX 줄들 앞에 `<머리말>진단 CSV · 진단 줄`·`<머리말>진단 CSV · 응답 시간 기준 줄`을, `cmp_change` 목록에 `기다린 갈래` 앞 `비교 진단 CSV · 진단 줄`·`비교 진단 CSV · 응답 시간 기준 줄`을 더한다.

- [ ] **Step 2: 실패를 본다** — Run: `cargo nextest run -p handicap-verify` → 컴파일 실패(칸·인자 없음).

- [ ] **Step 3: 구현한다.**

- [ ] **Step 4: 통과를 본다**

  Run: `cargo nextest run -p handicap-verify`, `cargo build -p handicap-worker`, `cargo nextest run -p handicap-controller --test measurement_truth_test`
  Expected: PASS(`short_suite_matches_truth` 포함 — 실제 컨트롤러가 낸 진단 CSV가 일치).

- [ ] **Step 5: 커밋** — 메시지 `feat(verify): 진단 CSV 둘을 받아 보고서 줄로 잇는다 (verify-insights)`.

### Task 5: 보고서 글 (spec R13·R14)

**Files:**
- Modify: `crates/verify/src/report.rs`
- Test: `crates/verify/tests/report_test.rs`

- [ ] **Step 1: 테스트를 먼저 고친다** — `report_test.rs`에서 진단을 말하는 단언은 네 줄이다(P7): 「판단할 수 없는 것」 세 곳(`grep -n '진단 내보내기' crates/verify/tests/report_test.rs`)과 「내보낸 파일」 풀이 전체를 단언하는 한 줄(`진단·계단 시트는 있고 없음만 본다`가 든 줄). 여기에 「비교 내보내기」 풀이 전체를 담은 상수 `COMPARE_DEF`(`grep -n 'COMPARE_DEF' crates/verify/tests/report_test.rs`)도 R14의 문장이 붙으면 깨진다. 이 다섯 자리를 spec R13·R14의 새 글자로 바꾸고, 더한다:
  - (참, 거짓) 갈래: `비교 내보내기·계단 내보내기·XLSX의 계단 시트·인쇄 숫자와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 통과한 요청 기준이 아닌 표본의 내보내기`가 들어 있다.
  - (참, 참) 갈래: `계단 내보내기·XLSX의 계단 시트·인쇄 숫자와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 비교 XLSX 변화 칸의 색`이 들어 있다.
  - (거짓, 참) 갈래: `run 하나의 CSV·XLSX·인쇄 숫자와 리포트 API의 일치, 비교 XLSX 변화 칸의 색, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지`가 들어 있다.
  - 어느 갈래에도 `진단 내보내기`·`XLSX의 진단`이 없다.
  - 「내보낸 파일」 풀이에 `계단 시트는 있고 없음만 본다. 진단 CSV와 XLSX의 진단 시트는 리포트의 진단 목록과 순서대로 줄마다 맞대며, 진단이 없는 run은 진단 CSV에 머리글만 있는지를 본다.`가 있고 `진단·계단 시트는 있고 없음만 본다`가 없다.
  - 「비교 내보내기」 풀이가 `비교 진단 CSV는 기준 run과 무관한 파일이라 한 번만 내려받고, 비교 XLSX의 진단 시트와 함께 run마다의 리포트 진단 목록과 순서대로 맞댄다.`로 끝난다.

  (참, 참) 갈래의 글 순서: spec R13은 「…인쇄 숫자와 리포트의 일치」를 바꾼 글 뒤에 지금의 「, 비교 XLSX 변화 칸의 색, …」이 이어진다고 적었다 — 진단 두 구절은 「인쇄 숫자와 리포트의 일치」 바로 뒤, 「비교 XLSX 변화 칸의 색」 앞이다.

- [ ] **Step 2: 실패를 본다** — Run: `cargo nextest run -p handicap-verify --test report_test`.
- [ ] **Step 3: `report.rs`의 글자를 고친다**(네 갈래 `export_phrase`, 풀이 둘).
- [ ] **Step 4: 통과를 본다** — 같은 명령 PASS.
- [ ] **Step 5: 커밋** — 메시지 `feat(verify): 보고서 글에서 진단 내보내기를 「맞댄 것」으로 옮긴다 (verify-insights)`.

### Task 6: 실제 컨트롤러가 낸 파일로 확인 (spec R16·R17)

**Files:**
- Modify: `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: `handicap_controller::export::{report_to_insights_csv, comparison_to_insights_csv, report_to_xlsx, comparison_to_xlsx}`, `handicap_verify::exports_insights::{compare_insights_csv, compare_compare_insights_csv, INSIGHT_COLUMNS}`, `handicap_verify::exports::parse_csv`, 지금 있는 `compare_xlsx`·`compare_compare_xlsx`.

- [ ] **Step 1: 테스트를 쓴다.** 진단 픽스처 `fn insight_fixture() -> Vec<serde_json::Value>`(셋):
  1. 21칸 모두: `{"kind":"load_gen_saturated","severity":"critical","step_id":"=a,\"b\"\nc","metric":"p95_ms","value":972.0979928970337,"pct":0.25,"count":7,"status_class":"5xx","window_seconds":10,"recommended":3.0,"cause":"stall","recommended_workers":2.5,"onset_second":-4,"achieved_per_sec":12.5,"target_per_sec":100.0,"runner_up_ms":0.1,"error_kind":"-reset","typical_in_flight":3,"max_in_flight":50,"drop_seconds":2,"measured_seconds":16}`
  2. `{"kind":"slo_pass","severity":"info"}`
  3. `{"kind":"slowest_step","severity":"info","metric":""}`

  검증 도구에 넘기는 리포트는 늘 `serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap()`.
  - `real_report_to_insights_csv_matches_verify`: `export_fixture()`의 `insights`를 위 셋으로 바꾼 리포트 → `report_to_insights_csv` 바이트 → `parse_csv` → `compare_insights_csv(.., "", None, false)`. 줄 이름 `["진단 CSV · 진단 줄", "진단 CSV · 응답 시간 기준 줄"]`, 둘 다 일치, 첫 줄 `cells == Some(84)`(21 × 4). 머리글 줄이 `INSIGHT_COLUMNS.join(",")`와 같다. 되돌려 확인: 리포트의 `insights[0].value`를 `972.0979928970338`로 바꾸면 첫 줄 `measured == 1.0`; `insights[1]`과 `[2]`를 바꾸면 불일치; `latency_basis`를 지운 리포트로 만든 파일은 줄이 `진단 줄` 하나뿐이고 일치.
  - `real_report_to_xlsx_matches_verify`: `xlsx_fixtures()`의 두 리포트 `insights`를 위 셋으로 바꾼다 → `… XLSX · 진단 시트`가 일치이고 `cells == Some(84)`. 되돌려 확인: 리포트의 `insights[0].count`를 8로 → 그 줄 `measured == 1.0`. **빈 글자 칸(셋째 진단의 `metric: ""`)이 일치라는 것이 spec R10의 「빈 글자는 빈 칸」을 확인한다 — 여기서 불일치가 나면 멈추고 보고한다(spec을 실측대로 고친다).**
  - `real_comparison_to_insights_csv_matches_verify`: 리포트 셋(run 1 = 위 셋, run 2 = 진단 없음, run 3 = 첫째 진단만; run 2는 `latency_basis` 없음) → `comparison_to_insights_csv` → `compare_compare_insights_csv`. 두 줄 일치, 첫 줄 `cells == Some(110)`(22 × 5), 둘째 줄 `cells == Some(8)`. 되돌려 확인: run 3 리포트의 `insights[0].pct`를 바꾸면 첫 줄 `measured == 1.0`; run 2의 `latency_basis`를 `{"selected":"body"}`로 바꾼 리포트로 맞대면 둘째 줄 `measured == 1.0`.
  - `real_comparison_to_xlsx_matches_verify`: 같은 리포트 셋으로 기준 run마다 → `비교 XLSX(기준 run N) · 진단 시트` 일치, `cells == Some(110)`. 이 테스트의 줄 이름 목록에 기준마다 그 줄을 `run 목록 시트` 뒤에 더한다(이 task에서 처음 생긴다). 되돌려 확인: 리포트 쪽 값 하나.

- [ ] **Step 2: 통과를 본다**

  Run: `cargo nextest run -p handicap-controller --test measurement_truth_test`
  Expected: PASS. 어느 하나가 「불일치」면 **맞대기 규칙을 느슨하게 하지 말고** 그 칸(덧말)을 보고에 적고 멈춘다.

- [ ] **Step 3: 커밋** — 메시지 `test(verify): 실제 진단 CSV·진단 시트로 맞대기를 확인한다 (verify-insights)`.

### Task 7: 라이브 실측과 문서 (spec R21·R22) — orchestrator가 직접 한다

- [ ] **Step 1** — `just verify-measurement --dump-exports --out <스크래치>/run1`을 두 번(둘째는 `run2`). 줄 수·걸린 시간·불일치 수를 적는다(앞 값 1132줄 · 620초).
- [ ] **Step 2** — 늘어난 **줄**(묶음) 수를 식과 맞댄다(spec §8). 덤프는 맞댄 칸마다 한 줄이므로 (덤프 파일, `file`, `basis`, `bundle`)의 서로 다른 조합을 센다:
  `LC_ALL=C awk -F, '$1=="insights-csv" || $1=="비교 진단 CSV" || $3=="진단 시트" {print FILENAME "," $1 "," $2 "," $3}' <스크래치>/run1/exports-*.csv | LC_ALL=C sort -u | wc -l` — 덤프의 칸 순서(`file,basis,bundle,…`)는 `exports_csv`의 머리글 줄로 먼저 확인하고 다르면 명령을 고친다. 이 수가 「앞 값 1132에서 늘어난 줄 수」와 같고 식(시험·기준마다의 줄)과 같은지 본다. 수가 모자라면 먼저 덤프의 `보이지 않은 나머지` 행을 본다 — 덤프는 시험 하나에 맞댄 칸 `MAX_CASE_CHECKS`(50,000)개까지만 남겨, 칸이 많은 시험에서는 뒤 묶음의 칸이 덤프에 없을 수 있다(그때는 보고서의 줄 이름으로 센다).
- [ ] **Step 3** — 붙기 방식 한 번: 릴리즈 컨트롤러를 빈 DB·`127.0.0.1:8099`/`8098`(먼저 `lsof -nP -iTCP:8099 -iTCP:8098 -sTCP:LISTEN`이 빈 것을 읽고)로 띄우고 `handicap-verify --controller http://127.0.0.1:8099`. 새 줄이 같은 꼴로 나오는지, 보고서 HTML의 「판단할 수 없는 것」·풀이 글을 눈으로 본다(US4). 인쇄 폭(718px)에서 새 줄 이름이 넘치지 않는지 잰다(`crates/verify/CLAUDE.md` 끝에서 둘째 줄의 방법).
- [ ] **Step 4** — 불일치가 나오면 덮지 않고 `--dump-exports`의 그 칸과 함께 사용자에게 보고한다.
- [ ] **Step 5** — 문서: `docs/dev/measurement-verification.md` 7절에 「진단 내보내기」 소절(묶음 표·순서 짝짓기·맞댄 칸 수의 식·Step 1–3의 실측·보지 않는 것), `grep -n '진단\|Insights' docs/dev/measurement-verification.md`로 찾은 줄을 지금 사실로 고친다. `crates/verify/CLAUDE.md`에 한 줄(순서로 짝짓는다 · `insights`가 없으면 불일치 · 비교 진단 CSV는 한 번 · 칸 이름 목록은 검증 도구가 따로 가진다). spec 「상태」 줄을 「완료」로.
- [ ] **Step 6** — 커밋(문서만).

## Self-Review 기록

- **spec 덮임**: R1·R2 → Task 4 · R3 → Task 2·3 · R4 → 글자 표 + Task 1–4 · R5 → Task 4(`insights_lines_sit_between_csv_and_xlsx`·`compare_insights_lines_before_branch_item`) · R6 → Task 2·3(`xlsx_sheet_missing`·`xlsx_empty_list_has_no_line`) · R7–R12 → 「맞대는 약속」 + Task 1–3 · R13·R14 → Task 5 · R15 → Task 1–3 · R16·R17 → Task 6 + 각 task의 되돌려 확인 · R18 → Task 2 Step 4·Task 4 Step 1 · R19 → Task 1(`guard_ranges`)·Task 3(`run_ids_are_masked_in_dump`) · R20 → `dump_file_tag`·Task 7 Step 2 · R21 → Task 7 · R22 → Task 7 Step 5.
- **US**: US1 → Task 1·2·4·6 · US2 → Task 3·4·6 · US3 → Task 1–3의 불일치 테스트·Task 4의 읽지 못함·Task 7 덤프 · US4 → Task 5·Task 7 Step 3.
- **tdd-guard 순서**: 모든 task의 Step 1이 테스트다. Task 1은 새 모듈이라 테스트가 컴파일 실패로 RED.
- **독립 green**: Task 2가 run에 진단이 있을 때 새 줄을 만들므로 짧은 판 테스트의 거르기를 **같은 task**에 넣었다(Task 2 Step 4). Task 4가 늘 있는 줄을 만들므로 목록 갱신을 같은 task에 넣었다.
- **실측 확정 표지**: Task 3 Step 4의 `xlsx_read_test.rs` 상한 숫자는 읽는 시트가 늘어 달라질 수 있다 — 구현 중 실측해 계산식과 함께 확정한다. Task 6의 `cells` 값(84·110·8)은 「맞대는 약속」의 식에서 계산한 값이다(21 × 4 = 84, 22 × 5 = 110, 2 + 2 × 3 = 8).
