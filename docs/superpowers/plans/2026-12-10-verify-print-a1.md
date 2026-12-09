# 인쇄 숫자 맞대기 조각 A1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `just verify-print` 한 번으로 컨트롤러를 UI와 함께 띄우고, 검증 도구의 「인쇄 판」으로 run을 만들고, 기준 없는 run의 인쇄 화면(표준판·요약판 × 기준)에 찍힌 숫자를 리포트 JSON과 글자까지 맞댄 보고서를 낸다.

**Architecture:** 검증 도구(Rust)에 세 번째 묶음 `Suite::Print`를 더한다. 검사기는 `scripts/verify-print/`의 Node ESM 프로그램이다 — 브라우저에서 화면의 날것을 떠 오는 부분(`extract.mjs`)과, 날것에서 표를 만들고(`dom.mjs`) 리포트 JSON과 맞대는 순수 부분(`format.mjs`·`steps.mjs`·`check*.mjs`)을 나눈다. 순수 부분은 단위 테스트하고 브라우저 안에서 도는 부분만 라이브로 본다.

**Tech Stack:** Rust(`crates/verify`), Node ≥ 20 ESM(빌드 없음), `playwright` 1.65.2, `yaml` 2.9.1, pnpm, `node --test`, just.

**Spec:** `docs/superpowers/specs/2026-12-10-verify-print-design.md` — 이 plan은 §3.0의 **A1**만 한다(R1–R10, R12–R21, R27–R30, R32–R42). A2(R11, R22–R26, R31, R19의 기준 꼴)는 다음 plan.

REVIEW-GATE: APPROVED

## Global Constraints

- 검사기는 `ui/src`의 어떤 파일도 불러 쓰지 않는다(§2 가). 낱말 글자는 `ui/src/i18n/ko.ts`에서 **읽어 옮겨 적고**, 식은 spec §3.4대로 따로 쓴다.
- 검사기의 의존성은 `playwright` 1.65.2와 `yaml` 2.9.1 둘뿐이고 버전을 정확히 못박는다(`^` 없음). 잠금 파일 `scripts/verify-print/pnpm-lock.yaml`을 커밋한다.
- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다(`crates/verify/CLAUDE.md`).
- 전체 판·짧은 판의 시험 목록·허용 폭·보고서 글자는 바뀌지 않는다(R10). 바뀌는 글자는 R37의 덧붙임뿐이다.
- 보고서·`print-raw.json`에 호스트 이름·사용자 이름·IP·포트·경로를 싣지 않는다. 터미널에는 보고서 경로(상대 경로나 `--out`에 준 글자 그대로) 말고는 싣지 않는다(R32·R34). 대상에서 온 글자(화면 글자·단계 이름·리포트에서 만든 기대 글자 — `Bundle.bad`의 `where`·`shown`·`expected` 모두)는 64자까지, HTML 이스케이프. 어긋난 칸의 덧말은 묶음마다 20개 + 「보이지 않은 나머지 N칸」.
- 컨트롤러 주소는 `127.0.0.1`만. 브라우저는 루프백이 아닌 요청을 막는다(R6). 검사기의 `fetch`는 `redirect: "error"`로 부르고, 응답 본문은 64 MiB까지만 읽으며, 리포트의 `steps`·`setup.steps`가 10,000줄을 넘으면 그 run은 「run을 읽지 못함」이다(검증 도구의 `MAX_BODY`·`MAX_REPORT_STEPS`와 같은 뜻).
- 종료 코드: 0 = 모두 일치·맞댄 칸 ≥ 1 / 1 = 불일치 / 2 = 사용법·띄우기·검증 도구 실패 / 130 = Ctrl-C (R7).
- 인쇄 화면 코드(`ui/src`)는 고치지 않는다(§2 마).
- 커밋: `git commit -F <파일>`, 파이프 금지, `--no-verify` 금지. cargo 영향 커밋은 수 분 걸린다(단일 foreground 호출, 600000ms).
- 한글 글은 리포의 문체(「~다」 평서, 풀어 쓴 낱말)를 따른다.

## Review Focus

1. **리포트가 준 배열이 화면과 어긋난 길이일 때** — 스텝이 화면에만 있거나 리포트에만 있을 때 조용히 건너뛰지 않고 불일치를 낸다(Task 4 `rows_missing_and_extra`).
2. **쪽 경계에서 나뉜 표** — 조각들을 순서대로 이어 한 표로 읽고(Task 7 `joins_continued_fragments`), 조각 하나가 빠지면 줄 수가 모자라 불일치가 난다(Task 4 `fragment_missing`). 실제 실행에서 이어진 표가 한 번도 안 나오면 「나오지 않은 갈래」에 적힌다.
3. **화면에서 읽은 글자에 HTML·아주 긴 글자가 들었을 때** — 보고서에 그대로 실리지 않는다(Task 5 `escapes_and_clips`).
4. **띄운 컨트롤러가 준비 전에 죽거나 포트가 이미 쓰이고 있을 때** — 다시 고르고, 끝내 못 띄우면 종료 코드 2이며 남은 프로세스가 없다(Task 6 `child_exits_early`, `cleanup_on_error`). Ctrl-C 뒤에는 다시 띄우지 않는다(Task 6 `no respawn after a signal`).
5. **맞댄 칸이 0개인데 불일치도 0개일 때** — 「일치」가 아니라 실패다(Task 5 `zero_cells_is_not_pass`).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/cases.rs` | `Suite::Print`, `suite()`의 인쇄 판 갈래 |
| `crates/verify/src/{main,tolerance,report}.rs` | 묶음을 가르는 자리 채우기, R37 글자 |
| `crates/verify/tests/print_suite_test.rs` | 인쇄 판 목록·다른 판 불변 테스트 |
| `scripts/verify-print/package.json`·`pnpm-lock.yaml` | 의존성 |
| `scripts/verify-print/src/words.mjs` | 낱말 글자(옮겨 적은 것) |
| `scripts/verify-print/src/format.mjs` | 글자 규칙 R27–R30 |
| `scripts/verify-print/src/steps.mjs` | 시나리오 YAML → 단계 목록, 화면 줄 ↔ 리포트 스텝 짝 |
| `scripts/verify-print/src/check-head.mjs` | 머리·다른 기준 줄·지표 칸·판정 상자 묶음(R12–R15) |
| `scripts/verify-print/src/check-tables.mjs` | 표 묶음(R16–R19), 요약판(R20) |
| `scripts/verify-print/src/check.mjs` | `checkScreen`(묶음 모으기), 갈래 세기(R21·R36), 범위 밖 run 판정(R4) |
| `scripts/verify-print/src/report.mjs` | `print-report.html`·`print-raw.json`·터미널 줄(R32–R35) |
| `scripts/verify-print/src/spawn.mjs` | 컨트롤러·검증 도구 띄우기와 내리기(R2·R3) |
| `scripts/verify-print/src/dom.mjs` | 화면의 날것(`RawScreen`) → `Screen`: 조각 잇기·잎 머리글·작은 글자 떼기(순수) |
| `scripts/verify-print/src/extract.mjs` | 브라우저에서 화면의 날것을 떠 온다(R5·R6) |
| `scripts/verify-print/src/cli.mjs`·`run.mjs` | 인자·흐름·종료 코드(R4·R7–R9) |
| `scripts/verify-print/test/*.test.mjs` | 단위 테스트 |
| `justfile`, `.gitignore` | `verify-print`·`verify-print-test`, 가릴 폴더 |
| `docs/dev/measurement-verification.md` | 「인쇄 숫자」 절 |

## 함께 쓰는 형 (모든 task가 이 이름을 쓴다)

```js
/** 화면에서 읽은 것. 글자는 norm()을 거친 것. 없는 자리는 null. */
// Screen = {
//   ident: string|null,                 // 「측정 식별」 값, 예 "#D5C52E"
//   basisOther: string|null,            // 머리의 다른 기준 줄 값 글자
//   vbox: { big: string, sub: string }|null,
//   kpis: Array<{ label: string, value: string, unit: string, explain: string, target: string }>,
//   steps: Table|null, stats: Table|null, speed: Table|null, setup: Table|null,
//   foldNotes: string[],                // 단계별 결과 표 아래 「※ …」 각주 줄
//   remainder: string|null,             // 요약판 「나머지 N개 단계…」 줄
//   setupLead: string|null, setupKinds: string|null,
// }
// Table = { headers: string[], rows: Array<{ name: string, cells: string[], smalls: string[][] }>, fragments: number }
//   smalls: cells와 같은 길이. 칸마다 그 칸 안 작은 글자(<small>)들. cells의 글자에는 작은 글자가 들어 있지 않다.
//   headers: 이름 칸을 뺀 잎 머리글의 라벨 글자(작은 글자 제외), cells와 같은 길이.
//   rows: 이어진 조각을 순서대로 이은 것. name은 줄 머리의 이름 글자(번호 + 이름).
//   fragments: 이 표를 이룬 조각 수(1이면 나뉘지 않음).

/** 맞댄 결과 한 줄. */
// Bundle = { name: string, cells: number, bad: Array<{ where: string, shown: string, expected: string }> }
// 묶음의 판정 = bad.length === 0 && cells >= 1.  줄이 없음·절이 없음 같은 구조 불일치도 bad 한 줄로 적는다.
// `seen` = 갈래 이름을 넣는 Set<string>. 시험(run)마다 하나를 만들어 그 run의 모든 화면이 함께 쓴다(R21은 시험마다 본다).
// 「나오지 않은 갈래」(R36)는 모든 run의 seen을 합친 것으로 낸다.

/** 화면 하나의 결과. */
// ScreenResult = { kind: "standard"|"summary", basis: "steady"|"whole"|null,
//                  bundles: Bundle[], opened: boolean }
/** run 하나의 결과. note는 「run 없음」·「run을 읽지 못함」·「이 검사의 범위 밖」 가운데 하나이거나 null. */
// RunResult = { caseId: string|null, runId: string|null, note: string|null, screens: ScreenResult[] }
```

---

### Task 1: 검증 도구 — 묶음 「인쇄 판」

**Files:**
- Modify: `crates/verify/src/cases.rs`(`enum Suite`, `pub fn suite`), `crates/verify/src/main.rs`(`SuiteArg`), `crates/verify/src/tolerance.rs`(`default_edge_margin_ms`, `Tolerances::for_os`), `crates/verify/src/report.rs`(`suite_title`, `confirmed_text`, 표준편차 풀이, `raw_json`의 묶음 이름, 「인쇄 숫자」 글 네 곳)
- Test: `crates/verify/tests/print_suite_test.rs`(새 파일)

**Interfaces:**
- Produces: CLI `handicap-verify --suite print`. `raw.json`의 `"suite": "print"`. 시험 id 순서 = `fixed, mixed, errors, slow_body, arrival, submilli, timeout, conn_close, steps, loop, loop_while, branch, parallel, setup, spread, steady, over60, redirect, fanout_rate`(19개).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/print_suite_test.rs`

```rust
use handicap_verify::cases::{suite, Suite};
use handicap_verify::tolerance::{default_edge_margin_ms, Tolerances};

fn ids(kind: Suite) -> Vec<&'static str> {
    suite(kind).iter().map(|c| c.id).collect()
}

#[test]
fn print_suite_is_full_single_runs_without_fanout_vu() {
    assert_eq!(
        ids(Suite::Print),
        vec![
            "fixed", "mixed", "errors", "slow_body", "arrival", "submilli", "timeout",
            "conn_close", "steps", "loop", "loop_while", "branch", "parallel", "setup",
            "spread", "steady", "over60", "redirect", "fanout_rate",
        ]
    );
}

#[test]
fn print_cases_have_full_conditions() {
    let full = suite(Suite::Full);
    for p in suite(Suite::Print) {
        let f = full.iter().find(|c| c.id == p.id).expect("전체 판에 같은 id");
        assert_eq!(p.condition, f.condition, "{}", p.id); // 조건 글자(지연·VU·길이)가 같다
        assert_eq!(p.profile, f.profile, "{}", p.id);
        assert_eq!(p.duration_secs, f.duration_secs, "{}", p.id);
    }
}

#[test]
fn full_and_short_lists_unchanged() {
    assert_eq!(ids(Suite::Full).len(), 24);
    assert_eq!(
        ids(Suite::Short),
        vec!["fixed", "errors", "timeout", "steps", "steady", "cmp_change", "fanout_vu"]
    );
}

#[test]
fn print_uses_full_tolerances() {
    assert_eq!(default_edge_margin_ms(Suite::Print), default_edge_margin_ms(Suite::Full));
    let p = format!("{:?}", Tolerances::for_os("macos", Suite::Print));
    let f = format!("{:?}", Tolerances::for_os("macos", Suite::Full));
    assert_eq!(p, f);
}
```

