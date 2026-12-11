# verify-tools — 측정 검증: k6·JMeter와 같은 정답으로 견주기

- 유형: `platform`
- 날짜: 2026-12-10(2026-12-11 고침 — oha를 빼고 JMeter를 넣음)
- 상태: 조각 A(k6) 구현 끝(2026-12-11, 코드 `e7345885`..`19b77a85`, 판단·연기 roadmap §B129 — 응답 시간 줄의 「Handicap의 차이가 가장 큼」 표시는 원인을 다 가르지 못했다) · 조각 B(JMeter) 구현 끝(2026-12-11, 코드 `9f4a1201`..`b9124b6b`, 판단·연기 roadmap §B130 — `ps`를 띄우지 못할 때 판 번호 묻기의 동작은 사용자 결정으로 §3에 고쳐 적음) · 조각 C(보고서 표) 구현 끝(2026-12-11, 코드 `071ac2db`..`d82063e5`, 모양은 목업 안 A · 도구를 열로, 판단·연기 roadmap §B131 — 목업·plan의 글자와 다르게 둔 곳은 사용자 확인 대기)
- 출처: roadmap §A20 순서 ④ 「k6·oha와 나란히 돌리기」. 현황판 「측정값 신뢰 묶음 (A20)」의 추천 다음.
- 사용자 결정:
  - (2026-12-10) 「견준다」는 둘이다 — (가) 숫자의 정확도, (나) 부하를 만드는 힘. 둘 다 하되 나눠서 하고, 이 문서는 (가)다. 만드는 방법은 「`handicap-verify`에 도구 견주기 판을 더한다」. US 넷 승인.
  - (2026-12-10) 도구는 이 맥에 깔아 쓰고 **측정이 끝나면 지운다**(「로컬에 뭐 자꾸 쌓이는 거 싫은데, 하고 측정 끝나면 깔끔하게 지우자」) — §9.
  - (2026-12-11) 설계 승인(US4를 고친 글·조각 나눔 포함). 이어서 **oha를 뺀다**(「oha는 간이 수준인데, 굳이 비교하는 게 맞나」 → 빼기로) · **JMeter는 크게 어렵지 않으면 넣는다**(「jvm은 있어서 JMeter 하는 게 크게 어렵지 않다면 해도 돼」) — 돌려 본 결과 넣는다(§3 「oha를 빼고 JMeter를 넣은 까닭」).
- 엔진·워커·컨트롤러 본체·proto·DB·UI 변화 없음. `crates/verify`, `justfile`, 문서.
- 조각은 셋, plan도 셋이다(§3.0). 조각 A = k6로 돌리기·맞대기·`raw.json`·터미널, 조각 B = JMeter 더하기, 조각 C = 보고서의 표 둘.
- 목업: 보고서에 새 표(도구 견주기 표 · 도구별 정의 표)가 생기므로 **조각 C의 plan을 쓰기 전에 목업을 만든다**(§7).

## 사용자 스토리 (US)

- **US1**: 도입담당이 「왜 이 도구의 숫자를 믿나」는 질문을 받았을 때 보고서 한 장을 내민다 — 성공하면 같은 시험마다 정답 서버가 기록한 값과 그 값에서 Handicap·k6·JMeter가 각각 얼마나 벗어났는지(요청 수, 상태 코드별 수, 응답 시간 통계)를 한 표에서 나란히 본다.
- **US2**: 도입담당이 「도구마다 응답 시간이 왜 다르게 나오나」는 질문을 받았을 때 같은 보고서를 본다 — 성공하면 도구별로 응답 시간이 어디서 어디까지인지, 그 값을 정답의 어느 구간과 맞댔는지, 각 도구의 판 번호가 적힌 표를 본다.
- **US3**: 개발자-도구가 릴리즈 전이나 엔진을 고친 뒤 견주기를 다시 돌린다 — 성공하면 `just verify-tools` 한 번으로 보고서(`report.html`)와 원자료(`raw.json`)가 나온다. k6나 JMeter를 찾지 못하면 그 열에 「돌리지 않음」과 이유가 적히고 나머지는 끝까지 돈다.
- **US4**: 개발자-도구가 견주기 결과를 읽는다 — 성공하면 Handicap의 차이가 다른 도구들의 차이보다 정해 둔 여유 넘게 큰 줄이 보고서와 터미널에 따로 표시되어, 표를 줄마다 훑지 않아도 Handicap의 차이가 가장 큰 곳을 안다. Handicap 열의 「일치·불일치」 판정은 기존 허용 폭 그대로다.

## 1. 지금 상태 (확인한 사실과 그 명령)

명령은 워크트리 루트에서 돌린다.

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 시험 묶음은 `Full`·`Short`·`Print` 셋이고 `suite()`의 `match` 갈래로 만든다. CLI의 `--suite`도 셋이다. `Suite`를 갈래로 나누는 자리는 `cases.rs` 밖에 `report.rs`·`tolerance.rs`·`main.rs`·`server.rs`에 있다. | `grep -n 'pub enum Suite' -A 6 crates/verify/src/cases.rs`, `grep -n 'enum SuiteArg' -A 5 crates/verify/src/main.rs`, `grep -n 'Suite::' crates/verify/src/*.rs` |
| F2 | 정답 서버는 `/t/<id>[/<step>][?query]`의 `<id>`로 시험을 찾는다. `<id>`는 `/`·`?`가 아닌 글자면 무엇이든 받는다(비어 있지만 않으면). 시험마다 동작 함수(`BehaviorFn`)를 `register(case_id, f)`로 등록하고 순번(`seq`)은 등록한 id마다 0부터 센다. | `grep -n 'pub fn parse_target' -A 12 crates/verify/src/server.rs`, `grep -n 'pub fn register' -A 14 crates/verify/src/server.rs`, `grep -n 'next_seq' crates/verify/src/server.rs` |
| F3 | 스텝 하나짜리 시험의 Handicap 시나리오는 `GET http://<정답 서버 주소>/t/<시험 id>` 하나다(쿼리·머리 없음). | `grep -n 'pub fn scenario_yaml' -A 17 crates/verify/src/cases.rs` |
| F4 | 정답 기록 한 줄에는 요청을 다 읽은 때(`t_read`), 응답 머리를 쓰기 직전(`t_head`), 본문 마지막 조각을 쓰기 직전(`t_last`), 상태 코드, 새 연결의 첫 요청인지(`first_on_conn`), 끝난 모양(`ending`)이 있다. | `grep -n 'pub struct Record' -A 22 crates/verify/src/record.rs` |
| F5 | 정답 통계는 표본을 정렬해 최소·평균(반올림)·p50·p90·p95·p99·최대를 낸다. 백분위는 가장 가까운 순번(`ceil(q × n)`번째)이다. | `grep -n 'pub fn nearest_rank' -A 5 crates/verify/src/stats.rs`, `grep -n 'pub fn truth_stats' -A 18 crates/verify/src/stats.rs` |
| F6 | 전체 판의 스텝 하나짜리 시험 가운데 이 문서가 쓰는 다섯의 조건: `fixed` = 20ms 고정 · VU 20 · 30초 / `errors` = 20건 중 1건 500(2ms)·1건 404(2ms)·나머지 200(30ms) · VU 20 · 30초 / `slow_body` = 헤더 10ms, 본문 1MiB를 300ms에 걸쳐 · VU 10 · 30초 / `arrival` = 10ms 고정 · 초당 200회 · 슬롯 20 · 30초 / `spread` = 지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500, 응답은 초 가운데 구간에만(`avoid_edge`) · VU 20 · 20초. 다섯의 시험 시간 합은 140초다. | `grep -n 'fn full_cases' -A 95 crates/verify/src/cases.rs`, `grep -n '^fn fixed\|^fn errors\|^pub fn spread_case\|^fn spread_behavior' -A 20 crates/verify/src/cases.rs` |
| F7 | `arrival`·`slow_body`는 `full_cases` 안의 지역 변수로만 만들어진다(따로 부를 함수가 없다). `fixed`·`errors`는 비공개 함수, `spread_case`는 공개 함수다. | `grep -n 'let mut arrival\|let mut slow_body\|^fn fixed\|^fn errors\|^pub fn spread_case' crates/verify/src/cases.rs` |
| F8 | 기존 맞대기가 쓰는 정답 함수: 요청 수 = 기록 수, 상태 코드별 수 = `truth_codes`(응답한 기록은 코드별, 응답 전에 끊긴 기록은 코드 0), 응답 시간 표본 = `in_sample_record`(응답 머리를 쓴 기록)에서 본문까지는 `capped_last_us`(60초에서 자름)·헤더까지는 `head_us`. 스텝 하나짜리 시험은 요청 수와 상태 코드에 같은 기록 목록을 쓴다. | `grep -n 'fn truth_codes' -A 10 crates/verify/src/compare.rs`, `grep -n 'fn in_sample_record' -A 8 crates/verify/src/compare.rs`, `grep -n 'fn capped_last_us' -A 4 crates/verify/src/compare.rs`, `grep -n 'run_count_items(&all, &all' crates/verify/src/compare.rs` |
| F9 | 응답 시간의 정답: 본문까지 = `t_last − t_read`, 헤더까지 = `t_head − t_read`. 시험은 모두 run 설정 `"latency_basis": "body"`로 돈다. | `sed -n 5,16p docs/dev/measurement-verification.md`, `grep -n 'latency_basis' crates/verify/src/cases.rs` |
| F10 | 시험마다 「깨어남 지연」·「멈춤」을 재고(`WakeProbe`), 돌리지 못한 시험은 `CaseOutcome::Skipped(이유)`로 「돌리지 않음」이 된다. | `grep -n 'pub struct WakeProbe' -A 3 crates/verify/src/wake.rs`, `grep -n 'Skipped' crates/verify/src/compare.rs` |
| F11 | 바깥 프로세스를 띄우는 자리는 컨트롤러를 띄우는 한 곳뿐이다. 임시 폴더는 `create_private_dir`로 만든다. | `grep -n 'Command::new' crates/verify/src/*.rs`, `grep -n 'pub fn create_private_dir' crates/verify/src/driver.rs` |
| F12 | 보고서·`raw.json`에는 호스트 이름·사용자 이름·IP·경로를 넣지 않는다. `echo_text`는 제어 글자만 다듬고 경로는 가리지 않는다. 바깥에서 받는 본문의 상한은 16 MiB(`MAX_BODY`)다. | `grep -n '호스트 이름' crates/verify/CLAUDE.md`, `grep -n 'pub fn echo_text' -A 20 crates/verify/src/driver.rs`, `grep -n 'pub const MAX_BODY' crates/verify/src/driver.rs` |
| F13 | 이 크레이트는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않고 `just verify-measurement-deps`가 지킨다. | `grep -n 'verify-measurement-deps' -A 2 justfile` |
| F14 | 인쇄 판의 시험 목록은 `tests/print_suite_test.rs`가 못박는다. 전체 판·짧은 판의 목록을 못박는 테스트는 `tests/cases_test.rs`에 있다. | `grep -n 'fn print_suite_lists' crates/verify/tests/print_suite_test.rs`, `grep -n 'suite(Suite::Full)\|suite(Suite::Short)' crates/verify/tests/cases_test.rs` |
| F15 | 앞 시험의 run을 멈추지 못했거나(`halted`) 부하기가 정답 서버에 닿지 못했으면(`not_reached`) 뒤 시험은 모두 「돌리지 않음」이 된다. | `grep -n 'halted\|not_reached' crates/verify/src/driver.rs` |
| F16 | 기존 보고서의 「이 결과만으로 판단할 수 없는 것」 문장에 「다른 도구와의 나란한 비교」가 들어 있다. | `grep -n '나란한 비교' crates/verify/src/report.rs` |
| F17 | Handicap의 응답 시간 맞대기는 아래쪽 여유로 `정답 × 0.001 + 1µs`를 쓴다(리포트 값의 자릿수 한계). | `grep -n 't \* 0.001' crates/verify/src/compare.rs` |
| F18 | CI는 `handicap-verify`를 Windows에서 빌드하고 `--help`만 돌린다. | `grep -n 'windows-verify' -A 30 .github/workflows/release.yml` |

