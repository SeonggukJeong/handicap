# 요청별로 양을 다르게 보내기 A3 — 결과 숫자 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 요청별 목표 run의 리포트 JSON에 줄별 목표·나갈·시작한·보낸 건수, 오류, 응답 시간, 초별 값, 구간별 표를 싣는다. 흐름 나누기가 든 모든 run에는 흐름별 시작 수를 싣는다. 새 화면은 없다(D).

**Architecture:** 새 계산은 순수 모듈 `request_mix/report.rs` 하나다. 입력은 run에 고정한 스냅샷(횟수표를 더한다), 리포트가 이미 읽은 창 행, 흐름별 시작 수, 부하기 시작 시각이고 DB는 읽지 않는다. `build_report`의 인자는 그대로 두고 `api/runs.rs`가 만든 리포트에 붙인다. 흐름별 시작 수는 같은 자리에서 분기 행을 갈라 만든다.

REVIEW-GATE: APPROVED

**Tech Stack:** Rust(engine·controller), TypeScript·React(Zod·Vitest). proto·migration·부하기 코드는 바뀌지 않는다.

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — A3 = **R10의 JSON** · R10의 「기존 진단」 · 조건 글자 · R1의 `flow_starts` · 「비용」의 리포트 두 줄. 화면 절·인쇄·CSV·XLSX의 목표 표(D)와 에디터(B)·실행 창(C)·모니터(E)는 범위 밖.

## 사용자 스토리 (US) — spec에서 그대로, A3이 맡는 부분

- **US5**: QA가 실행이 끝난 뒤 급증한 순간에 서버가 버텼는지 확인하려고 리포트를 열면 — 성공하면 요청별 목표와 실제 초당 횟수가 한 시간 그림에 겹쳐 보이고, 그 순간의 응답 시간과 오류도 본다.

A3에서는 「본다」가 `GET /api/runs/{id}/report`의 숫자다. 그림과 표는 D.

## Global Constraints

