# 요청별로 양을 다르게 보내기 B — 에디터 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 화면에서 흐름 나누기를 만들고 고친다. 흐름 추가·이름·순서·지우기, 스텝을 흐름 안팎으로 옮기기, 한 흐름에서만 뽑는 값 경고, 미리 실행 안내까지. YAML과는 양방향 그대로다.

**Architecture:** 모양을 바꾸는 편집은 모두 `store.ts`의 한 트랜잭션 함수(사본에 적용 → 다시 읽기 → 성공할 때만 반영)를 지난다. 비게 된 흐름과 손대지 않은 「새 요청」을 치우는 일도 그 안에서 한다. 아웃라인 카드·Inspector·확인 창은 이 액션만 부른다. 일부 흐름에만 있는 값은 `scanVars.ts`의 순수 함수 하나가 정하고 세 화면이 읽는다.

REVIEW-GATE: APPROVED

**Tech Stack:** TypeScript·React·Zustand·Zod·`yaml` Document API·dnd-kit·Tailwind·Vitest. Rust·proto·migration은 바뀌지 않는다.

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — B = **R9** · 「보안」의 미리 실행 안내. 실행 창(C)·리포트(D)·모니터(E)는 범위 밖.

**시각 기준:** `docs/superpowers/mockups/2026-12-23-mix-editor.html`(사용자 승인 2026-12-23). 문구·색·간격은 이 파일이 정한다. 아래 「plan이 정한 것」에 적은 것만 다르다.

## 사용자 스토리 (US) — spec에서 그대로, B가 맡는 부분

- **US1**: QA가 마감이 가까워지면 구매 요청만 급증하는 서비스를 시험하려고 시점마다 요청별 횟수(또는 전체 RPS와 비율)를 적어 실행하면 — 성공하면 대상 서버에 온 요청이 적은 대로 늘고 줄며, 목록 조회는 그대로인데 구매만 늘어난 것을 본다.
- **US3**: QA가 구매 전에 배당률 조회가 꼭 필요한 것처럼 순서가 있는 서비스에서 요청별 숫자만 적으면 — 성공하면 순서를 지키면서 적은 숫자대로 나간 것을 본다. 만들 수 없는 숫자면 실행하기 전에 어느 시점이 왜 안 되는지 본다.

B에서는 두 스토리의 앞부분을 맡는다: QA가 YAML 없이 화면에서 「목록만 보는 흐름」과 「배당률 → 구매 흐름」을 만들고, 짝 이유를 풀 「이 요청만 보내는 흐름」을 더하고, 미리 실행으로 흐름마다 결과를 본다. 숫자를 적는 화면은 C다.

## Global Constraints

