# verify-insights — 측정 검증 ③c: 진단 내보내기 네 곳과 리포트의 일치

- 유형: `platform`
- 날짜: 2026-12-09
- 상태: 완료(코드 `02a34815`..`402bbdd5`, 2026-12-09). 판단·연기는 roadmap §B123. 구현 중 정한 것 하나: run 하나 진단 CSV의 끝 줄은 리포트의 `latency_basis`가 `null`이 아니면 기다린다(R11의 「있을 때」 — `report.csv`와 같은 기준).
- 출처: roadmap §A20 ③c의 남은 조각(run 하나의 CSV·XLSX → 비교 내보내기 → **진단 네 곳** → 인쇄). §B122 (1).
- 사용자 결정(2026-12-08): 진단 네 곳은 작은 조각 하나로 묶는다. (2026-12-09): US 넷과 「새 시험을 더하지 않는다 — 드문 진단의 칸은 컨트롤러 쪽 실제 파일 테스트로」 방향 승인(「누락된 거 없으면 제안대로 진행하자」).
- 앞 단계: `docs/superpowers/specs/2026-12-07-verify-export-design.md`(「앞 spec」, 요구사항은 「앞R4」처럼 적는다)와 `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md`(「비교 spec」, 「비R12」처럼 적는다). 이 문서는 두 spec의 요구사항(읽기 상한·글자 다루기·묶음 줄 모양·덤프·run id 가림)을 그대로 이어받고 새로 더하는 것만 적는다.
- 엔진·워커·컨트롤러 본체·proto·DB·UI 변화 없음. `crates/verify`, 컨트롤러 테스트 하나(`crates/controller/tests/measurement_truth_test.rs`), 문서.
- 조각은 하나, plan도 하나다.
- 목업: 새로 만들지 않는다. 보고서는 지금 있는 모양(시험 블록 · 소제목 「내보낸 파일」 · 「기대값 0」 줄 · 줄 아래 덧말)만 쓴다(§5). 구현 중 새 CSS 규칙이 필요해지면 멈추고 목업부터 만든다.

## 사용자 스토리 (US)

- **US1**: 도입담당이 진단 CSV·XLSX의 `Insights` 시트를 근거로 건네려는 상황에서 그 내용이 리포트의 진단과 같은지 확인한다 — 성공하면 보고서에서 시험마다 run 하나의 진단 CSV와 `Insights` 시트가 리포트의 진단과 줄·칸 하나하나(XLSX는 형까지) 맞대어진 판정을 본다. 진단이 없는 run은 「CSV는 머리글만 · 시트 없음」이 맞는지 본다.
- **US2**: 도입담당이 비교 진단 CSV·비교 XLSX의 `Insights` 시트를 근거로 건네려는 상황에서 run마다의 진단이 빠짐없이 실렸는지 확인한다 — 성공하면 보고서에서 비교 시험마다 두 파일의 줄이 각 run의 리포트 진단과 맞대어진 판정을 본다.
- **US3**: 도입담당이 보고서의 「일치」를 믿으려는 상황에서 어긋남이 묻히지 않는지 확인한다 — 성공하면 진단 줄이 빠졌거나 남거나 칸이 다르거나 파일을 읽을 수 없을 때 어느 파일의 몇째 진단·어느 칸인지 적힌 「불일치」 행이 나오고 종료 코드가 0이 아니며, `--dump-exports`에 그 칸이 남는다.
- **US4**: 도입담당이 보고서가 무엇을 보지 않았는지 알려는 상황에서 「이 결과만으로 판단할 수 없는 것」을 읽는다 — 성공하면 그 글에서 진단 내보내기가 빠지고, 여전히 보지 않는 것(계단 내보내기·인쇄 숫자·시험이 내지 않은 진단 종류)이 남아 있다.

## 1. 지금 상태 (확인한 사실과 그 명령)

