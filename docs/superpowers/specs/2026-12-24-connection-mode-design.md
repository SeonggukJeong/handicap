# 연결 방식 — 「연결 이어 쓰기」·「반복마다 새 연결」 (connection-mode)

- 날짜: 2026-12-24 · 유형: `correctness-bug` + `user-path` · 워크트리 `field-report`
- 발단: 현장 보고 5번(`docs/reviews/2026-12-24-field-report-stair-run-findings.md`, 재현 결과 절). 같은 보고의 1–4번(문구·숫자)은 이 spec 밖이고 다음 슬라이스다.
- 목업(시각 기준): `docs/superpowers/mockups/2026-12-24-connection-mode.html` — 사용자가 **안 A**를 골랐다(2026-12-24). 1–3번 화면은 그린 그대로. 목업의 숫자는 예시다.
- 새 결정 기록: ADR-0074(조각 A1에서 쓴다).

## 재현 / 기대 / 실측

- **재현**: 도착률 run, `max_in_flight` 300, 초당 3번 110초 → 초당 12번 30초(요청 684건).
- **실측**: 새 연결 370개(서버가 센 수도 370). 칸 30개로 줄이면 같은 부하에서 30개. 원인 = 칸마다 HTTP 클라이언트가 따로 있고 빈 칸을 먼저 비워진 순서로 돌려 쓰는데, 90초 넘게 쉰 연결은 닫힌다. `칸 수 ÷ 도착률 > 90초`인 동안 요청마다 새 연결이다. 현장 계단은 칸 5,000개로 계산하면 17,498개로 보고와 같다.
- **기대**: 「이어 쓰기」 run의 새 연결 수는 `max_in_flight`·도착률과 상관없이 동시에 실행 중이던 반복의 최댓값을 넘지 않는다. 이 상한은 다음이 없을 때의 값이다: 반복 안의 parallel, 두 개 이상의 주소(스킴·호스트·포트, 넘겨주기로 간 곳 포함), 시간 초과·취소로 끊긴 요청, 서버가 끊은 연결, 90초 넘게 쉰 통로(동시 실행이 크게 줄었다가 다시 느는 run).

## 사용자 스토리 (US)

- **US1**: QA가 동시 요청 상한을 넉넉히 잡고 낮은 도착률부터 계단 시험을 하려고 한다 — 성공하면 낮은 계단에서도 연결을 다시 써서, 응답 시간에 요청마다 연결을 맺는 시간이 섞이지 않는다.
- **US2**: QA가 로그인이나 사용자별 데이터를 쓰는 도착률 시험을 하려고 한다 — 성공하면 지금처럼 모든 칸(사용자)이 차례로 고루 쓰이고, 한 사용자의 쿠키가 다른 사용자의 요청에 실리지 않는다.
- **US3**: 연결이 무엇인지 모르는 QA가 실행 창에서 시험에 맞는 연결 방식을 고르려고 한다 — 성공하면 「누가 접속하나요?」에 답해 고르고, 모르면 그대로 두거나 안내를 펼쳐 상황별 답을 찾으며, 부하 PC가 먼저 막힐 양이면 실행 전에 경고를 본다.
- **US4**: QA가 리포트와 비교 화면에서 응답 시간 차이가 연결 때문인지 가리려고 한다 — 성공하면 계단별 새 연결 수와 그 run의 연결 방식을 보고, 방식이 다른 run을 비교하면 안내를 본다.

