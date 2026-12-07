# verify-export 조각 B 구현 계획 — XLSX 맞대기

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`가 시험마다 그 run의 `report.xlsx`를 받아 시트마다 리포트 JSON과 맞대고, 그 판정을 조각 A가 만든 「내보낸 파일」 줄·`raw.json`·`--dump-exports`에 더한다.

**Architecture:** 새 모듈 둘. `xlsx_read.rs`는 받은 바이트를 「풀린 크기 세기 → `calamine`으로 칸 하나씩 읽기」로 `XBook`(시트 이름 목록 + 시트별 칸 맵)으로 바꾼다. `exports_xlsx.rs`는 `XBook` + 리포트 JSON(+ 반대 기준 리포트 + 초 번호 틀) → 묶음 줄인 순수 함수 `compare_xlsx`다. 묶음을 세는 그릇(`Bundle`)·덧말 규칙·`CellCheck`는 조각 A의 `exports.rs` 것을 그대로 쓴다 — XLSX의 칸은 「형(숫자·글자·참거짓·빈 칸)까지 담은 글자」로 바꿔 넣어 글자가 같음 = 형과 값이 같음이 되게 한다. 구동부는 파일 하나에 CSV·XLSX를 함께 담아(`ExportFile`) 리포트를 `Arc`로 나눠 쓴다.

**Tech Stack:** Rust(edition 2024), `calamine` 0.26(workspace), `zip` 2(`default-features = false, features = ["deflate"]`), 테스트에만 `rust_xlsxwriter`(workspace). `handicap-*`·`hyper`·`hdrhistogram`·`csv` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-07-verify-export-design.md`(US 블록·R 번호의 원천). 이 plan은 §3.0의 조각 B — R5의 XLSX 묶음 여덟, R6, R7–R13·R13a의 XLSX 몫, R12a, R14, R14a, R19a, R20–R22, R23–R25의 XLSX 몫, R26, §5·§7·§8의 XLSX 몫. 앞 조각: plan `docs/superpowers/plans/2026-12-07-verify-export-a.md`, 판단 roadmap §B119.

REVIEW-GATE: APPROVED

## 이 plan이 정한 것 (spec이 맡겼거나 §B119가 이 plan으로 넘긴 것)

| # | 정한 것 | 까닭 |
|---|---|---|
| D1 | XLSX 칸 수 상한 `MAX_XLSX_CELLS` 4,000,000(읽는 시트의 칸 합). 넘으면 R4의 새 사유 「XLSX 칸이 너무 많음」. spec R4의 사유 목록에 이 글을 더한다(Task 6). | 풀린 크기 상한만으로는 칸 수가 묶이지 않는다 — 칸 하나의 XML `<c r="A1"><v>1</v></c>`은 22바이트라 256 MiB에 268,435,456 ÷ 22 = 12,201,611칸이 든다. D2의 `windows` 100,000줄이 만드는 `Windows` 시트는 머리 줄까지 100,001줄 × 9칸 = 900,009칸이므로 4,000,000은 맞는 파일이 닿지 않는 값이다. 값만 올리면 되는 상수이고 조각 A의 `MAX_CSV_CELLS`와 같은 자리다. |
| D2 | 리포트 쪽 상한: `windows` 100,000줄(`MAX_REPORT_WINDOWS`), `status_distribution` 열쇠·`if_breakdown` 분기 합·준비 스텝의 실패 종류(스텝별 `failure_kinds`를 더한 맵의 열쇠 수)는 `MAX_REPORT_STEPS`(10,000). 넘으면 그 묶음은 줄 없이 불일치 한 줄. | `crates/verify/CLAUDE.md` 「기다리는 줄은 리포트에서 오므로 리포트의 배열 길이에도 상한을 둔다」. 100,000줄은 10스텝 run 2시간 46분이다 — 값만 올리면 된다. |
| D3 | `--dump-exports`가 시험 하나에 남기는 맞댄 칸은 `MAX_CASE_CHECKS` 50,000개까지. 상한은 **쌓는 자리**(`Bundle`이 `CellCheck`를 만드는 곳)에 건다 — `compare_csv`·`compare_xlsx` 호출 하나가 50,000개를 넘겨 만들지 않고 넘는 칸은 수만 센다(`Compared::dropped`). `export_items`가 시험 전체를 다시 50,000개로 자르고 끝에 「보이지 않은 나머지」 줄 하나를 둔다. `MAX_REPORT_STEPS`는 10,000 그대로. | §B119 (2)가 넘긴 물음(나쁜 대상이 맞댄 칸을 수 GB 쌓게 한다). 상한을 스텝 수가 아니라 쌓이는 것 자체에 건다. 판정(어긋난 칸 수)은 그대로다. |
| D4 | `CellCheck`는 `pub fn CellCheck::new`로만 만든다(구조체에 비공개 칸 하나를 둬 크레이트 밖의 리터럴도 막는다). `new`가 `clip_text`를 건다. `exports_test.rs`의 `dumped_file_value`가 쓰던 리터럴은 `new` 호출로 바꾼다. | §B119 (2) 「조각 B에서 `CellCheck`를 만드는 길을 `clip_text`를 거치는 생성자 하나로 묶는다」. |
| D5 | `ExportFile`은 기준 하나에 CSV·XLSX를 함께 담고 리포트는 `Arc<Value>`. | §B119 (3) 리포트 복제. `steady`의 반대 기준 리포트도 같은 `Arc`를 가리킨다. |
| D6 | XLSX 읽기(풀린 크기 세기 포함)는 `catch_unwind`로 감싼다. 패닉은 「XLSX를 열지 못함」. 읽는 동안의 패닉은 터미널에 찍지 않는다(`main`이 다는 패닉 훅 — 기본 훅은 `~/.cargo/registry/…` 경로를 찍는다). | `calamine` 0.26.1은 공유 문자열 번호를 검사 없이 색인하고(`&strings[idx]`) 칸 자리를 검사 없는 곱셈·덧셈으로 계산한다(`grep -n 'strings\[idx\]' src/xlsx/cells_reader.rs`, `grep -n 'fn get_row_and_optional_column' -A 30 src/xlsx/mod.rs`). workspace에 `panic = "abort"`가 없다(`grep -n panic Cargo.toml` → 0줄). |
| D7 | 테스트의 XLSX 픽스처는 `rust_xlsxwriter`(dev-dependency)로 만든다. 맞대기 테스트는 파일 없이 `XBook`을 손으로 지어 쓴다. | 맞대기는 순수 함수다(R23). 쓰는 라이브러리는 읽기 테스트의 재료일 뿐이고, 실제 컨트롤러 파일과의 대조는 Task 6(R25)이 맡는다. |
| D8 | 「분기 시트」 묶음 줄은 분기가 하나라도 있을 때만, 「시트 구성」이 `Branches` 시트를 기다리는 것은 `if_breakdown` 배열이 비지 않을 때. | spec R5 표와 R6이 각각 그렇게 적었다. 배열은 있고 분기가 0개인 리포트에서 둘이 갈린다. |
| D9 | `calamine`에 넘기기 전에 바이트가 `PK\x03\x04`로 시작하는지 본다. 아니면 「XLSX를 열지 못함」. | `Xlsx::new`는 먼저 `check_for_password_protected`로 바이트를 CFB(옛 Office 그릇)로 읽어 본다(`grep -n 'check_for_password_protected' src/xlsx/mod.rs` → 912·1275행). CFB 머리의 길이 칸이 `Vec::with_capacity`로 바로 간다(`src/cfb.rs` 78–95행). zip은 앞에 붙은 바이트를 견디므로 「CFB 머리 + 맞는 zip」은 풀린 크기 검사를 지나 큰 할당으로 간다 — 할당 실패는 패닉이 아니라서 `catch_unwind`가 못 잡는다. |
| D10 | zip 항목 가운데 이름이 `xl/worksheets/`로 시작하지 않는 것(ASCII 대소문자를 가리지 않고 본다)은 항목 하나의 풀린 크기를 따로 16 MiB(`MAX_XLSX_PART`)까지만. 넘으면 「풀린 크기가 상한을 넘음」. | `calamine`은 `Xlsx::new`에서 공유 문자열(`grep -n '"xl/sharedStrings.xml"' src/xlsx/mod.rs` → 213행)·스타일·관계 파일·시트 목록을 통째로 메모리에 올린다 — 칸 수 상한이 걸리기 전이다. 항목은 이름을 대소문자 없이 찾는다(`grep -n 'eq_ignore_ascii_case' src/xlsx/mod.rs` → 1086행). 시트 XML만 칸 하나씩 흘려 읽으므로 시트가 아닌 항목 전부에 건다. 실측한 가장 큰 파일은 전체가 43,948바이트다. 값만 올리면 되는 상수. |
| D11 | 담는 글자 칸의 바이트 합은 64 MiB(`MAX_XLSX_TEXT`)까지. 넘으면 R4의 새 사유 「XLSX 글자가 너무 많음」(spec R4에 더한다, Task 6). 글자를 복제하기 **전에** 길이로 센다. | 공유 문자열을 가리키는 칸은 파일에서 20바이트 남짓이지만 읽으면 칸마다 그 글자의 복제가 된다 — 16 MiB 글자 하나를 256칸이 가리키면 4 GiB다(풀린 크기·칸 수·D10을 모두 지난다). 할당 실패는 `catch_unwind`가 못 잡는다. 값만 올리면 되는 상수. |

**풀린 크기 실측(spec R20이 이 plan에 맡긴 값, 2026-12-08):** 전체 판을 붙기 방식으로 한 번 돌린 run 19개의 `report.xlsx` 21개(`steady`는 기준 인자 없음·`?basis=whole`·`?basis=steady` 셋)를 받아 zip 항목을 모두 풀어 센 바이트 합은 21,717–43,948바이트이고 가장 큰 것은 `branch` 시험(파일 11,031바이트 → 풀린 크기 43,948바이트)이다. 상한 256 MiB(268,435,456바이트)는 그 6,108배다(268,435,456 ÷ 43,948 = 6,108.0…). 잰 법: 워크트리의 디버그 컨트롤러에 `handicap-verify --controller … --suite full`로 run을 만들고, `raw.json`의 `run_id`마다 `curl …/api/runs/<id>/report.xlsx`로 받아 Python `zipfile`로 `sum(len(z.read(name)))`. Task 7 Step 4가 릴리즈 바이너리로 다시 잰다.

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`, `just verify-measurement-deps`). `csv` 크레이트를 더하지 않는다.
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 허용 폭이 없다. 모든 칸은 정확히 같아야 한다. 숫자 칸은 비트까지 같아야 한다. 구현·실측에서 파일과 리포트가 어긋나면 **규칙을 느슨하게 하거나 그 칸을 빼서 덮지 말고 멈춰서** `--dump-exports` 결과와 함께 보고한다(spec R14·R27).
- 이미 있는 줄(조각 A의 CSV 줄 포함)의 라벨·판정·순서는 바뀌지 않는다. XLSX 줄은 같은 기준의 CSV 줄 **뒤**에 붙는다. 기존 테스트에서 허용하는 변화는 여섯뿐이다: ① `ExportFile` 리터럴·`export_items` 호출의 새 칸·새 인자 ② `exports_test.rs`의 `export_items_*`·`exports_csv_*` 테스트가 XLSX 줄을 걸러 내고 보게 하는 것(Task 4에 적은 도우미) ③ `measurement_truth_test.rs`의 「내보낸 파일」 줄 이름 목록 ④ `report_test.rs`의 `export_texts`가 통째로 단언하는 보고서 글 셋(Task 5에 적은 글로) ⑤ `exports_test.rs`의 `dumped_file_value`가 `CellCheck` 리터럴 대신 `CellCheck::new("csv", "", "b", "r", "c", got, "", false)`를 부르는 것(Task 2) ⑥ `exports_test.rs`의 `report_steps_at_the_cap_are_compared` 마지막 줄 `assert_eq!(out.checks.len() as u64, cells);`를 `assert_eq!((out.checks.len(), out.dropped), (MAX_CASE_CHECKS, 60_011));`로 바꾸는 것(Task 2 — 기다린 칸 110,011 − 50,000 = 60,011. 판정·`cells` 단언은 그대로). 그 밖의 기대값을 고쳐야 하면 멈춰 보고한다.
- 보고서·`raw.json`·`exports-*.csv`·터미널에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다(R19a). 파일에서 온 글자는 `CellCheck::new`·`clip_text`를 거쳐서만 적는다. 받은 파일 자체는 저장하지 않는다. `calamine`·`zip`의 오류 글자는 싣지 않는다.
- 대상이 준 줄 수만큼 보고서 줄을 만들지 않는다 — 묶음마다 한 줄, 어긋난 칸은 `EXTRA_ROWS`(20)개까지.
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」·「돌리지 않음」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이.
- 새 CSS 규칙을 더하지 않는다. 필요해지면 멈춰 보고한다(spec 머리 — 목업부터).

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-export-b`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 코드는 Edit 도구로 고친다(python으로 고치지 않는다).
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. 대상이 XLSX 대신 **다른 것을 돌려줄 때**(JSON 글자, 빈 본문, zip이지만 XLSX가 아닌 것, 적힌 크기는 작고 풀면 256 MiB를 넘는 zip, 읽다가 `calamine`이 패닉하는 XML) 죽지 않고 메모리를 잡지 않으며 「XLSX · 파일을 읽지 못함」 한 줄이 나고 같은 시험의 CSV 줄·다른 줄은 그대로다(Task 1 `read_*`, Task 4 `xlsx_unreadable_keeps_csv_rows`).
2. **숫자가 같아 보이는데 형이 다를 때** — 건수 칸에 글자 `"20"`이 들어 있거나 `capped` 칸에 글자 `"true"`가 들어 있으면 불일치다(Task 2 `number_as_text_is_mismatch`·`bool_as_text_is_mismatch`).
3. **통과한 요청이 하나도 없는 초·스텝**에서 칸이 비어 있는 것이 옳고, 차 있으면 불일치다. 반대도 불일치다. 빈 글자여야 할 자리(`validity_reason_kinds`·`status_counts`)에 칸이 있으면 불일치다(Task 2 `summary_blank_*`·`reason_kinds_cell_present`, Task 3 `windows_blank_*`·`status_counts_cell_present`).
4. **아주 먼 자리의 칸 하나**(마지막 줄·마지막 칸)나 수백만 칸이 든 시트가 메모리를 잡지 않고 불일치·읽지 못함으로 끝난다(Task 1 `read_far_cell_is_stray`·`read_too_many_cells`, Task 3 `stray_cells_are_mismatch`).
5. `Windows` 시트의 초와 유지 구간의 두 끝이 **어긋났을 때도** 보고서·`raw.json`·덤프에 UNIX 시각이 찍히지 않는다 — 초는 번호로, 두 끝은 「리포트 값과의 차이 nms」·「다름」으로만(Task 3 `windows_labels_use_second_numbers`·`windows_out_of_span_has_no_number`, Task 2 `basis_window_values_are_masked`).

## 파일 구조

```
crates/verify/Cargo.toml              calamine, zip (dependencies) · rust_xlsxwriter (dev-dependencies)
crates/verify/src/xlsx_read.rs        (새 파일) XCell·XSheet·XBook·XlsxError·inflated_size·read_xlsx·패닉 훅
crates/verify/src/main.rs             install_quiet_panic_hook() 한 줄
crates/verify/src/exports_xlsx.rs     (새 파일) compare_xlsx와 묶음 여덟, over60 줄 둘
crates/verify/src/exports.rs          Bundle에 파일 종류, CellCheck::new, ExportFile 모양, export_items, MAX_CASE_CHECKS
crates/verify/src/compare.rs          SecondFrame · second_frame (STRAY_SECS 범위)
crates/verify/src/driver.rs           report.xlsx 받기, 반대 기준 리포트, 초 번호 틀 넘기기
crates/verify/src/report.rs           보고서 글 셋
crates/verify/src/lib.rs              pub mod exports_xlsx; pub mod xlsx_read;
crates/verify/tests/xlsx_read_test.rs     (새 파일) Task 1
crates/verify/tests/exports_xlsx_test.rs  (새 파일) Task 2·3
crates/verify/tests/exports_test.rs · compare_test.rs · report_test.rs
crates/controller/tests/measurement_truth_test.rs   짧은 판의 XLSX 줄, 실제 report_to_xlsx → 검증 도구
docs/dev/measurement-verification.md · crates/verify/CLAUDE.md · docs/superpowers/specs/2026-12-07-verify-export-design.md
```

## 공유 정본 1 — 칸을 글자로 바꾸는 약속 (Task 2·3·4·5가 그대로 쓴다)

`exports_xlsx.rs`의 `pub fn cell_text(c: Option<&XCell>) -> String`:

| 칸 | 글자 |
|---|---|
| 없음(빈 칸) | `빈 칸` |
| `XCell::Num(v)` | `format!("{v}")` — `20`, `2.5`, `7.001`, `60000` |
| `XCell::Bool(b)` | `true` · `false` |
| `XCell::Text(s)` | `"` + s + `"` — `"ok"`, `"20"` |
| `XCell::Other` | `읽지 못한 칸` |

리포트에서 기다리는 값도 같은 글자로 만든다(정수 `n` → `format!("{}", n as f64)`, µs 정수 `u`의 ms → `format!("{}", u as f64 / 1000.0)`, 빈 칸을 기다리면 `빈 칸`). Rust의 `f64` 표시는 다시 읽으면 같은 비트가 나오는 가장 짧은 글자이므로 글자가 같음 = 비트가 같음이다. 리포트 값을 읽지 못했으면(정수가 아님 · 2^53 초과 · 유한하지 않음) 기다리는 글자가 없고 그 칸은 어떤 파일 값과도 같지 않다.

**`cell_text`는 값 칸에만 쓴다.** 줄의 열쇠와 머리글은 형을 본 채로 꺼낸다 — `Text(s)`면 `s` 그대로가 열쇠·머리글이고, 그 밖의 칸은 열쇠·머리글이 될 수 없다(`Num(200)`은 열쇠 `200`이 아니다). 그래서 조각 A의 `run_table`·`analyze_header`(글자 줄을 받는다)는 XLSX에 쓰지 않고, `exports_xlsx.rs`가 같은 세는 법·같은 덧말 글을 내는 제 표 읽기를 둔다. `Bundle`·`ExpRow`·`ExpCell`·`report_missing`은 그대로 쓴다.

**빈 칸과 없는 칸은 다르다.** 머리글에 그 이름의 칸이 있는데 그 줄의 그 자리에 칸이 없으면 파일 값은 `빈 칸`이다(기다린 것이 `빈 칸`이면 같다). 머리글에 그 이름이 아예 없으면 파일 값이 없는 것이고, 조각 A처럼 그 줄의 그 칸은 무엇을 기다리든 어긋난다(`Bundle::cell`의 `got = None`).

줄의 이름: `Text` 열쇠는 따옴표 없이 적는다(`ghost: 리포트에 없는 줄`). 열쇠 자리가 `Text`가 아닌 줄과 「모르는 줄」은 그 칸의 `cell_text`를 적는다(`5: 리포트에 없는 줄`, `모르는 줄: "failure_kind"`).

덧말 한 줄: `"{줄의 열쇠} · {칸 이름}: 파일 {파일 글자}, 리포트 {기다린 글자}"`. 이름·값 줄뿐인 시트(`Summary`·`Other basis`의 앞부분·`Setup`의 앞 세 줄)의 칸 이름은 `값`이다. 줄의 열쇠는 따옴표 없이 적는다.

## 공유 정본 2 — 테스트가 쓰는 맞는 한 벌 (Task 2·3·4·5가 그대로 쓴다, byte-exact)

