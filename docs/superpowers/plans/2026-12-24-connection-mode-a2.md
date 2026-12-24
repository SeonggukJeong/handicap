# 연결 방식 — 조각 A2(새 연결 수 세기) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 부하기가 새로 맺은 연결 수를 초마다 세어 컨트롤러가 저장하고, 리포트 JSON이 run 전체 합계와 계단별 합계를 준다.

**Architecture:** 엔진은 run마다 계수기 하나를 두고 연결기 층에서 성공한 연결을 `초 → 수`로 더한다. 값은 `MetricFlush`로 나와 부하기가 `MetricBatch`와 따로 난 메시지 `ConnectionSeconds`로 보낸다. 컨트롤러는 `(run, 부하기, 초)` 표에 저장하고, 모든 부하기가 셀 줄 아는 run에서만 합계를 낸다.

**Tech Stack:** Rust(tokio, reqwest 0.12.28, tower, tonic/prost, axum, sqlx/SQLite), TypeScript(Zod, React, vitest).

**Spec:** `docs/superpowers/specs/2026-12-24-connection-mode-design.md` — 이 plan은 R7, R8, R10의 나머지(`counts_connections`·`wants_connection_seconds`·`ConnectionSeconds`), R12–R15, R23(A2 몫)과 §5 A2 행을 만든다. A1(R1–R6, R9, R11)은 master에 있다. R16–R19·R24는 B, R20–R22(새 줄·계단 칸·내보내기·인쇄·비교)는 C다. R15의 「기존 카드 두 곳 바꾸기」는 이 조각에서 한다.

REVIEW-GATE: APPROVED

## Global Constraints

- 새 연결 수는 `measure_phases`와 상관없이 늘 센다(C3). 준비 스텝과 배경에서 맺은 연결도 센다. 맺는 데 실패한 연결은 세지 않는다.
- 새 연결이 0인 초는 부하기가 보내지 않는다.
- 세는 것은 부하 run뿐이다. test-run·모니터(`VuClient::new`·`with_timeout`)와 준비 실행(`VuClient::recording`)에는 층을 넣지 않는다.
- 와이어: `Register.counts_connections = 17`, `RunAssignment.wants_connection_seconds = 16`, `WorkerMessage.connection_seconds = 7`. `MetricBatch`에는 아무 칸도 더하지 않는다.
- `ConnectionSeconds`는 같은 flush의 `MetricBatch` 뒤, `ReportedThrough` 앞, `RunStatus` 앞에 간다.
- `ConnectionSeconds`를 받아도 시작 감시(`first_load`)·계단 감시(`StairMonitor`)·`last_metric_ts`에 닿지 않는다.
- 리포트 `connections: {"mode": "reuse"|"per_iteration", "opened": <수>|null}`. 저장된 방식이 없는 run은 키 자체가 없다. `StairStep.connections_opened`는 값이 있을 때만 싣는다(`null` 금지).
- 옛 부하기가 섞여도 run을 막지 않는다. 합계만 `null`이 된다.
- 이미 저장된 run의 리포트·내보내기 바이트는 그대로다: `old_run_bytes_test` 녹색, `tests/testdata/old_run/`은 고치지 않는다.
- 잠금은 `.await`를 넘겨 쥐지 않는다. 독은 `unwrap_or_else(|e| e.into_inner())`로 푼다.
- 결함을 설명하는 주석을 달지 않는다(working-rules §7). 「되돌려 확인」이라고 적힌 테스트는 고의로 되돌려 RED → 원복 GREEN을 하고 보고에 출력을 적는다.
- 줄번호는 이 plan을 쓴 때(`2cfa23b3`)의 값이다. 각 task가 `grep -n`으로 다시 확정한다.
- 커밋은 task마다 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. 커밋 전 `cargo build --workspace --tests`, 커밋 뒤 `git log -1 --oneline`.

## Review Focus

1. 서버가 연결은 받지만 답하지 않는 고정 VU run: 새 연결 수는 저장되고, run은 지금처럼 「no metrics」로 실패한다 → Task 1·3·4.
2. 한 초에 끝나지 않고 뒤에서 마저 맺어진 연결(요청은 다른 연결로 나감): 빠지지 않고 센다 → Task 1·2.
3. 풀에 유휴로 붙어 있는 다른 부하기가 남의 run 이름으로 보낸 수: 저장되지 않는다 → Task 4.
4. 중단한 run에서 부하기 하나가 늦게 보낸 마지막 수: run이 메모리 표를 떠난 뒤에도 합계에 든다 → Task 4·5.
5. `measure_phases`를 켜지 않아 연결 카드가 없는 run, 켰지만 `connections.opened`가 `null`인 run: 화면이 깨지지 않고, 뒤쪽은 카드가 지금 숫자를 그대로 보인다 → Task 6.

## 파일 구조

