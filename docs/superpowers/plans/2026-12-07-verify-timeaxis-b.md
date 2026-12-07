# verify-timeaxis 조각 B 구현 계획 — 유지 구간 기준 · 60초를 넘는 응답

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `handicap-verify`에 시험 `steady`(유지 구간 기준 리포트의 건수·응답 시간·구간의 자리)와 `over60`(60초를 넘는 응답의 잘림 표시와 그때의 숫자)을 더한다. 짧은 판의 `spread`는 `steady`로 갈음한다.

**Architecture:** `steady`는 리포트를 표본마다 두 기준(`?basis=whole`·`?basis=steady`)으로 받는다. run 전체 줄과 초별 줄은 지금 코드가 `whole` 리포트로 그대로 만들고, `compare.rs`가 `steady` 리포트와 「응답을 내보낸 초가 구간 안인 정답 기록」을 맞대 소제목 「유지 구간」의 줄을 더한다. 구간의 두 끝은 리포트가 준 값을 쓰되 그 자리는 띠 줄 둘이 따로 본다(「구간 시작」의 아래 한계는 구동부가 run을 만들기 직전에 읽은 벽시계에서 나온다 — 실측 상수가 없다). `over60`은 기존 단일 스텝 경로에 「60초로 자른 정답」·기대값 줄·초별 잘림 수를 더하고, 돌리기 전에 대상의 run 감시 여유를 읽는다. 두 시험의 정의·비교는 Task 1–4에서 만들고, 묶음에 넣는 것은 실측 상수와 함께 Task 5의 한 커밋에서 한다(묶음에 든 시험은 허용 폭 표에 값이 있어야 한다 — `compare_test.rs`의 `tables`).

**Tech Stack:** Rust(edition 2024), tokio, reqwest, serde_json, clap. `handicap-*`·`hyper`·`hdrhistogram` 금지(`crates/verify`).

