# verify-tools 조각 C — 보고서의 표 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 도구 견주기 판의 보고서(`report.html`)에 요약·「도구별 응답 시간의 정의」 표·시험마다의 「도구 견주기」 표를 그려 US1·US2가 보고서에서 보이게 한다.

**Architecture:** 그리는 코드는 새 파일 `crates/verify/src/report_tools.rs`에 모으고 `report.rs`의 `render_html`이 도구 견주기 판일 때만 세 자리에서 부른다. 자료(`CaseTools`·`ToolRow`)에는 그리기에 필요한 칸 둘만 더한다(줄의 무리 · 도착 수 고정 여부). `raw.json`은 바뀌지 않는다.

**Tech Stack:** Rust(`crates/verify`만), 표본 확인은 Playwright(오케스트레이터가 직접).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-10-verify-tools-design.md` — 이 조각은 R18b · R24의 「보고서 읽는 법」 · §7 · §8의 조각 C 줄 · §9.

**목업(시각 기준, 사용자 결정 2026-12-11 = 안 A):** `docs/superpowers/mockups/2026-12-10-verify-tools-report.html`의 「안 A · 도구를 열로」. 모든 brief에 이 파일을 함께 넘기고 「CSS·표 모양·글은 목업 그대로, 아래 『목업과 다르게 하는 것』만 예외」라고 적는다.

## Global Constraints

- 바꾸는 곳은 `crates/verify`와 문서뿐이다. 엔진·워커·컨트롤러·proto·DB·`ui/src`·`justfile`은 건드리지 않는다.
- 전체 판·짧은 판·인쇄 판의 `report.html`은 **한 글자도 바뀌지 않는다**(spec 비목표). 새 CSS도 도구 견주기 판에만 싣는다.
- `raw.json`의 열쇠·값은 바뀌지 않는다(R19는 조각 A·B에서 끝났다).
- 새 크레이트를 더하지 않는다. `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다(`just verify-measurement-deps`).
- 보고서에 경로·호스트 이름·사용자 이름·절대 시각·도구가 낸 글자를 싣지 않는다. 바깥에서 온 글자(판 번호·사유)는 모두 `esc`를 거친다.
- k6·JMeter의 칸에 「일치·불일치」를 붙이지 않는다. 「가장 큼」을 「덜 정확하다」고 적지 않는다(spec 「하면 안 되는 것」).
- 허용 폭·표시 여유·시험 조건은 바꾸지 않는다. 실측이 어긋나면 덮지 말고 멈춰 보고한다.
- 인쇄 폭(718px)에서 넘치지 않는다 — 세 도구의 값이 모두 60초대인 줄에서도.
- 커밋·게이트 명령에 파이프를 붙이지 않는다. `--no-verify` 금지. 테스트 뒷정리는 적어 둔 pid만 죽인다.

## 목업과 다르게 하는 것 (내가 정함 — 틀리면 고친다)

1. **낱말**: 목업의 「응답 머리까지」는 기존 보고서·줄 이름과 같게 「헤더까지」로 쓴다 — 바꾸는 곳은 소제목(`응답 시간 — 헤더까지`)과 정의 표의 줄 이름(`헤더까지`) 둘뿐이다. 정의 표 칸 안에서 뜻을 푸는 글(「응답 머리를 받을 때까지」·「응답 머리를 쓰기 직전까지」)은 목업 그대로 둔다.
2. **요약 상자의 글**: 목업의 「모두 「응답 머리까지」 줄이다」는 그 실행의 사실이라 싣지 않는다. 「(위 260 / 260 항목 일치)」도 뺀다(같은 수가 바로 위 판정 상자에 있다).
3. **`arrival` 덧말**: 목업의 「「응답 없음」 2건」은 수를 뺀다(수는 표의 「응답 없음(상태 0)」 줄에 있다). 「(Handicap·k6는 20)」은 「(Handicap·k6는 슬롯 수까지)」로 쓴다(슬롯 수는 시험 조건 글에 있다).
4. **절의 자리**: 요약은 판정 상자 바로 뒤, 「도구별 응답 시간의 정의」와 「도구 견주기 — 시험별」은 「시험별 상세」 뒤·「측정 정의」 앞에 이 차례로 둔다.
5. **「실행 실패」 낱말**(roadmap §B129 (0)에서 넘어옴): 도구 줄의 수는 지금처럼 `RunState::Failed`인 (도구, 시험)을 센다(Handicap 포함, `all_pass`가 보는 것과 같다). 글자만 `실행 실패 N건` → `(도구, 시험) 실행 실패 N건`으로 바꿔 앞 요약 줄의 「실행 실패 N건」(시험 수)과 다른 수임을 드러낸다. 요약 표의 도구별 「실행 실패」 칸의 합이 이 N과 같다.
6. **깨어남 지연의 단위**: 목업은 `p99.9 12,345µs`인데 기존 보고서의 글자와 같게 `micros_text`로 쓴다(`12.345ms`).
7. **시험 머리의 꼴**: 목업은 맨 `<h4>`에 전역 `h4` 규칙을 쓰는데, 기존 「시험별 상세」의 `<h4>`를 건드리지 않도록 `<h4 class="tools">`와 `h4.tools { margin:22px 0 4px; font-size:14px; }`로 쓴다(보이는 모양은 목업과 같다).
8. **정의 표에 줄 하나 더**(spec §3 「다르다는 것을 그 시험의 표와 정의 표에 적는다」 — 목업에 빠져 있었다): 「맞댄 정답 구간」 줄 앞에 `초당 도착 수 고정 시험` 줄 — Handicap `슬롯 수까지 동시에 · 연결 재사용` / k6 `슬롯 수까지 동시에 · 연결 재사용` / JMeter `요청마다 새 연결 · 동시에 도는 수의 상한 없음 · 일정이 끝나면 진행 중인 요청을 끊음`.

