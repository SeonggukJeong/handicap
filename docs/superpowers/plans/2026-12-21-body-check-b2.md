# 응답 본문 검사 B2 — 실패 응답 칸 고르기 에디터 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** QA가 에디터 「응답 검증」 구획에서 스텝의 실패 응답 코드 칸·메시지 칸(`failure_fields`)을 고르고 지울 수 있다. 잘못된 경로·준비 스텝의 칸은 이유와 함께 저장·실행을 막는다. 설정 화면의 상한 두 줄에 설명과 도움말이 붙는다.

**Architecture:** 순수 규칙(경로 검사·초안 판정·준비 스텝 목록)은 새 모듈 `ui/src/scenario/failureFields.ts` 하나에 둔다. Zod 모델·store·에디터·저장 막기가 모두 이 모듈을 부른다. YAML 쓰기는 `applyEdit`의 새 Edit 종류 하나(`setStepFailureFields`)가 맡는다. 이 Edit은 칸 노드를 통째로 바꾸지 않고 키 단위로 고친다. 그래서 `message: null` 줄과 주석도 바르게 다룬다. GUI 입력은 본문 검사 A1과 같은 방식이다(`BodyCheckEditor.tsx:127`–`:145`). **글자가 바뀔 때마다** store 액션 하나(`editFailureFields`)가 판정한다. 맞는 상태는 곧바로 YAML에 쓴다. 고칠 곳이 있는 상태만 store 초안으로 남겨 저장·실행을 막는다. 칸에서 나갈 때 쓰는 장치(focus-out 커밋)는 두지 않는다. 그래서 「맞는 글자를 쳤는데 저장에서 조용히 빠짐」이 생기지 않는다. 준비 스텝의 칸은 Zod가 거절하지 않는다. 모델이 그 칸을 받아 두고, 인스펙터 경고와 저장·실행 막기로 다룬다.

REVIEW-GATE: APPROVED

**Tech Stack:** TypeScript·React(Zustand store, Zod 3, `yaml` Document API, Vitest + RTL + user-event). 엔진·와이어·컨트롤러는 바꾸지 않는다(B1에서 끝남).

**Spec:** `docs/superpowers/specs/2026-12-20-body-check-b-design.md` — B2 = **R7** + R11의 「설정 화면 두 줄의 안내(B2)」 + 보안 노트 roadmap §B145 (3)의 「릴리즈 전에 B2 안내 글」. R9·R10(리포트 화면·내보내기·인쇄)은 B3. **B3가 끝나기 전에는 릴리즈하지 않는다.**

**목업(시각 기준 — 「참고용」 아님):** `docs/superpowers/mockups/2026-12-21-body-check-b2.html`. 사용자가 2026-12-21에 **안 B(접혀 있다 열기)**를 골랐다. 쓰는 것: ③·③′(안 B), ②′의 노란 안내(안 B에서도 같은 글), ④ 잘못된 경로, ⑤ 준비 스텝, ⑥ 접힌 머리, ⑦ 넓은 아웃라인 칩, ⑧ 설정 두 줄과 도움말. 안 A(①·②)의 칸 모양은 쓰지 않는다. 단 ①의 「인코딩 안내 둘째 줄」 글 바꿈은 쓴다. 목업 바탕은 흰 카드다. 실제 인스펙터도 흰 카드(`Section variant="card"`, `Inspector.tsx:417`–`:428`) 위라 같다. plan 리뷰(2026-12-21)에서 목업 노트 셋을 고쳤다. 초안은 스텝을 바꿔도 남는다. 칸에서 나가도 접지 않는다. 열린 안내에 비밀 문장을 더했다.

## 사용자 스토리 (US) — spec에서 그대로, B2 해당분

- **US1(B2 부분)**: QA가 200이나 500으로 응답하면서 JSON `code`·`message` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 코드 칸 `$.code`·메시지 칸 `$.message`를 고르고 run을 돌리면 — (B2: 에디터에서 두 칸을 골라 저장하면 YAML에 `failure_fields`가 쓰이고, 그 시나리오로 만든 run의 리포트 JSON에 B1의 코드별 건수가 나온다. 화면 표시는 B3.)
- **US3(B2 부분)**: QA가 … 필요하면 설정 화면에서 값 종류 수·값 길이 상한을 바꾸면 — (B2: 설정 화면의 두 줄에 무엇인지·바꾸면 무엇이 달라지는지(DB 크기 안내 포함)가 보인다.)
- **US4(B2 부분)**: QA가 칸을 고르지 않은 스텝 … 을 보면 — 성공하면 … 예전과 똑같다. (B2: 칸을 고르지 않은 스텝의 YAML·에디터 동작이 바이트·화면 모두 지금과 같다. 칸 묶음은 단추 하나로 접혀 있다.)

## Global Constraints

