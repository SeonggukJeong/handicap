# verify-export-compare — 측정 검증 ③c: 비교 내보내기와 리포트의 일치 (`compare.csv`·`compare.xlsx`)

- 유형: `platform`
- 날짜: 2026-12-08
- 상태: **조각 A 완료**(verify-export-compare A, 코드 `daba129c`..`8557bbb5`, 판단·연기 roadmap §B121). **조각 B 완료**(verify-export-compare B, 코드 `c2013965`..`f834163c`, plan `docs/superpowers/plans/2026-12-08-verify-export-compare-b.md`, 판단·연기 roadmap §B122).
- 출처: roadmap §A20 ③c의 둘째 슬라이스(run 하나의 CSV·XLSX → **비교 내보내기** → 인쇄). §B120 (1).
- 사용자 결정(2026-12-08): 비교할 run은 **전용 비교 시험**으로 만든다(「추천 안으로 진행」) · US 셋 승인(「그래 진행하자」) · 진단 파일(`compare-insights.csv`)은 이 슬라이스에서 빼고 진단 네 곳을 다음 작은 조각 하나로 묶는다(같은 승인).
- 앞 단계: `docs/superpowers/specs/2026-12-07-verify-export-design.md`(아래 「앞 spec」). 이 문서는 앞 spec의 요구사항(읽기 상한·글자 다루기·묶음 줄 모양·덤프)을 그대로 이어받고 새로 더하는 것만 적는다. 앞 spec의 요구사항 번호는 「앞R4」처럼 적는다.
- 엔진·워커·컨트롤러 본체·proto·DB·UI 변화 없음. `crates/verify`, 컨트롤러 테스트 하나(`crates/controller/tests/measurement_truth_test.rs`), 문서.
- **두 조각으로 나눠 낸다**(§3.0 — 조각 A 비교 시험·받기·CSV·보고서, 조각 B XLSX). plan도 조각마다 하나다. 앞 spec과 같은 나눔이다.
- 목업: 새로 만들지 않는다. 보고서는 지금 있는 모양(시험 블록 · 소제목 「내보낸 파일」 · 「기대값 0」 줄 · 줄 아래 덧말)만 쓴다(§5). 구현 중 새 CSS 규칙이 필요해지면 멈추고 목업부터 만든다.

## 사용자 스토리 (US)

- **US1**: 도입담당이 비교 CSV·XLSX를 근거로 건네려는 상황에서 run마다의 값이 그 run의 리포트와 같은지 확인한다 — 성공하면 보고서에서 비교 시험마다 두 파일의 값이 각 run의 리포트와 맞대어진 판정을 본다.
- **US2**: 도입담당이 「이전보다 몇 % 달라졌다」를 근거로 건네려는 상황에서 그 계산이 옳은지 확인한다 — 성공하면 검증 도구가 리포트 둘에서 따로 계산한 변화율과 파일의 변화율이 맞대어진 판정을 본다.
- **US3**: 도입담당이 보고서의 「일치」를 믿으려는 상황에서 어긋남이 묻히지 않는지 확인한다 — 성공하면 값·변화율이 다르거나 파일을 읽을 수 없을 때 「불일치」 행이 나오고 종료 코드가 0이 아니다.

