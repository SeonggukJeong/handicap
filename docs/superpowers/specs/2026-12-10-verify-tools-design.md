# verify-tools — 측정 검증: k6·oha와 같은 정답으로 견주기

- 유형: `platform`
- 날짜: 2026-12-10
- 상태: 설계(구현 전)
- 출처: roadmap §A20 순서 ④ 「k6·oha와 나란히 돌리기」. 현황판 「측정값 신뢰 묶음 (A20)」의 추천 다음.
- 사용자 결정(2026-12-10): 「견준다」는 둘이다 — (가) 숫자의 정확도, (나) 부하를 만드는 힘. 둘 다 하되 나눠서 하고, 이 문서는 (가)다. 만드는 방법은 「`handicap-verify`에 도구 견주기 판을 더한다」. US 넷 승인(「진행하자」). k6·oha는 이 맥에 깔아 쓰고 **측정이 끝나면 지운다**(「로컬에 뭐 자꾸 쌓이는 거 싫은데, 하고 측정 끝나면 깔끔하게 지우자」) — §9.
- US4의 글은 검토에서 고쳤다(§3 「US4를 고친 까닭」). **고친 글은 사용자 확인 대기.**
- 엔진·워커·컨트롤러 본체·proto·DB·UI 변화 없음. `crates/verify`, `justfile`, 문서.
- 조각은 둘, plan도 둘이다(§3.0). 조각 A = 돌리기·맞대기·`raw.json`·터미널, 조각 B = 보고서의 표 둘.
- 목업: 보고서에 새 표(도구 견주기 표 · 도구별 정의 표)가 생기므로 **조각 B의 plan을 쓰기 전에 목업을 만든다**(§7).

## 사용자 스토리 (US)

- **US1**: 도입담당이 「왜 이 도구의 숫자를 믿나」는 질문을 받았을 때 보고서 한 장을 내민다 — 성공하면 같은 시험마다 정답 서버가 기록한 값과 그 값에서 Handicap·k6·oha가 각각 얼마나 벗어났는지(요청 수, 상태 코드별 수, 응답 시간 통계)를 한 표에서 나란히 본다.
- **US2**: 도입담당이 「도구마다 응답 시간이 왜 다르게 나오나」는 질문을 받았을 때 같은 보고서를 본다 — 성공하면 도구별로 응답 시간이 어디서 어디까지인지, 그 값을 정답의 어느 구간과 맞댔는지, 각 도구의 판 번호가 적힌 표를 본다.
- **US3**: 개발자-도구가 릴리즈 전이나 엔진을 고친 뒤 견주기를 다시 돌린다 — 성공하면 `just verify-tools` 한 번으로 보고서(`report.html`)와 원자료(`raw.json`)가 나온다. k6나 oha가 깔려 있지 않으면 그 열에 「돌리지 않음」과 이유가 적히고 나머지는 끝까지 돈다.
- **US4**: 개발자-도구가 견주기 결과를 읽는다 — 성공하면 Handicap의 차이가 k6·oha 둘의 차이보다 정해 둔 여유 넘게 큰 줄이 보고서와 터미널에 따로 표시되어, 표를 줄마다 훑지 않아도 Handicap의 차이가 가장 큰 곳을 안다. Handicap 열의 「일치·불일치」 판정은 기존 허용 폭 그대로다.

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

### k6 2.4.0 · oha 1.17.0에서 실측한 것 (2026-12-10, 이 맥)

`brew install k6 oha`로 깔았다(딸려 온 패키지 없음 — 깔기 전후 `brew list --formula -1`의 차이가 `k6`·`oha` 둘). 작은 로컬 서버(빠른 응답 20ms · 헤더 10ms 뒤 본문 1MiB를 300ms에 16조각 · 늘 500)에 두 도구를 돌려 결과를 받았다. 서버·k6 스크립트·돌리는 명령은 `docs/superpowers/specs/2026-12-10-verify-tools-probe/`(`srv.py`·`s.js`·`probe.sh`)에 있고 `sh docs/superpowers/specs/2026-12-10-verify-tools-probe/probe.sh <결과 폴더>`로 다시 받는다. 받은 결과 파일은 조각 A의 plan이 `crates/verify/tests/fixtures/`에 싣는다.

