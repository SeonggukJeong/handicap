# 요청별로 양을 다르게 보내기 C — 실행 창 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 실행 창과 예약 폼의 도착률 방식에 「요청별」을 더한다. 요청마다(또는 전체 RPS와 비율로) 시점별 목표를 적고, 실제로 나갈 양을 그림과 표로 보고, 적은 대로 보낼 수 없으면 이유와 고친 값을 본 뒤 실행한다.

**Architecture:** 화면 상태는 초안(`MixDraft`) 하나이고, 초안 ↔ `request_mix` 변환·검사·다시 열기 맞춤은 모두 순수 함수다. 흐름별 시작 횟수·나갈 양·이유·고친 값은 서버 미리보기만 계산한다(ADR-0073). 화면은 「스텝마다 흐름 한 번에 몇 번 나가는가」만 TS로 세고, Rust와 같은 픽스처로 묶는다 — 그래야 서버 답 없이도 표를 그리고 실행할 수 있다. 편집기는 `RunDialog`와 `ScheduleForm`이 같은 컴포넌트와 같은 훅을 쓴다.

REVIEW-GATE: APPROVED

**Tech Stack:** TypeScript·React·React Query·Zod·Tailwind·Vitest. Rust는 컨트롤러 두 곳(미리보기 동시 계산 수, `worker_count` 거절 글)과 엔진 테스트 하나. proto·migration은 바뀌지 않는다.

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — C = **R8의 화면** · R1의 「차례로 똑같이」 안내 · R3의 이유 문장과 고치기 단추. 리포트 화면(D)·모니터(E)는 범위 밖.

**시각 기준:** `docs/superpowers/mockups/2026-12-23-mix-run-dialog.html`(탭 8개). 문구·색·간격·칸 폭은 이 파일이 정한다. 아래 「plan이 정한 것」에 적은 것만 다르다. 목업의 `solve`·`raise`·`why`는 화면을 움직이려고 넣은 흉내이므로 옮기지 않는다.

## 사용자 스토리 (US) — spec에서 그대로, C가 맡는 부분

- **US1**: QA가 마감이 가까워지면 구매 요청만 급증하는 서비스를 시험하려고 시점마다 요청별 횟수(또는 전체 RPS와 비율)를 적어 실행하면 — 성공하면 대상 서버에 온 요청이 적은 대로 늘고 줄며, 목록 조회는 그대로인데 구매만 늘어난 것을 본다.
- **US2·US4**: spec 「사용자 스토리 (US)」 블록 그대로(시점 하나를 비율로 적기 · 준비 스텝이 있는 시나리오). brief에는 그 블록을 통째로 붙인다.
- **US3**: QA가 구매 전에 배당률 조회가 꼭 필요한 것처럼 순서가 있는 서비스에서 요청별 숫자만 적으면 — 성공하면 순서를 지키면서 적은 숫자대로 나간 것을 본다. 만들 수 없는 숫자면 실행하기 전에 어느 시점이 왜 안 되는지 본다.

C가 끝나면 QA가 YAML도 API도 없이 화면에서 숫자를 적고 실행할 수 있다.

## Global Constraints

