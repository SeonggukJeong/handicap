# 응답 시간 기준 — 조각 A1(뒤쪽) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 부하기가 요청마다 「헤더까지」·「본문까지」 두 응답 시간을 초별 창에 함께 기록해 보내고, 컨트롤러가 run의 기준(`latency_basis`)에 맞는 분포로 리포트·판정을 내며, 검증 도구가 두 기준을 정답 서버와 맞댄다.

**Architecture:** 엔진은 창마다 분포 넷(헤더 모든 요청·헤더 실패·본문 모든 요청·본문 실패)을 기록한다. 와이어의 지금 칸(헤더까지)은 뜻이 그대로이고 본문까지는 새 칸·새 표(`run_metrics_body`)에 간다. 컨트롤러는 분포를 읽는 두 자리(`windows_with_hdr`, 계단 감시)에서만 기준을 골라 아래 계산을 고치지 않는다. 「본문까지」를 못 재는 옛 부하기는 부하 전에(배정·등록) 막고, 받는 자리 검사가 뒷받침한다.

**Tech Stack:** Rust(엔진 `hdrhistogram`·tonic/prost·sqlx SQLite·axum), Python(응답기·`perf_ab.py`).

**Spec:** `docs/superpowers/specs/2026-11-30-body-timing-design.md` — 이 plan은 R1–R11, R13–R15, R23–R27을 만든다. R12(설정의 기본 기준)는 서버가 읽지 않는 값이라(C2: 없는 기준은 채우지 않는다) 화면과 함께 조각 A2로 옮겼다. R16–R22는 A2·B.

REVIEW-GATE: APPROVED

## Global Constraints

- 와이어·JSON 값: 기준은 `"header"` | `"body"`. 없음 = 헤더까지(C2). 서버는 없는 값을 채우지 않는다.
- 와이어의 지금 칸(`MetricWindow.hdr_histogram = 5`, `failed_hdr_histogram = 7`)과 `run_metrics`의 열·뜻은 바꾸지 않는다.
- 분포 범위는 모두 `Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)`(합칠 때 범위가 같아야 한다).
- 옛 run(기준 없음 + 본문까지 행 없음)의 리포트 JSON·저장 판정·CSV·XLSX·비교 내보내기는 변경 전과 같아야 한다(R26). Task 5가 변경 전 코드로 고정한 테스트를 뒤 task가 모두 녹색으로 지킨다.
- test-run trace 경로(`execute_step_traced*`, `trace.rs`)는 건드리지 않는다(R7). `measure_phases` 구간 값도 그대로(R6).
- 결함을 설명하는 주석을 달지 않는다(working-rules §7). 회귀 테스트는 되돌려 확인(고친 줄을 되돌려 RED → 원복 GREEN)을 하고 보고에 적는다.
- 줄번호는 이 문서의 숫자를 믿지 말고 각 task의 `grep -n` 명령으로 다시 확정한다.
- 커밋은 task마다 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. 커밋 뒤 `git log -1 --oneline`. 커밋 전 확인은 늘 `cargo build --workspace --tests`(게이트의 nextest가 테스트도 빌드한다).

## Review Focus

1. 본문이 0바이트인 응답(204, `Content-Length: 0`): 본문까지 ≥ 헤더까지이고 두 분포의 건수가 같아야 한다 → Task 1 테스트.
2. 본문 도중 끊김이 여러 번 난 창: 실패 분포 둘의 건수가 같아야 한다(통과 표본 = 모든 요청 − 실패가 두 기준에서 같은 건수) → Task 2 테스트.
3. 부하기 여러 대 가운데 한 대만 옛 버전인 풀 run: 부하 전에 실패하고 글에 그 부하기 이름이 들어가야 한다 → Task 8 테스트.
4. 실패시킨 뒤 늦게 도착한 옛 부하기의 마지막 묶음: 저장되지 않아야 한다 → Task 8 테스트.
5. 유지 구간 리포트(`?basis=steady`)와 실패 표본(`?sample=failed`)을 함께 고른 리포트: `latency_basis.steps`의 두 기준이 같은 구간·같은 표본·같은 건수여야 한다 → Task 10 테스트.

---

## 파일 구조

| 파일 | 일 |
|---|---|
| `crates/engine/src/latency_basis.rs` (새) | `LatencyBasis` enum과 `pick` |
| `crates/engine/src/executor.rs` | `ExecOutcome.total` |
| `crates/engine/src/aggregator.rs` | 창의 본문까지 분포 둘, `Aggregator::record` 서명 |
| `crates/engine/src/runner.rs`·`section.rs` | `RunPlan.latency_basis`, 기록 자리 배선 |
| `crates/engine/tests/support/mod.rs` (새) | 본문을 늦게 주는 시험 서버 |
| `crates/engine/tests/body_timing_exec.rs`·`body_timing.rs` (새) | 요청 하나·진입점 셋의 통합 테스트 |
| `crates/proto/proto/coordinator.proto` | `MetricWindow` 8·9, `Profile` 16, `Register` 7 |
| `crates/worker/src/lib.rs`·`crates/worker-core/src/client.rs` | 묶음 변환, `RunPlan` 기준 / 등록 칸 |
| `crates/controller/tests/old_run_bytes_test.rs` + `tests/testdata/old_run/` (새) | 옛 run 산출물 고정 |
| `crates/controller/src/latency_basis.rs` (새) | 컨트롤러 쪽 기준 타입, 리포트 블록, 두 기준 통계 |
| `crates/controller/src/store/runs.rs`·`api/runs.rs`·`grpc/profile.rs` | `Profile.latency_basis`, 검사, 와이어 매핑 |
| `crates/controller/src/store/mod.rs`·`metrics.rs`·`scenarios.rs` | 새 표, 넣기·읽기, 삭제 목록 |
| `crates/controller/src/grpc/coordinator.rs`·`stair_monitor.rs` | 옛 부하기 막기, 받는 자리 검사, 계단 감시 고르기 |
| `crates/controller/src/report.rs`·`api/runs.rs` | `latency_basis` 블록 |
| `.claude/skills/live-verify/responder.py`·`.claude/skills/perf-ab/perf_ab.py` | 큰 본문 인자 |
| `crates/verify/src/*` | 본문까지 행 |

---

### Task 1: 엔진 — 요청 결과에 「본문까지」 시간

**Files:**
- Create: `crates/engine/tests/support/mod.rs`, `crates/engine/tests/body_timing_exec.rs`
- Modify: `crates/engine/src/executor.rs` (`ExecOutcome`, 결과 리터럴 3곳 — `grep -n 'ExecOutcome {' crates/engine/src/executor.rs` → 296·357·375)

**Interfaces:**
- Produces: `ExecOutcome.total: Duration` — 보내기 시작(`started`)부터 본문을 다 받은 직후까지. 보내기 실패면 `latency`와 같은 값, 본문 읽기 실패면 실패한 시각까지.
- Produces(테스트 지원): `support::spawn_slow_body(head_delay: Duration, body_bytes: usize, body_spread: Duration) -> std::net::SocketAddr`, `support::spawn_cut_body(body_bytes: usize) -> std::net::SocketAddr`.

