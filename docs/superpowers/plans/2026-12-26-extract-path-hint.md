# 에디터에서 막힌 추출 경로 바로 안내하기 (extract-path-hint) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

REVIEW-GATE: APPROVED

**Goal:** QA가 추출 경로·claim 칸에서 실행하지 않고도 안 되는 까닭과 실행 결과를 보고, 화면 위 문제 목록에서 고칠 칸으로 바로 간다.

**Architecture:** 순수 함수 `checkExtractPath`가 엔진 검사기의 규칙을 TS로 옮긴 답을 주고, `testdata/extract_path_cases.json`을 Rust·TS 테스트가 함께 읽어 답과 문장을 묶는다. 추출 구획은 초안에 「보여 줄 때가 되었는가」만 더 가지고, 문제 목록은 저장된 모델로 같은 함수를 부른다. 마우스를 누르는 동안 화면이 밀리지 않게 하는 훅 하나를 두 곳이 쓴다.

**Tech Stack:** TypeScript, React 18, Zustand, vitest, Rust(테스트만).

**Spec:** `docs/superpowers/specs/2026-12-26-extract-path-hint-design.md`(US1–US4). 이 plan과 다르면 spec이 맞다. 시각 기준은 목업 `docs/superpowers/mockups/2026-12-26-extract-path-hint.html`의 ①·② 가·③이다.

## Global Constraints

- 저장·실행을 막지 않는다. 엔진의 제품 코드·API·저장 형식은 0줄(`crates/`에서는 `extract_path.rs`의 `mod tests`만).
- `testdata/extract_path_cases.json`의 답과 문장은 엔진이 낸 값이다. 테스트가 틀리면 파일을 고치지 말고 코드를 고친다. 파일이 틀렸다고 보이면 멈춰 보고한다.
- 적힌 정규식은 화면에서 실행하지도 컴파일하지도 않는다.
- 화면 글은 `ko.ts`에만 두고 아래 표와 글자까지 같다. 백틱으로 감싼 글자는 `CodeText`로 그린다.
- TS `lib`은 ES2022다(`isWellFormed`·`findLast` 없음). `ui/src/scenario/extractPath.ts`에는 import·enum·생성자 매개변수 속성을 쓰지 않는다(Task 6이 node로 바로 읽는다).
- 결함을 변호하는 주석을 달지 않는다. 주석은 지금 코드의 사실만 적는다.
- 테스트 파일을 먼저 고친다(`tdd-guard`). 각 task는 커밋 하나, FOREGROUND 단일 호출(600000 ms), 파이프·`--no-verify` 금지. 커밋 전 `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build`. 커밋 뒤 `git log -1 --oneline`.
- 「되돌려 확인」이 적힌 테스트는 그 줄을 지워 RED를 보고 되돌린다. 결과를 보고서에 적는다.
- 기존 테스트의 단언은 바꾸지 않는다. 깨지면 멈춰 보고한다.

### 문구 (`ko.editor`)

`{무엇}` = `extractPathWhat.path` 「추출 경로」 / `extractPathWhat.claim` 「claim 경로」.

| 키 | 글 |
|---|---|
| `extractPathRefused[이름](무엇)` | `extract_path_cases.json`의 `reasons`(12개, `BadRegex`는 두지 않는다) |
| `extractPathUnreadable(무엇)` | {무엇}를 읽을 수 없습니다 |
| `extractPathHint.noDollar` | `` `$.data.token`처럼 `$`로 시작해 적으세요. `` |
| `extractPathHint.manyCompared` | `` 조건에서 견줄 때는 `@.a`처럼 값 하나를 가리켜야 합니다. `` |
| `extractPathHint.trailingBlank` | 끝에 있는 빈칸을 지우세요. |
| `extractPathHint.other` | 「JSON 경로 쓰는 법」을 확인하세요. |
| `extractPathResult.refused` | 실행하면 이 스텝이 실패합니다. |
| `extractPathResult.refusedDefault` | 기본값이 있어도 실행하면 이 스텝이 실패합니다. |
| `extractPathResult.unreadable` | 실행하면 값을 뽑지 못합니다. |
| `extractPathResult.unreadableDefault` | 실행하면 늘 기본값이 들어갑니다. |
| `extractPathAria(n)` | 추출 {n} 경로 |
| `problemExtractPath(스텝, 변수, 까닭)` | "{스텝}" 스텝의 추출 {변수}: {까닭} |
| `extractPathHelp` | Task 4 |

## Review Focus

