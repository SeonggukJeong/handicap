# 요청별로 양을 다르게 보내기 A2 — 요청별 목표 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** run 설정 `request_mix`에 시점마다 요청별 횟수(또는 전체 RPS와 비율)를 적으면, 컨트롤러가 흐름별 시작 횟수를 계산해 부하기들이 그 수대로 보낸다. 미리보기 API가 나갈 수·안 되는 시점·이유·고친 값을 돌려준다. 화면은 없다(C).

**Architecture:** 계산은 엔진의 순수 모듈 `request_mix` 하나다 — 검사 · 횟수표 · 가장 가까운 0 이상의 답(NNLS) · 이유 · 고치기 → `MixPlan`. 컨트롤러는 검사하면서 만든 `MixPlan`을 풀 사전 검사·배정·감시·Jennifer 상한·스냅샷까지 그대로 넘기고(다시 계산하지 않음), proto `Profile.request_mix`로 구간만 부하기에 보낸다. 부하기는 기존 도착률 루프에 「내 차례의 다음 도착 시각과 흐름」을 주는 원천 하나를 끼운다 — 모든 부하기가 같은 전체 순서를 계산하고 자기 차례만 보낸다.

REVIEW-GATE: APPROVED

**Tech Stack:** Rust(engine·proto·worker·controller), SQLite migration 0038, TypeScript·React(Zod·Vitest + RTL).

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — A2 = **R2**·**R3**·**R4**·**R5**·**R6** · R7의 `request_mix` 몫 · **R8의 API** · 「조각」 절의 「A2와 C 사이」 · 확인 방법(순수 함수·스케줄·라이브). 리포트 JSON·조건 글자(A3)와 화면(B–D)은 범위 밖.

## 사용자 스토리 (US) — spec에서 그대로, A2가 맡는 부분

- **US1**: QA가 마감이 가까워지면 구매 요청만 급증하는 서비스를 시험하려고 시점마다 요청별 횟수(또는 전체 RPS와 비율)를 적어 실행하면 — 성공하면 대상 서버에 온 요청이 적은 대로 늘고 줄며, 목록 조회는 그대로인데 구매만 늘어난 것을 본다.
- **US2**: QA가 평소 비율대로 부하를 주려고 시점 하나만 적어(요청별 횟수, 또는 전체 RPS와 비율) 실행하면 — 성공하면 처음부터 끝까지 같은 비율로 요청이 나간 것을 본다.
- **US3**: QA가 구매 전에 배당률 조회가 꼭 필요한 것처럼 순서가 있는 서비스에서 요청별 숫자만 적으면 — 성공하면 순서를 지키면서 적은 숫자대로 나간 것을 본다. 만들 수 없는 숫자면 실행하기 전에 어느 시점이 왜 안 되는지 본다.
- **US4**: QA가 로그인이 필요한 서비스에서 로그인을 준비 스텝에 한 번만 적고 실행하면 — 성공하면 구매가 급증해도 로그인 요청은 준비 스텝에서 정한 횟수뿐인 것을 본다.

A2에서는 「적는다」가 API 본문이고 「본다」가 미리보기 답과 대상 서버의 기록이다. US5는 A3·D.

## Global Constraints

- **한 번만 계산**: `request_mix::plan`은 검사 자리(run 생성·프리셋 저장·예약 저장·예약 실행)와 미리보기에서만 부른다. run 하나에 한 번이고, 그 `MixPlan`을 `Arc`로 넘긴다. 부르는 자리는 모두 `spawn_blocking` 안이다.
- **`+ − × ÷ √`만**: 스케줄러(R4·R5)에 `sin`·`exp`·`powf`·`mul_add`를 쓰지 않는다(운영체제가 달라도 비트까지 같아야 한다). 부하기 차례는 `i64` 정수로만 정한다.
- **안 쓰는 run은 그대로**: `stages` run의 도착 시각은 비트까지, 저장된 `profile_json`은 바이트까지 지금과 같다. 도착 하나에 더해지는 일은 `match` 갈래 하나, 요청 하나에는 0.
- **상한(이름 붙은 상수 하나씩, `request_mix/mod.rs`)**: `MAX_ROWS` 200 · `MAX_POINTS` 100 · `MAX_REPEAT` 1,000 · `MAX_TOTAL_SECONDS` 2,678,400 · `MAX_RATE` 1,000,000 · `MAX_ROW_URL_CHARS` 2,000 · `MAX_TOTAL_SLOTS` 10,000 · 시점 이름 `mix::MAX_FLOW_NAME_CHARS`(100).
- **400 글(byte-exact)** — `{n}`·`{i}`는 1부터. 스텝 이름은 싣고 흐름·시점 이름은 싣지 않는다(번호만). 이 표의 순서대로 검사하고 처음 걸린 것 하나를 낸다. 부하 칸(첫 네 줄)은 `validate_run_config_with`, 나머지는 `request_mix::plan`.

  | 자리 | 글 |
  |---|---|
  | 함께 쓴 칸(`vus`·`duration_seconds`·`ramp_up_seconds`는 0보다 클 때, 나머지는 있을 때. 순서 `stair`·`steady`·`vu_stages`·`stages`·`target_rps`·`vus`·`duration_seconds`·`ramp_up_seconds`·`think_time`) | `요청별 목표(request_mix)에는 {칸}을 함께 쓸 수 없습니다` |
  | `max_in_flight` 없음 | `요청별 목표(request_mix)는 max_in_flight가 필요합니다` |
  | `max_in_flight` 범위 | 지금 글 `max_in_flight must be between 1 and 10000` |
  | `max_in_flight < worker_count` | 지금 #3 글 그대로 |
  | 본 스텝 없음 | `본 스텝이 없는 시나리오는 요청별 목표로 실행할 수 없습니다` |
  | 줄 0개 | `줄이 하나 이상 필요합니다` |
  | 줄 200개 초과 | `요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다` |
  | `steps`·`flow`·`start` 가운데 하나만이 아님, `start: false` | `{n}번째 줄에는 steps·flow·start 가운데 하나만 적습니다` |
  | `steps: []` | `{n}번째 줄에 스텝이 없습니다` |
  | `url` 길이 | `{n}번째 줄의 주소가 2,000자를 넘습니다` |
  | 본 스텝 http에 없는 id(준비 스텝 포함) | `{n}번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: {id}`(id는 100자까지, 금지 글자는 `?`로) |
  | 셀 수 없음 | `스텝 「{이름}」은 조건에 따라 달라 목표를 적을 수 없습니다` |
  | 나가지 않음 | `스텝 「{이름}」은 나가지 않는 요청이라 목표를 적을 수 없습니다` |
  | 겹침 | `스텝 「{이름}」이 두 번 들어 있습니다` |
  | 없는 흐름 | `{n}번째 줄의 흐름을 시나리오에서 찾을 수 없습니다` |
  | 쓸 수 없는 흐름 줄 | `{i}번째 흐름에는 목표를 적을 수 있는 요청이 있어 흐름 줄을 쓸 수 없습니다` |
  | 같은 흐름 줄 둘 | `{i}번째 흐름의 줄이 두 번 들어 있습니다` |
  | 쓸 수 없는 `start` 줄 | `시작 줄은 흐름 나누기가 없고 목표를 적을 수 있는 요청도 없는 시나리오에만 쓸 수 있습니다` |
  | 빠진 스텝 | `스텝 「{이름}」의 목표가 없습니다` |
  | 빠진 흐름 줄 | `{i}번째 흐름에는 목표를 적을 수 있는 요청이 없어 흐름 줄이 필요합니다` |
  | 빠진 `start` 줄은 「줄 0개」가 먼저 잡는다. `start` 줄이 둘 | `시작 줄은 하나만 쓸 수 있습니다` |
  | 시점 수 | `시점은 1개 이상 100개 이하여야 합니다` |
  | 시점 이름 | `{n}번째 시점의 이름은 100자 이하여야 합니다` · `{n}번째 시점의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다` |
  | 시점 하나 | `시점이 하나면 at_seconds는 0이어야 합니다` · `시점이 하나면 length_seconds(1 이상)가 필요합니다` |
  | 시점 둘 이상 | `{n}번째 시점의 시각은 앞 시점보다 뒤여야 합니다` · `시점이 둘 이상이면 length_seconds를 쓸 수 없습니다` |
  | `repeat` | `반복은 1 이상 1,000 이하여야 합니다` |
  | 길이 × 반복 | `전체 길이는 2,678,400초(31일) 이하여야 합니다` |
  | `values` 개수 | `{n}번째 시점의 값 개수가 줄 개수와 다릅니다` |
  | 값·`total_rps`가 유한하지 않거나 범위 밖 | `{n}번째 시점의 값은 0 이상 1,000,000 이하여야 합니다` |
  | `share`에 `total_rps` 없음 / `rate`에 있음 | `{n}번째 시점에 total_rps가 필요합니다` / `횟수로 적을 때는 total_rps를 쓸 수 없습니다` |
  | `total_rps > 0`인데 비율 합 0 | `{n}번째 시점의 비율 합이 0입니다` |
  | 모든 줄(흐름·시작 줄 포함)의 초당 목표 합 | `{n}번째 시점의 합이 1,000,000을 넘습니다` |
  | 모든 시점의 모든 값이 0 | `적어도 한 시점에 0보다 큰 값이 있어야 합니다` |
  | 시작 합 × 반복 ≤ ½ | `보낼 요청이 없습니다` |