### k6 2.4.0 · JMeter 5.6.3에서 실측한 것 (2026-12-10–11, 이 맥)

- k6는 `brew install k6`로 깔았다(딸려 온 패키지 없음).
- JMeter는 깔지 않았다. `https://archive.apache.org/dist/jmeter/binaries/apache-jmeter-5.6.3.tgz`를 내려받아(SHA-256 `f68efc17fe060f698c48a6abe2599a933927486bda2924dbe14c74895318ddde` — Homebrew 꾸러미 정보의 값과 맞댐) 세션 임시 폴더에 풀고, 이 맥에 이미 있는 Java(OpenJDK 17.0.17)로 돌렸다. Homebrew의 `jmeter`는 `openjdk@21`을 딸려 깔기 때문에 쓰지 않는다.
- 작은 로컬 서버(빠른 응답 20ms · 헤더 10ms 뒤 본문 1MiB를 300ms에 16조각 · 늘 500)에 두 도구를 돌려 결과를 받았다. 서버·스크립트·돌리는 명령은 `docs/superpowers/specs/2026-12-10-verify-tools-probe/`에 있다: `sh …/probe.sh <결과 폴더>`(k6), `sh …/probe-jmeter.sh <apache-jmeter 폴더> <결과 폴더>`, `sh …/probe-jmeter-rate.sh <apache-jmeter 폴더> <결과 폴더>`. 받은 결과 파일은 조각 A·B의 plan이 `crates/verify/tests/fixtures/`에 싣는다.

