# 요청별로 양을 다르게 보내기 A1 — 흐름 스텝 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 시나리오에 「흐름 나누기」(`type: mix`) 스텝을 YAML로 적으면 동시 사용자·고정 RPS·곡선·계단 run이 흐름을 차례로 똑같이 돌고, 미리 실행은 모든 흐름을 돈다. 비율·목표는 없다(A2).

**Architecture:** 엔진이 `Step::Mix`를 맨 위 본 스텝 하나로만 받는다(`from_yaml`이 거절). 부하 진입점 셋은 반복마다 「앞 → 고른 흐름 → 뒤」 세 조각을 기존 `execute_steps`로 차례로 돌린다 — `execute_steps` 자체는 흐름을 모른다. 흐름을 고르는 식·조각 나누기·라벨은 새 모듈 `crates/engine/src/mix.rs` 하나에 두고 부하와 미리 실행이 같이 쓴다. 운영 모니터와 스텝 템플릿은 거절하고, 옛 부하기는 능력 표지로 부하 전에 막는다. 에디터는 읽기 전용 한 줄이고, YAML 훑기는 `flows[].steps`까지 내려간다.

REVIEW-GATE: APPROVED

**Tech Stack:** Rust(engine·controller·worker·worker-core·proto·tui), TypeScript·React(Zod·`yaml` Document API·Vitest + RTL). migration 없음.

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — A1 = **R1** · **R7** · **R9 끝**(「A1과 B 사이의 에디터」) · 확인 방법 「흐름 차례(A1)」. A2–E는 범위 밖.

## 사용자 스토리 (US) — spec에서 그대로, A1이 맡는 부분

- **US3(A1 부분)**: QA가 구매 전에 배당률 조회가 꼭 필요한 것처럼 순서가 있는 서비스에서 … 성공하면 **순서를 지키면서** … 나간 것을 본다. (A1: 흐름 안 순서와 뽑은 값이 지켜진다. 숫자대로 나가는 것은 A2.)
- **US4**: QA가 로그인이 필요한 서비스에서 로그인을 준비 스텝에 한 번만 적고 실행하면 — 성공하면 구매가 급증해도 로그인 요청은 준비 스텝에서 정한 횟수뿐인 것을 본다. (A1: 흐름이 몇 개든 준비는 지금과 같은 횟수.)

US1·US2·US5는 A2 이후다.

## Global Constraints

- **모델**: `{ type: mix, id, name, flows: [{ name, steps }] }`, `deny_unknown_fields`(스텝·흐름 둘 다). `flows` 1–50개, 흐름 이름은 공백뿐이어도 안 되고 서로 다르며(글자 그대로 비교) 100 코드포인트 이하, 쓸 수 없는 글자는 `is_forbidden_text_char`와 같은 집합, `steps` 1개 이상. 맨 위 본 스텝에만, 시나리오에 하나만. 흐름 안에는 http·loop·if·parallel 모두.
- **오류 글(byte-exact)** — 새 `EngineError` 변형을 만들지 않고 `BodyCheckInvalid`에 싣는다(ADR-0072 결정 3의 선례). `흐름 나누기 오류 — 스텝 「{이름}」({id}): {사유}`, 사유(번호는 1부터):
  - `흐름은 1개 이상 50개 이하여야 합니다`
  - `{n}번째 흐름의 이름이 비어 있습니다`
  - `{n}번째 흐름의 이름은 100자 이하여야 합니다`
  - `{n}번째 흐름의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다`
  - `{a}번째와 {b}번째 흐름의 이름이 같습니다`
  - `{n}번째 흐름에 스텝이 없습니다`
  - `맨 위 본 스텝에만 둘 수 있습니다(반복·조건·동시·다른 흐름 안에는 둘 수 없습니다)`
  - `시나리오에 하나만 둘 수 있습니다`
  - 스텝 템플릿(422): `스텝 템플릿에는 흐름 나누기를 담을 수 없습니다`