명령은 워크트리 루트에서 돌린다.

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 진단 CSV 주소는 둘이다: `/api/runs/{id}/report-insights.csv`·`/api/scenarios/{id}/runs/compare-insights.csv`. | `grep -n 'insights.csv' crates/controller/src/app.rs` |
| F2 | 진단 칸은 21개이고 네 곳이 같은 상수 `INSIGHT_COLUMNS`를 쓴다. v0.19.0에도 21개다. | `grep -n 'INSIGHT_COLUMNS' crates/controller/src/export.rs`, `git show v0.19.0:crates/controller/src/export.rs \| grep -n 'const INSIGHT_COLUMNS'` |
| F3 | run 하나의 진단 CSV는 `?basis=`를 받고(`report_insights_csv`가 `parse_basis`를 부른다), 표본 인자 없이 만든 리포트의 `insights`를 쓴다. 비교 진단 CSV는 `run_ids`·`baseline`을 받되 기준 run을 쓰지 않는다(리포트는 기준 인자 없이 만든다). | `grep -n 'pub async fn report_insights_csv' -A 16 crates/controller/src/api/runs.rs`, `grep -n 'pub async fn compare_insights_csv' -A 14 crates/controller/src/api/runs.rs` |
| F4 | 진단이 없어도 CSV는 머리글 줄을 쓴다. XLSX의 `Insights` 시트는 진단이 있을 때만 생긴다(비교는 run 가운데 하나라도 있을 때). | `grep -n 'pub fn report_to_insights_csv' -A 8 crates/controller/src/export.rs`, `grep -n 'set_name("Insights")' -B 3 crates/controller/src/export.rs` |
| F5 | 비교 진단 CSV와 비교 XLSX `Insights` 시트는 맨 앞에 `run_id` 칸이 붙고, 줄은 고른 run 순서대로 run마다 그 run의 진단 순서다. | `grep -n 'pub fn comparison_to_insights_csv' -A 14 crates/controller/src/export.rs`, `grep -n 'Insights: long-format' -A 16 crates/controller/src/export.rs` |
| F6 | CSV 칸의 글자: 없는 값은 빈 칸, `f64`는 `to_string()`, 정수는 `to_string()`. `step_id`·`error_kind`만 `csv_text`(`=`·`+`·`-`·`@`·탭·CR로 시작하면 앞에 `'`)를 거친다. | `grep -n 'fn insight_csv_cells' -A 40 crates/controller/src/export.rs`, `grep -n 'fn csv_text' -A 8 crates/controller/src/export.rs` |
| F7 | XLSX 칸의 형: `kind`·`severity`·`step_id`·`metric`·`status_class`·`cause`·`error_kind`는 글자(`put_text` — 32,767자에서 자르고 `'`를 붙이지 않는다), 나머지 14칸은 숫자(정수는 `as f64`), 없는 값은 칸을 쓰지 않는다. | `grep -n 'fn write_insight_xlsx_row' -A 68 crates/controller/src/export.rs`, `grep -n 'fn xlsx_text' -A 12 crates/controller/src/export.rs` |
| F8 | run 하나의 진단 CSV 끝에는 리포트에 `latency_basis`가 있을 때 빈 줄과 `latency_basis,<글자>` 줄이 붙는다. 비교 진단 CSV 끝에는 run 가운데 하나라도 있을 때 빈 줄, `run_id,latency_basis` 머리글, run마다 한 줄이 붙는다. | `grep -n 'fn append_latency_basis_block' -A 9 crates/controller/src/export.rs`, `grep -n 'pub fn comparison_to_insights_csv' -A 26 crates/controller/src/export.rs` |
| F9 | 리포트 JSON의 진단은 `kind`·`severity`가 늘 있고 나머지 19칸은 값이 없으면 키가 없다(`skip_serializing_if`). | `sed -n '/^pub struct Insight/,/^}/p' crates/controller/src/insights.rs \| grep -c skip_serializing_if`(19) |
| F10 | 검증 도구는 지금 `Insights` 시트를 열지 않고(읽는 시트 목록 `READ_SHEETS` 일곱·`COMPARE_READ_SHEETS` 다섯에 없다) 있고 없음만 본다. 진단 CSV 둘은 받지 않는다. | `grep -n 'READ_SHEETS' -A 9 crates/verify/src/xlsx_read.rs`, `grep -rn 'insights.csv' crates/verify/src`(0줄) |
| F11 | run 하나의 파일은 `export_plan`의 기준마다(유지 구간이 없으면 기준 없는 하나, 있으면 `whole`·`steady`) 받고, 그 기준의 리포트(`ExportFile::report`)와 맞댄다. 비교 파일은 기준 run마다 받고 run마다의 인자 없는 리포트와 맞댄다. | `grep -n 'pub fn export_plan' -A 22 crates/verify/src/driver.rs`, `grep -n 'pub struct CompareFile' -B 2 -A 5 crates/verify/src/exports_compare.rs` |
| F12 | 묶음 줄(`Bundle::finish`)은 맞댄 칸이 0이면 「불일치」다. | `grep -n 'self.bad == 0 && self.expected >= 1' crates/verify/src/exports.rs` |
| F13 | 보고서의 「이 결과만으로 판단할 수 없는 것」의 내보내기 구절은 네 갈래이고, 두 갈래(`(true, false)`·`(true, true)`)에 「진단 내보내기」·「XLSX의 진단·계단 시트」가 적혀 있다. 「내보낸 파일」 풀이에 「진단·계단 시트는 있고 없음만 본다」가 있다. 「비교 내보내기」 풀이는 진단을 말하지 않는다. | `grep -n '진단' crates/verify/src/report.rs`, `grep -n 'let export_phrase' -A 12 crates/verify/src/report.rs` |
| F14 | 컨트롤러 테스트의 실제 파일 테스트는 넷이다: `real_report_to_csv_matches_verify`·`real_report_to_xlsx_matches_verify`·`real_comparison_to_csv_matches_verify`·`real_comparison_to_xlsx_matches_verify`. | `grep -n '^fn real_' crates/controller/tests/measurement_truth_test.rs` |
| F15 | 전체 판(붙기 방식, 릴리즈 빌드, 2026-12-09 한 번, 1075 / 1075 일치 · 돌리지 않음 1건)의 run 29개 가운데 진단이 있는 run은 8개, 진단 종류는 셋(`status_class` 7·`error_hotspot` 7·`slowest_step` 3), 채워진 칸은 21개 가운데 9개다. 모든 run의 리포트에 `latency_basis`가 있다. | §1.1(잰 스크립트는 스크래치에만 있어 남기지 않았다 — 같은 값을 다시 얻는 명령은 없고, 잰 법만 적는다) |

