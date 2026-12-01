# 응답 시간 기준 — 「헤더까지」·「본문 다 받을 때까지」 동시 기록 (body-timing)

- 날짜: 2026-11-30 · 유형: `user-path` · 워크트리 `body-timing`
- 자리: roadmap §A20 「측정값 신뢰 묶음」의 ②. ①(정답 서버 대조, `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`)이 기준선이다.
- 목업(시각 기준): `docs/superpowers/mockups/2026-11-30-body-timing.html` — 사용자가 ①은 「안 가」를 골랐다(2026-11-30). ②–④는 그린 그대로.
- 새 결정 기록: ADR-0067(구현 때 쓴다).

## 사용자 스토리 (US)

- **US1**: QA가 응답 본문이 큰 대상을 시험할 때, 본문을 받느라 늦어진 시간까지 응답 시간으로 보려고 한다 — 성공하면 새 run의 요약·스텝 표·그래프·판정의 응답 시간이 「본문 다 받을 때까지」 값이고, 리포트에 그 기준 이름이 적혀 있다.
- **US2**: QA가 리포트에서 늦은 원인이 서버 처리인지 본문 전송인지 가르려고 한다 — 성공하면 같은 run에서 「헤더까지」와 「본문까지」 두 값을 스텝별로, 스텝 표와 같은 집계 구간·같은 표본으로 나란히 본다(따로 켜는 옵션 없음).
- **US3**: QA가 헤더까지 기준으로 재야 할 때 기준을 바꾸려고 한다 — 성공하면 설정 화면에서 새 run의 기본 기준을 바꿀 수 있고 실행 창에서 run마다 고를 수 있으며, 그 run의 판정과 대표 숫자는 고른 기준을 따른다.
- **US4**: 운영자가 기준이 다른 run을 섞어 보다가 숫자를 잘못 읽지 않으려고 한다 — 성공하면 옛 run은 숫자가 바뀌지 않고 「헤더까지」로 표시되며, 기준이 다른 두 run을 비교하면 「응답 시간 기준이 다릅니다」 안내가 보인다.
- **US5**: 도입담당이 「본문까지」 숫자도 믿을 수 있다는 근거를 내밀려고 한다 — 성공하면 `just verify-measurement` 보고서에 본문까지 응답 시간이 정답 서버 기록과 맞댄 행으로 들어가 있고 허용 폭 안이다.