- **문구(byte-exact — 모두 `ui/src/i18n/ko.ts` `ko.editor` 경유, ADR-0035)**. 「(plan)」 표시는 목업에 없어 plan이 정한 글이다. 나머지는 목업 글 그대로다.
  - 묶음 이름 `실패 응답에서 모을 칸` · 접힌 오른쪽 `모으지 않음` · 단추 `+ 코드 칸 고르기` · 접힌 안내 `실패한 응답의 코드 칸(예: ` + `<code>$.code</code>` + `)을 고르면 리포트에 코드별 건수가 나옵니다.`(ko 키를 앞 글·뒤 글 둘로 나누고, 컴포넌트가 `<code>$.code</code>`를 사이에 끼운다 — A3 `charsetHelpAutoBefore/After` 선례).
  - 열린 머리 오른쪽 단추 `모으지 않기` · 칸 이름 `코드`·`메시지` · 자리표시 `$.code`·`(선택)` · 접근 이름 `코드 칸 JSON 경로`·`메시지 칸 JSON 경로` · 열린 안내 `실패한 요청에서만 이 칸의 값을 모아 리포트에 코드별 건수로 보여 줍니다. 고른 칸의 값은 run 리포트와 내보내기 파일에 저장됩니다. 메시지에 토큰 같은 요청 값이 섞여 있으면 그대로 저장됩니다.`(마지막 문장 = §B145 (3) 「메시지가 요청 비밀을 되울릴 수 있다 → 릴리즈 전에 B2 안내 글」을 채운다).
  - 코드 칸 빔 + 메시지 있음: `코드 칸이 비어 있어 모으지 않습니다. 코드 칸을 채우면 메시지 칸도 함께 저장됩니다.`
  - 경로 문제: 본문 검사 글을 그대로 쓴다 — `path_len` = `ko.editor.bodyCheckIssue.pathLen(500)`, `path_syntax` = `ko.editor.bodyCheckIssue.fixed.path_syntax`.
  - 준비 스텝: `준비 스텝에서는 실패 응답 칸을 모을 수 없습니다. 이대로는 저장·실행이 막힙니다.` · 요약 줄 `코드 {code}` 또는 `코드 {code} · 메시지 {message}` · 단추 `칸 지우기`.
  - 접힌 머리 조각 `실패 칸 모음` · 준비 스텝이면 `실패 칸 쓸 수 없음`(plan), 머리 색 warn · 넓은 아웃라인 칩 `실패 칸`(`title` = 위 요약 줄). 준비 스텝도 같은 회색 칩이다(plan). 준비 스텝이라는 신호는 인스펙터 경고·머리 덧글·저장 막기가 낸다.
  - 저장·실행 막기 이유(plan): 초안 `실패 응답 칸에 고칠 곳이 있습니다` · 준비 스텝 `준비 스텝에서는 실패 응답 칸을 모을 수 없습니다`. 둘 다 `bodyDraftBlocked`와 같은 꼴로 스텝 이름을 붙인다: ` — 스텝 「a」·「b」 외 N개`.
  - 검증 배너(plan, YAML 창에서 쓴 잘못된 경로): `{path}: 실패 응답 칸 — {이유}`(`gateBodyCheck` `ko.ts:1145` 꼴).
  - 인코딩 안내 둘째 줄(`charsetHelpScope`) 새 글: `본문 검사·실패 응답 칸·미리 실행 화면에 쓰입니다. 값 추출은 늘 UTF-8로 읽어서, EUC-KR로 된 JSON에서는 값 추출이 「본문이 JSON이 아님」으로 실패할 수 있습니다.`(근거: spec R2 — 칸 값도 `response_charset`대로 읽는다).
  - 설정 `ko.opsSettings.desc.failure_field_max_values` = `스텝마다 부하기 한 대가 따로 세는 코드 값의 가짓수. 넘친 값은 리포트에서 「그 밖의 값」으로 합쳐 셉니다. 바꾼 값은 다음 run부터 쓰입니다.` · `desc.failure_field_max_chars` = `코드·메시지 값을 몇 자까지 남길지. 더 긴 값은 이 길이에서 자르고 리포트에 「잘림」으로 표시합니다. 바꾼 값은 다음 run부터 쓰입니다.` · `effect.failure_field_max_values` = `⬆ 올리면 코드가 많은 서버도 「그 밖의 값」 없이 셀 수 있습니다. 서로 다른 코드가 이만큼 매초 되풀이되면 run 결과 DB가 커질 수 있습니다 — 기본값으로도 대부분 충분합니다.\n⬇ 내리면 가볍지만, 코드가 많으면 「그 밖의 값」이 늘어납니다.` · `effect.failure_field_max_chars` = `⬆ 올리면 긴 메시지를 자르지 않고 볼 수 있습니다. 길이는 run 결과 DB가 run 길이에 따라 커지게 하지 않습니다(값마다 한 번만 저장).\n⬇ 내리면 가볍지만, 긴 메시지가 잘리고 앞부분이 같은 값은 한 줄로 합쳐집니다.`
- **경로 규칙**(엔진 R1과 같은 허용 문법): 코드포인트 1–500자(`BODY_CHECK_LIMITS.path_max`, `bodyCheck.ts:8`) → `jsonPathIsSimple`(`jsonPathSimple.ts:14`). 앞뒤 공백을 다듬지 않는다(본문 검사와 같음). escape 유효성(`jsonpath_is_valid`)은 서버가 본다.
- **YAML**: 코드 칸이 비면 `failure_fields` 키를 지운다. 메시지만 있는 YAML은 만들지 않는다. 메시지가 비면 `message` 키를 지운다(`message: null`·`message:` 줄도 함께 지운다). 칸 없는 스텝의 YAML은 바이트 그대로다.
- **저장·실행 막기**: 기존 `useBodyDraftBlocked`(`ui/src/scenario/bodyDraftBlocked.ts`)가 이유를 낸다. 이름은 바꾸지 않는다(쓰는 파일 셋 `ScenarioNewPage`·`ScenarioEditPage`·`TestRunSection`과 그 테스트의 무의미한 변경을 피한다). 대신 문서 주석을 「저장·실행을 막는 이유」로 고친다. 막는 곳은 시나리오 저장·만들기·복제·이탈 확인·미리 실행이다(기존 소비처 그대로). 스텝 템플릿 저장(`SaveTemplateDialog` — `bodyDraftIssueStepIds`를 직접 구독)은 초안만 막는다. 템플릿은 본 스텝만 담고 구간이 없어 준비 스텝 규칙을 받지 않는다(spec R1, `SaveTemplateDialog.tsx:27`).
- 편집 게이트: 새 입력·단추는 모두 `yamlError !== null`이면 `disabled`(scenario CLAUDE.md §편집 어포던스).
- 커밋·게이트: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 `git diff --cached --name-only`). UI 커밋 게이트 = `pnpm lint && pnpm test && pnpm build`(pre-commit이 돌린다). 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `tdd-guard`: **테스트 파일 편집을 가장 먼저**(ui CLAUDE.md §빌드·타입 게이트).

## spec에서 바뀌는 것 (Task 1이 spec R7 줄을 고친다 — 근거는 spec 안의 모순)

- spec R7 「경로 검사는 본문 검사 경로와 같은 **Zod 규칙**(빨간 표시 + 저장·실행 막기)」은 둘로 나눈다. YAML 창에서 쓴 경로는 Zod 규칙(검증 배너)으로 막는다. GUI 칸에 친 경로는 같은 함수(`failureFieldPathIssue`)로 판정해 초안에서 막는다(본문 검사 A1 선례). Zod만 쓰면 GUI에서 한 글자 잘못 쳐도 에디터 전체가 잠긴다(`dispatch`는 문서를 먼저 고친 뒤 Zod가 거절하면 `yamlError`만 세운다, `store.ts:571`–`:577`).
- spec R7 「준비 스텝 … 저장·실행은 R1 서버 검사와 같은 **Zod 규칙**으로 막힘」은 「Zod가 아니라 저장·실행 막기(`useBodyDraftBlocked`)로 막힘」으로 바꾼다. 이유는 R7 같은 줄의 「막지 않고 옮길 수 있다」다. Zod가 준비 스텝의 칸을 거절하면 이 말이 깨진다. 단추로 옮기는 `moveStepToSection`(`store.ts:434`–`:453`)과 드래그로 옮기는 `reparentStep`(`store.ts:416`–`:433`, `FlowOutline.tsx:746`)은 둘 다 사본을 고쳐 다시 읽는다. 결과가 Zod를 통과하지 못하면 둘 다 아무 일도 하지 않는다(`:446` 등). 그래서 옮기기 자체가 조용히 무시된다. 템플릿 넣기(`insertSteps`, `yamlDoc.ts:754`)는 본 스텝에만 넣으므로 해당이 없다. 사용자에게 보이는 결과(경고 + 저장·실행 막힘 + 서버 400)는 spec과 같다.
- 두 줄을 고친 뒤 roadmap §B(B2 블록, 마무리 때) 「판단」에 같은 근거를 적는다.

## Review Focus