## Review Focus

1. 도구가 하나도 돌지 않은 판(둘 다 「돌리지 않음」) — 요약 상자는 「견줄 수 없음」, 시험별 표는 Handicap 칸만 차고 나머지는 `—`, 표시 칸은 「견줄 수 없음」이어야 한다(Task 2·3의 테스트).
2. 한 도구가 그 시험에서 실행 실패 — 그 도구의 실행 줄에 사유가 보이고 표의 그 열은 `—`, 다른 도구의 값은 그대로 보여야 한다(Task 3).
3. 세 도구가 모두 60초대 값 — 718px에서 넘치지 않아야 한다(Task 4 실측).
4. 사유·판 번호에 `<`·`&`가 든 경우 — 그대로 꼴이 되지 않아야 한다(Task 2·3의 테스트).
5. 다른 판의 보고서 — 도구 견주기의 CSS·절이 한 글자도 섞이지 않아야 한다(Task 2의 테스트).

---

### Task 1: 줄의 무리와 도착 수 고정 표시

**Files:**
- Modify: `crates/verify/src/tools.rs`(`ToolRow`·`build_rows`), `crates/verify/src/driver.rs`(`CaseTools`·그것을 만드는 자리)
- Test: `crates/verify/tests/tools_test.rs`, `crates/verify/tests/report_test.rs`(`raw_json_tools_shape`), `ToolRow {`·`CaseTools {`를 손으로 만드는 테스트 모두(`grep -rn 'ToolRow {\|CaseTools {' crates/verify`로 찾는다)

**Interfaces:**
- Produces:
  - `pub enum RowGroup { Count, Body, Header }`(`Clone, Copy, Debug, PartialEq, Eq`) — `tools.rs`
  - `ToolRow`에 `pub group: RowGroup`
  - `impl ToolRow { pub fn short_label(&self) -> &str }` — `Body`·`Header` 줄은 `label`에서 `"본문까지 "`·`"헤더까지 "`를 뗀 나머지(`"최소"`…), `Count` 줄과 그 머리글자로 시작하지 않는 `label`은 `label` 그대로(`strip_prefix(..).unwrap_or(label)`)
  - `CaseTools`에 `pub open_model: bool` — 그 시험의 부하가 `Load::Rate`이면 `true`(JMeter가 `OpenModelThreadGroup`으로 건다)

- [ ] **Step 1: 실패하는 테스트** — `crates/verify/tests/tools_test.rs`에 더한다(`Side`를 만드는 도우미 `count_pair`가 거기 있다).

```rust
#[test]
fn rows_carry_their_group_and_short_label() {
    let rows = build_rows(&count_pair(10, 10, 10), true);
    let groups: Vec<RowGroup> = rows.iter().map(|r| r.group).collect();
    assert_eq!(groups.iter().filter(|g| **g == RowGroup::Body).count(), 7);
    assert_eq!(groups.iter().filter(|g| **g == RowGroup::Header).count(), 7);
    assert!(groups.windows(2).all(|w| (w[0] as u8) <= (w[1] as u8)), "무리는 건수 → 본문까지 → 헤더까지 차례");
    let body_min = rows.iter().find(|r| r.label == "본문까지 최소").unwrap();
    assert_eq!((body_min.group, body_min.short_label()), (RowGroup::Body, "최소"));
    let count = &rows[0];
    assert_eq!((count.group, count.short_label()), (RowGroup::Count, "요청 수"));
}
```

- [ ] **Step 2: 돌려서 실패를 본다** — `cargo test -p handicap-verify rows_carry_their_group` → 컴파일 실패(`RowGroup` 없음).
- [ ] **Step 3: 구현** — `RowGroup`·`group`·`short_label`을 더하고 `build_rows`가 줄을 만들 때 무리를 넣는다(글자를 다시 읽어 무리를 정하지 않는다 — `make_row`가 무리를 인자로 받는다). `case_tools(order, runs)`의 시그니처는 그대로 두고 그 안에서 `open_model: false`로 만든다(`tests/tools_run_test.rs`의 호출 여섯 곳은 고치지 않는다). 판 루프의 `last.tools = Some(case_tools(full_order, tool_runs));`(`grep -n 'case_tools(full_order' crates/verify/src/driver.rs`) 한 곳에서 만든 뒤 `open_model = matches!(load_of(&spec.profile), Some(Load::Rate { .. }))`로 채운다. 손으로 만드는 테스트의 새 칸: `report_test.rs`의 `tools_case`는 `open_model: false`, `row_of`는 `label`의 머리글자로 무리를 정한다(`본문까지 ` → `Body`, `헤더까지 ` → `Header`, 그 밖 → `Count` — 테스트 도우미에서만 쓰는 편의다. production은 글자로 무리를 정하지 않는다). `open_model`이 `arrival`에서 참인 것은 Task 6 Step 1의 실제 보고서에서 덧말로 본다.
- [ ] **Step 4: `raw.json`이 그대로인지** — `report_test.rs`의 `raw_json_tools_shape`에 한 줄 더한다: 줄 객체의 열쇠가 정확히 `cells`·`handicap_largest`·`label`·`unit` 넷, 시험 `tools` 객체의 열쇠가 정확히 `order`·`rows`·`runs` 셋.
- [ ] **Step 5: 돌린다** — `cargo test -p handicap-verify` → 모두 통과.
- [ ] **Step 6: 커밋** — `feat(verify-tools): 줄의 무리·도착 수 고정 표시 (verify-tools C)`

### Task 2: 요약 · 정의 표 · 한계 글 · 도구 줄 낱말