## 1. 지금 상태 (확인한 사실과 그 명령)

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 부하 경로의 응답 시간 시계는 `send` 앞뒤에만 있다(헤더까지). 본문은 그 뒤 `resp.bytes()`로 늘 끝까지 받고 따로 잰다. 본문 읽기가 실패하면 `download: None` + `ErrorClass::ReadBody` 오류로 돌려준다. | `grep -n 'Instant::now\|\.elapsed()' crates/engine/src/executor.rs` → 248·250(send), 292·311(본문), 644·646·686·709(test-run trace 경로) |
| F2 | 초별 창 `StepWindow`는 분포 `histogram`(모든 요청)과 `failed_histogram`(실패가 있을 때만 생김) 둘을 가진다. 범위는 1µs–60s, 유효 숫자 3. | `grep -n 'pub struct StepWindow' -A9 crates/engine/src/aggregator.rs`, `grep -n 'pub fn record' -A13 crates/engine/src/aggregator.rs` |
| F3 | 창에 응답 시간을 넣는 곳은 runner의 `a.record(…, outcome.latency …)` 한 곳이다. 그 밖에 헤더까지 값을 쓰는 run 전체 집계 둘: 조건 반복 나눔(`PassSample.latency_us` → `record_loop_split`)과 준비 구간(`section.rs`의 `outcome.latency`). | `grep -n 'outcome.latency' crates/engine/src/runner.rs crates/engine/src/section.rs` |
| F4 | 와이어 `MetricWindow`는 `hdr_histogram = 5`, `optional failed_hdr_histogram = 7`을 싣는다(「없음 = 옛 부하기」). `Profile`의 마지막 칸 번호는 15다. | `grep -n 'message MetricWindow' -A10 crates/proto/proto/coordinator.proto`, `grep -n 'message Profile' -A17 crates/proto/proto/coordinator.proto` |
| F5 | 컨트롤러는 받은 창을 `run_metrics` 행으로 저장한다(`coordinator.rs`의 `MetricRow` 만들기). 저장된 창의 분포를 읽는 함수는 `store/metrics.rs`의 `windows_with_hdr` 하나이고 부르는 곳도 하나다(`api/runs.rs`의 `build_reports_for_run`). `summary`는 건수·상태 코드만 읽는다. 저장을 거치지 않고 분포를 읽는 경로가 하나 더 있다: 계단 감시(`stair_monitor.rs`)가 받은 와이어 창의 `hdr_histogram`을 바로 푼다. | `grep -rn 'windows_with_hdr' crates/controller/src`, `grep -n 'hdr_histogram' crates/controller/src/stair_monitor.rs`, `sed -n 68,76p crates/controller/src/store/metrics.rs` |
| F6 | run의 실행 설정 `Profile`(컨트롤러)은 `profile_json`에 저장되고 `steady`·`measure_phases` 같은 선택 칸을 가진다. run 행에는 규칙 번호 칸 `status_rule`·`latency_rule`이 있다. | `grep -n 'pub struct Profile' crates/controller/src/store/runs.rs`, `grep -n 'pub steady\|pub measure_phases' crates/controller/src/store/runs.rs` |
| F7 | 운영 설정 등록부 `SETTINGS`는 정수 값(최소·최대·기본)만 다룬다. | `grep -n 'pub static SETTINGS' -A11 crates/controller/src/settings.rs` |
| F8 | 실행 설정을 화면에서 고치는 곳은 `RunDialog.tsx`·`ScheduleForm.tsx`와 둘이 함께 쓰는 `profileForm.ts`다. 실행 창을 거치지 않고 run을 만드는 단추가 둘 있고(`ScenarioRunsPage.tsx`의 「즉시 재실행」·`RunDetailPage.tsx`의 「동일 설정 즉시 재실행」 — 정정 2026-12-01: 앞 글은 「다시 실행」 단추 둘이라고 적었으나 단추 이름이 실제와 달랐다. 「다시 실행」이라고 적힌 단추는 실행 창을 연다), 둘 다 `normalizeProfile`(= `ProfileSchema.parse`)을 거친 설정을 보낸다 — Zod는 모르는 키를 버린다. | `grep -rln 'measure_phases' ui/src --include='*.tsx' --include='*.ts'`(테스트 제외 5개 — 나머지 둘은 `schemas.ts`·`StepPhaseBreakdown.tsx`), `grep -rn 'normalizeProfile' ui/src --include='*.tsx' --include='*.ts'` |
| F9 | 초별 창 분포 하나의 직렬화 크기(V2): 빈 창 41바이트, 중앙 40ms에 요청 10건 69 / 100건 230 / 1,000건 1,190 / 10,000건 1,690바이트. 중앙 300ms에 1,000건 1,169, 10,000건 1,653바이트. | 스크래치 테스트(2026-11-30, `Histogram::new_with_bounds(1, 60_000_000, 3)` + `V2Serializer`, 중앙값 ±50% 의사 난수)를 `cargo test -p handicap-engine --test zz_scratch_blob_size -- --nocapture`로 실행. 파일은 지웠고 코드는 부록 A에 있다 |
| F10 | 검증 도구는 리포트의 응답 시간 통계(헤더까지)와 `download` 구간을 정답 서버 기록과 맞댄다. 정답 서버는 요청마다 `t_read`·`t_head`·`t_last`를 기록한다. | `grep -n 'fn latency_items\|fn download_items' crates/verify/src/compare.rs`, measurement-truth spec R5–R7 |
| F12 | 분포는 60초에서 잘린다(`clamp(1, 60_000_000)`). 요청 타임아웃은 그보다 길게 줄 수 있다. | `grep -n 'clamp(1, 60_000_000)' crates/engine/src/aggregator.rs` |
| F13 | parallel 묶음 시간은 `join_all` 앞뒤를 재므로 이미 본문 받는 시간을 포함한다. | `sed -n 1143,1145p crates/engine/src/runner.rs` |
| F14 | run 생성은 `axum::Json<CreateRunRequest>`로 받는다 — serde enum의 모르는 값은 핸들러 전에 422가 된다. 시나리오 삭제는 표 이름을 나열해 지운다(`foreign_keys=ON`). run 하나만 지우는 API는 없다. | `grep -n 'CreateRunRequest' crates/controller/src/api/runs.rs`, `sed -n 242,257p crates/controller/src/store/scenarios.rs`, `grep -n 'foreign_keys' crates/controller/src/store/mod.rs` |
| F15 | `/perf-ab`와 `/live-verify`가 쓰는 응답기는 늘 2바이트 본문을 준다. `perf_ab.py`는 응답기를 고정 인자로 띄운다. | `sed -n 33,35p .claude/skills/live-verify/responder.py`, `grep -n 'RESPONDER' .claude/skills/perf-ab/perf_ab.py` |
| F16 | 부하기 등록 메시지 `Register`에는 버전이나 능력을 알리는 칸이 없다. 창 묶음을 받는 `ingest_metrics`는 run이 메모리 표에 없어도 행을 저장한다. run을 실패로 끝내는 공용 경로는 `fail_run_hung`이고 이 함수는 run을 메모리 표에서 뺀다. 부하기는 중단을 받은 뒤에도 마지막 묶음을 보낸다. | `grep -n 'message Register' -A8 crates/proto/proto/coordinator.proto`, `grep -n 'fn ingest_metrics\|fn fail_run_hung' -A16 crates/controller/src/grpc/coordinator.rs`, `grep -n 'forwarder.await' crates/worker/src/lib.rs` |
| F11 | 유지 구간 창은 run이 끝난 뒤 컨트롤러가 워커 시작 시각으로 정한다(공통 창). 초 단위로 저장하지 않은 집계는 유지 구간 리포트에서도 run 전체 값이고 「전체 구간」 표지를 단다. | `docs/adr/0061-steady-window-report-basis.md` Decision 4·5 |

