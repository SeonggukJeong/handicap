# 사용 중 발견한 문제 조각 1 — 풀 용량 부족 팝업 · y축 K·M Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 풀 용량 부족(409)을 세 진입 길 모두에서 화면 가운데 팝업(줄여 진행 / 그대로 실행 / 팝업 안 용량 조정 / 취소)으로 보이고, 건수·초당 값 그래프의 y축을 K·M 표기로 바꾼다.

**Architecture:** 서버는 409 본문에 `worker_count` 한 칸만 더한다. UI는 순수 함수 파일(`capacityConflict.ts` — 모드 판정·줄이기)과 상태 훅(`useCapacityConflict` — 409를 팝업 상태로 바꾸는 규칙 하나), run을 만들지 않는 팝업(`CapacityConflictDialog.tsx` — 풀 목록 조회·용량 PATCH만 스스로)을 두고, 실행 설정(`RunDialog`)과 재실행 두 페이지가 각자 제 길로 run을 보낸다. 눈금 함수 하나(`axisTick.ts`)를 건수·초당 값 축에 붙인다.

**Tech Stack:** Rust(axum, controller) · TypeScript/React · recharts · React Query 5 · vitest/RTL

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-15-usage-fixes-1-design.md` (R1–R13, US1–US4) · 시각 기준 `docs/superpowers/mockups/2026-12-15-capacity-popup.html` 안 B″

## Global Constraints

- 문구는 spec R3 표·R9 그대로(바이트 단위). 숫자는 `toLocaleString("ko-KR")`. 화면 문구는 `ui/src/i18n/ko.ts` `capacityGuard` 경유. 화면에서 「강행」 낱말 0개.
- 팝업은 새 탭·새 창을 열지 않는다(`target="_blank"`·`window.open` 금지).
- 모드 판정 단일 소스 = `deriveLoadMode`(`ui/src/components/run/loadModel.ts:300`).
- 용량 칸 범위 1..=1,000,000 정수(서버 `crates/controller/src/api/pool.rs:106`).
- K·M: `|v| < 1000` → `String(v)`, 그 이상 → `Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 2 })`. 툴팁 불변.
- 엔진·proto·DB 스키마 변경 없음. 서버 변경은 409 본문 한 칸.
- `ui/src`를 건드리는 task는 RTL/vitest 테스트 먼저(tdd-guard). 커밋 전 `cd ui && pnpm lint && pnpm test && pnpm build`. cargo-영향 커밋은 단일 FOREGROUND 호출(600000ms), 게이트 도는 동안 다른 cargo 금지.
- 무조건 도는 React Query 훅을 새 화면에 더하지 않는다 — 풀 목록 조회는 팝업이 열려 있을 때만(ui/CLAUDE.md 「무조건 발화하는 React Query 훅」).

## Review Focus

1. 줄여서 보낸 요청이 또 409 → 팝업이 새 숫자로 다시 뜨고 「그대로 실행」은 **줄인 프로필**로 force (Task 4·5 테스트).
2. 팝업에서 보낸 요청이 성공 → 팝업이 닫힌다 — run 상세는 `/runs/A`→`/runs/B`로 가도 같은 컴포넌트가 살아 있다(`routes.tsx:33` key 없음) (Task 2 훅 테스트·Task 5 테스트).
3. 풀 목록 3초 재조회 중에도 입력 중인 용량 칸 값이 지워지지 않고, 부하기가 바빠지면/새로 오면 행이 빠지고/생김 (Task 3 테스트).
4. PATCH 일부만 성공 → run 재요청 없음, 성공한 칸은 「바뀐 칸」에서 빠짐, 오류 한 줄 (Task 3 테스트).
5. 409가 아닌 실패(500)가 팝업에서 보낸 요청에 오면 팝업이 닫히고 그 길의 기존 오류 표시가 보임 (Task 2 훅 테스트·Task 4·5 테스트).
6. 팝업이 없을 때 페이지가 `/api/pool/workers`를 부르지 않음 (Task 3·5 테스트).

---

### Task 1: 서버 409 본문 `worker_count`

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs:965-979` (`pool_achievable_capacity`) + 인라인 테스트(`:5019`·`:6240`·`:6248`)
- Modify: `crates/controller/src/api/runs.rs:829-840` (409 본문)
- Test: `crates/controller/tests/pool_capacity_guard_test.rs`(:298 근처), `crates/controller/tests/pool_open_loop_capacity_test.rs`(:229 근처 + 새 테스트 하나)

