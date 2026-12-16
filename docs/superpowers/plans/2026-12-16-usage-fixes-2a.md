# 부하기 시계 차이 재고 보여 주기 (usage-fixes 2a) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 컨트롤러가 Ping/Pong 왕복으로 부하기마다 시계 차이(offset)와 오차 상한을 재서 `run_workers`에 남기고, 리포트 「부하기 상태」 절에 접힌 「부하기 시계 차이」 상자로 보인다.

**Architecture:** proto Ping/Pong에 시각 칸을 더하고(부하기는 날 벽시계로 찍음), 컨트롤러 스트림 처리기마다 지역 `StreamClock`(순수 `ClockTracker` + run id)이 표본을 모아 run을 아는 순간·더 나은 표본이 올 때 `run_workers` 두 열을 UPDATE한다. 리포트 JSON `WorkerHealthWorker`가 두 값을 늘 싣고, UI는 순수 함수 `clockBoxView`로 상자를 만든다.

**Tech Stack:** Rust(tonic/prost, sqlx SQLite, tokio), TypeScript/React(Zod, vitest/RTL, Tailwind).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-12-16-usage-fixes-2-design.md` (범위 = 2a). 시각 기준 목업: `docs/superpowers/mockups/2026-12-16-clock-offset.html` 「안 A」.

## Global Constraints

- proto: `Ping.sent_ms = 2`(int64), `Pong.ping_sent_ms = 2`·`recv_ms = 3`·`send_ms = 4`(int64). 0 = 없음.
- Pong 시각은 늘 부하기 PC의 날 벽시계(SystemTime ms) + 시험용 밀기(R7)만.
- 계산(컨트롤러 벽시계 `crate::store::now_ms()`): `rtt = (t3−t0) − (t2−t1)`, `offset = ((t1−t0) + (t2−t3)) / 2`(Rust 정수 나눗셈 = 0 쪽 버림), `err = ceil(rtt/2) + 1`. 모든 산술 checked.
- 버림: 세 칸 중 하나라도 0 · `rtt < 0` · `t2 < t1` · `rtt > 10_000` · `|offset| > 86_400_000` · 넘침.
- 표본 고리 8개, 최선 = 최소 rtt(같으면 나중). 사슬 Ping nonce `1..=5`, 심장박동·수락 Ping은 `nonce 0`. run을 안 순간 쓰는 표본은 최근 `600_000` ms 안.
- 저장 열 `run_workers.clock_offset_ms`·`clock_error_ms`(INTEGER, NULL = 모름), migration 0034(Rust-guarded ALTER), UPDATE만.
- 잠금(`runs`/`pool`)을 쥔 채 DB를 부르지 않는다. 시계 쓰기 실패는 `warn!`만.
- 환경 변수 `HANDICAP_DEBUG_CLOCK_SKEW_MS`(i64, 없거나 못 읽으면 0) — 2a에서는 Pong `recv_ms`·`send_ms`만 민다. 0이 아니면 프로세스당 `warn!` 한 번.
- UI 문구는 `ko.ts` `ko.workerHealth` 경유(ADR-0035). 마이너스 부호는 U+2212 `−`(spec·목업 글자 그대로).
- 인쇄 보고서·CSV/XLSX·비교·TUI는 건드리지 않는다.
- 커밋: `git commit -F <파일>`(메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`), 파이프·`--no-verify` 금지, 판정은 `; echo exit=$?`, cargo-영향 커밋은 단일 foreground 호출(600000 ms).

## Review Focus

1. **같은 사슬 nonce의 Pong이 두 번 오거나 기다리지 않는 nonce가 오면** 사슬 Ping이 두 번·엉뚱하게 나가지 않아야 한다 → Task 2 `chain_ignores_duplicate_and_unexpected_nonce`.
2. **`run_workers` 줄이 없는 run/부하기에 시계를 쓰면** 새 줄이 생기지 않아야 한다(UPDATE만) → Task 3 `set_worker_clock_without_row_creates_nothing`.
3. **음수·반올림 경계**(`−1000`→`−1.00초`, `2305`→`+2.31초`, `−999`→`−999 ms`)가 부호·자릿수를 틀리지 않아야 한다 → Task 6 서식 표 테스트.
4. **값을 잰 부하기가 모두 같은 offset**이면 최대 차이 `0 ms`와 서로 다른 두 부하기의 오차 합이어야 한다(같은 부하기를 두 번 세지 않음) → Task 6 `spread_all_equal_uses_two_distinct_workers`.
5. **run을 받지 못한 채 끊기는 풀 스트림**(유휴 Pong만 쌓임)은 아무것도 쓰지 않고 패닉 없이 닫혀야 한다 → Task 2 `no_write_before_note_run`(이빨) + Task 4 `idle_pool_stream_with_pongs_writes_nothing`(스모크).

---

### Task 1: 와이어 — Ping/Pong 시각 칸 + 부하기 Pong 찍기 + 시험용 시계 밀기

**Files:**
- Modify: `crates/proto/proto/coordinator.proto` (`message Pong` :53, `message Ping` :236)
- Create: `crates/worker-core/src/clock.rs`
- Modify: `crates/worker-core/src/lib.rs` (`pub mod clock;`)
- Modify: `crates/worker-core/src/client.rs:134-140`(forward_inbound), `:291-298`(할당 대기), 테스트 리터럴 `:443`·`:532`
- Modify: `crates/worker-core/tests/register_opts_test.rs:66`
- Modify: `crates/controller/src/grpc/coordinator.rs:790`(심장박동), `:2148`(수락)
- Test: `crates/worker-core/src/clock.rs`(인라인), `client.rs` 인라인 forward 테스트, `crates/worker-core/tests/register_opts_test.rs`, `crates/controller/tests/pool_register_ping_test.rs`, `coordinator.rs` 인라인 `fresh_idle_pinged_not_evicted`

