# verify-export — 측정 검증 ③c: 내보낸 파일과 리포트의 일치 (run 하나의 CSV·XLSX)

- 유형: `platform`
- 날짜: 2026-12-07
- 상태: 조각 A(CSV) 구현 끝(2026-12-08, 코드 `49c50b56`..`ccf3d141`, 판단·연기 roadmap §B119). 조각 B(XLSX) 구현 — plan `docs/superpowers/plans/2026-12-08-verify-export-b.md`.
- 출처: roadmap §A20 ③ 「집계 다시 계산」의 셋째 조각(③a 시나리오 구조·부하기 여러 대 → ③b 시간축·통계 → **③c 내보내기 일치**). 사용자 결정(2026-12-07): 인쇄는 다음 조각으로(「추천안대로」) · US 승인(「승인」) · 비교 내보내기는 내 판단에 맡김(「비교 내보내기는 너의 판단에 따를게」 → 다음 조각으로) · 접근은 사실상 한 가지뿐이라는 데 동의(「다른 대안이 떠오르지는 않네」).
- 앞 단계: ① `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`(아래 「①spec」), ③a `docs/superpowers/specs/2026-12-05-verify-structure-design.md`, ③b `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md`. 이 문서는 세 문서의 요구사항을 그대로 이어받고 새로 더하는 것만 적는다.
- 엔진·워커·컨트롤러 본체·proto·DB·UI 변화 없음. `crates/verify`, 컨트롤러 테스트 하나(`crates/controller/tests/measurement_truth_test.rs`), 문서.
- 목업: 새로 만들지 않는다. 보고서는 지금 있는 줄 모양(소제목 · 「기대값 0」 줄 · 줄 아래 덧말)만 쓴다(§5). 구현 중 새 CSS 규칙이 필요해지면 멈추고 목업부터 만든다.
- ③c는 세 슬라이스로 낸다: **이 문서 = run 하나의 CSV·XLSX** → 비교 내보내기 → 인쇄(§6).
- **이 문서는 두 조각으로 나눠 낸다**(§3.0 — 조각 A 받기·CSV·보고서 절, 조각 B XLSX). plan도 조각마다 하나다.

## 사용자 스토리 (US)

- **US1**: 도입담당이 리포트에서 내려받은 CSV를 근거로 건네려는 상황에서 그 파일의 숫자가 리포트와 같은지 확인한다 — 성공하면 보고서에서 시험마다 CSV의 스텝별·전체 요청 수·오류 수·응답 시간 통계, 준비 스텝 블록, 응답 시간 기준 줄이 리포트 값과 맞대어진 판정을 본다.
- **US2**: 도입담당이 XLSX를 건네려는 상황에서 시트마다의 숫자가 리포트와 같은지 확인한다 — 성공하면 요약·스텝·초별 값·상태 코드·분기·준비 스텝 시트의 모든 숫자 칸이 리포트 값과 맞대어진 판정을 본다.
- **US3**: 도입담당이 「유지 구간 기준」으로 내려받은 파일을 건네려는 상황에서 파일이 고른 기준의 숫자를 담았는지 확인한다 — 성공하면 유지 구간을 준 시험에서 두 기준의 파일이 각각 같은 기준의 리포트와 맞대어지고, XLSX의 「다른 기준」 시트와 유지 구간의 두 끝도 맞대어진 판정을 본다.
- **US4**: 도입담당이 보고서의 「일치」를 믿으려는 상황에서 파일과 리포트의 줄·칸·시트가 어느 쪽으로든 어긋나거나 파일을 읽을 수 없을 때 조용히 넘어가지 않는지 확인한다 — 성공하면 그런 경우가 「불일치」 행으로 나오고 종료 코드가 0이 아니다.
- **US5**: 도입담당이 60초를 넘는 응답이 섞인 run의 파일을 건네려는 상황에서 파일의 「잘림」 표시와 60초로 자른 값이 약속대로인지 확인한다 — 성공하면 `over60` 시험의 파일에서 표시가 켜지고 값이 60,000ms로 나온 판정을 본다.