**Interfaces:**
- Produces: `pub struct PoolCapacity { pub idle: usize, pub counted: usize, pub achievable: u32 }`(coordinator.rs, `#[derive(Debug, Clone, Copy, PartialEq, Eq)]`) · `pub async fn pool_achievable_capacity(&self, worker_cap: u32) -> PoolCapacity`, `counted = idle.min(worker_cap as usize)`. 409 본문 `{"achievable_vus": u32, "requested_vus": u32, "worker_count": counted}`.

- [ ] **Step 1: 실패하는 테스트** —
  - 인라인 `pool_achievable_capacity_counts_first_n`: 유휴 셋(caps 5,5,5) → `pool_achievable_capacity(2)` == `PoolCapacity { idle: 3, counted: 2, achievable: 10 }`. 기존 세 단언을 구조체로: `{2,2,1005}`·`{2,2,20}`·`{1,1,4}`.
  - 두 통합 테스트의 409 단언에 `body["worker_count"].as_u64() == Some(2)`.
  - 새 통합 테스트 `pool_open_loop_409_worker_count_below_idle`(`pool_open_loop_capacity_test.rs`, 같은 파일의 기존 테스트 뼈대 재사용): 풀 부하기 셋 caps [5,5,5], open fixed `target_rps: 2`·`max_in_flight: 20` → `pool_worker_cap = 2` → 409, `achievable_vus 10`·`requested_vus 20`·`worker_count 2`(유휴는 3).
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller pool_achievable_capacity pool_open_loop` → 컴파일 오류 또는 FAIL.
- [ ] **Step 3: 구현** — `spawn_run`은 `let cap = …pool_achievable_capacity(…).await;` 로 받아 조건 `cap.idle > 0 && demand > cap.achievable` 불변, 본문에 `"worker_count": cap.counted`.
- [ ] **Step 4: GREEN** — `cargo nextest run -p handicap-controller pool_` 통과(실행 테스트 수가 0이 아님을 출력에서 확인).
- [ ] **Step 5: 커밋** — `feat(controller): 풀 용량 부족 409에 셈한 부하기 수 worker_count (usage-fixes 1)`. 같은 커밋에 `crates/controller/CLAUDE.md`의 409 본문 서술(`ConflictJson({achievable_vus,requested_vus})`)에 `worker_count` 추가.

### Task 2: 모드 판정·줄이기 순수 함수 · `PoolCapacityError.worker_count` · `useCapacityConflict`

**Files:**
- Create: `ui/src/components/run/capacityConflict.ts`
- Modify: `ui/src/api/client.ts:47-80` (`PoolCapacityError`·409 파싱)
- Test: `ui/src/components/run/__tests__/capacityConflict.test.ts`, `ui/src/api/__tests__/createRun.test.ts`(409 파싱)

**Interfaces:**
- Produces (`capacityConflict.ts`):
  - `export type CapacityMode = "fixed" | "open" | "curve";`
  - `export function capacityMode(p: Profile): CapacityMode` — `deriveLoadMode(p)`: `closed`+`curve` → `"curve"`, `loadModel === "open"` → `"open"`, 그 밖 → `"fixed"`.
  - `export function reduceProfileToCapacity(p: Profile, achievable: number, requested: number): Profile` — curve: 각 `vu_stages[i].target = round(target × achievable / requested)`, `target === requested`인 단계는 `max(·,1)`(= `scaleVuStages` 규칙, peak = `requested`); open: `max_in_flight = achievable`; fixed: `vus = achievable`. 나머지 칸 그대로(새 객체).
  - `export type CapacityConflict = { profile: Profile; achievable: number; requested: number; workerCount: number | null };`
  - `export function useCapacityConflict(m: { status: string; error: unknown; variables: { profile: Profile } | undefined; reset: () => void }): { conflict: CapacityConflict | null; cancel: () => void }` — `useState` + `useEffect`로: `m.error instanceof PoolCapacityError` → `{ profile: m.variables!.profile, achievable, requested, workerCount: e.worker_count }`; `m.error`가 다른 오류 → `null`; `m.status === "success"` → `null`; `pending`(새 mutate 시작, error가 null로 바뀜)에서는 **그대로 둔다**. `cancel()` = `null` + `m.reset()`.
- `PoolCapacityError` 생성자 `(achievable_vus: number, requested_vus: number, worker_count: number | null)`, 필드 `worker_count`. 409 본문의 `worker_count`가 `number`가 아니면 `null`.

- [ ] **Step 1: 실패하는 테스트** —
  - `capacityMode`: `{vus:10}`→fixed · `vu_stages` 있음→curve · `vu_stages: []`+`vus`→fixed · `target_rps`→open · `stages` 있음→open · `stages: []`+`vus`→fixed · `stair`만+`max_in_flight`→open · `steady:{target:50,…}`+`max_in_flight`→open · `steady` 목표 없음+`vus`→fixed.
  - `reduceProfileToCapacity` 동등성(여섯 모드 — 고정 VU·VU 곡선·도착률 고정·도착률 곡선·계단·유지 목표): 각 모드의 `Profile`을 실행 설정이 쓰는 `buildProfile`(`ui/src/components/run/profileForm.ts:287`, 부하 칸은 `buildLoadProfile` `loadModel.ts:154`)로 만들고, 기대값은 **옛 인라인 계산을 테스트 안에 복사한 오라클**: curve = `scaleVuStages(폼 stages 문자열, ach, req)`를 숫자로 바꿔 `vu_stages`에, open(넷 모두) = `{...p, max_in_flight: ach}`, fixed = `{...p, vus: ach}`. `toEqual`.
  - 바닥 규칙: `vu_stages [{target:1},{target:3}]`, ach 0, req 3 → targets `[0, 1]`(최고점 단계만 1).
  - 409 파싱: 본문 `{achievable_vus:10, requested_vus:20, worker_count:2}` → `worker_count === 2`; `worker_count` 없음 → `null`.
  - `useCapacityConflict`(`renderHook`, 가짜 mutation 객체를 rerender로 바꿈): error=PoolCapacityError → conflict 세워짐(profile = variables.profile) · 이어서 status `pending`·error null → conflict 유지 · status `success` → null · error=`new Error("500")` → null · `cancel()` → null + `reset` 1회.
- [ ] **Step 2: RED** — `cd ui && pnpm vitest run src/components/run/__tests__/capacityConflict.test.ts src/api/__tests__/createRun.test.ts` FAIL.
- [ ] **Step 3: 구현** — 위 시그니처대로. `PoolCapacityError` 생성 지점은 `createRunImpl` 한 곳.
- [ ] **Step 4: GREEN** — 같은 명령 PASS + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 용량 부족 모드 판정·줄이기·상태 훅 (usage-fixes 1)`.

