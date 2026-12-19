# 응답 본문 검사 A2 — 스텝별 실패 종류 기록 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 부하 run의 초 창마다 「어떤 이유로 실패했는지」(실패 종류별 건수)를 기록해, 리포트 스텝 표·CSV·XLSX·인쇄 보고서에 스텝별 실패 종류(예: 「본문 검사 실패 196」)를 같은 숫자로 보인다.

**Architecture:** 엔진 `StepWindow`가 실패 낱말별 수를 들고(기록 자리 둘이 `error_count`와 같은 호출에서 낱말을 받는다), proto `MetricWindow`의 `optional FailureKinds` 칸으로 보내며, 컨트롤러가 `run_metrics.failure_kinds`(TEXT, NULL = 옛 부하기)에 저장한다. 리포트는 기존 칸 고리에서 스텝별로 더해 `ReportStep.failure_kinds`(행 하나라도 NULL이면 「기록 없음」)를 내고, 화면·내보내기·인쇄가 그 값을 그린다. 낱말은 준비 구간과 같은 분류(`section.rs` 매핑을 공용 함수로 꺼냄).

**Tech Stack:** Rust(engine·worker·proto·controller·verify, sqlx SQLite, prost, rust_xlsxwriter, csv), TypeScript/React(Zod·vitest·인쇄 페이지).

**Spec:** `docs/superpowers/specs/2026-12-18-body-check-a-design.md` (A2 = R7 + 「검증」의 A2 줄). **목업(시각 기준 — 「참고용」 아님):** `docs/superpowers/mockups/2026-12-19-body-check-a2.html` — 사용자 고름(2026-12-19): 화면 **안 A**(「오류」 칸 아래 종류 목록, 늘 보임) + 메서드·숫자 칸 줄바꿈 금지·스텝 이름 최소 8rem·URL 최소 12rem(사용자 지적 「메서/드」 꺾임을 받아 고침, 1400px·360px에서 줄 수를 재서 확인) · 보내기 실패는 **낱낱이**(요청 타임아웃·연결 거부 …) · 인쇄 **안 ①**(오류 있는 스텝 이름·요청 줄 아래 한 줄) · 내보내기 **목업대로**(CSV 덧붙인 묶음·XLSX 새 시트). 인쇄 목업의 표 열(「오류」 열 등)은 줄 자리를 보이려 줄인 것이다 — 지금 인쇄 단계 표의 열은 바꾸지 않고 `.p-kinds` 줄만 더한다.

## 사용자 스토리 (US) — spec에서 그대로, A2 해당분

- **US1(A2 부분)**: QA가 200을 주면서 JSON `code` 칸으로 실패를 알리는 서버를 시험할 때 스텝에 「`$.code`가 `0000`·`0001` 중 하나」 검사를 걸고 run을 돌리면 — 성공하면 … 스텝의 실패 종류에 「본문 검사 실패 N건」이 보인다(화면·CSV·XLSX·인쇄가 같은 숫자). (오류율·SLO·통과 응답 시간 반영은 A1에서 끝남.)

## Global Constraints

- **창마다 `Σ failure_kinds == error_count`**(R7 불변식). 엔진에서 낱말 없이 `error_count`를 올리는 길이 없어야 한다 — 기록 함수가 `is_error: bool` 대신 `Option<&'static str>`(실패 낱말)을 받는다.
- 실패 없는 창은 빈 맵 — 성공 경로에 할당 0(`HashMap::new()`는 할당하지 않는다). 낱말은 `&'static str`(`ErrorKind::as_str`·`section::KIND_*`).
- 낱말 = 준비 구간과 같은 분류: 고정 여덟(`SECTION_FIXED_FAILURE_KINDS`) + `ErrorKind` 낱말(+ `other_os_<n>`). 「보내지 않음」 = `blank_var`. 컨트롤러는 받을 때 `is_section_failure_kind`로 거른다.
- 와이어: `message FailureKinds { map<string, uint64> kinds = 1; }` + `MetricWindow.optional FailureKinds failure_kinds = 10`. 새 부하기는 늘 채운다(빈 맵 포함), 옛 부하기는 없음. 컨트롤러는 부하기 능력을 보지 않고 이 칸의 있음/없음만 본다. 옛 부하기 막기·능력 칸 없음(spec R9).
- 받기: 창 칸은 `sanitize_window_kinds`(새 함수, 준비 구간용 `sanitize_failure_kinds`는 그대로)로 — 허용 목록 밖 낱말은 버리지 않고 `other`에 더하고(섞인 버전 풀에서 새 낱말이 와도 Σ 유지), 0건은 뺀다. 그 뒤 Σ ≠ `error_count`이면 그 창은 NULL(=「기록 없음」, 고정 문구 warn 로그) — 부분 합을 보이지 않는다. 부하기 입력은 믿지 않는다: 합치기·Σ는 `checked_add`, 넘치면 NULL; 남긴 낱말이 64개를 넘으면 NULL(`other_os_1`–`other_os_99999`가 각각 허용 낱말이라 한 창에 수만 키·MB급 JSON이 될 수 있다 — 실제 run의 낱말은 고정 여덟 + `ErrorKind` 낱말 + OS 코드 몇 개라 64에 닿지 않는다). 리포트 쪽 합은 `saturating_add`.
- DB: `run_metrics.failure_kinds TEXT` NULL 허용 — migration **0036**(Rust 가드 `ALTER`, `connect()` 끝). 칸 있음 → JSON 객체 글자(빈 맵 `{}`), 없음 → NULL.
- 리포트: `ReportStep.failure_kinds: Option<BTreeMap<String, u64>>` — 그 스텝의 **집계에 든 행**(유지 구간 기준이면 범위 안 행) 중 하나라도 NULL이거나 읽을 수 없는 JSON이면 `None`(=「기록 없음」), 아니면 합(0건 종류 없음). `#[serde(default, skip_serializing_if = "Option::is_none")]`. UI Zod `.optional()`(서버는 `null`을 보내지 않는다). **옛 run의 리포트 JSON은 바이트 그대로**(`old_run_bytes_test`).
- 종류 순서(화면·인쇄·CSV·XLSX 모두): 건수 많은 것부터, 같으면 낱말(와이어 글자) 오름차순.
- 화면 라벨 = `errorKindLabel`(`ko.report.errorKinds.labels`), 컨트롤러 라벨 = `setup_run::failure_word`(같은 낱말, 골든 `testdata/setup_failure_words.json`이 둘을 묶는다).
- 내보내기 CSV 묶음·XLSX 시트는 **리포트에 `failure_kinds` 키를 가진 스텝이 하나라도 있을 때만** 낸다 → 옛 run의 CSV·XLSX는 바이트 그대로(`old_run_bytes_test` 고정 파일 갱신 없음 — 결정, 사용자에게 보고). 새 run은 오류 0이어도 묶음·시트가 있다(머리 줄만).
- 새 내보내기 칸의 글자는 CSV `csv_text`(`export.rs:286`, 수식 머리 가드), XLSX `put_text`(`export.rs:789`, 32,767자 자름)를 거친다.
- 비교 화면·비교 내보내기·「다른 기준」 시트에는 넣지 않는다(spec R7 — 후보).
- 화면 문구는 `ko.ts` 경유(ADR-0035). 목업 글자를 그대로 쓴다.
- 커밋·게이트 규칙: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 `git diff --cached --name-only`). 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `tdd-guard`: 테스트 먼저, `ui/src`를 건드리는 task는 같은 커밋에 UI 테스트.

