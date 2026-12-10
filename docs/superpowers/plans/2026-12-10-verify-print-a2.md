# 인쇄 숫자 맞대기 조각 A2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 합격 기준을 건 시험 둘(`crit_pass`·`crit_fail`)을 인쇄 판에 더하고, 인쇄 화면의 판정 숫자(판정 상자·지표 칸의 「목표 … 측정 …」·그 밖의 기준 표·부록 표·속도 구간의 판정 쌍 칸)와 요약 문장 속 숫자를 리포트 JSON에서 만든 기대 글자와 맞댄다.

**Architecture:** 검증 도구(Rust)는 `steps` 시험에 run의 `criteria`만 더한 시험 둘을 `Suite::Print`에만 넣고, 허용 폭은 `steps`의 줄을 빌린다(`CaseSpec.tolerance_id`). 검사기(Node)는 A1의 구조를 그대로 쓴다 — 브라우저에서 날것을 뜨는 `extract.mjs`가 요약 문장과 기준 표를 더 뜨고, 순수 부분에 판정 쌍 글자 규칙(`format.mjs`)·판정 묶음(`check-verdict.mjs`)·문장 묶음(`check-sentences.mjs`)을 더하며, 속도 구간 묶음(`check-tables.mjs`)이 기준 꼴과 두 구간 표를 읽는다.

**Tech Stack:** Rust(`crates/verify`), Node ≥ 20 ESM(빌드 없음), `playwright` 1.65.2, `yaml` 2.9.1, `node --test`, just. 새 의존성 없음.

**Spec:** `docs/superpowers/specs/2026-12-10-verify-print-design.md` — 이 plan은 §3.0의 **A2**만 한다(R11, R19의 A2 항목, R22–R26, R31, R41의 A2 몫, §5의 A2 줄). A1은 master에 있다(`75335a00`..`f8c6aa9d`).

REVIEW-GATE: APPROVED

## Global Constraints

- 검사기는 `ui/src`의 어떤 파일도 불러 쓰지 않는다(spec §2 가). 낱말은 `ui/src/i18n/ko.ts`에서 **읽어 옮겨 적고**(`words.mjs`, 줄 끝 주석에 `ko.ts` 열쇠 — `test/words.test.mjs`가 대조한다), 식은 spec §3.4대로 따로 쓴다.
- 인쇄 화면 코드(`ui/src`)는 고치지 않는다(spec §2 마). 검사기의 의존성은 그대로 둘뿐이다.
- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다.
- 전체 판·짧은 판의 시험 목록·허용 폭·보고서 글자는 바뀌지 않는다(전체 판 1194줄). 인쇄 판의 앞 19개 시험도 그대로다.
- 기준을 더한 것이 검증 도구의 기존 맞대기(정답 서버·CSV·XLSX)에 줄을 더하거나 어긋나게 하면 **멈추고 보고한다**(R11). 허용 폭을 넓히거나 시험 조건을 바꿔 덮지 않는다.
- 대상에서 온 글자(화면 글자·단계 이름·기대 글자)는 `Bundle.bad`에 그대로 싣고, 자르기(64자)·이스케이프는 `report.mjs`가 한다(A1 그대로). 보고서·`print-raw.json`에 호스트·사용자·IP·포트·경로를 싣지 않는다.
- 묶음의 판정 = `bad.length === 0 && cells >= 1`(A1 그대로). 새 묶음도 맞댈 숫자가 없는 화면에서 칸 0개가 되지 않게 구조 칸 1개를 센다(Task마다 적었다).
- 커밋: `git commit -F <파일>`, 파이프 금지, `--no-verify` 금지. cargo 영향 커밋은 수 분 걸린다(단일 foreground 호출, 600000ms). `scripts/` 아래는 커밋 게이트가 돌리지 않으므로 검사기를 고친 task는 커밋 전에 `just verify-print-test`를 직접 돌린다.
- 한글 글은 리포의 문체(「~다」 평서, 풀어 쓴 낱말)를 따른다.

## Review Focus