- **`mix`가 없는 시나리오는 그대로**: YAML 바이트, 아웃라인 행, 끌기 판정, Inspector가 바뀌지 않는다. 예외 둘 — 추가 단추 줄에 「+ 흐름 나누기(mix)」와 안내 한 줄, 미리 실행 결과의 스텝 이름.
- **모양 편집은 트랜잭션**: 다시 읽기가 실패하면 `doc`·`model`·`yamlText`가 하나도 바뀌지 않는다. `yamlError !== null`이면 액션은 아무 일도 하지 않고, 새 입력칸·단추는 `disabled`다.
- **문구는 `ko.ts`**(aria 포함). 낱말: 「흐름」(「갈래」 금지) · 「목표」(「받은」 금지) · 화면 문구에 「로그인」 금지. 조사는 `i18n/josa.ts`의 `josa()`.
- **이름은 끝까지 보인다**: 줄이는 자리는 `truncate` + `title`, 문장 속 이름은 `overflow-wrap: anywhere`. 이름을 늘어놓는 문장은 셋까지 적고 「 외 n개」.
- 색은 토큰으로: `#6366f1`=accent-500 · `#4f46e5`=600 · `#4338ca`=700 · `#3730a3`=800 · `#a5b4fc`=300 · `#c7d2fe`=200 · `#eef2ff`=50. 노란 경고는 기존 amber 짝.
- 변명 주석 금지(working-rules §7).
- **코드 편집은 Edit·Write 도구로 한다.** 셸로 고치면 `tdd-guard`·`spec-review-guard`·자동 포맷이 돌지 않는다. `tdd-guard` 때문에 **테스트 편집이 먼저**다.
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1`). task마다 `cd ui && pnpm lint && pnpm test && pnpm build`가 녹색인 커밋 하나. 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.
- 회귀를 막는 테스트는 되돌려 확인한다(고의로 되돌림 → 실패 → 원복 → 통과). 아래에 「되돌려 확인」으로 표시했다.

## 사용자가 정한 것 (2026-12-23, 다시 묻지 않는다)

1. 흐름에 하나 남은 스텝도 밖으로 뺄 수 있다. 비게 된 흐름은 함께 없어지고 끄는 동안 미리 알린다. if·loop는 지금처럼 못 뺀다.
2. 흐름 나누기 전체 지우기는 「취소 / 스텝은 남기기 / 스텝까지 모두 지우기」로 묻는다.
3. 미리 실행 결과 줄에 스텝 이름을 늘 보인다.

## spec·목업에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- **손대지 않은 「새 요청」** = http · 이름 `새 요청` · GET · URL 빈 칸 · 그 밖의 칸(헤더·본문·끈 줄·검사·추출·대기·제한 시간·문자셋·실패 응답 칸)이 모두 비었고 고치던 초안도 없음. 흐름 화면이 만드는 스텝만 이 모양이다(맨 위 「+ HTTP 스텝」은 지금처럼 `Step n`·`/`). 이런 스텝만 자동으로 없애거나 묻지 않고 지운다.
- **접힘은 흐름 번호가 아니라 이름으로 기억한다**(이름은 유일). 순서나 이름을 바꿔도 접힘이 남는다 — 목업은 초기화했다. 접힌 흐름 안 스텝을 고르면(변수 패널·칩에서 이동) 그 흐름을 편다.
- **이름 오류는 적는 동안 바로 보인다**(목업은 칸을 떠날 때). 칸을 떠날 때 줄이 늘면 아래 단추를 누른 클릭이 빗나간다. 올바른 이름만 칸을 떠날 때 저장한다.
- 쓸 수 없는 글자의 오류 글: 「쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다」.
- 「이 요청만 보내는 흐름」의 이름은 스텝 이름에서 금지 글자를 빼고, 「만」과 겹침 번호까지 100자에 들게 줄인다. 남는 글자가 없으면 「흐름 n」.
- **너그러운 참조의 경고 글을 나눈다**: 값이 조건·본문 검사에만 쓰이면 스텝이 멈추지 않으므로 「다른 흐름을 실행한 반복에서는 빈 값으로 판정합니다」로 적는다.
- 일부 흐름 경고는 준비 스텝의 참조와 추출 순서(흐름 앞이냐 뒤냐)를 따지지 않는다. 기존 「정의안됨」 판정과 같은 넓이다. 신뢰도 등급에도 넣지 않는다.
- 분기 변수(`{{분기.변수}}`)는 「분기」 배지를 남기고 안내 줄만 더한다(목업에는 분기 변수가 없다).
- **접힌 흐름에도 놓을 수 있다**: 머리에 놓으면 그 흐름 끝에 들어간다. 흐름 나누기 카드는 머리(바로 앞에 놓기)와 바닥(바로 뒤에 놓기) 두 자리로 센다.
- 「이 스텝을 밖으로 빼면 이 흐름은 없어집니다」는 끄는 동안 그 흐름의 추가 단추 줄 자리에 대신 보인다(목업은 머리 아래에 끼운다). 줄을 끼우면 행이 밀려 놓을 자리가 바뀐다.
- 끄는 동안의 흐름 나누기 미리보기는 머리 한 줄과 「흐름 n개」다. 50개를 다 그리지 않는다.
- **미리 실행 개수**: 횟수가 정해진 시나리오는 「요청 m개」(정해진 횟수의 반복은 곱해서 센다). 조건(if)이나 조건 반복 때문에 달라질 수 있으면 가장 적게 나갈 때의 수로 「요청 m개 이상」, 그 수가 0이면 개수를 뺀다. 조건 반복이 최대 횟수에 닿으면 그 흐름의 남은 스텝과 흐름 나누기 뒤 스텝을 보내지 않으므로(`crates/engine/src/trace.rs`의 `ended_by_loop`) 첫 회차까지만 센다. 요청이 중간에 실패하는 경우는 따지지 않는다. 데이터셋을 차례로 돌면 앞에 「행마다 」를 붙이고 준비 요청을 빼고 센다. 센 수가 「최대 요청 수」보다 크면 「최대 요청 수보다 많아 뒤쪽 흐름은 실행되지 않을 수 있습니다」를 노란 글로 보인다. 데이터셋을 차례로 돌 때는 데이터셋 칸의 안내가 이 일을 하므로 겹쳐 보이지 않는다. 그 안내는 지금처럼 칸을 펼쳤을 때만 보이고, 숫자는 가장 적은 수여도 「예상 요청 수 n개」로 적힌다.
- 한 흐름에서만 뽑는 이름을 동시 실행의 분기도 뽑으면 변수 패널에는 그 이름의 줄이 없다(지금 규칙). 그때 경고는 아웃라인과 Inspector에만 보인다.
- 흐름·흐름 나누기·하나뿐인 스텝을 지우면(묻지 않고 지운 때도) 누른 단추가 사라진다. 초점은 Inspector에 「+ 흐름 추가」가 남아 있으면 그것, 없으면 아웃라인 추가 줄의 「+ HTTP 스텝」으로 간다. 취소면 누른 단추로 돌아간다.
- 되돌릴 수 없는 요청 안내에는 GET·HEAD·OPTIONS가 아닌 본 스텝 요청만 적는다. 준비 요청은 목업처럼 뺀다.
- **`Modal` 겹침**: 넓게 보기에서는 Inspector가 이미 창 안이라 확인 창이 겹친다. 지금은 Esc 한 번에 둘 다 닫히므로 맨 위 창만 키를 받게 고친다.

## Review Focus

1. **스텝 이름이 100자이거나 제어 문자가 든 채 「이 요청만 보내는 흐름 추가」**: 이름 규칙에 걸려 단추를 눌러도 아무 일이 없다 → Task 1 `only_flow_name_fits_the_rules`.
2. **넓게 보기에서 지우기 확인 창에 Esc**: 상세 창까지 닫혀 하던 일을 잃는다 → Task 5 `escape_closes_only_the_top_modal`.
3. **흐름 나누기가 목록 맨 아래일 때 그 뒤에 놓기**: 가장 가까운 줄이 마지막 흐름의 스텝이라 흐름 안으로 들어간다 → Task 2 `mix_has_a_head_and_a_foot_target`.
4. **손으로 쓴 YAML(주석·`[ ]` 표기)의 스텝을 옮기기**: 주석이 사라지거나 파일이 깨진다 → Task 1 `moving_keeps_comments_and_flow_style_yaml`.
5. **흐름이 많아 최대 요청 수(기본 50)를 넘는 미리 실행**: 결과의 잘림 안내만으로는 어느 흐름이 돌지 않는지 미리 알 수 없다 → Task 6 `warns_when_flows_exceed_the_cap`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `ui/src/scenario/flows.ts`(새) | 흐름 이름 규칙·이름 짓기·손대지 않은 요청 판정 | 1 |
| `ui/src/scenario/{model,yamlDoc,store}.ts` | 흐름 편집, 잠금 걷기, 트랜잭션, 화면 신호 | 1 |
| `ui/src/scenario/{dropRules,reorder}.ts` | 흐름 밴드, 놓을 자리 | 2 |
| `ui/src/scenario/scanVars.ts`·`components/scenario/VariablesPanel.tsx` | 일부 흐름에만 있는 값 | 3 |
| `ui/src/components/scenario/{MixCard,FlowNotice}.tsx`(새)·`FlowOutline.tsx`·`EditorShell.tsx` | 카드·접기·추가·끌기·알림 | 4 |
| `ui/src/components/scenario/{MixInspector,FlowDeleteDialog,FlowStrip,inspectorParts}.tsx`(새)·`Inspector.tsx`·`components/Modal.tsx` | 흐름 고치기·확인 창·실행하는 곳 | 5 |
| `ui/src/components/scenario/{TestRunSection,TestRunPanel}.tsx` | 안내·개수·이름 | 6 |
| `ui/src/i18n/ko.ts` | 문구(쓰는 task에서) | 1–6 |

줄번호는 HEAD `2f3d86db` 기준이다. 앞 task가 밀어 놓으므로 `grep -n`으로 다시 찾는다.

---

### Task 1: 흐름을 만들고 고치는 편집 (문서·store)

**Files:**
- Create: `ui/src/scenario/flows.ts`, `ui/src/scenario/__tests__/flows.test.ts`, `ui/src/scenario/__tests__/mixEdit.test.ts`
- Modify: `ui/src/scenario/model.ts`(`checkFlows`가 `flowNameIssue` 사용, 새 헬퍼), `ui/src/scenario/yamlDoc.ts`(`Edit`·`applyEdit`·`bandSeqPath`·`moveStepSection`), `ui/src/scenario/store.ts`, `ui/src/i18n/ko.ts`
- Test(뒤집힘): `ui/src/scenario/__tests__/store.editGate.test.ts:87-181`의 `shape_edits_in_mix_are_noops` → 같은 편집이 **먹는다**로 바꾼다. 예외 하나: `moveStepToSection mix`는 계속 아무 일이 없다(준비에는 http만 들어간다)

**Interfaces — Produces:**

```ts
// flows.ts (model.ts를 import하지 않는다 — model.ts가 이 파일을 쓴다. Step은 import type만.
// MAX_FLOWS·MAX_FLOW_NAME_CHARS도 여기로 옮기고 model.ts가 다시 내보낸다)
export type FlowNameIssue =
  | { kind: "empty" } | { kind: "long" } | { kind: "forbidden" } | { kind: "dup"; other: number }; // other = 0부터
