# 끝난 부하기의 늦은 보고 (late-reports) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

REVIEW-GATE: APPROVED

**Goal:** 계단 run의 즉시 정지가 보고가 온 순서와 상관없이 같은 판정을 낸다.

**Architecture:** 부하기가 이미 매초 보내는 `ReportedThrough` 신호를 계단 감시도 듣고, 초의 완결을 「끝 보고 ∨ 수위 ∨ 신호」로만 정한다(Task 2). 그 신호가 run 끝에서도 참이도록 엔진이 플러셔를 먼저 멈추고 마지막 값을 꺼낸다(Task 1). 와이어·DB·화면은 그대로다.

**Tech Stack:** Rust(tokio, tokio-util `CancellationToken`, tonic/prost), Python 3 표준 라이브러리(라이브 도구).

**Spec:** `docs/superpowers/specs/2026-12-25-late-reports-design.md`(R1–R9). 이 plan과 spec이 다르면 spec이 맞다.

## Global Constraints

- 고치는 기존 테스트는 셋뿐이다(R7): `finished_worker_does_not_hold_seconds`, `reported_through.rs`·`connection_count.rs`의 신호 검사(더 엄하게). 다른 기존 테스트가 깨지면 고치지 말고 멈춰 보고한다.
- 계단 완결 규칙(`step_complete_for`)과 `WorkerEnded`의 `natural` 판단, `reached_end`의 본문은 고치지 않는다(R6). 완결된 계단을 언제 판정하는지와 동결을 적어 두는 모양은 Task 5가 바꾼다(R9). 신호를 계단 완결에 쓰지 않는다. spec §6의 거짓 「포화」는 이번에 고치지 않는다.
- 와이어·DB 스키마·`ui/` 변화 없음. proto는 주석 한 줄만.
- 새 테스트는 `docs/superpowers/specs/2026-12-25-late-reports-tools/`의 `engine-tests`·`controller-tests`·`kind-tests` 패치에 있다. 시제품에서 옛 코드 RED·새 코드 GREEN을 확인한 글이다. `git apply`가 실패하면 손으로 옮기되 단언의 값은 바꾸지 않는다.
- 결함을 변호하는 주석을 달지 않는다. 주석은 지금 코드의 사실만 적고 이 작업의 경위를 적지 않는다.
- 현장 서비스의 수치를 코드·테스트·커밋 메시지에 쓰지 않는다.
- 「되돌려 확인」 = 고친 줄을 되돌려 RED → 원복 GREEN. 보고에 두 출력의 Summary 줄을 적는다.
- 줄번호는 `8c8990da`의 값이다. `grep -n`으로 다시 확정한다.
- task마다 커밋 하나, FOREGROUND 단일 호출(600000 ms), 파이프·`--no-verify` 금지. 커밋 전 `cargo build -p handicap-worker`, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`. 커밋 뒤 `git log -1 --oneline`.
- 엔진·동시성 변경이라 Task 1·2·5의 code-quality 리뷰는 `model: opus`.

## Review Focus

1. 부하기가 바빠 신호가 한참 밀렸다가 끝 보고만 온 run — 꼬리 판정이 끝 보고에서 풀리고 보류로 세지 않는다(Task 2 `tail_without_signal_waits_for_worker_end`).
2. 데이터셋이 일찍 바닥난 부하기가 섞인 run에서 서버가 무너짐 — 다른 부하기의 느린 응답을 기다리지 않고 3초째에 멈춘다(Task 2 `drained_worker_with_signal_does_not_hold_seconds`).
3. 컨트롤러 연결이 끊긴 채 run이 끝남 — 엔진이 매달리지 않고 끝난다(Task 1 `run_ends_when_the_receiver_is_gone`).
4. 받는 쪽이 느려 채널이 가득 찬 run — 순서 보장이 그대로다(Task 1 `slow_receiver_keeps_the_signal_contract`).
5. 시계가 하루 넘게 틀린 부하기의 신호 — 감시에 닿지 않아 초를 거짓으로 완결시키지 않는다(Task 2 `reported_through_reaches_monitor_after_its_batch`).

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/engine/src/runner.rs` | 세 진입점의 플러셔 종료 순서, 관련 주석 |
| `crates/engine/tests/reported_through.rs`·`connection_count.rs` | 신호 계약(마지막 flush까지), 끊긴 수신자·느린 수신자 |
| `crates/proto/proto/coordinator.proto` | `through_second` 주석 |
| `crates/controller/src/stair_monitor.rs` | 신호 받기, 초 완결 규칙 |
| `crates/controller/src/grpc/coordinator.rs` | 신호를 감시에 넘기기 |
| ADR·도메인 CLAUDE.md·앞 spec 둘 | 바뀐 규칙 |

