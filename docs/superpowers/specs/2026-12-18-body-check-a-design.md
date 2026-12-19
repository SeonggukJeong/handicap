# 응답 본문 검사 조각 A — 본문으로 통과·실패 판정 (body-check A)

- 상태: **A1 구현 완료**(2026-12-19, 코드 `0fe20286`..`7816c810`, 판단·연기 roadmap §B142) · **A2 구현 완료**(2026-12-19, 코드 `1b99fce9`..`67a63b3f`, 판단·연기 roadmap §B143) · **A3 구현 완료**(2026-12-19, 코드 `c7d27f1d`..`5cff3920`, 판단·연기 roadmap §B144) — 조각 A 끝. 설계는 spec-plan-reviewer APPROVE(3회차, 2026-12-18)
- 날짜: 2026-12-18 · 워크트리 `body-check` · 유형: `user-path` + `correctness-bug`(200으로 실패를 알리는 서버의 거짓 통과)
- 출처: roadmap §A18 항목 1 「응답 본문 검사」(2026-11-24 등록). 사용자가 2026-12-18 `/start-slice A18-1`로 지정했다(현황판의 「다음 = 항목 3」보다 먼저).
- 다른 도구 대조(2026-12-18, 공식 문서): JMeter Response Assertion(대상 칸 여럿·Contains/Matches/Equals/Substring·NOT·OR·Ignore status)·JSON Assertion(경로·값·정규식·Invert, 여러 값이면 하나라도 맞으면 통과) · Gatling check(`bodyString`·`substring`·`regex`·`jsonPath`·`header`·`bodyLength`, `find`/`findAll`/`count`, `is`/`not`/`in`/`exists`/`notExists`) · k6 `check`(실패해도 요청·run을 실패시키지 않음 — 임계값과 묶어야 함). LoadRunner `web_reg_find` 문서는 페이지가 비어 와서 확인하지 못했다.
- 이 세션의 사용자 결정(2026-12-18, 다시 묻지 않는다):
  1. 시험 대상 서버는 **JSON 안의 코드·메시지 칸**으로 실패를 알린다(지금 측정하는 서버는 성공 코드가 여럿 — 「목록 중 하나」). 기능은 **여러 서버에 유연하게** 걸 수 있어야 한다.
  2. 판정(조각 A) → **고른 칸(코드·메시지) 집계**(조각 B) 순서. 본문 샘플 저장은 B가 부족하면 그때 후보. 마스킹은 B에서 「고른 칸만 남김」으로 대신하고 이번엔 넣지 않는다.
  3. **대소문자 무시는 정규식이 아니라 줄마다 체크 칸**으로.
  4. **charset 처리를 넣는다**(JSP·EUC-KR) — 자동 판단 + 스텝마다 「응답 글자 인코딩」 직접 지정. 미리 실행에서 깨져 보이면 QA가 스텝에서 바꾼다.
  5. **YAML 모양 = 방법 ①**: 기존 `assert` 목록에 `body:` 줄을 더한다(따로 칸 `check_body` 기각). 사용자: 「맞는 방향으로 가자. 위험은 잘 막도록 하고.」
  6. **모니터 칸 조건과 이름·판정기를 맞춘다**(크게 어긋나지 않으면 — 아래 「모니터와 맞추기」). 성능은 부하 경로 기준으로 다시 짠다. 사용자 걱정 「모니터하다가 문제 생긴 응답을 확인하는 데 문제가 생길까」 → R8.
  7. 앞서 제시해 동의받은 것(2026-12-18 「진행」): 리포트 실패 종류는 화면·CSV·XLSX·인쇄 모두, 옛 run은 「기록 없음」 · 비교 화면·비교 인쇄의 규칙 차이 안내와 인쇄 시나리오 요약에 본문 검사 · 아웃라인 스텝 줄 표시 · 옛 버전 앱과의 파일 주고받기는 릴리즈 노트.
- **조각 나눔(사용자 승인 2026-12-18 「조각 셋으로 나누는거 승인」)**: spec 리뷰 1회차가 「서로 독립인 하위 시스템 넷을 한 조각에」를 지적했다. 이 문서는 하나로 두고 **조각 셋**으로 구현·머지한다. 판정기는 A1이 만들 때부터 엔진 단일 원본이어야 하므로(모니터 사본을 한 번 더 만들지 않기 — 사용자 결정 6) 판정기 이전을 A1에 둔다.
  - **A1 판정**: R1–R4·R6·R8·R9·R10의 검사 부분 — `body:` 줄·공용 판정기(모니터 이전·동등성)·에디터·서버 검증·옛 부하기 막기·신뢰도·미리 실행·모니터 사유. US2·US4·US5, US1의 오류율·SLO·통과 응답 시간.
  - **A2 실패 종류**: R7 — 창 단위 실패 종류 와이어·저장·리포트·내보내기·인쇄. US1의 「본문 검사 실패 N건」.
  - **A3 응답 글자 인코딩**: R5 + R10의 인코딩 칸. US3.
  - 릴리즈: A1만으로도 거짓 통과는 막히지만 실패 이유가 안 보이므로 **A1·A2 사이에는 릴리즈하지 않는다**(가안). A3는 독립.
- ADR: **새 ADR-0071**(응답 본문 검사: `assert` 목록의 `body:` 줄 + 판정기 엔진 단일화 + 창 단위 실패 종류 + 인코딩 자동 판단 규칙) — A1 첫 task가 쓰고 A2·A3가 절을 더한다. 관련 ADR-0064(상태 코드 기본 규칙)·ADR-0063(통과 표본)·ADR-0053(운영 모니터)·ADR-0067(옛 부하기를 부하 전에 막음)·ADR-0049(신뢰도).
- 목업: **plan 전에** 만든다(working-rules §4) → 조각마다 한 장: A1 `docs/superpowers/mockups/2026-12-18-body-check-a1.html`(에디터 본문 검사 줄·접힌 머리·아웃라인 칩·미리 실행 실패 행), A2·A3는 각 조각 plan 전에 `-a2`·`-a3`. 전체 대상: 에디터 「응답 검증」 구획(본문 검사 줄·인코딩), 아웃라인 스텝 줄 표시, 리포트 스텝 표의 실패 종류, 미리 실행 실패 행. 극단값(검사 32줄·500자 경로·1,000자 값·360px)을 넣는다.

## 사용자 스토리 (US)

- **US1**: QA가 200을 주면서 JSON `code` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 「`$.code`가 `0000`·`0001` 중 하나」 검사를 걸고 run을 돌리면 — 성공하면 코드가 그 밖인 응답이 리포트에서 실패로 세어지고, 스텝의 실패 종류에 「본문 검사 실패 N건」이 보인다(화면·CSV·XLSX·인쇄가 같은 숫자). 오류율·SLO 판정·통과 응답 시간에도 반영된다.
- **US2**: QA가 시나리오를 만들며 미리 실행(또는 운영 모니터 보드 점검)으로 본문 검사가 실패한 행을 열면 — 성공하면 어느 검사 줄이 서버의 어떤 값 때문에 실패했는지 보인다(예: `$.code 값 "E1001"이 [0000, 0001]에 없음`). 이 서버 값은 run 리포트·DB에는 남지 않는다.
- **US3**: QA가 EUC-KR로 응답하는 JSP 화면을 시험할 때 미리 실행에서 한글이 깨져 보이면 스텝의 응답 글자 인코딩을 EUC-KR로 바꾸고 「본문에 `오류` 포함하지 않음」(필요하면 대소문자 무시) 검사를 걸면 — 성공하면 미리 실행 본문이 한글로 바로 보이고 `오류`가 든 응답만 실패로 세어진다. 헤더나 `<meta>`에 charset이 맞게 적힌 서버는 바꾸지 않아도 자동으로 맞게 읽힌다.
- **US4**: QA가 상태 코드는 건드리지 않고 본문 검사만 건 스텝, 또는 상태 코드 방식 단추를 바꾼 스텝으로 run을 돌리면 — 성공하면 서버가 500을 주면 예전처럼 오류로 세어지고(상태 코드 줄이 없으면 「400 이상은 오류」), 상태 코드 방식을 「기본」으로 눌러도 본문 검사 줄은 그대로 남는다. 상태 코드가 `any`여도 본문 검사가 있으면 신뢰도·run 판정 안내가 「검증 없음」 경고를 내지 않는다.
- **US5**: QA가 잘못된 정규식·JSON 경로를 넣었거나, 본문 검사를 모르는 옛 버전 부하기가 섞인 채 run을 시작하려 하면 — 성공하면 에디터에서 그 줄이 빨갛게 표시되고, 서버도 부하를 걸기 **전에** 이유와 함께 거절한다. 모든 요청이 실패로 끝나는 run이나 검사가 조용히 무시되는 run이 만들어지지 않는다.

