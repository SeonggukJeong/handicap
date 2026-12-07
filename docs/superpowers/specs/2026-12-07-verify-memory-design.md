# verify-memory — 검증 도구: 대상이 준 줄 수만큼 불어나는 자리 막기

- 유형: `platform`
- 날짜: 2026-12-07
- 상태: 구현·리뷰·보안 리뷰·라이브 끝(2026-12-07, 코드 `40077079`..`3d834c63`, 문서 `54b7f3ef`). 판단·남은 것 → roadmap §B117. §2의 「그대로 두는 자리」에 빠진 것 둘(부하기 줄 정렬용 목록 · 회차 줄 목록)은 §B117 (2)에 적었다.
- 출처: 보안 리뷰가 두 슬라이스 연속으로 낸 지적 — roadmap §B115 (2)(「보안 리뷰 Nit을 고치지 않았다」)·§B116 (3)(리포트 초 줄). 사용자 결정(2026-12-07): 「이번에도 메모리 지적이 나왔군. 메모리 관련 문제 해결하자」 · 범위 = 「둘 + 같은 모양 훑기」 · 「측정 결과에 영향이 없고, 사람이 판단하는데 문제가 없다면 진행해도 괜찮아」.
- 앞 단계: `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`, `2026-12-05-verify-structure-design.md`, `2026-12-07-verify-timeaxis-design.md`. 그 문서들의 요구사항은 그대로다.
- 바뀌는 곳: `crates/verify`(소스·테스트), 문서. 엔진·워커·컨트롤러·proto·DB·UI 변화 없음.
- 목업: 없음. 보고서에는 지금 있는 행 모양(기대값 0인 건수 행)만 쓴다.

## 사용자 스토리 (US)

- **US1**: 개발자-도구가 `--target`으로 붙은 대상이 리포트에 줄(부하기·상태 코드·회차·초)을 아주 많이 넣어 답하는 상황에서 검증을 끝까지 돌린다 — 성공하면 검증 도구가 만드는 행 수가 대상이 준 줄 수와 무관하게 정해진 수를 넘지 않고, 그 시험은 불일치이며, 보고서에 「보이지 않은 나머지」 행이 남은 개수와 함께 한 줄로 보인다.
- **US2**: 개발자-도구가 초별 비교를 하는 시험에서 리포트의 초 줄이 정답 기록 범위 밖 초로 가득한 상황을 만난다 — 성공하면 범위 밖 줄은 읽는 중에 버려지고 줄 수만 세어지며, 리포트의 초 줄은 시험마다 한 번만 읽힌다.
- **US3**: 도입담당이 정상인 Handicap을 검증한다 — 성공하면 보고서의 행(라벨·순서·판정)이 고치기 전과 같고, 전체 판은 688 / 688이다.

## 1. 지금 상태 (확인한 사실과 그 명령)

명령은 워크트리 root에서 돌린다. 줄 번호는 master `316ace64` 기준이다.