| # | 실측한 것 | 명령 |
|---|---|---|
| T1 | 판 번호 출력: `k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)` · `oha 1.17.0`. | `k6 version`, `oha --version` |
| T2 | oha JSON의 시간 단위는 초다. `summary.total`은 실행 길이(초)이지 요청 수가 아니다. 요청 수는 `statusCodeDistribution`(상태 코드 글자 → 수)과 `errorDistribution`(오류 글자 → 수)에 있다. 응답 시간은 `summary.fastest`·`average`·`slowest`와 `latencyPercentiles`의 `p10`·`p25`·`p50`·`p75`·`p90`·`p95`·`p99`·`p99.9`·`p99.99`. | `oha -c 2 -z 2s -w --no-tui --output-format json <주소>` |
| T3 | oha의 요청 하나의 시간은 연결을 맺기 전(`start`)부터 본문을 끝까지 읽은 뒤(`end`)까지다 — 새 연결의 첫 요청은 연결 맺는 시간을 품는다. 헤더 10ms · 본문 300ms 조건에서 327–330ms가 나왔다. | oha 1.17.0 `src/client.rs`의 `work_http1`(`let mut start = Instant::now()`가 연결보다 앞, `let end`가 본문 읽기 고리 뒤), 위 실측 |
| T4 | oha의 「첫 바이트」(`firstBytePercentiles`·`details.firstByte`)는 **본문의 첫 조각**을 받은 때다. 같은 조건에서 31ms(헤더 10ms + 첫 조각 18.75ms)가 나왔고, 본문이 없는 응답에서는 모두 `null`이다. 응답 머리까지의 시간은 oha에 없다. | 같은 소스(`first_byte`는 `stream.frame()` 고리 안에서만 찍힌다), 위 실측 |
| T5 | oha의 백분위는 정렬한 표본의 `floor(p × n)`번 자리(0부터)의 실제 표본 값이다. `p × n`이 정수일 때 가장 가까운 순번보다 한 자리 위다. | oha 1.17.0 `src/printer.rs`의 `percentile_iter` |
| T6 | oha는 응답을 받기만 하면 성공으로 센다(모두 500인 실행의 `successRate`가 1.0). 연결을 못 맺으면 종료 코드 0에 `errorDistribution`만 차고 통계는 `null`이다. | `oha … <늘 500인 주소>`, `oha -n 4 … <닫힌 포트>` |
| T7 | oha `-z 2s -w`는 진행 중인 요청을 기다린다(`summary.total` 2.30초). `-q 50 -c 4 -z 2s`는 101건을 보냈다. `--help`는 `-q`를 「Rate limit for all」이라고 적는다 — 연결 `-c`개가 빌 때만 보내는 속도 제한이다. | 위 실행, `oha --help` |
| T8 | k6 `handleSummary(data)`의 `data.metrics.<이름>.values`: 응답 시간 통계의 열쇠는 `summaryTrendStats`에 준 이름 그대로(`min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max`·`count`)이고 단위는 ms다(표본 값은 소수 셋째 자리 = µs까지, 보간한 백분위·평균은 그 아래 자리도 있다). 카운터는 `values.count`. **한 번도 올리지 않은 카운터는 `metrics`에 열쇠가 없다.** | `k6 run --quiet --no-color <스크립트>` |
| T9 | k6 `http_req_duration`은 헤더 10ms · 본문 300ms 조건에서 328–331ms, `http_req_waiting`은 11.0–11.5ms다 — 앞의 것은 본문까지, 뒤의 것은 응답 머리의 첫 바이트까지다. `http_req_connecting`은 따로 있고 앞의 둘에 들어가지 않는다. | 같은 실행 |
| T10 | k6의 백분위는 표본 사이를 보간한 값이다(표본 14개에서 `p(90)` = 330.3548 — 어느 표본 값도 아니다). | 같은 실행 |
| T11 | k6 `constant-arrival-rate`(`rate: 50`, `duration: 2s`, `preAllocatedVUs: 4`, `maxVUs: 4`)는 101건을 보냈다. | `MODE=rate`로 같은 스크립트 |
| T12 | 두 도구 모두 연결을 VU·연결 수만큼만 맺었다(서버가 센 새 연결 수: oha `-c 2` → 2, k6 VU 2 → 2, k6 `maxVUs 4` → 4). | 실행 앞뒤로 서버의 연결 수 |
| T13 | k6 실행 플래그 `--quiet`·`--no-color`·`--no-usage-report`가 있다. `--new-machine-readable-summary`를 주면 `handleSummary` 인자의 모양이 바뀐다 — 주지 않는다. | `k6 run --help` |
| T14 | 실행 뒤 홈 폴더에 k6·oha가 만든 설정·캐시 폴더가 없다. | `~/Library/Application Support`·`~/.config`·`~/Library/Caches`·`~`의 `k6`·`oha` 폴더 유무 |

아직 실측하지 않은 것(조각 A plan에서): k6가 시간이 끝난 뒤 진행 중인 반복을 기다리는지(`gracefulStop`의 기본값과 실제 동작) · k6·oha가 정답 서버의 다섯 시험 조건에서 내는 값.

## 2. 무엇을 만드는가

`handicap-verify`에 네 번째 판 「도구 견주기」를 더한다. 이 판은 시험마다 같은 조건의 부하를 Handicap·k6·oha로 차례로 같은 정답 서버에 걸고, 도구마다 따로 남은 정답 기록에서 계산한 값과 그 도구가 보고한 값의 차이를 한 표에 나란히 적는다. Handicap은 기존 판정 그대로 판정하고, k6·oha는 차이만 적는다.

### 비목표

- 부하를 만드는 힘(같은 PC에서 낼 수 있는 최대 초당 요청 수·요청당 CPU)은 견주지 않는다 — (나)는 다음 조각이다(§5).
- k6·oha의 값에 「일치·불일치」를 붙이지 않는다. 허용 폭을 실측한 적이 없고 검증 대상도 아니다.
- 스텝이 여럿인 시험(여러 스텝·반복·분기·동시 분기·준비 스텝·리다이렉트·부하기 여러 대)은 이 판에 넣지 않는다 — oha는 주소 하나만 쏜다.
- k6·oha를 내려받거나 설치하지 않는다. 깔린 것을 찾아 쓰기만 한다.
- 커밋 게이트·CI·`just verify-measurement`·`just verify-print`에 k6·oha를 넣지 않는다.
- 전체 판·짧은 판·인쇄 판의 시험 목록, 허용 폭, **그 세 판의** 보고서 글·모양은 바꾸지 않는다. 도구 견주기 판의 보고서만 R18대로 다르다.

### 하면 안 되는 것

