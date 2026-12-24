# 연결 방식 — 조각 B(실행 창·스케줄 폼) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 실행 창과 스케줄 폼에서 「연결 이어 쓰기」·「반복마다 새 연결」을 고르고, 부하 PC의 포트가 모자랄 양이거나 시나리오에 `Connection: close`가 있으면 실행 전에 본다.

**Architecture:** 판단은 순수 함수 둘(포트 어림, `Connection: close` 찾기)이 하고, 새 컴포넌트 `ConnectionModeField` 하나를 두 폼이 함께 쓴다. 방식은 두 폼의 state에 늘 값이 있고(`"reuse"`가 기본) `buildProfile`이 늘 싣는다. 엔진·와이어·컨트롤러는 바꾸지 않는다.

**Tech Stack:** TypeScript, React, Tailwind, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-24-connection-mode-design.md` — 이 plan은 R16–R19, R24, D6과 §5의 B 행을 만든다. A1·A2는 master에 있고, 리포트·비교(R20–R22)는 C다.

**목업(시각 기준):** 고르는 화면·안내 글 = `docs/superpowers/mockups/2026-12-24-connection-mode.html` 안 A, 경고·알림·표의 새 줄·좁은 창 = `docs/superpowers/mockups/2026-12-25-connection-mode-b.html`(1-나는 고르지 않은 안). CSS와 마크업의 색·굵기·간격을 그대로 따른다.

REVIEW-GATE: APPROVED

## Global Constraints

- 화면 글은 아래 「카피 표」가 정본이다. 글자를 바꾸지 않는다. 모두 `ui/src/i18n/ko.ts`의 새 묶음 `connectionMode`에 두고 컴포넌트에 한글을 적지 않는다(ADR-0035).
- 기본은 `"reuse"`. 저장된 값이 없는 프리셋·다시 실행·스케줄도 `"reuse"`로 연다(R17). 두 폼이 보내는 profile에는 `connection_mode`가 늘 있다.
- `ProfileSchema.connection_mode`는 `.optional()` 그대로 둔다. `.default()`를 달면 옛 run에 기록이 있는 것처럼 보인다.
- 경고와 알림은 실행·저장을 막지 않는다. `canSubmit`·`blockedReasons`를 건드리지 않는다.
- 포트 경고: 부하 PC 한 대가 240초 안에 여는 수가 16,000을 **넘을 때만**. 정확히 16,000이면 내지 않는다.
- 연결 방식 절은 간단·상세 모드 모두에 보이므로 간단 모드의 「상세 설정 N개」(`detailedAppliedCount`)와 `opensDetailed`에 넣지 않는다.
- `ui/src/**` 편집은 테스트 파일을 먼저 고친다(`tdd-guard`). 결함을 변호하는 주석을 달지 않는다(working-rules §7).
- 「되돌려 확인」이라고 적힌 테스트는 고의로 되돌려 RED → 원복 GREEN을 하고 보고에 출력을 적는다.
- 줄번호는 `44d99f54`의 값이다. 각 task가 `grep -n`으로 다시 확정한다.
- task마다 커밋 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. 커밋 전에 `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build`가 모두 통과해야 한다(커밋 훅도 같은 셋을 돌린다). 커밋 뒤 `git log -1 --oneline`.

## 카피 표 (정본)

`**…**`는 굵게, `` `…` ``는 `<code>`로 그린다. P·N·C·이름은 값이 들어갈 자리다. 숫자는 `toLocaleString("ko-KR")`, P만 소수 한 자리까지.

| 자리 | 글 |
|---|---|
| 절 제목 | 연결 방식 |
| 질문 | 시험할 주소에 실제로 누가 접속하나요? |
| 질문 아래 | 잘 모르겠으면 「연결 이어 쓰기」를 그대로 두세요. |
| 선택 1 제목 | 다른 서버나 Gateway → 연결 이어 쓰기 |
| 선택 1 꼬리표 | 기본 |
| 선택 1 설명 | 한 번 연 연결을 계속 다시 씁니다. 응답 시간에 연결을 맺는 시간이 거의 섞이지 않습니다. |
| 선택 1 예 | 예: 사내 시스템끼리 부르는 API, Gateway 뒤에 있는 서비스 |
| 선택 2 제목 | 사용자의 브라우저나 앱 → 반복마다 새 연결 |
| 선택 2 설명 | 시나리오를 한 번 돌 때마다 연결을 새로 엽니다. 응답 시간에 연결을 맺는 시간이 들어갑니다. |
| 선택 2 예 | 예: 사용자가 직접 여는 웹 사이트, 새 접속이 몰리는 행사 첫날 |
| VU 안내 | VU가 많거나 응답이 빠르면 부하 PC의 포트가 모자랄 수 있습니다. |
| 포트 경고 | **부하 PC가 먼저 막힐 수 있습니다.** 최고 초당 P번, 부하 PC N대 기준으로 한 대가 4분 안에 연결을 최대 C개 새로 엽니다. 시나리오가 여러 서버를 부르거나 요청을 동시에 보내면 더 열릴 수 있습니다. Windows PC 한 대는 약 16,000개부터 새 연결을 못 열 수 있습니다. 부하 PC를 늘리거나 목표를 낮추세요. |
| 헤더 알림 | **이 시나리오의 스텝 N개에 `Connection: close` 헤더가 있습니다.** 이 스텝은 「연결 이어 쓰기」를 골라도 서버가 요청마다 연결을 끊을 수 있습니다. 연결을 이어 쓰게 하려면 시나리오에서 이 헤더를 끄세요. |
| 헤더 알림 둘째 줄 | **스텝:** 이름, 이름, 이름 외 N개 |
| 안내 단추 | 무엇을 골라야 할지 모르겠어요 |
| 안내 본문 | 1차 목업 `.guide`의 제목 셋·문단 둘·표 네 줄 그대로(「잘못 고르면」 문단은 「숫자의 뜻이 달라집니다.」로 시작) + 표 마지막 줄 「연결마다 사용자를 기억하는 서버를 시험한다 (예: Windows 통합 인증)」 → 「반복마다 새 연결」 |
| 그림 속 글 | 부하기 · 서버 |

## Review Focus

1. 풀 모드가 아닌데 워커 수가 4인 폼, 부하기 8대가 붙은 풀 모드: 앞은 PC 1대, 뒤는 8대로 센다 → Task 1·3.
2. 실행 시간이나 목표 칸을 비운 채 「반복마다 새 연결」을 고른 폼: `NaN개`가 찍히지 않고 경고가 없다 → Task 1.
3. 끈 `Connection: close` 헤더(`disabled.headers`): 알림이 나오지 않는다 → Task 1.
4. 「반복마다 새 연결」 프리셋 다음에 방식이 없는 옛 프리셋을 불러옴: 앞 값이 남지 않고 「이어 쓰기」가 된다 → Task 3.
5. 시나리오를 읽지 못한 창(`scenario === null`), 시나리오를 아직 고르지 않은 스케줄 폼: 고르는 칸은 보이고 헤더 알림만 없다 → Task 2·4.

## 파일 구조

| 파일 | 일 |
|---|---|
| `ui/src/components/run/portLimit.ts` (새) | 도착률 run이 PC 한 대에서 여는 연결 수 어림, 부하 PC 수 |
| `ui/src/scenario/connectionClose.ts` (새) | `Connection: close`가 켜진 스텝 찾기 |
| `ui/src/components/run/ConnectionModeField.tsx` (새) | 두 폼이 쓰는 칸 |
| `ui/src/i18n/ko.ts` | `connectionMode` 묶음 |
| `ui/src/components/run/RunDialog.tsx`, `ScheduleForm.tsx`, `profileForm.ts` | 배선 |

---

### Task 1: 포트 어림과 `Connection: close` 찾기 (순수 함수)

**Files:**
- Create: `ui/src/components/run/portLimit.ts`, `ui/src/scenario/connectionClose.ts`
- Test: `ui/src/components/run/__tests__/portLimit.test.ts`, `ui/src/scenario/__tests__/connectionClose.test.ts`

**Interfaces:**
- Consumes: `LoadModelState`, `loadModelErrors`, `steadyPlan`(`run/loadModel.ts`), `draftToStairConfig`, `expandStair`(`run/stair.ts`), `PoolWorkersResponse`(`api/pool.ts`), `allSteps`, `flattenHttpSteps`, `HttpStep`, `Scenario`(`scenario/model.ts`)
- Produces:

```ts
// portLimit.ts
export const PORT_LIMIT = 16_000;
export type NewConnectionLoad = { peak: number; pcs: number; perPc: number };
/** 쓸 수 있는 부하 PC 수. 풀 모드가 아니거나 아직 모르면 1. */
export function availablePcs(
  pool: PoolWorkersResponse | undefined,
  when: "now" | "later", // 실행 창 = now(실행 중 제외), 스케줄 = later(실행 중 포함)
): number;
/** 「반복마다 새 연결」로 돌릴 때의 어림. VU run이거나 입력 오류·미리 계산 없음이면 null. */
export function newConnectionLoad(
  s: LoadModelState,
  mixPlan: { peak_starts: number; total_seconds: number } | null,
  availablePcs: number,
): NewConnectionLoad | null;