1. **`message: null`·`message:`(값 없음)이 든 YAML 스텝에서 메시지 칸을 채우거나, 코드 칸을 지우는 경우**: YAML에 `message:` 줄이 둘 생기거나 홀로 남으면 안 된다 → Task 2 `message_null_lines_*`.
2. **GUI에서 잘못된 경로를 친 뒤 다른 스텝으로 옮겨 가 저장하는 경우**: 초안이 조용히 사라지면 안 되고 저장이 막혀야 한다(스텝 이름 포함) → Task 3 `invalid_draft_survives_step_switch_and_blocks`.
3. **칸이나 초안이 든 스텝을 준비 구간으로 옮기는 경우**(단추·드래그·YAML 창): 옮기기가 되고, 경고가 보이고, 저장·미리 실행이 이유와 함께 막혀야 한다. `칸 지우기` 뒤에는 막힘이 풀려야 한다. 초안만 있고 칸이 없는 스텝은 막힘이 남지 않아야 한다(초안 버림) → Task 3 `setup_step_with_fields_moves_and_blocks`·`drag_into_setup_drops_draft`, Task 4 `setup_warning_and_clear`.
4. **칸이 든 스텝을 그냥 지나가거나(포커스만 넣었다 뺌), 묶음을 연 채 아래 인코딩 단추를 누르는 경우**: YAML은 바이트 그대로여야 하고(dirty 아님), 아래 단추 클릭이 접힘에 삼켜지면 안 된다(extract-default 함정) → Task 4 `focus_through_is_noop`·`stays_open_on_blur`. 클릭 삼킴은 jsdom에서 보이지 않으므로 라이브 표 L4로 확인한다.
5. **YAML 창에서 쓴 잘못된 경로·500자를 넘는 경로·빈 경로**: 검증 배너가 한국어 이유를 한 줄씩 보여야 한다(영어로 떨어지거나 같은 칸에 두 줄이 나오면 안 됨) → Task 1 `gate_failure_fields_real_zod`·`empty_code_one_banner_line`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `ui/src/scenario/failureFields.ts`(새) | 경로 검사·초안 판정·준비 스텝 목록·요약 글 | 1 |
| `ui/src/scenario/bodyCheck.ts:145` | `cpLen` export | 1 |
| `ui/src/scenario/model.ts:223`–`:232` | `FailureFieldsModel`에 경로 규칙 `superRefine` | 1 |
| `ui/src/scenario/problems.ts:138` 뒤 | `failure fields: …` 배너 매핑 | 1 |
| `ui/src/scenario/yamlDoc.ts` | Edit `setStepFailureFields` | 2 |
| `ui/src/scenario/store.ts` | 액션 `setStepFailureFields`(2) · 초안 상태·`editFailureFields`·버리기(3) | 2·3 |
| `ui/src/scenario/bodyDraftBlocked.ts` | 막기 이유에 초안·준비 스텝 더하기 | 3 |
| `ui/src/components/scenario/SaveTemplateDialog.tsx:50`–`:60` | 초안 막기 더하기 | 3 |
| `ui/src/components/scenario/FailureFieldsEditor.tsx`(새) | 안 B 묶음 + 준비 스텝 경고 | 4 |
| `ui/src/components/scenario/AssertEditor.tsx:26`–`:34` | `inSetup` 받고 묶음 끼우기 | 4 |
| `ui/src/components/scenario/Inspector.tsx:199`·`:427` | 머리 덧글 인자(5) · `inSetup` 넘기기(4) | 4·5 |
| `ui/src/scenario/statusMode.ts:60` | `assertHeadHint` 셋째 인자 | 5 |
| `ui/src/components/scenario/FlowOutline.tsx:224`–`:259` | 넓은 칩 | 5 |
| `ui/src/i18n/ko.ts` | 문구(Global Constraints) | 1·3·4·5 |
| `docs/adr/0072-*.md` | B2 절 | 5 |

---

### Task 1: 규칙 — 경로 검사·초안 판정 + Zod + 검증 배너

**Files:**
- Create: `ui/src/scenario/failureFields.ts`, `ui/src/scenario/__tests__/failureFields.test.ts`
- Modify: `ui/src/scenario/bodyCheck.ts:145`(`cpLen` export), `ui/src/scenario/model.ts:223`–`:232`, `ui/src/scenario/problems.ts`(`:138` 분기 뒤, `return seg;` 앞), `ui/src/i18n/ko.ts`(`gateFailureFields`), spec R7 두 줄(위 「spec에서 바뀌는 것」)
- Test: `ui/src/scenario/__tests__/model.failureFields.test.ts`, `ui/src/scenario/__tests__/problems.test.ts`

**Interfaces — Produces:**
```ts
export type FailureFieldPathIssue = "path_len" | "path_syntax";
export function failureFieldPathIssue(path: string): FailureFieldPathIssue | null;
export function failureFieldPathIssueText(issue: FailureFieldPathIssue): string; // Global Constraints 「경로 문제」
export interface FailureFieldsDraft { code: string; message: string }
export function draftFromFields(ff: FailureFields | undefined): FailureFieldsDraft; // 없으면 "" 둘
export type DraftCommit =
  | { kind: "write"; fields: FailureFields }      // 코드 맞음, 메시지 맞음 또는 "" (""이면 message 키 없음)
  | { kind: "clear" }                             // 둘 다 ""
  | { kind: "code_empty" }                        // 코드 "", 메시지 있음 → YAML 키는 지우고 초안은 남긴다
  | { kind: "invalid"; code: FailureFieldPathIssue | null; message: FailureFieldPathIssue | null };
export function resolveDraft(d: FailureFieldsDraft): DraftCommit;
export function setupFailureFieldStepIds(model: Scenario): string[]; // 준비 스텝 중 칸 있는 것, 순서대로
export function failureFieldsSummary(ff: FailureFields): string;     // 「코드 X」·「코드 X · 메시지 Y」
```
`code_empty`와 `invalid`가 겹치면(코드 "", 메시지 잘못됨) `code_empty`가 이긴다. 메시지는 쓰이지 않는 초안이므로 막지 않는다.

