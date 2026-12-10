# 인쇄 숫자 맞대기 조각 B1 (비교 인쇄) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 인쇄 판에 비교 시험 넷을 되살리고, 검사기가 비교 인쇄 화면 24개를 열어 여덟 묶음(요약판은 넷)의 숫자를 두 run의 리포트 JSON에서 따로 계산한 기대 글자와 맞댄다.

**Architecture:** 검증 도구(Rust)는 `Suite::Print`에서 비교 시험을 빼던 거름을 없앤다. 검사기(Node)는 지금 구조를 그대로 쓴다 — 브라우저에서 날것을 뜨는 `extract.mjs`가 비교 화면의 머리 상자·종합 상자·요약 문장·표를 더 뜨고, 순수 부분에 변화 분류·글자(`change.mjs`)·조사(`josa.mjs`)·비교 화면 구조(`dom-compare.mjs`)·묶음(`check-compare-head.mjs`·`check-compare-tables.mjs`)·쌍과 화면 목록(`compare.mjs`)을 더한다. 흐름(`cli.mjs`)은 `raw.json`의 `run_ids`를 읽어 비교 시험을 돌고, 보고서는 같은 틀에 비교 화면 덩어리를 싣는다.

**Tech Stack:** Rust(`crates/verify`), Node ≥ 20 ESM(빌드 없음), `playwright`·`yaml`(버전 그대로), `node --test`, just. 새 의존성 없음.

**Spec:** `docs/superpowers/specs/2026-12-10-verify-print-compare-design.md` — 이 plan은 **B1**만 한다(R1–R26, R33–R35 가운데 B1 몫, §5의 B1 줄). B2(R27–R32)는 다음 plan.

REVIEW-GATE: APPROVED

## Global Constraints

- 검사기는 `ui/src`의 어떤 파일도 불러 쓰지 않는다. 낱말은 `ui/src/i18n/ko.ts`에서 **읽어 옮겨 적고**(`words.mjs`, 줄 끝 주석에 `ko.ts` 열쇠 — `test/words.test.mjs`가 대조한다), 식은 spec F6–F13을 읽어 따로 쓴다. `ui/src`는 고치지 않는다.
- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다.
- 전체 판·짧은 판의 시험 목록·줄 수는 바뀌지 않는다(전체 판 1194줄). 검증 보고서의 글자는 Task 1의 인쇄 덧말 한 곳만 바뀐다(네 갈래 글 모두에 있어 모든 판의 보고서에 실린다). 인쇄 판의 앞 21개 시험과 run 하나의 화면 44개·묶음 396개도 그대로다.
- 비교 시험을 인쇄 판에 넣어 기존 비교 내보내기 맞대기가 어긋나면 **멈추고 보고한다**. 덮지 않는다(`crates/verify/CLAUDE.md`).
- 대상에서 온 글자(화면 글자·단계 이름·기대 글자)는 `Bundle.bad`에 그대로 싣고, 자르기(64자)·이스케이프는 `report.mjs`가 한다. 보고서·`print-raw.json`에 호스트·사용자·IP·포트·경로·run 라벨·시나리오 이름을 싣지 않는다.
- 묶음의 판정 = `bad.length === 0 && cells >= 1`. 새 묶음도 칸 0개가 되지 않게 구조 칸을 센다(Task마다 적었다).
- 화면 글자와 기대 글자는 `norm()`을 거쳐 맞댄다(기대 글자는 묶음의 `cmp` 한 곳에서).
- 커밋: `git commit -F <파일>`, 파이프 금지, `--no-verify` 금지. cargo 영향 커밋은 수 분 걸린다(단일 foreground 호출, 600000ms). `scripts/` 아래는 커밋 게이트가 돌리지 않으므로 검사기를 고친 task는 커밋 전에 `just verify-print-test`를 직접 돌린다. 워크트리 격리 세션은 `;`·`|`·`$( )`가 든 git 명령을 거부한다 — 단독 호출로.
- 한글 글은 리포의 문체(「~다」 평서, 풀어 쓴 낱말)를 따른다.
- 테스트의 화면 글자는 검사기의 글자 함수로 만들지 않고 **손으로 적는다**(자기 자신과 맞대지 않게). 이 plan에 적은 글자는 2026-12-10 `scripts/verify-print/src/format.mjs`에 값을 넣어 본 것이다.

## Review Focus