### Task 3: `Modal` 크기 md·초점 되돌림 + `CapacityConflictDialog`(용량 표 포함)

**Files:**
- Modify: `ui/src/components/Modal.tsx:22,87` (`size?: "sm" | "md"` — md = `max-w-xl`(36rem); `restoreFocusTo?: () => HTMLElement | null` — 닫을 때 이것이 요소를 주면 그리로, 아니면 지금처럼 `previouslyFocused`)
- Modify: `ui/src/i18n/ko.ts` `capacityGuard` (아래 키 추가)
- Create: `ui/src/components/run/CapacityConflictDialog.tsx`
- Test: `ui/src/components/run/__tests__/CapacityConflictDialog.test.tsx`, `ui/src/components/__tests__/Modal.test.tsx`

**Interfaces:**
- Consumes: Task 2의 `CapacityConflict`·`capacityMode`·`reduceProfileToCapacity`; `usePoolWorkers`·`usePatchPoolWorker`(`ui/src/api/hooks.ts:691-706`); `queryKeys.poolWorkers()`; `ko.workers.actionError`·`ko.workers.ephemeralHint`.
- Produces: `export function CapacityConflictDialog(props: { conflict: CapacityConflict | null; pending: boolean; onReduce: (p: Profile) => void; onForce: (p: Profile) => void; onRetry: (p: Profile) => void; onCancel: () => void; restoreFocusTo?: () => HTMLElement | null }): JSX.Element | null` — **바깥 컴포넌트는 `conflict === null`이면 `null`만 돌려주고 훅을 부르지 않는다**; 훅(`usePoolWorkers` 등)은 안쪽 본문 컴포넌트에만. `onReduce`엔 `reduceProfileToCapacity(conflict.profile, achievable, requested)`, `onForce`·`onRetry`엔 `conflict.profile`.
- ko 새 키(`capacityGuard`): `body(mode, req, ach, n: number | null)` · `note` · `recommendedTag` · `reduceTitle(mode, ach)` · `reduceDesc(mode)` · `forceTitle(mode, req)` · `forceDesc` · `raiseTitle` · `raiseGuide(req)` · `colWorker` · `colCapacity` · `capacityInputAria(name: string)`(= `` `${name} 용량 (VU)` ``) · `sumAfter(sum: number | null)`(`null` → 「바꾼 뒤 합계 —」) · `raiseButton` · `persistNote` · `listError` · `noIdle` · `outOfRange`. 기존 `dialogTitle`(「풀 용량 부족」)·`cancel`(「취소」)은 그대로 다시 쓴다. 옛 키(`dialogBody*`·`clamp*`·`force` 등)는 **이 task에서 지우지 않는다**(Task 4). 문구는 spec R3 표 그대로, `n === null`이면 본문에서 「부하기 {n}대의 」를 뺀다. `note`에 두 출처 경로 주석(`crates/worker/src/lib.rs` `--capacity-vus`, `desktop/src-tauri/src/role.rs` `SELF_WORKER_CAPACITY_VUS`).
- 행 이름: 호스트 이름 + (`label`이 있으면 「 · 메모」). 같은 호스트 이름(메모는 비교하지 않음)이 둘 이상이면 이름 뒤에 ` (worker_id)`를 붙여 구분(접근 이름도 같은 글).
- 규칙: 칸 상태 `Record<worker_id, string>`, 부하기가 표에 **처음 보일 때만** `String(max(capacity_override ?? capacity_vus, 1))`로 채움. 행 = 최신 목록의 `!busy && !drained`, `worker_id` 코드 단위 오름차순(`a < b`). 「바뀐 칸」 = 칸 값이 정수이고 ≠ 최신 목록의 `max(capacity_override ?? capacity_vus, 1)`. PATCH는 바뀐 칸만, **표 순서대로 하나씩**(`mutateAsync`), 실패하면 거기서 멈추고 `ko.workers.actionError(메시지)`. 목록 표시: 데이터가 한 번도 없고 오류면 `listError`, 데이터가 있으면(재조회 실패여도) 그 데이터로 표, 유휴 0이면 `noIdle`. `Modal size="md" dismissible={!(pending || patching)} restoreFocusTo={restoreFocusTo}`.

