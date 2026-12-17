# 보고 늦음 (usage-fixes 2c) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 한 부하기의 보고가 늦어도 실행 중 그래프가 거짓으로 떨어지지 않게 하고(3초 기다림 → 그 뒤 노란 구간 + 어느 PC인지), 중단·실패한 run의 리포트가 마지막 보고까지 스스로 채워지게 한다.

**Architecture:** 엔진 플러셔가 「몇 초까지 다 보냈음」을 지표와 같은 길로 내보내고, 부하기가 지표 묶음 뒤에 `ReportedThrough` 메시지로 보낸다. 컨트롤러는 부하기마다 그 값을 메모리에 두고 순수 함수 `live_edge`로 「다 온 초·그릴 수 있는 초·늦은 부하기」를 계산해 `GET …/metrics`에 싣는다. run이 중단·실패로 메모리 표를 떠날 때 끝나지 않은 부하기를 「남은 보고」로 옮겨 두고 run·리포트 응답에 싣고, 화면은 그 값이 비면 한 번 다시 읽는다.

**Tech Stack:** Rust(tonic/prost, tokio, axum, sqlx SQLite), TypeScript/React(React Query 5.100.14, Zod, recharts 2.15.4, vitest/RTL, Tailwind).

**Spec:** `docs/superpowers/specs/2026-12-17-usage-fixes-2c-design.md`(US1–US5, R1–R9, 「한계」·「검증」 — 사용자 승인 2026-12-17). 시각 기준 목업: `docs/superpowers/mockups/2026-12-17-late-report-edge.html` **안 B** + 「중단·실패한 run의 리포트」(그린 그대로). 측정 도구: `docs/superpowers/specs/2026-12-17-late-report-tools/README.md`.

## Global Constraints