**Interfaces:**
- Produces (worker-core `clock`): `pub const SKEW_ENV: &str = "HANDICAP_DEBUG_CLOCK_SKEW_MS"`, `pub fn parse_skew(raw: Option<&str>) -> i64`, `pub fn pong_stamp(now_ms: i64, skew_ms: i64) -> i64`(= `now_ms.saturating_add(skew_ms)`), `pub fn stamp_now() -> i64`(SystemTime ms + `skew_ms()`), `fn skew_ms() -> i64`(`OnceLock`, 첫 호출에 env 읽기 + 0 아니면 `warn!` 「시험용 시계 밀기 {n} ms가 켜져 있음 — 시계 차이 값이 실제와 다름」), `pub fn pong_for(ping: &pb::Ping, recv_ms: i64) -> pb::Pong`(`nonce`·`ping_sent_ms = ping.sent_ms`·`recv_ms`·`send_ms = stamp_now()`).
- Produces (proto): `pb::Ping { nonce, sent_ms }`, `pb::Pong { nonce, ping_sent_ms, recv_ms, send_ms }`.

- [ ] **Step 1: 실패하는 테스트**
  - `clock.rs` 인라인: `parse_skew(None)==0`, `Some("2000")==2000`, `Some("-2000")==-2000`, `Some(" 5 ")==5`, `Some("abc")==0`, `Some("")==0`; `pong_stamp(1_000, 2_000)==3_000`, `pong_stamp(1_000, -2_000)==-1_000`, `pong_stamp(i64::MAX, 1)==i64::MAX`; `pong_for(&Ping{nonce:3, sent_ms:123}, 456)` → `nonce==3 && ping_sent_ms==123 && recv_ms==456 && send_ms>=456`(skew 0 환경 가정 — 테스트 프로세스는 env를 바꾸지 않는다).
  - `client.rs` 기존 forward 테스트(:524 근처, `Ping{nonce:7}`)를 `Ping{nonce:7, sent_ms:123}`로 바꾸고 Pong에 `ping_sent_ms==123`, `recv_ms>1_700_000_000_000`, `send_ms>=recv_ms` 단언 추가.
  - `register_opts_test.rs`: `ping(n)`이 `sent_ms: 77`을 싣게 하고, 할당 대기 중 Ping에 답한 Pong을 스텁이 받아 `ping_sent_ms==77 && recv_ms>0 && send_ms>=recv_ms` 단언하는 테스트 `wait_loop_pong_carries_stamps` 추가(스텁이 inbound를 읽어 첫 Pong을 oneshot으로 돌려주게 확장).
  - `pool_register_ping_test.rs` `first_message_after_pool_register_is_ping`: `Ping(p)`에 `p.nonce==0 && p.sent_ms>1_700_000_000_000`.
  - `coordinator.rs` `fresh_idle_pinged_not_evicted`: 받은 Ping의 `sent_ms>0`.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-worker-core` / `cargo nextest run -p handicap-controller --features in-process -E 'test(first_message_after_pool_register_is_ping) | test(fresh_idle_pinged_not_evicted)'` → 컴파일 오류(필드 없음).
- [ ] **Step 3: 구현** — proto 필드(주석: 0 = 없음, Pong은 부하기 날 벽시계), `clock.rs`, 두 Pong 자리: Ping을 꺼낸 **즉시** `let recv_ms = clock::stamp_now();` 후 `Pong(clock::pong_for(&p, recv_ms))`. 컨트롤러 두 Ping 자리 `pb::Ping { nonce: 0, sent_ms: crate::store::now_ms() }`. 나머지 테스트 리터럴은 `..Default::default()` 없이 필드 명시. `grep -rn "pb::Ping {\|Ping { nonce\|Pong { nonce" crates desktop --include=*.rs`로 전 사이트 확인.
- [ ] **Step 4: GREEN** — 위 명령 + `cargo build --workspace --tests`. 데스크톱(게이트 밖 별도 workspace): `cargo build --manifest-path desktop/src-tauri/Cargo.toml` → exit 0(구현 중 실측 확정 — 이 브랜치와 무관한 이유로 실패하면 고치지 말고 보고).
- [ ] **Step 5: 커밋** — `feat(proto): Ping/Pong 시각 칸 + 부하기 Pong 찍기 + 시험용 시계 밀기 (usage-fixes 2a)`.

### Task 2: 시계 계산 — 순수 `ClockTracker` + ADR-0069

**Files:**
- Create: `crates/controller/src/grpc/coordinator/clock.rs`
- Modify: `crates/controller/src/grpc/coordinator.rs:32` 근처 — `#[cfg_attr(not(test), allow(dead_code))] // Task 4가 처리기에 배선하며 지운다` 한 줄을 `mod clock;` 바로 위에(pre-commit `clippy --all-targets -D warnings`가 아직 안 쓰는 `pub(crate)` 항목을 dead_code로 막으므로 — Task 4에서 제거)
- Create: `docs/adr/0069-worker-clock-offset.md`(MADR), Modify: 루트 `CLAUDE.md` 「알아둘 결정들」 한 줄
- Test: `clock.rs` 인라인 `mod tests`

