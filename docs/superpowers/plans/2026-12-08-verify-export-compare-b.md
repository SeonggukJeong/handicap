# verify-export-compare 조각 B 구현 계획 — `compare.xlsx`

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`의 비교 시험이 기준 run마다 `compare.xlsx`도 받아, 시트 다섯(`Summary`·`Steps`·`Step stats`·`Setup`·`Runs`)의 run별 값과 변화 글자를 run마다의 리포트 JSON과 형까지 맞대어 보고서·`raw.json`·`--dump-exports`에 싣는다.

**Architecture:** 새 모듈 `crates/verify/src/exports_compare_xlsx.rs`가 읽은 통합 문서(`XBook`)를 기다리는 줄·칸과 양쪽 방향으로 맞댄다. 지표 값·변화율의 갈래(`Val`·`Change`)는 조각 A의 `exports_compare.rs` 것을 그대로 쓰고, XLSX가 기다리는 글자(형을 담은 글자 — `exports_xlsx::cell_text`와 같은 꼴)만 새로 만든다. XLSX 읽기(`xlsx_read.rs`)는 여는 시트 이름을 부르는 쪽이 넘기게만 넓힌다. 구동부는 기준마다 `compare.xlsx`를 한 번 더 받는다.

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json, calamine(읽기 — 이미 있는 의존). 새 의존 없음. 테스트의 XLSX 바이트는 이미 있는 dev-의존 `rust_xlsxwriter`로 만든다.

**Spec:** `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md`(US 블록·R 번호의 원천) §3.0 조각 B — R10의 XLSX 묶음, R11–R19의 XLSX 몫, R21·R21a, R25의 B 갈래, §5의 최종 글. 앞 spec = `docs/superpowers/specs/2026-12-07-verify-export-design.md`. 조각 A plan = `docs/superpowers/plans/2026-12-08-verify-export-compare-a.md`.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). 새 의존을 더하지 않는다.
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 허용 폭이 없다. 숫자 칸은 비트까지, 글자 칸은 글자 하나까지 같아야 한다. 구현·실측에서 파일과 리포트가 어긋나면 **규칙을 느슨하게 하거나 그 칸을 빼서 덮지 말고 멈춰서** `--dump-exports` 결과와 함께 사용자에게 보고한다(spec R23).
- 조각 A의 CSV 줄(라벨·순서·판정·맞댄 칸 수)과 run 하나짜리 파일의 줄은 바뀌지 않는다. 기존 테스트에서 허용하는 변화는 일곱뿐이다: ① `CompareFile` 리터럴에 `xlsx` 칸 채우기 ② 비교 시험의 줄 이름 목록·줄 수 단언에 XLSX 줄 넣기(Task 5·7에 적은 값으로) ③ `branch_item`의 갈래 수 단언(Task 5에 적은 값으로) ④ 보고서의 「비교 내보내기」 풀이 글·「확인된 것」 문장·「판단할 수 없는 것」 문장을 통째로 단언하는 줄(Task 5의 글로) ⑤ Task 1의 두 동작 변화(긴 스텝 id · 같은 스텝 줄 둘이 세어지는 묶음)에 닿는 단언 ⑥ `driver_test.rs`에서 비교 파일 요청을 `GET /api/scenarios/` 앞머리로 세거나 집는 단언을 `compare.csv`가 든 줄만 보게 좁히기(Task 5) ⑦ `exports_compare_test.rs`에서 「어느 줄 이름에도 `파일을 읽지 못함`이 없다」를 `비교 CSV`로 시작하는 줄만 보게 좁히기(Task 5). 그 밖의 기대값을 고쳐야 하면 멈춰 보고한다.
- 보고서·`raw.json`·`exports-*.csv`·터미널에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다. `Runs` 시트의 `started_at`·`ended_at`은 값을 적지 않는다(「같음」 또는 차이). 파일에서 온 글자는 `exports::clip_text`를 거쳐서만 적는다(`Bundle`·`CellCheck::new`가 한다). 받은 파일 자체는 저장하지 않는다.
- 보고서의 줄 이름·덧말·덤프에서 run은 `run N`으로 부른다. run id는 머리글·`run_id` 칸에서 칸과 줄을 찾는 데만 쓴다. **같은지의 판정은 늘 가리기 전 글자로, 가림은 보이는 글자에만**(`Bundle::cell_shown`).
- 묶음마다 한 줄, 어긋난 칸은 `EXTRA_ROWS`(20)개까지.
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」·「돌리지 않음」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.
- 새 CSS 규칙을 더하지 않는다. 필요해지면 멈춰 보고한다(spec 머리 — 목업부터).

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-export-compare-b`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 코드는 Edit 도구로 고친다(python으로 고치지 않는다).
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. **`Steps` 시트만 머리글에 ` (base)`가 붙지 않는다** — 다른 세 시트의 규칙을 그대로 쓰면 기준 run의 칸을 찾지 못해 실제 파일이 통째로 불일치가 된다(Task 3 `steps_sheet_header_has_no_base_mark`, Task 7의 실제 파일).
2. **대상이 XLSX 대신 다른 것을 돌려줄 때** 죽지 않는다. HTTP 404·zip이 아닌 본문·시트가 하나도 없는 통합 문서는 그 기준의 XLSX에 「파일을 읽지 못함」 한 줄 또는 묶음 줄 전부 불일치가 나고, 같은 기준의 CSV 줄과 다른 기준의 줄은 그대로다(Task 4 `empty_book_is_all_mismatch`, Task 5 `unreadable_xlsx_one_line`·`compare_xlsx_404_is_one_line`).
3. **숫자여야 할 칸이 같은 숫자의 글자일 때**(`"150"` ↔ `150`), 변화 글자여야 할 칸이 숫자일 때 「일치」로 끝나지 않는다(Task 3 `number_cell_as_text`·`change_cell_as_number`).
4. **`Runs` 시트의 시각 칸** — 어긋나도 보고서·덤프에 그 값이 찍히지 않는다. 파일이 시각 값을 다른 칸(`count`·`status`)에 초 크기·ms 크기 어느 쪽으로 넣어도 찍히지 않는다(Task 4 `runs_times_are_never_printed`).
5. **스텝이 하나도 없는 비교 파일** — `Steps`·`Step stats`가 머리글만 있을 때 「맞댄 칸 0」 불일치가 아니라 머리글 칸을 맞댄 「일치」다(Task 3 `no_steps_headers_only_match`).

---

## 사실 확인 (plan을 쓰며 돌린 명령 — 디스패치 전에 다시 돌린다)

| # | 사실 | 명령 |
|---|---|---|
| Q1 | `read_xlsx`를 부르는 곳은 `exports.rs` 한 곳과 테스트(`xlsx_read_test.rs`·`measurement_truth_test.rs`)다. 여는 이름은 `read_book` 안의 `for name in READ_SHEETS` 한 곳에서만 쓰인다. | `grep -rn 'READ_SHEETS\|read_xlsx' crates/verify crates/controller/tests` |
| Q2 | `CompareFile { … }` 리터럴은 `driver.rs` 한 곳과 `exports_compare_test.rs` 세 곳이다. `Seen { … }` 리터럴은 `exports_compare_test.rs` 한 곳이고 `..Seen::default()`로 끝난다. | `grep -n 'CompareFile {' crates/verify/src/*.rs crates/verify/tests/*.rs crates/controller/tests/*.rs`, `grep -n 'Seen {' crates/verify/tests/exports_compare_test.rs` |
| Q3 | `exports_compare.rs`의 `masked`·`has_setup`·`setup_val`·`basis_text`·`latency_text`·`step_index`·`step_ids`·`step_in`·`has_unnamed_step`·`is_object_in_all`·`count_of`는 비공개 함수다. | `grep -n '^fn ' crates/verify/src/exports_compare.rs` |
| Q4 | `exports_xlsx.rs`의 `cell_text`는 `pub`, `Row`·`sheet_rows`·`add_stray`는 `pub(crate)`, `masked_shown`·`GuardRanges`·`guard_ranges`·`hide_times`·`time_seconds`·`PLAUSIBLE_TIME_SECS`는 비공개다. | `grep -n 'fn cell_text\|struct Row\|fn sheet_rows\|fn add_stray\|fn masked_shown\|struct GuardRanges\|fn guard_ranges\|fn hide_times\|fn time_seconds\|const PLAUSIBLE_TIME_SECS' crates/verify/src/exports_xlsx.rs` |
| Q5 | 컨트롤러의 `Steps` 시트 머리글은 run id 그대로이고(` (base)` 없음), `Summary`·`Step stats`·`Setup`은 기준 run에 ` (base)`를 붙인다. 변화 칸 머리글은 네 시트 모두 `Δ% <run id>`(U+0394)다. | `awk '/^pub fn comparison_to_xlsx/,/^pub fn report_to_xlsx/' crates/controller/src/export.rs` |
| Q6 | `Runs` 시트의 `label`은 `put_text(.., r.run.label.as_deref().unwrap_or(""))`로 쓴다. 빈 글자를 쓴 칸은 파일에 칸이 없다(앞R12a — run 하나짜리 XLSX에서 확인된 `rust_xlsxwriter` 0.79.4의 동작). Task 7의 실제 파일 테스트가 `label` 없는 run으로 다시 확인한다. | Q5의 명령, `grep -n 'R12a' docs/superpowers/specs/2026-12-07-verify-export-design.md` |
| Q7 | 구동부 테스트의 비교 대역(`cmp_stub`)은 비교 파일 주소 가운데 `/runs/compare.csv`에만 답한다(본문 `metric\n` 또는 404). 모르는 주소에는 답 없이 연결을 닫는다. 리포트는 `{"summary":{"count":1},"steps":[]}`다. 대역 설정 `CmpCfg`는 `Copy`이고 연결마다 값으로 넘어간다. 비교 파일 요청을 `GET /api/scenarios/` 앞머리로 세는 기존 단언은 넷이고, 그 가운데 0이 아닌 수를 기다리는 것이 둘이다(나머지 둘은 0번 — 좁히지 않아도 그대로 맞다). | `grep -n 'compare.csv\|"summary":{"count":1}\|derive(Clone, Copy)\|"GET /api/scenarios/"' crates/verify/tests/driver_test.rs` |
| Q8 | 보고서에서 비교 CSV를 말하는 글은 셋이다: `COMPARE_CONFIRMED`, 풀이 글(「비교 화면의 CSV 내보내기」), `export_phrase`의 (참, 참)·(거짓, 참) 갈래. 테스트의 `COMPARE_DEF`가 풀이 글을 통째로 단언한다. | `grep -n 'COMPARE_CONFIRMED\|비교 화면의 CSV\|비교 XLSX' crates/verify/src/report.rs`, `grep -n 'COMPARE_DEF\|비교 XLSX\|내려받은 CSV의' crates/verify/tests/report_test.rs` |
| Q9 | 조각 A 뒤의 실측: 전체 판 1046항목 · 620초, 커밋 게이트의 `short_suite_matches_truth` 43.175초. 비교 시험의 줄 수는 `cmp_change` 16 · `cmp_steps` 11 · `cmp_setup` 22 · `cmp_over60` 11. | `grep -n '1046 / 1046\|43.175' docs/dev/measurement-verification.md` |
| Q10 | `export_fixture()`의 리포트는 `setup.steps[0].p95_ms`가 70000, `summary.stats.max_us`가 60,000,000·`capped` 참, `run.started_at` 1000·`ended_at` 4000, `label`·`insights`·`basis` 없음, `latency_basis.selected` = `body`다. | `grep -n 'fn export_fixture' -A 46 crates/controller/tests/measurement_truth_test.rs` |