- [ ] **Step 1: 실패하는 테스트**(목록은 `fetch` 목 — `GET /api/pool/workers`·`PATCH /api/pool/workers/{id}`; 부하기 `w-b`(PC-B, capacity_vus 400) · `w-a`(PC-A, 400, label "3층 회의실") · `w-c`(busy) · `w-d`(drained); 재조회는 `queryClient.refetchQueries({ queryKey: queryKeys.poolWorkers() })`로 일으킨다):
  - 세 모드 문구: `role="dialog"` 이름 「풀 용량 부족」, 본문·카드 제목이 R3 표와 같음(fixed req 1200 ach 800 n 2 → 「요청한 1,200 VU가 부하기 2대의 용량 합계 800 VU보다 많습니다.」, 「800 VU로 줄여 진행」+「권장」, 「1,200 VU 그대로 실행」; open·curve도 각 한 건). `workerCount: null` → 「요청한 1,200 VU가 용량 합계 800 VU보다 많습니다.」.
  - 카드: 줄여 진행 → `onReduce`(줄인 프로필) 1회 · 그대로 실행 → `onForce(conflict.profile)` · 취소·Esc → `onCancel`.
  - 표: 행 PC-A·PC-B 순(busy·drained 제외), 「PC-A · 3층 회의실」, 칸(접근 이름 `capacityInputAria`) 400·400, 「바꾼 뒤 합계 800 VU」. `capacity_vus: 0` 부하기 → 처음 값 1. 같은 호스트 이름 둘 → 이름에 worker_id가 붙음.
  - 칸 검사: 0·1,000,001·1.5·빈칸 → 「1 이상 1,000,000 이하의 정수」+버튼 막힘+「바꾼 뒤 합계 —」; 1·1,000,000은 통과; 바뀐 칸 없음 → 버튼 막힘.
  - 재조회 유지: PC-B 칸 800 입력 → 재조회 → 800 유지. 재조회에서 `w-a`가 busy → PC-A 행 사라짐; 새 유휴 `w-e` → 행 생김. 재조회 실패(데이터는 있음) → 표 그대로.
  - 「용량 바꾸고 다시 실행」: PC-B만 바꿈 → PATCH `w-b` `{capacity_override: 800}` 1회 → `onRetry(conflict.profile)` 1회. PATCH 미해결 동안 카드 둘·버튼 막힘, Esc 무시(`onCancel` 0회).
  - 일부 실패: PC-A·PC-B 둘 다 바꿈, `w-a` 200·`w-b` 500 → PATCH 순서 `w-a`→`w-b`, `onRetry` 0회, 「작업 실패: …」, 재조회(목 `w-a` override 반영) 뒤 PC-A는 바뀐 칸 아님·PC-B는 바뀐 칸.
  - 목록 첫 조회 실패 → `listError`, 유휴 0 → `noIdle`(표·버튼 없음). `stable: false`가 표에 있으면 `ephemeralHint`.
  - `pending: true` → 카드 둘·버튼 막힘, Esc 무시.
  - `conflict: null` → 아무것도 안 그리고 `/api/pool/workers` 요청 0회.
  - `[target]` 속성 요소 없음.
  - Modal: `restoreFocusTo`가 요소를 주면 닫은 뒤 그 요소에 초점, 없으면 기존 동작.
