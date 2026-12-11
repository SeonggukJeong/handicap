# 부하기 과부하 표시 조각 A1 (재기·보내기·저장) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 부하기가 run 동안 초마다 자기 상태(부하기 처리 지연·CPU·메모리·스왑)를 재서 컨트롤러로 보내고, 컨트롤러가 그것을 저장한다. 판정·API·화면은 이 조각에 없다.

**Architecture:** 워커 크레이트의 새 모듈 `health`가 tokio 작업 하나(5ms 잠들기 지연)와 운영체제 스레드 하나(초당 `sysinfo` 읽기)로 초별 줄을 만들고, 엔진 지표와 따로 난 새 메시지 `WorkerHealth`로 1초마다 보낸다. 컨트롤러는 run의 구성원이 보낸 것만 받아 새 표 둘(초별 상태 · run의 부하기)에 적는다. `MetricBatch`·엔진 크레이트·리포트 JSON은 바뀌지 않는다.

**Tech Stack:** Rust(tokio · prost/tonic · sqlx SQLite) · `sysinfo =0.36.1`(`system` 기능만)

**Spec:** `docs/superpowers/specs/2026-12-12-worker-overload-design.md` — 이 plan은 §5의 R1–R17만 구현한다(R17b 이후는 A2·B).

REVIEW-GATE: APPROVED

## Global Constraints

- 엔진 크레이트(`crates/engine`)와 `ui/`는 한 줄도 바꾸지 않는다. `MetricBatch`는 바꾸지 않는다.
- proto 번호: `WorkerMessage.payload`의 `health = 5`, `Register.reports_health = 8`, `RunAssignment.wants_health = 11`. 기존 칸의 번호·뜻은 그대로.
- `sysinfo`는 `=0.36.1`, `default-features = false`, `features = ["system"]`. 다른 판·다른 기능 금지(워크스페이스 `rust-version = "1.85"`).
- 없는 값은 0이 아니라 「없음」(`None` → DB `NULL`).
- 상태 메시지는 `ingest_and_forward`·`ingest_metrics`를 지나지 않는다(`first_load`·계단 감시·`last_metric_ts`에 닿지 않는다).
- 이 조각은 과부하를 판정하지 않는다. 제품 코드에 판정 상수·판정 함수를 만들지 않는다.
- 낱말(문서·주석·로그의 한글): 「부하기 과부하」·「부하기 처리 지연」. 「밀렸다」류 금지(`docs/dev/working-rules.md` §8).
- 값은 정확하게 — 문서에 ≈·「약」 금지, 숫자마다 그것을 낸 명령을 함께.
- 커밋: `git commit -F <메시지 파일>` 단독 호출(파이프·`&&`·`;` 금지), `--no-verify` 금지, 커밋 전 `git diff --cached --name-only`. cargo 영향 커밋은 수 분 걸린다 — implementer는 FOREGROUND 한 번(timeout 600000ms), 그동안 다른 cargo 금지. 커밋 메시지 끝 줄은 그 세션의 attribution 지시가 주는 `Co-Authored-By:` 줄을 그대로 쓴다.
- 프로세스를 죽일 때는 **내가 띄우며 적어 둔 pid만** 죽인다(`pkill`·`killall`·`kill $(lsof …)` 금지).
- 새 proto 칸 = prost 구조체 리터럴 전수 수정(`..Default::default()`로 덮지 말 것 — 특히 `to_proto_profile`류의 「전 필드 명시」 픽스처).

## Review Focus

1. 컨트롤러 스트림이 run 도중 닫힌다 → 상태 보내기 작업이 끝나고 `HealthTask::finish`가 2초 안에 돌아온다(run 마무리가 멈추지 않는다). — Task 5 `finish_returns_when_stream_closed`
2. PC 시계가 뒤로 간다 → 같은·더 옛 초 번호의 줄을 내지 않는다. — Task 5 `second_clock_never_repeats_or_goes_back`
3. `sysinfo`가 자기 프로세스·값을 못 읽는다 → 그 칸은 `None`, 처리 지연은 그대로 간다. — Task 5 `unreadable_values_are_none_not_zero`
4. 호스트 이름이 255자를 넘거나 여러 바이트 글자다 → 글자 경계에서 255자로 자르고 패닉하지 않는다. — Task 4 `hostname_cut_at_255_chars_on_char_boundary`
5. 구성원이 아닌 부하기·끝난 run·다른 이름을 단 상태 메시지 → DB에 아무것도 쓰지 않고 `first_load`도 그대로. — Task 4 `health_from_non_member_is_dropped`·`health_does_not_cancel_first_load`

---

## File Structure

| 파일 | 일 |
|---|---|
| `crates/proto/proto/coordinator.proto` | 새 메시지 둘 + 칸 셋 |
| `crates/proto/tests/worker_health_test.rs` (새) | 와이어 왕복 |
| `crates/controller/src/store/migrations/0033_run_worker_health.sql` (새) | 표 둘 |
| `crates/controller/src/store/worker_health.rs` (새) | 두 표의 쓰기·읽기 |
| `crates/controller/src/grpc/coordinator/worker_health.rs` (새, `coordinator.rs`의 자식 모듈) | `note_health_sender`·`ingest_health` |
| `crates/controller/src/grpc/coordinator.rs` | 구성원 줄 적기 · `wants_health` · 새 갈래 |
| `crates/worker/src/health/sys.rs` (새) | `sysinfo` 읽기(표준 라이브러리와 `sysinfo`만 쓴다 — R17의 Windows 확인이 이 파일만 떼어 쓴다) |
| `crates/worker/src/health/mod.rs` (새) | 지연 탐침 · 초 번호 · 스레드 · 보내기 |
| `crates/worker/src/lib.rs` | `execute_assignment`에서 시작·마무리 |
| `crates/worker-core/src/client.rs` | `reports_health: true` |
| `crates/controller/tests/worker_health_e2e.rs` (새) | 진짜 부하기로 끝에서 끝까지 |
| `crates/controller/tests/worker_health_report_test.rs` (새) | 두 표에 줄이 있어도 리포트가 그대로인지 |
| `docs/dev/worker-health.md` (새) · `docs/adr/0068-…md` (새) | 문서 |
| `docs/superpowers/specs/2026-12-12-worker-overload-probe/real/` (새) | 원본 CSV · `conditions.py` |

---

### Task 1: 와이어 — 새 메시지와 칸 셋

**Files:**
- Test (새): `crates/proto/tests/worker_health_test.rs`
- Modify: `crates/proto/proto/coordinator.proto`
- Modify: `crates/controller/src/grpc/coordinator.rs` — 스트림 처리기의 `match msg.payload`에는 그 밖 갈래가 없어 새 갈래가 생기면 컴파일이 안 된다. 이 Task에서 `Some(WorkerPayload::Health(_)) => {}`를 `Some(WorkerPayload::Pong(_)) => {}` 곁에 더한다(Task 4가 이 갈래를 바꾼다). 워크스페이스에서 `WorkerPayload`를 빠짐없이 `match`하는 다른 곳도 컴파일러가 가리키는 대로 같은 빈 갈래를 더한다.
- Modify(컴파일러가 가리키는 리터럴 전부): `grep -rn "Register {" crates desktop --include=*.rs` · `grep -rn "RunAssignment {" crates --include=*.rs` 의 결과 가운데 전 필드를 적은 곳