기다리는 줄 수(이 plan의 계산 — Task 7·8에서 실제 값과 맞댄다): 기준 하나의 XLSX 줄은 시트 구성 1 + `Summary` 2 + `Steps` 2 + `Step stats` 2 + `Runs` 1 = 8, 준비가 있으면 + `Setup` 2 = 10. 시험마다 CSV 줄 + XLSX 줄 + 「기다린 갈래」 1: `cmp_change` 3 × (5 + 8) + 1 = 40 · `cmp_steps` 2 × (5 + 8) + 1 = 27 · `cmp_setup` 3 × (7 + 10) + 1 = 52 · `cmp_over60` 2 × (5 + 8) + 1 = 27. 전체 판 1046 − 60 + 146 = 1132.

## 파일 구성

| 파일 | 일 |
|---|---|
| `crates/verify/src/exports_compare_xlsx.rs` (새로) | XLSX가 기다리는 글자 · 시트 다섯과 시트 구성 맞대기 |
| `crates/verify/src/exports_compare.rs` | 조각 A가 미룬 것(Task 1) · `Seen`의 B 갈래 · `CompareFile.xlsx` · `compare_export_items`가 XLSX 줄을 잇기 · 도우미 `pub(crate)` |
| `crates/verify/src/xlsx_read.rs` | 여는 시트 이름을 받는 `read_xlsx_sheets` |
| `crates/verify/src/exports.rs` | `absorb`를 함수로 뽑기(`export_items`와 `compare_export_items`가 함께 쓴다) |
| `crates/verify/src/exports_xlsx.rs` | `masked_shown`·시각 가림(`GuardRanges`)을 `pub(crate)`로, 리포트 여럿으로 범위 만들기 |
| `crates/verify/src/driver.rs` | 기준마다 `compare.xlsx` 받기 |
| `crates/verify/src/report.rs` | 풀이 글·「확인된 것」·「판단할 수 없는 것」의 최종 글, 표본 보고서 |
| `crates/verify/src/lib.rs` | `pub mod exports_compare_xlsx;` |
| `crates/verify/tests/exports_compare_xlsx_test.rs` (새로) | Task 3·4의 테스트 |
| `crates/verify/tests/exports_compare_test.rs`·`xlsx_read_test.rs`·`driver_test.rs`·`report_test.rs` | Task 1·2·5·6 |
| `crates/controller/tests/measurement_truth_test.rs` | Task 5(줄 이름 목록)·Task 7 |
| `docs/dev/measurement-verification.md`·`crates/verify/CLAUDE.md` | Task 8 |

---

### Task 1: 조각 A가 미룬 것 (roadmap §B121 (3))

조각 B가 같은 스텝 열쇠·같은 `change`를 쓰므로 먼저 고친다.

**Files:**
- Modify: `crates/verify/src/exports_compare.rs`
- Test: `crates/verify/tests/exports_compare_test.rs`

**Interfaces:**
- Produces:
  ```rust
  /// 리포트의 스텝 id(`steps[].step_id`·`setup.steps[].step_id`) 한 개의 바이트 상한.
  pub const MAX_STEP_ID_BYTES: usize = 256;
  pub(crate) const REASON_STEP_ID_TOO_LONG: &str = "리포트의 스텝 id가 너무 김";
  /// `steps`에 `MAX_STEP_ID_BYTES`를 넘는 `step_id`가 있음.
  pub(crate) fn has_long_step_id(steps: Option<&Value>) -> bool;
  ```
