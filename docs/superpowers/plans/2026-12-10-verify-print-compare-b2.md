# 인쇄 숫자 맞대기 조각 B2 (기준을 건 비교) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 인쇄 판에 합격 기준을 건 비교 시험 `cmp_crit`를 더하고, 검사기가 비교 인쇄 화면의 판정 글자(머리의 판정 낱말·종합 상자의 판정 줄과 그 한 표·요약 문장 1번 줄·덤벨 표의 기준 넘나듦 글자)를 두 run의 리포트·설정에서 따로 계산한 기대 글자와 맞댄다.

**Architecture:** 검증 도구(Rust)는 `Suite::Print` 끝에 `cmp_crit`(run 둘, 같은 기준, 응답만 다름)를 싣는다. 검사기(Node)는 B1이 「B2가 채운다」로 비워 둔 세 자리(`check-compare-head.mjs`의 `noCriteria` 가름 셋)를 채우고, 덤벨 표의 둘째 줄 글자에서 넘나듦 글자를 갈라 읽는다. 흐름(`cli.mjs`)·보고서 틀은 그대로다.

**Tech Stack:** Rust(`crates/verify`), Node ≥ 20 ESM(빌드 없음), `playwright`·`yaml`(버전 그대로), `node --test`, just. 새 의존성 없음.

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-10-verify-print-compare-design.md` — 이 plan은 **B2**만 한다(R27–R32, R33–R35 가운데 B2 몫, §5의 B2 줄). 앞 plan: `docs/superpowers/plans/2026-12-10-verify-print-compare-b1.md`(「함께 쓰는 형」은 거기 것을 그대로 쓰고, 이 plan이 더하는 칸만 아래에 적는다).

## 확인한 사실과 그 명령 (2026-12-10, 워크트리 `verify-print-b2`, 커밋 `d45522c7`)

| # | 사실 | 확인한 명령 |
|---|---|---|
| P1 | B1이 B2로 넘긴 자리는 `check-compare-head.mjs`의 `noCriteria` 가름 셋이다: 머리의 판정 낱말(기준이 있는 run은 맞대지 않음), 종합 상자의 판정 줄(둘 다 기준이 없을 때만 「(없음)」과 맞댐), 요약 1번 줄(둘 다 기준이 없을 때만 글자까지). | `grep -n 'noCriteria' scripts/verify-print/src/check-compare-head.mjs` |
| P2 | 그 세 자리를 못박은 B1 테스트는 셋이다: `head_criteria_run_skips_verdict_word`·`box_verdict_line_left_to_b2_when_criteria_set`·`lines_criteria_run_only_needs_a_judgement_line`. | `grep -n 'criteria' scripts/verify-print/test/check-compare-head.test.mjs` |
| P3 | 화면의 머리 판정 낱말은 상자의 마지막 `span` 글자이고 `verdictWord(run.box)`다 — 적합 「● 적합」, 부적합 「✕ 부적합」, 기준 없음 「기준 미설정」. 「판정」 앞 글자는 그 `span` 밖이다. | `grep -n 'function RunBox' -A16 ui/src/print/compare/components/CompareHeader.tsx`, `grep -n 'export function verdictWord' -A14 ui/src/print/compare/headline.ts`, `grep -n 'fail: "✕ 부적합"' -A4 ui/src/i18n/ko.ts` |
| P4 | 판정 상태: `report.verdict`가 있으면 못 지킨 줄이 하나라도 있을 때 부적합, 아니면 적합. 없고 기준도 없으면 「기준 미설정」. 그 밖(요청 0건·중단·실패·기준은 있는데 판정 없음)은 검사기의 범위 밖(`outOfScope`)이라 화면을 열지 않는다. | `grep -n 'export function verdictBox' -A16 ui/src/print/verdict.ts`, `grep -n 'export function outOfScope' -A20 scripts/verify-print/src/check.mjs` |
| P5 | 종합 상자의 판정 줄은 `.p-cmp-vbox-verdict` 글자 「판정 ✕ → ●」(또는 「판정 ● → ✕」)이고, 두 run의 기준이 같고 판정이 부적합 ↔ 적합으로 바뀐 때만 그려진다. 그 한 표는 결론에만 들어가고 개수 네 글자(주요 지표 N개 중 …)는 그대로다. | `grep -n 'function verdictSignalOf' -A6 ui/src/print/compare/headline.ts`, `grep -n 'const signal = ' -A22 ui/src/print/compare/headline.ts`, `grep -n 'verdictChange &&' -A7 ui/src/print/compare/components/HeadlineBox.tsx`, `grep -n 'verdictLine: (before' ui/src/i18n/ko.ts` |
| P6 | 화면이 「기준이 같다」고 보는 식은 `profile` 둘이 읽히고, 펼친 기준(`지표|대상|방향` → 값)의 표가 같은 것이다(JSON 글자 비교가 아니다). | `grep -n 'function criteriaMap' -A5 ui/src/print/compare/fairness.ts`, `grep -n 'const ca = criteriaMap' -A22 ui/src/print/compare/fairness.ts` |
| P7 | 요약 1번 줄의 세 꼴: 두 낱말이 같으면 「판정은 두 측정 모두 W입니다.」, 둘 다 적합·부적합 가운데 하나이고 다르면 「판정이 B → A(으)로 바뀌었습니다.」(조사는 이후 낱말로 고른다), 그 밖은 「판정은 이전 B, 이후 A입니다.」. 이후가 적합이면 한 칸 띄고 「기준 N개를 모두 지켰습니다.」(N = 이후 리포트의 판정 줄 수)가 붙는다. | `grep -n 'function verdictLine' -A8 ui/src/print/compare/headline.ts`, `grep -n 'const met = ' -A2 ui/src/print/compare/headline.ts`, `grep -n 'verdictChanged: ' -A20 ui/src/i18n/ko.ts` |
| P8 | 덤벨 줄의 값 칸은 `div` 둘이고, 둘째 `div`는 `<b>낱말</b>` 뒤에 (있으면) 한 칸 띄고 `<b>기준 안으로</b>`/`<b>기준 초과</b>`다. 낱말이 없고 넘나듦 글자만 있을 수 있다. 검사기는 지금 둘째 `div` 글자 전체를 `words`로 읽는다. | `grep -n 'r.crossText &&' -B3 -A8 ui/src/print/compare/components/DumbbellTable.tsx`, `grep -n 'words:' scripts/verify-print/src/dom-compare.mjs` |
| P9 | 넘나듦 글자의 식: 그 지표의 상한(`max_p95_ms`·`max_mean_ms`)이 두 run에서 같은 수이고, 두 run 어디에도 그 지표(`p95_ms`·`mean_ms`)의 스텝 기준이 없고, 상한 ≤ 눈금 끝일 때만. 두 쪽 다 값이 있는 줄에서 이전 > 상한 · 이후 ≤ 상한이면 「기준 안으로」(이후가 60초 칸이면 없음), 이전 ≤ 상한 · 이후 > 상한이면 「기준 초과」(이전이 60초 칸이면 없음). | `grep -n 'const bMax = ' -A12 ui/src/print/compare/dumbbell.ts`, `grep -n 'let crossText' -A6 ui/src/print/compare/dumbbell.ts`, `grep -n 'function stepCriterion' -A4 ui/src/print/compare/dumbbell.ts` |
| P10 | 검증 도구의 비교 시험은 `compare_parent`·`compare_run`으로 만들고, 인쇄 판은 전체 판의 비교 시험을 끝에 싣는다. `closed_loop(vus, secs)`는 `{"vus","duration_seconds","latency_basis":"body"}`다. 비교 내보내기의 「기다린 갈래」는 아는 id 넷뿐이고 모르는 id는 줄을 만들지 않는다. | `grep -n 'fn compare_parent' -A20 crates/verify/src/cases.rs`, `grep -n 'Suite::Print =>' -A12 crates/verify/src/cases.rs`, `grep -n 'fn closed_loop' -A3 crates/verify/src/cases.rs`, `grep -n 'pub fn branch_item' -A24 crates/verify/src/exports_compare.rs` |
| P11 | 검사기의 글자: `fmtBoundary(30)` = 「30ms」, `fmtMs(27)` = 「0.03초」, `fmtMs(12)` = 「0.01초」, `fmtMs(15)` = 「0.02초」, `fmtMs(40)` = 「0.04초」. | `cd scripts/verify-print && node -e 'import("./src/format.mjs").then(f=>console.log(f.fmtBoundary(30),f.fmtMs(27),f.fmtMs(12),f.fmtMs(15),f.fmtMs(40)))'` |

## Global Constraints

- 검사기는 `ui/src`의 어떤 파일도 불러 쓰지 않는다. 낱말은 `ui/src/i18n/ko.ts`에서 **읽어 옮겨 적고**(`words.mjs`, 줄 끝 주석에 `ko.ts` 열쇠 — `test/words.test.mjs`가 대조한다), 식은 위 P3–P9를 읽어 따로 쓴다. `ui/src`는 고치지 않는다.
- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다.
- 전체 판·짧은 판의 시험 목록·줄 수는 바뀌지 않는다(전체 판 1194줄). 인쇄 판의 앞 25개 시험의 정의도 그대로다.
- 기준을 건 run의 비교 내보내기를 맞대는 것은 `cmp_crit`가 처음이다. 기존 비교 내보내기 맞대기나 측정 검증이 어긋나면 **멈추고 보고한다**. 덮지 않고 허용 폭을 넓히지 않는다(`crates/verify/CLAUDE.md`).
- 대상에서 온 글자(화면 글자·단계 이름·기대 글자)는 `Bundle.bad`에 그대로 싣고, 자르기(64자)·이스케이프는 `report.mjs`가 한다. 보고서·`print-raw.json`에 호스트·사용자·IP·포트·경로·run 라벨·시나리오 이름을 싣지 않는다.
- 묶음의 판정 = `bad.length === 0 && cells >= 1`. 화면 글자와 기대 글자는 `norm()`을 거쳐 맞댄다.
- 테스트의 화면 글자는 검사기의 글자 함수로 만들지 않고 **손으로 적는다**(자기 자신과 맞대지 않게). 이 plan에 적은 글자는 P11의 명령으로 값을 넣어 본 것이다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다 — 코드를 고치거나, 못 고치면 보고한다(`docs/dev/working-rules.md` §7). 코드 파일은 Edit 도구로 고친다(`sed`·`node -e`로 고치지 않는다).
- 커밋: `git commit -F <파일>`, 파이프 금지, `--no-verify` 금지. cargo 영향 커밋은 수 분 걸린다(단일 foreground 호출, 600000ms). `scripts/` 아래는 커밋 게이트가 돌리지 않으므로 검사기를 고친 task는 커밋 전에 `just verify-print-test`를 직접 돌린다. 워크트리 격리 세션은 `;`·`|`·`$( )`가 든 git 명령을 거부한다 — 단독 호출로.
- 한글 글은 리포의 문체(「~다」 평서, 풀어 쓴 낱말)를 따른다.

## Review Focus

1. **판정 줄이 있어야 할 때 없고, 없어야 할 때 있음** — 기준이 같고 부적합 → 적합이면 「판정 ✕ → ●」가 있어야 하고, 기준이 다른 쌍·판정이 그대로인 쌍·한쪽만 기준이 있는 쌍에는 없어야 한다. 방향이 뒤집힌 글자(「판정 ● → ✕」)도 불일치다(Task 3 `box_verdict_line_*`).
2. **판정의 한 표만으로 정해지는 결론** — 주요 지표가 모두 비슷한데 판정이 좋아졌으면 「▼ 개선」이고 2번 줄은 없어야 한다. 지표가 좋아졌는데 판정이 나빠졌으면 「◆ 엇갈림」이고 3번 줄은 없어야 한다(나빠진 지표가 없다). 개수 네 글자에는 판정의 표가 들어가지 않는다(Task 2 `headline_signal_*`, Task 3 `verdict_only_*`).
3. **상한에 꼭 놓인 값** — 이후 값이 상한과 같으면 「기준 안으로」(이하), 이전 값이 상한과 같고 이후가 넘으면 「기준 초과」다. 60초 칸인 쪽이 상한 안쪽이면 말하지 않는다(Task 4 `db_cross_boundary`·`db_cross_cut_side`·`db_cross_cut_inside_is_silent`).
4. **넘나듦 글자가 붙어도 낱말 칸이 어긋나지 않음** — 「빨라짐 기준 안으로」·「= 비슷 기준 초과」·낱말 없이 「기준 초과」만 있는 칸을 갈라 읽고, 넘나듦 글자가 없는 B1의 줄은 그대로 일치해야 한다(Task 2 `db_cross_split`).
5. **한쪽만 기준이 있는 쌍의 1번 줄** — 「판정은 이전 기준 미설정, 이후 ● 적합입니다. 기준 2개를 모두 지켰습니다.」처럼 낱말을 나란히 적는 꼴이고, N은 이후 리포트의 판정 줄 수다(설정의 기준 수가 아니다)(Task 3 `line1_words_one_sided`).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/cases.rs` | `cmp_crit_case()`와 인쇄 판 26번째 시험 |
| `crates/verify/tests/print_suite_test.rs` | 인쇄 판 26개 목록, `cmp_crit`의 두 run 설정, 가르는 식 |
| `scripts/verify-print/src/words.mjs` | 판정 낱말·넘나듦 글자(옮겨 적은 것) |
| `scripts/verify-print/src/change.mjs` | `headline(rows, signal)` — 판정의 한 표 |
| `scripts/verify-print/src/compare.mjs` | `sameCriteria`·`verdictKind`·`verdictSignal`·`sharedLimit` |
| `scripts/verify-print/src/dom-compare.mjs` | 덤벨 줄의 `cross` |
| `scripts/verify-print/src/check-compare-head.mjs` | 머리의 판정 낱말, 종합 상자의 판정 줄과 결론, 요약 1번 줄 |
| `scripts/verify-print/src/check-compare-tables.mjs` | 덤벨 줄의 넘나듦 칸 |
| `scripts/verify-print/src/check.mjs` | 갈래 목록, `cmp_crit`의 기다린 갈래 |
| `scripts/verify-print/src/report.mjs` | 「확인된 것」 글에 판정 글자 |
| `scripts/verify-print/test/*.test.mjs`·`fixtures-compare.mjs` | 단위 테스트 |
| `docs/dev/measurement-verification.md` | §8 「비교 인쇄」에 조각 B2 |