1. 한 줄로 적힌 추출이 든 시나리오에서 칸에 들어갔다 그냥 나옴 — YAML 글자가 그대로다(Task 2).
2. 빈 새 줄을 둔 채 다른 줄을 지움 — 편집이 잠기지 않고 새 줄이 남는다(Task 2).
3. 단추를 누른 채 밖에서 떼거나, 오른쪽 단추·끌기로 끝남 — 경고가 옛 모습으로 굳지 않는다(Task 3).
4. 되는 경로를 처음부터 끝까지 적음 — 중간에 경고가 한 번도 뜨지 않는다(Task 3).
5. 준비 스텝·조건 분기·흐름 나누기 안의 스텝에 막힌 경로가 있음 — 목록에 나오고 누르면 그 칸으로 간다(Task 5).

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `testdata/extract_path_cases.json`(새) | 경로 163개와 엔진의 답, 까닭 13개의 문장 |
| `ui/src/scenario/extractPath.ts`(새) | `checkExtractPath` — 글자만 보는 순수 함수 |
| `ui/src/scenario/extractPathText.ts`(새) | 답 → 화면 글(칸 아래, 목록) |
| `ui/src/components/ui/CodeText.tsx`(새) | 백틱 조각을 `<code>`로 |
| `ui/src/components/scenario/pressHold.ts`(새) | `useWhenReleased` — 누르는 동안 앞 값을 유지 |
| `ui/src/components/scenario/ExtractPathHelp.tsx`(새) | 「JSON 경로 쓰는 법」 |
| `ui/src/components/scenario/Inspector.tsx` | 추출 구획의 초안·저장·경고, 구획을 잠깐 펼치기 |
| `ui/src/scenario/store.ts` | `extractEpoch`, `FlowFocus`의 `extract` |
| `ui/src/scenario/problems.ts`, `ValidationBanner.tsx`, `EditorShell.tsx` | 목록 줄과 칸으로 이동 |

---

### Task 1: 규칙과 공용 목록

**Files:**
- Move: `docs/superpowers/specs/2026-12-26-extract-path-hint-tools/extract_path_cases.json` → `testdata/extract_path_cases.json`(`git mv`)
- Create: `ui/src/scenario/extractPath.ts`, `ui/src/scenario/__tests__/extractPath.test.ts`
- Modify: `crates/engine/src/extract_path.rs`(`mod tests`만), `ui/src/i18n/ko.ts`

**Interfaces (Produces):**

```ts
export type PathRefusal = "TooLong" | "FilterDepth" | "ParenDepth" | "SecondDescend" | "DescendInFilter"
  | "SecondList" | "AfterList" | "LongList" | "RootInFilter" | "ManyCompares" | "RegexNotLiteral" | "ManyRegexes";
export type UnreadableHint = "noDollar" | "manyCompared" | "trailingBlank" | "other";
export type PathVerdict = { kind: "ok" } | { kind: "refused"; why: PathRefusal } | { kind: "unreadable"; hint: UnreadableHint };
export function checkExtractPath(path: string): PathVerdict;
```

`ko.editor.extractPathWhat`, `extractPathRefused: Record<PathRefusal, (what: string) => string>`, 위 표의 `extractPathUnreadable`·`extractPathHint`.

- [ ] **Step 1:** 파일을 `git mv`로 옮기고 Rust 테스트를 더한다(`mod tests` 안, `everyday_paths_are_allowed` 뒤).

```rust
    /// 화면 검사기(`ui/src/scenario/extractPath.ts`)와 함께 읽는 목록. 까닭의 `{무엇}`은 부르는 쪽 이름 자리다.
    #[test]
    fn shared_cases_match_the_engine() {
        #[derive(serde::Deserialize)]
        struct Shared {
            reasons: std::collections::BTreeMap<String, String>,
            cases: Vec<(String, String)>,
        }
        let shared: Shared = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/extract_path_cases.json"
        )))
        .expect("extract_path_cases.json");
        let reasons: std::collections::BTreeMap<String, String> = table()
            .into_iter()
            .map(|(why, _, _)| (format!("{why:?}"), why.reason("{무엇}")))
            .collect();
        assert_eq!(shared.reasons, reasons);
        for (path, want) in &shared.cases {
            let got = match read(path) {
                Ok(_) => "ok".to_string(),
                Err(PathError::Unreadable) => "Unreadable".to_string(),
                Err(PathError::Refused(why)) => format!("{why:?}"),
            };
            assert_eq!(&got, want, "{path}");
        }
        for why in reasons.keys() {
            assert!(shared.cases.iter().any(|(_, a)| a == why), "{why}");
        }
    }
```

- [ ] **Step 2:** `cargo test -p handicap-engine --lib shared_cases_match_the_engine` → PASS(엔진은 바꾸지 않았다). 목록의 답 하나를 바꾸면 RED인지 보고 되돌린다.
- [ ] **Step 3:** `extractPath.test.ts`를 쓴다. 파일 읽기는 `jsonPathSimple.test.ts`와 같은 방식.

