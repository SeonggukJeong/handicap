# verify-structure 조각 B 구현 계획 — 리다이렉트 · 부하기 여러 대 · 「돌리지 않음」

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`에 시험 셋(`redirect`·`fanout_vu`·`fanout_rate`)을 더해 리다이렉트를 따라간 요청의 건수와, 부하기 여러 대로 나눈 run의 합계·부하기별 건수를 정답 서버 기록과 맞댄다. 돌릴 수 없는 대상에서는 그 시험을 「돌리지 않음」으로 적는다. 짧은 판에 `fanout_vu`를 더한다.

**Architecture:** 정답 서버 동작에 `Location` 헤더를 더한다. 시험 정의(`cases.rs`)가 「따라가서 닿는 스텝」·부하기 구성(`Fanout`)·사전 조건(`Prep`)을 준다. `structure.rs`에 부하기 구간 규칙과 반복 번호 검사를 순수 함수로 더하고, `compare_structured`가 그 값으로 「구조」 행을 만든다. `CaseOutcome`에 `Skipped`를 더해 보고서·`raw.json`·종료 코드가 판정과 따로 다룬다. 구동부(`driver.rs`)는 시험 앞에 사전 조건을 보고(돌리지 않음 / 설정 넣기), 시험 뒤에 설정을 되돌린다.

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json. `handicap-*`·`hyper`·`hdrhistogram` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-05-verify-structure-design.md`(US 블록·R 번호의 원천, 이 plan은 §3.0의 조각 B — R17·R18·R21·R22·R23·R25·§5·§7·§8의 조각 B 부분). 시각 기준: `docs/superpowers/mockups/2026-12-05-verify-structure-report.html`의 「시험별 요약」(`.chip.skip`·`.note`)과 16번 표 — 그 CSS·마크업이 기준이다(참고용이 아니다). 기준은 마크업과 CSS다. 목업과 글자·순서가 다른 곳은 다섯이다: ① 부하기별 행의 「VU 4개 묶음」 덧말 없음 ② 기대값과 맞대는 행의 모양(①②는 spec §5의 (조각 B) 불릿 둘째) ③ `.note` 문단의 글(목업은 한 문장, 여기서는 `{번호}번: {사유}.` 꼴 — 「공통 낱말」) ④ 시험 순서(목업은 `fanout_vu`가 16번, 여기서는 묶음의 맨 뒤 — spec R18) ⑤ `fanout_vu`의 조건 글(스텝 셋 — spec §3.3).

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). 부하기 구간 규칙은 `crates/verify` 안에 따로 구현한다(컨트롤러의 `shard_split`을 부르지 않는다).
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다.
- 이미 있는 시험 14개(`fixed`·`mixed`·`errors`·`slow_body`·`arrival`·`submilli`·`timeout`·`conn_close`·`steps`·`loop`·`loop_while`·`branch`·`parallel`·`setup`)의 주소·항목·라벨·항목 순서·허용 폭은 바뀌지 않는다. 기존 테스트의 기대값은 고치지 않는다. 허용하는 변화는 넷뿐이다: ① 구조체 리터럴에 새 칸 채우기 ② `match`에 `CaseOutcome::Skipped` 갈래 더하기 ③ 묶음에 든 시험 목록·개수를 단언하는 줄(Task 5가 찾는 명령을 적은 곳) ④ `run_count_items`를 부르는 꼴(Task 3).
- 건수 항목의 허용 폭은 0이다. 구현·실측에서 건수가 어긋나거나 응답 시간이 허용 폭을 넘으면 **허용 폭을 넓히거나 시험 조건을 바꿔 덮지 말고 멈춰서** 재현 명령·`--dump-requests` 결과와 함께 사용자에게 보고한다(spec R17·R18·R20).
- 설정을 바꾸는 호출(`PUT`·`DELETE /api/settings/…`)은 띄우기 방식(`Target::attached`가 거짓)에서만 보낸다. 붙기 방식에서는 어떤 경우에도 보내지 않는다(spec R18·§7).
- 보고서·`raw.json`에 호스트 이름·사용자 이름·IP·파일 경로를 넣지 않는다. 대상이 준 글자를 사유에 싣지 않는다(사유는 이 plan의 고정 글자와 숫자뿐). `Location` 값은 코드에 박힌 경로에 정수 꼬리표를 다시 적은 것뿐이다(spec §7).
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」. 「돌리지 않음」은 판정이 아니다. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.
- 테스트의 ULID는 `I`·`L`·`O`·`U`가 없는 26자.
- roadmap §B114 (3)의 「`compare.rs` 구조 경로를 모듈로 떼기」는 이 plan에서 하지 않는다(private 도우미 열몇 개의 공개 범위를 함께 바꿔야 해서 기능 변경과 섞지 않는다 — 마무리 때 §B에 그대로 남긴다).

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 이미 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-structure-b`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋 전에 `cargo fmt --all`**(단독 호출). 이 plan의 코드 조각은 rustfmt를 거치지 않은 글이다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `git add <경로들>`(단독 호출) → `git diff --cached --name-only`(단독 호출) → `git commit -F <파일>`(단독 호출, FOREGROUND, timeout 600000) → `git log -1 --oneline`(단독 호출). `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 수 분 걸리고, 그동안 다른 `cargo`를 돌리지 않는다.
- **커밋 전에 `cargo build -p handicap-worker`를 끝내 둔다**(게이트의 e2e가 워커 바이너리를 쓴다).
- **게이트 출력 판정**은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인(teeth check)은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).
- 새 주석으로 이상한 동작을 설명하고 넘어가지 않는다 — 코드로 고치거나, 못 고치면 보고에 적는다.

## Review Focus

1. 붙기 방식에서 설정 변경 호출이 한 번도 나가지 않는다 — `fanout_vu`는 대상에 닿기 전에 「돌리지 않음」이 된다(Task 5 `attached_short_suite_skips_fanout_vu`가 가짜 대상이 받은 `/api/settings` 요청 수 0을 단언).
2. 설정을 넣지 못했거나 본 일이 실패해도 되돌리기를 시도하고, 되돌리지 못하면 그 사실이 결과에 남는다(Task 5 `with_setting_*` 다섯, `setting_failure_table`).
3. 리포트에 `worker_breakdown`이 통째로 없으면(부하기가 한 대로 돈 경우) 부하기 행을 건너뛰지 않고 「불일치」(값 없음)로 낸다(Task 3 `fanout_without_breakdown_is_mismatch`).
4. 「돌리지 않음」은 종료 코드·판정 상자 색·판정한 항목 수를 바꾸지 않고, 돌리지 않은 시험만 있는 보고서가 「확인된 것」을 말하지 않는다(Task 4 `skipped_*`).
5. `hop`은 갔는데 `land`가 오지 않은 실행이 하나라도 있으면 「정답 서버가 받은 요청 수(리다이렉트 포함)」가 「불일치」다(Task 3 `redirect_missing_land_is_mismatch`).

## 파일 구조

```
crates/verify/src/server.rs      Behavior.location, 응답에 Location 헤더
crates/verify/src/cases.rs       StepDef.followed, Shape::Redirect, Fanout, Prep, 시험 셋, piece_b_cases, 묶음
crates/verify/src/structure.rs   shard_ranges·by_range·out_of_range·iter_duplicates·iter_holes_before_tail, 기대 순서(Redirect)
crates/verify/src/compare.rs     CaseOutcome::Skipped, run_count_items(센 기록·답한 기록), redirect·fanout 행
crates/verify/src/report.rs      「돌리지 않음」 칩·사유, 정의 둘, 범위 글, raw.json
crates/verify/src/main.rs        한 줄 요약, 종료 코드, 붙기 방식 안내의 개수
crates/verify/src/driver.rs      Target.pool, precheck, with_setting, 묶음 돌리기의 갈래
crates/verify/src/tolerance.rs   새 시험 줄(Task 6에서 실측값)
crates/verify/tests/*.rs         server_test·cases_test·structure_test·compare_structured_test·report_test·driver_test·cli_test
crates/controller/tests/measurement_truth_test.rs   짧은 판 fanout_vu + YAML이 엔진에서 읽히는지 + 설정이 되돌려졌는지
scripts/measurement-tolerances.py                   돌리지 않은 시험 건너뛰기, --short에 fanout_vu(Task 6)
docs/dev/measurement-verification.md                시험·허용 폭 근거(Task 6)
```

### 공통 낱말 (코드·보고서 글자, byte-exact — brief마다 이 절을 그대로 붙인다)

시험:

| id | title | condition |
|---|---|---|
| `redirect` | `리다이렉트` | `302로 다른 주소를 알려 주고(hop) 그 주소가 10ms 뒤 200(land) · VU 5 · 10초` |
| `fanout_vu` | `부하기 3대(VU 고정)` | `스텝 a 5ms → b 20ms → c 40ms · VU {vus} · 부하기당 VU {cap} · {secs}초` |
| `fanout_rate` | `부하기 2대(도착률)` | `10ms 고정 · 초당 200회 · 슬롯 20 · 부하기 2대 · 20초` |

스텝 id: 첫째 스텝 `01HX0000000000000000000011`, 둘째 `…12`, 셋째 `…13`(조각 A와 같은 값을 시험마다 다시 쓴다). `redirect`의 `land`는 시나리오에 없으므로 id가 빈 글자다.

「구조」 라벨: `정답 서버가 받은 요청 수(리다이렉트 포함)` · `부하기 수` · `VU 번호 수` · `범위 밖 VU 번호의 요청` · `부하기별 요청 수 ①`(②, ③ …) · `부하기별 오류 수 ①`(②, ③ …) · `부하기별 합계 = 요청 수` · `반복 번호 겹침` · `run 끝이 아닌 자리의 빠진 반복 번호`.

「run 전체」에 더하는 라벨(기존 글자 그대로): `보내지 못한 도착` · `초당 요청 수`.

덧말(`Item.note`): `위쪽은 판정하지 않음(리다이렉트 응답을 받고 다시 보내는 시간 포함)`.

「돌리지 않음」 사유(`CaseOutcome::Skipped`):
- `SKIP_ATTACHED` = `대상 Handicap의 설정(부하기당 VU 수)을 바꿔야 하므로 검증 도구가 직접 띄운 Handicap에서만 돌린다`
- `SKIP_POOL` = `풀 모드 대상은 붙어 있는 부하기를 모두 쓰므로 부하기 수를 시험이 정할 수 없다`
- 부하기 수 상한: `대상 설정(열린 루프 워커 수 상한 {값})이 부하기 {n}대를 허용하지 않는다`