---

### Task 1: 엔진 — 플러셔를 먼저 멈추고 마지막 값을 꺼낸다 (R3·R8)

**Files:**
- Modify: `crates/engine/src/runner.rs` — `run_scenario`(플러셔 292–, 꺼냄 484, 끝 543–545), `run_scenario_vu_curve`(1623–, 1837, 1899–1901), open-loop 공통 함수(2467–, 2771, 2825–2827), `MetricFlush.reported_through_second` 주석(191–195), 주석 323·505·1860·2490–2491·2766–2769·2792
- Modify: `crates/proto/proto/coordinator.proto:48`
- Test: `crates/engine/tests/reported_through.rs`, `crates/engine/tests/connection_count.rs`

**Interfaces:**
- Produces: 「`reported_through_second: Some(t)`가 실린 flush 뒤의 어떤 flush에도 `t` 이하 초의 창·open-loop 초·새 연결 초가 없다(실행 시계가 뒤로 가지 않을 때)」. Task 2가 이것에 기댄다. 공개 시그니처 변화 없음.

- [x] **Step 1: 테스트를 넣는다**

  `git apply docs/superpowers/specs/2026-12-25-late-reports-tools/engine-tests.patch`

  바뀌는 것: `assert_signal_contract`와 `assert_seconds_sent_once_and_never_after_the_signal`이 마지막 flush도 검사한다. 새 테스트 둘(세 진입점 모두, 1초 run): `run_ends_when_the_receiver_is_gone`(수신자를 버려도 20초 안에 `Ok`), `slow_receiver_keeps_the_signal_contract`(채널 1칸, 한 번 받을 때마다 700 ms 쉼).

- [x] **Step 2: 틈을 넓혀 RED를 확인한다**

  이 틈은 그냥 돌리면 나오지 않는다. `runner.rs`에서 `    let (section_step_stats, section_outcomes) = drain_shared(&section_stats);`(정확히 세 곳, `&flush_sections`인 줄은 아님) 바로 앞에 임시로 `tokio::time::sleep(Duration::from_millis(1200)).await;`를 넣고:

  Run: `cargo nextest run -p handicap-engine --no-fail-fast --test reported_through --test connection_count`
  Expected: 16개 중 8개 FAIL(`connection_count`의 `*_never_after_the_signal` 셋, `reported_through`의 `open_loop_signal_contract`·`vu_curve_signal_contract`·`open_loop_signals_while_only_requests_in_flight`·`vu_curve_signals_while_only_requests_in_flight`·`slow_receiver_keeps_the_signal_contract`). 임시 줄은 Step 4까지 둔다.

- [x] **Step 3: 세 진입점의 종료 순서를 바꾼다**

  세 곳이 같은 모양이다. 플러셔 `tokio::spawn` 앞에서 `let flush_stop = CancellationToken::new();`와 그 clone을 만들고, 플러셔의 `ticker.tick().await;`를 아래로 바꾼다. 멈춤은 이 자리에서만 본다 — 꺼낸 값을 쥔 채 멈추지 않게.

  ```rust
  tokio::select! {
      biased;
      _ = flusher_stop.cancelled() => break,
      _ = ticker.tick() => {}
  }
  ```

  부하 태스크를 모두 join한 뒤, 마지막 `let ( final_windows, … ) = {` 바로 앞에:

  ```rust
  flush_stop.cancel();
  let _ = flusher.await;
  ```

  끝의 `flusher.abort(); let _ = flusher.await;`는 지운다(`drop(out);`은 둔다).