/** `others` = 견줄 이름과 그 번호. 파서는 앞 흐름만, 입력칸은 자기를 뺀 전부를 넘긴다. */
export function flowNameIssue(others: ReadonlyArray<{ index: number; name: string }>, value: string): FlowNameIssue | null;
export function uniqueFlowName(taken: ReadonlyArray<string>, base: string): string;      // "흐름 3" → "흐름 3 2"
export function onlyFlowName(taken: ReadonlyArray<string>, stepName: string): string;    // "구매하기만"
export function isUntouchedRequest(step: Step): boolean;                                 // 초안은 보지 않는다
// model.ts
export function isTopPlace(steps: ReadonlyArray<Step>, stepId: string): boolean;         // 맨 위이거나 흐름 바로 아래
export function flowIndexOf(steps: ReadonlyArray<Step>, stepId: string): number | null;  // 어느 깊이든 든 흐름 번호
// store.ts
type FlowStepKind = "http" | "loop" | "if" | "parallel";
type FlowNotice = { kind: "flowGone"; name: string } | { kind: "mixGone" } | { kind: "onlyFlowAdded"; name: string };
flowNotice: FlowNotice | null;  clearFlowNotice(): void;
type FlowFocus = { kind: "name"; index: number } | { kind: "afterDelete" };
flowFocus: FlowFocus | null;    requestFlowFocus(f: FlowFocus | null): void; // name이면 mix도 고른다
foldedFlows: ReadonlyArray<string>;  setFoldedFlows(names: ReadonlyArray<string>): void;
addMix(): string | null;                                            // 새 mix id
addFlow(): number | null;                                           // 새 흐름 번호
addStepInFlow(flowIndex: number, kind: FlowStepKind): string | null;
addOnlyFlow(stepId: string): string | null;                         // 복사한 스텝의 새 id
renameFlow(index: number, name: string): void;
moveFlow(index: number, toIndex: number): void;
removeFlow(index: number): void;                                    // 마지막이면 mix까지
dissolveMix(): void;                                                // 스텝은 남기기
isUntouched(stepId: string): boolean;                               // isUntouchedRequest && 초안 없음
```

- [x] **Step 1: `flows.test.ts` — 실패 테스트**
  - `name_rules_match_the_parser`: 빈 글·공백·U+3000 → `empty` · 100자 → null, 101자 → `long`(이모지 100개도 null) · `"a\u202eb"` → `forbidden` · 다른 흐름과 같음 → `{kind:"dup", other}` · 견줄 이름이 없으면 null.
  - `parser_reports_a_duplicate_once`: 흐름 `[A, A]` → 파서 오류가 정확히 하나이고 「1번째와 2번째」. **되돌려 확인**: 파서가 이름 전부를 넘기면 둘이 되어 실패.
  - `only_flow_name_fits_the_rules`: `구매하기` → `구매하기만` · 겹치면 `구매하기만 2` · 100자 이름 → 100자 이하이고 「만」으로 끝남 · 100자 이름을 두 번 → 둘 다 100자 이하이고 서로 다름 · 제어 문자만 든 이름 → `흐름 n`. 모든 결과가 `flowNameIssue`에서 null.
  - `untouched_request_is_exact`: 새 요청 → true. 이름·메서드·URL·헤더·본문·끈 헤더·검사·추출·`think_time`·`timeout_seconds`·`response_charset`·`failure_fields`를 하나씩 바꾼 표 → 모두 false. loop → false.
- [x] **Step 2: `mixEdit.test.ts` — 실패 테스트**(픽스처마다 `model !== null`을 먼저 단언)
  - `add_mix_seeds_two_blank_flows`: 이름 `하는 일`, 흐름 `흐름 1`·`흐름 2`, 각각 손대지 않은 요청 하나, `steps` 끝. 이미 있으면 null이고 `yamlText` 그대로.
  - `add_flow_picks_a_free_name`: 흐름 `[A, 흐름 3]`에서 → `흐름 3 2`. 50개면 null.
  - `add_step_in_flow_seeds_each_kind`: 네 종류 모두 모델이 읽히고 컨테이너의 첫 요청은 손대지 않은 요청이다.
  - `only_flow_copies_with_a_new_id`: 추출·검사·주석까지 복사, id만 다름, 원본 그대로, 알림 `onlyFlowAdded`.
  - `rename_reorder_remove`: 각각 YAML에 반영. 마지막 흐름을 지우면 `mix`가 없다. 잘못된 이름으로 `renameFlow` → 아무것도 안 바뀜.
  - `last_step_out_drops_the_flow`: 흐름의 하나뿐인 스텝을 밖으로 → 흐름이 없어지고 알림 `flowGone`. 흐름이 하나였으면 `mix`도 없어지고 `mixGone`, 스텝은 놓은 자리에 남음. 「준비로」(`moveStepToSection`)도 같다.
  - `blank_request_leaves_when_a_step_arrives`: 새 요청 하나뿐인 흐름에 다른 스텝을 옮겨 넣으면 새 요청이 사라진다. 「+ HTTP 스텝」으로 더할 때와 같은 흐름 안에서 순서를 바꿀 때는 남는다. 새 요청에 본문 검사 초안이 있으면 남는다.
  - `selection_never_points_at_a_gone_step`: 치워진 새 요청·지운 흐름 안 스텝·저절로 없어진 `mix`가 골라져 있었으면 `selectedStepId`가 null.
  - `dissolve_keeps_touched_steps_in_order`: 앞 스텝 → 흐름 1의 스텝 → 흐름 2의 스텝 → 뒤 스텝. 손대지 않은 요청은 버림.
  - `moving_keeps_comments_and_flow_style_yaml`: 스텝 사이 주석과 **흐름 첫 스텝 위 주석**이 남고(하나뿐인 스텝을 뺄 때, `dissolveMix`), `flows: [{name: A, steps: [...]}, …]`로 쓴 파일에서 옮긴 결과도 다시 읽힌다.
  - `failed_edit_changes_nothing`: 규칙에 어긋나는 옮기기(loop를 흐름 안 loop 속으로) → 편집 앞뒤의 `serializeDoc(doc)` 글자와 `model`·`yamlText`가 같다(참조만 견주면 제자리에서 고쳐도 통과한다). **되돌려 확인**: `applyEdit`를 사본이 아닌 원본에 하면 실패.
  - `select_unfolds_the_flow`: 접힌 흐름 안 스텝을 `select` → `foldedFlows`에서 빠진다. 접힌 흐름의 이름을 바꾸면 새 이름으로 남고, 지운 흐름의 이름은 빠진다(YAML 창에서 지운 것도).
- [x] **Step 3: 실패 확인** — `cd ui && pnpm test mixEdit flows.test store.editGate` → 새 테스트 실패.
- [x] **Step 4: 구현**
  - `yamlDoc.ts` `Edit`에 더하기: `addMix` · `addFlow` · `copyStepToNewFlow`(노드 복제 → `reissueStepNode`) · `renameFlow`(`plainScalar`) · `moveFlow` · `removeFlow` · `dissolveMix{skipIds}` · `addStepInFlow` · `pruneEmptyFlows`(빈 흐름을 지우고, 흐름이 없으면 `mix`까지). 목록 첫 항목 위 주석은 `YAMLSeq.commentBefore`에 붙으므로, 첫 스텝을 빼거나 `mix`를 풀 때 그 스텝 노드의 `commentBefore`로 옮긴다. **흐름에서 빼는 때만** — 다른 목록에 적용하면 `mix` 없는 시나리오의 YAML이 바뀐다. `bandSeqPath`에 `/^flow_(\d+)$/` → `[...p, "flows", i, "steps"]`. `moveStepSection`은 흐름 바로 아래 스텝(경로 길이 6, `path[2] === "flows"`)도 받는다.
  - `store.ts`: `commitEdits(set, get, edits: Edit[], opts?: {notice?: boolean}): boolean`가 사본에 차례로 적용 → `pruneEmptyFlows` → 다시 읽기 → 성공할 때만 반영(+ `pruneBodyDrafts`·`pruneFailureFieldDrafts`, 없어진 이름을 `foldedFlows`에서 빼기, 없어진 스텝이면 `selectedStepId`를 같은 `set`에서 비우기). `notice`면 앞뒤 흐름 이름을 견줘 알림을 정한다. `reparentStep`·`moveStepToSection`(이 둘만 `notice`)·`removeStep`(흐름 안일 때)과 새 액션이 이것을 쓴다. 손대지 않은 요청은 옮기기 앞에서 id를 구해 `removeStep` 편집으로 뒤에 붙인다.
  - `lockedByMix`와 부르는 곳을 모두 지운다. 확인: `grep -c lockedByMix ui/src/scenario/store.ts` → 지금 13, 뒤 0. Inspector의 잠금은 Task 5까지 남아 화면은 그대로다.
  - 새 액션을 파일 끝 `actions` 묶음에도 등록하고, 새 상태는 `INITIAL`에 넣는다. `loadFromString`은 셋을 비운다.
  - `ko.editor`: `mixDefaultName: "하는 일"` · `flowDefaultName(n)` · `newRequestName: "새 요청"` · `newLoopName: "새 반복"` · `newIfName: "새 조건"` · `newParallelName: "새 동시 실행"`.
- [x] **Step 5: 통과 확인** — Step 3 명령 → 통과. 이어서 UI 게이트.
- [x] **Step 6: 커밋** — `feat(ui): 흐름 나누기를 화면에서 고치는 편집 (request-mix B)`

---

### Task 2: 끌어 놓기 규칙

**Files:**
- Modify: `ui/src/scenario/dropRules.ts`, `ui/src/scenario/reorder.ts`
- Test: `ui/src/scenario/__tests__/dropRules.mix.test.ts`(새), `ui/src/scenario/__tests__/dropRules.test.ts:295-321`(끌 수 없다던 묶음을 새 규칙으로)

**Interfaces — Produces:** 밴드 `{ parentId: mix.id, band: "flow_{i}" }`.

```ts
// dropRules.ts
export type DropItem = { id: string; top: number; height: number; isContainer: boolean };
/** 카드 하나를 두 자리로 — id는 `{mixId}#head`·`{mixId}#foot`. ULID와 `band:`에는 `#`이 없다. */
export function mixDropItems(id: string, top: number, height: number, bandPx: number): DropItem[];
export type MixPart = { mixId: string; part: "head" | "foot" };
export function parseMixPart(id: string): MixPart | null;
/** 고른 자리를 dnd-kit의 over id와 half로. half는 머리면 늘 above, 바닥이면 늘 below. */
export function mixDropTarget(
  steps: ReadonlyArray<Step>, activeId: string, p: MixPart,
): { overId: string; half: "above" | "below" };
```

- [x] **Step 1: 실패 테스트**
  - `flow_bands_accept_top_level_kinds`: http·loop(안에 if)·if(안에 loop)·parallel을 흐름에 놓을 수 있다. `mix`는 맨 위 말고 어디에도 못 놓는다(준비·흐름·loop 포함).
  - `containers_in_a_flow_act_like_top`: 흐름 바로 아래 loop가 http만 든 if를 받는다. 한 단계 더 안쪽은 http만.
  - `a_lone_step_may_leave_its_flow`: 흐름의 하나뿐인 스텝 → 맨 위·다른 흐름·(http면) 준비가 합법. loop·if·분기의 하나뿐인 스텝은 지금처럼 자기 밴드만. **되돌려 확인**: 흐름 예외를 빼면 실패.
  - `folded_flow_header_appends`: `resolveDrop(steps, id, dropId({parentId: mix, band: "flow_1"}), null)` → `index` = 그 흐름의 스텝 수. 빈 else·빈 준비는 지금처럼 0.
  - `mix_has_a_head_and_a_foot_target`: 높이 600인 카드에서 바닥 근처 Y → `foot`, 마지막 흐름의 스텝 근처 Y → 그 스텝.
  - `drops_land_right_beside_the_mix`: 맨 위가 `[s8, s9, mix, s14, s15]`일 때 넷을 각각 머리·바닥에 놓은 여덟 경우와 흐름 안 스텝의 두 경우를 `mixDropTarget` → `resolveDrop` → 옮긴 뒤 순서까지 이어서 단언: 머리면 늘 `mix` 바로 앞, 바닥이면 늘 바로 뒤. **되돌려 확인**: over를 늘 `mix`로 두면 여덟 중 넷이 틀린다.
  - `flows_do_not_change_other_bands`: `mix` 없는 기존 픽스처의 `enumerateBands`·`legalTargetBands` 결과가 그대로(기존 테스트가 지킨다 — 무수정 통과).
- [x] **Step 2: 실패 확인** — `cd ui && pnpm test dropRules reorder`.
- [x] **Step 3: 구현** — `enumerateBands`·`subtreeIds`에 `mix` 갈래. `bandAccepts`는 부모가 `mix`면 `dragged.type !== "mix"`, `mix` 끌기는 맨 위만, 「부모가 맨 위인가」는 `isTopPlace`. `legalTargetBands`의 `isInMix` 조기 반환을 지우고 `min1Source`에서 `flow_` 밴드를 뺀다. `resolveDrop`의 놓을 자리 index는 `bandChildren(...)?.length ?? 0`.
  - `mixDropTarget`의 over: 같은 밴드에서는 `resolveDrop`이 half를 버리고 over의 index로 옮기므로 방향을 따진다. 끄는 스텝이 맨 위에 있고 `mix`보다 위면 머리 → `mix`의 앞 형제, 바닥 → `mix`. 아래면 머리 → `mix`, 바닥 → `mix`의 뒤 형제. 다른 밴드에서 오면 늘 `mix`. 끄는 것이 `mix` 자신이면 두 자리로 나누지 않고 지금 컨테이너처럼 하나로 센다.
- [x] **Step 4: 통과 확인 + UI 게이트**
- [x] **Step 5: 커밋** — `feat(ui): 스텝을 흐름 안팎으로 끌어 놓는 규칙 (request-mix B)`

---

### Task 3: 일부 흐름에만 있는 값

**Files:**
- Modify: `ui/src/scenario/scanVars.ts`, `ui/src/components/scenario/VariablesPanel.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/scenario/__tests__/scanVars.mix.test.ts`(새), `ui/src/components/scenario/__tests__/VariablesPanel.mix.test.tsx`(새)

**Interfaces — Produces:**

```ts
// scanVars.ts
export type PartialFlowVar = {
  name: string;                                   // "ticket" 또는 "분기.변수"
  flows: string[];                                // 값을 뽑는 흐름 이름, 문서순
  refs: { stepId: string; strict: boolean }[];    // 값이 없을 수 있는 참조만, 문서순
};
export function partialFlowVars(scenario: Scenario): PartialFlowVar[];   // mix 없으면 []
// ko.editor
flowNames(names: ReadonlyArray<string>): string;  // 「A」·「B」·「C」 외 2개
```

- [x] **Step 1: 실패 테스트 — 순수 함수**
  - `outside_ref_of_a_one_flow_value`: 「구매」만 뽑는 `ticket`을 흐름 뒤 스텝이 씀 → `flows: ["구매"]`, 그 스텝, `strict: true`.
  - `other_flow_ref`: 다른 흐름이 씀 → 그 스텝만. 같은 흐름 안에서 쓰는 것은 없음.
  - `clean_when_every_flow_extracts` · `clean_when_declared` · `clean_when_setup_or_outside_extracts`(셋 다 `[]`).
  - `lenient_refs_are_not_strict`: if·elif·while 조건과 본문 검사만 쓰면 `strict: false`. 같은 스텝이 URL에도 쓰면 true.
  - `branch_values_use_their_namespace`: 흐름 안 동시 실행의 `{{b.v}}`를 밖에서 쓰면 이름 `b.v`. 분기 안에서 자기 `{{v}}`를 쓰는 것은 문제가 아니다.
  - `values_no_flow_extracts_are_left_to_undefined`: 아무도 뽑지 않는 이름은 여기 없다(「정의안됨」이 맡는다).
- [x] **Step 2: 실패 테스트 — 패널**
  - 「추출됨」 자리에 「일부 흐름만」(amber 배지)과 안내 「「구매」 흐름에서만 값이 생깁니다. 「구매 내역」에서 쓰고 있습니다.」 — 기대값은 `ko` 함수가 아니라 글자 그대로.
  - 흐름 5개 → 셋 + 「 외 2개」. 분기 변수 행은 「분기」 배지를 남기고 안내만 더한다. 문제없는 변수 행은 그대로.
- [x] **Step 3: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test scanVars VariablesPanel`. 참조 훑기는 `buildVarRefIndex`와 같은 자리를 본다(조건 피연산자 포함). `collectRequestRefs`에 있으면 `strict`. 판정은 패널에서 `useMemo` 한 번, `varRows.ts`는 고치지 않는다(`trust.ts`·`condVarHint.ts`도 쓴다).
- [x] **Step 4: UI 게이트 + 커밋** — `feat(ui): 일부 흐름에서만 생기는 값을 변수 패널에서 알림 (request-mix B)`