- [ ] **Step 2: RED** — `pnpm vitest run src/components/run/__tests__/CapacityConflictDialog.test.tsx` FAIL.
- [ ] **Step 3: 구현** — 시각은 목업 안 B″의 CSS(카드 테두리·권장 강조 `#eef2ff`/`#a5b4fc`·간격·표)를 기준으로 Tailwind 클래스로. 카드는 `<button>`.
- [ ] **Step 4: GREEN** + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 풀 용량 부족 팝업 컴포넌트 — 줄여 진행·그대로 실행·용량 조정 (usage-fixes 1)`.

### Task 4: 실행 설정(`RunDialog`)을 팝업으로

**Files:**
- Modify: `ui/src/components/run/RunDialog.tsx` (`:447-456` `poolConflict` 상태 → 훅, `:1392-1484` 바닥 `Callout` 삭제, `:950-959` 미리 알림, `:908` 간단 모드 곡선 카드의 `StageCurvePreview`는 Task 6)
- Modify: `ui/src/i18n/ko.ts` (`overHint`·`overHintOpen`·`overHintCurve` R9 문구; 쓰는 곳이 없어진 옛 키 삭제 — 키마다 `grep -rnE "capacityGuard\.<키>\b" ui/src`로 0건 확인)
- Modify: `ui/CLAUDE.md`·`ui/src/components/run/CLAUDE.md`의 409 줄여 진행·`mutation.reset()` 먼저 서술을 새 구조(`useCapacityConflict`, 보내는 동안 팝업 유지)로
- Test: `ui/src/components/run/__tests__/RunDialog.test.tsx`(`alertdialog` 10곳), `RunDialog.jennifer.test.tsx`(:453·:470)

**Interfaces:**
- Consumes: Task 2 `useCapacityConflict`, Task 3 `CapacityConflictDialog`.
- 배선: `const { conflict, cancel } = useCapacityConflict(mutation)`. 콜백 `onReduce(p) → startRun(p)`, `onForce(p) → startRun(p, true)`, `onRetry(p) → startRun(p)`, `onCancel → cancel()`. `pending = mutation.isPending || savingBaselines`. `restoreFocusTo` = 실행 버튼(footer) ref. `canSubmit`의 `!poolConflict` → `!conflict`.

- [ ] **Step 1: 기존 테스트 이동 + 새 테스트(실패)** — 기존 409 테스트의 `findByRole("alertdialog", …)` → `findByRole("dialog", { name: /풀 용량 부족/ })`, 버튼 이름을 새 문구로(「용량 무시하고 강행」→ 「N VU 그대로 실행」 등). 새 테스트:
  - 바닥 `role="alertdialog"` 없음.
  - 두 번째 409: 1차 409(req 20, ach 10) → 줄여 진행 → 2차 409(req 10, ach 6) → 팝업 문구에 6 → 그대로 실행 → 3차 요청 `profile.vus === 10`·URL `?force=true`.
  - 409 → 줄여 진행 요청 500 → 팝업 없음 + 기존 오류 `Callout`(메시지).
  - 취소 → 추가 요청 없음, 입력해 둔 VU 칸 값 그대로, 초점이 실행 버튼.
  - 미리 알림: 고정 VU가 유휴 용량을 넘으면 「… — 실행하면 줄여서 할지 그대로 할지 고르게 됩니다.」, 화면 텍스트에 「강행」 없음.
- [ ] **Step 2: RED** — `pnpm vitest run src/components/run/__tests__/RunDialog` FAIL.
- [ ] **Step 3: 구현** — 줄이기 인라인 계산 삭제(Task 2 함수가 대신).
- [ ] **Step 4: GREEN** + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 실행 설정의 풀 용량 부족을 가운데 팝업으로 (usage-fixes 1)`.
- [ ] **Step 6 (orchestrator): 목업 대조** — 워크트리 바이너리로 풀 모드 컨트롤러 + 풀 부하기 둘(`--capacity-vus 5`)을 띄워 실행 설정에서 VU 12 실행 → 팝업 스크린샷과 목업 안 B″ 스크린샷을 나란히 본다(카드·권장 강조·표·간격). 어긋나면 다음 task 전에 고친다.