**Files:**
- Create: `crates/verify/src/report_tools.rs`
- Modify: `crates/verify/src/lib.rs`(`pub mod report_tools;`), `crates/verify/src/report.rs`(`render_html`·`tools_line`·도우미 공개 범위)
- Test: `crates/verify/tests/report_test.rs`의 `mod tools_output`

**Interfaces:**
- Consumes: Task 1의 `RowGroup`·`open_model`(이 task는 쓰지 않지만 테스트 도우미가 채운다)
- Produces(`report_tools.rs`, 모두 `pub(crate)`):
  - `const TOOLS_STYLE: &str` — 목업 `<style>`의 덧붙인 규칙 가운데 `.verdict.tools`·`.chip.big`·`tr.mk td`·`td.na`·`table.runs`·`table.ta`·`table.defs`·`code` 줄(목업의 `EXTRA`에서 그대로 옮긴다)과 `h4.tools { margin:22px 0 4px; font-size:14px; }`(목업의 `h4` 규칙을 이 이름으로). `h1.opt`·`.pick`·`body > .note`·`table.tb`·`table.tc`는 목업 전용이라 옮기지 않는다
  - `fn summary_html(r: &SuiteResult) -> String` — `<h3>도구 견주기 요약</h3>` + 표 + 상자
  - `fn defs_html(r: &SuiteResult) -> String` — `<h3>도구별 응답 시간의 정의</h3>` + 표
  - `fn limits_text() -> &'static str`
  - `fn largest_counts(r: &SuiteResult) -> (usize, usize)` — (따진 줄, 표시가 붙은 줄). `tools_line`도 이것을 쓴다(같은 수를 두 곳에서 세지 않는다)
- `report.rs`: `esc`·`micros_text`를 `pub(crate)`로. `render_html`은 `r.suite == Suite::Tools`일 때만 ① `<style>` 끝에 `TOOLS_STYLE` ② 판정 상자 뒤에 `summary_html` ③ 「시험별 상세」 뒤에 `defs_html`(Task 3이 그 뒤에 시험별 표를 잇는다) ④ 한계 목록에서 조각 A·B의 두 줄(「…raw.json의 tools에 있다」와 도구 줄)을 빼고 `limits_text()` 한 줄을 넣는다.

**글(그대로 쓴다):**

- 요약 표 머리글: `도구` · `상태` · `돌린 시험` · `실행 실패`. 줄은 Handicap(상태 = `r.version`) · k6 · JMeter 차례로 늘 셋이다(`ALL_TOOLS`를 돈다). `r.tools`에 없는 도구는 사유 없는 `<span class="chip skip">돌리지 않음</span>`(실제 판에서는 둘 다 늘 `r.tools`에 있다 — 테스트 도우미만 하나를 넣는다). 도구의 상태 = 판 번호, 판 전체 돌리지 않음이면 `<span class="chip skip">돌리지 않음</span> {사유}`. 「돌린 시험」 = 그 도구의 `RunState::Ran` 수, 「실행 실패」 = `RunState::Failed` 수.
- 상자(`<div class="verdict tools">`): 큰 글자 = `{표시} / {따진}줄`, 따진 줄이 0이면 `견줄 수 없음`. 글 = `<b>Handicap의 차이가 가장 큰 줄</b>(견준 {따진}줄 가운데). 이 표시는 볼 곳을 가리킬 뿐 Handicap의 판정을 바꾸지 않는다 — 차이에는 도구마다 다른 정의가 함께 들어 있다(아래 「도구별 응답 시간의 정의」).` 따진 줄이 0이면 글 = `견줄 다른 도구가 끝까지 돈 시험이 없어 Handicap의 차이가 가장 큰 줄을 따지지 않았다.`
- 정의 표: 목업의 `table.defs`에 「목업과 다르게 하는 것」 1·8을 반영한 것(줄 일곱: 본문까지 · 헤더까지 · 새 연결의 첫 요청 · 값의 자릿수 · 백분위 계산 · 초당 도착 수 고정 시험 · 맞댄 정답 구간). 열은 늘 셋이다. 머리글의 판 번호는 실제 값(`Handicap {r.version}` · `k6 {판 번호}` · `JMeter {판 번호}`), 돌리지 않은 도구(`r.tools`에 없는 도구 포함)는 `k6 (돌리지 않음)`.
- 한계 글: `도구 견주기에서 이 결과만으로 판단할 수 없는 것: 한 PC에서 한 번 돌린 결과다 · 정답 서버도 같은 PC에서 돈다 · k6·JMeter의 차이에는 허용 폭이 없다(일치·불일치를 붙이지 않는다) · 차이에는 도구마다 다른 정의가 함께 들어 있다 · 부하를 만드는 힘(최대 초당 요청 수)은 재지 않았다 · 여러 스텝 시나리오는 견주지 않았다.`
- `tools_line`: 끝을 `· 실행 실패 {n}건` → `· (도구, 시험) 실행 실패 {n}건`.

- [ ] **Step 1: 실패하는 테스트** — `mod tools_output`에 더한다(도우미 `tools_suite`·`two_tool_cases`·`k6_ran`·`k6_missing`은 있다).