「실행 실패」 사유(`CaseOutcome::ExecFailed`):
- `SETTINGS_READ_FAILED` = `대상의 설정을 읽지 못함`
- `SETTING_PUT_FAILED` = `대상의 설정을 바꾸지 못함`
- `SETTING_RESTORE_FAILED` = `바꾼 설정을 되돌리지 못함`
- `SETTING_DIRTY_REASON` = `앞 시험이 바꾼 설정을 되돌리지 못해 돌리지 않음`

보고서 글:
- 칩: `<span class="chip skip">돌리지 않음</span>`
- 요약 표 아래: `<p class="note">「돌리지 않음」은 판정이 아니다. {번호}번: {사유}.</p>`(돌리지 않은 시험이 여럿이면 `{번호}번: {사유}.`를 빈칸 하나로 잇는다)
- 상세: `<p class="note">돌리지 않은 이유: {사유}</p>`
- 판정 상자 큰 글자 끝: ` · 돌리지 않음 {n}건`
- 터미널 한 줄 요약 끝: `, 돌리지 않음 {n}건`
- 정의 `리다이렉트`: `리다이렉트 응답(302)을 받으면 Handicap은 알려 준 주소로 다시 보내고, 그 스텝 실행 하나를 요청 하나로 센다. 정답 서버는 처음 요청과 다시 보낸 요청을 따로 받으므로 두 번 받는다. 그래서 「요청 수」는 정답 서버가 처음 주소로 받은 요청 수와 맞대고, 상태 코드·오류 수·응답 시간은 다시 보낸 요청의 기록과 맞댄다. 「정답 서버가 받은 요청 수(리다이렉트 포함)」는 정답 서버가 받은 모든 요청 수를 기대값(처음 주소로 받은 요청 수의 두 배)과 맞대는 검사이며 Handicap 값은 쓰지 않는다. 응답 시간은 Handicap 값에 처음 요청이 오가는 시간이 더 들어 있어 아래쪽만 판정한다.`
- 정의 `부하기별 건수`: `부하기 여러 대로 나눈 run에서 Handicap은 VU 번호(도착률 run은 슬롯 번호)를 0부터 이어진 구간으로 부하기에 나눈다. 정답 서버는 요청 주소에 실려 온 VU 번호로 요청을 같은 구간에 묶어 구간별 요청 수·오류 수를 센다. 리포트의 부하기 이름은 무작위 글자이므로 두 쪽을 각각 요청 수가 큰 것부터(같으면 오류 수가 큰 것부터) 늘어놓아 차례대로 맞댄다(①이 가장 큰 쪽이고, 같은 번호의 요청 수 행과 오류 수 행은 같은 부하기다). 이 행들이 확인하는 것은 부하기별 합의 묶음이 같다는 것까지이다. 크기가 같은 두 구간이 서로 바뀐 것과 VU 하나가 자기 구간보다 VU가 하나 적은 구간으로 옮겨 간 것은 이 행으로 보이지 않으며, 「VU 번호 겹침」·「VU 번호 수」·「범위 밖 VU 번호의 요청」이 그것을 본다. 구간 규칙은 검증 도구가 따로 구현한 것이다. 도착률 run의 반복 번호는 부하기마다 따로 센 도착 순번이어서, 구간마다 같은 번호가 두 번 오지 않았는지와 run 끝이 아닌 자리에 빠진 번호가 없는지를 본다. 뒤쪽 검사는 도착이 실행 순서를 받기까지 걸린 시간이 100ms보다 짧다고 가정하므로, PC가 바빴다고 표시된 시험에서 이 행이 어긋났다면 그 표시를 먼저 본다.`
- 범위 글(부하기 여러 대 시험이 하나라도 판정까지 갔을 때 「결과 해석의 범위와 한계」 끝에 한 줄): `부하기 여러 대 시험의 부하기는 모두 이 PC에서 도는 프로세스이다. 부하기가 다른 PC에 있을 때의 합산은 이 검사의 범위 밖이다.`
- 「확인된 것」 끝에 붙이는 문장: 부하기 여러 대 — ` 부하기 여러 대로 나눈 run에서도 합계와 부하기별 건수가 정답 서버 기록과 맞는다.` / 리다이렉트 — ` 리다이렉트를 따라간 요청은 한 건으로 센다.`

---

## Task 1: 정답 서버의 `Location`과 시험 정의 셋

spec R3(`Location`)·R17·R18의 시험 조건, §3.3 표의 B 줄, §7.

**Files:**
- Test: `crates/verify/tests/server_test.rs`, `crates/verify/tests/cases_test.rs`, `crates/controller/tests/measurement_truth_test.rs`(`structure_yaml_parses_in_engine`만)
- Modify: `crates/verify/src/server.rs`, `crates/verify/src/cases.rs`

**Interfaces:**
- Produces(`server.rs`): `Behavior.location: Option<String>` — `Some`이면 응답 머리에 `Location: <값>\r\n`을 더한다. 본문은 지금 규칙 그대로(`body_bytes` 0이면 `Content-Length: 0`).
- Produces(`cases.rs`):
  ```rust
  pub struct StepDef { /* 기존 */ pub followed: bool }   // 리다이렉트를 따라가서만 닿는 스텝(시나리오·리포트에 없음)
  pub enum Shape { /* 기존 */ Redirect }
  #[derive(Clone, Copy, PartialEq, Eq, Debug)]
  pub struct Fanout { pub workers: u32, pub total: u32, pub by_rate: bool }  // total = VU 수(by_rate면 슬롯 수)
  pub struct Structure { /* 기존 */ pub fanout: Option<Fanout> }
  #[derive(Clone, Copy, PartialEq, Eq, Debug)]
  pub enum Prep { None, CapacityVus(u32), OpenWorkers(u32) }
  pub struct CaseSpec { /* 기존 */ pub prep: Prep }
  pub fn redirect_case() -> CaseSpec;
  pub fn fanout_vu_case(vus: u32, cap: u32, secs: u64) -> CaseSpec;   // workers = vus.div_ceil(cap)
  pub fn fanout_rate_case() -> CaseSpec;
  /// 조각 B의 시험 셋(전체 판 조건). 순서 = redirect, fanout_rate, fanout_vu(10, 4, 20) — 설정을 바꾸는 시험이 맨 뒤.
  pub fn piece_b_cases() -> Vec<CaseSpec>;
  ```
  이 task에서는 `suite()`에 넣지 않는다(Task 5).

시험 정의(값은 「공통 낱말」과 spec §3.3):

| 시험 | 구조 | 동작 | profile | 그 밖 |
|---|---|---|---|---|
| `redirect` | `Shape::Redirect`, 스텝 `hop`(id …11), `land`(id 빈 글자, `followed`) | `hop`: `v`·`i`가 둘 다 있으면 지연 0 · 302 · `location = Some(format!("/t/redirect/land?v={v}&i={i}"))`, 하나라도 없으면 404. `land`: 10ms 200 | `closed_loop(5, 10)` | `latency = LatencyMode::LowerOnly`, `prep = Prep::None`, `fanout = None` |
| `fanout_vu` | `Shape::Steps`, 스텝 `a`·`b`·`c`(id …11·…12·…13) | `a` 5ms, `b` 20ms, `c` 40ms, 모두 200 | `closed_loop(vus, secs)` | `prep = Prep::CapacityVus(cap)`, `fanout = Some(Fanout { workers: vus.div_ceil(cap), total: vus, by_rate: false })` |
| `fanout_rate` | `Shape::Steps`, 스텝 `a`(id …11) | 10ms 200 | `open_loop(200, 20)`에 `"worker_count": 2`를 더한 값 | `check_dropped = true`, `check_rate = true`, `prep = Prep::OpenWorkers(2)`, `fanout = Some(Fanout { workers: 2, total: 20, by_rate: true })` |

시나리오 YAML: `Shape::Redirect`는 `followed`가 아닌 스텝만 `Shape::Steps`와 같은 꼴로 쓴다(`land`는 YAML에 없다). 주소는 조각 A의 규칙 그대로 `http://{addr}/t/{시험}/{스텝}?v=${vu_id}&i=${iter_id}`.

- [ ] **Step 1: 테스트를 쓴다(먼저)**

`server_test.rs`:
- 도우미 `behavior()`와 그 파일의 `Behavior { … }` 리터럴에 `location: None`을 채운다.
- `location_header_is_sent`: 동작 `Behavior { status: 302, location: Some("/t/x/land?v=3&i=7".into()), ..behavior() }`를 등록하고 raw TCP로 `GET /t/x/hop?v=3&i=7`을 보낸다. 응답 머리 글자에 `HTTP/1.1 302 `와 `\r\nLocation: /t/x/land?v=3&i=7\r\n`와 `Content-Length: 0`이 있다. 기록 1건의 `status`가 302, `ending`이 `Responded`.
- `no_location_header_by_default`: `behavior()`(200) 응답 머리에 `Location`이 없다.

`cases_test.rs`:
- `piece_b_ids_and_shapes`: `piece_b_cases()`의 id가 `["redirect", "fanout_rate", "fanout_vu"]`. `redirect`의 `shape == Shape::Redirect`, 스텝 이름 `["hop", "land"]`, `land.followed`만 참, `latency == LatencyMode::LowerOnly`. `fanout_vu`의 `fanout == Some(Fanout { workers: 3, total: 10, by_rate: false })`, `prep == Prep::CapacityVus(4)`, `profile["vus"] == 10`. `fanout_rate`의 `fanout == Some(Fanout { workers: 2, total: 20, by_rate: true })`, `prep == Prep::OpenWorkers(2)`, `profile["worker_count"] == 2`, `profile["target_rps"] == 200`, `profile["max_in_flight"] == 20`, `check_dropped`·`check_rate` 참. 기존 14개 시험은 `prep == Prep::None`이고 `structure`가 있으면 `fanout == None`·모든 스텝 `followed == false`.
- `piece_b_conditions`: 세 시험의 `title`·`condition`이 「공통 낱말」 표 글자와 같다(`fanout_vu`는 `스텝 a 5ms → b 20ms → c 40ms · VU 10 · 부하기당 VU 4 · 20초`). `fanout_vu_case(5, 2, 3)`의 condition은 `… · VU 5 · 부하기당 VU 2 · 3초`이고 `fanout.workers == 3`.
- `redirect_yaml_has_only_hop`: `scenario_yaml(&redirect_case(), addr(), "S")`에 `/t/redirect/hop?v=${vu_id}&i=${iter_id}`가 있고 `land`라는 글자가 없다.
- `piece_b_behaviors`: 기존 도우미 `req(step, step_seq, v, i, l)`로 — `redirect`의 `hop`(v 3, i 7): `status == 302`, `head_delay == 0`, `location == Some("/t/redirect/land?v=3&i=7")`. `hop`에 `v`가 없는 `Req`(직접 리터럴로 `v: None`): `status == 404`, `location == None`. `land`: 200 · 10ms · `location == None`. `fanout_vu`의 `a`·`b`·`c`: 200 · 5·20·40ms. `fanout_rate`의 `a`: 200 · 10ms. 세 시험 모두 모르는 스텝 이름은 404.
- 기존 `every_step_url_carries_v_and_i`가 `structure_cases()`만 돈다면 `piece_b_cases()`도 돌게 넓힌다 — `followed` 스텝은 YAML에 없으니 건너뛴다.