### Task 5: 재실행 두 길

**Files:**
- Create: `ui/src/components/run/RerunCapacityGuard.tsx`
- Modify: `ui/src/pages/RunDetailPage.tsx:234,311`, `ui/src/pages/ScenarioRunsPage.tsx:233,503`
- Test: `ui/src/pages/__tests__/RunDetailPage.test.tsx`, `ui/src/pages/__tests__/ScenarioRunsPage.test.tsx`

**Interfaces:**
- Consumes: Task 2 `useCapacityConflict`, Task 3 `CapacityConflictDialog`, `useCreateRun` 반환값.
- Produces: `export function RerunCapacityGuard(props: { mutation: ReturnType<typeof useCreateRun>; onCreated: (runId: string) => void; restoreFocusTo?: () => HTMLElement | null }): JSX.Element | null` — `useCapacityConflict(mutation)`; 콜백 = `mutation.mutate({ ...mutation.variables!, profile: p, force: force || undefined }, { onSuccess: (run) => onCreated(run.id) })`(force는 `onForce`만 true; `scenarioId`·`env`·`label`은 variables 그대로), 취소 = `cancel()`. 각 페이지에서 **조건 없이** 최상위에 렌더(`terminal &&` 블록 안이 아님). 두 페이지 배너 조건 = `createRun.error && !(createRun.error instanceof PoolCapacityError)`. `restoreFocusTo` = 누른 재실행 버튼(목록은 누른 줄의 버튼을 ref로 기억).