## 방법

- **① `assert` 목록에 `body:` 줄 — 채택**(사용자 결정 5). 앞으로 헤더·크기 검사를 같은 목록에 줄 종류로 더할 수 있고(②는 칸이 계속 는다), JMeter·Gatling도 검사를 한 목록으로 다룬다. 대가: 「목록이 비면 기본 규칙」이라는 뜻을 「**상태 코드 줄이 없으면** 기본 규칙」으로 바꿔야 하고(규칙 원본 두 곳: 엔진 `status_rule.rs`, 에디터 `statusMode.ts`), 에디터가 목록을 통째로 덮어쓰는 **네 곳**(`AssertEditor.tsx` `onMode`·`add`·`remove`·합치기 단추)과 YAML 쓰기(`yamlDoc.ts` `setStepAssert` — `assert` 노드를 통째로 바꾼다)가 본문 줄을 보존해야 한다. R3·R4가 이 위험을 막는다.
- 기각: ② 스텝에 따로 칸 `check_body:`(상태 코드 판정 무수정이라 위험은 가장 작지만 검사 종류마다 칸이 는다 — 사용자가 ①을 골랐다) · ③ 값 추출 + if 조건 재사용(QA가 검사 하나에 두 단계, 쓰지 않을 변수가 쌓이고, if 조건은 잘못된 정규식을 조용히 거짓으로 넘기는 너그러운 규칙이라 검사에 맞지 않는다).
- **모니터와 맞추기**: 운영 모니터 칸 조건(`monitor/config.rs` `Condition`·`ConditionOp`, `monitor/check.rs` `actual_value`·`op_passes`)이 이미 같은 일을 한다(JSON 경로·본문 글자·헤더·상태 코드 × 있음·비어 있지 않음·같음·다름·포함·크다/작다/이상/이하·목록 중 하나, `ignore_case`·`trim`). 그래서 **판정 규칙의 원본을 엔진으로 옮겨 하나로** 두고, 부하 run의 본문 검사와 모니터 칸 조건이 둘 다 부른다(R6). 낱말도 모니터와 같다(`one_of`·`not_empty`·`ignore_case`·`trim`). 보드 칸 조건 자체는 그대로 둔다 — 「같은 시나리오를 보드마다 다른 기준으로」라는 다른 용도다.
- 앞서 말한 것과 모니터가 다른 점(사용자에게 알리고 모니터 쪽을 따름): 숫자 비교 — 받은 JSON 값이 숫자이고 기대값이 유한한 숫자로 읽히면 수로 비교한다(`1.0` = `1`; JSON 글자 `"0000"`과 기대값 `0`은 글자 비교라 다름). 「목록 중 하나」는 모니터에선 쉼표로 이은 글자, YAML에선 목록(겉모양만 다름).

## 지금 동작 (코드로 확인, 2026-12-18 `worktree-body-check` = master `bf3f47cc`)

- **검사 목록**: `Assertion`(`crates/engine/src/scenario.rs:395`)은 변형 `Status(StatusExpect)` 하나, 손으로 쓴 map 모양 serde(`:452`–`:493` — 키가 `status`가 아니면 `unknown_field`). `HttpStep`은 `deny_unknown_fields`. `Scenario::from_yaml`(`:765`)은 `serde_yaml::from_str` 그대로(읽은 뒤 검사 없음).
- **판정 규칙**: `status_rule.rs` `judge_status`(목록이 비면 400 이상 = `DefaultRule`, 있으면 모든 줄 만족)·`status_unchecked`(1줄 이상이고 모두 `any`)·`status_error_text`. 소비자: 엔진 `executor.rs:379`(부하)·`:784`(trace), 컨트롤러 `insights.rs`(`collect_status_unchecked` `:758` → 「상태 코드 안 보는 스텝 오류」 `status_unchecked_errors`, `http_step_has_status_assert` `:743`)·`validity.rs:160`–`:177`(`no_response_validation` 규칙 1·2)·`monitor/check.rs:556`(`status_mismatch`).
- **부하 경로 본문**: `execute_step_with`가 `resp.bytes()`(`executor.rs:354`)로 본문을 늘 끝까지 읽는다(본문까지 응답 시간 측정 — ADR-0067). 오류 순서: 보내기 실패(`ErrorClass::Send`) → 본문 읽기 실패(`ReadBody`) → 상태 코드(`StatusAssert`·`HttpStatus`) → 추출(`Extract`, 오류가 없을 때만). runner의 기록 자리는 둘 — `record_not_sent`(`runner.rs:869`)와 `record`(`:907`–`:919`, `is_error = outcome.error.is_some()`). `error` 글은 부하 경로에서 `is_some()`으로만 쓰인다.
- **trace 경로**: `execute_step_traced_with`(`executor.rs:593`)가 본문을 다 받은 뒤(`:753`) `from_utf8_lossy`로 앞 `MAX_TRACE_BODY_BYTES`(1 MiB, `:466`)만 글자로 만들고 `body_truncated`를 단다(`:777`–`:780`). 상태 판정 `:784`, 추출은 잘리지 않은 바이트(`:796`).
- **추출의 JSON**: `extract.rs` `evaluate`(`:30`)가 스텝마다 `BodyCache`(`:100`)를 하나 만들어 `serde_json::from_slice`를 한 번만 한다(`body_path_first` `:160`/`:170`, 실패 글 `"body not JSON: …"`). 안쪽 JSON 풀기 3단계(`Nested`·`stage12`·`base`)는 값을 **제자리에서** 푼다. 파싱된 값을 밖으로 내주는 함수는 없다(`jsonpath_first(&Value, path)` `:479`는 공개). `jsonpath_is_simple`(`:511`)은 모니터만 쓰고 부하 경로 추출에는 걸려 있지 않다.
- **안쪽 JSON 풀기**(`json_unwrap.rs`): `unwrap_nested`(`:57`)는 `has_unwrappable`(트리 훑기)이 참일 때만 트리를 통째로 복사한다.
- **실패 종류 낱말**: `section.rs:257`–`:274` `KIND_READ_BODY`·`KIND_STATUS_ASSERT`·`KIND_HTTP_STATUS`·`KIND_EXTRACT`·`KIND_UNKNOWN_VAR`·`KIND_MALFORMED_TEMPLATE`·`KIND_CAST_FAILED`(`SECTION_FIXED_FAILURE_KINDS` 7개) + `ErrorKind::ALL`(보내기 실패 종류, `blank_var` 포함) — `is_section_failure_kind`(`:277`). `ErrorClass`→낱말 매핑 `:364`–`:370`. **준비 구간에만** 쓰인다: 준비 리포트 `failure_kinds`(`report.rs:101`–`:150`, 표 `run_section_step_metrics`), 컨트롤러가 받을 때 `sanitize_failure_kinds`(`coordinator.rs:3213`)로 거른다. 한국어 낱말 `setup_run.rs:425`–`:444` + 골든 `testdata/setup_failure_words.json`, 화면 `SetupSection.tsx`·`ko.ts`(`failureKinds` `:1401`, 낱말 `:1703`–).
- **본 스텝 리포트에는 실패 이유가 없다**: 창 `StepWindow`(`aggregator.rs:182`)는 `count`·`error_count`·`status_counts`·분포 넷. proto `MetricWindow`(`coordinator.proto:162`, 마지막 칸 9 — 「없음 = 옛 부하기」인 칸은 `optional bytes`로 가른다 `:170`–`:174`) → 부하기 `flush_to_batch`(`worker/src/lib.rs:961`–`:985`) → 컨트롤러가 `status_counts`를 JSON 글자로(`coordinator.rs:3387`) `run_metrics`(`migrations/0001_initial.sql:22`, 0008이 `worker_id`로 표를 다시 만든다 `store/mod.rs:85`·`:180`, 삽입 `store/metrics.rs:53`)에. 리포트는 `windows_with_hdr`·`windows_with_body_hdr`(`store/metrics.rs:157`·`:190`)로 행을 읽어 `build_report`(`report.rs:868`)의 칸 고리(`:1132`–`:1160`, `per_step_count`)에서 합친다. `store/metrics.rs:103`–`:135`의 합침은 실행 중 `/metrics`(`summary`)다. 보내기 실패 종류는 따로 run 단위(`run_error_kind_metrics`, 초 단위 없음).
- **옛 부하기 막기 선례**: `Register`의 능력 bool(`records_body` 7 … `accepts_setup_bundles` 11, `coordinator.proto:24`–`:36`) → `WorkerCaps`(`coordinator.rs:114`) → run마다 띄운 부하기는 `reject_old_worker`(`:2219`, 호출 `:2813`), 풀은 `pool_old_worker_violation`(`api/runs.rs:681`, 호출 `:1620`)이 `pool_workers_without_bundles`(`coordinator.rs:1203`, 호출 `runs.rs:696`) 등을 부른다.
- **run 생성은 시나리오를 늘 읽지는 않는다**: `Scenario::from_yaml`은 스텝 기준 판정이 있을 때(`validate_step_criteria_targets` `runs.rs:272`–`:282`)와 open-loop think 떼기(`maybe_strip_think` `:772`)에서만 부른다. 시나리오 저장(create/update)은 `validate_parallel_branch_names`·`validate_scenario_think_times`(`api/scenarios.rs:19`·`:65`, 호출 `:146`·`:188`) 전에 파싱하고, test-run(`test_runs.rs:294`)·보드 가져오기(`board_file.rs:341`)도 파싱한다.
- **모니터 판정**: 칸 조건 상한 10(`config.rs:11`), 경로 1–500자·`jsonpath_is_valid`·`jsonpath_is_simple`(`:526`), 헤더 이름 1–200자, 값 ≤200자, `contains`는 빈 값 금지, 크다/작다는 유한 숫자, `one_of`는 후보 ≥1이고 **후보는 늘 앞뒤 공백을 뗀다**(`one_of_candidates` `:66`–`:72`), 해당 없는 op의 `ignore_case`·`trim`은 저장 때 `false`로 정규화(`:502`–`:567`). 판정은 trace 결과로(`check.rs:437` `eval_conditions`): `body`는 얕은 JSON에서 먼저 찾고 없을 때만 안쪽까지 푼 JSON에서(`BodyJson`, `:290`), `body_text`는 본문 전체 — 비교용 **복사**(`resp.body.clone()`, `:378`), `ignore_case`는 유니코드 `to_lowercase`(`normalize_cmp` `:388` — 처음 설계 `2026-10-22-ops-monitor-1b-design.md:237`의 「Claude가 내린 판단(사용자 확인 대상)」 목록), 잘린 본문은 「응답 본문이 너무 큼」. 숫자 글자는 `monitor::number::number_text`(골든 `testdata/number_text_golden.json`, TUI도 `float_text`를 부른다 `crates/tui/src/pick.rs:861`). 스텝 실패 사유 분류 `classify`(`:561`): 잘못된 헤더 → 상태 코드 → 「read body:」 접두 → **그 밖은 모두 「값 추출 실패」**. 점검 기록은 판정과 따로 trace를 받아 `build_record_body`(`monitor/record.rs:82`)가 `extracted`·`final_vars`·`branch_eval`을 비우고 가림·자름을 해 저장한다(`error`는 남는다).
- **charset**: 엔진은 받은 바이트 그대로다(reqwest `charset` 기능 꺼짐, 루트 `Cargo.toml:40`). 워크스페이스 의존 `encoding_rs = "0.8"`이 이미 있다(컨트롤러), 엔진에 더한다.
- **에디터**: Zod `AssertionModel`(`model.ts:44`–`:51`, `status`·`status_any`, `.strict()`), `HttpStepModel`(`:152`, `.strict()`). YAML 읽기 `normalizeAssertion`(`yamlDoc.ts:1045`), 쓰기 `setStepAssert` 갈래(`:595`–`:611`). 규칙 원본 `statusMode.ts`(`statusMode` `:24` — 줄 하나인데 `status`가 아니면 `any`로 읽는다, `statusUnchecked` `:34`, `passingCodes` `:46`, `assertHeadHint` `:54`). `assert`를 읽는 다른 곳: `FlowOutline.tsx:196`(상태 배지)·`Inspector.tsx:198`(구획 머리)·`trust.ts:62`(신뢰도 A)·`trustPrefs.ts:63`(미리 실행 지문)·`print/scenarioFacts.ts:44`(인쇄 요약, 목록 직접 읽음)·`print/compare/fairness.ts:434`–`:461`(비교 규칙 차이, 목록 직접 읽음)·`import/harToScenario.ts:156`(상태 줄 쓰기)·`scenario/templates.ts`(YAML 글자).
- **TUI**: `crates/tui/src/wire.rs`의 trace 거울 구조체는 `deny_unknown_fields` — `StepTrace`에 새 칸을 더하면 TUI가 깨진다.