- **다시 계산하지 않는다**: 목표·나갈 횟수·횟수표는 `runs.request_mix_snapshot`에서만 읽는다. 리포트에서 `request_mix::plan`·`step_counts`를 부르지 않는다.
- **안 쓰는 run은 바이트까지 그대로**: `mix`도 `request_mix`도 없는 run의 리포트 JSON에는 새 키가 없고(`null`도 아님) DB 조회도 늘지 않는다.
- **분포는 합친다**: 백분위를 평균 내거나 더하지 않는다. 표본은 리포트의 `sample.selected`, 응답 시간 기준은 run의 것(`windows_with_hdr`가 이미 고른 행).
- **메모리**: 누적 분포는 줄 하나의 세 자리(초·구간·줄 전체)만 산다. 줄 수나 구간 수만큼 들고 있지 않는다.
- **사용자 글자**: 흐름·시점 이름은 목록 값으로만 싣는다. 맵 키·로그·오류 글에 쓰지 않는다.
- 「갈래」·「받은」을 문구에 쓰지 않는다. 변명 주석 금지(working-rules §7).
- **코드 편집은 Edit·Write 도구로 한다.** 셸 스크립트나 `sed`로 고치면 `tdd-guard`·`spec-review-guard`·자동 포맷이 돌지 않아, 테스트 없이 고친 것과 포맷이 어긋난 것을 아무도 알려 주지 않는다. `tdd-guard` 때문에 **테스트 편집이 먼저**다.
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1` · cargo 커밋은 단일 FOREGROUND 600000ms). UI 게이트 `pnpm lint && pnpm test && pnpm build`. 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.

## spec에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- **구간별 표를 위해 DB를 다시 읽지 않는다.** 리포트를 만들 때 창 행이 이미 모두 메모리에 있다(`api/runs.rs`의 `windows_with_hdr`). spec의 범위 조회 99,000번은 없어지고, 누적 분포는 줄 200개에서도 835,584바이트다(범위 조회 안은 55,705,600). 숫자는 같다. spec R10·「비용」을 이 plan과 함께 고쳤다.
- **차이를 싣지 않고 네 수를 싣는다**: `target`·`planned`·`started`·`sent`. 세 차이는 화면(D)이 뺀다. `target`·`planned`는 넓이라 소수다.
- `errors`는 **보낸 것 가운데** 오류다(`error_count` − 보내지 않음). 지금 리포트의 `error_count`는 보내지 않음도 오류로 센다.
- **흐름 줄·시작 줄의 `sent`는 시작한 수**다(그 줄의 목표가 시작 횟수). 오류와 응답 시간은 키가 없다. 시작 줄은 초별 값이 있고(`run_open_loop_seconds`), 흐름 줄은 run 전체 수뿐이라 초별 값과 구간별 `sent`가 없다.
- 시작 시각은 부하기 시작 시각 가운데 가장 이른 것이고, 하나도 없으면 첫 창의 초다. 창도 없으면 키가 없다.
- `request_mix` 블록은 리포트 화면이 읽는 길(`BasisBlock::Attach`)에만 붙인다. 내보내기와 run 끝 판정은 쓰지 않으므로 계산하지 않는다. D가 내보내기에 넓힌다.
- **도착률 카드 셋을 이 run에도 보인다**: 목표 = 시점별 시작 횟수 합의 최댓값(곡선처럼 「피크」), 달성 = 슬롯 부족 진단이 있을 때만(곡선 run과 같음).
- D 전까지 흐름별 시작 수는 화면에 보이지 않는다. 분기 표에 임시로 보이던 `flow_0` 줄은 서버가 빼므로 그 줄을 위한 화면 코드도 지운다.
- 미리 실행 줄에 스텝 이름을 보일지(§B149 (2))는 A3에 화면이 없으므로 목업이 있는 B로 넘긴다.
- **조건 글자는 A2에서 이미 끝났다.** 근거: `ui/src/print`·`ui/src/pages`·`ui/src/components/report`에서 부하 칸을 읽는 자리는 `deriveLoadMode`를 거치거나(`conditions.ts`·`fairness.ts`·`buildPrintDoc.ts`·`compare/headline.ts`·`RunDetailPage.tsx`) `request_mix`를 먼저 본다(`ReportHeadline.tsx`). 남은 하나가 `openLoopRates.ts`(Task 4). `crates/controller/src/export.rs`는 `profile`을 테스트 리터럴에서만 쓴다(`grep -n profile` → 2125 한 줄). Task 5의 L4가 눈으로 확인한다.
- 개발용 DB에 남은 A2 run은 스냅샷에 횟수표가 없어 `request_mix` 키가 없고, 슬롯 부족 진단의 목표·달성도 빈다. A2는 릴리즈된 적이 없다.

## Review Focus

1. **중단했거나 슬롯이 모자란 run**: `sent`가 목표보다 작은 까닭이 어느 단계인지 섞이면 QA가 엉뚱한 곳을 고친다 → Task 2 `four_counts_per_row`, Task 5 L2.
2. **시작 시각이 초 중간인 run**: 첫 초는 시작 전에 시작한 초라 구간 밖(음수)이 된다. 버려지면 합이 안 맞는다 → Task 2 `second_belongs_to_the_segment_of_its_start`.
3. **실패만 있거나 표본이 없는 초**: 통과한 요청이 없는 초의 p95가 0으로 나오면 「빠르다」로 읽힌다 → Task 2 `no_sample_leaves_the_latency_out`.
4. **흐름 나누기 없이 요청별 목표만 쓴 run**: `record_branch`가 불리지 않아 시작한 수가 0으로 보인다 → Task 3 `a_run_without_flows_counts_its_starts`.
5. **한 번도 고르지 않은 흐름**(중간에 멈춘 run): 목록에서 빠지면 D가 어느 흐름인지 맞출 수 없다 → Task 1 `flow_starts_replace_the_mix_row`(0으로 싣는다).

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `crates/controller/src/{insights,validity}.rs` | 두 진단 가르기 | 1 |
| `crates/controller/src/request_mix/report.rs`(새)·`request_mix.rs` | 흐름별 시작 수(1), 스냅샷 횟수표와 줄별·구간별 계산(2) | 1·2 |
| `crates/engine/src/request_mix/plan.rs` | `MixPlan.counts` | 2 |
| `crates/controller/src/report.rs`·`api/runs.rs`·`export.rs`(테스트 리터럴) | 키 둘·붙이기 | 1·3 |
| `crates/controller/tests/{report_test,report_memory_test,request_mix_e2e}.rs`·`request_mix_report_cost_test.rs`(새) | 이어진 길·메모리·시간 | 1·2·3 |
| `ui/src/api/schemas.ts`·`components/report/{openLoopRates.ts,BranchStatsTable.tsx,ReportView.tsx}` | 키 읽기·카드·임시 줄 걷기 | 4 |

줄번호는 HEAD `16be6a53` 기준이다. 앞 task가 밀어 놓으므로 `grep -n`으로 다시 찾는다.

---

### Task 1: 흐름별 시작 수와 진단 둘

**Files:**
- Create: `crates/controller/src/request_mix/report.rs`
- Modify: `crates/controller/src/request_mix.rs`(`pub mod report;`), `crates/controller/src/report.rs`(`ReportJson`·리터럴 하나), `crates/controller/src/export.rs`(테스트 리터럴), `crates/controller/src/api/runs.rs`(`build_reports_from_row`), `crates/controller/src/insights.rs`, `crates/controller/src/validity.rs`
- Test: `crates/controller/tests/report_test.rs`, 위 파일의 인라인 테스트

**Interfaces:**
- Consumes: `handicap_engine::mix::{main_mix, flow_label}`, `store::metrics::IfBranchRow { run_id, step_id, branch, count }`.
- Produces:
  - `request_mix::report::FlowStart { flow: u32, name: String, count: u64 }`(`Debug + Clone + PartialEq + Serialize + Deserialize`)
  - `request_mix::report::split_flow_starts(scenario: Option<&Scenario>, branches: Vec<IfBranchRow>) -> (Vec<IfBranchRow>, Option<Vec<FlowStart>>)`
  - `ReportJson.flow_starts: Option<Vec<FlowStart>>`(없으면 키 생략)
  - `insights::FlowSteps::{Skip, Include}`, `collect_unconditional(steps: &[Step], conditional: bool, flows: FlowSteps, out: &mut Vec<String>)`

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `report_test.rs` `flow_starts_replace_the_mix_row`: 시나리오 = 흐름 셋(`목록`·`배당률`·`구매`)인 `mix` 하나 + 그 뒤의 `if` 하나. 분기 행 = `(mix, flow_0, 7)`·`(mix, flow_2, 3)`·`(if, then, 4)`. 리포트 JSON의 `flow_starts` == `[{"flow":0,"name":"목록","count":7},{"flow":1,"name":"배당률","count":0},{"flow":2,"name":"구매","count":3}]`, `if_breakdown`에는 `if` 줄 하나만.
  - 같은 파일 `flow_starts_key_only_with_a_mix_step`: `mix` 없는 run은 `flow_starts` 키가 없다. `mix`가 있고 분기 행이 하나도 없는 run은 셋 모두 0.
  - 같은 파일 `flow_starts_on_both_bases`: `steady`가 있는 `mix` run은 `?basis=whole`과 `?basis=steady`의 `flow_starts`가 같다(run 전체 수).
  - `insights.rs`의 `flow_steps_are_conditional`(지금 `["a","z"]`)을 `flow_steps_by_diagnosis`로 바꾼다: `Skip` → `["a","z"]`, `Include` → `["a","f","g","z"]`. 흐름 안에 `if`를 하나 더해 그 안의 스텝 `h`는 `Include`에서도 빠지는지 본다.
  - `insights.rs` `no_request_step_ignores_flow_steps`: 흐름 안 스텝에 요청이 0건이어도 `no_request_step`이 없고, 앞 스텝이 0건이면 있다.
  - `validity.rs` `flow_steps_count_for_no_response_validation`(규칙 2, 합격 기준 없음): 뒤 스텝이 `any`뿐이고 흐름 안 스텝에 상태 검사가 있으면 사유 없음 · 모든 스텝이 `any`면(흐름 안 스텝만 있는 시나리오 포함) 사유 있음.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller flow_st no_request_step`. 새 이름이 없어 컴파일이 실패한다.