**Interfaces — Produces** (prost가 만드는 이름):

```proto
// WorkerMessage.payload 에 추가
WorkerHealth health = 5;

// Register 에 추가
bool reports_health = 8;   // 부하기 상태(WorkerHealth)를 보낼 줄 안다; false = 옛 부하기

// RunAssignment 에 추가
bool wants_health = 11;    // 컨트롤러가 이 run의 부하기 상태를 받는다; false = 옛 컨트롤러

message WorkerHealthSecond {
  int64 ts_second = 1;                   // 그 초의 unix 초
  uint64 delay_max_us = 2;               // 부하기 처리 지연, 그 초의 최대(µs)
  optional uint32 proc_cpu_permille = 3; // 부하기 CPU, PC 전체 코어에 대한 ‰
  optional uint32 sys_cpu_permille = 4;  // PC 전체 CPU ‰
  optional uint64 proc_mem_bytes = 5;
  optional uint64 used_mem_bytes = 6;    // PC에서 사용 중인 메모리
  optional uint64 swap_used_bytes = 7;
}

message WorkerHealth {
  string run_id = 1;
  string worker_id = 2;
  string hostname = 3;
  uint32 cpu_count = 4;        // 논리 코어 수, 0 = 모름
  uint64 total_mem_bytes = 5;  // PC 전체 메모리, 0 = 모름
  repeated WorkerHealthSecond seconds = 6;
}
```

Rust 쪽 이름: `pb::WorkerHealth`, `pb::WorkerHealthSecond`, `pb::worker_message::Payload::Health`.

- [ ] **Step 1: 실패하는 테스트** — `crates/proto/tests/worker_health_test.rs`(같은 폴더 `run_assignment_env_test.rs`의 import·인코딩 방식을 따른다):
  - `health_round_trips_with_absent_values`: `seconds`에 줄 둘 — 하나는 다섯 `optional` 칸이 모두 `None`, 하나는 `Some(0)`·`Some(1000)`·`Some(u64::MAX)` 등 — 을 `WorkerMessage{payload: Some(Payload::Health(..))}`로 인코딩·디코딩해 `assert_eq!`. `None`과 `Some(0)`이 디코딩 뒤에도 구별되는지 따로 단언.
  - `new_flags_default_to_false`: `Register::default().reports_health == false`, `RunAssignment::default().wants_health == false`.
- [ ] **Step 2:** `cargo nextest run -p handicap-proto --test worker_health_test` → 컴파일 실패(이름 없음). (nextest의 낱말 필터는 테스트 **함수 이름**에만 맞는다 — 파일은 `--test <파일 이름>`으로 고르고, 돌린 테스트 수를 적는다. 이 plan의 모든 실행에 같다.)
- [ ] **Step 3:** proto 수정. `// Single bidi stream:` 머리 주석의 Worker 줄에 `WorkerHealth`를 더한다.
- [ ] **Step 4:** `cargo build --workspace --tests` 가 0 에러가 될 때까지 리터럴을 고친다 — 이 Task에서는 **모두 `false`**(`reports_health: false`, `wants_health: false`). 값을 참으로 바꾸는 것은 Task 3(컨트롤러)·Task 6(부하기)이다. `..Default::default()`를 이미 쓰는 리터럴은 건드리지 않는다.
- [ ] **Step 5:** `cargo nextest run -p handicap-proto` PASS(새 테스트 2개가 돈 것을 확인).
- [ ] **Step 6: Commit** — `feat(worker-overload): 부하기 상태 메시지 와이어 (worker-overload A1)`

---

### Task 2: 컨트롤러 저장 — 마이그레이션 0033과 store

**Files:**
- Create: `crates/controller/src/store/migrations/0033_run_worker_health.sql`, `crates/controller/src/store/worker_health.rs`
- Modify: `crates/controller/src/store/mod.rs`(`pub mod worker_health;` + `MIGRATION_SQL_0033` const + `connect()`의 execute 줄 — 0032 줄 바로 뒤), `crates/controller/src/store/scenarios.rs`(연쇄 삭제 목록 — `"run_jennifer_samples"` 뒤에 두 표)
- Test: `worker_health.rs` 인라인 `#[cfg(test)]`, `crates/controller/tests/scenario_delete_api_test.rs`(두 표를 넣는 줄 `:84` 근처와 목록 `:174` 근처에 함께 추가)

`/new-migration run_worker_health` 스킬로 번호·패턴을 확인한다(`CREATE TABLE IF NOT EXISTS`, const와 execute 둘 다 — `grep -c MIGRATION_SQL_0033 crates/controller/src/store/mod.rs` = 2).

```sql
CREATE TABLE IF NOT EXISTS run_worker_health_seconds (
  run_id TEXT NOT NULL,
  worker_id TEXT NOT NULL,
  ts_second INTEGER NOT NULL,
  delay_max_us INTEGER NOT NULL,
  proc_cpu_permille INTEGER,
  sys_cpu_permille INTEGER,
  proc_mem_bytes INTEGER,
  used_mem_bytes INTEGER,
  swap_used_bytes INTEGER,
  PRIMARY KEY (run_id, worker_id, ts_second)
);
CREATE TABLE IF NOT EXISTS run_workers (
  run_id TEXT NOT NULL,
  worker_id TEXT NOT NULL,
  reports_health INTEGER NOT NULL,
  hostname TEXT,
  cpu_count INTEGER,
  total_mem_bytes INTEGER,
  PRIMARY KEY (run_id, worker_id)
);
```

**Interfaces — Produces** (`crate::store::worker_health`):

```rust
#[derive(Debug, Clone, PartialEq)]
pub struct HealthSecondRow {
    pub worker_id: String,
    pub ts_second: i64,
    pub delay_max_us: i64,
    pub proc_cpu_permille: Option<i64>,
    pub sys_cpu_permille: Option<i64>,
    pub proc_mem_bytes: Option<i64>,
    pub used_mem_bytes: Option<i64>,
    pub swap_used_bytes: Option<i64>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RunWorkerRow {
    pub worker_id: String,
    pub reports_health: bool,
    pub hostname: Option<String>,
    pub cpu_count: Option<i64>,
    pub total_mem_bytes: Option<i64>,
}
/// INSERT OR IGNORE — 다시 와도 첫 줄 유지.
pub async fn insert_run_worker(db: &Db, run_id: &str, worker_id: &str, reports_health: bool) -> sqlx::Result<()>;
/// 줄이 없으면 `reports_health = 1`로 만들고, 있으면 `hostname IS NULL`일 때만 세 칸을 채운다
/// (`reports_health`는 건드리지 않는다).
pub async fn set_worker_host(db: &Db, run_id: &str, worker_id: &str, hostname: &str, cpu_count: i64, total_mem_bytes: i64) -> sqlx::Result<()>;
/// 한 트랜잭션, `ON CONFLICT(run_id,worker_id,ts_second) DO NOTHING`. `rows[i].worker_id`는 읽지 않고 인자를 쓴다.
pub async fn insert_health_seconds(db: &Db, run_id: &str, worker_id: &str, rows: &[HealthSecondRow]) -> sqlx::Result<()>;
/// ORDER BY worker_id, ts_second
pub async fn health_seconds(db: &Db, run_id: &str) -> sqlx::Result<Vec<HealthSecondRow>>;
/// ORDER BY worker_id
pub async fn run_workers(db: &Db, run_id: &str) -> sqlx::Result<Vec<RunWorkerRow>>;
```