- [ ] **Step 1: 실패하는 테스트**
  - `failureFields.test.ts`:
    - `failureFieldPathIssue`: `""` = `path_len` · `"$." + "가".repeat(498)`(500 코드포인트) = null · 501 코드포인트 = `path_len` · `"$..a..b"` = `path_syntax` · `"$.items[?(@.ok)].code"` = `path_syntax` · `" $.code"` = `path_syntax`(다듬지 않음).
    - `resolveDraft` 표: `{"$.code",""}` → write `{code}`(`message` 키 없음 — `toEqual`이 아니라 `"message" in fields === false`) · `{"$.code","$.message"}` → write 둘 · `{"",""}` → clear · `{"","$.m"}` → code_empty · `{"","$..a..b"}` → code_empty · `{"$..a..b","$.m"}` → invalid `{code:"path_syntax", message:null}` · `{"$.c","$..a..b"}` → invalid `{code:null, message:"path_syntax"}`.
    - `setupFailureFieldStepIds`: 준비 스텝 둘 중 둘째만 칸 있음 → `[둘째 id]`, 본 스텝의 칸은 세지 않음.
    - `failureFieldsSummary({code:"$.c"})` = `코드 $.c` · `({code:"$.c",message:"$.m"})` = `코드 $.c · 메시지 $.m`.
  - `model.failureFields.test.ts`에 더함:
    - `code` 501 코드포인트 → 실패하고, 이슈 `path` 끝이 `["failure_fields","code"]`, `message`가 `failure fields: path_len`.
    - `message: "$..a..b"` → `failure fields: path_syntax`(path 끝 `"message"`).
    - 500 코드포인트 통과.
    - **`empty_code_one_issue`**: `code: ""`의 이슈가 `failure_fields.code` 경로에 정확히 1개다(기존 `.min(1)`만 — superRefine은 `""`를 건너뛴다).
    - **`gate_setup_not_zod`**: 준비 스텝에 `failure_fields`가 든 시나리오가 `ScenarioModel.safeParse` 통과(결정 고정 — 위 「spec에서 바뀌는 것」).
  - `problems.test.ts`:
    - 손 세그먼트: `formatGateMessages("steps.0.failure_fields.code: failure fields: path_syntax")` → `[gateFailureFields("steps.0.failure_fields.code", <path_syntax 글>)]`.
    - **`gate_failure_fields_real_zod`**(드리프트 가드, 기존 `:259`–`:270`·`:349`–`:356` 꼴): 실 YAML(코드 `$..a..b`)을 `parseScenarioDoc`에 넣고, 그 `error`를 `formatGateMessages`에 넣은 결과 한 줄이 `실패 응답 칸 — `을 포함한다.
    - **`empty_code_one_banner_line`**: 실 YAML `code: ""` → `formatGateMessages` 결과 중 `failure_fields.code`를 담은 줄이 정확히 1개다.
- [ ] **Step 2: 실행해 RED 확인** — `cd ui && pnpm test failureFields problems` → 모듈 없음·매핑 없음으로 실패.
- [ ] **Step 3: 구현**
  - `failureFields.ts`: 위 시그니처. 경로 검사는 `bodyCheck.ts`의 `cpLen`을 `export`해서 쓴다. 사본을 만들지 않는다. `BODY_CHECK_LIMITS.path_max`·`jsonPathIsSimple`을 쓴다.
  - `model.ts`: `FailureFieldsModel = z.object({...}).strict().superRefine((ff, ctx) => …)`.
    - `code`·`message` 중 값이 `""`가 아니고 `failureFieldPathIssue`가 문제를 내는 칸마다 `ctx.addIssue({ code: custom, path: ["code"|"message"], message: \`failure fields: ${issue}\` })`를 단다. `""`은 `.min(1)`이 이미 거절한다. Zod 3은 칸 단위 실패 뒤에도 superRefine을 돌리므로 건너뛰지 않으면 줄이 둘 생긴다.
    - 이슈 글은 영어 코드로 두고 `problems.ts`가 한국어로 바꾼다(AssertionModel 선례 `model.ts:104`–`:110`).
    - B1 주석(`:223`–`:225`의 「B2 에디터가 cpLen으로」)은 지금 사실로 고친다.
  - `problems.ts`: `/^(.+): failure fields: (path_len|path_syntax)$/` → `ko.editor.gateFailureFields(m[1], failureFieldPathIssueText(m[2]))`.
  - spec R7의 두 줄을 「spec에서 바뀌는 것」대로 고친다. 정정 사유 한 줄을 붙인다.
- [ ] **Step 4: GREEN** — `pnpm test failureFields model.failureFields problems` → PASS. 되돌려 확인: superRefine 본문을 비우면 `model.failureFields`의 새 경로 셋이 RED인지 본다. `""` 건너뛰기를 빼면 `empty_code_one_issue`가 RED인지 본다. 둘 다 되돌린다.
- [ ] **Step 5: 커밋** — `git add` 위 파일 + spec, 메시지 `feat(ui): 실패 응답 칸 경로 규칙·초안 판정·검증 배너 (body-check B2 Task 1)`.

### Task 2: YAML 쓰기 — Edit `setStepFailureFields` + store 액션

**Files:**
- Modify: `ui/src/scenario/yamlDoc.ts`(Edit 유니언 + `applyEdit` case, `setStepField` case `:572` 옆), `ui/src/scenario/store.ts`(인터페이스 `:116` 근처·구현·테스트 초기화 목록 `:653`–`:708`)
- Test: `ui/src/scenario/__tests__/yamlDoc.failureFields.test.ts`(새), `ui/src/scenario/__tests__/store.test.ts`

**Interfaces:**
- Consumes: `FailureFields` 모델 타입(`model.ts`).
- Produces: Edit `{ type: "setStepFailureFields"; stepId: string; fields: FailureFields | null }` · store `setStepFailureFields(stepId: string, fields: FailureFields | null): void`(`dispatch` 경유 — 잠금이면 아무 일 없음).

- [ ] **Step 1: 실패하는 테스트**(`yamlDoc.failureFields.test.ts` — 픽스처 id는 `I·L·O·U` 없는 ULID, 각 테스트 첫 단언으로 `model`이 null 아님 확인)
  - `adds_block_map`: 칸 없는 스텝에 `{code:"$.code"}` → 다시 읽은 모델 `failure_fields` = `{code:"$.code"}`, YAML에 `failure_fields:` 다음 줄이 `code: $.code`(block — `/failure_fields:\n\s+code: \$\.code\n/`).
  - `keeps_comment_on_code_change`: `failure_fields:\n  # 묶는 칸\n  code: $.a` → `{code:"$.b"}` → `# 묶는 칸`이 남고 `code: $.b`.
  - `message_null_lines_*`(Review Focus 1, `message: null`·`message:` 두 갈래 `it.each`):
    - ⓐ `{code:"$.c", message:"$.m"}` 쓰기 → `message:`로 시작하는 줄 수 정확히 1, 모델 message `$.m`.
    - ⓑ `{code:"$.c2"}` 쓰기 → `message:` 줄 0.
    - ⓒ `null` 쓰기 → `failure_fields`·`message:` 줄 모두 0.
  - `flow_map_message_null`: `failure_fields: { code: $.code, message: null }` → `{code:"$.code", message:"$.m"}` → 다시 읽기 성공, `message` 하나.
  - `assert_and_fields_do_not_clobber`: `setStepStatusLines`·`setStepBodyCheck` 뒤 `failure_fields` 블록 글자가 바이트 같음 + `setStepFailureFields` 뒤 `assert:` 블록 글자가 바이트 같음(블록 글자는 줄 범위로 잘라 비교).
  - `setup_step_path`: 준비 스텝의 칸을 `null`로 → 지워짐(「칸 지우기」가 기대는 길).
  - `no_fields_bytes_identical`: 칸 없는 스텝에 `null` 쓰기 → YAML 바이트 그대로.
  - `store.test.ts`: `setStepFailureFields` 쓰기 → `model`·`yamlText` 반영 · `yamlError`가 있으면 no-op.