```rust
#[test]
fn tools_report_has_summary_and_definitions() {
    let r = tools_suite(two_tool_cases(), k6_ran());
    let html = render_html(&r);
    let pos: Vec<usize> = [
        "<h3>도구 견주기 요약</h3>",
        "<h3>시험별 요약</h3>",
        "<h3>시험별 상세</h3>",
        "<h3>도구별 응답 시간의 정의</h3>",
        "<h3>측정 정의</h3>",
    ]
    .iter()
    .map(|h| html.find(h).unwrap_or_else(|| panic!("{h} 없음")))
    .collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
    assert!(html.contains("<div class=\"big\">1 / 1줄</div>"));
    assert!(html.contains("<th class=\"l\">k6 2.4.0</th>"));
    assert!(html.contains("<code>http_req_waiting</code>"));
    assert!(html.contains("도구 견주기에서 이 결과만으로 판단할 수 없는 것: 한 PC에서 한 번 돌린 결과다"));
    assert!(!html.contains("raw.json의 tools"));
    assert!(!html.contains(&tools_line(&r).unwrap()));
}

#[test]
fn tools_summary_counts_runs_per_tool() {
    // two_tool_cases: fixed = 둘 다 돌림, spread = Handicap 돌림 · k6 실행 실패
    let r = tools_suite(two_tool_cases(), k6_ran());
    let html = render_html(&r);
    assert!(html.contains("<tr><td>Handicap</td><td class=\"l\">0.19.0</td><td>2</td><td>0</td></tr>"));
    assert!(html.contains("<tr><td>k6</td><td class=\"l\">2.4.0</td><td>1</td><td>1</td></tr>"));
    assert!(tools_line(&r).unwrap().ends_with("(도구, 시험) 실행 실패 1건"));
}

#[test]
fn tools_summary_without_any_other_tool() {
    let mut cases = two_tool_cases();
    for c in &mut cases {
        let t = c.tools.as_mut().unwrap();
        t.runs.retain(|run| run.kind == ToolKind::Handicap);
        t.order.retain(|k| *k == ToolKind::Handicap);
        for row in &mut t.rows {
            row.cells.retain(|cell| cell.tool == ToolKind::Handicap);
            row.handicap_largest = None;
        }
    }
    let r = with_tools(tools_suite(cases, k6_missing()), vec![k6_missing(), jmeter_missing()]);
    let html = render_html(&r);
    assert!(html.contains("<div class=\"big\">견줄 수 없음</div>"));
    assert_eq!(html.matches("<span class=\"chip skip\">돌리지 않음</span> PATH에서 찾지 못함").count(), 2);
    assert!(html.contains("<th class=\"l\">k6 (돌리지 않음)</th>"));
    assert!(html.contains("<th class=\"l\">JMeter (돌리지 않음)</th>"));
}

#[test]
fn other_suites_carry_no_tools_markup() {
    let full = render_html(&simple());
    for needle in ["table.ta", "verdict.tools", "도구 견주기 요약", "도구별 응답 시간의 정의"] {
        assert!(!full.contains(needle), "{needle}");
    }
}

#[test]
fn tools_summary_escapes_version() {
    let status = ToolStatus { kind: ToolKind::K6, version: Some("<b>&".to_string()), skipped: None };
    let html = render_html(&tools_suite(two_tool_cases(), status));
    assert!(html.contains("<tr><td>k6</td><td class=\"l\">&lt;b&gt;&amp;</td>"));
    assert!(html.contains("<th class=\"l\">k6 &lt;b&gt;&amp;</th>"));
    assert!(!html.contains("<b>&"));
}
```

`simple()`의 판 번호가 `0.19.0`인지는 `html_has_all_sections`가 이미 못박고 있다. `two_tool_cases`의 줄 수(표시 1 · 따진 1)가 위 기대와 다르면 **테스트의 기대를 자료에 맞추지 말고** 먼저 `largest_counts`의 뜻(따진 줄 = `handicap_largest`가 `Some`인 줄)과 맞는지 따진다.

- [ ] **Step 2: 돌려서 실패를 본다** — `cargo test -p handicap-verify --test report_test tools_` → 새 테스트 가운데 `tools_report_has_summary_and_definitions`·`tools_summary_counts_runs_per_tool`·`tools_summary_without_any_other_tool`·`tools_summary_escapes_version` 넷이 실패한다. `other_suites_carry_no_tools_markup`은 구현 전에도 통과한다(회귀 가드 — Step 5에서 되돌려 확인한다).
- [ ] **Step 3: 기존 테스트를 고친다** — `tools_report_text`에서 「raw.json의 tools」와 `tools_line` 포함 단언 두 줄을 지운다(위 새 테스트가 반대를 본다). `tools_line`의 글자를 통째 못박은 `assert_eq!` 둘(`tools_line_variants` 안)은 새 글자로 고치고, `ends_with("실행 실패 2건")` 둘은 새 글자에서도 통과하므로 `ends_with("(도구, 시험) 실행 실패 2건")`으로 좁힌다(`grep -n '실행 실패' crates/verify/tests/*.rs`로 남은 곳을 다시 훑는다). `main.rs`가 터미널에 찍는 줄을 못박은 테스트가 있으면 함께.
- [ ] **Step 4: 구현** — 위 Interfaces·글대로.
- [ ] **Step 5: 되돌려 확인** — ① `render_html`에서 `Suite::Tools` 조건을 잠깐 `true`로 바꾸면 `other_suites_carry_no_tools_markup`이 실패 ② 요약 표의 판 번호에서 `esc`를 빼면 `tools_summary_escapes_version`이 실패. 본 뒤 되돌린다.
- [ ] **Step 6: 돌린다** — `cargo test -p handicap-verify` → 모두 통과. `cargo clippy -p handicap-verify --all-targets -- -D warnings` → 경고 없음.
- [ ] **Step 7: 커밋** — `feat(verify-tools): 보고서의 도구 견주기 요약·정의 표 (verify-tools C)`

### Task 3: 시험마다의 「도구 견주기」 표

**Files:**
- Modify: `crates/verify/src/report_tools.rs`, `crates/verify/src/report.rs`(`render_html` — `defs_html` 바로 뒤에 `cases_html`), 필요하면 `report.rs`의 `stall_note_text` 등 도우미 공개 범위
- Test: `crates/verify/tests/report_test.rs`의 `mod tools_output`