본보기: `crates/controller/src/store/open_loop.rs`의 `insert_open_loop_seconds`·`open_loop_seconds`.

- [ ] **Step 1: 실패하는 테스트**(`sqlite::memory:` — `store::connect`):
  - `seconds_keep_first_and_keep_null`: 같은 `(run, worker, ts)`를 값이 다른 두 번 넣으면 첫 값이 남는다. `None` 칸은 읽어도 `None`(0이 아니다), `Some(0)`은 `Some(0)`.
  - `seconds_ordered_by_worker_then_second`: 두 부하기·뒤섞인 초 → 읽은 순서 단언.
  - `run_worker_insert_is_keep_first`: `insert_run_worker(.., false)` 뒤 `(.., true)` → `reports_health == false`.
  - `host_fills_once`: `insert_run_worker(.., true)` → `set_worker_host("a", 12, 100)` → `set_worker_host("b", 1, 1)` → `hostname == Some("a")`, `cpu_count == Some(12)`.
  - `host_creates_row_when_missing`: 줄 없이 `set_worker_host` → 줄이 생기고 `reports_health == true`.
  - `host_does_not_flip_reports_health`: `insert_run_worker(.., false)` → `set_worker_host(..)` → `reports_health == false`.
  - `scenario_delete_api_test.rs`: 두 표에 줄을 넣고 시나리오 삭제 뒤 0줄(기존 표들과 같은 방식).
- [ ] **Step 2:** `cargo nextest run -p handicap-controller store::worker_health` → 실패(모듈 없음).
- [ ] **Step 3:** 마이그레이션·store·목록 구현.
- [ ] **Step 4:** `cargo nextest run -p handicap-controller store::worker_health`(6개) PASS · `cargo nextest run -p handicap-controller --test scenario_delete_api_test` PASS(돌린 수를 적는다). 되돌려 확인: 연쇄 삭제 목록에서 `"run_workers"`를 빼고 `--test scenario_delete_api_test`가 RED인지 보고 되돌린다.
- [ ] **Step 5: Commit** — `feat(worker-overload): 부하기 상태 저장 표 둘 — 마이그레이션 0033 (worker-overload A1)`

---

### Task 3: 컨트롤러 — 구성원 줄 적기와 `wants_health`

**Files:** Modify `crates/controller/src/grpc/coordinator.rs`(+ `pool_register_idle_with` 호출부: `grep -rn "pool_register_idle_with(" crates desktop --include=*.rs` → 2026-12-12에 7줄: `coordinator.rs` 5 · `tests/old_worker_body_basis_test.rs` 2)

**Interfaces**
- Consumes: Task 2 `insert_run_worker`.
- Produces:
  - `PoolEntry.reports_health: bool`(`records_body` 곁, 같은 주석 형식). `pool_register_idle_with(.., records_body: bool, reports_health: bool)` — 인자 하나 추가. 5-인자 `pool_register_idle`은 `true`를 넘긴다(`records_body`와 같은 규칙). 재등록(UPDATE 갈래)에서도 값을 새로 적는다.
  - `async fn pool_reports_health(&self, worker_id: &str) -> bool` — 풀 항목이 없으면 `false`.
  - `pub(crate) async fn note_run_member(&self, run_id: &str, worker_id: &str, reports_health: bool)` — `insert_run_worker`를 부르고 실패는 `warn!`만. **runs·pool 잠금을 쥐지 않은 채** 부른다.
  - `assignment_for`가 만드는 `RunAssignment`의 `wants_health: true`(R11).

**적는 자리 둘**(둘 다 `RegisterOutcome::Assigned`일 때만 — `Resend`·`Reject`·`NoRun`·`Aborted`는 적지 않는다):
1. 스트림 처리기의 run-id `Register` 갈래: `state.register(&reg.run_id, &reg.worker_id, tx.clone())`(`grep -n "\.register(&reg.run_id" coordinator.rs`) 결과가 `Assigned`면 `note_run_member(&reg.run_id, &reg.worker_id, reg.reports_health)`.
2. `assign_pool_workers`: `self.register(run_id, &worker_id, tx.clone())` 결과가 `Assigned`면 `note_run_member(run_id, &worker_id, self.pool_reports_health(&worker_id).await)`.

스트림 처리기의 유휴 `Register` 갈래는 `pool_register_idle_with(.., reg.records_body, reg.reports_health)`.