### 1.1 지금 시험들이 내는 진단 (실측)

잰 법: 릴리즈 빌드의 컨트롤러를 빈 DB로 띄우고 `handicap-verify --controller http://127.0.0.1:8099`로 전체 판을 한 번 돌린 뒤, DB의 run마다 `GET /api/runs/{id}/report`(인자 없음·`?basis=whole`·`?basis=steady`)의 `insights`를 모아 셌다(인자 없는 리포트 기준). 붙기 방식이라 설정을 바꾸는 시험 하나는 돌지 않았다.

| 값 | 수 |
|---|---|
| run | 29 |
| 진단이 없는 run | 21 |
| 진단 1개 · 2개 · 3개인 run | 2 · 3 · 3 |
| 진단 줄 합 | 17 |
| 종류 | `status_class` 7 · `error_hotspot` 7 · `slowest_step` 3 |
| 채워진 키(줄 수) | `kind` 17 · `severity` 17 · `pct` 14 · `count` 14 · `step_id` 10 · `status_class` 7 · `metric` 3 · `value` 3 · `runner_up_ms` 3 |
| 한 번도 채워지지 않은 키 | 12개(`window_seconds`·`recommended`·`cause`·`recommended_workers`·`onset_second`·`achieved_per_sec`·`target_per_sec`·`error_kind`·`typical_in_flight`·`max_in_flight`·`drop_seconds`·`measured_seconds`) |
| `latency_basis`가 있는 리포트 | 29 / 29 |
| 기준에 따라 `insights`가 다른 run | 1(종류는 같고 값이 다르다) |

이 수는 한 번 잰 값이고 어떤 진단이 뜨는지는 run마다 달라질 수 있다 — 요구사항은 이 수에 기대지 않는다(R18은 리포트를 보고 기다리는 줄을 정한다). 채워지지 않은 키 12개는 R16의 실제 파일 테스트가 본다.

## 2. 접근

세 가지를 따져 봤다.

- **(가) 지금 시험에서 나온 진단만 맞대고, 진단 칸 21개를 모두 채운 모양은 컨트롤러 쪽 실제 파일 테스트로 본다 — 고른 안.** 새 run이 없어 전체 판 길이가 늘지 않고(시험마다 작은 GET 하나, 비교 시험마다 하나), 칸마다의 형·빈 칸·가드 글자는 실제 `export.rs`가 낸 바이트로 확인한다. 전체 판에서 어떤 종류의 진단이 맞대어졌는지는 그 run에 달려 있다 — 「판단할 수 없는 것」에 적는다(R13).
- (나) 진단을 일부러 내는 시험을 더한다(실패 급증·부하기 포화 등). 전체 판이 길어지고, 진단이 뜨는 조건은 타이밍에 기대어 「기다린 진단이 안 떴다」는 새 불일치 갈래가 생긴다. 내보내기는 진단을 옮겨 적을 뿐이라(F6·F7) 종류마다 다른 코드 길이 없다 — 얻는 것이 적다. 사용자 승인으로 하지 않는다.
- (다) 진단 CSV만 보고 `Insights` 시트는 계속 있고 없음만 본다. 네 곳이 같은 칸이라 묶기로 한 결정(2026-12-08)과 어긋난다.

## 3. 요구사항

### 3.1 받기

- **R1 run 하나** — 시험마다 `export_plan`의 기준마다(F11) `report-insights.csv`를 같은 질의 글로 받는다. `report.csv`·`report.xlsx`를 받는 자리와 같은 규칙이다(앞R 받기 — 본문 상한 `MAX_BODY`, 받지 못하면 사유 글). 맞댈 리포트는 그 기준의 `ExportFile::report`다.
- **R2 비교** — 비교 시험마다 `compare-insights.csv`를 **한 번** 받는다(`run_ids`는 만든 순서 전부, `baseline`은 첫 run — 파일이 기준 run에 기대지 않는다, F3). 맞댈 리포트는 run마다의 인자 없는 리포트다(F11).
- **R3 XLSX** — 이미 받는 `report.xlsx`·`compare.xlsx`에서 `Insights` 시트를 더 연다(F10의 두 목록에 더한다). 비교 XLSX는 기준 run마다 받은 파일 각각에서 본다. 읽기 상한·훑기·`catch_unwind`는 그대로다(앞R21).