- [ ] **Step 2: RED** — `pnpm test yamlDoc.failureFields store` → Edit 종류 없음.
- [ ] **Step 3: 구현**
  - 경로는 `findStepPath(doc, stepId)`(`yamlDoc.ts:916`, 준비 스텝 포함)로 찾는다.
  - `null`이면 `deleteIn([...path,"failure_fields"])`.
  - 아니면 기존 노드가 맵(`isMap`)일 때 `code`를 `setIn`으로 고친다. `message`는 값이 있으면 `setIn`, 없으면 맵에서 `delete("message")`.
  - 맵이 아니면(없음·이상한 값) `setIn(…, doc.createNode(fields))`.
  - 노드를 통째로 바꾸지 않는 이유는 주석 보존이다(scenario CLAUDE.md §YAML).
  - store 액션은 `setStepStatusLines`(`store.ts:457`)와 같은 한 줄 `dispatch`. 테스트 초기화 목록에도 더한다.
- [ ] **Step 4: GREEN** — 같은 명령 PASS. 되돌려 확인: `message` 삭제 갈래를 `setIn(…, undefined)`로 바꾸면 `message_null_lines` ⓑ가 RED인지 보고 되돌린다.
- [ ] **Step 5: 커밋** — `feat(ui): failure_fields YAML 쓰기 Edit·store 액션 (body-check B2 Task 2)`.

### Task 3: 판정·초안·저장 막기 — store `editFailureFields` + 막기 이유 + 템플릿 저장

**Files:**
- Modify: `ui/src/scenario/store.ts`(상태 · 초기화 3곳 `:175`·`:192`·`:204` · `pruneBodyDrafts`를 펼치는 2곳 `:553`·`:584` · `reparentStep` `:416`–`:433` · `moveStepToSection` `:434`–`:453` · 테스트 초기화 목록), `ui/src/scenario/bodyDraftBlocked.ts`, `ui/src/components/scenario/SaveTemplateDialog.tsx:50`–`:60`, `ui/src/i18n/ko.ts`(`failureFieldsBlocked`·`failureFieldsSetupBlocked`)
- Test: `ui/src/scenario/__tests__/store.failureFields.test.ts`(새), `ui/src/scenario/__tests__/bodyDraftBlocked.test.ts`, `ui/src/components/scenario/__tests__/SaveTemplateDialog.test.tsx`

**Interfaces:**
- Consumes: Task 1 `FailureFieldsDraft`·`resolveDraft`·`draftFromFields`·`setupFailureFieldStepIds`, Task 2 `setStepFailureFields`.
- Produces (store):
  - `failureFieldDrafts: Record<string, FailureFieldsDraft>`(키 = 스텝 id) — **YAML과 다르게 보여야 하는 글자만** 담는다(`code_empty`·`invalid`).
  - `editFailureFields(stepId: string, next: FailureFieldsDraft): void` — 입력 글자가 바뀔 때마다 컴포넌트가 부른다. 잠금이면(`yamlError !== null`) 아무 일 없음. 판정:
    - `write` → `setStepFailureFields(id, fields)` + 그 스텝 초안 삭제.
    - `clear` → 초안은 **늘** 삭제. 쓰기(`setStepFailureFields(id, null)`)는 칸이 있었을 때만 부른다.
    - `code_empty` → 칸이 있었으면 `setStepFailureFields(id, null)`. 그 뒤 초안 = `next`.
    - `invalid` → 쓰지 않음. 초안 = `next`.
  - `clearFailureFields(stepId: string): void` — 초안은 **늘** 삭제. 쓰기(`setStepFailureFields(id, null)`)는 칸이 있을 때만 부른다(`모으지 않기`·`칸 지우기`가 쓴다).
  - `failureFieldDraftIssueStepIds(): string[]` — `resolveDraft(...).kind === "invalid"`인 초안의 스텝 id, 넣은 순서.

- [ ] **Step 1: 실패하는 테스트**
  - `store.failureFields.test.ts`:
    - `editFailureFields` 표: write → YAML 반영·초안 없음 · invalid → YAML 그대로·초안 있음·issue id · code_empty(칸 있던 스텝) → 키 지워짐·초안 남음·issue 아님 · clear(칸 없던 스텝) → `setStepFailureFields` **spy** 호출 0 · **`clear_drops_invalid_draft`**: 칸 없는 스텝에 `{"$..a..b",""}` → 이어 `{"",""}` → 초안 없음·`failureFieldDraftIssueStepIds()` = `[]`·spy 0 · **`clear_action_drops_draft_without_fields`**: 칸 없는 스텝에 잘못된 초안 → `clearFailureFields(id)` → 초안 없음·spy 0 · 잠금 → spy 0·초안 그대로.
    - **`invalid_draft_survives_step_switch_and_blocks`**(Review Focus 2): 초안이 `select(다른 스텝)` 뒤에도 남는다. `bodyDraftBlockedText`가 `실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「a」`다.
    - 스텝을 지우면 그 초안이 버려진다.
    - YAML 창으로 그 스텝의 `failure_fields`를 바꾸면(`commitPendingYaml`) 초안이 버려지고, 다른 스텝의 초안은 남는다.
    - **`setup_step_with_fields_moves_and_blocks`**(Review Focus 3):
      1. 칸 든 본 스텝을 `moveStepToSection(id,"setup")` → 옮겨짐(모델 `setup.steps`에 있음).
      2. `bodyDraftBlockedText`가 `준비 스텝에서는 실패 응답 칸을 모을 수 없습니다 — 스텝 「a」`.
      3. `clearFailureFields(id)` 뒤 null.
    - **`drag_into_setup_drops_draft`**(Review Focus 3): 칸이 없고 잘못된 초안만 있는 본 스텝을 `reparentStep(id, {parentId:null, band:"setup", index:0})` → 옮겨짐. 초안이 버려지고 `bodyDraftBlockedText` null(준비 스텝에선 묶음이 그려지지 않아 고칠 길이 없으므로).
    - `loadFromString` 뒤 초안 `{}`.
  - `bodyDraftBlocked.test.ts`: 본문 초안 + 실패 칸 초안 + 준비 스텝 칸 셋 다 → 세 글을 ` · `로 이은 글(본문 → 실패 칸 초안 → 준비 스텝 순) · 본문만 → 지금 글과 바이트 같음.
  - `SaveTemplateDialog.test.tsx`:
    - 체크한 스텝에 잘못된 실패 칸 초안 → 저장 단추 비활성 + `실패 응답 칸에 고칠 곳이 있습니다` 경고.
    - 체크하지 않은 스텝의 초안 → 막지 않음.
    - 준비 스텝에 칸이 있는 시나리오에서 본 스텝 템플릿 저장 → 막지 않음(템플릿 대화상자는 준비 스텝 규칙을 쓰지 않는다).
