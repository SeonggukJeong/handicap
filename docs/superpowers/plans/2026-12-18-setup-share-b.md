# 준비 스텝 실행 방식 조각 B — 화면 (setup-share B) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** QA가 실행 창·스케줄 창에서 준비 스텝 실행 방식(슬롯·VU마다 / 딱 한 번만 / 데이터 한 행에 한 번씩)을 고르고 횟수를 미리 보며, run 화면·리포트·인쇄·비교가 그 방식에 맞는 글을 보이게 한다.

**Architecture:** 판단은 순수 함수 둘에 모은다 — `setupUsedVars`(준비가 쓰는 변수, 엔진 `setup_used_names`와 공유 표로 묶음)와 `setupShareView`(세 줄의 상태·횟수·안내·막힘). 화면 컴포넌트 `SetupShareField`는 그 결과만 그린다. 실행 창·스케줄 창은 상태 하나(`setupShare`)를 들고 `buildProfile`로 보낸다. 서버(조각 A)는 바꾸지 않는다.

**Tech Stack:** React 18 + TS strict, Zod 3, Tailwind 3, vitest + RTL(jsdom). 공유 시험 표는 `testdata/*.json`(Rust `include_str!`, TS `readFileSync`).

**Spec:** `docs/superpowers/specs/2026-12-17-setup-share-design.md` — US3 전부, US1·US2·US4·US5의 화면 쪽, D11·D12, D10의 유효성 배지 글, §11의 `working-rules.md` 줄. 시각 기준은 `docs/superpowers/mockups/2026-12-17-setup-share.html` **안 A**와 「상황별 화면」 1–7 — 모양·간격·글자 크기는 목업의 클래스가 정본이다(참고용 아님). 조각 A의 구현 기록·한계는 roadmap §B139.

## 시작 전 확인 (orchestrator가 직접, 커밋 없음)

- [ ] 이 plan의 위치 표시는 **grep 앵커**다(줄 번호 아님). task마다 디스패치 직전에 `grep -n '<앵커>' <파일>`로 줄을 잡아 brief에 적는다. 앵커가 없으면 멈추고 plan을 고친다.
- [ ] `cd ui && pnpm install`, `cargo build --workspace`가 끝나 있는지 본다.
- [ ] `ls docs/superpowers/mockups/2026-12-17-setup-share.html` — 화면 task(3·4·6·7) brief에 이 파일을 「시각 정본, byte 그대로 클래스를 따른다」로 붙인다.

## Global Constraints

