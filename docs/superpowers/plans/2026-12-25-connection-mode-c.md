# 연결 방식 — 조각 C(리포트·비교·인쇄·내보내기) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 리포트·비교·인쇄·내보낸 파일에서 그 run의 연결 방식과 새로 맺은 연결 수를 보고, 방식이 다른 run을 비교할 때는 안내를 본다.

**Architecture:** 리포트 JSON의 `connections`·`StairStep.connections_opened`는 A2에서 이미 나온다. 이 조각은 그 값을 보이기만 한다: 컨트롤러의 `export.rs`가 파일에 적고, UI는 한 파일(`api/connectionMode.ts`)에서 이름·수 글·비교 규칙을 정해 화면과 인쇄가 함께 쓴다. 측정 검증 도구(`crates/verify`)는 모르는 줄을 불일치로 세므로 내보내기 task마다 함께 고친다.

**Tech Stack:** Rust(csv, rust_xlsxwriter, calamine), TypeScript, React, Tailwind, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-24-connection-mode-design.md` — 이 plan은 R20–R22, R25, D7과 §5의 C 행을 만든다.

**목업(시각 기준):** `docs/superpowers/mockups/2026-12-25-connection-mode-c.html`(1-나는 고르지 않은 안). 색·굵기·간격·자리를 그대로 따른다. 목업의 숫자는 예다.

REVIEW-GATE: APPROVED

## Global Constraints

- 화면·인쇄의 글은 아래 「카피 표」가 정본이다. 모두 `ui/src/i18n/ko.ts`에 두고 컴포넌트에 한글을 적지 않는다(ADR-0035). 방식 줄의 설명은 「반복마다 새 연결」이면 실행 창의 `ko.connectionMode.perIteration.desc`를 그대로 쓰고, 「연결 이어 쓰기」이면 새 키 `reportReuseDesc`다. 실행 창의 `reuse.desc`는 바꾸지 않고 리포트에서 쓰지 않는다.
- 옛 run만 든 내보내기 파일은 그대로다(CSV는 바이트, XLSX는 시트·칸 값). `crates/controller/tests/old_run_bytes_test.rs`가 `UPDATE_OLD_RUN_FIXTURES` 없이 통과해야 한다.
- 내보내기는 저장된 값(`report.connections`)만 적는다. 없는 run을 「이어 쓰기」로 채우지 않는다. 화면의 비교 안내만 실효 방식을 쓴다.
- `connections`가 있고 `latency_basis`가 없는 run이 있다. 두 블록·줄·칸은 서로 기대지 않는다.
- `connections.opened`의 `null`(모름)과 `0`은 다르다. `null` = 「—」 또는 빈칸, `0` = 「0」.
- Zod는 그대로 둔다(`connections`·`connection_mode`는 `.optional()`, `.default()` 금지). 렌더 중에 프로필을 `parse`하지 않는다(`safeParse`만).
- `ui/src/**` 편집은 테스트 파일을 먼저 고친다(`tdd-guard`). 결함을 변호하는 주석을 달지 않는다(working-rules §7).
- 화면 단언은 카피 표의 글자를 리터럴로 적는다(`ko.*(n)`을 기대값으로 쓰지 않는다).
- 「되돌려 확인」이라고 적힌 테스트는 고의로 되돌려 RED → 원복 GREEN을 하고 보고에 출력을 적는다.
- 줄번호는 `6d54ba6f`의 값이다. 각 task가 `grep -n`으로 다시 확정한다.
- task마다 커밋 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. UI task는 커밋 전에 `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build`. Rust task는 `cargo build -p handicap-worker`를 먼저 끝내고 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run -p handicap-controller -p handicap-verify`. 커밋 뒤 `git log -1 --oneline`.

## 카피 표 (정본)

N은 수 자리이고 쉼표를 넣는다. 화면의 방식 줄·카드는 `toLocaleString("ko-KR")`, 계단 표는 그 표의 다른 건수처럼 `toLocaleString("en-US")`.

| 자리 | 글 |
|---|---|
| 방식 이름 | 연결 이어 쓰기 / 반복마다 새 연결 / 기록 없음 |
| 방식 줄 제목(화면·인쇄·대조 행) | 연결 방식 |
| 새 연결 수 | 새 연결 N개 · 모르면 「새 연결 —」 |
| 실패·중단된 run의 수 뒤(화면) | (받은 보고까지) — 「전체 구간」 표지보다 앞 |
| 인쇄의 수 뒤 | 실패·중단: 「 (받은 보고까지)」 · 유지 구간 기준: 「 (전체 구간)」 · 둘 다: 「 (받은 보고까지, 전체 구간)」 |
| 「연결 이어 쓰기」 설명(리포트) | 연결을 다시 쓰도록 실행했습니다. 서버가 연결을 끊으면 새로 맺고, 그 시간은 응답 시간에 들어갑니다. |
| 옛 run 설명 | 연결 방식을 기록하기 전 버전에서 돌린 run입니다. |
| 계단 표 머리글 | 새 연결 |
| 카드 머리글, 새 연결 run | run 동안 연결 N개를 새로 맺었습니다. 반복마다 새로 연결하도록 고른 run이라 재사용률은 낮게 나오는 것이 정상입니다. |
| 위에서 실패·중단된 run | 받은 보고까지 연결 N개를 새로 맺었습니다. 반복마다 새로 연결하도록 고른 run이라 재사용률은 낮게 나오는 것이 정상입니다. |
| 위에서 수를 모를 때 | 반복마다 새로 연결하도록 고른 run이라 재사용률은 낮게 나오는 것이 정상입니다. |
| 재사용률 도움말, 새 연결 run | 한 반복 안의 요청끼리만 연결을 다시 씁니다. 반복이 바뀌면 새로 맺으므로, 스텝이 하나면 0%에 가깝습니다. |
| 비교 안내, run 2개 | **두 run의 연결 방식이 다릅니다** (기준 run: 이름, 비교 run: 이름). 꼬리 |
| 비교 안내, run 3개 이상 | **run마다 연결 방식이 다릅니다.** 꼬리 |
| 꼬리 | 응답 시간 차이에 연결을 맺는 시간이 섞여 있을 수 있어, 서버가 빨라지거나 느려졌다고 보기 어렵습니다. |
| 목록 단추 | run별 연결 방식 — 연결 이어 쓰기 N개 · 반복마다 새 연결 N개 · 기록 없음 N개 (0개인 이름은 뺀다) |
| 목록 줄 | **기준 run** 이름표 — 방식 이름 / 비교 run 이름표 — 방식 이름 |
| 비교 인쇄 안내 | 연결 방식이 다릅니다(이전: 이름, 이후: 이름). 꼬리 |

## 내보내기 표 (정본)

`connections`가 있는 run이 하나라도 있을 때만 생긴다. 값: `connection_mode` = `connections.mode` 그대로, `connections_opened_whole_run` = `connections.opened`(모르면 빈칸).

| 파일 | 자리 | 모양 |
|---|---|---|
| 리포트 CSV · 진단 CSV · 계단 CSV · 요청별 목표 CSV | 맨 끝(`latency_basis` 블록 뒤) | 빈 줄, `connection_mode,<값>`, `connections_opened_whole_run,<값>` |
| 계단 CSV의 표 | `reasons` 뒤 | 칸 `connections_opened` |
| XLSX `Summary` | `latency_basis` 행 뒤(없으면 `latency_sample` 행 뒤) | 이름·값 두 행. 모르면 값 칸을 쓰지 않는다. 수는 숫자 칸 |
| XLSX `Stairs` | `reasons` 뒤(칸 번호 15) | 칸 `connections_opened`, 숫자 칸 |
| 비교 CSV | `latency_basis` 줄 뒤 | 두 줄, run마다 값, Δ 칸은 빈칸 |
| 비교 진단 CSV | 맨 끝 | 빈 줄, `run_id,connection_mode,connections_opened_whole_run`, run마다 한 줄 |
| 비교 XLSX `Runs` | `latency_basis` 칸 뒤(없으면 `latency_sample` 칸 뒤) | 두 칸. `connections`가 없는 run은 두 칸 모두 쓰지 않는다 |

계단의 `connections_opened`는 숫자를 보이는 계단(`state.shows_numbers()`)이고 값이 있을 때만 적는다.

## Review Focus

1. 옛 run만 든 파일(단일·계단·비교)과 옛 run끼리의 비교 화면: 새 줄·칸·안내가 하나도 없다 → Task 1·2·3·5·7.
2. `opened`가 `null`·`0`·1,234,567인 run: 「—」·「0개」·「1,234,567개」로 갈린다 → Task 1·4·6.
3. 유지 구간 기준으로 보거나 내보내는 run: 수가 run 전체임을 표지·글·이름이 알린다 → Task 1·4·6.
4. 옛 도착률 run과 새 VU run, 3개 이상을 섞은 비교, 프로필을 읽을 수 없는 run: 화면이 깨지지 않고 방식 이름이 맞다 → Task 5·7.
5. Windows 글꼴 폭의 인쇄 계단 표(60,000ms·1,234,567개·100.0%): 숫자가 끊기지 않고 요약본은 1쪽이다 → Task 6과 「라이브 검증」.

## 파일 구조

| 파일 | 일 |
|---|---|
| `crates/controller/src/export.rs` | 위 표의 줄·칸 |
| `crates/verify/src/exports.rs`, `exports_insights.rs`, `exports_xlsx.rs`, `exports_compare.rs`, `exports_compare_xlsx.rs` | 새 줄·칸을 리포트와 맞댐 |
| `ui/src/api/connectionMode.ts` | 비교용 실효 방식, 견줄지의 규칙 |
| `ui/src/components/report/ConnectionModeBar.tsx` (새) | 리포트 방식 줄, 방식 배지 |
| `ui/src/components/report/ConnectionCostCard.tsx`, `stair/StairTable.tsx`, `ReportView.tsx` | 카드 글, 계단 칸, 배선 |
| `ui/src/compare/connectionModeNotice.ts` (새), `ui/src/components/compare/ConnectionModeNote.tsx` (새), `ui/src/pages/ScenarioComparePage.tsx` | 비교 화면 안내 |
| `ui/src/print/buildPrintDoc.ts`, `components/ReportHeader.tsx`, `stairTable.ts`, `components/StairPrintTable.tsx`, `print.css` | 단독 인쇄 |
| `ui/src/print/compare/fairness.ts`, `components/FairCards.tsx` | 비교 인쇄 |
| `ui/src/i18n/ko.ts` | 카피 표 |
| `docs/dev/measurement-verification.md` | 묶음 표 |

---

### Task 1: run 하나의 CSV 넷

**Files:**
- Modify: `crates/controller/src/export.rs`(`append_latency_basis_block` :472와 그 호출 다섯 곳, `report_to_stairs_csv` :1937), `crates/verify/src/exports.rs`(`compare_csv` :972), `crates/verify/src/exports_insights.rs`(`compare_insights_csv`), `docs/dev/measurement-verification.md`
- Test: `export.rs` 안 테스트(`with_basis` :6523 옆), `crates/verify/tests/exports_test.rs`·`exports_insights_test.rs`(두 src 파일에는 테스트 모듈이 없다), `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: `ReportJson.connections: Option<ConnectionsReport { mode: String, opened: Option<u64> }>`, `StairStep.connections_opened: Option<u64>`
- Produces:

```rust
// export.rs
/// 단일 run CSV 끝의 블록들: 응답 시간 기준, 그다음 연결 방식.
fn append_tail_blocks(out: Vec<u8>, r: &ReportJson) -> Vec<u8>;
/// `connections_opened_whole_run`의 글자. 모르면 빈 글자.
fn opened_text(c: &ConnectionsReport) -> String;

// verify exports.rs
pub const BUNDLE_CONNECTION: &str = "연결 방식 줄";
/// 리포트가 기다리는 (방식, 수) 글자. `connections`가 없거나 null이면 None. 안쪽 None = 리포트에서 읽지 못함.
pub(crate) fn connection_want(report: &Value) -> Option<[Option<String>; 2]>;
pub(crate) fn is_connection_block(blk: &[Vec<String>]) -> bool; // 첫 줄의 첫 칸이 connection_mode
pub(crate) fn compare_connection(b: &mut Bundle<'_>, blk: Option<&[Vec<String>]>, want: &[Option<String>; 2]);
```

`append_latency_basis_block`을 부르던 다섯 곳(단일 진단 CSV, `report_to_csv`의 두 반환 경로, 계단 CSV, 요청별 목표 CSV)을 모두 `append_tail_blocks`로 바꾼다. 검증: `grep -n "append_latency_basis_block" crates/controller/src/export.rs`가 정의 하나와 `append_tail_blocks` 안의 호출 하나만 낸다.

- [ ] **Step 1: 컨트롤러의 실패하는 테스트**

`fn with_connections(mut r: ReportJson, mode: &str, opened: Option<u64>) -> ReportJson` 도우미를 더하고:

```rust
#[test]
fn connection_csv_block_is_last() {
    // base = report_with_steps(vec![])의 CSV
    // with_connections(plain, "reuse", Some(312))
    assert_eq!(got, format!("{base}\nconnection_mode,reuse\nconnections_opened_whole_run,312\n"));
    // with_connections(with_basis(plain, Body), "per_iteration", None)
    assert_eq!(got, format!("{base}\nlatency_basis,body\n\nconnection_mode,per_iteration\nconnections_opened_whole_run,\n"));
    // opened Some(0) → "connections_opened_whole_run,0\n"
    // 첫 경우는 latency_basis가 없는 run이다
}
#[test]
fn connection_csv_block_in_setup_insights_stairs_and_request_mix() {
    // report_with_setup()의 CSV, report_to_insights_csv, report_to_stairs_csv, 요청별 목표 CSV:
    // 넷 다 ends_with("\n\nconnection_mode,reuse\nconnections_opened_whole_run,312\n")
}
#[test]
fn stairs_csv_connections_column() {
    // saturated_sample()의 계단 0 = Some(42), 1 = None, 2(NotMeasured) = Some(9)
    // connections 있음: 머리글이 ",state,reasons,connections_opened"로 끝나고
    // 0행은 ",ok,,42"로, 1행은 "p99 3.4×,"로, 2행은 "2,300,,,,,,,,,,not_measured,,"와 같다.
    // connections 없음: 지금의 stairs_csv_header_and_rows 기대 글자 그대로.
}
```

- [ ] **Step 2:** `cargo nextest run -p handicap-controller connection_csv stairs_csv` → 새 테스트 셋 FAIL.
- [ ] **Step 3: 컨트롤러 구현** — 위 서명대로. `STAIR_CSV_COLUMNS` 상수는 13칸 그대로 두고 `connections`가 있을 때만 칸을 덧붙인다.
- [ ] **Step 4:** 같은 명령 → PASS. `cargo nextest run -p handicap-controller --test old_run_bytes_test` → PASS.
- [ ] **Step 5: 검증 도구의 실패하는 테스트** — `measurement_truth_test.rs`의 `real_report_to_csv_matches_verify`와 `real_report_to_insights_csv_matches_verify`에 경우를 더한다: `export_fixture()`에 `connections = { mode: "per_iteration", opened: Some(48120) }`를 넣은 파일은 라벨 목록에서 「CSV · 응답 시간 기준 줄」·「진단 CSV · 응답 시간 기준 줄」 바로 뒤에 「CSV · 연결 방식 줄」·「진단 CSV · 연결 방식 줄」이 있고 모두 `Verdict::Match`, 그 줄의 `cells`는 `Some(2)`다. `opened: None`도 모두 일치다. 리포트 쪽 `opened`를 48121로 바꾸면 그 줄만 불일치다. 리포트에서 `connections`를 빼면(파일에는 있음) 스텝 표·진단 줄 묶음이 불일치다. 파일에 블록이 없고 리포트에 있으면 연결 방식 줄이 어긋난 칸 2로 불일치다. `export_fixture()`에서 `latency_basis`를 빼고 `connections`만 넣은 파일도 모두 일치하고 「연결 방식 줄」이 있다(두 블록이 서로 기대지 않음). `exports_test.rs`·`exports_insights_test.rs`에서는 파일 글자를 손으로 만들어, 블록에 셋째 줄이 있거나 한 줄에 셋째 칸이 있으면 연결 방식 줄이 불일치임을 본다.
  같은 파일의 `short_suite_matches_truth`는 줄 이름 목록을 정확히 단언하고 그 run들은 모두 `connections`가 있다. `steady` 목록(:231·:233·:243·:245)과 나머지 시험 목록(:258·:260)의 「… CSV · 응답 시간 기준 줄」·「… 진단 CSV · 응답 시간 기준 줄」 바로 뒤에 같은 앞글의 「연결 방식 줄」을 넣는다(모두 여섯 줄).
- [ ] **Step 6:** `cargo nextest run -p handicap-controller --test measurement_truth_test real_report_to` → FAIL(모르는 줄).
- [ ] **Step 7: 검증 도구 구현** — `compare_csv`의 블록 고르기에 갈래 하나, `compare_insights_csv`는 `split_tail`이 남긴 줄이 아니라 블록 단위로 두 번 고르게 한다(`split_tail`이 남은 블록을 돌려주게 바꾸고 줄로 펴는 일은 마지막에). 줄 수가 2보다 많거나 칸이 2보다 많으면 `b.extra`. 파일의 글자는 `Bundle`을 거쳐서만 싣는다.
- [ ] **Step 8:** 같은 명령, `cargo nextest run -p handicap-verify`, `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth` → PASS. 마지막 것이 시간 값에서만 어긋나면 그대로 보고하고 다시 돌린다(허용 폭을 바꾸지 않는다). 「연결 방식 줄」이 어긋나면 결함이다.
- [ ] **Step 9: 문서** — `docs/dev/measurement-verification.md`의 CSV 묶음 표(:1161), 약속 표(:1216), 진단 표(:1417), 「끝 블록」 문단(:1435)에 연결 방식 줄을 더한다. 지난 실측의 줄 수는 고치지 않는다.
- [ ] **Step 10: 커밋** `feat(controller): CSV에 연결 방식과 새 연결 수를 적음 (connection-mode C)`

---

### Task 2: run 하나의 XLSX

**Files:**
- Modify: `crates/controller/src/export.rs`(`report_to_xlsx` Summary :1412–1421, `write_stairs_sheet` :1977과 그 호출), `crates/verify/src/exports_xlsx.rs`(`summary_lines` :646), `docs/dev/measurement-verification.md`(:1163)
- Test: `export.rs` 안(`latency_basis_xlsx_summary_row_follows_latency_sample` :6582 옆, `xlsx_has_stairs_sheet_only_for_stair_run` :4468 옆), `measurement_truth_test.rs` `real_report_to_xlsx_matches_verify`

**Interfaces:**
- Consumes: Task 1의 `with_connections`(테스트), `connection_want`는 CSV 글자용이라 쓰지 않는다(XLSX는 `nv`·`str_text`·`int_text`·`BLANK`).
- Produces: `fn write_stairs_sheet(wb: &mut Workbook, st: &StairReport, connections: bool)`

- [ ] **Step 1: 실패하는 테스트** — 파일을 `read_xlsx`로 다시 읽는다.
  - `connection_xlsx_summary_rows`: `latency_basis`가 있을 때 그 다음 두 행이 `connection_mode`=`String("reuse")`, `connections_opened_whole_run`=`Float(312.0)`이고 그 다음 행은 빈 칸. `latency_basis`가 없으면 `latency_sample` 바로 다음. `opened: None`이면 이름은 있고 값 칸은 `is_blank`. `Some(0)`은 `Float(0.0)`. `connections` 없음 → `connection_mode`가 어느 행에도 없다.
  - `connection_xlsx_stairs_column`: 머리글 행의 칸 15가 `connections_opened`, 계단 값 `Some(42)` → `Float(42.0)`, `None`·숫자를 보이지 않는 계단 → `is_blank`. `connections` 없음 → 칸 15가 머리글부터 `is_blank`. 칸 14는 두 경우 모두 `reasons`.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller connection_xlsx` → FAIL.
- [ ] **Step 3:** 구현. 글자는 `put_text`로만 쓴다.
- [ ] **Step 4:** 같은 명령 → PASS.
- [ ] **Step 5:** `real_report_to_xlsx_matches_verify`에 `connections` 있는 경우(`Some(48120)`, `None`)를 더한다: 「XLSX · 요약 시트」가 일치, 리포트의 `mode`를 바꾸면 그 줄만 불일치. `latency_basis`를 빼고 `connections`만 있는 경우도 모두 일치. 실행 → FAIL → `summary_lines`에 `latency_basis` 뒤 두 줄 → PASS.
- [ ] **Step 6:** 문서 :1163 줄에 두 이름을 더하고, `Stairs`는 있음만 본다는 지금 글을 그대로 둔다. `cargo nextest run -p handicap-controller --test old_run_bytes_test` → PASS.
- [ ] **Step 7: 커밋** `feat(controller): XLSX에 연결 방식과 새 연결 수를 적음 (connection-mode C)`

---

### Task 3: 비교 내보내기

**Files:**
- Modify: `crates/controller/src/export.rs`(`comparison_to_insights_csv` 끝 :441, `comparison_to_csv` :702, `comparison_to_xlsx` `Runs` :1296–1340), `crates/verify/src/exports_compare.rs`(`latency_text` :497, `latency_any` :947, `bs` 슬롯), `exports_compare_xlsx.rs`(`runs_columns` :303, `run_want` :331), `exports_insights.rs`(`compare_compare_insights_csv`), `docs/dev/measurement-verification.md`(:1337, :1379, :1420, :1435)
- Test: `export.rs`(`lb_trio` :6606 옆), `measurement_truth_test.rs`의 `real_comparison_to_*` 셋, `crates/controller/tests/latency_basis_report_test.rs`의 짝으로 새 `crates/controller/tests/connection_mode_export_test.rs`

**Interfaces:**
- Consumes: Task 1의 `opened_text`, `BUNDLE_CONNECTION`, `connection_want`
- Produces: 없음

- [ ] **Step 1: 실패하는 테스트** — run 셋: A = `connections` 없음, B = `("reuse", Some(312))`, C = `("per_iteration", None)`. 셋 다 `latency_basis` 있음.
  - 비교 CSV의 마지막 두 줄 = `connection_mode,,reuse,per_iteration,,`와 `connections_opened_whole_run,,312,,,`.
  - 비교 진단 CSV `ends_with("\n\nrun_id,connection_mode,connections_opened_whole_run\nA,,\nB,reuse,312\nC,per_iteration,\n")`.
  - `Runs` 시트: `latency_basis` 다음 두 칸의 머리글과 값. A의 두 칸·C의 수 칸은 `is_blank`, B의 수는 `Float(312.0)`. `basis`(유지 구간) 칸이 있을 때도 자리가 밀려 맞다.
  - 셋 모두 `latency_basis`를 빼도 세 파일의 새 줄·블록·칸이 있다(`Runs`에서는 `latency_sample` 바로 다음 두 칸).
  - 셋 모두 `connections`를 빼면 세 파일 어디에도 `connection_mode`가 없다.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller connection_comparison` → FAIL. (테스트 이름은 `connection_comparison_*`)
- [ ] **Step 3:** 구현 → PASS.
- [ ] **Step 4: 검증 도구** — `real_comparison_to_csv_matches_verify`·`real_comparison_to_insights_csv_matches_verify`·`real_comparison_to_xlsx_matches_verify`에 위 A·B·C 꼴의 `connections`를 넣은 경우를 더한다. 비교 CSV는 「기준 줄」 묶음, 비교 진단은 「응답 시간 기준 줄」 뒤의 「비교 진단 CSV · 연결 방식 줄」(`cells` = 3 + 3 × run 수), XLSX는 run 목록 묶음에서 모두 일치하고, 리포트의 B `opened`를 바꾸면 그 묶음이 불일치다. 기대 글자는 `connections` 없는 run이면 빈 글자(XLSX는 `cell_text(None)`). 세 파일 모두 `latency_basis`(와 `basis`)를 뺀 경우에도 일치하고, 그때 비교 CSV의 「기준 줄」 묶음과 비교 진단의 「연결 방식 줄」이 있다. `short_suite_matches_truth`의 `cmp_change` 목록에는 「비교 진단 CSV · 응답 시간 기준 줄」(:201) 바로 뒤에 「비교 진단 CSV · 연결 방식 줄」을 넣는다. RED → 구현 → PASS(이 테스트도 이름으로 따로 돌린다).
- [ ] **Step 5: 라우트 테스트** — `connection_mode_export_test.rs`: `connection_mode` 키가 있는 run과 없는 run을 저장하고(`latency_basis_report_test.rs`의 `seed` 꼴) `report.csv`·`report-insights.csv`·`report.xlsx`·`compare.csv`를 받아, 새 run에는 있고 옛 run만의 파일에는 없음을 본다. `?basis=whole`·기본(유지 구간) 두 파일의 `connections_opened_whole_run`이 같은 값임도 본다.
- [ ] **Step 6:** 문서 네 곳. `cargo nextest run -p handicap-controller -p handicap-verify` → PASS. 커밋 게이트가 돌리지 않는 표본 테스트도 돌린다: `VERIFY_SAMPLE_OUT=<스크래치 폴더> cargo test -p handicap-verify --test report_test -- --ignored` → PASS.
- [ ] **Step 7: 커밋** `feat(controller): 비교 내보내기에 연결 방식을 적음 (connection-mode C)`

---

### Task 4: 리포트 화면 — 방식 줄, 계단 칸, 연결 비용 카드

**Files:**
- Create: `ui/src/components/report/ConnectionModeBar.tsx`
- Modify: `ui/src/i18n/ko.ts`(`connectionMode` :4534, `report.stair.cols` :1812, `report.connection*` :2028), `ReportView.tsx`(:206 뒤, :446), `ConnectionCostCard.tsx`, `stair/StairTable.tsx`, `ui/src/print/stairTable.ts`·`ui/src/print/components/StairPrintTable.tsx`(아래 「이 task에서 인쇄가 깨지지 않게」)
- Test: `__tests__/ConnectionModeBar.test.tsx`(새), `__tests__/ConnectionCostCard.test.tsx`, `stair/__tests__/StairResultSection.test.tsx`, `ReportView`를 그리는 기존 테스트 파일 하나, `ui/src/print/__tests__/stairPrint.test.tsx`

**Interfaces:**
- Consumes: `Report.connections`, `StairStep.connections_opened`, `WholeRunBadge`
- Produces:

```ts
// ko.connectionMode에 더함
name: { reuse: string; per_iteration: string; none: string };
opened: (n: number) => string;   // 「새 연결 N개」
openedUnknown: string;           // 「새 연결 —」
partial: string;                 // 「(받은 보고까지)」
noRecord: string;                // 옛 run 설명
reportReuseDesc: string;         // 「연결 이어 쓰기」 설명(리포트)
// ko.report.stair.cols: window와 state 사이에 connections: "새 연결"

// ui/src/api/connectionMode.ts
export type ConnectionName = ConnectionMode | "none";

// ConnectionModeBar.tsx
export function ConnectionModeBadge({ name }: { name: ConnectionName }): JSX.Element;
export function ConnectionModeBar(props: {
  report: Pick<Report, "connections" | "windows" | "run">;
  wholeRunBadge?: boolean;
}): JSX.Element | null;
// ConnectionCostCard에 `mode?: ConnectionMode`, `partial?: boolean`(run이 실패·중단) prop
```

- [ ] **Step 1: 실패하는 테스트**
  - 방식 줄: `{mode:"reuse", opened:312}` → 「연결 방식」·「연결 이어 쓰기」(`bg-slate-100`)·「새 연결 312개」·「연결을 다시 쓰도록 실행했습니다. 서버가 연결을 끊으면 새로 맺고, 그 시간은 응답 시간에 들어갑니다.」, 실행 창의 `reuse.desc` 글은 없다. `{mode:"per_iteration", opened:1234567}` → 배지 `bg-accent-50 text-accent-800`, 「새 연결 1,234,567개」, `perIteration.desc`의 글(리터럴로). `opened:0` → 「새 연결 0개」. `opened:null` → 「새 연결 —」이고 status가 `failed`이고 `wholeRunBadge`여도 「(받은 보고까지)」·「전체 구간」이 없다. `failed`·`aborted` + 수 → 「(받은 보고까지)」, `completed`는 없다. `connections` 없음(프로필은 VU run) → 「기록 없음」·옛 run 설명, `/새 연결/`과 「전체 구간」이 없다. `wholeRunBadge` + 수 → 「전체 구간」이 수와 「(받은 보고까지)」 뒤에 온다. `windows: []` → 빈 렌더.
  - `ReportView`: 방식 줄이 「응답 시간 기준」 줄 바로 다음 형제다(`compareDocumentPosition`이 아니라 `nextElementSibling`).
  - 계단 표: 머리글 순서에서 「새 연결」이 「측정 구간」과 「판정」 사이, `42` → 「42」, `1234567` → 「1,234,567」, `0` → 「0」, 키 없음 → 「—」, 숫자를 보이지 않는 상태의 계단은 값이 있어도 「—」.
  - 카드: `mode="per_iteration" opened={48120}` → 카피 표의 머리글 전체, 막대가 `bg-slate-400`이고 `bg-green-500`이 아님, 재사용률 도움말을 누르면 새 글이고 「90% 미만」 글이 없음, 「새로 연 연결」 칸 「48,120」. `partial` → 「받은 보고까지 연결 48,120개를 …」 글 전체. `opened={null}` → 수 없는 머리글이고 「새로 연 연결」 칸은 지금처럼 연결 표본 수다. `mode="reuse"`와 `mode` 없음 → 지금 머리글·`bg-green-500`·지금 도움말.
- [ ] **Step 2:** `pnpm --dir ui test ConnectionModeBar ConnectionCostCard StairResultSection` → FAIL.
- [ ] **Step 3:** 구현. 방식 줄의 상자·제목·설명 클래스는 `LatencyBasisBar`와 같다. 수는 `text-[13px] font-semibold tabular-nums`(목업 `.n1`과 대조). 회색 막대는 목업의 `#94a3b8` = `bg-slate-400`.
- [ ] **Step 4: 이 task에서 인쇄가 깨지지 않게** — `ko.report.stair.cols`에 키가 늘면 `stairPrint.test.tsx`의 「표 행 모델은 화면 표와 같은 열·형식」이 RED가 된다. `buildStairRows`의 `columns`·`cells`에 「새 연결」을 `window`와 `state` 사이에 넣고(칸 12개, 판정은 `cells[11]`), `StairPrintTable`은 `slice(0, 11)`·`cells[11]`과 `WIDTHS = [6.5, 15, 15.5, 16.5, 13.3, 13.3, 13.3, 13.5, 16.5, 17.6, 16.5, 22.5]`(합 180)로 맞춘다. 인쇄의 줄바꿈·여백은 Task 6이 한다. 고칠 단언: `toHaveLength(12)`, `slice(2, 11)` = 「—」 9개(두 곳), `cells[11]`(두 곳). 새 단언: `connections_opened` 42·없음·`partial` 계단 → 「42」·「—」·「—」, 그려진 `<col>` 12개의 `style.width`(mm) 합이 180(`toBeCloseTo(180, 6)` — `WIDTHS`는 export하지 않는다. export하면 `react-refresh/only-export-components` 경고로 lint가 실패한다).
- [ ] **Step 5:** 인자 없는 `pnpm --dir ui test` → PASS. 되돌려 확인: `StairTable`의 새 칸을 `판정` 뒤로 옮기면 순서 테스트가 RED.
- [ ] **Step 6: 목업 대조** — `pnpm --dir ui build` 뒤 라이브 스택에서 1-가·2·3·4번을 목업과 나란히 본다(orchestrator가 한다). 다르면 이 task 안에서 고친다.
- [ ] **Step 7: 커밋** `feat(ui): 리포트에 연결 방식과 새 연결 수를 보임 (connection-mode C)`

---

### Task 5: 비교 화면 안내

**Files:**
- Create: `ui/src/compare/connectionModeNotice.ts`, `ui/src/components/compare/ConnectionModeNote.tsx`
- Modify: `ui/src/api/connectionMode.ts`, `ui/src/i18n/ko.ts`(`compare` :2727), `ui/src/pages/ScenarioComparePage.tsx`(:195–206, :306 뒤)
- Test: `ui/src/api/__tests__/connectionMode.test.ts`, `ui/src/compare/__tests__/connectionModeNotice.test.ts`, `ui/src/components/compare/__tests__/ConnectionModeNote.test.tsx`, `ui/src/pages/__tests__/ScenarioComparePage.test.tsx`

**Interfaces:**
- Consumes: Task 4의 `ConnectionName`, `ko.connectionMode.name`
- Produces:

```ts
// api/connectionMode.ts — 화면과 비교 인쇄(Task 7)가 함께 쓴다
/** 비교하는 run마다의 실효 방식(순서 그대로). 방식이 저장된 run이 하나도 없으면 null = 견주지 않는다.
 * 칸이 null인 run = 저장된 방식도 없고 프로필도 읽지 못함 — 견주는 데서 뺀다. */