- **요청별이 아닌 실행은 그대로**: 고정·곡선·계단·동시 사용자의 제출 payload가 바이트까지 같다. 예외는 셋뿐이다 — 흐름이 둘 이상인 시나리오의 안내 줄, 데이터셋 안내, 슬롯 권장이 요청별 run도 기준으로 삼는 것.
- **비율·시작 횟수·나갈 양을 화면에서 풀지 않는다.** 서버 답이 없으면 적은 값만 보인다.
- **저장하는 값은 반올림하지 않는다.** 칸에 보이는 글자만 소수 둘째 자리까지. 손대지 않은 설정을 열고 저장하면 `request_mix`가 `JSON.stringify`까지 같다(시나리오가 그대로일 때).
- 상한(엔진과 같은 값): 줄 200 · 시점 100 · 반복 1–1,000 · 전체 2,678,400초 · 값·전체 RPS·한 시점의 합 1,000,000 · 줄 `url` 2,000자 · 시점 이름 100자 · 동시 요청 상한 10,000.
- `flow`·`start` 줄의 값은 초당 시작 횟수다. 보이는 합계·비율·RPS에 넣지 않는다. **상한 1,000,000 검사에만 더한다**(엔진 `plan.rs`의 `point_sum`과 같게: 횟수 방식은 모든 줄의 합, 비율 방식은 전체 RPS + `flow`·`start` 줄).
- **문구는 `ko.ts`의 `mixRun` 묶음**(aria 포함). 낱말: 「흐름」(「갈래」 금지) · 「목표」(「받은」 금지) · 「로그인」·「≈」 금지. 조사는 `josa()`.
- **이름은 끝까지 보인다**: 줄이는 자리는 `truncate` + `title`, 문장 속 이름은 `overflow-wrap: anywhere`. 이름을 늘어놓는 문장은 셋까지 적고 「 외 n개」.
- 색은 토큰으로: `#6366f1`=accent-500 · `#4f46e5`=600 · `#4338ca`=700 · `#3730a3`=800 · `#a5b4fc`=300 · `#c7d2fe`=200 · `#eef2ff`=50. 노란 경고는 기존 amber 짝, 빨간 오류는 기존 `Callout` 오류 짝. 그림의 7색만 상수로 둔다.
- 변명 주석 금지(working-rules §7).
- **코드 편집은 Edit·Write 도구로 한다.** `tdd-guard` 때문에 **테스트 편집이 먼저**다.
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1`). task마다 `cd ui && pnpm lint && pnpm test && pnpm build`가 녹색인 커밋 하나. Rust를 고친 task는 cargo 게이트도(커밋 훅이 돈다, 600000ms). 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.
- 회귀를 막는 테스트는 되돌려 확인한다(고의로 되돌림 → 실패 → 원복 → 통과). 아래에 「되돌려 확인」으로 표시했다.

## 사용자가 정한 것 (2026-12-23)

목업을 보고 「진행해. 불편한 것은 사용해 보면서 고쳐야 할 것 같다. 아직 감이 안 온다」. 목업대로 만들고, 세부는 승인이 아니라 **써 보며 확인할 것**으로 §B (0)에 남긴다.

## spec·목업에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- **횟수표를 화면에서도 센다**(TS). 비율 계산은 서버 한 곳이라는 결정은 그대로다. 두 언어가 어긋나지 않게 같은 JSON 픽스처를 Rust와 TS 테스트가 함께 읽는다.
- **화면이 읽지 못하는 시나리오는 넓히지 않는다**: 엔진은 받지만 화면 모델은 거절하는 모양(`repeat: 0`, 반복 안 반복 — `ui/src/scenario/model.ts`의 `min(1)`과 `LoopBodyStep`)은 아래 「시나리오를 읽지 못했으면」을 따른다. 그래서 목업 탭 6의 「반복 횟수가 0이라 나가지 않습니다」는 지금은 화면에서 닿지 않는다. 문구와 갈래는 모델이 넓어질 때를 위해 두고 단위 테스트로만 확인한다.
- **시나리오를 읽지 못했으면**(파싱 실패, 예약 폼에서 아직 도착 전) 저장된 `request_mix`를 손대지 않고 그대로 보낸다. 편집기 자리에는 「시나리오를 읽지 못해 요청별 목표를 고칠 수 없습니다. 저장된 설정 그대로 실행합니다.」(읽는 중이면 「시나리오를 읽는 중…」). 저장된 설정이 없으면 「요청별」을 고를 수는 있고 실행은 막힌다.
- **열려 있는 동안 시나리오가 다시 읽혀 바뀌면** 지금 초안(잘못 적은 글자까지)을 새 시나리오에 맞추고 같은 알림을 보인다.
- **다시 열기 맞춤 뒤에도 프리셋 이름은 풀리지 않는다**(비교 기준을 맞춘 뒤의 설정으로 잡는다). 무엇이 바뀌었는지는 알림이 말한다. 알림은 고치는 동안에도, 「간단」에서도 남는다.
- **시각 순 정렬은 그 시점의 분·초 칸을 모두 떠날 때** 한다(목업은 값이 바뀔 때마다). 적는 동안 열이 움직이지 않게 한다. 정렬 뒤에도 방금 옮겨 간 칸에 초점이 남는다.
- **빈칸은 0**이다. 전체 RPS와 반복은 빈칸이면 오류다. 시각과 실행 시간은 분·초 가운데 하나만 빈칸이면 0으로 읽고, 둘 다 빈칸이면 오류다. `%`를 붙인 값은 비율 방식의 비율 칸에서만 받는다(횟수 칸의 `30%`는 오류 — 초당 30번으로 읽지 않는다). 0보다 크고 0.005보다 작은 값은 「0」으로 보이지 않게 유효 숫자 둘째 자리까지 보인다(`0.0012`). 음수·글자·상한 초과는 그 칸을 빨갛게 하고 실행을 막는다.
- **미리보기는 입력이 멈춘 뒤 400ms**에 보낸다. 새 답이 올 때까지 앞 답을 보이되 **짜임(시나리오의 횟수표, 초안의 줄 `key`·시점 `key`의 열, 줄 목록, 시점 시각의 열)이 지금 값과 같을 때만**이다. 짜임이 달라진 답은 가리지 않고 **지운다**(나중에 짜임이 다시 같아져도 되살아나지 않는다). 오류가 있는 동안에는 답을 보이지 않는다. 시점 이름은 빈칸으로 바꿔 보낸다 — 이름만 고칠 때는 다시 묻지 않는다. **지금 값의 요청이 실패하면 앞 답을 지운다**(400이든 그 밖이든 옛 숫자를 새 값 옆에 남기지 않는다). 거꾸로 앞 값의 실패 글도 값을 고치는 즉시 지운다. 기다리는 동안(`pending`) 제목 옆에 「계산 중…」을 적고 「「고치면」 값으로 바꾸기」·「적용」은 비활성이다.
- **미리보기 계산은 서버에서 동시에 2개까지**. 화면을 떠난 요청은 차례가 오기 전에 없어진다. run 생성·예약의 계산은 이 제한을 받지 않는다.
- **미리보기가 400이면** 서버의 글을 빨간 상자에 그대로 보인다. 실행 단추는 막지 않는다(누르면 같은 검사가 같은 글로 거절한다). 그 밖의 실패는 목업의 「확인하지 못했습니다」.
- 서버 답이 없을 때 그림은 적은 값으로 그리고 「그림은 적은 값입니다.」를 단다. 「실행 전체」 칸은 「–」, 슬롯 권장은 「계산을 받지 못해 권장값이 없습니다」.
- **적은 합보다 더 많이 나가면 크기를 말한다**(§B150 (3)): 나갈 합이 적은 합의 1.01배를 넘는 시점 가운데 배수가 가장 큰 하나로 「「마감」 시점은 적은 합 100 RPS보다 많은 750 RPS가 나갑니다(7.5배).」를 경고 상자 첫 줄과 붙은 요약 줄에 보인다. 적은 합이 0이면 배수를 뺀다.
- **고친 값의 합이 1,000,000을 넘으면** 단추를 비활성으로 하고 「고친 값의 합이 1,000,000을 넘어 넣을 수 없습니다. 적은 값을 줄이세요.」를 보인다.
- 비율 방식에서 고친 값은 `전체 RPS = total_rps`, `비율 = 고친 횟수 ÷ total_rps × 100`으로 넣는다. `flow`·`start` 줄은 비율로 바꾸지 않고 고친 값 그대로 넣는다.
- **합치기는 `?` 앞이 같은 첫 다른 줄과** 한다. 「나누기」는 주소가 서로 다르면 주소마다, 모두 같으면 스텝마다 나눈다. 나눌 때 값은 지금 답의 흐름별 시작 횟수로 정하고, 답이 없으면 스텝별 횟수 합의 비로 나눈다.
- **처음 값**: 요청 줄의 합이 100 RPS가 되도록 모든 흐름을 초당 같은 횟수로 시작한다. `flow` 줄의 처음 값은 그 횟수다. 요청 줄이 하나도 없으면 적는 방식 선택을 감추고 횟수 방식(`rate`)으로 하며, `flow` 줄이 둘 이상이면 100을 똑같이 나누고 `start` 줄은 100이다.
- **흐름 안내(R1)**는 요청별이 아닌 모든 방식에서, 흐름이 둘 이상일 때 보인다. 「간단」에서도 보이고 「요청별로 바꾸기」를 누르면 「상세」로 바뀐다.
- **데이터셋 안내**는 부하 방식과 무관하게 흐름이 둘 이상이고 `iter_sequential`이 하나라도 있으면 보인다. 「무작위로 바꾸기」는 `iter_sequential`인 것만 바꾼다.
- **슬롯 도우미는 실행 창에만** 있다(다른 방식의 도우미와 같다). 예약 폼에는 상한 칸만 있다. 최근 run이 대상의 멈춤으로 판정된 run이면 그 값을 쓰지 않고 1,000ms로 계산한다. 시나리오 think time을 끄면 think를 0으로 세되, `keep_think`인 조건 반복 안은 센다(실행과 같다).
- **워커 수 도우미는 요청별에서 보이지 않는다**(칸은 있다). 지금 도우미는 고정이 아니면 곡선의 최고값을 받으므로 그대로 두면 화면에 없는 값으로 권한다. 요청별용은 연기한다.
- **꺼진 예약**은 손대지 않은 설정이 검사에 걸려도 저장할 수 있다(저장된 `request_mix` 그대로). 켜면 막는다.
- 부하기가 여러 대인 풀에서도 권장값은 「워커 수」 칸의 값을 더한다. 풀에서 몇 대가 맡을지는 실행 전에 정해지지 않는다 — 「부하기가 여러 대면 넉넉히 잡으세요」가 이 몫이다.

## Review Focus

1. **숫자 칸에 붙여 넣은 `1,200`·`30%`·빈칸**: 조용히 0이나 `NaN`이 나가면 다른 부하가 된다 → Task 2 `cell_text_becomes_the_number_a_person_means`.
2. **주소가 2,000자를 넘는 스텝**: 저장이 400이 되고, 잘라 저장하면 다시 열 때마다 「주소가 바뀌었습니다」가 뜬다 → Task 2 `long_url_is_cut_and_not_reported_as_changed`.
3. **빠르게 고칠 때 늦게 온 옛 답**: 지운 줄의 경고가 다른 줄에 붙거나 옛 숫자로 고친다 → Task 3 `late_answer_never_lands_on_new_rows`, Task 4 `fix_waits_for_a_fresh_answer`.
4. **시각을 고쳐 열 순서가 바뀐 직후 이어서 적기**: 다른 시점의 칸에 숫자가 들어간다 → Task 4 `typing_continues_in_the_same_point_after_sorting`.
5. **요청별 예약을 열어 손대지 않고 저장하거나 끄기**: 목표가 지워지거나(예전 막음의 이유) 어긋난 예약을 끌 수 없다 → Task 7 `untouched_schedule_keeps_its_request_mix`, `broken_schedule_can_be_turned_off`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `crates/engine/tests/fixtures/request_mix_counts.json`(새) · `crates/engine/tests/request_mix_counts_fixture.rs`(새) | 횟수표 공용 픽스처 | 1 |
| `ui/src/components/run/mix/mixTable.ts`(새) | 스텝 → 흐름별 횟수, 셀 수 없는 이유 | 1 |
| `ui/src/components/run/mix/mixAddress.ts`(새) | 주소 비교 열쇠 | 1 |
| `ui/src/components/run/mix/mixDraft.ts`(새) | 초안 타입·처음 값·편집·검사·저장 모양 | 2 |
| `ui/src/components/run/mix/mixReopen.ts`(새) | 시나리오가 바뀐 설정 맞추기와 알림 | 2 |
| `ui/src/components/run/mix/useMixForm.ts`(새) | 두 폼이 함께 쓰는 상태 | 2 |
| `ui/src/api/schemas.ts` · `client.ts` · `hooks.ts` | 미리보기 | 3 |
| `ui/src/components/run/mix/mixPlan.ts`(새) | 답 읽기 — 시간에 따른 값·많은 7개·이유 문장·넘침 | 3 |
| `crates/controller/src/api/request_mix.rs` · `api/runs.rs` | 동시 계산 2개 · 거절 글 | 3 |
| `ui/src/components/run/mix/{RequestMixEditor,MixTargetTable,MixWarning}.tsx`(새) | 표·적는 방식·경고 | 4 |
| `ui/src/components/run/mix/{MixChart,MixFlows,MixSlotHelper}.tsx`(새) · `run/sizing.ts` | 그림·흐름·슬롯 권장 | 5 |
| `ui/src/components/run/{loadModel.ts,LoadModelFields.tsx,RunDialog.tsx,runSummary.ts,openLoopChecks.ts,setupNoticeRules.ts,setupShareView.ts,LoadShapePreview.tsx}` · `ScheduleForm.tsx`(막음 판정만) · `mix/FlowNotices.tsx`(새) | 실행 창에 앉히기 | 6 |
| `ui/src/components/run/ScheduleForm.tsx` | 예약 폼에 앉히기, 막음 제거 | 7 |
| `ui/src/i18n/ko.ts` · `josa.ts` | 문구, 「과/와」 | 2–7 |

---

### Task 1: 횟수표와 주소 비교

**Files:**
- Create: `crates/engine/tests/fixtures/request_mix_counts.json`, `crates/engine/tests/request_mix_counts_fixture.rs`, `ui/src/components/run/mix/mixTable.ts`, `ui/src/components/run/mix/mixAddress.ts`
- Test: `ui/src/components/run/mix/__tests__/mixTable.test.ts`, `ui/src/components/run/mix/__tests__/mixAddress.test.ts`

**Interfaces — Produces:**

```ts
// mixTable.ts — 준비 스텝은 넣지 않는다(본 스텝만).
export type MixStepInfo = {
  id: string; name: string; method: string; url: string;
  counts: number[] | null;                       // 흐름마다. null이면 uncounted가 있다
  uncounted: "if" | "while" | "never" | null;
};
export type MixTable = {
  flows: { name: string | null; needsFlowRow: boolean }[];   // 흐름 나누기가 없으면 이름 null 하나
  needsStartRow: boolean;
  steps: MixStepInfo[];                          // 시나리오 순서, 같은 id는 하나로 합침
};
export function mixTable(scenario: Scenario): MixTable;
export function mixTableKey(t: MixTable): string; // JSON.stringify — 시나리오가 바뀌었는지 보는 데 쓴다