### 3.2 묶음과 줄

보고서 줄은 묶음 하나에 하나다(앞R4). 새 묶음은 다음 여섯이다.

| 파일 | 묶음 이름 | 있는 때 | 맞대는 것 |
|---|---|---|---|
| 진단 CSV(run 하나) | `진단 줄` | 늘 | 머리글 21칸 + 진단마다 21칸 |
| 진단 CSV(run 하나) | `응답 시간 기준 줄`(지금의 `BUNDLE_LATENCY_BASIS`) | 리포트에 `latency_basis`가 있을 때 | 앞 spec의 같은 이름 묶음과 같은 규칙(값 한 칸) |
| XLSX(run 하나) | `진단 시트` | 리포트 `insights`가 비지 않았을 때(R6). `insights`를 읽지 못하면 불일치 한 줄(R7) | 머리글 21칸 + 진단마다 21칸 |
| 비교 진단 CSV | `진단 줄` | 늘 | 머리글 22칸 + (run, 진단)마다 22칸 |
| 비교 진단 CSV | `응답 시간 기준 줄` | run 가운데 하나라도 `latency_basis`가 있을 때 | 머리글 2칸 + run마다 2칸(`run_id`·값). 값의 약속은 비교 CSV의 `latency_basis` 줄과 같다(`latency_text` — 블록이 없는 run은 `header`) |
| 비교 XLSX | `진단 시트` | run 가운데 하나라도 `insights`가 비지 않았을 때(R6). 어느 run이든 `insights`를 읽지 못하면 불일치 한 줄(R7) | 머리글 22칸 + (run, 진단)마다 22칸 |

- **R4 줄 이름과 덤프 꼬리표** — 묶음 이름은 위 표의 글자 그대로다(지금 있는 이름들과 같은 꼴: `스텝 시트`·`응답 시간 기준 줄`). 줄 이름과 덤프(`CellCheck.file`)의 꼬리표:

  | 파일 | 줄 이름 | 덤프 `file` |
  |---|---|---|
  | 진단 CSV(run 하나) | `진단 CSV · 진단 줄`·`진단 CSV · 응답 시간 기준 줄`(유지 구간 시험은 `file_label`의 기준 머리말이 앞에 붙는다) | `insights-csv` |
  | XLSX(run 하나) | `XLSX · 진단 시트`(기준 머리말 같음) | `xlsx`(지금 그대로) |
  | 비교 진단 CSV | `비교 진단 CSV · 진단 줄`·`비교 진단 CSV · 응답 시간 기준 줄` | `비교 진단 CSV` |
  | 비교 XLSX | `비교 XLSX(기준 run N) · 진단 시트`(`xlsx_label` 그대로) | `비교 XLSX(기준 run N)`(지금 그대로) |

  받지 못했거나 읽지 못한 진단 CSV는 지금 다른 파일과 같이 한 줄이다: `진단 CSV · 파일을 읽지 못함`(기준 머리말 같음)·`비교 진단 CSV · 파일을 읽지 못함`, 사유 글은 지금의 정해 둔 글만 쓴다.
- **R5 줄의 자리** — run 하나: 기준마다 CSV 줄들 → **진단 CSV 줄들** → XLSX 줄들(그 안에서 `진단 시트` 줄의 자리는 구현이 정한다, §4). 비교: 기준 run마다의 CSV·XLSX 줄들이 모두 끝난 뒤, 「기다린 갈래」 줄 **앞**에 비교 진단 CSV 줄들.
- **R6 시트가 없거나 남을 때** — 지금 다른 시트와 같은 규칙이다. 있어야 하는데 없으면: 「시트 구성」 줄이 어긋난 칸 하나를 세고(앞R6·비 spec), `진단 시트` 묶음 줄은 기다린 칸 전부를 어긋난 칸으로 센다(`sheet_missing`). 없어야 하는데(리포트의 `insights`가 빈 배열) 있으면: 「시트 구성」 줄만 세고 `진단 시트` 묶음 줄은 만들지 않으며 그 시트의 내용은 보지 않는다. 위 표의 「있는 때」는 이 규칙으로 읽는다(XLSX 두 줄 = 리포트 쪽에 진단이 있을 때).

### 3.3 칸을 맞대는 약속

