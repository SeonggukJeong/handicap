# 연결 방식 — 조각 A1(연결 이어 쓰기 수정) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 도착률 run이 사용자(칸)는 지금처럼 차례로 고루 쓰면서 연결은 방금 쓴 것부터 다시 쓰게 하고, 「반복마다 새 연결」을 세 부하 방식 모두에서 설정(`connection_mode`)으로 고를 수 있게 한다.

**Architecture:** 엔진에 새 파일 `lanes.rs`를 둔다. 칸은 쿠키 통만 갖고, HTTP 클라이언트는 「통로」가 갖는다. 도착은 쉬는 통로 중 가장 최근에 돌려받은 것을 꺼내 자기 칸의 쿠키 통을 끼워 쓴다. 컨트롤러는 새 run에 방식을 적어 저장하고, 방식을 모르는 옛 부하기를 부하 전에 막는다.

**Tech Stack:** Rust(tokio, reqwest 0.12.28, tonic/prost, axum, sqlx), TypeScript(Zod, React, vitest), Python(`perf_ab.py`).

**Spec:** `docs/superpowers/specs/2026-12-24-connection-mode-design.md` — 이 plan은 R1–R6, R9, R10의 `Profile.connection_mode`·`Register.applies_connection_mode`, R11, R23(A1 몫), ADR-0074와 §5 A1 행의 UI 값 보존을 만든다. R7·R8·R12–R15는 A2, R16–R19·R24는 B, R20–R22는 C.

REVIEW-GATE: APPROVED

## Global Constraints

- 저장 값은 `"reuse"` | `"per_iteration"`. 와이어는 `Profile.connection_mode = 18`(0 = 이어 쓰기, 1 = 반복마다 새 연결, 그 밖 = 이어 쓰기), `Register.applies_connection_mode = 16`.
- 통로를 먼저, 칸을 나중에 돌려준다. 패닉이면 통로를 버린다. 통로 수는 `max_in_flight`를 넘지 않는다.
- 칸을 고르는 순서, `vu_id`, `iter_id`, 데이터셋 행, 준비 스텝, 벌의 쿠키, 「보내지 않음」 계수는 바뀌지 않는다(R4).
- 고정 VU·VU 곡선의 「이어 쓰기」는 지금처럼 VU마다 클라이언트 하나를 끝까지 쓴다(R5).
- 클라이언트 설정(시간 제한, user agent, `conn_timing` 설치 조건)은 바꾸지 않는다. `pool_idle_timeout`도 정하지 않는다.
- `VuClient::new`를 쓰는 test-run·모니터 경로(`trace.rs`)와 `VuClient::recording`(준비 실행)은 건드리지 않는다.
- 이미 저장된 run의 리포트·내보내기는 변경 전과 같다(`old_run_bytes_test` 녹색).
- 잠금은 `.await`를 넘겨 쥐지 않는다. 독은 `unwrap_or_else(|e| e.into_inner())`로 푼다.
- 결함을 설명하는 주석을 달지 않는다(working-rules §7). 「되돌려 확인」이라고 적힌 테스트는 고의로 되돌려 RED → 원복 GREEN을 하고 보고에 출력을 적는다.
- 줄번호는 각 task의 `grep -n`으로 다시 확정한다.
- 커밋은 task마다 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. 커밋 전 `cargo build --workspace --tests`, 커밋 뒤 `git log -1 --oneline`.

## Review Focus

1. `cookie_jar: off` 시나리오: 통로를 돌려 써도 쿠키가 하나도 나가지 않는다 → Task 1.
2. 시간 초과로 끊긴 요청이 쓰던 통로: 다음 도착이 새 연결로 정상 성공한다 → Task 1.
3. 준비 결과를 나눠 받은 run(`setup_bundles`) + 반복마다 새 연결: 둘째 반복부터도 벌의 쿠키가 나간다 → Task 2.
4. VU 곡선에서 쉬었다가 다시 켜진 VU + 반복마다 새 연결: 쿠키는 그대로이고, 쉬는 동안 연결을 쥐고 있지 않다 → Task 2.
5. 새 부하기와 옛 부하기가 섞인 풀에서 도착률 run: 부하 전에 실패하고, 글에 옛 부하기 이름만 있고, 예약한 부하기가 유휴로 돌아온다 → Task 4.

## 파일 구조