- Handicap의 차이가 가장 큰 줄을 숨기거나, 그 줄 때문에 시험 조건·허용 폭·표시의 여유를 바꾸지 않는다. §8의 멈춤 규칙에 걸리면 멈춰 사용자에게 알린다.
- 「차이가 가장 큼」을 「Handicap이 덜 정확하다」고 적지 않는다. 차이에는 도구마다 다른 정의(연결 시간·백분위 계산법·리포트 값의 자릿수)가 함께 들어 있다 — 표시는 볼 곳을 가리킬 뿐이다.
- 도구마다 정의가 다른 값을 같은 것처럼 적지 않는다. 정의가 다르면 정의 표에 적고, 맞댈 정답 구간을 그 정의에 맞춘다. 맞는 정답 구간이 없으면 그 칸은 「해당 없음」이다.
- 두 도구를 같은 때에 돌리지 않는다(서로의 부하가 섞인다). 앞 도구의 부하가 끝났는지 알 수 없으면 뒤 도구를 돌리지 않는다.
- 보고서·`raw.json`·터미널에 k6·oha 실행 파일의 경로, 임시 폴더의 경로, 호스트 이름, 사용자 이름을 싣지 않는다.

## 3. 정한 것 (승인 받은 것과 내가 정한 것)

승인 받은 것(사용자, 2026-12-10):

- 이번 조각은 정확도만, 부하를 만드는 힘은 뒤로.
- `handicap-verify`에 판을 더하고, 정답 계산·보고서 틀은 기존 것을 쓴다.
- US 넷(US4는 아래처럼 글을 고쳤고 확인 대기).
- k6·oha는 깔아 쓰고 측정이 끝나면 지운다.

내가 정한 것(사용자에게 보였고 반대가 없었다 — 틀리면 고친다):

- 시험은 주소 하나로 되는 다섯(R3).
- k6·oha에는 판정을 붙이지 않고, Handicap 열만 기존 허용 폭으로 판정한다.
- 차례로 돌린다.
- 도구별 정의 표와 판 번호를 보고서에 싣는다.
- 「가장 큼」 표시는 표시일 뿐 판정·종료 코드를 바꾸지 않는다.
- 명령은 `just verify-tools`.

내가 정한 것(이 문서에서 처음 적는다):

- **도는 차례를 시험마다 돌린다**(R5): 첫 시험은 Handicap → k6 → oha, 둘째는 k6 → oha → Handicap, 셋째는 oha → Handicap → k6, 넷째부터 되풀이. 늘 같은 도구가 먼저 돌면 그 자리의 영향이 한 도구에만 실린다.
- **「가장 큼」 표시의 여유**(R11): 응답 시간 줄은 `|Handicap 차이| > max(|k6 차이|, |oha 차이|) + 정답 × 0.001 + 1µs`일 때만 붙는다. 여유는 Handicap 리포트 값의 자릿수 한계로 기존 맞대기가 이미 쓰는 값이다(F17). 건수 줄은 여유 없이 `>`다.
- 도구가 `PATH`에 없으면 「돌리지 않음」이고 종료 코드에 영향이 없다. `--k6-bin`·`--oha-bin`으로 **준 경로**가 돌지 않으면 사용법 오류(종료 코드 2)다 — 이름을 대어 시킨 것을 조용히 넘기지 않는다. 도구가 깔려 있는데 그 시험을 돌리지 못했거나 결과를 읽지 못하면 「실행 실패」이고 종료 코드는 1이다(R14·R20).
- 응답 시간은 「모든 요청」 표본으로만 견준다(R9). 통과한 요청만의 표본은 도구마다 「통과」의 뜻이 달라 뺀다 — oha는 500도 성공으로 센다(T6).
- 백분위의 정답은 기존 그대로 가장 가까운 순번이다. 도구의 계산법에 맞춰 정답을 다시 계산하지 않고, 계산법이 다르다는 것을 정의 표에 적는다(T5·T10).
- oha의 「헤더까지」 칸은 모두 「해당 없음」이다(T4 — oha에는 그 값이 없다).
- 붙기 방식에서도 돌 수 있다(대상 고르기는 기존 그대로라 새로 만드는 것이 없다). `--allow-remote-controller`·`--allow-pool`과는 함께 쓸 수 없다(R2) — Handicap의 부하만 다른 PC에서 나오면 같은 조건이 아니다.
- oha에는 `--latency-correction`을 주지 않는다(R7) — 예정 시각부터 재는 값은 정답 서버가 볼 수 없는 기다림을 품는다.

### US4를 고친 까닭

처음 글은 「Handicap의 차이가 k6·oha 둘보다 모두 큰 항목 … Handicap이 뒤지는 곳을 안다」였다. 검토에서 두 가지가 드러났다. ① 여유가 없으면 응답 시간 줄 대부분에 표시가 붙는다 — Handicap의 백분위는 유효 숫자 셋의 히스토그램에서 나와 값마다 0.1%까지 다를 수 있고(F17), k6·oha는 표본을 모두 갖고 있다. ② 차이는 「측정이 틀린 정도」만이 아니라 도구마다 다른 정의를 함께 품는다(Handicap·oha는 새 연결의 첫 요청에 연결 시간이 들어가고 k6는 빠진다 — T3·T9). 그래서 표시에 여유를 두고, 글을 「뒤지는 곳」에서 「차이가 가장 큰 곳」으로 바꿨다.

### 3.0 조각

- **조각 A**: 판과 명령(R1–R4) · 부하 걸기(R5–R8) · 맞대기(R9–R13) · 도구의 상태(R14–R17) · `raw.json`(R19) · 터미널과 종료 코드(R20) · 그 밖의 플래그(R21) · 바깥에서 온 값(R22·R23) · 실측(§8). 보고서는 R18a만(도구 견주기 판이 기존 표로 Handicap 줄을 그리고, 거짓이 되는 글을 고친다).
- **조각 B**: 보고서의 표 둘과 요약 줄(R18b) · 문서 마무리(R24의 보고서 읽는 법). 시작 = 목업(§7).
- 조각 A를 master에 머지한 뒤 조각 B는 새 워크트리에서 한다(한 브랜치에 plan 둘을 두지 않는다).
- 조각 A가 끝나면 US3·US4(터미널)와 US1·US2의 자료(`raw.json`)가 있고, 조각 B가 끝나야 US1·US2가 보고서에서 보인다. 조각 사이에 릴리즈하지 않는다.