| 파일 | 일 |
|---|---|
| `crates/engine/src/conn_counter.rs` (새) | 계수기와 세는 연결기 층 |
| `crates/engine/src/lanes.rs`, `executor.rs`, `runner.rs`, `conn_timing.rs`(모듈 주석) | 계수기를 클라이언트 설정에 싣기, flush 여섯 곳 |
| `crates/engine/tests/support/mod.rs`, `tests/connection_count.rs` (새), `tests/connect_timeout_knob.rs`, `tests/error_kind_flush.rs` | 받아들인 연결 수, 통합 테스트, R8 |
| `crates/proto/proto/coordinator.proto`, `crates/proto/src/lib.rs`, `crates/proto/tests/connection_seconds_wire_test.rs` (새) | 와이어 |
| `crates/worker/src/lib.rs`, `crates/worker-core/src/client.rs` | 메시지 만들기, 능력 알리기 |
| `crates/controller/src/store/migrations/0039_run_connection_seconds.sql` (새), `store/mod.rs`, `store/connections.rs` (새), `store/worker_health.rs`, `store/scenarios.rs` | 표·칸·읽기·쓰기·삭제 |
| `crates/controller/src/grpc/coordinator.rs`, `grpc/coordinator/connection_seconds.rs` (새) | 능력 저장, 받기 |
| `crates/controller/src/report.rs`, `connection_mode.rs`, `stair.rs`, `api/runs.rs` | 리포트 두 키 |
| `crates/controller/tests/connections_report_test.rs` (새), `tests/connections_e2e.rs` (새), `tests/common/mod.rs` | 손 부하기 시험, 진짜 부하기 시험 |
| `ui/src/api/schemas.ts`, `components/report/ConnectionCostCard.tsx`, `ReportView.tsx`, `i18n/ko.ts` | 새 키 받기, 카드 숫자 |
| `docs/adr/0074-connection-mode.md`, `crates/engine/CLAUDE.md`, `crates/controller/CLAUDE.md` | 결정·측정·함정 |

UI 스키마가 `.strict()`라 Task 5와 Task 6 사이의 커밋에서는 새 컨트롤러의 리포트를 화면이 읽지 못한다. 두 task는 함께 머지되므로 배포되는 상태에는 없다. 라이브 확인은 Task 6 뒤에 한다.

---

### Task 1: 엔진 — 새로 맺은 연결을 초마다 센다

**Files:**
- Create: `crates/engine/src/conn_counter.rs`, `crates/engine/tests/connection_count.rs`
- Modify: `crates/engine/src/lib.rs`, `executor.rs:73-93`(`with_provider`), `lanes.rs`(`ClientSpec`), `runner.rs`(`MetricFlush` 156, 진입점 셋, 리터럴 335·499·1641·1838·2483·2751), `conn_timing.rs:1-8`, `crates/engine/tests/support/mod.rs`, `tests/connect_timeout_knob.rs`, `tests/error_kind_flush.rs`, `crates/worker/src/lib.rs`(`empty_flush` 리터럴 1514)

**Interfaces:**
- Produces(공개): `handicap_engine::ConnectionSecond { pub ts_second: i64, pub opened: u64 }`(`Debug, Clone, Copy, PartialEq, Eq`, `OpenLoopSecond` 옆), `MetricFlush.connection_seconds: Vec<ConnectionSecond>`(초 오름차순, `opened >= 1`)
- Produces(crate 안):
  - `ConnCounter` — `fn new(clock: RunClock) -> Self`, `fn record(&self)`, `fn drain_completed(&self, now_s: i64) -> Vec<ConnectionSecond>`, `fn drain_all(&self) -> Vec<ConnectionSecond>`. 안에 `Mutex<BTreeMap<i64, u64>>`를 갖고, `record`는 **잠금 안에서** `clock.now_s()`를 읽는다. `drain_completed`는 `ts < now_s`만 꺼낸다(`open_loop_counters.rs`와 같은 규칙, 0행 채우기 없음).
  - `conn_counter::install(builder: reqwest::ClientBuilder, counter: Arc<ConnCounter>) -> reqwest::ClientBuilder` — `connector_layer`로 세는 층을 더한다. 층의 꼴은 `conn_timing.rs`의 `TimingConnectorLayer`/`TimingConnector`를 따르고, 안쪽 future가 `Ok`일 때만 `record()`한다.
  - `VuClient::with_provider(.., counter: Option<Arc<ConnCounter>>)` — `with_timeout`·`with_cookies`는 `None`, `ClientSpec::build`는 `Some`. `Some`이면 세는 층을 먼저, `measure_phases`면 `conn_timing::install`을 그 위에 더한다.
  - `ClientSpec`에 `counter: Arc<ConnCounter>`를 더하고 `Copy`를 뺀다.
- Produces(테스트 지원): `ConnServer::accepted(&self) -> usize`(받아들인 연결 수, 요청이 없어도 센다), `ConnServer::peak_inflight(&self) -> usize`(머리를 읽은 뒤 답을 다 쓰기 전인 요청의 최대 동시 수)

- [ ] **Step 1: 시험 지원과 실패하는 테스트를 쓴다.** `connection_count.rs`는 `connection_mode.rs`의 `open_plan`·`closed_plan`·`curve_plan`·`one_step`·`login_scenario`와 같은 값의 도우미를 자기 파일에 둔다. 도우미 두 개를 더한다: `opened(&[MetricFlush]) -> u64`(모든 `connection_seconds.opened`의 합), `settled(&ConnServer, want: usize) -> usize`(최대 2초 동안 `accepted()`가 `want` 이상이 되기를 기다리고, 100ms 더 쉰 뒤 다시 읽은 값을 돌려준다 — 커널이 맺은 연결을 시험 서버의 accept 루프가 조금 늦게 셀 수 있고, 같아진 순간 돌려주면 그 뒤에 더 온 연결을 놓친다).