## 비용 (스크래치 측정, 2026-12-18, 이 Mac·release·5회 중 최소, 스크래치 크레이트 `serde_json 1.0.228`·`regex 1`·`encoding_rs 0.8`)

| 일 | 입력 | 1회 |
|---|---|---|
| JSON 읽기 | 61 B / 23,884 B | 238 ns / 67,812 ns |
| 읽은 JSON 통째 복사(안쪽 풀기 복사의 대리값) | 23,884 B | 31,863 ns |
| UTF-8 확인 | ASCII 96,000 B / 한글 132,000 B / EUC-KR 106,000 B | 1,467 ns / 43,435 ns / 2 ns(첫 바이트에서 실패) |
| 포함(대소문자 구분) | ASCII 96,000 B 없음 / 한글 132,000 B 없음 | 2,447 ns / 3,401 ns |
| `to_lowercase` + 포함 | ASCII 96,000 B / 한글 132,000 B | 5,009 ns / **257,469 ns** |
| ASCII 대소문자 무시 검색(정규식 `(?i)` 글자) | ASCII 96,000 B | 7,365 ns |
| 정규식 `Exception\|Error\s+\d+` 없음 | ASCII 96,000 B | 786 ns |
| 정규식 컴파일(30자) | — | 61,083 ns |
| EUC-KR 풀기 | 106,000 B | 43,304 ns |

- 읽는 법: 본문 검사 없는 스텝은 위 어느 것도 하지 않는다. JSON 경로 검사는 「JSON 읽기」 1회(추출이 있으면 함께 쓰므로 0회 추가 — R6). 한글 큰 본문 + 대소문자 무시 포함만 요청당 수백 µs가 될 수 있어 R6의 빠른 길을 둔다. 정규식 컴파일은 시나리오를 읽을 때 줄마다 1회(R6) — 32줄이면 약 2 ms, 리포트·모니터 점검처럼 시나리오를 자주 읽는 곳의 몫은 plan이 실측해 적는다.
- `run_metrics` 행마다 TEXT 칸 하나(R7): 실패 없는 창은 짧은 JSON 하나, 리포트는 행마다 그 JSON을 읽는다 — 행 수 = 초 × 스텝 × 부하기. A2 plan이 1시간 × 스텝 10 run(report-memory 기준)으로 리포트 시간·DB 크기 증가를 잰다.

## 요구사항

### R1. YAML 모양과 검사 줄 (A1)

```yaml
assert:
  - status: [200, 409]                                          # 상태 코드 줄(지금 그대로)
  - body: { path: $.code, op: one_of, value: ["0000", "0001"] }
  - body: { path: $.result.message, op: not_contains, value: "오류", trim: true }
  - body: { op: not_contains, value: Exception, ignore_case: true }   # path 없음 = 본문 전체
response_charset: euc-kr                                         # A3. 없음 = 자동
```

- **대상**: `path` 있음 = JSON 경로(본문을 JSON으로 읽은 값), 없음 = 본문 전체(글자).
- **비교(`op`)** — 모니터 낱말 + 「아니다」·정규식·비어 있음:

  | op | 화면 이름(가안) | JSON 경로 | 본문 전체 | `value` |
  |---|---|---|---|---|
  | `exists` / `not_exists` | 있음 / 없음 | ○ | × | 없음 |
  | `not_empty` / `empty` | 비어 있지 않음 / 비어 있음 | ○ | ○ | 없음 |
  | `eq` / `ne` | 같음 / 같지 않음 | ○ | × | 글자 하나 |
  | `contains` / `not_contains` | 포함 / 포함하지 않음 | ○ | ○ | 글자 하나(빈 글자 금지) |
  | `one_of` / `not_one_of` | 목록 중 하나 / 목록에 없음 | ○ | × | 글자 목록(1–64개) |
  | `matches` / `not_matches` | 정규식에 맞음 / 정규식에 안 맞음 | ○ | ○ | 정규식 하나 |
  | `gt` `gte` `lt` `lte` | 보다 큼 / 이상 / 보다 작음 / 이하 | ○ | × | 유한한 숫자 |

