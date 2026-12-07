# verify-memory Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 검증 도구(`handicap-verify`)가 대상이 준 줄·키 수만큼 보고서 행이나 맵을 만들던 다섯 자리를 막는다 — 정상 대상에서는 보고서가 그대로다.

**Architecture:** `compare.rs`에 상수 `EXTRA_ROWS = 20`과 「보이지 않은 나머지」 행을 더하고 네 자리(부하기·상태 코드·회차·종료 회차)가 그것을 쓴다. `report_seconds`는 범위를 받아 읽으면서 거른다. 구동부는 새 입구 `compare_with_seconds` 하나만 불러 `SecondData`를 시험마다 한 번 만든다.

**Tech Stack:** Rust(`crates/verify`), `serde_json`. 새 의존성 없음.

**Spec:** `docs/superpowers/specs/2026-12-07-verify-memory-design.md` (아래 「spec」). 요구사항 번호 R1–R9, 테스트 번호 T1–T6은 spec의 것이다.

REVIEW-GATE: APPROVED

(spec 4회차 · plan 2회차에 `spec-plan-reviewer` clean APPROVE, 2026-12-07)

## Global Constraints

- 바뀌는 곳은 `crates/verify`(소스·테스트)와 문서뿐이다. 엔진·워커·컨트롤러·proto·DB·UI는 건드리지 않는다. `crates/controller/tests/measurement_truth_test.rs`도 고치지 않는다.
- 새 의존성 금지(`handicap-*`·`hyper`·`hdrhistogram` 포함 — `crates/verify/CLAUDE.md`).
- `EXTRA_ROWS`는 `20`. 나머지 행 라벨은 글자 그대로: 「보이지 않은 나머지 부하기 줄」·「<앞말>보이지 않은 나머지 상태 코드」·「보이지 않은 나머지 회차」·「보이지 않은 나머지 종료 회차」.
- 범위 밖 초의 덧말은 글자 그대로: 「정답 기록의 앞뒤 60초 밖인 리포트 초 줄 {n}개(초 번호는 싣지 않음)」.
- 넘치지 않으면 나머지 행을 **만들지 않는다**(값 0인 행도 안 됨).
- 지금 있는 테스트는 고치지 않는다. 예외는 Task 3에 이름으로 적은 셋뿐이다. 새 테스트는 지금 있는 테스트 파일 끝에 더하기만 한다.
- 지금 있는 공개 함수 `compare_any`·`compare_case`·`compare_structured`·`second_rows`의 이름·인자·결과는 그대로다.
- 허용 폭(`tolerance.rs`)·시험 조건(`cases.rs`)은 건드리지 않는다.
- 커밋: 격리 세션은 복합 명령을 거부한다 — `git add <파일…>`과 `git commit -F <메시지 파일>`을 따로 부르고(메시지 파일은 Write 도구로 스크래치 폴더에), 파이프(`| tail` 등)·`--no-verify` 금지. 커밋은 cargo 게이트(수 분)를 돌리므로 단일 호출·제한 600000ms. 메시지 끝에 `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- 테스트 실행: `cargo nextest run -p handicap-verify <이름 필터>`. `ui/src`는 건드리지 않으므로 UI 테스트 스텝은 없다.
- 줄 번호는 base `84dcadc3`(= master `316ace64` + spec 커밋) 기준이다. 앞 task가 줄을 밀므로 편집 전에 `grep -n`으로 다시 찾는다.

## Review Focus

spec이 암시하지만 이름 붙은 테스트가 없으면 놓치기 쉬운 것 — 각 줄의 테스트를 그 코드의 task에 넣었다.

1. 부하기 수가 20대를 넘는 정상 시험(지금은 없음)에서 `ordinal_label`이 `(21)` 꼴로 바뀌는 것과 상한이 섞이지 않는다 — 상한은 「부하기 수 + 20」이라 정상 줄은 잘리지 않는다 → Task 1 `fanout_cap_boundaries`의 「줄 22개 → 나머지 행 없음」.
2. 상태 코드 키 `"200"`·`"0200"`이 한 코드로 읽히는 리포트에서 나머지 수를 날 키 수로 세면 틀린다 → Task 1 `status_rest_counts_distinct_codes`.
3. `worker_breakdown` 줄의 `count`가 없거나 숫자가 아닌(NaN) 줄이 잔뜩일 때도 행 수가 상한을 지킨다 → Task 1 `fanout_cap_holds_for_nan_rows`.
4. 범위 밖 `ts_second`가 `i64::MIN`·`i64::MAX`일 때 범위 비교가 넘치지 않는다(지금 테스트가 본다 — 고친 뒤에도 그 테스트가 남는다) → Task 3 Step 1의 예외 ②.
5. 리포트에 `windows`가 없을 때(`None`)와 있지만 모두 범위 밖일 때(빈 맵 + stray)가 섞이지 않는다 → Task 3 `report_seconds_filters_while_reading`.

---

### Task 1: `EXTRA_ROWS`와 나머지 행 — 부하기(A)·상태 코드(B)

**Files:**
- Modify: `crates/verify/src/compare.rs` — `status_items`(`grep -n 'fn status_items'` → 649), `fanout_items`(`grep -n 'let n = (f.workers as usize).max'` → 1654), `handicap_zero` 근처(1290)에 도우미
- Test: `crates/verify/tests/compare_structured_test.rs`(끝에 더한다)

**Interfaces:**
- Produces (Task 2가 쓴다): `pub const EXTRA_ROWS: usize = 20;` 와 `fn rest_item(label: &str, hidden: usize) -> Option<Item>` — `hidden == 0`이면 `None`, 아니면 `Some(handicap_zero(label, hidden as f64))`(기대값 0·기준 「기대값」·잰 쪽 「Handicap」, 늘 불일치).

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`compare_structured_test.rs` 끝. `use handicap_verify::compare::{…}`에 `EXTRA_ROWS`를 더한다.)

```rust
fn label_count(v: &[Item], prefix: &str) -> usize {
    v.iter().filter(|i| i.label.starts_with(prefix)).count()
}

fn by_label<'a>(v: &'a [Item], label: &str) -> Option<&'a Item> {
    v.iter().find(|i| i.label == label)
}

/// 부하기 2대(fanout_rate, 요청 수 38·40) + 요청 수 count인 줄 extra개.
fn rate_run_with_extra(extra: usize, count: u64) -> Vec<Item> {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let mut rows = RATE_WORKERS.to_vec();
    rows.extend(std::iter::repeat_n((count, 0), extra));
    run(&sp, &l, rate_report(&sp, &l, &rows))
}