- **R7 줄 짝짓기** — 진단에는 열쇠가 없다(같은 `kind`가 둘일 수 있다). 리포트 `insights`의 i째와 파일의 i째 본문 줄을 맞댄다(1부터 센 번호로 부른다). 줄의 이름은 `진단 N · <kind>`(`kind`는 리포트의 글자, `clip_text`를 거친다. 리포트에서 `kind`를 글자로 읽지 못하면 `진단 N`)이다. 파일에 줄이 모자라면 모자란 진단마다 기다린 칸 전부가 어긋난 칸이고(`missing_rows`), 남으면 남는 줄마다 어긋난 칸 하나다(`extra`, `EXTRA_ROWS` 규칙). 본문 줄의 칸이 머리글보다 많으면 그 줄에 어긋난 칸 하나를 더 센다(지금 `compare_row`의 「남는 칸」과 같다). XLSX의 본문 줄은 칸이 하나라도 있는 줄만 순서대로다(`sheet_rows`) — 줄 사이의 빈 줄은 보지 않는다(§6).
  - **리포트를 읽지 못할 때** — 리포트에 `insights` 키가 없거나 배열이 아니면 그 파일의 `진단 줄`·`진단 시트` 묶음은 줄·맞댄 칸 없이 불일치 한 줄이다(`no_rows_item`, 사유 「리포트에 진단 목록이 없음」) — 진단 CSV와 XLSX 둘 다, run 하나와 비교 둘 다 그렇다(XLSX 쪽에서도 `진단 시트` 줄이 늘 나온다 — 시트가 파일에 있든 없든 내용은 보지 않는다). 이때 「시트 구성」 줄은 지금 그대로 `Insights` 시트를 기다리지 않는다(`non_empty_array`). 머리글 21칸이 같다는 것만으로 「일치」가 되지 않게 한다(crates/verify/CLAUDE.md 「판정한 항목이 모두 일치 ≠ 다 판정했다」). 비교는 run 가운데 하나라도 그러면 같다. 배열의 원소가 객체가 아니면 그 진단의 21칸은 모두 값을 읽지 못한 것(어긋난 칸)이다.
  - 비교: 파일의 본문 줄을 `run_id` 칸의 글자로 run마다 나눈 뒤 run 안에서 순서대로 짝짓는다. 나눌 때 `run_id`는 run의 id와 **글자까지 같아야** 한다(대소문자도 가린다 — 비교 XLSX `Runs` 시트가 줄을 찾는 기준과 같다). 줄 이름은 `run N · 진단 M · <kind>`. 어느 run의 id와도 글자까지 같지 않은 `run_id`의 줄, 머리글에 `run_id` 칸이 없을 때의 모든 본문 줄은 남는 줄이다 — 남는 줄의 줄 이름(덤프의 `row` 칸)과 덧말에는 그 `run_id` 글자를 싣지 않고 정해 둔 글 「어느 run의 id와도 같지 않은 run_id」만 적는다(대소문자만 다른 id가 `run N`으로 가려져 보이면 헷갈린다). 짝지은 줄의 `run_id` 칸도 맞댄 칸 하나다(보일 때는 `run N`). run들 사이의 줄 순서는 보지 않는다.
- **R8 머리글** — 머리글은 이름으로 찾는다(지금의 `analyze_header`·XLSX 머리글 읽기와 같은 규칙: 같은 이름이 둘·모르는 이름은 1칸씩 어긋난 칸, 칸의 순서는 보지 않는다). 기다리는 이름 21개(비교는 `run_id`까지 22개) 하나하나가 맞댄 칸 하나다 — 파일에 그 이름의 칸이 있으면 같음, 없으면 어긋난 칸. 그래서 진단이 없는 run의 진단 CSV도 맞댄 칸이 21이다(F12). 머리글 줄이 아예 없으면(빈 파일) 21칸 모두 어긋난 칸이다.
  - XLSX는 `headless_cells` 규칙(글자 머리글이 없는 열의 본문 칸은 칸마다 남는 칸)을 그대로 쓴다.
- **R9 기대 글자 — CSV** — 리포트 진단의 키마다:
  - 키가 없음 → 빈 글자.
  - 글자 칸(`kind`·`severity`·`metric`·`status_class`·`cause`) → 그 글자. `step_id`·`error_kind`는 `=`·`+`·`-`·`@`·탭·CR로 시작하면 앞에 `'`를 붙인 글자(F6).
  - 소수 칸(`value`·`pct`·`recommended`·`recommended_workers`·`achieved_per_sec`·`target_per_sec`·`runner_up_ms`) → JSON 수를 `f64`로 읽어 Rust `{}`로 찍은 글자(지금 CSV의 소수 칸과 같은 도우미). 유한하지 않으면 값을 읽지 못한 것이다.
  - 정수 칸(`count`·`typical_in_flight`·`max_in_flight`·`drop_seconds`·`measured_seconds`는 부호 없는 정수, `window_seconds`·`onset_second`는 부호 있는 정수) → 십진 글자.
  - 키는 있는데 형이 약속과 다르면(`null`·글자 자리의 수 등) 값을 읽지 못한 것(`want: None`) — 어떤 칸과도 같지 않다(앞R의 규칙).