## 2. 정한 것

사용자가 정한 것(2026-11-30, 다시 묻지 않는다):

- **D1** 새 run의 기본 기준은 「본문 다 받을 때까지」다. 설정 화면에서 기본값을 바꾸고 실행 창에서 run마다 고른다. 옛 run은 「헤더까지」 그대로다.
- **D2** 이번 범위는 부하 run만이다. 에디터 test-run과 운영 모니터(GUI·TUI)는 「헤더까지」 그대로 두고 roadmap에 연기로 남긴다(§A20 ② 아래에 적었다).
- **D3** 두 값을 모두 초마다 저장한다(「기준이 아닌 쪽」도 같은 집계 구간으로 비교하기 위해). 저장량은 걱정하지 않는다. 부하기 성능이 떨어지지 않는지를 잰다(R25).
- **D4** 끝난 run의 기준을 바꿔 통째로 다시 보는 기능은 이번에 만들지 않는다. 자료는 남으므로 나중에 만들 수 있게 한다(§6).
- **D5** 리포트에서 두 값을 나란히 보이는 방식은 목업 ①의 「안 가」(스텝 표 아래 접힌 막대 절). 써 보다 불편하면 다른 안을 다시 본다.

Claude가 정한 것(사용자 확인 대상 — 틀리면 바꾼다):

- **C1** 본문을 받다 끊긴 요청은 지금처럼 오류로 센다. 「본문까지」 시간은 보내기 시작부터 끊긴 시각까지로 재고, 실패한 요청의 분포에 들어간다. 통과한 요청만 응답 시간 표본이 되는 규칙(ADR-0063)은 그대로다.
- **C2 (사용자 승인 2026-11-30 — 「안 1」, 다시 묻지 않는다)** 기준이 적히지 않은 실행 설정은 어디서나 「헤더까지」다: 옛 run, 옛 프리셋, 옛 스케줄, 옛 run의 「다시 실행」, 기준을 적지 않은 API 호출. 아무것도 말없이 바뀌지 않는다. 「새 run 기본 = 본문까지」는 실행 창·스케줄 폼이 새로 열릴 때 설정 기본값(본문까지)으로 열리고 늘 기준을 적어 보내는 것으로 이룬다. 옛 프리셋을 불러오거나 옛 스케줄을 고치면 「헤더까지 · 기본값에서 바꿈」으로 보이고 그 자리에서 바꿀 수 있다. 기각한 안: 기준이 없으면 run을 만드는 시점의 설정 기본값을 따른다(옛 스케줄도 다음 실행부터 본문까지 — 추세선이 끊긴다).
- **C3** 저장은 「헤더까지는 지금 칸 그대로, 본문까지는 새 표」로 한다. 기준을 고르는 일은 분포를 읽는 자리에서 한다(R9). 「본문까지」 run에 본문까지를 재지 못하는 옛 버전 부하기가 끼면 부하를 걸기 전에 그 run을 실패로 끝내고 어느 부하기인지와 할 일을 알린다(R11) — 헤더까지 숫자를 본문까지라고 보이지 않기 위해서다. 부하기가 등록할 때 「본문까지를 잰다」고 알리게 해서 미리 안다. 「헤더까지」 run은 옛 부하기로도 그대로 돈다. 같은 PC에서 함께 뜨는 부하기는 늘 같은 버전이라 해당이 없고, 다른 PC의 부하기(풀 모드)가 옛 버전이거나 K8s에서 부하기 이미지가 컨트롤러와 다른 버전일 때만 생긴다.
- **C4** 타임아웃은 바꾸지 않는다. 분포의 60초 상한(F12)도 그대로다 — 본문까지가 60초를 넘는 요청은 60초로 기록된다(알려진 한계, §6).