`measurement_truth_test.rs`의 `structure_yaml_parses_in_engine`: 루프를 `structure_cases().into_iter().chain(piece_b_cases())`로.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test cases_test piece_b_ids_and_shapes`
Expected: 컴파일 실패(`piece_b_cases`가 없다).

- [ ] **Step 3: 구현한다** — `server.rs`의 `Behavior`에 칸을 더하고 `respond`의 두 머리 만들기(JSON 갈래·보통 갈래) 모두에서 `location`이 `Some`이면 `Location:` 줄을 쓴다. `cases.rs`의 `plain()`·`slow_body` 리터럴·`def()`·기존 `Structure { … }` 리터럴·`base()`에 새 칸의 기본값(`location: None`·`followed: false`·`fanout: None`·`prep: Prep::None`)을 채우고, 위 표대로 시험 셋과 `piece_b_cases`를 더한다. `structure_yaml`의 `match`에 `Shape::Redirect` 갈래를 더한다. 다른 파일(`structure.rs`의 `expected_order`, `compare.rs`의 `structure_items`)의 `match s.shape`가 컴파일되도록 `Shape::Redirect` 갈래를 넣되 이 task에서는 `Shape::Steps`와 같은 동작으로 둔다(Task 2·3이 채운다).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Run: `cargo nextest run -p handicap-controller --test measurement_truth_test structure_yaml_parses_in_engine`
Expected: 모두 통과.

- [ ] **Step 5: 커밋** — `git add crates/verify crates/controller/tests/measurement_truth_test.rs`. 첫 줄: `feat(verify): 정답 서버 Location 헤더와 조각 B 시험 정의 셋 (verify-structure B1)`

---

## Task 2: 기록만으로 부하기 구간과 반복 번호를 센다 — `structure.rs`

spec R17의 순서, R18의 구간 규칙·반복 번호 두 행, §8 「부하기 구간 규칙(손 계산 표)」.

**Files:**
- Test: `crates/verify/tests/structure_test.rs`
- Modify: `crates/verify/src/structure.rs`

**Interfaces:**
- Consumes: Task 1의 `Shape::Redirect`, `StepDef.followed`, `piece_b_cases()`.
- Produces:
  ```rust
  /// 번호 0..total을 n대에 이어진 구간으로 나눈다: 몫 total / n, 앞쪽 total % n대가 하나씩 더.
  /// 돌려주는 값은 (시작 번호, 개수)이고 길이는 n. n이 0이면 빈 벡터.
  pub fn shard_ranges(total: u32, n: u32) -> Vec<(u32, u32)>;
  /// 구간마다 v가 그 구간에 든 기록(순번 순서). v가 없거나 어느 구간에도 들지 않는 기록은 빠진다.
  pub fn by_range<'a>(records: &[&'a Record], ranges: &[(u32, u32)]) -> Vec<Vec<&'a Record>>;
  /// v가 total 이상인 기록 수.
  pub fn out_of_range(records: &[&Record], total: u32) -> u64;
  /// 같은 i가 둘 이상인 i의 수.
  pub fn iter_duplicates(records: &[&Record]) -> u64;
  /// 가장 큰 i를 M이라 할 때 0..=M 가운데 기록에 없는 k로서 k + slots <= M인 것의 수. 기록에 i가 하나도 없으면 0.
  pub fn iter_holes_before_tail(records: &[&Record], slots: u32) -> u64;
  ```
  `expected_order`의 `Shape::Redirect`는 `[("hop", None), ("land", None)]`.

- [ ] **Step 1: 테스트를 쓴다(먼저)** — `structure_test.rs`에(기존 도우미 `rec`·`log`·`refs`·`order_count`를 쓴다. `structure(id)` 도우미가 `structure_cases()`만 찾으면 `piece_b_cases()`도 찾게 넓힌다):

```rust
#[test]
fn shard_ranges_hand_table() {
    assert_eq!(shard_ranges(10, 3), [(0, 4), (4, 3), (7, 3)]);
    assert_eq!(shard_ranges(5, 3), [(0, 2), (2, 2), (4, 1)]);
    assert_eq!(shard_ranges(20, 2), [(0, 10), (10, 10)]);
    assert_eq!(shard_ranges(7, 3), [(0, 3), (3, 2), (5, 2)]);
    assert_eq!(shard_ranges(2, 3), [(0, 1), (1, 1), (2, 0)]);
    assert_eq!(shard_ranges(4, 1), [(0, 4)]);
    assert!(shard_ranges(4, 0).is_empty());
}
```

- `by_range_groups_by_v`: `v`가 0·3·4·9·12이고 하나는 `v`가 없는 기록 여섯을 `shard_ranges(10, 3)`으로 묶으면 길이가 `[2, 1, 1]`(v 12와 v 없는 기록은 빠진다).
- `out_of_range_counts`: 같은 기록에서 `out_of_range(.., 10) == 1`, `out_of_range(.., 13) == 0`.
- `iter_duplicates_counts_numbers_not_records`: `i`가 `[0, 1, 1, 1, 2, 3, 3]`이면 2.
- `iter_holes_before_tail_cases`: `i`가 `0..=20`에서 5와 19가 빠졌을 때 `slots` 3이면 1(5만 — 19 + 3 > 20), `slots` 16이면 0(5 + 16 > 20), `slots` 15이면 1(5 + 15 == 20). 빠진 번호가 없으면 0. 기록이 비면 0. `i`가 `[7]` 하나뿐이고 `slots` 3이면 5(0·1·2·3·4 — k + 3 <= 7).
- `order_redirect`: `order_count("redirect", 0, &[("hop", None), ("land", None)]) == 0`, `[("hop", None)]`만 있으면 0(앞부분), `[("land", None), ("hop", None)]`이면 1, `[("hop", None), ("hop", None)]`이면 1.
- `tag_problem_redirect_land_is_known_step`: `redirect`의 구조에서 `land`(v·i 있음) 기록은 문제가 아니고, `land`에 `v`가 없으면 문제다.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test structure_test shard_ranges_hand_table`
Expected: 컴파일 실패(`shard_ranges`가 없다).

