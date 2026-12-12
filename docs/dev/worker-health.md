# 부하기 상태 측정 (worker-overload 조각 A1 · A2)

부하기(워커 프로세스)가 run을 맡는 동안 초마다 자기 상태를 재서 컨트롤러로 보내고, 컨트롤러가 두 표에 저장한다(조각 A1). 컨트롤러는 그 줄로 과부하를 판정해 리포트 JSON · 초별 줄 조회 · 실행 중 run 응답에 싣는다(조각 A2 — 아래 「판정」 · 「API」). 화면은 아직 없다(조각 B). 설계: `docs/superpowers/specs/2026-12-12-worker-overload-design.md`(§4 판정 규칙, §5 R1–R24) · 결정: ADR-0068.

낱말: 「부하기 과부하」(부하기가 제 일을 제때 못 해 응답 시간이 실제보다 나쁘게 기록될 수 있는 상태) · 「부하기 처리 지연」(아래 칸 1). 이 문서의 숫자는 모두 명령과 함께 적는다.

## 무엇을 재나 — 초별 칸 일곱

한 줄 = 부하기 한 대의 한 초. 칸 이름은 proto `WorkerHealthSecond`(`crates/proto/proto/coordinator.proto`) 기준이다.

| 칸 | 단위 | 뜻 | 없을 때 |
|---|---|---|---|
| `ts_second` | unix 초 | 그 줄의 초 | 늘 있음 |
| `delay_max_us` | µs | 부하기 처리 지연 — 그 초에 끝난 5ms 잠들기가 늦게 깬 시간의 최대와, 줄을 만드는 순간 아직 안 깬 잠들기가 이미 늦은 시간 가운데 큰 쪽 | 늘 있음(늦은 것이 없으면 0) |
| `proc_cpu_permille` | ‰ | 부하기 프로세스 CPU, PC 전체 코어에 대한 천분율 | 없음 |
| `sys_cpu_permille` | ‰ | PC 전체 CPU | 없음 |
| `proc_mem_bytes` | 바이트 | 부하기 프로세스 메모리. 0은 「없음」으로 보낸다 | 없음 |
| `used_mem_bytes` | 바이트 | PC에서 사용 중인 메모리 | 없음 |
| `swap_used_bytes` | 바이트 | 스왑 사용량 | 없음 |

run마다 바뀌지 않는 값은 상태 메시지(`WorkerHealth`)에 함께 실린다: 호스트 이름 · 논리 코어 수 · PC 전체 메모리(바이트). 읽지 못하면 코어 수·메모리는 0(모름)으로 간다.

「없음」은 0이 아니다(`None` → DB `NULL`). 코드가 하는 일(구현이 plan과 다르면 코드가 기준이다):

- CPU 칸(부하기·PC 전체)은 `sysinfo`의 최소 CPU 갱신 간격(`MINIMUM_CPU_UPDATE_INTERVAL`)이 지나기 전에는 「없음」이다. 늘 그런 것은 아니다: 첫 초 경계가 이 간격보다 일찍 오면 처음 줄의 CPU 칸이 빈다(실측: `half`의 180줄 가운데 3줄 — 부하기 셋 각각의 첫 줄이고 그 run에서는 모든 부하기의 첫 줄이 비었다, `real/half.csv`에서 `awk -F, 'NR>1 && ($4==""||$5=="")'`로 센 값 · `real/README.md`).
- PC 전체 메모리를 읽지 못하면(0) 사용 중 메모리·스왑 두 칸이 함께 「없음」이다. 읽었으면 스왑 0은 진짜 값이다.
- CPU %를 ‰로 바꿀 때 유한하지 않거나 음수면 「없음」, 1000을 넘으면 1000이다. 부하기 CPU는 코어 하나 = 100%인 값을 코어 수로 나눠 PC 전체 기준으로 바꾼다(코어 수 0이면 「없음」).

## 어떻게 재나