## Review Focus

1. **여러 부하기 중 옛 부하기 하나(한쪽 행만 NULL)**: 그 스텝은 부분 합이 아니라 「기록 없음」(`None`) → Task 3 `failure_kinds_mixed_null_row_makes_step_unrecorded`.
2. **유지 구간 기준 리포트에서 범위 밖 행만 NULL**: 범위 안 행만 보므로 `Some` → Task 3 `failure_kinds_follow_counted_scope`.
3. **새 버전 부하기가 모르는 낱말·0건을 보냄**: 모르는 낱말은 `other`로 합쳐 Σ 유지, 0건은 저장 안 함, Σ가 안 맞으면 그 창 NULL → Task 2 `ingest_window_kinds_fold_unknown_into_other`·`ingest_window_kinds_drop_zero`·`ingest_window_kinds_sum_mismatch_is_null`.
4. **DB 칸이 깨진 JSON**: 패닉·0건이 아니라 그 스텝 「기록 없음」 → Task 3 `failure_kinds_unreadable_json_makes_step_unrecorded`.
5. **loop·parallel·while 안 스텝 + 보내지 않음 + 전송 실패가 섞인 run**: 세 진입점 모두 창마다 Σ = `error_count` → Task 1 `window_kinds_sum_to_error_count_all_modes`.

---

## 파일 지도

| 파일 | 책임 |
|---|---|
| `crates/engine/src/aggregator.rs` | `StepWindow.failure_kinds`, `record`·`record_not_sent`가 낱말을 받음 |
| `crates/engine/src/section.rs` | `failure_kind_of` 공용 매핑(준비 구간과 부하 경로가 같이 씀) |
| `crates/engine/src/runner.rs` | 기록 자리 `:907`에서 낱말 넘김 |
| `crates/proto/proto/coordinator.proto` | `FailureKinds`·`MetricWindow.failure_kinds = 10` |
| `crates/worker/src/lib.rs` | `flush_to_batch`가 칸을 채움 |
| `crates/controller/src/store/{mod.rs,metrics.rs}` | migration 0036, 행 쓰기·읽기 |
| `crates/controller/src/grpc/coordinator.rs` | `ingest_metrics`가 걸러 저장 |
| `crates/controller/src/report.rs` | 스텝별 합, `ReportStep.failure_kinds` |
| `crates/controller/src/export.rs` | CSV 덧붙인 묶음, XLSX `FailureKinds` 시트 |
| `crates/verify/src/exports_kinds.rs`(새)·`exports.rs`·`exports_xlsx.rs` | 측정 검증이 새 묶음·시트를 리포트 JSON과 맞댐 |
| `ui/src/api/schemas.ts` | `ReportStepSchema.failure_kinds` |
| `ui/src/report/failureKinds.ts`(새) | 정렬·라벨·「기록 없음」 판정(화면·인쇄 공용) |
| `ui/src/components/report/StepStatsTable.tsx`·`ui/src/i18n/ko.ts` | 화면 안 A |
| `ui/src/print/{stepTable.ts,components/StepCodeTable.tsx,components/TableNotes.tsx,buildPrintDoc.ts,PrintDocument.tsx,print.css}` | 인쇄 안 ① |
| `docs/adr/0071-response-body-check.md` | A2 절 |

---

### Task 1: 엔진 — 창마다 실패 종류 + 공용 매핑 + ADR A2 절

**Files:**
- Modify: `crates/engine/src/aggregator.rs`(`StepWindow` `:182`, `StepWindow::record` `:215`, `record_not_sent` `:236`, `Aggregator::record` `:326`, `Aggregator::record_not_sent` `:349`, 모듈 테스트), `crates/engine/src/section.rs`(매핑 `:365`–`:374` → 함수), `crates/engine/src/runner.rs`(`:907` 호출), `crates/engine/src/percentiles.rs`(테스트 호출 `:265`·`:267`), `crates/worker/src/lib.rs`(테스트의 `StepWindow` 리터럴 `:1418`·`:1474`·`:1602`·`:1615`와 `StepWindow::record` 호출 `:1499`·`:1514`·`:1627` — 컴파일만, `true`인 호출은 상태 500에 맞춰 `Some("http_status")`), `docs/adr/0071-response-body-check.md`(Decision에 「A2: 창 단위 실패 종류」 절 — 위 Global Constraints의 와이어·DB·리포트·불변식 다섯 줄)
- Test: `crates/engine/tests/failure_kinds_window.rs`(새), `aggregator.rs` 모듈 테스트

**Interfaces:**
- Produces:
  - `pub struct StepWindow { …, pub failure_kinds: HashMap<&'static str, u64> }`
  - `impl StepWindow { pub fn record(&mut self, header_us: u64, body_us: u64, status: u16, failure: Option<&'static str>); pub fn record_not_sent(&mut self) }` — `record_not_sent`는 `ErrorKind::BlankVar.as_str()`를 센다.
  - `impl Aggregator { pub fn record(&mut self, step_id: &str, header_us: u64, body_us: u64, status: u16, failure: Option<&'static str>, loop_index: Option<u32>) -> u64 }` — `is_error = failure.is_some()`.
  - `pub(crate) fn failure_kind_of(error_kind: Option<ErrorKind>, error_class: Option<ErrorClass>) -> &'static str` (section.rs) — 지금 `run_section`의 `match` 본문 그대로(`(Some(k), _) => k.as_str()` … `(None, Some(Send) | None) => ErrorKind::Other.as_str()`).

