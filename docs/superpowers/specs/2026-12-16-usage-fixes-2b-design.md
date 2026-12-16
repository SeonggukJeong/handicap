# 사용 중 발견한 문제 조각 2b — 맞춘 시계로 기록 (usage-fixes 2b)

- 상태: **구현·리뷰·라이브 끝**(코드 `ed47369f`..`f9b64f4f`, roadmap §B137 — 부재 중 판단·수치는 §B137 (0)·(1))
- 날짜: 2026-12-16 · 워크트리 `usage-fixes-2b` · 유형: `correctness-bug` + `user-path`
- 앞 조각: 2a(`docs/superpowers/specs/2026-12-16-usage-fixes-2-design.md`, ADR-0069, roadmap §B136) — 부하기 시계 차이를 Ping/Pong 네 시각으로 재서 `run_workers.clock_offset_ms`·`clock_error_ms`에 두고 리포트 「부하기 시계 차이」 상자에 보인다. 이 문서는 그 spec의 「후속 조각 2b」를 대신한다.
- 출처: 사용자 사용 피드백(2026-12-15) 「실행 중 RPS 그래프 오른쪽 끝이 떨어진다」 + 2a spec 결정 ①(시계 맞춤은 **저장되는 모든 초**에 — A안).
- 이 세션의 사용자 결정(2026-12-16):
  - ⑤ 리포트 상자에 부하기마다 **「기록 맞춤」 / 「맞추지 않음」**을 보인다(가안). 이를 위해 `run_workers`에 **열 하나**(`clock_applied_ms`)만 더한다 — 열이 쌓이는 걱정에 대한 실측(스크래치 SQLite 30만 줄: ALTER 0.00초·파일 크기 변화 0, 모든 줄에 값을 채우면 +942,080 B ≈ 줄당 3.1 B, run 하나 읽기 0.06 ms)을 보고 결정. 초마다 줄이 쌓이는 표에는 열을 더하지 않는다.
  - ⑥ 방법 = **컨트롤러가 재서 run 할당에 실어 보낸다**(A). 기각한 길은 아래 「방법」에 한 줄씩.
  - ⑦ 보정은 **run 시작 때 한 번**(가). run 중에 다시 맞추기(나)는 현장에서 긴 run의 어긋남이 보이면 후속. **긴 run에서는 PC 시계가 조금씩 빠르거나 느려 어긋남이 다시 벌어질 수 있다는 것을 기록해 둔다**(사용자 요청 — 아래 「한계」·ADR-0069·roadmap 후보).
- ADR: **ADR-0069를 고쳐 쓴다**(2a spec이 정한 대로) — 「2b」 절을 더하고, 2b가 뒤집는 결정 3번(「표본은 스트림마다 지역으로, 공유 저장소·잠금 없음」)과 Alternatives의 「표본을 컨트롤러 공유 저장소에 모으기」 기각을 고친다. `crates/controller/CLAUDE.md`의 같은 뜻 줄도 함께. 새 ADR 없음.
- 목업: 2a 목업 `docs/superpowers/mockups/2026-12-16-clock-offset.html` 안 A가 바탕. 2b의 상자 변화(셋째 칸 · 「맞춘 뒤 남은 차이」 · 바뀐 안내 글)는 **plan 전에 새 목업**을 만들어 사용자 확인을 받는다(working-rules §4) → `docs/superpowers/mockups/2026-12-16-clock-offset-2b.html`(경우 다섯: 모두 맞춤 · 옛 부하기 섞임(주황) · 맞춘 부하기 없음 · 보정 빗나감 · 360px 극단값). 360px 실측(Playwright, 2026-12-16): 이름 칸 120px 말줄임 + 값 칸 `word-break: keep-all`로 표 폭 308 = 상자 안쪽 폭 308(넘침 0), 「기록」 칸은 모든 줄 한 줄.

## 사용자 스토리 (US)

- **US1**: QA가 시계가 서로 어긋난 여러 PC 부하기(풀)로 run을 돌리며 실행 중 그래프를 보면 — 성공하면 한 부하기의 시계를 +2초 밀어 둔 run에서도 그래프 오른쪽 끝이 떨어지지 않는다. 판정은 2a 대조 실험과 같은 숫자로 한다: 실행 중 그래프 마지막 점 ÷ 앞 10초 평균을 60초 동안 폴링마다 기록해 0.9 미만 폴링 수를 센다. **고치기 전 같은 조건에서는 3번 이상**(하강), 고친 뒤에는 3번 미만이어야 한다. 수치(최소·중앙값·0.9 미만 수)는 결과와 상관없이 사용자에게 보인다.
- **US2**: QA가 그 run의 리포트를 보면 — 성공하면 밀린 부하기의 요청도 다른 부하기와 같은 초에 들어가 있다: 부하기마다 기록된 첫 초·마지막 초가 다른 부하기와 1초 넘게 어긋나지 않고(고치기 전에는 2초), 컨트롤러가 적은 run 시작 시각과 각 부하기의 첫 초 사이 간격이 부하기마다 1초 안에서 같다(고치기 전에는 밀린 부하기만 2초 다름). 그래서 유지 구간·Jennifer 지표처럼 컨트롤러 시각을 쓰는 것과 같은 시각축에 놓인다.
- **US3**: QA가 리포트 「부하기 시계 차이」 상자를 펼치면 — 성공하면 부하기마다 「기록 맞춤」 또는 「맞추지 않음」이 보이고, 0.5초 주황 안내는 **맞춘 뒤에도 남은** 어긋남(할당 뒤 따로 다시 잰 값 기준)이 0.5초 이상일 때만 나온다.
- **US4**: 운영자가 옛 부하기가 섞인 풀이나 컨트롤러가 run마다 띄우는 부하기(이 PC 안)로 run을 돌리면 — 성공하면 그 부하기는 지금과 똑같은 초로 기록되고 「맞추지 않음」으로 보이며, run이 실패하지 않고, `POST /api/runs` 응답부터 `/metrics` 폴링에 처음 건수 > 0이 보이기까지의 벽시계 시간이 고치기 전 같은 run과 1초 넘게 차이 나지 않는다(할당을 기다리게 하지 않는다).

