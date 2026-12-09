# verify-stall — 「멈춤이 있었음」 표시 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 측정 검증 도구가 시험 동안의 짧은 PC 멈춤(1ms 잠들기가 기준 넘게 늦게 깬 때)을 초 번호와 함께 보고서·`raw.json`·터미널에 「멈춤이 있었음」으로 적는다. 판정은 바꾸지 않는다.

**Architecture:** `wake.rs`의 재는 스레드가 기준 이상 늦은 깨어남을 벽시계 초마다 묶어(`StallLog`) 돌려준다. `driver.rs`가 정답 기록을 버리기 전에 요청 구간(기준 초–마지막 응답 초)으로 번호를 붙여(`Stalls`) `CaseResult.stalls`에 싣고, `report.rs`가 그것만 읽어 글·덧말·`raw.json`·터미널 줄을 만든다. `WakeDelay`와 `compare.rs`의 항목은 건드리지 않는다.

**Tech Stack:** Rust(`crates/verify`, 의존 추가 없음), `cargo nextest`.

**Spec:** `docs/superpowers/specs/2026-12-09-verify-stall-design.md` (요구사항 R1–R17, 사실 F1–F13)

REVIEW-GATE: APPROVED

## Global Constraints

- 바꾸는 곳은 `crates/verify`, `crates/controller/tests/measurement_truth_test.rs`, 문서뿐이다. 엔진·워커·컨트롤러 본체·proto·DB·UI는 건드리지 않는다.
- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다. 의존을 더하지 않는다.
- 판정·허용 폭(`tolerance.rs`)·시험 조건(`cases.rs`)·`busy_p999_us`·`summary_line`의 글·`compare.rs`의 `Item`은 바꾸지 않는다.
- 보고서·`raw.json`·터미널에 절대 시각(벽시계 초·µs)을 싣지 않는다. 초 번호와 길이만.
- 멈춤 기준 값은 `5_000`µs(macOS만). Task 5의 실측 뒤 사용자에게 묻기 전에는 바꾸지 않는다.
- 초 목록 상한은 새 상수 `MAX_STALL_SECONDS = 20`이다. `EXTRA_ROWS`를 빌리지 않는다.
- 새 CSS 규칙을 더하지 않는다(`pcnote`·`legend`·`note`만 쓴다). 필요해지면 멈추고 보고한다.
- 화면 글은 아래 「글 표」를 글자까지 그대로 쓴다. 길이는 `fmt_value(us as f64, Unit::Micros)`로 적는다(예: 287 → `287µs`, 7510 → `7.510ms`).
- 커밋은 한 번의 foreground 호출로, 파이프(`| tail` 등) 없이, `--no-verify` 없이. 메시지 끝 줄은 커밋하는 세션의 지시문이 준 귀속 줄을 쓴다.
- 보고서(`.superpowers/sdd/` 아래)는 `git add` 하지 않는다. 워크트리 루트에 `.md`를 쓰지 않는다.

### 글 표 (byte-exact)

`{limit}`·`{max}` 등 길이는 `fmt_value(…, Unit::Micros)`의 글자다. `{count}`·`{n}`·`{hidden}` 등 수는 세 자리마다 쉼표를 넣는다(`report.rs`의 `grouped(n as f64, 0)` — 123456 → `123,456`). 초 번호(`{초}`)와 시험 번호는 쉼표 없이 적는다.

| 자리 | 글 |
|---|---|
| T1 시험 제목 줄 | ` · 깨어남 지연 p99.9 {p999} · 최대 {max}` |
| T2 시험 글 머리(`pcnote`) | `이 시험이 도는 동안 PC가 멈춘 때가 있었다: 1ms 잠들기가 {limit} 넘게 늦게 깨어난 것이 {count}번, 가장 길게는 {max}.` |
| T3 초 목록(번호 붙은 초가 1개 이상일 때 T2 뒤에) | ` 멈춤이 있던 초: {초}({그 초의 max}), {초}({max})` — 번호 순, `, `로 잇고, 숨은 초가 있으면 끝에 ` · 그 밖 {hidden}초`, 맨 끝에 `.` |
| T4 구간 밖(구간 밖 초가 1개 이상일 때) | ` 요청 구간 밖: {n}초(가장 길게 {max}).` |
| T5 시험 글 꼬리(늘) | ` 초 경계나 위쪽 백분위의 차이에 섞였을 수 있다. 판정은 바꾸지 않았다.` |
| T6 요약 줄(`legend`) | `멈춤이 있었던 시험: {번호}, {번호}. 값은 시험별 상세에 있다.` |
| T7 덧말 끝 | ` · 멈춤이 있던 초: {초}, {초}` + 숨은 초가 있으면 ` · 그 밖 {hidden}초` |
| T8 터미널 줄 | `멈춤이 있었던 시험: {id}({count}번, 가장 긴 {max}), {id}(…)` |
| T9 용어 풀이 이름 | `멈춤` |
| T10 용어 풀이 글(기준 있음) | `시험별 상세의 깨어남 지연에서 1ms 잠들기가 {limit} 넘게 늦게 깨어난 때를 멈춤 하나로 센다. 멈춤이 한 번이라도 있으면 그 시험에 「PC가 멈춘 때가 있었다」고 적는다. 초 번호는 정답 서버가 첫 요청을 읽은 초부터 센 번호이고, 초별 줄이 있는 시험에서는 그 줄의 번호와 같다. 초마다의 수는 그 초에 걸친 멈춤 수이다(두 초에 걸친 멈춤은 두 초에 모두 적는다). 「요청 구간 밖」은 첫 요청보다 앞이나 마지막 응답보다 뒤의 초이고 멈춤이 있던 초의 수로 적는다. 초별 응답 시간 줄의 덧말은 가장 어긋난 초 하나만 적는다. 재는 스레드는 하나이고 검증 도구가 도는 PC만 잰다. 기준보다 짧은 멈춤, 다른 스레드만 밀린 때, Handicap이 다른 PC에서 도는 때의 그 PC는 보지 못한다. 그래서 이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다. 이 값은 판정에 쓰지 않는다. 기준 값의 근거는 저장소의 docs/dev/measurement-verification.md 「PC 상태」에 적었다.` |
| T11 용어 풀이 글(기준 없음) | `이 운영체제에서는 기준을 잰 적이 없어 「PC가 멈춘 때가 있었다」는 표시를 하지 않는다. 이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다.` |