## 1. 지금 상태 (확인한 사실과 그 명령)

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 부하 경로에서 클라이언트를 만드는 곳은 `client_for`이고 부르는 곳은 셋: 고정 VU(`run_vu`)·VU 곡선(`run_vu_curve`)은 VU마다 하나, 도착률(`run_open_loop`)은 칸마다 하나를 시작 때 모두 만든다 | `grep -n 'client_for(' crates/engine/src/runner.rs` |
| F2 | 도착률의 빈 칸 큐는 mpsc라 먼저 비워진 칸부터 쓴다. 칸 번호 = `vu_id`이고 쿠키·준비 상태·데이터셋 행이 여기에 묶인다(ADR-0031) | `sed -n 2338,2375p crates/engine/src/runner.rs` |
| F3 | 부하용 클라이언트는 `pool_idle_timeout`을 정하지 않는다(정하는 곳은 준비 실행용 `recording`뿐). reqwest 0.12.28의 기본값은 90초다 | `grep -n 'pool_idle_timeout' crates/engine/src/executor.rs`, reqwest `src/async_impl/client.rs:301` |
| F4 | reqwest는 `default-features = false`에 `http2`가 없다 — 요청은 모두 HTTP/1.1이고 연결 하나는 한 번에 요청 하나다 | `grep -n reqwest Cargo.toml` |
| F5 | 쿠키는 `CookieStore` trait(`set_cookies(&self, …)`·`cookies(&self, …)`)으로 끼우고, reqwest는 넘겨주기(redirect)를 포함해 매번 그 객체에 묻는다 | reqwest `src/cookie.rs` |
| F6 | 새 연결 측정(`conn_timing`)은 `measure_phases`를 켠 run에만 있고 run 전체 합계만 남긴다. 배경에서 맺은 연결은 놓칠 수 있다(근사) | `sed -n 1,12p crates/engine/src/conn_timing.rs`, `grep -n 'struct ConnectionStats' -A14 crates/controller/src/report.rs` |
| F7 | 초별 행의 선례 = `run_open_loop_seconds`(0024): 와이어 `MetricBatch.open_loop_seconds`(12) → `ingest_metrics` → `(run, worker, ts)` 먼저 온 행 유지 → 계단 집계 입력 `StairInputs`. `MetricBatch`의 마지막 번호는 16이다. 시나리오 삭제는 표 이름 목록(`store/scenarios.rs`)으로 지운다. 마지막 마이그레이션 번호는 0038이다(0034–0038은 SQL 파일이 아니라 `ensure_*` 함수) | `grep -rhoE 'migration 00[0-9]{2}' crates/controller/src`, `grep -rn 'open_loop_seconds' crates --include='*.rs' -l`, `grep -n 'message MetricBatch' -A18 crates/proto/proto/coordinator.proto` |
| F8 | 부하기 능력은 `Register`의 bool 칸(마지막 15)으로 알리고, 부족하면 `reject_old_worker`(run마다 띄우는 부하기)와 `pool_workers_without_*`(풀 예약)가 부하 전에 막는다. 와이어 `Profile`의 마지막 번호는 17이다 | `grep -n 'message Register ' -A16 crates/proto/proto/coordinator.proto`, `sed -n 2378,2432p crates/controller/src/grpc/coordinator.rs` |
| F9 | run을 만드는 길은 둘(`api/runs.rs`의 `create`, `schedule/runner.rs`)이고 둘 다 저장 전에 `normalize_stair`·`normalize_steady`를 부른다 | `grep -rn 'spawn_run(' crates/controller/src --include='*.rs'` |
| F10 | `MetricFlush`를 보내는 곳은 여섯(진입점 셋 × 주기·마지막)이고, 새 벡터는 드레인 여섯·송신 가드·워커 건너뛰기 가드에 모두 더해야 한다 | `grep -n 'MetricFlush {' crates/engine/src/runner.rs`, `crates/engine/CLAUDE.md` 「오픈루프」 |
| F11 | 실행 설정을 고치는 화면은 `RunDialog.tsx`·`ScheduleForm.tsx` 둘이고 `profileForm.ts`를 함께 쓴다. 계단 결과를 싣는 곳은 화면 표·인쇄 표(`print/stairTable.ts`)·XLSX `Stairs` 시트다. 검증 도구는 `Stairs` 시트가 있는지만 보고 칸은 맞대지 않는다 | `grep -n 'LatencyBasisField' ui/src/components/run/*.tsx`, `grep -n 'fn write_stairs_sheet' -A25 crates/controller/src/export.rs`, `grep -n 'Stairs' crates/verify/tests/exports_xlsx_test.rs` |
| F12 | 시제품(스크래치, reqwest 0.12.28): 사용자 200명을 차례로 돌리고 연결 통로를 방금 쓴 것부터 고르면 요청 4,000건·최대 동시 9에 연결 9개, 쿠키 틀림 0(쿠키를 넘겨주기 응답에서 받는 경우 포함) | 2026-12-24 실행 |
| F13 | 시제품(릴리즈): 통로를 돌려받자마자 다시 써도 여분 연결이 없다 — 초당 2,000·응답 0ms: 최대 동시 41·연결 41 / 초당 2,000·20ms: 50·50 / 초당 5,000·5ms: 46·46. 클라이언트 하나 만들기 3.1µs(5,000개 평균, `rustls-tls`·`cookies` 기능을 켠 reqwest) | 2026-12-24 실행 |
| F14 | 새 연결을 계속 열면 포트가 바닥난다. 이 맥(포트 16,384개, 닫힌 뒤 30초 대기)에서 초당 1,000개면 16,352개째(16.4초)에 실패. Windows는 문서상 기본 포트 약 16,384개에 대기 240초로 초당 약 68개(다른 문서는 120초). Windows 실측은 없다 | 시제품 실행, Microsoft Learn 「Troubleshoot Intermittent SQL Server Connectivity Issues」 |
| F15 | 컨트롤러는 어떤 `MetricBatch`든 받으면 시작 감시(`first_load`)를 끈다. 고정 VU run은 요청이 끝나기 전에는 묶음을 보내지 않으므로, 멈춘 run을 이 감시가 잡는다. 그래서 신호만 든 묶음을 더하지 않기로 한 선례가 있다 | `grep -n 'first_load.cancel' crates/controller/src/grpc/coordinator.rs`, `docs/superpowers/specs/2026-12-17-usage-fixes-2c-design.md` 「버린 길」 |
| F16 | `run_workers`(0033)는 run에 참여한 부하기마다 한 행이고 능력 칸 `reports_health`를 이미 가진다 | `grep -n 'run_workers' -A8 crates/controller/src/store/migrations/0033_run_worker_health.sql` |
| F17 | UI의 `ReportSchema`·`StairStepSchema`는 `.strict()`라 모르는 키가 오면 리포트 화면이 깨진다. `ProfileSchema`는 모르는 키를 조용히 버린다 | `sed -n 136,165p ui/src/api/schemas.ts` |
| F18 | reqwest는 연결기 층이 하나라도 있으면 다른 연결 경로를 쓴다(상자에 담은 서비스 + 바깥 `TimeoutLayer` + 오류 바꾸기) | reqwest `src/connect.rs` `ConnectorBuilder::build` |
| F19 | hyper-util 0.1.20은 쉬는 연결이 있어도 요청마다 연결기를 복제한다. 연결기 층이 있으면 이 복제가 요청마다 상자 하나를 새로 만든다 | hyper-util `src/client/legacy/client.rs` `one_connection_for`·`connect_to`, tower `src/util/boxed_clone_sync.rs` |