- [x] **Step 4: 넓힌 틈으로 GREEN, 임시 줄 제거 뒤에도 GREEN**

  Step 2의 명령 → 16 passed. 임시 `sleep` 세 줄을 지우고 다시 → 16 passed. `git diff crates/engine/src/runner.rs`에 `from_millis(1200)`이 없는지 눈으로 확인한다.

- [x] **Step 5: 거짓이 된 주석을 고친다**

  - `reported_through_second` 주석: 「예외: … 들 수 있다.」 문장을 지운다. 시계 조건 문장과 「마지막 flush는 늘 `None`」은 둔다.
  - proto 48행: 둘째 문장(「실행 끝의 마지막 묶음에는 …」)을 지운다.
  - `abort`를 이유로 든 주석 다섯 곳: 잠금 안에서 꺼내는 이유를 「창과 같은 시점의 값이 한 flush에 함께 실리게」로 고친다(마지막 flush 세 곳은 이유가 남지 않으므로 주석을 지운다).
  - open-loop 끝의 「Drain remaining windows FIRST …」: 앞 두 문장을 「플러셔를 먼저 끝내고 남은 값을 꺼낸다 — 플러셔가 꺼낸 값은 모두 보낸 뒤다.」로 바꾸고 `dropped` 문장은 둔다.

  Run: `grep -n 'abort되면\|flusher.abort\|Drain remaining windows FIRST' crates/engine/src/runner.rs` → 0건. `grep -n '마지막 묶음에는' crates/proto/proto/coordinator.proto` → 0건.

- [x] **Step 6: 엔진 전체 테스트와 커밋**

  Run: `cargo nextest run -p handicap-engine -p handicap-worker -p handicap-proto` → 모두 통과. 스테이지: 위 네 파일만. 메시지 첫 줄 `fix(engine): 플러셔를 끝낸 뒤 마지막 값을 꺼내 신호 순서를 지킴 (late-reports)`.

### Task 2: 컨트롤러 — 감시가 신호를 듣고, 스케줄 끝만으로 초를 완결시키지 않는다 (R1·R2·R4–R7)

**Files:**
- Modify: `crates/controller/src/stair_monitor.rs` — `MonitorMsg`(37–47), `WorkerState`(181–192), `on_msg`(385–), `finished` 주석(441), `second_complete`(524–537)
- Modify: `crates/controller/src/grpc/coordinator.rs` — `note_reported_through`(1140–1163), `ReportedThrough` 갈래 주석(3290–3295)
- Test: 두 파일의 `mod tests`

**Interfaces:**
- Consumes: Task 1의 신호 보장.
- Produces: `MonitorMsg::ReportedThrough { worker_id: String, second: i64 }`. 시그니처 변화 없음(`note_reported_through` 그대로).

- [x] **Step 1: 테스트를 넣고 뼈대만 더해 RED를 확인한다**

  `git apply docs/superpowers/specs/2026-12-25-late-reports-tools/controller-tests.patch`

  컴파일되게 `MonitorMsg::ReportedThrough { worker_id, second }`(문서 주석: 「이 부하기는 `second`초까지(포함) 다 보냈다 — 기록이 없는 초도 든다.」)와 `on_msg`의 빈 갈래만 더한다.

  | 테스트 | 지키는 것 |
  |---|---|
  | `tail_verdict_does_not_depend_on_report_order` | 40/55 실패는 두 순서 모두 T0+107에 정지, 3/90은 두 순서 모두 정지 없음(R2) |
  | `drained_worker_with_signal_does_not_hold_seconds` | 느린 응답이 +55·+80초여도 +37초에 정지, 보류 0(R2) |
  | `tail_without_signal_waits_for_worker_end` | 신호가 없으면 꼬리 5초를 쥐고 있다가 끝 보고에서 정지, 보류 0(R4) |
  | `signal_does_not_complete_steps_or_registration`(패치에서는 `signal_completes_seconds_but_not_steps_or_registration`, 리뷰에서 이름을 고침) | 신호가 등록·계단 완결로 치이지 않음(R6) |
  | `signal_alone_does_not_make_a_natural_end`·`signal_does_not_complete_a_zero_share_step`(리뷰에서 더함, 패치에 없음) | `reached_end`와 `level_ok`가 신호를 보지 않음(R6) |
  | `finished_worker_does_not_hold_seconds`(고침) | (a)를 신호로 풀리게(R5) |
  | `reported_through_reaches_monitor_after_its_batch` | 지표 → 신호 순서, 구성원 아닌 이름·먼 초는 안 넘김(R1) |

  Run: `cargo nextest run -p handicap-controller --no-fail-fast -E 'test(/stair_monitor::tests/) + test(/reported_through/)'`
  Expected: `signal_completes_…`을 뺀 다섯이 FAIL. `signal_completes_…`은 신호를 무시해도 통과하므로 Step 4에서 따로 되돌려 확인한다.