- [ ] **Step 3: 구현한다**
  - `split_flow_starts`: 시나리오가 `None`이거나 `mix`가 없으면 행을 그대로 돌려주고 `None`. 있으면 그 스텝 id의 행을 모두 빼고, 흐름 순서대로 라벨이 `flow_label(i)`와 같은 행의 `count` 합(음수는 0)을 싣는다.
  - `build_reports_from_row`: `parsed`를 만드는 줄을 분기 행을 읽은 바로 뒤로 옮기고 여기서 가른다. `flow_starts`는 두 리포트(전체·유지 구간)에 모두 넣는다.
  - `no_request_step`은 `Skip`, `no_response_validation`은 `Include`. `collect_unconditional`의 문서 주석을 새 규칙대로 고친다.
- [ ] **Step 4: GREEN과 되돌려 확인** — 같은 명령. 되돌려 확인: `validity.rs`를 `Skip`으로 바꾸면 `flow_steps_count_for_no_response_validation` 실패 · 행을 빼지 않으면 `flow_starts_replace_the_mix_row` 실패 · 0인 흐름을 건너뛰면 같은 테스트 실패. 원복 뒤 다시 GREEN.
- [ ] **Step 5: 커밋** — `feat(controller): 흐름별 시작 수를 리포트에 싣고 진단이 흐름 안 스텝을 가려 봄 (request-mix A3)`.

---

### Task 2: 줄별·구간별 숫자 (순수 계산)