| 파일 | 일 |
|---|---|
| `crates/engine/src/lanes.rs` (새) | `ConnectionMode`, 클라이언트 설정 묶음, 쿠키 바꿔 끼우기, 통로 보관, VU 한 명의 연결 |
| `crates/engine/src/executor.rs` | `VuClient::with_provider`(쿠키 통을 받아 만들기) |
| `crates/engine/src/runner.rs` | `RunPlan.connection_mode`, 진입점 셋 배선, `client_for` 제거 |
| `crates/engine/tests/support/mod.rs` | 연결을 세는 시험 서버 |
| `crates/engine/tests/connection_mode.rs` (새) | 진입점 셋의 통합 테스트 |
| `crates/proto/proto/coordinator.proto`, `crates/worker/src/lib.rs`, `crates/worker-core/src/client.rs` | 와이어 칸 둘, `RunPlan` 매핑, 등록 |
| `crates/controller/src/connection_mode.rs` (새) | 저장 값 읽기·기본값 채우기·옛 부하기 판정 |
| `crates/controller/src/store/runs.rs`, `grpc/profile.rs`, `grpc/coordinator.rs`, `api/runs.rs`, `schedule/runner.rs` | 설정 칸, 매핑, 막기, 검사, 채우기 |
| `ui/src/api/connectionMode.ts` (새), `ui/src/api/schemas.ts`, `profileForm.ts`, `RunDialog.tsx`, `ScheduleForm.tsx`, `print/compare/fairness.ts` | 저장된 값 보존, 비교 인쇄의 실효 방식 |
| `.claude/skills/perf-ab/perf_ab.py`, `docs/adr/0074-connection-mode.md` | 도착률 측정 옵션, 결정 기록 |

---

### Task 1: 엔진 — 도착률 run이 연결을 이어 쓴다

**Files:**
- Create: `crates/engine/src/lanes.rs`, `crates/engine/tests/connection_mode.rs`
- Modify: `crates/engine/src/lib.rs`, `crates/engine/src/executor.rs`(`with_cookies`), `crates/engine/src/runner.rs`(`RunPlan`, `run_open_loop`), `crates/engine/tests/support/mod.rs`, `RunPlan {` 리터럴이 있는 파일 전부

**Interfaces:**
- Produces(공개): `handicap_engine::ConnectionMode { Reuse, PerIteration }` — `Debug, Clone, Copy, PartialEq, Eq, Default`(`Reuse`). `RunPlan.connection_mode: ConnectionMode`.
- Produces(crate 안):
  - `ClientSpec { cookie_mode: CookieJarMode, http_timeout: Duration, measure_phases: bool, connect_timeout: Option<Duration> }`(`Clone, Copy`)
    - `fn jar(&self, bundle: Option<&SetupBundle>) -> Option<Arc<Jar>>` — `Off`면 `None`, 아니면 벌의 쿠키를 순서대로 넣은 새 통(지금 `with_cookies`의 규칙 그대로)
    - `fn build<C: CookieStore + 'static>(&self, provider: Option<Arc<C>>) -> Result<VuClient>`
  - `LaneJar`(`CookieStore`): `fn new(Arc<Jar>) -> Self`, `fn set(&self, Arc<Jar>)`
  - `LanePool`: `fn new(spec: ClientSpec, mode: ConnectionMode) -> Result<Arc<Self>>`, `fn checkout(self: &Arc<Self>, jar: Option<&Arc<Jar>>) -> Result<Lane>`
  - `Lane`: `Deref<Target = VuClient>`, `Drop`이 통로를 돌려준다
  - `ArrivalGuard<S> { pub lane: Lane, _slot: S }`(`fn new(lane: Lane, slot: S) -> Self`. 버려지기만 하는 칸이라 이름을 `_slot`으로 둔다 — `slot`이면 `-D warnings`에 걸린다) — 도착 하나가 쥔 통로와 칸. 필드는 선언 순서로 버려지므로 통로가 먼저 돌아간다. `run_open_loop`의 `S`는 `SlotGuard`(지금 태스크 안에 있는 것을 `runner.rs`의 모듈 수준으로 옮긴다)
- Produces(테스트 지원):
  - `support::ConnServer { addr: SocketAddr, .. }`, `fn seen(&self) -> Vec<Seen>`, `fn conns(&self) -> usize`(요청을 하나라도 받은 연결 수), `fn closed_at(&self, conn: u32) -> Option<Instant>`
  - `support::Seen { conn: u32, path: String, sid: Option<String>, at: Instant }`
  - `support::spawn_conn_server(delay: Duration) -> ConnServer`

