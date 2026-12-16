# 맞춘 시계로 기록 (usage-fixes 2b) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 풀 부하기가 run 할당에 실린 시계 차이를 빼서 모든 기록 시각(엔진 창 초·open-loop 시작·준비 구간 끝·부하기 상태 초)을 컨트롤러 시계로 찍고, 리포트 상자가 부하기마다 「기록 맞춤」/「맞추지 않음」과 「맞춘 뒤 남은 차이」를 보인다.

**Architecture:** 엔진에 값 형 `RunClock`(`Wall{skew_ms}` | `Aligned{base, origin}`)을 두고 `RunPlan.clock`으로 모든 기록 시각 자리에 넘긴다. 컨트롤러는 풀 스트림 표본을 `PoolEntry`의 공유 고리에 모으고(유휴 사슬 1..=5로 미리 잼), 할당 때 최선의 offset을 `RunAssignment.clock_offset_ms`에 실어 보내며 같은 값을 `run_workers.clock_applied_ms`에 남긴다. 보정한 스트림의 2a 열은 run을 안 뒤 표본(run 사슬 6..=10)으로만 써서 「남은 차이」를 독립 값으로 만든다.

**Tech Stack:** Rust(tonic/prost, sqlx SQLite, tokio), TypeScript/React(Zod, vitest/RTL, Tailwind).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-16-usage-fixes-2b-design.md`(R1–R8·R6b, 「한계」·「검증」). 시각 기준 목업: `docs/superpowers/mockups/2026-12-16-clock-offset-2b.html`(사용자 확인 2026-12-16 — 그린 그대로). 2a 배경: ADR-0069, `docs/superpowers/plans/2026-12-16-usage-fixes-2a.md`.

## Global Constraints

- proto: `RunAssignment.clock_offset_ms = 12`(`optional int64`), `Register.applies_clock_offset = 9`(`bool`). 새 `worker-core`는 `applies_clock_offset: true`. 뜻은 2a와 같은 「부하기 시계 − 컨트롤러 시계」 ms.
- `RunClock::new(skew_ms, Some(o))`: `base = PC 벽시계 + skew_ms − o`(ns `Duration`), 그 뒤 `base + origin.elapsed()`. `|o| > 86_400_000` 또는 base가 기점 앞 → `Wall{skew_ms}` + `warn!` 한 번. 모든 더하기·빼기는 포화, 1970 이전 = 0.
- `RunClock::default()` = `Wall{skew_ms: 0}` — 낸 값이 옛 `current_second()`·`epoch_millis()`·`chrono::Utc::now().timestamp_millis()`와 같다(1970 이후).
- **Pong 시각은 바꾸지 않는다**(PC 벽시계 + 밀기, ADR-0069 결정 1).
- 시험용 시계 밀기 `HANDICAP_DEBUG_CLOCK_SKEW_MS`는 이제 엔진 기록·부하기 상태 시각도 민다. 경고 문구: 「시험용 시계 밀기 {n} ms가 켜져 있음 — 이 부하기의 시각이 실제와 다름」.
- 사슬: 유휴 사슬 nonce `1..=5`(풀 수락 Ping 직후), run 사슬 `6..=10`(run을 안 때). 스트림당 사슬 Ping 최대 10개. 심장박동·수락 Ping은 nonce 0.
- 할당 표본 나이 상한 `clock_max_age_ms = max(600_000, 2 × pool_heartbeat_interval_seconds × 1000)`, 할당마다 설정을 읽는다. 최선 = 최소 rtt(같으면 나중).
- 저장: migration **0035**(Rust-guarded ALTER, `/new-migration`), `run_workers.clock_applied_ms INTEGER`(NULL = 맞추지 않음), **`INSERT OR IGNORE` 때 같이 넣는다**(따로 UPDATE 없음).
- run마다 띄운 부하기(run id를 실은 `Register`, `Resend` 포함)는 칸 없음·NULL.
- 잠금(`runs`/`pool`)을 쥔 채 DB를 부르지 않는다. 공유 표본 넣기는 `pool` 잠금만 잠깐.
- UI 문구는 `ko.workerHealth` 경유(ADR-0035), 마이너스 U+2212 `−`. 문구는 목업 글자 그대로(아래 Task 8 표).
- 인쇄 보고서·CSV/XLSX·비교·TUI는 건드리지 않는다. 요청 내용 속 시각(`genvars.rs`·`reqgen.rs`)은 바꾸지 않는다.
- 커밋: `git commit -F <파일>`(끝에 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`), 파이프·`--no-verify` 금지, 판정은 `; echo exit=$?` 대신 단독 호출 + `git log -1`, cargo-영향 커밋은 단일 foreground 호출(600000 ms). 의도적으로 바꾼 2a 테스트는 커밋 메시지에 「의도적 변경」으로 이름을 적는다.

## Review Focus

1. **같은 `--worker-id`로 다시 연결한 풀 부하기**(다른 PC일 수 있음) — 옛 세대 스트림의 늦은 Pong이나 새 등록 전 표본이 할당 값에 쓰이면 안 된다 → Task 6 `pool_sample_from_old_generation_dropped`·`reregister_clears_clock_samples`.
2. **유휴 사슬이 끝나기 전에 run을 받음** — 늦은 유휴 Pong(nonce 2..5)이 run 사슬을 움직이거나 사슬 Ping이 10개를 넘으면 안 된다 → Task 4 `late_idle_pong_does_not_move_run_chain`·`total_chain_pings_at_most_ten`, Task 6 스트림 테스트 `idle_then_run_chain_total_at_most_ten`.
3. **와이어로 터무니없는 offset**(`i64::MAX`·`−86_400_001`) — 패닉 없이 `Wall`로 떨어지고 run은 지금처럼 돈다 → Task 1 `aligned_out_of_range_falls_back_to_wall`·`aligned_base_before_epoch_falls_back`.
4. **보정한 스트림에서 run 전 표본이 rtt가 더 작음** — 2a 열이 그 표본으로 써지면 「남은 차이」가 늘 0이 된다(순환) → Task 4 `after_run_only_ignores_pre_run_samples`, Task 6 `corrected_stream_columns_use_post_run_samples_only`.
5. **맞춘 부하기가 하나도 없는 리포트**(옛 run·이 PC 안 부하기) — 요약·주황·안내가 2a와 글자 하나 다르지 않아야 한다 → Task 8 `no_corrected_worker_matches_2a_output`.

---

### Task 1: 엔진 `RunClock` + 모든 기록 시각 자리

**Files:**
- Create: `crates/engine/src/run_clock.rs`
- Modify: `crates/engine/src/lib.rs`(`pub mod run_clock; pub use run_clock::RunClock;`)
- Modify: `crates/engine/src/runner.rs`(`RunPlan` :59에 `pub clock: RunClock`; 시각 자리 `:192`·`:239`·`:1412`·`:1566`·`:2030`·`:2106`·`:2355`; `Aggregator::with_basis` 세 곳 `:187`·`:1357`·`:2023`, `OpenLoopCounters`·`SectionStats` 만드는 자리; `epoch_millis` :2641 **삭제**)
- Modify: `crates/engine/src/aggregator.rs`(`:328`·`:343` → `self.clock.now_s()`; `current_second()` :591과 `SystemTime` import **삭제** — 일반 코드에 남기면 쓰지 않는 함수 경고가 clippy `-D warnings`에서 오류)
- Modify: `crates/engine/src/open_loop_counters.rs`(`new(start_second, clock)`, `:58` → `self.clock.now_s()`; 테스트 도우미 `:116`은 `RunClock::default().now_s()`)
- Modify: `crates/engine/src/section.rs`(`SectionStats`에 `clock`, `shared(basis, clock)`, `:408`)
- Modify: `RunPlan {` 리터럴 **54곳**(원장 명령에서 `-> RunPlan {` 반환형 줄을 뺀 수 — `crates/engine/tests/*`·`crates/worker/src/lib.rs:742`·`crates/worker/tests/abort_and_env.rs`·`crates/controller/tests/stair_watermark_test.rs`) — `clock: RunClock::default(),`만 더한다
- Test: `run_clock.rs` 인라인, `crates/engine/tests/run_clock.rs`(새)