const REST_WORKERS: &str = "보이지 않은 나머지 부하기 줄";

#[test]
fn extra_rows_is_twenty() {
    assert_eq!(EXTRA_ROWS, 20);
}

/// spec T1: 부하기 2대. 줄 22개까지는 모두 보이고, 23개부터 나머지 행.
#[test]
fn fanout_cap_boundaries() {
    let v = rate_run_with_extra(20, 0); // 줄 22개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    assert!(by_label(&v, REST_WORKERS).is_none());

    let v = rate_run_with_extra(21, 0); // 줄 23개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    let rest = by_label(&v, REST_WORKERS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    // 자리: 오류 수 묶음 뒤, 합계 앞.
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_WORKERS).unwrap();
    assert!(labels[at - 1].starts_with("부하기별 오류 수 "));
    assert_eq!(labels[at + 1], "부하기별 합계 = 요청 수");
}

#[test]
fn fanout_cap_holds_for_ten_thousand_rows() {
    let v = rate_run_with_extra(9_998, 1); // 줄 10,000개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    assert_eq!(by_label(&v, REST_WORKERS).unwrap().measured, 9_978.0);
    // 「부하기 수」와 합계는 모든 줄로 계산한다: 38 + 40 + 9,998 = 10,076.
    assert_eq!(find(&v, "구조", "부하기 수").measured, 10_000.0);
    assert_eq!(
        find(&v, "구조", "부하기별 합계 = 요청 수").measured,
        10_076.0
    );
}

/// Review Focus 3: count가 없는 줄이 잔뜩이어도 행 수는 상한을 지킨다.
#[test]
fn fanout_cap_holds_for_nan_rows() {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let mut r = rate_report(&sp, &l, RATE_WORKERS);
    let rows = r["worker_breakdown"].as_array_mut().unwrap();
    for _ in 0..100 {
        rows.push(json!({ "worker_id": "X" }));
    }
    let v = run(&sp, &l, r);
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(by_label(&v, REST_WORKERS).unwrap().measured, 80.0);
}

/// run 전체 상태 코드에 리포트에만 있는 숫자 코드 n개(값 1)를 더한다: 600, 601, …
fn steps_run_with_codes(n: u64, odd: &[&str]) -> Vec<Item> {
    let sp = spec("steps");
    let l = steps_log();
    let mut r = matching_report(&sp, &l);
    let dist = r["status_distribution"].as_object_mut().unwrap();
    for c in 0..n {
        dist.insert((600 + c).to_string(), json!(1));
    }
    for k in odd {
        dist.insert((*k).to_string(), json!(1));
    }
    run(&sp, &l, r)
}

const REST_CODES: &str = "보이지 않은 나머지 상태 코드";

fn run_code_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.section.as_deref() == Some("run 전체") && i.label.starts_with("상태 코드 6"))
        .count()
}

/// spec T2.
#[test]
fn status_cap_boundaries() {
    let v = steps_run_with_codes(20, &[]);
    assert_eq!(run_code_rows(&v), 20);
    assert!(find_opt(&v, "run 전체", REST_CODES).is_none());

    let v = steps_run_with_codes(21, &[]);
    assert_eq!(run_code_rows(&v), 20);
    // 작은 코드부터 보인다: 600…619는 있고 620은 없다.
    assert!(find_opt(&v, "run 전체", "상태 코드 619").is_some());
    assert!(find_opt(&v, "run 전체", "상태 코드 620").is_none());
    let rest = find_opt(&v, "run 전체", REST_CODES).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
}

/// 숫자 15개 + 숫자 아닌 키 10개 → 숫자 15 · 숫자 아닌 키 5 · 나머지 5.
#[test]
fn status_cap_numeric_first_then_odd_keys() {
    let odd = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"];
    let v = steps_run_with_codes(15, &odd);
    assert_eq!(run_code_rows(&v), 15);
    for k in &odd[..5] {
        assert!(find_opt(&v, "run 전체", &format!("상태 코드 {k}")).is_some(), "{k}");
    }
    for k in &odd[5..] {
        assert!(find_opt(&v, "run 전체", &format!("상태 코드 {k}")).is_none(), "{k}");
    }
    assert_eq!(find_opt(&v, "run 전체", REST_CODES).unwrap().measured, 5.0);
}

/// Review Focus 2: "0600"…은 600…과 같은 코드라 나머지 수에 따로 세지 않는다.
#[test]
fn status_rest_counts_distinct_codes() {
    let sp = spec("steps");
    let l = steps_log();
    let mut r = matching_report(&sp, &l);
    let dist = r["status_distribution"].as_object_mut().unwrap();
    for c in 0..21u64 {
        dist.insert((600 + c).to_string(), json!(1));
        dist.insert(format!("0{}", 600 + c), json!(1));
    }
    let v = run(&sp, &l, r);
    assert_eq!(find_opt(&v, "run 전체", REST_CODES).unwrap().measured, 1.0);
}

/// 앞말이 나머지 행 라벨에 붙는다(준비 구간).
#[test]
fn status_rest_label_keeps_prefix() {
    let sp = spec("setup");
    let l = setup_log();
    let mut r = setup_report(&sp, &l);
    let dist = r["setup"]["steps"][0]["status_counts"].as_object_mut().unwrap();
    for c in 0..21u64 {
        dist.insert((600 + c).to_string(), json!(1));
    }
    let v = run(&sp, &l, r);
    assert_eq!(
        by_label(&v, "준비 보이지 않은 나머지 상태 코드").unwrap().measured,
        1.0
    );
}

/// 큰 입력: 숫자 코드 10,000개(600…10599)여도 run 전체의 리포트-전용 행은 20개.
#[test]
fn status_cap_holds_for_ten_thousand_codes() {
    let v = steps_run_with_codes(10_000, &[]);
    let extra = v
        .iter()
        .filter(|i| {
            i.section.as_deref() == Some("run 전체")
                && i.label.starts_with("상태 코드 ")
                && i.truth == 0.0
        })
        .count();
    assert_eq!(extra, 20);
    assert_eq!(find_opt(&v, "run 전체", REST_CODES).unwrap().measured, 9_980.0);
}
```

`find_opt`는 `find`의 `Option` 판이다(같은 파일에 더한다): `fn find_opt<'a>(items: &'a [Item], section: &str, label: &str) -> Option<&'a Item>`.