**Interfaces:**
- Produces:
  - 상수 `RING: usize = 8`, `CHAIN_PINGS: u64 = 5`, `MAX_RTT_MS: i64 = 10_000`, `MAX_ABS_OFFSET_MS: i64 = 86_400_000`, `FRESH_MS: i64 = 600_000`.
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub(crate) struct ClockSample { pub offset_ms: i64, pub err_ms: i64, pub rtt_ms: i64, pub at_ms: i64 }`(`at_ms` = t3).
  - `pub(crate) fn sample_from_pong(t0: i64, t1: i64, t2: i64, t3: i64) -> Option<ClockSample>` — 0 칸 검사는 호출자(`on_pong`)가 하고, 이 함수는 산술·범위 버림만.
  - `#[derive(Default)] pub(crate) struct ClockTracker`, `pub(crate) struct PongStep { pub write: Option<ClockSample>, pub next_ping: Option<u64> }`.
  - `ClockTracker::best_since(&self, min_at_ms: i64) -> Option<ClockSample>`(`at_ms >= min_at_ms` 중 최소 rtt, 같으면 나중 — `note_run`이 쓴다), `#[cfg(test)] fn best(&self) -> Option<ClockSample>`(= `best_since(i64::MIN)`, 테스트 전용이라 Task 4에서 allow를 지워도 dead_code가 나지 않는다), `note_run(&mut self, now_ms: i64) -> Option<ClockSample>`(run을 안 순간: 이후 쓰기 허용 + `at_ms >= now_ms − FRESH_MS`인 표본의 최선을 돌려주고 그 rtt를 「쓴 값」으로 기억), `start_chain(&mut self) -> Option<u64>`(처음만 `Some(1)`), `chain_send_failed(&mut self)`, `on_pong(&mut self, pong: &pb::Pong, t3_ms: i64) -> PongStep`.
- `on_pong` 규칙: 옛 Pong = `recv_ms == 0 || send_ms == 0`. 세 칸 중 하나라도 0이면 표본 없음, 아니면 `sample_from_pong` 결과를 고리에 넣는다(9번째부터 가장 오래된 것 버림). `write` = run을 안 뒤이고 표본이 있고 (쓴 값 없음 ∨ `rtt < 쓴 rtt`)일 때 — `write`를 돌려줄 때 기억하는 「쓴 rtt」도 그 표본의 rtt로 바꾼다. 사슬: `nonce != 0` 이고 기다리던 nonce와 같을 때만 움직인다 — 옛 Pong이면 사슬 끝, `nonce < CHAIN_PINGS`면 다음 nonce, 아니면 끝. 버린 표본(옛 Pong 아님)도 다음 nonce를 보낸다.

- [ ] **Step 1: 실패하는 테스트** (이름·값 그대로)
  - `symmetric_delay_exact`: `sample_from_pong(1000, 3010, 3012, 1022)` → `offset 2000, rtt 20, err 11`.
  - `asymmetric_delay_truth_within_err`: `(1000, 3030, 3031, 1033)` → `offset 2014, rtt 32, err 17`, `|2014−2000| <= 17`.
  - `sub_ms_truth_within_err`(참값 2000.7): `(1000, 3005, 3006, 1010)` → `rtt 9, offset 2000, err 6`, `2000.7` ∈ `[offset−err, offset+err]`.
  - `plus_one_needed_at_zero_rtt`(참값 2000.7, 실현 가능: 보냄 1000.0·받음 1000.1·답함 1000.2·도착 1000.25): `(1000, 3000, 3000, 1000)` → `rtt 0, offset 2000, err 1`, `2000.7` ∈ `[1999, 2001]` — `+1`을 빼면 err 0이라 RED.
  - `negative_odd_sum_truncates_toward_zero`: `(3000, 1000, 1001, 3002)` → `rtt 1, offset −2000`(합 −4001 / 2; `>>1`·`div_euclid`면 −2001로 RED), `err 2`.
  - `discards`: `t2<t1` `(1000,3006,3005,1010)`·`rtt<0` `(1000,3005,3006,999)`·`rtt 10_001` `(0,5,5,10_001)` → None; `rtt 10_000` `(0,5,5,10_000)` → Some; `|offset| 86_400_001` `(0,86_400_001,86_400_001,0)` → None; `86_400_000` → Some; `(i64::MIN, i64::MAX, i64::MAX, i64::MIN)`·`(0, i64::MAX, 0, i64::MIN)` → None(패닉 없음).
  - `on_pong_zero_field_no_sample`: `ping_sent_ms`·`recv_ms`·`send_ms` 각각 0인 Pong → `best()==None`.
  - `best_min_rtt_ties_later` · `ring_drops_oldest_after_8`(rtt 1인 표본을 첫째로, 이후 rtt 5 표본 8개 → `best().rtt_ms==5`).
  - R4: `first_sample_after_note_run_is_written`(표본 없이 `note_run` → None, 다음 `on_pong` → `write==Some`), `smaller_rtt_written_equal_or_larger_not`, `note_run_ignores_stale_samples`(`at_ms = now − 600_001`만 → None; 그 뒤 새 표본 → write), `no_write_before_note_run`.
  - 사슬: `chain_runs_one_to_five_then_stops`(start→1, Pong 1..4 → next 2..5, Pong 5 → None), `chain_ignores_heartbeat_pong`(nonce 0 → next None, 기다림 유지), `chain_ignores_duplicate_and_unexpected_nonce`(Pong 1 두 번 → 둘째 next None; Pong 4가 기다림 2일 때 → None), `old_pong_stops_chain`(옛 Pong 1 → None, 이후 Pong 2 → None), `discarded_sample_still_advances`(rtt 10_001인 Pong 1 → next 2), `send_failed_stops_chain`, `start_chain_only_once`.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller -E 'test(/coordinator::clock::/)'` → 컴파일 오류.
- [ ] **Step 3: 구현** — 위 Interfaces. `err = rtt.checked_add(1)?/2 + 1`(rtt ≥ 0 보장 뒤 ceil).
- [ ] **Step 4: GREEN** + **되돌려 확인**(각각 고의 회귀 → RED → 원복 → GREEN, 결과를 리포트에 적는다): 버림 조건 하나(`rtt > MAX_RTT_MS` 검사 삭제), `err`의 `+1` 삭제(`plus_one_needed_at_zero_rtt` RED), 최소 rtt 선택(`<=` ↔ `<`), R4 「더 나을 때만」(`<` → `<=`).
- [ ] **Step 5: ADR-0069** — 맥락(그래프 끝 하강 가설·부하기 사이 차이가 원인), 결정(NTP식 4시각·min-rtt·`err` 정의·스트림 지역 표본·run을 아는 때·「나아질 때만 씀」·열의 뜻), **셋째 부하기 단서**(화면 ±는 표시한 두 부하기의 오차 합, 참 최대 차이는 `max(oᵢ − oⱼ + errᵢ + errⱼ)`까지 — LAN 수 ms라 판단 띠 불변), 2b(맞춘 시계로 기록·열 뜻 변경)·2c(보고 완료 경계·3초)가 고쳐 쓸 것. 루트 `CLAUDE.md`에 `- **0069** 부하기 시계 차이: Ping/Pong 4시각 min-rtt 측정 + run_workers 저장 + 리포트 표시(2b·2c가 시계 맞춤·보고 경계로 확장)`.
- [ ] **Step 6: 커밋** — `feat(controller): 부하기 시계 차이 계산 ClockTracker + ADR-0069 (usage-fixes 2a)`.

### Task 3: 저장·리포트 JSON — migration 0034 + `set_worker_clock` + `WorkerHealthWorker` 두 칸 + UI 스키마

**Files:**
- Modify: `crates/controller/src/store/mod.rs`(`ensure_run_workers_clock`, `connect()` 끝 `// migration 0034 (Rust-guarded; see fn)`)
- Modify: `crates/controller/src/store/worker_health.rs`(`RunWorkerRow` :31 두 칸, `run_workers` SELECT :202, 새 `set_worker_clock`)
- Modify: `crates/controller/src/worker_health.rs`(`WorkerHealthWorker` :152 두 칸, `:468` 리터럴, 테스트 `RunWorkerRow` 리터럴 :697·:1062·:1570)
- Modify: `testdata/worker_health_report.json`
- Modify: `ui/src/api/schemas.ts:1018`(`clock_offset_ms: z.number().nullable()`, `clock_error_ms: z.number().nullable()`), UI fixture: `ui/src/components/workerHealth/__tests__/reportView.test.ts`·`WorkerHealthSection.test.tsx`·그 밖에 `pnpm build`가 가리키는 곳
- Test: store 인라인 테스트, `worker_health.rs` `wire_fixture_matches`, `ui/src/api/__tests__/workerHealth.test.ts`