- [ ] **Step 1: 실패하는 테스트**(두 페이지 각각):
  - 즉시 재실행 → 409 → `role="dialog"` 「풀 용량 부족」, 「재실행 실패」 배너 없음 → 그대로 실행 → 두 번째 POST `?force=true`·같은 `env`·`label`·원래 `profile` → 새 run 경로로 이동 → `role="dialog"` 없음(run 상세는 같은 컴포넌트가 살아 있어도).
  - 줄여 진행 → `profile.vus === achievable`.
  - 409 → 줄여 진행 → 2차 409(새 숫자) → 그대로 실행이 줄인 프로필로 force.
  - 409 → 줄여 진행 500 → 팝업 없음 + 「재실행 실패: …」 배너.
  - 취소 → POST 1회뿐·배너 없음.
  - 409 아닌 첫 실패(500)는 지금처럼 배너.
  - 팝업이 없을 때 페이지 렌더에서 `/api/pool/workers` 요청 0회.
- [ ] **Step 2: RED** — `pnpm vitest run src/pages/__tests__/RunDetailPage.test.tsx src/pages/__tests__/ScenarioRunsPage.test.tsx` FAIL.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: GREEN** + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 재실행 두 곳도 풀 용량 부족 팝업 (usage-fixes 1)`.

### Task 6: y축 K·M + 곡선 미리보기 단위

**Files:**
- Create: `ui/src/components/report/axisTick.ts`
- Modify: `ui/src/components/report/StatusDistribution.tsx:20` · `ui/src/components/report/LatencyHistogramChart.tsx:28` · `ui/src/components/report/TimeSeriesChart.tsx:55` · `ui/src/components/report/ActiveVuChart.tsx:60,93` · `ui/src/components/report/stair/StairBandChart.tsx:62`(왼쪽 축만) · `ui/src/components/compare/CompareTimeSeriesChart.tsx:33` · `ui/src/components/compare/CompareOverlaySection.tsx:9-14,51` · `ui/src/components/run/StageCurvePreview.tsx:35` · `ui/src/components/run/LoadModelFields.tsx:390` · `ui/src/components/run/RunDialog.tsx:908`
- Test: `ui/src/components/report/__tests__/axisTick.test.ts` + 해당 컴포넌트 기존 테스트 파일에 한 건씩

**Interfaces:**
- Produces: `export function formatAxisTick(v: number): string`(Global Constraints 규칙). recharts에 `tickFormatter={formatAxisTick}`.
- `CompareTimeSeriesChart`에 `compactY?: boolean`(기본 false), `CompareOverlaySection` 지표 표에서 `rps`·`errors`만 `compactY: true`.
- `StageCurvePreview`에 `unit?: string`(기본 `" rps"`); 두 사용처(`LoadModelFields.tsx:390`, `RunDialog.tsx:908`)가 `loadModel === "closed"`면 `" VU"`.

- [ ] **Step 1: 실패하는 테스트** — `formatAxisTick`: `999→"999"`·`1000→"1K"`·`1250→"1.25K"`·`12500→"12.5K"`·`999950→"999.95K"`·`1000000→"1M"`·`1050000→"1.05M"`·`3500000→"3.5M"`·`1200000000→"1.2B"`·`0.5→"0.5"`·`0→"0"`. `StatusDistribution` `{"200": 3500000}`·폭/높이 명시 → 눈금 글자에 `3.5M`, `3500000` 없음. `CompareTimeSeriesChart` `compactY` 없음 → 큰 값 눈금 그대로. `StageCurvePreview unit=" VU"` → 눈금에 `VU`. 간단 모드 곡선 카드(closed 곡선)의 미리보기 눈금에 `rps` 없음.
- [ ] **Step 2: RED** — `pnpm vitest run src/components/report/__tests__/axisTick.test.ts` 등 FAIL.
- [ ] **Step 3: 구현** — 적용 축만(spec R11). R12 축(ms·부하기 상태·인쇄·Jennifer)은 건드리지 않는다.
- [ ] **Step 4: GREEN** + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 건수·초당 값 그래프 y축 K·M 표기 (usage-fixes 1)`.