- 바꾸는 것:
  1. `compare_compare_csv`의 `steps_reason` 사슬 끝에 갈래 하나: 어느 리포트든 `has_long_step_id(r.get("steps"))`면 스텝 두 묶음이 `no_rows_item`(사유 `REASON_STEP_ID_TOO_LONG`). 순서는 「steps 없음 → 너무 많음 → id 없음 → id가 너무 김」.
  2. 파일에 같은 열쇠의 줄이 두 번 나오면 둘째 줄을 `slots.home()`이 아니라 그 줄의 값 묶음(`slots.pair(line.kind).0`)에 센다. 그 묶음이 없으면(죽었거나 없음) 지금처럼 `home()`.
  3. `step_index`의 닿지 않는 `continue` 갈래를 없앤다(앞에서 `has_unnamed_step`이 거른다 — `let Some(id) = … else { continue }`를 `filter_map` 꼴로 바꾸거나 그대로 두되 닿지 않는다는 주석을 달지 않는다. 동작은 같다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_compare_test.rs`:
  - `long_step_id_is_one_line`: run 둘 픽스처에서 리포트 1의 스텝 `a`의 `step_id`를 257바이트 글자로 바꾼다 → 스텝 두 줄이 불일치·`cells == Some(0)`·덧말 `리포트의 스텝 id가 너무 김`, 요약 두 줄과 기준 줄은 일치. 256바이트면 그 사유가 나오지 않는다.
  - `duplicate_step_row_counts_in_step_bundle`: 일치하는 파일에 `step:a:p95_ms` 줄을 한 번 더 넣는다 → 「스텝 통계의 run별 값」이 불일치(어긋난 칸 1), 「요약 지표의 run별 값」은 일치.
  - `capped_flat_when_larger_side_is_uncut`: `change(Num{v: 70000.0, us: Some(70_000_000), cut: false}, Num{v: 60000.0, us: Some(60_000_000), cut: true}, true)` = `Capped(Dir::Flat)`(비교 쪽만 잘렸는데 값 < 기준), `change(Num{v: 50.0, .., cut: true}, Num{v: 60.0, .., cut: false}, true)` = `Capped(Dir::Flat)`(기준 쪽만 잘렸는데 기준 < 값).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_test`. 기대: `long_step_id_is_one_line`은 컴파일 실패 또는 실패, `duplicate_step_row_counts_in_step_bundle` 실패, `capped_flat_when_larger_side_is_uncut`은 통과(조각 A의 테스트 틈을 메우는 테스트다).
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — `change`의 `(false, true) if v >= b`를 `(false, true)`로 바꿔 `capped_flat_when_larger_side_is_uncut`이 실패하는 것을 보고 되돌린다.
- [ ] **Step 6: 커밋** — `fix(verify): 비교 맞대기 — 긴 스텝 id는 한 줄로, 같은 스텝 줄 둘은 제 묶음에 (verify-export-compare B)`.

---

### Task 2: XLSX 읽기 — 여는 시트를 부르는 쪽이 넘긴다 (spec R21a)

**Files:**
- Modify: `crates/verify/src/xlsx_read.rs`
- Test: `crates/verify/tests/xlsx_read_test.rs`

**Interfaces:**
- Produces:
  ```rust
  /// 비교 XLSX에서 여는 시트. `Insights`는 열지 않는다.
  pub const COMPARE_READ_SHEETS: [&str; 5] = ["Summary", "Steps", "Step stats", "Setup", "Runs"];
  /// `sheets`에 든 이름 가운데 파일에 있는 시트만 연다. 상한은 `read_xlsx`와 같다.
  pub fn read_xlsx_sheets(bytes: &[u8], sheets: &[&str]) -> Result<XBook, XlsxError>;
  /// `read_xlsx_capped`와 같되 여는 이름을 받는다.
  pub fn read_xlsx_sheets_capped(bytes: &[u8], sheets: &[&str], inflated_cap: u64,
                                 cell_cap: usize, text_cap: usize) -> Result<XBook, XlsxError>;
  ```
- `read_xlsx(bytes)` = `read_xlsx_sheets(bytes, &READ_SHEETS)`, `read_xlsx_capped(..)` = `read_xlsx_sheets_capped(bytes, &READ_SHEETS, ..)` — 두 함수의 시그니처와 결과는 그대로다. 훑기(`inflated_size`)·`catch_unwind`·칸 수·글자 합·`MAX_ROWS`·`MAX_COLS`는 손대지 않는다. 칸 수·글자 합은 지금처럼 연 시트 전부에 걸쳐 센다. `XBook`의 문서 주석(「`READ_SHEETS`에 든 이름」)을 「부른 쪽이 넘긴 이름」으로 고친다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `xlsx_read_test.rs`(이미 있는 도우미 `xlsx(&[(&str, Fill)])`로 통합 문서를 만든다):
  - `compare_sheets_are_opened`: 시트 `Summary`·`Steps`·`Step stats`·`Runs`·`Insights`·`Windows`가 든 파일을 `read_xlsx_sheets(.., &COMPARE_READ_SHEETS)`로 읽으면 `sheets`의 열쇠가 `Runs`·`Step stats`·`Steps`·`Summary`이고 `names`는 여섯 모두다.
  - `single_run_read_ignores_compare_sheets`: 같은 파일을 `read_xlsx`로 읽으면 `sheets`의 열쇠가 `Steps`·`Summary`·`Windows`다.
  - `cell_cap_spans_compare_sheets`: `Step stats`에 칸 5개·`Runs`에 칸 5개인 파일 — `read_xlsx_sheets_capped(.., &COMPARE_READ_SHEETS, u64::MAX, 10, usize::MAX)`는 Ok, 칸 상한 9는 `Err(TooManyCells)`.
  - `text_cap_spans_compare_sheets`: `Step stats`·`Runs`에 글자 칸이 있는 파일 — 글자 합 상한을 두 시트 글자 바이트의 합으로 주면 Ok, 1 작게 주면 `Err(TooMuchText)`.
  - `col_cap_applies_to_runs_sheet`: `Runs` 시트의 칸 번호 64 자리에 칸을 둔 파일을 `read_xlsx_sheets(.., &COMPARE_READ_SHEETS)`로 읽으면 그 칸은 담기지 않고 `sheets["Runs"].stray == 1`.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test xlsx_read_test`. 기대: 컴파일 실패.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify`(기존 `xlsx_read_test`·`exports_xlsx_test`가 고치지 않은 채 통과) + clippy.
- [ ] **Step 5: 되돌려 확인** — `read_book`의 고리를 `for name in READ_SHEETS`로 되돌려 `compare_sheets_are_opened`가 실패하는 것을 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): XLSX 읽기가 여는 시트를 부르는 쪽이 넘긴다 (verify-export-compare B)`.

---

## 맞대는 약속 (Task 3·4 공통 — 두 task의 brief에 이 절을 글자 그대로 붙인다)

- **변화 글자**(spec F11·R15) — `xlsx_change_text`가 내는 글자(따옴표 안):

  | `Change` | 글자 |
  |---|---|
  | `Capped(Dir::Up)` / `Capped(Dir::Down)` / `Capped(Dir::Flat)` | `▲ —` / `▼ —` / `—` |
  | `NoBase { grew: true }` / `NoBase { grew: false }` | `▲ 신규` / `동일` |
  | `Pct(p)`, `p > 0.0` | `▲ ` + T |
  | `Pct(p)`, `p < 0.0` | `▼ ` + T |
  | `Pct(p)`, 그 밖 | T |

  T = `format!("{sign}{:.1}%", p * 100.0)`, `sign`은 `p >= 0.0`이면 `+`·아니면 빈 글자. `p * 100.0`이 유한하지 않으면 None(기다리는 글자 없음). 화살표는 U+25B2·U+25BC, 줄표는 U+2014.
- **시트마다 기다리는 것**(spec F12·R10·R11·R14). 칸은 머리글 글자(첫 줄의 `Text` 칸)로 찾는다. `<id>` = run id, 기준 run의 값 칸 머리글은 `<id> (base)`(단 `Steps`는 `<id>` 그대로), 변화 칸 머리글은 기준이 아닌 run마다 `Δ% <id>`.

  | 시트 | 열쇠 칸 | 줄 | 값 | 변화 |
  |---|---|---|---|---|
  | `Summary` | `metric` | `SUMMARY_METRICS` 열 줄 | `summary_val` | `change(기준, 값, true)` |
  | `Steps` | `step_id` | 스텝 id 합집합(조각 A의 `step_ids`) | 그 스텝의 `p95_ms`(`step_in`, 그 run에 없으면 `Missing`) | 같다 |
  | `Step stats` | `step_id` + `metric` | 스텝 id × `STEP_METRICS` | 그 스텝의 그 지표 | 같다 |
  | `Setup` | `metric` | `setup_ok`·`setup_failed`, 이어 준비 스텝 id마다 `<id> p95_ms`·`<id> error_count` | `setup.ok`·`setup.failed`(조각 A의 `setup_val`) / `min(p95_ms, 60000)`, `cut` = `p95_ms >= 60000` / 그 준비 스텝의 `errors` — `setup`이 없거나 그 run의 `setup.steps`에 그 id가 없으면 `Missing`, 정수가 아니거나 2^53 초과·같은 id가 둘이면 `Unreadable` | 같다 |
  | `Runs` | `run_id` | run마다 한 줄 | 아래 | 없음 |

  - 값 칸의 기다리는 글자는 `xlsx_value_text`, 변화 칸은 `xlsx_change_text`. 파일 쪽 글자는 `cell_text(칸)`.
  - 준비 스텝 id의 순서는 맞대지 않는다(줄은 열쇠로 찾는다). id 집합 = 모든 리포트의 `setup.steps[].step_id` 합집합.
  - `Runs`의 칸: `run_id` = 글자 `<id>` · `label` = `run.label` 글자, 없거나 null이거나 빈 글자면 「빈 칸」 · `status` = `run.status` 글자 · `started_at`·`ended_at` = `run.started_at`·`run.ended_at`의 정수(없거나 null이면 0)인 숫자 칸 — **`masked_shown`으로 맞대고 `Bundle::cell_masked`로 적는다**(값을 싣지 않는다. 그 run의 줄이 파일에 통째로 없을 때 `missing_rows`에 넘기는 이 두 칸의 기다리는 글자도 빈 글자로 둔다 — `exports_xlsx::nv_exp_rows`가 가리는 칸에 하는 것과 같다) · `count` = `summary.count` 정수(2^53 초과·정수 아님이면 기다리는 글자 없음) · `latency_sample` = `sample.default` 글자, `sample` 블록이 없으면 `all`, 블록은 있는데 글자가 아니면 기다리는 글자 없음. 머리글 `basis`는 `basis` 객체가 있는 리포트가 하나라도 있을 때만 기다리고 값은 조각 A의 `basis_text`, 머리글 `latency_basis`는 `latency_basis` 객체가 있는 리포트가 하나라도 있을 때만 기다리고 값은 `latency_text`.
  - 글자 칸의 기다리는 글자는 `format!("\"{s}\"")`.
- **묶음과 줄**(spec R10·R12·R13). 순서: 시트 구성 → `Summary` 값·변화 → `Steps` 값·변화 → `Step stats` 값·변화 → (준비가 있는 리포트가 있으면) `Setup` 값·변화 → `Runs`. 모든 `Bundle`은 `Bundle::with_label(X_FILE_TAGS[base], <묶음>, "", xlsx_label(base, <묶음>), keep, &budget)`로 만든다(파일 하나에 `Budget` 하나).
  - **시트 구성**: `COMPARE_KNOWN_SHEETS` 여섯마다 칸 하나(줄 = 시트 이름, 칸 이름 `있음`, 파일 `true`/`false` ↔ 기다림). 기다림: `Summary`·`Steps`·`Step stats`·`Runs`는 늘 `true`, `Setup`은 준비(`has_setup`)가 있는 리포트가 하나라도 있으면, `Insights`는 `insights`가 비지 않은 배열인 리포트가 하나라도 있으면. 그 밖의 시트 이름·같은 이름 둘은 `extra`(1칸씩, 덧말 「<이름>: 모르는 시트」·「<이름>: 같은 시트가 둘」).
  - **양쪽 방향**: 기다리는 줄이 시트에 없으면 그 줄의 칸 수만큼(값 묶음에 값 칸 수, 변화 묶음에 변화 칸 수). 시트가 통째로 없으면 모든 줄이 그렇다(덧말 「<시트> 시트: 파일에 없음」). 시트에만 있는 줄·같은 열쇠의 둘째 줄·열쇠 칸이 글자가 아닌 줄은 그 시트의 값 묶음(`Runs`는 그 묶음)의 `extra`. 머리글: 기다리는 집합 밖의 머리글·같은 머리글 둘·글자가 아닌 머리글 칸은 값 묶음의 `extra`. 빠진 머리글은 그 칸이 줄마다 「파일에 없는 칸」으로 어긋난다. 머리글 폭 밖에 칸이 있는 줄은 「남는 칸」 `extra`. `XSheet.stray`는 `add_stray`로 값 묶음에.
  - **기준 run의 변화 칸**은 기다리는 머리글에 없으므로 파일에 `Δ% <기준 id>`가 있으면 모르는 머리글이다.
  - **스텝이 하나도 없을 때**(합집합이 빔) `Steps`·`Step stats`: 줄이 없으므로 머리글을 맞댄 칸으로 센다 — 값 묶음에 열쇠 머리글과 run마다의 값 머리글(있으면 일치, 없으면 「파일에 없는 칸」), 변화 묶음에 기준이 아닌 run마다의 변화 머리글. 이때의 칸 이름은 `머리글`, 줄 이름은 가린 머리글 글자.
  - **리포트를 못 쓸 때**: 어느 리포트에 `summary` 객체가 없으면 `Summary` 두 묶음이 `no_rows_item`(사유 「리포트에 summary가 없음」 — `Runs`는 살아 있고 그 run의 `count` 칸만 기다리는 글자가 없다). 스텝 쪽 사유(조각 A·Task 1의 사슬 그대로: steps 없음 → 너무 많음 → id 없음 → id가 너무 김)가 있으면 `Steps`·`Step stats` 네 묶음이 `no_rows_item`. 준비 쪽: 준비가 있는 리포트 가운데 `setup.steps`가 배열이 아니면 「리포트의 setup에 steps가 없음」, `too_many_steps`면 `REPORT_STEPS_TOO_MANY`, 글자 `step_id`가 없는 줄이 있으면 「리포트의 스텝 줄에 step_id가 없음」, `has_long_step_id`면 `REASON_STEP_ID_TOO_LONG` — `Setup` 두 묶음이 `no_rows_item`. `no_rows_item`의 `file` 인자는 `X_FILE_TAGS[base]`, `basis`는 `""`. 죽은 묶음의 시트에 든 줄·머리글은 어디에도 세지 않는다.
  - **run 구성이 맞지 않을 때**(`reports.len()`이 2..=`MAX_RUNS` 밖·`run_ids` 길이 다름·`base` 범위 밖): 조각 A의 CSV와 같은 모양의 불일치 한 줄(라벨 `xlsx_label(base, "run 구성이 맞지 않음")`).
  - **가림**: 줄 이름·칸 값·덧말의 run id는 조각 A의 `masked`로 `run N`으로 바꿔 보인다. 값 칸의 칸 이름은 `run N`, 변화 칸은 `Δ% run N`, 그 밖은 머리글 이름 그대로. `Step stats`의 줄 이름은 `<step_id> · <metric>`. 묶음을 다 만든 뒤 `guard_ranges_of(reports)`로 `hide_times`를 건다(run 하나짜리 `compare_xlsx`와 같은 자리). `guard_ranges_of`는 리포트마다 `guard_ranges(report, None)`의 범위에 `run.started_at`·`run.ended_at`·`run.created_at`(ms)을 **1000으로 나눈 초**(`basis.window`의 두 끝과 같은 방식 — `div_euclid(1000)`, `PLAUSIBLE_TIME_SECS` 이상일 때만)의 앞뒤 `STRAY_SECS`를 더해 합친다. `GuardRanges::looks_like_time`이 값과 값 ÷ 1000을 둘 다 보므로 초 크기·ms 크기의 시각이 모두 가려진다.
  - **`Seen`**(파일의 그 칸이 기다린 글자와 같을 때만): 변화 칸이 `"▲ 신규"` → `new_text`, `"동일"` → `same_text`, `"▲ —"` → `capped_up`, `"▼ —"` → `capped_down`. 시트 구성의 `Setup` 칸이 기다림 `true`이고 같으면 `setup_sheet`. A 갈래의 칸(`nonzero_pct` 등)은 XLSX에서 켜지 않는다.

---

### Task 3: `compare.xlsx` 맞대기 ① — 글자와 지표 시트 셋

**Files:**
- Create: `crates/verify/src/exports_compare_xlsx.rs`, `crates/verify/tests/exports_compare_xlsx_test.rs`
- Modify: `crates/verify/src/exports_compare.rs`(`Seen`의 칸·도우미 `pub(crate)`), `crates/verify/src/lib.rs`

이 task는 `Summary`·`Steps`·`Step stats` 세 시트의 여섯 묶음까지 만든다. 시트 구성·`Setup`·`Runs`·시각 가림은 Task 4, 파일 받기·`compare_export_items`·`branch_item`에 잇는 것은 Task 5다 — 그래서 이 task와 Task 4의 커밋 뒤에도 판의 줄은 조각 A 그대로다.

**Interfaces:**
- Consumes: Task 1의 것, `exports_compare::{Val, Change, Dir, summary_val, change, MAX_RUNS, SUMMARY_METRICS, STEP_METRICS, Seen}`와 Q3의 도우미(이 task에서 `pub(crate)`로 연다), `exports_xlsx::{cell_text, Row, sheet_rows, add_stray}`, `exports::{Bundle, Budget, Compared, CellCheck, export_item, no_rows_item, too_many_steps, REPORT_STEPS_TOO_MANY}`, `xlsx_read::{XBook, XSheet, XCell}`.
- Produces:
  ```rust
  // exports_compare_xlsx.rs
  pub const X_FILE_TAGS: [&str; MAX_RUNS] =
      ["비교 XLSX(기준 run 1)", "비교 XLSX(기준 run 2)", "비교 XLSX(기준 run 3)"];
  pub const BUNDLE_X_SHEETS: &str = "시트 구성";
  pub const BUNDLE_X_SUMMARY_VALUES: &str = "요약 시트의 run별 값";
  pub const BUNDLE_X_SUMMARY_CHANGES: &str = "요약 시트의 변화 글자";
  pub const BUNDLE_X_STEPS_VALUES: &str = "스텝 시트의 run별 값";
  pub const BUNDLE_X_STEPS_CHANGES: &str = "스텝 시트의 변화 글자";
  pub const BUNDLE_X_STATS_VALUES: &str = "스텝 통계 시트의 run별 값";
  pub const BUNDLE_X_STATS_CHANGES: &str = "스텝 통계 시트의 변화 글자";
  pub const BUNDLE_X_SETUP_VALUES: &str = "준비 스텝 시트의 run별 값";
  pub const BUNDLE_X_SETUP_CHANGES: &str = "준비 스텝 시트의 변화 글자";
  pub const BUNDLE_X_RUNS: &str = "run 목록 시트";
  pub const COMPARE_KNOWN_SHEETS: [&str; 6] =
      ["Summary", "Steps", "Step stats", "Setup", "Runs", "Insights"];

  /// 줄 이름: 「비교 XLSX(기준 run N) · <묶음>」. `base`는 0부터.
  pub fn xlsx_label(base: usize, name: &str) -> String;
  /// XLSX 값 칸이 기다리는 글자(`cell_text` 꼴). `Missing` → 「빈 칸」, `Num` → `format!("{v}")`, `Unreadable` → None.
  pub fn xlsx_value_text(v: Val) -> Option<String>;
  /// XLSX 변화 칸이 기다리는 글자(`cell_text` 꼴 — 글자 칸은 따옴표로 싼다). `Blank` → 「빈 칸」, `Unreadable` → None.
  pub fn xlsx_change_text(c: Change) -> Option<String>;
  /// 통합 문서 하나를 맞댄다. `reports`·`run_ids`는 만든 순서(길이 2..=MAX_RUNS, 같아야 한다).
  pub fn compare_compare_xlsx(book: &XBook, reports: &[Value], run_ids: &[String],
                              base: usize, keep_checks: bool) -> (Compared, Seen);

  // exports_compare.rs — Seen에 칸 다섯(모두 `merge`에 넣는다. `branch_item`은 Task 5에서 고친다):
  //   pub new_text: bool      — 「▲ 신규」 칸
  //   pub same_text: bool     — 「동일」 칸
  //   pub setup_sheet: bool   — 기다린 `Setup` 시트가 파일에 있음
  //   pub capped_up: bool     — 「▲ —」 칸
  //   pub capped_down: bool   — 「▼ —」 칸
  ```
- 이 task의 `compare_compare_xlsx`가 내는 줄: `Summary` 값·변화 → `Steps` 값·변화 → `Step stats` 값·변화(여섯 — 「맞대는 약속」의 순서에서 시트 구성·`Setup`·`Runs`를 뺀 것). 상수는 위 것을 모두 이 task에서 둔다(`BUNDLE_X_SHEETS`·`BUNDLE_X_SETUP_*`·`BUNDLE_X_RUNS`·`COMPARE_KNOWN_SHEETS`는 Task 4가 쓴다). `Seen`은 변화 칸의 넷(`new_text`·`same_text`·`capped_up`·`capped_down`)을 이 task에서 켠다. 시각 가림(`hide_times`)은 Task 4가 건다 — 이 task의 세 시트에는 시각 칸이 없다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_compare_xlsx_test.rs`. 리포트 픽스처는 `exports_compare_test.rs`의 run 셋 픽스처와 같은 값으로 이 파일에 따로 둔다: run 1 = 스텝 `a`·`b`, 건수 10·오류 0, `p95_us` 100000 / run 2 = 스텝 `a`·`b`, 오류 3 / 건수 10, `p95_us` 150000 / run 3 = 스텝 `a`만, 요약과 스텝 `a` 모두 건수 = 오류 수. 세 리포트 모두 `sample.default` = `passed`, `latency_basis.selected` = `body`, `run.status` = `completed`, `run.started_at` 1,700,000,000,000·`ended_at` 1,700,000,005,000, `max_us` < 60,000,000·`capped` 거짓. 도우미 `book(reports, run_ids, base) -> XBook`은 `names`를 `["Summary", "Steps", "Step stats", "Runs"]`로 채우고(Task 4가 시트 구성을 맞댈 때 이 테스트들이 그대로 통과해야 한다) **테스트 안에서 spec F11·F12를 손으로 옮겨** `XSheet::from_rows`로 일치하는 시트 넷(`Summary`·`Steps`·`Step stats`·`Runs`)을 만든다 — `xlsx_value_text`·`xlsx_change_text`를 부르지 않고 칸을 직접 적는다(run 둘짜리 = run 1·2, 셋짜리). 「잘림 픽스처」: run 둘짜리에서 run 2의 `summary.stats.max_us`만 60,000,000으로 바꾼 리포트와 그에 맞는 시트(`max_ms`의 run 2 값 `60000`, 변화 `▲ —`).

  글자 단위 테스트(spec R17 — 기대값은 손으로 계산한 것):

  | 테스트 | 입력 | 기대(`xlsx_change_text`, 따옴표 포함) |
  |---|---|---|
  | `text_pct_up` | `Pct(0.5)` | `"▲ +50.0%"` |
  | `text_pct_down` | `Pct((100.0 - 150.0) / 150.0)` | `"▼ -33.3%"` |
  | `text_pct_same` | `Pct(0.0)` | `"+0.0%"` |
  | `text_tiny_up` | `Pct(0.0001)` | `"▲ +0.0%"` |
  | `text_tiny_down` | `Pct(-0.0000001)` | `"▼ -0.0%"` |
  | `text_no_base` | `NoBase{grew: true}` / `NoBase{grew: false}` | `"▲ 신규"` / `"동일"` |
  | `text_capped` | `Capped(Up)` / `Capped(Down)` / `Capped(Flat)` | `"▲ —"` / `"▼ —"` / `"—"` |
  | `text_blank_and_unreadable` | `Blank` / `Unreadable` / `Pct(f64::MAX)` | `빈 칸` / None / None |
  | `value_texts` | `Missing` / `Num{v: 1234.567, ..}` / `Num{v: 0.3, ..}` / `Unreadable` | `빈 칸` / `1234.567` / `0.3` / None |

  맞대기 테스트(spec R18 — 줄은 라벨로 찾는다. 줄의 전체 순서 목록은 Task 4가 단언한다):

  | 테스트 | 바꾼 곳 | 기대 |
  |---|---|---|
  | `three_sheets_match` | 없음(run 둘, 기준 0) | 라벨 `비교 XLSX(기준 run 1) · 요약 시트의 run별 값`·`… · 요약 시트의 변화 글자`·`… · 스텝 시트의 run별 값`·`… · 스텝 시트의 변화 글자`·`… · 스텝 통계 시트의 run별 값`·`… · 스텝 통계 시트의 변화 글자`가 있고 모두 일치, 맞댄 칸 = 20·10·4·2·24·12 |
  | `base_in_middle_matches` | run 셋, 기준 1 | 모두 일치, 라벨이 `(기준 run 2)` |
  | `steps_sheet_header_has_no_base_mark` | `Steps` 머리글의 기준 run에 ` (base)`를 붙임 | 「스텝 시트의 run별 값」 불일치. 붙이지 않은 것은 일치 |
  | `value_off_by_one_us` | `Summary`의 run 2 `p95_ms` `150` → `150.001` | 「요약 시트의 run별 값」만 불일치(1칸) |
  | `change_arrow_only` | `"▲ +50.0%"` → `"▼ +50.0%"` | 「요약 시트의 변화 글자」만 불일치 |
  | `change_last_digit` | `"▲ +50.0%"` → `"▲ +50.1%"` | 불일치 |
  | `change_from_wrong_base` | run 셋·기준 0인 문서의 run 3 `rps` 변화를 run 2 기준으로 계산한 글자로 | 「요약 시트의 변화 글자」 불일치 |
  | `capped_expected_but_pct` | 잘림 픽스처의 `max_ms` `"▲ —"` → `"▲ +100.0%"` | 불일치. 바꾸지 않은 잘림 픽스처는 모두 일치이고 `Seen.capped_up` 참 |
  | `capped_down_seen` | 잘림 픽스처를 기준 1로 | 모두 일치, `max_ms` 변화 `"▼ —"`, `Seen.capped_down` 참 |
  | `blank_expected_but_text` | 값 없음 run(run 3)의 `p95_ms` 변화 칸(없어야 함)에 `"동일"` | 불일치 |
  | `number_cell_as_text` | `Summary`의 run 2 `p95_ms` 숫자 칸을 글자 `"150"`으로 | 「요약 시트의 run별 값」 불일치 |
  | `change_cell_as_number` | 변화 칸을 숫자 `0.5`로 | 「요약 시트의 변화 글자」 불일치 |
  | `one_sided_step_has_value` | run 셋 문서에서 run 3의 `Steps` `b` 빈 칸에 `1` | 「스텝 시트의 run별 값」 불일치 |
  | `step_stats_row_missing` | `Step stats`의 (`a`, `p95_ms`) 줄 지움 | 「스텝 통계 시트의 run별 값」 2칸 + 「… 변화 글자」 1칸 불일치 |
  | `step_stats_row_extra` | (`zz`, `p95_ms`) 줄 더함 | 「스텝 통계 시트의 run별 값」 1칸 불일치 |
  | `base_mark_on_wrong_run` | `Summary` 머리글의 ` (base)`를 run 2로 옮김 | 「요약 시트의 run별 값」 불일치(모르는 머리글 2 + 값 칸 20 = 22칸), 변화 글자 줄은 일치. 덧말 어디에도 run id 글자가 없다 |
  | `delta_header_for_base_is_extra` | `Summary` 머리글에 `Δ% <기준 id>` 더함 | 「요약 시트의 run별 값」 1칸 불일치 |
  | `no_steps_headers_only_match` | run 둘 픽스처의 두 리포트의 `steps`를 `[]`로, `Steps`·`Step stats`는 머리글 줄만 | 네 줄 모두 일치, 맞댄 칸 = `Steps` 값 3(run 둘: `step_id` + 2)·변화 1, `Step stats` 값 4·변화 1 |
  | `report_steps_not_array` | 리포트 하나의 `steps`를 글자로 | 스텝 쪽 네 줄이 같은 모양(덧말 `리포트에 steps가 없음`), 요약 두 줄은 일치 |
  | `stray_cells_are_mismatch` | `Summary` 시트의 `stray = 3` | 「요약 시트의 run별 값」 불일치(3칸) |
  | `seen_branches_xlsx` | 일치하는 run 셋 문서(기준 0) | `new_text` 참(`error_rate` 0 → 0.3), 나머지 B 칸과 A 칸은 거짓. run 1의 리포트를 두 번 쓴 run 둘 문서(run id는 서로 다르게, 기준 0)는 `same_text` 참 |
  | `seen_not_set_on_mismatch` | `"▲ 신규"` 칸을 `"동일"`로 | `new_text`·`same_text` 거짓 |
  | `report_without_summary` | 리포트 하나에서 `summary` 지움 | 요약 시트 두 줄이 불일치·값 NaN·`cells == Some(0)`·덧말 `리포트에 summary가 없음`. 스텝 쪽 네 줄은 일치 |
  | `bad_run_shape_is_one_line` | 리포트 하나·run id 둘 | 줄 하나 `비교 XLSX(기준 run 1) · run 구성이 맞지 않음`, 불일치 |

  맞댄 칸 수의 계산(run 둘, 기준 0): 요약 값 10 × 2 = 20 · 요약 변화 10 · 스텝 값 2 × 2 = 4 · 스텝 변화 2 · 스텝 통계 값 12 × 2 = 24 · 변화 12.

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_xlsx_test`. 기대: 컴파일 실패(모듈 없음).
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — 변화 칸을 맞대는 줄을 지워 `change_arrow_only`·`change_from_wrong_base`가 실패하는 것, `Steps` 시트에도 ` (base)`를 기다리게 바꿔 `three_sheets_match`가 실패하는 것을 보고 각각 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): compare.xlsx의 지표 시트 셋을 리포트와 맞댄다 (verify-export-compare B)`.