| # | 사실 | 확인한 명령 |
|---|---|---|
| F1 | 대상의 응답 본문은 16MiB(`MAX_BODY`)에서 끊는다. | `grep -n 'pub const MAX_BODY' crates/verify/src/driver.rs` → 108 |
| F2 | `crates/verify/src`에서 JSON의 배열·객체를 꺼내는 자리는 20줄이다. §2가 그 20줄을 모두 분류한다. | `grep -n -e as_array -e as_object crates/verify/src/*.rs`(20줄) |
| F3 | 부하기 행 수는 `max(부하기 수, worker_breakdown 줄 수)`이고 그 수만큼 「요청 수」·「오류 수」 행을 각각 만든다. | `grep -n 'let n = (f.workers as usize).max' crates/verify/src/compare.rs` → 1654 |
| F4 | `status_items`는 리포트 맵의 숫자 키를 모두 행으로 만들고(정답에 없는 코드 포함), 숫자가 아닌 키도 키마다 행 하나를 만든다. 불리는 곳은 셋(run 전체·스텝별·준비 구간). | `grep -n 'let mut odd_keys' crates/verify/src/compare.rs` → 656, `grep -n 'status_items(' crates/verify/src/compare.rs` → 649(정의)·722·1497·1943 |
| F5 | 반복 회차 행과 조건 반복 종료 행은 정답의 키에 리포트의 키를 모두 더한 집합마다 행 하나를 만든다. | `grep -n 'ks.extend(sums.keys' crates/verify/src/compare.rs` → 1733·1785 |
| F6 | `report_seconds`는 `windows`의 서로 다른 `ts_second`마다 맵 항목을 만들고, 범위(정답 기록의 첫 초 − 60 … 끝 초 + 60)로 거르는 것은 그 뒤 `second_data`가 한다. 범위 밖 개수(`stray`)는 거르기 전후 맵 크기의 차, 곧 서로 다른 초의 수다. | `grep -n 'let s = m.entry(ts)' crates/verify/src/seconds.rs` → 98, `grep -n 'm.retain' crates/verify/src/compare.rs` → 921 |
| F7 | `second_data`는 시험마다 두 번 불린다 — 보고서 행(`second_items`)과 `raw.json`의 초별 값(`second_rows`, 구동부가 부른다). | `grep -n 'second_data(spec, log, reports)' crates/verify/src/compare.rs` → 1153·1207, `grep -n 'second_rows' crates/verify/src/driver.rs` → 10·1074 |
| F8 | `report_seconds`를 부르는 곳은 소스 한 곳과 테스트 다섯 줄이다. | `grep -n 'report_seconds(' crates/verify/src/*.rs crates/verify/tests/*.rs` → `compare.rs:919`, `seconds.rs:91`(정의), `seconds_test.rs:108·128·134·140·141` |
| F9 | `serde_json`은 `preserve_order` 없이 쓴다 — 객체 키는 글자 순서로 돈다. | `cargo tree --offline -p handicap-verify -e features -i serde_json` 출력의 `serde_json feature "…"` 줄은 `default`·`float_roundtrip`·`raw_value`·`std`뿐이다(`preserve_order` 없음) |
| F10 | 정답 서버는 요청의 `l=` 값을 숫자인지만 보고 기록에 싣고(`tags.l`), 기록은 2,000,000건(`RECORD_CAP`)까지 담는다. 회차별 정답 수(`loop_index_counts`)와 조건 반복의 종료 회차(`done`)는 그 값의 서로 다른 수만큼 키를 갖는다 — 요청을 보내는 것은 대상이다. | `grep -n '"l" =>' crates/verify/src/server.rs` → 138, `grep -n 'pub const RECORD_CAP' crates/verify/src/server.rs` → 168, `grep -n 'pub fn loop_index_counts' -A 5 crates/verify/src/structure.rs` → 170, `grep -n 'done.entry' crates/verify/src/compare.rs` → 1772 |
| F11 | 지금 시험이 정한 회차 범위: 횟수 반복은 `repeat: 3`, 조건 반복은 `max: 5`. | `grep -n -e 'Shape::Loop { repeat: ' -e 'Shape::LoopWhile { max: ' crates/verify/src/cases.rs` → 516·547 |
| F12 | `--dump-requests`가 쓰는 것은 정답 서버의 요청 기록(`requests-<시험>.csv`)뿐이다. 리포트 원문은 쓰지 않고 버린다. `raw.json`에는 붙기 방식일 때 `run_id`가 실린다. | `grep -n -e requests_csv -e reports.clear crates/verify/src/main.rs` → 10(use)·176·179, `grep -n 'run_id: if target.attached' crates/verify/src/driver.rs` → 1088 |
| F13 | `Item`은 `Clone, Debug`만 낸다(`PartialEq` 없음). 컨트롤러 테스트 하나도 `compare_any`·`compare_case`를 부른다. | `grep -n 'pub struct Item' -B 1 crates/verify/src/compare.rs` → 56·57, `grep -n 'use handicap_verify::compare' crates/controller/tests/measurement_truth_test.rs` → 20 |
| F14 | 범위 밖 초를 넣어 보는 테스트는 둘이다. 하나는 덧말 글자와 값을, 다른 하나는 「정답 값 = Handicap 값인데도 불일치」를 단정한다. | `grep -n 'fn stray_' crates/verify/tests/*.rs crates/controller/tests/measurement_truth_test.rs` → `compare_test.rs:2202`(`stray_report_seconds_are_counted_not_numbered`, 덧말 단정은 2218)·`2244`(`stray_second_swapped_for_a_real_one_is_mismatch`, `assert_eq!(present.truth, present.measured)`는 2251) 두 줄. `grep -n 'i64::MAX' crates/verify/tests/*.rs`로 범위 밖 초를 넣는 다른 테스트가 없는지 plan에서 다시 본다 |
| F15 | `second_rows`는 허용 폭(`Tolerances`)을 받지 않고, 비교가 「실행 실패」로 끝나는 입력에도 초별 값을 낸다(구동부는 `Compared`일 때만 부른다). `--only`는 `--help`에 보이지 않는 숨은 플래그다. | `grep -n 'pub fn second_rows' -A 4 crates/verify/src/compare.rs` → 1199, `grep -n 'only: Option<String>' -B 1 crates/verify/src/main.rs` → 50(`#[arg(long, hide = true)]`)·51 |