**Interfaces:**
- Produces: `pub async fn set_worker_clock(db: &Db, run_id: &str, worker_id: &str, offset_ms: i64, err_ms: i64) -> sqlx::Result<u64>`(rows affected, `UPDATE run_workers SET clock_offset_ms=?, clock_error_ms=? WHERE run_id=? AND worker_id=?`). `RunWorkerRow.clock_offset_ms: Option<i64>`·`clock_error_ms: Option<i64>`. `WorkerHealthWorker.clock_offset_ms: Option<i64>`·`clock_error_ms: Option<i64>`(serde 기본 = `null`로 늘 냄 — `skip_serializing_if` 금지). UI `WorkerHealthReport["workers"][number]`에 같은 두 키.

- [ ] **Step 1: 실패하는 테스트**
  - store: `set_worker_clock_updates_existing_row`(`insert_run_worker` 후 `set_worker_clock(.., 2310, 3)` → `1`, `run_workers()` 첫 줄 `Some(2310)`/`Some(3)`; 쓰기 전엔 둘 다 `None`), `set_worker_clock_without_row_creates_nothing`(→ `0`, `run_workers()` 빈 목록), `migration_0034_idempotent`(`tempfile` 파일 DB에 `store::connect`를 두 번 — 두 번째가 Ok이고 열이 하나씩만 있음: `SELECT COUNT(*) FROM pragma_table_info('run_workers') WHERE name IN ('clock_offset_ms','clock_error_ms')` = 2).
  - `wire_fixture_matches`: 부하기 a의 `RunWorkerRow`에 `clock_offset_ms: Some(2310), clock_error_ms: Some(3)`, b는 `None`; 골든에 a `"clock_offset_ms": 2310, "clock_error_ms": 3`, b 둘 다 `null`.
  - UI `workerHealth.test.ts`: 골든 파싱 후 `workers[0].clock_offset_ms===2310`, `workers[1].clock_offset_ms===null`; 두 키를 뺀 객체는 파싱 실패(필수 키).
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller -E 'test(set_worker_clock) | test(migration_0034) | test(wire_fixture_matches)'`, `cd ui && pnpm test src/api/__tests__/workerHealth.test.ts`.
- [ ] **Step 3: 구현** — `/new-migration` 스킬의 3b(Rust 가드) 절차; 두 열을 각각 `pragma_table_info('run_workers')`로 검사. 번호 계산 명령으로 0034 확인.
- [ ] **Step 4: GREEN** — `cargo build --workspace --tests` + 위 테스트 + `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(controller): run_workers 시계 열(migration 0034) + 리포트 부하기 시계 칸 (usage-fixes 2a)`.

### Task 4: 스트림 처리기 연결 — `StreamClock` + 사슬 + RunStatus 순서

**Files:**
- Modify: `crates/controller/src/grpc/coordinator/clock.rs`(`StreamClock` 추가)
- Modify: `crates/controller/src/grpc/coordinator.rs` 스트림 처리기(`channel` :2054~): 지역 변수, Register 갈래 데이터셋 루프 뒤(:2275-2279), MetricBatch·Health 받아들이는 가지, RunStatus 갈래(:2299-2305), Pong 갈래(:2307)
- Create: `crates/controller/tests/clock_offset_stream_test.rs`

**Interfaces:**
- Consumes: Task 2 `ClockTracker`·`PongStep`, Task 3 `set_worker_clock`.
- Produces: `#[derive(Default)] pub(crate) struct StreamClock { tracker: ClockTracker, run: Option<String> }`,
  `async fn run_known(&mut self, state: &CoordinatorState, tx: &mpsc::Sender<Result<ServerMessage, Status>>, worker_id: &str, run_id: &str)` — `run_id`가 빈 글자이거나 `self.run`이 이미 있으면 아무것도 안 함(첫 run id만); 없으면 `self.run = Some(run_id)`로 두고 `note_run(now_ms())` 결과를 쓰고 `start_chain()`의 nonce로 사슬 Ping을 `try_send`(실패 → `chain_send_failed`).
  `async fn on_pong(&mut self, state, tx, worker_id: Option<&str>, pong: &pb::Pong)` — `worker_id`가 None이면 무시; `t3 = now_ms()`; `next_ping`을 먼저 `try_send`(실패 → `chain_send_failed`), 그 뒤 `write`와 `self.run`이 있으면 `set_worker_clock`(Err → `warn!`).
  사슬 Ping = `ServerMessage { payload: Some(ServerPayload::Ping(pb::Ping { nonce, sent_ms: now_ms() })) }`.