---

### Task 4: 아웃라인 카드

**Files:**
- Create: `ui/src/components/scenario/MixCard.tsx`, `ui/src/components/scenario/FlowNotice.tsx`
- Modify: `ui/src/components/scenario/FlowOutline.tsx`, `ui/src/components/scenario/EditorShell.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/components/scenario/__tests__/FlowOutline.mix.test.tsx`(새), `ui/src/components/scenario/__tests__/EditorShell.mix.test.tsx`(새). 뒤집힘: `FlowOutline.test.tsx:870-910`(`mix_row_truncates_with_title`), `mixViews.test.tsx`(아웃라인 요약)

**Interfaces — Consumes:** Task 1의 액션·신호, Task 2의 `mixDropItems`·`parseMixPart`·`mixDropTarget`, Task 3의 `partialFlowVars`.
**Produces:** `MixCard({ step, header, renderFlowSteps, drag, warnFlows, onOpenFlowName })` — 줄 그리기는 `renderFlowSteps(index)`로 받는다(`OutlineRow`를 import하면 순환). `FlowNotice()`는 props가 없다. 이름 칸은 `data-flow-name="{i}"`(Task 5가 단다).

- [x] **Step 1: 실패 테스트 — 카드**
  - 머리 「⑂ 흐름 나누기」+이름, 「반복할 때마다 하나만 실행」, 흐름마다 이름·「요청 n개」, 안의 스텝 행이 모두 보인다. 「YAML에서 고칩니다」는 없다.
  - 접기: ▾ 단추(`aria-label` 「구매 접기」, `aria-expanded`) → 행이 사라지고 「구매 펼치기」. 「모두 접기」 ↔ 「모두 펼치기」, 흐름 하나면 이 단추가 없다.
  - 접힌 흐름 안에 ⚠가 보였을 스텝(URL 빈 칸·일부 흐름 값·반복 경고)이 있으면 이름 옆 ⚠ 「이 흐름 안에 확인할 스텝이 있습니다」. 펴면 없다.
  - 「+ HTTP 스텝」 → 그 흐름 끝에 새 요청, 선택됨. 「▾」(aria 「구매에 다른 스텝 넣기」) → 세 항목, Esc·바깥 클릭으로 닫힘.
  - 「+ 흐름 추가」 → 맨 아래 새 흐름, `mix`가 골라지고 그 이름 칸에 초점(`requestFlowFocus`). 넓게 보기에서는 상세 창도 열린다. 50개면 비활성 + 「흐름은 50개까지 둘 수 있습니다.」.
  - 추가 줄: `mix`가 없으면 「+ 흐름 나누기(mix)」와 「흐름 나누기는 사용자마다 다른 일을 하게 할 때 씁니다. 예: 목록만 보는 사용자와 구매까지 하는 사용자」. 있으면 비활성 + 「흐름 나누기는 시나리오에 하나만 둘 수 있습니다. 흐름을 더하려면 「+ 흐름 추가」를 누르세요.」. 기존 `containerCaption`은 남는다.
  - 행 ⚠: 일부 흐름 값을 쓰는 행(if·loop 포함)에 「ticket 값이 없는 반복이 있습니다」. URL이 비었으면 URL 경고, loop에 이미 ⚠가 있으면 그것이 먼저.
  - `yamlError`가 있으면 흐름 단추가 모두 비활성, 접기는 된다.