## 2. 정한 것

사용자가 정한 것(2026-12-24, 다시 묻지 않는다):

- **D1** 사용자(쿠키·`vu_id`·데이터·준비 상태)와 연결을 따로 관리한다.
- **D2** 연결 방식을 고르게 한다: 「연결 이어 쓰기」(기본)·「반복마다 새 연결」. VU로 부하를 주는 run에도 넣는다.
- **D3** 초보자가 고를 수 있는 안내를 넣는다(안 A). 안내 글이 서버끼리 부르는 구조(MSA)에 치우친 것은 알고 두고, 다른 상황은 나중에 더한다(§6).
- **D4** 부하 PC가 먼저 막힐 양이면 경고하되 막지 않는다.

Claude가 정한 것(사용자 확인 대상):

- **C1** 새 run에는 서버가 늘 방식을 적는다. 방식이 없는 프리셋·스케줄·API 호출·옛 run 다시 실행은 「이어 쓰기」가 된다. 지금 동작은 고르려고 만든 것이 아니라 결함이라 이어 가지 않는다. 이미 끝난 run은 바꾸지 않고 「기록 없음」으로 둔다.
- **C2** 연결 방식을 모르는 옛 부하기는, 결과가 달라지는 run(새 연결 run 모두 + 이어 쓰기 도착률 run)이면 부하 전에 막고 이유를 알린다. VU로 부하를 주는 이어 쓰기 run은 옛 부하기도 동작이 같으므로 막지 않는다.
- **C3** 새 연결 수는 `measure_phases`와 상관없이 늘 센다. 요청마다 작은 비용이 더해지므로(F19) A2에서 재고 정한다(R23).
- **C4** 「반복마다 새 연결」은 반복 하나가 끝나면 연결을 버린다. 반복 안의 요청들은 그 연결을 이어 쓴다. 쿠키는 버리지 않는다(사용자는 그대로다).