- [ ] **Step 1: 실패하는 테스트**
  - `aggregator.rs` 모듈: `window_counts_failure_words` — `a.record("s", …, 200, None, None)`, `a.record("s", …, 500, Some("http_status"), None)`, `a.record("s", …, 200, Some("body_check"), None)`, `a.record_not_sent("s", None)` → 그 창 `error_count == 3`, `failure_kinds == {"http_status":1,"body_check":1,"blank_var":1}`. `window_without_failures_has_empty_kinds` — 성공만 → `failure_kinds.is_empty()`.
  - `tests/failure_kinds_window.rs`(틀 = `tests/error_kind_flush.rs`의 `Mode`·`base_plan`·`collect_flushes`를 복사): wiremock 경로 셋 — `/ok`(200 `{"code":"0000"}`), `/bad`(200 `{"code":"E1001"}`), `/err`(500). 시나리오: 본문 검사 `{ path: $.code, op: one_of, value: ["0000"] }`가 걸린 스텝이 `/ok`·`/bad`를 번갈아 부르는 loop(`repeat: 2`, 주소를 `{{loop_index}}`가 아닌 두 스텝으로 둬도 됨) + `/err` 스텝 + parallel 두 갈래(`/ok`·`/err`) + `while` loop(최대 2회, 본문 검사 실패 스텝) + 앞 스텝이 비운 값을 주소에 쓰는 스텝(보내지 않음 — 요령: `ui/src/components/report/CLAUDE.md`의 조건 반복 빈 값) + 닫힌 포트 주소 스텝(`http://127.0.0.1:1/` → `connect_refused`). 테스트 `window_kinds_sum_to_error_count_all_modes`: `Mode::{Closed, Curve, Open}` 각각에서 모든 flush의 모든 창에 `assert_eq!(w.failure_kinds.values().sum::<u64>(), w.error_count)`, 그리고 run 전체에서 `body_check`·`http_status`·`blank_var`·`connect_refused`가 모두 0보다 크다(갈래가 실제로 밟혔는지).
  - `section_and_window_share_words`(같은 파일): 준비 스텝 본문 검사 실패의 구간 `failure_kinds` 낱말과 본 스텝 같은 실패의 창 낱말이 둘 다 `"body_check"`.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --test failure_kinds_window` 컴파일 실패(칸 없음).
- [ ] **Step 3: 구현** — 위 Interfaces. `run_section`은 `failure_kind_of`를 부른다(동작 불변). runner `:907`: `let failure = outcome.error.as_ref().map(|_| section::failure_kind_of(outcome.error_kind, outcome.error_class));` 를 `record`에 넘긴다. 기존 테스트 호출의 `true`/`false`는 `Some("http_status")`/`None`으로(값이 의미 있는 테스트는 그 상태 코드에 맞는 낱말).
- [ ] **Step 4: 되돌려 확인** — `record`에서 `failure_kinds` 더하기 한 줄을 지우면 `window_kinds_sum_to_error_count_all_modes`가 RED, 되돌리면 GREEN(커밋 메시지에 적는다).
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` · `cargo build -p handicap-worker` 통과. 6드레인/5가드는 창 안의 칸이라 무관함을 `error_kind_flush` 그대로 통과로 확인.
- [ ] **Step 6: 커밋** `feat(engine): 초 창마다 실패 종류 수 — 기록 함수가 낱말을 받는다 (A2)`

### Task 2: 와이어·저장 — proto 칸 10 · 부하기 · migration 0036 · 받기

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(`MetricWindow` `:163`), `crates/worker/src/lib.rs`(`flush_to_batch` `:961`–`:985`), `crates/controller/src/store/mod.rs`(`ensure_run_metrics_failure_kinds` + `connect()` 끝 `// migration 0036 (Rust-guarded; see fn)`), `crates/controller/src/store/metrics.rs`(`MetricRow` `:8`, `WindowWithHdr` `:146`, `insert_batch_with_body` INSERT `:53`, `windows_with_hdr` SELECT `:167`, `windows_with_body_hdr` SELECT `:192` — `m.failure_kinds AS failure_kinds`), `crates/controller/src/grpc/coordinator.rs`(`ingest_metrics` 행 만들기 `:3427`–`:3440`, 새 `sanitize_window_kinds` — 준비 구간용 `sanitize_failure_kinds` `:3253`은 그대로). 컴파일만: `MetricRow {` 리터럴 41곳·`WindowWithHdr {` 리터럴 44곳(청구 장부)에 `failure_kinds: None`. `pb::MetricWindow {` 리터럴 중 `..Default::default()` 없는 12곳 — `crates/controller/tests/common/mod.rs:309`(가짜 부하기 = 새 부하기이므로 **`Some(pb::FailureKinds::default())`** — None이면 e2e 스텝이 모두 「기록 없음」), `crates/controller/src/stair_monitor.rs:854`·`:1469`·`:1678`·`:2632`, `crates/controller/src/grpc/coordinator.rs:4745`·`:4782`·`:8211`·`:9154`·`:9430`(테스트 — `None`), `crates/worker/src/lib.rs:975`(실제 경로), `:1450`(`hand_built_batch_bytes_pin_field_numbers` — **`None`으로 두어 고정 바이트 불변**). 나머지 하나(`lib.rs:1644`)는 Default라 손대지 않는다.
- Test: `store/mod.rs` 테스트, `store/metrics.rs` 테스트, `coordinator.rs` 테스트, `worker/src/lib.rs` 테스트

**Interfaces:**
- Consumes: `StepWindow.failure_kinds` (Task 1)
- Produces: `pb::FailureKinds { kinds: HashMap<String, u64> }`, `pb::MetricWindow.failure_kinds: Option<pb::FailureKinds>`; `MetricRow.failure_kinds: Option<String>`, `WindowWithHdr.failure_kinds: Option<String>`(DB 글자 그대로).