| # | 실측한 것 | 명령·파일 |
|---|---|---|
| T1 | 판 번호 출력: `k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)`. | `k6 version` |
| T2 | k6 `handleSummary(data)`의 `data.metrics.<이름>.values`: 응답 시간 통계의 열쇠는 `summaryTrendStats`에 준 이름 그대로(`min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max`·`count`)이고 단위는 ms다(표본 값은 소수 셋째 자리 = µs까지, 보간한 백분위·평균은 그 아래 자리도 있다). 카운터는 `values.count`. **한 번도 올리지 않은 카운터는 `metrics`에 열쇠가 없다.** | `probe.sh`의 `k6-slow.json`·`k6-err.json` |
| T3 | k6 `http_req_duration`은 헤더 10ms · 본문 300ms 조건에서 328–331ms, `http_req_waiting`은 11.0–11.5ms다 — 앞의 것은 본문까지, 뒤의 것은 응답 머리의 첫 바이트까지다. `http_req_connecting`은 따로 있고 앞의 둘에 들어가지 않는다. | `k6-slow.json` |
| T4 | k6의 백분위는 표본 사이를 보간한 값이다(표본 14개에서 `p(90)` = 330.3548 — 어느 표본 값도 아니다). | `k6-slow.json` |
| T5 | k6 `constant-arrival-rate`(`rate: 50`, `duration: 2s`, `preAllocatedVUs: 4`, `maxVUs: 4`)는 101건을 보냈다. | `k6-rate.json` |
| T6 | k6는 연결을 VU 수만큼만 맺었다(서버가 센 새 연결 수: VU 2 → 2, `maxVUs 4` → 4). | `probe.sh`의 `conns reqs` 줄 |
| T7 | k6 실행 플래그 `--quiet`·`--no-color`·`--no-usage-report`가 있다. `--new-machine-readable-summary`를 주면 `handleSummary` 인자의 모양이 바뀐다 — 주지 않는다. | `k6 run --help` |
| T8 | k6 실행 뒤 홈 폴더에 k6가 만든 설정·캐시 폴더가 없다. | `~/Library/Application Support`·`~/.config`·`~/Library/Caches`·`~`의 `k6` 폴더 유무 |
| T9 | k6는 시간이 끝난 뒤 진행 중인 요청을 기다리고 그 요청을 센다: 응답 3초 · 길이 2초 · VU 2에서 3초 뒤에 끝나고 `http_reqs` 2 · `http_req_duration` 3,002.7ms(서버가 받은 요청 2). 같은 조건의 `constant-arrival-rate`(초당 50 · `maxVUs` 4)는 `http_reqs` 4, `dropped_iterations` 97이다 — VU가 모자라 시작하지 못한 도착을 따로 센다. 이 실측은 기다림이 1초인 경우다(k6의 기다림 한도 `gracefulStop`의 기본값은 문서에서 30초 — 한도를 넘는 경우는 재지 않았다). | `probe-k6-end.sh`의 `k6-end-vus.json`·`k6-end-rate.json` |
| T10 | 응답을 받지 못한 요청(닫힌 포트)을 k6는 `status` 0으로 주고 **그 요청을 `http_req_duration`·`http_req_waiting`에 0ms로 넣는다**(69,362건 모두 0). `handleSummary`가 돌려주는 열쇠가 상대 경로면 결과 파일은 k6를 띄운 작업 폴더에 생긴다. 결과 JSON에는 경로·호스트 이름이 없다(`options`·`state`·`metrics`·`root_group`). 받은 파일은 실측 폴더의 `out/`에 두었다. | `probe-k6-fixtures.sh`의 `k6-closed.json`·`rel/summary.json` |
| J1 | `jmeter --version`은 경고 줄·글자 그림 뒤에 `5.6.3`을 찍고 그 뒤에 `Copyright (c) 1999-2024 …`를 찍는다. `N.N.N` 꼴의 첫 무리는 `5.6.3`이다. | `probe-jmeter.sh`의 `jmeter-version.txt` |
| J2 | 화면 없이 돌리기: `jmeter -n -t <계획.jmx> -l <결과.jtl> -j <로그> -J이름=값 …`. 종료 코드 0. 계획 파일이 틀리면 종료 코드 1이고 표준 출력에 계획 파일의 전체 경로가 든 오류 글이 찍힌다. 돌 때 표준 출력에도 계획 파일의 전체 경로가 찍힌다. | `probe-jmeter.sh`, 처음 틀린 계획으로 돌린 출력 |
| J3 | 결과 파일(JTL, `-Jjmeter.save.saveservice.output_format=csv -Jjmeter.save.saveservice.print_field_names=true`)은 요청마다 한 줄이고 머리글은 `timeStamp,elapsed,label,responseCode,responseMessage,threadName,dataType,success,failureMessage,bytes,sentBytes,grpThreads,allThreads,URL,Latency,IdleTime,Connect`다. `elapsed`·`Latency`·`Connect`는 **정수 ms**다(1ms 미만 응답은 0). | `jm-slow.jtl`·`jm-err.jtl` |
| J4 | `elapsed`는 본문을 다 받을 때까지이고 새 연결의 첫 요청은 연결 맺는 시간을 품는다: 헤더 10ms · 본문 300ms 조건에서 첫 요청 341(`Connect` 7), 그 뒤 330. | `jm-slow.jtl` |
| J5 | `Latency`는 응답 머리까지의 시간이 아니다: 헤더 10ms · 본문 300ms 조건에서 32(같은 서버에서 k6의 `http_req_waiting`은 11). 본문이 없는 응답에서는 `elapsed`와 같다(21). | `jm-slow.jtl`·`jm-fast.jtl` |
| J6 | 스레드 묶음(`ThreadGroup`, 스레드 2 · 2초 · 연결 재사용)은 연결을 스레드 수만큼만 맺었다(새 연결 2). 스레드 수 칸은 `stringProp`이어야 `${__P(…)}`를 받는다. | `probe-jmeter.sh`의 `conns reqs` 줄, `plan.jmx` |
| J7 | 500 응답은 `responseCode` = `500`, `success` = `false`로 적힌다. | `jm-err.jtl` |
| J8 | 초당 도착 수 고정은 `OpenModelThreadGroup`의 일정 글자로 건다: `rate(50/sec) random_arrivals(2 sec)`와 `rate(50/sec) even_arrivals(2 sec)` 모두 종료 코드 0에 100건을 보냈다. **도착마다 새 스레드가 새 연결을 맺는다**(100건에 새 연결 100) — 모든 요청의 `elapsed`가 연결 맺는 시간을 품는다. 동시에 도는 수의 상한이 없다. | `probe-jmeter-rate.sh`, `plan-rate.jmx` |
| J10 | `-j`를 주지 않은 JMeter(`--version` 포함)는 **그때의 작업 폴더에 `jmeter.log`를 만든다**(로그에 JMeter 폴더의 전체 경로가 들어 있다). 실측 때 워크트리 루트에 생겨 지웠다. → 검증 도구는 JMeter를 띄울 때마다(판 번호를 물을 때도) 작업 폴더를 임시 폴더로 두고 `-j`로 로그 자리를 준다(R4·R7). | 워크트리 루트에 생긴 `jmeter.log`의 첫 줄들 |
| J9 | JMeter는 돌 때 종료 신호를 받는 포트(4445부터)를 연다. | `jm-fast.out`의 `Waiting for possible Shutdown/…message on port 4445` |
| J11 | 스레드 묶음은 시간이 끝난 뒤 진행 중인 요청을 기다리고 그 요청을 JTL에 적는다: 응답 3초 · 길이 2초 · 스레드 2 → 5초 뒤에 끝나고 JTL 2줄(`elapsed` 3020 · `responseCode` 200). | `probe-jmeter-end.sh`의 `jm-end-vus.jtl` |
| J12 | `OpenModelThreadGroup`은 일정이 끝나면 **진행 중인 요청을 끊는다**: 응답 3초 · 초당 5 · 2초 → 10줄 모두 `responseCode` = `Non HTTP response code: java.net.SocketException`, `success` = `false`, `elapsed`는 끊길 때까지의 시간(206–1947). 응답 20ms · 초당 50 · 2초에서도 100줄 가운데 1줄이 그렇게 끊겼다(`random_arrivals` 실행). | `jm-end-rate.jtl`·`jm-rate-random.jtl` |
| J13 | 응답을 받지 못한 요청은 `responseCode` 칸에 숫자가 아닌 글이 온다: 닫힌 포트 → `Non HTTP response code: org.apache.http.conn.HttpHostConnectException`(`elapsed` 0–6), 응답 전에 끊는 서버 → `Non HTTP response code: org.apache.http.NoHttpResponseException`. 다시 보내지 않는다(서버가 받은 요청 4,613 · JTL 4,612줄). 닫힌 포트에 스레드 1 · 1초가 11,564줄 · 2.9MB를 썼다 — 대상이 바로 거절하면 JTL이 `MAX_BODY`를 넘는다. | `jm-closed.jtl`·`jm-drop.jtl` |
| J14 | `even_arrivals`는 고른 간격에 가깝다: 초당 50(간격 20ms)에서 이웃한 시작 시각의 차이 99개 가운데 96개가 12–29ms, 3개가 0–1ms. `random_arrivals`는 같은 조건에서 0–91ms에 퍼졌다(1ms 이하 30개 · 29ms 초과 27개). | `out/jm-rate-even.jtl`·`out/jm-rate-random.jtl`의 `timeStamp` |
| J15 | `bin/jmeter`는 셸 스크립트이고 Java를 자식으로 띄운다(`exec`하지 않는다). 자기 프로세스 묶음으로 띄운 뒤 `/bin/kill -KILL -- -<묶음 번호>`를 보내면 종료 코드 0이고 1초 안에 셸과 Java가 모두 없어진다. 이미 없는 묶음에 보내면 종료 코드 1이다. 스크립트가 읽는 환경 변수: `JMETER_HOME`·`JAVA_HOME`·`JRE_HOME`·`JMETER_OPTS`·`HEAP`·`JMETER_LANGUAGE`·`VERBOSE_GC`·`GC_ALGO`·`JMETER_COMPLETE_ARGS`·`JVM_ARGS`·`JAVA9_OPTS`·`RUN_IN_DOCKER`. | `probe-jmeter-kill.sh`, `grep -n 'JVM_ARGS\|JMETER_\|HEAP\|GC_ALGO' <apache-jmeter>/bin/jmeter` |
| J16 | 종료 신호 포트(J9)는 **UDP이고 모든 주소(`*:4445`)에 묶인다** — 이 PC 밖에서 닿는다. 다른 JMeter가 돌고 있으면 다음 번호(4446)를 쓴다(부딪쳐도 돈다). `-Jjmeterengine.nongui.port=0`을 주면 포트를 열지 않는다. | `probe-jmeter-kill.sh`의 `lsof` 줄 |
| J17 | `OpenModelThreadGroup` 실행은 시험이 끝난 뒤(`... end of run`) **프로세스가 60초쯤 더 남는다**(2초 일정에 63초). `-Jjmeterengine.force.system.exit=true`를 주면 바로 끝나고(2초) JTL 줄 수는 같다(100). 스레드 묶음 실행은 그 속성 없이도 바로 끝난다. | `probe-jmeter-exit.sh` |
| J18 | `jmeter --version -j <파일>`은 로그를 그 파일에 쓰고 작업 폴더에 `jmeter.log`를 만들지 않는다. 표준 출력은 957바이트다(log4j의 `WARN` 줄 넷 · 글자 그림 · `5.6.3` · `Copyright`). | `out/jmeter-version.txt` |
| J19 | JMeter는 홈 폴더에 `~/Library/Preferences/org.apache.jmeter.plist`를 만든다(2026-12-11 00:14 — 처음 돌린 때, 그 뒤 실행에서는 고치지 않았다). | `stat -f '%SB / %Sm' ~/Library/Preferences/org.apache.jmeter.plist` |

받은 JTL은 `jtl-fixture.py`로 다듬어(`timeStamp` = 첫 표본부터의 ms, `URL` = 고정 값, 큰 파일은 앞 50줄) 실측 폴더의 `out/`에 두었다.

아직 실측하지 않은 것(조각 B의 마지막 작업에서, §6): JMeter가 정답 서버의 다섯 시험 조건에서 내는 값.

## 2. 무엇을 만드는가

`handicap-verify`에 네 번째 판 「도구 견주기」를 더한다. 이 판은 시험마다 같은 조건의 부하를 Handicap·k6·JMeter로 차례로 같은 정답 서버에 걸고, 도구마다 따로 남은 정답 기록에서 계산한 값과 그 도구가 보고한 값의 차이를 한 표에 나란히 적는다. Handicap은 기존 판정 그대로 판정하고, k6·JMeter는 차이만 적는다.

### 비목표

- 부하를 만드는 힘(같은 PC에서 낼 수 있는 최대 초당 요청 수·요청당 CPU)은 견주지 않는다 — (나)는 다음 조각이다(§5).
- k6·JMeter의 값에 「일치·불일치」를 붙이지 않는다. 허용 폭을 실측한 적이 없고 검증 대상도 아니다.
- 스텝이 여럿인 시험(여러 스텝·반복·분기·동시 분기·준비 스텝·리다이렉트·부하기 여러 대)은 이 판에 넣지 않는다(§5 — 뒤 후보).
- k6·JMeter·Java를 내려받거나 설치하지 않는다. 있는 것을 찾아 쓰기만 한다.
- 커밋 게이트·CI·`just verify-measurement`·`just verify-print`에 k6·JMeter를 넣지 않는다.
- 전체 판·짧은 판·인쇄 판의 시험 목록, 허용 폭, **그 세 판의** 보고서 글·모양은 바꾸지 않는다. 도구 견주기 판의 보고서만 R18대로 다르다.

### 하면 안 되는 것