// mixAddress.ts
export type AddressKey = { base: string; full: string };   // base = `?` 앞까지, full = 뒤까지
export function addressKey(method: string, url: string): AddressKey;
```

- [ ] **Step 1: 픽스처와 Rust 테스트** — JSON은 `[{ "name", "ui_parses": true|false, "yaml", "expect": { "flows": [{"name", "needs_flow_row"}], "needs_start_row", "steps": [{"id", "counts"} | {"id", "uncounted": "conditional"|"never"}] } }]`. 사례 11개: 흐름 나누기 없음 · 앞/흐름/뒤 · 3번 반복 안 · 반복 안 반복 · 동시 실행 · `if`의 세 가지 · 조건 반복 안 · `repeat: 0` 안(조건 반복 안의 것과 함께) · 셀 수 있는 요청이 없는 흐름 · 셀 수 있는 요청이 하나도 없음(흐름 나누기 없음) · 같은 id가 두 흐름에(하나는 `if` 안). Rust 테스트 `counts_match_the_shared_fixture`는 `Scenario::from_yaml` → `step_counts`를 사례마다 `expect`와 견준다. 기대값은 spec R3의 규칙으로 손으로 적고, 테스트가 어긋나면 어느 쪽이 틀렸는지 보고한다(엔진 출력을 베끼지 않는다).
- [ ] **Step 2: 실행** — `cargo nextest run -p handicap-engine counts_match_the_shared_fixture` → PASS(엔진은 이미 있다). 되돌려 확인: 픽스처의 3을 2로 바꾸면 실패.
- [ ] **Step 3: 실패 테스트(TS)**
  - `matches_the_engine_fixture`: 같은 파일을 `readFileSync`로 읽어 `parseScenarioDoc` → `mixTable`. `"if"`·`"while"`은 `"conditional"`로 옮겨 견준다. `ui_parses: false`인 사례(`repeat: 0`, 반복 안 반복 둘뿐)는 `parseScenarioDoc`이 거절하는지를 단언한다 — 화면 모델이 넓어지면 이 테스트가 깨져 짝 검사로 옮기게 된다. 사례 수가 11개인지도 단언한다. 화면 모델은 느슨하게 만들지 않는다.
  - `uncounted_reason`: 조건 반복 안의 `if` 안 → `"while"`(바깥 것), `repeat: 0` 안 → `"never"`(이것과 다음은 파서를 거치지 않고 `Scenario` 객체를 직접 만들어 넣는다), `if` 안의 `repeat: 0` 안 → `"never"`, 같은 id가 `if` 안과 밖에 → `null`이 아니라 셀 수 없음(엔진 `Counts::add`와 같은 우선순위: 셀 수 없음 > 횟수 > 나가지 않음).
  - 주소, `full`이 같다: `GET {{base}}/odds` = `GET {{base}}/odds/` · `/bets/{{id}}` = `/bets/{{bet_id}}` · `/s?q={{w}}&type=a` = `/s?type=a&q={{x}}` · `/s?a=1&b=2` = `/s?b=2&a=1` · `/s?q={{w}}` = `/s` · `get`·`GET`.
  - `base`는 같고 `full`은 다르다: `/s?type=horse` · `/s?type=jockey`. 둘 다 다르다: `{{base}}/a` · `{{admin_base}}/a` · `https://a.test/x` · `https://b.test/x` · `/bets/{{id}}` · `/bets/mine` · GET · POST.
  - `question_mark_inside_a_token`: `${HOST:-http://x/?a}/p?b=1`은 `?b=1`에서만 갈린다.
- [ ] **Step 4: 실패 확인** — `cd ui && pnpm test mixTable mixAddress`.
- [ ] **Step 5: 구현** — `addressKey`: ① 토큰(`{{…}}`·`${…}`) 밖의 첫 `?`에서 가르고 첫 `#`부터 버린다 ② 서버 앞부분 = `scheme://…`이면 그다음 `/` 앞까지, 토큰으로 시작하면 첫 `/` 앞까지 글자 그대로 ③ 경로의 토큰은 `{}`로, 끝 `/`는 뗀다 ④ 질의는 `&`로 갈라 값에 토큰이 든 항목을 빼고 정렬한다.
- [ ] **Step 6: 통과 + UI 게이트 + 커밋** — `feat(ui): 요청별 목표의 횟수표와 주소 비교 (request-mix C)`

---

### Task 2: 초안 — 처음 값·편집·검사·다시 열기

**Files:**
- Create: `ui/src/components/run/mix/mixDraft.ts`, `mixReopen.ts`, `useMixForm.ts`
- Modify: `ui/src/i18n/ko.ts`(`mixRun`), `ui/src/i18n/josa.ts`(`"과/와"`)
- Test: `ui/src/components/run/mix/__tests__/{mixDraft,mixReopen,useMixForm}.test.ts`, `ui/src/i18n/__tests__/josa.test.ts`

**Interfaces — Consumes:** Task 1. **Produces:**