```ts
const answer = (v: PathVerdict) => (v.kind === "refused" ? v.why : v.kind === "ok" ? "ok" : "Unreadable");
it("목록의 모든 경로에서 엔진과 답이 같다 (잘못된 정규식만 됨으로 본다)", () => {
  expect(shared.cases.length).toBe(163);
  const wrong = shared.cases.filter(([p, a]) => answer(checkExtractPath(p)) !== (a === "BadRegex" ? "ok" : a));
  expect(wrong).toEqual([]);
});
it("까닭 문장이 엔진과 같다", () => {
  const { BadRegex: _, ...reasons } = shared.reasons;
  const mine = Object.fromEntries(Object.entries(ko.editor.extractPathRefused).map(([k, f]) => [k, f("{무엇}")]));
  expect(mine).toEqual(reasons);
});
it.each([
  ["data.token", "noDollar"], [" $.a", "noDollar"], ["", "noDollar"],
  ["$.items[?@.tags[*]=='x'].id", "manyCompared"], ["$.items[?'x'==@.tags[*]].id", "manyCompared"],
  ["$.items[?@.tags[*]=='x'].id ", "manyCompared"],
  ["$.a ", "trailingBlank"], ["$.a\n", "trailingBlank"],
  ["$.a-b ", "other"], ["$.items[", "other"], ["$[?length(@.*)>1]", "other"], ["$[01]", "other"],
])("%j의 갈래는 %s", (p, hint) => expect(checkExtractPath(p)).toEqual({ kind: "unreadable", hint }));
it("되는 경로를 앞에서부터 잘라도 막힘은 나오지 않는다", () => {
  for (const [p, a] of shared.cases) if (a === "ok")
    for (let i = 0; i <= p.length; i++) expect(checkExtractPath(p.slice(0, i)).kind, p.slice(0, i)).not.toBe("refused");
});
```

(lint가 `_`를 거절하면 `delete`한 사본으로.)

- [ ] **Step 4:** `pnpm --dir ui test extractPath` → FAIL(모듈 없음).
- [ ] **Step 5:** `extractPath.ts`와 ko 키를 쓴다. 규칙·순서는 `crates/engine/src/extract_path.rs`의 `Checker`를 함수 단위로 따르고(이름도 `segments`·`bracket`·`string`·`conditions`·`condition`·`operand`·`argument`·`word`), 더하는 규칙은 spec §4다. 확인된 시제품이 `docs/superpowers/specs/2026-12-26-extract-path-hint-tools/rules.ts`에 있다(`strict` 인자는 옮기지 않는다). 시제품에서 바꿀 것:
  - 더한 규칙을 어긴 것은 끝까지 읽은 뒤에만 낸다(`odd`). 그래야 막힘이 이긴다.
  - 짝 없는 대리 문자는 `/\p{Surrogate}/u`로 본다. 앞쪽 대리 이스케이프는 lookbehind 없이: `\u` 뒤 두 글자가 `/^d[89ab]$/i`에 맞는데 `/^D[89AB]$/`가 아니면 읽을 수 없다.
  - `manyCompared` = 비교 양쪽 중 하나가 값 여러 개를 가리키는 `@` 경로. `trailingBlank` = 끝 빈칸(` \t\r\n`)을 지운 글자의 답이 됨. 순서는 noDollar → manyCompared → trailingBlank → other.
  - 한 줄에 여러 문장을 쓴 촘촘한 꼴을 풀어 쓴다.
- [ ] **Step 6:** 같은 명령 → PASS. 되돌려 확인: `count`·`value`의 `@` 경로 규칙 한 줄을 지우면 RED.
- [ ] **Step 7:** 전체 게이트 뒤 커밋 `feat(ui): 추출 경로 검사기와 엔진 공용 목록`.

---

### Task 2: 추출 칸이 저장된 내용을 잃거나 덮어쓰지 않게

**Files:**
- Modify: `ui/src/scenario/store.ts`, `ui/src/components/scenario/Inspector.tsx`
- Test: `ui/src/scenario/__tests__/store.test.ts`, `ui/src/components/scenario/__tests__/Inspector.extract.test.tsx`(새)

**Interfaces (Produces):** store 상태 `extractEpoch: number`(초깃값 0). `DraftExtract`의 모든 갈래에 `saved?: boolean`. `ExtractEditor` 안의 `savable(d: DraftExtract): boolean`(저장할 수 있는 줄).