## Review Focus

각 줄의 테스트는 괄호 안 task에 있다.

1. 멈춤 하나가 초 셋 이상에 걸친다(2.5초 멈춤) — 걸친 초마다 한 번씩 적히고 시험 전체 횟수는 1이다. (Task 1 `long_stall_marks_every_second`)
2. 벽시계가 뒤로 뛰거나 깨어난 시각이 걸린 시간보다 작다 — 넘침·패닉 없이 0초부터로 잡고, 요청 구간에서 먼 초는 「구간 밖」으로 센다. (Task 1 `early_wake_does_not_underflow`, `far_seconds_count_as_outside`)
3. CPU를 태운 판처럼 멈춤이 수만 번이다 — 가진 것은 초의 수만큼이고 보이는 초는 20개 + 「그 밖 N초」다. (Task 1 `many_stalls_keep_one_entry_per_second`, `more_than_twenty_seconds_hide_the_rest`)
4. 정답 기록이 비었거나(실행 실패) 비교 시험이다 — 번호 없이 횟수·가장 긴 길이만, `raw.json`에 `seconds` 키가 없다. (Task 1 `no_frame_gives_no_numbers`, Task 3 `unnumbered_stalls_show_count_only`)
5. 초별 줄이 일치인데 멈춤이 있다 — 덧말에 아무것도 붙지 않는다. (Task 3 `matching_second_row_gets_no_stall_suffix`, 되돌려 확인)

---

### Task 1: 멈춤 묶기와 번호 붙이기 (`wake.rs`·`seconds.rs`)

**Files:**
- Modify: `crates/verify/src/wake.rs`
- Modify: `crates/verify/src/seconds.rs` (`request_span` 추가)
- Modify: `crates/verify/src/driver.rs` (`WakeProbe::start()` 부르는 한 줄과 `probe.finish()` 받는 한 줄만 — 새 시그니처에 맞춰 컴파일되게. 멈춤 값은 이 task에서 버린다: `let (w, _stalls) = probe.finish(); wake = w;`)
- Test: `crates/verify/tests/wake_test.rs`, `crates/verify/tests/seconds_test.rs`

**Interfaces:**
- Produces (`handicap_verify::wake`):
  - `pub const MAX_STALL_SECONDS: usize = 20;`
  - `pub fn stall_limit_us(os: &str) -> Option<u64>` — `"macos"`만 `Some(5_000)`.
  - `pub fn is_stall(late_us: u64, limit_us: u64) -> bool` — `late_us >= limit_us`. 스레드는 이 함수로만 판단한다.
  - `#[derive(Clone, Debug, Default, PartialEq)] pub struct StallLog { pub count: u64, pub max_us: u64, pub by_second: BTreeMap<i64, (u64, u64)> }` — 열쇠는 벽시계 초(UNIX), 값은 (그 초에 걸친 멈춤 수, 그 초의 가장 긴 길이 µs).
  - `impl StallLog { pub fn add(&mut self, wake_wall_us: u64, late_us: u64); pub fn numbered(&self, limit_us: u64, span: Option<(i64, i64)>) -> Stalls }` — `span` = (기준 초, 마지막 응답 초), 둘 다 벽시계 초.
  - `#[derive(Clone, Debug, PartialEq)] pub struct StallSecond { pub second: i64, pub count: u64, pub max_us: u64 }` — `second`는 번호(그 초 − 기준 초).
  - `#[derive(Clone, Debug, PartialEq)] pub struct Numbered { pub seconds: Vec<StallSecond>, pub hidden_seconds: u64, pub outside_seconds: u64, pub outside_max_us: u64 }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct Stalls { pub limit_us: u64, pub count: u64, pub max_us: u64, pub numbered: Option<Numbered> }`
  - `WakeProbe::start(stall_limit_us: Option<u64>) -> Self`, `WakeProbe::finish(self) -> (Option<WakeDelay>, Option<StallLog>)` — 둘째는 기준을 받았을 때만 `Some`(멈춤 0번이면 빈 `StallLog`). 스레드가 죽으면 `(None, None)`.
- Produces (`handicap_verify::seconds`): `pub fn request_span(log: &CaseLog) -> Option<(i64, i64)>` — (`base_second`, `wall_sent_us`가 있는 기록의 가장 늦은 초; 하나도 없으면 기준 초). 기록이 없으면 `None`.

규칙(구현자가 정할 수 없는 것):
- `add`: 걸린 시간 = `late_us + 1_000`. 시작 µs = `wake_wall_us.saturating_sub(걸린 시간)`. 시작 초부터 깨어난 초까지 모든 초에 `(수 + 1, max(길이))`를 넣는다. `count += 1`, `max_us = max(max_us, late_us)`. `add`는 기준을 보지 않는다(부르는 쪽이 기준 이상일 때만 부른다).
- 스레드: 깨어날 때마다 `is_stall(늦은 시간, 기준)`이면 `SystemTime::now()`의 UNIX µs로 `add`. 늦은 시간 표본 벡터와 `wake_delay`는 지금 그대로.
- `numbered`: `span`이 `None`이면 `numbered: None`. 있으면 `base..=last` 안의 초는 번호(`초 − base`)를 붙이고, 밖의 초는 `outside_seconds`(초의 수)·`outside_max_us`로 합친다. 번호 붙은 초가 20개를 넘으면 `max_us`가 큰 순(같으면 번호가 작은 쪽)으로 20개를 고르고 나머지 수를 `hidden_seconds`에. `seconds`는 번호 순으로 정렬해 돌려준다.