- **옵션**: `ignore_case`(대소문자 무시) — `eq`·`ne`·`contains`·`not_contains`·`one_of`·`not_one_of`·`matches`·`not_matches`. `trim`(앞뒤 공백 무시, 받은 값과 기대값·목록 원소 양쪽) — `eq`·`ne`·`contains`·`not_contains`·`one_of`·`not_one_of`. 둘 다 기본 `false`, `false`면 YAML에 쓰지 않는다. **해당 없는 op에 `true`를 적으면 읽기 오류**(조용히 지우면 왕복할 때 YAML이 바뀐다 — 「위험은 막되」). 모니터 저장 형식의 정규화는 그대로 둔다.
- **값의 모양**: `value`(목록 원소 포함)는 **YAML 글자 값만** 받는다 — 숫자·불·`null`로 읽힌 값은 거부한다. 따옴표 없는 `1`·`1.5`·`true`·`null`은 serde_yaml 0.9·UI `yaml` 2.x 모두 글자가 아닌 값으로 읽어 기대한 글자와 맞지 않는다(모든 요청 실패) — 그래서 엔진은 글자가 아닌 값을 거부한다. 앞자리가 0인 숫자 글자(`0001`)는 둘이 다르다: serde_yaml 0.9는 글자 "0001"로 읽고(`de.rs` `digits_but_not_number`, 엔진은 그대로 받음 — 테스트 `unquoted_leading_zero_reads_as_text`), UI `yaml` 2.x는 숫자 1로 읽는다 — 에디터(늘 따옴표로 쓴다)가 따옴표 없는 숫자 값을 표시한다. `value: Exception`처럼 따옴표 없어도 글자로 읽히는 값은 받는다(파서는 둘을 구별하지 못하고, 구별할 필요도 없다). 예외: `gt`·`gte`·`lt`·`lte`는 숫자도 받는다. 거부 글은 「값을 따옴표로 감싸세요(예: "0001")」. 에디터는 늘 따옴표 글자로 쓴다. `one_of` 계열은 목록만. **적힌 것(`spec`)은 값을 늘 글자로 담는다**(숫자로 받은 크다/작다 기대값도 그 글자로) — `f64`를 담으면 `Scenario`의 `Eq` 파생이 깨진다.
- **변수**: `matches` 계열을 뺀 `value`(목록 원소 포함)에 `{{var}}`·`${ENV}`를 쓸 수 있고 if 조건과 같은 **너그러운 렌더**(풀리지 않은 토큰 = 빈 글자 → 대개 그 줄 실패로 세어짐, VU를 죽이지 않음)로 요청마다 푼다. 토큰 없는 값은 시나리오를 읽을 때 한 번만 준비한다(R6). 정규식은 변수를 쓰지 않는다. 잇닿은 곳: 미정의 변수 검사(신뢰도 B `undefinedVarRefs`)가 이 값들도 훑고, 미리 실행은 이 값의 풀리지 않은 토큰을 그 행 `unbound_vars`에 더하며(`render_collecting`), 요청 단위 생성 변수(`request_flow_refs`, `executor.rs` — 렌더 자리와 lockstep)도 이 값을 렌더 자리로 센다. 그 결과 **풀리지 않은 변수가 든 본문 검사가 실패하면 모니터는 「본문 검사 실패」가 아니라 지금 규칙대로 「변수 미설정」(`check.rs:649`–`:653`·`step_judge.rs`의 `unbound_vars` 우선)으로 보인다** — 원인이 설정이므로 맞는 표시다(테스트로 고정).
- **바이트 그대로 보존**: 본문 줄도 `response_charset`도 없는 시나리오는 읽고 다시 쓴 YAML이 지금과 같다(`skip_serializing_if`). serde는 `Assertion`처럼 손으로 쓴 map 모양(engine CLAUDE.md 「externally-tagged map」 함정).

### R2. 판정 순서와 실패 판정 (A1)

1. 보내기 실패 → 2. 본문 읽기 실패 → 3. **상태 코드 판정(상태 코드 줄만 본다 — R3)** → 4. **본문 검사 줄을 적힌 순서대로, 처음 실패한 줄에서 멈춤** → 5. 추출(오류가 없을 때만, 지금 그대로).
- 상태 코드에서 이미 실패한 요청은 본문 검사를 하지 않는다(어차피 실패 — 사용자 확인).
- 새 `ErrorClass::BodyCheck`, 실패 종류 낱말 `body_check`(`SECTION_FIXED_FAILURE_KINDS`에 더해 7→8개, `setup_run.rs` 낱말·`testdata/setup_failure_words.json`·`ko.ts`에 「본문 검사 실패」 — 준비 구간은 A1에서 바로 보인다).
- **값을 찾지 못함**: 경로가 없음(`exists` 계열 아님) → 실패. 본문이 JSON이 아님 → 경로 줄은 **모두** 실패(`not_exists` 포함 — HTML 오류 화면을 「`$.error` 없음」으로 통과시키지 않는 fail-closed). `not_exists`는 JSON이고 경로가 없을 때만 통과.
- **여러 값**: 경로가 여러 값을 찾으면 **첫 값**(값 추출·모니터와 같다). 「모두」·「하나라도」는 후보.
- **얕게 먼저**: 경로는 본문(바깥만 푼 JSON)에서 먼저 찾고, 없을 때만 안쪽 필드의 감싼 JSON까지 푼 값에서 다시 찾는다(모니터 `BodyJson`과 같다).
- **값의 글자**: 숫자는 `number_text`(모니터와 같은 글자 — R6에서 엔진으로 옮김), 그 밖은 `extract::stringify`. `null`·빈 배열·빈 객체·`"[]"`·`"{}"`는 「비어 있음」(모니터 `empty_container`와 같다).
- **숫자**: 받은 값이 JSON 숫자이고 기대값이 유한한 숫자로 읽히면 `eq`·`ne`·`one_of`·`not_one_of`는 수로 비교, 크다/작다는 양쪽이 유한한 숫자일 때만 참(모니터와 같다). 변수 든 크다/작다 기대값이 숫자로 안 읽히면 그 줄 실패.
- **오류 글**:
  - 부하 경로: 고정 글 `body check`(부하 경로는 `is_some()`만 읽는다 — 실패마다 글을 만들지 않는다).
  - trace 경로(미리 실행·모니터 점검): `body check #{줄 번호}: {대상} {규칙}` 꼴(줄 번호 = 그 스텝 본문 검사 줄의 1부터 센 순서 — US2 「어느 줄」). 미리 실행 화면은 `body check #N:` 접두를 「본문 검사 N번째 줄」 한국어 머리로 바꿔 보이고 나머지는 그대로(상태 코드 오류 글과 같은 방식 — 목업). 받은 서버 값은 200자에서 줄인다. **기대값은 YAML에 적힌 글자 그대로**(변수가 든 값을 푼 결과는 싣지 않는다 — 점검 기록은 `error`를 저장하므로 `{{token}}`·`${ENV}` 값이 남는 것을 막는다, monitor-step-panels 보안 노트). 예 `body check #1: $.code "E1001" not in ["0000", "0001"]`, `body check #2: body contains "Exception"`, `body check #1: $.orderId "A-9" != "{{orderId}}"`. **부정 비교(`ne`·`not_one_of`·경로 `not_contains`)의 실패 글은 받은 값을 싣지 않는다**(`비어 있지 않음`과 같이 대상은 경로만) — 이 비교가 실패했다는 것은 받은 값이 *푼* 기대값과 같다(또는 그것을 품는다)는 뜻이라, 받은 값을 실으면 `${API_KEY}`·`{{tok}}`의 값이 그대로 샌다. 예 `body check #1: $.echo == "${API_KEY}"`, `body check #1: $.code in ["0000"]`, `body check #1: $.m contains "오류"`(본문 전체 `not_contains`는 처음부터 `body contains "…"` — 본문을 싣지 않는다). 접두 `body check`는 모니터 `classify`가 가르는 표지(R8).