- [ ] **Step 3: 구현한다** — 다섯 함수와 `expected_order`의 `Shape::Redirect` 갈래. `iter_holes_before_tail`은 `k + slots`를 `u64`로 더한다(넘침 없음).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify --test structure_test`
Expected: 모두 통과.

- [ ] **Step 5: 되돌려 확인** — `shard_ranges`의 「앞쪽 `total % n`대가 하나씩 더」를 「뒤쪽」으로 바꾸면 `shard_ranges_hand_table`이 실패하는지 보고 Edit로 되돌린다. 결과를 보고에 적는다.

- [ ] **Step 6: 커밋** — `git add crates/verify`. 첫 줄: `feat(verify): 부하기 구간 규칙과 반복 번호 검사 (verify-structure B2)`

---

## Task 3: 비교 — 리다이렉트와 부하기 행

spec R17·R18(행), R22(조각 B 되돌려 확인).

**Files:**
- Test: `crates/verify/tests/compare_structured_test.rs`
- Modify: `crates/verify/src/compare.rs`

**Interfaces:**
- Consumes: Task 1의 시험 정의, Task 2의 다섯 함수, 기존 `distinct_vus`.
- Produces: `compare_structured`가 조각 B 시험의 항목을 낸다. 공개 함수의 꼴은 바뀌지 않는다.

**`compare_structured`가 바뀌는 것**

1. 기록을 셋으로 나눈다(`followed` 스텝이 없는 시험은 셋이 같아 지금과 결과가 같다):
   - `main` — 준비 스텝이 아닌 모든 기록(`followed` 포함). 꼬리표 확인(R6·R7·R8)·부하기 구간·`tag_summary`에 쓴다.
   - `counted` — `main`에서 `followed` 스텝의 기록을 뺀 것. Handicap이 요청으로 세는 것.
   - `answered`(「마지막 응답」) — `Shape::Redirect`면 `followed` 스텝의 기록 전부 + `counted` 가운데 「302로 답함(`status == 302`이고 `Ending::Responded`)」이 아닌 기록, 아니면 `counted`. 상태 코드·오류 수·응답 시간의 정답 쪽(spec R17).
2. `run_count_items(counted: &[&Record], answered: &[&Record], report, out)`: 「요청 수」는 `counted.len()`, 상태 코드별·「오류 수」·「본문 도중 끊김」은 `answered`에서. `compare_case`는 같은 줄을 두 번 넘긴다(결과 불변).
3. 「run 전체」: 본문까지 통계의 정답 표본과 새 연결 요청 수는 `answered`에서. 「리포트에만 있는 스텝 수」 뒤에 `spec.check_dropped`면 「보내지 못한 도착」(기존 `compare_case`와 같은 항목: 기대값 0 · `report.dropped`), 맨 끝에 `spec.check_rate`면 「초당 요청 수」(정답 = `counted.len()` ÷ (`counted`의 가장 늦은 `t_read` − 가장 이른 `t_read`), 허용 폭 = 정답 × `tol.rate_rel()` 양쪽 — 기존 `compare_case`와 같은 식). 그 간격이 0 이하면 `ExecFailed("처리량을 계산할 요청이 부족함")`(꼬리표 검사 뒤, 항목을 만들기 전). 두 항목을 만드는 코드는 `compare_case`와 함께 쓰는 도우미로 뺀다(`compare_case`의 항목·순서는 그대로).
4. 「스텝 <이름>」: `setup`도 `followed`도 아닌 스텝만 돈다. 「요청 수」는 `counted` 가운데 그 스텝의 기록 수. 상태 코드별·「오류 수」·본문까지 통계의 정답 쪽은 `Shape::Redirect`면 `answered`, 아니면 그 스텝의 기록.
5. `Shape::Redirect`인 시험은 항목을 다 만든 뒤 단위가 `Unit::Micros`인 모든 항목의 `note`를 `위쪽은 판정하지 않음(리다이렉트 응답을 받고 다시 보내는 시간 포함)`으로 바꾼다(`latency`가 `LowerOnly`라 `upper`는 이미 `None`이다 — 판정은 바뀌지 않는다).
6. 「구조」(`structure_items`):
   - 「반복 번호가 빠진 VU」 행은 `fanout`의 `by_rate`가 참이면 넣지 않는다.
   - `Shape::Redirect`: `expected_vs_truth_server("정답 서버가 받은 요청 수(리다이렉트 포함)", Some(2 × H), H + L)` — H = `counted`의 기록 수, L = `followed` 스텝의 기록 수.
   - `s.fanout`이 `Some(f)`이면 그 뒤에 아래 순서로(`ranges = shard_ranges(f.total, f.workers)`, `groups = by_range(main, &ranges)`, `rows` = 리포트 `worker_breakdown` 배열 — 키가 없거나 배열이 아니면 「없음」):
     1. `부하기 수` — 기대값 `f.workers`, 값은 `rows`의 길이(없음이면 NaN). `Reference::Expected`·`Source::Handicap`.
     2. (`by_rate`가 거짓일 때만) `VU 번호 수` — `expected_vs_truth_server(.., Some(f.total), distinct_vus(main))`.
     3. `범위 밖 VU 번호의 요청` — `truth_server_zero(.., out_of_range(main, f.total))`.
     4. `부하기별 요청 수 ①…` — 두 쪽을 각각 (요청 수, 오류 수) 쌍의 목록으로 만들어 요청 수가 큰 것부터, 같으면 오류 수가 큰 것부터 늘어놓는다. 정답 쪽 쌍 = 구간마다 (`groups`의 기록 수, 기존 `error_count`), Handicap 쪽 쌍 = `rows`마다 (`count`, `errors`)(`count`가 없는 줄은 NaN으로 두고 맨 뒤 — 비교는 `f64::total_cmp`). k = 0..max(`f.workers`, `rows` 길이)까지 한 행씩: 정답이 모자라면 0, Handicap이 모자라거나 `rows`가 없음이면 NaN. `count_item`.
     5. `부하기별 오류 수 ①…` — 4에서 늘어놓은 같은 쌍의 오류 수(①은 `부하기별 요청 수 ①`과 같은 부하기). 모자란 쪽 채우기는 4와 같다.
     6. `부하기별 합계 = 요청 수` — `identity_item(.., summary.count, Σ rows.count)`(`rows`가 없음이면 NaN, 합은 `fold(0.0, add)`).
     7. (`by_rate`가 참일 때만 — 기록이 없는 구간은 두 값 모두 0) `반복 번호 겹침` — `truth_server_zero(.., Σ 구간 iter_duplicates)`, `run 끝이 아닌 자리의 빠진 반복 번호` — `truth_server_zero(.., Σ 구간 iter_holes_before_tail(구간 기록, 그 구간의 개수))`.
   - 번호 글자: k(0부터)가 20 미만이면 `char::from_u32(0x2460 + k)`(①…⑳), 아니면 `({k + 1})`.

- [ ] **Step 1: 테스트를 쓴다(먼저)** — `compare_structured_test.rs`에. `spec(id)` 도우미가 `structure_cases()`에서만 찾으면 `piece_b_cases()`도 찾게 넓힌다. `matching_report(spec, log)` 도우미가 스텝 줄을 만들 때 `followed` 스텝을 빼고, `Shape::Redirect`면 요청 수는 `hop` 기록·상태 코드와 통계는 `land` 기록으로 만들도록 넓힌다(조각 A 시험에 대한 출력은 그대로여야 한다 — 기존 테스트가 지킨다). 부하기 줄은 새 도우미 `with_workers(report, &[(count, errors)])`가 `worker_breakdown`에 `{"worker_id": "W<k>", "count": …, "errors": …, "p50_ms": 0, "p95_ms": 0, "p99_ms": 0}`를 넣는다.

기록 도우미:
- `redirect_log(n_vus, n_iters)`: (v, i)마다 `hop`(302, 1ms) 뒤 `land`(200, 10ms)가 겹치지 않게 이어지는 기록.
- `fanout_vu_log()`: `v` 0..10, `i` 0..3, 반복마다 `a`·`b`·`c`(200)가 이어지는 기록 — VU마다 9건, 구간 합 36·27·27.
- `fanout_rate_log()`: `v` 0..20, 구간 0–9는 `i`가 0..40, 구간 10–19는 `i`가 0..38을 `v`에 돌아가며 나눈 `a` 기록(겹치지 않는 시각) — 구간 합 40·38.

테스트:
- `redirect_all_match`: `redirect_log(5, 4)`와 맞는 리포트 → 모든 항목 「일치」. 「run 전체」 `요청 수`의 `truth`가 20, `상태 코드 200`의 `truth`가 20, `상태 코드 302`라는 라벨이 없다. 「구조」 `정답 서버가 받은 요청 수(리다이렉트 포함)`의 `measured`가 40·`truth`가 40·`measured_by == Source::TruthServer`. 소제목이 `["run 전체", "스텝 hop", "구조"]`(「스텝 land」 없음).
- `redirect_missing_land_is_mismatch`: `land` 기록 하나를 뺀 기록(리포트는 그대로 20건·200이 20) → `정답 서버가 받은 요청 수(리다이렉트 포함)`가 「불일치」(39 대 40), 「run 전체」 `상태 코드 200`도 「불일치」(19 대 20), 「run 전체」 `요청 수`는 「일치」.
- `redirect_count_follows_hop_not_total`: 리포트의 `summary.count`와 `steps[hop].count`를 40으로(정답 서버가 받은 전체 수) 바꾸면 「run 전체」·「스텝 hop」의 `요청 수`가 「불일치」.
- `redirect_latency_is_lower_only`: 리포트의 `summary.stats`와 `latency_basis.steps[hop].body`의 다섯 통계를 정답의 100배로 올려도 응답 시간 항목이 모두 「일치」이고 `upper`가 `None`, `note`가 「공통 낱말」의 덧말과 같다. 정답보다 작게(절반) 하면 「불일치」.
- `fanout_vu_all_match`: `fanout_vu_log()`와 `with_workers(.., &[(27, 0), (36, 0), (27, 0)])`(리포트 줄 순서가 크기순이 아니다) → 모든 항목 「일치」. 「구조」 라벨 순서가 `VU 번호 겹침`, `스텝 순서가 어긋난 반복`, `반복 번호가 빠진 VU`, `부하기 수`, `VU 번호 수`, `범위 밖 VU 번호의 요청`, `부하기별 요청 수 ①`, `부하기별 요청 수 ②`, `부하기별 요청 수 ③`, `부하기별 오류 수 ①`, `부하기별 오류 수 ②`, `부하기별 오류 수 ③`, `부하기별 합계 = 요청 수`. `부하기별 요청 수 ①`의 `truth`가 36.
- `fanout_moved_vu_is_mismatch`(R22): `v == 9`인 기록(구간 7–9)의 `v`를 모두 0(구간 0–3)으로 바꾼다 → 구간 합이 45·27·18이 된다. 리포트는 그대로 36·27·27. `부하기별 요청 수 ①`(45 대 36)과 `③`(18 대 27)이 「불일치」다(이 테스트는 이 두 행을 단언한다 — `VU 번호 수`가 함께 「불일치」인 것은 단언하지 않는다).
- `fanout_moved_vu_to_smaller_range_is_caught_by_vu_count`: `v == 3`인 기록(VU 4개 구간 0–3)의 `v`를 모두 4(VU 3개 구간 4–6)로 바꾼다 → 구간 합 27·36·27, 큰 것부터 36·27·27이라 리포트(그대로 36·27·27)와 같다 → `부하기별 요청 수` 세 행은 「일치」이고 `VU 번호 수`가 「불일치」(9 대 10)다. 크기순 맞대기가 못 보는 옮김을 다른 행이 본다는 것을 잠근다(spec R18).
- `fanout_total_identity_is_mismatch`(R22): `with_workers(.., &[(36, 0), (27, 0), (28, 0)])` → `부하기별 합계 = 요청 수`가 「불일치」(91 대 90).
- `fanout_worker_error_is_mismatch`(R22): 기록에서 `v == 5`인 `c` 하나의 상태를 500으로 바꾸고 리포트는 그대로 → `부하기별 오류 수 ②` 또는 `③` 가운데 정답 1인 행이 「불일치」(라벨을 고정하려면 쌍 정렬 규칙으로 계산: 정답 쌍 (36,0)·(27,1)·(27,0) → `②`가 정답 1).
- `fanout_missing_worker_row_is_mismatch`(R22): `with_workers(.., &[(36, 0), (27, 0)])` → `부하기 수`가 「불일치」(2 대 3), `부하기별 요청 수 ③`의 `measured`가 NaN이고 「불일치」, `부하기별 합계 = 요청 수`가 「불일치」.
- `fanout_extra_worker_row_is_mismatch`: 줄 넷 `[(36, 0), (27, 0), (27, 0), (0, 0)]` → `부하기 수` 「불일치」, 라벨 `부하기별 요청 수 ④`가 있고 정답 0 · Handicap 0으로 「일치」.
- `fanout_without_breakdown_is_mismatch`(Review Focus 3): 리포트에 `worker_breakdown` 키가 없다 → `부하기 수`·`부하기별 요청 수 ①`·`②`·`③`·`부하기별 오류 수 ①`·`②`·`③`·`부하기별 합계 = 요청 수`의 `measured`가 모두 NaN이고 「불일치」. 행이 사라지지 않는다.
- `fanout_worker_errors_follow_their_worker`: 기록에서 `v == 5`인 `c` 하나의 상태를 500으로, 리포트도 맞게(`with_workers(.., &[(27, 0), (36, 0), (27, 1)])`, 상태 코드·오류 수 반영) → 모두 「일치」, `부하기별 오류 수 ②`의 `truth`가 1이고 `①`·`③`은 0(오류 수를 따로 정렬했다면 `①`이 1이 된다).
- `redirect_hop_404_counts_as_last_response`: `hop` 하나가 404로 답하고 그 실행에 `land`가 없는 기록(H 20 · L 19), 리포트는 `요청 수` 20·`상태 코드 200` 19·`상태 코드 404` 1·`오류 수` 1 → 「run 전체」·「스텝 hop」의 건수 항목이 모두 「일치」이고 `정답 서버가 받은 요청 수(리다이렉트 포함)`만 「불일치」(39 대 40).
- `fanout_out_of_range_vu`: 기록 하나의 `v`를 10으로 → `범위 밖 VU 번호의 요청`이 「불일치」(1).
- `fanout_rate_all_match`: `fanout_rate_log()`와 `with_workers(.., &[(38, 0), (40, 0)])`, 리포트 `dropped: 0`·`summary.rps`를 정답 식과 같게 → 모든 항목 「일치」. 「구조」에 `반복 번호가 빠진 VU`와 `VU 번호 수`가 없고 `반복 번호 겹침`·`run 끝이 아닌 자리의 빠진 반복 번호`가 있다. 「run 전체」에 `보내지 못한 도착`과 `초당 요청 수`가 있다.
- `fanout_rate_duplicate_iter_is_mismatch`(R22): 구간 0–9의 기록 하나의 `i`를 같은 구간의 다른 기록과 같게 → `반복 번호 겹침`이 「불일치」.
- `fanout_rate_hole_in_middle_is_mismatch`(R22): 구간 0–9에서 `i == 5`인 기록을 뺀다 → `run 끝이 아닌 자리의 빠진 반복 번호`가 「불일치」(1).
- `fanout_rate_hole_at_tail_is_match`: 구간 0–9(가장 큰 `i` 39, 슬롯 10)에서 `i == 35`인 기록을 뺀다 → 그 행은 「일치」(35 + 10 > 39). `부하기별 요청 수`는 리포트를 39로 맞춰 둔다.
- `fanout_rate_same_i_in_two_ranges_is_fine`: `fanout_rate_log()` 그대로(두 구간이 같은 `i`를 쓴다) → `반복 번호 겹침`이 「일치」(0).
- `fanout_rate_dropped_is_mismatch`: 리포트 `dropped: 3` → `보내지 못한 도착` 「불일치」.
- `existing_structure_cases_unchanged`: 조각 A의 여섯 시험마다 기존 기록·리포트 도우미로 만든 항목의 (소제목, 라벨) 목록에 이 task가 더한 아홉 라벨이 하나도 없다.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test compare_structured_test redirect_all_match fanout_vu_all_match fanout_rate_all_match`
Expected: 셋 모두 실패(라벨 없음·`상태 코드 302` 행).

