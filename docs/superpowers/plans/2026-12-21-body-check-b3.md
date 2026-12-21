# 응답 본문 검사 B3 — 실패 응답 칸 보여 주기 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** QA가 리포트 스텝 표에서 칸(`failure_fields`)을 고른 스텝의 코드별 건수·메시지 상태를 본다(기본 접힘, 접힌 줄에 상위 코드). 인쇄 보고서 단계 표에 한 줄, CSV에 덧붙인 묶음, XLSX에 `FailureFields` 시트가 같은 숫자를 싣는다.

**Architecture:** 리포트 JSON(`steps[].failure_fields`)은 B1에서 끝났다 — 화면·인쇄는 그것을 읽어 그리기만 한다. 순수 함수 모듈 `ui/src/report/failureFields.ts` 하나가 「보일지·무엇을 보일지·서버 글자를 어떻게 안전하게 보일지」를 정하고, 화면(`StepStatsTable`)과 인쇄(`print/stepTable.ts`)가 둘 다 이것을 쓴다. 내보내기는 컨트롤러 `export.rs`의 자식 모듈 `export/failure_codes.rs`가 CSV 묶음·XLSX 시트를 쓴다(리포트를 만드는 길은 그대로 — `report_csv`·`report_xlsx`가 이미 `attach_failure_fields`를 거친 리포트를 받는다, `api/runs.rs:2268`·`:2338`). 측정 검증 도구(`crates/verify`)는 새 묶음·시트를 「아는 것」으로만 맞춘다.

REVIEW-GATE: APPROVED

**Tech Stack:** TypeScript·React(Vitest + RTL + user-event, Tailwind 3.4 — `line-clamp-*` 내장), Rust(controller `csv`·`rust_xlsxwriter`, verify `calamine`). 엔진·proto·migration·리포트 JSON은 바꾸지 않는다.

**Spec:** `docs/superpowers/specs/2026-12-20-body-check-b-design.md` — B3 = **R9**(리포트 화면)·**R10**(내보내기·인쇄) + 보안 노트 roadmap §B145 (3). B3가 끝나면 조각 B 셋이 끝난다(릴리즈는 마무리 때 사용자와).

**목업(시각 기준 — 「참고용」 아님):** `docs/superpowers/mockups/2026-12-21-body-check-b3.html`. 사용자가 2026-12-21에 **안 B**(스텝 줄 바로 아래 요약 줄, 누르면 그 자리에서 펼침)와 숫자(펼친 표 10줄 · 120자 넘는 값 3줄 · 인쇄 상위 3개 · 인쇄 코드 24자), 인쇄는 코드·건수만, CSV·XLSX는 0건 갈래도 줄을 씀을 골랐다. 쓰는 것: ② 안 B(접힌 줄·펼친 줄), ③ 극단값, ④ 기록 없음, ⑤ 360px(sticky), ⑥ 인쇄, ⑦ CSV. ① 안 A는 쓰지 않는다. 목업 바탕은 흰 카드, 실제 스텝 표도 흰 카드(`PageSection`) 위라 같다.

## 사용자 스토리 (US) — spec에서 그대로, B3 해당분

- **US1**: QA가 200이나 500으로 응답하면서 JSON `code`·`message` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 코드 칸 `$.code`·메시지 칸 `$.message`를 고르고 run을 돌리면 — 성공하면 리포트에서 그 스텝 실패 종류 아래에 코드별 건수가 보이고, 메시지는 「모두 같음」인지 「여러 가지 — 처음 받은 것」인지 구분되어 보인다. 코드별 건수의 합 + 「값을 뽑지 못함」(본문 없음·JSON 아님·칸 없음·객체·배열·null) + 「그 밖의 값」이 그 스텝의 실패 건수와 같다(화면·CSV·XLSX·인쇄 같은 숫자).
- **US2**: QA가 리포트를 「유지 구간 기준」으로 보면 — 성공하면 코드별 건수와 「모두 같음」 표시도 그 구간 안만 기준으로 하고, 그 기준의 실패 건수와 합이 맞는다. (B3: 화면·내보내기는 서버가 준 그 기준의 리포트를 그대로 그린다 — 새 계산 없음.)
- **US3(B3 부분)**: … 넘친 값은 「그 밖의 값 N건(종류 상한 K개)」으로, 리포트에 그 run이 쓴 상한이 적혀 있다.
- **US4(B3 부분)**: QA가 칸을 고르지 않은 스텝이나 옛 run의 리포트를 보면 — 성공하면 리포트는 예전과 똑같다(화면 DOM·인쇄·CSV·XLSX 바이트).

## Global Constraints