**Interfaces:**
- Produces (`handicap_engine::RunClock`, `#[derive(Debug, Clone, Copy, PartialEq, Eq)]`):
  - `enum RunClock { Wall { skew_ms: i64 }, Aligned { base: Duration, origin: Instant } }`, `impl Default`(= `Wall{skew_ms:0}`)
  - `pub const MAX_ABS_OFFSET_MS: i64 = 86_400_000;`
  - `pub fn new(skew_ms: i64, offset_ms: Option<i64>) -> Self` — `new_at(skew_ms, offset_ms, wall_since_epoch(), Instant::now())`
  - `pub fn new_at(skew_ms: i64, offset_ms: Option<i64>, wall: Option<Duration>, origin: Instant) -> Self` — 순수(경고만 냄). `wall: None` = 벽시계가 기점 앞.
  - `pub fn now(&self) -> Duration` — `now_at(wall_since_epoch(), Instant::now())`
  - `pub fn now_at(&self, wall: Option<Duration>, now: Instant) -> Duration` — 순수. `Wall`: `(wall 또는 0) ± skew` 포화; `Aligned`: `base + now.saturating_duration_since(origin)` 포화.
  - `pub fn now_ms_at(&self, wall: Option<Duration>, now: Instant) -> i64`, `pub fn now_s_at(&self, wall: Option<Duration>, now: Instant) -> i64` — 순수(`now_at` + 변환: `as_millis()` → i64 포화, `as_secs()` → i64 포화). `now_ms()`/`now_s()`는 이것들을 실제 시간으로 부른다.
  - `pub fn now_ms(&self) -> i64`, `pub fn now_s(&self) -> i64`
  - `pub fn is_aligned(&self) -> bool`
- Produces: `RunPlan.clock: RunClock`; **`Aggregator::with_basis(loop_breakdown_cap: u32, basis: LatencyBasis, clock: RunClock) -> Self`**(시계를 필수 인자로 — 빠뜨리면 컴파일 오류; `Aggregator::new(cap)`은 테스트용으로 `Wall{0}`); `OpenLoopCounters::new(start_second: i64, clock: RunClock)`; `SectionStats::shared(basis: LatencyBasis, clock: RunClock) -> SharedSectionStats`, `SectionStats::clock(&self) -> RunClock`.

- [ ] **Step 1: 실패하는 단위 테스트**(`run_clock.rs` 인라인, 시간 소스 주입)
  - `wall_zero_matches_old_functions`: 여러 `wall`(`Duration::new(1_765_000_000, 999_999_999)`, `Duration::new(1_765_000_000, 500_000)`, `Duration::ZERO`, `Duration::from_millis(1_500)`)에서 `Wall{0}.now_s_at(Some(w), i)`·`now_ms_at(Some(w), i)`가 옛 식 그대로 적은 지역 함수(`|w: Duration| w.as_secs() as i64`·`w.as_millis() as i64`)와 같고, `wall = None`이면 둘 다 0(옛 `unwrap_or(0)`). 특히 `999_999_999` ns에서 ms = `…_999`(올림 없음).
  - `wall_skew_adds_and_saturates`: `Wall{2000}` at 10 s → 12 s; `Wall{-2000}` at 1 s → 0(포화); `Wall{i64::MAX}`·`Wall{i64::MIN}` 패닉 없음.
  - `aligned_base_subtracts_offset`: `new_at(0, Some(2000), Some(100 s), o)` → `now_at(_, o)` = 98 s; `Some(-2000)` → 102 s; `new_at(2000, Some(2000), Some(100 s), o)` → 100 s(밀린 PC + 맞게 잰 차이 = 실제 시각).
  - `aligned_advances_by_elapsed_and_ignores_wall`: `now_at(Some(5 s), o + 1500 ms)` = base + 1.5 s(주입한 벽시계를 바꿔도 같음 — 안 튐).
  - `aligned_out_of_range_falls_back_to_wall`: `Some(86_400_001)`·`Some(-86_400_001)`·`Some(i64::MAX)`·`Some(i64::MIN)` → `Wall{skew_ms}`; `Some(86_400_000)` → `Aligned`(경계 포함).
  - `aligned_base_before_epoch_falls_back`: `new_at(0, Some(5000), Some(1 s), o)` → `Wall{0}`; `new_at(0, Some(0), None, o)` → `Wall{0}`.
  - `now_ms_now_s_saturate`: `Aligned{base: Duration::MAX, ..}`의 `now_ms()`/`now_s()` = `i64::MAX`.
- [ ] **Step 2: 실패하는 엔진 통합 테스트**(`crates/engine/tests/run_clock.rs`, wiremock 응답기 — 패턴은 `tests/setup_steps.rs`·`tests/open_loop_seconds.rs`)
  모든 aligned 테스트의 공통 단언(`ws`/`we` = run 앞뒤에 잰 벽시계 초): ① 모든 초가 `[ws − 3, we − 1]` 안 ② **`min(ts_second) ≤ ws − 1`**(밀리지 않았으면 최소가 `ws`라 실패 — 범위만으로는 이빨이 없다) ③ **같은 `(step_id, ts_second)`가 두 flush에 나오지 않음**(플러셔가 벽시계로 `now_s`를 잡으면 집계기 초보다 2초 앞서 아직 안 끝난 초를 꺼내 창이 쪼개진다). ③은 **`windows`·`open_loop_seconds`에만** — 둘은 잠금 안에서 초를 읽는다. `active_vu_samples`는 감독 루프가 잠금 밖에서 초를 읽어(`runner.rs:1566` 뒤 `agg.lock()`) 지금 코드에서도 드물게 다음 flush에 다시 나올 수 있으므로 ①②만.
  - `aligned_clock_shifts_window_and_setup_seconds`: 준비 스텝 1개 + 본 스텝 1개, closed-loop `vus 1`, 3초, `clock: RunClock::new(0, Some(2000))` → `windows` 공통 단언, 준비 구간 `section_outcomes[*].last_done_ms`가 `[ws·1000 − 3000, we·1000 − 1000]` 안이고 `≤ 벽시계 ms − 1000`.
  - `aligned_clock_shifts_open_loop`: `target_rps` open-loop 3초, 같은 시계 → `windows`·`open_loop_seconds` 공통 단언, `open_loop_started_at_ms ∈ [ws·1000 − 3000, ws·1000 − 1000]`.
  - `aligned_clock_shifts_vu_curve`: `vu_stages` **`[{target: 4, duration: 3s}]`**(패턴 `tests/vu_curve.rs` — 0에서 오르는 곡선이라 `round(rate_at) ≥ 1`인 첫 VU가 약 0.375초에 떠서 ②가 성립; `target 1`이면 첫 VU가 1.5초라 ②가 흔들린다), 같은 시계 → `windows` ①②③, `active_vu_samples` ①②.
  - `default_clock_records_wall_seconds`: `RunClock::default()`면 `windows`가 `[ws, we]` 안(회귀).
- [ ] **Step 3: RED 확인** — `cargo nextest run -p handicap-engine -E 'test(run_clock)'` → 컴파일 오류(`RunClock` 없음).
- [ ] **Step 4: 구현** — `run_clock.rs`, `RunPlan.clock` + 리터럴 54곳(기계적), 「Files」의 시각 자리 전부 `plan.clock`/`self.clock`으로. `Aggregator::with_basis` 세 곳은 `plan.clock`. `OpenLoopCounters::record`는 시계를 잠금 안에서 읽는다(주석 그대로 유지). `section.rs:408`은 잠근 `SectionStats`의 `clock()`으로 `now_ms()`.
- [ ] **Step 5: 엔진 기록 경로에 옛 시각 함수가 남지 않음 확인** — `grep -rn -E 'SystemTime|Utc::now|current_second\(\)|epoch_millis\(\)' crates/engine/src` → `run_clock.rs`, `genvars.rs`·`reqgen.rs`(요청 내용)만(테스트 이름 `…_current_second`는 무관). 그 밖이 나오면 고친다.
- [ ] **Step 6: GREEN + 되돌려 확인** — `cargo nextest run -p handicap-engine` 전부 통과. 되돌려 확인(각각 RED → 원복): ① `now_ms_at`을 `as_secs() * 1000`으로 → `wall_zero_matches_old_functions` RED ② `aligned`의 `− o`를 `+ o`로 → `aligned_clock_shifts_window_and_setup_seconds` RED ③ `run_scenario_vu_curve`의 플러셔 `now_s`(:1412)만 `RunClock::default().now_s()`로 → `aligned_clock_shifts_vu_curve`의 「두 flush에 같은 초 없음」 RED.
- [ ] **Step 7: 워크스페이스 빌드** — `cargo clippy --workspace --all-targets -- -D warnings`(리터럴 54곳 누락·쓰지 않는 함수 확인, in-process 전용 테스트 포함은 `--features in-process`도 한 번).
- [ ] **Step 8: 커밋** — `feat(engine): run 시계 RunClock — 모든 기록 시각을 한 시계로 (usage-fixes 2b)`.