- **조건 반복(`while`) 본문**: 상태 코드 실패와 같다 — 오류로 세고 그 스텝의 추출을 건너뛰며, 너그러운 추출 규칙(기본값·비움 표)이 지금처럼 이어진다.

### R3. 상태 코드 규칙은 상태 코드 줄만 본다 (A1, 위험 방지 1·2)

- 엔진 `judge_status`·`status_unchecked`·`status_error_text`, 에디터 `statusMode`·`statusUnchecked`·`passingCodes`·`mergeStatusLines`·`assertHeadHint`는 **상태 코드 줄만 걸러서** 판정한다. 「상태 코드 줄이 없으면 400 이상은 오류」.
- `status_unchecked`(=「상태 코드를 안 보는 스텝」)는 상태 코드 줄이 1개 이상이고 모두 `any`일 때만 참 — 본문 줄은 영향 없음.
- **「검증 없음」 판정만** 「`status_unchecked`이고 **본문 줄도 없음**」으로 바꾼다: 신뢰도 A(`trust.ts`), run 판정 안내 `validity.rs` `no_response_validation` 규칙 2. 규칙 1(옛 run)은 그대로.
- **`status_unchecked_errors`(「상태 코드를 안 보는 스텝에서 4xx·5xx가 나옴」 인사이트·판정 안내)는 바꾸지 않는다** — `status: any` + `not_contains "Exception"` 스텝이 빈 본문 503을 통과시키면 이 경고가 유일한 신호다(리뷰 1회차 지적 수용).
- 되돌려 확인: 「본문 줄만 있는 스텝에 500 → 오류(`http_status`)」 테스트가 상태 줄 거르기를 지우면 RED가 되는지 엔진·에디터 둘 다 확인한다.

### R4. 에디터가 본문 줄을 지운다 (A1, 위험 방지 3)

- 상태 코드 방식 단추(기본·코드 지정·무엇이든)·코드 더하기·빼기·여러 줄 합치기(`AssertEditor.tsx` 네 곳)는 **상태 코드 줄만 바꾸고 본문 줄은 순서대로 남긴다**. 테스트: 본문 줄 2개 + 「기본」 → 상태 줄만 사라지고 본문 줄 2개 그대로.
- YAML 쓰기는 `assert` 노드를 통째로 바꾸지 않고 **바뀐 줄의 노드만** 고친다(상태 줄 갈래·본문 줄 갈래). 손으로 쓴 본문 줄의 서식·주석이 상태 코드 단추를 눌러도 남는다(테스트). 새 본문 줄은 상태 코드 줄 뒤에 flow map 한 줄로 붙인다. 단, `yaml` 라이브러리는 80자를 넘는 줄을 여러 줄 flow map(`body:\n  {\n    path: …,\n    …\n  }`)으로 접는다 — 줄 너비는 문서 전체 설정이라 바꾸면 R1의 바이트 보존이 깨지므로 그대로 두며, serde_yaml은 이 꼴을 같은 값으로 읽는다(Task 10에서 serde_yaml 0.9.34로 확인).

### R5. 응답 글자 인코딩 (A3, 사용자 결정 4)

- **`response_charset`**: `HttpStep`의 선택 칸 `utf-8` | `euc-kr`(없음 = 자동). `euc-kr`은 `encoding_rs::EUC_KR`(WHATWG 정의상 MS949 확장 포함). 다른 낱말은 읽기 오류. `encoding_rs = "0.8"`을 엔진 직접 의존으로.
- **자동(칸 없음)** — **올바른 UTF-8이면 UTF-8이 이긴다**(리뷰 1회차 Critical 수용: Tomcat·Spring 기본 `charset=ISO-8859-1` 헤더에 실제 UTF-8 본문인 서버가 흔해, 헤더를 먼저 믿으면 지금 바르게 보이는 본문이 깨진다):
  1. 본문이 올바른 UTF-8(BOM 있으면 BOM 우선 — UTF-16 BOM이면 UTF-16(BOM 떼고), UTF-8 BOM은 글자로 남는다) → UTF-8. **지금과 같은 결과.** 판단은 **잘리기 전 전체 바이트**로 한다 — trace는 앞 1 MiB만 글자로 만드는데(`executor.rs:777`–`:780`), 1 MiB 경계가 여러 바이트 글자 한가운데를 자르면 잘린 조각은 올바른 UTF-8이 아니어서 2단계(예: Tomcat `ISO-8859-1`)로 잘못 가 화면 전체가 깨진다(리뷰 2회차). 고른 인코딩으로 푼 뒤에 자른다(잘린 끝의 반쪽 글자는 지금처럼 U+FFFD 하나).
  2. 올바른 UTF-8이 아니면 → `Content-Type`의 `charset`(`Encoding::for_label_no_replacement` — `for_label`은 `iso-2022-kr` 등을 replacement 인코딩으로 알아봐 어떤 본문이든 U+FFFD 한 글자가 된다) → 없으면 `Content-Type`이 JSON이 아닐 때만 본문 앞 1024바이트의 `<meta charset=…>`·`<meta http-equiv="Content-Type" content="…charset=…">` → 그래도 없으면 지금처럼 UTF-8 손실 변환(U+FFFD).
  - EUC-KR 한글 본문은 UTF-8로서 첫 한글 바이트에서 깨지므로(측정: 2 ns) 2단계로 간다. ASCII뿐인 EUC-KR 본문은 어느 쪽으로 읽어도 같다.
- **직접 지정**: 칸이 있으면 바이트가 무엇이든 그것으로 푼다(헤더가 틀린 서버의 탈출구).
- **쓰는 곳**: ① 본문 전체 검사 ② JSON 경로 검사(자동이면 1단계로 거의 늘 UTF-8 — JSON 표준 RFC 8259; EUC-KR 등으로 풀린 경우에만 푼 글자로 다시 읽는다) ③ **trace 응답 본문 글자**(미리 실행 화면·모니터 `body_text`·`body` 조건과 표시 값, 점검 기록 본문) — 지금 `from_utf8_lossy` 자리. 자동에서 결과가 바뀌는 것은 **올바른 UTF-8이 아닌 본문뿐**이고, 그런 본문은 지금 U+FFFD로 깨져 보인다.
- **쓰지 않는 곳**: 값 추출(지금처럼 바이트 그대로 — 바꾸면 기존 시나리오의 추출 값이 달라질 수 있다. 후보로 기록). 그래서 **EUC-KR로 된 JSON**이면 같은 스텝에서 경로 검사는 통과하고 추출은 「body not JSON」으로 실패할 수 있다 — 에디터 인코딩 칸 도움말에 적는다. 푸는 함수는 하나(엔진 `charset` 모듈)로 두어 나중에 추출도 쓰게 한다.
- **비용**: 본문 검사가 없는 스텝은 부하 경로에서 인코딩 판단도 하지 않는다. 본문 전체 검사는 UTF-8 확인(한글 132 KB 약 43 µs) 1회, EUC-KR이면 풀기(106 KB 약 43 µs) 1회.
- 미리 실행 지문(`trustPrefs.ts:63`)에 `response_charset`을 넣는다(칸만 바꾼 뒤에도 「미리 실행 확인됨」이 남지 않게).

### R6. 판정기 하나 — 엔진 `checks` 모듈 (A1, 성능·모니터)