**Files:**
- Modify: `crates/engine/src/request_mix/plan.rs`, `crates/controller/src/request_mix.rs`, `crates/controller/src/request_mix/report.rs`; `MixPlan` 리터럴 `crates/controller/src/{grpc/profile.rs, store/runs.rs}`, `Snapshot` 리터럴 `crates/controller/src/report.rs`(테스트)
- Create: `crates/controller/tests/request_mix_report_cost_test.rs`
- Test: `crates/engine/tests/request_mix_plan.rs`, `request_mix.rs`·`request_mix/report.rs` 인라인, `crates/controller/tests/report_memory_test.rs`

**Interfaces:**
- Consumes: `sample::{decode_row, SplitHist, SampleBlock}`, `latency_stats::{latency_stats, value_at_milli_capped, LatencyStats}`, `store::metrics::WindowWithHdr`, `store::open_loop::OpenLoopTotal { ts_second, launched, completed, dropped }`, `report::parse_status_counts`(→ `pub(crate)`).
- Produces:
  - `MixPlan.counts: Vec<Vec<u32>>`(`[줄][흐름]` — 흐름을 한 번 돌 때 그 줄의 횟수). `Snapshot.counts`도 같은 타입, **필수 칸**(없으면 `parse`가 `None`).
  - `request_mix::report`(모두 `Debug + Clone + PartialEq + Serialize + Deserialize`, `Option`과 `capped == false`는 키 생략):

    ```rust
    pub struct MixReport {
        pub flows: Vec<Option<String>>,
        pub points: Vec<SnapshotPoint>,
        pub length_seconds: u32,
        pub repeat: u32,
        pub started_at_ms: Option<i64>,
        pub rows: Vec<MixRow>,
        pub segments: Vec<MixSegment>,
    }
    pub struct MixRow {
        pub row: SnapshotRow,
        pub target: f64,
        pub planned: f64,
        pub started: u64,
        pub sent: u64,
        pub errors: Option<u64>,
        pub stats: Option<LatencyStats>,
        pub seconds: Vec<MixSecond>,
    }
    pub struct MixSecond {
        pub ts_second: i64,
        pub sent: u64,
        pub errors: Option<u64>,
        pub p95_us: Option<u64>,
        pub capped: bool,
    }
    /// `from`·`to` = 시점 번호. 첫 시점 앞은 `from` 없음, 시점이 하나면 `to` 없음.
    pub struct MixSegment {
        pub from: Option<u32>,
        pub to: Option<u32>,
        pub start_seconds: u32,
        pub end_seconds: u32,
        pub rows: Vec<MixSegmentRow>,
    }
    pub struct MixSegmentRow {
        pub target: f64,
        pub planned: f64,
        pub sent: Option<u64>,
        pub errors: Option<u64>,
        pub p95_us: Option<u64>,
        pub capped: bool,
    }
    pub struct MixInput<'a> {
        pub windows: &'a [WindowWithHdr],
        /// `Snapshot.flows` 순서의 시작한 수.
        pub flow_starts: &'a [u64],
        /// 시작 줄의 초별 값에만 쓴다.
        pub launched: &'a [OpenLoopTotal],
        pub started_at_ms: Option<i64>,
        pub sample: SampleBlock,
    }
    pub fn build(snapshot: &Snapshot, input: &MixInput<'_>) -> MixReport
    ```

    `MixInput`은 파생이 필요 없다. `MixSegment.rows`는 `MixReport.rows`와 같은 순서·개수.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `request_mix_plan.rs` `plan_keeps_the_count_table`: 앞 스텝 하나 + 흐름 둘(첫째 = 배당률, 둘째 = 배당률 → 구매, 배당률 두 스텝은 한 줄) → `counts == [[1,1],[1,1],[0,1]]`. 횟수표로 다시 구한 `Σ counts[줄][흐름] × starts[흐름]`이 시점마다 `actual`과 상대 1e-9로 같다. 흐름 줄은 그 흐름만 1, 시작 줄은 `[1]`.
  - `snapshot_shape_and_round_trip`에 `counts`를 더하고, `counts`가 없는 글자는 `parse`가 `None`.
  - `report.rs`(새 모듈) 인라인. 공통 예: 흐름 `가`·`나`, 줄 셋 = R0 스텝 `a`, R1 스텝 `b`·`c`, R2 흐름 1, 횟수표 `[[1,1],[1,2],[0,1]]`, 시점 `at` 2·6초, 목표 `[10,20,4]`→`[30,40,8]`, 나갈 `[10,16,4]`→`[30,32,8]`, 길이 6, 반복 2, 시작한 수 `[90,60]`, 시작 100,400 ms.
    - `four_counts_per_row`: `target` 200·320·64, `planned` 200·256·64, `started` 150·210·60. 구간 둘 = (`from` 없음, `to` 0, 0–2초, 목표 40·80·16) · (0→1, 2–6초, 목표 160·240·48).
    - `second_belongs_to_the_segment_of_its_start`: 초 100·101·102·107·108 → 앞 구간, 103·106·109·112·113 → 둘째 구간(100은 시작보다 앞선 초, 113은 run 끝 뒤). 초마다 `a` 요청 1건을 넣어 두 구간의 `sent`가 5·5. 시작이 정확히 100,000 ms면 초 102는 둘째 구간(그 순간이 구간의 시작).
    - `rows_merge_their_steps_not_average`: 초 103에 `b` 90건 1,000 µs, `c` 8건 50,000 µs와 2건 100,000 µs → R1의 그 초와 그 구간의 `p95_us`가 100건을 한 분포에 넣어 구한 `value_at_milli_capped(_, 95_000)`(50,000이 든 칸)과 같다. `b`만 쓰면 1,000, `c`만 쓰거나 최댓값을 쓰면 100,000, 평균은 50,500이라 모두 걸린다. `stats`는 그 분포의 `latency_stats`와 같다.
    - `sent_leaves_out_what_was_not_sent`: 창 `count` 10, `error_count` 4, `status_counts` `{"200":6,"500":1,"0":1}` → `sent` 8, `errors` 2.
    - `sample_follows_the_report`: 통과 1,000 µs 18건 + 실패 30,000 µs 1건·50,000 µs 1건에서 `p95_us`가 `Passed` 1,000 · `Failed` 50,000 · `All` 30,000이 든 칸의 값. 나눌 수 없는 run(`split: false`)은 실패 칸을 읽지 않는다.
    - `no_sample_leaves_the_latency_out`: `Passed`인데 실패만 있는 초는 `sent`가 있고 JSON에 `p95_us` 키가 없다. 창이 하나도 없는 줄은 `sent` 0·`errors` 0·`stats` 키 없음·`seconds` `[]`.
    - `flow_and_start_rows_count_starts`: 흐름 줄은 `sent == started`, `errors`·`stats` 키 없음, `seconds` `[]`, 구간의 `sent` 키 없음. 시작 줄(흐름 `[null]`, 횟수표 `[[1]]`, 초별 시작 3·5)은 `started`·`sent` 8, `seconds`의 `sent` 3·5, 구간의 `sent` 있음.
    - `one_point_is_one_segment`: 시점 하나·길이 30·반복 1 → 구간 하나(`from` 0, `to` 없음, 0–30초).
    - `segment_sums_equal_the_row`(난수 씨앗 고정, 100번): 줄·시점·반복·시작 시각을 바꿔 가며 줄마다 `Σ seconds.sent == Σ segments.sent == sent`, 오류도 같고, `Σ segments.target`이 `target`과 상대 1e-9로 같다. `seconds`는 초 오름차순.
    - `start_falls_back_to_the_first_window`: 시작 시각이 없으면 첫 창의 초 × 1,000. 창도 없으면 키 없음.
  - `report_memory_test.rs`(이 파일은 `#[test]`가 하나뿐이어야 한다 — 그 안에 더한다) `mix_peak(rows, secs)`: 줄 `rows`개(스텝 하나씩), 시점 100개(1초 간격, 구간 99개), 줄마다 `secs`초의 창, 창마다 성공·실패 표본 모두 있음, `Sample::Passed`. 두 모양 모두 최대 할당 ≤ 8 MiB: 줄 200 × 2초(줄마다 분포를 들면 55,705,600바이트), 줄 1 × 99초(구간마다 들면 27,574,272바이트). 값을 `eprintln!`으로 남긴다.
  - `request_mix_report_cost_test.rs`(`#[ignore]`, release): ① 스텝 200개 × 3,600초, 시점 100 ② 스텝 10개 × 99,000초, 시점 100(1초 간격, 길이 99)·반복 1,000. 두 모양에서 `build`와 `build_report`의 시간(3번 중 최솟값)을 출력한다. 단언은 「줄별 `sent` 합 = 넣은 건수」만.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-engine plan_keeps_the_count_table`, `cargo nextest run -p handicap-controller request_mix`. 새 칸·함수가 없어 컴파일이 실패한다.
- [ ] **Step 3: 구현한다**
  - 구간의 끝은 시점에서 바로 만든다: `at > 0`인 첫 시점 앞 구간, 이웃한 시점 사이, 시점이 하나면 0–길이. 넓이 = `(앞 값 + 뒤 값) / 2 × 길이 × 반복`이고 한쪽 시점만 있는 구간은 그 값이 양 끝이다. 줄의 `target`·`planned`는 구간 값의 합이다.
  - 초의 구간: `경과 = ts × 1000 − 시작`. 음수면 첫 구간, `길이 × 반복 × 1000` 이상이면 마지막 구간, 그 밖에는 `경과 mod (길이 × 1000)`이 든 `[시작, 끝)`. 곱셈은 포화로 한다(DB의 초를 믿지 않는다).
  - 스텝 줄 하나: 그 줄에 든 창 번호를 `(구간, 초)`로 안정 정렬해 한 번 훑는다. 창 하나를 `decode_row`로 **한 번** 풀어 초·구간·줄 세 `SplitHist`에 더한다. `raw`는 `build_report`가 넘기는 조건 그대로(실패 표본이 있을 때만). 초가 바뀌면 초 자리, 구간이 바뀌면 구간 자리의 통계를 내고 버린다. 다 돌면 `seconds`를 초 순서로 정렬한다. 풀지 못한 창은 건수에는 들고 분포에서만 빠진다.
  - 어느 줄에도 없는 스텝(조건에 따라 달라 목표를 못 적는 스텝)의 창은 건너뛴다.
  - `started = Σ counts[줄][흐름] × flow_starts[흐름]`. `flow_starts`가 짧으면 모자란 자리는 0.
- [ ] **Step 4: GREEN과 되돌려 확인** — `cargo nextest run -p handicap-engine --test request_mix_plan`, `cargo nextest run -p handicap-controller request_mix report_memory`(nextest의 글자는 파일 이름이 아니라 테스트 이름과 모듈 경로만 본다). 되돌려 확인: 음수 경과를 버리면 `second_belongs_to_the_segment_of_its_start` 실패 · 구간 분포를 줄마다 하나씩 들면 메모리 단언의 줄 200 모양이, 한 줄 안에서 구간마다 하나씩 들면 줄 1 모양이 실패 · `sent`를 `count`로 두면 `sent_leaves_out_what_was_not_sent` 실패. 원복 뒤 다시 GREEN.
- [ ] **Step 5: 시간을 잰다** — `cargo nextest run -p handicap-controller --release --run-ignored only --test request_mix_report_cost_test --no-capture`. 두 모양의 네 시간을 보고서에 적는다. **`build`가 같은 모양의 `build_report`보다 오래 걸리면 멈추고 보고한다.**
- [ ] **Step 6: 커밋** — `feat(controller): 요청별 목표와 실제를 줄별·구간별로 셈 (request-mix A3)`.

---

### Task 3: 리포트에 붙이기

**Files:**
- Modify: `crates/controller/src/report.rs`(`ReportJson`), `crates/controller/src/export.rs`(테스트 리터럴), `crates/controller/src/api/runs.rs`
- Test: `crates/controller/tests/request_mix_e2e.rs`, `crates/controller/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 1의 `flow_starts`, Task 2의 `build`·`MixInput`·`MixReport`, `store::open_loop::{worker_starts, open_loop_totals}`.
- Produces: `ReportJson.request_mix: Option<MixReport>`(없으면 키 생략).

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `request_mix_e2e.rs`의 `assert_run_sends_the_plan`에 더한다(부하기 1대·3대 모두 지난다): `flow_starts` == `list` 90·`odds` 30·`buy` 15(0·1·2번), `if_breakdown` == `[]`. `request_mix.rows` 셋의 `target`·`planned`가 90·30·15(상대 1e-9), `started`·`sent`가 정확히 90·30·15, `errors` 0, `stats` 있음. `segments` 둘 = 0–2초 목표 60·20·10, 2–4초 목표 30·10·5. 줄마다 `Σ seconds.sent == Σ segments.sent == sent`. `started_at_ms`는 run의 `created_at` 이상 `ended_at` 이하(`started_at`은 배정을 보낸 뒤에 적히므로 부하기 시작보다 늦을 수 있다).
  - 같은 파일 `a_run_without_flows_counts_its_starts`: http 스텝 하나, 흐름 나누기 없음, 시점 0·2·4초에 초당 20·20·0(마지막 도착이 끝에서 316 ms 앞이라 마감에 걸리지 않는다) → `flow_starts` 키 없음, `request_mix.flows` `[null]`, `started`·`sent` 60, 응답기도 60.
  - 같은 파일 `missing_slots_show_as_not_started`: 흐름 셋, 응답 지연 1초, `max_in_flight` 5 → 버림 > 0. 줄의 `planned` 합 135, `started` 합 == `flow_starts` 합 == 135 − 리포트의 `dropped`, 줄마다 `sent` ≤ `started`.
  - `report_test.rs` `request_mix_block_only_on_the_report_screen_path`: 스냅샷이 있는 run은 `build_report_for_run_with(.., Attach)`에 블록이 있고 `NameOnly`·`Skip`에는 없다. 스냅샷 글자가 깨진 run은 셋 다 없고 리포트는 나온다. `?sample=failed`면 `request_mix`의 `stats`가 실패 표본의 것이다.