## 4. 요구사항

### 판과 명령

- **R1** `Suite`에 `Tools`를 더하고 CLI `--suite tools`로 고른다. `just verify-tools *ARGS`는 `verify-measurement`와 같은 빌드를 한 뒤 `--suite tools`로 띄우기 방식을 돌린다. 뒤에 붙인 인자는 `handicap-verify`로 넘어간다. `Suite`를 갈래로 나누는 자리(F1)마다 `Tools`의 갈래를 정한다: 허용 폭 표 = 전체 판의 표, 경계 피하기 여유 = 10ms, 판 이름 = 「도구 견주기 판」, `raw.json`의 `suite` = `"tools"`.
- **R2** `--suite tools`는 띄우기 방식과 붙기 방식 모두에서 돈다. `--allow-remote-controller` 또는 `--allow-pool`과 함께 주면 아무것도 돌리지 않고 사용법 오류(종료 코드 2)다.
- **R3** 도구 견주기 판의 시험은 다섯이고 순서는 `fixed` · `errors` · `slow_body` · `arrival` · `spread`다. 조건은 전체 판의 같은 id와 글자까지 같다(F6) — 같은 만드는 함수를 부른다. `arrival`·`slow_body`는 그러려고 함수로 떼어 낸다(F7). 떼어 낸 뒤에도 전체 판·짧은 판·인쇄 판의 시험 목록과 조건은 그대로다(기존 테스트가 지킨다, F14).
- **R4** 실행 파일은 `--k6-bin <경로>`·`--oha-bin <경로>`로 받고, 안 주면 이름 `k6`·`oha`로 `PATH`에서 찾는다. 두 플래그는 `--suite tools`가 아니면 사용법 오류다. 「쓸 수 있다」의 기준은 판 번호를 묻는 명령(k6 `version`, oha `--version`)이 10초 안에 종료 코드 0으로 끝나고 출력의 앞 4,096바이트에서 판 번호를 읽을 수 있는 것이다(R17). 준 경로가 이 기준에 못 미치면 사용법 오류(종료 코드 2)다 — 이 확인은 대상에 붙거나 컨트롤러를 띄우기 전에, run을 하나도 만들기 전에 한다. `PATH`에서 찾은 것이 못 미치거나 없으면 「돌리지 않음」이다.

### 부하를 거는 법

- **R5** 한 시험에서 세 도구는 차례로 돌고, 시작하는 도구는 시험마다 돌린다: 판 안에서 `k`번째(0부터) 시험은 `[Handicap, k6, oha]`를 `k mod 3`칸 왼쪽으로 돌린 차례다. `--only`로 하나만 돌리면 그 시험이 판에서 놓인 자리의 차례를 쓴다. 도구마다 정답 서버에 따로 등록한다: Handicap은 `<id>`(기존 그대로), k6는 `<id>-k6`, oha는 `<id>-oha`. 세 등록은 같은 동작 함수를 쓰고 순번은 등록마다 0부터다(F2). 앞 도구의 정답 기록이 정착한 뒤에(기존 `take_settled`) 다음 도구를 시작한다. 실제로 돈 차례는 `raw.json`과 보고서에 싣는다.
- **R6** 부하 조건의 대응:

  | Handicap 설정 | k6 | oha |
  |---|---|---|
  | VU `n` · `s`초 (`fixed`·`errors`·`slow_body`·`spread`) | 실행기 `constant-vus`, `vus: n`, `duration: s초`, 반복 사이 쉼 없음 | `-c n -z s초 -w` |
  | 초당 `r`회 · 슬롯 `m` · `s`초 (`arrival`) | 실행기 `constant-arrival-rate`, `rate: r`, `timeUnit: 1s`, `duration: s초`, `preAllocatedVUs: m`, `maxVUs: m` | `-q r -c m -z s초 -w` |

  세 도구 모두 `GET`, HTTP/1.1, 연결 재사용, 요청 본문·덧붙인 머리 없음, 리다이렉트 따라가지 않음이다(k6는 요청에 `redirects: 0`, oha는 기본값 0).
- **R7** oha에는 `--no-tui --output-format json`을 주고 `--latency-correction`·`--disable-keepalive`는 주지 않는다. k6에는 `--quiet --no-color --no-usage-report`를 주고 `--new-machine-readable-summary`와 응답 본문을 버리는 설정(`discardResponseBodies`)은 주지 않는다.
- **R8** k6 스크립트는 검증 도구가 만든 임시 폴더(`create_private_dir`)에 쓰고, 결과 JSON도 그 폴더에 받는다. 스크립트는 `handleSummary`로 결과를 파일에 쓰고, `summaryTrendStats`에 `min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max`·`count`를 주며, 상태 코드별 수를 세는 카운터 다섯을 둔다(`st_200`·`st_404`·`st_500`·`st_0`·`st_other`). 스크립트에 넣는 값은 정답 서버 주소·시험 id·숫자 설정뿐이고 모두 검증 도구가 만든 값이다. 임시 폴더는 판이 끝나거나 Ctrl-C로 끊겨도 지운다(띄운 컨트롤러의 임시 폴더와 같은 방식).

### 무엇을 맞대는가