## 2. 훑은 결과 — 자리마다의 분류

F2의 출력에 나오는 자리를 「대상이 준 줄·키 수에 따라 검증 도구가 **행(Item)이나 맵 항목을 만드는가**」로 나눈다. 행은 메모리에 남고 `report.html`·`raw.json`에도 실린다.

**고치는 자리 (다섯)**

| 자리 | 대상이 늘릴 수 있는 것 | 지금 만드는 것 |
|---|---|---|
| A. `fanout_items` (`compare.rs:1610`) | `worker_breakdown` 줄 수 | 줄마다 행 둘 (F3) |
| B. `status_items` (`compare.rs:649`) | 상태 코드 맵의 키 수 | 키마다 행 하나 (F4) |
| C. 반복 회차 (`loop_items`, `compare.rs:1707`) | `loop_breakdown`의 서로 다른 `loop_index` 수, **그리고 대상이 보낸 요청의 서로 다른 `l=` 수**(F10) | 값마다 행 하나 (F5) |
| D. 조건 반복 종료 (`while_items`, `compare.rs:1760`) | `loop_exits.buckets`의 서로 다른 `pass` 수, 그리고 요청의 서로 다른 `l=` 수(F10) | 값마다 행 하나 (F5) |
| E. 초별 (`seconds.rs:91`, `compare.rs:902`) | `windows`의 서로 다른 `ts_second` 수 | 초마다 맵 항목 하나를 만든 뒤 버림, 시험마다 두 번 (F6·F7) |

**그대로 두는 자리와 까닭**