## 함께 쓰는 형 (B1의 것에 더하는 칸)

```js
// DbTable의 줄에 더하는 칸
//   cross: string|null                             // 「기준 안으로」·「기준 초과」, 없으면 null. words는 그 글자를 뗀 나머지

// VerdictKind = "pass"|"fail"|"none"               // none = 기준 미설정
// Signal = "good"|"bad"|null                       // 기준이 같고 fail→pass면 good, pass→fail이면 bad
```

---

### Task 1: 검증 도구 — 비교 시험 `cmp_crit` (R27·R32의 Rust 몫)

**Files:**
- Modify: `crates/verify/src/cases.rs` (`cmp_over60_case` 뒤에 새 함수, `pub fn suite`의 `Suite::Print` 갈래)
- Test: `crates/verify/tests/print_suite_test.rs`

**Interfaces:**
- Produces: `pub fn cmp_crit_case() -> CaseSpec`. `--suite print`의 시험 26개(끝이 `cmp_crit`). 붙기 방식 `raw.json`에서 `cmp_crit`는 `compare: true`·`run_ids`(2개)를 싣는다(다른 비교 시험과 같은 길).

- [ ] **Step 1: 테스트를 먼저 고친다** — `print_suite_test.rs`에서
  - `print_suite_lists_25_cases` → `print_suite_lists_26_cases`, 목록 끝에 `"cmp_crit"`.
  - `print_compare_cases_match_full`: `cmps`를 「`compare.is_some()`이고 전체 판에 같은 id가 있는 시험」으로 거른다(길이 4 그대로). 인쇄 판의 `compare.is_some()` 시험 id 전체는 `["cmp_change","cmp_steps","cmp_setup","cmp_over60","cmp_crit"]`임을 따로 단언한다.
  - `print_cases_have_full_conditions`: `own`을 「전체 판에 같은 id가 있는 시험」으로 거르고(길이 23 그대로) `expect("전체 판에 같은 id")`는 남긴다. 전체 판에 없는 인쇄 판 시험 id가 꼭 `["crit_pass","crit_fail","cmp_crit"]`임을 단언한다.
  - 새 테스트 `cmp_crit_runs_share_criteria`:

```rust
#[test]
fn cmp_crit_runs_share_criteria() {
    let c = handicap_verify::cases::cmp_crit_case();
    assert_eq!(c.id, "cmp_crit");
    assert_eq!(c.title, "합격 기준을 건 쌍");
    assert_eq!(c.tolerance_id, None);
    assert_eq!(
        c.condition,
        "run 1: a 10ms → b 80ms(10건 중 1건 500) · run 2: a 10ms → b 20ms · 합격 기준 3개(95% 50ms · 평균 30ms · 오류율 1%) · VU 5 · 5초"
    );
    let runs = &c.compare.as_ref().expect("비교 시험").runs;
    assert_eq!(runs.len(), 2);
    let want = json!({
        "vus": 5, "duration_seconds": 5, "latency_basis": "body",
        "criteria": {"max_p95_ms": 50, "max_mean_ms": 30, "max_error_rate": 0.01}
    });
    for r in runs {
        assert_eq!(r.profile, want);
        assert_eq!(r.duration_secs, 5);
        assert_eq!(r.condition, c.condition);
        let steps: Vec<_> = r.structure.as_ref().unwrap().steps.iter().map(|d| (d.name, d.id)).collect();
        assert_eq!(
            steps,
            vec![("a", "01HX0000000000000000000011"), ("b", "01HX0000000000000000000012")]
        );
    }
    assert_eq!(c.profile, want); // 부모는 run 1의 것
    assert!(c.profile["criteria"].get("step_criteria").is_none()); // 스텝 기준을 걸면 덤벨의 기준 선이 사라진다(spec R27)
}
```

  - `full_and_short_lists_unchanged`에 `assert!(!ids(Suite::Full).iter().any(|i| *i == "cmp_crit"));`를 더한다.
- [ ] **Step 2: 돌려서 실패를 본다** — `cargo nextest run -p handicap-verify print_suite cmp_crit` → `cmp_crit_case`가 없어 컴파일 실패.
- [ ] **Step 3: `cmp_crit_case()`를 쓴다** — `cmp_change_case`와 같은 꼴(`compare_run`·`compare_parent`·`steps_structure(vec![def("a", STEP_A), def("b", STEP_B)])`·`Prep::None`). 못박을 값:
  - 프로필: `closed_loop(5, 5)`에 `"criteria": {"max_p95_ms": 50, "max_mean_ms": 30, "max_error_rate": 0.01}`를 넣은 것(두 run 같음), `secs` 5.
  - run 1의 응답: `a` → `plain(ms(10), 200)`, `b` → `plain(ms(80), if r.step_seq % 10 == 0 { 500 } else { 200 })`. run 2: `a` → `plain(ms(10), 200)`, `b` → `plain(ms(20), 200)`. 그 밖은 `not_found()`.
  - 조건 글·제목은 Step 1의 글자 그대로.
  - 값을 이렇게 고른 까닭(주석으로 적지 않는다 — 이 plan에만): 판정의 응답 시간은 통과한 요청으로 계산한다(ADR-0063, `grep -n 'failed_hdr\|passed' crates/controller/src/report.rs`). run 1은 통과한 요청의 95% ≥ 80ms(상한 50)·평균 ≥ (10 + 0.9 × 80) / 1.9 = 43.1ms(상한 30)·오류율 5%(상한 1%)로 셋 다 못 지키고, run 2는 95% 20ms대·평균 15ms대·오류율 0으로 셋 다 지킨다. 단계 `b`는 두 덤벨 표 모두에서 80ms대 → 20ms대라 상한을 넘나든다.
- [ ] **Step 4: 인쇄 판에 싣는다** — `Suite::Print` 갈래의 `v.extend(compares);` 뒤에 `v.push(cmp_crit_case());`. 갈래 위 주석에 「끝에 합격 기준을 건 비교 시험 하나」를 더한다.
- [ ] **Step 5: 통과를 본다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 6: 커밋** — `feat(verify): 인쇄 판에 합격 기준을 건 비교 시험 cmp_crit (verify-print B2)`.

---

### Task 2: 낱말·판정의 한 표·쌍의 기준·화면에서 넘나듦 글자 읽기 (R29의 식·R31의 읽기·R35)

**Files:**
- Modify: `scripts/verify-print/src/words.mjs`, `scripts/verify-print/src/change.mjs`, `scripts/verify-print/src/compare.mjs`, `scripts/verify-print/src/dom-compare.mjs`
- Modify: `scripts/verify-print/test/fixtures-compare.mjs` (`dbRow`에 `cross` 칸)
- Test: `scripts/verify-print/test/words.test.mjs`, `change.test.mjs`, `compare.test.mjs`, `dom-compare.test.mjs`

**Interfaces:**
- Consumes: `compare.mjs`의 `canonical`(지금 있는 것), `josa.mjs`의 `josa`.
- Produces:
  - `W`에 더하는 열쇠: `cmpVerdictChanged(before, after): string`, `cmpVerdictWords(before, after): string`, `cmpAllMet(n): string`, `cmpVerdictLine(before, after): string`, `cmpGlyphFail`(「✕」), `cmpGlyphPass`(「●」), `cmpDbCrossIn`(「기준 안으로」), `cmpDbCrossOver`(「기준 초과」).
  - `headline(rows, signal = null)` — 돌려주는 값의 꼴은 그대로(`{ answer, total, better, similar, worse }`).
  - `compare.mjs`: `verdictKind(side: Side): VerdictKind`, `sameCriteria(pair: Pair): boolean`, `verdictSignal(pair: Pair): Signal`, `sharedLimit(pair: Pair, metric: "p95"|"mean"): number|null`.
  - `DbTable` 줄의 `cross`(위 「함께 쓰는 형」).

- [ ] **Step 1: 테스트를 쓴다**
  - `words.test.mjs` — 대조 표에 새 열쇠를 같은 꼴로 더하고(`cmpVerdictSame` 옆: `verdictChanged`·`verdictWords`·`allMet`는 `lines`, `verdictLine`·`verdictFail`·`verdictPass`는 `headline`, `crossIn`·`crossOver`는 `db`), 글자 단언을 더한다:

```js
assert.equal(W.cmpVerdictChanged("✕ 부적합", "● 적합"), "판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다.");
assert.equal(W.cmpVerdictChanged("● 적합", "✕ 부적합"), "판정이 ● 적합 → ✕ 부적합으로 바뀌었습니다.");
assert.equal(W.cmpVerdictWords("기준 미설정", "● 적합"), "판정은 이전 기준 미설정, 이후 ● 적합입니다.");
assert.equal(W.cmpAllMet(3), "기준 3개를 모두 지켰습니다.");
assert.equal(W.cmpVerdictLine(W.cmpGlyphFail, W.cmpGlyphPass), "판정 ✕ → ●");
assert.equal(W.cmpDbCrossIn, "기준 안으로");
assert.equal(W.cmpDbCrossOver, "기준 초과");
```

  - `change.test.mjs` — `rep`·기존 도우미로:
    - `headline_signal_good_only`: 두 쪽 같은 리포트(모든 줄 비슷) + `signal "good"` → `{ answer: "improved", total: 5, better: 0, similar: 5, worse: 0 }`.
    - `headline_signal_bad_only`: 같은 쌍 + `"bad"` → `answer "worsened"`, 개수 그대로.
    - `headline_signal_makes_mixed`: `metric_rows_faster`의 쌍(좋아짐 ≥ 1 · 나빠짐 0) + `"bad"` → `answer "mixed"`, `worse 0`.
    - `headline_signal_null_unchanged`: `headline(rows)`와 `headline(rows, null)`이 같다.
  - `compare.test.mjs` — `side(id, over)`로 만든 쌍에 `reportRun.profile`·`report.verdict`를 넣어:
    - `verdict_kind`: `report.verdict` 없음 → `"none"`; `{ criteria: [{ passed: true }, { passed: true }] }` → `"pass"`; 하나가 `passed: false` → `"fail"`.
    - `same_criteria`: 두 `report.run.profile.criteria`가 `{ max_p95_ms: 30, max_error_rate: 0.01 }`와 열쇠 순서만 다른 `{ max_error_rate: 0.01, max_p95_ms: 30 }` → 참; 값 하나가 다름 → 거짓; 한쪽만 기준 있음 → 거짓; 둘 다 기준 없음 → 참; 한쪽 `report.run.profile`이 객체가 아님 → 거짓.
    - `verdict_signal`: 기준 같음 + fail → pass → `"good"`; pass → fail → `"bad"`; pass → pass·fail → fail → `null`; fail → pass인데 기준이 다름 → `null`; 한쪽이 `"none"` → `null`.
    - `shared_limit`: 두 쪽 `max_p95_ms: 30` → `sharedLimit(pair, "p95") === 30`, `sharedLimit(pair, "mean") === null`; 값이 다름(30·40) → `null`; 한쪽에만 있음 → `null`; 한쪽에 `step_criteria: [{ metric: "p95_ms", op: "max", threshold: 1, target: "a" }]` → `"p95"`는 `null`이고 `max_mean_ms`가 같으면 `"mean"`은 그 값; 기준 없음 → `null`.
  - `dom-compare.test.mjs`:
    - `db_cross_split`: 덤벨 줄 셋째 칸의 `divs`가 `["0.04초 → 0.02초 (−50%)", "빨라짐 기준 안으로"]` → `{ words: "빨라짐", cross: "기준 안으로" }`; `[…, "= 비슷 기준 초과"]` → `{ words: "= 비슷", cross: "기준 초과" }`; `[…, "기준 초과"]` → `{ words: "", cross: "기준 초과" }`; `[…, "느려짐"]` → `{ words: "느려짐", cross: null }`; `[…, ""]` → `{ words: "", cross: null }`.
- [ ] **Step 2: 돌려서 실패를 본다** — `just verify-print-test` → 새 테스트들이 FAIL(없는 열쇠·함수).
- [ ] **Step 3: `words.mjs`를 고친다** — Step 1의 열쇠를 줄 끝 주석(`// ko.ts: print.cmp.lines.verdictChanged` 꼴)과 함께 더한다. `cmpVerdictChanged`의 조사는 `josa(after, "으로/로")`.
- [ ] **Step 4: `change.mjs`의 `headline`을 고친다** — `signal`이 `"good"`이면 좋아짐 쪽, `"bad"`이면 나빠짐 쪽에 한 표를 더해 `answer`만 정한다. 돌려주는 개수에는 더하지 않는다(P5).
- [ ] **Step 5: `compare.mjs`에 네 함수를 더한다**
  - `verdictKind(side)`: `side.report.verdict`가 객체이면 `criteria`에 `passed === false`인 줄이 있으면 `"fail"`, 없으면 `"pass"`; 아니면 `"none"`.
  - 기준은 `sameConditions`와 같은 자리(`side.report.run.profile`)에서 읽는다 — 화면도 리포트의 `profile`을 읽는다(`grep -n 'safeParse(report.run.profile)' ui/src/print/compare/runModel.ts`).
  - `sameCriteria(pair)`: 두 `report.run.profile`이 객체이고 `canonical(profile.criteria ?? null)`이 같다.
  - `verdictSignal(pair)`: `sameCriteria`이고 (fail, pass)면 `"good"`, (pass, fail)이면 `"bad"`, 그 밖은 `null`.
  - `sharedLimit(pair, metric)`: 칸 이름은 `metric === "mean" ? "max_mean_ms" : "max_p95_ms"`, 스텝 기준의 지표 이름은 `"mean_ms"`/`"p95_ms"`. 두 쪽의 `report.run.profile?.criteria`에서 그 칸이 둘 다 `number`이고 같으며, 두 쪽 `step_criteria` 어디에도 그 지표 이름인 줄이 없으면 그 값, 아니면 `null`.
- [ ] **Step 6: `dom-compare.mjs`를 고친다**
  - `dumbbellOf`의 줄: 둘째 `div` 글자가 `W.cmpDbCrossIn`·`W.cmpDbCrossOver` 가운데 하나와 같으면 `words ""`·`cross` 그 글자, ` ` + 그 글자로 끝나면 그 앞이 `words`, 아니면 `cross null`.
  - `fixtures-compare.mjs`의 `dbRow(name, value, words, note = null, cross = null)`가 `cross`를 싣게 한다.
- [ ] **Step 7: 통과를 본다** — `just verify-print-test` 전부 PASS. `headline`의 기본값이 `null`이라 B1의 묶음 테스트는 그대로다. 덤벨 줄 객체를 통째로 견주는 B1 단언(`grep -n 'valueDivs: 2 }' scripts/verify-print/test/dom-compare.test.mjs`)에는 `cross: null`을 더한다.
- [ ] **Step 8: 커밋** — `feat(verify-print): 판정 낱말·판정의 한 표·덤벨의 넘나듦 글자 읽기 (verify-print B2)`.

---

### Task 3: 머리의 판정 낱말·종합 상자의 판정 줄·요약 1번 줄 (R28–R30)

**Files:**
- Modify: `scripts/verify-print/src/check-compare-head.mjs`, `scripts/verify-print/src/check.mjs`(`checkCmpHead`에 `seen`을 넘긴다)
- Modify: `scripts/verify-print/test/fixtures-compare.mjs` (`pairCrit`·`screenCrit`)
- Test: `scripts/verify-print/test/check-compare-head.test.mjs`

**Interfaces:**
- Consumes: Task 2의 `verdictKind`·`verdictSignal`·`headline(rows, signal)`·새 `W` 열쇠.
- Produces: `checkCmpHead(screen, pair, seen = new Set()): Bundle`(칸은 늘 4), `checkCmpBox`·`checkCmpLines`의 서명은 그대로. `seen`에 넣는 갈래 이름: 「비교: 머리 적합」·「비교: 머리 부적합」·「비교: 판정이 바뀐 상자」·「비교 문장: 판정이 바뀜」·「비교 문장: 판정 낱말 나란히」·「비교 문장: 기준 모두 지킴」.