- **R9** 도구마다 아래 줄을 만든다. 정답은 늘 **그 도구의 등록에 남은 기록**에서, **기존 맞대기와 같은 함수**(F8)로 센다 — Handicap 줄의 정답이 같은 보고서의 기존 줄과 다른 수가 되지 않게.

  | 줄 | 정답 | Handicap | k6 | oha |
  |---|---|---|---|---|
  | 요청 수 | 기록 수 | 리포트 `summary.count` | `http_reqs`의 `count` | `statusCodeDistribution` 값의 합 + `errorDistribution` 값의 합 |
  | 상태 코드 줄 다섯(아래) | `truth_codes`의 수 | 리포트 `status_distribution`(기존 맞대기와 같은 열쇠) | 카운터 다섯의 `count`(열쇠가 없으면 0, T8) | `statusCodeDistribution`, 「응답 없음」에는 `errorDistribution` 값의 합 |
  | 본문까지 최소·평균·p50·p90·p95·p99·최대 | `in_sample_record`인 기록의 `capped_last_us` | 「모든 요청」 표본의 본문까지 통계 | `http_req_duration`의 `min`·`avg`·`med`·`p(90)`·`p(95)`·`p(99)`·`max` | `summary`의 `fastest`·`average`·`slowest`, `latencyPercentiles`의 `p50`·`p90`·`p95`·`p99` |
  | 헤더까지 최소·평균·p50·p90·p95·p99·최대 | 같은 기록의 `head_us` | 「모든 요청」 표본의 헤더까지 통계 | `http_req_waiting`의 같은 일곱 | 해당 없음(T4) |

  상태 코드 줄은 다섯으로 정해져 있다: 「상태 코드 200」 · 「상태 코드 404」 · 「상태 코드 500」 · 「응답 없음(상태 0)」 · 「그 밖의 상태 코드」. 「그 밖」은 세 도구와 정답 모두 같은 뜻이다 — 0·200·404·500이 아닌 코드의 수를 모두 더한 값(정답은 `truth_codes`에서, Handicap은 `status_distribution`에서, oha는 `statusCodeDistribution`에서 더하고, k6는 `st_other`). k6의 카운터는 다섯이다: `st_200`·`st_404`·`st_500`·`st_0`(`status === 0` — 응답을 받지 못함)·`st_other`. 다섯 줄 가운데 정답과, 값이 있는 도구의 값이 모두 0인 줄은 만들지 않는다(돌리지 않았거나 실행 실패한 도구는 따지지 않는다). Handicap의 「그 밖」을 더할 때 `status_distribution`의 열쇠 가운데 정수가 아닌 것은 더하지 않는다(기존 줄이 그런 열쇠를 이미 불일치로 낸다). 코드마다 줄을 따로 만들지 않으므로 줄 수는 바깥에서 온 값에 달리지 않는다.

  Handicap의 「모든 요청」 표본: `errors`·`spread`는 시험 정의의 표본 목록에 `all`이 있어 그 표본의 리포트(`?sample=all`)를 읽는다. `fixed`·`slow_body`·`arrival`은 표본 목록이 기본 표본 하나뿐이고(`grep -n 'c.samples = ' crates/verify/src/cases.rs` — 이 셋에는 그 줄이 없다) 조건에 실패 응답이 없으므로 기본 표본이 곧 모든 요청이다. 이 셋에서 정답 기록에 오류 응답이 1건이라도 있으면 Handicap의 응답 시간 칸은 「해당 없음」이다(통과 표본을 모든 요청이라고 적지 않는다).

  Handicap 열의 값은 기존 맞대기가 리포트에서 읽는 것과 같은 값이어야 한다 — 같은 리포트를 다시 다른 길로 읽어 다른 수를 만들지 않는다.
- **R10** 칸의 상태는 셋뿐이다.
  - **값**: 차이 = 도구 값 − 정답 값. 응답 시간의 단위는 µs로 맞춘다(k6는 ms × 1,000, oha는 초 × 1,000,000, 반올림).
  - **해당 없음**: 그 도구에 그 정의의 값이 없다. 자리가 정해져 있다 — oha의 헤더까지 일곱 칸, R9의 「오류 응답이 있는 시험의 Handicap 응답 시간」.
  - 그 밖(있어야 할 값이 결과에 없음·`null`·유한한 수가 아님·음수)은 칸의 상태가 아니라 그 도구의 그 시험이 **「실행 실패: 결과를 읽지 못함」**이다(R14). 있어야 할 값 = R9 표에 적힌 열쇠 전부(k6의 `st_*` 카운터만 없으면 0). Handicap도 같다: 리포트에 R9의 값이 없으면 도구 견주기에서 Handicap의 그 시험은 「실행 실패: 리포트에 값이 없음」이고(기존 줄은 기존대로 그 값을 불일치로 낸다) 그 시험의 줄은 R11에서 따지지 않는다. 정답 쪽 표본이 0건이라 정답 통계가 없으면 그 줄은 만들지 않고, 그때 그 도구의 그 시험은 「실행 실패: 정답 기록에 응답이 없음」이다.
- **R11** 「Handicap의 차이가 가장 큼」 표시는 줄마다 하나다. 그 줄에서 세 도구의 칸이 모두 「값」일 때만 따진다.
  - 건수 줄(요청 수·상태 코드별 수): `|H| > |K|`이고 `|H| > |O|`.
  - 응답 시간 줄: `|H| > max(|K|, |O|) + 정답 × 0.001 + 1`(µs, 정답 = Handicap 쪽 정답 값).
  - 헤더까지 줄은 oha가 「해당 없음」이라 따지지 않는다. 한 도구라도 돌리지 않았거나 실행 실패면 그 시험의 모든 줄을 따지지 않는다.
  - 따지지 않은 줄은 「표시 없음」이 아니라 「견줄 수 없음」으로 구분해 싣는다(`raw.json`의 `handicap_largest`가 `null`). 합계를 적는 자리(R18·R20)도 따진 줄이 하나도 없으면 0이 아니라 「견줄 수 없음」이다.