- [ ] **Step 1: 시험 서버를 쓴다** — `tokio::net::TcpListener` 위의 HTTP/1.1(연결 유지, 연결마다 태스크). `sid`는 요청의 `Cookie` 머리에서 `sid=` 값. 응답은 `delay` 뒤에 한다.
  - `/login/<vu>` → `302`, `Location: /home/<vu>`, `Set-Cookie: sid=s<vu>-<n>; Path=/`. `n`은 서버 전체에서 1씩 느는 로그인 번호.
  - `/hang` → 서버가 받은 첫 `/hang`만 3초 뒤에 답하고, 그다음부터는 바로 답한다.
  - 그 밖 → `200`, 본문 `ok`.

- [ ] **Step 2: 실패하는 통합 테스트를 쓴다** — `crates/engine/tests/connection_mode.rs`. 파일 안에 `open_plan(rps, slots, secs, mode)` 도우미를 둔다(다른 칸은 `open_loop_seconds.rs`의 `plan`과 같은 값).

  시나리오 A: 준비 스텝 `GET /login/${vu_id}`, 본 스텝 `GET /m/${vu_id}`, `cookie_jar: auto`.

```rust
// 초당 20번 · 3초 = 도착 60번, 칸 40개. 칸마다 연결이면 40개가 열린다.
// 20개가 되려면 도착 하나가 1초 넘게 걸려야 한다.
#[tokio::test(flavor = "multi_thread")]
async fn open_loop_reuses_connections_and_keeps_every_user() {
    // open_plan(20, 40, 3, Reuse), 서버 지연 5ms, 시나리오 A
    assert!(server.conns() < 20, "연결 {}개", server.conns());
    let main: Vec<_> = seen.iter().filter(|s| s.path.starts_with("/m/")).collect();
    let users: BTreeSet<&str> = main.iter().map(|s| &s.path[3..]).collect();
    assert_eq!(users.len(), 40, "모든 칸이 쓰인다");
    for s in &main {
        let want = format!("s{}-", &s.path[3..]);
        assert!(s.sid.as_deref().is_some_and(|v| v.starts_with(&want)), "{s:?}");
    }
    let logins = seen.iter().filter(|s| s.path.starts_with("/login/")).count();
    assert_eq!(logins, 40, "칸마다 준비 한 번");
}

// 칸이 다 차는 부하에서도 통로가 칸 수를 넘지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn lanes_never_exceed_max_in_flight() {
    // open_plan(100, 5, 3, Reuse), 서버 지연 100ms, 본 스텝 GET /x 하나
    assert!(server.conns() <= 5, "연결 {}개", server.conns());
}

#[tokio::test(flavor = "multi_thread")]
async fn cookies_off_sends_none_on_shared_lanes() {
    // 시나리오 A에 cookie_jar: off, open_plan(20, 10, 2, Reuse)
    assert!(server.seen().iter().all(|s| s.sid.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn lane_recovers_after_a_timed_out_request() {
    // 본 스텝 GET /hang, http_timeout 1초, open_plan(2, 1, 4, Reuse)
    let seen = server.seen();
    assert!(seen.len() >= 2, "시간 초과 뒤에도 요청이 나간다");
    assert_ne!(seen[0].conn, seen[1].conn);
    // 받은 flush의 오류 수 합 = 1(첫 요청의 시간 초과뿐)
    assert_eq!(total_errors, 1);
}
```

- [ ] **Step 3: `ConnectionMode`와 `RunPlan.connection_mode`만 더해 컴파일되게 하고 RED를 확인한다.** `RunPlan` 리터럴에는 한 줄씩 더한다(대상 = `grep -rln 'RunPlan {' crates --include='*.rs'`; `crates/worker/src/lib.rs`의 `to_run_plan`은 이 task에서 `Reuse`, 전 필드 구조분해 시험에도 칸을 더해 단언한다).

  Run: `cargo nextest run -p handicap-engine --test connection_mode`
  Expected: `open_loop_reuses_connections_and_keeps_every_user` FAIL(「연결 40개」). 나머지 셋은 통과할 수 있다(지금 동작이 지키는 성질).