- [ ] **Step 1: 실패하는 테스트**
  - worker `flush_carries_failure_kinds`: 창 하나(`failure_kinds = {"body_check":2}`)와 실패 없는 창 → 배치의 첫 창 `failure_kinds == Some(FailureKinds{kinds:{"body_check":2}})`, 둘째 `Some(빈 맵)`(None 아님).
  - store `ensure_run_metrics_failure_kinds_is_idempotent_and_null_for_old_rows`: 칸 없는 `run_metrics`(0008 뒤 모양)에 행 하나 → 가드 두 번 → 칸 있음·옛 행 NULL. 기존 `ensure_runs_label_is_idempotent` 꼴.
  - store `insert_and_read_keep_failure_kinds`: `Some("{\"http_status\":1}")`·`Some("{}")`·`None` 세 행 → `windows_with_hdr`(헤더 기준)와 `windows_with_body_hdr`(본문 기준) 둘 다 같은 세 값.
  - coordinator(모두 `ingest_window_kinds_` 머리): `…_none_vs_empty` — `failure_kinds: None` 창 → DB NULL, `Some(빈 맵)`(error_count 0) → `"{}"`. `…_fold_unknown_into_other` — error_count 11, `{"body_check":2,"evil<script>":9}` → `{"body_check":2,"other":9}`. `…_drop_zero` — error_count 1, `{"body_check":1,"http_status":0}` → `{"body_check":1}`. `…_sum_mismatch_is_null` — error_count 5, `{"body_check":2}` → NULL. `…_sum_overflow_is_null` — error_count 0, `{"body_check":u64::MAX,"http_status":1}` → NULL(디버그 빌드 패닉 없음). `…_too_many_words_is_null` — `other_os_1`..`other_os_65` 각 1건, error_count 65 → NULL; 64개면 저장.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller ingest_window_kinds_` · `cargo test -p handicap-worker flush_carries` 컴파일 실패.
- [ ] **Step 3: 구현** — proto(주석: 「없음 = 옛 부하기, 빈 맵 = 실패 없음」). 부하기 `failure_kinds: Some(FailureKinds { kinds: w.failure_kinds.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })`. 가드는 `ensure_run_metrics_failed_hdr`(`store/mod.rs:159`) 꼴 `ALTER TABLE run_metrics ADD COLUMN failure_kinds TEXT`. 받기 `failure_kinds: w.failure_kinds.as_ref().and_then(|f| sanitize_window_kinds(&f.kinds, w.error_count))` — `fn sanitize_window_kinds(m: &HashMap<String,u64>, error_count: u64) -> Option<String>`(Global Constraints 「받기」 줄). `/new-migration` 4)의 교차검증 루프 실행(MISSING 0줄).
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller` · `cargo test -p handicap-worker` · `cargo build --workspace` 통과.
- [ ] **Step 5: 커밋** `feat: 실패 종류 와이어 칸 10·run_metrics.failure_kinds(migration 0036) (A2)`

### Task 3: 리포트 — 스텝별 합 + UI 스키마(같은 커밋)

**Files:**
- Modify: `crates/controller/src/report.rs`(`ReportStep` `:301`, `build_report` 칸 고리 `:1137`–`:1215`의 `if !counted { continue; }` 뒤, `steps` 만들기 `:1503`–`:1531`; `ReportStep {` 리터럴에 `failure_kinds: None` — 컴파일러가 가리키는 곳, export·insights·validity 포함), `ui/src/api/schemas.ts`(`ReportStepSchema` `:705` — `.strict()`라 **서버 칸과 같은 커밋**이어야 라이브 리포트가 깨지지 않는다)
- Test: `report.rs` 모듈 테스트, `ui/src/api/__tests__/schemas.failureKinds.test.ts`(새), `crates/controller/tests/failure_kinds_cost_test.rs`(새, `#[ignore]`)

**Interfaces:**
- Consumes: `WindowWithHdr.failure_kinds` (Task 2)
- Produces: `ReportStep.failure_kinds: Option<BTreeMap<String, u64>>`; UI `ReportStep["failure_kinds"]`: `Record<string, number> | undefined`.

- [ ] **Step 1: 실패하는 테스트**(report.rs, 기존 `WindowWithHdr` 행 픽스처 꼴):
  - `failure_kinds_sum_per_step_across_seconds_and_workers`: 같은 스텝 두 초 × 두 부하기, `{"body_check":2}`·`{"body_check":1,"http_status":1}`·`{}`·`{}` → `Some({"body_check":3,"http_status":1})`.
  - `failure_kinds_mixed_null_row_makes_step_unrecorded`: 같은 스텝의 한 부하기 행만 `None` → 그 스텝 `None`, 다른 스텝은 `Some`.
  - `failure_kinds_follow_counted_scope`: 유지 구간 범위(`scope`) 밖 행만 `None` → `Some`(범위 안 합).
  - `failure_kinds_unreadable_json_makes_step_unrecorded`: `Some("{not json")` → `None`.
  - `failure_kinds_zero_counts_dropped`: `{"http_status":0,"body_check":1}` → `{"body_check":1}`.
  - `failure_kinds_absent_key_for_old_run`: 모든 행 `None` → 직렬화한 스텝 JSON에 `failure_kinds` 키 없음(기존 `tests/old_run_bytes_test.rs`가 그대로 통과하는 것도 Step 4에서 확인).
  - UI `schemas.failureKinds.test.ts`: `failure_kinds: {"body_check": 196}` 든 스텝 통과 · 키 없는 스텝 통과 · `failure_kinds: null` 거부(서버는 null을 보내지 않는다 — `.optional()`이지 `.nullish()` 아님).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller --lib report::tests::failure_kinds_`(여섯 모두 잡히는지 실행 목록으로 확인) · `cd ui && pnpm test schemas.failureKinds`.
- [ ] **Step 3: 구현** — 칸 고리에서 집계 행마다 `per_step_kinds: BTreeMap<String, Option<BTreeMap<String, u64>>>`: 처음 본 스텝은 `Some(빈 맵)`; 행이 `None` → 그 스텝 `None`(이후 행 무시); `Some("{}")`는 파싱하지 않고 지나간다(실패 없는 창 = 대부분의 행 — 파싱 0); 그 밖은 `serde_json::from_str::<BTreeMap<String, u64>>`, 실패 → `None`, 성공 → 0이 아닌 값만 더함. `steps` 만들 때 `per_step_kinds.remove(&step_id).flatten()`. UI: `failure_kinds: z.record(z.string(), z.number().int().nonnegative()).optional()`.
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller`(특히 `old_run_bytes_test`·`report_test`·`latency_basis_report_test`) · `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 5: 비용 측정 테스트 작성**(`failure_kinds_cost_test.rs`, `#[ignore]`, 숫자는 Task 7에서 release로 잰다): `report_memory_test.rs`의 `report_rows`·`run_row`·`build_report` 부르는 법을 복사, 3,600초 × 스텝 10 × 부하기 1 = 36,000행을 세 꼴로 — (a) 모두 `None`(옛 run), (b) 모두 `Some("{}")`, (c) 10%(3,600행)가 `Some("{\"body_check\":3,\"http_status\":2}")`·나머지 `{}`, (d) 모든 행이 낱말 22개 객체(최악, 참고용 숫자) — `build_report` 5회 중 최소 시간을 `eprintln!`. 같은 세 꼴을 임시 파일 DB에 `insert_batch`로 넣고 `PRAGMA page_count`×`page_size` 바이트를 `eprintln!`. 단언은 (c)의 스텝 합이 기대값과 같다는 것 하나(측정 테스트가 공허하지 않게).
- [ ] **Step 6: 커밋** `feat: 리포트 스텝별 실패 종류 failure_kinds + UI 스키마 (A2)`