- [ ] **Step 2: RED** — `pnpm test store.failureFields bodyDraftBlocked SaveTemplateDialog`.
- [ ] **Step 3: 구현**
  - store 초안 상태: `bodyDrafts`를 `{}`로 두는 세 곳에 `failureFieldDrafts: {}`도 둔다.
  - `pruneFailureFieldDrafts(state, next, changed): Pick<…,"failureFieldDrafts">`를 `pruneBodyDrafts` 옆에 만든다.
    - 버리는 경우는 셋이다. 그 스텝이 `next`에 http로 없을 때, 그 스텝이 준비 스텝일 때(`isSetupStep`), `changed`이면서 그 스텝의 `failure_fields`가 `JSON.stringify`로 달라졌을 때.
    - 바뀐 것이 없으면 같은 객체를 돌려준다.
    - `pruneBodyDrafts`를 펼치는 두 곳에서 같은 `changed` 값으로 펼친다. `reparentStep`·`moveStepToSection`의 `set`에는 `changed = false`로 더한다.
  - `editFailureFields`·`clearFailureFields`: 위 Interfaces 판정대로. (쓰기와 초안 갱신의 순서는 결과를 바꾸지 않는다 — `dispatch`는 prune을 `changed=false`로 펼쳐 지금 고치는 본 스텝의 초안을 지우지 않는다, `store.ts:584`. 순서 규칙·그 근거 주석을 두지 않는다.)
  - `bodyDraftBlocked.ts`:
    - `bodyDraftBlockedText`의 `Pick`에 `failureFieldDraftIssueStepIds`를 더한다.
    - 이유는 셋이다. 본문(지금 글), 실패 칸 초안, 준비 스텝 칸(`setupFailureFieldStepIds(model)`). null 아닌 것만 ` · `로 잇고, 모두 없으면 null을 돌려준다. 이름 줄이기(`shorten`)는 같이 쓴다.
    - 문서 주석을 고친다. 이름은 남기고 뜻은 「저장·실행을 막는 이유」다.
    - 준비 스텝 칸이 이탈 확인에 들어가도 괜찮은 이유도 주석에 적는다. 서버가 그런 시나리오의 저장을 거절하므로(400) 그 상태는 늘 저장 안 된 편집이다.
  - `SaveTemplateDialog.tsx`:
    - `issueKey`가 본문 초안 id와 실패 칸 초안 id를 함께 구독한다(글자 하나로 — 셀렉터가 새 배열을 만들지 않게).
    - 막는 글은 본문·실패 칸 각각 체크된 스텝 이름으로 만들어 ` · `로 잇는다.
- [ ] **Step 4: GREEN** — 같은 명령 + `pnpm test`(전체 1회 — 막기 글을 쓰는 페이지 테스트가 깨지지 않았는지). 되돌려 확인: `reparentStep`에서 prune 펼침을 빼면 `drag_into_setup_drops_draft`가 RED인지 본다. `editFailureFields`의 code_empty 갈래에서 「초안 = next」를 빼면 code_empty 줄의 「초안 남음」이 RED인지, clear 갈래의 초안 삭제를 「칸이 있었을 때만」으로 좁히면 `clear_drops_invalid_draft`가 RED인지 본다. 셋 다 되돌린다.
- [ ] **Step 5: 커밋** — `feat(ui): 실패 응답 칸 판정·초안·준비 스텝 칸 저장 막기 (body-check B2 Task 3)`.

### Task 4: 에디터 묶음 — `FailureFieldsEditor`(안 B) + 준비 스텝 경고 + 인코딩 안내

**Files:**
- Create: `ui/src/components/scenario/FailureFieldsEditor.tsx`, `ui/src/components/scenario/__tests__/FailureFieldsEditor.test.tsx`
- Modify: `ui/src/components/scenario/AssertEditor.tsx:26`–`:34`(`{ step, inSetup }` 받기, `BodyCheckEditor`와 `CharsetEditor` 사이에 끼우기), `ui/src/components/scenario/Inspector.tsx:427`(`inSetup` 넘기기 — `inSetup`은 `:211`에서 이미 계산), `ui/src/i18n/ko.ts`(묶음 문구 + `charsetHelpScope`)
- Test: `ui/src/components/scenario/__tests__/Inspector.setup.test.tsx`, `AssertEditor.test.tsx`(인자 바뀜), `CharsetEditor.test.tsx`(`:17`의 옛 글 리터럴을 새 글로 바꾼다 — RED 뒤 GREEN)

**Interfaces:**
- Consumes: Task 1 `draftFromFields`·`resolveDraft`·`failureFieldPathIssueText`·`failureFieldsSummary`, Task 3 `failureFieldDrafts`·`editFailureFields`·`clearFailureFields`.
- Produces: `export function FailureFieldsEditor({ step, inSetup }: { step: HttpStep; inSetup: boolean })` · `AssertEditor({ step, inSetup }: { step: HttpStep; inSetup: boolean })`.

**동작(시각 기준 = 목업 ③·③′·②′·④·⑤ 마크업·클래스 그대로):**
- 감싸개 `mt-1 flex min-w-0 flex-col gap-2 border-t border-slate-200 pt-2`(인코딩 칸과 같음). 준비 스텝 + 칸 없음이면 감싸개째 그리지 않는다(`null`).
- 보이는 값 `shown` = store 초안 ?? `draftFromFields(step.failure_fields)`. 입력은 이 값을 그대로 보이는 제어 입력이다(로컬 글자 상태 없음).
- 묶음은 다음 셋 중 하나면 열린다: `step.failure_fields`가 있음, 초안이 있음, 로컬 `opened`. `opened`는 단추를 누를 때와 **입력 `onChange`가 날 때마다** true가 된다(칸만 있던 스텝에서 코드를 다 지워 `clear`가 되어도 칠 자리가 사라지지 않게). `step.id`가 바뀔 때와 `모으지 않기`를 누를 때만 false가 된다. **칸에서 나가도 접지 않는다**(아래 칸 클릭 삼킴 방지 — extract-default 함정, `ui/src/components/scenario/CLAUDE.md`).
- 접힘(③): 이름 + 오른쪽 `모으지 않음` · 단추 `+ 코드 칸 고르기`(누르면 열리고 코드 칸에 포커스) · 접힌 안내.
- 열림(③′): 이름 + 오른쪽 `모으지 않기` 단추 · 회색 상자(`rounded-md border border-slate-200 bg-slate-50 p-2`) 안에 칸 두 줄(이름 `w-12 shrink-0`) · 메시지 칸은 `shown.code === ""`이면 `disabled` · 열린 안내.
- 입력 `onChange` → `editFailureFields(step.id, {...shown, [칸]: value})`. 그 밖의 쓰기는 없다(blur·Enter 처리 없음).
- `모으지 않기` → `clearFailureFields(step.id)` + `opened = false`.
- 경로 문제 표시: 초안이 있고 `resolveDraft(초안)`이 `invalid`이면, 문제가 있는 칸의 입력에 `aria-invalid`를 단다. 그 칸 아래에 `<p className="text-xs text-red-700">{failureFieldPathIssueText}</p>`를 둔다(목업 ④).
- 노란 안내(②′ 글·클래스 `rounded-md border border-amber-300 bg-amber-50 px-2 py-1.5 text-xs text-amber-800`)는 `shown.code === "" && shown.message !== ""`일 때 보인다.
- 준비 스텝 + 칸 있음(⑤): 노란 경고 · `font-mono text-[11px] text-slate-500 [overflow-wrap:anywhere]` 요약 줄 · `칸 지우기` → `clearFailureFields(step.id)`.
- 잠금(`yamlError !== null`): 입력·단추 모두 `disabled`.