```rust
// 도착률, 이어 쓰기: 초당 200번 · 3초, 칸 50, 지연 20ms, 준비 스텝 있음(login_scenario).
#[tokio::test(flavor = "multi_thread")]
async fn open_loop_count_matches_the_server() {
    let n = opened(&flushes);
    assert!(n > 0);
    assert_eq!(settled(&server, n as usize).await as u64, n);
}

// 고정 VU 3명 · 2초, 반복마다 새 연결. 준비 스텝이 맺은 연결까지 센다.
#[tokio::test(flavor = "multi_thread")]
async fn closed_loop_per_iteration_count_matches_the_server() { /* 같은 두 단언 */ }

// VU 곡선 [(3, 1), (3, 1)], 반복마다 새 연결.
#[tokio::test(flavor = "multi_thread")]
async fn vu_curve_count_matches_the_server() { /* 같은 두 단언 */ }

// measure_phases를 켜도 두 번 세지 않는다. 고정 VU 3명 · 이어 쓰기 · one_step → 3.
#[tokio::test(flavor = "multi_thread")]
async fn measuring_phases_does_not_count_twice() {
    assert_eq!(opened(&flushes), 3);
}

// 보내는 값의 꼴: 0인 초 없음, 같은 초가 두 번 나오지 않음, 신호가 말한 초보다 늦게 오지 않음.
// 맨 마지막 flush는 신호 검사에서 뺀다(`reported_through_second` 주석의 예외, `reported_through.rs`와 같다).
#[tokio::test(flavor = "multi_thread")]
async fn seconds_are_sent_once_and_never_after_the_signal() {
    // 고정 VU 2명 · 3초 · 반복마다 새 연결 · 지연 20ms
    let mut seen = BTreeSet::new();
    let mut through = i64::MIN;
    let last = flushes.len() - 1;
    for (i, f) in flushes.iter().enumerate() {
        for s in &f.connection_seconds {
            assert!(s.opened >= 1);
            assert!(seen.insert(s.ts_second), "{}초가 두 번", s.ts_second);
            assert!(i == last || s.ts_second > through, "신호 뒤에 온 {}초", s.ts_second);
        }
        if let Some(t) = f.reported_through_second { through = through.max(t); }
    }
    assert!(seen.len() >= 3);
}

// 서버가 3초 동안 답하지 않는 run(`/hang`, VU 1, 1초, http_timeout 10초):
// 응답이 오기 전에 연결 수가 나오고, 그 flush에는 창이 없다.
#[tokio::test(flavor = "multi_thread")]
async fn hung_run_reports_its_connection_without_windows() {
    let first = flushes.iter().position(|f| !f.connection_seconds.is_empty()).unwrap();
    assert_eq!(flushes[first].connection_seconds[0].opened, 1);
    assert!(flushes[..=first].iter().all(|f| f.windows.is_empty()));
}

// 연결을 거절하는 주소: 하나도 세지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn refused_connections_are_not_counted() {
    assert_eq!(opened(&flushes), 0);
}

// Task 2가 돌린다.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "초당 5,000건 — 릴리즈 빌드로 따로 돌린다"]
async fn count_matches_at_5000_per_second() {
    // open_plan(5000, 500, 10, Reuse), 지연 5ms, one_step
    println!("opened={n} accepted={} used={} peak_inflight={}",
        server.accepted(), server.conns(), server.peak_inflight());
    assert_eq!(settled(&server, n as usize).await as u64, n);
}
```

- [ ] **Step 2: 단위 테스트**(`conn_counter.rs`의 `#[cfg(test)]`): `drain_completed_keeps_the_current_second`(초 10에 2번, 11에 1번 → `drain_completed(11)` = `[(10, 2)]`, 이어서 `drain_all()` = `[(11, 1)]`, 다시 `drain_all()` = 빈 목록). 초를 정해 넣을 자리가 필요하면 `open_loop_counters.rs`처럼 `record_at(ts)`를 crate 안에 둔다.

- [ ] **Step 3: R8 테스트를 켬·끔 둘 다로 늘린다.** `connect_timeout_knob.rs`의 네 테스트와 `error_kind_flush.rs`의 연결 거절 테스트 넷(`closed_loop_…`·`open_loop_…`·`vu_curve_flushes_error_kinds_periodically`, `error_kind_totals_match_status0_window_counts`)이 `measure_phases` 거짓·참으로 같은 단언을 각각 한 번씩 돈다. 단언 값은 바꾸지 않는다.

- [ ] **Step 4: RED 확인** — `ConnectionSecond`와 `MetricFlush.connection_seconds`(여섯 곳 모두 `vec![]`)만 더해 컴파일되게 하고 돌린다.
  Run: `cargo nextest run -p handicap-engine --test connection_count`
  Expected: `refused_connections_are_not_counted`와 무시된 테스트를 뺀 여섯이 FAIL. Step 3의 테스트는 통과한다(켠 쪽은 지금도 층이 있고, 끈 쪽은 아직 층이 없다).

- [ ] **Step 5: 구현한다.**
  - 진입점 셋이 `plan.clock`으로 계수기를 하나 만들어 `ClientSpec`에 싣는다. `run_vu`·`run_vu_curve`는 인자를 낱개로 받으므로 `counter: Arc<ConnCounter>`를 더한다. `ClientSpec`이 `Copy`가 아니게 되므로 `spec.jar(..)`를 먼저 부르고 `spec`을 넘긴다.
  - 주기 flush 셋: `connection_seconds`를 집계기 잠금을 얻은 **뒤** 같은 묶음 안에서 `drain_completed(now_s)`로 꺼낸다(지금 `run_open_loop`의 `flush_counters`와 같은 자리). 잠금을 기다리는 동안 `flusher.abort()`가 오면 먼저 꺼낸 값이 사라지기 때문이다.
  - 마지막 flush 셋: 집계기를 비운 뒤 `drain_all()`.
  - 송신 가드 다섯에 `!connection_seconds.is_empty()`를 더한다(마지막 open-loop flush는 가드가 없다).
  - `reported_through_second`의 문서 주석에 새 연결 초도 포함한다고 적는다. `conn_timing.rs` 모듈 주석의 「끄면 바이트 동일」은 「끄면 시간 재기를 하지 않는다. 세는 층은 부하 run에 늘 있다」는 사실로 고친다. `MetricFlush.connection_seconds` 주석에 마지막 flush 뒤 배경에서 맺어진 연결은 들지 않는다고 적는다.