### Task 2: 부하기 — 밀기를 엔진·부하기 상태에도 + 상태 측정이 run 시계로

**Files:**
- Modify: `crates/worker-core/src/clock.rs`(`skew_ms()` → `pub fn skew_ms()`, 경고 문구)
- Modify: `crates/worker/src/lib.rs`(`:241` 앞에서 `RunClock::new(skew_ms(), None)`을 한 번 만들어 `to_run_plan`(:735, 새 인자 `clock: RunClock`)과 `health::start`(:256)에 같이 넘김; 테스트 호출 `:1337`·`:1986`·`:2102`·`:2134`·`:2146`)
- Modify: `crates/worker/src/health/mod.rs`(`start`/`start_with`에 `clock: RunClock`; `measure_loop`이 `unix_now()` 대신 `clock.now()` — `:230`·`:243`·`:252`; `unix_now` 삭제)
- Modify: `docs/dev/lan-workers.md`(R8: 「준비 사항」에 시간 동기화 한 줄 + 밀기의 넓어진 뜻), `grep -rn HANDICAP_DEBUG_CLOCK_SKEW_MS docs crates`의 설명 줄(2a plan·spec·build-log·roadmap 같은 기록 문서는 그대로 — 현재 동작을 설명하는 `docs/dev/*`·코드 주석만)
- Test: `health/mod.rs` 인라인, `worker/src/lib.rs` 인라인

**Interfaces:**
- Consumes: Task 1 `RunClock`.
- Produces: `handicap_worker_core::clock::skew_ms() -> i64`(pub); `health::start(tx, run_id, worker_id, clock: RunClock) -> HealthTask`; `health::start_with(tx, run_id, worker_id, hostname, make_reader, clock: RunClock) -> HealthTask`; `to_run_plan(profile, vu_count, vu_offset, env, data_bindings, clock: RunClock) -> RunPlan`.

- [ ] **Step 1: 실패하는 테스트**
  - `health/mod.rs`: `lines_follow_run_clock` — `start_with(..., RunClock::new(0, Some(-5000)))`(5초 앞선 시계)로 띄워 받은 첫 줄들의 `ts_second`가 벽시계 초 + 5 ± 1. 기존 `start_with` 테스트 3곳(`:339`·`:470`·`:510`)은 `RunClock::default()`를 넘긴다.
  - `lib.rs`: `to_run_plan_carries_clock` — `to_run_plan(&p, 1, 0, BTreeMap::new(), vec![], RunClock::new(0, Some(1000)))`의 `plan.clock.is_aligned()`.
  - `worker-core/src/clock.rs`: `skew_ms`가 pub(같은 모듈 테스트로 `skew_ms() == 0` — 테스트 프로세스는 env를 바꾸지 않는다).
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-worker -p handicap-worker-core` → 컴파일 오류.
- [ ] **Step 3: 구현** — 위 Interfaces. 부하기는 `RunClock`을 **한 번** 만들어 둘에 넘긴다(두 번 만들면 `Aligned`의 기준이 서로 달라진다). 이 task에서는 offset이 늘 `None`.
- [ ] **Step 4: GREEN** — `cargo nextest run -p handicap-worker -p handicap-worker-core`; `cargo build --workspace`; 데스크톱 `cargo build --manifest-path desktop/src-tauri/Cargo.toml`(별도 workspace, `worker-core` 변경).
- [ ] **Step 5: 커밋** — `feat(worker): 시험용 시계 밀기를 기록 시각에도 + 부하기 상태를 run 시계로 (usage-fixes 2b)`.

### 확인 지점 A (orchestrator — R7, Task 3 디스패치 전)

`/live-verify` 스택: 풀 모드 컨트롤러(이 워크트리 바이너리) + 풀 부하기 3대(1대 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`) + 고정 지연 응답기. closed-loop 60초 이상 run을 만들고, 실행 중 `/api/runs/{id}/metrics`를 폴링마다 「마지막 점 ÷ 앞 10초 평균」으로 기록(60초)해 최소·중앙값·0.9 미만 폴링 수를 센다. 같은 run의 DB에서 부하기별 `run_metrics` `MIN/MAX(ts_second)`와 `runs.started_at` 간격도 적는다(US2의 「고치기 전」). `POST /api/runs` 응답 → 처음 건수 > 0 폴링까지 벽시계 시간도 적는다(US4의 「고치기 전」).
- **0.9 미만 폴링 < 3이면 멈추고 사용자에게 보고**(측정 방법이 하강을 못 봄 — 고친 뒤 숫자도 뜻이 없다).
- 숫자는 결과와 상관없이 사용자에게 보인다. 기록 → `.superpowers/sdd/2b-checkpoint-a.md`(gitignore).

### Task 3: 와이어 — 할당의 시계 값 + 부하기가 적용

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(`RunAssignment` :191에 `optional int64 clock_offset_ms = 12;`, `Register` :23에 `bool applies_clock_offset = 9;` — 주석 한 줄씩)
- Modify: `crates/worker-core/src/client.rs:184-193`(`applies_clock_offset: true`)
- Modify: `crates/worker/src/lib.rs`(Task 2의 `RunClock::new(skew_ms(), assignment.clock_offset_ms)`, 값이 있으면 `info!(clock_offset_ms, "기록 시계를 컨트롤러에 맞춤")`)
- Modify: `crates/controller/src/grpc/coordinator.rs`(`RunAssignment {` :1268에 `clock_offset_ms: None` — Task 6이 채움), `pb::Register {` 리터럴(테스트 :4518·:4584·:7138·:7824·:7880·:7922·:8651·:8799·:8946·:9000·:9063)에 `applies_clock_offset: false`
- Modify: `crates/controller/tests/pool_register_ping_test.rs:44`·`pool_control_across_runs_test.rs:266`·`clock_offset_stream_test.rs:92`(`applies_clock_offset: false`), `crates/proto/tests/run_assignment_env_test.rs`(:13·:65·:121 리터럴)
- Test: `run_assignment_env_test.rs`, `worker/src/lib.rs` 인라인, `worker-core` `register_opts_test.rs`

**Interfaces:**
- Produces: `pb::RunAssignment.clock_offset_ms: Option<i64>`, `pb::Register.applies_clock_offset: bool`.