- [ ] **Step 2: RED 확인** — `cargo nextest run -p handicap-controller --test request_mix_e2e --test report_test`.
- [ ] **Step 3: 구현한다**
  - `build_reports_from_row`에 `block: BasisBlock`을 더하고, `Attach`이면서 스냅샷이 읽히는 run에서만 `whole`에 붙인다. 이 방식에는 유지 구간이 없으므로 전체 리포트 하나뿐이다.
  - 흐름별 시작 수: `flow_starts`가 있으면 그 `count`들, 없으면 `[Σ launched]`. `launched`는 흐름 나누기가 없는 run에서만 `open_loop_totals`로 읽는다(이미 읽었으면 다시 읽지 않는다). 시작 줄은 흐름 나누기가 없는 시나리오에만 있으므로 이것으로 충분하다.
  - `sample`은 만들어진 리포트의 `whole.sample`을 넘긴다.
  - `BasisBlock`의 문서 주석에 `request_mix`도 `Attach`에만 붙는다고 적는다.
- [ ] **Step 4: GREEN과 되돌려 확인** — 같은 명령 + `cargo nextest run -p handicap-controller --test old_run_bytes_test`(옛 run의 바이트가 그대로). 되돌려 확인: 흐름 나누기 없는 run에서 `launched`를 읽지 않으면 `a_run_without_flows_counts_its_starts` 실패 · 흐름 번호를 한 칸 밀면 `one_worker_sends_exactly_the_plan` 실패(§B149 (2)의 「흐름 라벨이 뒤바뀌는 것」 빈틈을 여기서 막는다).
- [ ] **Step 5: 커밋** — `feat(controller): 요청별 목표와 실제를 리포트 JSON에 실음 (request-mix A3)`.