- **처리 지연**: 엔진의 VU 작업이 도는 것과 같은 tokio 런타임 위에서 작업 하나가 5ms 잠들기를 되풀이한다(`PROBE_SLEEP`). 실제 깬 시각 − 깨야 할 시각(0 미만은 0)이 지연이다. 아직 안 깬 잠들기도 줄을 만드는 순간의 늦은 시간으로 센다(멈춤이 초를 넘겨 이어져도 값이 나온다).
- **CPU·메모리·스왑**: `sysinfo =0.36.1`(`default-features = false`, `features = ["system"]`)로 초당 한 번, **tokio 런타임 밖의 OS 스레드**(`worker-health`)에서 읽는다. 런타임이 멈춰도 줄은 만들어진다.
- **초 경계**: 재는 스레드는 초 경계마다 깨어 한 줄을 만든다. 줄의 초 = 지금 초 − 1이고, 앞서 낸 초보다 클 때만 낸다(같은 초 번호는 한 번만). 줄 만들기를 시작한 초보다 앞선 초의 줄은 내지 않는다(그 초는 재기 시작 전에 끝났다) — 그래서 처음 내는 줄은 재는 스레드가 시작한 초보다 이르지 않다.
- **보내기**: 엔진 지표(`MetricBatch`)와 따로, 새 메시지 `WorkerHealth`(`WorkerMessage.payload` 5번)로 보낸다. 엔진이 보낼 것이 없는 동안에도 간다. run이 끝나면 남은 줄을 모두 보낸 뒤에 `RunStatus`를 보낸다(`HealthTask::finish` — 보내기가 2초 안에 안 끝나면 작업을 멈추고 끝까지 기다려 스트림 닫기를 막지 않는다). `finish`를 못 부르고 future가 버려지는 길에서도 `Drop`이 5ms 탐침을 멈춘다.
- **실패해도 run은 그대로**: 재는 스레드를 못 띄우면 경고 로그만 남기고 상태 없이 run이 돈다.
- 상태 재기는 요청 경로를 건드리지 않는다. 성능 비교는 아래 「진짜 부하기로 잰 값」.

## 어디에 저장되나

마이그레이션 0033(`crates/controller/src/store/migrations/0033_run_worker_health.sql`). 없는 값은 `NULL`.

- `run_worker_health_seconds` — 기본 키 `(run_id, worker_id, ts_second)`. 칸: `delay_max_us`(NOT NULL) · `proc_cpu_permille` · `sys_cpu_permille` · `proc_mem_bytes` · `used_mem_bytes` · `swap_used_bytes`(모두 NULL 가능). 같은 키가 다시 오면 첫 줄이 남는다.
- `run_workers` — 기본 키 `(run_id, worker_id)`. 칸: `reports_health`(NOT NULL) · `hostname` · `cpu_count` · `total_mem_bytes`(NULL 가능, 첫 상태 메시지가 올 때 채운다 — 한 번만).

받는 쪽(`crates/controller/src/grpc/coordinator/worker_health.rs`):

- 첫 관문: 스트림이 Register한 이름과 메시지의 `worker_id`가 같아야 한다. run마다 띄운 스트림(등록한 `run_id`가 비어 있지 않음)이면 메시지의 `run_id`도 그 값과 같아야 한다. 아니면 경고 로그만 남기고 버린다.
- 그다음 보낸 worker_id가 **그 메시지의 run의 구성원일 때만** 받는다. 살아 있는 run은 메모리의 구성원 표로, 표를 떠난 run(한 부하기의 종료·끊김 등으로 빠진 뒤 다른 부하기가 마지막으로 보낸 상태)은 `run_workers` 줄로 확인한다. 아니면 버리고 debug 로그만 남긴다.
- 메시지 하나는 앞 600줄(`WORKER_HEALTH_MAX_SECONDS`, proto 크레이트의 상수 하나)까지만 읽는다. 부하기는 밀린 줄이 600을 넘으면 600줄씩 순서대로 나눠 보낸다(줄을 버리지 않는다).
- 호스트 칸은 쓰기가 성공한 뒤에야 「적었음」으로 표시한다 — 실패하면 다음 메시지에서 다시 쓴다.
- 컨트롤러 시계에서 86,400초 넘게 벗어난 초(`plausible_second`)는 버린다. 호스트 이름은 255글자(`char`)에서 자른다. 바이트 값은 `i64::MAX`로 잘라 저장한다.
- 저장 실패는 경고 로그만 남기고 run을 막지 않는다.
- 상태 메시지는 지표 묶음의 길(`ingest_and_forward`)을 지나지 않는다 — `first_load`(시작 감시)·계단 감시·`last_metric_ts`에 닿지 않는다.
- `run_workers` 줄은 부하기가 run의 구성원이 될 때(run에 등록하거나 풀 부하기가 배정받을 때) 적고, 배정 메시지를 보내기 전에 적는다. 그래서 상태 메시지가 구성원 줄보다 먼저 올 수 없다.
- 시나리오 삭제의 연쇄 삭제 목록(`store/scenarios.rs`)에 두 표가 들어 있다.

호스트 이름은 이 조각에서 처음으로 DB에 저장되는 값이다(부하기가 보낸 그대로의 글자).