## 방법

- **A. 컨트롤러가 재서 할당에 싣는다 — 채택.** 2a의 측정(같은 값·같은 화면)을 쓰고, 할당 순간 값이 이미 있어 시작이 늦어지지 않는다. 대가: 풀 부하기의 표본을 할당하는 쪽이 읽도록 컨트롤러가 들고 있어야 한다(R4).
- 기각: 부하기가 할당 뒤 스스로 재기(2a와 별개인 측정 방식이 생기고 옛 컨트롤러면 시간 초과까지 시작이 늦음) · 컨트롤러가 받은 초를 정수 초만큼 밀기(2.31초면 0.31초가 남음 — 남는 최대 0.5초가 바로 그래프 끝을 떨어뜨리는 크기).
- 다른 분산 시스템과 견줌(2026-12-16 조사): ① OS 시계를 NTP로 맞춰 두고 믿기(IBM 성능 시험 도구 안내, JMeter는 교육 자료에서만 확인) ② 받는 쪽 도착 시각으로 묶기(Locust — 부하기 3초 보고) ③ 차이를 재서 고치기(NTP 원리, DiPerF) ④ 사건 앞뒤로 나중에 고치고 보정량을 표시(Jaeger). A는 ③을 기록 순간에 하는 것이고, NTP 데몬과 다른 점은 **run 중 계속 고치기가 없다는 것 하나**(결정 ⑦의 「나」). ①은 회사 PC가 맞춰져 있다는 보장이 없어 그것만으로는 안 되지만 첫 권장이라 안내 문서에 한 줄 넣는다(R8).

## 지금 동작 (코드로 확인)

- **엔진의 기록 시각은 PC 벽시계를 읽는 세 함수**와 그 호출 자리다:
  - ① 초 `current_second()`(`aggregator.rs:591`) — 창 기록 `aggregator.rs:328`·`:343`, 플러셔 `runner.rs:239`·`:1412`·`:2106`, 활성 VU 표본 `:1566`, 도착률 스케줄 끝 `:2355`, 도착률 계수 `open_loop_counters.rs:58`(같은 파일 `:116`은 테스트 도우미).
  - ② 시작 시각 `epoch_millis()`(`runner.rs:2641`) — 호출 `:192`·`:2030`, `MetricFlush.open_loop_started_at_ms`로 나간다.
  - ③ 준비 스텝이 끝난 시각 `chrono::Utc::now().timestamp_millis()`(`section.rs:408`, `run_section` — `runner.rs`에서만 부른다) — `last_done_ms`로 나가 컨트롤러 `coordinator.rs:2550`이 `plausible_start`로 거른다.
  - 요청 내용 속 시각(`reqgen.rs:131`·`genvars.rs` — 날짜 변수)은 서버로 보내는 값이다.
- **부하기 상태의 초**(`worker/src/health/mod.rs`): `unix_now()`(`:216`, ns 정밀도 `Duration`)로 시작 초(`:230`)·초 경계까지 기다림(`:243` `subsec_nanos`)·줄의 초(`:252`)를 정한다. 상태 측정은 할당·데이터셋 읽기 뒤 엔진 시작 전에 띄운다(`worker/src/lib.rs:256`).
- **엔진 계획 `RunPlan`**(`runner.rs:59`, `#[derive(Debug, Clone)]`)에 `Default`가 없고 직접 쓴 리터럴이 54곳(`let RunPlan {` 구조 분해·정의·`-> RunPlan {` 반환형 줄 제외 — plan 리뷰에서 76은 반환형 22줄을 센 값으로 드러남)이다. 부하기는 `to_run_plan`(`worker/src/lib.rs:735`)에서 만든다. 데스크톱 crate는 `RunPlan`·`health::start`를 만들지 않는다.
- **컨트롤러는 엔진 기록 경로를 쓰지 않는다** — 편집기 test-run·모니터 점검은 `trace_scenario` 계열(`Aggregator`·`RunPlan`·`run_section` 없음).
- **시험용 시계 밀기** `HANDICAP_DEBUG_CLOCK_SKEW_MS`는 `worker-core/src/clock.rs`가 프로세스당 한 번 읽어(`skew_ms()`, 0이 아니면 경고 한 번) **Pong 시각에만** `saturating_add`로 더한다(2a R7).
- **할당**: 풀은 `assign_pool_workers`(`coordinator.rs:474`)가 부하기마다 `register` → `note_run_member`(행 INSERT OR IGNORE) → `assignment_for`(`:1233`) → 송신. 부르는 곳은 `api/runs.rs:1062`·`:1152`(둘 다 `state.settings`가 있음)와 `coordinator.rs` 테스트들. run마다 띄운 부하기는 run id를 실은 `Register` 갈래에서 `assignment_for`로 보낸다 — 같은 부하기가 다시 등록하면 같은 몫을 다시 보낸다(`RegisterOutcome::Resend`, `:286`). 풀 할당 쪽의 `Resend`는 실패로 처리한다(`:495`).
- **2a의 표본은 스트림 처리기 지역 상태**(`StreamClock`, `coordinator/clock.rs:162` — 고리 8개 `RING`, 「최근 10분」 `FRESH_MS`). run을 안 순간 `note_run`(`clock.rs:102`)이 최근 10분 표본의 최선을 2a 열에 쓰고, 사슬(`nonce 1..=5`)은 **스트림에서 한 번, run을 안 순간에만** 시작한다(`start_chain`). 풀 유휴 등록은 `pool_register_idle_with`(`coordinator.rs:2125`) 뒤 수락 Ping(`nonce 0`) 하나를 보낸다. 처리기는 등록 세대를 `pool_gen`으로 안다. 풀 부하기는 run마다 다시 연결·등록한다(새 스트림 — 새 등록 세대).
- **심장박동 간격**은 실행 시 바꿀 수 있는 설정 `settings.pool_heartbeat_interval_seconds()`(1–3600초, 기본 10초)이고 `CoordinatorState`에는 설정이 없다(읽는 곳 `main.rs:313`·`in_process.rs:416`·`api/pool.rs:95` 등).
- proto: `RunAssignment` 마지막 칸 11(`wants_health`), `Register` 마지막 칸 8(`reports_health`). 2a spec은 2c 몫으로 `Register.reports_through = 9`를 적어 두었다(아직 없음 — 2b가 10으로 고쳐 적음).
- 저장: migration 0034(Rust-guarded, `store/mod.rs:377`)가 `run_workers.clock_offset_ms`·`clock_error_ms`를 더했다. 리포트 JSON `WorkerHealthWorker`(`crates/controller/src/worker_health.rs:152`)가 두 키를 늘 낸다, UI `WorkerHealthWorkerSchema`는 `.strict()`(`ui/src/api/schemas.ts:1025-1026`).
- 화면: `ui/src/components/workerHealth/clockView.ts`(`clockBoxView` — 줄·요약·`warn`, `CLOCK_WARN_MS = 500`)와 `ClockOffsetBox.tsx`.