- [ ] **Step 1:** `Inspector.extract.test.tsx`에 실패하는 테스트를 쓴다. `beforeEach`에서 store를 초기화하고 `localStorage.clear()`. 시나리오는 스텝 하나에 `extract:` 두 줄을 **한 줄 꼴**로: `- { var: a, from: body, path: $.a }`, `- { var: b, from: body, path: $.b }`. 구획은 「값 추출」 단추로 편다.
  1. `칸에 들어갔다 나오기만 하면 YAML 글자가 그대로다` — 첫 경로 칸 클릭 → Tab → `yamlText`가 앞과 `toBe`.
  2. `빈 새 줄을 둔 채 다른 줄을 지워도 편집이 잠기지 않는다` — 「추가」 → 「추출 0 제거」 → `yamlError` null, 저장된 추출의 var는 `["b"]`, 화면의 `var` 칸은 2개(값 `b`, 빈칸).
  3. `저장돼 있던 $. 줄은 칸을 벗어나도 남는다` — 둘째 줄 경로가 `$.`인 시나리오에서 그 경로 칸 클릭 → Tab, 이어 첫 줄 var를 `a2`로 고치고 Tab → 저장된 추출이 두 줄이고 둘째 경로가 `$.`, 첫 var가 `a2`.
  4. `새 줄의 $.은 저장되지 않는다` — 「추가」 → var에 `t` → Tab → 저장된 추출 2줄.
  5. `YAML 창에서 고친 추출이 칸에 나오고 덮어써지지 않는다` — 스텝을 고른 채 `act`로 `setPendingYamlText`(둘째 경로 `$.c`) + `commitPendingYaml` → 둘째 경로 칸 값 `$.c`, 칸 클릭 → Tab 뒤에도 저장된 경로 `$.c`.
  6. `미리 실행 결과에서 더한 추출이 칸에 나온다` — `act`로 `addStepExtract(id, { var: "c", from: "status" })` → `var` 칸 3개, 첫 칸 클릭 → Tab 뒤에도 저장된 추출 3줄.
  7. `저장된 헤더 줄을 본문으로 바꾸면 추출이 남고 경로가 $.이다` — 헤더 추출이 든 시나리오에서 종류를 「본문」으로 → 저장된 추출 수가 그대로이고 그 줄이 `{ from: "body", path: "$." }`.
- [ ] **Step 2:** store 테스트 — `extractEpoch`는 고른 스텝의 추출이 바뀐 `commitPendingYaml`·`addStepExtract`에서만 1 는다. 안 느는 경우: 이름만 바뀐 YAML, 고르지 않은 스텝의 추출, 읽을 수 없는 YAML, `setStepExtract`.
- [ ] **Step 3:** `pnpm --dir ui test Inspector.extract store.test` → 1·2·3·5·6·7과 store 테스트 FAIL, 4 PASS.
- [ ] **Step 4:** store: `extractEpoch`를 `INITIAL`(과 그 `Pick`)에 더하고, 앞뒤 모델에서 `selectedStepId` 스텝의 `extract`를 `JSON.stringify`로 견줘 다르면 1 올린다. `addStepExtract`는 앞 모델을 `commitPendingYaml`을 부르기 전이 아니라 `dispatch` 직전에 잡는다(앞의 것은 `commitPendingYaml`이 센다).
- [ ] **Step 5:** `Inspector.tsx`:
  - 추출 초안의 재시드 `useEffect`를 지우고, `HttpStepInspector`가 `<ExtractEditor key={`${step.id}:${renameEpoch}:${extractEpoch}`} …>`로 새로 만든다. 같은 렌더에서 칸이 새 내용이어야 한다(Task 5가 기댄다).
  - `draftFromExtract`는 `saved: true`. `savable`은 지금의 거르기와 같되 경로 `$.`은 `saved`면 저장한다. `setFromKind`는 `saved`를 이어받는다.
  - `commitDrafts(next)`는 저장한 줄에 `saved: true`를 붙여 `setDrafts`하고, 쓸 목록이 `step.extract`와 같으면(둘 다 `toExtract`를 거쳐 견줌) `setStepExtract`를 부르지 않는다. `remove`도 `commitDrafts`를 쓴다.
- [ ] **Step 6:** 같은 명령과 `pnpm --dir ui test Inspector` → PASS. 되돌려 확인: `key`에서 `extractEpoch`를 빼면 5·6이 RED, `setFromKind`가 `saved`를 이어받지 않으면 7이 RED.
- [ ] **Step 7:** 전체 게이트 뒤 커밋 `fix(ui): 추출 칸이 YAML에서 고친 내용을 덮어쓰거나 줄을 빼지 않게`.

---

### Task 3: 칸 아래 경고

**Files:**
- Create: `ui/src/components/scenario/pressHold.ts`, `ui/src/components/ui/CodeText.tsx`, `ui/src/scenario/extractPathText.ts`
- Modify: `ui/src/components/scenario/Inspector.tsx`, `ui/src/components/scenario/BodyCheckEditor.tsx`(`IssueText`가 `CodeText`를 쓴다), `ui/src/i18n/ko.ts`
- Test: `ui/src/components/scenario/__tests__/pressHold.test.tsx`, `ui/src/scenario/__tests__/extractPathText.test.ts`, `Inspector.extract.test.tsx`