- [ ] **Step 1: 실패하는 테스트**
  - `run_assignment_env_test.rs`: `clock_offset_round_trips` — `Some(2000)`·`Some(-86_400_000)`·`None`이 encode→decode 그대로; 칸 없는 옛 바이트(필드 12 없음)는 `None`.
  - `worker/src/lib.rs`: `assignment_offset_aligns_run_clock` — 할당 시계 값으로 시계를 만드는 작은 함수 `fn run_clock_for(a: &pb::RunAssignment, skew_ms: i64) -> RunClock`(실행 함수가 이것을 부름): `Some(1500)` → `is_aligned()`, `None` → `Wall{skew_ms}`.
  - `register_opts_test.rs`(또는 `client.rs` 인라인 `register_message` 테스트): 등록 메시지의 `applies_clock_offset == true`.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-proto -p handicap-worker -p handicap-worker-core` → 컴파일 오류.
- [ ] **Step 3: 구현** — 위 Files. prost 리터럴 누락은 컴파일러가 잡는다: `grep -rn 'RunAssignment {' crates`, `grep -rn 'Register {' crates/controller crates/worker-core crates/worker`로 남은 곳 확인.
- [ ] **Step 4: GREEN** — `cargo clippy --workspace --all-targets --features handicap-controller/in-process -- -D warnings`(in-process 전용 테스트 `pool_register_ping_test.rs`·`pool_control_across_runs_test.rs`까지 컴파일), `cargo nextest run -p handicap-proto -p handicap-worker -p handicap-worker-core`, `cargo nextest run -p handicap-controller --features in-process`(컨트롤러는 동작 불변 — 전부 통과).
- [ ] **Step 5: 커밋** — `feat(proto): 할당에 시계 값·등록에 적용 능력 칸 (usage-fixes 2b)`.

### Task 4: 컨트롤러 시계 추적 — run 사슬 6..=10 + 「run 뒤 표본만」

이 task에는 **일반 코드에서 이 커밋 안에 쓰이는 것만** 넣는다 — `pub(crate)`라도 쓰는 곳이 테스트뿐이면 clippy `-D warnings`(dead_code)가 커밋을 막는다. 유휴 사슬 시작·`PongStep.sample`·`pool_clock_max_age_ms`는 쓰는 곳과 함께 Task 6에.

**Files:**
- Modify: `crates/controller/src/grpc/coordinator/clock.rs`(`ClockTracker`, 상수, 자유 함수 `best_since`)
- Modify: `crates/controller/tests/clock_offset_stream_test.rs`(run 사슬 번호 — 아래 Step 4)
- Test: `clock.rs` 인라인

**Interfaces:**
- Produces:
  - `pub(crate) const IDLE_CHAIN: RangeInclusive<u64> = 1..=5; pub(crate) const RUN_CHAIN: RangeInclusive<u64> = 6..=10;`(`CHAIN_PINGS` 대체 — 사슬 끝 판정이 둘 다 씀)
  - `pub(crate) fn best_since<'a>(samples: impl IntoIterator<Item = &'a ClockSample>, min_at_ms: i64) -> Option<ClockSample>` — 최소 rtt, 같으면 나중. `ClockTracker::best_since`는 이것을 부름.
  - `ClockTracker::start_chain(&mut self) -> Option<u64>` — run 사슬, 한 번 `Some(6)`, 그때 기다리던 다른 nonce를 버린다.
  - `ClockTracker::note_run(&mut self, now_ms: i64, after_run_only: bool) -> Option<ClockSample>` — `after_run_only`면 쓰기를 허용만 하고 `None`(그 전 표본을 쓰지 않고 「쓴 rtt」도 남기지 않음); 아니면 2a 그대로.
  - 사슬 끝: 기다리던 nonce가 `*IDLE_CHAIN.end()` 또는 `*RUN_CHAIN.end()`이거나 옛 Pong이면 끝, 아니면 nonce+1.

- [ ] **Step 1: 테스트 — 의도적 변경과 새 테스트**
  - 먼저 목록 확정: `grep -n 'start_chain\|nonce\|fn ' crates/controller/src/grpc/coordinator/clock.rs`. 사슬이 1에서 시작한다고 두는 테스트(:417·:428-466 부근)와 `start_chain_only_once`(:471)를 run 사슬 6..=10으로 고쳐 쓴다(이름 유지, 「의도적 변경」).
  - 새: `run_chain_starts_at_six_and_ends_at_ten`, `old_pong_stops_run_chain`(6에 옛 Pong → 끝), `stray_low_nonce_does_not_move_run_chain`(run 사슬 시작 뒤 nonce 3 Pong → `next_ping None`, 6 → `Some(7)`).
  - 새: `after_run_only_ignores_pre_run_samples` — rtt 2인 표본을 넣고 `note_run(now, true)` → `None`; 그 뒤 rtt 9 표본 → `write == Some(rtt 9)`; 그 뒤 rtt 12 → `write None`(나아질 때만). 대조 `note_run(now, false)`는 rtt 2를 돌려줌(2a 그대로).
  - 새: `best_since_free_fn_ties_take_later`.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller --lib -E 'test(clock::)'` → 컴파일 오류/실패.
- [ ] **Step 3: 구현** — 위 Interfaces. `StreamClock::run_known`은 이 task에서 `note_run(now, false)`로 동작 불변(보정 스트림 판단은 Task 6).
- [ ] **Step 4: GREEN + 되돌려 확인** — `cargo clippy -p handicap-controller --all-targets --features in-process -- -D warnings`, `cargo nextest run -p handicap-controller --features in-process`(스트림 테스트 `clock_offset_stream_test`가 nonce 1을 기대하므로 **이 task에서 run 사슬 시작값이 6이 되면 그 테스트가 깨진다** → 이 task 커밋에 `clock_offset_stream_test.rs`의 `:324`(`p.nonce == 1` → 6, `old_pong(1)` → 6)·`:347`(`vec![1..5]` → `vec![6, 7, 8, 9, 10]`)·`:186-195` 헬퍼 주석을 함께 고친다 — 「의도적 변경」). 되돌려 확인: `note_run`의 `after_run_only` 갈래가 2a처럼 best를 돌려주게 바꿔 `after_run_only_ignores_pre_run_samples` RED → 원복.
- [ ] **Step 5: 커밋** — `feat(controller): run 사슬 6..10과 run 뒤 표본만 쓰기 (usage-fixes 2b)`.

### Task 5: 저장·리포트 JSON — migration 0035 + `clock_applied_ms`

**Files:**
- Create: migration 0035 — `/new-migration run_workers_clock_applied`(Rust-guarded ALTER, 0034 `ensure_run_workers_clock` :377 패턴, `store/mod.rs:111` 옆에서 부름)
- Modify: `crates/controller/src/store/worker_health.rs` — 새 `insert_run_member(db, run_id, worker_id, reports_health, clock_applied_ms: Option<i64>)`(같은 `INSERT OR IGNORE`의 열), 기존 `insert_run_worker` :42는 **4인자 그대로 두고** `insert_run_member(.., None)`을 부른다(원장 명령의 26곳 가운데 `coordinator.rs:677`은 `note_run_member` 자신의 호출이라 `insert_run_member`로 바뀌고, 나머지 25곳 — 저장소 자체 테스트 9·`coordinator.rs:8993`·`tests/worker_health_*_test.rs` 4파일 — 은 건드리지 않음; `grep -rn 'insert_run_worker(' crates/controller`). `RunWorkerRow` :31·`run_workers()` SELECT :228 부근에 칸.
- Modify: `note_run_member`(`coordinator.rs:671`)에 `clock_applied_ms: Option<i64>` 인자 → `insert_run_member`. 부르는 곳 **5곳**(`grep -rn 'note_run_member(' crates/controller/src`): `coordinator.rs:484`·`:2188`·테스트 `:7875`·`:8941`, `coordinator/worker_health.rs:224` — 이 task에서는 모두 `None`.
- Modify: `crates/controller/src/worker_health.rs:152`(`WorkerHealthWorker.clock_applied_ms: Option<i64>` — 늘 키, 값 없으면 `null`; 만드는 곳에서 `RunWorkerRow`의 값)
- Modify: `ui/src/api/schemas.ts:1025`(`clock_applied_ms: z.number().nullable()`), 엄격 fixture 전부(`grep -rln 'clock_offset_ms' ui/src --include=*.ts --include=*.tsx` → `__tests__` 4곳: `reportView.test.ts`·`clockView.test.ts`·`WorkerHealthSection.test.tsx`·`api/__tests__/workerHealth.test.ts`, 그리고 `ClockOffsetBox.test.tsx`가 fixture를 쓰면 함께)
- Test: `store` 테스트(`crates/controller/tests/` 또는 `worker_health.rs` 인라인), `ui/src/api/__tests__/workerHealth.test.ts`

**Interfaces:**
- Produces: `insert_run_member(db, run_id, worker_id, reports_health, clock_applied_ms: Option<i64>)`(`insert_run_worker` 4인자는 `None` 래퍼로 남음); `RunWorkerRow.clock_applied_ms: Option<i64>`; `CoordinatorState::note_run_member(&self, run_id, worker_id, reports_health: bool, clock_applied_ms: Option<i64>)`; 리포트 JSON `worker_health.workers[*].clock_applied_ms: number | null`; UI 타입 `WorkerHealthWorker.clock_applied_ms: number | null`.