- 처리기 배선: `let mut clock = StreamClock::default();`. 기존 `run_id`의 뜻·쓰임(:2311, :2343-2349)은 그대로.
  - Register 갈래: 할당·데이터셋 루프 **뒤** `clock.run_known(&state, &tx, &reg.worker_id, &reg.run_id)`.
  - MetricBatch 가지(이름이 맞아 `ingest_and_forward`에 넘기는 가지)·Health 가지(`ingest_health`에 넘기는 가지): 넘기기 전에 `run_known(.., &batch.run_id / &h.run_id)`.
  - RunStatus 갈래: `if let Some(wid)` 안에서 **`record_phase` 앞에** `run_known(.., wid, &s.run_id)`.
  - Pong 갈래: `clock.on_pong(&state, &tx, worker_id.as_deref(), &p)`.

- [ ] **Step 1: 실패하는 테스트** (`clock_offset_stream_test.rs`, 손 스트림 — 하니스는 `tests/pool_e2e.rs`의 `bind_local`·`boot_pool`(`NoopDispatcher`)·`create_scenario`·`create_run`을 복사, DB는 `tempfile` 파일, 풀 모드 + 토큰). 손 부하기 = `CoordinatorClient` + `Register { run_id: "", reports_health: false, token, .. }`(전 필드 명시). Pong은 받은 Ping의 `sent_ms`를 `ping_sent_ms`로, `recv_ms = send_ms = 테스트 프로세스 now_ms`.
  - `runstatus_writes_clock_before_completed`: 수락 Ping(nonce 0)에 Pong → run 생성(vus 1, duration 1) → `Assignment` 받음 → `CREATE TABLE probe(v INTEGER)` + `CREATE TRIGGER probe_t AFTER UPDATE OF status ON runs WHEN NEW.status='completed' BEGIN INSERT INTO probe SELECT clock_offset_ms FROM run_workers WHERE run_id=NEW.id; END` → `RunStatus { run_id, phase: Completed }` 전송(Health·MetricBatch 없음) → run이 `completed`가 될 때까지 폴링(5 s) → `probe`에 한 줄, 값 non-null. **되돌려 확인**: `run_known`을 `record_phase` 뒤로 옮기면 값 NULL로 RED.
  - `old_pong_leaves_null_and_stops_chain`: 수락 Ping에 옛 Pong(`nonce 0`, 시각 0) → run 생성·`Assignment` → `RunStatus { phase: Started }` → 사슬 Ping(nonce 1, `sent_ms>0`) 받음 → 옛 Pong(nonce 1) → 1 s 동안 nonce ≥ 1 Ping이 더 오지 않음 → `Completed` → `run_workers` 두 열 NULL.
  - `chain_sends_exactly_five_with_heartbeat_pongs_mixed`: 수락 Pong → run·`Assignment` → `Started` → 사슬 Ping마다 시각 있는 Pong을 답하되 각 답 앞에 요청 없는 `Pong { nonce: 0, 시각 있음 }`을 하나씩 끼움 → 받은 사슬 nonce가 정확히 `[1,2,3,4,5]`, 그 뒤 1 s 동안 더 없음 → `Completed` → 두 열 non-null, `|offset| <= err`.
  - `empty_run_id_does_not_lock_measurement`: 수락 Pong → run·`Assignment` → `RunStatus { run_id: "", phase: Started }`(빈 run id — `record_phase`는 무시) → 그 뒤 `RunStatus { run_id, Completed }` → 두 열 non-null(빈 run id가 측정 run을 잠갔다면 NULL).
  - `idle_pool_stream_with_pongs_writes_nothing`(스모크 — 기능이 없어도 통과한다; 「유휴 Pong이 아무 줄도 만들지 않고 처리기가 깨지지 않는다」만 본다, Review Focus 5의 이빨은 Task 2 `no_write_before_note_run`): 수락 Pong 뒤 시각 있는 `nonce 0` Pong 3개 → 스트림 닫기 → `run_workers` 줄 0, 컨트롤러 계속 살아 있음(두 번째 손 부하기가 수락 Ping을 받음).
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller --test clock_offset_stream_test` → 실패(열 NULL / 사슬 Ping 없음).
- [ ] **Step 3: 구현** — 위 Interfaces. Task 2가 `mod clock;`에 단 `#[cfg_attr(not(test), allow(dead_code))]`와 그 주석을 **지운다**(이제 쓰인다 — 남은 dead_code 경고가 있으면 그 항목을 지우거나 쓰는 쪽을 고친다, allow로 덮지 않는다). 핸들러 본문에서 잠금을 쥔 채 `run_known`/`on_pong`을 부르지 않는다(지금 처리기 갈래는 잠금 밖이므로 위치만 지키면 된다).
- [ ] **Step 4: GREEN** + 되돌려 확인(RunStatus 순서) + `cargo nextest run -p handicap-controller --features in-process`(전체, 실행 수 확인 — 풀 e2e가 `in-process` 게이트).
- [ ] **Step 5: 커밋** — `feat(controller): 스트림마다 부하기 시계 재기·저장 (usage-fixes 2a)`.