구현 전 확인(값이 다르면 멈춰 보고): `steps_log()`·`matching_report`가 만드는 run 전체 상태 코드에 600 이상이 없다(`grep -n 'fn steps_log' -A 14 crates/verify/tests/compare_structured_test.rs`), 시험 id `steps`·`setup`·`fanout_rate`가 있다(`grep -n -e '"steps",' -e '"setup",' -e '"fanout_rate",' crates/verify/src/cases.rs` → 364·470·610).

- [ ] **Step 2: 테스트가 실패하는지 본다**

Run: `cargo nextest run -p handicap-verify --test compare_structured_test extra_rows fanout_cap status_cap status_rest`
Expected: 컴파일 실패(`EXTRA_ROWS` 없음). 상수만 먼저 더해 다시 돌리면 `fanout_cap_boundaries`가 「22」 대신 23으로, `status_cap_boundaries`가 20 대신 21로 FAIL.

- [ ] **Step 3: 구현한다** (`crates/verify/src/compare.rs`)

1. `pub const EXTRA_ROWS: usize = 20;` — 문서 주석: 「그 자리가 기다리는 것 밖의 줄·키를 몇 개까지 행으로 보여 주나. 기다리는 것(시험이 정한 부하기 수·회차 범위, 정답 서버가 내보낸 상태 코드)은 수와 무관하게 모두 행이 된다.」
2. `fn rest_item(label: &str, hidden: usize) -> Option<Item>`(Interfaces 참고).
3. `fanout_items`: `n`을 `shown = n.min(f.workers as usize + EXTRA_ROWS)`로 잘라 두 `for`가 `0..shown`을 돈다. 두 번째 `for` 뒤·`summary_count` 앞에 `out.extend(rest_item("보이지 않은 나머지 부하기 줄", n - shown));`. 「부하기 수」 행·합계 행·`measured_pairs` 정렬은 그대로(모든 줄).
4. `status_items`:
   - 리포트 맵을 한 번 돌며 숫자 키는 `BTreeSet<u16>`에 모은다(지금처럼; 65,536개가 끝). 숫자가 아닌 키는 **모으지 않고** 뒤에서 다시 돈다.
   - 리포트에만 있는 숫자 코드 = 그 집합 − 정답 코드. 지금의 표시 순서(오름차순, 0은 맨 뒤 — `sort_by_key(|&c| if c == 0 { u32::MAX } else { u32::from(c) })`)로 놓고 앞에서 `EXTRA_ROWS`개만 남긴다. `hidden_codes` = 남기지 않은 수.
   - 행으로 만드는 코드 = 정답 코드 ∪ 남긴 리포트-전용 코드를 같은 표시 순서로. (정답 코드와 리포트 코드가 한 순서로 섞이는 지금 모양 그대로.)
   - 숫자가 아닌 키: 남은 자리 `EXTRA_ROWS − (남긴 리포트-전용 코드 수)`만큼만 `Vec<&String>`에 담고(맵이 도는 순서), 나머지는 `hidden_odd`로 센다.
   - 숫자 아닌 키 행들 뒤에 `out.extend(rest_item(&format!("{prefix}보이지 않은 나머지 상태 코드"), hidden_codes + hidden_odd));`.

- [ ] **Step 4: 테스트가 통과하는지 본다**

Run: `cargo nextest run -p handicap-verify`
Expected: 전부 PASS(새 테스트 포함, 지금 있는 테스트 무수정).

- [ ] **Step 5: 되돌려 확인** — `shown`을 잠깐 `n`으로 되돌려 `fanout_cap_boundaries`·`fanout_cap_holds_for_ten_thousand_rows`·`fanout_cap_holds_for_nan_rows`가 FAIL하는 것을, 합계를 잠깐 보이는 줄만 더하게 바꿔 `fanout_cap_holds_for_ten_thousand_rows`가 FAIL(10,076 대신 98)하는 것을, `status_items`의 자르기(`EXTRA_ROWS`개만 남기는 줄)를 잠깐 빼 `status_cap_*`·`status_rest_*`가 FAIL하는 것을 보고 원복 → PASS. 본 결과(어느 테스트가 어떤 값으로 빨개졌는지)를 리포트에 적는다.

- [ ] **Step 6: 커밋** — `git add crates/verify/src/compare.rs crates/verify/tests/compare_structured_test.rs` 뒤 `git commit -F <메시지 파일>`. 제목: `feat(verify): 리포트에만 있는 부하기 줄·상태 코드는 20개까지만 행으로 (verify-memory 1)`

---

### Task 2: 회차(C)·종료 회차(D)

**Files:**
- Modify: `crates/verify/src/compare.rs` — `loop_items`(`grep -n 'fn loop_items'` → 1707)·`while_items`(1760)와 그 둘을 부르는 자리(`grep -n 'loop_items(\|while_items('` → 1573·1575·1576; 격리 세션에서는 `-e` 둘로)
- Test: `crates/verify/tests/compare_structured_test.rs`(끝에 더한다)