- Handicap의 차이가 가장 큰 줄을 숨기거나, 그 줄 때문에 시험 조건·허용 폭·표시의 여유를 바꾸지 않는다. §8의 멈춤 규칙에 걸리면 멈춰 사용자에게 알린다.
- 「차이가 가장 큼」을 「Handicap이 덜 정확하다」고 적지 않는다. 차이에는 도구마다 다른 정의(연결 시간·백분위 계산법·값의 자릿수)가 함께 들어 있다 — 표시는 볼 곳을 가리킬 뿐이다.
- 도구마다 정의가 다른 값을 같은 것처럼 적지 않는다. 정의가 다르면 정의 표에 적고, 맞댈 정답 구간을 그 정의에 맞춘다. 맞는 정답 구간이 없으면 그 칸은 「해당 없음」이다.
- 두 도구를 같은 때에 돌리지 않는다(서로의 부하가 섞인다). 앞 도구의 부하가 끝났는지 알 수 없으면 뒤 도구를 돌리지 않는다.
- 보고서·`raw.json`·터미널에 k6·JMeter 실행 파일의 경로, 임시 폴더의 경로, 호스트 이름, 사용자 이름, 절대 시각을 싣지 않는다.

## 3. 정한 것 (승인 받은 것과 내가 정한 것)

승인 받은 것(사용자):

- 이번 조각은 정확도만, 부하를 만드는 힘은 뒤로.
- `handicap-verify`에 판을 더하고, 정답 계산·보고서 틀은 기존 것을 쓴다.
- US 넷. US4는 「뒤지는 곳」을 「차이가 가장 큰 곳」으로, 표시에 여유를 두는 것으로 고친 글을 승인(2026-12-11).
- 도구는 깔아 쓰고 측정이 끝나면 지운다.
- oha를 뺀다 · JMeter는 크게 어렵지 않으면 넣는다(2026-12-11).

내가 정한 것(사용자에게 보였고 반대가 없었다 — 틀리면 고친다):

- 시험은 주소 하나로 되는 다섯(R3).
- k6·JMeter에는 판정을 붙이지 않고, Handicap 열만 기존 허용 폭으로 판정한다.
- 차례로 돌리고, 도는 차례를 시험마다 돌린다(R5).
- 도구별 정의 표와 판 번호를 보고서에 싣는다.
- 「가장 큼」 표시는 표시일 뿐 판정·종료 코드를 바꾸지 않는다. 응답 시간 줄의 여유는 `정답 × 0.001 + 1µs`(R11).
- 명령은 `just verify-tools`.
- 도구를 찾지 못하면 「돌리지 않음」(종료 코드에 영향 없음), 경로를 직접 준 도구가 돌지 않으면 사용법 오류, 있는데 그 시험을 못 돌렸거나 결과를 못 읽으면 「실행 실패」(종료 코드 1).
- 응답 시간은 「모든 요청」 표본으로만 견준다. 백분위의 정답은 기존 그대로 가장 가까운 순번이다.
- 붙기 방식에서도 돌 수 있되 `--allow-remote-controller`·`--allow-pool`과는 함께 쓸 수 없다.

내가 정한 것(2026-12-11, JMeter를 넣으며 처음 적는다 — 사용자 승인 2026-12-11):

- **JMeter를 넣는다.** 설치 없이 내려받은 폴더와 이미 있는 Java로 돌았고(J1–J9), 결과가 요청마다 한 줄인 CSV라 읽기가 단순하다. 더 드는 일은 계획 파일 틀 둘·결과 읽기·돌리기다 — 조각 하나(B)로 뗀다.
- **JMeter의 통계는 검증 도구가 JTL의 `elapsed`에서 직접 계산한다**(정답과 같은 함수 — 최소·평균·가장 가까운 순번의 백분위·최대). JMeter가 따로 내는 요약 통계는 쓰지 않는다. 그래서 JMeter 열에는 백분위 계산법의 차이가 없다.
- **JMeter의 「헤더까지」 칸은 모두 「해당 없음」이다**(J5 — `Latency`는 응답 머리까지의 시간이 아니었다).
- **JMeter의 값은 정수 ms다**(J3). 차이에 최대 1ms의 자릿수 몫이 들어간다는 것을 정의 표에 적고 값은 고치지 않는다. 「가장 큼」 표시에서만 JMeter와 견줄 때 여유에 1ms를 더한다(R11) — 안 더하면 JMeter의 차이가 잘림 때문에 작아 보여 Handicap에 표시가 매번 붙는다.
- **`arrival` 시험의 JMeter는 `OpenModelThreadGroup`으로 건다**(J8). 요청마다 새 연결이고 동시 실행 수의 상한이 없다 — Handicap·k6의 「슬롯 20 · 연결 재사용」과 다른 조건이다. 다르다는 것을 그 시험의 표와 정의 표에 적는다. JMeter의 옛 방식(스레드 묶음 + 처리량 타이머)은 닫힌 고리에 쉼을 넣는 것이라 「초당 도착 수 고정」이 아니어서 쓰지 않는다.
- **「가장 큼」 표시는 그 줄에 값이 있는 도구 모두와 견준다**(R11). 헤더까지 줄은 JMeter가 「해당 없음」이므로 k6하고만 견준다.

내가 정한 것(2026-12-11, 조각 B의 plan을 쓰며 실측한 뒤 — 사용자 승인 2026-12-11):

- **JMeter에 실행 속성 둘을 더 준다**(R7): `-Jjmeterengine.nongui.port=0`(J16 — 밖에서 닿는 포트를 열지 않는다, §6-8이 정한 대로)과 `-Jjmeterengine.force.system.exit=true`(J17 — `arrival` 시험마다 60초를 더 기다리지 않는다).
- **JMeter를 띄울 때 빼는 환경 변수를 넓힌다**(R7): `JVM_ARGS`·`HEAP`·`GC_ALGO`·`VERBOSE_GC`·`JAVA9_OPTS`·`RUN_IN_DOCKER`와 이름이 `JMETER_`로 시작하는 것(J15), JVM이 스스로 읽는 `JAVA_TOOL_OPTIONS`·`_JAVA_OPTIONS`·`JDK_JAVA_OPTIONS`. 이 값들은 JVM에 인자를 넣어 프록시·에이전트를 걸 수 있다. `JAVA_HOME`·`JRE_HOME`은 물려준다(쓸 Java를 쓰는 사람이 고른다).
- **`arrival` 시험의 JMeter는 끝에서 진행 중인 요청을 끊는다**(J12). 그 요청은 JTL에 「응답 없음」으로 적히고 응답 시간 표본에 들지 않는다(R9). 조건이 다른 것(R6)에 이것도 함께 적는다.
- **JTL에 응답을 받은 줄(100–599)이 하나도 없으면 「실행 실패: 결과를 읽지 못함」이다**(R10의 「있어야 할 값이 결과에 없음」 — 응답 시간 통계를 낼 표본이 없다).
- **도구를 끝낸 뒤에는 그 묶음에 산 프로세스가 없는지 확인한다**(R16, roadmap §B129 (2)): `kill`의 종료 코드가 아니라 `ps`로 본다. 5초 안에 비지 않으면(또는 `ps`를 띄우지 못하면) 「끝내지 못함」이고 뒤를 모두 돌리지 않는다(R15). 스스로 끝난 JMeter도 묶음에 산 것이 남았으면 끝내고 같은 확인을 한다. **판 번호를 물을 때는 둘로 가른다**(2026-12-11 고침, 사용자 결정 — 조각 B의 리뷰에서 드러남): 묶음에 산 프로세스가 있으면 run을 만들기 전에 종료 코드 1로 끝나고(도구를 가리지 않는다), `ps`를 띄우지 못해 비었는지 알 수 없으면 그 도구만 「판 번호를 읽지 못함」이다(PATH에서 찾은 도구는 「돌리지 않음」으로 빠지고 나머지는 돈다 — `ps`가 없는 PC에서 판 전체가 멈추지 않게; 남을 수 있는 것은 `--version`만 한 프로세스다).

### oha를 빼고 JMeter를 넣은 까닭

- oha: 응답 머리까지의 시간이 없어 칸의 절반이 비고, 주소 하나만 쏠 수 있어 여러 스텝 시험의 길을 막고, Handicap과 같은 HTTP 라이브러리(hyper) 위에 있어 독립된 기준이 못 되고, 부서를 설득하는 데 이름의 무게가 없다. 정답 서버가 있으므로 다수결을 해 줄 셋째 도구가 필요한 것도 아니다.
- JMeter: LoadRunner와 같은 자리에서 쓰이고 QA가 아는 도구다. JVM 위의 다른 구현이라 독립돼 있다. 한계(정수 ms · 헤더까지 없음 · 도착 수 고정의 조건 차이)는 위에 적은 대로 보고서에 드러낸다.

### US4를 고친 까닭