- **숫자(사용자 결정 2026-12-21)**: 펼친 표 처음 `10`줄 + 「모두 보기」 · 접힌 줄·인쇄의 상위 코드 `3`개 · 화면에서 `120` 코드포인트를 넘는 값은 3줄(`line-clamp-3`) + 「전체 보기」 · 인쇄 코드 글자 `24` 코드포인트 + `…` · 인쇄에 메시지 없음 · CSV·XLSX는 0건 갈래도 줄을 씀.
- **보이는 조건(화면·인쇄 같음)**: 스텝에 `failure_fields` 키가 없거나 `error_count === 0`이면 아무것도 그리지 않는다(A2 실패 종류와 같은 규칙). `counts === null`이고 오류가 있으면 「기록 없음」 글.
- **서버 글자 다루기(§B145 (3))**: 코드·메시지 글자는 React 글자 노드로만(`dangerouslySetInnerHTML`·`innerHTML` 금지), 화면에서는 `<bdi>`로 감싼다. 보이지 않거나 방향을 바꾸는 글자는 `visibleText`가 `[U+XXXX]`(대문자 16진 4자리 이상)로 바꾼다 — 대상 코드포인트: `0x00`–`0x1F`, `0x7F`–`0x9F`, `0x00AD`, `0x034F`, `0x061C`, `0x180E`, `0x200B`–`0x200F`, `0x2028`–`0x2029`, `0x202A`–`0x202E`, `0x2060`–`0x2069`, `0xFEFF`, `0xFFF9`–`0xFFFB`, `0xE0000`–`0xE007F`. 인쇄도 값을 `<bdi>`로 감싼다(보통 오른쪽→왼쪽 글자가 건수를 반대편으로 끌어가지 않게 — §B145 (3)). 길이 판정(120·24)은 `visibleText` 뒤의 코드포인트 수로. 긴 값 칸은 `[overflow-wrap:anywhere]`.
- **문구(byte-exact — `ui/src/i18n/ko.ts`, ADR-0035)**. 화면 `ko.report.failureFields`:
  - 접힌·펼친 머리 `실패 응답 코드 {n}가지` · 상위 뒤 `외 {n}가지` · 요약 갈래 `값을 뽑지 못함`·`그 밖의 값` · 요약 구분 ` · ` · 표 접근 이름 `{스텝} 실패 응답 코드`.
  - 펼친 머리 줄 `코드 칸 ` + `<code>{code_path}</code>` + (메시지 칸이 있으면) ` · 메시지 칸 ` + `<code>{message_path}</code>` + ` · 이 run의 상한: 값 {K}가지 · 값 길이 {L}자`(K·L은 `toLocaleString("en-US")`).
  - 열 `코드`·`건수`·`메시지` · 칩 `모두 같음`·`여러 가지` · `처음 받은 것:` · `메시지 없음` · 처음 받은 것이 메시지 없음 `처음 받은 것: 메시지 없음` · 처음 받은 것이 기록 못 함 `처음 받은 것: 기록 못 함(메시지 상한)` · `알 수 없음(메시지 상한)` + HelpTip `부하기마다 기억할 수 있는 메시지 종류({K}가지)가 차서 이 코드의 메시지를 모두 기록하지 못했습니다.` · 잘림 칩 `앞 {L}자`.
  - `모두 보기 ({n}가지)` ↔ `처음 10줄만 보기` · 값 `전체 보기` ↔ `줄이기`.
  - 갈래 줄 `값을 뽑지 못함 — 본문 없음` + 흐린 `(보내기·본문 읽기 실패, 보내지 않음)` · `값을 뽑지 못함 — JSON 아님` · `값을 뽑지 못함 — 칸 없음` · `값을 뽑지 못함 — 객체·배열·null` · `그 밖의 값` + 흐린 `(종류 상한 {K}가지를 넘음)` + HelpTip `「그 밖의 값」: 부하기마다 먼저 나온 {K}가지만 기억하고 그 뒤 새 값은 여기에 셉니다. 여러 부하기를 합친 뒤에는 건수 많은 {K}가지만 보이고 나머지도 여기에 더합니다.`
  - 노란 안내(`role="note"`, 그 밖의 값 > 0) `그 밖의 값이 {n}건입니다. 코드 칸이 시각·ID처럼 매번 다른 값을 가리키고 있지 않은지 확인하세요.`
  - 기록 없음 `실패 응답 코드 — 기록 없음: 이 스텝의 1초 기록 일부가 없거나 맞지 않아 코드별 건수를 보이지 않습니다(옛 버전 부하기가 섞였거나 받을 때 맞지 않는 기록을 뺀 경우). 오류 수는 그대로 맞습니다.`
  - 인쇄 `ko.print.columns`: `실패 코드(` + `<code>{code_path}</code>` + `): ` · 코드 `<code>{값}</code> <b>{건수}</b>` · 마지막 상위 코드 뒤 ` 외 {n}가지` · ` · 값을 뽑지 못함 <b>{n}</b>`(합 > 0) · ` · 그 밖의 값 <b>{n}</b>`(> 0) · 기록 없음 `기록 없음`.
- **조각 잇기(화면 접힌 줄·인쇄 같음)**: 조각 = [상위 코드 각각(마지막 코드 뒤에만 ` 외 {n}가지`)] + [`값을 뽑지 못함 {n}`(합 > 0)] + [`그 밖의 값 {n}`(> 0)], 빈 조각 없이 ` · `로 잇는다 — 코드가 0개면 첫 조각이 `값을 뽑지 못함`(머리 `실패 응답 코드 0가지`는 그대로, 사실이므로). 코드와 그 건수는 한 덩어리(`whitespace-nowrap` 요소)로 묶고 ` · `는 덩어리 밖에 둔다(ui/CLAUDE.md `.p-setup-code` 함정 — 코드와 건수가 갈라진 줄에 놓이면 이웃 코드의 건수로 읽힌다).
- **건수 글자**: 화면 `toLocaleString("en-US")`, 인쇄 `fmtCount`(`print/format.ts:34`).
- **CSV 묶음(R10, 목업 ⑦)**: 스텝 표·A2 실패 종류 묶음 뒤에 빈 줄 + 머리 `step_id,kind,code,code_truncated,count,message_state,message,message_truncated`. `kind` ∈ `code`·`no_body`·`not_json`·`missing`·`not_scalar`·`other`·`not_recorded`. 묶음은 `failure_fields` 키를 가진 스텝이 하나라도 있을 때만. 스텝 순서는 `report.steps` 순서, 키 있는 스텝마다: 기록 있음 → 코드 줄들(서버 순서) + 갈래 다섯 줄(0건 포함, 위 순서) · 기록 없음 → 오류 > 0일 때만 `not_recorded` 한 줄(나머지 칸 빈 칸). `message_state` = `same`·`no_message`·`varies`·`varies_no_message`·`varies_unrecorded`·`unknown`, 메시지 칸을 안 고른 스텝은 빈 칸. `message` = `same`의 글자 또는 `varies`의 처음 받은 글자, 그 밖은 빈 칸. 불 칸은 `true`/`false`, 해당 없으면 빈 칸. 글자 칸(`step_id`·`code`·`message`)은 `csv_text`.
- **XLSX 시트 `FailureFields`**(`FailureKinds` 바로 뒤): 열 `step_id`·`name`·`kind`·`label`·`code`·`code_truncated`·`count`·`message_state`·`message`·`message_truncated`·`code_path`·`message_path`·`max_values`·`max_chars`. 줄은 CSV와 같다. `label` = 코드 `코드` · 갈래는 화면 갈래 줄 글(흐린 덧말 없이) · `not_recorded` = `기록 없음`. `code_path`·`message_path`·`max_values`·`max_chars`는 그 스텝의 모든 줄(`not_recorded` 포함)에 싣고, 메시지 경로가 없으면 그 칸만 빈 칸. 글자는 `put_text`, 숫자는 `write_number`, 불은 `write_boolean`. 행 한도는 `failure_kinds_plan`·`failure_kinds_truncated_text`를 그대로 쓴다.
- 커밋·게이트: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 `git diff --cached --name-only`, cargo 커밋은 수 분). UI 게이트 `pnpm lint && pnpm test && pnpm build`. 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `tdd-guard`: 테스트 파일 편집을 가장 먼저.

