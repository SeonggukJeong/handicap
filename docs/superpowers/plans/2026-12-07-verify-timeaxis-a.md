# verify-timeaxis 조각 A 구현 계획 — 초별 값 · 표준편차

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`에 시험 `spread`를 더해, 리포트의 초별 값(요청 수·오류 수·상태 코드·표본 수·평균·p50·p95·p99)과 표준편차를 정답 서버 기록에서 다시 계산한 값과 맞댄다. 짧은 판에도 `spread`를 넣는다.

**Architecture:** 정답 서버가 요청마다 벽시계 시각을 적고, 「경계 피하기」가 켜진 응답은 벽시계 초의 가운데 구간(`[m, 1000ms − m)`)에만 내보낸다. 새 모듈 `seconds.rs`가 정답 기록과 리포트 `windows[]`를 초별로 묶는 순수 함수를 주고, `compare.rs`가 그 둘을 맞대 「초별」 소제목의 줄을 만든다. 표준편차는 `stats.rs`의 순수 함수로 계산해 요약 통계 줄에 한 줄 더한다. `spread`는 Task 4에서 정의만 하고, 묶음(전체 판·짧은 판)에 넣는 것은 실측 상수와 함께 Task 6의 한 커밋에서 한다 — 묶음에 든 시험은 허용 폭 표에 값이 있어야 하기 때문이다(`compare_test.rs`의 `tables`).

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json, clap. `handicap-*`·`hyper`·`hdrhistogram` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md`(US 블록·R 번호의 원천). 이 plan은 §3.0의 조각 A — R1–R8, R11–R13, R15–R20·§5·§7·§8 가운데 `spread`에 해당하는 것. 조각 B(`steady`·`over60`, R9·R10·R14)는 이 plan에 없다.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). 표준편차·초별 묶기는 `crates/verify` 안에 따로 구현한다.
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 이미 있는 시험 17개의 주소·항목·라벨·항목 순서·허용 폭은 바뀌지 않는다. 기존 테스트의 기대값은 고치지 않는다. 허용하는 변화는 다섯뿐이다: ① 구조체 리터럴(`Record`·`Behavior`·`CaseSpec`·`CaseResult`·`SuiteResult`·`Bounds`)에 새 칸 채우기, `match`에 `Unit::Seconds` 갈래 더하기 ② 묶음에 든 시험 목록·개수·순번을 단언하는 줄(Task 6 Step 1이 줄을 하나하나 적는다) ③ `requests_csv`의 머리 줄·칸 수를 단언하는 줄(새 칸 둘) ④ 보고서 「이 결과만으로 판단할 수 없는 것」 문장을 통째로 단언하는 줄(Task 5) ⑤ `measurement_truth_test.rs`의 표본 접두 고르기(`errors` → `errors`·`spread`).
- 경계 피하기가 꺼진 응답(기존 시험 전부)의 정답 서버 동작은 바뀌지 않는다.
- 건수 항목의 허용 폭은 0이다. 구현·실측에서 건수가 어긋나거나 응답 시간이 허용 폭을 넘으면 **허용 폭을 넓히거나 시험 조건을 바꿔 덮지 말고 멈춰서** 재현 명령·`--dump-requests` 결과와 함께 사용자에게 보고한다(spec R16).
- 보고서·`raw.json`·`requests-<시험>.csv`에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다. 시각은 그 시험의 기준 시각(첫 정답 기록을 다 읽은 벽시계 시각이 든 초의 시작)부터 센 값으로 적는다(spec §7).
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-timeaxis`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. 리포트에 `windows`가 통째로 없거나, 한 초에 `windows` 줄이 둘 이상이면(스텝이 여럿이거나 줄이 겹침) 죽지 않고 건너뛰지도 않는다 — 없으면 초별 줄이 모두 「불일치」(값 없음), 줄이 둘 이상인 초는 건수는 더하고 응답 시간은 「한계를 넘은 초」로 센다(Task 3 `windows_missing_is_mismatch`·`two_rows_in_a_second`).
2. 응답을 쓰지 못한 기록(벽시계 시각 없음)은 초별 묶기에서 빠지고 죽지 않는다. 그 기록이 있는 시험은 기존대로 건수 줄에서 드러난다(Task 3 `unanswered_record_has_no_second`).
3. 한 초의 요청이 모두 오류라 통과 표본이 0개인 초는 `n` 0·`mean_us` 없음이 정상이다(Task 3 `second_with_no_passed_sample`).
4. `--edge-margin-ms`에 0·251·글자를 주면 시험을 돌리기 전에 거부한다(Task 5 `edge_margin_flag_range`).
5. 표준편차는 표본 1개에서 0, 표본 100,000개 × 60,000,000µs에서 넘치지 않는다(Task 1 `stdev_one_sample`·`stdev_large_values`).

## 파일 구조

```
crates/verify/src/stats.rs       stdev_us
crates/verify/src/record.rs      Record의 벽시계 칸 셋
crates/verify/src/server.rs      Behavior.avoid_edge, edge_wait_ms, 경계 피하기, 벽시계 기록, 여유 설정
crates/verify/src/seconds.rs     (새 파일) 초별 묶기: 정답 기록 → 초, 리포트 windows → 초, 기준 시각
crates/verify/src/compare.rs     Unit::Seconds, 초별 줄, 표준편차 줄, 「가운데 구간에 내보내지 못함」 실행 실패
crates/verify/src/cases.rs       CaseSpec.seconds·stdev, spread 시험, 묶음
crates/verify/src/tolerance.rs   초별 여유·표준편차 허용 폭·경계 여유(Task 6에서 실측값)
crates/verify/src/driver.rs      Bounds.edge_margin_ms·only, CaseResult.seconds, SuiteResult.edge_margin_ms
crates/verify/src/report.rs      raw.json seconds, requests_csv 새 칸, 초별 줄의 덧말, 보고서 글
crates/verify/src/main.rs        --edge-margin-ms, --only (둘 다 도움말에 없음)
crates/verify/tests/*.rs         stats_test·server_test·seconds_test(새 파일)·compare_test·cases_test·report_test·cli_test·driver_test
crates/controller/tests/measurement_truth_test.rs   짧은 판 spread
scripts/measurement-tolerances.py                    새 줄 읽기
docs/dev/measurement-verification.md · crates/verify/CLAUDE.md
```

---

### Task 1: 표준편차 계산

**Files:**
- Modify: `crates/verify/src/stats.rs`
- Test: `crates/verify/tests/stats_test.rs`

**Interfaces:**
- Produces: `pub fn stdev_us(samples_us: &[u64]) -> Option<u64>` — 모집단 표준편차(µs, 반올림). 빈 입력은 `None`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`stats_test.rs`에 더한다)

```rust
use handicap_verify::stats::stdev_us;

#[test]
fn stdev_hand_computed() {
    // 평균 5, 제곱 차이 합 32, ÷ 8 = 4, 제곱근 2
    assert_eq!(stdev_us(&[2, 4, 4, 4, 5, 5, 7, 9]), Some(2));
    // 평균 2.5, 제곱 차이 합 5, ÷ 4 = 1.25, 제곱근 1.118… → 1
    assert_eq!(stdev_us(&[1, 2, 3, 4]), Some(1));
    // 평균 20,000, 제곱 차이 합 2 × 10,000² ÷ 2 → 10,000
    assert_eq!(stdev_us(&[10_000, 30_000]), Some(10_000));
}

#[test]
fn stdev_one_sample() {
    assert_eq!(stdev_us(&[123_456]), Some(0));
}

#[test]
fn stdev_empty() {
    assert_eq!(stdev_us(&[]), None);
}

#[test]
fn stdev_large_values() {
    // 절반 0, 절반 60,000,000 → 평균 30,000,000, 표준편차 30,000,000
    let mut v = vec![0u64; 50_000];
    v.extend(std::iter::repeat_n(60_000_000u64, 50_000));
    assert_eq!(stdev_us(&v), Some(30_000_000));
}
```

- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test stats_test` → `stdev_us`가 없어 컴파일 실패.
- [ ] **Step 3: `stdev_us`를 구현한다** — 합과 제곱합을 `u128`로 모은 뒤 `분산 = (n × 제곱합 − 합²) ÷ n²`을 `f64`로 나눠 제곱근·반올림한다(평균을 먼저 `f64`로 내서 빼지 않는다 — 큰 값에서 자릿수를 잃는다).
- [ ] **Step 4: 통과를 확인한다** — 같은 명령, 4개 PASS.
- [ ] **Step 5: 커밋** — `feat(verify): 표본의 표준편차 계산 (verify-timeaxis A1)`

---

### Task 2: 정답 서버 — 벽시계 기록과 경계 피하기

**Files:**
- Modify: `crates/verify/src/record.rs`, `crates/verify/src/server.rs`, `crates/verify/src/report.rs`(`requests_csv`), `crates/verify/src/cases.rs`(`plain`·`json_plain`·`slow_body`의 `Behavior` 리터럴에 새 칸)
- Test: `crates/verify/tests/server_test.rs`, `crates/verify/tests/report_test.rs`(csv)

**Interfaces:**
- Produces:
  - `Record`에 칸 셋: `pub wall_read_us: u64`(요청을 다 읽은 때의 UNIX µs), `pub wall_sent_us: Option<u64>`(응답을 쓰기 직전 — `t_last`를 적는 자리), `pub wall_after_us: Option<u64>`(응답을 다 쓴 직후). 응답을 쓰지 못한 기록은 뒤 둘이 `None`.
  - `Behavior`에 `pub avoid_edge: bool`. `plain(…)`·`json_plain(…)`은 `false`.
  - `pub fn edge_wait_ms(pos_ms: u32, margin_ms: u32) -> u32` (`server.rs`) — 초 안의 위치 `pos_ms`(0–999)에서 기다릴 ms. 구간 `[margin, 1000 − margin)` 안이면 0, `pos < margin`이면 `margin − pos`, `pos ≥ 1000 − margin`이면 `1000 − pos + margin`.
  - `pub const EDGE_RETRIES: u32 = 3;`
  - `impl TruthServer { pub fn set_edge_margin_ms(&self, margin_ms: u32) }` — 기본 100. 그 뒤에 오는 요청부터 적용.
  - `requests_csv`의 머리 줄 끝에 `read_ms,sent_ms` 두 칸: 기준 시각(그 로그에서 `wall_read_us`가 가장 작은 기록의 초의 시작)부터 센 ms. `wall_sent_us`가 없으면 빈 칸.

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`server_test.rs`)
  - `edge_wait_table`: `edge_wait_ms`를 여유 100에서 위치 0 → 100, 99 → 1, 100 → 0, 899 → 0, 900 → 200, 999 → 101로 단언. 여유 250에서 249 → 1, 250 → 0, 749 → 0, 750 → 500.
  - `wall_times_recorded`: 동작 `plain(5ms, 200)`으로 요청 3건을 보낸 뒤 기록마다 `wall_read_us > 0`, `wall_sent_us`·`wall_after_us`가 `Some`이고 `wall_read_us ≤ wall_sent_us ≤ wall_after_us`, `wall_sent_us − wall_read_us`가 5,000 이상 1,000,000 미만.
  - `unanswered_has_no_sent_time`: 기존 「응답 전에 닫힘」 테스트와 같은 방법으로 응답을 못 쓴 기록을 만들고 `wall_sent_us`·`wall_after_us`가 `None`.
  - `avoid_edge_sends_mid_second`: `set_edge_margin_ms(200)` 뒤 동작 `Behavior { avoid_edge: true, ..plain(Duration::ZERO, 200) }`로, 연결 4개가 2.2초 동안 쉬지 않고 요청을 보낸다. 모든 기록에서 `wall_sent_us`의 초 안 위치(ms)가 200 이상 800 미만이고 `wall_after_us ÷ 1,000,000 == wall_sent_us ÷ 1,000,000`. 기록이 20건 이상.
  - `avoid_edge_off_is_not_held`: 같은 조건에서 `avoid_edge: false`면 2.2초 동안 초 안 위치가 200 미만이거나 800 이상인 기록이 1건 이상 있다(경계 피하기가 꺼지면 붙잡지 않는다).
  - `report_test.rs`의 `requests_csv` 테스트: 머리 줄이 `…,read_ms,sent_ms`로 끝나고, 로그에 기록 둘: 첫 기록은 `wall_read_us` 1,700,000,000,400,000(초 안 위치 400ms), 둘째는 그 초의 시작에서 1,500,000µs 뒤에 읽고 1,620,000µs 뒤에 보냄 → 첫 기록의 `read_ms`가 `400`, 둘째의 두 칸이 `1500,1620`, 응답을 못 쓴 기록의 `sent_ms` 칸이 빈 칸.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test server_test --test report_test` → 컴파일 실패.
- [ ] **Step 3: 구현한다**
  - 벽시계는 `SystemTime::now().duration_since(UNIX_EPOCH)`의 µs.
  - `respond`에서 `head_delay` 기다리기가 끝난 뒤 **응답 바이트를 먼저 다 만든다**. 그다음 벽시계를 읽는다. `b.avoid_edge`이면 그 읽기의 초 안 위치로 `edge_wait_ms`를 구해 0이 아니면 그만큼 잠들고 다시 읽기를 `EDGE_RETRIES`번까지 되풀이한다. 그래도 구간 밖이면 그대로 내보낸다.
  - **`wall_sent_us`는 그 마지막 읽기 값 그대로다**(구간 판정에 쓴 값과 기록하는 값이 같은 읽기여야 한다 — 따로 읽으면 구간 끝에서 판정은 안, 기록은 밖이 된다). 그 바로 다음 줄에서 `t_head`를 읽고 쓴다. 나눠 보내는 응답은 마지막 조각을 쓰기 직전(`t_last` 자리)에 벽시계를 다시 읽어 `wall_sent_us`로 적는다(경계 피하기는 한 번에 쓰는 응답에만 쓴다). `wall_after_us`는 마지막 `write_all`이 성공한 직후에 읽는다.
  - `Outcome`·`Record` 만드는 곳과 기존 `Record {` 리터럴(테스트 포함, `grep -rn '[^a-zA-Z]Record {' crates/verify crates/controller/tests/measurement_truth_test.rs`)에 새 칸을 채운다. 테스트 리터럴의 값은 `wall_read_us: 0, wall_sent_us: None, wall_after_us: None`.
  - 기존 `Behavior {` 리터럴에 `avoid_edge: false`를 채운다(`grep -rn 'Behavior {' crates/verify`).
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 5: 되돌려 확인** — `respond`의 경계 피하기 갈래를 Edit로 지우면 `avoid_edge_sends_mid_second`가 실패하는지 본 뒤 Edit로 되돌린다.
- [ ] **Step 6: 커밋** — `feat(verify): 정답 서버가 벽시계 시각을 적고 초 경계를 피해 응답한다 (verify-timeaxis A2)`

---

### Task 3: 초별 묶기와 초별 줄

**Files:**
- Create: `crates/verify/src/seconds.rs`, `crates/verify/tests/seconds_test.rs`
- Modify: `crates/verify/src/lib.rs`(`pub mod seconds;`), `crates/verify/src/compare.rs`, `crates/verify/src/tolerance.rs`, `crates/verify/src/cases.rs`(`CaseSpec.seconds`), `crates/verify/src/driver.rs`(`CaseResult.seconds`), `crates/verify/src/report.rs`(`raw_json`)
- Test: `crates/verify/tests/seconds_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 2의 `Record.wall_read_us`·`wall_sent_us`·`wall_after_us`.
- Produces (`seconds.rs`):

```rust
/// 그 로그의 기준 초(UNIX 초): `wall_read_us`가 가장 작은 기록의 초. 기록이 없으면 None.
pub fn base_second(log: &CaseLog) -> Option<i64>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TruthSecond {
    pub count: u64,
    pub errors: u64,
    pub status: BTreeMap<u16, u64>,
    /// 그 초의 표본(µs) — `sample`이 고른 기록의 `last_us`.
    pub samples: Vec<u64>,
    /// 표본 가운데 새 연결 요청 수.
    pub new_conn: u64,
}

/// 응답을 내보낸 벽시계 초(`wall_sent_us ÷ 1,000,000`)로 묶는다. `wall_sent_us`가 없는 기록은 뺀다.
/// `is_error`: 그 기록이 오류인가. `in_sample`: 그 기록이 보는 표본에 드는가.
pub fn truth_seconds(
    records: &[&Record],
    is_error: &dyn Fn(&Record) -> bool,
    in_sample: &dyn Fn(&Record) -> bool,
) -> BTreeMap<i64, TruthSecond>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportSecond {
    /// 그 초의 `windows` 줄 수.
    pub rows: u64,
    pub count: f64,
    pub errors: f64,
    pub status: BTreeMap<u16, f64>,
    pub n: f64,
    /// 줄이 하나일 때만 Some. `mean_us`는 키가 없으면 None.
    pub mean_us: Option<f64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
}

/// 리포트의 `windows`를 `ts_second`로 묶는다. `windows`가 없거나 배열이 아니면 None.
/// 숫자 칸이 없는 줄은 그 칸을 NaN으로 더한다.
pub fn report_seconds(report: &Value) -> Option<BTreeMap<i64, ReportSecond>>;

/// 경계 피하기 시험의 기록 가운데, 쓰기 전 시각의 초 안 위치가 `[margin, 1000 − margin)` 밖이거나
/// 쓴 뒤 시각이 다른 초인 기록 수.
pub fn off_zone(records: &[&Record], margin_ms: u32) -> u64;
```

- Produces (그 밖):
  - `CaseSpec`에 `pub seconds: bool`(초별 줄을 만든다). `base(…)`는 `false`.
  - `Tolerances`에 `pub fn second_mean_a_us(&self, case_id: &str) -> Option<u64>`, `pub fn second_pct_a_ms(&self, case_id: &str, stat: Stat) -> Option<u64>`(p50·p95·p99만), `pub fn edge_margin_ms(&self) -> u32`, `pub fn with_edge_margin_ms(self, m: u32) -> Tolerances`. 이 task에서는 `Full`·`Short` 표가 두 여유에 `None`을, `Uniform(a)` 표가 `Some(a)`·`Some(a.div_ceil(1000))`을 돌려준다. `tolerance.rs`에 `pub fn default_edge_margin_ms(kind: Suite) -> u32`(이 task에서는 두 판 모두 100)를 두고, `for_os(os, kind)`는 여유를 그 함수에서, `uniform(…)`은 100에서 채운다(기본 여유의 출처는 이 함수 하나다).
  - `compare.rs`의 `Unit`에 `Seconds`(초의 수)를 더한다. 글자 모양은 `Count`와 같고(`fmt_value`·`fmt_diff`), 막대(`gauge`)는 그리지 않으며, 요약 표의 「건수 차이」(`count_diff_text`)와 응답 시간 최대 차이 계산에는 들지 않는다. `raw.json`의 단위 글자는 `"seconds"`. `NO_TABLE_NOTE`를 `pub`으로 바꾼다.
  - `compare.rs`: `pub const SECTION_SECONDS: &str = "초별";`, `pub const OFF_ZONE_REASON: &str = "응답을 초 가운데 구간에 내보내지 못함";`, `pub const MIN_UPPER_SECONDS: usize = 10;`, `pub const MIN_SECOND_SAMPLES: usize = 100;`
  - `compare.rs`: `pub fn second_rows(spec: &CaseSpec, log: &CaseLog, reports: &BTreeMap<String, Value>) -> Option<Value>` — `raw.json`에 싣는 초마다의 두 쪽 값. `spec.seconds`가 거짓이면 `None`. 모양: `[{"sec": 0, "truth": {"count", "errors", "status": {"200": n}, "n", "mean_us", "p50_us", "p95_us", "p99_us", "new_conn"}, "handicap": {"rows", "count", "errors", "status", "n", "mean_us", "p50_ms", "p95_ms", "p99_ms"}}]`. `sec`은 `base_second`부터 센 초 번호, 한쪽에만 있는 초는 그쪽만 싣고 다른 쪽은 `null`.
  - `CaseResult`에 `pub seconds: Option<Value>`. `raw_json`이 시험마다 `"seconds"` 키로 싣는다(없으면 키 생략).

**초별 줄(이 순서, 모두 `section = Some(SECTION_SECONDS)`):** `compare_case`가 `spec.seconds`이면 기존 줄 뒤에 붙인다. 표본은 `spec.samples`의 첫 표본, 리포트는 그 표본의 리포트, 오류·표본 판정은 `compare.rs`에 이미 있는 것(`error_count`·`subset`이 쓰는 규칙)을 기록 단위 술어로 꺼내 쓴다.

| # | 라벨 | 값 |
|---|---|---|
| 1 | `요청이 있는 초 수` | 정답 초 수 ↔ 리포트 초 수, 차이 0(`count_item`) |
| 2 | `요청 수가 다른 초` | 기대값 0(`handicap_zero`) — 두 쪽 초의 합집합에서 `count`가 다르거나 한쪽에만 있는 초 수 |
| 3 | `오류 수가 다른 초` | 기대값 0 |
| 4 | `상태 코드별 수가 다른 초` | 기대값 0 — 코드 하나라도 다르면 그 초를 센다(리포트의 키 `"0"`은 보내지 못한 요청이라 정답 쪽에 없다 — 리포트에 0이 아닌 값으로 있으면 다른 초다) |
| 5 | `응답 시간 표본 수가 다른 초` | 기대값 0 — 정답 `samples.len()` ↔ 리포트 `n` |
| 6 | `초별 평균: 한계를 넘은 초` | 기대값 0, 단위 `Unit::Seconds` |
| 7–9 | `초별 p50: 한계를 넘은 초`·`초별 p95: …`·`초별 p99: …` | 기대값 0, 단위 `Unit::Seconds` |

1–5의 단위는 `Unit::Count`다. 리포트 `status_counts`의 키가 숫자가 아니면 그 초는 「상태 코드별 수가 다른 초」로 센다. `off_zone`은 `wall_sent_us`가 없는 기록을 세지 않는다.

- 2–5의 `note`: `「초 {본 초 수}개」`. 다른 초가 있으면 뒤에 `· 다른 초: {초 번호}({정답}/{Handicap})`를 앞에서부터 10개까지 쉼표로 잇는다.
- 6–9의 판정(표본이 1개 이상인 정답 초마다):
  - 평균: 차이 = 리포트 `mean_us` − 정답 평균(µs, `truth_stats`와 같은 반올림). 아래 한계 `−(정답 × 0.001 + 1.0)`µs. 위 한계 `정답 × 0.001 + A`µs, `A = tol.second_mean_a_us(spec.id)`.
  - 백분위: 정답은 `nearest_rank`의 µs ÷ 1000(ms, 소수). 차이 = 리포트 `p50_ms` − 정답 ms. 아래 한계 `−(정답 × 0.001 + 1.0)`ms. 위 한계 `정답 × 0.001 + A`ms, `A = tol.second_pct_a_ms(spec.id, stat)`.
  - 그 초의 리포트 값이 없으면(`rows ≠ 1`, 또는 `n ≥ 1`인데 `mean_us` 없음) 한계를 넘은 초로 센다.
  - 위쪽을 판정하지 않는 초: 표본이 `MIN_SECOND_SAMPLES` 미만인 초, 백분위는 `2 × new_conn × 1000 ≥ 표본 수 × (1000 − q)`인 초(q = 500·950·990), 평균은 `new_conn ≥ 1`인 초, 그리고 `A`가 `None`이거나 `spec.latency`가 `LatencyMode::LowerOnly`일 때의 모든 초.
  - `note`: `「위쪽까지 판정한 초 {a}개 · 아래쪽만 판정한 초 {b}개 · 가장 큰 차이 {값}{단위}(초 {번호})」`. `A`가 `None`이면 기존 `NO_TABLE_NOTE`를 뒤에 잇는다.
  - `A`가 `Some`이고 `spec.latency == LatencyMode::Judged`인데 위쪽까지 판정한 초가 `MIN_UPPER_SECONDS` 미만이면 그 줄은 「불일치」다(값은 넘은 초 수 그대로, `note` 끝에 `· 위쪽까지 판정한 초가 10개 미만`).
- 리포트에 `windows`가 없으면(`report_seconds`가 `None`) 1–9 모두 `measured = NaN`인 「불일치」.
- `compare_case` 맨 앞(`log_failure` 다음): `spec.seconds`이고 `off_zone(기록, tol.edge_margin_ms()) > 0`이면 `CaseOutcome::ExecFailed(OFF_ZONE_REASON)`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `seconds_test.rs`(순수 함수): `base_second_is_earliest_read`, `truth_seconds_buckets_by_sent_time`(초 경계 앞뒤 1µs의 두 기록이 다른 초), `unanswered_record_has_no_second`, `report_seconds_sums_rows`(한 초에 줄 둘 → `rows` 2·건수 합·`mean_us`·백분위 `None`), `report_seconds_missing_keys`(`mean_us` 없음 → `None`, `capped` 없음은 무시), `report_seconds_without_windows`(→ `None`), `off_zone_counts`(여유 100에서 위치 99·900·쓴 뒤 다른 초 → 3, 위치 100·899 → 0).
  - `compare_test.rs`(줄): 시험 정의는 `spread`가 아직 없으므로 테스트 안에서 `fixed` 꼴 `CaseSpec`에 `seconds = true`를 켠 것을 쓴다. 도우미로 「초 12개 × 초마다 기록 120건(지연 10ms, 그 가운데 6건 500)」 로그와 그에 꼭 맞는 리포트 JSON을 만든다. 허용 폭은 `Tolerances::uniform(2_000, 20, 0.005)`.
    - `seconds_all_match`: 아홉 줄 모두 「일치」, 소제목 「초별」, 2–5의 `note`가 `초 12개`로 시작.
    - `second_shifted_record_is_mismatch`(R18): 정답 기록 하나의 `wall_sent_us`·`wall_after_us`를 +1,000,000 → `요청 수가 다른 초`가 「불일치」이고 값 2.
    - `second_mean_times_ten_is_mismatch`(R18): 리포트 한 줄의 `mean_us` × 10 → `초별 평균: 한계를 넘은 초`가 「불일치」이고 값 1.
    - `second_p95_floor_is_within_lower`: 리포트 `p95_ms`가 정답 µs의 ms 내림(예: 정답 10,900µs ↔ 리포트 10)이어도 「일치」.
    - `windows_missing_is_mismatch`: 리포트에서 `windows`를 지움 → 아홉 줄 모두 「불일치」·`measured`가 NaN.
    - `two_rows_in_a_second`: 한 초의 줄을 둘로 쪼갬(건수 합은 같게) → 건수 줄들은 「일치」, 평균·백분위 줄은 값 1의 「불일치」.
    - `second_with_no_passed_sample`: 한 초의 기록을 모두 500으로, 리포트 그 초는 `n: 0`·`mean_us` 없음 → 아홉 줄 모두 「일치」.
    - `few_upper_seconds_is_mismatch`: 초 12개 가운데 9개만 표본 100건 이상 → 평균 줄이 「불일치」이고 `note`가 `위쪽까지 판정한 초가 10개 미만`으로 끝남. 같은 로그를 `LatencyMode::LowerOnly`로 주면 「일치」.
    - `new_conn_second_upper_not_judged`: 한 초의 표본 하나를 새 연결로 표시하고 그 초의 리포트 `mean_us`를 +50,000 → 평균 줄 「일치」(그 초는 아래쪽만).
    - `off_zone_is_exec_failed`(R18): 기록 하나의 초 안 위치를 950ms로 → `CaseOutcome::ExecFailed`이고 사유가 `OFF_ZONE_REASON`.
    - `seconds_off_adds_no_rows`: `seconds = false`면 소제목 「초별」 줄이 0개.
    - `second_rows_have_no_absolute_time`: 정답 기록의 벽시계를 실제 크기(`1_700_000_000_000_000`µs 근처)로 둔 로그에서 `second_rows`의 결과를 글자로 바꿨을 때 `1700000000`이 들어 있지 않고 첫 원소의 `sec`이 0이다.
    - `second_latency_rows_use_seconds_unit`: 6–9번 줄의 단위가 `Unit::Seconds`, 1–5번 줄이 `Unit::Count`.
  - `report_test.rs`: `raw_json_carries_seconds`(`CaseResult.seconds`가 `Some`이면 `raw.json`의 그 시험에 `seconds` 배열이 있고 `None`이면 키가 없다) · `seconds_unit_not_in_count_diff`(초별 평균 줄만 「불일치」인 시험의 요약 표 「건수 차이」가 `0`이고 시험 칩은 「불일치」).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test seconds_test --test compare_test --test report_test` → 컴파일 실패.
- [ ] **Step 3: `seconds.rs`와 `Tolerances`의 새 함수를 구현한다.**
- [ ] **Step 4: `compare.rs`에 초별 줄·`second_rows`·`OFF_ZONE_REASON` 갈래를 구현하고, 구동부가 `CaseResult.seconds`를 `second_rows`로 채우게 한다**(돌리지 않은·실행 실패 시험은 `None`). 기존 `CaseSpec {`·`CaseResult {` 리터럴에 새 칸을 채운다.
- [ ] **Step 5: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 6: 되돌려 확인** — ① 초별 건수 비교를 `count` 대신 늘 같다고 보게 Edit → `second_shifted_record_is_mismatch` 실패 확인 → 되돌림 ② 백분위 아래 한계의 `+ 1.0`을 지움 → `second_p95_floor_is_within_lower` 실패 확인 → 되돌림.
- [ ] **Step 7: 커밋** — `feat(verify): 초별 값을 정답 서버 기록과 맞댄다 (verify-timeaxis A3)`

---

### Task 4: `spread` 시험과 표준편차 줄

**Files:**
- Modify: `crates/verify/src/cases.rs`, `crates/verify/src/compare.rs`, `crates/verify/src/tolerance.rs`, `crates/verify/src/driver.rs`
- Test: `crates/verify/tests/cases_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/driver_test.rs`

**Interfaces:**
- Consumes: Task 1 `stdev_us`, Task 2 `Behavior.avoid_edge`·`set_edge_margin_ms`, Task 3 `CaseSpec.seconds`·초별 줄·`Tolerances::with_edge_margin_ms`.
- Produces:
  - `CaseSpec`에 `pub stdev: bool`. `base(…)`는 `false`.
  - `pub fn spread_case(vus: u32, secs: u64) -> CaseSpec` — id `spread`, 제목 `초별 값·퍼진 지연`, 조건 글 `지연 5–44ms(1ms 간격), 20건 중 1건 500 · 응답은 초 가운데 구간에만 · VU {vus} · {secs}초`. 동작: `Behavior { avoid_edge: true, ..plain(ms(5 + r.seq % 40), if r.seq % 20 == 0 { 500 } else { 200 }) }`. run 설정 `closed_loop(vus, secs)`. `samples = &["passed", "failed", "all"]`(`errors`와 같다), `seconds = true`, `stdev = true`, `latency = LatencyMode::Judged`, `prep = Prep::None`.
  - `spread`는 구조 정의가 없는 시험이다(`structure: None`, 주소 `/t/spread`, `fixed`·`errors`와 같은 길). **이 task에서는 묶음에 넣지 않는다**(Task 6).
  - `Tolerances`에 `pub fn stdev_a_us(&self, case_id: &str) -> Option<(u64, u64)>` — (아래쪽, 위쪽) 허용 폭 µs. 이 task에서는 `Full`·`Short`가 `None`, `Uniform(a)`가 `Some((a, a))`.
  - `Bounds`에 `pub edge_margin_ms: Option<u32>`(`None` = 그 판의 기본값)·`pub only: Option<String>`(그 id의 시험만 돌린다, 묶음에 없는 id면 `run_suite_with`가 `Err`). `SuiteResult`에 `pub edge_margin_ms: u32`·`pub edge_margin_default: bool`.
  - `run_suite_with`가 정답 서버에 `set_edge_margin_ms(여유)`를, `Tolerances`에 `with_edge_margin_ms(여유)`를 건다(여유 = `bounds.edge_margin_ms` 또는 `default_edge_margin_ms(kind)`).

**표준편차 줄:** `spec.stdev`이면 본문까지 요약 통계 줄들(표본마다) 바로 뒤에 `{표본 접두}본문까지 표준편차` 한 줄. 정답 = 그 표본 기록의 `last_us`를 60,000,000으로 자른 뒤 `stdev_us`. Handicap 값 = 그 표본 리포트의 `summary.stats.stdev_us`. 단위 µs. `tol.stdev_a_us(spec.id)`가 `Some((l, u))`이면 아래 한계 `−l`·위 한계 `+u`, `None`이면 두 한계 없음 + 덧말 `판정하지 않음(이 판의 판정 대상이 아님)`(`pub const STDEV_NOT_JUDGED_NOTE`). 리포트에 `stdev_us`가 없으면 한계가 있든 없든 `measured = NaN`인 「불일치」다(`judge`는 두 한계가 없으면 「일치」를 내므로 값 없음은 따로 가른다). 정답 표본이 없으면 줄을 만들지 않는다(기존 통계 줄과 같은 규칙).

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `cases_test.rs`:
    - `spread_case_definition`: `spread_case(20, 20)`의 id·`seconds`·`stdev`·`samples`·`prep`·`structure.is_none()`, 동작이 순번 0 → 지연 5ms·500·`avoid_edge`, 순번 39 → 44ms·200, 순번 40 → 5ms·500, 순번 41 → 6ms·200.
    - `avoid_edge_only_on_one_shot_responses`: 두 판의 모든 시험과 `spread_case(20, 20)`에서, 그 시험의 스텝 이름마다(구조 정의가 없으면 빈 이름 하나) 순번 0–199의 동작 가운데 `avoid_edge`가 참인 것은 `body_spread`가 0이다(spec R2).
    - `existing_cases_do_not_avoid_edge`: 두 판의 모든 시험에서 같은 방법으로 본 동작에 `avoid_edge`가 참인 것이 없다(Task 6에서 `spread`를 뺀 나머지로 고친다).
  - `compare_test.rs`(시험 정의는 `spread_case(20, 20)`, 리포트는 `passed`·`failed`·`all` 셋 — Task 3의 도우미 로그를 표본마다 꼭 맞는 리포트로 만든다. 「꺼짐」 테스트만 그 정의에서 `stdev = false`):
    - `stdev_matches`: 리포트 `stdev_us`가 정답과 같으면 「일치」, 라벨 `통과한 요청 본문까지 표준편차`가 그 표본의 `본문까지 최대` 줄 다음에 있다.
    - `stdev_doubled_or_halved_is_mismatch`(R18): 지연을 10ms·30ms 반반으로 둔 로그(표준편차 10,000µs)에서 리포트 값 20,000과 5,000 모두 「불일치」(`uniform(2_000, …)`).
    - `stdev_missing_is_mismatch`: 리포트에 `stdev_us` 없음 → NaN 「불일치」.
    - `stdev_without_table_is_not_judged`: `Tolerances::for_os("macos", Suite::Full)`로는 두 한계가 `None`이고 `note`가 `STDEV_NOT_JUDGED_NOTE`, 판정은 「일치」.
    - `stdev_missing_without_table_is_mismatch`: 같은 허용 폭에서 리포트에 `stdev_us`가 없으면 NaN 「불일치」.
    - `stdev_off_adds_no_row`: `stdev = false`면 그 라벨의 줄이 없다.
  - `driver_test.rs`: `bounds_edge_margin_in_result` — 가짜 대상으로 짧은 판을 돌리는 기존 테스트 틀에서 `Bounds { edge_margin_ms: Some(180), ..Default::default() }`를 주면 `SuiteResult.edge_margin_ms == 180`·`edge_margin_default == false`, 안 주면 `default_edge_margin_ms(Suite::Short)`·`true`. 정답 서버에 실제로 걸리는지는 Task 6 Step 3이 실제 실행으로 본다. `bounds_only_filters_suite` — `Bounds { only: Some("errors".into()), .. }`면 결과의 시험이 `errors` 하나, `only: Some("nope".into())`면 `run_suite_with`가 `Err`.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test cases_test --test compare_test --test driver_test` → 컴파일 실패.
- [ ] **Step 3: `spread_case`(묶음에는 넣지 않는다)·`CaseSpec.stdev`·`stdev_a_us`·표준편차 줄을 구현한다.**
- [ ] **Step 4: `Bounds.edge_margin_ms`·`Bounds.only`·`SuiteResult`의 두 칸·구동부 배선을 구현한다.** 기존 `Bounds {`·`SuiteResult {` 리터럴에 새 칸을 채운다.
- [ ] **Step 5: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 6: 커밋** — `feat(verify): 시험 spread의 정의와 표준편차 줄 (verify-timeaxis A4)`

---

### Task 5: 보고서 글과 `--edge-margin-ms`

**Files:**
- Modify: `crates/verify/src/report.rs`, `crates/verify/src/main.rs`
- Test: `crates/verify/tests/report_test.rs`, `crates/verify/tests/cli_test.rs`

**Interfaces:**
- Consumes: Task 4의 `SuiteResult.edge_margin_ms`·`edge_margin_default`, `Bounds.edge_margin_ms`.
- Consumes: Task 3의 `Unit::Seconds`·`SECTION_SECONDS`, Task 4의 `Bounds.only`.
- Produces: `main.rs`의 `Args`에 `#[arg(long, hide = true, value_parser = clap::value_parser!(u32).range(1..=250))] edge_margin_ms: Option<u32>`와 `#[arg(long, hide = true)] only: Option<String>`. `run_suite_with(&target, kind, args.dump_requests, &Bounds { edge_margin_ms, only, ..Default::default() })`로 부른다. `--only`가 그 판에 없는 id면 대상에 붙기 전에 종료 코드 2. 붙기 방식 안내의 「최대 n개」는 `--only`가 있으면 1.
- Produces: `report.rs`의 `item_row`가, 소제목이 `SECTION_SECONDS`인 줄에 `note`가 있으면 라벨 칸 안 라벨 아래에 `<div class="note">{note}</div>`를 그린다(기존 `.note` 글자 모양, `margin`만 `2px 0 0`으로 — `td .note` 규칙 하나를 더한다). 다른 줄의 그림은 바뀌지 않는다.

**보고서 글 (정확한 문장):**

- 「측정 정의」에 `spread`가 판정까지 간 보고서에서만 더하는 항목 셋(기존 항목들 뒤, 이 순서):
  - `("초별 값", "초는 벽시계 초이다. 정답 쪽은 정답 서버가 응답을 내보낸 시각의 초, Handicap 쪽은 부하기가 그 응답을 기록한 시각의 초이다. 「한계를 넘은 초」 행은 초마다 두 쪽 값을 맞대어 한계를 넘은 초의 수를 적는다. 초마다의 값은 raw.json의 seconds에 있다.")`
  - `("경계 피하기", "초별 값을 보는 시험에서 정답 서버는 응답을 각 초의 시작에서 {m}ms 뒤부터 끝의 {m}ms 앞까지에만 내보낸다. 그 밖의 순간에 준비된 응답은 다음 초의 {m}ms 자리까지 붙잡는다. 붙잡은 시간은 정답 쪽 응답 시간에도 들어간다.")` — `{m}` = `SuiteResult.edge_margin_ms`. `edge_margin_default`가 거짓이면 끝에 ` 이 실행은 기본값이 아닌 여유를 썼다.`를 잇는다.
  - `("표준편차", "정답 쪽은 표본 값 그대로 낸 모집단 표준편차이다. Handicap은 응답 시간 분포(유효 숫자 3자리)에서 같은 식으로 낸다.")`
- 「결과 해석의 범위와 한계」에 `spread`가 판정까지 간 보고서에서만 더하는 문장 둘: `초 경계 앞뒤 {m}ms 안에 끝난 요청이 어느 초에 들어가는지는 이 검사가 보지 않는다.` · `시험 도중 PC의 시계가 조정되면 초별 항목이 어긋날 수 있다.`
- 「이 결과만으로 판단할 수 없는 것」(`grep -n '초별 창 값·유지 구간 기준·표준편차' crates/verify/src/report.rs`): `spread`가 판정까지 간 보고서에서는 `초별 창 값·유지 구간 기준·표준편차, 60초를 넘는 응답`을 `유지 구간 기준, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 스텝별 초별 값`으로 바꾼다. 판정까지 못 갔으면 지금 문장 그대로.
- 「확인된 것」: `spread`가 판정까지 가고 그 시험의 줄이 모두 「일치」인 보고서에서 기존 문장들 뒤에 `초마다의 요청 수·오류 수·상태 코드별 수·응답 시간 표본 수가 정답 서버 기록과 같았다.`를 더한다(전체 판·짧은 판 모두 — 건수 줄은 두 판에서 같은 규칙으로 판정한다).
- 「차이」 정의 문장은 그대로 둔다. 초별 줄과 표준편차 줄의 한계는 위 「초별 값」·「표준편차」 항목이 따로 말한다: 「초별 값」 끝에 ` 초마다의 한계는 아래쪽이 −(정답 값 × 0.1% + 평균 1µs·백분위 1ms), 위쪽이 정답 값 × 0.1% + 실측 여유이다. 표본이 100개 미만인 초와 새 연결 요청이 그 값에 닿을 수 있는 초는 아래쪽만 본다.`를, 「표준편차」 끝에 ` 한계는 양쪽 모두 실측 허용 폭이다.`(짧은 판은 ` 짧은 판은 값만 싣고 판정하지 않는다.`)를 잇는다.
- 「확인된 것」의 새 문장은 `CaseResult.seconds`가 `Some`인 시험이 있고 그 시험의 줄이 모두 「일치」일 때 넣는다(시험 id 글자로 찾지 않는다). 다른 새 글도 같은 조건(`seconds`가 `Some`인 시험이 있음)으로 켠다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `report_test.rs`: `spread_report_texts`(위 문장들이 `spread`가 「일치」로 든 결과의 HTML에 있고, 여유 100이 `100ms`로 들어가며, `초별 창 값·유지 구간 기준·표준편차`가 없다) · `spread_absent_keeps_old_texts`(`spread`가 없는 결과·`spread`가 실행 실패인 결과의 HTML에 새 문장 여섯이 없고 옛 「판단할 수 없는 것」 구절이 그대로 있다) · `non_default_margin_is_stated`(`edge_margin_default: false`·여유 180 → `180ms`와 `기본값이 아닌 여유`) · `spread_mismatch_has_no_confirmed_sentence`(`spread`에 「불일치」 줄이 하나 있으면 「확인된 것」의 새 문장이 없다) · `second_note_under_label`(소제목 「초별」 줄의 `note`가 그 줄 라벨 칸 안 `<div class="note">`로 나오고 HTML 이스케이프가 된다 — `note`에 `<b>`를 넣어 `&lt;b&gt;`를 단언) · `note_markup_only_in_seconds_section`(소제목이 없거나 「구조」인 줄은 `note`와 한계가 함께 있어도 `<div class="note">`가 없다 — 기존 그림 불변).
  - `cli_test.rs`: `edge_margin_flag_range` — `--edge-margin-ms 0`·`251`·`abc`는 종료 코드 2이고 대상에 붙기 전에 끝난다. `--help` 출력에 `edge-margin-ms`·`--only`가 없다. `only_flag_unknown_id` — `--controller http://127.0.0.1:<닫힌 포트> --only nope`(닫힌 포트는 `TcpListener`를 묶었다 놓은 포트)는 종료 코드 2이고 stderr에 `nope`가 있다. 대상 확인보다 먼저 걸러야 하므로, id 검사를 지우면 stderr에 `nope`가 없어 이 테스트가 실패하는지 되돌려 확인한다(Step 4 뒤).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test report_test --test cli_test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 5: 모양 확인** — 표본 보고서 테스트(`grep -n 'VERIFY_SAMPLE_OUT' crates/verify/tests/report_test.rs`)의 표본에 `spread` 시험(「다른 초」 10개짜리 `note`가 든 「불일치」 줄 하나 포함)을 더하고, `VERIFY_SAMPLE_OUT=<스크래치패드 폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 만든 `report.html`을 폭 718px 브라우저에서 열어 표의 `scrollWidth`가 `clientWidth`를 넘지 않는지 잰다. 잰 값을 보고에 적는다. 넘치면 멈춰 보고한다.
- [ ] **Step 6: 커밋** — `feat(verify): 초별 값·표준편차의 보고서 글과 --edge-margin-ms (verify-timeaxis A5)`

---

### Task 6: `spread`를 묶음에 넣고 실측으로 상수 정하기, 문서 (orchestrator가 직접 한다)

**Files:**
- Modify: `crates/verify/src/cases.rs`(묶음), `crates/verify/src/tolerance.rs`, `scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`, `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md`(§3.5 표를 실측으로 확정)
- Test: `crates/verify/tests/{cases_test,compare_test,driver_test}.rs`, `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: Task 1–5 전부.
- Produces: 전체 판에 `spread_case(20, 20)`(`structure_cases()` 다음, `piece_b_cases()` 앞 — `setup`과 `redirect` 사이), 짧은 판에 `spread_case(5, 3)`(`steps`와 `fanout_vu` 사이). 전체 판 18개, 짧은 판 6개. `tolerance.rs` 표의 `spread` 줄과 `default_edge_margin_ms`의 실측값.

이 task는 조용한 PC에서 릴리즈 빌드를 여러 번 돌려야 해서 subagent에 맡기지 않는다. 돌리기 전에 이 PC의 다른 세션이 CPU를 쓰는지 본다(`ps -Ao %cpu,comm -r`의 앞 10줄). **Step 1–7은 커밋하지 않은 워킹 트리에서 하고, Step 9에서 한 번에 커밋한다.**

- [ ] **Step 0: 넣기 전 길이** — `spread`를 묶음에 넣기 전에 `cargo nextest run -p handicap-controller --test measurement_truth_test`를 3번 돌려 `short_suite_matches_truth`의 걸린 시간을 적는다(이 슬라이스가 짧은 판에 더하는 시간의 기준 — 이 시점의 묶음은 master와 같다).
- [ ] **Step 1: 테스트를 먼저 고친다** (tdd-guard — `src`보다 먼저)
  - 묶음 목록 `["fixed", "errors", "timeout", "steps", "fanout_vu"]` → `[…, "steps", "spread", "fanout_vu"]`: `cases_test.rs:203`, `compare_test.rs:799`, `driver_test.rs:324`, `measurement_truth_test.rs:98`. 전체 판 목록(`cases_test.rs:199` 앞뒤, `compare_test.rs:793` 앞뒤)에 `"setup"` 다음 `"spread"`.
  - `compare_test.rs`의 `condition_texts` 안 전체 판 `want` 배열(`:907` 앞뒤)에 `("spread", "지연 5–44ms(1ms 간격), 20건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 20초")`를 `setup` 다음에.
  - 순번·개수: `compare_test.rs:930`의 `short[4].1` → `short[5].1`, 그 앞에 `short[4].1 == "지연 5–44ms(1ms 간격), 20건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 5 · 3초"`. `driver_test.rs:360`·`:662`의 `r.cases[4]` → `r.cases[5]`, `driver_test.rs:367`·`:1248`의 `run_posts` 4 → 5.
  - 줄번호는 이 plan을 쓴 시점(`00f051aa`)의 것이다. Task 2–5가 이 파일들을 고치므로 고치기 전에 `grep -rn '"fanout_vu"\|cases\[4\]\|short\[4\]\|run_posts.load' crates/verify/tests crates/controller/tests/measurement_truth_test.rs`로 다시 찾고, 나온 줄을 하나하나 읽어 위 넷(목록·순번·개수·조건 글)에 드는지 판단한다. 고친 뒤 `cargo nextest run -p handicap-verify`가 가리키는 나머지 실패(묶음 개수에 기대는 다른 단언)도 같은 종류면 고치고, 다른 종류면 멈춰 원인을 본다.
  - `measurement_truth_test.rs:114`의 표본 접두: `c.id == "errors"` → `matches!(c.id, "errors" | "spread")`. `spread`에 대한 단언을 더한다: 소제목 「초별」의 건수 줄 다섯이 모두 「일치」, `통과한 요청 본문까지 표준편차` 줄이 있고 `measured`가 유한, `c.seconds.is_some()`.
  - 같은 테스트에 되돌려 확인을 더한다(R18을 실제 기록으로): `spread`의 `log`를 복제해 `wall_sent_us`가 `Some`인 첫 기록의 `wall_sent_us`·`wall_after_us`에 1,000,000을 더하고 `compare_any(&spec, &log, &c.reports, &tol)`을 다시 부르면 `요청 수가 다른 초`가 「불일치」다.
  - `cases_test.rs`의 `existing_cases_do_not_avoid_edge`를 「`avoid_edge`가 참인 동작을 내는 시험은 `spread`뿐」으로 고친다.
  - `compare_test.rs`에 `timeaxis_constants_are_pinned`를 뼈대로 더한다(Step 6에서 값을 채운다). 이 시점의 단언: `default_edge_margin_ms(Suite::Full)`와 `(Suite::Short)`가 1 이상 250 이하.
- [ ] **Step 2: `spread`를 두 묶음에 넣는다** — `cases.rs`. `cargo nextest run -p handicap-verify`에서 `tables`가 `spread Min`으로 실패하는 것을 확인한다(허용 폭 표에 아직 값이 없다 — Step 6에서 채워 통과시킨다. `tables` 테스트는 고치지 않는다).
- [ ] **Step 3: 처음 돌려 보기** — `just verify-measurement --only spread --out <폴더> --dump-requests`. `spread`가 판정까지 가고 초별 건수 줄 다섯이 「일치」인지 본다. 이어서 `--edge-margin-ms 250`으로 한 번 더 돌려 `requests-spread.csv`의 `sent_ms`를 1000으로 나눈 나머지가 모두 250 이상 750 미만인지 센다(여유가 정답 서버에 실제로 걸리는지). 건수가 어긋나면 덮지 말고 멈춰 보고한다.
- [ ] **Step 4: 스크립트가 새 줄을 읽게 한다** — `scripts/measurement-tolerances.py`:
  - `SHORT_P50_CASES`에 `spread`를 더한다(짧은 판 p50 = 기존 짧은 판 규칙: 가장 큰 차이의 10배를 1,000µs 단위로 올림, 최소 1,000).
  - `{표본 접두}본문까지 표준편차` 줄: 가장 큰 양의 차이와 가장 큰 음의 차이를 따로 내고, 각각의 크기 × 3을 100µs 단위로 올림(최소 300). 전체 판만.
  - `seconds` 배열: 초마다 `handicap.mean_us − truth.mean_us`(µs)와 `handicap.p50_ms − truth.p50_us ÷ 1000`(ms, p95·p99도). **도구와 같은 초만 고른다**: 표본(`truth.n`) 100 이상이고, 평균은 `new_conn == 0`, 백분위는 `2 × new_conn × 1000 < n × (1000 − q)`(q = 500·950·990). 고른 초의 가장 큰 차이 × 3을 평균은 100µs 단위(최소 300), 백분위는 1ms 단위(최소 1)로 올림. 전체 판만. 고른 초의 수도 찍는다.
  - 아래쪽 한계(평균 `−(정답 × 0.001 + 1)`µs, 백분위 `−(정답 × 0.001 + 1)`ms)를 깬 초가 있으면 종료 코드 1.
  - 출력은 기존 표 아래 새 표 둘(「표준편차」·「초별」). 기존 표의 출력이 그대로인지: 고치기 전후에 `docs/measurement/2026-12-07-macos-fanout/raw.json`(없으면 `ls docs/measurement/`에서 가장 최근 전체 판 폴더)으로 돌린 출력을 `diff`로 맞댄다.
- [ ] **Step 5: 여유 `m` 실측 (spec R3)**
  - 전체 판: `just verify-measurement --only spread --edge-margin-ms <m> --out <폴더>`를 `m` = 100, 50, 20, 10, 5, 2, 1로 한 번씩(한 번에 30초 남짓). 한 실행이 「어긋났다」는 것은 초별 건수 줄 다섯 가운데 하나라도 「불일치」이거나 시험이 `응답을 초 가운데 구간에 내보내지 못함`으로 「실행 실패」한 것이다(여유가 작으면 쓰는 도중 초가 넘어가거나 잠들기가 늦어 구간을 벗어난다). 처음 어긋나는 `m`의 바로 위 값에서 4번 더 돌려 5번 모두 어긋나지 않는지 본다(어긋나면 한 단계 위에서 다시). 그 값 × 3을 10ms 단위로 올린 값이 전체 판의 여유다. `m` = 1에서도 어긋나지 않으면 1을 「어긋나지 않은 가장 작은 값」으로 쓴다(여유 10ms).
  - 짧은 판(디버그 빌드): `cargo build -p handicap-verify -p handicap-controller -p handicap-worker` 뒤 `./target/debug/handicap-verify --spawn ./target/debug/controller --worker-bin <워크트리 절대 경로>/target/debug/worker --suite short --only spread --edge-margin-ms <m> --out <폴더>`로 같은 순서.
  - 정한 값이 250을 넘으면 멈춰 사용자에게 보고한다. 여유별 결과 표(여유, 돌린 횟수, 어긋난 횟수, 어긋난 줄)를 문서에 싣는다.
- [ ] **Step 6: 허용 폭 실측 (spec R15)과 상수**
  - 정한 여유를 `default_edge_margin_ms`에 넣는다.
  - 전체 판 5번: `just verify-measurement --out <폴더n> --dump-requests`(묶음 전체 — 기존 시험과 함께 돌 때의 값이어야 한다). 짧은 판 10번: `cargo nextest run -p handicap-controller --test measurement_truth_test`는 결과 폴더를 남기지 않으므로 Step 5의 디버그 명령에서 `--only`와 `--edge-margin-ms`를 뺀 것으로 10번.
  - 스크립트로 정한다: 전체 판 `spread`의 본문까지·헤더까지 위쪽 여유(기존 규칙: × 3, 100µs 단위, 최소 300, 표본 셋이 한 칸을 같이 쓴다 — `errors`와 같다), 초별 위쪽 여유, 표준편차 양쪽 허용 폭. 짧은 판 `spread`의 p50 위쪽 여유(본문까지·헤더까지). 짧은 판은 표준편차와 초별 위쪽을 판정하지 않으므로 상수가 없다.
  - 실행 가운데 건수 줄이 한 번이라도 어긋나거나, 기존 17개 시험에 불일치가 나거나, 스크립트가 종료 코드 1이면 멈춰 보고한다(기존 시험의 불일치는 그 시험의 「깨어남 지연」과 함께).
  - 전체 판에서 위쪽까지 판정한 초가 10개 이상인지를 5번 모두에서 확인한다(평균·p50·p95·p99 각각). 못 미치면 시험 조건(VU 수·길이)을 고쳐야 하므로 멈춰 보고한다.
  - `tolerance.rs`에 값을 넣고 `timeaxis_constants_are_pinned`에 넣은 값 하나하나를 `assert_eq!`로 채운다. Task 4의 `stdev_without_table_is_not_judged`·`stdev_missing_without_table_is_mismatch`는 허용 폭을 `Tolerances::for_os("macos", Suite::Short)`로 바꾼다(짧은 판은 판정하지 않는다).
  - `cargo nextest run -p handicap-verify` 전부 PASS(`tables` 포함), `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --test measurement_truth_test` PASS.
- [ ] **Step 7: 상수를 넣은 뒤 확인**
  - 전체 판 1번(`just verify-measurement --out <폴더>`): 모든 항목 「일치」, 걸린 시간(초)을 적는다.
  - 짧은 판 테스트 3번: 걸린 시간을 Step 0과 맞대어 적는다.
  - 붙기 방식: 워크트리의 릴리즈 컨트롤러를 따로 띄워(`./target/release/controller --db <스크래치패드>/x.db --rest 127.0.0.1:<포트> --grpc 127.0.0.1:<포트> --worker-bin <절대 경로>`, 포트는 `lsof -nP -iTCP:<포트> -sTCP:LISTEN`의 출력이 빈 것을 읽은 뒤) `./target/release/handicap-verify --controller http://127.0.0.1:<포트> --suite full --only spread --out <폴더>`로 `spread`가 판정까지 가는지 본다. 끝나면 `pgrep -f "target/release/controller --db <스크래치패드>/x.db"`로 찾은 것만 끝낸다.
  - 보고서 모양: 전체 판 결과의 `report.html`을 폭 718px로 열어 `spread` 표의 `scrollWidth`가 `clientWidth`를 넘지 않는지, 덧말이 라벨 아래에 읽히게 놓였는지 잰다.
- [ ] **Step 8: 문서** — `docs/dev/measurement-verification.md`: 1절에 시험 수(18)·길이 갱신, 3절 끝에 소절 「초별 값·표준편차 시험(verify-timeaxis 조각 A)」(시험 조건, 맞대는 항목, 여유 `m` 실측 표와 명령, 허용 폭 표와 스크립트 출력, 위쪽을 판정하지 않는 초의 규칙, 짧은 판에서 판정하지 않는 것), 4절에 「초 경계에 걸린 요청」·「위쪽을 판정하지 않는 초」, 5절의 상수 목록에 새 함수 이름, 숨은 플래그 둘(`--edge-margin-ms`·`--only`)의 쓰임. `crates/verify/CLAUDE.md`에 한 줄씩: 경계 피하기는 한 번에 쓰는 응답에만·판정에 쓴 벽시계 읽기를 그대로 기록·여유는 실측으로만 / 묶음에 시험을 더하는 커밋은 허용 폭 표의 값과 함께(`tables`). spec §3.5 표의 `spread` 줄을 실측으로 확정한 조건으로 고치고 「상태」 줄에 조각 A 실측 반영을 적는다. 결과 보관: Step 7의 전체 판 결과 폴더를 `docs/measurement/2026-12-07-macos-timeaxis/`에(기존 보관 폴더와 같은 구성 — `ls docs/measurement/2026-12-07-macos-fanout/`로 확인).
- [ ] **Step 9: 커밋** — `feat(verify): spread를 전체 판·짧은 판에 — 경계 여유·허용 폭 실측값과 문서 (verify-timeaxis A6)`

---

## 마무리 (plan 밖 — `/finish-slice`)

- 최종 리뷰 `handicap-reviewer`, 보안 표면 grep(`finish-slice` §0), 라이브 = Task 6의 전체 판·붙기 방식 실행.
- roadmap §B에 적을 후보: 기존 시험 17개에 표준편차·초별 항목 더하기 · 스텝별 초별 값 · 초 경계에 걸린 요청의 초 배정. 조각 B(`steady`·`over60`)는 이 조각이 머지된 뒤 plan을 쓴다(spec §3.0).