- 와이어: `WorkerMessage.reported_through = 6`, `message ReportedThrough { string run_id = 1; string worker_id = 2; int64 through_second = 3; }`, `Register.reports_through = 10`(bool), `RunAssignment.wants_reported_through = 13`(bool). `through_second`는 그 초를 **포함**한다.
- `LATE_WAIT_S = 3`. `cutoff = now_s − 1 − LATE_WAIT_S`, `shown_through = max(complete_through, cutoff)`, 늦음 = `through < cutoff`, `caught_up` = 보고 중인 모든 부하기의 `through ≥ now_s − 3`.
- 남은 보고의 상한: run 행의 `ended_at`에서 `60_000` ms. 옮긴 줄의 메모리 정리는 옮긴 시각에서 60초(새 줄을 넣을 때만, 타이머 없음).
- DB 스키마·저장되는 값·판정·리포트 계산은 바뀌지 않는다. migration 없음.
- 신호는 `first_load`(시작 감시)·계단 감시·`last_metric_ts`·DB 쓰기 길에 닿지 않는다.
- `runs`/`pool` 잠금을 쥔 채 DB를 부르지 않는다. 잠금 순서는 `runs` → `draining`(std `Mutex`, `.await` 없이 짧게)뿐 — 거꾸로 잡지 않는다.
- 응답 키는 값이 없으면 생략(`skip_serializing_if`) → UI Zod `.optional()`. `number`·`hostname`은 늘 싣되 null 가능 → `.nullable()`.
- UI 문구는 `ko.ts` 경유(ADR-0035), 아래 표 글자 그대로. 늦은 부하기가 없으면 실행 중 그래프의 DOM은 지금과 같다. 리포트 화면의 `TimeSeriesChart` 모양도 그대로.
- 커밋: `git commit -F <파일>`(끝에 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`), 파이프·`--no-verify` 금지, 단일 foreground 호출(600000 ms) 뒤 `git log -1`. 의도적으로 바꾼 기존 테스트는 커밋 메시지에 「의도적 변경」으로 이름을 적는다.

### 문구 표 (`ko.runDetail`)

| 키 | 글자 |
|---|---|
| `lateReportHead(n)` | `부하기 ${n}대 보고 늦음` |
| `lateReportSub` | `노란 구간은 아직 다 오지 않은 값이라 실제보다 낮게 보입니다. 보고가 오면 사라집니다.` |
| `pendingReportHead(n)` | `부하기 ${n}대의 마지막 보고를 받는 중` |
| `pendingReportSub` | `다 받으면 아래 값이 한 번 갱신됩니다.` |
| `pendingReportReading` | `마지막 보고까지 넣은 값을 읽는 중` |
| `pendingReportFailed` | `마지막 보고까지 넣은 값을 읽지 못했습니다. 아래는 그 전까지의 값입니다. 화면을 새로고침해 주세요.` |
| `workerNamesMore(n)` | ` 외 ${n}대`(앞 빈칸 포함) |

이름 줄 = 굵은 머리 + ` — ` + 이름. 이름은 `workerLabel(number − 1, hostname)`(예: `부하기 3 · QA-PC-07`), `number`가 null이면 `worker_id`, 둘까지 `, `로 잇고 나머지는 `workerNamesMore`.

## Review Focus

1. **등록만 하고 아직 부하를 시작하지 않은 부하기**(큰 데이터셋을 읽는 중)가 섞인 run — 「늦음」으로 나오면 안 되고, 먼저 시작한 부하기의 그래프는 그려져야 한다 → Task 3 `unsignalled_worker_is_excluded`.
2. **시작하자마자 멈춘 부하기** — 신호만 오고 지표가 0이면 시작 감시가 지금처럼 run을 실패시켜야 한다(신호가 감시를 끄면 안 됨) → Task 3 `signal_alone_does_not_cancel_first_load`.
3. **중단 직후 화면을 떠나 비교 화면을 열거나 다른 run에 다녀옴** — 덜 찬 리포트가 새로고침 전까지 남으면 안 된다 → Task 6 `compare_refetches_partial_report`·`returning_to_run_refetches_partial_report`.
4. **풀 부하기가 run 도중 연결이 끊겼다 같은 이름으로 다시 붙음** — 「마지막 보고를 받는 중」에 계속 남거나, 옛 스트림이 늦게 닫히며 새 run의 줄을 지우면 안 된다 → Task 4 `reregistered_worker_leaves_pending`·`late_close_of_old_stream_keeps_other_run`.
5. **리포트 다시 읽기가 계속 실패하거나 서버 답이 엇갈림** — 무거운 리포트를 쉬지 않고 부르면 안 된다 → Task 6 `failed_refetch_stops`·`report_key_persisting_is_paced`.

REVIEW-GATE: APPROVED

---

### Task 1: 엔진 — 플러셔가 「몇 초까지 다 냈는지」를 싣는다 (R2)

**Files:**
- Create: `crates/engine/src/flush_progress.rs`
- Modify: `crates/engine/src/lib.rs`(`mod flush_progress;` — 비공개)
- Modify: `crates/engine/src/runner.rs`(`MetricFlush` :127에 칸, 플러셔 셋 :238·:1412·:2108, 마지막 flush 셋 :436·:1639·:2405에 `None`)
- Modify: `crates/worker/src/lib.rs:1102`(`empty_flush()`에 `reported_through_second: None`)
- Modify(의도적 변경): `crates/engine/tests/closed_loop_ramp_flush.rs:69-76`
- Test: `flush_progress.rs` 인라인, `crates/engine/tests/reported_through.rs`(새)

**Interfaces:**
- Produces: `MetricFlush.reported_through_second: Option<i64>` — `Some(t)`: `t`초까지(포함)의 창·open-loop 초는 이 flush와 그 앞 flush에 모두 들었다(예외: 실행 끝에서 남은 값을 꺼낸 뒤 보내기 전에 플러셔가 한 번 더 돌면, 바로 이어 오는 마지막 flush에 `t` 이하 초가 들 수 있다 — 이 예외를 칸 주석에 적는다). 실행이 끝날 때 보내는 마지막 flush의 값은 `None`이고, 고정 VU·VU 곡선은 남은 값이 없으면 그 flush 자체를 보내지 않는다(:425·:1627 조건 — 그대로 둔다).
- Produces(crate 안): `pub(crate) struct FlushProgress { sent: Option<i64> }`(`Default`), `pub(crate) fn advance(&mut self, now_s: i64) -> Option<i64>` — `now_s.saturating_sub(1)`이 `sent`보다 크면(또는 `sent`가 `None`) 기억하고 `Some`, 아니면 `None`. 세 플러셔가 이 하나를 쓴다.

- [ ] **Step 1: 실패하는 단위 테스트**(`flush_progress.rs` 인라인): `advance_is_strictly_increasing` — `advance(100)` → `Some(99)`, `advance(100)` → `None`, `advance(99)` → `None`, `advance(103)` → `Some(102)`; `advance_saturates` — `advance(i64::MIN)` 패닉 없음.
- [ ] **Step 2: 실패하는 통합 테스트**(`tests/reported_through.rs`; wiremock·`plan` 도우미는 `closed_loop_ramp_flush.rs`·`open_loop_seconds.rs`·`vu_curve.rs` 선례). 공통 단언 `assert_signal_contract(flushes)`: ① `Some` 값은 순서대로 강하게 커짐 ② `Some(S)`가 든 flush **뒤의** 모든 flush에서 `windows[*].ts_second > S`, `open_loop_seconds[*].ts_second > S`(맨 마지막 flush는 위 예외 때문에 뺀다) ③ 첫 flush의 값은 `Some`.
  - `closed_loop_signals_seconds_without_requests`: VU 1, 응답 즉시, 생각 시간 3000 ms 고정, 7초 → 공통 단언 + 받은 `Some` 값들이 **연속한 초**(이웃 차이 모두 1 이하는 부하 걸린 CI에서 흔들리므로 「개수 ≥ 5」와 「창이 없는 flush 가운데 `Some`이 있음」으로).
  - `open_loop_signal_contract`: `target_rps` 20, 4초 — 마지막 flush의 값이 `None`인 것도 본다(open-loop만 마지막 flush를 늘 보낸다, :2405). `vu_curve_signal_contract`: `vu_stages [{target: 4, duration: 3s}]`. 둘 다 공통 단언.
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-engine -E 'test(advance_) + test(signal)'` → 컴파일 오류.
- [ ] **Step 4: 구현** — 각 플러셔 루프 앞에 `let mut progress = FlushProgress::default();`, drain한 **뒤** `let reported = progress.advance(now_s);`(`now_s`는 drain에 쓴 바로 그 값), 보내는 조건에 `|| reported.is_some()`을 더하고 칸에 싣는다. 나머지 칸(특히 `open_loop_started_at_ms`)은 지금 그대로. `debug!("flushing windows")`는 값이 있을 때만 남긴다.
- [ ] **Step 5: 의도적 변경** — `closed_loop_ramp_flush.rs`: 창이 빈 flush는 건너뛰며 **창이 든 첫 flush**를 찾고, `started`부터 그때까지가 2500 ms 미만인지 본다(시간 기준·한도 그대로).
- [ ] **Step 6: GREEN** — `cargo nextest run -p handicap-engine -p handicap-worker`. 위 하나 말고 깨진 기존 시험이 있으면 **고치지 말고 멈춰 보고**한다(빈 flush가 깨뜨린 가정을 먼저 본다).
- [ ] **Step 7: 되돌려 확인** — ① `advance`의 `now_s − 1`을 `now_s`로 → 단위 시험 RED + `open_loop_signal_contract` ② RED ② VU 곡선 플러셔만 `reported`를 `None`으로 → `vu_curve_signal_contract` ③ RED. 각각 원복.
- [ ] **Step 8: 커밋** — `feat(engine): 플러셔가 어느 초까지 냈는지 싣기 (usage-fixes 2c)`. `cargo clippy --workspace --all-targets -- -D warnings` 먼저.

### Task 2: 와이어 + 부하기가 신호를 보낸다 (R1·R3)

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(위 세 칸과 메시지 — 주석 한 줄씩)
- Modify: `crates/worker-core/src/client.rs:193`(`reports_through: true`, 인라인 시험은 `:774` `register_message_applies_clock_offset` 옆)
- Modify: `crates/worker/src/lib.rs`(forwarder :280)
- Modify: `crates/controller/src/grpc/coordinator.rs`(`RunAssignment {` :1362에 `wants_reported_through: false` — Task 3이 `true`로; 메시지 갈래에 `Some(WorkerPayload::ReportedThrough(_)) => {}` — Task 3이 채움; 테스트의 `pb::Register {` 리터럴에 `reports_through: false`)
- Modify: `crates/controller/tests/{pool_register_ping_test,pool_control_across_runs_test,clock_offset_stream_test}.rs`(`Register` 리터럴), `crates/proto/tests/run_assignment_env_test.rs`(`RunAssignment` 리터럴)
- Test: `worker/src/lib.rs` 인라인, `run_assignment_env_test.rs`, `client.rs` 인라인

**Interfaces:**
- Consumes: Task 1 `MetricFlush.reported_through_second`.
- Produces: `pb::ReportedThrough`, `pb::Register.reports_through`, `pb::RunAssignment.wants_reported_through`, `fn flush_to_messages(flush: MetricFlush, run_id: &str, worker_id: &str, wants_reported_through: bool) -> Vec<WorkerMessage>`(0–2개: 묶음이 있으면 먼저, 그다음 신호). `flush_to_batch`의 본문과 빈 묶음 조건은 그대로.

- [ ] **Step 1: 실패하는 테스트**
  - `flush_messages_batch_then_signal`: 창 하나 + `Some(41)` + wants → `[MetricBatch, ReportedThrough{run_id:"r", worker_id:"w", through_second:41}]`.
  - `empty_flush_with_signal_sends_signal_only`: 빈 flush + `Some(41)`(+`open_loop_started_at_ms: Some(1)`) + wants → 신호 하나뿐.
  - `signal_is_not_sent_when_not_wanted`: 창 + `Some(41)` + `false` → 묶음 하나; 빈 flush + `Some(41)` + `false` → 0개.
  - `register_message_reports_through`: `reports_through == true`.
  - `wants_reported_through_defaults_false`: 칸 없는 옛 바이트 → `false`, `true`는 encode→decode 그대로.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-proto -p handicap-worker -p handicap-worker-core` → 컴파일 오류.
- [ ] **Step 3: 구현** — forwarder는 `flush_to_messages`의 메시지를 차례로 `tx_metric`에 보내고, 하나라도 실패하면 지금과 같은 `debug!` 뒤 루프를 끝낸다. `wants_reported_through`는 `assignment.wants_health`처럼 앞에서 복사해 넘긴다.
- [ ] **Step 4: GREEN** — `cargo clippy --workspace --all-targets --features handicap-controller/in-process -- -D warnings`, 위 세 크레이트 + `cargo nextest run -p handicap-controller --features in-process`(동작 불변), `cargo build --manifest-path desktop/src-tauri/Cargo.toml`.
- [ ] **Step 5: 되돌려 확인** — 순서를 신호→묶음으로 바꿔 `flush_messages_batch_then_signal` RED → 원복.
- [ ] **Step 6: 커밋** — `feat(proto): 부하기가 몇 초까지 보냈는지 알리는 메시지 (usage-fixes 2c)`.

### Task 3: 컨트롤러 — 늦음 계산과 `live_edge` 응답 (R4·R5·R6)

**Files:**
- Create: `crates/controller/src/live_edge.rs`(순수 계산), `crates/controller/src/api/worker_refs.rs`(번호·이름)
- Modify: `crates/controller/src/lib.rs`·`src/api/mod.rs`(모듈), `src/grpc/coordinator.rs`, `src/api/runs.rs`(`metrics` :1298)
- Modify: `crates/controller/tests/old_worker_body_basis_test.rs:77·:80`(`WorkerCaps`)
- Modify: `docs/adr/0069-worker-clock-offset.md`(끝에 「2c — 보고 늦음」 절: 결정·버린 길 셋·한계 — spec에서 옮긴 요약)
- Test: `live_edge.rs`·`coordinator.rs` 인라인, `crates/controller/tests/live_edge_stream_test.rs`(새 — `clock_offset_stream_test.rs`의 `boot`/`HandWorker` 하니스를 본뜸, `applies_clock_offset`·`reports_through` 인자)

**Interfaces:**
- Produces(`live_edge.rs`):
  - `pub const LATE_WAIT_S: i64 = 3;`
  - `pub struct EdgeInput { pub worker_id: String, pub edge_ok: bool, pub through: Option<i64>, pub ended: bool }`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Edge { pub complete_through: i64, pub shown_through: i64, pub caught_up: bool, pub late: Vec<String> }`(`late`는 worker_id 오름차순)
  - `pub fn live_edge(workers: &[EdgeInput], now_s: i64) -> Option<Edge>` — spec R5의 1–6항 그대로, 산술은 포화.
- Produces(`api/worker_refs.rs`): `#[derive(Debug, Clone, PartialEq, Eq, Serialize)] pub struct WorkerRef { pub worker_id: String, pub number: Option<u32>, pub hostname: Option<String> }`; `pub(crate) async fn worker_refs(db: &Db, run_id: &str, ids: &[String]) -> Vec<WorkerRef>` — `run_workers` 순서의 자리 + 1, 빈 호스트 이름은 `None`, 줄에 없는 id와 읽기 실패(`warn!`)는 `number: None, hostname: None`. `ids`가 비면 DB를 읽지 않는다. 결과 순서 = `ids` 순서.
- Produces(`CoordinatorState`): `pub(crate) async fn set_edge_ok(&self, run_id: &str, worker_id: &str, ok: bool)`, `pub(crate) async fn note_reported_through(&self, run_id: &str, worker_id: &str, second: i64, now_s: i64)`, `pub async fn live_edge(&self, run_id: &str, now_s: i64) -> Option<Edge>`, `fn workers_local(&self) -> bool`(= `!is_pool_mode()` 이고 dispatcher가 있으며 `workers_local()`).
- Produces: `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct WorkerCaps { pub records_body: bool, pub reports_health: bool, pub applies_clock_offset: bool, pub reports_through: bool }` + `pub const CURRENT: WorkerCaps`(모두 `true`) — `pool_register_idle_with(worker_id, tx, capacity_vus, hostname, stable, caps: WorkerCaps)`가 bool 셋 대신 받는다(호출 7곳: coordinator :599·:2220·:7947·:7950·:8872·:8875·:8919 + `old_worker_body_basis_test.rs` 2곳). `PoolEntry`에 `reports_through: bool`. `pool_assign_info`는 튜플 대신 `struct PoolAssignInfo { reports_health: bool, clock_offset_ms: Option<i64>, edge_ok: bool }`를 돌려준다(`edge_ok = e.reports_through && clock_offset_ms.is_some()`; 시험 :8980–:9083 갱신).
- Produces(JSON): `GET /api/runs/{id}/metrics` = `{run_id, windows, live_edge?}`, `live_edge = {complete_through, shown_through, caught_up, late_workers: WorkerRef[]}`.

- [ ] **Step 1: 실패하는 순수 시험**(`live_edge.rs`, `now_s = 1000` → `cutoff = 996`; `w(id, through)` = 정상 부하기)
  - `all_on_time`: through 999·998 → `complete 998, shown 998, caught_up true, late []`.
  - `late_boundary`: 999·996 → `complete 996, shown 996, caught_up false, late []`; 999·995 → `complete 995, shown 996, late ["b"]`.
  - `caught_up_boundary`: 999·997 → `caught_up true`; 999·996 → `false`.
  - `untrusted_worker_disables`: `edge_ok false` 하나(끝난 것 포함) → `None`.
  - `unsignalled_worker_is_excluded`: 999 + `through None` → `complete 999, late []`; 모두 `None` → 결과 `None`; 빈 목록 → `None`.
  - `ended_worker_is_excluded`: 끝난 980 + 999 → `complete 999`; 모두 끝남 → `complete 1000, shown 1000, caught_up true`.
  - `late_iff_partial`: through 두 개를 990..=1000에서 모두 짝지어 `late.is_empty() == (shown == complete)`이고 `!(caught_up && !late.is_empty())`.
- [ ] **Step 2: 실패하는 coordinator 시험**
  - `reported_through_keeps_max_and_drops_implausible`: 999 → 990 → `now + 200_000` 순으로 넣어도 999. 모르는 run·부하기는 아무 일 없음.
  - `edge_ok_defaults_false`: `register`만 하고 신호를 넣으면 `live_edge`가 `None`.
  - `insert_failure_disables_edge`: 신호가 있는 run에서 `db.close().await` 뒤 **창이 하나 든** 묶음을 `ingest_and_forward`(창이 없으면 DB에 닿지 않고 `Ok` — `store/metrics.rs:41`) → `live_edge` `None`.
- [ ] **Step 3: 실패하는 스트림 시험**(`tests/live_edge_stream_test.rs`)
  - `pool_edge_reports_late_worker`: 풀 부하기 a·b(둘 다 유휴 사슬 Pong에 답함, `reports_through`·`applies_clock_offset` true). 할당의 `wants_reported_through == true`. b는 `now − 10`을 한 번, a는 **폴링할 때마다 그때의 `now − 1`을 다시** 보냄(한 번만 보내면 느린 러너에서 a도 낡는다) → `/metrics`의 `live_edge.late_workers == [{worker_id:"b", number:2, hostname:"h"}]`(호스트 이름은 b가 `Health` 첫 메시지를 보낸 뒤, 그 전엔 null), `complete_through == now − 10`. 그다음 a·b 모두 폴링마다 `now − 1`을 보내면 `late_workers == []`·`caught_up == true`. 폴링으로 기다림(200 ms마다, 최대 5초).
  - `old_worker_or_no_clock_has_no_edge`: b의 `reports_through: false` → 키 없음; 다른 경우로 b가 Pong에 답하지 않아 `clock_offset_ms`가 없음 → 키 없음. 두 경우 모두 run은 계속 `running`.
  - `foreign_signal_is_dropped`: 스트림 a가 `worker_id: "b"`로, 또 다른 run id로 보낸 신호는 `live_edge`를 바꾸지 않음.
  - `signal_alone_does_not_cancel_first_load`: REST로는 시작 감시를 16초보다 짧게 할 수 없으므로(설정 하한 10초 `settings.rs:115`, 실효값 `max(설정, http_timeout + 15)` `api/runs.rs:720`) 하니스가 `CoordinatorState`도 돌려주게 하고, run 행을 store로 넣은 뒤 `reserve_idle_pool` → `enqueue(…, startup_grace 2초, …)` → `assign_pool_workers`를 직접 부른다. 손 부하기는 할당을 받은 뒤 신호만 200 ms마다 보냄 → run이 지금과 같은 「produced no load within」 문구로 `failed`.
  - `per_run_local_worker_has_edge`: 풀 모드 아님 + `set_dispatcher`로 `workers_local() = true`인 시험용 dispatcher → run id를 실은 `Register` 부하기의 신호로 `live_edge`가 나옴; `NoopDispatcher`면 없음.
  - `terminal_run_has_no_edge`: 끝난 run의 `/metrics`에 키 없음.
- [ ] **Step 4: RED** — `cargo nextest run -p handicap-controller -E 'test(edge) + test(reported_through) + test(first_load)'`.
- [ ] **Step 5: 구현**
  - `WorkerEntry`에 `edge_ok: bool`(false)·`through: Option<i64>`(None).
  - 풀: `assign_pool_workers`가 `register` → `pool_assign_info` → `note_run_member` → `set_edge_ok` → 할당 송신 순서. run마다 띄운 길(:2300 부근): `Assigned`·`Resend` 모두 할당 송신 전에 `set_edge_ok(run, wid, reg.reports_through && state.workers_local())`.
  - 할당의 `wants_reported_through: true`.
  - `ReportedThrough` 갈래: `Health` 갈래와 같은 두 검사(등록한 이름, `run_id`가 `Some`이면 그 run)와 같은 꼴의 `warn!`, `clock.run_known(…)` 뒤 `note_reported_through`. DB 쓰기 없음.
  - `ingest_metrics`의 `insert_batch_with_body` `Err` 갈래에서 `set_edge_ok(…, false)`.
  - `metrics` 핸들러: run 행 → (`Running`이면) `live_edge(now)` → **그다음** `summary` → `late`가 있을 때만 `worker_refs`.
- [ ] **Step 6: GREEN + 되돌려 확인** — `cargo nextest run -p handicap-controller --features in-process`. 되돌려 확인: ① `note_reported_through`에서 `first_load.cancel()`을 부르게 → `signal_alone_…` RED ② `max` 대신 덮어쓰기 → `…keeps_max…` RED ③ `late`의 `<`를 `<=`로 → `late_boundary` RED ④ 이름 검사를 지움 → `foreign_signal_is_dropped` RED. 각각 원복.
- [ ] **Step 7: 커밋** — `feat(controller): 부하기마다 어디까지 보고했는지 + 실행 중 지표에 live_edge (usage-fixes 2c)`. 데스크톱 `cargo build`도 확인.

### 확인 지점 A (orchestrator — Task 5 디스패치 전)

측정 도구 README의 순서로 이 워크트리 바이너리를 띄우고 지연 0·2000·3000·4000 ms(6 VU·45초)와 지연 0·생각 시간 3000 ms를 잰다. `trim=edge` 줄과 `late_polls`를 고치기 전 표(spec 「재현」)와 나란히 사용자에게 보인다.
- 지연 2000: `trim=edge`의 0.9 미만 **0**, `late_polls` 0. 지연 0: 0.9 미만 0, `lag_med ≤ 2.27`, `late_polls` 0. 생각 시간 3000: `late_polls` 0. 지연 4000: `late_polls` > 0.
- 하나라도 어긋나면 **화면을 만들기 전에 멈추고** 원인을 찾아 보고한다. 기록 → `.superpowers/sdd/2c-checkpoint-a.md`.

### Task 4: 컨트롤러 — 중단·실패한 run의 남은 보고 (R8, R9의 서버 쪽)

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs`, `src/grpc/coordinator/clock.rs`(`StreamClock`에 `pub(crate) fn run(&self) -> Option<&str>`), `src/api/runs.rs`(`RunResponse` :36, `get` :1239, `report` :1777, `to_response`), `src/report.rs`(`ReportJson`에 칸), `src/export.rs`의 시험 리터럴(:1949)
- Modify: `ui/src/api/schemas.ts`(`ReportSchema` — `.strict()`라 같은 커밋) — `ui/src` 편집 전에 아래 UI 시험을 먼저 쓴다(tdd-guard)
- Test: `coordinator.rs` 인라인, `crates/controller/tests/reports_pending_test.rs`(새 — Task 3 하니스), `ui/src/api/__tests__/schemas.test.ts`

**Interfaces:**
- Consumes: Task 3 `WorkerRef`·`worker_refs`.
- Produces(`CoordinatorState`): `draining: Arc<std::sync::Mutex<HashMap<String, Draining>>>`, `struct Draining { workers: BTreeSet<String>, since: tokio::time::Instant }`; `WorkerEntry.stream_closed: bool`.
  - `fn take_run(&self, g: &mut HashMap<String, RunWorkers>, run_id: &str) -> Option<RunWorkers>` — `runs` 잠금을 쥔 채 지우고, 끝 단계가 아니며 `!stream_closed`인 부하기를 `draining`에 옮긴다(없으면 줄을 만들지 않음). 넣을 때 `since`가 60초 넘은 줄을 함께 지운다. 지금의 `g.remove(run_id)` **다섯 자리를 모두** 이것으로 바꾼다(정상 완료·자동 정지·`abort`의 등록 0대 경로는 옮길 부하기가 없어 저절로 빈다).
  - `pub async fn pending_reports(&self, run_id: &str) -> Vec<String>` — `runs` 잠금 안에서: 표에 있으면 끝 단계가 아니고 `!stream_closed`인 부하기, 없으면 `draining`의 것. worker_id 오름차순.
  - `async fn report_stream_closed(&self, run_id: &str, worker_id: &str)` — 표에 있으면 `stream_closed = true`, 없으면 `draining`에서 그 짝을 뺀다.
  - `async fn worker_reregistered(&self, worker_id: &str)` — 모든 run에서 같은 일(표의 줄은 표시, `draining`은 뺌).
- Produces(`api/runs.rs`): `const PENDING_REPORT_MAX_MS: i64 = 60_000;`, `pub(crate) async fn reports_pending(state: &AppState, status: RunStatus, ended_at: Option<i64>, run_id: &str, now_ms: i64) -> Vec<String>` — `Aborted`·`Failed`이고 `ended_at`이 있고 `now_ms − ended_at < 60_000`일 때만 `pending_reports`, 그 밖은 빈 목록. **run 응답과 리포트 응답이 이 하나를 쓴다.**
- Produces(JSON): `RunResponse.reports_pending: Vec<WorkerRef>`(비면 키 생략), `ReportJson.reports_pending: bool`(`#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, `build_report`는 `false` — 핸들러만 `true`로). UI `ReportSchema.reports_pending: z.literal(true).optional()`.

- [ ] **Step 1: 실패하는 coordinator 시험**(부하기 a·b를 `register`)
  - `aborted_first_report_keeps_sibling_pending`: `abort` 뒤 `pending == [a,b]`; a의 `Aborted` → `[b]`; b의 `Aborted` → `[]`.
  - `failed_and_hung_and_disconnect_and_dispatch_failed_move_siblings`(길마다 하나씩, 표로): `record_phase(a, Failed)` → `[b]`; `worker_disconnected(a)` → `[b]`; `fail_run_hung` → `[a,b]`; `cancel_dispatch_failed` → `[a,b]`.
  - `completed_run_has_nothing_pending`; 자동 정지 run의 완료도 같음.
  - `reregistered_worker_leaves_pending`: b가 남은 상태에서 `worker_reregistered("b")` → `[]`. run이 아직 표에 있을 때 부른 뒤 run이 실패해도 b는 나오지 않음.
  - `late_close_of_old_stream_keeps_other_run`: R1·R2 모두 b가 남음 → `report_stream_closed("R1","b")` → R1 `[]`, R2 `[b]`.
  - `disconnect_after_run_gone_drops_pair`: run이 지워진 뒤 `worker_disconnected(run, b)` → `[]`(풀에서 내보내짐·끊김 길).
  - `old_draining_rows_are_purged_on_insert`(`tokio::time::pause`/`advance(61s)`): 새 run을 옮길 때 옛 줄이 없어짐.
- [ ] **Step 2: 실패하는 API 시험**(`reports_pending_test.rs`)
  - `pending_shows_from_abort_until_last_report`: 풀 부하기 둘, run 시작 뒤 `POST /abort` → 부하기가 아직 아무 답도 안 했을 때 `GET run`의 `reports_pending`이 둘(`number` 1·2), `GET report`에 `reports_pending: true`. a 끝 보고 → b만. b가 **묶음을 보낸 뒤** 끝 보고 → 두 응답 모두 키 없음 **그리고 그 리포트의 요청 수에 b의 마지막 묶음이 들어 있음**.
  - `pending_expires_60s_after_end`: `reports_pending(…, now_ms)`를 `ended + 59_999`·`ended + 60_000`으로 — 표에 남은 중단 run과 옮긴 run 둘 다 앞은 있음, 뒤는 없음.
  - `running_and_completed_have_no_key`, `stream_close_drops_worker`(b의 스트림을 끊음 → 키 없음). 이 시험은 `report_stream_closed` 호출을 빼도 `pool_stream_closed` → `worker_disconnected` 길로 통과한다 — 함수의 동작은 위 `late_close_of_old_stream_keeps_other_run`이 보고, 처리기 끝의 호출 자리를 따로 보는 시험은 없다(spec이 요구하는 중복 안전망)고 시험 주석에 적는다.
- [ ] **Step 3: UI 시험** — `schemas.test.ts`: `reports_pending: true`가 든 리포트가 통과하고, 키 없는 기존 픽스처도 통과.
- [ ] **Step 4: RED** — `cargo nextest run -p handicap-controller -E 'test(pending) + test(draining)'`, `pnpm test schemas`.
- [ ] **Step 5: 구현**
  - `record_phase`의 「run이 표에 없음」 갈래에서 끝 단계면 `draining`의 그 짝을 뺀다. `worker_disconnected`의 「run이 표에 없음」 갈래도 같음.
  - 스트림 처리기 끝(:2480 부근): `pool_conn`이면 `clock.run()`이 있을 때 `report_stream_closed`를 `pool_stream_closed` **앞에서** 부른다.
  - 유휴 `Register` 갈래: `pool_register_idle_with` **앞에서** `worker_reregistered`(뒤에 두면 그 사이 새로 예약된 run의 줄을 잘못 표시한다).
  - `report` 핸들러: run 행을 읽어(`NotFound` 그대로) `reports_pending`을 판단한 **뒤** `build_report_for_run`.
- [ ] **Step 6: GREEN + 되돌려 확인** — 전체 컨트롤러 시험 + `pnpm lint && pnpm test && pnpm build`. 되돌려 확인: ① `report`에서 판단을 만들기 뒤로 옮기고 그 사이에 b의 묶음+끝 보고가 끼는 시험이 없으면 이 순서는 시험으로 못 잡는다 — 코드 리뷰 항목으로 남긴다(주석에 이유 한 줄) ② `take_run` 대신 `g.remove`를 `fail_run_hung`에만 되돌림 → 길 표 시험 RED ③ `worker_reregistered` 호출을 지움 → 스트림 수준에서 같은 id 재등록 시험 RED(`reregister_before_old_stream_closes`를 `reports_pending_test.rs`에 더한다: b가 새 스트림으로 유휴 등록 → 옛 스트림은 열린 채 → 키 없음). 각각 원복.
- [ ] **Step 7: 커밋** — `feat(controller): 중단·실패한 run의 남은 마지막 보고를 응답에 (usage-fixes 2c)`.

### Task 5: 화면 — 실행 중 그래프의 노란 구간과 안내 (R7)

**Files:**
- Modify: `ui/src/api/schemas.ts`(`WorkerRefSchema`, `LiveEdgeSchema`, `MetricSummarySchema.live_edge`)
- Modify: `ui/src/runs/liveSeries.ts`, `ui/src/components/report/TimeSeriesChart.tsx`, `ui/src/components/workerHealth/format.ts`(`workerNames`), `ui/src/i18n/ko.ts`, `ui/src/pages/RunDetailPage.tsx`
- Create: `ui/src/runs/useStickyLate.ts`, `ui/src/components/run/LateReportNotice.tsx`
- Test: `runs/__tests__/{liveSeries,useStickyLate}.test.ts`, `components/report/__tests__/TimeSeriesChart.partial.test.tsx`, `components/workerHealth/__tests__/format.test.ts`, `pages/__tests__/RunDetailPage.liveEdge.test.tsx`

**Interfaces:**
- Produces: `type WorkerRef = { worker_id: string; number: number | null; hostname: string | null }`; `type LiveEdge = { complete_through: number; shown_through: number; caught_up: boolean; late_workers: WorkerRef[] }`.
- Produces: `liveView(windows: WindowSummary[], edge: LiveEdge | undefined): { points: LiveSecond[]; partialFrom: number | null }` — `edge` 없으면 `{ points: liveBySecond(windows), partialFrom: null }`; 있으면 `ts_second ≤ shown_through`인 초 전부(1초 잘라냄 없음), `partialFrom` = `complete_through`보다 큰 첫 초(없으면 null).
- Produces: `TimeSeriesChart`의 새 선택 prop `partialFrom?: number | null`(첫 옅은 초의 `ts_second`). 없거나 null이면 지금과 같은 DOM.
- Produces: `workerNames(refs: WorkerRef[]): string`(문구 표의 이름 규칙), `useStickyLate(runId: string, running: boolean, edge: LiveEdge | undefined): WorkerRef[]`, `<LateReportNotice workers={WorkerRef[]} hasPartial={boolean} />`(빈 목록이면 아무것도 그리지 않음).

- [ ] **Step 1: 실패하는 순수·훅 시험**
  - `liveView`: 창 100–105, `complete 103, shown 104` → 점 100–104, `partialFrom 104`; `complete = shown = 105` → 100–105, null; `complete 110, shown 110`(요청 없는 뒤쪽 초) → null; `complete 99, shown 102` → `partialFrom 100`; edge 없음 → `liveBySecond`와 같음(100–104).
  - `workerNames`: 하나 `부하기 3 · QA-PC-07`; 셋 `부하기 1 · A, 부하기 2 외 1대`(둘째는 호스트 이름 null); `number: null` → `worker_id`.
  - `useStickyLate`: late → [] & `caught_up false` → 마지막 목록 유지; `caught_up true` → []; `running false`·runId 바뀜·edge undefined → [].
- [ ] **Step 2: 실패하는 그래프 시험**(`width`/`height`를 준 jsdom 렌더, `TimeSeriesChart.marks.test.tsx` 선례)
  - `no_partial_is_unchanged`: `partialFrom` 없음/null의 `innerHTML`이 prop 없는 렌더와 같고 `.recharts-line` 1개, `.recharts-reference-area` 0개(recharts가 만드는 clipPath id는 지우고 비교).
  - `partial_draws_band_and_faint_line`: 5점, 끝 2점이 옅음 → `.recharts-line` 2개, 바탕 1개(`fill="#f59e0b"`, `fill-opacity 0.16`), 옅은 선 `stroke-opacity 0.4`.
  - `all_partial`(`partialFrom` = 첫 초) → 바탕 1개, 진한 선은 점 0개.
  - `tooltip_value_once_at_junction`: 만나는 초에 마우스를 올리면 tooltip 항목 1개.
- [ ] **Step 3: 실패하는 페이지 시험**(`RunDetailPage.workerHealth.test.tsx`의 fetch 모킹 선례)
  - 늦음: `live_edge.late_workers` 하나 → 「라이브 궤적」 절 안 `role="status"`에 `부하기 1대 보고 늦음`·`부하기 3 · QA-PC-07`·둘째 줄, 두 그래프 모두 바탕 1개. 따라잡은 응답 뒤 안내·바탕 없음.
  - 늦음이지만 그릴 점 0개 → 절과 안내 첫 줄만, 둘째 줄 없음. 옅은 점이 없는 늦음(점은 있음)도 첫 줄만.
  - `live_edge` 없음 → 안내 0, 선 하나씩, 마지막 점은 최대 초 − 1(지금 방식).
  - run이 `aborted`로 바뀌고 리포트가 아직 없을 때 → 안내·바탕 없음(캐시에 `live_edge`가 남아 있어도).
- [ ] **Step 4: RED** — `pnpm test liveSeries`, `pnpm test useStickyLate`, `pnpm test TimeSeriesChart`, `pnpm test RunDetailPage.liveEdge`.
- [ ] **Step 5: 구현**
  - `TimeSeriesChart`: `partialFrom`이 있을 때만 행에 `{x, y, p}` — 진한 값 `y`는 `partialFrom` 앞까지(그 뒤 null), 옅은 값 `p`는 마지막 진한 점부터. 옅은 선을 먼저, 진한 선을 나중에 그린다(`type="monotone"`·색 `#2563eb` 같음, 옅은 선 `strokeOpacity={0.4}` `name="y"`). 바탕 `ReferenceArea`는 마지막 진한 점(없으면 첫 옅은 점)–마지막 점, 색은 `discard` 띠와 같은 값. tooltip은 `payloadUniqBy`로 같은 x를 하나로(첫 항목이 null이 아닌 쪽이어야 한다 — 시험이 본다). 가로축은 지금 종류 그대로.
  - `LateReportNotice`: `<Callout variant="warn" role="status" className="mb-4 [overflow-wrap:anywhere] [word-break:keep-all]">`, 머리 `font-semibold`.
  - `RunDetailPage`: `const edge = r.status === "running" ? metrics.data?.live_edge : undefined`(훅은 조기 반환 앞이라 `run.data?.status`로), 절 조건 = 점이 있음 또는 안내가 있음. 카드·스텝 표·「메트릭 윈도우」 표는 그대로.
- [ ] **Step 6: GREEN + 되돌려 확인** — `pnpm lint && pnpm test && pnpm build`. 되돌려 확인: ① `useStickyLate`의 유지를 지움 → 유지 시험 RED ② `payloadUniqBy`를 지움 → tooltip 시험 RED ③ 페이지의 `running` 조건을 지움 → `aborted` 시험 RED. 각각 원복.
- [ ] **Step 7: 커밋** — `feat(ui): 실행 중 그래프 — 아직 다 오지 않은 구간과 늦은 부하기 (usage-fixes 2c)`.

### 확인 지점 B (orchestrator — Task 6 디스패치 전)

`pnpm build` 뒤 컨트롤러 `--ui-dir ui/dist`로 지연 4000 ms run과 `kill -STOP` 12초 run을 브라우저에 띄워 목업 안 B와 나란히 본다(바탕 색·옅은 선·안내 자리와 글자·그래프 간격·360px). 다르면 여기서 고친다. 진한 선과 옅은 선이 만나는 자리의 곡선이 어긋나 보이면(monotone 곡선은 구간을 나누면 끝 기울기가 달라진다) 사실대로 적고 고친다.

### Task 6: 화면 — 마지막 보고를 받는 동안의 안내와 한 번 갱신 (R9)

**Files:**
- Modify: `ui/src/api/schemas.ts`(`RunSchema.reports_pending: z.array(WorkerRefSchema).optional()`), `ui/src/api/hooks.ts`, `ui/src/i18n/ko.ts`, `ui/src/pages/RunDetailPage.tsx`, `ui/src/pages/RunPrintPage.tsx:61`, `ui/src/pages/ScenarioComparePrintPage.tsx:142`
- Modify: `ui/src/components/workerHealth/{WorkerHealthSection,SecondsCharts}.tsx`, `ui/src/components/report/ReportView.tsx:316`(`reportsPending` prop 전달)
- Create: `ui/src/runs/pendingReports.ts`(순수 판단), `ui/src/runs/usePendingReports.ts`, `ui/src/components/run/PendingReportNotice.tsx`
- Test: `runs/__tests__/pendingReports.test.ts`, `api/__tests__/hooks.pending.test.tsx`, `pages/__tests__/RunDetailPage.pendingReports.test.tsx`, `pages/__tests__/ScenarioComparePage.pending.test.tsx`, `pages/__tests__/{RunPrintPage,ScenarioComparePrintPage}.test.tsx`, `components/workerHealth/__tests__/SecondsCharts.test.tsx`

**Interfaces:**
- Consumes: Task 4 `Report.reports_pending`, Task 5 `WorkerRef`·`workerNames`.
- Produces(`hooks.ts`): `useRun`의 `refetchInterval` = 끝난 상태라도 `reports_pending`이 있으면 1000, 단 **끝난 run이고 `q.state.status === "error"`면 `false`**(query-core는 실패 뒤에도 간격을 다시 걸어, 이 조건이 없으면 1초마다 계속 부른다). 실행 중 run은 지금과 같음. `reportStaleTime(q: { state: { data?: Report } }): number` = `q.state.data?.reports_pending ? 0 : Infinity` — `useRunReport`·`useReports`가 쓴다. `queryKeys.workerHealthSeconds(runId, workerId, reportsPending: boolean)`(맨 뒤 칸), `useWorkerHealthSeconds(runId, workerId, enabled, reportsPending)` + `placeholderData: sameKeyPlaceholder(runId, workerId)`.
- Produces(`pendingReports.ts`): `nextRefetch(s: { terminal: boolean; runPending: boolean; reportPending: boolean; fetching: boolean; failed: boolean; runReadAt: number; reportReadAt: number }): "report" | "run" | null` — `terminal && !runPending && reportPending && !fetching && !failed`일 때만: `runReadAt > reportReadAt`이면 `"report"`, 아니면 `"run"`. 그 밖은 null.
- Produces(`usePendingReports.ts`): `usePendingReports(id, run: UseQueryResult<Run>, report: UseQueryResult<Report>): { visible: boolean; failed: boolean; workers: WorkerRef[] }` — `"report"`면 곧바로 `report.refetch()`, `"run"`이면 **1000 ms 뒤** `run.refetch()`(effect 정리에서 타이머 해제). `fetching` = 둘 중 하나라도 읽는 중, `failed` = 둘 중 하나라도 `isError`. `visible` = 끝난 run이고 (run에 남은 보고 있음 ∨ `report.data?.reports_pending`), 단 리포트를 한 번도 못 읽고 실패한 때(`report.isError && !report.data`)는 false(지금의 오류 글만). `workers` = run의 목록, 비었으면 같은 run에서 마지막으로 받은 목록.
- Produces: `<PendingReportNotice failed workers />` — `failed`면 `warn`·`pendingReportFailed`; 목록이 있으면 `info` 머리 + 이름 + 둘째 줄; 없으면 `pendingReportReading` 한 줄. 모두 `role="status"`, 글 줄바꿈 클래스는 Task 5와 같음.

- [ ] **Step 1: 실패하는 순수 시험** — `nextRefetch`: 조건 다섯이 각각 어긋나면 null; `runReadAt 20 > reportReadAt 10` → `"report"`; `10 < 20`·같음 → `"run"`.
- [ ] **Step 2: 실패하는 훅 시험**(`hooks.pending.test.tsx`, 실제 `QueryClient`)
  - `terminal_run_keeps_polling_while_pending`: `aborted` + `reports_pending` → 1초 뒤 다시 읽음, 키가 사라지면 멈춤(가짜 타이머). `terminal_run_stops_polling_on_error`: 같은 상태에서 run 읽기가 계속 실패 → 재시도까지 끝난 뒤 10초 동안 run 요청 수가 그대로. 실행 중 run은 실패해도 계속 읽음(지금 동작).
  - `partial_report_is_refetched_on_mount`: 키 있는 리포트를 캐시에 두고 다시 마운트 → 요청 1번 더; 키 없는 리포트 → 0번.
- [ ] **Step 3: 실패하는 페이지 시험**(`RunDetailPage.pendingReports.test.tsx`; 리포트 요청은 시험이 쥔 promise로 끝나는 때를 정한다). **가짜 시간은 `act(() => vi.advanceTimersByTimeAsync(100))`을 되풀이해 넘긴다** — 한 번에 크게 넘기면 그 안에서 React가 다시 그리지 않아 아래 두 「되풀이」 시험이 고의 회귀에도 통과한다(검토에서 실측: 1000 ms → 0 회귀가 5초 한 번에 2번, 100 ms씩 26번)
  - `notice_then_single_refetch`: 받는 중 → 안내(`부하기 1대의 마지막 보고를 받는 중`, 이름, 둘째 줄)와 덜 찬 리포트가 함께 보임 → run의 목록이 빔 → 리포트 요청이 정확히 한 번 늘고 새 값이 보이며 안내 사라짐. 다시 읽는 동안에도 안내와 앞 값이 보임.
  - `first_report_still_loading_when_pending_clears`: 첫 리포트(키 있음) 요청이 끝나기 전에 run 목록이 비고, 그 뒤 요청이 끝남 → 결국 키 없는 리포트가 보임.
  - `returning_to_run_refetches_partial_report`: 덜 찬 상태에서 다른 run으로 갔다 옴(라우터 이동, 언마운트 없음) → 다시 읽어 새 값.
  - `failed_refetch_stops`: 다시 읽기가 늘 500 → 앞 리포트와 실패 글이 보이고, 가짜 시간 10초 뒤에도 리포트 요청 수**와 run 요청 수**가 그대로. 받는 중에 run 읽기가 늘 500이 되어도 같음 — 화면 전체가 오류 글로 바뀌지 않고 같은 실패 글, 두 요청 수가 멈춤.
  - `report_key_persisting_is_paced`: run엔 없고 리포트엔 늘 키가 있음 → 가짜 시간 5초 동안 이웃한 리포트 요청의 간격이 모두 1000 ms 이상.
  - `cards_refresh_when_run_settles`: 실행 중이던 화면에서 남은 보고 없이 `aborted`가 됨 → 지표 조회가 한 번 더 나가고 「총 요청 수」 카드가 새 값. 처음부터 끝난 run을 열면 지표 조회는 한 번뿐.
  - `notice_hidden_for_settled_run`: 키 없는 끝난 run → 안내 없음, 리포트 요청 한 번(지금과 같음).
- [ ] **Step 4: 실패하는 비교·인쇄 화면·초별 그래프 시험** — `print_survives_run_refetch_error`(`RunPrintPage.test.tsx`): 남은 보고가 있는 끝난 run에서 run 다시 읽기가 실패 → 보고서가 그대로 보임. `compare_print_shows_error_for_partial_report`(`ScenarioComparePrintPage.test.tsx`): 캐시에 덜 찬 리포트를 둔 채 열고 다시 읽기가 500 → 오류 글이 보이고 보고서는 없음. `compare_refetches_partial_report`: 캐시에 덜 찬 리포트를 둔 채 비교 화면을 열면 다시 읽어 새 값. `SecondsCharts`: `reportsPending` true → false로 바뀌면 한 번 더 읽고, 그동안 앞 그래프가 남음(「불러오는 중」 글 없음).
- [ ] **Step 5: RED** — 위 파일들을 `pnpm test <이름>`으로.
- [ ] **Step 6: 구현**
  - `RunDetailPage`: 안내는 리포트(또는 「리포트 만드는 중」 글) 바로 위, 실패·중단 사유 Callout 아래. `run.error`의 조기 반환은 **끝난 run의 데이터를 들고 있을 때는 하지 않는다**(`run.error && !terminal`) — 실행 중·첫 읽기 실패는 지금과 같음. `RunPrintPage.tsx:61`도 같은 조건으로(끝난 run을 폴링하게 되면서 인쇄 화면도 순간 실패에 통째로 오류 글이 된다).
  - `ScenarioComparePrintPage`: 리포트 중 하나라도 `isError`이고 `data?.reports_pending`이면 `doc`이 있어도 지금의 오류 글을 먼저 보인다(지금은 `doc` 갈래 :142가 `reportError` 갈래 :144보다 앞이라, 덜 찬 값이 안내 없이 인쇄된다).
  - 지표 다시 읽기: `settled = terminal && !runPending`이 같은 run에서 false → true로 바뀔 때 `cancelQueries(runMetrics(id))` 뒤 `invalidateQueries`. 처음 본 순간 이미 settled면 하지 않는다(`{id, settled}` ref — **그 run의 `run.data`가 없는 동안은 ref에 적지 않는다**, 적으면 처음부터 끝난 run도 한 번 더 읽는다).
  - `ReportView` → `WorkerHealthSection` → `SecondsCharts`에 `reportsPending={report.reports_pending === true}`.
- [ ] **Step 7: GREEN + 되돌려 확인** — `pnpm lint && pnpm test && pnpm build`. 되돌려 확인: ① `reportStaleTime`을 늘 `Infinity`로 → 비교 화면 시험 RED ② `nextRefetch`에서 `failed`를 무시 → `failed_refetch_stops` RED, `refetchInterval`의 오류 조건을 지움 → `terminal_run_stops_polling_on_error` RED ③ `"run"`의 1000 ms를 0으로 → `…_is_paced` RED ④ `cancelQueries`를 지우고, 시험에서 첫 지표 요청이 끝나지 않은 채 settled가 되게 → 카드 시험 RED ⑤ 비교 인쇄의 오류 조건을 지움 → `compare_print_shows_error_for_partial_report` RED. 각각 원복.
- [ ] **Step 8: 커밋** — `feat(ui): 중단·실패한 run 리포트 — 마지막 보고를 받으면 한 번 갱신 (usage-fixes 2c)`.

---

## 마무리 전 회귀 (orchestrator, 최종 리뷰 전)

- `just verify-measurement` 전체 판(2b 뒤: 1194/1194). 어긋나면 사실대로 보고, 허용 폭은 넓히지 않는다.
- `/perf-ab master` — 플러셔와 초당 메시지 하나가 더해짐.
- `cargo build --manifest-path desktop/src-tauri/Cargo.toml`.
- 최종 `handicap-reviewer`(초점: 빈 flush를 세던 소비자, `runs` → `draining` 잠금 순서, run을 지우는 다섯 자리, 같은 리포트 캐시를 쓰는 화면 전부) + `/finish-slice` §0 보안 grep 직접 실행.

## 라이브 검증 (구현 뒤, orchestrator — 슬라이스 파이프라인 5단계)

spec 「검증」의 라이브 항목을 그대로, 확인 지점 A와 같은 스택에서. 사용자 화면(브라우저)과 `measure.py`·`abort.py` 숫자를 함께 적는다.
- **US1·US3·흔들림**: `measure.py` 0·2000·3000·4000 ms, 생각 시간 3000 ms. 3000 ms에서는 브라우저의 안내 유무를 폴링마다 기록 — 한 번 뜬 뒤 지연을 0으로 돌릴 때까지 깜박임 0번.
- **US2**: 4000 ms의 안내·PC 이름·노란 구간 → `kill -STOP` 12초 → `kill -CONT` → 진한 선, 안내 사라짐.
- **US4**: master 부하기 바이너리를 한 대 섞음(`git archive master`를 스크래치 폴더에 풀고 `CARGO_TARGET_DIR` 절대경로로 빌드) → `no_edge_polls` = 전체, run `completed`. 일반 모드(subprocess) run은 `live_edge`가 나옴.
- **US5**: 4000 ms run을 브라우저에서 중단 → 안내 → 새로고침 없이 끝 네 초 갱신, 카드도. 지연 0에서도. 실패 run(부하기 한 대 `kill -9`)도. 받는 중에 비교 화면으로 갔다 옴.
- **극단값**: 부하기 9대 + 255자 호스트 이름(DB를 고친 줄은 그렇다고 적음), 360px — 두 안내와 그래프의 가로 넘침 0(사각형 실측).
- 내가 띄운 프로세스만 끄고, 포트가 비었는지 확인한다.

## 마무리 기록 (`/finish-slice` 때)

- roadmap §B 새 번호(마지막 B137 + 1): spec 「내가 정한 것」·「한계」, 다음 후보 **「run 맨 마지막 1초가 떨어져 보임」**(run이 1초 중간에 끝난 실제 값 — 실측 114건 뒤 18건; 비교·인쇄·내보내기까지 함께 정해야 함, 사용자 결정 2026-12-17).
- 릴리즈 노트 한 줄: 부하기도 새 버전으로 바꿔야 「보고 늦음」이 나온다(옛 부하기가 섞이면 지금 방식).

## 사실 주장 원장 (디스패치 전 재실행)

- 플러셔·마지막 flush 줄: `grep -n 'let flusher = tokio\|send(MetricFlush\|flusher.abort();' crates/engine/src/runner.rs`(:238·:283·:436·:454·:1412·:1452·:1639·:1657·:2108·:2161·:2405·:2422).
- 첫 flush를 바로 받는 엔진 시험은 하나: `grep -rnE 'recv\(\)' crates/engine/tests | grep -vE 'while (let Some|rx)'`(closed_loop_ramp_flush :69).
- `RunAssignment {` 리터럴(coordinator :1362, proto 시험 5곳, worker 시험 5곳): `grep -rn 'RunAssignment {' crates --include='*.rs' | grep -v -- '->'`. `Register {`: 컴파일러가 잡는다.
- `pool_register_idle_with(` 호출 9곳: `grep -rn 'pool_register_idle_with(' crates --include='*.rs' | grep -v 'pub async fn'`.
- run을 지우는 다섯 자리: `grep -n 'g.remove(run_id)' crates/controller/src/grpc/coordinator.rs`(:1551·:1690·:1718·:1803·:1838).
- `ReportJson {` 리터럴: `grep -rn '^ *ReportJson {' crates`(report.rs :1818, export.rs :1949).
- `set_dispatcher` 운영 자리 2: `grep -rn 'set_dispatcher(' crates/controller/src | grep -v test`(main.rs :233, in_process.rs :352).
- 같은 리포트 캐시의 소비자: `grep -rn 'useReports(\|useRunReport(' ui/src --include='*.tsx' --include='*.ts' | grep -v __tests__`.
- 초별 상태 조회 키 `["run-worker-health-seconds", runId, workerId]`: `grep -n 'run-worker-health-seconds' ui/src/api/hooks.ts`.
- `payloadUniqBy`: `grep -n payloadUniqBy ui/node_modules/recharts/types/component/Tooltip.d.ts`.
- §B 마지막 번호: `grep -n '^### B' docs/roadmap.md`.