- [ ] **Step 1: `fixtures-compare.mjs`에 손으로 적은 쌍과 화면을 더한다**
  - `CRIT = { max_p95_ms: 30, max_mean_ms: 30, max_error_rate: 0.01 }`.
  - `pairCrit()`: `pairSlow()`의 두 리포트를 시간만 뒤집은 것 — 이전(`BEFORE_ID`, `started_at 1000`)이 느린 쪽(요약 `count 500 · errors 25 · rps 50`, 응답 시간 40ms · 평균 27ms, 스텝 `a` 250건 15ms · `b` 250건 40ms `error_count 25` `status_counts { 200: 225, 500: 25 }`), 이후(`AFTER_ID`, `started_at 2000`)가 빠른 쪽(`count 1000 · errors 0 · rps 100`, 20ms · 평균 12ms, 스텝 `a` 500건 5ms · `b` 500건 20ms). 두 쪽 모두 `report.run.profile`이 `{ vus: 10, duration_seconds: 30, criteria: CRIT }`(쪽마다 따로 만든 객체). `report.verdict`: 이전 `{ passed: false, criteria: [{ metric: "p95_ms", passed: false }, { metric: "mean_ms", passed: true }, { metric: "error_rate", passed: false }] }`, 이후 `{ passed: true, criteria: [셋 다 passed: true] }`.
  - `screenCrit()`(표준판만, 손으로 적는다 — 요약판이 필요한 테스트는 `screenSlow("summary")`처럼 그 테스트 안에서 90%·최대 줄과 「한눈에 보기」 칸을 뺀다):
    - 머리: `{ role: "이전", shortId: SHORT_BEFORE, verdict: "✕ 부적합" }`, `{ role: "이후", shortId: SHORT_AFTER, verdict: "● 적합" }`.
    - 상자: `big "▼ 개선"`, 「주요 지표 5개 중」·「5개 좋아짐」·「0개 비슷」·「0개 나빠짐」, `verdictLine "판정 ✕ → ●"`, `ref false`.
    - 요약 문장: 「판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다. 기준 3개를 모두 지켰습니다.」, 「오류율 5.0% → 0.0% (100% 감소). '② b'의 500 서버 오류 25건이 0건이 되었습니다.」.
    - 핵심 지표 표: 오류율 「5.0%」 → 「0.0%」 「▼ 100% 감소」 좋아짐 / 99%·95%·90%·최대 「0.04초」 → 「0.02초」 「▼ 50% 단축」 좋아짐 / 평균 「0.03초」 → 「0.01초」 「▼ 56% 단축」 좋아짐((27 − 12) / 27 = 0.5556) / 처리량 「50건/초」 → 「100건/초」 「▲ 100% 증가」 좋아짐 / 전체 요청 수 「500」 → 「1,000」 「▲ 100% 증가」 늘어남.
    - 덤벨 표 둘(95%·평균 — 이 쌍의 스텝은 평균 = 95%): `dbRow("① a", "0.02초 → 5ms (−67%)", "빨라짐")`, `dbRow("② b", "0.04초 → 0.02초 (−50%)", "빨라짐", null, "기준 안으로")`.
    - 오류 표: 머리글 「오류율 · 500 · 변화」; `a` 줄 「0.0% → 0.0%」 「–」 「= 비슷」; `b` 줄 「10.0% → 0.0%」 「25 → 0」 「▼ 좋아짐」. `speed null`.
- [ ] **Step 2: 테스트를 쓴다** — B1의 세 테스트(P2)는 지우고 아래로 바꾼다.
  - 머리
    - `head_crit_matches`: `checkCmpHead(screenCrit(), pairCrit(), seen)` → `bad []`, `cells 4`, `seen`에 「비교: 머리 적합」·「비교: 머리 부적합」.
    - `head_crit_words_swapped`: 화면의 두 판정 낱말을 맞바꿈 → `bad` 2줄.
    - `head_crit_word_plain`: 화면 이후 낱말이 「기준 미설정」 → `bad` 1줄, `expected "● 적합"`.
    - `head_no_criteria_still_four_cells`: `pairSlow()`·`screenSlow()` → `cells 4`, `bad []`(B1과 같다).
  - 종합 상자
    - `box_verdict_line_good`: `pairCrit()`·`screenCrit()` → `bad []`, `seen`에 「비교: 판정이 바뀐 상자」.
    - `box_verdict_line_missing`: `screenCrit()`의 `verdictLine`을 `null`로 → `bad` 1줄 `{ where: "종합 상자 판정 줄", shown: "(없음)", expected: "판정 ✕ → ●" }`.
    - `box_verdict_line_reversed`: 화면이 「판정 ● → ✕」 → `bad` 1줄.
    - `box_verdict_line_on_unchanged_verdict`: `pairCrit()`의 이전 `report.verdict`도 셋 다 `passed: true`로, 화면 머리·1번 줄은 상관없이 상자만 본다 — `verdictLine "판정 ✕ → ●"`이면 `bad`에 판정 줄 1줄(`expected "(없음)"`).
    - `box_verdict_line_on_different_criteria`: `pairCrit()`의 이후 `report.run.profile.criteria.max_p95_ms`를 `40`으로 → 판정이 fail → pass여도 판정 줄은 없어야 한다(`verdictLine`이 있으면 불일치, `null`이면 그 칸 일치).
    - `box_verdict_line_bad`: `pairCrit()`의 두 쪽을 시간만 맞바꾼 쌍(이전이 빠른 쪽·적합, 이후가 느린 쪽·부적합) → 기대 「판정 ● → ✕」, 결론 「▲ 악화」.
    - `box_verdict_line_on_no_criteria_pair`는 그대로 둔다(B1 테스트 — 지금도 통과해야 한다).
    - `box_verdict_line_checked_on_non_simple_pair`: `pairCrit()`의 한쪽 `report.run.status_rule`을 1로(간단하지 않은 쌍) → 판정 줄은 여전히 맞대고(`verdictLine null`이면 불일치), 개수·결론은 맞대지 않는다.
  - 판정의 한 표만으로 정해지는 결론
    - `verdict_only_improved`: 두 리포트의 숫자가 같고(`pairSlow().before`의 리포트를 두 쪽에) 기준 `CRIT`·판정만 fail → pass인 쌍. 화면: `big "▼ 개선"`, 「주요 지표 5개 중」·「0개 좋아짐」·「5개 비슷」·「0개 나빠짐」, `verdictLine "판정 ✕ → ●"`, 요약 문장은 1번 줄 하나 → 상자·요약 문장 묶음 모두 `bad []`. 같은 화면에 2번 줄(「오류율 0.0% → 0.0% (±5% 이내).」)을 더하면 요약 문장 묶음이 불일치(「없어야 하는 줄」).
    - `verdict_only_big_word_wrong`: 위 화면의 `big`이 「= 비슷」 → 상자 불일치 1줄.
    - `verdict_bad_with_better_metrics_is_mixed`: `pairCrit()`의 숫자(지표는 모두 좋아짐)에 판정만 pass → fail → 기대 결론 「◆ 엇갈림」·「판정 ● → ✕」, 요약 문장은 1번·2번 줄만(3번 줄이 화면에 있으면 불일치).
  - 요약 1번 줄
    - `line1_changed`: `pairCrit()`·`screenCrit()` → 요약 문장 `bad []`, `seen`에 「비교 문장: 판정이 바뀜」·「비교 문장: 기준 모두 지킴」.
    - `line1_changed_wrong_count`: 화면이 「… 기준 2개를 모두 지켰습니다.」 → `bad` 1줄, `expected`가 「판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다. 기준 3개를 모두 지켰습니다.」.
    - `line1_all_met_missing`: 화면 1번 줄이 「판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다.」뿐 → `bad` 1줄.
    - `line1_same_pass`: 두 쪽 모두 적합(판정 줄 3개) → 기대 「판정은 두 측정 모두 ● 적합입니다. 기준 3개를 모두 지켰습니다.」.
    - `line1_same_fail`: 두 쪽 모두 부적합 → 「판정은 두 측정 모두 ✕ 부적합입니다.」(뒤 문장 없음).
    - `line1_to_fail`: 적합 → 부적합 → 「판정이 ● 적합 → ✕ 부적합으로 바뀌었습니다.」(뒤 문장 없음).
    - `line1_words_one_sided`: 이전은 기준·판정 없음, 이후는 기준 둘(`{ max_p95_ms: 30, max_error_rate: 0.01 }`)·판정 줄 둘 모두 통과 → 「판정은 이전 기준 미설정, 이후 ● 적합입니다. 기준 2개를 모두 지켰습니다.」, `seen`에 「비교 문장: 판정 낱말 나란히」. 화면이 「판정이 기준 미설정 → ● 적합으로 바뀌었습니다. …」이면 불일치.
    - `line1_missing_on_crit_pair`: 화면에 1번 줄이 없음 → `bad` 1줄.
    - `line1_kept_on_shortened_summary`: 요약판(`kind "summary"`, 「한눈에 보기」 칸 없음, 2번 줄 없음)에서도 1번 줄은 글자까지 맞댄다 — 글자가 다르면 불일치.
    - B1의 `lines_match`(기준 없는 쌍 — 「판정은 두 측정 모두 기준 미설정입니다.」)는 그대로 통과해야 한다.