## 1. 지금 상태 (확인한 사실과 그 명령)

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | run 하나의 내보내기 주소는 넷이다: `/api/runs/{id}/report.csv`·`report.xlsx`·`report-insights.csv`·`report-stairs.csv`. 비교는 셋이다: `/api/scenarios/{id}/runs/compare.csv`·`compare.xlsx`·`compare-insights.csv`. | `grep -n '\.csv\|\.xlsx' crates/controller/src/app.rs` |
| F2 | `report.csv`·`report.xlsx`는 `basis`만 읽고 `sample`은 읽지 않는다(표본 인자에 `None`을 넘긴다 → 그 run의 기본 표본). 리포트 JSON(`/report`)은 둘 다 읽는다. 화면도 내보내기 주소에 `basis`만 붙인다. 내보내기가 만드는 리포트와 `/report`가 주는 리포트의 차이는 `latency_basis.steps`(스텝별 두 기준 통계)가 없다는 것뿐이고 `latency_basis.selected`와 블록의 있고 없음은 같다. | `grep -n 'BasisBlock::NameOnly' -B 6 -A 8 crates/controller/src/api/runs.rs`, `grep -n 'pub async fn report_csv' -A 16 crates/controller/src/api/runs.rs`, `grep -n 'pub async fn report_xlsx' -A 16 crates/controller/src/api/runs.rs`, `grep -n 'pub async fn report(' -A 10 crates/controller/src/api/runs.rs`, `grep -n 'basisQuery' ui/src/api/client.ts` |
| F3 | 끝나지 않은 run의 내보내기는 400이다. | `grep -n 'fn ensure_terminal' -A 8 crates/controller/src/api/runs.rs` |
| F4 | CSV(`report_to_csv`)는 블록 셋이다. ① 머리 `step_id,count,error_count` + 통계 아홉 칸(`min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped`), 스텝마다 한 줄, 끝에 `step_id`가 `*`인 전체 줄. ② 리포트에 `setup`이 있을 때만: 빈 줄 → `setup_ok,setup_failed,setup_interrupted`와 값 한 줄 → (빈 줄 없이) `setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped`와 준비 스텝마다 한 줄. ③ 리포트에 `latency_basis`가 있을 때만: 빈 줄 → `latency_basis,<header 또는 body>`. | `grep -n 'pub fn report_to_csv' -A 64 crates/controller/src/export.rs`, `grep -n 'const STAT_COLS' -A 3 crates/controller/src/export.rs`, `grep -n 'fn append_latency_basis_block' -A 9 crates/controller/src/export.rs` |
| F5 | 통계 칸의 시간은 리포트 `stats`의 µs 정수를 ms 소수 3자리 글자로 쓴 것이다(CSV: `us / 1000`과 `us % 1000`을 점으로 이은 글자, XLSX: `us as f64 / 1000.0` 숫자). `capped`는 CSV에서 `true`·`false`, XLSX에서 참거짓 칸이다. | `grep -n 'fn ms3' -A 3 crates/controller/src/export.rs`, `grep -n 'fn stat_csv_cells' -A 11 crates/controller/src/export.rs`, `grep -n 'fn write_stat_cells' -A 16 crates/controller/src/export.rs` |
| F6 | 통계 칸은 `stats`가 없거나 「기본 표본이 통과한 요청이고 건수 = 오류 수」이면 모두 빈 칸이다. | `grep -n 'fn latency_missing' -A 3 crates/controller/src/export.rs` |
| F7 | 정수 ms 칸(준비 스텝의 p50·p95·최대, 초별 값의 p50·p95·p99)은 60,000 이상이면 60,000으로 쓰고 그 줄의 `capped`를 켠다. 초별 값 줄의 `capped`는 리포트 창의 `capped`이거나 세 값 가운데 하나라도 잘렸으면 참이다. | `grep -n 'fn cap_ms' -A 7 crates/controller/src/export.rs`, `grep -n 'const CAP_US' crates/controller/src/latency_stats.rs`, `grep -n 'win.capped || c50' crates/controller/src/export.rs` |
| F8 | XLSX(`report_to_xlsx`)의 시트: `Summary` · `Steps` · `Setup`(리포트에 `setup`이 있을 때) · `Windows` · `Status` · `Branches`(`if_breakdown`이 비지 않을 때) · `Insights`(`insights`가 비지 않을 때) · `Stairs`(`stair`가 있을 때) · `Other basis`(다른 기준의 리포트가 있을 때 — 유지 구간이 실제로 잡힌 run뿐이다. `basis` 블록은 있어도 구간이 없으면 다른 기준 리포트가 없고 `?basis=steady`도 run 전체 리포트를 준다). | `grep -n 'return Ok((whole, None, None))' -B 4 crates/controller/src/api/runs.rs`, `grep -n 'pub fn report_to_xlsx' -A 160 crates/controller/src/export.rs`, `grep -n 'set_name(' crates/controller/src/export.rs` |
| F9 | `Summary` 시트는 첫 칸이 이름, 둘째 칸이 값인 줄들이다: `count`·`errors`·`rps`·`duration_seconds` → `p50_ms`·`p90_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`min_ms`·`max_ms`·`stdev_ms`·`capped`(값 없음이면 이름만) → `validity_level`·`validity_reason_kinds`(쉼표로 이은 글자) → 리포트에 `basis`가 있으면 `basis`·`basis_default`·`basis_state`·`basis_ramp_seconds`·`basis_discard_seconds`와, 구간이 있으면 `basis_window_start_ms`·`basis_window_end_ms`·`basis_measured_seconds` → `latency_sample` → `latency_basis`(블록이 있을 때). | `grep -n 'fn write_summary_numbers' -A 48 crates/controller/src/export.rs`, `grep -n 'validity_level' -A 44 crates/controller/src/export.rs` |
| F10 | `Steps` 시트와 `Other basis` 시트의 표는 CSV 블록 ①과 같은 칸이다. `Other basis`는 첫 줄이 `basis`와 그 기준 이름, 이어서 요약 숫자 13줄, 한 줄 띄우고 스텝 표다. | `grep -n 'fn write_steps_table' -A 30 crates/controller/src/export.rs`, `grep -n 'set_name("Other basis")' -A 6 crates/controller/src/export.rs` |
| F11 | `Windows` 시트의 칸: `ts_second,step_id,count,error_count,p50_ms,p95_ms,p99_ms,mean_ms,capped`. 리포트 `windows[]`의 줄마다 한 줄. 응답 시간 다섯 칸은 「기본 표본이 통과한 요청이고 그 줄의 건수 = 오류 수」이면 비고(창에는 `stats`가 없다), `mean_ms`는 리포트에 `mean_us`가 없으면 빈다. | `grep -n 'set_name("Windows")' -A 38 crates/controller/src/export.rs` |
| F12 | `Status` 시트: `status,count`, 리포트 `status_distribution`의 열쇠마다 한 줄. `Branches` 시트: `step_id,branch,count`, `if_breakdown`의 분기마다 한 줄. | `grep -n 'set_name("Status")' -A 26 crates/controller/src/export.rs` |
| F13 | `Setup` 시트: 0–2째 줄 `setup_ok`·`setup_failed`·`setup_interrupted`와 값, 한 줄 띄우고 5째 줄(0부터 세어 4)에 머리 `step_id,name,count,error_count,p50_ms,p95_ms,max_ms,status_counts,capped`, 준비 스텝마다 한 줄. `status_counts`는 「코드: 건수」를 `, `로 이은 글자다. 실패 종류가 있으면 한 줄 띄우고 `failure_kind,count`와 종류마다 한 줄(준비 스텝들의 합). `name`은 리포트의 `scenario_yaml`에서 읽은 스텝 이름이다. | `grep -n 'fn write_setup_sheet' -A 64 crates/controller/src/export.rs`, `grep -n 'fn status_counts_text' -A 6 crates/controller/src/export.rs`, `grep -n 'fn merged_failure_kinds' -A 9 crates/controller/src/export.rs` |
| F14 | CSV의 글자 칸은 `=`·`+`·`-`·`@`·탭·CR로 시작하면 앞에 `'`가 붙는다. XLSX의 글자 칸은 32,767자에서 잘린다. | `grep -n 'fn csv_text' -A 7 crates/controller/src/export.rs`, `grep -n 'fn xlsx_text' -A 6 crates/controller/src/export.rs` |
| F15 | 검증 도구는 내보내기 주소를 부르지 않는다. 시험마다 리포트 JSON만 받는다(표본마다, 유지 구간 시험은 기준 둘씩). | `grep -c 'report\.csv\|report\.xlsx' crates/verify/src/*.rs` → 모두 0, `grep -n 'pub fn report_queries' -A 21 crates/verify/src/driver.rs` |
| F16 | 검증 도구가 대상에게서 받는 응답 본문은 `MAX_BODY`(16 MiB)까지만 읽는다. | `grep -n 'MAX_BODY' crates/verify/src/driver.rs` |
| F17 | 검증 도구의 의존 금지 목록은 `handicap-`·`hyper`·`hdrhistogram`이다. `calamine`은 workspace에 0.26으로 있고 컨트롤러만 쓴다. `calamine`이 기대는 것: `byteorder`·`codepage`·`encoding_rs`·`log`·`quick-xml`·`serde`·`zip`. | `grep -n 'banned in' crates/verify/tests/deps_test.rs`, `grep -n 'calamine' Cargo.toml crates/*/Cargo.toml`, `cargo tree -p calamine --depth 1` |
| F18 | 전체 판은 시험 20개, 짧은 판은 여섯(`fixed`·`errors`·`timeout`·`steps`·`steady`·`fanout_vu`)이다. | `grep -n 'pub fn suite' -A 18 crates/verify/src/cases.rs`, `docs/dev/measurement-verification.md`의 「유지 구간 기준·60초를 넘는 응답」 절(830 / 830 · 502초) |
| F19 | 보고서의 「이 결과만으로 판단할 수 없는 것」에 「CSV·XLSX·인쇄 숫자와 리포트 API의 일치」가 적혀 있다. | `grep -n 'CSV·XLSX·인쇄 숫자와 리포트 API의 일치' crates/verify/src/report.rs` |
| F20 | 시험 시나리오의 스텝 id는 `01HX…`로 시작하는 고정 글자다(F14의 `'` 규칙에 걸리는 글자로 시작하지 않는다). | `grep -n '01HX' crates/verify/src/cases.rs` |
| F21 | `rust_xlsxwriter`는 서식 없는 빈 글자를 쓰지 않는다(칸이 생기지 않는다). | `rust_xlsxwriter` 0.79.4 `src/worksheet.rs`에서 `grep -n 'Empty strings are ignored' -A 6` |
| F22 | workspace의 `serde_json`은 `float_roundtrip`을 켰다. | `grep -n 'float_roundtrip' Cargo.toml` |
| F23 | `calamine`의 `worksheet_range`는 가장 먼 칸까지의 줄 × 칸만큼 빽빽하게 잡는다. `zip` 2.4.2는 항목을 읽을 때 압축된 크기까지만 막는다(풀린 크기는 막지 않는다). 칸을 하나씩 읽는 `worksheet_cells_reader`가 있다. | `calamine` 0.26.1 `src/lib.rs`에서 `grep -n 'vec!\[T::default(); len\]'`, `zip` 2.4.2 `src/read.rs`에서 `grep -n 'take(data.compressed_size)'`, `calamine` 0.26.1 `src/xlsx/mod.rs`에서 `grep -n 'pub fn worksheet_cells_reader'` |
| F24 | 검증 도구의 ③b는 리포트의 초를 정답 기록의 첫 초·끝 초 앞뒤 60초(`STRAY_SECS`) 안에서만 번호로 바꾼다. | `grep -n 'STRAY_SECS' crates/verify/src/compare.rs` |