## 목업에서 바뀌는 것 (plan 판단 — 마무리 때 §B (0) 사용자 확인 대기)

- 목업 ⑦ 덧말 「코드 칸·메시지 칸 경로와 상한은 XLSX 시트 머리 위 두 줄에만」은 스텝마다 경로가 달라 두 줄에 담을 수 없다 → XLSX는 줄마다 `code_path`·`message_path`·`max_values`·`max_chars` 열(위 Global Constraints). CSV는 목업 그대로(경로·상한 없음).
- 목업 ② 접힌 줄은 코드 셋뿐인 예만 그렸다 → 코드가 넷 이상이면 셋째 뒤 `외 {n}가지`, 그 밖의 값 > 0이면 `그 밖의 값 {n}`도 붙인다(인쇄와 같은 조각 함수 — 숨은 건수가 없게).
- 목업 ⑤의 좁은 폭 `table-fixed w-full` + colgroup은 쓰지 않는다 — 넓은 폭(①–③ 내용 폭)과 한 마크업으로 두려고 자동 표 + `max-w-full` + 칸 안 `<div>`의 `max-w-[24rem]`·`max-w-[36rem]`(칸 `<td>`의 max-width는 브라우저가 지키지 않는다) + `[overflow-wrap:anywhere]`로 줄인다. 360px에서 넘침 0은 라이브 L3이 rect로 잰다 — 넘치면 목업 ⑤ 방식으로 돌아간다.
- 요약 단추의 접근 이름은 머리 글(`실패 응답 코드 {n}가지`)만(`aria-label`) — 서버 값 최대 1,000자 셋이 읽히지 않게. 보이는 글은 머리로 시작하므로 이름-보이는 글 규칙을 지킨다.
- 막대(waterfall) 보기에는 A2 실패 종류처럼 넣지 않는다(표 보기 「칩」으로 바꾸면 보임). `StepStatsTable`이 마운트되는 두 자리(막대 데이터 없는 run의 표·막대 데이터 있는 run의 「칩」 보기)에서 모두 보인다.

## Review Focus

1. **칸 없는 스텝·옛 run의 화면 DOM**: 스텝 줄 `className`·`tbody` 자식 수가 지금과 같아야 한다(report CLAUDE.md 「덧붙일 땐 뒤 형제로」) → Task 2 `no_key_dom_unchanged`.
2. **띄어쓰기 없는 1,000자 값·코드 1,000가지·창 360px·「통계 더 보기」를 연 표(표 전체가 `whitespace-nowrap`, `StepStatsTable.tsx:200`)**: 표가 상자를 넘지 않고 10줄·3줄 제한이 걸려야 한다 → Task 2 `first_ten_then_show_all`·`long_value_clamped`, 넘침은 jsdom이 못 보므로 라이브 L3(rect 실측).
3. **서버가 방향 바꾸기·폭 없는 글자·HTML 꼴 글자를 코드로 보냄**: 보이는 `[U+…]`로, 태그는 글자로 나와야 한다(코드·건수 흉내 금지) → Task 1 `visible_text_escapes`, Task 2 `hidden_chars_visible`.
4. **기록 없음 스텝·오류 0 스텝**: 「기록 없음」은 0건과 다른 글로, 오류 0이면 줄 없음 — 화면·인쇄·CSV가 같은 규칙 → Task 1 `view_null_and_unrecorded`, Task 3 `print_unrecorded_and_zero`, Task 4 `csv_not_recorded_only_with_errors`.
5. **서버 값이 `=`·`+`·`-`·`@`로 시작하거나 CR/LF를 품음**: CSV 칸이 수식이 되거나 줄이 깨지면 안 된다 → Task 4 `csv_formula_guard_and_newlines`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `ui/src/report/failureFields.ts`(새) | 보일 모델·요약 조각·`visibleText`·길이 판정·상수 | 1 |
| `ui/src/i18n/ko.ts` | `ko.report.failureFields`(1) · `ko.print.columns` 코드 줄(3) | 1·3 |
| `ui/src/components/report/FailureCodesRows.tsx`(새) | 요약 줄 + 펼친 줄(`<tr>` 둘) | 2 |
| `ui/src/components/report/StepStatsTable.tsx:199`–`:200`·`:261`–`:430` | 스텝마다 `FailureCodesRows` 끼우기·위 줄 테두리 · 칸 든 스텝이 있을 때만 스크롤 상자 `[container-type:inline-size]` | 2 |
| `ui/src/print/stepTable.ts:180`·`:255` + 손으로 `StepRow`를 만드는 테스트 픽스처 | 줄 모델에 `codes`(필수) | 3 |
| `ui/src/print/components/StepCodeTable.tsx:123`–`:133` 뒤 | 코드 줄 | 3 |
| `ui/src/print/print.css:324`–`:332` 뒤 | `.p-codes`·`.p-code-pair` | 3 |
| `crates/controller/src/export/failure_codes.rs`(새) | CSV 묶음·XLSX 시트 | 4 |
| `crates/controller/src/export.rs:996`–`:1010`·`:1420` | 부르기 + `mod failure_codes;` | 4 |
| `crates/verify/src/exports_xlsx.rs:28`·`:713`, `crates/verify/src/exports.rs:1012`, `crates/verify/tests/exports_xlsx_test.rs:1020`·`:2014`–`:2020` | 새 시트·묶음을 아는 것으로 + 고정된 시트 수·불변식 테스트 | 4 |
| `docs/adr/0072-failure-fields.md` | B3 절 | 4 |