- **R10 기대 글자 — XLSX** — 「형을 담은 글자」(`cell_text`)로 맞댄다(앞R XLSX). 글자 칸 일곱은 따옴표로 싼 글자 — 32,767자를 넘으면 앞 32,767자(F7), `'`는 붙이지 않는다. 글자가 빈 글자(`""`)면 빈 칸이어야 한다(`rust_xlsxwriter`는 빈 글자의 칸을 쓰지 않는다 — R16이 실제 파일로 확인한다. 실제 파일이 다르게 나오면 멈추고 이 줄을 실측대로 고친다). 숫자 칸 열넷은 가장 짧은 십진 글자 — 정수는 2^53(`MAX_EXACT`)을 넘으면 값을 읽지 못한 것이다(지금의 `uint_text`·`int_text`). 키가 없으면 빈 칸이어야 한다.
- **R11 `latency_basis`** — 파일은 `report.csv`와 같이 빈 줄로 블록을 나눈다(`parse_csv`는 빈 줄을 빈 줄로 돌려준다 — 21칸이 모두 빈 진단 줄은 쉼표가 있어 빈 줄이 아니다). 첫 블록이 머리글과 진단 본문이다. 뒤 블록 가운데:
  - run 하나: 리포트에 `latency_basis`가 있을 때, 줄이 하나이고 첫 칸이 `latency_basis`인 첫 블록이 끝 줄이다 — `report.csv`의 `latency_basis` 묶음과 같은 함수(`compare_latency`)로 값 한 칸을 맞댄다.
  - 비교: run 가운데 하나라도 `latency_basis`가 있을 때, 첫 줄이 정확히 `run_id`·`latency_basis` 두 칸인 첫 블록이 끝 블록이다 — 머리글 2칸을 세고, run마다 `run_id`로 줄을 찾아 `run_id` 칸과 값 칸(`latency_text` — 블록이 없는 run은 `header`)을 맞댄다. 모르는 `run_id`의 줄·같은 run의 둘째 줄·2칸을 넘는 칸은 남는 것이다.
  - 기다리는데 찾지 못하면 기다린 칸이 모두 어긋난 칸이다. 그 밖의 뒤 블록의 줄(리포트에 `latency_basis`가 없는데 파일에 있는 끝 줄 포함)은 `진단 줄` 묶음의 남는 줄이다.
- **R12 상한** — 리포트 `insights`가 `MAX_REPORT_STEPS`(10,000)개를 넘으면 그 묶음은 줄·맞댄 칸 없이 불일치 한 줄이다(스텝 수 상한과 같은 규칙·같은 이유 — crates/verify/CLAUDE.md 「기다리는 줄은 리포트에서 오므로」). 파일 쪽은 `parse_csv`·XLSX 읽기의 지금 상한 그대로다. 맞댄 칸 기록은 시험 하나의 `MAX_CASE_CHECKS`를 다른 묶음과 나눠 쓴다(`absorb`).

### 3.4 보고서 글

- **R13 「이 결과만으로 판단할 수 없는 것」**(F13) — 내보내기 구절은 네 갈래(`has_exports`, `has_compare`)다. 갈래마다 이렇게 고친다(적지 않은 부분은 그대로):
  - (참, 거짓): 「비교 내보내기·계단 내보내기·진단 내보내기·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치」 → 「비교 내보내기·계단 내보내기·XLSX의 계단 시트·인쇄 숫자와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지」
  - (참, 참): 「계단 내보내기·진단 내보내기(run 하나·비교)·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치」 → 「계단 내보내기·XLSX의 계단 시트·인쇄 숫자와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지」
  - (거짓, 참): 끝에 「, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지」를 더한다(비교 진단 CSV·비교 XLSX의 진단 시트를 맞댔으므로).
  - (거짓, 거짓): 그대로.
- **R14 풀이 글**(F13) — 「내보낸 파일」 풀이: 「진단·계단 시트는 있고 없음만 본다.」를 「계단 시트는 있고 없음만 본다. 진단 CSV와 XLSX의 진단 시트는 리포트의 진단 목록과 순서대로 줄마다 맞대며, 진단이 없는 run은 진단 CSV에 머리글만 있는지를 본다.」로 고친다. 「비교 내보내기」 풀이: 끝에 「비교 진단 CSV는 기준 run과 무관한 파일이라 한 번만 내려받고, 비교 XLSX의 진단 시트와 함께 run마다의 리포트 진단 목록과 순서대로 맞댄다.」를 더한다(비교만 돈 판에는 「내보낸 파일」 풀이가 나오지 않는다). 글은 보고서 문체다(working-rules §8).

### 3.5 되돌려 확인과 테스트