---

### Task 4: 화면이 새 키를 읽는다

**Files:**
- Modify: `ui/src/api/schemas.ts`, `ui/src/components/report/openLoopRates.ts`, `ui/src/components/report/ReportView.tsx`, `ui/src/components/report/BranchStatsTable.tsx`
- Create: `ui/src/api/__tests__/schemas.requestMixReport.test.ts`
- Test: `ui/src/components/report/__tests__/{openLoopRates.test.ts,BranchStatsTable.test.tsx,ReportView.test.tsx}`

**Interfaces:**
- Consumes: Task 1·3의 JSON 모양.
- Produces: `ReportFlowStartSchema`, `ReportRequestMixSchema`(+ `z.infer` 타입 `ReportFlowStart`·`ReportRequestMix`), `ReportSchema`의 선택 키 `flow_starts`·`request_mix`. `openLoopRates(profile, dropped, durationSeconds, insights, basis?, mix?: ReportRequestMix)`.

`ReportSchema`는 `.strict()`라 이 두 키를 모르면 이런 run의 리포트가 통째로 열리지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `schemas.requestMixReport.test.ts`: 스텝 줄·흐름 줄·시작 줄이 하나씩 든 리포트를 읽는다. 서버가 생략하는 키(`errors`·`stats`·`p95_us`·`capped`·`from`·`to`·`started_at_ms`)가 없는 모양과 있는 모양 둘 다. 두 키가 없는 리포트도 그대로 읽힌다. 줄 모양은 `row: { steps: [{id,name}] } | { flow: n } | { start: true }`, `flows`는 `(string | null)[]`.
  - `openLoopRates.test.ts` 「요청별 목표」: 시점의 `starts`가 `[6,4]`·`[12.5,8]` → `{ target: 21, curve: true, achieved: null }`. 포화 진단이 있으면 `achieved`가 그 값. `starts` 합 540.0000001은 540(서버의 `starts_ceil`과 같은 식). `mix`가 없으면 지금과 같다.
  - `ReportView.test.tsx`: 이런 리포트에서 「목표 도착률(피크)」·「달성 도착률」·「드롭」 카드가 보인다. `flow_starts`만 있고 `if_breakdown`이 비면 분기 절이 없다.
  - `BranchStatsTable.test.tsx`에서 `mix`·`flow_n` 줄을 보던 테스트를 지운다(그 줄은 이제 오지 않는다).