### Task 5: 실제 부하기로 끝까지 — subprocess·풀·시계 밀기·요청 없는 부하기

**Files:**
- Create: `crates/controller/tests/clock_offset_e2e.rs`(하니스: subprocess는 `tests/worker_health_e2e.rs`의 `worker_bin_path`·`boot`·`run_six_seconds` 방식, 데이터셋 업로드·`data_binding`은 `tests/e2e_test.rs::data_binding_per_vu_injects_distinct_values`(:1156) 방식, 풀은 `tests/pool_e2e.rs`의 `boot_pool`·`spawn_pool_worker`·`wait_idle` — `spawn_pool_worker`에 env 인자를 받는 판을 만든다)

**Interfaces:**
- Consumes: Task 1–4 전부(프로덕션 변경 없음 — 테스트만).

- [ ] **Step 1: 테스트 작성**
  - `subprocess_run_with_dataset_records_clock`: per_vu 데이터셋 바인딩 run(3 s) → 끝난 뒤 `run_workers`의 모든 줄 `clock_offset_ms`·`clock_error_ms` non-null, `|offset| <= err`.
  - `pool_worker_with_skew_records_offset`: 풀 부하기 둘 — 하나는 `Command::env("HANDICAP_DEBUG_CLOCK_SKEW_MS", "2000")` — run(vus 2, 3 s) → 밀린 부하기 `|offset − 2000| <= err`, 다른 부하기 `|offset| <= err`. 리포트 `GET /api/runs/{id}/report`의 `worker_health.workers[*].clock_offset_ms`도 같은 값.
  - `pool_worker_without_requests_learns_run_from_health`: wiremock `set_delay(8 s)`, 풀 부하기 1대, run 3 s → run 생성 뒤 5 s 안에 `run_workers.clock_offset_ms` non-null **이면서** 그 run의 `run_metrics` 줄 0(=`WorkerHealth`로 run을 알았다).
- [ ] **Step 2: 실행** — 셸에 `HANDICAP_DEBUG_CLOCK_SKEW_MS`가 없는지 먼저 확인(`env` 출력에 없어야 한다 — 남아 있으면 subprocess 부하기까지 물려받아 `|offset| <= err`가 깨진다). `cargo build -p handicap-worker` 먼저, 그다음 `cargo nextest run -p handicap-controller --test clock_offset_e2e` → PASS. **되돌려 확인**: Task 4의 Health 가지 `run_known` 호출을 잠시 지우면 세 번째 테스트 RED → 원복.
- [ ] **Step 3: 커밋** — `test(controller): 실제 부하기로 시계 차이 저장 확인 (usage-fixes 2a)`.

### Task 6: 화면 계산 — `clockBoxView`·서식 함수

**Files:**
- Create: `ui/src/components/workerHealth/clockView.ts`
- Modify: `ui/src/i18n/ko.ts`(`workerHealth` 블록 :4117)
- Test: `ui/src/components/workerHealth/__tests__/clockView.test.ts`

**Interfaces:**
- Produces:
  - `export const CLOCK_WARN_MS = 500`
  - `export function clockOffsetText(ms: number): string` — `|ms| >= 1000`이면 초: 정수 계산 `c = Math.floor((|ms| + 5) / 10)`, `${Math.floor(c/100)}.${String(c%100).padStart(2,"0")}초`; 아니면 `${|ms|} ms`. 부호: `ms > 0` → `+`, `ms < 0` → `−`(U+2212), `0` → 없음(`0 ms`).
  - `export function clockSpreadText(ms: number): string` — 같은 서식, 부호 없음.
  - `export type ClockRow = { label: string; offset: string | null; err: string | null }`(`err` = `(±3 ms)`; 둘 다 null = 모름)
  - `export type ClockBox = { rows: ClockRow[]; summary: string; warn: boolean }`
  - `export function clockBoxView(wh: WorkerHealthReport | undefined): ClockBox | null` — `wh` 없음·`workers` 빈 목록이면 `null`. 라벨 `workerLabel(i, w.hostname)`(`wh.workers` 순서 i). 값 있음 = 두 칸 모두 non-null. 값 있는 부하기를 offset으로 안정 정렬해 첫째(최소)·끝(최대) — 서로 다른 두 부하기. summary: 2대 이상 `t.clockSpread(clockSpreadText(max−min), errMin+errMax)`, 1대 `t.clockOne(clockOffsetText(o), err)`, 0대 `t.clockAllUnknown`; 0대 변형이 아니고 모름이 n ≥ 1이면 뒤에 `t.clockSkipped(n)`. `warn = 2대 이상 && (max−min) >= CLOCK_WARN_MS`.
