# 응답 본문 검사 A1 — 판정 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 스텝의 `assert` 목록에 `body:` 줄을 더해, 응답 본문(JSON 경로 값·본문 전체 글자)이 조건에 맞지 않는 요청을 부하·미리 실행·운영 모니터에서 같은 규칙으로 실패로 센다.

**Architecture:** 판정 규칙의 원본을 엔진 새 모듈 `checks`로 옮기고(모니터 `actual_value`·`op_passes`·`number` 이전), 본문 줄은 「적힌 것(`spec`)」 + 시나리오를 읽을 때 한 번 준비한 것(`Arc` 안 `OnceLock<Prepared>`)을 함께 든다. 부하 경로는 상태 코드 판정 뒤·추출 앞에서 본문 줄을 차례로 보고, JSON은 한 번만 읽어 추출과 나눈다. 상태 코드 규칙은 상태 코드 줄만 보도록 걸러 「본문 줄만 있는 스텝」이 기본 규칙(400 이상 오류)을 잃지 않게 한다.

**Tech Stack:** Rust(engine·controller·worker·proto, `serde_yaml` 0.9·`serde_json_path`·`regex`), TypeScript/React(Zod·`yaml` Document API·vitest).

**Spec:** `docs/superpowers/specs/2026-12-18-body-check-a-design.md` (A1 = R1–R4·R6·R8·R9·R10의 검사 부분). **목업(시각 기준 — 「참고용」 아님):** `docs/superpowers/mockups/2026-12-18-body-check-a1.html` (사용자 확인 2026-12-18 「진행해」).

## 사용자 스토리 (US) — spec에서 그대로, A1 해당분

- **US1(A1 부분)**: QA가 200을 주면서 JSON `code` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 「`$.code`가 `0000`·`0001` 중 하나」 검사를 걸고 run을 돌리면 — 성공하면 코드가 그 밖인 응답이 리포트에서 실패로 세어진다. 오류율·SLO 판정·통과 응답 시간에도 반영된다. (「본문 검사 실패 N건」 표시는 A2.)
- **US2**: QA가 시나리오를 만들며 미리 실행(또는 운영 모니터 보드 점검)으로 본문 검사가 실패한 행을 열면 — 성공하면 어느 검사 줄이 서버의 어떤 값 때문에 실패했는지 보인다(예: `$.code 값 "E1001"이 [0000, 0001]에 없음`). 이 서버 값은 run 리포트·DB에는 남지 않는다.
- **US4**: QA가 상태 코드는 건드리지 않고 본문 검사만 건 스텝, 또는 상태 코드 방식 단추를 바꾼 스텝으로 run을 돌리면 — 성공하면 서버가 500을 주면 예전처럼 오류로 세어지고(상태 코드 줄이 없으면 「400 이상은 오류」), 상태 코드 방식을 「기본」으로 눌러도 본문 검사 줄은 그대로 남는다. 상태 코드가 `any`여도 본문 검사가 있으면 신뢰도·run 판정 안내가 「검증 없음」 경고를 내지 않는다.
- **US5**: QA가 잘못된 정규식·JSON 경로를 넣었거나, 본문 검사를 모르는 옛 버전 부하기가 섞인 채 run을 시작하려 하면 — 성공하면 에디터에서 그 줄이 빨갛게 표시되고, 서버도 부하를 걸기 **전에** 이유와 함께 거절한다. 모든 요청이 실패로 끝나는 run이나 검사가 조용히 무시되는 run이 만들어지지 않는다.

## Global Constraints

- 본문 줄이 없는 시나리오는 읽고 다시 쓴 YAML·부하 동작·리포트가 지금과 **바이트 같다**(R1). 부하 경로는 본문 줄이 없으면 새 일을 하지 않는다(파싱·할당 0).
- 서버가 보낸 값은 trace 오류 글(미리 실행 화면·모니터 점검 기록의 trace)에만 나간다. run DB·리포트·로그·모니터 사유(벽·`/status`)·준비 구간 실패 글에는 싣지 않는다(R8). 렌더된 변수 값은 어디에도 싣지 않는다 — trace 글의 기대값은 YAML에 적힌 글자 그대로(R2).
- 판정 규칙은 엔진 `checks` 한 곳. 모니터 칸 조건의 결과(통과/실패·사유 글)는 이 슬라이스 전과 같다(R6 동등성).
- 대소문자 무시 = 유니코드 `to_lowercase` 비교(모니터 규칙). 빠른 길은 결과가 같을 때만(R6).
- 상한 숫자는 엔진 `checks::limits` 한 곳 + 공용 픽스처 `testdata/body_check_limits.json`(Rust·UI 테스트가 함께 읽는다): 스텝당 본문 줄 32 · 경로 1–500자 · 글자 값 ≤1,000 코드포인트 · `one_of` 1–64개(원소 ≤1,000자) · 정규식 ≤1,000자 · 정규식 `size_limit` `1 << 20` · trace 글의 받은 값 200자. ADR-0071: 상한은 넓히기만 한다.
- 오류 글 고정 부분: 부하 경로 `body check` · trace `body check #{n}: …`(R2 꼴) · 따옴표 규칙 거부 「값을 따옴표로 감싸세요(예: "0001")」 · 실패 종류 낱말 `body_check` / 한국어 「본문 검사 실패」 · 모니터 사유 `REASON_BODY_CHECK` = 「본문 검사 실패」.
- 화면 문구는 `ko.ts` 경유(ADR-0035). 목업 글자를 그대로 쓴다.
- 커밋·게이트 규칙: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 staged 확인). 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- `tdd-guard`: 테스트를 먼저 쓴다. 새 Rust 파일은 처음부터 `#[cfg(test)] mod tests`를 넣어 만든다. `ui/src`를 건드리는 task는 같은 커밋에 UI 테스트를 둔다.

## Review Focus

1. **손으로 쓴 YAML의 순서·서식**: 본문 줄이 상태 줄 앞에 있거나 주석이 붙은 `assert`에서 상태 코드 단추를 눌러도 본문 줄 노드(주석 포함)가 그대로 남아야 한다 → Task 10 `setStepStatusLines_keeps_body_nodes_and_comments`.
2. **본문이 JSON이 아닌 HTML 오류 화면 + `not_exists`**: fail-closed(실패)여야 한다 → Task 3 판정 표 `not_exists_on_non_json_fails`.
3. **변수 든 기대값이 풀리지 않음**: 부하는 그 줄 실패(VU 생존), 미리 실행은 `unbound_vars`에 이름, 모니터는 「변수 미설정」 → Task 5 `unbound_value_fails_line_vu_survives`, Task 6 `trace_collects_unbound_from_check_values`, Task 7 `monitor_unbound_check_value_is_unbound_reason`.
4. **1 MiB를 넘는 본문**: 미리 실행이 잘린 글자가 아니라 전체 바이트로 판정해 부하와 같은 답 → Task 6 `trace_judges_full_body_over_trace_cap`.
5. **켈빈 K(U+212A)·İ(U+0130)가 든 본문 + ASCII 바늘 + 대소문자 무시**: 빠른 길이 `to_lowercase` 길과 같은 답 → Task 3 `fast_paths_match_lowercase_path`(되돌려 확인 포함).

---

## 파일 지도

| 파일 | 책임 |
|---|---|
| `docs/adr/0071-response-body-check.md` (새) | 결정 기록(A1 절, A2·A3가 절을 더함) |
| `crates/engine/src/checks/mod.rs` (새) | 본문 줄 타입·serde·검증·준비·판정·trace 글 |
| `crates/engine/src/checks/cmp.rs` (새) | 공용 비교 원시 함수(모니터도 부름)·`BodyJson`·대소문자 무시 빠른 길 |
| `crates/engine/src/checks/limits.rs` (새) | 상한 상수 |
| `crates/engine/src/checks/number.rs` (이동) | `crates/controller/src/monitor/number.rs`에서 옮김 |
| `crates/engine/src/scenario.rs` | `Assertion::Body`·`from_yaml` 훑기·`steps_have_body_checks` |
| `crates/engine/src/status_rule.rs` | 상태 줄만 걸러 판정 |
| `crates/engine/src/extract.rs` | 밖에서 읽은 JSON을 받는 `BodyCache` 생성·`*_seeded` 평가 |
| `crates/engine/src/executor.rs` | 부하·trace 판정 자리, `ErrorClass::BodyCheck`, `request_flow_refs` |
| `crates/engine/src/section.rs`·`error.rs` | `KIND_BODY_CHECK`·`EngineError::BodyCheckInvalid` |
| `crates/controller/src/monitor/{check.rs,number.rs}` | 공용 판정기 사용·새 사유·`number` 다시 내보내기 |
| `crates/controller/src/{setup_run.rs,validity.rs,insights.rs}` | 실패 낱말·규칙 2 |
| `crates/controller/src/api/{step_templates.rs,runs.rs}`·`grpc/coordinator.rs` | 422 훑기·run 생성 파싱·옛 부하기 막기 |
| `crates/proto/proto/*.proto`·`crates/worker-core/src/client.rs` | `Register.checks_body = 12` |
| `testdata/{setup_failure_words.json,body_check_limits.json}` | 공용 골든 |
| `ui/src/scenario/{model.ts,bodyCheck.ts(새),statusMode.ts,yamlDoc.ts,store.ts,trust.ts,scanVars.ts,problems.ts,assertLabel.ts}` | 모델·규칙·YAML 쓰기 |
| `ui/src/components/scenario/{AssertEditor.tsx,BodyCheckEditor.tsx(새),Inspector.tsx,FlowOutline.tsx,TestRunPanel.tsx}` | 화면 |
| `ui/src/print/{scenarioFacts.ts,compare/fairness.ts}`·`ui/src/monitor/reasons.ts`·`ui/src/i18n/ko.ts` | 인쇄·비교·사유·문구 |

---

### Task 1: ADR-0071 + `number` 엔진 이동

**Files:**
- Create: `docs/adr/0071-response-body-check.md`, `crates/engine/src/checks/mod.rs`(지금은 `pub mod number;` + 빈 `#[cfg(test)] mod tests {}`), `crates/engine/src/checks/number.rs`(옮김)
- Modify: `crates/engine/src/lib.rs`(`pub mod checks;`), `crates/controller/src/monitor/number.rs`(본문을 `pub use handicap_engine::checks::number::{float_text, number_text};` 한 줄로), 루트 `CLAUDE.md` 「알아둘 결정들」에 0071 한 줄, `docs/adr/README.md` 목록
- Move test: `crates/controller/tests/monitor_number_test.rs` → `crates/engine/tests/number_text_test.rs`(`use handicap_engine::checks::number::…`, 픽스처 경로 `../../testdata/number_text_golden.json` 그대로). 컨트롤러 쪽엔 다시 내보내기 컴파일 테스트 하나(`monitor_number_reexport_compiles`: `handicap_controller::monitor::number::number_text(&serde_json::Number::from(1)) == "1"`)를 같은 파일 이름으로 남긴다.