- **실행**: 고른 흐름은 반복을 시작할 때 `record_branch(mix id, "flow_{i}")`(0부터). 닫힌 방식 `(vu_id + 그 VU의 반복 번호) mod F`, 도착률 방식 `(shard_index + 그 부하기의 시작 순번) mod F`. 덧셈은 `u64`로. `vu_offset`을 도착률 식에 쓰지 않는다. 도착률 방식은 흐름별 합 = 「시작」(`CountKind::Launched`) 수이고, 스케줄러는 집계 잠금을 기다리지 않는다.
- **모니터 사유(byte-exact)**: `흐름 나누기 지원 안 함`.
- **옛 부하기 글(byte-exact)**: `부하기 {subject} 옛 버전이라 흐름 나누기가 든 시나리오를 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 흐름 나누기가 없는 시나리오로 실행하세요`.
- **화면 문구(byte-exact, 모두 `ko.ts`)**: 종류 이름 `흐름 나누기` · 줄 `{이름}` + ` — 흐름 {n}개: {이름들을 ", "로}` · `YAML에서 고칩니다` · 막힌 단추 `title` `흐름 나누기 안의 스텝은 YAML에서 옮기거나 지웁니다` · 템플릿 창 `흐름 나누기는 템플릿에 담을 수 없습니다` · 보드 편집 `이 시나리오에는 흐름 나누기가 있어 운영 모니터에서 점검할 수 없습니다. 칸에는 「흐름 나누기 지원 안 함」으로 보입니다.` · 미리 실행 흐름 머리 `흐름 {i}/{n}: {이름}` · 슬롯 권장 `측정됨: 가장 긴 흐름 기준 반복 1회 ~{ms}ms`.
- 「갈래」·「받은」을 문구에 쓰지 않는다. 문구·주석에 변명 주석 금지(working-rules §7).
- **안 쓰는 run은 그대로**: `mix` 없는 시나리오의 미리 실행 JSON은 바이트가 같고(새 키 생략), 부하 경로의 추가 비용은 반복당 `Option` 확인 1번·요청당 0.
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1` · cargo 커밋은 단일 FOREGROUND 600000ms). UI 게이트 `pnpm lint && pnpm test && pnpm build`. `tdd-guard`: **테스트 파일 편집을 가장 먼저**. 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.

## spec에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- `mix`가 든 시나리오를 `from_yaml` 없이 만들어(테스트의 `serde_yaml::from_str`) 중첩으로 넣으면 `execute_steps`의 `Step::Mix` 갈래가 위 「맨 위 본 스텝에만」 오류를 낸다. 조용히 건너뛰지 않는다.
- 미리 실행의 `${iter_id}`는 흐름마다 바뀌지 않고 그 데이터셋 행의 번호 그대로다(한 행 = 한 번호).
- 보드 편집 화면의 이유 한 줄은 spec이 R1(A1)과 R9(B) 두 곳에 적었다 → 벽 화면 사유만으로는 까닭을 알 수 없으므로 A1에서 넣는다.
- 회차별 집계 상한은 if 안에만 있는 loop에서도 지금 0으로 나간다(먼저 있던 문제). 흐름까지 보는 도우미가 같은 자리이므로 함께 고친다. 그런 시나리오로 이미 저장한 run·프리셋·예약의 0은 사용자가 끈 0과 구별할 수 없어 그대로 둔다(다시 열면 상한 칸에 0이 보인다).
- 잘린 미리 실행의 `ok`는 지금 뜻(행에 오류가 없음)을 바꾸지 않는다. 돌지 않은 흐름은 잘림 안내와 흐름 머리의 `{i}/{n}`으로 보인다.
- `setBranchName`은 값이라 흐름 안 동시 스텝의 분기 이름 바꾸기는 막지 않는다. 막는 것은 모양(끌기·옮기기·지우기·더하기·템플릿 저장)뿐이다.

## Review Focus

1. **준비가 안 된 슬롯·준비 실패·데이터셋 소진으로 끝난 도착**: 흐름별 합이 「시작」 수와 정확히 같아야 한다(빠지거나 두 번 세면 리포트의 흐름 횟수가 거짓) → Task 2 `open_flow_counts_equal_launched`.
2. **흐름 하나에서만 뽑는 값**: 미리 실행에서 앞 흐름이 뽑은 값이 다음 흐름으로 새면 「잘 된다」로 보이고 실제 run에서 VU가 멈춘다 → Task 3 `value_from_one_flow_does_not_leak_into_the_next`.
3. **요청·시간 상한이 흐름 사이에서 찬 미리 실행**: 돌지 않은 흐름이 있으면 `truncated`가 서서 잘림 안내가 떠야 한다(`ok`는 지금 뜻 그대로) → Task 3 `cap_between_flows_is_truncated`.
4. **흐름 안 스텝의 값을 화면에서 고침**: 저장했는데 YAML이 그대로면 편집이 사라진 것이다 → Task 6 `edit_inside_flow_reaches_yaml`(스텝 칸·think time·변수 이름 셋).
5. **흐름 50개·100자 이름**: 아웃라인 줄·칩·미리 실행 머리가 상자를 넘지 않아야 한다 → Task 7 `mix_row_truncates_with_title`, 넘침은 jsdom이 못 보므로 Task 9 L4(rect 실측).

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `docs/adr/0073-request-mix-flows.md`(새)·`CLAUDE.md` 인덱스 | 결정 기록 | 1 |
| `crates/engine/src/text_guard.rs`(새) | `is_forbidden_text_char`(옮김) | 1 |
| `crates/engine/src/mix.rs`(새) | 검사(1) · 조각·차례·라벨(2) | 1·2 |
| `crates/engine/src/{scenario,lib,reqgen,failure_fields,runner,trace}.rs`·`checks/mod.rs` | `Step::Mix`와 훑는 갈래 | 1 |
| `crates/controller/src/{insights.rs,api/runs.rs,api/scenarios.rs,monitor/{config,check,unit,step_judge}.rs}`·`crates/tui/src/names.rs` | 훑는 갈래 | 1 |
| `crates/engine/src/runner.rs`·`crates/worker/src/lib.rs`·`RunPlan {` 리터럴 | `shard_index`, 진입점 셋 | 2 |
| `crates/engine/src/trace.rs`·`StepTrace {`·`ScenarioTrace {` 리터럴 | 흐름마다 한 번씩 | 3 |
| `crates/controller/src/monitor/check.rs`·`api/step_templates.rs`·`ui/src/monitor/reasons.ts` | 거절 둘 | 4 |
| `coordinator.proto`·`worker-core/src/client.rs`·`grpc/coordinator.rs`·`api/runs.rs` | R7 | 5 |
| `ui/src/scenario/*`·스텝 종류를 가르는 화면·인쇄 코드·`scripts/verify-print/src/steps.mjs` | 모델과 훑기 | 6 |
| `FlowOutline`·`Inspector`·`TestFlowChips`·`SaveTemplateDialog`·`store`·`dropRules`·`PanelEditor` | 읽기 전용 한 줄·모양 막기·보드 이유 | 7 |
| `api/schemas.ts`·`run/sizing.ts`·`VuSizingHelper`·`SlotSizingHelper`·`TestRunPanel`·`TestRunSection` | 권장 계산·미리 실행 화면 | 8 |

줄번호는 HEAD `8f2776bc` 기준이다. 앞 task가 밀어 놓으므로 `grep -n`으로 다시 찾는다.

---

### Task 1: ADR-0073과 엔진 모델·검사·훑기

**Files:**
- Create: `docs/adr/0073-request-mix-flows.md`, `crates/engine/src/mix.rs`, `crates/engine/src/text_guard.rs`, `crates/engine/tests/mix_model.rs`
- Modify: `CLAUDE.md`(ADR 인덱스 한 줄), 위 파일 지도의 엔진·컨트롤러·tui 파일
- Test: `crates/engine/tests/mix_model.rs`, `crates/controller/tests/scenario_branch_validation_test.rs`, `crates/controller/src/insights.rs` tests, `crates/tui/src/names.rs` tests

**Interfaces:**
- Produces:
  - `scenario::MixStep { id: String, name: String, flows: Vec<Flow> }`, `scenario::Flow { name: String, steps: Vec<Step> }`, `Step::Mix(MixStep)` — 엔진 루트에서 `pub use`.
  - `mix::MAX_FLOWS: usize = 50`, `mix::MAX_FLOW_NAME_CHARS: usize = 100`.
  - `mix::validate_main_steps(steps: &[Step]) -> Result<(), EngineError>` — `from_yaml`이 부른다.
  - `mix::contains_mix(steps: &[Step]) -> bool` — 깊이까지 훑는다(템플릿 거절용).
  - `mix::main_mix(steps: &[Step]) -> Option<(usize, &MixStep)>` — 맨 위만 훑어 자리와 스텝.
  - `text_guard::is_forbidden_text_char(c: char) -> bool` — `monitor/config.rs`는 정의를 지우고 `pub use handicap_engine::text_guard::is_forbidden_text_char;`(다른 사용처 0-diff).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/engine/tests/mix_model.rs`. 공용 YAML 도우미 `mix_yaml(flows: &str) -> String`(앞 스텝 `a`, `mix`, 뒤 스텝 `z`)을 두고:

  - `two_flows_round_trip`: `from_yaml(to_yaml(from_yaml(y)))`가 첫 값과 같고, 흐름 이름이 `["목록 보기", "구매"]`.
  - `rejects_bad_flows`: 표 테스트. 각 줄은 (flows YAML, 사유 글). Global Constraints의 사유를 모두 덮는다: 0개 · 51개 · `"   "` · 101자(`"가".repeat(101)`) · `"a\u{202E}b"` · 같은 이름 둘(1번째·3번째) · `steps: []`. 단언은 `assert_eq!(err.to_string(), format!("흐름 나누기 오류 — 스텝 「하는 일」({ID}): {사유}"))`. 경계 안쪽 50개·100자는 통과.
  - `rejects_nested_and_second_mix`: loop `do`·if `then`/`elif`/`else`·parallel 분기·다른 흐름 안(그 흐름의 loop 안 포함) 여섯 자리와 맨 위 둘. 중첩이면 **안쪽** 스텝, 맨 위 둘이면 **둘째** 스텝의 이름·id가 실린다.
  - `setup_mix_is_rejected_by_the_http_only_rule_first`: `setup.steps`에 넣으면 글이 `흐름 나누기 오류`로 시작하지 않는다.
  - `unknown_keys_rejected`: 스텝의 `weight: 1`, 흐름의 `weight: 1` 둘 다 `Err`.
  - `body_checks_inside_flows_are_prepared`: 흐름 안 http의 잘못된 정규식 줄이 `from_yaml`에서 거절되고, 정규식 64줄 상한은 모든 흐름의 줄을 합쳐 센다(두 흐름에 33 + 32줄이면 거절).
  - `refresh_and_failure_fields_see_flow_steps`: `collect_failure_fields(&sc.steps)`가 흐름 안 스텝을 시나리오 순서로 돌려준다.

- [ ] **Step 2: 컨트롤러·tui 테스트를 쓴다**
  - `scenario_branch_validation_test.rs` `mix_nested_in_loop_is_400_with_step_name`: `POST /api/scenarios` → 400, 본문에 `맨 위 본 스텝에만`. 올바른 `mix`는 201.
  - `api/scenarios.rs`의 think time 검사와 동시 스텝 분기 이름 검사가 흐름 안에도 걸린다(각각 400).
  - `insights.rs` `flow_steps_are_conditional`: `collect_unconditional`이 앞뒤 스텝만 모으고 흐름 안 스텝은 모으지 않는다. `collect_status_unchecked`·`http_step_unvalidated`는 흐름 안 스텝을 찾는다.
  - `names.rs` `flatten_walks_flows`: 앞 → 흐름 0 → 흐름 1 → 뒤 순서, `branch_hint`는 흐름 이름이 아니라 바깥 IF 이름(없으면 `None`).

- [ ] **Step 3: RED 확인** — `cargo nextest run -p handicap-engine --test mix_model` → 컴파일 오류(`Step::Mix` 없음).

- [ ] **Step 4: 모델과 검사를 구현한다**
  - `MixStep`·`Flow`는 `ParallelStep`·`Branch`(`scenario.rs`)와 같은 derive와 `#[serde(deny_unknown_fields)]`.
  - `Scenario::from_yaml`은 `serde_yaml::from_str` 바로 뒤, `prepare_scenario_steps` 앞에서 `mix::validate_main_steps(&sc.steps)?`.
  - `reqgen.rs` `collect_http`, `failure_fields.rs`의 두 훑기, `checks/mod.rs`의 네 훑기, `collect_output_var_names`: 모든 흐름의 `steps`로 내려간다.
  - `runner.rs` `execute_steps`의 `Step::Mix(m)` 갈래: `return Err(mix::nested_error(m))`(「맨 위 본 스텝에만」 글). `trace.rs` `trace_steps`는 같은 글을 `error`에 담은 `StepTrace`(`kind: StepKind::Http`, `trace_section`의 「must be http」 행과 같은 꼴) 하나를 넣고 돌아간다. 이 두 갈래는 Task 2·3 뒤에도 그대로 남는다.

- [ ] **Step 5: 나머지 `match`를 채운다** — `cargo build --workspace --all-targets`가 알려 주는 자리 전부. 규칙은 하나다: **모든 흐름의 `steps`로 내려간다.** 예외는 `collect_unconditional`뿐 — 흐름 안은 `conditional = true`. `monitor/step_judge.rs`의 훑기도 내려가게 둔다(Task 4가 그 앞에서 막으므로 도달하지 않지만 E가 쓴다).

- [ ] **Step 6: GREEN과 되돌려 확인** — `cargo nextest run -p handicap-engine -p handicap-controller -p handicap-tui`. 되돌려 확인 둘: `collect_unconditional`의 `true`를 `conditional`로 바꾸면 `flow_steps_are_conditional`이 실패 · `prepare_steps`의 `Mix` 갈래를 `Ok(())`로 바꾸면 `body_checks_inside_flows_are_prepared`가 실패. 둘 다 원복.

- [ ] **Step 7: ADR-0073** — 0072의 머리 형식(Status·Date·관련·설계 → Context → Decision 번호 목록 → Considered Options). 결정: 흐름=시나리오/양=run 설정 · 맨 위 하나만 · 세 조각 실행 · 흐름 고르는 식과 `vu_offset`을 안 쓰는 이유(spec R1의 4, 0, 4, 0 예) · 횟수는 `record_branch` · 미리 실행은 모든 흐름 · 모니터는 E까지 거절 · 옛 부하기 막기 · 오류는 `BodyCheckInvalid` 재사용. 안 B·C를 기각한 이유는 spec 「접근」 표에서. 인덱스 한 줄: `- **0073** 요청별로 양을 다르게 보내기: \`type: mix\` 흐름 나누기(맨 위 하나) + 목표는 run 설정 + 비율 계산은 엔진 한 곳`.

- [ ] **Step 8: 커밋** — `feat(engine): 흐름 나누기 스텝 모델과 검사 (request-mix A1)`.

---

### Task 2: 흐름을 차례로 도는 실행

**Files:**
- Modify: `crates/engine/src/mix.rs`, `crates/engine/src/runner.rs`(`RunPlan` 66, `run_vu` 705, `run_vu_curve` 2090, 스케줄러 2491, `run_arrival` 2635–2800), `crates/worker/src/lib.rs`(329·835와 테스트 호출 8곳), `RunPlan {` 리터럴 전부(`grep -rn 'RunPlan {' crates --include='*.rs'`는 96줄·45개 파일이지만 `struct`와 반환형이 섞여 있다)
- Create: `crates/engine/tests/mix_run.rs`

**Interfaces:**
- Consumes: Task 1의 `main_mix`, `MixStep`.
- Produces:
  - `RunPlan.shard_index: u32`(`vu_offset` 바로 뒤), `to_run_plan(profile, vu_count, vu_offset, shard_index, env, …)`.
  - `mix::closed_flow(vu_id: u32, iter_id: u32, flows: usize) -> usize`, `mix::arrival_flow(shard_index: u32, arrival: u32, flows: usize) -> usize`, `mix::flow_label(i: usize) -> String`.
  - `mix::segments(steps: &[Step], flow: Option<(usize, usize)>) -> [&[Step]; 3]` — `(mix 자리, 흐름 번호)`가 없으면 `[steps, &[], &[]]`. Task 3도 쓴다.

- [ ] **Step 1: 순수 함수 테스트를 쓴다**(`mix.rs` `#[cfg(test)]`)

```rust
#[test]
fn four_shards_split_every_tick_evenly() {
    for tick in 0..100u32 {
        let first = (0..4u32).filter(|s| arrival_flow(*s, tick, 2) == 0).count();
        assert_eq!(first, 2, "tick={tick}");
    }
}

#[test]
fn sums_do_not_wrap() {
    assert_eq!(closed_flow(u32::MAX, 1, 3), (u64::from(u32::MAX) + 1) as usize % 3);
    assert_eq!(arrival_flow(1, u32::MAX, 3), (u64::from(u32::MAX) + 1) as usize % 3);
}
```

  `segments`: `mix`가 맨 앞·가운데·맨 뒤일 때 빈 조각이 제자리에 오는지, `None`이면 첫 조각이 전체인지.

- [ ] **Step 2: 진입점 테스트를 쓴다** — `tests/mix_run.rs`. `tests/think_time.rs`의 `Mode::{Closed, Curve, Open}` 도우미처럼 세 진입점을 직접 부르고 `branch_stats`·`open_loop_seconds`·서버가 받은 경로 순서(`MockServer::received_requests`)를 돌려준다. 흐름은 `/a`와 `/b1`→`/b2`, 앞 `/pre`, 뒤 `/post`.
  - `each_iteration_runs_one_flow_between_pre_and_post`(세 진입점): VU·슬롯 1개. 경로 순서가 `/pre /a /post /pre /b1 /b2 /post`의 되풀이의 앞부분과 같다.
  - `closed_start_flow_follows_vu_id`(Closed·Curve): `vu_offset = 1`이면 첫 흐름이 `/b1`.
  - `open_start_flow_follows_shard_not_offset`: `vu_offset = 100, shard_index = 0` → 첫 흐름 `/a` · `vu_offset = 100, shard_index = 1` → `/b1`.
  - `open_flow_counts_equal_launched`: 네 경우 모두 Σ`branch_stats` = Σ`Launched`. ⓐ 준비 없음 ⓑ 준비 있고 슬롯 5개 ⓒ 준비가 일부 슬롯에서 실패(준비 응답을 첫 2번만 500) ⓓ `unique` 데이터셋이 도중에 바닥남(준비 있음·없음 둘 다). ⓓ의 「준비 있음」은 **슬롯 5개·행 2개**로 고정한다 — 태스크가 소진을 「시작」으로 세는 것은 준비 안 된 슬롯뿐이라, 행이 슬롯 수 이상이면 그 자리를 지나지 않는다.
  - `value_extracted_in_flow_is_used_by_next_step`(US3): `/b1`이 뽑은 값이 바로 뒤 `/b2?odds=…`에 실린다. `/b1`이 매번 다른 값을 주게 하고 값마다 짝을 맞춘다.
  - `extracted_value_reaches_post`: 두 흐름이 모두 `tok`을 뽑고 뒤 스텝이 `/post?t={{tok}}`를 보낸다 — 받은 값이 그 반복의 흐름이 뽑은 값이다.
  - `end_iteration_in_flow_skips_post`: 흐름 안 조건 반복이 최대 횟수로 끝나면 그 반복의 `/post`가 없고 다음 반복은 돈다.
  - `setup_runs_once_per_slot_regardless_of_flows`(세 진입점, US4): 준비 요청 수 = VU·슬롯 수.
  - `no_mix_records_no_branch`: `mix` 없는 시나리오는 `branch_stats`가 비어 있다.

- [ ] **Step 3: RED 확인** — `cargo nextest run -p handicap-engine --test mix_run`.

- [ ] **Step 4: `RunPlan.shard_index`를 더한다** — 스크립트로 **`RunPlan {` 리터럴 안의** `vu_offset: …,` 다음 줄에 `shard_index: 0,`을 넣고(proto `RunAssignment` 리터럴은 `shard_index`가 이미 있으니 건드리지 않는다, `..base` 꼴은 넣을 것이 없다), 워커의 `to_run_plan`만 `assignment.shard_index`를 받는다. 워커 테스트 `to_run_plan_carries_shard_index`: 3을 넘기면 `plan.shard_index == 3`.

- [ ] **Step 5: 실행을 구현한다**
  - `run_main_steps(client, segments: [&[Step]; 3], iter_vars, …)` — 인자는 `execute_steps`와 같고 `steps` 자리만 조각 셋이다. 빈 조각은 건너뛰고, `Continue`가 아닌 흐름 신호는 그대로 돌려주며 멈춘다. 세 진입점의 비재귀 호출 셋을 이것으로 바꾼다.
  - 자리와 흐름 수는 run마다 한 번 구해(`Option`, `Copy`) 진입점에 넘긴다. 반복마다 스텝 목록을 다시 훑지 않는다. `run_arrival`에는 도착의 흐름 번호까지 정한 `Option<(usize, usize)>` 하나만 더한다.
  - 닫힌 방식 둘: `no_main` 검사 뒤, `run_main_steps` 앞에서 집계 잠금을 잡고 `record_branch`.
  - `run_arrival`: `setup_open.is_none()`이면 **함수의 첫 일**로(데이터셋 고르기보다 먼저) 기록한다. `Some`이면 `CountKind::Launched`를 세는 두 자리(데이터셋 소진·준비 성공)에서 바로 이어 기록한다. `counters`의 std 잠금을 쥔 채 `await`하지 않는다.

- [ ] **Step 6: GREEN과 되돌려 확인** — `cargo nextest run -p handicap-engine -p handicap-worker`. 되돌려 확인 셋(각각 실패를 본 뒤 원복): 도착률 식의 `shard_index`를 `vu_offset`으로 → `open_start_flow_follows_shard_not_offset` 실패 · 데이터셋 소진 자리의 기록을 뺌 → `open_flow_counts_equal_launched` ⓓ 실패 · `run_vu_curve`만 `segments(steps, None)`으로 → `each_iteration_runs_one_flow_between_pre_and_post`(Curve) 실패.

- [ ] **Step 7: 커밋** — `feat(engine): 반복마다 흐름 하나를 차례로 실행 (request-mix A1)`.

---

### Task 3: 미리 실행은 모든 흐름을 돈다

**Files:**
- Modify: `crates/engine/src/trace.rs`(`StepTrace`·`ScenarioTrace`·`trace_scenario_with_seed`·`trace_scenario_rows`·`trace_once`), 리터럴(`StepTrace {` 48줄, `ScenarioTrace {` 25줄 — `grep -rn` 로 확인)
- Create: `crates/engine/tests/mix_trace.rs`
- Test: `crates/controller/tests/test_runs_api_test.rs`

**Interfaces:**
- Consumes: `mix::main_mix`, `mix::segments`.
- Produces(와이어, Task 8의 Zod가 읽는다):
  - `StepTrace.flow: Option<u32>` — 없으면 키 생략. 준비 행에는 없다.
  - `ScenarioTrace.flows: Vec<FlowTrace>` — 비면 키 생략. `FlowTrace { flow: u32, total_ms: u64, ended_by_loop: Option<String>(없으면 생략), final_vars: BTreeMap<String, String> }`.
  - `mix`가 있으면 맨 위 `ended_by_loop`는 `None`, `final_vars`는 마지막으로 돈 흐름의 것, `ok`는 모든 흐름의 행에 오류가 없음, `total_ms`는 전체.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `tests/mix_trace.rs`(Task 2와 같은 시나리오 꼴)
  - `runs_every_flow_with_pre_and_post`: 서버가 받은 순서 `/login /pre /a /post /pre /b1 /b2 /post`(준비는 한 번), 행의 `flow`는 준비 `None`, 이어서 `0,0,0,1,1,1,1`. `flows.len() == 2`.
  - `value_from_one_flow_does_not_leak_into_the_next`: 흐름 0만 `tok`을 뽑고 뒤 스텝이 쓴다 → 흐름 1의 뒤 행 `unbound_vars == ["tok"]`, `flows[1].final_vars`에 `tok` 없음. 준비가 뽑은 값은 두 흐름 모두에 있다.
  - `cookies_carry_over_between_flows`: 흐름 0의 응답이 준 쿠키가 흐름 1의 요청에 실린다.
  - `cap_between_flows_is_truncated`: `max_requests` = 준비 1 + 흐름 0의 3 → `truncated == true`, `ok == true`, 흐름 1의 행 0개, `flows.len() == 1`. 시간 상한도 같은 길(`max_wall`을 흐름 0에서 넘긴다).
  - `loop_exhausted_flow_does_not_stop_the_next`: 흐름 0이 조건 반복 최대로 끝남 → `flows[0].ended_by_loop == Some(loop id)`, 맨 위는 `None`, 흐름 1은 돈다.
  - `rows_run_every_flow_per_row`: 데이터셋 2행 → 행마다 흐름 2개, 같은 행의 두 흐름은 같은 데이터 값, `${iter_id}`는 행 번호.
  - `flow_total_excludes_setup`: 준비 응답을 2초 늦추고 → 맨 위 `total_ms >= 2000`, `flows[i].total_ms < 2000`.
  - `no_mix_json_has_no_new_keys`: `serde_json::to_value`에 `flows`가 없고 행에 `flow`가 없다.
  - 컨트롤러 `test_run_with_mix_runs_all_flows`(200, 두 흐름)·`test_run_with_nested_mix_is_422`.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-engine --test mix_trace`.

- [ ] **Step 3: 구현한다** — `trace_once`가 `flow: Option<(usize, usize)>`를 받아 조각마다 `trace_steps`를 부르고(잘렸거나 `ended_by_loop`가 서면 다음 조각을 돌리지 않는다) 행에 `flow`를 단다. 새 함수 `trace_pass`(지금 `trace_once`와 같은 인자)가 흐름마다 `trace_once`를 부르고 합친다 — `mix`가 없으면 `trace_once` 한 번의 결과를 그대로 돌려준다. `reuse_seed`는 첫 흐름에만 준다. 흐름 사이의 예산 검사는 `trace_scenario_rows`의 행 앞 검사와 같은 네 조건이므로 함수 하나로 뽑아 둘 다 쓴다. 두 호출부는 `trace_pass`를 부른다.

- [ ] **Step 4: GREEN과 되돌려 확인** — `cargo nextest run --workspace`. 되돌려 확인: 흐름마다 변수를 새로 만드는 대신 앞 흐름의 값을 넘기면 `value_from_one_flow_does_not_leak_into_the_next`가 실패.

- [ ] **Step 5: 커밋** — `feat(engine): 미리 실행이 모든 흐름을 한 번씩 실행 (request-mix A1)`.

---

### Task 4: 운영 모니터와 스텝 템플릿은 거절한다

**Files:**
- Modify: `crates/controller/src/monitor/check.rs`(30–51, 678), `crates/controller/src/api/step_templates.rs`(83), `ui/src/monitor/reasons.ts`
- Test: `monitor/check.rs` tests, `monitor/unit.rs` tests, `crates/controller/tests/{monitor_transfer_test,step_templates_api_test}.rs`, `ui/src/monitor/__tests__/reasons.test.ts`

**Interfaces:**
- Consumes: `mix::main_mix`, `mix::contains_mix`.
- Produces: `pub const REASON_MIX_UNSUPPORTED: &str = "흐름 나누기 지원 안 함";`

- [ ] **Step 1: 테스트를 쓴다**
  - `config_error_when_scenario_has_mix_sends_nothing`(`check.rs`, wiremock): `run_check` → `Verdict::ConfigError`, 사유 `REASON_MIX_UNSUPPORTED`, 받은 요청 0건. 묶음 길(`unit.rs`)도 같은 단언.
  - 칸 미리 실행 API도 같은 사유, 요청 0건.
  - `import_keeps_board_with_mix_scenario`(`monitor_transfer_test.rs`): 가져오기 성공, 보드 저장도 성공.
  - `template_with_mix_is_422`(`step_templates_api_test.rs`): 맨 위 `mix`와 loop 안 `mix` 둘 다 422, 글은 `스텝 템플릿에는 흐름 나누기를 담을 수 없습니다`. 만들기와 고치기(PUT) 두 길.
  - `reasons.test.ts`: 목록에 `흐름 나누기 지원 안 함`이 있고 길이 상한 테스트가 통과한다.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller mix`, `cd ui && pnpm test reasons`.

- [ ] **Step 3: 구현한다** — `load_scenario_env`에서 `from_yaml` 성공 직후 `main_mix(&scenario.steps).is_some()`이면 `Err(REASON_MIX_UNSUPPORTED)`. `validate_steps_yaml`은 빈 검사 뒤, `prepare_scenario_steps` 앞에서 `contains_mix`.

- [ ] **Step 4: GREEN** — 같은 명령 + UI 게이트. **커밋** — `feat(controller): 흐름 나누기 시나리오를 모니터 점검·스텝 템플릿에서 거절 (request-mix A1)`.

---

### Task 5: 옛 부하기를 부하 전에 막는다 (R7)

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(38 뒤), `crates/worker-core/src/client.rs`(206), `crates/controller/src/grpc/coordinator.rs`(`PendingAssignment` 99, `WorkerCaps` 127, 풀 항목 232, `pool_workers_without_failure_fields` 1268, `reject_old_worker` 2311, 글 2694, `Register` 읽기 2899), `crates/controller/src/api/runs.rs`(`pool_old_worker_violation` 681·호출 1681, `build_launch` ≈1445)
- Modify(새 칸으로 컴파일이 깨지는 테스트): `crates/controller/tests/{common/mod,live_edge_stream_test,clock_offset_stream_test,pool_control_across_runs_test,pool_register_ping_test}.rs`
- Test: `crates/controller/tests/old_worker_body_check_test.rs`, `worker-core/src/client.rs` tests, `crates/proto/tests/`(새 `request_mix_wire_test.rs`), `coordinator.rs` tests

**Interfaces:**
- Consumes: `mix::main_mix`.
- Produces: `Register.runs_request_mix = 15`(bool), `WorkerCaps.runs_request_mix`, `PendingAssignment.has_mix: bool`, `old_worker_request_mix_message(worker_ids: &[String]) -> String`, `pool_workers_without_request_mix(ids: &[String]) -> Vec<String>`. A2가 `has_mix`의 조건에 run의 `request_mix`를 더한다.

- [ ] **Step 1: 테스트를 쓴다** — `old_worker_blocked_for_failure_fields_scenario`(214)와 같은 꼴로:
  - `old_worker_blocked_for_mix_scenario_in_pool`: `force` 거짓·참 둘 다 400, `error` = Global Constraints의 글(`{subject}` = `w-old이(가)`), 배정된 부하기 0, 거절마다 run 행이 하나씩 늘고 그 행은 `failed`이며 글이 `error`와 같다(본보기 테스트의 단언 그대로 — 거절 순서를 바꾸지 않는다).
  - `old_worker_blocked_for_mix_scenario_at_register`: 등록 길에서 `AbortRun`과 run 실패 글이 같은 글.
  - `mixless_run_accepts_old_worker`: 표지 없는 부하기도 `mix` 없는 run은 받는다.
  - 순서: 실패 응답 칸과 `mix`를 둘 다 쓰는 시나리오에 둘 다 못 하는 부하기 → 실패 응답 칸 글이 먼저.
  - 와이어: 15번 왕복, 옛 바이트(칸 없음)는 `false`. `worker-core`: 단일 run·풀 등록 둘 다 `true`.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller --test old_worker_body_check_test`.

- [ ] **Step 3: 구현한다** — `collects_failure_fields`가 지나는 자리를 하나씩 따라간다(`grep -rn 'collects_failure_fields\|failure_fields_message\|without_failure_fields' crates --include='*.rs'`). `pool_old_worker_violation`은 인자가 지금 7개라 하나 더 받으면 `clippy::too_many_arguments`에 걸린다 → `shares_setup`부터 `failure_fields`까지의 bool 넷과 `mix`를 `struct RunNeeds`(필드 이름 그대로)로 묶는다. `WorkerCaps` 주석의 「능력 여덟」을 아홉으로 고친다.

- [ ] **Step 4: GREEN과 되돌려 확인** — `cargo nextest run --workspace`. 되돌려 확인: `reject_old_worker`의 앞쪽 「모두 할 수 있음」 조건에서 새 표지를 빼면 등록 테스트가 실패.

- [ ] **Step 5: 커밋** — `feat(controller): 흐름 나누기를 모르는 옛 부하기를 부하 전에 거절 (request-mix A1)`.

---

### Task 6: UI 모델과 훑기

`StepModel`을 넓히면 `tsc -b`가 스텝 종류를 가르는 파일을 한꺼번에 깨므로 한 커밋이다. **컴파일되지만 조용히 빠지는 자리가 따로 있다** — Step 4의 둘째 목록이 이 task의 핵심이다.

**Files:**
- Modify: `ui/src/scenario/{model,yamlDoc,scanVars,problems,thinkTime,trustPrefs,loopJudgeMeta,dropRules}.ts`, `ui/src/monitor/groups.ts`, `ui/src/print/{scenarioFacts,compare/fairness}.ts`, `ui/src/components/run/{sizing,openLoopChecks}.ts`, `ui/src/components/scenario/{FlowOutline,Inspector,TestFlowChips}.tsx`, `ui/src/pages/ScenarioRunsPage.tsx`(130), `ui/src/components/run/ScheduleForm.tsx`(121), `ui/src/i18n/ko.ts`, `scripts/verify-print/src/steps.mjs`
- Create: `ui/src/scenario/__tests__/mix.test.ts`
- Test: 위 + `ui/src/pages/__tests__/ScenarioRunsPage.test.tsx`, `ui/src/components/run/__tests__/ScheduleForm.test.tsx`, `ui/src/components/run/__tests__/{sizing,openLoopChecks}.test.ts`, `ui/src/monitor/__tests__/groups.test.ts`, `ui/src/print/__tests__/scenarioFacts.test.ts`, `ui/src/print/compare/__tests__/fairness.test.ts`, `scripts/verify-print/test/`

**Interfaces:**
- Produces: `MixStepModel`, `type MixStep`, `isMixStep(s: Step): s is MixStep`, `findMix(steps: ReadonlyArray<Step>): MixStep | null`(맨 위만), `isInMix(steps: ReadonlyArray<Step>, stepId: string): boolean`(mix 자신과 그 안 모든 스텝이면 참), `scenarioHasLoop(steps: ReadonlyArray<Step>): boolean`(어느 깊이든), `ko.editor.{containerMix, mixFlows(n, names), mixYamlOnly}`, `typeLabel.mix`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `mix.test.ts`. 픽스처는 앞 http · `mix`(흐름 「목록 보기」 = http, 「구매」 = http → loop → 동시 스텝) · 뒤 http, 흐름 안에 주석 한 줄.
  - `parse_and_serialize_keep_text`: 파싱 성공, 앞 스텝 이름만 고친 뒤 `mix` 부분의 YAML 글자(주석 포함)가 그대로.
  - `edit_inside_flow_reaches_yaml`: 흐름 안 http의 `url`(`setStepField`), think time(`setStepsThinkTime`), 변수 이름 바꾸기(`renameVariable`) 뒤 `yamlText`에 새 값이 있고 옛 값이 없다. 흐름 안 동시 스텝의 `renameParallelVar`도.
  - `rejects`: Global Constraints의 모델 규칙과 같은 표(0개·51개·공백 이름·101자·방향 제어 글자·같은 이름·빈 `steps`·모르는 키·loop 안·흐름 안·맨 위 둘). 문제 목록 글이 원문 영어로 새지 않는다(`formatGateMessages` 결과에 라틴 낱말 `flow`·`required`가 없음).
  - `rules_inside_flows`: 흐름 안 loop의 `repeat` 규칙(`checkLoop`)과 동시 스텝의 같은 분기 이름 거절이 걸린다.
  - `walkers_see_flows`: `flattenHttpSteps`·`findStepById`·`scenarioHasThink`·`buildVarRefIndex`·`undefinedVarRefs`(흐름 안에서 뽑은 값과 `{{분기.값}}`을 미정의로 보지 않고, 흐름 안 오타는 잡는다)·문제 목록의 스텝 id·`loopJudgeMeta`·신뢰도 글자(`trustPrefs`: 흐름 안 스텝을 고치면 바뀐다)·think time 현황판 행.
  - `loop_only_inside_flow_keeps_breakdown_cap`: loop가 흐름 안에만 있는 시나리오로 실행 창과 예약 화면을 열면 집계 상한 칸이 보이고 보내는 `loop_breakdown_cap`이 256이다(`ScenarioRunsPage`·`ScheduleForm` 테스트에 하나씩). if 안에만 있는 loop도 같다.
  - `reissue_ids_inside_flows`: `reissueStepNode`가 `mix`와 흐름 안 모든 스텝의 id를 바꾼다.
  - sizing: 흐름 시간 100ms·300ms, 앞뒤 50ms씩 → `iterationHoldMs` = 400. `iterationTimeUpperBoundSeconds`도 가장 긴 흐름. `iterationRequestRange`는 요청 1개·3개 흐름 + 앞뒤 2개 → `{min: 3, max: 5}`.
  - 인쇄: `scenarioFacts`가 흐름 안 스텝을 순서대로 돌려준다. `fairness`: 흐름 안 스텝 **이름**만 다르면 같음, 흐름 **이름**이 다르면 다름(분기 이름과 같은 규칙), 흐름 안 검사 줄의 표기만 다르면 같음. `scripts/verify-print/test/`에 흐름 안 단계를 읽는 테스트.

- [ ] **Step 2: RED 확인** — `cd ui && pnpm test mix ScenarioRunsPage ScheduleForm`.

- [ ] **Step 3: 모델** — 흐름 안 스텝은 지금의 넷으로 만든 discriminatedUnion, `StepModel`은 거기에 `MixStepModel`을 더한 것. `checkLoop`·분기 이름 검사는 `StepModel`의 superRefine에서 흐름 안까지 부른다(`path`에 `flows, i, "steps", j`). 「하나만」은 `ScenarioModel`의 superRefine. 새 Zod 글은 `problems.ts` `formatSegment`에서 Global Constraints의 엔진 사유와 **같은 글**로 옮긴다(`ko.ts`에 둔다).

- [ ] **Step 4: 훑는 자리를 모두 채운다** — 규칙: 모든 흐름의 `steps`로 내려간다. 예외는 요청 수·시간 어림 셋(위 sizing 테스트)과 `dropRules.ts`(`enumerateBands`는 흐름을 밴드로 내지 않는다 — Task 7).
  - `tsc -b`가 잡는 자리: 마지막 `else`를 if로 여기던 곳들. `pnpm build`가 끝까지 통과할 때까지.
  - **`tsc`가 못 잡는 자리**: `model.ts` `findStepById`·`isInsideParallelBranch`·`findStepSiblings`·`topAncestorIndex` · `problems.ts` `collectNodeIds` · `scanVars.ts` `flatExtractNames`·`collectSubtreeExtractNames`와 맨 위 동시 스텝만 훑는 다섯 자리(190·210·255·340·518 — 맨 위 + 흐름 바로 아래의 동시 스텝을 내는 도우미 하나로 묶는다) · `loopJudgeMeta.ts` · `yamlDoc.ts` 네 자리(`renameParallelVar` 747 근처·`renameExtractVars`·`searchSeq`·`reissueStepNode`)와 `normalizeStep`(갈래가 없으면 http로 보아 `flows`가 사라진다) · `steps.some(isLoopStep)` 두 자리(`ScenarioRunsPage.tsx:130`·`ScheduleForm.tsx:121` — 맨 위만 보아, 빠지면 `loop_breakdown_cap`이 0으로 나가 회차별 집계가 꺼진다) → `scenarioHasLoop` · `scenarioFacts.ts` `walk` · `fairness.ts` 두 자리(84·496) · `steps.mjs` · 화면 셋의 마지막 갈래(`RowContent`·`Inspector`·`ChipNode`는 http로 여긴다).
  - 화면 셋은 이 task에서 최소한으로: 아웃라인 줄은 `{이름}` + `mixFlows(n, names)`, 칩은 흐름 이름 뒤에 그 흐름의 칩들, Inspector는 이름과 `mixYamlOnly` 한 줄. 막는 일과 모양 다듬기는 Task 7.
  - 보고서에 `grep -rnE 'isParallelStep|isLoopStep|isIfStep|"(parallel|loop|if)"|\.branches\b|model\.steps\b|parsedScenario\?\.steps' ui/src scripts/verify-print/src --include='*.ts' --include='*.tsx' --include='*.mjs'`(테스트 제외)의 **파일마다** `mix`를 어떻게 했는지 한 줄씩 적는다.

- [ ] **Step 5: GREEN과 되돌려 확인** — UI 게이트 전체와 `just verify-print-test`. 되돌려 확인 셋: `searchSeq`에서 `flows`를 빼면 `edit_inside_flow_reaches_yaml` 실패 · `normalizeStep`의 갈래를 빼면 `parse_and_serialize_keep_text` 실패 · `reissueStepNode`의 갈래를 빼면 `reissue_ids_inside_flows` 실패.

- [ ] **Step 6: 커밋** — `feat(ui): 시나리오 모델이 흐름 나누기를 읽고 흐름 안까지 훑음 (request-mix A1)`.

---

### Task 7: 읽기 전용 한 줄과 모양 바꾸기 막기

**Files:**
- Modify: `ui/src/scenario/{store,dropRules}.ts`, `ui/src/components/scenario/{FlowOutline,Inspector,TestFlowChips,SaveTemplateDialog}.tsx`, `ui/src/components/monitor/PanelEditor.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/scenario/__tests__/{store.editGate,dropRules}.test.ts`, `ui/src/components/scenario/__tests__/{FlowOutline,Inspector,TestFlowChips,SaveTemplateDialog}.test.tsx`, 새 `ui/src/components/monitor/__tests__/PanelEditor.mix.test.tsx`

**Interfaces:**
- Consumes: `isInMix`, `findMix`, `isMixStep`, `ko.editor.mix*`.
- Produces: `ko.editor.mixLocked`, `ko.stepTemplates.mixExcluded`, `ko.monitor` 아래 보드 이유 한 줄.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `store.editGate.test.ts` `shape_edits_in_mix_are_noops`: 표 테스트 — `removeStep`(mix 자신·흐름 안) · `moveStep` · `reparentStep`(흐름 안 스텝을 밖으로, 밖의 스텝을 흐름 안 컨테이너로) · `addStepInLoop` · `addIfInLoop` · `addStepInBranch` · `addLoopInBranch` · `addElif` · `removeElif` · `addBranch` · `removeBranch` · `addStepInParallelBranch`. 뒤에 `yamlText`가 **글자 그대로**이고, id를 돌려주는 것은 `null`, `removeStep`은 선택을 풀지 않는다. 대조: 같은 동작이 흐름 밖 컨테이너에서는 YAML을 바꾼다.
  - `dropRules.test.ts`: `legalTargetBands(steps, mixId)`와 흐름 안 스텝은 빈 집합. 맨 위 다른 스텝은 `mix` 앞뒤로 옮길 수 있다.
  - `mix_row_truncates_with_title`(FlowOutline): 100자 이름 50개 → 요약 요소에 `truncate`와 전체 글자 `title`, 끌기 손잡이 `disabled`, 흐름 안 스텝의 `role="option"` 행이 없음, `YAML에서 고칩니다`가 보임.
  - Inspector: `mix`는 이름·흐름마다 이름과 스텝 이름 목록·안내 한 줄, 지우기·옮기기 단추 없음. 흐름 안 http를 고르면 `url` 칸은 고칠 수 있고 지우기·위아래·준비로 옮기기 단추는 막혔으며 `title`이 `mixLocked`. 흐름 안 loop·if·parallel의 더하기 단추도 같다.
  - SaveTemplateDialog: `mix` 줄은 꺼진 칸 + `흐름 나누기는 템플릿에 담을 수 없습니다`, 처음 체크되지 않음(전체 체크일 때도, `mix` 안 스텝을 골라 둔 채 열어도). `mix` 뒤 스텝만 체크해 저장하면 그 스텝이 담긴다(색인이 밀리지 않음).
  - PanelEditor: 고른 시나리오에 `mix`가 있으면 안내가 보이고(칸·묶음 둘 다), 저장은 막지 않는다. 없으면 안내 없음.

- [ ] **Step 2: RED 확인** — `cd ui && pnpm test store.editGate dropRules FlowOutline Inspector SaveTemplateDialog PanelEditor`.

- [ ] **Step 3: 구현한다** — 막는 곳은 store 하나(동작마다 첫 줄에서 `isInMix` 확인)이고, 화면의 `disabled`는 그것을 보여 주는 층이다. `insertTemplateSteps`는 지금처럼 고른 스텝의 맨 위 조상 뒤에 넣는다(`mix` 뒤). 목업(`docs/superpowers/mockups/2026-12-22-ratio-select.html`)의 흐름 모양은 B가 그린다 — 여기서는 지금 컨테이너 줄의 모양(`ContainerTag`)을 따른다.

- [ ] **Step 4: GREEN과 되돌려 확인** — UI 게이트. 되돌려 확인: `removeStep`의 `isInMix` 확인을 빼면 표 테스트가 실패. **커밋** — `feat(ui): 흐름 나누기를 읽기 전용으로 보이고 모양 바꾸기를 막음 (request-mix A1)`.

---

### Task 8: 권장 계산과 미리 실행 화면

**Files:**
- Modify: `ui/src/api/schemas.ts`(1280–1312), `ui/src/components/run/{sizing.ts,VuSizingHelper.tsx,SlotSizingHelper.tsx}`, `ui/src/components/scenario/{TestRunPanel,TestRunSection}.tsx`, `ui/src/scenario/model.ts`, `ui/src/i18n/ko.ts`
- Test: `ui/src/components/run/__tests__/{sizing.test.ts,VuSizingHelper.test.tsx,SlotSizingHelper.test.tsx}`, `ui/src/components/scenario/__tests__/{TestRunPanel,TestRunSection,SequentialRunPanel}.test.tsx`

**Interfaces:**
- Consumes: Task 3의 와이어, `findMix`.
- Produces: `StepTraceSchema.flow: z.number().int().optional()`, `ScenarioTraceSchema.flows: z.array(FlowTraceSchema).optional()`, `measuredIteration(trace): { requests, holdMs, maxHoldMs, flows } | null`(`flows` = 흐름 수, 없으면 0), `iterationLeafAverage(steps): number`, `testRunLeafCount(steps): number`(둘 다 `model.ts`).

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `measuredIteration`: 흐름 둘(요청 3개·200ms, 요청 5개·600ms), 준비 1개 → `requests 4`, `holdMs 400`, `maxHoldMs 600`. `mix` 없으면 지금 값 그대로이고 `maxHoldMs === holdMs`. 잘렸거나 준비가 실패했으면 `null`.
  - VU 권장: 위 숫자, 목표 100 → 10(`ceil(100 ÷ (8 ÷ 0.8))`). 슬롯 권장: 목표 도착 초당 10회 → 6(가장 긴 600ms). 슬롯 화면 글은 `측정됨: 가장 긴 흐름 기준 반복 1회 ~600ms`.
  - VU 화면의 평균이 정수가 아니면 소수 첫째 자리까지(요청 3개·4개 → `3.5개`), 시간은 정수 ms.
  - `iterationLeafAverage`: 앞뒤 2 + 흐름 1개·3개 → 4. `testRunLeafCount`: 2 × 2 + 4 → 8. `mix`가 없으면 둘 다 `flattenHttpSteps(steps).length`.
  - TestRunPanel: 흐름이 바뀌는 자리에 `흐름 1/2: 목록 보기`·`흐름 2/2: 구매` 머리, 준비 행 뒤에 첫 머리. `flows[0].ended_by_loop`가 있으면 **그 흐름 머리 아래**에만 안내. 최대 횟수로 끝났는지(`exhausted`)는 `flow`가 같은 행 안에서만 찾는다 — 앞 스텝의 같은 loop가 흐름 0에서는 최대 횟수로, 흐름 1에서는 요청을 못 보내고 끝난 trace는 안내 글이 서로 다르다. 시나리오를 못 읽으면 머리는 이름 없이 `흐름 1/2`. `mix` 없는 trace는 머리가 없다. 순차 모드의 행 안에서도 같다.
  - Zod: `flow`·`flows` 키가 없는 응답과 있는 응답 둘 다 통과.

- [ ] **Step 2: RED 확인** — `cd ui && pnpm test sizing SizingHelper TestRun SequentialRunPanel`.

- [ ] **Step 3: 구현한다** — `VuSizingHelper`는 평균(`requests`·`holdMs`), `SlotSizingHelper`는 `maxHoldMs`를 쓴다. 분모 `n`은 시나리오의 흐름 수다(잘린 미리 실행에서 돌지 않은 흐름이 있음이 보이게) — 시나리오를 못 읽을 때만 `trace.flows.length`.

- [ ] **Step 4: GREEN** — UI 게이트. **커밋** — `feat(ui): 흐름별 미리 실행 결과와 권장 계산 (request-mix A1)`.

---

### Task 9: 라이브 확인과 성능

production diff 없음. `/live-verify`로 이 워크트리에서 빌드한 바이너리·요청을 기록하는 응답기·격리 DB를 쓴다. 정본: `docs/dev/live-verify-backend.md`, `docs/dev/live-verify-playwright.md`.

- [ ] **L1 닫힌 방식(US3·US4)**: 준비 `/login`(값 뽑기), 앞 `/races`, 흐름 「목록 보기」 `/list` · 「구매」 `/odds`(배당률 id 뽑기) → `/buy?odds={{odds}}`, 뒤 `/ping`. VU 10 · 30초 · 준비는 VU마다(profile에 `setup_share`를 넣지 않는다). 통과: 응답기 기록에서 `/login` = 10 · 모든 `/buy`가 같은 VU의 `/odds`가 준 값을 씀 · run `completed`, 오류 0 · 리포트의 분기 표에 `flow_0`·`flow_1`이 있고 차이가 10 이하. 같은 시나리오를 `setup_share: once`로 한 번 더 돌려 `/login` = 1.
- [ ] **L2 도착률, 부하기 4대**: `target_rps 4`, `worker_count 4`, `max_in_flight 400`(부하기마다 100), 20초. 통과: 응답기가 초마다 센 `/list`와 `/odds`가 각각 2(부하기마다 시작 시각이 달라 초 경계에 걸린 것은 이웃 초와 합쳐 확인하고 그 사실을 적는다) · 흐름별 합 = 시작한 수. 곡선·계단 run도 하나씩 `completed`.
- [ ] **L3 미리 실행과 에디터**: YAML 모달에 시나리오를 붙여 넣고 저장 → 미리 실행에 두 흐름 머리 → 흐름 안 스텝의 주소를 칩에서 열어 고치고 저장 → `GET /api/scenarios/{id}`의 `yaml`에 새 주소가 있고 주석이 남음. 실행 창의 두 권장 도우미 글 확인. 시나리오를 만드는 화면과 고치는 화면 둘 다에서.
- [ ] **L4 극단값**: 흐름 50개 · 이름 100자(빈칸 없는 것 포함). 폭 1440·1024에서 아웃라인 줄·칩·Inspector·미리 실행 머리·템플릿 창·보드 편집 안내가 부모 상자를 넘지 않음(`getBoundingClientRect` + `scrollWidth <= clientWidth`).
- [ ] **L5 모니터**: `mix` 시나리오 칸이 든 보드 → 칸 사유 `흐름 나누기 지원 안 함`, 응답기 요청 0, 같은 보드의 다른 칸은 정상.
- [ ] **성능**: `/perf-ab`로 `mix` 없는 시나리오를 master와 견준다. 스킬의 판정 기준에서 느려졌으면 멈추고 보고한다.
- [ ] **마무리 기록에 넘길 것**: 릴리즈 노트 줄(옛 앱·옛 부하기는 `mix` 시나리오를 못 읽음) · A3 전까지 분기 표의 `flow_0` 꼴 · 위 「plan이 정한 것」 → §B149.

최종 리뷰는 `handicap-reviewer`, 보안 표면(요청 실행·미리 실행)에 걸리므로 `security-reviewer`도 부른다. 초점 둘: `execute_steps`를 거치는 다른 소비자(모니터·준비 실행)의 행동 변화 없음 · 흐름 이름이 로그나 맵 키로 나가지 않음.