**Interfaces:**
- Consumes: Task 1의 `checkExtractPath`·`PathVerdict`, Task 2의 `saved`·`savable`.
- Produces:

```ts
// pressHold.ts — 마우스 왼쪽 단추를 누르는 동안에는 누르기 직전에 그린 값, 아니면 value.
export function useWhenReleased<T>(value: T): T;
// extractPathText.ts
export type PathField = "path" | "claim";
/** 문제 목록에 쓰는 까닭(결과·힌트·마침표 없음). 되는 경로면 null. */
export function pathReason(field: PathField, v: PathVerdict): string | null;
/** 칸 아래 글. 보이지 않을 칸은 null로 넘긴다. */
export function pathWarnings(o: { path: PathVerdict | null; claim: PathVerdict | null; hasDefault: boolean; inSetup: boolean }): { path: string | null; claim: string | null };
// CodeText.tsx
export function CodeText({ text }: { text: string }): JSX.Element; // 백틱 사이 조각은 <code className="font-mono">
```

- [ ] **Step 1:** `extractPathText.test.ts`: 글을 문자열로 직접 적어 단언한다(ko 함수를 다시 부르지 않는다).

| 넣는 것 | path 글 |
|---|---|
| `$..a..b`, 기본값 없음 | `` 추출 경로에는 `..`를 한 번만 쓸 수 있습니다. 실행하면 이 스텝이 실패합니다. `` |
| 같음, 기본값 있음 | `` 추출 경로에는 `..`를 한 번만 쓸 수 있습니다. 기본값이 있어도 실행하면 이 스텝이 실패합니다. `` |
| `data.id`, 기본값 없음 | `` 추출 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요. 실행하면 값을 뽑지 못합니다. `` |
| 같음, 기본값 있음 | `… 적으세요. 실행하면 늘 기본값이 들어갑니다.` |
| 같음, 기본값 있음, 준비 스텝 | `… 적으세요. 실행하면 값을 뽑지 못합니다.` |
| `$.a `, 기본값 없음 | `추출 경로를 읽을 수 없습니다. 끝에 있는 빈칸을 지우세요. 실행하면 값을 뽑지 못합니다.` |

  더해서: path `data.id` + claim `$..a..b` + 기본값 있음 → path 글은 「적으세요.」에서 끝나고 claim 글은 「claim 경로에는 … 기본값이 있어도 실행하면 이 스텝이 실패합니다.」. 거꾸로도 같다. `pathReason("claim", checkExtractPath("sub"))` = `claim 경로를 읽을 수 없습니다`, 막힘은 마침표 없는 까닭, 됨은 null.

- [ ] **Step 2:** `pressHold.test.tsx`: 값을 그리는 작은 컴포넌트로 — ① 누르기 전에는 바로 바뀜 ② `fireEvent.mouseDown(window)` 뒤 다시 그려도 앞 값, `mouseUp` 뒤 새 값(`waitFor`) ③ `button: 2`로 누르면 붙잡지 않음 ④ `mouseUp` 없이 `dragend`, `contextmenu`, window `blur`, `buttons: 0`인 `mousemove` 각각에서 풀림 ⑤ 누른 채 언마운트하고 새로 그리면 새 값. 되돌려 확인: ④의 처리기를 하나씩 지우면 RED.
- [ ] **Step 3:** `Inspector.extract.test.tsx`에 더한다(경로 글자는 `fireEvent.change`로 넣는다):
  1. `막힌 경로는 적는 중에 까닭이 뜨고 고치면 사라진다` — `$.items[?@..id].id` → 칸의 `aria-describedby`가 가리키는 글이 `추출 경로의 조건 안에서는 ..를 쓸 수 없습니다. 실행하면 이 스텝이 실패합니다.`(백틱은 화면에 없다) → `$.id`로 고치면 글도 `aria-describedby`도 없다. 칸을 벗어나면 막힌 경로도 그대로 저장된다.
  2. `되는 경로를 한 글자씩 적는 동안 경고가 없다` — `$.items[?@.type=='A' && @.on==true].id`를 앞에서부터 한 글자씩.
  3. `읽을 수 없는 경로는 칸을 벗어날 때 뜨고 고치는 동안 남는다` — `data.id` 적는 중 없음 → blur 뜸 → `data.i` 그대로 → `$.data.i` 사라짐 → `$.data.` 없음 → blur 뜸.
  4. `저장돼 있던 읽을 수 없는 경로는 처음부터 뜬다` — 경로와 claim 둘 다.
  5. `새 줄의 $.과 빈 칸에는 뜨지 않는다` — 「추가」 뒤 경로 칸을 그냥 벗어남, 비우고 벗어남. 저장돼 있던 `$.` 줄에는 뜬다. 저장돼 있던 줄의 경로를 비우고 벗어나면 뜨지 않는다.
  6. `기본값 칸에 저장되지 않는 글자만 있으면 기본값이 없는 것으로 적는다` — `data.id` 줄의 기본값 칸에 `{{x}}` → 「값을 뽑지 못합니다.」, `7`이면 「늘 기본값이 들어갑니다.」
  7. `누르는 동안에는 줄이 생기거나 사라지지 않는다` — `data.id`를 적고 `fireEvent.mouseDown(추가)` + `act(() => 칸.blur())` → 경고 없음 → `mouseUp`·`click` → 줄이 하나 늘고 `findBy…`로 경고가 뜸. 기본값 `{{x}}`의 빨간 글도 같은 순서로.
  8. 경고는 줄의 마지막 요소이고 × 단추보다 뒤다(`compareDocumentPosition`).