## 부하기 초를 컨트롤러·브라우저 시각과 견주는 곳 (2a 넘길 지적 「영향받는 소비자 열거」)

2b 뒤 맞춘 부하기의 초는 컨트롤러 시각 기준이 된다. 각 소비자의 영향:

| 소비자 | 지금 | 2b 뒤 |
|---|---|---|
| 유지 구간 `steady.rs`(`worker_spans` + 부하기 시작 시각 + 컨트롤러 `ended_at_ms`) | 컨트롤러 끝 시각과 부하기 초를 섞어 쓴다 — 시계가 밀린 부하기면 공통 구간이 그만큼 어긋남 | 같은 시각축 → 나아짐. 준비 구간 끝(`last_done_ms`)·부하기 상태 초도 같은 run 시계라 서로 맞다(R2·R3이 같은 시계를 쓰기 때문) |
| 계단 자동 정지 감시 `stair_monitor.rs:647`(시작 시각 `plausible_start`)·`:665`(초 `plausible_second`) | 부하기 시작 시각·초를 컨트롤러 `now`와 견줌 | 나아짐. 타당성 창(±1일 · −30일..+1일)은 보정 상한(±1일, R2)보다 좁지 않아 거름 결과 불변 |
| 지표 받기의 타당성 — 함수 `coordinator.rs:2476`·`:2481`, 부르는 곳 `:2707`·`:2747`·`:2550`, 부하기 상태 `coordinator/worker_health.rs:158` | 같은 창으로 거름 | 위와 같음 — 불변(하루 넘는 차이는 재지 않아 보정도 없다; 바뀔 수 있는 것은 ±1일 경계에서 거절이 받아들임으로 바뀌는 것뿐) |
| Jennifer 지표(컨트롤러 시계로 모음) | 부하기 초와 컨트롤러 시각 사이에 그 PC의 차이만큼 어긋남 | 나아짐 |
| Jennifer 「지연 추정」 옆 안내 「부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다」(`api/jennifer.rs:289` `clock_note = !snapshot.workers_local` → `JenniferReportSection.tsx:265`) | 이 PC 안 부하기가 아니면(풀·K8s) 늘 켜짐 | 모든 부하기를 맞춘 run에서는 틀린 말이 된다 → **R6b로 고친다** |
| 실행 중 멈춤 감지 `ui/src/api/runStall.ts:42-54`(최대 초 vs 브라우저 시각) | 부하기 시계 vs 브라우저 시계 | 컨트롤러 시계 vs 브라우저 시계 — 브라우저가 컨트롤러 PC에 있으면 나아지고, 다른 PC면 그 PC 차이(지금도 있는 오차)만 남음 |
| 시나리오 목록 `last_metric_ts`(`store/metrics.rs:652`) | 최대 초 표시 | 컨트롤러 시각 기준 — 나아짐 |

## 요구사항

- **R1 와이어(proto)**
  - `RunAssignment`에 `optional int64 clock_offset_ms = 12;` — 있으면 부하기가 run 시계를 그 값으로 맞춘다(뜻은 2a와 같은 「부하기 − 컨트롤러」 ms), 없으면 지금처럼 PC 시계.
  - `Register`에 `bool applies_clock_offset = 9;` — 부하기가 「할당의 시계 값을 쓸 줄 안다」. 새 `worker-core`는 늘 `true`(`client.rs:191-192`의 `records_body`·`reports_health` 옆). 옛 부하기 = `false`.
  - 2c의 `Register.reports_through`는 **10**으로 민다 — 2a spec 「후속 조각 2c」 줄을 이 spec 커밋에서 고친다.
  - 직접 쓴 prost 리터럴(`RunAssignment {`·`pb::Register {`)은 모두 새 칸을 적는다(prost exhaustive — `crates/controller/CLAUDE.md`). 자리는 plan이 `grep -rn 'RunAssignment {' crates`·`grep -rn 'Register {' crates/controller crates/worker-core crates/worker`로 확정.