**Interfaces:**
- Produces: `handicap_engine::checks::number::{number_text(&serde_json::Number) -> String, float_text(f64) -> String}` (시그니처 그대로)

- [ ] **Step 1:** ADR-0071 작성 — 제목 「응답 본문 검사: `assert` 목록의 `body:` 줄 + 판정기 엔진 단일화」. 절: 맥락(200으로 실패를 알리는 서버) · 결정(방법 ①, 상태 규칙은 상태 줄만, 판정기 엔진 단일 원본·모니터 이전, 준비된 검사는 줄 안 `Arc<OnceLock>`, `from_yaml` 뒤 훑기, **상한은 넓히기만 한다 — 옛 run 스냅샷을 읽는 리포트가 조용히 스텝 이름을 잃지 않게**, 옛 부하기는 `Register.checks_body`로 부하 전에 막음) · 기각(② `check_body` 칸, ③ 추출+if) · 결과(옛 앱은 본문 줄 시나리오를 못 읽음 — 릴리즈 노트). 「A2·A3가 절을 더한다」 한 줄.
- [ ] **Step 2:** 테스트 파일 이동(엔진 쪽 새 파일) → `cargo test -p handicap-engine --test number_text_test` 실패(모듈 없음) 확인.
- [ ] **Step 3:** `number.rs` 이동(내용 그대로, 안의 `#[cfg(test)]`도 그대로), 컨트롤러 다시 내보내기.
- [ ] **Step 4:** `cargo test -p handicap-engine --test number_text_test` · `cargo test -p handicap-controller --test monitor_number_test` · `cargo build -p handicap-tui` 통과.
- [ ] **Step 5:** 커밋 `refactor: 숫자 글자(number_text)를 엔진 checks로 옮김 + ADR-0071`.

### Task 2: 본문 줄 모델 — 타입·serde·검증·준비·`from_yaml` 훑기

**Files:**
- Create: `crates/engine/src/checks/limits.rs`, `testdata/body_check_limits.json`
- Modify: `crates/engine/src/checks/mod.rs`, `crates/engine/src/scenario.rs`(`Assertion`·serde `:452`–`:493`·`from_yaml` `:765`·`HttpStep` 도우미), `crates/engine/src/error.rs`(새 변형 + `_` 없는 match 둘: `safe_cause` `:74` → `Some(e.to_string())`, `log_safe_text` `:121` → `"body check invalid"`), `crates/engine/src/section.rs:292`(`classify_engine_error` — 준비 구간에서 이 오류는 나지 않지만 match는 닫아야 한다: `ScenarioParse`·`Histogram`과 같은 갈래), `crates/controller/src/setup_run.rs:218`(`engine_error_variant` → `"body_check_invalid"`) — 네 곳 모두 `grep -rn 'EngineError::Histogram' crates --include='*.rs'`로 다시 찾는다
- Modify: `crates/engine/src/extract.rs`의 `jsonpath_is_simple_allowlist`·거부 목록 테스트가 쓰는 경로 배열을 `testdata/jsonpath_simple_cases.json`(`{"simple":[…],"not_simple":[…]}`)으로 옮겨 그 파일을 읽게 한다(Task 10의 TS 이식이 같은 파일을 읽는다)
- Test: `crates/engine/src/checks/mod.rs` 안 `#[cfg(test)]`, `crates/engine/tests/body_check_yaml.rs`(새)

**Interfaces:**
- Produces:
  - `pub enum CheckOp { Exists, NotExists, NotEmpty, Empty, Eq, Ne, Contains, NotContains, OneOf, NotOneOf, Matches, NotMatches, Gt, Gte, Lt, Lte }` — `#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)] #[serde(rename_all = "snake_case")]`; `CheckOp::{allows_body_text(self) -> bool, value_kind(self) -> ValueKind, allows_ignore_case(self) -> bool, allows_trim(self) -> bool}` — R1 표 그대로.
  - `pub enum CheckValue { One(String), List(Vec<String>) }`
  - `pub struct BodyCheckSpec { pub path: Option<String>, pub op: CheckOp, pub value: Option<CheckValue>, pub ignore_case: bool, pub trim: bool }`
  - `pub struct BodyCheck { spec: BodyCheckSpec, prepared: Arc<OnceLock<Result<Prepared, String>>> }` — `PartialEq`·`Eq`·`Serialize`·`Debug`는 `spec`만(손으로), `Clone`은 `Arc` 복제. `BodyCheck::new(spec) -> Self`, `spec(&self) -> &BodyCheckSpec`, `pub(crate) fn prepared(&self) -> Result<&Prepared, &str>`(없으면 그 자리에서 준비 — `Prepared`가 `pub(crate)`라 이 메서드도 `pub(crate)`, `private_interfaces` lint).
  - `Assertion::Body(BodyCheck)`; `HttpStep::body_checks(&self) -> impl Iterator<Item = &BodyCheck>`; `pub fn steps_have_body_checks(steps: &[Step]) -> bool`(loop·if·parallel 안 포함 — 준비 스텝은 호출자가 `setup_steps()`로 따로 넘긴다, lib.rs 다시 내보내기).
  - `pub fn prepare_steps(steps: &[Step]) -> Result<(), EngineError>` — 모든 http 스텝(중첩 포함)을 훑어 줄마다 검증·준비, 첫 오류를 `EngineError::BodyCheckInvalid(String)`로.
  - `EngineError::BodyCheckInvalid(String)` `#[error("{0}")]`; `safe_cause` → `Some(e.to_string())`(적힌 글자뿐, 값 없음).
  - `limits.rs`: `MAX_BODY_CHECKS_PER_STEP: usize = 32`, `MAX_CHECK_PATH_CHARS: usize = 500`, `MAX_CHECK_VALUE_CHARS: usize = 1000`, `MAX_ONE_OF_ITEMS: usize = 64`, `MAX_REGEX_CHARS: usize = 1000`, `REGEX_SIZE_LIMIT: usize = 1 << 20`, `MAX_SHOWN_ACTUAL_CHARS: usize = 200`.

- [ ] **Step 1: YAML 왕복 테스트**(`tests/body_check_yaml.rs`):
  - `roundtrip_body_lines`: spec R1의 예 YAML(상태 줄 + 본문 줄 셋, `response_charset` 줄은 빼고) → `from_yaml` → `to_yaml` → `from_yaml` 같은 값; 출력에 `ignore_case: false`·`trim: false`가 없다.
  - `no_body_lines_yaml_byte_identical`: 기존 픽스처(`crates/engine/tests/` 아래 assert가 있는 시나리오 하나)를 `from_yaml`→`to_yaml`한 결과가 이 슬라이스 전 출력과 같다 — 기대값은 Step 3 전에 실제로 돌려 얻은 글자를 테스트에 박는다.
  - `unquoted_number_value_rejected`: `value: 0001` → 오류 글에 `값을 따옴표로 감싸세요(예: "0001")`; `value: ["0000", 1]`도 같은 글; `value: true`·`value: null`도 같은 글.
  - `gt_accepts_number`: `{path: $.n, op: gt, value: 5}` 통과, `spec().value == Some(One("5"))`.
  - `unknown_key_rejected`: `{op: contains, value: "x", foo: 1}` 실패.
  - `empty_value_is_null_rejected`: `value:`(빈 = null) → 따옴표 글.
  - `proptest_string_values_roundtrip`(`proptest`, `tests/proptests.rs` 꼴): 임의 글자(제어 문자·`:`·`#`·`"`·`'`·앞뒤 공백·`0001`·`true`·`~`·여러 줄 포함) `value`·목록 원소·경로로 만든 줄을 `to_yaml` → `from_yaml` → 같은 `spec`. `maybe_strip_think`·준비 나눠 쓰기가 `to_yaml`로 다시 쓰므로, 여기서 따옴표가 빠지면 run 전체가 부하기에서 읽기 실패한다(검증 표 상한을 넘는 입력은 생성기에서 뺀다).
- [ ] **Step 2: 검증 표 테스트**(`checks` 안 `#[cfg(test)]` — `Prepared`·`prepared()`가 `pub(crate)`라 바깥 `tests/`에서는 못 부른다) — 각 행은 `prepare_steps`의 오류 글이 스텝 이름·id·「N번째 줄」과 아래 사유를 담는지:

  | 입력 | 사유 글(정확히) |
  |---|---|
  | 본문 전체 + `eq` | `「같음」은 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요` (op 화면 이름은 R1 표) |
  | `exists` + `value` | `이 비교에는 값을 적지 않습니다` |
  | `eq` 값 없음 | `값이 필요합니다` |
  | `one_of` + 글자 하나 / `eq` + 목록 | `목록 중 하나·목록에 없음은 목록으로, 나머지는 글자 하나로 적습니다` |
  | `exists` + `ignore_case: true` | `이 비교에는 「대소문자 무시」를 쓸 수 없습니다` |
  | `gt` + `trim: true` | `이 비교에는 「앞뒤 공백 무시」를 쓸 수 없습니다` |
  | 경로 `""`·501자 | `JSON 경로는 1–500자여야 합니다` |
  | 경로 `$[` | `JSON 경로를 읽을 수 없습니다` |
  | 경로 `$..a..b`·`$[?@.a]`·`$[0,1]` | `이 JSON 경로 문법은 쓸 수 없습니다(필터·여러 선택·`..` 두 번 이상)` (`jsonpath_is_simple` 거짓 — `$..a`는 통과) |
  | 값 1,001자(코드포인트) | `값은 1,000자까지입니다` |
  | `one_of` 0개·65개 | `목록은 1–64개여야 합니다` |
  | `contains` + `""` | `「포함」·「포함하지 않음」의 값은 비울 수 없습니다` |
  | `matches` + `(` | `정규식을 읽을 수 없습니다: {regex::Error Display의 마지막 비지 않은 줄}` (첫 줄 `regex parse error:`는 정보가 없다) |
  | `matches` + 1,001자 | `정규식은 1,000자까지입니다` |
  | `gt` + `"abc"`(변수 없음) | `크다·작다 비교의 값은 숫자여야 합니다` |
  | `gt` + `"{{n}}"` | 통과(요청마다 판정) |
  | 본문 줄 33개 | `본문 검사는 스텝마다 32줄까지입니다` |

  오류 글 꼴: `본문 검사 오류 — 스텝 「{name}」({id}) {n}번째 줄: {사유}` (줄 번호는 그 스텝 본문 줄 중 1부터).
  - `nested_steps_are_walked`: 준비 스텝·loop `do`·if `then`/`elif`/`else`·parallel 분기 안 잘못된 줄이 각각 `from_yaml` 오류.
  - `lazy_prepare_failure_always_fails`: `BodyCheck::new(잘못된 spec)`(훑기 안 거침)의 `prepared()`가 `Err`.
  - `limits_match_shared_fixture`: `testdata/body_check_limits.json`(`{"max_per_step":32,"path_max":500,"value_max":1000,"one_of_max":64,"regex_max":1000,"regex_size_limit":1048576,"shown_actual_max":200}`)과 상수 대조.