- [ ] **Step 1: 시험 서버를 쓴다** — `crates/engine/tests/support/mod.rs`. `tokio::net::TcpListener`(`127.0.0.1:0`) 위에 HTTP/1.1을 손으로 구현한다(연결 유지, 연결마다 태스크).
  - `spawn_slow_body`: 요청 머리를 `\r\n\r\n`까지 읽는다 → `head_delay` 기다림 → `HTTP/1.1 200 OK\r\nContent-Length: {body_bytes}\r\n\r\n`을 쓰고 flush → 본문을 4조각으로 나눠 쓰되 조각마다 `body_spread / 4`를 쉬고 쓴다(쉬는 시간의 합 = `body_spread`, `body_bytes == 0`이면 본문 없음) → 다음 요청을 기다린다.
  - `spawn_cut_body`: 머리와 `Content-Length: {body_bytes}`를 쓰고 본문의 절반만 쓰고 100ms를 쉰 뒤 소켓을 닫는다(끊긴 시각이 헤더 시각보다 뚜렷이 늦어야 「실패한 시각까지」를 단언할 수 있다 — `cut_body_reports_time_until_failure`는 `total >= latency + 80ms`).
  - 파일 머리에 `#![allow(dead_code)]`(테스트 파일마다 쓰는 함수가 다르다).

- [ ] **Step 2: 실패하는 테스트를 쓴다** — `crates/engine/tests/body_timing_exec.rs`. `mod support;`. 스텝·컨텍스트·클라이언트를 만드는 법은 `crates/engine/tests/assertions.rs`의 `execute_step` + `ctx` 헬퍼를 따른다.

```rust
#[tokio::test]
async fn total_includes_body_download() {   // 헤더 20ms, 본문 64 KiB를 300ms에 걸쳐
    let o = run_one(support::spawn_slow_body(ms(20), 64 * 1024, ms(300)).await).await;
    assert!(o.error.is_none());
    assert!(o.latency < ms(150), "헤더까지 {:?}", o.latency);
    assert!(o.total >= o.latency + ms(250), "본문까지 {:?} 헤더까지 {:?}", o.total, o.latency);
}
#[tokio::test]
async fn empty_body_total_not_less_than_latency() {
    let o = run_one(support::spawn_slow_body(ms(0), 0, ms(0)).await).await;
    assert!(o.error.is_none());
    assert!(o.total >= o.latency);
}
#[tokio::test]
async fn cut_body_reports_time_until_failure() {
    let o = run_one(support::spawn_cut_body(64 * 1024).await).await;
    assert_eq!(o.error_class, Some(ErrorClass::ReadBody));
    assert!(o.download.is_none());
    assert!(o.total >= o.latency + ms(80), "본문까지 {:?} 헤더까지 {:?}", o.total, o.latency);
}
#[tokio::test]
async fn send_failure_total_equals_latency() {   // 닫힌 포트
    let o = run_one(closed_port()).await;
    assert_eq!(o.status, 0);
    assert_eq!(o.total, o.latency);
}
```

- [ ] **Step 3: 실패를 확인한다** — `cargo test -p handicap-engine --test body_timing_exec` → 컴파일 오류 `no field total`.

- [ ] **Step 4: `ExecOutcome`에 `pub total: Duration`을 더하고 채운다** — 문서 주석: 「보내기 시작부터 본문을 다 받은 직후(또는 실패한 시각)까지. 헤더까지(`latency`)와 같은 시계 하나로 잰다.」 성공 경로는 `resp.bytes().await` 직후 `started.elapsed()`(추출·판정 전), 본문 읽기 실패는 그 `Err` 가지에서 `started.elapsed()`, 보내기 실패는 `latency`. `download`의 계산(`dl_start`)은 그대로 둔다.

- [ ] **Step 5: 통과를 확인한다** — `cargo test -p handicap-engine --test body_timing_exec` → 4 passed. `cargo build --workspace --tests` → 성공.

- [ ] **Step 6: 커밋** — `feat(engine): 요청 결과에 본문까지 시간(ExecOutcome.total)`

---

### Task 2: 엔진 — 창에 본문까지 분포 둘, 기준 타입

**Files:**
- Create: `crates/engine/src/latency_basis.rs`
- Modify: `crates/engine/src/lib.rs`(모듈·`pub use`), `crates/engine/src/aggregator.rs`, `crates/engine/src/runner.rs`(기록 자리 한 곳), `crates/worker/src/lib.rs`의 테스트(`StepWindow { … }` 리터럴 3곳과 `StepWindow::record` 호출 1곳 — `grep -n 'StepWindow {\|bad.record(' crates/worker/src/lib.rs`)
- Test: `crates/engine/src/aggregator.rs`·`latency_basis.rs`의 `#[cfg(test)]`

**Interfaces:**
- Produces:
  - `pub enum LatencyBasis { Header, Body }` — `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]`, 기본 `Header`. `pub fn pick(self, header_us: u64, body_us: u64) -> u64`.
  - `StepWindow`에 `pub body_histogram: Histogram<u64>`, `pub body_failed_histogram: Option<Histogram<u64>>`.
  - `StepWindow::record(&mut self, header_us: u64, body_us: u64, status: u16, is_error: bool)`.
  - `StepWindow::serialize_body_histogram(&self) -> Result<Vec<u8>>`, `serialize_body_failed_histogram(&self) -> Result<Vec<u8>>`(실패 없으면 빈 벡터 — `serialize_failed_histogram`과 같은 약속).
  - `Aggregator::with_basis(loop_cap: u32, basis: LatencyBasis) -> Self`(`Aggregator::new(cap)`은 `Header`로 그대로 남는다).
  - `Aggregator::record(&mut self, step_id: &str, header_us: u64, body_us: u64, status: u16, is_error: bool, loop_index: Option<u32>) -> u64` — 돌려주는 값은 그 Aggregator의 기준으로 고른 µs(`basis.pick(header_us, body_us)`, 자르기 전 값).

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`aggregator.rs` tests)

```rust
#[test]
fn window_records_both_bases_with_equal_counts() {
    let mut a = Aggregator::new(0);
    a.record("s", 10_000, 310_000, 200, false, None);
    a.record("s", 12_000, 12_500, 500, true, None);
    a.record("s", 11_000, 200_000, 0, true, None);
    a.record_not_sent("s", None);
    let w = a.drain_all().into_iter().next().unwrap();
    assert_eq!(w.count, 4);
    assert_eq!(w.histogram.len(), 3);
    assert_eq!(w.body_histogram.len(), 3);
    assert_eq!(w.failed_histogram.as_ref().unwrap().len(), 2);
    assert_eq!(w.body_failed_histogram.as_ref().unwrap().len(), 2);
    assert!(w.body_histogram.max() >= 309_000);
    assert!(w.histogram.max() < 13_000);
}
#[test]
fn body_failed_histogram_absent_without_failures() {
    let mut a = Aggregator::new(0);
    a.record("s", 10_000, 20_000, 200, false, None);
    let w = a.drain_all().into_iter().next().unwrap();
    assert!(w.body_failed_histogram.is_none());
    assert!(w.serialize_body_failed_histogram().unwrap().is_empty());
    assert!(!w.serialize_body_histogram().unwrap().is_empty());
}
#[test]
fn record_returns_value_of_the_basis() {
    let mut h = Aggregator::with_basis(0, LatencyBasis::Header);
    let mut b = Aggregator::with_basis(0, LatencyBasis::Body);
    assert_eq!(h.record("s", 10, 99, 200, false, None), 10);
    assert_eq!(b.record("s", 10, 99, 200, false, None), 99);
}
```
`drain_all`이 창이 아닌 다른 것을 돌려주면(`grep -n 'pub fn drain_all' -A6 crates/engine/src/aggregator.rs`) 창을 얻는 지금의 드레인 함수로 바꿔 쓴다. `latency_basis.rs` tests: `LatencyBasis::default() == Header`, `pick` 두 갈래.