**Interfaces:**
- Consumes: Task 1의 `ToolRow::group`·`short_label()`·`CaseTools::open_model`, Task 2의 `esc`·`micros_text`
- Produces: `pub(crate) fn cases_html(r: &SuiteResult) -> String` — `<h3>도구 견주기 — 시험별</h3>` + 범례 + 시험마다 블록. `tools`가 `None`인 시험은 건너뛴다.

**모양(목업 안 A의 `case_block` 그대로):**

- 범례(`<p class="legend">`): `차이 = 도구의 값 − 정답 서버의 값. 정답은 도구마다 그 도구가 보낸 요청의 기록에서 따로 계산한다(도구마다 다른 실행이라 정답 값도 조금씩 다르다). 「가장 큼」 = 그 줄에서 Handicap의 차이가 다른 도구의 차이보다 정해 둔 여유 넘게 크다.`
- 시험 머리(`<h4 class="tools">`): `{번호}. {제목} <span class="meta" …>· {조건}</span>` — 번호는 「시험별 상세」와 같은 번호(판 안의 자리 + 1).
- `<p class="note">돈 차례: Handicap → k6 → JMeter</p>` — `order`의 `title()`을 ` → `로.
- 실행 표(`<table class="runs">`): 머리글 `도구` · `돈 차례` · `요청 수` · `새 연결 요청` · `깨어남 지연(그 도구가 도는 동안의 PC)`. 줄은 Handicap · k6 · JMeter 차례로 `runs`에 있는 도구만.
  - 돌림: `{n}번째` · 천 단위 쉼표 수 둘 · 깨어남 지연 글 = `p99.9 {micros_text(p999_us)}` + (바빴으면 ` · PC가 바빴다`) + (멈춤이 1번 이상이면 ` · 멈춤 {count}번(가장 긴 {micros_text(max_us)})`). `wake`가 `None`이면 `재지 않음`. 「바빴다」는 기존과 같은 `WakeDelay::busy(r.os) == Some(true)`.
  - 실행 실패·돌리지 않음: 뒤 세 칸을 합쳐(`colspan="3" class="l"`) `<span class="chip bad">실행 실패</span> <span class="meta">{사유}</span>` 또는 `<span class="chip skip">돌리지 않음</span> …`.
- `open_model`이고 `runs`에 JMeter가 있고 그 상태가 `Skipped`가 아니면 덧말: `<p class="pcnote">이 시험의 JMeter는 조건이 다르다: 요청마다 새 연결을 맺고(모든 값이 연결 맺는 시간을 품는다), 동시에 도는 수의 상한이 없으며(Handicap·k6는 슬롯 수까지), 일정이 끝나면 진행 중인 요청을 끊는다(그 요청은 「응답 없음」으로 센다).</p>`
- 견주기 표(`<table class="ta">`): 머리글 `줄` · `Handicap` · `k6` · `JMeter` · `표시`. 무리가 바뀔 때마다 소제목 줄 `<tr class="sub"><td colspan="5">…</td></tr>` — `건수` / `응답 시간 — 본문을 다 받을 때까지` / `응답 시간 — 헤더까지`. 줄 이름은 `short_label()`.
  - 값 칸: `<td><b>{차이}</b><br><span class="meta">{정답} → {값}</span></td>`. 글자는 기존 `fmt_value(v, unit)`·`fmt_diff_in_row(diff, unit, truth, measured)`로 만든다(새 서식 함수를 만들지 않는다).
  - 해당 없음: `<td class="na">해당 없음</td>`. 그 도구의 칸이 줄에 없으면(끝까지 돌지 못한 도구): `<td class="na">—</td>`.
  - 표시 칸: `Some(true)` → `<span class="chip big">가장 큼</span>`이고 그 `<tr>`에 `class="mk"`, `None` → `<span class="meta">견줄 수 없음</span>`, `Some(false)` → 빈 칸.
  - `rows`가 비면(Handicap도 끝까지 돌지 못함) 표 대신 `<p class="note">이 시험에서 끝까지 돈 도구가 없어 견줄 줄이 없다.</p>`.

- [ ] **Step 1: 실패하는 테스트**