---

### Task 1: 보일 모델 — `ui/src/report/failureFields.ts` + 화면 문구

**Files:**
- Create: `ui/src/report/failureFields.ts`, `ui/src/report/__tests__/failureFields.test.ts`
- Modify: `ui/src/i18n/ko.ts`(`ko.report.failureKinds` 뒤에 `failureFields` — Global Constraints 화면 문구 전부)

**Interfaces — Produces:**
```ts
import type { FailureFieldsReport, ReportStep } from "../api/schemas";
export type FailureCodeRow = NonNullable<FailureFieldsReport["counts"]>["codes"][number];
export type FieldBranch = "no_body" | "not_json" | "missing" | "not_scalar";
export const BRANCH_ORDER: readonly FieldBranch[]; // no_body, not_json, missing, not_scalar
export const CODES_FIRST_ROWS = 10;
export const CODES_SUMMARY_TOP = 3;
export const LONG_VALUE_CHARS = 120;
export const PRINT_CODE_CHARS = 24;
type Paths = { codePath: string; messagePath?: string; maxValues: number; maxChars: number };
export type StepCodesView =
  | (Paths & { kind: "unrecorded" })
  | (Paths & {
      kind: "counts";
      codes: FailureCodeRow[];                              // 서버 순서 그대로
      branches: { branch: FieldBranch; count: number }[];  // 0건 뺌, BRANCH_ORDER 순
      unextracted: number;                                  // 네 갈래 합
      other: number;
    });
/** 키 없음·오류 0 → null. counts null → unrecorded. */
export function stepCodesView(step: Pick<ReportStep, "failure_fields" | "error_count">): StepCodesView | null;
/** 접힌 줄·인쇄가 같이 쓰는 조각: 상위 top개, 나머지 가짓수, 뽑지 못함 합, 그 밖의 값. */
export function codesSummary(v: Extract<StepCodesView, { kind: "counts" }>, top: number):
  { top: FailureCodeRow[]; more: number; unextracted: number; other: number };
export function visibleText(s: string): string;   // Global Constraints 대상 → `[U+XXXX]`
export function cpLength(s: string): number;      // 코드포인트 수
export function isLongValue(shown: string): boolean;     // cpLength > LONG_VALUE_CHARS
export function clipPrintValue(shown: string): string;   // cp ≤ 24면 그대로, 넘으면 앞 24cp + "…"
```

- [ ] **Step 1: 실패하는 테스트** (`failureFields.test.ts`)
  - `view_null_and_unrecorded`: 키 없음 → null · 키 있음 + `error_count: 0` → null · `counts: null` + `error_count: 5` → `{kind:"unrecorded", codePath:"$.code", maxValues:100, maxChars:200}`(메시지 경로 없으면 `"messagePath" in v === false`).
  - `view_counts`: 목업 예(코드 E1001 150·E2002 40·E3003 6, `no_body 0, not_json 8, missing 4, not_scalar 0, other 0`, error 208) → `branches` = `[{not_json,8},{missing,4}]`, `unextracted` 12, `other` 0, `codes` 길이 3 순서 그대로.
  - `summary_top_more`: 코드 5개 → `codesSummary(v, 3)` = 상위 3 + `more: 2`; 코드 2개 → `more: 0`; 코드 0개·뽑지 못함 12 → `top` 빈 배열·`unextracted: 12`.
  - `visible_text_escapes`: `"E1\u202E00"` → `"E1[U+202E]00"` · `"a\u200Bb"` → `"a[U+200B]b"` · `"x\ny"` → `"x[U+000A]y"` · `"\uFEFF"` → `"[U+FEFF]"` · `"가나<b>"` 그대로 · `"😀"` 그대로(서로게이트 쌍 보존) · `"a\u0085b"` → `"a[U+0085]b"` · `"\u{E0041}"` → `"[U+E0041]"` · `"a\u2028b"` → `"a[U+2028]b"`.
  - `long_and_clip`: `isLongValue("a".repeat(120))` false · 121 true · `"가".repeat(121)` true · `clipPrintValue("A".repeat(24))` 그대로 · 25 → `"A".repeat(24) + "…"` · `"😀".repeat(25)` → 😀 24개 + `…`.
- [ ] **Step 2: RED** — `cd ui && pnpm test report/__tests__/failureFields` → 모듈 없음.
- [ ] **Step 3: 구현** — 위 시그니처. ko 문구는 함수형 키(`summaryHead(n)`·`more(n)`·`limits(k, l)`·`unknownHelp(k)`·`truncated(l)`·`showAll(n)`·`otherNote(k)`·`otherHelp(k)`·`otherHint(n)`·`listLabel(step)`)와 고정 글 키로, 숫자는 함수 안에서 `toLocaleString("en-US")`.
- [ ] **Step 4: GREEN** — 같은 명령 PASS. 되돌려 확인: `visibleText`에서 `0x202A`–`0x202E` 범위를 빼면 `visible_text_escapes`가 RED인지 보고 되돌린다.
- [ ] **Step 5: 커밋** — `feat(ui): 실패 응답 코드 보일 모델·서버 글자 보이게 (body-check B3 Task 1)`.

### Task 2: 리포트 화면 — `FailureCodesRows`(안 B)