## 3. 요구사항

### 3-1. 엔진

- **R1** `RunPlan`에 연결 방식(`Reuse`·`PerIteration`)이 있다. 부하 진입점 셋이 모두 따른다.
- **R2 (도착률·이어 쓰기)** 칸은 쿠키 통만 가진다(쿠키가 `Off`면 없음). HTTP 클라이언트는 「통로」가 가진다. 반복은 시작할 때 쉬는 통로 가운데 **가장 최근에 돌려받은 것**을 꺼내고, 없으면 새로 만든다. 그 칸의 쿠키 통을 통로에 끼운 뒤 요청을 보낸다.
- **R3** 통로는 한 번에 반복 하나만 쓴다. 반복이 끝나야(성공·실패·중단) 돌려준다. **통로를 먼저, 칸을 나중에** 돌려준다 — 거꾸로면 칸을 받은 새 도착이 통로를 못 찾아 하나 더 만든다. 패닉이면 통로를 버린다. 통로 수는 `max_in_flight`를 넘지 않는다.
- **R4** 칸을 고르는 순서, `vu_id`, `iter_id`, 데이터셋 행, 준비 스텝, 준비 벌의 쿠키, 「보내지 않음」 계수는 지금과 같다.
- **R5 (VU·이어 쓰기)** 고정 VU와 VU 곡선은 지금처럼 VU마다 클라이언트 하나를 끝까지 쓴다.
- **R6 (새 연결)** 세 진입점 모두 반복마다 새 클라이언트로 시작한다. 쿠키 통은 그 사용자의 것을 이어 쓴다. 준비 스텝을 그 자리에서 실행하는 반복은 준비와 첫 본 반복이 같은 클라이언트를 쓴다. 클라이언트는 본 스텝이 끝나면 곧바로, run 단위 생각 시간을 기다리기 **전에** 버린다.
- **R7** 부하기는 끝난 초마다 새로 맺은 연결 수를 센다. 맺는 데 성공한 연결을 모두 세고(준비 스텝·배경에서 맺은 것 포함), 초는 run의 기록 시계(`RunClock`)를 잠금 안에서 읽는다 — 이미 보낸 초에 더하지 않기 위해서다(`OpenLoopCounters`와 같은 규칙). **수가 0인 초는 보내지 않는다.**
- **R8** `measure_phases`를 끈 run에서 요청별 시간 재기(`CONN_TIMING`)는 지금처럼 하지 않는다. 세는 층을 늘 설치하면 연결 경로가 바뀌므로(F18), 연결 제한 시간·오류 종류 테스트가 `measure_phases` 켬·끔 둘 다에서 통과해야 한다.

### 3-2. 와이어·컨트롤러