- [ ] **Step 2: RED 확인** — `cd ui && pnpm test schemas.requestMixReport openLoopRates ReportView BranchStatsTable`.
- [ ] **Step 3: 구현한다**
  - 새 스키마도 이웃처럼 `.strict()`, 선택 키는 `.optional()`(서버가 `null`을 보내지 않는다). `stats`는 있는 `LatencyStatsSchema`를 쓴다.
  - 목표 = `Math.max(1, Math.ceil(최고 × (1 − 1e-9)))`, 최고 = 시점마다 `starts` 합의 최댓값. `openLoopRates` 머리 주석에 이 길을 한 줄 더한다.
  - `BranchStatsTable`·`ReportView`의 `ifMeta`에서 `mix`와 `flow_` 순위 규칙을 걷는다. `ko.editor.containerMix`는 에디터가 쓰므로 남긴다.
- [ ] **Step 4: GREEN과 되돌려 확인** — UI 게이트 전체. 되돌려 확인: `ReportSchema`에서 `request_mix`를 빼면 스키마 테스트 실패.
- [ ] **Step 5: 커밋** — `feat(ui): 요청별 목표 리포트의 새 키를 읽고 도착률 카드를 보임 (request-mix A3)`.

---

### Task 5: 라이브 확인

production diff 없음. `/live-verify`로 이 워크트리에서 빌드한 컨트롤러·부하기(`cargo build --workspace` 먼저), 요청마다 시각·경로를 기록하는 응답기, 격리 DB. 정본 `docs/dev/live-verify-backend.md`. 「맞다」는 언제나 **응답기 기록에서 센 수**와 견준다.