- [ ] **Step 3: 돌려서 실패를 본다** — `node --test scripts/verify-print/test/check-compare-head.test.mjs`.
- [ ] **Step 4: `check-compare-head.mjs`를 고친다**
  - 낱말: `verdictKind(side)` → `"pass"`면 `W.verdictPass`, `"fail"`이면 `W.verdictFail`, `"none"`이면 `W.noCriteria`.
  - `checkCmpHead`: 두 쪽 모두 판정 낱말을 맞댄다(`noCriteria` 가름을 없앤다). 맞댄 낱말이 일치한 쪽의 종류로 「비교: 머리 적합」·「비교: 머리 부적합」을 `seen`에 넣는다.
  - `checkCmpBox`: 판정 줄의 기대 글자 = `verdictSignal(pair)`가 `"good"`이면 `W.cmpVerdictLine(W.cmpGlyphFail, W.cmpGlyphPass)`, `"bad"`이면 그 반대, `null`이면 「(없음)」. 간단한 쌍인지와 상관없이 늘 맞댄다(지금 자리 — `isSimplePair` 가름 앞). 일치하고 `null`이 아니면 「비교: 판정이 바뀐 상자」. 결론은 `headline(rowsOf(pair), verdictSignal(pair))`의 `answer`로.
  - `expectedLines`: `headline`을 같은 `signal`로 부른다(2·3번 줄의 있고 없음이 결론에 달려 있다 — Review Focus 2).
  - `checkCmpLines`의 1번 줄: `bothPlain` 가름을 없애고 늘 글자까지 맞댄다(1칸). 기대 글자 = P7의 세 꼴 + (이후가 `"pass"`이면 `SENTENCE_JOIN` + `W.cmpAllMet(이후 report.verdict.criteria.length)`). 일치했을 때 꼴에 따라 「비교 문장: 판정이 바뀜」·「비교 문장: 판정 낱말 나란히」, 뒤 문장이 있으면 「비교 문장: 기준 모두 지킴」.
  - 이제 쓰지 않는 `noCriteria`·`configuredCount` 불러오기·`HEAD_VERDICT`의 「줄 없음」 갈래는 지운다(`shapeOf`가 쓰는 `HEAD_VERDICT`는 남는다).
  - `check.mjs`의 `checkCompareScreen`이 `checkCmpHead(screen, pair, seen)`으로 부르게 한다.
- [ ] **Step 5: 통과를 본다** — `just verify-print-test` 전부 PASS.
- [ ] **Step 6: 커밋** — `feat(verify-print): 비교 화면의 판정 낱말·판정 줄·요약 1번 줄 (verify-print B2)`.

---

### Task 4: 덤벨 표의 기준 넘나듦·갈래·보고서 글 (R31·R32)

**Files:**
- Modify: `scripts/verify-print/src/check-compare-tables.mjs`, `scripts/verify-print/src/check.mjs`, `scripts/verify-print/src/report.mjs`
- Test: `scripts/verify-print/test/check-compare-tables.test.mjs`, `check.test.mjs`, `report.test.mjs`

**Interfaces:**
- Consumes: Task 2의 `sharedLimit`·`DbTable` 줄의 `cross`, Task 3의 `pairCrit`·`screenCrit`.
- Produces: `checkCmpDumbbell`의 서명은 그대로. 줄마다 맞대는 칸이 6 → 7(「기준 넘나듦」 한 칸). 갈래 이름 「비교: 기준 안으로」·「비교: 기준 초과」. `expectedBranches("cmp_crit")`.

- [ ] **Step 1: 테스트를 쓴다**
  - `check-compare-tables.test.mjs`
    - `db_cross_in_matches`: `checkCmpDumbbell(screenCrit(), pairCrit(), "p95", seen)`·`"mean"` 둘 다 `bad []`, `seen`에 「비교: 기준 안으로」.
    - `db_cross_missing`: `screenCrit()`의 `b` 줄 `cross`를 `null`로 → `bad` 1줄 `{ where: "b 기준 넘나듦", shown: "(없음)", expected: "기준 안으로" }`(화면의 기준 선 계산이 고장 나 글자가 사라진 경우 — spec R31).
    - `db_cross_wrong_word`: `b` 줄의 `cross`가 「기준 초과」 → `bad` 1줄, `expected "기준 안으로"`.
    - `db_cross_on_row_that_does_not_cross`: `a` 줄(15ms → 5ms, 상한 30)에 `cross "기준 안으로"` → `bad` 1줄, `expected "(없음)"`.
    - `db_cross_without_shared_limit`: `pairCrit()`의 이후 `report.run.profile.criteria.max_p95_ms`를 `40`으로 → `screenCrit()`의 95% 표(`b` 줄에 「기준 안으로」)는 불일치 1줄, `b` 줄 `cross`를 `null`로 한 화면은 `bad []`. 평균 표(`max_mean_ms`는 같다)는 그대로 일치.
    - `db_cross_with_step_criterion`: 한쪽 기준에 `step_criteria: [{ metric: "p95_ms", op: "max", threshold: 1, target: "a" }]` → 95% 표의 기대는 모든 줄 「(없음)」.
    - `db_cross_over`: `pairCrit()`를 시간만 맞바꾼 쌍(이전 빠름 → 이후 느림), 화면 `b` 줄 「0.02초 → 0.04초 (+100%)」·「느려짐」·`cross "기준 초과"` → `bad []`, `seen`에 「비교: 기준 초과」.
    - `db_cross_boundary`: 기준 `max_p95_ms: 20`, `b` 줄 40ms → 20ms(이후 = 상한) → 기대 「기준 안으로」. 기준 `max_p95_ms: 20`, 맞바꾼 쌍의 `b` 줄 20ms → 40ms(이전 = 상한) → 기대 「기준 초과」. 기준 `max_p95_ms: 40`, `b` 줄 40ms → 20ms(이전 = 상한 — 넘지 않았다) → 기대 「(없음)」.
    - `db_cross_cut_side`(95% 표, 기준 `max_p95_ms: 50000`): 이전 `stats.p95_us: 60_000_000`(60초 칸) · 이후 20ms → 이전 > 상한 · 이후 ≤ 상한 · 이후는 잘리지 않음 → 「기준 안으로」. 이전 20ms · 이후 `p95_us: 60_000_000` → 「기준 초과」(이전이 잘리지 않았다).
    - `db_cross_cut_inside_is_silent`(평균 표, 기준 `max_mean_ms: 30000` — 평균의 잘림은 값이 아니라 `stats.capped`다): 이전 평균 40,000ms(`capped false`) · 이후 평균 20,000ms(`capped true` — 상한 안쪽에 놓인 값이 잘렸다) → 「(없음)」. 이전 20,000ms(`capped true`) · 이후 40,000ms(`capped false`) → 「(없음)」.
    - `db_cross_missing_side`: 한쪽 값이 없는 줄(이전에만 있는 단계)에 `cross "기준 안으로"` → 불일치.
    - `db_rows_count_seven_cells`: `pairSlow()`·`screenSlow()`의 95% 표 묶음 칸 수 = 머리글 1 + 줄 2 × 7 + 줄 수 1 = **16**(B1은 14). B1 테스트 파일 머리의 `const ROW_CELLS = 6`을 7로 고치고(주석에 「기준 넘나듦」을 더한다) 「줄 하나(6)」 주석도 고친다(`grep -n 'ROW_CELLS\|줄 하나(6)' scripts/verify-print/test/check-compare-tables.test.mjs`).
  - `check.test.mjs`
    - `expected_branches_cmp_crit`: `expectedBranches("cmp_crit")` = `["비교: 머리 적합", "비교: 머리 부적합", "비교: 판정이 바뀐 상자", "비교 문장: 판정이 바뀜", "비교 문장: 기준 모두 지킴", "비교: 기준 안으로", "비교: 거꾸로 준 쌍"]`이고 모두 `BRANCHES`에 있다.
    - `branches_list_has_b2`: `BRANCHES`가 Task 3·4의 갈래 이름 여덟(위 일곱 가운데 앞 여섯 + 「비교 문장: 판정 낱말 나란히」·「비교: 기준 초과」)을 품는다.
    - `compare_screen_crit_all_match`: `checkCompareScreen({ screen: screenCrit(), pair: pairCrit(), kind: "standard", seen })` → 묶음 여덟 모두 `bad []`(속도 구간 표는 두 리포트에 `speed_bands`가 없어 「절이 없음」으로 일치).
  - `report.test.mjs`: 비교 인쇄의 「확인된 것」 문장을 통째로 못박은 B1 단언(`grep -n '비교 인쇄 화면(쌍마다' scripts/verify-print/test/report.test.mjs`)을 아래 Step 4의 새 글자로 바꾼다.