- [ ] **Step 1: 실패하는 테스트를 쓴다 (`wake_test.rs`에 추가)**

```rust
use handicap_verify::wake::{MAX_STALL_SECONDS, Numbered, StallLog, StallSecond, Stalls, is_stall, stall_limit_us};

const S: u64 = 1_000_000;

#[test]
fn stall_limit_is_macos_only() {
    assert_eq!(stall_limit_us("macos"), Some(5_000));
    assert_eq!(stall_limit_us("linux"), None);
    assert_eq!(stall_limit_us("windows"), None);
}

#[test]
fn stall_starts_at_the_limit() {
    assert!(!is_stall(4_999, 5_000));
    assert!(is_stall(5_000, 5_000));
    assert!(is_stall(5_001, 5_000));
}

#[test]
fn stall_inside_one_second() {
    let mut log = StallLog::default();
    log.add(100 * S + 500_000, 7_000);
    assert_eq!((log.count, log.max_us), (1, 7_000));
    assert_eq!(log.by_second.iter().collect::<Vec<_>>(), vec![(&100, &(1, 7_000))]);
}

#[test]
fn stall_start_includes_the_sleep() {
    // 깨어난 시각 101.0085초, 늦은 시간 8ms → 걸린 시간 9ms → 시작 100.9995초: 두 초에 걸친다.
    // 「깨어난 시각 − 늦은 시간」(101.0005초)으로 잡으면 100초가 빠진다.
    let mut log = StallLog::default();
    log.add(101 * S + 8_500, 8_000);
    assert_eq!(log.count, 1);
    assert_eq!(
        log.by_second.iter().collect::<Vec<_>>(),
        vec![(&100, &(1, 8_000)), (&101, &(1, 8_000))]
    );
}

#[test]
fn long_stall_marks_every_second() {
    let mut log = StallLog::default();
    log.add(103 * S + 100_000, 2_500_000);
    assert_eq!(log.count, 1);
    assert_eq!(log.by_second.keys().copied().collect::<Vec<_>>(), vec![100, 101, 102, 103]);
}

#[test]
fn early_wake_does_not_underflow() {
    let mut log = StallLog::default();
    log.add(500, 9_000);
    assert_eq!(log.by_second.keys().copied().collect::<Vec<_>>(), vec![0]);
}

#[test]
fn many_stalls_keep_one_entry_per_second() {
    let mut log = StallLog::default();
    for i in 0..50_000u64 {
        log.add(100 * S + 10_000 + i * 10, 6_000);
    }
    assert_eq!(log.count, 50_000);
    assert_eq!(log.by_second.len(), 1);
    assert_eq!(log.by_second[&100], (50_000, 6_000));
}

#[test]
fn numbers_count_from_the_base_second() {
    let mut log = StallLog::default();
    log.add(103 * S + 500_000, 7_000);
    log.add(103 * S + 600_000, 9_000);
    log.add(110 * S + 500_000, 6_000);
    assert_eq!(
        log.numbered(5_000, Some((100, 110))),
        Stalls {
            limit_us: 5_000,
            count: 3,
            max_us: 9_000,
            numbered: Some(Numbered {
                seconds: vec![
                    StallSecond { second: 3, count: 2, max_us: 9_000 },
                    StallSecond { second: 10, count: 1, max_us: 6_000 },
                ],
                hidden_seconds: 0,
                outside_seconds: 0,
                outside_max_us: 0,
            }),
        }
    );
}

#[test]
fn far_seconds_count_as_outside() {
    let mut log = StallLog::default();
    log.add(99 * S + 500_000, 7_000); // 기준 초보다 앞
    log.add(111 * S + 500_000, 12_000); // 마지막 응답 초보다 뒤
    log.add(5 * S + 500_000, 6_000); // 벽시계가 뒤로 뛴 것처럼 먼 초
    let n = log.numbered(5_000, Some((100, 110))).numbered.unwrap();
    assert!(n.seconds.is_empty());
    assert_eq!((n.outside_seconds, n.outside_max_us), (3, 12_000));
}

#[test]
fn stall_across_the_span_edge_is_in_both() {
    let mut log = StallLog::default();
    log.add(100 * S + 2_000, 8_000); // 99초에서 시작해 100초에 깬다
    let s = log.numbered(5_000, Some((100, 110)));
    let n = s.numbered.unwrap();
    assert_eq!(s.count, 1);
    assert_eq!(n.seconds, vec![StallSecond { second: 0, count: 1, max_us: 8_000 }]);
    assert_eq!((n.outside_seconds, n.outside_max_us), (1, 8_000));
}

#[test]
fn more_than_twenty_seconds_hide_the_rest() {
    let mut log = StallLog::default();
    // 초 번호 0..=24, 길이는 번호가 클수록 길다. 번호 5와 6만 같은 길이.
    for k in 0..25u64 {
        let late = if k == 6 { 6_000 + 5 } else { 6_000 + k };
        log.add((100 + k) * S + 500_000, late);
    }
    let n = log.numbered(5_000, Some((100, 200))).numbered.unwrap();
    assert_eq!(n.seconds.len(), MAX_STALL_SECONDS);
    assert_eq!(n.hidden_seconds, 5);
    // 가장 짧은 다섯(번호 0–4)이 빠지고, 같은 길이인 5와 6은 둘 다 남는다. 번호 순.
    let shown: Vec<i64> = n.seconds.iter().map(|s| s.second).collect();
    assert_eq!(shown, (5..25).collect::<Vec<i64>>());
}

#[test]
fn equal_length_keeps_the_smaller_number() {
    let mut log = StallLog::default();
    for k in 0..21u64 {
        log.add((100 + k) * S + 500_000, 6_000);
    }
    let n = log.numbered(5_000, Some((100, 200))).numbered.unwrap();
    let shown: Vec<i64> = n.seconds.iter().map(|s| s.second).collect();
    assert_eq!(shown, (0..20).collect::<Vec<i64>>());
    assert_eq!(n.hidden_seconds, 1);
}

#[test]
fn no_frame_gives_no_numbers() {
    let mut log = StallLog::default();
    log.add(100 * S + 500_000, 7_000);
    let s = log.numbered(5_000, None);
    assert_eq!((s.count, s.max_us, s.numbered), (1, 7_000, None));
}

#[test]
fn no_stalls_with_a_frame_is_all_zero() {
    let s = StallLog::default().numbered(5_000, Some((100, 110)));
    assert_eq!(
        s,
        Stalls {
            limit_us: 5_000,
            count: 0,
            max_us: 0,
            numbered: Some(Numbered { seconds: vec![], hidden_seconds: 0, outside_seconds: 0, outside_max_us: 0 }),
        }
    );
}

#[test]
fn probe_without_limit_returns_no_stall_log() {
    let probe = WakeProbe::start(None);
    std::thread::sleep(Duration::from_millis(30));
    let (d, stalls) = probe.finish();
    assert!(d.is_some());
    assert_eq!(stalls, None);
}

#[test]
fn probe_with_zero_limit_counts_every_wake() {
    // 기준 0이면 모든 깨어남이 멈춤이다 — 스레드가 실제로 add를 부르는지 본다.
    let probe = WakeProbe::start(Some(0));
    std::thread::sleep(Duration::from_millis(100));
    let (d, stalls) = probe.finish();
    let (d, stalls) = (d.unwrap(), stalls.unwrap());
    assert_eq!(stalls.count, d.n);
    assert_eq!(stalls.max_us, d.max_us);
    // 지금 시각 근처의 초에 적혔다(2000-01-01 이후).
    assert!(stalls.by_second.keys().all(|&k| k > 946_684_800));
}
```