## 판정 (조각 A2)

판정은 컨트롤러의 `crates/controller/src/worker_health.rs` 한 곳에서 한다(순수 함수 — DB·시계를 읽지 않는다). 리포트 · 초별 줄 조회 · 실행 중 값이 모두 이 모듈을 부른다. 규칙의 원문은 spec §4.

### 상수

| 이름 | 값 | 뜻 · 근거 |
|---|---|---|
| `CPU_SATURATED_PERMILLE` | 900 | PC 전체 CPU가 이 값 이상인 초 = C. 시험 측정의 틈 80.0% ↔ 97.6%에서 정했고, A1 실측 뒤 사용자가 「90% 유지」로 정했다(spec §4.1) |
| `STALL_US` | 50,000 | 처리 지연 최대가 이 값 이상인 초 = S(큰 멈춤). 시험 측정의 틈 22.4ms ↔ 67.6ms 사이 |
| `SWAP_GROWTH_BYTES` | 67,108,864 | 스왑이 이만큼(64MiB) 늘면 M |
| `SWAP_WINDOW_S` | 10 | M이 보는 앞뒤 초 수 |
| `MERGE_GAP_S` | 4 | 과부하 초 사이의 다른 초가 이 값 이하면 한 구간으로 잇는다 |
| `LIVE_WINDOW_S` | 5 | 실행 중 「지금」 = 가장 새 줄부터 다섯 초 |
| `LIVE_SILENT_MS` | 5,000 | 상태 메시지를 마지막으로 받은 지 이보다 오래되면 「값이 오지 않음」 |

`LIVE_READ_SPAN_S`(25 = `LIVE_WINDOW_S + 2 × SWAP_WINDOW_S`)는 실행 중 계산이 부하기마다 읽는 가장 새 줄의 초 수다. SQL이 과부하 초를 셀 때 쓰는 두 기준값은 이 상수를 bind한다(SQL 글자에 숫자를 다시 적지 않는다).

### 한 초의 판정과 원인

- 같은 run에서 호스트 이름이 같은(빈 이름 제외) 부하기를 한 묶음으로 본다. 묶음 CPU = 묶음 안 부하기들의 그 초 부하기 CPU 합.
- **과부하인 초 = C 또는 S.** CPU만 기준을 넘은 초(처리 지연은 평소와 같아도)도 「부하기 과부하」다(사용자 결정 2026-12-12).
- 원인은 위에서부터 처음 맞는 것: S이고 M → `memory` / C이고 묶음 CPU × 2 ≥ PC 전체 CPU → `load` / C → `other_programs` / S만 → `unknown`.
- M은 뒤 10초를 보므로 실행 중 `unknown`이던 초가 뒤 줄이 온 뒤 `memory`로 바뀔 수 있다.
- CPU 값은 읽을 때 0–1000‰로 자른다. 부하기가 보낸 정수는 넘침 없이 더하고 뺀다(포화 연산).
- `reports_health`가 거짓인 부하기(옛 부하기)의 줄은 읽지 않는다 — 줄이 저장돼 있어도 판정·값에 쓰지 않는다.

### 기준점 · 끝 · 구간

- **기준점** = 그 run의 첫 지표 창의 초(`store::metrics::first_metric_second`). 기준점보다 앞선 줄은 판정받는 초가 되지 않고, 뒤 초의 M과 스왑 증가량이 뒤돌아보는 줄로만 쓰인다. 지표 창이 없는 run은 구간을 내지 않는다.
- **run 끝 뒤의 줄은 읽지 않는다**(`ended_at`을 초로 내린 값보다 뒤인 줄) — 끝난 run에도 상태 줄이 들어올 수 있다.
- 한 부하기의 과부하 초 사이가 `MERGE_GAP_S` 이하면 한 구간. 구간의 원인은 그 구간 과부하 초의 원인 가운데 가장 많은 것(같으면 memory → load → other_programs → unknown).
- 부하기의 측정 여부: `old`(옛 부하기) · `pending`(줄이 아직 없음) · `measured`. run의 구성원 줄(`run_workers`)이 하나도 없는 run은 이 기능 전의 run이고 **응답에 키 자체가 없다**(0이나 `null`이 아니다).

### 실행 중 「지금」