- **R2 엔진 run 시계**(`crates/engine`)
  - 새 값 형 `RunClock`(Copy, Debug): `Wall { skew_ms }` | `Aligned { base: Duration(유닉스 기점부터, ns 정밀도), origin: Instant }`. 안쪽은 ns 정밀도 `Duration`으로 두고 `now()`·`now_ms()`·`now_s()`를 낸다(부하기 상태의 초 경계 기다림이 ns 정밀도를 그대로 쓰게).
  - 만들기 `RunClock::new(skew_ms, offset_ms: Option<i64>)`:
    - `None` → `Wall { skew_ms }`: `now() = PC 벽시계 + skew_ms`.
    - `Some(o)` → 만드는 순간 `base = PC 벽시계 + skew_ms − o`, `origin = Instant::now()`. 그 뒤 `now() = base + origin.elapsed()` — run 중 PC 시각이 바뀌어도 초가 튀지 않는다.
    - `|o| > 86,400,000`(2a 버림 경계와 같음) 또는 기준이 유닉스 기점 앞이 되는 경우 → `Wall { skew_ms }` + 경고 한 번(와이어 i64는 아무 값이나 올 수 있다).
    - 밀기·차이의 더하기·빼기는 `pong_stamp`처럼 포화(넘쳐도 패닉 없음), 1970 이전이면 0(지금 `current_second()`·`epoch_millis()`의 `unwrap_or(0)`과 같음).
  - **`Wall { skew_ms: 0 }`은 낸 값이 지금과 같다**(1970 이후 범위): `now_s()` = `current_second()`, `now_ms()` = `epoch_millis()`이고, 준비 구간 `section.rs:408`의 `chrono` 값과도 같다(1970 이후에서 `timestamp_millis()` = 기점부터 ms). 시간 소스를 주입한 순수 함수로 동등성 테스트(working-rules §10).
  - `RunPlan`에 `clock: RunClock`, 기본값 `Wall { skew_ms: 0 }`(`impl Default for RunClock`). 리터럴 54곳은 이 칸을 기계적으로 더한다(엔진 동작 불변).
  - 「지금 동작」 ①②③의 호출 자리 모두 `plan.clock`을 쓴다 — `Aggregator`·`OpenLoopCounters`·준비 구간 통계가 시계를 들고, 자유 함수 `current_second()`·`epoch_millis()`는 엔진 기록 경로에서 쓰지 않는다(테스트 도우미는 남아도 됨). 요청 내용 속 시각은 바꾸지 않는다.
- **R3 부하기**(`crates/worker`, `crates/worker-core`)
  - `worker-core`의 `skew_ms()`를 공개해 run 시계에도 쓴다. **시험용 시계 밀기의 뜻이 「Pong 시각」에서 「이 부하기 PC의 벽시계 전체」로 넓어진다**(엔진 기록·부하기 상태 포함 — 시계가 밀린 PC를 흉내). 0이면 지금과 같다. 경고 문구를 「시험용 시계 밀기 N ms가 켜져 있음 — 이 부하기의 시각이 실제와 다름」으로 바꾼다.
  - 할당을 받으면 `RunClock::new(skew_ms(), assignment.clock_offset_ms)`를 **한 번** 만들어 `RunPlan.clock`과 부하기 상태 측정(`health::start`)에 같이 넘긴다. 부하기 상태의 시작 초·초 경계 기다림·줄의 초 모두 이 시계로(`unix_now()` 대신).
  - **Pong 시각은 바꾸지 않는다** — 늘 PC 벽시계 + 밀기(ADR-0069 1번: 맞춘 시계로 찍으면 차이가 0으로 읽혀 다음 측정이 틀어진다).
  - `clock_offset_ms`가 있으면 `info!` 한 줄(값과 「기록 시계를 컨트롤러에 맞춤」).