- [ ] **Step 2: 실패를 확인한다** — `cargo test -p handicap-engine --lib aggregator` → 컴파일 오류.

- [ ] **Step 3: 구현한다** — 본문까지 실패 분포는 헤더 쪽과 같은 `get_or_insert_with`(그 창의 첫 실패 때). `Aggregator`는 `basis` 칸을 갖고 `Default`는 `Header`. 새 서명에 맞게 고칠 자리:
  - `crates/engine`: `grep -rn '\.record(' crates/engine --include='*.rs'`에서 `Aggregator`·`StepWindow`의 것(`CountKind` 기록과 `histogram.record`는 아님). 테스트 자리는 `body_us`에 `header_us`와 같은 값을 준다.
  - `runner.rs`의 기록 자리(`grep -n 'a.record(' crates/engine/src/runner.rs` → 821): `outcome.latency`와 `outcome.total`의 µs를 넘긴다(돌려주는 값은 Task 3에서 쓴다).
  - `crates/worker/src/lib.rs` 테스트: `StepWindow { … }` 리터럴에 새 칸 둘, `bad.record(2_000, 500, true)`는 `bad.record(2_000, 2_000, 500, true)`.

- [ ] **Step 4: 통과를 확인한다** — `cargo test -p handicap-engine`, `cargo test -p handicap-worker`, `cargo build --workspace --tests`.

- [ ] **Step 5: 커밋** — `feat(engine): 초별 창에 본문까지 분포, LatencyBasis`

---

### Task 3: 엔진 — run의 기준 배선(진입점 셋·조건 반복 나눔·준비 구간)

**Files:**
- Create: `crates/engine/tests/body_timing.rs`
- Modify: `crates/engine/src/runner.rs`(`RunPlan`, `Aggregator::new` 세 자리, 기록 자리, `PassSample` 넣는 자리), `crates/engine/src/section.rs`(`SectionStats`, `record_request`, 부르는 자리), `RunPlan {`을 쓰는 자리 전부

**Interfaces:**
- Consumes: Task 1 `ExecOutcome.total`, Task 2 `LatencyBasis`·`Aggregator::with_basis`·`record`의 반환값.
- Produces:
  - `RunPlan.latency_basis: LatencyBasis`(`measure_phases` 다음 칸).
  - `SectionStats::with_basis(basis: LatencyBasis) -> Self`, `SectionStats::record_request(&mut self, section: Section, step_id: &str, status: u16, header: Duration, total: Duration, is_error: bool)` — 그 통계의 기준 값을 기록한다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `crates/engine/tests/body_timing.rs`. `mod support;`. `Mode::{Closed, Curve, Open}` 헬퍼는 `crates/engine/tests/think_time.rs`(진입점 셋을 직접 탄다)와 `loop_split.rs`의 `run_mode`/`phase_stats`, `setup_steps.rs`(세 모드의 준비 구간)를 본뜬다. 서버는 `support::spawn_slow_body(ms(10), 32 * 1024, ms(200))`.

```rust
// 모드 셋 각각: 창마다 두 분포의 건수가 같고, 합친 본문까지 p50 − 합친 헤더까지 p50 >= 150_000µs, 요청 수 > 0
#[tokio::test] async fn closed_records_both_bases() { both_bases(Mode::Closed).await }
#[tokio::test] async fn curve_records_both_bases()  { both_bases(Mode::Curve).await }
#[tokio::test] async fn open_records_both_bases()   { both_bases(Mode::Open).await }

// 조건 반복 나눔(모드 셋): basis=Body면 "loop_final" 분포 최댓값 >= 200_000µs, Header면 < 150_000µs
#[tokio::test] async fn loop_split_follows_basis_closed() { loop_split(Mode::Closed).await }
#[tokio::test] async fn loop_split_follows_basis_curve()  { loop_split(Mode::Curve).await }
#[tokio::test] async fn loop_split_follows_basis_open()   { loop_split(Mode::Open).await }

// 준비 구간(모드 셋): basis=Body면 준비 스텝 분포 최댓값 >= 200_000µs, Header면 < 150_000µs
#[tokio::test] async fn setup_stats_follow_basis_closed() { setup(Mode::Closed).await }
#[tokio::test] async fn setup_stats_follow_basis_curve()  { setup(Mode::Curve).await }
#[tokio::test] async fn setup_stats_follow_basis_open()   { setup(Mode::Open).await }

// 본문 도중 끊김(support::spawn_cut_body): 창의 error_count == 실패 분포 둘의 건수, 두 기준의 건수가 같다
#[tokio::test] async fn cut_body_counts_match_in_both_bases() { … }
```

- [ ] **Step 2: 실패를 확인한다** — `cargo test -p handicap-engine --test body_timing` → 컴파일 오류(`latency_basis` 칸 없음).

- [ ] **Step 3: `RunPlan`에 칸을 더하고 쓰는 자리를 모두 고친다** — `grep -rn 'RunPlan {' crates | grep -v 'pub struct' | wc -l` → 73. 값을 만드는 리터럴 72곳에는 `latency_basis: LatencyBasis::Header,`. 한 곳은 리터럴이 아니라 풀어 받는 패턴이다(`grep -n 'let RunPlan {' crates/worker/src/lib.rs` → 1870 근처): 여기는 `latency_basis,`를 더하고 그 테스트가 다른 칸을 단언하는 방식대로 값을 단언한다. `cargo build --workspace --tests` → 성공.

- [ ] **Step 4: 배선한다**
  - 진입점 셋의 `Aggregator::new(plan.loop_breakdown_cap)`(`grep -n 'Aggregator::new' crates/engine/src/runner.rs` → 183·1349·2012)를 `Aggregator::with_basis(plan.loop_breakdown_cap, plan.latency_basis)`로.
  - 기록 자리: `a.record(…)`가 돌려준 값을 블록 밖 변수에 받아 `PassSample.latency_us`에 쓴다(지금의 `outcome.latency.as_micros()…` 대신).
  - 준비 구간: `SharedSectionStats::default()` 세 자리(`grep -n 'SharedSectionStats::default()' crates/engine/src/runner.rs` → 210·1371·2067)를 `Arc::new(Mutex::new(SectionStats::with_basis(plan.latency_basis)))`로, `record_request` 부르는 자리(`grep -n 'record_request' crates/engine/src/section.rs`)에 `outcome.latency, outcome.total`을 넘긴다. `section.rs` 테스트의 호출은 `total`에 `header`와 같은 값을 준다.
  - `execute_steps`의 서명은 바꾸지 않는다(기준은 `Aggregator`와 `SectionStats`가 든다).

- [ ] **Step 5: 통과를 확인한다** — `cargo test -p handicap-engine` 전부. 되돌려 확인(모드마다): `Aggregator::with_basis`를 `new`로 되돌리면 그 모드의 `loop_split_follows_basis_*`가 RED, `SectionStats::with_basis`를 `default()`로 되돌리면 그 모드의 `setup_stats_follow_basis_*`가 RED.

- [ ] **Step 6: 커밋** — `feat(engine): run의 응답 시간 기준 배선(조건 반복 나눔·준비 구간)`

---