`crates/verify/tests/exports_xlsx_test.rs` 머리에 둔다.

```rust
use handicap_verify::compare::{Item, SecondFrame, Verdict};
use handicap_verify::exports::SECTION_EXPORTS;
use handicap_verify::exports_xlsx::compare_xlsx;
use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
use serde_json::{Value, json};

type C = Option<XCell>;
fn t(s: &str) -> C { Some(XCell::Text(s.to_string())) }
fn n(v: f64) -> C { Some(XCell::Num(v)) }
fn b(v: bool) -> C { Some(XCell::Bool(v)) }
const E: C = None;

const S11: &str = "01HX0000000000000000000011";
const S12: &str = "01HX0000000000000000000012";
const S21: &str = "01HX0000000000000000000021";
const S31: &str = "01HX0000000000000000000031";
const T0: i64 = 1_700_000_000;

fn stats() -> Value {
    json!({
        "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
        "p95_us": 5000, "p99_us": 6000, "max_us": 7001, "stdev_us": 1234, "capped": false
    })
}

/// run 전체 기준 리포트.
fn report() -> Value {
    json!({
        "summary": { "count": 30, "errors": 13, "rps": 10.5, "duration_seconds": 3, "stats": stats() },
        "steps": [
            { "step_id": S11, "count": 20, "error_count": 3, "stats": stats() },
            { "step_id": S12, "count": 10, "error_count": 10, "stats": stats() }
        ],
        "windows": [
            { "ts_second": T0, "step_id": S11, "count": 20, "error_count": 3,
              "p50_ms": 2, "p95_ms": 5, "p99_ms": 70000, "mean_us": 2500, "capped": false },
            { "ts_second": T0, "step_id": S12, "count": 10, "error_count": 10,
              "p50_ms": 0, "p95_ms": 0, "p99_ms": 0 },
            { "ts_second": T0 + 1, "step_id": S11, "count": 5, "error_count": 0,
              "p50_ms": 1, "p95_ms": 2, "p99_ms": 3, "capped": true }
        ],
        "status_distribution": { "200": 17, "500": 13 },
        "if_breakdown": [
            { "step_id": S31, "branches": [ { "branch": "then", "count": 4 }, { "branch": "none", "count": 1 } ] }
        ],
        "insights": [],
        "validity": { "level": "ok", "reasons": [] },
        "basis": {
            "selected": "whole", "default": "steady", "state": "measured",
            "config": { "ramp_seconds": 1, "hold_seconds": 2, "discard_seconds": 0 },
            "window": { "start_ms": 1_700_000_001_000_i64, "end_ms": 1_700_000_003_000_i64, "measured_seconds": 2 }
        },
        "sample": { "selected": "passed", "default": "passed", "split": true },
        "latency_basis": { "selected": "body" },
        "setup": {
            "ok": 5, "failed": 1, "interrupted": 0,
            "steps": [{
                "step_id": S21, "count": 6, "errors": 1,
                "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                "status_counts": { "0": 1, "200": 5 }, "failure_kinds": { "timeout": 1 }
            }]
        }
    })
}

/// 유지 구간 기준 리포트(반대 기준).
fn other() -> Value {
    json!({
        "summary": { "count": 12, "errors": 2, "rps": 6.0, "duration_seconds": 2, "stats": stats() },
        "steps": [
            { "step_id": S11, "count": 8, "error_count": 1, "stats": stats() },
            { "step_id": S12, "count": 4, "error_count": 1, "stats": stats() }
        ],
        "basis": { "selected": "steady" },
        "sample": { "selected": "passed", "default": "passed", "split": true }
    })
}

fn frame() -> SecondFrame {
    SecondFrame { base: T0, span: (T0 - 60)..=(T0 + 61) }
}

const STEP_HEAD: [&str; 12] = [
    "step_id", "count", "error_count", "min_ms", "mean_ms", "p50_ms", "p90_ms",
    "p95_ms", "p99_ms", "max_ms", "stdev_ms", "capped",
];
fn head(names: &[&str]) -> Vec<C> { names.iter().map(|s| t(s)).collect() }
/// 스텝 표의 통계 아홉 칸(min, mean, p50, p90, p95, p99, max, stdev, capped).
fn stat_cells() -> Vec<C> {
    vec![n(1.0), n(2.5), n(2.0), n(4.0), n(5.0), n(6.0), n(7001.0 / 1000.0), n(1234.0 / 1000.0), b(false)]
}
fn step_row(id: &str, count: f64, errors: f64, filled: bool) -> Vec<C> {
    let mut r = vec![t(id), n(count), n(errors)];
    if filled { r.extend(stat_cells()); }
    r
}
/// 요약 숫자 13줄(count … capped)의 값 — Summary·Other basis가 같은 순서로 쓴다.
fn summary_rows(count: f64, errors: f64, rps: f64, dur: f64) -> Vec<Vec<C>> {
    vec![
        vec![t("count"), n(count)], vec![t("errors"), n(errors)], vec![t("rps"), n(rps)],
        vec![t("duration_seconds"), n(dur)],
        vec![t("p50_ms"), n(2.0)], vec![t("p90_ms"), n(4.0)], vec![t("p95_ms"), n(5.0)],
        vec![t("p99_ms"), n(6.0)], vec![t("mean_ms"), n(2.5)], vec![t("min_ms"), n(1.0)],
        vec![t("max_ms"), n(7001.0 / 1000.0)], vec![t("stdev_ms"), n(1234.0 / 1000.0)],
        vec![t("capped"), b(false)],
    ]
}

fn book() -> XBook {
    let mut summary = summary_rows(30.0, 13.0, 10.5, 3.0);          // 줄 0–12
    summary.extend(vec![
        vec![t("validity_level"), t("ok")],                         // 13
        vec![t("validity_reason_kinds")],                           // 14 (이름만)
        vec![t("basis"), t("whole")],                               // 15
        vec![t("basis_default"), t("steady")],                      // 16
        vec![t("basis_state"), t("measured")],                      // 17
        vec![t("basis_ramp_seconds"), n(1.0)],                      // 18
        vec![t("basis_discard_seconds"), n(0.0)],                   // 19
        vec![t("basis_window_start_ms"), n(1_700_000_001_000.0)],   // 20
        vec![t("basis_window_end_ms"), n(1_700_000_003_000.0)],     // 21
        vec![t("basis_measured_seconds"), n(2.0)],                  // 22
        vec![t("latency_sample"), t("passed")],                     // 23
        vec![t("latency_basis"), t("body")],                        // 24
    ]);
    let steps = vec![
        head(&STEP_HEAD),
        step_row(S11, 20.0, 3.0, true),
        step_row(S12, 10.0, 10.0, false),
        step_row("*", 30.0, 13.0, true),
    ];
    let setup = vec![
        vec![t("setup_ok"), n(5.0)], vec![t("setup_failed"), n(1.0)], vec![t("setup_interrupted"), n(0.0)],
        vec![],
        head(&["step_id", "name", "count", "error_count", "p50_ms", "p95_ms", "max_ms", "status_counts", "capped"]),
        vec![t(S21), t("로그인"), n(6.0), n(1.0), n(12.0), n(60000.0), n(60000.0), t("0: 1, 200: 5"), b(true)],
        vec![],
        vec![t("failure_kind"), t("count")],
        vec![t("timeout"), n(1.0)],
    ];
    let windows = vec![
        head(&["ts_second", "step_id", "count", "error_count", "p50_ms", "p95_ms", "p99_ms", "mean_ms", "capped"]),
        vec![n(T0 as f64), t(S11), n(20.0), n(3.0), n(2.0), n(5.0), n(60000.0), n(2.5), b(true)],
        vec![n(T0 as f64), t(S12), n(10.0), n(10.0)],
        vec![n((T0 + 1) as f64), t(S11), n(5.0), n(0.0), n(1.0), n(2.0), n(3.0), E, b(true)],
    ];
    let status = vec![head(&["status", "count"]), vec![t("200"), n(17.0)], vec![t("500"), n(13.0)]];
    let branches = vec![
        head(&["step_id", "branch", "count"]),
        vec![t(S31), t("then"), n(4.0)],
        vec![t(S31), t("none"), n(1.0)],
    ];
    let mut other_basis = vec![vec![t("basis"), t("steady")]];      // 줄 0
    other_basis.extend(summary_rows(12.0, 2.0, 6.0, 2.0));          // 줄 1–13
    other_basis.extend(vec![
        vec![],                                                     // 14
        head(&STEP_HEAD),                                           // 15
        step_row(S11, 8.0, 1.0, true),                              // 16
        step_row(S12, 4.0, 1.0, true),                              // 17
        step_row("*", 12.0, 2.0, true),                             // 18
    ]);
    let sheets = [
        ("Summary", summary), ("Steps", steps), ("Setup", setup), ("Windows", windows),
        ("Status", status), ("Branches", branches), ("Other basis", other_basis),
    ];
    XBook {
        names: sheets.iter().map(|(name, _)| name.to_string()).collect(),
        sheets: sheets.into_iter().map(|(name, rows)| (name.to_string(), XSheet::from_rows(rows))).collect(),
    }
}

fn run(book: &XBook, report: &Value) -> Vec<Item> {
    compare_xlsx(book, report, Some(&other()), Some(&frame()), "", false, false).items
}
fn bundle<'a>(items: &'a [Item], name: &str) -> &'a Item {
    let label = format!("XLSX · {name}");
    items.iter().find(|i| i.label == label).unwrap_or_else(|| panic!("줄 없음: {label}"))
}
/// 칸 하나를 바꾼 책. `cell`이 None이면 그 칸을 지운다.
fn with(sheet: &str, pos: (u32, u32), cell: C) -> XBook {
    let mut bk = book();
    let s = bk.sheets.get_mut(sheet).unwrap();
    match cell {
        Some(c) => { s.cells.insert(pos, c); }
        None => { assert!(s.cells.remove(&pos).is_some(), "지울 칸이 없다: {sheet} {pos:?}"); }
    }
    bk
}
/// 한 줄(그 줄의 모든 칸)을 지운 책.
fn without_row(sheet: &str, row: u32) -> XBook {
    let mut bk = book();
    let s = bk.sheets.get_mut(sheet).unwrap();
    let before = s.cells.len();
    s.cells.retain(|&(r, _), _| r != row);
    assert!(s.cells.len() < before, "지울 줄이 없다: {sheet} {row}");
    bk
}
/// 묶음 하나의 (어긋난 칸 수, 덧말)을 본다.
fn bad(bk: &XBook, rep: &Value, name: &str) -> (f64, Vec<String>) {
    let items = run(bk, rep);
    let i = bundle(&items, name);
    if i.measured > 0.0 { assert_eq!(i.verdict, Verdict::Mismatch); }
    (i.measured, i.details.clone())
}
```

이 한 벌의 묶음별 맞댄 칸 수: 「시트 구성」 9 · 「요약 시트」 25 · 「스텝 시트」 33 · 「준비 스텝 시트」 11 · 「초별 값 시트」 21 · 「상태 코드 시트」 2 · 「분기 시트」 2 · 「다른 기준 시트」 47.

- 요약 25 = 숫자 13줄 + `validity_level`·`validity_reason_kinds` 2 + 기준 5 + 구간 3 + `latency_sample`·`latency_basis` 2.
- 준비 스텝 11 = 앞 세 줄 3 + 스텝 줄 7(`count`·`error_count`·`p50_ms`·`p95_ms`·`max_ms`·`status_counts`·`capped`) + 실패 종류 1.
- 초별 값 21 = 줄 셋 × 7(`count`·`error_count`·`p50_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`capped`).
- 다른 기준 47 = 기준 이름 1 + 숫자 13줄 + 스텝 표 33.

---

### Task 1: XLSX를 칸으로 읽기

**Files:**
- Create: `crates/verify/tests/xlsx_read_test.rs`
- Create: `crates/verify/src/xlsx_read.rs`
- Modify: `crates/verify/Cargo.toml`, `crates/verify/src/lib.rs`(`pub mod xlsx_read;`), `crates/verify/src/main.rs`(`install_quiet_panic_hook()` 한 줄)

**Interfaces:**
- Produces(`xlsx_read.rs`):
  - `#[derive(Debug, Clone, PartialEq)] pub enum XCell { Num(f64), Text(String), Bool(bool), Other }` — `Num`은 늘 유한하다.
  - `#[derive(Debug, Clone, Default, PartialEq)] pub struct XSheet { pub cells: BTreeMap<(u32, u32), XCell>, pub stray: u64 }` — 열쇠는 0부터 센 (줄, 칸). `stray` = 담지 않은 칸 수(자리가 범위 밖이거나 같은 자리에 둘째로 온 칸).
  - `impl XSheet { pub fn from_rows(rows: Vec<Vec<Option<XCell>>>) -> XSheet }` — `rows[r][c]`가 `Some`이면 `(r, c)`에 넣는다. `stray`는 0.
  - `#[derive(Debug, Clone, Default, PartialEq)] pub struct XBook { pub names: Vec<String>, pub sheets: BTreeMap<String, XSheet> }` — `names`는 파일의 시트 이름 전부(순서대로, 같은 이름이 둘이면 둘 다). `sheets`는 `READ_SHEETS`에 든 이름 가운데 파일에 있는 것만.
  - `pub const READ_SHEETS: [&str; 7] = ["Summary", "Steps", "Setup", "Windows", "Status", "Branches", "Other basis"];`
  - `pub const MAX_INFLATED: u64 = 256 * 1024 * 1024;` · `pub const MAX_XLSX_PART: u64 = 16 * 1024 * 1024;` · `pub const MAX_XLSX_TEXT: usize = 64 * 1024 * 1024;` · `pub const MAX_XLSX_CELLS: usize = 4_000_000;` · `pub const MAX_ROWS: u32 = 1_048_576;` · `pub const MAX_COLS: u32 = 64;`
  - `#[derive(Debug, PartialEq, Eq, Clone, Copy)] pub enum XlsxError { Unreadable, TooBig, TooManyCells, TooMuchText }`
  - `pub fn inflated_size(bytes: &[u8], cap: u64) -> Result<u64, XlsxError>` — zip의 항목을 하나씩 **실제로 풀어** 바이트를 센다. 항목마다 「남은 상한」`.saturating_add(1)`바이트까지만 읽고(`Read::take`), 합이 `cap`을 넘으면 `TooBig`. 이름을 ASCII 소문자로 바꿨을 때 `xl/worksheets/`로 시작하지 않는 항목은 `min(남은 상한, part_cap).saturating_add(1)`바이트까지만 읽고 그 항목이 `part_cap`을 넘으면 `TooBig`(D10). zip으로 열 수 없거나 항목을 읽다 오류가 나면 `Unreadable`. 항목의 적힌 크기(`size()`)는 읽지 않는다. `inflated_size(bytes, cap)`은 `part_cap = MAX_XLSX_PART`로 `pub fn inflated_size_capped(bytes: &[u8], cap: u64, part_cap: u64) -> Result<u64, XlsxError>`를 부른다.
  - `pub fn read_xlsx(bytes: &[u8]) -> Result<XBook, XlsxError>` — `read_xlsx_capped(bytes, MAX_INFLATED, MAX_XLSX_CELLS, MAX_XLSX_TEXT)`.
  - `pub fn read_xlsx_capped(bytes: &[u8], inflated_cap: u64, cell_cap: usize, text_cap: usize) -> Result<XBook, XlsxError>` — ⓪ `bytes`가 `PK\x03\x04`로 시작하지 않으면 `Unreadable`(D9) ① `inflated_size(bytes, inflated_cap)?` ② `calamine::Xlsx::new(Cursor::new(bytes))` ③ `names = sheet_names()` ④ `READ_SHEETS`의 이름마다(파일에 있을 때) `worksheet_cells_reader(name)`의 `next_cell()`만 불러 칸을 담는다. `worksheet_range`·`next_formula`는 부르지 않는다. 담은 칸 수 합이 `cell_cap`을 넘는 순간 `TooManyCells`. 글자 칸(`String`·`SharedString`)은 `String`으로 복제하기 전에 그 길이(바이트)를 합에 더하고(`saturating_add`), 합이 `text_cap`을 넘으면 복제하지 않고 `TooMuchText`(D11). `calamine`의 어떤 오류도 `Unreadable`. ①–④ 전체를 `std::panic::catch_unwind(AssertUnwindSafe(..))`로 감싸 패닉도 `Unreadable`. 감싼 동안 스레드-로컬 표시 `READING`을 참으로 두고 끝나면(패닉이어도) 거짓으로 되돌린다.
  - `pub fn is_reading() -> bool`(이 스레드의 `READING`) · `pub fn install_quiet_panic_hook()` — 지금의 패닉 훅을 `take_hook`으로 받아 「`is_reading()`이면 아무것도 찍지 않고, 아니면 받아 둔 훅을 부르는」 훅을 단다. `main.rs`의 `main` 첫 줄에서 한 번 부른다(테스트는 부르지 않는다).
- 칸 바꾸기(`calamine::DataRef` → `XCell`): `Float(v)` → 유한하면 `Num(v)`, 아니면 `Other` · `Int(i)` → `i.unsigned_abs() <= 1 << 53`이면 `Num(i as f64)`, 아니면 `Other` · `String(s)`·`SharedString(s)` → `Text` · `Bool(b)` → `Bool` · `Empty` → 담지 않는다(칸 수·`stray`에도 세지 않는다) · 그 밖(`DateTime`·`DateTimeIso`·`DurationIso`·`Error`) → `Other`.
- 자리: 줄 번호가 `MAX_ROWS` 이상이거나 칸 번호가 `MAX_COLS` 이상이면 담지 않고 `stray += 1`. 같은 자리에 이미 칸이 있으면 첫째를 두고 `stray += 1`. `stray`는 `u64::saturating_add`로 센다.
- `Cargo.toml`: `[dependencies]`에 `calamine.workspace = true`와 `zip = { version = "2", default-features = false, features = ["deflate"] }`, 새 절 `[dev-dependencies]`에 `rust_xlsxwriter.workspace = true`. `zip`의 기본 기능을 켜지 않는다(spec R20 — Cargo가 기능을 합쳐 `calamine`이 여는 압축 방식이 넓어지고 C 크레이트가 딸려 온다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/xlsx_read_test.rs`

```rust
use std::io::Write;

use handicap_verify::xlsx_read::{
    MAX_COLS, MAX_ROWS, XCell, XSheet, XlsxError, inflated_size, inflated_size_capped, is_reading,
    read_xlsx, read_xlsx_capped,
};
use rust_xlsxwriter::Workbook;

/// 시트 이름마다 채우는 함수를 받아 XLSX 바이트를 만든다.
fn xlsx(sheets: &[(&str, &dyn Fn(&mut rust_xlsxwriter::Worksheet))]) -> Vec<u8> {
    let mut wb = Workbook::new();
    for (name, fill) in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(*name).unwrap();
        fill(ws);
    }
    wb.save_to_buffer().unwrap()
}

/// 0으로 채운 항목 하나짜리 zip(deflate).
fn zip_of_zeros(len: usize) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file("a.bin", opt).unwrap();
    w.write_all(&vec![0u8; len]).unwrap();
    w.finish().unwrap().into_inner()
}