- [ ] **Step 3: 구현.** serde: `Assertion` visitor가 키 `status`|`body`를 받고(`unknown_field(other, &["status", "body"])`), `body` 안은 손으로 쓴 map visitor — 키를 모두 모은 뒤 op를 보고 `value` 모양을 판정(숫자는 `Gt|Gte|Lt|Lte`일 때만 그 글자로, 그 밖은 따옴표 규칙 글). 직렬화 키 순서 `path, op, value, ignore_case, trim`, `false`·`None`은 쓰지 않는다. `Prepared`는 `pub(crate)`: 경로(컴파일된 `serde_json_path::JsonPath`), 기대값 목록(줄마다 `Static { raw: String, norm: String, num: Option<f64> }` 또는 `Template(String)` — `{{`·`${` 포함 여부로), 정규식(`regex::RegexBuilder::new(v).size_limit(REGEX_SIZE_LIMIT).case_insensitive(ignore_case).build()`), 크다/작다 기대 숫자. `norm` = `trim`이면 앞뒤 공백 제거, `ignore_case`면 `to_lowercase`. `from_yaml` = `let sc: Scenario = serde_yaml::from_str(s)?; prepare_steps(sc.setup_steps())?; prepare_steps(&sc.steps)?; Ok(sc)`.
- [ ] **Step 4:** `cargo build --workspace --tests` 0 오류 → `cargo test -p handicap-engine` · `cargo test -p handicap-controller setup_run` 통과(`Assertion` match가 있는 곳은 컴파일러가 알려 준다: 지금은 `status_rule.rs`가 `Status`만 보므로 `Body`는 Task 4가 거른다; 이 task에서는 컴파일되도록 `Assertion::Body(_)` 갈래를 「상태 판정에서 건너뜀」으로 둔다 — Task 4 테스트가 그 동작을 고정).
- [ ] **Step 5:** 커밋 `feat(engine): 본문 검사 줄 모델·검증·준비 (A1)`.

### Task 3: 공용 판정기 — 비교 원시 함수·`BodyJson`·빠른 길·줄 판정·trace 글

**Files:**
- Create: `crates/engine/src/checks/cmp.rs`
- Modify: `crates/engine/src/checks/mod.rs`, `crates/engine/src/extract.rs`(`ParsedBody`·`BodyCache::from_seed`·`*_seeded`)
- Test: 두 파일 안 `#[cfg(test)]`(`judge_body`·`CheckValues`·`ParsedBody`가 `pub(crate)`라 판정 표·trace 글 테스트도 `checks/mod.rs` 안에 둔다)

**Interfaces:**
- Produces (`checks::cmp`, `pub` — 모니터가 부른다):
  - `pub struct CmpOpts { pub ignore_case: bool, pub trim: bool }`
  - `pub struct Got<'a> { pub text: Cow<'a, str>, pub num: Option<f64>, pub empty_container: bool }`; `pub fn got_from_json(v: &serde_json::Value) -> Got<'static>` — 숫자 `number_text`, 그 밖 `extract::stringify`; `empty_container`는 모니터 `actual_value` `:338`–`:347` 규칙 그대로(`[]`·`{}`·`"[]"`·`"{}"`). `null`의 글자는 `stringify` 그대로(`""`) → `not_empty` 실패.
  - `pub fn parse_finite(s: &str) -> Option<f64>`(모니터 `config.rs:109`에서 옮김, 컨트롤러는 다시 내보냄)
  - `pub fn eq_passes(got: &Got, expected_raw: &str, expected_norm: &str, expected_num: Option<f64>, opts: CmpOpts) -> bool` — 수 비교 규칙 R2(받은 값이 JSON 숫자이고 기대값이 유한한 숫자면 `==`), 아니면 `norm(got) == expected_norm`.
  - `pub fn contains_passes(hay: &str, needle_raw: &str, needle_norm: &str, opts: CmpOpts) -> bool` — 빠른 길 셋(R6).
  - `pub fn order_passes(op: CheckOp, got_text: &str, expected: f64) -> bool` (`gt`…`lte`, 받은 값이 유한한 숫자로 안 읽히면 거짓)
  - `pub fn normalize(s: &str, opts: CmpOpts) -> Cow<'_, str>` (= 모니터 `normalize_cmp`)
  - `pub struct BodyJson<'a> { shallow: Cow<'a, Value>, nested: OnceCell<Option<Value>> }` — `parse(text: &str) -> Option<BodyJson<'static>>`(= `parse_body_json`, 모니터용 소유), `borrowed(v: &'a Value) -> Self`(부하 경로 — 복사 없음), `find(&self, p: &JsonPath) -> Option<&Value>`(얕게 먼저, 없을 때만 `unwrap_nested(&shallow)` 사본 — `OnceCell`), `path_first(&self, path: &str) -> Option<Value>`(모니터 호환, 문자열 경로).
  - **얕은 값의 뜻(고정)**: 날 파싱 결과의 뿌리가 감싼 JSON 글자로 풀리면 그 푼 값, 아니면 날 파싱 결과 — 모니터 `parse_body_json`(`json_unwrap.rs:26`)과 같다. `ParsedBody::shallow()`가 이 값을 돌려준다.
- Produces (`checks`, `pub(crate)` — executor가 부른다):
  - `pub(crate) enum CheckValues<'a> { Ctx(&'a TemplateContext<'a>), Pre(&'a [Vec<String>]) }` — 변수 든 기대값을 요청마다 너그럽게(`render_lenient`) 풀거나, trace가 미리 푼 값을 줄 순서로 받는다.
  - `pub(crate) struct CheckFailure { pub line: usize /* 1부터 */, pub detail: Option<String> }`
  - `pub(crate) fn judge_body<'s>(checks: impl Iterator<Item = &'s BodyCheck>, body: &[u8], parsed: &ParsedBody, values: CheckValues<'_>, detail: bool) -> Option<CheckFailure>` — 적힌 순서, 처음 실패에서 멈춤. 본문 전체 글자는 `String::from_utf8_lossy(body)`(빌림). 경로 줄은 `parsed.shallow(body)`(첫 경로 줄에서 한 번 파싱)를 `BodyJson::borrowed`로 감싸 찾는다 → JSON 아님이면 그 줄 실패(`not_exists` 포함). `prepared()`가 `Err`면 그 줄 실패.
- Produces (`extract`): `pub(crate) struct ParsedBody`(`new()`, `shallow(&self, body: &[u8]) -> Option<&Value>`, 내부에 날 파싱 결과 `Result<Value, String>`(오류 = `e.to_string()`)와 뿌리 풀기 결과), `BodyCache::from_seed(extracts, ParsedBody)`, `pub(crate) fn evaluate_seeded`·`evaluate_lenient_seeded`·`evaluate_with_defaults_seeded`(기존 세 `pub fn`은 `ParsedBody::new()`로 위임 — 바깥 API 그대로).

- [ ] **Step 1: 판정 표 테스트**(`checks/mod.rs` 안, 줄 하나 + 본문 → 통과/실패): 각 op × 대상 × 옵션 대표값. 반드시 들어갈 행:
  - `one_of_codes`: `{"code":"0001"}` 통과, `{"code":"E1001"}` 실패.
  - `not_exists_on_non_json_fails`: 본문 `<html>err</html>`, `{path: $.error, op: not_exists}` → 실패. `{}` → 통과.
  - `first_value_wins`: `$.a[*]`, `{"a":["x","y"]}`, `eq "x"` 통과·`eq "y"` 실패.
  - `shallow_first_then_nested`: 바깥에 `$.d`가 있고 안쪽 감싼 JSON에도 같은 경로가 있으면 바깥 값; 바깥에 없을 때만 안쪽.
  - `numeric_eq`: `{"n":1.0}` + `eq "1"` 통과; `{"c":"0000"}` + `eq "0"` 실패.
  - `empty_rules`: `null`·`[]`·`{}`·`"[]"`·`"{}"`·`""` → `empty` 통과·`not_empty` 실패.
  - `order_ops`: `{"n":5}` `gte "5"` 통과, `{"n":"abc"}` `gt "1"` 실패.
  - `regex_anywhere`: 본문 `xx Error 42 yy` + `matches "Error\\s+\\d+"` 통과, `not_matches` 실패; `ignore_case`로 `error` 통과.
  - `trim_both_sides`: `{"m":" ok "}` + `eq " ok"` + `trim` 통과.
  - `unbound_value_is_empty`: 기대값 `{{x}}`(ctx에 없음) + `eq` + 받은 값 `"a"` → 실패(패닉·Err 없음).
  - `string_wrapped_root`: 본문 `"{\"code\":\"0000\"}"`(뿌리가 감싼 JSON 글자) + `$.code eq "0000"` → 통과(Task 6·7에서 trace·모니터도 같은 본문으로 통과를 단언).
  - `stops_at_first_failure`: 줄 셋 중 둘째 실패 → `line == 2`, 셋째 줄 정규식은 평가하지 않는다(셋째에 잘못 준비된 줄을 두고 2가 나오는지).