- **R12** Handicap의 그 시험은 기존 맞대기(`compare_any`가 내는 줄 전부 — 건수·응답 시간·내보낸 파일 등)를 그대로 하고 기존 허용 폭(전체 판의 그 id)으로 판정한다. 도구 견주기 줄은 그 줄들에 더해지는 것이다.
- **R13** 도구가 도는 동안에도 「깨어남 지연」·「멈춤」을 잰다(F10). 값은 도구마다 따로 남긴다 — 한 도구가 돌 때만 PC가 바빴으면 그 도구의 차이만 커지기 때문이다.

### 도구의 상태

- **R14** 도구(k6·oha)의 상태:
  - 판 전체 — 「돌림(판 번호)」 또는 「돌리지 않음(이유)」. 이유: `PATH`에서 찾지 못함 / 판 번호를 읽지 못함.
  - 시험마다 — 「돌림」 · 「실행 실패(이유)」 · 「돌리지 않음(이유)」.
    - 실행 실패의 이유: 종료 코드가 0이 아님(종료 코드 숫자를 함께) / 정한 시간(시험 시간 + 기존 `RUN_EXTRA_SECS` 120초) 안에 끝나지 않아 죽임 / 결과를 읽지 못함(R10 · JSON이 아님 · 크기가 `MAX_BODY`를 넘음) / 정답 기록이 정착하지 않음 / 정답 기록에 응답이 없음.
    - 시험마다의 돌리지 않음: 앞에서 돈 것이 끝났는지 알 수 없음(R15).
  - 이유 글은 정해 둔 글과 종료 코드 숫자뿐이다. 도구가 낸 글자(표준 오류·오류 열쇠)는 보고서·`raw.json`·터미널 어디에도 싣지 않는다 — k6의 오류 글에는 스크립트의 임시 경로가 들어 있다.
- **R15** 한 도구의 실행 실패는 다른 도구와 다음 시험을 막지 않는다. Handicap의 그 시험이 실행 실패여도 k6·oha는 돈다. 예외는 「부하가 아직 돌고 있을 수 있는」 때다:
  - Handicap의 run을 멈추지 못했으면(기존 `halted`) 그 시험의 남은 도구와 뒤 시험의 모든 도구가 「돌리지 않음」이다(Handicap의 뒤 시험은 기존 그대로 「돌리지 않음」).
  - k6·oha 프로세스를 죽이지 못했거나 죽인 뒤에도 정답 기록이 정착하지 않으면 같은 식으로 그 뒤를 모두 돌리지 않는다.
  - 기존 `not_reached`(부하기가 정답 서버에 닿지 못함)는 Handicap만의 사정이다 — Handicap의 뒤 시험은 기존대로 돌리지 않고, k6·oha는 계속 돈다.
- **R16** 도구 프로세스는 검증 도구가 끝나거나 Ctrl-C를 받으면 함께 끝난다(남지 않는다). 도구의 표준 출력·표준 오류는 읽는 양에 상한을 둔다(`MAX_BODY`).
- **R17** 판 번호는 도구의 출력에서 숫자와 점으로 된 첫 `N.N.N` 꼴만 읽어 싣는다(T1 — k6는 `2.4.0`이 `go1.27.4`보다 앞에 온다). 그 밖의 글자는 싣지 않는다.

### 보고서 · `raw.json` · 터미널

- **R18a (조각 A)** 도구 견주기 판의 보고서는 기존 틀로 Handicap의 다섯 시험을 그린다. 이 판에서 거짓이 되는 글을 고친다: 판 이름, 「이 결과만으로 판단할 수 없는 것」의 「다른 도구와의 나란한 비교」(F16 — 이 판에서는 뺀다), 판마다 다른 설명 글. 조각 A의 보고서에는 「도구 견주기의 값은 `raw.json`의 `tools`에 있다」는 한 줄과 터미널 요약과 같은 도구 줄을 싣는다.
- **R18b (조각 B)** 보고서(`report.html`):
  - 맨 위 요약에 도구마다 상태(판 번호 또는 「돌리지 않음(이유)」), 「Handicap의 차이가 가장 큰 줄」의 수(또는 「견줄 수 없음」), 실행 실패한 (도구, 시험)의 수를 적는다.
  - 「도구별 응답 시간의 정의」 표(US2): 도구마다 본문까지 값이 어디서 어디까지인지, 헤더까지 값이 무엇인지(oha는 없음), 새 연결의 첫 요청에 연결 맺는 시간이 들어가는지, 백분위를 어떻게 계산하는지, 그 값을 정답의 어느 구간과 맞댔는지, 판 번호. 글은 T1–T13과 기존 문서의 Handicap 정의로만 쓴다.
  - 시험마다 「도구 견주기」 표(US1): R9의 줄마다 세 도구의 정답·값·차이, R11의 표시. 도구마다 그 실행의 요청 수·새 연결 요청 수·깨어남 지연(「PC가 바빴다」·「멈춤이 있었음」 포함, 기존 글)·돈 차례.
  - 「이 결과만으로 판단할 수 없는 것」에 적는다: 한 PC·한 번의 결과다 · 정답 서버도 같은 PC에서 돈다 · k6·oha의 차이에는 허용 폭이 없다 · 차이에는 도구마다 다른 정의가 함께 들어 있다 · 부하를 만드는 힘은 재지 않았다 · 여러 스텝 시나리오는 견주지 않았다.
  - 모양은 목업에서 정한 것을 따른다(§7). 인쇄 폭(718px)에서 넘치지 않는다.