## 2. 접근

**사슬.** 정답 서버 → 리포트 JSON은 ①–③b가 맞댄다. 이 조각은 리포트 JSON → 파일을 맞댄다. 파일을 정답 서버와 바로 맞대지 않는 까닭: 파일의 값은 리포트 값을 옮겨 적은 것이라 허용 폭 없이 정확히 같아야 하고, 그 물음은 정답 서버 없이도 답이 난다.

**고른 방법 — 파일을 읽어 리포트 JSON에서 기다리는 칸과 하나씩 맞댄다.** 리포트 JSON에서 「이 파일의 이 묶음에는 이런 줄·칸·값이 있어야 한다」를 검증 도구가 스스로 만들고(§3.2–§3.4의 약속을 `crates/verify` 안에 따로 구현), 읽은 파일과 양쪽 방향으로 맞댄다.

갈린 자리 둘과 버린 안:

- **보고서에 싣는 단위** — 묶음마다 한 줄(고름). 칸마다 한 줄은 `Windows` 시트(초 × 스텝) 때문에 보고서가 수만 줄이 되어 남에게 건넬 수 없다. 요약·스텝만 칸마다 싣는 절충도 시험 20개 × 파일 2–4개 × 수십 칸이라 수천 줄이 는다. 고른 안의 약점(일치한 칸의 값이 보고서에 안 보인다)은 `--dump-exports`로 메운다(R17).
- **칸을 찾는 법** — 머리글 이름과 줄의 열쇠로(고름). 자리(몇째 줄 몇째 칸)로 찾으면 칸 하나가 더해질 때 뒤의 칸이 모두 불일치로 나와 무엇이 틀렸는지 읽을 수 없다. 칸 순서만 바뀐 것은 숫자의 옳고 그름이 아니므로 잡지 않는다.
- 버린 안 — 파일을 바이트 그대로 다시 만들어 비교: 컨트롤러의 내보내기 코드를 써야 해서 독립성 규칙(①R1·①R2)에 어긋난다.

**읽는 도구(내 판단).** XLSX는 `calamine`으로 읽는다 — 파일을 쓰는 쪽(`rust_xlsxwriter`)과 다른 라이브러리다. CSV는 `crates/verify` 안에 작은 읽기 코드를 직접 쓴다 — 컨트롤러가 쓰는 `csv` 크레이트로 읽으면 쓰는 쪽과 읽는 쪽이 같은 코드가 된다.

## 3. 요구사항

### 3.0 두 조각

한 spec, plan 둘. 조각마다 따로 머지할 수 있다.

- **조각 A — 받기·CSV·보고서 절**: R1–R4, R5의 CSV 묶음 셋, R7–R13·R13a의 CSV 몫, R15–R19, R23–R25의 CSV 몫, R27–R29, §5.
- **조각 B — XLSX**: R5의 XLSX 묶음 여덟, R6, R7–R13·R13a의 XLSX 몫, R12a, R14, R14a, R19a, R20–R22, R23–R25의 XLSX 몫, R26.
- 조각 A만 머지된 동안 보고서의 「판단할 수 없는 것」에는 「XLSX」가 남는다(§5).

### 3.1 파일 받기