- [x] **Step 2: 감시를 고친다**

  - `WorkerState.through: Option<i64>`(「부하기가 다 보냈다고 알린 초의 최댓값.」). 갈래는 `workers.entry(worker_id).or_default()`의 `through`를 큰 쪽으로만 바꾼다.
  - `second_complete`의 부하기 조건: `self.ended.contains(w) || st.level.max(st.through).is_some_and(|l| l >= t)`. 문서 주석은 「부하기마다 끝 보고를 했거나, 수위나 신호가 `t` 이상이다. 스케줄 끝에 닿은 부하기도 늦은 응답을 더 보낼 수 있어 그것만으로는 완결이 아니다.」
  - `finished` 주석의 「이후 모든 초·계단 완결」 → 「이후 모든 계단 완결」.

- [x] **Step 3: coordinator를 고친다**

  `note_reported_through`: 구성원의 `through`를 고친 뒤 같은 잠금 안에서 `rw.monitor`가 있으면 `MonitorMsg::ReportedThrough`를 보낸다(값은 받은 `second` 그대로 — 감시가 큰 쪽을 고른다). 함수 문서 주석의 「계단 감시에 닿지 않는다」를 「계단 감시가 있으면 넘긴다. DB·`first_load`에는 닿지 않는다」로, 갈래 주석의 「계단 감시·`last_metric_ts` 무접촉」에서 계단 감시를 뺀다.

  Step 1의 명령 → 모두 통과.

- [x] **Step 4: 되돌려 확인 셋**

  1. `second_complete`의 `self.ended.contains(w)`를 `self.finished(w, st)`로 → `tail_verdict_…`·`tail_without_signal_…`·`finished_worker_…` FAIL.
  2. `second_complete`에서 `.max(st.through)`를 빼기 → `drained_worker_…`·`finished_worker_…` FAIL.
  3. `step_complete_for`의 `level_ok`에 `st.level.max(st.through)`를 쓰고 `evidence`를 보지 않게 → `signal_completes_…` FAIL(기존 `schedule_evidence_blocks_tail_completion`·`zero_share_worker_completes_without_evidence`도 함께).

  매번 원복하고 GREEN을 확인한다. 다른 결과가 나오면 멈춰 보고한다.

- [x] **Step 5: 전체 테스트와 커밋**

  Run: `cargo build -p handicap-worker` 뒤 `cargo nextest run --workspace` → 실패 0(시제품: 5,932 passed, 28 skipped). 스테이지: 두 파일만. 메시지 첫 줄 `fix(controller): 즉시 정지가 끝난 부하기의 늦은 보고까지 기다려 판정 (late-reports)`.

### Task 3: 문서 (spec §3.4)

**Files:** Modify `docs/adr/0059-*.md`, `docs/adr/0069-worker-clock-offset.md`(「2c」 절, 47행 근처), `crates/controller/CLAUDE.md`(266행 근처), `crates/engine/CLAUDE.md:110`, `docs/superpowers/specs/2026-11-18-stage-auto-stop-design.md:130`, `docs/superpowers/specs/2026-12-17-usage-fixes-2c-design.md:94`·`:153`