- [ ] **Step 3: 구현한다** — 위 「바뀌는 것」 1–6. 리포트 값은 `field(row, key)`·`num`·`sums_by_key` 같은 기존 도우미로 읽는다(없으면 NaN, 빈 합은 `fold(0.0, add)`).

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo nextest run -p handicap-verify`
Expected: 모두 통과(기존 `compare_test.rs`·`compare_structured_test.rs`·`report_test.rs`의 기대값은 고치지 않았다).

- [ ] **Step 5: 되돌려 확인** — ① 부하기별 요청 수의 Handicap 쪽을 정렬하지 않게 바꾸면 `fanout_vu_all_match`가 실패하는지(리포트 줄 순서가 27·36·27이다) ② `answered` 대신 `counted`로 상태 코드를 세게 바꾸면 `redirect_all_match`가 실패하는지 ③ `rows`가 없음일 때 빈 배열로 다루게 바꾸면 `fanout_without_breakdown_is_mismatch`가 실패하는지. 셋 다 Edit로 바꿨다가 되돌리고 결과를 보고에 적는다.

- [ ] **Step 6: 커밋** — `git add crates/verify`. 첫 줄: `feat(verify): 리다이렉트와 부하기별 건수 비교 (verify-structure B3)`

---

## Task 4: 「돌리지 않음」 — 결과 종류, 보고서, `raw.json`, 종료 코드

spec R23·§5의 (조각 B) 불릿, 목업 「시험별 요약」.

**Files:**
- Test: `crates/verify/tests/report_test.rs`, `crates/verify/tests/cli_test.rs`
- Modify: `crates/verify/src/compare.rs`(`CaseOutcome`), `crates/verify/src/report.rs`, `crates/verify/src/main.rs`, `crates/verify/src/driver.rs`(`CaseResult`의 새 칸과 그 채움), `crates/controller/tests/measurement_truth_test.rs`(`compared()`의 `match`에 `Skipped` 갈래 — 이 커밋만 꺼내도 워크스페이스 테스트가 컴파일돼야 한다)

**Interfaces:**
- Produces:
  ```rust
  pub enum CaseOutcome { Compared(Vec<Item>), ExecFailed(String), Skipped(String) }
  pub struct CaseResult { /* 기존 */ pub fanout: bool, pub redirect: bool }  // 시험 정의에 부하기 구성이 있다 / 모양이 Redirect다
  // main.rs — 테스트할 수 있게 lib으로 옮긴다(report.rs):
  pub fn summary_line(r: &SuiteResult) -> String;
  pub fn all_pass(r: &SuiteResult) -> bool;
  ```
  `driver.rs`는 이 task에서 `CaseResult`의 두 칸을 시험 정의에서 채우기만 한다(`Skipped`를 만드는 것은 Task 5).

**보고서가 바뀌는 것**(글자는 「공통 낱말」):

1. CSS(`STYLE`)에 목업의 두 규칙을 그대로 더한다: `.chip.skip { background:#eef1f6; color:var(--sub); }`, `.note { font-size:12.5px; color:var(--sub); margin:6px 0 0; }`.
2. 세는 법: `Skipped`는 `total`·`matched`·`mismatches`·`failures` 어디에도 들지 않는다. 돌리지 않은 수 n을 따로 센다.
3. 판정 상자: 큰 글자 끝에 n > 0이면 ` · 돌리지 않음 {n}건`. 상자 클래스(`verdict` / `verdict bad`)는 불일치·실행 실패만으로 정한다.
4. 「시험별 요약」: 돌리지 않은 시험의 줄은 `<tr>`(붉은 바탕 없음), 숫자 칸 셋은 `—`(U+2014), 판정 칸은 skip 칩. 표 아래 「PC가 바빴던 시험」 문단보다 앞에, n > 0이면 `.note` 문단.
5. 「시험별 상세」: 제목 줄(번호·제목·skip 칩·조건 — 「새 연결 요청」·「깨어남 지연」·`run` 덧말 없음)과 `돌리지 않은 이유` 문단. 표 없음.
6. 「측정 정의」: `fanout`이 참이고 결과가 `Compared`인 시험이 있으면 `부하기별 건수` 정의를, `redirect`가 참이고 `Compared`인 시험이 있으면 `리다이렉트` 정의를 「아래–위 한계로 판정하는 행」 뒤에 더한다(순서: 리다이렉트, 부하기별 건수).
7. 「결과 해석의 범위와 한계」:
   - `confirmed_text`: 불일치·실행 실패가 없을 때의 문장 끝에, 리다이렉트 시험이 판정까지 갔으면 ` 리다이렉트를 따라간 요청은 한 건으로 센다.`, 묶음에 든 부하기 여러 대 시험(`fanout`이 참인 시험)이 모두 판정까지 갔으면 ` 부하기 여러 대로 나눈 run에서도 합계와 부하기별 건수가 정답 서버 기록과 맞는다.`를 이 순서로 붙인다(전체 판·짧은 판 모두). 판정한 항목이 하나도 없으면(`total == 0`) 「확인된 것」 문장 대신 `이 결과로 확인된 것은 없다: 판정한 항목이 없다.`를 쓴다.
   - `cannot`: `fanout`이 참인 시험이 하나 이상 있고 모두 판정까지 갔으면 `부하기 여러 대의 합산, `을 빼고(하나라도 「돌리지 않음」·「실행 실패」면 남긴다), 리다이렉트 시험이 판정까지 갔으면 `, 리다이렉트를 따라가는 요청의 건수 정의`를 뺀다(문장 끝 마침표는 남는다).
   - 부하기 여러 대 시험이 하나라도 판정까지 갔으면 목록 끝에 범위 글 한 줄.
8. `raw.json`: `Skipped`는 `"verdict": "돌리지 않음"`, `"reason"`, `"items": []`.
9. `summary_line`: 기존 글자 뒤에 n > 0이면 `, 돌리지 않음 {n}건`. `all_pass`: `Skipped`는 참으로 센다. `main.rs`는 두 함수를 `handicap_verify::report`에서 가져다 쓴다.

- [ ] **Step 1: 테스트를 쓴다(먼저)** — `report_test.rs`:
- 도우미 `case(…)`의 `CaseResult` 리터럴과 그 파일의 다른 리터럴에 `fanout: false, redirect: false`를 채운다.
- `skipped_row_and_reason`: 시험 둘(`fixed` 일치 1항목, `fanout_vu` `Skipped(SKIP 글자)`)의 HTML — 요약 표의 `2. 부하기 3대(VU 고정)` 줄이 `<tr><td>`로 시작하고(`class="fail"` 없음) `<td>—</td><td>—</td><td>—</td>`와 skip 칩을 담는다. `<p class="note">「돌리지 않음」은 판정이 아니다. 2번: {사유}.</p>`가 있다. 상세에 `<p class="note">돌리지 않은 이유: {사유}</p>`가 있고 그 시험 제목 뒤에 `<table>`이 다음 시험·다음 `<h3>` 전에 나오지 않는다.
- `skipped_is_not_counted`: 같은 묶음에서 큰 글자가 `1 / 1 항목 일치 · 돌리지 않음 1건`, 판정 상자 태그가 `class="verdict"`(bad 아님).
- `skipped_with_failure_keeps_order`: 일치 1 + 실행 실패 1 + 돌리지 않음 1 → 큰 글자 `1 / 1 항목 일치 · 실행 실패 1건 · 돌리지 않음 1건`.
- `two_skipped_reasons_are_joined`: 돌리지 않음 둘(2번·3번) → `.note` 문단이 `「돌리지 않음」은 판정이 아니다. 2번: {사유 A}. 3번: {사유 B}.`.
- `skipped_only_says_nothing_confirmed`: 시험이 돌리지 않음 하나뿐 → 큰 글자 `0 / 0 항목 일치 · 돌리지 않음 1건`, 범위의 첫 줄이 `이 결과로 확인된 것은 없다: 판정한 항목이 없다.`.
- `skip_css_rules_present`: HTML에 위 두 CSS 규칙 글자가 그대로 있다.
- `skipped_reason_is_escaped`: 사유에 `<b>`를 넣으면 HTML에 `&lt;b&gt;`로 나온다.
- `raw_json_skipped_shape`: `raw_json`의 그 시험이 `verdict == "돌리지 않음"`, `reason` 글자, `items == []`.
- `fanout_and_redirect_definitions_follow_outcome`: `fanout: true`인 `Compared` 시험이 있으면 `<dt>부하기별 건수</dt>`와 범위 글이 있고 `부하기 여러 대의 합산`이 없다. 같은 시험이 `Skipped`면 정의·범위 글이 없고 `부하기 여러 대의 합산`이 있다. `fanout: true` 시험 둘 가운데 하나는 `Compared`, 하나는 `Skipped`면(붙기 방식) 정의·범위 글은 있고 `부하기 여러 대의 합산`도 남으며 「확인된 것」에 부하기 문장이 없다. `redirect`도 같은 식으로(`<dt>리다이렉트</dt>`, `리다이렉트를 따라가는 요청의 건수 정의`).
- `confirmed_sentence_mentions_fanout_and_redirect`: 전체 판·모두 일치·`fanout`과 `redirect` 시험이 `Compared` → 범위 첫 줄이 ` 리다이렉트를 따라간 요청은 한 건으로 센다. 부하기 여러 대로 나눈 run에서도 합계와 부하기별 건수가 정답 서버 기록과 맞는다.`로 끝난다. 둘 다 없으면 기존 `FULL_CONFIRMED` 그대로(기존 테스트).
- `summary_line_and_all_pass`: 일치 1 + 돌리지 않음 1 → `summary_line`이 `1 / 1 항목 일치, 실행 실패 0건, 돌리지 않음 1건`, `all_pass` 참. 돌리지 않음이 없으면 `…, 실행 실패 0건`으로 끝난다(기존 글자). 불일치가 있으면 `all_pass` 거짓.
- `write_extreme_sample`(무시 표시가 붙은 표본 만들기)에 돌리지 않은 시험 하나(가장 긴 사유 = 부하기 수 상한 글자에 값 `9223372036854775807`)와 `fanout_vu` 모양의 「구조」 행(부하기별 요청 수 ①–③ 등, 큰 숫자)을 더한다 — Task 6이 넘침을 잰다.

`cli_test.rs`: 한 줄 요약 글자를 단언하는 곳이 있으면(`grep -n '항목 일치' crates/verify/tests/cli_test.rs`) 그대로 통과해야 한다 — 고치지 않는다.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test report_test skipped_row_and_reason`
Expected: 컴파일 실패(`CaseOutcome::Skipped`가 없다).

- [ ] **Step 3: 구현한다** — `CaseOutcome`에 갈래를 더하고 위 1–9. `cargo build --workspace --tests`가 「non-exhaustive patterns」를 내는 `match`(테스트 도우미 `compared`·`items` 등)에는 `CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}")` 갈래를 더한다(`crates/controller/tests/measurement_truth_test.rs`의 `compared()` 포함). `summary_line`·`all_pass`를 옮긴 뒤 `main.rs`에서 쓰이지 않게 된 `use`(`Verdict` 등)를 지운다. `driver.rs`의 `CaseResult` 리터럴에 `fanout: spec.structure.as_ref().is_some_and(|s| s.fanout.is_some())`, `redirect: spec.structure.as_ref().is_some_and(|s| s.shape == Shape::Redirect)`.