- **R1 받는 파일** — 시험이 끝나 리포트를 받은 뒤 같은 run의 `report.csv`(조각 A)·`report.xlsx`(조각 B)를 받는다. 유지 구간을 주지 않은 시험은 인자 없이 한 번씩. 유지 구간을 준 시험(`steady`)은 `?basis=whole`·`?basis=steady`로 각각. 새 run은 만들지 않는다.
- **R2 맞대는 리포트** — 파일은 표본 인자 없이 받은 같은 기준의 리포트 JSON과 맞댄다(F2 — 파일은 늘 기본 표본이다). `?sample=passed`로 받은 리포트로 갈음하지 않는다. 표본을 이름 붙여 받는 시험(`errors`·`spread`·`steady`)은 표본 인자 없는 리포트를 더 받는다(`steady`는 기준마다 하나씩 둘). `Other basis` 시트는 반대 기준의 리포트와 맞댄다.
- **R3 모든 시험** — 전체 판의 시험 20개와 짧은 판의 여섯 모두에서 한다. 띄우기 방식·붙기 방식 모두에서 한다. 「돌리지 않음」인 시험은 파일을 받지 않는다. 파일은 시험을 돌리는 단계(`execute`)의 끝, 리포트를 받은 뒤에 받으므로 그 단계에서 실패한 시험은 파일을 받기 전에 끝나거나 받은 파일을 버린다. 그 단계를 마친 뒤 「실행 실패」가 된 시험(비교 단계에서 「실행 실패」가 된 시험, `worker_capacity_vus` 설정을 되돌리지 못한 시험)은 파일을 이미 받았지만 줄을 만들지 않는다. 어느 「실행 실패」도 내보낸 파일 줄을 내지 않는다.
- **R4 받지 못하거나 읽지 못한 파일** — HTTP 오류, `MAX_BODY`를 넘는 본문, 풀린 크기 상한(R20) 초과, 읽기 실패(CSV가 UTF-8이 아님·따옴표가 닫히지 않음, XLSX를 열 수 없음)는 그 파일에 「<파일> · 파일을 읽지 못함」 한 줄(불일치, 값 없음)을 내고 그 파일의 묶음 줄은 만들지 않는다. 시험 전체를 「실행 실패」로 돌리지 않는다 — 다른 줄의 판정은 그대로 남는다. 사유 글은 정해 둔 갈래 글자만 쓴다(「HTTP <코드>」·「응답이 너무 큼」·「CSV를 읽지 못함」·「CSV 줄이 너무 많음」·「CSV 칸이 너무 많음」·「XLSX를 열지 못함」·「풀린 크기가 상한을 넘음」·「XLSX 칸이 너무 많음」·「XLSX 글자가 너무 많음」) — 라이브러리의 오류 글자는 파일에서 온 글자를 담을 수 있어 싣지 않는다. HTTP 연결 오류는 `rest_error_text`를 거친다.

### 3.2 묶음과 줄

- **R5 묶음** — 파일마다 아래 묶음으로 나누고 묶음마다 보고서 줄 하나를 낸다. 줄의 값은 「어긋난 칸 수」, 기대값 0이다. 맞댄 칸 수를 함께 싣는다.

  | 파일 | 묶음 | 있어야 하는 때 | 줄의 열쇠 | 맞대는 리포트 값 |
  |---|---|---|---|---|
  | CSV | 스텝 표와 전체 줄 | 늘 | `step_id`(전체 줄은 `*`) | `steps[]`·`summary`의 건수·오류 수·`stats` |
  | CSV | 준비 스텝 블록 | 리포트에 `setup`이 있을 때만 | `setup_step_id` | `setup.ok`·`failed`·`interrupted`, `setup.steps[]` |
  | CSV | 응답 시간 기준 줄 | 리포트에 `latency_basis`가 있을 때만 | — | `latency_basis.selected` |
  | XLSX | `Summary` 시트 | 늘 | 이름(첫 칸) | F9의 이름 전부 |
  | XLSX | `Steps` 시트 | 늘 | `step_id` | CSV 스텝 표와 같다 |
  | XLSX | `Setup` 시트 | 리포트에 `setup`이 있을 때만 | `step_id` · 실패 종류 표는 `failure_kind` | CSV 준비 스텝 블록 + `status_counts` + 실패 종류 표 |
  | XLSX | `Windows` 시트 | 늘 | (`ts_second`, `step_id`) | `windows[]` |
  | XLSX | `Status` 시트 | 늘 | `status` | `status_distribution` |
  | XLSX | `Branches` 시트 | `if_breakdown`의 분기가 하나라도 있을 때만 | (`step_id`, `branch`) | `if_breakdown[].branches[]` |
  | XLSX | `Other basis` 시트 | 리포트의 `basis.window`가 있을 때만(F8) | 이름 · `step_id` | 첫 줄의 기준 이름 = 반대 기준, 반대 기준 리포트의 `summary`·`steps[]` |
  | XLSX | 시트 구성 | 늘 | 시트 이름 | 아래 R6 |

  XLSX 묶음은 리포트에서 기다릴 줄을 만들 수 없으면 줄·맞댄 칸 없이 「불일치」 한 줄(값 없음, 맞댄 칸 0)로 사유를 적는다: 「리포트에 summary가 없음」(`Summary`) · 「리포트에 summary·steps가 없음」(`Steps`) · 「리포트에 windows가 없음」(`Windows`) · 「리포트에 status_distribution이 없음」(`Status`) · 「리포트의 setup에 steps가 없음」(`Setup`) · 「반대 기준 리포트가 없음」 · 「반대 기준 리포트에 summary·steps가 없음」(`Other basis`) · 리포트 배열 상한(D2) 초과의 「리포트의 스텝 줄이 너무 많음」·「리포트의 초별 줄이 너무 많음」·「리포트의 상태 코드 줄이 너무 많음」·「리포트의 분기 줄이 너무 많음」·「리포트의 실패 종류가 너무 많음」. 리포트의 값을 읽지 못하면(정수가 아님 · 2^53 초과 · 유한하지 않음 · 글자가 아닌 `kind` · 참거짓이 아닌 `capped` · 배열이 아닌 `reasons` · `", "`나 `": "`가 든 상태 코드) 그 칸은 기다리는 글자가 없어 어떤 파일 값과도 같지 않다. `capped` 키가 없으면 거짓이다.