- [ ] **Step 1: 실패하는 테스트**(`coordinator.rs` 인라인 — 기존 `pool_workers_without_body_lists_only_old_ones`·`reject_old_worker_fails_body_run_only`·`assign_pool_workers_on_aborted_run_releases_reservation` 곁의 픽스처를 쓴다):
  - `assignment_asks_for_health`: `enqueue` + `register` 뒤 `assignment_for(..)`의 `wants_health == true`.
  - `pool_assign_writes_member_rows_with_each_workers_flag`: 풀에 `pool_register_idle_with(.., true, false)`인 `old`와 `(.., true, true)`인 `new`를 두고 run에 배정 → `store::worker_health::run_workers(db, run)` = `[new: true, old: false]`(worker_id 순), 두 줄 모두 `hostname == None`.
  - `stream_register_writes_member_row`: 스트림 처리기를 지나는 테스트(`payload: Some(WorkerPayload::Register(pb::Register {` 를 쓰는 기존 테스트 가운데 `run_id`가 빈 값이 아닌 것의 틀)로 `reports_health: false`인 Register → 그 run의 줄 하나, `reports_health == false`. 같은 틀로 `true` → `true`.
  - `rejected_register_writes_no_member_row`: `expected = 1`인 run에 두 번째 부하기가 Register(= `Reject`) → 줄은 하나뿐.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller --features in-process member_row assignment_asks_for_health` → 실패.
- [ ] **Step 3:** 구현. Task 1에서 `false`로 둔 `wants_health`를 `true`로.
- [ ] **Step 4:** `cargo nextest run -p handicap-controller --features in-process` 전체 PASS(실행한 테스트 수를 적는다). 되돌려 확인: `Assigned` 조건을 빼고 늘 적게 하면 `rejected_register_writes_no_member_row`가 RED인지 보고 되돌린다.
- [ ] **Step 5: Commit** — `feat(worker-overload): run의 부하기 줄 적기 + 배정에 wants_health (worker-overload A1)`

---

### Task 4: 컨트롤러 — 상태 메시지 받기

**Files:**
- Create: `crates/controller/src/grpc/coordinator/worker_health.rs` — **`coordinator.rs`의 자식 모듈**(`coordinator.rs` 안에 `mod worker_health;`). 자식 모듈이라 `CoordinatorState.runs`·`RunWorkers.first_load`·`WorkerEntry` 같은 비공개 칸이 보이고, `coordinator.rs`에 이미 인라인 테스트가 있어 `tdd-guard`가 막지 않는다(`grpc/mod.rs`에는 테스트가 없어 거기에 `mod` 줄을 더하면 막힌다).
- Modify: `crates/controller/src/grpc/coordinator.rs`(Task 1의 빈 `Health` 갈래를 채운다; `WorkerEntry`에 `health_seen: bool`; `mod worker_health;`)

**Interfaces**
- Consumes: Task 2 `set_worker_host`·`insert_health_seconds`·`HealthSecondRow`; `plausible_second(ts, now_s)`; `crate::store::now_ms()`.
- Produces:
  - `CoordinatorState::note_health_sender(&self, run_id: &str, worker_id: &str) -> Option<bool>` — run이 메모리 표에 없거나 그 부하기가 `rw.workers`에 없으면 `None`. 있으면 `Some(first)`: 그 부하기의 `health_seen`이 거짓이었으면 참으로 바꾸고 `true`, 이미 참이면 `false`. **`first_load`·`monitor`를 만지지 않는다.**
  - `pub(crate) async fn ingest_health(state: &CoordinatorState, h: pb::WorkerHealth)`:
    1. `note_health_sender` → `None`이면 `debug!` 한 줄 뒤 끝.
    2. `first`면 `set_worker_host(db, run, worker, &cut_chars(&h.hostname, 255), cpu_count, total_mem)` — `cpu_count`·`total_mem_bytes`는 와이어 0도 그대로 적는다(「모름」의 뜻은 A2가 읽을 때 정한다).
    3. `seconds` 가운데 `plausible_second(ts, now_ms()/1000)`인 것만 `HealthSecondRow`로 바꿔 `insert_health_seconds`. `u64 → i64`는 `i64::try_from(v).unwrap_or(i64::MAX)`, `u32 → i64`는 `i64::from`.
    4. 두 쓰기의 실패는 각각 `warn!`만(run을 막지 않는다, `?` 금지).
  - `fn cut_chars(s: &str, max_chars: usize) -> String` — 글자(`char`) 단위.
  - 스트림 처리기 갈래: 그 스트림이 등록한 이름(`worker_id`)과 `h.worker_id`가 같을 때만 `ingest_health(&state, h).await`, 아니면 `warn!`(지표 배치 갈래와 같은 형식). **`ingest_and_forward`를 부르지 않는다.**

- [ ] **Step 1: 실패하는 테스트**(먼저 `coordinator.rs`의 인라인 `mod tests`에 스트림 갈래 테스트를 쓰고 — 이것이 `tdd-guard`를 연다 — 나머지는 `coordinator/worker_health.rs` 인라인에. `CoordinatorState::new(db)` + `enqueue` + `register`로 구성원을 만든다):
  - `member_health_is_stored`: 줄 둘(하나는 `optional` 다섯이 `None`) → `health_seconds` 두 줄, `None`은 `None`. `run_workers`의 `hostname`·`cpu_count`·`total_mem_bytes`가 채워진다.
  - `host_written_once`: 두 번째 메시지가 다른 호스트 이름을 실어도 첫 값이 남는다.
  - `health_from_non_member_is_dropped`: ① 없는 run ② 그 run의 구성원이 아닌 worker_id → 두 표 모두 0줄.
  - `implausible_second_is_dropped`: `ts_second = now + 86_401`과 `now − 86_401`은 버리고 `now`는 남는다.
  - `hostname_cut_at_255_chars_on_char_boundary`: `"가".repeat(300)` → 저장된 이름의 `chars().count() == 255`, 패닉 없음.
  - `huge_byte_values_clamp`: `used_mem_bytes: Some(u64::MAX)` → `Some(i64::MAX)`.
  - `health_does_not_cancel_first_load`: 상태 메시지를 넣은 뒤 그 run의 `first_load.is_cancelled() == false`.
  - 스트림 갈래(`coordinator.rs` 인라인, Task 3의 스트림 틀): `health_with_other_worker_id_is_dropped` — `w1`으로 등록한 스트림이 `worker_id: "w2"`(w2도 그 run의 구성원)인 상태 메시지를 보내면 0줄. `health_on_registered_stream_is_stored` — 같은 틀에서 `worker_id: "w1"`이면 줄이 저장된다.
  - 옛 부하기 흉내(R14, 같은 스트림 틀): `old_worker_run_has_member_row_and_no_health` — `reports_health: false`로 Register하고 지표 배치만 보낸 뒤 → `run_workers` 한 줄(`reports_health == false`), `health_seconds` 0줄.
  - 리포트가 그대로다(R14, `crates/controller/tests/`의 새 파일 `worker_health_report_test.rs` — `crates/controller/tests/report_test.rs`의 앱 조립·run 시드 방식을 가져온다): `health_rows_do_not_change_the_report` — 지표가 있는 끝난 run의 `GET /api/runs/{id}/report` 본문을 받고, 두 새 표에 그 run의 줄(구성원 줄 하나 + 초별 줄 셋, C·S에 해당할 큰 값 포함)을 넣은 뒤 다시 받아 **바이트가 같다**. (A2가 이 표들을 읽기 시작하면 이 단언을 A2가 의도해서 바꾼다.)
- [ ] **Step 2:** `cargo nextest run -p handicap-controller --features in-process health` → 실패(컴파일). `health_rows_do_not_change_the_report`는 처음부터 통과한다 — 뒤를 지키는 테스트라 되돌려 확인으로 이빨을 본다(Step 4 ③).
- [ ] **Step 3:** 구현. `WorkerEntry {` 리터럴(`register` 안 한 곳 + 테스트)에 `health_seen: false`.
- [ ] **Step 4:** `cargo nextest run -p handicap-controller --features in-process` 전체 PASS. 되돌려 확인 둘: ① `note_health_sender`의 구성원 확인을 빼면 `health_from_non_member_is_dropped`가 RED ② 새 갈래에서 `ingest_and_forward`류로 `first_load.cancel()`을 부르면 `health_does_not_cancel_first_load`가 RED ③ `build_report_for_run`이 돌려주는 값에 `run_workers` 줄 수를 임시로 섞으면(예: `total_requests`에 더하기) `health_rows_do_not_change_the_report`가 RED — 각각 보고 되돌린다.
- [ ] **Step 5: Commit** — `feat(worker-overload): 컨트롤러가 부하기 상태 메시지를 받아 저장 (worker-overload A1)`

---

### Task 5: 부하기 — 상태 재기 모듈

**Files:**
- Modify: `Cargo.toml`(`[workspace.dependencies]`에 `sysinfo = { version = "=0.36.1", default-features = false, features = ["system"] }` — `gethostname` 줄 곁), `crates/worker/Cargo.toml`(`sysinfo.workspace = true`), `crates/worker/src/lib.rs`(`mod health;`)
- Create: `crates/worker/src/health/sys.rs`, `crates/worker/src/health/mod.rs`

`sysinfo` 0.36.1의 호출 모양은 `docs/superpowers/specs/2026-12-12-worker-overload-probe/mem_probe.rs`(같은 판으로 빌드·실행한 프로그램)를 본보기로 한다: `System::new()`(이 판은 `Result`가 아니다) · `refresh_cpu_usage()` · `refresh_memory()` · `refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().with_cpu().with_memory())` · `global_cpu_usage()` · `process(pid).cpu_usage()` · `process(pid).memory()` · `used_memory()` · `used_swap()` · `total_memory()` · `cpus().len()` · `get_current_pid()`. 어긋나면 Context7(`sysinfo`, version `0.36.1`)로 확인한다.

**Interfaces — Produces**

`health/sys.rs`(**`crate::`·`handicap_*`·`tokio`를 쓰지 않는다** — 표준 라이브러리와 `sysinfo`만):

```rust
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SysReading {
    pub proc_cpu_permille: Option<u32>,
    pub sys_cpu_permille: Option<u32>,
    pub proc_mem_bytes: Option<u64>,
    pub used_mem_bytes: Option<u64>,
    pub swap_used_bytes: Option<u64>,
}
pub(crate) trait SysReader: Send {
    /// (논리 코어 수, PC 전체 메모리 바이트) — 못 읽으면 0.
    fn host(&mut self) -> (u32, u64);
    fn read(&mut self) -> SysReading;
}
pub(crate) struct SysinfoReader { /* System, Option<Pid>, 코어 수, 마지막 CPU 갱신 시각 */ }
impl SysinfoReader { pub(crate) fn new() -> Self; }   // 만들 때 CPU와 **자기 프로세스**를 한 번씩 갱신해 둔다(`mem_probe.rs:124–126`처럼 — 안 하면 첫 프로세스 CPU가 「없음」이 아니라 0으로 나온다)
/// % → ‰. 유한하지 않거나 음수면 None, 1000 초과는 1000.
pub(crate) fn permille(pct: f32) -> Option<u32>;
/// 프로세스 CPU %(코어 하나 = 100)와 코어 수 → PC 전체에 대한 ‰. 코어 수 0이면 None.
pub(crate) fn proc_permille(pct: f32, cpu_count: u32) -> Option<u32>;
```

`SysinfoReader::read` 규칙: 앞선 CPU 갱신에서 `sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`이 안 지났으면 두 CPU 칸은 `None`(갱신도 하지 않는다). 자기 pid를 못 얻었거나 `process(pid)`가 `None`이면 `proc_*` 두 칸은 `None`. 메모리·스왑은 `refresh_memory()` 뒤 값 그대로 `Some`.

`health/mod.rs`:

```rust
pub(crate) const PROBE_SLEEP: Duration = Duration::from_millis(5);