## 3. 요구사항

### 3-1. 부하기(엔진·워커)

- **R1** `execute_step`은 요청마다 두 시간을 돌려준다: 「헤더까지」(지금의 `latency`, 값·재는 자리 변화 없음)와 「본문까지」(같은 시작 시각에서 본문을 다 받은 직후까지 — 두 구간의 합이 아니라 시계 하나로 잰다).
  - 보내기 실패(응답 없음): 두 값이 같다.
  - 본문 읽기 실패: 「본문까지」 = 시작부터 실패한 시각까지(C1).
- **R2** 초별 창은 분포 넷을 가진다: 헤더까지 모든 요청·헤더까지 실패(지금 둘), 본문까지 모든 요청·본문까지 실패(새 둘). 실패 분포 둘은 지금처럼 그 창의 첫 실패 때 만든다. 두 기준의 건수는 창마다 같다(같은 요청을 한 번에 기록한다). 「보내지 않음」은 지금처럼 어느 분포에도 표본을 남기지 않는다.
- **R3** 와이어 `MetricWindow`에 선택 칸 둘을 더한다: 본문까지 모든 요청 분포, 본문까지 실패 분포(「없음 = 옛 부하기」, 실패 칸의 빈 값 = 실패 없음 — `failed_hdr_histogram`과 같은 약속). 지금 칸 5·7의 뜻(헤더까지)은 바뀌지 않는다.
- **R4** 와이어 `Profile`에 기준 칸을 더한다(값 없음·0 = 헤더까지). 엔진은 이 값을 초 단위로 저장하지 않는 응답 시간 집계에만 쓴다: 조건 반복 나눔(`loop_final`·`loop_retry`·`loop_cut`)과 준비 구간 통계는 그 run의 기준 값을 넣는다. 초별 창은 기준과 무관하게 늘 둘 다 기록한다. parallel 묶음 시간은 기준과 무관하게 지금 그대로다(F13 — 이미 본문을 포함한다).
- **R5** 부하 진입점 세 곳(`run_scenario`·`run_scenario_vu_curve`·`run_scenario_open_loop`)과 준비 구간이 모두 R1–R4를 따른다. 테스트는 진입점마다 직접 탄다.
- **R6** `measure_phases`의 구간(`download`·`wait`·`dns`·`connect`)은 값·켜는 조건 모두 그대로다.
- **R7** test-run trace 경로(`execute_step_traced`)는 바꾸지 않는다(D2).

### 3-2. 컨트롤러 — 저장과 기준 고르기