- [ ] **L1 (US5)**: A2 plan의 L1과 같은 run(흐름 넷, 60초, 슬롯 200, 응답 지연 10 ms). 통과: 줄별 `sent`가 응답기의 경로별 수와 같음 · 구매 줄의 `seconds`가 응답기의 초별 수와 초마다 ±1(응답은 요청보다 늦게 기록된다) · 구매 줄의 구간별 목표 337.5·1,785·1,350·900(줄 합 4,372.5) · 구간별 `sent`의 합 = 줄의 `sent`.
- [ ] **L2 모자란 까닭 셋**: ① 만들 수 없는 목표(A2 L3의 배당률 60·구매 100, 20초) → 구매 줄은 `target` 2,000 > `planned` 1,600, 배당률 줄은 1,200 < 1,600 ② 같은 run에 응답 지연 1초·슬롯 20 → `planned` > `started`이고 흐름별 모자란 수의 합 = 리포트의 `dropped` ③ 배당률 → 구매 흐름에서 배당률의 응답 지연 3초·슬롯 넉넉히 → 끝에 걸린 흐름만큼 구매의 `started` > `sent`. 각각의 차이를 응답기 수로 다시 센다.
- [ ] **L3 극단값**: 흐름 50 · 시점 100(1초 간격) · 반복 3 · 부하기 3대, 스텝 이름 100자. 리포트 JSON의 바이트 수와 `/report` 응답 시간을 적는다. 구간 99개 · 줄마다 `seconds`가 초 오름차순 · 합이 응답기와 같음.
- [ ] **L4 화면(Playwright)**: L1 run의 리포트가 열리고 콘솔에 Zod 오류가 없다. 도착률 카드 셋이 보인다. 인쇄 보고서·비교 화면·비교 인쇄에 「동시 사용자 0」이나 「0초」처럼 다른 방식의 글이 없다. CSV·XLSX(단일·비교)가 받아지고 XLSX `Branches` 시트에 흐름 줄이 없다. 폭 1440·390.
- [ ] **L5 다른 run**: `mix`가 든 VU run(동시 사용자 5, 10초)의 `flow_starts`가 있고 `request_mix`는 없다. `mix`도 `request_mix`도 없는 run의 리포트 JSON 최상위 키가 master 빌드와 같다.
- [ ] **마무리 기록에 넘길 것**: 「plan이 정한 것」 → 새 §B (0) · Task 2의 시간과 메모리 값, L3의 크기와 시간 → build-log · §B149 (2)·§B150 (2)의 A3 항목을 끝난 것으로 · D로 넘길 것(흐름별 시작 수와 네 수를 보이는 화면, 구간 경계에서 최대 1초가 섞인다는 글, 내보내기에 블록 넓히기) · B로 넘길 것(미리 실행 줄의 스텝 이름).

최종 리뷰는 `handicap-reviewer`. 보안 표면은 `/finish-slice` §0의 grep으로 정하고, 매치가 없어도 사용자 글자(흐름·시점 이름)가 리포트 JSON으로 새로 나가므로 판단으로 `security-reviewer`를 부른다. 초점: 스냅샷 밖의 값을 다시 계산하지 않는가 · `sent`·`errors`가 리포트의 다른 자리(`steps`·`summary`)와 어긋나지 않는가 · 옛 run의 JSON이 그대로인가 · DB의 초가 이상해도 넘침이나 패닉이 없는가.