- 부하기마다 가장 새 줄부터 다섯 초 안에 과부하 초가 있으면 `overloaded`, 원인은 그 가운데 **가장 새** 과부하 초의 원인.
- 컨트롤러가 그 부하기의 상태 메시지를 마지막으로 받은 지 5,000ms가 넘으면 `silent`(컨트롤러의 단조 시계 — `WorkerEntry.health_last`, runs 잠금 안에서 적는다). 한 번도 못 받았으면 `silent`가 아니라 `pending`이다(사용자 결정 2026-12-12 — 큰 데이터셋을 받는 동안 틀린 경고를 내지 않게).
- 그 부하기가 자기 몫을 끝냈으면(`Completed` · `Aborted`) `finished`. `Failed`를 보고한 부하기는 run이 메모리 표에서 지워져 이 상태로 보이지 않는다.
- 옛 부하기는 `old`이고 값은 0 · 없음이다.
- 상태 줄 읽기가 실패하면 경고 로그 한 줄을 남기고 `worker_health_live` 없이 200으로 답한다(run 응답이 이 읽기 때문에 500이 되지 않는다).

## API (조각 A2)

세 응답의 모양은 `testdata/worker_health_report.json` · `worker_health_seconds.json` · `worker_health_live.json`이 정본이고(Rust 테스트와 UI Zod 테스트가 같은 파일을 읽는다), 낱말 목록은 `testdata/worker_health_enums.json`이다.

| 어디 | 키 | 언제 있나 |
|---|---|---|
| `GET /api/runs/{id}/report` | `worker_health` | 구성원 줄이 있는 run. 없으면 키 없음. 유지 구간 기준(`?basis=steady`) 리포트에만 `overloaded_seconds_in_window`가 값이고 그 밖에는 `null` |
| `GET /api/runs/{id}/worker-health/seconds` | 부하기별 초별 줄 + 그 초의 `cause`(과부하 아니면 `null`) | 구성원 줄이 없으면 빈 `workers` |
| `GET /api/runs/{id}` | `worker_health_live` | run이 `running`이고 구성원 줄이 있을 때만. 끝난 run에는 키 없음 |

- 리포트의 `worker_health`에는 초별 줄이 없다(9대 × 8시간이면 259,200줄 — 초별 줄 조회로 뺐다).
- **호스트 이름이 응답에 실린다**(리포트 · 실행 중 값). 리포트 화면의 JSON 내려받기 파일에도 들어간다(사용자 결정 2026-12-12 「그대로 둔다」).
- 내보내기(CSV · XLSX) 파일에는 이 값이 없다.

### 실행 중 계산 시간 (spec R23)

`cargo nextest run -p handicap-controller --release --run-ignored only live_cost_nine_workers_eight_hours --no-capture`(`crates/controller/tests/worker_health_live_cost_test.rs`), 2026-12-12, 이 맥. 파일 DB에 부하기 9대 × 28,800초(259,200줄)를 넣고 `GET /api/runs/{id}`를 20번 잰 값:

| 번 | 최소(ms) | 중앙값(ms) | 최대(ms) |
|---|---|---|---|
| 1 | 17.969 | 18.743 | 19.700 |
| 2 | 18.013 | 18.828 | 19.632 |
| 3 | 17.995 | 18.606 | 19.430 |

- 기준 50ms 아래다. 응답 본문은 3,769바이트.
- 2 · 3번째는 실수로 동시에 돌았다(load 평균 17쯤).
- 소켓 없이 라우터를 직접 부른 값이고 SQLite 페이지 캐시가 따뜻한 상태다 — 핸들러와 DB 읽기의 시간만이다.
- 넣은 줄의 처리 지연은 모두 100µs라 「큰 멈춤」 쪽 조건은 한 줄도 맞지 않는다(CPU 쪽만 3,200줄).
- 「과부하였던 초 수」 세기는 폴링마다 기준점 이후의 모든 줄을 훑는다 — run이 길수록 느려진다(8시간에서 위 값).
- **리포트**의 계산 시간(9대 × 8시간)은 재지 않았다.

### A2 실측 (spec R24) — 한 상황이 어긋났다

2026-12-12, 이 맥, 코드 `17c12c59`의 release 빌드. 원본 · 스크립트 · 전체 글: `docs/superpowers/specs/2026-12-12-worker-overload-probe/real-a2/README.md`.

| 상황 | R24가 바란 것 | 나온 것 | 맞나 |
|---|---|---|---|
| ① `idle` | C인 초 0 | 0 (S도 0) | 맞다 |
| ② `half`(절반 부하) | C인 초 0 | 세 번 돌려 부하기마다 3초 · 1초 · 0초(넘은 초의 PC 전체 CPU 917–925‰) | **어긋난다** |
| ③ `ext` | 과부하 초 25 이상 · 모두 `other_programs` | 30 · 30줄 모두 `other_programs` | 맞다 |
| ④ `self` | 과부하 초 25 이상 · `load` 과반 | 29 · 116줄 모두 `load` | 맞다 |
| ⑤ `mem` | `memory` 구간 하나 이상 | 구간 하나(지연 379,779µs) | 맞다 |