- **R19** `raw.json`: 기존 열쇠는 그대로다. 더하는 것 —
  - 맨 위 `tools`: 도구마다 `name`·`state`(`ran`·`skipped`)·`version`·`reason`.
  - 시험마다 `tools`: `order`(돈 차례의 도구 이름 셋), `runs`(도구마다 `state`[`ran`·`failed`·`skipped`]·`reason`·`requests`·`new_conn_requests`·`wake_delay`), `rows`(줄마다 `label`·`unit`·`handicap_largest`[`true`·`false`·`null`]와 도구마다 `truth`·`measured`·`diff`·`state`[`value`·`not_applicable`]).
  - 값이 없는 자리는 `null`이다.
- **R20** 터미널: 기존 요약 줄 뒤에 도구 줄 하나(도구별 판 번호 또는 돌리지 않음 · 가장 큰 줄 수 또는 「견줄 수 없음」 · 실행 실패 수)와, 「Handicap의 차이가 가장 큰 줄」의 목록(시험 id · 줄 이름 · 세 차이, 20줄까지 — 넘으면 나머지 수)을 찍는다. 종료 코드: Handicap의 기존 판정이 모두 일치이고 실행 실패한 (도구, 시험)이 없으면 0, 아니면 1. 「돌리지 않음」과 「가장 큼」 표시는 종료 코드를 바꾸지 않는다.
- **R21** `--only <id>`·`--out`·`--dump-exports`·`--edge-margin-ms`는 이 판에서도 기존 뜻 그대로 듣는다(Handicap 쪽 일이다). `--dump-requests`는 도구마다 `requests-<id>.csv`·`requests-<id>-k6.csv`·`requests-<id>-oha.csv`를 쓴다.

### 바깥에서 온 값

- **R22** k6·oha의 결과 JSON은 바깥에서 온 값이다: 크기 상한(`MAX_BODY`) 안에서만 읽고, 수는 유한하고 0 이상인지 본 뒤에만 계산·표시하고, oha `statusCodeDistribution`의 열쇠는 100–599의 정수 글자만 받는다(그 밖의 열쇠가 하나라도 있으면 「결과를 읽지 못함」). 상태 코드 줄은 다섯으로 정해져 있어(R9) 바깥에서 온 열쇠로 줄이 늘지 않는다. 결과의 글자를 보고서·`raw.json`·터미널에 옮기는 자리는 없다.
- **R23** 검증 도구가 k6·oha에 넘기는 주소는 정답 서버의 루프백 주소뿐이다. k6에는 `--no-usage-report`를 준다(T13).

### 문서

- **R24** `docs/dev/measurement-verification.md`에 「9. 도구 견주기」 절: 쓰는 법(설치는 쓰는 사람이 한다 — `brew install k6 oha`), 무엇을 맞대는지, 도구별 정의와 그 출처(T1–T13), 보지 않는 것, 실측(§8의 결과). 조각 B에서 보고서 읽는 법을 더한다. `crates/verify/CLAUDE.md`에 새 함정 줄. roadmap §A20의 ④ 표시와 (나) 후보 줄, 새 §B 블록.

## 5. 범위 밖 · 미루는 것

- **(나) 부하를 만드는 힘** — 같은 PC에서 도구별 최대 초당 요청 수·요청당 CPU. 사용자 결정으로 다음 조각. 이 문서를 커밋할 때 roadmap §A20의 순서에 「④-나」로 적는다.
- **통과한 요청만의 응답 시간 견주기** — Handicap의 기본 표본은 통과한 요청이지만(ADR-0063) oha는 500도 성공으로 세고(T6) k6의 `expected_response`는 따로 확인하지 않았다. 조건: 세 도구의 「통과」가 같은 기록 무리를 가리키게 만들 길이 있을 때.
- **초별 값·표준편차·유지 구간** — k6·oha의 요약에 같은 것이 없다.
- **여러 스텝 시나리오** — k6는 할 수 있지만 oha가 못 해 표의 한 열이 비고, 스크립트로 시나리오를 옮기는 일이 따로 든다.
- **k6·oha의 허용 폭·판정** — 실측이 쌓이고 사용자가 원할 때.
- **도구의 계산법에 맞춘 정답 백분위**(k6식 보간·oha식 순번) — 차이에서 계산법의 몫을 떼어 보고 싶을 때.
- **Windows·Linux에서 돌려 보기** — 코드는 운영체제를 가리지 않게 쓰지만(실행 파일 이름 찾기 포함) 실측은 macOS뿐이다.
- **도구 판 번호 못박기** — 깔린 판을 쓰고 번호를 적는다. 결과 모양이 바뀐 판은 「실행 실패: 결과를 읽지 못함」으로 드러난다.

## 6. 조각 A plan에서 더 실측할 것

1. T1–T13의 명령을 다시 돌려 결과 파일을 `crates/verify/tests/fixtures/`에 싣는다(읽기 테스트의 입력). 파일에 경로·호스트 이름이 없는지 본다.
2. k6가 시간이 끝난 뒤 진행 중인 반복을 기다리는지와 그 한도(`gracefulStop`): 문서와, 응답 3초짜리 주소에 `duration: 1s`로 돌려 보낸 수·받은 수.
3. 정답 서버의 다섯 시험 조건을 손으로 한 번씩 걸어 두 도구의 요청 수가 정답 기록 수와 같은지(끝에서 끊긴 요청을 도구가 어떻게 세는지 포함). 다르면 R9의 「요청 수」 정의를 그 사실로 고치고, 고칠 수 없는 차이면 멈춰 사용자에게 알린다.

## 7. 목업 (조각 B의 plan 전)