/// 5ms 잠들기의 「늦게 깬 시간」을 모은다. 시각은 std::time::Instant.
pub(crate) struct DelayProbe { /* base: Instant, done_max_us: AtomicU64, pending_due_us: AtomicU64(0 = 없음) */ }
impl DelayProbe {
    pub(crate) fn new(base: Instant) -> Self;
    pub(crate) fn sleep_started(&self, due: Instant);
    pub(crate) fn sleep_ended(&self, woke: Instant);   // 순서: ① woke − due(0 미만은 0)를 최대에 합친다 ② 그 뒤에 pending을 지운다
    /// 끝난 잠들기의 최대(읽고 0으로)와, 아직 안 깬 잠들기가 `now`에 이미 늦은 시간 가운데 큰 쪽(µs).
    /// 순서: ① pending을 먼저 읽는다 ② 그 뒤에 끝난 최대를 읽고 0으로. (반대 순서면 초 경계에서 끝난 멈춤이 다음 초의 줄에만 나온다.)
    pub(crate) fn take(&self, now: Instant) -> u64;
}

/// 「같은 초 번호는 한 번만」: 줄의 초 = now_unix_s − 1. 앞서 낸 초보다 클 때만 Some.
pub(crate) struct SecondClock { /* last: Option<i64> */ }
impl SecondClock { pub(crate) fn new() -> Self; pub(crate) fn line_second(&mut self, now_unix_s: i64) -> Option<i64>; }