```ts
export type MixCell = { text: string; value: number | null };          // null = 잘못 적음
export type MixRowDraft =
  | { key: string; kind: "steps"; steps: { id: string; url: string }[]; isNew?: true }
  | { key: string; kind: "flow"; flow: string; isNew?: true }
  | { key: string; kind: "start" };
export type MixPointDraft = { key: string; name: string; min: string; sec: string; total: MixCell; cells: MixCell[] };
export type MixDraft = {
  entry: "rate" | "share"; rows: MixRowDraft[]; points: MixPointDraft[];
  repeat: string; lengthMin: string; lengthSec: string;
};
export function cellOf(value: number): MixCell;      // text = 소수 둘째 자리까지(아주 작은 값은 유효 숫자 둘), value = 그대로
export function parseCell(text: string, percent: boolean): MixCell;  // 쉼표·빈칸을 떼고 읽는다. percent면 끝의 %도. "" → 0
export function initialMixDraft(t: MixTable): MixDraft;
export function draftFromMix(mix: RequestMix): MixDraft;
export function mixFromDraft(d: MixDraft): RequestMix;                  // mixErrors가 비었을 때만 부른다
export function pointRates(d: MixDraft, i: number): number[];          // 줄마다 초당 횟수. 못 읽는 값은 0
export function pointSum(d: MixDraft, i: number): number;              // 보이는 합 — 요청 줄만
export function pointLoad(d: MixDraft, i: number): number;             // 상한 검사용 — flow·start 줄까지
export function pointLabel(d: Pick<MixDraft, "points">, i: number): string; // 금지 글자를 뺀 이름, 없으면 「시점 n」
export function rowLabel(row: MixRowDraft, t: MixTable): { name: string; url: string | null };
export function totalSeconds(d: MixDraft): number | null;
export type MixError =
  | { kind: "no_steps" } | { kind: "too_many_rows" } | { kind: "all_zero" }
  | { kind: "cell"; point: number; row: number } | { kind: "total"; point: number }
  | { kind: "ratio_zero"; point: number } | { kind: "sum"; point: number }
  | { kind: "time"; point: number } | { kind: "same_time"; a: number; b: number }
  | { kind: "name"; point: number; issue: "long" | "forbidden" }
  | { kind: "repeat" } | { kind: "length" } | { kind: "too_long" };
export function mixErrors(d: MixDraft, t: MixTable): MixError[];
export function mixErrorText(e: MixError, d: MixDraft): string;
export function draftShapeKey(d: MixDraft): string;                    // 줄 key와 시점 key를 놓인 차례대로
// 편집(모두 새 초안을 돌려준다)
export function setEntry(d, entry); export function setCell(d, point, row, text); export function setTotal(d, point, text);
export function setPointName(d, point, name); export function setPointTime(d, point, part: "min" | "sec", text);
export function sortPoints(d); export function addPoint(d); export function removePoint(d, point);
export function mergeRows(d, into, from); export function splitRow(d, row, t, starts: number[][] | null);
export function applyFixed(d, fixed: { point: number; values: number[]; total?: number }[]);
export function mergeTarget(d, row, t): number | null;   // `?` 앞이 같은 첫 다른 줄
// mixReopen.ts
export function reopenMix(d: MixDraft, t: MixTable): { draft: MixDraft; notices: string[] };
// useMixForm.ts
export type MixForm = {
  state: "ready" | "no_scenario" | "loading";
  draft: MixDraft | null; table: MixTable | null; notices: string[]; errors: MixError[];
  touched: boolean; config: RequestMix | null;   // 보낼 값. null이면 실행할 수 없다
  edit: (f: (d: MixDraft) => MixDraft) => void;
  reset: (saved: RequestMix | null) => void;     // 프리셋 불러오기·시나리오 바꾸기
};
export function useMixForm(scenario: Scenario | null, saved: RequestMix | null, loading?: boolean): MixForm;
```

- [ ] **Step 1: 실패 테스트 — 초안**
  - `initial_draft_runs_flows_equally`: 목업 「경마」(흐름 넷, 배당률이 두 흐름) → `share`, 시점 1개, 전체 100, 비율 `20/40/20/20`, 실행 시간 10분. 셀 수 없는 흐름 하나를 더하면 그 `flow` 줄은 20. 시나리오에 스텝 하나뿐이면 비율 100. 요청 줄이 없고 `flow` 줄 둘이면 `rate`, 50과 50. `start` 줄은 100.
  - `untouched_config_round_trips`: 픽스처 `RATE_MIX`·`SHARE_MIX`·`START_MIX`와 값 `33.333333333333336`이 든 것 → `JSON.stringify(mixFromDraft(draftFromMix(m))) === JSON.stringify(m)`. 화면 글자는 `33.33`, `0.0012`는 `0.0012`.
  - `cell_text_becomes_the_number_a_person_means`: `"1,200"` → 1200 · `"30%"` → 비율 칸 30, 횟수 칸 null · `" 7 "` → 7 · `""` → 0 · `".5"` → 0.5 · `"-1"`·`"abc"`·`"1e999"`·`"1000001"` → null.
  - 검사: 위 `MixError` 종류마다 하나. `same_time`의 글은 「「마감 1분 전」과 「마감」의 시각이 둘 다 10분입니다. 하나를 바꾸세요.」, `all_zero`는 목업 글이고 모든 시점의 `pointRates`가 `flow`·`start` 줄까지 0일 때다(비율은 있는데 전체 RPS가 모두 0인 경우 포함), 200줄은 통과·201줄은 「요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.」. `share`에서 전체 0이고 비율도 0인 시점은 오류가 아니다. 합이 정확히 1,000,000은 통과, 요청 줄 999,999 + `flow` 줄 2는 `sum` 오류(두 방식 모두). 모두 2,678,400초는 통과.
  - 편집: 비율 ↔ 횟수 전환 뒤 `pointRates`가 같다(1e-9 이내), `flow` 줄은 그대로. 전체가 0인 시점을 횟수 방식에서 비율로 바꿔도 `NaN`이 없다. 시점 추가는 마지막을 복사(시점 1개였으면 시각 = 실행 시간, 아니면 +60초, 이름 빈칸). 하나만 남기면 시각 0·실행 시간은 지운 뒤에도 앞 모양의 길이. 합치기는 더하고 나누기는 `starts`로 나눠 합이 그대로다. `starts`가 없으면 스텝별 횟수 합의 비. 같은 줄을 합쳤다 나누면 스텝이 하나도 빠지지 않는다.
  - `applyFixed`: `share`에서 전체 RPS와 비율(%)이 함께 바뀌고 `pointRates`가 고친 값과 같다(상대 1e-12). `flow` 줄이 든 설정으로 하고, 그 줄은 고친 값 그대로다.
- [ ] **Step 2: 실패 테스트 — 다시 열기**(spec R8의 표 한 줄마다 하나 + 아래)
  - 문구는 목업 탭 5와 글자까지 같게: 「「환불 신청」이 새로 생겼습니다. 목표 0으로 넣었습니다.」 · 「「경주 목록」의 주소가 바뀌었습니다: GET {{base}}/races → GET {{base}}/v2/races. 목표는 그대로 두었습니다.」 · 「「공지」가 시나리오에서 없어져 뺐습니다. 목표는 초당 10번이었습니다.」(시점마다 다르면 「목표는 최고 초당 10번이었습니다.」, `share`여도 초당 횟수로).
  - 없어진 스텝은 이름을 모르므로 저장된 `url`로 부른다(「「GET {{base}}/notices」가 …」). `if`·조건 반복 안으로 옮긴 스텝은 이름을 알므로 이름으로, 글은 「조건에 따라 나가는 횟수가 달라져 뺐습니다」.
  - 합친 줄에서 한 스텝만 `?` 앞이 달라짐 → 그 스텝만 떼어 0인 새 줄 + 알림. 뒤만 달라짐 → 그대로 두고 주소 알림. 새 스텝이 같은 주소의 줄에 들어가면 「「X」을 같은 주소의 「Y」 줄에 넣었습니다.」
  - `long_url_is_cut_and_not_reported_as_changed`: 주소 2,500자 → 저장되는 `url`은 메서드를 넣어 2,000자(글자 = 코드 포인트), 다시 열어도 알림 없음. 저장된 `url`이 `{{base}}/races`(메서드 없음)여도 주소가 같으면 알림이 없고 저장하면 그 글자 그대로다.
  - `share`인데 요청 줄이 모두 빠지면 `rate`가 된다. 아무것도 안 바뀌면 알림 0개이고 초안이 `draftFromMix`와 같다.
- [ ] **Step 3: 실패 테스트 — 훅**: 시나리오가 `null` → 도착하면 맞춤이 한 번 일어난다(effect 없이 렌더에서 도출). 도착 전 `config`는 저장된 값 그대로. 고친 뒤 시나리오가 바뀌면 초안의 잘못 적은 글자(`"abc"`)가 남고 새 줄이 생긴다. `reset(null)` → 처음 값. `edit` 뒤에도 `notices`가 남고 `reset` 뒤에는 없다.
- [ ] **Step 4: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test mixDraft mixReopen useMixForm josa`. 훅 상태는 `{ saved, draft: MixDraft | null, tableKey }` 하나. 화면에 보일 초안 = 고친 초안이 있고 `tableKey`가 같으면 그것, 아니면 `reopenMix(고친 초안 ?? draftFromMix(saved), 표)`를 `useMemo`로. 새로 쓰는 `url`은 지금 시나리오의 `메서드 + 빈칸 + 주소`를 2,000 코드 포인트로 자른 것이고 비교도 자른 것끼리 한다. 저장된 `url`이 `대문자 메서드 + 빈칸`으로 시작하지 않으면(API로 만든 설정) 메서드를 빼고 주소끼리만 견준다. **바뀌지 않은 스텝은 저장된 `url` 글자를 그대로 둔다** — 새로 넣거나 주소가 바뀐 스텝만 지금 주소로 쓴다(왕복이 바이트까지 같게).
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 요청별 목표 초안과 다시 열기 맞추기 (request-mix C)`