### Task 4: 내보내기 CSV·XLSX + 측정 검증 도구 (한 커밋 — 게이트의 짧은 측정 검증이 묶음 목록을 고정해 두었다)

**Files:**
- Modify: `crates/controller/src/export.rs`(`report_to_csv` `:868` — 스텝 표 뒤·준비 묶음 앞; `report_to_xlsx` `:1238` — `Steps` 시트 바로 뒤에 `FailureKinds` 시트), `crates/verify/src/exports.rs`(블록 고리 `:1010`–`:1021`에 새 묶음), `crates/verify/src/exports_xlsx.rs`(`KNOWN_SHEETS` `:27` 9→10, `sheet_wanted` `:711`에 `"FailureKinds"` 규칙), `crates/verify/src/lib.rs`(새 모듈 등록), `crates/controller/tests/measurement_truth_test.rs`(`short_suite_matches_truth`의 `want` 묶음 이름 목록 `:227`–`:262`에 새 두 이름 — 기본 판·유지 구간 두 기준 모두; `real_report_to_csv_matches_verify` `:806`·`real_report_to_xlsx_matches_verify` `:1185` — 픽스처 `export_fixture` `:616`·`xlsx_fixtures` `:1066`의 스텝 하나에 `failure_kinds: Some({"body_check":…})`, 오류 있는 다른 스텝은 키 없음으로 두어 결정적 게이트가 새 묶음·`not_recorded` 줄까지 실제 컨트롤러→verify 경로로 고정한다. 결과: CSV 이름 목록에 「CSV · 실패 종류 묶음」이 스텝 표와 준비 묶음 사이에 들어가 준비 불일치 확인 색인이 `items[1]`→`items[2]`(`:847`), `book.names`에 `"Steps"` 뒤 `"FailureKinds"`, XLSX 이름 목록에 「… 실패 종류 시트」), `docs/dev/measurement-verification.md`(묶음 목록에 두 줄)
- Create: `crates/verify/src/exports_kinds.rs` — 리포트 JSON에서 기다리는 줄 만들기 + CSV 블록·XLSX 시트 맞대기
- 바뀌지 않아야 하는 것: `tests/testdata/old_run/*`(옛 run엔 키가 없어 묶음·시트를 내지 않음), `export.rs`의 `csv_without_setup_is_unchanged` `:4391`·`csv_setup_section_follows_steps_after_blank_line` `:4373`(픽스처 스텝에 키 없음) — 이 셋이 고치지 않고 통과하는 것이 「옛 run 바이트 그대로」의 증거다.
- Test: `export.rs` 모듈 테스트, `crates/verify/tests/exports_test.rs`·`exports_xlsx_test.rs`에 사례

**Interfaces:**
- Consumes: `ReportStep.failure_kinds` (Task 3), `setup_run::failure_word`, `monitor::check::collect_http_steps`, `csv_text`·`put_text`
- Produces(파일 모양 — 목업 그대로, **키 가진 스텝이 하나라도 있을 때만**):
  - CSV: 스텝 표(`*` 줄 포함) 뒤 빈 줄, 머리 `step_id,failure_kind,count`, 스텝 순서(`report.steps` 순)대로 그 스텝의 종류(건수 내림차순·같으면 낱말 오름차순)마다 한 줄. 키가 없고 `error_count > 0`인 스텝은 `<step_id>,not_recorded,`(건수 칸 비움). 0건 스텝은 줄 없음. 오류 0인 새 run이면 머리 줄만. 그 뒤 준비 묶음·응답 시간 기준 줄은 지금 그대로. `step_id`는 `csv_text`를 거친다.
  - XLSX 시트 `FailureKinds`: 머리 `step_id`·`name`·`failure_kind`·`label`·`count`, 줄 순서는 CSV와 같다. `name` = 시나리오의 그 스텝 이름(`collect_http_steps`로 id → name, 못 읽으면 빈 칸), `label` = `failure_word(kind)`(`not_recorded` 줄은 「기록 없음」), `count` = 숫자 칸(`not_recorded` 줄은 빈 칸). 글자 칸은 모두 `put_text`.
  - verify: CSV 묶음 이름 `BUNDLE_FAILURE_KINDS = "실패 종류 묶음"`, XLSX `BUNDLE_X_FAILURE_KINDS = "실패 종류 시트"`. CSV에선 둘째 이후 블록 중 머리 첫 두 칸이 `step_id`·`failure_kind`인 블록(스텝 표도 `step_id`로 시작하므로 두 칸으로 가른다). 기다림 = 리포트에 키 가진 스텝이 있으면 묶음·시트 있음, 없으면 없음(있으면 불일치). 열쇠 = (`step_id`, `failure_kind`) 쌍, 맞대는 칸 = `count`(허용 폭 없음) — `not_recorded` 줄도 **기다리는 줄**(빈 건수 칸)로 만들어 빠지면 불일치. `name`·`label`은 맞대지 않는다(`Setup` 시트의 `name`과 같다 — 라벨 정확성은 컨트롤러 골든이 본다). 머리 칸도 맞댄 칸으로 센다 → 오류 0 run에서도 `cells > 0`. 리포트의 스텝이 `MAX_REPORT_STEPS`를 넘거나 `failure_kinds`가 객체·없음이 아닌 꼴이면 줄 없는 불일치 한 줄. 기다리지 않은 줄은 `EXTRA_ROWS` 규칙. 파일 글자는 `clip_text`(crates/verify/CLAUDE.md).