- ②: 세 run 모두 PC 전체 CPU 중앙값이 838–840‰였고(A1은 826‰), 기준 900‰까지 60‰쯤 남은 자리에서 몇 초가 넘었다. 한 번은 그 초에 운영체제의 다른 프로세스(`PerfPowerService`)가 `ps` 표본에 나타났다 — 그것이 원인인지는 확인하지 못했고, 첫 run의 세 초는 무엇이 CPU를 썼는지 모른다. **상수·규칙은 고치지 않았다 — 사용자에게 보고했다.**
- 실행 중 값: `ext`에서 `overloaded` · `other_programs`, 부하기 하나를 `kill -STOP`한 run에서 5초쯤 뒤 그 부하기만 `silent`(나머지 셋은 아님), run 시작 직후 `pending`을 응답에서 봤다. 끝난 run에는 키가 없었다.

## 옛 부하기·옛 컨트롤러와 섞였을 때

| 조합 | 일어나는 일 |
|---|---|
| 새 부하기 + 새 컨트롤러 | 컨트롤러가 모든 새 run의 배정에 `wants_health = true`(`RunAssignment` 11번)를 싣고, 부하기는 등록 때 `reports_health = true`(`Register` 8번)를 보낸다. 상태 메시지가 간다. |
| 옛 부하기 + 새 컨트롤러 | 부하기는 `reports_health`를 보내지 않는다(거짓). `run_workers`에 `reports_health = 0` 줄만 생기고 초별 줄은 없다. 「측정하지 않음」과 「아직 안 옴」을 이 칸으로 가른다. |
| 새 부하기 + 옛 컨트롤러 | 옛 컨트롤러는 `wants_health`를 보내지 않는다(거짓). 부하기는 상태 메시지를 보내지 않는다 — 옛 컨트롤러가 모르는 메시지를 받는 일이 없다. |

풀 모드(`assign_pool_workers`)에서는 풀에 등록할 때 받은 `reports_health`를 풀 항목에서 읽어 구성원 줄에 적는다. 이때 풀 락을 짧게 잡는다(`pool_reports_health`, `runs` 락과 겹치지 않음).

## 빌드 확인 (spec R17)

2026-12-12, HEAD `5b6d4eb3`, 이 맥(aarch64-apple-darwin). 원본 정리: `.superpowers/sdd/2026-12-12-worker-overload-a1/task-7-results.md`.

| 무엇 | 명령 | 끝 줄 / 결과 |
|---|---|---|
| UI 번들 | `just ui-build` | `exit=0` |
| 워크스페이스 | `cargo build --workspace` | `Finished dev profile … in 6.17s` |
| 번들 컨트롤러 | `cargo build -p handicap-controller --features bundle --bin controller` | `Finished dev profile … in 24.24s` |
| 데스크톱 | `desktop/src-tauri`에서 `cargo build` | `Finished dev profile … in 40.18s` — `desktop/src-tauri/Cargo.lock`이 바뀜(커밋 대상) |
| TUI Linux(glibc 2.27) | `bash scripts/tui-linux-build.sh` (zig 0.17.1 · cargo-zigbuild 0.24.1) | `Finished release profile … in 47.15s` |
| TUI 게이트를 손으로 | `objdump -T`로 `GLIBC_x.y` 최댓값, `objdump -p`로 NEEDED | 최댓값 2.25(2.27 이하) · NEEDED = `libm.so.6` `libc.so.6` `ld-linux-x86-64.so.2` `libpthread.so.0` `libdl.so.2` |
| Windows 타깃 | 스크래치 크레이트(`sysinfo =0.36.1`, `system` 기능만, `edition = "2024"`)가 `crates/worker/src/health/sys.rs`를 `#[path]`로 불러오게 하고 `cargo check --target x86_64-pc-windows-msvc` | `Finished dev profile … in 6.60s` · 에러 0 · 경고 6(모두 쓰이지 않음) |

`sysinfo`가 끌고 온 의존(`cargo tree -p sysinfo [--target …]`): 맥 = `libc 0.2.186` · `memchr` · `objc2-core-foundation 0.3.2` · `objc2-io-kit 0.3.2` / Windows = `libc` · `memchr` · `ntapi 0.4.3` · `windows 0.61.3` / Linux = `libc` · `memchr`. 워크스페이스와 `desktop/src-tauri` 두 lockfile 모두에서 확인했다(`memchr`은 2.8.1 · 2.8.2).