- **R6 시트 구성** — 「시트 구성」 줄은 시트 이름 집합을 본다. 어긋난 것 하나가 어긋난 칸 하나다: 있어야 하는데 없는 시트 · 없어야 하는데 있는 시트 · 아는 이름 아홉 밖의 시트 · 같은 이름이 둘. 있어야 하는 때: `Setup` = 리포트에 `setup`이 있음 · `Branches` = `if_breakdown`이 비지 않음 · `Insights` = `insights`가 비지 않음 · `Stairs` = `stair`가 있음 · `Other basis` = `basis.window`가 있음. `Insights`·`Stairs`는 있고 없음만 보고 안의 값은 맞대지 않는다(§6).
- **R7 양쪽 방향** — 묶음마다 ① 리포트에서 기다리는 줄·칸이 파일에 없으면 어긋난 칸 ② 파일에 리포트가 기다리지 않는 줄·칸(모르는 머리글, 리포트에 없는 열쇠, 같은 열쇠의 줄이 둘)이 있으면 어긋난 칸이다. 빠진 줄은 그 줄에 기다리던 칸 수만큼, 남는 줄은 한 칸으로 센다. 리포트 쪽에 같은 열쇠가 둘이면 그 열쇠의 칸은 모두 어긋난 칸이다(더하지 않는다 — 파일은 리포트의 줄을 하나씩 옮긴 것이다).
- **R8 맞댄 칸이 0이면 불일치** — 있어야 하는 묶음에서 맞댄 칸이 하나도 없으면 「일치」로 내지 않고 불일치로 낸다. 지금 시험 20개에는 이 규칙에 걸리는 것이 없다 — 모든 시험이 요청을 보내 `windows`·`status_distribution`이 비지 않고, `Branches`·`Setup`·`Other basis`는 내용이 있을 때만 있어야 하는 묶음이며, 모든 시험의 프로필에 응답 시간 기준이 적혀 있다(`grep -n 'latency_basis' crates/verify/src/cases.rs`).
- **R9 리포트에 블록이 없을 때** — 리포트에 `summary`·`steps`·`windows`·`status_distribution`이 통째로 없으면 그 묶음은 불일치(값 없음)다(`crates/verify/CLAUDE.md`의 「판정할 것을 다 판정했다」). 리포트의 `steps` 또는 `setup.steps`가 10,000개(`MAX_REPORT_STEPS`, 값만 올리면 되는 상수)를 넘어도 그 묶음은 줄·맞댄 칸을 만들지 않고 같은 모양의 불일치 한 줄(덧말 「리포트의 스텝 줄이 너무 많음」)을 낸다 — 기다리는 줄은 리포트에서 오고 붙기 방식에서는 대상이 고른다.

### 3.3 칸을 맞대는 약속

허용 폭은 없다. 모든 칸은 정확히 같아야 한다.

- **R10 건수 칸** — CSV는 십진 정수 글자(`^[0-9]+$`)이고 리포트의 정수와 같아야 한다. XLSX는 숫자 칸(`calamine`의 `Float` 또는 `Int`)이고 0 이상의 정수 값이며 리포트의 정수와 같아야 한다. 글자 칸에 든 숫자는 불일치다. 2^53을 넘는 값은 불일치로 낸다(숫자 칸이 정확히 담지 못한다).
- **R11 통계 칸(ms 소수 3자리)** — 리포트 `stats`의 µs 정수 `u`에 대해 CSV 칸은 글자가 정확히 「`u ÷ 1000`의 몫」 + `.` + 「나머지 세 자리」여야 한다(`^[0-9]+\.[0-9]{3}$`를 먼저 본다). XLSX 칸은 숫자 칸이고 값이 `u as f64 / 1000.0`과 비트까지 같아야 한다(두 쪽 모두 같은 나눗셈의 결과를 글자로 옮겼다 읽은 것이다). `capped`는 CSV에서 글자 `true`·`false`, XLSX에서 참거짓 칸이고 리포트 `stats.capped`(없으면 거짓)와 같아야 한다.
- **R12 값 없음** — 스텝 표·전체 줄·`Summary`·`Other basis`의 통계 아홉 칸은 「리포트의 그 줄에 `stats`가 없음, 또는 리포트의 `sample.default`가 `passed`이고 그 줄의 건수 = 오류 수」이면 모두 비어야 하고, 아니면 모두 차 있어야 한다. 리포트에 `sample`이 없으면(옛 컨트롤러) 기본 표본을 `all`로 본다. `Summary`·`Other basis`의 요약 줄은 값 칸만 비고 이름은 있어야 한다. `Windows` 시트의 응답 시간 다섯 칸은 「`sample.default`가 `passed`이고 그 줄의 건수 = 오류 수」일 때만 비어야 한다(창에는 `stats`가 없다 — F11). 이 조건은 검증 도구가 리포트 JSON에서 따로 판단한다.
- **R12a XLSX의 빈 글자** — 기다리는 글자가 빈 글자이면 XLSX에는 칸이 아예 없어야 한다(F21 — 빈 글자는 쓰이지 않는다). 걸리는 자리: `Summary`의 `validity_reason_kinds`(사유가 없을 때 — 이름 칸만 있다), `Setup`의 `status_counts`(그 스텝의 코드가 없을 때). XLSX에서 「빈 칸」은 칸이 없거나 `Empty`인 것이다.
- **R13 정수 ms 칸과 60초 자르기(US5)** — 준비 스텝의 `p50_ms`·`p95_ms`·`max_ms`와 `Windows` 시트의 `p50_ms`·`p95_ms`·`p99_ms`는 `min(리포트 값, 60000)`이어야 한다. 그 줄의 `capped`는 준비 스텝에서 「세 값 가운데 하나라도 60,000 이상」, `Windows`에서 「리포트 창의 `capped`가 참이거나 세 값 가운데 하나라도 60,000 이상」이어야 한다. `Windows`의 `mean_ms`는 리포트 `mean_us`가 있으면 R11의 XLSX 규칙으로, 없으면 비어야 한다.
- **R13a `over60`의 줄(US5)** — 묶음 줄만으로는 「잘림이 실제로 걸린 파일」과 「걸릴 일이 없던 파일」이 구별되지 않는다. `over60` 시험에는 파일마다 줄 둘을 더한다: 「<파일> · 전체 줄의 최대」(기대값 60,000ms — CSV 글자 `60000.000`, XLSX 값 60000) · 「<파일> · 전체 줄의 잘림 표시」(기대값 1 = 참). 기대값은 리포트가 아니라 ③b R14·R27이 정한 약속 값이다. XLSX는 `Steps` 시트의 `*` 줄을 본다.
- **R14 `Summary`의 나머지** — `rps`는 숫자 칸이 리포트 `summary.rps`와 비트까지 같아야 한다(workspace의 `serde_json`이 `float_roundtrip`이라 JSON을 거친 값이 그대로다 — F22. 구현 중 여기서 어긋나면 허용 폭을 넣지 말고 멈춰 원인을 확인해 보고한다). `duration_seconds`는 리포트의 정수와 같아야 한다(리포트 값이 음수여도 파일이 같은 값이면 같다 — 이 조각은 옮겨 적기만 본다). `validity_level`은 리포트 `validity.level` 글자, `validity_reason_kinds`는 `validity.reasons[].kind`를 쉼표로 이은 글자(R12a). `basis`·`basis_default`·`basis_state`는 리포트 `basis.selected`·`default`·`state`의 글자, `basis_ramp_seconds`·`basis_discard_seconds`는 `basis.config`의 값, `basis_window_start_ms`·`basis_window_end_ms`·`basis_measured_seconds`는 `basis.window`의 값(구간이 없으면 세 이름이 없어야 한다). `latency_sample`은 `sample.default`, `latency_basis`는 `latency_basis.selected`(블록이 없으면 이름이 없어야 한다). 이름 집합은 기다리는 것과 정확히 같아야 한다.
- **R14a `Other basis` 시트의 모양** — 첫 줄은 이름 `basis`와 기준 글자이고 그 글자는 반대 기준(`whole` ↔ `steady`)이어야 한다. 이어지는 이름·값 줄은 첫 칸이 `step_id`인 줄(스텝 표의 머리) 앞까지다. 그 뒤는 스텝 표다.
- **R15 글자 칸** — 스텝 id·코드·분기 이름은 글자 그대로 같아야 한다. F14의 `'` 규칙은 구현하지 않는다 — 시험의 스텝 id는 그 규칙에 걸리지 않고(F20), 걸리는 날에는 불일치로 드러난다. `Setup` 시트의 `status_counts`는 「코드: 건수」를 `, `로 나눠 읽어 리포트 `status_counts`와 열쇠·값이 같은지 본다. 실패 종류 표는 준비 스텝들의 `failure_kinds`를 종류별로 더한 것과 맞대고, 리포트에 실패 종류가 하나도 없으면 표가 없어야 한다. `Setup` 시트의 `name` 칸은 맞대지 않는다(숫자가 아니고, 맞대려면 시나리오 YAML을 읽어야 한다) — 모르는 머리글로 세지 않는다.
- **R16 CSV의 모양** — 블록은 빈 줄로 나뉜다. 첫 블록의 머리글 집합은 F4 ①의 열둘과 정확히 같아야 한다. 준비 스텝 블록은 머리 둘(세 칸짜리 · 일곱 칸짜리)을 그 글자로 찾는다. 기다리지 않는 블록·줄이 있으면 그 파일의 「스텝 표와 전체 줄」 묶음에 어긋난 칸으로 더한다. CSV 읽기는 RFC 4180의 따옴표·따옴표 겹쓰기·칸 안의 줄바꿈을 다룬다.