- [x] **Step 2: 실패 테스트 — EditorShell**
  - 흐름 이름을 누르면 `mix`가 골라지고 `[data-flow-name="1"]`에 초점(이 task에서는 테스트가 그 속성을 가진 입력을 화면에 넣어 확인, Task 5에서 실물로 바꾼다). 넓게 보기에서도 창이 열린 **뒤** 초점이 그 칸에 있다. 칸을 찾았든 못 찾았든 신호는 한 번 쓰고 지운다(남으면 나중에 창을 열 때 초점을 빼앗는다).
  - 알림: `flowNotice`가 서면 `role="status"`로 「「구매」 흐름은 스텝이 없어 함께 없앴습니다」, 4.2초 뒤 사라짐. 같은 알림이 다시 와도 4.2초를 새로 센다. 알림이 없으면 요소도 없다(다른 테스트의 `getByRole("status")`가 겹치지 않게).
  - 접힌 흐름 안 스텝으로 이동(변수 패널) → 펴지고 `scrollIntoView`가 그 행에서 불린다.
- [x] **Step 3: 실패 확인** — `cd ui && pnpm test FlowOutline EditorShell mixViews`.
- [x] **Step 4: 구현**
  - `OutlineRow`에 `mix` 갈래: 외곽 wrapper = sortable 노드 + `MixCard`. 흐름 안 행은 `depth={0}`, `band={{parentId: mix.id, band: "flow_i"}}`, 자기 `SortableContext`. `mixLocked`를 지운다. 흐름 안 행은 준비 행처럼 `data-step-id`를 늘 단다.
  - 끌기: 접힌 흐름 머리는 끄는 동안만 `useDroppable({ id: dropId(band) })`. 충돌 후보를 만들 때 `mix`는 `mixDropItems`로 두 개, 고른 뒤 `parseMixPart` → `mixDropTarget`이 준 id와 half를 쓴다. 하나뿐인 스텝을 끄는 동안 그 흐름의 추가 단추 줄 자리에 「이 스텝을 밖으로 빼면 이 흐름은 없어집니다」(높이가 바뀌지 않게). 다른 밴드에서 온 스텝이 흐름 위에 있으면 바탕 accent-50·왼쪽 선 accent-500. `OutlineRowPreview`의 `mix`는 머리 + 「흐름 n개」.
  - 일부 흐름 값은 `FlowOutline`에서 한 번 계산해 `RowView`에 `partialVars: ReadonlyMap<string, string[]>`(스텝 id → 변수 이름)로 흘린다.
  - `EditorShell`: `FlowNotice`를 한 번 마운트(`fixed` 아래 가운데, `z-[60]` — `Modal`은 z-50). `flowFocus`는 `EditorShell`의 effect가 처리한다 — `Modal`이 열릴 때 패널에 초점을 주거나 닫힐 때 되돌린 뒤에 돌아야 하기 때문이다. `afterDelete`는 `[data-flow-add]`(Task 5가 Inspector 단추에 단다), 없으면 `[data-add-http]`(추가 줄). `jumpToStep`은 `flushSync(() => select(id))` 뒤에 행을 찾는다.
  - `mixYamlOnly`·`mixFlows`는 이 task와 Task 5 뒤에 쓰는 곳이 없으면 지운다. 지울 때 `grep -rn "<키>" crates/`도 0인지 본다.