- ko 추가(값 그대로): `clockTitle: "부하기 시계 차이"`, `clockSpread: (v: string, e: number) => \`부하기 사이 최대 ${v} (±${e} ms)\``, `clockOne: (v: string, e: number) => \`부하기 1대 · ${v} (±${e} ms)\``, `clockAllUnknown: "모두 모름 — 옛 버전 부하기"`, `clockSkipped: (n: number) => \` · 잴 수 없는 부하기 ${n}대는 빠짐\``, `clockErr: (e: number) => \`(±${e} ms)\``, `clockUnknown: "모름 — 옛 버전 부하기"`, `clockColValue: "시계 차이"`, `clockNote: "PC 시계가 컨트롤러 시계보다 앞선(+)·늦은(−) 정도입니다. 괄호는 잰 값의 최대 오차입니다. 부하기 사이 최대 차이는 가장 앞선 부하기와 가장 늦은 부하기의 차이이고, ±는 그 두 부하기의 오차를 더한 값입니다."`, `clockWarn: "부하기끼리 시계가 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다."`. 열 머리 「부하기」는 기존 `ko.workerHealth.colWorker`(「부하기」, `ko.ts:4181`) 재사용.

- [ ] **Step 1: 실패하는 테스트**
  - 서식 표: `2310→"+2.31초"`, `2305→"+2.31초"`, `-1050→"−1.05초"`, `-1000→"−1.00초"`, `1000→"+1.00초"`, `999→"+999 ms"`, `-999→"−999 ms"`, `4→"+4 ms"`, `-12→"−12 ms"`, `0→"0 ms"`; `clockSpreadText(2000)==="2.00초"`, `(6)==="6 ms"`, `(0)==="0 ms"`.
  - `clockBoxView`: `undefined`·`workers: []` → null; 세 대(+3/err2, +2000/err3, −1/err2) → summary `"부하기 사이 최대 2.00초 (±5 ms)"`, warn true, 라벨 `"부하기 1 · <host>"`, 값 `"+3 ms"`·`"(±2 ms)"`; 499 차이 → warn false, 500 → true; 한 대만 값 + 한 대 모름 → `"부하기 1대 · 0 ms (±1 ms) · 잴 수 없는 부하기 1대는 빠짐"`; 두 대 값 + 한 대 모름 → 끝에 `" · 잴 수 없는 부하기 1대는 빠짐"`, 모름 줄 `offset===null`; 모두 모름 → `"모두 모름 — 옛 버전 부하기"`(빠짐 덧말 없음), warn false; `spread_all_equal_uses_two_distinct_workers`(셋 다 +5, err 1·2·4 → `"부하기 사이 최대 0 ms (±5 ms)"` — 정렬 첫째 err 1 + 끝 err 4); 호스트 없는 부하기 라벨 `"부하기 2"`.
- [ ] **Step 2: RED** — `cd ui && pnpm test src/components/workerHealth/__tests__/clockView.test.ts`.
- [ ] **Step 3: 구현**.
- [ ] **Step 4: GREEN** — `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): 부하기 시계 차이 화면 계산 (usage-fixes 2a)`.

### Task 7: 화면 — 접힌 「부하기 시계 차이」 상자

**Files:**
- Create: `ui/src/components/workerHealth/ClockOffsetBox.tsx`
- Modify: `ui/src/components/workerHealth/styles.ts`(`NOTE_TEXT`·`SUMMARY_SUB_WARN`·`CLOCK_HINT`·`CLOCK_ERR`·`CLOCK_UNKNOWN` 내보내기), `WorkerHealthSection.tsx`(:15 `NOTE`를 `` `mt-2 ${NOTE_TEXT}` ``로, 상자 마운트)
- Test: `ui/src/components/workerHealth/__tests__/ClockOffsetBox.test.tsx`, `WorkerHealthSection.test.tsx`

**Interfaces:**
- Consumes: Task 6 `clockBoxView`, `ClockBox`.
- Produces: `export function ClockOffsetBox({ box }: { box: ClockBox })`.
- 클래스(목업 안 A 대조로 확정한 값): `NOTE_TEXT = "text-[13px] text-slate-600"`, `SUMMARY_SUB_WARN = "ml-1.5 font-normal text-amber-700"`(amber-600 금지, `SUMMARY_SUB`에 색을 덧붙이지 않는다), `CLOCK_HINT = "rounded-md border border-amber-200 bg-amber-50 px-2.5 py-1.5 text-[13px] text-amber-800"`, `CLOCK_ERR = "text-slate-500"`, `CLOCK_UNKNOWN = "text-slate-400"`.
- 구조: `<div className="mt-2"><details className={DETAILS}><summary className={SUMMARY}>{t.clockTitle}<span className={warn ? SUMMARY_SUB_WARN : SUMMARY_SUB}>{summary}</span></summary><div className="flex flex-col gap-2.5 px-3 pb-3"><p className={NOTE_TEXT}>{t.clockNote}</p>{warn && <p className={CLOCK_HINT}>{t.clockWarn}</p>}<div className="overflow-x-auto"><table className="w-full border-collapse text-[13px]">` 머리 `TH` 두 칸, 줄마다 이름 칸 `<span className="block max-w-[170px] truncate sm:max-w-[220px]" title={label}>`(좁은 화면 170 px = 목업 `.narrow .label`, 넓으면 `IntervalTable`과 같은 220 px), 값 칸 `TD`(nowrap) — 값 있으면 `{offset} <span className={CLOCK_ERR}>{err}</span>`, 모름이면 `<span className={CLOCK_UNKNOWN}>{t.clockUnknown}</span>`. `<details>`에 `open` 없음, `<summary>` 안에 버튼·HelpTip 없음.
- 마운트: `WorkerHealthSection`에서 `const box = clockBoxView(workerHealth)`; `body` 뒤(절 맨 아래, `PageSection` 안) `{box && <ClockOffsetBox box={box} />}` — 네 상태 모두. `oldRun`은 `workerHealth === undefined`라 null.