처음 글은 「Handicap의 차이가 다른 도구보다 모두 큰 항목 … Handicap이 뒤지는 곳을 안다」였다. 검토에서 두 가지가 드러났다. ① 여유가 없으면 응답 시간 줄 대부분에 표시가 붙는다 — Handicap의 백분위는 유효 숫자 셋의 히스토그램에서 나와 값마다 0.1%까지 다를 수 있고(F17), k6는 표본을 모두 갖고 있다. ② 차이는 「측정이 틀린 정도」만이 아니라 도구마다 다른 정의를 함께 품는다(Handicap·JMeter는 새 연결의 첫 요청에 연결 시간이 들어가고 k6는 빠진다 — T3·J4). 그래서 표시에 여유를 두고, 글을 「뒤지는 곳」에서 「차이가 가장 큰 곳」으로 바꿨다.

### 3.0 조각

- **조각 A (k6)**: 판과 명령(R1–R4) · 부하 걸기(R5–R8) · 맞대기(R9–R13) · 도구의 상태(R14–R17) · `raw.json`(R19) · 터미널과 종료 코드(R20) · 그 밖의 플래그(R21) · 바깥에서 온 값(R22·R23) · 실측(§8). 도구는 k6 하나다 — 도구가 하나 더 늘 것을 알고 만든다(도구 목록·차례·표시 규칙이 도구 수에 매이지 않게). 보고서는 R18a만.
- **조각 B (JMeter)**: JMeter 찾기·돌리기·계획 파일 틀 둘·JTL 읽기(R4·R6·R7·R8b·R9·R10·R14의 JMeter 몫) · 실측 다시.
- **조각 C (보고서)**: 보고서의 표 둘과 요약 줄(R18b) · 문서 마무리. 시작 = 목업(§7).
- 조각마다 master에 머지한 뒤 다음 조각은 새 워크트리에서 한다(한 브랜치에 plan 둘을 두지 않는다).
- 조각 A가 끝나면 US3·US4(터미널)와 US1·US2의 자료(`raw.json`)가 k6에 대해 있고, 조각 C가 끝나야 US1·US2가 보고서에서 보인다. 조각 사이에 릴리즈하지 않는다.

## 4. 요구사항

### 판과 명령

- **R1** `Suite`에 `Tools`를 더하고 CLI `--suite tools`로 고른다. `just verify-tools *ARGS`는 `verify-measurement`와 같은 빌드를 한 뒤 `--suite tools`로 띄우기 방식을 돌린다. 뒤에 붙인 인자는 `handicap-verify`로 넘어간다. `Suite`를 갈래로 나누는 자리(F1)마다 `Tools`의 갈래를 정한다: 허용 폭 표 = 전체 판의 표, 경계 피하기 여유 = 10ms, 판 이름 = 「도구 견주기 판」, `raw.json`의 `suite` = `"tools"`.
- **R2** `--suite tools`는 띄우기 방식과 붙기 방식 모두에서 돈다. `--allow-remote-controller` 또는 `--allow-pool`과 함께 주면 아무것도 돌리지 않고 사용법 오류(종료 코드 2)다.
- **R3** 도구 견주기 판의 시험은 다섯이고 순서는 `fixed` · `errors` · `slow_body` · `arrival` · `spread`다. 조건은 전체 판의 같은 id와 글자까지 같다(F6) — 같은 만드는 함수를 부른다. `arrival`·`slow_body`는 그러려고 함수로 떼어 낸다(F7). 떼어 낸 뒤에도 전체 판·짧은 판·인쇄 판의 시험 목록과 조건은 그대로다(기존 테스트가 지킨다, F14).
- **R4** 실행 파일은 `--k6-bin <경로>`·`--jmeter-bin <경로>`(JMeter의 `bin/jmeter`)로 받고, 안 주면 이름 `k6`·`jmeter`로 `PATH`에서 찾는다. 두 플래그는 `--suite tools`가 아니면 사용법 오류다. 「쓸 수 있다」의 기준은 판 번호를 묻는 명령(k6 `version`, JMeter `--version`)이 30초 안에 종료 코드 0으로 끝나고 출력의 앞 4,096바이트에서 판 번호를 읽을 수 있는 것이다(R17). Java가 없어 JMeter가 뜨지 못하는 것도 이 기준에서 걸린다. 준 경로는 먼저 절대 경로로 바꾼다(도구를 임시 폴더에서 띄우므로 상대 경로는 다른 파일을 가리킨다). 준 경로가 이 기준에 못 미치면 사용법 오류(종료 코드 2)다 — 이 확인은 대상에 붙거나 컨트롤러를 띄우기 전에, run을 하나도 만들기 전에 한다. `PATH`에서 찾은 것이 못 미치거나 없으면 「돌리지 않음」이다.

### 부하를 거는 법

- **R5** 도구의 차례는 `[Handicap, k6, JMeter]`이고(조각 A에서는 `[Handicap, k6]`), 한 시험에서 차례로 돌며, 시작하는 도구는 시험마다 돌린다: 판 안에서 `k`번째(0부터) 시험은 그 목록을 `k mod (도구 수)`칸 왼쪽으로 돌린 차례다. 돌리지 않는 도구는 차례에서 건너뛸 뿐 다른 도구의 자리를 바꾸지 않는다. `--only`로 하나만 돌리면 그 시험이 판에서 놓인 자리의 차례를 쓴다. 도구마다 정답 서버에 따로 등록한다: Handicap은 `<id>`(기존 그대로), k6는 `<id>-k6`, JMeter는 `<id>-jmeter`. 등록은 모두 같은 동작 함수를 쓰고 순번은 등록마다 0부터다(F2). 앞 도구의 정답 기록이 정착한 뒤에(기존 `take_settled`) 다음 도구를 시작한다. 실제로 돈 차례는 `raw.json`과 보고서에 싣는다.
- **R6** 부하 조건의 대응:

  | Handicap 설정 | k6 | JMeter |
  |---|---|---|
  | VU `n` · `s`초 (`fixed`·`errors`·`slow_body`·`spread`) | 실행기 `constant-vus`, `vus: n`, `duration: s초`, 반복 사이 쉼 없음 | `ThreadGroup` — 스레드 `n`, 올리는 시간 0, 길이 `s`초, 끝없이 반복, 타이머 없음 |
  | 초당 `r`회 · 슬롯 `m` · `s`초 (`arrival`) | 실행기 `constant-arrival-rate`, `rate: r`, `timeUnit: 1s`, `duration: s초`, `preAllocatedVUs: m`, `maxVUs: m` | `OpenModelThreadGroup` — 일정 `rate(r/sec) even_arrivals(s sec)` (슬롯 상한 없음 · 요청마다 새 연결, J8) |

  세 도구 모두 `GET`, HTTP/1.1, 요청 본문·덧붙인 머리 없음, 리다이렉트 따라가지 않음이다(k6는 요청에 `redirects: 0`, JMeter는 `follow_redirects`·`auto_redirects` 모두 `false`). 연결은 재사용한다 — JMeter의 `arrival`만 J8대로 요청마다 새 연결이다.
- **R7** k6를 띄울 때는 이름이 `K6_`로 시작하는 환경 변수를 물려주지 않는다(k6는 환경 변수를 스크립트의 설정보다 앞세운다 — 부하 조건이 바뀌거나 결과가 밖으로 나갈 수 있다; JMeter는 `JVM_ARGS`·`JMETER_OPTS`·`HEAP`). k6에는 `--quiet --no-color --no-usage-report --config config.json`을 주고(`config.json`은 임시 폴더에 검증 도구가 쓰는 `{}`다 — 주지 않으면 k6가 홈 폴더의 설정 파일을 읽고 그 `out`·부하 설정을 따른다: k6 2.4.0에서 가짜 홈 폴더로 실측, 2026-12-11 보안 리뷰) `--new-machine-readable-summary`와 응답 본문을 버리는 설정(`discardResponseBodies`)은 주지 않는다. JMeter는 `-n -t <계획> -l <결과> -j <로그>`에 `-Jjmeter.save.saveservice.output_format=csv`·`-Jjmeter.save.saveservice.print_field_names=true`·`-Jjmeterengine.nongui.port=0`(J16)·`-Jjmeterengine.force.system.exit=true`(J17)를 주어 돌린다. JMeter에 물려주지 않는 환경 변수는 §3의 「조각 B의 plan을 쓰며」 목록대로다. 계획 파일에는 결과를 듣는 요소(리스너)·검사·타이머를 넣지 않는다. JMeter는 판 번호를 물을 때를 포함해 늘 작업 폴더를 임시 폴더(R8b)로 두고 띄운다 — 부른 자리에 `jmeter.log`를 남기지 않게(J10).
- **R8** k6 스크립트는 검증 도구가 만든 임시 폴더(`create_private_dir`)에 쓰고, 결과 JSON도 그 폴더에 받는다. 스크립트는 `handleSummary`로 결과를 상대 경로 `summary.json`에 쓰고(k6의 작업 폴더 = 그 임시 폴더, T10), `summaryTrendStats`에 `min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max`·`count`를 주며, 상태 코드별 수를 세는 카운터 다섯을 둔다(`st_200`·`st_404`·`st_500`·`st_0`·`st_other`). 스크립트에 넣는 값은 정답 서버 주소·시험 id·숫자 설정뿐이고 모두 검증 도구가 만든 값이다. 임시 폴더는 판이 끝나거나 Ctrl-C로 끊겨도 지운다(띄운 컨트롤러의 임시 폴더와 같은 방식).
- **R8b** JMeter의 계획 파일(R6의 틀 둘)·결과 파일·로그도 같은 임시 폴더에 둔다. 계획 파일에 넣는 값도 검증 도구가 만든 값뿐이다.