```rust
fn tools_block(html: &str, n: usize) -> &str {
    let from = html.find("<h3>도구 견주기 — 시험별</h3>").unwrap();
    let rest = &html[from..];
    let start = rest.find(&format!("<h4 class=\"tools\">{n}. ")).unwrap();
    let end = rest[start + 4..].find("<h4 class=\"tools\">").map_or_else(|| rest.find("<h3>측정 정의</h3>").unwrap(), |e| start + 4 + e);
    &rest[start..end]
}

#[test]
fn tools_case_table_shows_three_tool_columns() {
    let html = render_html(&tools_suite(two_tool_cases(), k6_ran()));
    let b = tools_block(&html, 1);
    assert!(b.contains("<p class=\"note\">돈 차례: k6 → Handicap</p>"));
    assert!(b.contains("<tr><th>줄</th><th>Handicap</th><th>k6</th><th>JMeter</th><th>표시</th></tr>"));
    assert!(b.contains("<tr class=\"sub\"><td colspan=\"5\">응답 시간 — 본문을 다 받을 때까지</td></tr>"));
    // row_of: Handicap 1,000 → 1,412µs, k6 1,000 → 1,035µs
    assert!(b.contains("<tr class=\"mk\"><td>p99</td><td><b>+0.412ms</b><br><span class=\"meta\">1.000ms → 1.412ms</span></td><td><b>+0.035ms</b><br><span class=\"meta\">1.000ms → 1.035ms</span></td><td class=\"na\">—</td><td><span class=\"chip big\">가장 큼</span></td></tr>"));
    // 둘째 줄: k6 해당 없음, 표시 None
    assert!(b.contains("<td class=\"na\">해당 없음</td><td class=\"na\">—</td><td><span class=\"meta\">견줄 수 없음</span></td></tr>"));
    assert!(!b.contains("일치") && !b.contains("불일치"));
}

#[test]
fn tools_case_table_shows_failed_run_and_no_rows() {
    let html = render_html(&tools_suite(two_tool_cases(), k6_ran()));
    let b = tools_block(&html, 2);
    assert!(b.contains("<td>k6</td><td>1번째</td><td colspan=\"3\" class=\"l\"><span class=\"chip bad\">실행 실패</span> <span class=\"meta\">종료 코드 7</span></td>"));
    assert!(b.contains("<td>Handicap</td><td>2번째</td><td>100</td><td>4</td><td class=\"l\">재지 않음</td>"));
    assert!(b.contains("이 시험에서 끝까지 돈 도구가 없어 견줄 줄이 없다."));
}

#[test]
fn tools_run_line_shows_wake_delay_busy_and_stalls() {
    let mut cases = two_tool_cases();
    let limit = busy_p999_us("macos").expect("macOS는 실측이 있다");
    let t = cases[0].tools.as_mut().unwrap();
    t.runs[0].requests = 1_234_567;
    t.runs[0].wake = Some(WakeDelay { n: 1, p50_us: 1, p99_us: 1, p999_us: limit + 1, max_us: 9_000 });
    t.runs[0].stalls = Some(Stalls { limit_us: 5_000, count: 3, max_us: 123_456, numbered: None });
    let mut r = tools_suite(cases, k6_ran());
    r.os = "macos";
    let b_html = render_html(&r);
    let b = tools_block(&b_html, 1);
    assert!(b.contains("<td>1,234,567</td>"));
    assert!(b.contains(" · PC가 바빴다 · 멈춤 3번(가장 긴 123.456ms)</td>"));
}

#[test]
fn open_model_note_only_with_jmeter_on_rate_case() {
    let mut cases = two_tool_cases();
    cases[0].tools.as_mut().unwrap().open_model = true;
    let html = render_html(&tools_suite(cases, k6_ran()));
    assert!(!html.contains("이 시험의 JMeter는 조건이 다르다"), "JMeter가 돌지 않은 시험에는 없다");
    // 같은 시험에 JMeter 실행을 더하면 덧말이 나온다(블록 1에만).
    let mut cases = two_tool_cases();
    let t = cases[0].tools.as_mut().unwrap();
    t.open_model = true;
    t.order.push(ToolKind::JMeter);
    t.runs.push(run(ToolKind::JMeter, RunState::Ran));
    let html = render_html(&tools_suite(cases, k6_ran()));
    assert!(tools_block(&html, 1).contains("<p class=\"pcnote\">이 시험의 JMeter는 조건이 다르다: 요청마다 새 연결을 맺고"));
    assert!(!tools_block(&html, 2).contains("조건이 다르다"));
}

#[test]
fn failed_tool_column_is_dash_and_others_keep_values() {
    // k6가 실행 실패해 칸이 없고 Handicap의 값만 있는 줄(Review Focus 1·2).
    let mut cases = two_tool_cases();
    let t = cases[0].tools.as_mut().unwrap();
    t.runs[0].state = RunState::Failed("종료 코드 7".to_string());
    for row in &mut t.rows {
        row.cells.retain(|cell| cell.tool == ToolKind::Handicap);
        row.handicap_largest = None;
    }
    let html = render_html(&tools_suite(cases, k6_ran()));
    let b = tools_block(&html, 1);
    assert!(b.contains("<tr><td>p99</td><td><b>+0.412ms</b><br><span class=\"meta\">1.000ms → 1.412ms</span></td><td class=\"na\">—</td><td class=\"na\">—</td><td><span class=\"meta\">견줄 수 없음</span></td></tr>"));
    assert!(!b.contains("class=\"mk\""));
}

#[test]
fn tools_case_table_escapes_reason() {
    let mut cases = two_tool_cases();
    cases[1].tools.as_mut().unwrap().runs[0].state = RunState::Failed("<script>&".to_string());
    let html = render_html(&tools_suite(cases, k6_ran()));
    assert!(html.contains("&lt;script&gt;&amp;"));
    assert!(!html.contains("<script>&"));
}
```

`Stalls`·`WakeDelay`의 칸 이름은 `crates/verify/src/wake.rs`와 맞춘다(위 이름은 2026-12-11의 `grep -n 'pub struct WakeDelay' -A 6`·`'pub struct Stalls' -A 5` 결과다). `+0.412ms`·`1.412ms`는 `fmt_diff_in_row`·`fmt_value`가 이 값에 내는 글자다(정답이 1,000µs 이상이라 ms 갈래 — `grep -n 'pub fn fmt_diff_in_row' -A 11 crates/verify/src/report.rs`). `open_model_note_only_with_jmeter_on_rate_case`에 한 갈래 더: JMeter 실행의 상태가 `RunState::Skipped(..)`면 덧말이 없다.

- [ ] **Step 2: 돌려서 실패를 본다** — `cargo test -p handicap-verify --test report_test tools_` → 새 테스트가 실패.
- [ ] **Step 3: 구현** — 위 모양대로.
- [ ] **Step 4: 되돌려 확인** — ① 표시 칸에서 `Some(true)`와 `None`의 글을 맞바꾸면 `tools_case_table_shows_three_tool_columns`가 실패 ② `esc`를 빼면 `tools_case_table_escapes_reason`이 실패 ③ 덧말의 「`Skipped`가 아니면」 조건을 지우면 `open_model_note_only_with_jmeter_on_rate_case`의 `Skipped` 갈래가 실패. 본 뒤 되돌린다.
- [ ] **Step 5: 돌린다** — `cargo test -p handicap-verify` 모두 통과, clippy 경고 없음.
- [ ] **Step 6: 커밋** — `feat(verify-tools): 보고서의 시험별 도구 견주기 표 (verify-tools C)`