- [ ] **Step 1: 실패하는 테스트**
  - `insert_run_member_stores_clock_applied`: `Some(2000)` → 읽은 줄 `Some(2000)`; `None` → `None`; 같은 줄을 `Some(5)`로 다시 INSERT해도 첫 값 유지(`OR IGNORE`).
  - `migration_0035_is_idempotent`: 마이그레이션을 두 번 돌려도 오류 없음, 옛 줄은 NULL(0034 테스트 패턴).
  - 리포트 JSON: `clock_applied_ms`가 없을 때 키가 `null`로 있음(2a의 `clock_offset_ms` null 키 테스트 옆).
  - UI `workerHealth.test.ts`: `clock_applied_ms: 2000`·`null` 둘 다 파싱, 키가 빠진 객체는 실패(엄격), 모르는 키는 실패.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller -E 'test(clock_applied) | test(0035)'`, `cd ui && pnpm test -- workerHealth`.
- [ ] **Step 3: 구현** — 위 Files.
- [ ] **Step 4: GREEN** — `cargo nextest run -p handicap-controller`; `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(controller): run_workers.clock_applied_ms(migration 0035) + 리포트 칸 (usage-fixes 2b)`.

### Task 6: 풀 공유 표본 + 할당이 시계 값을 싣고 기록 + 스트림 연결 + ADR

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs`
  - `PoolEntry` :108에 `clock_samples: VecDeque<ClockSample>`, `applies_clock_offset: bool`
  - `pool_register_idle_with` :586에 인자 `applies_clock_offset: bool`(재연결 갈래·새 갈래 모두 설정 + 고리 비움); 래퍼 `pool_register_idle` :580은 `true`; 부르는 곳(:2125·테스트 :7787·:7790·:8705·:8708 등 — `grep -n 'pool_register_idle_with(' crates/controller/src`)
  - 새 `pub(crate) async fn pool_note_clock_sample(&self, worker_id: &str, generation: u64, s: ClockSample)` — `pool` 잠금만, 세대가 같은 항목의 고리(8개)에 넣고 다르면 버림
  - `pool_reports_health` :664를 `async fn pool_assign_info(&self, worker_id: &str, now_ms: i64, clock_max_age_ms: i64) -> (bool /*reports_health*/, Option<i64> /*clock offset*/)`로 바꿈 — `applies_clock_offset`이 참일 때만 `best_since(고리, now_ms − clock_max_age_ms)`의 `offset_ms`
  - `assign_pool_workers` :474에 인자 `clock_max_age_ms: i64`; `Assigned`면 `pool_assign_info` → `note_run_member(.., reports_health, clock)` → `assignment_for(.., clock)`
  - `assignment_for` :1233에 인자 `clock_offset_ms: Option<i64>` → `RunAssignment.clock_offset_ms`; run-id `Register` 갈래 :2247과 테스트 :7364·:7773은 `None`
  - 처리기 :2125–2160: 수락 Ping 뒤 `clock.pool_registered(&tx, generation, reg.applies_clock_offset)`; Pong 갈래 :2327은 2a 그대로 `clock.on_pong(&state, &tx, worker_id.as_deref(), &p)`(세대는 `StreamClock`이 들고 있다)
  - `mod clock;` :32 옆에 `pub(crate) use clock::pool_clock_max_age_ms;`(모듈이 비공개라 `api/runs.rs`가 부를 수 있게)
- Modify: `crates/controller/src/grpc/coordinator/clock.rs`
  - Task 4에서 미룬 것: `ClockTracker::start_idle_chain(&mut self) -> Option<u64>`(스트림에서 한 번, run 사슬 시작 전에만 `Some(1)`), `PongStep.sample: Option<ClockSample>`(이 Pong에서 받아들인 표본 — `run_known` 전에도), `pub(crate) fn pool_clock_max_age_ms(heartbeat_s: u64) -> i64` = `max(600_000, 2 × heartbeat_s × 1000)`(포화)
  - `StreamClock`: 필드 `pool_gen: Option<u64>`, `applies: bool`; `pub(crate) fn pool_registered(&mut self, tx: &WorkerTx, generation: u64, applies: bool)` — 기억하고 `start_idle_chain()`이면 Ping 송신; `run_known`은 `note_run(now, self.applies && self.pool_gen.is_some())`; `on_pong`(시그니처 불변) — 다음 사슬 Ping 먼저, `step.sample`이 있고 `self.pool_gen`이 있으면 `state.pool_note_clock_sample(..)`, 그다음 DB 쓰기
- Modify: `crates/controller/src/api/runs.rs:1062`·`:1152`(`assign_pool_workers(&row.id, workers, pool_clock_max_age_ms(state.settings.pool_heartbeat_interval_seconds()))`), `coordinator.rs` 테스트의 `assign_pool_workers(` 호출(`grep -rn 'assign_pool_workers(' crates/controller` — 14곳 중 테스트는 상수 `600_000`)
- Modify: `crates/controller/tests/clock_offset_stream_test.rs` — 의도적 변경(아래)
- Modify: `docs/adr/0069-worker-clock-offset.md` — 「2b」 절(할당에 싣기·run 시작 때 한 번·긴 run 한계·「남은 차이」 = 할당 뒤 다시 잰 값) + 2b가 틀리게 만드는 곳 전부: 결정 3(「표본은 스트림마다 지역, 공유 저장소·잠금 없음」 → 「풀 스트림 표본은 `PoolEntry` 공유 고리에도(세대 거름, `pool` 잠금만)」), 결정 4(사슬 `nonce 1..=5`·시작 시점 → 유휴 1..=5(수락 때)·run 6..=10(run을 안 때)), 결정 5(`applies` 스트림의 2a 열 뜻 = run을 안 뒤 표본만), Consequences 「밀기는 Pong만」(→ 기록 시각도), Alternatives 「공유 저장소 기각」 줄. `crates/controller/CLAUDE.md`의 같은 뜻 줄(`grep -n '지역\|공유 저장소\|StreamClock\|nonce' crates/controller/CLAUDE.md`)
- Test: `coordinator.rs` 인라인, `clock.rs` 인라인, `clock_offset_stream_test.rs`

**Interfaces:**
- Consumes: Task 4 `best_since`·`IDLE_CHAIN`/`RUN_CHAIN`·`note_run(_, after_run_only)`; Task 5 `note_run_member(.., clock_applied_ms)`; Task 3 `pb::Register.applies_clock_offset`, `RunAssignment.clock_offset_ms`.
- Produces: `assign_pool_workers(&self, run_id: &str, reserved: Vec<(String, WorkerTx)>, clock_max_age_ms: i64) -> Result<(), PoolAssignFailed>`; `pool_register_idle_with(.., reports_health: bool, applies_clock_offset: bool)`; `crate::grpc::coordinator::pool_clock_max_age_ms`.

- [ ] **Step 1: 의도적으로 바뀌는 스트림 테스트 확정** — `grep -n 'nonce\|chain' crates/controller/tests/clock_offset_stream_test.rs`, `grep -rln 'Ping\|Pong' crates/controller/tests`로 다시 뽑는다. 손 부하기 `connect`에 `applies_clock_offset` 인자를 더하고 **기존 2a 테스트는 모두 `false`로 연결한다**(`true`면 `runstatus_writes_clock_before_completed`가 실패 — Completed 상태만 `run_known`을 부르고 run 전 표본은 쓰지 않으므로). 알려진 것: 헬퍼 `next_assignment` :133-137(Assignment 전 Ping은 nonce 0 **또는 유휴 사슬 1..=5** — 유휴 사슬 Ping에는 답하지 않는다), `assert_no_chain_ping` :186-195(이제 「nonce ≥ 6 없음」과 「아무 사슬 Ping 없음」 두 갈래가 필요하면 인자로), `idle_pool_stream_with_pongs_starts_no_chain` :367-382(불변식이 뒤집힘 → `idle_pool_stream_runs_idle_chain_once`로 다시 씀: 수락 0 → 1..=5에 차례로 답함 → 그 뒤 사슬 Ping 없음, `run_workers` 0줄), `old_pong_leaves_null_and_stops_chain`(옛 풀 부하기는 유휴 1과 run 6을 각각 하나씩 받음). 목록 밖에서 깨지는 테스트가 나오면 **고치기 전에 멈추고 원인을 본다**.
  - **손 부하기 시간 규칙**(타이밍에 기대지 않게): run 사슬 Ping(nonce 6..=10)에는 **20 ms 기다린 뒤** `recv = send = 답하는 순간`으로 답한다(헬퍼 `pong_run_chain`) — 그래서 run 사슬 표본의 rtt는 늘 ≥ 20이고, 즉시 답한 run 전 표본(localhost rtt 0–1)보다 크다.