- [ ] **Step 2: trace 글 테스트** — `detail: true`일 때 글이 정확히:
  - `body check #1: $.code "E1001" not in ["0000", "0001"]`
  - `body check #2: body contains "Exception"` (본문 전체 대상은 받은 값을 싣지 않는다)
  - `body check #1: $.orderId "A-9" != "{{orderId}}"` (기대값은 적힌 글자 — ctx에 `orderId=A-1`이 있어도 `A-1`이 글에 없음을 단언)
  - `body check #1: $.code missing` · `body check #1: body not JSON` · `body check #1: $.x present "1"`(not_exists) · `$.x empty`(not_empty) · `$.x "v" not empty`(empty) · `$.x "a" == "a"`(ne) · `$.x "a" does not contain "b"` · `$.x "a" contains "a"`(not_contains, 경로) · `$.code "0000" in ["0000"]`(not_one_of) · `$.x "a" does not match /b/` · `body matches /Err/`(not_matches) · `$.n "3" not > 5` (`not >=`·`not <`·`not <=`).
  - 받은 값과 기대값 글자(목록은 `["a", "b"]` 꼴 전체)는 각각 `MAX_SHOWN_ACTUAL_CHARS`자(코드포인트)에서 자르고 `…` — 모니터 점검 기록이 `error`를 `limit_kb` 예산 밖에서 저장하므로 기대값 목록(최대 64 × 1,000자)도 묶는다. 따옴표는 Rust `{:?}`(한글 그대로, 제어 문자만 이스케이프). 테스트 `detail_text_is_bounded`: 1,000자 원소 64개 목록 → 글 길이 ≤ 500자.
  - `detail: false`면 `detail == None`(부하 경로는 글을 만들지 않는다).
- [ ] **Step 3: 빠른 길 동등성 + 전수 테스트**(`cmp.rs` 안):
  - `fast_paths_match_lowercase_path`: 바늘 × 본문 생성 표(ASCII·한글·`ß`·`İ`·`K`(U+212A)·`Σ`/`ς`·빈 글자·숫자·혼합) 모든 조합에서 `contains_passes(…, ignore_case)` == `normalize(hay).contains(normalize(needle))`. **되돌려 확인**: ASCII 빠른 길의 U+212A·U+0130 검사를 지우면 이 테스트가 RED인지 실행해 보고 원복(결과를 커밋 메시지에 한 줄).
  - `caseless_chars_never_appear_as_lowercase_of_other` · `only_kelvin_and_dotted_i_lower_into_ascii`: `char::MIN..=char::MAX` 전체를 돌며 전제 둘을 확인(R6). 1초 넘게 걸리면 `#[cfg_attr(debug_assertions, ignore)]`로 release 전용으로 두고 Task 13에서 손으로 돌린다 — 그 결정을 테스트 주석에 적는다.
- [ ] **Step 4: 추출 불변 테스트**: `seeded_extract_matches_unseeded` — `testdata/nested_json_vectors.json`의 본문·경로 전부에서 `evaluate`·`evaluate_lenient`·`evaluate_with_defaults`와 각 `*_seeded`(같은 본문으로 미리 `shallow()`를 부른 `ParsedBody`)의 결과·오류 글이 같다. 비 JSON 본문의 오류 글 `body not JSON: …`도 같다.
- [ ] **Step 5: 구현.** `contains_passes`(ignore_case):
  ```text
  needle_norm 의 모든 char c 가 c.to_lowercase()==[c] && c.to_uppercase()==[c] && c != '\u{307}'  → hay.contains(needle_raw 를 trim 규칙 적용한 것)
  else if needle 이 ASCII 이고 hay 에 '\u{212A}' '\u{130}' 이 없음 → ASCII 대소문자 무시 부분 문자열 검색(바이트 창, 할당 없음)
  else → normalize(hay).contains(needle_norm)
  ```
  `trim`은 받은 값에만 앞뒤 공백 제거(바늘은 `norm`에 이미 반영).
- [ ] **Step 6:** `cargo test -p handicap-engine` 통과 + `cargo test -p handicap-engine --release --test nested_json_depth` 통과.
- [ ] **Step 7:** 커밋 `feat(engine): 본문 검사 판정기·JSON 한 번 읽기 (A1)`.

### Task 4: 상태 코드 규칙은 상태 코드 줄만 (R3)

**Files:**
- Modify: `crates/engine/src/status_rule.rs`
- Test: 같은 파일 `#[cfg(test)]`, `crates/engine/tests/assertions.rs`

**Interfaces:**
- Consumes: `Assertion::Body` (Task 2)
- Produces: `judge_status`·`status_unchecked`·`status_error_text` 시그니처 그대로, 뜻만 「상태 줄이 없으면 기본 규칙」. 새 `pub fn has_body_checks(asserts: &[Assertion]) -> bool`(lib.rs 다시 내보내기).

- [ ] **Step 1:** 테스트 — `body_only_step_uses_default_rule`(본문 줄만 + 500 → `DefaultRule`·글 `status 500 (>= 400)`) · `body_lines_do_not_affect_unchecked`(`[any, body]` → `status_unchecked` 참, `[body]` → 거짓) · `codes_plus_body`(`[200, body]` + 200 → 통과) · 엔진 통합 `body_only_step_500_is_http_status`(wiremock 500, 본문 줄 `{op: not_contains, value: "x"}` → `ErrorClass::HttpStatus`).
- [ ] **Step 2:** RED 확인 → 구현(세 함수가 `Assertion::Status`만 걸러 쓴다) → GREEN.
- [ ] **Step 3: 되돌려 확인**: 거르기를 지우면(본문 줄을 「줄 있음」으로 세면) `body_only_step_uses_default_rule`가 RED인지 실행, 원복.
- [ ] **Step 4:** 커밋 `feat(engine): 상태 코드 규칙은 상태 코드 줄만 본다 (R3)`.

### Task 5: 부하 경로 판정 + 실패 종류 `body_check`

**Files:**
- Modify: `crates/engine/src/executor.rs`(`ErrorClass` `:157`, `execute_step_with` 상태 판정 `:379` 뒤·추출 `:393` 앞), `crates/engine/src/section.rs`(`KIND_BODY_CHECK`·`SECTION_FIXED_FAILURE_KINDS` 7→8·매핑 `:364`–`:370`·테스트 `failure_kind_list_matches_wire_strings`), `crates/controller/src/setup_run.rs`(`failure_word`), `testdata/setup_failure_words.json`(`labels`에 `"body_check": "본문 검사 실패"`), `ui/src/i18n/ko.ts`(준비 실패 낱말 `:1703`– 근처에 `body_check: "본문 검사 실패"`)
- Test: `crates/engine/tests/body_check_exec.rs`(새), `section.rs` 테스트, `setup_run.rs` 골든 테스트, `ui/src/i18n/__tests__/setupFailureWords.test.ts`(기존 — JSON을 읽으므로 고칠 것 없음, RED→GREEN으로 쓰인다)

**Interfaces:**
- Consumes: `checks::judge_body`, `ParsedBody`, `*_seeded` (Task 3)
- Produces: `ErrorClass::BodyCheck`, `pub const KIND_BODY_CHECK: &str = "body_check"`.

- [ ] **Step 1:** 엔진 테스트(wiremock, `execute_step_with`):
  - `body_check_fails_200` → `error == Some("body check")`, `error_class == Some(BodyCheck)`, `status == 200`.
  - `status_failure_skips_body_check`: 500 + 본문 줄(통과할 내용) → `HttpStatus`.
  - `body_check_failure_skips_extract`: 본문 줄 실패 + 추출 → `extracted` 비어 있음.
  - `unbound_value_fails_line_vu_survives`: 기대값 `{{missing}}` → `Ok(outcome)`·`BodyCheck`(Err 아님).
  - `no_body_lines_no_parse`: 본문 줄 없음 + 추출 없음 + 본문이 JSON 아님 → 오류 없음(파싱 안 함).
  - `while_body_check_failure_counts_error`: `while` loop 본문 스텝에서 본문 검사 실패 → 오류 집계 + 너그러운 추출 규칙(기존 상태 실패 테스트 `tests/loop_*.rs`의 상태 실패 사례를 본문 실패로 복제).
  - `setup_section_kind`: 준비 스텝 본문 검사 실패 → 준비 통계 실패 종류 `body_check`.