---

### Task 3: 미리보기 부르기와 답 읽기

**Files:**
- Modify: `ui/src/api/schemas.ts`, `ui/src/api/client.ts`, `ui/src/api/hooks.ts`, `ui/src/i18n/ko.ts`, `crates/controller/src/api/request_mix.rs`, `crates/controller/src/api/runs.rs`(`worker_count` 거절 글)
- Create: `ui/src/components/run/mix/mixPlan.ts`
- Test: `ui/src/api/__tests__/requestMixPreview.test.tsx`, `ui/src/components/run/mix/__tests__/mixPlan.test.ts`, `crates/controller/src/api/request_mix.rs`(인라인), `crates/controller/src/api/runs.rs`(기존 `worker_count_validation`)

**Interfaces — Consumes:** `MixDraft`·`MixTable`(Task 1·2). **Produces:**

```ts
// schemas.ts — 서버는 없는 선택 키를 생략한다(.optional()). kind는 discriminatedUnion.
export const MixPreviewSchema; export type MixPreview; export type MixPreviewPoint; export type MixReason;
// client.ts
api.previewRequestMix(scenarioId: string, mix: RequestMix, signal?: AbortSignal): Promise<MixPreview>;
// hooks.ts — mix가 null이면(오류가 있거나 요청별이 아님) 부르지 않는다.
// shapeKey = draftShapeKey(초안), scenarioKey = mixTableKey(표)
export type MixPreviewState = {
  plan: NonNullable<MixPreview["plan"]> | null;   // 줄·시점 짜임이 지금과 같은 가장 최근 답
  fresh: boolean;                                   // plan이 지금 값의 답인가
  pending: boolean;                                 // 멈추기를 기다리는 400ms도 포함
  failure: { kind: "rejected"; text: string } | { kind: "unknown" } | null;
  retry: () => void;
};
export function useRequestMixPreview(scenarioId: string | undefined, mix: RequestMix | null, shapeKey: string, scenarioKey: string): MixPreviewState;
// mixPlan.ts
export type MixSeries = { t: number; v: number[] }[];
export function mixSeries(d: MixDraft, perPoint: number[][]): MixSeries;    // 한 번의 모양만(반복은 펴지 않는다)
export function valuesAt(s: MixSeries, t: number): number[];                // t = 한 번 안의 초
export function repeatAt(d: MixDraft, t: number): { round: number; inside: number };
export function shownRows(rows: number[], expected: number[]): number[];     // 7개까지. 요청 줄 번호 순
export function badCells(p: MixPreviewPoint): boolean[];                     // problem이 있는 시점에서만
export function reasonLines(plan, d: MixDraft, t: MixTable): string[];       // 시점을 합쳐 겹치는 문장은 한 번
export function overshoot(plan, d: MixDraft): { point: number; written: number; actual: number } | null;
export function fixable(plan, d: MixDraft): boolean;                         // 고친 값의 pointLoad가 상한 안인가
```

- [ ] **Step 1: 실패 테스트 — Rust**
  - `previews_run_two_at_a_time`: 계산 자리를 감싼 함수 `limited(work)`에 막혀 있는 일 셋을 넣으면 둘만 시작하고, 하나가 끝나면 셋째가 시작한다.
  - `dropped_request_keeps_its_place_until_done`: 도는 중인 `limited`의 future를 버려도 그 일이 끝날 때까지 자리가 비지 않는다. 기다리던 future를 버리면 그 일은 시작하지 않는다.
  - `worker_count_validation`에 closed + `worker_count: 2`의 글이 「요청별」을 말하는지 더한다.
- [ ] **Step 2: 구현 — Rust** — `static PREVIEWS: Semaphore = Semaphore::const_new(2)`. 허가를 얻은 뒤 `compute`에 넘기는 클로저 안으로 옮긴다(핸들러가 버려져도 계산이 끝날 때 풀린다). `limited`는 테스트가 자기 세마포어를 넘길 수 있게 `&'static Semaphore`를 받는다. `validate`는 그대로 둔다. 거절 글: 「worker_count는 도착률 방식(고정·곡선·계단·요청별) 전용입니다 — closed-loop은 vus로 워커 수가 정해집니다」. 실행: `cargo nextest run -p handicap-controller request_mix worker_count_validation`.
- [ ] **Step 3: 실패 테스트 — 훅**(가짜 타이머, 실제 `client.ts`, `fetch`는 URL로 가른다)
  - 400ms 안에 세 번 바꾸면 요청 한 번. 요청 본문은 `{"request_mix": …}`.
  - `late_answer_never_lands_on_new_rows`: 첫 요청의 답을 붙잡은 채 줄을 하나 빼고, 옛 답을 늦게 풀면 `plan`은 `null`이다. 시점 둘의 시각을 맞바꿔 정렬된 직후, 시점 하나를 지우고 다른 시각으로 하나를 더한 직후에도(400ms가 지나기 전에) `plan`은 `null`이다. 값만 바꾼 경우는 옛 `plan`이 남고 `fresh: false`, 새 답이 오면 `true`. 이름만 바꾸면 요청 0번. **되돌려 확인**: `shapeKey`를 빼면 맞바꾼 사례가 실패하고, 시각의 열을 빼면 한 시점의 시각만 고친 사례가 실패한다(차례가 그대로여도 `plan`은 `null` — 이 사례도 넣는다).
  - 400 → `rejected`와 서버 글, 500·네트워크 오류 → `unknown`, `retry()`가 다시 부른다. 성공 → 값 변경 → 500이면 `plan`은 `null`이고 `pending`은 거짓. 400 → 값 변경 직후(새 답이 오기 전) `failure`는 `null`이고 `pending`은 참. `scenarioKey`가 바뀌면 같은 값이어도 다시 부르고, 그 직후 `plan`은 `null`이다. 창을 닫았다 열면 저장된 옛 답을 쓰지 않는다.
  - 서버 답의 실물 하나를 파싱한다: `crates/controller/tests/request_mix_api_test.rs`가 단언하는 모양 그대로 `pair`·`tied`·`fixed.total_rps` 있음/없음.
- [ ] **Step 4: 실패 테스트 — `mixPlan`**
  - 시점 1개(길이 600, 반복 2)·첫 시점이 0보다 뒤·시점 3개의 꺾은선. `valuesAt`의 경계와 끝. `repeatAt`: 반복 3의 경계 시각은 다음 반복의 0초, 맨 끝은 마지막 반복의 끝.
  - `shownRows`: 8줄 → 예상 건수가 큰 7줄, 같은 건수면 앞줄. 7줄 이하면 전부.
  - `badCells`: 차이가 전체의 1e-6배 이하면 아님, 0.05 이상이면 맞음, 0.04인데 목표의 2%면 맞음. `problem`이 없는 시점은 모두 아님.
  - 문장: 짝 `per: [1,1]` 「구매하기를 1번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.」, `[2,1]` 「2번 보낼 때마다 … 1번」, `row`가 `flow` 줄이면 「「대기열 확인」 흐름을 1번 시작할 때마다 …」, `start` 줄이면 「시나리오를 1번 시작할 때마다 …」. 묶인 이유는 목업 탭 8의 글, `more` 둘 이상이면 「… 가운데 하나 이상이」, 이름 넷이면 셋 + 「 외 1개」. 두 시점이 같은 짝이면 문장 하나.
  - `overshoot`: 100 → 750이면 그 시점, 1.01배 이하면 `null`, 적은 합 0이고 나갈 합이 있으면 그 시점.