- [ ] **Step 4: `lanes.rs`를 쓴다.**
  - `VuClient::with_cookies`의 쿠키 통 만들기를 `ClientSpec::jar`로, 나머지를 `VuClient::with_provider<C: CookieStore + 'static>(provider: Option<Arc<C>>, timeout, measure_phases, connect_timeout) -> Result<Self>`로 옮긴다. `new`·`with_timeout`·`with_cookies`의 서명과 동작은 그대로 두고 새 함수를 부른다.
  - `LanePool::new`는 클라이언트를 하나 만들어 본다 — 만들 수 없는 설정이면 지금처럼 run이 부하 없이 실패한다. `Reuse`면 그것을 쉬는 통로로 넣어 둔다. 만든 것만으로는 연결이 열리지 않는다.
  - `checkout`: 스택(`Mutex<Vec<_>>`)에서 `pop`, 없으면 새로 만든다. `Auto`면 받은 쿠키 통을 `LaneJar::set`으로 끼운다.
  - `Lane`의 `Drop`: `std::thread::panicking()`이면 버리고, 아니면 `push`한다.
  - 이 task에서 `PerIteration`은 `Reuse`와 같게 둔다. 이 값을 만드는 곳은 Task 3 전까지 테스트뿐이고, Task 2가 채운다.

- [ ] **Step 5: 단위 테스트**(`lanes.rs`의 `#[cfg(test)]`)

```rust
fn last_returned_lane_is_reused_first()   // a·b를 꺼내 a, b 순서로 돌려주면 다음 checkout은 b(쿠키 통 Arc가 ptr_eq)
fn lane_jar_reads_and_writes_only_the_current_jar() // 통 A에 쿠키를 넣고 B로 바꾸면 cookies()가 None, B에 쓴 것은 A에 없다
async fn panicked_task_drops_its_lane()   // Lane을 쥔 태스크가 패닉하면 쉬는 통로 수가 늘지 않는다
fn arrival_guard_returns_lane_before_slot() // S = 버려지는 순간 쉬는 통로 수를 적는 탐침. 적힌 값 == 1
```

- [ ] **Step 6: `run_open_loop`를 배선한다.** `pool: Vec<Arc<VuClient>>`를 `jars: Vec<Option<Arc<Jar>>>`(칸마다 `spec.jar(bundle_for(..))`)와 `lanes: Arc<LanePool>`로 바꾼다. 도착 태스크 안에서 `SlotGuard`를 먼저 만들고 통로를 꺼낸 뒤, 둘을 `ArrivalGuard`로 묶어 쥔다. 꺼내기에 실패하면 `SlotGuard`가 칸을 돌려주고, 지금의 「arrival failed」 경고와 같은 줄을 남기고 끝낸다.

- [ ] **Step 7: GREEN 확인**

  Run: `cargo nextest run -p handicap-engine`
  Expected: 전부 PASS. `setup_bundles_memory`·`setup_bundles_growth`·`open_loop_memory`의 한도는 바꾸지 않는다. `open_loop_memory`는 이제 통로가 재는 구간 안에서도 생길 수 있어 여유가 줄었다(검토자 실측 도착당 최대 35바이트, 한도 60). 넘으면 그 시험의 `max_in_flight`를 줄여 구간 안에 생길 통로 수를 묶고, 그래도 넘으면 멈추고 보고한다.

- [ ] **Step 8: 되돌려 확인** — ① `checkout`이 스택을 보지 않고 늘 새로 만들게 하면 첫 테스트가 RED ② `ArrivalGuard`의 두 필드 순서를 바꾸면 `arrival_guard_returns_lane_before_slot`이 RED. `lanes_never_exceed_max_in_flight`는 순서가 틀려도 잡지 못한다(검토자 실측: 20번 중 0번) — 상한만 보는 시험이다.

- [ ] **Step 9: 커밋** — `fix(engine): 도착률 run이 연결을 이어 쓰게 함 (connection-mode A1)`

---

### Task 2: 엔진 — 반복마다 새 연결

**Files:**
- Modify: `crates/engine/src/lanes.rs`, `crates/engine/src/runner.rs`(`run_vu`, `run_vu_curve`, 호출부, `client_for` 삭제), `crates/engine/tests/connection_mode.rs`

**Interfaces:**
- Consumes: Task 1의 `ClientSpec`, `LanePool`, `Lane`, `ConnServer`.
- Produces: `VuConn`
  - `fn new(spec: ClientSpec, mode: ConnectionMode, jar: Option<Arc<Jar>>) -> Result<Self>` — 클라이언트를 하나 만든다(지금처럼 첫 반복 전에 설정 오류를 낸다).
  - `fn begin(&mut self) -> Result<&VuClient>` — `Reuse`: 늘 같은 것. `PerIteration`: 앞 반복의 것이 남아 있으면 버리고, 아직 쓰지 않은 첫 클라이언트가 있으면 그것을, 없으면 새로 만들어 준다.
  - `fn end(&mut self)` — `PerIteration`이면 클라이언트를 버린다. `Reuse`면 아무 일도 하지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다.** 시나리오 B: 본 스텝 `GET /a/${vu_id}`, `GET /b/${vu_id}`. 아래에서 `count("/a/")`는 그 경로로 시작하는 요청 수다. 마감이 반복 중간에 와도 `/a/`를 보낸 반복마다 연결은 하나다.