- [x] **Step 5: 통과 확인 + UI 게이트**
- [x] **Step 6: 목업 대조** — `pnpm dev`(또는 빌드)로 1440×900에서 ①·②·⑥ 장면과 같은 시나리오를 만들어 목업과 나란히 스크린샷. 테두리·간격·글자 크기·색을 `getComputedStyle`로 견줘 다른 것을 고친다.
- [x] **Step 7: 커밋** — `feat(ui): 아웃라인에서 흐름 나누기를 만들고 옮김 (request-mix B)`

---

### Task 5: Inspector — 흐름 고치기·지우기·실행하는 곳

**Files:**
- Create: `ui/src/components/scenario/{MixInspector,FlowDeleteDialog,FlowStrip,inspectorParts}.tsx`
- Modify: `ui/src/components/scenario/Inspector.tsx`, `ui/src/components/Modal.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/components/scenario/__tests__/Inspector.mix.test.tsx`(새), `ui/src/components/__tests__/Modal.test.tsx`. 뒤집힘: `Inspector.test.tsx`의 「Inspector 흐름 나누기」 묶음(2430행 근처, `expectLocked`), `mixViews.test.tsx`(Inspector 안내)

**Interfaces — Produces:**

```ts
// inspectorParts.tsx — Inspector.tsx에서 그대로 옮긴다: Field, StepNameField, SmallButton
export type DeleteTarget = { kind: "step"; stepId: string } | { kind: "flow"; index: number } | { kind: "mix" };
FlowDeleteDialog({ target, onClose }: { target: DeleteTarget | null; onClose: () => void })
FlowStrip({ step }: { step: Step })                       // 실행하는 곳 + 이 요청만 보내는 흐름 추가
MixInspector({ step, onDelete }: { step: MixStep; onDelete: (t: DeleteTarget) => void })
```