**Interfaces:**
- Consumes: Task 1의 `EXTRA_ROWS`, `rest_item`.
- Produces: `loop_items(s, main, steps, repeat: Option<u32>, bound: u32, out)` — `bound`는 기다리는 `loop_index`의 수(횟수 반복 `repeat`, 조건 반복 `max`). `while_items(s, main, report, max: u32, out)`. `repeat: Option<u32>`의 뜻(「회차 줄 수」 행을 만들지)은 그대로다 — 조건 반복은 지금처럼 `None`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```rust
const REST_LOOPS: &str = "보이지 않은 나머지 회차";
const REST_EXITS: &str = "보이지 않은 나머지 종료 회차";

/// 횟수 반복(repeat 3)의 리포트 loop_breakdown에 범위 밖 loop_index를 extra개 더한다: 3, 4, …
fn loop_run_with_extra(extra: u64) -> Vec<Item> {
    let sp = spec("loop");
    let l = loop_log();
    let mut r = loop_report(&sp, &l);
    let rows = step_row(&mut r, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    for k in 0..extra {
        rows.push(json!({ "loop_index": 3 + k, "count": 1, "error_count": 0 }));
    }
    run(&sp, &l, r)
}

fn loop_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.label.starts_with("회차 ") && i.label.ends_with(" 요청 수"))
        .count()
}

/// spec T3 (C, 리포트 쪽).
#[test]
fn loop_cap_boundaries() {
    let v = loop_run_with_extra(20);
    assert_eq!(loop_rows(&v), 23); // 범위 안 3 + 범위 밖 20
    assert!(by_label(&v, REST_LOOPS).is_none());

    let v = loop_run_with_extra(21);
    assert_eq!(loop_rows(&v), 23);
    assert!(by_label(&v, "회차 23 요청 수").is_some()); // loop_index 22
    assert!(by_label(&v, "회차 24 요청 수").is_none()); // loop_index 23
    let rest = by_label(&v, REST_LOOPS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_LOOPS).unwrap();
    assert_eq!(labels[at - 1], "회차 23 요청 수");
    assert_eq!(labels[at + 1], "상한을 넘은 회차 줄");

    let v = loop_run_with_extra(10_000);
    assert_eq!(loop_rows(&v), 23);
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 9_980.0);
    // 「회차 줄 수」는 모든 줄로 센다.
    assert_eq!(find(&v, "구조", "회차 줄 수").measured, 10_003.0);
}

/// spec T3 (C, 정답 기록 쪽): 대상이 l=3…23(21개)을 지어 보낸 경우.
#[test]
fn loop_cap_counts_truth_side_keys() {
    let sp = spec("loop");
    let mut l = loop_log();
    let report = loop_report(&sp, &l);
    let t0 = Instant::now();
    for k in 0..21u32 {
        let seq = l.records.len() as u64;
        l.records
            .push(rec(t0, seq, "l", 0, 0, Some(3 + k), 50_000 + u64::from(k) * 100, 10));
    }
    let v = items(compare_structured(&sp, &l, &one(report), &tol()));
    assert_eq!(loop_rows(&v), 23);
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
}

/// 정답 쪽 11개(l=3…13) + 리포트 쪽 10개(loop_index 14…23) = 범위 밖 21개 → 작은 값부터 20개.
#[test]
fn loop_cap_merges_both_sides() {
    let sp = spec("loop");
    let mut l = loop_log();
    let mut report = loop_report(&sp, &l);
    let rows = step_row(&mut report, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    for k in 14..24u64 {
        rows.push(json!({ "loop_index": k, "count": 1, "error_count": 0 }));
    }
    let t0 = Instant::now();
    for k in 3..14u32 {
        let seq = l.records.len() as u64;
        l.records
            .push(rec(t0, seq, "l", 0, 0, Some(k), 50_000 + u64::from(k) * 100, 10));
    }
    let v = items(compare_structured(&sp, &l, &one(report), &tol()));
    assert_eq!(loop_rows(&v), 23);
    assert!(by_label(&v, "회차 23 요청 수").is_some());
    assert!(by_label(&v, "회차 24 요청 수").is_none());
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
}

fn exit_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.label.ends_with("회차에서 끝난 반복 수"))
        .count()
}

/// 조건 반복(max 5)의 buckets에 pass를 from부터 n개 더한다.
fn while_run_with_passes(from: u64, n: u64) -> Vec<Item> {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut b = three_buckets();
    for k in 0..n {
        b.as_array_mut().unwrap().push(bucket(json!(from + k), 1));
    }
    run(&sp, &l, while_report(&sp, &l, 3, 6, b))
}

/// spec T3 (D).
#[test]
fn while_cap_boundaries() {
    // 범위 안(1…5)은 세지 않는다: pass 4·5를 더해도 나머지 행이 없다.
    let v = while_run_with_passes(4, 2);
    assert_eq!(exit_rows(&v), 5);
    assert!(by_label(&v, REST_EXITS).is_none());

    // 범위 밖 6…25(20개): 모두 보인다.
    let v = while_run_with_passes(6, 20);
    assert_eq!(exit_rows(&v), 23); // 1·2·3 + 20
    assert!(by_label(&v, REST_EXITS).is_none());

    // 범위 밖 6…26(21개): 20개 + 나머지 행.
    let v = while_run_with_passes(6, 21);
    assert_eq!(exit_rows(&v), 23);
    assert!(by_label(&v, "25회차에서 끝난 반복 수").is_some());
    assert!(by_label(&v, "26회차에서 끝난 반복 수").is_none());
    let rest = by_label(&v, REST_EXITS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_EXITS).unwrap();
    assert_eq!(labels[at - 1], "25회차에서 끝난 반복 수");
    assert_eq!(labels[at + 1], "회차 칸을 넘은 종료 줄");

    let v = while_run_with_passes(6, 10_000);
    assert_eq!(exit_rows(&v), 23);
    assert_eq!(by_label(&v, REST_EXITS).unwrap().measured, 9_980.0);
}

/// 조건 반복의 회차 요청 수(C)도 max 5가 범위다: 정답 회차 0…2는 범위 밖 수에 들지 않고,
/// 리포트에만 있는 loop_index 5…25(21개)는 20개 + 나머지 행.
#[test]
fn while_loop_rows_use_max_as_bound() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut r = while_report(&sp, &l, 3, 6, three_buckets());
    let rows = step_row(&mut r, step_id(&sp, "w"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    rows.push(json!({ "loop_index": 3, "count": 1, "error_count": 0 }));
    rows.push(json!({ "loop_index": 4, "count": 1, "error_count": 0 }));
    for k in 5..26u64 {
        rows.push(json!({ "loop_index": k, "count": 1, "error_count": 0 }));
    }
    let v = run(&sp, &l, r);
    assert_eq!(loop_rows(&v), 25); // 범위 안 0…4 다섯 + 범위 밖 20
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
    // 조건 반복에는 「회차 줄 수」 행을 만들지 않는다(지금과 같다).
    assert!(by_label(&v, "회차 줄 수").is_none());
}

/// 범위 안이어도 어느 쪽에도 없는 키는 행으로 만들지 않는다(US3): 정상 조건 반복에 4·5회차 행이 없다.
#[test]
fn in_range_keys_are_not_forced() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, three_buckets()));
    assert_eq!(exit_rows(&v), 3);
    assert_eq!(loop_rows(&v), 3);
}
```

구현 전 확인(다르면 멈춰 보고): `rec`의 인자 순서(`grep -n 'fn rec' -A 12 crates/verify/tests/compare_structured_test.rs` — `(t0, seq, step, v, i, l, start, dur)`), 정답 기록에 l을 더한 로그가 `ExecFailed`가 되지 않는다(`tag_problem`은 l의 값을 보지 않는다 — `grep -n 'pub fn tag_problem' -A 11 crates/verify/src/structure.rs`).

- [ ] **Step 2: 테스트가 실패하는지 본다**

Run: `cargo nextest run -p handicap-verify --test compare_structured_test loop_cap while_cap while_loop_rows in_range_keys`
Expected: `loop_cap_*`·`while_cap_boundaries`·`while_loop_rows_use_max_as_bound`가 행 수(23·25 대신 더 큰 값)로 FAIL. `in_range_keys_are_not_forced`는 지금도 PASS(회귀 가드 — Step 5에서 이빨을 본다).