- [x] **Step 1: 고친다**
  - ADR-0059 끝에 한 줄: 즉시 정지의 초 완결 = 부하기마다 끝 보고 ∨ 수위 ∨ `ReportedThrough`. 스케줄 끝에 닿은 것만으로는 완결이 아니다. 비용: 꼬리의 판정이 가장 늦은 부하기의 보고까지 밀린다. 계단 완결에는 신호를 쓰지 않는다(증거 규칙).
  - ADR-0069 「2c」 끝에 한 줄: 계단 감시도 이 신호를 듣는다(ADR-0059). 엔진은 플러셔를 끝낸 뒤 마지막 값을 꺼내므로 마지막 flush도 신호를 어기지 않는다.
  - controller CLAUDE.md에 한 줄(`(late-reports)`): 감시의 초 완결 규칙과 「스케줄 끝 ≠ 다 보냄」, 재현은 `live.py`. 266행의 「진행 수준을 그 칸으로만 올리고」에는 「(초 완결은 `ReportedThrough`로도 풀리므로 신호도 묶음 맨 뒤)」를 붙인다.
  - engine CLAUDE.md 110행의 「`flusher.abort()` 후 …」를 새 순서(멈춤 신호 → `flusher.await` → 마지막 꺼냄, 멈춤은 틱 대기에서만)로 바꾸고, 순서를 되돌리면 그냥 돌려서는 안 드러나니 꺼냄과 보냄 사이에 1.2초를 넣어 확인하라고 적는다.
  - 앞 spec 세 곳에는 원문을 두고 바로 뒤에 `【정정 2026-12-25 late-reports: … → 2026-12-25-late-reports-design.md】`를 붙인다.
- [x] **Step 2: 확인과 커밋**

  Run: `just doc-budget` → FAIL 없음. 메시지 첫 줄 `docs: 즉시 정지의 초 완결 규칙과 플러셔 종료 순서 (late-reports)`.

### Task 5: 컨트롤러 — 정지 종류가 보고 순서에 따라 갈리지 않는다 (R9)

최종 리뷰 뒤에 더한 task다. Task 4의 Step 5보다 먼저 한다.

**Files:** Modify `crates/controller/src/stair_monitor.rs`, `docs/adr/0059-stair-auto-stop-live-summary.md`, `crates/controller/CLAUDE.md`, `docs/superpowers/specs/2026-11-18-stage-auto-stop-design.md`.

- [x] **Step 1: 테스트를 넣고 RED를 확인한다**

  `git apply docs/superpowers/specs/2026-12-25-late-reports-tools/kind-tests.patch`

  `cargo nextest run -p handicap-controller --lib --no-fail-fast -E 'test(/stair/) + test(/auto_stop/) + test(/reported_through/)'` → 287개 중 정확히 5개 실패: `early_end_does_not_drop_a_step_complete_before_it`, `silent_worker_delays_a_step_verdict_by_a_few_seconds`, `step_waits_for_seconds_until_worker_end`, `stop_kind_does_not_depend_on_batch_size`, `stop_kind_does_not_depend_on_report_order`. (앞의 둘은 새 규칙에서만 생기는 기다림을 재므로 지금 코드에서는 「너무 일찍 판정」으로 실패한다.)