1. **이전·이후가 뒤바뀐 화면** — 값이 모두 리포트에 있는 숫자여도 줄마다 이전 칸에 이후 값이 찍혔으면 불일치다. 머리의 id 둘만이 아니라 표마다 잡혀야 한다(Task 4 `kpi_sides_swapped`, Task 5 `db_sides_swapped`·`err_sides_swapped`·`speed_sides_swapped`).
2. **경계에 놓인 변화** — 차이가 꼭 5ms·꼭 5%·꼭 0.0005인 줄이 화면과 다른 쪽으로 분류되면 화살표·낱말·종합 상자 개수가 한꺼번에 어긋난다. 경계값 표로 못박는다(Task 2 `classify_boundaries`).
3. **한쪽에만 있는 단계와 값이 없는 쪽** — 「–」가 0으로, 또는 0이 「–」로 맞대어지면 안 된다. 실행 안 된 쪽의 오류율·건수는 「–」, 실행됐고 0건이면 `0`이다(Task 5 `err_not_executed_side_is_dash`, `db_missing_side`).
4. **참고용 상자가 조건이 같은 쌍에 뜸** — 숫자는 다 맞아도 불일치다(Task 4 `reference_on_identical_pair`).
5. **요약판에서 문장이 일부만 빠짐** — 2번 줄은 있는데 5번 줄이 없는 요약판은 불일치다. 「한눈에 보기」 칸이 있는 요약판에서 2번 줄이 없는 것도 불일치다(Task 4 `summary_partial_lines`·`unshortened_summary_requires_lines`).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/cases.rs` | `suite()`의 인쇄 판 갈래가 비교 시험 넷을 뒤에 싣는다 |
| `crates/verify/src/report.rs` | 「판단할 수 없는 것」 글의 인쇄 덧말(R25) |
| `crates/verify/tests/print_suite_test.rs` | 인쇄 판 25개 목록 |
| `scripts/verify-print/src/words.mjs` | 비교 화면 낱말(옮겨 적은 것) |
| `scripts/verify-print/src/josa.mjs` (새) | 조사 고르기 |
| `scripts/verify-print/src/change.mjs` (새) | 변화 분류, 핵심 지표 줄 모델, 종합 상자 개수·결론, 덤벨 줄 값 |
| `scripts/verify-print/src/extract.mjs` | 비교 화면의 날것을 더 뜬다(`readCompareScreen`) |
| `scripts/verify-print/src/dom-compare.mjs` (새) | 날것 → `CompareScreen` |
| `scripts/verify-print/src/compare.mjs` (새) | 잰 순서, 화면 목록, 간단한 쌍, 조건이 같은 쌍, 단계 줄 순서 |
| `scripts/verify-print/src/check-compare-head.mjs` (새) | 머리·종합 상자·핵심 지표 표·요약 문장 |
| `scripts/verify-print/src/check-compare-tables.mjs` (새) | 덤벨 표 둘·오류 표·속도 구간 비교 표 |
| `scripts/verify-print/src/check.mjs` | `checkCompareScreen`, 갈래 목록, 기다린 갈래 |
| `scripts/verify-print/src/cli.mjs` | `casesOf`의 `run_ids`, `--pair`, 비교 시험 돌기 |
| `scripts/verify-print/src/report.mjs` | 비교 화면 덩어리, 「확인된 것 / 판단할 수 없는 것」 글 |
| `scripts/verify-print/test/*.test.mjs`·`fixtures-compare.mjs` (새) | 단위 테스트 |
| `docs/dev/measurement-verification.md` | §8에 비교 인쇄 |

## 함께 쓰는 형 (모든 task가 이 이름을 쓴다)

앞 조각의 `Table`·`Bundle`·`seen`은 그대로다(`docs/superpowers/plans/2026-12-10-verify-print-a1.md` 「함께 쓰는 형」).

```js
// 비교 화면에서 읽은 것. 글자는 norm()을 거친 것. 없는 자리는 null·빈 배열.
// CompareScreen = {
//   runs: Array<{ role: string, shortId: string|null, verdict: string }>,   // 머리의 run 상자(화면 순서). shortId = "#" + 여섯 글자
//   box: { big: string, total: string|null, better: string|null, similar: string|null, worse: string|null,
//          verdictLine: string|null, ref: boolean } | null,                 // 종합 상자. ref = 「조건이 달라 단정하지 않음」 줄이 있음
//   lines: string[],                                                        // 요약 문장(<li>) 순서대로. 까닭 덧줄(.p-cmp-reason)은 뗀다
//   kpi: Table|null,      // 핵심 지표 표. headers = 이름 칸 뺀 머리글, 줄의 name = 지표 이름(작은 풀이 글자 뗌),
//                         // 변화 칸: cells = 「▲ 200% 증가」 같은 앞 글자, smalls = [낱말]
//   db: DbTable|null, dbm: DbTable|null,                                    // 95%·평균 덤벨 표(이어진 조각을 이은 것)
//   err: { table: Table, notes: string[], stars: number } | null,           // 오류 표, 표 아래 덧글, 「*」가 붙은 칸 수
//   speed: { table: Table, own: Array<string|null> } | null,                // 속도 구간 비교 표. own[i] = i째 줄의 「<경계> 기준」 작은 글자
// }
// DbTable = { rows: Array<{ name: string, note: string|null, value: string, words: string }>, fragments: number }
//   name = 줄 이름(번호 + 이름, 덧말 뗌) · note = 「(이후 측정에 없음)」 같은 덧말 · value = 「이전 → 이후 (+N%)」 · words = 둘째 줄 글자

// 리포트 둘에서 만든 것(검사기의 기대값 재료)
// Side = { id: string, run: object, report: object }                        // /api/runs/{id} 와 /api/runs/{id}/report
// Pair = { before: Side, after: Side }                                      // 잰 순서로 놓은 것
// MetricRow = { key, name, beforeText, afterText, cls, lead, word, major, standardOnly, isNew, pct }
//   key ∈ "error_rate"|"p99_ms"|"p95_ms"|"p90_ms"|"mean_ms"|"max_ms"|"rps"|"count"
//   cls ∈ "better"|"worse"|"similar"|"up"|"down"|"none"   (B1의 간단한 쌍에는 "reference"가 없다)
//   lead = 변화 칸의 앞 글자(「▲ 200% 증가」·「= ±5% 이내」·「–」) · word = 낱말 · pct = 변화율(없으면 null)
// Answer = "improved"|"worsened"|"mixed"|"similar"

// 비교 화면 하나의 결과(ScreenResult에 더하는 칸)
// CompareScreenResult = { kind: "standard"|"summary", basis: null, bundles: Bundle[], opened: boolean, note?: string,
//                         pair: { before: string, after: string }, how: "pair"|"reversed"|"default"|"baseline" }
//   pair의 값은 "#"+여섯 글자. how = 화면을 연 꼴(R5).
// RunResult에 더하는 칸: runIds?: string[]  (비교 시험이면 run id들, runId는 null)
```

---

### Task 1: 검증 도구 — 인쇄 판에 비교 시험 넷 (R1–R3·R25)

**Files:**
- Modify: `crates/verify/src/cases.rs` (`pub fn suite`의 `Suite::Print` 갈래 — `grep -n 'Suite::Print =>' crates/verify/src/cases.rs`)
- Modify: `crates/verify/src/report.rs` (글자 「(run 하나의 인쇄는 `just verify-print`가 따로 본다)」 — `grep -n 'run 하나의 인쇄는' crates/verify/src/report.rs`로 자리를 모두 찾는다)
- Test: `crates/verify/tests/print_suite_test.rs`

**Interfaces:**
- Produces: `--suite print`의 시험 25개(끝 넷이 `cmp_change`·`cmp_steps`·`cmp_setup`·`cmp_over60`). 붙기 방식 `raw.json`의 그 넷은 `compare: true`·`run_ids`를 싣는다(지금 동작 그대로).

- [ ] **Step 1: 테스트를 먼저 고친다** — `print_suite_test.rs`에서
  - `print_suite_lists_21_cases`를 `print_suite_lists_25_cases`로 바꾸고 목록 끝에 `"cmp_change", "cmp_steps", "cmp_setup", "cmp_over60"`를 더한다.
  - `print_cases_have_full_conditions`의 `assert_eq!(own.len(), 19)`를 `23`으로.
  - 새 테스트 `print_compare_cases_match_full`: 인쇄 판의 `cmp_*` 넷마다 전체 판의 같은 id와 `compare.as_ref().unwrap().runs.len()`이 같고(3·2·3·2), run마다 `profile`·`duration_secs`가 같다.
  - `full_and_short_lists_unchanged`는 그대로 둔다.
  - 보고서 글 테스트: `grep -n 'run 하나의 인쇄는' crates/verify/src crates/verify/tests -r`로 그 글자를 못박은 테스트를 찾아 기대 글자를 「(인쇄는 just verify-print가 따로 본다)」로 바꾼다(원문에 백틱이 없다 — 더하지 않는다). 없으면 `crates/verify/src/report.rs`의 인라인 테스트 모듈에 `cannot_judge_mentions_verify_print`(네 갈래 글 모두에 새 글자가 있고 옛 글자가 없다)를 더한다.
- [ ] **Step 2: 돌려서 실패를 본다** — `cargo nextest run -p handicap-verify print_suite` → 목록 길이 21 ≠ 25로 FAIL.
- [ ] **Step 3: 고친다** — `Suite::Print` 갈래: `full_cases()`를 한 번 만들어 한 run짜리(지금 거름 그대로)를 먼저 싣고, `crit_pass_case()`·`crit_fail_case()`를 싣고, 그 뒤에 전체 판의 `compare.is_some()`인 시험을 전체 판 순서대로 싣는다(`cmp_change`는 전체 판의 5초짜리). 주석도 고친다. `report.rs`의 글자 「(run 하나의 인쇄는 just verify-print가 따로 본다)」 네 곳을 「(인쇄는 just verify-print가 따로 본다)」로 바꾼다.
- [ ] **Step 4: 통과를 본다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 5: 커밋** — `feat(verify): 인쇄 판에 비교 시험 넷 (verify-print B1)`.

---

### Task 2: 조사·낱말·변화 분류와 줄 모델 (R13의 식·R19·R33)

**Files:**
- Create: `scripts/verify-print/src/josa.mjs`, `scripts/verify-print/src/change.mjs`
- Modify: `scripts/verify-print/src/words.mjs`, `scripts/verify-print/test/words.test.mjs`
- Test: `scripts/verify-print/test/josa.test.mjs`, `scripts/verify-print/test/change.test.mjs`

**Interfaces:**
- Consumes: `format.mjs`의 `fmtCount`·`fmtPct`·`fmtRpsNumber`·`fmtMs`·`fmtMeanMs`·`pctText`·`rpsText`·`msExactText`·`hasSample`, `words.mjs`의 `W`.
- Produces:
  - `josa(word: string, pair: "으로/로"|"이/가"|"은/는"): string`
  - `classify(dir: "lower"|"higher"|"neutral", before: number, after: number, floor: number): "better"|"worse"|"similar"|"up"|"down"`
  - `FLOOR = { error_rate: 0.0005, ms: 5, rps: 0, count: 0 }`
  - `cutDirection(before, after, beforeCut, afterCut): "worse"|"better"|null`
  - `pairTexts(kind: "pct"|"ms"|"rps"|"count", before, after, distinct: boolean): { b: string, a: string }`
  - `metricRows(beforeReport, afterReport): MetricRow[]` (여덟 줄, spec F6의 순서)
  - `headline(rows: MetricRow[]): { answer: Answer, total: number, better: number, similar: number, worse: number }`
  - `topRow(rows: MetricRow[], cls: "better"|"worse"): MetricRow|null`
  - `W`에 더하는 열쇠(아래 Step 3).

- [ ] **Step 1: `josa.test.mjs`를 쓴다** — 화면의 규칙(`ui/src/i18n/josa.ts`)을 읽고 같은 표를 따로 못박는다.

```js
test("josa_table", () => {
  assert.equal(josa("0.04초", "으로/로"), "로");        // 받침 없는 한글
  assert.equal(josa("처리량", "은/는"), "은");          // 받침 있는 한글
  assert.equal(josa("오류율", "은/는"), "은");          // ㄹ 받침 + 은/는
  assert.equal(josa("1명", "으로/로"), "으로");
  assert.equal(josa("2개", "으로/로"), "로");
  assert.equal(josa("5ms", "으로/로"), "로");           // ms = 밀리초
  assert.equal(josa("10.0%", "으로/로"), "로");         // % = 퍼센트
  assert.equal(josa("1", "으로/로"), "로");             // 일(ㄹ 받침) + 으로/로
  assert.equal(josa("3", "으로/로"), "으로");           // 삼
  assert.equal(josa("7", "이/가"), "이");               // 칠
  assert.equal(josa("2", "이/가"), "가");               // 이
  assert.equal(josa("사용자", "이/가"), "가");
  assert.equal(josa("슬롯", "이/가"), "이");
  assert.equal(josa("abc", "으로/로"), "(으)로");       // 모르는 끝소리
  assert.equal(josa("", "은/는"), "(은)는");
  assert.equal(josa("3)", "으로/로"), "으로");          // 닫는 괄호는 건너뛴다
});
```

- [ ] **Step 2: `change.test.mjs`를 쓴다**

```js
test("classify_boundaries", () => {
  // 하한 5ms: 차이가 하한보다 작으면 비슷
  assert.equal(classify("lower", 10, 14.999, 5), "similar");
  assert.equal(classify("lower", 10, 15, 5), "worse");
  assert.equal(classify("lower", 10, 15.001, 5), "worse");
  // 5% 이내는 비슷(경계 포함)
  assert.equal(classify("lower", 1000, 1049, 5), "similar");
  assert.equal(classify("lower", 1000, 1050, 5), "similar");
  assert.equal(classify("lower", 1000, 1051, 5), "worse");
  assert.equal(classify("lower", 100, 104.9, 5), "similar");   // 차이가 하한보다 작다
  assert.equal(classify("lower", 100, 105, 5), "similar");     // 꼭 5%
  assert.equal(classify("lower", 100, 105.1, 5), "worse");
  // 오류율 하한 0.0005
  assert.equal(classify("lower", 0.001, 0.0014, 0.0005), "similar");
  assert.equal(classify("lower", 0.001, 0.0015, 0.0005), "worse");
  assert.equal(classify("lower", 0.001, 0.0016, 0.0005), "worse");
  // 이전 0: 비율 규칙이 없다
  assert.equal(classify("lower", 0, 0.02, 0.0005), "worse");
  assert.equal(classify("lower", 20, 5, 5), "better");
  assert.equal(classify("higher", 100, 120, 0), "better");
  assert.equal(classify("higher", 100, 80, 0), "worse");
  assert.equal(classify("neutral", 100, 120, 0), "up");
  assert.equal(classify("neutral", 100, 104, 0), "similar");
  assert.equal(classify("lower", 7, 7, 5), "similar");
});

test("cut_direction", () => {
  assert.equal(cutDirection(10, 60000, false, true), "worse");
  assert.equal(cutDirection(60000, 10, true, false), "better");
  assert.equal(cutDirection(60000, 60000, true, true), null);
  assert.equal(cutDirection(70000, 60000, false, true), null);   // 잘린 이후가 이전보다 작다 — 모름
});

test("pair_texts_digits", () => {
  assert.deepEqual(pairTexts("ms", 96, 104, true), { b: "96ms", a: "104ms" });       // 기본 글자는 둘 다 0.10초
  assert.deepEqual(pairTexts("ms", 96, 104, false), { b: "0.10초", a: "0.10초" });
  assert.deepEqual(pairTexts("pct", 0.0106, 0.0114, true), { b: "1.06%", a: "1.14%" }); // 기본 글자는 둘 다 1.1%
  assert.deepEqual(pairTexts("pct", 0, 0.1, true), { b: "0.0%", a: "10.0%" });
  assert.deepEqual(pairTexts("count", 1234, 1234, false), { b: "1,234", a: "1,234" });
});
```

  이어서 `metricRows`·`headline`·`topRow` 테스트. 리포트는 테스트 안에서 손으로 만든다 — `summary`(`count`·`errors`·`rps`·`mean_ms`·`p95_ms`·`p99_ms`·`stats`)와 `steps`·`sample`만 있으면 된다. 도우미 `rep({ count, errors, rps, p95, p99, mean, p90, max, capped })`를 테스트 파일에 두고(`stats`의 `_us` 값 = ms × 1000) 아래를 못박는다.

  - `metric_rows_slower_with_new_errors`: 이전 `rep({count:1000, errors:0, rps:100, p99:20, p95:20, p90:20, mean:12, max:20})`, 이후 `rep({count:500, errors:50, rps:50, p99:40, p95:40, p90:40, mean:27, max:40})`.
    - 줄 key 순서 = `["error_rate","p99_ms","p95_ms","p90_ms","mean_ms","max_ms","rps","count"]`.
    - `error_rate`: `beforeText "0.0%"`, `afterText "10.0%"`, `cls "worse"`, `lead "▲ 새로 생김"`, `word "나빠짐"`, `isNew true`.
    - `p95_ms`: `"0.02초"` → `"0.04초"`, `cls "worse"`, `lead "▲ 100% 증가"`.
    - `mean_ms`: `"0.01초"` → `"0.03초"`, `lead "▲ 125% 증가"`.
    - `rps`: `"100건/초"` → `"50건/초"`, `cls "worse"`, `lead "▼ 50% 감소"`, `word "나빠짐"`.
    - `count`: `"1,000"` → `"500"`, `cls "down"`, `lead "▼ 50% 감소"`, `word "줄어듦"`.
    - `headline(rows)` = `{ answer: "worsened", total: 5, better: 0, similar: 0, worse: 5 }`.
    - `topRow(rows, "worse").key` = `"error_rate"`(「새로 생김」이 먼저).
  - `metric_rows_similar`: 두 쪽 같은 리포트 → 모든 줄 `cls "similar"`, `lead "= ±5% 이내"`, `word "비슷"`; `headline` = `{ answer: "similar", total: 5, better: 0, similar: 5, worse: 0 }`.
  - `metric_rows_small_diff`: 이전 p95 2ms, 이후 p95 4ms(차이 2ms < 5ms, 비율 100%) → `p95_ms` 줄 `cls "similar"`, `lead "= 차이 작음"`.
  - `metric_rows_faster`: 이전 p95 40 · 이후 p95 20 → `lead "▼ 50% 단축"`, `word "좋아짐"`.
  - `metric_rows_no_passed_side`: 이후가 `count:100, errors:100`이고 `sample: { default: "passed" }` → 응답 시간 여섯 줄의 `afterText "–"`, `cls "none"`, `lead "–"`, `word "–"`; `headline`의 `total`은 2(오류율·처리량만).
  - `metric_rows_no_stats`: 두 쪽 모두 `summary.stats` 없음 → `p90_ms`·`max_ms` 줄은 두 글자 「–」·`cls "none"`, 나머지 응답 시간 줄은 정수 ms 칸(`p95_ms` 등)에서 값을 읽는다.
  - `metric_rows_cut_after`: 이후 `stats.max_us = 60_000_000`·`stats.capped = true`·평균 30,000ms, 이전은 10ms대 → `max_ms` 줄 `lead "▲ 변화율 계산 불가"`·`cls "worse"`·`pct null`; `mean_ms` 줄 `afterText "30.0초 이상"`·`lead "▲ 변화율 계산 불가"`.
  - `metric_rows_cut_both`: 두 쪽 `max_us` 모두 60초 칸 → `max_ms` 줄 `cls "none"`·`lead "–"`.
  - `top_row_null_pct_is_zero`: 나빠진 주요 지표가 `rps`(변화율 0.2)와 `mean_ms`(60초 칸, `pct null`)일 때 `topRow(rows, "worse").key === "rps"`.
  - `headline_mixed`: 좋아짐 1 · 나빠짐 1 → `answer "mixed"`.
  - `under_one_text`: 내보낸 `changeLead("ms", "worse", { pct: 0.004, isNew: false, before: 100, after: 100.4 })` = `"▲ 1% 미만 증가"`, `pct: 0.005` → `"▲ 1% 증가"`(화면에는 나올 수 없는 꼴 — spec R22. 글자 함수만 본다). `changeLead`도 내보낸다: `changeLead(kind, cls, { pct, isNew, before, after }): string`.

- [ ] **Step 3: 낱말을 옮긴다** — `words.mjs`의 `W`에 아래 열쇠를 더하고(줄 끝에 `// ko.ts: print.cmp.…` 주석), `words.test.mjs`의 대조 표에 같은 열쇠를 더한다(파일 머리의 `section(path)` 꼴 그대로).
  - `cmp.metric`: `cmpMetric = { error_rate, p99_ms, p95_ms, p90_ms, mean_ms, max_ms, rps, count }`(여덟 이름), `cmpNotMeasured`.
  - `cmp.change`: `cmpIsNew`·`cmpCutNoPct`·`cmpWithinFive`·`cmpSmallDiff`·`cmpPct(n, word)`·`cmpUnderOne(word)`·`cmpShortened`·`cmpDecreased`·`cmpIncreased`·`cmpBetter`·`cmpWorse`·`cmpSimilar`·`cmpUp`·`cmpDown`·`cmpReference`·`cmpNone`.
  - `cmp.headline`: `cmpWords = { improved, worsened, mixed, similar, reference }`, `cmpTotal(n)`·`cmpBetterCount(n)`·`cmpSimilarCount(n)`·`cmpWorseCount(n)`·`cmpRefLine`(「조건이 달라 단정하지 않음」).
  - `cmp.lines`: `cmpVerdictSame(word)`·`cmpBiggest(name, before, after, change)`·`cmpOpposite(name, before, after, rose)`·`cmpCodeZeroed`·`cmpCodeReduced`·`cmpCodeIncreased`·`cmpCodeAppeared`·`cmpSetupFailed(unit, before, after, rose)`·`cmpRefLineHead`(4번 줄의 고정 앞 글자 「두 측정의 」)와 `cmpRefLineTail`(「 달라 이 비교는 참고용입니다.」). 화면의 낱말 함수는 조각 배열을 돌려주지만 검사기의 것은 이어 붙인 글자 하나를 돌려준다. 조사는 `josa.mjs`로 붙인다. 조사가 칸의 값에 따라 달라지는 함수(`cmpOpposite`·`cmpSetupFailed`)는 `tpl`로 정규식을 만들 수 없다(자리 표시 글자의 끝소리를 모른다) — 묶음은 기대 글자 전체를 만들어 글자까지 맞댄다.
  - `cmp.db`: `cmpDbFaster`·`cmpDbSlower`·`cmpDbSimilar`·`cmpDbOnlyBefore`·`cmpDbOnlyAfter`·`cmpDbValue(before, after)`·`cmpDbPct(sign, n)`.
  - `cmp.err`·`cmp.issues`·`cmp.view`: `cmpErrOther`·`cmpErrOtherNote(parts)`·`cmpErrOtherPart(code, before, after)`·`cmpErrResidual`·`cmpNoResponse`·`cmpNotSent`·`cmpCodeLine(code, name)`, 머리글 `cmpKpiCols = ["이전","이후","변화"]`·`cmpKpiBars`(「한눈에 보기」)·`cmpDbColValue`·`cmpErrColRate`·`cmpErrColChange`·`cmpSpeedColRun`, 절 제목 `cmpSecKpi`·`cmpSecDb`·`cmpSecDbm`·`cmpSecErr`·`cmpSecSpeed`, 역할 `cmpRoleBefore`·`cmpRoleAfter`, `cmpSpeedBoundary(b)`.
  - 코드 이름(`ko.print.table.codeNames`)이 `W`에 이미 있는지 `grep -n 'codeNames' scripts/verify-print/src/words.mjs`로 보고, 없으면 `CODE_NAMES`로 옮기고 대조 테스트를 더한다.
- [ ] **Step 4: 돌려서 실패를 본다** — `node --test scripts/verify-print/test/josa.test.mjs scripts/verify-print/test/change.test.mjs` → 모듈 없음으로 FAIL.
- [ ] **Step 5: `josa.mjs`·`change.mjs`를 쓴다** — 식은 spec F6–F9와 `ui/src/print/compare/change.ts`·`headline.ts`를 **읽고** 따로 쓴다(불러 쓰지 않는다). 못박을 것:
  - 경계 여유 `1e-9`, 비슷 비율 `0.05`, 자릿수 늘리기 2–6.
  - 응답 시간 값: `summary.stats`가 있으면 `_us / 1000`, 없으면 정수 ms 칸(90%·최대는 없음). 60초 칸: `stats`가 있으면 `_us >= 60_000_000`(평균은 `stats.capped`), 없으면 `>= 60000`.
  - 값 없음: 오류율·응답 시간은 그 쪽 `summary.count === 0`이면, 응답 시간은 거기에 더해 `hasSample`이 거짓이면(기본 표본 `passed`인데 통과한 요청 없음 — `summary.count`·`summary.errors`·스텝들의 `not_sent` 합으로) 「–」.
  - `lead`: 분류 없음이면 `"–"`, 비슷이면 `= ` + (값이 같거나 5% 이내 → 「±5% 이내」, 아니면 「차이 작음」), 좋아짐·나빠짐·늘어남·줄어듦이면 화살표(이후 < 이전이면 `▼`, 아니면 `▲`; 60초 칸은 좋아짐이면 `▼`) + 글.
  - `headline`: `major`인 줄(오류율·99%·95%·평균·처리량)의 `better`·`similar`·`worse`만 센다. 좋아짐과 나빠짐이 모두 1 이상이면 `mixed`.
- [ ] **Step 6: 통과를 본다** — `just verify-print-test` 전부 PASS(낱말 대조 포함).
- [ ] **Step 7: 커밋** — `feat(verify-print): 비교 화면의 변화 분류·낱말·조사 (verify-print B1)`.

---

### Task 3: 비교 화면에서 날것을 뜨고 구조로 만든다 (R35)

**Files:**
- Modify: `scripts/verify-print/src/extract.mjs`
- Create: `scripts/verify-print/src/dom-compare.mjs`
- Test: `scripts/verify-print/test/dom-compare.test.mjs`

**Interfaces:**
- Consumes: `dom.mjs`의 `leafHeaders`와 이 task가 내보내는 `sectionKey`·`withoutSmall`, `words.mjs`의 `W`(Task 2의 절 제목·머리글).
- Produces:
  - `toCompareScreen(raw): CompareScreen` (`dom-compare.mjs`, 순수)
  - 브라우저 객체의 `readCompareScreen(url, timeoutMs = 30000): Promise<CompareScreen|null>` (`openBrowser()`가 돌려주는 객체에 더한다 — `readScreen`과 같은 기다림·실패 규칙)
  - 날것에 더하는 칸: `cmpRuns: Array<{ role, text, verdict }>`, `cmpBox: { big, total, better, similar, worse, verdictLine, ref, small } | null`, `cmpLines: string[]`, 표 칸의 `divs: string[]`(칸 바로 아래 `div`들의 글자)·`stars`(칸 글자 속 `*` 수는 구조 단계에서 센다).

- [ ] **Step 1: `dom-compare.test.mjs`를 쓴다** — 날것을 손으로 적어 `toCompareScreen`에 준다(브라우저 없음). 못박을 것:
  - `short_id_takes_last_hash`: `text: "이전 \"#1 배포\" #ABC1232026-12-10 …"` → `shortId "#ABC123"`.
  - `err_row_names`: 오류 표 줄의 `name`이 첫 칸 `divs[0]`(「① a」)이고 빈 글자가 아니다. 핵심 지표 줄의 `name`(첫 칸 글자에서 작은 글자를 뗀 것)도 빈 글자가 아니다.
  - `runs_and_box`: `cmpRuns = [{ role: "이전", text: "이전 #ABC1232026-12-10 10:00 – 10:00 · 판정 기준 미설정", verdict: "기준 미설정" }, …]` → `runs[0] = { role: "이전", shortId: "#ABC123", verdict: "기준 미설정" }`. 실제 화면은 id와 측정 기간 사이에 공백이 없다(`<br />`뿐 — `grep -n 'head.shortId' -A2 ui/src/print/compare/components/CompareHeader.tsx`). 그래서 **마지막 `#` 바로 뒤 ULID 글자(`[0-9A-HJKMNP-TV-Z]`) 꼭 여섯 개**만 읽는다(낱말 경계·공백을 기다리지 않는다). 못 찾으면 `shortId null`.
  - `box_counts`: `cmpBox`의 네 글자·`ref`가 그대로 옮겨지고, `cmpBox`가 없으면 `box null`.
  - `lines_in_order`: `cmpLines` 순서 그대로, 빈 글자는 버리지 않는다.
  - `kpi_table`: 머리글 「지표·이전·이후·변화·한눈에 보기」 → `kpi.headers = ["이전","이후","변화","한눈에 보기"]`, 줄 `name "95% 응답 시간"`(작은 풀이 글자 뗌), 변화 칸 `cells[2] = "▲ 100% 증가"`·`smalls[2] = ["나빠짐"]`.
  - `db_rows_and_fragments`: 「단계별 95% 응답 시간 변화」 절 둘(둘째 제목에 「 (이어짐)」) → `db.rows` 길이 = 두 조각 합, `fragments 2`; 줄 `{ name: "① a", note: null, value: "5ms → 0.02초 (+200%)", words: "느려짐" }`, 덧말 줄 `{ name: "b", note: "(이후 측정에 없음)", … }`.
  - `dbm_separate`: 「단계별 평균 응답 시간 변화」 절은 `dbm`으로 간다(`db`와 섞이지 않는다).
  - `err_two_row_header`: 두 줄 머리글(단계 · 오류율 · [응답 코드별 건수: 500 · 응답 없음] · 변화) → `err.table.headers = ["오류율","500","응답 없음","변화"]`; 칸 「0 → 21*」이면 `stars 1`; 표 아래 덧글이 `notes`.
  - `speed_own_boundary`: 줄 이름 칸의 작은 글자 「0.5초 기준」 → `speed.own = ["0.5초 기준", null]`, 줄 `name`은 「이전」·「이후」.
  - `missing_sections_are_null`: 절이 없으면 `kpi`·`db`·`dbm`·`err`·`speed` 각각 `null`.
  - `garbage_input`: `toCompareScreen(null)`·`toCompareScreen({ sections: "x" })`가 던지지 않고 빈 구조를 낸다.
- [ ] **Step 2: 돌려서 실패를 본다** — 모듈 없음으로 FAIL.
- [ ] **Step 3: `extract.mjs`를 고친다** — `liftRawScreen`에:
  - 표 칸을 뜰 때 복사본에서 `svg`를 지운 뒤 글자를 읽는다(머리글 칸의 눈금 글자·그림 칸의 글자를 버린다 — spec R15). run 하나의 화면 표에는 칸 안 `svg`가 없어 결과가 바뀌지 않는다(`grep -rn '<svg' ui/src/print/components/*Table*.tsx`로 확인하고, 있으면 멈춰 보고한다).
  - 칸마다 `divs`(`:scope > div`의 글자 목록)를 더한다.
  - `.p-cmp-run`마다 `{ role: .p-cmp-tag 글자, text: 상자 전체 글자, verdict: 마지막 span 글자 }`.
  - `.p-cmp-vbox`(첫 것): `big`(`.p-cmp-vbox-big`), `total`(`.p-cmp-vbox-total`), `better`·`similar`·`worse`(`.p-cmp-vbox-small` 안 `b.p-cmp-ok`·`b.p-cmp-same`·`b.p-cmp-bad`), `verdictLine`(`.p-cmp-vbox-verdict`), `ref`(`.p-cmp-vbox-ref`가 있는가), `small`(`.p-cmp-vbox-small` 전체 글자).
  - `.p-cmp-summary ol > li`마다: 복사본에서 `.p-cmp-reason`을 지운 글자.
  - 덧글 선택자 `NOTE`에 `.p-cmp-note`를 더한다(오류 표 아래 덧글이 그 절의 `notes`로 간다).
  - `readCompareScreen`을 더한다: `readScreen`과 같되 끝에 `toCompareScreen`을 부른다. 두 함수가 겹치는 기다림 부분은 안쪽 함수 하나로 묶는다.
- [ ] **Step 4: `dom-compare.mjs`를 쓴다** — 절은 `dom.mjs`에서 `sectionKey`를 내보내 제목(번호·「 (이어짐)」을 뗀 것)으로 묶고, 머리글은 `leafHeaders`로 편다. **줄 이름은 `joinFragments`에 맡기지 않는다** — 그 함수는 이름을 `.p-name`에서만 읽는데(`grep -n 'function bodyRow' -A3 scripts/verify-print/src/dom.mjs`) 비교 화면에서 `.p-name`을 쓰는 표는 속도 구간 표뿐이다. 그래서 줄은 날것 표의 줄에서 직접 만든다: 핵심 지표 표의 이름 = 첫 칸 글자에서 작은 글자를 뗀 것, 오류 표의 이름 = 첫 칸 `divs[0]`(덧말은 작은 글자), 덤벨 줄 = 첫 칸 `divs[0]`(이름)·첫 칸의 작은 글자(덧말)·셋째 칸 `divs[0]`(값)·`divs[1]`(낱말), 속도 구간 표의 이름 = `nameText`. 조각마다 머리글이 다르면 `dom.mjs`와 같은 불일치 표시를 머리글 끝에 덧붙인다. run 상자의 `shortId`는 상자 글자에서 **마지막** `#` + 여섯 글자(라벨에 `#`이 들 수 있다).
- [ ] **Step 5: 통과를 본다** — `just verify-print-test` 전부 PASS(기존 `dom.test.mjs`·`extract.test.mjs` 포함).
- [ ] **Step 6: 커밋** — `feat(verify-print): 비교 화면의 날것과 구조 (verify-print B1)`.

---

### Task 4: 쌍·머리·종합 상자·핵심 지표 표·요약 문장 (R5·R10–R14)

**Files:**
- Create: `scripts/verify-print/src/compare.mjs`, `scripts/verify-print/src/check-compare-head.mjs`
- Create: `scripts/verify-print/test/fixtures-compare.mjs`
- Test: `scripts/verify-print/test/compare.test.mjs`, `scripts/verify-print/test/check-compare-head.test.mjs`

**Interfaces:**
- Consumes: Task 2의 `metricRows`·`headline`·`topRow`·`josa`·`W`, Task 3의 `CompareScreen`, `check-head.mjs`의 `bundle`·`compare`, `steps.mjs`의 `scenarioSteps`·`stripNo`, `template.mjs`의 `tpl`.
- Produces (`compare.mjs`):
  - `orderPair(x: Side, y: Side): Pair` — 잰 순서(`started_at ?? created_at` → `created_at` → id).
  - `compareScreens(runIds: string[], sides: Side[]): Array<{ kind, how, query: string, pair: [string, string] }>` — R5의 목록. `query` = `?runs=…&pair=…`(+ `&kind=summary`, `&baseline=…`), `pair` = 기대 쌍의 run id 둘(놓인 순서는 상관없다 — `orderPair`가 정한다).
  - `isSimplePair(pair: Pair): boolean` — 접근 (라).
  - `sameConditions(pair: Pair): boolean` — R12의 「같으면」(시나리오 글·`profile`·`env`·`status_rule`·`latency_rule`·`worker_breakdown` 길이·`basis.selected`).
  - `stepRows(pair: Pair): Array<{ id, name, presence: "both"|"beforeOnly"|"afterOnly", before: object|null, after: object|null }>` — 한 쪽의 「단계 줄」 = 그 쪽 **시나리오의 단계 + 그 쪽 리포트에만 있는 스텝 id**(화면의 `buildStepTable`과 같다). 줄 순서 = 이후 쪽의 단계 줄 + 이전 쪽에만 있는 단계 줄(spec F11). `presence`는 단계 줄이 어느 쪽에 있는가이고, `before`·`after` = 그 리포트의 스텝 줄(리포트에 없으면 `null` = **실행 안 됨**)이다. 두 시나리오에 다 있는데 한쪽 리포트에 없는 단계는 `presence "both"`·그 쪽 `null`이다(덧말 없음, 값 「–」). `name`은 이후 쪽에 있으면 이후 시나리오의 이름, 없으면 이전 것.
  - `codeChange(pair: Pair): { name: string, code: number|"notSent", before: number, after: number } | null` — R14의 코드 문장 재료. 두 쪽 모두 **실행된**(두 리포트에 스텝 줄이 있는) 단계만 본다. 건수 차이가 0보다 큰 칸이 없으면 `null`.
  - `ruleOf(report, key: "status_rule"|"latency_rule"): 1|2` — `report.run[key]`, 없으면 1(`grep -n 'export function reportStatusRule' -A6 ui/src/api/schemas.ts`).
- Produces (`check-compare-head.mjs`): `checkCmpHead(screen, pair): Bundle`, `checkCmpBox(screen, pair, seen): Bundle`, `checkCmpLines(screen, pair, kind, seen): Bundle`, `checkCmpKpi(screen, pair, kind, seen): Bundle`. 묶음 이름은 「머리」·「종합 상자」·「요약 문장」·「핵심 지표 표」이고 화면의 묶음 순서도 이 차례다(Task 6).

- [ ] **Step 1: `fixtures-compare.mjs`를 쓴다** — 손으로 적은 쌍 하나와 그 화면.
  - `pairSlow()`: 시나리오 스텝 `a`·`b`. 이전 run `started_at 1000`, 이후 `2000`. 이전 리포트: 요약 `count 1000 · errors 0 · rps 100`, 응답 시간 `p99 20 · p95 20 · p90 20 · mean 12 · max 20`(ms); 스텝 `a`(500건, 95% 5ms, 평균 5ms, `status_counts {"200": 500}`)·`b`(500건, 95% 20ms, 평균 20ms). 이후 리포트: 요약 `count 500 · errors 25 · rps 50`, `p99 40 · p95 40 · p90 40 · mean 27 · max 40`; 스텝 `a`(250건, 15ms)·`b`(250건, 40ms, `error_count 25`, `status_counts {"200": 225, "500": 25}`). 두 쪽 `status_rule 2`·`latency_rule 2`·`sample.default "passed"`, `profile`·`env` 같음, `speed_bands` 없음, `setup` 없음.
  - `screenSlow(kind)`: 위 쌍의 화면을 **손으로** 적는다 — 머리 `#`id 둘·「기준 미설정」 둘, 상자(「▲ 악화」, 「주요 지표 5개 중」·「0개 좋아짐」·「0개 비슷」·「5개 나빠짐」, `ref false`), 핵심 지표 표(Task 2 `metric_rows_slower_with_new_errors`와 같은 꼴 — 오류율 「0.0%」 → 「5.0%」·「▲ 새로 생김」, 95% 「0.02초」 → 「0.04초」·「▲ 100% 증가」, 처리량 「100건/초」 → 「50건/초」·「▼ 50% 감소」, 건수 「1,000」 → 「500」·「▼ 50% 감소」·「줄어듦」 …), 요약 문장 둘(「판정은 두 측정 모두 기준 미설정입니다.」, 「오류율 0.0% → 5.0% (새로 생김). '② b'의 500 서버 오류 25건이 새로 생겼습니다.」 — 단계 라벨은 번호 + 이름, 코드 이름은 `ko.print.table.codeNames`의 것이다).
- [ ] **Step 2: `compare.test.mjs`를 쓴다**
  - `order_by_started`: `started_at`이 늦은 쪽이 이후. 같으면 `created_at`, 그것도 같으면 id 글자 순. `started_at`이 `null`이면 `created_at`을 쓴다.
  - `screens_for_two`: run 둘 → 3개: `how` = `["pair","pair","reversed"]`, `kind` = `["standard","summary","standard"]`; 거꾸로 화면의 `query`에 `pair=<b>,<a>`.
  - `screens_for_three`: run 셋(잰 순서 r1 < r2 < r3) → 9개: 쌍 셋 × 두 판 + `reversed`(첫 쌍) + `default`(`pair` 인자 없음, 기대 쌍 r1·r3) + `baseline`(`baseline=<r2>`, 기대 쌍 r2·r3). 모든 `query`의 `runs`는 세 id를 만든 순서로 싣는다.
  - `simple_pair`: 두 `status_rule`이 2이고 `assert`가 없으면 참; 한쪽 `status_rule` 1 → 거짓; 한쪽 시나리오의 스텝에 `assert: [{ status: 200 }]` → 거짓; 시나리오 글이 YAML로 안 읽힘 → 거짓.
  - `same_conditions`: `pairSlow()` → 참; `profile.vus`만 다르게 → 거짓; `scenario_yaml`에 공백 하나 더 → 거짓.
  - `step_rows_union`: 이전 스텝 a·b, 이후 스텝 a·c → `[a both, c afterOnly, b beforeOnly]`.
  - `step_rows_present_but_not_executed`: 두 시나리오에 a·b, 이후 리포트에 b 줄이 없음 → b는 `presence "both"`, `after null`.
  - `step_rows_report_only_id`: 이후 리포트에만 있는 id `x`(시나리오에 없음) → 이후 쪽 단계 줄 끝에 `name "x"`로 온다.
  - `rule_of_defaults_to_one`: `report.run.status_rule`이 없으면 1.
  - `code_change_picks_largest`: `pairSlow()` → `{ name: "b", code: 500, before: 0, after: 25 }`. 한쪽에서 실행 안 된 단계의 코드는 고르지 않는다. 400 미만 코드는 고르지 않는다. 차이가 같으면 줄 순서가 앞선 것. 모든 차이가 0이면 `null`.
- [ ] **Step 3: `check-compare-head.test.mjs`를 쓴다** — 묶음마다 일치 하나와 되돌려 확인들.
  - `head_matches` / `head_sides_swapped`(화면의 id 둘을 맞바꿈 → `bad` 2줄) / `head_run_box_missing`(상자가 하나 → 불일치).
  - `box_matches`(`cells` 5: 네 글자 + 결론) / `box_count_off_by_one` / `box_missing` / `reference_on_identical_pair`(`ref true`인데 `sameConditions` 참 → 불일치) / `reference_word_when_ref`(`ref true`이고 조건이 다른 쌍 → 결론 기대 글자는 「※ 참고용」, 개수는 그대로 맞댄다) / `ref_true_but_answer_word`(`ref true`인데 big이 「▲ 악화」 → 불일치).
  - `kpi_matches_standard`(8줄) / `kpi_matches_summary`(6줄 — 90%·최대가 없어야 한다) / `kpi_sides_swapped`(줄마다 이전·이후 글자를 맞바꾼 화면 → 불일치) / `kpi_arrow_reversed`(「▲ 100% 증가」를 「▼ 100% 증가」로) / `kpi_row_missing` / `kpi_extra_row` / `kpi_headers_wrong` / `kpi_summary_has_p90`(요약판에 90% 줄 → 불일치) / `kpi_missing_table`.
  - `lines_match` / `lines_line2_wrong_number` / `lines_code_sentence_wrong_count` / `lines_unknown_line`(어느 꼴에도 안 맞는 줄 → 불일치) / `lines_line1_missing` / `lines_standard_missing_line2` / `summary_partial_lines`(요약판, 「한눈에 보기」 칸 없음, 2번 줄은 있고 5번 줄이 없음 → 불일치) / `summary_all_short_ok`(같은 요약판에서 2·3·5번 줄이 모두 없음 → 일치) / `unshortened_summary_requires_lines`(요약판, 「한눈에 보기」 칸 있음, 2번 줄 없음 → 불일치) / `line4_presence_follows_box`(`ref true`인데 4번 줄이 없음 → 불일치, `ref false`인데 있음 → 불일치) / `line5_setup_failed`(두 리포트 `setup.failed` 2·1, 닫힌 루프 → 「준비에 실패한 사용자가 2명에서 1명으로 줄었습니다.」) / `line3_opposite`(엇갈림 쌍 → 「반면 처리량은 100건/초 → 50건/초로 줄었습니다.」 꼴).
  - `non_simple_pair_skips_error_parts`: 간단하지 않은 쌍 → 오류율 줄의 변화 칸·종합 상자의 개수와 결론·코드 문장을 맞대지 않고, 묶음마다 `bad`에 「이 검사의 범위 밖(간단하지 않은 쌍)」 한 줄을 적는다(R20: 인쇄 판에서는 불일치로 센다).
- [ ] **Step 4: 돌려서 실패를 본다.**
- [ ] **Step 5: `compare.mjs`를 쓴다** — 열린 루프 판별은 `check-tables.mjs`의 `isOpenLoop(report)`를 내보내 쓴다(이미 `deriveLoadMode`를 따라 쓴 것 — 식을 두 번 쓰지 않는다). `profile`을 읽지 못한 run은 단위 없는 꼴이다.
- [ ] **Step 6: `check-compare-head.mjs`를 쓴다**
  - 「머리」: 칸 4(id 둘·판정 낱말 둘). B1의 판정 낱말 기대값: run 설정에 기준이 없으면 `W.noCriteria`; 기준이 있는 run이면 그 칸은 맞대지 않고 칸 수에도 세지 않는다(B2가 채운다).
  - 「종합 상자」: 칸 5. 간단하지 않은 쌍이면 위 규칙.
  - 「핵심 지표 표」: 머리글 1칸 + 줄마다 4칸(이전·이후·변화 앞 글자·낱말) + 줄 수 1칸. 요약판의 머리글은 `["이전","이후","변화"]` 또는 거기에 「한눈에 보기」가 붙은 것 둘 다 받는다.
  - 「요약 문장」: 줄을 꼴로 가린다 — 1번(「판정」으로 시작), 2번(지표 이름 여덟 가운데 하나로 시작), 3번(「반면 」으로 시작), 4번(`cmpRefLineHead`로 시작하고 `cmpRefLineTail`로 끝남), 5번(「준비」로 시작). 가린 뒤에는 기대 글자 전체와 글자까지 맞댄다(4번 줄은 있고 없음만). 기대 줄마다 1칸, 4번 줄의 있고 없음 1칸, 모르는 줄은 `bad`. 코드 문장의 단계 이름은 화면 글자에서 `'…'` 안을 읽어 `stripNo` 뒤 기대 이름과 맞댄다(이름에 작은따옴표가 들었을 수 있으니 화면 글자를 자르지 않는다 — 기대 이름의 번호 자리에 ①–⑳·`N.` 어느 것이 와도 되는 기대 글자를 만들어 맞댄다).
  - `seen`에 넣는 갈래 이름(Task 6의 목록과 글자가 같아야 한다): 「비교: 좋아짐 줄」·「비교: 나빠짐 줄」·「비교: 비슷 줄」·「비교: 값 없음 줄」·「비교: 새로 생김」·「비교: 차이 작음」·「비교: 자릿수 늘린 값」·「비교: 변화율 계산 불가」·「비교: 평균 이상」·「비교: 참고용 상자」·「비교: 엇갈림」·「비교 문장: 가장 큰 변화」·「비교 문장: 코드 문장」·「비교 문장: 반대 방향」·「비교 문장: 준비 실패」·「비교: 줄인 요약판」.
- [ ] **Step 7: 통과를 본다** — `just verify-print-test`.
- [ ] **Step 8: 커밋** — `feat(verify-print): 비교 화면의 머리·종합·핵심 지표·요약 문장 묶음 (verify-print B1)`.

---

### Task 5: 덤벨 표 둘·오류 표·속도 구간 비교 표 (R15–R18)

**Files:**
- Create: `scripts/verify-print/src/check-compare-tables.mjs`
- Modify: `scripts/verify-print/test/fixtures-compare.mjs` (화면에 표 넷을 더한다)
- Test: `scripts/verify-print/test/check-compare-tables.test.mjs`

**Interfaces:**
- Consumes: Task 4의 `stepRows`·`isSimplePair`, Task 2의 `classify`·`cutDirection`·`pairTexts`·`FLOOR`·`W`, `format.mjs`의 `fmtMs`·`fmtMeanMs`·`msExactText`·`fmtPct`·`fmtCount`·`fmtBoundary`·`hasSample`, `steps.mjs`의 `stripNo`.
- Produces: `checkCmpDumbbell(screen, pair, metric: "p95"|"mean", seen): Bundle`(묶음 이름 「단계별 95% 응답 시간 표」·「단계별 평균 응답 시간 표」), `checkCmpErrors(screen, pair, seen): Bundle`(「단계별 오류 표」), `checkCmpSpeed(screen, pair, seen): Bundle`(「속도 구간 비교 표」).

- [ ] **Step 1: 테스트를 쓴다** — `pairSlow()`의 화면에 더할 표를 손으로 적는다.
  - 95% 표: 「① a」 「5ms → 0.02초 (+200%)」 「느려짐」 / 「② b」 「0.02초 → 0.04초 (+100%)」 「느려짐」.
  - 평균 표: 「① a」 「5ms → 0.02초 (+200%)」 / 「② b」 「0.02초 → 0.04초 (+100%)」.
  - 오류 표: 머리글 「오류율 · 500 · 변화」; a 줄 「0.0% → 0.0%」 「–」 「= 비슷」; b 줄 「0.0% → 10.0%」 「0 → 25」 「▲ 나빠짐」.
  - 테스트:
    - `db_matches` / `dbm_matches` / `db_sides_swapped` / `db_pct_wrong`(「(+200%)」를 「(+199%)」로) / `db_word_wrong` / `db_row_missing` / `db_extra_row` / `db_section_missing`(단계가 있는데 절 없음 → 불일치) / `db_no_steps_no_section`(두 시나리오에도 두 리포트에도 단계가 없고 절도 없음 → 일치, 칸 1).
    - `db_missing_side`: 이전에만 있는 단계 b → 줄 이름 「b」(번호 없음)·덧말 「(이후 측정에 없음)」·값 「0.02초 → –」·낱말 빈 글자. 이전에 없는 단계 c → 「② c」(이후 시나리오 a·c의 둘째)·「(이전 측정에 없음)」·「– → 0.04초」.
    - `db_similar_no_pct`: 이전 20ms · 이후 20.5ms → 「0.02초 → 0.02초」(백분율 없음)·「= 비슷」.
    - `db_exact_ms_when_same_text`: 이전 96ms · 이후 104ms → 「96ms → 104ms (+8%)」·「느려짐」.
    - `db_cut_side`: 이후 `stats.p95_us` 60초 칸 → 「0.02초 → 60초 이상」(백분율 없음)·「느려짐」.
    - `db_no_passed_sample`: 이후 스텝이 모두 실패(`count 100 · error_count 100`, 기본 표본 `passed`) → 이후 값 「–」.
    - `dbm_no_stats_is_dash`: 스텝에 `stats`가 없으면 평균 표의 그 쪽은 「–」(95% 표는 `p95_ms`에서 읽는다).
    - `db_minus_sign`: 빨라진 줄의 백분율은 U+2212 빼기 글자 「(−75%)」.
    - `err_matches` / `err_sides_swapped` / `err_count_wrong` / `err_rate_digits`(이전 0.0106 · 이후 0.0114 → 「1.06% → 1.14%」) / `err_change_word_wrong`.
    - `err_not_executed_side_is_dash`: 이전에만 있는 단계의 줄(이전 `count 100 · error_count 3 · status_counts {"200": 97, "500": 3}`) → 오류율 「3.0% → –」, 500 칸 「3 → –」, 변화 칸 「–」.
    - `err_present_but_not_executed`: 두 시나리오에 다 있는데 이후 리포트에 없는 단계 → 덧말 없이 같은 꼴(「3.0% → –」).
    - `err_zero_both_is_dash`: 코드 칸의 두 쪽이 모두 0 → 「–」.
    - `err_missing_code_column`: 리포트에 503이 있는데 칸도 「그 밖의 코드」 덧글도 없음 → 불일치.
    - `err_low_code_column`: 「200」 칸이 있음 → 불일치.
    - `err_star_is_mismatch`: `stars 1` → 불일치.
    - `err_folded_other`: 머리글에 「그 밖의 코드」, 덧글 「그 밖의 코드: 502 3건 → 0건, 503 0건 → 2건」 → 그 칸은 줄마다 접힌 코드들의 합, 덧글의 건수는 모든 줄의 합과 맞댄다.
    - `err_none_and_not_sent_columns`: 「응답 없음」 칸 = `status_counts["0"]`, 「보내지 않음」 칸 = `not_sent`.
    - `err_residual_not_read`: 「응답 받은 뒤 실패」 칸의 글자는 무엇이든 불일치가 아니다.
    - `err_non_simple_pair`: 간단하지 않은 쌍 → `bad`에 「이 검사의 범위 밖(간단하지 않은 쌍)」 한 줄, 칸 1.
    - `speed_matches_same_bounds`: 두 리포트 `speed_bands.overall = { basis: "default", boundary_ms: 500, fast: 900, within: 90, over: 10 }` 꼴(실제 열쇠는 `ui/src/api/schemas.ts`의 `SpeedBand`를 읽어 적는다) → 머리글의 경계 글자와 두 줄의 백분율·실패.
    - `speed_same_needs_basis_fast_rule`: 경계는 같은데 `basis`가 다르거나, 한쪽만 `fast`가 있거나, `latency_rule`이 다르면 「경계가 다른 표」로 본다(머리글에 경계 글자가 없고 줄마다 작은 글자).
    - `speed_sides_swapped` / `speed_section_absent_when_one_lacks`(한쪽에 `speed_bands` 없음: 절이 없어야 일치, 있으면 불일치) / `speed_section_missing` / `speed_different_bounds`(경계가 다르면 줄마다 「<경계> 기준」 작은 글자를 맞댄다) / `speed_empty_bands_dash`(구간 건수 합 0 → 「—」).
- [ ] **Step 2: 돌려서 실패를 본다.**
- [ ] **Step 3: `check-compare-tables.mjs`를 쓴다** — 값 규칙은 spec R15–R18·F11–F13과 `ui/src/print/compare/dumbbell.ts`·`errorTable.ts`·`speedCompare.ts`를 읽고 따로 쓴다. 못박을 것:
  - 덤벨의 값 없음: 스텝 줄이 없음 / `count − not_sent <= 0` / 기본 표본 `passed`인데 `count − error_count <= 0` / (평균) `stats` 없음.
  - 줄 짝은 **자리**로: 화면 줄 i ↔ `stepRows(pair)[i]`. 이름은 `stripNo` 뒤 맞댄다(1칸). 줄 수 1칸.
  - 오류 표의 칸 종류는 머리글로 가린다(세 자리 숫자 · `W.cmpNoResponse` 꼴의 「응답 없음」 머리글 · 「보내지 않음」 · `W.cmpErrResidual` · `W.cmpErrOther`). 모르는 머리글은 불일치.
  - 속도 구간 표: 앞 조각 `check-tables.mjs`의 구간 계산(`bandTotal`·`boundaryMs`·합친 칸)을 그 파일에서 내보내 쓴다 — 식을 두 번 쓰지 않는다. 판정 쌍 꼴(기준이 걸린 칸)은 B1에서 쓰지 않는다(비교 표는 전체 줄만 찍고 기준 꼴이 없다 — `ui/src/print/speedBands.ts`의 `buildOverallBand`).
  - 갈래: 「비교: 한쪽에만 있는 단계(이후에 없음)」·「비교: 한쪽에만 있는 단계(이전에 없음)」·「비교: 덤벨 백분율」·「비교: 덤벨 정확한 ms」·「비교: 덤벨 60초 칸」·「비교: 덤벨 값 없음」·「비교: 오류 표 코드 칸」·「비교: 그 밖의 코드 칸」·「비교: 오류 표 자릿수 늘림」·「비교: 속도 구간 표」·「비교: 경계가 다른 속도 구간 표」·「비교: 이어진 표」.
- [ ] **Step 4: 통과를 본다** — `just verify-print-test`.
- [ ] **Step 5: 커밋** — `feat(verify-print): 비교 화면의 덤벨·오류·속도 구간 묶음 (verify-print B1)`.

---

### Task 6: 흐름·`--pair`·갈래·보고서 (R4–R9·R20–R24)

**Files:**
- Modify: `scripts/verify-print/src/check.mjs`, `scripts/verify-print/src/cli.mjs`, `scripts/verify-print/src/report.mjs`
- Test: `scripts/verify-print/test/check.test.mjs`, `scripts/verify-print/test/cli.test.mjs`, `scripts/verify-print/test/report.test.mjs`

**Interfaces:**
- Consumes: Task 3 `readCompareScreen`, Task 4·5의 묶음 함수와 `compareScreens`·`orderPair`, 기존 `outOfScope`.
- Produces:
  - `checkCompareScreen({ screen, pair, kind, seen }): Bundle[]` — 표준판 여덟(머리 → 종합 상자 → 요약 문장 → 핵심 지표 표 → 95% 표 → 평균 표 → 오류 표 → 속도 구간 표), 요약판 넷(앞 넷).
  - `casesOf(raw)`의 값에 `runIds: string[]|null` 칸(비교 시험이면 배열, 아니면 `null`).
  - `checkCompareCase({ base, browser, caseId, runIds, scope, fetchJson? }): Promise<{ result: RunResult, seen: Set }>`.
  - `parseArgs`의 붙기 방식 값에 `pairs: Array<[string, string]>`.

- [ ] **Step 1: 테스트를 쓴다**
  - `cli.test.mjs`
    - `cases_of_reads_run_ids`: `{ id: "cmp_change", compare: true, run_ids: [u1, u2, u3] }` → `{ id: "cmp_change", runId: null, runIds: [u1, u2, u3] }`. `run_ids`가 한 개·네 개·ULID 아님·배열 아님이면 `runIds: []`(「run 없음」이 된다). 한 run짜리는 `runIds: null`.
    - `parse_args_pair`: `--controller http://127.0.0.1:8099 --pair <u1>,<u2>` → `mode "attach"`, `pairs [[u1, u2]]`, `runs []`. `--pair`를 두 번, `--run`과 섞어도 된다. `--pair <u1>,<u1>`·`--pair <u1>`·`--pair x,y`·`--pair` 없이 `--controller`만 → 사용법. 띄우기 방식 인자와 `--pair` → 사용법.
    - `check_compare_case_reads_each_run_once`: 가짜 `fetchJson`이 주소마다 불린 횟수를 세어, run 셋짜리 시험에서 `/api/runs/{id}`와 `…/report`가 run마다 한 번씩(6번)만 불린다. `?basis=`가 붙은 주소는 불리지 않는다.
    - `check_compare_case_scenario_from_first_run`: 여는 주소가 `/scenarios/<첫 run의 scenario_id>/compare/print?…`.
    - `check_compare_case_unreadable`: 한 run의 리포트가 실패 → `note "run을 읽지 못함"`, 화면 0개.
    - `check_compare_case_out_of_scope_pair`: run 셋 가운데 하나가 `status "aborted"` → 그 run이 낀 쌍의 화면은 `opened false`·`note "이 검사의 범위 밖(…)"`, 나머지 쌍은 연다.
    - `check_compare_case_screen_not_opened`: 가짜 브라우저가 `null` → 그 화면 `opened false`.
    - `check_compare_case_no_runs`: `runIds: []` → `note "run 없음"`.
    - `attach_pair_opens_two_screens`: `--pair`로 준 쌍은 표준판·요약판 둘(`how "pair"`, `query`의 `runs`는 그 둘).
  - `check.test.mjs`
    - `compare_screen_bundle_counts`: 표준판 8개·요약판 4개, 이름 순서가 위와 같다.
    - `expected_branches_compare`: `expectedBranches("cmp_change")`·`("cmp_steps")`·`("cmp_setup")`·`("cmp_over60")`가 아래 Step 3의 목록과 같다.
    - `branches_list_has_compare`: `BRANCHES`가 Task 4·5의 갈래 이름을 모두 품는다(이름 글자가 두 곳에서 어긋나면 FAIL).
  - `report.test.mjs`
    - `compare_block_labels`: 비교 화면 덩어리의 제목이 「이전 #AAAAAA → 이후 #BBBBBB · 표준판」이고, `how`가 `reversed`면 「 · 쌍을 거꾸로 줌」, `default`면 「 · 쌍을 주지 않음」, `baseline`이면 「 · 기준 run을 줌」이 붙는다. 시험 제목에는 run id들을 「 · run <id> · <id> …」로 싣는다.
    - `compare_counts_in_summary`: `summarize`가 비교 화면의 묶음·칸을 함께 센다. 열리지 않은 비교 화면·범위 밖 화면은 어긋난 묶음 하나다.
    - `compare_raw_json`: `rawJson`의 화면에 `pair`·`how`가 실리고 `runIds`가 실린다(자르기 적용).
    - `compare_report_widest_case`: 화면 덩어리 9개 × 묶음 8개 × 덧말 20줄(64자) + 나머지 줄을 가진 결과로 `renderHtml`이 던지지 않고, 덧말이 묶음마다 20개에서 잘린다.
    - 「확인된 것 / 판단할 수 없는 것」 글에 비교 인쇄 줄이 있다(spec §4의 항목). 옛 줄 「비교 인쇄 보고서 — 다음 조각에서 다룬다.」는 없어야 한다 — 그 줄을 못박은 기존 단언(`grep -n '비교 인쇄 보고서' scripts/verify-print/test/report.test.mjs`)을 고친다.
- [ ] **Step 2: 돌려서 실패를 본다.**
- [ ] **Step 3: `check.mjs`를 고친다** — `checkCompareScreen`을 더하고, `BRANCHES`에 Task 4·5의 갈래 이름을 더하고(「비교: 쌍을 주지 않은 화면」·「비교: 기준 run을 준 화면」·「비교: 거꾸로 준 쌍」도 — 이 셋은 흐름이 그 화면을 열어 「머리」 묶음이 일치했을 때 `seen`에 넣는다), `expectedBranches`에 처음 목록을 더한다(Task 7에서 실측으로 확정):
  - `cmp_change`: 「비교: 나빠짐 줄」·「비교: 좋아짐 줄」·「비교: 값 없음 줄」·「비교 문장: 코드 문장」·「비교: 오류 표 코드 칸」·「비교: 덤벨 백분율」·「비교: 쌍을 주지 않은 화면」·「비교: 기준 run을 준 화면」·「비교: 거꾸로 준 쌍」.
  - `cmp_steps`: 「비교: 한쪽에만 있는 단계(이후에 없음)」·「비교: 한쪽에만 있는 단계(이전에 없음)」·「비교: 참고용 상자」·「비교: 거꾸로 준 쌍」.
  - `cmp_setup`: 「비교 문장: 준비 실패」.
  - `cmp_over60`: 「비교: 변화율 계산 불가」·「비교: 평균 이상」.
- [ ] **Step 4: `cli.mjs`를 고친다**
  - `casesOf`: `compare === true`면 `run_ids`를 읽는다(ULID 2–3개).
  - `checkCompareCase`: run마다 `run`·`report`를 한 번 받고(`assertReportSize`), `compareScreens`의 목록을 돈다. 화면마다 `orderPair`로 쌍을 정하고, 둘 가운데 하나가 `outOfScope`면 열지 않는다. 연 화면은 `checkCompareScreen`. 무엇이 던져져도 그 시험만 「run을 읽지 못함」이 된다(`checkRun`과 같은 감싸기).
  - `flow`: 시험이 `runIds !== null`이면 `checkCompareCase`, 아니면 지금의 `checkRun`. 붙기 방식의 `pairs`는 쌍마다 `caseId null`인 비교 결과 하나.
  - `parseArgs`: `--pair`. 사용법 글에 한 줄을 더한다.
- [ ] **Step 5: `report.mjs`를 고친다** — 화면 덩어리의 제목 함수가 `pair`·`how`를 읽는다. `CONFIRMED`·`CANNOT`에 비교 인쇄 글을 더하고(spec §4를 옮긴다) `CANNOT`의 옛 줄 「비교 인쇄 보고서 — 다음 조각에서 다룬다.」를 지운다. `rawJson`에 `runIds`·`pair`·`how`.
- [ ] **Step 6: 통과를 본다** — `just verify-print-test`.
- [ ] **Step 7: 커밋** — `feat(verify-print): 비교 시험 흐름·--pair·보고서 (verify-print B1)`.

---

### Task 7: 전체 인쇄 판 실측·되돌려 확인·문서

**Files:**
- Modify: `scripts/verify-print/src/check.mjs`(`expectedBranches`·`BRANCHES`를 실측대로), 그 테스트
- Modify: `docs/dev/measurement-verification.md`(§8 「인쇄 숫자」에 비교 인쇄 절)
- Modify: `scripts/verify-print/CLAUDE.md`가 있으면 거기, 없으면 `crates/verify/CLAUDE.md`에 새 함정 한 줄씩(구현 중 배운 것만)

이 task는 **orchestrator가 직접** 한다(subagent가 10분짜리 실행을 여러 번 기다리다 끊긴다).

- [ ] **Step 1: 한 번 돌린다** — `just verify-print --out <스크래치>/b1-run1`. 어긋나면 **멈춰서** 그 묶음을 본다: 검사기의 식이 틀렸으면 검사기를 고치고(테스트 먼저), 화면이 리포트와 다르면 고치지 말고 사용자에게 보고한다.
- [ ] **Step 2: 기다린 갈래를 확정한다** — `print-raw.json`의 `missing`·`waited`와 시험마다 실제로 밟힌 갈래를 보고 `expectedBranches`를 고친다(늘 밟히는 것만 남긴다). 「나오지 않은 갈래」 목록을 문서에 옮긴다.
- [ ] **Step 3: 되돌려 확인(US4)** — `ui/src`를 Edit 도구로 고치면 `tdd-guard`가 막는다(기다리는 테스트가 없다). 그래서 고칠 파일을 스크래치 폴더에 복사해 두고, 스크래치의 Python 스크립트로 한 줄을 바꾸고, 끝나면 **복사해 둔 파일을 도로 덮어** 원복한다(`git checkout`은 쓰지 않는다). 하나씩 하고, 원복할 때마다 `git status --porcelain ui/src`가 비었는지 본다. `just verify-print`는 돌 때마다 UI를 다시 빌드한다.
  1. `ui/src/print/compare/change.ts`의 변화율 `Math.round(pct * 100)`을 `Math.floor(pct * 100)`으로 → `just verify-print --only cmp_change` → 「핵심 지표 표」 불일치·종료 코드 1(반올림과 내림이 갈리는 줄이 있어야 한다 — 없으면 덤벨의 `Math.round`로 바꿔 본다).
  2. `ui/src/print/compare/pair.ts`의 `orderByMeasured`가 순서를 뒤집게 → 「머리」와 표 묶음들이 불일치.
  3. `ui/src/print/compare/buildCompareDoc.ts`의 표준판 블록에서 오류 표를 뺌 → 「단계별 오류 표」 불일치(절이 없음).
  4. 다른 시나리오의 run 둘: 워크트리의 컨트롤러를 따로 띄우고(`./target/release/controller --db <스크래치>/pair.db --worker-bin ./target/release/worker --ui-dir ui/dist --rest 127.0.0.1:<빈 포트> --grpc 127.0.0.1:<빈 포트>` — 포트는 `lsof`로 비었는지 읽고, 인자 이름은 `scripts/verify-print/src/spawn.mjs`의 `startController`가 쓰는 것을 따른다), `./target/release/handicap-verify --controller <주소> --suite print --only fixed --out <스크래치>/p1`과 `--only mixed --out <스크래치>/p2`로 run 둘을 만들고(`raw.json`의 `run_id`), `node scripts/verify-print/run.mjs --controller <주소> --pair <a>,<b>` → 두 화면 모두 「화면이 열리지 않음」·종료 코드 1. 끝나면 `pgrep -f "target/release/controller --db <스크래치>/pair.db"`로 내 것만 내린다.
- [ ] **Step 4: 다섯 번 돌린다** — 인쇄 판정(묶음 수·칸 수)이 매번 같은지, 측정 검증 줄, 걸린 시간. 노트북이 잠든 구간을 걸친 실행은 `pmset -g log`로 가려 다시 돌린다. 어긋나면 덮지 말고 멈춰 보고한다.
- [ ] **Step 5: 프로세스·임시 폴더** — 끝난 뒤와 Ctrl-C로 끊은 뒤 `pgrep -f 'target/release/controller'`가 비고 임시 폴더가 없다.
- [ ] **Step 6: 보고서 모양(R26)** — `print-report.html`을 폭 718px·1,280px에서 열어 넘치는 칸이 없는지 잰다(Playwright로 `scrollWidth > clientWidth`인 요소 0개). 덧말이 가장 긴 경우는 `report.test.mjs`의 `compare_report_widest_case`가 만든 HTML을 파일로 써서 같은 방법으로 잰다.
- [ ] **Step 7: 전체 판** — `just verify-measurement` 한 번, 줄 수 1194 그대로.
- [ ] **Step 8: 문서** — `docs/dev/measurement-verification.md`의 옛 줄 「비교 인쇄 보고서, 계단 부하 run의 인쇄…」에서 비교 인쇄를 빼고, 쓰는 법(`--pair` 포함)·맞대는 것·보지 않는 것·실측(묶음 수·칸 수·화면 수·걸린 시간·기다린 갈래·나오지 않은 갈래)을 적는다. 숫자는 실행 결과에서 옮긴다.
- [ ] **Step 9: 검사기를 고쳤으면** `just verify-print-test`를 다시 돌려 전부 PASS를 본다.
- [ ] **Step 10: 커밋** — `docs(verify): 비교 인쇄 숫자 쓰는 법과 실측 (verify-print B1)`.

---

## 라이브 검증 (US-anchored — spec §5)

| US | 절차 | 통과 신호 |
|---|---|---|
| US1·US2·US3·US5 | Task 7 Step 1·4 | 종료 코드 0, 「인쇄 숫자: N / N 묶음 일치」, 비교 시험 블록 넷·비교 화면 24개(표준판 16 × 여덟 묶음 + 요약판 8 × 네 묶음 = 160묶음 — run 둘짜리 시험은 표준판 2·요약판 1, 셋짜리는 표준판 6·요약판 3), run 하나의 화면 44개·396묶음 그대로 |
| US4 | Task 7 Step 3 | 넷 모두 불일치·종료 코드 1, 원복 뒤 일치 |
| US5 | Task 7 Step 5 | 남은 프로세스 0 |

## 하지 않는 것

- B2(`cmp_crit`, 판정이 바뀐 비교, 덤벨의 넘나듦 글자) — 다음 plan.
- spec §4의 항목 전부.
- 덤벨 범례 뜨기(B2의 R31이 쓴다 — B2 plan이 더한다).