- [ ] **Step 2: 실패하는 새 테스트**
  - `clock.rs` 인라인(Task 4에서 옮겨 온 것): `idle_chain_runs_one_to_five_then_stops`(1→2→…→5, 5 뒤 `next_ping None`), `start_idle_chain_after_run_chain_is_none`, `late_idle_pong_does_not_move_run_chain`(유휴 1·2를 보낸 뒤 run 사슬 시작 → 아직 답 안 한 nonce 3 Pong은 `next_ping None`, nonce 6 Pong은 `Some(7)`), `total_chain_pings_at_most_ten`(유휴·run 사슬을 섞어 끝까지 돌려 돌려받은 nonce 수 ≤ 10, 각 nonce 한 번), `old_pong_stops_idle_chain`, `pong_step_reports_accepted_sample`(받아들인 표본 → `sample == Some`, 버린 표본·옛 Pong → `None`, `run_known` 전에도 `Some`), `pool_clock_max_age_ms_values`: 10 → 600_000, 300 → 600_000, 301 → 602_000, 900 → 1_800_000, `u64::MAX` → 패닉 없음.
  - `coordinator.rs` 인라인:
    - `pool_sample_from_old_generation_dropped`: 등록(세대 g1) → 재등록(g2) → `pool_note_clock_sample(w, g1, s)` → 고리 비어 있음; `(w, g2, s)` → 하나.
    - `reregister_clears_clock_samples`: g1 표본 3개 → 재등록 → `pool_assign_info(..)`의 offset `None`.
    - `assign_sends_best_fresh_offset_and_records_it`: `applies_clock_offset: true`로 유휴 등록, 표본(offset 2000 rtt 8, offset 2010 rtt 3, offset 1990 rtt 3 나중) → `assign_pool_workers(run, .., 600_000)` → 받은 `Assignment.clock_offset_ms == Some(1990)`, `run_workers.clock_applied_ms == Some(1990)`.
    - `assign_old_worker_sends_none`: `applies_clock_offset: false` + 표본 → `None`·NULL.
    - `assign_without_fresh_sample_sends_none`: 표본 `at_ms`가 `now − 600_001` → `None`; `clock_max_age_ms` 1_800_000이면 `Some`(나이 상한이 인자를 따름).
    - `per_run_register_sends_no_clock`: run-id `Register`(첫 등록과 `Resend`) → `clock_offset_ms None`, `clock_applied_ms` NULL.
  - `clock_offset_stream_test.rs`(손 부하기, `applies_clock_offset`을 `connect` 인자로):
    - `idle_then_run_chain_total_at_most_ten`: 유휴 1·2에 답하고(3은 답하지 않고 둠) run을 받음 → run 사슬 6..=10에 답함(사이에 **아직 답하지 않았던 유휴 nonce 3**의 늦은 Pong을 끼움) → 받은 사슬 Ping nonce 목록에서 「6..=10이 한 번씩, 합계 ≤ 10, 6 뒤 1..=5 없음」.
    - `corrected_stream_columns_use_post_run_samples_only`: `applies_clock_offset: true`, 유휴 사슬 Pong은 즉시·offset 0(recv=send=now), run 사슬 Pong은 손 부하기 시간 규칙(20 ms 기다림) + `recv=send=now+5000`(새 헬퍼 `pong_run_chain(nonce, ping_sent_ms, shift_ms)`) → run 끝난 뒤 `clock_applied_ms ∈ [−50, 50]`, `(clock_offset_ms − 5000).abs() ≤ clock_error_ms`(20 ms 기다림이 한쪽 지연으로 잡혀 offset은 5000 + 약 10 이상으로 나오므로 고정 범위 말고 네 시각 방식이 보장하는 오차로 단언).
    - `uncorrected_stream_keeps_2a_columns`: `applies_clock_offset: false`, 같은 Pong들 → `clock_applied_ms` NULL, `clock_offset_ms ∈ [−50, 50]`(run을 안 순간 쓴 run 전 표본(rtt 0–1)을 rtt ≥ 20인 run 사슬 표본이 덮지 못함 — 2a 규칙).
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-controller --features in-process -E 'test(clock::) | test(pool_sample) | test(reregister_clears) | test(assign_) | test(per_run_register_sends_no_clock) | binary(clock_offset_stream_test)'`.
- [ ] **Step 4: 구현** — 위 Files. `pool_assign_info`는 `note_run_member` **전에**, `pool` 잠금만 쥐고 읽는다(DB await 없음).
- [ ] **Step 5: GREEN + 되돌려 확인** — `cargo nextest run -p handicap-controller --features in-process`(풀 테스트 전부). 되돌려 확인 넷(각각 RED → 원복): ① `pool_note_clock_sample`의 세대 비교 제거 → `pool_sample_from_old_generation_dropped` RED ② `pool_assign_info`의 나이 거름 제거 → `assign_without_fresh_sample_sends_none` RED ③ `applies_clock_offset` 거름 제거 → `assign_old_worker_sends_none` RED ④ `run_known`에서 `after_run_only`를 늘 `false` → `corrected_stream_columns_use_post_run_samples_only` RED.
- [ ] **Step 6: 커밋** — `feat(controller): 풀 표본을 할당에 싣고 clock_applied_ms 기록 + ADR-0069 2b (usage-fixes 2b)`(본문에 의도적으로 바꾼 2a 테스트 이름).

### Task 7: 실제 부하기로 끝까지 — 맞춘 초·NULL·같은 시각축

**Files:**
- Modify: `crates/controller/tests/clock_offset_e2e.rs`(머리 주석 :3 「Pong 시각만 민다」 → 기록 시각도; 테스트 둘 확장)
- Modify: `crates/controller/src/grpc/coordinator.rs`(`pool_clock_sample_count` — 아래)
- Test: 같은 파일

**Interfaces:**
- Consumes: Task 1–6 전부(실제 `target/debug/worker` 바이너리 — 파일의 `worker_bin_path` :22가 빌드).

- [ ] **Step 1: 실패하는 테스트**
  - `pool_worker_with_skew_records_offset`(:275) 확장: 밀린 부하기 `clock_applied_ms`가 `2000 ± clock_error_ms`(같은 줄의 오차, 최소 20 ms 허용), 밀지 않은 부하기 `0 ± err`; 두 부하기의 `SELECT worker_id, MIN(ts_second), MAX(ts_second) FROM run_metrics WHERE run_id=? GROUP BY worker_id`에서 MIN끼리·MAX끼리 차이 ≤ 1; 리포트 JSON `clock_applied_ms` = DB 값.
  - `subprocess_run_with_dataset_records_clock`(:212) 확장: `clock_applied_ms` NULL, 창 초가 run 시작~끝 벽시계 초 안.
  - 새 `pool_old_worker_flag_off_is_not_corrected`는 실제 옛 바이너리가 없으므로 **만들지 않는다** — 옛 부하기 경로는 Task 6 손 부하기 테스트와 라이브 US4(옛 master 바이너리)가 맡는다.
  - **표본이 들어온 뒤 run을 만든다**: `wait_idle`(:133)은 등록만 기다리므로, 풀 테스트는 run 생성 전에 `CoordinatorState`의 공유 고리가 부하기마다 표본을 가질 때까지 기다린다(`CoordinatorState`에 `#[doc(hidden)] pub async fn pool_clock_sample_count(&self, worker_id: &str) -> usize`를 더하고 — `pool` 잠금만, 항목 없으면 0 — 테스트가 부하기마다 ≥ 1이 될 때까지 최대 2초, 50 ms 간격으로 기다리고, 2초가 지나면 run을 만들지 않고 「표본이 2초 안에 들어오지 않음: {worker_id}」로 panic). 기다리지 않으면 수락 Pong 처리 전에 할당되어 `clock_applied_ms`가 NULL로 흔들린다.
- [ ] **Step 2: RED** — `cargo build -p handicap-worker && cargo nextest run -p handicap-controller --features in-process --test clock_offset_e2e` → 새 단언 실패(Task 6 전이라면) 또는 이 task가 Task 6 뒤이므로 **처음부터 GREEN일 수 있다**: 그러면 되돌려 확인으로 이빨을 보인다 — 부하기 `run_clock_for`가 늘 `None`을 쓰게 바꿔 MIN/MAX 단언이 RED인지 → 원복.
- [ ] **Step 3: GREEN** — 같은 명령 통과, `RUST_LOG` 기본으로 3회 연속(flake 확인).
- [ ] **Step 4: 커밋** — `test(controller): 실제 부하기로 맞춘 초·clock_applied_ms 확인 (usage-fixes 2b)`.

### Task 8: 화면 — 「기록」 칸·「맞춘 뒤 남은 차이」·바뀐 안내

