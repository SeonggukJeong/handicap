# 응답 본문 검사 B1 — 실패한 응답의 고른 칸 기록 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 스텝에 `failure_fields`(코드 칸·메시지 칸)를 YAML로 적은 run이 끝나면, 리포트 JSON에 그 스텝 실패의 코드별 건수와 메시지 상태(모두 같음·여러 가지·메시지 없음·알 수 없음)가 실리고, 그 합 + 「값을 뽑지 못함」 넷 + 「그 밖의 값」이 실패 건수와 같다.

**Architecture:** 엔진이 실패한 요청에서만 고른 칸의 값을 뽑아(JSON 읽기는 executor, 경로 찾기·값 글자는 runner가 잠금 밖에서), `Aggregator`가 스텝·슬롯마다 K개까지의 값 사전(먼저 나온 값부터, 부하기 안 번호)과 창마다 번호·건수를 센다. 사전의 새 항목은 flush의 새 벡터로, 창 칸은 `MetricWindow.failure_fields`로 간다. 컨트롤러는 run 생성 때 고른 칸·상한을 `runs.failure_fields_snapshot`에 고정하고, 받을 때 그 스냅샷으로 걸러 사전 항목은 새 표에, 창 칸은 `run_metrics.failure_fields`(prost 바이트)에 같은 트랜잭션으로 쓴다. 리포트는 `build_report` 뒤에 스냅샷이 있는 run에서만 `run_metrics`의 새 칸을 따로 흘려 읽어(숫자만, `fetch()` 스트림 — `windows_with_hdr`는 이 칸을 읽지 않는다) 스텝 하나씩 사전을 읽어 글자로 합친다.