## 1. 지금 상태 (확인한 사실과 그 명령)

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 비교 내보내기 주소는 셋이다: `/api/scenarios/{id}/runs/compare.csv`·`compare.xlsx`·`compare-insights.csv`. v0.19.0에도 있다. | `grep -n 'compare' crates/controller/src/app.rs`, `git show v0.19.0:crates/controller/src/app.rs \| grep -n 'compare'` |
| F2 | 인자는 `run_ids`(쉼표로 나눈 run id, 순서 유지)와 `baseline`(그 가운데 하나)이다. run은 2개 이상 50개 이하, 모두 그 시나리오의 run이고 끝난 run이어야 한다. 어기면 400(없는 run·시나리오는 404). | `grep -n 'async fn resolve_comparison' -A 44 crates/controller/src/api/runs.rs`, `grep -n 'const MAX_COMPARE_RUNS' crates/controller/src/api/runs.rs` |
| F3 | 비교 파일은 run마다 기준·표본 인자 없이 만든 리포트로 만든다(= 그 run의 기본 기준·기본 표본. 유지 구간을 준 run은 유지 구간 기준). | F2의 첫 명령 출력의 `build_report_for_run_with(&state.db, id, None, None, BasisBlock::NameOnly)` |
| F4 | 요약 지표는 열 개이고 순서는 `p50_ms`·`p90_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`min_ms`·`max_ms`·`stdev_ms`·`rps`·`error_rate`. 스텝 지표는 여섯이고 순서는 `p95_ms`·`mean_ms`·`min_ms`·`max_ms`·`stdev_ms`·`p90_ms`. | `grep -n 'const SUMMARY_METRICS' -A 12 crates/controller/src/export.rs`, `grep -n 'const STEP_METRICS' -A 3 crates/controller/src/export.rs` |
| F5 | 요약의 시간 지표 값은 `summary.stats`의 µs ÷ 1000이다. 「기본 표본이 통과한 요청이고 건수 = 오류 수」이거나 `stats`가 없으면 값 없음이다. `rps`는 `summary.rps`, `error_rate`는 `errors ÷ count`(건수 0이면 0)다. 스텝 값은 같은 규칙을 그 스텝 줄에 건 것이고, 그 run에 스텝이 없으면 값 없음이다. | `grep -n 'fn summary_value' -A 24 crates/controller/src/export.rs`, `grep -n 'fn step_value' -A 7 crates/controller/src/export.rs`, `grep -n 'fn latency_missing' -A 3 crates/controller/src/export.rs` |
| F6 | 「잘림」: `p50`·`p90`·`p95`·`p99`·`min`·`max`는 µs 값이 60,000,000 이상이면, `mean`·`stdev`는 `stats.capped`가 참이면 잘린 값이다. `rps`·`error_rate`는 잘리지 않는다. | `grep -n 'fn stat_val' -A 18 crates/controller/src/export.rs`, `grep -n 'const CAP_US' crates/controller/src/latency_stats.rs` |
| F7 | 변화율은 `(값 − 기준) ÷ 기준`이고 기준이 0이면 없다. 한쪽이라도 잘린 값이면 변화율을 내지 않고 「잘림」으로 표시한다. | `grep -n '^fn delta(' -A 22 crates/controller/src/export.rs`, `grep -n 'fn delta_of' -A 14 crates/controller/src/export.rs` |
| F8 | `compare.csv`의 모양. 머리글: `metric`, run마다 run id(기준 run은 뒤에 ` (base)`), 기준이 아닌 run마다 `delta_pct <run id>`. 줄: 요약 지표 열 줄 → 스텝 id를 정렬한 순서로 스텝마다 여섯 줄(`step:<스텝 id>:<지표>`) → 준비가 있는 run이 하나라도 있으면 `setup_ok`·`setup_failed` 두 줄 → `basis` 블록이 있는 run이 하나라도 있으면 `basis` 줄 → `latency_basis` 블록이 있는 run이 하나라도 있으면 `latency_basis` 줄. | `grep -n 'pub fn comparison_to_csv' -A 100 crates/controller/src/export.rs` |
| F9 | `compare.csv`의 칸 글자. 시간 값: µs를 ms 소수 3자리로. `rps`·`error_rate`·준비 수: Rust `f64`의 기본 글자. 값 없음: 빈 칸. `delta_pct`: 둘 다 값이 있을 때 잘림이면 `capped`, 변화율이 있으면 소수 6자리(`{:.6}`), 없으면 빈 칸. 한쪽이라도 값이 없으면 빈 칸. 준비 두 줄의 `delta_pct`는 잘림 규칙 없이 변화율만. `basis`·`latency_basis` 줄은 run마다 글자(`steady`·`whole`, `header`·`body` — `latency_basis` 블록 없는 run은 `header`)이고 변화율 칸은 비었다. | `grep -n 'fn val_text' -A 3 crates/controller/src/export.rs`, `grep -n 'fn delta_csv' -A 13 crates/controller/src/export.rs`, `grep -n 'fn ms3' -A 3 crates/controller/src/export.rs`, `grep -n 'fn basis_label' -A 6 crates/controller/src/export.rs`, `grep -n 'fn comparison_latency_basis_label' -A 3 crates/controller/src/export.rs`, F8의 명령 |
| F10 | `compare.xlsx`의 시트: `Summary` · `Steps` · `Step stats` · `Setup`(준비가 있는 run이 하나라도 있을 때) · `Runs` · `Insights`(진단이 있는 run이 하나라도 있을 때). | `awk '/^pub fn comparison_to_xlsx/,/^pub fn report_to_xlsx/' crates/controller/src/export.rs \| grep -n 'set_name('` |
| F11 | XLSX의 값 칸은 숫자 칸이고(시간은 µs ÷ 1000의 `f64`) 값 없음은 칸이 없다. 변화 칸은 글자 칸이고 기준·비교 둘 다 값이 있을 때만 있다. 글자: 잘림이면 방향에 따라 `▲ —`·`▼ —`·`—`, 아니면 변화율이 없을 때(기준 0) 값이 0보다 크면 `▲ 신규`·아니면 `동일`, 변화율이 양수면 `▲ +x.x%`·음수면 `▼ -x.x%`·0이면 `+0.0%`. 잘림의 방향: 비교 쪽만 잘렸고 값 ≥ 기준이면 `▲ —`, 기준 쪽만 잘렸고 기준 ≥ 값이면 `▼ —`, 그 밖(둘 다 잘림 포함)은 `—`. | `grep -n 'fn delta_cell_text' -A 17 crates/controller/src/export.rs`, `grep -n 'fn format_pct' -A 4 crates/controller/src/export.rs`, `grep -n 'fn write_delta_cell' -A 18 crates/controller/src/export.rs`, F7의 둘째 명령 |
| F12 | 시트의 칸 자리. `Summary`: 머리 `metric`, run마다(기준은 ` (base)`), `Δ% <run id>`. `Steps`: 머리 `step_id`, run마다 run id(` (base)` 없음), `Δ% <run id>` — 값은 F5 규칙으로 낸 스텝의 `p95_ms`(`stats.p95_us ÷ 1000`, 값 없음이면 칸 없음 — 리포트 스텝의 정수 `p95_ms` 칸이 아니다). `Step stats`: 머리 `step_id`·`metric`, run마다(기준은 ` (base)`), `Δ% <run id>`. `Setup`: 머리 `metric`, run마다(기준은 ` (base)`), `Δ% <run id>` — 줄은 `setup_ok`·`setup_failed`, 이어서 준비 스텝마다 `<스텝 id> p95_ms`(60,000에서 자른 정수 ms)·`<스텝 id> error_count`. 준비 스텝의 순서는 기준 run의 순서, 그 뒤 다른 run에만 있는 것. `Runs`: 머리 `run_id`·`label`·`status`·`started_at`·`ended_at`·`count`, (`basis` 블록이 있는 run이 하나라도 있으면) `basis`, `latency_sample`, (`latency_basis` 블록이 있는 run이 하나라도 있으면) `latency_basis`. run마다 한 줄. | `awk '/^pub fn comparison_to_xlsx/,/^pub fn report_to_xlsx/' crates/controller/src/export.rs`(전체를 읽음), `grep -n 'fn setup_step_order' -A 20 crates/controller/src/export.rs` |
| F13 | 검증 도구는 비교 주소를 부르지 않는다. 시험 하나는 시나리오 하나와 run 하나를 만든다. | `grep -c 'compare\.csv\|compare\.xlsx' crates/verify/src/*.rs` → 모두 0, `grep -n 'async fn execute' -A 50 crates/verify/src/driver.rs` |
| F14 | 정답 서버는 시험 id로 응답 규칙을 등록하고(`/t/<시험 id>`), 같은 id로 다시 등록하면 규칙과 기록이 새것으로 바뀐다. | `grep -n 'pub fn register' -A 13 crates/verify/src/server.rs` |
| F15 | 시나리오는 `PUT /api/scenarios/{id}`로 고칠 수 있다(본문에 `yaml`·`version`). `version`은 지금 시나리오의 버전과 같아야 하고(다르면 409) 고칠 때마다 1씩 오른다 — 만들기·고치기 응답이 돌려준다. run은 만들 때의 시나리오를 품는다. | `grep -n 'pub async fn update' -A 18 crates/controller/src/api/scenarios.rs`, `crates/controller/CLAUDE.md`의 「Scenario snapshot vs current scenario」 줄 |
| F16 | 조각 A·B의 읽기 코드(`exports::parse_csv`, `xlsx_read`), 맞대기 틀(`Bundle`·`CellCheck`·`export_item`), 덤프(`exports_csv`)가 있다. `exports_xlsx.rs`는 1,499줄이다. XLSX 읽기는 이름이 `READ_SHEETS`(일곱: `Summary`·`Steps`·`Setup`·`Windows`·`Status`·`Branches`·`Other basis`)에 든 시트만 열고, 칸 번호 64 이상(`MAX_COLS`)의 칸은 담지 않는다. 시트 구성 줄은 `KNOWN_SHEETS`(아홉)로 본다. `Step stats`·`Runs`는 두 목록에 없다. | `grep -n 'pub fn parse_csv\|pub(crate) struct Bundle\|pub struct CellCheck\|pub fn exports_csv' crates/verify/src/exports.rs`, `wc -l crates/verify/src/exports_xlsx.rs`, `grep -n 'pub const READ_SHEETS' -A 9 crates/verify/src/xlsx_read.rs`, `grep -n 'pub const MAX_COLS' crates/verify/src/xlsx_read.rs`, `grep -n 'pub const KNOWN_SHEETS' -A 11 crates/verify/src/exports_xlsx.rs` |
| F17 | 보고서의 「이 결과만으로 판단할 수 없는 것」에 「비교 내보내기·계단 내보내기·진단 내보내기·XLSX의 진단·계단 시트·인쇄 숫자와 리포트의 일치」가 적혀 있다. | `grep -n '비교 내보내기' crates/verify/src/report.rs` |
| F18 | `raw.json`과 보고서는 붙기 방식에서만 시험의 run id를 싣는다(띄우기 방식은 싣지 않는다). 시험 결과의 run id 칸은 하나짜리(`Option<String>`)다. | `grep -n 'run_id: if target.attached' crates/verify/src/driver.rs`, `grep -n 'run_id' crates/verify/src/report.rs` |
| F19 | 전체 판은 시험 20개(986항목 · 502초), 짧은 판은 여섯이다. | `docs/dev/measurement-verification.md` 7절 「실측(조각 B)」, `grep -n 'pub fn suite' -A 18 crates/verify/src/cases.rs` |
| F20 | 두 판 모두 맨 뒤 시험은 대상 설정을 바꾸는 시험이다(짧은 판 `fanout_vu`, 전체 판 `piece_b_cases`의 끝 `fanout_vu`). `over60`은 전체 판에서 그 앞이다. | `grep -n 'fanout_vu_case(5, 2, 3)' crates/verify/src/cases.rs`, `grep -n 'cases.push(over60_case());' -A 2 crates/verify/src/cases.rs`, `crates/verify/CLAUDE.md`의 「설정을 바꾸는 호출은 …」 줄 |
| F21 | 보고서의 시험 블록은 조건 글 뒤에 「· run <id>」(있을 때)와 「· 새 연결 요청 N건」을 적는다. 「내보낸 파일」 풀이 글은 「시험마다 그 run의 CSV와 XLSX를 내려받아 …」로 시작한다. `over60` 표시가 켜진 시험이 있으면 「60초를 넘는 응답」 풀이 글이 붙는다. | `grep -n '새 연결 요청' crates/verify/src/report.rs`, `grep -n 'defs.push(("내보낸 파일"' crates/verify/src/report.rs`, `grep -n 'if over60_judged' -A 2 crates/verify/src/report.rs` |
| F22 | 시험을 돌리는 코드(`execute`)는 시험 하나에 등록 한 번·run 하나를 전제한다: 돌고 있는 run의 자리(`in_flight`)가 하나, 실패 정보의 run id가 하나, `execute`가 돌아온 뒤에는 묶음을 돌리는 코드(`run_suite_with`)가 늘 정답 서버 대조(`compare_with_seconds_at`)·run 하나의 파일 맞대기(`export_items(.., second_frame(&e.log), ..)`)·유지 구간 정보(`steady_info`)를 부른다. | `grep -n 'target.in_flight.set' crates/verify/src/driver.rs`, `grep -n 'compare_with_seconds_at\|second_frame(&e.log)\|steady_info(&spec' crates/verify/src/driver.rs`, `grep -n '^struct Failure' -A 6 crates/verify/src/driver.rs` |

## 2. 접근

**사슬.** 정답 서버 → 리포트 JSON은 ①–③b가, 리포트 JSON → run 하나의 파일은 조각 A·B가 맞댄다. 이 슬라이스는 **리포트 JSON 여럿 → 비교 파일**을 맞댄다. 비교 시험의 run은 정답 서버와 다시 맞대지 않는다 — 그 물음은 앞 시험들이 이미 답한다.

**고른 방법.** 앞 spec과 같다: 파일을 읽어, 검증 도구가 리포트 JSON에서 스스로 만든 「이 묶음에는 이런 줄·칸·값이 있어야 한다」와 양쪽 방향으로 맞댄다. 읽기 코드와 맞대기 틀은 조각 A·B의 것을 그대로 쓴다(F16). 새로 쓰는 것은 「기다리는 칸 만들기」(F4–F12의 약속을 `crates/verify` 안에 따로 구현)와 run 여럿을 묶는 시험이다.

**값의 두 종류.**
- 옮겨 적은 값(US1) — run마다의 지표·준비·기준 글자·`Runs` 시트. 리포트 값 하나에서 정해진다.
- 계산한 값(US2) — 변화율. 어느 리포트에도 없다. 검증 도구가 기준 run과 비교 run의 리포트 값으로 따로 계산한다.

**변화율의 숫자(내 판단).** 식을 §3.3에 약속으로 적고, 검증 도구는 그 식을 `f64`로 스스로 계산한다. 두 쪽이 같은 식을 IEEE 754로 계산하면 결과가 비트까지 같으므로 허용 폭이 없다. 식 자체가 옳은지는 손으로 계산한 값을 단위 테스트에 못박아 지킨다(R17). 버린 안 — 정확한 유리수로 계산해 「반올림 반 자리 안」을 허용: 변화율이 아주 클 때(60초 ↔ 1µs) `f64` 오차가 반 자리를 넘을 수 있어 규칙이 한 겹 더 필요하고, 얻는 것이 없다.

**비교할 run(사용자 결정).** 전용 비교 시험을 둔다. 버린 안 — 기존 시험마다 한 번 더 돌리기: 전체 판이 두 배 가까이 길어지고 두 run이 거의 같아 「기준 0」·잘림·빈 칸 갈래를 밟지 못한다.

## 3. 요구사항

### 3.0 두 조각

한 spec, plan 둘. 조각마다 따로 머지할 수 있다.

- **조각 A — 비교 시험·받기·CSV·보고서**: R1–R9, R10의 CSV 묶음, R11–R13의 CSV 몫, R14–R16의 CSV 몫, R17–R19의 CSV 몫, R20, R21의 CSV 몫, R22–R24, R25의 CSV 몫, §5.
- **조각 B — XLSX**: R10의 XLSX 묶음, R11–R19의 XLSX 몫, R21의 XLSX 몫(R21a 포함), R25의 XLSX 몫.
- 조각 A는 `compare.csv`만 받는다. `compare.xlsx`를 받는 것(R4·R8의 XLSX 몫)은 조각 B다.
- 조각 A만 머지된 동안 보고서의 「판단할 수 없는 것」에는 「비교 XLSX」가 남는다(§5).

### 3.1 비교 시험

- **R1 비교 시험** — 비교 시험 하나는 시나리오 하나에 run을 둘이나 셋 차례로 만든다. run마다 정답 서버의 응답 규칙과 프로필이 다를 수 있고, run 사이에 시나리오를 고칠 수 있다(F15). 모든 run이 `completed`로 끝난 뒤 파일을 받는다.
- **R2 묶음 넷** — 전체 판에 비교 시험 넷을 더한다. 조건의 정확한 값(VU·길이·지연)은 plan에서 실측으로 정한다. 아래는 시험마다 밟아야 하는 갈래다.

  | 시험 id | run | 밟는 갈래 |
  |---|---|---|
  | `cmp_change` | 셋. 스텝 둘. ① 빠르고 모두 통과 ② 느리고 일부 오류 ③ 모든 요청이 오류(통과한 요청 0) | 변화율 양수·음수 · 기준이 0인 지표(`error_rate` ① → ②: CSV 빈 칸, XLSX `▲ 신규`) · 값 없음(③의 시간 지표: 빈 칸, 변화 칸 없음) · run 셋의 칸 자리 |
  | `cmp_steps` | 둘. ① 스텝 a·b ② 시나리오를 고쳐 스텝 a·c | 한쪽 run에만 있는 스텝(값·변화 칸이 빔) · 둘 다 0인 지표(`error_rate` 0 → 0: CSV 빈 칸, XLSX `동일`) |
  | `cmp_setup` | 셋. ① 준비 스텝 + 유지 구간 ② 준비 스텝(VU 수가 달라 `setup_ok`가 다름), 유지 구간 없음 ③ 시나리오를 고쳐 준비 없음 | `setup_ok`·`setup_failed` 줄과 `Setup` 시트 · 준비 없는 run의 빈 칸 · `basis` 줄(`steady`·`whole`)과 `Runs`의 `basis` 칸 · 유지 구간 run이 기본 기준(유지 구간)으로 실리는 것(F3) |
  | `cmp_over60` | 둘. ① 모두 10ms ② 첫 요청만 61초 | 잘린 값(②의 `max`·`mean`·`stdev`): CSV `capped`, XLSX `▲ —`(기준 ①)·`▼ —`(기준 ②) · 잘리지 않은 지표는 같은 파일에서 변화율이 그대로 |

  `cmp_over60`은 `over60`과 같은 준비(`Prep::BackstopGrace(60)`)를 쓰되 시험의 `over60` 표시는 켜지 않는다(그 표시는 정답 서버 대조 줄과 풀이 글을 만든다 — F21). `cmp_setup` ③의 시나리오에는 준비 스텝이 준 변수를 읽는 자리가 남지 않아야 한다(남으면 빈 값이라 요청을 보내지 않는다 — `grep -n 'k={{token}}' crates/verify/src/cases.rs`). 「둘 다 잘림」(`—`)은 실제 run으로 만들지 않고 단위 테스트(R17)와 R18 ②로 본다.
- **R2a 자리** — 비교 시험은 두 판 모두 대상 설정을 바꾸는 시험 앞에 둔다(F20): 전체 판은 `over60` 뒤·`piece_b_cases` 앞, 짧은 판은 `fanout_vu` 앞. `measurement_truth_test.rs`의 시험 id 목록 단언도 함께 고친다.
- **R3 짧은 판** — 짧은 판에는 `cmp_change` 하나를 더한다(run 셋, 짧은 판의 다른 시험과 같은 길이). 내 판단: 커밋 게이트가 조금 길어지지만 변화율 계산이 매 커밋에서 실제 파일로 지켜진다. plan에서 늘어난 시간을 재어 적는다.
- **R4 기준을 바꿔 받는다** — 비교 시험마다 `run_ids`는 만든 순서 그대로 두고, `baseline`을 run마다 한 번씩 바꿔 `compare.csv`·`compare.xlsx`를 받는다(run 셋이면 세 번). 새 run 없이 변화율의 두 방향과 「기준 쪽 값 없음」을 밟는다.
- **R5 맞대는 리포트** — run마다 인자 없는 리포트(`/api/runs/{id}/report`)를 한 번 받아 그것과 맞댄다(F3). `?basis=`·`?sample=`을 준 리포트로 갈음하지 않는다.
- **R6 정답 서버 줄을 만들지 않는다** — 비교 시험은 정답 서버 대조 줄(건수·응답 시간·초별 값)을 만들지 않는다. run이 끝나면 지금처럼 정답 서버 기록이 정착하기를 기다려 비우고(`take_settled` — 아직 응답 중인 요청이 다음 run의 기록에 섞이지 않게 한다. 정착하지 않으면 지금처럼 「실행 실패」), 다음 run의 규칙을 등록한다(F14). 비교 시험의 줄은 「내보낸 파일」 줄뿐이다.
- **R7 실패** — run 하나라도 `completed`가 아니게 끝나거나 리포트를 받지 못하면 그 시험은 「실행 실패」이고 파일 줄을 내지 않는다(앞R3과 같다). 끝나지 않은 run을 멈추는 처리·「돌리지 않음」 규칙은 지금 시험과 같다. 시나리오 고치기(`PUT`)가 실패해도 「실행 실패」다. 돌고 있는 run의 자리(`in_flight`)는 run마다 새로 적고, 실패 정보에는 그때 돌던 run의 id를 싣는다. 끝난 뒤의 정답 서버 대조·run 하나의 파일 맞대기·유지 구간 정보는 부르지 않는다(F22 — `execute`와 `run_suite_with` 두 곳이다. plan이 고칠 자리를 하나씩 적는다).
- **R8 받지 못하거나 읽지 못한 파일** — 앞R4 그대로다: 그 파일에 「<파일> · 파일을 읽지 못함」 한 줄(불일치)을 내고 그 파일의 묶음 줄은 만들지 않는다. 사유 글은 앞R4의 정해 둔 갈래만 쓴다.
- **R9 방식** — 띄우기 방식·붙기 방식 모두에서 돌린다. `--only <비교 시험 id>`로 하나만 돌릴 수 있다.

### 3.2 묶음과 줄

- **R10 묶음** — 받은 파일(기준 하나)마다 아래 묶음으로 나누고 묶음마다 보고서 줄 하나를 낸다. 줄의 값은 「어긋난 칸 수」, 기대값 0, 맞댄 칸 수를 함께 싣는다(앞R5와 같은 모양). 값과 변화율은 줄을 나눈다 — 어긋났을 때 옮겨 적기가 틀렸는지 계산이 틀렸는지를 줄만 보고 안다.

  | 파일 | 묶음 | 있어야 하는 때 | 줄의 열쇠 | 맞대는 것 |
  |---|---|---|---|---|
  | CSV | 요약 지표 · run별 값 | 늘 | 지표 이름 | run마다 F5의 값 |
  | CSV | 요약 지표 · 변화율 | 늘 | 지표 이름 | 기준이 아닌 run마다 §3.3의 변화율 글자 |
  | CSV | 스텝 통계 · run별 값 | 스텝이 있는 run이 하나라도 있을 때 | `step:<id>:<지표>` | run마다 그 스텝의 값 |
  | CSV | 스텝 통계 · 변화율 | 위와 같다 | 위와 같다 | 변화율 글자 |
  | CSV | 준비 줄 · run별 값 | 준비가 있는 run이 하나라도 있을 때 | `setup_ok`·`setup_failed` | run마다 수 |
  | CSV | 준비 줄 · 변화율 | 위와 같다 | 위와 같다 | 변화율 글자(잘림 규칙 없음 — F9) |
  | CSV | 기준 줄 | `basis` 또는 `latency_basis` 블록이 있는 run이 하나라도 있을 때 | `basis`·`latency_basis` | run마다 글자, 변화율 칸은 빔 |
  | XLSX | 시트 구성 | 늘 | 시트 이름 | F10의 여섯 이름 — `Insights`는 있고 없음만. 그 밖의 이름·같은 이름 둘은 어긋난 칸 |
  | XLSX | `Summary` · run별 값 / 변화 글자 | 늘 | 지표 이름 | CSV 요약과 같은 값(형은 R14) / F11의 글자 |
  | XLSX | `Steps` · run별 값 / 변화 글자 | 늘(스텝이 없으면 머리글만) | `step_id` | 스텝의 `p95_ms` / 글자 |
  | XLSX | `Step stats` · run별 값 / 변화 글자 | 늘(스텝이 없으면 머리글만) | (`step_id`, `metric`) | CSV 스텝 통계와 같은 값 / 글자 |
  | XLSX | `Setup` · run별 값 / 변화 글자 | 준비가 있는 run이 하나라도 있을 때 | 첫 칸 글자 | F12의 줄 / 글자 |
  | XLSX | `Runs` | 늘 | `run_id` | run마다 F12의 칸 |

  「/」로 적은 시트는 줄 둘(값 · 변화 글자)을 낸다.
- **R11 머리글과 칸 자리** — 칸은 머리글 글자로 찾는다. 머리글 집합은 기다리는 것과 정확히 같아야 한다: run마다의 값 칸(기준 run만 ` (base)`가 붙고, `Steps` 시트만 붙지 않는다 — F12), 기준이 아닌 run마다의 변화율 칸(CSV `delta_pct <id>`, XLSX `Δ% <id>`). 기준 run의 변화율 칸은 없어야 한다. 빠진 머리글·모르는 머리글·같은 머리글 둘은 그 묶음의 어긋난 칸이다. 칸의 순서는 보지 않는다(앞 spec과 같다).
- **R12 양쪽 방향·맞댄 칸 0** — 앞R7·앞R8 그대로다. 기다리는 줄이 파일에 없으면 그 줄에 기다리던 칸 수만큼, 파일에만 있는 줄은 한 칸으로 센다. 있어야 하는 묶음에서 맞댄 칸이 0이면 불일치다. 예외: 스텝이 하나도 없는 `Steps`·`Step stats`의 「머리글만」은 머리글 칸을 맞댄 칸으로 센다.
- **R13 리포트에 블록이 없을 때** — 어느 run의 리포트에 `summary`가 없거나 `steps`가 배열이 아니면 그 run을 읽는 묶음은 줄·맞댄 칸 없이 불일치 한 줄(사유 「리포트에 summary가 없음」·「리포트에 steps가 없음」)이다. 스텝·준비 스텝이 `MAX_REPORT_STEPS`를 넘는 리포트가 있어도 같은 모양의 불일치 한 줄(「리포트의 스텝 줄이 너무 많음」)이다(앞R9). 스텝 id·준비 스텝 id 하나가 256바이트를 넘는 리포트가 있어도 같은 모양의 불일치 한 줄(「리포트의 스텝 id가 너무 김」)이다 — 기다리는 줄의 열쇠가 id를 여러 번 베끼므로 길이를 묶는다(조각 A 보안 리뷰의 연기 항목, roadmap §B121 (3). 조각 B에서 CSV·XLSX 모두에 건다. 스텝 id는 스텝 묶음에, 준비 스텝 id는 XLSX의 `Setup` 묶음에만 건다 — CSV는 준비 스텝 id를 읽지 않는다).

### 3.3 칸을 맞대는 약속

허용 폭은 없다. 모든 칸은 정확히 같아야 한다.

- **R14 run별 값(US1)**
  - 시간 지표: 리포트 `stats`의 µs 정수 `u`. CSV는 앞R11의 ms 소수 3자리 글자, XLSX는 숫자 칸이고 `u as f64 / 1000.0`과 비트까지 같다. 값 없음(F5)이면 CSV는 빈 칸, XLSX는 칸이 없다. 값 없음의 조건은 검증 도구가 리포트에서 따로 판단한다(리포트에 `sample`이 없으면 기본 표본을 `all`로 본다 — 앞R12).
  - `rps`: 리포트 `summary.rps`. CSV는 그 `f64`의 가장 짧은 십진 글자(지수 표기 없음), XLSX는 비트까지 같은 숫자 칸.
  - `error_rate`: `errors ÷ count`를 `f64`로 나눈 값(건수 0이면 0). CSV·XLSX의 형은 `rps`와 같다.
  - 준비 수(`setup_ok` = 리포트 `setup.ok`, `setup_failed` = `setup.failed`, `<id> error_count` = 그 준비 스텝의 `errors`)와 `Runs`의 `count`(= `summary.count`): 리포트의 정수. CSV는 십진 정수 글자, XLSX는 숫자 칸. 2^53을 넘으면 불일치(앞R10).
  - `Setup` 시트의 `<id> p95_ms`: `min(리포트 준비 스텝의 p95_ms, 60000)`.
  - 글자 칸(`basis`·`latency_basis`·`Runs`의 `status`·`latency_sample`·`label`): 리포트의 글자와 같다. `basis`는 리포트 `basis.selected`가 `steady`면 `steady`, 그 밖(블록 없음 포함)은 `whole`. `latency_basis`는 `latency_basis.selected`, 블록이 없으면 `header`. `latency_sample`은 `sample.default`. `label`이 없거나 빈 글자면 XLSX에는 칸이 없어야 한다(앞R12a).
  - `Runs`의 `started_at`·`ended_at`: 리포트 `run.started_at`·`ended_at`의 정수(없으면 0)와 같은 숫자 칸. 절대 시각이므로 보고서·덤프에는 값을 적지 않는다(앞R19a의 유지 구간 두 끝과 같은 방식: 「같음」 또는 차이).
- **R15 변화율(US2)** — 기준 run의 값 `b`와 비교 run의 값 `v`(둘 다 R14의 `f64`. 시간 지표는 `u as f64 / 1000.0`)로 검증 도구가 계산한다.
  - 둘 가운데 하나라도 값이 없으면: CSV 빈 칸, XLSX 칸 없음.
  - 잘림(F6 — 검증 도구가 리포트의 µs 값과 `stats.capped`로 따로 판단. `Setup` 시트의 `p95_ms`는 리포트 값 ≥ 60,000이면 잘림)이 한쪽이라도 있으면: CSV `capped`. XLSX는 비교 쪽만 잘렸고 `v ≥ b`면 `▲ —`, 기준 쪽만 잘렸고 `b ≥ v`면 `▼ —`, 그 밖은 `—`. CSV의 준비 두 줄은 잘림을 보지 않는다(F9).
  - 잘림이 없고 `b == 0`이면: CSV 빈 칸. XLSX는 `v > 0`이면 `▲ 신규`, 아니면 `동일`.
  - 그 밖: `p = (v − b) / b`. CSV는 `p`를 소수 6자리로(Rust `{:.6}`). XLSX는 `p > 0`이면 `▲ ` + 글자, `p < 0`이면 `▼ ` + 글자, `p == 0`이면 글자만 — 글자는 `p * 100.0`을 Rust `{:.1}`로 적고 `%`를 붙이되 `p ≥ 0`이면 앞에 `+`를 붙인다(음수는 `-`가 이미 있다). 화살표는 반올림 전의 `p`로 정하므로 아주 작은 변화는 `▲ +0.0%`·`▼ -0.0%`가 되고 CSV는 `0.000000`·`-0.000000`이 된다 — 그대로가 약속이다.
  - `p`가 유한하지 않으면 그 칸은 기다리는 글자가 없어 어떤 파일 값과도 같지 않다(대상이 준 수로 나눈 값 — `crates/verify/CLAUDE.md`).
  - XLSX 변화 칸은 글자 칸이어야 한다. 바탕색·글자색은 보지 않는다(§6).
- **R16 독립성** — R14·R15의 판단과 식은 `crates/verify` 안에 따로 적는다. `tests/deps_test.rs`와 `just verify-measurement-deps`가 지금처럼 통과한다. 새 의존은 없다.

### 3.4 되돌려 확인과 테스트

- **R17 단위 — 식과 갈래** — 손으로 계산한 기대값을 못박는다. 적어도: 100ms → 150ms = `0.500000`·`▲ +50.0%` · 150ms → 100ms = `-0.333333`·`▼ -33.3%` · 같은 값 = `0.000000`·`+0.0%` · 기준 0·값 양수 = 빈 칸·`▲ 신규` · 둘 다 0 = 빈 칸·`동일` · 비교 쪽만 잘림(값 ≥ 기준) = `capped`·`▲ —` · 기준 쪽만 잘림 = `capped`·`▼ —` · 둘 다 잘림 = `capped`·`—` · `mean`은 µs가 60초 미만이어도 `stats.capped`면 잘림 · 값 없음 = 빈 칸·칸 없음 · 아주 작은 양의 변화(`p` = 0.0001) = `0.000100`·`▲ +0.0%` · 아주 작은 음의 변화(`p` = −0.0000001) = `-0.000000`·`▼ -0.0%`.
- **R18 되돌려 확인** — 비교가 정말 잡는지를 테스트로 남긴다. 일치하는 파일·리포트 한 벌에서 한 곳씩 어긋나게 해 그 묶음이 불일치가 되는 것을 본다. 적어도: run 값 1µs 다름 · 변화율 끝자리 1 다름 · 변화율 부호 뒤집힘 · 기준이 다른 run으로 계산된 변화율 · `capped`여야 할 칸에 숫자 · 빈 칸이어야 할 변화율에 값 · 한쪽에만 있는 스텝의 칸에 값 · 스텝 줄 빠짐·남음 · 머리글의 ` (base)`가 다른 run에 붙음 · 기준 run에 변화율 칸이 있음 · 변화 글자의 화살표만 다름 · 숫자여야 할 값 칸이 글자 · `Runs`의 run 줄 빠짐 · 있어야 할 `Setup` 시트 없음 · 모르는 시트 있음 · 읽을 수 없는 파일 · 맞댄 칸 0.
- **R19 실제 파일** — `crates/controller/tests/measurement_truth_test.rs`에서 둘을 본다. ① 짧은 판: 실제 컨트롤러가 낸 비교 파일로 `cmp_change`의 묶음 줄이 모두 「일치」이고 기다리는 묶음 줄이 다 있다(이름 목록). ② 실제 run으로 만들지 않는 모양: 「둘 다 잘림」·준비 스텝의 `p95_ms`가 60,000 이상·`label`이 있는 run을 담은 리포트 셋을 만들어 컨트롤러의 `comparison_to_csv`·`comparison_to_xlsx`에 넣고, 그 바이트와 같은 리포트들의 JSON을 검증 도구에 넣어 모두 「일치」인 것, 리포트의 값 하나를 바꿔 넣으면 불일치인 것을 본다.

- **R25 갈래를 밟았는지** — 갈래가 실제 파일에 있었는지를 조용히 넘기지 않는다. 비교 시험마다 「기다린 갈래」 한 줄을 낸다. 값은 아래 갈래 가운데 그 시험이 받은 파일들(모든 기준을 합쳐)에 **한 번도 나오지 않은 갈래의 수**, 기대값 0이다. 갈래 하나하나가 한 번 이상 나와야 한다. 세는 것(괄호는 조각):
  - `cmp_change` — 값이 든 CSV 변화율 칸 가운데 `0.000000`·`-0.000000`이 아닌 것(A) · 리포트로 판단해 값 없음인 run의 빈 시간 칸(A) · 기준 0이라 빈 `error_rate` 변화율 칸(A) · `▲ 신규` 칸(B)
  - `cmp_steps` — 리포트 둘 가운데 한쪽의 `steps`에만 있는 스텝 id의 줄(A) · `동일` 칸(B)
  - `cmp_setup` — `steady`와 `whole`이 함께 든 `basis` 줄(A) · 리포트에 `setup`이 없는 run의 빈 준비 칸(A) · `Setup` 시트(B)
  - `cmp_over60` — CSV `capped` 칸(A) · `▲ —` 칸(B) · `▼ —` 칸(B)

  갈래가 있었는지는 파일의 칸만이 아니라 리포트로 함께 판단한다(빈 칸은 「그 run에 스텝이 없음」과 「통과한 요청이 없음」이 같은 모양이다). 기대값은 리포트가 아니라 이 표의 약속이다(앞R13a와 같은 생각). 조각 A만 들어간 동안은 A의 갈래만 센다.

### 3.5 근거 남기기·대상이 준 것

- **R20 덤프·`raw.json`·덧말** — 앞R17–앞R19 그대로다. `--dump-exports`는 비교 시험에도 `exports-<시험 id>.csv`를 쓰고, 「파일」 칸에 파일 종류와 기준 run의 자리(R22의 이름)를 적는다. 어긋난 칸의 덧말은 `EXTRA_ROWS`개까지, 파일에서 온 글자는 `clip_text`를 거친다.
- **R21 크기·읽기** — 앞R20–앞R22의 상한은 그대로다(본문 `MAX_BODY`, XLSX는 열기 전에 풀어 세기, 칸 수·글자 상한, `MAX_COLS` 64, `is_finite`). CSV 읽기는 고치지 않는다.
- **R21a 비교 XLSX가 여는 시트(조각 B)** — XLSX 읽기가 여는 시트 이름을 부르는 쪽이 넘기게 고친다(F16): run 하나의 파일은 지금의 일곱, 비교 파일은 `Summary`·`Steps`·`Step stats`·`Setup`·`Runs` 다섯. `Insights`는 열지 않는다. 훑기·상한·`catch_unwind`는 손대지 않는다 — 여는 이름만 달라진다. run 하나의 파일을 읽는 결과는 바뀌지 않아야 한다(조각 B의 기존 테스트가 그대로 통과). 칸 번호 상한 64는 run 셋(가장 넓은 `Step stats`가 일곱 칸)에 넉넉하다. run이 32개 이상인 비교 XLSX는 칸이 64를 넘어 이 도구로는 맞댈 수 없다 — 이 도구는 run을 셋까지만 만든다(§6). `run_ids`에는 검증 도구가 만든 run의 id만 넣고, 대상이 돌려준 id는 지금처럼 `valid_id`를 통과한 것만 쓴다.
- **R22 run을 부르는 이름** — 보고서의 줄 이름·덧말·덤프에서 run은 만든 순서의 자리로 부른다(「run 1」·「run 2」·「run 3」). 머리글에 든 run id는 칸을 찾는 데만 쓰고 줄 이름에 넣지 않는다. 비교 시험의 run id는 지금처럼 붙기 방식에서만 싣는다(F18): `raw.json`에는 `run_ids` 배열(만든 순서)로, 보고서의 시험 블록에는 「· run <id>, <id>, …」로. 비교 시험에는 `run_id` 키를 싣지 않는다.

### 3.6 길이·실측

- **R23 실측** — 허용 폭 상수가 없다. 전체 판을 이 맥에서 3번, 짧은 판을 5번 돌려 묶음 줄이 모두 「일치」인지, 항목 수와 길이가 얼마가 됐는지를 `docs/dev/measurement-verification.md`에 적는다(지금 986항목 · 502초). `cmp_over60`의 61초 run 때문에 전체 판이 1분 넘게 길어진다 — 늘어난 길이를 재어 적는다. 어긋나면 덮지 않고 멈춰 `--dump-exports`와 함께 사용자에게 보고한다.
- **R24 붙기 방식의 옛 컨트롤러** — 비교 주소가 404면 R8의 「HTTP 404」 줄이 난다. `MIN_VERSION`은 올리지 않는다(F1).

## 4. 구현에 맡기는 것

- 모듈 나누기. 새 코드는 `exports_xlsx.rs`에 더하지 않고 새 모듈에 둔다(F16 — 이미 1,499줄이다. §B120 (3)이 적어 둔 「시트별 하위 모듈로 나누기」는 이 슬라이스에서 하지 않는다).
- 비교 시험을 나타내는 타입(`CaseSpec`을 넓힐지 새 타입을 둘지)과 `execute`를 나누는 법.
- 시험의 정확한 조건(VU·길이·지연·오류 주기) — plan에서 실측으로. `cmp_change` ①·②의 값이 실제로 달라야 하고(변화율 0이 아닌 칸이 있어야 한다), ③은 통과한 요청이 0이어야 한다. 이 두 가지는 단위 테스트가 아니라 R19 ①과 라이브에서 「그 갈래의 칸이 실제로 있었다」로 확인한다(R25).
- 덤프 CSV에 기준 run의 자리를 적는 정확한 글자.

## 5. 보고서

- 비교 시험은 지금의 시험 블록으로 싣는다. 조건 글에 run마다의 조건을 적는다(「run 1: … · run 2: …」). 정답 서버 대조 줄이 없으므로(R6) 블록에는 소제목 「내보낸 파일」과 그 줄들만 있다. 비교 시험 블록에는 「· 새 연결 요청 N건」을 적지 않는다(F21 — 정답 서버 대조를 하지 않는 시험이다).
- 풀이 글(F21): 비교 시험이 하나라도 있으면 「비교 내보내기」 풀이를 더한다 — 같은 시나리오의 run 둘이나 셋을 비교 화면의 내보내기로 받아, run마다의 값은 그 run의 리포트와, 변화율은 검증 도구가 리포트 값으로 따로 계산한 것과 맞댄다는 것 · 기준 run을 바꿔 가며 받는다는 것 · 비교 파일은 run마다 기본 기준(유지 구간을 준 run은 유지 구간)·기본 표본이라는 것 · 「기다린 갈래」 줄의 뜻. 「내보낸 파일」 풀이 글은 그대로 둔다.
- 줄 이름: 「<파일>(기준 run N) · <묶음>」. 파일은 「비교 CSV」·「비교 XLSX」. 묶음 이름: 「요약 지표의 run별 값」·「요약 지표의 변화율」·「스텝 통계의 run별 값」·「스텝 통계의 변화율」·「준비 줄의 run별 값」·「준비 줄의 변화율」·「기준 줄」·「시트 구성」·「요약 시트의 run별 값」·「요약 시트의 변화 글자」·「스텝 시트의 run별 값」·「스텝 시트의 변화 글자」·「스텝 통계 시트의 run별 값」·「스텝 통계 시트의 변화 글자」·「준비 스텝 시트의 run별 값」·「준비 스텝 시트의 변화 글자」·「run 목록 시트」. R25의 줄: 「기다린 갈래」.
- 줄 모양은 조각 A·B의 「기대값 0」 줄 그대로다(값 = 어긋난 칸 수, 덧말 칸에 「맞댄 칸 n」, 어긋난 칸 목록은 줄 아래).
- 「이 결과가 말해 주는 것」에 한 문장을 더한다: 비교 화면에서 내려받은 CSV·XLSX의 run별 값과 변화율이 리포트와 같다는 것(모두 일치일 때).
- 「이 결과만으로 판단할 수 없는 것」(F17)에서 「비교 내보내기」를 지우고 이렇게 남긴다: 진단 내보내기(run 하나·비교)와 XLSX의 진단 시트 · 계단 내보내기와 계단 시트 · 인쇄 숫자와 리포트의 일치 · 비교 XLSX 변화 칸의 색. 나머지 글은 그대로 둔다. 조각 A만 들어간 동안은 「비교 XLSX」도 여기에 남긴다.
- 모양 확인: 표본 보고서(`VERIFY_SAMPLE_OUT`)에 비교 시험 블록을 더하고, 실제 전체 판 보고서와 함께 인쇄 폭 718px에서 넘침을 잰다. 가장 긴 줄 이름(「비교 XLSX(기준 run 3) · 스텝 통계 시트의 변화 글자」)과 덧말이 가장 긴 경우(어긋난 칸 20개 + 나머지 줄, 64자 글자)로 잰다. 화면 규칙으로도 잰다.

## 6. 하지 않는 것

- **진단 파일 넷** — `report-insights.csv`·run 하나 XLSX의 `Insights` 시트·`compare-insights.csv`·비교 XLSX의 `Insights` 시트의 내용. 칸 21개가 같은 것이라 다음 작은 조각 하나로 묶는다(사용자 결정 2026-12-08). 이 슬라이스는 비교 XLSX의 `Insights` 시트가 있고 없음만 본다. roadmap에 후보로 적는다.
- **인쇄 숫자** — 그다음 조각(Playwright).
- **변화 칸의 색**(좋아짐·나빠짐) — 숫자가 아니고 읽는 라이브러리가 색을 주지 않는다. 화살표는 값이 움직인 방향이라 R15가 본다.
- **화면 비교 표와의 일치** — 화면(`compareReports.ts`)이 같은 값을 보이는지는 이 도구의 범위 밖이다(골든 픽스처 `testdata/compare_golden.json`이 따로 지킨다).
- 파일 이름(`Content-Disposition`)·칸 순서·서식.
- run 넷 이상의 비교 파일(R21a — XLSX는 run 32개부터 읽기 상한에 걸린다. 큰 비교를 맞대려면 칸 번호 상한을 올려야 한다) · 줄의 순서 · 다른 시나리오의 run을 섞었을 때의 400 등 주소의 거부 동작.
- 컨트롤러의 내보내기 코드는 고치지 않는다. 불일치가 나오면 멈춰 보고하고, 고치는 일은 따로 정한다.

## 7. 보안

- 파일은 조각 A·B와 같은 읽기 코드·같은 상한으로 읽는다(R21). 달라지는 것은 XLSX 읽기가 여는 시트 이름 둘(`Step stats`·`Runs`)이 는다는 것뿐이다(R21a) — 칸 수·글자 상한이 그 시트에도 똑같이 걸리는지를 보안 리뷰에서 본다. 새로 부르는 주소는 비교 주소 둘과 시나리오 `PUT`이고 모두 `client_with_timeout` 클라이언트로 부른다.
- 붙기 방식에서 비교 시험은 남의 Handicap에 run을 둘이나 셋 만들고 시나리오를 고친다. 고치는 시나리오는 검증 도구가 방금 만든 것뿐이다.
- 보고서·`raw.json`·덤프에 호스트 이름·사용자 이름·IP·경로·절대 시각을 넣지 않는다(`Runs`의 두 시각 — R14).
- `finish-slice` §0의 grep과 상관없이 `security-reviewer`를 돌린다(대상이 준 파일에서 온 글자로 새 줄을 만든다).

## 8. 검증

- 단위: R17·R18.
- 게이트: `cargo nextest`(R19 포함), `just verify-measurement-deps`.
- 라이브: `just verify-measurement` 전체 판 3번·짧은 판 5번(R23) — 종료 코드 0, 묶음 줄 모두 「일치」, 비교 시험 넷의 「기다린 갈래」 줄이 「일치」. `--dump-exports`를 준 한 번에서 `exports-cmp_change.csv`의 `error_rate` 변화 칸(`▲ 신규`)과 `exports-cmp_over60.csv`의 `capped`·`▲ —` 칸을 열어 본다(US2). 붙기 방식으로 한 번.
- 되돌려 확인(라이브): 컨트롤러의 변화율 식을 한 줄 일부러 틀리게 고친 빌드(예: 기준 대신 비교 값으로 나누기)로 짧은 판을 돌려 변화율 줄이 불일치로 나오고 종료 코드가 0이 아닌 것을 본 뒤 되돌린다(US3). 커밋하지 않는다.
- 모양: §5의 넘침 재기.