- [ ] **Step 6: GREEN 확인** — `cargo nextest run -p handicap-engine` 전부 PASS, `cargo build --workspace --tests` 성공.

- [ ] **Step 7: 되돌려 확인** — ① 고정 VU 주기 flush가 꺼내지 않게 하면(`connection_seconds: vec![]`) 값이 마지막 flush에 창과 함께 나와 `hung_run_…`이 RED ② `record()`가 결과를 보지 않고 늘 세면 `refused_…`가 RED ③ `drain_completed`가 지금 초까지 꺼내면 `drain_completed_keeps_the_current_second`가 RED.

- [ ] **Step 8: 커밋** — `feat(engine): 새로 맺은 연결 수를 초마다 셈 (connection-mode A2)`

---

### Task 2: 측정 관문 — 센 수와 요청당 CPU (orchestrator가 직접)

세는 비용은 Task 1에서 이미 다 들어간다(F19: 요청마다 연결기 복제에 상자 하나). 뒤 task를 쌓기 전에 잰다. 코드 변경 없음, 커밋 없음. 출력은 `.superpowers/sdd/a2-measure.md`에 적어 Task 7이 쓴다. 다른 빌드가 없을 때 하나씩 돌린다.

- [ ] **Step 1: 초당 5,000에서 센 수를 맞댄다.**
  Run: `cargo nextest run --release -p handicap-engine --test connection_count --run-ignored only --no-capture`
  Expected: PASS. 출력 줄의 `opened`(센 수)·`accepted`(서버가 받아들인 수)·`used`(요청을 받은 연결 수)·`peak_inflight`(최대 동시 요청)를 적는다. 세 번 돌린다. `opened != accepted`면 허용 폭을 두지 말고 멈춰 원인을 찾는다.
- [ ] **Step 2: 고정 VU CPU.** Run: `python3 .claude/skills/perf-ab/perf_ab.py --base-ref master`
- [ ] **Step 3: 도착률 CPU.** Run: `python3 .claude/skills/perf-ab/perf_ab.py --base-ref master --skip-build --target-rps 5000 --max-in-flight 500 --rounds 20`
- [ ] **Step 4: 판정.** 두 쪽 범위가 겹치면 「변화 없음(측정 한계 ±N%)」. 도착률은 흔들림이 크므로 A1과 같이 회차 짝별 차이의 평균과 95% 구간도 적는다. 어느 한쪽이라도 범위가 겹치지 않고 느려졌거나 짝별 95% 구간의 아래 끝이 0보다 크면 **여기서 멈추고 사용자에게 숫자를 알려 C3(늘 셀지)을 다시 정한다**(R23). 기계가 바쁘다는 경고가 나오면 다시 잰다.

---