### Task 4: 와이어 칸 + 워커

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`, `crates/worker/src/lib.rs`(`flush_to_batch`, `to_run_plan`), `crates/worker-core/src/client.rs`(`Register`를 만드는 자리 — `grep -n 'Register {' crates/worker-core/src/client.rs` → 224), 그리고 `pb::MetricWindow`·`pb::Profile`·`pb::Register`를 통째로 적은 리터럴 전부(컨트롤러·워커·테스트)
- Test: `crates/worker/src/lib.rs`·`crates/worker-core/src/client.rs`의 `#[cfg(test)]`

**Interfaces:**
- Produces(와이어):
  - `MetricWindow`: `optional bytes body_hdr_histogram = 8;`(없음 = 옛 부하기), `optional bytes body_failed_hdr_histogram = 9;`(없음 = 옛 부하기, 빈 값 = 실패 없음).
  - `Profile`: `uint32 latency_basis = 16;`(0 = 헤더까지, 1 = 본문까지).
  - `Register`: `bool records_body = 7;`(옛 부하기 = false).
- Consumes: Task 2의 `serialize_body_*`, Task 3의 `RunPlan.latency_basis`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```rust
// crates/worker/src/lib.rs tests — flush_to_batch의 기존 테스트 옆
#[test]
fn batch_carries_body_histograms() {   // 창 하나: 성공 1건(헤더 10ms, 본문 300ms)
    let batch = flush_to_batch(flush_with_one_window(10_000, 300_000, false), "R", "W").unwrap();
    let w = &batch.windows[0];
    assert!(!w.body_hdr_histogram.as_ref().unwrap().is_empty());
    assert_eq!(w.body_failed_hdr_histogram.as_deref(), Some(&[][..]));
}
#[test]
fn plan_takes_basis_from_profile() {   // to_run_plan (`grep -n 'fn to_run_plan' crates/worker/src/lib.rs`)
    assert_eq!(plan_of(1).latency_basis, LatencyBasis::Body);
    assert_eq!(plan_of(0).latency_basis, LatencyBasis::Header);
    assert_eq!(plan_of(7).latency_basis, LatencyBasis::Header);   // 모르는 값
}
// crates/worker-core/src/client.rs tests
#[test]
fn register_says_it_records_body() { assert!(register_message(/* 기존 인자 */).records_body); }
```
`Register`를 만드는 코드가 함수로 떨어져 있지 않으면 이 task에서 `fn register_message(…) -> pb::Register`로 뽑는다(동작 변화 없음).

- [ ] **Step 2: proto에 칸 넷을 더한다.** `cargo build -p handicap-proto` → 성공. 이어서 `cargo build --workspace --tests` → 통째로 적은 리터럴에서 `missing field` 오류가 난다 — 그 오류 목록이 고칠 자리의 전수다.

- [ ] **Step 3: 리터럴을 고친다** — `pb::MetricWindow { … }`에는 `body_hdr_histogram: None, body_failed_hdr_histogram: None`, `pb::Profile { … }`에는 `latency_basis: 0`, `pb::Register { … }`에는 `records_body: false`(뜻 있는 배선은 Task 6–9). `..Default::default()`를 쓰는 리터럴은 손대지 않는다. 와이어 바이트를 고정한 기존 테스트(`grep -rn 'hand_built_batch_bytes_pin_field_numbers' crates`)가 그대로 통과해야 한다.

- [ ] **Step 4: 워커를 구현한다** — `flush_to_batch`: 분포 넷 가운데 하나라도 직렬화에 실패하면 그 창을 통째로 뺀다(지금의 `filter_map`·`?`와 같은 모양). `to_run_plan`에 기준을 넣는다. `Register`에 `records_body: true`.

- [ ] **Step 5: 통과를 확인한다** — `cargo test -p handicap-worker -p handicap-worker-core`, `cargo build --workspace --tests`.

- [ ] **Step 6: 커밋** — `feat(proto,worker): 본문까지 분포 칸, 기준 칸, 등록 때 능력 알림`

---

### Task 5: 컨트롤러 — 옛 run 산출물 고정(컨트롤러를 고치기 전에)

컨트롤러 코드를 고치는 첫 task(Task 6)보다 먼저, **지금 코드가 내는 값**을 파일로 고정한다. 뒤에 만들면 이미 바뀐 코드의 출력을 고정하게 되어 아무것도 지키지 못한다.

**Files:**
- Create: `crates/controller/tests/old_run_bytes_test.rs`, `crates/controller/tests/testdata/old_run/`(고정 파일들)

**Interfaces:**
- Produces: 옛 run 고정 자료와 그 산출물의 고정 파일.
  - run 행은 `runs::insert`를 쓰지 않고 SQL로 직접 넣는다 — `runs::insert`는 부를 때마다 새 id와 지금 시각을 만들어(`grep -n 'Ulid::new\|now_ms' crates/controller/src/store/runs.rs`) 리포트 바이트가 실행마다 달라진다. id·`created_at`·`started_at`·`ended_at`은 상수, `status_rule`·`latency_rule`은 지금 값(`STATUS_RULE_CURRENT`·`LATENCY_RULE_CURRENT`).
  - `profile_json`: `latency_basis` 없음. run 둘 — `steady`가 있는 것과 없는 것. 둘 다 `criteria`에 run 전체 응답 시간 한계와 스텝별 한계를 넣는다(없으면 판정이 `null`이라 고정할 것이 없다).
  - `run_metrics`만 넣는다(`metrics::insert_batch`): 실패 분포가 있는 창과 없는 창, 스텝 둘.
  - `steady` run의 창은 상승 + 버림 초를 넘겨 넣고, 테스트가 그 run의 리포트 `basis.state == "measured"`와 창 범위를 단언한다 — 유지 구간에 닿지 못하면 `?basis=steady` 고정이 전체 구간 고정과 같은 것이 된다.

- [ ] **Step 1: 테스트를 쓴다** — 앱을 띄우는 법은 `crates/controller/tests/export_routes_test.rs`를 따른다. 고정 자료의 시각·id·분포는 상수로 둔다(실행마다 같은 바이트). 다음 응답을 고정 파일과 맞댄다:
  - `GET /api/runs/{id}/report`(steady 없는 run), `?basis=steady`·`?basis=whole`·`?sample=passed|failed|all`(steady 있는 run) — JSON 글자 그대로.
  - 저장 판정 — 완료 때 저장되는 값의 원천인 `handicap_controller::api::runs::build_report_for_run(&db, id, None, None)`의 `verdict`를 JSON 글자로(`grep -n 'build_report_for_run' crates/controller/src/grpc/coordinator.rs` — `persist_verdict`가 이 값을 쓴다). 미리 넣어 둔 `verdict_json`을 되읽는 것은 아무것도 확인하지 못하므로 하지 않는다.
  - `report.csv`·`report-insights.csv` — 바이트 그대로.
  - `report.xlsx` — 바이트가 실행마다 같으면 바이트로, 다르면(만든 시각 등) `calamine`으로 읽은 시트 이름·칸 값 전체로. 어느 쪽인지 이 step에서 두 번 만들어 확인하고 보고에 적는다.
  - 비교 내보내기(CSV·XLSX, 두 옛 run) — 같은 방식.
  - 환경 변수 `UPDATE_OLD_RUN_FIXTURES=1`이면 고정 파일을 다시 쓴다(이 task에서만 쓴다).

- [ ] **Step 2: 고정 파일을 만든다** — `UPDATE_OLD_RUN_FIXTURES=1 cargo test -p handicap-controller --test old_run_bytes_test`. 이어 변수 없이 다시 돌려 통과를 확인한다(두 번).