- **R8** 본문까지 분포는 새 표에 저장한다(마이그레이션 1개 — `/new-migration`): 열쇠는 `run_metrics`와 같은 `(run_id, ts_second, step_id, worker_id)`, 값은 모든 요청 분포와 실패 분포. `run_metrics`의 열과 뜻은 바뀌지 않는다. 본문까지 칸이 없는 창(옛 부하기)은 새 표에 행을 만들지 않는다. 시나리오 삭제의 표 목록(F14)에 새 표를 더한다(ADR-0045) — 빠뜨리면 삭제가 실패하므로 테스트로 지킨다.
- **R9** run의 기준은 `profile_json`의 `latency_basis`(`"header"` | `"body"`)에 저장한다. 없으면 헤더까지다(C2). 분포를 읽는 두 자리 — 저장된 창을 읽는 `windows_with_hdr`와 계단 감시가 와이어 창을 푸는 자리(F5) — 가 run의 기준에 맞는 분포를 응답 시간 분포로 내준다. 그 아래의 계산(요약·스텝 표·그래프·분포·판정·계단·실행 중 판정·유지 구간·표본 고르기)은 고치지 않고 그 분포를 쓴다.
- **R10** `latency_basis`는 글자 칸으로 받아 `validate_run_config`에서 검사한다 — 모르는 값은 400이다(run 생성·프리셋·스케줄 저장 모두, F14). 없는 값은 채우지 않고 그대로 저장한다(C2 — 없음 = 헤더까지).
- **R11** 옛 부하기 막기 — 두 겹.
  - **부하 전**: 와이어 `Register`에 「본문까지를 잰다」 칸을 더한다(옛 부하기는 값이 없어 거짓). 기준이 `body`인 run에 이 칸이 거짓인 부하기가 배정되면 일을 넘기기 전에 run을 실패로 끝낸다. run의 `message`: 「부하기 <이름>이(가) 옛 버전이라 『본문 다 받을 때까지』를 잴 수 없습니다 — 그 부하기를 새 버전으로 올리거나 응답 시간 기준을 『헤더까지』로 실행하세요」(<이름> = 그 부하기의 `worker_id`, 여럿이면 모두).
  - 막는 자리는 둘이다: 풀 모드는 유휴 부하기를 배정하는 자리, run마다 부하기를 띄우는 모드(subprocess·K8s)는 부하기가 등록하는 자리. plan이 둘 다 이름으로 적는다. `pb::Register`·`pb::Profile`·`pb::MetricWindow`를 통째로 적은 리터럴도 plan에서 전수로 센다.
  - **받는 자리(뒷받침)**: 기준이 `body`인 run의 창 묶음에 본문까지 칸이 없는 창이 있으면 그 묶음을 저장하지 않고 계단 감시에도 넘기지 않으며, run이 아직 돌고 있으면 같은 글로 실패시킨다. run이 이미 메모리 표에서 빠진 뒤 늦게 온 묶음도 같은 검사를 받는다(F16) — 본문까지 칸이 없는 묶음일 때만 DB의 `profile_json`에서 기준을 읽는다.
  - 그래서 `body` run에 저장된 창 행은 모두 본문까지 분포를 가진다(불변식). 실패시킨 뒤 늦게 온 묶음을 넣는 테스트로 지키고 되돌려 확인을 한다. 그래도 본문까지 분포가 없는 행을 읽게 되면 그 행은 건수만 세고 응답 시간 표본에서는 빼며 경고 로그를 남긴다.
  - 부하기는 한 창의 분포 가운데 하나라도 직렬화에 실패하면 그 창을 통째로 보내지 않는다(반만 채운 창을 보내지 않는다).
- **R12** 설정에 「새 run의 기본 응답 시간 기준」을 더한다(기본값 = 본문까지, 재배포 없이 바꿈). 저장 방식(정수 등록부에 넣을지 따로 둘지)은 plan이 정하되, 화면은 목업 ③의 두 단추다.
- **R13** 리포트 JSON에 `latency_basis` 블록을 더한다. 기준이 적히지 않았고 본문까지 분포도 하나도 없는 run(옛 run)은 이 키를 내지 않는다 — 옛 run의 리포트 JSON은 바이트가 같다.
  - `selected`: 그 run의 기준(`header` | `body`).
  - `steps`: 스텝마다 두 기준의 통계(요청 수·최소·평균·p50·p90·p95·p99·최대, µs — 검증 도구가 맞대는 일곱 통계와 같다). 그 리포트의 집계 구간(`?basis=`의 유지/전체)과 표본(`?sample=`)을 그대로 따른다. 그 run의 창 행 가운데 본문까지 분포가 없는 행이 하나라도 있으면(옛 부하기가 섞인 `header` run) `steps`를 내지 않는다 — 두 값의 표본이 달라지기 때문이다.
- **R14** 「기준이 아닌 쪽」 분포를 읽는 일은 R13의 `steps`를 계산할 때뿐이다. 리포트 한 번에 드는 메모리가 이 때문에 창 행 수에 비례해 늘지 않게, 읽으면서 스텝별로 합친다. `build_reports_for_run`은 전체 구간과 유지 구간 리포트를 함께 만드므로 두 구간의 합을 한 번 읽기로 함께 낸다. 표본의 기본값(`run_is_split`)은 기준 쪽 행으로 정한다.
- **R15** 완료 때 저장하는 판정 배지와 실행 중 판정(계단 자동 정지 포함)은 그 run의 기준의 분포로 계산한다(R9로 따라온다 — 저장 판정과 계단 감시 각각 테스트로 지킨다).