- [ ] **Step 5: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test requestMixPreview mixPlan`. 훅은 늦춘 값을 `queryKey`에 넣는 React Query(`retry: false`, `gcTime: 0`, `staleTime: Infinity`, 포커스 재요청 없음, `signal` 전달). 짜임 = `scenarioKey` + `shapeKey` + 줄 목록 + `at_seconds`의 열이고, 답을 만든 요청의 것과 **이번 렌더의 `mix`**의 것을 견준다(늦춘 값과 견주지 않는다). 앞 답은 `placeholderData`가 아니라 훅이 `{ 요청, 답 }`으로 들고 있는다.
- [ ] **Step 6: 게이트(UI + cargo) + 커밋** — `feat: 요청별 목표 미리보기를 화면에서 부르고 계산 수를 묶음 (request-mix C)`

---

### Task 4: 편집기 — 표·적는 방식·경고

**Files:**
- Create: `ui/src/components/run/mix/RequestMixEditor.tsx`, `MixTargetTable.tsx`(Task 1의 `mixTable.ts`와 대소문자만 다른 이름은 macOS에서 import가 엇갈린다), `MixWarning.tsx`
- Modify: `ui/src/i18n/ko.ts`
- Test: `ui/src/components/run/mix/__tests__/{RequestMixEditor,MixTargetTable,MixWarning}.test.tsx`

**Interfaces — Consumes:** `MixForm`(Task 2), `MixPreviewState`·`mixPlan.ts`(Task 3). **Produces:** `RequestMixEditor({ form, preview, chart, children })` — `chart`는 「초당 요청 수」 상자 자리(Task 5가 채운다), `children`은 표 상자 아래(흐름 목록). 이 task에서는 어느 화면에도 붙이지 않고 테스트에서만 그린다.

- [ ] **Step 1: 실패 테스트 — 표**
  - 목업 탭 2의 숫자로 그리면: 머리에 시점 이름·분·초, 칸 아래 `%`, 합계 「… RPS」, 끝 열 「실행 전체」가 서버의 `expected_requests`(반올림, 「건」), `flow` 줄은 「요청 수를 셀 수 없는 흐름」 묶음 아래에서 「번 시작」. 시점 1개면 「처음부터 끝까지」이고 지우기 단추가 없다.
  - 비율 방식: 맨 위 「전체 RPS」 줄, 칸 아래 「초당 n번」, 합이 120이면 「120 → 100%로 맞춤」. 요청 줄이 없으면 적는 방식 선택이 없다.
  - 칸 이름표 「배당률 조회 마감」처럼 줄과 시점이 함께 읽힌다. 잘못 적은 칸은 `aria-invalid`와 빨간 테두리.
  - 시점 100개면 「+ 시점 추가」가 비활성이고 이유가 보인다. 추가하면 새 시점의 이름 칸에, 지우면 옆 시점의 지우기 단추(하나 남으면 「+ 시점 추가」)에 초점이 간다.
  - `typing_continues_in_the_same_point_after_sorting`: 첫 시점의 분을 20으로 바꾸고 둘째 시점의 이름 칸을 누르면 열이 바뀐 뒤에도 그 칸에 초점이 있고 이어 적은 글이 그 시점에 들어간다. 분 → 초로 옮길 때는 정렬하지 않는다. **되돌려 확인**: 열의 `key`를 자리 번호로 바꾸면 실패(구현 때 바로잡음 — 정렬 때의 초점은 React 18이 되돌리므로 따로 되돌리는 코드가 없다).
  - 합치기·나누기 단추, 「새로 생긴 요청」, 합친 줄의 이름 칸 `title`에 모든 스텝 이름과 주소.
- [ ] **Step 2: 실패 테스트 — 경고와 안내**
  - 목업 탭 3의 숫자에 서버 답을 넣으면 제목·이유·표(8줄까지, 넘으면 「외 n줄」)·단추·마지막 줄이 목업과 같다. 만들 수 없는 칸은 노란 테두리와 「나갈 양 초당 n번」.
  - `fix_waits_for_a_fresh_answer`: `fresh: false`면 단추가 비활성이고, `pending`이면 「계산 중…」. 새 답이 오면 켜지고, 누르면 그 값이 칸에 들어간다. 문제가 있는 시점만 바뀐다.
  - 고친 합이 상한을 넘으면 비활성 + 이유. 넘침 문장(100 → 750, 7.5배). `rejected`는 빨간 상자에 서버 글, `unknown`은 노란 상자와 「다시 확인」.
  - 오류(`mixErrorText`)는 빨간 상자에 셋까지 + 「 외 n개」. 다시 열기 알림은 목록으로, 8개를 넘으면 높이를 묶고 `tabIndex={0}`으로 스크롤.
  - 목표를 적을 수 없는 요청 목록: 제목의 개수, 이유 셋(목업 탭 6).
- [ ] **Step 3: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test RequestMixEditor MixTargetTable MixWarning`. 열과 줄의 React `key`는 초안의 `key`. 정렬은 분·초 칸의 `blur`에서 `relatedTarget`이 같은 시점의 짝 칸이 아닐 때만, 초점은 `useLayoutEffect`에서 정렬 앞의 `document.activeElement`로 되돌린다. 서버 답이 바뀔 때 표의 칸이 다시 만들어지지 않게 `MixTargetTable`의 줄은 `memo`(200줄 × 100시점). 색 7개와 「그 밖」 색은 `mixPlan.ts`에 상수로.
- [ ] **Step 4: 큰 표를 브라우저에서 잰다** — 커밋하지 않는 임시 진입 파일로 200줄 × 100시점을 `pnpm dev`에 띄워 처음 그리는 시간과 한 글자 적을 때의 시간을 잰다. 처음 1초 또는 한 글자 200ms를 넘으면 보이는 열과 줄만 그리게 고친다(머리·첫 열 고정과 초점은 그대로). 잰 값을 보고하고 임시 파일을 지운다.
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 요청별 목표를 적는 표와 경고 (request-mix C)`

---

### Task 5: 그림·흐름 목록·슬롯 권장

**Files:**
- Create: `ui/src/components/run/mix/MixChart.tsx`, `MixFlows.tsx`, `MixSlotHelper.tsx`
- Modify: `ui/src/components/run/sizing.ts`(`iterationHoldMs`·`pickLatestOpenRun`), `ui/src/components/run/mix/mixPlan.ts`(`thinned`), `ui/src/i18n/ko.ts`
- Test: `ui/src/components/run/mix/__tests__/{MixChart,MixFlows,MixSlotHelper}.test.tsx`, `mix/__tests__/mixPlan.test.ts`(`thinned`), `ui/src/components/run/__tests__/sizing.test.ts`

**Interfaces — Produces:**

```ts
// sizing.ts — 넷째 인자까지는 그대로. 다섯째를 안 주면 지금과 같은 값이다.
export function iterationHoldMs(steps, perStepP50, fallbackMs, defaultThink?, think?: "mean" | "max" | "none"): number;
// "none"은 keep_think인 조건 반복 안에서만 최댓값으로 센다(실행 때 그 안의 think가 남는다).
export function recommendMixSlots(starts: number[][], holdMs: number[], workers: number): { slots: number; point: number } | null;
// mixPlan.ts에 더함 — 반복을 펴면서 가로 칸마다 합이 가장 큰 점과 가장 작은 점만 남긴다
export function thinned(s: MixSeries, repeat: number, columns: number, sum: (v: number[]) => number): MixSeries;
// MixSlotHelper.tsx
export function useMixSlots(args: { scenarioId; scenario; plan; workers: number; applyThink: boolean }): MixSlots;
export type MixSlots = { need: { slots: number; point: number } | null; perStep: Map<string, number>; source: "run" | "default"; setMs: (stepId: string, text: string) => void };
export function MixSlotHelper(props: { slots: MixSlots; draft: MixDraft; table: MixTable; fresh: boolean; onApply: (n: number) => void });
```

- [ ] **Step 1: 실패 테스트 — sizing**
  - 기존 `iterationHoldMs` 테스트는 한 글자도 바꾸지 않고 통과한다. `"max"`: think 1–3초면 3초, 동시 실행 안에는 기본 think를 넣지 않는다. `"none"`: 일반 스텝 0, `keep_think` 조건 반복 안은 3초.
  - `recommendMixSlots`: 시작 `[[10, 5], [40, 30]]`, 시간 `[1000, 2000]`, 부하기 2 → `{ slots: 102, point: 1 }`. 끝자리 오차로 1이 더해지지 않게 `0.1 × 10,000ms × 10` 꼴 하나.
  - `pickLatestOpenRun`이 요청별 run도 고른다(더 새것이면 그것). `sizing.test.ts`의 「target_rps/stages만 본다」 주석을 사실대로 고친다.
- [ ] **Step 2: 실패 테스트 — 그림**: `thinned` — 100점 × 1,000번 반복에서 합이 가장 큰 점과 가장 작은 점이 남고, 맨 앞과 맨 끝 점이 남고, 화면 폭보다 성기면 점이 하나도 빠지지 않는다. 그림 — 층의 순서와 색이 요청에 고정(양이 바뀌어도 7줄 이하면 그대로), 8줄이면 「그 밖 1개」, 9줄이면 「그 밖 2개」. 점선은 적은 합과 나갈 합이 0.5보다 크게 다를 때만. 슬라이더를 옮기면 「2번째 반복 · 5분」·「전체 n RPS」·범례 숫자가 `valuesAt`과 같다. 슬라이더의 `aria-valuetext`가 그 글이다. 서버 답이 없으면 「그림은 적은 값입니다.」. 시점 1개면 오른쪽이 실행 시간 칸, 둘 이상이면 반복 칸과 전체 길이. 시점 이름의 방향 제어 문자는 그림에 나오지 않는다.
- [ ] **Step 3: 실패 테스트 — 흐름과 슬롯**: 흐름 목록은 접혀 있고, 펴면 카드마다 「이때 초당 n번 시작」(슬라이더 시각)과 「× 3」. 권장은 흐름마다 `앞 + 흐름 + 뒤`의 시간으로 센다(준비 스텝은 빼고). 응답 시간을 고치면 바로 바뀐다. 10,000을 넘으면 「적용」 대신 목업의 글. `fresh: false`면 「적용」 비활성. 최근 run이 멈춤 판정이면 `source: "default"`. 응답 시간 0ms로 기록된 스텝은 1ms로 센다.
- [ ] **Step 4: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test sizing mixPlan MixChart MixFlows MixSlotHelper`. 그림은 목업의 SVG 식(1040×270)을 옮긴다. 반복은 그릴 때만 편다(줄 값 배열은 반복끼리 함께 쓴다). 반복 경계에서는 한 시각에 점이 둘이다(마지막 값 → 첫 값). 점은 최대 100 × 1,000 = 100,000개이므로 화면 폭보다 촘촘하면 **가로 1픽셀마다 가장 큰 합과 가장 작은 합의 점만** 남긴다(높이가 줄지 않게). 슬라이더 이동은 층을 다시 만들지 않는다(`useMemo`).
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 요청별 목표의 그림·흐름·슬롯 권장 (request-mix C)`

---

### Task 6: 실행 창에 앉히기

**Files:**
- Modify: `ui/src/components/run/loadModel.ts`, `LoadModelFields.tsx`, `RunDialog.tsx`, `runSummary.ts`, `openLoopChecks.ts`, `setupNoticeRules.ts`, `setupShareView.ts`, `LoadShapePreview.tsx`, `ui/src/i18n/ko.ts`, `ScheduleForm.tsx`(막음을 자기 판정으로 옮기고 타입만 맞춤)
- Create: `ui/src/components/run/mix/FlowNotices.tsx`(흐름 안내 · 데이터셋 안내)
- Test: `ui/src/components/run/__tests__/{RunDialog.requestMix,LoadModelFields}.test.tsx`, `loadModel.requestMix.test.ts`, `runSummary.test.ts`, `openLoopChecks.test.ts`, `LoadShapePreview.test.tsx`(기존 파일에 `kind: "line"`: 점 하나 · 모두 0 · 보통)

**Interfaces — Produces:** `LoadModelState.rateMode`에 `"mix"`, `LoadModelState.requestMix: RequestMix | null`, `LoadModelErrors.mixInvalid: boolean`. `runSummary(s: LoadModelState, mix?: { preview: MixPreviewState; slots?: MixSlots }): … & { notes: string[] }`(둘째 인자가 없거나 답이 없으면 적은 값으로, `notes` = 노란 줄들). `LoadShapePreview`에 `kind: "line"`과 `points: { t: number; y: number }[]`(요청별에서 바닥 줄의 작은 꺾은선 — Task 5의 `thinned`를 폭 56으로). `LoadModelFields`에 optional `mix?: { form: MixForm; preview: MixPreviewState; slots?: MixSlots }`(없으면 「요청별」이 나오지 않는다). `formLoadMode`의 `blocked`는 Task 7에서 지운다 — 이 task에서는 `mix`를 그대로 돌려주고 `blocked: false`다. `ScheduleForm`은 이 task에서 `mixBlocked`를 `deriveLoadMode(init).rateMode === "mix"`로 바꿔 막음을 유지한다 — **`ScheduleForm.requestMix.test.tsx`를 고치지 않고 녹색**인 것이 이 task의 통과 조건이다(사이 커밋에서 설정이 지워지지 않는다). 그 테스트는 `alert`가 하나일 때만 통과하므로 예약 폼에 `role="alert"` 글을 더하지 않는다. `rateMode`가 `"mix"`인데 `mix` prop이 없으면 `LoadModelFields`는 상한 칸까지만 그리고 고정·곡선·계단 칸을 그리지 않는다(지금 구조는 마지막 `else`인 곡선으로 떨어진다).

- [ ] **Step 1: 실패 테스트 — 순수 함수**
  - `buildLoadProfile` 요청별 = `{ vus: 0, duration_seconds: 0, ramp_up_seconds: 0, max_in_flight, request_mix, (worker_count) }`. `target_rps`·`stages`·`stair`·`steady`·`think_time` 키가 없다. 나머지 네 방식은 `request_mix` 키가 없다(기존 불변식 테스트에 한 줄씩). `requestMix`가 `null`(오류)이면 같은 모양에서 `request_mix` 키만 빠지고 던지지 않는다 — 프리셋 비교가 매 렌더 부른다. 이때 `mixInvalid`가 참이라 실행·저장이 막힌다.
  - `runSummary`: 「요청별 · 최고 870 RPS · 22분」과 아랫줄 「요청 모두 401,400건 · 동시 요청 상한 200」. 최고는 나갈 합, 답이 없으면 적은 합. 만들 수 없는 시점 수·넘침·권장보다 작은 상한이 경고 줄로. 오류가 있으면 「요청별 목표를 확인하세요」.
  - `openLoopWarnings`는 요청별에서 빈 배열. `loadFieldsForNotices`·`setupShareView`는 요청별에서 동시 요청 상한을 쓴다.
- [ ] **Step 2: 실패 테스트 — 실행 창**(지금의 「막음」 단언 넷을 아래로 바꾼다)
  - 「도착률」 → 「요청별」 → 값을 적고 실행 → `POST /api/runs` 본문의 `profile`이 `toEqual`로 정확히 같다. 처음 값 그대로 눌러도 된다. 시나리오에 think가 있으면 체크박스가 보이고 `apply_scenario_think_time`이 지금 규칙대로 실린다.
  - 요청별 프리셋을 불러오면 「상세」로 열리고, 손대지 않고 실행하면 `request_mix`가 저장된 것과 같다. 다시 실행도 같다. 시나리오가 바뀐 프리셋이면 알림이 보이고 프리셋 이름은 그대로, 값을 고치면 풀린다. 다른 프리셋(고정)을 불러오면 요청별 초안이 비워지고, 다시 「요청별」을 고르면 처음 값이다.
  - 「간단」으로 바꾸면 카드(「요청별 목표가 설정되어 있습니다」 + 한 줄 + 안내)가 보이고 실행 본문은 그대로다. 「N개 적용됨」에 1로 센다. 시나리오가 바뀌었다면 알림도 보인다.
  - 「동시 사용자」를 고르면 방식이 「고정」이 되고(계단과 같은 규칙), 다시 「요청별」을 고르면 적던 값이 남아 있다.
  - 오류가 있으면 실행·프리셋 저장이 비활성이고 이유가 막힘 목록에 있다. 미리보기 실패(500)에서는 실행할 수 있다.
  - 요청별에서 워커 수를 펼치면 「워커 수 도우미」가 없다(곡선 칸에 값을 적어 둔 뒤 바꿔도). 고정으로 돌아가면 있다.
  - 풀 용량 부족 409 → 「줄여 진행」 본문이 `max_in_flight`만 다르다.
  - 시나리오를 못 읽으면 저장된 설정 그대로 실행된다.
  - 흐름 안내: 고정·곡선·계단·동시 사용자·「간단」에서 보이고, 흐름 하나이거나 요청별이면 없다. 「요청별로 바꾸기」를 누르면 「상세」·도착률·요청별이 되고 초점이 「요청별」 라디오에 간다.
  - 데이터셋 안내: `iter_sequential`이면 보이고, 「무작위로 바꾸기」 뒤 그 바인딩만 `iter_random`이며 다른 바인딩·매핑이 그대로다. 초점은 데이터셋 절의 첫 단추. **「간단」에서 눌러 「상세」로 바꾼 뒤 실행해도** 본문이 `iter_random`이고 화면의 정책 칸도 그렇다. 되돌려 확인: `setSeedBindings`를 빼면 실패.
- [ ] **Step 3: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test RunDialog LoadModelFields loadModel runSummary openLoopChecks setupNotice setupShare`. 미리보기 훅은 요청별을 고른 동안에만 부른다(다른 방식에서 요청 0번 — 테스트로). 요청별에서 자리는 목업 순서: 알림 → 그림 → 표 → 흐름 → 상한과 도우미 나란히 → 준비 줄 → 워커 수. 「무작위로 바꾸기」는 프리셋 불러오기처럼 `setBindings`·`setSeedBindings`·`setPanelKey`를 함께 한다. 막힌 창의 `mixBlocked`와 그 분기를 `RunDialog`에서 모두 지운다. 확인: `grep -c "mixBlocked" ui/src/components/run/RunDialog.tsx` → 0.
- [ ] **Step 4: 목업 대조** — 실제 컨트롤러와 함께 탭 1–8의 상태를 1440·1280·390px로 띄워 목업과 나란히 견준다: 칸 폭(222·140·88), 시점 5개에서 가로 스크롤 없음, 시점 12개에서 머리와 첫 열 고정, 글자 겹침 0. 다른 점은 고치거나 「plan이 정한 것」에 더한다.
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 실행 창에서 요청별 목표를 적고 실행 (request-mix C)`

---

### Task 7: 예약 폼에 앉히기

**Files:**
- Modify: `ui/src/components/run/ScheduleForm.tsx`, `loadModel.ts`(`formLoadMode`를 지우고 부르는 곳을 `deriveLoadMode`로), `ui/src/i18n/ko.ts`(`requestMixBlocked` 삭제), `ui/src/components/run/CLAUDE.md`(「폼을 채울 때는 … `formLoadMode`」 줄)
- Test: `ui/src/components/run/__tests__/ScheduleForm.requestMix.test.tsx`, `loadModel.requestMix.test.ts`, `loadModel.test.ts`

**Interfaces — Consumes:** Task 6의 `LoadModelFields.mix`(`slots` 없이), `FlowNotices`.

- [ ] **Step 1: 실패 테스트**
  - `untouched_schedule_keeps_its_request_mix`: 요청별 예약을 열어 이름만 바꾸고 저장 → `profile.request_mix`가 바이트까지 같다. 시나리오가 도착하기 전에 저장해도 같다. **되돌려 확인**: `buildLoadProfile`의 요청별 갈래를 고정으로 떨어뜨리면 실패.
  - `broken_schedule_can_be_turned_off`: 시점 이름에 제어 문자가 든 꺼진 예약을 열어 저장 → 저장된 값 그대로. 켜면 저장이 막히고 이유가 보인다. 켜진 예약을 끄는 것도 된다.
  - 새 예약에서 「요청별」(native 라디오)을 골라 저장. 시나리오를 바꾸면 초안이 새 시나리오의 처음 값이 되고 알림이 없다. 슬롯 도우미는 없다. 흐름 안내·데이터셋 안내가 보이고 단추가 듣는다(「무작위로 바꾸기」 뒤 저장 본문이 `iter_random`, 화면의 정책 칸도 바뀜).
- [ ] **Step 2: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test ScheduleForm loadModel`. 확인: `grep -rn "requestMixBlocked\|formLoadMode\|mixBlocked" ui/src` → 0줄.
- [ ] **Step 3: UI 게이트(인자 없는 전체) + 커밋** — `feat(ui): 예약에서 요청별 목표를 적고 고치기 (request-mix C)`