**Spec:** `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md`(US 블록·R 번호의 원천). 이 plan은 §3.0의 조각 B — R9·R10·R10a·R14, §3.8의 R21–R32(§3.8이 앞 절과 어긋나면 §3.8이 이긴다), §3.7·§5·§7·§8 가운데 `steady`·`over60`에 해당하는 것. 조각 A는 master에 있다(`3b32ed6e`..`2bb3f498`).

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-`으로 시작하는 크레이트·`hyper`·`hdrhistogram`에 기대지 않는다(`tests/deps_test.rs`). 유지 구간 자르기·60초 자르기는 `crates/verify` 안에 따로 구현한다.
- 엔진·워커·proto·DB·`ui/`·`crates/controller/src`를 고치지 않는다. `crates/controller`는 `tests/measurement_truth_test.rs`만 건드린다(Task 5).
- 전체 판에 이미 있는 시험 18개의 주소·항목·라벨·항목 순서·허용 폭은 바뀌지 않는다. 기존 테스트의 기대값은 고치지 않는다. 허용하는 변화는 넷뿐이다: ① 구조체 리터럴(`CaseSpec`·`CaseResult`·`SuiteResult`·`ReportSecond`)에 새 칸 채우기, `match`에 `Prep::SingleWorker`·`Prep::BackstopGrace` 갈래 더하기 ② 묶음에 든 시험 목록·개수·순번·조건 글·짧은 판 시험의 길이·`prep`을 단언하는 줄과 붙기 방식 짧은 판을 돌리는 `driver_test.rs` 테스트의 가짜 대상 설정 응답·설정 요청 수(Task 5 Step 1에 하나하나 적은 것만) ③ 보고서 「이 결과만으로 판단할 수 없는 것」 문장을 통째로 단언하는 줄 가운데 `steady`·`over60`이 든 결과를 쓰는 것(Task 4) ④ `measurement_truth_test.rs`의 `spread` → `steady`(Task 5).
- 경계 여유 `m`(10ms)·`spread`의 조건과 상수·초별 p99 규칙은 건드리지 않는다(spec R21).
- 건수 항목의 허용 폭은 0이고 띠는 넓히지 않는다. 구현·실측에서 건수가 어긋나거나 값이 띠·허용 폭 밖이면 **숫자를 올리거나 시험 조건을 바꿔 덮지 말고 멈춰서** 재현 명령·`--dump-requests` 결과와 함께 사용자에게 보고한다(spec R16).
- 보고서·`raw.json`·덧말에 벽시계 절대 시각·호스트 이름·사용자 이름·IP·경로를 넣지 않는다. 시각은 그 시험의 기준 초(`seconds::base_second`)부터 센 ms·초 번호로 적는다. 리포트가 준 구간의 두 끝은 대상이 준 값이다 — 정답 기록의 첫 초·끝 초에서 60초(`STRAY_SECS`) 넘게 떨어진 값으로는 번호를 계산하지 않는다(spec R24).
- 대상이 준 배열로 행을 만들지 않는다(`EXTRA_ROWS` 규칙). 이 조각이 리포트 `windows`를 읽는 새 자리는 합만 낸다.
- 보고서 글은 보고서 문체, 판정 낱말은 「일치」·「불일치」·「실행 실패」·「돌리지 않음」. 저장소가 공개다.
- 놀라운 동작을 변호하는 주석을 쓰지 않는다(`docs/dev/working-rules.md` §7). 숫자는 「≈」 없이 실측값 그대로.

### 훅에 걸리지 않는 법 (모든 task 공통 — 이 절을 brief마다 그대로 붙인다)

- **tdd-guard**: `crates/*/src/*.rs`를 고치기 전에 테스트 파일(`crates/*/tests/*.rs`)이 워킹 트리에서 바뀌어 있어야 한다. 그래서 **모든 task의 Step 1이 테스트 파일 편집**이다. 순서를 바꾸지 않는다.
- **git 명령은 하나씩, 리터럴 경로로**: `cd … && git …`, `;`·`|`·`&&` 복합, `$VAR` 경로, 인자 속 `$(…)`, `git`이 든 heredoc을 쓰지 않는다. 작업 디렉토리는 워크트리 루트(`/Users/sgj/develop/handicap/.claude/worktrees/verify-timeaxis-b`)다 — `cd` 없이 상대 경로로 부른다.
- **커밋**: 메시지는 Write 도구로 스크래치패드 파일에 쓰고 `git commit -F <그 파일>`. 순서 = `cargo fmt --all` → `cargo build -p handicap-worker` → `git add <경로들>` → `git diff --cached --name-only` → `git commit -F <파일>`(FOREGROUND, timeout 600000) → `git log -1 --oneline`. 모두 단독 호출. `| tail`·`| head`·`--no-verify` 금지. 커밋 게이트가 도는 동안 다른 `cargo`를 돌리지 않는다.
- 게이트 출력 판정은 종료 코드로. `cargo …` 뒤에 파이프를 붙이지 않는다.
- `git checkout`·`git switch`·`git stash`·`git restore`를 쓰지 않는다. 되돌려 확인은 Edit 도구로 줄을 바꿨다가 Edit 도구로 되돌린다.
- 코드는 Edit 도구로 고친다(python으로 고치지 않는다).
- 워크트리 루트에 `.md`를 만들지 않는다. 보고는 `.superpowers/sdd/`에(커밋하지 않는다).

## Review Focus

1. 리포트 `basis.window`의 `start_ms`·`end_ms`가 없거나, 아주 큰 수·음수이거나, 시작이 끝보다 뒤여도 죽지 않고 절대 시각을 찍지 않는다 — 「유지 구간의 두 끝」 한 줄이 값 없음의 「불일치」가 되고 구간 안의 줄은 만들지 않는다(Task 2 `steady_window_unusable`).
2. `steady` 리포트에 `windows`·`summary`·`basis`가 통째로 없으면 건너뛰지 않고 그 줄이 값 없음의 「불일치」다(Task 2 `steady_report_parts_missing`).
3. 리포트가 준 구간 안에 정답 기록이 한 건도 없거나 `measured_seconds`가 0이어도 죽지 않는다(0으로 나누지 않는다) — 「요청 수」가 정답 0과 맞대어지고 「초당 요청 수」는 값 없음의 「불일치」다(Task 2 `steady_window_without_records`).
4. `over60`에서 61초 요청이 끊겨 60초 이상인 정답 표본이 없으면 「일치」로 끝나지 않고 「실행 실패」다(Task 3 `over60_without_long_sample_is_exec_failed`).
5. 대상의 설정을 읽지 못하면 돌리지 않고 「실행 실패」다(`steady`의 부하기당 VU 수 — Task 1 `single_worker_precheck_*`). 감시 여유를 읽지 못하면(응답 없음·키 없음·숫자 아님) `over60`은 「실행 실패: 대상의 설정을 읽지 못함」, 60초 미만이면 「돌리지 않음」이다(Task 3 `backstop_precheck_*`). 사전 확인이 막은 시험이 run을 만들지 않는 것은 Task 5 `steady_settings_unreadable_creates_no_run`이 묶음을 돌려 본다(`run_posts == 0`).

## 파일 구조

```
crates/verify/src/cases.rs       SteadyDef, CaseSpec.steady·over60, Prep::BackstopGrace, steady_case, over60_case, 묶음(Task 5)
crates/verify/src/driver.rs      report_queries(두 기준 받기), run을 만들기 직전 벽시계, 사전 확인 둘, CaseResult.steady·over60
crates/verify/src/compare.rs     「유지 구간」 줄, steady_info, 60초 자르기·기대값 줄·초별 잘림 수, 실행 실패 둘
crates/verify/src/seconds.rs     ReportSecond.capped
crates/verify/src/tolerance.rs   steady·over60 상수(Task 5에서 실측값)
crates/verify/src/report.rs      띠 줄의 단위, 「유지 구간」 줄의 덧말 줄, raw.json steady, 보고서 글
crates/verify/tests/*.rs         cases_test·driver_test·compare_test·seconds_test·report_test
crates/controller/tests/measurement_truth_test.rs   짧은 판 spread → steady (Task 5)
scripts/measurement-tolerances.py                    유지 구간 줄·over60 줄 (Task 5)
docs/dev/measurement-verification.md · crates/verify/CLAUDE.md · spec §3.5 (Task 5)
```

---

### Task 1: `steady` 시험 정의, 사전 확인, 리포트를 두 기준으로 받기

**Files:**
- Modify: `crates/verify/src/cases.rs`, `crates/verify/src/driver.rs`, `crates/verify/src/compare.rs`(`steady_key`·`compare_with_seconds_at`)
- Test: `crates/verify/tests/cases_test.rs`, `crates/verify/tests/driver_test.rs`

**Interfaces:**
- Produces (`cases.rs`):
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub struct SteadyDef { pub ramp_secs: u32, pub hold_secs: u32, pub discard_secs: u32 }`
  - `CaseSpec`에 `pub steady: Option<SteadyDef>`. `base(…)`는 `None`.
  - `Prep`에 `SingleWorker(u32)`(그 VU 수가 부하기 한 대에 들어가야 한다 — spec R30).
  - `pub fn steady_case(vus: u32, def: SteadyDef) -> CaseSpec` — id `steady`, 제목 `유지 구간 기준`, 조건 글 `지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU {vus} · 상승 {ramp}초 · 유지 {hold}초(앞 {discard}초 버림)`. 동작은 `spread_case`와 같은 것(두 시험이 함께 쓰는 `fn spread_behavior() -> BehaviorFn`으로 뽑는다 — `spread_case`의 동작·주석은 그대로). run 설정 `{"vus": vus, "ramp_up_seconds": ramp, "duration_seconds": ramp + hold, "latency_basis": "body", "steady": {"ramp_seconds": ramp, "hold_seconds": hold, "discard_seconds": discard}}`, `duration_secs = ramp + hold`. `samples = &["passed", "failed", "all"]`, `seconds = true`, `stdev = true`, `steady = Some(def)`, `prep = Prep::SingleWorker(vus)`, `structure: None`(주소 `/t/steady`). **이 task에서는 묶음에 넣지 않는다.**
- Produces (`compare.rs`): `pub fn steady_key(sample: &str) -> String` = `format!("steady:{sample}")` — 유지 구간 기준 리포트를 `reports` 맵에 넣는 열쇠.
- Produces (`driver.rs`): `pub fn report_queries(spec: &CaseSpec) -> Vec<(String, String)>` — (맵 열쇠, 리포트 주소 뒤에 붙일 질의 글). `spec.steady`가 `None`이면 지금과 같다: 표본마다 `(name, "")`(이름이 빈 글자) 또는 `(name, "?sample={name}")`. `Some`이면 표본마다 둘, 이 순서: `(name, "?basis=whole&sample={name}")`, `(steady_key(name), "?basis=steady&sample={name}")`(이름이 빈 글자면 `&sample=…`을 뺀다). `execute`는 이 목록대로 받는다.
- Produces (`driver.rs`):
  - `precheck`의 `Prep::SingleWorker(vus)`: 풀 모드면 지금처럼 `Skip(SKIP_POOL)`. 아니면(붙기 방식이든 직접 띄우든) `GET /api/settings`에서 `worker_capacity_vus`를 읽어, 못 읽으면 `Precheck::Fail(SETTINGS_READ_FAILED)`, `vus`보다 작으면 `Precheck::Skip("대상 설정(부하기당 VU 수 {limit})으로는 VU {vus}이 부하기 여러 대로 나뉜다")`, 아니면 `Run`. 설정 읽기는 `read_open_workers_limit`을 키를 받는 `async fn read_setting_i64(base: &str, key: &str) -> Option<i64>`로 바꿔 함께 쓴다. `run_suite_with`의 `match spec.prep`은 `SingleWorker`를 설정을 바꾸지 않는 갈래로 보낸다.
  - `execute`가 `POST /api/runs`를 보내기 직전에 벽시계(UNIX ms, `SystemTime`, ms 아래는 내림)를 읽어 비교에 넘긴다: `compare.rs`에 `pub fn compare_with_seconds_at(spec, log, reports, tol, posted_wall_ms: Option<u64>) -> (CaseOutcome, Option<Value>)`를 더하고(이 task에서는 값을 받아 두기만 한다 — Task 2가 쓴다), 기존 `compare_any`·`compare_with_seconds`는 `None`으로 그것을 부른다. 읽은 값은 `Executed`(`grep -n 'struct Executed' crates/verify/src/driver.rs`)의 새 칸 `posted_wall_ms: u64`에 실어, 비교를 부르는 `run_suite_with`가 `Some(그 값)`으로 `compare_with_seconds_at`을 부른다. 이 task에서는 쓰지 않는 인자이므로 이름을 `_posted_wall_ms`로 둔다(Task 2가 밑줄을 뗀다 — clippy `-D warnings`). 이 값은 보고서·`raw.json`·로그에 싣지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `cases_test.rs` `steady_case_definition`: `steady_case(20, SteadyDef { ramp_secs: 5, hold_secs: 20, discard_secs: 5 })`의 id·제목·`duration_secs == 25`·`seconds`·`stdev`·`samples`·`structure.is_none()`·`steady == Some(def)`, `profile`이 `json!({"vus": 20, "ramp_up_seconds": 5, "duration_seconds": 25, "latency_basis": "body", "steady": {"ramp_seconds": 5, "hold_seconds": 20, "discard_seconds": 5}})`와 같다, 조건 글이 `지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 상승 5초 · 유지 20초(앞 5초 버림)`. 순번 0·1·7의 동작이 `spread_case(20, 20)`의 같은 순번 동작과 `head_delay`·`status`·`avoid_edge`가 같다.
  - `cases_test.rs` `steady_short_definition`: `steady_case(5, SteadyDef { ramp_secs: 0, hold_secs: 6, discard_secs: 1 })`의 `duration_secs == 6`, `profile["ramp_up_seconds"] == 0`, `profile["duration_seconds"] == 6`.
  - `driver_test.rs`의 가짜 대상(`grep -n 'struct StubCfg' crates/verify/tests/driver_test.rs`)은 지금 `/api/settings`에 늘 500으로 답한다. `StubCfg`에 설정 응답 칸을 더해(기본값은 지금과 같은 500, 값을 주면 그 본문으로 200) 설정 값을 줄 수 있게 한다 — 기존 테스트는 기본값이라 그대로다. 기존 `precheck_open_workers_reads_setting`이 설정 값을 주는 법이 따로 있으면 그것을 쓴다.
  - `driver_test.rs` `single_worker_precheck_*`(직접 띄우는 방식의 `Target`은 이 테스트 틀로 만들 수 없다 — `Target::attach`는 늘 `attached`가 참이다. 그 길은 Task 5의 `measurement_truth_test`가 돈다): 설정 값 20·2000에 `SingleWorker(20)` → `Run` · 값 19 → `Skip`이고 글이 `대상 설정(부하기당 VU 수 19)으로는 VU 20이 부하기 여러 대로 나뉜다` · `/api/settings`가 500 / 키 없음 / 값이 글자 → `Fail(SETTINGS_READ_FAILED)` · `pool`이 참 → `Skip(SKIP_POOL)`이고 `/api/settings` 요청 0 · `attached`가 참이고 값 2000 → `Run`.
  - `driver_test.rs` `report_queries_plain_and_steady`: `fixed`(짧은 판의 첫 시험) → `[("", "")]`. `errors` → `[("passed", "?sample=passed"), ("failed", "?sample=failed"), ("all", "?sample=all")]`. `steady_case(…)` → 여섯 개, 이 순서: `("passed", "?basis=whole&sample=passed")`, `("steady:passed", "?basis=steady&sample=passed")`, `("failed", …)`, `("steady:failed", …)`, `("all", …)`, `("steady:all", …)`.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test cases_test --test driver_test` → 컴파일 실패.
- [ ] **Step 3: 구현한다.** 기존 `CaseSpec {` 리터럴에 `steady: None`을 채우고(`grep -rn 'CaseSpec {' crates/verify crates/controller/tests/measurement_truth_test.rs`), `Prep`을 `match`하는 곳(`grep -rn 'Prep::' crates/verify/src`)에 갈래를 더한다.
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 5: 커밋** — `feat(verify): 시험 steady의 정의·사전 확인과 리포트를 두 기준으로 받기 (verify-timeaxis B1)`

---

### Task 2: 「유지 구간」 줄

**Files:**
- Modify: `crates/verify/src/compare.rs`, `crates/verify/src/driver.rs`(`CaseResult.steady`), `crates/verify/src/report.rs`(`band_row`·`item_row`·`case_json`)
- Test: `crates/verify/tests/compare_test.rs`, `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 1의 `CaseSpec.steady`·`steady_key`·`steady_case`·`compare_with_seconds_at`의 `posted_wall_ms`.
- 유지 구간 줄의 응답 시간·표준편차 허용 폭은 기존 함수(`body_a_us(spec.id, …)`·`stdev_a_us(spec.id)`)를 그대로 쓴다(spec R26 — 표의 `steady` 줄은 Task 5). `tolerance.rs`는 이 task에서 바뀌지 않는다.
- Produces (`compare.rs`):
  - `pub const SECTION_STEADY: &str = "유지 구간";`
  - `pub fn steady_info(spec: &CaseSpec, log: &CaseLog, reports: &BTreeMap<String, Value>) -> Option<Value>` — `raw.json`에 싣는 값 `{"start_sec": i64, "end_sec": i64, "measured_seconds": f64 또는 null}`. `start_sec`·`end_sec`은 기준 초부터 센 번호. `spec.steady`가 `None`이거나 구간의 두 끝을 쓸 수 없으면(아래 「쓸 수 없는 구간」) `None`.
  - `compare_case_with_seconds`가 `spec.steady`이면 기존 줄(초별 줄 포함) 뒤에 「유지 구간」 줄을 붙인다(R10a — run 전체 줄이 맨 위).
- Produces (`driver.rs`): `CaseResult`에 `pub steady: Option<Value>` — 비교가 `Compared`일 때 `steady_info`의 값, 아니면 `None`. `case_json`이 `"steady"` 키로 싣는다(없으면 키 생략).
- Produces (`report.rs`): 요약 표의 「응답 시간 최대 차이」(`latency_diff_text`)는 띠 줄(`item.band`가 `Some`)을 고르지 않는다(「구간 시작」은 응답 시간이 아니다). `band_row`가 두 한계와 값을 `item.unit`으로 찍는다(지금은 `Unit::Count` 고정). `Unit::Count`인 띠 줄의 그림은 바뀌지 않는다. `item_row`의 덧말 줄 조건을 「소제목이 `SECTION_SECONDS` 또는 `SECTION_STEADY`」로 넓힌다(spec R23). 다른 소제목의 줄은 그대로다.

**낱말.** 아래에서 `ramp`·`hold`·`discard`는 `SteadyDef`의 세 값, 「유지 리포트」는 `reports[steady_key(첫 표본)]`, 「전체 리포트」는 `reports[첫 표본]`, 기준 초 `B` = `base_second(log)`, 첫 읽기 `R` = 기록의 `wall_read_us` 최솟값 ÷ 1000(ms, 내림), `P` = `posted_wall_ms`(구동부가 run을 만들기 직전에 읽은 벽시계 ms).

**쓸 수 없는 구간(R24).** 유지 리포트의 `basis.window.start_ms`·`end_ms`가 정수가 아니거나, `start_ms.div_euclid(1000)`·`end_ms.div_euclid(1000)` 가운데 하나라도 `[정답 기록의 첫 초 − 60, 끝 초 + 60]` 밖이거나(첫 초·끝 초는 `wall_sent_us`가 있는 기록의 것, 없으면 `B`), `start_ms >= end_ms`인 경우. 범위는 `STRAY_SECS`를 쓴다.

**줄(모두 `section = Some(SECTION_STEADY)`, 이 순서).** `lo = start_ms.div_euclid(1000)`, `hi = end_ms.div_euclid(1000)`, 「구간 안 기록」 = `wall_sent_us`의 초가 `[lo, hi)`인 기록.

| # | 라벨 | 값 |
|---|---|---|
| 1 | `기준 블록: 기대와 다른 칸` | 기대값 0(`handicap_zero`). 다른 칸 수: 유지 리포트 `basis.selected` ≠ `"steady"` · `basis.state` ≠ `"measured"` · `basis.t0_estimated` ≠ `false` · 전체 리포트 `basis.selected` ≠ `"whole"`. 키가 없는 칸도 다른 칸이다. 덧말에 다른 칸 이름을 쉼표로(`유지 selected`·`유지 state`·`유지 t0_estimated`·`전체 selected`). 두 리포트 어느 쪽이든 `basis`가 객체가 아니면 값 NaN |
| 2 | `유지 구간의 두 끝` | **쓸 수 없는 구간일 때만.** 기대값 0, 값 NaN, 덧말 `리포트의 유지 구간(basis.window)이 없거나 정답 기록의 앞뒤 60초 밖임(값은 싣지 않음)`. 이 줄을 냈으면 3–10을 만들지 않는다(spec R24) |
| 3 | `측정 초 수` | 띠 `[hold − discard − 1, hold − discard]`(`band_item`), 값 = `basis.window.measured_seconds`(없으면 NaN) |
| 4 | `구간 시작` | 띠, 단위 `Unit::Millis`. 아래 한계 `P + (ramp + discard) × 1000 − B × 1000`(`P`가 `None`이면 NaN — 그 줄은 「불일치」), 위 한계 `R + (ramp + discard) × 1000 + 1000 − B × 1000`, 값 `start_ms − B × 1000`(모두 기준 초부터 센 ms. `i64`·`f64`로 계산한다 — run을 만든 시각은 기준 초보다 1초 넘게 앞설 수 있어 아래 한계가 음수가 된다) |
| 5 | `요청 수` · 상태 코드별 줄 · `오류 수` · `상태 코드 합계 = 요청 수` | 정답 = 구간 안 기록(`truth_codes`·`error_count`), 값 = 유지 리포트의 `summary.count`·`status_distribution`·`summary.errors`. 상태 코드 줄은 `status_items("", …)`(`EXTRA_ROWS` 규칙을 그대로 받는다) |
| 6 | `구간 안 초별 합계 = 요청 수` | 항등식(`identity_item`): 유지 리포트 `windows` 가운데 `ts_second`가 `[lo, hi)`인 줄의 `count` 합 ↔ `summary.count` |
| 7 | 표본마다 `{접두}응답 시간 표본 수` | 정답 = 구간 안 기록 가운데 그 표본(`resolve_sample(name, 그 표본의 유지 리포트)` → `in_sample_record`)이고 `last_us`가 있는 수, 값 = 그 표본의 유지 리포트 `windows` 가운데 구간 안 줄의 `n` 합 |
| 8 | 표본마다 `{접두}본문까지 최소`…`최대`(일곱) | `stat_items`를 그대로 쓴다: 정답 = 7의 기록의 `last_us`, 값 = 그 표본의 유지 리포트 `summary.stats`, `k` = 그 기록 가운데 새 연결 수, `a_us` = `body_a_us(spec.id, stat)` |
| 9 | 표본마다 `{접두}본문까지 표준편차` | `stdev_item`을 그대로 쓴다(정답 = 7의 기록) |
| 10 | `초당 요청 수` | 정답 = 구간 안 기록 수 ÷ `measured_seconds`(리포트 값 — 나누는 길이가 구간 길이인지를 본다, spec R31), 값 = 유지 리포트 `summary.rps`, 한계 = 정답 × `tol.rate_rel()` 양쪽. `measured_seconds`가 없거나 0 이하면 정답·값 NaN의 「불일치」 |

- 8·9의 `stat_items`·`stdev_item`은 소제목 없는 줄을 돌려준다 — 받은 줄에 `section = Some(SECTION_STEADY)`를 채워 붙인다(`with_section`).
- 7–9는 표본 순서대로 한 표본의 7·8·9를 잇는다(접두는 `sample_prefix(name, true)`).
- 6·7의 합은 `windows`를 한 번 훑어 내는 도우미 `fn window_sum_in(report: &Value, lo: i64, hi: i64, key: &str) -> f64`로 낸다 — `windows`가 배열이 아니면 NaN, 칸이 없는 줄은 NaN을 더한다, 합은 `fold(0.0, add)`. 맵·벡터를 만들지 않는다.
- 8의 `k`(새 연결 수)는 구간 안 기록만 센다. 5·6·10은 첫 표본의 유지 리포트를 읽는다(R10의 건수는 표본과 무관하다).
- 띠 줄에 쓰는 `band_item`은 지금 `u64` 두 한계·`Unit::Count`만 받는다. 단위와 `f64` 한계를 받는 `fn band_item_in(label: &str, unit: Unit, lo: f64, hi: f64, measured: f64) -> Item`을 더하고 `band_item`은 그것을 부르게 한다(기존 띠 줄의 값은 그대로).
- 표본의 유지 리포트가 맵에 없으면 `Value::Null`로 읽는다(줄마다 NaN). `resolve_sample`이 실패하면 지금의 `latency_items`처럼 그 시험이 「실행 실패」다.
- 구간 안 기록이 0건이면 8·9는 만들어지지 않는다(`stat_items`·`stdev_item`의 기존 규칙). 5·7이 정답 0과 맞대어진다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`compare_test.rs`). 시험 정의는 `steady_case(20, SteadyDef { ramp_secs: 5, hold_secs: 20, discard_secs: 5 })`. 도우미 `steady_fixture()`를 새로 만든다(조각 A의 `build_seconds`는 읽기 시각·오류 수가 달라 쓰지 않는다):
  - 로그: 기준 초 `1_700_000_000`. 초 0–25(26개)에 초마다 기록 120건, 그 초 안의 순번 `k`가 3의 배수면 500·아니면 200(초마다 500이 40건). 모든 기록의 `wall_read_us`는 그 초의 400ms, `wall_sent_us`는 그 초의 500ms, `head_us`·`last_us`는 10,000(벽시계 칸과 경과 시간 칸은 서로 맞출 필요가 없다).
  - 전체 리포트 셋(`passed`·`failed`·`all`): 기존 `report(…)` 도우미로 만들고 표본마다 그 표본의 수(2,080·1,040·3,120)로 `latency_basis.steps[0]`의 `header`·`body` 건수를 맞춘다(`report`는 표본과 무관하게 전체 건수를 넣는다). `windows`는 아래 「초 줄」 26개(`report`가 넣는 줄 하나를 갈음한다), `basis`는 `{"selected": "whole", "state": "measured", "t0_estimated": false}`.
  - 유지 리포트 셋: 유지 구간 `[11, 25)` — `basis.window`의 `start_ms` = (기준 초 + 11) × 1000, `end_ms` = (기준 초 + 25) × 1000, `measured_seconds` 14, `basis.selected` `"steady"`·`state` `"measured"`·`t0_estimated` `false`. `summary`(건수 1,680·오류 560·`rps` 120.0)·`status_distribution`(200: 1,120 · 500: 560)·`summary.stats`(표본마다)는 구간 안 14초의 값, `windows`는 같은 「초 줄」 26개.
  - 초 줄(초 `s` = 0–25, 두 기준이 같다): `ts_second` = 기준 초 + `s`, `step_id` = `STEP_ID`, `count` 120, `error_count` 40, `status_counts` `{"200": 80, "500": 40}`, `p50_ms`·`p95_ms`·`p99_ms` 10, `mean_us` 10,000, `n`은 표본마다 `passed` 80 · `failed` 40 · `all` 120.
  - 허용 폭 `Tolerances::uniform(2_000, 20, 0.005).with_edge_margin_ms(100)`. `posted_wall_ms`는 기준 초의 100ms(기준 초 × 1000 + 100 — 첫 읽기보다 300ms 앞).
  - `steady_all_match`: 모든 줄 「일치」. 소제목 「유지 구간」의 첫 줄이 `기준 블록: 기대와 다른 칸`, 이어 `측정 초 수`(띠 14–15, 값 14)·`구간 시작`(단위 `Unit::Millis`, 띠 10,100–11,400, 값 11,000), `요청 수`의 정답·값이 1,680. 「유지 구간」 줄이 초별 줄 뒤에 있다. 「유지 구간」 소제목에 라벨이 정확히 `초별 합계 = 요청 수`인 줄과 `헤더까지`를 포함하는 라벨이 없다.
  - `steady_start_one_second_early_is_count_mismatch`(R18): 유지 리포트 셋의 `start_ms`를 1,000 줄임 → 「유지 구간」의 `요청 수`가 「불일치」(정답 1,800)이고 `구간 시작`도 값 10,000이 띠 10,100–11,400 밖이라 「불일치」.
  - `steady_start_five_seconds_early_is_band_mismatch`(R18): `start_ms`를 5,000 줄임 → `구간 시작`이 「불일치」.
  - `steady_start_band_limits`: 기준 초를 `B`라 할 때 `posted_wall_ms` = (B − 1) × 1000 + 950, 모든 기록의 `wall_read_us`를 그 초의 100ms로 바꾸면(첫 읽기 = B × 1000 + 100) 띠는 9,950–11,100이다(폭 1,150). `start_ms`의 값(기준 초부터)이 9,950이면 `구간 시작`이 「일치」, 9,949면 「불일치」, 11,100이면 「일치」, 11,101이면 「불일치」(이 넷에서는 `구간 시작` 줄만 본다). `posted_wall_ms`가 `None`(`compare_with_seconds`로 부름)이면 `구간 시작`이 「불일치」이고 다른 「유지 구간」 줄은 「일치」.
  - `steady_measured_seconds_band`: `measured_seconds` 13 → 「불일치」, 15 → 「일치」, 16 → 「불일치」.
  - `steady_basis_fields`: 유지 리포트의 `state`를 `"estimated"`로 → `기준 블록: 기대와 다른 칸` 값 1·덧말 `유지 state`. 전체 리포트의 `selected`를 `"steady"`로 → 값 1·덧말 `전체 selected`. `t0_estimated`를 `true`로 → 값 1.
  - `steady_window_unusable`(Review Focus 1): `basis.window`를 지움 / `start_ms`를 `9_000_000_000_000_000`으로 / `start_ms`를 `-5`로 / `start_ms`와 `end_ms`를 맞바꿈 — 네 경우 모두 `유지 구간의 두 끝`이 NaN 「불일치」이고, 「유지 구간」 소제목에 `측정 초 수`·`구간 시작`·`요청 수`가 없고, `steady_info`가 `None`이며, 모든 줄의 라벨·덧말에 `9000000000`·`1700000`이 없다.
  - `steady_report_parts_missing`(Review Focus 2): 유지 리포트 셋에서 `windows`를 지움 → `구간 안 초별 합계 = 요청 수`와 세 표본의 `응답 시간 표본 수`가 NaN 「불일치」. `summary`를 지움 → `요청 수`·`오류 수`·`초당 요청 수`가 NaN 「불일치」이고 표본마다 `본문까지 응답 시간 통계` 한 줄이 「불일치」. `basis`를 지움 → `기준 블록: 기대와 다른 칸`이 NaN 「불일치」이고 `유지 구간의 두 끝`이 있다. 유지 리포트 셋을 맵에서 뺌 → 죽지 않고 `Compared`이며 「유지 구간」에 「불일치」가 있다.
  - `steady_window_without_records`(Review Focus 3): 구간을 `[26, 40)`으로(끝 초 + 60 안) → `요청 수`의 정답 0, `통과한 요청 본문까지 p50` 줄이 「유지 구간」에 없다(`steady_all_match`에서는 그 줄이 있다는 것을 함께 단언한다). `measured_seconds`를 0으로 → `초당 요청 수`가 NaN 「불일치」.
  - `steady_sample_rows`: 「유지 구간」에 `통과한 요청 응답 시간 표본 수`(정답 1,120)·`실패한 요청 응답 시간 표본 수`(560)·`모든 요청 응답 시간 표본 수`(1,680)와 `통과한 요청 본문까지 표준편차`가 있다. 유지 `passed` 리포트의 `summary.stats.stdev_us`를 2배로 → 그 줄만 「불일치」.
  - `steady_rate`: 유지 리포트 `summary.rps`가 120.0이면 「일치」, 130.0이면 「불일치」.
  - `steady_off_adds_no_rows`: `spread_case(20, 20)`의 결과에 소제목 「유지 구간」 줄이 0개이고 `steady_info`가 `None`.
  - `steady_info_is_relative`: `steady_info`가 `{"start_sec": 11, "end_sec": 25, "measured_seconds": 14.0}`.
  - `report_test.rs`: `band_row_is_not_a_latency_diff`(띠 밖인 `구간 시작` 줄과 차이 300µs인 `본문까지 p50` 줄이 든 시험의 요약 표 「응답 시간 최대 차이」가 p50 줄의 차이다) · `steady_note_row_is_drawn`(소제목 「유지 구간」이고 덧말이 `유지 state`인 「불일치」 줄의 HTML에 `note-row`와 그 글이 있고, 소제목이 없는 같은 줄에는 `note-row`가 없다) · `band_row_uses_item_unit`(단위 `Unit::Millis`·띠 10,100–11,400·값 11,000인 줄의 HTML에 `10,100`·`11,400`·`11,000`과 ms 단위 글자가 `fmt_value(…, Unit::Millis)`와 같게 들어 있고, 단위 `Unit::Count`인 띠 줄의 HTML은 이 변경 전과 같다 — 기존 띠 줄 테스트가 그대로 통과) · `raw_json_carries_steady`(`CaseResult.steady`가 `Some`이면 그 시험에 `steady` 객체, `None`이면 키 없음).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test compare_test --test report_test` → 컴파일 실패.
- [ ] **Step 3: `compare.rs`의 「유지 구간」 줄·`steady_info`를 구현한다.**
- [ ] **Step 4: `CaseResult.steady`·`case_json`·`band_row`·`item_row`의 덧말 줄 조건을 구현한다.** 기존 `CaseResult {` 리터럴에 `steady: None`을 채운다(`grep -rn 'CaseResult {' crates/verify crates/controller/tests/measurement_truth_test.rs`).
- [ ] **Step 5: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 6: 되돌려 확인** — ① 구간 안 기록 고르기를 「모든 기록」으로 Edit → `steady_all_match`가 실패하는지 → 되돌림 ② 「쓸 수 없는 구간」의 60초 범위 검사를 지움 → `steady_window_unusable`이 실패하는지 → 되돌림.
- [ ] **Step 7: 커밋** — `feat(verify): 유지 구간 기준 리포트를 정답 서버 기록과 맞댄다 (verify-timeaxis B2)`

---

### Task 3: `over60` 시험

**Files:**
- Modify: `crates/verify/src/cases.rs`, `crates/verify/src/compare.rs`, `crates/verify/src/seconds.rs`, `crates/verify/src/driver.rs`
- Test: `crates/verify/tests/cases_test.rs`, `crates/verify/tests/compare_test.rs`, `crates/verify/tests/seconds_test.rs`, `crates/verify/tests/driver_test.rs`, `crates/verify/tests/report_test.rs`(`CaseResult {` 리터럴에 `over60: false` 채우기만)

**Interfaces:**
- Consumes: Task 1의 `read_setting_i64`·`Prep`·`compare_with_seconds_at`.
- Produces (`cases.rs`):
  - `CaseSpec`에 `pub over60: bool`(`base`는 `false`), `Prep`에 `BackstopGrace(u32)`.
  - `pub fn over60_case() -> CaseSpec` — id `over60`, 제목 `60초를 넘는 응답`, 조건 글 `첫 요청은 61초, 나머지는 10ms · 응답은 초 가운데 구간에만 · VU 3 · 10초 · HTTP 타임아웃 90초`. 동작 `Behavior { avoid_edge: true, ..plain(if r.seq == 0 { 61초 } else { 10ms }, 200) }`. run 설정 `{"vus": 3, "duration_seconds": 10, "latency_basis": "body", "http_timeout_seconds": 90}`, `duration_secs = 10`. `samples = &[""]`, `seconds = true`, `stdev = true`, `over60 = true`, `prep = Prep::BackstopGrace(60)`, `latency = LatencyMode::Judged`, `structure: None`. **이 task에서는 묶음에 넣지 않는다.**
- Produces (`seconds.rs`): `ReportSecond`에 `pub capped: bool` — 그 초의 `windows` 줄 가운데 `capped`가 `true`인 줄이 있다(키가 없으면 거짓).
- Produces (`driver.rs`):
  - `precheck`의 `Prep::BackstopGrace(min)`: 풀 모드 검사보다 **먼저** 본다(`precheck` 맨 앞의 「준비가 있으면 풀 모드는 건너뜀」을 갈래 안으로 옮긴다 — `CapacityVus`·`OpenWorkers`·`SingleWorker`의 결과는 그대로). `GET /api/settings`에서 `run_backstop_grace_seconds`의 값을 읽어, 못 읽으면 `Precheck::Fail(SETTINGS_READ_FAILED)`, `min`보다 작으면 `Precheck::Skip("대상 설정(run 감시 여유 {v}초)이 61초 응답을 기다리기에 짧다({min}초 이상이어야 한다)")`, 아니면 `Run`. 설정 읽기는 Task 1의 `read_setting_i64`.
  - `CaseResult`에 `pub over60: bool`(시험 정의의 값).
  - `run_suite_with`의 `match spec.prep`은 `BackstopGrace`를 설정을 바꾸지 않는 갈래(`_ => execute(…)`)로 보낸다.
- Produces (`compare.rs`):
  - `pub const NO_OVER60_REASON: &str = "60초를 넘는 응답이 기록되지 않음";`, `pub const NEAR_CAP_REASON: &str = "59초 이상 60초 미만인 응답이 있어 잘림을 판정할 수 없음";`
  - `compare_case_with_seconds`: `spec.over60`이면 `off_zone` 검사 다음에, `last_us`가 59,000,000 이상 60,000,000 미만인 기록이 있으면 `ExecFailed(NEAR_CAP_REASON)`, 60,000,000 이상인 기록이 없으면 `ExecFailed(NO_OVER60_REASON)`.
  - `latency_items`는 본문까지·헤더까지 정답 표본을 늘 `CAP_US`로 자른다(`.min(CAP_US)`). 60초를 넘는 표본이 없는 시험의 값은 그대로다.
  - `spec.over60`일 때 달라지는 줄:
    - `본문까지 최대`·`헤더까지 최대`: 기대값 60,000,000과 차이 0(`lower = upper = Some(0.0)`, `Reference::Expected`, `Source::Handicap`). 리포트에 값이 없으면 NaN 「불일치」.
    - `본문까지 표준편차` 다음에 한 줄 `잘림 표시` — 기대값 1(단위 `Unit::Count`, `Reference::Expected`, `Source::Handicap`), 값 = `summary.stats.capped`가 `true`면 1·`false`면 0·키가 없거나 불리언이 아니면 NaN.
    - 초별 줄: `요청이 있는 초 수`와 건수 넷은 그대로, 응답 시간 넷(`SECOND_STATS`)은 만들지 않고 그 자리에 `잘림 표시가 붙은 초 수` — `count_item`: 정답 = 60,000,000µs 이상인 표본이 든 정답 초의 수, 값 = `capped`가 참인 리포트 초의 수, 덧말 `정답 서버의 실제 최대 {자르지 않은 본문까지 최대를 fmt_value(…, Unit::Micros)로}`(spec R27 — 소제목 「초별」이라 덧말 줄이 그려진다). 리포트에 `windows`가 없으면 이 줄도 NaN 「불일치」.
  - `second_rows_from`의 `handicap` 객체에 `"capped": bool`을 더한다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `cases_test.rs` `over60_case_definition`: id·제목·조건 글·`samples == [""]`·`seconds`·`stdev`·`over60`·`prep == Prep::BackstopGrace(60)`·`profile == json!({"vus": 3, "duration_seconds": 10, "latency_basis": "body", "http_timeout_seconds": 90})`, 순번 0의 동작이 지연 61초·200·`avoid_edge`, 순번 1이 10ms·200·`avoid_edge`.
  - `seconds_test.rs` `report_seconds_reads_capped`: 한 초의 줄 둘 가운데 하나만 `capped: true` → `capped` 참. `capped` 키가 없는 초 → 거짓.
  - `driver_test.rs`(가짜 대상을 쓰는 기존 `precheck` 테스트 틀 — `grep -n 'Prep::OpenWorkers' crates/verify/tests/driver_test.rs`):
    - `backstop_precheck_runs_at_or_above_min`: 설정 값 60·120 → `Precheck::Run`.
    - `backstop_precheck_skips_below_min`: 값 59 → `Precheck::Skip`이고 글이 `대상 설정(run 감시 여유 59초)이 61초 응답을 기다리기에 짧다(60초 이상이어야 한다)`.
    - `backstop_precheck_fails_when_unreadable`: `/api/settings`가 500 / 그 키가 없는 목록 / 값이 글자 → 셋 다 `Precheck::Fail(SETTINGS_READ_FAILED)`.
    - `backstop_precheck_ignores_pool_and_attach`: `pool`·`attached`가 참인 대상에서도 값 120이면 `Run`.
    - `precheck_other_preps_unchanged`: 풀 모드 대상에서 `CapacityVus`·`OpenWorkers`·`SingleWorker`가 여전히 `Skip(SKIP_POOL)`이고 `/api/settings` 요청이 0이다.
  - `compare_test.rs`. 도우미 `over60_fixture()`: 기준 초에서 초 0–10에 초마다 기록 100건(10ms, 200, `wall_sent_us`는 그 초의 500ms), 초 61에 기록 1건(`last_us`·`head_us` 61,000,000 — 순번 0), 그에 꼭 맞는 리포트 하나(`summary.stats`: `max_us` 60,000,000 · `capped` true · `mean_us`·`stdev_us`·백분위는 60초로 자른 표본의 값, `latency_basis.steps[0].header`도 같은 값, `windows`의 초 61 줄에 `capped: true`). 허용 폭 `Tolerances::uniform(2_000, 20, 0.005).with_edge_margin_ms(100)`.
    - `over60_all_match`: 모든 줄 「일치」. `본문까지 최대`가 기대값 줄(`reference == Reference::Expected`, 정답 60,000,000). `잘림 표시`의 정답 1·값 1. `잘림 표시가 붙은 초 수`의 정답 1·값 1이고 덧말이 `정답 서버의 실제 최대 `로 시작한다. 소제목 「초별」에 `초별 평균: 한계를 넘은 초`가 없다.
    - `over60_capped_false_is_mismatch`(R18): `summary.stats.capped`를 `false`로 → `잘림 표시`가 「불일치」(값 0). 키를 지움 → NaN 「불일치」.
    - `over60_max_61s_is_mismatch`(R18): `summary.stats.max_us`를 61,000,000으로 → `본문까지 최대`가 「불일치」. 헤더까지 쪽 `max_us`를 61,000,000으로 → `헤더까지 최대`가 「불일치」.
    - `over60_truth_is_capped`: 리포트의 `stdev_us`를 자르지 **않은** 표본의 값으로 바꾸면 `본문까지 표준편차`가 「불일치」(60초로 자른 정답과 맞댄다는 것). 평균은 단언하지 않는다 — 이 도우미에서 자른 평균(71,000,000 ÷ 1,101)과 자르지 않은 평균(72,000,000 ÷ 1,101)의 차이는 1,000,000 ÷ 1,101 = 908.3µs라 허용 폭 2,000µs 안이다.
    - `over60_capped_second_count`: 리포트 초 61 줄의 `capped`를 지움 → `잘림 표시가 붙은 초 수`가 「불일치」(값 0). 초 3 줄에 `capped: true`를 더함 → 「불일치」(값 2).
    - `over60_without_long_sample_is_exec_failed`(Review Focus 4): 초 61 기록을 뺌 → `ExecFailed(NO_OVER60_REASON)`.
    - `over60_near_cap_is_exec_failed`: `last_us` 59,500,000인 기록을 더함 → `ExecFailed(NEAR_CAP_REASON)`.
    - 정답 표본을 늘 60초로 자르는 변경이 기존 시험의 줄을 바꾸지 않는다는 것은 기존 테스트(`compare_test.rs`·`compare_structured_test.rs` 전부)가 고치지 않은 채 통과하는 것으로 본다(새 테스트를 더하지 않는다).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test cases_test --test seconds_test --test driver_test --test compare_test` → 컴파일 실패.
- [ ] **Step 3: `cases.rs`·`seconds.rs`·`driver.rs`를 구현한다.** 기존 `CaseSpec {`·`CaseResult {`·`ReportSecond {` 리터럴에 새 칸을 채우고, `Prep`을 `match`하는 곳(`grep -rn 'Prep::' crates/verify/src`)에 갈래를 더한다.
- [ ] **Step 4: `compare.rs`를 구현한다.**
- [ ] **Step 5: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 6: 되돌려 확인** — ① `latency_items`의 `.min(CAP_US)`를 지움 → `over60_all_match`가 실패하는지 → 되돌림 ② `precheck`의 `BackstopGrace` 갈래를 풀 모드 검사 뒤로 옮김 → `backstop_precheck_ignores_pool_and_attach`가 실패하는지 → 되돌림.
- [ ] **Step 7: 커밋** — `feat(verify): 시험 over60의 정의와 60초 잘림 줄 (verify-timeaxis B3)`

---

### Task 4: 보고서 글

**Files:**
- Modify: `crates/verify/src/report.rs`
- Test: `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 2의 `CaseResult.steady`, Task 3의 `CaseResult.over60`.

**켜는 조건(시험 id 글자로 찾지 않는다).** `steady_judged` = `CaseResult.steady`가 `Some`인 시험이 있다(판정까지 갔고 구간의 두 끝을 쓸 수 있었다). `steady_all_match` = 그런 시험이 있고 모두 줄이 전부 「일치」. `over60_judged` = `over60`이 참이고 `Compared`인 시험이 있다. `over60_all_match` = `over60`이 참인 시험이 있고 모두 `Compared`이며 줄이 전부 「일치」.

**보고서 글(정확한 문장).**

- 「측정 정의」 — `steady_judged`일 때 「표준편차」 항목 뒤에:
  `("유지 구간 기준", "유지 구간을 준 run은 리포트를 run 전체 기준과 유지 구간 기준으로 따로 받아 각각 맞댄다. 유지 구간의 두 끝은 리포트가 알려 준 값을 쓰고, 정답 쪽은 응답을 내보낸 초가 그 구간에 드는 기록만 골라 건수와 응답 시간을 다시 계산한다. 두 끝이 맞는 자리인지는 「측정 초 수」와 「구간 시작」 행이 아래–위 한계로 따로 본다. 「구간 시작」의 아래 한계는 검증 도구가 run을 만들기 직전의 시각에, 위 한계는 정답 서버가 첫 요청을 읽은 시각에 1,000ms를 더한 값에 각각 상승 시간과 앞부분 버림을 더한 것이며 값은 시험의 첫 초부터 센 ms이다. 유지 구간 기준에서는 본문까지 통계만 맞댄다.")`
- 「측정 정의」 — `over60_judged`일 때 그 뒤에:
  `("60초를 넘는 응답", "Handicap은 응답 시간을 60초까지만 기록한다. 60초를 넘은 요청이 있으면 리포트에 잘림 표시가 켜지고 최대는 60초로 나온다. 이 시험에서 정답 쪽은 표본을 60초로 자른 뒤 평균·백분위·표준편차를 계산해 맞대고, 「잘림 표시」(1 = 켜짐)와 최대는 기대값과 맞댄다. 「잘림 표시가 붙은 초 수」는 리포트의 초별 값에서 잘림 표시가 붙은 초의 수를 60초 이상인 응답이 든 정답 쪽 초의 수와 맞댄다.")`
- 「결과 해석의 범위와 한계」 — `steady_judged`일 때 초별 문장 둘 뒤에: `유지 구간 기준은 부하기 한 대로 돌린 VU 고정 run에서만 보았다.`
- 「확인된 것」 — `steady_all_match`일 때 기존 덧붙임 뒤에 ` 유지 구간 기준 리포트의 요청 수·오류 수·상태 코드별 수가 그 구간의 정답 서버 기록과 같았다.`, `over60_all_match`일 때 그 뒤에 ` 60초를 넘는 응답이 있는 run에서 잘림 표시가 켜지고 최대가 60초로 나왔다.`
- 「이 결과만으로 판단할 수 없는 것」의 `seconds_phrase` — `has_seconds`가 거짓이면 지금 글 그대로. 참이면 아래 조각을 이 순서로 `, `로 잇는다(빈 조각은 뺀다):
  1. `steady_judged`가 거짓: 전체 판 `유지 구간 기준` / 짧은 판 `유지 구간 기준·표준편차`. 참: 전체 판은 조각 없음 / 짧은 판 `표준편차`.
  2. `over60_judged`가 거짓일 때만 `60초를 넘는 응답`.
  3. `초 경계에 걸린 요청의 초 배정`.
  4. `steady_judged`일 때만 `부하기 여러 대의 유지 구간`.
  5. `스텝별 초별 값`.
  6. `over60_judged`일 때만 `60초를 넘는 응답의 통과·실패 판정`.
  두 시험이 없는 결과(조각 A만)에서는 지금 글과 글자 하나 다르지 않다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** (`report_test.rs`)
  - `timeaxis_b_absent_keeps_texts`: `spread`만 든 전체 판·짧은 판 결과의 HTML이 이 task 전과 같은 「판단할 수 없는 것」 구절(`유지 구간 기준, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 스텝별 초별 값` / 짧은 판 `유지 구간 기준·표준편차, 60초를 넘는 응답, …`)을 갖고 새 문장 다섯이 없다.
  - `steady_and_over60_texts`: `spread`·`steady`·`over60`이 모두 「일치」로 든 전체 판 결과 → 구절이 `초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값, 60초를 넘는 응답의 통과·실패 판정`, 「측정 정의」에 두 항목, 한계 문장, 「확인된 것」의 두 문장이 있다.
  - `steady_only_texts`: `steady`만 판정까지 간 전체 판 → `60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값`. 짧은 판에서 `steady`가 판정까지 감 → `표준편차, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값`.
  - `over60_skipped_or_failed_keeps_phrase`: `over60`이 「돌리지 않음」·「실행 실패」인 결과 → `60초를 넘는 응답`이 그대로 있고 `60초를 넘는 응답의 통과·실패 판정`·「60초를 넘는 응답」 정의 항목·확인 문장이 없다.
  - `steady_mismatch_has_no_confirmed_sentence`: `steady`에 「불일치」 줄 하나 → 「확인된 것」의 유지 구간 문장이 없다(정의 항목은 있다).
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-verify --test report_test`.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과를 확인한다** — `cargo nextest run -p handicap-verify` 전부 PASS.
- [ ] **Step 5: 모양 확인** — 표본 보고서 테스트(`grep -n 'VERIFY_SAMPLE_OUT' crates/verify/tests/report_test.rs`)의 표본에 `steady` 시험(「유지 구간」 줄 전부 + `구간 시작` 「불일치」 하나 + 덧말이 든 `기준 블록: 기대와 다른 칸` 「불일치」)과 `over60` 시험(기대값 줄 셋 + 덧말이 든 `잘림 표시가 붙은 초 수`)을 더하고, `VERIFY_SAMPLE_OUT=<스크래치패드 폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 만든 `report.html`을 폭 718px 브라우저에서 열어 표마다 `scrollWidth`가 `clientWidth`를 넘지 않는지 잰다. 잰 값을 보고에 적는다. 넘치면 멈춰 보고한다.
- [ ] **Step 6: 커밋** — `feat(verify): 유지 구간 기준·60초를 넘는 응답의 보고서 글 (verify-timeaxis B4)`

---

### Task 5: 두 시험을 묶음에 넣고 실측으로 상수 정하기, 문서 (orchestrator가 직접 한다)

**Files:**
- Modify: `crates/verify/src/cases.rs`(묶음), `crates/verify/src/tolerance.rs`, `scripts/measurement-tolerances.py`, `docs/dev/measurement-verification.md`, `crates/verify/CLAUDE.md`, spec §3.5 표
- Test: `crates/verify/tests/{cases_test,compare_test,driver_test}.rs`, `crates/controller/tests/measurement_truth_test.rs`

**Interfaces:**
- Consumes: Task 1–4 전부.
- Produces: 전체 판에 `spread_case(20, 20)` 바로 뒤 `steady_case(20, SteadyDef { ramp_secs: 5, hold_secs: 20, discard_secs: 5 })`, `over60_case()` 순서(시험 20개 — spec R29). 짧은 판은 `spread_case(5, 3)` 자리에 `steady_case(5, SteadyDef { ramp_secs: 0, hold_secs: 6, discard_secs: 1 })`(시험 6개 그대로 — spec R28). `tolerance.rs` 표의 `steady`·`over60` 줄(실측값).

조용한 PC에서 릴리즈 빌드를 여러 번 돌려야 해서 subagent에 맡기지 않는다. 돌리기 전에 이 PC의 다른 세션이 CPU를 쓰는지 본다(`ps -Ao %cpu,comm -r`의 앞 10줄). **Step 1–7은 커밋하지 않은 워킹 트리에서 하고, Step 9에서 한 번에 커밋한다.** 명령의 모양은 `docs/dev/measurement-verification.md` 「초별 값·표준편차(verify-timeaxis 조각 A)」의 것을 그대로 쓴다.

- [ ] **Step 0: 넣기 전 길이** — `cargo nextest run -p handicap-controller --test measurement_truth_test`를 3번 돌려 걸린 시간을 적는다.
- [ ] **Step 1: 테스트를 먼저 고친다** (tdd-guard)
  - 고칠 줄은 `grep -rn '"spread"\|"fanout_vu"\|cases\[\|short\[\|run_posts' crates/verify/tests crates/controller/tests/measurement_truth_test.rs`로 찾아 하나하나 읽는다. 짧은 판 목록 `[…, "steps", "spread", "fanout_vu"]` → `[…, "steps", "steady", "fanout_vu"]`, 전체 판 목록에 `"spread"` 다음 `"steady"`, `"over60"`. 조건 글 단언(`compare_test.rs`의 `condition_texts`)에 두 시험의 글을 더하고 짧은 판 `short[4].1`을 `steady`의 글(`… · VU 5 · 상승 0초 · 유지 6초(앞 1초 버림)`)로. 짧은 판은 개수·순번이 그대로다. 전체 판의 개수·순번에 기대는 단언이 있으면 같은 종류로 고친다. 아래 일곱은 미리 정해 둔다. 그 밖의 실패는 멈춰 원인을 본다.
  - `compare_test.rs` `suite_shapes`의 짧은 판 루프(모든 시험 `duration_secs == 3`·`duration_seconds == 3`): `steady`만 6·6, 나머지는 3·3, `vus`는 모두 5.
  - `cases_test.rs` `piece_b_ids_and_shapes`의 「`prep == Prep::None`」 루프: 거르는 id에 `steady`·`over60`을 더하고, 두 시험의 `prep`이 `Prep::SingleWorker(20)`·`Prep::BackstopGrace(60)`인 것을 단언한다.
  - `driver_test.rs`의 붙기 방식 짧은 판 테스트 셋(`confirmed_stop_continues_with_next_case`·`bad_scenario_id_requests_nothing_with_it`·`attached_short_suite_skips_fanout_vu`): 가짜 대상의 설정 응답을 `worker_capacity_vus` 2000이 든 목록으로 준다(Task 1의 `StubCfg` 칸). `run_posts == 5`와 실패 사유 단언은 그대로다. `attached_short_suite_skips_fanout_vu`의 `settings_hits == 0`은 1이 된다(`steady`가 한 번 읽는다).
  - `driver_test.rs`에 새 테스트 `steady_settings_unreadable_creates_no_run`: 설정 응답이 기본값(500)인 가짜 대상(`cfg(0, "completed", true)`)에 붙어 짧은 판을 `Bounds { only: Some("steady".to_string()), ..Bounds::default() }`로 돌리면 `steady`가 `ExecFailed(SETTINGS_READ_FAILED)`이고 `run_posts == 0`, `settings_hits == 1`.
  - `cases_test.rs` `only_spread_avoids_edge`(두 판과 `spread_case(20, 20)`의 시험 id를 한 `BTreeSet`에 모아 단언한다): 기대 목록을 `["over60", "spread", "steady"]`로 바꾸고 테스트 이름을 `timeaxis_cases_avoid_edge`로 바꾼다.
  - `measurement_truth_test.rs`: `spread`를 가리키는 곳을 `steady`로. `steady`에 대한 단언: 소제목 「초별」의 건수 줄 다섯과 소제목 「유지 구간」의 모든 줄이 「일치」, `측정 초 수`의 값이 4 또는 5, `c.steady.is_some()`, `통과한 요청 본문까지 표준편차` 줄이 「유지 구간」 안팎에 하나씩 있고 `measured`가 유한. 되돌려 확인(실제 기록으로): `steady`의 `reports`를 복제해 `steady:` 열쇠 셋의 `basis.window.start_ms`에서 1,000을 빼고 `compare_any`를 다시 부르면 「유지 구간」의 `요청 수`가 「불일치」. 기존 `wall_sent_us` 1초 옮기기 되돌려 확인은 `steady` 기록으로 그대로 둔다.
  - `compare_test.rs`에 `timeaxis_b_constants_are_pinned`를 더한다. 이 시점의 단언: 전체 판·짧은 판 `Tolerances::for_os`에서 `a_us("steady", Stat::P50)`이 `Some`이고 짧은 판의 `stdev_a_us("steady")`가 `None`(Step 6에서 값 하나하나의 `assert_eq!`로 바꾼다).
- [ ] **Step 2: 두 시험을 묶음에 넣는다** — `cases.rs`. `cargo nextest run -p handicap-verify`에서 `tables`가 `steady`·`over60`의 칸으로 실패하는 것을 확인한다(Step 6에서 채운다. `tables` 테스트는 고치지 않는다).
- [ ] **Step 3: 처음 돌려 보기** — 릴리즈 빌드(`cargo build --release -p handicap-verify -p handicap-controller -p handicap-worker`) 뒤 `--only steady --dump-requests`와 `--only over60 --dump-requests`를 한 번씩. 볼 것: 두 시험이 판정까지 간다 · `steady`의 건수 줄(run 전체·초별·유지 구간)이 모두 「일치」, `측정 초 수`가 14 또는 15, `구간 시작`이 띠 안(띠의 두 한계와 값을 적는다) · `over60`의 건수 줄과 `잘림 표시`·최대·`잘림 표시가 붙은 초 수`가 「일치」, run이 61초 남짓에 `completed`로 끝난다. 짧은 판 조건(디버그 빌드, `--suite short --only steady`)도 한 번. 건수가 어긋나거나 값이 띠 밖이거나 「실행 실패」면 덮지 말고 멈춰 보고한다.
- [ ] **Step 4: 스크립트** — `scripts/measurement-tolerances.py`:
  - `SHORT_P50_CASES`에 `steady`를 더한다(`spread`는 옛 `raw.json`을 읽을 수 있게 둔다).
  - 소제목 「유지 구간」의 응답 시간 줄은 같은 시험의 소제목 없는 줄과 같은 칸으로 모은다(spec R26): 지금은 소제목이 있으면 상수 이름을 `step_a_us`로 바꾼다(`grep -n 'const = "step_a_us"' scripts/measurement-tolerances.py`) — 소제목이 「유지 구간」이면 바꾸지 않고 칸 열쇠의 소제목도 빈 글자로 둔다. `--short` 갈래도 같다. 표준편차 줄은 라벨 끝으로 모으므로 그대로 합쳐진다(합쳐지는지 출력으로 확인한다).
  - 띠 줄(`구간 시작` — `raw.json` 항목의 `band_lower`가 `null`이 아닌 줄)은 `b_ms`를 내는 `millis` 줄 모음에서 뺀다. 스크립트의 줄 모음(`rows`)은 단위·차이만 들고 있으므로 띠 여부를 함께 적어 두어야 한다(`grep -n 'r\["unit"\] == "millis"' scripts/measurement-tolerances.py`).
  - `over60`의 `seconds` 배열로는 초별 응답 시간 차이를 내지 않는다(`second_diffs`를 부르지 않는다 — 초별 응답 시간을 판정하지 않는 시험이고, `seconds`의 정답 쪽은 60초로 자르지 않은 값이라 61초가 든 초에서 아래 한계 문제로 잡힌다). 시험 id 목록 `NO_SECOND_LATENCY_CASES = ("over60",)`로 둔다.
  - 기대값 줄(`raw.json` 항목의 `reference`가 `expected`인 줄 — `잘림 표시`·`over60`의 최대)은 단위와 무관하게 건수 줄처럼 차이가 0이 아니면 문제로 세고 상수를 내는 데 쓰지 않는다.
  - 기존 표의 출력이 그대로인지: 고치기 전후에 `docs/measurement/2026-12-07-macos-timeaxis/raw.json`으로 돌린 출력을 `diff`로 맞댄다.
- [ ] **Step 5: 허용 폭 실측 (spec R15)**
  - 전체 판 5번(릴리즈 빌드, 묶음 전체, `--dump-requests`), 짧은 판 10번(디버그 빌드, 묶음 전체).
  - 스크립트로 정한다: 전체 판 `steady`·`over60`의 본문까지·헤더까지 위쪽 여유(× 3, 100µs 단위, 최소 300), `steady`의 초별 평균·p50·p95 위쪽 여유(초별 p99는 정하지 않는다), `steady`·`over60`의 표준편차 양쪽 허용 폭, 짧은 판 `steady`의 p50 위쪽 여유. 실행마다 `구간 시작`의 값과 두 한계를 표로 모은다(상수를 내지 않는다 — 띠 밖이 한 번이라도 나오면 멈춘다).
  - 멈춰 보고하는 경우: 건수 줄이 한 번이라도 어긋남 · 띠 줄이 띠 밖 · 기존 18개 시험에 불일치(그 시험의 「깨어남 지연」과 함께) · 스크립트 종료 코드 1 · 전체 판 `steady`에서 위쪽까지 판정한 초가 10개 미만 · `over60`의 응답 시간 차이가 실행마다 크게 달라 3배 규칙의 값이 정답 값의 10%를 넘음(표본이 적어 흔들리는 것이면 조건을 바꿔야 한다 — 사용자에게 묻는다).
- [ ] **Step 6: 상수를 넣는다** — `tolerance.rs`의 표들에 `steady`·`over60` 줄. `timeaxis_b_constants_are_pinned`에 넣은 값 하나하나를 `assert_eq!`로 채운다. `cargo nextest run -p handicap-verify` 전부 PASS(`tables` 포함), `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --test measurement_truth_test` PASS.
- [ ] **Step 7: 상수를 넣은 뒤 확인**
  - `--only steady` 5번, `--only over60` 3번, 전체 판 2번, 짧은 판 테스트 3번(조각 A의 교훈 — 실측이 모두 일치여도 상수를 넣은 뒤 여러 번 더 돌린다). 모두 일치인지, 전체 판의 길이, 짧은 판 테스트의 길이를 Step 0과 맞대어 적는다.
  - 짧은 판 테스트는 커밋 게이트에서 돈다 — 위 3번에 더해 `cargo nextest run -p handicap-controller --test measurement_truth_test`를 20번 돌려 `구간 시작`·`측정 초 수`가 한 번도 띠를 벗어나지 않는지 본다(한 번이라도 벗어나면 멈춰 보고).
  - 붙기 방식: 워크트리의 릴리즈 컨트롤러를 따로 띄워(포트는 `lsof -nP -iTCP:<포트> -sTCP:LISTEN`의 출력이 빈 것을 읽은 뒤) `--controller http://127.0.0.1:<포트> --suite full --only steady`와 `--only over60`. 이어서 그 컨트롤러의 `run_backstop_grace_seconds`를 30으로 바꾸고(`PUT /api/settings/run_backstop_grace_seconds`) `--only over60` → 「돌리지 않음」이고 run이 만들어지지 않는지(보고서와 컨트롤러 로그). 같은 컨트롤러의 `worker_capacity_vus`를 10으로 바꾸고 `--only steady` → 「돌리지 않음」. 끝나면 `pgrep -f`로 찾은 내 컨트롤러만 끝낸다.
  - 보고서 모양: 전체 판 결과의 `report.html`을 폭 718px로 열어 `steady`·`over60` 표의 넘침을 잰다.
- [ ] **Step 8: 문서** — `docs/dev/measurement-verification.md`: 1절의 시험 수(20)·길이, 2절 붙기 방식에 「`over60`은 대상의 run 감시 여유가 60초 이상일 때만 돌고, 대상에 만드는 run 하나가 61초 남짓 걸린다. `steady`는 대상의 부하기당 VU 수가 20 이상일 때만 돌고 풀 모드 대상에서는 돌지 않는다」, 3절 끝에 소절 「유지 구간 기준·60초를 넘는 응답(verify-timeaxis 조각 B)」(시험 조건, 줄과 한계, `구간 시작` 실측 표와 명령, 허용 폭 표와 스크립트 출력, 상수를 넣은 뒤 확인), 4절에 유지 구간 기준에서 맞대지 않는 것(헤더까지 통계), 5절의 상수 목록. `crates/verify/CLAUDE.md`에 한 줄씩: 리포트가 준 구간의 두 끝은 대상이 준 값(60초 범위 검사 뒤에만 계산·표시) / 유지 구간을 준 run은 기준을 안 주면 유지 구간 리포트가 온다 — run 전체 줄은 `?basis=whole`로 받은 것만 읽는다. spec §3.5 표의 두 줄을 실측으로 확정한 조건으로 고치고 「상태」 줄을 갱신한다. 결과 보관: Step 7의 전체 판 결과 하나를 `docs/measurement/2026-12-07-macos-timeaxis-b/`에(`ls docs/measurement/2026-12-07-macos-timeaxis/`와 같은 구성).
- [ ] **Step 9: 커밋** — `feat(verify): steady·over60을 묶음에 — 허용 폭 실측값과 문서 (verify-timeaxis B5)`

---

## 마무리 (plan 밖 — `/finish-slice`)

- 최종 리뷰 `handicap-reviewer`, 보안 표면 grep(`finish-slice` §0)과 `security-reviewer`(리포트가 준 값으로 계산·표시하는 새 자리가 있다), 라이브 = Task 5의 전체 판·붙기 방식 실행.
- roadmap §B에 적을 것: 유지 구간 기준의 헤더까지 통계 · 부하기 여러 대·도착률 run의 유지 구간 · 60초 칸이 판정(SLO)에 미치는 규칙 · 구현 중 판단.