### 3-3. 화면

- **R16** 실행 창과 스케줄 폼에 「응답 시간 기준」 접힌 절을 둔다(목업 ②). 접힌 머리에 지금 값을 보이고, 설정 기본값과 다르면 「기본값에서 바꿈」을 붙인다. 안내 글에 「실행한 뒤에는 바꿀 수 없습니다」를 적는다.
  - 열릴 때 값: 새 실행·새 스케줄 = 설정 기본값. 프리셋 불러오기·run에서 채우기·스케줄 편집 = 저장된 값, 없으면 헤더까지(C2).
  - 실행 창과 스케줄 폼은 늘 기준을 적어 보낸다. 설정을 아직 못 읽었거나 읽기에 실패하면 본문까지(설정의 기본값과 같은 상수)로 연다.
  - 실행 창의 간단·자세히 두 보기: 절은 자세히 보기에 둔다. 값이 설정 기본값과 다르면 자세히 보기로 열리고(`opensDetailed`) 「적용 요약」에도 든다. 그래서 옛 프리셋을 불러오거나 옛 run에서 채우면(헤더까지) 실행 창이 자세히 보기로 열린다.
  - 「즉시 재실행」·「동일 설정 즉시 재실행」 단추(F8 — 정정 2026-12-01, 단추 이름)는 그 run의 기준을 그대로 보낸다 — 옛 run이면 헤더까지를 적어 보낸다. `ProfileSchema`에 `latency_basis`를 선택 칸으로 더한다(기본값을 채우는 `.default`는 쓰지 않는다 — 칸을 빠뜨리면 Zod가 키를 버린다).
- **R17** 설정 화면에 R12의 칸을 둔다(목업 ③).
- **R18** 리포트 위쪽에 「응답 시간 기준」 표지 줄을 둔다(목업 ① 위쪽). 단추가 아니라 표지다. 옛 run과 헤더까지 run은 「헤더까지」, 본문까지 run은 「본문 다 받을 때까지」.
- **R19** 스텝 표 아래에 「헤더까지 · 본문까지 비교」 접힌 절을 둔다(목업 ① 「안 가」): 스텝마다 막대 둘(같은 눈금), p50·p95·p99 고르기, 그 run의 기준 쪽이 진한 색. 기본 접힘. `steps`가 없는 run에는 절을 그리지 않는다. 스텝이 많을 때(50개)와 이름·주소가 길 때 넘침·겹침이 없어야 한다.
- **R20** 비교 화면: 두 run의 응답 시간 기준이 다르면 맨 위에 안내 한 줄을 보인다(목업 ④). 비교는 막지 않는다.
- **R21** 새 글은 `ko.ts`를 거친다. 낱말: 「응답 시간 기준」·「헤더까지」·「본문 다 받을 때까지」(좁은 자리 「본문까지」). 기존 「집계 기준」(유지/전체 구간)과 섞이지 않게 늘 「응답 시간 기준」으로 쓴다.
- **R21-1** 「응답 시간 = 헤더까지」라고 적은 글을 기준에 맞게 고친다: `ko.ts`의 `phaseCaveat`·`measureHelp`, `README.md`의 측정 검증 절, `docs/dev/measurement-verification.md`, `.claude/skills/perf-ab/SKILL.md`. 고칠 자리는 plan에서 `grep -rn '헤더\|TTFB\|본문을 받' ui/src/i18n/ko.ts README.md docs/dev .claude/skills`로 전수 확인한다.

### 3-4. 내보내기·인쇄

- **R22** 단일 run의 CSV·XLSX·인쇄 보고서와 비교 내보내기·비교 인쇄 보고서에 그 run의 응답 시간 기준 이름을 한 줄(또는 한 행)로 적는다. `latency_basis` 블록이 없는 run의 CSV·XLSX·비교 내보내기는 바이트가 같다. 새 그림은 없다.
  - 정정 2026-12-01(사용자 결정 — 옛 run의 산출물이 달라지는 것은 신경 쓰지 않는다, roadmap §B109): 앞 글은 「블록이 없는 run의 산출물은 바이트가 같다」였다. 인쇄 보고서(단독·비교)는 이 약속 밖이다 — 옛 run의 인쇄본에도 「응답 시간 기준 · 헤더까지」가 찍히고, 합격선 뜻으로 「응답 시간 기준」이라고 쓰던 글 다섯(비교 화면 안내 둘·비교 인쇄 구간 안내 하나·단독 인쇄 속도 구간 각주 둘)은 「응답 시간 판정 기준」으로 바뀐다. 기준 이름과 합격선을 같은 낱말로 부르면 한 쪽에서 두 뜻이 섞이기 때문이다.