- [ ] **Step 2: 돌려서 실패를 본다.**
- [ ] **Step 3: `check-compare-tables.mjs`를 고친다** — `checkCmpDumbbell`에서 `limit = sharedLimit(pair, metric)`. 줄마다(값을 맞댄 뒤):
  - 기대 글자: `limit`이 `null`이거나 한쪽 값이 없으면 `null`. 아니면 이전 > 상한 · 이후 ≤ 상한이면 (이후가 60초 칸이면 `null`, 아니면 `W.cmpDbCrossIn`), 이전 ≤ 상한 · 이후 > 상한이면 (이전이 60초 칸이면 `null`, 아니면 `W.cmpDbCrossOver`), 그 밖은 `null`(P9). `dbExpected`가 `mb`·`ma`를 이미 계산하므로 그 함수가 `cross`를 함께 돌려주게 한다(`limit`을 인자로).
  - 줄마다 1칸: 화면 글자(`shown.cross`, 없으면 「(없음)」)를 기대 글자(없으면 「(없음)」)와 맞댄다(`where` = `<이름> 기준 넘나듦`). 넘나드는데 화면에 글자가 없는 것도 불일치다 — 눈금 끝·범례는 읽지 않는다(spec R31).
  - 일치한 넘나듦 글자는 「비교: 기준 안으로」·「비교: 기준 초과」로 `seen`에.
  - `DB_CELLS`를 7로(줄이 없을 때 세는 칸 수), 그 줄 끝 주석에 「기준 넘나듦」을 더한다.
- [ ] **Step 4: `check.mjs`·`report.mjs`를 고친다**
  - `BRANCHES`의 비교 갈래 뒤(「비교: 거꾸로 준 쌍」 앞)에 여덟 이름을 더한다: 「비교: 머리 적합」·「비교: 머리 부적합」·「비교: 판정이 바뀐 상자」·「비교 문장: 판정이 바뀜」·「비교 문장: 판정 낱말 나란히」·「비교 문장: 기준 모두 지킴」·「비교: 기준 안으로」·「비교: 기준 초과」.
  - `expectedBranches`에 `case "cmp_crit"`(Step 1의 일곱 — Task 5에서 실측으로 확정).
  - `report.mjs`의 `CONFIRMED`에서 비교 인쇄 문장(`grep -n '비교 인쇄 화면(쌍마다' scripts/verify-print/src/report.mjs`)의 「머리의 이전·이후 id」를 「머리의 이전·이후 id와 판정 낱말」로, 「종합 상자의 개수와 결론」을 「종합 상자의 개수·결론·판정이 바뀐 줄」로 고치고, 문장 끝에 「합격 기준이 같은 쌍에서는 단계별 응답 시간 표의 「기준 안으로」·「기준 초과」 글자도 두 run의 값과 상한으로 맞댄다.」를 더한다. `CANNOT`의 그림 줄(「덤벨의 점·화살표·눈금·기준 선」)은 그대로 둔다 — 기준 선의 자리와 범례의 상한 글자는 여전히 보지 않는다.
- [ ] **Step 5: 통과를 본다** — `just verify-print-test` 전부 PASS.
- [ ] **Step 6: 커밋** — `feat(verify-print): 덤벨 표의 기준 넘나듦·cmp_crit의 기다린 갈래 (verify-print B2)`.

---

### Task 5: 인쇄 판 실측·되돌려 확인·문서

**Files:**
- Modify: `scripts/verify-print/src/check.mjs`(`expectedBranches("cmp_crit")`를 실측대로)와 그 테스트
- Modify: `docs/dev/measurement-verification.md`(§8 「비교 인쇄(조각 B1)」 뒤에 「조각 B2」 절)
- Modify: `crates/verify/CLAUDE.md`(구현 중 배운 함정이 있으면 한 줄씩)

이 task는 **orchestrator가 직접** 한다(subagent가 10분짜리 실행을 여러 번 기다리다 끊긴다). 숫자(묶음 수·칸 수·걸린 시간)는 저작 때 알 수 없다 — 실행 결과에서 옮긴다. 미리 아는 것: 시험 26 · 비교 화면 27(= 24 + `cmp_crit`의 3: 쌍 × 두 판 + 거꾸로 준 쌍) · 새 묶음 20(표준판 2 × 8 + 요약판 1 × 4) → 묶음 576(= 556 + 20). 칸 수는 덤벨 줄마다 1칸이 늘어 B1의 4,019보다 커진다.

- [ ] **Step 1: 새 시험만 돌린다** — `just verify-print --only cmp_crit --out <스크래치>/b2-crit`. 종료 코드 0, 화면 3, 묶음 20 모두 일치, 기다린 갈래가 모두 밟혔는지. 측정 검증(비교 내보내기 맞대기) 줄도 모두 일치여야 한다 — **어긋나면 멈춰서** 그 줄을 보고한다(기준을 건 run의 비교 내보내기는 이 시험이 처음이다). 인쇄 묶음이 어긋나면: 검사기의 식이 틀렸으면 검사기를 고치고(테스트 먼저), 화면이 리포트와 다르면 고치지 말고 사용자에게 보고한다.
- [ ] **Step 2: 판정이 실제로 갈렸는지 잰다** — 워크트리의 컨트롤러를 따로 띄우고(B1 plan Task 7 Step 3의 4번과 같은 방법 — `./target/release/controller --db <스크래치>/crit.db …`, 포트는 `lsof`로 비었는지 읽고, 인자 이름은 `scripts/verify-print/src/spawn.mjs`의 `startController`를 따른다) `./target/release/handicap-verify --controller <주소> --suite print --only cmp_crit --out <스크래치>/crit`로 run 둘을 만든다. `raw.json`의 `run_ids` 둘마다 `/api/runs/<id>/report`를 받아 `verdict.criteria`의 줄 셋(`metric`·`actual`·`threshold`·`passed`)을 적는다. 통과 기준: run 1은 세 줄 모두 `passed false`, run 2는 세 줄 모두 `passed true`이고, 실측이 상한에서 이만큼 떨어져 있다 — 95%: run 1 ≥ 70ms · run 2 ≤ 35ms(상한 50), 평균: run 1 ≥ 40ms · run 2 ≤ 22ms(상한 30), 오류율: run 1 ≥ 0.03 · run 2 = 0(상한 0.01). 이 거리를 못 지키면 Task 1의 응답 지연·상한을 고쳐 다시 잰다(테스트 먼저). 이어서 `node scripts/verify-print/run.mjs --controller <주소> --pair <a>,<b>`가 두 화면 모두 일치·종료 코드 0인지 본다. 끝나면 `pgrep -f "target/release/controller --db <스크래치>/crit.db"`로 내 것만 내린다.
- [ ] **Step 3: 전체 인쇄 판을 한 번 돌린다** — `just verify-print --out <스크래치>/b2-run1`. 「인쇄 숫자: 576 / 576 묶음 일치」, run 하나의 화면 44개·비교 화면 27개, 앞 25개 시험의 묶음 수(556)가 그대로인지.
- [ ] **Step 4: 기다린 갈래를 확정한다** — `cmp_crit`에서 늘 밟히는 것만 남긴다. 「나오지 않은 갈래」 목록(「비교 문장: 판정 낱말 나란히」·「비교: 기준 초과」가 들 것이다)을 문서에 옮긴다.
- [ ] **Step 5: 되돌려 확인(US4 ④와 넘나듦 글자)** — B1 Task 7 Step 3과 같은 방법(고칠 파일을 스크래치에 복사 → 스크래치의 Python 스크립트로 한 줄 바꿈 → 끝나면 복사본으로 덮어 원복, `git checkout` 금지, 원복마다 `git status --porcelain ui/src`가 비었는지). `just verify-print`는 돌 때마다 UI를 다시 빌드한다.
  1. `ui/src/print/compare/components/HeadlineBox.tsx`의 `{headline.verdictChange && (`를 `{headline.verdictChange && headline.reference && (`로(형 좁히기를 남긴다 — `false &&`는 `tsc`가 막는다. `cmp_crit`는 참고용이 아니라 줄이 사라진다) → `just verify-print --only cmp_crit` → 「종합 상자」 불일치(판정 줄 「(없음)」)·종료 코드 1.
  2. `ui/src/print/compare/headline.ts`의 `L.allMet(a.after.box.evaluated)`를 `L.allMet(a.after.box.evaluated + 1)`로 → 「요약 문장」 불일치.
  3. `ui/src/print/compare/dumbbell.ts`의 `crossText = cutA ? null : t.crossIn`을 `crossText = cutA ? null : t.crossOver`로 → 「단계별 95% 응답 시간 표」·「단계별 평균 응답 시간 표」 불일치.
  4. `ui/src/print/compare/buildCompareDoc.ts`의 `verdictText: verdictWord(run.box)`를 `verdictText: verdictWord({ kind: "noCriteria" })`로(`verdictWord`를 계속 쓴다 — 안 쓰는 import는 `noUnusedLocals`가 막는다) → 「머리」 불일치.
  5. `ui/src/print/compare/dumbbell.ts`의 `bMax <= axisMaxMs`를 `bMax < 0`으로(기준 선과 넘나듦 글자가 함께 사라진다) → 덤벨 표 둘 다 불일치(`b 기준 넘나듦` — 화면 「(없음)」).
  바꿀 때마다 먼저 `pnpm build`(`ui/`에서)가 통과하는지 본다 — 빌드가 깨지면 불일치가 아니라 빌드 실패로 끝나 되돌려 확인이 되지 않는다.
  원복 뒤 `--only cmp_crit`가 다시 20 / 20 일치인지 본다.