- [ ] **Step 3: 되돌려 확인** — `crates/controller/src/report.rs`에서 리포트 JSON의 아무 칸 이름 하나를 임시로 바꿔 테스트가 RED인지 보고 원복한다.

- [ ] **Step 4: 커밋** — `test(controller): 옛 run의 리포트·판정·내보내기 고정`

---

### Task 6: 컨트롤러 — `Profile.latency_basis`와 검사, 와이어 매핑

**Files:**
- Create: `crates/controller/src/latency_basis.rs`
- Modify: `crates/controller/src/lib.rs`(모듈), `crates/controller/src/store/runs.rs`(`Profile`), `crates/controller/src/api/runs.rs`(`validate_run_config`), `crates/controller/src/grpc/profile.rs`, `Profile {` 리터럴 전부
- Test: `crates/controller/tests/latency_basis_api_test.rs`(새), `grpc/profile.rs`의 tests, `latency_basis.rs`의 tests

**Interfaces:**
- Produces:
  - `Profile.latency_basis: Option<String>` — `#[serde(default, skip_serializing_if = "Option::is_none")]`.
  - `crate::latency_basis::LatencyBasis { Header, Body }`(`Serialize`는 `"header"`/`"body"`).
    - `LatencyBasis::parse(s: &str) -> Option<LatencyBasis>`
    - `LatencyBasis::of(profile: &Profile) -> LatencyBasis`(없음·`"header"` → `Header`, `"body"` → `Body`)
    - `LatencyBasis::from_wire(v: u32) -> LatencyBasis`(1 → `Body`, 그 밖 `Header`), `LatencyBasis::to_wire(self) -> u32`
  - 와이어: `Body` → `pb::Profile.latency_basis = 1`, 그 밖 0.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `latency_basis_api_test.rs`(`crates/controller/tests/presets_api_test.rs`의 앱 띄우기 헬퍼를 본뜬다)

```rust
// POST /api/runs  profile.latency_basis = "body" → 201, GET /api/runs/{id}의 profile.latency_basis == "body"
// "header" → 201, 그대로 저장
// 없음 → 201, 저장된 profile에 latency_basis 키가 없다(채우지 않는다)
// "ttfb" → 400(422 아님), 응답 글에 "latency_basis"가 들어 있다
// 프리셋 저장·스케줄 저장도 "ttfb" → 400
```
`grpc/profile.rs` tests: `Some("body")` → `pb.latency_basis == 1`, `None` → 0. `latency_basis.rs` tests: `parse`·`from_wire`·`to_wire` 왕복.

- [ ] **Step 2: 실패를 확인한다** — 컴파일 오류.

- [ ] **Step 3: 구현한다** — `validate_run_config`에서 `Some(s)`인데 `parse(s)`가 `None`이면 400(글: `latency_basis must be "header" or "body"`). `validate_run_config`는 run 생성·프리셋(`api/presets.rs`)·스케줄(`api/schedules.rs`)이 함께 쓴다(`grep -rn 'validate_run_config' crates/controller/src`). `Profile {` 리터럴(`grep -rn 'steady: None' crates/controller | wc -l` → 30이 기준 수)에 `latency_basis: None`.

- [ ] **Step 4: 통과를 확인한다** — `cargo test -p handicap-controller --test latency_basis_api_test`, `cargo test -p handicap-controller grpc::profile`, `--test old_run_bytes_test`.

- [ ] **Step 5: 커밋** — `feat(controller): run 설정에 응답 시간 기준(latency_basis), 검사, 와이어 매핑`

---

### Task 7: 컨트롤러 — 새 표, 넣기, 기준에 맞춰 읽기, 삭제 목록

**Files:**
- Modify: `crates/controller/src/store/mod.rs`(마이그레이션 — `/new-migration run_metrics_body`로 번호·멱등 꼴을 받는다), `crates/controller/src/store/metrics.rs`(기존 테스트의 `windows_with_hdr` 호출 포함 — `grep -n 'windows_with_hdr' crates/controller/src/store/metrics.rs`), `crates/controller/src/store/scenarios.rs`(삭제 목록 — `grep -n 'DELETE FROM' crates/controller/src/store/scenarios.rs`), `crates/controller/src/grpc/coordinator.rs`(`ingest_metrics`의 행 만들기), `crates/controller/src/api/runs.rs`(`windows_with_hdr` 부르는 자리)
- Test: `crates/controller/src/store/metrics.rs` tests, 시나리오 삭제의 기존 테스트 파일(`grep -rln 'delete_scenario\|force' crates/controller/tests | head`)

**Interfaces:**
- Consumes: Task 4 와이어 칸, Task 6 `LatencyBasis`.
- Produces:
  - 표 `run_metrics_body(run_id TEXT NOT NULL REFERENCES runs(id), ts_second INTEGER NOT NULL, step_id TEXT NOT NULL, worker_id TEXT NOT NULL DEFAULT '', hdr_histogram BLOB NOT NULL, failed_hdr_histogram BLOB, PRIMARY KEY(run_id, ts_second, step_id, worker_id))`.
  - `pub struct BodyMetricRow { pub run_id: String, pub ts_second: i64, pub step_id: String, pub worker_id: String, pub hdr_histogram: Vec<u8>, pub failed_hdr_histogram: Option<Vec<u8>> }`.
  - `pub async fn insert_batch_with_body(db: &Db, rows: &[MetricRow], body_rows: &[BodyMetricRow]) -> sqlx::Result<()>` — 두 표를 한 트랜잭션으로 넣는다(둘 다 `ON CONFLICT … DO NOTHING`). `insert_batch(db, rows)`는 서명 그대로 남아 `insert_batch_with_body(db, rows, &[])`를 부른다(기존 호출은 손대지 않는다). 운영 코드의 호출 한 곳(`ingest_metrics`)만 새 함수로 바꾼다.
  - `pub async fn windows_with_hdr(db: &Db, run_id: &str, basis: LatencyBasis) -> sqlx::Result<Vec<WindowWithHdr>>` — `Header`면 지금 SQL 그대로. `Body`면 `run_metrics m LEFT JOIN run_metrics_body b`(네 열쇠)로 `count`·`error_count`·`status_counts`는 `m`, 분포 둘은 `b`에서 읽는다. `b`가 없는 행은 `hdr_histogram`을 빈 벡터, `failed_hdr_histogram`을 `Some(vec![])`로 주고(그 행이 「옛 워커 행」으로 읽혀 run 전체의 기본 표본을 바꾸지 않게) `warn!`을 호출당 한 번 남긴다(spec R11 마지막 겹).
  - `pub enum BodyCoverage { None, Partial, Full }`, `pub async fn body_coverage(db: &Db, run_id: &str) -> sqlx::Result<BodyCoverage>` — `run_metrics` 행 수와 `run_metrics_body` 행 수 비교(`run_metrics_body`가 0행이면 `None`, 두 수가 같으면 `Full`, 그 밖 `Partial`).

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`metrics.rs` tests)