- **R4 컨트롤러 — 풀 표본을 할당이 읽게**
  - **유휴 사슬**: 풀 유휴 등록의 수락 Ping 직후 사슬을 시작한다. 사슬은 **스트림당 둘** — 유휴 사슬 `nonce 1..=5`(수락 때), run 사슬 `nonce 6..=10`(run을 안 때, 2a의 사슬). 번호 범위를 나눠 늦게 온 유휴 Pong이 run 사슬을 움직이지 않는다; run 사슬을 시작하면 유휴 사슬의 기다림은 버린다. 스트림당 사슬 Ping 최대 10개(섞여도 넘지 않음을 테스트). 사슬의 다른 규칙(앞 Pong을 받으면 다음, 옛 Pong이면 끊음, `try_send` 실패면 끝)은 그대로. run마다 띄운 부하기는 유휴 상태가 없어 run 사슬만.
  - **공유 표본**: `PoolEntry`에 `clock_samples`(2a와 같은 고리 8개, `ClockSample`)와 `applies_clock_offset`(Register에서). 풀 스트림 처리기는 받아들인 표본마다 `pool` 잠금을 잠깐 쥐고 **자기 등록 세대(`pool_gen`)와 같은 항목에만** 넣는다(다르면 버림). `pool_register_idle_with`(새 세대)는 고리를 비운다 — 다시 연결한 부하기(같은 `--worker-id`가 다른 PC로 옮겨 왔을 수도 있다)의 옛 표본을 쓰지 않는다. `runs` 잠금은 쥐지 않는다.
  - **할당**: `assign_pool_workers`에 인자 `clock_max_age_ms`를 더한다 — 부르는 두 곳(`api/runs.rs:1062`·`:1152`)이 `max(600,000, 2 × settings.pool_heartbeat_interval_seconds() × 1000)`로 계산해 넘긴다(설정은 실행 중 바뀔 수 있어 할당마다 읽는다; 테스트는 상수). 부하기마다 `note_run_member` **전에** `pool` 잠금만 쥐고 값을 고른다 — `applies_clock_offset`이 참이고, 고리에서 나이 `clock_max_age_ms` 안의 최선(rtt 가장 작음, 같으면 나중)이 있으면 그 `offset_ms`, 없으면 비움(보정 없음).
  - **오차가 커도 쓴다**: 참 차이를 `O`, 고른 값을 `a`, 그 오차를 `e`(`|O − a| ≤ e`)라 하면 보정한 뒤 남는 어긋남은 최악이 `e`, 보정하지 않으면 최악이 `|a| + e`라 **최악 경우는 보정 쪽이 늘 같거나 작다**. 다만 `O ≈ 0`이고 `e`가 큰 드문 경우에는 보정이 새 어긋남을 만들 수 있다 — 그 오차가 지나가는 것(한때 지연이 튄 표본)이면 아래 「할당 뒤 다시 재기」가 독립 값으로 드러내고 0.5초 안내(R6)가 잡는다(늘 한쪽으로 치우친 길의 오차는 못 드러낸다 — 「한계」). 유휴 사슬은 부하가 없을 때 LAN에서 재므로 큰 오차는 드물다. 재지 못한 값만 「없음」.
  - **기록**: 고른 값을 `note_run_member`에 넘겨 **행을 만들 때 같이 넣는다**(`INSERT OR IGNORE`의 열에 `clock_applied_ms` — 따로 UPDATE를 하지 않아 부하기마다 DB 왕복이 늘지 않음). 송신이 실패하면 run이 실패하므로 그 행의 값은 그대로 둔다.
  - **할당 뒤 다시 재기(남은 어긋남을 독립 값으로)**: `applies_clock_offset`이 참인 풀 스트림은 2a 열(`clock_offset_ms`·`clock_error_ms`)에 **run을 안 뒤에 받은 표본만** 쓴다 — `note_run`이 그 전 표본으로 쓰지 않고, run 사슬(6..=10)과 그 뒤 심장박동 표본만 「나아질 때만 쓴다」 규칙으로 쓴다. 그래서 보정한 부하기의 2a 열 = 보정에 쓴 표본과 겹치지 않는 측정이고, 열의 뜻은 「run을 안 뒤부터 스트림이 닫힐 때까지 잰 것 중 가장 정확한 값」으로 좁아진다(옛 부하기·run마다 띄운 부하기는 2a 뜻 그대로 — run마다 띄운 부하기는 원래 run 전에 표본이 없다).
  - **run마다 띄운 부하기**(run id를 실은 `Register` 갈래 — `Resend` 포함)는 칸을 늘 비운다(컨트롤러와 같은 PC의 subprocess이거나 아직 도입 전인 K8s — 보정 없음). `clock_applied_ms` NULL.
  - **의도적으로 바뀌는 2a 테스트**(리뷰 2회차까지 찾은 것 — 이 목록이 전부라고 보지 않는다): `crates/controller/tests/clock_offset_stream_test.rs`의 `:137`(「run 전 사슬 Ping 없음」)·`:195`·`:324`(첫 run 사슬 Ping `nonce 1` → 이제 6)·`:347`(`vec![1, 2, 3, 4, 5]`)·`idle_pool_stream_with_pongs_starts_no_chain`(`:367-382` — 불변식이 뒤집힘)·`old_pong_leaves_null_and_stops_chain`(`:319` 부근 — 옛 풀 부하기는 이제 사슬마다 하나씩 둘), `coordinator/clock.rs`의 사슬이 1에서 시작한다고 두는 단위 테스트(`:417`·`:428-466`)와 `start_chain_only_once`(`:471`). **plan은 목록을 이 명령으로 다시 뽑아 확정한다**: `grep -n 'nonce\|chain' crates/controller/tests/clock_offset_stream_test.rs`, `grep -n 'start_chain\|nonce\|fn ' crates/controller/src/grpc/coordinator/clock.rs`, `grep -rln 'Ping\|Pong' crates/controller/tests`. 각 테스트를 새 규칙으로 고쳐 쓰고 커밋 메시지에 「의도적 변경」으로 적는다 — 목록 밖에서 깨진 테스트는 고치기 전에 멈추고 원인을 본다.
- **R5 저장·리포트 JSON**
  - migration **0035**(`/new-migration`, Rust-guarded ALTER 멱등): `run_workers.clock_applied_ms INTEGER`(NULL = 맞추지 않음). 읽는 `run_workers()` SELECT(`store/worker_health.rs:231` 부근)와 `RunWorkerRow`에 더한다.
  - `WorkerHealthWorker`에 `clock_applied_ms: Option<i64>`, 값이 없어도 키는 `null`로 늘 낸다. UI `WorkerHealthWorkerSchema`(`.strict()`)에 같은 커밋에서 `.nullable()`로 더하고 엄격 fixture 전부 갱신.