#[test]
fn read_cell_kinds() {
    let bytes = xlsx(&[("Steps", &|ws| {
        ws.write_string(0, 0, "step_id").unwrap();
        ws.write_number(0, 1, 20.0).unwrap();
        ws.write_number(0, 2, 7001.0 / 1000.0).unwrap();
        ws.write_boolean(0, 3, true).unwrap();
        ws.write_string(2, 1, "").unwrap(); // 빈 글자는 칸이 생기지 않는다(spec F21)
        ws.write_number(2, 5, 1_700_000_001_000.0).unwrap();
    })]);
    let book = read_xlsx(&bytes).unwrap();
    assert_eq!(book.names, ["Steps"]);
    let s = &book.sheets["Steps"];
    assert_eq!(s.stray, 0);
    assert_eq!(s.cells.len(), 5);
    assert_eq!(s.cells[&(0, 0)], XCell::Text("step_id".into()));
    assert_eq!(s.cells[&(0, 1)], XCell::Num(20.0));
    // 쓴 값과 비트까지 같다(spec R11).
    let XCell::Num(v) = s.cells[&(0, 2)] else { panic!() };
    assert_eq!(v.to_bits(), (7001.0_f64 / 1000.0).to_bits());
    assert_eq!(s.cells[&(0, 3)], XCell::Bool(true));
    assert!(!s.cells.contains_key(&(2, 1)));
    assert_eq!(s.cells[&(2, 5)], XCell::Num(1_700_000_001_000.0));
}

#[test]
fn read_sheet_names_and_only_compared_sheets() {
    let one = |ws: &mut rust_xlsxwriter::Worksheet| { ws.write_number(0, 0, 1.0).unwrap(); };
    let bytes = xlsx(&[("Summary", &one), ("Insights", &one), ("Stairs", &one), ("Ghost", &one), ("Other basis", &one)]);
    let book = read_xlsx(&bytes).unwrap();
    assert_eq!(book.names, ["Summary", "Insights", "Stairs", "Ghost", "Other basis"]);
    let read: Vec<&str> = book.sheets.keys().map(String::as_str).collect();
    assert_eq!(read, ["Other basis", "Summary"]);
}

#[test]
fn read_far_cell_is_stray() {
    // 마지막 줄·마지막 칸에 칸 하나: 담지 않고 수만 센다. 빽빽한 표를 잡지 않는다.
    let bytes = xlsx(&[("Windows", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
        ws.write_number(1_048_575, 16_383, 2.0).unwrap();
        ws.write_number(0, MAX_COLS as u16, 3.0).unwrap();
    })]);
    let s = &read_xlsx(&bytes).unwrap().sheets["Windows"];
    assert_eq!(s.cells.len(), 1);
    assert_eq!(s.stray, 2);
}

#[test]
fn read_last_allowed_position_is_kept() {
    let bytes = xlsx(&[("Windows", &|ws| {
        ws.write_number(MAX_ROWS - 1, (MAX_COLS - 1) as u16, 2.0).unwrap();
    })]);
    let s = &read_xlsx(&bytes).unwrap().sheets["Windows"];
    assert_eq!((s.cells.len(), s.stray), (1, 0));
}

#[test]
fn read_too_many_cells() {
    let fill = |ws: &mut rust_xlsxwriter::Worksheet| {
        for r in 0..4u32 { ws.write_number(r, 0, 1.0).unwrap(); }
    };
    let bytes = xlsx(&[("Summary", &fill), ("Steps", &fill)]);
    assert_eq!(read_xlsx_capped(&bytes, u64::MAX, 8, usize::MAX).map(|b| b.sheets.len()), Ok(2));
    assert_eq!(read_xlsx_capped(&bytes, u64::MAX, 7, usize::MAX), Err(XlsxError::TooManyCells));
    // 읽지 않는 시트의 칸은 세지 않는다.
    let bytes = xlsx(&[("Summary", &fill), ("Insights", &fill)]);
    assert_eq!(read_xlsx_capped(&bytes, u64::MAX, 4, usize::MAX).map(|b| b.sheets.len()), Ok(1));
}

#[test]
fn read_not_a_zip() {
    assert_eq!(read_xlsx(b"{\"id\":\"x\"}"), Err(XlsxError::Unreadable));
    assert_eq!(read_xlsx(b""), Err(XlsxError::Unreadable));
}

#[test]
fn read_zip_that_is_not_xlsx() {
    assert_eq!(read_xlsx(&zip_of_zeros(10)), Err(XlsxError::Unreadable));
}

#[test]
fn inflated_size_counts_real_bytes() {
    let z = zip_of_zeros(100_000);
    assert!(z.len() < 1_000, "압축된 크기 {}", z.len());
    assert_eq!(inflated_size(&z, 100_000), Ok(100_000));
    assert_eq!(inflated_size(&z, 99_999), Err(XlsxError::TooBig));
}

#[test]
fn inflated_size_ignores_declared_size() {
    // 적힌 풀린 크기를 10으로 고친다: 로컬 머리(서명 PK\x03\x04)의 22–25바이트, 중앙 목록(서명 PK\x01\x02)의 24–27바이트.
    let mut z = zip_of_zeros(100_000);
    let find = |z: &[u8], sig: &[u8; 4]| z.windows(4).position(|w| w == sig).unwrap();
    let local = find(&z, b"PK\x03\x04");
    let central = find(&z, b"PK\x01\x02");
    z[local + 22..local + 26].copy_from_slice(&10u32.to_le_bytes());
    z[central + 24..central + 28].copy_from_slice(&10u32.to_le_bytes());
    assert_eq!(inflated_size(&z, 99_999), Err(XlsxError::TooBig));
}

#[test]
fn read_refuses_over_inflated_cap() {
    let bytes = xlsx(&[("Summary", &|ws| { ws.write_number(0, 0, 1.0).unwrap(); })]);
    let real = inflated_size(&bytes, u64::MAX).unwrap();
    assert!(read_xlsx_capped(&bytes, real, usize::MAX, usize::MAX).is_ok());
    assert_eq!(read_xlsx_capped(&bytes, real - 1, usize::MAX, usize::MAX), Err(XlsxError::TooBig));
}

#[test]
fn read_survives_bad_shared_string_index() {
    // 공유 문자열 번호를 없는 번호로 바꾼 파일: 죽지 않고 Unreadable.
    let bytes = xlsx(&[("Summary", &|ws| { ws.write_string(0, 0, "a").unwrap(); })]);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut body).unwrap();
        if name == "xl/worksheets/sheet1.xml" {
            let text = String::from_utf8(body).unwrap();
            assert!(text.contains("<v>0</v>"), "{text}");
            body = text.replace("<v>0</v>", "<v>999999</v>").into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&body).unwrap();
    }
    let broken = out.finish().unwrap().into_inner();
    assert_eq!(read_xlsx(&broken), Err(XlsxError::Unreadable));
    assert!(!is_reading());
}

#[test]
fn read_refuses_bytes_before_the_zip() {
    // 앞에 다른 바이트(CFB 서명)가 붙은 맞는 XLSX: calamine에 넘기지 않는다(D9).
    let good = xlsx(&[("Summary", &|ws| { ws.write_number(0, 0, 1.0).unwrap(); })]);
    assert!(read_xlsx(&good).is_ok());
    let mut bad = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bad.resize(512, 0xFF);
    bad.extend_from_slice(&good);
    assert_eq!(read_xlsx(&bad), Err(XlsxError::Unreadable));
    assert_eq!(read_xlsx(b"PK"), Err(XlsxError::Unreadable));
}

#[test]
fn parts_outside_worksheets_have_their_own_cap() {
    // 시트 하나에 칸 2,000개: 시트 XML이 가장 큰 항목이다.
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_string(0, 0, "abcdefgh").unwrap();
        for r in 1..2000u32 { ws.write_number(r, 0, 1.0).unwrap(); }
    })]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut sizes = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut body).unwrap();
        sizes.push((f.name().to_string(), body));
    }
    let part = sizes.iter().filter(|(n, _)| !n.starts_with("xl/worksheets/")).map(|(_, b)| b.len() as u64).max().unwrap();
    let sheet = sizes.iter().filter(|(n, _)| n.starts_with("xl/worksheets/")).map(|(_, b)| b.len() as u64).max().unwrap();
    assert!(sheet > part, "시트 {sheet} · 그 밖 {part}");
    // 시트는 이 상한에 걸리지 않고, 그 밖의 항목은 걸린다.
    assert!(inflated_size_capped(&bytes, u64::MAX, part).is_ok());
    assert_eq!(inflated_size_capped(&bytes, u64::MAX, part - 1), Err(XlsxError::TooBig));
    assert!(inflated_size_capped(&bytes, u64::MAX, u64::MAX).is_ok());


    // 시트 이름의 대소문자: `XL/Worksheets/…`도 시트로 본다.
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in &sizes {
        out.start_file(name.replace("xl/worksheets/", "XL/Worksheets/"), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(body).unwrap();
    }
    assert!(inflated_size_capped(&out.finish().unwrap().into_inner(), u64::MAX, part).is_ok());
}

#[test]
fn text_bytes_are_capped_before_cloning() {
    // 같은 글자(1,000바이트)를 칸 10개가 가리킨다: 파일에는 한 번, 읽으면 10,000바이트.
    let long = "가".repeat(1000 / 3) + "a"; // 333 × 3 + 1 = 1,000바이트
    assert_eq!(long.len(), 1000);
    let bytes = xlsx(&[("Summary", &|ws| {
        for r in 0..10u32 { ws.write_string(r, 0, &long).unwrap(); }
    })]);
    // 파일에는 그 글자가 한 번만 들어 있다.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut sst = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name("xl/sharedStrings.xml").unwrap(), &mut sst).unwrap();
    assert!(sst.len() < 2_000, "{}", sst.len());
    assert_eq!(read_xlsx_capped(&bytes, u64::MAX, usize::MAX, 10_000).map(|b| b.sheets["Summary"].cells.len()), Ok(10));
    assert_eq!(read_xlsx_capped(&bytes, u64::MAX, usize::MAX, 9_999), Err(XlsxError::TooMuchText));
}