---

### Task 8: 라이브 검증과 기록

production 코드가 바뀌면 그 고침은 테스트와 함께 앞 task의 방식으로 따로 커밋한다.

- [ ] **Step 1: 준비** — 워크트리에서 `cargo build -p handicap-worker -p handicap-controller`와 `just ui-build`. 컨트롤러는 이 워크트리 바이너리와 새 DB로, 응답기는 받은 요청과 시각을 기록하는 것으로(`/live-verify`). 포트는 소유자를 먼저 본다.
- [ ] **Step 2: 시나리오별 확인** — 적은 값·미리보기의 「실행 전체」·응답기가 센 수 셋을 견준다.

| # | 절차 | 통과 신호 |
|---|---|---|
| L1 (US1) | 목업 탭 2의 모양을 시간만 줄여(마감 60초, 반복 2) 횟수 방식으로 적고 실행 | 목록 조회의 초당 수는 그대로, 구매만 늘고 준다. 요청마다 응답기 수와 「실행 전체」의 차이를 수로 적는다(허용 폭은 A2의 L 검증 값, 넓히지 않는다) |
| L2 (US2) | 시점 하나, 비율 70/20/10, 전체 100 RPS, 30초 | 응답기 비율이 70/20/10 |
| L3 (US3) | 목업 탭 3의 숫자 → 경고 확인 → 그대로 실행 / 「고치면」으로 바꾸고 실행 | 경고의 시점·이유·표가 서버 답과 같다. 두 run 모두 화면의 「나갈 양」대로 나간다. 고친 뒤 경고가 없다 |
| L4 (US4) | 준비 스텝 1개 + 요청별 | 준비가 고른 방식대로 돌고 본 요청의 양은 그대로 |
| L5 진입 화면 | 실행하기 · 프리셋 불러오기 · 다시 실행(목록·상세) · 새 예약 · 예약 고치기 · 예약이 스스로 실행 | 여섯 곳 모두 같은 `request_mix`가 저장된다. 응답의 `null` 칸 때문에 파싱이 깨지지 않는다 |
| L6 다시 열기 | 프리셋 저장 → 시나리오에서 스텝 추가·삭제·주소 변경·흐름 이름 변경 → 프리셋 불러오기 | 바뀐 것마다 알림 한 줄, 그대로 실행하면 201 |
| L7 극단값 | 줄 200 × 시점 100 × 반복 1,000, 100자 이름(빈칸 없음), 2,000자 주소, 칸 값 `999999.99`(시점마다 한 줄만 — 모두 채우면 합 상한에 걸려 미리보기가 나가지 않는다). 1440과 390px | 페이지 가로 넘침 0, 칸 글자 잘림 0(`scrollWidth ≤ clientWidth`), 겹침 0. 한 글자 적을 때와 슬라이더 한 칸의 걸린 시간을 수치로 적고, 200ms를 넘으면 고친다 |
| L8 서버가 늦거나 없을 때 | 컨트롤러를 `kill -STOP`(내 것만) → 값 고치기 → 풀기 / 컨트롤러 끄기 | 「계산 중…」 → 새 답. 꺼지면 「확인하지 못했습니다」와 「다시 확인」 |
| L9 다른 방식 | 고정·곡선·계단·동시 사용자 한 번씩 | payload가 master와 같고 미리보기 요청 0번 |