**Files:**
- Create: `ui/src/components/report/FailureCodesRows.tsx`, `ui/src/components/report/__tests__/FailureCodesRows.test.tsx`
- Modify: `ui/src/components/report/StepStatsTable.tsx`
- Test: `ui/src/components/report/__tests__/StepStatsTable.test.tsx`(기존 파일에 `no_key_dom_unchanged`), `ui/src/components/report/__tests__/StepPhaseBreakdown.test.tsx`(칩 보기 마운트)

**Interfaces:**
- Consumes: Task 1 전부.
- Produces: `export function FailureCodesRows(props: { view: StepCodesView; stepName: string; colSpan: number }): JSX.Element` — `<tr>` 하나(요약·기록 없음) 또는 둘(펼침). 펼침 상태·「모두 보기」·값별 「전체 보기」는 이 컴포넌트 안 `useState`.

**모양(목업 ② 안 B·③·④·⑤ 마크업·클래스가 기준):**
- 요약 줄 `<tr className="border-b border-slate-100"><td colSpan className="p-0">` 안에 `<div className="sticky left-0 w-[100cqw] max-w-full whitespace-normal pb-2 pl-6 pr-4">`(`whitespace-normal` = 「통계 더 보기」가 표에 건 `whitespace-nowrap`를 끊는다 — 두 sticky div 모두) + 단추(`aria-expanded`, 목업 ② 접힌 줄 클래스: `flex w-full min-w-0 items-baseline gap-2 … text-xs text-slate-600`, 머리 `shrink-0 font-medium text-accent-700`, 조각 `min-w-0 truncate`, 건수 `font-semibold tabular-nums text-red-700`, 코드 `font-mono`). 펼치면 머리만 남고 조각은 빠진다(목업 ② 펼친 상태), 요약 줄 테두리는 펼친 줄로 옮긴다.
- 펼친 줄 `<tr className="border-b border-slate-100 bg-slate-50"><td colSpan className="p-0"><div className="sticky left-0 w-[100cqw] max-w-full whitespace-normal px-6 py-2">`: 머리 줄(경로·상한, 경로는 `[overflow-wrap:anywhere]`) → 표 `max-w-full text-xs`(`aria-label` = `listLabel`) — 코드 칸 `font-mono` 안 `<div className="max-w-[24rem] [overflow-wrap:anywhere]">`, 건수 `text-right tabular-nums font-semibold text-red-700 whitespace-nowrap`, 메시지 칸 안 `<div className="max-w-[36rem] [overflow-wrap:anywhere]">`(메시지 경로 없으면 열 없음) → 「모두 보기」(코드 > 10) → 갈래 `<tbody className="border-t border-slate-200 text-slate-600">`(0건 숨김, 그 밖의 값 > 0일 때만 그 줄) → 노란 안내. 칩·HelpTip은 목업 ③ 클래스.
- 잘림 칩 `앞 {L}자`는 `truncated`가 참이면 늘(값 길이와 상관없이 — L이 120 이하인 run도 잘린 줄 알게). 긴 값: `isLongValue`면 글자를 `<div className="line-clamp-3 [overflow-wrap:anywhere]">`에 넣고 칩 뒤에 `전체 보기` 단추(펼치면 clamp 해제·`줄이기`).
- 서버 글자: `<bdi>{visibleText(s)}</bdi>`.
- 기록 없음: 요약 줄 자리에 단추 없이 글(`pb-2 pl-6 pr-4 text-xs text-slate-500`, 목업 ④).
- `StepStatsTable`: `steps.some((s) => stepCodesView(s) !== null)`일 때만 스크롤 상자 `div.overflow-x-auto`에 ` [container-type:inline-size]`를 더한다(`100cqw`의 기준 — 목업 ⑤; 칸 없는 run의 DOM은 그대로). 스텝마다 `const codes = stepCodesView(s)`; `codes !== null`이면 loop_split 줄 **뒤**, loop_index 펼친 줄 **앞**에 `<FailureCodesRows view={codes} stepName={m?.name ?? s.step_id} colSpan={colSpan} />`. 스텝 줄의 `border-b`는 `codes !== null && !ls`일 때만 뺀다(목업 ② — 요약 줄이 스텝에 붙어 보이게). 그 밖의 경우 클래스 글자 그대로.