```rust
// run_metrics 2행 + body 2행(다른 값의 분포):
//   windows_with_hdr(.., Header) → hdr_histogram이 run_metrics의 바이트와 같다
//   windows_with_hdr(.., Body)   → hdr_histogram·failed_hdr_histogram이 run_metrics_body의 바이트, count·status_counts는 run_metrics의 것
// run_metrics 2행 + body 1행: body_coverage == Partial, Body로 읽으면 빠진 행은 hdr_histogram.is_empty() && failed == Some(vec![])
// 2 + 0: None / 0 + 0: None / 2 + 2: Full
// 같은 열쇠의 body 행 두 번 → 1행(멱등)
// 한 트랜잭션: run_metrics 행은 있는 run을, body 행만 없는 run_id를 가리키게 한 묶음(BodyMetricRow는 자기 run_id를 가진다)
//   → Err, 그리고 run_metrics에도 0행. 되돌려 확인: 두 표를 따로 넣게 되돌리면 run_metrics에 행이 남아 RED.
```
삭제 테스트: run과 `run_metrics_body` 행이 있는 시나리오를 지우면 성공하고 `SELECT COUNT(*) FROM run_metrics_body` → 0. 되돌려 확인: 삭제 목록에서 새 표를 빼면 외래 키 오류로 RED.

- [ ] **Step 2: 실패를 확인한다.**

- [ ] **Step 3: 구현한다** — `ingest_metrics`: 창에 `body_hdr_histogram`이 `Some`이면 `BodyMetricRow`를 만들어(실패 칸은 `body_failed_hdr_histogram` 그대로) 함께 넣는다. `build_reports_for_run`은 `LatencyBasis::of(&row.profile)`를 넘긴다.

- [ ] **Step 4: 통과를 확인한다** — `cargo test -p handicap-controller store::`, 삭제 테스트, `--test report_test`, `--test old_run_bytes_test`.

- [ ] **Step 5: 커밋** — `feat(controller): 본문까지 분포 표(run_metrics_body), 기준에 맞춰 읽기`

---