- [x] **Step 2: 고친다**

  `SECOND_BUFFER_MAX` 아래:

  ```rust
  /// 완결된 계단의 판정을 다른 부하기의 보고 때문에 미루는 상한(초) — 가장 앞선 부하기의 수위·신호가
  /// 그 계단의 마지막 측정 초를 이보다 더 넘으면 기다리지 않는다.
  const STEP_WAIT_MAX_S: i64 = 5;
  ```

  `frozen: bool`을 바꾼다(`new`에서는 `None`, `live`·`live_key`의 `frozen`에는 `self.frozen_reached()` — 최종 리뷰에서 바꿈: `self.frozen_from.is_some_and(|f| self.judged >= f)`):

  ```rust
      /// 시간 기준 끝 전에 end-phase를 보고한 워커가 있으면 그때 완결이 아니던 첫 계단 — 그 계단부터
      /// 포화 판정 없음.
      frozen_from: Option<usize>,
  ```

  `on_msg`의 `WorkerEnded`에서 `self.ended.insert` 앞:

  ```rust
                  if !natural && self.frozen_from.is_none() {
                      let n = self.cfg.targets.len();
                      let open = (self.released..n).find(|&i| !self.step_complete(i));
                      self.frozen_from = Some(open.unwrap_or(n));
                  }
  ```

  `step_complete` 아래에 더한다:

  ```rust
      /// 계단 `i`의 마지막 측정 초 — 부하기마다 다르면 가장 늦은 것.
      fn step_last_second(&self, i: usize) -> Option<i64> {
          self.workers
              .keys()
              .filter_map(|w| self.acc.window(w, i))
              .map(|(_, hi)| hi - 1)
              .max()
      }

      /// 완결된 계단 `i`를 지금 판정해도 되나: 즉시 정지가 켜져 있으면 그 계단의 마지막 측정 초까지
      /// 완결돼야 두 정지 중 먼저 성립한 것을 고를 수 있다. 기다림은 `STEP_WAIT_MAX_S`까지다.
      fn seconds_settled(&self, i: usize) -> bool {
          if self.emergency.is_none() || self.stopped {
              return true;
          }
          let Some(last) = self.step_last_second(i) else {
              return true;
          };
          let ahead = self.workers.values().map(|st| st.level.max(st.through));
          self.second_complete(last)
              || ahead
                  .max()
                  .flatten()
                  .is_some_and(|l| l > last + STEP_WAIT_MAX_S)
      }
  ```

  `judge_steps`의 반복 조건:

  ```rust
          while self.released < n
              && self.step_complete(self.released)
              && self.seconds_settled(self.released)
          {
  ```

  `judge_steps`의 `judging`은 `self.frozen_from.is_none_or(|f| i < f) && !self.stopped`.

  `judge_seconds`는 `Option<(i64, StopInfo)>`를 돌려준다. 문서 주석에 「반환 = (정지가 성립한 초, 정지 기록).」을 더하고, 정지 자리는 `stop = Some((hit.last_bad_ts, self.emergency_info(&hit, now_ms)));`.

  `on_msg`의 「같은 처리 순간 …」 주석과 `let stop = emergency.or(saturation);`을 바꾼다:

  ```rust
          let stop = match (emergency, saturation) {
              // 계단이 끝난 뒤의 초에서야 성립한 즉시 정지보다 그 계단의 포화가 먼저다.
              (Some((ts, _)), Some(s))
                  if self
                      .step_last_second(s.decided_step as usize)
                      .is_some_and(|last| ts > last) =>
              {
                  Some(s)
              }
              // 그 밖에 둘 다 성립하면 즉시 정지가 이긴다.
              (Some((_, e)), _) => Some(e),
              (None, s) => s,
          };
  ```

- [x] **Step 3: GREEN과 되돌려 확인 넷**

  Step 1의 명령 → 287개 통과. 하나씩 바꿔 실패를 보고 원복한다(워크트리에서 한 번에 하나).

  | 바꾸는 것 | 실패하는 테스트 |
  |---|---|
  | `seconds_settled`의 `self.second_complete(last)`를 `self.secs.range(..=last).next_back().is_none_or(\|(&t, _)\| self.second_complete(t))`로 | `stop_kind_does_not_depend_on_report_order` 하나 |
  | `STEP_WAIT_MAX_S`를 5000으로 | `silent_worker_delays_a_step_verdict_by_a_few_seconds` 하나 |
  | `judging`의 첫 조건을 `self.frozen_from.is_none()`으로 | `early_end_does_not_drop_a_step_complete_before_it` 하나 |
  | `on_msg`의 `match`를 `emergency.map(\|(_, e)\| e).or(saturation)`으로 | `stop_kind_does_not_depend_on_batch_size` 하나 |

  원복 뒤 다시 287개 통과.

- [x] **Step 3-2: 무작위 비교**

  `git apply docs/superpowers/specs/2026-12-25-late-reports-tools/kind-orders.patch` → `cargo test -p handicap-controller --lib random_orders`(약 50초) → 6개 통과. `git apply -R`로 뺀 뒤 `git diff`에 `random_orders`가 없는지 본다. 이 비교는 커밋하지 않는다.