- [ ] **Step 4:** `pnpm --dir ui test pressHold extractPathText Inspector.extract` → FAIL.
- [ ] **Step 5:** `pressHold.ts`: 모듈에 `held` 하나와 구독자 목록, 구독자가 있을 때만 window 리스너(capture)를 건다. `useSyncExternalStore`로 읽고, 앞 값은 붙잡지 않은 렌더 뒤 `useLayoutEffect`에서 ref에 적는다. 푸는 때는 `mouseup` 뒤 `setTimeout(0)`(같은 순서의 `click`이 먼저 처리된다)과 Step 2 ④의 네 가지. 마지막 구독자가 빠지면 `held = false`.
- [ ] **Step 6:** `Inspector.tsx`: 초안에 `pathShown`·`claimShown`(읽을 수 없음을 보여 줄 때가 되었는가)을 더한다.
  - 켜짐: `draftFromExtract`에서 읽을 수 없으면, 그리고 그 칸의 blur에서 읽을 수 없으면(빈 칸과 `saved`가 아닌 `$.`은 빼고). 꺼짐: `onChange`에서 답이 됨일 때만. `setFromKind`는 `claimShown`을 이어받고, 디코딩을 없애면 함께 지운다.
  - 그리기: 막힘은 늘, 읽을 수 없음은 켜져 있을 때. 빈 칸과 `saved`가 아닌 `$.`은 그리지 않는다. `hasDefault`는 `defaultField(d).default !== undefined`.
  - 줄마다의 글(경로·claim·기본값 오류)을 한 배열로 모아 `useWhenReleased`를 거쳐 그린다. 경고는 `basis-full min-w-0 text-xs text-amber-700 [overflow-wrap:anywhere]`인 `<p>`로 줄의 맨 끝에. 경로 칸에 `aria-label={ko.editor.extractPathAria(idx)}`.
- [ ] **Step 7:** 같은 명령과 `BodyCheckEditor` 테스트 → PASS. 되돌려 확인: `useWhenReleased`를 빼면 7이 RED.
- [ ] **Step 8:** 목업 ①과 나란히 놓고 색·위치·글을 견준다. 전체 게이트 뒤 커밋 `feat(ui): 추출 경로와 claim 칸 아래에 안 되는 까닭을 보임`.

---

### Task 4: 「JSON 경로 쓰는 법」

**Files:**
- Create: `ui/src/components/scenario/ExtractPathHelp.tsx`, `ui/src/components/scenario/__tests__/ExtractPathHelp.test.tsx`
- Modify: `ui/src/i18n/ko.ts`, `ui/src/components/scenario/Inspector.tsx`

**Interfaces:** Consumes `CodeText`, `checkExtractPath`. Produces `ExtractPathHelp(): JSX.Element`(펼침은 자기 상태, 기본 접힘).

`ko.editor.extractPathHelp`:

```ts
{ title: "JSON 경로 쓰는 법",
  lead: "여러 개가 맞으면 첫 번째 값을 씁니다.",
  rows: [
    { label: "이름을 따라가기", examples: ["$.data.token"] },
    { label: "이름에 빈칸이나 `-`가 있을 때", examples: ["$['user name']"] },
    { label: "목록의 첫째 · 마지막", examples: ["$.items[0].id", "$.items[-1].id"] },
    { label: "어디에 있든 이름으로", examples: ["$..id"] },
    { label: "조건에 맞는 항목", examples: ["$.items[?@.type=='A'].id"] },
    { label: "조건 여러 개", examples: ["$.items[?@.type=='A' && @.on==true].id"] },
    { label: "글자가 들어 있는 항목", examples: ["$.items[?search(@.name,'할인')].id"] },
    { label: "글자 전체가 맞는 항목", examples: ["$.items[?match(@.code,'A[0-9]+')].id"] },
  ],
  cannotTitle: "쓸 수 없는 것",
  cannot: [
    "조건 `[?…]` 안의 `..`, `..` 두 번",
    "`['a','b']`처럼 여러 개 고르기를 두 번, 또는 그 뒤에 `*`·`..`·자르기·조건",
    "`match`·`search`의 정규식 자리에 응답 값(`@.code`)",
    "조건 6겹, 괄호 33겹, 정규식 5개, 1,000자 초과",
  ],
  regex: "정규식이 올바른지는 여기서 확인하지 못합니다. 미리 실행으로 확인하세요." }
```