### Task 8: 컨트롤러 — 옛 부하기 막기(부하 전 + 받는 자리)

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs`(`PoolEntry`, 유휴 등록, 스트림 처리기의 등록 자리, `ingest_metrics`), `crates/controller/src/api/runs.rs`(풀 배정의 두 가지 — `grep -n 'release_pool_reservation' crates/controller/src/api/runs.rs`)
- Test: `crates/controller/src/grpc/coordinator.rs` tests, `crates/controller/tests/old_worker_body_basis_test.rs`(새 — `pool_api_test.rs`의 헬퍼를 본뜬다)

**Interfaces:**
- Consumes: Task 4 `Register.records_body`, Task 6 `LatencyBasis::{of, from_wire}`.
- Produces:
  - `pub fn old_worker_message(worker_ids: &[String]) -> String` — `부하기 {ids}이(가) 옛 버전이라 『본문 다 받을 때까지』를 잴 수 없습니다 — 그 부하기를 새 버전으로 올리거나 응답 시간 기준을 『헤더까지』로 실행하세요`(`{ids}` = `", "`로 이은 `worker_id`).
  - `PoolEntry.records_body: bool`, `CoordinatorState::pool_workers_without_body(&self, ids: &[String]) -> Vec<String>`(예약한 id 가운데 `records_body == false`인 것).
  - `CoordinatorState::reject_old_worker(&self, run_id: &str, worker_id: &str, records_body: bool) -> bool` — run의 기준이 `Body`이고 `records_body == false`면 그 run을 실패시키고(글 = `old_worker_message(&[worker_id])`) `true`. 그 밖(run 없음 포함)은 아무것도 하지 않고 `false`.
  - `register`와 `pool_register_idle`의 서명은 바꾸지 않는다(각각 호출이 60곳이 넘는다 — `grep -rn '\.register(&' crates/controller | wc -l`, `grep -rn 'pool_register_idle(' crates/controller | wc -l`). 풀은 `pool_register_idle_with(…기존 인자…, records_body: bool)`를 더하고 기존 함수는 `records_body = true`로 이것을 부르는 얇은 함수가 된다(기존 테스트의 부하기는 지금 버전). 운영 코드의 호출 한 곳(스트림 처리기)만 `Register.records_body`를 넘긴다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**

```rust
// (a) 풀: records_body=false 1대 + true 1대가 유휴. body run 생성 → 응답 400, 글 == old_worker_message(&["<옛 id>"]).
//     그 시나리오의 run 목록에 failed run 하나(message 같은 글), 어느 부하기에도 RunAssignment가 가지 않았고 예약이 풀렸다(둘 다 다시 유휴).
// (a2) 같은 구성, ?force 가지(용량 검사를 건너뛰는 옛 가지)도 같은 결과.
// (b) 같은 구성에서 header run은 정상 배정된다.
// (c) run마다 띄우는 모드: body run에 reject_old_worker(run, "w", false) → true, run failed + 같은 글. header run이면 false이고 run은 그대로.
//     스트림 처리기 테스트(기존 `WorkerPayload::Register(pb::Register { … })`를 보내는 테스트를 본뜬다): records_body=false로 등록하면 그 부하기는 AbortRun을 받고 RunAssignment는 받지 않는다.
// (d) 받는 자리: 돌고 있는 body run에 body_hdr_histogram이 None인 창이 든 묶음 → run_metrics 0행, run failed + 같은 글(그 묶음의 worker_id), 계단 감시에 전달되지 않는다.
// (e) 늦은 묶음: (d) 뒤 같은 부하기가 또 묶음을 보낸다(run은 이미 메모리 표에 없다) → run_metrics 여전히 0행.
// (f) header run에 body 칸 없는 묶음 → 정상 저장(run_metrics 1행, run_metrics_body 0행).
// (g) body run에 body 칸이 있는 묶음 → 두 표에 1행씩.
```
되돌려 확인: (e)는 「run이 표에 없을 때 DB에서 기준 읽기」를 빼면 RED여야 한다.

- [ ] **Step 2: 실패를 확인한다.**

- [ ] **Step 3: 구현한다**
  - **풀 배정**: 유휴 등록 때 `records_body`를 `PoolEntry`에 둔다. `api/runs.rs` `spawn_run`의 풀 가지 둘(용량을 보는 가지 = `reserve_idle_pool_capacity`의 `Reserved`, `?force` 가지 = `reserve_idle_pool`) 각각에서, unique 데이터셋 검사 바로 뒤·`enqueue` 앞에 run의 기준이 `Body`이고 `pool_workers_without_body(&reserved_ids)`가 비어 있지 않으면 — unique 데이터셋 검사와 같은 경로(`release_pool_reservation` + `fail_run_start(…, ApiError::BadRequest(msg), StartFailedAt::BeforeEnqueue)`, `grep -n 'StartFailedAt::BeforeEnqueue' crates/controller/src/api/runs.rs`)로 끝낸다. `fail_pool_assignment`는 글이 고정이라 쓰지 않는다.
  - **run마다 띄우는 모드**: 스트림 처리기가 `register`를 부르기 직전(`grep -n '\.register(&' crates/controller/src/grpc/coordinator.rs`에서 테스트가 아닌 한 곳)에 `reject_old_worker(run_id, worker_id, reg.records_body)`를 부른다. `true`면 `register`를 부르지 않고 `NoRun`·`Aborted`와 같은 방식으로 그 부하기에 `AbortRun`을 보낸다. `reject_old_worker`는 run의 기준을 `LatencyBasis::from_wire(rw.base.profile.latency_basis)`로 읽고, 잠금을 푼 뒤 `fail_run_hung`과 같은 정리 경로로 실패시킨다.
  - **받는 자리**: `ingest_metrics` 머리에서 「묶음에 `body_hdr_histogram`이 `None`인 창이 있는가」를 먼저 본다. 없으면 지금 흐름 그대로(추가 조회 0). 있으면 기준을 구한다 — run이 메모리 표에 있으면 거기서, 없으면 `runs::get`의 `profile`에서. `Body`면 아무것도 저장하지 않고(준비 구간 통계 등 그 묶음의 다른 것도) `None`을 돌려주며, run이 아직 표에 있으면 잠금을 푼 뒤 실패시킨다.

- [ ] **Step 4: 통과를 확인한다** — 새 테스트 + `cargo test -p handicap-controller grpc::coordinator`, `--test pool_e2e`, `--test pool_api_test`, `--test old_run_bytes_test`.

- [ ] **Step 5: 커밋** — `feat(controller): 본문까지 run에 옛 버전 부하기가 끼면 부하 전에 실패`

---

### Task 9: 컨트롤러 — 계단 감시가 기준의 분포를 읽는다

**Files:**
- Modify: `crates/controller/src/stair_monitor.rs`(와이어 창을 푸는 자리 — `grep -n 'window_hist_per_window' crates/controller/src/stair_monitor.rs`), 감시를 만드는 운영 코드 한 곳(`enqueue` 안 — `grep -n 'StairMonitor::new' crates/controller/src/grpc/coordinator.rs`의 첫 줄; 테스트의 호출은 손대지 않는다)
- Test: `crates/controller/src/stair_monitor.rs` tests

**Interfaces:**
- Consumes: Task 6 `LatencyBasis`, Task 4 와이어 칸. Task 8 덕에 `Body` run의 창에는 늘 `body_hdr_histogram`이 있다.
- Produces: `StairMonitor::with_basis(self, basis: LatencyBasis) -> Self`(기본 `Header` — `new`의 서명과 42개 호출 자리는 그대로). `Body`면 `window_hist_per_window(body_hdr_histogram, body_failed_hdr_histogram)`, `Header`면 지금 그대로.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — 기존 계단 감시 테스트의 창 만들기 헬퍼를 본떠, 헤더까지 10ms·본문까지 800ms인 창들을 넣는다. `StairConfig.p99_cap_ms = 500`에서:

```rust
// .with_basis(Body)   → 그 계단이 「p99 한계 넘음」으로 판정된다
// 기본(Header)        → 넘지 않는다
```
- [ ] **Step 2: 실패 확인 → Step 3: 구현(감시를 만드는 운영 자리에서 `.with_basis(LatencyBasis::from_wire(profile.latency_basis))`) → Step 4: `cargo test -p handicap-controller stair_monitor` 통과.** 되돌려 확인: 고르는 줄을 `hdr_histogram`으로 되돌리면 첫 단언이 RED.
- [ ] **Step 5: 커밋** — `feat(controller): 계단 감시가 run의 응답 시간 기준을 따른다`

---

### Task 10: 컨트롤러 — 리포트의 `latency_basis` 블록과 판정

**Files:**
- Modify: `crates/controller/src/latency_basis.rs`(블록 타입·두 기준 통계), `crates/controller/src/report.rs`(`ReportJson`에 선택 칸), `crates/controller/src/api/runs.rs`(`build_reports_for_run`)
- Test: `crates/controller/tests/latency_basis_report_test.rs`(새)

**Interfaces:**
- Consumes: Task 7 `windows_with_hdr(.., basis)`·`body_coverage`, `crate::latency_stats::LatencyStats`, `crate::sample::{SplitHist, Sample, decode_row}`, `crate::steady`의 창.
- Produces(리포트 JSON, `ReportJson.latency_basis: Option<LatencyBasisBlock>` — `skip_serializing_if = "Option::is_none"`):

```json
"latency_basis": {
  "selected": "body",
  "steps": [
    { "step_id": "…",
      "header": { "count": 1200, "min_us": 0, "mean_us": 0, "max_us": 0, "stdev_us": 0, "p50_us": 0, "p90_us": 0, "p95_us": 0, "p99_us": 0, "capped": false },
      "body":   { "count": 1200, "…": 0 } }
  ]
}
```
  - 통계 칸은 `LatencyStats`를 그대로 직렬화한 것(`capped` 포함 — `grep -n 'pub struct LatencyStats' -A12 crates/controller/src/latency_stats.rs`)에 `count`를 더한 것이다(`#[serde(flatten)]`).
  - 블록을 내는 조건: `profile.latency_basis`가 있거나 `body_coverage != None`. 둘 다 아니면 키 없음(옛 run).
  - `steps`를 내는 조건: `body_coverage == Full`. 아니면 `steps` 키 없음.
  - **두 쪽 모두 한 번의 읽기에서 낸다**: `pub async fn basis_step_stats(db: &Db, run_id: &str, scopes: &[Option<(i64, i64)>], sample: Sample) -> sqlx::Result<Vec<Vec<LatencyBasisStep>>>` — `run_metrics m JOIN run_metrics_body b`를 `fetch`(스트림)로 한 행씩 읽고 행을 모아 두지 않는다. 구간(`None` = 전체, `Some((lo, hi))` = 그 초 범위)마다·스텝마다·기준마다 `SplitHist<'static>`에 `add(&row, None)`로 합친 뒤 `into_hist(sample)`로 통계를 낸다. 디코드는 늘 실패 BLOB을 함께 넘긴다. 손상된 행에서 통과 표본을 못 구하면 그 쪽은 `null`이다.
  - `build_reports_for_run`이 넘기는 `scopes`와 `sample`은 그 리포트들이 쓴 것과 같다(전체 리포트 = `None`, 유지 리포트 = 그 창). 표본의 기본값은 지금처럼 기준 쪽 행으로 정한 것을 그대로 쓴다.
  - 통계에 표본이 없으면(`count == 0`) 그 쪽은 `null`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — DB에 직접 행을 넣는다(헤더까지 분포: 10ms 근처, 본문까지 분포: 300ms 근처, 일부 창에 실패).

```rust
// (1) body run, 두 표가 모두 찬 경우: summary.p50_ms ∈ [295, 305], latency_basis.selected == "body",
//     steps[0].body의 통계 여덟 값 == 그 스텝의 stats 여덟 값, steps[0].header.p50_us ∈ [9_900, 10_100], 두 쪽 count가 같다.
// (2) 같은 자료를 header run으로: summary.p50_ms ∈ [9, 11], selected == "header", steps[0].header의 통계 == 그 스텝의 stats, steps의 두 쪽 값은 (1)과 같다.
// (3) ?sample=failed: 두 쪽 count == 넣은 실패 건수. ?sample=all: 두 쪽 count == 넣은 표본 수.
// (4) steady가 있는 run의 ?basis=steady: 두 쪽 count == 유지 구간 창 안에 넣은 건수(전체보다 작다), ?basis=whole은 전체.
// (5) 기준 없음 + body 행 없음(옛 run): 리포트 JSON 글에 "latency_basis"가 없다.
// (6) 기준 없음 + body 행 일부만: 블록은 있고 selected == "header", "steps" 키 없음.
// (7) 저장 판정: p95 기준 100ms를 건 body run의 `build_report_for_run(&db, id, None, None).verdict`(완료 때 저장되는 값의 원천)가 실패,
//     같은 자료의 header run은 통과.
```
넣는 값(건수·분포)은 테스트 안 상수로 두고 기대값은 그 상수에서 계산한다.

