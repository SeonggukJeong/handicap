# verify-structure 조각 A 구현 계획 — 구조 시험 여섯 + 짧은 판 `steps`

REVIEW-GATE: APPROVED

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`에 스텝이 여러 개인 시나리오(여러 스텝·횟수 반복·조건 반복·분기·parallel·준비 스텝) 시험 여섯 개를 더해, 스텝별 건수·응답 시간과 구조 값(회차별 건수·결정 수·묶음 수·준비 성공/실패)을 정답 서버 기록과 맞댄다. 짧은 판에 `steps`를 더한다.

**Architecture:** 정답 서버가 경로 `/t/<시험>/<스텝>`과 쿼리 꼬리표(`v`·`i`·`l`·`k`)를 기록한다. 시험 정의(`cases.rs`)가 구조(`Structure`)와 시나리오 YAML을 준다. 새 모듈 `structure.rs`가 기록만으로 구조 값을 다시 세고(순수 함수), `compare.rs`의 새 진입점 `compare_structured`가 리포트와 맞대 `Item`을 만든다. `Item`에 소제목(`section`)과 띠(`band`)를 더해 보고서가 그린다. 기존 시험 8개의 경로(`compare_case`)는 결과가 바뀌지 않는다.

**Tech Stack:** Rust(edition 2024), tokio, serde_json. `handicap-*`·`hyper`·`hdrhistogram` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-05-verify-structure-design.md`(US 블록·R 번호의 원천, 이 plan은 §3.0의 조각 A). 시각 기준: `docs/superpowers/mockups/2026-12-05-verify-structure-report.html` — 그 CSS·마크업이 기준이다(참고용이 아니다).

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`).
- 엔진·워커·proto·DB·`ui/`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 기존 시험 8개(`fixed`·`mixed`·`errors`·`slow_body`·`arrival`·`submilli`·`timeout`·`conn_close`)의 주소·항목·라벨·허용 폭은 바뀌지 않는다. 기존 테스트(`compare_test.rs`·`driver_test.rs`·`report_test.rs`·`server_test.rs`)의 기대값은 고치지 않는다. 허용하는 변화는 셋뿐이다: ① 구조체 리터럴에 새 칸 채우기 ② 동작 함수를 부르는 꼴 바꾸기(Task 1 — `(x.behavior)(seq)` → `(x.behavior)(&req(seq))`, `|seq|` → `|r| … r.seq`) ③ 묶음에 든 시험 목록·개수를 단언하는 줄(Task 6이 이름을 적은 다섯 곳)과 CSV 머리줄(Task 5).
- 건수 항목의 허용 폭은 0이다. 구현·실측에서 건수가 어긋나거나 값이 띠 밖이거나 응답 시간이 허용 폭을 넘으면 **허용 폭·띠를 넓히거나 시험 조건을 바꿔 덮지 말고 멈춰서** 재현 명령·`--dump-requests` 결과와 함께 사용자에게 보고한다(spec R14·R20).
- 보고서·`raw.json`에 호스트 이름·사용자 이름·IP·파일 경로를 넣지 않는다. `k` 꼬리표는 보고서·`raw.json`·CSV에 쓰지 않는다(spec §7).
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.
- 테스트의 ULID는 `I`·`L`·`O`·`U`가 없는 26자.

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 이미 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-structure`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋 전에 `cargo fmt --all`**(단독 호출)을 돌린다 — 게이트가 `fmt --check`를 한다. 이 plan의 코드 조각은 rustfmt를 거치지 않은 글이므로 그대로 붙여도 fmt가 줄을 바꾼다(그것이 정상이다).
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `git add <경로들>`(단독 호출) → `git diff --cached --name-only`(단독 호출, staged 확인) → `git commit -F <파일>`(단독 호출, FOREGROUND, timeout 600000) → `git log -1 --oneline`(단독 호출). `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트(cargo fmt·build·clippy·nextest)가 수 분 걸리고, 그동안 다른 `cargo`를 돌리지 않는다.
- **커밋 전에 `cargo build -p handicap-worker`를 끝내 둔다**(게이트의 e2e가 워커 바이너리를 쓴다). 게이트 도중 다른 cargo 명령 금지.
- **게이트 출력 판정**: 종료 코드로 한다. `cargo …` 뒤에 파이프를 붙이지 않는다. 출력이 길면 `cargo nextest run -p handicap-verify`처럼 범위를 좁힌다.
- **스크립트·임시 파일**은 Write 도구로 스크래치패드에 쓴 뒤 `python3 <절대 경로>`처럼 단독 호출.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인(teeth check)은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. 꼬리표가 깨졌거나 없는 요청이 1건이라도 있으면 「불일치」가 아니라 「실행 실패: 요청 꼬리표를 읽지 못함」(Task 3 `tag_problem_*`).
2. 리포트에 스텝 줄이 통째로 없으면 건너뛰지 않고 「불일치」 행(값 없음)이 나온다(Task 4 `missing_step_row_is_mismatch`).
3. 띠 항목은 아래·위 한계에 딱 닿은 값이 「일치」, 1 벗어난 값이 「불일치」(Task 4 `band_edges`).
4. 기존 시험 8개의 보고서 표가 바뀌지 않고, `raw.json`은 항목마다 값이 null인 새 키 셋(`section`·`band_lower`·`band_upper`)만 더해진다(Task 5 — 기존 `report_test.rs` 기대값 무수정).
5. 인쇄 폭(718px)에서 행이 가장 많은 `parallel` 표와 16자 스텝 이름이 넘치지 않는다(Task 5·7 실측).

## 파일 구조

```
crates/verify/src/record.rs      Tags(스텝 이름·v·i·l·k·깨짐), Record.tags, Record.mark
crates/verify/src/server.rs      경로·쿼리 읽기(parse_target), Req, 스텝별 순번, JSON 본문
crates/verify/src/cases.rs       Structure·Shape·StepDef, 구조 시험 여섯, 시나리오 YAML
crates/verify/src/structure.rs   (새 파일) 기록만으로 구조 값을 세는 순수 함수
crates/verify/src/compare.rs     Item.section·Item.band, compare_structured, compare_any
crates/verify/src/tolerance.rs   step_a_us·group_a_ms(처음엔 모두 None, Task 7에서 실측값)
crates/verify/src/report.rs      소제목 줄·띠 칸·측정 정의·CSV 칸·raw.json 칸
crates/verify/src/driver.rs      compare_any로 바꿔 부름, CaseResult에 스텝별 건수
crates/verify/tests/*.rs         server_test·cases_test(새)·structure_test(새)·compare_structured_test(새)·report_test
crates/controller/tests/measurement_truth_test.rs   짧은 판 steps + YAML이 엔진에서 읽히는지
scripts/measurement-tolerances.py                   소제목이 있는 항목 모으기(Task 7)
docs/dev/measurement-verification.md                시험·허용 폭 근거(Task 7)
```

**공통 낱말(코드·보고서 라벨, byte-exact)** — 소제목: `run 전체`, `스텝 <이름>`, `구조`. 구조 라벨은 Task 4의 표.

---

## Task 1: 정답 서버 — 경로의 스텝 이름, 꼬리표, 스텝별 순번, JSON 본문

spec R1·R2·R3.

**Files:**
- Test: `crates/verify/tests/server_test.rs`
- Modify: `crates/verify/src/record.rs`, `crates/verify/src/server.rs`, `crates/verify/src/cases.rs`(클로저 시그니처만), `crates/verify/tests/compare_test.rs`·`crates/verify/tests/report_test.rs`(구조체 리터럴에 새 칸 + 동작 함수 부르는 꼴)

**Interfaces (이 task가 만드는 것 — 뒤 task가 그대로 쓴다):**

```rust
// record.rs
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    /// 경로의 스텝 이름. 없으면 빈 글자.
    pub step: String,
    pub v: Option<u32>,
    pub i: Option<u32>,
    pub l: Option<u32>,
    /// 64자까지.
    pub k: Option<String>,
    /// 경로·쿼리를 규칙대로 읽지 못함.
    pub broken: bool,
}
// Record에 두 칸: pub tags: Tags, pub mark: u8

// server.rs
pub struct Req<'a> {
    pub step: &'a str,
    /// 그 시험의 순번(0부터).
    pub seq: u64,
    /// 그 스텝 안의 순번(0부터).
    pub step_seq: u64,
    pub v: Option<u32>,
    pub i: Option<u32>,
    pub l: Option<u32>,
}
pub type BehaviorFn = Arc<dyn Fn(&Req) -> Behavior + Send + Sync>;
// Behavior에 두 칸:
//   pub json: Option<String>  — Some이면 본문은 이 글자(Content-Type: application/json),
//                               body_bytes·body_spread는 쓰지 않는다.
//   pub mark: u8              — 기록의 mark로 옮겨 적는다(시험이 응답 종류를 표시).
pub const MAX_JSON_BODY: usize = 256;
pub const MAX_STEP_NAME: usize = 16;
pub const MAX_K_CHARS: usize = 64;
/// `/t/<id>[/<step>][?query]` → (시험 id, 꼬리표). `/t/`로 시작하지 않거나 id가 비면 None.
pub fn parse_target(path: &str) -> Option<(String, Tags)>;
```

`parse_target` 규칙:
- `?` 앞을 경로, 뒤를 쿼리로 나눈다. 경로에서 `/t/`를 뗀 나머지를 `/`로 나눈 조각이 1개면 스텝 이름 없음, 2개면 둘째가 스텝 이름, 3개 이상이면 첫 조각을 id로 하고 `broken = true`.
- 스텝 이름은 `[a-z0-9_]` 1–16자. 아니면 `step`은 빈 글자, `broken = true`.
- 쿼리는 `&`로 나눈 `키=값`. `v`·`i`·`l`은 값 전체가 십진 숫자이고 `u32`에 들어가야 한다(`+1`·` 1`·빈 값·`4294967296` → `broken`). 같은 키가 두 번 나오면 `broken`. `k`는 글자 64개까지만 남긴다(넘는 부분은 버린다, `broken` 아님). 모르는 키·`=` 없는 조각은 무시한다.
- 쿼리가 없으면 꼬리표는 모두 `None`.

`serve_connection` 바꾸는 곳: 지금 `p.strip_prefix("/t/")`의 나머지 전체를 id로 찾는 줄(`grep -n 'strip_prefix("/t/")' crates/verify/src/server.rs`)을 `parse_target`으로 바꾼다. `Malformed(Some(path))`도 같은 함수로 id를 찾는다. 스텝별 순번은 `Case`에 `step_seq: Mutex<HashMap<String, u64>>`를 두고 `next_seq`를 올리는 자리에서 함께 올린다(이름 종류가 64개를 넘으면 새 이름은 순번 0만 받는다 — 맵이 커지지 않게). `respond`는 `b.json`이 `Some`이면 `Content-Type: application/json` 헤더와 그 글자를 한 번에 쓴다(`body_bytes` 기록 = 글자 바이트 수).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/server_test.rs`에 더한다. 이 파일의 기존 raw TCP 도우미(파일 머리의 요청 보내기 함수)를 그대로 쓴다.

```rust
use handicap_verify::record::Tags;
use handicap_verify::server::parse_target;

fn tags(path: &str) -> Tags {
    parse_target(path).expect("target").1
}

#[test]
fn parse_target_plain_case_has_no_tags() {
    let (id, t) = parse_target("/t/fixed").unwrap();
    assert_eq!(id, "fixed");
    assert_eq!(t, Tags::default());
}

#[test]
fn parse_target_step_and_tags() {
    let (id, t) = parse_target("/t/loop/l?v=7&i=12&l=2&k=t7&zz=1&junk").unwrap();
    assert_eq!(id, "loop");
    assert_eq!(t.step, "l");
    assert_eq!((t.v, t.i, t.l), (Some(7), Some(12), Some(2)));
    assert_eq!(t.k.as_deref(), Some("t7"));
    assert!(!t.broken);
}

#[test]
fn parse_target_broken_values() {
    for p in [
        "/t/x/a?v=+1",
        "/t/x/a?v=",
        "/t/x/a?v=1a",
        "/t/x/a?i=4294967296",
        "/t/x/a?v=1&v=2",
        "/t/x/A",
        "/t/x/a-b",
        "/t/x/abcdefghijklmnopq",
        "/t/x/a/b",
        "/t/x/",
    ] {
        assert!(tags(p).broken, "{p}");
    }
    assert_eq!(tags("/t/x/abcdefghijklmnop").step, "abcdefghijklmnop");
    assert_eq!(tags("/t/x/a?i=4294967295").i, Some(u32::MAX));
}

#[test]
fn parse_target_k_is_cut_at_64_chars() {
    let long = "가".repeat(70);
    let t = tags(&format!("/t/x/a?k={long}"));
    assert_eq!(t.k.unwrap().chars().count(), 64);
    assert!(!t.broken);
}

#[test]
fn parse_target_rejects_other_prefix() {
    assert!(parse_target("/x/fixed").is_none());
    assert!(parse_target("/t/").is_none());
}
```

그리고 서버를 띄우는 테스트 둘(기존 테스트의 서버 띄우기·요청 보내기 방식을 따른다):

- `records_step_tags_and_step_seq`: 시험 `x`를 등록하고 동작 함수가 받은 `Req`의 `(step, seq, step_seq, v, i, l)`을 `Mutex<Vec<_>>`에 모은다. 한 연결로 `/t/x/a?v=1&i=0`, `/t/x/b?v=1&i=0`, `/t/x/a?v=1&i=1&l=3`을 차례로 보낸다. 단언: 모은 값 = `[("a",0,0,Some(1),Some(0),None), ("b",1,0,Some(1),Some(0),None), ("a",2,1,Some(1),Some(1),Some(3))]`, `take("x")`의 기록 셋의 `tags.step` = `["a","b","a"]`, 셋째의 `tags.l` = `Some(3)`.
- `json_body_and_mark`: 동작이 `json: Some("{\"kind\":\"a\"}".to_string()), mark: 2`인 시험에 요청 하나. 단언: 응답 머리에 `Content-Type: application/json`과 `Content-Length: 12`, 본문이 `{"kind":"a"}`, 기록의 `mark == 2`·`body_bytes == 12`·`ending == Responded`.

- [ ] **Step 2: 테스트가 컴파일되지 않는 것을 확인한다**

Run: `cargo test -p handicap-verify --test server_test --no-run`
Expected: `parse_target`·`Tags`·`json`·`mark`가 없다는 컴파일 오류.

- [ ] **Step 3: 구현한다** — 위 Interfaces대로 `record.rs`·`server.rs`를 고친다. `BehaviorFn`의 인자가 바뀌므로 `cases.rs`의 클로저를 고친다: `|_|`는 그대로, `|seq|`는 `|r| … r.seq …`로. `Behavior { … }` 리터럴(`cases.rs`의 `plain`과 리터럴 둘, `server_test.rs`의 리터럴들)에 `json: None, mark: 0`을 더한다. `Record { … }` 리터럴(`server.rs` 1곳, `compare_test.rs`·`report_test.rs`의 도우미)에 `tags: Tags::default(), mark: 0`을 더한다. 리터럴 자리는 `cargo build -p handicap-verify --tests`의 오류가 알려 준다.

동작 함수를 `u64`로 부르던 테스트도 고친다(기대값은 그대로): `compare_test.rs`의 `suite_shapes`가 `(mixed.behavior)(seq)`·`(timeout.behavior)(0)`·`(slow.behavior)(0)`·`(spec("conn_close").behavior)(0)`·`(errors.behavior)(n)`으로 부르는 줄들(`grep -n 'behavior)(' crates/verify/tests/compare_test.rs`로 전부 찾는다)과 `server_test.rs`의 `seq_drives_behavior`의 `|seq|` 클로저. 테스트 파일마다 도우미를 둔다:

```rust
fn req(seq: u64) -> Req<'static> {
    Req { step: "", seq, step_seq: seq, v: None, i: None, l: None }
}
```

`(mixed.behavior)(seq)` → `(mixed.behavior)(&req(seq))`, `|seq| Behavior { status: if seq % 2 == 0 … }` → `|r| Behavior { status: if r.seq % 2 == 0 … }`. `crates/controller/tests/measurement_truth_test.rs`는 동작 함수·`Record`·`Behavior` 리터럴을 쓰지 않는다(`grep -n 'Record {\|Behavior {\|behavior)(' crates/controller/tests/measurement_truth_test.rs` → 0줄인지 구현 때 확인하고, 있으면 같은 식으로 고친다).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 모두 통과(기존 테스트 포함).

- [ ] **Step 5: 되돌려 확인** — `parse_target`에서 「같은 키가 두 번이면 broken」 줄을 Edit로 빼고 `cargo nextest run -p handicap-verify --test server_test`가 `parse_target_broken_values`에서 실패하는지 본 뒤 Edit로 되돌린다.

- [ ] **Step 6: 커밋** — `git add crates/verify` → staged 확인 → `git commit -F <메시지 파일>`. 메시지 첫 줄: `feat(verify): 정답 서버가 스텝 이름과 요청 꼬리표를 기록 (verify-structure A1)`

---

## Task 2: 시험 정의 — 구조와 시나리오 YAML

spec §3.3 표(조각 A 여섯 줄), 「스텝·노드 id」, 「스텝마다 싣는 꼬리표」.

**Files:**
- Test: `crates/verify/tests/cases_test.rs`(새 파일), `crates/controller/tests/measurement_truth_test.rs`
- Modify: `crates/verify/src/cases.rs`

**Interfaces:**

```rust
// cases.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Steps,
    Loop { repeat: u32 },
    LoopWhile { max: u32 },
    Branch,
    Parallel,
    Setup,
}

#[derive(Clone, Copy, Debug)]
pub struct StepDef {
    pub name: &'static str,
    pub id: &'static str,
    /// 주소에 `&l=${loop_index}`를 싣는다(반복 본문).
    pub in_loop: bool,
    /// 준비 스텝.
    pub setup: bool,
}

#[derive(Clone, Debug)]
pub struct Structure {
    pub shape: Shape,
    pub steps: Vec<StepDef>,
    /// loop·if·parallel 노드의 id. Steps·Setup은 None.
    pub node_id: Option<&'static str>,
}

// CaseSpec에 한 칸: pub structure: Option<Structure>  (기존 8개는 None)

/// 응답 종류 표시(Behavior.mark → Record.mark).
pub const MARK_KIND_A: u8 = 1;
pub const MARK_KIND_B: u8 = 2;
pub const MARK_KIND_C: u8 = 3;
pub const MARK_DONE: u8 = 1;

/// 조각 A의 구조 시험 여섯(전체 판 조건). 순서 = steps, loop, loop_while, branch, parallel, setup.
pub fn structure_cases() -> Vec<CaseSpec>;
/// 짧은 판의 steps(VU 5 · 3초).
pub fn steps_case(vus: u32, secs: u64) -> CaseSpec;
```

이 task에서는 `suite()`에 넣지 않는다(비교가 아직 없다 — Task 6에서 넣는다).

**id 표(byte-exact)** — 스텝 id는 `01HX00000000000000000000` + 두 글자, 노드 id는 `01HX0000000000000000000020`.

| 시험 | 스텝(이름 → 끝 두 글자) | 노드 |
|---|---|---|
| `steps` | a→11, b→12, c→13 | 없음 |
| `loop` | l→11(in_loop), t→12 | 20 |
| `loop_while` | w→11(in_loop), t→12 | 20 |
| `branch` | d→11, ta→12, tb→13, tc→14 | 20 |
| `parallel` | p1→11, p2→12, p3→13, z→14 | 20 |
| `setup` | s→11(setup), m→12 | 없음 |

**동작(byte-exact, spec §3.3)** — 모두 `close: false`, `body_bytes: 0`:

| 시험 | 동작 함수 |
|---|---|
| `steps` | `a` 5ms 200 · `b` 20ms 200 · `c` 40ms, `step_seq % 10 == 0`이면 500 아니면 200 |
| `loop` | `l` 10ms 200 · `t` 5ms 200 |
| `loop_while` | `w` 10ms 200, `l == i % 3`이면 `json: {"done":true}`·`mark: MARK_DONE`, 아니면 `{"done":false}`·`mark: 0`(`l`이나 `i`가 `None`이면 `{"done":true}`·`mark: MARK_DONE` — 꼬리표가 없는 요청은 R4가 실행 실패로 잡는다) · `t` 5ms 200 |
| `branch` | `d` 10ms 200, `step_seq % 4`가 0·1 → `{"kind":"a"}`·`MARK_KIND_A`, 2 → `{"kind":"b"}`·`MARK_KIND_B`, 3 → `{"kind":"c"}`·`MARK_KIND_C` · `ta`·`tb`·`tc` 10ms 200 |
| `parallel` | `p1` 20ms · `p2` 30ms · `p3` 5ms · `z` 5ms, 모두 200 |
| `setup` | `s` 20ms, `v % 5 == 0`이면 500(본문 없음), 아니면 200 + `{"token":"t<v>"}`(`v`가 `None`이면 500) · `m` 10ms 200 |

모르는 스텝 이름은 0ms 404(R4가 실행 실패로 잡는다).

**run 조건** — 전체 판은 여섯 모두 `closed_loop(10, 20)`. `condition` 글자:

| 시험 | title | condition |
|---|---|---|
| `steps` | 여러 스텝 | `스텝 a 5ms → b 20ms → c 40ms(10건 중 1건 500) · VU {vus} · {secs}초` |
| `loop` | 횟수 반복 | `반복 3회(l 10ms) 뒤 t 5ms · VU 10 · 20초` |
| `loop_while` | 조건 반복 | `응답이 끝내라고 할 때까지 반복(w 10ms, 1–3회) 뒤 t 5ms · VU 10 · 20초` |
| `branch` | 분기 | `스텝 d의 응답이 정하는 세 갈래(a 2 : b 1 : c 1) · VU 10 · 20초` |
| `parallel` | 동시 분기 | `두 갈래 동시(p1 20ms / p2 30ms → p3 5ms) 뒤 z · VU 10 · 20초` |
| `setup` | 준비 스텝 | `준비 s 20ms(VU 10 중 2는 500) 뒤 본 스텝 m 10ms · VU 10 · 20초` |

**시나리오 YAML** — `scenario_yaml`은 `spec.structure`가 `None`이면 지금 글자 그대로, `Some`이면 아래 틀을 낸다. `{A}`는 `http://{addr}/t/{spec.id}`, `{Q}`는 `?v=${vu_id}&i=${iter_id}`(글자 그대로 — Rust `format!`에서 `${{vu_id}}`). 머리 두 줄은 모든 시험이 `version: 1`과 `name: "측정 검증 · {title} · {stamp}"`.

http 스텝 한 개의 틀(들여쓰기는 놓이는 자리에 맞춘다):

```yaml
  - id: <id>
    name: <이름>
    type: http
    request:
      method: GET
      url: "{A}/<이름>{Q}"
```

`in_loop` 스텝은 url 끝에 `&l=${loop_index}`. 추출이 있는 스텝은 `request:` 블록 뒤에 같은 들여쓰기로:

```yaml
    extract:
      - { var: <변수>, from: body, path: "$.<변수>" }
```

시험별 `steps:` 아래 모양:

```yaml
# loop
steps:
  - id: 01HX0000000000000000000020
    name: rep
    type: loop
    repeat: 3
    do:
      - <l>
  - <t>

# loop_while  (w는 done을 추출)
steps:
  - id: 01HX0000000000000000000020
    name: until
    type: loop
    repeat: 5
    while: { left: "{{done}}", op: eq, right: "false" }
    do:
      - <w>
  - <t>

# branch  (d는 kind를 추출)
steps:
  - <d>
  - id: 01HX0000000000000000000020
    name: pick
    type: if
    cond: { left: "{{kind}}", op: eq, right: "a" }
    then:
      - <ta>
    elif:
      - cond: { left: "{{kind}}", op: eq, right: "b" }
        then:
          - <tb>
    else:
      - <tc>

# parallel
steps:
  - id: 01HX0000000000000000000020
    name: fan
    type: parallel
    branches:
      - name: x
        steps:
          - <p1>
      - name: y
        steps:
          - <p2>
          - <p3>
  - <z>

# setup  (s는 token을 추출, m의 url 끝에 &k={{token}})
setup:
  steps:
    - <s>
steps:
  - <m>
```

- [ ] **Step 1: 실패하는 테스트를 쓴다**

`crates/verify/tests/cases_test.rs`(새 파일):

```rust
use std::net::SocketAddr;

use handicap_verify::cases::{Shape, scenario_yaml, steps_case, structure_cases, suite, Suite};
use handicap_verify::server::{MAX_JSON_BODY, Req};

fn addr() -> SocketAddr {
    "127.0.0.1:9".parse().unwrap()
}

#[test]
fn structure_cases_ids_and_shapes() {
    let cases = structure_cases();
    let ids: Vec<&str> = cases.iter().map(|c| c.id).collect();
    assert_eq!(ids, ["steps", "loop", "loop_while", "branch", "parallel", "setup"]);
    let shapes: Vec<Shape> = cases.iter().map(|c| c.structure.as_ref().unwrap().shape).collect();
    assert_eq!(
        shapes,
        [
            Shape::Steps,
            Shape::Loop { repeat: 3 },
            Shape::LoopWhile { max: 5 },
            Shape::Branch,
            Shape::Parallel,
            Shape::Setup
        ]
    );
    for c in &cases {
        let s = c.structure.as_ref().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for st in &s.steps {
            assert_eq!(st.id.len(), 26, "{}", st.id);
            assert!(!st.id.contains(['I', 'L', 'O', 'U']), "{}", st.id);
            assert!(seen.insert(st.id), "{} 중복", st.id);
            assert!(st.name.len() <= 16);
        }
        if let Some(n) = s.node_id {
            assert!(seen.insert(n));
        }
    }
}

#[test]
fn every_step_url_carries_v_and_i() {
    for c in structure_cases() {
        let y = scenario_yaml(&c, addr(), "S");
        let s = c.structure.as_ref().unwrap();
        for st in &s.steps {
            let base = format!("url: \"http://127.0.0.1:9/t/{}/{}?v=${{vu_id}}&i=${{iter_id}}", c.id, st.name);
            let line = y.lines().find(|l| l.contains(&base)).unwrap_or_else(|| panic!("{} {}", c.id, st.name));
            assert_eq!(line.contains("&l=${loop_index}"), st.in_loop, "{} {}", c.id, st.name);
            assert_eq!(line.contains("&k={{token}}"), c.id == "setup" && st.name == "m");
        }
        assert_eq!(y.matches("${loop_index}").count(), s.steps.iter().filter(|s| s.in_loop).count());
    }
}

#[test]
fn existing_case_yaml_is_unchanged() {
    let fixed = suite(Suite::Short).into_iter().find(|c| c.id == "fixed").unwrap();
    assert_eq!(
        scenario_yaml(&fixed, addr(), "S"),
        "version: 1\nname: \"측정 검증 · 고정 지연 · S\"\nsteps:\n  - id: 01HX0000000000000000000001\n    name: fixed\n    type: http\n    request:\n      method: GET\n      url: http://127.0.0.1:9/t/fixed\n"
    );
}

fn req<'a>(step: &'a str, step_seq: u64, v: u32, i: u32, l: Option<u32>) -> Req<'a> {
    Req { step, seq: step_seq, step_seq, v: Some(v), i: Some(i), l }
}

#[test]
fn behaviors_follow_the_table() {
    let cases = structure_cases();
    let get = |id: &str| cases.iter().find(|c| c.id == id).unwrap();

    let steps = get("steps");
    assert_eq!((steps.behavior)(&req("c", 0, 0, 0, None)).status, 500);
    assert_eq!((steps.behavior)(&req("c", 9, 0, 0, None)).status, 200);
    assert_eq!((steps.behavior)(&req("c", 10, 0, 0, None)).status, 500);
    assert_eq!((steps.behavior)(&req("a", 0, 0, 0, None)).head_delay.as_millis(), 5);
    assert_eq!((steps.behavior)(&req("nope", 0, 0, 0, None)).status, 404);

    let lw = get("loop_while");
    // i = 4 → i % 3 = 1 → l = 0은 계속, l = 1에서 끝.
    assert_eq!((lw.behavior)(&req("w", 0, 0, 4, Some(0))).json.as_deref(), Some("{\"done\":false}"));
    let done = (lw.behavior)(&req("w", 0, 0, 4, Some(1)));
    assert_eq!(done.json.as_deref(), Some("{\"done\":true}"));
    assert_eq!(done.mark, handicap_verify::cases::MARK_DONE);

    let br = get("branch");
    let kinds: Vec<String> = (0..4).map(|n| (br.behavior)(&req("d", n, 0, 0, None)).json.unwrap()).collect();
    assert_eq!(kinds, ["{\"kind\":\"a\"}", "{\"kind\":\"a\"}", "{\"kind\":\"b\"}", "{\"kind\":\"c\"}"]);

    let su = get("setup");
    assert_eq!((su.behavior)(&req("s", 0, 5, 0, None)).status, 500);
    let ok = (su.behavior)(&req("s", 0, 7, 0, None));
    assert_eq!((ok.status, ok.json.as_deref()), (200, Some("{\"token\":\"t7\"}")));
    let big = (su.behavior)(&req("s", 0, u32::MAX - 1, 0, None)).json.unwrap();
    assert_eq!(big, "{\"token\":\"t4294967294\"}");
    assert!(big.len() <= MAX_JSON_BODY);
}

#[test]
fn short_steps_case_condition() {
    let c = steps_case(5, 3);
    assert_eq!(c.id, "steps");
    assert_eq!(c.condition, "스텝 a 5ms → b 20ms → c 40ms(10건 중 1건 500) · VU 5 · 3초");
    assert_eq!(c.duration_secs, 3);
}
```

`crates/controller/tests/measurement_truth_test.rs`에 더한다(엔진이 YAML을 읽는지 — `crates/verify`는 엔진에 기댈 수 없어 여기에 둔다):

```rust
#[test]
fn structure_yaml_parses_in_engine() {
    use handicap_verify::cases::{scenario_yaml, structure_cases};
    let addr: std::net::SocketAddr = "127.0.0.1:9".parse().unwrap();
    for c in structure_cases() {
        let y = scenario_yaml(&c, addr, "S");
        let sc = handicap_engine::Scenario::from_yaml(&y)
            .unwrap_or_else(|e| panic!("{}: {e}\n{y}", c.id));
        let s = c.structure.as_ref().unwrap();
        let has_setup = s.steps.iter().any(|st| st.setup);
        assert_eq!(sc.setup.is_some(), has_setup, "{}", c.id);
    }
}
```

(`handicap_engine`이 컨트롤러 테스트에서 보이는지: `grep -n 'handicap-engine' crates/controller/Cargo.toml` → `[dependencies]`에 있다.)

- [ ] **Step 2: 컴파일 실패를 확인한다**

Run: `cargo test -p handicap-verify --test cases_test --no-run`
Expected: `structure_cases`·`Shape`가 없다는 오류.

- [ ] **Step 3: 구현한다** — `cases.rs`에 위 Interfaces·표·YAML 틀대로. `CaseSpec { … }` 리터럴은 `base()` 한 곳이다(`structure: None`). 구조 시험은 `base(…)`로 만든 뒤 `structure`를 채운다. `samples`·`latency`·`check_*`는 `base`의 기본값 그대로.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Run: `cargo nextest run -p handicap-controller --test measurement_truth_test structure_yaml_parses_in_engine`
Expected: 통과. 둘째가 실패하면 YAML 틀이 엔진 모델과 다른 것이다 — `crates/engine/src/scenario.rs`의 `LoopStep`·`IfStep`·`ElifBranch`·`ParallelStep`·`Branch`·`SetupSection` 칸 이름에 맞춰 YAML을 고치고, 고친 모양을 보고에 적는다.

- [ ] **Step 5: 커밋** — `git add crates/verify crates/controller/tests/measurement_truth_test.rs`. 첫 줄: `feat(verify): 구조 시험 여섯의 정의와 시나리오 YAML (verify-structure A2)`

---

## Task 3: 기록만으로 구조 값을 센다 — `structure.rs`

spec R4·R6·R7·R8·R11–R13·R15·R16의 정답 쪽 계산. 리포트는 보지 않는다.

**Files:**
- Test: `crates/verify/tests/structure_test.rs`(새 파일)
- Create: `crates/verify/src/structure.rs`
- Modify: `crates/verify/src/lib.rs`(`pub mod structure;`)

**Interfaces:**

```rust
use std::collections::BTreeMap;
use crate::cases::Structure;
use crate::record::{CaseLog, Record};

pub const TAG_PROBLEM_REASON: &str = "요청 꼬리표를 읽지 못함";

/// R4. 깨진 꼬리표, 시험 정의에 없는 스텝 이름, 실어야 할 꼬리표(v·i, in_loop면 l)가 없는 요청이 있으면 true.
pub fn tag_problem(s: &Structure, log: &CaseLog) -> bool;

/// 스텝 이름 → 그 스텝의 기록(순번 순서).
pub fn by_step(log: &CaseLog) -> BTreeMap<&str, Vec<&Record>>;

/// R6. 같은 v의 요청을 순번 순서로 놓고 이웃한 둘이 겹친 수
/// (앞의 t_head가 없거나, 뒤의 t_read가 앞의 t_head보다 이르면 겹침).
pub fn vu_overlaps(records: &[&Record]) -> u64;

/// R7. (v, i)마다 순번 순서의 (스텝 이름, l) 줄이 expected(v, i, 그 반복의 기록들)의 앞부분이 아닌 반복 수.
pub fn order_violations(
    records: &[&Record],
    expected: &dyn Fn(u32, u32, &[&Record]) -> Vec<(&'static str, Option<u32>)>,
) -> u64;

/// R8. i의 집합이 0부터 이어진 정수가 아닌 v의 수.
pub fn iter_gap_vus(records: &[&Record]) -> u64;

/// 서로 다른 v의 수.
pub fn distinct_vus(records: &[&Record]) -> u64;

/// R11. l 값 → 요청 수.
pub fn loop_index_counts(records: &[&Record]) -> BTreeMap<u32, u64>;

/// 시험 모양별 기대 순서(R7). Parallel은 쓰지 않는다.
pub fn expected_order(s: &Structure) -> Box<dyn Fn(u32, u32, &[&Record]) -> Vec<(&'static str, Option<u32>)>>;

/// R15. (v, i)마다의 묶음.
pub struct Groups {
    /// p1·p2·p3가 모두 「응답함」으로 끝난 묶음 수.
    pub complete: u64,
    /// 그 가운데 p1·p2가 겹치지 않은 수.
    pub not_concurrent: u64,
    /// 그 가운데 p3의 t_read가 p2의 t_head보다 이른 수.
    pub p3_before_p2: u64,
    /// z가 있는데 묶음이 다 끝나지 않았거나 z의 t_read가 p1·p3의 t_head보다 이른 반복 수.
    pub z_before_group: u64,
    /// 끝난 묶음의 시간(가장 늦은 t_head − 가장 이른 t_read, µs).
    pub durations_us: Vec<u64>,
}
pub fn parallel_groups(log: &CaseLog) -> Groups;

/// R16.
pub struct SetupTruth {
    pub s_total: u64,
    pub s_ok: u64,        // 200
    pub s_failed: u64,    // 400 이상
    pub s_vus: u64,       // s를 보낸 서로 다른 v
    pub m_vus: u64,       // m을 보낸 서로 다른 v
    pub m_from_failed_vu: u64,  // s에 200을 받지 않은 v가 보낸 m 수
    pub wrong_k: u64,     // k != "t<v>"인 m 수
    pub m_before_s: u64,  // 첫 m의 t_read가 s의 t_head보다 이른 v 수
}
pub fn setup_truth(log: &CaseLog) -> SetupTruth;
```

`expected_order`:
- `Steps`: 시험 정의의 스텝 순서, `l`은 모두 `None`.
- `Loop { repeat }`: `("l", Some(0))` … `("l", Some(repeat−1))`, `("t", None)`.
- `LoopWhile`: `("w", Some(0))` … `("w", Some(i % 3))`, `("t", None)`.
- `Branch`: `("d", None)` 다음에, 그 반복의 기록 가운데 `d` 기록의 `mark`가 `MARK_KIND_A`면 `ta`, `B`면 `tb`, `C`면 `tc`. `d` 기록이 없거나 `mark`가 0이면 `("d", None)`만.
- `Setup`: `("m", None)`(호출하는 쪽이 `m` 기록만 넘긴다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/structure_test.rs`. 기록을 만드는 도우미:

```rust
use std::time::{Duration, Instant};

use handicap_verify::cases::{MARK_KIND_A, MARK_KIND_B, structure_cases};
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::structure::*;

/// t0에서 start_ms에 읽고 dur_ms 뒤에 응답한 기록.
fn rec(t0: Instant, seq: u64, step: &str, v: u32, i: u32, l: Option<u32>, start_ms: u64, dur_ms: u64) -> Record {
    let t_read = t0 + Duration::from_millis(start_ms);
    let t_head = t_read + Duration::from_millis(dur_ms);
    Record {
        seq,
        first_on_conn: false,
        t_read,
        t_head: Some(t_head),
        t_last: Some(t_head),
        status: 200,
        body_bytes: 0,
        ending: Ending::Responded,
        tags: Tags { step: step.to_string(), v: Some(v), i: Some(i), l, k: None, broken: false },
        mark: 0,
    }
}

fn log(records: Vec<Record>) -> CaseLog {
    CaseLog { records, overflowed: false }
}

fn refs(l: &CaseLog) -> Vec<&Record> {
    l.records.iter().collect()
}

fn structure(id: &str) -> handicap_verify::cases::Structure {
    structure_cases().into_iter().find(|c| c.id == id).unwrap().structure.unwrap()
}
```

테스트 목록(각각 정상 입력에서 0·기대값, 일부러 틀린 입력에서 정확한 수를 단언한다 — 되돌려 확인이 테스트 안에 들어 있다):

| 테스트 | 입력 | 단언 |
|---|---|---|
| `tag_problem_clean_is_false` | `steps` 구조, a·b·c 한 반복 | `false` |
| `tag_problem_broken_tag` | 위에서 한 기록의 `tags.broken = true` | `true` |
| `tag_problem_unknown_step` | 한 기록의 `tags.step = "zz"` | `true` |
| `tag_problem_missing_v` | 한 기록의 `tags.v = None` | `true` |
| `tag_problem_missing_l_in_loop` | `loop` 구조, `l` 기록의 `tags.l = None` | `true` |
| `tag_problem_l_outside_loop_is_fine` | `loop` 구조, `t` 기록의 `l = None` | `false` |
| `vu_overlaps_none` | v=1: a(0ms,5) b(6ms,20) / v=2: a(0ms,5) | 0 |
| `vu_overlaps_counts_adjacent_pairs` | v=1: a(0ms,10) b(5ms,10) c(30ms,5) | 1 |
| `vu_overlaps_missing_head_counts` | v=1의 첫 기록 `t_head = None` + 뒤 기록 하나 | 1 |
| `order_ok_and_prefix_ok` | `steps`: (v1,i0) a,b,c · (v1,i1) a,b | 0 |
| `order_swapped_is_violation` | (v1,i0) b,a,c (순번 순서) | 1 |
| `order_extra_step_is_violation` | (v1,i0) a,b,c,a | 1 |
| `order_loop` | `loop`: l0,l1,l2,t → 0 · l0,l2,l1,t → 1 · l0,l1,t → 1 | |
| `order_loop_while_uses_i_mod_3` | `loop_while`: i=4 → w0,w1,t는 0 · w0,t는 1 · w0,w1,w2는 1 | |
| `order_branch_follows_mark` | `branch`: d(mark A),ta → 0 · d(mark A),tb → 1 · d(mark B),tb → 0 · d(mark A)만 → 0 | |
| `iter_gap_vus_contiguous` | v1: i 0,1,2 · v2: i 0 | 0 |
| `iter_gap_vus_missing_number` | v1: i 0,2 · v2: i 0,1 · v3: i 1 | 2 |
| `distinct_vus_counts` | v 1,1,2,9 | 3 |
| `loop_index_counts_by_l` | l 0,0,1,2,2,2 | `{0:2, 1:1, 2:3}` |
| `parallel_groups_complete` | (v1,i0): p1(0,10) p2(0,30) p3(31,5) z(40,5) | complete 1, 나머지 0, durations `[36000]` |
| `parallel_groups_incomplete_not_counted` | (v1,i0): p1, p2만 | complete 0 |
| `parallel_groups_not_concurrent` | p1(0,10) p2(15,30) p3(50,5) | complete 1, not_concurrent 1 |
| `parallel_groups_p3_before_p2` | p1(0,10) p2(0,30) p3(20,5) | p3_before_p2 1 |
| `parallel_groups_z_early` | 끝난 묶음 + z(30,5)(p3 응답 전) | z_before_group 1 |
| `parallel_groups_z_without_group` | p1, p2, z(p3 없음) | z_before_group 1 |
| `setup_truth_counts` | s: v0 500, v1 200, v2 200 · m: v1×2(k="t1"), v2×1(k="t2") | s_total 3, s_ok 2, s_failed 1, s_vus 3, m_vus 2, 나머지 0 |
| `setup_truth_m_from_failed_vu` | 위에 m v0 하나(k="t0") | m_from_failed_vu 1 |
| `setup_truth_wrong_k` | m v1의 k="t2" | wrong_k 1 |
| `setup_truth_m_before_s` | v1의 첫 m의 t_read가 s의 t_head보다 이름 | m_before_s 1 |

`parallel_groups_complete`의 묶음 시간: 가장 이른 `t_read` = 0ms, 가장 늦은 `t_head` = p3의 31 + 5 = 36ms → 36,000µs.

- [ ] **Step 2: 컴파일 실패를 확인한다**

Run: `cargo test -p handicap-verify --test structure_test --no-run`
Expected: `handicap_verify::structure`가 없다는 오류.

- [ ] **Step 3: 구현한다** — 위 Interfaces대로. 모든 함수는 기록을 순번(`seq`) 순서로 본다. (v, i) 묶기는 `BTreeMap<(u32, u32), Vec<&Record>>`. `tags.v`·`tags.i`가 `None`인 기록은 묶기에서 빼되, 그런 기록이 있으면 `tag_problem`이 먼저 실행 실패로 만든다.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify --test structure_test`
Expected: 통과.

- [ ] **Step 5: 커밋** — `git add crates/verify`. 첫 줄: `feat(verify): 정답 서버 기록에서 구조 값을 다시 센다 (verify-structure A3)`

---

## Task 4: 비교 — `compare_structured`

spec R9–R16, R14의 띠, 「기존 ①항목 가운데 새 시험에서 돌리는 것」 표.

**Files:**
- Test: `crates/verify/tests/compare_structured_test.rs`(새 파일)
- Modify: `crates/verify/src/compare.rs`, `crates/verify/src/tolerance.rs`, `crates/verify/tests/report_test.rs`(`Item` 리터럴에 새 칸만)

**Interfaces:**

```rust
// compare.rs — Item에 두 칸
pub struct Item {
    // … 기존 칸 …
    /// 보고서의 소제목. None = 소제목 없음(기존 시험).
    pub section: Option<String>,
    /// 띠로 판정하는 항목의 (아래 한계, 위 한계). Some이면 truth = 아래 한계.
    pub band: Option<(f64, f64)>,
}

/// 구조 시험(spec.structure가 Some)의 비교.
pub fn compare_structured(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> CaseOutcome;

/// spec.structure가 있으면 compare_structured, 없으면 compare_case.
pub fn compare_any(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> CaseOutcome;

// tolerance.rs
impl Tolerances {
    /// 구조 시험의 본문까지 위쪽 여유 A(µs). step이 빈 글자면 run 전체 줄.
    /// Uniform(a) → Some(a). Full·Short 표는 이 task에서 모두 None(Task 7이 실측값을 넣는다).
    pub fn step_a_us(&self, case_id: &str, step: &str, stat: Stat) -> Option<u64>;
    /// parallel 묶음 시간의 위쪽 여유(ms). Uniform(a) → Some(a.div_ceil(1000)). Full·Short는 이 task에서 None.
    pub fn group_a_ms(&self, case_id: &str, stat: Stat) -> Option<u64>;
}
```

**기존 코드에서 떼어 함께 쓰는 것(동작을 바꾸지 않는 추출)** — `compare_case` 안의 「요청 수 … 초별 합계 = 요청 수」 블록(`grep -n 'out.push(count_item("요청 수"' crates/verify/src/compare.rs`부터 `identity("초별 합계 = 요청 수"` 줄까지)을 `fn run_count_items(records: &[&Record], report: &Value, out: &mut Vec<Item>)`로 뗀다. `compare_case`는 `log.records.iter().collect::<Vec<_>>()`를 넘겨 부른다. `stat_items`는 통계 목록을 인자로 받게 한다(`stats: &[Stat]` — 기존 호출은 `&STATS`). 같은 종류의 추출 셋을 더 한다(모두 기존 호출의 결과가 바뀌지 않게):
- `BasisSide.a_us`(지금 `fn(&Tolerances, &str, Stat) -> Option<u64>`)를 `&'a dyn Fn(&Tolerances, Stat) -> Option<u64>`로 바꾼다. 기존 두 호출은 `&|t, st| t.a_us(spec.id, st)`·`&|t, st| t.body_a_us(spec.id, st)`, 구조 시험은 `&|t, st| t.step_a_us(spec.id, step, st)`.
- `subset(log, name)`의 거름을 `fn subset_of<'a>(records: &[&'a Record], name: &str) -> Vec<&'a Record>`로 떼고 `subset`은 그것을 부른다.
- `basis_step(report)`를 `basis_step_of(report, step_id)`로 떼고 `basis_step`은 `STEP_ID`로 그것을 부른다.

`step_a_us`·`group_a_ms`는 이 task에서 표가 비어 있어 인자를 쓰지 않는다 — `_case_id`·`_step`·`_stat`으로 이름 붙이고(clippy), Task 7이 표를 넣을 때 밑줄을 뗀다.

**실행 실패로 끝나는 경우(순서대로)** — 기록 상한 초과·기록 0건·`OutOfProtocol`(기존 세 가지, 같은 글자) → `tag_problem` → `TAG_PROBLEM_REASON` → 리포트에 `latency_basis` 블록이 없거나 기준이 `body`가 아님(기존 `basis_step`의 두 글자).

**항목과 순서(byte-exact 라벨)** — `본 스텝 기록` = `tags.step`이 준비 스텝이 아닌 기록. 표본 = 리포트의 `sample.selected`(기존 `latency_items`와 같은 규칙; 응답 시간 줄의 정답 쪽은 `subset`과 같은 거름).

소제목 `run 전체`:

| 라벨 | 정답 | Handicap | 판정 |
|---|---|---|---|
| (run_count_items가 내는 줄들: `요청 수`, `상태 코드 …`, `오류 수`, `본문 도중 끊김`, `상태 코드 합계 = 요청 수`, `초별 합계 = 요청 수`) | 본 스텝 기록 | `summary`·`status_distribution`·`windows` | 차이 0 |
| `스텝 합계 = 요청 수` | `summary.count`(`Reference::HandicapTotal`) | `Σ steps[].count` | 차이 0 |
| `리포트에만 있는 스텝 수` | 0(`Reference::Expected`) | `steps[]`의 `step_id` 가운데 시험 정의에 없는 것의 수 | 차이 0 |
| `본문까지 최소`·`평균`·`p50`·`p95`·`p99` | 본 스텝 기록의 `t_last − t_read` | `summary.stats` | 기존 한계 규칙, 위쪽 여유 `step_a_us(id, "", stat)` |

소제목 `스텝 <이름>`(시험 정의의 본 스텝 순서대로, 스텝마다):

| 라벨 | 정답 | Handicap |
|---|---|---|
| `요청 수` | 그 스텝 기록 수 | `steps[id].count` |
| `상태 코드 <code>`(정답·리포트에 나온 코드의 합집합, 기존 순서 규칙) | 그 코드로 응답을 끝낸 수 | `steps[id].status_counts[code]`(없으면 0) |
| `오류 수` | 400 이상 + 응답 전 끊김 | `steps[id].error_count` |
| `본문까지 최소`·`평균`·`p50`·`p95`·`p99` | 그 스텝 기록(표본 거름) | `latency_basis.steps[id].body`, 위쪽 여유 `step_a_us(id, 이름, stat)`, 새 연결 요청 수 k는 그 스텝 안에서 센다 |

리포트의 `steps[]`에 그 `step_id` 줄이 없으면 Handicap 값은 모두 NaN(→ 「불일치」)이다. `latency_basis.steps`에 줄이 없으면 기존 `stat_items`의 「통계 없음」 불일치 한 줄.

소제목 `구조`(모양마다):

| 모양 | 라벨 | 정답 | Handicap | 판정 |
|---|---|---|---|---|
| Parallel 빼고 모두 | `VU 번호 겹침` | 0(Expected) | `vu_overlaps(본 스텝 기록)` — `Source::TruthServer` | 0 |
| Parallel 빼고 모두 | `스텝 순서가 어긋난 반복` | 0(Expected) | `order_violations(…)` — `Source::TruthServer` | 0 |
| 모두 | `반복 번호가 빠진 VU` | 0(Expected) | `iter_gap_vus(본 스텝 기록)` — `Source::TruthServer` | 0 |
| Loop·LoopWhile | `회차 <k+1> 요청 수`(k = 0…) | `loop_index_counts[k]` | 반복 본문 스텝의 `steps[id].loop_breakdown`에서 `loop_index == k`인 줄의 `count`(없으면 0) | 0. k의 범위 = 정답·리포트에 나온 `loop_index`의 합집합 |
| Loop·LoopWhile | `상한을 넘은 회차 줄` | 0(Expected) | `loop_breakdown`에서 `loop_index`가 null인 줄의 수 | 0 |
| Loop | `회차 줄 수` | `repeat`(Expected) | `loop_breakdown`의 줄 수 | 0 |
| LoopWhile | `<k>회차에서 끝난 반복 수` | `w` 기록 가운데 `l == k−1`이고 `mark == MARK_DONE`이고 「응답함」인 수 | `loop_exits[node].buckets`에서 `pass == k`인 줄의 `completed`(없으면 0) | 0. k의 범위 = 1·2·3과, 정답·리포트에 나온 회차의 합집합(리포트에 `pass = 4` 줄이 있으면 그 줄도 판정한다) |
| LoopWhile | `회차 칸을 넘은 종료 줄` | 0(Expected) | `loop_exits[node].buckets`에서 `pass`가 null인 줄의 수 | 0 |
| LoopWhile | `시작한 회차 수` | 띠 [W, W + V] | `loop_exits[node].passes` | 띠 |
| LoopWhile | `반복 진입 수` | 띠 [W₀, W₀ + V] | `loop_exits[node].entered` | 띠 |
| LoopWhile | `최대 횟수에 닿은 반복 수` | 0(Expected) | `loop_exits[node].exhausted` | 0 |
| LoopWhile | `마치지 못한 반복 수` | 띠 [0, V] | `loop_exits[node].truncated` | 띠 |
| Branch | `분기 결정 수 then (kind = a)` | 띠 [`ta` 기록 수, `d`가 `MARK_KIND_A`로 답하고 「응답함」으로 끝난 수] | `if_breakdown[node].branches`의 `then` | 띠 |
| Branch | `분기 결정 수 elif_0 (kind = b)` | 띠 [`tb`, `MARK_KIND_B`] | `elif_0` | 띠 |
| Branch | `분기 결정 수 else (kind = c)` | 띠 [`tc`, `MARK_KIND_C`] | `else` | 띠 |
| Branch | `분기 결정 수 none` | 0(Expected) | `none` 줄의 `count`(줄이 없으면 0) | 0 |
| Branch | `모르는 분기 이름의 결정 수` | 0(Expected) | `branches`에서 이름이 `then`·`elif_0`·`else`·`none`이 아닌 줄의 `count` 합 | 0 |
| Parallel | `동시 분기 묶음 수` | `groups.complete` | `group_latency[node].count` | 0 |
| Parallel | `p1·p2가 겹치지 않은 묶음` | 0(Expected) | `groups.not_concurrent` — TruthServer | 0 |
| Parallel | `p3이 p2보다 먼저 나간 묶음` | 0(Expected) | `groups.p3_before_p2` — TruthServer | 0 |
| Parallel | `z가 묶음보다 먼저 나간 반복` | 0(Expected) | `groups.z_before_group` — TruthServer | 0 |
| Parallel | `묶음 시간 p50`·`묶음 시간 p95`(`Unit::Millis`) | `durations_us`의 순위 백분위 ÷ 1000 | `group_latency[node].p50_ms`·`p95_ms` | 아래 한계 −(정답 × 0.001 + 1)ms, 위 한계 `group_a_ms`(None이면 판정하지 않음) |
| Setup | `준비 요청 수` | `s_total` | `setup.steps[s].count` | 0 |
| Setup | `준비 오류 수` | `s_failed` | `setup.steps[s].errors` | 0 |
| Setup | `준비 상태 코드 <code>` | 그 코드로 응답한 `s` 수 | `setup.steps[s].status_counts[code]` | 0 |
| Setup | `준비 실패 종류 http_status` | `s_failed` | `setup.steps[s].failure_kinds.http_status`(없으면 0) | 0 |
| Setup | `준비 성공 VU` | `s_ok` | `setup.ok` | 0 |
| Setup | `준비 실패 VU` | `s_failed` | `setup.failed` | 0 |
| Setup | `준비 중단 VU` | 0(Expected) | `setup.interrupted` | 0 |
| Setup | `준비 요청을 보낸 VU 수` | VU 수(프로파일의 `vus`, Expected) | `s_vus` — TruthServer | 0 |
| Setup | `본 스텝 줄에 섞인 준비 스텝` | 0(Expected) | `steps[]`에 `s`의 id가 있으면 1 | 0 |
| Setup | `준비에 실패한 VU가 보낸 본 요청` | 0(Expected) | `m_from_failed_vu` — TruthServer | 0 |
| Setup | `본 요청을 보낸 VU 수` | 프로파일의 `vus` − `vus.div_ceil(5)`(Expected — 10이면 8; 준비가 실패하게 만든 VU를 뺀 수) | `m_vus` — TruthServer | 0 |
| Setup | `넘겨받은 값이 다른 요청` | 0(Expected) | `wrong_k` — TruthServer | 0 |
| Setup | `준비보다 먼저 나간 본 요청의 VU` | 0(Expected) | `m_before_s` — TruthServer | 0 |
| Setup | `준비 응답 시간 p50`(`Unit::Millis`) | `s` 기록 `t_last − t_read`의 p50 ÷ 1000 | `setup.steps[s].p50_ms` | 아래 한계 −(정답 × 0.001 + 1)ms만(위쪽은 판정하지 않음) |

W = `w` 기록 수, W₀ = 그 가운데 `l == 0`인 수, V = `w`를 보낸 서로 다른 `v`의 수.

**리포트에 구조 블록이 통째로 없을 때** — `loop_exits`·`if_breakdown`·`group_latency`·`setup`에서 그 노드(`step_id`)의 줄을 찾지 못하면 그 블록에서 읽는 값은 모두 NaN이다(→ 「불일치」; 띠 항목도). 「없으면 0」은 블록 줄은 있는데 그 안의 칸(`pass = k` 줄, `none` 줄, 상태 코드 키)이 없을 때만이다. `steps[id].loop_breakdown`이 없거나 빈 배열이면 회차 줄의 Handicap 값은 0이다(스텝 줄 자체가 없으면 NaN).

띠 항목 만들기:

```rust
fn band_item(label: &str, lo: u64, hi: u64, measured: f64) -> Item {
    let (lo, hi) = (lo as f64, hi as f64);
    let ok = measured >= lo && measured <= hi;
    Item {
        label: label.to_string(),
        unit: Unit::Count,
        truth: lo,
        measured,
        lower: Some(0.0),
        upper: Some(hi - lo),
        verdict: if ok { Verdict::Match } else { Verdict::Mismatch },
        note: None,
        reference: Reference::TruthServer,
        measured_by: Source::Handicap,
        section: None,
        band: Some((lo, hi)),
    }
}
```

(`measured`가 NaN이면 두 비교가 모두 거짓이라 「불일치」다. `lo > hi`인 띠 — 예: `ta` 요청 수가 `kind = a` 응답 수보다 많음 — 는 어떤 값도 들지 못해 「불일치」다.)

소제목은 항목을 만든 뒤 `item.section = Some(…)`으로 채운다. 기존 `judge`·`Item` 리터럴은 `section: None, band: None`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/compare_structured_test.rs`. `structure_test.rs`의 `rec`·`log` 도우미를 이 파일에도 둔다(테스트 파일끼리는 모듈을 나누지 않는다). 리포트는 `serde_json::json!`으로 만든다 — 기록에서 「맞는 리포트」를 만드는 도우미 `matching_report(spec, &log) -> Value`를 테스트 파일에 두고(스텝별 `count`·`status_counts`·`error_count`, `summary`, `status_distribution`, `windows: [{count, n}]` 한 줄, `sample: {selected: "passed"}`, `latency_basis: {selected: "body", steps: [{step_id, header: null, body: {count, min_us, mean_us, p50_us, p90_us, p95_us, p99_us, max_us}}]}` — 통계 값은 `handicap_verify::stats::truth_stats`로 구한 정답과 같은 값. **시험 정의의 본 스텝마다 줄을 낸다 — 기록이 0건인 스텝도 `count: 0`·`error_count: 0`·`status_counts: {}` 줄과 `latency_basis`의 `body: null` 줄을 낸다**), 구조 칸(`loop_breakdown`·`loop_exits`·`if_breakdown`·`group_latency`·`setup`)은 테스트마다 채운다. 허용 폭은 `Tolerances::uniform(5_000, 20, 0.005)`.

찾는 도우미:

```rust
fn find<'a>(items: &'a [Item], section: &str, label: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.section.as_deref() == Some(section) && i.label == label)
        .unwrap_or_else(|| panic!("{section} / {label} 없음"))
}
```

테스트 목록:

| 테스트 | 내용 | 단언 |
|---|---|---|
| `steps_all_match` | `steps` 시험, 2 VU × 3 반복(c의 첫 요청은 500), 맞는 리포트 | 모든 항목 「일치」, 소제목 순서 = `run 전체`, `스텝 a`, `스텝 b`, `스텝 c`, `구조`, `find("스텝 c","상태 코드 500").truth == 1.0` |
| `step_count_off_by_one_is_mismatch` | 위에서 `b` 기록 하나 더(같은 v, 새 i) | `find("스텝 b","요청 수")` 「불일치」, `find("run 전체","요청 수")` 「불일치」 |
| `missing_step_row_is_mismatch` | 리포트 `steps[]`에서 `c` 줄을 지움 | `find("스텝 c","요청 수").measured.is_nan()`이고 「불일치」, `find("run 전체","스텝 합계 = 요청 수")` 「불일치」 |
| `extra_report_step_is_mismatch` | 리포트 `steps[]`에 모르는 id 줄 추가 | `find("run 전체","리포트에만 있는 스텝 수")` 「불일치」 |
| `tag_problem_is_exec_failure` | 기록 하나의 `tags.broken = true` | `CaseOutcome::ExecFailed`이고 사유 == `TAG_PROBLEM_REASON` |
| `overlap_and_order_and_gap_rows` | 정상 입력 | `구조`의 세 줄이 `reference == Expected`, `measured_by == TruthServer`, 「일치」 |
| `overlap_is_mismatch` | 같은 v의 두 기록을 겹치게 | `find("구조","VU 번호 겹침")` 「불일치」, `measured == 1.0` |
| `order_is_mismatch` | 한 반복의 a·b 순번을 맞바꿈 | `find("구조","스텝 순서가 어긋난 반복")` 「불일치」 |
| `gap_is_mismatch` | 한 VU의 i=1 기록을 모두 뺌(i 0·2만) — 리포트는 뺀 기록에 맞춘다 | `find("구조","반복 번호가 빠진 VU")` 「불일치」 |
| `loop_counts_match` | `loop`: 2 VU × 2 반복, `loop_breakdown` = 회차 0·1·2 각 4 | `회차 1 요청 수`·`2`·`3` 「일치」, `회차 줄 수` 「일치」 |
| `loop_moved_tag_is_mismatch` | 위에서 `l=2` 기록 하나의 `l`을 1로(순서 검사도 함께 어긋난다) | `회차 2 요청 수`·`회차 3 요청 수` 「불일치」 |
| `loop_overflow_row_is_mismatch` | `loop_breakdown`에 `loop_index: null` 줄 | `상한을 넘은 회차 줄` 「불일치」 |
| `while_completed_exact` | `loop_while`: v1의 i=0(w0 done, t) · i=1(w0, w1 done, t) · i=2(w0, w1, w2 done, t), `loop_breakdown` = 회차 0·1·2에 3·2·1, `loop_exits` = `{entered 3, passes 6, exhausted 0, truncated 0, buckets [{pass 1, completed 1}, {pass 2, completed 1}, {pass 3, completed 1}]}` | 모두 「일치」 |
| `while_completed_off_is_mismatch` | `buckets[pass=2].completed = 2` | `2회차에서 끝난 반복 수` 「불일치」 |
| `while_missing_bucket_is_zero` | 3회차에서 끝난 반복이 없는 입력 + `buckets`에 `pass=3` 줄 없음 | `3회차에서 끝난 반복 수` 「일치」(정답 0, Handicap 0) |
| `while_extra_pass_bucket_is_judged` | `buckets`에 `{pass: 4, completed: 1}` | `4회차에서 끝난 반복 수` 줄이 있고 「불일치」 |
| `missing_loop_exits_block_is_mismatch` | 리포트에 `loop_exits` 없음 | `시작한 회차 수`·`1회차에서 끝난 반복 수`가 NaN이고 「불일치」 |
| `branch_unknown_label_is_mismatch` | `branches`에 `{branch: "elif_1", count: 1}` | `모르는 분기 이름의 결정 수` 「불일치」 |
| `while_null_pass_bucket_is_mismatch` | `buckets`에 `{pass: null, completed: 1}` | `회차 칸을 넘은 종료 줄` 「불일치」 |
| `band_edges` | 위 입력(W = 6, W₀ = 3, V = 1)에서 `passes`를 5·6·7·8로, `entered`를 2·3·4·5로 | 5 「불일치」, 6·7 「일치」, 8 「불일치」 / 2 「불일치」, 3·4 「일치」, 5 「불일치」. `find(…).band == Some((6.0, 7.0))` |
| `branch_band_both_sides` | `branch`: d가 a로 답한 반복 4개 가운데 `ta` 기록은 3개(run 끝에 잘린 모양) | `then` 값 3·4 「일치」, 2·5 「불일치」 |
| `branch_none_row_must_be_absent_or_zero` | `if_breakdown`에 `none: 1` | `분기 결정 수 none` 「불일치」 |
| `parallel_group_count_exact` | `parallel`: 끝난 묶음 2 + p1·p2만 있는 묶음 1, `group_latency.count = 2` | 「일치」, `count = 3`이면 「불일치」 |
| `parallel_not_concurrent_is_mismatch` | 한 묶음의 p2를 p1 응답 뒤로 | `p1·p2가 겹치지 않은 묶음` 「불일치」 |
| `parallel_has_no_overlap_or_order_rows` | `parallel` | `구조`에 `VU 번호 겹침`·`스텝 순서가 어긋난 반복` 줄이 없다 |
| `group_time_lower_bound` | 묶음 시간 36ms, 리포트 `p50_ms = 30` | `묶음 시간 p50` 「불일치」(아래 한계) |
| `setup_counts_match` | `setup`(프로파일 vus 10): s v0·v5 500, 나머지 8개 200 · m은 8 VU가 2건씩(k = `t<v>`) · `setup = {ok 8, failed 2, interrupted 0, steps [{step_id, count 10, errors 2, status_counts {"200": 8, "500": 2}, failure_kinds {"http_status": 2}, p50_ms 20, …}]}` | 모두 「일치」, `find("run 전체","요청 수").truth == 16.0`(준비 요청 제외) |
| `setup_failed_off_is_mismatch` | `setup.failed = 1` | `준비 실패 VU` 「불일치」 |
| `setup_wrong_k_is_mismatch` | m 하나의 k를 다른 VU 값으로 | `넘겨받은 값이 다른 요청` 「불일치」 |
| `setup_step_in_main_rows_is_mismatch` | 리포트 `steps[]`에 `s` 줄 | `본 스텝 줄에 섞인 준비 스텝` 「불일치」 |
| `compare_any_dispatches` | `fixed` 시험(구조 없음)과 `steps` 시험 | 앞은 `section`이 모두 `None`, 뒤는 모두 `Some` |
| `existing_case_items_have_no_section_or_band` | `fixed` | 모든 항목 `section.is_none() && band.is_none()` |

- [ ] **Step 2: 컴파일 실패를 확인한다**

Run: `cargo test -p handicap-verify --test compare_structured_test --no-run`
Expected: `compare_structured`·`section`·`band`가 없다는 오류.

- [ ] **Step 3: 구현한다** — 위 표대로. 리포트에서 줄을 찾는 것은 모두 `step_id`로 한다(라벨 글자로 찾지 않는다). 값이 없는 칸은 건너뛰지 말고 NaN으로 넣는다. `Item { … }` 리터럴(`compare.rs`의 `judge`와 `stat_items`, `report_test.rs`의 도우미)에 `section: None, band: None`.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 새 테스트와 기존 테스트 모두 통과. `compare_test.rs`의 기대값은 고치지 않았다(`git diff --stat crates/verify/tests/compare_test.rs`로 바뀐 줄이 리터럴 칸 추가뿐인지 본다).

- [ ] **Step 5: 되돌려 확인** — ① `band_item`의 `measured <= hi`를 `measured <= hi + 1.0`으로 바꿔 `band_edges`·`branch_band_both_sides`가 실패하는지 ② 본 스텝 기록 거름에서 준비 스텝 제외를 빼 `setup_counts_match`가 실패하는지. 각각 Edit로 바꾸고 `cargo nextest run -p handicap-verify --test compare_structured_test`로 본 뒤 Edit로 되돌린다.

- [ ] **Step 6: 커밋** — `git add crates/verify`. 첫 줄: `feat(verify): 구조 시험의 스텝별 건수, 응답 시간, 구조 값을 맞댄다 (verify-structure A4)`

---

## Task 5: 보고서 — 소제목 줄, 띠 칸, 측정 정의, CSV·raw.json

spec §5, R23. 시각 기준은 목업(`docs/superpowers/mockups/2026-12-05-verify-structure-report.html`)이다.

**Files:**
- Test: `crates/verify/tests/report_test.rs`
- Modify: `crates/verify/src/report.rs`, `crates/verify/src/driver.rs`(`CaseResult`에 칸 둘과 그 채우기)

**바꾸는 것:**

1. **CSS** — `STYLE`에 목업의 규칙 가운데 아래 둘을 그대로 더한다(`grep -n 'tr.sub' docs/superpowers/mockups/2026-12-05-verify-structure-report.html`):

```css
  tr.sub td { background:#f1f3f8; font-weight:600; text-align:left; border-top:2px solid var(--line); }
  tr.sub td .meta { font-weight:400; }
```

(`.chip.skip`·`.note`는 조각 B의 것이라 넣지 않는다.)

2. **소제목 줄** — 상세 표에서 항목의 `section`이 앞 항목과 달라질 때(그리고 `Some`일 때) 그 항목 앞에 `<tr class="sub"><td colspan="7">{소제목}{덧글}</td></tr>`을 낸다. 덧글: 소제목이 `스텝 <이름>`이면 ` <span class="meta">· 새 연결 요청 {n}건</span>`(n = 그 스텝의 새 연결 요청 수, 0이면 덧글 없음). 그 수는 `CaseResult.step_new_conn`에서 읽는다.

3. **띠 칸** — `item.band == Some((lo, hi))`인 줄:
   - 「정답 서버」 칸: `{lo}–{hi} <span class="meta">아래–위 한계</span>`(숫자는 `fmt_value(…, Unit::Count)`, 사이 글자는 en dash `–`).
   - 「Handicap」 칸: 값.
   - 「차이」 칸: 띠 안이면 `<span class="meta">한계 안</span>`, 밖이면 `한계 밖`(`class="bad"`).
   - 「허용 폭」 칸: `{lo}–{hi}`. 「허용 폭 대비」 칸: 빈 칸.
   - 값이 없으면(NaN) 「Handicap」 칸은 기존 값 없음 글자, 「차이」 칸은 `한계 밖`.

4. **차이 계산** — `diff_of`는 띠 항목에서 「띠 안이면 0, 아래면 값 − lo, 위면 값 − hi」를 돌려준다. 그래서 요약 표의 「건수 차이」(`count_diff_text`)는 띠 안 항목을 어긋난 것으로 세지 않는다.

5. **측정 정의**(`defs`)에 더하는 세 줄 — 구조 시험이 하나라도 있을 때만(`r.cases`에 `section`이 `Some`인 항목이 있을 때):

| dt | dd |
|---|---|
| `요청 꼬리표` | `스텝이 여러 개인 시험에서는 시나리오의 요청 주소에 VU 번호·반복 번호·반복 안 회차를 실어 보내고, 정답 서버가 요청마다 그 값과 스텝 이름(경로)을 기록한다. 꼬리표는 Handicap이 실어 보낸 값이므로 그것만 믿지 않고, 정답 서버가 직접 본 도착 순서와 시각으로 따로 확인한다: 같은 VU 번호의 요청이 겹치지 않는지(「VU 번호 겹침」), 한 반복의 스텝이 시나리오 순서대로 왔는지(「스텝 순서가 어긋난 반복」), 반복 번호가 0부터 빠짐없이 이어지는지(「반복 번호가 빠진 VU」). 이 세 행은 정답 서버가 센 수를 기대값 0과 맞댄다.` |
| `아래–위 한계로 판정하는 행` | `분기 결정 수, 조건 반복의 진입 수·시작한 회차 수는 요청으로 곧바로 드러나지 않는다. 실행 시간이 끝나면 결정이나 진입은 기록되었는데 그 뒤 요청은 나가지 않은 반복이 VU마다 하나까지 생길 수 있기 때문이다. 이 행들은 정답 서버 기록에서 센 두 값(아래 한계와 위 한계) 사이에 Handicap 값이 있으면 일치로 판정하고, 「정답 서버」 칸에 두 한계를 함께 적었다.` |
| `준비 스텝` | `준비 스텝의 요청은 Handicap의 본 집계(요청 수·응답 시간)에 들지 않는다. 그래서 「run 전체」의 정답 쪽 값은 본 스텝 요청만으로 구하고, 준비 요청은 「구조」의 준비 행에서 따로 맞댄다.` |

6. **결과 해석의 범위와 한계** — 둘째 줄(「이 결과만으로 판단할 수 없는 것」)은 `r.cases`에 구조 시험이 있을 때만 바뀐다(없으면 지금 글 그대로): 전체 판이면 `여러 스텝·반복·분기·parallel이 있는 시나리오의 집계, `를 떼고, 짧은 판이면 `여러 스텝·반복·분기·parallel이 있는 시나리오의 집계`를 `반복·분기·parallel·준비 스텝이 있는 시나리오의 집계`로 바꾼다. 전체 판의 「확인된 것」 글(`confirmed_text`의 `Suite::Full`) 끝에 ` 스텝이 여러 개인 시나리오(반복·분기·동시 분기·준비 스텝 포함)에서도 스텝별 건수와 회차·분기·묶음 수가 정답 서버 기록과 맞는다.`를 더한다 — `r.cases`에 구조 시험이 있을 때만(그래야 기존 표본·테스트의 글이 그대로다). 이를 위해 `confirmed_text`에 `has_structure: bool` 인자를 더한다.

7. **상세 표 머리의 설명**(`<p class="legend">`) 끝에, 구조 시험이 있을 때만 ` 「아래–위 한계」 칸은 Handicap 값이 정답 서버 기록이 정한 두 한계 사이에 있으면 일치다.`를 더한다.

8. **`raw.json`** — 항목마다 `"section"`(없으면 null), `"band_lower"`·`"band_upper"`(없으면 null)를 더한다. 시험마다, 구조 시험이면 `"steps": [{"name": …, "requests": …, "new_conn_requests": …}]`와 `"tags": {"vus": …, "iterations": …}`를 더한다(`iterations` = 본 스텝 기록의 서로 다른 (v, i) 수). 구조 시험이 아니면 두 키를 넣지 않는다.

9. **CSV**(`requests_csv`) — 머리줄을 `seq,first_on_conn,head_us,body_us,status,body_bytes,ending,step,v,i,l`로. 꼬리표가 없으면 빈 칸. `k`는 넣지 않는다.

10. **`CaseResult`** — 두 칸: `pub step_new_conn: Vec<(String, u64, u64)>`(스텝 이름, 요청 수, 새 연결 요청 수 — 시험 정의의 스텝 순서, 구조 시험이 아니면 빈 벡터), `pub tag_summary: Option<(u64, u64)>`(VU 수, 반복 수). `driver.rs`의 `run_suite_with`에서 기록으로 채운다. `CaseResult { … }` 리터럴은 `driver.rs` 1곳과 `report_test.rs`의 `case` 도우미다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/verify/tests/report_test.rs`에 더한다(이 파일의 기존 `item`·`count`·`case` 도우미와 표본 만들기 방식을 따른다).

| 테스트 | 단언 |
|---|---|
| `section_rows_render_once_per_section` | 소제목이 `run 전체`·`스텝 a`·`스텝 a`·`구조`인 네 항목 → HTML에 `<tr class="sub">`가 3번, `스텝 a` 소제목 줄이 1번 |
| `step_section_shows_new_conn_requests` | `step_new_conn = [("a", 100, 10)]` → `스텝 a <span class="meta">· 새 연결 요청 10건</span>`이 있다. 0이면 덧글이 없다 |
| `band_row_cells` | `band: Some((3999.0, 4000.0))`, 값 3999 → `3,999–4,000 <span class="meta">아래–위 한계</span>`, `<span class="meta">한계 안</span>`, 「일치」 |
| `band_row_outside` | 값 4001, 「불일치」 → `한계 밖`, 그 줄이 `<tr class="fail">` |
| `band_in_range_is_not_a_count_diff` | 띠 안 항목 하나만 있는 시험 → 요약 표의 「건수 차이」 칸이 `0` |
| `definitions_added_only_with_structure` | 구조 시험이 있으면 `<dt>요청 꼬리표</dt>`·`<dt>아래–위 한계로 판정하는 행</dt>`·`<dt>준비 스텝</dt>`가 있고, 없으면 셋 다 없다 |
| `limits_text_short_with_steps` | 짧은 판 + 구조 시험 → `반복·분기·parallel·준비 스텝이 있는 시나리오의 집계`가 있다. 구조 시험이 없는 짧은 판 → 옛 글 그대로 |
| `limits_text_full_drops_structure_phrase` | 전체 판 + 구조 시험 → `여러 스텝·반복·분기·parallel이 있는 시나리오의 집계`가 없다. 구조 시험이 없는 전체 판 → 그대로 있다 |
| `raw_json_has_section_and_band` | 항목의 `section`·`band_lower`·`band_upper`, 시험의 `steps`·`tags` |
| `raw_json_plain_case_has_no_steps_key` | 구조 시험이 아니면 `steps`·`tags` 키가 없고 항목의 `section`은 null |
| `csv_has_tag_columns_without_k` | 머리줄이 위 글자 그대로, `k`가 `Some("t7")`인 기록의 줄에 `t7`이 없다 |
| `style_has_sub_row_rule` | HTML에 `tr.sub td { background:#f1f3f8; font-weight:600; text-align:left; border-top:2px solid var(--line); }` |

기존 테스트 가운데 CSV 머리줄을 글자 그대로 단언하는 것이 있으면 새 머리줄로 고친다(이것은 R23이 정한 변화다). 그 밖의 기존 기대값은 고치지 않는다.

표본 만들기(`#[ignore]`인 `VERIFY_SAMPLE_OUT` 테스트)에 구조 시험 표본 하나를 더한다: `parallel` 모양으로 스텝 이름 하나를 16자(`abcdefghijklmnop`)로 바꾼 시험(소제목 `run 전체`, 스텝 넷, `구조`가 모두 들어가고 띠 항목 하나와 「불일치」 띠 항목 하나를 넣는다).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test report_test`
Expected: 새 테스트가 실패(컴파일 오류 또는 단언 실패).

- [ ] **Step 3: 구현한다** — 위 1–10.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 통과.

- [ ] **Step 5: 인쇄 폭에서 넘침을 잰다** — 표본을 만든다:

Run: `VERIFY_SAMPLE_OUT=/private/tmp/claude-501/verify-structure-sample cargo test -p handicap-verify --test report_test -- --ignored`

(폴더는 리터럴 경로로 적는다. 없으면 테스트가 만든다.) 만든 HTML을 로컬 정적 서버(`python3 -m http.server 8765 --bind 127.0.0.1 --directory /private/tmp/claude-501/verify-structure-sample`, background)로 띄우고 Playwright로 연다. 창 폭 718px에서 `@media print` 규칙을 화면에 입힌 뒤(기존 measurement-truth 때와 같은 방법 — print 규칙을 복사한 `<style>`을 넣는다) 모든 `td`·`th`에서 `scrollWidth > clientWidth`인 칸 수와, 표의 `getBoundingClientRect().right`가 `.sheet`의 오른쪽을 넘는 표 수를 센다. 둘 다 0이어야 한다. 0이 아니면 CSS를 임의로 고치지 말고 넘친 칸의 글자와 폭을 보고에 적는다. 정적 서버는 끝나면 `pkill -f "http.server 8765"`로 내린다. 목업과 나란히 놓고 소제목 줄·띠 칸의 모양이 같은지 스크린샷으로 본다(스크린샷은 워크트리의 `.playwright-mcp/` 아래에만 저장).

- [ ] **Step 6: 커밋** — `git add crates/verify`. 첫 줄: `feat(verify): 보고서에 스텝 소제목 줄과 아래-위 한계 칸 (verify-structure A5)`

---

## Task 6: 묶음에 넣기 — 전체 판 여섯, 짧은 판 `steps`, 컨트롤러 테스트

spec R21·R22·R25.

**Files:**
- Test: `crates/controller/tests/measurement_truth_test.rs`, `crates/verify/tests/cases_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/driver_test.rs`
- Modify: `crates/verify/src/cases.rs`(`suite`), `crates/verify/src/driver.rs`(`compare_case` → `compare_any`)

붙기 방식의 최소 버전(`MIN_VERSION`)은 0.19.0 그대로다(spec R24 — 새 시험이 읽는 리포트 칸과 꼬리표 변수가 v0.19.0에 있다). 고치지 않는다.

- [ ] **Step 1: 테스트를 고친다(먼저)**

`crates/verify/tests/cases_test.rs`에 더한다:

```rust
#[test]
fn suites_include_structure_cases() {
    let full: Vec<&str> = suite(Suite::Full).iter().map(|c| c.id).collect();
    assert_eq!(
        full,
        [
            "fixed", "mixed", "errors", "slow_body", "arrival", "submilli", "timeout", "conn_close",
            "steps", "loop", "loop_while", "branch", "parallel", "setup"
        ]
    );
    let short: Vec<&str> = suite(Suite::Short).iter().map(|c| c.id).collect();
    assert_eq!(short, ["fixed", "errors", "timeout", "steps"]);
}
```

묶음의 시험 목록·개수를 단언하는 기존 줄 다섯 곳을 새 목록에 맞춘다(이 다섯 곳만 — 줄 번호는 `grep -n`으로 다시 찾는다):

| 파일 · 테스트 | 찾는 명령 | 바꾸는 것 |
|---|---|---|
| `compare_test.rs` `suite_shapes` | `grep -n '"conn_close"' crates/verify/tests/compare_test.rs` | 전체 판 id 목록 끝에 `"steps", "loop", "loop_while", "branch", "parallel", "setup"`. 짧은 판 목록 → `["fixed", "errors", "timeout", "steps"]`(짧은 판의 `duration_secs`·`vus` 루프는 `steps`에도 그대로 맞는다) |
| `compare_test.rs` `condition_texts` | `grep -n 'fn condition_texts' -A40 crates/verify/tests/compare_test.rs` | 기대 목록(`want`)에 새 시험 여섯의 (id, condition) 줄을 Task 2의 condition 표 글자 그대로 더한다(`steps`는 `VU 10 · 20초`) |
| `compare_test.rs`의 허용 폭 표 테스트(`full.a_us(s.id, st)` 루프) | `grep -n 'for s in suite(Suite::Full)' crates/verify/tests/compare_test.rs` | 루프를 `suite(Suite::Full).into_iter().filter(|s| s.structure.is_none())`로(구조 시험은 `step_a_us`를 쓰고 `a_us`는 None이다) |
| `driver_test.rs` | `grep -n '\["fixed", "errors", "timeout"\]' crates/verify/tests/driver_test.rs` | → `["fixed", "errors", "timeout", "steps"]` |
| `driver_test.rs` | `grep -n 'run_posts.load' crates/verify/tests/driver_test.rs` | `3` → `4` |

`driver_test.rs`의 가짜 컨트롤러가 구조 시험의 리포트를 어떻게 돌려주는지에 따라 `steps`의 결과가 「실행 실패」나 「불일치」로 나올 수 있다 — 그 테스트들이 `steps`의 판정을 단언하지 않으면 그대로 두고, 단언하면(`grep -n 'c.id' crates/verify/tests/driver_test.rs`) 그 단언이 무엇을 지키는지 보고에 적은 뒤 기대를 새 시험에 맞게 좁힌다.

`crates/controller/tests/measurement_truth_test.rs`의 `short_suite_matches_truth`:
- `assert_eq!(ids, ["fixed", "errors", "timeout"])` → `["fixed", "errors", "timeout", "steps"]`.
- 라벨 다섯 개를 찾는 루프(`for p in prefixes { for label in [...] … }`)는 `c.id != "steps"`일 때만 돈다.
- 모든 항목 「일치」 단언 루프는 `steps`에도 그대로 돈다.
- `steps`에 대해 더한다: `compared(c)`에 `section`이 `Some("스텝 a")`·`Some("스텝 b")`·`Some("스텝 c")`·`Some("구조")`인 항목이 각각 하나 이상 있다. `스텝 a`의 `요청 수`의 `truth`가 0보다 크다.
- 되돌려 확인(파일 끝에 더한다 — R22): `steps`의 기록·리포트로
  1. `스텝 b` 기록 하나를 복제해 순번만 올려 더함 → `compare_any` 결과에서 `스텝 b`의 `요청 수`가 「불일치」.
  2. 리포트 `steps[]`에서 `step_id`가 `01HX0000000000000000000012`인 줄의 `count`를 +1 → `스텝 b`의 `요청 수`가 「불일치」이고 `스텝 a`의 `요청 수`는 「일치」.
  3. 한 VU의 기록 둘의 `t_read`를 같은 시각으로 → `구조`의 `VU 번호 겹침`이 「불일치」.

  (소제목과 라벨로 찾는 도우미 `item_in(items, section, label)`을 이 파일에 더한다.)

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test cases_test suites_include_structure_cases`
Expected: 실패(묶음에 아직 없다).

- [ ] **Step 3: 구현한다** — `suite(Suite::Short)`의 벡터 끝에 `steps_case(5, 3)`, `suite(Suite::Full)`의 벡터 끝에 `structure_cases()`를 잇는다. `driver.rs`의 `compare_case(&spec, …)` 호출과 `use`를 `compare_any`로 바꾼다.

- [ ] **Step 4: 워커를 빌드하고 짧은 판을 돌린다**

Run: `cargo build -p handicap-worker`
Run: `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: 통과. **통과하지 않으면** — 건수 항목이 「불일치」이거나 띠 밖이면 고치려 들지 말고 멈춘다: 어느 항목이 어떤 값(정답·Handicap)으로 어긋났는지와 `--dump-requests` 재현 방법을 보고에 적고 orchestrator에게 넘긴다(Global Constraints). 응답 시간의 위쪽 한계는 이 시점에 판정하지 않는다(표가 None).

- [ ] **Step 5: 짧은 판이 느려진 만큼을 잰다** — 같은 명령을 한 번 더 돌려 `short_suite_matches_truth`의 걸린 시간(nextest 출력의 초)을 보고에 적는다(Task 7이 build-log 재료로 쓴다). master의 같은 테스트 시간은 orchestrator가 넘긴다.

- [ ] **Step 6: 20회 반복으로 흔들림을 본다**

Run: `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth --stress-count 20`

Expected: 20번 모두 통과. 한 번이라도 건수·띠·순서 항목이 어긋나면 멈춰 보고한다(그 출력 전체를 `.superpowers/sdd/`에 남긴다).

- [ ] **Step 7: 커밋** — `git add crates/verify crates/controller/tests/measurement_truth_test.rs`. 첫 줄: `feat(verify): 전체 판에 구조 시험 여섯, 짧은 판에 steps (verify-structure A6)`

---

## Task 7: 실측 — 전체 판 5번, 허용 폭 표, 문서

spec R19·R25, §8의 라이브. **이 task는 orchestrator가 직접 한다**(실측값을 보고 멈출지 판단해야 한다 — subagent에게 넘기지 않는다).

**Files:**
- Test: `crates/verify/tests/compare_structured_test.rs`(허용 폭 표 읽기 테스트)
- Modify: `crates/verify/src/tolerance.rs`, `scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`, `docs/superpowers/specs/2026-12-05-verify-structure-design.md`(§3.3 표·§9를 실측에 맞춰), `crates/verify/CLAUDE.md`(새 함정 한 줄)

- [ ] **Step 1: 전체 판을 한 번 돌려 건수·띠부터 본다**

Run: `just verify-measurement --out /private/tmp/claude-501/verify-structure-run1 --dump-requests`

Expected: 새 시험 여섯의 건수·구조 항목이 모두 「일치」(응답 시간 위쪽은 아직 「판정하지 않음」). **건수가 어긋나거나 값이 띠 밖이면 여기서 멈춘다** — 재현(같은 명령 3번), 어긋난 항목의 정답·Handicap 값, CSV에서 그 스텝·VU·반복의 줄을 모아 사용자에게 보고한다. 띠를 넓히거나 시험 조건을 바꾸지 않는다. 특히 볼 것(spec §9): 준비 스텝 주소의 `i`가 0인지, `setup` run이 `completed`로 끝나는지, 띠 항목이 띠 안인지.

- [ ] **Step 2: 부하기가 과부하가 아닌지 본다** — 새 시험이 도는 동안 부하기 프로세스의 CPU를 본다(`pgrep -P <컨트롤러 PID>`로 부하기 PID를 찾고 `ps -o time= -p <PID>`의 차이 ÷ 경과 시간; `ps %cpu`는 쓰지 않는다). 코어 하나의 70%를 넘으면 그 시험의 VU를 줄인다(10 → 5): **먼저** `cases_test.rs`·`compare_test.rs`의 condition 기대 글자를 고치고(tdd-guard), 그다음 `cases.rs`와 spec §3.3 표를 고친 뒤 Step 1부터 다시.

- [ ] **Step 3: `scripts/measurement-tolerances.py`가 소제목과 띠를 읽게 한다** — 네 곳을 고친다(`section`이 없는 옛 `raw.json`과 기존 시험의 출력은 지금 그대로여야 한다 — 고치기 전후에 `docs/measurement/`에 보관된 옛 `raw.json`으로 돌려 출력이 같은지 `diff`로 본다):
  1. **줄의 열쇠에 소제목을 넣는다** — 지금 `(시험 id, 라벨)`인 열쇠를 `(시험 id, section 또는 빈 글자, 라벨)`로. 그러지 않으면 스텝마다 있는 `요청 수`·`본문까지 p50`이 한 줄로 합쳐진다. 칸의 이름은 「시험 / 소제목 / 통계」. 통계 칸을 모으는 표(`cells`)의 열쇠에도 소제목을 넣는다. 소제목 칸은 빈 글자가 아닐 때만 찍는다(옛 출력과 같아야 하므로).
  2. **띠 항목은 차이로 판정하지 않는다** — `band_lower`가 null이 아닌 항목은 `d != 0`을 보지 않고 `verdict`가 「일치」인지만 본다(띠 안의 값은 정답 칸과 달라도 일치다). 지금 건수 검사(`if it["unit"] == "count": if d != 0 or …`)에 그 갈래를 더한다.
  3. **`b_ms`(다운로드 시간 여유)에 새 millis 줄을 섞지 않는다** — 지금은 단위가 millis인 줄을 모두 모은다. 라벨이 `묶음 시간 `으로 시작하거나 `준비 응답 시간 `으로 시작하는 줄은 뺀다. 묶음 시간은 따로 모아 `group_a_ms` 표로 낸다.
  4. **`--short`에 `steps`를 넣는다** — 지금 `cid not in ("fixed", "errors")`로 거르는 곳에 `steps`를 더하고, `steps`는 소제목마다(run 전체·스텝 a·b·c) p50 줄을 낸다.
 도출 규칙은 그대로다(전체 판: 최대 차이의 3배를 100µs 단위로 올림, 최소 300; 짧은 판 p50: 10배를 1,000µs 단위로 올림). 묶음 시간(단위 millis, 라벨 `묶음 시간 p50`·`p95`)은 최대 차이의 3배를 1ms 단위로 올림(최소 2). 표준 라이브러리만 쓴다. 스크립트 머리 설명도 고친다.

- [ ] **Step 4: 전체 판 5번 · 짧은 판 10번을 재고 표를 뽑는다**

전체 판: `just verify-measurement --out /private/tmp/claude-501/verify-structure-full-<n>`을 n = 1…5로(단독 호출 다섯 번, 사이에 다른 cargo 금지).
짧은 판: `./target/release/handicap-verify --spawn <컨트롤러 절대 경로> --worker-bin <부하기 절대 경로> --suite short --out /private/tmp/claude-501/verify-structure-short-<n>`을 n = 1…10으로.
표: `python3 scripts/measurement-tolerances.py <raw.json 다섯 개>`와 `python3 scripts/measurement-tolerances.py --short <raw.json 열 개>`.

스크립트가 종료 코드 1(아래 한계를 깬 항목·건수 불일치)을 내면 멈춰 보고한다.

- [ ] **Step 5: 실패하는 테스트를 쓴다(`tolerance.rs`를 고치기 전에)** — `compare_structured_test.rs`에 `full_table_has_measured_values`: `Tolerances::for_os("macos", Suite::Full)`에서 여섯 시험의 (run 전체 + 스텝마다) × (최소·평균·p50·p95·p99)의 `step_a_us`가 모두 `Some`이고 300 이상, `group_a_ms("parallel", P50)`·`P95`가 `Some`. `Suite::Short`에서 `step_a_us("steps", "", P50)`와 스텝 a·b·c의 P50이 `Some`, 다른 통계는 `None`.

- [ ] **Step 6: `tolerance.rs`에 표를 넣는다** — Step 4의 표 값 그대로(손으로 올리거나 내리지 않는다). 표 위 주석에 잰 날짜·기기·횟수를 적는다(기존 주석과 같은 꼴).

- [ ] **Step 7: 새 표로 전체 판을 한 번 더 돌려 모두 「일치」인지 본다** — `just verify-measurement --out /private/tmp/claude-501/verify-structure-final`. 일치 수 / 전체 수를 적는다. 허용 폭을 넘는 칸이 나오면 덮지 않고 멈춰 보고한다.

- [ ] **Step 8: 실제 보고서의 넘침을 잰다** — Step 7의 `report.html`을 Task 5 Step 5와 같은 방법으로 718px 인쇄 규칙에서 잰다(넘친 칸 0, 넘친 표 0). 붙기 방식도 한 번: `just run-controller`로 띄운 컨트롤러(포트가 남의 것이 아닌지 `lsof`로 먼저 확인)에 `--controller http://127.0.0.1:<그 포트>`로 붙여 새 시험이 도는지 본다.

- [ ] **Step 9: 문서** — `docs/dev/measurement-verification.md`에 새 시험 여섯의 조건, 허용 폭 표와 그 명령·횟수·날짜, 전체 판·짧은 판의 실측 길이, 띠 항목의 뜻을 더한다. spec §3.3 표와 §9를 실측에 맞춰 고친다(바뀐 것이 없으면 §9의 조각 A 항목에 「확인함(날짜)」을 적는다). `crates/verify/CLAUDE.md`에 한 줄: 구조 시험의 값은 `step_id`로 찾고 띠는 넓히지 않는다는 것과 출처 태그 `(verify-structure)`.

- [ ] **Step 10: 게이트와 커밋**

Run: `cargo nextest run -p handicap-verify`
Run: `just verify-measurement-deps`
`git add crates/verify scripts/measurement-tolerances.py docs/dev/measurement-verification.md docs/superpowers/specs/2026-12-05-verify-structure-design.md`. 첫 줄: `feat(verify): 구조 시험의 허용 폭 실측값과 문서 (verify-structure A7)`

---

## 끝난 뒤 (plan 밖 — 슬라이스 파이프라인)

1. `handicap-reviewer` 브랜치 전체 리뷰(BASE = `git merge-base master HEAD`). 초점: 기존 시험 8개의 항목·라벨·허용 폭이 그대로인지, `compare_case`에서 뗀 `run_count_items`가 결과를 바꾸지 않았는지, 리포트 칸을 `step_id`로 찾는지.
2. 보안 게이트: `finish-slice` §0의 grep을 직접 돌린다. 이 조각은 요청 실행·템플릿·환경·데이터셋 코드를 건드리지 않지만, 정답 서버가 요청의 글자(쿼리)를 읽어 기록·CSV에 쓰므로 grep 결과와 무관하게 `security-reviewer`에게 `parse_target`·CSV·JSON 본문을 보인다.
3. 라이브 검증 = Task 7(전체 판 실측). 결과 보고서를 `docs/measurement/`에 보관할지는 사용자에게 묻는다.
4. `/finish-slice` — build-log·roadmap(§A20 ③a 조각 A 끝, 조각 B 남음, 구조를 섞은 시험·데이터셋 바인딩은 §B 후보)·상태줄. **master 머지와 push는 사용자 승인 뒤에.**