---

### Task 4: `compare.xlsx` 맞대기 ② — 시트 구성 · `Setup` · `Runs` · 시각 가림

**Files:**
- Modify: `crates/verify/src/exports_compare_xlsx.rs`, `crates/verify/src/exports_xlsx.rs`
- Test: `crates/verify/tests/exports_compare_xlsx_test.rs`

**Interfaces:**
- Consumes: Task 3의 것(픽스처·도우미 포함), Task 1의 `has_long_step_id`·`REASON_STEP_ID_TOO_LONG`, `exports_xlsx`의 Q4 도우미(이 task에서 `pub(crate)`로 연다).
- Produces:
  ```rust
  // exports_xlsx.rs
  pub(crate) fn masked_shown(file: Option<&XCell>, want: Option<&str>) -> (bool, String);
  /// 리포트 여럿의 시각 값으로 가릴 범위를 만든다(「맞대는 약속」의 가림).
  pub(crate) fn guard_ranges_of(reports: &[Value]) -> GuardRanges;   // GuardRanges·hide_times도 pub(crate)
  ```
- Task 3의 도우미 `book`이 손으로 적은 `Runs` 시트는 이 task에서 처음 맞대어진다 — 그 시트가 「맞대는 약속」과 다르면 도우미를 고친다(Task 3의 테스트 기대는 고치지 않는다).
- `compare_compare_xlsx`가 내는 줄이 「맞대는 약속」의 전체 순서가 된다: 시트 구성 → Task 3의 여섯 → (준비가 있으면) `Setup` 값·변화 → `Runs`. `Seen.setup_sheet`를 켠다. 모든 묶음에 `hide_times`를 건다. Task 3의 테스트는 고치지 않고 통과해야 한다(줄을 라벨로 찾으므로).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_compare_xlsx_test.rs`에 더한다. 도우미 `book`에 `Runs` 시트가 이미 있다(Task 3). 「준비 픽스처」를 더한다: 리포트 1에 `setup {ok: 8, failed: 2, steps: [{step_id: "s", p95_ms: 70000, errors: 1}]}`, 리포트 2에 `setup {ok: 4, failed: 1, steps: [{step_id: "s", p95_ms: 20, errors: 0}]}`, 리포트 3에 `setup` 없음, 리포트 1에 `basis.selected = steady`·`run.label = "첫 run"`과 그에 맞게 손으로 적은 `Setup` 시트·`Runs`의 `basis`·`label` 칸.

  | 테스트 | 바꾼 곳 | 기대 |
  |---|---|---|
  | `matching_book_all_match` | 없음(run 둘, 기준 0) | 줄 라벨이 순서대로 `비교 XLSX(기준 run 1) · 시트 구성`·`… · 요약 시트의 run별 값`·`… · 요약 시트의 변화 글자`·`… · 스텝 시트의 run별 값`·`… · 스텝 시트의 변화 글자`·`… · 스텝 통계 시트의 run별 값`·`… · 스텝 통계 시트의 변화 글자`·`… · run 목록 시트`, 모두 일치, 맞댄 칸 = 6·20·10·4·2·24·12·16 |
  | `runs_row_missing` | `Runs`의 run 2 줄 지움, `keep_checks` 참 | 「run 목록 시트」 불일치(8칸). 그 줄의 `started_at`·`ended_at` `CellCheck`는 `want`가 빈 글자다(`시각으로 보이는 값`도 아니다 — 가림에 기대지 않고 비워 둔 것을 본다) |
  | `runs_times_are_never_printed` | `Runs`의 run 1 `started_at`을 1,700,000,000,123으로, run 2 `count`를 1,700,000,000,000(ms 크기)으로, run 2 `status`를 숫자 칸 1,700,000,000(초 크기)으로, `keep_checks` 참 | 「run 목록 시트」 불일치. 모든 항목의 `details`와 모든 `CellCheck`의 `row`·`got`·`want`에 `1700000000`이 들어 있지 않다. `started_at` 칸의 덧말은 `리포트 값과의 차이 123ms` |
  | `label_blank_when_absent` | `Runs`의 run 1 `label` 칸에 `""`(빈 글자 칸) | 불일치. 준비 픽스처(리포트 1의 `label` = `첫 run`)는 그 칸이 `"첫 run"`일 때 일치 |
  | `setup_sheet_matches` | 준비 픽스처(run 셋, 기준 0) | 줄이 10개(시트 구성 … `준비 스텝 시트의 run별 값`·`… 변화 글자` … run 목록 시트), 모두 일치. `Setup`의 `s p95_ms` 줄: run 1 값 `60000`, run 2 값 `20`, run 2 변화 `"▼ —"`(기준 쪽만 잘림), run 3은 칸 없음. `Seen.setup_sheet` 참 |
  | `setup_sheet_missing` | 준비 픽스처에서 `Setup` 시트를 뺌 | 시트 구성 1칸 불일치 + `Setup` 두 줄 불일치(덧말 `Setup 시트: 파일에 없음`), `Seen.setup_sheet` 거짓 |
  | `unknown_sheet` | 시트 `Extra`를 `names`에 더함 | 시트 구성 1칸 불일치(덧말 `Extra: 모르는 시트`) |
  | `insights_presence_only` | 리포트 2에 `insights: [{}]`를 넣고 `names`에 `Insights` 더함 | 모두 일치. `names`에 더하지 않으면 시트 구성 불일치 |
  | `empty_book_is_all_mismatch` | `XBook::default()` | 죽지 않고 여덟 줄 모두 불일치 |
  | `notes_and_checks_have_no_run_id` | 값 하나를 틀리게 + `Runs`에 모르는 run id 줄 하나 더함, `keep_checks` 참 | 모든 항목의 `details`·`CellCheck`의 `row`·`column`·`got`·`want`에 세 run id가 들어 있지 않고 `run 2`가 들어 있다. 모든 `CellCheck.file`이 `비교 XLSX(기준 run 1)` |
  | `report_without_summary_runs_count` | 리포트 하나에서 `summary` 지움 | 「run 목록 시트」가 1칸 불일치(그 run의 `count`), 죽지 않는다 |
  | `long_setup_step_id_is_one_line` | 준비 픽스처의 준비 스텝 id를 257바이트로 | `Setup` 두 줄이 불일치·`cells == Some(0)`·덧말 `리포트의 스텝 id가 너무 김` |

  맞댄 칸 수의 계산(run 둘, 기준 0): 시트 구성 6 · run 목록 2 × 8 = 16(`run_id`·`label`·`status`·`started_at`·`ended_at`·`count`·`latency_sample`·`latency_basis` — 픽스처에 `latency_basis` 블록이 있고 `basis` 블록은 없다). `runs_row_missing`은 그 한 줄의 8칸이다.

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_xlsx_test`. 기대: 새 테스트 실패(그 줄이 없음).
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + clippy.
- [ ] **Step 5: 되돌려 확인** — `guard_ranges_of`에서 `run.*_at`을 더하는 줄을 지워 `runs_times_are_never_printed`가 실패하는 것(`count`·`status` 칸에 넣은 시각이 찍힌다), `Runs`의 시각 칸을 `cell_masked` 대신 `cell_shown`으로 바꿔 같은 테스트의 덧말 단언이 실패하는 것, 시트 구성의 「모르는 시트」 세기를 지워 `unknown_sheet`가 실패하는 것을 보고 각각 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): compare.xlsx의 시트 구성·준비·run 목록을 맞대고 시각을 가린다 (verify-export-compare B)`.

---

### Task 5: `compare.xlsx`를 받아 줄로 잇기

**Files:**
- Modify: `crates/verify/src/exports_compare.rs`, `crates/verify/src/exports.rs`, `crates/verify/src/driver.rs`
- Test: `crates/verify/tests/exports_compare_test.rs`, `crates/verify/tests/driver_test.rs`, `crates/controller/tests/measurement_truth_test.rs`(줄 이름 목록)

**Interfaces:**
- Consumes: Task 2의 `read_xlsx_sheets`·`COMPARE_READ_SHEETS`, Task 3·4의 `compare_compare_xlsx`·`xlsx_label`·`Seen`의 B 칸.
- Produces:
  ```rust
  // exports_compare.rs
  pub struct CompareFile { pub base: usize, pub csv: Result<Vec<u8>, String>, pub xlsx: Result<Vec<u8>, String> }
  // exports.rs
  /// `c`의 줄과 맞댄 칸을 `out`에 잇는다. 맞댄 칸은 모두 합쳐 `MAX_CASE_CHECKS`개까지, 넘친 수는 `dropped`에.
  pub(crate) fn absorb(out: &mut Compared, c: Compared);
  ```
- **`compare_export_items`**: 파일(기준)마다 CSV 줄, 이어서 XLSX 줄을 잇는다. XLSX: `f.xlsx`가 `Err(사유)`이거나 `read_xlsx_sheets(bytes, &COMPARE_READ_SHEETS)`가 실패하면 줄 하나 — 라벨 `xlsx_label(base, "파일을 읽지 못함")`, 불일치, 값 NaN, 덧말 = 사유(읽기 실패는 `exports::REASON_XLSX_UNREADABLE`·`REASON_XLSX_TOO_BIG`·`REASON_XLSX_TOO_MANY_CELLS`·`REASON_XLSX_TOO_MUCH_TEXT`). 맞댄 칸 잇기는 `exports::absorb`로(`exports::export_items`의 클로저도 이 함수로 바꾼다 — 동작은 같다). 「기다린 갈래」의 `Seen`은 CSV와 XLSX의 것을 합친다.
- **`branch_item`**의 갈래(이름): `cmp_change`에 `new_text`(「▲ 신규 칸」) · `cmp_steps`에 `same_text`(「동일 칸」) · `cmp_setup`에 `setup_sheet`(「Setup 시트」) · `cmp_over60`에 `capped_up`(「▲ — 칸」)·`capped_down`(「▼ — 칸」)을 더한다. 갈래 수는 4·2·3·3.
- **구동부**: `execute_compare`가 기준마다 `compare.csv`를 받은 바로 뒤에 같은 인자로 `GET /api/scenarios/{sid}/runs/compare.xlsx?run_ids=<id,…>&baseline=<id>`를 `get_bytes`로 받아 `CompareFile.xlsx`에 넣는다(`Err`는 그대로). 그 밖의 흐름·실패 글은 그대로다. `Fetched.files`의 주석을 「기준 run마다의 `compare.csv`·`compare.xlsx`」로.

- [ ] **Step 1: 실패하는 테스트를 쓴다.**

  `exports_compare_test.rs`: `CompareFile` 리터럴 세 곳(Q2)에 `xlsx: Err("HTTP 404".to_string())`를 채우고, 그 테스트들의 기대 줄에 `비교 XLSX(기준 run N) · 파일을 읽지 못함`(덧말 `HTTP 404`)이 그 기준의 CSV 줄 뒤에 온다. `branch_item_counts_missing`: `Seen::default()`에서 값 4·`details` 4줄, 값 0이 되려면 `new_text`도 참. 새 테스트 `unreadable_xlsx_one_line`: `csv`는 일치하는 바이트, `xlsx`는 `Ok(b"{\"error\":\"x\"}".to_vec())` → 그 기준에 CSV 다섯 줄(일치) + `비교 XLSX(기준 run 1) · 파일을 읽지 못함`(덧말 `XLSX를 열지 못함`). 새 테스트 `xlsx_rows_follow_csv_rows`: `xlsx`에 `rust_xlsxwriter`로 만든 일치하는 통합 문서(run 둘 픽스처의 값을 손으로 적는다)를 넣으면 그 기준의 줄이 CSV 다섯 → XLSX 여덟 순서이고 모두 일치이며, `case_id = "cmp_change"`의 「기다린 갈래」 덧말에 `▲ 신규 칸`이 「나오지 않음」으로 적히지 않는다.

  `driver_test.rs`: 대역 `CmpCfg`에 칸 하나를 더한다: `xlsx: Option<&'static [u8]>`(None이면 `/runs/compare.xlsx`에 404, Some이면 그 바이트 — 기본 None. `CmpCfg`가 `Copy`이므로(Q7) 테스트가 만든 바이트는 `Box::leak`으로 `'static`으로 만든다). `/runs/compare.xlsx`와 `/runs/compare.csv`는 서로 다른 갈래로 답한다.

  | 테스트 | 대역 | 기대 |
  |---|---|---|
  | `compare_case_fetches_xlsx_per_base` | 모두 정상(`--only cmp_steps`), `xlsx` = `rust_xlsxwriter`로 만든 시트 하나짜리 통합 문서 | 기록된 요청에 `compare.xlsx` 2번, 두 요청의 `run_ids`·`baseline`이 같은 기준의 `compare.csv` 요청과 같다. 요청 순서가 기준마다 csv → xlsx |
  | `compare_xlsx_404_is_one_line` | `xlsx` None | `Compared`, 기준마다 `비교 XLSX(기준 run N) · 파일을 읽지 못함` 한 줄(덧말 `HTTP 404`), 그 기준의 CSV 줄은 그대로 있다 |
  | `second_run_failed_fetches_no_xlsx` | 둘째 run `failed` | `compare.xlsx` 0번 |
  | `dump_exports_keeps_xlsx_checks` | `Bounds.dump_exports = true`, `xlsx` = 위 통합 문서 | `export_checks`에 `file`이 `비교 XLSX(기준 run `으로 시작하는 것이 있다 |

  **이미 있는 테스트**: 대역의 기본이 404이므로 비교 시험의 줄을 전부 세거나 나열하는 기존 단언에 XLSX 「파일을 읽지 못함」 줄이 기준마다 하나씩 는다(Global Constraints ②). `compare_file_404_is_one_line`의 「기준 run 1의 줄들은 그대로」는 CSV 줄을 가리키는 단언으로 둔다. 비교 파일 요청을 `stub.lines("GET /api/scenarios/")`·`stub.count("GET /api/scenarios/")`로 세는 기존 단언 둘(Q7)은 `compare.csv`가 든 줄만 세게 좁힌다(Global Constraints ⑥) — 좁힌 뒤의 값(2번·3번, 기준 순서)은 그대로다. `exports_compare_test.rs`의 `json_text_is_all_mismatch`는 「`비교 CSV`로 시작하는 줄 다섯이 모두 불일치이고 그 가운데 `파일을 읽지 못함`이 없다」로 좁힌다(⑦).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test exports_compare_test --test driver_test`. 기대: 컴파일 실패(`CompareFile`에 `xlsx` 칸 없음).
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + clippy + `cargo build --workspace --tests`.
- [ ] **Step 5: 되돌려 확인** — `compare_export_items`에서 XLSX의 `Seen`을 합치는 줄을 지워 `xlsx_rows_follow_csv_rows`가 실패하는 것을 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): compare.xlsx를 받아 리포트와 맞댄다 (verify-export-compare B)`. `crates/controller/tests/measurement_truth_test.rs`의 `cmp_change` 줄 이름 목록 단언은 이 커밋에서 Task 7 Step 1의 40개 목록으로 고친다(이 커밋의 게이트가 그 테스트를 돌린다). **그 테스트에서 XLSX 줄이 불일치면 목록·규칙을 고쳐 덮지 말고 멈춰** 그 줄의 `details`와 함께 보고한다.

---

### Task 6: 보고서의 최종 글

**Files:**
- Modify: `crates/verify/src/report.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces** — 바꾸는 글(spec §5, Q8). 글자 그대로:
1. `COMPARE_CONFIRMED`: `비교 화면에서 내려받은 CSV·XLSX의 run별 값과 변화율이 리포트의 값과 같았다.`
2. 풀이 글 「비교 내보내기」:
   > 같은 시나리오로 run을 둘이나 셋 만든 뒤 비교 화면의 CSV·XLSX 내보내기를 내려받아 맞댄다. run마다의 값은 그 run의 리포트 값과, 변화율은 검증 도구가 두 run의 리포트 값으로 따로 계산한 값과 글자 하나까지 같아야 한다. XLSX는 값 칸이 숫자인지, 변화 칸의 화살표·글자가 약속과 같은지까지 본다. 기준 run을 바꿔 가며 내려받으므로 같은 run 묶음에서 행이 기준마다 한 벌씩 나온다. 비교 파일은 run마다 기본 기준(유지 구간을 준 run은 유지 구간)과 기본 표본의 값을 담는다. 「기다린 갈래」 행은 그 시험이 확인하려던 경우(기준이 0인 지표, 값이 없는 칸, 한쪽 run에만 있는 스텝, 60초로 잘린 값 등)가 받은 파일에 실제로 있었는지를 세며, 값은 나오지 않은 경우의 수이다.