삭제 단추는 모두 `Inspector`의 `requestDelete(target)`을 부른다. 물을 것이 없으면 바로 지우고, 있으면 창을 연다.

- [x] **Step 1: 실패 테스트 — 흐름 고치기**
  - 제목 「흐름 나누기」, `mix`의 「이름」 칸(`StepNameField` — 고치면 아웃라인 머리도 바뀜), 안내 문장, 「흐름 n개」, 줄마다 번호·이름 칸(`{n}번째 흐름 이름`)·↑·↓·「지우기」·「A → B」. 첫 줄 ↑와 끝 줄 ↓는 비활성. 목록 아래 「+ 흐름 추가」 → 새 이름 칸에 초점, 50개면 비활성 + 안내.
  - `name_errors_show_while_typing`: 비움 → 「흐름 이름을 적어 주세요 — 지금 이름은 「구매」 그대로입니다」, 겹침·101자·금지 글자도 각자의 글. 판정은 `value.trim()`으로 한다 — `"구매 "`도 겹침으로 보인다. 이때 YAML은 옛 이름이고, 칸을 떠나도 글과 줄 수가 그대로다. 올바르면 칸을 떠날 때 앞뒤 공백을 뗀 이름이 YAML에 들어간다.
  - 순서를 바꾸면 이름 칸들의 값도 따라 바뀐다(앞 줄의 초안이 남지 않는다).
- [x] **Step 2: 실패 테스트 — 지우기**(문구는 목업 `delflow`·`delmix`·`del`과 글자까지 같게)
  - 흐름: 스텝 목록이 든 창 → 「취소」면 그대로, 「흐름 지우기」면 지움. 취소하면 누른 단추에 초점. 마지막 흐름이면 「 마지막 흐름이라 흐름 나누기도 함께 지워집니다.」. 손대지 않은 요청뿐이고 마지막이 아니면 묻지 않음.
  - 전체: 세 단추. 「스텝은 남기기」 → `dissolveMix`, 「스텝까지 모두 지우기」 → `mix`가 없음.
  - 흐름에 하나뿐인 스텝(http·loop·if·parallel): 「스텝과 흐름 지우기」 창. 손대지 않은 요청이면 묻지 않음. 둘 이상이면 지금처럼 바로 지움. loop·if 안 스텝은 이 창이 없다.
  - `focus_after_delete`(`EditorShell`로 렌더, 기본·넓게 보기): 셋 중 한 흐름 지우기 → Inspector의 「+ 흐름 추가」. 마지막 흐름 지우기·하나뿐인 스텝 지우기·전체 지우기의 두 단추 → 추가 줄의 「+ HTTP 스텝」. 어느 경우도 `document.body`가 아니다.
  - `escape_closes_only_the_top_modal`: `Modal` 둘을 겹쳐 열고 Esc → 안쪽 `onClose`만 한 번. 다시 Esc → 바깥. 하나뿐일 때는 지금과 같음. **되돌려 확인**: 맨 위 판정을 빼면 실패.
- [x] **Step 3: 실패 테스트 — 띠와 경고**
  - 띠는 맨 위 스텝과 흐름 바로 아래 스텝에만, `mix`가 있을 때만. 「실행하는 곳」을 「구매」로 → 그 흐름 끝으로, 「모든 흐름 (흐름 나누기 밖)」으로 → `mix` 바로 뒤로.
  - 「이 요청만 보내는 흐름 추가」는 http이고 URL이 있을 때만. 누르면 새 스텝이 골라진다. 50개면 비활성 + 이유.
  - 노란 상자: `strict`면 목업의 두 문단. 아니면 첫 문단이 「{흐름} 흐름에서만 뽑는 값입니다. 다른 흐름을 실행한 반복에서는 빈 값으로 판정합니다.」. 변수가 둘이면 상자 둘.
  - 흐름 안 스텝에서 ↑↓·「준비로」·삭제·분기·elif 단추가 켜져 있다. 흐름 바로 아래 loop·if에 「조건 추가」·「반복 추가」가 보이고(`topLevel` = `isTopPlace`), 더 안쪽에는 없다.
- [x] **Step 4: 실패 확인** — `cd ui && pnpm test Inspector Modal mixViews`.
- [x] **Step 5: 구현** — `useMixLocked`와 `locked` 분기를 모두 걷는다. 확인: `grep -c "useMixLocked\|mixLocked" ui/src/components/scenario/Inspector.tsx` → 0. `ko.editor.mixLocked`·`mixYamlOnly`를 지운다(`grep -rn "mixLocked\|mixYamlOnly" ui/src crates` → 0). `isInMix`도 쓰는 곳이 없으면 지운다. `Modal`은 모듈 스코프 스택에 연 순서로 넣고, 키 처리기는 자기가 맨 위일 때만 일한다. 이름 칸에 `data-flow-name`을 달고 Task 4의 임시 입력 테스트를 실물로 바꾼다. 목록은 `max-h-64 overflow-auto tabIndex={0}`, 항목은 `truncate` + `title`.
- [x] **Step 6: 통과 확인 + UI 게이트 + 목업 ②·③·④ 대조**(Task 4 Step 6과 같은 방법, 1440과 390px)
- [x] **Step 7: 커밋** — `feat(ui): 흐름의 이름·순서·지우기와 스텝이 실행되는 곳 (request-mix B)`

---

### Task 6: 미리 실행 안내와 스텝 이름

**Files:**
- Modify: `ui/src/components/run/sizing.ts`(`testRunRequestRange`), `ui/src/components/scenario/TestRunSection.tsx`, `ui/src/components/scenario/TestRunPanel.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/components/scenario/__tests__/TestRunSection.mix.test.tsx`, `ui/src/components/scenario/__tests__/TestRunPanel.test.tsx`(「준비 행이 없는 목록에는 스텝 이름이 나오지 않는다」를 「늘 나온다」로)

**Interfaces — Produces:** `testRunRequestRange(steps: ReadonlyArray<Step>): { min: number; exact: boolean }` — `min`은 흐름마다 도는 순서(앞 → 흐름 → 뒤)로 센 가장 적은 수의 합이다. 뒤에서부터 「이 스텝부터 끝까지의 최소」를 이어 센다: http·동시 실행은 더하고, 횟수 반복은 곱하고, if는 가지마다 이어 센 값의 최소, 조건 반복은 첫 회차만 세고 뒤를 버린다. `exact`는 조건 반복이 하나도 없고 모든 if의 가지가 같은 수일 때만 참(`iterationRequestRange`의 최소 = 최대).