**못 했다**:
- Windows에서의 실제 빌드·실행 — 워커 크레이트를 그 타깃으로 이 맥에서 빌드할 수 없다(`cargo check --target x86_64-pc-windows-msvc -p handicap-worker`가 `ring 0.17.14`의 C 빌드에서 `assert.h`를 못 찾아 멈춘다, 2026-12-12 실행). 위 Windows 확인은 **`sys.rs` 한 파일만** 그 타깃으로 본 것이라 spec R17이 말한 모듈 전체 + tokio보다 좁다(`health/mod.rs`는 `handicap_proto`를 써서 떼어 낼 수 없다. tokio가 그 타깃에서 빌드되는 것은 시험 측정 프로그램으로 2026-12-12에 확인했다).
- `bash scripts/tui-linux-gates.sh …` 스크립트 자체 — 이 맥에 `readelf`가 없어 `오류: readelf 없음 (binutils 필요)`, exit 2. 위 `objdump` 두 가지는 스크립트가 보는 것을 같은 식으로 읽은 것이지 스크립트를 돌린 것이 아니다. CI `linux-tui` 잡이 본다.

## 진짜 부하기로 잰 값 (spec R15·R16)

2026-12-12, 이 맥(논리 코어 12 · 메모리 51,539,607,552바이트 — `sysctl -n hw.logicalcpu hw.memsize`), 코드 `cfa9fa1c`의 release 빌드, 응답기 = `python3 .claude/skills/live-verify/responder.py <포트> 5`. 원본 CSV·스크립트·전체 글: `docs/superpowers/specs/2026-12-12-worker-overload-probe/real/README.md`(이 문서는 그 글을 되풀이하지 않는다). 아래 C·S·M은 spec §4.1의 기준값(C: PC 전체 CPU 900‰ 이상, S: 처리 지연 50,000µs 이상, M: 그 초 앞뒤 10초 스왑 변화 64MiB 이상)을 `real/conditions.py`(`python3 -I real/conditions.py`) 안에 상수로 옮겨 센 것이다. **제품 코드에는 판정 상수·판정 함수가 없다.**

### 상황

| 상황 | VU | think | 길이 | 응답기 | 부하기 수 | 함께 띄운 것 | 요청 수 · 오류 · RPS |
|---|---|---|---|---|---|---|---|
| `idle` | 2 | 200ms | 60초 | 1 | 1 | — | 576 · 0 · 9.599200066661112 |
| `half` | 750 | 없음 | 60초 | 4 | 3 | — | 8,337,963 · 22 · 138901.22942626773 |
| `ext` | 2 | 200ms | 60초 | 1 | 1 | `yes > /dev/null` 12개 | 572 · 0 · 9.5323800953238 |
| `self` | 1000 | 없음 | 60초 | 4 | 4 | — | 9,433,844 · 217 · 157149.53940464093 |
| `mem` | 2 | 200ms | 90초 | 1 | 1 | `mem_probe 44 5.2 15`(run 시작 10초 뒤) | 864 · 0 · 9.59946669629465 |
| `quiet300` | 2 | 200ms | 300초 | 1 | 1 | — | 2,876 · 0 · 9.586506891551808 |

### 조건이 참인 초 (`conditions.py` 출력)

| 상황 | 부하기 수 | 줄 수 | C인 줄 | S인 줄 | M인 줄 | 지연 중앙값(µs) | 지연 최대(µs) | 부하기 CPU 중앙값(‰) | 묶음 CPU 중앙값(‰) | PC 전체 CPU 중앙값(‰) | PC 전체 CPU 최소(‰) | PC 전체 CPU 최대(‰) | 스왑 최대−최소(바이트) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| ext | 1 | 60 | 60 | 0 | 0 | 5954 | 8208 | 0 | 0 | 978 | 970 | 994 | 0 |
| half | 3 | 180 | 0 | 0 | 0 | 1446 | 2258 | 151 | 453 | 826 | 803 | 851 | 0 |
| idle | 1 | 60 | 0 | 0 | 0 | 2802.5 | 6089 | 1 | 1 | 48 | 31 | 201 | 0 |
| mem | 1 | 90 | 0 | 1 | 30 | 3317.5 | 51796 | 0 | 0 | 227.5 | 32 | 535 | 6238306304 |
| quiet300 | 1 | 300 | 0 | 0 | 0 | 2895.5 | 9100 | 1 | 1 | 35 | 29 | 206 | 8388608 |
| self | 4 | 240 | 236 | 0 | 0 | 1420.5 | 7929 | 134 | 537 | 921 | 837 | 940 | 0 |