### 3-5. 측정 검증(`handicap-verify`)

- **R23** 검증 도구는 모든 시험을 본문까지 기준으로 돌린다(기준을 적어 보낸다 — 사용자가 기본으로 쓰는 경로를 검증한다). 두 기준을 모두 일곱 통계로 맞댄다: 본문까지 ↔ 정답 `t_last − t_read`(새 행, 값은 지금처럼 `summary.stats`에서 — 요약·판정이 쓰는 경로), 헤더까지 ↔ 정답 `t_head − t_read`(지금 행, 값은 `latency_basis.steps`의 헤더까지 쪽에서). `steps`의 본문까지 쪽이 `summary.stats`와 같은지도 본다(차이 0). 「응답 시간 표본 수」 행은 두 기준 모두 정답 표본 수와 차이 0이다.
- **R24** 새 행의 허용 폭은 실측으로 정한다(`scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`에 근거를 적는다). 지금 행의 허용 폭은 바꾸지 않는다 — 지금 행이 어긋나면 덮지 말고 멈춰 사용자에게 보고한다. 짧은 판(커밋·CI)에도 본문까지 행이 들어간다.

### 3-6. 성능·호환

- **R25** 부하기 요청당 CPU를 `/perf-ab`로 master와 비교한다(본문이 작은 시험과 큰 본문 시험 둘). 큰 본문 시험과 라이브 검증을 위해 응답기(`.claude/skills/live-verify/responder.py`, F15)에 본문 크기와 본문을 나눠 보내는 시간을 고르는 선택 인자를 더하고, `perf_ab.py`에 그 인자를 넘기는 선택 옵션을 더한다(주지 않으면 둘 다 지금과 같다). 판정은 그 스킬의 기준을 따르고, 느려졌다고 나오면 덮지 말고 멈춰 사용자에게 숫자와 함께 보고한다.
- **R26** 옛 run: 리포트 JSON·판정·내보내기 바이트가 변경 전과 같다(골든 테스트). 골든은 `/report`·저장 판정·CSV·XLSX·비교 내보내기를 함께 덮는다. 옛 부하기 + 새 컨트롤러: 헤더까지 run은 그대로 돌고, 본문까지 run은 R11대로 실패한다. 새 부하기 + 옛 컨트롤러: 새 칸은 무시된다.
- **R27** 새로 옮겨지는 값은 시간과 기준 이름뿐이다. 요청·응답 내용은 새 자리로 가지 않는다.

## 4. 만드는 방법

- **고른 안**: 부하기는 늘 두 분포를 초마다 기록해 보내고(헤더까지는 지금 칸, 본문까지는 새 칸), 컨트롤러가 저장된 창을 읽는 자리에서 run의 기준에 맞는 쪽을 응답 시간 분포로 내준다. 아래 계산은 고치지 않는다.
- **기각 — 방법 「가」**(기준 쪽만 초마다, 다른 쪽은 run 전체 분포 하나): 다른 쪽 값이 유지 구간을 따르지 못해 두 값의 집계 구간이 어긋난다(F11). 사용자가 「너무 불편하다」고 했다.
- **기각 — 부하기가 기준 쪽을 지금 칸에 넣기**: 옛 부하기가 섞이면 한 run의 같은 칸에 두 뜻이 섞여 되돌릴 수 없다. `run_metrics`의 뜻이 run마다 달라진다.
- **기각 — `run_metrics`에 열 둘 추가**: 창 행을 읽는 모든 자리가 새 열을 함께 들게 되어 리포트 메모리가 늘고, 창 행을 쓰는 계산이 모두 새 열을 알아야 한다(`grep -rn 'failed_hdr_histogram: ' crates/controller/src | wc -l` → 52줄 — 와이어 창 리터럴과 선언도 섞인 수라 어림이다).
- 저장량 어림(F9): 초·스텝·부하기마다 분포 하나가 더 붙는다. 스텝 3개·부하기 1대·10분 run이면 창 1,800개 × 1,190바이트(초당 1,000건일 때) = 2,142,000바이트.