- [ ] **Step 1: 실패하는 테스트** (덧말 세 모양·「빠짐」 글자는 Task 6 `clockBoxView` 단위가 잡고, RTL은 그 글자가 summary에 그대로 들어가는지·클래스·구조만 본다)
  - `ClockOffsetBox.test.tsx`: summary 덧말 글 = `box.summary`; 기본 접힘 `container.querySelector("details")!.open === false`; `summary` 안 `button` 0개; summary 덧말 클래스: 499 → `SUMMARY_SUB`와 같고 안내 글 없음, 500 → `SUMMARY_SUB_WARN`과 같고 `t.clockWarn` 있음; 뜻 안내 글 `t.clockNote` 있음; 모름 줄 글 「모름 — 옛 버전 부하기」; 긴 이름 칸 `title` = 전체 라벨.
  - `WorkerHealthSection.test.tsx`: 네 상태(`none`·`oldWorker`, `noSeconds`, `ok`, `overloaded`) 픽스처 각각에서 「부하기 시계 차이」 summary 있음; `workerHealth` undefined(`oldRun`)·`workers: []`(noSeconds)에서 없음; 기존 `NOTE` 쓰는 글(부분 측정 안내)의 class가 `"mt-2 text-[13px] text-slate-600"` 그대로.
- [ ] **Step 2: RED** — `cd ui && pnpm test src/components/workerHealth`.
- [ ] **Step 3: 구현**.
- [ ] **Step 4: GREEN** — `pnpm lint && pnpm test && pnpm build`. **받아들인 차이**(목업과 다름 — 기존 모양 일관성 우선, spec이 정함): 펼친 안 간격 `gap-2.5`(10 px, 목업 8 px = `SecondsCharts` 틀), 상자 위 간격은 앞 `DETAILS`의 `mb-6`과 겹쳐 24 px(목업 8 px — 「초마다 부하기 상태」 상자와 같은 쌓임). **목업 대조**(첫 렌더 직후, orchestrator): `ui/dist`로 리포트 화면을 띄울 수 없으면 Task 7 RTL 렌더 결과의 class 목록을 목업 `details`·`.sub`·`.sub.amber`·`.dbody`·`.note`·`.hint`·`.label`·`.unknown`·`.err` CSS와 한 줄씩 대조해 리포트에 표로 남긴다(실제 화면 대조는 라이브 검증에서).
- [ ] **Step 5: 커밋** — `feat(ui): 리포트 부하기 상태에 시계 차이 상자 (usage-fixes 2a)`.

---

## 라이브 검증 (구현 뒤, orchestrator — 슬라이스 파이프라인 5단계)

spec 「검증 (2a) — 라이브」를 그대로 따른다. 요점:
1. 워크트리 자체 바이너리(`cargo build -p handicap-worker -p handicap-controller`, `just ui-build`), 포트는 `lsof`로 비었는지 읽고 기동.
2. 풀 모드 컨트롤러 + 부하기 3대(한 대 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`) run → 리포트 상자에 `+2.00초 (±N ms)`, 나머지 `±err` 안 ms. 다른 run에서 `-2000` → `−2.00초`. subprocess 모드 run 1개 값 채워짐.
3. **대조 실험**: 밀지 않은 3대 고정 VU 60 s run, 1 s 폴링마다 실행 중 그래프 마지막 점 / 앞 10 s 평균 비율 기록 → 최소·중앙값·0.9 미만 폴링 수를 사용자에게 보인다(3번 이상이면 하강 — 2b 전에 보고).
4. 극단값: master 부하기 바이너리를 풀에 붙여 「모름」. 최악 글자는 실제 run으로 만들 수 없으므로 끝난 run의 `run_workers`를 직접 UPDATE한다(spec :84의 「8대는 빠짐」은 최대 차이 변형에선 불가능 — 2대 이상 값이 있어야 하므로 9대면 모름 최대 7대): 부하기 9대, 255자 끊을 데 없는 호스트 이름, 2대 `clock_offset_ms = −86400000 / +86400000`·`clock_error_ms = 5001`, 7대 NULL → 덧말 「부하기 사이 최대 172800.00초 (±10002 ms) · 잴 수 없는 부하기 7대는 빠짐」. 1대 변형 최악(1대 `+86400000`/`5001`, 8대 NULL → 「부하기 1대 · +86400.00초 (±5001 ms) · 잴 수 없는 부하기 8대는 빠짐」)도. 360 px에서 네 상태 각각 접힘·펼침 rect 넘침 0(리포트는 한 번만 받으므로 UPDATE 뒤 화면 새로 고침).

## 사실 주장 원장 (디스패치 전 재실행)

- Ping/Pong 생성 자리: `grep -rn "pb::Ping {\|Ping { nonce\|Pong { nonce\|Pong(Pong" crates desktop --include=*.rs` → `coordinator.rs:790·2148`, `client.rs:138·294·443·532`, `register_opts_test.rs:66`(2026-12-16).
- 처리기 지점: `grep -n "for ws in &streams\|Some(WorkerPayload::Pong(_))\|Some(WorkerPayload::RunStatus(s))\|worker_id = Some(reg.worker_id" crates/controller/src/grpc/coordinator.rs`.
- `run_workers` 리터럴: `grep -rn "RunWorkerRow {\|WorkerHealthWorker {" crates/` → src `worker_health.rs:468·697·1062·1570`, store `:212`.
- 골든 공유: `grep -rln "worker_health_report.json" ui/src crates` → `reportView.test.ts`·`workerHealth.test.ts`·`worker_health.rs`.
- 다음 migration 번호: `/new-migration` 1) 명령 → 0034.
- Phase 이름: `grep -n "PHASE_" crates/proto/proto/coordinator.proto` → `STARTED=1`·`COMPLETED=2`(Running 없음).
- `NOTE` 위치: `grep -n "const NOTE" ui/src/components/workerHealth/WorkerHealthSection.tsx` → :15.