#[test]
fn from_rows_places_cells() {
    let s = XSheet::from_rows(vec![
        vec![Some(XCell::Num(1.0)), None, Some(XCell::Bool(true))],
        vec![],
        vec![None, Some(XCell::Other)],
    ]);
    assert_eq!(s.cells.len(), 3);
    assert_eq!(s.cells[&(0, 2)], XCell::Bool(true));
    assert_eq!(s.cells[&(2, 1)], XCell::Other);
    assert_eq!(s.stray, 0);
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test xlsx_read_test`
Expected: 컴파일 실패(`xlsx_read` 모듈·`zip`·`rust_xlsxwriter` 없음).

- [ ] **Step 3: `Cargo.toml`에 의존을 더하고 `xlsx_read.rs`를 쓴다, `lib.rs`에 모듈을 더한다**

`calamine` 0.26의 형: `calamine::{Reader, Xlsx, DataRef}`, `Xlsx::<Cursor<&[u8]>>::new(..)`, `xlsx.sheet_names()`, `xlsx.worksheet_cells_reader(name)?.next_cell()? -> Option<Cell<DataRef>>`, `cell.get_position() -> (u32, u32)`, `cell.get_value()`. `catch_unwind`가 찍는 패닉 글이 테스트 출력에 보이는 것은 그대로 둔다.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo test -p handicap-verify --test xlsx_read_test`
Expected: 15개 모두 통과.

`read_survives_bad_shared_string_index`가 패닉 없이 `Unreadable`이 아닌 다른 결과로 실패하면(예: `calamine`이 오류 없이 읽음) 테스트를 고치지 말고 그 결과를 보고한다.

Run: `cargo test -p handicap-verify --test deps_test`
Expected: 통과.

Run: `just verify-measurement-deps`
Expected: 종료 코드 0.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 5: 되돌려 확인** — 셋을 한 번씩, Edit으로 바꿨다가 Edit으로 되돌린다. ① ⓪(zip 서명 보기)을 뺀다 → `read_refuses_bytes_before_the_zip` 실패. ② 글자 칸의 바이트 합 세기를 뺀다 → `text_bytes_are_capped_before_cloning` 실패. ③ 풀린 크기를 항목의 적힌 크기(`size()`)로 센다 → `inflated_size_ignores_declared_size` 실패. 보고에 세 번의 실패 출력 첫 줄을 적는다. ①이 실패하지 않으면(그 바이트를 `calamine`이 스스로 거부하면) 테스트를 맞추지 말고 그 결과를 보고한다.

- [ ] **Step 6: 커밋**

`git add Cargo.lock crates/verify/Cargo.toml crates/verify/src/xlsx_read.rs crates/verify/src/lib.rs crates/verify/src/main.rs crates/verify/tests/xlsx_read_test.rs`, 메시지 `feat(verify): 내보낸 XLSX를 풀린 크기를 세고 칸으로 읽기 (verify-export B1)`.

---

### Task 2: 시트 구성 · 요약 · 스텝 · 다른 기준 시트 맞대기

**Files:**
- Create: `crates/verify/tests/exports_xlsx_test.rs`
- Create: `crates/verify/src/exports_xlsx.rs`
- Modify: `crates/verify/src/exports.rs`, `crates/verify/src/compare.rs`, `crates/verify/src/lib.rs`(`pub mod exports_xlsx;`)
- Modify: `crates/verify/tests/exports_test.rs`(`dumped_file_value`, `report_steps_at_the_cap_are_compared`의 마지막 단언, 새 테스트 하나), `crates/verify/tests/compare_test.rs`(`second_frame` 테스트)

**Interfaces:**
- Consumes: Task 1의 `XBook`·`XSheet`·`XCell`. `exports.rs`의 `Bundle`·`ExpRow`·`ExpCell`·`report_missing`·`export_item`·`no_rows_item`·`too_many_steps`·`clip_text`·`Compared`. `run_table`·`analyze_header`·`step_cells`는 쓰지 않는다(글자 줄을 받는다 — 공유 정본 1).
- Produces:
  - `compare.rs`: `#[derive(Debug, Clone, PartialEq)] pub struct SecondFrame { pub base: i64, pub span: std::ops::RangeInclusive<i64> }`와 `pub fn second_frame(log: &CaseLog) -> Option<SecondFrame>` — `base` = `base_second(log)`(없으면 `None`), `span` = (`wall_sent_us`가 있는 기록의 초 가운데 가장 이른 것 − `STRAY_SECS`)`..=`(가장 늦은 것 + `STRAY_SECS`), 그런 기록이 없으면 두 끝 모두 `base` 기준. `saturating_sub`·`saturating_add`. 지금 `second_data`가 `first`·`last`·`span`을 만드는 세 줄을 이 함수 호출로 바꾼다(같은 값이다 — `truth_seconds`의 열쇠는 `wall_sent_us`가 있는 모든 기록의 초다).
  - `exports.rs`:
    - `CellCheck`에 비공개 칸 `_sealed: ()`와 `#[allow(clippy::too_many_arguments)] pub fn new(file: &'static str, basis: &'static str, bundle: &'static str, row: &str, column: &str, got: &str, want: &str, same: bool) -> CellCheck`(`row`·`got`·`want`에 `clip_text`). `push_check`가 이것을 부른다. 공개 칸 여덟은 그대로 읽힌다.
    - `Bundle`에 파일 종류(`"csv"`·`"xlsx"`)를 싣는다: 라벨은 `"{앞말}CSV · {이름}"` 또는 `"{앞말}XLSX · {이름}"`, `CellCheck::file`은 `"csv"` 또는 `"xlsx"`. CSV 쪽 호출은 지금과 같은 결과를 낸다.
    - `Bundle`에 가려 적는 칸 하나를 더한다: `fn cell_masked(&mut self, row: &str, column: &str, same: bool, shown: &str)` — 맞댄 칸 1, `same`이 거짓이면 어긋난 칸 1과 덧말 `"{row} · {column}: {shown}"`, `CellCheck`는 `got` = `shown`·`want` = 빈 글자.
    - `no_rows_item`이 파일 종류를 받게 한다: `no_rows_item(file: &str, basis: &str, name: &str, reason: &str)`(`file`은 `"CSV"`·`"XLSX"`, 라벨 `file_label(basis, file, name)`). CSV 쪽 호출은 `"CSV"`를 넘겨 지금과 같은 줄을 낸다. 아래 「묶음별로 기다리는 칸」의 `no_rows_item(.., 사유)`는 모두 `"XLSX"`로 부른 것이다. XLSX의 `over60` 줄 둘은 `exports_xlsx.rs`가 `export_item(file_label(basis, "XLSX", "전체 줄의 최대"), …)`로 직접 만든다(`over60_items`는 글자 칸을 받으므로 쓰지 않는다).
    - `pub const MAX_CASE_CHECKS: usize = 50_000;`와 `Compared`의 새 칸 `pub dropped: u64`. `compare_csv`·`compare_xlsx` 호출 하나가 세는 수 하나를 두고 그 호출의 모든 묶음이 나눠 쓴다(묶음마다 50,000이 아니다) — `Bundle`은 그 「남은 자리」만큼만 `CellCheck`를 만들고 넘는 칸은 `dropped`에 센다(D3): `compare_csv`·`compare_xlsx` 호출 하나가 돌려주는 `checks`는 `MAX_CASE_CHECKS`개를 넘지 않는다. `keep_checks`가 거짓이면 `checks`는 비고 `dropped`는 0이다.
    - `exports_xlsx.rs`가 쓰는 것은 `pub(crate)`로 연다. 그 밖의 이름·몸은 바꾸지 않는다.
  - `exports_xlsx.rs`:
    - `pub const BUNDLE_SHEETS: &str = "시트 구성";` · `BUNDLE_X_SUMMARY = "요약 시트"` · `BUNDLE_X_STEPS = "스텝 시트"` · `BUNDLE_X_SETUP = "준비 스텝 시트"` · `BUNDLE_X_WINDOWS = "초별 값 시트"` · `BUNDLE_X_STATUS = "상태 코드 시트"` · `BUNDLE_X_BRANCHES = "분기 시트"` · `BUNDLE_X_OTHER = "다른 기준 시트"`(모두 `pub const … : &str`).
    - `pub const KNOWN_SHEETS: [&str; 9] = ["Summary", "Steps", "Setup", "Windows", "Status", "Branches", "Insights", "Stairs", "Other basis"];`
    - `pub const MAX_REPORT_WINDOWS: usize = 100_000;`
    - `pub fn cell_text(c: Option<&XCell>) -> String`(공유 정본 1).
    - `pub fn compare_xlsx(book: &XBook, report: &Value, other: Option<&Value>, frame: Option<&SecondFrame>, basis: &'static str, over60: bool, keep_checks: bool) -> Compared`.
- 이 task가 내는 줄(이 순서): 「시트 구성」 → 「요약 시트」 → 「스텝 시트」 → (Task 3의 자리: 준비 스텝 · 초별 값 · 상태 코드 · 분기) → 「다른 기준 시트」 → `over60`이면 「XLSX · 전체 줄의 최대」·「XLSX · 전체 줄의 잘림 표시」. Task 3의 네 묶음은 이 task에서 줄을 내지 않는다.

**줄의 모양**은 조각 A의 묶음 줄과 같다(`Bundle::finish` — 값 = 어긋난 칸 수, `truth` 0, `note` 「맞댄 칸 n」, 맞댄 칸이 0이면 불일치, 덧말 `EXTRA_ROWS`개 + 「보이지 않은 나머지 n칸」). 라벨 = `"{앞말}XLSX · {묶음 이름}"`.

**시트를 표로 읽는 법(모든 시트 공통):**

- 줄 = 칸이 하나라도 있는 줄 번호. 칸이 없는 줄 번호는 없는 것으로 친다.
- 열쇠 칸은 `Text`여야 열쇠다. 열쇠 자리가 `Text`가 아닌 줄은 「리포트에 없는 줄」(1칸, 줄의 이름은 그 칸의 `cell_text`)이다.
- 머리 줄이 있는 표: 머리 칸이 `Text`면 그 글자가 칸 이름이다. `Text`가 아닌 머리 칸은 「리포트에 없는 칸」(1칸). 같은 이름이 둘이면 1칸이고 첫째 것을 쓴다. 머리글보다 오른쪽에 칸이 있는 줄은 그 줄에 1칸(「남는 칸」). 조각 A의 머리글 규칙(`analyze_header`)과 같다.
- 이름·값 줄: 0번 칸이 이름, 1번 칸이 값. 기다리는 이름의 줄에서 2번 칸 이상에 칸이 있으면 그 줄에 1칸(「남는 칸」). 기다리지 않는 이름의 줄은 「리포트에 없는 줄」 1칸뿐이다(남는 칸을 따로 세지 않는다).
- 그 시트의 `stray`가 0보다 크면 그 묶음에 어긋난 칸 `stray`개를 덧말 한 줄 `"자리가 범위 밖이거나 겹친 칸 {stray}개"`로 더한다.
- 기다리는 줄·남는 줄·같은 줄 둘·리포트에 같은 열쇠 둘의 세는 법과 덧말 글은 조각 A와 같다(`{열쇠}: 파일에 없는 줄` · `{열쇠}: 리포트에 없는 줄` · `{열쇠}: 같은 줄이 둘` · `{열쇠}: 리포트에 같은 줄이 둘` · `{열쇠}: 남는 칸` · `머리글 {이름}: 리포트에 없는 칸`).
- 있어야 하는 시트가 파일에 없으면 그 묶음의 기다린 칸이 모두 어긋나고 덧말은 `"{시트 이름} 시트: 파일에 없음"` 한 줄이다.

**묶음별로 기다리는 칸:**

- **시트 구성**(R6) — `KNOWN_SHEETS`의 이름마다 칸 하나(줄 = 시트 이름, 칸 이름 `있음`, 값 `true`·`false`): 파일의 `names`에 있는가 ↔ 있어야 하는가. 있어야 하는 때: `Summary`·`Steps`·`Windows`·`Status` = 늘 · `Setup` = 리포트 `setup`이 null이 아님 · `Branches` = `if_breakdown`이 비지 않은 배열 · `Insights` = `insights`가 비지 않은 배열 · `Stairs` = `stair`가 null이 아님 · `Other basis` = `basis.window`가 null이 아님. `names`에서 `KNOWN_SHEETS` 밖의 이름은 하나마다 1칸(`"{이름}: 모르는 시트"`), 같은 이름의 둘째부터는 1칸(`"{이름}: 같은 시트가 둘"`). 덧말의 값 글자는 따옴표 없이 `true`·`false`: `"Setup · 있음: 파일 true, 리포트 false"`.
- **요약 시트**(R14, F9) — 이름·값 줄. 기다리는 이름과 값:
  - `count` = `summary.count`, `errors` = `summary.errors`(0 이상 정수, 2^53 이하), `rps` = `summary.rps`(유한한 `f64` 그대로), `duration_seconds` = `summary.duration_seconds`(`as_i64`, 음수도 그대로).
  - `p50_ms`·`p90_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`min_ms`·`max_ms`·`stdev_ms` = `summary.stats`의 `p50_us`·`p90_us`·`p95_us`·`p99_us`·`mean_us`·`min_us`·`max_us`·`stdev_us`를 `u as f64 / 1000.0`, `capped` = `stats.capped`의 참거짓(키가 없으면 거짓 — 컨트롤러는 거짓일 때 키를 싣지 않는다). 「`summary.stats`가 객체가 아님, 또는 `sample.default`가 `"passed"`이고 건수 = 오류 수」이면 아홉 줄 모두 빈 칸을 기다린다(이름은 있어야 한다). `sample`이 없으면 기본 표본은 `"all"`.
  - `validity_level` = `validity.level` 글자. `validity_reason_kinds` = `validity.reasons[].kind`를 `,`로 이은 글자, 이은 글자가 비면 빈 칸(R12a).
  - 리포트 `basis`가 null이 아니면: `basis` = `basis.selected` 글자, `basis_default` = `basis.default`, `basis_state` = `basis.state`, `basis_ramp_seconds` = `basis.config.ramp_seconds`, `basis_discard_seconds` = `basis.config.discard_seconds`. `basis.window`가 null이 아니면 `basis_window_start_ms`·`basis_window_end_ms`·`basis_measured_seconds` = `window.start_ms`·`end_ms`·`measured_seconds`(`as_i64`).
  - `latency_sample` = `sample.default` 글자(`sample`이 없으면 `all`). `latency_basis`가 null이 아니면 `latency_basis` = `latency_basis.selected`.
  - 이름 집합은 기다리는 것과 정확히 같아야 한다 — 없는 이름은 「파일에 없는 줄」(1칸), 기다리지 않는 이름은 「리포트에 없는 줄」(1칸).
  - `basis_window_start_ms`·`basis_window_end_ms`는 `cell_masked`로 적는다(R19a). 같으면 `shown` = `같음`. 다르면: 파일 칸이 정수 값의 `Num`이고 리포트 값이 정수이며 차이의 크기가 60,000 이하이면 `리포트 값과의 차이 {파일 − 리포트}ms`(부호는 `-`만 적는다), 아니면 `다름`. 차이는 `i128`로 계산한다.
  - 리포트에 `summary`가 객체가 아니면 `no_rows_item(.., "리포트에 summary가 없음")`.
- **스텝 시트**(F10) — 0번 줄이 머리(`STEP_COLUMNS` 열둘), 열쇠 `step_id`, 줄마다 11칸. 기다리는 값은 CSV 스텝 표와 같은 규칙을 숫자·참거짓으로: `count`·`error_count` = 정수, 통계 여덟 = `u as f64 / 1000.0`, `capped` = 참거짓, 값 없음이면 아홉 칸 빈 칸. 리포트에 `summary`·`steps`가 없거나 `steps`가 `MAX_REPORT_STEPS`를 넘으면 조각 A와 같은 사유 글의 `no_rows_item`.
- **다른 기준 시트**(R14a) — 리포트 `basis.window`가 null이 아닐 때만 줄을 낸다. `other`가 `None`이면 `no_rows_item(.., "반대 기준 리포트가 없음")`. 시트의 줄을 위에서부터: 0번 칸이 `Text("step_id")`인 첫 줄이 스텝 표의 머리다. 그 앞의 줄들은 이름·값 줄: `basis` = 반대 기준 이름(이 리포트의 `basis.selected`가 `"steady"`이면 `whole`, 아니면 `steady`) + `other`의 요약 숫자 13줄(위 「요약 시트」의 `count`…`capped`와 같은 규칙을 `other.summary`·`other.sample`로). 머리부터는 `other.steps`·`other.summary`의 스텝 표. 머리 줄이 없으면 스텝 표의 줄이 모두 「파일에 없는 줄」이다.
- **`over60` 줄 둘**(R13a) — `Steps` 시트의 `*` 줄에서: 「전체 줄의 최대」는 `max_ms` 칸이 `Num(60000.0)`일 때만 `Match`(`truth` 60000.0, `measured` = 그 숫자 또는 `NaN`, `Unit::Millis`, `lower`·`upper` `Some(0.0)`), 다르면 덧말 `"파일 {cell_text}, 기대 60000"`. 「전체 줄의 잘림 표시」는 `capped` 칸이 `Bool(true)`면 1.0, `Bool(false)`면 0.0, 그 밖이면 `NaN`(`truth` 1.0). 조각 A의 `over60_items`와 같은 모양이다.
- `keep_checks`가 참이면 기다린 칸마다 `CellCheck` 하나(`file` `"xlsx"`, `got`·`want`는 `cell_text` 글자). 기다리지 않는 것은 조각 A처럼 묶음마다 `EXTRA_ROWS`개 + 나머지 한 줄.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_xlsx_test.rs`에 「공유 정본 2」 전체와 아래를 더한다.

```rust
use handicap_verify::exports_xlsx::{
    BUNDLE_SHEETS, BUNDLE_X_OTHER, BUNDLE_X_STEPS, BUNDLE_X_SUMMARY, cell_text,
};

#[test]
fn cell_text_shapes() {
    assert_eq!(cell_text(None), "빈 칸");
    assert_eq!(cell_text(n(20.0).as_ref()), "20");
    assert_eq!(cell_text(n(7001.0 / 1000.0).as_ref()), "7.001");
    assert_eq!(cell_text(b(true).as_ref()), "true");
    assert_eq!(cell_text(t("20").as_ref()), "\"20\"");
    assert_eq!(cell_text(Some(&XCell::Other)), "읽지 못한 칸");
}

#[test]
fn matching_first_bundles() {
    let items = run(&book(), &report());
    for (name, cells) in [(BUNDLE_SHEETS, 9), (BUNDLE_X_SUMMARY, 25), (BUNDLE_X_STEPS, 33), (BUNDLE_X_OTHER, 47)] {
        let i = bundle(&items, name);
        assert_eq!(i.verdict, Verdict::Match, "{name} {:?}", i.details);
        assert_eq!((i.measured, i.cells), (0.0, Some(cells)), "{name}");
        assert_eq!(i.note.as_deref(), Some(format!("맞댄 칸 {cells}").as_str()));
        assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
    }
    assert_eq!(items[0].label, "XLSX · 시트 구성");
}

#[test]
fn stat_cell_off_by_one_micro() {
    // 1µs 다른 값: 1001 / 1000.
    let (m, d) = bad(&with("Steps", (1, 3), n(1001.0 / 1000.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("{S11} · min_ms: 파일 1.001, 리포트 1")]);
}

#[test]
fn count_off_by_one() {
    let (m, d) = bad(&with("Steps", (3, 1), n(31.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec!["* · count: 파일 31, 리포트 30".to_string()]));
}

#[test]
fn number_as_text_is_mismatch() {
    let (m, d) = bad(&with("Steps", (1, 1), t("20")), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11} · count: 파일 \"20\", 리포트 20")]));
}

#[test]
fn bool_as_text_is_mismatch() {
    let (m, d) = bad(&with("Steps", (1, 11), t("false")), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11} · capped: 파일 \"false\", 리포트 false")]));
}

#[test]
fn capped_flipped() {
    let (m, _) = bad(&with("Steps", (3, 11), b(true)), &report(), BUNDLE_X_STEPS);
    assert_eq!(m, 1.0);
}

#[test]
fn steps_row_missing_and_extra() {
    let (m, d) = bad(&without_row("Steps", 2), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (11.0, vec![format!("{S12}: 파일에 없는 줄")]));
    let (m, d) = bad(&with("Steps", (4, 0), t("ghost")), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec!["ghost: 리포트에 없는 줄".to_string()]));
    // 열쇠 자리가 글자가 아닌 줄.
    let (m, d) = bad(&with("Steps", (4, 0), n(5.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec!["5: 리포트에 없는 줄".to_string()]));
}

#[test]
fn header_renamed() {
    let (m, d) = bad(&with("Steps", (0, 7), t("p95")), &report(), BUNDLE_X_STEPS);
    // 모르는 머리글 1 + p95_ms를 기다리던 줄 셋.
    assert_eq!(m, 4.0);
    assert_eq!(d[0], "머리글 p95: 리포트에 없는 칸");
}

#[test]
fn steps_blank_and_filled() {
    // 둘째 스텝(건수 = 오류 수)은 빈 칸이 옳다 — 칸이 있으면 어긋난다.
    let (m, d) = bad(&with("Steps", (2, 3), n(1.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S12} · min_ms: 파일 1, 리포트 빈 칸")]));
    // 차 있어야 할 칸이 비었다.
    let (m, d) = bad(&with("Steps", (1, 3), E), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11} · min_ms: 파일 빈 칸, 리포트 1")]));
    // 기본 표본이 all이면 둘째 스텝의 아홉 칸이 차 있어야 한다.
    let mut r = report();
    r["sample"]["default"] = json!("all");
    assert_eq!(bad(&book(), &r, BUNDLE_X_STEPS).0, 9.0);
}

#[test]
fn row_longer_than_header() {
    let (m, d) = bad(&with("Steps", (1, 12), n(1.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11}: 남는 칸")]));
}

#[test]
fn report_blocks_missing() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("steps");
    let items = run(&book(), &r);
    let i = bundle(&items, BUNDLE_X_STEPS);
    assert_eq!((i.verdict, i.cells), (Verdict::Mismatch, Some(0)));
    assert!(i.measured.is_nan());
    let mut r = report();
    r.as_object_mut().unwrap().remove("summary");
    let items = run(&book(), &r);
    assert!(bundle(&items, BUNDLE_X_SUMMARY).measured.is_nan());
}

#[test]
fn summary_name_missing_and_extra() {
    let (m, d) = bad(&without_row("Summary", 2), &report(), BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["rps: 파일에 없는 줄".to_string()]));
    let (m, d) = bad(&with("Summary", (25, 0), t("ghost")), &report(), BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["ghost: 리포트에 없는 줄".to_string()]));
    // latency_basis 블록이 없는 리포트에서는 그 이름이 없어야 한다.
    let mut r = report();
    r.as_object_mut().unwrap().remove("latency_basis");
    let (m, d) = bad(&book(), &r, BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["latency_basis: 리포트에 없는 줄".to_string()]));
}

#[test]
fn rps_must_match_to_the_bit() {
    let next = f64::from_bits(10.5_f64.to_bits() + 1);
    let (m, d) = bad(&with("Summary", (2, 1), n(next)), &report(), BUNDLE_X_SUMMARY);
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("rps · 값: 파일 {next}, 리포트 10.5")]);
}

#[test]
fn summary_blank_when_no_passed_requests() {
    // 통과한 요청이 없는 run: 통계 아홉 줄은 이름만 있어야 한다.
    let mut r = report();
    r["summary"]["errors"] = json!(30);
    let mut bk = with("Summary", (1, 1), n(30.0));
    assert_eq!(bad(&bk, &r, BUNDLE_X_SUMMARY).0, 9.0);
    for row in 4..=12 { bk.sheets.get_mut("Summary").unwrap().cells.remove(&(row, 1)); }
    let items = run(&bk, &r);
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).verdict, Verdict::Match);
    // 이름까지 없으면 어긋난다.
    bk.sheets.get_mut("Summary").unwrap().cells.remove(&(4, 0));
    assert_eq!(bad(&bk, &r, BUNDLE_X_SUMMARY), (1.0, vec!["p50_ms: 파일에 없는 줄".to_string()]));
}

#[test]
fn reason_kinds_cell_present() {
    // 사유가 없으면 값 칸이 아예 없어야 한다(R12a).
    let (m, d) = bad(&with("Summary", (14, 1), t("")), &report(), BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["validity_reason_kinds · 값: 파일 \"\", 리포트 빈 칸".to_string()]));
    // 사유가 있으면 쉼표로 이은 글자.
    let mut r = report();
    r["validity"]["reasons"] = json!([{ "kind": "a", "severity": "info" }, { "kind": "b", "severity": "info" }]);
    let items = run(&with("Summary", (14, 1), t("a,b")), &r);
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).verdict, Verdict::Match);
}

#[test]
fn basis_window_values_are_masked() {
    let (m, d) = bad(&with("Summary", (20, 1), n(1_700_000_001_005.0)), &report(), BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["basis_window_start_ms · 값: 리포트 값과의 차이 5ms".to_string()]));
    let (_, d) = bad(&with("Summary", (21, 1), n(1_700_000_002_000.0)), &report(), BUNDLE_X_SUMMARY);
    assert_eq!(d, ["basis_window_end_ms · 값: 리포트 값과의 차이 -1000ms"]);
    for cell in [n(1.0), n(1_700_000_061_001.0), n(1_700_000_001_000.5), t("x"), E] {
        let (m, d) = bad(&with("Summary", (20, 1), cell), &report(), BUNDLE_X_SUMMARY);
        assert_eq!((m, d), (1.0, vec!["basis_window_start_ms · 값: 다름".to_string()]));
    }
    // 덤프에도 값이 없다.
    let c = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "", false, true);
    let w = c.checks.iter().find(|c| c.row == "basis_window_start_ms").unwrap();
    assert_eq!((w.got.as_str(), w.want.as_str(), w.same), ("같음", "", true));
    assert!(c.checks.iter().all(|c| !c.got.contains("17000000") && !c.want.contains("17000000")));
}

#[test]
fn no_window_means_no_window_names_and_no_other_bundle() {
    let mut r = report();
    r["basis"]["window"] = Value::Null;
    let items = run(&book(), &r);
    // 구간 세 이름이 리포트에 없는 줄, Other basis 시트는 없어야 하는 시트.
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).measured, 3.0);
    assert!(items.iter().all(|i| i.label != format!("XLSX · {BUNDLE_X_OTHER}")));
    let s = bundle(&items, BUNDLE_SHEETS);
    assert_eq!(s.details, ["Other basis · 있음: 파일 true, 리포트 false"]);
}

#[test]
fn sheet_set() {
    // 있어야 할 시트가 없다.
    let mut bk = book();
    bk.names.retain(|x| x != "Status");
    bk.sheets.remove("Status");
    assert_eq!(bad(&bk, &report(), BUNDLE_SHEETS), (1.0, vec!["Status · 있음: 파일 false, 리포트 true".to_string()]));
    // 모르는 시트, 같은 이름 둘.
    let mut bk = book();
    bk.names.push("Ghost".into());
    bk.names.push("Steps".into());
    let (m, d) = bad(&bk, &report(), BUNDLE_SHEETS);
    assert_eq!(m, 2.0);
    assert_eq!(d, ["Ghost: 모르는 시트", "Steps: 같은 시트가 둘"]);
    // 없어야 할 Setup 시트가 있다.
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    assert_eq!(bad(&book(), &r, BUNDLE_SHEETS), (1.0, vec!["Setup · 있음: 파일 true, 리포트 false".to_string()]));
    // Insights·Stairs는 있고 없음만 본다.
    let mut r = report();
    r["insights"] = json!([{ "kind": "x" }]);
    r["stair"] = json!({});
    assert_eq!(bad(&book(), &r, BUNDLE_SHEETS).0, 2.0);
    let mut bk = book();
    bk.names.extend(["Insights".to_string(), "Stairs".to_string()]);
    assert_eq!(bundle(&run(&bk, &r), BUNDLE_SHEETS).verdict, Verdict::Match);
}

#[test]
fn sheet_missing_fails_its_bundle() {
    let mut bk = book();
    bk.names.retain(|x| x != "Steps");
    bk.sheets.remove("Steps");
    let (m, d) = bad(&bk, &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (33.0, vec!["Steps 시트: 파일에 없음".to_string()]));
}

#[test]
fn other_basis_name_and_values() {
    // 기준 이름이 같은 기준이다.
    let (m, d) = bad(&with("Other basis", (0, 1), t("whole")), &report(), BUNDLE_X_OTHER);
    assert_eq!((m, d), (1.0, vec!["basis · 값: 파일 \"whole\", 리포트 \"steady\"".to_string()]));
    // 같은 기준의 값을 담았다: run 전체 리포트를 반대 기준으로 넘기면 건수가 어긋난다.
    let c = compare_xlsx(&book(), &report(), Some(&report()), Some(&frame()), "", false, false);
    let i = bundle(&c.items, BUNDLE_X_OTHER);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.details.iter().any(|d| d == "count · 값: 파일 12, 리포트 30"), "{:?}", i.details);
    // 반대 기준 리포트가 없다.
    let c = compare_xlsx(&book(), &report(), None, Some(&frame()), "", false, false);
    let i = bundle(&c.items, BUNDLE_X_OTHER);
    assert_eq!((i.verdict, i.note.as_deref()), (Verdict::Mismatch, Some("반대 기준 리포트가 없음")));
    // 유지 구간 기준 파일의 다른 기준 시트는 whole이어야 한다.
    let mut r = report();
    r["basis"]["selected"] = json!("steady");
    let bk = with("Summary", (15, 1), t("steady"));
    let (m, d) = bad(&bk, &r, BUNDLE_X_OTHER);
    assert_eq!((m, d), (1.0, vec!["basis · 값: 파일 \"steady\", 리포트 \"whole\"".to_string()]));
}

#[test]
fn other_basis_without_step_header() {
    let (m, _) = bad(&without_row("Other basis", 15), &report(), BUNDLE_X_OTHER);
    // 스텝 표 세 줄 33칸이 파일에 없는 줄 + 머리 없이 남은 세 줄은 이름·값 줄로 읽혀 리포트에 없는 줄 3.
    assert_eq!(m, 36.0);
}

#[test]
fn basis_prefix_and_over60() {
    let mut r = report();
    r["summary"]["stats"]["max_us"] = json!(60_000_000);
    r["summary"]["stats"]["capped"] = json!(true);
    let mut bk = with("Steps", (3, 9), n(60000.0));
    bk.sheets.get_mut("Steps").unwrap().cells.insert((3, 11), b(true));
    bk.sheets.get_mut("Summary").unwrap().cells.insert((10, 1), n(60000.0));
    bk.sheets.get_mut("Summary").unwrap().cells.insert((12, 1), b(true));
    let items = compare_xlsx(&bk, &r, Some(&other()), Some(&frame()), "steady", true, false).items;
    assert_eq!(items[0].label, "유지 구간 기준 XLSX · 시트 구성");
    let max = items.iter().find(|i| i.label == "유지 구간 기준 XLSX · 전체 줄의 최대").unwrap();
    assert_eq!((max.truth, max.measured, max.verdict), (60000.0, 60000.0, Verdict::Match));
    let cap = items.iter().find(|i| i.label == "유지 구간 기준 XLSX · 전체 줄의 잘림 표시").unwrap();
    assert_eq!((cap.truth, cap.measured, cap.verdict), (1.0, 1.0, Verdict::Match));
    assert!(items.iter().all(|i| i.verdict == Verdict::Match), "{:?}", items.iter().map(|i| (&i.label, &i.details)).collect::<Vec<_>>());

    // 잘림이 걸리지 않은 파일: 묶음 줄은 일치여도 이 두 줄은 불일치다.
    let plain = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "", true, false).items;
    let max = plain.iter().find(|i| i.label == "XLSX · 전체 줄의 최대").unwrap();
    assert_eq!((max.measured, max.verdict), (7001.0 / 1000.0, Verdict::Mismatch));
    assert_eq!(max.details, ["파일 7.001, 기대 60000"]);
    let cap = plain.iter().find(|i| i.label == "XLSX · 전체 줄의 잘림 표시").unwrap();
    assert_eq!((cap.measured, cap.verdict), (0.0, Verdict::Mismatch));
}

#[test]
fn checks_carry_typed_text() {
    let c = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "whole", false, true);
    assert!(c.checks.iter().all(|c| c.same && c.file == "xlsx" && c.basis == "whole"));
    let m = c.checks.iter().find(|c| c.bundle == BUNDLE_X_STEPS && c.row == "*" && c.column == "max_ms").unwrap();
    assert_eq!((m.got.as_str(), m.want.as_str()), ("7.001", "7.001"));
    let v = c.checks.iter().find(|c| c.row == "validity_level").unwrap();
    assert_eq!((v.column.as_str(), v.got.as_str()), ("값", "\"ok\""));
    assert_eq!(c.dropped, 0);
    let none = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "", false, false);
    assert!(none.checks.is_empty());
    assert_eq!(none.dropped, 0);
}

#[test]
fn long_text_is_clipped() {
    let evil = format!("<b>\u{1b}[31m{}", "x".repeat(200));
    let (_, d) = bad(&with("Steps", (4, 0), t(&evil)), &report(), BUNDLE_X_STEPS);
    assert!(!d[0].contains('\u{1b}'));
    assert!(d[0].starts_with("<b>?[31mxxx"), "{}", d[0]);
    assert!(d[0].contains('…'));
    assert!(d[0].chars().count() <= 65 + ": 리포트에 없는 줄".chars().count());
}
```

`crates/verify/tests/exports_test.rs`에는 셋을 한다. ① `dumped_file_value`의 `CellCheck` 리터럴을 `CellCheck::new("csv", "", "b", "r", "c", got, "", false)`로 바꾼다. ② `report_steps_at_the_cap_are_compared`의 마지막 줄 `assert_eq!(out.checks.len() as u64, cells);`를 `assert_eq!((out.checks.len(), out.dropped), (MAX_CASE_CHECKS, 60_011));`로 바꾼다(기다린 칸 110,011 − 50,000 = 60,011. 그 위의 판정·`cells` 단언은 그대로). 파일 머리의 `use handicap_verify::exports::{…}`에 `MAX_CASE_CHECKS`를 더한다. ③ 쌓는 자리의 상한(D3) 테스트 하나를 더한다(아래 — 머리의 `use`에 더했으면 함수 안의 `use` 줄은 뺀다):

```rust
#[test]
fn one_compare_call_never_builds_more_than_the_cap() {
    use handicap_verify::exports::MAX_CASE_CHECKS;
    // 스텝 5,000개: 기다리는 칸이 5,001 × 11 = 55,011개다.
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    let mut steps = Vec::new();
    for i in 0..5000 {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
        steps.push(serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }));
    }
    csv.push_str("*,5000,0,,,,,,,,,\n");
    let r = serde_json::json!({ "summary": { "count": 5000, "errors": 0 }, "steps": steps, "sample": { "default": "all" } });
    let c = compare_csv(&parse_csv(csv.as_bytes()).unwrap(), &r, "", false, true);
    assert_eq!(c.items[0].cells, Some(55_011));
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!((c.checks.len(), c.dropped), (MAX_CASE_CHECKS, 5_011));
}
```

`exports_xlsx_test.rs`에는 묶음 여럿이 한 수를 나눠 쓰는지 보는 테스트를 더한다(스텝 5,000개의 「스텝 시트」 55,011칸 + 다른 묶음):

```rust
#[test]
fn bundles_share_one_check_budget() {
    use handicap_verify::exports::MAX_CASE_CHECKS;
    let mut r = report();
    let mut bk = book();
    let steps = r["steps"].as_array_mut().unwrap();
    let sheet = bk.sheets.get_mut("Steps").unwrap();
    sheet.cells.retain(|&(row, _), _| row == 0);
    steps.clear();
    for i in 0..5000u32 {
        steps.push(json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 1 }));
        sheet.cells.insert((1 + i, 0), XCell::Text(format!("s{i}")));
        sheet.cells.insert((1 + i, 1), XCell::Num(1.0));
        sheet.cells.insert((1 + i, 2), XCell::Num(1.0));
    }
    for (c, cell) in step_row("*", 30.0, 13.0, true).into_iter().enumerate() {
        sheet.cells.insert((5001, c as u32), cell.unwrap());
    }
    let c = compare_xlsx(&bk, &r, Some(&other()), Some(&frame()), "", false, true);
    assert!(c.items.iter().all(|i| i.verdict == Verdict::Match), "{:?}", c.items.iter().map(|i| (&i.label, &i.details)).collect::<Vec<_>>());
    // 스텝 시트만 55,011칸이다. 남긴 것 + 센 것 = 모든 묶음의 맞댄 칸 합(Task 3이 묶음을 더해도 성립).
    let total: u64 = c.items.iter().map(|i| i.cells.unwrap()).sum();
    assert_eq!(bundle(&c.items, BUNDLE_X_STEPS).cells, Some(55_011));
    assert_eq!(c.checks.len(), MAX_CASE_CHECKS);
    assert_eq!(c.checks.len() as u64 + c.dropped, total);
}
```

(통계 블록이 없는 스텝·`summary`는 기본 표본이 `all`이어도 아홉 칸이 빈 칸이다 — 조각 A의 값 없음 규칙. 이 기대값이 다르게 나오면 테스트를 맞추지 말고 보고한다.)

`compare.rs`의 `second_frame`은 `crates/verify/tests/compare_test.rs` 끝에 테스트 하나를 더한다(이 파일의 기존 도우미로 기록을 짓는다 — `grep -n '^fn ' crates/verify/tests/compare_test.rs`로 `CaseLog`·`Record`를 짓는 도우미 이름을 본다):

```rust
#[test]
fn second_frame_spans_sent_seconds_plus_stray() {
    use handicap_verify::compare::second_frame;
    // 기록 둘: 읽은 초 100·보낸 초 101, 읽은 초 105·보낸 초 107. 기준 초 = 가장 이른 읽은 초.
    let log = /* wall_read_us = 100_000_000 / wall_sent_us = Some(101_500_000), wall_read_us = 105_000_000 / wall_sent_us = Some(107_000_000) 인 기록 둘 */;
    let f = second_frame(&log).unwrap();
    assert_eq!((f.base, f.span), (100, 41..=167));
    assert_eq!(second_frame(&handicap_verify::record::CaseLog::default()), None);
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_xlsx_test`
Expected: 컴파일 실패(`exports_xlsx` 모듈·`SecondFrame` 없음).

- [ ] **Step 3: `compare.rs`에 `SecondFrame`·`second_frame`을 더하고 `second_data`가 그것을 쓰게 한다**

- [ ] **Step 4: `exports.rs`를 다듬는다** — `CellCheck::new`와 비공개 칸, `Bundle`의 파일 종류와 `cell_masked`, `pub(crate)` 열기. `exports_test.rs`의 `dumped_file_value`와 `report_steps_at_the_cap_are_compared`의 마지막 단언을 Step 1에 적은 대로 바꿨는지 본다. `grep -rn 'CellCheck {' crates/`에 남는 것은 `pub struct CellCheck {`, `impl CellCheck {`, `new` 안의 리터럴 하나뿐이어야 한다.

- [ ] **Step 5: `exports_xlsx.rs`에 `cell_text`·상수·`compare_xlsx`(이 task의 네 묶음과 `over60` 줄)를 쓴다**

- [ ] **Step 6: 통과를 확인한다**

Run: `cargo test -p handicap-verify --test exports_xlsx_test`
Expected: 모두 통과.

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0. 기존 테스트는 Step 1에 적은 두 곳(`dumped_file_value`, `report_steps_at_the_cap_are_compared`의 마지막 단언) 말고는 한 줄도 고치지 않고 통과해야 한다 — 깨지면 멈춰 보고한다.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 7: 되돌려 확인** — 넷을 한 번씩, Edit으로 바꿨다가 Edit으로 되돌린다. ① 숫자 칸의 글자를 `Text`와 구별하지 않게(`cell_text`의 `Text` 갈래에서 따옴표를 뺀다) → `number_as_text_is_mismatch` 실패. ② 「시트 구성」에서 모르는 시트를 세지 않게 → `sheet_set` 실패. ③ `other`를 무시하고 `report`로 다른 기준 시트를 맞대게 → `matching_first_bundles` 실패. ④ 머리글에 없는 칸을 `빈 칸`으로 읽게 → `header_renamed` 실패(4가 아니라 3). 보고에 네 번의 실패 출력 첫 줄을 적는다.

- [ ] **Step 8: 커밋**

`git add crates/verify/src/compare.rs crates/verify/src/exports.rs crates/verify/src/exports_xlsx.rs crates/verify/src/lib.rs crates/verify/tests/exports_xlsx_test.rs crates/verify/tests/exports_test.rs crates/verify/tests/compare_test.rs`, 메시지 `feat(verify): XLSX의 시트 구성·요약·스텝·다른 기준 시트를 리포트와 맞대기 (verify-export B2)`.

---

### Task 3: 준비 스텝 · 초별 값 · 상태 코드 · 분기 시트 맞대기

**Files:**
- Modify: `crates/verify/tests/exports_xlsx_test.rs`
- Modify: `crates/verify/src/exports_xlsx.rs`

**Interfaces:**
- Consumes: Task 2의 `compare_xlsx` 뼈대·시트를 표로 읽는 법.
- Produces: `compare_xlsx`가 내는 줄의 순서가 완성된다 — 「시트 구성」 → 「요약 시트」 → 「스텝 시트」 → 「준비 스텝 시트」(리포트에 `setup`이 있을 때) → 「초별 값 시트」 → 「상태 코드 시트」 → 「분기 시트」(분기가 하나라도 있을 때) → 「다른 기준 시트」(`basis.window`가 있을 때) → `over60` 줄 둘.

**묶음별로 기다리는 칸:**

- **준비 스텝 시트**(F13, R13, R15) — 리포트 `setup`이 null이 아닐 때만. 시트의 줄을 위에서부터 세 구간으로 읽는다: 0번 칸이 `Text("step_id")`인 첫 줄(스텝 머리) 앞 = 이름·값 줄, 그 뒤부터 0번 칸이 `Text("failure_kind")`인 첫 줄(실패 종류 머리) 앞 = 스텝 줄, 그 뒤 = 실패 종류 줄.
  - 이름·값 줄: `setup_ok`·`setup_failed`·`setup_interrupted` = `setup.ok`·`failed`·`interrupted`(3칸, 칸 이름 `값`).
  - 스텝 줄: 머리의 아는 이름 = `step_id`·`name`·`count`·`error_count`·`p50_ms`·`p95_ms`·`max_ms`·`status_counts`·`capped`. 열쇠 `step_id`. `setup.steps[]`마다 7칸: `count` = `count`, `error_count` = `errors`, `p50_ms`·`p95_ms`·`max_ms` = `min(리포트 값, 60000)`, `capped` = 세 값 가운데 하나라도 60,000 이상인가(참거짓), `status_counts` = 아래. `name` 칸은 맞대지 않고 모르는 머리글로도 세지 않는다.
  - `status_counts` 칸: 리포트 `status_counts`가 빈 객체면 빈 칸을 기다린다(R12a). 아니면 파일 칸이 `Text`이고, 그 글자를 `", "`로 나눈 조각마다 `": "`로 한 번 나눠 「코드 → 십진 정수」 맵으로 읽은 것이 리포트의 맵과 열쇠·값이 같아야 한다(순서는 보지 않는다). 건수 글자는 `u64`로 읽은 값을 다시 글자로 바꿨을 때 같은 글자여야 한다(`+1`·`01`은 어긋난다). 조각이 그 모양이 아니거나 같은 코드가 둘이면 어긋난다. 기다린 글자(덧말·덤프)는 리포트 맵을 코드 글자순으로 `"{코드}: {건수}"`를 `", "`로 이어 따옴표로 싼 것이다. 같다고 판정한 칸의 덤프 `got`·`want`는 둘 다 그 기다린 글자다.
  - 실패 종류: `setup.steps[].failure_kinds`를 종류별로 더한 맵. 맵이 비지 않으면 머리(`failure_kind`·`count`)와 종류마다 한 줄(열쇠 `failure_kind`, 1칸 `count`)을 기다린다. 맵이 비면 머리 줄과 그 뒤의 줄 하나하나가 「모르는 줄」(1칸씩, 덧말 `"모르는 줄: {0번 칸의 cell_text}"`)이다. 더한 값이 2^53을 넘으면 그 칸은 기다리는 글자가 없다. 맵의 열쇠가 `MAX_REPORT_STEPS`를 넘으면 `no_rows_item(.., "리포트의 실패 종류가 너무 많음")`(D2).
  - 스텝 머리가 없으면 스텝 줄이 모두 「파일에 없는 줄」이다. `setup.steps`가 `MAX_REPORT_STEPS`를 넘으면 조각 A와 같은 `no_rows_item`.
- **초별 값 시트**(F11, R13, R19a) — 0번 줄이 머리: `ts_second`·`step_id`·`count`·`error_count`·`p50_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`capped`. 열쇠 = (`ts_second`, `step_id`): `ts_second` 칸이 정수 값이고 크기가 2^53 이하인 `Num`이며 `step_id` 칸이 `Text`여야 열쇠다. 아니면 「리포트에 없는 줄」.
  - 리포트 `windows[]`마다(열쇠 = `ts_second`의 `as_i64`와 `step_id`) 7칸: `count`·`error_count` = 정수. 「`sample.default`가 `"passed"`이고 건수 = 오류 수」이면 나머지 다섯 칸은 빈 칸. 아니면 `p50_ms`·`p95_ms`·`p99_ms` = `min(리포트 값, 60000)`, `mean_ms` = `mean_us`가 있으면 `u as f64 / 1000.0`·없으면 빈 칸, `capped` = 「창의 `capped`가 참이거나 세 값 가운데 하나라도 60,000 이상」. 리포트의 창에 `capped` 키가 없으면 거짓이다(컨트롤러는 거짓일 때 키를 싣지 않는다 — `grep -n 'skip_serializing_if' -A 1 crates/controller/src/report.rs`).
  - 줄의 이름(덧말·덤프의 `row`): 초가 `frame.span` 안이면 `"{ts − frame.base}초 · {step_id}"`, 밖이거나 `frame`이 `None`이면 `"범위 밖의 초 · {step_id}"`. 초 값 자체는 어디에도 적지 않는다. 열쇠가 되지 못한 줄의 이름은 `"초를 읽지 못한 줄"`이다(`ts_second` 칸의 값을 적지 않는다).
  - 리포트에 `windows`가 배열이 아니면 `no_rows_item(.., "리포트에 windows가 없음")`. `MAX_REPORT_WINDOWS`를 넘으면 `no_rows_item(.., "리포트의 초별 줄이 너무 많음")`.
- **상태 코드 시트**(F12) — 머리 `status`·`count`, 열쇠 `status`(`Text`), `status_distribution`의 열쇠마다 1칸 `count`. `status_distribution`이 객체가 아니면 `no_rows_item(.., "리포트에 status_distribution이 없음")`. 열쇠가 `MAX_REPORT_STEPS`를 넘으면 `no_rows_item(.., "리포트의 상태 코드 줄이 너무 많음")`.
- **분기 시트**(F12, D8) — `if_breakdown[].branches[]`가 하나라도 있을 때만 줄을 낸다. 머리 `step_id`·`branch`·`count`, 열쇠 = (`step_id`, `branch`) 둘 다 `Text`, 분기마다 1칸 `count`. 줄의 이름 `"{step_id} · {branch}"`. 분기 합이 `MAX_REPORT_STEPS`를 넘으면 `no_rows_item(.., "리포트의 분기 줄이 너무 많음")`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `exports_xlsx_test.rs`에 더한다.

```rust
use handicap_verify::exports_xlsx::{
    BUNDLE_X_BRANCHES, BUNDLE_X_SETUP, BUNDLE_X_STATUS, BUNDLE_X_WINDOWS, MAX_REPORT_WINDOWS,
};

#[test]
fn matching_pair_is_all_match() {
    let items = run(&book(), &report());
    let got: Vec<(&str, Option<u64>)> = items.iter().map(|i| (i.label.as_str(), i.cells)).collect();
    assert_eq!(
        got,
        [
            ("XLSX · 시트 구성", Some(9)),
            ("XLSX · 요약 시트", Some(25)),
            ("XLSX · 스텝 시트", Some(33)),
            ("XLSX · 준비 스텝 시트", Some(11)),
            ("XLSX · 초별 값 시트", Some(21)),
            ("XLSX · 상태 코드 시트", Some(2)),
            ("XLSX · 분기 시트", Some(2)),
            ("XLSX · 다른 기준 시트", Some(47)),
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }
    let c = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "", false, true);
    assert_eq!(c.checks.len(), 9 + 25 + 33 + 11 + 21 + 2 + 2 + 47);
    assert!(c.checks.iter().all(|c| c.same));
}

#[test]
fn windows_labels_use_second_numbers() {
    let (m, d) = bad(&with("Windows", (3, 2), n(6.0)), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (1.0, vec![format!("1초 · {S11} · count: 파일 6, 리포트 5")]));
    let c = compare_xlsx(&book(), &report(), Some(&other()), Some(&frame()), "", false, true);
    let rows: Vec<&str> = c.checks.iter().filter(|c| c.bundle == BUNDLE_X_WINDOWS).map(|c| c.row.as_str()).collect();
    assert_eq!(rows.len(), 21);
    assert!(rows.iter().all(|r| r.starts_with("0초 · ") || r.starts_with("1초 · ")), "{rows:?}");
    for ch in &c.checks {
        for s in [&ch.row, &ch.got, &ch.want] {
            assert!(!s.contains("17000000"), "{s}");
        }
    }
}

#[test]
fn windows_out_of_span_has_no_number() {
    // 리포트와 파일이 같은 먼 초를 가진다: 맞대기는 하고 번호는 적지 않는다.
    let far = T0 + 5_000;
    let mut r = report();
    r["windows"][2]["ts_second"] = json!(far);
    let bk = with("Windows", (3, 0), n(far as f64));
    let c = compare_xlsx(&bk, &r, Some(&other()), Some(&frame()), "", false, true);
    assert_eq!(bundle(&c.items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
    assert_eq!(c.checks.iter().filter(|c| c.row == format!("범위 밖의 초 · {S11}")).count(), 7);
    // 틀이 없으면 모든 줄이 범위 밖의 초다.
    let c = compare_xlsx(&book(), &report(), Some(&other()), None, "", false, true);
    assert_eq!(bundle(&c.items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
    assert!(c.checks.iter().filter(|c| c.bundle == BUNDLE_X_WINDOWS).all(|c| c.row.starts_with("범위 밖의 초 · ")));
}

#[test]
fn windows_row_missing_extra_and_bad_key() {
    let (m, d) = bad(&without_row("Windows", 2), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (7.0, vec![format!("0초 · {S12}: 파일에 없는 줄")]));
    // 파일에만 있는 초(범위 안): 번호로 적는다.
    let mut bk = book();
    let s = bk.sheets.get_mut("Windows").unwrap();
    s.cells.insert((4, 0), n((T0 + 2) as f64));
    s.cells.insert((4, 1), t(S11));
    assert_eq!(bad(&bk, &report(), BUNDLE_X_WINDOWS), (1.0, vec![format!("2초 · {S11}: 리포트에 없는 줄")]));
    // 정수가 아닌 초·글자인 초·아주 큰 초: 값을 적지 않는다.
    for cell in [n(T0 as f64 + 0.5), t("1700000000"), n(1e300)] {
        let (m, d) = bad(&with("Windows", (1, 0), cell), &report(), BUNDLE_X_WINDOWS);
        // 그 줄이 리포트에 없는 줄 1 + 기다리던 줄이 파일에 없는 줄 7.
        assert_eq!(m, 8.0);
        assert_eq!(d, ["초를 읽지 못한 줄: 리포트에 없는 줄".to_string(), format!("0초 · {S11}: 파일에 없는 줄")]);
    }
}

#[test]
fn windows_cap_and_mean() {
    // 60,000을 넘는 정수 ms 칸이 잘리지 않았다.
    let (m, d) = bad(&with("Windows", (1, 6), n(70000.0)), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (1.0, vec![format!("0초 · {S11} · p99_ms: 파일 70000, 리포트 60000")]));
    // 잘린 값이 있는데 capped가 거짓이다.
    assert_eq!(bad(&with("Windows", (1, 8), b(false)), &report(), BUNDLE_X_WINDOWS).0, 1.0);
    // mean_us가 없는 창의 mean_ms는 비어야 한다.
    let (m, d) = bad(&with("Windows", (3, 7), n(1.0)), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (1.0, vec![format!("1초 · {S11} · mean_ms: 파일 1, 리포트 빈 칸")]));
    // mean_ms는 µs ÷ 1000과 비트까지 같아야 한다.
    assert_eq!(bad(&with("Windows", (1, 7), n(2.501)), &report(), BUNDLE_X_WINDOWS).0, 1.0);
    // 리포트의 창에 capped 키가 없으면 거짓이다.
    let mut r = report();
    r["windows"][2].as_object_mut().unwrap().remove("capped");
    let items = run(&with("Windows", (3, 8), b(false)), &r);
    assert_eq!(bundle(&items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
}

#[test]
fn windows_blank_when_no_passed_requests() {
    // 둘째 줄(건수 = 오류 수)은 다섯 칸이 비어야 한다.
    let (m, d) = bad(&with("Windows", (2, 8), b(false)), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (1.0, vec![format!("0초 · {S12} · capped: 파일 false, 리포트 빈 칸")]));
    // 기본 표본이 all이면 그 줄도 차 있어야 한다: p50·p95·p99·capped 네 칸(mean_us는 없다).
    let mut r = report();
    r["sample"]["default"] = json!("all");
    assert_eq!(bad(&book(), &r, BUNDLE_X_WINDOWS).0, 4.0);
}

#[test]
fn windows_report_limits() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("windows");
    let items = run(&book(), &r);
    let i = bundle(&items, BUNDLE_X_WINDOWS);
    assert_eq!((i.verdict, i.cells, i.note.as_deref()), (Verdict::Mismatch, Some(0), Some("리포트에 windows가 없음")));
    let mut r = report();
    let one = r["windows"][0].clone();
    r["windows"] = Value::Array(vec![one; MAX_REPORT_WINDOWS + 1]);
    let items = run(&book(), &r);
    assert_eq!(bundle(&items, BUNDLE_X_WINDOWS).note.as_deref(), Some("리포트의 초별 줄이 너무 많음"));
    // 맞댄 칸이 0이면 일치가 아니다(R8).
    let mut r = report();
    r["windows"] = json!([]);
    let mut bk = book();
    bk.sheets.get_mut("Windows").unwrap().cells.retain(|&(row, _), _| row == 0);
    let items = run(&bk, &r);
    let i = bundle(&items, BUNDLE_X_WINDOWS);
    assert_eq!((i.verdict, i.cells, i.measured), (Verdict::Mismatch, Some(0), 0.0));
}

#[test]
fn windows_report_duplicate_key() {
    let mut r = report();
    let first = r["windows"][0].clone();
    r["windows"].as_array_mut().unwrap().push(first);
    let (m, d) = bad(&book(), &r, BUNDLE_X_WINDOWS);
    assert_eq!(m, 7.0);
    assert_eq!(d, [format!("0초 · {S11}: 리포트에 같은 줄이 둘")]);
}

#[test]
fn status_sheet() {
    let (m, d) = bad(&with("Status", (1, 1), n(18.0)), &report(), BUNDLE_X_STATUS);
    assert_eq!((m, d), (1.0, vec!["200 · count: 파일 18, 리포트 17".to_string()]));
    // 코드가 숫자 칸이면 열쇠가 아니다.
    let (m, d) = bad(&with("Status", (1, 0), n(200.0)), &report(), BUNDLE_X_STATUS);
    assert_eq!(m, 2.0);
    assert_eq!(d, ["200: 리포트에 없는 줄", "200: 파일에 없는 줄"]);
    let mut r = report();
    r.as_object_mut().unwrap().remove("status_distribution");
    assert_eq!(bundle(&run(&book(), &r), BUNDLE_X_STATUS).note.as_deref(), Some("리포트에 status_distribution이 없음"));
}

#[test]
fn branches_sheet() {
    let (m, d) = bad(&with("Branches", (2, 2), n(2.0)), &report(), BUNDLE_X_BRANCHES);
    assert_eq!((m, d), (1.0, vec![format!("{S31} · none · count: 파일 2, 리포트 1")]));
    let (m, d) = bad(&without_row("Branches", 1), &report(), BUNDLE_X_BRANCHES);
    assert_eq!((m, d), (1.0, vec![format!("{S31} · then: 파일에 없는 줄")]));
    // 분기가 없는 리포트: 묶음 줄이 없고, 배열이 비면 시트도 없어야 한다.
    let mut r = report();
    r["if_breakdown"] = json!([]);
    let items = run(&book(), &r);
    assert!(items.iter().all(|i| i.label != format!("XLSX · {BUNDLE_X_BRANCHES}")));
    assert_eq!(bundle(&items, BUNDLE_SHEETS).details, ["Branches · 있음: 파일 true, 리포트 false"]);
    // 배열은 있고 분기가 0개: 시트는 있어야 하고 묶음 줄은 없다(D8).
    r["if_breakdown"] = json!([{ "step_id": S31, "branches": [] }]);
    let items = run(&book(), &r);
    assert!(items.iter().all(|i| i.label != format!("XLSX · {BUNDLE_X_BRANCHES}")));
    assert_eq!(bundle(&items, BUNDLE_SHEETS).verdict, Verdict::Match);
}

#[test]
fn setup_sheet_values() {
    let (m, d) = bad(&with("Setup", (1, 1), n(2.0)), &report(), BUNDLE_X_SETUP);
    assert_eq!((m, d), (1.0, vec!["setup_failed · 값: 파일 2, 리포트 1".to_string()]));
    // 60,000을 넘는 값이 잘리지 않았다.
    let (m, d) = bad(&with("Setup", (5, 5), n(70000.0)), &report(), BUNDLE_X_SETUP);
    assert_eq!((m, d), (1.0, vec![format!("{S21} · p95_ms: 파일 70000, 리포트 60000")]));
    assert_eq!(bad(&with("Setup", (5, 8), b(false)), &report(), BUNDLE_X_SETUP).0, 1.0);
    // name 칸은 보지 않는다.
    let items = run(&with("Setup", (5, 1), t("다른 이름")), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
    let items = run(&with("Setup", (5, 1), E), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
}

#[test]
fn setup_status_counts() {
    // 순서가 달라도 같다.
    let items = run(&with("Setup", (5, 7), t("200: 5, 0: 1")), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
    for wrong in ["0: 1, 200: 6", "0: 1", "0: 1, 200: 5, 500: 1", "0: 1, 200: 5, 200: 5", "0:1,200:5", "0: 1, 200: x", "0: +1, 200: 5", "0: 01, 200: 5"] {
        let (m, d) = bad(&with("Setup", (5, 7), t(wrong)), &report(), BUNDLE_X_SETUP);
        assert_eq!(m, 1.0, "{wrong}");
        assert_eq!(d, [format!("{S21} · status_counts: 파일 \"{wrong}\", 리포트 \"0: 1, 200: 5\"")]);
    }
    assert_eq!(bad(&with("Setup", (5, 7), n(1.0)), &report(), BUNDLE_X_SETUP).0, 1.0);
}

#[test]
fn status_counts_cell_present() {
    // 코드가 없는 스텝은 칸이 아예 없어야 한다(R12a).
    let mut r = report();
    r["setup"]["steps"][0]["status_counts"] = json!({});
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    assert_eq!((m, d), (1.0, vec![format!("{S21} · status_counts: 파일 \"0: 1, 200: 5\", 리포트 빈 칸")]));
    let items = run(&with("Setup", (5, 7), E), &r);
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
}

#[test]
fn setup_failure_kinds() {
    let (m, d) = bad(&with("Setup", (8, 1), n(2.0)), &report(), BUNDLE_X_SETUP);
    assert_eq!((m, d), (1.0, vec!["timeout · count: 파일 2, 리포트 1".to_string()]));
    // 스텝 둘의 종류를 더한다.
    let mut r = report();
    let mut second = r["setup"]["steps"][0].clone();
    second["step_id"] = json!("01HX0000000000000000000022");
    second["failure_kinds"] = json!({ "timeout": 2, "dns": 1 });
    r["setup"]["steps"].as_array_mut().unwrap().push(second);
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    // 둘째 스텝 줄 7칸 + timeout 값 1 + dns 줄 1.
    assert_eq!(m, 9.0);
    assert!(d.contains(&"timeout · count: 파일 1, 리포트 3".to_string()), "{d:?}");
    assert!(d.contains(&"dns: 파일에 없는 줄".to_string()), "{d:?}");
    // 실패 종류가 없는 리포트: 표가 없어야 한다.
    let mut r = report();
    r["setup"]["steps"][0]["failure_kinds"] = json!({});
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    assert_eq!(m, 2.0);
    assert_eq!(d, ["모르는 줄: \"failure_kind\"", "모르는 줄: \"timeout\""]);
    // 실패 종류가 너무 많은 리포트.
    let mut r = report();
    let many: serde_json::Map<String, Value> = (0..10_001).map(|i| (format!("k{i}"), json!(1))).collect();
    r["setup"]["steps"][0]["failure_kinds"] = Value::Object(many);
    assert_eq!(bundle(&run(&book(), &r), BUNDLE_X_SETUP).note.as_deref(), Some("리포트의 실패 종류가 너무 많음"));
    // 있어야 하는데 표가 없다.
    let mut bk = without_row("Setup", 7);
    bk.sheets.get_mut("Setup").unwrap().cells.retain(|&(row, _), _| row != 8);
    assert_eq!(bad(&bk, &report(), BUNDLE_X_SETUP), (1.0, vec!["timeout: 파일에 없는 줄".to_string()]));
}

#[test]
fn setup_absent_in_report_has_no_bundle() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    let items = run(&book(), &r);
    assert!(items.iter().all(|i| i.label != format!("XLSX · {BUNDLE_X_SETUP}")));
}

#[test]
fn stray_cells_are_mismatch() {
    let mut bk = book();
    bk.sheets.get_mut("Windows").unwrap().stray = 3;
    let (m, d) = bad(&bk, &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (3.0, vec!["자리가 범위 밖이거나 겹친 칸 3개".to_string()]));
}

#[test]
fn details_are_capped() {
    let mut bk = book();
    let s = bk.sheets.get_mut("Status").unwrap();
    for i in 0..5000u32 {
        s.cells.insert((3 + i, 0), t(&format!("ghost{i}")));
    }
    let items = run(&bk, &report());
    let i = bundle(&items, BUNDLE_X_STATUS);
    assert_eq!(i.measured, 5000.0);
    assert_eq!(i.details.len(), 21);
    assert_eq!(i.details[20], "보이지 않은 나머지 4980칸");
    let c = compare_xlsx(&bk, &report(), Some(&other()), Some(&frame()), "", false, true);
    assert_eq!(c.checks.iter().filter(|c| c.bundle == BUNDLE_X_STATUS).count(), 2 + 20 + 1);
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_xlsx_test`
Expected: 컴파일은 되고(상수는 Task 2에 있다) 이 task의 테스트가 실패한다 — `matching_pair_is_all_match`는 줄 목록이 달라서, 나머지는 `bundle`의 「줄 없음」 패닉으로.

- [ ] **Step 3: `exports_xlsx.rs`에 네 묶음을 더한다**

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 5: 되돌려 확인** — ① `Windows`의 정수 ms 칸에서 60,000 자르기를 뺀다 → `matching_pair_is_all_match` 실패. ② `Windows` 줄의 이름을 초 값 그대로 적는다 → `windows_labels_use_second_numbers` 실패. ③ `status_counts`를 맵이 아니라 글자로 비교한다 → `setup_status_counts`의 순서 다른 갈래 실패. Edit으로 바꿨다가 Edit으로 되돌리고, 보고에 세 번의 실패 출력 첫 줄을 적는다.

- [ ] **Step 6: 커밋**

`git add crates/verify/src/exports_xlsx.rs crates/verify/tests/exports_xlsx_test.rs`, 메시지 `feat(verify): XLSX의 준비 스텝·초별 값·상태 코드·분기 시트를 리포트와 맞대기 (verify-export B3)`.

---

### Task 4: `report.xlsx` 받기 · 줄 붙이기 · 덤프 상한

**Files:**
- Modify: `crates/verify/tests/exports_test.rs`
- Modify: `crates/controller/tests/measurement_truth_test.rs`
- Modify: `crates/verify/src/exports.rs`, `crates/verify/src/driver.rs`

**Interfaces:**
- Consumes: `read_xlsx`·`XlsxError`(Task 1), `compare_xlsx`(Task 2·3), `second_frame`·`SecondFrame`(Task 2), `get_bytes`·`export_plan`(조각 A).
- Produces(`exports.rs`):
  - `pub struct ExportFile { pub basis: &'static str, pub csv: Result<Vec<u8>, String>, pub xlsx: Result<Vec<u8>, String>, pub report: Arc<Value>, pub other: Option<Arc<Value>> }` — `other`는 반대 기준의 리포트(유지 구간 시험만).
  - `pub fn export_items(files: &[ExportFile], frame: Option<&SecondFrame>, over60: bool, keep_checks: bool) -> Compared` — 파일마다 ① 지금의 CSV 갈래(그대로) ② XLSX 갈래: `Err(reason)` → `unreadable_item("XLSX", basis, reason)` · `read_xlsx`가 `Err` → `unreadable_item("XLSX", basis, <사유 글>)` · `Ok(book)` → `compare_xlsx(&book, &f.report, f.other.as_deref(), frame, f.basis, over60, keep_checks)`.
  - `pub const REASON_XLSX_UNREADABLE: &str = "XLSX를 열지 못함";` · `pub const REASON_XLSX_TOO_BIG: &str = "풀린 크기가 상한을 넘음";` · `pub const REASON_XLSX_TOO_MANY_CELLS: &str = "XLSX 칸이 너무 많음";` · `pub const REASON_XLSX_TOO_MUCH_TEXT: &str = "XLSX 글자가 너무 많음";`(`XlsxError`의 `Unreadable`·`TooBig`·`TooManyCells`·`TooMuchText` 순)
  - `export_items`가 돌려주는 `checks`는 `MAX_CASE_CHECKS`(Task 2)까지만 담는다 — 호출마다 받은 `checks`를 남은 자리만큼만 옮기고, 못 옮긴 수와 각 호출의 `dropped`를 더한다. 넘은 칸이 `n`개면 끝에 `CellCheck::new("", "", "", "보이지 않은 나머지", "", &n.to_string(), "", false)` 하나를 더한다(길이는 `MAX_CASE_CHECKS + 1`). `items`는 그대로다.
- Produces(`driver.rs`):
  - `execute`가 `export_plan(spec)`의 항목마다 `report.csv{query}`에 이어 `GET {base}/api/runs/{run_id}/report.xlsx{query}`를 `get_bytes`로 받는다. 실패는 시험을 실패시키지 않고 `Err(사유)`로 담는다.
  - 항목마다 맞댈 리포트를 `Arc`로 한 번만 만든다(`reuse` 열쇠가 있으면 `reports`의 그 값을 한 번 복제해 `Arc`로, 없으면 더 받은 것을 `Arc`로). 유지 구간 시험은 두 항목의 `other`가 서로의 `report`와 같은 `Arc`다. 유지 구간이 아닌 시험의 `other`는 `None`.
  - `run_suite_with`가 `export_items(&e.exports, second_frame(&e.log).as_ref(), spec.over60, bounds.dump_exports)`를 부른다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`exports_test.rs`: `file()` 도우미를 새 모양으로 바꾸고 XLSX 줄을 걸러 내는 도우미를 더한다. 기존 `export_items_*`·`exports_csv_*` 테스트는 `export_items(…)`를 `csv_only(export_items(…))`로만 바꾼다(단언은 그대로).

```rust
use std::sync::Arc;
use handicap_verify::exports::Compared;

fn file(basis: &'static str, csv: Result<&str, &str>) -> ExportFile {
    ExportFile {
        basis,
        csv: csv.map(|s| s.as_bytes().to_vec()).map_err(str::to_string),
        xlsx: Err("HTTP 404".to_string()),
        report: Arc::new(report()),
        other: None,
    }
}

/// CSV 쪽만 남긴다.
fn csv_only(mut c: Compared) -> Compared {
    c.items.retain(|i| !i.label.contains("XLSX · "));
    c.checks.retain(|k| k.file != "xlsx");
    c
}
```

(`export_items`의 새 인자 `frame`에는 `None`을 넘긴다.)

`exports_test.rs`에 새 테스트:

```rust
fn tiny_xlsx() -> Vec<u8> {
    let mut wb = rust_xlsxwriter::Workbook::new();
    for name in ["Summary", "Steps", "Windows", "Status"] {
        let ws = wb.add_worksheet();
        ws.set_name(name).unwrap();
        ws.write_string(0, 0, "x").unwrap();
    }
    wb.save_to_buffer().unwrap()
}

#[test]
fn xlsx_rows_follow_csv_rows_per_basis() {
    let mut whole = file("whole", Ok(CSV));
    whole.xlsx = Ok(tiny_xlsx());
    let mut steady = file("steady", Ok(CSV));
    steady.xlsx = Ok(tiny_xlsx());
    let out = export_items(&[whole, steady], None, false, false);
    let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 CSV · 스텝 표와 전체 줄",
            "run 전체 기준 CSV · 준비 스텝 블록",
            "run 전체 기준 CSV · 응답 시간 기준 줄",
            "run 전체 기준 XLSX · 시트 구성",
            "run 전체 기준 XLSX · 요약 시트",
            "run 전체 기준 XLSX · 스텝 시트",
            "run 전체 기준 XLSX · 준비 스텝 시트",
            "run 전체 기준 XLSX · 초별 값 시트",
            "run 전체 기준 XLSX · 상태 코드 시트",
            "유지 구간 기준 CSV · 스텝 표와 전체 줄",
            "유지 구간 기준 CSV · 준비 스텝 블록",
            "유지 구간 기준 CSV · 응답 시간 기준 줄",
            "유지 구간 기준 XLSX · 시트 구성",
            "유지 구간 기준 XLSX · 요약 시트",
            "유지 구간 기준 XLSX · 스텝 시트",
            "유지 구간 기준 XLSX · 준비 스텝 시트",
            "유지 구간 기준 XLSX · 초별 값 시트",
            "유지 구간 기준 XLSX · 상태 코드 시트",
        ]
    );
}
```

(`exports_test.rs`의 `report()`에는 `windows`·`status_distribution`·`basis`가 없다 — 그래서 「초별 값 시트」·「상태 코드 시트」는 `no_rows_item` 줄로 나오고 「분기 시트」·「다른 기준 시트」 줄은 없다. 이 테스트는 순서만 본다.)

```rust
#[test]
fn xlsx_unreadable_keeps_csv_rows() {
    use handicap_verify::exports::{
        REASON_XLSX_TOO_BIG, REASON_XLSX_TOO_MANY_CELLS, REASON_XLSX_TOO_MUCH_TEXT, REASON_XLSX_UNREADABLE,
    };
    assert_eq!(
        [REASON_XLSX_UNREADABLE, REASON_XLSX_TOO_BIG, REASON_XLSX_TOO_MANY_CELLS, REASON_XLSX_TOO_MUCH_TEXT],
        ["XLSX를 열지 못함", "풀린 크기가 상한을 넘음", "XLSX 칸이 너무 많음", "XLSX 글자가 너무 많음"]
    );
    for (xlsx, reason) in [
        (Err("HTTP 500".to_string()), "HTTP 500"),
        (Ok(b"{\"error\":\"x\"}".to_vec()), REASON_XLSX_UNREADABLE),
        (Ok(Vec::new()), REASON_XLSX_UNREADABLE),
    ] {
        let mut f = file("", Ok(CSV));
        f.xlsx = xlsx;
        let out = export_items(&[f], None, true, true);
        let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "CSV · 스텝 표와 전체 줄", "CSV · 준비 스텝 블록", "CSV · 응답 시간 기준 줄",
                "CSV · 전체 줄의 최대", "CSV · 전체 줄의 잘림 표시", "XLSX · 파일을 읽지 못함",
            ],
            "{reason}"
        );
        let x = out.items.last().unwrap();
        assert_eq!((x.verdict, x.note.as_deref()), (Verdict::Mismatch, Some(reason)));
        assert!(x.measured.is_nan());
        assert!(out.items[..3].iter().all(|i| i.verdict == Verdict::Match));
    }
}

#[test]
fn case_checks_are_capped() {
    // 스텝 5,000개: CSV가 기다리는 칸이 5,001 × 11 = 55,011개다.
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let mut csv = String::from(head);
    let mut steps = Vec::new();
    for i in 0..5000 {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
        steps.push(serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }));
    }
    csv.push_str("*,5000,0,,,,,,,,,\n");
    let r = serde_json::json!({ "summary": { "count": 5000, "errors": 0 }, "steps": steps, "sample": { "default": "all" } });
    let f = ExportFile {
        basis: "",
        csv: Ok(csv.into_bytes()),
        xlsx: Err("HTTP 404".to_string()),
        report: Arc::new(r),
        other: None,
    };
    let out = export_items(&[f], None, false, true);
    assert_eq!(out.items[0].cells, Some(55_011));
    assert_eq!(out.items[0].verdict, Verdict::Match);
    assert_eq!(out.checks.len(), MAX_CASE_CHECKS + 1);
    let rest = out.checks.last().unwrap();
    assert_eq!((rest.row.as_str(), rest.got.as_str(), rest.same), ("보이지 않은 나머지", "5011", false));
}
```

`crates/controller/tests/measurement_truth_test.rs`의 `short_suite_matches_truth`에서 「내보낸 파일」 줄 이름 목록(`want`)을 바꾼다:

```rust
        let want: &[&str] = if c.id == "steady" {
            &[
                "run 전체 기준 CSV · 스텝 표와 전체 줄",
                "run 전체 기준 CSV · 응답 시간 기준 줄",
                "run 전체 기준 XLSX · 시트 구성",
                "run 전체 기준 XLSX · 요약 시트",
                "run 전체 기준 XLSX · 스텝 시트",
                "run 전체 기준 XLSX · 초별 값 시트",
                "run 전체 기준 XLSX · 상태 코드 시트",
                "run 전체 기준 XLSX · 다른 기준 시트",
                "유지 구간 기준 CSV · 스텝 표와 전체 줄",
                "유지 구간 기준 CSV · 응답 시간 기준 줄",
                "유지 구간 기준 XLSX · 시트 구성",
                "유지 구간 기준 XLSX · 요약 시트",
                "유지 구간 기준 XLSX · 스텝 시트",
                "유지 구간 기준 XLSX · 초별 값 시트",
                "유지 구간 기준 XLSX · 상태 코드 시트",
                "유지 구간 기준 XLSX · 다른 기준 시트",
            ]
        } else {
            &[
                "CSV · 스텝 표와 전체 줄",
                "CSV · 응답 시간 기준 줄",
                "XLSX · 시트 구성",
                "XLSX · 요약 시트",
                "XLSX · 스텝 시트",
                "XLSX · 초별 값 시트",
                "XLSX · 상태 코드 시트",
            ]
        };
```

(짧은 판 여섯 시험에는 준비 스텝·분기가 없다 — `grep -n 'setup\|type: if' crates/verify/src/cases.rs`와 `suite(Suite::Short)`의 id 목록으로 본다. 그 아래의 「모두 일치 · `cells` > 0」 단언은 그대로 둔다.)

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test exports_test`
Expected: 컴파일 실패(`ExportFile`에 `xlsx` 없음).

- [ ] **Step 3: `exports.rs`의 `ExportFile`·`export_items`·사유 상수를 고친다**

- [ ] **Step 4: `driver.rs`가 `report.xlsx`를 받고 `Arc`로 리포트를 나누고 `second_frame`을 넘기게 한다**

- [ ] **Step 5: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0.

Run: `cargo build -p handicap-worker`, 이어서 `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: 종료 코드 0 — 짧은 판 여섯 시험 모두에서 CSV·XLSX 줄이 「일치」.

여기서 XLSX 줄이 「불일치」로 나오면 **고치려 들지 말고 멈춘다.** `details`의 글(어느 줄·어느 칸·두 값)을 그대로 보고한다. 검증 도구의 규칙이 spec과 다르게 쓰였는지, 컨트롤러의 파일이 리포트와 실제로 다른지를 orchestrator가 가른다. `rps` 칸이 어긋나면 허용 폭을 넣지 않는다(spec R14).

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 6: 커밋**

`git add crates/verify/src/exports.rs crates/verify/src/driver.rs crates/verify/tests/exports_test.rs crates/controller/tests/measurement_truth_test.rs`, 메시지 `feat(verify): 시험마다 report.xlsx를 받아 CSV 줄 뒤에 붙이기 (verify-export B4)`.

---

### Task 5: 보고서 글

**Files:**
- Modify: `crates/verify/tests/report_test.rs`
- Modify: `crates/verify/src/report.rs`

**Interfaces:**
- Consumes: `exports_xlsx::compare_xlsx`, `exports::unreadable_item`. 줄을 그리는 코드는 바꾸지 않는다 — XLSX 줄은 조각 A의 묶음 줄과 같은 모양(`cells`·`details`·`note`)이라 그대로 그려진다.
- Produces: 보고서 글 셋.

**글(통째로 바꾼다 — 조각 A가 넣은 글의 자리):**

- `confirmed_extra`에 붙이는 문장: ` 내려받은 CSV·XLSX의 숫자가 리포트의 값과 같았다.`
- 「측정 정의」의 `내보낸 파일` 항목:
  `시험마다 그 run의 CSV와 XLSX를 내려받아 같은 기준의 리포트 값과 칸 하나하나 맞댄다. 허용 폭은 없다. 행 하나는 파일의 한 묶음(XLSX는 시트 하나)이고 값은 어긋난 칸 수이다. 리포트에 있는 줄이 파일에 없거나 리포트에 없는 줄이 파일에 있어도 어긋난 칸으로 센다. XLSX는 숫자 칸의 값이 리포트 값과 비트까지 같아야 하고, 숫자여야 할 칸에 글자가 들어 있으면 어긋난 칸이다. 「시트 구성」 행은 있어야 하는 시트와 파일의 시트 이름을 맞댄다. 진단·계단 시트는 있고 없음만 본다. 초별 값 시트의 초는 시험의 첫 초부터 센 번호로 적고, 유지 구간의 두 끝은 값 대신 리포트 값과의 차이만 적는다. 파일은 늘 그 run의 기본 표본 기준이고, 통과한 요청과 실패한 요청을 나눠 기록한 run(이 도구가 만드는 run은 모두 그렇다)에서 기본 표본은 통과한 요청이다. 맞댄 칸 하나하나는 --dump-exports를 주면 exports-<시험 id>.csv에 남는다.`
- `export_phrase`(내보낸 파일 줄이 하나라도 있을 때):
  `비교 내보내기·계단 내보내기·진단 내보내기·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)`
  하나도 없을 때의 글(`CSV·XLSX·인쇄 숫자와 리포트 API의 일치`)은 그대로 둔다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `report_test.rs`

`export_texts`의 단언 셋을 위 글로 바꾼다(옛 글 `XLSX·비교 내보내기…`·` 내려받은 CSV의 숫자가 리포트의 값과 같았다.`는 `!contains`로 본다). 그리고 새 테스트:

```rust
fn xlsx_rows() -> Vec<Item> {
    use handicap_verify::exports_xlsx::compare_xlsx;
    use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
    let t = |s: &str| Some(XCell::Text(s.to_string()));
    let n = |v: f64| Some(XCell::Num(v));
    let report = serde_json::json!({
        "summary": { "count": 2, "errors": 0, "rps": 1.0, "duration_seconds": 2 },
        "steps": [{ "step_id": "01HX0000000000000000000011", "count": 2, "error_count": 0 }],
        "windows": [{ "ts_second": 1_700_000_000_i64, "step_id": "01HX0000000000000000000011",
                      "count": 2, "error_count": 0, "p50_ms": 1, "p95_ms": 1, "p99_ms": 1, "capped": false }],
        "status_distribution": { "200": 2 },
        "validity": { "level": "ok", "reasons": [] },
        "sample": { "default": "all" }
    });
    let sheets = [
        ("Summary", vec![
            vec![t("count"), n(2.0)], vec![t("errors"), n(0.0)], vec![t("rps"), n(1.0)],
            vec![t("duration_seconds"), n(2.0)],
            vec![t("p50_ms")], vec![t("p90_ms")], vec![t("p95_ms")], vec![t("p99_ms")], vec![t("mean_ms")],
            vec![t("min_ms")], vec![t("max_ms")], vec![t("stdev_ms")], vec![t("capped")],
            vec![t("validity_level"), t("ok")], vec![t("validity_reason_kinds")],
            vec![t("latency_sample"), t("all")],
        ]),
        ("Steps", vec![
            ["step_id", "count", "error_count", "min_ms", "mean_ms", "p50_ms", "p90_ms", "p95_ms", "p99_ms", "max_ms", "stdev_ms", "capped"]
                .iter().map(|s| t(s)).collect(),
            vec![t("01HX0000000000000000000011"), n(3.0), n(0.0)],
            vec![t("<script>x</script>"), n(1.0), n(0.0)],
            vec![t("*"), n(2.0), n(0.0)],
        ]),
        ("Windows", vec![
            ["ts_second", "step_id", "count", "error_count", "p50_ms", "p95_ms", "p99_ms", "mean_ms", "capped"]
                .iter().map(|s| t(s)).collect(),
            vec![n(1_700_000_000.0), t("01HX0000000000000000000011"), n(2.0), n(0.0), n(1.0), n(1.0), n(9.0), None, Some(XCell::Bool(false))],
        ]),
        ("Status", vec![vec![t("status"), t("count")], vec![t("200"), n(2.0)]]),
    ];
    let book = XBook {
        names: sheets.iter().map(|(name, _)| name.to_string()).collect(),
        sheets: sheets.into_iter().map(|(name, rows)| (name.to_string(), XSheet::from_rows(rows))).collect(),
    };
    let frame = handicap_verify::compare::SecondFrame { base: 1_700_000_000, span: 1_699_999_940..=1_700_000_060 };
    let mut rows = compare_xlsx(&book, &report, None, Some(&frame), "", false, false).items;
    rows.push(handicap_verify::exports::unreadable_item("XLSX", "", "풀린 크기가 상한을 넘음"));
    rows
}

#[test]
fn xlsx_rows_render() {
    let html = /* xlsx_rows()를 시험 하나의 줄 끝에 붙인 결과의 render_html — export_section_rows와 같은 도우미로 */;
    assert!(html.contains("XLSX · 시트 구성"));
    assert!(html.contains("맞댄 칸 9"));
    assert!(html.contains("<div class=\"note\">01HX0000000000000000000011 · count: 파일 3, 리포트 2</div>"));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;: 리포트에 없는 줄"));
    assert!(!html.contains("<script>x</script>"));
    assert!(html.contains("<div class=\"note\">0초 · 01HX0000000000000000000011 · p99_ms: 파일 9, 리포트 1</div>"));
    assert!(!html.contains("1700000000"));
    assert!(html.contains("XLSX · 파일을 읽지 못함"));
    assert!(html.contains("풀린 크기가 상한을 넘음"));
}

#[test]
fn xlsx_rows_in_raw_json() {
    let raw = /* 같은 결과의 raw_json */;
    let text = serde_json::to_string(&raw).unwrap();
    assert!(!text.contains("1700000000"));
    let items = raw["cases"][0]["items"].as_array().unwrap();
    let steps = items.iter().find(|i| i["label"] == "XLSX · 스텝 시트").unwrap();
    assert_eq!(steps["cells"], 22);
    assert_eq!(steps["details"].as_array().unwrap().len(), 2);
}
```

`/* … */` 자리는 이 파일의 `export_section_rows`·`export_rows_in_raw_json`이 쓰는 도우미로 채운다(`grep -n 'fn export_' -A 12 crates/verify/tests/report_test.rs`).

표본 보고서(`VERIFY_SAMPLE_OUT` 테스트)에도 XLSX 줄을 넣는다: 조각 A가 내보낸 파일 줄을 넣은 시험에 「일치」 XLSX 묶음 줄 넷, 어긋난 칸이 25개인 XLSX 묶음 줄 하나(덧말 20줄 + 「보이지 않은 나머지 5칸」 — 그 가운데 한 줄은 64자를 꽉 채운 글자 값, 한 줄은 `basis_window_start_ms · 값: 리포트 값과의 차이 -60000ms`), 「XLSX · 파일을 읽지 못함」 한 줄. 줄은 `compare_xlsx`·`unreadable_item`으로 만든다(손으로 `Item`을 짓지 않는다).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test report_test export_texts`
Expected: 실패(옛 글).

- [ ] **Step 3: `report.rs`의 글 셋을 바꾼다**

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 종료 코드 0. `xlsx_rows_render`·`xlsx_rows_in_raw_json`은 `report.rs`를 고치지 않아도 통과해야 한다(줄을 그리는 코드는 조각 A 것이다) — 실패하면 그리는 코드를 고치기 전에 멈춰 보고한다.

Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: 종료 코드 0.

- [ ] **Step 5: 커밋**

`git add crates/verify/src/report.rs crates/verify/tests/report_test.rs`, 메시지 `feat(verify): 보고서 글에 XLSX 맞대기 반영 (verify-export B5)`.

---

### Task 6: 실제 `report_to_xlsx`와 맞대기 · 문서

**Files:**
- Modify: `crates/controller/tests/measurement_truth_test.rs`
- Modify: `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`, `docs/superpowers/specs/2026-12-07-verify-export-design.md`

**Interfaces:**
- Consumes: `handicap_controller::export::report_to_xlsx(&ReportJson, Option<&ReportJson>) -> Vec<u8>`, `handicap_verify::xlsx_read::read_xlsx`, `handicap_verify::exports_xlsx::compare_xlsx`, `handicap_verify::compare::SecondFrame`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `measurement_truth_test.rs`

spec R25 ②: 짧은 판에 없는 모양(준비 스텝 · 분기 · 진단 · 유지 구간과 반대 기준 · 60초 넘는 값)을 담은 리포트 둘(run 전체 기준, 유지 구간 기준)을 JSON으로 짓고 `ReportJson`으로 읽어 컨트롤러의 `report_to_xlsx`에 넣는다. 같은 두 리포트를 `serde_json::to_value`로 되돌린 것과 그 바이트를 검증 도구에 넣는다.

```rust
/// (run 전체 기준, 유지 구간 기준)
fn xlsx_fixtures() -> (handicap_controller::report::ReportJson, handicap_controller::report::ReportJson) {
    // Step 3에서 채운다.
    todo!()
}

#[test]
fn real_report_to_xlsx_matches_verify() {
    use handicap_verify::compare::SecondFrame;
    use handicap_verify::exports_xlsx::compare_xlsx;
    use handicap_verify::xlsx_read::read_xlsx;
    let (whole, steady) = xlsx_fixtures();
    let frame = SecondFrame { base: 1_700_000_000, span: 1_699_999_940..=1_700_000_061 };
    let (jw, js) = (serde_json::to_value(&whole).unwrap(), serde_json::to_value(&steady).unwrap());

    let bytes = handicap_controller::export::report_to_xlsx(&whole, Some(&steady));
    let book = read_xlsx(&bytes).expect("컨트롤러가 낸 XLSX를 읽는다");
    assert_eq!(
        book.names,
        ["Summary", "Steps", "Setup", "Windows", "Status", "Branches", "Insights", "Other basis"]
    );
    let items = compare_xlsx(&book, &jw, Some(&js), Some(&frame), "whole", true, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 XLSX · 시트 구성",
            "run 전체 기준 XLSX · 요약 시트",
            "run 전체 기준 XLSX · 스텝 시트",
            "run 전체 기준 XLSX · 준비 스텝 시트",
            "run 전체 기준 XLSX · 초별 값 시트",
            "run 전체 기준 XLSX · 상태 코드 시트",
            "run 전체 기준 XLSX · 분기 시트",
            "run 전체 기준 XLSX · 다른 기준 시트",
            "run 전체 기준 XLSX · 전체 줄의 최대",
            "run 전체 기준 XLSX · 전체 줄의 잘림 표시",
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }

    // 유지 구간 기준 파일: 다른 기준 시트가 run 전체 값을 담는다.
    let bytes = handicap_controller::export::report_to_xlsx(&steady, Some(&whole));
    let book_s = read_xlsx(&bytes).unwrap();
    let items = compare_xlsx(&book_s, &js, Some(&jw), Some(&frame), "steady", false, false).items;
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }

    // 리포트 쪽 값 하나를 바꾸면 그 묶음만 불일치다.
    let only_bad = |report: &serde_json::Value, other: &serde_json::Value, label: &str| {
        let items = compare_xlsx(&book, report, Some(other), Some(&frame), "whole", true, false).items;
        let bad: Vec<&str> = items.iter().filter(|i| i.verdict != Verdict::Match).map(|i| i.label.as_str()).collect();
        assert_eq!(bad, [label]);
    };
    let mut r = jw.clone();
    let rps = r["summary"]["rps"].as_f64().unwrap();
    r["summary"]["rps"] = serde_json::json!(f64::from_bits(rps.to_bits() + 1));
    only_bad(&r, &js, "run 전체 기준 XLSX · 요약 시트");
    let mut r = jw.clone();
    r["windows"][0]["p99_ms"] = serde_json::json!(59_999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 초별 값 시트");
    let mut r = jw.clone();
    r["status_distribution"]["200"] = serde_json::json!(r["status_distribution"]["200"].as_u64().unwrap() + 1);
    only_bad(&r, &js, "run 전체 기준 XLSX · 상태 코드 시트");
    let mut r = jw.clone();
    r["if_breakdown"][0]["branches"][0]["count"] = serde_json::json!(999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 분기 시트");
    let mut r = jw.clone();
    r["setup"]["steps"][0]["status_counts"]["200"] = serde_json::json!(999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 준비 스텝 시트");
    let mut o = js.clone();
    o["steps"][0]["count"] = serde_json::json!(o["steps"][0]["count"].as_u64().unwrap() + 1);
    only_bad(&jw, &o, "run 전체 기준 XLSX · 다른 기준 시트");
}
```

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-controller --test measurement_truth_test real_report_to_xlsx_matches_verify`
Expected: `todo!()`에서 패닉.

- [ ] **Step 3: `xlsx_fixtures`를 채운다**

두 리포트는 `serde_json::json!`으로 짓고 `serde_json::from_value::<ReportJson>`으로 읽는다(이 파일의 `export_fixture`가 같은 방식이다 — 필수 칸은 거기서 본다). 구조체의 필수 칸은 `crates/controller/src/report.rs`·`steady.rs`·`validity.rs`·`insights.rs`·`latency_stats.rs`의 정의에서 읽는다. `from_value`가 실패하면 그 오류 글이 빠진 칸 이름을 알려 준다 — 그 칸을 채운다. 담아야 하는 값:

run 전체 기준(`whole`):

- `summary`: `count` 30·`errors` 13·`rps` 10.5·`duration_seconds` 3, `stats.max_us` 60,000,000·`stats.capped` 참(나머지 통계는 `export_fixture`의 값).
- 스텝 둘: 첫째 `count` 20·`error_count` 3·`stats` 있음, 둘째 `count` 10·`error_count` 10·`stats` 있음(통과한 요청이 없어 파일에서 빈 칸).
- `windows` 셋: (1,700,000,000, 첫째 스텝, `count` 20·`error_count` 3·`p50_ms` 2·`p95_ms` 5·`p99_ms` 70,000·`mean_us` 2,500·`capped` 거짓) · (1,700,000,000, 둘째 스텝, `count` 10·`error_count` 10, ms 셋은 0) · (1,700,000,001, 첫째 스텝, `count` 5·`error_count` 0·`p50_ms` 1·`p95_ms` 2·`p99_ms` 3·`mean_us` 없음·`capped` 참). `status_counts`는 `{}`.
- `status_distribution`: `{"200": 17, "500": 13}`.
- `if_breakdown`: if 노드 하나에 분기 둘(`then` 4, `none` 1).
- `insights`: 항목 하나(종류는 아무것이나 — `Insights` 시트가 생기는지만 본다).
- `validity`: `level` `limited`, `reasons` 둘(`kind` `a`·`b` — 쉼표로 이은 글자 `a,b`).
- `basis`: `selected` `whole`·`default` `steady`·`state` `measured`·`config` `ramp_seconds` 1·`hold_seconds` 2·`discard_seconds` 0·`window` (`start_ms` 1,700,000,001,000 · `end_ms` 1,700,000,003,000 · `measured_seconds` 2)·`t0_estimated` 거짓·`dropped_whole_run` 거짓.
- `sample`: `selected`·`default` 모두 `passed`, `split` 참. `latency_basis.selected`: `body`.
- `setup`: `ok` 5·`failed` 1·`interrupted` 0, 스텝 하나(`count` 6·`errors` 1·`p50_ms` 12·`p95_ms` 70,000·`max_ms` 70,000·`status_counts` `{"0": 1, "200": 5}`·`failure_kinds` `{"timeout": 1}`).
- `scenario_yaml`: 준비 스텝의 이름이 읽히는 시나리오(`Setup` 시트의 `name` 칸이 쓰이게). 읽히는 YAML을 짓기 번거로우면 빈 글자로 두고 그 사실을 보고에 적는다(`name` 칸은 맞대지 않는다).

유지 구간 기준(`steady`): 위와 같되 `summary` `count` 12·`errors` 2·`rps` 6.0·`duration_seconds` 2·`stats.max_us` 7,001·`capped` 거짓, 스텝 `count` 8·`error_count` 1과 `count` 4·`error_count` 1, `basis.selected` `steady`, `windows`는 셋째 줄 하나만, `status_distribution` `{"200": 10, "500": 2}`.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo test -p handicap-controller --test measurement_truth_test real_report_to_xlsx_matches_verify`
Expected: PASS.

여기서 「불일치」가 나오면 **검증 도구의 규칙이나 테스트의 기대값을 고쳐 맞추지 말고 멈춘다** — 실제 내보내기 코드와 spec이 적은 약속이 다르다는 뜻이다. `details`를 그대로 보고한다.

- [ ] **Step 5: 문서를 쓴다**

`docs/dev/measurement-verification.md` 7절:

- 제목을 `## 7. 내보낸 파일(verify-export)`로 바꾸고, 「무엇을 맞대는가」의 끝 문장 「이번 조각은 CSV만 다룬다(XLSX는 조각 B).」를 「`report.xlsx`도 같은 방식으로 받아 시트마다 맞댄다.」로 바꾼다.
- 「묶음과 칸을 맞대는 약속」에 XLSX 묶음 여덟의 표(spec R5의 XLSX 줄 + D8)와 XLSX 칸의 약속 표를 더한다: 숫자 칸(비트까지 같음, 글자 칸의 숫자는 불일치, 2^53 초과·유한하지 않은 값은 불일치) · 통계 칸(`u as f64 / 1000.0`) · 빈 칸(칸이 없어야 한다 — `validity_reason_kinds`·`status_counts`) · 정수 ms 칸과 60초 자르기(`Setup`·`Windows`) · `Windows`의 `mean_ms` · `status_counts`(맵으로 읽어 비교) · 실패 종류 표 · `Other basis`의 기준 이름과 모양 · `over60`의 XLSX 줄 둘 · 맞대지 않는 `name` 칸.
- 「읽지 못한 파일」에 XLSX의 사유 넷(`XLSX를 열지 못함` · `풀린 크기가 상한을 넘음` · `XLSX 칸이 너무 많음` · `XLSX 글자가 너무 많음`)과 상한(풀린 크기 256 MiB — 항목을 실제로 풀어 센다 · 시트가 아닌 항목 하나에 16 MiB · 글자 칸의 바이트 합 64 MiB · `PK\x03\x04`로 시작하지 않으면 열지 않는다 · 칸 4,000,000개 · 자리 1,048,576줄 × 64칸 밖의 칸은 담지 않고 센다 · 리포트 `windows` 100,000줄), `calamine`의 패닉도 「열지 못함」이라는 것, 읽는 시트 일곱(`Insights`·`Stairs`는 열지 않는다)을 적는다.
- 「어긋난 칸을 보는 법」에 칸 글자의 약속(공유 정본 1의 표), `Windows` 줄의 이름(「n초 · 스텝」·「범위 밖의 초」), 유지 구간 두 끝의 가림, 덤프의 시험당 50,000칸 상한을 더한다. `file` 칸의 값에 `xlsx`를 더한다.
- 「실제 내보내기 함수와의 대조」에 `real_report_to_xlsx_matches_verify`를 더한다.
- 「보지 않는 것」에서 「XLSX(조각 B)·」를 지우고 「XLSX의 진단·계단 시트의 내용, `Setup` 시트의 `name` 칸」을 더한다.
- 새 소절 `### 실측(조각 B)`를 「보지 않는 것」 앞에 두고 `<!-- 실측: Task 7 -->` 한 줄로 비워 둔다.

`crates/verify/CLAUDE.md`에 두 줄을 더한다:

- `**XLSX는 형까지 맞댄다 — 칸을 「형을 담은 글자」(`cell_text`)로 바꿔 조각 A의 `Bundle`에 넣는다** — 숫자는 가장 짧은 십진 글자(같은 글자 = 같은 비트), 글자는 따옴표로 싼다. `rps`를 포함해 숫자 칸에 허용 폭을 넣지 않는다. `CellCheck`는 `CellCheck::new`로만 만든다(`clip_text`를 거친다). (verify-export B)`
- `**XLSX는 대상이 준 zip이다 — 열기 전에 항목을 실제로 풀어 크기를 세고(`inflated_size`, 적힌 크기는 읽지 않는다), `worksheet_range`·`next_formula`를 부르지 않으며, 읽기 전체를 `catch_unwind`로 감싼다** — `calamine` 0.26은 공유 문자열 번호와 칸 자리를 검사 없이 계산한다. `Windows`의 초와 유지 구간의 두 끝은 보고서·덤프에 값으로 적지 않는다(초 번호·차이만). (verify-export B)`

`docs/superpowers/specs/2026-12-07-verify-export-design.md`:

- 머리 `상태` 줄에 「조각 B(XLSX) 구현 — plan `docs/superpowers/plans/2026-12-08-verify-export-b.md`」를 더한다.
- R4의 사유 글 목록에 「XLSX 칸이 너무 많음」·「XLSX 글자가 너무 많음」을 더하고, R21 끝에 한 문장을 더한다: 「읽는 시트의 칸 합이 4,000,000개(`MAX_XLSX_CELLS`, 값만 올리면 되는 상수)를 넘으면 읽지 않고 R4로 낸다(조각 B plan D1).」 R20 끝에도 한 문장을 더한다: 「바이트가 zip 서명으로 시작하지 않으면 열지 않고, 시트가 아닌 항목은 하나에 16 MiB까지만 풀며, 글자 칸의 바이트 합은 64 MiB까지만 담는다(조각 B plan D9–D11).」

- [ ] **Step 6: 커밋**

`git add crates/controller/tests/measurement_truth_test.rs docs/dev/measurement-verification.md crates/verify/CLAUDE.md docs/superpowers/specs/2026-12-07-verify-export-design.md`, 메시지 `test(verify): 실제 report_to_xlsx와 맞대기, 문서 (verify-export B6)`.

---

### Task 7: 실측 · 라이브 · 모양 (orchestrator가 직접 한다 — subagent에 넘기지 않는다)

**Files:**
- Modify: `docs/dev/measurement-verification.md`(실측 숫자)

- [ ] **Step 1: 전체 판 3번** — `just verify-measurement --out <스크래치 폴더>/export-b-1`(2·3도). 각각 종료 코드 0, 터미널 한 줄의 항목 수가 세 번 같은지, 내보낸 파일 줄이 모두 「일치」인지(`raw.json`에서 `section`이 「내보낸 파일」인 항목의 `verdict`를 센다). 길이(초)를 적는다. 한 번은 `--dump-exports`를 준다. 지금 값은 875항목 · 501초다.

  어긋나면 덮지 않고 멈춰 `exports-<시험 id>.csv`와 함께 사용자에게 보고한다(spec R27).

- [ ] **Step 2: `--dump-exports` 결과를 연다** —
  - `exports-over60.csv`: `file`이 `xlsx`인 줄에서 묶음 「스텝 시트」의 `*` 줄 `max_ms`가 `60000`·`capped`가 `true`(US5). 보고서의 `over60` 시험에 「XLSX · 전체 줄의 최대」·「XLSX · 전체 줄의 잘림 표시」가 「일치」.
  - `exports-steady.csv`: `file` `xlsx`·`basis` `whole`과 `steady` 둘 다에 묶음 「다른 기준 시트」가 있다(US3). 두 기준의 「다른 기준 시트」 `count` 값이 서로 다르고 각각 반대 기준의 「스텝 시트」 `*` 줄 `count`와 같다.
  - `exports-setup.csv`: 묶음 「준비 스텝 시트」의 줄이 있다. 분기 시험(`grep -n 'type: if' crates/verify/src/cases.rs`로 id를 본다)의 덤프에 묶음 「분기 시트」가 있다.
  - 모든 덤프와 `report.html`·`raw.json`에 절대 시각·호스트 이름·경로가 없는지 `grep`으로 본다(이 PC의 호스트 이름·사용자 이름·`/Users/`·`/private/`·`127.0.0.1`·`17[0-9]{8}`).
  - 덤프 파일마다 줄 수를 세어 가장 큰 값을 적는다(`MAX_CASE_CHECKS` 50,000 아래인지).

- [ ] **Step 3: 짧은 판 5번** — `cargo nextest run -p handicap-controller --test measurement_truth_test`를 5번. 모두 종료 코드 0.

- [ ] **Step 4: 붙기 방식 한 번** — 워크트리 자체 릴리즈 바이너리로 컨트롤러를 띄우고(`./target/release/controller --db <스크래치>/attach.db --rest 127.0.0.1:<빈 포트> --grpc 127.0.0.1:<빈 포트> --worker-bin target/release/worker` — 포트는 `lsof`로 빈 것을 확인) `./target/release/handicap-verify --controller http://127.0.0.1:<포트> --suite short --dump-exports --out <스크래치 폴더>/export-b-attach`. 내보낸 파일 줄이 「일치」. 이어서 그 run들의 `report.xlsx`를 `curl`로 하나 받아 `unzip -l`의 풀린 크기 합을 적는다. 끝나면 `pgrep -f "target/release/controller --db <스크래치>/attach.db"`로 내 프로세스만 끈다.

- [ ] **Step 5: 되돌려 확인(라이브, US4)** — `crates/controller/src/export.rs`의 `write_steps_table`에서 스텝 줄의 `st.count as f64`를 Edit으로 `(st.count + 1) as f64`로 바꾸고 릴리즈 빌드해 짧은 판을 띄우기 방식으로 돌린다. 기대: 종료 코드 1, 모든 시험의 「XLSX · 스텝 시트」가 「불일치」(`steady`는 두 기준 모두, 그리고 같은 함수를 쓰는 「XLSX · 다른 기준 시트」도), CSV 줄과 다른 XLSX 줄은 「일치」, 덧말에 `count: 파일 <n+1>, 리포트 <n>`. Edit으로 되돌리고 `git diff --stat crates/controller/src`가 비었는지 본 뒤 다시 빌드한다. **커밋하지 않는다.**

- [ ] **Step 5b: 패닉 글이 새지 않는지(D6)** — Task 1의 `read_survives_bad_shared_string_index`가 만드는 것과 같은 깨진 XLSX(공유 문자열 번호가 없는 번호)를 돌려주는 가짜 대상으로 `handicap-verify`를 돌릴 길이 없으면, 스크래치 Rust 예제 하나(`crates/verify/examples/`에 두지 말고 스크래치패드의 작은 크레이트)에서 `install_quiet_panic_hook()` 뒤에 `read_xlsx(깨진 바이트)`를 불러 stderr에 `panicked`·`.cargo`가 한 글자도 없는지, 훅을 달지 않으면 찍히는지를 본다. 결과를 실측 절에 적는다.

- [ ] **Step 6: 모양** — Step 1의 `report.html` 하나와 Step 5의 불일치 보고서, 표본 보고서(`VERIFY_SAMPLE_OUT=<폴더> cargo test -p handicap-verify --test report_test -- --ignored`)를 인쇄 규칙을 입힌 폭 718px 창과 화면 규칙 폭 718px·1,280px 창에서 연다. 잰다: `scrollWidth > clientWidth`인 칸 수, 판 오른쪽을 넘는 요소 수, 표 수와 가장 많은 행 수, 덧말 20줄 + 나머지 줄의 높이. 가장 긴 줄 이름(「유지 구간 기준 XLSX · 다른 기준 시트」)이 든 줄의 높이와 넘침을 따로 잰다. 넘치면 멈춰 보고한다(새 CSS는 목업부터).

- [ ] **Step 7: 문서에 실측을 적는다** — `docs/dev/measurement-verification.md`의 `<!-- 실측: Task 7 -->` 자리에: 전체 판 3번의 항목 수·일치 수·길이, 덤프의 칸 수와 가장 큰 덤프, 짧은 판 5번의 결과, 붙기 방식 결과, 되돌려 확인의 종료 코드와 덧말 한 줄, 모양을 잰 숫자, 풀린 크기 실측. 지금 값(875항목 · 501초)과의 차이를 적는다. 1절·2절에 「전체 판 … 항목」 숫자가 있으면 새 값으로 고친다.

- [ ] **Step 8: 커밋**

`git add docs/dev/measurement-verification.md`, 메시지 `docs(verify): 내보낸 XLSX 실측값 (verify-export B7)`.

---

## 마무리에서 할 것 (`/finish-slice` — task가 아니다)

- `security-reviewer`를 grep 결과와 상관없이 돌린다(spec §7 — 남의 Handicap이 준 zip을 여는 새 자리). 초점: 풀린 크기 세기가 적힌 크기에 기대지 않는가 · `calamine`이 파일을 열 때 잡는 메모리(공유 문자열·`xl/styles.xml`·관계 파일) · `zip` 2.4.2가 중앙 목록을 읽으며 미리 잡는 자리(`src/read.rs`) · `catch_unwind` 밖에서 패닉할 길 · 보고서·덤프에 절대 시각이 새는 길.
- roadmap §B에 적는다: 이 plan의 D1–D11(비용과 되돌리는 법) · §B119 (2)의 두 물음(덤프 메모리·`CellCheck` 생성자)과 (3)의 리포트 복제가 풀렸다는 것 · ③c의 다음 슬라이스 둘(비교 내보내기 → 인쇄).
- 이 조각의 결과(`raw.json`)를 `scripts/measurement-tolerances.py`에 넣지 않는다 — 허용 폭 상수가 없다. 스크립트는 소제목 「내보낸 파일」 줄을 이미 뺀다(조각 A).
- `MIN_VERSION`은 올리지 않는다 — `report.xlsx` 주소는 v0.19.0에 있다(`git show v0.19.0:crates/controller/src/app.rs | grep -n 'report.xlsx'` → 76행).