- **R9** 저장 설정 `connection_mode`: `"reuse"` | `"per_iteration"`. 모르는 값은 400. run을 만드는 두 길(F9)이 없으면 `"reuse"`를 채운다. 프리셋·스케줄 저장은 받은 그대로 둔다(없으면 없는 채).
- **R10** 와이어: `Profile.connection_mode`(18, 0 = 이어 쓰기, 1 = 반복마다 새 연결) · `Register.applies_connection_mode`(16) · `Register.counts_connections`(17) · `RunAssignment.wants_connection_seconds`(16) · 새 메시지 `ConnectionSeconds`(`WorkerMessage` 7: run, 부하기, `(ts_second, opened)` 목록). **`MetricBatch`에는 넣지 않는다**(F15). 컨트롤러가 받겠다고 한 run에서만, 끝을 알리는 `RunStatus`보다 앞, 같은 flush의 `ReportedThrough`보다도 앞에 보낸다(그 신호는 「이 초까지 다 보냈다」는 뜻이다). 이 메시지는 시작 감시·계단 감시를 건드리지 않는다.
- **R11** C2의 막기는 F8의 두 자리에 같은 판정 함수로 넣는다. 글은 부하기 이름과 「새 버전으로 올리세요」를 담는다. 다른 이유와 겹치면 지금 있는 이유가 먼저다.
- **R12** 새 표 `run_connection_seconds`(마이그레이션 0039, 열쇠 `(run_id, worker_id, ts_second)`, 먼저 온 행 유지)와 `run_workers.counts_connections`(0040, 옛 행은 0). 그 run에 등록한 부하기가 보낸 것만 받고(중단으로 run이 메모리 표에서 빠진 뒤에 온 것은 `ingest_health`처럼 `run_workers` 행으로 확인한다), `open_loop_seconds`와 같은 규칙으로 터무니없는 초를 버린다. 시나리오 삭제 목록에 새 표를 더한다.
- **R13** 리포트 JSON에 `connections: { mode, opened }`를 더한다. `opened`는 run 전체 합계다. 그 run의 `run_workers` 행이 없거나 그중 하나라도 `counts_connections`가 0이면 `null`이다. 모두 1이면 `run_connection_seconds`의 합이고, 그 표에 행이 없으면 0이다. run 도중에 죽은 부하기가 있으면 다른 지표처럼 받은 만큼의 합이다. 유지 구간 기준 리포트에서도 run 전체 값이고 기존 연결 카드와 같은 「전체 구간」 표지를 단다. 방식이 저장되지 않은 옛 run은 `connections` 키가 없다.
- **R14** `StairStep.connections_opened`: 부하기마다 자기 측정 구간(`StairAccumulator::window`, 같은 행의 다른 숫자와 같은 창) 안의 수를 더한 값. R13에서 합계가 `null`인 run과 옛 run, 숫자를 보이지 않는 상태의 계단(`dropped`를 비우는 조건과 같다)은 **키를 싣지 않는다**. UI는 `.optional()`로 읽고 「—」를 보인다. 도착을 하나도 만들지 않아 창이 없는 부하기는 더할 것이 없다.
- **R15** `connections.opened`가 있으면 기존 연결 카드(`measure_phases`를 켠 run)의 「새로 연 연결」 **표시만** 이 수로 바꾼다(머리 문장과 숫자 칸 두 곳)(한 화면에 두 수가 나오지 않게). 재사용률과 `requests_total`은 지금 계산(본 스텝 요청마다 많아야 하나인 연결 표본)을 그대로 쓴다 — 새 수로 나누면 넘겨주기·취소된 요청의 연결 때문에 재사용률이 음수가 될 수 있다. 카드 도움말에 「재사용률은 본 스텝 요청 기준이고, 새로 연 연결에는 준비 스텝과 배경에서 맺은 연결도 들어 있다」고 적는다.

### 3-3. 실행 창·스케줄 폼

- **R16** 두 화면에 안 A의 절 「연결 방식」이 있다. 간단·상세 모드 모두 나온다. 선택지 둘은 펼쳐 있고 안내 「무엇을 골라야 할지 모르겠어요」는 접혀 있다. 글은 목업 그대로다.
- **R17** 새로 열면 「연결 이어 쓰기」다. 프리셋·다시 실행·스케줄 고치기는 저장된 값으로 열고, 없으면 이어 쓰기다. 보내는 설정에는 늘 값을 적는다.
- **R18** 「반복마다 새 연결」이고 도착률 run이면, 부하기 한 대가 240초 안에 시작할 반복의 어림 최댓값이 16,000을 넘을 때 경고한다(F14의 Windows 문서 값). 막지 않는다. 어림값 = `min(전체 시작 수, 최고 도착률 × 240) ÷ 부하기 수`. 고정: 최고 = 목표, 전체 = 목표 × 실행 시간. 곡선·계단: 최고 = 가장 높은 목표, 전체 = 구간마다 `(앞 목표 + 이 목표) ÷ 2 × 길이`의 합. 요청별 목표: 미리 계산(`plan`)이 있을 때만 `peak_starts × min(total_seconds, 240)`, 없으면 경고하지 않는다. 부하기 수는 화면이 아는 값(`worker_count`)이고 모르면 1이며, 글에 「부하기 N대 기준」을 적는다. 호스트가 여럿이거나 parallel이면 실제 연결은 더 많다.
- **R19** VU로 부하를 주는 run은 반복 속도를 미리 알 수 없어 숫자 경고를 내지 않고, 고른 줄 아래에 「VU가 많거나 응답이 빠르면 부하 PC의 포트가 모자랄 수 있습니다」를 보인다. 실제로 모자라면 기존 인사이트 `loadgen_port_exhaustion`이 알리지만, Windows에서 이 오류로 분류되는지는 확인하지 못했다(§6).

### 3-4. 리포트·비교·내보내기