pub(crate) struct HealthTask { /* stop 송신자, 탐침 작업, 보내기 작업 */ }
pub(crate) fn start(tx: mpsc::Sender<WorkerMessage>, run_id: String, worker_id: String) -> HealthTask;   // SysinfoReader + crate::resolve_hostname()
pub(crate) fn start_with(tx: mpsc::Sender<WorkerMessage>, run_id: String, worker_id: String, hostname: String, reader: Box<dyn SysReader>) -> HealthTask;
impl HealthTask { pub(crate) async fn finish(self); }
```

**움직임(이것이 정해진 것이다)**
- 탐침 작업(tokio): `loop { due = Instant::now() + PROBE_SLEEP; probe.sleep_started(due); tokio::time::sleep(PROBE_SLEEP).await; probe.sleep_ended(Instant::now()); }`.
- 재는 스레드(`std::thread::Builder::new().name("worker-health")`, tokio 밖): 처음에 `reader.host()`를 한 번 읽고, 되풀이 — 다음 unix 초의 경계까지 남은 시간만큼 `stop_rx.recv_timeout(..)`(std `mpsc`); `Timeout`이 아니면 끝. 깨면 `SecondClock::line_second(지금 unix 초)`가 `Some(ts)`일 때만 `{ts, delay: probe.take(Instant::now()), reading: reader.read()}` 한 줄을 tokio `mpsc::unbounded_channel`로 보낸다(초당 한 줄뿐이라 무한 채널). 보내기가 실패하면(받는 쪽이 사라짐) 스레드는 끝난다. 스레드를 못 띄우면 `warn!` 한 줄 뒤 상태 재기 없이 run은 돈다(R4).
- 보내기 작업(tokio): 줄 하나를 받으면 `try_recv`로 쌓인 줄을 더 모아 `WorkerHealth{run_id, worker_id, hostname, cpu_count, total_mem_bytes, seconds}` 하나로 `tx.send`. `send`가 실패(스트림 닫힘)하면 끝. 채널이 닫히면(스레드가 끝남) 끝.
- `finish`: stop 송신자를 버린다 → 탐침 작업 `abort` → 보내기 작업을 `tokio::time::timeout(Duration::from_secs(2), ..)`로 기다린다(남은 줄을 모두 보낸 뒤 돌아온다 — R6). **2초가 지나면 보내기 작업을 `abort`하고 그 핸들을 끝까지 기다린다**(`abort(); let _ = handle.await;` — `tx` 복사본이 `RunStatus`와 `drop(tx)` 전에 사라진다; 떼어 두면 그 작업이 쥔 `tx` 복사본 때문에 부하기의 `drop(tx)`가 gRPC 스트림을 닫지 못한다). 스레드의 `JoinHandle`은 기다리지 않는다.
- `HealthTask`의 칸(stop 송신자·두 작업 핸들)은 `Option<…>`으로 둔다 — `Drop`을 구현한 형은 값으로 받는 `finish(self)`에서 칸을 꺼낼 수 없다(E0509). `finish`는 `take()`로 꺼내 쓰고, `Drop`은 남은 것만 처리한다.
- `impl Drop for HealthTask`: 탐침 작업과 보내기 작업을 둘 다 `abort`하고 stop 송신자를 버린다 — `finish`를 못 부르고 `execute_assignment`의 future가 통째로 버려지는 길(데스크톱 `cancel_and_wait`의 강제 중단, `desktop/src-tauri/src/role.rs`)에서 5ms 탐침이 프로세스가 끝날 때까지 도는 것을 막는다. tokio `JoinHandle`은 버려도 작업이 멈추지 않는다 — 본보기는 `crates/worker-core/src/client.rs`의 `ForwarderTask`.
- 끝나지 않은 초의 줄은 만들지 않는다(「끝난 초만」).

- [ ] **Step 1: 실패하는 테스트**(두 파일의 인라인 `#[cfg(test)]`):
  - `sys.rs`: `permille_rounds_and_clamps`(`0.0→Some(0)`, `97.64→Some(976)`, `100.0→Some(1000)`, `250.0→Some(1000)`, `NaN·−1.0→None`) · `proc_permille_divides_by_core_count`(`1200.0, 12 → Some(1000)`, `600.0, 12 → Some(500)`, `50.0, 0 → None`) · `real_reader_reads_this_machine`(`SysinfoReader::new()` → `host().0 >= 1`·`host().1 > 0`; 250ms 잠든 뒤 `read()`의 `used_mem_bytes`·`proc_mem_bytes`가 `Some(> 0)`, `sys_cpu_permille`가 `Some(<= 1000)`) · `cpu_is_none_before_minimum_interval`(`new()` 직후 바로 `read()` → 두 CPU 칸 `None`, 메모리 칸은 `Some`).
  - `mod.rs`:
    - `probe_reports_finished_lateness_once`: `sleep_started(base+5ms)`·`sleep_ended(base+12ms)` → `take(base+12ms) == 7_000`, 곧바로 다시 `take == 0`.
    - `probe_reports_pending_lateness_while_still_asleep`: `sleep_started(base+5ms)` 뒤 `take(base+305ms) == 300_000`; 그 뒤 `sleep_ended(base+405ms)` → `take == 400_000`.
    - `probe_on_time_is_zero`: `sleep_started(base+5ms)`·`take(base+3ms) == 0`.
    - `second_clock_never_repeats_or_goes_back`: `line_second(100)=Some(99)`, `(100)=None`, `(101)=Some(100)`, `(99)=None`, `(105)=Some(104)`.
    - `unreadable_values_are_none_not_zero`(`#[tokio::test(flavor = "multi_thread")]`): 모든 칸이 `None`인 가짜 `SysReader`로 `start_with` → 2,300ms 뒤 `finish` → 받은 `WorkerHealth`의 줄이 1개 이상, 모든 줄의 다섯 칸이 `None`, `ts_second`가 엄격히 늘고, `hostname`·`cpu_count`·`total_mem_bytes`가 가짜 값과 같다.
    - `finish_sends_everything_then_stops`: 위와 같이 돌린 뒤 `finish` 뒤에는 채널에 새 메시지가 오지 않는다(1,100ms 기다려 — 초 경계를 반드시 하나 넘긴다 — `try_recv`가 `Empty`/`Disconnected`).
    - `drop_without_finish_stops_the_probe`: `start_with` 뒤 `HealthTask`를 그냥 버린다 → 탐침 작업의 `JoinHandle`(테스트용으로 `HealthTask`가 `AbortHandle`을 내주는 `#[cfg(test)]` 접근자)이 100ms 안에 `is_finished()`.
    - `finish_times_out_on_full_stream_and_releases_it`: 용량 1인 채널을 아무도 읽지 않게 두고(`rx`는 쥐고만 있는다) 3,300ms 돌린 뒤 `finish` → 2,500ms 안에 돌아오고, **돌아온 바로 뒤(아무것도 읽기 전) `rx.sender_strong_count() == 1`**(테스트가 쥔 `tx` 하나만 남았다 — `abort`가 없으면 보내기 작업이 `send`에 멈춘 채 복사본을 쥐고 있어 2다; 이 단언이 `abort`를 지킨다), 그리고 테스트가 쥔 `tx` 원본을 버린 뒤 `tokio::time::timeout(Duration::from_secs(2), async { while rx.recv().await.is_some() {} })`가 `Ok(())`다(= `recv()`가 `None`에 닿았다 — 보내기 작업이 `tx` 복사본을 쥔 채 남지 않았다; 시간 제한이 없으면 회귀 때 테스트가 실패하지 않고 멈춘다). 되돌려 확인: `finish`의 `abort`를 빼면 이 테스트가 RED(`sender_strong_count`가 2)인지 본다.
    - `finish_returns_when_stream_closed`: 받는 쪽(`rx`)을 먼저 버리고 1,200ms 뒤 `finish` → 2,500ms 안에 돌아온다.
- [ ] **Step 2:** `cargo nextest run -p handicap-worker health` → 실패(모듈 없음).
- [ ] **Step 3:** 구현. 이 Task에서는 `start`를 부르는 곳이 없다 — `-D warnings`의 dead_code를 피하려고 `allow`를 달지 말고, **Task 6을 같은 커밋으로 접는다**(Step 5 없이 Task 6으로 넘어간다).
- [ ] **Step 4:** `cargo nextest run -p handicap-worker health` PASS(3번 돌려 모두 PASS — 실시간 테스트라 흔들림을 본다).

---

### Task 6: 부하기 — run에서 보내기 + 끝에서 끝까지

**Files:**
- Modify: `crates/worker/src/lib.rs`(`execute_assignment` — `grep -n "^async fn execute_assignment" crates/worker/src/lib.rs`), `crates/worker-core/src/client.rs`(Register를 만드는 함수의 `reports_health: true` + 그 곁 테스트 `register_says_it_records_body`의 짝)
- Create: `crates/controller/tests/worker_health_e2e.rs`

**Interfaces — Consumes:** Task 5 `health::start`·`HealthTask::finish`; Task 1 `assignment.wants_health`.