```rust
async fn per_iteration_open_loop_opens_one_connection_per_iteration()
    // open_plan(20, 10, 2, PerIteration), 시나리오 B
    // assert_eq!(server.conns(), count("/a/")); assert!(count("/a/") >= 30);
    // 연결마다 요청은 많아야 2개
async fn per_iteration_closed_loop_keeps_the_session()
    // 고정 VU 2, 2초, run think 200ms, 시나리오 A(준비 로그인)
    // 준비와 첫 본 반복이 한 연결: assert_eq!(server.conns(), count("/m/"))
    // assert!(count("/m/") >= 6); /m/의 sid는 모두 Some("s<vu>-…"); 로그인은 VU마다 1번
async fn per_iteration_closes_before_run_think()
    // 고정 VU 1, 3초, run think 1초, 본 스텝 GET /a/0
    // 첫 연결의 closed_at - 그 요청의 at < 500ms
async fn per_iteration_vu_curve_keeps_session_across_park()
    // vu_stages 1 → 0 → 1 (각 2초, 계단은 0초 구간으로), 스텝 think 100ms, 시나리오 A
    // 로그인 1번, /m/의 sid가 모두 같다, 쉬는 구간의 가운데 시각에 열린 연결 0개
async fn per_iteration_keeps_bundle_cookies()
    // setup_bundles 하나(sid=bundle, 주소 = 서버), 고정 VU 1·1초와 open_plan(20, 2, 1, PerIteration) 둘 다
    // 모든 요청의 sid == Some("bundle")
async fn reuse_keeps_one_connection_per_vu()
    // 고정 VU 3·1초, 그리고 vu_stages 3명 1초, Reuse: assert_eq!(server.conns(), 3)
```

- [ ] **Step 2: RED 확인**

  Run: `cargo nextest run -p handicap-engine --test connection_mode`
  Expected: `per_iteration_*` 가운데 연결 수·닫힌 시각을 보는 넷이 FAIL. `per_iteration_keeps_bundle_cookies`와 `reuse_keeps_one_connection_per_vu`는 지금도 PASS.

- [ ] **Step 3: 구현한다.**
  - `LanePool`: `PerIteration`이면 `checkout`이 늘 받은 쿠키 통으로 새 클라이언트를 만들고, `Drop`은 버린다.
  - `run_vu`·`run_vu_curve`: 클라이언트를 `VuConn`으로 바꾼다. `begin`은 데이터셋 행을 넣은 뒤(`if stop` 다음), 준비 구간 앞에서 부른다. `end`는 `run_main_steps`가 끝난 직후, 결과를 가르기 **전에** 부른다 — run 단위 생각 시간과 VU 곡선의 쉬는 구간이 모두 그 뒤에 온다. VU 곡선에서 준비가 `Aborted`로 끝나 쉬러 가는 길에도 `end`를 부른다.
  - VU 곡선의 `begin` 실패는 다른 오류 길처럼 `clear_slot` 뒤에 돌려준다.
  - `client_for`를 지운다.

- [ ] **Step 4: GREEN 확인** — `cargo nextest run -p handicap-engine` 전부 PASS.

- [ ] **Step 5: 되돌려 확인** — `end` 호출을 run 단위 생각 시간 뒤로 옮기면 `per_iteration_closes_before_run_think`가 RED, 새 클라이언트에 빈 쿠키 통을 주면 `per_iteration_closed_loop_keeps_the_session`이 RED.

- [ ] **Step 6: 커밋** — `feat(engine): 반복마다 새 연결로 부하를 줌 (connection-mode A1)`

---