- **R20** 리포트에 「연결 방식: … · 새 연결 N개」 줄이 있다. 계단 표에 「새 연결」 칸이 있고 모르는 값은 「—」다(방식 줄의 N도 같다: 「새 연결 —」). 옛 run은 방식 줄에 「기록 없음」, 계단 칸에 「—」를 보인다.
- **R21** 비교 화면은 실효 방식이 다르면 목업 3의 안내를 낸다. 실효 방식 = 저장된 값, 없으면 도착률 run은 「기록 없음」·VU run은 「이어 쓰기」(R5로 동작이 같다).
- **R22** 단독·비교 인쇄, 비교 인쇄의 「시험 조건」 대조, CSV·XLSX(`Stairs` 시트 칸 포함)에 같은 값이 나온다. XLSX 새 칸은 컨트롤러의 내보내기 테스트가 파일을 다시 읽어 확인한다. 인쇄 표 점검 스크립트(`scripts/verify-print`)도 통과해야 한다.

### 3-5. 성능

- **R23** `/perf-ab master`로 요청당 CPU를 고정 VU와 도착률 둘 다 재고 ADR에 적는다. A1(통로)과 A2(늘 설치하는 세는 층, F19)에서 각각 잰다. 나빠졌다는 판정이 나오면 머지 전에 사용자에게 알린다.

## 4. 설계

- **통로 쿠키**: `LaneJar`가 `CookieStore`를 구현하고 안의 `RwLock<Arc<Jar>>`를 바꿔 낀다. 통로를 한 반복이 혼자 쓰고 반복의 future가 끝나거나 버려진 뒤에만 돌려주므로(R3), 늦은 응답이 다음 사용자의 통에 쓰는 일이 없다.
- **통로 보관**: `Mutex<Vec<VuClient>>`를 스택으로 쓴다. 잠금은 꺼낼 때·돌려줄 때만 잡고 `await`를 넘기지 않는다. 꺼내기는 도착 태스크 안에서 한다(만드는 비용을 스케줄러 루프에 얹지 않는다).
- **세기**: 연결기 층(`connector_layer`)을 늘 설치해 성공한 연결을 `초 → 수` 표에 더한다. 지금의 시간 재기 층은 `measure_phases`일 때만 그 위에 얹는다. 주기 flush가 끝난 초까지, 마지막 flush가 나머지를 꺼내 `MetricFlush`로 넘기고, 워커가 `MetricBatch`와 따로 `ConnectionSeconds`로 보낸다. `MetricFlush`에 이 값만 있으면 `MetricBatch`는 지금처럼 건너뛴다.
- **옛 컨트롤러 + 새 부하기**: 와이어 0이 이어 쓰기라 결함만 고쳐진다. `wants_connection_seconds`가 없으므로 새 메시지는 보내지 않는다.

### 비용 표

| 비용 | 무엇에 비례 | 최악의 크기 | 대책 |
|---|---|---|---|
| 이어 쓰기: 통로 꺼내고 돌려주기 잠금, 쿠키 통 바꿔 끼기 | 도착 수 | 도착마다 짧은 잠금 두 번. 지금도 도착마다 잡는 계수 잠금과 같은 크기 | `await`를 넘기지 않는다. R23으로 확인 |
| 이어 쓰기: 클라이언트 메모리 | 최대 동시 실행 | `max_in_flight`개 — 지금은 늘 이만큼 만든다 | 지금보다 늘지 않는다 |
| 새 연결: 클라이언트 만들기 | 반복 수 | 3.1µs × 초당 5,000 = CPU 1코어의 1.6% | 고른 run에만 생긴다 |
| 새 연결: TCP·TLS 맺기 | 반복 수 × 호스트 수 | 매번 처음부터 맺는다(TLS 이어 하기 없음) | 그것이 재려는 것이다. 부하기 한계는 R18 경고와 부하기 상태(ADR-0068)로 알린다 |
| 새 연결: 포트 | 240초 안의 반복 수 | 부하기 한 대에 약 16,000개 | R18·R19 |
| 세기: 연결기 층 | **요청 수**(연결을 다시 쓴 요청도) | 요청마다 연결기 복제에 상자 하나(F19). `measure_phases`를 켠 run은 지금도 낸다 | A2에서 R23으로 잰다. 나빠졌다는 판정이면 늘 세는 것(C3)을 다시 정한다 |
| 세기: 더하기 | 새 연결 수 | 연결마다 짧은 잠금 한 번 | — |
| 저장 | 연결이 생긴 초 × 부하기 수 | 1시간 × 10대 = 36,000행(정수 셋) | 0인 초는 저장하지 않는다 |

