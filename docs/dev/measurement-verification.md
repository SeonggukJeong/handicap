# 측정 검증: 쓰는 법과 허용 폭의 근거

`handicap-verify`는 Handicap이 낸 숫자를 정답 서버가 직접 기록한 값과 항목마다 맞대어 「일치」·「불일치」·「실행 실패」로 판정하고, 결과 보고서(`report.html`)와 원자료(`raw.json`)를 쓴다. 이 문서는 (1) 무엇을 맞대는지, (2) 어떻게 돌리는지, (3) 허용 폭을 어떤 실측으로 정했는지, (4) 판정하지 않는 칸, (5) 허용 폭을 넘었을 때 할 일, (6) 릴리즈 때 할 일을 적는다. 설계는 `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`가 정본이고, 이 문서는 그 R19·R20·R27에 해당한다.

## 1. 무엇을 맞대는가

- 정답 서버(`127.0.0.1`에만 붙는 작은 HTTP 서버)가 요청마다 받은 시각, 응답 머리를 내보낸 시각, 본문을 다 보낸 시각을 기록한다. 부하기와 컨트롤러는 이 기록을 보지 않는다.
- Handicap은 같은 시험을 평소처럼 run으로 돌리고 리포트를 만든다. 검증 도구는 리포트의 요청 수·상태 코드 분포·오류 수·응답 시간 통계·본문 구간 시간·처리량을 정답 서버 기록에서 계산한 값과 맞댄다.
- 건수 항목(요청 수, 상태 코드별 수, 오류 수, 응답 시간 표본 수 등)은 허용 폭이 0이다. 하나라도 어긋나면 「불일치」다.
- 응답 시간은 「요청을 보낸 뒤 응답 머리를 받을 때까지」를 잰다(본문을 받는 시간은 제외). 차이는 **Handicap 값 − 정답 값**이다. 정답 서버는 연결을 맺는 시간을 볼 수 없으므로 Handicap 값이 보통 더 크다.
- 시험 묶음은 전체 판(시험 8개, 5번 실측에서 한 번에 216초)과 짧은 판(시험 3개, CI·커밋 게이트용)이다.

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

이 방식은 대상에 시나리오 8개와 run 8개를 만들고 지우지 않는다.

조건과 버전:

- 정답 서버는 `127.0.0.1`에만 붙으므로 대상 Handicap의 부하기(워커)가 같은 PC에서 돌아야 한다. 「실행 실패: 부하기가 정답 서버에 닿지 않음」은 요청이 정답 서버에 하나도 닿지 않았을 때 나온다(`crates/verify/src/compare.rs`의 `compare_case` 첫머리 `log.records.is_empty()`). 부하의 일부만 닿으면(예: 이 PC의 부하기와 다른 PC의 부하기가 한 run을 나눠 맡는 경우) 건수 「불일치」가 나오고, 그 설정에서 건수 「불일치」는 Handicap 결함의 증거가 아니라 이 검사가 다루는 범위 밖의 설정이라는 뜻이다. 풀 run이 여러 부하기로 나뉘는지는 확인 못 함. 그러므로 부하기가 같은 PC에만 있는 Handicap에 붙거나 띄우기 방식을 쓴다.
- 포트 포워딩이나 SSH 터널로 다른 PC의 컨트롤러에 닿아 그 부하기가 다른 곳에서 도는 경우는 주소가 루프백이어도 이 검사의 범위 밖이며, 이때 첫 시험이 「부하기가 정답 서버에 닿지 않음」으로 끝나고 도구는 남은 시험을 돌리지 않는다. 이 멈춤은 첫 시험에만 걸리는 것이 아니다 — 어느 시험이든 그렇게 끝나면 그 뒤 시험은 「앞 시험에서 부하기가 정답 서버에 닿지 않아 돌리지 않음」으로 적힌다. 앞 시험들은 닿았는데 뒤의 한 시험만 닿지 않았다면 설정이 아니라 Handicap 쪽을 의심할 일이고, 묶음을 다시 돌려 같은 시험에서 되풀이되는지 본다(시험 하나만 고르는 옵션은 없다).
- 대상 Handicap이 0.17.0 미만이면 붙기를 거부하고 「Handicap <버전>은 지원하지 않음 (최소 0.17.0)」이라고 적는다(`crates/verify/src/driver.rs`의 `MIN_VERSION`). 버전 글자가 `[0-9A-Za-z.+-]` 1–64자가 아니면 「버전 글자를 읽지 못함」으로 거부한다.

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