### Task 7 (orchestrator): 라이브 검증 + roadmap §B

**Files:**
- Modify: `docs/roadmap.md` (새 §B — `grep -n '^### B' docs/roadmap.md` 마지막 +1)

- [ ] **Step 1: 라이브** — 워크트리 바이너리로 풀 모드 컨트롤러(`--worker-mode pool`) + 풀 부하기 둘(`--capacity-vus 5`) + 빠른 응답기. US별:
  - US1: 실행 설정을 맨 위로 둔 채 VU 12 실행 → 팝업이 화면 가운데(사각형 실측), 뒤 화면 클릭 안 됨, Esc 취소 뒤 초점이 실행 버튼.
  - US2: run 상세·목록 즉시 재실행에서 같은 팝업 → 줄여 진행·그대로 실행·용량 바꾸고 다시 실행 셋 다 run 생성(`GET /api/runs/{id}` 프로필), 취소 뒤 초점이 누른 재실행 버튼.
  - US3: 세 길 × 모드(고정 VU·VU 곡선·도착률 고정·계단·유지 목표)에서 줄여 진행·그대로 실행·용량 바꾸고 다시 실행 → 프로필 값·`GET /api/pool/workers`의 `capacity_override` 확인(실행 설정 길은 다섯 모드 전부, 재실행 두 길은 각 길에서 고정 VU + 도착률 한 모드 이상).
  - 극단값: 요청 1,000,000 VU · 부하기 표 9행 · 긴 호스트 이름·메모(100자) · 창 폭 360px → 팝업 안 글·표·버튼 `scrollWidth ≤ clientWidth`, 팝업 안 스크롤.
  - US4: 요청 수백만 건 run(빠른 응답기 + 도착률 높게)의 리포트·실행 중·비교 화면에서 y축 눈금 사각형이 그래프 영역 밖으로 잘리지 않음(`getBBox().x ≥ 0`).
- [ ] **Step 2: roadmap §B** — (1) 다음 후보: 조각 2(부하기 시계 맞춤 + 「모든 부하기가 보고를 마친 초」), 실행 중 Jennifer 표시(트레이드오프: 5초마다 처음부터 다시 읽음·끝 지연·ADR-0066 개정) (2) 판단·비용·해소: R12 제외 축 · 도착률 `n < 유휴`일 때 합계·「PC 더 연결」 안내 어긋남(해소: 409에 셈한 부하기 id) · 스케줄러 용량 부족 무변경 · plan이 spec에 더한 것(`restoreFocusTo`·같은 호스트 이름 구분·재조회 실패 시 옛 데이터 유지) (6) 테스트 공백: 데스크톱 앱에서 팝업 미실측.
- [ ] **Step 3: 커밋** — `docs(usage-fixes): 조각 1 라이브 · roadmap §B (usage-fixes 1)`.