### 고르지 않은 안

- **클라이언트 하나를 모든 칸이 함께 쓰기**: 한 사용자의 요청이 여러 연결로 흩어지고, 요청마다 연결 보관함 잠금 하나를 거치며, HTTP/2를 켜면 서버마다 연결 하나로 몰린다.
- **방금 쓴 칸부터 다시 쓰기**: 낮은 도착률에서 소수의 `vu_id`·쿠키·데이터 행만 쓰인다(US2에 어긋난다).
- **유휴 한도 90초를 늘리기**: 칸마다 첫 연결은 그대로 열리고, 서버가 먼저 끊으면 효과가 없다. 통로에 함께 쓰는 것도 하지 않는다 — 오래 쉰 연결일수록 서버가 이미 끊었을 가능성이 커서 얻는 것이 적다.
- **초마다 0도 보내기**: `MetricBatch`에 실으면 멈춘 고정 VU run을 시작 감시가 못 잡는다(F15). 「셀 줄 안다」는 부하기마다 한 번만 적으면 된다(R12).
- **닫을 때 RST를 보내 포트 대기를 없애기**: 서버가 비정상 종료로 보게 되어 시험 조건이 달라진다.

## 5. 조각과 검증

| 조각 | 범위 | 끝났다는 증거 |
|---|---|---|
| A1 | R1–R6, R9, R10의 앞 두 칸, R11, R23, ADR-0074 + UI가 `connection_mode`를 잃지 않게: `ProfileSchema`에 `.optional()`(기본값 없음 — 옛 run이 기록이 있는 것처럼 보이지 않게)로 더하고, 실행 창·스케줄 폼은 저장된 값을 `buildProfile`로 그대로 싣는다(고르는 화면은 B) | 엔진 통합 테스트: 서버가 센 연결 수로 R2·R6을 진입점 셋에서, 쿠키 섞임 0·모든 칸 사용(R4)을 도착률에서 확인. 되돌려 확인: 통로를 칸에 묶으면 RED. 라이브: 재현 run(칸 300)의 서버 쪽 연결 수가 370개에서 최대 동시 실행 수 이하로 |
| A2 | R7, R8, R10의 나머지, R12–R15, R23 + UI `ReportSchema`·`StairStepSchema`에 새 키(보여 주기는 C) | 센 수 = 서버가 센 수. 멈춘 고정 VU run이 지금처럼 시작 감시로 실패하는 테스트. 옛 부하기가 섞이면 합계가 `null`. 중단한 run의 마지막 메시지도 저장된다. 옛 run 리포트 바이트 불변. 새 run의 리포트 화면이 열린다(라이브) |
| B | R16–R19 | 목업과 나란히 대조, 실행 창·스케줄 폼·간단 모드 모두에서 라이브. 좁은 창·가장 긴 경고 글 |
| C | R20–R22 | 옛 run·새 run·섞어 비교를 라이브로. XLSX를 다시 읽는 테스트와 인쇄 표 점검 통과 |

- 90초를 기다리는 테스트는 두지 않는다. 90초보다 짧은 run에서도 옛 코드는 처음 쓰는 칸마다 연결을 열고 새 코드는 「최대 동시 실행 이하」만 열어 둘이 갈린다.
- 조각 사이에는 릴리즈하지 않는다.

## 6. 하지 않는 것 (roadmap §B에 연기로 적는다)

- 안내 글을 MSA가 아닌 상황(배치, 한 대짜리 웹 서버, 모바일 앱 등)으로 넓히기 — 사용자가 이번에는 두기로 했다.
- 사용자마다 연결을 하나씩 계속 열어 두는 방식(접속 유지 수천 개) — 요구가 나오면 세 번째 선택지로 더한다.
- 출발지 IP를 여러 개로 하기 — 부하 PC를 늘려야 한다.
- Windows에서 새 연결 한계 실측 — R18의 16,000·240초는 문서 값이다. 포트가 바닥났을 때 어떤 오류 종류로 찍히는지도 함께 확인한다.
- 에디터 test-run·운영 모니터 — 한 번씩만 실행해 해당이 없다.