### Task 3: 와이어·부하기

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`, `crates/worker/src/lib.rs`(`to_run_plan`), `crates/worker-core/src/client.rs`(`Register` 만드는 자리), `pb::Profile {`·`Register {` 리터럴
- Create: `crates/proto/tests/connection_mode_wire_test.rs`

**Interfaces:**
- Consumes: `handicap_engine::ConnectionMode`, `RunPlan.connection_mode`.
- Produces: `pb::Profile.connection_mode: u32`(18), `pb::Register.applies_connection_mode: bool`(16).

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `connection_mode_wire_test.rs`: `request_mix_wire_test.rs`의 방식대로 `Register` 16번과 `Profile` 18번의 인코딩 바이트를 확인하고, 칸이 없는 메시지는 `false`·`0`으로 읽힌다.
  - 워커: `c1_pb_profile`에 `connection_mode: 1`을 넣고 `ConnectionMode::PerIteration`을 단언한다. 별도 테스트 `connection_mode_other_values_mean_reuse`: 0과 7이 `Reuse`.
  - worker-core: `register_announces_applies_connection_mode` — `register_announces_runs_request_mix`와 같은 두 경우(run마다 띄운 것, 유휴 풀)에서 참.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-proto -p handicap-worker -p handicap-worker-core`가 컴파일 오류(없는 칸)로 실패한다.
- [ ] **Step 3: 구현한다.** proto 주석은 이웃 칸의 문체로 뜻과 「없으면 어떤 뜻인지」를 한 줄에 적는다. `crates/controller/src/grpc/profile.rs`의 매핑은 이 task에서 0이다. 컨트롤러 시험의 `Register` 리터럴에는 모두 `applies_connection_mode: true`를 더한다 — 다른 능력이 거짓인 옛 부하기 흉내도 마찬가지다(그 시험이 보려는 이유가 그대로 나오게).
- [ ] **Step 4: GREEN 확인** — 위 명령과 `cargo build --workspace --tests`.
- [ ] **Step 5: 커밋** — `feat(proto,worker): 연결 방식 와이어 칸 (connection-mode A1)`

---

### Task 4: 컨트롤러 — 저장·검사·기본값·옛 부하기 막기

**Files:**
- Create: `crates/controller/src/connection_mode.rs`, `crates/controller/tests/connection_mode_api_test.rs`
- Modify: `crates/controller/src/lib.rs`, `store/runs.rs`(`Profile` 끝), `grpc/profile.rs`, `grpc/coordinator.rs`(`WorkerCaps`, 풀 항목, 등록 읽기, `reject_old_worker`, 글), `api/runs.rs`(`validate_run_config_with`, `create`, `RunNeeds`, `pool_old_worker_violation`), `schedule/runner.rs`, `crates/controller/tests/common/mod.rs`(`Caps`에 `applies_connection_mode`, `CURRENT`는 참), `Profile {`·`WorkerCaps {` 리터럴

**Interfaces:**
- Consumes: Task 3의 두 와이어 칸.
- Produces:
  - `store::Profile.connection_mode: Option<String>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`)
  - `connection_mode::ConnectionMode { Reuse, PerIteration }`: `fn parse(&str) -> Option<Self>`, `fn to_wire(self) -> u32`, `fn of(&Profile) -> Self`(없음·모르는 값 = `Reuse`)
  - `connection_mode::fill_default(p: &mut Profile)` — 없으면 `Some("reuse")`
  - `connection_mode::needs_capable_worker(p: &pb::Profile) -> bool` — `connection_mode == 1`이거나 도착률 run(`target_rps`가 있거나, `stages`가 비지 않았거나, `request_mix`가 있음)
  - `WorkerCaps.applies_connection_mode`, `CoordinatorState::pool_workers_without_connection_mode(&self, ids: &[String]) -> Vec<String>`
  - `old_worker_connection_mode_message(worker_ids: &[String], per_iteration: bool) -> String`

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `connection_mode_api_test.rs`(`latency_basis_api_test.rs`의 도우미 방식):
    - 설정 없이 만든 run의 `profile.connection_mode`가 `"reuse"`(고정 VU와 `target_rps` 둘 다), `"per_iteration"`은 그대로 돌아온다.
    - `"keep"`은 run·프리셋·스케줄 생성에서 모두 400이고 글이 `connection_mode must be "reuse" or "per_iteration"`이다.
    - 설정 없이 저장한 프리셋·스케줄의 응답에는 키가 없다.
  - `schedule/runner.rs`: 설정이 없는 스케줄을 발사하면 run에는 `"reuse"`가 저장되고 스케줄 행에는 여전히 키가 없다.
  - `connection_mode.rs`: `needs_capable_worker` 표 — 고정 VU·VU 곡선 × 이어 쓰기 = 거짓, 고정 VU·VU 곡선 × 새 연결 = 참, `target_rps`·`stages`·`request_mix` × 이어 쓰기 = 참.
  - `grpc/profile.rs`: `c1_profile`에 `Some("per_iteration")`, 기대값에 `1`.
  - `coordinator.rs`: `reject_old_worker` — 새 능력만 없는 부하기로 위 표의 다섯 줄을 확인한다. 능력이 여럿 없으면 지금 있는 이유가 먼저다(요청별 목표 run + 둘 다 없는 부하기 = 요청별 목표 글).
  - 풀(Review Focus 5): 새 부하기 `new-a`와 옛 부하기 `old-b`가 있는 풀에서 `target_rps` run → 400, 글에 `old-b`가 있고 `new-a`는 없다, `pool_idle_count() == 2`. 같은 풀에서 고정 VU 이어 쓰기 run은 만들어진다.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller connection_mode`가 컴파일 오류로 실패한다.
- [ ] **Step 3: 구현한다.**
  - `create`와 스케줄 발사는 `normalize_steady` 바로 뒤에서 `fill_default`를 부른다. 프리셋·스케줄 저장은 부르지 않는다.
  - `reject_old_worker`(능력이 모두 참일 때)와 `pool_old_worker_violation`(필요한 것이 없을 때)의 머리 조기 반환 조건에 새 항을 더한다.
  - 두 막는 자리는 배정에 실린 `pb::Profile`로 `needs_capable_worker`를 부른다(풀 = `launch.assignment.profile`, 등록 = `rw.base.profile`). 검사 순서는 맨 뒤다.
  - 글(그대로):
    - 새 연결: `부하기 {subject} 옛 버전이라 「반복마다 새 연결」로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리세요`
    - 이어 쓰기 도착률: `부하기 {subject} 옛 버전이라 도착률 방식에서 연결을 이어 쓰지 못합니다 — 그 부하기를 새 버전으로 올리세요`
  - `reject_old_worker`·`pool_old_worker_violation`·`WorkerCaps`·`to_proto_profile`의 문서 주석에 있는 이유 목록과 칸 수를 고친다.
- [ ] **Step 4: GREEN 확인** — `cargo nextest run -p handicap-controller`와 `cargo nextest run -p handicap-verify`. 옛 부하기 시험이 새 이유로 깨지면, 그 시험이 보려는 능력만 거짓이 되게 `applies_connection_mode: true`를 더한다. `old_run_bytes_test`의 기대 파일은 고치지 않는다.
- [ ] **Step 5: 되돌려 확인** — `create`의 `fill_default`를 빼면 첫 API 테스트가 RED, 스케줄 쪽을 빼면 발사 테스트가 RED.
- [ ] **Step 6: 커밋** — `feat(controller): 연결 방식을 저장하고 옛 부하기를 막음 (connection-mode A1)`

---

### Task 5: UI — 저장된 연결 방식을 잃지 않는다

**Files:**
- Create: `ui/src/api/connectionMode.ts`, `ui/src/api/__tests__/connectionMode.test.ts`, `ui/src/components/run/__tests__/connectionMode.carry.test.tsx`
- Modify: `ui/src/api/schemas.ts`, `ui/src/components/run/profileForm.ts`, `RunDialog.tsx`, `ScheduleForm.tsx`, `ui/src/print/compare/fairness.ts`, `ui/src/print/compare/__tests__/fairness.test.ts`

**Interfaces:**
- Produces: `type ConnectionMode = "reuse" | "per_iteration"`; `effectiveConnectionMode(p: Profile): ConnectionMode | null` — 저장된 값, 없으면 VU run은 `"reuse"`·도착률 run은 `null`(판별은 `deriveLoadMode`); `ProfileFormInput.connectionMode?: ConnectionMode`.

- [ ] **Step 1: 실패하는 테스트를 쓴다.**
  - `ProfileSchema`가 두 값을 보존하고, 키가 없으면 결과에도 없다. 모르는 값은 거절한다.
  - `effectiveConnectionMode`: 저장된 값 둘, 키 없는 고정 VU·VU 곡선 = `"reuse"`, 키 없는 `target_rps`·`stages`·`request_mix` = `null`.
  - 화면: `per_iteration`이 든 설정으로 연 `RunDialog`(다시 실행), 그 프리셋을 불러온 `RunDialog`, 그 스케줄을 고치는 `ScheduleForm`이 보내는 설정에 `connection_mode: "per_iteration"`이 있다. 새로 연 `RunDialog`가 보내는 설정에는 키가 없다(서버가 채운다). `per_iteration` 프리셋 다음에 키 없는 프리셋을 불러오면 키가 없다.
  - 비교 인쇄: 키 없는 고정 VU run 대 `"reuse"` 고정 VU run은 다른 설정이 없다. 키 없는 도착률 run 대 `"reuse"` 도착률 run은 `F.other`가 나온다.
- [ ] **Step 2: RED 확인** — `cd ui && pnpm vitest run src/api src/components/run src/print/compare`.
- [ ] **Step 3: 구현한다.** 스키마는 `.optional()`이고 기본값을 두지 않는다. 두 화면은 상태 하나(`connectionMode`)를 저장된 값으로 시작하고 `RunDialog`의 `loadPreset`이 다시 채운다. 고르는 칸은 만들지 않는다. `fairness.ts`의 `otherValues`는 `connection_mode` 자리에 `effectiveConnectionMode(p)`를 넣는다.
- [ ] **Step 4: GREEN 확인** — `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 저장된 연결 방식을 다시 실행·프리셋·스케줄에서 보존 (connection-mode A1)`

---

### Task 6: 측정·라이브 확인·결정 기록

**Files:**
- Modify: `.claude/skills/perf-ab/perf_ab.py`, `.claude/skills/perf-ab/SKILL.md`, `crates/engine/CLAUDE.md`, `CLAUDE.md`(ADR 색인 한 줄)
- Create: `docs/adr/0074-connection-mode.md`

- [ ] **Step 1: `perf_ab.py`에 `--target-rps N`·`--max-in-flight M`을 더한다.** 둘을 함께 줘야 하고(하나만이면 `ap.error`), 주면 설정이 `{"target_rps": N, "max_in_flight": M, "duration_seconds": secs}`가 된다. 안 주면 지금과 같다. SKILL.md 옵션 줄에 적는다.
- [ ] **Step 2: 성능을 잰다**(다른 빌드가 없을 때, 하나씩).
  - `python3 .claude/skills/perf-ab/perf_ab.py --base-ref master`
  - `python3 .claude/skills/perf-ab/perf_ab.py --base-ref master --skip-build --target-rps 5000 --max-in-flight 500`
  - 범위가 겹치면 「변화 없음(측정 한계 ±N%)」으로 적는다. 겹치지 않고 느려졌으면 멈추고 사용자에게 알린다.
- [ ] **Step 3: 재현 run으로 라이브 확인.** 이 워크트리에서 빌드한 `./target/debug/controller`와 `target/debug/worker`, 전용 포트와 DB(`/live-verify`). 연결 수는 스크래치 asyncio 응답기로 센다(keep-alive, 20ms 응답, `GET /__c`가 `[연결 수, 요청 수]`를 돌려준다. `live-verify/responder.py`는 연결을 세지 않는다. 저장소에 넣지 않는다).
  - 도착률 곡선 3/s 110초 → 12/s 30초, `max_in_flight` 300, 약 684요청: 고치기 전 연결 370개. 고친 뒤 응답기가 센 연결이 10개 이하(응답 20ms에 초당 12번이라 겹치는 반복이 거의 없다).
  - 같은 부하 10초짜리를 `per_iteration`으로: 연결 수 = 요청 수.
  - 고정 VU 10·10초를 두 방식으로: 이어 쓰기 = 연결 10개, 새 연결 = 연결 수 = 요청 수(포트를 아끼려고 run think 200ms).
  - UI: 새로 만든 run의 리포트 화면이 열리고, `per_iteration` run을 「다시 실행」으로 연 뒤 만든 run의 저장 값이 `per_iteration`이다.
- [ ] **Step 4: ADR-0074를 쓴다** — 맥락(재현 숫자), 결정(사용자와 연결을 따로 관리, 두 방식, 새 run에 늘 저장, 옛 부하기 막기), 고르지 않은 안(spec §4), 결과(연결 수가 줄어 연결 단위 로드밸런서에서 낮은 도착률이 일부 서버에 몰릴 수 있음, 옛 run과 비교할 때 낮은 계단이 빨라 보일 수 있음, Step 2·3의 숫자). `CLAUDE.md` 색인에는 한 줄만.
- [ ] **Step 5: `crates/engine/CLAUDE.md`에 함정 한 줄** — 통로와 칸은 `ArrivalGuard`로 묶어 쥐고(필드 순서 = 돌려주는 순서), 새 클라이언트 설정은 `ClientSpec::build` 한 곳에 더한다.
- [ ] **Step 6: 커밋** — `docs: ADR-0074 연결 방식과 A1 측정 결과 (connection-mode A1)`