줄 수는 모든 상황에서 `부하기 수 × run 길이`와 같다(같은 초가 두 번 없다). `half`에는 CPU 두 칸이 빈 줄이 셋 있다(부하기 셋의 첫 줄).

### 계획과 다르게 한 것

1. `half`·`self`는 부하기 한 대로 조건에 닿지 못해 부하기 여러 대로 돌렸다(컨트롤러 `--worker-capacity-vus 250`). 부하기 프로세스 하나의 부하기 CPU는 VU 500 · 2000, 응답기 2 · 4개로 바꿔도 초별 중앙값 234–242‰에서 오르지 않았다(시험 run 셋 12초씩: VU 500·응답기 2 → 236‰ / VU 2000·응답기 2 → 234‰ / VU 1000·응답기 4 → 242‰, 그때 PC 전체 CPU 중앙값 482 · 479 · 516‰). 무엇이 한 프로세스를 그 값에 묶는지는 확인하지 못했다.
2. `mem`은 60초가 아니라 90초로 돌렸다(`mem_probe`가 run 시작 10초 뒤에 떠서 끝날 때까지 68초 걸림).
3. `mem`에서 스왑은 3GB보다 많이 늘었다: 2,361,851,904 → 최대 8,600,158,208바이트(차이 6,238,306,304바이트). 한도를 넘긴 까닭은 확인하지 못했다.

### 성능 (R16) — `python3 .claude/skills/perf-ab/perf_ab.py --base-ref master`

기준 `bf229a1aa609`(master) · 작업 `cfa9fa1c8d62`, VU 50 · 20초 · 6번, 지연 0 응답기.

- 기준 요청당 부하기 CPU 평균 26.66µs(최소 26.43 · 최대 26.89, 흔들림 1.7%), RPS 평균 104,917
- 작업 요청당 부하기 CPU 평균 26.56µs(최소 26.15 · 최대 26.84, 흔들림 2.6%), RPS 평균 104,734
- 스크립트의 판정: `ranges OVERLAP` — 변화 없음(측정 한계 ±2.6%). 차이 −0.4%는 결과로 쓰지 않는다.
- 측정 전 load 평균 7.24(직전 release 빌드의 여파라고 스크립트가 알림) · 뒤 5.48.
- 상태 재기를 켠 한가한 부하기의 CPU: `idle`·`quiet300` 모두 초별 중앙값 1‰(PC 전체 12코어에 대한 천분율).

### A2의 plan이 읽을 것

값은 고치지 않았다. spec §4.1의 틈과 맞대어 어긋나거나 좁은 곳(전체 글은 `real/README.md`):

1. **PC 전체 CPU가 꽉 찬 초와 아닌 초의 틈이 시험 측정보다 좁다.** 시험 측정(spec §2-1)은 꽉 찬 상황이 모두 97.6% 이상, 그 밖이 모두 80.0% 이하였다. 진짜 부하기에서는 `half`(C가 아니어야 하는 상황)가 803–851‰, `self`(꽉 채운 상황)가 837–940‰(중앙값 921‰)이다. `self`에서 900‰ 미만인 줄은 넷이고 모두 run의 첫 초다(839 · 837 · 837 · 840‰). 첫 초를 빼도 `half`의 최대 851‰과 기준 900‰ 사이는 49‰뿐이다. `ext`는 970–994‰로 시험 측정과 같다.
2. `self`의 PC 전체 CPU가 97.6%에 닿지 않는다(최대 940‰) — 응답기 넷과 부하기 넷이 같은 PC에서 돈다.
3. `half`에서 PC 전체 CPU가 80%를 넘는다(803–851‰) — 부하기 묶음 CPU는 453‰이고 응답기 넷이 나머지를 쓴다.
4. **「큰 멈춤」은 `mem`에서 한 줄뿐이고 기준 바로 위다**(51,796µs ≥ 50,000µs, run의 52번째 초). 시험 측정은 다섯 번 · 67.6–419.7ms였다. 스왑이 시작 값보다 64MiB 넘게 는 첫 줄은 58번째 초(멈춤의 6초 뒤). `mem`의 그 밖의 줄의 지연 최대는 10,000µs 미만이다.
5. 한가한 상황의 지연 최대는 6,089µs(`idle`) · 9,100µs(`quiet300`), S인 줄 0.
6. `quiet300`의 스왑 변화는 300초 동안 8,388,608바이트(줄어든 쪽), M인 줄 0.
7. `ext`에서 부하기 CPU 0‰, 지연 중앙값 5,954µs(`idle`은 2,802.5µs), 지연 최대 8,208µs.
8. 원인 가르기(`묶음 CPU × 2 ≥ PC 전체 CPU`)에 쓰일 값: `self` 묶음 537‰ · PC 전체 921‰(1074 ≥ 921) / `ext` 묶음 0‰ · PC 전체 978‰.