- **옛 부하기 글(byte-exact)**: run에 `request_mix`가 있으면 `부하기 {subject} 옛 버전이라 요청별 목표로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 다른 부하 방식으로 실행하세요`. 없고 `mix`만 있으면 A1 글 그대로.
- **부하기 실패 글(byte-exact)**: `요청별 목표 계획이 시나리오와 맞지 않아 실행하지 않았습니다`.
- **화면 문구(byte-exact, 모두 `ko.ts`)**: 요약 `요청별 · 최고 {n} RPS · {길이}` / 요청 줄이 없으면 `요청별 · 최고 초당 {n}번 시작 · {길이}`(`n`은 소수 첫째 자리까지, `길이` = `formatDurationKo`) · 거르기 `요청별` · 막는 글(실행 창·예약 폼 같음) `이 설정은 요청별 목표로 실행합니다. 이 화면에서는 아직 고칠 수 없어 저장과 실행을 막았습니다.`
- 「갈래」·「받은」을 문구에 쓰지 않는다. 변명 주석 금지(working-rules §7).
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1` · cargo 커밋은 단일 FOREGROUND 600000ms). UI 게이트 `pnpm lint && pnpm test && pnpm build`. `tdd-guard`: **테스트 편집을 가장 먼저**. 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.

## spec에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- **미리보기의 이유는 글이 아니라 구조**로 준다(줄 번호와 횟수). 줄 이름을 줄이고 「외 n개」를 붙이는 일은 화면(C)이 같은 줄 이름으로 한다. spec R3의 문장은 C가 그대로 쓴다.
- 짝 이유의 배수는 정수 쌍 `[p, q]`(「p를 2번 보낼 때마다 q가 적어도 1번」)로 준다 — q가 p보다 적게 나가는 흐름이면 배수가 1보다 작다.
- spec R6은 「풀 사전 검사 앞으로 시나리오 읽기를 옮긴다」고 적었다. 목적은 사전 검사가 계산 결과를 받는 것이다. 계산을 그보다 앞인 검사 단계에서 끝내 `spawn_run`에 넘기므로 읽기 순서는 바꾸지 않는다.
- 새 진입점 `run_scenario_request_mix`를 두고 `RunPlan`에는 칸을 더하지 않는다(리터럴 47개 파일이 그대로).
- 흐름·시작 줄도 시점의 합 상한 1,000,000에 넣는다(초당 시작 수가 상한 없이 커지지 않게).
- 시점 이름은 비어도 되고 겹쳐도 된다.
- 꺼진 예약을 저장할 때는 `request_mix::validate`(줄·시점·값·스텝 검사 전체)를 건너뛰고 다시 켤 때 한다(시나리오가 바뀌어 어긋난 예약도 끌 수 있게). 부하 칸 검사는 그대로 한다. spec R2에도 적었다.
- 최고 초당 시작을 정수로 올릴 때는 `⌈최고 × (1 − 1e-9)⌉`(최소 1) — 계산 끝자리 때문에 540이 541이 되지 않게.
- 리포트의 도착률 카드 셋은 A3까지 이 run에 보이지 않는다(목표가 `null` — 닫힌 방식과 같은 처리). 서버의 슬롯 부족 진단은 A2부터 맞는 수를 쓴다.
- spec 「확인 방법」의 「경고 시점 셋」은 승인 목업의 식(`구매 > 배당률 + 0.05`)으로 다시 계산하면 **둘**(「마감 1분 전」·「마감」)이다. spec을 이 plan과 함께 바로잡았다.

## Review Focus

1. **저장한 뒤 시나리오가 바뀐 프리셋·예약**: 스텝이 빠지거나 `if` 안으로 옮겨졌으면 예약 실행이 다른 부하를 보내지 않고 이유가 적힌 실패 사건이 남아야 한다 → Task 4 `schedule_fire_records_request_mix_mismatch`.
2. **몫이 0인 부하기**: 자기 차례를 찾느라 전체 순서를 끝까지 훑으면 그 부하기가 취소도 못 받고 멈춘다 → Task 2 `zero_weight_owner_returns_none_at_once`, Task 3 `zero_weight_worker_waits_for_the_deadline_and_obeys_cancel`.
3. **앞이 오래 0인 run**(첫 시점이 10분 뒤, 또는 0에서 천천히 오름): 시작 감시가 멀쩡한 run을 죽이면 안 된다 → Task 5 `startup_grace_covers_a_late_first_arrival`.
4. **기록에서 옮긴 소수**(33.3과 33.33): 볼 수 없는 차이로 경고하면 QA가 경고를 믿지 않게 된다 → Task 1 `small_decimal_mismatch_is_not_a_problem`.
5. **막힌 실행 창에서 다른 프리셋을 고름**: 막음이 풀리고, 앞 프리셋의 `request_mix`가 따라 나가지 않아야 한다. 거꾸로 부하 방식만 바꿔서는 풀리지 않는다 → Task 7 `loading_another_preset_lifts_the_block`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `crates/engine/src/request_mix/{mod,counts,solve,explain,plan}.rs`(새) | 설정 타입·검사·횟수표·계산·이유·고치기 | 1 |
| `crates/engine/src/request_mix/schedule.rs`(새)·`runner.rs`(`ArrivalSchedule::time_at`) | 도착 순서와 부하기 차례 | 2 |
| `coordinator.proto`·`crates/proto/src/lib.rs`·`crates/engine/src/runner.rs`·`crates/worker/src/lib.rs` | 와이어 17번·진입점·모양 검사 | 3 |
| `crates/controller/src/request_mix.rs`(새)·`store/{mod,runs}.rs`·`api/{runs,presets,schedules}.rs`·`schedule/runner.rs` | 칸·검사 네 자리·스냅샷 칸 | 4 |
| `api/runs.rs`·`grpc/{profile,coordinator}.rs`·`jennifer/collector.rs`·`report.rs` | run 만들기 배선 | 5 |
| `crates/controller/src/api/request_mix.rs`(새)·`api/mod.rs`·`app.rs` | 미리보기 | 6 |
| `ui/src/api/{schemas,runPrefill}.ts`·`components/run/*`·`runs/*`·`print/*`·`pages/RunDetailPage.tsx`·`i18n/ko.ts` | 읽고 지우지 않기·막기·표시 | 7 |

줄번호는 HEAD `5a24680a` 기준이다. 앞 task가 밀어 놓으므로 `grep -n`으로 다시 찾는다.

---

### Task 1: 설정 타입과 흐름별 시작 횟수 계산 (엔진 순수 함수)

**Files:**
- Create: `crates/engine/src/request_mix/{mod,counts,solve,explain,plan}.rs`, `crates/engine/tests/request_mix_plan.rs`
- Modify: `crates/engine/src/lib.rs`

**Interfaces:**
- Consumes: `mix::main_mix`, `mix::MAX_FLOW_NAME_CHARS`, `text_guard::is_forbidden_text_char`, `LoopStep::plain_repeat`.
- Produces (`handicap_engine::request_mix`):
  - 설정(모두 `Serialize + Deserialize + Clone + Debug + PartialEq`, `deny_unknown_fields`, 선택 칸은 없으면 키 생략):
    `RequestMix { entry: Entry, rows: Vec<Row>, points: Vec<Point>, repeat: u32, length_seconds: Option<u32> }` · `Entry::{Rate, Share}`(`"rate"`/`"share"`) · `Row { steps: Option<Vec<StepRef>>, flow: Option<String>, start: Option<bool> }` · `StepRef { id: String, url: String }` · `Point { name: String, at_seconds: u32, total_rps: Option<f64>, values: Vec<f64> }`.
  - `plan(scenario: &Scenario, mix: &RequestMix) -> Result<MixPlan, String>` — `Err`는 Global Constraints의 글.
  - `MixPlan { flows: Vec<Option<String>>, rows: Vec<PlanRow>, points: Vec<PointPlan>, segments: Vec<FlowSegment>, length_seconds: u32, repeat: u32, peak_starts: f64, total_seconds: u64, first_arrival_seconds: u64 }`(`mix` 없는 시나리오는 `flows == [None]`) + `peak_starts_ceil(&self) -> u32`, `expected_requests(&self) -> Vec<f64>`(줄마다 「나갈 수」의 넓이 × 반복).
  - `PlanRow::{Steps(Vec<PlanStep>), Flow(usize), Start}`, `PlanStep { id, name }` · `PointPlan { name, at_seconds, targets, actual, starts: Vec<f64>, problem: Option<Problem> }` · `Problem { reasons: Vec<Reason>, fixed: Fixed }` · `Reason::Pair { row, needs, per: [u32; 2], short: f64 }` · `Reason::Tied { short: Vec<usize>, more: Vec<usize> }`(차이가 큰 순서, 자르지 않음) · `Fixed { values: Vec<f64>, total_rps: Option<f64> }`.
  - `FlowSegment { duration_seconds: u32, start: Vec<f64>, end: Vec<f64> }`, `segments_of(points: &[(u32, &[f64])], length_seconds: u32) -> Vec<FlowSegment>`, `arrivals_until(segments: &[FlowSegment], repeat: u32, seconds: f64) -> f64`(반복 경계를 넘는 넓이).
  - `step_counts(scenario: &Scenario) -> StepCounts { flows: Vec<FlowCounts>, steps: Vec<StepCount>, needs_start_row: bool }` · `FlowCounts { name: Option<String>, needs_flow_row: bool }` · `StepCount { id, name, counts: Counts }` · `Counts::{PerFlow(Vec<u32>), Conditional, Never}`.

**계산(그대로 구현 — 스크래치에서 무작위 200,000개로 확인: 위반 0, 만들 수 있는 목표의 오차 최대 6.04e-15, c배 5.88e-12):**

1. 목표를 그 시점의 합으로 나눠 풀고 끝에 곱한다. 합이 0이면 모두 0.
2. 준비(시나리오마다 1번): 횟수표 A(줄 × 흐름)의 열 공간 직교 기저 Q를 열 피벗 수정 그람–슈미트로 만든다(직교화 두 번, `남은 노름 ≤ 1e-11 × 가장 큰 열 노름`이면 멈춤). `R = QᵀA`(계수 × 흐름)로 줄여 풀고, R의 행 공간을 단위 벡터로 채워 null 공간 기저 N(흐름 × d)을 얻는다.
3. NNLS(Lawson–Hanson): 들어올 열은 `aⱼᵀr / |aⱼ|`가 가장 큰 것(문턱 `1e-11 × |r|`, 같으면 앞), `|r| ≤ 1e-14 × |b|`면 멈춤. 활성 열의 최소 제곱은 Householder(열 부족 판정 1e-11). 넣은 뒤 잔차가 엄격히 줄지 않거나 새 열의 해가 0 이하면 되돌리고 그 열을 막는다(진전이 있으면 풀어 줌). 걸음 상한 `10 × 흐름 수 + 10`.
4. 답이 여럿이면(d > 0) 제곱합이 가장 작은 것: `x = p + N t`(p ⟂ N)에서 `|t|²`를 `x ≥ 0` 아래 줄이는 primal active-set. 작업 집합은 `x_i = 0`인 것 가운데 독립인 것(독립 1e-10, 행 노름 1e-11). 걸음마다 `N_W t = −p_W`의 최소 노름 해와 승수 λ를 QR로 구해, 가는 길에 막는 제약(비율이 가장 작은 것)이 있으면 넣고 없으면 `λ × 행 노름 < −1e-13 × |t|`인 가장 작은 것을 뺀다. 상한 `20 × 흐름 수 + 20`. **LDP로 바꾸거나 「활성 열의 최소 노름」으로 대신하지 않는다** — 앞의 것은 KKT 오차 0.0166–0.041, 뒤의 것은 `[10,10]`·흐름 `[1,0],[0,1],[1,1]`에서 `[0,0,10]`을 준다.
5. 표의 열이 똑같은 흐름끼리 평균으로 맞춘다.
6. **이유**: `actual = A x`. 「만들 수 없음」 = 어느 줄이 `|차이| > 1e-6 × 전체`이고 (`≥ 0.05` 또는 `> 0.01 × 목표`). 짝 = p를 보내는 흐름마다 `A[q][f] / A[p][f]`가 가장 작은 흐름의 두 횟수를 최대공약수로 줄인 `[p, q]`(q가 0인 흐름이 있으면 짝 아님), `short = 목표 p × q/p − 목표 q > 1e-6 × 전체`인 것을 큰 순서로 셋까지(같으면 앞 줄). 짝이 없으면 `Tied`(차이의 부호로, 1e-6 × 전체 이하는 뺌).
7. **고치기**: 처음 모자란 양이 큰 줄부터(같으면 앞) 지금 모자란 양 s에 대해 그 줄의 흐름들을 `s × A[r][f] ÷ Σ A[r][·]²`만큼 올린다. 그다음 흐름 차례로, 모든 줄이 적은 값 이상으로 남는 데까지 줄인다(0 아래로는 안 감). 줄의 값 = `max(적은 값, A x)`. `share`의 `total_rps`는 고친 요청 줄의 합.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `request_mix_plan.rs`. 도우미 `flows(&[&[&str]]) -> Scenario`(흐름마다 http 스텝), `rate(&Scenario, points) -> RequestMix`(셀 수 있는 스텝마다 한 줄). 값 비교는 상대 1e-9.

  - `counts_table`: 앞 1 · 뒤 1 · 흐름 안 `repeat: 3` loop · 동시 스텝 두 분기 · `if` 안 · `while` loop 안 · `repeat: 0` 안 → `PerFlow([1,1])`·`PerFlow([3,0])`·`Conditional`·`Never`. `repeat: 0` 안의 `if`는 `Never`, `if` 안의 `repeat: 0`도 `Never`. 셀 수 있는 요청이 앞 스텝에만 있는 흐름의 `needs_flow_row`는 참.
  - `known_points`(표). 표 A = 목록·배당률·구매·구매 내역, 흐름 넷 = 요청 하나씩(「홀로」) 또는 구매 흐름이 배당률 → 구매(「순서」):

    | 흐름 | 목표 | 흐름별 시작 | 나갈 수 | 고친 값 |
    |---|---|---|---|---|
    | 홀로 | `[40,120,300,80]` | `[40,120,300,80]` | 목표와 같음 | 없음 |
    | 홀로 셋, `share` 전체 100 비율 70/20/10 | — | `[70,20,10]` | `[70,20,10]` | 없음 |
    | 순서 | `[40,40,5,5]` | `[40,35,5,5]` | 목표와 같음 | 없음 |
    | 순서 | `[40,60,20,10]` | `[40,40,20,10]` | 목표와 같음 | 없음 |
    | 순서 | `[40,100,150,40]` | `[40,0,125,40]` | `[40,125,125,40]` | `[40,150,150,40]` |
    | 순서 | `[40,120,300,80]` | `[40,0,210,80]` | `[40,210,210,80]` | `[40,300,300,80]` |
    | 순서 | `[40,30,0,60]` | `[40,30,0,60]` | 목표와 같음 | 없음 |
    | 앞 스텝 + 흐름 둘 | `[100,60,60]` | `[160/3,160/3]` | `[320/3,160/3,160/3]` | `[120,60,60]` |
    | 앞 스텝 + 흐름 둘 | `[100,30,30]` | `[130/3,130/3]` | `[260/3,130/3,130/3]` | `[100,50,50]` |
    | 흐름 하나, 횟수 2·4·1 | `[10,8,5]` | `[57/21]` | — | `[10,20,5]` |

  - `race_points_flag_exactly_two`: 순서 흐름, 시점 다섯(`at` 0·300·540·600·660, 표의 순서 값) → `problem`이 있는 시점은 3·4번째뿐, 이유는 `Pair { row: 구매, needs: 배당률, per: [1,1], short: 50 }`과 `short: 180`.
  - `tied_reasons`: `[100,60,60]` → `Tied { short: [1,2], more: [0] }`, `[100,30,30]` → `Tied { short: [0], more: [1,2] }`.
  - `flow_and_start_rows`: 요청이 `while` 안에만 있는 흐름의 `flow` 줄 0.3 → 그 흐름 시작 0.3. `mix` 없고 셀 수 있는 요청이 없는 시나리오의 `start` 줄 20 → `starts == [20]`.
  - `ties_are_shared`: 똑같은 흐름 셋 · 목표 90 → 비트까지 같은 30 셋. 흐름 `[1,0],[0,1],[1,1]`에 `[10,10]` → `[10/3,10/3,20/3]`, `[30,3]` → `[27,0,3]`.
  - `small_decimal_mismatch_is_not_a_problem`: 순서 흐름에 `[33.3, 33.33]`(배당률, 구매) → `problem` 없음, `actual`은 `[33.315, 33.315]`.
  - `share_fix_keeps_every_count`: 순서 흐름, `share` 전체 540 · 비율 `[40,120,300,80]` → `fixed.total_rps == Some(720.0)`, 고친 값을 `share`로 다시 넣으면 `problem` 없음.
  - `solver_properties`(시드 고정 `StdRng`, 5,000개; 줄 1–12 · 흐름 1–10 · 횟수 0–3 또는 0–1000 · 같은 열 섞음): 성질 다섯(만들 수 있는 목표 1e-9배 · 같은 열 같은 비트 · 두 번 풀어 같은 비트 · 7.3배 했을 때 차이가 가장 큰 `x`의 1e-9배 이하 · 유한하고 0 이상) + KKT(합을 1로 맞춘 뒤 열마다 `w = aᵀr ÷ |a|`: 모두 `w ≤ 1e-9`이고, `x_f > 1e-9 × 가장 큰 x`인 열은 `|w| ≤ 1e-9` — 답에는 끝자리 크기의 양수가 남으므로 `x_f > 0`으로 재지 않는다) + 고친 값은 어느 줄도 줄지 않고 다시 넣으면 `problem` 없음. 같은 함수를 200,000개로 부르는 `#[ignore]` 판.
  - `rejects`(표 테스트): Global Constraints 표에서 `plan`이 내는 글을 모두 한 줄씩 `assert_eq!`. 경계 안쪽(줄 200 · 시점 100 · 반복 1,000 · 정확히 2,678,400초 · `url` 2,000자 · 값 1,000,000)은 통과.
  - `plan_shape`: 첫 시점 `at_seconds: 30` → 구간 `[30초 평평, …]`; 시점 하나 `length_seconds: 60` → 구간 하나; 경마 다섯 시점·반복 2 → `total_seconds 1320`, `peak_starts 540`(홀로), `peak_starts_ceil() 540`, `expected_requests() == [52800, 90600, 93300, 32100]`, `arrivals_until(.., 660.0) == 134400`, `arrivals_until(.., 9999.0) == 268800`.
  - `config_round_trip`: spec R2의 JSON 예시를 읽고, 쓰고, 다시 읽으면 같은 `RequestMix`이고 없던 선택 키가 생기지 않는다(`Value`끼리 견주지 않는다 — `40`은 `40.0`으로 쓰이고 `serde_json`은 둘을 다르다고 본다. 컨트롤러 테스트도 같다). 모르는 키는 `Err`.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-engine --test request_mix_plan` → 컴파일 오류(모듈 없음).
- [ ] **Step 3: 구현한다** — `mod.rs` 타입·상수, `counts.rs` 횟수표(중첩 배수는 `u64`로 곱하고 `u32::MAX`에서 자름), `solve.rs` 위 2–5, `explain.rs` 6·7, `plan.rs` 검사와 조립. 스텝 찾기는 `HashMap`(줄 × 스텝 이차 금지). 첫 도착은 Task 2의 스케줄러 없이 합 구간에서 `Λ(t) = ½`을 풀어 올린다.
- [ ] **Step 4: GREEN과 되돌려 확인** — 같은 명령 통과 + `cargo test -p handicap-engine --release --test request_mix_plan -- --ignored`. 되돌려 확인 셋: 4단계를 건너뛰면 `ties_are_shared` 실패 · 7의 `max(적은 값, …)`과 「줄인다」를 빼면 `known_points`의 고친 값 실패 · 판정에서 0.05와 1% 조건을 빼면 `small_decimal_mismatch_is_not_a_problem` 실패.
- [ ] **Step 5: 시간을 잰다** — `#[ignore] plan_cost`: 흐름 50 × 줄 200 × 시점 100(모두 만들 수 없는 목표), release에서 세 모양(빽빽함 · 계수 부족 · 횟수 1–1000)의 최댓값을 찍는다(스크래치 0.062초). **1초를 넘으면 멈추고 보고한다.** 시간 단언은 넣지 않는다.
- [ ] **Step 6: 커밋** — `feat(engine): 요청별 목표에서 흐름별 시작 횟수를 계산 (request-mix A2)`.

---

### Task 2: 도착 순서와 부하기 차례 (엔진 순수 함수)

**Files:**
- Create: `crates/engine/src/request_mix/schedule.rs`, `crates/engine/tests/request_mix_schedule.rs`
- Modify: `crates/engine/src/runner.rs`(`ArrivalSchedule::time_at`의 식을 함수로), `crates/engine/src/request_mix/mod.rs`

**Interfaces:**
- Consumes: `FlowSegment`.
- Produces:
  - `pub(crate) fn ramp_tau(r0: f64, slope: f64, delta: f64, dur: f64) -> f64` — `δ ≤ 0`이면 0(이 갈래가 없으면 0에서 오르는 구간의 `0/0`이 `NaN.min(dur) = dur`이 되어 도착이 구간 끝으로 밀린다), 아니면 지금 `time_at`의 식 그대로(`2δ / (r0 + √max(r0² + 2·slope·δ, 0))`, `dur`로 자름). `ArrivalSchedule`과 `FlowSchedule`이 함께 쓴다.
  - `FlowSchedule::new(segments: &[FlowSegment], repeat: u32)`, `next(&mut self) -> Option<(f64, usize)>`(시작부터 초, 흐름 번호).
  - `OwnArrivals::new(segments: &[FlowSegment], repeat: u32, weights: &[u32], index: usize)`, `next(&mut self) -> Option<(f64, usize)>` — 자기 차례만.
  - `check_wire(segments: &[FlowSegment], repeat: u32, weights: &[u32], index: usize, flows: usize) -> bool` — 구간 1–100개, 길이 ≥ 1초, 흐름 수 일치, 값이 유한하고 0 이상, 반복 1–1,000, 전체 길이 상한, `index < weights.len()`, 몫 합(`u64`로 셈) 1–10,000(`MAX_TOTAL_SLOTS` — `max_in_flight` 상한과 같은 수. 아래 `i64` 최댓값이 이 상한에 기댄다).

**식:**
- 도착 k의 자리 `m = k + ½`. 지금 반복 `cyc`에서 `local = max(m − cyc × 한 번 넓이, 0)`. 구간 커서는 앞으로만 가고, 넓이가 0보다 크고 `local ≤ 앞 누적 + 넓이`인 첫 구간에서 `tau = ramp_tau(…)`. 구간이 다하면 `cyc += 1`, 커서 0. `cyc == repeat`이면 `None`.
- 흐름 = `cyc × 흐름의 한 번 합 + 구간 앞 누적 + (s + ½ × 기울기 × tau) × tau − 준 수`가 가장 큰 것(같으면 앞).
- 부하기 = `w_i × (m_f + k + 2) − W × (g_f,i + g_i)`가 가장 큰 것(같으면 앞), 모두 `i64`(최댓값 10,000 × 5.4e12 = 5.4e16).
- 몫이 0인 부하기의 `next`는 순서를 훑지 않고 바로 `None`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `race_twice_is_exact`: 구간 300·240·60·60초, 목표 `[40,40,5,5] → [40,60,20,10] → [40,100,150,40] → [40,120,300,80] → [40,30,0,60]`, 반복 2 → 건수 268,800, 흐름별 `[52800, 90600, 93300, 32100]`, 시각이 줄지 않고 마지막 < 1320. 흐름마다 넘침(준 수 − 누적 목표)은 늘 1 미만.
  - `workers_union_equals_one`: 부하기 1·2·3·10대(몫 `[1]`·`[1,1]`·`[3,3,4]`·10대 `[7,1,9,3,5,2,8,4,6,10]`)의 `OwnArrivals`를 시각 순서로 합치면 `FlowSchedule`과 (비트까지) 같은 목록이고, 3:3:4의 건수는 80,640·80,640·107,520.
  - `no_drops_in_the_five_cases`: 60초 · 응답 100ms 고정 · 부하기마다 슬롯 `w_i`개를 흉내 낸다(시각은 µs 정수, 끝난 시각 ≤ 지금이면 빈 슬롯). 경우: 흐름 50개 10/초 `[25,25,25]` · 20개 15/초 `[15,15,15]` · 10개 `[8,19,18,5,12,20,16,21,19,3]`/초 `[8,7,7]` · 50개 10/초 `[24,24,32]` · 12개 10/초 `[14,10,2]` → 시작 30,000·18,000·8,460·30,000·7,200, 버림 모두 0.
  - `shares_stay_close`: 위 넷째 경우에서 전체 몫 오차 < 2, 흐름 × 부하기 몫 오차 < 3.
  - `long_repeat_is_exact`: 흐름 50 · 구간 100개(1초씩, 흐름마다 초당 0–0.16) · 반복 1,000을 끝까지 → 건수가 `넓이 × 1,000`의 반올림과 같고 흐름마다 목표 합과 4번 이내.
  - `zero_weight_owner_returns_none_at_once`: 전체 도착 1e12개짜리 순서(초당 1,000,000 · 1,000,000초)에서 몫 `[1, 0]`의 둘째 → 첫 `next()`가 `None`.
  - `check_wire_rejects`(표): NaN·무한·음수·흐름 수 다름·길이 0·반복 0·몫 합 0·몫 합 10,001·몫 `[u32::MAX, u32::MAX]`·`index` 밖.
  - `schedule.rs` 인라인 tests(비공개 함수·칸을 보므로): `ramp_tau_at_zero`(`ramp_tau(0.0, 5.0, 0.0, 10.0) == 0.0`, `ramp_tau(0.0, 0.0, 0.0, 10.0) == 0.0`) · `repeat_does_not_grow_the_schedule`(반복 1과 1,000에서 `FlowSchedule`의 벡터 길이가 같음).
  - `runner.rs` tests `stages_times_are_bit_identical`: 지금의 `ArrivalSchedule` 본문을 `#[cfg(test)] mod reference`로 옮겨 적고, 시드 고정 무작위 곡선 300개(구간 1–8, 목표 0–2,000, 길이 0–30)의 앞 2,000개 시각을 `to_bits()`로 견준다.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-engine --test request_mix_schedule` 와 `cargo nextest run -p handicap-engine --lib`(인라인 테스트). Step 4도 둘 다.
- [ ] **Step 3: 구현한다.** `ArrivalSchedule`은 식만 `ramp_tau`로 옮기고 나머지는 그대로 둔다.
- [ ] **Step 4: GREEN과 되돌려 확인** — 부하기 식을 `w_i × (m_f + 1) − W × g_f,i`로 바꾸면 `no_drops_in_the_five_cases`가 실패(스크래치 버림 15,000·4,500·252·13,680·922) · `k mod n`으로 바꾸면 `shares_stay_close`가 실패(전체 2,000.6, 흐름별 40.6) · `ramp_tau`에서 `max(…, 0)`을 빼면 `stages_times_are_bit_identical` 또는 경마 테스트가 실패하는지 보고, 실패하지 않으면 그 사실을 보고서에 적는다.
- [ ] **Step 5: 시간을 잰다** — `#[ignore] order_cost`(release): 흐름 50 · 구간 100에서 부하기 1·3·64·256대의 도착당 ns를 찍는다(스크래치 58·61·147·386). **64대가 500ns를 넘으면 멈추고 보고한다.**
- [ ] **Step 6: 커밋** — `feat(engine): 흐름별 도착 순서와 부하기 차례 (request-mix A2)`.

---

### Task 3: 와이어와 부하기 실행

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`, `crates/proto/src/lib.rs`(59), `crates/engine/src/runner.rs`(2258–2640), `crates/worker/src/lib.rs`(327·384·805·835), `pb::Profile {` 리터럴
- Test: `crates/proto/tests/request_mix_wire_test.rs`, `crates/proto/src/lib.rs` tests, 새 `crates/engine/tests/request_mix_run.rs`, `crates/worker/src/lib.rs` tests

**Interfaces:**
- Consumes: `OwnArrivals`, `check_wire`, `FlowSegment`, `mix::main_mix`.
- Produces:

  ```proto
  message RequestMix {
    repeated FlowSegment segments = 1;   // 한 번의 구간
    uint32 repeat = 2;
    repeated uint32 owner_weights = 3;   // 부하기별 슬롯 수 — 배정 때 채운다
    uint32 owner_index = 4;
  }
  message FlowSegment {
    uint32 duration_seconds = 1;
    repeated double start = 2;           // 시나리오의 흐름 순서
    repeated double end = 3;
  }
  // Profile
  optional RequestMix request_mix = 17;
  ```
  - `runner::run_scenario_request_mix(scenario, plan, arrivals: OwnArrivals, out, cancel)` — 뒤 두 인자와 반환은 `run_scenario_open_loop`와 같다.
  - `run_duration_secs`: `request_mix`가 있으면 `구간 길이 합 × repeat`(`u64`)이 가장 먼저.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - 와이어: `profile_request_mix_is_field_17` — 손으로 짠 바이트(태그 `0x8A 0x01`)로 읽고 쓴다. 칸이 없으면 `None`이고 인코딩 바이트가 지금과 같다.
  - `run_duration_covers_request_mix`: 구간 27·21·6·6, 반복 3 → 180. `stages`가 함께 있어도 180.
  - `request_mix_run.rs`(wiremock, 실제 시계):
    - 건수를 정확히 견주는 테스트의 계획은 모두 끝에 **값 0인 구간 1초**를 붙인다. 루프 머리는 끝 시각이 지나면 남은 도착을 보내지 않으므로(`runner.rs` 2484) 마지막 도착이 끝에 붙어 있으면 늦게 깨어난 날 한 건이 빠진다.
    - `flow_starts_match_the_plan`: 흐름 셋(요청 하나씩) 초당 30·10·5, 2초 + 0인 1초, 슬롯 50 → 서버가 센 수가 정확히 60·20·10, `branch_stats`의 `flow_0..2` 합도 같고 `dropped` 0.
    - `scenario_without_mix_uses_one_flow`: `mix` 없는 시나리오, 초당 20, 2초 + 0인 1초 → 40건, `branch_stats` 비어 있음.
    - `dropped_arrivals_use_up_the_flow_share`: 슬롯 1, 응답 430ms(빈 슬롯이 생기는 때가 50ms 도착 격자와 겹치지 않게), 흐름 둘 초당 10씩 1초 + 0인 1초 → 시작 + 버림 = 20이고 시작은 1 이상 3 이하(버린 몫을 나중에 몰아 보내지 않는다).
    - `zero_weight_worker_waits_for_the_deadline_and_obeys_cancel`: 몫 0 → 요청 0으로 정상 끝남. 60초짜리에서 100ms 뒤 취소하면 1초 안에 `Aborted`.
    - `setup_runs_once_per_slot`: 준비 스텝이 든 시나리오, 슬롯 5 → 준비 요청 ≤ 5이고 본 요청 수는 계획대로.
  - 워커: `request_mix_shape_mismatch_fails_before_load` — 흐름 수가 다른 와이어 → `Phase::Failed` + 부하기 실패 글, 대상 서버 요청 0. 구간 값 NaN도 같다. `proto_is_open_loop`가 `request_mix`만 있는 profile에 참.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-proto -p handicap-worker` 와 `cargo nextest run -p handicap-engine --test request_mix_run`.
- [ ] **Step 3: 구현한다**
  - `run_scenario_open_loop`의 몸통을 내부 함수로 옮기고 도착 원천 `enum Arrivals { Fixed(Duration), Curve(ArrivalSchedule), Flows(OwnArrivals) }`를 받게 한다. 지금 함수는 plan에서 앞의 둘 가운데 하나를 골라 부르는 얇은 껍데기다. 바뀌는 곳은 다음 `next`를 정하는 두 자리(시작·루프 끝)와 `picked`뿐이다: `Flows`는 도착마다 흐름 번호를 함께 내고, `picked = mix_at.map(|(at, _)| (at, flow))`. `None`이면 `next = deadline`.
  - 버림도 자기 차례 하나를 쓴다(버림 가지는 `next`만 앞으로 간다 — 지금 곡선과 같다).
  - 워커는 `request_mix`가 있으면 `check_wire`(흐름 수 = `mix::main_mix`의 흐름 수, `mix` 없으면 1)를 준비·데이터셋을 받기 전에 확인하고, 어긋나면 기존 `finish_before_load`로 실패를 알린다. 실행 갈래는 VU 곡선 → `request_mix` → 도착률 → 닫힌 방식.
- [ ] **Step 4: GREEN과 되돌려 확인** — 위 명령 + `cargo nextest run -p handicap-engine --test open_loop --test open_loop_seconds --test open_loop_memory --test mix_run`. 되돌려 확인: `picked`를 `arrival_flow(…)`로 되돌리면 `flow_starts_match_the_plan` 실패 · 모양 검사를 빼면 `request_mix_shape_mismatch_fails_before_load` 실패.
- [ ] **Step 5: 커밋** — `feat(engine): 부하기가 흐름별 순서대로 시작 (request-mix A2)`.

---

### Task 4: 저장 칸과 검사 네 자리

**Files:**
- Create: `crates/controller/src/request_mix.rs`, `crates/controller/tests/request_mix_api_test.rs`
- Modify: `store/runs.rs`(`Profile` 칸·`is_open_loop` 236·`pool_worker_cap` 273·`insert_with_failure_fields` 363·`get`), `store/mod.rs`(155 옆), `api/runs.rs`(324–540·967·1826), `api/presets.rs`(84·152), `api/schedules.rs`(185), `schedule/runner.rs`(149–214), `Profile {`·`RunRow {` 리터럴
- Test: 새 테스트 파일, `store/mod.rs`·`store/runs.rs` tests, `schedule/runner.rs` tests

**Interfaces:**
- Consumes: `handicap_engine::request_mix::{RequestMix, plan, MixPlan, …}`.
- Produces:
  - `Profile.request_mix: Option<RequestMix>`(`serde(default, skip_serializing_if = "Option::is_none")`), `is_open_loop()`에 `|| request_mix.is_some()`.
  - `pool_worker_cap(&self, mix: Option<&MixPlan>) -> u32` — `mix`가 있으면 `min(max_in_flight, peak_starts_ceil())`, 최소 1.
  - `request_mix::validate(profile: &Profile, yaml: &str) -> Result<Option<Arc<MixPlan>>, ApiError>`(async — 칸이 없으면 바로 `None`, 있으면 `spawn_blocking`에서 `from_yaml` + `plan`, 오류는 `BadRequest`).
  - `api::runs::ValidatedRun { metas: Vec<DatasetMeta>, mix: Option<Arc<MixPlan>> }` — `spawn_run`의 `validated_metas` 자리를 대신한다.
  - `request_mix::snapshot_json(&MixPlan) -> String`, `Snapshot::parse(&str) -> Option<Snapshot>`. 모양: `{"flows":[이름|null], "rows":[{"steps":[{"id","name"}]}|{"flow":번호}|{"start":true}], "points":[{"name","at_seconds","targets","actual","starts"}], "length_seconds", "repeat"}`.
  - `runs::insert_run(db, NewRun { scenario_id, scenario_yaml, profile, env, label, failure_fields_snapshot, request_mix_snapshot })` — `insert_with_failure_fields`를 대신한다(호출 자리 모두). `RunRow.request_mix_snapshot: Option<String>`는 `get`에서만 채우고 `list_by_scenario`는 읽지 않는다(`None`).

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `store/mod.rs`: 0038이 없는 옛 DB를 열면 칸이 생기고 옛 행은 NULL, 두 번 열어도 됨(0037 테스트 1184와 같은 꼴).
  - `store/runs.rs`: `request_mix` 없는 `Profile`의 JSON에 키가 없다 · `pool_worker_cap` 표(최고 540.0000000001 · 슬롯 1,000 → 540, 최고 0.3 · 슬롯 10 → 1, 슬롯 3 · 최고 540 → 3) · `get`은 스냅샷을 돌려주고 `list_by_scenario`는 `None`.
  - `request_mix_api_test.rs`(`NoopDispatcher`):
    - `conflicting_fields_are_400`(표): 함께 못 쓰는 칸 아홉. `stair`·`steady`는 400인 것만, 나머지는 글까지.
    - `worker_count_only_needs_slots`(프리셋 저장으로): 최고 초당 0.3 · `worker_count 3` · `max_in_flight 3` → 저장됨. `max_in_flight 2` → #3 글.
    - `mismatch_is_400_everywhere`: 줄에서 스텝 하나를 뺀 설정으로 run 생성·프리셋 만들기·프리셋 고치기·예약 만들기·예약 고치기 → 모두 400 + `스텝 「구매하기」의 목표가 없습니다`(예약은 켜진 것).
    - `preset_and_schedule_keep_request_mix`: 저장하고 다시 읽은 `profile.request_mix`가 보낸 것과 같다(`RequestMix`로 읽어 비교).
    - `mismatched_schedule_can_be_turned_off`: 저장한 뒤 시나리오에서 스텝 하나를 빼고, 같은 본문에 `enabled: false` → 200, 다시 `enabled: true` → 400.
  - `schedule/runner.rs` tests `schedule_fire_records_request_mix_mismatch`: 저장 뒤 시나리오에서 그 스텝을 `if` 안으로 옮기고 실행 → run이 생기지 않고 사건이 `error`, 글이 `검증 실패: `로 시작하고 `조건에 따라 달라`를 담는다.

- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller --test request_mix_api_test`.
- [ ] **Step 3: 구현한다**
  - `validate_run_config_with`: `is_vu_curve` 분기보다 앞에 `request_mix` 갈래(함께 쓴 칸 → `max_in_flight` → #3). 뒤의 공통 검사(제한 시간·바인딩·판정)는 그대로 지난다.
  - 네 자리(다섯 핸들러 길)는 `validate_step_criteria_targets` 바로 뒤에서 `request_mix::validate`. 예약 실행은 기존 `검증 실패: {e}` 길. 프리셋·예약 저장은 결과를 버린다. **예약 저장은 `enabled`일 때만 부른다**: 켜기/끄기 단추는 예약 전체를 PUT하므로(`SchedulesPage.tsx` `toggleEnabled`) 늘 검사하면 시나리오와 어긋난 예약을 끌 수도 없다. 부하 칸 검사(`validate_run_config_with`)는 꺼진 예약에도 그대로 한다.
  - `spawn_run`은 `profile.request_mix.is_some() != validated.mix.is_some()`이면 `Internal`. **이 task의 끝에서는 `mix`가 있으면 `BadRequest("요청별 목표는 아직 실행할 수 없습니다")`로 멈추고 Task 5가 지운다** — 부하 계획 없이 `max_in_flight`만 나가는 중간 커밋을 만들지 않기 위해서다. run 생성의 201은 Task 5가 확인한다.
- [ ] **Step 4: GREEN과 되돌려 확인** — `cargo nextest run -p handicap-controller`. 되돌려 확인: 예약 실행의 `validate` 호출을 빼면 `schedule_fire_records_request_mix_mismatch` 실패.
- [ ] **Step 5: 커밋** — `feat(controller): run 설정 request_mix 저장과 검사 (request-mix A2)`.

---

### Task 5: run 만들기 배선

**Files:**
- Modify: `api/runs.rs`(720–760·784–818·982·1439·1569–1600·1660·1682·1281), `grpc/profile.rs`(15), `grpc/coordinator.rs`(1901–1960·2332–2380·2647·2734), `jennifer/collector.rs`(45), `report.rs`(1759–1780), `docs/adr/0073-request-mix-flows.md`
- Test: 위 파일들의 tests, `request_mix_api_test.rs`, 새 `crates/controller/tests/request_mix_e2e.rs`

**Interfaces:**
- Consumes: `ValidatedRun.mix`, `MixPlan`, pb `RequestMix`.
- Produces: `to_proto_profile(p: &Profile, mix: Option<&MixPlan>)`, `startup_grace_eff(p, floor, n, mix: Option<&MixPlan>)`, `lifetime_cap(run_seconds: u64, startup_grace_s, backstop_grace_s)`, `Launch.run_seconds: u64`, `old_worker_request_targets_message(ids)`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `grpc/profile.rs`: 전 필드 픽스처에 `request_mix`를 더해 구간 값·반복이 그대로 옮겨지고 `owner_weights`는 빈 채로 나간다.
  - `coordinator.rs` `owner_weights_are_filled_for_every_shard_count`: 부하기 1대 → `[슬롯 수]`, index 0. 풀 예약 `[6,24]` → 그 벡터. 미리 나눈 몫이 없는 3대·슬롯 10 → `[4,3,3]`(`shard_split`). `max_in_flight`는 부하기마다 자기 몫. **1대인 경우가 핵심**(`reduce_pool_profile`은 1대면 바로 돌아간다).
  - 옛 부하기: 풀 예약과 등록 두 자리에서 `mix` 없는 시나리오 + `request_mix` run이 새 글로 거절되고, `mix`만 있는 run은 A1 글 그대로. 표지가 있는 부하기는 통과.
  - `startup_grace_covers_a_late_first_arrival`: 첫 시점 600초·앞 값 0에서 오르는 계획 → 감시 = 하한 + `first_arrival_seconds`. `request_mix` 없는 profile의 감시 값은 지금 테스트 기대 그대로.
  - `pool_precheck_and_force_use_the_same_cap`: 유휴 부하기 4대, 최고 초당 2번, 슬롯 100 → 보통 예약도 `?force`도 2대.
  - Jennifer 상한: 구간 60초 × 반복 3 → `180 + 감시 둘`.
  - `report.rs`: 스냅샷이 든 run(최고 100/초, 60초, 버림 600)의 슬롯 진단이 `target_per_sec 100`, 예정 = `arrivals_until(구간, 반복, 걸린 초)`. 스냅샷이 깨졌으면 리포트는 나오고 진단의 세부 값만 없다.
  - `request_mix_api_test.rs` `run_create_accepts_and_stores`: 201, `GET /api/runs/{id}`의 `profile.request_mix`가 보낸 것과 같다(`RequestMix`로 읽어 비교). DB의 스냅샷 `points[].starts`가 `segments_of`로 만든 구간(= 부하기에 보낸 값)과 같다.
  - `request_mix_e2e.rs`(진짜 부하기, wiremock): ① 1대 · 흐름 셋, 시점 0·2·4초에 `[30,10,5]`·`[30,10,5]`·`[0,0,0]` → 서버 90·30·15(전체 135, 마지막 도착은 끝에서 211ms 앞) ② `worker_count 3` · 같은 계획 → 합이 같음 ③ `apply_scenario_think_time` 거짓 + 스텝 think 5초 → 제시간에 끝나고 건수가 같음.

- [ ] **Step 2: RED 확인** — `cargo build -p handicap-worker` 뒤 `cargo nextest run -p handicap-controller --features in-process request_mix owner_weights startup_grace lifetime_cap`.
- [ ] **Step 3: 구현한다**
  - `spawn_run`의 임시 거절을 지우고 `mix`를 `pool_worker_cap`(사전 검사·예약·감시용 `n`)·`build_launch`·`insert_run`(스냅샷)에 넘긴다. `?force` 갈래의 도착률 가지는 `pool_worker_cap(mix)`을 부른다(식이 같다: `min(슬롯, 최고)`).
  - `Launch.run_seconds = run_duration_secs(&assignment.profile)`을 한 번 구해 상한 감시와 `start_jennifer`(두 호출 자리)에 쓴다.
  - `assignment_for`: profile을 복사한 뒤 `reduce_pool_profile` **앞에서** `owner_weights`(예약한 몫, 없으면 `shard_split(rw.total_vus, shard_count, i).1` 목록)·`owner_index`를 채운다. `reduce_pool_profile`의 지역 식 `is_open_loop`에 `request_mix.is_some()`.
  - 거절 조건은 `has_mix || profile.request_mix.is_some()`이고, `request_mix`가 있으면 새 글. `PendingAssignment`에 칸을 더하지 않는다.
  - `start`·`first_arrival`: `mix`가 있으면 `leading_idle_secs`·`curve_first_arrival_secs` 대신 `first_arrival_seconds`.
  - `report.rs`: `insight_target`·예정 수에 스냅샷 갈래. 스냅샷 `points[].starts`의 합의 최댓값을 `peak_starts_ceil`과 같은 규칙으로 올린다(함수 하나를 함께 쓴다).
- [ ] **Step 4: 빠진 자리가 없는지 훑는다** — `grep -rnE "is_open_loop|target_rps|\.stages" crates/controller/src crates/worker/src crates/proto/src --include='*.rs'`의 production 자리마다 이 run에서 무엇이 되는지 보고서에 한 줄씩 적는다(`steady.rs`·`stair.rs`는 「함께 쓸 수 없음」).
- [ ] **Step 5: GREEN과 되돌려 확인** — `cargo nextest run -p handicap-controller --features in-process`. 되돌려 확인: `owner_weights` 채우기를 `reduce_pool_profile` 안으로 옮기면 1대 사례와 e2e ①이 실패 · `startup_grace_eff`에서 `mix`를 빼면 감시 테스트 실패.
- [ ] **Step 6: ADR-0073 갱신** — Status 줄에 A2, 결정 추가: 계산은 run을 만들 때 한 번·스냅샷에 남김 · 부하기 차례 식과 버린 두 식(목표를 나눠 주기, 순번대로) · 만들 수 없어도 막지 않음. `CLAUDE.md` 인덱스 한 줄은 그대로.
- [ ] **Step 7: 커밋** — `feat(controller): 요청별 목표 run을 만들고 부하기에 나눠 줌 (request-mix A2)`.

---

### Task 6: 미리보기 API

**Files:**
- Create: `crates/controller/src/api/request_mix.rs`
- Modify: `crates/controller/src/api/mod.rs`, `crates/controller/src/app.rs`(59 옆)
- Test: `crates/controller/tests/request_mix_api_test.rs`

**Interfaces:**
- Consumes: `step_counts`, `plan`, `MixPlan`.
- Produces: `POST /api/scenarios/{id}/request-mix/preview`, 본문 `{"request_mix"?: RequestMix}`(`deny_unknown_fields`). 답(선택 키는 없으면 생략):

  ```json
  {"flows": [{"name": "구매", "needs_flow_row": false}],
   "needs_start_row": false,
   "steps": [{"id": "01A", "name": "구매하기", "counts": [1]},
             {"id": "01B", "name": "재확인", "uncounted": "conditional"},
             {"id": "01C", "name": "안 씀", "uncounted": "never"}],
   "plan": {
     "points": [{"name": "마감", "at_seconds": 600, "targets": [120, 300], "actual": [210, 210], "starts": [210],
                 "problem": {"reasons": [{"kind": "pair", "row": 1, "needs": 0, "per": [1, 1], "short": 180}],
                             "fixed": {"values": [300, 300]}}}],
     "peak_starts": 210, "total_seconds": 660, "expected_requests": [90600, 93300]}}
  ```
  `mix` 없는 시나리오는 `"flows": [{"name": null, …}]`. 묶인 이유는 `{"kind": "tied", "short": [줄], "more": [줄]}`. `fixed.total_rps`는 `share`에만.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `preview_without_targets_lists_counts`: 본문 `{}` → 위 앞 세 키, `plan` 키 없음. `mix` 없는 시나리오도.
  - `preview_reports_points_reasons_and_fix`: 구매 흐름이 배당률 → 구매, 경마 다섯 시점 → 문제 있는 시점은 3·4번째뿐, 나갈 수 `[40,210,210,80]`, 고친 값 `[40,300,300,80]`, `short` 50·180.
  - `fixed_values_preview_clean`: 고친 값을 넣어 다시 부르면 `problem` 키가 하나도 없다(`rate`·`share` 둘 다).
  - `preview_and_run_reject_with_the_same_text`: 스텝 빠짐 · 줄 201개 · 비율 합 0 → 두 API의 400 본문이 같다. 없는 시나리오 404.
  - `preview_saves_and_sends_nothing`: 부른 뒤 run 목록이 비어 있고 대상 wiremock 요청 0.
  - 답을 `serde_json::from_slice`로 읽어 단언한다(bundle 구성에서는 없는 라우트가 200 HTML이다).
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller --test request_mix_api_test preview` → 404.
- [ ] **Step 3: 구현한다** — 시나리오를 DB에서 읽고, 파싱·계산·답 만들기를 `spawn_blocking` 하나에서. 부하 칸(`max_in_flight` 등)은 보지 않는다(본문에 없다). `AppState`에 칸을 더하지 않는다. 본문 상한은 기본 2 MB 그대로.
- [ ] **Step 4: GREEN** — 같은 명령. 되돌려 확인: `problem`을 늘 싣게 바꾸면 `fixed_values_preview_clean` 실패.
- [ ] **Step 5: 커밋** — `feat(controller): 요청별 목표 미리보기 API (request-mix A2)`.

---

### Task 7: 화면이 설정을 지우지 않고, 고칠 수 없는 곳에서는 막음

**Files:**
- Modify: `ui/src/api/{schemas.ts(327),runPrefill.ts}`, `ui/src/components/run/{loadModel.ts(295),RunDialog.tsx,ScheduleForm.tsx,RunVuCell.tsx,RunListControls.tsx}`, `ui/src/runs/{profileSummary,runFilterSort}.ts`, `ui/src/print/conditions.ts`, `ui/src/print/compare/fairness.ts`, `ui/src/components/report/ReportHeadline.tsx`, `ui/src/pages/RunDetailPage.tsx`(612), `ui/src/i18n/ko.ts`
- Test: 같은 폴더들의 `__tests__`

**Interfaces:**
- Consumes: Task 4의 JSON 모양.
- Produces: `RequestMixSchema`(필드마다 `.optional()` — 서버가 키를 생략한다), `ProfileSchema.request_mix`, `LoadMode.rateMode`에 `"mix"`, `requestMixPeak(mix): { kind: "rps" | "starts"; value: number }`(`loadModel.ts`), `formLoadMode(profile): { loadModel; rateMode: LoadModelState["rateMode"]; blocked: boolean }`.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `profile_keeps_request_mix`: spec R2의 예시(와 `share`·`start` 줄 예시)를 `normalizeProfile`에 넣으면 그대로 남는다. RunDetailPage의 「동일 설정 즉시 재실행」과 「프리셋으로 저장」이 보낸 본문에 `request_mix`가 글자 그대로 있다. 예약 목록의 켜기/끄기도 `request_mix`를 잃지 않는다.
  - `deriveLoadMode`: `request_mix`가 있으면 `{open, mix}`. `profileDurationSeconds`: 시점 0–600·반복 2 → 1200, 시점 하나 `length_seconds 60` → 60.
  - `requestMixPeak`: `rate` → 요청 줄 합의 최댓값(흐름 줄은 빼고), `share` → `total_rps`의 최댓값, 흐름 줄뿐이면 `starts`.
  - 표시: `profileSummary` = `요청별 · 최고 540 RPS · 22분`, 흐름 줄뿐이면 `요청별 · 최고 초당 20번 시작 · 22분`. run 상세의 설정 줄은 같은 글 + `duration`·`max_in_flight`(`-Infinity`나 `vus = 0`이 없다). VU 칸 `—`. 거르기에 `요청별`이 있고 그 run만 남긴다. 인쇄 조건의 부하 방식·크기도 같은 두 조각에서 만든다. 비교 공정성: `request_mix`가 다르면 「다름」, 같으면 「같음」. 리포트 머리 문장은 「VU」도 「곡선」도 말하지 않는 `{길이} 동안 요청별 목표로 {건수}회 요청 — …`.
  - `capacityConflict`: `request_mix` run의 용량 부족은 `max_in_flight`만 줄이고 `request_mix`는 그대로.
  - RunDialog `request_mix_blocks_run_and_save`: 「다시 실행」과 프리셋 불러오기 두 길 모두에서 막는 글이 `role="alert"`로 보이고, 실행·새 프리셋 저장·프리셋 덮어쓰기 단추가 꺼진다. 부하 방식을 바꿔도 풀리지 않는다.
  - RunDialog `loading_another_preset_lifts_the_block`: 고정 RPS 프리셋을 고르면 글이 사라지고, 실행한 본문에 `request_mix` 키가 없다.
  - ScheduleForm `request_mix_blocks_schedule_save`: 그런 예약을 열면 같은 글 + 저장 꺼짐(Enter 제출도 나가지 않음).

- [ ] **Step 2: RED 확인** — `cd ui && pnpm test runPrefill loadModel profileSummary runFilterSort RunDialog ScheduleForm RunDetailPage conditions fairness capacityConflict ReportHeadline`.
- [ ] **Step 3: 구현한다**
  - `RequestMixSchema`의 줄은 키 셋이 모두 선택인 객체 하나로 둔다(서버 모양과 같다). 값 범위는 보지 않는다 — 서버가 이미 검사한 값이고, 여기서 거절하면 run 목록 전체가 읽히지 않는다.
  - 폼 셋(RunDialog 처음·`loadPreset`·ScheduleForm 처음)은 `formLoadMode`를 쓴다. `mix`면 `blocked: true`이고 폼에는 `{open, fixed}`를 준다. 막힘은 상태 하나이고, 푸는 것은 다른 프리셋을 불러올 때뿐. `canSubmit`·`savePreset`·덮어쓰기·예약 `submit`이 모두 그것을 본다(단추의 `disabled`만이 아니라 함수 첫 줄도).
  - `deriveLoadMode`를 읽는 나머지는 `grep -rlE "deriveLoadMode|rateMode" ui/src`(테스트·`CLAUDE.md` 제외)의 19개 파일과, 그 함수를 거치지 않고 칸을 직접 읽는 `openLoopRates.ts`·`sizing.ts`·`ReportHeadline.tsx`다. 파일마다 `mix`에서 무엇이 보이는지 보고서에 한 줄씩 적는다. `rateMode === "curve" ? … : 고정` 꼴의 마지막 갈래는 `tsc`가 못 잡는다.
- [ ] **Step 4: GREEN과 되돌려 확인** — UI 게이트 전체(`pnpm lint && pnpm test && pnpm build`), 인쇄 글을 더했으므로 `just verify-print-test`. 되돌려 확인: `ProfileSchema`에서 칸을 빼면 `profile_keeps_request_mix` 실패 · `loadPreset`의 막힘 갱신을 빼면 두 RunDialog 테스트 가운데 하나가 실패.
- [ ] **Step 5: 커밋** — `feat(ui): 요청별 목표 설정을 지우지 않고 고칠 수 없는 화면에서 막음 (request-mix A2)`.

---

### Task 8: 라이브 확인과 성능

production diff 없음. `/live-verify`로 이 워크트리에서 빌드한 컨트롤러·부하기(`cargo build -p handicap-worker` 먼저), 요청마다 시각·경로를 기록하는 응답기, 격리 DB. 정본 `docs/dev/live-verify-backend.md`. 건수는 **응답기 기록**에서 센다.

- [ ] **L1 (US1)**: 요청 하나씩 흐름 넷(목록·배당률·구매·구매 내역). `rate`, 시점 0·27·48·54·60초, 목표 `[40,40,5,5] → [40,60,20,10] → [40,100,150,40] → [40,120,300,80] → [40,30,0,60]`, 반복 1, 슬롯 200. 통과: 전체 12,420건, 줄마다 2,400 · 4,140 · 4,372.5 · 1,507.5에서 2건 이내(끝에서 잘린 수가 있으면 그만큼 더 — 수를 적는다) · 목록은 초마다 40 ± 1 · 구매는 48–54초에 가장 가파름. 미리보기의 `expected_requests`가 같은 값.
- [ ] **L2 (US2)**: 시점 하나 `length_seconds 30`, `share` 전체 100, 비율 70/20/10. 통과: 첫 초와 마지막 초를 뺀 초마다 70·20·10에서 ±1.
- [ ] **L3 (US3)**: 구매 흐름 = 배당률(값 뽑기) → 구매(그 값 사용), 배당률만 도는 흐름 따로. 시점 하나 20초, 배당률 60·구매 100. 통과: 미리보기가 이유 `pair`(`short 40`)와 고친 값 `[100,100]`을 냄 · 그대로 실행하면 초당 나갈 수 80·80대로(±1) · 모든 구매가 앞선 배당률의 값을 씀 · 고친 값으로 실행하면 100·100.
- [ ] **L4 (US4)**: L1에 준비 로그인. `setup_share: once` → 로그인 1, 슬롯마다 → 로그인 수 = 쓴 슬롯 수이고 구매가 급증하는 동안 늘지 않음(기록 시각으로 확인).
- [ ] **L5 극단값**: 흐름 50 · 시점 20(간격 1초) · 반복 3(57초) · `worker_count 3` · 초당 0.3번 흐름 하나 포함(나머지는 초당 1–10으로 시점마다 다르게), 슬롯 600. 통과: 흐름마다 시작 수(`if_breakdown`)가 `FlowSchedule`을 같은 구간으로 끝까지 돌린 수를 넘지 않고, 모자란 것은 전체에서 부하기마다 1건 이하(끝 시각에 잘린 마지막 도착 — 수를 적는다) · 버림 0 · 준비 없음.
- [ ] **L6 풀**: 풀 모드 부하기 2대로 L2 → 줄마다 계산(3,000건 = 2,100·600·300)을 넘지 않고, 모자란 것은 전체에서 부하기마다 1건 이하(L5와 같은 이유, 수를 적는다). A2 부하기와 능력 표지가 없는 옛 부하기(v0.19.0 태그 빌드가 없으면 `reject` 테스트로 대신하고 그 사실을 적는다)를 섞으면 부하 전에 새 글로 실패.
- [ ] **L7 화면(Playwright)**: 요청별 run의 목록 표시 · 상세 · 「동일 설정 즉시 재실행」(두 번째 run의 `request_mix`가 같고 끝까지 돎) · 「다시 실행」·프리셋·예약 편집 세 진입 화면에서 막는 글과 꺼진 단추. 폭 1440·1024에서 글이 상자를 넘지 않음. 줄 200개짜리 프리셋도 목록과 창이 열린다.
- [ ] **성능**: `/perf-ab`로 안 쓰는 run(고정 RPS·곡선)을 master와 견준다. 판정 기준에서 느려졌으면 멈추고 보고한다. Task 1·2의 `#[ignore]` 측정값을 build-log에 옮긴다. 줄 200 · 흐름 50 · 시점 100 · 못 만드는 목표의 미리보기를 curl로 한 번 재고(release), run 하나를 만드는 데 걸린 시간도 적는다.
- [ ] **마무리 기록에 넘길 것**: 위 「plan이 정한 것」 → 새 §B · 새 §B에 한 줄: 빠진 스텝에 스텝별 합격 기준도 걸려 있으면 그 예약은 여전히 끌 수 없다(`gate`의 `validate_step_criteria_targets`가 꺼진 예약에도 돈다 — 모든 예약에 원래 있던 동작인데, 요청별 예약은 C 전까지 폼으로 고칠 수 없다) · 릴리즈 노트 줄(옛 앱은 `request_mix` 프리셋·예약을 읽으면 칸을 지운다 — 되돌려 쓰지 말 것) · A3로 넘길 것(조건 글자·도착률 카드·`flow_starts`).

최종 리뷰는 `handicap-reviewer`와 `security-reviewer`(요청 실행·새 API). 초점: `is_open_loop`가 넓어져 행동이 바뀐 다른 소비자가 없는가 · 와이어 값(구간·몫)을 부하기가 믿기 전에 모두 검사하는가 · 흐름·시점 이름이 로그나 맵 키로 나가지 않는가 · 미리보기 한 번의 CPU와 메모리가 상한 안인가.