- [ ] **Step 4: 통과를 확인한다**

Run: `cargo build --workspace --tests`
Run: `cargo nextest run -p handicap-verify`
Expected: 통과. 기존 `report_test.rs` 기대값은 고치지 않았다.

- [ ] **Step 5: 표본을 만들어 목업과 대조한다** — `VERIFY_SAMPLE_OUT=<스크래치 폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 표본 HTML을 만들고, 요약 표의 돌리지 않음 줄·`.note` 문단이 목업(`docs/superpowers/mockups/2026-12-05-verify-structure-report.html` 69–72행)과 같은 태그·클래스·CSS 규칙인지 대조한다(문단의 글은 「공통 낱말」이 기준이라 목업과 다르다). 화면 대조와 넘침 재기는 orchestrator가 이 task 직후에 한다(아래 「Task 4 직후」).

- [ ] **Step 6: 커밋** — `git add crates/verify crates/controller/tests/measurement_truth_test.rs`. 첫 줄: `feat(verify): 돌리지 않은 시험을 판정과 따로 적는다 (verify-structure B4)`

**Task 4 직후(orchestrator)** — 표본 HTML을 브라우저로 열어 목업과 나란히 본다(요약 표의 skip 칩 색·`.note` 글자 크기·16번 표 「구조」 행). 인쇄 규칙을 입힌 718px 폭에서 `scrollWidth > clientWidth`인 칸·표가 0인지 잰다(조각 A와 같은 방법 — `docs/dev/measurement-verification.md`와 `crates/verify/CLAUDE.md` 마지막 줄). 넘치면 Task 5 전에 고친다.

---

## Task 5: 구동 — 사전 조건, 설정 넣고 되돌리기, 묶음에 넣기

spec R18(돌리는 조건·설정)·R21·R22·R23·§7·§8.

**Files:**
- Test: `crates/verify/tests/driver_test.rs`, `crates/verify/tests/cases_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/compare_structured_test.rs`, `crates/controller/tests/measurement_truth_test.rs`
- Modify: `crates/verify/src/driver.rs`, `crates/verify/src/cases.rs`(`suite`), `crates/verify/src/main.rs`(붙기 방식 안내의 개수)

**Interfaces:**
- Consumes: Task 1의 `Prep`, Task 4의 `CaseOutcome::Skipped`.
- Produces(`driver.rs`):
  ```rust
  pub const SKIP_ATTACHED: &str; pub const SKIP_POOL: &str;
  pub const SETTINGS_READ_FAILED: &str; pub const SETTING_PUT_FAILED: &str;
  pub const SETTING_RESTORE_FAILED: &str; pub const SETTING_DIRTY_REASON: &str;
  pub struct Target { /* 기존 */ pub pool: bool }   // 붙기 방식에서 읽은 pool_mode. 띄우기 방식은 거짓.

  #[derive(Debug, PartialEq, Eq)]
  pub enum Precheck { Run, Skip(String), Fail(String) }
  /// 시험을 돌려도 되는지. 대상에 요청을 보내는 것은 Prep::OpenWorkers에서 GET /api/settings 한 번뿐이다.
  pub async fn precheck(target: &Target, prep: Prep) -> Precheck;

  #[derive(Debug, PartialEq, Eq)]
  pub enum SettingRun<T> { PutFailed { restored: bool }, Ran { value: T, restored: bool } }
  /// PUT /api/settings/{key} {"value": value} → body → DELETE /api/settings/{key}.
  /// PUT이 실패하면 body를 돌리지 않는다. DELETE는 PUT의 성패와 body의 결과에 상관없이 한 번 보낸다.
  pub async fn with_setting<T>(base: &str, key: &str, value: i64, body: impl Future<Output = T>) -> SettingRun<T>;
  /// 설정을 넣고 되돌린 결과에서 그 시험의 「실행 실패」 사유. 없으면 None.
  pub fn setting_failure<T>(r: &SettingRun<T>) -> Option<&'static str>;
  ```

**`precheck`의 규칙**(위에서부터 처음 맞는 것):

| 조건 | 결과 |
|---|---|
| `prep == Prep::None` | `Run` |
| `target.pool` | `Skip(SKIP_POOL)` |
| `Prep::CapacityVus(_)`이고 `target.attached` | `Skip(SKIP_ATTACHED)` |
| `Prep::CapacityVus(_)`(띄우기 방식) | `Run` |
| `Prep::OpenWorkers(n)`: `GET {base}/api/settings` 실패(연결·HTTP 오류·JSON 아님), 또는 `settings` 배열에 `key == "max_open_loop_worker_count"`이고 `value`가 정수인 줄이 없음 | `Fail(SETTINGS_READ_FAILED)` |
| 그 `value` < n | `Skip(format!("대상 설정(열린 루프 워커 수 상한 {value})이 부하기 {n}대를 허용하지 않는다"))` |
| 그 밖 | `Run` |

**묶음 돌리기(`run_suite_with`)의 갈래** — 시험마다 이 순서:

1. 지금처럼 `halted`·`not_reached`면 `ExecFailed`(기존 사유). 새 깃발 `settings_dirty`면 `ExecFailed(SETTING_DIRTY_REASON)`. 우선순위: `halted` → `not_reached` → `settings_dirty`(spec R18 — 기존 사유가 먼저).
2. `precheck(target, spec.prep)`: `Skip(m)` → `CaseOutcome::Skipped(m)`(시나리오·run을 만들지 않고, 정답 서버에 시험을 등록하지 않고, `CaseResult`의 `wake`·`run_id`·`log`·`tag_summary`는 `None`, `step_new_conn`은 빈 벡터, `reports`는 빈 맵, `new_conn_requests` 0·`endings` 모두 0 — `keep_records`가 참이어도 `log`는 `None`이라 `--dump-requests`가 그 시험의 CSV를 쓰지 않는다, spec R23). `Fail(m)` → `ExecFailed(m)`.
3. `Run`이면: `Prep::CapacityVus(cap)`일 때 `with_setting(&target.base, "worker_capacity_vus", i64::from(cap), execute(…))`, 아니면 `execute(…)` 그대로.
   - 결과를 사유로 바꾸는 것은 순수 함수 `setting_failure`가 맡는다(위 Interfaces): 되돌리지 못했으면(`restored`가 거짓 — 넣기가 성공했든 실패했든) `Some(SETTING_RESTORE_FAILED)`, 넣기만 실패했으면 `Some(SETTING_PUT_FAILED)`, 둘 다 됐으면 `None`.
   - `Some(m)`이면 그 시험은 `ExecFailed(m)`이다(`Ran`의 `value`가 성공이었어도 — 만든 run의 id는 남긴다. `value`가 「run이 아직 돌 수 있음」 실패였으면 `halted`도 세운다). `None`이면 `value`를 지금처럼 다룬다.
   - `restored`가 거짓이면 `settings_dirty = true`.
4. `WakeProbe`는 3이 도는 동안만 잰다(지금 자리).

`Target::attach_with`는 읽은 `pool_mode`를 `pool`에 적는다. `Target::spawn`은 거짓.

`suite()`: `Suite::Short`의 끝에 `fanout_vu_case(5, 2, 3)`, `Suite::Full`의 끝에 `piece_b_cases()`(redirect, fanout_rate, fanout_vu — 두 묶음 모두 설정을 바꾸는 시험이 맨 뒤).

`main.rs`: 붙기 방식 안내 줄을 `붙을 대상: {base} — 시나리오와 run을 최대 {n}개씩 만든다(지우지 않는다).`로 바꾸고 n은 `suite(kind)` 가운데 `prep`이 `Prep::CapacityVus`가 아닌 시험 수로 센다(붙기 방식에서 그 시험은 만들지 않는다. 풀 모드·설정 상한 탓에 `fanout_rate`도 돌리지 않으면 하나 더 적다 — 그래서 「최대」). 이 글자를 단언하는 테스트가 있으면(`grep -rn '시나리오 ' crates/verify/tests/cli_test.rs`) 함께 고친다.

- [ ] **Step 1: 테스트를 쓴다(먼저)**

`driver_test.rs` — 가짜 서버 도우미 `settings_stub(put_status: u16, delete_status: u16) -> SettingsStub`을 더한다: `PUT /api/settings/…`·`DELETE /api/settings/…`를 받아 정해 둔 상태로 답하고(PUT 성공은 200 + `{}` 본문, DELETE 성공은 204), 받은 요청 줄(`"PUT /api/settings/worker_capacity_vus"` 등)과 PUT 본문을 순서대로 적는다. 기존 `read_request`·`reply`·`reply_status`를 쓴다.

- `with_setting_puts_runs_then_deletes`: 성공 서버 → `with_setting(base, "worker_capacity_vus", 2, async { 서버 기록 길이를 읽어 돌려줌 })`이 `Ran { value: 1, restored: true }`(body가 돌 때 PUT만 와 있었다). 서버 기록이 `[PUT …/worker_capacity_vus, DELETE …/worker_capacity_vus]`, PUT 본문을 JSON으로 읽으면 `{"value": 2}`.
- `with_setting_put_failure_skips_body_but_still_deletes`: PUT 400 → `PutFailed { restored: true }`, body가 돌지 않았다(`AtomicBool`), 기록에 DELETE가 한 번 있다.
- `with_setting_restore_failure_is_reported`: DELETE 500 → `Ran { value, restored: false }`.
- `with_setting_put_and_delete_failure`: PUT 500 · DELETE 500 → `PutFailed { restored: false }`.
- `with_setting_unreachable_target`: 닫힌 포트(`std::net::TcpListener`를 묶었다 drop한 포트) → `PutFailed { restored: false }`, body 미실행.
- `setting_failure_table`: `setting_failure(&SettingRun::Ran { value: (), restored: true }) == None`, `Ran { value: (), restored: false }` → `Some(SETTING_RESTORE_FAILED)`, `SettingRun::<()>::PutFailed { restored: true }` → `Some(SETTING_PUT_FAILED)`, `PutFailed { restored: false }` → `Some(SETTING_RESTORE_FAILED)`(spec R18 — 되돌리기 실패가 이긴다).
- `precheck_none_is_run`: `Prep::None` → `Run`(가짜 서버에 버전·풀 조회 말고는 요청이 오지 않는다).
- `precheck_attached_capacity_case_is_skipped`: 붙은 대상에 `Prep::CapacityVus(4)` → `Skip(SKIP_ATTACHED.into())`.
- `precheck_pool_target_skips_both`: `pool_mode: true`인 대상에 `allow_pool`로 붙은 뒤 `Prep::CapacityVus(4)`·`Prep::OpenWorkers(2)` 모두 `Skip(SKIP_POOL.into())`, 요청 수가 늘지 않는다. `target.pool`이 참.
- `precheck_open_workers_reads_setting`: 모든 GET에 `{"version":"0.19.0","pool_mode":false,"settings":[{"key":"worker_capacity_vus","value":2000},{"key":"max_open_loop_worker_count","value":64}]}`로 답하는 `json_server` → `Run`. `value`가 1이면 `Skip("대상 설정(열린 루프 워커 수 상한 1)이 부하기 2대를 허용하지 않는다".into())`. `value`가 2이면 `Run`(경계).
- `precheck_open_workers_read_failures`: `settings`에 그 키가 없음 / `value`가 글자 / `settings` 키 자체가 없음 → 셋 다 `Fail(SETTINGS_READ_FAILED.into())`. (HTTP 오류: 버전·풀 조회는 성공하고 `/api/settings`만 500인 서버 — 기존 `run_stub_with`의 경로 갈래에 한 줄 더하거나 작은 서버를 따로 만든다 → `Fail`.)
- `skip_and_fail_reasons_have_no_target_text`: 위 `Skip`·`Fail` 글자에 `127.0.0.1`·`http`가 없다.
- 기존 묶음 테스트(가짜 대상은 붙기 방식이라 `fanout_vu`는 run을 만들지 않는다 — `run_posts` 기대값은 그대로다. 값이 달라져야 통과하는 곳이 있으면 고치지 말고 보고에 적는다):
  - 앞 시험이 묶음을 멈춘 테스트(`unconfirmed_stop_skips_remaining_cases`·`unreachable_truth_server_stops_remaining_cases`): `fanout_vu`도 기존 사유의 `ExecFailed`다(갈래 1이 먼저) — 고칠 것이 없어야 한다.
  - 묶음이 멈추지 않는 두 테스트는 모든 시험이 `ExecFailed`라고 단언하는 루프를 갖는다 — `confirmed_stop_continues_with_next_case`(`grep -n 'fn confirmed_stop_continues_with_next_case' crates/verify/tests/driver_test.rs`)와 `bad_scenario_id_requests_nothing_with_it`(`grep -n 'fn bad_scenario_id_requests_nothing_with_it' crates/verify/tests/driver_test.rs`). 두 루프를 `c.id != "fanout_vu"`인 시험으로 거르고, `fanout_vu`는 `CaseOutcome::Skipped(SKIP_ATTACHED)`라고 따로 단언한다. Global Constraints의 허용하는 변화 ③에 든다(묶음에 든 시험이 늘어서 생긴 변화).
  - 그 밖에 짧은 판의 시험 수(4)를 숫자로 단언하는 줄이 있으면(`grep -n 'cases.len()' crates/verify/tests/driver_test.rs`) 5로.
- `attached_short_suite_skips_fanout_vu`(Review Focus 1): `run_stub_with`의 가짜 서버에 `/api/settings`로 시작하는 경로의 요청 수를 세는 칸(`RunStub.settings_hits: Arc<AtomicUsize>`, 메서드 무관)을 더한다. 시험이 끝까지 도는 구성(`confirmed_stop_continues_with_next_case`가 쓰는 것)으로 짧은 판을 `keep_records = true`로 돌리면 마지막 시험 `fanout_vu`의 결과가 `CaseOutcome::Skipped(SKIP_ATTACHED)`이고 `run_id`·`wake`·`log`·`tag_summary`가 `None`, `step_new_conn`이 비었고, `settings_hits`가 0이다.

`cases_test.rs`의 `suites_include_structure_cases`(이름은 그대로 둔다): 전체 판 목록 끝에 `"redirect", "fanout_rate", "fanout_vu"`, 짧은 판 `["fixed", "errors", "timeout", "steps", "fanout_vu"]`. 짧은 판 `fanout_vu`의 `prep == Prep::CapacityVus(2)`·`fanout.workers == 3`·`duration_secs == 3`.

묶음의 시험 목록을 단언하는 그 밖의 줄 — 함수 이름으로 찾는다: `cases_test.rs`의 `suites_include_structure_cases`(위), `compare_test.rs`에서 `grep -n 'fn condition_texts\|Suite::Full\|Suite::Short' crates/verify/tests/compare_test.rs`가 내는 테스트 가운데 묶음의 id 목록·condition 글자를 통째로 단언하는 것, `compare_structured_test.rs`에서 `grep -n 'Suite::Full\|Suite::Short' crates/verify/tests/compare_structured_test.rs`. 새 목록·새 condition 글자(「공통 낱말」)에 맞춘다. `cases_test.rs`의 `structure_cases_ids_and_shapes`(조각 A의 여섯 시험 목록)는 고치지 않는다. 묶음 전체를 도는 루프가 구조 시험에 맞지 않는 가정(예: 짧은 판은 모두 VU 5 · 3초, `a_us`가 `Some`)을 하면 그 가정이 맞는 시험으로만 거른다 — 거른 곳과 이유를 보고에 적는다.

`measurement_truth_test.rs`의 `short_suite_matches_truth`:
- `assert_eq!(ids, […])` → 끝에 `"fanout_vu"`.
- 라벨 다섯 개를 찾는 루프는 `structure`가 없는 시험만 돈다(지금 `c.id != "steps"` → `!matches!(c.id, "steps" | "fanout_vu")`).
- 모든 항목 「일치」 단언 루프는 `fanout_vu`에도 돈다(띄우기 방식이라 실제로 돈다 — `Skipped`면 `compared()`가 패닉한다).
- `fanout_vu`에 대해: 「구조」의 `부하기 수`가 `truth == 3.0 && measured == 3.0`, `부하기별 요청 수 ①`·`②`·`③`가 있고 `①`의 `truth > 0.0`, `VU 번호 수`의 `measured == 5.0`.
- **설정이 되돌려졌는지**: `run_suite` 뒤 `drop(target)` 전에 `GET {target.base}/api/settings`(이 테스트 크레이트의 `reqwest`)를 읽어 `key == "worker_capacity_vus"`인 줄의 `source == "default"`.
- 되돌려 확인(R22, 파일 끝): `fanout_vu`의 기록·리포트로 — ① 구간이 다른 두 VU를 섞는다: `v == 4`(셋째 구간 4–4, VU 1개)인 기록의 `v`를 0으로 → `compare_any` 결과의 `VU 번호 수`가 「불일치」이고 `부하기별 요청 수 ①`이 「불일치」 ② 리포트 `worker_breakdown`의 한 줄을 뺀다 → `부하기 수`가 「불일치」.

- [ ] **Step 2: 실패를 확인한다**

Run: `cargo nextest run -p handicap-verify --test driver_test with_setting_puts_runs_then_deletes`
Expected: 컴파일 실패(`with_setting`이 없다).

- [ ] **Step 3: 구현한다** — 위 「Interfaces」·규칙 표·갈래 1–4. 설정 호출은 기존 `client()`(리다이렉트를 따라가지 않음, 30초 제한)와 `read_json`·`rest_error_text`를 쓴다. 대상이 준 본문·오류 글자는 결과 글자에 싣지 않는다(표준 오류에는 기존 `echo_text`를 거쳐 찍어도 된다).

- [ ] **Step 4: 워커를 빌드하고 짧은 판을 돌린다**

Run: `cargo build -p handicap-worker`
Run: `cargo nextest run -p handicap-verify`
Run: `cargo nextest run -p handicap-controller --test measurement_truth_test`
Expected: 통과. **통과하지 않으면** — `fanout_vu`의 건수 항목이 「불일치」이거나 「실행 실패」면 고치려 들지 말고 멈춘다: 어느 항목이 어떤 값으로 어긋났는지, 리포트의 `worker_breakdown`·`status_distribution`을 보고에 적고 orchestrator에게 넘긴다(Global Constraints). 사전 실측에서 파이썬 응답기로는 상태 코드 `0`이 4건 나온 적이 있다(spec §9) — 정답 서버로도 나오면 그것이 바로 멈춰 보고할 일이다. 응답 시간의 위쪽 한계는 이 시점에 판정하지 않는다(표가 None).

- [ ] **Step 5: 되돌려 확인** — `with_setting`에서 DELETE 호출을 빼면 `short_suite_matches_truth`의 「설정이 되돌려졌는지」 단언과 `with_setting_puts_runs_then_deletes`가 실패하는지 보고 Edit로 되돌린다. 그리고 `precheck`가 붙기 방식의 `Prep::CapacityVus`에도 `Run`을 돌려주게 바꾸면 `attached_short_suite_skips_fanout_vu`가 실패하는지(결과가 `Skipped`가 아니고 `settings_hits`가 0이 아님), `setting_failure`에서 `PutFailed { restored: false }`를 `SETTING_PUT_FAILED`로 바꾸면 `setting_failure_table`이 실패하는지 보고 되돌린다. 셋의 결과를 보고에 적는다.

- [ ] **Step 6: 짧은 판이 느려진 만큼과 흔들림을 본다**

Run: `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth --stress-count 20`
Expected: 20번 모두 통과. 걸린 시간(가장 짧은·긴 것)을 보고에 적는다. 한 번이라도 건수·구조 항목이 어긋나면 멈춰 보고한다(출력 전체를 `.superpowers/sdd/`에).

- [ ] **Step 7: 커밋** — `git add crates/verify crates/controller/tests/measurement_truth_test.rs`. 첫 줄: `feat(verify): 전체 판에 리다이렉트·부하기 여러 대 시험, 짧은 판에 fanout_vu (verify-structure B5)`

---

## Task 6: 실측 — 전체 판 5번, 허용 폭 표, 붙기 방식, 문서

spec R19·R25·§8의 라이브·§9. **이 task는 orchestrator가 직접 한다**(실측값을 보고 멈출지 판단해야 한다). 전체 판을 돌리기 전에 이 PC의 다른 세션이 CPU를 쓰고 있는지 본다(`ps -Ao %cpu,comm -r` 위쪽 몇 줄) — 바쁘면 기다린다.

**Files:**
- Test: `crates/verify/tests/compare_structured_test.rs`(허용 폭 표 읽기 테스트)
- Modify: `crates/verify/src/tolerance.rs`, `scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`, `docs/superpowers/specs/2026-12-05-verify-structure-design.md`(§9·머리 상태 줄), `crates/verify/CLAUDE.md`

- [ ] **Step 1: 전체 판을 한 번 돌려 건수부터 본다**

Run: `just verify-measurement --out <스크래치 폴더>/verify-b-run1 --dump-requests`

Expected: 시험 17개. 새 시험 셋의 건수·구조 항목이 모두 「일치」(응답 시간 위쪽은 「판정하지 않음」), 「돌리지 않음」 0건. **어긋나면 여기서 멈춘다** — 같은 명령 3번의 결과, 어긋난 항목의 두 값, `requests-<시험>.csv`에서 그 VU·반복의 줄을 모아 사용자에게 보고한다. 볼 것: `redirect`의 `hop` 수 = `land` 수 = `summary.count`, `fanout_vu`의 `worker_breakdown` 3줄과 상태 코드 `0`이 없는지, `fanout_rate`의 빠진 반복 번호 수(CSV에서 구간마다 세어 문서에 적는다)와 「초당 요청 수」의 상대 차이.

- [ ] **Step 2: 부하기가 과부하가 아닌지 본다** — 새 시험이 도는 동안 부하기 프로세스들(`pgrep -P <컨트롤러 PID>` — `fanout_vu`는 셋, `fanout_rate`는 둘)의 누적 CPU 시간(`ps -o time= -p <PID>`) 차이 ÷ 경과 시간을 부하기마다 낸다. 코어 하나의 70%를 넘는 부하기가 있으면 멈춰 사용자에게 보고한다(조건을 바꾸는 것은 spec §3.3 표를 고치는 일이다).

- [ ] **Step 3: `scripts/measurement-tolerances.py`** — ① `verdict`가 「돌리지 않음」인 시험은 문제로 세지 않고 건너뛴다(표준 오류에 한 줄 알림) ② `--short`가 p50 줄을 내는 시험에 `fanout_vu`를 더한다(지금 `("fixed", "errors", "steps")`). 고치기 전후에 `docs/measurement/`에 보관된 옛 `raw.json`으로 돌려 출력이 같은지 `diff`로 본다. 스크립트 머리 설명도 고친다.

- [ ] **Step 4: 전체 판 5번 · 짧은 판 10번을 재고 표를 뽑는다**

전체 판: `just verify-measurement --out <스크래치 폴더>/verify-b-full-<n>`을 n = 1…5로(단독 호출 다섯 번, 사이에 다른 cargo 금지).
짧은 판(디버그 빌드 — 커밋 게이트의 짧은 판이 디버그 빌드다, roadmap §B114 (2)): `./target/debug/handicap-verify --spawn "$(pwd)/target/debug/controller" --worker-bin "$(pwd)/target/debug/worker" --suite short --out <스크래치 폴더>/verify-b-short-<n>`을 n = 1…10으로.
표: `python3 scripts/measurement-tolerances.py <raw.json 다섯>`과 `python3 scripts/measurement-tolerances.py --short <raw.json 열>`.

스크립트가 종료 코드 1을 내면 멈춰 보고한다. 「깨어남 지연」으로 「PC가 바빴다」가 찍힌 판은 버리고 다시 잰다(버린 것도 문서에 적는다).

- [ ] **Step 5: 실패하는 테스트를 쓴다(`tolerance.rs`를 고치기 전에)** — `compare_structured_test.rs`에 `piece_b_table_has_measured_values`: `Tolerances::for_os("macos", Suite::Full)`에서 `step_a_us("fanout_vu", s, st)`가 `s ∈ {"", "a", "b", "c"}` × `st ∈ {Min, Mean, P50, P95, P99}` 모두 `Some`이고 300 이상, `step_a_us("fanout_rate", s, st)`가 `s ∈ {"", "a"}`에서 같다. `step_a_us("redirect", s, st)`는 `s ∈ {"", "hop"}`에서 모두 `None`(아래쪽만 판정). `Suite::Short`에서 `step_a_us("fanout_vu", s, P50)`가 `s ∈ {"", "a", "b", "c"}`에서 `Some`, 다른 통계는 `None`.

- [ ] **Step 6: `tolerance.rs`에 표를 넣는다** — Step 4의 표 값 그대로(손으로 올리거나 내리지 않는다). 주석에 잰 날짜·기기·횟수.

- [ ] **Step 7: 새 표로 전체 판을 한 번 더 돌려 모두 「일치」인지 본다** — `just verify-measurement --out <스크래치 폴더>/verify-b-final`. 일치 수 / 전체 수와 걸린 시간(초)을 적는다. 허용 폭을 넘는 칸이 나오면 덮지 않고 멈춰 보고한다.

- [ ] **Step 8: 붙기 방식과 보고서** —
  1. 이 워크트리의 컨트롤러를 따로 띄운다: `./target/release/controller --db <스크래치 폴더>/attach.db --rest 127.0.0.1:<빈 포트> --grpc 127.0.0.1:<빈 포트> --worker-bin "$(pwd)/target/release/worker" --worker-mode subprocess`(포트는 `lsof -nP -iTCP:<포트> -sTCP:LISTEN` 출력이 비었는지 읽고 정한다). `./target/release/handicap-verify --controller http://127.0.0.1:<포트> --out <스크래치 폴더>/verify-b-attach`.
     - Expected: `fanout_vu`가 「돌리지 않음」(사유 `SKIP_ATTACHED`), `redirect`·`fanout_rate`는 「일치」, 종료 코드 0, 터미널 한 줄 끝에 `, 돌리지 않음 1건`, 붙기 방식 안내의 개수가 16.
     - 붙기 방식이 끝난 뒤 `curl -s http://127.0.0.1:<포트>/api/settings`에서 `worker_capacity_vus`의 `source`가 `default`(검증 도구가 건드리지 않았다).
     - `curl -s -X PUT -H 'Content-Type: application/json' -d '{"value":1}' http://127.0.0.1:<포트>/api/settings/max_open_loop_worker_count`로 상한을 1로 낮추고 다시 붙여 `fanout_rate`도 「돌리지 않음」(사유에 `1`과 `2대`)인지 본다. 끝나면 컨트롤러를 내 것만 끝낸다(`pgrep -f "controller --db <스크래치 폴더>/attach.db"`).
  2. Step 7의 `report.html`과 붙기 방식의 `report.html`을 인쇄 규칙 718px에서 재서 넘친 칸 0·넘친 표 0인지 본다(`fanout_vu` 표, 돌리지 않음 줄과 `.note`). 목업과 나란히 본다.