기존 `probe_collects_samples_until_finished`는 `WakeProbe::start(None)`·`probe.finish().0.expect(…)`로 고친다.

`seconds_test.rs`에 추가(그 파일의 `rec(base, read_us, sent_us, status)` 도우미와, 같은 파일의 다른 테스트가 `CaseLog`를 만드는 꼴을 그대로 쓴다 — `grep -n 'CaseLog {' crates/verify/tests/seconds_test.rs`):

```rust
#[test]
fn request_span_is_first_read_to_last_sent() {
    let b = Instant::now();
    let log = log_of(vec![
        rec(b, 101_500_000, Some(101_600_000), 200),
        rec(b, 100_200_000, Some(100_300_000), 200),
        rec(b, 103_900_000, None, 0),
    ]);
    // 기준 초 = 가장 이른 읽은 시각의 초(100), 끝 = 가장 늦은 내보낸 시각의 초(101).
    // 읽기만 하고 내보내지 못한 103초는 끝을 늘리지 않는다.
    assert_eq!(request_span(&log), Some((100, 101)));
}

#[test]
fn request_span_without_any_sent_record_ends_at_base() {
    let b = Instant::now();
    let log = log_of(vec![rec(b, 100_200_000, None, 0)]);
    assert_eq!(request_span(&log), Some((100, 100)));
}

#[test]
fn request_span_of_empty_log_is_none() {
    assert_eq!(request_span(&CaseLog::default()), None);
}
```

`log_of(records: Vec<Record>) -> CaseLog`는 그 파일에 같은 일을 하는 도우미가 없으면 테스트 파일 안에 만든다(`records`만 채우고 나머지는 그 파일의 기존 `CaseLog {` 리터럴과 같은 값).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test wake_test --test seconds_test`
Expected: 컴파일 실패(`StallLog`·`request_span` 없음).

- [ ] **Step 3: `wake.rs`·`seconds.rs`를 구현하고 `driver.rs`의 두 줄을 맞춘다**

위 Interfaces와 규칙대로. `driver.rs`는 `WakeProbe::start(None)`과 `let (w, _) = probe.finish(); wake = w;`로만 바꾼다(Task 2가 기준을 넘긴다).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 모두 PASS.

- [ ] **Step 5: 되돌려 확인 (spec §6 — R5)**

`numbered`에서 요청 구간(`base..=last`)으로 거르는 조건을 지워 모든 초에 번호가 붙게 하고 `far_seconds_count_as_outside`·`stall_across_the_span_edge_is_in_both`가 FAIL하는지 본 뒤 되돌린다. 되돌린 뒤 전체 PASS. 어느 테스트가 어떤 글로 실패했는지 보고서에 적는다.

- [ ] **Step 6: 커밋**

`git add crates/verify/src/wake.rs crates/verify/src/seconds.rs crates/verify/src/driver.rs crates/verify/tests/wake_test.rs crates/verify/tests/seconds_test.rs` 뒤 `git commit -F <메시지 파일>` — 제목 `feat(verify): 깨어남 지연에서 멈춤을 초마다 묶고 번호를 붙인다 (verify-stall)`.

---

### Task 2: 시험 결과에 싣기 (`driver.rs`)

**Files:**
- Modify: `crates/verify/src/driver.rs`
- Modify: `crates/verify/tests/report_test.rs` (`CaseResult` 리터럴은 `case()` 도우미 한 곳 — `stalls: None,`)
- Test: `crates/verify/tests/driver_test.rs`, `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: Task 1의 `stall_limit_us`·`StallLog::numbered`·`Stalls`·`request_span`·`WakeProbe::start(Option<u64>)`·`finish()`.
- Produces: `CaseResult` 필드 `pub stalls: Option<Stalls>` — 문서 주석 「이 시험이 도는 동안의 멈춤. 재지 않은 시험과 기준이 없는 운영체제는 None.」 `wake` 필드 바로 다음에 둔다.