- [ ] **Step 1: 실패하는 테스트**(`FailureFieldsEditor.test.tsx` — store를 실제로 쓰고 `beforeEach` store 초기화, YAML 픽스처로 시작, 입력은 `@testing-library/user-event`):
  - `closed_by_default`: 칸 없는 스텝 → `모으지 않음`·`+ 코드 칸 고르기` 보임, 입력 없음.
  - `open_focuses_code`: 단추 → 코드 칸 포커스(`toHaveFocus`), 메시지 칸 `disabled`, `yamlText` 처음과 바이트 같음.
  - `stays_open_on_blur`(Review Focus 4): 열고 비운 채 `user.tab()`으로 묶음 밖으로 → 칸 둘이 아직 보인다.
  - `focus_through_is_noop`(Review Focus 4): `code: $.code  # 주석`인 스텝 → 코드 칸 클릭 → `user.tab()` 두 번 → `yamlText` 바이트 같음.
  - `writes_on_change`: `$.code` 입력 → 모델 `{code:"$.code"}`(칸 밖으로 나가지 않고) · 메시지 `$.message` 입력 → 둘 다.
  - `invalid_path_marks_and_holds`: 코드에 `$..a..b` 입력 → `aria-invalid="true"`, path_syntax 글 보임, 모델 그대로, `failureFieldDraftIssueStepIds()` = `[id]`.
  - `code_cleared_keeps_message_draft`: 둘 다 있는 스텝에서 코드 지움 → YAML에 `failure_fields` 없음, 노란 안내 보임, 메시지 칸 `disabled`에 `$.message` 값.
  - `remove_button_clears`: `모으지 않기` → YAML 키 없음, 접힌 모습 · 칸 없는 스텝에 잘못된 초안을 친 뒤 `모으지 않기` → 접힌 모습, `bodyDraftBlockedText` null.
  - **`erase_code_only_stays_open`**: `code: $.c`만 있는 스텝 → 코드 칸을 모두 지움 → 칸 둘이 아직 보이고 코드 칸 포커스 유지 → `$.d` 입력 → YAML `code: $.d`.
  - `message_null_yaml`: `message: null` 스텝 → 메시지 칸 빈 값, 메시지를 치면 YAML의 `message:` 줄 1개.
  - `locked_disables`: 깨진 YAML(`setPendingYamlText`+`commitPendingYaml`) → 단추 `toBeDisabled`.
  - `setup_warning_and_clear`(Review Focus 3): 칸 든 준비 스텝 → 경고 글·`코드 $.code · 메시지 $.message`, `칸 지우기` → 키 없음 + 묶음 사라짐 · 칸 없는 준비 스텝 → `실패 응답에서 모을 칸` 글 없음.
  - `Inspector.setup.test.tsx`: 칸 든 본 스텝에서 `준비 구간으로` 단추 → 인스펙터에 경고가 보임(「응답 검증」 구획을 펼친 뒤).
  - `CharsetEditor.test.tsx`: `:17` 리터럴을 Global Constraints 새 글로 바꾼다(자기참조 단언 함정, ui CLAUDE.md — ko를 읽어 비교하지 않는다).
- [ ] **Step 2: RED** — `pnpm test FailureFieldsEditor Inspector.setup AssertEditor CharsetEditor`.
- [ ] **Step 3: 구현** — 위 「동작」대로. `AssertEditor` 문서 주석에 순서를 적는다: 상태 코드 → 본문 검사 → 실패 응답 칸 → 인코딩.
- [ ] **Step 4: GREEN** — 같은 명령 + `pnpm lint && pnpm test && pnpm build`. 되돌려 확인: `opened`를 묶음 focus-out에서 false로 두면 `stays_open_on_blur`가 RED인지 본다. `onChange`의 `opened = true`를 빼면 `erase_code_only_stays_open`이 RED인지 본다. 입력 `onChange`가 `editFailureFields` 대신 `setStepFailureFields`를 직접 부르면 `invalid_path_marks_and_holds`가 RED인지 본다. 셋 다 되돌린다.
- [ ] **Step 5: 목업 대조**(working-rules §4 — 화면이 처음 그려지는 task 직후)
  - 이 워크트리 UI를 띄운다(`cd ui && pnpm dev`, 컨트롤러는 `/live-verify`의 워크트리 바이너리).
  - **세 진입 화면**에서 목업 ③·③′·②′·④·⑤와 나란히 스크린샷을 찍는다. `/scenarios/new`, `/scenarios/{id}`, 그리고 넓게 보기의 스텝 상세 모달(`EditorShell.tsx:261`–`:267`)이다. 인스펙터 294px, 창 360px·1440px.
  - 잴 것: 칸 넘침 0(`scrollWidth <= clientWidth`), `모으지 않기`·`+ 코드 칸 고르기` 한 줄(`getClientRects().length === 1`).
  - 500자 경로를 넣었을 때 입력이 넘치지 않는지(가로 스크롤만), 준비 스텝 요약 줄이 감기는지도 잰다.
  - 다르면 고치고 다시 찍는다.
- [ ] **Step 6: 커밋** — `feat(ui): 실패 응답 칸 고르기 묶음·준비 스텝 경고 (body-check B2 Task 4)`.

### Task 5: 표시 — 접힌 머리·넓은 칩·설정 두 줄 + ADR

**Files:**
- Modify: `ui/src/scenario/statusMode.ts:60`–`:79`, `ui/src/components/scenario/Inspector.tsx:199`(호출 — `inSetup` 계산 `:211` 뒤로 옮김), `ui/src/components/scenario/FlowOutline.tsx:224`–`:259`, `ui/src/i18n/ko.ts`(`assertHeadFailureFields`·`assertHeadFailureFieldsSetup`·`wideChipFailureFields`·`opsSettings.desc/effect` 두 키), `docs/adr/0072-*.md`(B2 절)
- Test: `ui/src/scenario/__tests__/statusMode.test.ts`, `ui/src/components/scenario/__tests__/FlowOutline.test.tsx`, `ui/src/pages/__tests__/SettingsPage.test.tsx`, `Inspector.sections.test.tsx`

**Interfaces:**
- Consumes: Task 1 `failureFieldsSummary`.
- Produces: `assertHeadHint(asserts, charset?: ResponseCharset, failureFields?: "collect" | "setup")`.