- [ ] **Step 2:** 컨트롤러 골든 RED(`cargo test -p handicap-controller setup_failure`) · UI `pnpm test setupFailureWords` RED 확인.
- [ ] **Step 3:** 구현 — 상태 판정 뒤 `if error.is_none() && step.body_checks().next().is_some()`에서 `judge_body(…, CheckValues::Ctx(ctx), false)`; 실패면 `error = Some("body check".into())`, `error_class = Some(ErrorClass::BodyCheck)`. 추출은 같은 `ParsedBody`를 `*_seeded`로 넘긴다(본문 줄이 없으면 기존 함수 그대로 — 바이트 같은 경로). `section.rs` 매핑 `(None, Some(ErrorClass::BodyCheck)) => KIND_BODY_CHECK`. `failure_word`에 `"body_check" => "본문 검사 실패"`. `ko.ts` 낱말.
- [ ] **Step 4:** `cargo test -p handicap-engine` · `cargo test -p handicap-controller setup_` · `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 5:** 커밋 `feat: 부하 경로 본문 검사 판정 + 실패 종류 body_check (A1)`.

### Task 6: 미리 실행(trace) 경로 + 요청 단위 생성 변수

**Files:**
- Modify: `crates/engine/src/executor.rs`(`RenderedTrace` `:605`·`render_traced`·`send_rendered_trace` `:699` 상태 판정 `:784` 뒤·`request_flow_refs` `:521`), `crates/engine/src/reqgen.rs:54`, `crates/engine/src/setup_bundle.rs:138`
- 이유: `request_flow_refs`는 `setup_used_names`(`setup_bundle.rs:138`) → 컨트롤러 `prep_bindings`(`setup_share.rs:77`)로도 흘러, 준비 스텝 본문 검사 값에만 쓴 데이터셋 열이 「준비 바인딩」이 된다. UI 거울(`setupUsedVars.ts` — RunDialog `setupShareView.ts`·`fairness.ts:184`가 씀)과 공용 골든 행은 UI 모델이 `body` 줄을 아는 Task 10에서 바꾼다(여기서 골든에 넣으면 `setupUsedVars.test.ts:30`의 `parseScenarioDoc`이 실패하고 `:28` `toHaveLength(12)`가 깨진다). 이 task 커밋은 Rust만.
- Test: `crates/engine/tests/body_check_trace.rs`(새), `reqgen.rs` 테스트

**Interfaces:**
- Produces: `RenderedTrace.check_values: Vec<Vec<String>>`(본문 줄마다 `render_collecting`으로 푼 기대값; 변수 없는 줄은 빈 `Vec` — 준비된 값을 쓴다), `request_flow_refs(step: &HttpStep, dummy_env, index)`(첫 인자가 `&Request`→`&HttpStep`).

- [ ] **Step 1:** 테스트:
  - `trace_error_text_line_and_value`: `{"code":"E1001"}` → 행 `error == "body check #1: $.code \"E1001\" not in [\"0000\", \"0001\"]"`.
  - `trace_judges_full_body_over_trace_cap`: 1 MiB + 10바이트 본문, 끝에 `NEEDLE` → `contains "NEEDLE"` 통과(오류 없음)·`response.body_truncated == true`.
  - `trace_collects_unbound_from_check_values`: 기대값 `{{tok}}`(미정의) → 행 `unbound_vars`에 `tok`.
  - `trace_error_has_no_rendered_value`: ctx `orderId=SECRET-1` → 글에 `SECRET-1` 없음, `{{orderId}}` 있음.
  - `trace_equals_load_verdict`: Task 5의 판정 표 본문들에서 trace 통과/실패 == 부하 통과/실패.
  - `matches_value_not_rendered`: 정규식 `\{\{x\}\}`는 렌더하지 않는다(trace `unbound_vars` 비어 있음).
  - `reqgen`: `refresh: request` 변수 `{{rid}}`를 본문 검사 값에만 쓴 스텝 → `request_flow_refs`가 `rid`를 대상으로 센다.
  - `trace_string_wrapped_root`: Task 3 `string_wrapped_root` 본문으로 trace도 통과.
  - `setup_bundle.rs` 안 테스트: 준비 스텝 본문 줄 값 `{{a}}`만 쓴 시나리오 → `setup_used_names`에 `a`; `op: matches, value: "{{b}}"` → `b` 없음.
- [ ] **Step 2:** RED → 구현(`render_traced`가 `matches` 계열이 아닌 줄의 템플릿 값을 `render_collecting`으로 풀어 `check_values`에 담고 `unbound_vars`에 합침; `send_rendered_trace`는 잘리지 않은 `body_bytes`로 `judge_body(…, CheckValues::Pre(&rendered.check_values), true)`, 실패면 `error = Some(detail)`, 추출은 seeded) → GREEN. `StepTrace`에 칸을 더하지 않는다.
- [ ] **Step 3:** `cargo test -p handicap-engine` · `cargo build -p handicap-tui` 통과.
- [ ] **Step 4:** 커밋 `feat(engine): 미리 실행 본문 검사 판정·오류 글 + 준비 사용 변수 (A1)`.

### Task 7: 모니터 — 공용 판정기 사용 + 「본문 검사 실패」 사유

**Files:**
- Modify: `crates/controller/src/monitor/check.rs`(`value_text` `:93`·`BodyJson` `:290`·`Actual`·`actual_value` `:324`·`normalize_cmp`·`op_passes`·`classify` `:561`·`REASON_*` `:28`–`:47`), `crates/controller/src/monitor/config.rs`(`parse_finite` → 엔진 다시 내보내기; `one_of_candidates`는 그대로 컨트롤러에), `ui/src/monitor/reasons.ts`
- Test: `check.rs` 안 `mod reference`(옛 코드 사본) + 동등성 테스트, `ui/src/monitor/__tests__/reasons.test.ts`

**Interfaces:**
- Consumes: `checks::cmp::{CmpOpts, Got, got_from_json, eq_passes, contains_passes, order_passes, normalize, parse_finite, BodyJson}` (Task 3)
- Produces: `pub const REASON_BODY_CHECK: &str = "본문 검사 실패";`

- [ ] **Step 1: 사본 + 동등성 테스트.** `#[cfg(test)] mod reference`에 지금의 `value_text`·`BodyJson`·`Actual`·`actual_value`·`normalize_cmp`·`op_passes`를 그대로 옮겨 두고, `equivalence_all_sources_ops_options`: `ConditionSource` 4 × `ConditionOp` 10 × `ignore_case`/`trim` 4 × 입력(ASCII·한글·`ß`·`İ`·`K`(U+212A)·`Σ`/`ς`·빈 글자·숫자 글자·JSON 숫자 `1.0`/`1e21`·중첩 감싼 JSON·뿌리가 감싼 JSON 글자(`"{\"code\":\"0000\"}"`)·잘린 본문(`body_truncated`)·JSON 아님)에서 `eval_conditions` 결과(통과/실패·사유 글)가 사본과 같다.
- [ ] **Step 2: 새 사유 테스트**: `classify_body_check`(오류 글 `body check #1: …` → `REASON_BODY_CHECK`) · `monitor_body_check_reason_has_no_value`(사유 글 = `본문 검사 실패` + 기존 스텝 이름 꼴, 받은 값 없음) · `monitor_unbound_check_value_is_unbound_reason`(기대값 `{{tok}}` 미정의 → `REASON_UNBOUND_VAR`) · `record_body_unchanged_on_body_check_failure`(본문 검사가 실패한 점검의 `build_record_body` 응답 본문 == 서버 본문). UI: `reasons.test.ts`에 「본문 검사 실패」가 후보에 든다는 줄.
- [ ] **Step 3:** 구현 — `actual_value`는 `BodyText`에서 `resp.body`를 빌린다(`Cow::Borrowed`), `Body`는 엔진 `BodyJson`·`got_from_json`; `op_passes`는 `ConditionOp`→엔진 함수 매핑(`OneOf`는 `one_of_candidates(&c.value)` 각각 `eq_passes`). `classify`: 잘못된 헤더 → 상태 코드 → **`err.starts_with("body check")` → `REASON_BODY_CHECK`** → `read body:` → `REASON_EXTRACT`. `reasons.ts` 후보에 「본문 검사 실패」.
- [ ] **Step 4:** `cargo test -p handicap-controller monitor` · `cargo test -p handicap-tui` · UI 게이트 통과.
- [ ] **Step 5:** 커밋 `refactor(monitor): 칸 조건이 엔진 판정기를 쓴다 + 본문 검사 실패 사유 (A1)`.

### Task 8: 컨트롤러 검증 자리 — 스텝 템플릿 422 · run 판정 안내 규칙 2

**Files:**
- Modify: `crates/controller/src/api/step_templates.rs:84`(`validate_steps_yaml`), `crates/controller/src/insights.rs`(`:752` `http_step_status_unchecked` 옆에 `http_step_unvalidated`), `crates/controller/src/validity.rs:171`(규칙 2), `crates/controller/src/monitor/board_file.rs:329`–`:335`(`BodyCheckInvalid(m)`이면 detail = `m` — 지금은 `ScenarioParse` 밖이 모두 「YAML 형식이 올바르지 않습니다」로 뭉개진다)
- Test: `crates/controller/tests/step_templates_api_test.rs`, `validity.rs` 안 테스트

**Interfaces:**
- Consumes: `handicap_engine::checks::prepare_steps`, `handicap_engine::has_body_checks`
- Produces: `pub(crate) fn http_step_unvalidated(steps: &[Step], id: &str) -> bool` = 상태 미확인 && 본문 줄 없음.

- [ ] **Step 1:** 테스트 — `template_with_bad_body_check_is_422`(정규식 `(` → 422, 본문에 `본문 검사 오류`) · `scenario_save_bad_body_check_is_400`(시나리오 저장 — `from_yaml` 경로로 이미 걸림을 확인만) · `test_run_bad_body_check_is_422` · `rule2_any_plus_body_is_validated`(본문 줄 + `any` 스텝만 → `no_response_validation` 없음) · `rule2_any_only_still_warns` · `board_import_bad_body_check_shows_reason`(가져오기 오류 글에 `본문 검사 오류 — 스텝` 포함) · `status_unchecked_errors_unchanged`(`any` + 본문 줄 스텝이 4xx를 내면 `status_unchecked_errors`가 그대로 나온다).
- [ ] **Step 2:** RED → 구현(`validate_steps_yaml`이 파싱 뒤 `prepare_steps(&steps).map_err(|e| ApiError::Unprocessable(e.to_string()))?`; 규칙 2가 `http_step_unvalidated`) → GREEN.
- [ ] **Step 3:** `Scenario`·`Step`을 `from_yaml` 말고 읽는 자리 확인 — `grep -rn 'serde_yaml::from_str' crates --include='*.rs'` 결과 중 테스트가 아닌 자리는 `step_templates.rs:84`뿐임을 다시 실행해 확인하고 plan의 청구 장부와 다르면 STOP.
- [ ] **Step 4:** 커밋 `feat(controller): 스텝 템플릿 본문 검사 검증·판정 안내 규칙 2 (A1)`.

### Task 9: 옛 부하기 막기 — `Register.checks_body = 12`

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(`Register` `:24`–`:36`, 마지막 칸 `accepts_setup_bundles = 11` `:35` 뒤에 `bool checks_body = 12;`), `crates/worker-core/src/client.rs:203`(`checks_body: true`), `crates/controller/src/grpc/coordinator.rs`(`WorkerCaps` `:115`+`CURRENT`, `PendingAssignment` `:99`에 `pub checks_body: bool`, `reject_old_worker` `:2219`, 새 `pool_workers_without_body_checks`(`:1203` 옆), 새 `old_worker_body_check_message`(`:2561` 옆), 등록 자리의 `WorkerCaps` 채우기 `:882`·`:2763`), `crates/controller/src/api/runs.rs`(`spawn_run` `:903`에서 `runs::insert` 전 파싱, `build_launch`에 인자, `pool_old_worker_violation` `:677`에 `checks_body`), 모든 `Register {`·`WorkerCaps {`·`PendingAssignment {` 리터럴(컴파일러가 알려 줌 — 테스트 포함)
- Test: `coordinator.rs` 안(`reject_old_worker_fails_body_run_only` `:10007` 옆), `crates/controller/tests/`의 풀 테스트 하나(`setup_share_run_test.rs` 꼴), `crates/worker-core/src/client.rs:1084` 옆

**Interfaces:**
- Consumes: `handicap_engine::steps_have_body_checks` (Task 2)
- Produces: `pub fn old_worker_body_check_message(worker_ids: &[String]) -> String` = `format!("부하기 {subject} 옛 버전이라 응답 본문 검사를 할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄을 빼고 실행하세요")`; `CoordinatorState::pool_workers_without_body_checks(&self, ids: &[String]) -> Vec<String>`(정렬).