- **와이어**: `Profile.setup_share`는 `"once" | "per_row"`, 키 없음 = 슬롯·VU마다. 서버는 `skip_serializing_if`라 Zod는 `.optional()`(`.nullish()`·`.default()` 금지). `SetupLive.total`도 `.optional()`.
- **키 없는 run의 요청 본문은 지금과 바이트가 같다** — `buildProfile`은 `setupShare`가 있을 때만 키를 spread로 넣는다(`field: undefined` 금지, `ui/src/components/run/CLAUDE.md` 조건부 spread 항목). 기존 RunDialog의 정확 `toEqual(DEFAULT_SIMPLE_PROFILE)` 테스트는 고치지 않고 통과해야 한다.
- **시나리오에 준비 스텝이 없으면** 준비 칸도, 「준비 스텝 N번 실행」 줄도 없고, 상세 모드 번호는 지금과 같다(1 부하 모델 · 2 환경 · 3 데이터셋 · 4 측정 · 5 판정·고급 · …). 이때 `buildProfile`에 `setup_share`를 넣지 않는다. 시나리오를 못 읽으면(`scenario === null`) 시드된 값을 그대로 보낸다(서버가 준비 스텝 없으면 지운다 — D1, 바인딩 시드와 같은 원칙).
- **준비가 쓰는 변수**는 `setupUsedVars` 한 곳에서만 구한다. `scanFlowVars`를 준비 판정에 쓰지 않는다(캐스트를 어디서나 떼어 서버와 답이 갈린다 — spec D4). 알려진 차이 하나: 엔진은 글자를 왼쪽부터 한 번 훑어 `${X:-{{a}}}` 안의 `{{a}}`를 이름으로 보지 않지만, UI 정규식은 본다 — 그런 시나리오에서는 화면이 「고를 수 있다」고 하고 서버가 400을 낸다(글은 서버 것이 그대로 보인다). 드물어 따라 하지 않고 roadmap §B에 적는다.
- 문구는 전부 `ui/src/i18n/ko.ts` 경유(ADR-0035). 이름 뒤 조사는 `ui/src/i18n/josa.ts` `josa()`. 숫자는 `toLocaleString("en-US")`. 「로그인」은 「예:」 뒤에서만 쓴다(spec D11).
- 다른 방식으로 **몰래 바꾸지 않는다** — 고를 수 없게 된 방식도 고른 표시를 남기고 안내 + 실행 막기(spec D11).
- `ui/src` 편집 전에 그 task의 테스트 파일을 먼저 편집한다(tdd-guard). 커밋 전 `cd ui && pnpm lint && pnpm test && pnpm build`. 커밋은 `git commit -F <파일>`(끝 줄 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`), 파이프·`--no-verify` 금지, 단일 foreground 호출 뒤 `git log -1`.
- 서버·엔진 코드는 바꾸지 않는다. 예외: Task 2가 `crates/engine/src/setup_bundle.rs`의 표 시험 한 줄(사례 수)을 고친다.

### 문구 표 (글자 그대로 — `ko.ts`에 넣는다)

`{u}` = 슬롯 단위면 「슬롯」, VU 단위면 「VU」. `{n}`·`{k}`·`{rows}`는 `toLocaleString("en-US")`.

| 키(제안) | 글자 | 출처 |
|---|---|---|
| 칸 제목 | `준비 스텝` | spec D11 |
| 물음 | `준비 스텝을 몇 번 실행할까요?` | spec |
| 첫 줄 제목 | `{u}마다 한 번씩` | spec |
| 횟수 | `{n}번 실행` / 열린 부하·VU 곡선은 `최대 {n}번 실행` | spec (§9-2) |
| 첫 줄 예시 | 슬롯: `예: 로그인이라면 슬롯(동시 요청 상한) {n}개가 각자 로그인합니다.` / VU: `예: 로그인이라면 VU {n}개가 각자 로그인합니다.` | spec |
| 첫 줄 예시(수 모름) | `예: 로그인이라면 {u}마다 각자 로그인합니다.` | **새 글** |
| 둘째 줄 | 제목 `딱 한 번만`, 횟수 `1번 실행`, 예시 `예: 한 번 로그인해서 받은 토큰을 모두가 함께 씁니다.` | spec |
| 셋째 줄 | 제목 `데이터 한 행에 한 번씩`, 예시 `예: 계정 {k}개로 한 번씩 로그인하고, 토큰 {k}개를 나눠 씁니다.` | spec |
| 셋째 줄 예시(수 모름) | `예: 계정마다 한 번씩 로그인하고, 받은 토큰을 나눠 씁니다.` | **새 글** |
| 바뀌는 값 | `행마다 바뀌는 값: {a, b}` + 고정값이 있으면 ` · 고정된 값: {c}` | spec |
| 연결 없음 | `준비 스텝에서 쓰는 값({a, b, c}) 중 행마다 달라질 값을 위에서 데이터셋에 연결하세요.` | spec |
| 간단 모드 | `상세 모드에서 데이터셋을 연결하면 고를 수 있습니다.` + 단추 `상세 모드로 바꾸기` | spec |
| 변수 없음(골랐을 때) | `준비 스텝에 데이터로 바꿀 값이 없습니다. 다른 방식을 고르세요.` | spec |
| 행이 많음 | `데이터 {rows}행 중 앞의 {n}행만 씁니다. {u} 하나가 한 행을 쓰기 때문입니다.` | spec |
| 바인딩 안내 `per_row` | `{파일}{은/는} {u}마다 한 행을 끝까지 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다.` | spec (VU 단위 글은 **새 글**) |
| 바인딩 안내 `once` | `{파일}{은/는} 첫 행만 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다.` | spec |
| 바인딩 안내 덧붙임 | ` 계속 바꿀 열이 있으면 그 파일을 데이터셋에 한 번 더 연결하세요.` | spec |
| 풀 모드 | `준비 요청은 컨트롤러가 켜진 PC에서 보냅니다. 받은 값을 요청한 PC에서만 쓸 수 있는 서버라면 「{u}마다 한 번씩」을 고르세요.` | spec |
| 같은 값 | `모두 같은 값으로 {n}번 실행됩니다. 한 번 실행한 결과를 함께 써도 된다면 「딱 한 번만」을 고르세요.` (열린 부하·곡선은 `최대 {n}번`) | spec |
| 부하 모델 줄 | `준비 스텝 ` + 굵게 `{횟수 글자}` + ` 실행 · ` + 단추 `바꾸기` / 수 모름: `준비 스텝 실행 방식: {고른 줄 제목} · 바꾸기` | spec / 수 모름은 **새 글** |
| 막힘 사유 | `준비 스텝: '데이터 한 행에 한 번씩'을 지금은 쓸 수 없습니다 — 준비 스텝 칸의 안내를 보세요` | **새 글** |
| run 화면 준비 중 | `준비 스텝` · 굵게 `{ok}` + ` / {total}번 완료` · `모두 끝나면 부하를 시작합니다` | spec D12·목업 5 |
| 리포트 머리 `once` | `준비 스텝 {s}개 · 한 번 실행해 모두 함께 씀` | spec |
| 리포트 머리 `per_row` | `준비 스텝 {s}개 · 데이터 {k}행을 한 번씩 실행해 나눠 씀` (`k` = ok) | spec |
| 리포트 머리(부하 시작 안 함) | `준비 스텝 {s}개 · 부하를 시작하지 않음` — 공유 run이고 `report.run.started_at === null`이면 방식과 상관없이 이 글 | **새 글·새 판단** (실패·중단된 공유 run에 「모두 함께 씀」을 쓰지 않으려고) |
| 리포트 실패 | `준비 스텝 실행 {n}번이 실패해 부하를 시작하지 않았습니다.` | **새 글** |
| 리포트 중단 | `준비 스텝 실행 {n}번은 끝나기 전에 run이 멈췄습니다.` | **새 글** |
| 유효성 배지 | `준비 스텝에 실패해 부하를 시작하지 않았습니다` | spec D10 |
| 인쇄 `once` 성공 | `준비 스텝을 한 번 실행해 그 결과를 모두가 함께 썼습니다. ` | **새 글** |
| 인쇄 `per_row` 성공 | `준비 스텝을 데이터 {k}행에 한 번씩 실행해 결과를 나눠 썼습니다. ` | **새 글** |
| 인쇄 실패 | `준비 스텝 실행 {k}번 중 {f}번이 실패해 부하를 시작하지 않았습니다. ` (`k` = ok + failed + interrupted) | **새 글** |
| 인쇄 중단 | `준비 스텝을 {ok}번 마친 뒤 run이 멈춰 부하를 시작하지 않았습니다. ` (`failed` 0이고 `started_at === null`) | **새 글** |
| 인쇄 꼬리(공유) | `준비 스텝은 본 스텝보다 먼저 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.` | **새 글** |
| 비교 화면 둘 | `기준 run은 준비 스텝을 「{a}」, 비교 run은 「{b}」 실행했습니다. 「준비 성공」·「준비 실패」는 방식에 따라 {u} 수이거나 실행 횟수라 그대로 비교할 수 없습니다.` — 여기 `{u}`는 `슬롯·VU` 고정 | **새 글** |
| 비교 화면 셋 이상 | `run마다 준비 스텝 실행 방식이 다릅니다. 「준비 성공」·「준비 실패」는 방식에 따라 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없습니다.` | **새 글** |
| 비교 인쇄 항목 | 이름 `준비 스텝 실행`, 값 = 위 세 줄 제목(첫 줄은 그 run의 단위) | spec |
| 비교 인쇄 데이터 | 준비 바인딩의 방식 이름: `per_row` = `{u}마다 한 행 고정`, `once` = `첫 행만` | spec |
| 셋째 줄 「계속 바꿀 열」 판정 | 그 준비 바인딩의 **열 매핑** 중 변수가 준비에서 안 쓰이는 것이 있음(연결 안 된 데이터셋 열은 보지 않는다) | **새 판단** |
| 편집기 둘 | `— 본 스텝보다 먼저 실행` / `본 스텝보다 먼저 실행됩니다. 몇 번 실행할지는 실행 창에서 고릅니다.` | spec |

「새 글」·「새 판단」은 마무리에서 사용자에게 보여 준다(roadmap §B).

## Review Focus

1. **API로 만든 `per_row` run을 다시 실행·프리셋 저장·스케줄 켜고 끄기** — 키가 살아 있어야 한다(지금은 `ProfileSchema`가 조용히 버린다) → Task 1 `rerun_keeps_setup_share`·`schedule_toggle_keeps_setup_share`.
2. **데이터셋 목록을 아직 읽는 중**(행 수 모름) — 횟수 자리는 비고, 「0번」이나 「연결하세요」로 오판하지 않으며 실행을 막지 않는다 → Task 2 `row_counts_unknown_leaves_count_blank`.
3. **`per_row` 프리셋을 연결 없는 상태로 엶 / 연결을 지움** — 셋째 줄은 고른 채 안내, 실행 막힘, 다른 줄을 고르면 풀림 → Task 4 `per_row_without_binding_blocks_until_changed`.
4. **방식을 고른 뒤 부하 모델을 바꿈**(열린↔닫힌, 고정↔곡선) — 제목(슬롯↔VU)·「최대」·횟수가 따라간다 → Task 2 `unit_and_max_follow_load_model`, Task 4 `load_line_follows_model_change`.
5. **준비 스텝 없는 시나리오에 `setup_share`가 든 프리셋** — 칸 없음, 번호 그대로, 키를 보내지 않음 → Task 4 `no_setup_steps_hides_section_and_drops_key`.

극단값(행 250,000 × 슬롯 10,000, 긴 변수 이름 여섯 개 — 목업 4)은 jsdom이 못 본다 → 마무리 라이브.

REVIEW-GATE: APPROVED

---

### Task 1: `setup_share` 키를 버리지 않는다 (spec D1 · §B139 (5) 첫 task)

화면 칸 없이, 들어온 값을 그대로 돌려보내는 길만 만든다. 이것만으로도 지금의 「조용히 버림」 결함이 고쳐진다.

**Files:**
- Modify: `ui/src/api/schemas.ts` — 앵커 `latency_basis: LatencyBasisNameSchema.optional()`(ProfileSchema 첫 필드) 바로 뒤
- Modify: `ui/src/components/run/profileForm.ts` — 앵커 `type ProfileFormInput`, `...(i.latencyBasis ? { latency_basis: i.latencyBasis } : {})`
- Modify: `ui/src/components/run/RunDialog.tsx` — 상태 시드(앵커 `profileBasis(initial.profile)`), `loadPreset`(앵커 `setBasisChoice(profileBasis(prof))`), `function buildProfile(): Profile`
- Modify: `ui/src/components/run/ScheduleForm.tsx` — 앵커 `const init = normalizeProfile`, `buildProfileShared(`
- Test: `ui/src/components/run/__tests__/profileForm.test.ts`, `RunDialog.*.test.tsx` 중 재실행·프리셋 테스트가 있는 파일, `ScheduleForm` 테스트, `ui/src/pages/__tests__/SchedulesPage*.test.tsx`

**Interfaces:**
- Produces: `export const SetupShareSchema = z.enum(["once", "per_row"]); export type SetupShare = z.infer<typeof SetupShareSchema>;` + `ProfileSchema.setup_share: SetupShareSchema.optional()`.
- Produces: `ProfileFormInput.setupShare?: SetupShare` → `buildProfile`이 `...(i.setupShare ? { setup_share: i.setupShare } : {})`.
- Produces: RunDialog·ScheduleForm의 상태 `const [setupShare, setSetupShare] = useState<SetupShare | null>(…)` — 시드 = `initial?.profile.setup_share ?? null`(ScheduleForm은 `init.setup_share ?? null`), `loadPreset`은 `setSetupShare(prof.setup_share ?? null)`. `buildProfile`에는 `setupShare: hasSetupOrUnknown ? setupShare ?? undefined : undefined`(`hasSetupOrUnknown = scenario === null || setupSteps(scenario).length > 0`). Task 4·5가 이 상태에 칸을 붙인다.

- [ ] **Step 1: 실패하는 테스트**
  - `profileForm.test.ts` `setup_share_is_spread_only_when_set`: `setupShare: "per_row"` → `profile.setup_share === "per_row"`; 없으면 `expect(profile).not.toHaveProperty("setup_share")`.
  - `schemas` 테스트(기존 `ProfileSchema` 시험 파일에) `profile_schema_keeps_setup_share`: `ProfileSchema.parse({...최소, setup_share: "once"}).setup_share === "once"`, `"x"`는 실패.
  - `rerun_keeps_setup_share`(**`ScenarioRunsPage`** 테스트 — `?retry=<id>`로 여는 길): 모의 `GET /api/scenarios/{id}/runs`(`?retry=` 길은 이 목록에서 대상을 찾는다 — `listRunsForScenario`·`RunListSchema`)가 `profile.setup_share: "per_row"`인 run이 든 목록을 주고, 열린 실행 창에서 「실행하기」 → `createRun` 본문의 `profile.setup_share === "per_row"`. 손으로 만든 `initial`이 아니라 응답 → `normalizeProfile`(`ScenarioRunsPage.tsx`의 `normalizeProfile(target.profile)`)을 지나야 한다. `RunDetailPage`의 「동일 설정 즉시 재실행」(앵커 `profile: withExplicitBasis(normalizeProfile(r.profile))`)도 같은 단언 하나(`immediate_rerun_keeps_setup_share`).
  - RunDialog `preset_load_keeps_setup_share`: 모의 프리셋 응답(`once`) 불러오기 → 본문 `once`(`loadPreset`이 `normalizeProfile`을 지난다).
  - ScheduleForm `schedule_edit_keeps_setup_share`: `initial.profile.setup_share = "once"`로 열고 저장 → PUT 본문에 `once`.
  - SchedulesPage `schedule_toggle_keeps_setup_share`: 목록의 켜기/끄기(앵커 `enabled: !full.enabled`) PUT 본문의 `profile.setup_share`가 남는다.
  - `no_setup_steps_drops_key_from_payload`(RunDialog): 준비 스텝 없는 시나리오 + `initial.profile.setup_share = "once"` → 본문에 키 없음.
- [ ] **Step 2: RED 확인** — `cd ui && pnpm test profileForm RunDialog ScheduleForm SchedulesPage ScenarioRunsPage RunDetailPage`. 기대: 위 새 테스트가 실패한다. 예외 `no_setup_steps_drops_key_from_payload`는 지금도 키를 안 보내 처음부터 통과한다 — 이 테스트의 이빨은 Step 5에서 본다.
- [ ] **Step 3: 구현** — Interfaces대로.
- [ ] **Step 4: GREEN** — 같은 명령, 그다음 `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 되돌려 확인** — ① `ProfileSchema`의 새 줄을 지우면 `rerun_keeps_setup_share`·`immediate_rerun_keeps_setup_share`·`preset_load_keeps_setup_share`·`schedule_toggle_keeps_setup_share`가 RED ② RunDialog `buildProfile`의 `hasSetupOrUnknown` 조건을 빼면 `no_setup_steps_drops_key_from_payload`가 RED. 각각 원복.
- [ ] **Step 6: 커밋** — `fix(ui): 프로필의 setup_share를 다시 실행·프리셋·스케줄에서 버리지 않는다 (setup-share B)`

### Task 2: 준비가 쓰는 변수와 칸의 판단 (spec D4·D11)

**Files:**
- Create: `ui/src/scenario/setupUsedVars.ts`, `ui/src/scenario/__tests__/setupUsedVars.test.ts`
- Create: `ui/src/components/run/setupShareView.ts`, `ui/src/components/run/__tests__/setupShareView.test.ts`
- Modify: `testdata/setup_used_vars.json`(사례 하나 추가), `crates/engine/src/setup_bundle.rs` 시험 `used_names_match_shared_table`의 `cases.len() == 11` → `12`

**Interfaces:**
- Produces: `export function setupUsedVars(scenario: Scenario): string[]` — 처음 나온 순서, 중복 없음. 규칙(엔진 `request_flow_refs` + `setup_used_names`의 거울):
  - `setupSteps(scenario)`를 차례로 돌며 각 스텝의 url, 헤더 **값**, form 값, raw 본문의 `{{inner}}` 토큰마다 이름 = `inner.trim()`(캐스트를 떼지 않는다).
  - JSON 본문은 문자열 잎만. 잎 전체(`trim` 뒤)가 토큰 **하나**이고 `splitFlowToken(inner).cast !== null`이면 이름 = `base`; 아니면 잎 안 토큰마다 `inner.trim()`. 객체 키는 보지 않는다.
  - 그 스텝보다 **앞선** 준비 스텝이 추출하는 이름은 뺀다(같은 스텝·뒤 스텝이 추출하는 이름은 남긴다). `${…}`는 이름이 아니다.
  - 토큰 정규식은 `ui/src/scenario/cast.ts`의 `FLOW_TOKEN`과 같은 꼴(`/\{\{\s*([^{}]*?)\s*\}\}/g`).
- Produces: `setupShareView.ts`
  ```ts
  export type SetupUnit = "slot" | "vu";
  export interface SetupShareInput {
    scenario: Scenario;
    loadModel: "open" | "closed";
    rateMode: "fixed" | "curve" | "stair";
    vus: number | null; vuPeak: number | null; maxInFlight: number | null; // loadFieldsForNotices 결과
    bindings: ReadonlyArray<DataBinding>;
    datasets: ReadonlyArray<{ id: string; name: string; row_count: number }> | null; // null = 읽는 중
    simpleMode: boolean;
    poolMode: boolean;
    selected: SetupShare | null;
  }
  export type PerRowState =
    | { kind: "hidden" }                       // 준비가 쓰는 변수 없음, 안 골랐음
    | { kind: "no_vars" }                      // 변수 없음인데 골라져 있음
    | { kind: "simple" }                       // 간단 모드 + 준비 바인딩 없음
    | { kind: "unconnected"; vars: string[] }  // 준비 바인딩 없음
    | { kind: "ready"; varying: string[]; fixed: string[]; count: number | null; rows: number | null; truncated: boolean };
  export interface SetupShareView {
    unit: SetupUnit;
    usedVars: string[];
    perUnit: { count: number | null; max: boolean };
    perRow: PerRowState;
    bindingNotes: { datasetName: string; extraColumns: boolean }[]; // 고른 것이 once·per_row일 때만
    poolNote: boolean;        // poolMode && 고른 것이 once·per_row
    sameValuesHint: boolean;
    blocked: boolean;         // 고른 것이 per_row && perRow.kind !== "ready"
    selectedCount: { count: number | null; max: boolean }; // 부하 모델 줄용
  }
  export function setupShareView(i: SetupShareInput): SetupShareView
  ```
  - `unit` = `loadModel === "open" ? "slot" : "vu"`. `units` = open → `maxInFlight`, closed fixed → `vus`, closed curve → `vuPeak`(Rust `Profile::concurrency_demand`와 같은 뜻). `perUnit = { count: units, max: loadModel === "open" || rateMode === "curve" }`.
  - 준비 바인딩 = `mappings` 중 `kind === "column"`이고 `var ∈ usedVars`인 것이 있는 바인딩. `varying` = 그 매핑들의 `var`(usedVars 순서), `fixed` = usedVars − varying.
  - `perRow` 판정 순서: usedVars 비었음 → 골랐으면 `no_vars`, 아니면 `hidden` → 준비 바인딩 있음 → `ready` → `simpleMode` → `simple` → `unconnected`. `ready.rows` = 준비 바인딩들의 `row_count` 최댓값 — `datasets === null`이거나 준비 바인딩 **하나라도** 목록에 없으면 `null`(아는 것만의 최댓값을 쓰지 않는다: 모르는 쪽이 더 클 수 있다), `count` = `rows`와 `units`가 둘 다 있으면 `min`, 아니면 `null`, `truncated` = 둘 다 있고 `rows > units`.
  - `bindingNotes`: 고른 것이 `once`·`per_row`면 준비 바인딩마다 `{ datasetName: datasets에서 찾은 이름 ?? dataset_id, extraColumns: column 매핑 중 var ∉ usedVars인 것이 있음 }`.
  - `sameValuesHint` = `selected === null` && 준비 바인딩 없음 && usedVars 중 시나리오 `variables` 값이 객체(생성기)인 이름이 없음 && 준비 요청 글자(url·헤더 값·form·raw·JSON 잎)에 `/\$\{\s*vu_id\s*(:[^}]*)?\}/`가 없음 && `units !== null && units > 1`.
  - `selectedCount` = `selected` 없음 → `perUnit`, `once` → `{1, false}`, `per_row` → `{ perRow가 ready면 count 아니면 null, false }`.

- [ ] **Step 1: 공유 표 사례 하나** — `testdata/setup_used_vars.json` 끝에 `whitespace_in_token`: 준비 스텝 url `"http://h/{{ a }}/x"`, candidates `["a"]`, used `["a"]`. (JSON 잎 안 섞인 캐스트 `"id-{{m:num}}"`는 넣지 않는다 — UI 모델(`cast.ts` 섞인 잎 캐스트 거부)이 그 시나리오를 읽지 않아 화면에 닿지 않는다.) Rust 시험의 사례 수를 12로 고치고 `cargo test -p handicap-engine used_names_match_shared_table`. **기대값은 가설이다** — Rust가 다르게 답하면 기대값을 Rust에 맞추지 말고 멈춰 보고한다(엔진 쪽이 틀렸을 수도 있다).
- [ ] **Step 2: 실패하는 TS 테스트**
  - `setupUsedVars.test.ts` `matches_shared_table`: 12개 사례마다 `parseScenarioDoc(c.scenario_yaml)`의 모델이 null이 아님을 먼저 단언하고, `setupUsedVars(model)`과 `c.candidates`의 교집합(candidates 순서)이 `c.used`와 같다. 파일 경로 `nodePath.resolve(__dirname, "../../../../testdata/setup_used_vars.json")`.
  - `order_and_dedup`: 스텝 둘이 `b`, `a`, `b` 순으로 부르면 `["b","a"]`.
  - `setupShareView.test.ts`:
    - `unit_and_max_follow_load_model`: open fixed 슬롯 200 → `unit "slot"`, `perUnit {200, true}`; closed fixed VU 50 → `{"vu", 50, false}`; closed curve 최고 30 → `{"vu", 30, true}`.
    - `per_row_states`: 변수 없음 → `hidden`, 같은데 `selected "per_row"` → `no_vars`·`blocked`; 열 연결 없음 → `unconnected` + `vars` = `["username","password","clientId"]`; 간단 모드 + 연결 없음 → `simple`; 간단 모드 + 연결 있음 → `ready`.
    - `ready_counts`: 계정 5행 · 슬롯 200 → `count 5`, `truncated false`, `varying ["username","password"]`, `fixed ["clientId"]`; 250,000행 · 슬롯 10,000 → `count 10000`, `rows 250000`, `truncated true`; 3행·7행 두 준비 바인딩 · VU 50 → `count 7`.
    - `row_counts_unknown_leaves_count_blank`: `datasets: null` → `ready`, `count null`, `blocked false`.
    - `literal_mapping_is_not_varying`: 준비가 쓰는 `user`가 고정값 매핑뿐 → `unconnected`.
    - `binding_notes`: `once` + 준비 바인딩(열 `username`·`account_no`, 준비는 `username`만 씀) → `[{ datasetName: "accounts.csv", extraColumns: true }]`; 키 없음 → `[]`.
    - `same_values_hint`: 연결 없음·생성기 없음·슬롯 200 → 참; 준비가 생성 변수를 쓰면 거짓; 준비 url에 `${vu_id}` → 거짓; 슬롯 1 → 거짓; `selected "once"` → 거짓.
    - `pool_note`: `poolMode` + `once` → 참, `poolMode` + 키 없음 → 거짓.
    - `selected_count`: `per_row` ready 5 → `{5,false}`; `once` → `{1,false}`; 키 없음 열린 부하 200 → `{200,true}`.
- [ ] **Step 3: RED** — `cd ui && pnpm test setupUsedVars setupShareView`(모듈 없음).
- [ ] **Step 4: 구현.**
- [ ] **Step 5: GREEN** — 같은 명령 + `pnpm lint && pnpm build`.
- [ ] **Step 6: 되돌려 확인** — `setupUsedVars`가 url 토큰에서도 캐스트를 떼게 바꾸면 `matches_shared_table`(`cast_in_url`)이 RED, 앞선 스텝 추출 빼기를 지우면 `extracted_by_earlier_step`이 RED. 원복.
- [ ] **Step 7: 커밋** — `feat(ui): 준비가 쓰는 변수와 준비 칸 판단 함수 (setup-share B)` (cargo 게이트가 돈다 — background 금지 규칙에 따라 foreground 600000 ms).

### Task 3: 준비 스텝 칸 컴포넌트 (spec D11 · 목업 안 A, 상황 1–4)

**Files:**
- Create: `ui/src/components/run/SetupShareField.tsx`, `ui/src/components/run/__tests__/SetupShareField.test.tsx`
- Modify: `ui/src/components/run/setupNoticeRules.ts`(앵커 `scanFlowVars({ ...scenario, steps: [] })`, `per_slot`), `ui/src/components/run/SetupNotices.tsx`, `ui/src/i18n/ko.ts`(앵커 `setupNotice: {`, `perSlot`)
- Test: 기존 `setupNoticeRules`·`SetupNotices` 테스트

**Interfaces:**
- Consumes: Task 2 `SetupShareView`, Task 1 `SetupShare`.
- Produces:
  ```tsx
  export function SetupShareField(props: {
    view: SetupShareView;
    selected: SetupShare | null;
    onSelect: (v: SetupShare | null) => void;
    onSwitchToDetailed?: () => void;   // 간단 모드 「상세 모드로 바꾸기」
    notices?: ReactNode;               // 첫 줄을 골랐을 때만 그린다(SetupNotices)
    radioName: string;                 // 한 화면에 칸이 둘 생기지 않게
  }): JSX.Element
  export function SetupRunsLine(props: { view: SetupShareView; selected: SetupShare | null; onChange: () => void }): JSX.Element
  ```
- 모양(목업 안 A의 클래스 그대로): 물음 `p.mb-2.text-sm.text-slate-700` → `div.flex.max-w-2xl.flex-col.gap-2` 안에 줄 셋. 줄 = `relative flex items-start gap-3 rounded-lg border p-3`, 고름 `border-accent-500 bg-accent-50`, 안 고름 `border-slate-200`. 동그라미는 목업의 `span` 대신 **native `<input type="radio">`** + 줄 전체를 덮는 `<label>`(stretched-label, `after:content-['']` 필수 — `ui/CLAUDE.md`). 제목 `font-semibold text-slate-900`(고를 수 없으면 `text-slate-400`), 횟수 `ml-auto shrink-0 whitespace-nowrap text-sm font-semibold tabular-nums text-slate-700`, 예시 `text-xs text-slate-600`, 바뀌는 값 줄 `text-xs text-slate-500` + 이름 `font-mono`. 같은 값 안내는 목업 상황 1의 상자(`mt-2 max-w-2xl rounded-md border p-2 text-sm border-accent-200 bg-accent-50 text-accent-800`).
- 줄 순서: 첫 줄(`null`), 「딱 한 번만」(`"once"`), 「데이터 한 행에 한 번씩」(`"per_row"`, `perRow.kind === "hidden"`이면 없음). 셋째 줄 라디오는 `ready`가 아니면 `disabled`(골랐으면 `checked`는 그대로).
- 고른 줄 아래(같은 줄 상자 안): 행이 많음 → 바인딩 안내들 → 풀 모드 안내. 셋째 줄이 `unconnected`·`simple`·`no_vars`면 예시 대신 문구 표의 글.
- 라디오 접근명 = 제목만(예시·횟수는 `aria-describedby`). 이름 목록은 목업 상황 4 그대로 `font-mono break-all`.
- `SetupRunsLine`: 목업 부하 모델 칸의 `p.mt-2.text-sm.text-slate-700` + 굵은 횟수 + `바꾸기` 단추(`text-accent-700 underline`).
- `setupNoticeRules.ts`: 준비 변수를 `new Set(setupUsedVars(scenario))`로 구한다. `per_slot` 종류·`ko.runDialog.setupNotice.perSlot`을 지운다(새 줄의 횟수와 같은 말 — spec D11). 나머지 셋(`burst`·`shared_rows`·`not_per_vu`)은 그대로.
- `SetupNotices.tsx`: 바깥 `Callout`의 제목(「준비 스텝 안내」)을 빼고 목록만 그리는 `variant="embedded"` 속성을 더한다(칸 안에 들어가므로). 기본값은 지금 모양.

- [ ] **Step 1: 실패하는 테스트**(`SetupShareField.test.tsx` — 보기는 Task 2 함수로 만든다, 손으로 만든 객체 말고)
  - `renders_three_rows_with_counts`: 슬롯 200·계정 5행 연결 → 라디오 셋 `getByRole("radio",{name:"슬롯마다 한 번씩"})`·`"딱 한 번만"`·`"데이터 한 행에 한 번씩"`, 횟수 글 `"최대 200번 실행"`·`"1번 실행"`·`"5번 실행"`, 바뀌는 값 `"행마다 바뀌는 값: username, password · 고정된 값: clientId"`.
  - `selecting_calls_onSelect`: 둘째 줄 클릭 → `onSelect("once")`, 첫 줄 → `onSelect(null)`.
  - `unconnected_row_is_disabled_with_guidance`: 연결 없음 → 셋째 라디오 `disabled`, 연결 안내 글.
  - `simple_mode_offers_switch`: 간단 모드 → `상세 모드로 바꾸기` 단추가 `onSwitchToDetailed`를 부른다.
  - `selected_but_unusable_stays_checked`: `selected "per_row"` + 연결 없음 → 셋째 라디오 `checked`이면서 `disabled`, 안내가 보인다.
  - `notices_only_under_first_row`: `notices`는 `selected === null`일 때만 DOM에 있다.
  - `same_values_hint_box`: 연결 없음·슬롯 200 → `"모두 같은 값으로 최대 200번 실행됩니다. 한 번 실행한 결과를 함께 써도 된다면 「딱 한 번만」을 고르세요."`.
  - `pool_and_binding_notes`: `poolMode` + `once` + 준비 바인딩(`accounts.csv`, 준비가 안 쓰는 열 있음) → `"accounts.csv는 첫 행만 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다. 계속 바꿀 열이 있으면 그 파일을 데이터셋에 한 번 더 연결하세요."`와 풀 모드 글.
  - `truncated_rows_note`: 250,000행·슬롯 10,000 + `per_row` → `"데이터 250,000행 중 앞의 10,000행만 씁니다. 슬롯 하나가 한 행을 쓰기 때문입니다."`.
  - `runs_line_shows_selected_count`: `per_row` 5 → 텍스트 `준비 스텝 5번 실행 · 바꾸기`(공백 무시 비교), `바꾸기` 클릭 → `onChange`.
  - 규칙 테스트(`components/run/__tests__/setupNotices.test.ts`): `per_slot` 기대를 지우고, `not_per_vu`가 `{{n:num}}`을 url에 쓰는 준비에서 `n`을 준비 변수로 보지 않는 사례 하나를 더한다(`setupUsedVars`로 바뀐 것의 이빨).
- [ ] **Step 2: RED** — `cd ui && pnpm test SetupShareField setupNotices SetupNotices`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 목업 대조** — orchestrator가 `pnpm dev`로 띄울 필요 없이, 이 task 리뷰 brief에 「목업 안 A 클래스와 한 줄씩 대조」를 넣는다. 첫 렌더 화면 대조(라이브)는 Task 4 뒤.
- [ ] **Step 6: 커밋** — `feat(ui): 준비 스텝 실행 방식 칸과 횟수 줄 (setup-share B)`

### Task 4: 실행 창에 붙이기 (spec D11 · US3)

**Files:**
- Modify: `ui/src/components/run/RunDialog.tsx` — 섹션 `index={…}`(앵커 `sectionDatasetTitle`·`sectionMeasureTitle`·`sectionAdvancedTitle`·`jenShown ? 7 : 6`), 바닥의 `<SetupNotices`(앵커 `setupSteps(scenario).length > 0 && (`), `canSubmit`, `blockedReasons`, `<LoadModelFields`
- Modify: `ui/src/components/run/LoadModelFields.tsx` — `type Props`에 `setupLine?: ReactNode`
- Test: `ui/src/components/run/__tests__/RunDialog.setupShare.test.tsx`(새), `LoadModelFields` 테스트

**Interfaces:**
- Consumes: Task 1 상태, Task 2 `setupShareView`, Task 3 컴포넌트.
- `hasSetup = scenario !== null && setupSteps(scenario).length > 0`. 보기 = `setupShareView({ scenario, ...loadFieldsForNotices({...}), bindings, datasets: useDatasets().data?.datasets ?? null, simpleMode: mode === "simple", poolMode: pool.data?.pool_mode === true, selected: setupShare })` — `hasSetup`일 때만.
- 번호: 상세 = 1 부하 모델 · 2 환경 · 3 데이터셋 · **4 준비 스텝**(`hasSetup`) · 측정 `hasSetup ? 5 : 4` · 판정·고급 `+1` · Jennifer `+1` · 저장 `+1`. 간단 = 1 · 2 · **3 준비 스텝**. 섹션 이름 = 문구 표의 「준비 스텝」, 꼬리표 「선택」.
- 바닥의 `SetupNotices` 렌더를 지우고 `SetupShareField`의 `notices`로 넘긴다(`variant="embedded"`).
- `canSubmit`에 `&& !(hasSetup && view.blocked)`. `blockedReasons`에 문구 표 「막힘 사유」.
- `LoadModelFields`의 `setupLine`은 세 자리에 그린다: 열린 부하 — `errs.maxInFlightInvalid` 오류 `<p>` 바로 뒤, 닫힌 고정 — VU 칸이 든 `grid grid-cols-3` 블록 바로 뒤, 닫힌 곡선 — `{curveEditor}` 바로 뒤(간단 모드 닫힌 곡선은 그 자리가 없어 그리지 않는다 — 바로 아래가 준비 칸이다). ScheduleForm은 넘기지 않는다.
- `바꾸기` → 준비 칸 섹션(`id`)을 `scrollIntoView({ block: "center" })`하고 고른 라디오에 `focus()`.
- 간단 모드 `상세 모드로 바꾸기` → `setMode("detailed")`.

- [ ] **Step 1: 실패하는 테스트**(`RunDialog.setupShare.test.tsx`, 픽스처 시나리오 id에 I·L·O·U 금지)
  - `section_numbers_with_setup`: 준비 스텝 시나리오, 상세 → 칸 번호 `준비 스텝`=4, `측정`=5; 간단 → `준비 스텝`=3.
  - `no_setup_steps_hides_section_and_drops_key`: 준비 없는 시나리오 + 프리셋 `once` → `준비 스텝` 칸 없음, `측정`=4, 본문에 키 없음.
  - `choose_once_submits_once`: 「딱 한 번만」 → 본문 `setup_share: "once"`; 다시 첫 줄 → 키 없음(정확 `not.toHaveProperty`).
  - `per_row_without_binding_blocks_until_changed`: `initial.profile.setup_share = "per_row"` + 바인딩 없음 → 셋째 라디오 `checked`, 「실행하기」 `disabled`, 막힘 사유 글; 「딱 한 번만」을 고르면 활성.
  - `load_line_follows_model_change`: 기본(닫힌 고정 VU 2) → `준비 스텝 2번 실행`, 첫 줄 제목 `VU마다 한 번씩`; VU 칸을 50으로 → `준비 스텝 50번 실행`; 열린 부하로 바꾸고 동시 요청 상한 200 → `준비 스텝 최대 200번 실행`, 첫 줄 제목 `슬롯마다 한 번씩`.
  - `change_link_focuses_selected_radio`: `바꾸기` → `document.activeElement`가 고른 라디오(`scrollIntoView`는 `vi.fn()`으로 심는다 — jsdom에 없다).
  - `simple_mode_switch_link`: 간단 모드 `상세 모드로 바꾸기` → 데이터셋 칸이 보인다.
  - `notices_moved_into_section`: 닫힌 고정·상승 0 → 「준비 스텝이 VU 수만큼 한꺼번에 나갑니다…」가 준비 칸(`getByRole("group",{name:/준비 스텝/})`) 안에 있고, 「딱 한 번만」을 고르면 사라진다.
  - 기존 `RunDialog` 테스트 전체가 고치지 않고 통과(번호를 단언하는 테스트는 준비 없는 시나리오라 그대로여야 한다 — 고쳐야 하면 멈춰 보고).
- [ ] **Step 2: RED** — `cd ui && pnpm test RunDialog`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** — 인자 없는 `pnpm test` 전체 + `pnpm lint && pnpm build`(RunDialog를 그리는 모든 페이지 테스트가 같이 돈다).
- [ ] **Step 5: 되돌려 확인** — `canSubmit`의 새 항을 지우면 `per_row_without_binding_blocks_until_changed`가 RED. 원복.
- [ ] **Step 6: 첫 화면 대조(orchestrator)** — `/live-verify`로 띄운 실행 창을 목업 안 A·상황 1·2와 나란히 스크린샷으로 본다. 어긋나면 이 task로 돌려보낸다.
- [ ] **Step 7: 커밋** — `feat(ui): 실행 창에 준비 스텝 칸 (setup-share B)`

### Task 5: 스케줄 창에 붙이기 (spec D11 끝 문단)

**Files:**
- Modify: `ui/src/components/run/ScheduleForm.tsx` — `<DataBindingPanel` 바로 아래, `<SetupNotices`(앵커 `ScheduleForm`의 `SetupNotices` 렌더), `canSubmit`, `blockedReasons`
- Test: `ScheduleForm` 테스트 파일

**Interfaces:**
- 칸은 `DataBindingPanel` 바로 아래, `parsedScenario`가 있고 준비 스텝이 있을 때만. 번호 없는 지금 모양(이 폼에는 `Section` 번호가 없다)에 맞춰 제목만.
- `poolMode`는 `usePoolWorkers()`에서. 이 훅을 새로 부르면 one-shot `fetchMock` 큐를 쓰는 기존 테스트가 깨질 수 있다 — 그 파일에서 `vi.mock("../../../api/hooks", async (orig) => ({ ...(await orig()), usePoolWorkers: vi.fn() }))` + `beforeEach` 기본 `{ data: undefined }`(`ui/CLAUDE.md` factory-spread 항목).
- 막힘은 **폼의 `enabled`가 참일 때만** — 꺼진 스케줄은 서버도 이 검사를 하지 않는다(spec D1). 꺼진 채 저장하면 그대로 보낸다.
- 바닥의 `SetupNotices`는 칸 안으로 옮긴다(Task 4와 같게).

- [ ] **Step 1: 실패하는 테스트**
  - `schedule_shows_setup_field_and_submits`: 준비 스텝 시나리오 → 칸이 보이고 「딱 한 번만」 저장 → 본문 `once`.
  - `disabled_schedule_can_save_unusable_per_row`: `per_row` + 바인딩 없음 + 켜짐 → 저장 막힘; 켜짐을 끄면 저장되고 본문에 `per_row`.
  - `schedule_pool_note`: `usePoolWorkers`가 `pool_mode: true` → `once`를 고르면 풀 모드 글.
- [ ] **Step 2: RED** — `cd ui && pnpm test ScheduleForm`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** — 전체 `pnpm test` + `pnpm lint && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 스케줄 창에 준비 스텝 칸 (setup-share B)`

### Task 6: run 화면 — 준비 중 진행과 중단 (spec D12 · US4 · 목업 5)

**Files:**
- Modify: `ui/src/api/schemas.ts`(앵커 `SetupLiveSchema`), `ui/src/pages/RunDetailPage.tsx`(앵커 `r.status === "running" && (`, `<SetupLiveLine`), `ui/src/i18n/ko.ts`(앵커 `setupLive: {` 아래 `runDetail`)
- Create: `ui/src/components/run/SetupPendingLine.tsx`
- Test: `ui/src/pages/__tests__/RunDetailPage*.test.tsx`

**Interfaces:**
- `SetupLiveSchema`에 `total: z.number().int().optional()`.
- `SetupPendingLine({ ok, total })` — 목업 5 그대로: `flex items-center gap-3 rounded-md border border-slate-200 bg-white px-3 py-2 text-sm`, 라벨 `font-semibold text-slate-700`, 숫자 `tabular-nums` + `<b>`, 막대 `flex h-1.5 flex-1 overflow-hidden rounded-full bg-slate-100` 안 `h-full bg-accent-500`(폭 = `ok/total`, 0–100% 자름), 꼬리 `text-xs text-slate-500`. 막대에 `role="progressbar"` + `aria-valuenow={ok}` `aria-valuemax={total}` `aria-label="준비 스텝 진행"`.
- 보이는 조건: `r.status === "pending" && r.setup_live?.total !== undefined`.
- 중단 단추 조건: `r.status === "running" || (r.status === "pending" && r.setup_live !== undefined)`(spec D12).
- 실행 중 준비 줄(`SetupLiveLine`)은 `r.profile.setup_share`가 있으면 그리지 않는다.
- `setupLiveView`는 바꾸지 않는다. 서버는 `total`을 `pending`일 때만 싣고, 공유 run의 `running` 줄은 숨기므로 §B139 (5)의 「실행 중 분모」는 spec D12(숨김)로 해소된다 — 마무리 기록에 적는다.
- 실패 사유는 지금의 `failReason` 상자가 서버 글을 그대로 보인다 — 코드 변경 없음, 테스트만.

- [ ] **Step 1: 실패하는 테스트**
  - `pending_setup_shows_progress_and_abort`: `status "pending"`, `setup_live {ok:3, failed:0, interrupted:0, total:5}` → `3` `/ 5번 완료`, `모두 끝나면 부하를 시작합니다`, `progressbar` `aria-valuenow="3"`, 「중단」 단추가 있고 누르면 abort 요청.
  - `pending_without_setup_live_has_no_abort`: `pending`, `setup_live` 없음 → 중단 단추 없음(지금 동작).
  - `running_with_setup_share_hides_setup_line`: `running` + `profile.setup_share "once"` + `setup_live` → 「준비 스텝」 줄 없음; 키 없으면 지금처럼 있음.
  - `failed_setup_reason_is_shown`: `failed` + `message` `준비 스텝에 실패해 부하를 시작하지 않았습니다. 5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)` → 그 글 그대로.
  - `run_schema_accepts_setup_live_total`: `RunSchema.parse`가 `total`을 받고, `total` 없는 옛 응답도 받는다.
- [ ] **Step 2: RED** — `cd ui && pnpm test RunDetailPage`. `pending_without_setup_live_has_no_abort`·`failed_setup_reason_is_shown`은 지금 동작을 지키는 테스트라 처음부터 통과한다.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** — 전체 `pnpm test` + `pnpm lint && pnpm build`.
- [ ] **Step 5: 되돌려 확인** — 중단 단추 조건을 `running`만으로 되돌리면 `pending_setup_shows_progress_and_abort`가 RED. 원복.
- [ ] **Step 6: 커밋** — `feat(ui): run 화면에 준비 중 진행과 중단 단추 (setup-share B)`

### Task 7: 리포트·유효성 배지·인쇄 보고서 (spec D10·D12)

**Files:**
- Modify: `ui/src/components/report/SetupSection.tsx`, `ui/src/components/report/ReportView.tsx`(앵커 `<SetupSection`), `ui/src/components/report/ValidityBanner.tsx`(앵커 `case "setup_failed":`), `ui/src/print/setupTable.ts`(`leadParts`), 인쇄에서 `buildSetupModel`을 부르는 곳(`grep -rn "buildSetupModel(" ui/src/print`), `ui/src/i18n/ko.ts`(앵커 `ko.report.setup`의 `headline`, `ko.validity.reason.setup_failed`, `ko.print.setup`)
- Test: `SetupSection`·`ValidityBanner`·`print/__tests__/setupTable.test.ts`, 배선은 `components/report/__tests__/ReportView.setup.test.tsx`·`print/__tests__/buildPrintDoc.setup.test.ts`

**Interfaces:**
- `SetupSection`에 `share?: SetupShare`와 `loadStarted?: boolean`(= `report.run.started_at !== null`, 없으면 참으로 본다 — 기존 호출부·테스트를 건드리지 않으려고) 속성. `share`가 있으면: 머리 = `loadStarted`면 문구 표 「리포트 머리 `once`/`per_row`」, 아니면 「리포트 머리(부하 시작 안 함)」, 실패 경고 = 「리포트 실패」(`setup.failed`), 중단 = 「리포트 중단」(`setup.interrupted`), `steadyNote`는 그리지 않는다. 없으면 지금 글 그대로. `ReportView`는 `share={profile.setup_share}`.
- `ValidityBanner`에 `setupShared?: boolean`. 참이면 `setup_failed` 글 = 문구 표 「유효성 배지」. `ReportView`가 `setupShared={profile.setup_share !== undefined}`.
- `buildSetupModel` 입력에 `share?: SetupShare`와 `loadStarted?: boolean`(없으면 참). `share`가 있으면 `lead` = `failed > 0` → 「인쇄 실패」, 아니고 `!loadStarted` → 「인쇄 중단」, 아니면 방식별 「인쇄 … 성공」 + 「인쇄 꼬리(공유)」. 숫자는 지금처럼 굵은 조각(`LinePart`)으로. 부르는 곳은 `ProfileSchema.safeParse` 결과에서 `setup_share`를 넘긴다(`normalizeProfile` 금지 — `ui/CLAUDE.md` 인쇄 항목).
- 화면 문구를 바꾸면 `just verify-print-test`를 돌린다(`ui/CLAUDE.md` 인쇄 첫 항목).

- [ ] **Step 1: 실패하는 테스트**
  - `SetupSection` `share_headlines`(`loadStarted true`): `share "once"`, 스텝 2 → `준비 스텝 2개 · 한 번 실행해 모두 함께 씀`; `per_row`, ok 5 → `준비 스텝 2개 · 데이터 5행을 한 번씩 실행해 나눠 씀`; 키 없음, 슬롯 200 → 지금 글 `준비 스텝 2개 · 슬롯 200개 준비 완료`.
  - `share_failure_texts`: `per_row`, ok 3·failed 1·interrupted 1 → 펼친 뒤 `준비 스텝 실행 1번이 실패해 부하를 시작하지 않았습니다.`·`준비 스텝 실행 1번은 끝나기 전에 run이 멈췄습니다.`, `유지 구간 안에서도` 글 없음(`steadyNote` 참이어도).
  - `ValidityBanner` `shared_setup_failed_text`: `setupShared` → `준비 스텝에 실패해 부하를 시작하지 않았습니다`; 없으면 지금 글.
  - `SetupSection` `share_not_started_headline`: `once`, `loadStarted false`, failed 1 → `준비 스텝 2개 · 부하를 시작하지 않음`.
  - `setupTable` `share_lead`: `once` 성공·`per_row` 성공(5)·`per_row` 실패(ok 3·failed 1·interrupted 1 → `5번 중 1번`)·중단(ok 3, failed 0, `loadStarted false`)의 이어 붙인 `lead` 글이 문구 표와 같다; 키 없음은 기존 스냅숏 그대로.
  - 배선 `ReportView.setup.test.tsx` `report_view_passes_share`: 프로필 `once` + `started_at` 있는 리포트 → 머리 `한 번 실행해 모두 함께 씀`; `validity.reasons`에 `setup_failed`가 든 공유 run 리포트 → 배지 글이 공유 글; 프로필 `once` + `run.started_at: null` + failed 1 → 머리 `준비 스텝 2개 · 부하를 시작하지 않음`.
  - 배선 `buildPrintDoc.setup.test.ts` `print_doc_passes_share`: `per_row` 리포트 → 준비 절 `lead`에 `데이터 5행에 한 번씩`; `run.started_at: null` + failed 0 + ok 3 → `lead`에 `마친 뒤 run이 멈춰 부하를 시작하지 않았습니다`.
- [ ] **Step 2: RED** — `cd ui && pnpm test SetupSection ValidityBanner setupTable ReportView.setup buildPrintDoc.setup`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** — 전체 `pnpm test` + `pnpm lint && pnpm build` + `just verify-print-test`.
- [ ] **Step 5: 되돌려 확인** — `ReportView`가 `share`를 넘기지 않게 하면 `report_view_passes_share`, `buildPrintDoc`이 `share`를 넘기지 않게 하면 `print_doc_passes_share`가 RED. 둘이 `loadStarted`를 넘기지 않게 해도 각 테스트의 `started_at: null` 사례가 RED. 각각 원복.
- [ ] **Step 6: 커밋** — `feat(ui): 리포트·인쇄의 준비 스텝 글을 실행 방식에 맞춘다 (setup-share B)`

### Task 8: 비교 화면·비교 인쇄 (spec D12)

**Files:**
- Create: `ui/src/compare/setupShareNotice.ts`, `ui/src/compare/__tests__/setupShareNotice.test.ts`
- Modify: `ui/src/pages/ScenarioComparePage.tsx`(앵커 `latencyBasisMismatch &&`), `ui/src/print/compare/fairness.ts`(`ItemKey`·`ITEM_ORDER`·`NAMED_PROFILE_KEYS`·`itemValues`·`itemLabel`·`itemText`·`optional` 집합), `ui/src/print/compare/headline.ts`(앵커 `bs.failed !== afterSetup.failed`), `ui/src/i18n/ko.ts`(`ko.compare`·`ko.print.cmp`)
- Test: `ui/src/print/compare/__tests__/fairness.test.ts`, `headline` 테스트, `ScenarioComparePage` 테스트

**Interfaces:**
- `export function setupShareNotice(reports: Array<Pick<Report, "run" | "setup">>, baselineId: string): { text: string } | null` — `report.setup`이 있는 run만 본다. 각 run의 방식 이름 = `setup_share`(`run.profile`을 `ProfileSchema.safeParse`) → 문구 표 세 줄 제목, 첫 줄 단위는 그 run의 `deriveLoadMode`. 모두 같으면(또는 대상이 둘 미만) `null`. 대상이 둘이면 「비교 화면 둘」(기준 run이 `{a}`), 셋 이상이면 「셋 이상」. 그리기는 `LatencyBasisNote`와 같은 자리·바깥 여백(`mb-4`)의 `<Callout variant="warn" role="status">` 한 줄.
- `fairness.ts`:
  - `ItemKey`에 `"setupShare"`, `ITEM_ORDER`에서 `"data"` 바로 뒤, `optional` 집합에 넣는다. `NAMED_PROFILE_KEYS`에 `"setup_share"`(안 넣으면 「그 밖의 설정」으로도 잡혀 두 번 센다).
  - 준비 정보 `type SetupCtx = { hasSetup: boolean; used: ReadonlySet<string> }` — `parseScenarioDoc(m.report.scenario_yaml)`(`yamlObj`는 날 YAML이라 모델 꼴이 아니다)의 모델로 `setupSteps`·`setupUsedVars`. 읽기 실패 = `{false, ∅}`. `itemValues`·`itemText`에 인자로 더한다.
  - `setupShare` 값 = `hasSetup ? (p.setup_share ?? "per_unit") : null`, 글 = 방식 이름(없으면 `null` → 행 생략).
  - `data` 값·글: 준비 바인딩(열 매핑 `var ∈ used`)의 정책을 `setup_share`가 `per_row`면 `` `fixed_row:${unit}` ``(`unit` = 그 run의 `slot`·`vu` — 글이 단위로 갈리므로 값도 갈라야 `fair()` 불변식이 선다), `once`면 `"first_row"`로 바꿔 넣은 바인딩 목록. 글의 방식 이름은 문구 표 「비교 인쇄 데이터」(단위는 그 run). 키 없으면 지금 그대로.
- `headline.ts`: 준비 실패 문장은 `before.profile?.setup_share` 또는 `after.profile?.setup_share`가 있으면 쓰지 않는다.

- [ ] **Step 1: 실패하는 테스트**
  - `setupShareNotice.test.ts`: 키 없음 vs `once` 두 run → 「비교 화면 둘」 글(`{a}` = `슬롯마다 한 번씩`, `{b}` = `딱 한 번만`); 같은 방식 → `null`; 한쪽 `setup` 없음 → `null`; 셋 → 「셋 이상」.
  - `fairness.test.ts`(기존 `fair()` 도우미의 두 불변식을 그대로 통과):
    - `setup_share_row_differs`: 키 없음 vs `once`, 둘 다 준비 스텝 있음 → 행 `준비 스텝 실행` 「다름」, 「그 밖의 설정」 행 없음.
    - `setup_share_row_absent_without_setup`: 둘 다 준비 스텝 없음 → 행 없음.
    - `data_same_when_only_unused_policy_differs`: 둘 다 `per_row`, 준비 바인딩 정책만 `per_vu` vs `unique` → 「데이터 연결」 같음, 글에 `슬롯마다 한 행 고정`.
    - `data_differs_absent_vs_once`: 키 없음(`per_vu`) vs `once` → 「데이터 연결」 다름.
    - `data_differs_by_unit`: 둘 다 `per_row`, 한쪽 열린 부하·한쪽 닫힌 부하 → 「데이터 연결」 다름, 글 `슬롯마다 한 행 고정` vs `VU마다 한 행 고정`.
  - `headline` `no_setup_failed_sentence_with_share`: 한쪽 `per_row`, 실패 수 0 → 1 → 준비 실패 문장 없음; 둘 다 키 없음 → 지금 문장.
  - `ScenarioComparePage` `shows_setup_share_notice`: 위 두 run 비교 → 글이 보인다.
- [ ] **Step 2: RED** — `cd ui && pnpm test setupShareNotice fairness headline ScenarioComparePage`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** — 전체 `pnpm test` + `pnpm lint && pnpm build` + `just verify-print-test`.
- [ ] **Step 5: 되돌려 확인** — `data`의 정책 바꿔 넣기를 지우면 `data_same_when_only_unused_policy_differs`가 RED. 원복.
- [ ] **Step 6: 커밋** — `feat(ui): 비교 화면·비교 인쇄에 준비 스텝 실행 방식 (setup-share B)`

### Task 9: 편집기 문구·새 시나리오 틀·README·작업 규칙 (spec D12 마지막 두 행 · §11)

**Files:**
- Modify: `ui/src/i18n/ko.ts`(앵커 `setupSectionNote:`, `setupStepHint:`), `ui/src/scenario/templates.ts`(앵커 `# 준비 스텝: VU마다 한 번만 실행합니다`), `README.md`(앵커 `VU마다 한 번)과 본 스텝`, `**사용자(VU)마다 한 번만**`, `# 준비 스텝 — VU마다 한 번만 실행`), `docs/dev/working-rules.md`
- Test: `ui/src/components/scenario/__tests__/Inspector.setup.test.tsx`(「VU마다 한 번만 실행됩니다.」), `FlowOutline.setup.test.tsx`(「준비 스텝 — VU마다 한 번만 실행」)

**바꾸는 글:**
- `ko.ts` 두 줄: 문구 표 「편집기 둘」.
- `templates.ts`: `# 준비 스텝: 본 스텝보다 먼저 실행합니다 — 로그인으로 토큰을 받아 둡니다.`
- README 그림 설명: `준비 스텝(회원 로그인, VU마다 한 번)` → `준비 스텝(회원 로그인, 본 스텝보다 먼저)`.
- README YAML 주석: `# 준비 스텝 — VU마다 한 번만 실행, 요약·판정에서 빠짐` → `# 준비 스텝 — 본 스텝보다 먼저 실행, 요약·판정에서 빠짐`(주석 앞 정렬 빈칸 수는 그대로).
- README 기능 줄(spec이 셋째 자리를 빠뜨렸다 — 형제 자리 sweep): `로그인처럼 **사용자(VU)마다 한 번만** 하면 되는 요청을 준비 스텝에 둡니다.` → `로그인처럼 **본 스텝보다 먼저** 해 둘 요청을 준비 스텝에 둡니다. 실행 창에서 VU·슬롯마다 한 번씩, run 전체에서 한 번만, 데이터 한 행에 한 번씩 중에서 고릅니다.` 뒤 문장은 그대로.
- `working-rules.md`: 화면 문구 규칙이 있는 절(`grep -n "로그인" docs/dev/working-rules.md`로 먼저 확인 — 없으면 §8 낱말 절 끝)에 한 줄: `화면 문구에 「로그인」을 박지 않는다(2026-11-22). 예외: 「예:」 뒤의 예시 글(setup-share 실행 창, 사용자 제안 2026-12-17).`

- [ ] **Step 1: 테스트 먼저** — 두 테스트 파일의 기대 글을 새 글로 바꾼다.
- [ ] **Step 2: RED** — `cd ui && pnpm test Inspector.setup FlowOutline.setup`.
- [ ] **Step 3: 고친다.** 그다음 `grep -rn "VU마다 한 번만" ui/src README.md` → 출력 0줄(테스트 포함).
- [ ] **Step 4: GREEN** — 전체 `pnpm test` + `pnpm lint && pnpm build`.
- [ ] **Step 5: 커밋** — `docs(ui): 준비 스텝 설명을 「본 스텝보다 먼저」로 (setup-share B)`

## 마무리 (orchestrator)

1. **리뷰** — task마다 2단계(spec 준수 → 코드 품질). 코드 품질 Opus는 Task 2(엔진과 맞대는 판단)·Task 4(실행 창 막힘·페이로드). 끝에 `handicap-reviewer`(브랜치 전체, 와이어 1:1·조각 A와의 상호작용 초점: 「서버가 지우는 키를 화면이 보내는가」·「옛 run·옛 리포트 화면이 그대로인가」). `finish-slice` §0 보안 grep을 직접 돌리고 매치하면 `security-reviewer`.
2. **라이브(필수 — `/live-verify`, 요청을 세는 응답기, 화면에서 run 생성)**
   - US1: 실행 창에서 open-loop 슬롯 200 + 「딱 한 번만」 → 로그인 1건, run 화면 준비 중 줄이 보였다가 사라짐.
   - US2: 계정 5행(`username`·`password`·`account_no`) 연결 + 「데이터 한 행에 한 번씩」 → 칸 횟수 「5번 실행」, 로그인 5건, 짝 맞음.
   - US3: 목업 상황 1–4를 모두 띄워 목업과 스크린샷 대조. 극단값: 250,000행 × 슬롯 10,000, 긴 변수 이름 여섯 개 — 줄·이름 목록이 칸 밖으로 나가지 않는지 rect로 잰다(390px 폭도).
   - US4: 넷째 계정만 401 → 실패 사유 글, 리포트·인쇄의 준비 글, 유효성 배지 글, 리포트 화면이 깨지지 않음.
   - US5: 키 없는 같은 시나리오 → 칸 첫 줄 기본, 로그인이 슬롯마다, 요청 본문에 키 없음.
   - 준비 중 화면에서 「중단」 → 몇 초 안에 `aborted`.
   - **모든 진입 화면**: 새 실행·다시 실행(API로 만든 `per_row` run 포함)·프리셋 불러오기·간단 모드·스케줄 새로 만들기·편집·켜고 끄기에서 칸과 키를 본다.
   - 비교 화면·비교 인쇄(키 없음 vs `once`)와 단독 인쇄 PDF.
3. **기록** — build-log 한 단락, roadmap §B(`grep -n '^### B' docs/roadmap.md`로 마지막 + 1): 문구 표의 「새 글」·「새 판단」, `${X:-{{a}}}` 차이(Global Constraints), §B139 (5)의 「실행 중 분모」는 숨김으로 해소, 간단 모드 닫힌 곡선에는 「준비 스텝 N번 실행」 줄이 없음, Task 9의 README 셋째 자리. §B139 (8)의 릴리즈 노트 줄(고친 버그 둘 포함)을 이 조각과 함께 쓴다. 현황판·CLAUDE 상태 줄·메모리 `setup-share.md`.
4. 머지·push·릴리즈는 사용자에게 묻는다.

## Spec 대응

| Spec | Task |
|---|---|
| US3 | 2, 3, 4, 5 |
| US1·US2·US5(화면) | 1, 4, 마무리 2 |
| US4(화면) | 6, 7, 마무리 2 |
| D1(화면이 키를 다룸) | 1 |
| D4(준비가 쓰는 변수, TS) | 2 |
| D10 유효성 배지 글 | 7 |
| D11 실행 창 | 2, 3, 4 / 스케줄 5 |
| D12 run 화면 | 6 |
| D12 리포트·인쇄 | 7 |
| D12 비교 화면·비교 인쇄 | 8 |
| D12 편집기·틀·README | 9 |
| §11 working-rules | 9 |
| §B139 (5) | 1(첫 task), 6(`total`, 분모는 숨김으로 해소), 7(배지), 2(공유 표), 9(로그인 줄) |