규칙:
- `WakeProbe::start(stall_limit_us(os))` — `os`는 `SuiteResult.os`를 채우는 지역 변수다(`grep -n 'let os = std::env::consts::OS' crates/verify/src/driver.rs`).
- `probe.finish()`는 `result`를 만드는 블록 안에서 불리므로, 멈춤 묶음을 밖으로 꺼낼 변수(`let mut stall_log = None;`)를 `let mut wake = None;` 옆에 둔다.
- 번호는 `match result { … }`가 `log`를 돌려준 뒤, `cases.push` 앞에서 붙인다: 비교 시험(`is_compare`)이면 `span = None`, 아니면 `request_span(&log)`. 비교 시험 갈래의 `log`는 늘 빈 기록이라 이 가드는 테스트로 가를 수 없다 — 그 사실을 주석 한 줄로 적는다. 실행 자체가 실패한 갈래는 `log`가 빈 기록이라 `None`이 되고, 맞대기가 실패로 정한 갈래는 기록이 남아 번호가 붙는다(spec F8).
- 돌리지 않은 시험·재기를 시작하지 않은 시험은 `stalls: None`(`wake`와 같다).

- [ ] **Step 1: 실패하는 테스트를 쓴다 (`driver_test.rs`)**

① 돌리지 않음 테스트(`grep -n 'c.wake.is_none()' crates/verify/tests/driver_test.rs`의 단언)에 `&& c.stalls.is_none()`을 더한다.

② `drop_reports_keeps_log_but_not_reports`(가짜 대상이 부하를 내지 않아 정답 기록이 비고 맞대기가 「닿지 못함」으로 끝나는 시험)의 첫 시험 `c`에 더한다 — 기록이 비면 번호가 없다:

```rust
match handicap_verify::wake::stall_limit_us(std::env::consts::OS) {
    Some(limit) => {
        let s = c.stalls.as_ref().expect("기준이 있는 운영체제는 멈춤 값을 싣는다");
        assert_eq!(s.limit_us, limit);
        assert!(s.numbered.is_none(), "정답 기록이 빈 시험은 번호를 붙이지 않는다");
    }
    None => assert!(c.stalls.is_none()),
}
```

③ `crates/controller/tests/measurement_truth_test.rs`의 `short_suite_matches_truth`(실제 부하가 나가 정답 기록이 있는 유일한 자리)에서, 시험마다 도는 고리의 `assert!(!compared(c).is_empty(), "{}: 항목이 없음", c.id);` 다음에 더한다(`driver_test.rs`의 시험은 모두 정답 기록이 비어 이 단언을 둘 수 없다):

```rust
match handicap_verify::wake::stall_limit_us(std::env::consts::OS) {
    Some(_) => {
        let s = c.stalls.as_ref().unwrap_or_else(|| panic!("{}: 멈춤 값이 없음", c.id));
        assert_eq!(s.numbered.is_some(), !c.compare, "{}: 초 번호", c.id);
    }
    None => assert!(c.stalls.is_none(), "{}", c.id),
}
```