### Task 4: 표본 테스트 · 인쇄 폭 실측 · 목업 대조

**Files:**
- Modify: `crates/verify/tests/report_test.rs`(`#[ignore]` 테스트 하나 더)
- 고칠 수 있음: `crates/verify/src/report_tools.rs`(넘침·목업과 다른 곳이 나오면)

- [ ] **Step 1: 표본 테스트** — `write_extreme_tools_sample`(`#[test] #[ignore]`)을 `write_extreme_sample` 곁에 더한다. 쓰는 파일은 같은 폴더(`VERIFY_SAMPLE_OUT`, 안 주면 기존과 같은 기본 자리)의 `report-tools.html`. 시험 셋:
  1. `arrival`: `open_model = true`, 세 도구 모두 돌림, 줄 = 요청 수 · 상태 코드 200 · 응답 없음(상태 0) · 본문까지 일곱 · 헤더까지 일곱(JMeter는 해당 없음), 헤더까지 가운데 넷에 표시.
  2. 극단값: 세 도구 모두 요청 수 `1_234_567`. 본문까지 일곱 줄 가운데 여섯은 세 도구 모두 정답 `60_000_000`µs · 값 `60_000_000`µs(「정답 → 값」 글자가 가장 길다), 하나(`최대`)는 세 도구 모두 정답 `1_000`µs · 값 `60_000_000`µs(차이 글자가 가장 길다). 모든 줄에 표시, Handicap의 깨어남 지연에 바쁨·멈춤, 조건 글은 `write_extreme_sample`의 `longest`와 같은 긴 글.
  3. 실패가 섞인 것: JMeter 실행 실패(사유 `정한 시간 안에 끝나지 않아 죽임`), k6의 응답 시간 줄은 해당 없음, 표시는 모두 `None`.
  판의 도구 상태는 k6 `2.4.0` · JMeter `5.6.3`.
- [ ] **Step 2: 표본을 만든다** — `VERIFY_SAMPLE_OUT=<임시 폴더> cargo test -p handicap-verify --test report_test -- --ignored` → 두 테스트 통과, `report.html`·`report-tools.html`이 생김(기존 표본이 깨지지 않았는지도 여기서 본다).
- [ ] **Step 3 (오케스트레이터가 직접): 인쇄 폭 실측** — 그 폴더를 루프백에 띄우고(포트는 `lsof`로 빈 것을 확인) Playwright로 `report-tools.html`을 폭 718 · 인쇄 매체로 연다. 재는 것: 문서의 `scrollWidth` ≤ `clientWidth`, 모든 `table`의 오른쪽 끝 ≤ 부모의 오른쪽 끝, 값 칸의 굵은 차이 글자가 줄바꿈 없이 한 줄인지(`<b>`의 높이 ≤ 한 줄 높이). 화면 매체(폭 1100)에서도 같은 것을 잰다. 하나라도 어긋나면 `report_tools.rs`를 고치고 Step 2부터 다시.
- [ ] **Step 4 (오케스트레이터가 직접): 목업과 나란히** — 목업 안 A의 `arrival` 블록과 표본의 `arrival` 블록을 같은 폭에서 찍어 본다: 소제목 줄·표시 줄의 바탕색·칩·실행 표의 글씨 크기·덧말 상자. 다른 곳은 「목업과 다르게 하는 것」 여덟에 든 것만 남긴다.
- [ ] **Step 5: 커밋** — `test(verify-tools): 도구 견주기 보고서 표본 (verify-tools C)`(고친 것이 있으면 같은 커밋에).

### Task 5: 문서

**Files:**
- Modify: `docs/dev/measurement-verification.md`(§9), `crates/verify/CLAUDE.md`, `docs/superpowers/specs/2026-12-10-verify-tools-design.md`(상태 줄)

- [ ] **Step 1: §9에 「보고서 읽는 법」** — 머리의 「보고서 HTML의 표는 조각 C에서 넣는다」를 고치고 소절을 더한다: 요약 상자의 뜻(「가장 큼」은 볼 곳 · 판정과 무관) · 정의 표 · 시험별 표 읽는 법(차이 = 값 − 정답, 정답은 도구마다 따로 · `—`와 「해당 없음」의 차이 · 「견줄 수 없음」이 붙는 때) · 「(도구, 시험) 실행 실패 N건」과 앞 요약 줄의 「실행 실패 N건」이 다른 수라는 것.
- [ ] **Step 2: §9 「원인을 가른 데까지」를 고쳐 적는다** — 2026-12-11 실측(`docs/superpowers/specs/2026-12-10-verify-tools-probe/hdr-probe/`, 출력 `out-2026-12-11.txt`, 돌리는 법 = 그 폴더에서 `CARGO_TARGET_DIR=<절대 경로> cargo run --release -- 3 30`)을 그 파일의 수 그대로 싣는다:
  - `arrival` 조건, 손님의 값 − 정답의 평균(µs, 세 번): 맨 소켓 「다 보낸 뒤 → 첫 바이트」 +115 · +109 · +111 / 맨 소켓 「보내기 전 → 첫 바이트」 +133 · +125 · +127 / reqwest만 「보내기 전 → 응답 머리」 +172 · +177 · +177. 같은 날 도구 견주기 판 한 번의 `arrival` 헤더까지 평균은 k6 +117 · Handicap +164다(이 둘은 그 출력 파일이 아니라 목업의 `arrival` 표 「응답 시간 — 응답 머리까지 · 평균」 줄에서 온다: 11.262ms → 11.379ms, 11.235ms → 11.399ms).
  - ②: 헤더까지 줄의 차이는 Handicap 엔진 없이 reqwest만으로도 같은 크기로 나온다. 재는 구간의 몫(보내기 전부터)은 16–18µs, 나머지는 reqwest 손님 쪽 경로의 시간이다.
  - ③: reqwest 닫힌 고리 20 · 20ms에서 연결의 첫 요청 가운데 가장 큰 값 − 정답 최대 = +354 · −1,115 · −404µs, 나머지 요청 가운데 가장 큰 값 − 정답 최대 = +2,586 · +1,426 · +2,859µs — 최대는 세 번 모두 첫 요청이 아닌 요청에서 나왔다(「새 연결 시간 때문」 가설은 이 실측에서 맞지 않았다).
  - 확인하지 못한 것: 정답 서버와 손님이 한 프로세스였다 · k6 자신을 쪼갠 것이 아니다(맨 소켓은 같은 구간의 대역) · 최대 줄을 Handicap 자신으로 재지 않았다 · reqwest 경로의 시간이 어디서 쓰이는지. 사용자 결정(2026-12-11): 여기까지.