- [ ] **Step 3: 콘솔 오류 0 확인**, 연 프로세스와 임시 파일은 내 것만 치운다.
- [ ] **Step 4: 최종 리뷰** — `handicap-reviewer` `APPROVED`, `finish-slice` §0의 보안 grep이 맞으면 `security-reviewer`도. 초점: `formLoadMode`의 막음에 기대던 자리, `pickLatestOpenRun`을 쓰는 다른 도우미, 요청별이 아닌 실행의 불변, 사용자가 쓴 이름·주소가 그림과 문장에 들어가는 자리.
- [ ] **Step 5: 기록** — build-log 한 단락, roadmap §B153((0) = 위 「plan이 정한 것」 + 목업 세부는 써 보며 확인), §B150 (3)의 일곱 항목과 (0)의 「문장으로 만드는 일은 C」에 ✅, 연기로 남길 것: 예약 폼의 슬롯 도우미 · 요청별의 워커 수 도우미 · 용량 409의 「줄여 진행」 값이 `worker_count`보다 작으면 다시 400(선재, §B150 (5)) · 바로 다시 실행은 시나리오가 바뀌었을 때 맞추지 않고 서버의 400 글을 보임 · 예약 폼이 `apply_scenario_think_time`을 싣지 않음(선재) · 빠진 스텝에 스텝 기준이 걸린 예약은 끌 수 없음(선재, §B150 (5)). spec 머리의 상태 줄, CLAUDE 상태 줄, 함정은 `ui/src/components/run/CLAUDE.md`. 릴리즈는 하지 않는다(일곱 조각이 끝난 뒤).