**Files:**
- Modify: `ui/src/components/workerHealth/clockView.ts`(`clockBoxView`)
- Modify: `ui/src/components/workerHealth/ClockOffsetBox.tsx`(셋째 칸 — `th`·`td` 모두 오른쪽 여백 `pr-0`(공용 `TD`/`TH`는 다른 표도 쓰므로 그대로 두고 `styles.ts`에 `CLOCK_REC_TH = TH.replace("pr-3", "pr-0")`·`CLOCK_REC_TD = TD.replace("pr-3", "pr-0")`; 목업 `td:last-child { padding-right: 0 }` — 360px 실측에서 표 308 = 상자 308로 여유 0이라 `pr-3`이면 넘친다), 문단 둘째, 이름 칸 `max-w-[120px] sm:max-w-[220px]`, 값 칸 좁은 폭 `break-keep`)
- Modify: `ui/src/components/workerHealth/styles.ts`(`CLOCK_TD`에 좁은 폭 `break-keep`(Tailwind `word-break: keep-all`) — 목업 실측값; 기록 칸 클래스 `CLOCK_REC_ON = "text-slate-700"`, `CLOCK_REC_OFF = "text-slate-400"`)
- Modify: `ui/src/i18n/ko.ts`(`ko.workerHealth` :4181 부근)
- Test: `ui/src/components/workerHealth/__tests__/clockView.test.ts`, `ClockOffsetBox.test.tsx`

**Interfaces:**
- Consumes: Task 5 `WorkerHealthWorker.clock_applied_ms`.
- Produces: `ClockRow = { label; offset: string | null; err: string | null; unknown: "old" | "unmeasured" | null; recorded: boolean }`, `ClockBox = { rows; summary; warn; corrected: boolean }`.

**문구(목업 그대로, ko.workerHealth에 더함):**

| 키 | 글 |
|---|---|
| `clockColRecord` | `기록` |
| `clockRecorded` | `기록 맞춤` |
| `clockNotRecorded` | `맞추지 않음` |
| `clockResidual` | `(v: string) => \` · 맞춘 뒤 남은 차이 ${v}\`` |
| `clockNoteRecorded` | `「기록 맞춤」은 부하기가 이 차이를 빼고 컨트롤러 시계로 초를 기록했다는 뜻입니다. 맞춘 뒤 남은 차이는 기록에 쓴 값과 run을 시작한 뒤 다시 잰 값으로 본 추정값입니다. run 초반에 잰 값이라, run이 길면 끝 무렵에 다시 벌어진 차이는 보이지 않을 수 있습니다.` |
| `clockWarnRecorded` | `맞춘 뒤에도 부하기끼리 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다.` |
| `clockAppliedOnly` | `다시 재지 못함 — 기록에 쓴 값만 있음` (목업에 없는 경우: 잰 값이 하나도 없고 보정 값만 있는 부하기가 있을 때의 요약 — orchestrator 판단, 사용자에게 보고) |

**계산 규칙(spec R6):**
- 줄: `recorded = clock_applied_ms !== null`. 잰 값(`clock_offset_ms`·`clock_error_ms`)이 있으면 2a 그대로; 없고 `recorded`면 `offset = clockOffsetText(applied)`, `err = null`, `unknown = null`(± 없이); 둘 다 없으면 2a의 모름.
- `corrected = 어느 부하기든 recorded`.
- 「부하기 사이 최대」 요약(앞부분)·「잴 수 없는 N대」 셈은 **잰 값 기준 2a 그대로**(보정 값만 있는 부하기는 「잴 수 없는」에 든다). 단 잰 값이 0대이고 보정 값만 있는 부하기가 1대 이상이면 앞부분은 2a의 「모두 모름 — …」 대신 `clockAppliedOnly`(표에는 값이 보이는데 「모두 모름」이라 적지 않게).
- 남은 차이(부하기마다, 잰 값이 있을 때만): `recorded`면 `offset − applied`, 아니면 `offset`. 2대 이상이면 `spread = max − min`.
- `corrected`가 거짓 → `warn`·`summary`는 2a 계산 그대로(남은 차이 = 잰 값이라 같다).
- `corrected`가 참 → 남은 차이 값 있는 부하기 2대 이상이면 `summary`(2a 앞부분, 「빠짐」 꼬리 앞)에 `clockResidual(clockSpreadText(spread))`를 붙이고 `warn = spread >= CLOCK_WARN_MS`; 2대 미만이면 꼬리 없음·`warn = false`. 순서: `앞부분 + 남은 차이 꼬리 + 빠짐 꼬리`(목업 경우 5).
- 표시: `corrected`면 둘째 문단 `clockNoteRecorded`, 주황 안내는 `clockWarnRecorded`; 아니면 2a 문단·`clockWarn`.

- [ ] **Step 1: 의도적으로 바뀌는 2a RTL 확정** — `grep -n 'getAllByRole\|columnheader\|cell\|row\|max-w-\|ClockBox\|ClockRow\|box(' ui/src/components/workerHealth/__tests__/ClockOffsetBox.test.tsx ui/src/components/workerHealth/__tests__/WorkerHealthSection.test.tsx`로 뽑아 고친다. 알려진 것: `ClockOffsetBox.test.tsx:62`의 `max-w-[150px]` → `max-w-[120px]`; 그 파일의 `box()`·줄 리터럴에 `recorded`·`corrected`가 없어 `tsc -b`가 실패 → 더함; 표의 칸·줄 글 단언은 셋째 칸에 맞게. 요약·주황·안내 단언은 그대로 통과해야 한다. 이 이름들을 커밋 메시지에 「의도적 변경」으로.
- [ ] **Step 2: 실패하는 테스트**
  - `clockView.test.ts`: `no_corrected_worker_matches_2a_output`(2a 테스트들의 fixture에 `clock_applied_ms: null`만 더해 `summary`·`warn`이 2a 기대값과 같음 + `corrected false`, 모든 줄 `recorded false`); `recorded_column_follows_applied`; `applied_only_row_shows_value_without_err`(`offset "+86400.00초"`, `err null`, 「빠짐」 셈에 듦); `residual_summary_appended_when_two_known`(offset 3/2000/−1, applied 0/1997/0 → 꼬리 ` · 맞춘 뒤 남은 차이 4 ms`, warn false); `residual_warn_boundary_499_500`(남은 차이 499 → false, 500 → true); `residual_needs_two_known`(잰 값 1대 + 보정만 1대 → 꼬리 없음, warn false); `residual_mixed_uncorrected`(목업 경우 2: 3/2000 맞춤 applied 0/2000 + 1200 맞추지 않음 → 남은 차이 3·0·1200 → `1.20초`, warn true); `summary_tail_order`(목업 경우 5: 앞부분 → 남은 차이 꼬리 → 빠짐 꼬리 순서); `applied_only_all_summary`(잰 값 0대, 보정만 2대 → `summary == clockAppliedOnly`, warn false).
  - `ClockOffsetBox.test.tsx`: 헤더 셋(`부하기`·`시계 차이`·`기록`), 줄마다 「기록 맞춤」/「맞추지 않음」과 클래스(`CLOCK_REC_ON`/`OFF`); `corrected`면 둘째 문단(`clockNoteRecorded`)과 주황 안내 `clockWarnRecorded`, 아니면 2a 문단만·`clockWarn`; 이름 칸 `max-w-[120px]`; 값 칸 클래스에 `break-keep`; 셋째 `th`·`td` 클래스에 `pr-0`.
- [ ] **Step 3: RED** — `cd ui && pnpm test -- clockView ClockOffsetBox`.
- [ ] **Step 4: 구현** — 위 규칙.
- [ ] **Step 5: GREEN + 되돌려 확인** — `cd ui && pnpm lint && pnpm test && pnpm build`. 되돌려 확인: 남은 차이에서 `− applied`를 빼 `residual_summary_appended_when_two_known` RED; `>=`를 `>`로 바꿔 `residual_warn_boundary_499_500` RED → 원복.
- [ ] **Step 6: 목업 대조(orchestrator, 커밋 전)** — `pnpm dev` 또는 리포트 fixture 화면을 목업 경우 1·2·5(640px·360px)와 나란히 스크린샷, 360px에서 상자 `scrollWidth == clientWidth`(rect 실측).
- [ ] **Step 7: 커밋** — `feat(ui): 시계 차이 상자 — 기록 칸·맞춘 뒤 남은 차이 (usage-fixes 2b)`.

### Task 9: Jennifer 시계 안내 — 모두 맞춘 run에서는 끔 (R6b)

**Files:**
- Modify: `crates/controller/src/api/jennifer.rs:289`
- Test: `crates/controller/tests/jennifer_read_test.rs`(`clock_note_when_workers_not_local` :343 옆)