### 무엇을 맞대는가

- **R9** 도구마다 아래 줄을 만든다. 정답은 늘 **그 도구의 등록에 남은 기록**에서, **기존 맞대기와 같은 함수**(F8)로 센다 — Handicap 줄의 정답이 같은 보고서의 기존 줄과 다른 수가 되지 않게.

  | 줄 | 정답 | Handicap | k6 | JMeter |
  |---|---|---|---|---|
  | 요청 수 | 기록 수 | 리포트 `summary.count` | `http_reqs`의 `count` | JTL의 줄 수(머리글 빼고) |
  | 상태 코드 줄 다섯(아래) | `truth_codes`의 수 | 리포트 `status_distribution`(기존 맞대기와 같은 열쇠) | 카운터 다섯의 `count`(열쇠가 없으면 0, T2) | JTL `responseCode`가 100–599의 정수면 그 코드, 아니면 「응답 없음」 |
  | 본문까지 최소·평균·p50·p90·p95·p99·최대 | `in_sample_record`인 기록의 `capped_last_us` | 「모든 요청」 표본의 본문까지 통계 | `http_req_duration`의 `min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max` | `responseCode`가 100–599인 줄의 `elapsed`(ms → µs)에서 검증 도구가 `truth_stats`로 계산 |
  | 헤더까지 최소·평균·p50·p90·p95·p99·최대 | 같은 기록의 `head_us` | 「모든 요청」 표본의 헤더까지 통계 | `http_req_waiting`의 같은 일곱 | 해당 없음(J5) |

  상태 코드 줄은 다섯으로 정해져 있다: 「상태 코드 200」 · 「상태 코드 404」 · 「상태 코드 500」 · 「응답 없음(상태 0)」 · 「그 밖의 상태 코드」. 「그 밖」은 세 도구와 정답 모두 같은 뜻이다 — 0·200·404·500이 아닌 코드의 수를 모두 더한 값(정답은 `truth_codes`에서, Handicap은 `status_distribution`에서, JMeter는 `responseCode`에서 더하고, k6는 `st_other`). k6의 카운터는 다섯이다: `st_200`·`st_404`·`st_500`·`st_0`(`status === 0` — 응답을 받지 못함)·`st_other`. 다섯 줄 가운데 정답과, 값이 있는 도구의 값이 모두 0인 줄은 만들지 않는다(돌리지 않았거나 실행 실패한 도구는 따지지 않는다). Handicap의 「그 밖」을 더할 때 `status_distribution`의 열쇠 가운데 정수가 아닌 것은 더하지 않는다(기존 줄이 그런 열쇠를 이미 불일치로 낸다). 코드마다 줄을 따로 만들지 않으므로 줄 수는 바깥에서 온 값에 달리지 않는다.

  Handicap의 「모든 요청」 표본: `errors`·`spread`는 시험 정의의 표본 목록에 `all`이 있어 그 표본의 리포트(`?sample=all`)를 읽는다. `fixed`·`slow_body`·`arrival`은 표본 목록이 기본 표본 하나뿐이고(`grep -n 'c.samples = ' crates/verify/src/cases.rs` — 이 셋에는 그 줄이 없다) 조건에 실패 응답이 없으므로 기본 표본이 곧 모든 요청이다. 이 셋에서 정답 기록에 오류 응답이 1건이라도 있으면 Handicap의 응답 시간 칸은 「해당 없음」이다(통과 표본을 모든 요청이라고 적지 않는다).

  Handicap 열의 값은 기존 맞대기가 리포트에서 읽는 것과 같은 값이어야 한다 — 같은 리포트를 다시 다른 길로 읽어 다른 수를 만들지 않는다.
- **R10** 칸의 상태는 둘뿐이다.
  - **값**: 차이 = 도구 값 − 정답 값. 응답 시간의 단위는 µs로 맞춘다(k6는 ms × 1,000을 반올림, JMeter는 정수 ms × 1,000).
  - **해당 없음**: 그 도구에 그 정의의 값이 없다. 자리가 정해져 있다 — JMeter의 헤더까지 일곱 칸, R9의 「오류 응답이 있는 시험의 Handicap 응답 시간」, k6의 `st_0`이 1 이상인 실행의 k6 응답 시간 열네 칸(k6는 응답을 받지 못한 요청을 0ms로 표본에 넣는다 — T10. 정답 표본에는 그 요청이 없다).
  - 그 밖(있어야 할 값이 결과에 없음·`null`·유한한 수가 아님·음수, JTL에 있어야 할 칸이 없거나 수가 아님)은 칸의 상태가 아니라 그 도구의 그 시험이 **「실행 실패: 결과를 읽지 못함」**이다(R14). 있어야 할 값 = R9 표에 적힌 열쇠 전부(k6의 `st_*` 카운터만 없으면 0), JTL은 머리글의 `elapsed`·`responseCode` 두 칸. Handicap도 같다: 리포트에 R9의 값이 없으면 도구 견주기에서 Handicap의 그 시험은 「실행 실패: 리포트에 값이 없음」이고(기존 줄은 기존대로 그 값을 불일치로 낸다) 그 시험의 줄은 R11에서 따지지 않는다. 정답 쪽 표본이 0건이라 정답 통계가 없으면 그 줄은 만들지 않고, 그때 그 도구의 그 시험은 「실행 실패: 정답 기록에 응답이 없음」이다.
- **R11** 「Handicap의 차이가 가장 큼」 표시는 줄마다 하나다.
  - 견줄 상대 = 그 줄에서 칸이 「값」인 다른 도구 전부. Handicap의 칸이 「값」이 아니거나, 상대가 하나도 없거나, 판에서 돌리기로 한 도구 가운데 그 시험에서 실행 실패·돌리지 않음인 것이 하나라도 있으면 따지지 않는다(`null` — 「견줄 수 없음」).
  - 건수 줄(요청 수·상태 코드 줄): 모든 상대 `T`에 대해 `|H| > |T|`.
  - 응답 시간 줄: 모든 상대 `T`에 대해 `|H| > |T| + 정답 × 0.001 + 1 + 자릿수(T)`(µs, 정답 = Handicap 쪽 정답 값). `자릿수(T)`는 상대 값의 한 눈금이다 — k6 0, JMeter 1,000(정수 ms, J3). JMeter의 값은 1ms 아래가 잘려 있어 그 차이가 실제보다 1ms까지 작게 보일 수 있기 때문이다.
  - 헤더까지 줄의 상대는 k6뿐이다(JMeter는 「해당 없음」). 판 전체 상태가 「돌리지 않음」인 도구(이유를 가리지 않는다 — 찾지 못함·판 번호를 읽지 못함)는 「돌리기로 한 도구」가 아니다 — k6만 있는 PC에서는 k6하고만 견준다.
  - 합계를 적는 자리(R18·R20)는 따진 줄이 하나도 없으면 0이 아니라 「견줄 수 없음」이다.
- **R12** Handicap의 그 시험은 기존 맞대기(`compare_any`가 내는 줄 전부 — 건수·응답 시간·내보낸 파일 등)를 그대로 하고 기존 허용 폭(전체 판의 그 id)으로 판정한다. 도구 견주기 줄은 그 줄들에 더해지는 것이다.
- **R13** 도구가 도는 동안에도 「깨어남 지연」·「멈춤」을 잰다(F10). 값은 도구마다 따로 남긴다 — 한 도구가 돌 때만 PC가 바빴으면 그 도구의 차이만 커지기 때문이다.

### 도구의 상태

- **R14** 도구(k6·JMeter)의 상태:
  - 판 전체 — 「돌림(판 번호)」 또는 「돌리지 않음(이유)」. 이유: `PATH`에서 찾지 못함 / 판 번호를 읽지 못함.
  - 시험마다 — 「돌림」 · 「실행 실패(이유)」 · 「돌리지 않음(이유)」.
    - 실행 실패의 이유: 종료 코드가 0이 아님(종료 코드 숫자를 함께) / 정한 시간(시험 시간 + 기존 `RUN_EXTRA_SECS` 120초) 안에 끝나지 않아 죽임 / 결과를 읽지 못함(R10 · 꼴이 아님 · 크기가 `MAX_BODY`를 넘음) / 정답 기록이 정착하지 않음 / 정답 기록에 응답이 없음.
    - 시험마다의 돌리지 않음: 앞에서 돈 것이 끝났는지 알 수 없음(R15).
  - 이유 글은 정해 둔 글과 종료 코드 숫자뿐이다. 도구가 낸 글자(표준 출력·표준 오류·로그)는 보고서·`raw.json`·터미널 어디에도 싣지 않는다 — k6의 오류 글과 JMeter의 표준 출력에는 임시 경로가 들어 있다(J2).