### 3.4 근거 남기기

- **R17 `--dump-exports`** — 플래그를 주면 시험마다 맞댄 칸 전부를 `exports-<시험 id>.csv`로 결과 폴더에 쓴다. 칸: 파일(`csv`·`xlsx`와 기준) · 묶음 · 줄의 열쇠 · 칸 이름 · 파일 값 · 리포트에서 기다린 값 · 같음 여부. 받은 파일 자체는 저장하지 않는다. 「돌리지 않음」·「실행 실패」 시험은 쓰지 않는다. 절대 시각은 R19a를 따른다.
- **R18 `raw.json`** — 묶음 줄은 다른 줄과 같은 모양으로 `items`에 들어가고, 맞댄 칸 수와 어긋난 칸 목록(R19와 같은 내용)을 함께 싣는다.
- **R19 덧말** — 어긋난 칸이 있는 묶음 줄 아래에 덧말로 「줄의 열쇠 · 칸 이름: 파일 <값>, 리포트 <값>」을 `EXTRA_ROWS`(20)개까지 한 줄에 하나씩 적고, 넘으면 「보이지 않은 나머지 n칸」을 덧붙인다. 파일에서 온 글자는 64자에서 자르고 `echo_text`와 같은 방식으로 다룬다(제어 문자와 방향을 바꾸거나 폭이 없는 글자(U+200B–U+200F, U+202A–U+202E, U+2060–U+2069, U+2028, U+2029, U+FEFF)는 `?`, 자르면 `…` — `echo_text`와 달리 줄바꿈·탭도 `?`로 바꾼다). 같은지는 자르기 전의 글자로 본다. CSV는 줄이 1,000,000개를 넘거나 모든 줄의 칸이 합쳐 1,000,000개를 넘으면 읽지 않고 R4로 낸다.
- **R19a 절대 시각을 싣지 않는다** — 걸리는 값은 둘이다.
  - `Windows`의 `ts_second`(줄의 열쇠): 맞대기는 리포트의 창과 값 그대로 한다. 보고서·`raw.json`·`exports-*.csv`에는 ③b의 초별 줄과 같은 번호로 적는다 — 기준 초는 `seconds.rs`의 `base_second`, 번호를 계산하는 범위는 `compare.rs`의 `STRAY_SECS` 범위를 그대로 쓴다(맞대는 함수가 그 둘을 입력으로 받는다). 정수 값이 아닌 `ts_second`는 「기다리지 않는 줄」이다. 범위 밖의 초도 맞대기는 한다 — 번호만 적지 않고 「범위 밖의 초」로 수를 센다.
  - `Summary`의 `basis_window_start_ms`·`basis_window_end_ms`: 맞대기는 리포트 값과 정확히 같은지로 한다. 적을 때는 값을 적지 않고 「같음」 또는 「리포트 값과의 차이 <n>ms」만 적는다. 차이는 두 값이 모두 유한한 정수이고 차이의 크기가 60,000ms 안일 때만 계산하고, 아니면 「다름」만 적는다. `Other basis` 시트에는 이 이름이 없다(F10).
  - 시각으로 보이는 숫자: XLSX 줄의 덧말과 덤프의 `row`·`got`·`want`에 적히는 숫자 가운데 초로 읽어도 ms ÷ 1000으로 읽어도 시험 틀의 초 범위(첫 요청 초 − 60 ..= 마지막 요청 초 + 60) 안이거나 리포트가 준 시각 값(`windows[].ts_second`, `basis.window` 두 끝 ÷ 1000) 하나하나의 앞뒤 60초 안인 것은 「시각으로 보이는 값」으로 바꿔 적는다. 같은지의 판정은 바꾸기 전의 실제 값으로 이미 끝난다. `Steps` 시트 `*` 줄의 최대 칸 값이 시각으로 보이면 「전체 줄의 최대」 줄의 값을 비워 둔다(값 없음). `Windows`의 머리글 칸이 글자가 아니면 칸의 값을 적지 않고 「글자가 아닌 머리글」로 적는다. 한계: 리포트의 시각 값이 0 가까이면 덧말의 0..60(초로 읽을 때)과 0..60,000(ms로 읽을 때) 숫자도 가려진다.

### 3.5 대상이 준 것을 다루는 약속