### Task 3: 와이어·부하기

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`, `crates/proto/src/lib.rs`, `crates/worker-core/src/client.rs:184-210`, `crates/worker/src/lib.rs`(`execute_assignment` 184, `flush_to_messages` 1083, `batch_to_messages` 1102), `crates/controller/src/grpc/coordinator.rs:3010`(수신 match에 임시 가지), `Register {`·`RunAssignment {` 리터럴이 컴파일 오류를 내는 파일 전부(`cargo build --workspace --tests`가 알려 준다)
- Create: `crates/proto/tests/connection_seconds_wire_test.rs`

**Interfaces:**
- Consumes: `MetricFlush.connection_seconds: Vec<ConnectionSecond>`(Task 1)
- Produces:
  - proto `message ConnectionSecond { int64 ts_second = 1; uint64 opened = 2; }`, `message ConnectionSeconds { string run_id = 1; string worker_id = 2; repeated ConnectionSecond seconds = 3; }`, `WorkerMessage` oneof `ConnectionSeconds connection_seconds = 7`, `Register.counts_connections = 17`(bool), `RunAssignment.wants_connection_seconds = 16`(bool)
  - `handicap_proto::CONNECTION_SECONDS_MAX: usize = 600` — 메시지 하나의 줄 수 상한. 부하기는 이 크기로 나눠 보내고 컨트롤러는 앞의 이만큼만 읽는다.
  - `flush_to_messages(flush, run_id, worker_id, wants_reported_through: bool, wants_connection_seconds: bool) -> Vec<WorkerMessage>`
  - `batch_to_messages(batch: Option<MetricBatch>, connections: Vec<pb::ConnectionSecond>, through: Option<i64>, run_id, worker_id)` — 묶음들, `ConnectionSeconds`(600줄씩), 신호 순으로 만든다. 직접 부르는 기존 테스트 둘(2152·2226)은 `Vec::new()`를 넘긴다.

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `connection_seconds_wire_test.rs`(본보기 `connection_mode_wire_test.rs`):

```rust
// WorkerMessage 칸 7: 0x3a, 길이 12.
let bytes = [
    0x3a, 0x0c, 0x0a, 0x01, b'r', 0x12, 0x01, b'w', 0x1a, 0x04, 0x08, 0x05, 0x10, 0x03,
];
// = ConnectionSeconds { run_id: "r", worker_id: "w", seconds: [(5, 3)] } — 양방향 단언
// Register 칸 17 참 = [0x88, 0x01, 0x01], RunAssignment 칸 16 참 = [0x80, 0x01, 0x01] — 양방향 단언
// 칸 16까지만 든 Register 바이트 [0x80, 0x01, 0x01] → counts_connections == false
```

  - `worker-core/src/client.rs`: `register_announces_counts_connections`(`register_announces_applies_connection_mode`와 같은 꼴).
  - `worker/src/lib.rs`(이웃 `flush_messages_batch_then_signal`의 꼴):
    - `connection_seconds_go_between_batch_and_signal` — 창·연결 초·신호가 든 flush, 둘 다 원함 → 순서 `MetricBatch`, `ConnectionSeconds`, `ReportedThrough`.
    - `connection_seconds_alone_do_not_make_a_batch` — `connection_seconds = [(41, 2)]`, 신호 41, `open_loop_started_at_ms = Some(1)` → 메시지 둘, `MetricBatch` 없음, 첫 메시지의 `seconds == [(41, 2)]`.
    - `connection_seconds_are_not_sent_when_not_wanted` — 같은 flush, 원하지 않음 → `ReportedThrough` 하나.
    - `connection_seconds_split_at_the_cap` — 601줄 → 600줄·1줄 두 메시지, 이어 붙이면 원래 순서.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-proto -p handicap-worker -p handicap-worker-core`가 컴파일 오류로 실패한다.

- [ ] **Step 3: 구현한다.** proto 주석은 이웃 칸의 문체로 뜻과 「거짓 = 옛 부하기/옛 컨트롤러」를 한 줄에 적고, 서비스 머리 주석(4–6행)의 부하기 메시지 목록에 `ReportedThrough, ConnectionSeconds`를 더한다. `flush_to_batch`의 건너뛰기 가드에는 새 값을 넣지 않는다. `execute_assignment`는 `wants_reported_through` 옆에서 `assignment.wants_connection_seconds`를 읽어 forwarder에 넘긴다. 컨트롤러의 배정은 이 task에서 거짓이다(Task 4가 켠다). 컨트롤러의 수신 match는 `_` 가지가 없어 새 메시지를 더하면 컴파일되지 않으므로 `Some(WorkerPayload::ConnectionSeconds(_)) => {}`를 더한다 — 배정이 거짓이라 오지 않고, Task 4가 진짜 처리로 바꾼다.

- [ ] **Step 4: GREEN 확인** — 위 명령과 `cargo build --workspace --tests`.
- [ ] **Step 5: 되돌려 확인** — `flush_to_batch`의 가드에 `connection_seconds`를 넣어 빈 묶음을 보내게 하면 `connection_seconds_alone_do_not_make_a_batch`가 RED.
- [ ] **Step 6: 커밋** — `feat(proto,worker): 새 연결 수를 따로 난 메시지로 보냄 (connection-mode A2)`

---

### Task 4: 컨트롤러 — 받아서 저장한다

**Files:**
- Create: `crates/controller/src/store/migrations/0039_run_connection_seconds.sql`, `crates/controller/src/store/connections.rs`, `crates/controller/src/grpc/coordinator/connection_seconds.rs`
- Modify: `store/mod.rs`(const·`connect()` 112–115 뒤), `store/worker_health.rs`(`insert_run_member`), `store/scenarios.rs:244`(표 목록), `grpc/coordinator.rs`(`WorkerCaps` 131, `PoolEntry` 175, `PoolAssignInfo` 163, `pool_register_idle` 944, `pool_assign_info` 1072, `note_run_member` 1249, 배정 2060, 등록 3037·3133, 수신 match 3304 옆), `tests/common/mod.rs`(`Caps`, `HandWorker`), `tests/scenario_delete_api_test.rs`, 인자가 바뀌는 호출 자리(`src/api/worker_refs.rs:51`, `tests/jennifer_read_test.rs:355`, `grpc/coordinator/worker_health.rs:220`, `coordinator.rs` 818·3133·9562·11074·13195·13264, `store/worker_health.rs`의 테스트)

**Interfaces:**
- Consumes: Task 3의 와이어 이름, `handicap_proto::CONNECTION_SECONDS_MAX`
- Produces:
  - 표 `run_connection_seconds(run_id TEXT NOT NULL, worker_id TEXT NOT NULL, ts_second INTEGER NOT NULL, opened INTEGER NOT NULL, PRIMARY KEY (run_id, worker_id, ts_second))` — `CREATE TABLE IF NOT EXISTS`
  - `run_workers.counts_connections INTEGER NOT NULL DEFAULT 0` — `ensure_run_workers_counts_connections`(migration 0040, 본보기 `ensure_run_workers_clock_applied` 472)
  - `store::connections`:
    - `ConnectionSecondRow { pub worker_id: String, pub ts_second: i64, pub opened: i64 }`
    - `insert_connection_seconds(db, run_id, worker_id, rows: &[(i64, i64)]) -> sqlx::Result<()>` — 트랜잭션 하나, `ON CONFLICT DO NOTHING`
    - `connection_seconds(db, run_id) -> sqlx::Result<Vec<ConnectionSecondRow>>` — `worker_id, ts_second` 순
    - `opened_total(db, run_id) -> sqlx::Result<Option<u64>>` — 조회 하나로 구성원 수·`counts_connections = 0`인 구성원 수·`COALESCE(SUM(opened), 0)`을 함께 읽는다. 구성원이 없거나 못 세는 구성원이 있으면 `None`.
  - `insert_run_member(db, run_id, worker_id, reports_health: bool, counts_connections: bool, clock_applied_ms: Option<i64>)`, `note_run_member`도 같은 자리에 같은 인자. `insert_run_worker`는 거짓을 넘긴다.
  - `WorkerCaps.counts_connections`(`CURRENT`는 참), `PoolEntry`·`PoolAssignInfo`에 같은 이름의 칸
  - `connection_seconds::ingest_connection_seconds(state: &CoordinatorState, m: pb::ConnectionSeconds)`(async)
  - 테스트 지원: `Caps.counts_connections`(`CURRENT` 참), `HandWorker::connections(&self, run_id: &str, seconds: &[(i64, u64)])`

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `store/mod.rs`: `migration_0040_is_idempotent`(본보기 `migration_0035_is_idempotent` — 풀을 닫고 단일 연결로 칸을 지운 뒤 다시 연다. 옛 줄의 값 = 0). `connection_seconds_table_survives_reconnect`(같은 파일 DB로 두 번 `connect`, 넣은 줄이 남는다).
  - `store/connections.rs`:
    - `first_row_wins` — 같은 `(run, 부하기, 초)`에 3 다음 9 → 3.
    - `total_needs_every_member_to_count` — 구성원 없음 → `None` / 둘 다 셈, 줄 `w1:(10,3)(11,2)`, `w2:(10,4)` → `Some(9)` / 둘 다 셈, 줄 없음 → `Some(0)` / 하나가 못 셈 → `None`.
  - `grpc/coordinator/connection_seconds.rs`(본보기 `worker_health.rs`의 `member_run`):
    - `member_seconds_are_stored`.
    - `non_member_seconds_are_dropped` — 등록하지 않은 `w9`.
    - `seconds_after_the_run_left_memory_are_stored` — run을 메모리 표에서 뺀 뒤 구성원 `w1`은 저장, `w9`는 버림.
    - `implausible_seconds_and_zero_are_dropped` — `plausible_second`가 거짓인 초, `opened: 0`.
    - `huge_count_is_clamped` — `opened: u64::MAX` → 저장 값 `4_294_967_295`(`u32::MAX`). 합이 i64를 넘쳐 SQLite `SUM`이 오류를 내지 않게 한다.
    - `lines_over_the_cap_are_not_read` — 601줄 → 600줄.
  - `grpc/coordinator.rs`(본보기 `health_stream_rows` 11061과 그 두 테스트):
    - `connection_seconds_with_other_worker_id_are_dropped`, `connection_seconds_for_another_run_on_a_per_run_stream_are_dropped`(자기 run 것은 저장됨을 함께 단언).
    - `connection_seconds_do_not_stop_the_startup_watchdog` — `seed_run`한 run을 `enqueue(.., 1, 4, None, TINY, LONG)`, 스트림으로 등록하고 `Assignment`를 받은 뒤 `ConnectionSeconds`를 보내고 스트림을 연 채로, 저장된 줄이 1개이고 상태가 `Failed`가 될 때까지 최대 5초 폴링한다. 사유에 `no metrics`. 전체 시간 한도가 `LONG`이라, 감시를 끄는 회귀에서는 5초 안에 `Failed`가 되지 않는다.
    - `assignment_wants_connection_seconds` — 배정의 `wants_connection_seconds`가 참.
    - `member_row_records_counts_connections` — 등록 능력 참·거짓 각각 `run_workers.counts_connections` = 1·0. run마다 띄운 스트림과 풀 배정 둘 다.
  - `tests/scenario_delete_api_test.rs`: 표 시드·확인 두 목록에 `run_connection_seconds`.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller connection_seconds`가 컴파일 오류로 실패한다.

- [ ] **Step 3: 구현한다.**
  - 0039는 SQL 파일 + const + `connect()`의 execute 줄 셋을 모두 넣는다.
  - 수신 match의 새 가지는 `Health` 가지와 같은 두 검사(이 스트림이 등록한 이름, run마다 띄운 스트림이면 그 run)를 하고 `clock.run_known(..)` 다음 `ingest_connection_seconds`를 부른다. `ingest_and_forward`를 지나지 않는다.
  - `ingest_connection_seconds`: 구성원 확인은 메모리 표(`rw.workers`)에 있으면 통과, run이나 부하기가 메모리에 없으면 `member_host_missing(..)`이 `Some`일 때만 통과. `runs` 잠금은 DB를 부르기 전에 푼다. `health_last` 등 `WorkerEntry`의 칸은 건드리지 않는다. 쓰기 실패는 `warn!`만.
  - 배정 조립에 `wants_connection_seconds: true`.
  - 옛 부하기를 막는 검사(`reject_old_worker`·`pool_workers_without_*`)에는 더하지 않는다.

- [ ] **Step 4: GREEN 확인** — `cargo nextest run -p handicap-controller --features in-process`.
- [ ] **Step 5: 되돌려 확인** — ① 새 가지에서 `first_load`를 끄면(`rw.first_load.cancel()`) 감시 테스트가 RED ② 구성원 확인을 빼면 `non_member_…`이 RED ③ `scenarios.rs` 목록에서 표를 빼면 삭제 테스트가 RED.
- [ ] **Step 6: 커밋** — `feat(controller): 부하기가 센 새 연결 수를 저장함 (connection-mode A2)`

---

### Task 5: 컨트롤러 — 리포트와 계단

**Files:**
- Modify: `crates/controller/src/connection_mode.rs`, `report.rs`(`ReportJson` 20, 리터럴 1968), `stair.rs`(`StairInputs` 420, `StairStep` 447·1030), `api/runs.rs`(`build_reports_from_row` 2365, `StairInputs` 2405, `build` 클로저), `export.rs`(픽스처 2393·4079), `StairInputs {` 리터럴(`stair_monitor.rs:1528·1552`, `tests/report_memory_test.rs:217`)
- Create: `crates/controller/tests/connections_report_test.rs`, `crates/controller/tests/connections_e2e.rs`

**Interfaces:**
- Consumes: `store::connections::{connection_seconds, opened_total, ConnectionSecondRow}`, `HandWorker::connections`, `Caps.counts_connections`(Task 4)
- Produces:
  - `connection_mode::ConnectionsReport { pub mode: String, pub opened: Option<u64> }`(`Debug, Clone, PartialEq, Serialize, Deserialize`; `opened`는 `null`로도 직렬화하고 건너뛰지 않는다)
  - `ReportJson.connections: Option<ConnectionsReport>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`). 문서 주석에 기존 `connection`(단계 시간을 켠 run의 연결 비용)과 다른 것임을 적는다.
  - `StairInputs.connections: Option<Vec<ConnectionSecondRow>>`(`None` = 합계를 낼 수 없는 run)
  - `StairStep.connections_opened: Option<u64>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`)

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `stair.rs`(계산만, 이웃 테스트의 두 부하기 픽스처를 쓴다):
    - `step_connections_use_each_workers_own_window` — 시작 시각이 1초 넘게 다른 부하기 둘. 각자 측정 창의 첫 초·마지막 초(`hi - 1`)·창 바로 앞 초(`lo - 1`)·창 바로 뒤 초(`hi`)에 서로 다른 수(1, 10, 100, 1000)를 준다 → 계단의 값 = 두 부하기의 `1 + 10` 합 = 22.
    - `step_connections_are_absent_without_a_total` — `connections: None` → 직렬화한 계단에 키가 없다. `Some(vec![])` → 숫자를 보이는 계단은 `0`.
    - `step_connections_are_absent_when_numbers_are_hidden` — `shows_numbers()`가 거짓인 계단(측정 안 됨)은 줄이 있어도 키가 없다.
  - `tests/connections_report_test.rs`:
    - `opened_is_the_sum_of_every_worker` — 풀 부하기 둘(`Caps::CURRENT`), a가 `[(t, 3), (t+1, 2)]`, b가 `[(t, 4)]`를 보내고 둘 다 묶음 하나와 `Completed` → `connections == {"mode": "reuse", "opened": 9}`.
    - `opened_is_null_when_one_worker_cannot_count` — b만 `counts_connections: false`, run은 정상으로 끝난다 → `connections`에 `opened` 키가 있고 `null`(`contains_key`로 단언), `mode`는 `"reuse"`.
    - `late_seconds_after_abort_are_in_the_total` — 중단 → a가 `Aborted` 보고 → b가 `[(t, 5)]`를 보낸 뒤 `Aborted` → `opened`에 5가 들어 있다.
    - `both_bases_carry_the_whole_run_value` — DB에 직접 넣은 유지 구간 run(`steady`가 있고 `connection_mode: "per_iteration"`인 `profile_json`, 유지 구간 안팎의 초에 줄) → `?basis=whole`과 `?basis=steady`의 `connections`가 같고 `opened`는 run 전체 합.
    - `run_without_a_stored_mode_has_no_key` — 같은 run에서 `connection_mode`만 뺀 것 → 최상위에 `connections` 키가 없다.
    - `stair_run_carries_step_counts_through_the_endpoint` — 씨앗은 `tests/report_test.rs:297`의 `report_endpoint_includes_stair_for_stair_run`과 같다(측정 초 = 계단0 `[1006, 1021)`, 계단1 `[1027, 1042)`). `connection_mode: "reuse"`, 구성원 `w0`(셈), 줄 `(1006,1)(1020,10)(1021,100)(1027,2)(1041,20)(1042,200)`. 세 경우:
      - 그대로 → `opened` 333, 계단의 `connections_opened`가 11·22.
      - 못 세는 구성원 `w9`를 더함 → `opened`가 `null`, 계단에 키 없음.
      - `connection_mode`를 뺌 → 최상위에도 계단에도 키 없음.
  - `tests/connections_e2e.rs`(본보기 `worker_health_e2e.rs`의 `boot`·`worker_bin_path`): 받아들인 연결을 세는 작은 keep-alive HTTP/1.1 응답기(`TcpListener`, 5ms 뒤 200)를 파일 안에 두고, 진짜 부하기 둘(capacity 1, VU 2, 3초, `connection_mode: "per_iteration"`) → `connections.mode == "per_iteration"`, `opened > 2`, `opened` == 응답기가 받아들인 수(Task 1의 `settled`와 같이 기다려 맞댄다).

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller connections`가 컴파일 오류로 실패한다.

- [ ] **Step 3: 구현한다.**
  - `build_reports_from_row`가 `row.profile.connection_mode`가 `Some`일 때만 `opened_total`을 한 번 읽어 `ConnectionsReport`를 만들고, `build` 클로저가 `flow_starts`처럼 만든 리포트마다 붙인다. 그래서 전체·유지 두 리포트와 모든 `BasisBlock`에 같은 값이 실린다(C의 내보내기가 쓴다).
  - 계단 run이고 합계가 `Some`일 때만 `connection_seconds`를 읽어 `StairInputs.connections`에 넣는다.
  - `build_stair_report`: 계단 `i`의 값 = 활동 부하기마다 `acc.window(w.id, i)`의 `[lo, hi)` 안 `opened`의 합(`saturating_add`). 창이 없는 부하기는 더할 것이 없다. `dropped`와 같이 `.filter(|_| shown)`.
  - 판정·인사이트·유효성은 이 값을 읽지 않는다.

- [ ] **Step 4: GREEN 확인** — `cargo nextest run -p handicap-controller --features in-process`, `cargo nextest run -p handicap-verify`. `old_run_bytes_test`와 계단 골든(`testdata/stair_*.json`)이 기대 파일 변경 없이 통과한다.
- [ ] **Step 5: 되돌려 확인** — ① 계단 합의 창을 `[lo, hi]`로 바꾸면 창 테스트가 RED ② `opened_total`이 못 세는 구성원을 무시하면 `null` 테스트가 RED ③ `api/runs.rs`가 `StairInputs.connections`에 늘 `None`을 넘기면 `stair_run_carries_…`가 RED.
- [ ] **Step 6: 커밋** — `feat(controller): 리포트에 새 연결 수를 실음 (connection-mode A2)`

---

### Task 6: UI — 새 키를 읽고 연결 카드의 수를 바꾼다

**Files:**
- Modify: `ui/src/api/schemas.ts`(`StairStepSchema` 136, `ReportSchema` ~1312), `ui/src/components/report/ConnectionCostCard.tsx`, `ui/src/components/report/ReportView.tsx:446`, `ui/src/i18n/ko.ts:2037`
- Test: `ui/src/api/__tests__/connectionStats.test.ts`, `ui/src/api/__tests__/stairSchemas.test.ts`, `ui/src/components/report/__tests__/ConnectionCostCard.test.tsx`, `ReportView.basis.test.tsx`

**Interfaces:**
- Consumes: 리포트의 `connections`·`connections_opened`(Task 5), 기존 `ConnectionModeSchema`
- Produces:
  - `ReportSchema.connections: z.object({ mode: ConnectionModeSchema, opened: z.number().int().nonnegative().nullable() }).strict().optional()`
  - `StairStepSchema.connections_opened: z.number().int().nonnegative().optional()`
  - `ConnectionCostCard` prop `opened?: number | null`

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - 스키마: `connections`가 `{mode:"reuse", opened:7}`·`{mode:"per_iteration", opened:null}`·키 없음 → 통과. `opened` 키가 없는 객체 → 거절. 계단의 `connections_opened: 0`·키 없음 → 통과.
  - 카드(`stats.connections_opened`는 5):
    - `opened={12}` → 머리 문장 「요청을 12개 연결로 처리했어요…」, 숫자 칸 12, 재사용률은 `opened` 없이 그린 것과 같다, 도움말에 새 문장이 있다.
    - `opened={0}` → 0을 보인다.
    - `opened={null}`과 생략 → 5를 보이고 새 문장이 없다.
  - `ReportView`: `connection`과 `connections: {mode:"reuse", opened: 12}`가 든 리포트 → 카드에 12. `connections`만 있고 `connection`이 없는 리포트 → 카드가 없고 화면이 그려진다.

- [ ] **Step 2: RED 확인** — `cd ui && pnpm vitest run src/api src/components/report`.
- [ ] **Step 3: 구현한다.** 카드는 `opened ?? stats.connections_opened`를 두 곳에 쓴다. 도움말 문장은 `ko.ts`에 `connectionOpenedHelp: "재사용률은 본 스텝 요청 기준이고, 새로 연 연결에는 준비 스텝과 배경에서 맺은 연결도 들어 있습니다."`로 더하고, `opened`가 수일 때만 `connectionHelp` 뒤에 붙인다 — 옛 방식으로 센 5에는 이 설명이 맞지 않기 때문이다.
- [ ] **Step 4: GREEN 확인** — `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 연결 카드가 부하기가 센 새 연결 수를 보여 줌 (connection-mode A2)`

---

### Task 7: 라이브 확인·결정 기록

**Files:**
- Modify: `docs/adr/0074-connection-mode.md`, `crates/engine/CLAUDE.md`, `crates/controller/CLAUDE.md`

- [ ] **Step 1: 라이브 확인**(`/live-verify`, 이 워크트리에서 빌드한 바이너리, 전용 포트·DB, 받아들인 연결을 세는 keep-alive 응답기). run마다 리포트의 `connections.opened`와 응답기가 받아들인 수를 나란히 적는다.

  | run | 볼 것 |
  |---|---|
  | 도착률 계단, 이어 쓰기, `measure_phases` 켬 | 두 수가 같다 · 계단마다 `connections_opened`가 있고 합이 `opened` 이하 · **화면에서 리포트가 열리고** 연결 카드가 `opened`를 보인다 |
  | 고정 VU, 반복마다 새 연결, `measure_phases` 끔 | 두 수가 같다 · 화면에서 리포트가 열리고 연결 카드는 없다 |
  | 유지 구간이 있는 run | 두 기준 모두 같은 `connections` · 유지 구간 기준 화면의 카드에 「전체 구간」 표지 |
  | 풀 부하기 둘, 도중에 중단 | 두 수가 같다 |
  | 연결은 받고 답하지 않는 서버, 고정 VU, `--run-startup-grace-seconds` 짧게, HTTP 제한 시간 5초 | run이 끝난다(시작 감시 또는 시간 초과 오류) · 새 연결 수가 저장돼 있다 |
  | 없는 이름의 주소(`http://no-such-host.invalid/`), `measure_phases` 켬·끔 | 전송 실패 종류가 두 run 모두 `dns` · `opened` 0 |

  두 수가 다르면 허용 폭을 두지 말고 멈춰 원인을 찾는다.
- [ ] **Step 2: ADR-0074에 A2를 더한다** — Status에 A2, Decision에 「연결기 층에서 늘 센다 · 따로 난 메시지 · 모든 부하기가 셀 때만 합계」, Considered Options에 `MetricBatch`에 싣는 안을 버린 까닭(시작 감시를 끈다, F15), 측정 절에 Task 2와 Step 1의 숫자와 명령. 마지막 flush 뒤 배경에서 맺어진 연결은 세지 않는다는 한계도 적는다. A1의 「측정하지 않은 것」 중 이번에 잰 것은 지운다.
- [ ] **Step 3: 함정 한 줄씩** — `crates/engine/CLAUDE.md`: 새 초별 값은 드레인 여섯·송신 가드 다섯에 더하고, 주기 flush에서는 집계기 잠금을 얻은 뒤 꺼낸다. `crates/controller/CLAUDE.md`: `ConnectionSeconds`는 `ingest_and_forward`를 지나지 않으며, 합계는 `store::connections::opened_total` 한 곳에서만 낸다.
- [ ] **Step 4: 커밋** — `docs: 새 연결 수 세기의 결정과 측정 결과 (connection-mode A2)`