// connectionClose.ts
export function connectionCloseSteps(s: Scenario): HttpStep[];
```

`perPc = Math.round(busiest ÷ pcs)`. `peak`는 반올림하지 않는다. `pcs = max(1, min(availablePcs, max_in_flight, ceil(peak)))`이고 `max_in_flight` 칸이 비었거나 오류이면 그 항을 뺀다. `workerCount`는 쓰지 않는다. `availablePcs`는 풀 모드에서 `drained`가 아닌(그리고 `"now"`면 `busy`도 아닌) 부하기의 서로 다른 `hostname` 수이고(빈 글자면 부하기마다 다른 PC로 센다) 0이면 1.

| 방식 | peak | busiest(가장 많이 시작되는 240초의 시작 수) |
|---|---|---|
| 고정 | 목표 | 구간 `0→목표 (상승)`, `목표→목표 (실행 시간 − 상승)`에서 계산 |
| 곡선·계단 | 가장 높은 목표 | 구간 `앞 목표→이 목표 (길이)`에서 계산, 첫 구간의 앞 목표는 0 |
| 요청별 | `peak_starts` | `peak_starts × min(total_seconds, 240)` |

구간에서 계산하는 법: 전체가 240초 이하면 전체 넓이. 아니면 창의 시작 t를 `[0, 전체 − 240]`에서 움직인다. 후보는 양 끝, 모든 구간 경계 b와 b − 240, 그리고 이웃한 두 후보 사이에서 `rate(t + 240) = rate(t)`가 되는 점이다(그 사이에서 두 rate는 모두 직선이다). 길이 0인 구간은 뺀다.

null이 되는 경우: `loadModel === "closed"` · 고정이고 `targetRpsInvalid`/`durationInvalid`/`steadyInvalid` · 곡선이고 `stagesInvalid` · 계단이고 `draftToStairConfig`가 null · 요청별이고 `mixPlan`이 null이거나 `mixInvalid`. `maxInFlightInvalid`는 null로 만들지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`portLimit.test.ts` — `LoadModelState` 기본값을 만드는 `state(over)` 도우미(형태는 `run/__tests__/loadModel.test.ts`의 것을 따른다)로:

```ts
const fixed = (targetRps: string, duration: number, over = {}) =>
  state({ loadModel: "open", rateMode: "fixed", targetRps, duration, ...over });