- **규칙 원본 하나**: 모니터 `actual_value`·`op_passes`·`normalize_cmp`·`value_text`·`parse_finite`·`one_of_candidates`의 판정 규칙과 **`monitor::number`(`number_text`·`float_text` + 골든 테스트)**를 엔진으로 옮긴다(엔진은 컨트롤러에 의존할 수 없다). 컨트롤러 `monitor::number`는 엔진 것을 다시 내보내 TUI(`pick.rs:861`)·기존 호출이 그대로 컴파일된다. 부하 경로·trace 경로·모니터 칸 조건(`eval_conditions`) 셋이 부른다. 모니터 `ConditionOp`·저장 형식·화면은 이번에 바꾸지 않는다(새 op 노출은 후보). 모니터 `one_of`는 지금처럼 후보를 늘 trim한 목록을 넘긴다(동등성 대상은 이 경로).
- **준비된 검사는 검사 줄 안에 산다**(리뷰 1회차 결정 요청 — 방법 B): 본문 줄 변형은 「적힌 것(`spec`)」과 「준비된 것(`Arc<Prepared>`: 정규화된 기대값·목록, 컴파일된 정규식, 미리 읽은 숫자)」을 함께 든다. `PartialEq`·`Eq`·`Serialize`는 `spec`만 보고(손으로 씀), `Clone`은 `Arc` 복제. 그래서 `execute_step_with(&HttpStep, …)` 시그니처·`execute_steps` 일곱 호출 자리·`run_section`·trace 쌍둥이·setup-share 실행기를 건드리지 않는다.
- **준비·검사 자리 = `Scenario::from_yaml` 뒤 한 번의 훑기**(R9): 역직렬화는 `spec`만 읽고, `from_yaml`이 모든 스텝(준비 스텝·loop·if·parallel 안 포함)을 훑어 스텝 id·줄 번호가 든 오류로 검사하고 `Prepared`를 채운다. 다른 길로 만든 검사 줄(테스트 리터럴, `from_yaml`을 거치지 않은 역직렬화)은 처음 쓸 때 준비한다(`OnceLock`). 이런 줄은 검사를 거치지 않았을 수 있으므로 **준비가 실패하면 그 줄은 늘 실패로 판정**한다(조용히 통과시키지 않음). 알려진 그런 자리: 스텝 템플릿 저장(`api/step_templates.rs:84`, `serde_yaml::from_str::<Vec<Step>>`) — 같은 훑기를 걸어 그 엔드포인트의 기존 파싱 실패 코드(422, `step_templates.rs:85`·`:87`)로 막는다(안 걸면 잘못된 템플릿이 저장되고, 시나리오에 넣는 순간 저장 400으로 드러난다). plan이 그 밖에 `Scenario`·`Step`을 `from_yaml` 말고 읽는 자리를 `grep`으로 확정해 같은 훑기를 걸거나 없음을 적는다.
- **옛 run 스냅샷과 상한**: 리포트·판정 안내·인사이트·내보내기는 저장된 `runs.scenario_yaml`을 `from_yaml(...).ok()`로 읽는다(`report.rs:2164`·`validity.rs:128`·`insights.rs:560`). 읽을 때 검사를 `from_yaml` 안에 두므로, 나중 버전이 상한을 **좁히거나** `regex` 크레이트가 받는 문법이 바뀌면 옛 run의 리포트가 스텝 이름·준비 구간·인사이트를 조용히 잃는다. 그래서 **상한은 넓히기만 하고 좁히지 않는다**는 규칙을 ADR-0071에 적는다(think-time 검사를 `from_yaml` 밖에 둔 이유와 같은 위험을 알고 받아들인다 — 위치를 밖으로 빼면 부하기·run 생성이 검사를 건너뛸 길이 생긴다).
- **요청마다 복사 없음**: 본문 전체는 빌려 읽는다. JSON은 **한 번만** 읽는다 — 본문 검사가 얕은 값을 읽고, 추출의 `BodyCache`가 그 값을 받아(밖에서 읽은 값을 받는 생성자) 지금처럼 제자리 풀기를 한다. 검사는 공유 값을 바꾸지 않는다. 검사의 「안쪽까지 푼 값」은 얕은 값에서 경로를 못 찾았을 때만 만드는 따로 사본(`unwrap_nested` — 풀 것이 없으면 복사 없음)이다. 이 사본은 「감싼 JSON이 든 본문 + 얕은 값에 없는 경로(`not_exists` 통과 포함)」에서 요청마다 생긴다(24 KB 본문 통째 복사 대리값 약 32 µs) — 받아들이고 R6 측정에 넣는다. 추출의 결과·실패 글(`"body not JSON: …"`)·안쪽 풀기 결과는 지금과 같아야 한다(추출 기존 테스트 + `mod reference` 동등성).
- **대소문자 무시는 결과를 바꾸지 않는다**: 규칙은 모니터 그대로 유니코드 `to_lowercase` 비교다(이 규칙은 모니터 설계 때 Claude가 정했고 사용자 확인 대상이었다 — 이번에도 바꾸지 않는 쪽을 택해 모니터 판정을 지킨다). 결과가 같은 빠른 길만 둔다:
  - 찾는 글자가 대소문자 없는 글자뿐(한글·숫자·기호 — `c.to_lowercase()`·`c.to_uppercase()`가 자기 자신이고 U+0307이 아님) → 그냥 포함 검사(한글 132 KB 약 3 µs).
  - 찾는 글자가 ASCII뿐이고 본문에 U+212A(켈빈 K)·U+0130(İ)가 없으면 — 소문자로 바꿔 ASCII가 되는 ASCII 밖 글자는 이 둘뿐 — ASCII 대소문자 무시 검색(96 KB 약 7 µs).
  - 그 밖(대소문자 있는 ASCII 밖 글자를 찾음 등) → `to_lowercase` 양쪽(한글 132 KB 약 257 µs). JSON 칸 값처럼 작은 글자는 늘 이 길이어도 싸다.
  - `matches`의 `ignore_case`는 정규식 엔진의 대소문자 무시(정규식 의미론) — 모니터엔 없던 op라 맞출 대상이 없다.
- **정규식**: `regex::RegexBuilder`(`size_limit(1 << 20)` — 에디터 오류 글과 같은 상수, `case_insensitive` = `ignore_case`), 찾기는 줄의 어디든(if 조건 `matches`와 같다). `regex`는 선형 시간이라 백트래킹 폭주가 없다.
- **동등성 테스트**: 옛 모니터 판정 코드를 테스트 모듈에 사본으로 두고(`mod reference`), 모든 `ConditionSource`×`ConditionOp`×옵션 조합 표와 생성 입력(ASCII·한글·ß·İ·K(U+212A)·Σ/ς·빈 글자·숫자 글자·JSON 숫자·중첩 JSON·잘린 본문)에서 새 판정기와 같은 결과(통과/실패와 사유 글)를 내는지 대조한다. 빠른 길 셋도 `to_lowercase` 길과 같은 답인지 대조한다(되돌려 확인: 켈빈 K 검사를 지우면 RED). 빠른 길의 전제 둘(「대소문자 없는 글자는 다른 글자의 소문자로 나오지 않는다」, 「소문자에 ASCII가 섞이는 ASCII 밖 글자는 U+212A·U+0130뿐」)은 유니코드 전체에 대한 주장이라 **모든 `char`(약 110만 개)를 도는 전수 테스트**로 확인한다.
- **측정 게이트**: 머지 전 `/perf-ab`로 요청당 CPU를 master와 비교 — 본문 줄 없는 시나리오는 잡음 범위 안(넘으면 멈춰 보고), JSON 경로 1줄·본문 전체 `contains` 1줄·대소문자 무시 한글 본문 시나리오의 비용은 수치로 보고한다. 추출을 건드리므로 engine CLAUDE.md가 요구하는 `cargo test -p handicap-engine --release --test nested_json_perf -- --ignored --nocapture --test-threads=1`·`--test nested_json_depth`를 손으로 돌린다.

### R7. 실패 종류를 창마다 기록 — 리포트 (A2)