3. `export_phrase`:
   - (참, 참): `계단 내보내기·진단 내보내기(run 하나·비교)·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치, 비교 XLSX 변화 칸의 색, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)`
   - (거짓, 참): `run 하나의 CSV·XLSX·인쇄 숫자와 리포트 API의 일치, 비교 XLSX 변화 칸의 색`
   - (참, 거짓)·(거짓, 거짓): 그대로.
4. 표본 보고서(`VERIFY_SAMPLE_OUT`): 모두 일치인 비교 블록에 XLSX 줄(기준마다 8개)을 더하고, 긴 모양 블록에 `비교 XLSX(기준 run 3) · 스텝 통계 시트의 변화 글자` 줄(어긋난 칸 25개 — 덧말 20줄 + 「보이지 않은 나머지 5칸」, 64자 글자)을 더한다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `report_test.rs`: `COMPARE_DEF`를 위 2의 글로, 「확인된 것」 문장을 단언하는 곳을 위 1의 글로, `cannot_sentence_with_compare`를 위 3의 (참, 참) 글로(`비교 XLSX·계단`이 없고 `비교 XLSX 변화 칸의 색`이 있다), `compare_only_run_says_nothing_about_single_run_files`를 (거짓, 참) 글로 고친다. 새 테스트 `compare_xlsx_rows_render`: 비교 시험에 라벨 `비교 XLSX(기준 run 1) · 요약 시트의 변화 글자` 항목이 있으면 그 글자가 보고서의 그 시험 블록 안, 소제목 「내보낸 파일」 아래에 있다.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test report_test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` + clippy.
- [ ] **Step 5: 표본 보고서를 만들어 넘침을 잰다** — `VERIFY_SAMPLE_OUT=<스크래치패드 폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 만든 `report.html`을 Playwright로 열어 인쇄 폭 718px(`emulateMedia print`)과 화면 폭 1,280px에서 `document.documentElement.scrollWidth > clientWidth`인지, 표의 칸마다 `scrollWidth > clientWidth`인 것이 있는지를 잰다. 기대: 둘 다 0. 넘치면 CSS를 더하지 말고 멈춰 보고한다. 스크린샷을 눈으로 훑는다.
- [ ] **Step 6: 커밋** — `feat(verify): 보고서가 비교 XLSX까지 맞댔다고 적는다 (verify-export-compare B)`.