- [ ] **Step 1:** 테스트: 접힌 채 시작(`aria-expanded="false"`, 예시 없음) → 단추를 누르면 `rows`의 예 9개와 `cannot` 4줄이 보임 → 다시 누르면 닫힘. 예 9개는 모두 `testdata/extract_path_cases.json`에 `ok`로 있고 `checkExtractPath`도 됨. `Inspector.extract.test.tsx`: 펼친 뒤 경로 칸에 적고 벗어나도 펼쳐져 있다.
- [ ] **Step 2:** `pnpm --dir ui test ExtractPathHelp Inspector.extract` → FAIL.
- [ ] **Step 3:** 목업 ② 가의 마크업·클래스대로 만든다(`style=`은 같은 값의 Tailwind 클래스로). `ko.editor.extractsHint` 문단과 도움말을 `ExtractEditor` 밖, 「값 추출」 `Section` 안에 차례로 둔다 — `key`로 새로 만들어질 때 닫히지 않게.
- [ ] **Step 4:** PASS 확인, 목업과 대조, 전체 게이트 뒤 커밋 `feat(ui): 추출 구획에 JSON 경로 쓰는 법`.

---

### Task 5: 문제 목록과 칸으로 이동

**Files:**
- Modify: `ui/src/scenario/problems.ts`, `ui/src/scenario/store.ts`(`FlowFocus`), `ui/src/components/scenario/ValidationBanner.tsx`, `EditorShell.tsx`, `Inspector.tsx`, `ui/src/i18n/ko.ts`
- Test: `ui/src/scenario/__tests__/problems.test.ts`, `ui/src/components/scenario/__tests__/ValidationBanner.test.tsx`, `EditorShell.test.tsx`

**Interfaces:**
- Consumes: `checkExtractPath`, `pathReason`, `PathField`, `useWhenReleased`, `CodeText`, Task 2의 `key`·`savable`.
- Produces:

```ts
// problems.ts — index는 저장된 추출 목록의 번호
| { kind: "step"; stepId: string; message: string; extract?: { index: number; field: PathField } }
// store.ts FlowFocus
| { kind: "extract"; stepId: string; index: number; field: PathField }
// ValidationBanner
{ onOpenYaml?: () => void; onSelectStep?: (stepId: string) => void } // 없으면 store의 select
```

- [ ] **Step 1:** `problems.test.ts`:
  - 준비 스텝, 본 스텝, 조건 분기·반복·동시·흐름 나누기 안의 스텝에 막힌 경로를 하나씩 → 모두 나오고 준비 스텝이 먼저다.
  - 한 스텝에 빈 URL과 추출 셋(됨 / `$..a..b` / claim이 `sub`) → URL 줄, 그다음 `{ index: 1, field: "path" }`, `{ index: 2, field: "claim" }`. 첫 글은 `` "s" 스텝의 추출 b: 추출 경로에는 `..`를 한 번만 쓸 수 있습니다 ``, 둘째는 `"s" 스텝의 추출 c: claim 경로를 읽을 수 없습니다`.
  - 디코딩이 있고 claim이 없는 추출, `status` 추출, 잘못된 정규식(`$[?search(@,'(')]`)은 나오지 않는다. `yamlError`가 있으면 추출 줄은 없다.
- [ ] **Step 2:** `ValidationBanner.test.tsx`:
  - 추출 줄을 누르면 `onSelectStep(stepId)`와 `flowFocus` = `{ kind: "extract", … }`. URL 줄은 `onSelectStep`만. 글자에 백틱이 없다.
  - `누르는 동안 목록이 바뀌지 않는다`: 줄 둘(스텝 A·B)에서 B 줄을 `mouseDown` → `act`로 A의 문제를 고침 → 줄이 아직 둘 → `mouseUp`·`click`(B) → B의 id로 불림 → `waitFor` 줄 하나. 마지막 문제를 고치면 뗀 뒤 배너가 없어진다.
  - 스텝 줄이 있으면 목록에 `max-h-40 overflow-auto`, 게이트 오류만이면 없다.