- [ ] **Step 1:** 테스트 — `reject_old_worker_fails_body_check_run`(caps `checks_body: false` + `checks_body` run → run 실패·글) · `old_worker_runs_scenario_without_body_checks`(같은 부하기 + 본문 줄 없는 run → `None`) · 풀 `pool_old_worker_body_check_rejected_before_load`(400·예약 풀림·run 행 `failed` 사유) · `spawn_run_unparsable_scenario_is_400`(저장 검증을 우회해 DB에 직접 넣은 잘못된 시나리오 → 400, run 행 없음) · worker-core `register_announces_checks_body`.
- [ ] **Step 2:** RED → 구현. `spawn_run`: 용량 사전 검사 뒤·`runs::insert` 앞에 `Scenario::from_yaml(&scenario.yaml).map_err(ApiError::Scenario)?;`(읽기만 — 실패 400·run 행 없음). 부하기에 요구할지는 `build_launch`가 정한다: `checks_body = steps_have_body_checks(&sc.steps) || (shared.is_none() && steps_have_body_checks(sc.setup_steps()))` — 준비를 컨트롤러가 나눠 실행하는 run(`shared_setup_of` `:1408`이 `Some`)은 준비 스텝이 부하기로 가지 않으므로 그 본문 줄로 옛 부하기를 막지 않는다. 테스트 `setup_share_body_check_only_in_setup_allows_old_worker`. `reject_old_worker`의 첫 조기 반환을 `caps.records_body && caps.accepts_setup_bundles && caps.checks_body`로, 판정 갈래에 `else if checks && !caps.checks_body { old_worker_body_check_message(&ids) }`.
- [ ] **Step 3:** `cargo build --workspace --tests` 0 오류(`PendingAssignment {` 리터럴은 8곳 — 정의 `:99`·함수 시그니처 넷을 뺀 수) → `cargo test -p handicap-controller --features in-process` · `cargo test -p handicap-worker-core` · `cargo test -p handicap-proto` 통과.
- [ ] **Step 4:** 커밋 `feat: 본문 검사 run은 옛 부하기를 부하 전에 막는다 (Register.checks_body)`.

### Task 10: 에디터 모델 — Zod·읽기·쓰기·상태 규칙·신뢰도·변수 훑기

**Files:**
- Create: `ui/src/scenario/bodyCheck.ts`, `ui/src/scenario/jsonPathSimple.ts`(엔진 `jsonpath_is_simple` 이식), `ui/src/scenario/__tests__/bodyCheck.test.ts`, `ui/src/scenario/__tests__/jsonPathSimple.test.ts`
- Modify: `ui/src/scenario/model.ts:44`–`:51`, `ui/src/scenario/yamlDoc.ts`(`normalizeAssertion` `:1045`, 편집 `setStepAssert` `:90`·`:595` → 아래 둘), `ui/src/scenario/store.ts:108`·`:427`·`:568`, `ui/src/scenario/statusMode.ts`, `ui/src/scenario/assertLabel.ts`, `ui/src/scenario/trust.ts:62`, `ui/src/scenario/scanVars.ts`(http 스텝 글자 훑는 다섯 자리 `:73`·`:119`·`:250`·`:412`·`:454`), `ui/src/scenario/problems.ts`, `ui/src/scenario/setupUsedVars.ts`(`setupRequestTexts` `:30` — 본문 줄 값을 `plain`에, `matches`·`not_matches` 제외; Task 6 엔진과 짝), `testdata/setup_used_vars.json`(두 행 추가), `crates/engine/src/setup_bundle.rs:207`(`used_names_match_shared_table`의 `assert_eq!(cases.len(), 12)` → `14` — `testdata/`만으로는 cargo 게이트가 돌지 않으므로 이 파일을 같은 커밋에 넣어 게이트를 켠다), `ui/src/i18n/ko.ts`
- Test: 위 새 테스트 + `setupUsedVars.test.ts`(`:28` `toHaveLength(12)` → `14`; 엔진 골든 테스트도 같은 파일을 읽으므로 `cargo test -p handicap-engine setup_bundle`도 이 커밋 전에 돌린다) + `ui/src/scenario/__tests__/`의 `statusMode`·`yamlDoc`·`trust`·`scanVars`·`problems` 테스트에 추가

**Interfaces:**
- Produces:
  - `model.ts`: `BODY_CHECK_OPS`(엔진 `CheckOp` 낱말 16개, 같은 순서), `BodyCheckModel = z.object({ kind: z.literal("body"), path: z.string().optional(), op: z.enum(BODY_CHECK_OPS), value: z.union([Scalar, z.array(Scalar)]).optional(), ignore_case: z.boolean().optional(), trim: z.boolean().optional() }).strict()`를 `AssertionModel` union에 더하고 union 전체에 `.superRefine`(멤버 말고 — `ui/src/scenario/CLAUDE.md` BodyModel 함정)으로 `bodyCheckIssue`를 영어 코드 글 `body check: <code>`로. `Scalar = z.union([z.string(), z.number(), z.boolean(), z.null()])` — 숫자·참거짓·빈 값도 기본 파싱을 통과시켜야 `.superRefine`이 `value_quote`를 낼 수 있다(기본 파싱에서 떨어지면 「Expected string」만 남는다). 줄 수 상한 `too_many`(본문 줄 33개 이상)는 한 줄 검사로는 못 내므로 HTTP 스텝 모델의 `assert` 배열 `.superRefine`에서. 타입 `StatusLine`·`BodyLine`.
  - `bodyCheck.ts`: `BODY_CHECK_LIMITS`(픽스처와 같은 값), `type BodyCheckIssue = "target_op" | "value_required" | "value_forbidden" | "value_shape" | "value_quote" | "ignore_case_na" | "trim_na" | "path_len" | "path_syntax" | "value_len" | "list_len" | "contains_empty" | "regex_len" | "regex_lookaround" | "regex_backref" | "order_not_number" | "too_many"`, `bodyCheckIssue(line: BodyLine): BodyCheckIssue | null`(길이는 코드포인트 — `[...s].length`, 엔진 `chars().count()`와 같게; `path_syntax` = `!jsonPathIsSimple(path)`), `opAllowsBodyText(op)`·`opValueKind(op)`·`opAllowsIgnoreCase(op)`·`opAllowsTrim(op)`(엔진 표와 같게), `statusLines(asserts)`·`bodyLines(asserts)`.
  - yamlDoc 편집: `{ type: "setStepStatusLines"; stepId: string; lines: StatusLine[] }`(상태 줄 노드만 지우고 새 상태 줄을 맨 앞에 넣는다, 본문 줄 노드는 손대지 않는다) · `{ type: "setStepBodyCheck"; stepId: string; index: number; line: BodyLine | null }`(`index` = 본문 줄 중 0부터; `index === 개수`면 맨 뒤에 붙임, `null`이면 그 노드 삭제, 그 밖은 그 노드만 새 노드로). 본문 줄 노드 = 블록 항목 `body:` 아래 flow map, 키 순서 `path, op, value, ignore_case, trim`, 값 글자는 늘 `Scalar.QUOTE_DOUBLE`, 경로는 `/^\$[.\w]*$/`면 평문·아니면 `QUOTE_DOUBLE`, `false`·빈 경로는 쓰지 않는다. 기존 `setStepAssert`는 **이 task에서는 그대로 둔다**(`AssertEditor.tsx:25`·`:42`와 테스트 `statusAssert.test.ts:61`·`:70`·`:90`·`:96`·`setupEdit.test.ts:176`이 아직 부른다 — Task 11이 호출자를 옮기고 지운다). 빈 경우: `setStepStatusLines([])`이고 본문 줄도 없으면 지금 `setStepAssert([])`처럼 `assert: []`(바이트 그대로 — 지우지 않는다). `setStepBodyCheck`가 줄을 더할 때 `assert`가 flow 꼴(`assert: []`·`assert: [ { status: 200 } ]`)이면 먼저 블록 꼴로 바꾼다(`seq.flow = false`).
  - `jsonPathSimple.ts`: `jsonPathIsSimple(path: string): boolean` — 엔진 `jsonpath_is_simple` 문법 그대로(코드포인트 단위로 훑기), `testdata/jsonpath_simple_cases.json`(Task 2가 만든 공용 픽스처)을 읽어 같은 답.
  - **UI가 잡지 않는 것(서버만)**: 정규식 문법 오류 전체(`(`·짝 없는 `[` 등 — JS `RegExp`와 Rust `regex` 문법이 달라 `(?i)`·`[[:alpha:]]`·`\z` 같은 올바른 Rust 식을 JS가 거부하므로 UI에서 컴파일하지 않는다)와 JSON 경로의 escape 유효성(`jsonpath_is_valid`). 이 둘은 저장(`PUT /api/scenarios` → `from_yaml` 400)·미리 실행(`POST /api/test-runs` 422 — `test_runs.rs` `ApiError::Unprocessable`)이 막고 서버 사유 글(`본문 검사 오류 — 스텝 「…」(…) N번째 줄: 정규식을 읽을 수 없습니다: …`)을 그대로 보인다. UI는 앞뒤 살피기·역참조·길이만 미리 빨갛게.
  - store: `setStepStatusLines(stepId, lines)`·`setStepBodyCheck(stepId, index, line)`.
  - store 초안(Task 11 쓰기 규칙의 저장소): `bodyDrafts: Record<string, BodyLine>`(키 `${stepId}:${index}`, 새 줄은 `index = 본문 줄 개수`), `setBodyDraft(stepId, index, line | null)`, `bodyDraftIssues(): number`(이슈 있는 초안 수). 초안은 `loadYaml`·YAML 패널 편집으로 그 스텝의 줄이 바뀌거나 스텝이 지워지면 버린다. 이 task는 저장소·테스트만, 화면 연결은 Task 11.
  - `statusMode.ts`: 모든 함수가 `statusLines(asserts)`만 본다. `assertHeadHint`가 본문 줄 수 `n>0`이면 덧글 뒤에 ` · 본문 검사 ${n}개`(기본이면 `본문 검사 ${n}개`만, tone `muted`; 상태 쪽이 warn이면 warn).
  - `scanVars.ts`: 다섯 자리를 `collectHttpStepRefs(step: HttpStep, out: Set<string>)` 하나로 — url·헤더·본문 + 본문 줄 값(`matches`·`not_matches` 제외).
  - `trust.ts` A: `statusUnchecked(s.assert) && bodyLines(s.assert).length === 0`.