## 알려진 한계

spec §7을 옮긴다.

- **CPU 기준 900‰는 대상이 같은 PC에서 돌 때 여유가 좁다.** 과부하 쪽 여유는 7‰(A1 실측: 「스스로 과부하」의 첫 초를 뺀 최소 907‰)이고, 절반 부하 쪽에서는 A2 실측에서 세 번 가운데 두 번 1–3초가 기준을 넘었다(917–925‰, 위 「A2 실측」). 절반 부하에서도 「부하기 과부하」가 몇 초 잡힐 수 있다.
- 여러 대 run에서 한 대만 처음부터 상태를 못 보내면 그 부하기는 `silent`가 아니라 `pending`으로 보인다(첫 값 전에는 「값이 오지 않음」을 적용하지 않기로 했다).
- 기준 상수는 맥에서만 실측했다. **Windows·Linux에서는 실측하지 않았다** — 같은 상수를 쓰게 되면 「이 운영체제에서는 실측하지 않은 기준」이라고 적는다. `sysinfo`의 메모리·스왑 값이 Windows에서 같은 뜻인지는 확인하지 못했다.
- 쿠버네티스: 파드마다 호스트 이름이 달라 같은 노드의 파드가 한 묶음으로 안 묶인다. `sysinfo`는 노드 전체의 CPU를 읽으므로 CPU 한도에 걸린 파드는 「CPU가 꽉 참」에 닿지 않고 큰 멈춤만 잡힌다.
- 같은 PC에 옛 부하기와 새 부하기가 함께 있으면 옛 부하기의 CPU가 「다른 프로그램」으로 잡힌다.
- 데스크톱 앱의 「이 PC」 부하기는 컨트롤러와 같은 프로세스 안에서 돈다 — 그 부하기의 「부하기 CPU」·「부하기 메모리」에는 컨트롤러 몫이 들어간다.
- 같은 PC에서 대상 서버(또는 응답기)를 함께 돌리면 그 CPU는 「다른 프로그램」으로 잡힌다. 진짜 부하기 측정에서도 응답기가 같은 PC에서 돌아 `half`의 PC 전체 CPU가 절반 부하에서 803–851‰였다.
- 메모리가 모자라도 큰 멈춤(50ms 이상) 없이 처리량만 줄어드는 동안은 과부하로 잡히지 않는다(시험 측정에서 처리량 중앙값이 17–30% 낮았다).
- 한가한 PC에서도 큰 멈춤 한 초가 드물게 나올 수 있다(한가한 이 맥에서 OS 스레드가 101ms 늦게 깬 일 — `docs/superpowers/specs/2026-12-09-verify-stall-design.md` F13).
- 처리 지연 값에는 타이머 눈금이 들어 있어 한가할 때도 0이 아니다(`idle` 지연 중앙값 2,802.5µs).
- 부하기 PC의 시계가 컨트롤러 PC보다 늦으면 그 부하기의 줄이 기준점보다 앞선 것으로 읽혀 리포트에서 빠질 수 있다(다른 PC의 부하기).
- 1초보다 짧게 왔다 간 CPU 포화는 초 평균에 묻힌다.
- **이 맥에서 부하기 프로세스 하나의 부하기 CPU가 234–242‰를 넘지 않았다**(시험 run 셋, 위 「계획과 다르게 한 것」 1) — 원인은 확인하지 못했다.

## 아직 없는 것

조각 A1(재기·보내기·저장)과 A2(판정·API)까지다. 다음은 **없다**:

- 실행 화면의 「부하기 상태」 띠, 리포트의 「부하기 상태」 절 — 조각 B
- 계단 자동 정지·기존 「부하 생성기 포화」 진단에 반영, 인쇄·CSV/XLSX·비교 화면, TUI·에디터 test-run·운영 모니터 보드, 정답 서버로 틀어짐 재기, 응답 시간 그림 위 겹쳐 그리기 — 이번 묶음에서 하지 않기로 했다(spec §3).