그 고리가 비교 시험을 거르고 돈다면 위 단언은 그대로 두고(`!c.compare`가 늘 참), 비교 시험 쪽은 `cmp_change` 갈래의 `assert!(c.compare, "cmp_change는 비교 시험");` 다음 줄에 `assert!(c.stalls.as_ref().is_none_or(|s| s.numbered.is_none()));`를 둔다.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test driver_test`, `cargo nextest run -p handicap-controller --test measurement_truth_test --no-run`
Expected: 둘 다 컴파일 실패(`stalls` 필드 없음).

- [ ] **Step 3: 구현한다**

`CaseResult`에 필드를 더하고, `driver.rs`의 리터럴 한 곳(`cases.push(CaseResult {`)과 `report_test.rs`의 `case()` 한 곳을 채운다(테스트 쪽은 `stalls: None`).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`, `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: PASS.

- [ ] **Step 5: 커밋**

제목 `feat(verify): 시험 결과에 멈춤과 초 번호를 싣는다 (verify-stall)`.

---

### Task 3: 보고서와 `raw.json` (`report.rs`)

**Files:**
- Modify: `crates/verify/src/report.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: `CaseResult.stalls: Option<Stalls>`, `Stalls`·`Numbered`·`StallSecond`, `stall_limit_us`.
- Produces: 없음(Task 4가 같은 파일에 `stall_line`을 더한다).

규칙(R8–R14, 글은 「글 표」):
- T1: 제목 줄의 깨어남 지연 뒤에 최댓값을 늘 붙인다(지금 그 글을 내는 조건 그대로 — 돌리지 않은 시험은 없음).
- 시험 글: `stalls`가 `Some`이고 `count >= 1`이면 `<p class="pcnote">` 하나 = T2 + (T3) + (T4) + T5. 「PC가 바빴다」 글 다음, `match &c.outcome` 앞. 실행 실패인 시험에도 낸다.
- T6: 「PC가 바빴던 시험」 줄 바로 다음. `count >= 1`인 시험의 번호(1부터)를 `, `로.
- T7: `item_row`에 인자를 하나 더해(`stall_suffix: Option<&str>`), `second_note`가 `Some`이고 그 줄이 불일치일 때만 덧말 글 끝에 붙인다. 붙일 글은 시험마다 한 번 만든다: `numbered`가 `Some`이고 `seconds`가 비어 있지 않을 때만 `Some`. 구간 밖은 덧말에 적지 않는다.
- T9–T11: 용어 풀이 「PC 상태(깨어남 지연)」 바로 다음에 항목 하나. `stall_limit_us(r.os)`가 `Some`이면 T10, `None`이면 T11.
- `raw.json`(R14): `wake_delay` 객체에 `stall_limit_us`(`stall_limit_us(os)`, 없으면 `null`)와 `stalls`를 더한다. `stalls`는 `CaseResult.stalls`가 `None`이면 `null`, `Some`이면 `{"count", "max_us"}`에 `numbered`가 `Some`일 때만 `"seconds": [{"second","count","max_us"}…]`, `"hidden_seconds"`, `"outside": {"seconds", "max_us"}`를 더한다. `wake`가 `None`인 시험은 지금처럼 `wake_delay` 키가 없다.

- [ ] **Step 1: 실패하는 테스트를 쓴다 (`report_test.rs`)**

도우미:

```rust
fn stalls(count: u64, max_us: u64, numbered: Option<Numbered>) -> Stalls {
    Stalls { limit_us: 5_000, count, max_us, numbered }
}
fn sec(second: i64, count: u64, max_us: u64) -> StallSecond {
    StallSecond { second, count, max_us }
}
```

테스트(이름과 단언):

- `head_line_always_shows_max`: `simple()`에 `wake(287)` → `html.contains(" · 깨어남 지연 p99.9 287µs · 최대 4.287ms</span></h4>")`.
- `stalled_case_gets_note_without_busy_mark`: `two_cases()`, 시험 2에 `wake(287)`과 `stalls(3, 101_199, Some(Numbered { seconds: vec![sec(3, 2, 101_199), sec(16, 1, 7_074)], hidden_seconds: 0, outside_seconds: 2, outside_max_us: 6_100 }))`.
  - `html.contains("<p class=\"pcnote\">이 시험이 도는 동안 PC가 멈춘 때가 있었다: 1ms 잠들기가 5.000ms 넘게 늦게 깨어난 것이 3번, 가장 길게는 101.199ms. 멈춤이 있던 초: 3(101.199ms), 16(7.074ms). 요청 구간 밖: 2초(가장 길게 6.100ms). 초 경계나 위쪽 백분위의 차이에 섞였을 수 있다. 판정은 바꾸지 않았다.</p>")`
  - `!html.contains("이 시험이 도는 동안 PC가 바빴다")`
  - `html.contains("<p class=\"legend\">멈춤이 있었던 시험: 2. 값은 시험별 상세에 있다.</p>")`
  - `raw_json(&r)["cases"][1]["verdict"] == json!("불일치")`(판정 그대로)
  - `raw_json(&r)["cases"][1]["wake_delay"]["stalls"] == json!({"count": 3, "max_us": 101_199, "seconds": [{"second": 3, "count": 2, "max_us": 101_199}, {"second": 16, "count": 1, "max_us": 7_074}], "hidden_seconds": 0, "outside": {"seconds": 2, "max_us": 6_100}})`
  - `raw_json(&r)["cases"][1]["wake_delay"]["stall_limit_us"] == json!(5_000)`
- `hidden_seconds_are_counted_in_the_note`: `seconds` 둘 + `hidden_seconds: 4`, 구간 밖 0 → `html.contains(" 멈춤이 있던 초: 3(101.199ms), 16(7.074ms) · 그 밖 4초. 초 경계나")`, `!html.contains("요청 구간 밖:")`.
- `unnumbered_stalls_show_count_only`: `stalls(2, 9_000, None)` → `html.contains("넘게 늦게 깨어난 것이 2번, 가장 길게는 9.000ms. 초 경계나")`, `!html.contains("멈춤이 있던 초")`, `raw["wake_delay"]["stalls"] == json!({"count": 2, "max_us": 9_000})`.
- `zero_stalls_has_no_note_but_keeps_json`: `stalls(0, 0, Some(Numbered { seconds: vec![], hidden_seconds: 0, outside_seconds: 0, outside_max_us: 0 }))` → `!html.contains("PC가 멈춘 때가 있었다:")`(용어 풀이 글은 `「PC가 멈춘 때가 있었다」고`라 겹치지 않는다), `!html.contains("멈춤이 있었던 시험")`, `raw["wake_delay"]["stalls"] == json!({"count": 0, "max_us": 0, "seconds": [], "hidden_seconds": 0, "outside": {"seconds": 0, "max_us": 0}})`.
- `stall_and_busy_notes_both_show_busy_first`: 한 시험에 `wake(3_510)` + 멈춤 → 두 글의 `html.find` 위치가 「바빴다」 < 「멈춘 때가 있었다」.
- `failed_case_keeps_stall_note`: `CaseOutcome::ExecFailed`인 시험에 `wake`·`stalls` → 글이 있다.
- `os_without_stall_limit`: `r.os = "windows"`, `stalls: None`, `wake(50_000)` → `html.contains("이 운영체제에서는 기준을 잰 적이 없어 「PC가 멈춘 때가 있었다」는 표시를 하지 않는다.")`, `raw["wake_delay"]["stall_limit_us"] == Value::Null`, `raw["wake_delay"]["stalls"] == Value::Null`.
- `definitions_explain_stalls`: macOS → 글 표 T10에 `{limit}` = `5.000ms`를 넣은 글 전체를 `html.contains`.
- `mismatched_second_row_gets_stall_suffix`: 소제목 `초별`인 불일치 줄(기존 초별 줄 도우미 — `grep -n '초별 p99: 한계를 넘은 초' crates/verify/tests/report_test.rs` 근처)과 덧말 `초 5개 · 다른 초: 16(746/745)`를 가진 건수 줄 하나를 불일치로 만들고 `stalls`에 초 16·17 → `html.contains("초 5개 · 다른 초: 16(746/745) · 멈춤이 있던 초: 16, 17</div>")`. 숨은 초 3이면 `… · 멈춤이 있던 초: 16, 17 · 그 밖 3초</div>`.
- `matching_second_row_gets_no_stall_suffix`: 같은 시험에서 일치인 초별 줄의 덧말은 그대로다 — `html.matches(" · 멈춤이 있던 초: ").count()`가 불일치 줄의 수와 같다.
- `outside_only_stalls_add_no_suffix`: `seconds`가 비고 `outside_seconds: 1` → 불일치 초별 줄이 있어도 `!html.contains(" · 멈춤이 있던 초: ")`.

기존 테스트 가운데 제목 줄 끝을 `…µs</span></h4>`·`…ms</span></h4>`로 단언하는 것(`grep -n '깨어남 지연 p99.9' crates/verify/tests/report_test.rs`)과 `wake_delay` 객체 전체를 단언하는 것(`quiet_case_shows_wake_delay_without_busy_note`)은 새 글·새 키에 맞게 고친다(그 테스트의 `stalls`가 `None`이므로 `"stall_limit_us": 5000, "stalls": null`이 더해진다).

표본 보고서(`VERIFY_SAMPLE_OUT`을 읽는 `#[ignore]` 테스트)의 `steady` 시험에 최악 입력을 넣는다: `wake` + `stalls(123_456, 2_500_000, Some(Numbered { seconds: (0..20).map(|k| sec(k, 9, 2_500_000 - k as u64)).collect(), hidden_seconds: 1_037, outside_seconds: 1_012, outside_max_us: 1_876_543 }))`(1초를 넘는 길이와 네 자리 수 — 글에 `2,500.000ms`·`123,456번`·`1,037초`가 나온다), 그리고 그 시험의 초별 줄 하나를 불일치로(이미 불일치 줄이 있으면 그대로).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test report_test`
Expected: 새 테스트 FAIL.

- [ ] **Step 3: `report.rs`를 구현한다**

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 모두 PASS.

- [ ] **Step 5: 되돌려 확인**

`item_row`의 「불일치일 때만」 조건을 지우고 `matching_second_row_gets_no_stall_suffix`가 FAIL하는지 본 뒤 되돌린다. 구간 밖을 덧말에 넣도록(붙일 글 조건에서 `seconds`가 비었는지를 보지 않게) 바꾸고 `outside_only_stalls_add_no_suffix`가 FAIL하는지 본 뒤 되돌린다. 두 번 모두 되돌린 뒤 전체 PASS. 결과(어느 테스트가 어떤 글로 실패했는지)를 보고서에 적는다.

- [ ] **Step 6: 인쇄 폭 넘침을 잰다 (R13)**

Run: `VERIFY_SAMPLE_OUT=<스크래치 폴더>/stall-sample cargo test -p handicap-verify --test report_test -- --ignored`
만들어진 HTML을 폭 718px에서 열어 `pcnote`·덧말(`.note`)·요약 줄(`.legend`)의 `scrollWidth > clientWidth`인 요소와 문서의 가로 넘침(`document.documentElement.scrollWidth > 718`)을 센다(Playwright `browser_resize` 718 → `browser_evaluate`). 기대: 0. 넘치면 CSS를 고치지 말고 멈춰 보고한다. (이 스텝은 구현자가 브라우저 도구가 없으면 「재지 못함」으로 보고하고 orchestrator가 잰다.)

- [ ] **Step 7: 커밋**

제목 `feat(verify): 보고서와 raw.json에 「멈춤이 있었음」을 적는다 (verify-stall)`.

---

### Task 4: 터미널 줄과 커밋 게이트 테스트의 출력

**Files:**
- Modify: `crates/verify/src/report.rs` (`stall_line`)
- Modify: `crates/verify/src/main.rs`
- Modify: `crates/controller/tests/measurement_truth_test.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces:**
- Produces: `pub fn stall_line(r: &SuiteResult) -> Option<String>` — `stalls.count >= 1`인 시험이 없으면 `None`. 있으면 글 표 T8(시험 순서, `, `로).

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```rust
#[test]
fn stall_line_lists_stalled_cases() {
    let mut r = two_cases();
    assert_eq!(stall_line(&r), None);
    r.cases[0].stalls = Some(stalls(0, 0, None));
    assert_eq!(stall_line(&r), None);
    r.cases[0].stalls = Some(stalls(2, 7_074, None));
    r.cases[1].stalls = Some(stalls(1, 101_199, None));
    assert_eq!(
        stall_line(&r).as_deref(),
        Some("멈춤이 있었던 시험: fixed(2번, 가장 긴 7.074ms), steps(1번, 가장 긴 101.199ms)")
    );
}
```

`summary_line_and_all_pass`는 그대로 통과해야 한다(요약 줄의 글은 바꾸지 않는다).

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test report_test stall_line`
Expected: 컴파일 실패.

- [ ] **Step 3: 구현한다**

- `stall_line`을 `summary_line` 다음에 둔다.
- `main.rs`: `println!("{}", summary_line(&result));` 바로 다음에 `if let Some(line) = stall_line(&result) { println!("{line}"); }`.
- `measurement_truth_test.rs`의 `short_suite_matches_truth`: `let r = result.unwrap();` 바로 다음에 `if let Some(line) = handicap_verify::report::stall_line(&r) { eprintln!("{line}"); }`.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`, `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: PASS.

- [ ] **Step 5: 커밋**

제목 `feat(verify): 터미널과 짧은 판 테스트 출력에 멈춤이 있었던 시험을 적는다 (verify-stall)`.

---

### Task 5: 실측 · 기준 값 확인 · 문서 (orchestrator가 직접)

subagent에 넘기지 않는다 — 실측은 `target/`을 오래 쓰고, 결과를 사용자에게 물어야 한다. **이 task의 값은 저작 시점에 알 수 없다 — 구현 중 실측으로 확정한다.**

**Files:**
- Modify: `docs/dev/measurement-verification.md` (「허용 폭을 넘었을 때」의 순서 · 「PC 상태」 절)
- Modify: `crates/verify/CLAUDE.md`
- Modify(값을 바꾸기로 했을 때만): `crates/verify/src/wake.rs`의 `stall_limit_us`와 그 값을 적은 테스트·글

- [ ] **Step 1: 릴리즈 빌드**

Run: `cargo build --release -p handicap-verify -p handicap-controller -p handicap-worker`

- [ ] **Step 2: `steady` 20번**

n = 1..20으로 한 번씩(단독 호출): `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --only steady --out <스크래치 폴더>/stall-steady-<n>`
실행마다 `raw.json`의 `cases[0].wake_delay`에서 `max_us`·`stalls.count`·`stalls.max_us`·`stalls.seconds`·`stalls.outside`, 요약 줄(일치 수)을 모은다. PC를 쓰지 않는 동안 돌리고, 돌린 때 PC에서 무엇이 돌고 있었는지(이 세션 포함) 적는다.

- [ ] **Step 3: 전체 판 한 번**

Run: `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --out <스크래치 폴더>/stall-full-1`
기대: 줄 수 1194 그대로(이 조각은 판정 줄을 더하지 않는다), 길이 625초 안팎. 시험마다의 멈춤 횟수, 표시가 붙은 시험 수를 적는다. 불일치가 나면 덮지 않고 그 시험의 멈춤 글과 함께 적는다.

- [ ] **Step 4: 사용자에게 보고하고 묻는다 (R16) — STOP**

보고: `steady` 20번에서 분당 멈춤 수(기준 5ms), 가장 긴 길이의 분포, 전체 판에서 표시가 붙은 시험 수 / 시험 수, 불일치가 있었다면 그 실행의 멈춤과 어긋난 초. 묻는 것: 기준 5ms를 그대로 둘지. 사용자가 다른 값을 고르면 `stall_limit_us`와 그 값을 적은 테스트·글 표의 예시 값을 고치고 Step 2–3을 그 값으로 다시 돈다.

- [ ] **Step 5: 라이브(spec §6)**

- US1·US3: Step 3의 보고서·`raw.json`에서 멈춤이 있었던 시험의 글·요약 줄을 눈으로. 멈춤이 한 번도 없었다면 `--only steady`를 돌리는 동안 `kill -STOP <handicap-verify PID>` → 50ms 뒤 `kill -CONT`(스크립트 파일로). 그 실행은 실행 실패나 불일치가 될 수 있고 실측·줄 수 확인에 넣지 않는다.
- US2: 초별 줄이 어긋난 실행이 Step 2–3에 있었으면 그 보고서, 없으면 Task 3 Step 6의 표본 보고서.
- US4: 보고서의 용어 풀이 「멈춤」.
- US5: Step 2–3의 터미널 출력. `cargo nextest run -p handicap-controller --test measurement_truth_test --no-capture`의 출력에 줄이 나오는지(멈춤이 없으면 「줄 없음 — 함수의 단위 테스트와 부르는 줄 읽기로만 확인」이라고 적는다).
- R13: Task 3 Step 6을 구현자가 못 쟀으면 여기서 잰다.

- [ ] **Step 6: 문서**

- `docs/dev/measurement-verification.md`:
  - 「5. 허용 폭을 넘었을 때」의 순서에서 「PC가 바빴다」 글을 보는 줄(`grep -n '이 시험이 도는 동안 PC가 바빴다' docs/dev/measurement-verification.md`) 다음에 한 줄: 그 시험에 「PC가 멈춘 때가 있었다」 글이 있는지, 멈춤이 있던 초가 어긋난 초(또는 그 앞 초)와 겹치는지 본다. 겹쳐도 허용 폭은 그대로 두고 다시 돌린다.
  - 「PC 상태」 절 끝에 소절 「멈춤(2026-12-09)」: 뜻(R12의 내용), 기준 값과 왜 그 값인지(경계 피하기 여유의 절반 · §B123의 관찰), `raw.json` 키(R14), 못 보는 것, Step 2–3의 실측(명령·횟수·결과 값 그대로), 사용자 결정(Step 4의 답).
- `crates/verify/CLAUDE.md`의 「불일치가 나면 그 시험의 「깨어남 지연」부터 본다」 줄 끝에: 「PC가 바빴다」 표시가 없어도 「PC가 멈춘 때가 있었다」 글과 멈춤이 있던 초를 본다 · 기준(`stall_limit_us`)도 실측과 사용자 결정으로만 바꾼다 · 이 표시가 없다는 것은 조용했다는 증거가 아니다. `(verify-stall)`.

- [ ] **Step 7: 커밋**

문서만이면 제목 `docs(verify): 멈춤 표시의 뜻·기준·실측 (verify-stall)`. 기준 값을 바꿨으면 그 코드 커밋을 따로 먼저.

---

## 끝난 뒤 (plan 밖 — 파이프라인)

`handicap-reviewer` 브랜치 전체 리뷰 → `finish-slice` §0 보안 grep(매치하면 `security-reviewer`) → `/finish-slice`(build-log·roadmap §B124·현황판·상태줄·메모리).