**Tech Stack:** Rust(engine·proto·worker·worker-core·controller, prost, sqlx SQLite), TypeScript(Zod 스키마 한 줄 — 화면은 B3).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-20-body-check-b-design.md` — B1 = R1·R2·R3·R4·R5·R6·R8 + R11 측정. R7(에디터)·R9·R10(화면·내보내기·인쇄)은 B2·B3. **셋이 끝나기 전에는 릴리즈하지 않는다.**

## 사용자 스토리 (US) — spec에서 그대로, B1 해당분

- **US1(B1 부분)**: QA가 200이나 500으로 응답하면서 JSON `code`·`message` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 코드 칸 `$.code`·메시지 칸 `$.message`를 고르고 run을 돌리면 — 성공하면 리포트에서 그 스텝 실패 종류 아래에 코드별 건수가 보이고, 메시지는 「모두 같음」인지 「여러 가지 — 처음 받은 것」인지 구분되어 보인다. 코드별 건수의 합 + 「값을 뽑지 못함」(본문 없음·JSON 아님·칸 없음·객체·배열·null) + 「그 밖의 값」이 그 스텝의 실패 건수와 같다. (B1은 리포트 JSON까지 — 화면·CSV·XLSX·인쇄는 B3.)
- **US2**: QA가 리포트를 「유지 구간 기준」으로 보면 — 성공하면 코드별 건수와 「모두 같음」 표시도 그 구간 안만 기준으로 하고, 그 기준의 실패 건수와 합이 맞는다.
- **US3**: QA가 메시지에 사용자 ID·시각이 섞이거나 코드 종류가 매우 많은 서버로 run을 오래 돌리고, 필요하면 설정 화면에서 값 종류 수·값 길이 상한을 바꾸면 — 성공하면 값 글자를 담는 메모리·DB는 run 길이·요청 수와 상관없이 상한 안에 머물고(1초 기록은 실패가 있던 초에만 스텝·부하기마다 한 줄, 그 줄은 값 K개 이하의 번호·개수), 넘친 값은 「그 밖의 값 N건(종류 상한 K개)」으로, 리포트에 그 run이 쓴 상한이 적혀 있다. 바뀐 상한은 다음 run부터 쓰이고 끝난 run의 숫자는 바뀌지 않으며, 최대치를 넘는 값은 이유와 함께 거절된다. 성공한 요청의 요청당 비용은 master와 차이가 없다(`/perf-ab`). (B1의 설정은 API로 — 화면 안내 글은 B2.)
- **US4**: QA가 칸을 고르지 않은 스텝이나 옛 run의 리포트를 보거나, 칸을 고른 시나리오를 옛 버전 부하기에서 시작하려 하면 — 성공하면 리포트는 예전과 똑같고, 옛 부하기는 부하를 걸기 전에 이유와 함께 막히며, 리포트·DB에는 고른 칸의 값만 남고 본문의 나머지는 남지 않는다.

## Global Constraints

- **YAML**: `HttpStep.failure_fields: Option<FailureFields>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`, 구조체 **마지막 칸**(`response_charset` 뒤). 모양 `{ code: <JSON 경로>, message: <JSON 경로>? }`, 모르는 키 거절. 칸 값이 맵이면 「이 칸 모양은 아직 쓸 수 없습니다」(글자만 JSON 경로). 칸 없는 시나리오는 읽고 다시 쓴 YAML이 지금과 바이트 같다.
- **경로 검사** = 본문 검사 경로와 같은 함수(1–`MAX_CHECK_PATH_CHARS`(500)자 → `jsonpath_is_simple` → `JsonPath::parse`, 사유 글 셋 그대로). 오류 = `EngineError::BodyCheckInvalid("실패 응답 칸 오류 — 스텝 「{name}」({id}) {slot} 칸: {reason}")`, `slot` = `코드`/`메시지`(새 변형을 만들지 않는다 — 컨트롤러의 400·422·보드 가져오기 매핑을 그대로 탄다).
- **준비 스텝 거절**: `Scenario::from_yaml`이 `setup_steps()`(loop·if·parallel 안 포함)에서 `failure_fields`를 찾으면 `BodyCheckInvalid("실패 응답 칸 오류 — 스텝 「{name}」({id}): 실패 응답 칸 모으기는 준비 스텝에서 아직 쓸 수 없습니다")`. 스텝 템플릿 저장은 구간이 없으므로 이 검사를 받지 않는다.
- **슬롯 번호**: `code` = 0, `message` = 1(와이어·저장은 번호만 안다).
- **상한**(설정 등록부, `Group::Limits`, `mutable: true`): `failure_field_max_values` 「실패 응답 칸 값 종류 수 상한」 기본 **100**, 범위 **1–1,000**, 단위 「개」 · `failure_field_max_chars` 「실패 응답 칸 값 길이 상한」 기본 **200**, 범위 **1–1,000**, 단위 「자」. run 생성 때 스냅샷. 할당에 없으면 부하기는 100·200.
- **값 길이**: 코드포인트 L개에서 자르고 「잘림」 표시. 사전 키 = (잘린 글자, 잘림 여부).
- **값의 글자**: JSON 글자 → 그대로 · 정수(`is_i64`/`is_u64`) → 십진 글자(스택 버퍼, 할당 없음) · 소수 → `checks::number::number_text`(할당 — 아래 「spec에서 바뀌는 것」) · `true`/`false` → 그 낱말 · 객체·배열·`null` → 「객체·배열·null」 갈래.
- **결과 다섯 갈래**: 값 / 본문 없음(보내기 실패 `ErrorClass::Send`·본문 읽기 실패 `ReadBody`·보내지 않음) / JSON 아님 / 칸 없음 / 객체·배열·null. 메시지 칸은 코드가 값일 때만 보고 결과 = 값 또는 메시지 없음.
- **메시지 참조 숫자**(와이어·DB 공통): `≥0` 메시지 사전 번호 · `-1` 메시지 없음 · `-2` 기록 못 함(메시지 사전이 참) · 칸 없음(proto `optional` 비움) = 메시지 칸을 고르지 않음.
- **불변식**: 칸을 고른 스텝의 창마다 Σ(코드 건수) + no_body + not_json + missing + not_scalar + other = 그 창 `error_count`. 엔진에서 같은 `record` 호출이 둘을 함께 올린다(초 경계를 넘지 않게 — 따로 부르면 `now_s()`가 두 번 불린다).
- **와이어**(추가만): `MetricWindow.optional FailureFields failure_fields = 11` · `MetricBatch.repeated FailureFieldValue failure_field_values = 16` · `Register.bool collects_failure_fields = 14` · `RunAssignment.optional FailureFieldLimits failure_field_limits = 15`. 메시지 모양은 spec R3 블록 그대로(`FailureFields{codes=1,no_body=2,not_json=3,missing=4,not_scalar=5,other=6}`, `FailureCode{code_id=1,count=2,optional sint32 message=3,bool varies=4}`) + `FailureFieldValue{string step_id=1; uint32 slot=2; uint32 id=3; string text=4; bool truncated=5}` + `FailureFieldLimits{uint32 max_values=1; uint32 max_chars=2}`. `FailureFieldValue`는 `crates/proto/build.rs` `skip_debug` + 손으로 쓴 `Debug`(step_id·slot·id·글자 수만).
- **바이트 예산**: 한 `MetricBatch`의 `failure_field_values` prost `encoded_len` 합 ≤ **1,048,576**. 넘으면 부하기가 같은 flush를 여러 배치로 나눈다(첫 배치 = 창·다른 칸 + 들어가는 만큼, 나머지 배치 = 사전 항목만). `ReportedThrough`는 마지막 배치 뒤.
- **DB**(migration **0037**, Rust 가드 하나 `ensure_failure_fields`): `runs.failure_fields_snapshot TEXT` NULL 허용 · `run_metrics.failure_fields BLOB` NULL 허용 · 새 표 `run_failure_field_values(run_id TEXT NOT NULL, worker_id TEXT NOT NULL, step_id TEXT NOT NULL, slot INTEGER NOT NULL, id INTEGER NOT NULL, text TEXT NOT NULL, truncated INTEGER NOT NULL, PRIMARY KEY(run_id,step_id,worker_id,slot,id))` `CREATE TABLE IF NOT EXISTS`, 쓰기 `INSERT OR IGNORE`.
- **스냅샷 JSON**: `{"max_values":K,"max_chars":L,"steps":[{"step_id":"…","code":"$.code","message":"$.message"|null}]}`(시나리오에 적힌 경로, 서버 값 아님, 스텝은 시나리오 순서). 칸 고른 본 스텝이 없으면 NULL.
- **창 칸 바이트**: 거른 `FailureFields`를 prost로 다시 인코딩. 실패 없는 창·칸 없는 스텝·옛 부하기·걸러진 창 = NULL. NULL + `error_count == 0` = 실패 없음, NULL + `error_count > 0` = 「기록 없음」.
- **비밀**: 고른 칸의 값만 남긴다. 값은 어떤 로그에도 쓰지 않는다(`warn`은 고정 글 + run·부하기 id·건수). 본문의 나머지·요청·변수는 남기지 않는다.
- **성공한 요청**: 파싱·할당·잠금 안 일 모두 지금과 같다(`ExecOutcome.failure_body`는 성공·칸 없는 스텝이면 `None`).
- **옛 run**: 스냅샷 NULL이면 리포트는 새 칸을 읽지도 않고 JSON 바이트 그대로(`tests/old_run_bytes_test.rs` 고정 파일 갱신 없음).
- 커밋·게이트 규칙: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 `git diff --cached --name-only`·cargo 커밋은 background, 그동안 다른 cargo 금지). 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `tdd-guard`: 테스트 먼저. `ui/src`를 건드리는 Task 7은 같은 커밋에 UI 테스트.

## spec에서 바뀌는 것 (Task 2가 spec 줄을 고친다)

- spec `:78` 「숫자 → … 고정 크기 스택 버퍼에 써서 힙 할당 없이」 → 「정수는 스택 버퍼(할당 없음), 소수는 `number_text`(요청마다 할당 1 — JavaScript 표기 변환이 `String`을 만든다)」; `:92` 「숫자는 스택 버퍼」 → 「정수는 스택 버퍼」, 「이미 사전에 있는 값은 요청마다 글자 할당 0」 → 「… 할당 0(소수 코드는 위의 1)」. (`grep -n '스택 버퍼' docs/superpowers/specs/2026-12-20-body-check-b-design.md` = 2줄.) 근거: 같은 글자를 할당 없이 만들려면 `number_text`의 소수 표기 규칙을 사본으로 다시 써야 한다(판정기 사본 금지 — ADR-0071 결정 3과 같은 이유). 소수 코드는 드물고, 실패 요청에서만 드는 비용이다.
- spec `:92` 「성공 요청의 `ExecOutcome`은 지금과 같은 크기 — 새 칸은 `Option`이고 성공이면 `None`」 → 「`ExecOutcome`은 8 B(`Option<Box<_>>`) 늘고 성공이면 `None`(할당 없음)」. `Option<FailureBody>`는 `Value`(32 B) + 갈래 표시만큼 늘어 더 크다.

## Review Focus

1. **값이 매번 다른 코드 칸(시각·요청 ID)으로 긴 run**: 사전은 K개에서 멈추고 나머지는 「그 밖의 값」, 창 칸은 갈래만 남아 메모리가 run 길이에 따라 늘지 않는다 → Task 3 `unique_values_fill_dictionary_once_then_other`.
2. **같은 코드를 두 부하기가 다른 번호로 가짐 + 한 부하기만 메시지 사전이 참**: 리포트는 글자로 합쳐 한 줄, 부하기 사이에는 「기록 못 함 ≠ 기록됨」 추론을 쓰지 않아 「알 수 없음」 → Task 7 `merge_by_text_across_workers`·`unrecorded_on_one_worker_is_unknown_not_varies`.
3. **사전 항목이 창보다 늦게(다음 배치·run이 메모리 표를 떠난 뒤) 옴 / 끝내 오지 않음**: 늦은 것은 저장되어 리포트가 맞추고, 오지 않은 번호는 그 스텝 「기록 없음」 → Task 6 `late_values_after_run_left_memory_are_stored`, Task 7 `unknown_id_makes_step_unrecorded`.
4. **EUC-KR 본문·자동 비UTF-8 본문의 코드 칸**: 바른 한글 값, 파싱 횟수가 spec R2 표대로 → Task 2 `parse_counts_follow_table`.
5. **부하기가 보낸 엉터리 창 칸**(번호 ≥ K, 같은 번호 두 번, 건수 0, 메시지 번호 범위 밖, 합 넘침, 불변식 불일치, 스냅샷에 없는 스텝·슬롯): 그 창만 NULL(=「기록 없음」), 패닉 없음 → Task 6 `sanitize_window_fields_rejects`.

---

## 파일 지도

| 파일 | 책임 |
|---|---|
| `crates/engine/src/failure_fields.rs`(새) | `FailureFields`(serde·준비한 경로), `FailureBody`, 값 관찰(`observe`), 사전·창 칸 자료(`FieldDicts`·`WindowFields`), `steps_have_failure_fields`·`collect_failure_fields` |
| `crates/engine/src/scenario.rs` | `HttpStep.failure_fields`, `from_yaml`의 준비 스텝 거절 |
| `crates/engine/src/checks/mod.rs` | 경로 컴파일 공용 함수, `prepare_http`가 칸도 준비, JSON 출처 결정 공용 함수, 실패 본문 JSON 만들기 |
| `crates/engine/src/executor.rs` | 실패했고 칸이 있으면 `ExecOutcome.failure_body` |
| `crates/engine/src/aggregator.rs` | 사전·창 칸·새 flush 벡터 |
| `crates/engine/src/runner.rs` | 기록 자리 둘, 진입점 셋의 `Aggregator` 상한, 6 드레인·5 가드 |
| `crates/proto/proto/coordinator.proto`·`crates/proto/build.rs`·`crates/proto/src/lib.rs` | 새 메시지·칸, `skip_debug`, 손 `Debug` |
| `crates/worker/src/lib.rs`·`crates/worker-core/src/client.rs` | 배치 나누기·창 칸, 할당 상한 → `RunPlan`, `Register` 능력 |
| `crates/controller/src/failure_fields.rs`(새) | 스냅샷, 받기 거르기, 리포트 붙이기 |
| `crates/controller/src/settings.rs` | 등록부 두 줄 + 접근자 |
| `crates/controller/src/store/{mod.rs,metrics.rs,runs.rs,scenarios.rs}` | migration 0037, 쓰기·읽기, 스냅샷 칸, 삭제 연쇄 |
| `crates/controller/src/grpc/coordinator.rs`·`crates/controller/src/api/runs.rs` | 할당·능력·옛 부하기 막기·받기 |
| `crates/controller/src/report.rs` | `ReportStep.failure_fields` 타입 |
| `ui/src/api/schemas.ts`·`ui/src/scenario/model.ts` | `ReportStepSchema.failure_fields` · `HttpStepModel.failure_fields`(시나리오 읽기 — 에디터 화면은 B2) |
| `docs/adr/0072-failure-fields.md`(새) | ADR |

---

### Task 1: 엔진 — `failure_fields` 모델·검사 + ADR-0072

**Files:**
- Create: `crates/engine/src/failure_fields.rs`, `docs/adr/0072-failure-fields.md`
- Modify: `crates/engine/src/lib.rs`(`pub mod failure_fields;` + `pub use failure_fields::{FailureFields, FieldSource, Slot, steps_have_failure_fields, collect_failure_fields};`), `crates/engine/src/scenario.rs`(`HttpStep` `:106` 마지막 칸 + `from_yaml` `:796`), `crates/engine/src/checks/mod.rs`(`prepare` `:405`–`:427`의 경로 블록을 `pub(crate) fn compile_check_path(p: &str) -> Result<JsonPath, String>`로 꺼내 본문 검사가 그대로 부른다 — 사유 글 셋 불변; `prepare_http` `:518`이 끝에 `step.failure_fields`를 준비), 컴파일만: `HttpStep {` 구조체 리터럴에 `failure_fields: None`(`grep -rn 'HttpStep {' crates --include='*.rs' | grep -v 'pub struct'` = 40줄이지만 함수 반환 타입·`impl HttpStep {` 등 리터럴 아닌 줄이 섞여 있다 — 수는 `cargo build --workspace --tests` 오류가 정한다) — `crates/engine/tests/proptests.rs`는 `prop_oneof![Just(None), Just(Some(code만)), Just(Some(code+message))]`로 YAML 왕복까지.
- Test: `failure_fields.rs` 모듈 테스트, `crates/engine/tests/failure_fields_model.rs`(새)

**Interfaces:**
- Produces:
  - `pub enum FieldSource { JsonPath(String) }` — 손 `Deserialize`(글자 → `JsonPath`, 맵 → `de::Error::custom("이 칸 모양은 아직 쓸 수 없습니다")`, 그 밖 → serde 기본 오류) · 손 `Serialize`(글자 하나). engine CLAUDE.md 「externally-tagged map enum」 함정 때문에 derive 금지.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Slot { Code = 0, Message = 1 }` + `pub fn wire(self) -> u32` + `pub fn label(self) -> &'static str`(「코드」/「메시지」).
  - `pub struct FailureFields { spec: FailureFieldsSpec, prepared: Arc<OnceLock<Result<PreparedFields, String>>> }` — `BodyCheck`(`checks/mod.rs:292`)와 같은 꼴(`PartialEq`·`Eq`·`Debug`는 spec만, `Serialize`/`Deserialize`는 spec 위임 — `HttpStep`이 `Eq`를 derive한다 `scenario.rs:104`). `FieldSource`·`FailureFieldsSpec`도 `Clone, Debug, PartialEq, Eq`(경로 글자는 사용자가 적은 시나리오라 비밀 아님). `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)] #[serde(deny_unknown_fields)] pub struct FailureFieldsSpec { pub code: FieldSource, #[serde(default, skip_serializing_if = "Option::is_none")] pub message: Option<FieldSource> }`.
  - `impl FailureFields { pub fn new(spec) -> Self; pub fn spec(&self) -> &FailureFieldsSpec; pub fn slots(&self) -> impl Iterator<Item = (Slot, &FieldSource)>; pub(crate) fn prepared(&self) -> Result<&PreparedFields, (Slot, &str)> }` — `PreparedFields { pub(crate) code: JsonPath, pub(crate) message: Option<JsonPath> }`, 준비 = 슬롯마다 `compile_check_path`.
  - `pub fn steps_have_failure_fields(steps: &[Step]) -> bool` — `steps_need_charset`(`checks/mod.rs:625`)와 같은 재귀.
  - `pub fn collect_failure_fields(steps: &[Step]) -> Vec<(&str /*step id*/, &FailureFields)>` — 같은 재귀, 시나리오 순서(loop 본문·if 분기 `then`→`elif`→`else`·parallel 분기 순).
- [ ] **Step 1: 실패하는 테스트**
  - `failure_fields_model.rs`: `yaml_round_trip_code_only`·`yaml_round_trip_code_and_message`(읽고 쓰고 다시 읽어 같음, `message` 없으면 키 없음) · `scenario_without_fields_bytes_unchanged`(픽스처 `tests/fixtures/two_step.yaml`을 읽고 쓴 글자 = 칸 추가 전 `to_yaml` 글자 — 같은 테스트 안에서 `failure_fields: None`인 구조체를 직렬화해 키가 없는지 `!contains("failure_fields")`) · `map_value_rejected_with_reason`(`code: { header: X }` → 오류 글에 「이 칸 모양은 아직 쓸 수 없습니다」) · `unknown_key_rejected`(`codee:`) · `code_required`(`message`만) · `bad_path_rejected_with_step_and_slot`(`code: "$..a..b"` → 글이 「실패 응답 칸 오류 — 스텝 「주문」(01J…) 코드 칸:」으로 시작하고 「이 JSON 경로 문법은 쓸 수 없습니다」 포함; `message: ""` → 「메시지 칸」 + 「JSON 경로는 1–500자여야 합니다」) · `path_501_chars_rejected`·`path_500_chars_ok` · `nested_steps_validated`(loop·if `elif`·parallel 분기 안 스텝의 나쁜 경로도 `from_yaml` 거절) · `setup_step_rejected`(준비 구간 loop 안 http 스텝에 칸 → 글에 「실패 응답 칸 모으기는 준비 스텝에서 아직 쓸 수 없습니다」 포함, 본 스텝은 통과) · `template_prepare_validates_paths`(`prepare_scenario_steps(&[&[step]])`가 나쁜 경로 거절 — 스텝 템플릿 입구).
  - 모듈 테스트: `steps_have_failure_fields_walks_nested`(http 없음·loop 안·if `else` 안·parallel 안 각 참/거짓) · `collect_failure_fields_in_scenario_order`.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --test failure_fields_model` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces. `from_yaml`: `prepare_scenario_steps` 뒤 `reject_setup_failure_fields(sc.setup_steps())?`(첫 칸 든 스텝에서 위 글). `HttpStep {` 리터럴은 `cargo build --workspace --tests` 0 오류까지.
- [ ] **Step 4: ADR-0072** — `docs/adr/0072-failure-fields.md`(MADR, 상태 「수락 — B1」): 맥락(spec 「지금 막힌 일」) · 결정(Global Constraints의 YAML·슬롯·상한·와이어 넷·DB 셋·스냅샷·불변식·비밀 줄을 그대로) · ADR-0071 결정 6(상한은 넓히기만)이 이 상한엔 해당하지 않는 이유(run마다 스냅샷이라 낮춰도 끝난 run 숫자 불변 — spec R6) · 기각한 안(run 전체 합만·어림 상위 K·JSON 창 칸·run 뒤 압축 — spec R11 「검토했지만 쓰지 않는 것」) · B2·B3가 절을 더함.
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` · `cargo build --workspace --tests` 통과.
- [ ] **Step 6: 커밋** `feat(engine): 스텝 failure_fields — 코드·메시지 칸 모델과 경로 검사, 준비 스텝 거절 (B1)`

### Task 2: 엔진 — 실패한 요청의 본문 JSON과 값 관찰

**Files:**
- Modify: `crates/engine/src/checks/mod.rs`(`judge_line` `:833` 경로 갈래의 「어디서 JSON을 읽나」 결정을 공용 함수로 꺼냄 + 새 `pub(crate) fn failure_json`), `crates/engine/src/extract.rs`(`ParsedBody`에 `pub(crate) fn into_shallow(self, body: &[u8]) -> Option<serde_json::Value>` — 이미 읽었으면 다시 읽지 않고 값을 옮김), `crates/engine/src/json_unwrap.rs`(`parse_body_json` `:26` 안에 `#[cfg(test)]` 셈 `DECODED_JSON_PARSES` — `BodyJson::parse`(`cmp.rs:243`)도 이 함수를 부르므로 본문 검사·실패 칸 두 길이 한 셈에 잡힌다; `ParsedBody::shallow`(`extract.rs:121`)는 `serde_json::from_slice`를 직접 부르고 `BODY_JSON_PARSES`를 센다 — 두 셈은 겹치지 않는다; `extract.rs:1452` `parsed_body_shallow_is_parse_body_json`은 결과가 같음만 본다), `crates/engine/src/executor.rs`(`ExecOutcome` `:131` 새 칸 `pub failure_body: Option<Box<FailureBody>>`; 보내기 실패·본문 읽기 실패 갈래 = 칸 있으면 `Some(FailureBody::NoBody)`; 응답 갈래 = `error.is_some() && step.failure_fields.is_some()`일 때만 `failure_json(…)`; `ExecOutcome {` 구조체 리터럴 3곳 `executor.rs:364`·`:459`·`:478`), `crates/engine/src/failure_fields.rs`(관찰), `docs/superpowers/specs/2026-12-20-body-check-b-design.md`(R2 숫자 줄 — 위 「spec에서 바뀌는 것」)
- Test: `crates/engine/tests/failure_fields_observe.rs`(새), 모듈 테스트

**Interfaces:**
- Consumes: Task 1 `FailureFields::prepared`
- Produces:
  - `pub enum FailureBody { Json(serde_json::Value), NotJson, NoBody }`(failure_fields.rs) — **손 `Debug`**(갈래 이름만, `Json`이면 「Json(..)」) — `ExecOutcome`이 `Debug`를 derive하고 `Json`은 얕은 응답 본문 전체를 든다. `ExecOutcome.failure_body: Option<Box<FailureBody>>`(8 B — spec R2 「성공 요청의 `ExecOutcome`은 지금과 같은 크기」는 지킬 수 없어 「8 B 늘고 성공이면 `None`」으로 고친다, 「spec에서 바뀌는 것」).
  - `enum JsonFrom { Bytes, Decoded, NotJson }` + `fn json_from(explicit: Option<ResponseCharset>, bytes_ok: impl FnOnce() -> bool, chosen_is_utf8: impl FnOnce() -> bool) -> JsonFrom`(checks/mod.rs) — 규칙은 지금 `judge_line` 그대로: EUC-KR 지정 → `Decoded`; 아니면 바이트로 읽히면 `Bytes`; 지정(UTF-8)이 있으면 `NotJson`; 자동이고 고른 인코딩이 UTF-8이면 `NotJson`; 그 밖 `Decoded`. `judge_line`은 이 함수를 쓰도록 바꾼다(동작 불변 — 기존 본문 검사 테스트 전부가 지킨다).
  - `pub(crate) fn failure_json(body: &[u8], seed: Option<ParsedBody>, how: BodyText<'_>) -> FailureBody` — `seed`가 있으면 그것으로(이미 읽은 바이트 JSON은 `into_shallow`로 옮김), 없으면 `ParsedBody::new()`; `json_from`대로 `Bytes` → `into_shallow`, `Decoded` → `charset::choose_checked` + `charset::text_of` + `json_unwrap::parse_body_json`(=`BodyJson::parse`와 같은 얕은 값), 실패·`NotJson` → `FailureBody::NotJson`.
  - executor 호출: 본문 검사 실패면 그 `seed`, 상태 코드 실패·추출 실패면 `None`(추출은 `seed`를 이미 옮겼다).
  - 관찰(failure_fields.rs):
    ```rust
    pub struct FieldText<'a> { pub text: &'a str, pub truncated: bool }
    pub enum CodeObs<'a> { Value(FieldText<'a>), NoBody, NotJson, Missing, NotScalar }
    pub enum MsgObs<'a> { NotChosen, Value(FieldText<'a>), NoMessage }
    pub struct FieldsObs<'a> { pub code: CodeObs<'a>, pub message: MsgObs<'a> }
    pub struct NumBuf { /* 정수용 [u8; 20] + 길이, 또는 소수용 String */ }
    pub fn observe<'a>(fields: &FailureFields, body: &'a BodyJson<'_>, max_chars: u32, code_buf: &'a mut NumBuf, msg_buf: &'a mut NumBuf) -> FieldsObs<'a>
    pub fn not_sent_obs(fields: &FailureFields) -> FieldsObs<'static>   // code = NoBody, message = NotChosen
    ```
    `NumBuf`·`FieldText`는 값 글자를 들므로 손 `Debug`(길이만). 모듈 테스트 `debug_hides_observed_text`(`NumBuf`·`FieldText`·`FailureBody::Json`의 `format!("{:?}")`에 값 글자 없음). 집계 쪽 값 그릇의 같은 규칙은 Task 3. `observe`는 `BodyJson::find`(얕은 값 → 없으면 `unwrap_nested`)로 첫 값을 찾고 Global Constraints 「값의 글자」대로 글자를 만든 뒤 L 코드포인트에서 자른다(`char_indices().nth(L)`로 바이트 위치 — 빌린 조각). 코드가 `Value`가 아니면 메시지 칸을 보지 않고 `NotChosen`을 돌려준다(메시지 칸이 없을 때와 같은 값 — 집계는 코드가 값일 때만 메시지를 쓴다). 메시지 칸이 있고 코드가 값이면 `Value` 또는 `NoMessage`(칸 없음·객체·배열·null 모두).
  - `BodyJson`에 `pub fn owned(v: Value) -> BodyJson<'static>`(cmp.rs) — 러너가 `FailureBody::Json` 값을 감싼다.
- [ ] **Step 1: 실패하는 테스트**
  - `failure_fields_observe.rs`(wiremock + `execute_step_with`):
    - `success_has_no_failure_body` — 200 `{"code":"0000"}`·본문 검사 통과 → `failure_body.is_none()`.
    - `no_fields_failure_has_no_failure_body` — 칸 없는 스텝 500 → `None`.
    - `send_failure_is_no_body`(닫힌 포트) · `status_failure_reads_json`(500 `{"code":"E1"}` → `Json`) · `not_json_body`(500 `<html>` → `NotJson`) · `extract_failure_reads_json_again`(추출 경로 없음 → `Json`).
  - executor.rs 모듈 테스트(셈이 `pub(crate)` thread-local이라 통합 테스트에서 못 읽는다 — 기존 `:2274` 셈 테스트 옆, current-thread `#[tokio::test]` + wiremock):
    - `success_parse_counts_unchanged` — 위 성공 요청에서 세 셈이 칸 없는 같은 스텝과 같다(성공 경로 불변).
    - `parse_counts_follow_table` — spec R2 표의 여섯 갈래 × 세 인코딩 열(UTF-8 / 자동·비UTF-8(EUC-KR 바이트 + `charset=euc-kr` 헤더, 지정 없음) / `response_charset: euc-kr`)을 표 한 줄씩 사례로: 실패 요청 하나 뒤 `crate::extract::BODY_JSON_PARSES`(바이트 JSON)·`crate::charset::BODY_DECODES`(글자 풀기)·`DECODED_JSON_PARSES`(푼 JSON)가 「본문 검사 + 칸」 스텝과 「본문 검사만」 스텝의 차이로 정확히 표의 수. (「0」 칸 = 차이 0.)
  - 모듈 테스트 `observe_*`: 글자 값 · 정수 `1001`·음수 `-5`·`u64::MAX` 글자가 `number_text`와 같음 · 소수 `1.5`·`1e21` 글자가 `number_text`와 같음 · `true` · `null`·`{}`·`[]` → `NotScalar` · 경로 없음 → `Missing` · 감싼 JSON 글자 안의 칸(`{"data":"{\"code\":\"E9\"}"}`, 경로 `$.data.code`) → `Value("E9")`(본문 검사 경로와 같은 찾기) · L=3에서 `"가나다"` 잘림 거짓, `"가나다라"` → `("가나다", true)` · 메시지: 코드 값 + 메시지 없음 → `NoMessage`, 코드 `Missing` → 메시지 `NotChosen` · `observe_integer_does_not_allocate` — 세는 할당기 없이: `NumBuf`가 정수에서 `String`을 쓰지 않음을 `matches!`로.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --test failure_fields_observe` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces. spec R2 숫자 줄을 「spec에서 바뀌는 것」대로 고친다.
- [ ] **Step 4: 되돌려 확인** — `failure_json`의 `seed` 재사용을 지우고(늘 `ParsedBody::new()`) `parse_counts_follow_table`의 「본문 검사 실패 · 경로 줄이 JSON을 읽음 · UTF-8」 칸이 RED(0 → 1), 되돌려 GREEN(커밋 메시지에 적는다).
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` 통과(본문 검사·charset·추출 기존 테스트 그대로).
- [ ] **Step 6: 커밋** `feat(engine): 실패한 요청에서만 고른 칸의 값을 관찰 — JSON 출처 결정은 본문 검사와 공용 (B1)`

### Task 3: 엔진 — 값 사전·창 칸·기록 자리·flush

**Files:**
- Modify: `crates/engine/src/failure_fields.rs`(사전·창 칸 자료), `crates/engine/src/aggregator.rs`(`StepWindow` `:182` 새 칸, `Aggregator` `:293` 새 칸, 새 메서드), `crates/engine/src/runner.rs`(`RunPlan` `:63` 새 칸; 진입점 셋 `Aggregator::with_basis(` `:237`·`:1440`·`:2120` 뒤 `.with_failure_field_limits(plan.failure_field_limits)`; 기록 자리 `:869`·`:910`; `MetricFlush` 드레인 6곳·송신 가드 5곳), `crates/worker/src/lib.rs`(`to_run_plan` `:833` — 이 task에선 `FailureFieldLimits::DEFAULT`, Task 4가 할당 값으로), 컴파일만: `RunPlan {` 리터럴 93곳(`grep -rn 'RunPlan {' crates --include='*.rs' | grep -v 'pub struct' | wc -l` = 93)에 `failure_field_limits: FailureFieldLimits::DEFAULT`, `MetricFlush {` 리터럴에 `failure_field_values: vec![]`
- Test: `crates/engine/tests/failure_fields_window.rs`(새, 틀 = `tests/failure_kinds_window.rs`의 `Mode`·`collect_flushes`), `aggregator.rs` 모듈 테스트

**Interfaces:**
- Consumes: Task 2 `FieldsObs`·`observe`·`not_sent_obs`·`FailureBody`·`BodyJson::owned`
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct FailureFieldLimits { pub max_values: u32, pub max_chars: u32 }` + `pub const DEFAULT: Self = Self { max_values: 100, max_chars: 200 }`(failure_fields.rs, lib.rs에서 다시 내보냄). `RunPlan.failure_field_limits: FailureFieldLimits`. `impl Default for FailureFieldLimits`는 `DEFAULT`(100·200)를 돌려준다 — `Aggregator`가 `Default`를 derive하므로 0·0이 되면 사전이 늘 차서 모든 값이 「그 밖의 값」이 된다(`limits_default_is_100_200` 모듈 테스트).
  - `pub struct FailureFieldValue { pub step_id: String, pub slot: Slot, pub id: u32, pub text: Arc<str>, pub truncated: bool }` · `MetricFlush.failure_field_values: Vec<FailureFieldValue>`. **손 `Debug`**: `FailureFieldValue`(ids + 글자 수)·`CodeCell`(`unrecorded_first`는 길이만)·`Dict`(항목 수만) — 감싼 `MetricFlush`·`StepWindow`·`Aggregator`가 `Debug`를 derive한다; 모듈 테스트 `debug_hides_values`.
  - `pub enum MsgRef { Id(u32), NoMessage, Unrecorded }` · `pub struct CodeCell { pub count: u64, pub first_message: Option<MsgRef> /*None = 메시지 칸 없음*/, pub varies: bool, unrecorded_first: Option<Box<str>> /*비공개 — 와이어로 가지 않음*/ }` · `pub struct WindowFields { pub codes: BTreeMap<u32, CodeCell>, pub no_body: u64, pub not_json: u64, pub missing: u64, pub not_scalar: u64, pub other: u64 }` · `StepWindow.failure_fields: Option<Box<WindowFields>>`(그 창의 첫 실패 때 만든다 — `failed_histogram`과 같은 규칙, 성공 경로에 새 일 없음).
  - `impl Aggregator { pub fn with_failure_field_limits(self, l: FailureFieldLimits) -> Self; pub fn record_observed(&mut self, step_id: &str, header_us: u64, body_us: u64, status: u16, failure: Option<&'static str>, loop_index: Option<u32>, fields: Option<FieldsObs<'_>>) -> u64; pub fn record_not_sent_observed(&mut self, step_id: &str, loop_index: Option<u32>, fields: Option<FieldsObs<'_>>); pub fn drain_failure_field_values(&mut self) -> Vec<FailureFieldValue> }` — 옛 `record`·`record_not_sent`는 `fields: None`으로 위임(시그니처 불변 → 기존 테스트 호출 무변경). `fields`는 `failure.is_some()`일 때만 본다(성공이면 무시).
  - 사전(Aggregator 안 `HashMap<String /*step*/, StepDicts>`, `StepDicts { code: Dict, message: Dict }`, `Dict { by_text: [HashMap<Arc<str>, u32>; 2] /*잘림 거짓·참*/, len: u32 }`): 찾기 → 있으면 번호, 없고 `len < max_values`면 새 번호 `len`(글자를 `Arc<str>`로 한 번 복사, `pending`에 같은 `Arc`), 없고 찼으면 「없음」. 코드 「없음」 → 창 `other += 1`(메시지 보지 않음). 메시지 「없음」 → `MsgRef::Unrecorded`.
  - 창 칸 갱신(코드 번호 c, 메시지 m): 처음 본 c → `first_message = m`(`Unrecorded`면 `unrecorded_first = Some(글자 복사)`); 이미 있으면 `varies |= differs(first, m)` — `Id`끼리 번호 비교 · `NoMessage`끼리 같음 · `Unrecorded` 처음 + 새 `Unrecorded` → 글자 비교 · `Unrecorded` 처음 + 새 `Id`/`NoMessage` → 다름 · `Id` 처음 + 새 `Unrecorded` → 다름(같은 부하기 사전에 없는 값은 사전의 어느 값과도 다르다). 메시지 칸 없는 스텝은 `first_message = None`, `varies` 거짓.
  - 러너(`Step::Http` 실행 가지 `:883` 뒤): `let obs = …;`를 `agg.lock().await` **앞**에서 만든다 — `outcome.failure_body`가 `Json(v)`이면 `let bj = BodyJson::owned(v)`(가지 지역) + `observe(&fields, &bj, plan_limits.max_chars, &mut code_buf, &mut msg_buf)`, `NotJson` → `CodeObs::NotJson`, `NoBody` → `CodeObs::NoBody`. `&BodyJson`을 변수에 둔 채 `.await`하지 말 것(`BodyJson`은 `OnceCell` 때문에 `!Sync` → future가 `!Send`가 되어 `tokio::spawn`이 컴파일되지 않는다) — `FieldsObs`(빌린 `&str`)와 `BodyJson` 값 자체만 잠금 너머로 산다. 보내지 않음 가지 `:869` → `record_not_sent_observed(…, http.failure_fields.as_ref().map(not_sent_obs))`. 상한(`max_chars`)은 자르기가 잠금 밖 일이라(spec R2 「잠금 안에서는 사전 찾기와 메시지 비교만」) `agg.lock()` 전에 알아야 한다 → `execute_steps`(`runner.rs:803`)에 마지막 인자 `max_chars: u32` 하나(`grep -n 'execute_steps(' crates/engine/src/runner.rs` = 8줄 = 정의 1 + 호출 7: 진입점은 `plan.failure_field_limits.max_chars`, 재귀 가지는 받은 값 그대로; trace는 자기 executor라 해당 없음).
  - flush: 사전 항목은 **끝난 창과 함께만** 나간다 — `pub fn take_values_with(&mut self, windows: &[StepWindow]) -> Vec<FailureFieldValue>`(창이 비면 빈 벡터를 돌려주고 쌓인 항목을 그대로 둔다, 아니면 전부 꺼냄). 주기 드레인 3곳은 `let drained = g.drain_completed(now_s); let values = g.take_values_with(&drained);`, 마지막 드레인 3곳은 `drain_all` 뒤 무조건 `drain_failure_field_values()`. 근거: 주기 flusher는 500 ms마다 돌아(`runner.rs:285`) 끝난 창도 `reported`도 없는 틱이 있다 — 그 틱에 아직 안 끝난 초의 항목을 꺼내면 송신 가드에 걸려 버려진다. 끝난 창과 함께 내보내면 「항목이 있음 ⇒ 창이 있음」이 구조로 성립해 주기 가드에 새 항이 필요 없다. 그래도 엔진 CLAUDE.md 6+5 규칙대로 송신 가드 5곳에 `|| !failure_field_values.is_empty()`를 단다(방어용 — 위 성질 때문에 결과를 바꾸지 않는다). 항목은 그 번호를 처음 쓴 창보다 먼저(같은 flush의 다른 끝난 창과 함께) 나갈 수 있고, 부하기의 1 MiB 나누기로 같은 flush의 뒤 배치에 실려 창보다 늦게 도착할 수도 있다 — 컨트롤러는 순서와 무관하게 받는다(Task 6).
- [ ] **Step 1: 실패하는 테스트**
  - 모듈 `aggregator.rs`: `values_wait_for_completed_window`(새 값 기록 → `drain_completed(i64::MIN)`(끝난 창 없음)과 `take_values_with(&드레인 결과)`는 둘 다 빈 벡터이고 항목이 남아 있음 → `drain_completed(i64::MAX)`의 창과 함께 그 항목이 나옴 — 경계를 극값으로 줘 실시계 초 경계 flake(`records_and_serializes`)를 피한다) · `window_fields_sum_to_error_count`(값 둘·같은 값 둘·NoBody·NotJson·Missing·NotScalar·사전 참 뒤 새 값 → 창 Σ = `error_count`, 칸 없는 스텝 실패는 `failure_fields == None`) · `success_creates_no_window_fields` · `dictionary_first_come_bounded`(K=2: 값 a,b,c,a → 사전 {a:0,b:1}, c는 `other`, `drain_failure_field_values`가 a,b 한 번씩, 두 번째 드레인은 빈) · `truncated_and_exact_are_distinct`(L=3: `"abc"`(거짓)·`"abcd"`→(`"abc"`,참) 두 번호) · `message_first_and_varies`(같은 코드에 메시지 x,x → `Id(0)`·거짓; x,y → 참; x, 메시지 없음 → 참) · `unrecorded_message_compared_by_text_in_window`(메시지 K=1 사전에 x가 든 뒤 같은 창에서 y,y → `first=Unrecorded`·거짓; y,z → 참) · `unrecorded_text_not_in_drained_values`(Unrecorded 글자가 `failure_field_values`에 없음).
  - `failure_fields_window.rs`: wiremock 응답 셋(`/a` 500 `{"code":"E1","message":"m1"}`, `/b` 200 `{"code":"E2"}` + 본문 검사 실패, `/c` 500 `<html>`) + 닫힌 포트 스텝 + 앞 스텝이 비운 값을 주소에 쓰는 스텝(보내지 않음, A2 요령) — 각 스텝에 칸. loop(`repeat: 2`)·if·parallel 두 갈래·`while` loop 안에 둔다. `window_fields_sum_all_modes`: `Mode::{Closed, Curve, Open}` 각각 모든 flush의 모든 창에서 칸 고른 스텝은 Σ = `error_count`(실패 있는 창은 `failure_fields.is_some()`), 그리고 run 전체에서 코드 값·`no_body`·`not_json`이 모두 0보다 큼. `unique_values_fill_dictionary_once_then_other`: 응답 코드가 요청마다 다른 글자(wiremock `respond_with` 카운터), K=5, 2초 run → 드레인된 사전 항목 정확히 5개, Σ `other` = 실패 수 − 5, 다섯째 항목이 처음 쓰인 창보다 **뒤** 창은 모두 `codes.len() == 0`(초 경계와 무관하게).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --test failure_fields_window` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces.
- [ ] **Step 4: 되돌려 확인** — ① 보내지 않음 가지의 `not_sent_obs`를 `None`으로 바꾸면 `window_fields_sum_all_modes` RED ② `take_values_with`가 창 유무와 상관없이 꺼내게 바꾸면 `values_wait_for_completed_window` RED. 둘 다 되돌려 GREEN(커밋 메시지에 적는다). 송신 가드의 새 항은 방어용이라 되돌려 확인 대상이 아니다.
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` · `cargo build --workspace --tests` · `cargo build -p handicap-worker` 통과.
- [ ] **Step 6: 커밋** `feat(engine): 실패 응답 칸 값 사전과 창 단위 번호 집계 (B1)`

### Task 4: 와이어·부하기 — proto 칸 넷 · 배치 나누기 · 능력 · 할당 상한

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(`Register` `:37` 뒤 `bool collects_failure_fields = 14;  // 실패 응답 칸을 모은다(B1); false = 옛 부하기`, `MetricWindow` `:178` 뒤 `optional FailureFields failure_fields = 11;`, `MetricBatch`에 `repeated FailureFieldValue failure_field_values = 16;`, `RunAssignment` `:242` 뒤 `optional FailureFieldLimits failure_field_limits = 15;`, 새 메시지 넷 — Global Constraints), `crates/proto/build.rs`(`skip_debug`에 `".handicap.coordinator.v1.FailureFieldValue"`), `crates/proto/src/lib.rs`(손 `Debug` — `SetupBundle` 선례 옆), `crates/worker-core/src/client.rs`(`:205` 옆 `collects_failure_fields: true`, 풀 유휴 등록도), `crates/worker/src/lib.rs`(`flush_to_batch` `:961` 창 칸·사전 항목, `flush_to_messages` `:935` 배치 나누기, `to_run_plan` `:833` 새 인자 `failure_field_limits: Option<&pb::FailureFieldLimits>` → 없으면 `DEFAULT`, `:329` 호출에 `assignment.failure_field_limits.as_ref()`), 컴파일만: `pb::MetricWindow {` 리터럴 중 `..Default::default()` 없는 곳(`crates/controller/tests/common/mod.rs`의 가짜 부하기 창은 `None`; `crates/worker/src/lib.rs`의 `hand_built_batch_bytes_pin_field_numbers`는 `None`으로 두어 고정 바이트 불변), `pb::MetricBatch {`·`pb::Register {`·`pb::RunAssignment {` 리터럴(컴파일러가 가리키는 곳 — `Register`는 새 부하기 흉내면 참, 옛 부하기 시험이면 거짓).
- Test: `crates/worker/src/lib.rs` 테스트, `crates/proto/tests/failure_fields_wire_test.rs`(새), `crates/worker-core/src/client.rs` 테스트

**Interfaces:**
- Consumes: Task 3 `MetricFlush.failure_field_values`·`StepWindow.failure_fields`·`FailureFieldLimits`
- Produces: `pb::FailureFields`·`pb::FailureCode`·`pb::FailureFieldValue`·`pb::FailureFieldLimits`, `pb::MetricWindow.failure_fields: Option<pb::FailureFields>`, `pb::MetricBatch.failure_field_values: Vec<pb::FailureFieldValue>`, `pb::Register.collects_failure_fields: bool`, `pb::RunAssignment.failure_field_limits: Option<pb::FailureFieldLimits>`; `pub const MAX_BATCH_FIELD_VALUE_BYTES: usize = 1_048_576`(worker lib).
  - 창 칸 옮기기: `codes`는 `code_id` 오름차순(`BTreeMap` 순), `message` = `MsgRef::Id(n)` → `Some(n as i32)`, `NoMessage` → `Some(-1)`, `Unrecorded` → `Some(-2)`, `None` → `None`. 칸 없는 창 → `None`.
  - 배치 나누기: `flush_to_messages`가 `Vec<WorkerMessage>`를 돌려주는 지금 꼴 그대로 — 사전 항목을 앞에서부터 `prost::encoding::message::encoded_len(16, &v)`(칸 16의 머리 2바이트 `0x82 0x01` + 길이 varint + 본문)로 누적해 1,048,576을 넘기 전까지 첫 배치에, 나머지는 같은 규칙으로 「사전 항목만 든 배치」(run_id·worker_id·`failure_field_values`만, 나머지 기본값)를 이어 붙인다. 항목 하나가 예산보다 크면(불가 — 글자 ≤ 4 × 1,000 B) 그 하나만 든 배치. `ReportedThrough`는 맨 뒤. 건너뛰기 가드(`:1104`)에 `&& failure_field_values.is_empty()`.
- [ ] **Step 1: 실패하는 테스트**
  - proto `failure_fields_wire_test.rs`: `field_numbers_pinned` — 손으로 짠 바이트(`MetricWindow` 칸 11 길이 구분 태그 `0x5a`, `MetricBatch` 칸 16 태그 `0x82 0x01`, `Register` 칸 14 `0x70`, `RunAssignment` 칸 15 `0x7a`)를 `decode`해 값이 들어감 · `failure_field_value_debug_hides_text` — `format!("{:?}", v)`에 글자가 없고 글자 수는 있음 · `code_entry_sizes` — `FailureCode{code_id:999,count:u64::MAX,message:Some(999),varies:true}`를 `FailureFields.codes`에 하나 넣었을 때 `encoded_len` = 21, 갈래 다섯이 모두 `u64::MAX`면 55를 더해 76(spec R4·R11 숫자를 잠근다); 흔한 항목(`count: 999_999, message: Some(999), varies: false`) = 12.
  - worker: `flush_carries_window_fields`(창 칸 → 와이어 값, `Unrecorded` → -2, 칸 없는 창 `None`) · `field_values_split_by_byte_budget`(글자 4,000 B 항목 300개 → 배치 둘 이상, 배치마다 항목 `encoded_len` 합 ≤ 1,048,576, 항목 순서·총수 보존, 창은 첫 배치에만, `ReportedThrough`(있으면) 맨 뒤) · `values_only_flush_is_sent`(창 없고 사전 항목만 → `Some`) · `to_run_plan_takes_assignment_limits`(없음 → 100·200, `{7, 9}` → 7·9, `{0, 5000}` → 1·1,000 — 부하기도 1..=1,000으로 묶는다: 메모리가 K × 4L에 묶이는 근거라 컨트롤러 검증만 믿지 않는다).
  - worker-core: `register_announces_collects_failure_fields`(run 등록·풀 유휴 등록 둘 다 참 — `register_announces_decodes_charset` `:1098` 꼴).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-proto --test failure_fields_wire_test` · `cargo test -p handicap-worker flush_carries_window_fields` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces.
- [ ] **Step 4: 확인** — `cargo test -p handicap-proto` · `cargo test -p handicap-worker` · `cargo test -p handicap-worker-core` · `cargo build --workspace --tests` 통과(`hand_built_batch_bytes_pin_field_numbers` 고정 바이트 불변).
- [ ] **Step 5: 커밋** `feat: 실패 응답 칸 와이어 — 창 칸 11·사전 항목 16(1 MiB씩 나눔)·능력 14·할당 상한 15 (B1)`

### Task 5: 컨트롤러 — 설정 두 줄 · run 스냅샷 · 할당 상한 · 옛 부하기 막기

**Files:**
- Create: `crates/controller/src/failure_fields.rs`(스냅샷 부분 — Task 6·7이 더함), `crates/controller/src/lib.rs`(모듈 등록)
- Modify: `crates/controller/src/settings.rs`(`SETTINGS` `:31`에 두 줄 — Global Constraints, 접근자 `failure_field_max_values(&self) -> u32`·`failure_field_max_chars(&self) -> u32` `:298` 옆), `crates/controller/src/store/runs.rs`(`RunRow` `:343` 옆 `pub failure_fields_snapshot: Option<String>`; `insert` `:348`은 시그니처 그대로 두고 새 `pub async fn insert_with_failure_fields(db, scenario_id, scenario_yaml, profile, env, label, failure_fields_snapshot: Option<&str>) -> sqlx::Result<RunRow>`가 같은 INSERT에 칸을 더한다 — `insert`는 `None`으로 위임(42곳 호출 무변경); SELECT 두 곳 `:402`·`:439`에 칸; `RunRow {` 리터럴 19곳에 칸), `crates/controller/src/store/mod.rs`(migration 0037의 `runs` 칸만 — 표·`run_metrics` 칸은 Task 6이 같은 `ensure_failure_fields`에 더한다), `crates/controller/src/api/runs.rs`(`spawn_run`의 `runs::insert(` `:956` → `insert_with_failure_fields(…, snapshot.as_deref())` — 스냅샷은 그 앞 `parsed`(`:951`)와 `state.settings`로; `build_launch` `:1422`가 `PendingAssignment.failure_fields`를 채움; `pool_old_worker_violation` `:680`에 `collects_failure_fields: bool` 인자와 갈래, 호출 `:1653` 옆), `crates/controller/src/grpc/coordinator.rs`(`PendingAssignment` `:116` 옆 `pub failure_fields: Option<Arc<FailureFieldsSnapshot>>`; `WorkerCaps` `:130`·`CURRENT` `:142`에 `collects_failure_fields`; `PoolEntry` `:224` 옆; 풀 등록 분해·갱신 `:902`·`:944`·`:974`; 새 `pool_workers_without_failure_fields`(`:1241` 꼴); `reject_old_worker` `:2275` 빠른 길 `:2281`(능력이 모두 참이면 즉시 `None` — 여기에 `&& caps.collects_failure_fields`를 빠뜨리면 옛 부하기가 막히지 않는다)·읽는 칸·갈래(charset 뒤); 등록 자리 `WorkerCaps` 채우기 `:2849`; 새 `old_worker_failure_fields_message`(`:2645` 옆); 할당 만들기(`assignment_for`)가 `failure_field_limits: rw.base.failure_fields.as_ref().map(|s| pb::FailureFieldLimits{max_values: s.max_values, max_chars: s.max_chars})`), `crates/controller/tests/common/mod.rs`(가짜 부하기 caps `:116`·`:125`·`:177`에 칸 — 기본 참), `crates/controller/tests/old_worker_body_check_test.rs`(사례 추가), 컴파일만: `PendingAssignment {` 리터럴 14곳 `failure_fields: None`, `WorkerCaps {` 19곳, `pb::Register {` 리터럴.
- Test: `failure_fields.rs` 모듈 테스트, `settings.rs` 테스트, `store/runs.rs` 테스트, `coordinator.rs` 테스트, `api/runs.rs` 테스트, `tests/old_worker_body_check_test.rs`

**Interfaces:**
- Consumes: Task 1 `collect_failure_fields`·`steps_have_failure_fields`·`FieldSource`; Task 4 `pb::FailureFieldLimits`·`pb::Register.collects_failure_fields`
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)] pub struct FailureFieldsSnapshot { pub max_values: u32, pub max_chars: u32, pub steps: Vec<SnapshotStep> }` · `pub struct SnapshotStep { pub step_id: String, pub code: String, pub message: Option<String> }`(`message`는 `null`로 직렬화 — 키 있음) · `pub fn snapshot_of(sc: &Scenario, max_values: u32, max_chars: u32) -> Option<FailureFieldsSnapshot>`(본 스텝만 `collect_failure_fields(&sc.steps)`, 비면 `None`) · `impl FailureFieldsSnapshot { pub fn to_json(&self) -> String; pub fn from_json(s: &str) -> Option<Self>; pub fn step(&self, id: &str) -> Option<&SnapshotStep> }`.
  - `PendingAssignment.failure_fields`는 `build_launch`가 스냅샷 JSON을 다시 읽지 않고 `spawn_run`이 만든 값을 받는다(`build_launch`에 인자 `failure_fields: Option<Arc<FailureFieldsSnapshot>>` — 호출자 둘은 컴파일러가 가리킨다). 준비를 컨트롤러가 나눠 실행해도 칸은 본 스텝에만 있으므로 `shared`와 무관.
  - 옛 부하기 글: `pub fn old_worker_failure_fields_message(worker_ids: &[String]) -> String` = `format!("부하기 {subject} 옛 버전이라 실패 응답 칸을 모으지 못합니다 — 그 부하기를 새 버전으로 올리거나 스텝의 실패 응답 칸을 빼고 실행하세요")`(`old_worker_subject` 재사용).
  - 갈래 순서(`reject_old_worker`·`pool_old_worker_violation`): body → bundles → checks_body → decodes_charset → **failure_fields**(옛 부하기가 여럿 모자라면 앞 사유가 이긴다 — 기존 순서 유지).
- [ ] **Step 1: 실패하는 테스트**
  - settings: `failure_field_limits_registered`(두 키의 기본·범위·단위·`mutable`·`Group::Limits`; PUT 1,001 → 400이고 본문 사유에 「1~1000 범위」가 들어 있음(`settings.rs:191` 글 꼴), 0 → 400, 1,000 → 200 — 기존 settings API 테스트 꼴, US3 「이유와 함께 거절」).
  - `failure_fields.rs`: `snapshot_lists_main_steps_in_order`(loop·parallel 안 포함, `message` 없는 스텝은 `null`) · `snapshot_none_without_fields` · `snapshot_json_round_trip`(JSON 글자가 Global Constraints 모양과 바이트 같음).
  - store: `insert_with_failure_fields_round_trip`(`get`·목록 둘 다 같은 글자, `insert`는 NULL).
  - api/runs: `spawn_run_snapshots_current_limits`(설정 7·9로 바꾼 뒤 run 생성 → 행 스냅샷 `max_values:7,max_chars:9`; 설정을 다시 바꿔도 그 행은 그대로) · `build_launch_carries_failure_fields`(`PendingAssignment.failure_fields`가 스냅샷과 같음, 칸 없는 시나리오는 `None`) · `pool_rejects_old_worker_for_failure_fields`(풀 예약에 `collects_failure_fields` 거짓 부하기 → 그 글, 칸 없는 run은 통과).
  - coordinator: `reject_old_worker_failure_fields_run_only`(칸 있는 run + 능력 거짓 → 글·run failed; 칸 없는 run → `None`) · `assignment_carries_failure_field_limits`(할당 `failure_field_limits == Some({7,9})`, 칸 없는 run은 `None`) · `pool_reregister_updates_collects_failure_fields`(A3 최종 리뷰 F4 꼴).
  - `tests/old_worker_body_check_test.rs`: `old_worker_blocked_for_failure_fields_scenario`(실제 run 생성 → 옛 능력 가짜 부하기 등록 → run `failed`·message가 그 글).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller failure_field` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces. `ensure_failure_fields`(이 task에선 `runs.failure_fields_snapshot` ALTER 가드만, `connect()` 끝 `// migration 0037 (Rust-guarded; see fn)`). `/new-migration` 4)의 교차검증(MISSING 0줄).
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller` · `cargo build --workspace --tests` 통과.
- [ ] **Step 5: 커밋** `feat(controller): 실패 응답 칸 상한 설정·run 스냅샷·할당 상한·옛 부하기 막기 (B1)`

### Task 6: 컨트롤러 — 받기·거르기·저장 (migration 0037 나머지)

**Files:**
- Modify: `crates/controller/src/store/mod.rs`(`ensure_failure_fields`에 `run_metrics.failure_fields BLOB` ALTER 가드 + `run_failure_field_values` `CREATE TABLE IF NOT EXISTS`), `crates/controller/src/store/metrics.rs`(`MetricRow` `:8`에 `pub failure_fields: Option<Vec<u8>>` — **`WindowWithHdr`에는 넣지 않는다**(`windows_with_hdr`는 `fetch_all`이라 칸 전부가 한꺼번에 메모리에 올라 최대 경우 ≈ 7.58 GB, spec R11 「리포트 훑는 동안 … 늘까: 아니요」·R5 「스냅샷이 NULL이면 새 칸을 읽지도 않는다」 위반); 새 `pub struct FailureValueRow { run_id, worker_id, step_id, slot: i64, id: i64, text: String, truncated: bool }`; 새 `pub async fn insert_batch_with_fields(db, rows, body_rows, values: &[FailureValueRow])` — 지금 `insert_batch_with_body` `:38` 본문을 옮기고 같은 `tx`에서 `INSERT OR IGNORE INTO run_failure_field_values`, `insert_batch_with_body`는 `&[]`로 위임(호출 13곳 무변경); 빈 입력 조기 반환 `:43`은 `rows.is_empty() && body_rows.is_empty() && values.is_empty()`로 — 지금 꼴을 그대로 옮기면 사전 항목만 든 배치가 저장되지 않는다; INSERT `:55`에 칸; 새 `pub fn failure_field_cells<'a>(db: &'a Db, run_id: &'a str, range: Option<(i64, i64)>) -> impl Stream<Item = sqlx::Result<FieldCellRow>> + 'a`(`SELECT ts_second, step_id, worker_id, error_count, failure_fields FROM run_metrics WHERE run_id = ? [AND ts_second >= ? AND ts_second < ?] ORDER BY ts_second, step_id, worker_id`(표 열쇠 `(run_id, ts_second, step_id, worker_id)` 순 — SQLite 정렬 없음), `.fetch()` 스트림 — 행을 쌓지 않는다; `FieldCellRow { ts_second, step_id, worker_id, error_count, failure_fields: Option<Vec<u8>> }`); 새 `pub async fn failure_values_for_step(db, run_id, step_id) -> sqlx::Result<Vec<FailureValueRow>>`(`ORDER BY worker_id, slot, id`); 새 `pub async fn stored_failure_fields_snapshot(db, run_id) -> sqlx::Result<Option<String>>`), `crates/controller/src/store/scenarios.rs`(삭제 목록 `:242`–`:260`에 `"run_failure_field_values"` + 연쇄 테스트), `crates/controller/src/grpc/coordinator.rs`(`ingest_metrics` `:3511` — 스냅샷 찾기·거르기·새 쓰기 함수), `crates/controller/src/failure_fields.rs`(거르기), 컴파일만: `MetricRow {` 리터럴(컴파일러가 가리키는 곳 — `failure_fields: None`)
- Test: `failure_fields.rs` 모듈 테스트, `store/metrics.rs`·`store/mod.rs`·`store/scenarios.rs` 테스트, `coordinator.rs` 테스트

**Interfaces:**
- Consumes: Task 4 와이어 칸, Task 5 `FailureFieldsSnapshot`·`PendingAssignment.failure_fields`
- Produces:
  - `pub fn sanitize_values(snap: &FailureFieldsSnapshot, run_id: &str, worker_id: &str, vals: &[pb::FailureFieldValue]) -> (Vec<FailureValueRow>, usize /*버린 수*/)` — 스냅샷에 그 스텝이 있고, 슬롯이 0이거나(1이면 그 스텝 `message`가 `Some`), `id < max_values`인 항목만; 글자는 `max_chars` 코드포인트로 다시 자르고 자르면 `truncated = true`.
  - `pub fn sanitize_window_fields(snap: &FailureFieldsSnapshot, step_id: &str, error_count: u64, f: Option<&pb::FailureFields>) -> WindowFieldsVerdict` — `enum WindowFieldsVerdict { Store(Vec<u8>), Null, NullRejected(&'static str /*고정 사유*/) }`: 스냅샷에 스텝이 없으면 `Null`(칸 없는 스텝 — 경고 없음, 부하기가 칸을 실었으면 `NullRejected("step_not_in_snapshot")`); `f == None` → `Null`; `codes.len() > max_values`·`code_id >= max_values`·같은 `code_id` 두 번·`count == 0`·메시지 칸 없는 스텝에 `message` 있음·메시지 칸 있는 스텝에 `message` 없음·`message >= max_values as i32`·`message < -2`·합 `checked_add` 넘침·Σ ≠ `error_count` → `NullRejected(사유)`; 그 밖 → `Store(f.encode_to_vec())`(받은 값 그대로 다시 인코딩 — 모르는 칸은 prost가 이미 버렸다). 사유 낱말: `too_many_codes`·`code_id_out_of_range`·`duplicate_code_id`·`zero_count`·`message_shape`·`message_out_of_range`·`overflow`·`sum_mismatch`·`step_not_in_snapshot`.
  - `ingest_metrics`: 스냅샷 = 같은 `runs` 잠금 블록 `:3519`에서 `rw.base.failure_fields.clone()`; run이 메모리 표에 없고 배치에 `failure_fields` 있는 창이나 `failure_field_values`가 있을 때만 `stored_failure_fields_snapshot` 한 번(실패 → warn + 새 칸 없이 저장, 지금 `stored_basis` 꼴). 스냅샷 없음 → 창 칸 모두 NULL·사전 항목 버림(부하기가 실었으면 고정 문구 warn 한 줄). 사유별 `NullRejected` 수와 버린 사전 항목 수를 배치마다 사유별 warn 한 줄(run·부하기 id·건수, 글자 없음 — A2 `sanitize_window_kinds` 꼴). 쓰기는 `insert_batch_with_fields` 한 번(같은 트랜잭션).
- [ ] **Step 1: 실패하는 테스트**
  - store: `ensure_failure_fields_is_idempotent`(옛 모양 DB에 두 번 → 칸 둘·표 하나, 옛 행 NULL — `ensure_run_metrics_failure_kinds_is_idempotent_and_null_for_old_rows` `:747` 꼴) · `insert_and_stream_failure_fields`(`Some(bytes)`·`None` 행 → `failure_field_cells`가 같은 값을 `ts_second, step_id, worker_id` 순으로, 범위 `[lo,hi)` 밖 행 없음) · `values_insert_or_ignore_first_wins`(같은 키 두 번 → 첫 글자) · `values_and_windows_same_transaction`(사전 항목 쓰기가 실패하도록 표를 `DROP`한 연결에서 → 창 행도 없음) · scenarios `delete_cascade_removes_failure_values`.
  - `failure_fields.rs`: `sanitize_values_*`(스냅샷 밖 스텝·메시지 칸 없는 스텝의 슬롯 1·`id == K` 버림, `id == K-1` 저장, L=3에서 글자 `"가나다라"`·잘림 거짓 → `"가나다"`·참) · `sanitize_window_fields_rejects`(위 사유마다 한 사례 + 통과 사례의 `Store` 바이트를 다시 풀면 같은 값; `NullRejected`의 사유 낱말 단언).
  - coordinator: `ingest_stores_fields_and_values`(가짜 배치 → DB 창 칸 바이트·사전 행) · `ingest_without_snapshot_drops_fields`(칸 없는 run에 칸 실은 배치 → 창 NULL·사전 0행, 다른 칸은 저장) · `late_values_after_run_left_memory_are_stored`(run을 메모리 표에서 뺀 뒤 사전 항목만 든 배치 → DB 스냅샷으로 걸러 저장) · `warn_has_no_value_text`(거른 배치의 로그 캡처에 값 글자 없음 — 기존 로그 캡처 도우미가 있으면 그것으로, 없으면 이 사례는 코드 리뷰 항목으로 두고 테스트하지 않는다고 커밋 메시지에 적는다).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller sanitize_window_fields` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces. `/new-migration` 4) 교차검증 다시.
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller` · `cargo build --workspace --tests` 통과.
- [ ] **Step 5: 커밋** `feat(controller): 실패 응답 칸 받기·거르기·저장 — run_metrics.failure_fields·값 사전 표 (B1)`

### Task 7: 리포트 JSON + UI 스키마(같은 커밋)

**Files:**
- Modify: `crates/controller/src/report.rs`(`ReportStep` `:301` 새 칸 + 새 타입들; `ReportStep {` 리터럴 13곳 `failure_fields: None`), `crates/controller/src/failure_fields.rs`(붙이기), `crates/controller/src/api/runs.rs`(`build_reports_from_row` `:2136`이 `build_report`를 부른 바로 뒤, 그 리포트의 범위(유지 구간이면 `SteadyScope`의 `[lo,hi)`, 전체면 `None`)로 `attach_failure_fields`를 부른다 — 첫째·둘째 리포트 각각), `ui/src/api/schemas.ts`(`ReportStepSchema` — `.strict()`라 서버 칸과 같은 커밋), `ui/src/scenario/model.ts`(`HttpStepModel` `:223`–`:235`가 `.strict()`라 `failure_fields`가 든 시나리오는 리포트 스텝 이름·에디터·RunDialog·스케줄·모니터·인쇄의 시나리오 읽기가 모두 실패한다 → `failure_fields: FailureFieldsModel.optional()` 추가, `FailureFieldsModel = z.object({ code: z.string().min(1), message: z.string().min(1).optional() }).strict()`(길이 상한 없음 — Zod `.max`는 UTF-16 단위라 엔진의 코드포인트 500자(`MAX_CHECK_PATH_CHARS`)와 어긋나 엔진이 받는 경로를 UI가 거부한다; 길이·문법 안내는 B2 에디터가 `cpLen`으로 — `bodyCheck.ts`의 `bodyCheckIssue` 선례); 맵 값은 거부(엔진과 같다). 에디터 칸·문구는 B2 — B1은 「읽고 그대로 다시 쓴다」만)
- Test: `failure_fields.rs` 모듈 테스트, `crates/controller/tests/failure_fields_report_test.rs`(새), `ui/src/api/__tests__/schemas.failureFields.test.ts`(새)

**Interfaces:**
- Consumes: Task 6 `failure_field_cells`·`failure_values_for_step`, Task 5 `RunRow.failure_fields_snapshot`
- Produces(직렬화 모양 — 키 이름·순서 그대로):
  ```rust
  pub struct FailureFieldsReport {
      pub code_path: String,
      #[serde(skip_serializing_if = "Option::is_none")] pub message_path: Option<String>,
      pub max_values: u32,
      pub max_chars: u32,
      /// None = 기록 없음
      pub counts: Option<FailureFieldCounts>,
  }
  pub struct FailureFieldCounts {
      pub codes: Vec<FailureCodeRow>,
      pub no_body: u64, pub not_json: u64, pub missing: u64, pub not_scalar: u64,
      pub other: u64,
  }
  pub struct FailureCodeRow {
      pub value: String, pub truncated: bool, pub count: u64,
      #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<MessageState>,
  }
  #[serde(tag = "state", rename_all = "snake_case")]
  pub enum MessageState {
      Same { text: String, truncated: bool },
      NoMessage,
      Varies { first: FirstMessage },
      Unknown,
  }
  #[serde(tag = "kind", rename_all = "snake_case")]
  pub enum FirstMessage { Text { text: String, truncated: bool }, NoMessage, Unrecorded }
  ```
  `ReportStep.failure_fields: Option<FailureFieldsReport>` `#[serde(default, skip_serializing_if = "Option::is_none")]` — 스냅샷이 NULL이거나 그 스텝이 스냅샷에 없으면 키 없음. 양방향 derive(controller CLAUDE.md).
  - `pub async fn attach_failure_fields(db: &Db, run: &RunRow, range: Option<(i64, i64)>, report: &mut ReportJson) -> sqlx::Result<()>` — 스냅샷 NULL이면 즉시 반환(DB를 읽지도 않음). 그 밖: `failure_field_cells` 스트림 한 번(범위 `[lo, hi)` — `build_report`의 `counted`와 같은 식; 초 순이라 모든 스텝의 숫자 상태를 함께 들고(spec R11 ≤ S×W×K 항목) 스트림이 끝난 뒤 스텝 하나씩 사전을 읽는다), 칸 고른 스텝의 행마다: NULL + `error_count == 0` → 지나감 · NULL + `> 0` → 그 스텝 기록 없음 · 풀기 실패·Σ ≠ `error_count` → 기록 없음 · 그 밖 (스텝, 부하기, 코드 번호)별 숫자 상태 `{count, earliest: (ts, MsgRefWire), recorded: Option<i32 /*-1 또는 번호*/>, recorded_multi: bool, unrecorded: bool, varies: bool}` + 갈래 다섯 합(`saturating_add`). 훑기 끝나면 스텝 하나씩 `failure_values_for_step`으로 (부하기, 슬롯, 번호) → 글자; 쓰인 번호가 사전에 없으면 그 스텝 기록 없음. 코드 글자(+잘림)로 합쳐 메시지 상태를 spec R5의 여섯 규칙대로(규칙 3 = 부하기마다 `recorded`를 글자로 풀어 비교, 규칙 4 = 같은 부하기 안 `recorded.is_some() && unrecorded`), 「처음 받은 것」 = 가장 이른 (ts, 부하기 id). 정렬 = 건수 내림차순, 같으면 글자 오름차순(잘림 거짓 먼저); K줄을 넘으면 뒤 건수를 `other`에 더하고 자름. 사전은 그 스텝을 마치면 버린다.
  - UI: `failure_fields: FailureFieldsReportSchema.optional()` — `.strict()` 객체, `message_path` `.optional()`, `counts` `.nullable()`(서버는 `None`을 `null`로 보낸다 — 키는 늘 있음), `MessageState`·`FirstMessage`는 `z.discriminatedUnion`. 숫자 `z.number().int().nonnegative()`.
- [ ] **Step 1: 실패하는 테스트**
  - `failure_fields.rs`(행 픽스처 + 메모리 DB): `merge_by_text_across_workers`(부하기 둘이 `"E1"`을 번호 0·3으로 → 한 줄, 건수 합) · `same_message_is_same`·`message_none_is_no_message` · `varies_flag_in_any_window_is_varies` · `two_recorded_texts_across_workers_is_varies` · `recorded_and_unrecorded_same_worker_is_varies` · `unrecorded_on_one_worker_is_unknown_not_varies`(부하기 A는 -2만, B는 `"X"`만 → `Unknown`) · `first_message_is_earliest_window`(같은 초면 부하기 id 오름차순) · `null_row_with_errors_makes_step_unrecorded`·`null_row_without_errors_is_fine` · `unknown_id_makes_step_unrecorded` · `sum_mismatch_row_makes_step_unrecorded` · `follows_range`(범위 밖 행만 기록 없음 → 기록 있음, 건수는 범위 안만) · `top_k_after_merge_moves_rest_to_other`(K=2, 세 코드 5·3·1 → 두 줄 + `other` +1, 불변식 유지) · `sort_ties_by_text` · `no_snapshot_reads_nothing`(스냅샷 NULL이면 `failure_values_for_step`를 부르지 않음 — 표를 `DROP`한 DB에서도 `Ok`·키 없음) · `invariant_holds`(모든 사례에서 기록 있음이면 Σ codes + 갈래 + other = 그 스텝 `error_count`).
  - `failure_fields_report_test.rs`(실제 `build_report_for_run`): `report_json_shape`(키 이름·`counts: null`·`message_path` 없음 사례를 `serde_json::Value`로 `contains_key` 단언 — controller CLAUDE.md `Value::Null` 함정) · `old_run_has_no_key`(스냅샷 NULL run → 스텝 JSON에 `failure_fields` 키 없음) · `steady_basis_uses_range`(`?basis=steady` 리포트와 `whole` 리포트가 각자 범위의 합).
  - 기존 `tests/old_run_bytes_test.rs`가 고치지 않고 통과(Step 4).
  - UI `schemas.failureFields.test.ts`: 네 메시지 상태 + `counts: null` + 키 없는 스텝 통과 · 모르는 키 거부 · `counts` 키 빠짐 거부.
  - UI `ui/src/scenario/__tests__/model.failureFields.test.ts`: `failure_fields: {code: "$.code", message: "$.message"}`·`{code: "$.code"}` 스텝이 `ScenarioModel` 통과 · `{code: {header: X}}`·`{codee: …}` 거부 · YAML 문서 왕복(`yamlDoc`의 기존 왕복 도우미)에서 `failure_fields` 블록이 바이트 그대로.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller --lib failure_fields::` · `cd ui && pnpm test schemas.failureFields`.
- [ ] **Step 3: 구현** — 위 Interfaces.
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller`(특히 `old_run_bytes_test`·`report_test`·`latency_basis_report_test`·`report_memory_test`) · `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 5: 커밋** `feat: 리포트 스텝별 실패 응답 칸 집계 failure_fields + UI 리포트·시나리오 스키마 (B1)`

### Task 8: 끝에서 끝 — 실제 부하기 run + 비용 측정

**Files:**
- Create: `crates/controller/tests/failure_fields_e2e.rs`, `crates/controller/tests/failure_fields_cost_test.rs`(`#[ignore]`)
- Test: 위 둘

**Interfaces:**
- Consumes: Task 1–7 전부, e2e 틀 = `crates/controller/tests/e2e_test.rs`의 `worker_bin_path()`·run 생성·리포트 읽기
- [ ] **Step 1: e2e 테스트**(`cargo build -p handicap-worker` 뒤): wiremock이 요청마다 차례로 `500 {"code":"E1","message":"잠김"}`·`200 {"code":"E2","message":"m-<n>"}`(본문 검사 `$.code one_of ["0000"]` 실패)·`200 {"code":"0000"}`(성공)·`503 <html>`을 돌려주는 스텝(코드·메시지 칸) + 칸 없는 스텝, closed 2 VU·3초. `failure_fields_e2e_counts_match_errors`: 리포트 그 스텝 `counts`가 `Some`, Σ = 그 스텝 `error_count`, `E1`의 메시지 `Same{"잠김"}`, `E2`의 메시지 `Varies`, `not_json > 0`, 칸 없는 스텝은 키 없음. `settings_limits_reach_worker`: 설정 `failure_field_max_values` = 1로 바꾼 run → 코드 한 줄 + `other > 0`, 리포트 `max_values == 1`. `chosen_fields_only_are_stored`: 응답 본문의 고르지 않은 칸에 표지 글자 `SECRET-MARKER-7f3a`(예: `{"code":"E1","message":"잠김","token":"SECRET-MARKER-7f3a"}`)를 두고 → 리포트 JSON 글자와 `run_failure_field_values`의 모든 `text`·`run_metrics.failure_fields` 바이트에 그 표지가 없음(US4). `old_worker_rejected`는 Task 5 테스트가 덮으므로 여기엔 없다.
- [ ] **Step 2: 비용 측정 테스트**(`#[ignore]`, 숫자는 `eprintln!` — 단언은 공허 방지용 하나씩):
  - `report_scan_cost` — `report_memory_test.rs`의 세는 할당기(`GlobalAlloc` `Counting`, `:13`–`:45`)·`report_rows`·`run_row` 꼴로(이 파일은 테스트 하나 — 할당 측정이 병렬 테스트와 섞이지 않게; 시간 측정은 Task 8의 다른 파일로) 3,600초 × 스텝 10 × 부하기 1: (a) 스냅샷 NULL (b) 스냅샷 있음·실패 없음(창 칸 NULL·`error_count` 0) (c) 10% 행이 코드 5가지 칸 (d) 모든 행이 코드 100가지 칸(K=100) — `attach_failure_fields` 최고 할당 바이트·5회 최소 시간, 임시 파일 DB의 `page_count × page_size`. 단언: (c)의 한 스텝 Σ가 기대값 · (d)의 최고 할당이 초 수를 360초로 줄인 같은 사례의 1.5배 이하(run 길이에 따라 늘지 않음 — spec R11).
  - `window_cell_bytes` — K=100·1,000에서 최악 칸(`code_id` 0..K, `count = u64::MAX`, `message = Some(999)`, `varies`, 갈래 다섯 `u64::MAX`) `encoded_len` = **2,053·20,925**(0은 기본값이라 칸이 빠지고 127 이하 번호는 1바이트 varint — 계산: 항목마다 `1+v(id)`(id>0) + `1+10` + `1+v(1998)` + `2`, 바깥 `1+v(len)`; spec R11의 2,155·21,055는 번호를 모두 2바이트로 본 상한) 그리고 각각 ≤ spec 상한, 흔한 칸(코드 5, 건수 999,999) ≤ 80(spec R11 표). 이 테스트는 `#[ignore]` 밖(`failure_fields_wire_test.rs`로 옮겨 게이트가 돌린다 — 숫자를 잠그는 단언이라).
- [ ] **Step 3: 확인** — `cargo test -p handicap-controller --test failure_fields_e2e` 통과 · `cargo test -p handicap-controller --release --test failure_fields_cost_test -- --ignored --nocapture --test-threads=1`의 숫자를 커밋 메시지에 적는다.
- [ ] **Step 4: 커밋** `test: 실패 응답 칸 끝에서 끝 run + 비용 측정 (B1)`

---

## 라이브 검증·성능 (구현 뒤 — 슬라이스 파이프라인 5단계)

- `/perf-ab master`: ① 칸 없는 시나리오 성공 요청 ② 칸 있는 시나리오 성공 요청 — 둘 다 master와 범위 겹침(US3). ③ 같은 빌드에서 실패만 나오는 응답(응답기 `--body-file`)으로 칸 있음 대 없음 요청당 CPU(`/perf-ab --base-scenario`) — 숫자를 build-log에.
- `/live-verify`(API만 — 화면은 B3): 응답기가 코드·메시지를 섞어 돌려주는 run → `GET /api/runs/{id}/report`의 `failure_fields`를 US1·US2 문장에 대어 확인 · 설정 PUT으로 K=1,000·L=1,000 + 메시지에 시각이 섞인 응답으로 120초 run → 부하기·컨트롤러 RSS가 run 길이에 따라 늘지 않음(`ps -o rss=` 10초마다), DB 크기(US3) · 옛 부하기 흉내는 Task 5 테스트로 갈음(라이브에 옛 바이너리가 없다 — build-log에 근거).
- 보안 표면 게이트: 요청 실행·응답 값 저장이라 `security-reviewer` 대상(finish-slice §0 grep).