- 엔진 `StepWindow`에 실패 종류별 수 `failure_kinds`(낱말 → 수)를 더한다. 낱말 = 준비 구간과 같은 분류(`section.rs` 매핑을 공용 함수로 꺼내 둘이 같이 씀) + `body_check`. 보내기 실패는 `ErrorKind` 낱말, 「보내지 않음」(`record_not_sent`)은 `blank_var`. 실패가 없는 창은 빈 맵(성공 경로 할당 없음). 불변식: **창마다 `Σ failure_kinds == error_count`** — 기록 자리가 `record_not_sent`·`record` 둘뿐이고 둘 다 `error_count`를 올리는 같은 호출에서 낱말을 받는다(loop·if·parallel·while·세 진입점 모두 이 두 자리를 지난다; 준비 구간은 따로 `SectionStats`).
- proto: `message FailureKinds { map<string, uint64> kinds = 1; }` + `MetricWindow`에 `optional FailureKinds failure_kinds = 10`(리뷰 1회차 수용 — proto3 map은 「없음」과 「빈 맵」을 못 가르므로). 새 부하기는 늘 채운다(빈 맵 포함), 옛 부하기는 없음. 컨트롤러는 받을 때 부하기 능력을 찾지 않고 이 칸만 본다(run이 메모리 표를 떠난 뒤 오는 늦은 묶음도 같다).
- 컨트롤러 `run_metrics`에 칸 `failure_kinds TEXT`(NULL 허용, Rust 가드 ALTER — `/new-migration`, 0008 `ensure_run_metrics_worker_id` **뒤**에 배선). 칸 있음 → JSON(빈 맵이면 `{}`), 없음 → NULL. 받을 때 `sanitize_window_kinds`로 거른다(모르는 낱말은 버리지 않고 `other`에 접어 Σ를 지킨다·0건은 뺀다·합치기는 `checked_add`라 넘치면 NULL·남긴 낱말이 64개를 넘으면 NULL·Σ ≠ `error_count`이면 NULL=「기록 없음」. 거른 창은 배치마다·이유마다 경고 한 줄(run·부하기 id와 건수, 부하기 글자 없음) — ADR-0071 §A2).
- 읽기: `windows_with_hdr`·`windows_with_body_hdr`의 SELECT·`WindowWithHdr`에 칸을 더하고 `build_report` 칸 고리에서 스텝별로 더한다. `ReportStep.failure_kinds: Option<BTreeMap<String, u64>>` — 그 스텝의 행이 하나라도 NULL이면 `None`(=「기록 없음」, 옛 run·옛 부하기), 아니면 합(0건 종류는 싣지 않음). `skip_serializing_if = "Option::is_none"`, UI Zod `.optional()`(서버는 `null`을 보내지 않고 키를 뺀다). 유지 구간 기준(`?basis=`) 리포트도 같은 칸 고리라 같이 맞는다(창 단위라서 — run 단위 `run_error_kind_metrics`로 두지 않는 이유).
- **화면**(목업으로 확정): 리포트 스텝 표에 스텝별 실패 종류(상태 코드 검사 불일치 · 400 이상 · 본문 검사 · 값 추출 · 본문 읽기 · 보내기 실패 · 보내지 않음). 기록이 없는 run은 「이 run에는 실패 종류 기록이 없음」 — 0과 구분.
- **내보내기·인쇄**: CSV·XLSX 스텝 행과 인쇄 보고서 스텝 표에 같은 수. 열 모양은 목업 뒤 plan이 정한다(화면과 같은 묶음). 비교 화면·비교 내보내기에는 넣지 않는다(후보).
- **여러 부하기**: 창 행이 부하기마다 있으므로 합침에서 더해진다.

### R8. 미리 실행·모니터 (A1)

- **미리 실행(trace)**: 본문 검사는 **잘리지 않은 전체 바이트**로 판정한다(부하와 같은 결과 — 1 MiB를 넘는 본문도). 실패 행의 `error`에 R2의 trace 오류 글. `StepTrace`에 새 칸은 더하지 않는다(TUI 거울 `deny_unknown_fields`).
- **모니터 사유**: `classify`에 「본문 검사 실패」(`REASON_BODY_CHECK`)를 더한다 — 오류 글이 `body check`로 시작하면. 사유는 고정 글 + 스텝 이름(받은 값은 사유에 싣지 않는다 — 사유는 벽·`/status`·보관 기록에 나간다. 값은 점검 기록의 trace 보기에서 본다). 보드 칸 조건은 R6의 공용 판정기를 쓰되 결과는 지금과 같다(R6 동등성).
- **점검 기록의 응답 보기는 그대로**(사용자 걱정): 점검 기록은 판정과 따로 trace를 받아 `build_record_body`가 가림·자름을 해 저장한다. 판정기가 본문을 복사하지 않고 빌려 읽게 바뀌어도 그 trace·저장 본문은 같다. 바뀌는 것은 A3 뒤 올바른 UTF-8이 아닌 본문이 바르게 풀리는 것뿐이다. 테스트: 본문 검사·칸 조건이 실패한 점검의 기록 본문이 응답 본문과 같다(A1: UTF-8, A3: EUC-KR + 헤더 charset).
- 서버가 보낸 값은 **trace 응답(저장하지 않는 미리 실행 화면, 모니터 점검 기록의 trace)**에만 나간다. run DB·리포트·로그·준비 구간 실패 글(`setup_run.rs`는 낱말·상태 코드만)에는 남기지 않는다.

### R9. 잘못된 검사와 옛 부하기는 부하 전에 막는다 (A1, US5)

- **읽을 때 검사**(R6의 `from_yaml` 뒤 훑기 — 시나리오 저장 400·test-run 422·보드 가져오기·run 생성·부하기 모두에 걸린다): op가 대상(경로/본문 전체)에 맞는지, `value` 필요·금지·모양(R1 따옴표 규칙), 해당 없는 옵션, 경로 1–500자 + `jsonpath_is_valid` + `jsonpath_is_simple`(모니터와 같은 허용 문법 — 요청마다 평가되므로. 부하 경로의 값 추출에는 지금도 이 제한이 없고 이번에 걸지 않는다), 글자 값 ≤ 1,000자(코드포인트), `one_of` 1–64개·원소 ≤ 1,000자, 정규식 ≤ 1,000자 + 컴파일 성공(`size_limit` 1 MiB), 크다/작다 기대값(변수 없을 때) 유한한 숫자, `contains` 빈 값 금지, 스텝당 본문 줄 ≤ 32, **시나리오 전체(준비 스텝·loop·if·parallel 안 포함) 정규식 줄(`matches`·`not_matches`) ≤ 64**(정규식은 읽을 때 모두 컴파일해 쥐므로 시나리오 하나의 메모리·CPU를 이 수로 묶는다 — 넘으면 하나도 컴파일하지 않고 「본문 검사 오류 — 정규식 검사 줄은 시나리오 전체에서 64개까지입니다(지금 N개)」. 엔진 입구는 `prepare_scenario_steps` 하나뿐이라 시나리오 읽기와 스텝 템플릿 저장(템플릿 하나를 시나리오 하나로 센다) 모두 이 상한을 먼저 본다. 에디터는 이 상한을 새로 넘기는 편집(새 정규식 줄, 정규식 아닌 줄을 정규식으로 바꾸기)만 초안 문제 `regex_lines`로 막고, YAML로 이미 넘은 줄은 저장 때 이 사유 글에 맡긴다). 경로는 **허용 문법(`jsonpath_is_simple`, 글자 한 번 훑기)을 먼저 보고 그 안의 경로만 파싱한다** — serde_json_path 파서가 중첩 필터에 겹마다 시간이 두 배로 들어 500자 안에서 몇 시간이 걸리므로(허용 문법 밖 경로는 읽을 수 없는 경로든 필터든 「이 JSON 경로 문법은 쓸 수 없습니다(…)」, 허용 문법 안인데 RFC 9535로 읽히지 않으면 「JSON 경로를 읽을 수 없습니다」). 오류 글은 스텝 이름·id·줄 번호를 담는다. 상한 숫자는 큰 환경을 생각해 넉넉히 잡은 값이고(working-rules §11), 바꾸려면 상수 한 곳.
- **에디터**: 같은 규칙을 Zod로(줄 빨간 표시 + 저장·실행 막기). 정규식은 브라우저 `RegExp`와 Rust `regex` 문법이 다르다 — 브라우저에서 명백히 다른 것(앞뒤 살피기 `(?=`·`(?<=`·`(?!`·`(?<!`, 역참조 `\1`)은 에디터가 막고, 나머지 불일치는 서버 400 글로 보인다.
- **옛 부하기**: `Register`에 `checks_body = 12`(새 부하기 참) + `WorkerCaps.checks_body`. A2는 능력 칸이 필요 없다(컨트롤러가 `optional` 칸의 있음/없음만 보고, 옛 부하기는 「기록 없음」으로 남을 뿐 판정이 틀리지 않는다 — A1·A2는 따로 릴리즈하지 않는다). A3는 `decodes_charset = 13`을 더하고, **A3 뒤에는 본문 줄이 있는 모든 run에 이 능력을 요구한다** — `response_charset`이 없어도 자동 판단이 바뀌어(올바른 UTF-8이 아닌 본문을 헤더·`<meta>`로 푼다) A1·A2 부하기와 A3 부하기가 같은 EUC-KR 응답을 다르게 판정하기 때문이다(리뷰 2회차). 시나리오(준비 스텝 포함)에 본문 줄(A3 뒤 `response_charset`도)이 있는 run은 능력 없는 부하기를 run마다 띄운 경우 `reject_old_worker`가, 풀은 `pool_old_worker_violation`이 사유와 함께 막는다. 이를 위해 **run 생성(`spawn_run`)이 시나리오를 한 번 읽는다**(지금은 조건부로만 읽음 — 위 「지금 동작」) — 읽기 실패는 이미 저장 검증을 통과한 시나리오라 일어나지 않지만, 일어나면 400. 본문 줄이 없는 run은 옛 부하기도 그대로 돈다.
- **옛 버전 앱**: 본문 줄이 든 시나리오·보드 파일은 옛 앱이 읽지 못한다(파싱 오류). 고칠 수 없으므로 릴리즈 노트에 적는다.