- [ ] **Step 9: 문서** — `docs/dev/measurement-verification.md`의 「구조 시험」 절 뒤에 조각 B 절: 시험 셋의 조건, 리다이렉트의 건수 정의, 부하기 구간 규칙과 크기순 맞대기(그리고 그 한계 — 크기가 같은 두 부하기가 서로 바뀐 것은 요청 수 행으로는 보이지 않고 `VU 번호 수`·`범위 밖`·겹침 검사가 맡는다), 「돌리지 않음」의 조건 표, 허용 폭 표와 그 명령·횟수·날짜·버린 판, 전체 판·짧은 판의 새 실측 길이, 부하기 CPU, `fanout_rate`의 빠진 반복 번호 실측. 「쓰는 법」의 붙기 방식 절에 「`fanout_vu`는 돌리지 않는다」 한 줄. spec §9의 조각 B 항목에 「확인함(날짜)」과 머리 상태 줄. `crates/verify/CLAUDE.md`에 새 함정이 있으면 한 줄(출처 태그 `(verify-structure B)`).

- [ ] **Step 10: 게이트와 커밋**

Run: `cargo nextest run -p handicap-verify`
Run: `just verify-measurement-deps`
`git add crates/verify scripts/measurement-tolerances.py docs/dev/measurement-verification.md docs/superpowers/specs/2026-12-05-verify-structure-design.md`. 첫 줄: `feat(verify): 조각 B 시험의 허용 폭 실측값과 문서 (verify-structure B6)`