- [ ] **Step 2: 실패 확인.**
- [ ] **Step 3: 구현한다** — `build_reports_for_run`이 전체·유지 리포트를 만든 뒤 블록을 붙인다(읽기는 `steps`를 낼 때만, 한 번). `build_report`의 서명은 바꾸지 않는다.
- [ ] **Step 4: 통과 확인** — 새 테스트, `--test report_test`, `--test export_routes_test`, `--test report_memory_test`, `--test old_run_bytes_test`. 되돌려 확인: (7)은 `build_reports_for_run`이 넘기는 기준을 `Header` 고정으로 되돌리면 RED.
- [ ] **Step 5: 커밋** — `feat(controller): 리포트에 응답 시간 기준 블록(두 기준의 스텝별 통계)`

---

### Task 11: 응답기와 `/perf-ab`에 큰 본문 인자

**Files:**
- Modify: `.claude/skills/live-verify/responder.py`, `.claude/skills/perf-ab/perf_ab.py`, `.claude/skills/perf-ab/SKILL.md`, `.claude/skills/live-verify/SKILL.md`(인자 설명)
- Test: `.claude/skills/live-verify/test_responder.py`(새 — 표준 라이브러리 `unittest`, 파일 끝에 `unittest.main()`)

**Interfaces:**
- Produces:
  - `responder.py <port> <latency_ms> [close] [--body-bytes N] [--body-spread-ms M]` — 주지 않으면 지금과 바이트가 같다(본문 `ok`, `Content-Length: 2`). 주면 본문 `N`바이트(`b"x" * N`)를 `M`ms에 걸쳐 4조각으로 나눠 쓴다(`M`의 기본 0).
  - `perf_ab.py --responder-args "<…>"` — 응답기를 띄울 때 뒤에 덧붙인다(`shlex.split`). 주지 않으면 지금과 같다.

- [ ] **Step 1: 테스트** — 응답기를 빈 포트에 띄워: 인자 없음 → 본문 `b"ok"`; `--body-bytes 1048576 --body-spread-ms 200` → 본문 길이 1,048,576, 받는 데 0.18초 이상.
- [ ] **Step 2: 실패 확인 → Step 3: 구현 → Step 4: `python3 .claude/skills/live-verify/test_responder.py` 통과**(`python3 -m unittest <경로>`는 `.claude`의 앞 점 때문에 `Empty module name`으로 실패한다).
- [ ] **Step 5: 커밋** — `chore(skills): 응답기·perf-ab에 본문 크기 인자`

---

### Task 12: 검증 도구 — 본문까지 행

**Files:**
- Modify: `crates/verify/src/cases.rs`(모든 시험의 profile에 `"latency_basis": "body"`), `crates/verify/src/compare.rs`(`latency_items`), `crates/verify/src/tolerance.rs`, `crates/verify/src/report.rs`(측정 정의 글), `scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`
- Create: `docs/measurement/` 아래 새 보관 결과(있는 것을 덮어쓰지 않는다)
- Test: `crates/verify/src/compare.rs` tests, `crates/controller/tests/measurement_truth_test.rs`(짧은 판)

**Interfaces:**
- Consumes: Task 10 리포트 블록.
- Produces(보고서 행 — 새 항목마다 `reference`와 `measured_by`를 채운다, `crates/verify/CLAUDE.md`):
  - 「응답 시간(본문까지)」 일곱 통계(`STATS`): 측정값 = 리포트 `summary.stats`, 정답 = `t_last − t_read`(`t_last`가 있는 기록만). 판정 규칙은 헤더까지 행과 같다(`LatencyMode`의 아래쪽만 보는 시험, 최댓값의 위쪽은 판정하지 않음, `gated` 규칙). 허용 폭은 새 항목(Step 4).
  - 「응답 시간(헤더까지)」 일곱 통계: 측정값 = `latency_basis.steps[].header`, 정답 = `t_head − t_read`. 허용 폭은 지금 값 그대로.
  - 「두 기준 표본 수」: `steps[].header.count == steps[].body.count == 정답 표본 수`(차이 0).
  - 「기준 쪽 일치」: `steps[].body`의 일곱 값 == `summary.stats`의 같은 값(차이 0).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `compare.rs` tests에 손으로 만든 리포트 JSON·정답 기록으로: 본문까지 행이 `summary.stats`에서, 헤더까지 행이 `steps.header`에서 읽히는지; `steps`가 없으면 「실행 실패」 항목이 되는지; 두 기준 건수가 다르면 불일치인지.
- [ ] **Step 2: 실패 확인 → Step 3: 구현.**
- [ ] **Step 4: 허용 폭을 실측한다** — `docs/dev/measurement-verification.md`의 허용 폭 절이 적은 절차로 `raw.json`을 얻어 `scripts/measurement-tolerances.py`로 본문까지 항목의 표를 만든다. **지금 있는 헤더까지 행이 지금 허용 폭을 넘거나 건수가 어긋나면 허용 폭을 고치지 말고 멈춰 보고한다.** 새 항목의 값과 그 값을 낸 명령을 문서에 적는다.
- [ ] **Step 5: 통과 확인** — `cargo test -p handicap-verify`, `cargo test -p handicap-controller --test measurement_truth_test`(짧은 판에 본문까지 행 포함), `just verify-measurement` 전체 판 → 모든 항목 일치. 항목 수(일치 / 전체)를 보고에 적는다.
- [ ] **Step 6: 커밋** — `feat(verify): 본문까지 응답 시간을 정답 서버와 맞댄다`

---

### Task 13: 성능 비교와 결정 기록

**Files:**
- Create: `docs/adr/0067-latency-basis-header-body.md`
- Modify: `CLAUDE.md`(「알아둘 결정들」에 한 줄), `crates/engine/CLAUDE.md`(함정 한 줄: `Aggregator::record`가 두 값을 받고 기준 값을 돌려준다 · 창 분포 넷은 한 번에 기록), `crates/controller/CLAUDE.md`(기준 고르기는 `windows_with_hdr`와 계단 감시 두 자리뿐 · 옛 부하기 막는 세 자리)

- [ ] **Step 1: `/perf-ab master`를 두 번 돌린다** — (가) 기본 시나리오(2바이트 본문), (나) `--responder-args "--body-bytes 262144"`. 스킬의 판정(요청당 CPU, 기준 ref 대비)을 그대로 적는다. 「느려짐」이 나오면 여기서 멈추고 숫자와 함께 사용자에게 보고한다 — 고치거나 덮지 않는다.
- [ ] **Step 2: ADR-0067을 쓴다**(MADR) — 결정: 두 기준을 초마다 기록, run별 `latency_basis`, 없음 = 헤더까지, 새 run의 기본은 화면이 본문까지로 연다, 옛 부하기는 부하 전에 막는다. 기각한 안은 spec §4. 성능 숫자(Step 1)와 저장 크기(spec F9)를 적는다.
- [ ] **Step 3: 커밋** — `docs(body-timing): ADR-0067, 도메인 함정, 성능 비교 결과`

---

## 이 plan이 끝난 뒤

- 조각 A2(화면)·B(비교·내보내기·인쇄)의 plan을 쓰고 검토를 통과한 뒤 구현한다. 머지는 셋이 모두 끝난 뒤.
- 라이브 검증(`/live-verify`)은 A2 뒤에 화면까지 함께 한다. A1만으로는 curl로 본문까지·헤더까지 run을 하나씩 만들어 `GET /api/runs/{id}/report`의 `latency_basis`를 본다(응답기 `--body-bytes 1048576 --body-spread-ms 300`).