- **R15 단위 테스트(`crates/verify`)** — 손으로 만든 리포트·CSV 줄·`XBook`으로: ① 모두 같음 → 일치, 맞댄 칸 수가 식(21 × (1 + 진단 수), 비교 22 × (1 + 줄 수))과 같다 ② 진단 없음(`insights: []`) → 진단 CSV는 맞댄 칸 21의 일치, XLSX `진단 시트` 묶음 없음. `insights` 키 없음·배열 아님 → 진단 CSV `진단 줄`과 XLSX `진단 시트` 각각 줄 없는 불일치 한 줄(R7) ③ 진단 둘인 리포트에서 어긋난 칸 수: 칸 하나 다름 → 1 · 파일에 **끝** 줄 하나 모자람 → 21(비교 22 — 순서로 짝짓기 때문에 가운데 줄이 빠지면 뒤 줄이 모두 밀려 수가 달라진다) · 줄 하나 남음 → 1 · 머리글 `pct` 빠짐 → 3(머리글 1 + 본문 두 줄의 그 칸) · 모르는 머리글 하나 → 1 · 본문 한 줄에 머리글보다 많은 칸 → 1 ④ 순서가 바뀐 두 진단 → 불일치 ⑤ `step_id`·`error_kind`가 `=`로 시작 → CSV는 `'` 붙은 글자와, XLSX는 붙지 않은 글자와 같아야 일치 ⑥ XLSX 숫자 칸에 글자·글자 칸에 숫자 → 불일치 ⑦ 키는 있는데 `null` → 불일치 ⑧ 비교: 다른 run의 `run_id`로 옮겨진 줄·모르는 `run_id` 줄 → 불일치 ⑨ `latency_basis` 줄·블록의 값 다름·빠짐 → 불일치 ⑩ `insights` 10,001개 → 줄 없는 불일치 한 줄.
- **R16 실제 파일(`measurement_truth_test.rs`)** — F14의 네 테스트가 쓰는 리포트에 진단 칸 21개를 **모두** 채운 진단(가드 글자로 시작하는 `step_id`·`error_kind`, 소수부가 있는 수·정수 값의 `f64`, 음수 `onset_second`, `float_roundtrip` 없이는 1 ULP 어긋나는 `972.0979928970337` 포함)과 `kind`·`severity`만 있는 진단, 글자 키 하나가 빈 글자(`""`)인 진단을 넣고, 실제 `report_to_insights_csv`·`comparison_to_insights_csv`·`report_to_xlsx`·`comparison_to_xlsx`가 낸 바이트를 검증 도구의 맞대기에 넣어 새 묶음이 모두 「일치」임을 본다. 검증 도구에 넘기는 리포트는 실제 와이어처럼 **JSON 글자로 찍었다가 다시 읽은 값**(`to_string` → `from_str`)이다. 비교 쪽은 진단이 있는 run과 없는 run을 섞는다. `latency_basis`가 있는 리포트와 없는 리포트 둘 다 본다.
- **R17 되돌려 확인** — R16의 테스트마다, 실제 파일의 칸 하나를 고친 바이트(CSV는 글자 치환, XLSX는 리포트 쪽 값을 바꾸는 식으로)에서 그 묶음이 「불일치」가 되는지 테스트 안에서 함께 본다(지금 실제 파일 테스트들의 방식 그대로). 구현 중 한 번씩: 맞대기 코드에서 칸 하나의 비교를 빼거나 줄 짝짓기를 어긋나게 고쳤을 때 R15의 테스트가 실패하는지 확인하고 원복한다.
- **R18 짧은 판** — `short_suite_matches_truth`는 시험마다 줄 이름 목록을 순서까지 맞댄다. 새 줄을 이렇게 더한다.
  - 늘 있는 줄은 목록에 넣는다: run 하나짜리 시험은 기준마다 `진단 CSV · 진단 줄`·`진단 CSV · 응답 시간 기준 줄`(지금 목록에 run 하나짜리 시험마다 `CSV · 응답 시간 기준 줄`이 이미 있다 — `grep -n '응답 시간 기준 줄' crates/controller/tests/measurement_truth_test.rs`), `cmp_change`는 `비교 진단 CSV · 진단 줄`·`비교 진단 CSV · 응답 시간 기준 줄`(「기다린 갈래」 앞, R5).
  - `진단 시트` 줄은 그 run이 진단을 냈는지에 달려 있고 테스트가 그 리포트를 갖고 있지 않다(`CaseResult.reports`는 비교 시험에서 비어 있고, 표본을 고르는 시험은 인자 없는 리포트를 담지 않는다). 그래서 목록을 맞대기 **전에** 묶음 이름이 `진단 시트`인 줄을 걸러 내고, 걸러 낸 줄은 따로 「일치」이고 맞댄 칸이 1 이상인지 본다(다른 줄이 받는 검사와 같다). 걸러 내는 것은 이 이름 하나뿐이다.

### 3.6 근거 남기기·대상이 준 것

- **R19** — 파일에서 온 글자는 `clip_text`를 거쳐서만 싣는다. 비교 묶음의 `run_id`는 `run N`으로 가려 보이고 같은지는 가리기 전 글자로 본다(`Bundle::cell_shown`). XLSX 묶음은 지금처럼 묶음을 다 만든 뒤 `hide_times`를 거친다. 진단 CSV 묶음도 같은 가림(run 하나: `guard_ranges`, 비교: `guard_ranges_of`)을 거친다 — 진단 칸에 절대 시각이 오지 않는다는 가정에 기대지 않는다.
- **R20** — `--dump-exports`의 `exports-<시험 id>.csv`에 새 묶음의 맞댄 칸이 같은 꼴로 실린다(`file` 칸은 R4).