- [x] **Step 1: 실패 테스트**
  - 「흐름 3개를 한 번씩 모두 실행합니다. 「구매하기」 요청도 실제로 나갑니다.」 — GET·HEAD·OPTIONS뿐이면 뒤 문장이 없고, 같은 이름은 한 번, 넷 이상이면 셋 + 「 외 n개」.
  - 단추 옆 「흐름 3개 · 요청 8개」(준비 1 + 밖 1 × 3 + 흐름 안 4). 데이터셋을 차례로 돌면 「행마다 흐름 3개 · 요청 7개」. 흐름 하나에 스텝 하나짜리 3번 반복을 더하면 「요청 11개」, 그 흐름 끝의 스텝 하나짜리 조건 반복이면 「요청 9개 이상」(밖 스텝이 `mix` 앞일 때), 밖 스텝이 `mix` 뒤이면 「요청 8개 이상」, `repeat: 1`인 조건 반복도 「이상」, 가지마다 수가 다른 if면 적은 쪽으로 「… 이상」.
  - `warns_when_flows_exceed_the_cap`: 센 수(「이상」이면 그 최소)가 최대 요청 수와 같으면 없음, 하나 크면 노란 글. 데이터셋을 차례로 돌면 이 글은 없다.
  - `dataset_hint_uses_the_same_count`: 흐름 안에 3번 반복이 있어 행마다 10개인 시나리오 → 데이터셋 칸이 받는 `expectedLeafCount`가 10(이 파일은 그 칸을 가짜로 바꿔 두고 받은 값을 잡는다). `mix` 없는 3번 반복은 지금 숫자(본문 한 번) 그대로.
  - `mix`가 없으면 안내·개수·노란 글이 모두 없다.
  - 결과 줄: 준비 행이 없어도 스텝 이름이 나온다. 차례 실행 결과도 같다. 스텝을 못 찾으면(YAML을 고친 뒤) 이름 없이 그대로.
- [x] **Step 2: 실패 확인 → 구현 → 통과** — `cd ui && pnpm test TestRunSection TestRunPanel SequentialRunPanel`. `showName` prop을 지우고 늘 보인다. `mix`가 있으면 데이터셋 칸(`expectedLeafCount`)에도 새 `min`을 넘겨 한 화면의 숫자가 갈리지 않게 한다. 없으면 `testRunLeafCount` 그대로.
- [x] **Step 3: UI 게이트 + 커밋** — `feat(ui): 미리 실행이 도는 흐름과 요청 수를 먼저 보임 (request-mix B)`

---

### Task 7: 라이브 검증과 기록

production 코드가 바뀌면 그 고침은 테스트와 함께 앞 task의 방식으로 따로 커밋한다.

- [x] **Step 1: 준비** — 워크트리에서 `cargo build -p handicap-worker -p handicap-controller`와 `just ui-build`. 컨트롤러는 이 워크트리 바이너리와 새 DB로, 응답기는 요청을 기록하는 것으로(`/live-verify`). 포트는 소유자를 먼저 본다.
- [x] **Step 2: 시나리오별 확인** — 저장 결과는 Monaco가 아니라 `GET /api/scenarios/{id}`의 `yaml`로 본다.

| # | 절차 | 통과 신호 |
|---|---|---|
| L1 (US1) | `/scenarios/new`에서 화면만으로 목업 ② 시나리오(목록·배당률·구매)를 만들어 저장 → VU 1·여러 번 반복 run | 저장 200. 응답기에 흐름이 차례로 돌고, 구매 앞에는 늘 배당률이 온다 |
| L2 (US3) | 「배당률 조회」에서 「이 요청만 보내는 흐름 추가」 → 저장 | 새 흐름이 맨 아래, 스텝 id가 다름. `POST /api/scenarios/{id}/request-mix/preview`에 같은 주소의 줄에 새 스텝 id를 더한 같은 숫자를 보내면 「만들 수 없음」에서 「만들 수 있음」으로 바뀜 |
| L3 끌기 | 실제 포인터로: 밖 → 흐름, 흐름 → 흐름, 흐름 → 밖(카드 앞·뒤), 맨 위 스텝을 카드 앞뒤로(위에서·아래에서), 접힌 흐름 머리, 하나뿐인 스텝 빼기, `mix` 통째 옮기기. 각각 이동 사이에 기다리지 않는 `mouse.up`으로 20번 | 매번 표시한 자리에 놓임. 하나뿐인 스텝을 잡았다 바로 놓으면 아무 일 없음 |
| L4 진입 화면 | `/scenarios/{id}`와 `/scenarios/new` × 기본·넓게 보기·변수 넓게 보기 | 카드·이름 초점·확인 창·알림이 여섯 곳 모두에서 됨. 확인 창에서 Esc는 그 창만 닫음 |
| L5 극단값 | 흐름 50개 · 100자 이름(빈칸 없음) · 흐름마다 반복·조건·동시 실행 · 변수 이름 긴 것. 1440과 390px | 페이지 가로 넘침 0, 글자·단추 rect 겹침 0, 마지막 흐름의 「▾」 메뉴까지 닿음, 끌기 시작 지연을 수치로 적음 |
| L6 값 경고 | 목업 ③ → 스텝을 「구매」로 옮김 | 세 곳의 경고가 함께 나오고 함께 사라짐. 저장·미리 실행은 막히지 않음 |
| L7 미리 실행 | 준비 1 + 밖 1 + 흐름 3개 | 단추 옆 숫자 = 응답기가 센 요청 수. 결과의 흐름 머리와 스텝 이름 |
| L8 YAML 왕복 | YAML 창에서 흐름 이름을 바꾸고 흐름을 더함 → 화면 확인, 화면에서 고침 → YAML 확인. 깨진 YAML | 양쪽이 같음. 주석이 남음. 깨진 동안 흐름 단추 비활성 |

- [x] **Step 3: 콘솔 오류 0 확인**, 연 프로세스와 임시 파일은 내 것만 치운다.
- [x] **Step 4: 최종 리뷰** — `handicap-reviewer` `APPROVED`, `finish-slice` §0의 보안 grep이 맞으면 `security-reviewer`도. 초점: `lockedByMix`가 막아 주던 편집을 이제 받는 자리, `Modal` 키 처리를 쓰는 다른 창(모니터·실행 창), `mix` 없는 시나리오의 불변.
- [x] **Step 5: 기록** — build-log 한 단락, roadmap §B152((0) = 위 「plan이 정한 것」), §B149 (2)·§B151 (3)의 스텝 이름 항목에 ✅, spec 머리의 상태 줄, CLAUDE 상태 줄, 함정은 해당 디렉터리 `CLAUDE.md`. 릴리즈는 하지 않는다(일곱 조각이 끝난 뒤).