- [ ] **Step 3:** `EditorShell.test.tsx`(스텝 둘, 두 번째 스텝의 두 번째 추출이 막힘, 구획은 접힌 기본값):
  - 줄을 누르면 두 번째 스텝이 골라지고, 「값 추출」이 펼쳐지고, `추출 1 경로` 칸에 초점. `localStorage`의 구획 설정은 바뀌지 않는다. 「값 추출」을 누르면 접히고 설정은 여전히 `extract: false`이며, 목록 줄을 다시 누르면 또 펼쳐진다.
  - 「스텝 넓게」와 「변수 넓게」 각각에서 상세 창이 열리고 그 칸에 초점. URL 줄도 상세 창을 연다.
  - 앞에 저장되지 않은 줄이 있을 때: 추출 셋(셋째가 막힘)에서 첫 줄의 var를 지우고 벗어난 뒤 목록 줄을 누르면 화면의 셋째 줄 칸에 초점.
- [ ] **Step 4:** 세 파일 테스트 → FAIL.
- [ ] **Step 5:** `problems.ts`: 스텝마다 URL 다음 추출을 본다.
- [ ] **Step 6:** `ValidationBanner.tsx`: `const shown = useWhenReleased(problems)`로 그린다(건수·게이트 단추 포함, `yamlError` 안내는 `shown`에 게이트가 있을 때). 누를 때 `problems`에 그 줄이 없으면 같은 `stepId`·`message`인 지금 줄의 번호를 쓰고, 그것도 없으면 스텝만 고른다. `onSelectStep`을 먼저, `requestFlowFocus`를 나중에 부른다(`jumpToStep`의 `flushSync`가 상세 창이 열리기 전에 초점 처리를 끝내 버린다). 글은 `CodeText`, 줄 단추에 `[overflow-wrap:anywhere]`.
- [ ] **Step 7:** `EditorShell.tsx`: TrustBoard의 `onSelectStep`을 이름 있는 함수로 빼 배너에도 넘긴다. `flowFocus` effect에 `extract` 갈래 — `[data-extract-field="{index}:{field}"]`를 `scrollIntoView?.({ block: "center" })` 뒤 `focus()`.
- [ ] **Step 8:** `Inspector.tsx`: `flowFocus`가 `extract`면 **렌더 중에** `peekStep` 상태를 그 스텝으로 세운다(effect로 하면 `EditorShell`이 칸을 찾을 때 아직 없다). 「값 추출」은 `sectionPrefs.extract || peekStep === step.id`면 펼침. 누르면 `peekStep`을 지우고, 보이던 상태가 저장된 설정과 같을 때만 설정을 뒤집는다. 경로·claim 칸의 `data-extract-field` 번호는 `savable`인 줄만 센 번호이고, 아닌 줄에는 없다.
- [ ] **Step 9:** PASS 확인. 되돌려 확인: `useWhenReleased`를 빼면 Step 2 둘째가 RED, `savable` 대신 화면 번호를 쓰면 Step 3 셋째가 RED.
- [ ] **Step 10:** 목업 ③과 대조, 전체 게이트 뒤 커밋 `feat(ui): 문제 목록에 막힌 추출 경로를 보이고 그 칸으로 이동`.

---

### Task 6: 큰 비교와 라이브 검증 (orchestrator)

- [ ] **Step 1:** `docs/superpowers/specs/2026-12-26-extract-path-hint-tools/README.md`의 순서로 저장소 사본에서 `rows.jsonl`을 만들고, `cmp.ts` 사본의 import를 제품의 `checkExtractPath`로 바꿔 돌린다(답은 Task 1의 `answer`로 바꾼다). 통과 = 어긋난 것이 `BadRegex`뿐이고 되는 경로에 낸 경고가 0개. 숫자를 build-log에 적는다.
- [ ] **Step 2:** `/live-verify`로 워크트리의 바이너리와 새로 빌드한 `ui/dist`를 띄우고 spec §7의 표를 `/scenarios/new`와 `/scenarios/{id}`에서, 1440px와 1024px에서 돈다. 클릭이 밀리는지는 `mouse.down` → 80 ms → `mouse.up`으로 누르고 줄 수로 판정한다. 대조로 `useWhenReleased`를 뺀 빌드에서 같은 절차가 실패하는 것을 한 번 본다.
- [ ] **Step 3:** 극단값: 1,001자 경로, 60자 스텝 이름과 빈칸 없는 60자 변수 이름, 문제 60건. 구획·목록에서 `scrollWidth <= clientWidth`, 배너 높이와 편집 격자가 화면에 남는지를 rect와 스크린샷으로 본다.
- [ ] **Step 4:** 미리 실행의 까닭 문장이 칸 아래 까닭과 글자까지 같은지, 도움말의 `search` 예로 값이 뽑히는지 확인한다.
- [ ] **Step 5:** `handicap-reviewer`(최종). `security-reviewer`는 `finish-slice` §0 grep의 결과대로. 둘 다 `APPROVED`면 `/finish-slice`.