- 더하기·세기만 하는 자리: 응답 시간 표본 수(`compare.rs:506`), 초별 합계(`748`), 본 스텝에 섞인 준비 스텝(`1967`), 스텝 줄·노드 줄 찾기(`308`·`1258`·`1430`·`1561`·`1935`), 준비 실패 종류 맵에서 키 하나 꺼내기(`1946`), 설정 읽기(`driver.rs:644`). 결과가 숫자 하나거나 줄 하나다.
- B에 넘길 맵을 꺼내는 자리(`721`·`1496`·`1942`)와 A·C·D·E가 배열을 꺼내는 자리(`1613`·`1723`·`1779`, `seconds.rs:92`·`103`): 위 표에서 다룬다.
- 합을 내려고 만드는 맵(`sums_by_key` — C·D와 분기 결정 수 `1836`): 서로 다른 키마다 항목 하나(수십 바이트)다. 이미 메모리에 들고 있는 그 줄의 `Value`보다 작고, 입력(16MiB 이하)에 비례할 뿐이다 — 그 맵에서 **행을 만드는** 자리(C·D)만 고친다. 분기 결정 수는 이름 넷만 행으로 만들고 나머지는 한 값으로 더한다.
- 검증 도구가 만든 JSON을 다루는 자리(`report.rs:903`): 대상이 준 것이 아니다.
- 정답 기록에서 오는 다른 값: 스텝 행은 시험이 정한 스텝 목록에서 만들고(기록의 스텝 이름에서 만들지 않는다), VU 번호는 세기만 한다. 기록의 값으로 행을 만드는 것은 `l=`뿐이다(F10 → C·D).
- 범위 안 초의 상태 코드 맵(`ReportSecond.status`): 초 수는 범위로 묶이고 코드는 `u16`이라 초마다 65,536개가 끝이다. 항목 하나가 입력의 키 하나보다 작지 않지만(약 16바이트 대 최소 6바이트) 배수가 작고 행을 만들지 않는다. 이 문서는 건드리지 않는다.
- 16MiB 본문을 `serde_json::Value`로 통째로 들고 있는 것: 사용자가 범위 밖으로 정했다(「훑기 + 16MiB 본문 다루는 법까지」 안을 고르지 않음).

## 3. 접근

- **가. 자리마다 「리포트에만 있는 것은 정해진 수까지만 행으로, 나머지는 한 줄」** — 고른 것.
- **나. 대상이 준 줄 수가 상한을 넘으면 그 시험을 「실행 실패」로** — 어느 줄이 얼마나 넘쳤는지 보고서에서 사라지고, 다른 행의 판정까지 잃는다. Handicap이 줄을 지어내는 결함은 검증 도구가 **보여 줘야** 하는 것이라 버렸다.
- **다. 응답을 읽을 때 배열 길이를 미리 자르기** — 합계 행(「부하기별 합계 = 요청 수」 등)이 잘린 뒤의 합으로 바뀌어 판정이 달라진다. 버렸다.

「가」의 대가: 상한을 넘은 줄 하나하나의 값은 보고서에 없다(개수만). 검증 도구는 리포트 원문을 남기지 않는다(F12). 값을 보려면 — 붙기 방식은 `raw.json`의 `run_id`로 대상에서 리포트를 다시 받고(`GET /api/runs/{id}/report`), 띄우기 방식은 그 시험을 숨은 플래그 `--only <시험 id>`(F15)로 다시 돌려 재현한다. 리포트 원문을 파일로 남기는 기능은 넣지 않는다(§7).

## 4. 요구사항

- **R1 (공통 상한)** 상수 하나 `EXTRA_ROWS = 20`(`compare.rs`). 뜻: 「그 자리가 **기다리는 것 밖의** 줄·키를 몇 개까지 행으로 보여 주나」. A–D가 모두 이 상수를 쓴다. 「기다리는 것」은 자리마다 R3–R5가 정한다 — 대상이 늘릴 수 없는 것(시험이 정한 부하기 수·회차 범위, 정답 서버가 **내보낸** 상태 코드)이다. Handicap이 다룰 수 있는 규모의 상한이 아니다 — 기다리는 것은 수와 무관하게 모두 행이 된다.
- **R2 (나머지 행)** 한 자리에서 기다리는 것 밖의 줄·키가 `EXTRA_ROWS`를 넘으면, 넘은 개수를 값으로 하는 행 하나를 그 자리의 행들 바로 뒤에 넣는다. 기대값 0·차이 허용 0·기준 「기대값」·잰 쪽 「Handicap」(지금의 `handicap_zero`와 같은 모양)이라 늘 불일치다. 넘지 않으면 이 행은 **만들지 않는다**(US3). 라벨:
  - A: 「보이지 않은 나머지 부하기 줄」
  - B: 「<앞말>보이지 않은 나머지 상태 코드」(앞말은 `status_items`가 받은 `prefix`)
  - C: 「보이지 않은 나머지 회차」
  - D: 「보이지 않은 나머지 종료 회차」
  - C·D의 나머지에는 정답 기록 쪽 키도 들어갈 수 있다(R5). 그래도 잰 쪽은 「Handicap」으로 적는다 — 그 요청을 보낸 것이 Handicap이다.