it.each([
  // 이름, 상태, 기대
  ["고정, 짧은 run은 전체 시작 수", fixed("100", 60), { peak: 100, pcs: 1, perPc: 6000 }],
  ["고정, 긴 run은 240초 몫", fixed("100", 3600), { peak: 100, pcs: 1, perPc: 24000 }],
  ["고정, 상승 20초", fixed("100", 60, { rampOpen: 20 }), { peak: 100, pcs: 1, perPc: 5000 }],
  ["워커 수 4는 나누지 않는다", fixed("100", 3600, { workerCount: "4" }), { peak: 100, pcs: 1, perPc: 24000 }],
])("%s", (_, s, want) => expect(newConnectionLoad(s, null, 1)).toEqual(want));
```

이어서 같은 꼴로:
- 곡선 `[{100, 10초}, {100, 20초}, {0, 10초}]` → `{ peak: 100, pcs: 1, perPc: 3000 }`(500 + 2,000 + 500).
- 계단 `targets "10, 20"`, `hold "60"`, `ramp "5"` → `{ peak: 20, pcs: 1, perPc: 1900 }`(25 + 600 + 75 + 1,200).
- 짧은 최고점: 곡선 `[{10, 1초}, {10, 3600초}, {200, 1초}, {200, 10초}]` → `perPc 4395`(2,000 + 105 + 2,290).
- 창이 구간 가운데서 시작: 곡선 `[{100, 300초}, {0, 300초}]` → `perPc 19200`(180초–420초, 9,600 × 2).
- PC 수: `fixed("100", 3600)`에 `availablePcs` 8 → `{ peak: 100, pcs: 8, perPc: 3000 }`; `maxInFlight: "3"`이면 `pcs 3, perPc 8000`; 목표 2이면 `pcs 2`; `maxInFlight: ""`이면 `pcs 8`.
- `availablePcs`: 풀 모드 아님·`undefined` → 1. 풀에 호스트 a(놀고 있음)·a(놀고 있음)·b(실행 중)·c(비우는 중) → `"now"` 1, `"later"` 2. 풀에 아무도 없음 → 1. `hostname`이 빈 글자인 놀고 있는 부하기 둘 → 2.
- 요청별 `{ peak_starts: 330, total_seconds: 60 }` → `perPc 19800`, `total_seconds: 600` → `perPc 79200`. 두 경우 모두 `requestMix`에는 오류가 아닌 값을 준다.
- null: VU run(고정·곡선) · `targetRps: ""` · `duration: NaN` · 곡선에 빈 목표 칸 · 계단 `targets: ""` · 요청별인데 `mixPlan` null · 요청별인데 `requestMix` null.

`connectionClose.test.ts` — 스텝 id 목록으로 단언한다.
- 헤더 `Connection: close`·`connection: CLOSE`·`Connection: keep-alive, Close`·`Connection: {{x}}, close`는 해당한다.
- `Connection: keep-alive`·`Connection: {{mode}}`·`Connection: closed`·`X-Connection: close`는 해당하지 않는다.
- `request.disabled.headers`에만 있는 `Connection: close`는 해당하지 않는다.
- 준비 스텝, loop 본문, if의 then·elif·else, parallel 분기, mix 흐름에 하나씩 둔 시나리오에서 준비 스텝부터 순서대로 모두 나온다.

- [ ] **Step 2: 실패를 본다**

Run: `pnpm --dir ui test portLimit connectionClose`
Expected: FAIL, 모듈을 찾지 못함

- [ ] **Step 3: 두 함수를 만든다**

고정의 상승 시간은 `steadyPlan(s)`이 `kind: "send"`일 때 `steady.ramp_seconds`, 아니면 0이다. 고정·곡선·계단을 모두 `{ from, to, seconds }[]` 구간으로 바꿔 함수 하나로 계산한다. 헤더는 이름을 `trim().toLowerCase()`, 값은 쉼표로 나눠 토막마다 `trim().toLowerCase() === "close"`.

- [ ] **Step 4: 통과를 본다**

Run: `pnpm --dir ui test portLimit connectionClose`
Expected: PASS. 되돌려 확인: 두 rate가 같아지는 후보를 빼면 「창이 구간 가운데서 시작」이 RED(14,400이나 그보다 작은 값이 나온다), `pcs`를 `workerCount`로 바꾸면 「워커 수 4」가 RED, `disabled` 단언은 `{...headers, ...disabled?.headers}`로 읽게 바꾸면 RED.

- [ ] **Step 5: 커밋** — `feat(ui): 새 연결 어림과 Connection: close 스텝 찾기 (connection-mode B)`

---

### Task 2: 「연결 방식」 칸

**Files:**
- Create: `ui/src/components/run/ConnectionModeField.tsx`
- Modify: `ui/src/i18n/ko.ts`(새 묶음 `connectionMode`, `latencyBasis` 묶음 옆)
- Test: `ui/src/components/run/__tests__/ConnectionModeField.test.tsx`

**Interfaces:**
- Consumes: Task 1의 `newConnectionLoad`·`PORT_LIMIT`·`connectionCloseSteps`, `ConnectionMode`(`api/connectionMode`), `Callout`(`ui/Callout`)
- Produces:

```ts
export function ConnectionModeField(props: {
  value: ConnectionMode;
  onChange: (v: ConnectionMode) => void;
  scenario: Scenario | null; // 못 읽었으면 null — 헤더 알림만 없다
  loadState: LoadModelState;
  mixPlan: { peak_starts: number; total_seconds: number } | null; // 지금 값의 답(`fresh`)일 때만, 아니면 null
  availablePcs: number;
}): JSX.Element;
```

절 제목은 그리지 않는다. 부모가 `Section`이나 `legend`로 단다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

글은 `ko.*`가 아니라 카피 표의 글자를 테스트에 직접 적는다(같은 함수를 양쪽에서 부르면 글이 바뀌어도 통과한다).

- 라디오 둘의 이름이 정확히 `다른 서버나 Gateway → 연결 이어 쓰기`·`사용자의 브라우저나 앱 → 반복마다 새 연결`이다(꼬리표 「기본」이 이름에 섞이지 않는다). `value`에 맞는 쪽만 checked. `radiogroup`의 이름은 질문 글이다.
- 둘째를 누르면 `onChange("per_iteration")` 한 번.
- 안내: 처음엔 「연결이 뭔가요?」가 없고 단추는 `aria-expanded="false"`. 누르면 본문이 나오고 표에 자료 줄이 5개, 마지막 줄 글은 `연결마다 사용자를 기억하는 서버를 시험한다 (예: Windows 통합 인증)`·`반복마다 새 연결`. 제목 셋, 문단 둘, 표 다섯 줄의 글을 모두 목업의 글자로 정확히 비교한다.
- 포트 경고(도착률 고정, `availablePcs` 1, `per_iteration`):
  - 목표 2560·실행 시간 600초 → `role="status"`의 `textContent`가 카피 표의 글에 P `2,560`, N `1`, C `614,400`을 넣은 것과 같다(정확 비교).
  - 목표 100·160초(= 16,000)이면 없다. 목표 100·161초(= 16,100)이면 있다.
  - 같은 부하에 `value="reuse"`이면 없다.
  - 요청별 `peak_starts: 330.04`, 600초 → 글에 `최고 초당 330번`, `최대 79,210개`.
- VU 안내: VU run + `per_iteration`이면 둘째 칸 안에 글이 있고 그 라디오의 `aria-describedby`가 가리킨다. `reuse`이거나 도착률 run이면 없다.
- 헤더 알림: 해당 스텝 2개면 두 방식 모두에서 보이고 둘째 줄이 `스텝: 주문 생성, 주문 조회`. 5개면 `스텝: 가, 나, 다 외 2개`. 3개면 「외」가 없다. 61자 이름은 앞 60자 + `…`. `scenario={null}`이면 없고 라디오 둘은 그대로 있다.
- 두 경고가 함께일 때 포트 경고가 먼저다.

- [ ] **Step 2: 실패를 본다** — Run: `pnpm --dir ui test ConnectionModeField` → FAIL, 모듈을 찾지 못함

- [ ] **Step 3: 카피와 컴포넌트를 만든다**

순서: 질문 → 질문 아래 글 → 칸 둘 → 포트 경고 → 헤더 알림 → 안내 단추 → 안내 본문.

- 칸은 `SetupShareField.tsx`의 `Row`와 같은 방식이다: 진짜 `<input type="radio">` + 칸 전체를 덮는 `<label>`(`after:absolute after:inset-0 after:content-['']`), 칸은 `relative`. `name`은 `useId()`. 설명·예·VU 안내를 `aria-describedby`로 잇는다. 꼬리표 「기본」은 `label` 밖 형제다.
- 모양: 칸 `rounded-md border p-3`, 고른 칸 `border-accent-500 bg-accent-50`, 아니면 `border-slate-200` · 칸 사이 `gap-2` · 제목 `text-sm font-semibold text-slate-900` · 꼬리표 `rounded bg-accent-100 px-1.5 text-[11px] font-medium text-accent-800` · 설명 `text-sm text-slate-600` · 예 `text-xs text-slate-700` · VU 안내 `text-xs font-medium text-amber-800` · 안내 단추 `text-[13px] font-medium text-accent-700` · 안내 본문 `rounded-md border border-slate-200 bg-slate-50 px-4 py-3.5 text-[13px]`.
- 경고 둘은 `<Callout variant="warn" role="status">`에 `className="!text-[13px] !px-3 !text-amber-900"`(`Callout`에 박힌 `text-sm`·`p-2`·`text-amber-800`을 이기려면 `!`가 있어야 한다), 첫 문장은 `<b>`.
- 그림은 목업의 두 `<g>`를 그대로 옮긴 SVG(230×52)이고 `aria-hidden="true"`, 칸 오른쪽(`ml-auto`), `hidden md:block`.
- 컴포넌트 바깥 상자에 `[word-break:keep-all] [overflow-wrap:anywhere]`, 칸 글 묶음에 `min-w-0`.
- 이름 자르기는 글자(code point) 기준 60자.

- [ ] **Step 4: 통과를 본다** — Run: `pnpm --dir ui test ConnectionModeField` → PASS. 되돌려 확인: 경고 조건을 `>=`로 바꾸면 16,000 경우가 RED.

- [ ] **Step 5: 커밋** — `feat(ui): 연결 방식을 고르는 칸 (connection-mode B)`

---

### Task 3: 실행 창에 넣기

**Files:**
- Modify: `ui/src/components/run/RunDialog.tsx`(`:274`, `:409`, 준비 스텝 절 `:1181` 뒤, 절 번호 `:1225`·`:1265`·`:1431`·`:1457`)
- Test: `ui/src/components/run/__tests__/connectionMode.carry.test.tsx`, 새 `RunDialog.connectionMode.test.tsx`, 그리고 보낸 profile을 통째로 비교하는 기존 테스트

**Interfaces:**
- Consumes: Task 2의 `ConnectionModeField`, Task 1의 `availablePcs(pool.data, "now")`, `mixPreview.fresh ? mixPreview.plan : null`, `loadState`, `scenario`
- Produces: 없음

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`connectionMode.carry.test.tsx`의 두 테스트를 바꾼다:
- 「새로 연 창은 키를 싣지 않는다」 → 「새로 연 창은 이어 쓰기를 보낸다」: `sent.connection_mode`가 `"reuse"`.
- 「값 있는 프리셋 다음에 키 없는 프리셋을 불러오면 키가 없다」 → 「… 이어 쓰기가 된다」: `"reuse"`이고 첫 라디오가 checked.

`RunDialog.connectionMode.test.tsx`(모킹은 `connectionMode.carry.test.tsx`의 것을 따른다):
- 새로 연 창은 간단 모드이고 「연결 방식」 절이 있으며 첫 라디오가 checked.
- 둘째를 고르고 실행하면 `connection_mode: "per_iteration"`을 보낸다.
- 간단에서 둘째를 고르고 상세 → 간단으로 바꿔도 둘째가 checked.
- 둘째를 골라도 「상세 설정」 개수(`ko.runDialog.appliedDetail(0)`)는 그대로다.
- 방식이 `per_iteration`인 다시 실행은 다른 상세 값이 없으면 간단 모드로 열리고 둘째가 checked. 픽스처에 `connect_timeout_seconds: 10`과 `latency_basis: "body"`를 준다 — 없으면 기본값과 달라 상세로 열린다.
- 절 번호: 간단·상세 × 준비 스텝 있음·없음 × Jennifer 연결 있음·없음에서 화면의 절 번호가 1부터 빠짐없이 이어진다(번호 배지의 글자를 DOM 순서로 모아 `[1, 2, …, n]`과 비교). 시나리오는 null이 아닌 것을 준다(읽지 못한 시나리오의 상세 창은 전부터 데이터셋 번호가 빠져 1, 2, 4로 건너뛴다).
- 도착률 100·600초로 바꾸고 둘째를 고르면 `부하 PC 1대 기준`과 `최대 24,000개`가 보이고 「실행하기」는 활성이다. 상세에서 워커 수를 4로 바꿔도 같다. 풀 모드에 놀고 있는 부하기 8대(호스트 이름이 모두 다름)를 주고 실행 시간을 3600초로 하면 PC 한 대에 3,000개라 경고가 없고, 목표를 1,000으로 올리면 `부하 PC 8대 기준`과 `최대 30,000개`가 보인다.

- [ ] **Step 2: 실패를 본다** — Run: `pnpm --dir ui test connectionMode` → 바꾼 둘과 새 파일이 FAIL

- [ ] **Step 3: 배선한다**

- state를 `useState<ConnectionMode>(initial?.profile.connection_mode ?? "reuse")`로, `loadPreset`은 `setConnectionMode(prof.connection_mode ?? "reuse")`로 바꾸고 「고르는 칸은 없다」 주석을 지운다.
- 준비 스텝 절 바로 뒤, 측정 절 앞에 `<Section divider index={…} title={<span className={eyebrowCls}>{ko.connectionMode.title}</span>}>`를 둔다. 배지는 달지 않는다. 모드로 가리지 않는다.
- 번호: 연결 방식 = `(mode === "detailed" ? 4 : 3) + (hasSetup ? 1 : 0)`, 뒤의 네 절은 지금 식에 각각 1을 더한다.

- [ ] **Step 4: 통과와 나머지 테스트를 본다**

Run: `pnpm --dir ui test`
보낸 profile을 통째로 비교하는 기존 단언이 `connection_mode: "reuse"` 하나만큼 어긋난다. 기대값에 그 키만 더한다. 다른 차이가 나면 고치지 말고 보고한다. `toEqual`을 느슨한 비교로 바꾸지 않는다.
Expected: 전부 PASS. 되돌려 확인: `loadPreset`의 `?? "reuse"` 줄을 지우면 프리셋 테스트가 RED, 번호 하나를 되돌리면 번호 테스트가 RED.

- [ ] **Step 5: 커밋** — `feat(ui): 실행 창에서 연결 방식을 고름 (connection-mode B)`

- [ ] **Step 6 (orchestrator): 목업과 대조** — `/live-verify`로 컨트롤러를 띄우고 실행 창을 1110px 창에서 찍어 두 목업과 나란히 본다. 경고 상자의 `getComputedStyle`이 글자 13px·`rgb(120, 53, 15)`·좌우 여백 12px인지 잰다. 다른 점은 Task 4 전에 고친다.

---

### Task 4: 스케줄 폼에 넣기

**Files:**
- Modify: `ui/src/components/run/ScheduleForm.tsx`(`:243`, 준비 스텝 칸 뒤 「활성화」 앞), `ui/src/components/run/profileForm.ts:294-295,321`
- Test: 새 `ui/src/components/run/__tests__/ScheduleForm.connectionMode.test.tsx`, `profileForm.test.ts`, `capacityConflict.test.ts`, 보낸 profile을 통째로 비교하는 기존 스케줄 테스트

**Interfaces:**
- Consumes: Task 2의 `ConnectionModeField`, Task 1의 `availablePcs(pool.data, "later")`, `mix.preview.fresh ? mix.preview.plan : null`, `loadState`, `parsedScenario`
- Produces: `ProfileFormInput.connectionMode: ConnectionMode`(필수로 바뀐다 — 빠뜨린 폼은 `tsc -b`가 잡는다). `buildProfile`은 `connection_mode`를 늘 싣는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

- 새 스케줄(시나리오를 아직 고르지 않음)에 「연결 방식」 묶음(`role="group"`)과 라디오 둘이 있고 첫째가 checked이며 헤더 알림이 없다.
- 둘째를 고르고 저장하면 `profile.connection_mode`가 `"per_iteration"`.
- 방식이 없는 저장된 스케줄을 열어 그대로 저장하면 `"reuse"`.
- `per_iteration`으로 저장된 스케줄은 둘째가 checked로 열리고, 시나리오를 바꿔도 그대로다.
- 풀 모드에서 호스트가 다른 부하기 둘이 실행 중이고 `per_iteration`·도착률 100·3600초인 스케줄은 PC 2대로 세어 경고가 없고, 목표 200이면 `부하 PC 2대 기준`과 `최대 24,000개`가 보인다.
- `Connection: close` 스텝이 있는 시나리오를 고르면 알림이 보이고 「저장」은 막히지 않는다.
- `profileForm.test.ts`: `buildProfile`이 `connection_mode`를 늘 싣는다.

- [ ] **Step 2: 실패를 본다** — Run: `pnpm --dir ui test ScheduleForm.connectionMode profileForm` → FAIL

- [ ] **Step 3: 배선한다**

state는 `useState<ConnectionMode>(init?.connection_mode ?? "reuse")`. 칸은 준비 스텝과 같은 `<fieldset className="mb-3">` + 같은 모양의 `legend`(`ko.connectionMode.title`)이고 `parsedScenario`가 없어도 그린다. `profileForm.ts`는 `connectionMode: ConnectionMode`로 바꾸고 조건부 spread를 `connection_mode: i.connectionMode`로, 그 칸의 주석을 지금 뜻에 맞게 고친다.

- [ ] **Step 4: 통과를 본다** — Run: `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build` → 모두 통과. 기존 단언을 고치는 규칙은 Task 3 Step 4와 같다.

- [ ] **Step 5: 커밋** — `feat(ui): 스케줄에서 연결 방식을 고름 (connection-mode B)`

---

### Task 5 (orchestrator): 라이브 검증과 기록

코드를 고치지 않는다. 결함이 나오면 고치는 커밋을 따로 만들고 그 줄을 다시 잰다.

- [ ] **Step 1: 환경** — 워크트리 바이너리와 `ui/dist`, 빈 DB, 연결 수를 세는 응답기(`/Users/sgj/develop/handicap/.superpowers/kept/connection-mode-a1/live/count_responder.py`를 스크래치에 복사하고, 요청에 `Connection: close`가 있으면 같은 헤더로 답하고 바로 끊게 고친 것). 포트는 `lsof`로 비었는지 보고 쓴다.

- [ ] **Step 2: US3 확인**

| US | 절차 | 통과 신호 |
|---|---|---|
| US3 | 새 실행 창(간단 모드)에서 아무것도 안 고르고 VU 4·5초 실행 | 저장된 `connection_mode`가 `reuse`, 응답기가 센 연결 4 |
| US3 | 둘째를 고르고 같은 부하 실행 | `per_iteration`, 센 연결 = 요청 수(스텝 하나) = 리포트의 `connections.opened` |
| US3 | 도착률 100·600초, 둘째 | `최대 24,000개` 경고, 「실행하기」 활성. 실행은 하지 않는다 |
| US3 | `Connection: close` 스텝 2개인 시나리오, 이어 쓰기로 VU 2·5초 실행 | 실행 전에 알림과 스텝 이름, 센 연결이 요청 수와 같다 |
| US3 | 「반복마다 새 연결」 run의 다시 실행 창 · 프리셋으로 저장 후 불러오기 · 스케줄로 저장 후 다시 열기 | 모두 둘째가 골라져 있다 |

- [ ] **Step 3: 극단값** — 창 폭 390·768·1110px에서 실행 창(간단·상세)과 스케줄 폼을, 경고 둘이 함께 나오고 스텝 50개에 가장 긴 이름이 60자를 넘는 시나리오로 연다. 절 안의 모든 요소가 `scrollWidth <= clientWidth`이고 글·그림·라디오의 사각형이 서로 겹치지 않는다. 칸의 빈 곳을 눌러도 골라진다(`document.elementFromPoint`가 label). 스크린샷을 목업과 나란히 본다. 콘솔 오류 0.

- [ ] **Step 4: 정리와 기록** — 띄운 프로세스를 끄고, `/finish-slice`에서 build-log·roadmap §B(새 번호)·현황판에 적는다. §B로 넘길 것: 재사용률 도움말이 「반복마다 새 연결」 run에서도 keep-alive를 말하는 것(C) · Windows의 16,000개·240초는 문서 값(spec §6) · K8s는 PC 1대로 세어 필요 없는 경고가 나올 수 있음(가르려면 `workers_local`을 API에 실어야 함) · 요청별 어림은 최고 속도가 240초 이어진다고 봄 · 부하가 PC마다 고르게 나뉜다고 봄(용량 2000·50인 두 대, `max_in_flight` 200, 도착률 100이면 어림 12,000개인데 한 대가 18,000개를 연다).