- [ ] **Step 1: 실패하는 테스트**
  - `StepStatsTable.test.tsx` **`no_key_dom_unchanged`**(지금 코드에서 이미 GREEN이어야 한다 — 고정용): `failure_fields` 없는 스텝 둘 → 첫 스텝 줄 `className === "border-b border-slate-100 align-top"`, `tbody.children.length === 2`, 스크롤 상자 `className === "overflow-x-auto"`.
  - `StepStatsTable.test.tsx` **`keyed_box_and_row`**: 칸 든 스텝 하나 → 상자 `className === "overflow-x-auto [container-type:inline-size]"`, 그 스텝 줄 `className === "align-top"`, 바로 다음 `tr`이 요약 줄 · 「통계 더 보기」를 연 뒤 요약 줄 sticky div에 `whitespace-normal`.
  - `FailureCodesRows.test.tsx`(`<table><tbody>` 안에 렌더):
    - `summary_row_collapsed`: 목업 예 → 단추 이름에 `실패 응답 코드 3가지`, 글자 `E1001`·`150`·`E2002`·`40`·`E3003`·`6`·`값을 뽑지 못함`·`12`, `aria-expanded="false"`, 표 없음.
    - `summary_more_and_other`: 코드 5개·other 7 → `외 2가지`·`그 밖의 값`·`7`.
    - `expand_shows_table_and_branches`: 단추 클릭 → 표(`주문 조회 실패 응답 코드`) 코드 줄 3 · `모두 같음` + `재고가 부족합니다` · `여러 가지` + `처음 받은 것:` + 글 · `메시지 없음` · 갈래 줄 `값을 뽑지 못함 — JSON 아님` 8·`값을 뽑지 못함 — 칸 없음` 4, `본문 없음`·`그 밖의 값` 줄 없음 · 머리 `이 run의 상한: 값 100가지 · 값 길이 200자`.
    - `message_states_all`: `varies`+`no_message` → `처음 받은 것: 메시지 없음` · `varies`+`unrecorded` → `처음 받은 것: 기록 못 함(메시지 상한)` · `unknown` → `알 수 없음(메시지 상한)` + HelpTip 단추 · `same` 잘림 → `앞 200자` 칩.
    - `truncated_chip_short_limit`: `max_chars: 50`, 50자 코드 `truncated: true` → `앞 50자` 칩 있음, `전체 보기` 없음.
    - `summary_zero_codes`: 코드 0개·`not_json` 12 → 단추 이름 `실패 응답 코드 0가지`, 조각 글자가 `값을 뽑지 못함`으로 시작(앞에 ` · ` 없음).
    - `summary_accessible_name`: 1,000자 코드가 있어도 단추 접근 이름 = `실패 응답 코드 3가지`.
    - `no_message_column_without_message_path`: 열 머리 `메시지` 없음, 머리 줄에 `메시지 칸` 없음.
    - `first_ten_then_show_all`: 코드 12개 → 코드 줄 10 + `모두 보기 (12가지)` → 클릭 → 12 + `처음 10줄만 보기`. 코드 10개 → 단추 없음.
    - `long_value_clamped`: 121자 코드 → 그 칸에 `line-clamp-3` 요소 + `전체 보기` → 클릭 → clamp 클래스 없음 + `줄이기`. 120자 → 단추 없음.
    - `other_hint_and_help`: other 1,234,567 → `role="note"` 글 `그 밖의 값이 1,234,567건입니다. …` + 갈래 줄 `(종류 상한 100가지를 넘음)` · other 0 → note 없음.
    - `unrecorded_text`: 기록 없음 글 그대로, 단추 없음.
    - `hidden_chars_visible`: 코드 `"E1\u202E00"` → `bdi` 안 글자 `E1[U+202E]00` · 코드 `"<b>x</b>"` → 그 `bdi`의 `textContent === "<b>x</b>"`이고 `bdi.children.length === 0`.
  - `StepPhaseBreakdown.test.tsx` **`chips_view_shows_codes`**: phase 있는 스텝 + `failure_fields` → 「칩」 단추 누른 뒤 `실패 응답 코드 3가지` 보임.
- [ ] **Step 2: RED** — `pnpm test FailureCodesRows StepStatsTable StepPhaseBreakdown`(새 셋 RED, `no_key_dom_unchanged`는 GREEN이어야 함 — RED면 지금 값을 잘못 적은 것).
- [ ] **Step 3: 구현** — 위 「모양」대로.
- [ ] **Step 4: GREEN** — 같은 명령 + `pnpm lint && pnpm test && pnpm build`. 되돌려 확인: `StepStatsTable`에서 스텝 줄 `border-b` 조건을 「늘 뺌」으로 바꾸면 `no_key_dom_unchanged`가 RED, sticky div의 `whitespace-normal`을 빼면 `keyed_box_and_row`가 RED인지 보고 되돌린다.
- [ ] **Step 5: 목업 대조(working-rules §4 — 이 task 직후)**: orchestrator가 워크트리 컨트롤러 + `ui/dist`로 칸 든 run 하나를 만들어 리포트 화면과 목업 ②·③을 1400px·360px 스크린샷으로 나란히 본다(다른 점은 고치거나 §B에).
- [ ] **Step 6: 커밋** — `feat(ui): 리포트 스텝 표 실패 응답 코드 줄(안 B) (body-check B3 Task 2)`.

### Task 3: 인쇄 — 단계 표 코드 줄

**Files:**
- Modify: `ui/src/print/stepTable.ts`(`StepRow`에 필수 `codes: StepCodesView | null`, `:255` 근처에서 `r ? stepCodesView(r) : null`) + `StepRow`를 손으로 만드는 픽스처에 `codes: null`(`pnpm build`가 찾는다 — 지금 `kinds:`를 쓰는 곳: `passedLatency.test.tsx`·`stepStatus.test.ts`·`chartModel.test.ts`·`speedFixtures.ts`·`sentences.test.ts`·`statsTable.test.ts` 등, `grep -rln 'kinds: ' ui/src/print/__tests__`), `ui/src/print/components/StepCodeTable.tsx`(`row.kinds` 블록 뒤), `ui/src/print/print.css`(`.p-root .p-codes` — `font-size: 7.5pt; color: #334155; margin-top: 0.4mm; overflow-wrap: anywhere;`, `b` = `.p-kinds b`와 같음, `code` = `font-family: ui-monospace, monospace; font-size: 7pt;`, 짝 덩어리 `.p-root .p-code-pair { white-space: nowrap; }`), `ui/src/i18n/ko.ts`(`ko.print.columns` — Global Constraints 인쇄 문구)
- Test: `ui/src/print/__tests__/stepTable.test.ts`, `ui/src/print/__tests__/PrintDocument.test.tsx`

**Interfaces:** Consumes Task 1 `stepCodesView`·`codesSummary`·`visibleText`·`clipPrintValue`·`CODES_SUMMARY_TOP`.

- [ ] **Step 1: 실패하는 테스트**
  - `stepTable.test.ts` **`print_unrecorded_and_zero`**: 키 없음 → `codes === null` · 오류 0 → null · `counts: null` + 오류 → `kind: "unrecorded"`.
  - `PrintDocument.test.tsx`:
    - **`print_codes_line`**: 목업 예 → 그 스텝 칸 글자에 `실패 코드($.code): E1001 150 · E2002 40 · E3003 6 · 값을 뽑지 못함 12`(textContent, 공백 정규화).
    - **`print_codes_more_other_clip`**: 코드 5개(첫 코드 30자 `"A".repeat(30)`)·other 3 → `A`×24 + `…` 포함, `외 2가지`, `그 밖의 값 3`, 메시지 글이 문서 어디에도 없음(메시지 `"메시지비밀"` 넣고 `not.toContain`).
    - **`print_unrecorded_line`**: `실패 코드($.code): 기록 없음`.
    - 칸 없는 스텝 → `.p-codes` 없음.
    - **`print_pairs_and_bdi`**: 코드마다 `.p-code-pair` 하나(안에 `bdi` + `b`), ` · `는 짝 밖 · `.p-code-pair` 수 = 상위 코드 수 · 코드 0개면 `): ` 바로 뒤가 `값을 뽑지 못함`.