- [ ] **Step 1: 실패하는 테스트**
  - export `csv_appends_failure_kind_block_sorted`: 스텝 둘(`{"body_check":196,"http_status":12}`, `{"timeout":20,"status_assert":14,"connect_refused":11,"extract":9,"blank_var":3}`) + 오류 0 스텝(`{}`) → 목업의 줄과 바이트 같음(스텝 id만 다름). `csv_not_recorded_rows_only_for_steps_with_errors`(키 있는 스텝 하나 + 키 없는 오류 스텝 + 키 없는 0 오류 스텝). `csv_kinds_block_header_only_when_no_errors`. `csv_no_kinds_block_without_any_key`. `csv_kinds_block_before_setup_block`. `csv_kinds_step_id_guarded`(`=cmd` 머리 step_id가 `csv_text` 꼴로).
  - export `xlsx_failure_kinds_sheet_after_steps`: 시트 이름 순서 `Summary`,`Steps`,`FailureKinds`,…; 줄 값·형(숫자 칸)·`label` 「본문 검사 실패」·`not_recorded` 줄의 `count` 빈 칸. `xlsx_no_failure_kinds_sheet_without_any_key`.
  - verify `exports_test`: 맞는 파일 → 일치 · 건수 하나 바꾼 파일 → 불일치 · 묶음을 지운 파일 → 불일치 · `not_recorded` 줄을 지운 파일 → 불일치 · 리포트에 없는 (스텝, 종류) 줄 → 불일치 · 키 없는 리포트 + 묶음 없는 파일 → 묶음 항목 없음(옛 run). `exports_xlsx_test`: 같은 갈래 + 시트 목록 묶음에 `FailureKinds`.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller --lib export::` · `cargo test -p handicap-verify`.
- [ ] **Step 3: 구현** — 위 Interfaces. 정렬 함수 하나를 CSV·XLSX가 같이 쓴다.
- [ ] **Step 4: 확인** — `cargo test -p handicap-controller`(`tests/measurement_truth_test.rs` 짧은 판이 실제 run의 새 묶음·시트를 맞대어 통과 · `tests/old_run_bytes_test.rs`가 고정 파일 갱신 없이 통과 · `export_fixture`를 같이 쓰는 비교 내보내기 테스트 `measurement_truth_test.rs:762`·`:857`·`:922`(칸 수 `:785`–`:788`)가 **고치지 않고** 통과 — 움직이면 실패 종류가 비교 경로로 샌 것이다(spec R7)) · `cargo test -p handicap-verify` · `VERIFY_SAMPLE_OUT=<스크래치 폴더> cargo test -p handicap-verify --test report_test -- --ignored`(보고서 표본이 깨지지 않음) 통과.
- [ ] **Step 5: 커밋** `feat: CSV·XLSX 스텝별 실패 종류 + 측정 검증이 맞댐 (A2)`

### Task 5: 화면 — 리포트 스텝 표(안 A)

**Files:**
- Create: `ui/src/report/failureKinds.ts`
- Modify: `ui/src/components/report/StepStatsTable.tsx`, `ui/src/i18n/ko.ts`(`ko.report.failureKinds` 새 묶음)
- Test: `ui/src/report/__tests__/failureKinds.test.ts`(새), `ui/src/components/report/__tests__/StepStatsTable.failureKinds.test.tsx`(새)

**Interfaces:**
- Consumes: UI `ReportStep.failure_kinds` (Task 3), `errorKindLabel`
- Produces:
  - `export type FailureKindPart = { kind: string; label: string; count: number };`
  - `export function stepFailureKinds(step: Pick<ReportStep, "failure_kinds">): FailureKindPart[] | null` — 키 없음 → `null`; 있으면 0건 뺀 목록(건수 내림차순·같으면 `kind` 오름차순), `label = errorKindLabel(kind)`.
  - `export function kindsUnrecorded(steps: ReadonlyArray<Pick<ReportStep, "failure_kinds" | "error_count">>): boolean` — `error_count > 0`이고 키 없는 스텝이 하나라도 있으면 참.
  - `ko.report.failureKinds = { listLabel: (step: string) => \`${step} 실패 종류\`, unrecorded: "이 run에는 스텝별 실패 종류 기록이 없습니다 — 실패 종류를 기록하기 전 버전에서 돌린 run이거나, 옛 버전 부하기가 섞였습니다. 오류 수는 그대로 맞습니다." }`

- [ ] **Step 1: 실패하는 테스트**
  - `failureKinds.test.ts`: 정렬(같은 건수 둘은 낱말 순) · 0건 뺌 · 키 없음 → `null` · `{}` → `[]` · `other_os_10054` 라벨 「기타 (운영체제 오류 10054)」 · `kindsUnrecorded`(오류 0 스텝의 키 없음은 거짓).
  - `StepStatsTable.failureKinds.test.tsx`: 목업 안 A의 스텝 셋 → 「주문 조회」 행의 `aria-label="주문 조회 실패 종류"` 목록이 「본문 검사 실패 196」·「상태 코드 400 이상 12」 순 · 오류 0 행엔 목록 없음 · 극단값 행의 `12,345,678`(쉼표) · 키 없는 스텝(오류 208) → 표 아래 `ko.report.failureKinds.unrecorded` 한 줄, 목록 없음 · 「메서드」 머리·메서드 칸·요청·오류 수·p 칸에 `whitespace-nowrap` 클래스 · 접힌 상태의 스텝 이름 칸 `min-w-[8rem]`, URL 칸 `min-w-[12rem]`(펼친 상태는 지금의 `NAME_WRAP`·`URL_WRAP` 그대로) · 행에 `align-top`.
- [ ] **Step 2: RED 확인** — `cd ui && pnpm test failureKinds`.
- [ ] **Step 3: 구현** — 목업 안 A의 마크업·클래스 그대로(시각 기준): 오류 칸 = `<div class="whitespace-nowrap tabular-nums">{error_count}</div>` + 목록 `<ul class="mt-0.5 space-y-0.5 text-xs text-slate-600">`, 항목 `<li class="whitespace-nowrap">{label} <span class="tabular-nums font-semibold text-red-700">{count.toLocaleString("en-US")}</span></li>`. 반복 분리 줄(└)·「모든 스텝」 줄에는 목록을 달지 않는다. 「기록 없음」 줄 `<p class="mt-2 text-xs text-slate-500">`(표 아래, 60초 안내 앞).
- [ ] **Step 4: 확인** — `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 목업 대조(working-rules §4 — 화면이 처음 그려진 직후)** — 워크트리 바이너리로 컨트롤러를 띄우고(`cargo build -p handicap-worker -p handicap-controller`, `just ui-build`), 본문 검사 실패·500이 섞인 짧은 run 하나의 리포트를 1400px·360px로 찍어 목업 안 A와 나란히 본다. 줄 수 측정(목업 확인 때와 같은 방법 — 칸 글자의 `Range.getClientRects()` 줄 수): 메서드·숫자·종류 줄 모두 1줄. 다르면 이 task 안에서 고친다.
- [ ] **Step 6: 커밋** `feat(ui): 리포트 스텝 표에 스텝별 실패 종류 (A2 안 A)`

### Task 6: 인쇄 — 단계 표 이름 아래 한 줄(안 ①)

**Files:**
- Modify: `ui/src/print/stepTable.ts`(`StepRow` `:157`에 `kinds: FailureKindPart[] | null`, `StepTableModel`에 `kindsUnrecorded: boolean`), `ui/src/print/components/StepCodeTable.tsx`(`StepRowView` 이름 칸, `:116`–`:121`), `ui/src/print/components/TableNotes.tsx`(`KindsUnrecordedNote`), `ui/src/print/buildPrintDoc.ts`(`notes:unreadable`이 들어가는 두 자리 `:414`·`:510` 옆에 `notes:kindsUnrecorded`), `ui/src/print/PrintDocument.tsx`(`case "notes:kindsUnrecorded"`; 측정 시트가 atom id를 나열하면 거기도 — `grep -rn 'notes:unreadable' ui/src`로 모든 자리), `ui/src/print/print.css`(`.p-root .p-kinds`), `ui/src/i18n/ko.ts`(`ko.print.columns`에 `kindsLead: "실패 종류: "`, `kindsSep: " · "`, `kindsUnrecorded: "이 run에는 스텝별 실패 종류 기록이 없습니다."`)
- Test: `ui/src/print/__tests__/stepTable.failureKinds.test.ts`(새), `ui/src/print/__tests__/PrintDocument.test.tsx`(사례 추가), `ui/src/print/__tests__/buildPrintDoc.test.ts`(atom 목록 `:362` 근처)
- 컴파일만(`StepRow.kinds`·`StepTableModel.kindsUnrecorded`를 필수 칸으로 두므로 `tsc -b`가 가리키는 리터럴 — `pnpm test`는 못 잡는다): `ui/src/print/__tests__/stepStatus.test.ts`(`model()` 도우미 `:416` 근처), `speedFixtures.ts`, `stepTable.test.ts`, `sentences.test.ts`, `statsTable.test.ts`, `chartModel.test.ts`, `passedLatency.test.tsx`, `StepCodeTable.noSamples.test.tsx` 및 `pnpm build`가 더 가리키는 곳. 비교 인쇄(`ui/src/print/compare/runModel.ts:44`)는 칸을 받기만 하고 그리지 않는다.
- 스냅숏: `ui/src/print/__tests__/__snapshots__/paged-standard.html`·`paged-summary.html` — `pagedShell.test.tsx` 픽스처 스텝은 오류가 있고 키가 없어 `notes:kindsUnrecorded` 한 줄이 생긴다. **의도한 변화**: `pnpm test -u`로 갱신하고 diff가 그 줄(과 그 줄로 밀린 쪽 나눔)뿐인지 읽어 커밋 메시지에 적는다.

**Interfaces:**
- Consumes: `stepFailureKinds`·`kindsUnrecorded` (Task 5)

- [ ] **Step 1: 실패하는 테스트** — 모델: 오류 있는 스텝 `kinds`가 정렬된 목록 · 오류 0 스텝 `kinds: []` · 키 없는 스텝 `null` · `kindsUnrecorded`. 렌더: 오류 있는 행의 첫 칸에 `.p-kinds` 「실패 종류: 본문 검사 실패 196 · 상태 코드 400 이상 12」(건수는 `<b>`, `fmtCount` 쉼표) · 오류 0 행엔 없음 · `kindsUnrecorded`면 표준판·요약판 둘 다 `notes:kindsUnrecorded` atom.
- [ ] **Step 2: RED 확인** — `cd ui && pnpm test stepTable.failureKinds PrintDocument buildPrintDoc`.
- [ ] **Step 3: 구현** — 목업 인쇄 안 ①의 CSS 그대로: `.p-root .p-kinds { font-size: 7.5pt; color: #334155; margin-top: 0.6mm; }`, `.p-root .p-kinds b { font-weight: 600; color: #b91c1c; }`. 줄은 `p-name`·`p-req` 다음 `div`. 행 높이는 기존 측정(`MEASURE_IDS.rowId`)이 잰다.
- [ ] **Step 4: 확인** — `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** `feat(ui): 인쇄 단계 표에 스텝별 실패 종류 한 줄 (A2 안 ①)`

### Task 7: 측정·라이브 검증 (코드 변경 없음 — 결과는 finish-slice가 build-log에)

- [ ] **Step 1: 리포트 비용·DB 크기** — `cargo test -p handicap-controller --release --test failure_kinds_cost_test -- --ignored --nocapture` 결과 세 꼴의 `build_report` 시간·DB 바이트를 아래 표에 채운다(working-rules §10).

  | 비용 | 무엇에 비례 | 예상 | STOP 선(넘으면 멈춰 사용자 보고) |
  |---|---|---|---|
  | 엔진 창 기록 | 실패한 요청 수(성공 경로는 0 — 빈 맵, 할당 없음) | 실패 1건당 `HashMap` 갱신 1회 | `/perf-ab` 오류 섞인 시나리오가 잡음 범위 밖 |
  | 와이어 | 창 수 × 그 창의 종류 수 | 빈 맵 = 칸 머리 몇 바이트 | — (DB 줄과 같은 꼴) |
  | DB 크기 | run 길이 × 스텝 수(행마다 `{}` 2바이트 이상) | (b)/(a) ≤ +3% · (c)/(a) ≤ +10% | (b) > +5% 또는 (c) > +15% |
  | 리포트 만들기 | 행 수(`{}`는 파싱 없이 지나감) + 실패 있는 행 수 × 종류 수 | (b)/(a) ≤ +5% · (c)/(a) ≤ +15% | (b) > +10% 또는 (c) > +25% |

  낱말 수 상한 64(받기에서 넘으면 NULL)가 행당 크기를 최대 64 × 38바이트 = 2,432바이트(+중괄호 2)로 묶는다(가장 긴 낱말 `"other_os_99999":` 17자 + u64 최대 20자리 + 쉼표 1). 최악(행마다 종류 22개 ≈ 1KB)은 실제 run에서 나오지 않는 꼴이라 STOP 선의 기준으로 삼지 않고 숫자만 함께 적는다(같은 테스트에 (d) 꼴로 넣는다).
- [ ] **Step 2: 요청당 CPU** — `/perf-ab master`(본문 줄 없는 시나리오 · 오류 섞인 시나리오): 잡음 범위 안이어야 한다(넘으면 STOP·보고).
- [ ] **Step 3: 측정 검증** — `just verify-measurement`(전체 판, 새 두 묶음 포함 모두 일치) · `just verify-print`(인쇄 숫자 — 새 줄이 기존 검사를 깨지 않음).
- [ ] **Step 4: 라이브 검증 표**(`/live-verify`, 워크트리 바이너리 — 먼저 `cargo build -p handicap-worker -p handicap-controller`):

  | US | 절차 | 통과 신호 |
  |---|---|---|
  | US1 | 응답기가 `{"code":"0000"}`·`{"code":"0001"}`·`{"code":"E1001"}`을 1:1:1로 주고 가끔 500을 주는 run(검사 `one_of` `["0000","0001"]`) | 리포트 스텝 표의 「본문 검사 실패」 = 응답기 기록의 E1001 수, 「상태 코드 400 이상」 = 500 수, 합 = 오류 수. CSV 묶음·XLSX `FailureKinds` 시트·인쇄 보고서 `.p-kinds` 줄이 같은 숫자 |
  | 옛 run | master 바이너리 부하기(옛 와이어)로 같은 run을 풀 모드에서 | 화면·인쇄에 「기록 없음」 한 줄, CSV·XLSX에 `not_recorded`, 오류 수는 그대로 |
  | 여러 부하기 | open-loop run(`target_rps` + `worker_count: 2` — closed-loop엔 `worker_count`가 막힌다, `api/runs.rs:358`) | 스텝 합 = 두 부하기 합, 리포트 합 = 오류 수 |
  | 유지 구간 | 유지 구간을 준 run, 기준 바꾸기 | 기준마다 종류 합 = 그 기준의 오류 수 |

  극단값: 종류 열 가지·천만 단위 건수·긴 스텝 이름 스텝(손으로 만든 run 행 또는 리포트 JSON 대역)을 1400px·360px 화면과 인쇄 표준판·요약판에서 — 줄 수 측정(메서드·숫자·종류 줄 1줄), 넘침(`scrollWidth > clientWidth`는 가로 스크롤 칸만), 인쇄 쪽 넘침 없음.
- [ ] **Step 5: 보안 표면** — `finish-slice` §0 grep을 돌려 `security-reviewer` 대상인지 확인(부하기 입력을 DB에 쓰는 새 칸 — 허용 목록 거르기·JSON 크기).

---

## 청구 장부 (plan이 기대는 사실과 그 명령 — 디스패치 전 다시 돌린다)

| 사실 | 명령 |
|---|---|
| 창 기록 자리 = runner의 `record_not_sent` `:869`·`record` `:907` 둘(엔진 src 밖 호출 없음). worker 테스트의 `StepWindow::record` 호출 `lib.rs:1499`·`:1514`·`:1627`도 Task 1에서 낱말로 | `grep -rn '\.record(\|\.record_not_sent(' crates/engine/src crates/worker/src crates/controller/src --include='*.rs'` 후 히스토그램·카운터·monitor 줄 제외 |
| `StepWindow` `:182`, `record` `:215`·`:326`, `record_not_sent` `:236`·`:349` | `grep -n 'pub struct StepWindow\|pub fn record\b\|pub fn record(\|pub fn record_not_sent' crates/engine/src/aggregator.rs` |
| `run_section` 매핑 `:365`–`:374`, `is_section_failure_kind`가 `other_os_<n>` 받음 `:279`–`:283` | `grep -n 'ErrorClass::\|fn is_section_failure_kind' -A4 crates/engine/src/section.rs` |
| `StepWindow {` 리터럴 = worker 테스트 넷 | `grep -rn 'StepWindow {' crates --include='*.rs'` |
| `MetricWindow` 마지막 칸 9 | `grep -n 'message MetricWindow' -A14 crates/proto/proto/coordinator.proto` |
| `MetricWindow {` 리터럴 13곳, 그중 `..Default::default()`로 끝나는 것은 `worker/src/lib.rs:1644` 하나 — 나머지 12곳(Task 2 목록)은 칸을 다 적는다 | `grep -rn 'MetricWindow {' crates --include='*.rs'` 후 **각 리터럴의 닫는 `}` 직전 줄**을 읽는다(줄 창 grep은 `status_counts: Default::default()`·바깥 `MetricBatch`의 Default에 속는다) — 최종 판정은 컴파일러 |
| migration 다음 번호 0036 | `/new-migration` 1)의 스캔 명령 |
| `MetricRow {` 41곳·`WindowWithHdr {` 44곳(구조체 정의 제외) | `grep -rn 'MetricRow {' crates --include='*.rs' \| grep -v 'Body\|Loop\|Group\|Phase\|pub struct' \| wc -l` · `grep -rn 'WindowWithHdr {' crates --include='*.rs' \| grep -v 'pub struct' \| wc -l` |
| `ReportStep {` 줄 12곳(함수 머리·`..s.clone()` 갱신 `report.rs:1548` 포함 — 실제로 고칠 곳은 컴파일러가 정한다) | `grep -rn 'ReportStep {' crates --include='*.rs' \| grep -v 'pub struct' \| wc -l` |
| `ReportStepSchema`가 `.strict()` | `grep -n 'export const ReportStepSchema' -A25 ui/src/api/schemas.ts` |
| verify가 모르는 CSV 블록·시트를 불일치로 냄 | `grep -n 'unknown.extend\|모르는 시트' crates/verify/src/exports.rs crates/verify/src/exports_xlsx.rs` |
| `failure_word` = 화면 라벨(골든 공유) | `grep -rln 'setup_failure_words' ui/src crates` |
| `collect_http_steps` 재귀 | `grep -n 'pub(crate) fn collect_http_steps' -A15 crates/controller/src/monitor/check.rs` |
| 인쇄 검사기는 이름을 `.p-name`으로만 읽음 | `grep -n 'nameText\|p-name' scripts/verify-print/src/*.mjs` |
| `notes:unreadable` 자리 | `grep -rn 'notes:unreadable' ui/src` |
| 게이트의 짧은 측정 검증이 내보내기 묶음 이름 목록을 정확히 고정하고 묶음마다 `cells > 0` | `grep -n 'let want\|cells.is_some_and' crates/controller/tests/measurement_truth_test.rs` |
| 옛 run CSV·XLSX 고정 파일 | `grep -n 'report.csv\|xlsx.txt' crates/controller/tests/old_run_bytes_test.rs` |
| `csv_text` `:286`·`put_text` `:789` | `grep -n 'fn csv_text\|fn put_text' crates/controller/src/export.rs` |
| `worker_count` > 1은 open-loop만 | `grep -n 'worker_count는 open-loop' crates/controller/src/api/runs.rs` |
| `sanitize_failure_kinds`는 0건을 남김(그래서 창 칸엔 새 함수) | `grep -n 'fn sanitize_failure_kinds' -A8 crates/controller/src/grpc/coordinator.rs` |
| 인쇄 스냅숏 둘 | `ls ui/src/print/__tests__/__snapshots__/` |
| `other_os_` 낱말은 1–5자리(`other_os_1`–`other_os_99999`) | `grep -n 'fn is_other_os_wire' -A7 crates/engine/src/error_kind.rs` |

REVIEW-GATE: APPROVED