- [ ] **Step 1: 테스트**(먼저):
  - `bodyCheck.test.ts`: 픽스처 `testdata/body_check_limits.json`과 `BODY_CHECK_LIMITS` 같음 · Task 2 검증 표의 각 행이 같은 이슈 코드(서버만 잡는 두 행 — 정규식 문법 `(`·경로 escape — 은 `null`이라고 단언해 「서버만」을 고정) · `(?=a)`·`(?<!a)`·`\1` → `regex_lookaround`/`regex_backref` · `(?i)abc`·`[[:alpha:]]` → `null`(올바른 Rust 식을 거부하지 않는다) · 정규식을 컴파일·실행하지 않는다(`RegExp` 생성자 spy 호출 0) · 코드포인트 길이: 이모지 1,000개 값 → `null`, 1,001개 → `value_len`.
  - `jsonPathSimple.test.ts`: 공용 픽스처의 `simple` 전부 참, `not_simple` 전부 거짓.
  - 골든 `testdata/setup_used_vars.json` 두 행: `body_check_value`(준비 스텝 `assert: [ { body: { path: $.c, op: eq, value: "{{a}}" } } ]`, candidates `[a, b]`, used `[a]`) · `body_check_regex_excluded`(같은 꼴 `op: matches, value: "{{b}}"`, used `[]`) — 엔진·UI가 같은 답.
  - store 초안: `setBodyDraft` 후 `bodyDraftIssues()` 1, YAML 패널에서 그 스텝 `assert`를 바꾸면 초안 사라짐.
  - `normalizeAssertion`: `{body: {path: "$.c", op: "one_of", value: ["0000","0001"]}}` → `{kind:"body", …}`; `{body:{op:"gt", value: 5, path:"$.n"}}` → `value: "5"`; `{body:{op:"eq", value: 1, path:"$.c"}}` → Zod 오류 → 배너 「값을 따옴표로 감싸세요(예: "0001")」(실제 `parseScenarioDoc` 통과 — 드리프트 가드).
  - `setStepStatusLines_keeps_body_nodes_and_comments`: `assert:` 에 `- body: {op: not_contains, value: "x"}  # 주석` 이 상태 줄 **앞**에 있는 YAML → 「기본」(빈 상태 줄) → 본문 줄 줄·주석 바이트 그대로, 상태 줄만 사라짐; 「코드 200」 → 상태 줄이 맨 앞에 생기고 본문 줄 그대로.
  - `setStepBodyCheck_writes_flow_map`: 새 줄 → `    - body: { path: $.code, op: one_of, value: [ "0000", "0001" ] }`(실제 `yaml` 출력 글자를 Step 2에서 얻어 박는다) · 결과 YAML을 다시 읽으면 같은 모델.
  - `no_body_lines_yaml_unchanged`: 본문 줄 없는 스텝에서 `setStepStatusLines`의 결과가 같은 입력의 `setStepAssert` 결과와 바이트 같다(`statusAssert.test.ts`의 네 경우 — 빈 배열 `assert: []` 포함 — 를 두 편집으로 각각 돌려 비교).
  - `flow_assert_becomes_block`: `assert: []`·`assert: [ { status: 200 } ]`에 `setStepBodyCheck(…, 0, line)` → 블록 꼴, 상태 줄 보존.
  - `value_quote_via_zod`: `{body:{op:"eq", value: true, path:"$.c"}}`·`value:`(null)·`value: [1, "a"]` → 배너 「값을 따옴표로 감싸세요(예: "0001")」.
  - `statusMode`: `[body]` → `default`; `[status 200, body]` → `codes [200]`; `[any, body]` → `any`·`statusUnchecked` 참; `assertHeadHint([body,body,body])` = `본문 검사 3개`; `([200,409], body)` = `200, 409만 통과 · 본문 검사 1개`.
  - `trust`: `[any, body]` 스텝 → A 통과; `[any]` → 실패.
  - 되돌려 확인(R3 에디터 쪽): `statusLines` 거르기를 빼면(`statusMode`가 `asserts` 전체를 보게 고의 회귀) `[body]` → `default` 테스트가 RED가 되는지 한 번 보고 원복(리포트에 적는다).
  - `scanVars`: 본문 줄 값 `{{tok}}`가 `undefinedVarRefs`에 잡히고 `matches` 값 `{{tok}}`는 안 잡힌다.