**넣는 자리**
- 시작: `execute_assignment`에서 `?`로 빠져나갈 수 있는 준비(시나리오 파싱·데이터셋 받기)가 모두 끝난 뒤, `let (win_tx, mut win_rx) = mpsc::channel::<MetricFlush>(32);` 바로 앞 — `let health = assignment_wants_health.then(|| health::start(tx.clone(), run_id.clone(), worker_id.clone()));`(`assignment`가 그 전에 옮겨졌으면 함수 머리에서 `wants_health`를 미리 꺼내 둔다). 엔진 시작 전이다(R1).
- 마무리: `forwarder.await.ok();` 바로 뒤, `RunStatus`를 만들기 전 — `if let Some(h) = health { h.finish().await; }`(R6).
- `wants_health`가 거짓이면 아무것도 띄우지 않는다(R7).

- [ ] **Step 1: 실패하는 테스트**
  - `crates/worker-core/src/client.rs`: `register_says_it_reports_health` — Register의 `reports_health == true`.
  - `crates/controller/tests/worker_health_e2e.rs` — `tests/multi_worker_fanout_e2e.rs`의 도우미(`worker_bin_path`·응답기·앱 조립)와 `two_worker_fanout_completes`의 틀을 가져온다. run 길이는 6초.
    - `single_worker_run_stores_health_rows`: 끝난 뒤 `store::worker_health::health_seconds(db, run)` — 줄 수 ≥ 4(= 6 − 2), `ts_second`가 엄격히 늘고(같은 초 두 번 없음), `sys_cpu_permille`가 `Some`인 줄이 하나 이상, 모든 `delay_max_us >= 0`. `run_workers` 한 줄: `reports_health == true`, `hostname.is_some()`, `cpu_count >= Some(1)`, `total_mem_bytes > Some(0)`.
    - `two_worker_run_stores_rows_for_both`: 부하기 2대(그 파일의 용량 시드 방식) → 두 worker_id 모두 줄 ≥ 4, `run_workers` 두 줄 모두 `reports_health == true`.
- [ ] **Step 2:** `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --test worker_health_e2e` → 실패(줄 0). 돌린 테스트 수 2를 확인한다.
- [ ] **Step 3:** 구현.
- [ ] **Step 4:** `cargo build -p handicap-worker` → `cargo nextest run -p handicap-controller --test worker_health_e2e` PASS(2개), `cargo nextest run -p handicap-worker` PASS. 되돌려 확인 둘: ① `health::start` 줄을 빼면 `single_worker_run_stores_health_rows`가 RED ② `h.finish().await`를 `RunStatus` 보내기 뒤로 옮기면 — 결과를 적는다(RED가 아니면 「마무리 순서를 e2e가 못 잡는다」고 리포트에 사실대로 적고 순서는 코드 리뷰가 본다) — 각각 되돌린다.
- [ ] **Step 5:** `cargo build --workspace --tests` · `cargo clippy --workspace --all-targets -- -D warnings` 0 경고.
- [ ] **Step 6: Commit**(Task 5 + 6 한 커밋) — `feat(worker-overload): 부하기가 초마다 자기 상태를 재서 보낸다 (worker-overload A1)`

---

### Task 7: 빌드 확인(R17)

코드 변화 없음(lockfile 제외). 결과는 Task 9의 `docs/dev/worker-health.md` 「빌드 확인」 절에 **돌린 명령·끝 줄·날짜**로 적는다. 못 돌린 것은 「못 했다」 + 까닭.

- [ ] **Step 1:** `cargo build --workspace` · `cargo build -p handicap-controller --features bundle --bin controller`(`ui/dist`가 없으면 먼저 `just ui-build`).
- [ ] **Step 2:** 데스크톱: `desktop/src-tauri`에서 `cargo build`(자체 lockfile — `desktop/CLAUDE.md`를 먼저 읽는다). 바뀐 `desktop/src-tauri/Cargo.lock`은 커밋 대상이다. `sysinfo`가 끌고 온 `windows`·`libc` 판을 `cargo tree -i sysinfo`·`cargo tree -p sysinfo`로 적는다.
- [ ] **Step 3:** TUI: `scripts/tui-linux-build.sh` → `scripts/tui-linux-gates.sh`(zig·cargo-zigbuild가 이 맥에 없으면 깔지 말고 「못 했다」로 적는다 — CI의 `linux-tui` 잡이 릴리즈 때 본다).
- [ ] **Step 4:** Windows 타깃: 워커 크레이트로는 못 한다(spec R17 — `ring`의 C 빌드). 스크래치 폴더에 `sysinfo = { version = "=0.36.1", default-features = false, features = ["system"] }`만 든 크레이트(`edition = "2024"`)를 만들고 `src/lib.rs`에 `#[path = "<워크트리 절대경로>/crates/worker/src/health/sys.rs"] mod sys;`를 두어 `CARGO_TARGET_DIR=<스크래치 절대경로>/target cargo check --target x86_64-pc-windows-msvc`. (`sys.rs`가 `pub(crate)`만 내보내 쓰이지 않는다는 경고는 실패가 아니다 — 에러 0이 통과.) `rustup target list --installed`에 그 타깃이 없으면 「못 했다」. 문서에는 「`sys.rs` 한 파일만 그 타깃으로 확인했다 — spec R17이 말한 모듈 전체 + tokio보다 좁다(`health/mod.rs`는 `handicap_proto`를 써서 떼어 낼 수 없다; tokio가 그 타깃에서 빌드되는 것은 시험 측정 프로그램으로 2026-12-12에 확인)」라고 적는다.
- [ ] **Step 5: Commit**(lockfile이 바뀌었을 때만) — `chore(worker-overload): 데스크톱 lockfile에 sysinfo (worker-overload A1)`

---

### Task 8: 진짜 부하기로 원본 값 모으기(R15) + 성능(R16)

제품 코드 변화 없음. 산출물: `docs/superpowers/specs/2026-12-12-worker-overload-probe/real/`의 CSV 여섯 + `conditions.py` + `README.md`(돌린 명령·VU 수·pid를 적은 방법).

**준비**
- `cargo build --release -p handicap-worker -p handicap-controller --bin controller --bin worker`가 안 맞으면 두 번에 나눠 빌드한다. 컨트롤러는 워크트리 자체 바이너리로, DB는 스크래치 폴더, 포트는 `lsof`로 빈 것을 **읽고** 정한다(루트 `CLAUDE.md` 「로컬 dev 실행 함정」, `docs/dev/live-verify-backend.md`). `--worker-bin`은 release 워커.
- 응답기는 keep-alive여야 한다 — `python3 .claude/skills/live-verify/responder.py <포트> 5`(`scripts/bench-throughput.sh:26`의 주석이 가리키는 것). 띄운 프로세스마다 pid를 파일에 적고, 끝나면 그 pid만 죽인다.
- 측정 중에는 이 맥에서 다른 무거운 일을 돌리지 않는다. 노트북이 잠든 구간을 걸쳤는지 `pmset -g log`로 본다(걸쳤으면 다시).