- **R20 크기** — 파일 본문은 `MAX_BODY`까지만 읽는다. XLSX는 열기 전에 zip의 항목을 하나씩 **실제로 풀어** 크기를 세고(항목마다 「남은 상한 + 1」바이트까지만 읽는다), 합이 256 MiB를 넘으면 열지 않고 R4로 낸다. 적힌 크기(zip 머리의 값)는 믿지 않는다 — 대상이 고르는 수다. `zip` 크레이트를 `crates/verify`에 직접 더한다 — `calamine`이 쓰는 것과 같은 2.x이고 `default-features = false, features = ["deflate"]`로 적는다(기본 기능을 켜면 Cargo가 기능을 합쳐 `calamine`이 여는 압축 방식까지 넓어지고 C로 된 크레이트가 딸려 온다 — `calamine` 0.26.1 `Cargo.toml`의 `zip` 줄). 256 MiB는 값만 올리면 되는 상수다. plan에서 전체 판의 가장 큰 파일의 풀린 크기를 재어 적는다. 바이트가 zip 서명으로 시작하지 않으면 열지 않고, 시트가 아닌 항목은 하나에 16 MiB까지만 풀며, 글자 칸의 바이트 합은 64 MiB까지만 담는다(조각 B plan D9–D11).
- **R21 시트 읽기** — `calamine`의 `worksheet_range`는 쓰지 않는다(가장 먼 칸의 자리만큼 빽빽하게 잡는다 — F23). `worksheet_cells_reader`로 칸을 하나씩 읽고, 줄이 1,048,576개·칸이 64개를 넘는 자리(0부터 센 번호로 줄 1,048,576 이상·칸 64 이상)의 칸은 담지 않고 「기다리지 않는 칸」으로 수만 센다. 맞대는 시트만 읽는다(`Insights`·`Stairs`는 이름만 보고 열지 않는다). `next_cell`만 부르고 `next_formula`는 부르지 않는다(공유 수식 번호만큼 자리를 잡는다). 읽어 둔 칸의 메모리는 R20의 상한에 상수 배로 묶인다(칸 하나가 XML보다 메모리에서 더 크다). 덧말·`--dump-exports`에 적는 「기다리지 않는 줄」은 `EXTRA_ROWS` 규칙을 따른다. 읽은 칸(맞대는 시트 일곱에서 비어 있지 않은 칸 — 자리가 범위 밖이거나 같은 자리에 둘째로 와서 담지 않은 칸도 센다)의 합이 4,000,000개(`MAX_XLSX_CELLS`, 값만 올리면 되는 상수)를 넘으면 읽지 않고 R4로 낸다(조각 B plan D1).
- **R22 숫자** — 파일에서 읽은 숫자는 `is_finite`를 본다. 유한하지 않으면 그 칸은 불일치다.

### 3.6 되돌려 확인과 테스트

- **R23 순수 함수** — 맞대기는 「읽은 칸들(글자·숫자·참거짓·빈 칸) + 리포트 JSON(+ 반대 기준 리포트) + 정답 기록의 첫 초·끝 초 → 묶음 줄」인 순수 함수로 둔다. 읽기(CSV 글자 → 칸들, XLSX 바이트 → 칸들)는 따로 둔다.
- **R24 되돌려 확인** — 비교가 정말 잡는지를 테스트로 남긴다. 일치하는 칸들·리포트 한 벌에서 한 곳씩 어긋나게 해 그 묶음이 불일치가 되는 것을 본다. 적어도: 통계 칸 값 1µs 다름 · 건수 1 다름 · 스텝 줄 빠짐 · 스텝 줄 남음 · 머리글 이름 바뀜 · 차 있어야 할 칸이 빔 · 비어야 할 칸이 참 · `capped` 뒤집힘 · 60,000을 넘는 정수 ms 칸이 잘리지 않음 · 읽을 수 없는 파일 · 맞댄 칸 0 · (조각 B) 있어야 할 시트 없음 · 모르는 시트 있음 · 없어야 할 `Setup` 시트 있음 · `Other basis`의 기준 이름이 같은 기준 · `Other basis`가 같은 기준 값을 담음 · `Summary` 이름 하나 빠짐 · 빈 글자여야 할 자리에 칸이 있음 · 숫자여야 할 칸이 글자 · 아주 먼 자리(마지막 줄·마지막 칸)에 칸 하나가 있는 XLSX가 메모리를 잡지 않고 불일치로 나옴 · 적힌 크기는 작고 풀면 상한을 넘는 XLSX가 열리지 않음.
- **R25 실제 파일** — `crates/controller/tests/measurement_truth_test.rs`에서 둘을 본다. ① 짧은 판: 실제 컨트롤러가 낸 파일로 묶음 줄이 모두 「일치」이고, 시험마다 기다리는 묶음 줄이 다 있다(이름 목록). ② 짧은 판에 없는 모양: 준비 스텝·분기·진단·유지 구간(반대 기준 포함)·60초 넘는 값을 담은 리포트를 만들어 컨트롤러의 `report_to_csv`(조각 A)·`report_to_xlsx`(조각 B)에 넣고, 그 바이트와 같은 리포트의 JSON을 검증 도구의 읽기·맞대기에 넣어 모두 「일치」인 것, 리포트의 값 하나를 바꿔 넣으면 불일치인 것을 본다(이 테스트 파일은 이미 `handicap-verify`를 쓰고 `export`는 공개 모듈이다).
- **R26 독립성** — `tests/deps_test.rs`와 `just verify-measurement-deps`가 지금처럼 통과한다. `calamine`·`zip`은 `crates/verify`의 의존으로 더한다(조각 B).

### 3.7 길이·실측

- **R27 실측** — 이 슬라이스에는 허용 폭 상수가 없다. 조각마다 전체 판을 이 맥에서 3번, 짧은 판을 5번 돌려 묶음 줄이 모두 「일치」인지, 항목 수와 길이가 얼마가 됐는지를 `docs/dev/measurement-verification.md`에 적는다(지금 830항목 · 502초). 시험마다 파일과 리포트를 더 받으므로(R1·R2) 길이가 조금 는다. 어긋나면 덮지 않고 멈춰 `--dump-exports`와 함께 사용자에게 보고한다.
- **R28 `Item`** — 묶음 줄은 값 둘을 더 싣는다: 맞댄 칸 수, 어긋난 칸 목록(R19). 지금 `Item`의 `note` 하나로는 「맞댄 칸 n」과 목록을 함께 실을 수 없으므로 칸을 더한다. 다른 줄의 모양은 바꾸지 않는다.
- **R29 붙기 방식의 옛 컨트롤러** — 내보내기 주소가 404면 R4의 「HTTP 404」 줄이 난다. `MIN_VERSION`은 이 슬라이스에서 올리지 않는다(주소는 v0.19.0에 이미 있다 — `git show v0.19.0:crates/controller/src/app.rs | grep -n 'report.csv'`로 plan에서 확인).

## 4. 구현에 맡기는 것