- [ ] **Step 3: 구현한다** (`crates/verify/src/compare.rs`)

- 공통 도우미 하나(이름은 구현자가 정한다): 키 집합(`BTreeSet<u64>`, 정답 ∪ 리포트)과 「범위 안인가」 술어를 받아 (행으로 만들 키들 — 오름차순, 숨긴 수)를 낸다. 범위 안 키는 모두, 범위 밖 키는 작은 값부터 `EXTRA_ROWS`개.
- `loop_items`: 새 인자 `bound: u32`. 범위 안 = `k < u64::from(bound)`. 회차 행 `for` 뒤·「상한을 넘은 회차 줄」 앞에 `out.extend(rest_item("보이지 않은 나머지 회차", hidden))`.
- `while_items`: 새 인자 `max: u32`. 범위 안 = `(1..=3).contains(&k) || (1..=u64::from(max)).contains(&k)`(0은 범위 밖이다. 지금의 고정 `{1,2,3}`은 그대로 늘 넣는다). 종료 회차 행 `for` 뒤·「회차 칸을 넘은 종료 줄」 앞에 `out.extend(rest_item("보이지 않은 나머지 종료 회차", hidden))`.
- 부르는 자리: `Shape::Loop { repeat } => loop_items(s, main, steps, Some(repeat), repeat, out)`, `Shape::LoopWhile { max } => { loop_items(s, main, steps, None, max, out); while_items(s, main, report, max, out); }`.

- [ ] **Step 4: 테스트가 통과하는지 본다**

Run: `cargo nextest run -p handicap-verify`
Expected: 전부 PASS.

- [ ] **Step 5: 되돌려 확인** — ① 자르기를 잠깐 빼(숨긴 수 0, 모든 키) `loop_cap_*`·`while_cap_boundaries`·`while_loop_rows_use_max_as_bound`가 FAIL. ② `while_items`의 키 집합에 `1..=max`를 잠깐 넣어(범위 안 키를 늘 행으로) `in_range_keys_are_not_forced`가 FAIL(3 대신 5). 원복 → PASS. 본 결과를 리포트에 적는다.

- [ ] **Step 6: 커밋** — `git add crates/verify/src/compare.rs crates/verify/tests/compare_structured_test.rs`, 제목: `feat(verify): 시험이 정한 범위 밖의 회차는 20개까지만 행으로 (verify-memory 2)`

---

### Task 3: 초별 — 읽으면서 거르기(R6)와 한 번만(R7)

**Files:**
- Modify: `crates/verify/src/seconds.rs` — `report_seconds`(`grep -n 'pub fn report_seconds'` → 91)
- Modify: `crates/verify/src/compare.rs` — `second_data`(902)·`second_items`(1147)·`second_rows`(1199)·`compare_case`(806)·`compare_any`(1349)
- Modify: `crates/verify/src/driver.rs` — `use` 줄(10)·`compare_any` 호출(1047)·`second_rows` 호출(1074)
- Test: `crates/verify/tests/seconds_test.rs`(호출 다섯 줄 고침 + 새 테스트), `crates/verify/tests/compare_test.rs`(예외 둘 고침 + 새 테스트)

**Interfaces:**
- Produces:
  - `pub fn report_seconds(report: &Value, span: &std::ops::RangeInclusive<i64>) -> Option<(BTreeMap<i64, ReportSecond>, usize)>` — `windows`가 없거나 배열이 아니면 `None`. 둘째 값은 `ts_second`가 `span` 밖인 **줄 수**. `ts_second`가 없는 줄은 지금처럼 빼고 세지 않는다. 범위 밖 줄에는 맵 항목을 만들지 않는다.
  - `pub fn compare_with_seconds(spec: &CaseSpec, log: &CaseLog, reports: &BTreeMap<String, Value>, tol: &Tolerances) -> (CaseOutcome, Option<Value>)` — 첫 값은 `compare_any`와 같다. 둘째 값은 첫 값이 `Compared`이고 `spec.seconds`일 때만 `Some`(지금 구동부가 `second_rows`를 부르는 조건과 같다).

- [ ] **Step 1: 테스트를 쓴다 — 지금 있는 테스트 셋을 고치고 새 테스트를 더한다**

고치는 것(이 셋뿐 — 다른 지금 있는 테스트가 빨개지면 멈춰 보고):

① `seconds_test.rs`의 `report_seconds(&…)` 호출 다섯 줄(`grep -n 'report_seconds(' crates/verify/tests/seconds_test.rs` → 108·128·134·140·141): 인자에 `&(i64::MIN..=i64::MAX)`를 더하고, `Some`을 푸는 세 줄은 `let (m, _) = report_seconds(&r, &ALL).expect("windows");` 꼴로(`const ALL: std::ops::RangeInclusive<i64> = i64::MIN..=i64::MAX;`를 파일에 둔다).

② `compare_test.rs::stray_report_seconds_are_counted_not_numbered`(`grep -n 'fn stray_report_seconds_are_counted_not_numbered'` → 2202): 두 단정만 바꾼다.
- `assert_eq!((present.truth, present.measured), (12.0, 18.0));` → `(12.0, 13.0)` (범위 안 초 13개 — 진짜 12 + 60초 안에 더한 1. 범위 밖 줄 5개는 값에 더하지 않는다.)
- 덧말 → `Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 5개(초 번호는 싣지 않음)")`
- 나머지 단정(다른 초 덧말 「초 13개 · 다른 초: 71(없음/1)」, 숫자 `17000`·`9223`·`-`가 덧말에 없음, `second_rows` 13줄)은 그대로 남아 통과해야 한다.

③ `compare_test.rs::stray_second_swapped_for_a_real_one_is_mismatch`(2244): `assert_eq!(present.truth, present.measured);` → `assert_eq!((present.truth, present.measured), (12.0, 11.0));`, 문서 주석을 「리포트가 진짜 초 하나를 빼고 범위 밖 초 하나를 넣으면 「요청이 있는 초 수」는 범위 안 초 수(11)로 불일치다.」로.

새 테스트 — `seconds_test.rs`:

```rust
/// spec T4. 범위 밖 줄은 맵에 넣지 않고 줄 수만 센다.
#[test]
fn report_seconds_filters_while_reading() {
    let mut windows = vec![
        json!({"ts_second": 100, "count": 1, "error_count": 0, "status_counts": {"200": 1}, "n": 1}),
        json!({"ts_second": 110, "count": 2, "error_count": 0, "status_counts": {"200": 2}, "n": 2}),
        // 양 끝 값은 안, 하나 밖은 밖.
        json!({"ts_second": 99, "count": 1}),
        json!({"ts_second": 111, "count": 1}),
        // 같은 범위 밖 초 두 줄 → 줄 수로 2.
        json!({"ts_second": 5, "count": 1}),
        json!({"ts_second": 5, "count": 1}),
        json!({"ts_second": i64::MIN, "count": 1}),
        json!({"ts_second": i64::MAX, "count": 1}),
        // ts_second가 없는 줄은 세지 않는다.
        json!({"count": 1}),
    ];
    for k in 0..10_000i64 {
        windows.push(json!({"ts_second": 1_000_000 + k, "count": 1}));
    }
    let r = json!({ "windows": windows });
    let (m, stray) = report_seconds(&r, &(100..=110)).expect("windows");
    assert_eq!(m.keys().copied().collect::<Vec<_>>(), vec![100, 110]);
    assert_eq!(stray, 10_006);
    assert_eq!(m[&110].count, 2.0);

    // windows는 있지만 모두 범위 밖: Some(빈 맵, 줄 수). windows가 없으면 None. (Review Focus 5)
    let (m, stray) = report_seconds(&r, &(0..=1)).expect("windows");
    assert!(m.is_empty());
    assert_eq!(stray, 10_008);
    assert!(report_seconds(&json!({}), &(0..=1)).is_none());
}
```

새 테스트 — `compare_test.rs`(`use`에 `compare_with_seconds`·`compare_any`를 더한다; 이미 있으면 그대로):

```rust
/// spec T4: 리포트가 진짜 초를 모두 싣고 범위 밖 줄 하나를 더하면 두 값이 같아도(12 대 12) 불일치다.
#[test]
fn stray_row_with_all_real_seconds_is_mismatch() {
    let (log, mut r) = standard();
    r["windows"]
        .as_array_mut()
        .unwrap()
        .push(json!({"ts_second": i64::MAX, "count": 1, "error_count": 0, "n": 1}));
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let present = find(&v, "요청이 있는 초 수");
    assert_eq!((present.truth, present.measured), (12.0, 12.0));
    assert_eq!(present.verdict, Verdict::Mismatch);
    assert_eq!(
        present.note.as_deref(),
        Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 1개(초 번호는 싣지 않음)")
    );
}

/// 범위 밖 초 10,000줄(서로 다른 초)이어도 raw.json의 초별 값은 범위 안 초만 싣는다.
#[test]
fn ten_thousand_stray_rows_do_not_reach_second_rows() {
    let (log, mut r) = standard();
    let w = r["windows"].as_array_mut().unwrap();
    for k in 0..10_000i64 {
        w.push(json!({"ts_second": 4_000_000_000i64 + k, "count": 1, "error_count": 0, "n": 1}));
    }
    let s = seconds_spec(LatencyMode::Judged);
    let rows = second_rows(&s, &log, &one(r.clone())).expect("rows");
    assert_eq!(rows.as_array().unwrap().len(), 12);
    let v = run_sec(&s, &log, r);
    assert_eq!(
        find(&v, "요청이 있는 초 수").note.as_deref(),
        Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 10000개(초 번호는 싣지 않음)")
    );
}

/// spec T5 ②: 새 입구의 초별 값 = second_rows, 행 = compare_any.
#[test]
fn compare_with_seconds_matches_the_two_old_paths() {
    let (log, r) = standard();
    let s = seconds_spec(LatencyMode::Judged);
    let reports = one(r);
    let (outcome, seconds) = compare_with_seconds(&s, &log, &reports, &sec_tol());
    assert_eq!(seconds, second_rows(&s, &log, &reports));
    assert!(seconds.is_some());
    assert_eq!(
        format!("{:?}", items(outcome)),
        format!("{:?}", items(compare_any(&s, &log, &reports, &sec_tol())))
    );
}

/// 초별을 맞대지 않는 시험과 「실행 실패」로 끝난 비교에는 초별 값이 없다.
#[test]
fn compare_with_seconds_gives_none_when_not_compared() {
    let (log, r) = standard();
    let mut s = seconds_spec(LatencyMode::Judged);
    s.seconds = false;
    let (_, seconds) = compare_with_seconds(&s, &log, &one(r.clone()), &sec_tol());
    assert!(seconds.is_none());

    let s = seconds_spec(LatencyMode::Judged);
    let empty = CaseLog::default();
    let (outcome, seconds) = compare_with_seconds(&s, &empty, &one(r), &sec_tol());
    assert!(matches!(outcome, CaseOutcome::ExecFailed(_)));
    assert!(seconds.is_none());
}
```

구현 전 확인(다르면 멈춰 보고): `standard()`는 초 12개(`grep -n 'fn standard' -A 3 crates/verify/tests/compare_test.rs` — `&[120; 12]`), `Item`·`CaseOutcome`은 `Debug`를 낸다(`grep -n 'pub enum CaseOutcome' -B 2 crates/verify/src/compare.rs` — 없으면 `CaseOutcome`에 `Debug`를 더하지 말고 `items(...)`의 `Vec<Item>`만 글자로 맞댄다, 위 코드가 그렇게 한다), 기록 0건은 「실행 실패」다(`grep -n 'fn log_failure' -A 12 crates/verify/src/compare.rs`). `4_000_000_000`은 `T0` 초 + 71보다 크다(`grep -n 'const T0' crates/verify/tests/compare_test.rs`) — 아니면 범위 밖이 되는 다른 값을 고르고 리포트에 적는다.

- [ ] **Step 2: 테스트가 실패하는지 본다**

Run: `cargo nextest run -p handicap-verify --test seconds_test --test compare_test`
Expected: 컴파일 실패(`report_seconds` 인자 수, `compare_with_seconds` 없음).

- [ ] **Step 3: 구현한다**

`seconds.rs`:
- `report_seconds`를 Interfaces의 모양으로. 줄마다 `ts_second`를 읽은 직후 `if !span.contains(&ts) { stray += 1; continue; }`.