- [ ] **Step 1: 실패하는 테스트**
  - `statusMode.test.ts`:
    - `([], undefined, "collect")` → `{text:"실패 칸 모음", tone:"muted"}`.
    - `([body], undefined, "collect")` → `본문 검사 1개 · 실패 칸 모음`.
    - `([any, body×32], "utf-8", "collect")` → `상태 코드를 보지 않음 · 본문 검사 32개 · 실패 칸 모음 · UTF-8`(warn, 목업 ⑥ 셋째 줄).
    - `([body], undefined, "setup")` → `본문 검사 1개 · 실패 칸 쓸 수 없음`(warn).
    - 셋째 인자 없음 → 지금 결과와 같음(기존 테스트 그대로).
  - `FlowOutline.test.tsx`: 넓게 보기에서 칸 든 스텝 줄에 `실패 칸` 칩, `title` = `코드 $.code · 메시지 $.message` · 넓게 보기가 아니면 칩 없음 · 칸 없는 스텝은 칩 없음.
  - `SettingsPage.test.tsx`: 픽스처에 두 키 → 설명 글 두 줄(Global Constraints 그대로 — 리터럴로 단언), 도움말 ⓘ가 있고 열면 ⬆·⬇ 두 블록.
  - `Inspector.sections.test.tsx`: 칸 든 스텝의 「응답 검증」 머리 덧글에 `실패 칸 모음`.
- [ ] **Step 2: RED** — `pnpm test statusMode FlowOutline SettingsPage Inspector.sections`.
- [ ] **Step 3: 구현**
  - `assertHeadHint`는 조각 순서를 「상태 코드 · 본문 검사 · 실패 칸 · 인코딩」으로 만든다. `setup`이면 머리 색이 warn이다. 이음은 지금 ` · `를 쓰는 ko 함수 꼴을 따른다(필요하면 `assertHeadWith(head, piece)` 하나로 묶는다 — 기존 글 바이트 그대로).
  - Inspector는 `step.failure_fields === undefined ? undefined : inSetup ? "setup" : "collect"`를 넘긴다.
  - FlowOutline은 넓게 보기 칩 묶음 조건에 `step.failure_fields !== undefined`를 더한다. 칩은 본문 검사 칩 뒤에 두고 같은 회색 클래스를 쓴다.
  - 설정은 ko 두 키만 더한다. `SettingsPage.tsx:65`·`:84`가 `desc`·`effect`를 키로 읽으므로 코드 변경은 없다.
  - ADR-0072에 「B2 — 에디터」 절을 더한다. 안 B를 골랐다(목업 경로). 바뀔 때마다 판정하는 GUI 초안과 YAML 창 Zod의 두 길을 적는다. 준비 스텝은 Zod가 아니라 저장 막기로 다룬다(근거 = 「spec에서 바뀌는 것」 — 단추·드래그 옮기기가 조용히 무시됨).
- [ ] **Step 4: GREEN** — 같은 명령 + `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 실패 칸 머리 덧글·넓은 칩·설정 설명 + ADR-0072 B2 (body-check B2 Task 5)`.

---

## 최종 리뷰·라이브 검증 (구현 뒤 — 슬라이스 파이프라인 4·5단계)

- **최종 리뷰**: `handicap-reviewer`. 초점은 셋이다.
  1. 와이어 1:1 — GUI가 쓴 YAML을 엔진 serde가 읽는가(필드 이름·`message` 생략).
  2. 막기 이유 소비처 전부(저장·만들기·복제·이탈·미리 실행·템플릿)가 새 이유를 받는가.
  3. 옛 동작 바이트 — 칸 없는 스텝의 YAML·머리 덧글·칩.
- **보안 게이트**: `finish-slice` §0 grep을 직접 돌린다. 경로 글자는 서버가 다시 검사하므로 새 sink는 없을 것으로 본다. 그래도 grep이 매치하면 `security-reviewer`를 돌린다(working-rules — grep은 하한선). §B145 (3)의 「B2 안내 글」은 열린 안내 마지막 문장으로 채운다.
- **라이브**(`/live-verify`, 워크트리 바이너리 + 응답기 `--body-file`로 `{"code":"E1001","message":"재고 없음"}` 500 응답):

| # | US | 조작 | 기대 |
|---|---|---|---|
| L1 | US1 | `/scenarios/new` 템플릿 → 스텝에 `+ 코드 칸 고르기` → `$.code`·`$.message` → 저장 | `GET /api/scenarios/{id}`의 `yaml`에 `failure_fields:\n  code: $.code\n  message: $.message`(들여쓰기는 스텝 깊이) |
| L2 | US1 | L1 시나리오로 run(VU 2·5초) → `GET /api/runs/{id}/report` | 그 스텝 `failure_fields`에 코드 `E1001`, 건수 = 그 스텝 실패 건수(B1 경로가 에디터 YAML로 돈다) |
| L3 | US1 | `/scenarios/{id}`에서 메시지 칸 지움 → 저장 | YAML에 `message:` 줄 없음 |
| L4 | — | 빈 칸으로 열고 곧장 아래 인코딩 `EUC-KR` 한 번 클릭 · 다시 `모으지 않기` 한 번 클릭 | 둘 다 한 번에 먹힘(EUC-KR 선택됨, 묶음 접힘 — 클릭 삼킴 없음) |
| L5 | — | `$..a..b` 입력 → 다른 스텝 선택 → 저장 단추 | 저장 비활성 + `실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「…」` |
| L6 | — | 칸 든 스텝을 드래그와 단추로 준비 구간에 옮김(각 한 번) · 잘못된 초안만 든 스텝을 드래그로 옮김 | 칸 든 스텝: 옮겨짐, 인스펙터 경고, 저장·미리 실행 비활성 + 이유, `칸 지우기` 뒤 풀림 · 초안만 든 스텝: 옮겨지고 막힘 없음 |
| L7 | — | YAML 창에서 `message: null` 손으로 쓰기 → 닫기 → GUI로 메시지 채움 → YAML 창 다시 열기 | `message:` 줄 하나 |
| L8 | US4 | 칸 없는 기존 시나리오를 열고 다른 칸만 고쳐 저장 · 칸 든 스텝을 클릭만 하고 지나감 | `failure_fields` 키 없음, 「응답 검증」 머리 덧글·넓은 칩이 이 슬라이스 전과 같음 · 저장 단추 비활성(dirty 아님) |
| L9 | US3 | 설정 화면 | 두 줄 설명 보임, ⓘ 열면 ⬆·⬇ 두 블록, 1001 입력 시 범위 밖 안내 |
| L10 | 극단 | 500자 경로·긴 한글 메시지 경로, 창 360px | 칸·요약 줄 넘침 0(rect 실측), 오른쪽 단추 한 줄 |
| L11 | US1 | 넓게 보기 → 스텝 상세 모달에서 칸 고르기 → ESC로 닫기 → 저장 | YAML에 칸 있음(모달에서 친 글자가 남음), 모달 안 레이아웃 넘침 0 |