export function comparedConnections(
  reports: Array<Pick<Report, "run" | "connections">>,
): Array<ConnectionName | null> | null;

// compare/connectionModeNotice.ts
export function connectionModeNotice(
  reports: Array<Pick<Report, "run" | "connections">>,
  baselineId: string,
): { lead: string; rest: string; runs: Array<{ id: string; name: ConnectionName; baseline: boolean }> } | null;
```

run 하나의 방식 = `connections.mode` ?? 프로필(`ProfileSchema.safeParse`)의 `effectiveConnectionMode` ?? `"none"`. 프로필을 읽지 못하고 `connections`도 없으면 `null`이고, 안내는 `null`인 run을 뺀 나머지로 정한다(목록과 단추의 수에도 없다). 「저장된 run」 = `connections`가 있거나 읽은 프로필에 `connection_mode`가 있다. `lead`는 굵은 부분, `rest`는 나머지(run 2개면 괄호부터).

- [ ] **Step 1: 실패하는 테스트**
  - `comparedConnections`: 옛 VU + 옛 도착률 → `null`. 옛 VU + 새 `reuse` → `["reuse","reuse"]`. 옛 도착률 + 새 `reuse` → `["none","reuse"]`. 프로필이 `{ vus: "x" }`이고 `connections` 없음 + 새 `reuse` → `[null,"reuse"]`(던지지 않는다). 프로필이 깨졌지만 `connections` 있음 → 그 `mode`.
  - `connectionModeNotice`: 같으면 `null`, `null`이면 `null`. 읽을 수 없는 run 하나 + 새 run 하나 → `null`. 읽을 수 없는 run 하나 + `reuse` + `per_iteration` → 남은 둘로 2개 글이 아니라 3개 이상 글(비교하는 run이 셋이다), 목록은 둘. 2개는 기준 run이 둘째여도 「기준 run:」에 기준의 이름. 3개 이상은 Many 글.
  - `ConnectionModeNote`: 카피 표의 글 전체(2개는 `role="status"`의 `textContent`가 정확히 같음, 굵은 부분은 `<b>`). 2개에는 단추가 없다. 4개(이어 쓰기 2·새 연결 1·기록 없음 1)는 `aria-expanded="false"`로 시작하고 누르면 줄 4개, 「기준 run #A1B2C3 — 기록 없음」. 이어 쓰기 2·새 연결 1이면 단추 글에 「기록 없음」이 없다.
  - 페이지: 응답 시간 기준도 연결 방식도 다르면 연결 방식 안내가 응답 시간 기준 안내 다음에 온다. 옛 VU run과 옛 도착률 run이면 `/연결 방식이 다릅니다/`가 없다(옛 VU 둘은 규칙이 없어도 통과하므로 쓰지 않는다).
- [ ] **Step 2:** `pnpm --dir ui test connectionMode ConnectionModeNote ScenarioComparePage` → FAIL.
- [ ] **Step 3:** 구현. `LatencyBasisNote`의 구조(단추의 `aria-expanded`·`aria-controls`, `labels[r.id] ?? r.id`, `[overflow-wrap:anywhere]`)를 따르되 목업 5처럼 단추와 목록이 `Callout` 안에 있다.
- [ ] **Step 4:** 같은 명령 → PASS. 되돌려 확인: `comparedConnections`의 「하나도 없으면 null」을 지우면 옛 VU + 옛 도착률 테스트가 RED.
- [ ] **Step 5: 커밋** `feat(ui): 연결 방식이 다른 run을 비교할 때 알림 (connection-mode C)`

---

### Task 6: 단독 인쇄

**Files:**
- Modify: `ui/src/print/buildPrintDoc.ts`(`meta` :70, :255), `components/ReportHeader.tsx`(:33), `components/StairPrintTable.tsx`, `print.css`(`.p-stair` :414), `ui/src/i18n/ko.ts`(`print.doc` :4081)
- Test: `ui/src/print/__tests__/buildPrintDoc.test.ts`(:641의 키 목록), `ReportHeader.setup.test.tsx`(픽스처에 새 칸), `stairPrint.test.tsx`, 스냅샷 `__snapshots__/paged-{standard,summary}.html`

**Interfaces:**
- Consumes: Task 4의 `ko.connectionMode.*`, 칸 12개짜리 `buildStairRows`
- Produces: `PrintDoc.meta.connection: string`(늘 있음)

`meta.connection`: 옛 run = 「기록 없음」, 그 밖 = `<이름> · 새 연결 N개` + 카피 표의 인쇄 괄호 글(`run.status`가 `failed`·`aborted`이고 수가 있을 때, `report.basis?.selected === "steady"`일 때). 수를 모르면 「<이름> · 새 연결 —」이고 괄호 글이 없다.

- [ ] **Step 1: 실패하는 테스트**
  - `meta.connection` 여섯 경우: 옛 run, `reuse` 312, `per_iteration` 1234567 + 유지 구간 → 「반복마다 새 연결 · 새 연결 1,234,567개 (전체 구간)」, 실패·중단 각각 → 「… (받은 보고까지)」, 둘 다 → 「… (받은 보고까지, 전체 구간)」, `null` + 실패 + 유지 구간 → 「연결 이어 쓰기 · 새 연결 —」.
  - 머리: `.p-meta-basis`의 둘째 줄 라벨이 「연결 방식」, 값이 `.p-meta-basis-value`. 집계 기준 줄은 그 뒤.
  - 계단 표: 머리글 「목표(iter/s)」 칸이 「목표」 + `<small>iter/s</small>`(처리량은 `req/s`), 단위 없는 머리글에는 `small`이 없다. 측정 구간 칸에 `<br>` 하나, `textContent`는 `cells[9]`와 같다. 「—」인 칸에는 `<br>`이 없다. 판정 칸은 마지막이고 `TONE` 클래스가 거기 있다.
- [ ] **Step 2:** `pnpm --dir ui test buildPrintDoc stairPrint ReportHeader` → FAIL.
- [ ] **Step 3:** 구현. `StairPrintModel.columns`는 `ko.report.stair.cols`의 글자 그대로 두고 단위 나누기는 `StairPrintTable`에서 `이름(단위)` 꼴로 한다. CSS는 `.p-root .p-stair th, .p-root .p-stair td { padding-left: 0.7mm; padding-right: 0.7mm; }` 하나.
- [ ] **Step 4:** 스냅샷은 머리의 「연결 방식」 줄만 늘어야 한다: `pnpm --dir ui test pagedShell -u` 뒤 `git diff ui/src/print/__tests__/__snapshots__`에서 다른 변화가 없음을 보고에 적는다. `prettier --write`를 디렉터리에 돌리지 않는다.
- [ ] **Step 5:** 인자 없는 `pnpm --dir ui test` → PASS. `just verify-print-test` → PASS.
- [ ] **Step 6: 커밋** `feat(ui): 인쇄 보고서에 연결 방식과 계단별 새 연결 수를 적음 (connection-mode C)`

---

### Task 7: 비교 인쇄

**Files:**
- Modify: `ui/src/print/compare/fairness.ts`(`ItemKey` :109, `ITEM_ORDER`, `NAMED_PROFILE_KEYS`, `SetupCtx` :180, `itemValues`, `otherValues` :238, `itemLabel`, `itemText`, `showConnection` :573, 반환 :809), `components/FairCards.tsx`(:49, :69), `ui/src/i18n/ko.ts`(`print.cmp.fair`)
- Test: `ui/src/print/compare/__tests__/fairness.test.ts`(:1204 「연결 방식」 describe), `CompareDocument.test.tsx`

**Interfaces:**
- Consumes: Task 5의 `comparedConnections`, Task 4의 `ko.connectionMode.name`·`title`
- Produces: `Fairness.connectionLine: string | null`

`connection_mode`를 이름 있는 항목(`"connection"`, `ITEM_ORDER`의 맨 뒤, `optional`)으로 올린다. 값과 글은 `comparedConnections([before.report, after.report])`에서 온다(null이면 두 쪽 모두 `null` → 행 없음). 그래서 부하 조건 카드와 조건 표가 「연결 방식」이라는 이름으로 말한다. `otherValues`에서 `showConnection`을 뺀다.

- [ ] **Step 1: 테스트를 고쳐 RED** — 기존 여섯 경우를 「연결 방식」 행으로 바꾼다(리터럴 이름):
  - 옛 VU ↔ `reuse` VU: 행 「연결 이어 쓰기」/「연결 이어 쓰기」 같음, 안내 `null`, 부하 조건 카드 같음.
  - 옛 도착률 ↔ `reuse` 도착률: 「기록 없음」/「연결 이어 쓰기」 다름, 안내 = 카피 표의 글 전체, 카드의 `line`에 「연결 방식」.
  - 옛 VU ↔ 옛 도착률: 행도 안내도 없다.
  - `reuse` ↔ `per_iteration`(VU·도착률 둘 다): 다름, 안내 있음.
  - 모든 경우에 「그 밖의 설정」 행이 없다. 알 수 없는 다른 키(`loop_breakdown_cap`)가 다르면 「그 밖의 설정」 행은 지금처럼 있다.
  - 한쪽 프로필이 깨졌고 `connections`는 있음: 던지지 않고, 방식이 다르면 안내가 있고, 「연결 방식」 행은 없다(부하 조건 행들이 지금처럼 「읽을 수 없음」 하나다). 깨졌고 `connections`도 없음: 안내 없음.
  - `FairCards`: 카드판과 한 줄판 모두 안내가 `latencyBasisLine` 바로 뒤 `.p-cmp-sample`로 나오고, `null`이면 없다.
- [ ] **Step 2:** `pnpm --dir ui test fairness CompareDocument` → FAIL.
- [ ] **Step 3:** 구현. `fair()` 도우미의 두 불변식(글자가 다르면 다름, 다름이면 글자가 다름)이 모든 픽스처에서 선다.
- [ ] **Step 4:** 인자 없는 `pnpm --dir ui test` → PASS, `just verify-print-test` → PASS. 되돌려 확인: `NAMED_PROFILE_KEYS`에서 `connection_mode`를 빼면 「그 밖의 설정」 테스트가 RED.
- [ ] **Step 5: 커밋** `feat(ui): 비교 인쇄에 연결 방식을 이름으로 적음 (connection-mode C)`

---

## 라이브 검증 (머지 전, orchestrator)

워크트리의 바이너리와 `ui/dist`로 띄운다(`/live-verify`). 옛 run은 저장된 `profile_json`에서 `connection_mode`를 지운 사본 DB로 만든다(방식은 `0c0147da`부터 저장되므로 그 뒤의 DB는 옛 run이 아니다). 확인을 시작하기 전에 그 run의 리포트에 `connections` 키가 없음을 본다.

1. run: 이어 쓰기 VU, 새 연결 VU(`measure_phases` 켬), 새 연결 도착률(유지 구간), 계단(이어 쓰기), 요청별 목표, 부하기를 `kill`해 실패한 run, 중단한 run, 옛 VU·옛 도착률. 리포트마다 방식 줄·계단 칸·카드를 목업 1-가·2·3·4와 나란히 본다. 응답기가 센 연결 수와 방식 줄의 수가 같다.
2. 창 폭 390px와 1280px에서 방식 줄의 가로 넘침 0(1,234,567개는 응답 가로채기로 넣는다).
3. 비교 화면: 옛+새, 새 둘(다른 방식), 넷 섞음(펼침), 옛 둘(안내 없음).
4. 인쇄: 표준·요약의 첫 쪽 머리, 계단 표에 60,000ms·100.0%·1,234,567개를 넣고 `letter-spacing: 0.12em`에서 숫자 칸 줄바꿈 0, 표 폭 ≤ 180mm, 요약본 1쪽, PDF 쪽 수 = `.p-page` 수. 계단 12개짜리 run에서 쪽 나누기도 본다.
5. 비교 인쇄: 안내 줄과 「연결 방식」 행을 목업 8과 대조.
6. 내보내기 여덟 파일(run 하나의 CSV 넷·XLSX, 비교 CSV·비교 진단 CSV·비교 XLSX)을 받아 새 run·옛 run·섞은 비교에서 표와 대조하고, 옛 run만의 CSV는 master 바이너리의 출력과 `cmp`로 같다(XLSX는 푼 시트의 칸 값으로).
7. `just verify-measurement --suite short`와 `just verify-print`의 결과를 그대로 적는다. 어긋난 줄이 내보내기 줄이면 이 조각의 결함이다. 시간 값만 어긋나면 사용자에게 사실대로 알린다(허용 폭은 넓히지 않는다).

## 연기 (마무리 때 roadmap §B에 적는다)

- `completed`인 run에서 상태 저장이 일부 실패했을 때의 부분 합은 표시가 없다(「(받은 보고까지)」는 실패·중단된 run만).
- 측정 검증 도구는 `Stairs` 시트의 내용과 계단·요청별 목표 CSV를 지금처럼 맞대지 않는다. 새 칸은 컨트롤러 테스트만 본다.