짧은 판에서 판정하는 칸은 `fixed`·`errors`의 p50뿐이고, 위 표의 마지막 두 줄이 그 상수다. 아래 한계는 짧은 판에서도 모든 응답 시간 항목에 적용된다.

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

## 4. 판정하지 않는 칸과 이유

- **최대의 위쪽**: 어느 시험이든 최대는 아래쪽만 판정한다. 새 연결 요청의 연결 시간이 최대 자리에 들어가도 정답 쪽이 볼 수 없다(spec R13). 시험마다 5번 중 최대 차이는 위 「상수 도출 표」의 `Max` 줄에 있다.
- **`timeout`·`conn_close`의 위쪽 전부**: 요청 대부분(`conn_close`는 전부)이 새 연결이다. 아래쪽 한계만 판정한다.
- **새 연결이 백분위 자리에 몰릴 때**: 위 규칙(k ÷ n ≥ (1 − q) ÷ 2)이면 그 실행에서 그 칸의 위쪽은 판정하지 않고 보고서에 「위쪽은 판정하지 않음(새 연결 요청 포함)」이라 적는다.
- **짧은 판의 위쪽**: `fixed`·`errors`의 p50을 뺀 모든 응답 시간 칸은 아래쪽만 판정한다.
- **정답 서버가 볼 수 없는 것**: Handicap이 요청을 만들기까지의 시간, 클라이언트 쪽 큐 대기, 본문을 다 받을 때까지의 시간(본문 구간은 `slow_body`에서만 맞댄다)은 이 검사가 보증하지 않는다. 처리량의 분모도 다르다(리포트는 run 시작–종료 시각, 정답 쪽은 첫 요청–마지막 요청을 읽은 시각).

그 밖의 운영체제: 근거 실측이 있는 것은 위의 macOS 한 대뿐이다. Windows·Linux에서는 이 값을 그대로 쓰고 보고서의 「측정 정의」에 그 사실이 적힌다.

## 5. 허용 폭을 넘었을 때

허용 폭을 올려 통과시키지 않는다(spec R20). 건수가 어긋났거나(허용 폭 0), 응답 시간이 한계를 넘었거나, 「실행 실패」가 나온 경우 모두 다음 순서로 한다.

1. 결과 폴더(`report.html`, `raw.json`)를 지우지 말고 보존한다.
2. `--dump-requests`를 붙여 같은 명령으로 다시 돌려 재현되는지 본다. `requests-<시험>.csv`에 요청별 기록이 있다.
3. 재현되면 Handicap의 결함인지, 측정 정의의 차이인지(예: 연결을 맺는 시간, 분모의 정의) 가려서 사람에게 보고한다. 한 번만 넘고 재현되지 않으면 그 사실과 값을 함께 보고한다.
4. 새 실측으로 상수를 바꿀 때는 이 문서의 표와 `tolerance.rs`와 `compare_test.rs`의 `measured_constants_are_pinned` 테스트를 같은 커밋에서 바꾸고, 어느 운영체제에서 몇 번 돌렸는지 적는다.

## 6. 릴리즈 때

1. 릴리즈 대상 커밋에서 전체 판을 돌린다: `just verify-measurement --out /tmp/release-verify`. 종료 코드가 0이 아니면 릴리즈를 멈추고 5절로 간다.
2. 결과 폴더에는 `raw.json`과 (`--dump-requests`를 줬다면) 요청 기록이 함께 있다. **`report.html` 한 파일만** GitHub Release에 붙인다(출력 폴더를 통째로 올리지 않는다). 예: `gh release upload v<버전> /tmp/release-verify/report.html`.
3. 이 일은 자동이 아니다. 릴리즈 절차(`docs/dev/tauri-desktop-build.md`)에서 손으로 한다.