---

### Task 7: 실제 컨트롤러의 파일로 확인 (spec R19)

**Files:**
- Modify: `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: `handicap_verify::exports_compare_xlsx::{compare_compare_xlsx, xlsx_label, BUNDLE_X_*}`, `handicap_verify::xlsx_read::{read_xlsx_sheets, COMPARE_READ_SHEETS}`, `handicap_controller::export::comparison_to_xlsx`, `export_fixture()`(Q10).

- [ ] **Step 1: 테스트를 쓴다.**
  - `short_suite_matches_truth`의 `cmp_change` 줄 이름 목록(Task 5 Step 6에서 이미 넣었다 — 여기서는 확인만): 기준 run 1·2·3마다 CSV 다섯(지금 순서) 뒤에 `비교 XLSX(기준 run N) · 시트 구성`·`… · 요약 시트의 run별 값`·`… · 요약 시트의 변화 글자`·`… · 스텝 시트의 run별 값`·`… · 스텝 시트의 변화 글자`·`… · 스텝 통계 시트의 run별 값`·`… · 스텝 통계 시트의 변화 글자`·`… · run 목록 시트`, 끝에 `기다린 갈래` — 40개. 모두 일치, 「기다린 갈래」 값 0, 나머지는 `cells > 0`.
  - `real_comparison_to_xlsx_matches_verify`: `real_comparison_to_csv_matches_verify`와 같은 리포트 셋(ⓐ 잘림 ⓑ 잘리지 않음·`p95_us` 6,000 ⓒ ⓐ에서 `p95_us` 7,000 — ⓐ·ⓒ는 둘 다 잘림)에 더해 ⓑ의 `run.label`을 `"둘째"`로, ⓒ의 `setup`을 지운다(ⓐ·ⓑ의 준비 스텝 `p95_ms`는 70000 — 둘 다 잘림). 기준 0·1·2마다 `comparison_to_xlsx(&reports, base)`의 바이트를 `read_xlsx_sheets(.., &COMPARE_READ_SHEETS)` → `compare_compare_xlsx`(리포트는 `serde_json::to_value`)에 넣는다. 단언: `book.names == ["Summary","Steps","Step stats","Setup","Runs"]`, 줄 라벨이 순서대로 열 개(시트 구성 · 요약 값·변화 · 스텝 값·변화 · 스텝 통계 값·변화 · 준비 값·변화 · run 목록), 모두 일치. 기준 0의 `Summary` 시트에서 `max_ms` 줄의 변화 칸이 run 2 쪽 `▼ —`·run 3 쪽 `—`인 것을 통합 문서에서 직접 읽어 단언한다(둘 다 잘림 = `—`, spec R2). 이어 **기준 1(ⓑ가 기준)의 통합 문서**에 ⓑ의 JSON의 `summary.stats.p95_us`를 6,001로 바꿔 넣으면 `요약 시트의 run별 값`·`요약 시트의 변화 글자`가 불일치이고(ⓒ의 `p95_ms` 변화가 (7 − 6) / 6 → `▲ +16.7%`에서 (7 − 6.001) / 6.001 → `▲ +16.6%`로 갈린다. 기준 0의 문서로는 (6 − 5) / 5와 (6.001 − 5) / 5가 둘 다 `▲ +20.0%`라 변화 글자가 어긋나지 않는다), ⓐ의 JSON에서 `run.label`을 `"x"`로 넣으면 `run 목록 시트`만 불일치인 것을 본다.
- [ ] **Step 2: 돌린다** — `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --test measurement_truth_test`. 기대: 통과. **어느 줄이든 불일치이거나 「기다린 갈래」가 0이 아니면 테스트·규칙을 고쳐 덮지 말고 멈춰** 그 줄의 `details`와 함께 보고한다(spec R23).
- [ ] **Step 3: 되돌려 확인** — `crates/controller/src/export.rs`의 `delta_cell_text`에서 `Some(p) if p > 0.0 => format!("▲ {}", …)`의 `▲`를 `▼`로 Edit한 뒤 `real_comparison_to_xlsx_matches_verify`가 「변화 글자」 줄 불일치로 실패하는 것을 보고 Edit으로 되돌린다. `git diff --stat crates/controller/src`가 비었는지 확인한다.
- [ ] **Step 4: 커밋** — `test(verify): 실제 비교 XLSX로 맞대기를 확인한다 (verify-export-compare B)`.

---

### Task 8: 라이브 실측과 문서

**Files:**
- Modify: `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`

이 task는 orchestrator가 직접 한다(실측은 subagent에 맡기지 않는다).

- [ ] **Step 0(Task 1을 디스패치하기 전)**: `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth`가 찍는 걸린 초를 한 번 적어 둔다(조각 A 뒤 43.175초 — Q9).
- [ ] **Step 1: 전체 판 3번** — 릴리즈 빌드 뒤 `just verify-measurement`를 3번(첫 번째는 `--dump-exports`). 기대: 종료 코드 0, 모든 줄 일치, 비교 시험 넷의 「기다린 갈래」 값 0, 항목 1132개(이 plan의 계산 — 다르면 어느 시험의 줄 수가 다른지 적고, 계산이 틀린 것인지 줄이 빠진 것인지 가린 뒤 진행한다). 걸린 초를 적는다(앞 값 620초). 어느 줄이든 불일치면 멈춰 `--dump-exports` 결과와 함께 보고한다.
- [ ] **Step 2: 짧은 판 5번** — `just verify-measurement --suite short` 5번. 커밋 게이트의 `short_suite_matches_truth`를 다시 재어 Step 0과의 차이를 적는다.
- [ ] **Step 3: 덤프 열어 보기(US2)** — `exports-cmp_change.csv`에서 `비교 XLSX(기준 run 1)`의 `error_rate` 변화 칸 `"▲ 신규"`, `exports-cmp_steps.csv`에서 `"동일"`, `exports-cmp_over60.csv`에서 `"▲ —"`·`"▼ —"`, `exports-cmp_setup.csv`에서 `준비 스텝 시트` 줄과 `run 목록 시트`의 `basis` 칸(`"steady"`·`"whole"`)과 `started_at`·`ended_at` 칸(`같음`). 덤프 전체에 소수 자리가 아닌 10자리 이상 숫자 무리가 없는지 `grep -cE '(^|[^0-9.])[0-9]{10,}' <덤프 파일들>`로 본다(기대: 파일마다 0 — `rps`·`error_rate`의 긴 소수 자리는 앞이 `.`이나 숫자라 걸리지 않는다).
- [ ] **Step 4: 붙기 방식 한 번** — 워크트리의 릴리즈 컨트롤러를 따로 띄우고(포트 소유자 확인 — 루트 `CLAUDE.md`) `--only cmp_change --dump-exports`·`--only cmp_setup --dump-exports`. `raw.json`의 `run_ids` id마다 `grep -c`: `exports-cmp_*.csv` 0줄, `report.html` 1줄.
- [ ] **Step 5: 되돌려 확인(라이브, US3)** — Task 7 Step 3처럼 컨트롤러의 화살표를 틀리게 고쳐 릴리즈 빌드하고 `--suite short --only cmp_change`를 돌린다. 기대: XLSX의 「변화 글자」 줄 불일치·CSV 줄은 일치·종료 코드 1. Edit으로 되돌려 다시 빌드하고 `git diff --stat crates/controller/src`가 비었는지 확인한다. 커밋하지 않는다.
- [ ] **Step 6: 실제 전체 판 보고서의 넘침** — Step 1의 `report.html` 하나를 Task 6 Step 5와 같은 방법으로 잰다.
- [ ] **Step 7: 문서** — `docs/dev/measurement-verification.md` 7절 「비교 내보내기」 소절의 제목에서 「조각 A」를 떼고 XLSX를 더한다: 받는 주소 · 여는 시트 다섯과 묶음·줄 이름 · 변화 글자의 약속(표) · `Runs`의 시각 칸은 값을 적지 않는다 · 「기다린 갈래」의 B 갈래 · 실측(날짜·커밋·전체 판 3번과 짧은 판 5번의 항목 수·걸린 초·커밋 게이트 초). 「이 조각이 보지 않는 것」과 그 아래 목록에서 「비교 XLSX(조각 B)」를 지우고 「비교 XLSX 변화 칸의 색」·「run 32개 이상의 비교 XLSX(칸 번호 상한 64)」를 적는다. `crates/verify/CLAUDE.md`에 한 줄: 비교 XLSX는 `Steps` 시트만 머리글에 ` (base)`가 없다 · 변화 칸은 글자 칸이고 화살표까지 맞댄다 · `Runs`의 시각은 `cell_masked` · 여는 시트는 부르는 쪽이 넘긴다(`COMPARE_READ_SHEETS`) (verify-export-compare B).
- [ ] **Step 8: spec 상태 줄** — spec 머리의 「상태」를 조각 B 완료로 고친다(`finish-slice`에서 커밋 범위를 채운다).
- [ ] **Step 9: 커밋** — `docs: 비교 내보내기 조각 B 실측과 쓰는 법 (verify-export-compare B)`.

보안 리뷰(`security-reviewer`)는 `finish-slice` §0의 grep과 상관없이 돌린다(spec §7 — 대상이 준 XLSX에서 온 글자로 새 줄을 만들고, 여는 시트가 둘 는다. 볼 것: 칸 수·글자 상한이 `Step stats`·`Runs`에도 걸리는가, `Runs`의 시각이 어디에도 찍히지 않는가, run id 가림).

---

## Self-Review 기록

- spec 조각 B의 요구사항 ↔ task: R10(XLSX 묶음)·R11·R12·R13 → Task 3·4 · R14·R15(XLSX 글자·형) → Task 3·4 · R16 → Global Constraints(`deps_test`는 게이트에서 돈다) · R17(XLSX 글자) → Task 3의 글자 단위 테스트 · R18 → Task 3·4의 맞대기 테스트 · R19 → Task 7 · R21·R21a → Task 2 · R25의 B 갈래 → Task 3(`Seen`)·Task 5(`branch_item`)와 Task 7·8(실제 파일) · R4·R8의 XLSX 몫 → Task 5 · R20(덤프의 「파일」 칸) → Task 3(`X_FILE_TAGS`)·Task 5 `dump_exports_keeps_xlsx_checks` · R22 → Task 3의 가림 · R23 → Task 8 · §5 → Task 6 · §7·§8 → Task 8과 `finish-slice`.
- spec에 없는 것(이 plan이 더한다 — spec R13에 한 줄로 적었다): 스텝 id 256바이트 상한(roadmap §B121 (3)의 보안 리뷰 연기 항목, 「조각 B가 같은 열쇠를 쓰므로 그때」).
- roadmap §B121 (3)에서 이 plan이 맡은 것: 스텝 id 상한 · 같은 스텝 줄 둘의 묶음 · `step_index`의 죽은 갈래 · `Capped(Flat)` 테스트 틈(Task 1) · 남은 칸 세기 겹침(`absorb`, Task 5) · 새 코드는 새 모듈에(Task 3). 맡지 않은 것: `exports_compare.rs` 자체를 더 나누기, 「확인된 것」 앞머리 글의 자리, `Change::Unreadable`·값 없음 + 읽지 못함 조합 테스트, 비교 시험의 「돌리지 않음」 전용 테스트, `real_comparison_to_csv_matches_verify`의 「비어 있지 않음」 단언을 줄 이름 목록으로 바꾸기 — `finish-slice`에서 §B에 그대로 남긴다.