- [ ] **Step 2:** RED → 구현 → `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 3:** 커밋 `feat(ui): 본문 검사 줄 모델·YAML 노드 편집·상태 규칙 거르기 (A1)`.

### Task 11: 에디터 화면 — 본문 검사 줄·구획 머리·HEAD 안내·아웃라인 칩

**Files:**
- Create: `ui/src/components/scenario/BodyCheckEditor.tsx`, `ui/src/components/scenario/__tests__/BodyCheckEditor.test.tsx`
- Modify: `ui/src/components/scenario/AssertEditor.tsx`(네 쓰기 자리 `write` `:42`·`onMode` `:76`·`add` `:84`·`remove` `:90`·합치기 `:66`이 `setStepStatusLines(statusLines)`만; 아래에 `<BodyCheckEditor step={step} />`), `ui/src/scenario/yamlDoc.ts`·`store.ts`(이제 호출자가 없는 `setStepAssert` 삭제), `ui/src/scenario/__tests__/statusAssert.test.ts`·`setupEdit.test.ts:176`(`setStepAssert` → `setStepStatusLines`, 기대값 그대로), `ui/src/pages/ScenarioEditPage.tsx`(저장 단추 `:296`·떠남 가드 `:78`), `ui/src/pages/ScenarioNewPage.tsx`(만들기 단추 `:150`·떠남 가드 `:46` — 같은 `EditorShell`·`TestRunSection`을 띄운다), `ui/src/components/scenario/TestRunSection.tsx:175`(실행 단추), `ui/src/components/scenario/Inspector.tsx:198`(머리 덧글은 Task 10이 처리 — 여기선 HEAD 안내), `ui/src/components/scenario/FlowOutline.tsx:221`(칩), `ui/src/i18n/ko.ts`
- Test: 새 테스트 + `AssertEditor`·`FlowOutline` 테스트에 추가

**Interfaces:**
- Consumes: Task 10의 store 액션·`bodyCheckIssue`·`op*` 도우미

- [ ] **Step 1: 테스트**(먼저):
  - `AssertEditor`: 본문 줄 2개 + 「400 이상은 오류」 단추 → store에 본문 줄 2개 그대로(네 자리 각각: 기본·코드 더하기·코드 빼기·합치기).
  - **쓰기 규칙(설계 결정)**: 줄은 store 초안(`setBodyDraft`, Task 10)으로 편집하고, `bodyCheckIssue(draft) === null`일 때만 `setStepBodyCheck`로 YAML에 쓰고 초안을 지운다. 잘못된 초안은 쓰지 않고 그 줄을 빨갛게 + 이슈 문구를 보인다(목업 ① 3번 줄). 이유: 잘못된 줄을 쓰면 `dispatch`가 문서를 바꾼 뒤 Zod 실패로 `yamlError`만 세워 문서↔모델이 어긋나고 `AssertEditor` 전체가 잠긴다(`ui/src/scenario/CLAUDE.md` 다중 스텝 액션 함정). 초안이 store에 있으므로 다른 스텝을 골랐다 돌아와도 남는다.
  - **조용히 무시되는 run 막기(US5·R9)**: `bodyDraftIssues() > 0`이면 ① 저장 단추(에디터 페이지)·만들기 단추(새 시나리오 페이지) 비활성 + 그 옆 안내 「본문 검사 줄에 고칠 곳이 있습니다」 ② 미리 실행 단추 비활성 + 같은 안내 ③ 떠남 가드가 `dirty`로 본다(`dirty || bodyDraftIssues() > 0`). 테스트: 앞뒤 살피기 정규식 `(?=a)`를 넣으면 `setStepBodyCheck` 호출 0·`yamlError` null·저장 단추 비활성·안내 보임; 고치면 활성. 새 시나리오 페이지도 같은 테스트 한 벌(만들기 단추).
  - 초안 세부: 「+ 본문 검사 추가」 직후 건드리지 않은 빈 초안은 `bodyDraftIssues()`에 세지 않는다(빨간 줄 없이 단추만 회색이 되는 일 방지) — 한 번 건드리면 센다. GUI `×`로 줄을 지우면 그 스텝의 다른 초안은 모두 버린다(줄 번호가 밀려 키가 다른 줄을 가리키는 일 방지).
  - `BodyCheckEditor`: 「+ 본문 검사 추가」 → YAML에 아직 쓰지 않은 초안 줄 하나(대상 JSON 경로·경로 빈 글자·비교 「같음」·값 빈 글자, 건드리기 전엔 빨갛지 않음), 첫 올바른 상태가 되면 맨 뒤에 쓴다; 본문 줄 32개면 추가 단추 비활성 · 대상 「본문 전체」 선택 시 비교 목록이 목업 ②의 여섯(`비어 있음·비어 있지 않음·포함·포함하지 않음·정규식에 맞음·정규식에 안 맞음`)만 · 「있음」 고르면 값 칸 없음 · 「목록 중 하나」면 칩 + 「추가」, 64개면 「64개 · 더 넣을 수 없음」·추가 단추 비활성 · 정규식 `(?=x)` → 줄 빨강 + 「이 정규식은 쓸 수 없습니다 — 앞뒤 살피기(`(?=`·`(?!`)는 지원하지 않습니다.」 · 정규식 `(`(UI가 못 잡는 문법 오류) → 줄은 YAML에 쓰이고 저장 시 서버 400 글이 저장 오류 자리에 그대로(api 모듈을 `vi.mock`으로 400 흉내 — `CheckRecordDialog.test.tsx`·`InsertTemplateModal.test.tsx` 꼴; `msw`는 설치돼 있지 않다) · 「없음」 줄 아래 「본문이 JSON이 아니면 이 줄도 실패로 셉니다.」 · `×` → 그 줄만 삭제(`setStepBodyCheck(id, i, null)`).
  - HEAD 안내: 메서드 HEAD + 본문 줄 → 「HEAD 응답에는 본문이 없습니다. 본문 검사는 빈 본문을 보고 판정합니다.」(amber 노트), 본문 줄 없으면 없음.
  - 접힘(R10 「접힘 — 줄이 있으면 검사 N개 요약」): 본문 검사 목록은 기존 「응답 검증」 접이식 구획 안에 있고, 접힌 머리에 Task 10의 `assertHeadHint` 덧글 「본문 검사 N개」가 보인다(목업 ③) — 별도 접힘을 새로 만들지 않는다. 테스트: 구획을 접으면 머리에 「본문 검사 2개」.
  - `FlowOutline`(넓게 보기): 본문 줄 2개 → 칩 「본문 검사 2」(회색 칩 꼴, 추출 칩 앞); `any` + 본문 줄 → 노란 「상태 코드 보지 않음」 칩도 그대로.
- [ ] **Step 2:** 구현 — 목업 ① 구조·클래스 그대로(줄 = `rounded-md border border-slate-200 bg-slate-50 p-2 text-xs`, 잘못된 줄 `border-red-300 bg-red-50`, 번호 `w-5`, 들여쓰기 `pl-[26px]`, 입력 `Input`/`Select` `size="sm"` compact, 칩 `rounded-full border border-slate-300 bg-white py-0.5 pl-2.5 pr-1 font-mono text-xs`, 칩 상자 `max-h-[84px] overflow-auto` + `tabIndex={0}`), 머리 「본문 검사」 + 「모든 줄을 통과해야 성공」, 바닥 안내 「응답이 200이어도 본문이 조건에 맞지 않으면 오류로 셉니다. 상태 코드를 먼저 보고, 통과한 응답만 본문을 봅니다.」. 입력은 바뀔 때마다 초안을 고치고, 초안이 올바르면 그때 `setStepBodyCheck`(Step 1 쓰기 규칙).
- [ ] **Step 3: 목업 대조**(working-rules §4): `pnpm dev` + Playwright로 인스펙터 294px·360px·넓은 화면에서 목업 ①③⑦과 나란히 스크린샷, 고른 글자보다 좁은 select 0·칸 넘침 0(rect 측정). 다르면 고치고 다시.
- [ ] **Step 4:** UI 게이트 통과 → 커밋 `feat(ui): 본문 검사 줄 편집 화면·HEAD 안내·아웃라인 칩 (A1)`.

### Task 12: 미리 실행 오류 머리 · 인쇄 요약 · 비교 규칙 차이

**Files:**
- Create: `ui/src/components/scenario/TraceErrorText.tsx`(`traceErrorText` 결과 글자를 받아, `body check #N: ` 앞머리면 굵은 「본문 검사 N번째 줄」 + ` — ` + 나머지, 아니면 글자 그대로)
- Modify: 그 글자를 그리는 세 자리 모두 이 컴포넌트로 — `ui/src/components/scenario/TestRunPanel.tsx:138`, `ui/src/components/monitor/PreviewResult.tsx:220`, `ui/src/components/monitor/CheckRecordDialog.tsx:216`(`grep -rln traceErrorText ui/src --include='*.tsx'`로 다시 확인); `ui/src/print/scenarioFacts.ts:44`(`StepFacts.bodyChecks: number`), `ui/src/print/stepTable.ts`(`classifyCell` `:27` — 규칙 2 갈래 `:41`), `ui/src/print/compare/fairness.ts`(`assertDiff` `:365`·`normalizeAssert` `:434`), `ui/src/i18n/ko.ts`(`unknownRule2` `:3543`)
- Test: 각 파일의 `__tests__`

- [ ] **Step 1: 테스트**:
  - 미리 실행: 행 `error = 'body check #1: $.code "E1001" not in ["0000", "0001"]'` → 화면에 굵은 「본문 검사 1번째 줄」 + ` — $.code "E1001" not in ["0000", "0001"]`(목업 ⑥); 그 밖 오류 글은 그대로.
  - 같은 표시가 모니터 미리 보기(`PreviewResult`)·점검 기록(`CheckRecordDialog`)에서도 — 각 컴포넌트 테스트에 한 줄.
  - `scenarioFacts`: 본문 줄 3개 → `bodyChecks == 3`; 인쇄 요약 줄에 「본문 검사 3개」.
  - `classifyCell`: 규칙 2 + `statusChecks: ["any"]` + `bodyChecks: 1` + 코드 503 → `"unknown"`(본문 검사가 그 응답을 오류로 셌을 수 있어 「포함되지 않았습니다 … a → b」 계산 글이 거짓이 된다); `bodyChecks: 0`이면 지금처럼 `"uncounted"`. `unknownRule2` 글은 「(상태 코드를 보지 않고 값을 꺼내거나 본문을 검사하는 단계)」로 넓힌다(기존 테스트 기대 글도 함께).
  - `fairness`: 두 run의 같은 스텝 본문 줄이 다르면 `{kind:"assert", text: "${no}의 본문 검사 바뀜"}`; 같으면 없음; 상태 줄 비교(`normalizeAssert`)는 본문 줄을 상태 줄로 세지 않는다(`raw`에 넣지 않고 따로 비교).
- [ ] **Step 2:** RED → 구현 → UI 게이트 통과.
- [ ] **Step 3:** 커밋 `feat(ui): 미리 실행 본문 검사 머리·인쇄·비교 안내 (A1)`.

### Task 13: 측정·라이브 검증 (코드 변경 없음 — 결과는 finish-slice가 build-log에)

- [ ] **Step 1:** `/perf-ab master` — 본문 줄 없는 시나리오: 요청당 CPU가 잡음 범위 안(넘으면 STOP·보고). 본문 줄 있는 세 시나리오(JSON 경로 `one_of` 1줄 · 본문 전체 `not_contains` 1줄 · 132 KB 한글 본문 `contains` + `ignore_case`(대소문자 있는 바늘 → 느린 길)) 비용을 수치로.
- [ ] **Step 2:** `cargo test -p handicap-engine --release --test nested_json_perf -- --ignored --nocapture --test-threads=1` · `cargo test -p handicap-engine --release --test nested_json_depth` · Task 3 전수 char 테스트를 release로(ignore였다면 `-- --ignored`).
- [ ] **Step 3:** 리포트·모니터가 시나리오를 다시 읽는 비용: 본문 줄 32개(정규식 32개 포함) 시나리오의 `Scenario::from_yaml` 시간을 release에서 재어 적는다(spec 비용 절 「plan이 실측해 적는다」).
- [ ] **Step 4: 라이브 검증 표**(`/live-verify`, 워크트리 바이너리 — 먼저 `cargo build -p handicap-worker -p handicap-controller`, 옛 워커가 새 `assert` 줄을 못 읽는 함정):

  | US | 절차 | 통과 신호 |
  |---|---|---|
  | US1 | 응답기가 `{"code":"0000"}`·`{"code":"0001"}`·`{"code":"E1001"}`을 1:1:1로 주는 run(`one_of`) | 리포트 오류 수 = E1001 응답 수(응답기 기록과 대조), 통과 응답 시간 표본 수 = 성공 수, SLO 오류율 기준이 이 오류를 센다 |
  | US2 | 같은 시나리오 미리 실행 + 모니터 보드 칸(미리 보기·점검 기록 둘 다 열기) | 세 화면(미리 실행·모니터 미리 보기·점검 기록) 모두 실패 행 「본문 검사 1번째 줄 — $.code "E1001" …」, 모니터 사유 「본문 검사 실패」(값 없음), 점검 기록 응답 본문 정상 |
  | US4 | 본문 줄만 있는 스텝에 500 · 「기본」 단추 · `any` + 본문 줄 | 500이 오류(`http_status`), 본문 줄 남음(YAML 확인), 신뢰도·run 안내에 「검증 없음」 없음 |
  | US5 | 정규식 `(?=a)` · 정규식 `(` 저장 · master 바이너리 부하기를 풀에 붙이고 본문 줄 run | `(?=a)`: 에디터 빨간 줄·저장/미리 실행 단추 비활성(에디터 페이지·새 시나리오 페이지 둘 다); `(`: 저장 시 서버 400 사유 글; run 시작 400 + 사유(부하 0건) |

  극단값: 본문 줄 32개·500자 경로·1,000자 값·목록 64개를 인스펙터 360px·넓은 화면에서 rect 겹침 0, 모든 진입 화면(시나리오 에디터·템플릿 삽입 미리보기가 `AssertEditor`를 띄우면 그곳도 — `grep -rn 'AssertEditor' ui/src`).
- [ ] **Step 5:** 보안 표면: `finish-slice` §0 grep을 돌려 `security-reviewer` 대상 확인(정규식 상한·JSONPath 허용 문법·trace 글의 값·모니터 사유).

---

## 청구 장부 (plan이 기대는 사실과 그 명령 — 디스패치 전 다시 돌린다)

| 사실 | 명령 |
|---|---|
| `Assertion` `:395`, serde `:452`–`:493`, `from_yaml` `:765` | `grep -n 'pub enum Assertion\|fn from_yaml\|unknown_field(other' crates/engine/src/scenario.rs` |
| `ErrorClass` `:157`, `RenderedTrace` `:605`, `request_flow_refs` `:521`, `send_rendered_trace` `:699` | `grep -n 'enum ErrorClass\|struct RenderedTrace\|fn request_flow_refs\|fn send_rendered_trace' crates/engine/src/executor.rs` |
| `request_flow_refs` 호출 둘 | `grep -rn 'request_flow_refs(' crates --include='*.rs'` |
| `ResponseFacts {` 리터럴 13곳(바깥 API 유지라 안 바꿈) | `grep -rn 'ResponseFacts {' crates --include='*.rs' \| wc -l` |
| `serde_yaml::from_str`로 `Step`을 읽는 테스트 밖 자리 = `step_templates.rs:84` | `grep -rn 'serde_yaml::from_str' crates --include='*.rs'` 후 테스트 모듈 줄 제외 |
| `ErrorClass` 매핑 `section.rs:364`–`:370` | `grep -n 'ErrorClass::' crates/engine/src/section.rs` |
| `failure_word` | `grep -n 'pub fn failure_word' crates/controller/src/setup_run.rs` |
| `WorkerCaps` 다섯 칸·`reject_old_worker`·메시지 함수 | `grep -n 'pub struct WorkerCaps\|pub async fn reject_old_worker\|pub fn old_worker_' crates/controller/src/grpc/coordinator.rs` |
| `pool_old_worker_violation` `:677`, 호출 `:1620` | `grep -n 'pool_old_worker_violation' crates/controller/src/api/runs.rs` |
| `PendingAssignment {` 리터럴 8곳(grep 13줄 − 정의 `coordinator.rs:99` − 함수 시그니처 `coordinator.rs:4111`·`:8106`·`:10711`·`runs.rs:4416`) | `grep -rn 'PendingAssignment {' crates --include='*.rs'` |
| `monitor::number` 바깥 사용 = TUI `pick.rs:861`·`tests/pick_test.rs`·`monitor_number_test.rs` | `grep -rn 'monitor::number' crates --include='*.rs'` |
| `classify` 호출 둘(check·step_judge) | `grep -rn 'classify(' crates/controller/src --include='*.rs'` |
| UI http 스텝 글자 훑기 다섯 자리 | `grep -n 'collectFromString(.*request.url' ui/src/scenario/scanVars.ts` |
| UI `assert` 소비 파일 목록 | `grep -rln 'status_any\|\.assert\b' ui/src --include='*.ts' --include='*.tsx'` |
| `setStepAssert` 호출자 = `AssertEditor` | `grep -rn 'setStepAssert' ui/src --include='*.ts' --include='*.tsx'` |

REVIEW-GATE: APPROVED