(`CaseSpec`의 칸 `condition`·`profile`·`duration_secs`, `Tolerances`의 `Debug` — 2026-12-10 `grep -n 'pub struct CaseSpec' -A16 crates/verify/src/cases.rs`, `grep -n derive -A2 crates/verify/src/tolerance.rs`.)

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo test -p handicap-verify --test print_suite_test`
Expected: 컴파일 실패 — `no variant named Print`.

- [ ] **Step 3: 구현한다**
  - `cases.rs`: `enum Suite`에 `Print`. `suite()`의 지금 본문 가운데 전체 판을 만드는 부분을 `fn full_cases() -> Vec<CaseSpec>`로 옮기고, `suite`는 `match kind { Short => …, Full => full_cases(), Print => full_cases().into_iter().filter(|c| c.compare.is_none() && !matches!(c.prep, Prep::CapacityVus(_))).collect() }`. `if kind == Suite::Short`를 남기지 않는다(새 묶음이 조용히 전체 판이 되지 않게 `match`로).
  - `main.rs`: `SuiteArg::Print` → `Suite::Print`.
  - `tolerance.rs`: `default_edge_margin_ms`에 `Print` → 10(전체 판과 같은 갈래), `for_os`에 `Print => Table::Full`.
  - `report.rs`: `suite_title` → `"인쇄 판"`; `confirmed_text`의 두 `Suite::Full` 갈래를 `Suite::Full | Suite::Print`로; 표준편차 풀이도 전체 판의 글; `raw_json` → `"print"`. `r.suite == Suite::Short`로 가르는 두 곳은 그대로 둔다.
  - `report.rs`의 「인쇄 숫자」가 든 글 네 곳(`grep -n '인쇄 숫자' crates/verify/src/report.rs`)(`report.rs`의 네 줄 — 2026-12-10 기준 1017·1020·1022·1024)에서 낱말 「인쇄 숫자」 바로 뒤에 `(run 하나의 인쇄는 just verify-print가 따로 본다)`를 붙인다 — 예: `CSV·XLSX·인쇄 숫자(run 하나의 인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치`. 이 글자를 단언하는 기존 테스트(`grep -rn '인쇄 숫자' crates/verify/tests crates/controller/tests` — `report_test.rs`의 여덟 줄, 그 가운데 `!with.contains(…)` 부정 단언[3300줄]도 새 글자로 고쳐야 공허해지지 않는다)를 같은 글자로 고친다. `server.rs`는 고칠 것이 없다(213줄은 `default_edge_margin_ms(Suite::Full)`을 곧바로 부른다).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo test -p handicap-verify`
Expected: 모두 통과. 그리고 `VERIFY_SAMPLE_OUT=<스크래치 폴더> cargo test -p handicap-verify --test report_test -- --ignored`도 통과(`crates/verify/CLAUDE.md` — 게이트가 돌리지 않는 표본 테스트).

- [ ] **Step 5: 되돌려 확인** — `suite()`의 `Print` 갈래를 `full_cases()`로만 바꿔 `print_suite_is_full_single_runs_without_fanout_vu`가 실패하는지 보고 되돌린다.

- [ ] **Step 6: 커밋** — `feat(verify): 묶음 「인쇄 판」을 더한다 (verify-print A1)`

---

### Task 2: 검사기 뼈대와 글자 규칙

**Files:**
- Create: `scripts/verify-print/package.json`, `scripts/verify-print/pnpm-lock.yaml`, `scripts/verify-print/src/words.mjs`, `scripts/verify-print/src/format.mjs`, `scripts/verify-print/test/format.test.mjs`
- Modify: `justfile`(`verify-print-test`), `.gitignore`

**Interfaces:**
- Produces (`format.mjs`):
  - `norm(text: string): string` — 공백 묶음(U+00A0 포함)을 한 칸으로, 앞뒤 공백 제거(R30).
  - `fmtCount(n: number): string` — 천 단위 쉼표 정수(R27).
  - `fmtPct(fraction: number): string` — R28.
  - `fmtRpsNumber(n: number): string` — 소수 첫째 자리까지(뒤 0 없음), 천 단위 쉼표, **단위 없음**.
  - `fmtMs(ms: number): string` — spec F11의 계단.
  - `fmtMeanMs(ms: number, capped: boolean): string` — `capped && ms < 60000`이면 `fmtMs` 뒤에 「이상」 꼴(R29).
  - `statCell(us: number, round: "floor"|"round"): string` — F12.
  - `setupMs(v: number|null): string` — F13.
  - `otherBasisRps(n)`, `otherBasisP95(ms)`, `otherBasisPct(fraction)` — F15(처리량 `toFixed(1)`, `<정수> ms`, 0보다 크고 0.05% 미만이면 `<0.1%`·그 밖은 소수 첫째 자리 반올림).
- Produces (`words.mjs`): `export const W = { dash /* "–" U+2013: ko.ts print.fmt.noTarget */, speedDash /* "—" U+2014: ko.ts print.speed.dash */, msUnderOne, capSec, pctUnderTenth, orMore(text), msUnit(n), secUnit(text), statCapped, statUs(n), rpsUnit, … }` — 값은 `ui/src/i18n/ko.ts`의 `print.fmt`·`print.stats`·`report.stats.capped`에서 옮겨 적는다. 각 줄 옆에 `// ko.ts: print.fmt.msUnderOne`처럼 출처를 적는다.

- [ ] **Step 1: 뼈대를 만든다**
  - `package.json`: `{"name":"handicap-verify-print","private":true,"type":"module","engines":{"node":">=20"},"scripts":{"test":"node --test test/*.test.mjs"},"dependencies":{"playwright":"1.65.2","yaml":"2.9.1"}}`
  - `cd scripts/verify-print && pnpm install`로 `pnpm-lock.yaml`을 만든다.
  - `.gitignore`에 `scripts/verify-print/node_modules/`와 `verify-print-report/` 두 줄.
  - `justfile`에: `verify-print-test:` → `cd scripts/verify-print && pnpm install --frozen-lockfile && node --test test/*.test.mjs` (폴더 꼴 `node --test test/`는 Node 21 이상에서 실패하고 — 이 PC는 v25.8.1 — 인자 없는 꼴은 `test/fixtures.mjs`·`test/fake-controller.mjs`까지 테스트로 돌린다. 테스트 파일 이름은 모두 `*.test.mjs`)

- [ ] **Step 2: 실패하는 테스트를 쓴다** — `test/format.test.mjs`. 낱말은 `W`에서 가져온다(글자를 테스트에 다시 적지 않는다 — 다만 Step 5의 낱말 대조 테스트가 따로 지킨다).

```js
import test from "node:test";
import assert from "node:assert/strict";
import { W } from "../src/words.mjs";
import * as f from "../src/format.mjs";

test("norm folds whitespace incl. NBSP", () => {
  assert.equal(f.norm("  ≥ 60,000 \n x "), "≥ 60,000 x");
});
test("fmtCount", () => {
  assert.equal(f.fmtCount(0), "0");
  assert.equal(f.fmtCount(1234567), "1,234,567");
});
test("fmtPct boundaries", () => {
  assert.equal(f.fmtPct(0), "0.0%");
  assert.equal(f.fmtPct(0.0009), W.pctUnderTenth);
  assert.equal(f.fmtPct(0.001), "0.1%");
  assert.equal(f.fmtPct(0.0333), "3.3%");
  assert.equal(f.fmtPct(1), "100.0%");
});
test("fmtRpsNumber", () => {
  assert.equal(f.fmtRpsNumber(207.30503), "207.3");
  assert.equal(f.fmtRpsNumber(200), "200");
  assert.equal(f.fmtRpsNumber(12345.67), "12,345.7");
});
test("fmtMs ladder (spec F11)", () => {
  const cases = [
    [0.4, W.msUnderOne], [0.5, W.msUnderOne], [0.99, W.msUnderOne],
    [1, W.msUnit(1)], [9.4, W.msUnit(9)],
    [9.5, W.secUnit("0.01")], [9.99, W.secUnit("0.01")], [10, W.secUnit("0.01")],
    [24, W.secUnit("0.02")], [994, W.secUnit("0.99")],
    [995, W.secUnit("1.0")], [999.9, W.secUnit("1.0")], [1000, W.secUnit("1.0")],
    [59949, W.secUnit("59.9")], [59950, W.secUnit("59.9")], [59999, W.secUnit("59.9")],
    [60000, W.capSec], [75000, W.capSec],
  ];
  for (const [ms, want] of cases) assert.equal(f.fmtMs(ms), want, `ms=${ms}`);
});
test("fmtMeanMs adds 이상 only when capped and below 60s", () => {
  assert.equal(f.fmtMeanMs(30, true), W.orMore(f.fmtMs(30)));
  assert.equal(f.fmtMeanMs(30, false), f.fmtMs(30));
  assert.equal(f.fmtMeanMs(60000, true), W.capSec);
});
test("statCell (spec F12)", () => {
  assert.equal(f.statCell(999, "floor"), W.statUs(999));
  assert.equal(f.statCell(1000, "floor"), "1");
  assert.equal(f.statCell(1999, "floor"), "1");
  assert.equal(f.statCell(1500, "round"), "2");
  assert.equal(f.statCell(1234567, "floor"), "1,234");
  assert.equal(f.statCell(60_000_000, "floor"), W.statCapped);
});
test("setupMs (spec F13)", () => {
  assert.equal(f.setupMs(null), W.dash);
  assert.equal(f.setupMs(1234), "1,234");
  assert.equal(f.setupMs(60000), W.statCapped);
});
test("other-basis line pieces (spec F15)", () => {
  assert.equal(f.otherBasisRps(182.1647), "182.2");
  assert.equal(f.otherBasisRps(200), "200.0");
  assert.equal(f.otherBasisP95(45), "45 ms");
  assert.equal(f.otherBasisPct(0), "0.0%");
  assert.equal(f.otherBasisPct(0.0004), "<0.1%");
  assert.equal(f.otherBasisPct(0.0007), "0.1%");
  assert.equal(f.otherBasisPct(0.33393994540491356), "33.4%");
});
```

`W`의 함수 꼴(`msUnit`·`secUnit`·`orMore`·`statUs`)은 `ko.ts`의 실제 글자 모양에 맞춘다 — 9.4ms가 `W.msUnit(9)`로, 0.01초가 `W.secUnit("0.01")`로 나오게.

- [ ] **Step 3: 실패를 확인한다** — Run: `just verify-print-test` → `Cannot find module '../src/format.mjs'`.

- [ ] **Step 4: `words.mjs`·`format.mjs`를 구현한다.** 식은 spec F11–F13·F15와 R27–R29대로 **따로** 쓴다. `ui/src/print/format.ts`를 불러 쓰거나 본문을 옮겨 붙이지 않는다. 반올림은 `Math.round`·`Math.floor`·`toFixed`·`toLocaleString("en-US")`만 쓴다.

- [ ] **Step 5: 낱말 대조 테스트를 더한다** — `test/words.test.mjs`: `ui/src/i18n/ko.ts`를 **글자로** 읽어(`readFileSync`) `W`의 값 글자마다 그 파일에 그 글자가 들어 있는지 본다(함수 꼴은 고정 조각으로 — 예 `W.msUnderOne`, `W.capSec`, `W.pctUnderTenth`, `W.statCapped`). UI의 낱말이 바뀌면 여기서 먼저 깨진다.

- [ ] **Step 6: 통과를 확인한다** — Run: `just verify-print-test` → 모두 통과.

- [ ] **Step 7: 되돌려 확인** — `fmtMs`의 9.5–10ms 갈래를 지워 `fmtMs ladder`가, `statCell`의 내림을 반올림으로 바꿔 `statCell`이 실패하는지 각각 보고 되돌린다.

- [ ] **Step 8: 커밋** — `feat(verify-print): 검사기 뼈대와 글자 규칙 (verify-print A1)`

---

### Task 3: 단계 짝짓기와 첫 쪽 묶음

**Files:**
- Create: `scripts/verify-print/src/steps.mjs`, `scripts/verify-print/src/check-head.mjs`, `scripts/verify-print/test/steps.test.mjs`, `scripts/verify-print/test/check-head.test.mjs`, `scripts/verify-print/test/fixtures.mjs`

**Interfaces:**
- Consumes: `format.mjs`, `words.mjs`(Task 2).
- Produces (`steps.mjs`):
  - `scenarioSteps(yamlText: string): { main: StepRef[], setup: StepRef[] }`, `StepRef = { id: string, name: string }` — 요청을 보내는 단계만(반복·분기·동시 분기 안의 것 포함), 시나리오에 적힌 순서로. 이름이 비면 `name = id`. YAML을 읽지 못하면 `{ main: [], setup: [] }`.
  - `pairRows(rows: Array<{name: string}>, refs: StepRef[], reportIds: string[]): { pairs: Array<{ row: number, id: string }>, unpaired: number[] }` — 화면 줄의 이름(앞의 번호 글자를 뗀 것 — 본 단계 표는 동그라미 숫자 꼴, 준비 스텝 표는 `1 ` 같은 그냥 숫자와 공백, 속도 구간 표는 그 앞에 `✕ `가 더 붙을 수 있다)과 단계 이름이 같은 것을 짝짓는다. 같은 이름이 둘이면 순서대로. `reportIds`에는 있는데 `refs`에 없는 id는 이름 = id로 `refs` 뒤에 붙인 것으로 본다.
- Produces (`format.mjs`에 더한다): `hasSample(sample: string, c: { count: number, errors: number, notSent: number }): boolean` — `passed`면 `count − errors > 0`, `failed`면 `errors − notSent > 0`, 그 밖은 `count − notSent > 0`. Task 4가 이것을 쓴다.
- Produces (`check-head.mjs`):
  - `checkIdent(screen, runId): Bundle` — 이름 「측정 식별」(R12).
  - `checkBasisOther(screen, report, seen): Bundle` — 이름 「다른 기준 줄」(R13). 95% 응답 자리가 「—」여야 하는 조건 = `sample.selected`(없으면 `all`)가 `passed`이고 `other.count === 0`이거나 `other.error_rate >= 1`(spec F15) — 조건이 참이면 「—」, 거짓이면 값이어야 한다. 갈래 `"다른 기준 줄"`·`"다른 기준 줄 값 없음"`·`"0.1% 미만"`을 `seen`에 넣는다. `report.basis`가 없으면 줄이 없어야 하고 그때 `cells`는 1(「줄 없음」을 맞댄 것).
  - `checkKpis(screen, report, seen): Bundle` — 이름 「지표 칸」(R14): 값 넷 + 「실패 N건 / 전체 M건」 = 칸 5. 갈래 `"평균 「이상」"`·`"1ms 미만"`·`"60초 이상"`·`"59.9초"`·`"0.1% 미만"`을 `seen`에 넣는다. 표본이 없으면(`hasSample(sample.default ?? "all", { count: summary.count, errors: summary.errors, notSent: 모든 스텝 not_sent의 합 })`이 거짓) 평균·95% 칸은 `W.dash`여야 한다.
  - `checkNoCriteriaBox(screen): Bundle` — 이름 「판정 상자」(R15): 「기준 미설정」 꼴 + 지표 칸 넷의 「목표 없음」 꼴 = 칸 5.
- Produces (`test/fixtures.mjs`): `reportSteps()`(스텝 a·b·c, 2026-12-10에 짧은 판 `steps` 시험에서 받은 리포트를 줄인 것 — `summary`, `steps[3]`, `speed_bands`, `sample`), `reportSteady()`(`basis` 블록 포함), `screenSteps()`(같은 리포트에 맞는 `Screen`). **호스트·포트·경로를 넣지 않는다**(`scenario_yaml`은 이름과 id만 든 것을 손으로 쓴다).

리포트의 칸 이름(2026-12-10 실측): `summary { count, errors, rps, mean_ms, p95_ms, stats { min_us, mean_us, max_us, stdev_us, p50_us, p90_us, p95_us, p99_us, capped } }`, `steps[] { step_id, count, error_count, status_counts, p95_ms, stats, not_sent? }`, `sample { selected, default, split }`, `basis { selected, other { rps, p95_ms, error_rate, count } }`, `scenario_yaml`, `run`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`test/steps.test.mjs`:
```js
test("scenarioSteps reads main and setup steps in order, nested included", () => {
  const y = `version: 1
setup:
  steps:
    - { id: S1, name: login, type: http }
steps:
  - { id: A, name: a, type: http }
  - type: loop
    id: L
    do:
      - { id: B, name: "", type: http }
`;
  assert.deepEqual(scenarioSteps(y), {
    main: [{ id: "A", name: "a" }, { id: "B", name: "B" }],
    setup: [{ id: "S1", name: "login" }],
  });
});
test("scenarioSteps on unreadable yaml returns empty lists", () => {
  assert.deepEqual(scenarioSteps(":\n  - ]["), { main: [], setup: [] });
});
test("pairRows pairs by name, duplicates by order, report-only ids by id", () => {
  const refs = [{ id: "A", name: "x" }, { id: "B", name: "x" }];
  const rows = [{ name: "① x" }, { name: "② x" }, { name: "③ Z" }, { name: "④ ghost" }];
  assert.deepEqual(pairRows(rows, refs, ["A", "B", "Z"]), {
    pairs: [{ row: 0, id: "A" }, { row: 1, id: "B" }, { row: 2, id: "Z" }],
    unpaired: [3],
  });
});
```
시나리오의 실제 모양(반복 `do`, 분기 `then`·`elif`·`else`, 동시 분기 `branches`, 단계 종류 낱말)은 `crates/verify/src/cases.rs`가 만드는 YAML(`grep -n 'y.push_str' crates/verify/src/cases.rs`)과 `ui/src/print/scenarioFacts.ts`를 **읽어** 맞춘다(불러 쓰지 않는다). 위 테스트의 YAML은 그 모양에 맞게 고친다 — 단언하는 결과는 그대로.

`test/check-head.test.mjs`(핵심 단언):
```js
test("ident matches last six of run id", () => {
  const b = checkIdent({ ...screenSteps(), ident: "#D5C52E" }, "01M9DPMZ4M30YGTH0ETJD5C52E");
  assert.equal(b.cells, 1); assert.equal(b.bad.length, 0);
  assert.equal(checkIdent({ ...screenSteps(), ident: "#AAAAAA" }, "01M9DPMZ4M30YGTH0ETJD5C52E").bad.length, 1);
  assert.equal(checkIdent({ ...screenSteps(), ident: null }, "01M9DPMZ4M30YGTH0ETJD5C52E").bad.length, 1);
});
test("kpis: five cells from summary", () => {
  const b = checkKpis(screenSteps(), reportSteps(), new Set());   // rps 207.305…, mean 23, p95 42, 21/630
  assert.equal(b.cells, 5); assert.deepEqual(b.bad, []);
});
test("kpis: one wrong value is one bad cell", () => {
  const s = screenSteps(); s.kpis[2].value = "0.05초";
  const b = checkKpis(s, reportSteps(), new Set());
  assert.equal(b.bad.length, 1); assert.equal(b.bad[0].expected, W.secUnit("0.04"));
});
test("kpis: missing card is bad", () => {
  const s = screenSteps(); s.kpis.pop();
  assert.ok(checkKpis(s, reportSteps(), new Set()).bad.length >= 1);
});
test("kpis: capped mean records the 이상 branch", () => {
  const r = reportSteps(); r.summary.stats.capped = true;
  const s = screenSteps(); s.kpis.find((k) => k.label === W.kpiMean).value = f.fmtMeanMs(r.summary.mean_ms, true);
  const seen = new Set();
  assert.deepEqual(checkKpis(s, r, seen).bad, []);
  assert.ok(seen.has("평균 「이상」"));
});
test("hasSample", () => {
  assert.equal(f.hasSample("passed", { count: 5, errors: 5, notSent: 0 }), false);
  assert.equal(f.hasSample("passed", { count: 5, errors: 4, notSent: 0 }), true);
  assert.equal(f.hasSample("failed", { count: 5, errors: 2, notSent: 2 }), false);
  assert.equal(f.hasSample("all", { count: 5, errors: 5, notSent: 5 }), false);
  assert.equal(f.hasSample("all", { count: 5, errors: 5, notSent: 4 }), true);
});
test("kpis: no sample means dashes for mean and p95", () => {
  const r = reportSteps(); r.summary.errors = r.summary.count;
  const s = screenSteps();
  assert.ok(checkKpis(s, r, new Set()).bad.length >= 2);       // 화면은 값, 기대는 「–」
});
test("basis-other: absent block requires absent line", () => {
  assert.deepEqual(checkBasisOther(screenSteps(), reportSteps(), new Set()).bad, []);
  assert.equal(checkBasisOther({ ...screenSteps(), basisOther: "x" }, reportSteps(), new Set()).bad.length, 1);
});
test("basis-other: values from basis.other, dash rule both ways", () => {
  const r = reportSteady();            // other: rps 182.16…, p95 45, error_rate 0.3339…, count 1099
  const line = /* 화면 글자 — ko.ts report.basis.otherLine 꼴로 만든 것 */ otherLineText("182.2", "45 ms", "33.4%");
  const seen = new Set();
  assert.deepEqual(checkBasisOther({ ...screenSteps(), basisOther: line }, r, seen).bad, []);
  assert.ok(seen.has("다른 기준 줄"));
  const dead = structuredClone(r); dead.basis.other.error_rate = 1;   // 통과한 요청 없음 → p95 자리 「—」
  assert.equal(checkBasisOther({ ...screenSteps(), basisOther: line }, dead, new Set()).bad.length >= 1, true);
});
test("no-criteria box: 기준 미설정 + four 목표 없음", () => {
  assert.equal(checkNoCriteriaBox(screenSteps()).cells, 5);
  const s = screenSteps(); s.kpis[0].target = "목표 100 건/초 이상 충족";
  assert.equal(checkNoCriteriaBox(s).bad.length, 1);
});
```
`otherLineText`는 테스트 파일 안의 도우미다 — `ko.ts`의 `report.basis.otherLine` 글자 꼴을 **읽어** 같은 꼴로 만든다. 검사기는 그 줄에서 세 값을 꼴(정규식)로 꺼낸다. 꼴이 안 맞으면 불일치 한 줄.

- [ ] **Step 2: 실패를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 3: `steps.mjs`·`check-head.mjs`·`fixtures.mjs`를 구현한다.** 「기준 미설정」·「목표 없음」 낱말과 지표 칸 라벨 넷(`W.kpiRps`·`W.kpiMean`·`W.kpiP95`·`W.kpiErr`)은 `words.mjs`에 더한다(`ko.ts` `print.verdict`·`print.kpi`에서 옮겨 적고 Task 2의 낱말 대조 테스트에 넣는다). 지표 칸은 `label`로 찾는다(순서에 기대지 않는다).
- [ ] **Step 4: 통과를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 5: 되돌려 확인** — `checkKpis`가 오류율 풀이 줄을 보지 않게 바꿔 `kpis: five cells`가 실패하는지, `checkBasisOther`의 「—」 조건을 한쪽 방향만 보게 바꿔 `dash rule both ways`가 실패하는지 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify-print): 단계 짝짓기와 첫 쪽 묶음 (verify-print A1)`

---

### Task 4: 표 묶음

**Files:**
- Create: `scripts/verify-print/src/check-tables.mjs`, `scripts/verify-print/src/check.mjs`, `scripts/verify-print/test/check-tables.test.mjs`, `scripts/verify-print/test/check.test.mjs`
- Modify: `scripts/verify-print/test/fixtures.mjs`(준비 스텝·60초 넘는 리포트 픽스처), `scripts/verify-print/src/words.mjs`

**Interfaces:**
- Consumes: Task 2·3의 것.
- Produces (`check-tables.mjs`) — 모두 `(screen, report, steps, kind, seen) → Bundle`. `steps` = `scenarioSteps(report.scenario_yaml)`, `kind` = `"standard"|"summary"`, `seen` = 갈래 이름을 넣는 `Set<string>`.
  - `checkStepTable` — 「단계별 결과 표」(R16, 요약판은 R20).
  - `checkStatsTable` — 「응답 시간 통계 표」(R17).
  - `checkSetupTable` — 「준비 스텝 표」(R18).
  - `checkSpeedTable` — 「응답 속도 구간 표」(R19, A1 갈래).
- Produces (`check.mjs`):
  - `outOfScope(run, report): string|null` — R4: run이 `completed`가 아니면·`report.stair`가 있으면·`summary.count === 0`이면·`run.profile.criteria`에 기준이 하나라도 있으면(run 기준 칸 가운데 `null`·빈 배열이 아닌 것이 있거나 `step_criteria`에 줄이 있음 — UI의 `criteriaHasAny`와 같은 뜻, `ui/src/print/verdict.ts`를 읽어 칸 목록을 맞춘다) 사유 글, 아니면 `null`.
  - `checkScreen({ screen, report, runId, kind, seen }): Bundle[]` — 표준판: R12–R19의 여덟 묶음, 요약판: R12–R16의 다섯 묶음. 리포트에 없어야 하는 절(통계·준비 스텝·속도 구간)은 「절이 없음」을 맞댄 칸 1개의 묶음으로 낸다(표준판).
  - `BRANCHES: string[]` — 검사기가 아는 갈래 이름 목록(R36). `missingBranches(seen): string[]`.
  - `expectedBranches(caseId): string[]` — R21: `over60`이면 `["평균 「이상」", "통계 60초 칸", "단계별 결과 줄"]`, 그 밖은 `[]`.

규칙(구현자가 그대로 따른다):
- **칸 종류는 머리글 라벨로 가른다.** 「요청 수」·「95% 응답」·「상태」와 응답 코드 칸. 응답 코드 칸의 라벨이 숫자 셋이면 그 코드, `2xx`·`3xx`면 그 계열의 합, 「응답 없음」이면 코드 `0`, 「보내지 않음」이면 `not_sent ?? 0`, 「그중: 응답 받은 뒤 실패」면 건너뛴다(§4), 그 밖의 라벨은 접힌 칸 — `foldNotes`에서 「※ <라벨>: 코드 N건 · …」 줄을 찾아 그 코드들의 합. 각주가 없으면 맞대지 않고 `seen`에 넣지도 않는다(R16).
- 건수 0은 `W.dash`.
- **표본이 있음** = Task 3의 `hasSample(report.sample?.default ?? "all", { count, errors: error_count, notSent: not_sent ?? 0 })`.
- 95% 응답 = 표본이 있으면 `fmtMs(p95_ms)`, 없으면 `W.dash`.
- 상태 칸의 작은 글자(`smalls`)에 「오류 N%」 꼴(`ko.ts`의 `errorSmall` — 읽어 `words.mjs`에 옮긴다)이 **있어야 하는 조건** = 그 스텝이 리포트에 있고 `error_count > 0`. 조건이 참이면 N% = `fmtPct(error_count / count)`인 글자가 있어야 하고(없으면 불일치), 거짓이면 없어야 한다(있으면 불일치). 조건이 참인 줄마다 맞댄 칸 1.
- 표준판 줄 수: 리포트 스텝마다 줄 하나(없으면 「줄이 없음: <이름>」). 시나리오에는 있는데 리포트에 없는 단계(돌지 않은 단계)의 줄은 있어도 되고, 있으면 요청 수 `0`·95% 응답 `W.dash`·코드 칸 `W.dash`여야 한다. 시나리오에도 리포트에도 없는 줄(`pairRows`의 `unpaired`)은 「남는 줄」이다.
- 코드 덮기: 리포트의 모든 스텝에서 1건 이상인 코드마다 그 코드를 받는 칸이 표에 있어야 한다(없으면 「코드 칸이 없음: <코드>」).
- 요약판: 보이는 줄만(1줄 이상). `remainder`가 있으면 N = `steps.main.length + (리포트에만 있는 스텝 수) − 보이는 줄 수`.
- 통계 표: 줄이 값을 가져야 하는 조건 = `stats`가 있고 표본이 있음. 여덟 칸의 순서와 반올림 = 최소(floor)·평균(round)·p50·p90·p95·p99·최대(floor)·표준편차(round). 「모든 단계」 줄은 `summary.stats`와 `summary.count`·`summary.errors`·모든 스텝 `not_sent`의 합. 어느 줄도 값을 갖지 않으면 `screen.stats`가 `null`이어야 한다.
- 준비 스텝: `report.setup`이 없으면 `screen.setup === null`·`setupLead === null`이어야 한다. 있으면 머리 문장의 수(꼴로 꺼낸다 — `ko.ts` `print.setup`; 실패·중단이 0이면 문장에 성공 수만 찍히고 전체 수는 없다 — `ui/src/print/setupTable.ts`의 `leadParts`를 읽어 두 꼴을 다 받는다), 줄마다 요청 수·오류 수·p50·p95·최대(`setupMs`, 요청 0건이면 `null`)·코드별 건수(「코드: 건수」 짝들, 코드 0은 「응답 없음」 낱말), `setupKinds`가 있으면 종류마다 건수 = `setup.steps[].failure_kinds`의 합(화면은 종류를 풀어 쓴 낱말로 찍는다 — 낱말 ↔ 열쇠 표는 `ko.ts`에서 `words.mjs`로 옮겨 적고, 표에 없는 낱말은 불일치 한 줄).
- 속도 구간: 줄마다 구간 건수는 `speed_bands.steps[]`(그 `step_id`)·`speed_bands.overall`. 분모 = `(fast ?? 0) + within + over`, 0이면 구간 칸마다 `W.speedDash`(이 표만 긴 줄표 U+2014). `speed_bands.steps[]`에 그 스텝의 줄이 없으면(표본이 빈 스텝은 서버가 줄을 내지 않는다 — `crates/controller/src/speed_bands.rs`) 화면 줄의 구간 칸은 모두 `W.speedDash`여야 한다(「줄이 없음」이 아니다). 칸 = `fmtPct(n / 분모)`. `fast`가 `null`인 줄(서버는 늘 칸을 보내고 `null`을 쓴다; 경계가 1초 이하일 때뿐이라 A1의 시험에서는 나오지 않는다)은 A1에서 맞대지 않는다 — 그 표의 구간 칸은 건너뛰고 갈래 `"두 구간 속도 표"`를 `seen`에 넣지 않으며(「나오지 않은 갈래」에 남는다) 묶음에 「두 구간 표는 아직 맞대지 않음」 불일치 한 줄을 낸다(조용히 지나가지 않게). 꼴은 A2 plan이 정한다. 돌지 않은 단계(리포트에 없는 스텝)의 줄은 구간 칸·「실패」 칸 모두 `W.speedDash`여야 한다. 막대 칸(머리글이 막대 라벨인 열)은 맞대지 않는다. 「실패」 칸 = 스텝 줄 `fmtPct(error_count / count)`, 「모든 단계」 줄 `fmtPct(summary.errors / summary.count)`. 칸 글자 앞의 `▲`·`✕`와 공백은 떼고 읽는다. 칸에 `*`가 있으면 불일치(A1 — 기준 없는 run). 머리글의 경계 숫자: `overall`의 경계(`slow_us / 1000`이 있으면 그것, 없으면 `slow_ms`)를 화면의 경계 글자 규칙(1000의 배수면 「N초」 꼴, 아니면 「Nms」 꼴 — `ui/src/print/speedBands.ts`의 `fmtBoundary`를 읽어 `format.mjs`에 `fmtBoundary(ms)`로 따로 쓰고 Task 2의 꼴로 테스트한다)로 만든 글자가 머리글에 들어 있는지.
- 갈래 이름(`seen`에 넣는 것): `"접힌 코드 칸"`, `"보내지 않음 칸"`, `"응답 없음 칸"`, `"1ms 미만"`, `"µs 칸"`, `"60초 이상"`, `"59.9초"`, `"0.1% 미만"`, `"표본 없는 통계 줄"`, `"표본 없는 95% 칸"`, `"통계 60초 칸"`, `"평균 「이상」"`, `"단계별 결과 줄"`, `"준비 스텝 표"`, `"두 구간 속도 표"`, `"다른 기준 줄"`, `"다른 기준 줄 값 없음"`, `"요약판 나머지 줄"`, `"이어진 표"`(어느 표든 `fragments > 1`인 것을 맞댔을 때), `"빈 속도 구간 줄"`. 그 갈래의 기대 글자가 실제로 화면 글자와 **맞대어졌을 때**(같든 다르든) 넣는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `test/check-tables.test.mjs`. 픽스처 `screenSteps()`·`reportSteps()`(a 210건 p95 8ms, b 210건 24ms, c 210건 43ms·500이 21건)에서 출발해 바꿔 본다.

```js
test("step table: all cells match", () => {
  const b = checkStepTable(screenSteps(), reportSteps(), stepsOf(reportSteps()), "standard", new Set());
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 15);   // 3줄 × (요청 수·95%·2xx·500) + 「오류 10.0%」 1 + 줄 수 1 + 코드 덮기 1
});
test("step table: one wrong count", () => {
  const s = screenSteps(); s.steps.rows[2].cells[3] = "22";
  const b = checkStepTable(s, reportSteps(), stepsOf(reportSteps()), "standard", new Set());
  assert.equal(b.bad.length, 1); assert.equal(b.bad[0].expected, "21");
});
test("rows_missing_and_extra", () => {
  const miss = screenSteps(); miss.steps.rows.pop();
  assert.ok(checkStepTable(miss, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.some((x) => x.where.includes("줄이 없음")));
  const extra = screenSteps(); extra.steps.rows.push({ name: "④ ghost", cells: ["5", "–", "5", "–", ""], smalls: [[], [], [], [], []] });
  assert.ok(checkStepTable(extra, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.some((x) => x.where.includes("남는 줄")));
});
test("fragment_missing: a table cut short is a mismatch", () => {
  const s = screenSteps(); s.steps.rows = s.steps.rows.slice(0, 1);
  assert.ok(checkStepTable(s, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.length >= 2);
});
test("step table: section missing", () => {
  const s = screenSteps(); s.steps = null;
  assert.equal(checkStepTable(s, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.length, 1);
});
test("step table: uncovered code", () => {
  const s = screenSteps(); s.steps.headers.splice(3, 1); s.steps.rows.forEach((r) => r.cells.splice(3, 1));
  assert.ok(checkStepTable(s, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.some((x) => x.where.includes("코드 칸이 없음: 500")));
});
test("step table: p95 dash when the sample has no requests", () => {
  const r = reportSteps(); r.steps[2].error_count = 210;      // 통과한 요청 없음
  const s = screenSteps(); s.steps.rows[2].cells[1] = W.dash;
  const seen = new Set();
  const b = checkStepTable(s, r, stepsOf(r), "standard", seen);
  assert.ok(!b.bad.some((x) => x.where.includes("95%")));
  assert.ok(seen.has("표본 없는 95% 칸"));
});
test("folded column sums the codes in its footnote", () => { /* 머리글 「기타 4xx」, foldNotes ["※ 기타 4xx: 401 3건 · 403 2건"], 칸 "5" → 일치·seen "접힌 코드 칸"; 각주를 빼면 그 칸은 맞대지 않고 cells가 1 준다 */ });
test("summary edition: shown rows only, remainder count", () => { /* rows 2줄 + remainder "나머지 1개 단계: 모두 정상" → 일치; "나머지 2개 단계…" → 불일치 */ });
test("stats table: eight cells per row and the total row", () => { /* 4줄 × 8칸 = 32 + 줄 수 1 */ });
test("stats table: floor vs round", () => { /* p95_us 43999 → "43", 평균 22500 → "23"; 화면이 "44"면 불일치 */ });
test("stats table: rows without sample are eight dashes, section absent when none", () => {});
test("setup table: lead numbers, rows, codes, kinds", () => {});
test("setup table: must be absent without report.setup", () => {});
test("speed table: denominator is the band sum, fail cell is error rate", () => {
  // c: fast 189, within 0, over 0 → 「100.0%」「0.0%」「0.0%」, 실패 「▲ 10.0%」 → ▲를 떼고 「10.0%」
});
test("speed table: star in a no-criteria run is a mismatch", () => {});
test("speed table: must be absent without speed_bands", () => {});
test("speed table: a step without a band row is all long dashes, not a missing row", () => { /* speed_bands.steps에서 c를 빼고 화면 c 줄의 구간 칸을 W.speedDash로 → 일치·seen "빈 속도 구간 줄"; 화면이 W.dash(짧은 줄표)면 불일치 */ });
test("speed table: null fast is reported as not-yet-compared, never as a match", () => {});
test("speed table: a step that did not run has a long dash in the fail cell too", () => {});
test("step table: a scenario step absent from the report is a zero row, not an extra row", () => {});
test("step table: an erroring row without the 오류 N% small text is a mismatch, and a clean row with it too", () => {
  const s = screenSteps(); s.steps.rows[2].smalls[4] = [];
  assert.equal(checkStepTable(s, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.length, 1);
  const t = screenSteps(); t.steps.rows[0].smalls[4] = [W.errorSmall("10.0%")];
  assert.equal(checkStepTable(t, reportSteps(), stepsOf(reportSteps()), "standard", new Set()).bad.length, 1);
});
test("continued table records the branch", () => { /* screen.steps.fragments = 2 → seen "이어진 표" */ });
// R39 — 통계·속도 구간·준비 스텝 표마다: 값 하나가 다름 / 줄이 빠짐 / 줄이 남음 / 절이 없음 → 각각 불일치
for (const [name, check, key] of [["stats", checkStatsTable, "stats"], ["speed", checkSpeedTable, "speed"], ["setup", checkSetupTable, "setup"]]) {
  test(`${name} table: wrong value / missing row / extra row / missing section are mismatches`, () => { /* 네 가지를 차례로 */ });
}
```
이름만 적힌 테스트도 주석의 값으로 본문을 쓴다. `stepsOf(r)` = `scenarioSteps(r.scenario_yaml)`.

`test/check.test.mjs`:
```js
test("checkScreen standard: eight bundles, summary: five", () => {});
test("outOfScope", () => {
  assert.equal(outOfScope({ status: "completed", profile: { criteria: null } }, reportSteps()), null);
  assert.ok(outOfScope({ status: "aborted", profile: {} }, reportSteps()));
  assert.ok(outOfScope({ status: "completed", profile: { criteria: { max_p95_ms: 1 } } }, reportSteps()));
  assert.ok(outOfScope({ status: "completed", profile: {} }, { ...reportSteps(), stair: {} }));
});
test("expectedBranches: over60 waits for three", () => {
  assert.deepEqual(expectedBranches("over60"), ["평균 「이상」", "통계 60초 칸", "단계별 결과 줄"]);
  assert.deepEqual(expectedBranches("steps"), []);
});
test("missingBranches lists what was never compared", () => {});
```

- [ ] **Step 2: 실패를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 3: 구현한다.** 머리글 라벨·각주 꼴·준비 스텝 머리 문장 꼴은 `ui/src/i18n/ko.ts`(`print.table`·`print.setup`·`print.speed`)와 `ui/src/print/components/{StepCodeTable,StatsPrintTable,SpeedBandTable,SetupPrintTable,TableNotes}.tsx`를 **읽어** `words.mjs`에 옮겨 적는다(낱말 대조 테스트에 넣는다).
- [ ] **Step 4: 통과를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 5: 되돌려 확인** — ① 「줄이 없음」 검사를 지워 `rows_missing_and_extra`·`fragment_missing`이 ② 속도 구간 분모를 `count`로 바꿔 `denominator is the band sum`이 ③ 통계 표의 조건에서 「표본이 있음」을 빼 `rows without sample`이 실패하는지 각각 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify-print): 표 묶음 (verify-print A1)`

---

### Task 5: 보고서

**Files:**
- Create: `scripts/verify-print/src/report.mjs`, `scripts/verify-print/test/report.test.mjs`

**Interfaces:**
- Consumes: `RunResult`·`ScreenResult`·`Bundle`(위 「함께 쓰는 형」).
- Produces:
  - `summarize(runs: RunResult[], waited: string[]): { bundles: number, matched: number, cells: number, pass: boolean }` — `waited` = 기다렸는데 0번인 갈래(R21). `pass` = 불일치 묶음 0 ∧ `note` 있는 run 0 ∧ 열지 못한 화면 0 ∧ `waited` 비어 있음 ∧ `cells >= 1`.
  - `terminalLine(sum): string` — 「인쇄 숫자: N / M 묶음 일치(칸 K개)」.
  - `renderHtml({ runs, sum, measureLine, missing, waited, startedUtc, version }): string` — R33.
  - `rawJson({ … 같은 인자 }): object` — R35.
  - `clip(text: string): string` — 64자까지(넘으면 뒤에 `…`), `esc(text): string` — HTML 이스케이프.
  - `measureLine: string|null` — 검증 도구의 요약 줄을 그대로(없으면 `null` — `--run` 방식).

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```js
test("zero_cells_is_not_pass", () => {
  assert.equal(summarize([], []).pass, false);
  assert.equal(summarize([run([screen([bundle("x", 0, [])])])], []).pass, false);
});
test("pass needs every bundle clean, no notes, all screens opened, nothing waited", () => {
  const ok = [run([screen([bundle("x", 3, [])])])];
  assert.equal(summarize(ok, []).pass, true);
  assert.equal(summarize(ok, ["통계 60초 칸"]).pass, false);
  assert.equal(summarize([run([screen([bundle("x", 3, [bad()])])])], []).pass, false);
  assert.equal(summarize([{ caseId: "a", runId: null, note: "run 없음", screens: [] }], []).pass, false);
  assert.equal(summarize([run([{ kind: "standard", basis: null, bundles: [], opened: false }])], []).pass, false);
});
test("terminalLine", () => {
  assert.equal(terminalLine({ bundles: 10, matched: 9, cells: 123, pass: false }), "인쇄 숫자: 9 / 10 묶음 일치(칸 123개)");
});
test("escapes_and_clips", () => {
  const html = renderHtml(args([run([screen([bundle("x", 1, [{ where: "a", shown: "<script>alert(1)</script>" + "가".repeat(100), expected: "1" }])])])]));
  assert.ok(!html.includes("<script>alert"));
  assert.ok(html.includes("&lt;script&gt;"));
  assert.ok(!html.includes("가".repeat(65)));
  // 단계 이름은 대상의 시나리오에서 온다 — where·expected도 같은 길을 거친다
  const h2 = renderHtml(args([run([screen([bundle("x", 1, [{ where: "<img src=x>" + "나".repeat(100), shown: "1", expected: "<b>" + "다".repeat(100) }])])])]));
  assert.ok(!h2.includes("<img") && !h2.includes("<b>"));
  assert.ok(!h2.includes("나".repeat(65)) && !h2.includes("다".repeat(65)));
  const raw = rawJson(args([run([screen([bundle("x", 1, [{ where: "나".repeat(100), shown: "가".repeat(100), expected: "다".repeat(100) }])])])]));
  const b0 = raw.runs[0].screens[0].bundles[0].bad[0];
  assert.ok([...b0.where].length <= 65 && [...b0.shown].length <= 65 && [...b0.expected].length <= 65);
});
test("at most 20 bad cells per bundle, then a rest line", () => {
  const bads = Array.from({ length: 25 }, (_, i) => ({ where: `c${i}`, shown: "1", expected: "2" }));
  const html = renderHtml(args([run([screen([bundle("x", 25, bads)])])]));
  assert.ok(html.includes("보이지 않은 나머지 5칸"));
  assert.ok(!html.includes("c20"));
  assert.equal(rawJson(args([run([screen([bundle("x", 25, bads)])])])).runs[0].screens[0].bundles[0].bad.length, 20);
});
test("html is one self-contained file", () => {
  const html = renderHtml(args([]));
  assert.ok(!/<script|<link|<img|src=|url\(/i.test(html));
});
test("html says what was and was not checked (spec §4)", () => {
  const html = renderHtml(args([]));
  for (const s of ["비교 인쇄 보고서", "계단 부하 run", "그림", "판정 숫자", "요약 문장"]) assert.ok(html.includes(s), s);
});
test("sample file for the shape check", () => {
  // VERIFY_PRINT_SAMPLE_OUT이 있으면 그 폴더에 표본 print-report.html을 쓴다:
  // 일치 run 하나(화면 넷) + 불일치 run 하나(덧말 20줄 + 나머지 줄, 64자 글자) + 「run 없음」 줄 + 나오지 않은 갈래 다섯.
});
```
`run`·`screen`·`bundle`·`bad`·`args`는 테스트 파일 안의 짧은 도우미다.

- [ ] **Step 2: 실패를 확인한다.**
- [ ] **Step 3: 구현한다.** 모양은 검증 보고서(`crates/verify/src/report.rs`가 만드는 HTML — 목업 `docs/superpowers/mockups/2026-11-30-measurement-truth-report.html` 「합친 안」)를 따른다: 흰 바탕, 표, 불일치 줄은 붉은 바탕, 덧말 줄은 그 줄 바로 아래 표 폭 전체. 인라인 `<style>` 하나, `@media print` 규칙 포함. 「판단할 수 없는 것」에는 spec §4의 항목과 A2의 몫(판정 숫자·요약 문장)을 적는다. 화면 이름은 「표준판」·「요약판」에 기준이 있으면 「· 유지 구간 기준」·「· run 전체 기준」을 붙인다.
- [ ] **Step 4: 통과를 확인한다.**
- [ ] **Step 5: 표본 보고서의 모양을 잰다** — `cd scripts/verify-print && VERIFY_PRINT_SAMPLE_OUT=<스크래치 폴더> node --test test/report.test.mjs`로 만든 파일을 **orchestrator가** 폭 718px(인쇄 규칙)·1,280px에서 열어 넘친 칸(`scrollWidth > clientWidth`) 0·문서 폭 = 창 안쪽 폭인지 잰다(구현자는 파일을 만드는 데까지).
- [ ] **Step 6: 되돌려 확인** — `esc`를 건너뛰게 바꿔 `escapes_and_clips`가, `summarize`의 `cells >= 1`을 지워 `zero_cells_is_not_pass`가 실패하는지 보고 되돌린다.
- [ ] **Step 7: 커밋** — `feat(verify-print): 인쇄 맞대기 보고서 (verify-print A1)`

---

### Task 6: 컨트롤러와 검증 도구 띄우기·내리기

**Files:**
- Create: `scripts/verify-print/src/spawn.mjs`, `scripts/verify-print/test/spawn.test.mjs`, `scripts/verify-print/test/fake-controller.mjs`

**Interfaces:**
- Produces:
  - `freePort(): Promise<number>` — `127.0.0.1`의 빈 포트.
  - `startController({ bin, workerBin, uiDir, dbDir, timeoutMs = 30000, tries = 3, scope }): Promise<{ base: string, stop(): Promise<void> }>` — `scope`(있으면)는 아래 「내리기에서 지킬 것」의 ①·②대로 쓴다: 시도마다 띄우기 직전에 `scope.closed`를 보고, 띄운 바로 뒤(준비를 기다리기 전)에 그 시도의 무리를 내리는 함수를 `scope.register`에 넘긴다(이미 내려간 무리를 다시 내리는 것은 아무 일도 하지 않는다). — 인자 `--db <dbDir>/verify-print.db --rest 127.0.0.1:<p1> --grpc 127.0.0.1:<p2> --worker-bin <workerBin> --ui-dir <uiDir>`로 **자기 프로세스 무리**(`detached: true`)로 띄운다. `GET <base>/api/health`가 200을 줄 때까지 200ms마다 본다. 그 사이 자식이 끝나면 포트를 다시 골라 다시 띄운다(`tries`번까지). 200 뒤 자식이 살아 있는지 한 번 더 본다. 끝내 못 띄우면 `Error("컨트롤러를 띄우지 못함")`(자식의 출력·경로를 글에 싣지 않는다). `stop()`은 무리에 SIGTERM을 보내고 **무리에 남은 프로세스가 없을 때까지**(`process.kill(-pid, 0)`이 던질 때까지 100ms마다) 기다린다. 3초 뒤에도 무리에 무엇이든 남아 있으면(컨트롤러가 먼저 끝나고 부하기만 남은 때 포함) 무리에 SIGKILL을 보내고 5초까지 다시 기다린다(그래도 남으면 「프로세스를 내리지 못함」으로 던진다). 띄우기에 실패하거나 시간이 넘은 시도는 다시 고르거나 던지기 **전에** 같은 길로 그 무리를 내린다. 두 번 불러도 된다. 두 포트는 서로 달라야 한다(`freePort`를 두 번 불러 같으면 다시).
  - `runVerify({ bin, base, outDir, only, scope }): Promise<{ code: number, summaryLine: string|null }>` — 「내리기에서 지킬 것」의 ①·②대로 띄우기 직전에 `scope.closed`를 보고, 띄운 바로 뒤에 `scope.register(stop)`으로 내리는 함수를 넘긴다. 그 `stop(): Promise<void>`는 자식에 SIGINT를 보내고 끝날 때까지 90초까지 기다린 뒤(검증 도구는 SIGINT를 받으면 돌던 run을 멈추는 데 60초까지 쓴다 — `crates/verify/src/driver.rs`) 남아 있으면 SIGKILL한다. `withCleanup`은 거꾸로 내리므로 검증 도구가 끝난 뒤에 컨트롤러가 내려간다. — `handicap-verify --controller <base> --suite print --out <outDir>`(+ `only`가 있으면 `--only <id>`)를 자식으로 돌린다. 자식의 stderr·stdout은 줄마다 걸러 터미널로 흘린다 — 줄 안의 `base` 글자는 「(띄운 컨트롤러)」로 바꾸고 「보고서: 」로 시작하는 줄은 버린다(R34; 검증 도구는 「붙을 대상: <주소>」와 「보고서: <경로>」를 찍는다 — `crates/verify/src/main.rs`). 거르는 함수는 `filterVerifyLine(line: string, base: string): string|null`로 내보내 테스트한다. 요약 줄(`crates/verify/src/report.rs`의 요약 줄 꼴 — 읽어 맞춘다)을 잡아 `summaryLine`으로 준다.
  - `withCleanup(fn: (scope: Scope) => Promise<T>, exit: (code: number) => void = process.exit, { graceMs = 10000 } = {}): Promise<T>` — `Scope = { register(stop: () => unknown): void, readonly closed: boolean }`. `exit`·`graceMs`는 테스트가 지켜보고 줄일 수 있게 받는다. 동작 순서는 구현이 정하고, 아래 여섯 가지를 지킨다 — 각각 Step 1의 테스트 하나 이상이 못박는다.

**내리기에서 지킬 것** (`withCleanup`과, `scope`를 받는 모든 것)

| # | 지킬 것 | 못박는 테스트 |
|---|---|---|
| ① | **내리기가 시작된 뒤에는 새 프로세스를 띄우지 않는다.** `scope.closed`는 내리기가 시작되는 순간(신호를 받았거나 `fn`이 끝났거나 던졌을 때) `true`가 된다. 프로세스를 띄우는 곳은 띄우기 직전에 `scope.closed`를 보고 `true`면 `Error("끊김")`으로 던진다. 「`closed` 보기 → 띄우기 → `register`」 사이에 `await`를 두지 않는다(한 덩어리로 돌아 그 사이에 신호가 끼지 못한다). 다시 띄우기(`tries`)도 시도마다 이 길을 지난다. | `no respawn after a signal`, `closed scope: nothing is spawned` |
| ② | **띄운 것은 띄운 바로 뒤에 등록한다.** 준비(health 200)를 기다린 뒤가 아니다. | `SIGINT while the controller is still starting…` |
| ③ | **늦게 등록된 것은 곧바로 내린다.** `closed`가 `true`인 뒤에 `register(stop)`이 불리면 `stop`을 그 자리에서 부르고, 끝내는 쪽(④·⑤)은 그것이 끝나기를 기다린다. 띄우기가 `await`를 거칠 수밖에 없는 것(브라우저 — Task 8)을 위한 것이다. | `late register is stopped at once and exit waits for it` |
| ④ | **등록된 것은 거꾸로, 하나가 끝난 뒤 다음을, 한 번씩만 내린다.** 신호 길과 `fn`이 끝난 길이 같은 약속(promise) 하나를 기다린다. 신호가 두 번 와도 한 번만 돈다. | `cleanup_on_error…`, `withCleanup awaits each stop…`, `signal wins…` |
| ⑤ | **신호를 한 번이라도 받았으면 종료 코드는 130이다.** `fn`이 무엇을 돌려주거나 던지든 버린다. `exit(130)`은 등록된 것이 모두 내려가고 **`fn`이 끝난 뒤**(끝나지 않으면 내리기가 끝난 때부터 `graceMs` 뒤)에 부르며, `withCleanup`의 약속은 그 전에 풀리지 않는다(부른 쪽이 다른 코드로 먼저 끝내지 못하게). | `signal wins…`, `fn that never settles: exit after graceMs` |
| ⑥ | **신호 없이 끝난 길에서는 자기가 건 SIGINT·SIGTERM 듣기를 뗀다**(`process.off`). 남아 있으면 뒤에 온 신호에 옛 `withCleanup`이 `exit(130)`을 부른다. | `withCleanup removes its signal listeners…` |

- `test/fake-controller.mjs` — 테스트용 가짜 컨트롤러: `--rest 127.0.0.1:<p>`를 읽어 그 포트에서 `/api/health`에 200 `ok`를 준다. 환경 변수 `FAKE_LOG=<파일>`이 있으면 뜨자마자 그 파일에 한 줄(`started\n`)을 덧붙인다(몇 번 띄워졌는지 세는 데 쓴다). `FAKE_MODE=die`면 곧바로 코드 1로 끝나고, `FAKE_MODE=hang`이면 듣지 않고 잠든다, `FAKE_MODE=child`면 자기 자식(잠든 node)을 하나 띄우고 그 pid를 `/api/health` 본문으로 준다, `FAKE_MODE=orphan`이면 SIGTERM을 무시하는 자식을 띄우고 자신은 SIGTERM에 곧바로 끝난다. 자식도 같은 스크립트를 `FAKE_MODE=sleeper`(·`sleeper-deaf`)로 다시 띄운 것이라 인자에 `fake-controller.mjs`가 들어 있다(`pgrep -f`로 보이게).

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```js
test("startController waits for health and stop() ends the process", async () => {
  const c = await startController(fake());                 // bin = process.execPath + fake-controller.mjs 감싼 것
  assert.equal((await fetch(c.base + "/api/health")).status, 200);
  await c.stop();
  await assert.rejects(fetch(c.base + "/api/health"));
});
test("child_exits_early: retries then gives a path-free error", async () => {
  await assert.rejects(startController(fake({ FAKE_MODE: "die" })), (e) => e.message === "컨트롤러를 띄우지 못함");
});
test("hang times out", async () => {
  await assert.rejects(startController({ ...fake({ FAKE_MODE: "hang" }), timeoutMs: 500, tries: 1 }));
  assert.equal(leftovers(), 0);     // 도우미: execFileSync("pgrep", ["-f", "fake-controller.mjs"])의 줄 수 — 셸을 거치지 않는다(셸의 명령 줄이 잡힌다). pgrep 종료 코드 1 = 0줄
});
test("stop() also ends the controller's own children", async () => {
  const c = await startController(fake({ FAKE_MODE: "child" }));
  // 가짜 컨트롤러가 띄운 자식의 pid를 /api/health 본문으로 알려 준다
  const pid = Number(await (await fetch(c.base + "/api/health")).text());
  await c.stop();                                          // 무리가 빌 때까지 기다린다
  assert.throws(() => process.kill(pid, 0));              // 없는 프로세스
});
test("stop() kills children that outlive the controller", async () => {
  // FAKE_MODE=orphan: 가짜 컨트롤러는 SIGTERM에 곧바로 끝나고, 그 자식은 SIGTERM을 무시한다
  const c = await startController(fake({ FAKE_MODE: "orphan" }));
  const pid = Number(await (await fetch(c.base + "/api/health")).text());
  await c.stop();
  assert.throws(() => process.kill(pid, 0));
});
test("filterVerifyLine hides the address and drops the report-path line", () => {
  assert.equal(filterVerifyLine("붙을 대상: http://127.0.0.1:5555 — 시나리오를", "http://127.0.0.1:5555"), "붙을 대상: (띄운 컨트롤러) — 시나리오를");
  assert.equal(filterVerifyLine("보고서: /Users/x/out/report.html", "http://127.0.0.1:5555"), null);
  assert.equal(filterVerifyLine("steps … 일치", "http://127.0.0.1:5555"), "steps … 일치");
});
test("cleanup_on_error: withCleanup runs stops in reverse when fn throws", async () => {
  const order = [];
  await assert.rejects(withCleanup(async ({ register: reg }) => { reg(() => order.push(1)); reg(() => order.push(2)); throw new Error("x"); }));
  assert.deepEqual(order, [2, 1]);
});
test("withCleanup awaits each stop before the next", async () => {
  const order = [];
  await withCleanup(async ({ register: reg }) => {
    reg(() => order.push("controller"));
    reg(async () => { await new Promise((r) => setTimeout(r, 50)); order.push("verify"); });
  });
  assert.deepEqual(order, ["verify", "controller"]);
});
test("signal wins: stops run once in reverse and exit is 130 even if fn then returns", async () => {
  const order = []; const exits = [];
  let release;
  const p = withCleanup(async ({ register: reg }) => {
    reg(() => order.push("controller"));
    reg(async () => { await new Promise((r) => setTimeout(r, 50)); order.push("verify"); release(); });
    await new Promise((r) => { release = r; });      // 검증 도구가 끝나기를 기다리는 자리
    return 2;                                         // 신호 뒤에 fn이 돌려준 값은 버려진다
  }, (code) => exits.push(code));
  let settled = false; p.then(() => { settled = true; }, () => { settled = true; });
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(order, ["verify", "controller"]);  // 각각 한 번씩
  assert.deepEqual(exits, [130]);
  assert.equal(settled, false);                        // fn의 2로 먼저 풀리지 않는다
});
test("withCleanup removes its signal listeners on the normal path", async () => {
  const before = process.listenerCount("SIGINT");
  await withCleanup(async () => 1);
  await assert.rejects(withCleanup(async () => { throw new Error("x"); }));
  assert.equal(process.listenerCount("SIGINT"), before);
});
test("SIGINT while the controller is still starting leaves nothing behind", async () => {
  const exits = [];
  void withCleanup(async (scope) => {
    await startController({ ...fake({ FAKE_MODE: "hang" }), timeoutMs: 20000, tries: 1, scope });
  }, (code) => exits.push(code));
  await new Promise((r) => setTimeout(r, 500));        // 자식이 뜬 뒤, 준비 전
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 1500));
  assert.deepEqual(exits, [130]);
  assert.equal(leftovers(), 0);
});
test("no respawn after a signal", async () => {
  // tries는 기본값(3) — 내리기가 첫 시도를 죽여도 「자식이 일찍 죽음」으로 보고 다시 띄우지 않는다
  // 띄운 횟수는 register가 불린 횟수로 센다 — 띄울 때마다 곧바로 등록하므로(②) 프로세스가 뜨는 빠르기에 기대지 않는다.
  // (FAKE_LOG 줄 수만으로는 못 잡는다: 다시 띄운 자식이 ③으로 곧바로 죽으면 줄을 쓰기 전에 끝난다)
  const log = tmpFile(); const exits = []; let regs = 0;   // 도우미: 임시 폴더의 빈 파일 경로
  void withCleanup(async (scope) => {
    const counted = { get closed() { return scope.closed; }, register(stop) { regs++; scope.register(stop); } };
    await startController({ ...fake({ FAKE_MODE: "hang", FAKE_LOG: log }), timeoutMs: 20000, scope: counted });
  }, (code) => exits.push(code));
  await new Promise((r) => setTimeout(r, 500));
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 2000));
  assert.equal(regs, 1);                                // 딱 한 번 띄워졌다
  assert.equal(fs.readFileSync(log, "utf8"), "started\n");
  assert.deepEqual(exits, [130]);
  assert.equal(leftovers(), 0);
});
test("closed scope: nothing is spawned", async () => {
  const log = tmpFile();
  const closed = { closed: true, register() { assert.fail("등록까지 오면 안 된다"); } };
  await assert.rejects(startController({ ...fake({ FAKE_LOG: log }), scope: closed }), (e) => e.message === "끊김");
  assert.equal(fs.readFileSync(log, "utf8"), "");
  // 검증 도구도 같다 — 없는 실행 파일이어도 띄우기 전에 던지므로 ENOENT가 아니라 「끊김」
  await assert.rejects(runVerify({ bin: "/nonexistent/handicap-verify", base: "http://127.0.0.1:1", outDir: "x", scope: closed }), (e) => e.message === "끊김");
});
test("late register is stopped at once and exit waits for it", async () => {
  const seq = []; let go;
  void withCleanup(async ({ register }) => {
    await new Promise((r) => { go = r; });             // 신호가 온 뒤에야 풀린다
    register(async () => { await new Promise((r) => setTimeout(r, 50)); seq.push("late"); });
  }, () => seq.push("exit"));
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 50));
  go();
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(seq, ["late", "exit"]);
});
test("fn that never settles: exit after graceMs", async () => {
  const exits = []; const t0 = Date.now(); let at;
  void withCleanup(() => new Promise(() => {}), (code) => { exits.push(code); at = Date.now() - t0; }, { graceMs: 200 });
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 600));
  assert.deepEqual(exits, [130]);
  assert.ok(at >= 200);                                 // 곧바로가 아니라 기다린 뒤
});
test("a second signal does not run the stops again", async () => {
  const order = []; const exits = [];
  void withCleanup(async ({ register }) => {
    register(async () => { await new Promise((r) => setTimeout(r, 100)); order.push("stop"); });
    await new Promise(() => {});
  }, (code) => exits.push(code), { graceMs: 50 });
  process.emit("SIGINT"); process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 500));
  assert.deepEqual(order, ["stop"]);
  assert.deepEqual(exits, [130]);
});
test("freePort gives a loopback port", async () => { const p = await freePort(); assert.ok(p > 1024 && p < 65536); });
```
`bin`이 실행 파일 하나여야 하므로 테스트는 `bin: process.execPath`, 앞 인자에 가짜 스크립트 경로를 넣을 수 있게 `startController`가 `preArgs?: string[]`(기본 `[]`)를 받는다.

- [ ] **Step 2: 실패를 확인한다.**
- [ ] **Step 3: 구현한다.** `node:child_process` `spawn`(`stdio: "ignore"` — 컨트롤러 로그는 싣지 않는다, `detached: true`), 무리에 신호는 `process.kill(-pid, sig)`. `fetch`는 Node 내장. Windows는 이 조각의 범위 밖이다(§4) — `process.platform === "win32"`면 `startController`가 「Windows에서는 지원하지 않음」으로 던진다.
- [ ] **Step 4: 통과를 확인한다** — Run: `just verify-print-test`. 끝난 뒤 `pgrep -f fake-controller.mjs`가 아무것도 내지 않는다.
- [ ] **Step 5: 되돌려 확인** — `stop()`이 무리가 아니라 자식 하나에만 신호를 보내게 바꿔 `stop() also ends the controller's own children`이, SIGKILL 갈래를 「컨트롤러가 살아 있을 때만」으로 바꿔 `stop() kills children that outlive the controller`가, `withCleanup`이 신호 뒤에도 `fn`의 값으로 풀리게 바꿔 `signal wins…`가(`settled` 단언), `register`를 준비 뒤에 부르게 바꿔 `SIGINT while the controller is still starting…`이, 띄우기 직전의 `scope.closed` 보기를 빼 `no respawn after a signal`(`regs` 단언)·`closed scope: nothing is spawned`가, 늦은 `register`가 `stop`을 부르지 않게 바꿔 `late register…`가, `graceMs` 기다림을 빼 `fn that never settles…`가 실패하는지 각각 보고 되돌린다. 되돌려 확인이 남긴 프로세스는 `pkill -9 -f fake-controller.mjs`로 지우고 `pgrep -f fake-controller.mjs`가 비었는지 본다.
- [ ] **Step 6: 커밋** — `feat(verify-print): 컨트롤러 띄우기와 내리기 (verify-print A1)`

---

### Task 7: 화면의 날것에서 표 만들기

**Files:**
- Create: `scripts/verify-print/src/dom.mjs`, `scripts/verify-print/test/dom.test.mjs`

**Interfaces:**
- Consumes: `norm`(Task 2), `W`의 절 제목 낱말.
- Produces:
  - 형 `RawScreen`(브라우저가 떠 오는 날것 — Task 8의 `extract.mjs`가 만든다):

```js
// RawScreen = {
//   meta: Array<{ label: string, value: string }>,          // 머리의 라벨–값 칸(.p-meta, .p-meta-basis)
//   vbox: { big: string, sub: string }|null,
//   kpis: Array<{ label, value, unit, explain, target }>,   // 글자 그대로
//   sections: Array<{                                        // 문서 순서, 쪽을 넘어가며
//     title: string,                                         // h2 글자 그대로(번호·「 (이어짐)」 포함)
//     lead: string[],                                        // 절 안 표 앞의 문단 글자
//     table: RawTable|null,
//     notes: string[],                                       // 표 뒤의 문단·각주 글자
//   }>,
// }
// RawTable = { head: RawCell[][], body: RawCell[][] }
// RawCell = { text: string, small: string[], rowSpan: number, colSpan: number, cls: string, nameText: string|null }
//   text: 칸의 모든 글자, small: 그 안 <small>들의 글자, nameText: 칸 안 `.p-name`의 글자(없으면 null)
```

  - `toScreen(raw: RawScreen): Screen` — 위 「함께 쓰는 형」의 `Screen`을 만든다.
  - `leafHeaders(head: RawCell[][]): string[]` — 두 줄 머리글을 칸 합침(`rowSpan`·`colSpan`)대로 격자에 펴 **화면의 왼쪽 → 오른쪽 열 순서**로 잎 머리글을 낸다. 글자는 `text`에서 `small`의 글자를 뗀 것.
  - `joinFragments(sections): Map<string, { table: Table, lead: string[], notes: string[] }>` — 제목에서 앞 번호와 「 (이어짐)」을 뗀 글자가 같은 절들의 본문 줄을 순서대로 잇는다. 머리글은 첫 조각의 것, 뒤 조각의 머리글이 다르면 던지지 않고 `headers`에 `"(조각마다 머리글이 다름)"`을 덧붙여 불일치가 나게 한다.

규칙:
- 줄의 이름 = 첫 칸의 `nameText`(있으면), 없으면 첫 칸의 `text`에서 `small`을 뗀 것. 나머지 칸의 글자도 `small`을 떼어 `cells`에 넣고, 뗀 작은 글자는 버리지 않고 같은 자리의 `smalls`에 넣는다(상태 칸의 「오류 N%」가 작은 글자다 — `StepCodeTable.tsx`).
- 본문에서 칸 하나가 표 폭 전체를 차지하는 줄(`colSpan` = 열 수)은 줄이 아니다 — 글자가 「나머지 … 단계」 꼴이면 `Screen.remainder`, 아니면 버린다.
- `colSpan`이 2 이상인 본문 칸은 그 칸의 글자를 첫 자리에, 나머지 자리에 `""`를 넣어 `cells`의 길이를 `headers`와 같게 한다(속도 구간의 합친 칸).
- `ident` = `meta`에서 라벨이 「측정 식별」인 값, `basisOther` = 라벨이 다른 기준 줄 라벨인 값. 다른 라벨의 값(「대상 시스템」 등)은 `Screen`에 넣지 않는다.
- `foldNotes` = 단계별 결과 절의 `notes` 가운데 「※」로 시작하는 줄. `setupLead`·`setupKinds` = 준비 스텝 절의 `lead` 첫 줄·`notes`에서 종류 줄.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `test/dom.test.mjs`. `RawCell`을 짧게 만드는 도우미 `c(text, opt)`를 테스트 파일 안에 둔다.

```js
test("leafHeaders resolves a two-row head in visual order", () => {
  // 화면: 단계 | 요청 수 | 95% 응답 | [응답 코드별: 2xx | 500] | 상태
  const head = [
    [c("단계", { rowSpan: 2 }), c("요청 수", { rowSpan: 2 }), c("95% 응답", { rowSpan: 2 }), c("응답 코드별", { colSpan: 2 }), c("상태", { rowSpan: 2 })],
    [c("2xx"), c("500 서버 오류", { small: [" 서버 오류"] })],
  ];
  assert.deepEqual(leafHeaders(head), ["단계", "요청 수", "95% 응답", "2xx", "500", "상태"]);
});
test("row name comes from .p-name only, cells drop small text", () => {
  const raw = rawWith([section("2. 단계별 결과", table(head6(), [[c("① a GET /x", { nameText: "① a" }), c("210"), c("0.01초"), c("210"), c("– ?", { small: ["?"] }), c("")]]))]);
  const s = toScreen(raw);
  assert.equal(s.steps.rows[0].name, "① a");
  assert.deepEqual(s.steps.rows[0].cells, ["210", "0.01초", "210", "–", ""]);
  assert.deepEqual(s.steps.rows[0].smalls, [[], [], [], ["?"], []]);
  assert.deepEqual(s.steps.headers, ["요청 수", "95% 응답", "2xx", "500", "상태"]);
});
test("joins_continued_fragments", () => {
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a"), row("② b")])),
    section("2. 단계별 결과 (이어짐)", table(head6(), [row("③ c")])),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.steps.rows.map((r) => r.name), ["① a", "② b", "③ c"]);
  assert.equal(s.steps.fragments, 2);
});
test("status cell keeps its small text in smalls", () => {
  const raw = rawWith([section("2. 단계별 결과", table(head6(), [[c("③ c", { nameText: "③ c" }), c("210"), c("0.04초"), c("189"), c("21"), c("오류 발생 오류 10.0%", { small: ["오류 10.0%"] })]]))]);
  const r = toScreen(raw).steps.rows[0];
  assert.equal(r.cells[4], "오류 발생");
  assert.deepEqual(r.smalls[4], ["오류 10.0%"]);
});
test("a fragment with a different head poisons the headers", () => {});
test("full-width body row: remainder line is lifted out, not a row", () => {
  // 본문 끝 줄: colSpan 6, 글자 「나머지 2개 단계: 모두 정상」
});
test("merged body cell keeps the cell count", () => {});
test("meta: only 측정 식별 and the other-basis label are read", () => {
  const s = toScreen(rawWith([], { meta: [{ label: "측정 식별", value: "#D5C52E" }, { label: "대상 시스템", value: "http://10.1.2.3:8080" }] }));
  assert.equal(s.ident, "#D5C52E");
  assert.ok(!JSON.stringify(s).includes("10.1.2.3"));
});
test("absent sections are null", () => { const s = toScreen(rawWith([])); assert.equal(s.stats, null); assert.equal(s.setup, null); });
```
머리글·절 제목의 실제 낱말과 머리글 줄의 실제 모양은 `ui/src/print/components/StepCodeTable.tsx`·`ko.ts`를 **읽어** 맞춘다(위 테스트의 낱말은 그에 맞게 고친다 — 단언하는 구조는 그대로).

- [ ] **Step 2: 실패를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 3: `dom.mjs`를 구현한다.**
- [ ] **Step 4: 통과를 확인한다.**
- [ ] **Step 5: 되돌려 확인** — `leafHeaders`가 머리글 첫 줄만 DOM 순서로 읽게 바꿔 첫 테스트가, `joinFragments`가 첫 조각만 쓰게 바꿔 `joins_continued_fragments`가 실패하는지 보고 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify-print): 화면의 날것에서 표 만들기 (verify-print A1)`

---

### Task 8: 화면 뜨기·흐름·명령

**Files:**
- Create: `scripts/verify-print/src/extract.mjs`, `scripts/verify-print/src/cli.mjs`, `scripts/verify-print/run.mjs`, `scripts/verify-print/test/cli.test.mjs`
- Modify: `justfile`(`verify-print`)

**Interfaces:**
- Consumes: Task 2–7의 모든 것.
- Produces (`cli.mjs`):
  - `parseArgs(argv: string[]): { mode: "spawn"|"attach", controller?: string, runs: string[], out?: string, only?: string, controllerBin?: string, workerBin?: string, verifyBin?: string, uiDir?: string } | { usage: string }` — 인자: `--controller <주소>`, `--run <id>`(여러 번), `--out <폴더>`, `--only <시험 id>`(검증 도구로 넘긴다 — 개발·다시 재기용), `--controller-bin`, `--worker-bin`, `--verify-bin`, `--ui-dir`. `--run`이 있으면 `--controller`가 있어야 하고 그때 `mode: "attach"`. `--controller`만 있고 `--run`이 없으면 `{ usage }`. `spawn` 방식에서 `--controller-bin`·`--worker-bin`·`--verify-bin`·`--ui-dir` 가운데 빠진 것이 있으면 `{ usage }`(`just` 레시피가 넷을 다 준다). `attach` 방식에서는 `--only`를 받지 않는다. 주소는 `http://127.0.0.1:<포트>`·`http://localhost:<포트>`·`http://[::1]:<포트>`만. run id는 `/^[0-9A-HJKMNP-TV-Z]{26}$/i`. 어긋나면 `{ usage }`.
  - `screensFor(report): Array<{ kind: "standard"|"summary", basis: "steady"|"whole"|null, path: string }>` — `report.basis`가 있으면 넷(`?basis=steady`, `?basis=whole`, 각각 `&kind=summary`), 없으면 둘(R5). `path`는 `/runs/<id>/print…`에서 `<id>` 뒤 부분.
  - `main(argv): Promise<number>` — 종료 코드(R7).
  - `stageMessage(stage: "spawn"|"verify"|"read"|"browser"|"write", err: unknown): string`.
- Produces (`extract.mjs`):
  - `openBrowser(): Promise<{ readScreen(url: string, timeoutMs?: number): Promise<Screen|null>, close(): Promise<void> }>` — Chromium을 띄우고, 컨텍스트에 `route("**/*", …)`로 호스트가 `127.0.0.1`·`localhost`·`[::1]`이 아닌 요청을 `abort`한다. `readScreen`은 `page.goto(url)` → `page.waitForSelector('[data-layout-ready="true"]', { timeout: timeoutMs ?? 30000 })` → `page.evaluate`로 `RawScreen`(Task 7)을 떠 와 `toScreen`으로 `Screen`을 만든다. 시간 안에 준비되지 않으면 `null`(R6). 화면마다 새 `page`를 쓰고 닫는다.

흐름(`main`):
1. `parseArgs` — `{ usage }`면 글을 stderr에 찍고 2.
2. `withCleanup` 안에서: `spawn` 방식이면 임시 폴더(`fs.mkdtemp(os.tmpdir() + "/verify-print-")`)를 만들어 지우는 함수를 **맨 먼저** `scope.register`에 넘기고(거꾸로 내리므로 맨 끝에 지워진다), `startController`·`runVerify`에 `scope`를 넘긴다. 브라우저는 `openBrowser()` 앞에서 `scope.closed`를 보고(`true`면 `Error("끊김")`), 받은 바로 뒤에 `scope.register(() => browser.close())`로 넘긴다(띄우는 동안 신호가 왔으면 ③대로 그 자리에서 닫힌다). `runVerify` — 코드가 130이면 130(검증 도구가 Ctrl-C를 받아 끝난 것), 그 밖에 0·1이 아니면 2. `<out>/measure/raw.json`을 읽어 `cases[]`의 `id`·`run_id`·판정을 얻는다(없으면 2). run id가 없는 시험은 `note: "run 없음"`(R9).
3. run마다(run마다 `seen`을 새로 만든다): `GET <base>/api/runs/<id>`와 `GET <base>/api/runs/<id>/report` — 200이 아니거나 JSON이 아니면 `note: "run을 읽지 못함"`. `outOfScope`가 사유를 주면 `note: "이 검사의 범위 밖(<사유>)"`. 아니면 `screensFor`마다 리포트를 **그 기준 인자로 다시 받아**(`?basis=…`) `readScreen` → `null`이면 `opened: false`, 아니면 `checkScreen`.
4. 시험마다 `expectedBranches(caseId)` 가운데 그 시험의 화면들에서 `seen`에 없는 것을 `waited`에 「<시험 id>: <갈래>」로 넣는다.
5. `summarize` → `print-report.html`·`print-raw.json`을 `<out>`에 쓰고, 터미널에 `terminalLine`·측정 검증의 요약 줄·「보고서: <경로>」를 찍는다(경로는 `--out`에 준 글자 그대로이거나 기본값의 상대 경로 — 절대 경로로 바꾸지 않는다). `pass`면 0, 아니면 1.

끊긴 뒤에는 조용히 끝낸다: `main`은 run마다 그 앞에서, 그리고 5번의 결과를 쓰기 앞에서 `scope.closed`를 보고 `true`면 보고서를 쓰지도, 요약 줄·단계 글(`stageMessage`)을 찍지도 않고 돌아간다(종료 코드는 `withCleanup`이 130으로 낸다). 내리기가 컨트롤러·브라우저를 내린 탓에 난 실패를 「run을 읽지 못함」이나 「컨트롤러를 띄우지 못함」으로 적지 않기 위해서다. `Error("끊김")`도 단계 글로 찍지 않는다.

`<out>`의 기본값은 `verify-print-report/<UTC yyyyMMdd-HHmmss>`(리포 루트 기준 — 검사기는 `process.cwd()`가 리포 루트라고 보고, `just` 레시피가 그렇게 부른다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `test/cli.test.mjs`

```js
test("parseArgs: spawn mode when the four paths are given", () => {
  assert.equal(parseArgs(["--controller-bin", "a", "--worker-bin", "b", "--verify-bin", "c", "--ui-dir", "d"]).mode, "spawn");
});
test("parseArgs: --run needs --controller", () => {
  assert.ok(parseArgs(["--run", "01M9DPMZ4M30YGTH0ETJD5C52E"]).usage);
});
test("parseArgs: attach mode", () => {
  const a = parseArgs(["--controller", "http://127.0.0.1:8099", "--run", "01M9DPMZ4M30YGTH0ETJD5C52E", "--run", "01M9DPN2Z7Z9NTWHTA0XVP6ER9"]);
  assert.equal(a.mode, "attach"); assert.equal(a.runs.length, 2);
});
test("parseArgs: only loopback controllers", () => {
  for (const u of ["http://10.0.0.5:8080", "https://example.com", "http://127.0.0.1.evil.com:80", "ftp://127.0.0.1:1"]) {
    assert.ok(parseArgs(["--controller", u, "--run", "01M9DPMZ4M30YGTH0ETJD5C52E"]).usage, u);
  }
});
test("parseArgs: run id must be a ULID", () => {
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1", "--run", "../../etc/passwd"]).usage);
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1", "--run", "01M9DPMZ4M30YGTH0ETJD5C52"]).usage);
});
test("parseArgs: unknown flag is a usage error", () => { assert.ok(parseArgs(["--nope"]).usage); });
test("parseArgs: --controller alone, or spawn mode without the four paths, is a usage error", () => {
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1"]).usage);
  assert.ok(parseArgs(["--controller-bin", "x"]).usage);
});
test("stageMessage never echoes the error text", () => {
  const e = Object.assign(new Error("ENOENT: no such file, open '/Users/someone/secret/raw.json'"), { code: "ENOENT" });
  const m = stageMessage("read", e);
  assert.ok(!m.includes("/Users") && !m.includes("secret"));
  assert.ok(m.includes("결과를 읽지 못함") && m.includes("ENOENT"));
});
test("screensFor: two without a basis block, four with", () => {
  assert.deepEqual(screensFor({}).map((s) => s.path), ["/print", "/print?kind=summary"]);
  assert.deepEqual(screensFor({ basis: { selected: "steady" } }).map((s) => s.path), [
    "/print?basis=steady", "/print?kind=summary&basis=steady", "/print?basis=whole", "/print?kind=summary&basis=whole",
  ]);
});
```

- [ ] **Step 2: 실패를 확인한다.**
- [ ] **Step 3: `cli.mjs`·`run.mjs`를 구현한다.** `run.mjs`는 `process.exit(await main(process.argv.slice(2)))` 한 줄. `main`은 단계마다 던져진 오류를 잡아 **정해 둔 글**만 찍고 2를 돌려준다 — 「컨트롤러를 띄우지 못함」·「검증 도구가 실패함」·「결과를 읽지 못함」·「브라우저를 띄우지 못함」·「보고서를 쓰지 못함」(+ 있으면 오류 코드 `e.code`만). `e.message`·`e.stack`은 찍지 않는다(Node·Playwright의 오류 글에는 절대 경로가 들어 있다 — R34). 단계 이름 → 글의 표는 `stageMessage(stage: string, err: unknown): string`으로 내보낸다.
- [ ] **Step 4: `extract.mjs`를 구현한다.** `page.evaluate` 안에서는 판단을 하지 않고 `RawScreen`을 떠 오기만 한다. 화면의 구조는 아래 파일을 읽고, **실제 화면을 열어** 확정한다(구현 중 실측 확정 — 이 plan은 선택자를 못박지 않는다):
  - `ui/src/print/components/ReportHeader.tsx`(`.p-meta`·`.p-meta-basis`의 라벨–값 칸), `VerdictSection.tsx`(`.p-vbox-big`·`.p-vbox-sub`), `KpiGrid.tsx`(지표 칸), `StepCodeTable.tsx`·`StatsPrintTable.tsx`·`SpeedBandTable.tsx`·`SetupPrintTable.tsx`·`TableNotes.tsx`, 그리고 `ui/src/print/PrintDocument.tsx`·`ui/src/print/PagedDocument.tsx`(쪽 `.p-page`, 블록 `.p-block--<id>`).
  - 측정용 사본(`data-measure`가 붙은 숨은 시트)이 DOM에 남아 있으면 뜨지 않는다 — `.p-page` 안의 것만.
  - 화면 위의 도구 줄(주소가 든 `<code>`)은 뜨지 않는다. 「대상 시스템」 값은 `meta`에 딸려 오지만 `toScreen`이 버린다(Task 7) — 그래도 `RawScreen`을 파일·터미널에 쓰지 않는다(R34).

- [ ] **Step 5: `justfile`에 `verify-print`를 더한다**

```just
# 인쇄 숫자 맞대기. 뒤에 붙인 인자는 검사기로 넘어간다(예: just verify-print --only steps).
verify-print *ARGS:
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    cd ui && pnpm install --frozen-lockfile && pnpm build
    cd scripts/verify-print && pnpm install --frozen-lockfile && pnpm exec playwright install chromium
    node scripts/verify-print/run.mjs --controller-bin "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --verify-bin "$(pwd)/target/release/handicap-verify" --ui-dir "$(pwd)/ui/dist" {{ARGS}}
```

- [ ] **Step 6: 단위 테스트 통과를 확인한다** — Run: `just verify-print-test`.
- [ ] **Step 7: 라이브로 한 시험을 돌린다** — orchestrator가 디스패치 전에 `cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify`·`cd ui && pnpm build`·`cd scripts/verify-print && pnpm exec playwright install chromium`을 미리 돌려 둔다(찬 릴리즈 빌드와 내려받기가 시간 한도를 넘지 않게). Run(단일 foreground, 600000ms): `just verify-print --only steps --out <스크래치 폴더>/vp-steps`
  Expected: 종료 코드 0, 「인쇄 숫자: 13 / 13 묶음 일치」(표준판 8 + 요약판 5), 보고서 파일. 숫자가 다르면 멈추고 어긋난 묶음의 덧말을 그대로 보고한다 — **검사기의 규칙이나 기대값을 화면에 맞춰 고치지 않는다**(어느 쪽이 틀렸는지는 orchestrator가 판단한다).
- [ ] **Step 8: 남은 프로세스가 없는지 본다** — Run: `pgrep -fl "verify-print.db"`(띄운 컨트롤러와 그 부하기의 인자에 든 DB 이름 — 부하기 인자에 없으면 띄우기 전후의 `pgrep -f target/release/worker` 줄 수를 견준다), `pgrep -fl "handicap-verify --controller"` → 출력 없음. 임시 폴더 `verify-print-*`가 `$TMPDIR`에 남지 않았는지.
- [ ] **Step 9: 커밋** — `feat(verify-print): 화면 읽기와 just verify-print (verify-print A1)`

---

### Task 9: 전체 인쇄 판 실측과 문서

orchestrator가 직접 한다(구현자에게 넘기지 않는다 — 실측과 판단이다).

**Files:**
- Modify: `docs/dev/measurement-verification.md`(「인쇄 숫자」 절), `crates/verify/CLAUDE.md`(한 줄), 필요하면 Task 2–8의 파일(실측이 드러낸 결함 — 테스트를 먼저 더해 고치고, 최종 리뷰가 그 고침도 본다)

- [ ] **Step 1: 인쇄 판 전체를 돌린다** — `just verify-print --out <스크래치>/vp-full-1`(10분을 넘을 수 있다 — background로 돌리고 그동안 다른 `cargo`를 돌리지 않는다). 종료 코드·터미널 줄·길이·묶음 수·칸 수·「나오지 않은 갈래」를 적는다. 불일치가 있으면 그 화면을 직접 열어 종이의 글자와 리포트 값을 눈으로 견줘 **어느 쪽이 틀렸는지** 가른다: 검사기가 틀렸으면 테스트를 먼저 더해 고치고, 인쇄 화면이 틀렸으면 멈추고 사용자에게 보고한다(이 조각은 `ui/src`를 고치지 않는다).
- [ ] **Step 2: 다섯 번 돌려 인쇄 판정이 매번 같은지 본다**(spec §5, 한 번씩 background로). 측정 검증 줄이 어긋난 실행이 있으면 그대로 적는다.
- [ ] **Step 3: 되돌려 확인 셋(spec §5 US4 ①②③)** — `ui/src`의 임시 수정은 Edit 도구가 아니라 스크래치의 python 스크립트로 한다(커밋된 뒤라 tdd-guard가 Edit을 막고 prettier 훅이 파일을 다시 맞춘다). 수정 → `cd ui && pnpm build` → 실행 → `git checkout`이 아니라 같은 스크립트의 되돌리기로 원복 → `git diff --quiet ui/src`·`git status --porcelain`이 비었는지 → `pnpm build`를 다시 한다.
  - ① `ui/src/print/statsTable.ts`에서 p95 칸의 값에 1을 더하게 바꾼다(내림 ↔ 반올림 바꾸기는 나머지가 500µs 미만이면 글자가 안 바뀐다 — 늘 글자가 바뀌는 수정을 쓴다). `just verify-print --only steps` → 「응답 시간 통계 표」 불일치·종료 코드 1.
  - ② 통계 절을 그리지 않게 바꾼다 → 「응답 시간 통계 표」 불일치(절이 없음)·종료 코드 1.
  - ③ 워크트리의 컨트롤러를 빈 포트에 직접 띄우고(`lsof`로 포트가 비었는지 읽은 뒤, 스크래치의 DB로) `node scripts/verify-print/run.mjs --controller <주소> --run 01ARZ3NDEKTSV4RRFFQ69G5FAV`(없는 id) → 「run을 읽지 못함」·종료 코드 1. 끝나면 내가 띄운 컨트롤러만 내린다(`pkill -f "controller --db <그 DB 경로>"`).
- [ ] **Step 4: Ctrl-C로 끊어 본다** — 인쇄 판을 돌리다 run이 도는 중(시작 뒤 60초쯤)에 SIGINT → 종료 코드 130, `pgrep -fl "verify-print.db"`·`pgrep -fl "handicap-verify --controller"` 출력 없음, `pgrep -f target/release/worker`의 줄 수가 돌리기 전과 같다.
- [ ] **Step 5: 전체 판이 그대로인지 본다** — `just verify-measurement --out <스크래치>/vm` → 줄 수 1194.
- [ ] **Step 6: 보고서 모양을 잰다** — `print-report.html`을 폭 718px(인쇄 규칙)·1,280px에서 열어 넘친 칸 0을 잰다.
- [ ] **Step 7: 문서를 쓴다** — `docs/dev/measurement-verification.md`에 「인쇄 숫자」 절: 쓰는 법(`just verify-print`·`--only`·`--run`), 맞대는 것(spec §3.3의 A1 몫), 보지 않는 것(spec §4 + A2의 몫), Step 1–6의 실측 값(명령과 함께, ≈ 없이). `crates/verify/CLAUDE.md`에 한 줄: 인쇄 판(`--suite print`)은 `suite()`의 `match` 갈래로 만들고 `just verify-print`만 쓴다.
- [ ] **Step 8: 커밋** — `docs(verify): 인쇄 숫자 맞대기 쓰는 법과 실측 (verify-print A1)`