- **R3 (A — 부하기)** 행 수를 `min(max(부하기 수, 줄 수), 부하기 수 + EXTRA_ROWS)`로 한다. 줄을 크기순으로 맞대는 순서(`worker_pair_order`)는 그대로라 보이는 것은 큰 줄부터다. 「요청 수」 묶음과 「오류 수」 묶음이 같은 수로 잘리고, 나머지 행은 「오류 수」 묶음 뒤·「부하기별 합계 = 요청 수」 앞에 하나만 넣는다(값 = 줄 수 − (부하기 수 + `EXTRA_ROWS`)). 「부하기 수」 행과 합계 행은 지금처럼 **모든 줄**로 계산한다.
- **R4 (B — 상태 코드)** 정답에 있는 코드는 모두 행으로. 리포트에만 있는 것은 「숫자 키(지금의 표시 순서 — 오름차순, 0은 맨 뒤) → 숫자가 아닌 키(맵이 도는 순서, F9)」로 이어 놓고 앞에서 `EXTRA_ROWS`개까지만 행으로 만든다. 나머지 행의 값은 「보이지 않은 서로 다른 숫자 코드 수 + 보이지 않은 숫자 아닌 키 수」다(`"200"`·`"0200"`처럼 같은 코드로 읽히는 키들은 지금처럼 한 코드로 센다). 숫자가 아닌 키를 모으는 목록은 보여 줄 만큼만 담고 나머지는 센다(키 수만큼의 목록을 만들지 않는다). 행의 순서는 지금과 같다(정답 코드와 리포트 숫자 코드가 한 순서로 섞여 나오고, 숫자가 아닌 키가 그 뒤).
- **R5 (C·D — 회차)** 기다리는 키는 시험이 정한 범위다(F11) — C: `loop_index` 0 … 횟수 − 1(횟수 반복은 `repeat`, 조건 반복은 `max`), D: 종료 회차 1 … `max`와 지금의 고정 `{1,2,3}`. 범위 안이라는 것은 「`EXTRA_ROWS`에 세지 않는다」는 뜻일 뿐이다 — 어느 쪽에도 없는 키를 행으로 새로 만들지 않는다(늘 나오는 것은 지금처럼 D의 `{1,2,3}`뿐이고, 그 밖의 범위 안 키는 정답이나 리포트에 있을 때만 행이 된다). 범위 밖의 키는 **정답 기록에서 왔든 리포트에서 왔든**(F10) 작은 값부터 `EXTRA_ROWS`개까지만 행으로 만든다. 보이는 행의 순서는 지금과 같다(키 오름차순 한 줄). 나머지 행(값 = 보이지 않은 키 수)은 그 자리의 회차 행들 바로 뒤(C: 「상한을 넘은 회차 줄」 앞, D: 「회차 칸을 넘은 종료 줄」 앞). 범위가 `loop_items`·`while_items`에 닿는 길(지금 `loop_items`는 조건 반복일 때 횟수를 받지 않는다)은 plan이 정한다 — 「회차 줄 수」 행을 조건 반복에 새로 만들지는 않는다.
- **R6 (E — 초별, 읽으면서 거르기)** `report_seconds`가 범위를 받아, 범위 밖 `ts_second`의 줄은 맵에 넣지 않고 **줄 수**만 센다. 돌려주는 것은 범위 안 초의 맵과 범위 밖 줄 수다. 범위는 지금과 같다(정답 기록의 첫 초 − `STRAY_SECS` … 끝 초 + `STRAY_SECS`). `ts_second`가 없는 줄은 지금처럼 뺀다(세지 않는다).
  - 바뀌는 뜻 하나: `stray`가 「서로 다른 초의 수」에서 「줄 수」가 된다. 서로 다른 초를 세려면 그 초들을 기억해야 해서 막으려는 것과 같은 메모리를 쓴다. `stray`가 0이 아니면 「요청이 있는 초 수」 행은 지금도 늘 불일치이므로(`2bb3f498`) 판정은 같다. 그 행의 값은 **범위 안 초 수만**으로 하고(초와 줄을 한 칸에 더하지 않는다), 범위 밖 줄 수는 덧말에만 적는다: 「정답 기록의 앞뒤 60초 밖인 리포트 초 줄 n개(초 번호는 싣지 않음)」. 두 값이 같아 보여도 불일치인 까닭을 덧말이 말한다.