- [ ] **Step 2: RED** — `pnpm test print/__tests__/stepTable print/__tests__/PrintDocument`.
- [ ] **Step 3: 구현** — `<div className="p-codes">` 안에 조각을 `Fragment`로(목업 ⑥, 「조각 잇기」 규칙). 짝 = `<span className="p-code-pair"><code><bdi>{clipPrintValue(visibleText(v))}</bdi></code> <b>{fmtCount(n)}</b></span>`. 인쇄 문서는 React 글자로만.
- [ ] **Step 4: GREEN** — 같은 명령 + `pnpm lint && pnpm test && pnpm build` + `just verify-print-test`(인쇄 낱말을 바꿨으므로 — ui/CLAUDE.md:180).
- [ ] **Step 5: 커밋** — `feat(ui): 인쇄 단계 표 실패 코드 줄 (body-check B3 Task 3)`.

### Task 4: CSV 묶음·XLSX 시트 + 측정 검증 도구 + ADR

**Files:**
- Create: `crates/controller/src/export/failure_codes.rs`(`#[cfg(test)] mod tests` 포함)
- Modify: `crates/controller/src/export.rs`(`mod failure_codes;` · CSV 실패 종류 묶음 블록이 닫힌 `:1010` 뒤·`report.setup` 갈래 앞 · `:1422` `FailureKinds` 시트 뒤), `crates/verify/src/exports_xlsx.rs`(`KNOWN_SHEETS` 11개, `sheet_wanted`), `crates/verify/src/exports.rs`(`compare_csv` 블록 고르기), `docs/adr/0072-failure-fields.md`(B3 절)
- Test: 새 모듈 안 단위 테스트 · `crates/verify/tests/exports_xlsx_test.rs`(`kinds_book_of` 꼴로 책을 만들어) · `crates/verify/tests/exports_test.rs`(`with_kinds` 꼴). 시트 묶음에 줄이 하나(`FailureFields 있음`) 늘어 기존 verify 테스트가 묶음 줄 수·글자를 고정했으면 같이 고친다(`cargo nextest run -p handicap-verify`로 찾는다).

**Interfaces — Produces (모듈 안, `pub(super)`):**
```rust
pub(super) fn write_csv_block(out: Vec<u8>, report: &ReportJson) -> Vec<u8>; // 키 가진 스텝 없으면 out 그대로
pub(super) fn write_sheet(wb: &mut Workbook, report: &ReportJson, names: &HashMap<String, String>);
fn write_sheet_limited(wb: &mut Workbook, report: &ReportJson, names: &HashMap<String, String>, max_rows: usize);
```
부모의 `csv_text`·`put_text`·`failure_kinds_plan`·`failure_kinds_truncated_text`·`XLSX_MAX_ROWS`는 `super::`로 쓴다(사본 금지). 모듈 이름을 `failure_codes`로 하는 것은 `crate::failure_fields`(B1 집계)와 헷갈리지 않게. 리포트 픽스처는 새 모듈의 `mod tests` 안에서 `super::super::tests::report_with_steps`(`export.rs:2109`, `pub`)를 쓰고 스텝은 이 모듈 테스트에서 만든다(`step()` 도우미는 비공개). `write_sheet`의 `names`는 `report_to_xlsx`가 `FailureKinds` 시트와 함께 한 번만 만든 `main_step_names` 결과를 넘긴다(YAML 두 번 읽지 않게).