- **R15** 한 도구의 실행 실패는 다른 도구와 다음 시험을 막지 않는다. Handicap의 그 시험이 실행 실패여도 다른 도구는 돈다. 예외는 「부하가 아직 돌고 있을 수 있는」 때다:
  - Handicap의 run을 멈추지 못했으면(기존 `halted`) 그 시험의 남은 도구와 뒤 시험의 모든 도구가 「돌리지 않음」이다(Handicap의 뒤 시험은 기존 그대로 「돌리지 않음」).
  - 도구 프로세스를 죽이지 못했거나, 도구가 끝난 뒤(죽였든 스스로 끝났든) 정답 기록이 정착하지 않으면 같은 식으로 그 뒤를 모두 돌리지 않는다. 이때 Handicap의 뒤 시험의 사유는 「앞에서 돈 것이 끝났는지 알 수 없어 돌리지 않음」이다(run을 멈추지 못한 것이 아니므로 기존 사유 글을 쓰지 않는다).
  - 기존 `not_reached`(부하기가 정답 서버에 닿지 못함)는 Handicap만의 사정이다 — Handicap의 뒤 시험은 기존대로 돌리지 않고, 다른 도구는 계속 돈다.
- **R16** 도구 프로세스는 검증 도구가 끝나거나 Ctrl-C·`SIGTERM`·`SIGHUP`을 받으면 함께 끝난다(남지 않는다 — `SIGKILL`로 죽은 검증 도구는 어쩔 수 없다). JMeter는 셸 스크립트가 Java를 띄우므로 직접 띄운 자식만 죽이면 Java가 남는다 — 유닉스에서는 도구를 자기 프로세스 묶음으로 띄우고(표준 라이브러리 `CommandExt::process_group(0)`), 끝낼 때(시간 넘김·Ctrl-C·검증 도구가 끝날 때의 정리)는 그 묶음 전체에 `kill -KILL -<묶음 번호>`를 보낸다(`kill` 명령을 띄운다 — 새 크레이트를 더하지 않는다). 이 길은 조각 A에서 만들고 가짜 도구 테스트(자식을 하나 더 띄우는 `sh`)로 본다. Windows에서는 자식의 자식이 남을 수 있다 — Windows 실측과 함께 미룬다(§5). 도구의 표준 출력·표준 오류는 읽는 양에 상한을 둔다(`MAX_BODY`).
- **R17** 판 번호는 도구의 출력에서 숫자와 점으로 된 첫 `N.N.N` 꼴만 읽어 싣는다(T1 — k6는 `2.4.0`이 `go1.27.4`보다 앞에 온다, J1 — JMeter는 `5.6.3`이 `1999-2024`보다 앞에 온다). 그 밖의 글자는 싣지 않는다.

### 보고서 · `raw.json` · 터미널

- **R18a (조각 A)** 도구 견주기 판의 보고서는 기존 틀로 Handicap의 다섯 시험을 그린다. 이 판에서 거짓이 되는 글을 고친다: 판 이름, 「이 결과만으로 판단할 수 없는 것」의 「다른 도구와의 나란한 비교」(F16 — 이 판에서는 뺀다), 판마다 다른 설명 글. 조각 A·B의 보고서에는 「도구 견주기의 값은 `raw.json`의 `tools`에 있다」는 한 줄과 터미널 요약과 같은 도구 줄을 싣는다.
- **R18b (조각 C)** 보고서(`report.html`):
  - 맨 위 요약에 도구마다 상태(판 번호 또는 「돌리지 않음(이유)」), 「Handicap의 차이가 가장 큰 줄」의 수(또는 「견줄 수 없음」), 실행 실패한 (도구, 시험)의 수를 적는다.
  - 「도구별 응답 시간의 정의」 표(US2): 도구마다 본문까지 값이 어디서 어디까지인지, 헤더까지 값이 무엇인지(JMeter는 없음), 새 연결의 첫 요청에 연결 맺는 시간이 들어가는지, 값의 자릿수(Handicap 유효 숫자 셋 · k6 µs · JMeter 정수 ms), 백분위를 어떻게 계산하는지(Handicap 히스토그램 · k6 보간 · JMeter는 검증 도구가 표본에서), 그 값을 정답의 어느 구간과 맞댔는지, 판 번호. 글은 T1–T8·J1–J9와 기존 문서의 Handicap 정의로만 쓴다.
  - 시험마다 「도구 견주기」 표(US1): R9의 줄마다 세 도구의 정답·값·차이, R11의 표시. 도구마다 그 실행의 요청 수·새 연결 요청 수·깨어남 지연(「PC가 바빴다」·「멈춤이 있었음」 포함, 기존 글)·돈 차례. `arrival` 시험에는 JMeter의 조건이 다르다는 글(R6).
  - 「이 결과만으로 판단할 수 없는 것」에 적는다: 한 PC·한 번의 결과다 · 정답 서버도 같은 PC에서 돈다 · k6·JMeter의 차이에는 허용 폭이 없다 · 차이에는 도구마다 다른 정의가 함께 들어 있다 · 부하를 만드는 힘은 재지 않았다 · 여러 스텝 시나리오는 견주지 않았다.
  - 모양은 목업에서 정한 것을 따른다(§7). 인쇄 폭(718px)에서 넘치지 않는다.
- **R19** `raw.json`: 기존 열쇠는 그대로다. 더하는 것 —
  - 맨 위 `tools`: 도구마다 `name`·`state`(`ran`·`skipped`)·`version`·`reason`.
  - 시험마다 `tools`: `order`(돈 차례의 도구 이름), `runs`(도구마다 `state`[`ran`·`failed`·`skipped`]·`reason`·`requests`·`new_conn_requests`·`wake_delay`), `rows`(줄마다 `label`·`unit`·`handicap_largest`[`true`·`false`·`null`]와 도구마다 `truth`·`measured`·`diff`·`state`[`value`·`not_applicable`]).
  - 값이 없는 자리는 `null`이다. JTL의 `timeStamp`·`URL`·`threadName`은 싣지 않는다.
- **R20** 터미널: 기존 요약 줄 뒤에 도구 줄 하나(도구별 판 번호 또는 돌리지 않음 · 가장 큰 줄 수 또는 「견줄 수 없음」 · 실행 실패 수)와, 「Handicap의 차이가 가장 큰 줄」의 목록(시험 id · 줄 이름 · 도구별 차이, 20줄까지 — 넘으면 나머지 수)을 찍는다. 종료 코드: Handicap의 기존 판정이 모두 일치이고 실행 실패한 (도구, 시험)이 없으면 0, 아니면 1. 「돌리지 않음」과 「가장 큼」 표시는 종료 코드를 바꾸지 않는다.
- **R21** `--only <id>`·`--out`·`--dump-exports`·`--edge-margin-ms`는 이 판에서도 기존 뜻 그대로 듣는다(Handicap 쪽 일이다). `--dump-requests`는 도구마다 `requests-<id>.csv`·`requests-<id>-k6.csv`·`requests-<id>-jmeter.csv`를 쓴다.

### 바깥에서 온 값

- **R22** 도구의 결과 파일은 바깥에서 온 값이다: 크기 상한(`MAX_BODY`) 안에서만 읽고, 수는 유한하고 0 이상인지 본 뒤에만 계산·표시한다. JTL은 줄 수 상한(정답 서버의 `RECORD_CAP`과 같은 2,000,000)을 두고, 머리글에서 칸의 자리를 찾고(자리로 못박지 않는다), 따옴표로 싼 칸을 CSV 규칙대로 읽는다. 상태 코드 줄은 다섯으로 정해져 있어(R9) 바깥에서 온 값으로 줄이 늘지 않는다. 결과의 글자를 보고서·`raw.json`·터미널에 옮기는 자리는 없다.
- **R23** 검증 도구가 도구에 넘기는 주소는 정답 서버의 루프백 주소뿐이다. k6에는 `--no-usage-report`와 `--config config.json`(R7)을 준다(T7).

### 문서

- **R24** `docs/dev/measurement-verification.md`에 「9. 도구 견주기」 절: 쓰는 법(도구는 쓰는 사람이 마련한다 — k6는 `brew install k6`, JMeter는 내려받아 풀고 `--jmeter-bin`으로 가리키기 · Java 필요), 무엇을 맞대는지, 도구별 정의와 그 출처(T·J 표), 보지 않는 것, 실측(§8의 결과). 조각 C에서 보고서 읽는 법을 더한다. `crates/verify/CLAUDE.md`에 새 함정 줄. roadmap §A20의 ④ 표시와 (나) 후보 줄, 조각마다 새 §B 블록.

## 5. 범위 밖 · 미루는 것

- **(나) 부하를 만드는 힘** — 같은 PC에서 도구별 최대 초당 요청 수·요청당 CPU. 사용자 결정으로 다음 조각. roadmap §A20의 순서에 「④-나」로 적었다.
- **통과한 요청만의 응답 시간 견주기** — Handicap의 기본 표본은 통과한 요청이다(ADR-0063). k6의 `expected_response`와 JMeter의 `success`가 같은 기록 무리(상태 코드 400 미만)를 가리키는지 실측한 뒤.
- **여러 스텝 시나리오** — oha를 빼서 길이 열렸다(k6·JMeter 모두 할 수 있다). 시나리오를 k6 스크립트·JMeter 계획으로 옮기는 일이 따로 든다. 뒤 후보.
- **초별 값·표준편차·유지 구간** — JTL에는 요청마다의 값이 있어 JMeter로는 할 수 있지만 k6의 요약에는 없다.
- **k6·JMeter의 허용 폭·판정** — 실측이 쌓이고 사용자가 원할 때.
- **도구의 계산법에 맞춘 정답 백분위**(k6식 보간) — 차이에서 계산법의 몫을 떼어 보고 싶을 때.
- **Windows·Linux에서 돌려 보기** — 코드는 운영체제를 가리지 않게 쓰지만(실행 파일 이름 찾기 포함 — Windows의 JMeter는 `jmeter.bat`) 실측은 macOS뿐이다. Windows에서 도구의 자식 프로세스까지 끝내는 길(R16)도 그때 정한다.
- **도구 판 번호 못박기** — 있는 판을 쓰고 번호를 적는다. 결과 모양이 바뀐 판은 「실행 실패: 결과를 읽지 못함」으로 드러난다.