- [ ] **Step 6: 다섯 번 돌린다** — 전체 인쇄 판. 인쇄 판정(묶음 수·칸 수)이 매번 같은지, `cmp_crit`의 판정이 매번 run 1 부적합 · run 2 적합인지, 측정 검증 줄, 걸린 시간. 노트북이 잠든 구간을 걸친 실행은 `pmset -g log`로 가려 다시 돌린다. 어긋나면 덮지 말고 멈춰 보고한다(PC 바쁨 표시와 함께 가끔 어긋나는 측정 줄도 사실대로 적는다).
- [ ] **Step 7: 프로세스·임시 폴더** — 끝난 뒤 `pgrep -f 'target/release/controller'`가 비고 임시 폴더가 없다.
- [ ] **Step 8: 보고서 모양** — `print-report.html`을 폭 718px·1,280px에서 열어 넘치는 요소(`scrollWidth > clientWidth`)가 0개인지 잰다(Playwright). `cmp_crit` 블록의 화면 덩어리 셋과, 되돌려 확인 3의 보고서(가장 긴 새 덧말 — 「기준 넘나듦」 줄)를 본다.
- [ ] **Step 9: 전체 판** — `just verify-measurement` 한 번, 줄 수 1194 그대로.
- [ ] **Step 10: 문서** — `docs/dev/measurement-verification.md` §8에 「비교 인쇄(조각 B2)」: `cmp_crit`의 조건, 새로 맞대는 것 넷(머리의 판정 낱말 · 종합 상자의 판정 줄과 결론의 한 표 · 요약 1번 줄 · 덤벨의 넘나듦 글자), 보지 않는 것(범례의 글자·기준 선의 자리, 기준이 「같다」를 화면과 다르게 볼 수 있는 경우 — 아래 「알고 넘기는 것」), 「맞대는 것」 표의 「머리」·「종합 상자」·「요약 문장」 줄(`grep -n '기준 없는 run은\|두 run 모두 합격 기준이 없으면' docs/dev/measurement-verification.md`)을 B2가 맞대는 대로 고쳐 적기, 실측(묶음 수·칸 수·화면 수·걸린 시간·기다린 갈래·나오지 않은 갈래). 숫자는 실행 결과에서 옮긴다. 「보지 않는 것」의 B1 글 가운데 B2가 이제 보는 것(판정 낱말·판정 줄)을 지운다.
- [ ] **Step 11: 검사기를 고쳤으면** `just verify-print-test`를 다시 돌려 전부 PASS를 본다.
- [ ] **Step 12: 커밋** — `docs(verify): 기준을 건 비교 인쇄 숫자 쓰는 법과 실측 (verify-print B2)`.

---

## 라이브 검증 (US-anchored — spec §5)

| US | 절차 | 통과 신호 |
|---|---|---|
| US2(B2 몫)·US1·US3·US5 | Task 5 Step 1·3·6 | 종료 코드 0, 「인쇄 숫자: 576 / 576 묶음 일치」, 비교 시험 블록 다섯·비교 화면 27개, `cmp_crit`의 화면 셋에서 「머리」(적합·부적합)·「종합 상자」(판정 ✕ → ●)·「요약 문장」(기준 3개를 모두 지켰습니다)·덤벨 표 둘(기준 안으로)이 일치, run 하나의 화면 44개 그대로 |
| US4 | Task 5 Step 5 | 다섯 모두 해당 묶음이 불일치·종료 코드 1, 원복 뒤 일치 |
| US5 | Task 5 Step 7·9 | 남은 프로세스 0, 전체 판 1194줄 |

## 알고 넘기는 것 (마무리 때 roadmap §B에 비용·해소법과 함께 옮긴다)

- **「기준이 같다」의 식이 화면과 다르다**(P6): 검사기는 설정 JSON을 열쇠 순서만 무시하고 견주고, 화면은 펼친 기준 표를 견준다. 스텝 기준·임의 백분위 기준의 **순서만** 다른 두 run, 값이 `null`인 칸과 없는 칸, `step_criteria: []`와 없는 칸은 화면이 「같다」, 검사기가 「다르다」로 보아 판정 줄에서 거짓 불일치가 난다(거짓 일치 쪽으로는 틀리지 않는다). 인쇄 판의 시험은 같은 설정을 두 번 쓰므로 생기지 않는다.
- **넘나드는데 글자가 없으면 늘 불일치**(spec R31, 사용자 결정 2026-12-10): 줄이 상한을 넘나들면 큰 쪽 값이 상한보다 크고 눈금 끝은 가장 큰 값 이상이라 화면은 늘 글자를 그린다. 다만 눈금 계산에는 1e-9의 반올림 여유가 있어(`grep -n 'Math.ceil(m / step - 1e-9)' ui/src/print/chartModel.ts`) 눈금 끝이 가장 큰 값보다 그만큼 작을 수 있다 — 상한이 그 틈에 놓이면 거짓 불일치가 난다(µs 정수에서 온 값과 정수 ms 상한에서는 생기지 않는다).
- 덤벨 범례의 글자(「기준 50ms」 포함)와 기준 선의 자리는 맞대지 않는다(spec R15 「눈금·그림·범례는 읽지 않는다」·§4의 그림).

## 하지 않는 것

- spec §4의 항목 전부.
- 스텝 기준을 건 비교, 판정이 「평가 불가」·「판정 안 함」인 run이 낀 비교(검사기의 범위 밖 — 화면을 열지 않는다).
- 전체 판·짧은 판에 `cmp_crit`를 넣기(spec R27 — 인쇄 판에만).