1. **값은 다른데 글자가 같은 판정 쌍** — 자릿수를 6까지 늘려 처음 달라지는 자리로 찍고, 끝내 같으면 꼬리 표시가 있어야 한다. 기본 자릿수를 하나 낮춘 글자·자릿수를 하나 덜 올린 글자·꼬리 표시가 빠진 글자는 각각 불일치다(Task 2 `pair_regressions`).
2. **못 지킨 기준이 뒤로 밀린 표** — 지표 칸 밖 줄이 6개를 넘을 때 화면이 지킨 줄만 보이고 못 지킨 줄을 「외 …」로 접으면, 보인 줄의 숫자가 다 맞아도 불일치다. 요약판이 못 지킨 줄 가운데 앞의 것이 아닌 줄을 보여도 불일치다. 줄은 자리로 맞댄다(Task 4 `other_rows_unsorted`·`summary_wrong_fail`). 이름이 같은 줄이 둘이어도 자리로 맞대므로 헷갈리지 않는다(`duplicate_names_by_position`).
3. **단계 이름에 작은따옴표·괄호·「 외 3개」 같은 글자가 든 run** — 문장에서 단계 이름을 잘못 잘라 다른 단계와 맞대지 않는다. 이름은 시나리오의 이름 목록으로 찾는다(Task 6 `step_name_with_quotes`).
4. **기준은 걸었는데 판정이 없거나 판정 줄 수가 기준 수와 다른 run** — 조용히 「목표 없음」으로 맞대지 않고 「이 검사의 범위 밖」 한 줄이다(Task 7 `criteria_without_verdict_is_out_of_scope`).
5. **요약판에서 판정 표가 어느 꼴로도 없는데 못 지킨 지표 칸 밖 줄이 있음** — 불일치다(Task 4 `summary_missing_all_forms`).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/cases.rs` | `CaseSpec.tolerance_id`·`tol_id()`, `crit_pass_case()`·`crit_fail_case()`, `suite()`의 인쇄 판 갈래에 둘을 덧붙임 |
| `crates/verify/src/compare.rs` | 허용 폭을 찾는 아홉 자리가 `spec.tol_id()`를 쓴다 |
| `crates/verify/tests/print_suite_test.rs` | 인쇄 판 21개·기준 JSON·허용 폭 빌리기 |
| `scripts/verify-print/src/words.mjs` | 판정·기준·문장 낱말(옮겨 적은 것) |
| `scripts/verify-print/src/format.mjs` | 판정 쌍 글자 규칙 R31 |
| `scripts/verify-print/src/extract.mjs`·`dom.mjs` | 요약 문장·기준 표·부록 표를 뜨고 `Screen`에 싣는다 |
| `scripts/verify-print/src/criteria.mjs` (새) | 판정 줄 나누기(지표 칸 / 지표 칸 밖)·기준 이름·단계 기준 찾기 — 판정·속도 구간·문장 묶음이 함께 쓴다 |
| `scripts/verify-print/src/check-verdict.mjs` (새) | 판정 상자(R22)·지표 칸 목표 줄(R23)·그 밖의 기준 표·부록 표(R24) |
| `scripts/verify-print/src/check-tables.mjs` | 속도 구간 표의 기준 꼴·두 구간 표·합친 칸(R19 A2) |
| `scripts/verify-print/src/check-sentences.mjs` (새) | 요약 문장(R25·R26) |
| `scripts/verify-print/src/check.mjs` | 묶음 엮기, 범위 판정, 갈래 목록, 기다린 갈래 |
| `scripts/verify-print/src/cli.mjs` | `checkScreen`에 run의 기준을 넘긴다 |
| `scripts/verify-print/src/report.mjs` | 「확인된 것 / 판단할 수 없는 것」 글 |
| `scripts/verify-print/test/*.test.mjs`·`fixtures.mjs` | 단위 테스트 |
| `docs/dev/measurement-verification.md` | §8에 A2의 맞대는 것·실측 |

## 함께 쓰는 형 (A1의 형에 더하는 것 — 모든 task가 이 이름을 쓴다)

```js
// Screen에 더하는 칸(없는 자리는 null·빈 배열). 글자는 norm()을 거친 것.
//   summary: string[]                       // 「요약 (자동 작성)」 상자의 문장(<li>) 순서대로
//   others: { rows: CritRow[], rest: string|null, oneLine: string|null }
//           // 「그 밖의 기준」 표(없으면 rows = []), 표 아래 「외 …」 줄, 요약판의 건수 한 줄
//   appendix: { rows: CritRow[], fragments: number } | null   // 「부록. 그 밖의 기준 전체」(이어진 조각을 이은 것)
// CritRow = { name: string, target: string, actual: string, judgement: string }   // 표의 네 칸 글자 그대로

// 리포트의 판정 줄(spec F18) — report.verdict.criteria[i]
// VerdictRow = { metric, direction: "max"|"min", threshold, actual, passed, target?, no_sample?, capped? }

// 판정 쌍의 기대 글자(R31)
// Pair = { actual: string, threshold: string, tiny: boolean, digits: number|null }
//   digits = 백분율·처리량 쌍이 찍힌 소수 자릿수(기본 자릿수보다 크면 늘린 것). `_ms`·`_count`·모르는 지표는 null.
```

`checkScreen`의 인자는 `{ screen, report, runId, kind, seen, criteria }`가 된다 — `criteria`는 run 설정의 `profile.criteria`(없으면 `null`)이다(Task 7).

---

### Task 1: 검증 도구 — 기준을 건 시험 둘 (R11·R41)

**Files:**
- Modify: `crates/verify/src/cases.rs` (`CaseSpec`, `base`, `suite`)
- Modify: `crates/verify/src/compare.rs` (허용 폭을 찾는 자리 — `grep -n 'a_us(spec.id\|a_ms(spec.id\|stdev_a_us(spec.id' crates/verify/src/compare.rs`가 내는 아홉 줄)
- Test: `crates/verify/tests/print_suite_test.rs`, `crates/verify/tests/compare_structured_test.rs`

**Interfaces:**
- Produces: `CaseSpec.tolerance_id: Option<&'static str>`(허용 폭을 빌릴 시험 id, 기본 `None`), `CaseSpec::tol_id(&self) -> &'static str`(`tolerance_id.unwrap_or(id)`), `pub fn crit_pass_case() -> CaseSpec`, `pub fn crit_fail_case() -> CaseSpec`. 인쇄 판 목록 = A1의 19개 뒤에 `crit_pass`, `crit_fail`.
- 두 시험은 `steps_case(10, 20)`(전체 판 조건 — `grep -n 'steps_case(10, 20)' crates/verify/src/cases.rs`)에서 `id`·`title`·`tolerance_id: Some("steps")`만 바꾸고 `profile`에 `"criteria"` 열쇠를 더한 것이다. 조건 글자(`condition`)는 `steps`의 글자 뒤에 ` · 합격 기준 3개`(crit_pass) / ` · 합격 기준 12개`(crit_fail)를 붙인다. 제목은 「합격 기준 — 모두 지킴」 / 「합격 기준 — 못 지킴」.
- `crit_pass`의 `criteria`: `{"max_error_rate": 0.5, "max_p95_ms": 5000, "min_rps": 1}`.
- `crit_fail`의 `criteria`(스텝 id는 `steps_case`의 `def("a", …011)`·`def("c", …013)`):

```json
{
  "max_error_rate": 0.01, "max_p95_ms": 1, "max_mean_ms": 5000, "min_rps": 100000,
  "max_p50_ms": 5000, "max_p99_ms": 1, "max_max_ms": 1,
  "max_percentiles_ms": [{ "percentile": 90, "max_ms": 1 }],
  "max_4xx_count": 0, "max_5xx_count": 0,
  "step_criteria": [
    { "metric": "p95_ms", "op": "max", "threshold": 1, "target": "01HX0000000000000000000013" },
    { "metric": "error_rate", "op": "max", "threshold": 0.5, "target": "01HX0000000000000000000011" }
  ]
}
```

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `print_suite_test.rs`에서:
  - `print_suite_is_full_single_runs_without_fanout_vu`의 기대 목록 끝에 `"crit_pass", "crit_fail"`을 더하고 이름을 `print_suite_lists_21_cases`로 바꾼다.
  - `print_cases_have_full_conditions`는 `tolerance_id`가 `None`인 시험만 본다(19개임을 `assert_eq!`로 못박는다).
  - 새 테스트 `crit_cases_carry_spec_criteria`: 두 시험의 `profile["criteria"]`가 위 JSON과 `serde_json::Value`로 같고, `criteria`를 뺀 `profile`·`duration_secs`·`structure`의 스텝 이름·id가 전체 판 `steps`와 같다.
  - 새 테스트 `crit_cases_borrow_steps_tolerance`: `Tolerances::for_os("macos", Suite::Print)`에서 두 시험 각각 `tol_id() == "steps"`이고, 스텝 `""`·`"a"`·`"b"`·`"c"` × `Stat::{Min, Mean, P50, P95, P99}`마다 `step_a_us(c.tol_id(), step, stat)`가 `Some`이며 `step_a_us("steps", step, stat)`와 같다. 그리고 `step_a_us(c.id, "c", Stat::P95)`는 `None`이다(빌리지 않으면 위쪽 한계가 사라진다는 것을 못박는다).
  - `full_and_short_lists_unchanged`에 전체 판 id 목록에 `crit_`로 시작하는 id가 없다는 줄을 더한다.
  - `compare_structured_test.rs`에 새 테스트 `crit_cases_get_upper_limits`(R11 「위쪽 한계가 실제로 걸렸음」): 그 파일의 `steps_log()`·`matching_report()`·`one()`·`items()`·`find()`를 쓰되 허용 폭은 그 파일의 `tol()`(어느 id에나 같은 값을 주는 `uniform`)이 아니라 `Tolerances::for_os("macos", Suite::Print)`로 `compare_structured`를 직접 부른다. `crit_pass_case()`·`crit_fail_case()` 각각에서 소제목 「run 전체」·「스텝 a」·「스텝 b」·「스텝 c」 × 라벨 「본문까지 최소」·「본문까지 평균」·「본문까지 p50」·「본문까지 p95」·「본문까지 p99」의 항목마다 `upper.is_some()`이고, 같은 기록으로 돌린 `spec("steps")`의 같은 항목과 `upper`가 같다.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test print_suite_test` → 컴파일 오류(`tolerance_id`·`tol_id` 없음).
- [ ] **Step 3: 구현한다** — `CaseSpec`에 칸과 `tol_id()`를 더하고 `base`가 `None`을 넣는다. `crit_pass_case`·`crit_fail_case`를 쓰고 `suite()`의 `Suite::Print` 갈래가 걸러 낸 목록 뒤에 둘을 덧붙인다(주석도 고친다). `compare.rs`의 아홉 자리에서 `spec.id`를 `spec.tol_id()`로 바꾼다 — 허용 폭 함수에 넘기는 자리만이다(파일 이름·정답 서버 등록·보고서 글자의 `spec.id`는 그대로).
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 통과. `grep -n 'a_us(spec.id\|a_ms(spec.id\|stdev_a_us(spec.id' crates/verify/src/compare.rs` → 0줄.
- [ ] **Step 5: 되돌려 확인** — `compare.rs`에서 `compare_structured`가 쓰는 두 자리(`t.step_a_us(spec.tol_id(), "", st)`·`t.step_a_us(spec.tol_id(), d.name, st)`)를 하나씩 `spec.id`로 되돌리면 `crit_cases_get_upper_limits`가 떨어지는지 보고 원복한다. 나머지 일곱 자리는 `steps` 꼴의 시험이 지나가지 않는 길이라(초별 줄·표준편차·동시 분기 묶음·구조 없는 시험) 이 두 시험으로는 떨어지지 않는다 — 같은 규칙을 지키게 함께 바꾸고 Step 4의 grep 0줄로 본다.
- [ ] **Step 6: 커밋** — `feat(verify): 인쇄 판에 합격 기준을 건 시험 둘 (verify-print A2)`.

---

### Task 2: 판정 쌍 글자 규칙 (R31)

**Files:**
- Modify: `scripts/verify-print/src/format.mjs`, `scripts/verify-print/src/words.mjs`
- Test: `scripts/verify-print/test/format.test.mjs`, `scripts/verify-print/test/words.test.mjs`

**Interfaces:**
- Produces (모두 `format.mjs`):
  - `pctText(fraction, d) -> string` — `p = round(fraction × 100, d자리)`. `fraction > 0`이고 `p === 0`이면 `W.pctUnder((10 ** -d).toFixed(d))`, 그 밖은 `p.toFixed(d) + "%"`.
  - `rpsText(v, d) -> string` — d자리로 반올림, 소수 자릿수 d 고정, 천 단위 쉼표, 뒤에 `W.rpsUnit`.
  - `msExactText(ms) -> string` — ms를 소수 셋째 자리로 반올림, 뒤 0 없음, 천 단위 쉼표, `W.msExact(…)`.
  - `pctPair(actual, threshold, base) -> Pair`, `rpsPair(actual, threshold) -> Pair`(base 1) — 두 값이 같으면 base 자릿수·`tiny: false`. 다르면 d = base … 6에서 두 글자가 처음 달라지는 d. 6에서도 같으면 base 자릿수·`tiny: true`. `digits`는 찍은 자릿수다.
  - `criterionPair(metric, actual, threshold, capped = false) -> Pair` — `_ms`로 끝나면 `msExactText` 둘, `tiny = 값이 다른데 글자가 같음`, `capped`면 실측 앞에 `≥ `를 붙이고 `tiny: false` / `_rate`로 끝나면 `pctPair(…, 2)` / `rps`·`min_window_rps`면 `rpsPair` / `_count`로 끝나면 `W.countUnit(fmtCount(v))` 둘 / 그 밖은 `String(v)` 둘. 이 세 갈래(`_ms`·`_count`·그 밖)의 `digits`는 `null`.
- `words.mjs`에 더하는 낱말(열쇠 주석 필수): `pctUnder`(`print.fmt.pctUnder`), `tiny`(`print.fmt.tiny`), `countUnit`(`print.criteria.count`), `noSample`(`report.sample.noSample`).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `format.test.mjs`에 표로:

```js
test("pctText", () => {
  assert.equal(pctText(0, 1), "0.0%");
  assert.equal(pctText(0.0004, 1), "0.1% 미만");   // 0.04% → 0.0으로 반올림
  assert.equal(pctText(0.0007, 1), "0.1%");        // fmtPct라면 「0.1% 미만」 — 다른 규칙이다
  assert.equal(pctText(0.00004, 2), "0.01% 미만");
  assert.equal(pctText(0.0333, 2), "3.33%");
  assert.equal(pctText(1, 2), "100.00%");
});
test("pair digits", () => {
  assert.deepEqual(pctPair(0.05, 0.05, 1), { actual: "5.0%", threshold: "5.0%", tiny: false, digits: 1 });
  assert.deepEqual(pctPair(0.0333, 0.01, 2), { actual: "3.33%", threshold: "1.00%", tiny: false, digits: 2 });
  assert.deepEqual(pctPair(0.05004, 0.05, 1), { actual: "5.004%", threshold: "5.000%", tiny: false, digits: 3 });
  assert.deepEqual(pctPair(0.050000004, 0.05, 1), { actual: "5.0%", threshold: "5.0%", tiny: true, digits: 1 });
  assert.deepEqual(rpsPair(99.96, 100), { actual: "99.96건/초", threshold: "100.00건/초", tiny: false, digits: 2 });
  assert.deepEqual(rpsPair(1234.5, 100000), { actual: "1,234.5건/초", threshold: "100,000.0건/초", tiny: false, digits: 1 });
});
test("criterionPair", () => {
  assert.deepEqual(criterionPair("p95_ms", 43.2104, 1), { actual: "43.21ms", threshold: "1ms", tiny: false, digits: null });
  assert.deepEqual(criterionPair("p95_ms", 1.0004, 1), { actual: "1ms", threshold: "1ms", tiny: true, digits: null });
  assert.deepEqual(criterionPair("max_ms", 60000, 1, true), { actual: "≥ 60,000ms", threshold: "1ms", tiny: false, digits: null });
  assert.deepEqual(criterionPair("5xx_count", 1234, 0), { actual: "1,234건", threshold: "0건", tiny: false, digits: null });
  assert.deepEqual(criterionPair("error_rate", 0.0333, 0.01), { actual: "3.33%", threshold: "1.00%", tiny: false, digits: 2 });
  assert.deepEqual(criterionPair("rps", 99.96, 100), rpsPair(99.96, 100));
});
```

  그리고 `pair_regressions`(R31의 마지막 줄): `pctPair(0.0333, 0.01, 2)`의 글자가 `"3.3%"`(기본 자릿수 하나 낮춤)와 다르다 / `pctPair(0.05004, 0.05, 1).actual`이 `"5.00%"`(하나 덜 올림)와 다르다 / `pctPair(0.050000004, 0.05, 1).tiny`가 참이다.
  `words.test.mjs`는 새 낱말 넷을 기존 방식(`ko.ts` 열쇠 대조)으로 본다 — 그 파일의 표에 줄을 더한다.
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test` → 새 테스트가 `pctText is not defined` 따위로 떨어진다.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과.
- [ ] **Step 5: 커밋** — `feat(verify-print): 판정 쌍 글자 규칙 (verify-print A2)`.

---

### Task 3: 화면에서 요약 문장·기준 표를 뜬다

**Files:**
- Modify: `scripts/verify-print/src/extract.mjs`(`liftRawScreen`), `scripts/verify-print/src/dom.mjs`(`toScreen`), `scripts/verify-print/src/words.mjs`
- Test: `scripts/verify-print/test/dom.test.mjs`, `scripts/verify-print/test/fixtures.mjs`

**Interfaces:**
- 날것(`RawScreen`)에 더하는 것: `summary: string[]`(`.p-summary ol > li`의 글자, 모든 쪽에서 순서대로), 그리고 절의 표마다 `cls`(표의 `className`). 기준 표(`cls`에 `p-criteria`가 든 표)의 본문 줄은 A1의 `rawCell` 그대로 뜬다(네 칸).
- Produces: `toScreen(raw)`가 `summary`·`others`·`appendix`를 채운다(위 「함께 쓰는 형」).
  - `others.rows` = 제목 열쇠가 `W.secOverview`(「종합 결과」)인 절들 가운데 `cls`에 `p-criteria`가 든 표의 줄. `others.rest` = 그 절의 표 **뒤** 풀이 줄 가운데 `외 `로 시작하는 첫 줄, `others.oneLine` = 그 절의 풀이 줄(표 앞뒤 모두) 가운데 `그 밖의 기준 `으로 시작하는 첫 줄. 없으면 `null`.
  - `appendix` = 제목이 `/^부록(?: \d+)?\. 그 밖의 기준 전체(?: \(이어짐\))?$/u`에 맞는 절들의 `p-criteria` 표 줄을 순서대로 이은 것, `fragments` = 그 절 수. 그런 절이 없으면 `null`.
  - 기준 표의 줄은 `CritRow`로 — 네 칸의 글자(`norm`)를 그대로. 칸이 넷이 아닌 줄은 모자란 칸을 `""`로 채운다(맞대기에서 불일치가 난다).
- `words.mjs`에 더하는 낱말: `secOverview: "종합 결과"`(`print.section.overview`, 번호 뗀 글자), `appendixOther`(`print.section.appendixOther` — 함수 `(no) => …`), `criteriaTitle`(`print.criteria.title`).
- A1의 `joinFragments`는 고치지 않는다 — 기준 표는 줄 머리에 `.p-name`이 없어 그 함수로는 이름이 비므로 `toScreen` 안에서 따로 읽는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `dom.test.mjs`:
  - `lifts_summary_lines`: `raw.summary = ["  기준 3개를 모두 지켰습니다 ", "문제 단계: ③ c(오류 있음)"]` → `screen.summary`가 `norm`된 두 줄.
  - `others_table_and_rest`: 「1. 종합 결과」 절에 `p-criteria` 표(두 줄)와 표 뒤 풀이 `외 2개 기준 모두 달성` → `others.rows.length === 2`, 첫 줄이 `{ name: "50% 응답 시간", target: "5,000ms 이하", actual: "20.3ms", judgement: "● 달성" }`, `others.rest === "외 2개 기준 모두 달성"`, `oneLine === null`.
  - `others_one_line`: 표 없이 풀이 `그 밖의 기준 8개 중 5개 미달 — 표준판 참조` → `rows` 빈 배열, `oneLine`이 그 글자.
  - `appendix_joins_fragments`: 「부록 1. 그 밖의 기준 전체」(5줄)와 「부록 1. 그 밖의 기준 전체 (이어짐)」(3줄) → `appendix.rows.length === 8`, `fragments === 2`, 줄 순서 유지. 「부록 2. 단계별 평균 응답 시간」 절은 끼지 않는다.
  - `no_criteria_screen`: A1의 `fixtures.mjs` 날것 → `summary`는 배열, `others`는 `{ rows: [], rest: null, oneLine: null }`, `appendix === null`.
  - 「종합 결과」 절에 `p-criteria`가 아닌 표가 있어도 `others.rows`에 끼지 않는다(`ignores_other_tables_in_overview`).
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test`.
- [ ] **Step 3: 구현한다** — `liftRawScreen`에 `summary`와 표의 `cls`를 더한다(브라우저 안에서 도는 부분이라 판단을 넣지 않는다). `toScreen`에 세 칸을 더한다.
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과(A1의 테스트 포함).
- [ ] **Step 5: 브라우저에서 한 번 본다** — 워크트리의 릴리즈 컨트롤러를 빈 DB·빈 포트로 띄우고(`lsof -nP -iTCP:<포트>`가 빈 것을 읽은 뒤), 합격 기준을 건 run 하나를 curl로 만든다(`docs/dev/live-verify-backend.md`의 절차 — 지연 서버는 `/live-verify`의 것). 스크래치 폴더의 Node 스크립트로 `openBrowser(base).readScreen(…/runs/<id>/print)`를 불러 `summary`·`others`·`appendix`가 화면과 같은지 눈으로 본다(표준판과 `?kind=summary`). 끝나면 띄운 것을 `pgrep -f`로 찾아 내 것만 내린다. 결과(무엇을 봤고 무엇이 나왔나)를 task 보고에 적는다 — 이 부분은 단위 테스트 밖이다(R42).
- [ ] **Step 6: 커밋** — `feat(verify-print): 요약 문장과 기준 표를 화면에서 뜬다 (verify-print A2)`.

---

### Task 4: 판정 상자·지표 칸 목표 줄·그 밖의 기준 표 (R22–R24)

**Files:**
- Create: `scripts/verify-print/src/criteria.mjs`, `scripts/verify-print/src/check-verdict.mjs`
- Modify: `scripts/verify-print/src/words.mjs`, `scripts/verify-print/test/fixtures.mjs`
- Test: `scripts/verify-print/test/criteria.test.mjs`, `scripts/verify-print/test/check-verdict.test.mjs`

**Interfaces:**
- Consumes: `criterionPair`(Task 2), `Screen.others`·`appendix`(Task 3), `bundle`·`compare`(`check-head.mjs`), `scenarioSteps`(`steps.mjs`).
- Produces — `criteria.mjs`:
  - `CARD_METRICS = { [W.kpiRps]: "rps", [W.kpiMean]: "mean_ms", [W.kpiP95]: "p95_ms", [W.kpiErr]: "error_rate" }`.
  - `splitVerdict(rows) -> { cards: Map<label, VerdictRow>, others: VerdictRow[] }` — 지표마다 `target`이 없는 **첫** 줄이 그 칸의 줄이고, 나머지는 순서 그대로 `others`.
  - `criterionName(metric) -> string` — `W.criteriaNames[metric]`, 없으면 `/^p(\d+(?:\.\d+)?)_ms$/`의 수로 `W.percentileName(n)`, 그것도 아니면 `metric` 그대로.
  - `rowName(row, stepName) -> string` — `target`이 없으면 `criterionName`, 있으면 `W.criteriaStepName(stepName(row.target), criterionName(row.metric))`. `stepName(id)`는 시나리오의 이름(없으면 id).
  - `rowTexts(row, stepName) -> { name, target, actual, judgement }`(`name = rowName(row, stepName)`) — `pair = criterionPair(row.metric, row.actual, row.threshold, row.capped ?? false)`; `target = direction === "max" ? W.criteriaTargetMax(pair.threshold) : W.criteriaTargetMin(pair.threshold)`; `actual = row.no_sample ? W.noSample : pair.tiny ? \`${pair.actual} ${W.tiny}\` : pair.actual`; `judgement = row.passed ? W.criteriaPass : W.criteriaFail`.
  - `configuredCount(criteria) -> number` — run 설정에서 값이 있는 기준 수(`check.mjs`의 `CRITERIA_FIELDS` 열둘 + `max_percentiles_ms`의 길이 + `step_criteria`의 길이). `CRITERIA_FIELDS`를 이 파일에 적는다.
  - `stepLimit(criteria, stepId, metric) -> number|null` — 그 단계에 걸린 `op === "max"` 스텝 기준의 가장 작은 값, 없으면 run 기준(`error_rate` → `max_error_rate`, `p95_ms` → `max_p95_ms`), 그것도 없으면 `null`. (Task 5·6이 쓴다.)
- Produces — `check-verdict.mjs`:
  - `checkVerdictBox(screen, report, seen) -> Bundle` — 묶음 이름 「판정 상자」. `report.verdict`가 없으면 A1의 `checkNoCriteriaBox(screen)`를 그대로 돌려준다. 있으면: 상자 큰 글자 = 못 지킨 줄이 있으면 `W.verdictFail`, 없으면 `W.verdictPass`; 작은 글자 = `W.verdictSubFail(n, m)` / `W.verdictSubPass(n)`(n = 줄 수, m = 못 지킨 줄 수) — 칸 둘. 이어서 지표 칸 넷의 목표 줄: 줄이 없는 칸은 `W.kpiNoTarget`과 맞대고(칸 1), 있는 칸은 화면 글자를 `/^목표 (.+) (이하|이상) (● 달성|✕ 미달) \((.+)\)$/u`로 풀어 기준(`목표 <글자> 이하|이상`)·판정 낱말·실측 괄호 안 글자 세 칸을 맞댄다. 풀리지 않으면 세 칸 모두 어긋난 칸(찍힌 글자 = 줄 전체, 기대 = 만든 줄 전체). 실측 괄호 안의 기대 글자는 낱말 함수가 만든 글자에서 바깥 괄호를 뗀 것이다: `no_sample`이면 `W.kpiMeasuredNone(W.noSample)`, `tiny`면 `W.kpiMeasuredTiny(pair.actual)`, 그 밖은 `W.kpiMeasured(pair.actual)`.
    갈래: `seen.add("판정 상자 적합"|"판정 상자 부적합")`, 칸마다 `"지표 칸 달성 줄"|"지표 칸 미달 줄"`, 그리고 쌍 공통(`notePair(pair, base, row, seen)` — `criteria.mjs`에 두고 Task 5·6도 쓴다) — `pair.digits`가 기본 자릿수보다 크면 `"판정 쌍 자릿수 늘림"`, `tiny`면 `"판정 쌍 꼬리 표시"`, `capped`면 `"잘린 기준 줄"`, `no_sample`이면 `"표본 없는 기준 줄"`.
  - `checkOtherCriteria(screen, report, steps, kind, seen) -> Bundle` — 묶음 이름 「그 밖의 기준」. `others = splitVerdict(…).others`.
    - 기대 줄은 **자리로** 정한다(화면이 줄을 고르는 약속 — spec F17 — 을 검사기가 따로 쓴다). `fails` = `others` 가운데 못 지킨 줄(순서 그대로).
    - 표준판: `others`가 비면 표·「외」 줄이 없어야 한다(칸 1: `"표 없음"`). `others.length <= 6`이면 기대 줄 = `others` 그대로이고 `rest`가 없어야 한다. 넘으면 기대 줄 = `others`를 못 지킨 줄 먼저로 **안정 정렬**한 앞 6줄, 기대 「외」 줄은 나머지 줄들로 만든다 — 모두 지킴이면 `W.criteriaAllMet(n)`, 아니면 `W.criteriaRestMixed(n, parts, ref)`(parts = `W.criteriaRestPass(a)`·`W.criteriaRestFail(b)`를 ` · `로, 0인 것은 뺀다. `ref`는 화면 글자의 ` — ` 뒤 ` 참조` 앞을 그대로 받되 `/^부록(?: \d+)?$/u`가 아니면 어긋난 칸). 화면의 i번째 줄을 기대의 i번째 줄과 이름·기준·실측·판정 네 칸으로 맞댄다. 화면 줄이 남거나 모자라면 줄마다 어긋난 칸. 칸 1(줄 수) + 칸 1(「외」 줄이 있고 없음과 그 글자).
    - 요약판: 화면의 꼴을 읽는다. ① 표가 있으면 화면 줄 수 k가 `min(3, fails.length)`이거나 `min(1, fails.length)`여야 하고(아니면 어긋난 칸), 기대 줄 = `fails`의 앞 k줄을 자리로 네 칸씩, `rest`는 `fails.length − k > 0`이면 `W.criteriaRestFailOnly(그 수)`, 아니면 없어야 한다. ② 표가 없고 `oneLine`이 있으면 `W.criteriaOneLine(others.length, fails.length)`와 맞댄다(칸 1) — `fails.length === 0`인데 줄이 있으면 어긋난 칸. ③ 둘 다 없으면 `fails.length > 0`일 때 어긋난 칸(`"판정 표가 어느 꼴로도 없음"`), 0이면 칸 1 일치.
    - 갈래: `"본문 판정 표 6줄과 외 줄"`(표준판에서 6줄 + 「외」 줄을 맞댔을 때), `"스텝 기준 줄"`(`target` 있는 줄을 맞댔을 때), `"임의 백분위 줄"`(`W.criteriaNames`에 없는 `p…_ms` 줄을 맞댔을 때), `"요약판 판정 표"`, `"요약판 판정 한 줄"`, 그리고 `notePair`.
  - `checkAppendix(screen, report, steps, seen) -> Bundle` — 묶음 이름 「부록 판정 표」. `others.length > 6`일 때만 표가 있어야 하고(아니면 없어야 한다 — 칸 1), 있으면 기대 줄 = `others` 그대로(판정 줄 순서)이고 화면의 i번째 줄과 자리로 네 칸씩, 줄 수 칸 1. `fragments > 1`이면 `seen.add("이어진 표")`. `seen.add("부록 판정 표")`, 맞댄 줄이 8이면 `seen.add("부록 판정 표 8줄")`.
- `words.mjs`에 더하는 낱말(모두 `ko.ts` 열쇠 주석): `verdictFail`·`verdictPass`·`verdictSubFail`·`verdictSubPass`(`print.verdict.*`), `kpiTargetMax`·`kpiTargetMin`·`kpiMet`·`kpiMissed`·`kpiMeasured`·`kpiMeasuredTiny`·`kpiMeasuredNone`(`print.kpi.*`), `criteriaPass`·`criteriaFail`·`criteriaStepName`·`criteriaTargetMax`·`criteriaTargetMin`·`criteriaAllMet`·`criteriaRestMixed`·`criteriaRestPass`·`criteriaRestFail`·`criteriaRestFailOnly`·`criteriaOneLine`·`percentileName`·`criteriaNames`(`print.criteria.*` — `criteriaNames`는 `{ metric: 이름 }` 표로 열두 줄, `words.test.mjs`가 열쇠마다 대조한다).
- 이 task는 `check.mjs`를 고치지 않는다 — `checkScreen`은 Task 7에서 `checkNoCriteriaBox`를 `checkVerdictBox`로 바꾼다. 그때까지 새 함수들은 테스트만 부른다. `CRITERIA_FIELDS`도 이 task에서는 `criteria.mjs`에 **새로 적기만** 하고, `check.mjs`의 것을 지우고 불러 쓰게 바꾸는 일은 Task 7이 한다.
- `fixtures.mjs`에 더하는 것: `reportCritFail()`(`reportSteps()`에 Task 1의 `crit_fail` 기준으로 손으로 적은 `verdict.criteria` 12줄과 `verdict.passed: false`를 더한 것 — 값은 `reportSteps()`의 숫자에서 직접 적는다)와 그 화면 `screenCritFail(kind)`(글자는 검사기의 글자 함수로 만들지 않고 손으로 적는다), `reportCritPass()`·`screenCritPass()`.

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `criteria.test.mjs`: `splitVerdict`(고정 `p95_ms`와 임의 백분위 95가 함께면 첫 줄이 칸, 둘째는 `others`), `criterionName`(`"p90_ms"` → 「90% 응답 시간」, `"p99.9_ms"` → 「99.9% 응답 시간」, `"5xx_count"` → 「5xx 응답 수」), `rowName`(스텝 기준 → 「c · 95% 응답 시간」), `rowTexts`(지킴·못 지킴·`no_sample`·`capped`·`tiny` 다섯 줄을 글자로), `configuredCount`(Task 1의 `crit_fail` 기준 → 12, `rps_warmup_seconds`만 있는 기준 → 0), `stepLimit`(스텝 기준 둘 가운데 작은 값 / run 기준 / `null`).
  - `check-verdict.test.mjs`: `crit_fail_standard_matches`(세 묶음 모두 어긋난 칸 0, 「그 밖의 기준」 묶음이 6줄 × 4 + 2 = 26칸, 부록 8줄 × 4 + 1 = 33칸, `seen`에 R11의 갈래) · `crit_pass_matches`(상자 「● 적합」, 지표 칸 셋 달성 + 평균 칸 「목표 없음 (참고값)」, 「그 밖의 기준」은 표 없음 1칸) · `no_verdict_falls_back`(A1 화면에서 `checkVerdictBox`가 `checkNoCriteriaBox`와 같은 묶음) · 되돌려 확인(R39): `box_word_wrong`(상자 큰 글자를 「● 적합」으로 바꿈), `kpi_threshold_text_wrong`(「목표 1.00% 이하」를 「목표 1.0% 이하」로), `kpi_judgement_wrong`, `other_row_value_wrong`, `other_row_missing`(화면 줄 하나 뺌), `other_row_extra`, `rest_count_wrong`(「외 2개」를 「외 3개」로), `appendix_absent`(8줄인데 부록 없음), `appendix_present_unexpected`, `appendix_fragment_missing`(8줄 가운데 뒤 3줄 없음) — 각각 그 묶음이 어긋난 칸 ≥ 1.
  - Review Focus: `other_rows_unsorted`(`reportCritFail()`에서 화면이 지킨 줄 3개를 앞에 보이고 못 지킨 줄을 뒤로 민 6줄 + 그에 맞춘 「외 2개 기준(미달 2) — 부록 1 참조」 → 불일치), `summary_wrong_fail`(요약판 표 1줄이 `fails`의 첫 줄이 아닌 다른 못 지킨 줄 → 불일치), `duplicate_names_by_position`(같은 단계에 `p95_ms` 스텝 기준 둘[값 1·2] — 화면 두 줄이 자리대로 일치하고, 두 줄을 맞바꾸면 불일치), `summary_missing_all_forms`(요약판 화면에 표도 한 줄도 없는데 못 지킨 줄 5개 → 불일치), `summary_three_rows_and_rest`·`summary_one_row`·`summary_one_line`(세 꼴 각각 일치와 수 하나 바꾼 불일치), `summary_no_fails_no_block`(못 지킨 지표 칸 밖 줄이 0이면 표도 한 줄도 없어야 일치, 한 줄이 있으면 불일치), `summary_two_rows_is_wrong`(못 지킨 줄 5개인데 표 2줄 → 불일치).
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과.
- [ ] **Step 5: 커밋** — `feat(verify-print): 판정 상자·지표 칸 목표 줄·그 밖의 기준 표 (verify-print A2)`.

---

### Task 5: 속도 구간 표의 기준 꼴과 두 구간 표 (R19 A2)

**Files:**
- Modify: `scripts/verify-print/src/check-tables.mjs`(`checkSpeedTable`), `scripts/verify-print/src/words.mjs`
- Test: `scripts/verify-print/test/check-tables.test.mjs`

**Interfaces:**
- Consumes: `pctPair`(Task 2), `stepLimit`(Task 4).
- Produces: `checkSpeedTable(screen, report, steps, kind, seen, criteria = null)` — 여섯째 인자가 run 설정의 기준이다. 바뀌는 동작:
  - **표의 모양**: `twoBand = overall.fast == null && 모든 스텝 줄의 fast == null`(A1의 `||`·`some`을 바꾼다). 두 구간 표의 머리글은 `[W.speedColBar, <이내>, <초과>, W.speedColFail]`, 세 구간 표는 A1 그대로 다섯. 「아직 맞대지 않음」 불일치 줄은 없앤다.
  - **머리글 경계**: 경계가 모든 줄에서 같으면(`uniform`) 두 구간 표는 `W.speedHeadIn(B)`·`W.speedHeadOver(B)`, 세 구간 표는 A1 그대로. 같지 않으면 맞대지 않는다(R19).
  - **구간 칸**: 세 구간 표의 줄에서 그 줄의 `fast`가 `null`이고 구간 건수 합이 0보다 크면(합친 칸 — 합이 0인 줄은 A1 그대로 「—」 셋) 빠른 구간 자리 = `W.speedWithinMerged(fmtBoundary(그 줄 경계), fmtPct(within / 합))`, 중간 구간 자리 = `""`(칸 합침이 남긴 빈 자리). 두 구간 표의 줄은 이내 = `fmtPct(within / 합)`.
  - **초과 칸**: 그 줄의 `basis`가 `p95`·`p99`·`p50`이면 `pctPair(over / 합, ALLOWED[basis], 1)`의 실측 글자에 `tiny`면 `*`를 붙인 것, `default`면 A1 그대로 `fmtPct`. `ALLOWED = { p95: 0.05, p99: 0.01, p50: 0.5 }`는 이 파일에 따로 적는다.
  - **실패 칸**: 스텝 줄은 `limit = stepLimit(criteria, id, "error_rate")`, 「모든 단계」 줄은 `limit = criteria?.max_error_rate ?? null`. `limit`이 `null`이 아니면 `pctPair(rate, limit, 1)`의 실측 글자(+ `tiny`면 `*`), `null`이면 A1 그대로.
  - 앞의 ▲·✕는 A1처럼 떼고, 뒤의 `*`는 떼지 않는다.
  - 갈래: `"두 구간 표"`, `"합친 구간 칸"`, `"속도 구간 판정 쌍 칸"`(판정 쌍으로 맞댄 칸이 하나라도 있을 때), 그리고 쌍의 `"판정 쌍 자릿수 늘림"`·`"판정 쌍 꼬리 표시"`.
- `words.mjs`에 더하는 낱말: `speedHeadIn`(`print.speed.headIn`), `speedWithinMerged`(`print.speed.withinMerged`).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `check-tables.test.mjs`:
  - `speed_three_band_with_criteria`: `reportSteps()`의 `speed_bands`를 경계 5,000ms·`basis: "p95"`로 바꾸고 기준 `{ max_p95_ms: 5000, max_error_rate: 0.5 }` — 화면 초과 칸 「0.0%」, c 줄 실패 칸 「10.0%」 → 일치. c 줄 초과를 630건 가운데 32건(5.079…%)으로 바꾸면 기대 「5.1%」, 31건(4.92%)이면 「4.9%」.
  - `speed_pair_digits_grow`: 초과 몫이 0.05004(예: 합 100,000 · 초과 5,004)면 기대 「5.004%」, 화면이 「5.0%」면 불일치. 실패율이 기준과 6자리까지 같으면 기대 글자 끝에 `*`, 화면에 `*`가 없으면 불일치(`speed_star_missing`).
  - `speed_two_band`: 모든 줄 `fast: null`·경계 1ms·`basis: "p95"` — 머리글 `["응답 속도 비율", "1ms 이내", "1ms 초과", "실패"]`, 줄마다 이내·초과·실패 세 칸 → 일치. 이내 칸 값을 바꾸면 불일치. `seen`에 `"두 구간 표"`.
  - `speed_merged_row`: 세 구간 표에서 c만 `fast: null`·경계 500ms — c 줄의 칸이 `["500ms 이내 90.0%", "", "10.0%", …]` → 일치, `seen`에 `"합친 구간 칸"`. 같은 줄의 구간 건수가 모두 0이면(`speed_merged_row_empty`) 기대는 「—」 셋이고 합친 칸 글자가 찍혀 있으면 불일치.
  - `speed_mixed_boundaries_skip_header`: 경계가 줄마다 다르면 머리글 경계 칸을 맞대지 않고 어긋난 칸도 없다.
  - `speed_no_criteria_unchanged`: A1의 기존 테스트가 여섯째 인자 없이 그대로 통과한다. 기준 없는 화면의 칸에 `*`가 붙으면 불일치(`speed_star_without_criteria`).
  - `speed_step_error_limit`: 스텝 기준 `error_rate` 0.5가 a에만 걸리고 run 기준이 없으면 a 줄만 쌍 글자, 나머지는 `fmtPct`.
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과.
- [ ] **Step 5: 커밋** — `feat(verify-print): 속도 구간 표의 기준 꼴과 두 구간 표 (verify-print A2)`.

---

### Task 6: 요약 문장 (R25·R26)

**Files:**
- Create: `scripts/verify-print/src/check-sentences.mjs`, `scripts/verify-print/src/template.mjs`(`check-tables.mjs`의 `tpl`·`splitTpl`을 옮겨 `export`)
- Modify: `scripts/verify-print/src/words.mjs`, `scripts/verify-print/src/check-tables.mjs`(두 함수를 `template.mjs`에서 불러 쓴다 — 동작은 그대로, A1의 테스트가 그대로 통과)
- Test: `scripts/verify-print/test/check-sentences.test.mjs`

**Interfaces:**
- Consumes: `Screen.summary`(Task 3), `criterionPair`·`fmtMs`·`fmtCount`(`format.mjs`), `splitVerdict`·`rowName`·`stepLimit`(Task 4), `scenarioSteps`.
- Produces: `checkSentences(screen, report, steps, seen, criteria = null) -> Bundle` — 묶음 이름 「요약 문장」. 표준판·요약판 모두 화면에 **보이는 문장만** 본다. 문장이 하나도 없으면 어긋난 칸(`"문장 없음"`). 먼저 구조 칸 1개(「문장 꼴」)를 세고, 문장마다 아래 순서로 꼴을 알아본다 — 단계 이름은 시나리오 이름 목록(`steps.main`, 리포트에만 있는 id 포함)에서 **긴 이름부터** 그 꼴에 넣어 보아 찾는다(문장에서 이름을 정규식으로 잘라 내지 않는다).

| 꼴 | 알아보는 법 | 맞대는 칸 | 갈래 |
|---|---|---|---|
| 모두 지킴 | `W.sentAllMet(n)`의 뼈대 | 문장 전체 = `W.sentAllMet(verdict.criteria.length)` — 1칸 | `문장: 모두 지킴` |
| 넘음·모자람 | 문장에 ` 기준을 넘었습니다 (`·` 기준에 못 미쳤습니다 (`·` 기준을 지키지 못했습니다 (` 가운데 하나가 든다. 기대 문장은 **판정 줄 순서의 첫 못 지킨 줄 하나**로 만든다(지표 칸 줄 포함 — `verdict.criteria` 전체에서): 주어 = `rowName` + `W.criteriaSubj[metric]`(없으면 백분위는 「이」, 모르는 지표는 `W.unknownSubj`), `no_sample`이면 `W.sentVerdictNoSample`, `max`면 `W.sentVerdictOver`, `min`이면 `W.sentVerdictUnder`(실측 글자는 `tiny`면 뒤에 ` ${W.tiny}`), 못 지킨 줄이 둘 이상이면 뒤에 `W.sentMore(못 지킨 수 − 1)`. 못 지킨 줄이 없는데 이 꼴이 나오면 어긋난 칸 | 문장 전체 — 1칸(이름·실측·기준·꼬리 표시·「 외 N개」가 모두 든다) | `문장: 넘음·모자람`, 쌍의 갈래 |
| 문제 단계 | `W.sentProblemHead`로 시작 | 읽지 않는다(0칸) | `문장: 문제 단계` |
| 흩어짐 | `W.sentScattered(이름, N)` — 이름 후보를 넣어 `N`만 `\d+`로 둔 뼈대 | N = `round(min(1, 그 단계 error_count / summary.errors) × 100)` — 1칸 | `문장: 오류 흩어짐` |
| 오류 몫 | `오류의 N%는 '이름'에서 났고, ` 뒤에 `W.sentIdentityResidual`·`W.sentIdentityNotSent`·`대부분 <코드 글자>입니다.` 가운데 하나, 그 뒤에 시각 꼬리(` 시작 … 뒤 처음 나타났습니다.`·` 시작 … 뒤부터 계속 났습니다.`)가 있거나 없다 | N(위와 같은 식) 1칸. 코드 글자가 `^\d{3}`으로 시작하면 그 단계 `status_counts[코드] >= 1`인지 1칸, `W.sentNoneCodePrefix`(「응답 없음」)로 시작하면 `status_counts["0"] >= 1`인지 1칸. 시각은 읽지 않는다 | `문장: 오류 몫` |
| 가려진 응답 | `'이름'에서 <코드> 응답 <건수>건이 있었지만 ` 뒤에 세 꼬리(`W.sentHiddenTails`) 가운데 하나 | 건수 글자 = `fmtCount(그 단계 status_counts[코드] ?? 0)` — 1칸 | `문장: 가려진 응답` |
| 느린 단계 | `'이름'(은)는 느립니다 (95% 응답 <실측>, 기준 <기준>)` + 있을 수도 있는 ` 외 N개` | `limit = stepLimit(criteria, id, "p95_ms")`(없으면 어긋난 칸), `ms = stats ? stats.p95_us / 1000 : p95_ms`, `cut = stats ? stats.p95_us >= 60_000_000 : p95_ms >= 60000`, `pair = criterionPair("p95_ms", ms, limit, cut)` — 실측(`tiny`면 뒤에 ` ${W.tiny}`)·기준 2칸. 「 외 N개」는 읽지 않는다 | `문장: 느린 단계` |
| 아무 것도 없을 때 | `W.sentFallback(글자)`의 뼈대 | 문장 전체 = `W.sentFallback(fmtMs(summary.p95_ms))` — 1칸 | `문장: 오류 없이 끝남` |
| 그 밖 | 위 어느 꼴도 아님 | 숫자(`\d`)가 들었으면 어긋난 칸 「알 수 없는 문장」, 없으면 넘어간다 | — |

- `words.mjs`에 더하는 낱말(모두 `print.sentence.*`, 열쇠 주석): `sentAllMet`, `sentVerdictOver`, `sentVerdictUnder`, `sentVerdictNoSample`, `sentMore`, `sentProblemHead`, `sentScattered`, `sentIdentityMain`, `sentIdentityMostly`, `sentIdentityResidual`, `sentIdentityNotSent`, `sentNoneCodePrefix`(`print.table.none`), `sentFirstSeen`, `sentContinuing`, `sentHiddenUncounted`, `sentHiddenUncountedRule2`, `sentHiddenUnknown`, `sentSlow`, `sentFallback`, 그리고 `criteriaSubj`(`print.criteria.names[*].subj` 열두 줄)·`unknownSubj`(`print.criteria.unknownSubj`). 뼈대는 A1의 `tpl`·`splitTpl`(`check-tables.mjs`)과 같은 방식으로 낱말 함수에서 만든다 — 그 둘을 `check-head.mjs` 옆의 공용 자리(`template.mjs`)로 옮겨 두 파일이 함께 쓴다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `check-sentences.test.mjs`. 꼴마다 일치 하나와 수 하나를 바꾼 불일치 하나:
  - `all_met`(「기준 3개를 모두 지켰습니다」 ↔ 줄 3 / 화면이 4면 불일치)
  - `verdict_over_with_more`(`reportCritFail()` — 화면 문장을 손으로 적는다: 첫 못 지킨 줄의 이름·실측·기준 + 「 외 N개」. 실측 글자의 자릿수를 하나 줄이면 불일치, 「 외 N개」의 N을 바꾸면 불일치)
  - `verdict_under`(`rps` 줄만 못 지킨 판정 — 「처리량이 기준에 못 미쳤습니다 (측정 207.3건/초, 기준 100,000.0건/초 이상)」)
  - `verdict_step_subject`(스텝 기준 줄 — 주어 「c · 95% 응답 시간이」)
  - `verdict_names_other_row`(화면 문장이 둘째 못 지킨 줄의 이름·값으로 적혀 있으면 불일치 — 기대는 첫 못 지킨 줄)
  - `problem_line_is_skipped`(0칸이지만 묶음은 「문장 꼴」 1칸으로 일치)
  - `share_boundary`(한 단계의 오류 몫이 49%·50%·51%인 리포트 셋 — 49%는 흩어짐 꼴 「49%」, 50%·51%는 오류 몫 꼴의 N과 맞는다. 검사기는 화면이 고른 꼴대로 N만 맞대므로, 49%인데 화면이 오류 몫 꼴 「오류의 49%는 …」이어도 N이 맞으면 일치다 — 어느 꼴을 고르는지는 보지 않는다)
  - `scattered`·`identity_code`(「오류의 100%는 'c'에서 났고, 대부분 500(서버 오류)입니다. 시작 1초 뒤부터 계속 났습니다.」 — N과 코드 2칸, 코드를 `status_counts`에 없는 503으로 바꾸면 불일치, 시각 글자를 바꿔도 일치)
  - `identity_residual`·`identity_not_sent`(코드 칸 없이 N만)
  - `hidden`(세 꼬리 각각, 건수 바꾸면 불일치)
  - `slow`(실측·기준 2칸, 「 외 2개」가 붙어도 일치, 기준 글자를 바꾸면 불일치, 그 단계에 95% 기준이 없으면 불일치)
  - `fallback`(「오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다.」)
  - `unknown_sentence_with_digits`(불일치)·`unknown_sentence_without_digits`(넘어감)·`no_sentences`(불일치)
  - Review Focus `step_name_with_quotes`: 단계 이름이 `'x' 외 3개`와 `'x'` 둘인 시나리오에서 오류 몫 문장이 긴 이름의 단계와 맞대어진다.
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과.
- [ ] **Step 5: 커밋** — `feat(verify-print): 요약 문장 속 숫자를 맞댄다 (verify-print A2)`.

---

### Task 7: 묶음 엮기·범위·갈래·보고서 글

**Files:**
- Modify: `scripts/verify-print/src/check.mjs`, `scripts/verify-print/src/cli.mjs`(`checkRunUnguarded`가 `criteria: run.profile?.criteria ?? null`을 넘긴다), `scripts/verify-print/src/report.mjs`(`CONFIRMED`·`CANNOT`)
- Test: `scripts/verify-print/test/check.test.mjs`, `scripts/verify-print/test/cli.test.mjs`, `scripts/verify-print/test/report.test.mjs`

**Interfaces:**
- Consumes: Task 4–6의 묶음 함수.
- Produces:
  - `checkScreen({ screen, report, runId, kind, seen, criteria })`의 묶음 순서 — 공통: 측정 식별, 다른 기준 줄, 지표 칸, 판정 상자(`checkVerdictBox`), 요약 문장, 그 밖의 기준, 단계별 결과 표. 표준판은 이어서 부록 판정 표, 응답 시간 통계 표, 준비 스텝 표, 응답 속도 구간 표(`criteria`를 넘긴다). 표준판 11개 · 요약판 7개.
  - `check.mjs`의 `CRITERIA_FIELDS`·`criteriaHasAny`를 지우고 `criteria.mjs`의 `configuredCount`를 불러 쓴다.
  - `outOfScope(run, report)` — A1의 「기준이 걸린 run」 줄을 없애고 대신: `configuredCount(run.profile?.criteria) > 0`인데 `report.verdict`가 없으면 `"합격 기준은 있는데 판정이 없는 run은 이 검사의 범위 밖"`, `report.verdict`가 있는데 `verdict.criteria.length !== configuredCount(…)`면 `"판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖"`.
  - `BRANCHES`에 더하는 이름(Task 4–6이 `seen`에 넣는 것 전부): `판정 상자 적합`, `판정 상자 부적합`, `지표 칸 달성 줄`, `지표 칸 미달 줄`, `본문 판정 표 6줄과 외 줄`, `부록 판정 표`, `부록 판정 표 8줄`, `스텝 기준 줄`, `임의 백분위 줄`, `요약판 판정 표`, `요약판 판정 한 줄`, `판정 쌍 자릿수 늘림`, `판정 쌍 꼬리 표시`, `잘린 기준 줄`, `표본 없는 기준 줄`, `두 구간 표`, `합친 구간 칸`, `속도 구간 판정 쌍 칸`, `문장: 모두 지킴`, `문장: 넘음·모자람`, `문장: 문제 단계`, `문장: 오류 흩어짐`, `문장: 오류 몫`, `문장: 가려진 응답`, `문장: 느린 단계`, `문장: 오류 없이 끝남`.
  - `expectedBranches(caseId)`(R11) — `crit_pass`: `판정 상자 적합`, `지표 칸 달성 줄`, `속도 구간 판정 쌍 칸`. `crit_fail`: `판정 상자 부적합`, `지표 칸 달성 줄`, `지표 칸 미달 줄`, `본문 판정 표 6줄과 외 줄`, `부록 판정 표 8줄`, `스텝 기준 줄`, `임의 백분위 줄`, `속도 구간 판정 쌍 칸`. `over60`은 A1 그대로.
  - `report.mjs`: `CANNOT`에서 「판정 숫자(기준을 건 run의 판정 칸)·요약 문장 — 다음 조각에서 다룬다.」 줄을 지우고, `CONFIRMED`에 「합격 기준을 건 run의 판정 상자·지표 칸의 목표 줄·그 밖의 기준 표·부록 표·속도 구간의 판정 쌍 칸, 그리고 요약 문장 속 숫자를 리포트의 판정 줄에서 만든 기대 글자와 맞댔다.」를 더한다. `CANNOT`의 「오류로 센 코드의 분류에 기대는 것」 줄은 그대로다(spec §4).

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `check.test.mjs`: `screen_bundle_names`(표준판 11개·요약판 7개의 이름과 순서), `crit_fail_screen_all_match`(`reportCritFail()`·`screenCritFail("standard")`·기준 → 모든 묶음 일치이고 `expectedBranches("crit_fail")`가 모두 `seen`에 있다), `no_criteria_screen_all_match`(A1의 화면에 `summary` 한 줄을 더한 것 → 모든 묶음 일치), `criteria_without_verdict_is_out_of_scope`, `verdict_row_count_differs_is_out_of_scope`, `criteria_run_is_in_scope`(A1의 「범위 밖」 테스트를 뒤집는다), `expected_branches_for_crit_cases`, `branches_cover_every_seen_name`(Task 4–6의 테스트 화면들을 돌려 `seen`에 든 이름이 모두 `BRANCHES`에 있다).
  - `cli.test.mjs`: 가짜 컨트롤러가 준 run의 `profile.criteria`가 `checkScreen`까지 간다(속도 구간 실패 칸이 쌍 글자로 맞대어지는 화면으로 본다).
  - `report.test.mjs`: 「판단할 수 없는 것」에 「다음 조각에서 다룬다」가 「비교 인쇄 보고서」 줄 하나에만 남고, 「확인된 것」에 새 줄이 있다.
- [ ] **Step 2: 실패를 확인한다** — `just verify-print-test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `just verify-print-test` 전부 통과. `grep -rn '아직 맞대지 않음\|(A1)' scripts/verify-print/src` → 0줄.
- [ ] **Step 5: 커밋** — `feat(verify-print): 판정·문장 묶음을 엮고 기준을 건 run을 범위에 넣는다 (verify-print A2)`.

---

### Task 8: 전체 인쇄 판 실측과 문서

**Files:**
- Modify: `docs/dev/measurement-verification.md`(§8 「인쇄 숫자」), `docs/superpowers/specs/2026-12-10-verify-print-design.md`(상태 줄)
- 코드 수정은 실측이 결함을 드러냈을 때만 — 그때는 실패하는 단위 테스트를 먼저 더한다.

아래 수는 저작 때 모른다 — **구현 중 실측으로 확정**한다. 기대와 다르면 멈추고, 다시 돌려 재현한 뒤, 사실대로 적는다.

- [ ] **Step 1: 인쇄 판 한 번** — `just verify-print --out <스크래치>/vp-a2-1`. 통과 신호: 종료 코드 0, 「인쇄 숫자: N / N 묶음 일치(칸 K개)」, 보고서에 시험 21개 · 화면 44개, `crit_pass`·`crit_fail` 블록에 「판정 상자」·「그 밖의 기준」·「부록 판정 표」·「요약 문장」 묶음, 기다린 갈래 빠짐 0. 「측정 검증」 줄을 A1의 「975 / 975」와 견준다 — 기준 시험 둘이 더한 줄 수를 적고, 그 줄들이 `steps`의 줄 수의 두 배와 같은지 본다. **어긋난 줄이 있거나 줄 수가 그렇게 설명되지 않으면 멈추고 보고한다**(R11). 노트북이 잠든 구간을 걸친 실행은 `pmset -g log`로 가려 다시 돌린다(A1의 요령).
- [ ] **Step 2: 다섯 번** — 같은 명령을 네 번 더(`vp-a2-2` … `vp-a2-5`). 인쇄 판정·묶음 수·칸 수가 매번 같은지, 두 기준 시험의 응답 시간 줄이 `steps`의 허용 폭 안인지 본다. 어긋나면 덮지 말고 멈춰 보고한다.
- [ ] **Step 3: 되돌려 확인 ④(spec §5)** — `ui/src/print/format.ts`의 `digitPair`에서 자릿수 늘리기를 꺼 보고(반복을 `base`에서 끝내게) `just verify-print --only crit_fail --out <스크래치>/vp-a2-teeth` → 판정 쌍이 든 묶음이 불일치·종료 코드 1인지. 이 판의 값으로는 자릿수가 늘지 않아 불일치가 안 나오면(갈래 `판정 쌍 자릿수 늘림`이 「나오지 않은 갈래」에 있으면) 그 사실을 적고, 대신 붙기 방식으로 자릿수가 늘어나는 기준(실측에 아주 가까운 `max_error_rate`)을 건 run을 curl로 만들어 `--controller … --run <id>`로 본다. `ui/src`를 잠깐 고치는 일은 A1과 같이 한다 — Edit 도구가 아니라(`tdd-guard`가 `ui/src` 편집을 막고 포맷 훅이 돈다) 스크래치의 스크립트로 그 한 줄을 바꾸고, 끝나면 같은 스크립트로 되돌린 뒤 `git diff --quiet ui/src`가 0으로 끝나는지 확인하고 다시 돌려 일치를 본다. `checkout`·`stash`는 쓰지 않는다.
- [ ] **Step 4: 요약판의 세 꼴** — `print-raw.json`에서 `crit_fail` 요약판이 어느 꼴(표 3줄·표 1줄·건수 한 줄)로 맞대어졌는지 적는다. 나오지 않은 꼴은 「나오지 않은 갈래」에 이름으로 남는지 확인한다.
- [ ] **Step 5: 보고서 모양** — `print-report.html`을 폭 718px·1,280px에서 열어 넘치는 칸이 0인지 잰다(A1과 같은 방법 — `scrollWidth > clientWidth`인 요소 수). 새 묶음 이름·갈래 이름이 가장 긴 줄에서도 본다.
- [ ] **Step 6: 전체 판** — `just verify-measurement` 한 번 → 1194줄 그대로.
- [ ] **Step 7: 문서** — `docs/dev/measurement-verification.md` §8에 A2가 맞대는 것(판정 상자·목표 줄·기준 표·부록·속도 구간 쌍 칸·요약 문장), 보지 않는 것(문제 단계 문장·시각·「가장 큰 것」인지), 위 Step 1–6의 실측(명령·수·길이)을 더한다. spec의 상태 줄을 「A2 구현 끝」으로 고치고, spec R24(「단계 이름으로 짝짓는다」)·R25(「이름(+단계 이름)으로 찾는다」)의 글자를 이 plan이 좁힌 대로(줄은 자리로, 문장은 판정 줄 순서의 첫 못 지킨 줄로) 맞춘다.
- [ ] **Step 8: 커밋** — `docs(verify): 인쇄 숫자 A2 쓰는 법과 실측 (verify-print A2)`.

---

## 라이브 검증 (US-anchored — spec §5)

| US | 절차 | 통과 신호 |
|---|---|---|
| US1(판정 표)·US2(판정 상자·기준과 실측·요약 문장) | Task 8 Step 1 | 종료 코드 0, 「N / N 묶음 일치」, 시험 21개 · 화면 44개, 두 기준 시험의 새 묶음, 기다린 갈래 빠짐 0 |
| US4 | Task 8 Step 3 | 자릿수 늘리기를 끄면 불일치·종료 코드 1, 원복 뒤 일치 |
| US3·US5 | A1에서 확인했고 이 조각은 그 흐름을 고치지 않는다 — Task 8 Step 1의 `steady` 네 화면이 그대로 일치인지만 본다 | `steady` 블록 네 화면 일치 |

## 하지 않는 것

- 비교 인쇄 보고서, 계단 run, 요청 0건·중단·실패한 run(spec §4 그대로).
- 판정이 없는 기준(「평가 불가」·「판정 안 함」 꼴) — 그런 run은 범위 밖 한 줄이다(Task 7).
- 문제 단계 문장, 문장의 시각, 느린 단계 문장의 「 외 N개」, 오류 몫 문장의 코드가 「가장 많은 것」인지(spec §4).
- 속도 구간 표 아래의 풀이 줄·각주(「* 기준과 차이가 아주 작은 값입니다.」 포함).