`docs/superpowers/mockups/2026-12-10-verify-tools-report.html`을 만든다. 기존 보고서 목업(`docs/superpowers/mockups/2026-11-30-measurement-truth-report.html`)의 CSS 위에 「도구 견주기」 표와 「도구별 응답 시간의 정의」 표를 안 둘 이상으로 그린다(세 도구 × 정답·값·차이를 718px에 넣는 법이 갈린다 — 도구를 열로 / 도구를 줄로). 조각 A의 실측 `raw.json`에서 온 값과 극단값(7자리 요청 수 · 60초 응답 · 「돌리지 않음」·「실행 실패」·「해당 없음」·「견줄 수 없음」이 섞인 표)을 넣어 그린다. 사용자가 고른 안이 조각 B plan의 시각 기준이다.

## 8. 검증

- 단위 테스트(k6·oha 없이 돈다 — 커밋 게이트):
  - 결과 읽기: 실제 결과 파일(§6-1) → 기다린 값. 깨진 JSON·빠진 열쇠·`null`·유한하지 않은 수·음수·너무 큰 파일 → 「결과를 읽지 못함」. k6에 `st_404`가 없으면 0.
  - 인자·스크립트 만들기: R6·R7의 대응이 시험 다섯에서 글자까지 기다린 대로.
  - 차례: R5의 돌림이 다섯 시험·`--only`에서 기다린 대로.
  - R11의 표시: 건수·응답 시간 저마다 셋 다 있을 때(여유 바로 안·바로 밖)·하나가 해당 없음일 때·하나가 실행 실패일 때 → `true`·`false`·`null`.
  - 판 목록: 도구 견주기 판 = 다섯 id, 전체 판·짧은 판·인쇄 판은 그대로.
  - 종료 코드·요약 줄: 돌리지 않음만 있을 때 0, 실행 실패가 있을 때 1, 따진 줄이 없을 때 「견줄 수 없음」.
  - 판 번호 읽기: T1의 두 글자 → `2.4.0`·`1.17.0`, 숫자 없는 글자 → 읽지 못함.
- 가짜 도구 테스트(유닉스에서만, `sh` 스크립트를 `--k6-bin`·`--oha-bin` 자리에): 가짜 도구는 잠깐 기다렸다가 정해진 JSON을 낸다. **그 사이 테스트 자신이 정답 서버의 `<id>-k6`·`<id>-oha` 주소로 요청을 보낸다** — 그래야 「돌림」 갈래(결과 읽기 → 줄 만들기)가 끝까지 돈다. 보는 갈래: 돌림 · 종료 코드 0 아님 · 시간 넘겨 죽임(죽인 뒤 프로세스가 남지 않음) · 결과를 읽지 못함 · 정답 기록에 응답이 없음(요청을 보내지 않은 경우) · 판 번호를 읽지 못함 → 돌리지 않음 · 준 경로가 없음 → 사용법 오류 · 앞 도구를 죽이지 못한 것으로 꾸민 경우 뒤가 돌리지 않음.
- 되돌려 확인: 위 테스트 가운데 회귀를 막는다고 내세우는 것은 일부러 망가뜨려 실패하는지 본다.
- 실측(k6·oha가 깔린 이 맥, 릴리즈 빌드): `just verify-tools`를 다섯 번. 적는 것 = 번마다 Handicap 판정 · 도구별 차이 · 「가장 큼」 표시가 붙은 줄 · 도구별 깨어남 지연. 도는 동안 같은 PC에서 다른 빌드·테스트를 돌리지 않는다. `PATH`에서 k6·oha가 보이지 않게 하고도 한 번 돌려 「돌리지 않음」과 종료 코드 0을 본다.
- **멈춤 규칙**: 다섯 번 가운데 세 번 이상 같은 (시험, 줄)에 「가장 큼」 표시가 붙으면, 또는 건수 줄에 한 번이라도 붙으면, 마무리하지 않고 그 시험의 `--dump-requests` 자료와 함께 사용자에게 알린다. Handicap의 기존 판정이 불일치인 실행은 기존 규칙대로 알린다. 여유(R11)는 리포트 값의 자릿수만 덮고 도구마다 다른 정의·자기 쪽에서 쓰는 시간은 덮지 않으므로, 이 규칙에 걸려 멈추는 것은 있을 수 있는 결과이고 결함의 증거가 아니다 — 걸리면 그 줄의 차이가 무엇에서 오는지(정의 · 도는 차례 · Handicap의 측정)를 가른 뒤 사용자와 다음을 정한다. 시험마다 도는 차례는 다섯 번 모두 같다(R5).
- 기존 판이 그대로인지: `just verify-measurement` 한 번(1194줄).
- 조각 B: 표본 테스트(`write_extreme_sample`)에 도구 견주기 판 표본을 더해 718px 넘침을 재고(`#[ignore]`라 직접 돌린다), 화면이 처음 그려진 직후 목업과 나란히 본다.

## 9. 설치한 도구 지우기

- 2026-12-10에 이 맥에 `brew install k6 oha`로 k6 2.4.0·oha 1.17.0을 깔았다(딸려 온 패키지 없음).
- 조각 A의 실측(§8)과 조각 B의 목업·라이브가 끝나면 지운다: `brew uninstall k6 oha` → `brew cleanup -s k6 oha`(내려받은 꾸러미) → `which k6 oha`가 비었는지 → T14의 폴더가 없는지. 지운 것을 roadmap §B 블록에 적는다.
- 조각 사이에 세션이 끊겨도 잊지 않게 조각 A·B의 plan 마지막 작업에 이 절을 넣는다(조각 A가 끝날 때는 조각 B가 바로 이어지면 남기고, 아니면 지운다).
