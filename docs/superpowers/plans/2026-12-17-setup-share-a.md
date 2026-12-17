# 준비 스텝 실행 방식 조각 A — 서버·엔진·부하기 (setup-share A) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** run 설정 `setup_share`(`once`·`per_row`)가 있으면 컨트롤러가 부하 전에 준비 스텝을 정한 횟수만 실행하고, 받은 값과 쿠키를 모든 부하기의 VU·슬롯이 나눠 쓰게 한다.

**Architecture:** 엔진이 「준비 한 번 실행」과 「벌(값 + 쿠키)로 시작하는 VU」를 제공한다. 컨트롤러는 `spawn_run`을 동기(예약·검사)와 백그라운드(준비 K번 → 벌을 넣어 `enqueue`)로 나누고, 벌은 데이터셋 행 다음에 나눠 보낸다. `setup_share`가 없는 run은 지금 길 그대로다.

**Tech Stack:** Rust(tokio, reqwest 0.12.28 `cookie_provider`, tonic 0.12.3/prost 0.13, axum, sqlx SQLite), wiremock 테스트.

**Spec:** `docs/superpowers/specs/2026-12-17-setup-share-design.md`(US1·US2·US4·US5와 D1–D10·D13·D14 — 사용자 승인 2026-12-17, D14는 그 뒤 사용자 요구로 더함). 화면(D11·D12, US3, README, 유효성 배지 문구)은 조각 B이고, B의 plan은 A가 들어간 코드 위에서 따로 쓴다. **A와 B 사이에는 릴리즈하지 않는다.**

## 시작 전 확인 (orchestrator가 직접, 커밋 없음)

이 plan의 줄 번호는 **`worktree-usage-fixes-2c`의 `5672aff1`** 기준이다. 2c가 master에 머지되기 전에는 시작하지 않는다.

- [ ] 2c가 master에 들어갔는지 확인하고 이 브랜치를 master에 rebase한다.
- [ ] 빈 proto 번호를 확인한다: `Register` 11, `RunAssignment` 14, `ServerMessage` payload 6. 이미 쓰였으면 그다음 번호로 바꾸고 spec D6과 이 plan을 함께 고친다.
- [ ] `grep -n`으로 각 task의 「Files」 줄 번호를 다시 잡아 brief에 적는다. 함수가 사라졌거나 서명이 다르면 멈추고 plan을 고친다.
- [ ] `cargo build --workspace`와 `cd ui && pnpm install`로 준비한 뒤 첫 task를 시작한다.

## Global Constraints