---

## 끝난 뒤 (plan 밖 — 슬라이스 파이프라인)

- 브랜치 전체 리뷰(`handicap-reviewer`) — 초점: 붙기 방식에서 설정 호출이 나갈 수 있는 길이 없는지, 기존 시험 14개의 항목·순서가 그대로인지(`existing_structure_cases_unchanged`·기존 테스트 무수정), `Skipped`를 다루지 않는 `match`·`matches!`가 남아 있지 않은지(`grep -n 'CaseOutcome::' crates/verify/src`).
- 보안 리뷰(`security-reviewer`) — 설정을 바꾸는 호출이 새 표면이다(`finish-slice` §0 grep 결과와 상관없이 돌린다): 붙기 방식 차단, 사유 글자에 대상이 준 글자가 없는지, `Location` 값의 출처.
- 라이브 검증은 Task 6이 겸한다. 결과 폴더를 `docs/measurement/`에 보관할지는 사용자에게 묻는다(조각 A는 넣었다).
- `/finish-slice`: build-log, roadmap §B(새 번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1), 현황판, 상태 줄. §B114 (3)의 미룬 것(파일 나누기 등)은 새 §B 블록으로 옮겨 남긴다. 다음 = ③b 시간축·통계. 짧은 판의 「확인된 것」 문장(`report.rs`의 「위쪽 한계는 fixed·errors의 p50만」 뜻의 글)은 조각 A가 `steps`의 p50을 더했을 때부터 맞지 않고 이 조각이 `fanout_vu`를 더한다 — 기존 테스트 기대값을 바꾸는 일이라 이 plan에서 고치지 않고 §B에 「글 고치기(소형)」로 남기고 사용자에게 알린다.