`compare.rs`:
- `second_data`: 범위(`span`)를 먼저 계산해 `report_seconds(report, &span)`에 넘긴다. `m.retain(…)`과 `before − after`를 없앤다. `SecondData.stray`의 문서 주석을 「그 범위 밖이라 뺀 리포트 초 **줄**의 수」로.
- `second_items`: `second_data`를 부르지 않고 `&SecondData`를 받는다 — `fn second_items(spec: &CaseSpec, tol: &Tolerances, sd: &SecondData) -> Vec<Item>`. 「요청이 있는 초 수」의 값은 `rep.len() as f64`(범위 밖 줄 수를 더하지 않는다), `stray > 0`이면 지금처럼 판정을 불일치로 바꾸고 덧말은 Global Constraints의 글자.
- `second_rows`: 본문을 `fn second_rows_from(sd: &SecondData) -> Value`로 떼고, 공개 `second_rows`는 `if !spec.seconds { return None; } second_data(spec, log, reports).map(|sd| second_rows_from(&sd))`로 남긴다(지금과 같은 결과 — `second_data`가 `None`이면 `None`).
- `compare_case`의 본문을 안쪽 함수 `fn compare_case_with_seconds(spec, log, reports, tol) -> (CaseOutcome, Option<Value>)`로 옮긴다. 초별 자리: `spec.seconds`이면 `second_data(…)`를 **한 번** 부르고, `None`이면 지금처럼 `ExecFailed(NO_SECOND_INPUT.to_string())`, `Some(sd)`이면 `second_items(spec, tol, &sd)`로 행을, `second_rows_from(&sd)`로 초별 값을 만든다. 「실행 실패」로 끝나는 모든 길은 둘째 값이 `None`. `compare_case`는 `compare_case_with_seconds(…).0`.
- `compare_with_seconds`: `spec.structure`가 있으면 `let o = compare_structured(…); let secs = if matches!(o, CaseOutcome::Compared(_)) { second_rows(spec, log, reports) } else { None }; (o, secs)`(구조 시험은 초별 행을 만들지 않으므로 `windows`를 읽는 것은 이 한 번이다), 없으면 `compare_case_with_seconds(…)`.
- `compare_any`·`compare_structured`의 겉모양은 그대로.

`driver.rs`:
- `use crate::compare::{CaseOutcome, UNREACHABLE_REASON, compare_with_seconds};`
- `Ok(e)` 갈래: `let (outcome, seconds) = compare_with_seconds(&spec, &e.log, &e.reports, &tol);` — 초별 값을 `match result`가 내는 묶음에 다섯째 칸으로 실어 내보내고(다른 갈래는 `None`), 1073–1077의 `let seconds = if matches!(…) { second_rows(…) } else { None };`를 그 값으로 바꾼다.

- [ ] **Step 4: 테스트가 통과하는지 본다**