- **R6 화면**(`clockView.ts`·`ClockOffsetBox.tsx` — 모양은 새 목업이 정한다)
  - **셋째 칸 「기록」은 늘 보인다**: `clock_applied_ms`가 있으면 「기록 맞춤」, 없으면 「맞추지 않음」(옛 run도 「맞추지 않음」 — 사실이다).
  - **값 칸**(둘째)은 2a처럼 **잰 PC 시계 차이**(`clock_offset_ms ± clock_error_ms`). 잰 값이 없고 보정한 값만 있는 부하기(run이 run 사슬 첫 Pong 전에 끝남 등)는 보정에 쓴 값을 ± 없이 보이고 「기록 맞춤」.
  - **남은 어긋남**(부하기마다): 맞춘 부하기 = `clock_offset_ms − clock_applied_ms`(R4 「할당 뒤 다시 재기」로 두 값은 다른 표본에서 온다; 잰 값이 없으면 모름), 맞추지 않은 부하기 = `clock_offset_ms`(없으면 모름). 모름인 부하기는 2a의 「잴 수 없는 부하기 N대는 빠짐」 셈에 들어간다.
  - **0.5초 주황(덧말 색·안내 줄)**: 남은 어긋남이 있는 부하기 2대 이상일 때 그 최대 − 최소 ≥ 500 ms.
  - **맞춘 부하기가 하나도 없으면** 남은 어긋남 = 잰 값이라 **요약 덧말·주황 판단·안내 글이 2a와 같다**(바뀌는 것은 셋째 칸뿐). 2a RTL 가운데 표의 칸·줄 글을 단언하는 것은 셋째 칸 때문에 의도적으로 바뀐다 — plan이 `grep -rn` 으로 확정해 적는다; 요약·주황·안내를 단언하는 것은 그대로 통과해야 한다.
  - **맞춘 부하기가 하나라도 있으면**: 요약 덧말 끝에 「 · 맞춘 뒤 남은 차이 X」(X = 남은 어긋남 최대 − 최소, 2a `clockSpreadText` 서식, ± 없음; 값 있는 부하기 2대 미만이면 붙이지 않음), 주황 안내 문구는 「맞춘 뒤에도 부하기끼리 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다.」, 뜻 안내 글에 「기록 맞춤」(부하기가 이 차이를 빼서 초를 기록함)·「맞춘 뒤 남은 차이」(할당 뒤 다시 잰 값과의 차이 — 추정값)의 뜻과 **긴 run의 한계**(다시 잰 값은 대개 run 초반 값이라 긴 run 끝 무렵 벌어진 차이는 보이지 않을 수 있다)를 더한다. 글은 목업에서 확정.
  - 360px 폭: 셋째 칸이 더해져도 상자 안 가로 넘침 0(2a의 `sm` 미만 규칙에 맞춰 목업에서 정함).