- `setup_share` 키가 없는 run은 `profile_json`·배정 바이트·`spawn_run` 순서·준비 횟수가 지금과 같다(spec §4). 기존 테스트의 **단언**을 고쳐야 통과하면 고치지 말고 멈춰 보고한다. 새 칸을 채우는 줄, 아래 task가 이름을 적은 서명 변경은 예외다.
- 값: `"once"`·`"per_row"`. `K = 1` 또는 `min(준비 바인딩 row_count의 최댓값, Profile::concurrency_demand())`. 동시 실행 최대 `10`. 벌 하나의 쿠키 `50`개·`64 KiB`(`64 << 10`), 벌 하나 `1 MiB`(`1 << 20`), run 합계 `256 MiB`(`256 << 20`), 묶음은 인코딩 크기 `1 MiB`를 넘기 직전에 끊는다.
- proto: `Register.accepts_setup_bundles = 11`(bool), `RunAssignment.setup_bundle_count = 14`(uint32), `ServerMessage.setup_bundle_batch = 6`. proto `Profile`에는 싣지 않는다.
- 추출한 값·쿠키·주소·응답 본문은 로그·DB·오류 글·`Debug` 출력에 나오지 않는다. 새 로그 줄에는 run id, 부하기 이름, 개수, 고정 글자만 싣는다.
- `runs`·`pool` 잠금을 쥔 채 DB를 부르거나 벌을 복사·인코딩하지 않는다. 준비 표의 잠금은 `std::sync::Mutex`로 짧게 쥐고 `.await`를 넘기지 않는다.
- DB 마이그레이션 없음. `ui/src` 변경 없음(Task 8의 UI 테스트 파일 하나는 예외).
- 뒤 task가 쓸 함수는 `pub`으로 둔다 — 쓰는 곳이 아직 없는 `pub(crate)`는 `-D warnings`의 `dead_code`에 걸린다.
- 게이트: `cargo clippy --workspace --all-targets --features handicap-controller/in-process -- -D warnings`. 컨트롤러 테스트는 언제나 `cargo nextest run -p handicap-controller --features in-process`이고 실행된 테스트 수가 0이 아닌지 본다.
- **메모리**(D14): 벌 값은 프로세스마다 한 벌만 둔다. 반복·병렬 분기·보내는 줄마다 값을 복제하는 코드를 만들지 않고, 끝난 반복이 무엇이든 쥐고 남지 않게 한다.
- 커밋: `git commit -F <파일>`(끝에 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`), 파이프·`--no-verify` 금지, 단일 foreground 호출(600000 ms) 뒤 `git log -1`. 커밋 전에 `cargo build -p handicap-worker`를 끝내 둔다(게이트 도중 다른 cargo 금지).

### 문구 표 (글자 그대로)

| 이름 | 글자 |
|---|---|
| `per_row`인데 연결 없음(400) | `준비 스텝에서 쓰는 값이 데이터셋 열에 연결돼 있지 않아 '데이터 한 행에 한 번씩'을 쓸 수 없습니다` |
| 모르는 값(400) | `setup_share must be "once" or "per_row"` |
| 준비 실패 `once` | `준비 스텝에 실패해 부하를 시작하지 않았습니다. 「{스텝}」 스텝: {낱말}{괄호}` |
| 준비 실패 `per_row` | `준비 스텝에 실패해 부하를 시작하지 않았습니다. {K}번 중 {k+1}번째 실행, 「{스텝}」 스텝: {낱말}{괄호}` |
| 분류되지 않은 엔진 오류 | `준비 스텝에 실패해 부하를 시작하지 않았습니다.` |
| 쿠키 개수 상한 | `준비 스텝을 한 번 실행하는 동안 서버가 서로 다른 쿠키를 {n}개 보냈습니다. 실행 한 번에 50개까지만 쓸 수 있어 부하를 시작하지 않았습니다` |
| 쿠키 크기 상한 | `준비 스텝에서 받은 쿠키가 너무 큽니다(실행 한 번에 64 KiB까지)` |
| 벌 하나 상한 | `준비 스텝에서 받은 값이 너무 큽니다(실행 한 번에 1 MiB까지)` |
| 벌 합계 상한 | `준비 스텝에서 받은 값의 합이 너무 큽니다(256 MiB까지)` |
| 부하기 빠짐 | `준비하는 동안 부하기 {이름}이(가) 빠져 부하를 시작하지 않았습니다` |
| 옛 부하기 | `부하기 {이름}이(가) 옛 버전이라 준비 스텝 결과를 나눠 받을 수 없습니다 — 그 부하기를 새 버전으로 올리거나 준비 스텝을 『슬롯마다(VU마다) 한 번씩』으로 실행하세요` |
| 데이터 행 읽기 실패 | `데이터셋 행을 읽지 못해 부하를 시작하지 않았습니다` |
| 내부 오류(패닉) | `준비 스텝을 실행하다 내부 오류가 발생하여 부하를 시작하지 못했습니다` |

`{괄호}` = ` (401)`처럼 앞에 빈칸 하나. 상태 코드는 `status_assert`·`http_status`에만, 변수 이름은 `unknown_var`·`cast_failed`에만 싣고 그 밖에는 없다. 마지막 두 줄은 spec에 없는 글이라 사용자에게 보여 준다.

## Review Focus

1. **받은 값이 큰 벌 하나(1 MiB)를 많은 슬롯이 동시에 씀** — 부하기 메모리는 동시에 도는 수만큼 늘지 않아야 한다(복사하면 10,000개에 9.77 GiB) → Task 5 `in_flight_iterations_do_not_copy_bundle_values`.
2. **부하기가 벌을 받는 도중 연결이 끊기거나 약속보다 적게 받음** — 토큰 없이 부하를 시작하면 안 되고 run이 실패로 끝나야 한다 → Task 6 `short_bundles_fail_before_load`.
3. **준비하는 동안 다른 run을 만듦** — 묶인 부하기를 가져가지 않고 지금과 같은 「부하기 없음」 오류를 내며, 먼저 만든 run은 그대로 끝나야 한다 → Task 11 `second_run_while_preparing_does_not_steal_workers`.
4. **로그인 서버가 답하지 않음** — run 조회는 진행 수를 계속 보여 주고, 중단은 `http_timeout`을 기다리지 않고 끝나야 한다 → Task 11 `abort_during_hung_setup_is_prompt`.
5. **스텝 이름이 비었거나 수천 자** — 실패 사유가 읽을 수 있는 한 문장이어야 한다 → Task 8 `failure_text_handles_empty_and_long_names`.

REVIEW-GATE: APPROVED

---

### Task 1: 예약 풀기는 내 예약만 (D2)

지금도 있는 결함을 따로 고치는 task다. 준비가 길어지기 전에 먼저 넣는다.

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs:1395-1406`(`release_pool_reservation`)
- Modify: `crates/controller/src/api/runs.rs:1024·1038·1120·1132·2155`(호출 다섯)
- Test: `coordinator.rs` 인라인

**Interfaces:**
- Produces: `pub async fn release_pool_reservation(&self, run_id: &str, workers: &[(String, WorkerTx)])` — 항목의 `assigned_run == Some(run_id)`이고 `e.tx`가 있으며 `e.tx.same_channel(예약한 tx)`일 때만 `assigned_run = None`.
- Produces: `pub async fn lost_reservation(&self, run_id: &str, workers: &[(String, WorkerTx)]) -> Option<String>` — 위 조건이 더는 맞지 않는 첫 부하기 이름(예약 순서). 모두 맞으면 `None`.
- 두 함수가 같은 판정 도우미 `fn reserved_by(e: &PoolEntry, run_id: &str, tx: &WorkerTx) -> bool`를 쓴다.

- [ ] **Step 1: 실패하는 테스트**
  - `release_keeps_other_runs_reservation`: **같은 채널**로 run1이 예약 → 풀기 → run2가 예약 → run1의 옛 목록으로 다시 `release_pool_reservation("run1", …)` → `pool_snapshot`에서 `w0.assigned_run == Some("run2")`.
  - `release_keeps_reservation_on_new_channel_of_other_run`: run1이 예약 → `w0`이 새 채널로 다시 등록 → run2가 예약 → run1의 목록으로 풀기 → run2 그대로.
  - `release_frees_own_reservation`: 예약 → 풀기 → `pool_idle_count() == 1`.
  - `release_ignores_same_run_on_new_channel`: run1이 예약한 뒤 `w0`이 새 채널로 다시 등록하고 run1이 새 채널로 다시 예약한 상태에서 옛 목록으로 풀기 → `assigned_run == Some("run1")` 그대로.
  - `lost_reservation_names_reregistered_worker`: 두 대 예약 뒤 둘째만 새 채널로 다시 등록(옛 수신자는 살려 둔다) → `Some("w1")`, 등록 전에는 `None`.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-controller --features in-process -E 'test(release_) + test(lost_reservation)'` → 컴파일 오류(인자 수).
- [ ] **Step 3: 구현** — 호출 다섯 곳은 `&row.id`(2155는 `run_id`)를 넘긴다. 문서 주석의 「Resets … for each worker_id」를 새 조건으로 고친다.
- [ ] **Step 4: GREEN** — 컨트롤러 전체 + 게이트 clippy.
- [ ] **Step 5: 되돌려 확인** — `same_channel` 조건을 빼면 `release_ignores_same_run_on_new_channel` RED, run id 조건을 빼면 `release_keeps_other_runs_reservation` RED. 원복.
- [ ] **Step 6: 커밋** — `fix(controller): 풀 예약 풀기는 그 run이 쥔 예약만 (setup-share A)`

### Task 2: 엔진 — 벌 타입, 쿠키 넣고 시작하기, 이름 고르기 (D4·D13)

**Files:**
- Create: `crates/engine/src/setup_bundle.rs`, `testdata/setup_used_vars.json`
- Modify: `crates/engine/src/lib.rs`(`mod setup_bundle;` + `pub use`), `crates/engine/src/executor.rs:27-68`(`VuClient`)
- Test: `setup_bundle.rs` 인라인, `crates/engine/tests/setup_bundle_cookies.rs`(새)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Default, PartialEq, Eq)] pub struct SetupBundle { pub values: Arc<BTreeMap<String, String>>, pub cookies: Vec<SetCookie> }`
  - `#[derive(Clone, PartialEq, Eq)] pub struct SetCookie { pub url: String, pub header: Vec<u8> }`
  - 두 타입의 손으로 쓴 `Debug`: `SetupBundle { values: ["token"], cookies: 2 }`, `SetCookie { header_len: 31 }`. 값·주소·헤더 글자는 없다.
  - `impl SetupBundle { pub fn byte_len(&self) -> usize; pub fn cookie_byte_len(&self) -> usize; pub fn cookie_count(&self) -> usize }` — `cookie_count`는 (받은 주소의 호스트, 이름, `Domain` 값, `Path` 값)이 서로 다른 쿠키 수다(속성 이름은 대소문자를 가리지 않고, `Path`가 없거나 `/`로 시작하지 않으면 받은 주소의 경로에서 마지막 `/` 앞까지를 쓰고 남는 것이 없으면 `/` — 쿠키 통의 규칙과 같다). 나머지 둘에서 뒤의 것은 쿠키의 (주소 + 헤더) 바이트 합, 앞의 것은 거기에 값의 (이름 + 값) 바이트 합을 더한 것.
  - `pub fn setup_used_names(scenario: &Scenario, candidates: &[String]) -> BTreeSet<String>` — 준비 스텝 순서대로 `request_flow_refs`를 부르고, 그 스텝보다 **앞선** 준비 스텝이 추출하는 이름을 뺀 합집합.
  - `pub fn names_kept_for_main(scenario: &Scenario, extra: &[String]) -> BTreeSet<String>` — (준비 스텝들이 추출하는 이름 ∪ `extra`) 중 본 스텝에 나오는 것. 판정은 `serde_json::to_value(&scenario.steps)`의 모든 글자 **값**에 이름이 부분 문자열로 들어 있는지다.
  - `VuClient::with_cookies(cookie_mode: CookieJarMode, timeout: Duration, measure_phases: bool, connect_timeout: Option<Duration>, cookies: &[SetCookie]) -> Result<Self>` — 새 `Jar`에 순서대로 `set_cookies`를 부른 뒤 만든다. 읽을 수 없는 주소·헤더는 건너뛴다. `Off`면 쿠키를 무시한다. `with_timeout`은 이 함수에 `&[]`를 넘긴다.
- `testdata/setup_used_vars.json`: `[{"name": 사례 이름, "scenario_yaml": 글자, "candidates": [..], "used": [..]}]`. `used`는 `candidates`의 부분집합이며 이름순이다. 조각 B의 TS가 같은 파일을 읽는다. 사례 열: `url`, `header_value`, `json_body`, `form_value`, `raw_body`, `cast_in_json`(`{{n:num}}` → `n`), `cast_in_url`(`{{x:num}}`이면 이름이 `x:num`이므로 후보 `x`는 쓰이지 않음), `extracted_by_earlier_step`(빠짐), `extracted_by_later_step`(남음), `used_and_extracted_by_same_step`(남음), 그리고 `env_with_same_name`(`${user}`만 있으면 후보 `user`는 쓰이지 않음)까지 열하나.

- [ ] **Step 1: 실패하는 단위 테스트**(인라인)
  - `used_names_match_shared_table`: 위 파일의 모든 사례에서 `setup_used_names`의 결과가 `used`와 같다. 사례 수 `== 11`도 본다.
  - `kept_names_cover_every_main_position`: 이름 여덟 개를 각각 본 스텝의 주소, 헤더 값, JSON 본문, raw 본문, 조건 반복의 조건, if 조건, 병렬 분기의 주소, elif 안 스텝의 form 값에만 둔 시나리오 → 여덟 모두 남는다. 준비에서만 쓰는 `csrf`·`password`는 없다.
  - `debug_shows_names_and_counts_only`: 값 `SECRET_V`, 헤더 `sid=SECRET_C`, 주소 `http://h/SECRET_P` → `format!("{:?}")`에 세 글자가 없고 `token`은 있다.
  - `byte_len_counts_names_values_and_cookies`: `{"ab":"cde"}` + 주소 4바이트·헤더 6바이트 → `byte_len` 15, `cookie_byte_len` 10.
  - `cookie_count_ignores_repeats`: 같은 쿠키를 60번 → 1. 이름·호스트·`Domain`·`Path` 중 하나만 다르면 2, `path=/`와 `Path=/`는 같은 것. `Path` 없는 같은 쿠키를 `/login/a`와 `/login/b`에서 받으면 1.
- [ ] **Step 2: 실패하는 통합 테스트**(`setup_bundle_cookies.rs`, wiremock, 공개 함수만) — `with_cookies_skips_unreadable_entries`(주소 `"::"`, 헤더 `b"\xff\n"` → 오류 없이 나머지 쿠키는 간다)와 `cookie_off_ignores_bundle_cookies`.
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-engine -E 'test(used_names) + test(kept_names) + test(debug_shows) + test(byte_len) + test(cookie)'` → 컴파일 오류.
- [ ] **Step 4: 구현** — `setup_used_names`는 `candidates`로 `index`(이름 → 자리)와 빈 값의 `dummy_env`를 한 번 만든다(`reqgen.rs:46-51`과 같은 모양).
- [ ] **Step 5: GREEN** — `cargo nextest run -p handicap-engine`.
- [ ] **Step 6: 되돌려 확인** — 「앞선 스텝이 추출한 이름 빼기」를 지우면 표 테스트 RED → 원복.
- [ ] **Step 7: 커밋** — `feat(engine): 준비 결과 한 벌 — 값·쿠키 타입과 이름 고르기 (setup-share A)`

### Task 3: 엔진 — 준비 한 번 실행 (D3·D10)

**Files:**
- Modify: `crates/engine/src/error.rs:31-36`(`SetupFailed`에 `status`), `crates/engine/src/section.rs:400-415`, 인라인 테스트의 리터럴 `:910·:919`와 칸을 모두 적은 패턴 `:512`
- Modify: `crates/engine/src/executor.rs`(`VuClient::recording`)
- Create: `crates/engine/src/setup_runner.rs`
- Modify: `crates/engine/src/lib.rs`
- Test: `crates/engine/tests/setup_runner.rs`(새), `error.rs` 인라인

**Interfaces:**
- Consumes: Task 2 `SetCookie`, `VuClient::with_cookies`(테스트).
- Produces:
  - `pub(crate) struct RecordingJar`(`reqwest::cookie::CookieStore` 구현, `setup_runner.rs`) + `pub(crate) fn VuClient::recording(cookie_mode, timeout, connect_timeout) -> Result<(Self, Option<Arc<RecordingJar>>)>`, `RecordingJar::take(&self) -> Vec<SetCookie>`. `set_cookies`는 헤더를 모아 적고 안쪽 `Jar`에 그대로 넘긴다. `take`는 적은 목록을 꺼내면서 안쪽 `Jar`도 빈 것으로 바꾼다. `recording`은 `pool_idle_timeout(Duration::from_secs(1))`을 건다(부하용 클라이언트는 그대로). 적는 주소는 `set_username("")`·`set_password(None)`·`set_query(None)`·`set_fragment(None)`을 거친다.
  - `EngineError::SetupFailed { step_id: String, kind: &'static str, var: Option<String>, status: Option<u16> }`. `status`는 `KIND_STATUS_ASSERT`·`KIND_HTTP_STATUS`일 때만 `Some`. `Display`와 `safe_cause` 글자는 그대로다.
  - `pub struct SetupRunner`, `SetupRunner::new(scenario: Arc<Scenario>, env: BTreeMap<String, String>, http_timeout: Duration, connect_timeout: Option<Duration>, basis: LatencyBasis) -> Self`(통계 시계는 `RunClock::default()`). 클라이언트와 `RecordingJar` 짝을 `Mutex<Vec<_>>`에 두고 돌려쓴다: 실행이 하나를 꺼내고(없으면 만들고) `take`한 **뒤** 돌려놓는다. 실패·취소한 실행의 짝은 돌려놓지 않고 버린다.
  - `pub async fn run_once(&self, k: u32, injected: &BTreeMap<String, String>, cancel: &CancellationToken) -> Result<SetupRunOutcome>`.
  - `pub enum SetupRunOutcome { Done { extracted: BTreeMap<String, String>, cookies: Vec<SetCookie> }, Failed(EngineError), Cancelled }` — `Debug`를 파생하지 않는다.
  - `pub fn take_step_stats(&self) -> Vec<SectionStepStat>` — 여러 실행의 통계를 합친 것(`SectionStats::drain`의 첫 값).

- [ ] **Step 1: 실패하는 테스트**
  - `run_once_uses_k_as_vu_id_and_zero_iter`: 주소 `/login?v=${vu_id}&i=${iter_id}`, k = 3 → 응답기가 `v=3&i=0`을 본다.
  - `injected_values_win_over_scenario_vars_and_request_generators`: 시나리오 변수 `user: a`와 `refresh: request` 생성 변수 `tok`을 `injected`가 덮으면 두 준비 스텝의 요청이 모두 덮은 값이다.
  - `each_run_starts_with_an_empty_jar`: `/login`이 매번 쿠키를 주는 서버에 k = 0, 1 → 두 요청 모두 `Cookie` 헤더가 없고 `cookies`는 저마다 1개(클라이언트를 돌려쓰므로 `take`가 통을 비우는지 보는 시험이다).
  - `clients_are_reused`: 연결 수를 세는 손 응답기(keep-alive)에 k = 0..5를 차례로 → 연결 1개.
  - `idle_connection_is_not_reused`: 같은 응답기에 k = 0, 1.5초 쉬고 k = 1 → 연결 2개.
  - `done_returns_extracts_and_cookies`, `cookie_off_returns_no_cookies`.
  - `failed_status_assert_carries_status`: `assert: status 200`에 401 → `SetupFailed { kind: "status_assert", status: Some(401), .. }`. 검사 없는 스텝의 500 → `kind "http_status", status Some(500)`. 추출 실패 → `status: None`.
  - `setup_failed_text_is_unchanged`: `status: Some(401)`을 넣은 `to_string()`이 `준비 스텝 s1 실패: status_assert`, 변수가 있으면 `준비 스텝 s1 실패: unknown_var (token)`.
  - `cancel_during_think_returns_cancelled`: 스텝 think 60초, 50 ms 뒤 취소 → 1초 안에 `Cancelled`.
  - `step_stats_merge_all_runs`: 세 번 실행 → 스텝 하나의 `count == 3`, `take_step_stats`를 다시 부르면 빈 목록.
  - (`setup_runner.rs` 인라인) `recorded_url_has_no_userinfo_or_query`: `http://u:p@h/x?t=1#f`에서 받은 쿠키 → 적힌 주소가 `http://h/x`.
  - (인라인) `cookies_replay_to_the_same_requests`(wiremock. `recording`이 `pub(crate)`라 인라인에 둔다): 응답기가 `/a`에서 `Path=/a` 쿠키, `/r`에서 쿠키를 주고 `/a`로 302, `/del`에서 `x=; Max-Age=0`을 준다. 받아 적은 목록을 `with_cookies`에 넣은 클라이언트가 `/a`·`/b`·`/a/sub`에 보낸 `Cookie` 헤더가 원래 클라이언트와 같다(이름순으로 나눠 비교). 원래 클라이언트의 비교 요청 셋은 `take`를 부르기 **전에** 보낸다 — `take`가 그 통을 비운다.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-engine -E 'binary(setup_runner) + test(setup_runner::)'` → 컴파일 오류.
- [ ] **Step 3: 구현** — `run_once`는 `run_scenario`의 반복 머리와 같은 순서로 만든다: `seed_iter_vars` → `ReqGen::new` → `injected`를 덮고 `mark_written` → `run_section(Section::Setup, …, vu_id: k, iter_id: 0, deadline: Instant::now() + Duration::from_secs(86_400), …)`. think 난수는 `StdRng::from_entropy()`. `RequestGenPlan::build`는 `new`에서 한 번. `SectionRun::Aborted` → `Cancelled`, `SectionRun::Deadline` → `Err(EngineError::Aborted)`(취소로 바꾸면 컨트롤러가 사용자의 중단으로 읽는다).
- [ ] **Step 4: GREEN** — `cargo nextest run -p handicap-engine -p handicap-worker`.
- [ ] **Step 5: 되돌려 확인** — ① `mark_written`을 빼면 둘째 테스트 RED ② `take`가 안쪽 통을 비우지 않으면 `each_run_starts_with_an_empty_jar` RED ③ `pool_idle_timeout`을 빼면 `idle_connection_is_not_reused` RED(연결 1개) ④ 적는 주소에서 쿼리를 남기면 `recorded_url_has_no_userinfo_or_query` RED. 원복.
- [ ] **Step 6: 커밋** — `feat(engine): 준비 스텝을 부하 밖에서 한 번 실행 (setup-share A)`

### Task 4: 엔진 — 준비 값을 복사하지 않고 함께 읽기 (D14)

지금은 반복마다 준비 값을 모두 자기 변수 표에 복사하고, 병렬 분기마다 그 표를 또 복사한다. 벌을 넣기 전에 이 구조부터 바꾼다. 슬롯마다 준비를 실행하는 지금의 run에도 같이 적용되며 요청 내용은 바뀌지 않는다.

**Files:**
- Create: `crates/engine/src/iter_vars.rs`
- Modify: `crates/engine/src/lib.rs`, `template.rs:6-13·:101`(`TemplateContext.vars`), `blank_guard.rs:44·:81-90`(`check`·`merge_branch`), `reqgen.rs:126`(`refresh`), `extract.rs:429`(`fill_missing_extracts`), `section.rs:228-252`(`VuSetup`)
- Modify: `crates/engine/src/runner.rs`(`execute_steps` :748, 병렬 분기 :1118·:1133, 세 진입점의 `iter_vars` :540·:1852·:2496)
- Test: `iter_vars.rs` 인라인, `crates/engine/tests/iter_vars_memory.rs`(새, 테스트 하나짜리 파일)

**Interfaces:**
- Produces:
  - `pub trait VarLookup: std::fmt::Debug + Sync { fn lookup(&self, name: &str) -> Option<&str>; }`
  - `pub trait VarStore: VarLookup { fn put(&mut self, name: String, value: String); }` — 둘 다 `BTreeMap<String, String>`과 `IterVars`가 구현한다.
  - `#[derive(Clone, Default)] pub(crate) struct IterVars { own: BTreeMap<String, String>, shared: Option<Arc<BTreeMap<String, String>>> }`. 손으로 쓴 `Debug`는 이름만 보인다. 읽기는 `own` 먼저, 없으면 `shared`. `share(&mut self, base: &Arc<BTreeMap<String, String>>)`는 `base`에 있는 이름을 `own`에서 지우고 포인터만 단다(빈 `base`면 아무 일 없음). 그래서 순서는 지금과 같다: 시나리오 변수 < 준비 값 < 데이터셋 < 추출. `to_map(&self) -> BTreeMap<String, String>`은 준비를 처음 실행하는 자리(`run_section`에 넘기는 사본)에서만 쓴다.
  - `TemplateContext.vars: &'a dyn VarLookup`. 기존 리터럴(`vars: &map`)은 고치지 않아도 컴파일된다. `refresh`·`fill_missing_extracts`는 `&mut impl VarStore`, `merge_branch`는 `&dyn VarLookup`을 받는다. trace와 `run_section`은 `BTreeMap`을 그대로 쓴다.
  - `VuSetup.vars: Arc<BTreeMap<String, String>>`, `overlay(&self, iter_vars: &mut IterVars, req: &mut Option<ReqGen>)`은 `share` + `mark_written`.

- [ ] **Step 1: 실패하는 단위 테스트** — `shared_is_read_after_own`, `share_drops_lower_priority_names`(own `user=a`, base `user=b` → `b`), `put_after_share_wins`, `clone_shares_base`(복제 100개 뒤 `Arc::strong_count == 102`: 원본 + 표 + 복제 100), `to_map_matches_old_overlay`(옛 방식으로 덮은 `BTreeMap`과 같음).
- [ ] **Step 2: 실패하는 메모리 테스트** — `in_flight_iterations_do_not_copy_setup_values`(`open_loop_memory.rs`의 세는 할당자를 본뜨되 최댓값도 기록): 슬롯 4개가 준비에서 저마다 4 MiB 값을 받고, 본 스텝은 그 값을 쓰지 않는 요청을 가진 병렬 분기 8개(응답 1초) → 본 요청 32개가 모두 나가 있을 때 살아 있는 바이트가 run 시작 전보다 64 MiB 넘게 늘지 않는다(받은 값 자체가 16 MiB). 지금 구조면 반복 표·`entry`·분기 표 8개의 160 MiB가 더해진다(검토자가 만든 시제품: 지금 178.7–179.1 MiB, 바꾼 뒤 19.0–19.1 MiB).
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-engine -E 'test(iter_vars) + binary(iter_vars_memory)'`. 단위는 컴파일 오류다. 메모리 테스트는 구현 전 코드에 파일만 두고 먼저 돌려 는 바이트를 적는다.
- [ ] **Step 4: 구현.**
- [ ] **Step 5: GREEN** — `cargo nextest run -p handicap-engine -p handicap-worker -p handicap-controller --features handicap-controller/in-process`. 기존 테스트의 단언은 그대로다. 예외는 하나: `section.rs`의 `overlay_is_noop_until_done`은 `BTreeMap`을 넘기므로 `IterVars`로 바꾸되 뜻(준비 전에는 비어 있고 뒤에는 `t`가 `1`)은 같게 둔다.
- [ ] **Step 6: 되돌려 확인** — `share`를 값 복사로 바꾸면 `clone_shares_base`와 메모리 테스트 RED → 원복.
- [ ] **Step 7: 커밋** — `perf(engine): 준비 값을 반복마다 복사하지 않고 함께 읽기 (setup-share A)`
- [ ] **Step 8(orchestrator)** — `/perf-ab`로 이 커밋과 앞 커밋의 요청당 CPU를 견준다(변수 찾기가 모든 요청의 길에 있다). 느려졌으면 다음 task로 가지 말고 원인을 본다.

### Task 5: 엔진 — 벌로 시작하는 VU·슬롯 (D5·D14)

**Files:**
- Modify: `crates/engine/src/runner.rs`(`RunPlan` :61, `run_vu` :500·:518·:531·:599, `run_vu_curve` 안 VU :1795·:1809·:1918, open-loop 풀 :2075-2101, `run_arrival` :2500-2506·:2566), `crates/engine/src/section.rs:223-248`(`VuSetup`)
- Modify: `RunPlan {` 리터럴 전부(`grep -rn "RunPlan {" crates`로 찾는다. `..` 채우기가 없어 빠뜨리면 컴파일 오류다)에 `setup_bundles: Vec::new()`
- Test: `crates/engine/tests/setup_bundles_run.rs`(새), `crates/engine/tests/setup_bundles_memory.rs`·`setup_bundles_growth.rs`(새, 저마다 테스트 하나 — 세는 할당자는 프로세스 전체를 잰다), `runner.rs` 인라인

**Interfaces:**
- Consumes: Task 2 `SetupBundle`, `VuClient::with_cookies`, Task 4 `VuSetup.vars: Arc<…>`.
- Produces: `RunPlan.setup_bundles: Vec<Arc<SetupBundle>>` — 비면 지금 동작. 비어 있지 않으면 이 부하기의 i번째(0부터, `vu_offset`을 더하기 전) VU·슬롯이 `setup_bundles[i % len]`을 run 끝까지 쓴다.
- 벌이 있으면 `VuSetup`을 `bundle.values.clone()`(포인터 복사)과 `done: true`로 시작한다.

- [ ] **Step 1: 실패하는 테스트**(`setup_steps.rs`의 `Mode`·`plan`·응답기 모양을 본뜬다. 시나리오에 `setup`은 없다)
  - `bundles_replace_setup_in_all_three_modes`: 고정 VU·VU 곡선·open-loop 각각, VU/슬롯 4, 벌 2개(`token` `t0`·`t1`, 쿠키 `sid=c0`·`sid=c1`) → `/login` 0건, 모든 본 요청의 (토큰, 쿠키) 짝이 (`t0`,`c0`) 또는 (`t1`,`c1`)이고 둘 다 나온다.
  - `vu_i_uses_bundle_i_mod_len`: 고정 VU 5, `vu_offset` 7, 벌 3개, 주소에 `${vu_id}` → vu 7·8·9·10·11의 토큰이 `t0 t1 t2 t0 t1`.
  - `bundle_beats_scenario_var_and_request_generator`, `remaining_binding_keeps_changing_and_beats_bundle`(벌 `n=bundle` + `iter_sequential` 바인딩 `n` 3행 → 본 요청의 `n`은 세 행이 돌아가며 나오고 `bundle`은 없다).
  - `bundle_survives_park_and_resume`: VU 곡선이 내렸다 올라가도 같은 VU의 토큰이 같다.
  - `no_main_steps_with_bundles_ends_at_once`: 세 모드 모두 `duration` 30초인데 3초 안에 `Ok`.
  - 인라인 `bundle_values_are_shared_not_copied`: 10,000 슬롯 몫의 `VuSetup`을 벌 하나로 만든 뒤 `Arc::strong_count(&bundle.values) == 10_001`.
  - `in_flight_iterations_do_not_copy_bundle_values`(`setup_bundles_memory.rs`, 세는 할당자): 값 1 MiB인 벌 하나, open-loop 슬롯 300, 응답 3초, 본 스텝은 그 값을 쓰지 않음 → 300개가 모두 나가 있을 때 살아 있는 바이트의 증가가 64 MiB 미만(복사하면 300 MiB).
  - `bundle_run_memory_does_not_grow_with_arrivals`(`setup_bundles_growth.rs`): `open_loop_memory.rs`와 같은 방법(2,000회 뒤와 거기서 20,000회 더 돈 뒤를 비교, 반복당 60바이트 미만)을 벌을 쓰는 run에. 앞서 고친 「끝난 반복이 쌓이는」 결함(§B112)과 같은 일이 이 길에 없는지 본다.
- [ ] **Step 2: RED** — `cargo nextest run -p handicap-engine --test setup_bundles_run --test setup_bundles_memory --test setup_bundles_growth` → 컴파일 오류.
- [ ] **Step 3: 구현** — 세 진입점이 같은 도우미 `fn bundle_for(plan_bundles: &[Arc<SetupBundle>], i: usize) -> Option<&Arc<SetupBundle>>`를 쓴다. open-loop의 덮기 조건은 `open_setup.is_some() || 벌 있음`으로 바꾸되, 벌이 없는 run은 지금처럼 `setup` 잠금을 잡지 않는다(실행 전에 계산한 bool 하나).
- [ ] **Step 4: GREEN** — `cargo nextest run -p handicap-engine -p handicap-worker -p handicap-controller --features handicap-controller/in-process`. `setup_steps.rs`는 새 칸 한 줄 말고 바뀐 곳이 없어야 한다(`git diff -- crates/engine/tests/setup_steps.rs`).
- [ ] **Step 5: 되돌려 확인** — `i % len`을 `vu_id % len`으로 → `vu_i_uses_bundle_i_mod_len` RED. open-loop 조건에서 벌을 빼면 첫 테스트의 open-loop RED. 슬롯마다 `bundle.values`를 깊게 복사하면 `bundle_values_are_shared_not_copied` RED, 반복마다 복사하면 `in_flight_iterations_do_not_copy_bundle_values` RED. 원복.
- [ ] **Step 6: 커밋** — `feat(engine): 미리 받은 준비 결과로 VU·슬롯을 시작 (setup-share A)`

### Task 6: 와이어와 부하기 — 벌 받기, 로그에서 값 빼기 (D6·D7·D13)

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(spec D6의 칸과 메시지 — 주석 한 줄씩), `crates/worker/Cargo.toml`(`[dev-dependencies]`에 `wiremock.workspace = true`)
- Modify: `crates/worker-core/src/client.rs`(`:147` `debug!`, `:193` `Register`, `:311` `warn!`, `load_datasets` :352 옆), `crates/worker-core/src/error.rs`
- Modify: `crates/worker/src/lib.rs`(`execute_assignment` :147-262, `to_run_plan` :752, 로그 필터 :66)
- Modify: `crates/controller/src/main.rs:145`, `crates/tui/src/logging.rs:77`(로그 필터), `crates/engine/src/lib.rs`(상수), `crates/controller/src/lib.rs`
- Modify: `crates/controller/src/grpc/coordinator.rs:110-125`(`WorkerCaps`)·`:1613`(`setup_bundle_count: 0`)·`:2478`(등록 읽기)·`PoolEntry`
- Modify: `Register {`·`RunAssignment {` 리터럴(`grep -rn "Register {\|RunAssignment {" crates`), `crates/controller/tests/common/mod.rs`(`Caps`에 `accepts_setup_bundles`, 받은 벌을 모으는 `bundles: mpsc::UnboundedReceiver<pb::SetupBundle>`)
- Test: `client.rs`·`worker/src/lib.rs` 인라인, `crates/proto/tests/run_assignment_env_test.rs`, `crates/worker/tests/cookie_log_test.rs`(새)

**Interfaces:**
- Consumes: Task 5 `RunPlan.setup_bundles`.
- Produces:
  - `pub async fn load_setup_bundles(inbound_rx: &mut mpsc::Receiver<ServerMessage>, expected: u32, run_id: &str, cancel: &CancellationToken) -> Result<Vec<Arc<SetupBundle>>, WorkerError>` — `expected`개를 받은 순서대로. 중단·취소는 `WorkerError::Cancelled`, 먼저 닫히면 `WorkerError::SetupBundlesIncomplete { got: u32, expected: u32 }`(글: `setup bundles incomplete: got {got} of {expected}`). run id가 다른 묶음과 약속을 넘는 벌은 버린다. 받은 묶음의 값은 복제하지 않고 옮겨 담는다.
  - `to_run_plan(…, setup_bundles: Vec<Arc<SetupBundle>>)` — 마지막 인자.
  - `WorkerCaps.accepts_setup_bundles: bool`(`CURRENT`는 `true`), `PoolEntry.accepts_setup_bundles`, `pub async fn pool_workers_without_bundles(&self, ids: &[String]) -> Vec<String>`(`pool_workers_without_body`와 같은 모양, 이름순).
  - `pub const QUIET_COOKIE_LOG: &str = "cookie_store=info";`(`handicap_engine`)와 그 줄을 더하는 `pub fn quiet_cookie_log(base: EnvFilter) -> EnvFilter` 둘 — `handicap_worker`의 것은 부하기가, `handicap_controller`의 것은 컨트롤러 바이너리와 TUI가 쓴다.
  - `fn payload_name(p: &Option<ServerPayload>) -> &'static str`(worker-core 안) — 종류 이름만: `assignment`·`abort`·`ping`·`dataset_batch`·`disconnect`·`setup_bundle_batch`·`none`.

- [ ] **Step 1: 먼저 재현** — `cookie_log_test.rs`의 `cookie_store_debug_would_print_values`: 메모리 writer와 `EnvFilter::new("debug")`로 subscriber를 깔고(`tracing_subscriber::fmt().with_writer(..).init()` — 그 파일의 유일한 테스트) 쿠키 `sid=SECRET_C`를 주는 서버에 엔진 클라이언트로 요청 → 기록에 `SECRET_C`가 있는지 본다. **있으면** Step 4의 필터를 넣고 이 테스트를 「`quiet_cookie_log(EnvFilter::new("debug"))`를 쓴 기록에는 없다」로 바꾼다. 컨트롤러 쪽에는 같은 이름의 함수가 낸 필터의 `to_string()`에 `cookie_store=info`가 있는지 보는 인라인 테스트를 둔다. **없으면** 필터 세 곳을 고치지 않고, 테스트를 지우고, 실행한 명령과 결과를 report에 적는다(`QUIET_COOKIE_LOG`도 만들지 않는다).
- [ ] **Step 2: 실패하는 테스트**
  - `bundles_arrive_in_order_across_batches`: 2개 + 1개 묶음, 사이에 `Ping`과 다른 run의 묶음 → 3개가 순서대로.
  - `bundles_abort_is_cancelled`, `bundles_stream_close_reports_counts`(got 1, expected 3), `zero_bundles_do_not_wait`(빈 채널이 열린 채 `expected` 0 → 바로 빈 목록).
  - `short_bundles_fail_before_load`(`worker/src/lib.rs` 인라인, 손으로 만든 `WorkerLink`): `setup_bundle_count: 2`인데 1개 뒤 닫힘 → 보낸 메시지가 `RunStatus{Failed, message: "setup bundles incomplete: got 1 of 2"}` 하나뿐이고 대상 서버 요청 0건.
  - `bundle_fields_default_to_absent`(proto): 새 칸이 기본값인 `Register`·`RunAssignment`의 바이트가 새 칸이 없던 때와 같다(비교 바이트는 고정 리터럴), 칸 없는 옛 바이트 → `false`·`0`.
  - `register_message_accepts_bundles`.
  - `inbound_logs_never_contain_payload_values`(`client.rs`의 `LevelCapture` 옆에 필드까지 모으는 subscriber): `forward_inbound`에 값 `SECRET_V`가 든 `SetupBundleBatch`·`DatasetBatch`, 배정 기다리기에 `SetupBundleBatch` → 모은 글자에 `SECRET_V` 없음, `setup_bundle_batch` 있음.
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-proto -p handicap-worker-core -p handicap-worker` → 컴파일 오류.
- [ ] **Step 4: 구현** — `execute_assignment`의 데이터셋 적재 실패 두 갈래(중단·실패 보고 후 정리)를 `async fn finish_before_load(tx, shutdown, inbound_fwd, run_id, phase, message)` 하나로 묶고 벌 적재도 그것을 쓴다(메시지·순서 그대로). 벌은 데이터셋 행을 다 받은 **뒤**, `abort_listener`를 띄우기 **전**에 받는다. `info!`에는 개수만. 필터 세 곳은 지금 식을 `quiet_cookie_log(…)`로 감싼다(안은 `.add_directive(QUIET_COOKIE_LOG.parse().expect("valid directive"))`).
- [ ] **Step 5: GREEN** — 위 세 크레이트 + 컨트롤러 전체 + `cargo build --manifest-path desktop/src-tauri/Cargo.toml` + 게이트 clippy.
- [ ] **Step 6: 되돌려 확인** — `debug!(?m.payload, …)`를 되살리면 로그 테스트 RED → 원복.
- [ ] **Step 7: 커밋** — `feat(worker): 준비 결과를 받아 부하를 시작 + 로그에서 메시지 값 제거 (setup-share A)`

### Task 7: 컨트롤러 — `setup_share` 설정과 검사 (D1)

**Files:**
- Create: `crates/controller/src/setup_share.rs`
- Modify: `crates/controller/src/lib.rs`, `crates/controller/src/store/runs.rs:213`(`Profile`), `latency_basis: None`이 있는 모든 `Profile` 리터럴(`grep -rn "latency_basis: None" crates desktop`)에 `setup_share: None`, `grpc/profile.rs:121`의 `c1_profile`에는 `Some("once".into())`. 그 파일 `:9·:64`의 「24필드」·「미매핑 8개」 주석을 25·9로 고치고 목록에 `setup_share`를 더한다
- Modify: `crates/controller/src/api/runs.rs:304`(`validate_run_config`)·`:1227`, `api/presets.rs:86·:148`, `api/schedules.rs:187`(`gate`), `schedule/runner.rs:170-190`
- Test: `setup_share.rs` 인라인, `crates/controller/tests/setup_share_api_test.rs`(새)

**Interfaces:**
- Consumes: Task 2 `setup_used_names`.
- Produces:
  - `Profile.setup_share: Option<String>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`, `latency_basis` 바로 뒤).
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SetupShare { Once, PerRow }` + `pub fn parse(s: &str) -> Option<Self>` + `pub fn of(p: &Profile) -> Option<Self>`.
  - `pub enum SetupGate { Enforce, DisabledSchedule }`
  - `pub struct SetupBindings { prep: Vec<bool>, skip_row_checks: bool }`(자리 = `Profile::data_bindings()` 순서) + `none()`, `is_prep(i) -> bool`, `checks_rows(i) -> bool`(= `!skip_row_checks && !is_prep(i)`). 목록 밖 자리는 `is_prep == false`.
  - `pub fn resolve_setup_share(profile: &mut Profile, scenario_yaml: &str, gate: SetupGate) -> Result<SetupBindings, String>`: 키 없음 → 시나리오를 읽지 않고 `none()`. 모르는 값 → 문구 표의 글(꺼진 스케줄도). 준비 스텝 없음 → 키를 지운다. `per_row`인데 준비 바인딩 없음 → `Enforce`에서만 오류. `DisabledSchedule`이고 **들어온 프로필에 키가 있었으면** `skip_row_checks = true`(키를 지운 경우도).
  - `pub fn prep_bindings(scenario: &Scenario, bindings: &[&DataBinding]) -> Vec<bool>` — `Mapping::Column`의 `var`가 하나라도 `setup_used_names`에 들면 참. 고정값만 쓰이면 거짓.
  - `pub fn setup_run_count(share: SetupShare, prep_row_counts: &[u64], units: u32) -> u32` — `Once` = 1, `PerRow` = `min(최댓값, units)`.
  - `validate_run_config_with(state, profile, setup: &SetupBindings) -> Result<Vec<DatasetMeta>, ApiError>`가 운영 함수다. 안에서 `checks_rows(i)`가 거짓인 바인딩은 `unique`의 행 < 부하기 검사와 `per_iteration` 상한 검사 둘만 건너뛴다(존재·빈 데이터셋·열·이름 겹침·`u32` 범위는 그대로). 지금의 두 인자 이름 `validate_run_config`는 `runs.rs`의 `mod tests` 안 도우미로 옮겨 `none()`을 넘긴다 — 테스트 호출 60여 곳을 건드리지 않는다.
- 다섯 자리의 순서: `normalize_stair` → `normalize_steady` → `resolve_setup_share` → `validate_run_config_with` → `validate_step_criteria_targets`. 오류 꼴은 각 자리의 이웃 검사와 같다(`ApiError::BadRequest`, 발사는 `검증 실패: {e}` 이벤트). 스케줄 저장만 `if body.enabled { Enforce } else { DisabledSchedule }`.

- [ ] **Step 1: 실패하는 단위 테스트**
  - `absent_key_does_not_parse_scenario`: 키 없음 + YAML `"not: [valid"` → `Ok`, `is_prep(0) == false`.
  - `unknown_value_is_rejected_even_without_setup_steps`, `no_setup_steps_drops_key`.
  - `per_row_needs_a_connected_column`: 준비가 쓰는 `user`가 고정값 매핑뿐이면 문구 표의 글, 열 매핑이면 `Ok`이고 그 바인딩만 `is_prep`.
  - `earlier_extract_is_not_a_prep_variable`: 둘째 준비 스텝이 쓰는 `csrf`를 첫 스텝이 추출하고 바인딩이 `csrf` 열만 매핑 → `is_prep == false`.
  - `setup_run_count_cases`: `(PerRow,[5],200)→5`, `(PerRow,[250_000],10_000)→10_000`, `(PerRow,[3,7],50)→7`, `(Once,[5],200)→1`, `(Once,[],200)→1`.
  - `profile_without_share_serializes_without_key`: JSON 객체에 `contains_key("setup_share") == false`.
- [ ] **Step 2: 실패하는 API 테스트**(`schedules_api_test.rs`·`presets_api_test.rs`의 하니스 모양)
  - `run_create_rejects_unknown_and_unconnected`: 두 400과 글자, run 행 0개.
  - `prep_unique_rows_below_workers_is_allowed`: 계정 5행 `unique` + `worker_count` 10 open-loop + `per_row` → 201. 같은 프로필에서 키만 빼면 지금의 400. 준비와 무관한 `unique` 5행 바인딩을 더하면 `per_row`여도 400.
  - `preset_save_applies_the_same_checks`: 생성·수정 모두 연결 없음 400, 준비 스텝 없는 시나리오면 저장된 프로필에 키 없음.
  - `disabled_schedule_can_always_be_saved`: 위 5행·10대 스케줄을 켜서 저장 → 시나리오에서 변수를 빼고 `enabled: false` 저장 200, 준비 구간을 통째로 지우고 `enabled: false` 저장 200, 다시 `enabled: true`면 각각 400.
  - 인라인(`schedule/runner.rs`): `fire_records_setup_share_error` — 저장 뒤 시나리오가 바뀐 스케줄 발사 → 이벤트 `error`, detail이 `검증 실패: 준비 스텝에서 쓰는 값이`로 시작, run 0개.
- [ ] **Step 3: RED** → 컴파일 오류. 명령: `cargo nextest run -p handicap-controller --features in-process -E 'test(setup_share) + binary(setup_share_api_test)'`.
- [ ] **Step 4: 구현.**
- [ ] **Step 5: GREEN** — 컨트롤러 전체 + `cargo nextest run -p handicap-tui` + 게이트 clippy.
- [ ] **Step 6: 되돌려 확인** — 다섯 자리 중 `presets::update`의 호출을 빼면 프리셋 테스트 RED, `checks_rows`를 늘 참으로 하면 `prep_unique_rows_below_workers_is_allowed` RED. 원복.
- [ ] **Step 7: 커밋** — `feat(controller): run 설정 setup_share와 시나리오 대조 검사 (setup-share A)`

### Task 8: 컨트롤러 — 준비를 K번 실행하고 통계·사유를 만든다 (D3·D4·D9·D10)

**Files:**
- Create: `crates/controller/src/setup_run.rs`, `testdata/setup_failure_words.json`
- Create: `ui/src/i18n/__tests__/setupFailureWords.test.ts`(폴더가 다르면 `ko.ts`의 기존 테스트 옆)
- Modify: `crates/controller/src/lib.rs`
- Test: `setup_run.rs` 인라인

**Interfaces:**
- Consumes: Task 2 `SetupBundle`·`names_kept_for_main`, Task 3 `SetupRunner`, Task 7 `SetupShare`.
- Produces:
  - `pub const MAX_CONCURRENT_SETUPS: usize = 10; pub const BUNDLE_COOKIES_MAX_COUNT: usize = 50; pub const BUNDLE_COOKIES_MAX_BYTES: usize = 64 << 10; pub const BUNDLE_MAX_BYTES: usize = 1 << 20; pub const BUNDLES_TOTAL_MAX_BYTES: usize = 256 << 20; pub const SETUP_WORKER_ID: &str = "(controller)";`
  - `pub struct SetupPlan { pub runner: SetupRunner, pub share: SetupShare, pub count: u32, pub keep: BTreeSet<String>, pub literals: BTreeMap<String, String>, pub db: Db, pub prep: Vec<PrepSource>, pub step_names: HashMap<String, String>, pub cookies_max_count: usize, pub cookies_max: usize, pub bundle_max: usize, pub total_max: usize }` — `literals` = 준비 바인딩이 **아닌** 바인딩의 고정값 매핑. `pub struct PrepSource { pub dataset_id: String, pub mappings: Vec<Mapping>, pub row_count: u64 }`. k번째 실행이 시작할 때 준비 바인딩마다 `get_rows_range(db, id, k mod 행 수, 1)`로 **한 행만** 읽고 매핑을 적용한다 — 행을 미리 모두 읽어 두지 않는다(D14). 읽기 실패나 빈 결과는 「데이터 행 읽기 실패」 글로 끝낸다.
  - `pub enum SetupEnd { Ready(Arc<[Arc<SetupBundle>]>), Failed(String), Cancelled }`
  - `pub struct SetupSummary { pub end: SetupEnd, pub ok: u32, pub failed: u32, pub interrupted: u32, pub step_stats: Vec<SectionStepStat> }`
  - `pub async fn execute(plan: &SetupPlan, cancel: &CancellationToken, on_done: impl Fn() + Send + Sync) -> SetupSummary`
  - `pub async fn save_stats(db: &Db, run_id: &str, s: &SetupSummary) -> sqlx::Result<()>` — `insert_section_step_batch` + `insert_section_outcome_batch` 한 번씩, `last_done_ms: 0`, `worker_id: SETUP_WORKER_ID`.
  - `pub fn failure_text(share: SetupShare, count: u32, k: u32, step_name: &str, err: &EngineError) -> String`, `pub fn failure_word(kind: &str) -> String`.
- `testdata/setup_failure_words.json` = `{"labels": {지금 `ko.report.errorKinds.labels`의 21개 그대로}, "other_os": {"n": "10013", "text": "기타 (운영체제 오류 10013)"}}`. 운영 코드는 이 파일을 읽지 않는다(Docker 빌드에 `testdata/`가 없을 수 있다) — Rust `match`를 두고 테스트가 맞대어 본다.

- [ ] **Step 1: 실패하는 테스트**(wiremock, 동시 수를 재는 것만 axum)
  - `runs_exactly_count_times_with_row_k`: `per_row`, 5행(`username,password,account_no`), count 5 → 로그인 5건의 계정이 다섯 행이고, 벌 k의 `token`·`account_no`가 같은 행이다. `password`는 본 스텝에 없으므로 벌에 없다.
  - `two_prep_bindings_wrap_independently`: 행 수 3과 7, count 7 → 벌 4의 값이 첫 파일 1번 행(4 mod 3), 둘째 파일 4번 행.
  - `data_column_beats_extract_of_same_name`, `missing_row_fails_setup`(`row_count` 5라고 알려 주고 행은 3개만 있음 → 문구 표의 글).
  - `at_most_ten_at_once`: count 40, 응답 50 ms → 서버가 본 동시 요청 최댓값이 10. wiremock의 응답기는 지연 앞에서 끝나 동시 수를 못 보므로 들어올 때 더하고 나갈 때 빼는 작은 axum 핸들러를 쓴다.
  - `first_failure_stops_the_rest`: count 100, k = 3만 50 ms 뒤 401, 나머지 100 ms → `Failed("준비 스텝에 실패해 부하를 시작하지 않았습니다. 100번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)")`, `failed == 1`, 요청 수 < 30, `ok + failed + interrupted` = 시작한 실행 수(응답기가 받은 로그인 수).
  - `cancel_drops_in_flight_requests`: 답하지 않는 서버, `http_timeout` 30초, 100 ms 뒤 취소 → 1초 안에 `Cancelled`, `interrupted == 10`.
  - `cookie_count_over_limit_stops`(서로 다른 쿠키 50개는 통과, 51개는 실패, 같은 쿠키 60번은 통과, 실행 60번이 쿠키를 2개씩 받는 run도 통과. 글의 `{n}`은 `cookie_count`)·`cookies_over_limit_stops`·`bundle_over_limit_stops`·`total_over_limit_stops`: 뒤의 셋은 `cookies_max`·`bundle_max`·`total_max`를 저마다 100으로 → 문구 표의 네 글, 넘은 실행은 `failed`로 센다. `limits_are_checked_in_order`: 네 상한을 모두 넘는 벌에서 시작해 앞의 상한부터 하나씩 풀면 글이 개수 → 쿠키 크기 → 벌 → 합계로 바뀐다. `limit_counts_kept_values_only`: 본 스텝에 없는 10 KB 값은 세지 않는다.
  - `once_text_has_no_position`, `failure_text_handles_empty_and_long_names`: 빈 이름이면 스텝 id, 이름은 64자에서 자르고 `…`. 전체가 1,000자 이하.
  - `failure_words_match_shared_table`: 표의 21개가 모두 같고, `ErrorKind::ALL`과 `SECTION_FIXED_FAILURE_KINDS`의 모든 글자가 표에 있으며, `other_os_10013`의 글이 같다.
  - `failure_text_never_contains_values_or_urls`: 본문·주소·추출 값에 `SECRET`을 넣은 실패 여섯 종류(전송·상태·추출·변수 없음·표기 오류·타입 변환) → 글에 `SECRET` 없음.
  - `save_stats_is_readable_by_report`: 저장 뒤 `section_outcome_totals` = (ok, failed, interrupted)이고 `build_setup_report`의 스텝 `count`가 요청 수와 같다.
- [ ] **Step 2: 실패하는 UI 테스트** — `ko.report.errorKinds.labels`가 `labels`와 `toEqual`, `otherOs("10013")`이 `other_os.text`와 같다.
- [ ] **Step 3: RED** — `cargo nextest run -p handicap-controller --features in-process -E 'test(setup_run::)'` → 컴파일 오류. UI 테스트는 파일이 이미 있는 글자를 보는 것이라 바로 초록일 수 있다 — 글자 하나를 바꿔 RED를 본 뒤 되돌린다.
- [ ] **Step 4: 구현** — `futures::stream::iter(0..count).map(…).buffer_unordered(MAX_CONCURRENT_SETUPS)`를 `tokio::select!`(`biased`, 취소 먼저)로 읽는다. 끝나면 stream을 버려 나가 있는 요청을 끊는다. 시작한 수는 각 future가 처음 돌 때 세고 `interrupted = 시작 − ok − failed`. `on_done`은 성공마다 한 번. 실행 하나가 끝나면 값 거르기 → 쿠키 개수 → 쿠키 크기 → 벌 크기 → 합계를 보고, **모두 통과한 뒤에만** 벌을 담고 합계에 더한다. 벌의 자리는 k다(끝난 순서가 아니다). `runner`가 `Err`를 주면 「분류되지 않은 엔진 오류」 글.
- [ ] **Step 5: GREEN** — 컨트롤러 전체, `cd ui && pnpm lint && pnpm test && pnpm build`, 게이트 clippy.
- [ ] **Step 6: 되돌려 확인** — 벌을 끝난 순서로 쌓게 하면 `runs_exactly_count_times_with_row_k` RED(응답 시간을 행마다 다르게 해 둔다), `keep`을 빼면 `password` 단언 RED. 원복.
- [ ] **Step 7: 커밋** — `feat(controller): 준비 스텝을 부하 전에 정한 횟수만 실행 (setup-share A)`

### Task 9: 컨트롤러 — 벌 보내기, 옛 부하기, 준비 중 표 (D6·D7·D8)

**Files:**
- Create: `crates/controller/src/grpc/setup_bundles.rs`
- Modify: `crates/controller/src/grpc/mod.rs`, `crates/controller/Cargo.toml`(`prost.workspace = true`)
- Modify: `crates/controller/src/grpc/coordinator.rs`: `PendingAssignment` :97(`setup_bundles: Option<Arc<[Arc<SetupBundle>]>>` — 리터럴은 `runs.rs` :932·:3807·:4623, `coordinator.rs` :3803, `tests/live_edge_stream_test.rs` :213), `assignment_for` :1577, `assign_pool_workers` :663, 등록 처리기 :2519·:2655, `reject_old_worker` :1987, `old_worker_message` :2281, `abort` :2080, `CoordinatorState` :419
- Test: `setup_bundles.rs`·`coordinator.rs` 인라인, `crates/controller/tests/setup_bundle_stream_test.rs`(새, `mod common;`)

**Interfaces:**
- Consumes: Task 6 proto 칸과 `pool_workers_without_bundles`, Task 1.
- Produces(`setup_bundles.rs`):
  - `pub fn bundle_share(k: u32, vu_offset: u32, vu_count: u32) -> (u32, u32)` = `(vu_offset mod k, min(vu_count, k))`.
  - `pub struct SetupSend { pub bundles: Arc<[Arc<SetupBundle>]>, pub first: u32, pub count: u32 }` + `pub fn batches<'a>(&'a self, run_id: &'a str, max_bytes: usize) -> impl Iterator<Item = pb::SetupBundleBatch> + 'a` — j번째 벌은 `(first + j) mod k`. 한 번에 묶음 하나만 만든다.
  - `pub const SETUP_BATCH_MAX_BYTES: usize = 1 << 20;`
- Produces(`CoordinatorState`):
  - `assignment_for(…) -> Option<(RunAssignment, Vec<WorkerStream>, Option<SetupSend>)>` — 잠금 안에서는 `Arc`만 복제한다. `setup_bundle_count` = `count`, 벌이 없으면 0.
  - `pub fn setup_begin(&self, run_id: &str, total: u32) -> SetupGuard`. 토큰은 `self.streams_shutdown.child_token()`(:450)으로 만든다 — 앱을 끄는 순간 만들어져 `abort_all`이 보지 못한 run도 준비를 시작하지 않는다. `SetupGuard { … }`: `cancel_token() -> CancellationToken`, `one_done()`, `mark_saved()`. `Drop`이 표에서 지우고 `saved`를 켠다(패닉에도).
  - `pub fn setup_progress(&self, run_id: &str) -> Option<(u32, u32)>` = (끝난 수, 전체).
  - `pub fn setup_saved(&self, run_id: &str) -> Option<CancellationToken>`.
  - `pub async fn cancel_dispatch_and_release(&self, run_id: &str, reserved: &[(String, WorkerTx)])` — `runs` 잠금에서 구성원 이름을 읽은 **뒤** `cancel_dispatch_failed`, 그다음 예약에서 구성원을 뺀 것만 `release_unsent_reservations`.
  - `abort`: 준비 표에 있으면 **`runs` 잠금을 쥔 채** 취소를 켠다(run이 `runs`에 이미 있어도). 그래야 조회와 취소 사이에 `enqueue`가 끼어들지 못한다. 결과는 `runs`에 있으면 지금 그대로, 없고 준비 표에 있으면 `AbortOutcome::NotStarted`, 둘 다 없으면 `NoRun`. 잠금 순서는 `runs` → 준비 표뿐이다(준비 표를 쥐고 `runs`를 잡지 않는다).
  - `pub fn old_worker_setup_message(worker_ids: &[String]) -> String` — 이름 자르기는 `old_worker_message`와 같은 도우미 `fn old_worker_subject(ids: &[String]) -> String`.
  - `reject_old_worker(&self, run_id: &str, worker_id: &str, caps: WorkerCaps) -> Option<String>` — run을 실패시켰으면 그 글. 본문 검사 먼저, 그다음 `base.setup_bundles.is_some() && !caps.accepts_setup_bundles`. 처리기는 받은 글을 `Abort.reason`으로 쓴다.

- [ ] **Step 1: 실패하는 순수 테스트**
  - `every_global_slot_gets_g_mod_k`: k 1..=7, 부하기 몫 `[3,1,5]`·`[10]`·`[2,2,2,2]`에서 부하기마다 받은 목록의 `i mod m`번째가 `(vu_offset + i) mod k`번 벌과 같다(모든 조합).
  - `batches_stay_under_limit`: 600 KB 벌 다섯 → 묶음 다섯, 각 `encoded_len() < 4 MiB`. 작은 벌 1,000개 → 묶음 수 > 1이 되는 작은 `max_bytes`로 각 묶음이 상한 이하, 이어 붙이면 원래 순서. 상한보다 큰 벌 하나는 혼자 한 묶음.
- [ ] **Step 2: 실패하는 coordinator 테스트**
  - `pool_assignment_sends_rows_then_bundles`: 데이터셋 바인딩 + 벌 3개, `fake_tx` → 받은 순서가 `Assignment(setup_bundle_count 3)`, `DatasetBatch…`, `SetupBundleBatch…`.
  - `assignment_without_bundles_has_no_bundle_messages`: `setup_bundle_count == 0`, `SetupBundleBatch` 0개.
  - `incomplete_dataset_stops_before_bundles`.
  - `slow_worker_does_not_pile_up_batches`: 벌 8개(1 MiB씩), 용량 32인 채널의 받는 쪽이 100 ms마다 하나씩 읽음 → 줄에 든 메시지 수가 늘 2 이하이고(기다림이 끝난 뒤 하나를 더 넣는다) 8개가 모두 온다. `abort_is_not_blocked_by_bundle_queue`: 받는 쪽이 읽지 않는 동안 같은 채널에 보낸 `Abort`가 1초 안에 줄에 들어간다. 벌을 받는 다른 테스트도 받는 쪽을 **동시에** 읽어야 한다(나중에 몰아 읽으면 여기서 멈춘다).
  - `abort_cancels_preparing_run`: `setup_begin` → `abort` → `NotStarted`, 취소 토큰 켜짐. guard를 버리면 `NoRun`.
  - `abort_after_enqueue_also_cancels_setup_token`: `setup_begin` → `enqueue` → `abort` → `NotStarted`이고 토큰도 켜짐.
  - `dropping_guard_marks_saved`, `progress_counts_done`, `setup_begin_after_shutdown_is_cancelled`(`shutdown_worker_streams()` 뒤의 토큰은 이미 켜져 있다).
  - `cancel_and_release_keeps_assigned_member`: 두 대 예약, `enqueue` 뒤 첫 대만 배정 → 호출 뒤 첫 대는 `assigned_run == Some(run)`, 둘째는 유휴.
  - `old_worker_is_rejected_for_bundle_run`·`old_worker_setup_message_text`(문구 표 글자, 6개 이름이면 `외 1개가`).
  - `pending_assignment_debug_hides_bundle_values`.
- [ ] **Step 3: 실패하는 스트림 테스트**(`setup_bundle_stream_test.rs`, `boot(Mode::Plain)` + 손 부하기): `registered_worker_receives_bundles_and_resend_repeats_them` — run id로 등록해 벌 3개를 받고, 같은 이름으로 다시 등록하면 다시 3개를 받는다.
- [ ] **Step 4: RED** → 컴파일 오류. 명령: `cargo nextest run -p handicap-controller --features in-process -E 'test(setup_bundles::) + binary(setup_bundle_stream_test)'`.
- [ ] **Step 5: 구현** — 두 보내는 자리가 같은 `async fn stream_setup_bundles(tx: &WorkerTx, run_id: &str, send: &SetupSend) -> bool`를 쓴다(보내기 실패면 `warn!` 뒤 `false`). 묶음을 만들기 **전에** `tx.max_capacity() - tx.capacity() > 1`인 동안 5 ms씩 쉬며 기다리고, 그사이 `tx.is_closed()`면 보내기 실패로 끝낸다 — 부하기가 느려도 줄에 묶음이 쌓이지 않는다(지금 줄은 32칸이라 묶음이 1 MiB면 부하기마다 32 MiB). 자리를 미리 잡는 `reserve_many`는 쓰지 않는다: 중단 메시지가 그 뒤에서 기다리게 된다. 등록 처리기에서는 시계 사슬(`run_known`) **앞**이다.
- [ ] **Step 6: GREEN** — 컨트롤러 전체 + 게이트 clippy + `cargo build --manifest-path desktop/src-tauri/Cargo.toml`.
- [ ] **Step 7: 되돌려 확인** — `first`를 0으로 고정하면 첫 순수 테스트 RED, 구성원을 `cancel_dispatch_failed` 뒤에 읽게 하면 `cancel_and_release_keeps_assigned_member` RED. 원복.
- [ ] **Step 8: 커밋** — `feat(controller): 준비 결과를 부하기에 나눠 보내기 + 준비 중 표 (setup-share A)`

### Task 10: `spawn_run`을 세 토막으로 (동작 불변)

동작이 바뀌지 않는 정리다. 새 테스트를 만들지 않고 지금 테스트가 그대로 통과하는 것이 증거다(`runs.rs`에 인라인 테스트가 있어 `tdd-guard`는 막지 않는다).

**Files:** Modify: `crates/controller/src/api/runs.rs:821-1210`

**Interfaces:**
- Produces:
  - `struct Launch { assignment: PendingAssignment, n: u32, total_vus: u32, startup_grace: Duration, backstop_total: Duration }`
  - `enum Reserved { NotPool, Pool { workers: Vec<(String, WorkerTx)>, counts: Option<Vec<(u32, u32)>> } }`
  - `fn start_jennifer(state: &AppState, run_id: &str, profile: &Profile)`(설정이 없으면 아무 일 없음)
  - `fn build_launch(state: &AppState, scenario_yaml: &str, profile: &Profile, metas: Vec<DatasetMeta>, env: &HashMap<String, String>, run_id: &str) -> Launch`
  - `async fn reserve_workers(state: &AppState, run_id: &str, profile: &Profile, launch: &Launch, force: bool) -> Result<Reserved, (String, ApiError)>` — 오류를 내기 전에 자기가 잡은 예약을 푼다. `fail_run_start(… BeforeEnqueue)`는 부르는 쪽이 한 번.
  - `async fn begin_load(state: &AppState, row: RunRow, launch: Launch, reserved: Reserved) -> Result<RunRow, ApiError>` — `enqueue` → `row_if_no_longer_pending` → 배정 또는 dispatch. Task 11이 취소 토큰 인자를 더한다.

- [ ] **Step 1: 기준 기록** — `cargo nextest run -p handicap-controller --features in-process`의 테스트 수와 결과를 적는다.
- [ ] **Step 2: 나누기** — `spawn_run` 본문은 용량 사전 검사 → `insert` → `start_jennifer` → `build_launch` → `reserve_workers` → `begin_load`가 된다. 로그·오류 글·HTTP 코드·순서는 그대로다.
- [ ] **Step 3: 확인** — 같은 명령의 테스트 수와 결과가 같다. `git diff -- crates/controller/src/api/runs.rs`에서 `mod tests` 안이 바뀌지 않았다. 게이트 clippy.
- [ ] **Step 4: 커밋** — `refactor(controller): spawn_run을 준비·예약·시작으로 나눔 — 동작 불변 (setup-share A)`

### Task 11: 컨트롤러 — 준비한 뒤 부하 시작, 진행·중단 (D2·D8)

**Files:**
- Modify: `crates/controller/src/api/runs.rs`(`spawn_run`, `build_launch`, `pool_old_worker_violation` :656, `get` :1245, `SetupLive` :76, `abort_run` :2173), `crates/controller/src/grpc/coordinator.rs`(`setup_test_hook` 칸·타입·`CoordinatorState::new`)
- Test: `runs.rs` 인라인, `crates/controller/tests/setup_share_run_test.rs`(새, `mod common;`)

**Interfaces:**
- Consumes: Task 1 `release_pool_reservation`·`lost_reservation`, Task 7 `SetupShare::of`·`prep_bindings`·`setup_run_count`, Task 8 `SetupPlan`·`execute`·`save_stats`, Task 9의 `CoordinatorState` 함수들, Task 10의 토막.
- Produces:
  - `SetupLive.total: Option<u32>`(`skip_serializing_if = "Option::is_none"`). `pending`이고 준비 표에 있으면 `{ok: 끝난 수, failed: 0, interrupted: 0, total: K}`. `running`일 때는 `total` 없이 지금 그대로.
  - `build_launch`: 공유 방식이면 준비 바인딩을 `data_bindings`에서 빼고, YAML은 `maybe_strip_think` 뒤 `setup`을 떼어 낸다. `setup`을 떼지 못하면(다시 읽기 실패) 원본을 보내지 않고 오류다. 그래서 반환은 `Result<Launch, ApiError>`로 바뀐다. 이 오류도 행을 만든 뒤에 나므로 `fail_run_start(…, BeforeEnqueue)`를 거친다 — `?`로 흘리면 행이 감시 없이 `pending`에 남는다. 글은 문구 표의 「내부 오류」, 응답은 `ApiError::Internal`(500).
  - `begin_load(…, cancel: Option<&CancellationToken>)`: `row_if_no_longer_pending`이 `None`을 준 뒤, 배정·dispatch **앞**에서 토큰이 켜져 있으면 예약을 풀고 `cancel_dispatch_failed`를 부르고 행은 그대로 돌려준다. 앱 종료는 행을 `pending`으로 두고 `coord.abort`만 부르므로(`in_process.rs` `abort_all`) 상태 재확인만으로는 부하가 시작된다. 키 없는 run은 `None`.
  - 시험용 문: `#[cfg(test)]`로만 있는 `CoordinatorState.setup_test_hook: Arc<Mutex<Option<SetupTestHook>>>`. `SetupTestHook`은 자리(`BeforeEnqueue` = 9의 확인을 모두 마치고 `enqueued`를 켜기 바로 앞, `AfterBeginLoad` = `begin_load`가 돌아온 바로 뒤)와 할 일(기다리기 `Arc<Notify>` 또는 패닉), 그리고 도착을 알리는 `reached: Arc<Notify>`다. 시험은 `reached`를 받은 **뒤에** 중단한다 — 먼저 중단하면 준비 실행이 취소돼 `begin_load`를 거치지 않고 통과한다. `AppState`에는 칸을 더하지 않는다.
  - `async fn prepare_then_load(state: AppState, job: SetupJob)`(백그라운드 안쪽 태스크)와 그것을 지켜보는 바깥 태스크. `SetupJob { row, launch, reserved, profile, scenario, prep: Vec<(DataBinding, DatasetMeta)>, literals, count, guard: SetupGuard, enqueued: Arc<AtomicBool> }`.

**`spawn_run`의 공유 갈래** — 키가 없으면 Task 10의 길 그대로다.

1. 용량 사전 검사 → `insert` → `build_launch`(Jennifer는 아직) → `reserve_workers`(`pool_old_worker_violation`이 본문 검사 뒤 `pool_workers_without_bundles`도 본다).
2. `setup_begin(run_id, K)` → `row_if_no_longer_pending(state, run_id, &예약)`이 행을 주면 그대로 돌려준다.
3. 백그라운드를 띄우고 `Ok(row)`(행은 `pending`).

**백그라운드**

**4–9의 규칙 하나: `begin_load`를 부르기 전에 끝나는 길은 모두 먼저 `release_pool_reservation(run_id, &예약)`을 부른다.** `fail_run_start`는 예약을 풀지 않으므로 빠뜨리면 부하기가 「사용 중」으로 남아 다음 run이 쓰지 못한다. 두 번 불러도 해가 없다(Task 1).

4. `SetupPlan`을 만든다(데이터 행은 실행마다 하나씩 읽는다).
5. `execute`를 돌리면서 예약한 채널들의 `closed()`를 함께 기다린다(`select_all`은 빈 목록에서 패닉하므로 예약이 없으면 `std::future::pending()`). 하나가 닫히면 실행용 자식 취소 토큰을 켜고 `execute`의 결과를 받은 뒤 「부하기 빠짐」. 단 중단 토큰이 켜져 있으면 「빠짐」으로 보지 않고 6을 거쳐 7로 간다 — 앱 종료도 채널을 닫으므로 「빠짐」이라고 적으면 안 된다.
6. `save_stats`(실패는 `warn!`만) → 성공이 아니면 예약 풀기 → `guard.mark_saved()`. 중단 API가 답할 때 부하기도 유휴여야 하므로 이 순서다.
7. 사용자의 중단·앱 종료면(중단 토큰): 여기서 끝낸다. **행의 상태는 건드리지 않는다**(중단 API·앱 종료가 이미 정했다).
8. 실패·부하기 빠짐이면: `fail_run_start(…, BeforeEnqueue)`(응답할 곳이 없으니 결과는 버린다).
9. 성공이면: 중단 토큰이 켜져 있으면 예약을 풀고 7 → `lost_reservation`이 이름을 주면 예약을 풀고 「부하기 빠짐」으로 8 → `start_jennifer` → `launch.assignment.setup_bundles = Some(..)` → `enqueued`를 켜고 `begin_load`. guard는 `begin_load`가 끝난 뒤 버린다(그 사이의 중단은 `runs` 표를 먼저 본다).
10. 바깥 태스크: 안쪽이 패닉이면 `enqueued`가 꺼져 있을 때 `release_pool_reservation`, 켜져 있을 때 `cancel_dispatch_and_release`, 그다음 `mark_failed_if_active(「내부 오류」)`. 바깥이 예약 목록 사본을 쥐므로 부하기 스트림은 `begin_load`가 끝날 때까지 열려 있다(해는 없다 — 주석 한 줄).

`abort_run`은 `coord.setup_saved(&id)`를 `coord.abort` **앞**에서 받아 두고, 있으면 `abort` 뒤 `tokio::time::timeout(2초, token.cancelled())`로 기다린 다음 사유를 쓴다.

- [ ] **Step 1: 실패하는 인라인 테스트**(`state_with`·`pool_state_with_two_workers`·`CountingDispatcher`, wiremock 로그인)
  - `without_share_never_registers_as_preparing`: 키 없는 run → `spawn_run` 안에서 `setup_progress`가 늘 `None`(`CountingDispatcher.dispatch` 시점에 확인), dispatch 1회.
  - `shared_run_returns_pending_then_dispatches_once`: 201에 해당하는 행이 `pending`이고 그때 dispatch 0회, 준비 뒤 1회.
  - `setup_failure_never_dispatches`: 401 → dispatch 0회, 행 `failed`와 문구 표 글자, 통계 행 있음. 풀 모드로도: 배정 메시지 0개, 두 대 모두 유휴.
  - `worker_yaml_has_no_setup_and_snapshot_keeps_it`: 배정의 YAML을 읽으면 `setup_steps()`가 비고 `runs.scenario_yaml`은 원본 글자 그대로. 「think 무시」 open-loop이면 준비 요청도 think 없이 나간다(준비 스텝 think 60초인데 5초 안에 끝남).
  - `prep_binding_is_not_sent`: `unique` 5행 준비 바인딩 + 다른 `iter_sequential` 바인딩 → 배정의 `data_bindings` 1개.
  - `panic_before_enqueue_releases_and_fails`·`panic_after_enqueue_keeps_assigned_worker`: `setup_test_hook`으로 안쪽 태스크를 두 자리에서 패닉시킨다(둘째는 두 대 모두 배정받은 뒤라 둘 다 `assigned_run == Some(run)`이어야 한다. 일부만 배정된 경우는 Task 9의 테스트가 본다).
  - `unreadable_launch_fails_the_run`: `build_launch`를 실패하게 만든 시나리오 글자(검사를 거치지 않고 `spawn_run`을 직접 부른다) → 500이 돌아오고 행은 `failed`, `message`는 문구 표의 「내부 오류」 글.
  - `missing_row_releases_workers`: 풀 두 대, 데이터셋 행이 `row_count`보다 적음 → 행은 `failed`와 「데이터 행 읽기 실패」 글, 두 대 모두 유휴.
  - `jennifer_starts_after_setup`: 준비 중에는 수집 행 0개, 시작 뒤 생긴다.
- [ ] **Step 2: 실패하는 중단 테스트**
  - `abort_while_preparing`: 응답 30초인 로그인에서 100 ms 뒤 `abort_run` → 2초 안에 200, 행 `aborted`·「부하를 시작하기 전에 중단했습니다」, 돌아온 시점에 통계 행(`interrupted ≥ 1`)이 있다, 부하기 유휴, 배정 0개.
  - `abort_before_preparing_is_registered`: `AFTER INSERT ON runs` 트리거로 행을 `aborted`로 → 준비 요청 0건, 예약 풀림, 그 행을 돌려준다.
  - `abort_between_setup_and_enqueue`: `setup_test_hook`으로 `enqueue` 앞에 세워 두고 `abort_run` → 배정·dispatch 0회, `aborted`, 풀이면 두 대 모두 유휴.
  - `shutdown_between_setup_and_enqueue`: 같은 자리에 세워 두고 `coord.abort`만 → 배정·dispatch 0회, 부하기 유휴, 행은 `pending`. 풀과 비풀 둘 다.
  - `abort_all_leaves_row_pending_but_stops_setup`: `coord.abort`만 → 준비 요청이 멈추고 행은 `pending`.
- [ ] **Step 3: 실패하는 통합 테스트**(`setup_share_run_test.rs`, 손 부하기 + REST)
  - `preparing_run_shows_progress`: 5행, 응답 2초 → 폴링에서 `setup_live.total == 5`가 보이고, `running`이 된 뒤에는 `total` 키가 없다.
  - `two_workers_get_matching_rows`: 부하기 둘(10 VU씩), open-loop 슬롯 20, 계정 5행 → 두 부하기가 받은 벌의 (토큰, `account_no`) 짝이 모두 같은 계정이고 `setup_bundle_count`는 각각 5.
  - `worker_leaving_during_setup_stops_the_run`: 100행(K = 100), 응답 500 ms, 첫 로그인이 도착한 뒤 한 대의 연결을 끊음 → `failed`와 그 이름, 남은 부하기 유휴, 로그인 수가 K보다 적다.
  - `reregistered_worker_is_not_assigned_on_old_channel`: 부하기 둘, 준비 중 한 대가 같은 이름의 새 스트림으로 등록(옛 스트림은 열어 둔다) → `failed`, 세 스트림 모두 배정 0개, 두 대 모두 유휴.
  - `old_worker_in_pool_is_rejected_before_setup`: 400과 글자, 로그인 0건, `?force=true`도 같다.
  - `second_run_while_preparing_does_not_steal_workers`: 두 대를 모두 쓴 run1이 준비하는 동안 run2 생성 → 지금의 빈 풀 400, run1은 배정까지 간다.
  - `abort_during_hung_setup_is_prompt`: 답하지 않는 로그인, `http_timeout` 600 → REST 중단이 3초 안에 답하고 5초 안에 부하기가 유휴.
  - `dataset_delete_is_refused_while_preparing`: 409.
  - `failed_setup_report_is_readable`: 실패한 run의 `GET …/report` 200, `setup.failed == 1`, `started_at`은 null. CSV·XLSX 내보내기도 200.
- [ ] **Step 4: RED** — 새 테스트 이름으로 실행해 실패(준비 요청이 슬롯 수만큼이거나 값이 없음)를 본다.
- [ ] **Step 5: 구현.**
- [ ] **Step 6: GREEN** — 컨트롤러 전체 + 게이트 clippy + 새 통합 파일을 10번 반복(`--test-threads 1` 없이)해 흔들림이 없는지 본다.
- [ ] **Step 7: 되돌려 확인** — ⓪ 예약 풀기를 6에만 두면 `reregistered_worker_…`의 유휴 단언 RED. `begin_load`의 토큰 확인을 빼면 `shutdown_between_setup_and_enqueue` RED ① `lost_reservation` 확인을 빼면 `reregistered_worker_…` RED ② `closed()` 기다리기를 빼면 `worker_leaving_…`의 로그인 수 단언 RED ③ `abort_run`의 기다리기를 빼면 `abort_while_preparing`의 통계 단언 RED. 세 번째가 초록이면 통계 저장 앞에 시험용 지연을 넣어 다시 본다. 원복.
- [ ] **Step 8: 커밋** — `feat(controller): 준비 스텝을 먼저 실행하고 결과로 부하 시작 (setup-share A)`

### Task 12: 진짜 부하기로 끝까지 + 기록 (US1·US2·US4·US5)

**Files:**
- Create: `crates/controller/tests/setup_share_e2e.rs`(`e2e_test.rs`의 `worker_bin_path()`·`multi_worker_fanout_e2e.rs` 하니스 모양)
- Create: `docs/adr/0070-setup-share.md` + `docs/adr/README.md` 줄, 루트 `CLAUDE.md` 결정 인덱스 한 줄
- Modify: `docs/adr/0062-*.md`(ADR-0070을 가리키는 한 줄), `crates/engine/CLAUDE.md`·`crates/controller/CLAUDE.md`·`crates/worker-core/CLAUDE.md`(배운 함정 — 한 줄씩)

- [ ] **Step 1: 테스트**
  - `us1_once_open_loop`: 슬롯 50, `once`, 2초 → 로그인 **1건**, 본 요청이 모두 그 토큰과 쿠키.
  - `us2_per_row_two_workers`: 계정 5행(`unique`), open-loop 슬롯 20·`worker_count` 2 → 로그인 **5건**, 본 요청마다 토큰과 `account_no`가 같은 계정, run이 정한 시간까지 돌고 `completed`.
  - `us4_failed_setup_sends_nothing`: 넷째 계정만 401 → 본 요청 **0건**, `message`가 `준비 스텝에 실패해 부하를 시작하지 않았습니다. 5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)`.
  - `us5_default_is_unchanged`: 같은 시나리오에서 키만 뺀 run → 로그인이 쓰인 슬롯마다 한 건(본 요청의 서로 다른 토큰 수와 같고 1보다 크다), 준비 통계의 `worker_id`가 부하기 이름.
  - `closed_and_curve_share_too`: 고정 VU 10과 VU 곡선 최고 10, `once` → 각각 로그인 1건.
- [ ] **Step 2: 실행** — `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --features in-process -E 'binary(setup_share_e2e)'`. 실패하면 앞 task의 결함이다 — 여기서 덮지 말고 원인 task의 코드를 고치고 그 자리에 좁은 테스트를 더한다.
- [ ] **Step 3: ADR-0070** — 결정(run 설정 + 컨트롤러가 부하 전에 실행 + 벌 나눠 주기), 버린 안 둘(부하기가 각자 실행, 토큰 붙여넣기 칸), 준비 바인딩은 행 전체 고정, 한계(준비 요청은 컨트롤러에서 나감, 토큰 갱신 없음, 데스크톱 릴리즈는 `panic = "abort"`라 준비 중 패닉이면 앱이 통째로 끝나고 run은 다음 시작 때 정리됨).
- [ ] **Step 4: 커밋** — `test(controller): 준비 한 번만·행마다 한 번 종단 시험 + ADR-0070 (setup-share A)`

## 마무리 (orchestrator)

1. **요청당 CPU** — `/perf-ab`로 master와 견준다(키 없는 run). 이어서 작업 트리 바이너리로 `once` run과, 같은 토큰을 시나리오 변수에 넣고 준비를 뺀 run의 요청당 CPU를 견준다(VU 50과 1,000 — 벌 포인터를 여러 코어가 함께 고치는 비용). 느려졌으면 멈추고 원인을 본다.
2. **라이브**(`/live-verify`, 요청을 세는 응답기, REST로 run 생성) — spec §6 「라이브」 중 A로 볼 수 있는 것: US1(슬롯 200), US2(부하기 2대, 슬롯 200), US4, US5, 준비 중 중단 뒤 부하기 유휴, 10,000행 × 슬롯 10,000의 준비 시간·컨트롤러 메모리, **메모리 셋**(릴리즈 빌드, RSS를 5초마다): ⓐ 값 1 MiB 벌 하나를 동시에 도는 슬롯 1,000개가 쓸 때(본 요청에는 싣지 않음) 값만 2 KiB로 줄인 같은 run보다 64 MiB 넘게 크지 않음 ⓑ 벌을 쓰는 초당 2,000 × 180초 run에서 60초와 180초의 부하기 RSS 차이가 32 MiB 이하(§B112의 쌓이는 문제가 없음) ⓒ 벌 10,000개(하나 2 KiB)를 만들고 보내는 동안 컨트롤러 RSS 증가 128 MiB 이하, 같은 준비를 한 번 더 했을 때 둘째 run이 더하는 RSS 16 MiB 이하(할당기가 푼 메모리를 쥐고 있을 수 있어 RSS가 내려가는 것으로는 판정하지 않는다. 넘으면 멈추고 원인을 본다), Jennifer를 켠 채 준비에 실패한 run의 응답. `RUST_LOG=debug`로 띄운 컨트롤러·부하기 로그에 응답기가 준 토큰·쿠키 글자가 0건인지 `grep -c`로 센다. **`Connection: close`**(사용자 요청 2026-12-17 — 지금은 close로는 성능을 잴 수 없는 수준이라 쓰지 않지만 나중을 대비해 확인한다). 연결 수와 요청마다의 헤더를 세는 응답기로 셋을 본다: ⓐ 준비 스텝에만 넣은 `per_row` 200행 run — 준비 요청 200건에 연결 200개, 본 요청의 (토큰, 쿠키) 짝은 헤더가 없을 때와 같음 ⓑ 본 스텝에만 넣은 `once` run(초당 50, 30초) — 로그인 1건, 본 요청 수만큼 연결, 모든 본 요청에 토큰과 쿠키, 전송 실패 0건 ⓒ ⓑ를 초당 2,000으로 올린 run과 헤더를 뺀 같은 run — 실제 RPS, 전송 실패의 종류와 수, `netstat -an`의 `TIME_WAIT` 수를 나란히 적는다. ⓒ는 합격 기준이 아니라 어디에서 막히는지 남기는 기록이다.
3. **리뷰** — task마다 2단계(Task 2–6·8·9·11의 코드 품질은 opus), 끝에 `handicap-reviewer`와 **`security-reviewer`**(필수).
4. **기록** — build-log 한 단락, roadmap §B(마지막 번호 + 1: spec §11의 판단과 비용, §5의 후보 둘, 문구 표의 spec에 없던 글 둘, 쿠키 상한에서의 최악 메모리(10,000 슬롯 794 MiB), 벌 합계 상한에서의 최악 메모리(run마다 프로세스마다 256 MiB), 준비 응답 본문을 상한 없이 읽음, 풀 배정이 부하기 하나씩 차례로 보내므로 벌이 크면 60초 등록 기한에 걸릴 수 있음 — 데이터셋 행도 지금 같다), 현황판에 「다음 = 조각 B(화면), A만으로는 릴리즈하지 않음」. spec §11의 `working-rules.md` 「로그인」 예외 줄은 그 문구가 생기는 조각 B에서 적는다.
5. 머지와 push는 사용자에게 묻는다.

## Spec 대응

| Spec | Task |
|---|---|
| D1 | 7 |
| D2 | 1, 9, 10, 11 |
| D3 | 3, 8 |
| D4 | 2, 7, 8 |
| D5 | 5, 9, 11(YAML에서 `setup` 떼기) |
| D6 | 6, 9 |
| D7 | 6, 9, 11 |
| D8 | 9, 11 |
| D9 | 8, 11 |
| D10 | 3, 8 — 유효성 배지 문구는 조각 B |
| D11·D12 | 조각 B |
| D13 | 2, 6, 8, 9, 마무리 2·3 |
| D14 | 4, 5, 8, 9, 마무리 2 |
| §4 기본 동작 불변 | 4, 5, 6, 7, 10, 11, 12, 마무리 1 |