- [ ] **Step 1: 실패하는 테스트**(새 모듈)
  - `csv_block_rows_and_zero_branches`: 목업 예 스텝(메시지 same·varies·no_message) → 블록 글자 전부를 리터럴로 단언(목업 ⑦ 첫 여덟 줄과 같은 꼴, 0건 갈래 줄 포함).
  - `csv_absent_without_key`: 키 가진 스텝 없음 → 입력 바이트 그대로.
  - `csv_not_recorded_only_with_errors`: `counts: None` + 오류 3 → `sid,not_recorded,,,,,,` · 오류 0 → 그 스텝 줄 없음(다른 스텝이 키를 가져 묶음은 있음).
  - `csv_formula_guard_and_newlines`: 코드 `=HYPERLINK("x")`·메시지 `-1\r\n2` → 그 칸이 `'=…`·`'-1…`로 시작하고, csv 크레이트로 다시 읽으면 한 줄·칸 8개.
  - `csv_message_state_words`: varies+no_message → `varies_no_message`, 빈 message · varies+unrecorded → `varies_unrecorded` · unknown → `unknown` · 메시지 경로 없음 → 빈 칸 셋.
  - `xlsx_sheet_rows_and_limit`: `write_sheet_limited(max_rows 6)`에 줄 7개 → `calamine`으로 읽어 자료 4줄 + `… (잘림: 나머지 3줄)`, 머리 열 14개 이름 그대로, `code_truncated` 칸이 불, `count` 칸이 숫자, `label` 칸 글(`코드`·`값을 뽑지 못함 — JSON 아님`), 시트 순서 `FailureKinds` 바로 뒤(`report_to_xlsx` 전체로 한 번).
  - verify `exports_xlsx_test.rs` **`failure_fields_sheet_known`**: 리포트 `steps[0].failure_fields` 있음 + 책에 `FailureFields` → 시트 묶음에 `모르는 시트` 없음·`FailureFields` 있음 칸 일치 · 키 없는 리포트 + 그 시트 → 있음 칸 불일치(`true` 대 `false`).
  - verify `exports_test.rs` **`csv_failure_fields_block_known`**: 머리 `step_id,kind,…` 블록이 든 CSV를 `compare_csv`에 넣으면 키 있는 리포트에서는 스텝 표 묶음에 「모르는 줄」이 없고, 키 없는 리포트에서는 생긴다.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller -E 'test(failure_codes::tests)'` · `cargo nextest run -p handicap-verify -E 'test(failure_fields)'`.
- [ ] **Step 3: 구현** — Global Constraints CSV·XLSX 규칙대로. verify는 내용을 맞대지 않는다(verify의 시험 시나리오는 칸을 고르지 않아 이 블록이 생기지 않는다 — ADR에 적는다): CSV 블록 머리 첫 두 칸 `step_id`·`kind` + 리포트에 `failure_fields` 키가 있으면 알려진 블록으로 건너뜀, XLSX `KNOWN_SHEETS`에 `FailureFields`(10개 → 11개) + `sheet_wanted` `"FailureFields" => steps 중 failure_fields 키 있음`. `READ_SHEETS`에는 넣지 않는다(`Stairs`처럼 있고 없음만) → `every_compared_sheet_is_read`(`exports_xlsx_test.rs:2014`)의 예외에 `FailureFields`를 더하고 길이 단언을 `KNOWN_SHEETS.len() - 2`로, 주석도 「`Stairs`·`FailureFields`만 예외」로 · `:1020`의 `10 + …`을 `11 + …`로.
- [ ] **Step 4: GREEN** — 같은 명령 + `cargo nextest run -p handicap-verify`(고정 테스트 둘) + `cargo nextest run -p handicap-controller --test old_run_bytes_test`(옛 run CSV·XLSX 바이트 — 픽스처를 다시 만들지 말 것, 깨지면 구현이 틀린 것) → `cargo build --workspace` 뒤 커밋(게이트가 fmt·clippy·nextest를 돈다). 되돌려 확인: `csv_text`를 빼면 `csv_formula_guard_and_newlines`가 RED인지 보고 되돌린다.
- [ ] **Step 5: ADR** — ADR-0072에 「B3 — 보여 주기」 절: 안 B(목업 경로)·숫자·인쇄 메시지 없음·CSV `kind` 열과 0건 줄·XLSX 경로 열(「목업에서 바뀌는 것」)·서버 글자 `visibleText`+`<bdi>`·verify는 아는 것으로만. spec 상태 줄은 마무리(`/finish-slice`) 때 고친다.
- [ ] **Step 6: 커밋**(background, 다른 cargo 금지) — `feat(controller): 실패 응답 코드 CSV 묶음·XLSX FailureFields 시트 + verify 인식 + ADR-0072 B3 (body-check B3 Task 4)`.

---

## 최종 리뷰·라이브 검증 (구현 뒤 — 슬라이스 파이프라인 4·5단계)

- **최종 리뷰** `handicap-reviewer`(`APPROVED`만): ① 와이어 1:1 — Zod `FailureFieldsReportSchema`와 Rust `FailureFieldsReport`의 상태 낱말이 화면·CSV 낱말과 맞나 ② 옛 run 바이트(화면 DOM·인쇄·CSV·XLSX) ③ 화면·인쇄·CSV·XLSX가 같은 숫자(갈래 합·순서).
- **보안 게이트**: 서버 값을 화면·인쇄·파일에 처음 보이므로 grep과 무관하게 `security-reviewer`(`APPROVED`만) — §B145 (3) 항목별(React 글자·`<bdi>`·`visibleText`·`csv_text`·`put_text`·행 한도·인쇄 `innerHTML` 없음).
- **라이브**(`/live-verify`, 워크트리 바이너리 + 응답기 `--body-file`):

| # | US | 조작 | 기대 |
|---|---|---|---|
| L1 | US1 | 응답 500 `{"code":"E1001","message":"재고 없음"}` + 칸 `$.code`·`$.message` 시나리오로 run(VU 2·5초) → 리포트 화면 | 요약 줄 `실패 응답 코드 1가지 E1001 {n}`, n = 「오류」 칸 숫자; 펼치면 `모두 같음 재고 없음`, 상한 머리 줄 |
| L2 | US1 | L1 run의 CSV·XLSX(curl)·인쇄 화면 | 같은 n, CSV 갈래 다섯 줄 0, XLSX `FailureFields` 시트 |
| L3 | 극단 | 설정 상한 1,000·1,000, 응답 코드 = 띄어쓰기 없는 1,000자 + `\u202E` 섞은 값, 코드 칸 경로 500자 → run → 창 1400·360px × 「통계 더 보기」 닫힘·열림 × (measure_phases run이면) 칩 보기 | 3줄 clamp·`앞 1,000자`·`[U+202E]` 보임, 펼친 줄·요약 줄·머리 줄 `scrollWidth ≤ clientWidth`이고 sticky div 오른쪽 ≤ 스크롤 상자 오른쪽(rect 실측), 가로로 밀지 않고 읽힘 · 인쇄 화면에서 코드 짝마다 `getClientRects().length === 1` |
| L4 | US2 | 유지 구간 있는 run(계단 아닌 VU 고정 + 램프)에서 기준 바꾸기 | 두 기준 모두 코드 합 + 갈래 = 그 기준 「오류」 칸 |
| L5 | US4 | 칸 없는 시나리오 run · B3 전에 만든 옛 run | 리포트 화면에 요약 줄 없음, CSV·XLSX에 묶음·시트 없음 |
| L6 | — | measure_phases run(응답 지연 ≥ 50ms) → 막대 보기 ↔ 칩 보기 | 칩 보기에서만 요약 줄 |

- 데스크톱 맥 앱(WKWebView)의 sticky·`cqw`는 이 Mac에서 띄워 보지 않는다(Safari 16 이상 지원 — 라이브는 Chromium). §B에 「맥 데스크톱 화면 미실측」으로 남긴다.