- **R6b Jennifer 시계 안내**(`crates/controller/src/api/jennifer.rs`): `clock_note`를 「`!workers_local` **이고** 이 run의 `run_workers` 가운데 `clock_applied_ms`가 NULL인 줄이 하나라도 있음(줄이 없으면 있다고 봄)」으로 바꾼다 — 모든 부하기를 맞춘 run에서만 안내가 사라진다. 와이어(`clock_note: bool`)와 UI는 그대로. 한 부하기라도 맞추지 않았으면 그 부하기의 차이가 섞이므로 안내를 남긴다. 단위 테스트: 모두 맞춤 → false, 하나 NULL → true, 줄 없음 → true, `workers_local` → false(지금과 같음).
- **R7 측정 방법부터 확인**: 구현 첫 task는 R2의 `RunClock`(`Wall { skew_ms }`만)과 R3의 「밀기를 엔진·부하기 상태에도」만 넣는다(와이어·보정 없음). 그 상태로 풀 부하기 3대(1대 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`) run에서 US1 숫자를 잰다. 시계를 밀면 그 부하기의 초가 실제로 2초 앞서므로 하강은 **만들어진** 것이다 — 이 단계는 현장 가설을 증명하지 않고(그것은 2a가 들어간 버전의 현장 수치 몫), **US1의 측정 방법이 하강을 잡아내는지** 확인한다. 0.9 미만 폴링이 3번 미만이면(측정 방법이 하강을 못 봄) 멈추고 사용자에게 보고한다 — 그 측정으로는 고친 뒤 숫자도 뜻이 없다.
- **R8 문서**: `docs/dev/lan-workers.md` 「준비 사항」에 「부하기 PC의 시간 동기화(Windows 「시간 자동 설정」 등)를 켜 두면 좋다 — Handicap이 run 시작 때 차이를 맞추지만, 긴 run에서는 PC 시계가 조금씩 벌어질 수 있다」 한 줄 + 시험용 시계 밀기의 넓어진 뜻(구현 때 `grep -rn HANDICAP_DEBUG_CLOCK_SKEW_MS docs crates`로 찾아 모두).

## 호환

- 옛 부하기 + 새 컨트롤러: `applies_clock_offset = false` → 칸을 보내지 않고 `clock_applied_ms` NULL → 지금과 같은 초, 「맞추지 않음」, 2a 열 뜻도 2a 그대로. 사슬은 사슬마다 첫 Pong에서 끊기므로(2a 규칙) 옛 풀 부하기는 스트림당 사슬 Ping 둘(유휴 1·run 6)을 받는다(2a는 하나) — 옛 부하기는 Pong으로 답할 뿐이라 해가 없다.
- 새 부하기 + 옛 컨트롤러: 칸이 없다 → `Wall` → 지금과 같은 초. 옛 컨트롤러는 `Register` 9번 칸을 모른다(무시). 유휴 사슬도 없다(옛 컨트롤러).
- 옛 run: `clock_applied_ms` 열 NULL → 셋째 칸 「맞추지 않음」, 요약·주황·안내는 2a와 같다.
- **릴리즈 노트 한 줄**: 새 버전 풀 run은 부하기의 초가 컨트롤러 시각 기준이 된다 — 시계가 어긋난 PC에서 돈 옛 run과 같은 시나리오를 비교하면 초 위치가 그 차이만큼 다를 수 있다(값·합계는 그대로). 시험용 시계 밀기 환경 변수는 이제 기록 시각도 민다.

## 한계 (기록 — 사용자 요청)

- **긴 run에서 다시 벌어지는 어긋남**: 보정은 할당 때 한 번이다. PC 시계는 컨트롤러보다 조금씩 빠르거나 느려서 run이 길면 어긋남이 다시 벌어진다. 흔한 PC 시계 오차가 하루 1–2초라고 알려져 있어(이 PC에서 잰 값 아님) 1시간 run은 0.1초 미만, 6시간 run은 0.5초 가까이 될 수 있다. 리포트의 「맞춘 뒤 남은 차이」는 할당 뒤 다시 잰 값 가운데 가장 정확한 것(대개 run 초반의 run 사슬) 기준이라 이 벌어짐을 보여 주지 못한다. 해소 후보 = run 중 다시 맞추기(결정 ⑦ 「나」 — roadmap 후보로 남긴다).
- **다시 재기가 못 보는 어긋남**: 보정에 쓴 값과 할당 뒤 다시 잰 값은 같은 네트워크 길로 잰다. 오가는 지연이 늘 한쪽으로 치우친 길이면 두 값이 똑같이 치우쳐 「맞춘 뒤 남은 차이」는 0 가까이 읽히지만 실제 어긋남은 그 치우침(최대 오차 `e`)만큼 남는다. 다시 재기가 드러내는 것은 한때 지연이 튄 표본처럼 **지나가는 오차**다. LAN에서는 `e`가 수 ms라 0.5초 판단에는 영향이 없다.
- **「맞춘 뒤 남은 차이」는 추정값**: 다시 잰 값의 오차와 보정에 쓴 값의 오차(저장하지 않음 — 결정 ⑤)를 함께 지닌다. 화면은 ± 없이 보이고, 뜻 안내 글에 추정값임을 적는다.
- **run 중 PC가 잠들면**: run 시계는 시작 뒤 경과 시간(`Instant`)으로 간다. OS에 따라 잠든 시간이 경과 시간에 들어가지 않을 수 있다(확인 안 함). 엔진의 run 길이도 같은 경과 시간으로 재므로 지금도 잠든 PC의 run은 정상이 아니다 — 범위 밖.
- 풀 부하기가 다시 연결한 직후 바로 run을 받으면 유휴 사슬이 끝나기 전일 수 있다 — 그때 있는 표본(없으면 보정 없음)을 쓴다. 할당을 늦추지 않는다(US4).

## 비목표

- run 중 다시 맞추기(결정 ⑦ 「나」).
- run마다 띄운 부하기(이 PC 안 subprocess·K8s)의 보정 — 같은 PC는 차이가 늘 0, K8s는 도입 전.
- 요청 내용 속 시각(날짜 변수 등) — 서버로 보내는 값이라 PC 시계 그대로.
- 보고 완료 경계·3초 기다림·옅은 구간(2c).
- 인쇄 보고서·CSV/XLSX·비교 화면의 시계 차이·「기록 맞춤」(2a 비목표 그대로) · 터미널 모니터.

## 검증

- **단위(엔진)**: `RunClock` — `Wall{0}`의 `now_s`/`now_ms`가 옛 `current_second()`/`epoch_millis()`와 같음(시간 소스 주입, 1970 이전 0 포함), `Aligned`의 기준 계산(+·− 차이, 밀기와 함께), 경과 시간만큼 감, 주입한 벽시계를 바꿔도 안 튐, `|o| > 하루`·기점 앞·넘침 → `Wall`. 엔진 통합 테스트: `Aligned` 차이 +2000(부하기가 2초 앞섬)으로 run하면 창의 초·`open_loop_started_at_ms`·준비 구간 `last_done_ms`가 벽시계보다 2초 뒤(±1초).
- **단위(부하기)**: 부하기 상태의 시작 초·줄의 초가 주입한 run 시계를 따름.
- **단위(컨트롤러)**: 유휴 사슬(수락 뒤 1..=5, run을 안 때 6..=10, 늦은 유휴 Pong이 run 사슬을 움직이지 않음, 합계 최대 10개, 심장박동 Pong 섞임), 공유 표본의 세대 거름·새 등록이 고리를 비움, 나이 상한(간격 10초 → 10분, 간격 900초 → 30분), `applies_clock_offset = false`면 칸 없음·NULL·2a 열은 2a 규칙, 표본 없음이면 칸 없음, run마다 띄운 부하기(`Resend` 포함) 칸 없음, `note_run_member`가 `clock_applied_ms`를 넣음, 보정한 스트림의 2a 열은 run을 안 뒤 표본으로만 써짐(그 전 표본이 rtt가 더 작아도).
- **통합(컨트롤러 + 실제 부하기 바이너리)**: 풀 부하기 둘(하나 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`) run → `clock_applied_ms`가 `2000 ± err`·다른 하나 `0 ± err`, 두 부하기의 창 초 범위(최소·최대)가 1초 안에서 같음, 2a 열도 채워짐. 이 PC 안 부하기 run → `clock_applied_ms` NULL·창 초는 벽시계.
- **RTL**: 셋째 칸 두 모양, 값 칸(잰 값 / 보정 값만), 남은 어긋남 경계 499 → 회색·안내 없음 / 500 → 주황·안내(클래스로 단언), 맞춘 부하기 없으면 요약·주황·안내가 2a와 같음(같은 fixture로 2a 출력과 대조), 「맞춘 뒤 남은 차이」는 값 있는 부하기 2대 이상일 때만, 모름 부하기가 「빠짐」 셈에 들어감, strict 스키마가 새 키를 받음.
- **되돌려 확인**: `Wall{0}` 동등성, 세대 거름, 나이 상한, `applies_clock_offset` 거름, 「보정한 스트림은 run 뒤 표본만」, 남은 어긋남 경계 테스트는 고의 회귀 → RED → 원복 → GREEN.
- **회귀**: `just verify-measurement` 전체 판(엔진 기록 시계가 바뀜 — 2a 머지 뒤와 같은 줄 수·결과여야 함; 어긋나면 사실대로 보고하고 허용 폭은 넓히지 않음), `/perf-ab`(요청마다 시계 읽는 방식이 바뀜 — master 대비 요청당 CPU), 계단 자동 정지 감시가 맞춘 시작 시각을 받는 테스트(`stair_monitor.rs:647` 경로), 데스크톱 `cargo build`(별도 workspace — `worker-core` 변경).
- **라이브(필수 — 와이어·엔진·run 경로)**: 풀 모드 컨트롤러 + 부하기 3대(1대 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`), 응답기 고정 지연.
  - US1: R7의 고치기 전 숫자(첫 task 뒤)와 고친 뒤 숫자를 같은 조건으로 — 둘 다 사용자에게 보인다.
  - US2: 같은 run의 DB에서 부하기별 창 초 최소·최대, run 시작 시각(`runs.started_at`)과 각 부하기 첫 초의 간격 — 고치기 전 run과 나란히.
  - US3: 리포트 상자 — 「기록 맞춤」 셋, 「맞춘 뒤 남은 차이」 수치, 주황 없음; 목업과 대조. Jennifer 연결이 없어 `clock_note`는 화면으로 못 보면 API 응답(`GET /api/runs/{id}/jennifer`)의 값으로 확인하고 그렇다고 적는다.
  - US4: 옛 master 부하기 바이너리를 풀에 붙여 「맞추지 않음」·run 정상, 일반 모드(subprocess) run 「맞추지 않음」·run 정상. 두 경우 모두 `POST /api/runs` 응답 → `/metrics` 폴링에 처음 건수 > 0이 보일 때까지의 벽시계 시간을 고치기 전 같은 run과 견줘 1초 안.
  - 극단값: 9대 × 255자 호스트 이름 · `±86,400,000` 잰 값 + 보정 값 조합 · 360px에서 셋째 칸 포함 상자 넘침 0(rect 실측), 접힘·펼침 둘 다(DB를 고쳐 만든 줄은 그렇다고 적는다).

## 사실 주장 원장 (디스패치 전 재실행)

- 엔진·부하기 시각 함수와 호출 자리: `grep -rn -E 'SystemTime|Utc::now|current_second\(\)|epoch_millis\(\)|unix_now\(\)' crates/engine/src crates/worker/src crates/worker-core/src`(2026-12-16 — 위 「지금 동작」의 줄들 + 테스트 이름 + `genvars.rs`·`reqgen.rs`의 요청 내용 시각; `open_loop_counters.rs:116`은 `#[cfg(test)]` 안).
- `run_section`은 runner에서만: `grep -rn 'run_section(' crates/engine/src`.
- 컨트롤러는 엔진 기록 경로를 쓰지 않음: `grep -rn -E 'Aggregator|SectionStats|OpenLoopCounters|run_scenario|RunPlan' crates/controller/src`(0건).
- `RunPlan` 리터럴 54곳: `grep -rn 'RunPlan {' crates desktop | grep -v 'let RunPlan {' | grep -v 'pub struct RunPlan' | grep -v -- '-> RunPlan {' | wc -l`. `to_run_plan`: `grep -n 'fn to_run_plan' crates/worker/src/lib.rs`(`:735`).
- 부하기 상태를 엔진 전에 띄움: `grep -n 'health::start' crates/worker/src/lib.rs`(`:256`).
- proto 마지막 칸: `grep -n 'message RunAssignment' -A12 crates/proto/proto/coordinator.proto`, `grep -n 'message Register ' -A10 crates/proto/proto/coordinator.proto`.
- 2a 사슬·`note_run`: `grep -n 'fn start_chain\|fn note_run' -A8 crates/controller/src/grpc/coordinator/clock.rs`.
- 풀 수락 Ping·세대: `grep -n 'pool_register_idle_with\|pool_gen' crates/controller/src/grpc/coordinator.rs`.
- `assign_pool_workers` 부르는 곳: `grep -rn 'assign_pool_workers(' crates/controller/src`(`api/runs.rs:1062`·`:1152` + `coordinator.rs` 테스트).
- 심장박동 간격 읽기: `grep -rn 'pool_heartbeat_interval_seconds()' crates/controller/src`.
- `Resend` 갈래: `grep -n 'Resend' crates/controller/src/grpc/coordinator.rs`.
- 타당성 창: `grep -n 'fn plausible_second\|fn plausible_start\|OPEN_LOOP_CLOCK_SKEW_S\|OPEN_LOOP_START_MAX' crates/controller/src/grpc/coordinator.rs`.
- 유지 구간이 부하기 초·시작 시각·컨트롤러 끝 시각을 섞음: `grep -n 'fn worker_spans\|fn steady_window_from_spans' -A6 crates/controller/src/steady.rs`.
- 의도적으로 바뀌는 2a 테스트: R4의 세 명령(`grep -n 'nonce\|chain' crates/controller/tests/clock_offset_stream_test.rs`, `grep -n 'start_chain\|nonce\|fn ' crates/controller/src/grpc/coordinator/clock.rs`, `grep -rln 'Ping\|Pong' crates/controller/tests`).
- Jennifer 시계 안내: `grep -rn 'clock_note' crates/controller/src ui/src`(`api/jennifer.rs:289` 계산, `JenniferReportSection.tsx:265` 표시), `grep -rn 'workers_local' crates/controller/src/api/runs.rs`(`:861` — 풀 모드면 거짓).
- `WorkerHealthWorker`: `grep -rn 'pub struct WorkerHealthWorker' crates/controller/src`(`worker_health.rs:152`).
- 마지막 migration 0034(Rust-guarded): `grep -n 'migration 0034' crates/controller/src/store/mod.rs`, 다음 = 0035.
- strict 스키마: `sed -n '1015,1032p' ui/src/api/schemas.ts`.
- SQLite 열 비용 실측: 스크래치 `run_workers` 30만 줄(2026-12-16) — 같은 표를 만들어 `ALTER TABLE … ADD COLUMN` 전후 `ls -l`, 열 있음·없음 두 DB를 VACUUM 뒤 크기 비교.