- **R7 (E — 한 번만)** 구동부가 시험 하나를 비교할 때 리포트의 `windows`를 초별 맵으로 만드는 일은 한 번이다. 보고서 행과 `raw.json`의 초별 값이 같은 `SecondData`에서 나온다. 지금의 공개 함수(`compare_any`·`compare_case`·`compare_structured`·`second_rows`)는 이름·인자·결과를 그대로 둔다(테스트가 부른다). 구동부가 부르는 새 입구 하나를 더한다 — 비교 결과와 초별 값을 함께 내고, 그 안에서 `SecondData`를 한 번 만들어 두 쪽에 넘긴다. `compare_any` 쪽 셋은 그 입구와 같은 안쪽 길을 탄다(`second_data`를 부르는 자리를 따로 두지 않는다 — T5 ①이 센다). `second_rows`는 얹지 않고 따로 남는다(허용 폭을 받지 않고 「실행 실패」 입력에도 값을 낸다 — F15). 구동부는 `second_rows`·`compare_any`를 더는 부르지 않는다. 새 입구도 지금처럼 비교 결과가 `Compared`일 때만 초별 값을 낸다. 구체 모양은 plan이 정한다.
- **R8 (정상 대상에서 불변)** 지금 있는 테스트는 고치지 않고 통과한다 — `crates/verify/tests/*.rs`와 `crates/controller/tests/measurement_truth_test.rs`(F13). 고쳐야 하는 것은 셋뿐이다: ① `seconds_test.rs`의 `report_seconds` 호출 다섯 줄(F8, 인자가 바뀜) ② `compare_test.rs::stray_report_seconds_are_counted_not_numbered`(F14, R6의 덧말·값) ③ `compare_test.rs::stray_second_swapped_for_a_real_one_is_mismatch`(F14) — 지금은 「정답 12 = Handicap 11 + 범위 밖 1」이라 두 값이 같은데도 불일치임을 본다. R6 뒤에는 Handicap 값이 범위 안 초 수 11이 되므로 단정을 「정답 12 · Handicap 11 · 불일치」로 고치고, 「두 값이 같아도 불일치」는 T4의 새 테스트(리포트가 진짜 초를 모두 싣고 범위 밖 줄을 하나 더한 경우: 12 대 12, 불일치)가 맡는다. plan을 쓸 때 이 목록을 다시 확인한다(R6·R7을 적용한 뒤 빨개지는 테스트가 이 셋 밖에 있으면 멈춰 까닭을 본다).
- **R9 (문서)** `docs/dev/measurement-verification.md`: 「보이지 않은 나머지」 행 넷의 뜻(상한 20, 늘 불일치, 값을 보는 법은 §3의 두 길)을 항목 설명에 더하고, 범위 밖 초 문단(`grep -n '밖인 리포트 초' docs/dev/measurement-verification.md` → 962)을 R6대로 고친다. `crates/verify/CLAUDE.md`에 한 줄: 대상이 준 배열·키나 대상이 보낸 요청의 꼬리표로 행을 만드는 새 자리는 `EXTRA_ROWS` 규칙을 따른다.

## 5. 테스트

자리마다 (가) 상한 바로 아래·딱·하나 넘김의 행 수와 나머지 행 유무, (나) 큰 입력에서 행 수가 상한을 지키는지를 본다. 큰 입력의 크기는 「지금 코드라면 행이 그만큼 생기는」 것을 보이면 충분하다(1만 줄).