## 5. 나누기

한 spec, plan 셋(같은 워크트리, 셋 다 끝난 뒤 master에 머지 — 사이 상태에서는 화면·내보내기에 기준 이름이 없다). 뒤 plan도 코드를 고치기 전에 검토를 통과해야 한다(`spec-review-guard`가 브랜치의 모든 plan을 본다).

- **조각 A1 (뒤쪽)**: 엔진·와이어·저장·기준 고르기·리포트 JSON·검증 도구·응답기·성능 비교(R1–R11, R13–R15, R23–R27).
- **조각 A2 (화면)**: 설정 값과 설정 화면·실행 창·스케줄 폼·다시 실행·리포트 표지와 막대 절·글 고치기(R12, R16–R19, R21, R21-1). R12의 설정 값은 서버가 읽지 않고(C2) 화면만 쓰므로 화면과 함께 만든다.
- **조각 B**: 비교 안내·내보내기·인쇄(R20, R22).

## 6. 이번에 하지 않는 것

- 끝난 run의 기준을 바꿔 통째로 다시 보기(D4). 자료는 이번부터 남는다. 해소: 리포트에 `?latency=` 같은 고르기 + 화면 단추.
- 에디터 test-run·운영 모니터(GUI·TUI)의 기준(D2, roadmap §A20 ②).
- 조건 반복 나눔·준비 구간 통계의 「기준이 아닌 쪽」 값(R4 — run의 기준 값 하나만 남는다).
- 60초를 넘는 응답 시간의 기록(F12, C4) — roadmap §A20 ③의 「60초 초과」에서 다룬다. 본문까지가 기본이 되면서 큰 본문에서 이 상한에 닿을 수 있다.
- 옛 부하기를 빼고 새 부하기만으로 본문까지 run을 돌리는 것(R11은 run을 실패시킨다).
- 스텝별 「본문까지」 판정 기준을 「헤더까지」와 따로 거는 것(판정은 run의 기준 하나를 따른다).
- 응답 본문 크기(바이트)의 집계.

## 7. 검증

- 엔진: 진입점 셋 × (작은 본문 / 지연 본문 / 본문 도중 끊김 / 보내기 실패)에서 두 분포의 건수가 같고 본문까지 ≥ 헤더까지. 지연 본문에서 본문까지 − 헤더까지가 지연만큼 나는지.
- 컨트롤러: 기준별 리포트 숫자, 옛 run 골든(R26), 모르는 기준 값 400·없는 값 그대로(R10), 옛 부하기 배정·옛 부하기 창·늦게 온 묶음(R11), 시나리오 삭제(R8), 판정이 기준을 따르는지(R15). 회귀 테스트는 되돌려 확인을 한다.
- 라이브(`/live-verify`): 본문이 큰 대상(지연 본문 응답기)으로 run을 둘(본문까지·헤더까지) 만들어 US1–US4를 화면에서 확인. 실행 창·스케줄 폼·프리셋·다시 실행 진입 화면 모두. 막대 절은 스텝 50개·긴 이름에서 넘침을 잰다. 첫 화면 task 직후 목업과 나란히 대조한다.
- `just verify-measurement` 전체 판 + 짧은 판(US5), `/perf-ab`(R25).
- 보안: 요청 실행 경로(`executor.rs`)를 건드리므로 `finish-slice` §0 grep과 무관하게 `security-reviewer`를 돌린다.

## 부록 A. F9를 잰 코드

`crates/engine/tests/zz_scratch_blob_size.rs`로 두고 `cargo test -p handicap-engine --test zz_scratch_blob_size -- --nocapture`. 커밋하지 않는다.

```rust
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};

fn size(samples: &[u64]) -> usize {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &s in samples {
        h.record(s.clamp(1, 60_000_000)).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf.len()
}

fn spread(n: usize, center_us: u64) -> Vec<u64> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            center_us / 2 + (x >> 33) % center_us
        })
        .collect()
}

#[test]
fn print_sizes() {
    for &(n, c) in &[
        (10usize, 40_000u64), (100, 40_000), (1_000, 40_000), (10_000, 40_000),
        (100, 300_000), (1_000, 300_000), (10_000, 300_000), (1_000, 1_200_000),
    ] {
        println!("n={n} center_us={c} bytes={}", size(&spread(n, c)));
    }
    println!("empty bytes={}", size(&[]));
}
```