### 3.7 길이·실측

- **R21** — 전체 판을 두 번 돌려 줄 수와 걸린 시간을 적는다(지금 1132줄 · 620초). 늘어난 줄 수가 식(§8)과 같은지 본다. 불일치가 나면 덮지 않고 `--dump-exports`와 함께 보고한다.

### 3.8 문서

- **R22** — `docs/dev/measurement-verification.md` 7절에 「진단 내보내기」 소절을 더하고(묶음 표·줄 짝짓기·맞댄 칸 수의 식·실측·보지 않는 것), 그 문서에서 진단을 말하는 줄을 `grep -n '진단\|Insights' docs/dev/measurement-verification.md`로 모두 찾아 지금 사실로 고친다(「보지 않는 것」 목록·비교 소절의 「이 소절이 보지 않는 것」·`Insights` 있고 없음 설명·실제 파일 테스트 설명 등). `crates/verify/CLAUDE.md`에 이 조각의 규칙 한 줄(순서로 짝짓는다 · `insights`가 없으면 불일치 · 비교 진단 CSV는 한 번).

## 4. 구현에 맡기는 것

- 새 코드를 어느 파일에 둘지(새 모듈 `exports_insights.rs` 하나를 권한다 — CSV·XLSX·비교가 기다린 칸을 만드는 함수 하나를 함께 쓴다).
- XLSX 줄들 안에서 `진단 시트` 줄의 정확한 자리, 비교 진단 CSV를 담는 구조체의 모양(`CompareFile`에 칸을 더할지 따로 넘길지).
- 덧말(어긋난 칸을 적는 글)의 정확한 낱말. 줄 이름·묶음 이름·사유 글은 R4·R7에 적힌 글자 그대로다.

## 5. 보고서

새 모양 없음. 새 줄은 「내보낸 파일」 소제목 아래 지금 줄들과 같은 꼴로 선다. 글 변화는 R13·R14뿐이다.

## 6. 하지 않는 것

- **진단을 일부러 내는 시험** — §2 (나). 뒤에 필요해지면 roadmap 후보로.
- **진단의 내용이 옳은지**(떠야 할 때 떴는지·값이 정답 서버 기록과 맞는지) — 이 조각은 파일 ↔ 리포트만 본다.
- **계단 내보내기(`report-stairs.csv`·`Stairs` 시트)·인쇄 숫자** — 그대로 남는다(roadmap §B122 (1)의 다음 = 인쇄).
- **파일 이름(`Content-Disposition`)** — 앞 spec과 같이 보지 않는다.
- **run 넷 이상의 비교 파일** — 비 spec과 같다.
- **XLSX `Insights` 시트의 줄 사이 빈 줄·칸 순서** — 본문은 칸이 있는 줄만 순서대로 보고, 칸은 머리글 이름으로 찾는다(R7·R8).

## 7. 보안

- 진단 CSV는 대상이 준 본문이다 — 읽기는 `parse_csv`(줄·칸 상한) 하나로, 글자는 `clip_text`로, 비교의 run id는 가려서(R19). 새 읽기 코드를 만들지 않는다.
- `Insights` 시트는 지금 XLSX 읽기(`read_xlsx_sheets`)가 여는 시트 이름을 하나 더할 뿐이다 — 훑기·상한은 모든 항목에 이미 걸려 있다.
- 리포트 `insights` 길이 상한(R12).
- finish-slice §0 grep과 무관하게 `security-reviewer`를 돌린다(대상이 준 파일을 읽는 자리가 는다 — 앞 조각들과 같은 판단).

## 8. 검증

- 커밋 게이트(cargo) + `just verify-measurement-deps`.
- `just verify-measurement` 두 번(R21). 늘어나는 줄 수의 식: run 하나짜리 시험의 기준마다 진단 CSV `진단 줄` 1줄 + (`latency_basis` 있으면 `응답 시간 기준 줄` 1줄) + (진단 있으면 `진단 시트` 1줄), 비교 시험마다 `진단 줄` 1줄 + (`latency_basis` 있으면 1줄) + 기준 run마다 (진단 있는 run이 있으면 `진단 시트` 1줄). 실제 수는 덤프(`--dump-exports`)의 묶음 이름을 세어 식과 맞댄다(`LC_ALL=C sort | uniq -c`).
- 붙기 방식 한 번(`--controller`) — 새 줄이 같은 꼴로 나오는지.
- US마다: US1·US2는 전체 판 보고서의 새 줄, US3는 R15·R17, US4는 보고서 글(R13·R14)을 눈으로.