- [x] **Step 4: 문서**

  - ADR-0059 「덧붙임 (late-reports)」에 한 항목: R9의 규칙 ①–④와 비용(spec §5의 두 줄).
  - `crates/controller/CLAUDE.md`의 late-reports 항목에 「즉시 정지가 켜져 있으면 완결된 계단도 그 마지막 측정 초가 완결된 뒤에 판정한다(지표가 온 초만 보면 응답 없는 초에서 갈린다). 기다림은 앞선 부하기가 5초 넘게 앞설 때까지(`STEP_WAIT_MAX_S`) — 늘리면 한 대가 조용할 때 포화 정지가 그만큼 늦는다. 두 정지 중 하나는 `on_msg`가 정지가 성립한 초로 고른다」.
  - `2026-11-18-stage-auto-stop-design.md`의 「같은 처리 순간 두 정지가 다 성립하면 즉시 정지 기록이 이긴다.」 줄(§4.2) 끝에 【정정 2026-12-25 late-reports: …】로 R9 ④와 spec 경로. §4.4의 「계단 i 완결」 줄 끝에도 같은 모양으로 「완결된 계단을 판정하는 때는 R9 ①–③」.

- [x] **Step 5: 전체 테스트와 커밋**

  Global Constraints의 게이트. 커밋 메시지 `fix(controller): 정지 종류가 보고 순서에 따라 갈리지 않게 함 (late-reports)`.

### Task 4: 라이브 검증과 최종 점검 (orchestrator가 직접)

- [x] **Step 1: 바이너리**

  `cargo build --workspace`. 옛 바이너리와 비교하려면 `git worktree`를 새로 만들지 말고 spec 「실측」의 옛 결과(3번 중 1번, 3번 중 0번)를 쓴다.

- [x] **Step 2: 꼬리에서 멈추는지**

  `lsof -nP -iTCP -sTCP:LISTEN`에 18097·18098·18099·19999가 없는지 보고, 임시 폴더 `T`를 만들어 `python3 docs/superpowers/specs/2026-12-25-late-reports-tools/live.py target/debug $T 0`을 3번, `… 1500`을 3번 돌린다(한 번에 약 65초).

  통과: 여섯 번 모두 `auto_stop`의 `kind`가 `emergency`이고 `suspended_seconds`가 0, `A late`가 100 이상(시제품은 매번 111), `B-A start`가 10초 근처. 한 번이라도 `null`이면 `$T/live.log`와 초별 줄을 보고 원인을 찾는다. 다시 돌려 통과한 것으로 넘기지 않는다.

- [x] **Step 3: 잘못 멈추지 않는지**

  같은 명령 끝에 `ok`를 붙여 지연 `0`과 `1500`으로 한 번씩(늦은 응답도 200) → 두 번 모두 `status completed`, `auto_stop null`(시제품에서 확인함).

- [x] **Step 4: 평소 run**

  `/live-verify` 절차로 closed-loop 5초 run 하나와 고정 도착률 run 하나 → `completed`, 리포트의 요청 수 = 응답기가 센 수(`responder.py`의 `--body-file`과 `/__counts`).

- [x] **Step 4-2: Task 5 뒤 다시**

  Step 2의 지연 `0`과 `1500`을 두 번씩, Step 3을 한 번씩, Step 4를 한 번 더 돌린다. 통과 기준은 같다. `live.py`는 포화 정지를 끄므로 이것은 R1–R8의 회귀 확인이고, R9는 단위 테스트와 무작위 비교로 지킨다.

- [x] **Step 5: 리뷰**

  `handicap-reviewer`(초점: 신호 순서에 기대는 자리 전부, 플러셔 종료가 막힐 수 있는 길, 옛 동작에 기대던 다른 크레이트의 소비자). `/finish-slice` §0의 보안 grep을 직접 돌려 매치하면 `security-reviewer`도. 둘 다 `APPROVED`만 통과.

- [x] **Step 6: 마무리 때 남길 것**(`/finish-slice`)

  roadmap 새 §B에: spec §6의 거짓 「포화」와 재현 숫자(계단 5개 × 21초, `first_fail`, A가 +75초에 바닥남, 꼬리 +103초 → 정지 없음, +104초 → 「계단 4 포화」), 비용, 해소 자리(`step_complete_for`·`WorkerEnded`의 `natural`). 달라지는 동작(spec §5)은 릴리즈 노트 줄로. §B159 (2)에 끝났다고 적는다.
