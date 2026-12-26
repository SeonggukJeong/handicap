# 측정 검증: 쓰는 법과 허용 폭의 근거

`handicap-verify`는 Handicap이 낸 숫자를 정답 서버가 직접 기록한 값과 항목마다 맞대어 「일치」·「불일치」·「실행 실패」로 판정하고, 결과 보고서(`report.html`)와 원자료(`raw.json`)를 쓴다. 이 문서는 (1) 무엇을 맞대는지, (2) 어떻게 돌리는지, (3) 허용 폭을 어떤 실측으로 정했는지, (4) 판정하지 않는 칸, (5) 허용 폭을 넘었을 때 할 일, (6) 릴리즈 때 할 일을 적는다. 설계는 `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`가 정본이고, 이 문서는 그 R19·R20·R27에 해당한다.

## 1. 무엇을 맞대는가

- 정답 서버(`127.0.0.1`에만 붙는 작은 HTTP 서버)가 요청마다 받은 시각, 응답 머리를 내보낸 시각, 본문을 다 보낸 시각을 기록한다. 부하기와 컨트롤러는 이 기록을 보지 않는다.
- Handicap은 같은 시험을 평소처럼 run으로 돌리고 리포트를 만든다. 검증 도구는 리포트의 요청 수·상태 코드 분포·오류 수·응답 시간 통계·본문 구간 시간·처리량을 정답 서버 기록에서 계산한 값과 맞댄다.
- 건수 항목(요청 수, 상태 코드별 수, 오류 수, 응답 시간 표본 수 등)은 허용 폭이 0이다. 하나라도 어긋나면 「불일치」다.
- 응답 시간은 두 기준으로 잰다. 모든 시험을 run 설정 `"latency_basis": "body"`(본문까지)로 돌린다(`crates/verify/src/cases.rs`).
  - **본문까지**: Handicap 값 = 리포트 요약의 `summary.stats`(요약·판정이 쓰는 값), 정답 = `t_last − t_read`(요청을 끝까지 읽은 시각 → 본문 마지막 조각을 내보내기 직전). 본문을 나눠 보내지 않는 응답은 헤더와 본문을 한 번에 쓰므로 `t_last = t_head`다. 행 이름 「본문까지 <통계>」.
  - **헤더까지**: Handicap 값 = 리포트 `latency_basis.steps[]`의 `header`, 정답 = `t_head − t_read`. 행 이름 「헤더까지 <통계>」. 이 칸의 허용 폭은 본문까지 기준을 들이기 전(`a_us`)과 같다.
  - 「본문까지 표본 수」·「헤더까지 표본 수」: `steps[].body.count`·`steps[].header.count`를 정답 표본 수와 맞댄다(차이 0). 「본문까지 스텝 통계 = 요약 통계」: `steps[].body`의 일곱 값과 `summary.stats`의 같은 값 가운데 다른 칸 수(기대값 0).
  - 리포트에 `latency_basis.steps`가 없거나 `selected`가 `body`가 아니면 그 시험은 「실행 실패」다.
  - 차이는 **Handicap 값 − 정답 값**이다. 정답 서버는 연결을 맺는 시간을 볼 수 없으므로 Handicap 값이 보통 더 크다. 본문까지 값에는 정답 서버가 시각을 적은 뒤 마지막 조각을 보내고 받는 시간이 Handicap 쪽에만 들어간다.
- 시험 묶음은 전체 판(시험 8개, 5번 실측에서 한 번에 216초)과 짧은 판(시험 3개, CI·커밋 게이트용)이다. 여기에 스텝이 여러 개인 구조 시험 여섯(`steps`·`loop`·`loop_while`·`branch`·`parallel`·`setup`)이 전체 판에, `steps`가 짧은 판에 더해졌다 — 시험 조건·맞대는 항목·허용 폭은 3절 끝의 「구조 시험(verify-structure)」에 있다. 더한 뒤 전체 판은 시험 14개·한 번에 341초, 짧은 판은 시험 4개다. 그 뒤 리다이렉트·부하기 여러 대 시험 셋(`redirect`·`fanout_rate`·`fanout_vu`)이 전체 판에, `fanout_vu`가 짧은 판에 더해졌다(3절 「리다이렉트·부하기 여러 대 시험」) — 전체 판은 시험 17개·한 번에 392초, 짧은 판은 시험 5개다. 그 뒤 초별 값·표준편차 시험 `spread`가 두 묶음에 더해졌다(3절 「초별 값·표준편차」) — 전체 판은 시험 18개·한 번에 414초, 짧은 판은 시험 6개다. 그 뒤 유지 구간 기준 시험 `steady`와 60초를 넘는 응답 시험 `over60`이 전체 판에 더해지고, 짧은 판의 `spread`가 `steady`로 바뀌었다(3절 「유지 구간 기준·60초를 넘는 응답」) — 전체 판은 시험 20개·한 번에 502초, 짧은 판은 시험 6개 그대로다. 그 뒤 시험마다 그 run의 `report.csv`를 받아 리포트와 맞대는 줄이 더해졌다(7절 「내보낸 파일」) — 시험 수는 그대로이고 전체 판은 875항목·한 번에 501초다. 그 뒤 같은 run의 `report.xlsx`를 받아 시트마다 맞대는 줄이 더해졌다(7절) — 전체 판은 986항목·한 번에 502초다.

## 2. 쓰는 법

### 띄우기 방식(기본)

저장소 루트에서 한 줄이다.

```
just verify-measurement
```

릴리즈 바이너리를 빌드한 뒤 컨트롤러와 워커를 직접 띄워 전체 판을 돌린다. 결과는 `verify-report/<UTC 날짜-시각>/`(`report.html`, `raw.json`)에 쓰인다. 뒤에 붙인 인자는 `handicap-verify`로 넘어간다.

```
just verify-measurement --out /tmp/내-결과           # 결과 폴더 지정
just verify-measurement --dump-requests              # 시험별 요청 기록(requests-<시험>.csv)도 씀
just verify-measurement --suite short                # 짧은 판(릴리즈 빌드로 돌린다. 짧은 판의 상수는 디버그 빌드로만 쟀고 릴리즈 빌드 값의 차이는 재지 않았다)
```

짧은 판을 CI와 같은 디버그 빌드로 돌릴 때:

```
cargo build -p handicap-controller -p handicap-worker -p handicap-verify
./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out /tmp/내-결과
```

종료 코드는 모든 항목이 「일치」일 때만 0이다(0이 아니면 보고서에서 어느 항목인지 본다).

### 붙기 방식(이미 돌고 있는 Handicap에 붙음)

```
./target/release/handicap-verify --controller http://127.0.0.1:<포트>
```

이 방식은 대상에 시나리오를 최대 23개, run을 최대 29개 만들고 지우지 않는다(전체 판 시험 24개에서 `fanout_vu`를 뺀 23개. 비교 시험 넷은 시나리오 하나에 run을 3·2·3·2개 만들고 그 시나리오를 고친다 — 시작할 때 안내 줄에 찍힌다). `fanout_vu`는 돌리지 않는다(대상의 설정을 바꿔야 하는 시험이라 「돌리지 않음」으로 적힌다 — 3절 「리다이렉트·부하기 여러 대 시험」). 붙기 방식에서 검증 도구는 대상의 설정을 바꾸지 않는다. `over60`은 대상의 run 감시 여유(`run_backstop_grace_seconds`)가 60초 이상일 때만 돌고, 대상에 만드는 run 하나가 61초 남짓 걸린다. `steady`는 대상의 부하기당 VU 수(`worker_capacity_vus`)가 20 이상일 때만 돌고 풀 모드 대상에서는 돌지 않는다. 두 시험은 돌리기 전에 대상의 설정을 읽기만 한다 — 조건에 못 미치면 「돌리지 않음」, 설정을 읽지 못하면 「실행 실패: 대상의 설정을 읽지 못함」이고 어느 쪽이든 run을 만들지 않는다.

조건과 버전:

- 정답 서버는 `127.0.0.1`에만 붙으므로 대상 Handicap의 부하기(워커)가 같은 PC에서 돌아야 한다. 「실행 실패: 부하기가 정답 서버에 닿지 않음」은 요청이 정답 서버에 하나도 닿지 않았을 때 나온다(`crates/verify/src/compare.rs`의 `compare_case` 첫머리 `log.records.is_empty()`). 부하의 일부만 닿으면(예: 이 PC의 부하기와 다른 PC의 부하기가 한 run을 나눠 맡는 경우) 건수 「불일치」가 나오고, 그 설정에서 건수 「불일치」는 Handicap 결함의 증거가 아니라 이 검사가 다루는 범위 밖의 설정이라는 뜻이다. 풀 run이 여러 부하기로 나뉘는지는 확인 못 함. 그러므로 부하기가 같은 PC에만 있는 Handicap에 붙거나 띄우기 방식을 쓴다.
- 포트 포워딩이나 SSH 터널로 다른 PC의 컨트롤러에 닿아 그 부하기가 다른 곳에서 도는 경우는 주소가 루프백이어도 이 검사의 범위 밖이며, 이때 첫 시험이 「부하기가 정답 서버에 닿지 않음」으로 끝나고 도구는 남은 시험을 돌리지 않는다. 이 멈춤은 첫 시험에만 걸리는 것이 아니다 — 어느 시험이든 그렇게 끝나면 그 뒤 시험은 「앞 시험에서 부하기가 정답 서버에 닿지 않아 돌리지 않음」으로 적힌다. 앞 시험들은 닿았는데 뒤의 한 시험만 닿지 않았다면 설정이 아니라 Handicap 쪽을 의심할 일이고, 묶음을 다시 돌려 같은 시험에서 되풀이되는지 본다(시험 하나만 고르는 옵션은 없다).
- 대상 Handicap이 0.20.0 미만이면 붙기를 거부하고 「Handicap <버전>은 지원하지 않음 (최소 0.20.0)」이라고 적는다(`crates/verify/src/driver.rs`의 `MIN_VERSION`). 0.19.0에 붙이면 진단 내보내기에 `attempted_per_sec`·`sent_ratio` 칸이 없어 멀쩡한 판도 「불일치」가 난다(짧은 판 412 / 428, 2026-12-26). 버전 글자가 `[0-9A-Za-z.+-]` 1–64자가 아니면 「버전 글자를 읽지 못함」으로 거부한다. 버전 검사를 지나도(예: 0.20.0이라고 답하는 다른 빌드) 응답 시간 기준(`latency_basis`)을 모르는 Handicap이면 시험이 「실행 실패」로 끝난다 — 리포트에 스텝별 두 기준 통계가 없으면 「리포트에 스텝별 두 기준 응답 시간(latency_basis.steps)이 없음」. 그런 Handicap은 run 설정의 이 칸을 무시한다 — 헤더까지로 돌고, 리포트에 `latency_basis` 블록이 없어 모든 시험이 「실행 실패」로 끝난다(`git grep -n deny_unknown_fields v0.18.0 -- crates/controller/src crates/engine/src`에 run 설정 형(`store/runs.rs`의 `Profile`·`api/runs.rs`의 `CreateRunRequest`)이 없다).

붙기 전에 하는 두 거부(어느 쪽이든 아무것도 만들지 않고 종료 코드 2):

- **이 PC가 아닌 주소**: `--controller`의 호스트가 루프백(`127.0.0.0/8`, `::1`, `localhost`)이 아니면 연결을 시도하기 전에 거부한다. 주소에 사용자 정보(`user:pass@`)가 있으면 플래그와 무관하게 거부하고 그 주소를 출력하지 않는다.
- **풀 모드 Handicap**: 버전을 확인한 뒤 `GET /api/pool/workers`의 `pool_mode`가 참이면 거부한다. 풀 모드의 run은 다른 PC의 부하기에 맡겨질 수 있고, 그 부하기는 이 PC의 정답 서버(`127.0.0.1`)에 닿지 못한다. 이 경로가 없으면(404) 풀 모드가 아닌 것으로 본다. 그 밖의 실패는 거부다.

두 거부를 끄는 플래그(`--controller`와 함께만 쓴다):

- `--allow-remote-controller`: 루프백이 아닌 주소도 받는다. 대상 컨트롤러가 다른 PC에 있어도 그 부하기가 이 PC의 `127.0.0.1`에 닿을 수는 없으므로, 쓸 만한 경우는 대상의 REST 주소가 루프백이 아닌 이름으로만 열려 있고 부하기는 이 PC에서 도는 구성뿐이다. 이 구성인지 확인하지 못했으면 쓰지 않는다.
- `--allow-pool`: 풀 모드 Handicap에도 붙는다. 이 PC의 부하기만 풀에 들어 있다고 확인했을 때만 쓴다. 다른 PC의 부하기가 run을 받으면 위의 「실행 실패」나 건수 「불일치」가 나고, 그 결과는 Handicap 결함의 증거가 아니다.
- 어느 플래그든 주면 시작할 때 「run이 다른 PC의 부하기에서 돌 수 있고, 그 run의 결과는 이 검사의 범위 밖」이라는 안내를 표준 오류에 적는다.

데스크톱 앱의 REST 주소 — 코드에서 확인한 사실만 적는다. 컨트롤러를 띄우는 역할은 둘이다.

- 로컬 역할(기본): 컨트롤러를 앱 안에서 띄우며 `InProcessConfig::default()`를 쓴다. REST는 `127.0.0.1` 포트 0(운영체제가 빈 포트를 고름)이다(`desktop/src-tauri/src/role.rs`의 `Role::Local` 분기, `crates/controller/src/in_process.rs`의 `Default`). 워커는 앱 자신을 하위 프로세스로 띄우는 방식(`InProcessWorkerMode::Subprocess`)이라 부하기가 같은 PC에 있다.
- 서버 역할: REST는 `127.0.0.1` 포트 0으로 묶고(`role.rs`의 `rest: SocketAddr::from(([127, 0, 0, 1], 0))`), 워커 연결 문(gRPC)만 `0.0.0.0`에 연다. 부하기는 풀 방식(`InProcessWorkerMode::Pool`)이다. 「이 PC도 부하 내기」(`desktop/src/role.html` 140줄)를 켠 경우에만 같은 PC의 부하기가 있고, 다른 PC의 부하기가 run을 받으면 위 조건의 「실행 실패」나 건수 「불일치」가 난다. 어느 부하기가 run을 받을지는 확인 못 함.
- 부하기 역할: 컨트롤러를 띄우지 않으므로 붙을 REST 주소가 없다(`Role::Worker` 분기).
- 컨트롤러를 띄우는 두 역할 모두 앱 창이 여는 주소는 `http://127.0.0.1:<그 포트>/`다(`desktop/src-tauri/src/launch.rs`의 `base_url`). 그래서 `--controller`에 넘길 주소는 `http://127.0.0.1:<포트>`이고, 포트는 실행마다 달라질 수 있다.
- 앱 화면에서 이 포트를 어디서 읽는지는 확인 못 함(앱 상태 응답의 `app_url`에 들어 있다는 것까지만 `desktop/src-tauri/src/commands.rs`에서 확인했다. 역할 화면 `desktop/src/role.html`은 `app_url`을 화면에 글자로 보이는 곳을 찾지 못했고 이동에만 쓴다).

## 3. 허용 폭의 근거

### 실측 조건

- 운영체제: macOS 27.2.1 (빌드 26B131), 칩 Apple M4 Pro, 논리 코어 12개.
- Handicap 버전: 0.18.0(`raw.json`의 `version`). 측정한 바이너리는 커밋 `59acea66`(허용 폭 표를 실측 상수로 바꾸기 직전 커밋)에서 빌드했다.
- 전체 판: `just verify-measurement --dump-requests --out /tmp/measurement-truth-full-<n>`을 n = 1..5로 5번(릴리즈 빌드). 한 번의 길이는 216초(보고서의 `elapsed_secs`).
- 짧은 판: `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out /tmp/measurement-truth-short-<n>`을 n = 1..10으로 10번(디버그 빌드 — CI와 같은 빌드).
- 차이를 모아 상수를 정하는 명령: `python3 scripts/measurement-tolerances.py /tmp/measurement-truth-full-{1,2,3,4,5}/raw.json`(짧은 판은 `--short`를 붙이고 `/tmp/measurement-truth-short-{1,2,3,4,5,6,7,8,9,10}/raw.json`). 위쪽을 판정하지 않는 칸(모든 `Max`, `timeout`·`conn_close` 전부)은 값 열에 「판정 안 함」이 나온다. 표준 라이브러리만 쓴다. 아래 한계(lower)를 깬 항목이나 건수 불일치·실행 실패가 있으면 표준 오류에 적고 종료 코드 1을 낸다.
- 실측하는 동안 다른 무거운 프로세스는 돌리지 않았다.
- 짧은 판의 허용 폭(`fixed`·`errors`의 `a_us(P50)`)도 이 조건, 즉 다른 무거운 프로세스가 없는 상태에서 잰 값이다. 커밋 게이트는 짧은 판 테스트(`crates/controller/tests/measurement_truth_test.rs`)를 나머지 테스트와 함께 돌리므로 CPU를 다른 테스트와 나누어 쓴다. 게이트 조건에서의 응답 시간 차이는 따로 재지 않았다(확인 못 함). 이 테스트를 넣은 뒤의 게이트 실행은 모두 통과했다.

### 규칙

- `a_us`(위쪽 여유, 시험·통계마다): 그 칸의 5번 중 최대 차이(Handicap 값 − 정답 값)의 3배를 100µs 단위로 올림, 최소 300. `errors`는 표본 셋(통과한 요청·실패한 요청·모든 요청)이 한 칸을 같이 쓰므로 셋 중 가장 큰 차이를 쓴다.
- `b_ms`(본문 구간, 양쪽): 본문 p50·p95·최대의 |차이| 최댓값의 3배를 올림, 최소 2.
- `rate_rel`(처리량, 상대 값): `|차이| ÷ 정답 값`의 최댓값의 3배를 소수 셋째 자리로 올림, 최소 0.005.
- 짧은 판 `a_us(P50)`(`fixed`·`errors`만): 10번 중 최대 차이의 10배를 1,000µs 단위로 올림. 전체 판보다 배수가 큰 것은 CI 러너의 흔들림을 흡수하기 위함이며, `fixed`는 160,000µs 미만이어야 한다(지연 20ms를 200ms로 재는 10배 결함을 잡기 위한 상한).
- 아래쪽 한계는 상수가 아니라 고정이다: 차이 ≥ −(정답 값 × 0.001 + 1)µs. 5번의 전체 판과 10번의 짧은 판 모두 이 한계를 깬 항목이 없었다(스크립트 종료 코드 0).

### 전체 판 5번의 결과

5번 모두 건수 항목이 전부 일치했고 실행 실패는 없었다. 응답 시간 항목의 「불일치」는 상수를 정하기 전의 임시 허용 폭 때문에 나온 것이다.

| 번호 | 길이(초) | 임시 허용 폭 때문에 불일치로 나온 항목 |
|---|---|---|
| 1 | 216 | 없음 |
| 2 | 216 | fixed p99 |
| 3 | 216 | fixed p99; errors 통과한 요청 p99; errors 모든 요청 p99 |
| 4 | 216 | fixed p99; slow_body 본문 최대 |
| 5 | 216 | fixed p99; errors 통과한 요청 p99; errors 모든 요청 p99 |

### 상수를 적용한 뒤 확인

상수를 코드에 넣은 뒤 `just verify-measurement --out /tmp/measurement-truth-confirm-<n>`을 n = 1..3으로 3번 돌렸다. 3번 모두 종료 코드 0, 「138 / 138 항목 일치, 실행 실패 0건」이었다(길이 219초·217초·217초).

### 정한 상수와 근거

`a_us`는 코드 표(`crates/verify/src/tolerance.rs`)에서 값이 있는 칸 전부(시험 6개 × 통계 6개 = 36칸)다. 아래 표의 「실측 최대 차이」가 5번 중 최대, 「정한 값」이 코드의 상수다.

| 상수 | 시험·통계 | 실측 최대 차이(µs) | 규칙 | 정한 값(µs) |
|---|---|---|---|---|
| a_us | fixed Min | 323 | 3배를 100µs 단위로 올림(최소 300) | 1000 |
| a_us | fixed Mean | 943 | 3배를 100µs 단위로 올림(최소 300) | 2900 |
| a_us | fixed P50 | 876 | 3배를 100µs 단위로 올림(최소 300) | 2700 |
| a_us | fixed P90 | 1393 | 3배를 100µs 단위로 올림(최소 300) | 4200 |
| a_us | fixed P95 | 1754 | 3배를 100µs 단위로 올림(최소 300) | 5300 |
| a_us | fixed P99 | 2958 | 3배를 100µs 단위로 올림(최소 300) | 8900 |
| a_us | mixed Min | 180 | 3배를 100µs 단위로 올림(최소 300) | 600 |
| a_us | mixed Mean | 414 | 3배를 100µs 단위로 올림(최소 300) | 1300 |
| a_us | mixed P50 | 460 | 3배를 100µs 단위로 올림(최소 300) | 1400 |
| a_us | mixed P90 | 409 | 3배를 100µs 단위로 올림(최소 300) | 1300 |
| a_us | mixed P95 | 423 | 3배를 100µs 단위로 올림(최소 300) | 1300 |
| a_us | mixed P99 | 540 | 3배를 100µs 단위로 올림(최소 300) | 1700 |
| a_us | errors Min | 253 | 3배를 100µs 단위로 올림(최소 300) | 800 |
| a_us | errors Mean | 740 | 3배를 100µs 단위로 올림(최소 300) | 2300 |
| a_us | errors P50 | 649 | 3배를 100µs 단위로 올림(최소 300) | 2000 |
| a_us | errors P90 | 1094 | 3배를 100µs 단위로 올림(최소 300) | 3300 |
| a_us | errors P95 | 1364 | 3배를 100µs 단위로 올림(최소 300) | 4100 |
| a_us | errors P99 | 2625 | 3배를 100µs 단위로 올림(최소 300) | 7900 |
| a_us | slow_body Min | 452 | 3배를 100µs 단위로 올림(최소 300) | 1400 |
| a_us | slow_body Mean | 961 | 3배를 100µs 단위로 올림(최소 300) | 2900 |
| a_us | slow_body P50 | 872 | 3배를 100µs 단위로 올림(최소 300) | 2700 |
| a_us | slow_body P90 | 1594 | 3배를 100µs 단위로 올림(최소 300) | 4800 |
| a_us | slow_body P95 | 1901 | 3배를 100µs 단위로 올림(최소 300) | 5800 |
| a_us | slow_body P99 | 3320 | 3배를 100µs 단위로 올림(최소 300) | 10000 |
| a_us | arrival Min | 259 | 3배를 100µs 단위로 올림(최소 300) | 800 |
| a_us | arrival Mean | 452 | 3배를 100µs 단위로 올림(최소 300) | 1400 |
| a_us | arrival P50 | 420 | 3배를 100µs 단위로 올림(최소 300) | 1300 |
| a_us | arrival P90 | 560 | 3배를 100µs 단위로 올림(최소 300) | 1700 |
| a_us | arrival P95 | 568 | 3배를 100µs 단위로 올림(최소 300) | 1800 |
| a_us | arrival P99 | 1474 | 3배를 100µs 단위로 올림(최소 300) | 4500 |
| a_us | submilli Min | 74 | 3배를 100µs 단위로 올림(최소 300) | 300 |
| a_us | submilli Mean | 311 | 3배를 100µs 단위로 올림(최소 300) | 1000 |
| a_us | submilli P50 | 247 | 3배를 100µs 단위로 올림(최소 300) | 800 |
| a_us | submilli P90 | 474 | 3배를 100µs 단위로 올림(최소 300) | 1500 |
| a_us | submilli P95 | 641 | 3배를 100µs 단위로 올림(최소 300) | 2000 |
| a_us | submilli P99 | 1522 | 3배를 100µs 단위로 올림(최소 300) | 4600 |

그 밖의 상수:

| 상수 | 측정 대상 | 실측 최대 | 규칙 | 정한 값 |
|---|---|---|---|---|
| b_ms | slow_body 본문 |차이|(p50·p95·최대 중 최대) | 6.372 ms | 3배 올림(최소 2) | 20 ms |
| rate_rel | arrival 초당 요청 수 상대 차이 | 13328781287407/20002667800477172 = 0.0006663501799039544 | 3배를 소수 셋째 자리로 올림(최소 0.005) | 0.005 |
| a_us(P50), 짧은 판 | fixed 짧은 판 10회 | 1530 µs | 10배를 1,000µs 단위로 올림 | 16000 µs |
| a_us(P50), 짧은 판 | errors 짧은 판 10회(표본 셋 중 최대) | 1316 µs | 10배를 1,000µs 단위로 올림 | 14000 µs |

기존 시험 8개 가운데 짧은 판에서 위쪽을 판정하는 칸은 `fixed`·`errors`의 p50뿐이고, 위 표의 마지막 두 줄이 그 상수다(뒤에 더한 `steps`·`fanout_vu`의 p50 상수는 각 절의 표에 있다). 아래 한계는 짧은 판에서도 모든 응답 시간 항목에 적용된다.

### 스크립트 출력 전체

전체 판 5번(`/tmp/measurement-truth-tolerances-full.tsv`의 내용). 차이는 Handicap 값 − 정답 값이고 단위는 「단위」 열을 따른다(`micros`는 마이크로초, `millis`는 밀리초, `per_sec`는 초당 요청 수, `count`는 건).

| 시험 | 항목 | 단위 | 실행 수 | 차이 최솟값 | 차이 최댓값 | 최대 |차이| |
|---|---|---|---|---|---|---|
| fixed | 요청 수 | count | 5 | 0 | 0 | 0 |
| fixed | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| fixed | 오류 수 | count | 5 | 0 | 0 | 0 |
| fixed | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| fixed | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| fixed | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| fixed | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| fixed | 최소 | micros | 5 | 211 | 323 | 323 |
| fixed | 평균 | micros | 5 | 683 | 943 | 943 |
| fixed | p50 | micros | 5 | 637 | 876 | 876 |
| fixed | p90 | micros | 5 | 979 | 1393 | 1393 |
| fixed | p95 | micros | 5 | 1177 | 1754 | 1754 |
| fixed | p99 | micros | 5 | 1893 | 2958 | 2958 |
| fixed | 최대 | micros | 5 | 1919 | 5713 | 5713 |
| mixed | 요청 수 | count | 5 | 0 | 0 | 0 |
| mixed | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| mixed | 오류 수 | count | 5 | 0 | 0 | 0 |
| mixed | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| mixed | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| mixed | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| mixed | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| mixed | 최소 | micros | 5 | 80 | 180 | 180 |
| mixed | 평균 | micros | 5 | 290 | 414 | 414 |
| mixed | p50 | micros | 5 | 220 | 460 | 460 |
| mixed | p90 | micros | 5 | 254 | 409 | 409 |
| mixed | p95 | micros | 5 | 297 | 423 | 423 |
| mixed | p99 | micros | 5 | 438 | 540 | 540 |
| mixed | 최대 | micros | 5 | 282 | 8001 | 8001 |
| errors | 요청 수 | count | 5 | 0 | 0 | 0 |
| errors | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| errors | 상태 코드 404 | count | 5 | 0 | 0 | 0 |
| errors | 상태 코드 500 | count | 5 | 0 | 0 | 0 |
| errors | 오류 수 | count | 5 | 0 | 0 | 0 |
| errors | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| errors | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| errors | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| errors | 통과한 요청 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 통과한 요청 최소 | micros | 5 | 115 | 190 | 190 |
| errors | 통과한 요청 평균 | micros | 5 | 329 | 740 | 740 |
| errors | 통과한 요청 p50 | micros | 5 | 303 | 649 | 649 |
| errors | 통과한 요청 p90 | micros | 5 | 464 | 1094 | 1094 |
| errors | 통과한 요청 p95 | micros | 5 | 555 | 1364 | 1364 |
| errors | 통과한 요청 p99 | micros | 5 | 1396 | 2625 | 2625 |
| errors | 통과한 요청 최대 | micros | 5 | 1600 | 4368 | 4368 |
| errors | 실패한 요청 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 실패한 요청 최소 | micros | 5 | 80 | 253 | 253 |
| errors | 실패한 요청 평균 | micros | 5 | 232 | 475 | 475 |
| errors | 실패한 요청 p50 | micros | 5 | 167 | 369 | 369 |
| errors | 실패한 요청 p90 | micros | 5 | 247 | 617 | 617 |
| errors | 실패한 요청 p95 | micros | 5 | 261 | 874 | 874 |
| errors | 실패한 요청 p99 | micros | 5 | 695 | 1795 | 1795 |
| errors | 실패한 요청 최대 | micros | 5 | 386 | 2492 | 2492 |
| errors | 모든 요청 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 모든 요청 최소 | micros | 5 | 80 | 253 | 253 |
| errors | 모든 요청 평균 | micros | 5 | 320 | 713 | 713 |
| errors | 모든 요청 p50 | micros | 5 | 302 | 637 | 637 |
| errors | 모든 요청 p90 | micros | 5 | 451 | 1075 | 1075 |
| errors | 모든 요청 p95 | micros | 5 | 565 | 1301 | 1301 |
| errors | 모든 요청 p99 | micros | 5 | 1286 | 2555 | 2555 |
| errors | 모든 요청 최대 | micros | 5 | 1600 | 4368 | 4368 |
| slow_body | 요청 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| slow_body | 오류 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| slow_body | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 본문 구간 요청 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 최소 | micros | 5 | 100 | 452 | 452 |
| slow_body | 평균 | micros | 5 | 463 | 961 | 961 |
| slow_body | p50 | micros | 5 | 307 | 872 | 872 |
| slow_body | p90 | micros | 5 | 762 | 1594 | 1594 |
| slow_body | p95 | micros | 5 | 1179 | 1901 | 1901 |
| slow_body | p99 | micros | 5 | 1406 | 3320 | 3320 |
| slow_body | 최대 | micros | 5 | 1093 | 4092 | 4092 |
| slow_body | 본문 p50 | millis | 5 | -0.29 | 0.878 | 0.878 |
| slow_body | 본문 p95 | millis | 5 | 0.936 | 1.909 | 1.909 |
| slow_body | 본문 최대 | millis | 5 | 1.995 | 6.372 | 6.372 |
| arrival | 요청 수 | count | 5 | 0 | 0 | 0 |
| arrival | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| arrival | 오류 수 | count | 5 | 0 | 0 | 0 |
| arrival | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| arrival | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| arrival | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| arrival | 보내지 못한 도착 | count | 5 | 0 | 0 | 0 |
| arrival | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| arrival | 최소 | micros | 5 | 157 | 259 | 259 |
| arrival | 평균 | micros | 5 | 367 | 452 | 452 |
| arrival | p50 | micros | 5 | 379 | 420 | 420 |
| arrival | p90 | micros | 5 | 431 | 560 | 560 |
| arrival | p95 | micros | 5 | 469 | 568 | 568 |
| arrival | p99 | micros | 5 | 557 | 1474 | 1474 |
| arrival | 최대 | micros | 5 | 454 | 3438 | 3438 |
| arrival | 초당 요청 수 | per_sec | 5 | -0.13328781287407 | -0.10008810010265 | 0.13328781287407 |
| submilli | 요청 수 | count | 5 | 0 | 0 | 0 |
| submilli | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| submilli | 오류 수 | count | 5 | 0 | 0 | 0 |
| submilli | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| submilli | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| submilli | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| submilli | 보내지 못한 도착 | count | 5 | 0 | 0 | 0 |
| submilli | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| submilli | 최소 | micros | 5 | 55 | 74 | 74 |
| submilli | 평균 | micros | 5 | 270 | 311 | 311 |
| submilli | p50 | micros | 5 | 228 | 247 | 247 |
| submilli | p90 | micros | 5 | 406 | 474 | 474 |
| submilli | p95 | micros | 5 | 506 | 641 | 641 |
| submilli | p99 | micros | 5 | 891 | 1522 | 1522 |
| submilli | 최대 | micros | 5 | 6907 | 16299 | 16299 |
| timeout | 요청 수 | count | 5 | 0 | 0 | 0 |
| timeout | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| timeout | 응답 없음(상태 0) | count | 5 | 0 | 0 | 0 |
| timeout | 오류 수 | count | 5 | 0 | 0 | 0 |
| timeout | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| timeout | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| timeout | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| timeout | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| timeout | 최소 | micros | 5 | 164 | 283 | 283 |
| timeout | 평균 | micros | 5 | 396 | 504 | 504 |
| timeout | p50 | micros | 5 | 281 | 363 | 363 |
| timeout | p90 | micros | 5 | 575 | 814 | 814 |
| timeout | p95 | micros | 5 | 707 | 974 | 974 |
| timeout | p99 | micros | 5 | 1021 | 1762 | 1762 |
| timeout | 최대 | micros | 5 | 364 | 5411 | 5411 |
| conn_close | 요청 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 상태 코드 200 | count | 5 | 0 | 0 | 0 |
| conn_close | 오류 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 본문 도중 끊김 | count | 5 | 0 | 0 | 0 |
| conn_close | 상태 코드 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 초별 합계 = 요청 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 응답 시간 표본 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 최소 | micros | 5 | 417 | 527 | 527 |
| conn_close | 평균 | micros | 5 | 742 | 974 | 974 |
| conn_close | p50 | micros | 5 | 603 | 791 | 791 |
| conn_close | p90 | micros | 5 | 1060 | 1388 | 1388 |
| conn_close | p95 | micros | 5 | 1214 | 1584 | 1584 |
| conn_close | p99 | micros | 5 | 1690 | 2784 | 2784 |
| conn_close | 최대 | micros | 5 | 1276 | 11845 | 11845 |

상수 도출 표(위 표의 전체 판 원본, 판정하지 않는 칸 포함):

| 상수 | 시험·통계 | 단위 | 실측 최대 차이 | 규칙 | 값 |
|---|---|---|---|---|---|
| a_us | arrival Min | micros | 259 | 3배를 100µs 단위 올림(최소 300) | 800 |
| a_us | arrival Mean | micros | 452 | 3배를 100µs 단위 올림(최소 300) | 1400 |
| a_us | arrival P50 | micros | 420 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us | arrival P90 | micros | 560 | 3배를 100µs 단위 올림(최소 300) | 1700 |
| a_us | arrival P95 | micros | 568 | 3배를 100µs 단위 올림(최소 300) | 1800 |
| a_us | arrival P99 | micros | 1474 | 3배를 100µs 단위 올림(최소 300) | 4500 |
| a_us | arrival Max | micros | 3438 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close Min | micros | 527 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close Mean | micros | 974 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close P50 | micros | 791 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close P90 | micros | 1388 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close P95 | micros | 1584 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close P99 | micros | 2784 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | conn_close Max | micros | 11845 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | errors Min | micros | 253 | 3배를 100µs 단위 올림(최소 300) | 800 |
| a_us | errors Mean | micros | 740 | 3배를 100µs 단위 올림(최소 300) | 2300 |
| a_us | errors P50 | micros | 649 | 3배를 100µs 단위 올림(최소 300) | 2000 |
| a_us | errors P90 | micros | 1094 | 3배를 100µs 단위 올림(최소 300) | 3300 |
| a_us | errors P95 | micros | 1364 | 3배를 100µs 단위 올림(최소 300) | 4100 |
| a_us | errors P99 | micros | 2625 | 3배를 100µs 단위 올림(최소 300) | 7900 |
| a_us | errors Max | micros | 4368 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | fixed Min | micros | 323 | 3배를 100µs 단위 올림(최소 300) | 1000 |
| a_us | fixed Mean | micros | 943 | 3배를 100µs 단위 올림(최소 300) | 2900 |
| a_us | fixed P50 | micros | 876 | 3배를 100µs 단위 올림(최소 300) | 2700 |
| a_us | fixed P90 | micros | 1393 | 3배를 100µs 단위 올림(최소 300) | 4200 |
| a_us | fixed P95 | micros | 1754 | 3배를 100µs 단위 올림(최소 300) | 5300 |
| a_us | fixed P99 | micros | 2958 | 3배를 100µs 단위 올림(최소 300) | 8900 |
| a_us | fixed Max | micros | 5713 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | mixed Min | micros | 180 | 3배를 100µs 단위 올림(최소 300) | 600 |
| a_us | mixed Mean | micros | 414 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us | mixed P50 | micros | 460 | 3배를 100µs 단위 올림(최소 300) | 1400 |
| a_us | mixed P90 | micros | 409 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us | mixed P95 | micros | 423 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us | mixed P99 | micros | 540 | 3배를 100µs 단위 올림(최소 300) | 1700 |
| a_us | mixed Max | micros | 8001 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | slow_body Min | micros | 452 | 3배를 100µs 단위 올림(최소 300) | 1400 |
| a_us | slow_body Mean | micros | 961 | 3배를 100µs 단위 올림(최소 300) | 2900 |
| a_us | slow_body P50 | micros | 872 | 3배를 100µs 단위 올림(최소 300) | 2700 |
| a_us | slow_body P90 | micros | 1594 | 3배를 100µs 단위 올림(최소 300) | 4800 |
| a_us | slow_body P95 | micros | 1901 | 3배를 100µs 단위 올림(최소 300) | 5800 |
| a_us | slow_body P99 | micros | 3320 | 3배를 100µs 단위 올림(최소 300) | 10000 |
| a_us | slow_body Max | micros | 4092 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | submilli Min | micros | 74 | 3배를 100µs 단위 올림(최소 300) | 300 |
| a_us | submilli Mean | micros | 311 | 3배를 100µs 단위 올림(최소 300) | 1000 |
| a_us | submilli P50 | micros | 247 | 3배를 100µs 단위 올림(최소 300) | 800 |
| a_us | submilli P90 | micros | 474 | 3배를 100µs 단위 올림(최소 300) | 1500 |
| a_us | submilli P95 | micros | 641 | 3배를 100µs 단위 올림(최소 300) | 2000 |
| a_us | submilli P99 | micros | 1522 | 3배를 100µs 단위 올림(최소 300) | 4600 |
| a_us | submilli Max | micros | 16299 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout Min | micros | 283 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout Mean | micros | 504 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout P50 | micros | 363 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout P90 | micros | 814 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout P95 | micros | 974 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout P99 | micros | 1762 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us | timeout Max | micros | 5411 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| b_ms | 본문 |차이| | millis | 6.372 | 3배 올림(최소 2) | 20 |
| rate_rel | 초당 요청 수 상대 차이 | 비율 | 13328781287407/20002667800477172 = 0.0006663501799039544 | 3배를 소수 셋째 자리로 올림(최소 0.005) | 0.005 |

짧은 판 10번(`/tmp/measurement-truth-tolerances-short.tsv`의 내용).

| 시험 | 항목 | 단위 | 실행 수 | 차이 최솟값 | 차이 최댓값 | 최대 |차이| |
|---|---|---|---|---|---|---|
| fixed | 요청 수 | count | 10 | 0 | 0 | 0 |
| fixed | 상태 코드 200 | count | 10 | 0 | 0 | 0 |
| fixed | 오류 수 | count | 10 | 0 | 0 | 0 |
| fixed | 본문 도중 끊김 | count | 10 | 0 | 0 | 0 |
| fixed | 상태 코드 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| fixed | 초별 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| fixed | 응답 시간 표본 수 | count | 10 | 0 | 0 | 0 |
| fixed | 최소 | micros | 10 | 660 | 1227 | 1227 |
| fixed | 평균 | micros | 10 | 1357 | 1639 | 1639 |
| fixed | p50 | micros | 10 | 1289 | 1530 | 1530 |
| fixed | p90 | micros | 10 | 1785 | 2367 | 2367 |
| fixed | p95 | micros | 10 | 1982 | 2960 | 2960 |
| fixed | p99 | micros | 10 | 2343 | 6551 | 6551 |
| fixed | 최대 | micros | 10 | 1812 | 8333 | 8333 |
| errors | 요청 수 | count | 10 | 0 | 0 | 0 |
| errors | 상태 코드 200 | count | 10 | 0 | 0 | 0 |
| errors | 상태 코드 404 | count | 10 | 0 | 0 | 0 |
| errors | 상태 코드 500 | count | 10 | 0 | 0 | 0 |
| errors | 오류 수 | count | 10 | 0 | 0 | 0 |
| errors | 본문 도중 끊김 | count | 10 | 0 | 0 | 0 |
| errors | 상태 코드 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| errors | 초별 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| errors | 통과한 요청 응답 시간 표본 수 | count | 10 | 0 | 0 | 0 |
| errors | 통과한 요청 최소 | micros | 10 | 307 | 785 | 785 |
| errors | 통과한 요청 평균 | micros | 10 | 1173 | 1333 | 1333 |
| errors | 통과한 요청 p50 | micros | 10 | 1092 | 1316 | 1316 |
| errors | 통과한 요청 p90 | micros | 10 | 1387 | 1781 | 1781 |
| errors | 통과한 요청 p95 | micros | 10 | 1491 | 2354 | 2354 |
| errors | 통과한 요청 p99 | micros | 10 | 2034 | 9058 | 9058 |
| errors | 통과한 요청 최대 | micros | 10 | 1685 | 9091 | 9091 |
| errors | 실패한 요청 응답 시간 표본 수 | count | 10 | 0 | 0 | 0 |
| errors | 실패한 요청 최소 | micros | 10 | 300 | 986 | 986 |
| errors | 실패한 요청 평균 | micros | 10 | 856 | 1242 | 1242 |
| errors | 실패한 요청 p50 | micros | 10 | 691 | 978 | 978 |
| errors | 실패한 요청 p90 | micros | 10 | 953 | 2305 | 2305 |
| errors | 실패한 요청 p95 | micros | 10 | 1129 | 2881 | 2881 |
| errors | 실패한 요청 p99 | micros | 10 | 1287 | 4475 | 4475 |
| errors | 실패한 요청 최대 | micros | 10 | 1287 | 4475 | 4475 |
| errors | 모든 요청 응답 시간 표본 수 | count | 10 | 0 | 0 | 0 |
| errors | 모든 요청 최소 | micros | 10 | 300 | 986 | 986 |
| errors | 모든 요청 평균 | micros | 10 | 1152 | 1313 | 1313 |
| errors | 모든 요청 p50 | micros | 10 | 1076 | 1299 | 1299 |
| errors | 모든 요청 p90 | micros | 10 | 1364 | 1757 | 1757 |
| errors | 모든 요청 p95 | micros | 10 | 1457 | 2277 | 2277 |
| errors | 모든 요청 p99 | micros | 10 | 2034 | 9058 | 9058 |
| errors | 모든 요청 최대 | micros | 10 | 1685 | 9091 | 9091 |
| timeout | 요청 수 | count | 10 | 0 | 0 | 0 |
| timeout | 상태 코드 200 | count | 10 | 0 | 0 | 0 |
| timeout | 응답 없음(상태 0) | count | 10 | 0 | 0 | 0 |
| timeout | 오류 수 | count | 10 | 0 | 0 | 0 |
| timeout | 본문 도중 끊김 | count | 10 | 0 | 0 | 0 |
| timeout | 상태 코드 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| timeout | 초별 합계 = 요청 수 | count | 10 | 0 | 0 | 0 |
| timeout | 응답 시간 표본 수 | count | 10 | 0 | 0 | 0 |
| timeout | 최소 | micros | 10 | 460 | 1003 | 1003 |
| timeout | 평균 | micros | 10 | 831 | 1134 | 1134 |
| timeout | p50 | micros | 10 | 472 | 831 | 831 |
| timeout | p90 | micros | 10 | 1318 | 1801 | 1801 |
| timeout | p95 | micros | 10 | 1450 | 2751 | 2751 |
| timeout | p99 | micros | 10 | 957 | 4491 | 4491 |
| timeout | 최대 | micros | 10 | 1067 | 4365 | 4365 |

| 상수 | 시험·통계 | 단위 | 실측 최대 차이 | 규칙 | 값 |
|---|---|---|---|---|---|
| a_us(P50) | errors P50 | micros | 1316 | 10배를 1000µs 단위 올림 | 14000 |
| a_us(P50) | fixed P50 | micros | 1530 | 10배를 1000µs 단위 올림 | 16000 |

### 어느 칸의 A가 연결을 맺는 시간을 품는가

새 연결로 나간 요청은 Handicap 값에 연결을 맺는 시간이 들어가고 정답 서버는 그 시간을 볼 수 없다(spec R13). 5번의 전체 판에서 정답 서버가 센 「그 연결의 첫 요청」 수 k와 응답한 요청 수 n은 다음과 같다(5번 중 n의 범위).

| 시험 | k | n |
|---|---|---|
| fixed | 20 | 26121–26540 |
| mixed | 20 | 19274–19367 |
| errors | 20 | 20246–20668 |
| slow_body | 10 | 1010–1020 |
| arrival | 20 | 6000 |
| submilli | 20 | 10000 |
| timeout | 288 | 2575–2579 |
| conn_close | 2588–2674 | k = n |

- 위쪽을 판정하는 칸(표의 36칸)의 A는 모두 이런 k건이 섞인 실측에서 나온 값이므로, 그 요청들이 만든 몫을 포함한다. 새 연결 요청은 어느 백분위 칸의 위쪽 꼬리에도 들 수 있고(어느 칸에 실제로 들었는지는 재지 않았다: 확인 못 함)(예: `fixed`는 5번 중 응답 시간 표본 수 n이 26121–26540이고, 상위 1%는 n − ⌈0.99 × n⌉ + 1건으로 계산하면 262–266건이다. 그 안에 첫 요청 20건이 들 수 있다), 평균에는 k ÷ n만큼 연결 시간이 평균에 섞인다. 최소·p50은 새 연결 요청이 순위를 좌우하지 않는다고 설계했으나 이를 따로 재지는 않았다.
- 연결을 맺는 시간 자체의 크기는 따로 재지 않았다(확인 못 함). 위 A들은 연결 시간이 얼마인지가 아니라 「이 시험의 k건을 포함한 상태에서 5번 나온 최대 차이의 3배」라는 사실만 말한다.
- 판정을 건너뛰는 칸(백분위 q가 k ÷ n ≥ (1 − q) ÷ 2인 경우)은 실행 때마다 코드가 정한다. 5번의 전체 판에서 이 규칙에 걸린 칸은 `slow_body`의 p99뿐이었다(k = 10, n = 1010–1020). 이 칸도 상수 값은 정해 두었다(`slow_body P99` = 10000µs).

### 본문까지 기준의 허용 폭(body-timing)

모든 시험을 `"latency_basis": "body"`로 돌리게 바꾸면서 「본문까지 <통계>」 행이 새로 생겼다. 이 행의 위쪽 여유(`a_us_body`, 코드 `crates/verify/src/tolerance.rs`의 `full_body_a_us`·`short_body_p50_a_us`)를 위와 같은 규칙으로 정했다. 「헤더까지 <통계>」 행의 상수(`a_us`)와 `b_ms`·`rate_rel`·짧은 판 `a_us(P50)`은 바꾸지 않았다.

실측 조건:

- 운영체제·칩·코어 수는 위 「실측 조건」과 같다. Handicap 버전 0.18.0, 바이너리는 브랜치 `worktree-body-timing`의 커밋 `f636600c` 위에 이 변경(상수 표는 비어 있어 본문까지 행의 위쪽은 판정하지 않는 상태)을 얹어 빌드했다.
- 전체 판: `just verify-measurement --dump-requests --out <스크래치 폴더>/bt-full-<n>`을 n = 1..5로 5번(릴리즈 빌드). 5번 모두 길이 216초, 「238 / 238 항목 일치, 실행 실패 0건」, 종료 코드 0.
- 짧은 판: `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/bt-short-<n>`을 n = 1..10으로 10번(디버그 빌드). 10번 모두 「111 / 111 항목 일치, 실행 실패 0건」, 종료 코드 0.
- 상수를 내는 명령: `python3 scripts/measurement-tolerances.py <스크래치 폴더>/bt-full-{1,2,3,4,5}/raw.json`(짧은 판은 `--short`와 `bt-short-{1,...,10}/raw.json`). 두 명령 모두 종료 코드 0(아래 한계를 깬 항목·건수 불일치·실행 실패 없음). 스크립트는 「본문까지 <통계>」를 `a_us_body`로, 「헤더까지 <통계>」와 기준 이름이 없는 옛 라벨을 `a_us`로 모은다.
- 실측하는 동안 다른 무거운 프로세스는 돌리지 않았다.

규칙은 헤더까지와 같다: 전체 판은 5번 중 최대 차이의 3배를 100µs 단위로 올림(최소 300), 짧은 판은 10번 중 최대 차이의 10배를 1,000µs 단위로 올림(`fixed`·`errors`의 p50만). 판정하지 않는 칸(모든 `Max`, `timeout`·`conn_close` 전부, 새 연결 요청이 몰린 백분위 칸)도 헤더까지와 같다.

정한 값:

| 시험 | 최소 | 평균 | p50 | p90 | p95 | p99 |
|---|---|---|---|---|---|---|
| fixed | 1200 | 3100 | 2900 | 4700 | 5900 | 8700 |
| mixed | 600 | 1200 | 1500 | 1300 | 1400 | 1800 |
| errors | 800 | 2400 | 2200 | 3500 | 4500 | 8000 |
| slow_body | 3900 | 6300 | 6500 | 9000 | 10600 | 14400 |
| arrival | 900 | 1400 | 1300 | 1500 | 1600 | 4200 |
| submilli | 300 | 900 | 800 | 1300 | 1800 | 4300 |

짧은 판 `a_us_body(P50)`: `fixed` 17000µs(10번 중 최대 차이 1618µs), `errors` 14000µs(표본 셋 중 최대 1315µs). `fixed`는 160,000µs 미만이다.

`slow_body`의 본문까지 칸이 다른 시험보다 큰 것은 정답 서버가 마지막 조각을 쓰기 직전에 시각을 적고 그 조각을 보내고 받는 시간이 Handicap 값에만 들어가는 것과 맞는다(p50 차이 5번 범위: 본문까지 1767–2142µs, 헤더까지 566–868µs). 이 원인을 따로 재지는 않았다(확인 못 함). 본문이 0바이트인 시험은 본문까지 차이가 헤더까지 차이와 거의 같다(예: `fixed` p50 956µs ↔ 924µs).

헤더까지 칸은 이 5번에서 모두 지금 상수 안이었다(A 대비 최대 43.6%, `slow_body` Min). 두 기준 건수 행(「본문까지 표본 수」·「헤더까지 표본 수」)과 「본문까지 스텝 통계 = 요약 통계」는 전체 판 5번·짧은 판 10번 모두 차이 0이었다.

상수를 넣은 뒤 확인: `just verify-measurement --out <스크래치 폴더>/bt-confirm-<n>`을 n = 1..3으로 3번 돌렸다. 3번 모두 종료 코드 0, 「238 / 238 항목 일치, 실행 실패 0건」이었다(길이 216초·216초·216초). 1번 결과를 `docs/measurement/2026-11-30-macos-body/`에 두었다.

본문까지 상수 도출(전체 판 5번, 판정하지 않는 칸 포함):

| 상수 | 시험·통계 | 단위 | 실측 최대 차이 | 규칙 | 값 |
|---|---|---|---|---|---|
| a_us_body | arrival Min | micros | 271 | 3배를 100µs 단위 올림(최소 300) | 900 |
| a_us_body | arrival Mean | micros | 434 | 3배를 100µs 단위 올림(최소 300) | 1400 |
| a_us_body | arrival P50 | micros | 411 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us_body | arrival P90 | micros | 496 | 3배를 100µs 단위 올림(최소 300) | 1500 |
| a_us_body | arrival P95 | micros | 522 | 3배를 100µs 단위 올림(최소 300) | 1600 |
| a_us_body | arrival P99 | micros | 1392 | 3배를 100µs 단위 올림(최소 300) | 4200 |
| a_us_body | arrival Max | micros | 8562 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close Min | micros | 759 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close Mean | micros | 993 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close P50 | micros | 792 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close P90 | micros | 1565 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close P95 | micros | 1859 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close P99 | micros | 2442 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | conn_close Max | micros | 10565 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | errors Min | micros | 252 | 3배를 100µs 단위 올림(최소 300) | 800 |
| a_us_body | errors Mean | micros | 777 | 3배를 100µs 단위 올림(최소 300) | 2400 |
| a_us_body | errors P50 | micros | 711 | 3배를 100µs 단위 올림(최소 300) | 2200 |
| a_us_body | errors P90 | micros | 1148 | 3배를 100µs 단위 올림(최소 300) | 3500 |
| a_us_body | errors P95 | micros | 1487 | 3배를 100µs 단위 올림(최소 300) | 4500 |
| a_us_body | errors P99 | micros | 2648 | 3배를 100µs 단위 올림(최소 300) | 8000 |
| a_us_body | errors Max | micros | 11247 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | fixed Min | micros | 391 | 3배를 100µs 단위 올림(최소 300) | 1200 |
| a_us_body | fixed Mean | micros | 1008 | 3배를 100µs 단위 올림(최소 300) | 3100 |
| a_us_body | fixed P50 | micros | 956 | 3배를 100µs 단위 올림(최소 300) | 2900 |
| a_us_body | fixed P90 | micros | 1563 | 3배를 100µs 단위 올림(최소 300) | 4700 |
| a_us_body | fixed P95 | micros | 1947 | 3배를 100µs 단위 올림(최소 300) | 5900 |
| a_us_body | fixed P99 | micros | 2878 | 3배를 100µs 단위 올림(최소 300) | 8700 |
| a_us_body | fixed Max | micros | 8814 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | mixed Min | micros | 182 | 3배를 100µs 단위 올림(최소 300) | 600 |
| a_us_body | mixed Mean | micros | 397 | 3배를 100µs 단위 올림(최소 300) | 1200 |
| a_us_body | mixed P50 | micros | 476 | 3배를 100µs 단위 올림(최소 300) | 1500 |
| a_us_body | mixed P90 | micros | 412 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us_body | mixed P95 | micros | 449 | 3배를 100µs 단위 올림(최소 300) | 1400 |
| a_us_body | mixed P99 | micros | 568 | 3배를 100µs 단위 올림(최소 300) | 1800 |
| a_us_body | mixed Max | micros | 2122 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | slow_body Min | micros | 1293 | 3배를 100µs 단위 올림(최소 300) | 3900 |
| a_us_body | slow_body Mean | micros | 2089 | 3배를 100µs 단위 올림(최소 300) | 6300 |
| a_us_body | slow_body P50 | micros | 2142 | 3배를 100µs 단위 올림(최소 300) | 6500 |
| a_us_body | slow_body P90 | micros | 2990 | 3배를 100µs 단위 올림(최소 300) | 9000 |
| a_us_body | slow_body P95 | micros | 3505 | 3배를 100µs 단위 올림(최소 300) | 10600 |
| a_us_body | slow_body P99 | micros | 4770 | 3배를 100µs 단위 올림(최소 300) | 14400 |
| a_us_body | slow_body Max | micros | 7407 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | submilli Min | micros | 71 | 3배를 100µs 단위 올림(최소 300) | 300 |
| a_us_body | submilli Mean | micros | 284 | 3배를 100µs 단위 올림(최소 300) | 900 |
| a_us_body | submilli P50 | micros | 259 | 3배를 100µs 단위 올림(최소 300) | 800 |
| a_us_body | submilli P90 | micros | 427 | 3배를 100µs 단위 올림(최소 300) | 1300 |
| a_us_body | submilli P95 | micros | 576 | 3배를 100µs 단위 올림(최소 300) | 1800 |
| a_us_body | submilli P99 | micros | 1414 | 3배를 100µs 단위 올림(최소 300) | 4300 |
| a_us_body | submilli Max | micros | 10736 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout Min | micros | 339 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout Mean | micros | 531 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout P50 | micros | 367 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout P90 | micros | 828 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout P95 | micros | 1012 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout P99 | micros | 1482 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |
| a_us_body | timeout Max | micros | 3131 | 3배를 100µs 단위 올림(최소 300) | 판정 안 함 |

헤더까지 칸(지금 상수 그대로)의 이번 5번 최대 차이와 지금 상수:

| 시험·통계 | 이번 5번 최대 차이(µs) | 지금 상수 A(µs) | A 대비 |
|---|---|---|---|
| arrival Min | 271 | 800 | 33.9% |
| arrival Mean | 426 | 1400 | 30.4% |
| arrival P50 | 403 | 1300 | 31.0% |
| arrival P90 | 488 | 1700 | 28.7% |
| arrival P95 | 514 | 1800 | 28.6% |
| arrival P99 | 1392 | 4500 | 30.9% |
| errors Min | 248 | 800 | 31.0% |
| errors Mean | 750 | 2300 | 32.6% |
| errors P50 | 695 | 2000 | 34.8% |
| errors P90 | 1116 | 3300 | 33.8% |
| errors P95 | 1423 | 4100 | 34.7% |
| errors P99 | 2584 | 7900 | 32.7% |
| fixed Min | 391 | 1000 | 39.1% |
| fixed Mean | 980 | 2900 | 33.8% |
| fixed P50 | 924 | 2700 | 34.2% |
| fixed P90 | 1515 | 4200 | 36.1% |
| fixed P95 | 1899 | 5300 | 35.8% |
| fixed P99 | 2814 | 8900 | 31.6% |
| mixed Min | 178 | 600 | 29.7% |
| mixed Mean | 388 | 1300 | 29.8% |
| mixed P50 | 468 | 1400 | 33.4% |
| mixed P90 | 412 | 1300 | 31.7% |
| mixed P95 | 449 | 1300 | 34.5% |
| mixed P99 | 568 | 1700 | 33.4% |
| slow_body Min | 610 | 1400 | 43.6% |
| slow_body Mean | 1021 | 2900 | 35.2% |
| slow_body P50 | 868 | 2700 | 32.1% |
| slow_body P90 | 1557 | 4800 | 32.4% |
| slow_body P95 | 2206 | 5800 | 38.0% |
| slow_body P99 | 3633 | 10000 | 36.3% |
| submilli Min | 69 | 300 | 23.0% |
| submilli Mean | 280 | 1000 | 28.0% |
| submilli P50 | 257 | 800 | 32.1% |
| submilli P90 | 424 | 1500 | 28.3% |
| submilli P95 | 570 | 2000 | 28.5% |
| submilli P99 | 1399 | 4600 | 30.4% |

본문까지 행과 두 기준 건수 행의 항목별 차이(전체 판 5번):

| 시험 | 항목 | 단위 | 실행 수 | 차이 최솟값 | 차이 최댓값 | 최대 \|차이\| |
|---|---|---|---|---|---|---|
| fixed | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| fixed | 본문까지 최소 | micros | 5 | 188 | 391 | 391 |
| fixed | 본문까지 평균 | micros | 5 | 809 | 1008 | 1008 |
| fixed | 본문까지 p50 | micros | 5 | 768 | 956 | 956 |
| fixed | 본문까지 p90 | micros | 5 | 1066 | 1563 | 1563 |
| fixed | 본문까지 p95 | micros | 5 | 1305 | 1947 | 1947 |
| fixed | 본문까지 p99 | micros | 5 | 1928 | 2878 | 2878 |
| fixed | 본문까지 최대 | micros | 5 | 2262 | 8814 | 8814 |
| fixed | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| mixed | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| mixed | 본문까지 최소 | micros | 5 | 105 | 182 | 182 |
| mixed | 본문까지 평균 | micros | 5 | 322 | 397 | 397 |
| mixed | 본문까지 p50 | micros | 5 | 386 | 476 | 476 |
| mixed | 본문까지 p90 | micros | 5 | 371 | 412 | 412 |
| mixed | 본문까지 p95 | micros | 5 | 297 | 449 | 449 |
| mixed | 본문까지 p99 | micros | 5 | 432 | 568 | 568 |
| mixed | 본문까지 최대 | micros | 5 | 694 | 2122 | 2122 |
| mixed | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| errors | 통과한 요청 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 통과한 요청 본문까지 최소 | micros | 5 | 108 | 232 | 232 |
| errors | 통과한 요청 본문까지 평균 | micros | 5 | 606 | 777 | 777 |
| errors | 통과한 요청 본문까지 p50 | micros | 5 | 567 | 711 | 711 |
| errors | 통과한 요청 본문까지 p90 | micros | 5 | 820 | 1148 | 1148 |
| errors | 통과한 요청 본문까지 p95 | micros | 5 | 912 | 1487 | 1487 |
| errors | 통과한 요청 본문까지 p99 | micros | 5 | 1170 | 2648 | 2648 |
| errors | 통과한 요청 본문까지 최대 | micros | 5 | 287 | 11247 | 11247 |
| errors | 통과한 요청 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| errors | 실패한 요청 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 실패한 요청 본문까지 최소 | micros | 5 | 154 | 252 | 252 |
| errors | 실패한 요청 본문까지 평균 | micros | 5 | 422 | 474 | 474 |
| errors | 실패한 요청 본문까지 p50 | micros | 5 | 304 | 353 | 353 |
| errors | 실패한 요청 본문까지 p90 | micros | 5 | 495 | 591 | 591 |
| errors | 실패한 요청 본문까지 p95 | micros | 5 | 608 | 863 | 863 |
| errors | 실패한 요청 본문까지 p99 | micros | 5 | 920 | 2084 | 2084 |
| errors | 실패한 요청 본문까지 최대 | micros | 5 | 468 | 3566 | 3566 |
| errors | 실패한 요청 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| errors | 모든 요청 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| errors | 모든 요청 본문까지 최소 | micros | 5 | 154 | 252 | 252 |
| errors | 모든 요청 본문까지 평균 | micros | 5 | 588 | 746 | 746 |
| errors | 모든 요청 본문까지 p50 | micros | 5 | 559 | 685 | 685 |
| errors | 모든 요청 본문까지 p90 | micros | 5 | 826 | 1123 | 1123 |
| errors | 모든 요청 본문까지 p95 | micros | 5 | 908 | 1422 | 1422 |
| errors | 모든 요청 본문까지 p99 | micros | 5 | 1156 | 2581 | 2581 |
| errors | 모든 요청 본문까지 최대 | micros | 5 | 287 | 11247 | 11247 |
| errors | 모든 요청 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| slow_body | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| slow_body | 본문까지 최소 | micros | 5 | 802 | 1293 | 1293 |
| slow_body | 본문까지 평균 | micros | 5 | 1718 | 2089 | 2089 |
| slow_body | 본문까지 p50 | micros | 5 | 1767 | 2142 | 2142 |
| slow_body | 본문까지 p90 | micros | 5 | 2333 | 2990 | 2990 |
| slow_body | 본문까지 p95 | micros | 5 | 2685 | 3505 | 3505 |
| slow_body | 본문까지 p99 | micros | 5 | 3748 | 4770 | 4770 |
| slow_body | 본문까지 최대 | micros | 5 | 3629 | 7407 | 7407 |
| slow_body | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| arrival | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| arrival | 본문까지 최소 | micros | 5 | 208 | 271 | 271 |
| arrival | 본문까지 평균 | micros | 5 | 390 | 434 | 434 |
| arrival | 본문까지 p50 | micros | 5 | 382 | 411 | 411 |
| arrival | 본문까지 p90 | micros | 5 | 415 | 496 | 496 |
| arrival | 본문까지 p95 | micros | 5 | 444 | 522 | 522 |
| arrival | 본문까지 p99 | micros | 5 | 548 | 1392 | 1392 |
| arrival | 본문까지 최대 | micros | 5 | 1203 | 8562 | 8562 |
| arrival | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| submilli | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| submilli | 본문까지 최소 | micros | 5 | 60 | 71 | 71 |
| submilli | 본문까지 평균 | micros | 5 | 254 | 284 | 284 |
| submilli | 본문까지 p50 | micros | 5 | 205 | 259 | 259 |
| submilli | 본문까지 p90 | micros | 5 | 384 | 427 | 427 |
| submilli | 본문까지 p95 | micros | 5 | 460 | 576 | 576 |
| submilli | 본문까지 p99 | micros | 5 | 722 | 1414 | 1414 |
| submilli | 본문까지 최대 | micros | 5 | 4077 | 10736 | 10736 |
| submilli | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| timeout | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| timeout | 본문까지 최소 | micros | 5 | 238 | 339 | 339 |
| timeout | 본문까지 평균 | micros | 5 | 421 | 531 | 531 |
| timeout | 본문까지 p50 | micros | 5 | 234 | 367 | 367 |
| timeout | 본문까지 p90 | micros | 5 | 552 | 828 | 828 |
| timeout | 본문까지 p95 | micros | 5 | 769 | 1012 | 1012 |
| timeout | 본문까지 p99 | micros | 5 | 980 | 1482 | 1482 |
| timeout | 본문까지 최대 | micros | 5 | 494 | 3131 | 3131 |
| timeout | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |
| conn_close | 본문까지 표본 수 | count | 5 | 0 | 0 | 0 |
| conn_close | 본문까지 최소 | micros | 5 | 369 | 759 | 759 |
| conn_close | 본문까지 평균 | micros | 5 | 883 | 993 | 993 |
| conn_close | 본문까지 p50 | micros | 5 | 712 | 792 | 792 |
| conn_close | 본문까지 p90 | micros | 5 | 1183 | 1565 | 1565 |
| conn_close | 본문까지 p95 | micros | 5 | 1294 | 1859 | 1859 |
| conn_close | 본문까지 p99 | micros | 5 | 1689 | 2442 | 2442 |
| conn_close | 본문까지 최대 | micros | 5 | 2469 | 10565 | 10565 |
| conn_close | 본문까지 스텝 통계 = 요약 통계 | count | 5 | 0 | 0 | 0 |

짧은 판 10번(두 기준 p50과 상수):

| 시험 | 항목 | 단위 | 실행 수 | 차이 최솟값 | 차이 최댓값 | 최대 \|차이\| |
|---|---|---|---|---|---|---|
| fixed | 본문까지 p50 | micros | 10 | 1280 | 1618 | 1618 |
| fixed | 헤더까지 p50 | micros | 10 | 1184 | 1458 | 1458 |
| errors | 통과한 요청 본문까지 p50 | micros | 10 | 960 | 1315 | 1315 |
| errors | 통과한 요청 헤더까지 p50 | micros | 10 | 912 | 1251 | 1251 |
| errors | 실패한 요청 본문까지 p50 | micros | 10 | 706 | 963 | 963 |
| errors | 실패한 요청 헤더까지 p50 | micros | 10 | 686 | 935 | 935 |
| errors | 모든 요청 본문까지 p50 | micros | 10 | 991 | 1269 | 1269 |
| errors | 모든 요청 헤더까지 p50 | micros | 10 | 927 | 1221 | 1221 |
| timeout | 본문까지 p50 | micros | 10 | 554 | 939 | 939 |
| timeout | 헤더까지 p50 | micros | 10 | 502 | 907 | 907 |

| 상수 | 시험·통계 | 단위 | 실측 최대 차이 | 규칙 | 이번 스크립트 출력 | 코드가 쓰는 값 |
|---|---|---|---|---|---|---|
| a_us(P50) (헤더까지) | errors P50 | micros | 1251 | 10배를 1000µs 단위 올림 | 13000 | 14000 (바꾸지 않음, `short_p50_a_us`) |
| a_us(P50) (헤더까지) | fixed P50 | micros | 1458 | 10배를 1000µs 단위 올림 | 15000 | 16000 (바꾸지 않음, `short_p50_a_us`) |
| a_us_body(P50) (본문까지) | errors P50 | micros | 1315 | 10배를 1000µs 단위 올림 | 14000 | 14000 (`short_body_p50_a_us`) |
| a_us_body(P50) (본문까지) | fixed P50 | micros | 1618 | 10배를 1000µs 단위 올림 | 17000 | 17000 (`short_body_p50_a_us`) |

헤더까지 두 줄의 13000·15000은 이번 10번 측정을 규칙에 넣은 출력일 뿐 쓰는 상수가 아니다. 헤더까지 짧은 판 상수는 위 「그 밖의 상수」 표의 14000·16000 그대로다(지금 행의 허용 폭은 바꾸지 않는다는 R24).

### 구조 시험(verify-structure)

스텝이 여러 개인 시나리오의 시험 여섯이다. 설계는 `docs/superpowers/specs/2026-12-05-verify-structure-design.md`(조각 A). 정답 서버는 경로 `/t/<시험>/<스텝>`의 스텝 이름과, 시나리오가 주소에 실어 보낸 꼬리표(`v` = VU 번호, `i` = 반복 번호, `l` = 반복 안 회차)를 요청마다 기록한다. 리포트의 값은 모두 시나리오의 스텝·노드 id(`step_id`)로 찾는다.

시험 조건(모두 VU 10 · 20초 · 본문까지 기준, 짧은 판의 `steps`만 VU 5 · 3초):

| 시험 | 시나리오 | 정답 서버 동작 |
|---|---|---|
| `steps` | `a` → `b` → `c` | `a` 5ms, `b` 20ms, `c` 40ms(그 스텝의 10건 중 1건 500) |
| `loop` | 반복 3회 `{ l }` → `t` | `l` 10ms, `t` 5ms |
| `loop_while` | 응답의 `done`이 `false`인 동안 반복(최대 5회) `{ w }` → `t` | `w` 10ms, 회차가 `i % 3`에 닿으면 `{"done":true}`(반복마다 1–3회), `t` 5ms |
| `branch` | `d` → `kind`가 `a`면 `ta`, `b`면 `tb`, 아니면 `tc` | `d` 10ms, 그 스텝 순번 % 4가 0·1이면 `a`, 2면 `b`, 3이면 `c`. `ta`·`tb`·`tc` 10ms |
| `parallel` | 두 갈래 동시 `{ x: p1 ; y: p2 → p3 }` → `z` | `p1` 20ms, `p2` 30ms, `p3` 5ms, `z` 20ms |
| `setup` | 준비 `s`(`token` 추출) → 본 스텝 `m`(주소에 `&k={{token}}`) | `s` 20ms, VU 번호 % 5 == 0이면 500, 아니면 `{"token":"t<VU 번호>"}`. `m` 10ms |

맞대는 항목은 보고서에서 소제목 셋으로 나뉜다.

- **run 전체**: 기존 건수 행(요청 수·상태 코드·오류 수·합계 항등식)에 「스텝 합계 = 요청 수」·「리포트에만 있는 스텝 수」와 본문까지 최소·평균·p50·p95·p99. 준비 스텝의 요청은 Handicap의 본 집계에 들지 않으므로 정답 쪽도 본 스텝 요청만으로 구한다.
- **스텝 <이름>**: 스텝마다 요청 수·상태 코드별 수·오류 수(차이 0)와 본문까지 통계 다섯.
- **구조**: 꼬리표 확인 셋(「VU 번호 겹침」·「스텝 순서가 어긋난 반복」·「반복 번호가 빠진 VU」 — 정답 서버가 직접 본 도착 순서·시각으로 세어 기대값 0과 맞댄다. `parallel`은 「반복 번호가 빠진 VU」만)과 모양마다의 행(회차별 요청 수, 회차별 종료 수, 분기 결정 수, 묶음 수·묶음 시간·「같은 스텝이 두 번 온 반복」(`parallel`에는 순서 행이 없어 한 반복에 같은 스텝이 두 번 온 것을 이 행이 기대값 0과 맞댄다), 준비 요청·성공·실패 수).

「본 요청을 보낸 VU 수」(`setup`)는 정답 서버 기록끼리 맞댄다: 정답 서버가 센 본 요청(`m`)을 보낸 VU 수를, 정답 서버가 센 준비 요청(`s`)에 200을 받은 VU 수와 맞댄다(VU 번호가 0부터 시작한다는 가정을 두지 않는다).

꼬리표가 깨졌거나, 실어야 할 꼬리표가 없거나, 시험 정의에 없는 스텝 이름으로 온 요청이 1건이라도 있으면 그 시험은 「불일치」가 아니라 「실행 실패: 요청 꼬리표를 읽지 못함」이다. 리포트에 스텝 줄이나 구조 블록이 통째로 없으면 그 값은 「값 없음」으로 들어가 「불일치」가 된다(건너뛰지 않는다). 같은 열쇠(회차·종료 회차·분기 이름)의 줄이 리포트에 둘 이상이면 모두 더해 판정한다.

**아래–위 한계로 판정하는 행(띠)** — 분기 결정 수, 조건 반복의 「시작한 회차 수」·「반복 진입 수」·「마치지 못한 반복 수」는 요청으로 곧바로 드러나지 않는다. 실행 시간이 끝나면 결정이나 진입은 기록되었는데 그 뒤 요청은 나가지 않은 반복이 VU마다 하나까지 생길 수 있기 때문이다. 이 행들은 정답 서버 기록에서 센 두 값 사이에 Handicap 값이 있으면 「일치」다. 분기 결정 수는 [그 분기 스텝의 요청 수, `d`가 그 `kind`로 답하고 「응답함」으로 끝난 수], 시작한 회차 수는 [`w` 요청 수, `w` 요청 수 + `w`를 보낸 VU 수], 반복 진입 수는 [회차 0의 `w` 요청 수, 그 수 + VU 수], 마치지 못한 반복 수는 [0, VU 수]다. 띠는 정답 서버 기록이 정하므로 실측으로 넓히는 상수가 아니다 — 값이 띠 밖이면 5절로 간다.

실측 조건(2026-12-06):

- 운영체제 macOS 27.2.1(빌드 26B131), 칩 Apple M4 Pro, 논리 코어 12개. Handicap 버전 0.19.0. 바이너리는 브랜치 `worktree-verify-structure`의 커밋 `16c5e20f` 위에 이 변경(구조 시험의 상수 표가 비어 있어 위쪽은 판정하지 않는 상태)을 얹어 빌드했다.
- 전체 판: `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --out <스크래치 폴더>/verify-structure-full-<n>`을 n = 1..5로 5번(릴리즈 빌드). 5번 모두 「505 / 505 항목 일치, 실행 실패 0건」, 종료 코드 0, 길이 341초·341초·341초·341초·340초.
- 짧은 판: `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/verify-structure-shortdbg-<n>`을 n = 1..10으로 10번(디버그 빌드). 10번 모두 「153 / 153 항목 일치, 실행 실패 0건」, 종료 코드 0, 길이 14–15초.
- 상수를 내는 명령: `python3 scripts/measurement-tolerances.py <전체 판 raw.json 다섯>`과 `python3 scripts/measurement-tolerances.py --short <짧은 판 raw.json 열>`. 두 명령 모두 종료 코드 0(아래 한계를 깬 항목·건수 불일치·띠 밖 값·실행 실패 없음). 스크립트는 소제목이 있는 항목을 (시험, 소제목, 라벨)로 나눠 `step_a_us`로 내고, 띠 항목은 판정이 「일치」인지만 보며, 「묶음 시간」은 `b_ms`에 섞지 않고 `group_a_ms`로 낸다.
- 부하기 CPU: 첫 전체 판에서 부하기 프로세스의 누적 CPU 시간(`ps -o time=`)을 2초마다 적어 시험마다 (CPU 초 ÷ 경과 초)를 냈다. 구조 시험 여섯의 평균은 코어 하나의 5.4%–11.2%, 2초 창 최댓값은 12.0%였다(과부하 기준 70% 미만 — VU를 줄이지 않았다).
- 실측하는 동안 다른 무거운 프로세스는 돌리지 않았다.

규칙은 기존과 같다: 전체 판 `step_a_us`는 5번 중 최대 차이의 3배를 100µs 단위로 올림(최소 300), 짧은 판 `step_a_us(P50)`은 10번 중 최대 차이의 10배를 1,000µs 단위로 올림(`steps`의 run 전체·스텝 a·b·c의 p50만). `group_a_ms`(parallel 묶음 시간 p50·p95의 위쪽, ms)는 5번 중 최대 차이의 3배를 1ms 단위로 올림(최소 2). 아래쪽 한계는 고정이다(차이 ≥ −(정답 값 × 0.001 + 1), 단위는 그 행의 단위). 구조 시험은 p90 행을 내지 않는다.

정한 값 — 전체 판 `step_a_us`(µs, 코드 `crates/verify/src/tolerance.rs`의 `full_step_a_us`). 괄호 안은 5번 중 최대 차이(µs). `parallel` 다섯 줄과 묶음 시간 두 줄은 `z`를 20ms로 바꾼 뒤 다시 잰 값이다(아래 「`parallel`의 `z`를 20ms로 바꾼 까닭」):

| 시험 | 줄 | 최소 | 평균 | p50 | p95 | p99 |
|---|---|---|---|---|---|---|
| steps | run 전체 | 1100 (338) | 1300 (420) | 1500 (496) | 1600 (529) | 1800 (600) |
| steps | 스텝 a | 1100 (338) | 1200 (382) | 1400 (448) | 1600 (502) | 2000 (639) |
| steps | 스텝 b | 1600 (528) | 1300 (425) | 1500 (487) | 1600 (516) | 1900 (618) |
| steps | 스텝 c | 1400 (436) | 1500 (481) | 1500 (485) | 1800 (568) | 2400 (791) |
| loop | run 전체 | 1100 (336) | 1300 (406) | 1300 (420) | 1600 (506) | 1700 (546) |
| loop | 스텝 l | 1000 (304) | 1300 (413) | 1400 (462) | 1600 (511) | 1700 (566) |
| loop | 스텝 t | 1100 (336) | 1200 (395) | 1000 (304) | 1600 (523) | 1800 (579) |
| loop_while | run 전체 | 900 (289) | 1200 (379) | 1100 (359) | 1500 (487) | 1900 (601) |
| loop_while | 스텝 t | 900 (289) | 1100 (362) | 1100 (345) | 1500 (482) | 1900 (624) |
| loop_while | 스텝 w | 1000 (310) | 1200 (388) | 1300 (423) | 1600 (511) | 1900 (630) |
| branch | run 전체 | 800 (244) | 1200 (400) | 1400 (437) | 1500 (496) | 1700 (564) |
| branch | 스텝 d | 1400 (460) | 1300 (420) | 1500 (477) | 1600 (530) | 1800 (588) |
| branch | 스텝 ta | 900 (292) | 1200 (384) | 1300 (414) | 1500 (478) | 1900 (606) |
| branch | 스텝 tb | 1200 (384) | 1200 (377) | 1300 (416) | 1400 (449) | 1700 (557) |
| branch | 스텝 tc | 1100 (337) | 1200 (384) | 1300 (417) | 1400 (458) | 1800 (572) |
| parallel | run 전체 | 900 (291) | 1200 (374) | 1300 (408) | 1300 (425) | 1500 (492) |
| parallel | 스텝 p1 | 1100 (337) | 1300 (411) | 1400 (444) | 1700 (557) | 2100 (689) |
| parallel | 스텝 p2 | 1300 (416) | 1300 (401) | 1300 (425) | 1500 (495) | 1800 (588) |
| parallel | 스텝 p3 | 900 (291) | 1000 (332) | 1000 (316) | 1300 (410) | 1600 (520) |
| parallel | 스텝 z | 1100 (334) | 1100 (355) | 1200 (369) | 1400 (456) | 1600 (520) |
| setup | run 전체 | 800 (246) | 1100 (366) | 1100 (362) | 1500 (473) | 1600 (520) |
| setup | 스텝 m | 800 (246) | 1100 (366) | 1100 (362) | 1500 (473) | 1600 (520) |

그 밖의 상수:

| 상수 | 칸 | 실측 최대 차이 | 정한 값 | 코드 |
|---|---|---|---|---|
| `group_a_ms` | parallel 묶음 시간 p50 | 0.243ms(5번 범위 −0.420 – 0.243) | 2ms | `full_group_a_ms` |
| `group_a_ms` | parallel 묶음 시간 p95 | 0.384ms(5번 범위 −0.472 – 0.384) | 2ms | `full_group_a_ms` |
| `step_a_us(P50)` 짧은 판 | steps run 전체 | 1066µs | 11000µs | `short_step_p50_a_us` |
| `step_a_us(P50)` 짧은 판 | steps 스텝 a | 1079µs | 11000µs | `short_step_p50_a_us` |
| `step_a_us(P50)` 짧은 판 | steps 스텝 b | 1050µs | 11000µs | `short_step_p50_a_us` |
| `step_a_us(P50)` 짧은 판 | steps 스텝 c | 1259µs | 13000µs | `short_step_p50_a_us` |

묶음 시간의 Handicap 값(`group_latency[].p50_ms`·`p95_ms`)은 정수 ms이고 정답 값은 µs를 1000으로 나눈 값이다. 「준비 응답 시간 p50」은 아래쪽만 판정한다(5번의 차이 범위 −0.087ms – 0.397ms). 기존 시험 8개의 상수(`a_us`·`a_us_body`·`b_ms`·`rate_rel`·짧은 판 `fixed`·`errors`의 p50)는 바꾸지 않았다. 같은 10번의 짧은 판을 규칙에 넣으면 `fixed`·`errors`가 10000–12000으로 나오지만 쓰는 상수는 지금 값(14000–17000) 그대로다.

상수를 넣은 뒤 확인(커밋 `cc8c8b05`): `just verify-measurement --out <스크래치 폴더>/verify-structure-final` 한 번 — 종료 코드 0, 「505 / 505 항목 일치, 실행 실패 0건」, 길이 341초. 그 `report.html`을 인쇄 규칙(`@media print`)을 입힌 폭 718px 창에서 쟀다: 칸 3,705개 가운데 `scrollWidth > clientWidth`인 칸 0개, 보고서 판 오른쪽을 넘는 요소 0개(표 15개, 행이 가장 많은 표 63행).

붙기 방식도 한 번 돌렸다: 같은 릴리즈 빌드의 컨트롤러를 `--rest 127.0.0.1:8099 --grpc 127.0.0.1:8098`로 따로 띄우고 `./target/release/handicap-verify --controller http://127.0.0.1:8099`로 붙었다(커밋 `cc8c8b05`) — 「505 / 505 항목 일치, 실행 실패 0건」, 종료 코드 0.

위의 505는 커밋 `cc8c8b05`까지의 항목 수다. 그 뒤 커밋 `90ea7bd3`이 `parallel`에 「같은 스텝이 두 번 온 반복」 행을 더하고 `setup`의 「본 요청을 보낸 VU 수」를 정답 서버 기록끼리 맞대게 바꿔 전체 판은 506항목이다. `90ea7bd3`에서 `just verify-measurement --out <스크래치 폴더>/verify-structure-fix`를 한 번 돌렸다 — 종료 코드 0, 「506 / 506 항목 일치, 실행 실패 0건」, 길이 340초. 새 행은 「0 기대값 0」, 「본 요청을 보낸 VU 수」는 「8 기준 8」이었다. 그 `report.html`을 같은 방법(인쇄 규칙, 폭 718px)으로 쟀다: 칸 3,712개 가운데 넘친 칸 0개, 보고서 판 오른쪽을 넘는 요소 0개(표 15개, 행이 가장 많은 표 63행). 허용 폭 상수는 이 커밋에서 바꾸지 않았다.

#### `parallel`의 `z`를 20ms로 바꾼 까닭 (2026-12-06)

커밋 `8919f112`에서 보관용으로 `just verify-measurement`를 한 번 더 돌리니 「505 / 506 항목 일치」, 종료 코드 1이었다. 어긋난 항목은 `parallel`의 「run 전체 · 본문까지 p50」 하나다: 정답 서버 9,019µs, Handicap 14,687µs, 차이 5,668µs(위쪽 한계 1,709µs). 건수·구조 항목은 모두 일치했다. 결과는 `docs/measurement/2026-12-06-macos-structure-mismatch-parallel/`에 두었다.

- 그때 조건은 `p3`·`z`가 5ms, `p1` 20ms, `p2` 30ms였다. 5ms 스텝 둘이 요청의 절반이고, 5ms 무리와 20ms 무리 사이에는 표본이 없다 — 요청 기록을 붙여 다시 돌린 실행(506 / 506)의 `requests-parallel.csv`에서 5ms 무리의 가장 큰 값이 9,686µs, 그다음 값이 20,113µs였다.
- p50의 순번은 ceil(요청 수 ÷ 2)다. 평소에는 실행 시간이 끝날 때 VU 10개가 마지막 반복의 `p1`·`p2`만 보내고 끊겨 `p1`·`p2`가 `p3`·`z`보다 10건씩 많고, 순번이 20ms 무리의 10번째 값에 떨어진다(`z`가 5ms이던 전체 판 11번 가운데 8번은 순번이 5ms 무리 수 + 10, 1번은 + 8, 2번은 + 0이었다). 어긋난 실행은 네 스텝이 모두 4,150건이어서 순번 8,300이 5ms 무리의 마지막 값, 곧 그 무리의 최댓값이었다. 최댓값은 표본 하나의 값이라 정답 서버가 잰 값과 부하기가 잰 값이 5.7ms 벌어졌다.
- 네 스텝 건수가 같았던 앞선 실행 하나(`verify-structure-full-3`, 모두 4,140건)는 「일치」였다(정답 20,147µs). 그 실행은 요청 기록이 없어 까닭을 확인하지 못했다.
- 어긋난 실행도 요청 기록이 없다. 위 설명은 그 실행의 `raw.json`(스텝별 건수와 p50 값)과 다른 실행의 요청 기록으로 맞춘 것이다.

허용 폭을 넓히지 않고 시험 조건을 바꿨다(사용자 결정): `z`를 20ms로. 이제 5ms는 `p3`뿐(요청의 4분의 1)이고 20ms 무리(`p1`·`z`)가 절반이라, p50 순번이 20ms 무리 한가운데에 떨어진다. 나머지 구조 시험 다섯은 run 전체에서 판정하는 백분위(p50·p95·p99)가 무리 사이에 놓이지 않는다 — `steps`는 세 스텝이 3분의 1씩(p50은 `b` 무리 안), `loop`는 `l`이 4분의 3, `loop_while`은 `w`가 3분의 2, `branch`·`setup`은 본 스텝이 모두 10ms다.

다시 잰 조건: 같은 PC, 커밋 `8919f112` 위에 이 변경(`z` 20ms, `parallel` 상수는 옛 값 그대로)을 얹은 릴리즈 빌드. `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --dump-requests --out <스크래치 폴더>/verify-structure-z20-<n>`을 n = 1..5로 5번, 길이 341초·340초·340초·340초·340초. `python3 scripts/measurement-tolerances.py <raw.json 다섯>`은 종료 코드 0(아래 한계를 깬 항목·건수 불일치·띠 밖 값·실행 실패 없음). `parallel`의 요청 수는 실행마다 12,580–13,208건이었고, p50 순번은 5번 모두 20ms 무리 안이었다(예: 순번 6,520, 20ms 무리는 3,261–9,780번째). 네 스텝 건수가 같은 실행이 5번 중 3번 있었고 그 p50 차이는 329–384µs였다. 위 표의 `parallel` 다섯 줄과 묶음 시간 두 줄이 이 5번에서 나온 값이다. 다른 시험의 상수는 바꾸지 않았다.

이 5번 가운데 4번은 「506 / 506 항목 일치」였고, 5번째는 「504 / 506」이었다. 어긋난 두 항목은 이번에 바꾸지 않은 기존 시험 `arrival`의 p99다: 본문까지 정답 서버 12,359µs · Handicap 20,607µs(차이 8,248µs, 위쪽 한계 4,212µs), 헤더까지 Handicap 19,391µs(차이 7,032µs, 위쪽 한계 4,512µs). 같은 실행의 `arrival` p95(차이 434µs·378µs)와 건수는 일치했다. **원인은 확인하지 못했다.** 그 실행 동안 이 PC에서 브라우저가 떠 있었다는 것(프로세스 시작 시각)만 확인했고, 그것이 원인인지는 재현하지 않았다. 요청 기록이나 raw.json이 남아 있는 다른 전체 판 9번의 `arrival` 본문까지 p99 차이는 189–271µs였다. 허용 폭은 넓히지 않았다. 결과는 `docs/measurement/2026-12-06-macos-structure-mismatch-arrival/`에 두었다(요청 기록 CSV는 넣지 않았다).

상수를 넣은 뒤 확인: `just verify-measurement --dump-requests --out <스크래치 폴더>/verify-structure-z20-confirm` 한 번 — 종료 코드 0, 「506 / 506 항목 일치, 실행 실패 0건」, 길이 341초. 결과를 `docs/measurement/2026-12-06-macos-structure/`에 두었다.

짧은 판 테스트의 길이: `cargo nextest run -p handicap-controller --test measurement_truth_test`의 `short_suite_matches_truth`가 `steps`를 더하기 전 18.850초, 더한 뒤 20.847초·20.896초였다. `--stress-count 20`은 20번 모두 통과했다(318.09초).

### 리다이렉트·부하기 여러 대 시험(verify-structure 조각 B)

시험 셋을 전체 판 맨 뒤에 `redirect` → `fanout_rate` → `fanout_vu` 순으로 더했다(전체 판 17개 시험). 짧은 판에는 `fanout_vu`(VU 5 · 부하기당 VU 2 · 3초)를 맨 뒤에 더했다(짧은 판 5개 시험). 설정을 바꾸는 시험(`fanout_vu`)이 두 묶음 모두 맨 뒤다.

| 시험 | 조건 | 무엇을 맞대는가 |
|---|---|---|
| `redirect` | `hop`이 302와 `Location`을 주고 그 주소 `land`가 10ms 뒤 200 · VU 5 · 10초 | 리다이렉트를 따라간 요청의 건수 정의 |
| `fanout_rate` | 10ms 고정 · 초당 200회 · 슬롯 20 · 부하기 2대 · 20초 | 도착률 run을 부하기 2대로 나눈 합계·부하기별 건수·반복 번호 |
| `fanout_vu` | 스텝 a 5ms → b 20ms → c 40ms · VU 10 · 부하기당 VU 4 · 20초(부하기 3대, VU 4·3·3) | VU 고정 run을 부하기 3대로 나눈 합계·부하기별 건수 |

**리다이렉트의 건수 정의.** Handicap은 302를 받으면 알려 준 주소로 다시 보내고 그 스텝 실행 하나를 요청 하나로 센다. 정답 서버는 처음 요청(`hop`)과 다시 보낸 요청(`land`)을 따로 받는다. 그래서 「요청 수」는 정답 서버가 `hop`으로 받은 수와 맞대고, 상태 코드·오류 수·응답 시간은 「마지막 응답」 기록(`land` 전부 + 302로 답하지 않은 `hop`)과 맞댄다. 「정답 서버가 받은 요청 수(리다이렉트 포함)」는 정답 서버가 받은 모든 요청 수를 기대값(`hop` 수의 두 배)과 맞대는 행이고 Handicap 값을 쓰지 않는다. `land`는 시나리오에 없는 스텝이라 리포트에 줄이 없고 보고서에도 「스텝 land」 소제목이 없다. 응답 시간은 Handicap 값에 처음 요청이 오가는 시간이 들어 있어 아래쪽만 판정한다(덧말 「위쪽은 판정하지 않음(리다이렉트 응답을 받고 다시 보내는 시간 포함)」). 리포트에 통계가 없어 생긴 「불일치」 행의 덧말(「리포트에 응답 시간 통계가 없음…」)은 이 덧말로 바꾸지 않는다.

**부하기 구간 규칙과 크기순 맞대기.** Handicap은 VU 번호(도착률 run은 슬롯 번호) 0..total을 부하기 n대에 이어진 구간으로 나눈다: 몫 total ÷ n, 앞쪽 total % n대가 하나씩 더. 검증 도구는 이 규칙을 따로 구현했다(`crates/verify/src/structure.rs`의 `shard_ranges` — 컨트롤러 코드를 부르지 않는다). 손 계산: 10 ÷ 3 → 0–3 · 4–6 · 7–9, 5 ÷ 3 → 0–1 · 2–3 · 4, 20 ÷ 2 → 0–9 · 10–19. 정답 서버는 요청 주소의 `v`로 요청을 구간에 묶어 구간별 요청 수·오류 수를 센다. 리포트 `worker_breakdown`의 부하기 이름은 무작위 글자라 어느 줄이 어느 구간인지 알 수 없으므로, 두 쪽을 각각 (요청 수, 오류 수) 쌍으로 만들어 요청 수가 큰 것부터(같으면 오류 수가 큰 것부터) 늘어놓고 차례대로 맞댄다. ①이 가장 큰 쪽이고 같은 번호의 요청 수 행과 오류 수 행은 같은 부하기다.

이 맞대기의 한계: 확인하는 것은 부하기별 합의 묶음이 같다는 것까지다. 크기가 같은 두 구간이 서로 바뀐 것, VU 하나가 자기 구간보다 VU가 하나 적은 구간으로 옮겨 간 것은 부하기별 요청 수 행으로 보이지 않는다. 「VU 번호 겹침」·「VU 번호 수」·「범위 밖 VU 번호의 요청」이 그것을 맡는다(테스트 `fanout_moved_vu_to_smaller_range_is_caught_by_vu_count`). 리포트에 `worker_breakdown`이 통째로 없으면 부하기 행을 건너뛰지 않고 값 없음으로 「불일치」를 낸다.

도착률 run(`fanout_rate`)의 반복 번호는 부하기마다 따로 센 도착 순번이다. 그래서 「반복 번호가 빠진 VU」·「VU 번호 수」 행은 내지 않고, 구간마다 「반복 번호 겹침」(같은 번호가 두 번 온 번호 수)과 「run 끝이 아닌 자리의 빠진 반복 번호」(가장 큰 번호 M에 대해 k + 구간의 슬롯 수 ≤ M인 빠진 k의 수)를 본다. 두 구간이 같은 번호를 쓰는 것은 정상이다.

**「돌리지 않음」.** 판정이 아니다. 종료 코드·판정 상자 색·판정한 항목 수에 들지 않고, 시나리오도 run도 만들지 않으며 `--dump-requests`의 CSV도 쓰지 않는다. `raw.json`에는 `verdict` 「돌리지 않음」·`reason`·빈 `items`로 적힌다. 조건(위에서부터 처음 맞는 것):

| 조건 | 결과 |
|---|---|
| 시험이 설정에 기대지 않음(기존 14개·`redirect`) | 돌린다 |
| 대상이 풀 모드(`--allow-pool`로 붙은 경우) | `fanout_vu`·`fanout_rate` 모두 「돌리지 않음」(대상 설정을 읽지 않는다) |
| `fanout_vu`이고 붙기 방식 | 「돌리지 않음」 — 대상의 `worker_capacity_vus`를 바꿔야 하는 시험이라 검증 도구가 띄운 Handicap에서만 돌린다 |
| `fanout_vu`이고 띄우기 방식 | 돌린다: `PUT /api/settings/worker_capacity_vus` → 시험 → `DELETE`(되돌리기는 넣기·시험의 성패와 상관없이 한 번 보낸다) |
| `fanout_rate`: `GET /api/settings`가 실패하거나 `max_open_loop_worker_count` 줄이 없음 | 「실행 실패: 대상의 설정을 읽지 못함」 |
| `fanout_rate`: 그 값이 2보다 작음 | 「돌리지 않음」(사유에 그 값) |

설정을 바꾸는 호출(`PUT`·`DELETE /api/settings/…`)은 띄우기 방식에서만 나간다. 설정을 넣지 못하면 그 시험은 「실행 실패: 대상의 설정을 바꾸지 못함」, 되돌리지 못하면 「실행 실패: 바꾼 설정을 되돌리지 못함」이고 뒤 시험은 「앞 시험이 바꾼 설정을 되돌리지 못해 돌리지 않음」으로 적힌다.

**허용 폭 실측(2026-12-07, 같은 macOS Apple M4 Pro, 커밋 `caf0fe7e`).**

- 건수부터: `just verify-measurement --out <스크래치 폴더>/verify-b-run1 --dump-requests` 한 번 — 종료 코드 0, 「615 / 615 항목 일치, 실행 실패 0건」. `requests-redirect.csv`는 `hop` 302가 3,895줄·`land` 200이 3,895줄(리포트 요청 수 3,895). `requests-fanout_vu.csv`는 8,180줄 모두 200(상태 코드 0 없음), 부하기별 요청 수 3,272 · 2,454 · 2,454. `requests-fanout_rate.csv`는 4,000줄, 두 구간 각 2,000줄이고 구간마다 반복 번호 0–1,999가 빠짐·겹침 없이 한 번씩 있었다(빠진 반복 번호 0).
- 부하기 CPU: 그 실행 동안 컨트롤러의 자식 프로세스의 누적 CPU 시간(`ps -o time=`)을 2초마다 적었다. 20초 run이 끝날 무렵 `fanout_rate`의 부하기 두 대는 0.46초·0.45초, `fanout_vu`의 세 대는 0.44초·0.35초·0.35초 — 코어 하나의 2.3% 이하다.
- 전체 판(릴리즈 빌드): `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --out <스크래치 폴더>/verify-b-full-<n>`을 n = 1..5로. 5번 모두 종료 코드 0·「615 / 615 항목 일치」, 길이 392초·392초·393초·393초·393초. 「PC가 바빴다」 표시가 찍힌 시험 0.
- 짧은 판(디버그 빌드): `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/verify-b-short-<n>`을 n = 1..10으로. 10번 모두 종료 코드 0·「203 / 203 항목 일치」, 19–20초.
- 표: `python3 scripts/measurement-tolerances.py <raw.json 다섯>`과 `python3 scripts/measurement-tolerances.py --short <raw.json 열>` — 둘 다 종료 코드 0.

짧은 판 10번 가운데 3번(4·5·9번째)에서 `fanout_vu`에 「PC가 바빴다」 표시가 찍혔다. 그 시험의 깨어남 지연 p99.9는 10번에 걸쳐 1,386–2,084µs였고(기준 1,700µs), 같은 10번의 다른 네 시험은 593–1,642µs, 전체 판 5번의 `fanout_vu`는 956–1,120µs였다. **원인은 확인하지 못했다**(3초 시험에서 디버그 빌드 부하기 세 대가 뜨는 것과 겹친다는 것까지만 안다). 표시된 판을 버리지 않고 10번을 모두 썼다 — 표시된 3번을 빼고 7번으로 계산해도 `fanout_vu`의 네 값이 같았다. 「바빴다」 기준은 바꾸지 않았다.

| 상수 | 칸(최소·평균·p50·p95·p99) | 실측 최대 차이(µs) | 정한 값(µs) | 코드 |
|---|---|---|---|---|
| `step_a_us` | fanout_rate run 전체·스텝 a | 192 · 233 · 232 · 253 · 291 | 600 · 700 · 700 · 800 · 900 | `full_step_a_us` |
| `step_a_us` | fanout_vu run 전체 | 406 · 523 · 551 · 653 · 768 | 1300 · 1600 · 1700 · 2000 · 2400 | `full_step_a_us` |
| `step_a_us` | fanout_vu 스텝 a | 406 · 502 · 452 · 701 · 927 | 1300 · 1600 · 1400 · 2200 · 2800 | `full_step_a_us` |
| `step_a_us` | fanout_vu 스텝 b | 370 · 498 · 563 · 668 · 834 | 1200 · 1500 · 1700 · 2100 · 2600 | `full_step_a_us` |
| `step_a_us` | fanout_vu 스텝 c | 509 · 570 · 589 · 777 · 886 | 1600 · 1800 · 1800 · 2400 · 2700 | `full_step_a_us` |
| `step_a_us(P50)` 짧은 판 | fanout_vu run 전체·스텝 a·스텝 b·스텝 c | 1124 · 1108 · 1124 · 1254 | 12000 · 12000 · 12000 · 13000 | `short_step_p50_a_us` |

`redirect`는 위쪽을 판정하지 않아 상수가 없다(스크립트는 「판정 안 함」으로 찍는다. 5번의 차이 범위: 최소 143–485µs, 평균 499–530µs, p50 520–550µs, p95 554–624µs, p99 641–709µs). `fanout_rate`의 「초당 요청 수」 상대 차이는 5번에서 최대 0.097%였다(`rate_rel` 0.5% 그대로). 기존 시험 14개의 상수는 바꾸지 않았다.

스크립트(`scripts/measurement-tolerances.py`)는 이 조각에서 셋을 고쳤다: 판정이 「돌리지 않음」인 시험은 문제로 세지 않고 건너뛴다(표준 오류에 한 줄) · `--short`가 `fanout_vu`의 p50 줄을 낸다 · `redirect`를 위쪽을 판정하지 않는 시험에 넣는다. 고치기 전후에 `docs/measurement/`의 `raw.json` 여섯으로 전체·`--short` 출력을 `diff`해 같음을 확인했다.

상수를 넣은 뒤 확인: `just verify-measurement --out <스크래치 폴더>/verify-b-final` 한 번 — 종료 코드 0, 「615 / 615 항목 일치, 실행 실패 0건」, 길이 392초(조각 A까지 341초). 그 `report.html`을 인쇄 규칙을 입힌 폭 718px 창에서 쟀다: 칸 4,512개 가운데 넘친 칸 0개, 넘친 표 0개(표 18개, 행이 가장 많은 표 63행), 보고서 판 오른쪽을 넘는 요소 0개.

붙기 방식: 같은 릴리즈 빌드의 컨트롤러를 `--rest 127.0.0.1:8099 --grpc 127.0.0.1:8098 --worker-mode subprocess`로 따로 띄우고 `./target/release/handicap-verify --controller http://127.0.0.1:8099`로 붙었다.

- 첫 번째: 안내 줄 「시나리오와 run을 최대 16개씩 만든다」, 「565 / 565 항목 일치, 실행 실패 0건, 돌리지 않음 1건」, 종료 코드 0. `fanout_vu`가 「돌리지 않음」, `redirect`·`fanout_rate`는 「일치」. 끝난 뒤 `GET /api/settings`의 `worker_capacity_vus`는 `source`가 `default`였다(검증 도구가 건드리지 않았다).
- 두 번째: `curl -X PUT -d '{"value":1}' …/api/settings/max_open_loop_worker_count`로 상한을 1로 낮추고 다시 붙었다 — 「531 / 531 항목 일치, 실행 실패 0건, 돌리지 않음 2건」, 종료 코드 0. `fanout_rate`의 사유는 「대상 설정(열린 루프 워커 수 상한 1)이 부하기 2대를 허용하지 않는다」.
- 두 보고서를 같은 방법(인쇄 규칙, 폭 718px)으로 쟀다: 칸 4,150개·3,905개 가운데 넘친 칸 0개, 넘친 표 0개, 판 오른쪽을 넘는 요소 0개.

짧은 판 테스트의 길이: `short_suite_matches_truth`를 `--stress-count 20`으로 돌려 20번 모두 통과했고 한 번에 19.278–19.565초였다. 조각 A 때 적은 값(20.847초·20.896초)보다 짧은데, 같은 날 같은 조건에서 `fanout_vu`를 더하기 전 길이를 다시 재지 않아 이 조각이 더한 시간은 확인하지 못했다.

### 초별 값·표준편차(verify-timeaxis 조각 A)

시험 `spread`를 전체 판의 `setup`과 `redirect` 사이(설정을 바꾸는 시험보다 앞)에, 짧은 판의 `steps`와 `fanout_vu` 사이에 더했다. 전체 판은 시험 18개, 짧은 판은 6개다.

| 시험 | 조건 | 무엇을 맞대는가 |
|---|---|---|
| `spread` | 지연 `5,000 + (순번 × 7,919) % 40,000`µs(5–45ms에 µs 단위로 고르게), 순번이 3의 배수면 500 · 응답은 초 가운데 구간에만 · VU 20 · 20초(짧은 판 VU 5 · 3초) | 초마다의 건수와 응답 시간, 표준편차 |

**초별 값.** Handicap 리포트의 `windows[]`는 부하기가 응답을 기록한 벽시계 초마다 한 줄이다. 정답 서버도 요청마다 벽시계 시각 셋(요청을 다 읽은 때 · 응답을 쓰기 직전 · 다 쓴 뒤)을 적고, 응답을 쓰기 직전 시각의 초로 기록을 묶는다. 두 쪽을 초마다 맞대어 줄 아홉을 낸다(소제목 「초별」).

| 줄 | 값 | 한계 |
|---|---|---|
| 요청이 있는 초 수 | 두 쪽의 초 수 | 차이 0 |
| 요청 수 · 오류 수 · 상태 코드별 수 · 응답 시간 표본 수가 다른 초 | 그 값이 다른 초의 수 | 0 |
| 초별 평균 · p50 · p95 · p99: 한계를 넘은 초 | 그 초의 값이 한계를 넘은 초의 수 | 0 |

초마다의 응답 시간 한계는 아래쪽이 −(정답 값 × 0.1% + 평균 1µs·백분위 1ms)이고 위쪽이 정답 값 × 0.1% + 실측 여유다(리포트의 초별 백분위는 정수 ms라 아래쪽에 1ms를 둔다). 위쪽은 표본이 100개 이상이고 새 연결 요청이 그 값에 닿지 않는 초에서만 본다(평균은 새 연결 0건, 백분위 q는 2 × 새 연결 수 ÷ 표본 수 < 1 − q). 전체 판은 위쪽까지 본 초가 10개 미만이면 그 줄을 「불일치」로 낸다. 줄마다 덧말에 본 초 수와 가장 큰 차이·그 초를 적고, 어긋난 초는 앞에서부터 10개까지 두 쪽 값을 적는다. 초 번호는 그 시험의 첫 초부터 센 번호다(절대 시각을 싣지 않는다). 초마다의 값 전체는 `raw.json`의 `seconds`에 있다.

**경계 피하기.** 정답 서버가 응답을 쓴 순간과 부하기가 그 응답을 기록한 순간 사이에 초가 바뀌면 같은 요청이 두 쪽에서 다른 초에 들어간다. 그래서 초별 값을 보는 시험에서는 정답 서버가 응답을 각 초의 `[m, 1000 − m)`ms에만 내보낸다. 그 밖의 순간에 준비된 응답은 다음 초의 `m`ms 자리까지 붙잡고, 붙잡은 시간은 정답 쪽 응답 시간에도 들어간다. 응답을 다 쓴 뒤 벽시계를 한 번 더 읽어, 쓰기 전 시각이 구간 밖이거나 쓴 뒤 시각이 그 초를 벗어난 기록이 1건이라도 있으면 그 시험은 「실행 실패: 응답을 초 가운데 구간에 내보내지 못함」이다(정답 서버 자신이 밀린 것이므로 판정하지 않는다). 초 경계 앞뒤 `m`ms 안에 끝난 요청이 어느 초로 가는지는 이 검사가 보지 않는다.

**표준편차.** 「본문까지 표준편차」 줄을 통과한 요청·실패한 요청·모든 요청에 하나씩 낸다. 정답 쪽은 표본 값 그대로 낸 모집단 표준편차(µs 반올림)이고, Handicap 값은 리포트 `summary.stats.stdev_us`다. 차이가 양쪽으로 날 수 있어 아래쪽·위쪽 허용 폭을 따로 둔다. 짧은 판은 값만 싣고 판정하지 않는다(리포트에 값이 없으면 「불일치」).

**숨은 플래그 둘**(도움말에 보이지 않는다. 실측과 재현에 쓴다).

- `--only <시험 id>`: 그 시험 하나만 돌린다.
- `--edge-margin-ms <1–250>`: 경계 피하기 여유 `m`을 바꾼다. 이 플래그를 준 실행의 보고서 「측정 정의」에는 그 값과 「이 실행은 기본값이 아닌 여유를 썼다.」가 적힌다.

**시험 조건을 한 번 바꿨다(2026-12-07, 사용자 결정).** 처음 조건은 지연 `5 + 순번 % 40`ms(1ms 간격), 순번이 20의 배수면 500이었다. 그 조건으로 허용 폭을 재고(전체 판 5번 모두 688 / 688, 짧은 판 10번 모두 276 / 276) 상수를 넣은 뒤 `--only spread`로 5번을 더 돌리자 2번이 「71 / 73」이었다: 「실패한 요청 본문까지·헤더까지 p50」에서 정답 7,178µs · Handicap 9,367µs, 정답 7,147µs · Handicap 9,375µs(위쪽 한계 약 1,107µs). 「PC가 바빴다」 표시는 없었다(깨어남 지연 p99.9 300µs · 525µs). 그 실행의 `requests-spread.csv`에서 실패한 요청 771건을 보니 순번 % 40이 0과 20뿐이어서 응답 시간이 5–7ms 무리 386건과 25ms 이상 무리 385건으로 갈렸고, 가운데 순번이 무리의 경계(크기순으로 …7,178µs 다음이 25,163µs)에 있었다. 5절 위 「`parallel`의 `z`를 20ms로 바꾼 까닭」과 같은 꼴이다 — 설계 때 run 전체의 순번만 따지고 실패 표본을 따지지 않았다. Handicap 값 9.4ms는 낮은 무리의 최댓값으로 본다(Handicap의 요청별 값이 없어 어느 요청인지는 확인하지 못했다). 새 조건은 지연을 µs 단위로 편다: 7,919와 그 3배가 40,000과 서로소라 통과·실패·모든 요청 어느 표본에서도 지연이 겹치지 않고, 15,000건에서 크기순으로 이웃한 지연의 차이는 실패 13µs · 통과 7µs · 모든 요청 5µs가 최대다(테스트 `spread_delays_have_no_groups`). 아래 값은 모두 새 조건에서 다시 잰 것이다. 옛 조건의 불일치 결과는 `docs/measurement/2026-12-07-macos-timeaxis-mismatch-failed-p50/`에 둔다.

**경계 여유 `m` 실측(2026-12-07, 같은 macOS Apple M4 Pro).** 규칙: 여유를 줄여 가며 초별 건수 줄이 어긋나기 시작하는 값을 찾고, 한 번도 어긋나지 않은 가장 작은 값의 3배를 10ms 단위로 올린다.

- 전체 판 조건(릴리즈 빌드): `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --only spread --edge-margin-ms <m> --out <스크래치 폴더>`.
- 짧은 판 조건(디버그 빌드): `./target/debug/handicap-verify --spawn ./target/debug/controller --worker-bin "$(pwd)/target/debug/worker" --suite short --only spread --edge-margin-ms <m> --out <스크래치 폴더>`.

| 여유 `m`(ms) | 전체 판 조건 | 짧은 판 조건 |
|---|---|---|
| 100 · 50 · 20 · 10 · 5 · 2 | 각 1번, 어긋남 0 | 각 1번, 어긋남 0 |
| 1 | 5번, 어긋남 0 | 5번, 어긋남 0 |

「어긋남」 = 초별 건수 줄 다섯 가운데 하나라도 「불일치」이거나 시험이 「실행 실패」. 옛 조건에서도 같은 표를 한 번 쟀고 결과가 같았다(22번, 어긋남 0). 가장 작은 값 1ms × 3 = 3ms를 10ms 단위로 올려 두 판 모두 **10ms**다(`tolerance.rs`의 `default_edge_margin_ms`). 여유가 걸리는지는 `--edge-margin-ms 250 --dump-requests`로 확인했다: `requests-spread.csv`의 7,951건 모두 `sent_ms % 1000`이 250–749였다(옛 조건에서 잰 것).

**허용 폭 실측(같은 날, 여유 10ms).**

- 전체 판(릴리즈 빌드): `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --out <스크래치 폴더>/tol-full-<n> --dump-requests`를 n = 1..5로. 5번 모두 종료 코드 0·「688 / 688 항목 일치, 실행 실패 0건」, 길이 414초·414초·413초·414초·414초. `spread`의 요청 수는 15,001–15,082건, 초는 21개, 첫 초와 끝 초를 뺀 초의 통과 표본은 496–506개였다. `spread`의 깨어남 지연 p99.9는 330–616µs. 다른 시험에 「PC가 바빴다」 표시가 찍힌 실행이 4번 있었다(`steps` / `slow_body` / `fixed`·`errors` / `mixed`·`loop`) — 판정은 모두 「일치」였고 까닭은 확인하지 못했다.
- 짧은 판(디버그 빌드): `./target/debug/handicap-verify --spawn ./target/debug/controller --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/tol-short-<n>`을 n = 1..10으로. 10번 모두 종료 코드 0·「276 / 276 항목 일치」, 22–23초. `spread`는 541–551건, 초 4개. 첫 번째 실행에서 `timeout`·`steps`·`spread`·`fanout_vu`에 「PC가 바빴다」 표시가 찍혔다(`spread`의 p99.9 2,184µs).
- 표: `python3 scripts/measurement-tolerances.py <raw.json 다섯>`과 `python3 scripts/measurement-tolerances.py --short <raw.json 열>` — 둘 다 종료 코드 0.

| 상수 | 칸 | 실측 최대 차이 | 정한 값 | 코드 |
|---|---|---|---|---|
| `a_us` | spread 헤더까지 최소·평균·p50·p90·p95·p99 | 179 · 170 · 195 · 200 · 202 · 218µs | 600 · 600 · 600 · 600 · 700 · 700µs | `full_a_us` |
| `a_us_body` | spread 본문까지 최소·평균·p50·p90·p95·p99 | 183 · 174 · 195 · 200 · 202 · 218µs | 600 · 600 · 600 · 600 · 700 · 700µs | `full_body_a_us` |
| `a_us(P50)` 짧은 판 | spread 헤더까지 · 본문까지 | 1,226 · 1,242µs | 13,000 · 13,000µs | `short_p50_a_us` · `short_body_p50_a_us` |
| `stdev_a_us` | spread 본문까지 표준편차(표본 셋을 한 칸으로) | −1 ~ +4µs | 아래쪽 300µs · 위쪽 300µs | `full_stdev_a_us` |
| `second_mean_a_us` | spread 초별 평균(고른 초 99개) | +140 ~ +215µs | 700µs | `full_second_mean_a_us` |
| `second_pct_a_ms` | spread 초별 p50(고른 초 104개) | −0.834 ~ +0.177ms | 1ms | `full_second_pct_a_ms` |
| `second_pct_a_ms` | spread 초별 p95(고른 초 99개) | −0.850 ~ +0.250ms | 1ms | `full_second_pct_a_ms` |
| — | spread 초별 p99(고른 초 99개) | −0.825 ~ +0.153ms | 위쪽은 판정하지 않음(아래) | — |

규칙은 기존과 같다(전체 판: 가장 큰 차이 × 3을 100µs 단위로 올림·최소 300µs, ms 칸은 1ms 단위·최소 1ms. 짧은 판 p50: × 10을 1,000µs 단위로 올림). 표준편차는 음의 차이와 양의 차이의 크기를 따로 3배 한다. 「고른 초」는 검증 도구가 위쪽까지 판정하는 초와 같은 규칙으로 고른 초이고 실행마다 19–21개였다(기준 10개 이상). 최대의 위쪽은 판정하지 않는다(5번의 최대 차이: 헤더까지 397µs · 본문까지 449µs). 짧은 판의 표준편차 차이는 10번에서 −16 ~ +46µs였다(판정하지 않는다). 기존 시험 17개의 상수는 바꾸지 않았다.

**초별 p99의 위쪽은 판정하지 않는다(2026-12-07, 사용자 결정).** 위 표의 값으로 초별 p99 위쪽 여유를 1ms로 넣고 전체 판을 한 번 돌리자 「687 / 688」이었다: 「초별 p99: 한계를 넘은 초」가 1(초 16에서 정답 46.465ms · Handicap 52ms, 차이 +5.535ms). 그 초의 평균 차이는 +361µs(다른 초는 +125 ~ +212µs)였고 p95 차이는 −0.007ms였다. 「PC가 바빴다」 표시는 없었다(깨어남 지연 p99.9 839µs). 같은 빌드로 `--only spread`를 10번, 짧은 판 조건으로 10번 돌린 것은 모두 「73 / 73」이었다. 옛 조건에서도 전체 판 한 번이 같은 꼴이었다(681 / 688 — 초별 p99가 2초에서 넘고 run 전체 p99 여섯 줄이 1.2–2.8ms 넘음, 그 실행은 「PC가 바빴다」 표시가 찍혔고 깨어남 지연 p99.9가 6,482µs였다. 같은 바이너리로 다시 돌린 전체 판은 688 / 688).

한 초의 통과 표본은 약 500개라 그 초의 p99는 위쪽 표본 5개가 정한다. 부하기 쪽에서 몇 ms의 멈춤이 한 번 나면 그 순간 진행 중이던 요청(VU 20개)에 모두 들어가 그 초 표본의 4%가 늦어지고, p99만 움직인다고 본다 — **Handicap의 요청별 값이 없어 직접 확인하지는 못했다.** 정답 서버는 요청을 다 읽은 뒤부터 응답을 쓰기 직전까지만 재므로 그 시간을 볼 수 없다. 그래서 초별 p99는 어느 판에서도 아래쪽만 판정하고, 덧말에 가장 큰 차이와 「위쪽은 판정하지 않음(한 초의 p99는 위쪽 표본 몇 개가 정함)」을 적는다(`compare.rs`의 `SECOND_P99_NOTE`, 테스트 `second_p99_judges_lower_only`). 초별 평균·p50·p95와 run 전체 p99(표본 약 10,000개)는 그대로 위아래를 판정한다. 스크립트는 초별 p99의 차이만 찍고 값은 「판정 안 함」으로 찍는다. 어긋난 결과 둘은 `docs/measurement/`에 둔다.

스크립트(`scripts/measurement-tolerances.py`)는 이 조각에서 넷을 고쳤다: `--short`가 `spread`의 p50 줄을 낸다 · 「3) 표준편차」 표 · 「4) 초별」 표(`raw.json`의 `seconds`에서 초마다의 차이를 다시 계산하고, 아래 한계를 깬 초가 있으면 종료 코드 1) · 단위가 초의 수인 줄(「한계를 넘은 초」)을 건수 줄처럼 본다. 고치기 전후에 `docs/measurement/2026-12-07-macos-fanout/raw.json`으로 출력을 `diff`해 같음을 확인했다.

상수와 초별 p99 규칙을 넣은 뒤 확인(같은 날):

- 전체 판 두 번(릴리즈 빌드, `--dump-requests`): 둘 다 종료 코드 0·「688 / 688 항목 일치, 실행 실패 0건」, 414초·415초(조각 B까지 392초 — `spread`가 약 22초를 더했다). 「PC가 바빴다」 표시 0. 두 번째 실행의 초별 p99는 한 초에서 +5.630ms 벌어졌고(판정하지 않는 칸) 그 줄의 덧말에 적혔다. 이 실행을 `docs/measurement/2026-12-07-macos-timeaxis/`에 뒀다.
- 그 `report.html`과 불일치 보고서(687 / 688) 하나를 인쇄 규칙을 입힌 폭 718px 창에서 쟀다: 칸 5,039개·5,040개 가운데 넘친 칸 0개, 넘친 표 0개(표 19개, 행이 가장 많은 표 83행), 보고서 판 오른쪽을 넘는 요소 0개. 초별 줄의 덧말은 그 줄 바로 아래에 표 폭 전체(691px)로 놓이고 가장 긴 덧말(93자)이 두 줄(39px)이다. 불일치 줄은 항목 줄과 덧말 줄이 같은 붉은 바탕이다.
- 붙기 방식: 같은 릴리즈 빌드의 컨트롤러를 `--rest 127.0.0.1:8099 --grpc 127.0.0.1:8098 --worker-mode subprocess`로 따로 띄우고 `./target/release/handicap-verify --controller http://127.0.0.1:8099 --suite full --only spread`로 붙었다 — 「73 / 73 항목 일치, 실행 실패 0건」.
- 짧은 판 테스트의 길이: `cargo nextest run -p handicap-controller --test measurement_truth_test`를 `spread`를 넣기 전에 세 번(25.087초 · 25.003초 · 25.036초), 넣은 뒤 세 번(29.318초 · 29.443초 · 29.690초) — 약 4.4초 늘었다. `cargo nextest run --workspace`(테스트 4,013개)와 함께 돌린 세 번에서 이 테스트는 23.037–23.730초였고 모두 통과했다(여유 10ms가 그 부하에서 버텼다). 혼자 돌릴 때가 더 긴 까닭은 확인하지 않았다. 그 세 번 가운데 한 번은 이 조각이 건드리지 않은 테스트 `multi_worker_fanout_e2e::two_worker_open_loop_fanout_completes`가 0.729초 만에 실패했다(실패 글은 남기지 못했다. 혼자 한 번·`--stress-count 10`은 모두 통과).

**리뷰 뒤 고친 것(같은 날, 위 실측 뒤).** 브랜치 전체 리뷰와 보안 리뷰의 지적으로 출력 넷을 고쳤다. 판정 규칙과 상수는 그대로다.

- 리포트의 초가 정답 기록의 첫 초·끝 초에서 60초 넘게 떨어져 있으면 초 번호를 싣지 않고 줄 수만 센다: 「요청이 있는 초 수」는 값이 범위 안 초 수이고 판정은 늘 「불일치」가 되며, 덧말에 「정답 기록의 앞뒤 60초 밖인 리포트 초 줄 N개(초 번호는 싣지 않음)」가 붙는다. 범위 밖 줄은 읽는 중에 버린다(초를 기억하지 않아 서로 다른 초의 수가 아니라 줄 수다). `raw.json`의 `seconds`에도 넣지 않는다. 리포트는 붙은 대상이 준 값이라 초 값이 아무 숫자일 수 있고, 그대로 번호를 계산하면 넘치거나 절대 시각이 드러난다(테스트 `stray_report_seconds_are_counted_not_numbered`).
- `raw.json` 맨 위에 `edge_margin_ms`·`edge_margin_default`·`only`를 싣는다. `--only`로 돌린 보고서의 「측정 정의」에 「돌린 시험: 이 실행은 묶음 가운데 시험 <id> 하나만 돌렸다.」가 붙는다. 위 보관 결과 넷은 이 수정 앞에 만든 것이라 이 칸과 문장이 없다(`mismatch-failed-p50`은 `--only spread` 실행이다).
- 「이 실행은 기본값이 아닌 여유를 썼다.」는 여유가 그 판의 기본값과 다를 때만 붙는다(`--edge-margin-ms 10`처럼 기본값과 같은 값을 준 실행에는 붙지 않는다).
- 짧은 판 보고서의 「이 결과만으로 판단할 수 없는 것」에 표준편차를 남긴다(짧은 판은 표준편차를 판정하지 않는다). 요약 표의 「응답 시간 최대 차이」는 판정한 줄에서만 고른다(값만 싣는 줄은 뺀다).

고친 뒤 확인: `--only spread` 한 번 「73 / 73」, `raw.json`에 `edge_margin_ms` 10 · `edge_margin_default` true · `only` 「spread」, 보고서에 「돌린 시험」 문장 1곳. `--only spread --edge-margin-ms 10` 한 번 「73 / 73」, 보고서에 「기본값이 아닌 여유」 0곳. 전체 판은 이 수정 뒤에 다시 돌리지 않았다.

덧말이 가장 긴 경우의 모양은 표본 보고서(`VERIFY_SAMPLE_OUT`, 어긋난 초 10개를 적은 152자 덧말)로 쟀다: 폭 718px 창(화면 규칙, 내용 폭 669px)에서 `spread` 표 669px, 덧말 649px × 39px(두 줄), 항목 줄과 덧말 줄 사이 틈·테두리 0. 덧말을 라벨 칸 안에 두던 처음 모양에서는 표가 1,288px로 넘쳤다.

### 보이지 않은 나머지(verify-memory)

붙은 대상이 리포트에 줄·키를 아주 많이 넣어도 검증 도구가 행을 그만큼 만들지 않게, 그 자리가 기다리는 것 밖의 줄·키는 20개(`EXTRA_ROWS`)까지만 행으로 만든다. 넘친 개수는 「보이지 않은 나머지」 행 하나에 값으로 적는다. 행은 넷이다.

- 「보이지 않은 나머지 부하기 줄」 — 리포트 `worker_breakdown`의 줄 가운데 부하기 수에 20을 더한 수를 넘는 줄. 「요청 수」 묶음과 「오류 수」 묶음은 같은 수로 잘리고, 이 행은 「오류 수」 묶음 뒤에 하나만 놓인다. 「부하기 수」 행과 합계 행은 모든 줄로 계산한다.
- 「<앞말>보이지 않은 나머지 상태 코드」 — 정답 서버가 내보낸 코드는 모두 행이 되고, 리포트에만 있는 키는 숫자 코드가 먼저, 숫자가 아닌 키가 뒤로 이어 놓아 20개까지만 행이 된다. 값은 보이지 않은 서로 다른 숫자 코드 수와 숫자가 아닌 키 수의 합이다(`"200"`·`"0200"`·`"+200"`처럼 같은 코드로 읽히는 키는 한 코드로 센다).
- 「보이지 않은 나머지 회차」 — 반복 스텝의 `loop_index` 가운데 시험이 정한 범위(0부터 `repeat` − 1, 조건 반복은 `max` − 1) 밖의 키. 작은 값부터 20개까지 행이 된다. 정답 기록 쪽 키도 센다.
- 「보이지 않은 나머지 종료 회차」 — 조건 반복의 종료 회차 가운데 범위(1부터 `max`와 1–3회차) 밖의 키. 이것도 정답 기록 쪽 키를 센다.

기다리는 것은 시험이 정한 부하기 수·회차 범위·정답 서버가 내보낸 상태 코드이고, 이것은 수와 무관하게 모두 행이 된다. 나머지 행은 기대값 0이라 늘 「불일치」이고, 넘치지 않으면 행 자체가 없다. 값이 모두 0인 범위 밖 키가 21개를 넘는 리포트는 예전에는 일치였고 지금은 불일치다.

묶인 줄의 값은 보고서에 없다(개수만 있다). 검증 도구는 리포트 원문을 남기지 않으므로, 붙기 방식은 `raw.json`의 `run_id`로 대상에서 리포트를 다시 받고(`GET /api/runs/{id}/report`), 띄우기 방식은 그 시험을 숨은 플래그 `--only <시험 id>`로 다시 돌려 본다.

### 유지 구간 기준·60초를 넘는 응답(verify-timeaxis 조각 B)

시험 `steady`·`over60`을 전체 판의 `spread` 바로 뒤(설정을 바꾸는 시험보다 앞)에 더했다. 짧은 판은 `spread` 자리를 `steady`로 바꿨다(`steady`가 `spread`의 줄을 모두 품는다). 전체 판은 시험 20개, 짧은 판은 6개다.

| 시험 | 조건 | 무엇을 맞대는가 |
|---|---|---|
| `steady` | 지연·오류는 `spread`와 같음 · 응답은 초 가운데 구간에만 · VU 20 · 상승 5초 · 유지 20초(앞 5초 버림), run 25초(짧은 판 VU 5 · 상승 0초 · 유지 6초(앞 1초 버림), run 6초) | `spread`의 줄 전부(run 전체 기준) + 유지 구간 기준 리포트의 건수·응답 시간·구간의 자리 |
| `over60` | 첫 요청은 61초, 나머지는 10ms · 응답은 초 가운데 구간에만 · VU 3 · 10초 · HTTP 타임아웃 90초(전체 판만) | 60초로 자른 응답 시간, 잘림 표시, 초별 건수 |

**유지 구간 기준(`steady`).** 유지 구간을 준 run은 기준을 주지 않으면 유지 구간 기준 리포트가 온다. 그래서 리포트를 표본마다 둘씩 받는다(`?basis=whole`·`?basis=steady`). run 전체 줄과 초별 줄은 `whole` 리포트로 만들고(`spread`와 같은 줄), 그 뒤에 소제목 「유지 구간」의 줄을 붙인다. 구간의 두 끝은 `steady` 리포트의 `basis.window`(`start_ms`·`end_ms`)를 쓰고, 정답 쪽은 응답을 내보낸 초가 그 구간 `[시작 초, 끝 초)`에 드는 기록만 골라 다시 센다.

| 줄(소제목 「유지 구간」) | 값 | 한계 |
|---|---|---|
| 기준 블록: 기대와 다른 칸 | 유지 리포트의 `selected`(`steady`)·`state`(`measured`)·`t0_estimated`(`false`), 전체 리포트의 `selected`(`whole`) 가운데 다른 칸 수 | 기대값 0 |
| 측정 초 수 | `basis.window.measured_seconds` | 띠 유지 − 버림 − 1 ~ 유지 − 버림(전체 판 14–15, 짧은 판 4–5) |
| 구간 시작 | `start_ms`(시험의 첫 초부터 센 ms) | 띠(아래) |
| 요청 수 · 상태 코드별 수 · 오류 수 · 상태 코드 합계 = 요청 수 | 유지 리포트의 값 ↔ 구간 안 정답 기록 | 차이 0 |
| 구간 안 초별 합계 = 요청 수 | 유지 리포트 `windows`의 구간 안 줄 합 ↔ `summary.count` | 차이 0 |
| 표본마다 응답 시간 표본 수 · 본문까지 최소…최대 · 본문까지 표준편차 | 유지 리포트의 값 ↔ 구간 안 정답 기록 | 표본 수는 차이 0, 나머지는 run 전체 줄과 같은 허용 폭 |
| 초당 요청 수 | `summary.rps` ↔ 구간 안 정답 기록 수 ÷ `measured_seconds` | 정답 × 0.5% 양쪽 |

「구간 시작」의 띠에는 실측 상수가 없다. 아래 한계 = 검증 도구가 run을 만드는 요청(`POST /api/runs`)을 보내기 직전에 읽은 벽시계 + (상승 + 버림), 위 한계 = 정답 서버가 첫 요청을 읽은 시각 + (상승 + 버림) + 1,000ms다. Handicap은 부하기 시작 시각에 (상승 + 버림)을 더해 초 단위로 올린 값을 구간 시작으로 삼는다(`crates/controller/src/steady.rs`의 `ceil_sec`). 부하기는 run이 만들어진 뒤에 시작하고 첫 요청보다 먼저 시작하므로 값은 이 띠 안이어야 한다. 띠의 폭은 run을 만든 때부터 첫 요청까지의 시간 + 1,000ms다(아래 실측에서 1,005–1,071ms). 벽시계를 읽지 못하면 이 줄은 「불일치」다. 이 벽시계 값은 보고서·`raw.json`·로그에 싣지 않는다.

리포트가 준 구간의 두 끝은 대상이 준 값이다. `start_ms`·`end_ms`가 정수가 아니거나, 그 초가 정답 기록의 첫 초 − 60초 ~ 끝 초 + 60초 밖이거나, 시작이 끝보다 앞이 아니면 그 값으로 아무것도 계산하지 않고 「유지 구간의 두 끝」 한 줄(값 없음, 「불일치」)만 낸다. `raw.json`의 그 시험에는 `steady`(`start_sec`·`end_sec`·`measured_seconds`, 초는 시험의 첫 초부터 센 번호)가 실린다.

`steady`는 VU가 부하기 한 대에 다 들어갈 때만 돈다: 돌리기 전에 대상의 `worker_capacity_vus`를 읽어 VU 수보다 작으면 「돌리지 않음」, 풀 모드 대상이면 「돌리지 않음」, 설정을 읽지 못하면 「실행 실패」다.

**60초를 넘는 응답(`over60`).** Handicap은 응답 시간을 60초까지만 기록한다. 이 시험에서 정답 쪽 응답 시간 표본은 60초로 자른 뒤 평균·백분위·표준편차를 낸다(다른 시험에는 60초 이상인 표본이 없어 값이 같다). 달라지는 줄:

| 줄 | 값 | 한계 |
|---|---|---|
| 본문까지 최대 · 헤더까지 최대 | 리포트의 `max_us` | 기대값 60,000,000µs, 차이 0 |
| 잘림 표시 | `summary.stats.capped`(참 1 · 거짓 0 · 없으면 값 없음) | 기대값 1 |
| 잘림 표시가 붙은 초 수(소제목 「초별」) | `windows`에서 `capped`가 참인 초의 수 ↔ 60초 이상인 응답이 든 정답 쪽 초의 수 | 차이 0. 덧말에 정답 서버의 실제 최대 |

초별 응답 시간 줄 넷(평균·p50·p95·p99)은 이 시험에서 내지 않는다(초별 건수 줄 다섯은 그대로다). 60초 이상인 정답 표본이 없으면 「실행 실패: 60초를 넘는 응답이 기록되지 않음」, 59초 이상 60초 미만인 표본이 있으면 「실행 실패: 59초 이상 60초 미만인 응답이 있어 잘림을 판정할 수 없음」이다. 돌리기 전에 대상의 `run_backstop_grace_seconds`를 읽어 60초 미만이면 「돌리지 않음」, 읽지 못하면 「실행 실패」다(풀 모드·붙기 방식에서도 읽는다).

**처음 돌려 보기(2026-12-07, 상수를 넣기 전).** 릴리즈 빌드 `--only steady --dump-requests` 한 번: 「110 / 110 항목 일치」, 유지 구간 요청 수 10,488건, 측정 초 수 14, 구간 시작 11,000ms(띠 10,751–11,791ms). `--only over60 --dump-requests` 한 번: 「32 / 32 항목 일치」, 요청 1,537건, 잘림 표시 1, 최대 60,000,000µs, 잘림 표시가 붙은 초 1, 정답 서버의 실제 최대 61,002.605ms, 실행 62.11초. 짧은 판 조건(디버그 빌드 `--suite short --only steady`) 한 번: 「110 / 110」, 유지 구간 요청 수 721건, 측정 초 수 4, 구간 시작 2,000ms(띠 1,173–2,244ms).

**허용 폭 실측(같은 날, 같은 기기 — macOS · Apple M4 Pro).**

- 전체 판(릴리즈 빌드): `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --dump-requests --out <스크래치 폴더>/full-<n>`을 n = 1..5로. 5번 모두 종료 코드 0·「830 / 830 항목 일치, 실행 실패 0건」, 길이 502초·502초·502초·502초·501초. `steady`의 요청 수는 17,213–17,341건(유지 구간 안 10,462–10,558건), 초는 26개. `over60`의 요청 수는 1,561–1,649건, 초는 12개, 정답 서버의 실제 최대는 61,001.353–61,002.477ms. 두 시험의 깨어남 지연 p99.9는 `steady` 343–1,711µs · `over60` 317–912µs. 「PC가 바빴다」 표시가 찍힌 실행이 2번 있었다(네 번째: `conn_close`·`loop`·`branch`·`steady`·`fanout_rate`·`fanout_vu`, 다섯 번째: `errors`·`slow_body`·`arrival`·`fanout_vu`) — 판정은 모두 「일치」였고 까닭은 확인하지 못했다.
- 짧은 판(디버그 빌드): `./target/debug/handicap-verify --spawn ./target/debug/controller --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/short-<n>`을 n = 1..10으로. 10번 모두 종료 코드 0·「313 / 313 항목 일치」, 26–27초. `steady`는 1,037–1,102건(유지 구간 안 675–730건), 초 7개. 「PC가 바빴다」 표시는 7번의 실행에 찍혔다(`steady`에는 다섯 번째 한 번 — p99.9 10,777µs, 그 실행도 「313 / 313」).
- 표: `python3 scripts/measurement-tolerances.py <raw.json 다섯>`과 `python3 scripts/measurement-tolerances.py --short <raw.json 열>` — 둘 다 종료 코드 0.

| 상수 | 칸 | 실측 최대 차이 | 정한 값 | 코드 |
|---|---|---|---|---|
| `a_us` | steady 헤더까지 최소·평균·p50·p90·p95·p99 | 294 · 200 · 216 · 221 · 242 · 303µs | 900 · 600 · 700 · 700 · 800 · 1,000µs | `full_a_us` |
| `a_us_body` | steady 본문까지 최소·평균·p50·p90·p95·p99(run 전체 줄과 유지 구간 줄을 한 칸으로) | 298 · 238 · 250 · 258 · 272 · 303µs | 900 · 800 · 800 · 800 · 900 · 1,000µs | `full_body_a_us` |
| `a_us` | over60 헤더까지 최소·평균·p50·p90·p95·p99 | 224 · 317 · 198 · 445 · 467 · 445µs | 700 · 1,000 · 600 · 1,400 · 1,500 · 1,400µs | `full_a_us` |
| `a_us_body` | over60 본문까지 최소·평균·p50·p90·p95·p99 | 229 · 329 · 206 · 461 · 507 · 461µs | 700 · 1,000 · 700 · 1,400 · 1,600 · 1,400µs | `full_body_a_us` |
| `a_us(P50)` 짧은 판 | steady 헤더까지 · 본문까지 | 959 · 975µs | 10,000 · 10,000µs | `short_p50_a_us` · `short_body_p50_a_us` |
| `stdev_a_us` | steady 본문까지 표준편차(표본 셋 × 두 기준을 한 칸으로) | 0 ~ +5µs | 아래쪽 300µs · 위쪽 300µs | `full_stdev_a_us` |
| `stdev_a_us` | over60 본문까지 표준편차 | 0 ~ +363µs | 아래쪽 300µs · 위쪽 1,100µs | `full_stdev_a_us` |
| `second_mean_a_us` | steady 초별 평균(고른 초 104개) | +106 ~ +304µs | 1,000µs | `full_second_mean_a_us` |
| `second_pct_a_ms` | steady 초별 p50(고른 초 124개) | −0.857 ~ +0.293ms | 1ms | `full_second_pct_a_ms` |
| `second_pct_a_ms` | steady 초별 p95(고른 초 123개) | −0.813 ~ +0.321ms | 1ms | `full_second_pct_a_ms` |
| — | steady 초별 p99(고른 초 105개) | −0.802 ~ +0.320ms | 위쪽은 판정하지 않음 | — |

규칙은 기존과 같다. 최대의 위쪽은 판정하지 않는다(`steady` 5번의 최대 차이 434µs). `over60`의 최대·잘림 표시는 기대값 줄이라 상수가 없다. `over60`의 표준편차는 5번 모두 +354 ~ +363µs였다(정답 1,476,805–1,517,819µs). `over60`의 p90·p95 위쪽 여유(헤더까지 1,400 · 1,500µs, 본문까지 1,400 · 1,600µs)는 정답 값의 10%를 넘는다(p90 11.5% · p95 13%). plan은 이 경우 차이가 실행마다 크게 다르면 멈춰 묻도록 했다. 본문까지 차이는 실측 5번에 p90 189–461µs · p95 201–507µs였고, 처음 돌려 보기 1번과 상수를 넣은 뒤 6번(붙기 방식 포함)을 더한 12번에서는 p90 186–481µs · p95 201–549µs였다(모두 양수, 12번 모두 「일치」, 정답 값 p90 12,071–13,102µs · p95 12,162–13,250µs). 사용자 결정(2026-12-07): 조건을 바꾸지 않고 이 값을 그대로 둔다 — 이 두 칸은 Handicap이 1.4–1.6ms 더 크게 재도 「일치」로 나온다. 짧은 판 `steady`의 표준편차 차이는 10번에서 +14 ~ +2,441µs였다(가장 큰 값은 「PC가 바빴다」 표시가 찍힌 다섯 번째 실행, 판정하지 않는다). 기존 시험 18개의 상수는 바꾸지 않았다.

「구간 시작」의 값과 두 한계(시험의 첫 초부터 센 ms):

| 실행 | 아래 한계 | 값 | 위 한계 |
|---|---|---|---|
| 전체 판 1–5 | 10,060 · 10,888 · 10,765 · 10,625 · 10,259 | 11,000(5번 모두) | 11,070 · 11,898 · 11,772 · 11,631 · 11,266 |
| 짧은 판 1–10 | 1,464 · 1,762 · 1,800 · 1,872 · 1,156 · 1,544 · 1,836 · 1,859 · 1,929 · 1,976 | 2,000(10번 모두) | 2,472 · 2,770 · 2,808 · 2,880 · 2,163 · 2,552 · 2,844 · 2,867 · 2,937 · 2,984 |

「측정 초 수」는 전체 판 5번 모두 14(띠 14–15), 짧은 판 10번 모두 4(띠 4–5)였다.

스크립트(`scripts/measurement-tolerances.py`)는 이 조각에서 다섯을 고쳤다: `--short`가 `steady`의 p50 줄을 낸다 · 소제목 「유지 구간」의 응답 시간 줄을 같은 시험의 소제목 없는 줄과 같은 칸으로 모은다 · 띠 줄(「구간 시작」)을 `b_ms`에 섞지 않는다 · `over60`의 `seconds`로는 초별 응답 시간 차이를 내지 않는다 · 기대값 줄(`reference`가 `expected`)은 단위와 무관하게 차이가 0이 아니면 문제로 세고 상수를 내는 데 쓰지 않는다. 고치기 전후에 `docs/measurement/2026-12-07-macos-timeaxis/raw.json`으로 두 갈래(기본·`--short`)의 표준 출력·표준 오류를 `diff`해 같음을 확인했다.

상수를 넣은 뒤 확인(같은 날):

- `--only steady` 5번(릴리즈 빌드): 모두 「110 / 110 항목 일치」. 구간 시작 11,000ms, 띠의 아래 한계 10,023–10,721ms · 위 한계 11,034–11,735ms. 표준편차 차이 −2 ~ +3µs.
- `--only over60` 3번: 모두 「32 / 32 항목 일치」. 요청 1,647–1,653건.
- 전체 판 두 번(릴리즈 빌드): 둘 다 종료 코드 0·「830 / 830 항목 일치, 실행 실패 0건」, 502초·502초(조각 A까지 414초 — 두 시험이 88초를 더했다). 두 번째 실행에서 `slow_body`에 「PC가 바빴다」 표시가 찍혔다.
- 두 번째 실행의 `report.html`을 인쇄 규칙을 입힌 폭 718px 창에서 쟀다: 칸 6,070개 가운데 넘친 칸 0개, 넘친 표 0개(표 21개, 행이 가장 많은 표 124행), 보고서 판 오른쪽을 넘는 요소 0개. 「구간 시작」의 띠 칸(`10,630.0ms–11,638.0ms 아래–위 한계`)은 폭 140px에 두 줄(43px)이다. 표본 보고서(`VERIFY_SAMPLE_OUT`)도 같은 방법으로 쟀다: 칸 286개 가운데 넘친 칸 0개, 표 6개 모두 판 폭(703px). 화면 규칙으로 폭 718px 창(내용 폭 669px)에서는 표본 보고서의 `steady` 표가 820px로 넘친다(ms 단위 띠 칸이 줄을 바꾸지 않는다) — 화면 규칙 폭 1,280px에서는 표 914px·판 978px로 들어간다.
- 붙기 방식: 같은 릴리즈 빌드의 컨트롤러를 `--rest 127.0.0.1:8099 --grpc 127.0.0.1:8098 --worker-mode subprocess`로 따로 띄우고 `--controller http://127.0.0.1:8099 --suite full --only steady` → 「110 / 110」(구간 시작 11,000ms, 띠 10,993–11,998ms), `--only over60` → 「32 / 32」. 이어 그 컨트롤러의 `run_backstop_grace_seconds`를 30으로 바꾸고 `--only over60` → 「0 / 0 항목 일치, 실행 실패 0건, 돌리지 않음 1건」(사유 「대상 설정(run 감시 여유 30초)이 61초 응답을 기다리기에 짧다(60초 이상이어야 한다)」), `worker_capacity_vus`를 10으로 바꾸고 `--only steady` → 「돌리지 않음 1건」(사유 「대상 설정(부하기당 VU 수 10)으로는 VU 20이 부하기 여러 대로 나뉜다」). 두 번 모두 컨트롤러 로그가 한 줄도 늘지 않았다(28줄 그대로 — run이 만들어지지 않았다).
- 최종 리뷰 뒤 고친 코드(60초 자르기를 정답 표본을 만드는 모든 자리에, 「유지 구간」의 덧말 줄은 건수 줄에만, 아주 작은 `measured_seconds`는 「불일치」)로 전체 판을 두 번 더 돌렸다: 둘 다 종료 코드 0·「830 / 830 항목 일치, 실행 실패 0건」, 502초·502초. 짧은 판 테스트도 6번 더 통과했다(32.208–32.982초). 마지막 실행(구간 시작 11,000ms, 띠의 폭 1,010ms, 측정 초 수 14)을 `docs/measurement/2026-12-07-macos-timeaxis-b/`에 뒀다 — 위의 모양 실측은 덧말 줄을 고치기 전 보고서로 한 것이고, 고친 뒤 보고서는 「유지 구간」의 최대 줄 셋에서 덧말 줄이 빠진 것만 다르다(다시 재지 않았다).
- 짧은 판 테스트: `cargo nextest run -p handicap-controller --test measurement_truth_test`를 23번 — 모두 통과, 31.298–32.365초(`steady`로 바꾸기 전 세 번은 28.347초 · 28.010초 · 28.020초 — 약 3.5초 늘었다). 이 테스트는 「유지 구간」의 모든 줄이 「일치」인지를 보므로 23번 동안 「구간 시작」·「측정 초 수」가 한 번도 띠를 벗어나지 않았다.

## 4. 판정하지 않는 칸과 이유

- **최대의 위쪽**: 어느 시험이든 최대는 아래쪽만 판정한다. 새 연결 요청의 연결 시간이 최대 자리에 들어가도 정답 쪽이 볼 수 없다(spec R13). 시험마다 5번 중 최대 차이는 위 「상수 도출 표」의 `Max` 줄에 있다.
- **`timeout`·`conn_close`의 위쪽 전부**: 요청 대부분(`conn_close`는 전부)이 새 연결이다. 아래쪽 한계만 판정한다.
- **새 연결이 백분위 자리에 몰릴 때**: 위 규칙(k ÷ n ≥ (1 − q) ÷ 2)이면 그 실행에서 그 칸의 위쪽은 판정하지 않고 보고서에 「위쪽은 판정하지 않음(새 연결 요청 포함)」이라 적는다.
- **짧은 판의 위쪽**: p50(`fixed`·`errors`·`steady`의 두 기준, `steps`·`fanout_vu`의 run 전체·스텝별)을 뺀 모든 응답 시간 칸은 아래쪽만 판정한다. 초별 응답 시간과 표준편차도 짧은 판에서는 위쪽을 판정하지 않는다.
- **초별 p99의 위쪽**: 어느 판에서도 판정하지 않는다. 한 초의 p99는 위쪽 표본 몇 개가 정하고, 부하기 쪽의 짧은 멈춤 한 번이 그때 진행 중이던 요청 모두에 들어간다(3절 「초별 값·표준편차」).
- **유지 구간 기준의 헤더까지 통계**: 유지 구간 기준 리포트에서는 본문까지 통계만 맞댄다(스텝별 두 기준 통계는 run 전체 기준에서만 맞댄다). 부하기 여러 대·도착률 run의 유지 구간도 보지 않는다(`steady`는 부하기 한 대의 VU 고정 run이다).
- **`over60`의 초별 응답 시간**: 60초 응답이 든 초의 값은 잘린 값이라 초별 평균·백분위를 맞대지 않고 잘림 표시가 붙은 초의 수만 본다. 60초를 넘는 응답이 통과·실패 판정(SLO)에 어떻게 들어가는지도 보지 않는다.
- **초 경계에 걸린 요청의 초 배정**: 경계 피하기가 응답을 초 가운데 구간에만 내보내므로, 초 경계 앞뒤 10ms 안에 끝난 요청이 어느 초로 가는지는 보지 않는다.
- **정답 서버가 볼 수 없는 것**: Handicap이 요청을 만들기까지의 시간, 클라이언트 쪽 큐 대기는 이 검사가 보증하지 않는다. 헤더까지 기준을 고른 run의 요약·판정 값은 직접 맞대지 않는다(헤더까지 값은 스텝별 두 기준 통계에서만 맞댄다). 처리량의 분모도 다르다(리포트는 run 시작–종료 시각, 정답 쪽은 첫 요청–마지막 요청을 읽은 시각).

그 밖의 운영체제: 근거 실측이 있는 것은 위의 macOS 한 대뿐이다. Windows·Linux에서는 이 값을 그대로 쓰고 보고서의 「측정 정의」에 그 사실이 적힌다.

## 5. 허용 폭을 넘었을 때

허용 폭을 올려 통과시키지 않는다(spec R20). 건수가 어긋났거나(허용 폭 0), 응답 시간이 한계를 넘었거나, 「실행 실패」가 나온 경우 모두 다음 순서로 한다.

1. 결과 폴더(`report.html`, `raw.json`)를 지우지 말고 보존한다.
2. `--dump-requests`를 붙여 같은 명령으로 다시 돌려 재현되는지 본다. `requests-<시험>.csv`에 요청별 기록이 있다.
3. 보고서의 그 시험에 「이 시험이 도는 동안 PC가 바빴다」 글이 붙었는지, `raw.json`의 `wake_delay`가 얼마인지 본다(아래 「PC 상태」). 붙었다면 PC를 조용히 한 뒤 다시 돌린다. 허용 폭은 그대로 둔다.
4. 그 시험에 「이 시험이 도는 동안 PC가 멈춘 때가 있었다」 글이 있는지 본다(아래 「멈춤」). 있으면 글의 「멈춤이 있던 초」가 어긋난 초(또는 그 앞 초)와 겹치는지 본다 — 어긋난 초별 줄의 덧말 끝에도 같은 초 번호가 붙는다. 겹쳐도 허용 폭은 그대로 두고 다시 돌린다. 겹친다는 것은 「섞였을 수 있다」까지이고 원인이라는 증거는 아니다.
5. 재현되면 Handicap의 결함인지, 측정 정의의 차이인지(예: 연결을 맺는 시간, 분모의 정의) 가려서 사람에게 보고한다. 한 번만 넘고 재현되지 않으면 그 사실과 값을 함께 보고한다.
6. 새 실측으로 상수를 바꿀 때는 이 문서의 표와 `tolerance.rs`(헤더까지 `full_a_us`·`short_p50_a_us`, 본문까지 `full_body_a_us`·`short_body_p50_a_us`, 구조 시험 `full_step_a_us`·`short_step_p50_a_us`·`full_group_a_ms`, 초별 값·표준편차 `full_second_mean_a_us`·`full_second_pct_a_ms`·`full_stdev_a_us`·`default_edge_margin_ms`)와 `compare_test.rs`의 `measured_constants_are_pinned`·`timeaxis_constants_are_pinned`·`timeaxis_b_constants_are_pinned`·`compare_structured_test.rs`의 `structure_constants_are_pinned` 테스트를 같은 커밋에서 바꾸고, 어느 운영체제에서 몇 번 돌렸는지 적는다.

### PC 상태(깨어남 지연, 2026-12-06)

보고서의 시험별 상세 제목 줄에 「깨어남 지연 p99.9 … · 최대 …」가 있고, `raw.json`의 시험마다 `wake_delay`(`samples`, `p50_us`, `p99_us`, `p999_us`, `max_us`, `busy`, 그리고 아래 「멈춤」의 `stall_limit_us`·`stalls`)가 있다. 시험이 도는 동안 검증 도구의 스레드 하나가 1ms 잠들기를 되풀이하며 깨어나야 할 시각보다 얼마나 늦게 깨어났는지를 잰 값이다(`crates/verify/src/wake.rs`). **판정에는 쓰지 않는다.** 불일치가 났을 때 그 시험 동안 PC가 다른 일로 바빴는지를 함께 보려고 싣는다. macOS에서 p99.9가 1,700µs 이상이면 그 시험에 「이 시험이 도는 동안 PC가 바빴다」 글을 붙이고 `busy`를 `true`로 적는다. 다른 운영체제는 기준을 잰 적이 없어 값만 싣고 `busy`는 `null`이다(잠들기의 정밀도가 운영체제마다 다르다).

넣은 까닭: 위 「`parallel`의 `z`를 20ms로 바꾼 까닭」에 적은 `arrival` p99 불일치(504 / 506)의 원인을 찾다가, 같은 바이너리(커밋 `61e45251`)로 전체 판을 두 번 돌렸다. CPU를 태우는 프로세스(`yes > /dev/null`) 12개를 함께 띄운 판은 「483 / 506」이었고 어긋난 23항목은 모두 Handicap 값이 더 큰 쪽의 p90–p99였으며 건수는 하나도 어긋나지 않았다. 아무것도 띄우지 않은 판은 「506 / 506」이었다. 이 PC는 12코어다. 정답 서버는 요청을 다 읽은 뒤부터 응답을 내보내기 직전까지만 재고 부하기는 보내기 시작부터 다 받을 때까지 재므로, CPU가 밀려 늦어진 시간은 부하기 쪽 값에 더 많이 들어간다고 본다(구간별로 따로 재서 확인한 것은 아니다). **처음의 `arrival` 불일치가 이 때문이었는지는 확인하지 못했다** — 그 실행 때 무엇이 CPU를 썼는지 기록이 없고, 그 실행은 `arrival` 한 시험만 8ms 벌어진 반면 CPU를 태운 판들은 여러 시험이 1–3ms씩 벌어졌다.

기준 1,700µs의 근거(같은 PC, 이 변경을 얹은 릴리즈 빌드, 전체 판, `--dump-requests`):

| 조건 | 판 수 | 결과 | 시험별 깨어남 지연 p99.9 |
|---|---|---|---|
| 아무것도 안 띄움 | 3 | 3번 모두 506 / 506 | 269–542µs (시험 42개) |
| CPU 태우는 프로세스 12개 | 1 | 493 / 506 | 4,500–6,115µs (시험 14개) |

- 기준 = 조용한 판의 최댓값 542µs × 3 = 1,626µs를 100µs 단위로 올림 = 1,700µs(허용 폭과 같은 규칙).
- 조용한 판의 값은 시험마다 두 무리로 갈렸다: p50이 254–257µs인 시험과 505–507µs인 시험. 한 판 안에서도 도중에 바뀌었다. 까닭은 확인하지 않았다. 두 무리 모두 506 / 506이었다.
- 조용한 판에서도 최댓값은 한 번씩 튄다(42개 시험 가운데 가장 큰 값 11,869µs, 그 시험의 p99.9는 293µs). 그래서 최댓값이 아니라 p99.9로 가른다.
- p99.9를 넣기 전 빌드로 같은 4판을 한 번 더 돌린 값(p99만 있다): 조용한 3판 p99 260–270µs(3번 모두 506 / 506), CPU를 태운 판 p99 3,178–3,605µs(490 / 506).
- 기준을 1,700µs로 넣은 빌드(커밋 `0d7f87ab`)의 확인 실행 한 번: 506 / 506, 시험별 p99.9 618–1,390µs, 「바빴다」 표시 0개. 위 조용한 3판(269–542µs)보다 높았는데 이 실행 때는 PC의 다른 프로세스를 적어 두지 않아 까닭을 모른다. 기준은 위 3판의 값으로 정한 그대로 두었다. 조용하다고 여긴 PC에서도 값이 기준의 0.8배까지 오른 실행이 있었다는 뜻이므로, 이 표시는 「바쁘지 않았다」의 증거로 쓰지 않는다.
- CPU를 태운 판에서 어긋난 항목은 판마다 달랐다(23개 · 16개 · 13개). 「바빴다」 표시가 붙은 시험이 모두 어긋나는 것은 아니다.
- 한계: 이 값은 검증 도구의 스레드가 늦게 깨어난 것만 본다. 디스크·네트워크 스택·부하기 프로세스만 겪은 멈춤은 드러나지 않을 수 있다. 1초보다 훨씬 짧은 몰림은 p99.9에도 안 잡힐 수 있다(30초 시험의 표본은 약 2만 개이고 p99.9는 위에서 약 20번째 값이다) — 그때는 `max_us`와 아래 「멈춤」을 본다.

#### 멈춤(2026-12-09, verify-stall)

**뜻.** 위 깨어남 지연에서 1ms 잠들기가 기준(macOS 5,000µs, `wake.rs`의 `stall_limit_us`) 이상 늦게 깨어난 때를 멈춤 하나로 센다. 멈춤이 한 번이라도 있으면 그 시험에 「이 시험이 도는 동안 PC가 멈춘 때가 있었다」 글(횟수 · 가장 긴 길이 · 멈춤이 있던 초와 그 초의 가장 긴 길이)을 붙이고, 보고서 요약에 「멈춤이 있었던 시험: n, …」 줄을, 터미널 요약 줄 다음에 「멈춤이 있었던 시험: `<id>`(N번, 가장 긴 X), …」 줄을 낸다. 짧은 판 테스트(`measurement_truth_test`)도 같은 줄을 표준 오류에 찍는다. **판정·허용 폭·종료 코드는 바꾸지 않는다.** 「PC가 바빴다」(p99.9)가 못 보는 짧은 멈춤을 보려고 넣었다.

- 초 번호는 정답 서버가 첫 요청을 읽은 초부터 센 번호(0부터)이고 초별 줄의 번호와 같다. 멈춤이 가린 구간은 잠들기 직전부터 깨어난 때까지(늦은 시간 + 1ms)이고, 두 초에 걸친 멈춤은 두 초에 모두 적는다. 초마다의 수는 그 초에 걸친 멈춤 수, 시험 전체 횟수는 멈춤 낱개 수다.
- 번호를 붙이는 초는 「요청 구간」(첫 요청을 읽은 초 – 마지막 응답을 내보낸 초) 안의 초뿐이다. 그 밖(run 만들기·리포트와 파일 받기 동안)의 멈춤은 「요청 구간 밖: N초(가장 길게 X)」로 멈춤이 있던 초의 수만 적는다.
- 초 목록은 가장 긴 길이가 큰 순으로 20개(`MAX_STALL_SECONDS`)까지만 싣고 나머지는 「그 밖 N초」다.
- 비교 시험과 정답 기록이 빈 시험(실행 자체가 실패)은 번호 없이 횟수와 가장 긴 길이만 적는다.
- 초마다의 수로 만든 초별 줄(건수 넷 — 요청 수·상태 코드별 수 등 「…가 다른 초」 줄 — 과 초별 응답 시간 줄, `compare.rs`의 `second_row_has_numbers`)이 어긋나면 그 덧말 끝에 「 · 멈춤이 있던 초: a, b, …」가 붙는다. 일치인 줄, 유지 구간의 줄, 「리포트에 초별 창이 없음」 줄, 「요청이 있는 초 수」 줄, 「잘림 표시가 붙은 초 수」 줄에는 붙지 않는다(그 덧말에는 초 번호가 없다). 초별 응답 시간 줄의 덧말이 「가장 큰 차이 없음」일 때도 붙는다(리포트가 그 통계를 어느 초에도 주지 않은 때). 초별 응답 시간 줄의 덧말은 가장 어긋난 초 하나만 적으므로, 그 초가 멈춤 목록에 없다고 다른 초가 멈춤과 무관하다는 뜻은 아니다.
- 보고서·`raw.json`·터미널에 절대 시각은 싣지 않는다(초 번호와 길이만).

**`raw.json`.** `wake_delay.stall_limit_us`(기준, 기준이 없는 운영체제는 `null`)와 `wake_delay.stalls`(기준이 없으면 `null`). `stalls`는 `count`(시험 전체 멈춤 수) · `max_us` · `seconds`[`{second, count, max_us}`, 번호 순, 20개까지] · `hidden_seconds` · `outside` = `{"seconds": n, "max_us": n}`. 번호가 없는 시험은 `count`·`max_us`만 있다.

**못 보는 것.** 재는 스레드는 하나이고 검증 도구가 도는 PC만 잰다. 기준보다 짧은 멈춤, 다른 스레드만 밀린 때, 붙기 방식에서 Handicap이 도는 다른 PC의 멈춤은 보지 못한다. **이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다.** 표시가 있다는 것도 불일치의 원인이라는 증거는 아니다 — 아래 실측의 21번은 표시가 있든 없든 모두 일치였다. macOS 밖은 기준을 잰 적이 없어 표시하지 않는다.

**기준 5,000µs의 근거.** 출발값은 경계 피하기 여유 10ms(`default_edge_margin_ms`)의 절반이고, 2026-12-09에 `steady` 불일치의 원인을 좁힐 때 따로 띄운 감시 프로세스가 쓴 값이며(roadmap §B123 (0) — `steady` 20번 동안 5ms 넘는 멈춤 16번, 가장 긴 것 18.6ms), 붙기 방식 불일치 실행의 가장 긴 깨어남 지연 7,074µs를 잡는 값이다. 아래 실측을 보고 사용자가 5ms를 그대로 두기로 정했다(2026-12-09 — 10ms로 올리는 안과 더 낮추는 안을 함께 물었다). 이 값도 실측과 사용자 결정으로만 바꾼다.

**실측(2026-12-09, macOS, 12코어, 릴리즈 빌드, 띄우기 방식, 커밋 `0166503e`).** 이 세션(Claude Code)만 켜 두고 도는 동안 다른 명령은 돌리지 않았다. `steady` 첫 실행 때 load average가 5.33(릴리즈 빌드 직후)이었고 9번째부터 1 안팎이었다.

- `./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --only steady --out <스크래치 폴더>/stall-steady-<n>`을 n = 1..20으로. 20번 모두 종료 코드 0·「132 / 132 항목 일치, 실행 실패 0건」, 한 번에 26–27초(합 527초).
  - 멈춤이 있던 실행은 20번 가운데 7번(1·3·5·7·11·17·18번째), 멈춤은 모두 9번 — 527초에 9번, 분당 1.02번.
  - 실행별 (횟수, 가장 긴 길이, 초 번호): 1번째(1, 5,110µs, 5) · 3번째(1, 6,108µs, 6) · 5번째(1, 5,273µs, 6) · 7번째(3, 18,527µs, 8) · 11번째(1, 5,972µs, 22) · 17번째(1, 17,507µs, 8) · 18번째(1, 7,964µs, 15). 요청 구간 밖의 멈춤은 0.
  - 멈춤이 없던 13번의 깨어남 지연 최댓값은 1,177–4,146µs. 20번의 p99.9는 320–924µs이고 「PC가 바빴다」 표시는 0번.
- 전체 판 한 번(같은 명령에서 `--only steady`를 뺀 것): 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」, 620초. 줄 수는 앞 조각과 같다(이 조각은 판정 줄을 더하지 않는다).
  - 표시가 붙은 시험은 24개 가운데 4개: `mixed`(1번, 10,370µs, 초 3) · `slow_body`(1번, 6,413µs, 초 8) · `timeout`(1번, 6,365µs, 초 12) · `over60`(1번, 5,104µs, 초 61). 비교 시험 넷은 `seconds` 키가 없다. 「PC가 바빴다」 표시는 0개.
- 이 21번에는 불일치가 없었다. 그래서 「어긋난 초와 멈춤이 있던 초가 겹치는 실제 보고서」는 보지 못했고, 어긋난 줄의 덧말은 표본 보고서와 단위 테스트로만 확인했다.
- 무엇이 PC를 멈추는지는 찾지 않았다.

## 6. 릴리즈 때

1. 릴리즈 대상 커밋에서 전체 판을 돌린다: `just verify-measurement --out /tmp/release-verify`. 종료 코드가 0이 아니면 릴리즈를 멈추고 5절로 간다.
2. 결과 폴더에는 `raw.json`과 (`--dump-requests`를 줬다면) 요청 기록이 함께 있다. **`report.html` 한 파일만** GitHub Release에 붙인다(출력 폴더를 통째로 올리지 않는다). 예: `gh release upload v<버전> /tmp/release-verify/report.html`.
3. 이 일은 자동이 아니다. 릴리즈 절차(`docs/dev/tauri-desktop-build.md`)에서 손으로 한다.

## 7. 내보낸 파일(verify-export)

### 무엇을 맞대는가

정답 서버 → 리포트 JSON은 앞의 절들이 맞댄다. 이 절은 리포트 JSON → 내려받은 파일을 맞댄다. 파일의 값은 리포트 값을 옮겨 적은 것이라 허용 폭 없이 정확히 같아야 하고, 그 물음은 정답 서버 없이도 답이 난다. 그래서 시험이 끝나 리포트를 받은 뒤 같은 run의 `report.csv`를 받아(새 run은 만들지 않는다) 같은 기준의 리포트 JSON과 칸 하나하나 맞댄다. 파일은 늘 기본 표본 기준이라 표본 인자 없이 받은 리포트와 맞댄다(`export_plan`). 통과한 요청과 실패한 요청을 나눠 기록한 run(이 도구가 만드는 run은 모두 그렇다)에서 기본 표본은 통과한 요청이다. 유지 구간을 준 시험(`steady`)은 `?basis=whole`·`?basis=steady`로 파일을 둘 받아 각각 같은 기준의 리포트와 맞댄다. `report.xlsx`도 같은 방식으로 받아 시트마다 맞댄다.

### 묶음과 칸을 맞대는 약속

묶음마다 보고서 줄 하나(소제목 「내보낸 파일」)를 낸다. 값은 어긋난 칸 수, 기대값 0이고 덧말 칸에 「맞댄 칸 n」을 적는다. 시험 20개(짧은 판은 6개) 모두에서 하며, 「돌리지 않음」인 시험은 파일을 받지 않는다. 파일은 시험을 돌리는 단계(`execute`)의 끝, 리포트를 받은 뒤에 받으므로 그 단계에서 실패한 시험은 파일을 받기 전에 끝나거나 받은 파일을 버린다. 그 단계를 마친 뒤 「실행 실패」가 된 시험(비교 단계에서 「실행 실패」가 된 시험, `worker_capacity_vus` 설정을 되돌리지 못한 시험)은 파일을 이미 받았지만 줄을 만들지 않는다. 어느 「실행 실패」도 내보낸 파일 줄을 내지 않는다. `steady`는 줄 이름 앞에 「run 전체 기준 」·「유지 구간 기준 」이 붙는다.

| 묶음 | 있어야 하는 때 | 줄의 열쇠 | 맞대는 리포트 값 |
|---|---|---|---|
| 스텝 표와 전체 줄 | 늘 | `step_id`(전체 줄은 `*`) | `steps[]`·`summary`의 건수·오류 수·`stats` |
| 실패 종류 묶음 | 리포트에 `failure_kinds` 키를 가진 스텝이 하나라도 있을 때만(없는 옛 run은 묶음이 없어야 한다) | (`step_id`, `failure_kind`) — 머리 첫 두 칸이 `step_id`·`failure_kind`인 블록 | 스텝별 `failure_kinds`의 건수, 키가 없고 `error_count` > 0인 스텝은 `not_recorded` 줄(건수 칸 비움). 머리글 3칸도 맞댄 칸으로 센다 |
| 준비 스텝 블록 | 리포트에 `setup`이 있을 때만 | `setup_step_id` | `setup.ok`·`failed`·`interrupted`, `setup.steps[]` |
| 응답 시간 기준 줄 | 리포트에 `latency_basis`가 있을 때만 | — | `latency_basis.selected` |
| 연결 방식 줄 | 리포트에 `connections`가 있을 때만 | `connection_mode` · `connections_opened_whole_run` | `connections.mode`·`connections.opened`(null이면 빈칸) |
| XLSX · 시트 구성 | 늘 | 시트 이름 | 있어야 하는 시트(`Summary`·`Steps`·`Windows`·`Status`는 늘, `FailureKinds`는 `failure_kinds` 키를 가진 스텝이 있을 때, `Setup`은 `setup`이 있을 때, `Branches`는 `if_breakdown`이 비지 않을 때, `Insights`는 `insights`가 비지 않을 때, `Stairs`는 `stair`가 있을 때, `Other basis`는 `basis.window`가 있을 때) · 아는 이름 열 밖의 시트 · 같은 이름이 둘 |
| XLSX · 요약 시트 | 늘 | 이름(첫 칸) | 요약 숫자 13줄, `validity_level`·`validity_reason_kinds`, 기준 이름·상태·구간 줄, `latency_sample`·`latency_basis`·`connection_mode`·`connections_opened_whole_run` |
| XLSX · 스텝 시트 | 늘 | `step_id`(전체 줄은 `*`) | CSV 스텝 표와 같다 |
| XLSX · 실패 종류 시트 | CSV 실패 종류 묶음과 같은 때 | (`step_id`, `failure_kind`) | CSV 실패 종류 묶음과 같다(`count`는 숫자 칸, `not_recorded` 줄은 빈 칸). 머리글 5칸도 맞댄 칸으로 센다 |
| XLSX · 준비 스텝 시트 | 리포트에 `setup`이 있을 때만 | `step_id` · 실패 종류 표는 `failure_kind` | 앞 세 줄, 스텝 줄 일곱 칸(`status_counts` 포함), 실패 종류 표 |
| XLSX · 초별 값 시트 | 늘 | (`ts_second`, `step_id`) | `windows[]` |
| XLSX · 상태 코드 시트 | 늘 | `status` | `status_distribution` |
| XLSX · 분기 시트 | `if_breakdown`의 분기가 하나라도 있을 때만 | (`step_id`, `branch`) | `if_breakdown[].branches[]` |
| XLSX · 다른 기준 시트 | 리포트에 `basis.window`가 있을 때만 | 이름 · `step_id` | 첫 줄의 기준 이름 = 반대 기준, 반대 기준 리포트의 `summary`·`steps[]` |

XLSX 줄은 같은 기준의 CSV 줄 뒤에 붙는다. 맞대는 시트는 아홉(`Summary`·`Steps`·`FailureKinds`·`Setup`·`Windows`·`Status`·`Branches`·`Insights`·`Other basis`)이고 `Stairs`는 있고 없음만 본다. `Insights` 시트의 약속은 아래 「진단 내보내기」 소절에 있다. 파일의 칸은 「형을 담은 글자」로 바꿔 CSV와 같은 틀(`Bundle`)에서 맞댄다.

| XLSX 칸 | 약속 |
|---|---|
| 숫자 칸 | 파일의 숫자와 리포트의 정수가 비트까지 같다(가장 짧은 십진 글자가 같으면 같다). 글자 칸에 든 숫자(`"20"`)·참거짓 칸에 든 글자(`"true"`)는 불일치이다. 2^53을 넘거나 유한하지 않은 값은 불일치이다 |
| 통계 칸 | µs 정수 `u`에 대해 `u as f64 / 1000.0`과 같다. `capped`는 참거짓 칸 |
| 빈 칸 | `Steps`·`Summary`·`Other basis`의 통계 아홉 칸은 그 줄에 `stats`가 없거나, 리포트의 `sample.default`가 `passed`이고 건수 = 오류 수이면 칸이 없어야 하고, 아니면 차 있어야 한다. `Windows`의 `p50_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`capped`는 `sample.default`가 `passed`이고 건수 = 오류 수일 때 칸이 없어야 한다. 어긋나면 불일치이다. `validity_reason_kinds`(이유가 없을 때)·`status_counts`(코드가 없을 때)도 칸이 없어야 한다 |
| 정수 ms 칸과 60초 자르기 | `Setup`의 `p50_ms`·`p95_ms`·`max_ms`, `Windows`의 `p50_ms`·`p95_ms`·`p99_ms`는 `min(리포트 값, 60000)`이다. `capped`는 `Setup`에서 세 값 가운데 하나라도 60,000 이상이면 참이고, `Windows`에서는 리포트의 `capped`가 참이거나 세 값 가운데 하나라도 60,000 이상이면 참이다 |
| `Windows`의 `mean_ms` | `mean_us ÷ 1000`, `mean_us`가 없으면 칸이 없다. 기본 표본이 통과한 요청이고 건수 = 오류 수인 줄은 `p50_ms`·`p95_ms`·`p99_ms`·`mean_ms`·`capped`가 모두 비어야 한다 |
| `status_counts` | 글자 `"코드: 건수, …"`를 코드 → 정수 맵으로 읽어 코드 글자순으로 다시 적은 글자와 비교한다 |
| 실패 종류 표 | 준비 스텝별 `failure_kinds`를 더한 맵의 줄이다 |
| `Other basis`의 기준 이름과 모양 | `basis` 줄의 값이 반대 기준 이름이다. 이름·값 줄은 첫 `step_id` 머리 줄 앞에서 이름으로 찾고, 스텝 표는 그 머리 줄 뒤에서 맞댄다. 줄의 순서와 사이의 빈 줄은 보지 않는다 |
| `over60`의 XLSX 줄 둘 | 「XLSX · 전체 줄의 최대」(60,000을 기대) · 「XLSX · 전체 줄의 잘림 표시」(참을 기대). `Steps` 시트 `*` 줄의 값을 읽는다 |
| 맞대지 않는 칸 | `Setup` 시트의 `name` 칸, `FailureKinds` 시트의 `name`·`label` 칸 |

리포트의 값을 읽지 못하면(정수가 아님 · 2^53 초과 · 유한하지 않음 · 글자가 아닌 `kind` · 참거짓이 아닌 `capped` · 배열이 아닌 `reasons` · 준비 스텝의 `status_counts` 열쇠에 든 `", "`나 `": "`) 기다리는 글자가 없고 그 칸은 어떤 파일 값과도 같지 않다. `capped` 키가 없으면 거짓으로 본다. `capped`를 읽는 규칙(없으면 거짓, 참거짓이 아니면 어떤 칸과도 같지 않음)은 CSV와 XLSX가 같은 함수(`capped_flag`)로 쓴다.

기다릴 줄을 리포트에서 만들 수 없으면 XLSX 묶음은 줄·맞댄 칸 없이 불일치 한 줄(값 없음, 맞댄 칸 0)로 사유를 적는다.

| 사유 | 묶음 |
|---|---|
| 리포트에 summary가 없음 | 요약 시트 |
| 리포트에 summary·steps가 없음 | 스텝 시트 |
| 리포트에 windows가 없음 | 초별 값 시트 |
| 리포트에 status_distribution이 없음 | 상태 코드 시트 |
| 리포트의 setup에 steps가 없음 | 준비 스텝 시트 |
| 반대 기준 리포트가 없음 | 다른 기준 시트 |
| 반대 기준 리포트에 summary·steps가 없음 | 다른 기준 시트 |
| 리포트의 스텝 줄이 너무 많음(10,000 초과) | 스텝 시트·준비 스텝 시트·다른 기준 시트 |
| 리포트의 초별 줄이 너무 많음(100,000 초과, `MAX_REPORT_WINDOWS`) | 초별 값 시트 |
| 리포트의 상태 코드 줄이 너무 많음(10,000 초과) | 상태 코드 시트 |
| 리포트의 분기 줄이 너무 많음(분기 합 10,000 초과) | 분기 시트 |
| 리포트의 실패 종류가 너무 많음(10,000 초과) | 준비 스텝 시트 |
| 리포트의 failure_kinds를 읽지 못함(객체가 아님) | 실패 종류 묶음·실패 종류 시트 |
| 리포트의 스텝 줄이 너무 많음(10,000 초과) · 리포트의 실패 종류 줄이 너무 많음(100,000 초과) | 실패 종류 묶음·실패 종류 시트 |

CSV 칸의 약속은 다음과 같다.

| 칸 | 약속 |
|---|---|
| 건수 칸 | 십진 정수 글자(`^[0-9]+$`)이고 리포트의 정수와 같다 |
| 통계 칸(ms 소수 3자리) | 리포트 `stats`의 µs 정수 `u`에 대해 글자가 「`u ÷ 1000`의 몫」 + `.` + 「나머지 세 자리」와 정확히 같다. `capped`는 글자 `true`·`false`이고, 리포트에 `capped` 키가 없으면 `false`, 있는데 참거짓이 아니면(`"yes"`·`1` 등) 어떤 글자와도 같지 않다 |
| 통계 칸이 빈 때 | 그 줄에 `stats`가 없거나, 리포트의 `sample.default`가 `passed`이고 건수 = 오류 수이면 아홉 칸이 모두 비어야 하고, 아니면 모두 차 있어야 한다. `sample`이 없는 리포트(옛 컨트롤러)는 기본 표본을 `all`로 본다 |
| 준비 스텝의 정수 ms 칸 | `p50_ms`·`p95_ms`·`max_ms`는 `min(리포트 값, 60000)`, `capped`는 세 값 가운데 하나라도 60,000 이상이면 참 |
| 응답 시간 기준 줄 | `latency_basis,<리포트의 selected>` |
| 연결 방식 줄 | 두 줄 `connection_mode,<리포트의 mode>` · `connections_opened_whole_run,<리포트의 opened>`(null이면 빈칸). 두 줄은 이름으로 찾는다. 쓰지 않은 줄(모르는 이름·같은 이름 둘째)이 있거나 한 줄에 칸이 더 있으면 어긋난 칸 1씩. 응답 시간 기준 줄과 서로 기대지 않는다. CSV에만 해당한다 |
| `over60`의 줄 둘 | 「CSV · 전체 줄의 최대」(기대값 `60000.000`) · 「CSV · 전체 줄의 잘림 표시」(기대값 참). 기대값은 리포트가 아니라 약속 값이다. 최대는 글자로 판정하므로 `60000.0`처럼 값이 같아도 글자가 다르면 불일치이고, 그때 덧말에 「파일 <글자>, 기대 60000.000」을 적는다 |

### 줄·칸이 어긋나는 여섯 가지와 세는 법

묶음마다 양쪽 방향으로 맞댄다. 리포트가 기다리는 줄·칸이 파일에 없어도, 파일에 리포트가 기다리지 않는 줄·칸이 있어도 어긋난 칸이다.

| 어긋남 | 세는 법 |
|---|---|
| 파일에 없는 줄 | 그 줄이 기다리던 칸 수만큼(스텝 표의 줄은 11칸) |
| 파일에 없는 칸(줄이 머리글보다 짧음) | 칸 하나씩 |
| 남는 칸 — CSV와 XLSX의 이름·값 줄: 줄이 머리글보다 김 | 그 줄에 1칸 |
| 남는 칸 — XLSX의 표 시트(run 하나의 `Steps`·`Windows`·`Status`·`Setup`과 `Other basis`의 표, 비교 XLSX의 모든 시트): 글자 머리글이 없는 열에 든 본문 칸(머리글 사이의 빈 열 · 머리글 오른쪽 · 글자가 아닌 머리글의 열) | 칸마다 1칸 |
| 기다리지 않는 줄(리포트에 없는 열쇠 · 같은 열쇠의 줄이 둘 · 모르는 줄) | 줄마다 1칸 |
| 머리글 이상(같은 칸이 둘 · 리포트에 없는 칸 · XLSX의 글자가 아닌 머리글) | 머리글 칸마다 1칸(모르는 글자 머리글·같은 머리글의 열에 든 본문 칸은 따로 세지 않는다) |
| 리포트에 같은 열쇠의 줄이 둘 | 그 줄이 기다리던 칸 모두(더하지 않는다) |

준비 스텝 블록 안의 모르는 줄(값 줄과 일곱 칸 머리 사이, 머리가 없을 때 남은 줄)과, 일곱 칸 머리 뒤에서 리포트에 열쇠가 없는 줄은 각각 「스텝 표와 전체 줄」 묶음의 모르는 줄과 「준비 스텝 블록」 묶음의 「리포트에 없는 줄」로 센다. 있어야 하는 묶음에서 맞댄 칸이 하나도 없으면 「일치」로 내지 않는다.

### 읽지 못한 파일

받지 못하거나 읽지 못한 파일은 그 파일에 「CSV · 파일을 읽지 못함」 한 줄(불일치, 값 없음)을 내고 그 파일의 묶음 줄은 만들지 않는다. 시험 전체를 「실행 실패」로 돌리지 않으므로 다른 줄의 판정은 그대로다. 사유 글은 정해 둔 것만 쓴다: `HTTP <코드>` · `응답이 너무 큼` · `CSV를 읽지 못함`(UTF-8이 아님·따옴표가 닫히지 않음) · `CSV 줄이 너무 많음`(1,000,000줄 초과) · `CSV 칸이 너무 많음`(모든 줄의 칸 합 1,000,000개 초과 — 쉼표만 이어진 본문도 칸마다 메모리를 잡으므로 칸을 넣기 전에 센다). 연결 오류는 `rest_error_text`의 글이다. 라이브러리의 오류 글자는 파일에서 온 글자를 담을 수 있어 싣지 않는다.

받은 XLSX를 읽지 못하면 「XLSX · 파일을 읽지 못함」 한 줄을 낸다. 받는 단계의 사유(`HTTP <코드>`·`응답이 너무 큼`·연결 오류 글)는 CSV와 같다. 받은 파일의 사유 글은 넷이다: `XLSX를 열지 못함` · `풀린 크기가 상한을 넘음` · `XLSX 칸이 너무 많음` · `XLSX 글자가 너무 많음`. 상한은 다음과 같다.

- 풀린 크기 256 MiB(`MAX_INFLATED`). zip 항목을 하나씩 실제로 풀어 세고 적힌 크기는 읽지 않는다.
- 시트가 아닌 항목(아래 시트 항목이 아닌 것) 하나에 16 MiB(`MAX_XLSX_PART`, 16,777,216바이트). 시트가 아닌 항목에는 아래의 글자 길이 훑기가 없고 이 상한이 버퍼와 글자를 묶는다: `calamine` 0.26.1의 `xl/workbook.xml` `definedName` 읽기와 `xl/sharedStrings.xml`의 `<t>` 읽기(`read_string`)는 버퍼를 사건마다 비우지 않아 버퍼 하나가 16,777,216바이트까지 자라고, 공유 문자열을 UTF-8로 바꾼 글자는 모두 합해 3 × 16,777,216 = 50,331,648바이트까지다(3배는 아래 시트 항목 설명의 1바이트 인코딩 비율). 이 숫자는 버퍼와 글자의 바이트만 센 것이다. `calamine`이 항목마다 만드는 목록(공유 문자열 하나에 `String` 하나, 시트·관계·숫자 형식·이름 하나에 줄 하나)의 자리는 항목 크기에 비례하고(가장 짧은 공유 문자열 `<si><t/></si>`는 13바이트라 16 MiB에 1,290,555개) 그 합은 재지 않았다.
- 글자 칸의 바이트 합 64 MiB(`MAX_XLSX_TEXT`). 글자를 복제하기 전에 길이로 센다.
- 모든 항목(시트 항목 포함)은 풀린 크기를 세는 같은 풀기에서 XML로 보고 바이트마다 훑어(`XmlLexer`, 메모리는 고정) 아래 둘 가운데 하나면 `XLSX 글자가 너무 많음`이다. `calamine`은 `Xlsx::new`에서 시트가 아닌 항목(관계·통합 문서·스타일·공유 문자열)도 읽고, `quick-xml`은 속성 이름이 겹치는지 앞의 모든 속성과 견주며 `calamine`은 속성 목록을 끝까지 훑어 꼴 하나의 비용이 속성 수의 제곱에 가깝기 때문이다. 항목 이름으로 고르지 않고 모든 항목을 훑는다. 실제 내보내기 파일(컨트롤러 테스트 `real_report_to_xlsx_matches_verify`의 두 파일과 스텝 200개·초별 줄 6,000개 파일)은 항목 17개가 모두 XML이고(이진 항목이 없다) `<!`가 하나도 없다.
  - 꼴 하나(시작 꼴·끝 꼴·처리 지시, 시트가 아닌 항목의 주석·CDATA — `<`부터 그 끝 `>`까지)가 4,096바이트(`MAX_XML_TAG`)를 넘는다. 실제 내보내기 파일에서 가장 긴 꼴은 모든 항목에서 288바이트(`docProps/core.xml`), 시트에서 155바이트다. 꼴의 끝은 `quick-xml` 0.31.0과 같다: 시작 꼴은 따옴표 밖의 첫 `>`(따옴표 안의 `>`는 끝이 아니다), 끝 꼴은 첫 `>`. 처리 지시는 `?` 바로 뒤의 `>`에서 끝난다고 보고 그때까지를 센다 — `quick-xml`은 처리 지시를 첫 `>`에서 끝내고 그 앞이 `?`가 아니면 오류로 멈추므로, `quick-xml`이 받는 처리 지시에서는 두 끝이 같고 오류로 멈추는 파일에서는 이 훑기가 더 길게 센다. 시트가 아닌 항목의 주석(`<!-`)은 `<`부터 7바이트째 이후에서 앞 두 바이트가 `--`인 첫 `>`, CDATA(`<![`)는 앞 두 바이트가 `]]`인 첫 `>`에서 끝난다(`quick-xml` 0.31.0 `BangType::parse`). 그 안의 `<`·`=`는 꼴로 세지 않는다. DOCTYPE과 그 밖의 `<!`는 모든 항목에서 거부한다 — `quick-xml`은 DOCTYPE의 끝을 읽기 버퍼 한 덩이 안의 `<`·`>` 수로 찾아 끝이 덩이의 경계에 따라 달라지고, 그 밖의 `<!`는 오류로 멈춘다.
  - 시작 꼴 하나에 든 `=`가 64개(`MAX_XML_ATTRS`)를 넘는다. `quick-xml` 0.31.0 속성 읽기가 겹침을 견주는 이름은 모두 `=`로 끝나므로(`=`가 없는 이름은 오류로 목록에 넣지 않는다) 속성 목록을 한 번 훑을 때의 견주기가 꼴 하나에 많아야 64 × 63 / 2 = 2,016번이다. 따옴표 안의 `=`도 센다 — 속성 읽기는 이름 안의 따옴표를 따옴표로 보지 않아(`a"="1"`은 이름 `a"`·값 `1`인 속성), 꼴의 끝을 찾는 따옴표 상태로 따옴표 안인 `k="1"`들도 모두 속성이 되기 때문이다(테스트 `every_equals_sign_in_a_start_tag_is_counted`). `calamine`이 꼴 하나의 속성 목록을 훑는 횟수는 `<row>`와 빈 `<c>`가 1번, 값 자식이 있는 `<c>`가 1번 + 값 자식(`<v>`·`<is>`·`<f>`) 하나마다 2번이다. 시트의 칸 하나에 값 자식이 2개(`MAX_CELL_CHILDREN`)를 넘으면 거부하므로 꼴 하나는 많아야 5번 훑인다(테스트 `value_children_of_one_cell_are_capped`). `=`를 64개 담은 시작 꼴은 67바이트 이상이라 풀린 크기 256 MiB에는 많아야 4,006,499개가 들고, 시트 하나를 한 번 읽는 견주기는 많아야 4,006,499 × 5 × 2,016 = 40,385,509,920번이다. 읽는 시트 이름 일곱이 같은 시트 항목을 가리키면 `calamine`이 그 항목을 일곱 번 읽으므로(훑기는 항목마다 한 번이다) 파일 전체로는 그 7배인 282,698,569,440번까지다 — 이 위쪽 한계의 시간은 재지 않았다. 잰 값: 속성 64개(`r`이 끝)인 442바이트 칸 꼴 593,085개(풀린 크기 262,156,028바이트, zip 1,149,235바이트)를 읽는 데 릴리스 빌드에서 4.30–4.47초, 같은 길이의 속성 2개짜리 꼴은 1.01초다. 실제 내보내기 파일의 시작 꼴에서 가장 많은 `=`는 6개(`<pageMargins …>`)다.
- 시트 항목은 `calamine`이 시트로 열 수 있는 이름의 항목 전부다: ASCII 대소문자를 가리지 않고 `xl/worksheets`·`xl/chartsheets`·`xl/dialogsheets` 가운데 하나로 시작하고 그 뒤가 끝이거나 `/`인 이름(`is_sheet_entry`). `calamine` 0.26.1은 통합 문서 관계의 대상을 `xl/`로 시작하게 고친 뒤 둘째 마디가 이 셋이 아니면 거부하고, 그 경로와 대소문자만 다른 항목을 열기 때문이다(`read_workbook`·`xml_reader`). 시트 항목은 같은 훑기에서 위의 둘에 더해 아래 가운데 하나여도 `XLSX 글자가 너무 많음`이다. `calamine`·`quick-xml`이 큰 글자나 버퍼를 만들기 전에 막는다(위의 64 MiB는 글자를 만든 뒤에 센다).
  - `calamine`이 칸을 시작한 뒤 다음 칸을 시작하기 전까지 꼴 밖의 글자가 1 MiB(1,048,576바이트, `MAX_TEXT_RUN`)를 넘는다. 첫 칸 앞은 항목 처음부터 센다. `<t>` 안에서는 꼴의 바이트도 같은 수에 더한다(`<t>`는 세지 않고 `</t>`는 센다) — `calamine` 0.26.1의 `<t>` 읽기는 버퍼를 사건마다 비우지 않아 꼴도 쌓기 때문이다. `<v>` 읽기와 그 밖의 고리는 사건마다 버퍼를 비우거나 건너뛰므로 꼴을 세지 않는다. `calamine` 0.26.1은 한 칸의 `<v>`·`<t>` 글자와 리치 글자 조각을 사이의 꼴을 건너뛰며 한 글자로 붙이므로, 칸을 언제 시작하는지는 `calamine`의 칸 읽기 상태를 그대로 따라 정한다 — 글자 안의 `<c>`, 이름이 다른 끝 꼴(`<v>`를 닫지 않는 `</x:v>`), 접두어가 붙은 `<x:is>` 뒤의 칸은 새 칸으로 치지 않는다.
  - 동시에 열린 요소가 64개(`MAX_XML_DEPTH`)를 넘거나 시작 꼴 이름이 256바이트(`MAX_XML_NAME`)를 넘는다. `quick-xml`은 열린 요소의 이름을 모두 모아 두므로 이 둘이 그 크기를 16,384바이트로 묶는다.
  - `<!`(주석·CDATA·DOCTYPE)가 있다. 크기와 상관없다. 실제 내보내기를 쓰는 `rust_xlsxwriter` 0.79.4는 `<!`를 쓰지 않는다.
  실제 내보내기의 시트에는 글자 마디가 없다 — 컨트롤러는 `add_worksheet()`만 쓰고(`constant_memory`를 켜지 않는다) `rust_xlsxwriter`는 칸에 `<v>` 숫자와 공유 문자열 번호만 적으며 글자는 `xl/sharedStrings.xml`(위의 16 MiB 항목 상한)에 적는다. 인라인 글자를 쓴다 해도 한 칸은 많아야 32,767자 × 7바이트(`_x001B_`) = 229,369바이트다. 이 훑기가 세는 것은 파일의 바이트다. 시트가 XML 선언에서 1바이트 인코딩을 밝히면 `quick-xml`이 글자를 UTF-8로 바꾸며 바이트 하나가 많아야 3바이트가 된다(예: `windows-1252`의 0x80 → `€`; 바꿀 수 없는 바이트는 대체 글자 없이 오류다). 여러 바이트 인코딩은 글자 하나에 2바이트 이상을 쓰므로 비율이 이보다 크지 않다고 보았다(인코딩 표를 하나씩 재지는 않았다). 그래서 `calamine`이 만드는 칸 값 하나는 많아야 3 × 1,048,576 = 3,145,728바이트이고, `<t>` 읽기 버퍼는 1,048,576바이트, 열린 요소 이름은 16,384바이트, 꼴 하나는 4,096바이트까지다(`calamine` 0.26.1의 `next_cell`·`read_value`·`read_string`, `quick-xml` 0.31.0의 꼴 읽기 소스로 확인). 256 MiB 합에만 묶이는 것은 풀기 자체다.
- `zip` 라이브러리는 우리 상한이 걸리기 전에 파일에 적힌 항목 수만큼 목록 자리를 잡는다. 그 수는 파일 길이에 묶여 본문 상한 16 MiB(`MAX_BODY`)에서 많아야 364,722개이고, 항목 하나의 자리가 208바이트(`zip` 2.4.2, 64비트 빌드에서 잰 값)라 목록 자리를 먼저 잡는 것만 많아야 75,862,176바이트다. 항목이 모두 읽히면 `zip`은 첫 목록이 살아 있는 동안 같은 수의 둘째 목록(이름으로 찾는 표)을 만들고 항목마다 이름 글자도 따로 잡는다 — 그때의 최고 메모리는 재지 않았다. 이 비용은 `MAX_BODY`에 비례한다.
- 바이트가 `PK\x03\x04`로 시작하지 않으면 열지 않는다(`XLSX를 열지 못함`).
- 읽은 칸 4,000,000개(`MAX_XLSX_CELLS`). 맞대는 시트 일곱에서 읽은 비어 있지 않은 칸을 세고, 자리가 범위 밖이거나 같은 자리에 둘째로 와서 담지 않은 칸도 센다. 글자 칸의 바이트 합도 같은 칸들에서 센다.
- 자리 1,048,576줄 × 64칸 밖의 칸은 담지 않고 수만 센다(어긋난 칸으로 낸다).
- 리포트의 `windows`는 100,000줄까지(`MAX_REPORT_WINDOWS`).

`calamine`이 읽다가 패닉하면 그것도 `XLSX를 열지 못함`이다(읽기 전체를 `catch_unwind`로 감싸고, 읽는 동안의 패닉 메시지는 터미널에 찍지 않는다). 읽는 시트는 여덟이고(`READ_SHEETS`, 비교 XLSX는 `COMPARE_READ_SHEETS` 여섯) `Stairs`는 열지 않는다.

리포트 쪽도 크기를 본다. 리포트의 `steps` 또는 `setup.steps`가 10,000개(`MAX_REPORT_STEPS`)를 넘으면 그 묶음은 줄·맞댄 칸을 만들지 않고 「리포트의 스텝 줄이 너무 많음」 불일치 한 줄(값 없음)을 낸다. 다른 묶음은 그대로 맞댄다. 기다리는 줄은 리포트에서 오고 붙기 방식에서는 대상이 고르기 때문이다.

### 어긋난 칸을 보는 법

- 줄 아래 덧말에 「줄의 열쇠 · 칸 이름: 파일 <값>, 리포트 <값>」을 `EXTRA_ROWS`(20)개까지 한 줄에 하나씩 적고, 넘으면 「보이지 않은 나머지 n칸」을 붙인다. 파일에서 온 글자는 `clip_text`로 64자에서 자르고(자르면 `…`) 제어 문자와 방향을 바꾸거나 폭이 없는 글자(U+061C, U+200B–U+200F, U+202A–U+202E, U+2060–U+2069, U+2028, U+2029, U+FEFF)는 `?`로 바꾼다. 자르는 자리가 ASCII 숫자가 이어진 무리의 가운데이면 그 무리의 남은 앞 조각도 버린다(잘린 시각의 앞자리가 남지 않게). 같은지는 자르기 전의 글자로 본다.
- `--dump-exports`를 주면 시험마다 맞댄 칸 전부를 결과 폴더의 `exports-<시험 id>.csv`에 쓴다. 칸은 `file`(`csv`·`xlsx`) · `basis`(`whole`·`steady`·빈 칸) · `bundle` · `row` · `column` · `file_value` · `report_value` · `same`(`true`·`false`)이다. 받은 파일 자체는 저장하지 않는다. 대상이 준 글자가 스프레드시트에서 수식으로 읽히지 않게, 앞의 공백을 뺀 첫 글자가 `=`·`+`·`-`·`@`이거나 전각 `＝`·`＋`·`－`·`＠`인 칸은 앞에 `'`를 붙인다(칸 내용은 바꾸지 않는다). 탭·`\r`는 `clip_text`가 이미 `?`로 바꾸므로 이 칸에 닿지 않는다.
- 덤프는 시험 하나에 맞댄 칸 50,000개(`MAX_CASE_CHECKS`)까지만 남긴다. 한도는 그 시험의 모든 파일(CSV·XLSX, 두 기준)을 합쳐 적용하고, 넘은 칸은 끝에 「보이지 않은 나머지」 한 줄(`file_value` 칸에 넘은 칸 수)로 센다. 어긋난 칸 수의 판정은 그대로다.
- XLSX 칸의 글자는 칸을 「형을 담은 글자」로 바꾼 것이다(`cell_text`).

  | 칸 | 글자 |
  |---|---|
  | 칸이 없음 | `빈 칸` |
  | 숫자 | 가장 짧은 십진 글자(`20`, `2.5`, `60000`) |
  | 참거짓 | `true`·`false` |
  | 글자 | 따옴표로 싼 글자(`"ok"`, `"20"`) |
  | 읽지 못한 칸 | `읽지 못한 칸` |

  리포트에서 기다리는 값도 같은 글자로 만든다(정수 `n`은 `n as f64`의 글자, µs 정수 `u`의 ms는 `u as f64 / 1000.0`의 글자).
- 덧말 한 줄은 「줄의 열쇠 · 칸 이름: 파일 <글자>, 리포트 <글자>」이고 이름·값 줄뿐인 시트(`Summary`·`Other basis`의 앞부분·`Setup`의 앞 세 줄)의 칸 이름은 `값`이다. 열쇠가 글자가 아닌 줄과 모르는 줄은 칸의 글자를 그대로 적는다(`5: 리포트에 없는 줄`, `모르는 줄: "failure_kind"`). 예외 둘: `Windows`에서 초나 스텝을 읽지 못한 줄은 「초를 읽지 못한 줄」, `Branches`에서 스텝이나 분기를 읽지 못한 줄은 「분기를 읽지 못한 줄」이라고 적는다.
- `Windows` 줄의 이름은 「n초 · 스텝」(그 시험의 첫 초부터 센 번호)이고 시험 틀 밖의 초는 「범위 밖의 초 · 스텝」이다. `ts_second` 값은 적지 않는다. `Summary`의 유지 구간 두 끝(`basis_window_start_ms`·`basis_window_end_ms`)은 값을 적지 않고 「같음」·「리포트 값과의 차이 nms」(두 값이 정수이고 차이가 60,000ms 이내일 때)·「다름」만 적는다.
- 시각으로 보이는 숫자: XLSX 줄의 덧말과 덤프의 XLSX 줄(`file`이 `xlsx`)의 `row`·`file_value`·`report_value` 칸에 적히는 숫자 가운데, 초로 읽거나 ms ÷ 1000으로 읽어 시험 틀의 초 범위(정답 기록의 첫 초 − 60 ..= 끝 초 + 60) 안이거나 리포트가 준 시각 값(`windows[].ts_second`, `basis.window` 두 끝 ÷ 1000) 하나하나의 앞뒤 60초 안인 것은 「시각으로 보이는 값」으로 바뀌어 적힌다. 리포트가 준 시각 값은 946,684,800초(2000-01-01T00:00:00Z, ms로 946,684,800,000) 이상인 것만 쓴다(`PLAUSIBLE_TIME_SECS`) — 그보다 작은 값은 시각이 아니므로 그 앞뒤의 평범한 작은 수를 가리지 않는다. 틀의 범위는 정답 기록에서 오므로 이 아래 한계를 걸지 않는다. 숫자는 ASCII 숫자가 이어진 무리마다 보고, 앞뒤가 영문자·`_`여도 본다(`ts1733650000`·`1733650000ms`도 가린다). 무리 바로 뒤의 `.숫자`는 그 수의 소수 자리로 함께 바꾸며, 수 전체·정수 무리·소수 무리 가운데 하나라도 범위 안이면 가린다. 같은지의 판정은 바꾸기 전의 실제 값으로 이미 끝났다. `Steps` 시트 `*` 줄의 최대 칸 값이 시각으로 보이면 「XLSX · 전체 줄의 최대」 줄의 값을 비워 둔다. `Windows`의 머리글 칸이 글자가 아니면 그 칸의 값을 적지 않고 「글자가 아닌 머리글」로 적는다.
- `raw.json`의 `items`에 묶음 줄이 다른 줄과 같은 모양으로 들어간다.
- 어긋나면 허용 폭을 넣거나 그 칸을 빼서 덮지 않는다. `--dump-exports`로 그 칸을 떼어 보고한다.

### 실제 내보내기 함수와의 대조

짧은 판 테스트 `crates/controller/tests/measurement_truth_test.rs`의 `real_report_to_csv_matches_verify`는 컨트롤러의 `report_to_csv`가 실제로 낸 바이트를 읽어 같은 리포트와 맞댄다. 리포트는 준비 스텝 · 60초를 넘는 정수 ms(70,000) · 통과한 요청이 없는 스텝 · 잘림 표시를 담은 것이다. 리포트 값 하나를 바꾸면 그 묶음이 불일치로 나오는지도 본다.

같은 파일의 `real_report_to_xlsx_matches_verify`는 컨트롤러의 `report_to_xlsx`가 실제로 낸 바이트를 읽어 맞댄다. 리포트 둘(run 전체 기준·유지 구간 기준)은 준비 스텝 · 분기 · 진단 · 유지 구간과 반대 기준 · 60초를 넘는 값(70,000ms, 60,000,000µs)을 담고, 각각 상대 기준 리포트를 반대 기준으로 넣어 파일 둘을 만든다. 파일 둘 모두 모든 줄이 「일치」여야 하고(유지 구간 기준 파일은 `Other basis`가 run 전체 값을 담는다), 리포트 값 하나(`rps`의 마지막 비트 · 초별 `p99_ms` · 상태 코드 건수 · 분기 건수 · 준비 스텝의 `status_counts` · 반대 기준 스텝 건수)를 바꾸면 그 묶음 하나만 불일치로 나오는지도 본다.

### 실측(2026-12-08, macOS, 커밋 `0396ba1a`)

- 전체 판 3번(릴리즈 빌드, `just verify-measurement --out <스크래치 폴더>/export-a-<n>`, 첫 번째는 `--dump-exports`): 3번 모두 종료 코드 0·「875 / 875 항목 일치, 실행 실패 0건」, 길이 501초·501초·500초. 이 조각 전은 830항목·502초였다 — 항목이 45개 늘었고(시험 20개 × 묶음 줄 2 + `steady`의 둘째 기준 2 + `setup`의 준비 스텝 블록 1 + `over60`의 두 줄 2) 길이는 그대로다. 내보낸 파일 줄 45개는 3번 모두 「일치」였다.
- `--dump-exports` 결과: 파일 20개, 맞댄 칸 624개가 모두 `same` = `true`. `exports-over60.csv`의 `*` 줄은 `max_ms` `60000.000`·`capped` `true`이고 보고서의 「CSV · 전체 줄의 최대」(60,000 기대값 60,000)·「CSV · 전체 줄의 잘림 표시」(1 기대값 1)가 「일치」였다. `exports-steady.csv`에는 `whole` 23칸·`steady` 23칸이 있고 `*` 줄의 `count`가 17,234와 10,498로 서로 달랐다(각각 같은 기준의 리포트 값과 같다). `exports-setup.csv`에는 「준비 스텝 블록」 9칸이 있다. `exports-*.csv`와 `report.html`에 이 PC의 호스트 이름·사용자 이름·`/Users/`·`/private/`·`127.0.0.1`·10자리 시각이 없었다.
- 짧은 판 테스트(`cargo nextest run -p handicap-controller --test measurement_truth_test`) 5번: 모두 통과(31.492–31.815초).
- 붙기 방식 한 번(워크트리의 릴리즈 컨트롤러를 따로 띄우고 `--controller <주소> --suite short --dump-exports`): 종료 코드 0·「275 / 275 항목 일치, 실행 실패 0건, 돌리지 않음 1건」. 비교한 시험 다섯의 내보낸 파일 줄 12개(`steady` 4 + 나머지 넷 × 2)가 모두 「일치」였다.
- 되돌려 확인: 컨트롤러 `report_to_csv`의 스텝 줄 건수를 1 크게 쓰도록 고친 빌드로 짧은 판을 돌렸다 — 종료 코드 1·「320 / 327 항목 일치, 실행 실패 0건」. 어긋난 줄 7개는 여섯 시험의 「CSV · 스텝 표와 전체 줄」 전부이고(`steady`는 두 기준 모두) 다른 줄은 그대로 「일치」였다. 덧말은 `01HX0000000000000000000001 · count: 파일 686, 리포트 685`처럼 스텝 줄마다 하나씩이었다(스텝이 셋인 `steps`·`fanout_vu`는 어긋난 칸 3). 고친 줄은 되돌렸고 커밋하지 않았다.
- 최종 리뷰 뒤 고친 코드(커밋 `ccf3d141` — 리포트 스텝 수 상한, CSV 칸 수 상한, 가리는 글자 넓히기, 덤프 수식 가드)로 전체 판을 `--dump-exports`와 함께 한 번 더 돌렸다: 종료 코드 0·「875 / 875 항목 일치, 실행 실패 0건」, 501초, 내보낸 파일 줄 45개 「일치」, 덤프 파일 20개의 624칸이 모두 `same` = `true`. 아래 모양 실측은 고치기 전 보고서로 한 것이고 다시 재지 않았다(고친 것은 보고서의 모양을 바꾸지 않는다 — 정의 글 한 문장의 낱말만 다르다).
- 모양(인쇄 규칙을 입힌 폭 718px 창): 첫 번째 실행의 `report.html`은 칸 6,358개 가운데 넘친 칸 0개, 넘친 표 0개(표 21개, 행이 가장 많은 표 126행), 보고서 판 오른쪽을 넘는 요소 0개. 되돌려 확인의 불일치 보고서는 칸 2,238개 가운데 넘친 칸 0개, 넘친 표 0개(표 7개, 최다 128행), 판을 넘는 요소 0개이고 덧말 줄은 한 줄짜리 24px·세 줄짜리 63px, 항목 줄과 덧말 줄이 같은 붉은 바탕이다. 표본 보고서(`VERIFY_SAMPLE_OUT`, 어긋난 칸 25개 = 덧말 20줄 + 「보이지 않은 나머지 5칸」, 그 가운데 한 줄은 64자를 채운 글)는 칸 318개 가운데 넘친 칸 0개, 표 6개 모두 판 폭(703px), 덧말 21줄이 폭 703px·높이 411px에 줄바꿈 없이 들어갔다.
- 모양(화면 규칙): 표본 보고서는 폭 718px 창(내용 폭 669px)에서 내보낸 파일 줄이 든 표가 669px이고 덧말 21줄이 413px다. 실제 보고서는 폭 718px 창에서 내용 폭을 넘는 표가 15개(692–930px)인데, 내보낸 파일 줄을 지우고 다시 재도 모든 표의 폭이 같았다 — 이 조각이 더한 줄 때문이 아니다. 폭 1,280px 창에서는 판 980px·가장 넓은 표 930px로 판을 넘는 요소가 0개다.

### 실측(조각 B)

- 전체 판 4번(릴리즈 빌드, `just verify-measurement --out <스크래치 폴더>/export-b-<n>`, 첫 번째는 `--dump-exports`). 1·3·4번째는 종료 코드 0·「986 / 986 항목 일치, 실행 실패 0건」, 길이 502초·501초·502초. 조각 A까지는 875항목·501초였다 — 항목이 111개 늘었고(시험 20개 × 줄 5[시트 구성·요약·스텝·초별 값·상태 코드] + `steady`의 둘째 기준 5 + `steady`의 「다른 기준 시트」 2 + `branch`의 「분기 시트」 1 + `setup`의 「준비 스텝 시트」 1 + `over60`의 두 줄 2) 길이는 그대로다. 4번 모두 내보낸 파일 줄 156개(CSV 45 + XLSX 111)가 「일치」다.
- **2번째 실행은 종료 코드 1·「981 / 986 항목 일치」, 502초였다.** 어긋난 다섯 줄은 모두 `branch`의 「본문까지 p99」(내보낸 파일 줄이 아니다): run 전체 Handicap 17,743µs · 정답 13,959µs, 스텝 `d` 17,695 · 13,847, `ta` 17,743 · 14,331, `tb` 16,991 · 13,759, `tc` 17,999 · 14,180. 이 실행에서 `branch`는 「바쁨」 표시가 붙었다(깨어남 지연 p99.9 4,246µs · 최대 94,447µs; 다른 세 실행은 시험 전체에서 p99.9 586–1,428µs이고 바쁨 표시 0개). 이 실행이 도는 동안 같은 기계에서 결과 훑기 스크립트와 리뷰 작업을 함께 돌렸다. 그것이 원인인지는 따로 재현하지 않았다 — 조용한 상태로 돌린 3·4번째에서는 나오지 않았다는 것까지만 확인했다. 허용 폭은 손대지 않았다.
- 첫 번째 실행의 덤프: 파일 20개에 맞댄 칸 7,039개(XLSX 6,415개)가 모두 `same` = `true`, 가장 큰 파일은 `exports-branch.csv` 729줄. `over60`은 `Steps` 시트 `*` 줄의 `max_ms` 60000 · `capped` true이고 「XLSX · 전체 줄의 최대」·「XLSX · 전체 줄의 잘림 표시」가 「일치」다. `steady`는 run 전체 기준 파일의 `Other basis` 요청 수 10,487이 유지 구간 기준 파일의 `Steps` `*` 줄과 같고, 유지 구간 기준 파일의 `Other basis` 17,222가 run 전체 기준 파일의 `Steps` `*` 줄과 같다. `setup`은 「준비 스텝 시트」가 11칸, `branch`는 「분기 시트」가 3칸이다. 덤프와 `raw.json`·`report.html`에 기계 이름·사용자 이름·홈 폴더 경로·루프백 주소가 없다. 10자리 숫자(`17[0-9]{8}`)는 4번 나오는데 모두 `rps` 값의 소수 자리다(예 `263.0421746951829`).
- 짧은 판 5번(`cargo nextest run -p handicap-controller --test measurement_truth_test`): 5번 모두 종료 코드 0·4건 통과, `short_suite_matches_truth` 32.8–32.9초.
- 붙기 방식(따로 띄운 릴리즈 컨트롤러에 `--controller <주소> --suite short --dump-exports`): 종료 코드 0·「307 / 307 항목 일치, 실행 실패 0건, 돌리지 않음 1건」(`fanout_vu`는 붙기 방식에서 돌리지 않는다). 그 컨트롤러에서 받은 `steady`의 `report.xlsx`는 HTTP 200 · 9,455바이트이고 `unzip -l`로 본 푼 크기는 15개 파일 27,370바이트다.
- 되돌려 확인(커밋하지 않음): `crates/controller/src/export.rs` `write_steps_table`의 스텝 줄 `st.count as f64`를 `(st.count + 1) as f64`로 바꾸고 릴리즈 빌드해 짧은 판을 띄우기 방식으로 돌렸다 — 종료 코드 1·「355 / 364 항목 일치, 실행 실패 0건」. 어긋난 9줄은 시험 여섯 모두의 「XLSX · 스텝 시트」 7줄(`steady`는 두 기준)과 `steady`의 「XLSX · 다른 기준 시트」 2줄이고, CSV 줄과 나머지 XLSX 줄, 내보낸 파일이 아닌 줄은 모두 「일치」다. 덧말은 「`01HX0000000000000000000001` · count: 파일 666, 리포트 665」 꼴이다(스텝 셋인 `steps`·`fanout_vu`는 세 줄). 되돌린 뒤 `git diff --stat crates/controller/src`가 비었고 다시 빌드했다.
- 패닉 글(스크래치 크레이트, 공유 문자열 번호를 999999로 바꾼 파일을 `read_xlsx`에): 훅 없이 돌리면 결과는 `Err(Unreadable)`이고 표준 오류에 `panicked` 줄 1개·`.cargo` 경로 1개가 나온다. `install_quiet_panic_hook()`을 부른 뒤에는 결과가 같고 표준 오류가 0바이트다. 온전한 파일은 훅을 건 채 시트 여섯(`Summary`·`Steps`·`Windows`·`Status`·`Insights`·`Other basis`)을 읽는다.
- 최종 리뷰·보안 리뷰 뒤 고친 코드로 전체 판을 커밋마다 한 번씩 `--dump-exports`와 함께 더 돌렸다(`c1345dd9`·`c9cac151`·`9447e94a`·`8145e8e7`·`154a4d03`): 5번 모두 종료 코드 0·「986 / 986 항목 일치, 실행 실패 0건」, 503초·502초·502초·502초·503초, 바쁨 표시 0개. 마지막 실행(`154a4d03`)의 덤프는 파일 20개·7,039칸(XLSX 6,415칸)이 모두 `same` = `true`다. 고친 것은 읽기 상한과 덧말의 가림 규칙이라 보고서 모양은 다시 재지 않았다(아래 모양 실측은 고치기 전 보고서다).
- **커밋 게이트에서 한 번 어긋났다.** `9447e94a`를 커밋할 때 워크스페이스 전체 테스트(4,272개)와 함께 돈 짧은 판 테스트 `short_suite_matches_truth`가 `steady`의 「요청 수가 다른 초」 불일치로 실패했다(내보낸 파일 줄이 아니다). 같은 코드로 그 테스트만 5번 돌리면 5번 모두 통과(35.2–35.4초)했고 다시 한 커밋도 통과했다. 원인은 재현하지 못했다 — 허용 폭과 테스트는 손대지 않았다.
- 모양(인쇄 규칙을 입힌 폭 718px 창): 첫 번째 실행의 `report.html`은 칸 7,027개 가운데 넘친 칸 0개, 넘친 표 0개(표 21개, 행이 가장 많은 표 138행), 보고서 판 오른쪽을 넘는 요소 0개. 라벨이 가장 긴 줄 「유지 구간 기준 XLSX · 다른 기준 시트」는 라벨 칸 152px에 두 줄(43px)이다. 되돌려 확인의 불일치 보고서는 칸 2,462개 가운데 넘친 칸 0개, 넘친 표 0개(표 7개, 최다 142행), 판을 넘는 요소 0개이고 덧말 줄 9개는 한 줄짜리 24px·세 줄짜리 63px, 항목 줄과 덧말 줄이 같은 붉은 바탕이다. 표본 보고서(`VERIFY_SAMPLE_OUT`)는 칸 355개 가운데 넘친 칸 0개, 판을 넘는 요소 0개(표 6개, 최다 18행)이고 덧말 21줄(20칸 + 「보이지 않은 나머지」)이 411px다.
- 모양(화면 규칙): 표본 보고서는 폭 718px 창(내용 폭 669px)에서 내보낸 파일 줄(CSV 5 + XLSX 6)이 든 표가 669px이고 덧말 21줄이 413px다. 실제 보고서는 폭 718px 창에서 내용 폭을 넘는 표가 15개(680–925px)인데, XLSX 줄 111개를 지우고 다시 재도 모든 표의 폭이 같았다 — 이 조각이 더한 줄 때문이 아니다(조각 A 실측과 같은 상태). 불일치 보고서는 넘는 표가 3개(702·769·919px)이고 XLSX 줄을 지우면 690·757·907px다. 12px 차이는 판정 칸의 「불일치」 글자 폭이다 — 줄을 지우지 않고 「불일치」 15칸의 글자만 「일치」로 바꿔도 같은 690·757·907px가 된다. 폭 1,280px 창에서는 세 보고서 모두 판 980px·가장 넓은 표 925px(불일치 보고서 919px, 표본 914px)로 판을 넘는 요소가 0개다.

### 비교 내보내기(verify-export-compare)

**무엇을 맞대는가.** 정답 서버 → 리포트 JSON은 1–3절의 시험이, 리포트 JSON → run 하나의 파일은 위 소절들이 맞댄다. 이 소절은 **리포트 JSON 여럿 → 비교 CSV**(`GET /api/scenarios/{id}/runs/compare.csv`)와 **비교 XLSX**(`…/compare.xlsx`, 아래 「비교 XLSX」)를 맞댄다. 비교 시험의 run은 정답 서버와 맞대지 않는다 — 블록에는 「내보낸 파일」 줄만 있다. run마다 인자 없는 리포트(`/api/runs/{id}/report` — 그 run의 기본 기준·기본 표본)를 한 번 받고, `run_ids`는 만든 순서 그대로 둔 채 `baseline`을 run마다 한 번씩 바꿔 CSV와 XLSX를 차례로 받는다(run 셋이면 CSV 셋 · XLSX 셋).

**비교 시험 넷.** 같은 시나리오로 run을 차례로 만든다. run 사이에 정답 서버의 응답 규칙을 바꾸고, 스텝 구성이 달라지는 시험은 시나리오를 `PUT`으로 고친다.

| 시험 | run | 조건 | 밟는 갈래 |
|---|---|---|---|
| `cmp_change` (짧은 판에도 있다) | 3 | run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · 5초(짧은 판 3초) | 0이 아닌 변화율 · 기준이 0인 `error_rate`의 빈 변화율 칸 · 통과한 요청이 없는 run의 빈 시간 칸 |
| `cmp_steps` | 2 | run 1: a 5ms → b 20ms · run 2: a 5ms → c 40ms · VU 5 · 5초 | 한쪽 run에만 있는 스텝의 줄 |
| `cmp_setup` | 3 | run 1: 준비 s 20ms(VU 10 중 2는 500) 뒤 m 10ms · VU 10 · 유지 6초(앞 1초 버림) · run 2: 같은 시나리오 · VU 5 · 5초 · run 3: 준비 없이 m 10ms · VU 5 · 5초 | `basis` 줄의 `steady`·`whole` · 준비 없는 run의 빈 준비 칸 |
| `cmp_over60` | 2 | run 1: 모두 10ms · run 2: 첫 요청은 61초, 나머지는 10ms · VU 3 · 10초 · HTTP 타임아웃 90초 | `capped` 칸 |

`cmp_over60`은 `over60`과 같이 대상의 run 감시 여유가 60초 이상일 때만 돈다. 두 판 모두 비교 시험은 대상 설정을 바꾸는 시험(`fanout_vu`) 앞에 있다.

**묶음과 줄 이름.** 파일(기준 하나)마다 묶음별로 한 줄, 이름은 「비교 CSV(기준 run N) · <묶음>」이다. 값과 변화율은 줄을 나눈다 — 어긋났을 때 옮겨 적기가 틀렸는지 계산이 틀렸는지를 줄만 보고 안다.

| 묶음 | 있는 때 | 줄의 열쇠 | 맞대는 것 |
|---|---|---|---|
| 요약 지표의 run별 값 / 요약 지표의 변화율 | 늘 | 지표 이름 열 개 | run마다의 값 / 기준이 아닌 run마다의 `delta_pct` |
| 스텝 통계의 run별 값 / 스텝 통계의 변화율 | 스텝이 있는 run이 있을 때 | `step:<스텝 id>:<지표>`(스텝 id 합집합 × 지표 여섯) | 위와 같다 |
| 준비 줄의 run별 값 / 준비 줄의 변화율 | 준비가 있는 run이 있을 때 | `setup_ok`·`setup_failed` | 위와 같다(잘림을 보지 않는다) |
| 기준 줄 | `basis`·`latency_basis`·`connections` 블록이 있는 run이 있을 때 | `basis`·`latency_basis`·`connection_mode`·`connections_opened_whole_run` | run마다 글자, 변화율 칸은 빔. 연결 방식 두 줄은 `connections`가 있는 run이 있을 때만 있고, 그것이 없는 run과 `opened`가 `null`인 칸은 빈칸 |

칸은 머리글 글자로 찾는다(run id · 기준 run은 ` (base)` · `delta_pct <run id>`). 모르는 머리글·같은 머리글 둘·파일에만 있는 줄은 한 칸씩, 기다리는 줄이 파일에 없으면 그 줄의 칸 수만큼 어긋난 칸으로 센다. 보고서·덤프에서 run은 만든 순서의 자리(`run 1`)로 부르고 run id는 적지 않는다. run id는 붙기 방식에서만 시험 블록 머리의 「· run …」와 `raw.json`의 `run_ids`에 실린다. 받지 못했거나 CSV로 읽지 못한 파일은 「비교 CSV(기준 run N) · 파일을 읽지 못함」 한 줄(불일치)이다.

**변화율의 약속.** 검증 도구가 기준 run의 값 `b`와 비교 run의 값 `v`(시간 지표는 리포트 `stats`의 µs ÷ 1000, `rps`는 `summary.rps`, `error_rate`는 오류 수 ÷ 건수)로 따로 계산한다(`crates/verify/src/exports_compare.rs`). 허용 폭이 없다 — 글자가 같아야 한다.

| 갈래 | 조건 | 파일 글자 |
|---|---|---|
| 값 없음 | 한쪽이라도 값이 없다(통과한 요청 없음 · 그 run에 그 스텝 없음 · 준비 없음) | 빈 칸 |
| 잘림 | 한쪽이라도 60초로 잘린 값(`p50`·`p90`·`p95`·`p99`·`min`·`max`는 µs ≥ 60,000,000, `mean`·`stdev`는 `stats.capped`) | `capped` |
| 기준 0 | `b == 0` | 빈 칸 |
| 그 밖 | `p = (v − b) / b` | 소수 6자리(`0.500000`, `-0.333333`) |

run별 값의 글자: 시간은 µs를 ms 소수 3자리로(`150.000`), `rps`·`error_rate`는 그 `f64`의 가장 짧은 십진 글자, 준비 수는 정수 글자, 값 없음은 빈 칸.

**「기다린 갈래」.** 비교 시험마다 끝에 한 줄이 있다. 위 표의 「밟는 갈래」가 그 시험이 받은 파일들에 실제로 있었는지를 세고, 값은 한 번도 나오지 않은 갈래의 수, 기대값 0이다. 갈래는 파일의 그 칸이 기다린 글자와 같을 때만 「나왔다」로 센다. 0이 아니면 시험 조건이 그 갈래를 만들지 못한 것이다 — 조건을 바꿔 덮지 말고 그 run의 리포트와 함께 보고한다.

**실제 내보내기 함수와의 대조.** `measurement_truth_test.rs`의 `real_comparison_to_csv_matches_verify`는 컨트롤러의 `comparison_to_csv`가 낸 바이트를 리포트 셋(잘림 · 잘리지 않음 · 잘림 — 한쪽만 잘림과 둘 다 잘림이 함께 나온다)과 기준 셋으로 맞대 모두 「일치」인지, 리포트의 `p95_us`를 1 올리면 「요약 지표의 run별 값」·「요약 지표의 변화율」이 불일치인지 본다. `short_suite_matches_truth`는 실제 run 셋의 `cmp_change` 줄이 모두 「일치」인지 본다(줄 수는 아래 「비교 XLSX」).

**실측(2026-12-08, macOS, Apple M4 Pro 12코어, 커밋 `9842b700`).**

- 전체 판 3번(릴리즈 빌드, `./target/release/handicap-verify --spawn … --out <스크래치 폴더>/vec-full-<n>`, 첫 번째는 `--dump-exports`): 3번 모두 종료 코드 0·「1046 / 1046 항목 일치, 실행 실패 0건」, 길이 620초·620초·620초(`raw.json`의 `elapsed_secs` 619), 바쁨 표시 0개. 앞 조각은 986항목·502초였다 — 항목이 60개 늘었고(`cmp_change` 16 + `cmp_steps` 11 + `cmp_setup` 22 + `cmp_over60` 11) 길이가 118초 늘었다(61초 run이 든 `cmp_over60`과 run 열 개). 비교 시험 넷의 「기다린 갈래」는 3번 모두 값 0·「일치」다.
- 첫 번째 실행의 덤프: 파일 24개, 맞댄 칸 7,967개가 모두 `same` = `true`. 비교 시험의 칸은 `exports-cmp_change.csv` 345 · `exports-cmp_steps.csv` 174 · `exports-cmp_setup.csv` 300 · `exports-cmp_over60.csv` 102. 열어 본 칸: `cmp_change` 기준 run 1의 `p95_ms` 변화율 `0.850478`(run 2)·빈 칸(run 3), `error_rate` 변화율 빈 칸 둘 / `cmp_over60`의 `capped` 12칸(`mean_ms`·`max_ms`·`stdev_ms`, 요약과 스텝, 두 기준) / `cmp_steps`의 스텝 `…12`는 run 2 칸이, `…13`은 run 1 칸이 비었고 변화율 칸도 비었다 / `cmp_setup`의 `basis` 줄은 `steady`·`whole`·`whole`. 덤프·`report.html`·`raw.json`에 기계 이름·사용자 이름·`/Users/`·`/private/`·`127.0.0.1`이 없다. 날짜·시각 꼴과 13자리 숫자를 찾는 grep은 `exports-cmp_over60.csv`의 두 줄에 걸렸는데 둘 다 `rps` 값 `26.013408297408493`의 소수 자리다.
- 짧은 판 5번(릴리즈 빌드, `--suite short`): 5번 모두 종료 코드 0·「380 / 380 항목 일치, 실행 실패 0건」, 36–37초.
- 커밋 게이트의 짧은 판 테스트(`cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth`, 디버그 빌드): 이 조각 전 33.619초 → 43.175초(9.556초 늘었다 — `cmp_change`의 3초 run 셋).
- 붙기 방식(워크트리의 릴리즈 컨트롤러를 따로 띄우고 `--controller http://127.0.0.1:8080 --only cmp_change --dump-exports`, 이어서 `--only cmp_steps`): 종료 코드 0·「16 / 16 항목 일치」, 종료 코드 0·「11 / 11 항목 일치」. `raw.json`에 `run_ids`가 3개·2개 있고 `run_id` 키는 없다. 그 id마다 센 줄 수는 `report.html` 1줄(시험 블록 머리의 「· run …」), `exports-cmp_*.csv` 0줄이다. 두 보고서 모두 「비교 내보내기」 풀이 글이 있고 「내보낸 파일」 풀이 글과 「내려받은 CSV·XLSX의 숫자가」 문장은 없다.
- 되돌려 확인(커밋하지 않음): `crates/controller/src/export.rs` `delta`의 `(val - base) / base`를 `(val - base) / val`로 바꾸고 릴리즈 빌드해 `--suite short --only cmp_change --dump-exports`를 띄우기 방식으로 돌렸다 — 종료 코드 1·「10 / 16 항목 일치, 실행 실패 0건」. 어긋난 여섯 줄은 변화율 줄 다섯(기준 run 1·2의 「요약 지표의 변화율」·「스텝 통계의 변화율」, 기준 run 3의 「요약 지표의 변화율」 — 어긋난 칸 10·12·12·12·4)과 「기다린 갈래」(값 1, 덧말 「나오지 않음: 0이 아닌 변화율」 — 갈래는 파일의 칸이 기다린 글자와 같을 때만 센다)이고, run별 값 줄과 기준 줄은 모두 「일치」다. 덤프에서 `same` = `false`인 칸은 50개(요약 26 + 스텝 24)이고 모두 변화율 묶음의 칸이다(예 「비교 CSV(기준 run 1) · 요약 지표의 변화율」 `p95_ms` · `delta_pct run 2`: 파일 `0.473616`, 리포트 `0.899754`). 기준 run 3의 「스텝 통계의 변화율」은 기준 쪽 값이 없어 칸이 모두 비어 있으므로 「일치」로 남는다. 되돌린 뒤 `git diff --stat crates/controller/src`가 비었고, 다시 빌드해 같은 명령을 돌리니 종료 코드 0·「16 / 16 항목 일치」다.
- 모양: 첫 번째 실행의 `report.html`을 화면 규칙 폭 1,280px 창에서 재면 문서 폭 1,265px = 창 안쪽 폭 1,265px이고 칸 7,443개 가운데 넘친 칸 0개, 인쇄 규칙을 입힌 폭 718px 창에서는 문서 폭 703px = 703px이고 넘친 칸 0개다. 표본 보고서(`VERIFY_SAMPLE_OUT` — 모두 일치인 비교 블록 하나와, 「비교 CSV(기준 run 3) · 스텝 통계의 변화율」에 어긋난 칸 25개[덧말 20줄 + 「보이지 않은 나머지 5칸」, 64자 글자]인 블록 하나)는 같은 두 창에서 넘친 칸 0개(화면 창은 칸 552개)다. 새 CSS 규칙은 없다.
- 최종 리뷰·보안 리뷰 뒤 고친 코드(커밋 `8557bbb5` — 읽지 못한 건수와 글자가 아닌 `step_id`를 건너뛰지 않기, 가리기 전 글자로 맞대기, 리포트에서 온 줄 이름·기대 글자의 run id 가리기)로 전체 판을 `--dump-exports`와 함께 한 번 더 돌렸다: 종료 코드 0·「1046 / 1046 항목 일치, 실행 실패 0건」, 620초, 덤프 파일 24개의 7,967칸이 모두 `same` = `true`. 고친 것은 보고서 모양을 바꾸지 않아 모양은 다시 재지 않았다(위 모양 실측은 고치기 전 보고서다).
- `scripts/measurement-tolerances.py`에 전체 판 3번의 `raw.json`을 넣으면 종료 코드 0이다(비교 시험에는 응답 시간 줄이 없다).

#### 비교 XLSX(조각 B)

**묶음과 줄 이름.** 파일(기준 하나)마다 묶음별로 한 줄, 이름은 「비교 XLSX(기준 run N) · <묶음>」이다. 읽는 시트는 `Summary`·`Steps`·`Step stats`·`Setup`·`Runs` 다섯이고 칸은 형까지 맞댄다(「형을 담은 글자」 — 숫자는 가장 짧은 십진 글자, 글자는 따옴표로 싼 글자). 허용 폭이 없다.

| 묶음 | 있는 때 | 시트 · 줄의 열쇠 | 맞대는 것 |
|---|---|---|---|
| 시트 구성 | 늘 | 아는 시트 여섯(`Summary`·`Steps`·`Step stats`·`Setup`·`Runs`·`Insights`)마다 칸 하나 | 그 시트가 파일에 있는지 ↔ 있어야 하는지(`Setup`은 준비가 있는 run이 있을 때, `Insights`는 진단이 있는 run이 있을 때) |
| 요약 시트의 run별 값 / 요약 시트의 변화 글자 | 늘 | `Summary` · `metric`(지표 열 개) | run마다의 값 / 기준이 아닌 run마다의 변화 글자 |
| 스텝 시트의 run별 값 / 스텝 시트의 변화 글자 | 늘 | `Steps` · `step_id`(스텝 id 합집합) | 그 스텝의 `p95_ms` / 변화 글자 |
| 스텝 통계 시트의 run별 값 / 스텝 통계 시트의 변화 글자 | 늘 | `Step stats` · `step_id` + `metric`(지표 여섯) | 위와 같다 |
| 준비 스텝 시트의 run별 값 / 준비 스텝 시트의 변화 글자 | 준비가 있는 run이 있을 때 | `Setup` · `metric`(`setup_ok`·`setup_failed`, 준비 스텝마다 `<id> p95_ms`·`<id> error_count`) | 위와 같다(준비 스텝 `p95_ms`는 60,000에서 자른 값) |
| run 목록 시트 | 늘 | `Runs` · `run_id` | `label`·`status`·`started_at`·`ended_at`·`count`·`latency_sample`, 블록이 있는 run이 있으면 `basis`·`latency_basis`·`connection_mode`·`connections_opened_whole_run`(`connections`가 없는 run의 두 칸과 `opened`가 `null`인 칸은 빈 칸, 수는 숫자 칸) |

칸은 머리글 글자로 찾는다. 값 칸의 머리글은 run id이고 기준 run은 ` (base)`가 붙는다 — `Steps` 시트만 기준 run에도 붙지 않는다. 변화 칸의 머리글은 `Δ% <run id>`다. 모르는 시트·같은 시트 둘·모르는 머리글·같은 머리글 둘·글자가 아닌 머리글·파일에만 있는 줄은 한 칸씩, 글자 머리글이 없는 열에 든 본문 칸(머리글 사이의 빈 열 포함)은 칸마다 한 칸씩, 기다리는 줄이나 시트가 파일에 없으면 그 줄의 칸 수만큼 어긋난 칸으로 센다. `Runs`의 `started_at`·`ended_at`은 맞대되 값을 보고서·덤프에 적지 않는다(「같음」, 정수끼리 60,000 이하로 어긋나면 「리포트 값과의 차이 Nms」, 그 밖은 「다름」). 그 밖의 칸·덧말에서도 리포트 시각의 앞뒤 60초 안으로 읽히는 숫자는 가려 적는다. 받지 못했거나 XLSX로 읽지 못한 파일은 「비교 XLSX(기준 run N) · 파일을 읽지 못함」 한 줄(불일치)이다.

**변화 글자의 약속.** 변화 칸은 숫자가 아니라 글자다. 갈래는 CSV의 변화율과 같은 값에서 나오되 글자가 다르다.

| 갈래 | 조건 | 파일 글자 |
|---|---|---|
| 값 없음 | 한쪽이라도 값이 없다 | 빈 칸 |
| 잘림 | 한쪽이라도 60초로 잘린 값 | 비교 run 쪽만 잘렸고 `v ≥ b`면 `▲ —`, 기준 쪽만 잘렸고 `b ≥ v`면 `▼ —`, 그 밖(둘 다 잘림 포함)은 `—` |
| 기준 0 | `b == 0` | `v > 0`이면 `▲ 신규`, 아니면 `동일` |
| 그 밖 | `p = (v − b) / b` | `p > 0`이면 `▲ +50.0%`, `p < 0`이면 `▼ -33.3%`, 0이면 화살표 없이 `+0.0%`(백분율 소수 1자리. `p`가 `-0.0`이면 컨트롤러도 검증 도구도 `+-0.0%`를 낸다 — 기준 값이 음수일 때만 닿는다) |

**「기다린 갈래」에 더한 것.** 시험마다 XLSX에서만 나오는 갈래를 더 센다 — `cmp_change`의 `▲ 신규` 칸, `cmp_steps`의 `동일` 칸, `cmp_setup`의 `Setup` 시트, `cmp_over60`의 `▲ —` 칸과 `▼ —` 칸. 갈래 수는 시험 순서대로 4·2·3·3이다.

**실제 내보내기 함수와의 대조.** `measurement_truth_test.rs`의 `real_comparison_to_xlsx_matches_verify`는 컨트롤러의 `comparison_to_xlsx`가 낸 바이트를 기준 셋으로 맞대 모두 「일치」인지 본다. `short_suite_matches_truth`는 실제 run 셋의 `cmp_change`가 줄 40개(기준 셋 × [CSV 묶음 다섯 + XLSX 묶음 여덟] + 「기다린 갈래」)이고 모두 「일치」인지 본다.

**실측(2026-12-08, macOS, Apple M4 Pro 12코어, 커밋 `3cee14da`).**

- 전체 판 4번(릴리즈 빌드, 첫 번째는 `--dump-exports`): 첫째·둘째·넷째는 종료 코드 0·「1132 / 1132 항목 일치, 실행 실패 0건」, 셋째는 종료 코드 1·「1128 / 1132 항목 일치」. 길이는 4번 모두 620초(`elapsed_secs` 619). 조각 A는 1046항목·620초였다 — 항목이 86개 늘었고(`cmp_change` 24 + `cmp_steps` 16 + `cmp_setup` 30 + `cmp_over60` 16) 길이는 같다. 비교 시험의 줄 수는 `cmp_change` 40 · `cmp_steps` 27 · `cmp_setup` 52 · `cmp_over60` 27이고, 「기다린 갈래」는 4번 모두 값 0·「일치」(갈래 4·2·3·3)다.
- **셋째 실행의 불일치 넷은 내보낸 파일 줄이 아니다.** `branch` 시험의 「본문까지 p99」 넷(run 전체와 스텝 셋 — run 전체는 Handicap 15,375µs · 정답 서버 12,870µs)이고, 그 실행은 「PC가 바빴다」 표시가 다섯 시험(`branch`·`cmp_change`·`cmp_setup`·`fanout_rate`·`fanout_vu`)에 찍혔다(`branch`의 깨어남 지연 최댓값 123,901µs). 내보낸 파일 줄은 그 실행에서도 모두 「일치」다. 넷째 실행은 표시가 열 시험에 찍혔고 판정은 모두 「일치」였다. 첫째·둘째 실행은 표시가 0개다. PC가 무엇 때문에 바빴는지는 확인하지 못했다 — 허용 폭과 시험 조건은 손대지 않았다.
- 첫 번째 실행의 덤프: 파일 24개, 맞댄 칸 9,200개가 모두 `same` = `true`. 비교 XLSX의 칸은 `exports-cmp_change.csv` 450 · `exports-cmp_steps.csv` 230 · `exports-cmp_setup.csv` 414 · `exports-cmp_over60.csv` 146. 열어 본 칸: `cmp_change`의 `error_rate` 변화 글자 `"▲ 신규"`(기준 run 1의 run 2·run 3 칸) / `cmp_steps`의 `"동일"` 2칸(`error_rate`) / `cmp_over60`의 `"▲ —"` 6칸·`"▼ —"` 6칸 / `cmp_setup`의 준비 스텝 시트 줄 60개, `Runs`의 `basis` 칸 `steady`·`whole`·`whole`, `started_at`·`ended_at` 칸은 「같음」. 덤프에 10자리 이상 숫자 무리를 찾는 grep은 스텝 id(26자 ULID) 안의 숫자에 걸린다(파일마다 78–679줄) — 스텝 id(`01H[0-9A-Z]{23}`)를 뺀 뒤에는 0줄이다.
- 짧은 판 5번(릴리즈 빌드, `--suite short`): 5번 모두 종료 코드 0·「404 / 404 항목 일치, 실행 실패 0건」, 36–37초(조각 A는 380항목).
- 커밋 게이트의 짧은 판 테스트(`cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth`, 디버그 빌드): 이 조각 전 44.756초 → 43.611초.
- 붙기 방식(워크트리의 릴리즈 컨트롤러를 따로 띄우고 `--controller http://127.0.0.1:8080 --only cmp_change --dump-exports`, 이어서 `--only cmp_setup --dump-exports`): 종료 코드 0·「40 / 40 항목 일치」, 종료 코드 0·「52 / 52 항목 일치」. run id 셋마다 센 줄 수는 `report.html` 1줄(시험 블록 머리의 「· run …」), `exports-cmp_*.csv` 0줄이고 `raw.json`에 `run_id` 키는 없다.
- 되돌려 확인(커밋하지 않음): `crates/controller/src/export.rs` `delta_cell_text`의 `p > 0.0` 갈래 화살표를 `▲`에서 `▼`로 바꾸고 릴리즈 빌드해 `--suite short --only cmp_change --dump-exports`를 띄우기 방식으로 돌렸다 — 종료 코드 1·「35 / 40 항목 일치, 실행 실패 0건」. 어긋난 다섯 줄은 모두 비교 XLSX의 변화 글자 줄(기준 run 1의 요약·스텝·스텝 통계 시트 — 어긋난 칸 9·2·11, 기준 run 2의 요약·스텝 통계 시트 — 3·1)이고, 비교 CSV 줄 15개·XLSX의 run별 값 줄·「기다린 갈래」는 「일치」다. 덤프에서 `same` = `false`인 칸은 26개이고 모두 변화 글자 묶음의 칸이다(예 `p50_ms` · `Δ% run 2`: 파일 `"▼ +114.0%"`, 리포트 `"▲ +114.0%"`). 기준 run 3은 기준 쪽 시간 값이 없고 `rps`·`error_rate`는 줄어든 쪽이라 `▲ +…` 칸이 없어 「일치」로 남는다. 되돌린 뒤 `git diff --stat crates/controller/src`가 비었고, 다시 빌드해 같은 명령을 돌리니 종료 코드 0·「40 / 40 항목 일치」다.
- 모양: 첫 번째 실행의 `report.html`(비교 XLSX 줄 86개)을 화면 규칙 폭 1,280px 창에서 재면 문서 폭 1,265px = 창 안쪽 폭 1,265px이고 칸 7,958개 가운데 넘친 칸 0개, 인쇄 규칙을 입힌 폭 718px 창에서는 문서 폭 703px = 703px이고 넘친 칸 0개다. 표본 보고서(`VERIFY_SAMPLE_OUT`)는 칸 728개 가운데 넘친 칸 0개(두 창 모두)이고, 어긋난 칸 25개·64자 글자인 줄은 줄바꿈되어 칸 안에 든다. 새 CSS 규칙은 없다.
- 최종 리뷰·보안 리뷰 뒤 고친 코드(커밋 `3a8ff026` — 글자 머리글이 없는 열의 본문 칸을 칸마다 세기[run 하나짜리 XLSX 포함], run id 가림의 대소문자 무시)로 전체 판을 `--dump-exports`와 함께 한 번, 짧은 판을 한 번 더 돌렸다: 종료 코드 0·「1132 / 1132 항목 일치, 실행 실패 0건」·620초, 덤프 파일 24개에 `same` = `false`인 칸 0개(비교 시험 넷의 덤프 줄 수는 고치기 전과 같다), 짧은 판 「404 / 404」. 이 실행은 「PC가 바빴다」 표시가 여덟 시험에 찍혔다. 그 뒤의 커밋 `f834163c`(대소문자만 다른 run id를 같은 run id로 거르기)로는 짧은 판만 한 번 돌렸다 — 「404 / 404」. 고친 것은 보고서 모양을 바꾸지 않아 모양은 다시 재지 않았다.

**이 소절이 보지 않는 것.** 비교 XLSX 변화 칸의 색 · run 넷 이상의 비교 파일(비교 XLSX는 run 32개부터 칸 번호가 읽기 상한 64를 넘는다) · 줄·시트의 순서 · 다른 시나리오의 run을 섞었을 때의 400 같은 주소의 거부 동작 · 화면의 비교 표가 같은 값을 보이는지(골든 픽스처 `testdata/compare_golden.json`이 따로 지킨다).

### 진단 내보내기(verify-insights)

**무엇을 맞대는가.** 진단 파일 네 곳 — `report-insights.csv`, `compare-insights.csv`, `report.xlsx`·`compare.xlsx`의 `Insights` 시트 — 를 리포트 JSON의 `insights`와 줄·칸 하나하나 맞댄다(`crates/verify/src/exports_insights.rs`). 새 run은 만들지 않는다. run 하나의 진단 CSV는 `export_plan`의 기준마다 `report.csv`·`report.xlsx`와 같은 질의 글로 받아 그 기준의 리포트와 맞댄다. 비교 진단 CSV는 기준 run에 기대지 않는 파일이라 비교 시험마다 **한 번**만 받고(`run_ids`는 만든 순서 전부, `baseline`은 첫 run) run마다의 인자 없는 리포트와 맞댄다. `Insights` 시트는 이미 받은 XLSX에서 연다.

| 파일 | 묶음(줄 이름) | 있는 때 | 맞댄 칸 수(어긋남 없을 때) |
|---|---|---|---|
| 진단 CSV | `진단 CSV · 진단 줄` | 늘 | 23 × (1 + 진단 수) |
| 진단 CSV | `진단 CSV · 응답 시간 기준 줄` | 리포트의 `latency_basis`가 `null`이 아닐 때 | 1 |
| 진단 CSV | `진단 CSV · 연결 방식 줄` | 리포트의 `connections`가 `null`이 아닐 때 | 2 |
| XLSX | `XLSX · 진단 시트` | 리포트의 `insights`가 비지 않았을 때 | 23 × (1 + 진단 수) |
| 비교 진단 CSV | `비교 진단 CSV · 진단 줄` | 늘 | 24 × (1 + 모든 run의 진단 수 합) |
| 비교 진단 CSV | `비교 진단 CSV · 응답 시간 기준 줄` | run 가운데 하나라도 `latency_basis`가 객체일 때 | 2 + 2 × run 수 |
| 비교 진단 CSV | `비교 진단 CSV · 연결 방식 줄` | run 가운데 하나라도 `connections`가 `null`이 아닐 때 | 3 + 3 × run 수 |
| 비교 XLSX | `비교 XLSX(기준 run N) · 진단 시트` | run 가운데 하나라도 `insights`가 비지 않았을 때 | 24 × (1 + 모든 run의 진단 수 합) |

유지 구간 시험은 줄 이름 앞에 기준 머리말이 붙는다(`run 전체 기준 진단 CSV · 진단 줄`). 덤프의 `file` 칸은 `insights-csv`·`비교 진단 CSV`이고 XLSX 쪽은 지금 그대로(`xlsx`·`비교 XLSX(기준 run N)`)다. 줄의 자리: run 하나는 기준마다 CSV 줄 → 진단 CSV 줄 → XLSX 줄, 비교는 기준 run마다의 줄이 모두 끝난 뒤 「기다린 갈래」 줄 앞.

**줄은 열쇠가 아니라 순서로 짝짓는다.** 진단에는 열쇠가 없다(같은 `kind`가 둘일 수 있다). 리포트 `insights`의 i째와 파일의 i째 본문 줄을 맞대고, 줄 이름은 `진단 N · <kind>`다. 파일에 줄이 모자라면 모자란 진단마다 23칸(비교 24칸)이 어긋난 칸이고, 남으면 남는 줄마다 1칸이다(덧말·덤프는 `EXTRA_ROWS` 20줄까지, 나머지는 「보이지 않은 나머지」). 그래서 가운데 줄 하나가 빠지면 뒤 줄이 모두 밀려 어긋난다. 비교 파일은 본문 줄을 `run_id` 칸으로 run마다 나눈 뒤 run 안에서 순서대로 짝짓는다(run 사이의 순서는 보지 않는다, 줄 이름 `run N · 진단 M · <kind>`). `run_id`는 run의 id와 글자까지 같아야 한다 — 대소문자만 다른 것을 포함해 어느 run의 id와도 같지 않은 줄은 남는 줄이고, 그 줄의 이름과 덧말에는 파일 글자 대신 「어느 run의 id와도 같지 않은 run_id」만 적는다.

**머리글과 칸.** 머리글은 이름으로 찾는다. 기다리는 이름 23개(비교는 `run_id`까지 24개) 하나하나가 맞댄 칸 하나라, 진단이 없는 run의 진단 CSV도 맞댄 칸이 23이다(머리글만 있는지를 본다). 같은 이름 둘·모르는 이름은 1칸씩 어긋난 칸이고, 그 판정은 run id를 가리기 전 글자로 한다. 칸 이름 23개와 칸마다의 형은 검증 도구가 **자기 상수로 따로** 가진다(`INSIGHT_COLUMNS`·`KINDS` — 컨트롤러의 목록을 가져오지 않는다). 기대 글자:

- CSV: 키가 없으면 빈 글자. 글자 칸은 그 글자, `step_id`·`error_kind`는 `=`·`+`·`-`·`@`·탭·CR로 시작하면 앞에 `'`. 소수 칸은 `f64`를 `{}`로 찍은 글자, 정수 칸은 십진 글자.
- XLSX: 「형을 담은 글자」로 맞댄다. 글자 칸은 32,767자에서 자르고 `'`를 붙이지 않으며, 빈 글자(`""`)는 빈 칸이어야 한다(실제 파일로 확인했다). 숫자 칸의 정수는 2^53을 넘으면 읽지 못한 값이다. 키가 없으면 빈 칸.
- 키는 있는데 형이 다르면(`null`·글자 자리의 수·정수 자리의 소수) 읽지 못한 값이라 어떤 칸과도 같지 않다. 진단 원소가 객체가 아니면 23칸 모두 그렇다.

**리포트를 먼저 본다.** 리포트에 `insights`가 없거나 배열이 아니면 그 파일의 `진단 줄`·`진단 시트`는 줄·맞댄 칸 없이 불일치 한 줄이다(사유 「리포트에 진단 목록이 없음」) — 머리글이 같다는 것만으로 「일치」가 되지 않는다. 10,000개를 넘으면 같은 꼴로 「리포트의 진단이 너무 많음」이다. 비교는 run 가운데 하나라도 그러면 그 묶음 전체가 그렇다. `Insights` 시트가 있어야 하는데 없으면 「시트 구성」 줄이 1칸, `진단 시트` 줄이 기다린 칸 전부를 센다. 없어야 하는데(진단 없음) 있으면 「시트 구성」 줄만 세고 내용은 보지 않는다.

**끝 블록.** 진단 CSV는 빈 줄로 블록을 나눈다. 첫 블록이 머리글과 본문이다. run 하나는 뒤 블록 가운데 줄이 하나이고 첫 칸이 `latency_basis`인 첫 블록을 `report.csv`와 같은 함수로 맞대고, 남은 뒤 블록 가운데 첫 칸이 `connection_mode`인 첫 블록(연결 방식 줄)도 `report.csv`와 같은 함수로 맞댄다. 비교는 첫 줄이 `run_id`·`latency_basis` 두 칸인 첫 블록에서 run마다 `run_id` 칸과 값 칸을 맞댄다(블록이 없는 run의 값은 `header`). 남은 뒤 블록 가운데 첫 줄이 `run_id`·`connection_mode`·`connections_opened_whole_run` 세 칸인 첫 블록(연결 방식 줄)도 같은 방식으로 맞댄다(`connections`가 없는 run의 두 값과 `null`인 수는 빈칸). 두 블록은 서로 기대지 않는다. 그 밖의 뒤 블록의 줄은 `진단 줄` 묶음의 남는 줄이다 — 본문 가운데 빈 줄이 끼면 그 뒤 진단 줄이 남는 줄이 되고 리포트의 뒤 진단은 없는 줄이 된다.

**실제 내보내기 함수와의 대조.** `crates/controller/tests/measurement_truth_test.rs`의 `real_report_to_insights_csv_matches_verify`·`real_comparison_to_insights_csv_matches_verify`와 XLSX 테스트 둘(`real_report_to_xlsx_matches_verify`·`real_comparison_to_xlsx_matches_verify`)이 컨트롤러의 `report_to_insights_csv`·`comparison_to_insights_csv`·`report_to_xlsx`·`comparison_to_xlsx`가 실제로 낸 바이트를 맞댄다. 진단 픽스처는 셋이다: 칸 23개를 모두 채운 것(가드 글자로 시작하는 `step_id` `=a,"b"\nc`·`error_kind` `-reset`, `972.0979928970337`, 음수 `onset_second`), `kind`·`severity`만 있는 것, `metric`이 빈 글자인 것. 검증 도구에 넘기는 리포트는 JSON 글자로 찍었다가 다시 읽은 값이다. 맞댄 칸: run 하나 CSV·XLSX 92(23 × 4), 비교 CSV·XLSX 120(24 × 5 — run 1 진단 셋, run 2 없음, run 3 하나), 비교 끝 블록 8(2 + 2 × 3), 연결 방식 블록 12(3 + 3 × 3). 테스트마다 리포트 값 하나를 바꾸면 그 묶음이 어긋난 칸 1로 불일치가 되는지도 본다(마지막 비트만 다른 `value`, `count` 7 → 8 등). 전체 판의 run은 칸 23개 가운데 9개만 내므로(spec §1.1 실측은 21칸 때의 9개이고, 뒤에 붙은 두 칸은 목표가 변하는 run에서만 실리는데 전체 판에는 그런 run이 없다) 나머지 14칸의 형·빈 칸은 이 테스트들이 본다.

**실측(2026-12-09, macOS, 릴리즈 빌드).**

- 띄우기 방식 전체 판(`just verify-measurement --dump-exports`) 두 번: 커밋 `ac1e4011`에서 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」·625.04초, 최종 리뷰 뒤 고친 커밋 `402bbdd5`에서 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」·624.91초(앞 값 1132줄 · 620초). 두 번 모두 「PC가 바빴다」 표시는 어느 시험에도 없었다.
- 늘어난 줄 62 = 1194 − 1132. 덤프에서 (파일, `file`, `basis`, `bundle`)의 서로 다른 조합을 세면 62다(`LC_ALL=C awk -F, '$1=="insights-csv" || $1=="비교 진단 CSV" || $3=="진단 시트" {print FILENAME "," $1 "," $2 "," $3}' exports-*.csv | LC_ALL=C sort -u | wc -l`, 두 실행의 목록이 같다): 진단 CSV `진단 줄` 21 + `응답 시간 기준 줄` 21(기준 없는 시험 19개 + `steady`의 두 기준) · XLSX `진단 시트` 7(`errors`·`fanout_vu`·`spread`·`steps`·`timeout`·`steady`의 두 기준) · 비교 진단 CSV 4 + 4 · 비교 XLSX `진단 시트` 5(`cmp_change` 기준 run 1–3, `cmp_steps` 기준 run 1–2). 덤프에 「보이지 않은 나머지」 행은 없다.
- 붙기 방식 한 번(워크트리의 릴리즈 컨트롤러를 빈 DB·`127.0.0.1:8099`로 따로 띄우고 `--controller http://127.0.0.1:8099 --dump-exports`, 커밋 `402bbdd5`): 종료 코드 1·「1131 / 1134 항목 일치, 실행 실패 0건, 돌리지 않음 1건」·598.56초. **어긋난 셋은 내보낸 파일 줄이 아니라 `steady` 시험의 초별 줄이다** — 「요청 수가 다른 초」(16초 746/745 · 17초 750/751)·「상태 코드별 수가 다른 초」·「응답 시간 표본 수가 다른 초」, 요청 하나가 Handicap에서는 16초째, 정답 서버에서는 17초째로 세어졌다. 이 실행에 「PC가 바빴다」 표시는 없었다(`steady` 깨어남 지연 p99.9 1,075µs · 최댓값 7,074µs). 원인은 확인하지 못했고 허용 폭·시험 조건은 손대지 않았다(roadmap §B123 (0)). 덤프 파일에 `same` = `false`인 칸은 0개이고 새 묶음 조합은 59개(62에서 돌리지 않은 `fanout_vu`의 3개를 뺀 수)다.
- 모양(`402bbdd5` 띄우기 방식의 `report.html`): 인쇄 규칙을 입힌 폭 718px 창에서 문서 폭 703px, 창 밖으로 나간 표 0개, 넘친 칸 0개. 새 줄 이름 칸 62개 가운데 57개는 한 줄(높이 26px), 기준 머리말이 붙은 5개(`run 전체 기준 진단 CSV · 진단 줄`·`… · 응답 시간 기준 줄`·`유지 구간 기준 진단 CSV · 진단 줄`·`… · 응답 시간 기준 줄`·`유지 구간 기준 XLSX · 진단 시트`)는 두 줄(43px)로 줄바꿈되어 칸 안에 든다. 세 줄인 칸은 없다. 새 CSS 규칙은 없다.
- 보고서 글: 「이 결과만으로 판단할 수 없는 것」에 「진단 내보내기」가 0번 나오고 「이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지」가 있다. 「내보낸 파일」·「비교 내보내기」 풀이가 진단 맞대기를 말한다.

**이 소절이 보지 않는 것.** 이 판의 run이 내지 않은 종류의 진단(전체 판에서 뜨는 종류는 그 run에 달려 있다) · 진단의 내용이 옳은지 · XLSX `Insights` 시트의 줄 사이 빈 줄과 칸 순서(본문은 칸이 있는 줄만 순서대로 보고, 칸은 머리글 이름으로 찾는다) · CSV의 잇단 빈 줄 수(블록을 나눌 때 잇단 빈 줄은 하나로 본다 — `report.csv`와 같다) · run 넷 이상의 비교 파일.

### 보지 않는 것

- 비교 CSV·비교 XLSX는 위 「비교 내보내기」 소절이, 진단 파일 넷은 「진단 내보내기」 소절이 맞댄다.
- 인쇄 숫자 — 브라우저가 그리므로 검증 도구 실행 파일 밖에서 따로 맞댄다(§8 「인쇄 숫자」, `just verify-print`).
- 계단 CSV의 내용, XLSX의 계단 시트의 내용, `Setup` 시트의 `name` 칸.
- 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지(전체 판의 run은 진단 종류 셋·칸 23개 가운데 9개만 낸다 — 나머지 칸은 실제 파일 테스트가 본다), 진단의 내용이 옳은지(떠야 할 때 떴는지·값이 정답 서버 기록과 맞는지).
- 표본을 고른 파일 — 내보내기 주소가 `sample`을 받지 않아 파일은 늘 통과한 요청 기준이다. 실패한 요청·모든 요청 기준의 파일은 없다.
- 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계).
- 파일 이름(`Content-Disposition`)·칸 순서(머리글 이름으로 찾는다)·서식.
- 컨트롤러의 내보내기 코드는 고치지 않는다. 불일치가 나오면 멈춰 보고하고, 고치는 일은 따로 정한다.

## 8. 인쇄 숫자(verify-print)

run 하나의 인쇄 보고서 화면(`/runs/<id>/print`)에 찍힌 숫자를 같은 run의 리포트 JSON과 맞댄다. 화면은 브라우저가 그리므로 검증 도구 실행 파일(`handicap-verify`) 밖의 Node 검사기(`scripts/verify-print/`)가 Playwright로 화면을 열어 글자를 읽는다. 조각 A1은 기준(SLO)이 없는 run의 숫자 전부와 명령·보고서까지였고, 조각 A2가 합격 기준을 건 시험 둘(`crit_pass`·`crit_fail`)과 판정 숫자(판정 상자·지표 칸의 목표 줄·그 밖의 기준 표·부록 표·속도 구간의 판정 쌍 칸)·요약 문장 속 숫자를 더했다. 조각 B1은 비교 인쇄 보고서 화면(`/scenarios/<id>/compare/print`)을 더했다 — 아래 「비교 인쇄(조각 B1)」. 조각 B2는 합격 기준을 건 비교 시험 `cmp_crit`와 비교 화면의 판정 글자를 더했다 — 「비교 인쇄(조각 B2)」.

### 쓰는 법

```bash
just verify-print                       # 인쇄 판 전체(시험 26개 — 한 run짜리 21 + 비교 시험 5)
just verify-print --only steps          # 시험 하나
just verify-print --out <폴더>           # 결과 폴더(기본 verify-print-report/<UTC yyyyMMdd-HHmmss>)
just verify-print-test                  # 검사기의 단위 시험(커밋 게이트 밖)
# 이미 떠 있는 컨트롤러의 run을 볼 때(run을 만들지 않는다, 주소는 루프백만):
node scripts/verify-print/run.mjs --controller http://127.0.0.1:<포트> --run <run id> [--run <run id> …]
# 같은 시나리오의 run 둘을 비교 인쇄로 볼 때(여러 번 줄 수 있고 --run과 섞을 수 있다):
node scripts/verify-print/run.mjs --controller http://127.0.0.1:<포트> --pair <run id>,<run id>
```

`just verify-print`는 컨트롤러·부하기·검증 도구를 릴리즈로 빌드하고 UI를 **늘** 다시 빌드한 뒤, 컨트롤러를 빈 포트·임시 DB로 띄우고 검증 도구의 인쇄 판(`--suite print`)으로 run을 만든다. 그 run마다 표준판·요약판을 열어(유지 구간 표시가 있는 run은 기준마다 — `steady`는 네 화면) 맞대고, 띄운 것을 모두 내린다. 터미널 끝의 세 줄은 「인쇄 숫자: N / M 묶음 일치(칸 K개)」, 「측정 검증: …」(검증 도구의 요약 줄 그대로 — 인쇄 판정의 종료 코드를 바꾸지 않는다), 「보고서: <경로>」다. 결과 폴더에는 `print-report.html`·`print-raw.json`과 검증 도구의 결과 `measure/`가 생긴다.

종료 코드: 0 = 모든 묶음 일치, 1 = 불일치, 2 = 쓰는 법이 틀렸거나 도구가 실패함, 130 = 끊김(Ctrl-C·SIGTERM·터미널 닫힘).

맞대지 못한 것도 묶음으로 센다: 읽지 못한 run·run이 없는 시험·범위 밖 run 하나, 열지 못한 화면 하나, 기다렸는데 나오지 않은 갈래 하나가 각각 맞댄 칸 0개인 불일치 묶음 하나다. 그래서 화면 하나를 못 열면 「236 / 237 묶음 일치」처럼 찍힌다.

### 맞대는 것

묶음은 `화면 × 자리`다. 기대한 절·표·줄·칸이 화면에 없거나 기대하지 않은 줄이 있으면 그 묶음은 불일치다. 쪽 경계에서 나뉜 표는 조각을 이어 한 표로 읽는다. 표의 줄은 단계 이름으로 리포트의 스텝과 짝짓는다(이름은 run에 저장된 시나리오에서 읽는다).

| 묶음 | 화면 | 맞대는 것 |
|---|---|---|
| 측정 식별 | 표준판·요약판 | `#` 뒤 여섯 글자 = run id의 끝 여섯 글자 |
| 다른 기준 줄 | 표준판·요약판 | 기준 블록이 있는 run: 다른 기준의 처리량·95% 응답 시간·오류율. 없는 run: 줄이 없어야 한다 |
| 지표 칸 | 표준판·요약판 | 넷의 값과 「실패 N건 / 전체 M건」 |
| 판정 상자 | 표준판·요약판 | 기준 없는 run: 「기준 미설정」 꼴과 칸마다 「목표 없음」 꼴. 기준 있는 run: 상자의 「적합」·「부적합」과 「기준 N개 …」 글자, 지표 칸마다 목표 줄의 기준 글자·판정 낱말·실측 글자(기준이 없는 칸은 「목표 없음」 꼴) |
| 요약 문장 | 표준판·요약판 | 「요약 (자동 작성)」의 보이는 문장을 꼴로 알아보고 그 안의 수: 모두 지킴의 N, 넘음·모자람 문장 전체(이름·실측·기준·꼬리 표시·「 외 N개」), 오류 몫·흩어짐의 N%와 코드가 그 단계에 1건 이상 있는지, 가려진 응답의 건수, 느린 단계의 실측·기준, 「오류 없이 끝났습니다」 줄의 95% 응답 시간. 「모두 지켰습니다」는 판정이 없거나 못 지킨 줄이 있으면, 「오류 없이 끝났습니다」는 오류가 1건이라도 있거나 모두 지킨 판정이 있으면 불일치다. 숫자가 든 문장이 어느 꼴도 아니면 불일치 |
| 그 밖의 기준 | 표준판·요약판 | 지표 칸에 들어가지 않은 기준 줄. 표준판: 6줄 이하면 그대로, 넘으면 못 지킨 줄 먼저 6줄 + 「외 …」 줄. 요약판: 화면의 꼴대로 — 못 지킨 줄의 표(3줄 또는 1줄) + 「외 미달 N개」, 또는 「그 밖의 기준 N개 중 M개 미달」 한 줄. 줄마다 이름·기준·실측·판정 네 칸 |
| 단계별 결과 표 | 표준판·요약판 | 줄마다 요청 수·95% 응답·응답 코드 칸·「보내지 않음」·「오류 N%」, 줄의 수, 코드가 어느 칸엔가 들어 있는지 |
| 부록 판정 표 | 표준판 | 지표 칸 밖 기준 줄이 6개를 넘을 때만 있어야 하고 모든 줄을 판정 줄 순서로 싣는다. 줄마다 네 칸 |
| 응답 시간 통계 표 | 표준판 | 스텝 줄과 「모든 단계」 줄의 여덟 칸, 절이 있어야 하는지 |
| 준비 스텝 표 | 표준판 | 머리 문장의 수, 줄마다 요청 수·오류 수·p50·p95·최대·코드별 건수, 절이 있어야 하는지 |
| 응답 속도 구간 표 | 표준판 | 줄마다 구간 칸의 백분율·「실패」 칸, 머리글의 경계 숫자, 절이 있어야 하는지. 응답 시간 기준이 걸린 줄의 「초과」 칸과 오류율 기준이 걸린 줄의 「실패」 칸은 판정 쌍의 실측 글자(뒤의 `*` 포함). 두 구간 표(이내·초과)와 합친 구간 칸도 읽는다 |

기준 표의 줄은 **자리로** 맞댄다 — 화면이 줄을 고르는 약속(판정 줄 순서, 6줄을 넘으면 못 지킨 줄 먼저, 요약판은 못 지킨 줄의 앞 것)을 검사기가 따로 계산해 화면의 i번째 줄을 기대의 i번째 줄과 견준다. 그래서 숫자는 다 맞아도 못 지킨 줄이 「외 …」로 접혀 있으면 불일치다. 넘음·모자람 문장은 판정 줄 순서의 첫 못 지킨 줄로 기대 문장을 만든다.

판정 쌍(기준과 실측을 나란히 찍는 글자)의 규칙도 따로 가진다: `_ms`는 ms 소수 셋째 자리까지(뒤 0 없음), `_count`는 건수, 백분율·처리량은 두 값이 다르면 기본 자릿수(판정 기준의 백분율 2 · 처리량 1 · 속도 구간 칸 1)부터 6까지 올려 두 글자가 처음 달라지는 자릿수로, 끝내 같으면 기본 자릿수에 꼬리 표시(「기준과 차이가 아주 작음」·속도 구간 칸은 `*`).

기준은 걸었는데 리포트에 판정이 없거나 판정 줄 수가 건 기준 수와 다른 run(서버가 기준을 건너뛴 run — 화면은 「평가 불가」 줄을 그린다)은 「이 검사의 범위 밖」 한 줄이다.

두 기준 시험은 `steps` 시험(전체 판 조건)에 run의 `criteria`만 더한 것이고, 검증 도구의 허용 폭은 `steps`의 줄을 빌린다(`CaseSpec.tolerance_id`). 검사기는 두 시험에서 기다린 갈래(적합·부적합 상자, 지표 칸의 달성·미달 줄, 본문 판정 표 6줄 + 「외」 줄, 부록 8줄, 스텝 기준 줄, 임의 백분위 줄, 속도 구간의 판정 쌍 칸)가 한 번도 맞대어지지 않으면 「기다린 갈래」 불일치를 낸다.

글자 규칙(건수·백분율·처리량·응답 시간 계단·통계 칸)은 검사기가 `ui/src`를 부르지 않고 따로 가진다(`scripts/verify-print/src/format.mjs`). 낱말 글자는 `words.mjs`에 옮겨 적고 `test/words.test.mjs`가 `ui/src/i18n/ko.ts`의 키와 값으로 묶는다. 같은지의 판정은 화면에서 읽은 글자 그대로 하고, 공백 묶음을 한 칸으로 바꾸고 앞뒤 공백을 떼는 것만 다듬기다.

### 보지 않는 것

- 요약 문장 가운데: 「문제 단계」 문장 전체, 문장이 말하는 시각, 느린 단계 문장의 「 외 N개」, 오류 몫 문장의 코드가 「가장 많은 것」인지(1건 이상 있는지만 본다), 화면이 여러 꼴 가운데 어느 꼴을 골랐는지(화면이 고른 꼴대로 수만 맞댄다). 못 지킨 기준이 있는데 판정 문장이 화면에 없어도 지나간다(보이는 문장만 본다).
- 이름이 같은 단계가 둘 이상일 때 문장이 그 가운데 어느 단계를 말하는지 — 같은 이름의 어느 한 단계와 수가 맞으면 일치로 본다(종이에서도 둘을 가릴 수 없다). 그래서 같은 이름의 다른 단계와 수가 우연히 같으면 틀린 문장이 지나갈 수 있다.
- 본문 판정 표의 「외 …」 줄이 가리키는 부록 번호(「부록 N 참조」의 N — 화면 글자를 그대로 받는다).
- 판정이 없는 기준(「평가 불가」·「판정 안 함」 꼴) — 그런 run은 범위 밖 한 줄이다. 유지 구간 기준 리포트만 판정 줄이 모자라면 그 기준의 화면만 범위 밖이다.
- 계단 부하 run의 인쇄(검증 시험에 계단 run이 없다). 비교 인쇄 보고서에서 보지 않는 것은 아래 「비교 인쇄(조각 B1)」에 따로 적었다.
- 그림(시간에 따른 변화·응답 시간·부록의 단계별 그림)의 축 눈금·점·막대.
- 측정 조건·대상 시스템·측정 일시(run 설정을 옮겨 적은 것이다).
- 오류로 센 코드의 분류에 기대는 것: 단계별 결과 표의 「그 밖」 칸과 칸의 색·표지, 상태 낱말, 요약판이 어느 단계를 골라 보이는지.
- 속도 구간 표 아래의 풀이 줄·각주(「* 기준과 차이가 아주 작은 값입니다.」 포함), 표의 ▲·✕ 기호, 용어 풀이, 쪽 번호.
- 표본을 「모든 요청」·「실패한 요청」으로 바꾼 인쇄(인쇄 화면은 표본 인자를 읽지 않는다).
- 종이에 실제로 찍힌 모양(쪽 나눔·잘림) — 화면의 글자를 읽고 PDF를 만들지 않는다.
- 요청 0건·중단·실패한 run의 인쇄(「범위 밖」으로 적는다).
- 이 판의 run이 밟지 않은 표시 갈래 — 보고서가 「나오지 않은 갈래」로 이름을 적는다. 불일치가 아니다. `over60` 시험이 꼭 밟아야 하는 셋(평균 「이상」·통계 60초 칸·단계별 결과 줄)과 두 기준 시험이 꼭 밟아야 하는 갈래(위 「맞대는 것」)만 안 나오면 불일치다.
- CI에서 돌리기·Windows 실행 파일에 넣기.

### 실측(2026-12-10, macOS, 릴리즈 빌드, 커밋 `4ddb79fa`)

- **전체 판 다섯 번**(`just verify-print --out <스크래치>/vp-full-N`, N = 2·4·5·6·7): 다섯 번 모두 종료 코드 0·「인쇄 숫자: 260 / 260 묶음 일치(칸 1488개)」·「측정 검증: 975 / 975 항목 일치, 실행 실패 0건」. 길이 505·506·506·506·506초(`date +%s`의 차 — 빌드 포함). 시험 19개 · 화면 40개(표준판 20 · 요약판 20, `steady`가 네 화면) · 열지 못한 화면 0 · 기다린 갈래 빠짐 0.
- **조건이 달랐던 실행 둘.** N = 1은 화면 읽기 커밋 `98033797`(Ctrl-C·오류 처리를 고치기 전)에서 돌았고 값은 위와 같다(506초). N = 3은 노트북이 닫혀 잠든 구간(`pmset -g log`의 07:54:47 Sleep – 07:59:57 Wake)을 걸쳤다: 인쇄 판정은 260 / 260으로 같았고, 측정 검증이 「974 / 975」였다(`loop` 시험 스텝 t의 「본문까지 p99」 — 잰 값 10,615µs, 정답 서버 7,805µs, 위쪽 한계 +1,807.805µs; 그 실행의 멈춤 표시는 `loop` 19번·가장 긴 31.364ms, `conn_close` 141.597ms). 길이 800초. 이 불일치가 잠든 것 때문인지는 확인하지 않았다 — 시각이 겹친다는 것까지다.
- **일곱 실행의 묶음이 같다**: `print-raw.json`의 (시험, 화면, 기준, 묶음 이름, 맞댄 칸 수) 목록이 일곱 번 모두 같다(스크래치 python으로 목록을 통째로 견줌).
- **묶음과 칸**(화면 수 × 묶음, 칸의 합):

  | 묶음 | 표준판 묶음 / 칸 | 요약판 묶음 / 칸 |
  |---|---|---|
  | 측정 식별 | 20 / 20 | 20 / 20 |
  | 다른 기준 줄 | 20 / 24 | 20 / 24 |
  | 지표 칸 | 20 / 100 | 20 / 100 |
  | 판정 상자 | 20 / 100 | 20 / 100 |
  | 단계별 결과 표 | 20 / 145 | 20 / 145 |
  | 응답 시간 통계 표 | 20 / 420 | – |
  | 준비 스텝 표 | 20 / 30 | – |
  | 응답 속도 구간 표 | 20 / 260 | – |

  합 260묶음 · 1,488칸. `steady`의 네 화면은 모두 「다른 기준 줄」이 3칸이다(다른 run은 「줄이 없음」 1칸).
- **나오지 않은 갈래 9개**(검사기가 아는 19개 가운데, 최종 코드 `f8c6aa9d`의 실행 — 그 앞 일곱 번은 목록에 「두 구간 속도 표」가 더 있어 10개였다. 그 꼴은 A1이 맞대지 않고 「아직 맞대지 않음」 불일치로 내므로 최종 리뷰 뒤 목록에서 뺐다): 접힌 코드 칸 · 보내지 않음 칸 · 60초 이상 · 59.9초 · 표본 없는 통계 줄 · 표본 없는 95% 칸 · 다른 기준 줄 값 없음 · 요약판 나머지 줄 · 빈 속도 구간 줄. 이 갈래의 글자는 이 판으로 확인되지 않았다(단위 시험만 본다).
- **되돌려 확인 셋**(`ui/src`를 잠깐 고쳐 UI를 다시 빌드, 끝나고 원복 — `git diff --quiet ui/src` 0):
  - ① `ui/src/print/statsTable.ts`의 p95 칸에 1,000µs를 더함 → `just verify-print --only steps` 종료 코드 1·「12 / 13 묶음 일치」, 표준판 「응답 시간 통계 표」 4칸 불일치(예: `① a p95` 찍힌 글자 8 · 기대 글자 7).
  - ② 통계 절을 그리지 않게 함(`drawn = false`) → 종료 코드 1·「12 / 13 묶음 일치(칸 75개)」, 「응답 시간 통계 표」가 「절이 없음 / 표가 있음」.
  - ③ 워크트리의 릴리즈 컨트롤러를 빈 DB·`127.0.0.1:18099`로 따로 띄우고 없는 run id로 `--controller … --run 01ARZ3NDEKTSV4RRFFQ69G5FAV` → 종료 코드 1, 그 run의 덧말 「run을 읽지 못함」, 터미널 줄은 「인쇄 숫자: 0 / 1 묶음 일치(칸 0개)」(커밋 `f8c6aa9d` — 그 앞 커밋 `4ddb79fa`에서는 「0 / 0」이었고 최종 리뷰가 잡아 고쳤다). 보고서와 `print-raw.json`에 주소·포트 0건(`grep -c '127.0.0.1\|18099'`).
  - 고치지 않은 `--only steps`: 종료 코드 0·「13 / 13 묶음 일치(칸 107개)」.
- **끊기 둘**(검사기 프로세스에 SIGINT): 전체 판 60초째(run이 도는 중 — 컨트롤러 1·검증 도구 1·부하기 3) → 종료 코드 130, 신호에서 끝까지 1초 미만(`date +%s`의 차 0). `--only steps`에서 검사기의 브라우저가 뜬 직후 → 종료 코드 130, `pgrep -f ms-playwright` 줄 수가 13에서 돌리기 전의 9로 돌아옴(9는 이 PC에 떠 있던 다른 브라우저). 둘 다 끝난 뒤 `pgrep -fl "verify-print[.]db"`·`pgrep -fl "handicap-verify --controlle[r]"` 출력 없음, `pgrep -f target/release/worker` 0줄(돌리기 전 0), 임시 폴더(`$TMPDIR/verify-print-*`) 0, `print-report.html` 없음.
- **보고서 모양**(`vp-full-1/print-report.html`, Playwright로 잼): 인쇄 규칙을 입힌 폭 718px에서 문서 폭 718px·넘친 칸 0개, 폭 1,280px에서 문서 폭 1,280px·넘친 칸 0개. 불일치가 가장 많은 꼴(덧말 20줄 + 나머지 줄, 64자 글자)은 단위 시험이 만든 표본 보고서로 쟀고 두 폭 모두 넘친 칸 0개였다.
- **최종 리뷰 뒤 고친 코드(`f8c6aa9d`)로 다시**: 전체 판 한 번 — 종료 코드 0·「인쇄 숫자: 260 / 260 묶음 일치(칸 1488개)」·「측정 검증: 975 / 975 항목 일치, 실행 실패 0건」·506초(브라우저 샌드박스 켬·허용 주소를 띄운 컨트롤러 하나로 좁힘·각주 건수 맞대기가 들어간 뒤다 — 이 판의 run에는 각주가 없어 칸 수가 그대로다). 보고서 모양 718px·1,280px 넘친 칸 0개. `--only steps`에서 브라우저가 뜬 직후 SIGHUP → 종료 코드 130, 컨트롤러·부하기·검사기의 브라우저·임시 폴더 0, `print-report.html` 없음.
- **단위 시험**: 200개가 통과(`node --test test/*.test.mjs`, 커밋 `f8c6aa9d`).
- **전체 판은 그대로다**(`just verify-measurement --out <스크래치>/vm2`, 커밋 `4ddb79fa`): 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」·620초 — 줄 수 1194가 인쇄 판을 더하기 전과 같다. 그 앞의 한 번은 노트북이 닫혀 잠든 구간(08:46:56 Sleep – 08:51:29 Wake)을 걸쳐 종료 코드 1·「1191 / 1194」·891초였다: 어긋난 셋은 모두 「본문까지 p99」(`steps` 스텝 b 25,071µs / 정답 서버 22,970µs, `loop` run 전체 18,047 / 15,683, `loop` 스텝 l 21,775 / 16,105), 멈춤 표시는 `loop` 28번·가장 긴 123.787ms. 줄 수는 그때도 1194였다. 잠든 것이 원인인지는 확인하지 않았다.

### 실측(조각 A2, 2026-12-10, macOS, 릴리즈 빌드, 커밋 `bc2a338d`)

- **전체 판 다섯 번**(`just verify-print --out <스크래치>/vp-a2-N`, N = 1–5): 다섯 번 모두 종료 코드 0·「인쇄 숫자: 396 / 396 묶음 일치(칸 1970개)」·「측정 검증: 1079 / 1079 항목 일치, 실행 실패 0건」. 시험 21개 · 화면 44개(표준판 22 · 요약판 22) · 열지 못한 화면 0 · 기다린 갈래 빠짐 0. 길이는 N = 2–5가 548·548·548·548초(`date`의 차 — 빌드 포함), N = 1은 재지 않았다(9분쯤). 다섯 번 사이에 노트북이 잠든 구간은 없다(`pmset -g log`의 마지막 Wake가 10:32, 실행은 13:19–14:05).
- **다섯 실행의 묶음이 같다**: `print-raw.json`의 (시험, 화면, 기준, 묶음 이름, 맞댄 칸 수, 판정) 목록이 다섯 번 모두 같다(스크래치 python으로 목록을 통째로 견줌).
- **기준 시험 둘이 측정 검증에 더한 줄**: A1의 975줄에서 104줄 늘었다. `measure/raw.json`에서 `steps`·`crit_pass`·`crit_fail`이 각각 52줄이라 늘어난 것은 `steps`의 줄 수의 두 배이고, 다섯 번 모두 두 시험이 「일치」다 — 기준을 더한 것이 기존 맞대기(정답 서버·CSV·XLSX)에 다른 줄을 더하거나 어긋나게 하지 않았다. 두 시험의 응답 시간 줄은 `steps`의 허용 폭 안이었다(다섯 번).
- **묶음과 칸**(화면 수 × 묶음, 칸의 합):

  | 묶음 | 표준판 묶음 / 칸 | 요약판 묶음 / 칸 |
  |---|---|---|
  | 측정 식별 | 22 / 22 | 22 / 22 |
  | 다른 기준 줄 | 22 / 26 | 22 / 26 |
  | 지표 칸 | 22 / 110 | 22 / 110 |
  | 판정 상자 | 22 / 126 | 22 / 126 |
  | 요약 문장 | 22 / 56 | 22 / 56 |
  | 그 밖의 기준 | 22 / 47 | 22 / 27 |
  | 단계별 결과 표 | 22 / 175 | 22 / 175 |
  | 부록 판정 표 | 22 / 54 | – |
  | 응답 시간 통계 표 | 22 / 486 | – |
  | 준비 스텝 표 | 22 / 32 | – |
  | 응답 속도 구간 표 | 22 / 294 | – |

  합 396묶음 · 1,970칸. `crit_fail` 표준판은 「판정 상자」 14칸 · 「요약 문장」 6칸 · 「그 밖의 기준」 26칸(6줄 × 4 + 줄 수 + 「외」 줄) · 「부록 판정 표」 33칸(8줄 × 4 + 줄 수), `crit_pass`는 「판정 상자」 12칸 · 「그 밖의 기준」 1칸(표 없음) · 「응답 속도 구간 표」 19칸이다.
- **요약판의 세 꼴**: `crit_fail` 요약판은 못 지킨 줄 **1줄짜리 표** 꼴로 맞대어졌다(「그 밖의 기준」 6칸 — 1줄 × 4 + 줄 수 + 「외 미달」 줄). 건수 한 줄 꼴은 이 판에서 나오지 않았다(「나오지 않은 갈래」에 「요약판 판정 한 줄」). 3줄짜리 표 꼴은 Task 3 때 6초짜리 run의 요약판에서 화면 글자로 한 번 읽혔을 뿐이고(3줄 + 「외 미달 1개 — 표준판 참조」 — 그때는 맞대는 묶음이 없었다) 이 판에서는 나오지 않았다. 실제 화면에서 3줄 꼴이 맞대어진 적은 없다(단위 시험만) — 표 꼴 둘은 갈래 이름이 「요약판 판정 표」 하나라 보고서로는 가려지지 않는다.
- **나오지 않은 갈래 17개**(그때 검사기가 알던 45개 가운데 — 최종 리뷰 뒤 「문장: 문제 단계」를 목록에서 빼 44개가 됐다. 그 문장은 칸을 맞대지 않으므로 「나왔다」고 세지 않는다. 17개 목록은 그대로다): 접힌 코드 칸 · 보내지 않음 칸 · 60초 이상 · 59.9초 · 표본 없는 통계 줄 · 표본 없는 95% 칸 · 다른 기준 줄 값 없음 · 요약판 나머지 줄 · 빈 속도 구간 줄 · 요약판 판정 한 줄 · 판정 쌍 자릿수 늘림 · 판정 쌍 꼬리 표시 · 잘린 기준 줄 · 표본 없는 기준 줄 · 합친 구간 칸 · 문장: 오류 흩어짐 · 문장: 가려진 응답. 이 갈래의 글자는 이 판으로 확인되지 않았다. 이 가운데 넷은 아래 되돌려 확인의 run에서 따로 맞대어졌다(판정 쌍 자릿수 늘림 · 판정 쌍 꼬리 표시 · 표본 없는 기준 줄 · 표본 없는 95% 칸).
- **되돌려 확인 ④(판정 쌍의 자릿수 늘리기)**: 이 판의 값으로는 자릿수가 늘지 않으므로(위 목록) 붙기 방식으로 봤다. 워크트리의 릴리즈 컨트롤러를 빈 DB·`127.0.0.1:18099`로 따로 띄우고, 모든 요청에 500을 주는 작은 서버를 대상으로 5초짜리 run을 만들었다(오류율이 정확히 1 — 기준 `max_error_rate: 0.99996`, `max_p95_ms: 5000`).
  - 고치지 않은 화면: `--controller … --run <id>` → 종료 코드 0·「18 / 18 묶음 일치(칸 68개)」. 화면은 「목표 99.996% 이하 … (측정 100.000%)」로 셋째 자리까지 늘려 찍었고 검사기의 기대와 같았다.
  - `ui/src/print/format.ts`의 `digitPair`에서 반복을 기본 자릿수에서 끝내게 바꾸고 UI를 다시 빌드 → 종료 코드 1·「16 / 18 묶음 일치」, 표준판·요약판의 「판정 상자」가 각각 2칸 불일치(「오류율 목표」 찍힌 글자 「목표 100.00% 이하」 · 기대 「목표 99.996% 이하」, 「오류율 실측」 찍힌 글자 「측정 100.00%, 기준과 차이가 아주 작음」 · 기대 「측정 100.000%」).
  - 원복(`git diff --quiet ui/src` 0) 뒤 다시 빌드 → 종료 코드 0·「18 / 18」.
  - 같은 대상에 기준을 6자리까지 같게 건 run(`max_error_rate: 0.9999999996` 외 여섯) → 종료 코드 0·「18 / 18 묶음 일치(칸 102개)」, 꼬리 표시 갈래가 맞대어졌다.
  - 네 보고서와 `print-raw.json`에 주소·포트 0건(`127.0.0.1`·`18099`를 셈).
- **보고서 모양**(`vp-a2-1/print-report.html`과 되돌려 확인의 불일치 보고서, Playwright로 잼 — `scrollWidth > clientWidth`인 요소 수): 인쇄 규칙을 입힌 폭 718px에서 문서 폭 718px·넘친 요소 0개, 폭 1,280px에서 문서 폭 1,280px·넘친 요소 0개. 두 파일 모두 같다.
- **단위 시험**: 307개가 통과(`just verify-print-test`, 커밋 `bc2a338d`). 검증 도구 쪽은 커밋 게이트의 cargo 시험(`handicap-verify` 955개, 커밋 `ac517691`).
- **전체 판은 그대로다**(`just verify-measurement --out <스크래치>/vm-a2`): 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」·620초 — 줄 수 1194가 기준 시험을 더하기 전과 같다(두 시험은 인쇄 판에만 있다).
- **최종 리뷰 뒤 고친 코드(`50f96381`·`bbc275f7`)로 다시**: 전체 판 한 번(`vp-a2-7`) — 종료 코드 0·「인쇄 숫자: 396 / 396 묶음 일치(칸 1970개)」·「측정 검증: 1079 / 1079 항목 일치, 실행 실패 0건」·548초, 기다린 갈래 빠짐 0, 나오지 않은 갈래는 같은 17개. 보고서 모양 718px·1,280px 넘친 요소 0개. 고친 것: 못 지킨 줄이 있거나 판정이 없는데 「모두 지켰습니다」, 오류나 판정이 있는데 「오류 없이 끝났습니다」가 찍히면 불일치(그 앞에는 수만 맞으면 일치였다) · 맞대지 않은 갈래를 「나왔다」고 세던 두 곳 · 유지 구간 기준 리포트의 범위 판정 · 단계 이름에 든 제어 글자가 문장 정규식의 구조를 바꾸던 것 · 단계가 아주 많을 때의 문장 맞대기 속도(이름 5,000개 · 문장 4개가 14.3초 → 14ms, 고친 사람이 잰 값) · 단계 이름의 앞뒤 공백. 단위 시험 320개가 통과(`just verify-print-test`, 커밋 `bbc275f7`). 되돌려 확인 ④와 전체 판(`just verify-measurement`)은 이 수정 뒤에 다시 돌리지 않았다 — 수정이 `scripts/verify-print`의 문장·갈래·범위 판정 쪽이고 검증 도구(Rust)는 바뀌지 않았다.
- **이 판으로 확인하지 못한 것**: 서버가 기준을 건너뛴 run의 「범위 밖」 판정(단위 시험만), 유지 구간 표시와 합격 기준을 함께 건 run(인쇄 판에 없다 — 범위 판정은 기본 리포트의 판정 줄 수만 본다), 요약판의 건수 한 줄 꼴·3줄짜리 표 꼴, 합친 구간 칸(단위 시험만). 두 구간 표는 `crit_fail`(95% 기준 1ms — 경계가 1초 이하)의 표준판에서 맞대어졌다(「응답 속도 구간 표」 15칸 = 4줄 × 3칸 + 머리글 2 + 1, 세 구간 표인 `crit_pass`는 19칸).

### 비교 인쇄(조각 B1)

인쇄 판에 전체 판의 비교 시험 넷(`cmp_change` run 3 · `cmp_steps` run 2 · `cmp_setup` run 3 · `cmp_over60` run 2)이 뒤에 붙는다(조각 B2부터는 그 뒤에 인쇄 판에만 있는 `cmp_crit` run 2가 하나 더 붙어 비교 시험이 다섯이다). 검사기는 `measure/raw.json`의 `run_ids`를 읽어 비교 인쇄 화면을 열고, 두 run의 리포트 JSON(`/api/runs/<id>/report`, 기준 인자 없음)에서 **따로 계산한** 기대 글자와 맞댄다. 변화 분류(하한 5ms·0.0005, 5% 이내, 여유 1e-9)·변화율 글자·자릿수 늘리기·조사 고르기는 `ui/src`를 부르지 않고 `scripts/verify-print/src/change.mjs`·`josa.mjs`에 따로 있다. 비교 시험의 run은 비교 화면으로만 본다(run 하나의 인쇄 화면은 열지 않는다).

**여는 화면**(run n개인 시험): 모든 쌍 × 표준판·요약판(`runs=<모든 id>&pair=<a>,<b>`), 첫 쌍을 거꾸로 준 표준판 하나, n이 3이면 `pair` 없는 표준판 하나(기대 쌍 = 가장 먼저 잰 run과 가장 늦게 잰 run)와 `baseline=<둘째로 잰 run>`을 준 표준판 하나. run 둘이면 3개, 셋이면 9개 — 조각 B1의 판은 3 + 9 + 9 + 3 = 24개, `cmp_crit`가 붙은 조각 B2부터는 27개다. 이전·이후는 검사기가 잰 순서(`started_at ?? created_at` → `created_at` → id)로 따로 정한다. `--pair`는 그 쌍의 표준판·요약판 둘을 연다(주소는 `pair` 없이 `runs=<a>,<b>` — 이전·이후는 적은 순서가 아니라 잰 순서다). 시나리오 id는 ULID인지만 보고, 다른 시나리오의 run이 섞였는지는 미리 가리지 않는다 — 화면이 안내 글을 그려 「열리지 않음」 불일치가 된다.

**묶음**(표준판 여덟, 요약판은 앞의 넷):

| 묶음 | 맞대는 것 |
|---|---|
| 머리 | run 상자 둘의 역할 낱말(이전·이후) + `#` 뒤 여섯 글자, 판정 낱말(리포트의 판정으로 — 「● 적합」·「✕ 부적합」·「기준 미설정」, 조각 B2) |
| 종합 상자 | 「주요 지표 N개 중」·좋아짐·비슷·나빠짐 개수, 결론 글자. 「조건이 달라 단정하지 않음」 줄이 있으면 결론은 「※ 참고용」이어야 하고, 두 run의 시나리오 글·`profile`·`env`·규칙 번호·부하기 수·고른 측정 기준이 같으면 그 줄이 없어야 한다. 판정 줄(「판정 ✕ → ●」·「판정 ● → ✕」)은 두 run의 기준이 같고 판정이 부적합 ↔ 적합으로 바뀐 때에만 있어야 하고, 결론은 그 한 표를 더해 정한다(개수 글자에는 더하지 않는다, 조각 B2) |
| 요약 문장 | 줄을 꼴로 가려 1번(판정 — 세 꼴과 「기준 N개를 모두 지켰습니다.」를 글자까지, 조각 B2)·2번(가장 큰 변화 + 코드 문장)·3번(반대 방향)·5번(준비 실패)을 글자까지, 4번(참고용)은 있고 없음만. 「한눈에 보기」 칸이 없는 요약판은 2·3·5번이 **모두** 없는 것까지 받는다(일부만 없으면 불일치) |
| 핵심 지표 표 | 표준판 여덟 줄·요약판 여섯 줄, 줄마다 이전·이후·변화 글자(화살표 포함)·낱말·칸 수, 머리글, 줄 수 |
| 단계별 95% 응답 시간 표 · 단계별 평균 응답 시간 표 | 머리글, 줄마다 이름·덧말(「(이후 측정에 없음)」 등)·`이전 → 이후 (±N%)`·낱말·기준 넘나듦 글자(「기준 안으로」·「기준 초과」·없음, 조각 B2)·칸 수, 줄 수. 줄은 자리로 짝짓는다(이후 run의 단계 줄 + 이전에만 있는 단계) |
| 단계별 오류 표 | 줄마다 이름·덧말·오류율 쌍·코드 칸(세 자리 코드·응답 없음·보내지 않음·그 밖의 코드)·변화 낱말·칸 수, 가운데 칸이 5개를 넘지 않는지, 접힌 코드 덧글의 건수, 코드가 어느 칸엔가 들어 있는지. 별표(`*`)가 있으면 불일치 |
| 속도 구간 비교 표 | 두 줄(이전·이후)의 구간 백분율·실패, 경계 글자(머리글 또는 줄마다의 「<경계> 기준」), 절이 있어야 하는지 |

오류로 센 코드의 분류에 기대는 칸(오류율 줄의 변화·종합 상자의 개수와 결론·코드 문장·오류 표)은 **간단한 쌍**에서만 맞댄다 — 두 리포트의 `status_rule`이 2이고 두 시나리오 어디에도 상태 코드 검사가 없는 쌍이다(인쇄 판의 모든 시험). 그렇지 않은 쌍은 그 묶음에 「이 검사의 범위 밖(간단하지 않은 쌍)」 한 줄이 붙고 불일치로 센다. 둘 가운데 하나가 완료가 아니거나 계단 부하거나 요청 0건인 쌍은 화면을 열지 않고 「이 검사의 범위 밖」으로 적는다(불일치).

**보지 않는 것**: 조건 카드·측정 조건 대조 표·요약 문장 4번 줄의 글자(종합 상자가 참고용인지도 화면에서 읽는다) · 「남은 문제」 목록과 오류 표의 「남은 문제」 작은 글자 · 그림(덤벨의 점·눈금·기준 선, 핵심 지표 막대, 겹쳐 보기, 속도 구간 막대) · 간단하지 않은 쌍의 분류에 기대는 칸, 「응답 받은 뒤 실패」 칸, 별표의 각주 · 어느 코드가 「그 밖의 코드」로 접히는지(접힌 목록은 화면의 덧글에서 읽고 건수만 맞댄다) · run 넷 이상에서 쌍 고르기, run 둘에 `baseline`을 준 화면 · 요약판이 몇 단계로 줄었는지 · 머리의 측정 기간·라벨·시나리오 이름·작성일, 쪽 번호. 조각 B2 뒤에도 보지 않는 것은 아래 「비교 인쇄(조각 B2)」에 적었다.

#### 실측(조각 B1, 2026-12-10, macOS, 릴리즈 빌드)

아래에서 「앞 코드」는 커밋 `68b8326a`(+ 주석 한 줄·단언 하나 = `685cc978`), 「최종 코드」는 최종 리뷰 뒤 고친 `cd21e8ce`·`5261a585`다. 최종 리뷰가 고친 것: 「핵심 지표 표」가 줄마다 칸 수를 맞댄다(덧칸이 붙거나 칸이 빠진 줄이 일치로 지나갔다) · 합격 기준 없는 쌍의 판정 줄 · `--pair` 주소 · 시나리오 id 검사 · 덧글 정규식. 칸 수는 묶음이 맞대는 칸이 늘어 3,819에서 4,019가 됐다.

- **최종 코드로 두 번**(`just verify-print --out <스크래치>/…`, 잠든 구간 밖): 둘 다 종료 코드 0·「인쇄 숫자: 556 / 556 묶음 일치(칸 4019개)」·「측정 검증: 1238 / 1238 항목 일치, 실행 실패 0건」, 672·673초, 기다린 갈래 빠짐 0, 묶음 목록이 서로 같다. 첫 번은 `cd21e8ce`, 둘째는 `5261a585`로 시작했다(두 커밋의 차이는 `--pair` 길뿐이다).
- **앞 코드로 방해 없는 여섯 번**: 여섯 번 모두 종료 코드 0·「인쇄 숫자: 556 / 556 묶음 일치(칸 3819개)」·「측정 검증: 1238 / 1238 항목 일치, 실행 실패 0건」. 시험 25개 · 화면 68개(run 하나의 화면 44 + 비교 화면 24) · 열지 못한 화면 0 · 기다린 갈래 빠짐 0. 길이는 672(첫 번, `date`의 차)·671·671·671·672·671초(빌드 포함). run 하나의 화면은 44개·396묶음·1,970칸으로 조각 A2와 같다.
- **잠든 구간을 걸친 두 번**(`pmset -g log`): 18:15:14 Sleep – 18:22:15 Wake를 걸친 실행은 556 / 556·1238 / 1238·1,090초. 19:16:35 Sleep – 19:25:20 Wake를 걸친 실행은 인쇄 판정 556 / 556·1,195초이고 측정 검증이 「1229 / 1238」이었다 — `setup` 2줄(run 전체·스텝 m의 「본문까지 p99」 22,191µs / 정답 서버 16,197µs)과 `spread` 7줄(p99 여섯 줄·「초별 p95: 한계를 넘은 초」 2). 잠든 것이 원인인지는 확인하지 않았다 — 시각이 겹친다는 것까지다.
- **앞 코드의 여덟 실행은 묶음이 같다**: `print-raw.json`의 (시험, 화면, 여는 꼴, 묶음 이름, 맞댄 칸 수, 판정) 목록이 여덟 번 모두 같다(스크래치 node로 목록을 통째로 견줌).
- **비교 화면의 묶음과 칸**(최종 코드 — 화면 수 × 묶음, 칸의 합):

  | 묶음 | 표준판 묶음 / 칸 | 요약판 묶음 / 칸 |
  |---|---|---|
  | 머리 | 16 / 64 | 8 / 32 |
  | 종합 상자 | 16 / 96 | 8 / 48 |
  | 요약 문장 | 16 / 54 | 8 / 27 |
  | 핵심 지표 표 | 16 / 672 | 8 / 256 |
  | 단계별 95% 응답 시간 표 | 16 / 188 | – |
  | 단계별 평균 응답 시간 표 | 16 / 188 | – |
  | 단계별 오류 표 | 16 / 228 | – |
  | 속도 구간 비교 표 | 16 / 196 | – |

  합 160묶음 · 2,049칸(앞 코드는 1,849칸 — 종합 상자 화면마다 1칸·핵심 지표 표 줄마다 1칸이 늘었다). 시험별: `cmp_change` 화면 9 · 783칸, `cmp_steps` 3 · 307칸, `cmp_setup` 9 · 720칸, `cmp_over60` 3 · 239칸.
- **기다린 갈래**(안 나오면 불일치, 열 번 모두 나옴): `cmp_change` — 나빠짐 줄·좋아짐 줄·값 없음 줄·코드 문장·오류 표 코드 칸·덤벨 백분율·쌍을 주지 않은 화면·기준 run을 준 화면·거꾸로 준 쌍 / `cmp_steps` — 한쪽에만 있는 단계(두 덧말)·참고용 상자·거꾸로 준 쌍 / `cmp_setup` — 준비 실패 문장 / `cmp_over60` — 변화율 계산 불가·평균 「이상」.
- **나오지 않은 갈래**: 열 번 모두 안 나온 비교 갈래 여섯 — 줄인 요약판 · 이어진 표 · 덤벨 정확한 ms · 그 밖의 코드 칸 · 오류 표 자릿수 늘림 · 경계가 다른 속도 구간 표(앞 조각의 17개는 그대로 — 합 23개). 실행에 따라 나오기도 하는 둘: 「차이 작음」(열 번 가운데 세 번 안 나옴)·「자릿수 늘린 값」(아홉 번 안 나옴) — 그 실행의 측정값이 경계 가까이에 놓였는지에 달렸다. 이 갈래의 글자는 이 판으로 확인되지 않았다(단위 시험만).
- **되돌려 확인 넷**(①–③은 앞 코드로, ④는 최종 코드로 다시; `ui/src`를 스크래치 스크립트로 한 줄 바꿔 `just verify-print --only cmp_change`, 끝나고 복사본으로 원복 — `git status --porcelain ui/src` 빈 출력):
  - ① `ui/src/print/compare/change.ts`의 변화율 `Math.round`를 `Math.floor`로 → 종료 코드 1·「48 / 60 묶음 일치」, 「핵심 지표 표」 9화면·「요약 문장」 3화면 불일치(예: 「99% 응답 시간 변화」 찍힌 글자 「▲ 83% 증가」 · 기대 「▲ 84% 증가」).
  - ② `ui/src/print/compare/pair.ts`의 `orderByMeasured`가 순서를 뒤집게 → 종료 코드 1·「10 / 63 묶음 일치」, 여덟 묶음 모두에서 불일치(「머리」 9화면: 찍힌 글자 「이전 #59BGNS」 · 기대 「이전 #YD2VHK」), 화면 꼴 갈래 셋이 「기다린 갈래」 불일치.
  - ③ `ui/src/print/compare/buildCompareDoc.ts`에서 오류 표 블록을 뺌 → 종료 코드 1·「54 / 61 묶음 일치」, 「단계별 오류 표」 6화면이 「절이 없음 / 표가 있음」, 「오류 표 코드 칸」이 기다린 갈래 불일치.
  - ④ 워크트리의 릴리즈 컨트롤러를 따로 띄우고(`127.0.0.1:8199`) `fixed`·`mixed` 시험으로 만든 다른 시나리오의 run 둘을 `--controller … --pair <a>,<b>`(최종 코드 `5261a585`) → 종료 코드 1·「인쇄 숫자: 0 / 2 묶음 일치(칸 0개)」, 두 화면을 열었고 둘 다 「열리지 않음」, 60초(화면마다 30초를 다 기다린다 — 안내 글에는 일찍 끝낼 표시가 없다). 앞 코드에서도 같은 판정이었다.
  - 같은 컨트롤러에서 `cmp_steps`로 만든 같은 시나리오의 run 둘을 **늦게 잰 것부터** 적어 `--pair` → 종료 코드 0·「인쇄 숫자: 12 / 12 묶음 일치(칸 176개)」(표준판 8묶음 + 요약판 4묶음) — 이전·이후가 잰 순서로 정해졌다.
- **끊기 둘**(`--only cmp_change`를 돌리는 검사기에 SIGINT, 6초째·16초째 — 둘 다 run을 만드는 중): 종료 코드 130, 신호에서 끝까지 0초·1초(`date +%s`의 차), 끝난 뒤 컨트롤러·검증 도구·부하기 0, 임시 폴더 0. 비교 화면을 읽는 중의 끊기는 따로 보지 않았다(그 시험은 20초 안에 끝나 화면 단계가 짧다 — 브라우저 내리기는 run 하나의 화면과 같은 코드다).
- **보고서 모양**(Playwright로 잼 — `scrollWidth > clientWidth`인 요소 수): 최종 코드 둘째 실행의 `print-report.html`(요소 3,592개), 되돌려 확인 ②의 불일치 보고서(2,183개)·④의 보고서(43개), 가장 넓은 표본(화면 덩어리 9 × 묶음 8 × 덧말 25줄·80자 — 20줄·64자로 잘림, 7,195개) 넷 모두 인쇄 규칙을 입힌 폭 718px에서 문서 폭 718px·넘친 요소 0개, 폭 1,280px에서 문서 폭 1,280px·넘친 요소 0개.
- **단위 시험**: 514개가 통과(`just verify-print-test`, 커밋 `5261a585`). 검증 도구 쪽은 커밋 게이트의 cargo 시험(`handicap-verify` 956개, 커밋 `539f73c9`).
- **전체 판은 그대로다**(`just verify-measurement --out <스크래치>/b1-vm`, 잠든 구간 밖, 앞 코드 — 그 뒤 커밋은 `scripts/verify-print`만 바꿨다): 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」·620초.

### 비교 인쇄(조각 B2)

인쇄 판 끝에 합격 기준을 건 비교 시험 `cmp_crit`가 붙는다(전체 판·짧은 판에는 없다). 같은 시나리오(스텝 `a`·`b`)·같은 `profile`·같은 합격 기준으로 run 둘을 만들고 응답만 다르다: run 1은 `a` 10ms → `b` 80ms(10건 중 1건 500), run 2는 `a` 10ms → `b` 20ms. 기준은 95% 응답 시간 50ms · 평균 응답 시간 30ms · 오류율 1% 셋이고 스텝 기준은 걸지 않는다(걸면 덤벨의 기준 선과 넘나듦 글자가 사라진다). VU 5 · 5초. run 1은 셋 다 못 지키고 run 2는 셋 다 지킨다. 비교 시험이라 허용 폭은 쓰지 않는다.

**새로 맞대는 것 넷**(두 run의 리포트 JSON과 리포트에 실린 `profile`에서 따로 계산한다 — `scripts/verify-print/src/compare.mjs`의 `verdictKind`·`sameCriteria`·`verdictSignal`·`sharedLimit`):

- **머리의 판정 낱말**: 리포트에 판정이 있고 못 지킨 줄이 하나라도 있으면 「✕ 부적합」, 없으면 「● 적합」, 판정이 없으면 「기준 미설정」. 줄의 `passed`가 참이 아니면 못 지킨 줄로 센다.
- **종합 상자의 판정 줄과 결론의 한 표**: 두 run의 기준이 같고 판정이 부적합 → 적합이면 「판정 ✕ → ●」, 반대면 「판정 ● → ✕」가 있어야 하고, 그 밖에는 없어야 한다. 간단하지 않은 쌍에서도 이 줄은 맞댄다. 결론은 그 한 표를 좋아짐(또는 나빠짐) 쪽에 더해 정하고, 개수 네 글자에는 더하지 않는다. 요약 문장 2·3번 줄이 있어야 하는지도 같은 결론으로 정한다.
- **요약 1번 줄**: 두 낱말이 같으면 「판정은 두 측정 모두 W입니다.」, 둘 다 적합·부적합 가운데 하나이고 다르면 「판정이 B → A(으)로 바뀌었습니다.」, 그 밖은 「판정은 이전 B, 이후 A입니다.」. 이후가 적합이면 「기준 N개를 모두 지켰습니다.」가 붙고 N은 이후 리포트의 판정 줄 수다. 요약판에서도 글자까지 맞댄다.
- **덤벨 표의 기준 넘나듦 글자**(줄마다 1칸): 그 지표의 상한(`max_p95_ms`·`max_mean_ms`)이 두 run에서 같은 수이고 두 run 어디에도 그 지표의 스텝 기준이 없을 때, 이전 > 상한 · 이후 ≤ 상한이면 「기준 안으로」(이후가 60초 칸이면 없음), 이전 ≤ 상한 · 이후 > 상한이면 「기준 초과」(이전이 60초 칸이면 없음), 그 밖과 한쪽 값이 없는 줄은 글자가 없어야 한다. 넘나드는데 화면에 글자가 없으면 불일치다.

**보지 않는 것**: 덤벨 범례의 글자(「기준 50ms」 포함)와 기준 선의 자리 · 눈금 끝(검사기는 「상한 ≤ 눈금 끝」을 따로 계산하지 않는다) · 스텝 기준을 건 비교 · 판정이 「평가 불가」·「판정 안 함」인 run이 낀 비교(범위 밖 — 화면을 열지 않는다).

**화면과 식이 다른 곳**(거짓 일치 쪽으로는 틀리지 않는다 — 검사기가 기대하는 줄을 화면이 안 그리거나 그 반대라 불일치로 드러난다. 인쇄 판의 시험은 같은 설정을 두 번 쓰므로 생기지 않는다): 검사기는 「기준이 같다」를 설정 JSON의 값으로 견주고(열쇠 순서만 무시) 화면은 펼친 기준 표(`지표|대상|방향` → 값)를 견준다. 그래서 스텝 기준·임의 백분위 기준의 순서만 다른 두 run, 값이 `null`인 칸과 없는 칸, `step_criteria: []`와 없는 칸, 같은 `지표|대상|방향`이 두 번 든 기준, 화면이 모르는 백분위 기준이 든 설정, 화면이 `profile`을 읽지 못한 run은 두 쪽의 판단이 갈린다. 눈금 계산의 반올림 여유(1e-9, 초 단위 눈금의 `Math.round`)로 눈금 끝이 가장 큰 값보다 조금 작을 때 상한이 그 틈에 놓이면 넘나듦 글자에서 거짓 불일치가 난다(µs 정수에서 온 값과 정수 ms 상한에서는 생기지 않는다).

#### 실측(조각 B2, 2026-12-10, macOS, 릴리즈 빌드)

「앞 코드」는 커밋 `3476a31d`, 「최종 코드」는 최종 리뷰 뒤 고친 `14396ca6`이다. 고친 것은 `verdictKind`의 한 줄(`passed`가 참이 아니면 못 지킨 줄)과 테스트 셋이고, 실제 리포트의 `passed`는 늘 참·거짓이라 화면 맞대기의 결과는 같다.

- **`cmp_crit`의 판정이 갈린 거리**(워크트리의 릴리즈 컨트롤러를 따로 띄워 `handicap-verify --controller … --suite print --only cmp_crit`, 리포트의 `verdict.criteria`): run 1(530건 · 오류 27) 95% 82.623ms · 평균 45.26ms · 오류율 0.0509 — 셋 다 못 지킴. run 2(1,480건 · 오류 0) 95% 22.399ms · 평균 16.936ms · 오류율 0 — 셋 다 지킴. 측정 검증 30 / 30. 같은 컨트롤러에 `--pair <a>,<b>` → 종료 코드 0·「인쇄 숫자: 12 / 12 묶음 일치(칸 164개)」.
- **새 시험만**(`just verify-print --only cmp_crit`, 앞 코드): 종료 코드 0·「인쇄 숫자: 20 / 20 묶음 일치(칸 283개)」·「측정 검증: 30 / 30 항목 일치」. 화면 3(쌍 × 두 판 + 거꾸로 준 쌍) · 묶음 20(표준판 2 × 8 + 요약판 4).
- **전체 인쇄 판 여섯 번**(`just verify-print --out <스크래치>/b2-run<n>`, `caffeinate -i`, 잠든 구간 없음): 여섯 번 모두 종료 코드 0·「인쇄 숫자: 576 / 576 묶음 일치(칸 4354개)」. 시험 26개 · 화면 71개(run 하나의 화면 44 + 비교 화면 27) · 기다린 갈래 빠짐 0. `print-raw.json`의 (시험, 판, 묶음 이름, 맞댄 칸 수, 불일치 수) 목록이 여섯 번 모두 같다(스크래치 Python으로 목록의 해시를 견줌). run 하나의 화면은 44개·396묶음·1,970칸으로 그대로다. 첫 번·둘째 번은 앞 코드로, 셋째 번부터는 최종 코드로 시작했다. 둘째 번부터의 길이는 684·683·684·685·685초(빌드 포함, `date`의 차).
  - 측정 검증은 첫 번이 「1266 / 1268」, 나머지 다섯 번이 「1268 / 1268」이다. 첫 번에 어긋난 두 줄은 `steps`의 run 전체 「본문까지 p99」(45,439µs / 정답 서버 43,502µs, 위 경계 +1,843.502µs)와 스텝 b 「본문까지 p95」(25,103µs / 22,864µs, 위 경계 +1,622.864µs)이고, 그 시험에는 「PC가 바빴다」 표시와 멈춤 6번(가장 긴 20.477ms)이 붙었다. 그때 이 PC에서 다른 일을 하고 있었다. 원인은 확인하지 않았다.
- **비교 화면의 묶음과 칸**(화면 수 × 묶음, 칸의 합):

  | 묶음 | 표준판 묶음 / 칸 | 요약판 묶음 / 칸 |
  |---|---|---|
  | 머리 | 18 / 72 | 9 / 36 |
  | 종합 상자 | 18 / 108 | 9 / 54 |
  | 요약 문장 | 18 / 60 | 9 / 30 |
  | 핵심 지표 표 | 18 / 756 | 9 / 288 |
  | 단계별 95% 응답 시간 표 | 18 / 246 | – |
  | 단계별 평균 응답 시간 표 | 18 / 246 | – |
  | 단계별 오류 표 | 18 / 264 | – |
  | 속도 구간 비교 표 | 18 / 224 | – |

  합 180묶음 · 2,384칸. 시험별: `cmp_change` 화면 9 · 807칸, `cmp_steps` 3 · 319칸, `cmp_setup` 9 · 732칸, `cmp_over60` 3 · 243칸, `cmp_crit` 3 · 283칸. 앞 네 시험의 칸이 조각 B1(2,049칸)보다 52칸 는 것은 덤벨 줄마다 「기준 넘나듦」 1칸이 늘어서다.
- **기다린 갈래**(`cmp_crit`, 안 나오면 불일치 — 여섯 번과 `--only` 실행 모두 나옴): 머리 적합 · 머리 부적합 · 판정이 바뀐 상자 · 문장 「판정이 바뀜」 · 문장 「기준 모두 지킴」 · 기준 안으로 · 거꾸로 준 쌍.
- **나오지 않은 갈래**: 새 갈래 가운데 「비교 문장: 판정 낱말 나란히」·「비교: 기준 초과」 둘은 여섯 번 모두 나오지 않았다(단위 시험만). 그 밖은 조각 B1과 같다 — 여섯 번 모두 26개(다섯째 번만 「차이 작음」이 더해져 27개).
- **이 판으로 확인하지 못한 것**: `cmp_crit`는 주요 지표가 모두 좋아지는 쌍이라 결론이 판정의 한 표 없이도 「▼ 개선」이다 — 화면이 그 한 표를 빼먹어도 이 판은 일치로 끝난다(단위 시험만 그 한 표를 가른다: `verdict_only_improved`·`verdict_bad_with_better_metrics_is_mixed`·`verdict_good_with_worse_metrics_is_mixed`). 「판정 ● → ✕」·한쪽만 기준이 있는 쌍·기준이 다른 쌍·상한에 꼭 놓인 값·60초 칸이 낀 넘나듦도 단위 시험만이다.
- **되돌려 확인 다섯**(앞 코드, `ui/src`를 스크래치 스크립트로 한 줄 바꿔 `just verify-print --only cmp_crit`, 끝나고 복사본으로 원복 — `git status --porcelain` 빈 출력; 다섯 번 모두 UI 빌드는 통과·측정 검증 30 / 30):
  - ① `HeadlineBox.tsx`의 `{headline.verdictChange && (`를 `{headline.verdictChange && headline.reference && (`로 → 종료 코드 1·「17 / 21 묶음 일치」, 「종합 상자」 3화면(「종합 상자 판정 줄」 찍힌 글자 「(없음)」 · 기대 「판정 ✕ → ●」).
  - ② `headline.ts`의 `L.allMet(a.after.box.evaluated)`를 `… + 1`로 → 종료 코드 1·「17 / 22」, 「요약 문장」 3화면(찍힌 글자 「… 기준 4개를 모두 지켰습니다.」 · 기대 「… 기준 3개를 모두 지켰습니다.」).
  - ③ `dumbbell.ts`의 `crossText = cutA ? null : t.crossIn`을 `t.crossOver`로 → 종료 코드 1·「16 / 21」, 덤벨 표 둘 × 표준판 2화면(「b 기준 넘나듦」 찍힌 글자 「기준 초과」 · 기대 「기준 안으로」).
  - ④ `buildCompareDoc.ts`의 `verdictText: verdictWord(run.box)`를 `verdictWord({ kind: "noCriteria" })`로 → 종료 코드 1·「17 / 23」, 「머리」 3화면(「이전 상자 판정」 찍힌 글자 「기준 미설정」 · 기대 「✕ 부적합」).
  - ⑤ `dumbbell.ts`의 `bMax <= axisMaxMs`를 `bMax < 0`으로(기준 선과 글자가 함께 사라진다) → 종료 코드 1·「16 / 21」, 덤벨 표 둘 × 2화면(「b 기준 넘나듦」 찍힌 글자 「(없음)」 · 기대 「기준 안으로」).
  - 묶음 수가 20보다 큰 것은 밟히지 않은 기다린 갈래가 하나씩 불일치 묶음으로 더해져서다. 원복 뒤의 일치는 그 뒤에 돈 전체 인쇄 판 다섯 번(576 / 576)으로 본다.
- **끝난 뒤**: `pgrep -f 'target/release/controller'` 0개, 임시 폴더(`$TMPDIR/verify-print-*`) 0개. 단위 시험(`spawn.test.mjs`)이 `$TMPDIR/vp-verify-*` 폴더를 돌 때마다 하나씩 남기는 것은 그대로다(이 조각이 만든 것이 아니다).
- **보고서 모양**(Playwright로 잼 — `scrollWidth > clientWidth`인 요소 수): 전체 인쇄 판 첫 번의 `print-report.html`(요소 3,734개), 되돌려 확인 ③의 불일치 보고서(246개), `--only cmp_crit`의 보고서(181개) 셋 모두 인쇄 규칙을 입힌 폭 718px에서 문서 폭 718px·넘친 요소 0개, 폭 1,280px에서 문서 폭 1,280px·넘친 요소 0개.
- **단위 시험**: 560개가 통과(`just verify-print-test`, 커밋 `14396ca6`). 검증 도구 쪽은 커밋 게이트의 cargo 시험(`handicap-verify` 957개, 커밋 `7d356ea9`).
- **전체 판은 줄 수가 그대로다**(`just verify-measurement --out <스크래치>/…`, 최종 코드, 두 번): 첫 번은 종료 코드 1·「1193 / 1194 항목 일치, 실행 실패 0건」 — 어긋난 한 줄은 `parallel`의 스텝 p3 「본문까지 p99」(9,983µs / 정답 서버 8,184µs, 위 경계 +1,608.184µs)이고 그 시험에 「PC가 바빴다」 표시가 붙었다(멈춤 0번, 가장 긴 깨어남 지연 4,124µs). 원인은 확인하지 않았다. 둘째 번은 종료 코드 0·「1194 / 1194 항목 일치, 실행 실패 0건」. 둘 다 `raw.json`의 `elapsed_secs` 619. 이 조각은 전체 판의 시험과 검증 도구의 맞대는 코드를 바꾸지 않았다(`cmp_crit`는 인쇄 판에만 있다).

## 9. 다른 도구와 견주기(verify-tools)

`just verify-tools`(= `handicap-verify --suite tools`)는 시험 다섯(`fixed`·`errors`·`slow_body`·`arrival`·`spread`)을 Handicap·k6·JMeter로 차례를 돌려 가며 같은 정답 서버에 걸고, 도구마다 정답과의 차이를 `raw.json`의 `tools`와 터미널에 싣는다. 없는 도구는 「돌리지 않음」으로 빠지고 있는 도구하고만 견준다(둘 다 없으면 「견줄 수 없음」으로 기존 맞대기만 한다). 보고서 HTML에는 요약 상자·정의 표·시험별 표가 들어간다(아래 「보고서 읽는 법」). 설계 `docs/superpowers/specs/2026-12-10-verify-tools-design.md`, 판단·연기 roadmap §B129(k6)·§B130(JMeter).

### 쓰는 법

- k6: PATH에 있으면 쓴다(`brew install k6`). 다른 실행 파일은 `--k6-bin <경로>`.
- JMeter: Apache JMeter를 내려받아 풀고 `just verify-tools --jmeter-bin <apache-jmeter 폴더>/bin/jmeter`. PATH에 `jmeter`가 있으면 인자 없이도 쓴다. Java가 있어야 한다(실측은 OpenJDK 17.0.17 · JMeter 5.6.3).
- 준 경로의 도구가 판 번호를 내지 못하면 run을 만들기 전에 사용법 오류(종료 코드 2)로 끝난다. 판 번호를 묻다가 띄운 프로세스가 끝나지 않으면 종료 코드 1로 끝난다(PATH에서 찾은 도구도 같다).
- 도는 차례는 시험 자리마다 돈다: 자리 0·3 = Handicap · k6 · JMeter, 1·4 = k6 · JMeter · Handicap, 2 = JMeter · Handicap · k6. 없는 도구는 차례에서 빠질 뿐이다.

### 보고서 읽는 법(verify-tools C)

도구 견주기 판의 `report.html`에만 들어가는 절 셋이다(전체·짧은·인쇄 판의 보고서는 한 글자도 다르지 않다). 순서는 판정 상자 바로 뒤에 **도구 견주기 요약**, 「시험별 상세」 뒤·「측정 정의」 앞에 **도구별 응답 시간의 정의**와 **도구 견주기 — 시험별**이다.

- **요약 상자**: 도구마다 상태(버전 또는 「돌리지 않음」과 사유)·돌린 시험 수·실행 실패 수를 한 표로 보이고, 그 아래 상자에 「N / M줄」을 적는다 — 견준 M줄 가운데 Handicap의 차이가 가장 큰 줄이 N줄이라는 뜻이다. **「가장 큼」은 볼 곳을 가리킬 뿐 판정이 아니다** — Handicap의 일치·불일치를 바꾸지 않고, 「Handicap이 덜 정확하다」는 뜻도 아니다. 차이에는 도구마다 다른 정의(아래 정의 표)가 함께 들어 있다. 따진 줄이 판 전체에 하나도 없으면 상자가 「견줄 수 없음」이다. 줄은 돌리기로 한 도구가 모두 끝까지 돈 시험에서만 따지므로, 한 도구가 모든 시험에서 실행 실패하면 다른 도구가 끝까지 돌았어도 그렇게 된다(둘 다 「돌리지 않음」이어도 같다).
- **정의 표**: 도구마다 응답 시간을 어디서 어디까지 재는지(본문까지·헤더까지), 새 연결의 첫 요청이 들어가는지, 값의 자릿수, 백분위 계산, 초당 도착 수 고정 시험의 조건, 맞댄 정답 구간을 한 줄씩 적는다. 숫자를 견주기 전에 이 표의 줄이 같은지부터 본다.
- **시험별 표**: 시험마다 줄(건수·본문까지·헤더까지)을 세로로, 도구(Handicap·k6·JMeter)를 가로로 둔다. 칸의 굵은 수는 **차이 = 도구의 값 − 정답 서버의 값**이고, 그 아래 작은 글씨가 `정답 → 값`이다. **정답은 도구마다 따로다** — 정답 서버가 그 도구가 보낸 요청의 기록에서 계산하므로 도구마다 다른 실행이라 정답 값도 조금씩 다르다(그래서 같은 줄의 세 정답이 서로 다를 수 있다). 시험마다 위에 돈 차례와, 도구별 요청 수·새 연결 요청 수·돌 때의 깨어남 지연이 있다.
- **`—`와 「해당 없음」**: `—`는 그 도구의 값이 없다는 것이다(그 시험에서 돌리지 않았거나 실행 실패). 「해당 없음」은 돌았지만 그 줄이 그 도구에는 뜻이 없다는 것이다(JMeter의 헤더까지 줄 — `Latency`가 응답 머리까지의 시간이 아니다 · 응답 없음이 있는 시험의 k6 응답 시간 칸 · 「모든 요청」 표본을 받지 않는 시험에서 상태 코드 400 이상인 응답이나 응답 없음이 있을 때의 Handicap 응답 시간 칸).
- **표시 칸**: 「가장 큼」이 붙는 줄은 그 줄에서 Handicap의 차이가 다른 도구의 차이보다 큰 줄이다. 응답 시간 줄(µs)에만 정해 둔 여유가 있고, 건수 줄은 여유 없이 더 크면 붙는다. **「견줄 수 없음」**은 Handicap의 칸이 값이 아닐 때, 그 줄에 값이 있는 다른 도구가 하나도 없을 때, 판에서 돌리기로 한 도구 가운데 그 시험에서 실행 실패이거나 돌리지 않은 것이 하나라도 있을 때 붙는다. k6·JMeter의 칸에는 일치·불일치를 붙이지 않는다.
- **`arrival`의 덧말**: JMeter는 이 시험만 조건이 달라(요청마다 새 연결 · 동시에 도는 수의 상한 없음 · 일정이 끝나면 진행 중인 요청을 끊음) 그 시험 표 위에 덧말이 붙는다.
- **「실행 실패」의 두 수**: 앞 요약 줄의 「실행 실패 N건」은 **시험** 수(기존 맞대기)이고, 도구 줄의 「(도구, 시험) 실행 실패 N건」은 **도구와 시험의 짝** 수(Handicap 포함)다. 서로 다른 것을 센다(값이 같을 수도 있다). 요약 표의 도구별 「실행 실패」 칸의 합이 뒤의 N과 같다.

### JMeter의 값은 어디서 오는가

근거는 spec의 실측 표(J1–J19, 스크립트·받아 둔 결과는 `docs/superpowers/specs/2026-12-10-verify-tools-probe/`).

- 결과 파일(JTL, CSV)에서 `elapsed`·`responseCode` 두 칸만 읽는다. 다른 칸(`responseMessage` 등 바깥에서 온 글)은 어디에도 싣지 않는다.
- 요청 수 = JTL의 줄 수. 상태 코드 = `responseCode`가 100–599인 줄. 숫자가 아닌 글(`Non HTTP response code: …`)은 「응답 없음」으로 세고 응답 시간 표본에 넣지 않는다(J12·J13).
- 본문까지 = `elapsed`(정수 ms, 본문을 다 받을 때까지 — J3·J4). 그래서 JMeter의 자릿수는 1ms이고 표시의 여유에 1,000µs가 더해진다.
- 헤더까지 = 「해당 없음」. JMeter의 `Latency`는 응답 머리까지의 시간이 아니다(J5). 헤더까지 줄의 표시는 k6하고만 견준다.
- JTL이 16 MiB나 2,000,000줄을 넘거나 표본이 0건이면 「실행 실패: 결과를 읽지 못함」이다(그 도구만 — 다른 도구와 다음 시험은 돈다).

### `arrival`은 JMeter만 조건이 다르다

초당 도착 수 고정을 JMeter는 `OpenModelThreadGroup`으로 건다(J8). 세 가지가 Handicap·k6와 다르다 — 이 시험의 JMeter 값을 볼 때 함께 읽는다.

- **요청마다 새 연결을 맺는다** — 모든 `elapsed`가 연결 맺는 시간을 품는다(실측: 6,000건에 새 연결 6,000).
- **동시에 도는 수의 상한이 없다**(Handicap·k6는 20).
- **일정이 끝나면 진행 중인 요청을 끊는다**(J12) — 끝에서 1–2건이 「응답 없음」으로 남는다(정답 서버의 기록도 같은 수다).

### 실측 — 세 도구 (2026-12-11, macOS arm64, k6 2.4.0 · JMeter 5.6.3 · OpenJDK 17.0.17, 릴리스 빌드, 커밋 `b9124b6b`)

- 전체 다섯 번(11:44:18Z–12:20:23Z, 한 번에 433초): 기존 맞대기 260 / 260 × 5, 도구 실행 실패 0건 × 5. 잠든 구간 없음(`pmset -g log`).
- 건수 줄: 세 도구 모두 정답과 같았다(요청 수·상태 코드·응답 없음). 표시 없음.
- 「Handicap의 차이가 가장 큼」 표시: 판마다 16·16·17·17·20개. **모두 헤더까지 줄**이다(k6하고만 견주는 줄). 본문까지 줄에는 한 번도 붙지 않았다 — 조각 A에서 붙던 `arrival` 본문까지 줄·최대 줄은 JMeter의 차이가 더 커서 빠졌다.
- 다섯 번 가운데 세 번 넘게 붙은 (시험, 줄): `arrival` 헤더까지 일곱 줄 모두(3–5번), `slow_body` 헤더까지 일곱 줄 모두(3–5번), `spread` 헤더까지 최소·p50·p95(3번), `fixed` 헤더까지 최소(3번).
- 「PC 바쁨」 표시: `fixed`에서 k6 5 / 5 · JMeter 5 / 5, `errors` k6 3 · JMeter 1 · Handicap 1, `slow_body` k6 3 · JMeter 4. `arrival`·`spread`는 0.

다섯 번 평균 [가장 작은 값..가장 큰 값] (차이 = 도구 값 − 정답, µs):

| 시험 · 줄 | Handicap | k6 | JMeter | 표시 |
|---|---|---|---|---|
| `fixed` 본문까지 평균 | +558 [+452..+595] | +929 [+807..+1,060] | +726 [+683..+774] | 0 / 5 |
| `fixed` 본문까지 p99 | +982 [+862..+1,076] | +2,446 [+2,199..+3,008] | +2,128 [+1,723..+2,291] | 0 / 5 |
| `fixed` 본문까지 최대 | +3,637 [+429..+7,551] | +3,854 [+939..+8,046] | +16,625 [+13,146..+18,709] | 0 / 5 |
| `errors` 본문까지 평균 | +364 [+220..+445] | +630 [+556..+701] | +435 [+229..+527] | 0 / 5 |
| `errors` 본문까지 최대 | +5,813 [+1,318..+10,462] | +2,827 [+1,404..+3,772] | +13,313 [+11,421..+14,653] | 0 / 5 |
| `slow_body` 본문까지 평균 | +1,279 [+712..+1,571] | +1,607 [+1,191..+1,916] | +2,415 [+1,263..+3,049] | 0 / 5 |
| `slow_body` 본문까지 p99 | +2,053 [+1,767..+2,398] | +4,793 [+4,044..+5,733] | +14,653 [+8,475..+24,142] | 0 / 5 |
| `slow_body` 헤더까지 평균 | +557 [+283..+665] | +395 [+233..+482] | 해당 없음 | 5 / 5 |
| `arrival` 본문까지 평균 | +220 [+172..+297] | +189 [+161..+202] | +526 [+460..+583] | 0 / 5 |
| `arrival` 본문까지 p50 | +261 [+165..+323] | +173 [+153..+183] | +824 [+820..+831] | 0 / 5 |
| `arrival` 본문까지 최대 | +1,820 [+456..+5,109] | +556 [+242..+1,072] | +16,627 [+15,650..+17,545] | 0 / 5 |
| `arrival` 헤더까지 평균 | +215 [+170..+289] | +145 [+136..+152] | 해당 없음 | 5 / 5 |
| `spread` 본문까지 평균 | +185 [+179..+191] | +194 [+191..+199] | +192 [+182..+199] | 0 / 5 |
| `spread` 본문까지 p50 | +187 [+167..+204] | +189 [+176..+210] | +457 [−343..+691] | 0 / 5 |
| `spread` 헤더까지 평균 | +181 [+175..+186] | +157 [+155..+160] | 해당 없음 | 1 / 5 |

- JMeter의 값은 1ms 단위라 백분위 줄의 차이가 −343..+691처럼 정답의 소수 자리에 따라 흔들린다.
- **k6가 Handicap 뒤에 돌 때**(조각 A에서 못 가른 것 가운데 「k6가 뒤에 돌 때의 차례」): 도구가 셋이 되어 `arrival`은 k6가 Handicap 뒤에 돈다(조각 A에서는 앞). `arrival` 헤더까지 평균의 k6 차이는 뒤에 돌 때 +145 [+136..+152], 앞에 돌 때(조각 A) +139 [+132..+147]이다 — 차례에 따라 커지지 않았다.
- 표시가 붙은 줄의 종류는 조각 A에서 알린 것(헤더까지 줄)뿐이다. 원인은 아래 「원인을 가른 데까지」에 적은 데까지 갈랐고, 그 너머(그 시간이 어디서 쓰이는지)는 가르지 못했다.
- 먼저 본 것(커밋 `99da346b`, 시험 하나씩): `fixed` JMeter 요청 수 27,039 = 정답 27,039(요청 기록 27,039줄 × 200바이트 = 5.4MB < `MAX_BODY`) · `arrival` 6,000 = 6,000, 응답 없음 2 = 2 · `slow_body` 1,010 = 1,010(`force.system.exit`를 준 실행에서도 스레드 묶음의 요청 수가 정답과 같다 — J11).
- 도구가 없을 때: 둘 다 안 보이게(`env PATH=/usr/bin:/bin`) → 종료 코드 0, 「k6 돌리지 않음(PATH에서 찾지 못함), JMeter 돌리지 않음(PATH에서 찾지 못함) · 견줄 수 없음」. JMeter만 → 차례 JMeter · Handicap, 본문까지 줄만 따지고 헤더까지 일곱 줄은 따지지 않음.
- 끊기: `slow_body`에서 JMeter의 Java가 도는 중에 검증 도구에 `SIGINT`·`SIGTERM`을 한 번씩 → 종료 코드 130, 적어 둔 Java pid 없어짐, 임시 폴더에 `handicap-verify-tools-*` 남지 않음, 부른 자리에 `jmeter.log` 없음. 도는 중 Java가 연 소켓은 정답 서버로 가는 TCP뿐이었다(4445 없음).

### 실측 — 조각 A (2026-12-11, macOS arm64, k6 2.4.0, 릴리스 빌드)

- 전체 다섯 번(00:11:36Z–00:35:31Z, 커밋 `cea2c320`): 기존 맞대기 260 / 260 × 5, 실행 실패 0건 × 5. 한 번에 약 287초. 잠든 구간 없음(`pmset -g log`). k6는 `fixed`·`errors`·`slow_body`에서 매번 「PC 바쁨」 표시.
- 건수 줄(요청 수·상태 코드): 두 도구 모두 정답과 같았다. 표시 없음.
- 「Handicap의 차이가 가장 큼」 표시(응답 시간 줄): 판마다 21·25·19·29·25개, 수정 뒤 한 번(`085bf78b`) 23개. 다섯 번 가운데 세 번 넘게 붙은 (시험, 줄)은 25개.

다섯 번 평균(차이 = 도구 값 − 정답, µs):

| 시험 · 줄 | Handicap | k6 | 표시 |
|---|---|---|---|
| `fixed` 본문까지 평균 | +563 | +1,098 | 없음 |
| `arrival` 헤더까지 평균 | +201 | +144 | 5 / 5 |
| `slow_body` 헤더까지 평균 | +564 | +453 | 5 / 5 |
| `spread` 헤더까지 평균 | +191 | +156 | 5 / 5 |
| `errors` 본문까지 최대 | +14,086 | +3,769 | 붙음 |

`arrival` 본문까지 줄은 Handicap이 k6보다 15–48µs 크고(표시 여유 12–13µs) 4–5 / 5.

### 원인을 가른 데까지

**조각 A에서 가른 것**: `arrival`만, 같은 빌드(`eaf766f1`)로 k6 없이 다섯 번 · k6가 먼저 돈 뒤 다섯 번(평균 [가장 작은 값..가장 큰 값], µs):

| 줄 | Handicap 혼자 | Handicap(k6 뒤) | k6(먼저) |
|---|---|---|---|
| 본문까지 평균 | 190 [173..203] | 203 [188..214] | 176 [162..190] |
| 본문까지 p50 | 180 [164..201] | 192 [170..202] | 167 [150..184] |
| 본문까지 p90 | 217 [212..220] | 222 [215..230] | 178 [161..196] |
| 본문까지 최대 | 1,768 [193..7,390] | 2,748 [251..7,700] | 775 [289..1,197] |
| 헤더까지 평균 | 186 [171..199] | 199 [184..210] | 139 [132..147] |
| 헤더까지 p50 | 177 [164..193] | 189 [170..202] | 133 [125..141] |
| 헤더까지 p90 | 210 [204..219] | 219 [215..222] | 141 [129..157] |

- Handicap의 차이는 k6가 앞에 돌았는지와 거의 무관하다(혼자일 때 위 표의 평균은 13µs·p50은 12µs·p90은 본문까지 5µs, 헤더까지 9µs 작고 범위가 겹친다). 혼자 돌아도 k6보다 크다.

**2026-12-11 실측**(손님을 따로 떼어 잼): `docs/superpowers/specs/2026-12-10-verify-tools-probe/hdr-probe/`, 출력 `out-2026-12-11.txt`, 돌리는 법은 그 폴더에서 `CARGO_TARGET_DIR=<절대 경로> cargo run --release -- 3 30`.

- **①(헤더까지 줄의 차이)** `arrival` 조건, 손님의 값 − 정답의 평균(µs, 세 번):

  | 잰 구간 | 첫 번 | 둘째 번 | 셋째 번 |
  |---|---|---|---|
  | 맨 소켓, 다 보낸 뒤 → 첫 바이트 | +115 | +109 | +111 |
  | 맨 소켓, 보내기 전 → 첫 바이트 | +133 | +125 | +127 |
  | reqwest만, 보내기 전 → 응답 머리 | +172 | +177 | +177 |

  같은 날 도구 견주기 판 한 번의 `arrival` 헤더까지 평균은 k6 +117 · Handicap +164다(목업 `docs/superpowers/mockups/2026-12-10-verify-tools-report.html`의 `arrival` 표 「응답 시간 — 응답 머리까지 · 평균」 줄: 11.262ms → 11.379ms, 11.235ms → 11.399ms. 위 출력 파일이 아니라 거기서 온 수다).
- **②** 헤더까지 줄의 차이는 Handicap 엔진 없이 reqwest만으로도 같은 크기로 나온다. 이 실측에서 reqwest만 쓴 손님(보내기 전 → 응답 머리)의 값 − 정답 평균은 맨 소켓(보내기 전 → 첫 바이트)보다 39 · 52 · 50µs 컸다(172 − 133, 177 − 125, 177 − 127). 두 구간은 끝점이 다르다(첫 바이트 / 응답 머리를 다 읽음). 이 차이가 어디서 쓰이는지는 확인하지 못했다.
- **③** reqwest 닫힌 고리 20 · 20ms에서, 연결의 첫 요청 가운데 가장 큰 값 − 정답 최대 = +354 · −1,115 · −404µs, 나머지 요청 가운데 가장 큰 값 − 정답 최대 = +2,586 · +1,426 · +2,859µs. 최대는 세 번 모두 첫 요청이 아닌 요청에서 나왔다 — 「새 연결 시간 때문」이라는 가설은 이 실측에서 맞지 않았다.
- **확인하지 못한 것**: 정답 서버와 손님이 한 프로세스였다 · k6 자신을 쪼갠 것이 아니다(맨 소켓은 같은 구간의 대역이다) · 최대 줄을 Handicap 자신으로 재지 않았다 · reqwest 경로의 시간이 어디서 쓰이는지.
- 허용 폭·표시 여유·시험 조건은 바꾸지 않았다. 사용자 결정(2026-12-11): 원인 가르기는 여기까지 하고 문서에 적는다.

### k6를 띄울 때 지키는 것

- `K6_`로 시작하는 환경 변수를 물려주지 않고, 임시 폴더에 쓴 빈 `config.json`을 `--config`로 준다. 주지 않으면 k6가 홈 폴더의 설정 파일을 읽고 그 `out`을 따른다.
- **k6 판을 올리면 다시 확인한다**(저장소의 테스트는 가짜 k6를 쓴다): 빈 폴더를 `HOME`으로 주고 그 아래 k6 설정 파일(`k6 run --help`의 `-c` 기본값 자리)에 `{"out":["json=<파일>"]}`을 둔 뒤, `k6 run --quiet --no-color --no-usage-report --config config.json script.js`(`config.json`은 `{}`)를 돌려 그 파일이 생기지 않는지 본다. `--config`를 빼면 생겨야 한다(2.4.0에서 그랬다).
- 끊기: k6가 도는 중과 판 번호를 묻는 중의 Ctrl-C·`SIGTERM`은 종료 코드 130이고 k6·컨트롤러·임시 폴더가 남지 않는다(실측).
- 측정이 끝나면 깐 도구를 지운다(spec §9): `brew uninstall k6`.

### JMeter를 띄울 때 지키는 것

- 인자: `-n -t plan.jmx -l result.jtl -j jmeter.log -Jjmeter.save.saveservice.output_format=csv -Jjmeter.save.saveservice.print_field_names=true -Jjmeterengine.nongui.port=0 -Jjmeterengine.force.system.exit=true`. 판 번호는 `--version -j jmeter.log`로 묻는다.
- 작업 폴더는 늘 임시 폴더다 — `-j`를 안 주거나 부른 자리에서 띄우면 JMeter 폴더의 전체 경로가 든 `jmeter.log`가 그 자리에 생긴다(J10).
- `nongui.port=0`: 안 주면 종료 신호를 받는 UDP 포트를 모든 주소(`*:4445`)에 연다(J16).
- `force.system.exit=true`: 안 주면 `OpenModelThreadGroup` 실행이 끝난 뒤 프로세스가 60초쯤 더 남는다(J17).
- 물려주지 않는 환경 변수(이름이 이 글자로 시작하는 것): `JMETER_`·`JVM_ARGS`·`HEAP`·`GC_ALGO`·`VERBOSE_GC`·`JAVA9_OPTS`·`RUN_IN_DOCKER`·`JAVA_TOOL_OPTIONS`·`_JAVA_OPTIONS`·`JDK_JAVA_OPTIONS`. `JAVA_HOME`·`JRE_HOME`·`PATH`는 물려준다(어느 Java를 쓸지는 쓰는 사람이 정한다). JMeter 설치 폴더 안의 `setenv.sh`·`user.properties`는 그대로 읽힌다.
- 끝내기: `bin/jmeter`는 셸이 Java를 자식으로 띄운다(J15). 도구를 자기 프로세스 묶음으로 띄우고, 끝난 뒤·시간을 넘긴 뒤에 `/bin/ps -A -o pgid= -o stat=`로 그 묶음에 산 프로세스가 없는지 본다. 남았으면 `kill -KILL`을 보내고 5초 안에 비지 않으면 「끝내지 못함」으로 뒤를 모두 돌리지 않는다. 묶음을 떠난 프로세스(`setsid`)는 보지 못한다.
- JTL은 읽을 때만 크기를 본다 — 대상이 바로 거절하면 임시 폴더에서 1초에 MB 단위로 자란다(J13).
- JMeter는 홈 폴더에 `~/Library/Preferences/org.apache.jmeter.plist`를 만든다(J19). 측정이 끝나면 푼 폴더·압축 파일과 함께 지운다.
- **JMeter 판을 올리면 다시 확인한다**(저장소의 테스트는 가짜 JMeter를 쓴다): `bin/jmeter`가 읽는 환경 변수(`grep -n '\${[A-Z_]*' <apache-jmeter>/bin/jmeter`)가 위 목록 안인지, JTL 머리글에 `elapsed`·`responseCode`가 있는지, `lsof -nP -a -p <java pid> -i`에 4445가 없는지.