Run: `cargo nextest run -p handicap-verify` 그리고 `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: 전부 PASS. Step 1에서 고친 셋 밖의 지금 있는 테스트는 손대지 않았다.

- [ ] **Step 5: 소스 확인(spec T5 ①)** — 세 명령의 출력을 리포트에 그대로 적는다. 이 grep은 주석도 세므로 `compare.rs`의 주석에는 `second_data(`·`report_seconds(`를 괄호와 함께 적지 않는다.

- `grep -c -w -e second_rows -e compare_any crates/verify/src/driver.rs` → `0`
- `grep -c 'report_seconds(' crates/verify/src/compare.rs` → `1`
- `grep -n 'second_data(' crates/verify/src/compare.rs` → 세 줄: 정의 한 줄 + 호출 두 줄(`compare_case_with_seconds` 안, `second_rows` 안)

- [ ] **Step 6: 되돌려 확인** — ① `report_seconds`의 `continue`를 잠깐 빼(범위 밖도 맵에 넣기) `report_seconds_filters_while_reading`·`ten_thousand_stray_rows_do_not_reach_second_rows`가 FAIL. ② 「요청이 있는 초 수」 값에 `+ sd.stray`를 잠깐 되살려 `stray_row_with_all_real_seconds_is_mismatch`(12 대 13)·예외 ②·③이 FAIL. ③ `stray > 0`일 때의 불일치 강제를 잠깐 빼 `stray_row_with_all_real_seconds_is_mismatch`가 FAIL(일치로 나옴). 원복 → PASS. 본 결과를 리포트에 적는다.

- [ ] **Step 7: 커밋** — `git add crates/verify/src/seconds.rs crates/verify/src/compare.rs crates/verify/src/driver.rs crates/verify/tests/seconds_test.rs crates/verify/tests/compare_test.rs`, 제목: `fix(verify): 리포트 초 줄을 읽으면서 범위로 거르고 시험마다 한 번만 읽는다 (verify-memory 3)`

---

### Task 4: 문서(R9)

**Files:**
- Modify: `docs/dev/measurement-verification.md` — 범위 밖 초 문단(`grep -n '밖인 리포트 초' docs/dev/measurement-verification.md` → 962)과 항목 설명
- Modify: `crates/verify/CLAUDE.md` — 한 줄 더하고, 「리포트의 초 값(`ts_second`)은 대상이 준 값이다」 줄의 「개수만 세어」를 「줄 수만 세어」로

**Interfaces:** 없음(문서만).

- [ ] **Step 1: `docs/dev/measurement-verification.md`**
  - 962줄 문단: 「개수만 센다」 → 「줄 수만 센다」, 「「요청이 있는 초 수」의 Handicap 값에 더해 「불일치」가 되고」 → 「「요청이 있는 초 수」는 값이 범위 안 초 수이고 판정은 늘 「불일치」가 되며」, 덧말 글자 → 「정답 기록의 앞뒤 60초 밖인 리포트 초 줄 N개(초 번호는 싣지 않음)」. 한 문장 더: 「범위 밖 줄은 읽는 중에 버린다(초를 기억하지 않아 서로 다른 초의 수가 아니라 줄 수다).」
  - 같은 절(또는 문서가 보고서 항목을 설명하는 가장 가까운 절 — `grep -n '부하기별 요청 수' docs/dev/measurement-verification.md`로 자리를 찾는다)에 소제목 「보이지 않은 나머지」 문단을 더한다. 담을 것: ① 붙은 대상이 리포트에 줄·키를 아주 많이 넣어도 검증 도구가 행을 그만큼 만들지 않게, 그 자리가 기다리는 것 밖의 줄·키는 20개(`EXTRA_ROWS`)까지만 행으로 만든다 ② 네 라벨(Global Constraints의 글자)과 각각이 묶는 것(부하기 줄 · 상태 코드 키 — 숫자 코드가 먼저, 숫자가 아닌 키가 뒤 · 범위 밖 회차 · 범위 밖 종료 회차; 회차는 정답 기록 쪽 키도 센다) ③ 「기다리는 것」 = 시험이 정한 부하기 수·회차 범위(횟수 반복은 `repeat`, 조건 반복은 `max`와 1–3회차)·정답 서버가 내보낸 상태 코드 — 이것은 수와 무관하게 모두 행이 된다 ④ 이 행은 기대값 0이라 늘 「불일치」이고, 넘치지 않으면 행 자체가 없다 ⑤ 묶인 줄의 값은 보고서에 없다 — 붙기 방식은 `raw.json`의 `run_id`로 대상에서 리포트를 다시 받고(`GET /api/runs/{id}/report`), 띄우기 방식은 그 시험을 숨은 플래그 `--only <시험 id>`로 다시 돌린다 ⑥ 값이 모두 0인 범위 밖 키가 21개를 넘는 리포트는 예전에는 일치였고 지금은 불일치다.
- [ ] **Step 2: `crates/verify/CLAUDE.md`** 끝에서 둘째 줄(보고서 모양 줄 앞)에: `- **대상이 준 배열·키나 대상이 보낸 요청의 꼬리표로 행을 만드는 새 자리는 `EXTRA_ROWS` 규칙을 따른다** — 기다리는 것 밖은 20개까지만 행으로, 나머지는 「보이지 않은 나머지 …」 행 하나(`rest_item`, 늘 불일치). 맵을 만드는 자리는 걸러 가며 읽는다(`report_seconds`가 범위를 받는다). (verify-memory)`
- [ ] **Step 3: 확인** — `grep -n '리포트 초 N개' docs/dev/measurement-verification.md` → 0줄, `grep -c '보이지 않은 나머지' docs/dev/measurement-verification.md` → 5 이상(네 라벨 + 소제목), `just doc-budget`가 FAIL이 아니다.
- [ ] **Step 4: 커밋** — `git add docs/dev/measurement-verification.md crates/verify/CLAUDE.md`, 제목: `docs(verify): 「보이지 않은 나머지」 행과 범위 밖 초 줄 수 (verify-memory 4)`

---

### Task 5: 라이브 검증과 실측 (orchestrator가 직접 — subagent에 넘기지 않는다)

spec §6. 결과는 `/finish-slice`에서 build-log에 적는다. 전체 판은 PC의 다른 세션이 CPU를 쓰지 않을 때 돌린다(먼저 확인).

- [ ] **Step 1: 무수정 확인(spec T6)** — `git diff --numstat 84dcadc3..HEAD -- crates/verify/tests crates/controller/tests/measurement_truth_test.rs`. 기대: 출력에 `compare_structured_test.rs`(지운 줄 0)·`seconds_test.rs`·`compare_test.rs`만 있고 컨트롤러 테스트 파일은 없다. `seconds_test.rs`·`compare_test.rs`의 지운 줄은 Task 3 Step 1의 예외 셋에 든 줄뿐인지 `git diff 84dcadc3..HEAD -- <파일>`의 `^-` 줄을 읽어 확인한다.
- [ ] **Step 2: 고치기 전 기준** — 보관된 전체 판 결과 `docs/measurement/2026-12-07-macos-timeaxis/raw.json`(verify-timeaxis A의 688 / 688 실행)을 쓴다. 이 파일을 만든 코드와 base 사이의 `crates/verify` 커밋(`43aed75d`·`2bb3f498`)이 정상 실행의 행 라벨을 바꿨다면 Step 4가 「다름」을 낼 것이다 — 그때는 다른 행을 읽어 그 두 커밋 탓인지 가리고, 가릴 수 없으면 base(`316ace64`)를 따로 빌드해 전체 판을 돌린 `raw.json`으로 기준을 바꾼다(`ExitWorktree(keep)` 뒤 메인 체크아웃에서 `just verify-measurement`, 메인의 작업 트리는 바꾸지 않는다).
- [ ] **Step 3: 고친 뒤 실행** — 워크트리로 돌아와(`EnterWorktree(path: …/verify-memory)`) `just verify-measurement` → 「688 / 688」, `just verify-measurement --suite short` → 고치기 전과 같은 「n / n」. `raw.json`을 스크래치에 복사.
- [ ] **Step 4: 라벨 맞대기(US3)** — 스크래치 Python 스크립트(Write 도구로 만든다)로 두 `raw.json`의 시험마다 `[(section, label) …]` 목록(순서 포함)을 맞댄다. 기대: 모든 시험에서 같다. 다르면 멈춰 사용자에게 보고(spec §8). `verdict`가 다른 행은 따로 뽑아, 알려진 흔들림(`arrival` p99 §B114 (0), 초별 p99 §B116)인지 그 시험을 `--only`로 다시 돌려 가리고 결과를 그대로 적는다.
- [ ] **Step 5: 메모리 실측(기록용)** — 스크래치 폴더에 작은 cargo 프로젝트(경로 의존 `handicap-verify = { path = "<워크트리>/crates/verify" }`, 전역 할당자로 현재·최대 바이트를 세는 계수기)를 두고, 범위 밖 서로 다른 초 800,000줄의 `Value`를 만든 뒤 `report_seconds(&r, &(0..=120))` 호출 앞뒤의 최대 증가 바이트를 잰다. 고치기 전 값은 같은 프로그램에서 「범위를 `i64::MIN..=i64::MAX`로 넘긴 호출」(= 옛 동작: 모두 맵에 넣기)로 잰다. 두 숫자와 명령을 적는다.
- [ ] **Step 6: 최종 리뷰** — `handicap-reviewer`(브랜치 전체, BASE `84dcadc3`의 부모 = master `316ace64`) + 보안 표면 게이트(`/finish-slice` §0 grep; 이 슬라이스는 보안 리뷰 지적을 고치는 것이므로 grep 결과와 무관하게 `security-reviewer`에 §B115 (2)·§B116 (3)이 닫혔는지와 새로 찾은 자리(B·C·D·`l=`)를 물어 APPROVE를 받는다).

## Self-Review 기록

- spec 대응: R1·R2 → Task 1(상수·`rest_item`), R3·R4 → Task 1, R5 → Task 2, R6·R7 → Task 3, R8 → Task 3 Step 1의 예외 셋 + Task 5 Step 1, R9 → Task 4, T1 → Task 1, T2 → Task 1, T3 → Task 2, T4·T5 → Task 3, T6 → Task 5 Step 1, §6 → Task 5.
- spec T1의 「합계 행은 10,000줄의 합」: `fanout_cap_holds_for_ten_thousand_rows`가 더한 줄의 요청 수를 1로 두고 합계 행의 값 10,076(= 38 + 40 + 9,998)을 본다 — 보이는 22줄만 더하면 98이라 「모든 줄로 계산」이 깨지면 빨개진다.