### R10. 에디터 화면 (A1, 인코딩 칸은 A3 — 목업으로 확정)

- 「응답 검증」 구획: 상태 코드(지금 그대로) 아래 **본문 검사** 줄 목록(접힘 — 줄이 있으면 「검사 N개」 요약) + 「검사 추가」 + (A3) **응답 글자 인코딩**(자동 / UTF-8 / EUC-KR, 도움말에 R5의 추출 한계). 줄 = 대상(JSON 경로 / 본문 전체) · 경로 · 비교 · 값(목록이면 칩) · 대소문자 무시 · 앞뒤 공백 무시 · 지우기. 대상·비교에 맞지 않는 옵션·비교는 고를 수 없다.
- 구획 머리 덧글(`assertHeadHint`)과 아웃라인 스텝 줄(`FlowOutline`)에 본문 검사가 있다는 작은 표시.
- **HEAD 안내**: `HEAD` 메서드 스텝에 본문 검사가 있으면 「HEAD 응답에는 본문이 없습니다」(중립 안내 — `empty`·`not_contains`처럼 통과하는 검사도 있어 「늘 실패」라고 쓰지 않는다).
- 인쇄에는 스텝별 규칙 요약 블록이 없다. A1은 본문 줄 수(`scenarioFacts.ts`)를 인쇄 단계 표 분류(규칙 2 + `any` + 본문 검사 → 「확정 불가」)와 비교 규칙 차이(`fairness.ts`)에만 쓴다. 인쇄 스텝별 검사 요약은 후보(roadmap §B). 비교에서 본문 줄이 다르면 「검사 규칙이 다름」 안내(지금 상태 코드 줄 차이 안내와 같은 자리). 사용자에게 제시해 동의받은 범위(결정 7).
- 미리 실행 응답 보기에서 JSON 칸을 눌러 「본문 검사 추가」는 **후보**(목업에서 자리만 본다).

## 범위 밖 (후보로 roadmap에 기록)

- 조각 B: 실패한 응답의 고른 칸(코드·메시지) 집계 — 리포트에 서버 값을 남기므로 상한·민감정보 설계와 함께.
- 본문 샘플 저장(LoadRunner 오류 스냅샷) — B가 부족하면.
- 응답 헤더 검사·본문 크기 검사·나타난 횟수 검사·여러 값 「모두/하나라도」·k6식 「기록만」.
- 모니터 칸 조건에 새 op(포함하지 않음·없음·목록에 없음·정규식) 노출 — 보드 파일 형식·TUI 거울을 함께 바꿔야 한다.
- 값 추출의 charset 풀기, 값 추출 경로의 `jsonpath_is_simple` 제한.
- 시나리오 단위 기본 검사, 미리 실행 응답에서 눌러 검사 추가, 비교 화면의 실패 종류.

## 검증

- **테스트(엔진, A1)**: R1 YAML 왕복(본문 줄·옵션·목록, 없을 때 바이트 같음, 따옴표 없는 값·해당 없는 옵션 거부) · R9 거부 표 전부(스텝·줄 번호 글) · R2 판정 표(op × 대상 × 옵션 × 값 없음·JSON 아님·첫 값·얕게 먼저·숫자·변수) · R3 본문 줄만 + 500 → `http_status`(되돌려 확인) · R6 동등성(`mod reference`)·빠른 길 대조·추출 결과 불변 · trace = 부하 판정(1 MiB 넘는 본문 포함) · trace 오류 글에 렌더된 변수 값 없음 · while 본문.
- **테스트(엔진, A2)**: 창마다 `Σ failure_kinds == error_count`(세 진입점 `Mode::{Closed,Curve,Open}` + 보내지 않음 + 준비 구간 낱말) · 6드레인/5가드와 무관(창 안의 칸)함을 확인.
- **테스트(엔진, A3)**: 자동 판단 표(올바른 UTF-8 + `charset=ISO-8859-1` 헤더 → UTF-8 · EUC-KR + 헤더 · EUC-KR + `<meta>` 두 꼴 · JSON 형식이면 `<meta>` 안 봄 · BOM · 없음 → 손실 UTF-8 · 1 MiB 넘는 UTF-8 본문을 여러 바이트 글자 한가운데서 자름 + `ISO-8859-1` 헤더 → 깨지지 않음)·지정 우선 · 능력 없는 부하기가 본문 줄 run에서 막힘.
- **테스트(컨트롤러)**: A1 — 스텝 템플릿 저장이 잘못된 검사 줄을 422로 거부 · 풀리지 않은 변수가 든 검사 실패 → 모니터 「변수 미설정」 · R3 validity(`no_response_validation`만 바뀌고 `status_unchecked_errors` 그대로)·모니터 `classify` 새 사유·점검 기록 본문 불변·R9 옛 부하기 두 경로·run 생성 시나리오 읽기·`number` 다시 내보내기. A2 — 마이그레이션 멱등·0008 뒤 순서·NULL/JSON 저장·`optional` 칸 없음/빈 맵 구분·합침·`ReportStep.failure_kinds` None/Some·유지 구간 기준·내보내기 열·리포트 시간 측정.
- **테스트(UI)**: Zod·`normalizeAssertion` 왕복 · R4 단추 보존·YAML 서식 보존 · R3 statusMode·신뢰도 · 에디터 줄 편집·막기 · (A2) 리포트·인쇄 · 비교 규칙 차이 · (A3) 인코딩 칸·지문.
- **성능**: R6 `/perf-ab` + nested_json 손 측정.
- **보안 리뷰**(각 조각): 정규식(크기 상한·선형 시간)·JSONPath 허용 문법·서버 값과 변수 값이 나가는 곳(R2·R8)·charset 디코딩 입력 — `security-reviewer`.
- **라이브 검증 표**(US 행):

  | US | 조각 | 절차 | 통과 신호 |
  |---|---|---|---|
  | US1 | A1·A2 | 응답기가 `{"code":"0000"}`·`{"code":"0001"}`·`{"code":"E1001"}`을 정해진 비율로 주는 run(검사 `one_of`) | A1: 리포트 오류 수 = E1001 응답 수, 통과 응답 시간 표본 수 = 성공 수. A2: 실패 종류 「본문 검사」 같은 수 — 화면·CSV·XLSX·인쇄 일치 |
  | US2 | A1 | 같은 시나리오 미리 실행 + 모니터 보드 칸 | 실패 행 오류 글에 `"E1001"`·줄, 모니터 사유 「본문 검사 실패 · 스텝」, 점검 기록 응답 본문 정상 |
  | US3 | A3 | 응답기가 EUC-KR 본문(헤더 charset 없음·`<meta>` 없음)을 주는 스텝 — 자동이면 깨짐 → EUC-KR 지정 → 「`오류` 포함하지 않음」 · 헤더 `charset=euc-kr` 응답 · `charset=ISO-8859-1` + UTF-8 본문 응답 | 미리 실행 한글 정상, `오류` 든 응답만 실패. 헤더가 맞으면 자동으로 정상, 틀린 라벨의 UTF-8 본문은 그대로 정상 |
  | US4 | A1 | 본문 줄만 있는 스텝에 500 응답 · 「기본」 단추 | 500이 오류(`http_status`), 본문 줄 남음, 신뢰도·run 안내에 「검증 없음」 없음(상태 `any` + 본문 줄) |
  | US5 | A1 | 잘못된 정규식 저장 · 옛 부하기 풀(부하기 바이너리를 master로 빌드) | 에디터 빨간 줄·서버 400, run이 부하 전 실패 + 사유 |

  극단값(working-rules): 검사 32줄 스텝·500자 경로·1,000자 값의 에디터·리포트를 360px와 넓은 화면에서 rect 겹침 0.