- 모듈 나누기(읽기·기다리는 칸 만들기·맞대기), 타입 이름, `Item`에 맞댄 칸 수를 싣는 법.
- 파일을 받는 자리(`execute` 안 또는 그 뒤)와 이미 받은 리포트를 다시 쓰는 법.
- `--dump-exports` CSV의 정확한 칸 이름.
- R25 ②의 리포트를 만드는 법(테스트 안에서 `ReportJson`을 짓는 법).

## 5. 보고서

- 시험마다 지금 줄들 뒤에 소제목 「내보낸 파일」을 더하고 그 아래 묶음 줄을 둔다. 유지 구간 시험은 기준마다 줄 이름에 기준을 붙인다.
- 줄 이름: 「CSV · 스텝 표와 전체 줄」·「CSV · 준비 스텝 블록」·「CSV · 응답 시간 기준 줄」·「XLSX · 시트 구성」·「XLSX · 요약 시트」·「XLSX · 스텝 시트」·「XLSX · 준비 스텝 시트」·「XLSX · 초별 값 시트」·「XLSX · 상태 코드 시트」·「XLSX · 분기 시트」·「XLSX · 다른 기준 시트」. 유지 구간 시험은 앞에 「run 전체 기준 」·「유지 구간 기준 」을 붙인다.
- 줄 모양은 지금의 「기대값 0」 줄이다: 값 = 어긋난 칸 수, 기준 = 「기대값 0」. 맞댄 칸 수는 그 줄의 덧말 칸(지금 `note`가 놓이는 자리)에 「맞댄 칸 n」으로 적는다. 어긋난 칸의 목록(R19)은 초별 줄의 덧말과 같은 모양(줄 아래 표 폭 전체)으로, 칸 하나를 한 줄씩 적는다. `over60`의 두 줄(R13a)은 지금의 「기대값」 줄 모양 그대로다.
- 「이 결과가 말해 주는 것」에 한 문장을 더한다: 내려받은 CSV·XLSX의 숫자가 리포트와 같다는 것(모두 일치일 때).
- 「이 결과만으로 판단할 수 없는 것」에서 「CSV·XLSX·인쇄 숫자와 리포트 API의 일치」를 지우고 이렇게 바꾼다: 비교 내보내기·계단 내보내기·진단 내보내기와 XLSX의 진단·계단 시트, 인쇄 숫자와 리포트의 일치(조각 A만 들어간 동안은 「XLSX」도 여기에 남긴다) · 파일은 늘 통과한 요청 기준(기본 표본)이라 실패한 요청·모든 요청 기준의 파일은 없다는 것 · 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계).
- 모양 확인: 구현 뒤 표본 보고서(`VERIFY_SAMPLE_OUT`)와 실제 전체 판 보고서를 인쇄 폭 718px에서 넘침을 잰다. 덧말이 가장 긴 경우(어긋난 칸 20개 + 나머지 줄, 64자 글자)로 잰다. 화면 규칙으로도 잰다.

## 6. 하지 않는 것

- **비교 내보내기**(`compare.csv`·`compare.xlsx`·`compare-insights.csv`) — 다음 조각. 변화량·변화율처럼 어느 리포트에도 없는 숫자가 있어 검증 도구가 따로 계산해야 하고 run 둘을 묶는 새 시험이 필요하다.
- **인쇄 숫자** — 그다음 조각. 브라우저가 그리므로 Playwright로 실제 run의 인쇄 화면을 열어 맞댄다(검증 도구 실행 파일 밖).
- **계단 CSV·`Stairs` 시트** — 계단 run이 시험에 없다. `Stairs` 시트는 있고 없음만 본다.
- **진단 CSV·`Insights` 시트의 내용** — 글 위주다. 시트는 있고 없음만 본다.
- **표본을 고른 파일** — 내보내기 주소가 `sample`을 받지 않는다(F2). 화면에서 표본을 바꿔도 파일은 통과한 요청 기준이라는 것은 제품 쪽 물음으로 roadmap §B에 적는다. 이 조각에서 고치지 않는다.
- **기준 인자 없이 받은 유지 구간 run의 파일** — 인자가 없으면 기본 기준이 온다는 것은 리포트 쪽에서 이미 본다. 파일은 두 기준을 이름 붙여 받는다.
- 파일 이름(`Content-Disposition`)·칸 순서·서식(색·폭)·`Setup` 시트의 `name` 칸.
- 컨트롤러의 내보내기 코드는 고치지 않는다. 불일치가 나오면 멈춰 보고하고, 고치는 일은 따로 정한다.

## 7. 보안

- 파일은 대상이 준 것이다. 크기(R20)·줄 수(R21)·숫자(R22)·보고서와 터미널에 찍는 글자(R19)를 다룬다. 붙기 방식은 남의 Handicap이 준 XLSX(zip)를 연다 — 풀린 크기 상한이 이 조각의 새 표면이다.
- 보고서·`raw.json`·`exports-*.csv`에 호스트 이름·사용자 이름·IP·경로·절대 시각을 넣지 않는다. 받은 파일 자체는 저장하지 않는다.
- 내보내기 주소는 지금의 `client_with_timeout` 클라이언트로 부른다(리다이렉트를 따라가지 않는다).
- `finish-slice` §0의 grep과 상관없이 `security-reviewer`를 돌린다(대상이 준 파일을 읽는 새 자리).

## 8. 검증

- 단위: R24의 되돌려 확인, CSV 읽기(따옴표·겹쓰기·칸 안 줄바꿈·빈 줄 블록), XLSX 읽기(숫자·글자·참거짓·빈 칸).
- 게이트: `cargo nextest`(짧은 판 테스트 R25 포함), `just verify-measurement-deps`.
- 라이브: `just verify-measurement` 전체 판 3번(R27) — 종료 코드 0, 묶음 줄 모두 「일치」. `--dump-exports`를 준 한 번에서 `exports-over60.csv`의 전체 줄 `max_ms`가 `60000.000`·`capped`가 참인 것(US5), `exports-steady.csv`에 두 기준의 CSV 줄이 있는 것(US3, 조각 A)과 `Other basis`가 있는 것(조각 B), `exports-setup.csv`에 준비 스텝 블록(조각 A)·시트(조각 B)가 있는 것을 연다. 조각 A의 라이브는 CSV 몫만으로 통과한다. 붙기 방식으로 한 번(`just run-controller`로 띄운 컨트롤러).
- 되돌려 확인(라이브): 컨트롤러의 내보내기 코드를 한 줄 일부러 틀리게 고친 빌드로 짧은 판을 돌려 그 묶음이 불일치로 나오고 종료 코드가 0이 아닌 것을 본 뒤 되돌린다(US4). 커밋하지 않는다.
- 모양: §5의 넘침 재기.