**Interfaces:**
- Consumes: Task 5 `crate::store::worker_health::run_workers(db, run_id) -> Vec<RunWorkerRow>`(`clock_applied_ms` 칸).
- Produces: 순수 `fn clock_note_for(workers_local: bool, rows: &[RunWorkerRow]) -> bool` = `!workers_local && (rows.is_empty() || rows.iter().any(|r| r.clock_applied_ms.is_none()))`. `run_workers` 읽기 실패는 `warn!` + 빈 목록(안내 켬 — 보수).

- [ ] **Step 1: 실패하는 테스트** — `clock_note_all_corrected_is_false`(줄 둘 모두 `clock_applied_ms` 있음 → `false`), `clock_note_one_uncorrected_is_true`, `clock_note_no_rows_is_true`, `clock_note_workers_local_is_false`(줄 상관없이). 기존 `clock_note_when_workers_not_local`은 그대로 통과.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller --test jennifer_read_test`.
- [ ] **Step 3: 구현** — `:289`에서 `clock_note_for(snapshot.workers_local, &rows)`, 읽기는 `started_at` 조기 반환 앞(두 응답 경로가 같은 값).
- [ ] **Step 4: GREEN + 되돌려 확인** — 통과; `rows.is_empty() ||`를 지워 `clock_note_no_rows_is_true` RED → 원복.
- [ ] **Step 5: 커밋** — `fix(controller): 모든 부하기를 맞춘 run은 Jennifer 시계 안내를 끔 (usage-fixes 2b)`.

---

## 마무리 전 회귀(orchestrator, 최종 리뷰 전)

- `just verify-measurement` 전체 판 — 2a 머지 뒤와 같은 줄 수·결과. 어긋나면 사실대로 보고, 허용 폭은 넓히지 않는다.
- `/perf-ab master` — 요청마다 시계 읽는 방식이 바뀜(`SystemTime` → `RunClock`), 요청당 CPU.
- `cargo build --manifest-path desktop/src-tauri/Cargo.toml`.
- 계단 자동 정지 감시가 맞춘 시작 시각을 받는 경로: `grep -n 'plausible_start' crates/controller/src/stair_monitor.rs` 자리의 기존 테스트가 통과하는지(`cargo nextest run -p handicap-controller -E 'test(stair)'`).

## 라이브 검증 (구현 뒤, orchestrator — 슬라이스 파이프라인 5단계)

확인 지점 A와 같은 스택·조건(풀 3대, 1대 밀기 2000).
- **US1**: 고친 뒤 「마지막 점 ÷ 앞 10초 평균」 60초 — 최소·중앙값·0.9 미만 수를 확인 지점 A 숫자와 나란히 사용자에게.
- **US2**: 부하기별 `run_metrics` MIN/MAX `ts_second` 차이 ≤ 1, `runs.started_at`과 각 첫 초 간격이 1초 안에서 같음 — A와 나란히.
- **US3**: 리포트 상자 — 「기록 맞춤」 셋, 「맞춘 뒤 남은 차이」 수치, 주황 없음, 목업 경우 1과 대조. `GET /api/runs/{id}/jennifer`의 `clock_note`(Jennifer 연결이 없으면 API 값으로 확인했다고 적음).
- **US4**: 옛 master 부하기 바이너리(`git worktree`로 master 빌드)를 풀에 붙인 run과 일반 모드(subprocess) run — 둘 다 「맞추지 않음」·run 정상, `POST /api/runs` → 첫 건수 > 0 폴링 시간이 A와 1초 안.
- **극단값**: DB를 고쳐 9대 × 255자 호스트 이름 · `±86,400,000` 잰 값 + 보정 값 조합 · 보정 값만 있는 줄 — 360px 접힘·펼침에서 상자 넘침 0(rect 실측), 「기록」 칸 한 줄. 고친 줄은 그렇다고 적는다.

## 마무리 기록(`/finish-slice` 때)

- roadmap: 후보 「run 중 다시 맞추기」(결정 ⑦ 나) + 긴 run 어긋남 한계(spec 「한계」 첫 항목) · §B 새 번호에 판단 기록.
- 릴리즈 노트 한 줄(spec 「호환」 마지막 항목).

## 사실 주장 원장 (디스패치 전 재실행)

- 시각 자리: `grep -rn -E 'SystemTime|Utc::now|current_second\(\)|epoch_millis\(\)|unix_now\(\)' crates/engine/src crates/worker/src crates/worker-core/src`(2026-12-16: aggregator :328·:343·:591, open_loop_counters :58·:116(테스트), runner :192·:239·:1412·:1566·:2030·:2106·:2355·:2641, section :408, health :216·:230·:243·:252, genvars :621·:766, reqgen :131, worker-core clock :31).
- `RunPlan {` 리터럴 54: `grep -rn 'RunPlan {' crates desktop | grep -v 'let RunPlan {' | grep -v 'pub struct RunPlan' | grep -v -- '-> RunPlan {' | wc -l`(반환형 줄 22를 빼야 함 — spec의 「76」은 그것을 센 값).
- `Aggregator::with_basis` 운영 자리 3: `grep -n 'Aggregator::with_basis(' crates/engine/src/runner.rs`(:187·:1357·:2023).
- `mod clock;` 비공개: `grep -n 'mod clock;' crates/controller/src/grpc/coordinator.rs`(:32).
- `insert_run_worker(` 26곳(그중 `coordinator.rs:677`은 `note_run_member` 본문): `grep -rn 'insert_run_worker(' crates/controller | grep -v 'pub async fn' | wc -l`; `store`·`worker_health` 공개 모듈(`grep -n 'mod store' crates/controller/src/lib.rs`, `grep -n 'mod worker_health' crates/controller/src/store/mod.rs`) — 4인자 래퍼가 남아도 경고 없음.
- `TD`의 `pr-3`: `grep -n 'export const TD' ui/src/components/workerHealth/styles.ts`; 2a 테스트 `max-w-[150px]`: `grep -n 'max-w-\[150px\]' ui/src/components/workerHealth/__tests__/*.tsx`.
- `to_run_plan` 호출: `grep -n 'to_run_plan(' crates/worker/src/lib.rs`(:241·:1337·:1986·:2102·:2134·:2146).
- `start_with(` 호출: `grep -rn 'start_with(' crates/worker/src`(:119·:339·:470·:510).
- proto 마지막 칸: `grep -n 'message RunAssignment' -A12 crates/proto/proto/coordinator.proto`(11), `grep -n 'message Register ' -A10 …`(8).
- prost 리터럴: `grep -rn 'RunAssignment {' crates`(proto 테스트 :13·:65·:121, coordinator :1268, worker 테스트는 `..Default::default()`), `grep -rn 'Register {' crates/controller crates/worker-core crates/worker`.
- `assign_pool_workers(` 14곳: `grep -rn 'assign_pool_workers(' crates/controller | grep -v 'pub async fn' | wc -l`; 운영 호출 `api/runs.rs:1062`·`:1152`.
- `assignment_for(`: `grep -rn 'assignment_for(' crates/controller/src | grep -v 'async fn'`(:515·:2247·:7364·:7773).
- `note_run_member(` 5곳: `grep -rn 'note_run_member(' crates/controller/src | grep -v 'async fn'`(coordinator :484·:2188·:7875·:8941, coordinator/worker_health :224).
- `pool_register_idle_with(`: `grep -n 'pool_register_idle_with(' crates/controller/src/grpc/coordinator.rs`.
- 2a 스트림 테스트: `grep -n 'nonce\|chain\|fn ' crates/controller/tests/clock_offset_stream_test.rs`(:133-137·:186-195·:319-327·:334-348·:367-382).
- 심장박동 설정 읽기: `grep -rn 'pool_heartbeat_interval_seconds()' crates/controller/src`; `state.settings`는 `api/runs.rs`에서 이미 씀(`:340`).
- 부하기별 초: `run_metrics`에 `worker_id`(`grep -n 'RENAME TO run_metrics' crates/controller/src/store/mod.rs` :227, 정의 :202).
- Jennifer: `grep -n 'clock_note\|workers_local' crates/controller/src/api/jennifer.rs`(:289), `jennifer_read_test.rs:343`.
- UI fixture: `grep -rln 'clock_offset_ms' ui/src --include=*.ts --include=*.tsx`.
- ko 문구 자리: `grep -n 'clockTitle\|clockWarn' ui/src/i18n/ko.ts`.