## 6. plan에서 더 실측할 것

조각 A(k6):

1. `probe.sh`를 다시 돌려 결과 파일을 `crates/verify/tests/fixtures/`에 싣는다(읽기 테스트의 입력). 파일에 경로·호스트 이름이 없는지 본다. `st_0`이 있는 결과(닫힌 포트)도 하나 받는다.
2. ~~k6가 시간이 끝난 뒤 진행 중인 반복을 기다리는지~~ — T9로 확인했다. 남은 것: `arrival` 시험에서 k6의 `dropped_iterations`가 0인지 보고, 0이 아니면 그 수를 그 시험의 표에 싣는 줄(「보내지 못한 도착」 — Handicap은 리포트의 `dropped`)을 R9에 더할지 사용자에게 묻는다.
3. 정답 서버의 다섯 시험 조건을 손으로 한 번씩 걸어 k6의 요청 수가 정답 기록 수와 같은지(끝에서 끊긴 요청을 k6가 어떻게 세는지 포함). 다르면 R9의 「요청 수」 정의를 그 사실로 고치고, 고칠 수 없는 차이면 멈춰 사용자에게 알린다.

조각 B(JMeter):

4. ~~결과 파일을 fixtures에 싣기~~ — 다듬은 파일을 실측 폴더의 `out/`에 두었다(J18 아래 글). plan이 `crates/verify/tests/fixtures/tools/`로 옮긴다.
5. ~~`even_arrivals`가 고른 간격인지~~ — J14.
6. ~~끝에서 진행 중인 요청·응답을 받지 못한 요청~~ — J11·J12·J13.
7. 정답 서버의 다섯 시험 조건에서 JTL 줄 수가 정답 기록 수와 같은지, 파일 크기가 `MAX_BODY` 안인지(가장 큰 것은 `fixed` — 20ms · VU 20 · 30초 = 30,000줄). 조각 B의 마지막 작업에서 본다.
8. ~~묶음째 끝내기·종료 신호 포트~~ — J15·J16. 포트는 실행 속성으로 끈다(R7).

정의가 정답의 두 구간(헤더까지·본문까지) 어느 쪽과도 맞지 않는 값이 나오면 멈추고 사용자에게 묻는다.

## 7. 목업 (조각 C의 plan 전)

`docs/superpowers/mockups/2026-12-10-verify-tools-report.html`을 만든다. 기존 보고서 목업(`docs/superpowers/mockups/2026-11-30-measurement-truth-report.html`)의 CSS 위에 「도구 견주기」 표와 「도구별 응답 시간의 정의」 표를 안 둘 이상으로 그린다(세 도구 × 정답·값·차이를 718px에 넣는 법이 갈린다 — 도구를 열로 / 도구를 줄로). 조각 A·B의 실측 `raw.json`에서 온 값과 극단값(7자리 요청 수 · 60초 응답 · 「돌리지 않음」·「실행 실패」·「해당 없음」·「견줄 수 없음」이 섞인 표)을 넣어 그린다. 사용자가 고른 안이 조각 C plan의 시각 기준이다.

## 8. 검증

- 단위 테스트(k6·JMeter 없이 돈다 — 커밋 게이트):
  - 결과 읽기: 실제 결과 파일(§6) → 기다린 값. 깨진 꼴·빠진 열쇠·`null`·유한하지 않은 수·음수·너무 큰 파일·(JTL) 머리글에 칸이 없음·줄 수 상한 넘음 → 「결과를 읽지 못함」. k6에 `st_404`가 없으면 0.
  - 인자·스크립트·계획 파일 만들기: R6·R7의 대응이 시험 다섯에서 글자까지 기다린 대로.
  - 차례: R5의 돌림이 도구 둘·셋, 다섯 시험, `--only`, 한 도구를 돌리지 않을 때 기다린 대로.
  - R11의 표시: 건수·응답 시간 저마다 상대가 둘일 때·하나일 때(다른 하나가 해당 없음 / 판 전체 돌리지 않음)·여유 바로 안과 바로 밖·한 도구가 실행 실패일 때 → `true`·`false`·`null`.
  - 판 목록: 도구 견주기 판 = 다섯 id, 전체 판·짧은 판·인쇄 판은 그대로.
  - 종료 코드·요약 줄: 돌리지 않음만 있을 때 0, 실행 실패가 있을 때 1, 따진 줄이 없을 때 「견줄 수 없음」.
  - 판 번호 읽기: T1·J1의 글자 → `2.4.0`·`5.6.3`, 숫자 없는 글자 → 읽지 못함.
- 가짜 도구 테스트(유닉스에서만, `sh` 스크립트를 `--k6-bin`·`--jmeter-bin` 자리에): 가짜 도구는 잠깐 기다렸다가 정해진 결과 파일을 낸다. **그 사이 테스트 자신이 정답 서버의 `<id>-k6`·`<id>-jmeter` 주소로 요청을 보낸다** — 그래야 「돌림」 갈래(결과 읽기 → 줄 만들기)가 끝까지 돈다. 보는 갈래: 돌림 · 종료 코드 0 아님 · 시간 넘겨 죽임(죽인 뒤 프로세스가 자식까지 남지 않음) · 결과를 읽지 못함 · 정답 기록에 응답이 없음(요청을 보내지 않은 경우) · 판 번호를 읽지 못함 → 돌리지 않음 · 준 경로가 없음 → 사용법 오류 · 앞 도구를 죽이지 못한 것으로 꾸민 경우 뒤가 돌리지 않음.
- 되돌려 확인: 위 테스트 가운데 회귀를 막는다고 내세우는 것은 일부러 망가뜨려 실패하는지 본다.
- 실측(이 맥, 릴리즈 빌드): `just verify-tools`를 다섯 번(조각 A는 k6로, 조각 B는 k6·JMeter로 다시). 적는 것 = 번마다 Handicap 판정 · 도구별 차이 · 「가장 큼」 표시가 붙은 줄 · 도구별 깨어남 지연. 도는 동안 같은 PC에서 다른 빌드·테스트를 돌리지 않는다. 도구가 `PATH`에 보이지 않게 하고도 한 번 돌려 「돌리지 않음」과 종료 코드 0을 본다.
- **멈춤 규칙**: 다섯 번 가운데 세 번 이상 같은 (시험, 줄)에 「가장 큼」 표시가 붙으면, 또는 건수 줄에 한 번이라도 붙으면, 마무리하지 않고 그 시험의 `--dump-requests` 자료와 함께 사용자에게 알린다. Handicap의 기존 판정이 불일치인 실행은 기존 규칙대로 알린다. 여유(R11)는 리포트 값의 자릿수만 덮고 도구마다 다른 정의·자기 쪽에서 쓰는 시간은 덮지 않으므로, 이 규칙에 걸려 멈추는 것은 있을 수 있는 결과이고 결함의 증거가 아니다 — 걸리면 그 줄의 차이가 무엇에서 오는지(정의 · 도는 차례 · Handicap의 측정)를 가른 뒤 사용자와 다음을 정한다. 시험마다 도는 차례는 다섯 번 모두 같다(R5).
- 기존 판이 그대로인지: `just verify-measurement` 한 번(1194줄).
- 조각 C: 표본 테스트(`write_extreme_sample`)에 도구 견주기 판 표본을 더해 718px 넘침을 재고(`#[ignore]`라 직접 돌린다), 화면이 처음 그려진 직후 목업과 나란히 본다.

## 9. 마련한 도구 지우기

- 이 맥에 둔 것(2026-12-11 현재): `brew install k6`로 깐 k6 2.4.0(딸려 온 패키지 없음). oha 1.17.0은 깔았다가 2026-12-11에 `brew uninstall oha`로 지웠다. JMeter 5.6.3은 세션 임시 폴더에만 풀었다(설치 아님 — 세션이 끝나면 사라질 수 있어, 조각 B가 다시 내려받는다).
- 조각 C의 목업·라이브까지 끝나면 지운다: `brew uninstall k6` → `brew cleanup -s k6 oha`(내려받은 꾸러미) → `which k6 oha`가 비었는지 → T8의 폴더가 없는지 → 내려받은 JMeter 폴더와 압축 파일 지우기 → `~/Library/Preferences/org.apache.jmeter.plist` 지우기(J19). 지운 것을 roadmap §B 블록에 적는다.
- 조각 사이에 세션이 끊겨도 잊지 않게 세 조각의 plan 마지막 작업에 이 절을 넣는다(다음 조각이 바로 이어지면 남기고, 아니면 지운다).