- T1 (A) 부하기 2대 · 줄 22개 → 행 묶음마다 22개, 나머지 행 없음. 줄 23개 → 묶음마다 22개 + 나머지 행(값 1). 줄 10,000개 → 묶음마다 22개 + 나머지 행(값 9,978), 「부하기 수」 행의 값 10,000, 합계 행은 10,000줄의 합.
- T2 (B) 정답 코드 `{200}` · 리포트에 숫자 코드 20개 더 → 나머지 행 없음. 21개 더 → 20개 + 나머지 행(값 1). 숫자 15개 + 숫자 아닌 키 10개 → 숫자 15개·숫자 아닌 키 5개 + 나머지 행(값 5). 앞말 「준비 」가 나머지 행 라벨에 붙는다.
- T3 (C·D) 범위 밖 회차가 리포트에만 20·21·10,000개. 범위 밖 회차가 **정답 기록에만** 21개(대상이 `l=`을 지어 보낸 경우) → 20개 + 나머지 행(값 1). 정답과 리포트에 나뉜 범위 밖 21개 → 작은 값부터 20개 + 나머지 행. 범위 안 회차는 리포트에 없어도 모두 나온다. 조건 반복(`max: 5`)에서 정답 회차 0–4는 범위 밖 수에 들지 않는다.
- T4 (E) 범위 밖 줄 10,000개(서로 다른 초) + 범위 안 줄 → 맵에는 범위 안 초만, `stray` = 10,000. 같은 범위 밖 초가 두 줄이면 `stray` = 2(줄 수). 범위의 양 끝 값은 안, 하나 밖은 밖. 「요청이 있는 초 수」 행의 값은 범위 안 초 수, 판정은 불일치, 덧말은 R6의 글자. 리포트가 진짜 초를 모두 싣고 범위 밖 줄 하나를 더하면 두 값이 같아도(12 대 12) 불일치다.
- T5 (E — 한 번만) 두 가지로 본다. ① 소스 확인(구현 뒤 실측): `grep -c -w -e second_rows -e compare_any crates/verify/src/driver.rs` → 0(지금은 3 — `use` 줄과 호출 둘. `-w`는 낱말 전체만 맞춰 새 입구 이름이 이 낱말로 시작해도 세지 않는다), `grep -c 'report_seconds(' crates/verify/src/compare.rs` → 1(지금도 1), `grep -n 'second_data(' crates/verify/src/compare.rs`에서 정의 줄을 뺀 호출이 두 줄 — 새 입구가 쓰는 한 줄과 `second_rows` 안의 한 줄(지금도 두 줄이지만 둘 다 구동부의 길에 있다). ② 새 입구가 낸 초별 값이 `second_rows`가 낸 값과 같고(`serde_json::Value`의 `==`), 보고서 행이 `compare_any`가 낸 행과 같다(`Item`에 `PartialEq`가 없고 값에 NaN이 있어(F13) `format!("{:?}")` 글자로 맞댄다). 초별 값 쪽은 서로 다른 두 길(새 입구 · 따로 남은 `second_rows`)을 맞대는 것이라 새 입구가 값을 바꾸면 빨개진다. 행 쪽은 `compare_any`가 새 입구 위에 얹히면 같은 코드라 「얹는 코드가 결과를 바꾸지 않는다」만 지킨다.
- T6 (R8) 지금 있는 테스트 무수정: `git diff --numstat <base>..HEAD -- crates/verify/tests crates/controller/tests/measurement_truth_test.rs`의 지워진 줄 수(둘째 칸)가 R8의 예외가 든 두 파일(`seconds_test.rs`·`compare_test.rs`) 밖에서는 0이고, 컨트롤러 테스트 파일은 출력에 없다. 새 테스트는 더하기만 한다.
- 새 테스트마다 「되돌려 확인」: 상한 코드를 잠깐 빼면 그 테스트가 빨갛게 되는 것을 구현 때 보인다.

## 6. 라이브 검증