- [ ] **Step 3: `crates/verify/CLAUDE.md`** — 한 줄: 도구 견주기 보고서의 모양 기준은 목업 `docs/superpowers/mockups/2026-12-10-verify-tools-report.html` 안 A · 표본은 `write_extreme_tools_sample`(`#[ignore]`) · 줄의 무리는 글자가 아니라 `ToolRow::group`으로 · 새 CSS는 도구 견주기 판에만. `(verify-tools C)` 꼬리표.
- [ ] **Step 4: spec 상태 줄** — 「조각 C(보고서 표)는 남음」을 구현 끝 + 목업 결정(안 A)으로.
- [ ] **Step 5: 커밋** — `docs(verify-tools): 보고서 읽는 법·원인 가르기 결과 (verify-tools C)`

### Task 6: 실측 · 도구 지우기 (오케스트레이터가 직접 — 서브에이전트에 맡기지 않는다)

도는 동안 같은 PC에서 빌드·테스트를 돌리지 않는다. 판마다 `pmset -g log`로 잠든 구간이 없는지 본다.

- [ ] **Step 1: 도구 견주기 판** — `just verify-tools --jmeter-bin <apache-jmeter>/bin/jmeter --out <폴더>` 한 번. 기대: 종료 코드 0, 기존 맞대기 260 / 260, 터미널의 도구 줄(`도구 견주기: …`)이 `(도구, 시험) 실행 실패 0건`으로 끝남. `report.html`을 718px 인쇄 매체로 열어 Task 4 Step 3과 같은 것을 재고, 요약 상자의 수가 터미널의 「가장 큰 줄 N개」와 같은지, 시험별 표의 한 줄(예: `arrival` 헤더까지 평균)이 `raw.json`의 같은 줄과 같은 수인지 본다. JMeter 폴더는 앞 세션의 임시 폴더에 남은 것을 쓰고, 없으면 조각 B plan Task 5 Step 1의 주소·SHA-256으로 다시 받는다.
- [ ] **Step 2: 도구가 없을 때** — `env PATH=/usr/bin:/bin ./target/release/handicap-verify --spawn … --suite tools --only fixed --out <폴더>` → 종료 코드 0, 보고서의 요약 상자 「견줄 수 없음」, 두 도구 줄에 「돌리지 않음 PATH에서 찾지 못함」, 표는 Handicap 열만 값.
- [ ] **Step 3: 기존 판이 그대로인지** — `just verify-measurement` 한 번 → 1194줄 모두 일치(어긋나면 기존 규칙대로 깨어남 지연·잠든 구간부터 보고 사실대로 알린다). 조각 C를 넣기 전 master의 전체 판 `report.html`과 글자를 견줄 수는 없으므로(값이 실행마다 다르다) 「다른 판이 바뀌지 않음」은 `other_suites_carry_no_tools_markup`과 기존 테스트가 지킨다.
- [ ] **Step 4: 멈춤 규칙** — spec §8 그대로: 건수 줄에 표시가 붙으면 마무리하지 않고 알린다. 헤더까지 줄의 표시는 조각 A·B에서 알린 종류다(Task 5 Step 2에 적은 데까지 갈랐다).
- [ ] **Step 5: 도구 지우기(spec §9, 사용자 결정 2026-12-11 「조각 C가 끝나면 지운다」)** — 라이브가 모두 끝난 뒤: `brew uninstall k6` → `brew cleanup -s k6` → `which k6`가 비었는지 → k6가 만든 설정·캐시 폴더가 없는지(spec T8: `~/Library/Application Support`·`~/.config`·`~/Library/Caches`·`~`의 `k6` 폴더) → 세션 임시 폴더들의 `apache-jmeter-5.6.3` 폴더와 압축 파일(`find /private/tmp/claude-501 -maxdepth 5 -name 'apache-jmeter-5.6.3*'`로 찾은 것만) → `~/Library/Preferences/org.apache.jmeter.plist`. 지우기 전에 목록을 보고, 지운 것을 roadmap §B131에 적는다.
- [ ] **Step 6: 마무리 기록** — `/finish-slice`: build-log 한 단락 · roadmap §A20 ④-가 끝 표시와 §B131(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1로 다시 확인) · 상태 줄 · 메모리. §B131에 넣을 것: 「목업과 다르게 하는 것」 여덟(사용자 확인 대기) · 원인 가르기에서 확인하지 못한 것 넷 · `largest_lines`가 「해당 없음」 칸을 빼고 적는 것(§B129 (3), 그대로 둠) · `even_arrivals`의 간격(J14, 보고서에 싣지 않음).