**상황(①–⑤는 60초, ⑥은 300초)** — VU 수는 미리 정하지 않고 아래 조건이 맞는 값을 찾아 **찾은 값을 적는다**:
1. `idle` — VU 2, think 200ms.
2. `half` — 그 run의 `proc_cpu_permille` 중앙값이 400–600인 VU 수(think 없음).
3. `ext` — ①과 같은 부하 + `yes > /dev/null`을 논리 코어 수만큼(pid 기록).
4. `self` — `sys_cpu_permille` 중앙값이 900 이상이 되는 VU 수(think 없음). 못 닿으면 닿은 최댓값과 VU 수를 적는다.
5. `mem` — ①과 같은 부하 + `mem_probe`(probe 폴더의 `mem_probe.rs`·`deps-0.36.1.txt`로 스크래치 크레이트를 만들어 빌드). 인자는 `mem_probe <max_gb> <stop_swap_gb> <hold_secs>` = `44 <시작 직전 스왑 사용량(GB) + 3.0> 15`(둘째 인자는 **절대값**이라 지금의 스왑을 `sysctl vm.swapusage`로 읽어 3.0을 더한다 — 이미 그 값을 넘겨 있으면 곧바로 멈춰 압력이 생기지 않는다). run을 시작하고 10초 뒤에 띄운다(pid 기록). **PC가 수십 초 느려지고 스왑이 3GB 는다 — 맨 마지막에 돌린다. 사용자가 자리에 있으면 시작 전에 알리고, 없으면 이 한도 그대로 돌린다**(사용자 2026-12-12: 「메모리 부족 체크해도 되고」).
6. `quiet300` — ①과 같은 부하로 300초.

**뜨기**: run마다 `sqlite3 -header -csv <DB> "SELECT worker_id,ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,proc_mem_bytes,used_mem_bytes,swap_used_bytes FROM run_worker_health_seconds WHERE run_id='<id>' ORDER BY worker_id,ts_second"` → `real/<상황>.csv`. worker_id는 그대로 두되 CSV에 호스트 이름·사용자 이름·홈 경로가 없는지 `grep`으로 확인한다(저장소는 PUBLIC).

**`real/conditions.py`**(표준 라이브러리만, `python3 -I real/conditions.py`): 폴더의 CSV마다 한 줄 — 줄 수 · C인 줄 수(`sys_cpu_permille >= 900`) · S인 줄 수(`delay_max_us >= 50000`) · M인 줄 수(그 줄의 `[t, t+10]` 스왑 최대 − `[t−10, t]` 스왑 최소 ≥ 67108864, 빈 값은 건너뜀) · `delay_max_us`의 중앙값·최대 · `proc_cpu_permille`·`sys_cpu_permille`의 중앙값 · 스왑의 (최대 − 최소). 기준값 셋은 spec §4.1에서 **이 스크립트 안에 상수로** 적는다(제품 코드에는 없다).

- [ ] **Step 1:** 준비 + 상황 ①–④·⑥ 실행·CSV 저장.
- [ ] **Step 2:** 상황 ⑤ 실행·CSV 저장. 끝난 뒤 적어 둔 pid가 모두 사라졌는지 확인.
- [ ] **Step 3:** `conditions.py` 작성·실행, 출력을 `real/README.md`와 `docs/dev/worker-health.md` 「진짜 부하기로 잰 값」 표에 옮긴다. **값이 spec §4.1의 틈과 어긋나 보여도 고치지 않는다** — 표에 사실대로 적고, 어긋난 줄에 「A2의 plan이 읽을 것」이라고 표시한다.
- [ ] **Step 4:** `/perf-ab master`(스킬 문서대로) — 요청당 부하기 CPU의 판정과 숫자를 적는다. 한가한 run(①)의 `proc_cpu_permille` 중앙값도 「상태 재기를 켠 한가한 부하기의 CPU」로 적는다. 스킬의 판정 폭을 벗어나면 덮지 말고 멈춰 보고한다.
- [ ] **Step 5: Commit**(docs-only) — `docs(worker-overload): 진짜 부하기로 잰 원본 값 + 성능 비교 (worker-overload A1)`

---

### Task 9: 문서

**Files:** Create `docs/dev/worker-health.md`, `docs/adr/0068-worker-health-measurement.md`(MADR — `docs/adr/0067-latency-basis-header-body.md`의 틀). Modify 루트 `CLAUDE.md`(ADR 인덱스 한 줄), `crates/controller/CLAUDE.md`·`crates/worker-core/CLAUDE.md`(구현 중 배운 함정이 있을 때만, 한 줄씩).

- `docs/dev/worker-health.md` 절: 무엇을 재나(칸 일곱과 단위) · 어떻게 재나(5ms 잠들기 · 초당 한 번 · tokio 밖 스레드) · 어디에 저장되나(표 둘, 값이 없으면 NULL) · 옛 부하기·옛 컨트롤러와 섞였을 때(`reports_health`·`wants_health`) · 빌드 확인(Task 7) · 진짜 부하기로 잰 값(Task 8) · 알려진 한계(spec §7을 옮긴다 — 「Windows·Linux에서는 실측하지 않았다」 포함) · **아직 없는 것**(판정·API·화면 = A2·B).
- ADR-0068: 결정 = 부하기 상태를 엔진 지표와 따로 난 메시지로 초마다 보내고 컨트롤러가 판정한다(판정 기준은 A2에서 이 ADR에 덧붙인다). 버린 것 = spec §9.
- 마무리 기록(`/finish-slice`가 쓰는 것)에 넣을 것 — roadmap §B132(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1로 다시 확인): spec §8의 여덟 가지 사용자 확인 대기, spec §3의 「하지 않는다」 다섯, A2·B가 남았다는 것, Task 7·8에서 「못 했다」로 남은 것.

- [ ] **Step 1:** 문서 작성. 숫자는 모두 Task 7·8의 출력에서 옮기고 명령을 곁에 적는다.
- [ ] **Step 2:** `just doc-budget` — WARN/FAIL이면 루트 `CLAUDE.md`에 더한 것을 줄인다.
- [ ] **Step 3: Commit**(docs-only) — `docs(worker-overload): 부하기 상태 측정 문서 + ADR-0068 (worker-overload A1)`

---

## 이 plan 뒤에 (파이프라인 4–6단계 — 생략 금지)

1. 최종 리뷰 `handicap-reviewer`(초점: 새 proto 칸의 리터럴 전수 · 상태 메시지가 `first_load`·계단 감시에 닿지 않는가 · `finish`가 `RunStatus` 앞인가 · 풀/데스크톱 「이 PC」 부하기 경로에서도 구성원 줄이 적히는가).
2. `security-reviewer` — 호스트 이름이 새로 DB에 저장된다(spec §6). `finish-slice` §0의 grep이 N/A를 내도 돌린다.
3. 라이브 검증(`/live-verify`): 워크트리 자체 바이너리로 run 하나 → 두 표에 줄이 있고 리포트 화면이 이 기능 전과 같이 열린다. 풀 모드(`--worker-mode pool`)로도 run 하나 → `run_workers` 줄의 `reports_health = 1`.
4. **머지하지 않는다.** 사용자가 자리에 없으면 여기서 멈추고 보고한다(머지는 사용자 승인). A2의 plan은 Task 8의 표를 읽고 새로 쓴다.