- `just verify-measurement`(전체 판) → 688 / 688. 짧은 판(`just verify-measurement --suite short`, `docs/dev/measurement-verification.md`의 사용법 절) → 고치기 전과 같은 「일치 n / n」.
- 고치기 전 master 바이너리와 고친 바이너리로 전체 판을 한 번씩 돌려, 두 `raw.json`에서 시험마다의 행 `label`·`section` 목록(순서 포함)이 같은지 맞댄다(값은 실행마다 달라 맞대지 않는다). 이것이 US3의 증거다. 판정(`verdict`)은 함께 뽑아 보되, 라벨이 같은데 판정만 다른 행이 있으면 알려진 흔들림(§B114 (0) `arrival` p99, §B116의 초별 p99)인지 그 시험을 `--only`로 다시 돌려 가리고, 결과를 덮지 않고 build-log에 적는다. 맞대는 스크립트는 스크래치에 두고 명령을 build-log에 남긴다.
- 메모리 실측(E, 기록용 — 합격 기준은 T4): 범위 밖 서로 다른 초 80만 줄짜리 리포트 `Value`를 먼저 만든 뒤, 초별 맵을 만드는 호출 **앞뒤만** 세는 할당 계수기(스크래치 프로그램의 전역 할당자)로 그 호출이 잡은 최대 바이트를 고치기 전후로 적는다. JSON을 읽는 메모리는 두 쪽이 같아 재지 않는다.

## 7. 하지 않는 것

- 16MiB 본문을 `Value`로 통째로 드는 구조 바꾸기(§2).
- `MAX_BODY` 값 바꾸기.
- 리포트 원문을 파일로 남기기(`--dump-requests`에 더하기 포함): 원문에는 절대 시각·run id 같은 식별 값이 들어 있어 `crates/verify/CLAUDE.md`의 「보고서에 식별 값 금지」와 부딪친다. 필요해지면 따로 정한다.
- 정답 서버 기록 수(`RECORD_CAP`) 바꾸기.
- 범위 안 초의 상태 코드 맵 줄이기(§2).
- `compare.rs` 구조 경로를 모듈로 떼기(§B115 (3)) — 이 슬라이스는 줄을 더 늘리지만 떼는 일은 따로 한다.
- 조각 B(`steady`·`over60`) — 이 슬라이스 뒤에 한다. 조각 B가 새로 만드는 행 자리는 R9의 규칙을 따른다.

## 8. 판단과 남는 것

- `EXTRA_ROWS = 20`은 실측이 아니라 고른 값이다. 통과하는 실행에는 리포트에만 있는 0이 아닌 줄이 없으므로(있으면 그 행이 불일치) 통과 실행은 이 값에 닿지 않는다. 값이 0인 리포트-전용 키가 통과 실행에 있을 수는 있다 — §6의 「행 라벨 목록 맞대기」가 688행 전부에서 그런 일이 없음을 확인한다. 맞대기가 다르면 멈춰 사용자에게 보고한다.
- 나머지 행 때문에, 줄을 21개 넘게 지어낸 실행의 「일치 n / 전체 m」에서 m이 지금보다 작아진다.
- **통과에서 실패로 바뀌는 경우가 하나 있다**: B·C·D에서 기다리는 것 밖의 키가 21개 넘게 있는데 그 값이 모두 0인 리포트는 지금 통과하고(그 행들이 0 대 0으로 일치) 고친 뒤에는 나머지 행 때문에 불일치다. 정상 Handicap은 0인 키를 그렇게 내지 않으므로 US3에는 닿지 않는다(§6의 라벨 맞대기가 확인). A에는 없다(「부하기 수」 행이 이미 불일치).
- 보이지 않은 줄의 값을 검증 도구 산출물만으로는 볼 수 없다(§3). 사용자 조건 「사람이 판단하는데 문제가 없다면」에 대한 답: 판정(불일치)과 남은 개수는 보고서에 있고, 값은 대상에서 다시 받거나 다시 돌려야 한다.
