# 현장 보고 1–4번 — 리포트의 어긋난 원인·숫자·문구 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 서버가 무너졌거나 일찍 끝난 도착률 run의 리포트가 한 가지 원인, 같은 시간대의 목표와 실제, 실제로 돈 시간, 한계 구간을 말한다.

**Architecture:** 실제 시간은 UI 함수 하나로 모은다(Task 1). 모자란 양과 원인은 컨트롤러가 리포트를 만들 때 초별 합계로 다시 셈하고 계단 판정을 우선한다(Task 2–4). 한계 구간은 `stair.rs`의 순수 함수 하나가 정하고 리포트와 실행 중 요약이 함께 쓴다(Task 5–7). DB 스키마·proto·워커·엔진은 그대로다.

**Tech Stack:** Rust(axum, sqlx, serde, csv, rust_xlsxwriter), TypeScript, React, Zod, vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-25-field-report-1-4-design.md`(R1–R20, 문구 §4 T1–T9, 확인 §5)

**목업(시각 기준):** `docs/superpowers/mockups/2026-12-25-field-report-1-4.html` — 요약 카드는 안 A.

REVIEW-GATE: APPROVED

## Global Constraints

- 문구의 정본은 spec §4다. 디스패처는 spec의 「사용자 스토리 (US)」 블록과 §4 표를 한 번 뽑아 모든 brief에 붙이고 "byte-exact"라고 적는다. 각 task 제목에 적힌 R·C 항목의 전문(R10은 표까지)과 §3 머리의 용어 줄도 spec에서 뽑아 그 brief에 붙인다. 이 plan의 요약과 spec이 다르면 spec이 맞다. 화면·인쇄의 글은 `ui/src/i18n/ko.ts`에만 둔다.
- 도착률이 고정된 run(`target_rps`)과 닫힌 루프 run의 리포트 JSON은 바이트까지 같다(R19). `crates/controller/tests/testdata/old_run/*.json`은 바뀌면 안 된다.
- 엔진·워커·proto·DB 스키마를 고치지 않는다(R20). 정지 시점과 조건도 그대로다.
- 서버가 값이 없는 새 칸은 키를 뺀다(`skip_serializing_if`), Zod는 `.optional()`. 단 `limit.above`·`limit.slot_target`은 `null`을 싣고 Zod는 `.nullable()`. `StairHeadlineSchema`·`StopInfoSchema`는 `.strict()`라 Rust 칸과 같은 커밋에서 더한다.
- 현장 서비스의 처리 한계 수치를 코드·테스트·커밋 메시지에 쓰지 않는다. 테스트 숫자는 이 plan과 spec의 것만 쓴다.
- `ui/src`·`crates/*/src`는 테스트를 먼저 고친다(`tdd-guard`). 결함을 변호하는 주석을 달지 않는다(working-rules §7). 화면 단언은 글자를 리터럴로 적는다(`ko.*`를 기대값으로 쓰지 않는다).
- 「되돌려 확인」 = 고친 줄을 고의로 되돌려 RED → 원복 GREEN, 보고에 두 출력을 적는다.
- 줄번호는 `d39dccb9`의 값이다. 각 task가 `grep -n`으로 다시 확정한다.
- task마다 커밋 하나, 단일 FOREGROUND 호출(600000ms), `| tail` 금지, `--no-verify` 금지. UI를 고친 task는 커밋 전에 `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build`. Rust를 고친 task는 `cargo build -p handicap-worker` 뒤 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run -p handicap-controller -p handicap-verify --features handicap-controller/in-process`. 커밋 뒤 `git log -1 --oneline`.

## Review Focus

1. 부하가 시작되기 전에 중단된 run(시작 시각 없음)을 열 때 — 「0s」·「0.0」과 계획 시간이 보이고 음수나 `NaN`이 없다(Task 1).
2. 옛 부하기가 섞여 초별 기록이 모자란 곡선 run — 숫자를 지어내지 않고 「보낸 비율」은 「—」, 인사이트는 일반 안내다(Task 3·4).
3. 백만 번 중 한 번만 못 보낸 run — 「100%」가 아니라 「99.9%」다(Task 4).
4. 첫 계단으로 올리는 중 바로 자동 정지한 run — 「마지막 정상 —」 같은 빈 값 없이 「보다 아래」로 읽힌다(Task 6·7).
5. 이 기능 전에 저장된 자동 정지 기록(`first_bad_step` 없음) — 리포트가 그대로 열리고, 다시 셀 수 없으면 「포화 의심」이다(Task 5·6).

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `ui/src/runs/runDuration.ts` (새로) | run의 실행 시간과 평균 RPS 글 — 머리 카드·목록·정렬이 함께 씀 |
| `crates/controller/src/insights.rs` | 새 칸 둘, 초별 합계로 셈하기, 계단이 설명한 원인으로 바꾸기 |
| `crates/controller/src/store/open_loop.rs` | 「모든 부하기가 초별로 셌는가」 함수와 부하기 이름 조회 |
| `crates/controller/src/stair.rs` | `band_at`, 기준을 넘은 초 다시 세기, 즉시 정지를 판정에 반영하는 순수 함수, `StairLimit` |
| `crates/controller/src/auto_stop.rs`·`stair_monitor.rs`·`stair_live.rs` | 연속이 시작된 초 기억, 정지 기록에 싣기, 실행 중 요약 |
| `crates/controller/src/export.rs`·`crates/verify/src/exports_insights.rs` | 인사이트 23칸, 계단 첫 줄·둘째 줄 |
| `ui/src/components/report/**`·`ui/src/print/**` | 인사이트·요약 카드·계단 글·곡선 바탕·인쇄 지표 |

---

## 덩어리 1 — 실제 시간 (US3)

### Task 1: 실행 시간과 평균 RPS를 실제로 돈 시간으로 (R15–R18)

**Files:**
- Create: `ui/src/runs/runDuration.ts`, `ui/src/runs/__tests__/runDuration.test.ts`
- Modify: `ui/src/pages/RunDetailPage.tsx`(`durationSeconds`·`rps` 196–198, 카드 389–404, `ProfileLoadLines` 500), `ui/src/pages/ScenarioRunsPage.tsx:477`, `ui/src/runs/runFilterSort.ts:157`, `ui/src/i18n/ko.ts`(`runDetail`)
- Test: `ui/src/pages/__tests__/RunDetailPage.test.tsx`, `ui/src/pages/__tests__/ScenarioRunsPage.test.tsx`, `ui/src/runs/__tests__/runFilterSort.test.ts`

**Interfaces:**
- Consumes: `TERMINAL_STATUSES`(`ui/src/runs/runStatus.ts`), `profileDurationSeconds`(`ui/src/api/runPrefill.ts`), `Run`(`ui/src/api/schemas.ts`)
- Produces:

```ts
type TimedRun = Pick<Run, "status" | "started_at" | "ended_at" | "profile">;
/** planned = 「설정 N s」로 덧붙일 계획 시간. 덧붙이지 않으면 null. */
export function runDuration(run: TimedRun): { seconds: number; planned: number | null };
/** 머리 카드의 평균 RPS 글(소수 1자리). */
export function runAvgRpsText(run: TimedRun, requests: number, nowMs: number): string;
```

- [ ] **Step 1: 실패하는 단위 테스트를 쓴다** — `runDuration.test.ts`, 계획 시간 100초 프로필(`duration_seconds: 100`) 기준 표 테스트

| 상태 | started_at | ended_at | `runDuration` |
|---|---|---|---|
| completed | 1_000 | 83_508 | `{ seconds: 82, planned: 100 }` |
| aborted | 1_000 | 31_000 | `{ seconds: 30, planned: 100 }` |
| failed | 1_000 | 500 | `{ seconds: 0, planned: 100 }` |
| completed | 1_000 | 101_000 | `{ seconds: 100, planned: null }` |
| completed | 1_000 | 100_001 | `{ seconds: 99, planned: null }`(999 ms 짧음) |
| completed | 1_000 | 100_000 | `{ seconds: 99, planned: 100 }`(1,000 ms 짧음) |
| aborted | null | 5_000 | `{ seconds: 0, planned: 100 }` |
| aborted | null | null | `{ seconds: 0, planned: 100 }` |
| completed | 1_000 | null | `{ seconds: 100, planned: null }` |
| running | 1_000 | null | `{ seconds: 100, planned: null }` |
| pending | null | null | `{ seconds: 100, planned: null }` |

```ts
it("평균 RPS는 서버와 같은 순서로 셈한다", () => {
  expect(runAvgRpsText(ended(0, 179_872), 16_863, 0)).toBe("93.8"); // 초로 먼저 나누면 93.7
  expect(runAvgRpsText(ended(0, 20_000), 167, 0)).toBe("8.3"); // Math.round면 8.4
});
it("실행 중이면 지금까지의 시간, 시작 전이면 0.0", () => {
  expect(runAvgRpsText(running(10_000), 500, 20_000)).toBe("50.0");
  expect(runAvgRpsText(running(10_000), 500, 10_000)).toBe("0.0");
  expect(runAvgRpsText(running(10_000), 500, 9_000)).toBe("0.0");
  expect(runAvgRpsText(abortedBeforeStart(5_000), 0, 0)).toBe("0.0");
});
it("끝 시각만 없으면 계획 시간으로 나눈다", () => {
  expect(runAvgRpsText(completedWithoutEnd(1_000), 1_000, 0)).toBe("10.0");
});
```

`ended`·`running`·`abortedBeforeStart`·`completedWithoutEnd`는 이 파일 안의 fixture 함수로, 계획 100초 run을 돌려준다.

- [ ] **Step 2: 실패를 확인한다** — `pnpm --dir ui test runDuration` → 모듈이 없어 FAIL
- [ ] **Step 3: `runDuration.ts`를 만든다** — 끝난 run은 `TERMINAL_STATUSES`로 가른다. 끝난 run에서 시작 시각이 없으면 끝 시각을 보지 않고 0초다. `planned`를 붙이는 조건은 `계획 × 1000 − ms >= 1000`.
- [ ] **Step 4: 단위 테스트 통과를 확인한다**
- [ ] **Step 5: 화면 테스트를 쓴다**
  - `RunDetailPage.test.tsx`: 자동 정지 run(계획 100초, 82,508 ms, 창 합계 2,371건)의 머리 카드 「실행 시간」이 「82s」와 「설정 100s」, 「평균 RPS」가 「28.7」. 끝까지 돈 run에는 「설정」으로 시작하는 글이 없다. 프로필 줄 `duration = 100s`는 계획 시간 그대로다. 상승·버림이 있는 run의 「전체 구간」 표지는 그대로 있다.
  - `ScenarioRunsPage.test.tsx`: 같은 run의 줄이 「82s」와 「/ 설정 100s」. 실행 중인 줄은 「100s」와 「경과」 그대로.
  - `runFilterSort.test.ts`: 계획 100초·실제 30초 run과 계획 60초·실제 60초 run을 `duration` 내림차순으로 놓으면 60초 run이 먼저.
- [ ] **Step 6: 실패를 확인하고 화면을 고친다** — `ko.runDetail.plannedDuration: (s: number) => \`설정 ${s}s\``. 머리 카드는 값 아래 `text-xs font-normal text-slate-500` 한 줄, 목록은 값 뒤 `ml-1 text-xs text-slate-500`에 「/ 」를 앞에 붙인다. `RunDetailPage`의 `ProfileLoadLines`에는 `profileDurationSeconds(r.profile)`를 넘긴다. `now`는 화면에 이미 있는 값을 쓴다.
- [ ] **Step 7: 옛 값을 기대하던 기존 단언을 고친다** — 실패한 테스트마다 fixture의 시작·끝 시각에서 새 값을 셈해 고치고, 보고에 「파일:줄 — 옛 값 → 새 값」을 적는다. `print/conditions.ts`·`print/compare/fairness.ts`·`profileSummary.ts`의 테스트가 깨지면 구현이 틀린 것이다(R18).
- [ ] **Step 8: 되돌려 확인** — `runAvgRpsText`를 `Math.round(x * 10) / 10`으로 바꾸면 8.35 단언이, `runFilterSort`를 계획 시간으로 되돌리면 정렬 단언이 RED.
- [ ] **Step 9: UI 게이트를 돌리고 커밋한다** — `fix(ui): 실행 시간과 평균 RPS를 실제로 돈 시간으로 보임 (field-report-1-4)`

---

## 덩어리 2 — 원인과 모자란 양 (US1·US2)

### Task 2: 인사이트에 새 칸 둘과 내보내기 23칸 (R9)

값을 채우는 일은 Task 3이다. 이 task 뒤에도 실제 리포트의 새 칸은 늘 비어 있다.

**Files:**
- Modify: `crates/controller/src/insights.rs`(`Insight` 11–79, `Insight::new`), `crates/controller/src/export.rs`(`INSIGHT_COLUMNS` 267, `insight_csv_cells`, `write_insight_xlsx_row`), `crates/controller/src/validity.rs:350–370`(테스트 리터럴), `crates/verify/src/exports_insights.rs`(`INSIGHT_COLUMNS`, `KINDS`, 「21」이라고 적은 주석 24·157), `ui/src/api/schemas.ts`(`InsightSchema`)
- Test: `crates/controller/src/export.rs`(머리줄 3943·4123), `crates/controller/tests/export_routes_test.rs:581`, `crates/controller/tests/measurement_truth_test.rs:686`, `crates/verify/tests/exports_test.rs:1295`, `crates/verify/tests/exports_insights_test.rs:9·618`, `crates/verify/tests/exports_compare_test.rs:869`
- 모든 칸을 적은 `Insight` 리터럴: `crates/controller/src/export.rs:3905`, `validity.rs:350`
- 칸 수에서 나온 단언(왼쪽은 지금 값, 오른쪽은 21 → 23, run_id가 붙는 비교는 22 → 24로 셈한 값). 주석의 식도 함께 고친다:

| 파일 | 줄 | 지금 → 새 값 |
|---|---|---|
| `crates/controller/src/export.rs` | 3977·3989·3994·4038, 3982–3983 | 21 → 23, 마지막 이름 `measured_seconds` → `sent_ratio` |
| 같은 파일(줄 끝 쉼표) | 4090 | `",14,2500,18,60"` → `",14,2500,18,60,,"` |
| 같은 파일(줄 끝 쉼표) | 4092 | `warning` 뒤 쉼표 19개 → 21개 |
| `crates/controller/tests/measurement_truth_test.rs` | 744·745·1541·1542 | 21 × 4 = 84 → 23 × 4 = 92 |
| 같은 파일 | 881·882·1246·1247 | 22 × 5 = 110 → 24 × 5 = 120 |
| `crates/verify/tests/exports_insights_test.rs` | 27·111·155·243·380·613 | 21 → 23 |
| 같은 파일 | 314 | 22 → 24 |
| 같은 파일 | 96·335·430·456 | 63 → 69 |
| 같은 파일 | 563·761·793·833·1111 | 74 → 80, 29 → 31, 46 → 50, 70 → 76, 32 → 34 |
| 같은 파일 | 728·1065·1079 | 88 → 96 |
| `crates/verify/tests/exports_xlsx_test.rs` | 704 | 42 → 46 |
| `crates/verify/tests/exports_compare_xlsx_test.rs` | 1406·1407·1411 | 44 → 48 |

- 바꾸지 않는 21: `exports_test.rs:585`, `exports_insights_test.rs:323·329`. 세부 줄 상한 `EXTRA_ROWS`(20)에 나머지 한 줄을 더한 수다. `export.rs:4047`의 이름 목록도 바꾸지 않는다(17–20번째 칸만 본다).
- Fixture: `crates/controller/tests/testdata/old_run/`의 인사이트 CSV와 XLSX 글자 파일

**Interfaces:**
- Produces: `Insight { attempted_per_sec: Option<f64>, sent_ratio: Option<f64> }` — 구조체의 맨 뒤, 이 순서, 둘 다 `skip_serializing_if`. 내보내기 칸 이름도 `attempted_per_sec`, `sent_ratio`이고 22·23번째다.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — 위 머리줄 글자마다 `,attempted_per_sec,sent_ratio`를 끝에 붙인다. 값이 있는 인사이트 하나(`attempted_per_sec: Some(287.25)`, `sent_ratio: Some(0.75)`)를 CSV와 XLSX로 내보내 22번째 칸 `287.25`, 23번째 칸 `0.75`를 단언하고, 값이 없는 인사이트에서는 두 칸이 비었음을 단언한다. `measurement_truth_test.rs:686`의 모든 칸을 채운 인사이트에도 두 값을 넣는다. `exports_insights_test.rs`에는 두 칸의 값이 리포트와 다르면 불일치로 세는 사례를 넣는다. 칸 수 단언은 위 표의 값으로 고친다. 실행한 값이 표와 다르면 붙여 넣지 말고 식을 다시 셈해 보고한다.
- [ ] **Step 2: 실패를 확인한다** — `cargo nextest run -p handicap-controller -p handicap-verify insight`
- [ ] **Step 3: 칸을 더한다** — 두 `INSIGHT_COLUMNS`는 `[&str; 23]`, `KINDS`는 끝에 `Kind::Float` 둘. XLSX는 `c(21)`·`c(22)`. Zod는 `z.number().optional()` 둘.
- [ ] **Step 4: 옛 run 고정 파일을 다시 쓴다** — `UPDATE_OLD_RUN_FIXTURES=1 cargo nextest run -p handicap-controller --test old_run_bytes_test`(파일을 쓴 뒤 일부러 FAIL로 끝난다), 그다음 변수 없이 다시 돌려 통과. `git diff --stat crates/controller/tests/testdata/old_run`에 `*insights.csv`와 `*.xlsx.txt`만 있어야 한다. `.json`이나 `report.csv`가 있으면 멈추고 보고한다. 바뀐 줄은 인사이트 머리줄과 인사이트 줄뿐이어야 하고, 머리줄에 두 이름이 붙은 것 말고 다른 값은 그대로여야 한다.
- [ ] **Step 5: 게이트(Rust·UI)를 돌리고 커밋한다** — `feat(controller): 인사이트에 시도한 도착률과 보낸 비율 칸을 더함 (field-report-1-4)`

### Task 3: 초별 합계로 셈하고 계단 판정을 우선하기 (R1, R4–R6, R19)

**Files:**
- Modify: `crates/controller/src/insights.rs`, `crates/controller/src/report.rs`(1770–1845, 1956–1975), `crates/controller/src/store/open_loop.rs`, `crates/controller/src/store/runs.rs`(`Profile`), `crates/controller/src/api/runs.rs`(2443–2492, 2541–2547)
- Test: 위 파일의 인라인 테스트, `crates/controller/tests/report_test.rs`, `crates/controller/tests/open_loop_totals_test.rs`

**Interfaces:**
- Consumes: Task 2의 두 칸, `refine_saturation_stall`(그대로)
- Produces:

```rust
// insights.rs
/// 목표가 변하는 run의 포화 인사이트 숫자를 초별 합계로 채운다(간헐 멈춤 판정 포함).
/// 초별 못 보낸 수의 합이 `dropped`와 다르면 숫자를 모두 비우고 원인은 그대로 둔다.
pub fn fill_changing_target(insights: &mut [Insight], totals: &[OpenLoopTotal], dropped: u64, max_in_flight: Option<u32>);
/// 계단 결과가 못 보낸 요청을 모두 설명하면 원인 `slots`를 `sut`으로 바꾸고 권장값을 비운다.
pub fn prefer_stair_cause(insights: &mut [Insight]);
// store/open_loop.rs
pub fn all_workers_counted<'a>(metric_workers: impl IntoIterator<Item = &'a str>, counted: &HashSet<&str>) -> bool;
pub async fn open_loop_workers(db: &Db, run_id: &str) -> sqlx::Result<Vec<String>>; // SELECT DISTINCT worker_id
// store/runs.rs, impl Profile
/// 요청별 목표이거나, `target_rps` 없이 비어 있지 않은 `stages`가 있다.
pub fn has_changing_target(&self) -> bool;
```

`build_report`의 인자는 늘리지 않는다. R5 ②(초별로 세지 않은 부하기가 있음)이면 `api/runs.rs`가 `build_report`에 빈 초별 합계를 넘긴다 — 합 0이 `dropped`와 달라 R5 ①과 같은 갈래로 간다. `request_mix_report`에는 지금처럼 비우지 않은 합계를 넘긴다.

- [ ] **Step 1: `insights.rs`에 실패하는 테스트를 쓴다**

```rust
/// 60초 동안 0→200, 60초 유지, M 50, 반복 0.5초(초당 100이 한계). 정수로 만든 초별 목표의 합은 18,000.
fn ramp_hold_totals() -> Vec<OpenLoopTotal> {
    let target = |s: i64| if s < 60 { 200 * (s + 1) * (s + 1) / 120 - 200 * s * s / 120 } else { 200 };
    let mut prev = 0;
    (0..120)
        .map(|s| {
            let launched = target(s).min(100);
            let in_flight = launched / 2;
            let completed = launched + prev - in_flight;
            prev = in_flight;
            OpenLoopTotal { ts_second: 1_000 + s, launched, completed, dropped: target(s) - launched }
        })
        .collect()
}

#[test]
fn changing_target_numbers_come_from_drop_seconds() {
    let mut v = [slots_insight()];
    v[0].target_per_sec = Some(200.0);
    fill_changing_target(&mut v, &ramp_hold_totals(), 7_500, Some(50));
    assert_eq!(v[0].cause.as_deref(), Some("slots"));
    assert_eq!(v[0].drop_seconds, Some(90));
    assert_eq!(v[0].attempted_per_sec, Some(16_500.0 / 90.0));
    assert_eq!(v[0].achieved_per_sec, Some(100.0));
    assert_eq!(v[0].recommended, Some(100.0));
    assert_eq!(v[0].sent_ratio, Some(10_500.0 / 18_000.0));
}
```

  같은 fixture로 다음도 각각 테스트한다:
  - `changing_target_unknown_when_totals_disagree`: `dropped` 7,501이거나 합계가 `&[]`이면 `attempted_per_sec`·`achieved_per_sec`·`drop_seconds`·`sent_ratio`·`recommended`가 모두 `None`, 원인 `slots`·`count`·`target_per_sec`는 그대로. 간헐 멈춤 fixture(`refine_saturation_stall`의 기존 테스트가 쓰는 것)에 틀린 `dropped`를 주어도 `stall`이 되지 않는다.
  - `changing_target_sut_has_numbers_without_recommendation`: 원인 `sut`이면 네 숫자는 있고 `recommended`는 `None`.
  - `changing_target_stall_keeps_its_fields`: 간헐 멈춤 fixture면 원인 `stall`, `recommended` `None`, `typical_in_flight`·`measured_seconds`가 지금 값, 새 숫자 둘은 있음.
  - `changing_target_recommendation_is_capped`: 못 보낸 초의 시작이 0이면 `recommended` 10,000.
  - `prefer_stair_cause_only_replaces_slots`: `slots` → `sut`·권장 없음, `sut`·`stall`은 그대로.

- [ ] **Step 2: 실패를 확인하고 두 함수를 만든다** — `fill_changing_target`은 합이 맞을 때 `refine_saturation_stall`을 먼저 부르고 숫자를 채운다. 권장 식과 1–10,000 자르기는 `derive_insights`의 것을 함수로 뽑아 함께 쓴다(고정 도착률 결과가 그대로여야 한다). 합은 음수를 0으로 보고 포화 덧셈으로 한다.
- [ ] **Step 3: `report.rs`에 실패하는 테스트를 쓴다**
  - `build_report_sizing_uses_stages_peak`(6637)와 `build_report_sizing_uses_request_mix_snapshot`(6600)은 초별 합계가 없으므로 `target_per_sec`·원인은 그대로, `achieved_per_sec`·`recommended`는 `None`으로 고친다.
  - 새 `build_report_curve_uses_seconds`와 `build_report_request_mix_uses_seconds`: 곡선 run과 요청별 목표 run에 `(launched 100, dropped 100)`인 초 셋과 `(launched 50, dropped 0)`인 초 하나, `run.dropped` 300, `M` 100을 주면 시도 200, 시작 100, `drop_seconds` 3, 보낸 비율 `350.0 / 650.0`. 곡선의 최고 목표가 200이면 권장 200.
  - 새 `ramp_run_steady_basis_adopts_blank_numbers`(F19): 「도착률 고정 + 상승」 run에서 유지 구간의 버림을 다시 셀 수 없고 넘긴 합계가 비었으면, 유지 구간 리포트의 포화 인사이트는 원인만 있고 숫자 다섯이 없다. 기존 2690–2790의 fixture를 쓴다.
  - 계단 모듈의 새 `stair_explained_drops_blame_the_server`: 계단 0·1 정상, 계단 2에서 무너져 못 보낸 요청이 모두 거기서 난 즉시 정지 run(`Fx::full`)에서 `stair.dropped_explained`가 참이고 인사이트 원인 `sut`, `recommended` `None`, 유효성 등급은 고치기 전과 같다. 무너진 계단은 5xx 없이 오류만 나고 p95가 평평해야 한다 — 아니면 `sut_stress`가 먼저 걸려 원인이 처음부터 `sut`이고 테스트가 공허하다. 그래서 `prefer_stair_cause`를 부르기 전에는 이 단언이 RED인지 본다. 정상 계단에서 못 보낸 run은 원인 `slots`와 권장값이 남는다.
- [ ] **Step 4: `report.rs`를 배선한다** — 새 갈래 조건은 `open.is_none() && insight_target.is_some() && (mix가 있음 || run.profile.has_changing_target())`. 이 갈래에서는 `refine_saturation_stall` 대신 `fill_changing_target`을 부른다. `prefer_stair_cause`는 `build_stair_report` 뒤, `derive_validity` 앞에서 `dropped_explained`가 참일 때 부른다. 시점 옮기기(`onset_second`)와 `adopt_whole_saturation`의 차례는 그대로다.
- [ ] **Step 5: 읽는 쪽의 실패하는 테스트를 쓴다**(`report_test.rs`, HTTP로 리포트를 받음)
  - 계단이 아닌 곡선 run에 메트릭 행 부하기 `w1`·`w2`, 초별 행은 `w1`만 있고 합이 `runs.dropped`와 같을 때: 다섯 숫자의 키가 없고 원인은 있다. `w2`의 초별 행을 더하면 숫자가 나온다.
  - 같은 모양의 고정 도착률 run은 두 경우의 인사이트 JSON이 서로 같다.
  - 기존 `report_endpoint_marks_stall_for_stair_run`은 고치지 않고 통과한다. 실패하면 fixture의 부하기 이름이나 합이 어긋난 것인지 확인해 보고한다.
- [ ] **Step 6: `api/runs.rs`를 배선한다** — `recountable`(2546)을 `all_workers_counted`로 바꾸고, `needs_open_loop_totals(..) && has_changing_target()`인 run에서만 ②를 셈한다. 계단·유지 구간 run은 이미 읽은 행의 부하기를, 나머지는 `open_loop_workers`를 쓴다. 메트릭 부하기는 `worker_spans(&rows)`의 키다. 지금은 첫 `build`(2491) 뒤에 셈하므로(2506) 앞으로 옮긴다.
- [ ] **Step 7: 되돌려 확인** — `prefer_stair_cause` 호출을 빼면 Step 3의 계단 테스트가, ②의 빈 합계를 원래 합계로 바꾸면 Step 5가 RED.
- [ ] **Step 8: 옛 run 고정 파일이 그대로인지 확인한다** — `cargo nextest run -p handicap-controller --test old_run_bytes_test`(변수 없이) 통과.
- [ ] **Step 9: Rust 게이트를 돌리고 커밋한다** — `fix(controller): 목표가 변하는 run의 모자란 양을 같은 시간대로 셈하고 계단 판정을 우선함 (field-report-1-4)`

### Task 4: 인사이트 문구와 「보낸 비율」 카드 (R2, R3, R7, R8, C4, C5)

**Files:**
- Modify: `ui/src/components/report/InsightPanel.tsx`, `ui/src/components/report/openLoopRates.ts`, `ui/src/components/report/Summary.tsx`, `ui/src/components/report/ReportView.tsx:353·367`, `ui/src/i18n/ko.ts`(`saturation`, `report.card*`)
- Test: `ui/src/components/report/__tests__/InsightPanel.test.tsx`·`openLoopRates.test.ts`·`Summary.test.tsx`·`ReportView.test.tsx`, `ui/src/components/run/__tests__/SlotSizingHelper.test.tsx`

**Interfaces:**
- Consumes: Zod `Insight.attempted_per_sec`·`sent_ratio`(Task 2), `errorRateText`(`stair/stairFormat.ts` — `floorPct1`로 내리고 0보다 큰데 0.0%면 `<0.1%`)
- Produces:

```ts
export type OpenLoopRates = { target: number; curve: boolean; achieved: number | null; /** curve일 때만 글, 아니면 null */ sent: string | null };
export function openLoopRates(profile: unknown, dropped: number, durationSeconds: number, insights: Insight[],
  run: { status: string; requests: number }, basis?: ReportBasis, mix?: ReportRequestMix): OpenLoopRates | null;
// InsightPanel Props에 추가
stairExplainsDropped?: boolean;
```

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `openLoopRates.test.ts`(곡선 run): 못 보냄 0·`completed`·요청 1건 이상 → `"100%"`. 못 보냄 0·`aborted` → `"—"`. 못 보냄 0·`failed` → `"—"`. 못 보냄 0·`completed`·요청 0 → `"—"`. 못 보냄 783·`sent_ratio` `2371 / 3154` → `"75.1%"`. 못 보냄 1·`sent_ratio` 0.999999 → `"99.9%"`. `sent_ratio` 0.0004 → `"<0.1%"`. `sent_ratio` 0 → `"0.0%"`. 못 보냄 있음·`sent_ratio` 없음 → `"—"`. 못 보냄 있음·`aborted`·`sent_ratio` 0.5 → `"50.0%"`. 요청별 목표 run도 같은 규칙. 곡선이면 `achieved`는 늘 `null`. 고정 도착률과 유지 구간 기준은 `sent`가 `null`이고 `achieved`는 지금 값.
  - `Summary.test.tsx`: `curve: true`면 카드가 「목표 도착률(피크)」·「보낸 비율」·「드롭」이고 「달성 도착률」이 없다. 「보낸 비율」 칸에 「보내려던 반복 중 시작된 비율」이 값이 「—」일 때도 있다. 도움말은 T3 글자. 「드롭」은 「783」이고 괄호가 없다. 고정이면 카드 셋과 「783 (…%)」 꼴이 그대로다.
  - `InsightPanel.test.tsx`: ① 원인 `sut` + `stairExplainsDropped` → T1 전문, 「올려 다시 실행하세요」 없음 ② 원인 `sut`만 → 지금 글 ③ 원인 `slots` + 시도 183.33333·시작 100·`drop_seconds` 90·목표 200·권장 100 → 「다 보내지 못한 90초 동안 초당 평균 183.3회를 시작해야 했는데 100회만 시작됐어요(초당 ~83.3회 유실). 동시 실행 수(max_in_flight)가 부족한 것이니 최고 목표 200에 맞춰 최소 ~100(으)로 올려 다시 실행하세요.」 ④ 권장 10,000이면 뒤에 `slotsAtCap` 글 ⑤ 고정 도착률 글은 「올려 다시 실행하세요.」로 끝나고 「곡선 run은」이 없다 ⑥ 숫자가 없는 `slots`는 조치문 토글을 켰을 때만 일반 안내.
  - `ReportView.test.tsx`: `stair.dropped_explained`가 참인 리포트에서 T1이 보인다(prop 배선).
  - `SlotSizingHelper.test.tsx`: 원인 `sut`에 `achieved_per_sec` 91.5·`M` 150·스텝 p50 100이고 목표 20이면 스텝 시간으로 셈해 권장 2(R3).
- [ ] **Step 2: 실패를 확인한다** — `SlotSizingHelper` 단언은 이미 통과한다(코드를 바꾸지 않는 고정 테스트). 그 하나는 `sat?.cause === "slots"` 조건을 잠시 지워 RED가 되는지 확인하고 원복한다.
- [ ] **Step 3: 구현한다** — 새 글은 `ko.saturation.sutStair`, `ko.saturation.slotsCurve(seconds, attempted, achieved, lost, peak, rec)`, `ko.report.cardSentRatio`·`cardSentRatioHelp`·`cardSentRatioNote`. `ko.saturation.slots`에서 끝의 「(곡선 run은 최고 단계 기준·상한 추정)」을, `cardAchievedRateHelp`에서 「곡선 run은 포화 인사이트가 있을 때만 계산됩니다.」를 지운다. 작은 글은 값 아래 `text-xs text-slate-500`. 「보낸 비율」·「드롭」의 「전체 구간」 표지 조건은 지금 카드와 같다. `openLoopRates` 머리 주석의 달성 설명도 새 규칙으로 고친다.
- [ ] **Step 4: 옛 단언을 고친다** — `ReportView.test.tsx:376`(요청별 목표 run의 「달성 도착률」 카드 → 「보낸 비율」), `openLoopRates.test.ts:32·104`(곡선·요청별 목표의 `achieved` → `null`), 인자가 끼어든 `openLoopRates` 호출 전부. 결과 전체를 견주는 `toEqual`(14·30·56·64·65·68·82·87·102)과 `Summary.test.tsx`의 `openLoop={{…}}` 아홉 곳에는 `sent`를 더한다(고정과 유지 구간은 `null`). 고정 도착률과 유지 구간 단언의 값은 바뀌면 안 된다.
- [ ] **Step 5: 되돌려 확인** — `errorRateText`를 `floorPct`로 바꾸면 99.9% 단언이 RED.
- [ ] **Step 6: UI 게이트를 돌리고 커밋한다** — `fix(ui): 못 보낸 까닭과 보낸 비율을 같은 시간대의 값으로 말함 (field-report-1-4)`

---

## 덩어리 3 — 한계 구간 (US4)

**사용자 결정(2026-12-25):** R10 (라)를 받아들였다. 기준을 넘은 초가 앞 계단이 끝나기 전에 시작했거나 언제 시작했는지 모르면 「포화」로 확정하지 않고 「포화 의심」과 구간만 적는다. Task 5부터도 더 확인할 것 없이 진행한다.

### Task 5: 기준을 넘은 초의 연속이 시작된 계단을 정지 기록에 남기기 (R10-1의 새 기록)

**Files:**
- Modify: `crates/controller/src/auto_stop.rs`(`EmergencyHit`·`EmergencyTracker`·`StopInfo`), `crates/controller/src/stair_monitor.rs`(`band_of` 591, `emergency_info` 618, `saturation_info`), `crates/controller/src/stair.rs`, `ui/src/api/schemas.ts`(`StopInfoSchema`)
- Test: 위 Rust 파일의 인라인 테스트, `ui/src/api/__tests__/stairSchemas.test.ts`
- `StopInfo` 리터럴이 있는 곳을 모두 고친다: `grep -rn "StopInfo {" crates --include='*.rs'`

**Interfaces:**
- Produces:

```rust
// auto_stop.rs
EmergencyHit.first_bad_ts: i64            // 연속이 0에서 1이 된 초
#[serde(default, skip_serializing_if = "Option::is_none")]
StopInfo.first_bad_step: Option<u32>      // 가장 늦게 시작한 부하기 기준. saturation 정지는 None
// stair.rs
/// 초 `ts`의 시작이 `t0_ms` 기준 어느 계단·구간인가. t0 이전이면 계단 0 상승, 끝을 넘으면 마지막 계단.
pub(crate) fn band_at(cfg: &StairConfig, t0_ms: i64, ts: i64) -> (u32, BandKind);
```

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `auto_stop.rs` `streak_remembers_its_first_second`: 기준 3초, 최소 요청 5. 초 10 초과, 11 정상, 12 초과, 13 요청 2건(보류), 14 초과, 15 초과 → `first_bad_ts` 12, `last_bad_ts` 15. `reset()` 뒤 다시 채우면 새 첫 초.
  - `stair_monitor.rs`: `emergency_phase_and_step_from_earliest_t0`(2143)의 fixture로 ① 부하기 하나, 기준을 넘은 초 셋이 앞 계단 마지막 2초와 다음 계단 첫 초 → `decided_step` `k+1`, `first_bad_step` `Some(k)` ② 셋이 모두 다음 계단 → `Some(k+1)` ③ 부하기 둘, 시작이 2초 차이, 기준을 넘은 초가 이른 부하기의 `k+1` 첫 3초 → `decided_step` `k+1`, `first_bad_step` `Some(k)`.
  - `first_bad_step`이 없는 옛 기록 JSON이 `StopInfo`로 읽히고, `None`이면 직렬화한 JSON에 키가 없다(`contains_key`로 단언).
  - `stairSchemas.test.ts`: `first_bad_step`이 있는 기록과 없는 기록이 모두 통과한다.
- [ ] **Step 2: 실패를 확인하고 구현한다** — `band_of`의 몸통을 `band_at`으로 옮기고 감시는 그것을 부른다.
- [ ] **Step 3: 되돌려 확인** — `first_bad_step`을 정하는 「가장 늦은 t0」를 이른 쪽으로 바꾸면 ③이 RED.
- [ ] **Step 4: 게이트(Rust·UI)를 돌리고 커밋한다** — `feat(controller): 자동 정지 기록에 기준을 넘은 초가 시작된 계단을 남김 (field-report-1-4)`

### Task 6: 즉시 정지를 판정과 구간에 반영하기 (R10–R12, R10-1의 옛 기록, C1, C6)

**Files:**
- Modify: `crates/controller/src/stair.rs`(`StairHeadline`, `stair_headline` 867, `build_stair_report`), `crates/controller/src/stair_live.rs`(`build_live`), `crates/controller/src/export.rs:4217`(테스트의 `StairHeadline` 리터럴), `ui/src/api/schemas.ts`(`StairHeadlineSchema`)
- Test: `crates/controller/src/report.rs`의 `mod auto_stop`(8963), `stair_live.rs` 인라인, `ui/src/api/__tests__/stairSchemas.test.ts`

**Interfaces:**
- Consumes: `StopInfo.first_bad_step`, `EmergencyHit.first_bad_ts`, `band_at`(Task 5), `EmergencyTracker`
- Produces:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairLimit {
    pub above: Option<u32>, pub below: u32, pub stop_target: u32, pub stop_phase: BandKind,
    pub confirmed: bool, pub next: bool, pub slot_target: Option<u32>,
}
#[serde(default, skip_serializing_if = "Option::is_none")]
StairHeadline.limit: Option<StairLimit>
/// 저장된 초별 행을 감시와 같은 계수기로 다시 세어 연속이 시작된 계단을 구한다. 믿을 수 없으면 None.
pub(crate) fn recount_first_bad_step(cfg: &StairConfig, stop: &StopInfo, rows: &[WindowWithHdr], starts: &[WorkerStartRow]) -> Option<u32>;
/// R10 표. (가)면 `j`의 `k` 행과 머리글을 `Saturated`로, (나)·(다)면 머리글을 `Unconfirmed`로 바꾼다.
/// `j.saturation`은 바꾸지 않는다. `recount`는 (가)의 나머지 조건이 맞고 `first_bad_step`이 없을 때만 부른다.
pub(crate) fn apply_emergency_stop(j: &mut Judgement, targets: &[u32], stop: &StopInfo, recount: impl FnOnce() -> Option<u32>) -> Option<StairLimit>;
```

`stair_headline`은 `limit: Option<StairLimit>`을 더 받고, 있으면 `saturated_target = Some(limit.below)`, `through_target = None`, `first_fail_hint = false`다. `stop.phase`가 없으면 `apply_emergency_stop`은 `None`을 돌려주고 아무것도 바꾸지 않는다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**(`mod auto_stop`, 상승 1·유지 10·버림 0의 `c11`, 즉시 정지 기준 `{error_rate_pct: 30, p99_ms: 1000, consecutive_seconds: 3, min_requests: 5}`). 아래에서 「초과」는 fixture의 `bad(100)`, 정지 기록은 `rec(..)`에 `first_bad_step`과 구간을 줄 수 있게 넓힌 것이다.

| 이름 | 초별 모양과 기록 | 기대 |
|---|---|---|
| `stop_confirms_second_collapse` | 목표 100·200·300. 계단 0 정상, 1 전부 초과, 2 앞 3초 초과. `d` 2, 판정 1까지, 상승, `first_bad_step` 2 | 머리글 `Saturated`·200·마지막 정상 100, 행 `[Ok, Saturated, EmergencyStopped]`, 구간 `{100, 200, 300, Ramp, true, next true, None}` |
| `stop_continuing_from_failed_step_is_suspect` | 위와 같고 `first_bad_step` 1 | `Unconfirmed`·200, 행 1은 `Unconfirmed`, `confirmed`·`next` 거짓, 나머지 구간 같음 |
| `stop_after_slot_limited_step` | 계단 1은 완료 150·못 보냄 50·지연 정상, `d` 2, `first_bad_step` 2 | `Unconfirmed`·300, 구간 `{100, 300, 300, …, false, false, Some(200)}`, 행 1 `Unconfirmed` |
| `stop_after_ok_steps` | 계단 0·1 정상, `d` 2, 판정 1까지 | `Unconfirmed`·300·마지막 정상 200, `through_target` `None`, 구간 `{200, 300, 300, …}` |
| `stop_without_any_ok_step` | ① 목표 100·200, 계단 0 초과, `d` 1, `first_bad_step` 1 ② `d` 0, 판정 −1까지 | ① `Saturated`·100, `above` `None` ② `Unconfirmed`·100, `above` `None` |
| `stop_skipping_an_unmeasured_step` | 목표 넷, 계단 1 초과, `d` 3, 판정 1까지, `first_bad_step` 3 | `Saturated`·200, `next` 거짓 |
| `old_record_recounted_blip` | `first_bad_step` 없음. 계단 1의 마지막 2초와 계단 2의 첫 초만 초과 | `Unconfirmed`, `confirmed` 거짓 |
| `old_record_recounted_second_collapse` | `first_bad_step` 없음. 계단 1에서 초 13·15만 초과, 계단 2의 첫 3초 초과 | `Saturated`, `confirmed` 참 |
| `old_record_that_does_not_replay` | 바로 위에서 기록의 `seconds`만 4 | `Unconfirmed`, `confirmed` 거짓 |
| `staggered_workers_one_blip_is_suspect` | 부하기 a(T0)·b(T0+2초), `first_bad_step` 없음, 절대 초 1022·1023·1024에 둘 다 초과 | `d` 2, 머리글 `Unconfirmed`, `confirmed` 거짓 |
| `no_limit_outside_the_table` | `saturation` 정지, `d ≤ k`, `d ≤ l`, 정지 기록 없음 | `limit` `None`, JSON에 `limit` 키 없음, 머리글은 고치기 전과 같음 |

  재현 run 모양 하나도 넣는다: 목표 20·40·104·400, `d` 3, 계단 2가 p99로 실패, `first_bad_step` 3 → 104 확정, 구간 40~104.
  그리고 `stair.rs` 인라인 테스트 `recount_first_bad_step_matches_the_monitor`: Task 5의 감시 테스트 ①②③과 같은 초를 `WindowWithHdr` 행으로 만들어 같은 값이 나온다. `emergency`의 다섯 값(`seconds`·`max_p99_us`·`max_error_rate`·`error_hit`·`p99_hit`)과 `decided_step`을 하나씩 바꾼 여섯 경우, `starts`가 빈 경우, `cfg.auto_stop.emergency`가 없는 경우는 모두 `None`.
- [ ] **Step 2: 실행 중 요약의 실패하는 테스트를 쓴다**(`stair_live.rs`) — 도우미 `stop_info`는 `phase: None`이라 그대로 쓰면 아무것도 바뀌지 않는다. 테스트에서 `phase: Some(BandKind::Ramp)`와 `first_bad_step`을 준다. `jud("of", 3)`에 즉시 정지 `d` 2·판정 1까지. `first_bad_step` 2면 행 1이 `Saturated`, 1이면 `Unconfirmed`. 다른 행과 사유는 그대로.
- [ ] **Step 3: 실패를 확인하고 구현한다** — 리포트에서는 `judge` 뒤, `shown_states`를 만들기 전에 부른다. 옛 기록의 다시 세기에는 `rows` 전부와 `inp.starts`를 넘긴다. 다시 세기는 행을 `ts_second`로 모아 한 초씩: 건수·오류 합, `window_hist_per_window`로 고른 분포를 `merge_into`, 0.99 분위. 초의 범위 조건은 `in_range`와 같다(가장 이른 t0부터 가장 늦은 t0 + 전체 길이). 첫 `Some(hit)`에서 멈추고, `band_at(가장 이른 t0, last_bad_ts)`의 계단과 다섯 값이 기록과 모두 같을 때 `band_at(가장 늦은 t0, first_bad_ts)`의 계단을 돌려준다. 초마다 분포 하나만 든다. `build_live`는 정지 기록이 있으면 판정 사본에 같은 함수를 부르고(`recount`는 `|| None`) 그 상태를 쓴다. Zod `limit`은 `.strict()` 객체에 `.optional()`, `stop_phase`는 `z.enum(["ramp", "discard", "measure"])`.
- [ ] **Step 4: 옛 머리글을 기대하던 단언을 고친다** — `forced_boundary_skewed_t0_emergency`(이제 `Unconfirmed`·200·`through_target` 없음)와 `last_ok_target_after_forcing`(이제 `Unconfirmed`·300·마지막 정상 100). 그 밖의 테스트가 깨지면 고치기 전에 R10 표의 어느 줄인지 적어 보고한다. `testdata/stair_autostop_report_golden.json`은 `saturation` 정지라 바뀌지 않는다.
- [ ] **Step 5: 되돌려 확인** — `b > k` 조건을 빼면 `stop_continuing…`·`old_record_recounted_blip`·`staggered…`가 RED. 다시 세기의 「가장 늦은 t0」를 이른 쪽으로 바꾸면 `staggered…`와 다시 세기 테스트 ③이 RED.
- [ ] **Step 6: 게이트(Rust·UI)를 돌리고 커밋한다** — `feat(controller): 즉시 정지한 계단 run에 한계 구간을 싣고 두 번째 무너짐이면 포화로 확정함 (field-report-1-4)`

### Task 7: 계단 글·곡선·인쇄·내보내기 (R13, R14, T9)

**Files:**
- Modify: `crates/controller/src/export.rs`(`stair_headline_first`, `stair_headline_lines`), `ui/src/components/report/stair/stairFormat.ts`(`headlineParts`, `saturationStartStep`), `StairCurveChart.tsx`, `StairResultSection.tsx:20`, `ui/src/print/stairKpi.ts`, `ui/src/i18n/ko.ts`(`report.stair`, `print.stair`, 즉시 정지 감시 줄 2356)
- Test: `ui/src/components/run/__tests__/stairLive.test.ts`(330·340), `crates/controller/src/report.rs`(`export_text_golden` 8754), `testdata/stair_export_text_golden.json`, `stairExportParity.test.ts`, `StairCharts.test.tsx`, `StairResultSection.test.tsx`, `ui/src/print/__tests__/stairKpi.test.ts`·`stairPrint.test.tsx`

**Interfaces:**
- Consumes: `headline.limit`(Task 6). 갈래는 구간만 보고 가른다: `confirmed` → (가), `slot_target != null` → (나), `below !== stop_target` → (라), 나머지 → (다).
- Produces: `HeadlineLineKind`에 `"limit"`. `StairCurveChart`의 선택 prop `startIndex?: number`(있으면 그 행부터 붉은 바탕, 없으면 지금 규칙).

- [ ] **Step 1: 골든에 구간 변형을 더한다** — `export_text_golden`이 `"limit_variants": [{ "name", "headline", "lines" }]`를 낸다. 바탕은 지금의 골든 계단 run이고 `headline`만 바꾼다. TS 테스트는 파일의 `headline`을 읽어 바탕 run에 넣고 `exportLines`가 `lines`와 같은지 본다(변형을 두 언어에 따로 적지 않는다).

| name | 머리글 | 마지막 정상 | `limit` `{below, stop_target, stop_phase, next, slot_target}` |
|---|---|---|---|
| `confirmed_ramp` | saturated 200 | 100 | 200, 300, ramp, 참, null |
| `confirmed_measure` | saturated 200 | 100 | 200, 300, measure, 참, null |
| `confirmed_later_ramp` | saturated 200 | 100 | 200, 400, ramp, 거짓, null |
| `confirmed_later_discard_no_last` | saturated 200 | 없음 | 200, 400, discard, 거짓, null |
| `slot_ramp` | unconfirmed 300 | 100 | 300, 300, ramp, 거짓, 200 |
| `slot_measure_no_last` | unconfirmed 300 | 없음 | 300, 300, measure, 거짓, 200 |
| `first_ramp` | unconfirmed 300 | 200 | 300, 300, ramp, 거짓, null |
| `first_discard` | unconfirmed 300 | 200 | 300, 300, discard, 거짓, null |
| `first_no_last` | unconfirmed 100 | 없음 | 100, 100, ramp, 거짓, null |
| `continued_ramp` | unconfirmed 200 | 100 | 200, 300, ramp, 거짓, null |
| `continued_measure_no_last` | unconfirmed 200 | 없음 | 200, 300, measure, 거짓, null |

  Rust 테스트에는 `confirmed_ramp`·`first_ramp`·`continued_ramp`의 첫 두 줄을 글자 그대로 단언한다. 예: `confirmed_ramp` = 「포화 계단 200 iter/s · 마지막 정상 100 iter/s — 한계는 100~200 iter/s 사이」, 「다음 계단(300 iter/s)으로 올리는 중 정지 기준을 넘어 포화로 확정했습니다.」. `continued_ramp`의 둘째 줄 = 「200 iter/s 계단이 실패한 뒤 300 iter/s 계단으로 올리는 중 자동 정지했습니다. 두 번 따로 무너진 것인지 알 수 없어 포화로 확정하지 않았습니다.」
- [ ] **Step 2: 실패를 확인하고 두 언어의 글을 고친다** — 둘째 줄은 첫 줄 바로 뒤, 힌트·지연 상승 줄보다 앞이다. 계단 글의 목표 숫자는 지금처럼 쉼표가 없다. `STAIR_GOLDEN_UPDATE=1 cargo nextest run -p handicap-controller stair_export_text_matches_golden`으로 골든을 쓰고, `git diff testdata/stair_export_text_golden.json`에 새 묶음만 늘었는지 본다. 열한 변형의 글을 spec §4와 눈으로 맞춘다.
- [ ] **Step 3: 화면·인쇄의 실패하는 테스트를 쓴다**
  - `saturationStartStep`: (나)·(다)면 `emergency_stopped` 행, (가)·(라)면 `k` 행, `limit`이 없으면 지금과 같다.
  - `StairCharts.test.tsx`: `startIndex` 3이면 바탕이 행 3부터 시작하고, 없으면 지금 자리다. `StairResultSection`은 `limit`이 있을 때만 `saturationStartStep(stair)?.index`를 넘긴다.
  - `stairPrint.test.tsx`: (다)에서 `emergency_stopped` 행에 「▼ 포화 의심 시작」이 붙고, 요약본은 첫 줄에 구간이 있고 둘째 줄은 없다.
  - `stairKpi.test.ts`: T8의 네 갈래 — (가)는 지금 글, (나)·(다)와 (라)의 이름·값·설명·아래 글, 요약 문장의 정상 있음·없음. 인쇄의 숫자는 지금처럼 `en-US` 쉼표를 넣는다(목표 1,000,000 → 「한계는 40~1,000,000 iter/s 사이」).
  - `stairLive.test.ts:330·340`(T9): 끝이 「3초 연속) · 연속 초과 0초」, 「3초 연속) · 연속 초과 2초」.
- [ ] **Step 4: 구현하고 되돌려 확인한다** — `saturationStartStep`의 `emergency_stopped` 갈래를 빼면 인쇄 표시 테스트가 RED. `stair_headline_lines`의 둘째 줄을 맨 뒤로 옮기면 골든이 RED.
- [ ] **Step 5: 코드의 「나쁜 초」를 「기준을 넘은 초」로 바꾼다** — 주석과 테스트 메시지(`auto_stop.rs`·`stair_monitor.rs`·`report.rs`)다. `grep -rn "나쁜 초" crates ui/src`가 0건이어야 한다. 식별자(`bad_streak`·`first_bad_step`)는 그대로 둔다.
- [ ] **Step 6: 게이트(Rust·UI)를 돌리고 커밋한다** — `feat: 자동 정지한 계단 run의 첫 줄에 한계 구간을 적음 (field-report-1-4)`

### Task 8: 결정 기록

**Files:** Modify: `docs/adr/0046-open-loop-rate-unit-iterations-per-second.md`, `docs/adr/0059-stair-auto-stop-live-summary.md`, `crates/controller/CLAUDE.md`(포화 인사이트 줄, 인사이트 칸 수), `crates/verify/CLAUDE.md`(인사이트 칸 수 두 곳)

- [ ] **Step 1:** ADR-0046 끝에 「덧붙임 (field-report-1-4)」: 목표가 변하는 run은 못 보낸 초의 시작·시도로 셈한다, 합이 맞지 않거나 세지 않은 부하기가 있으면 비운다, 계단이 설명한 못 보낸 요청은 원인이 `sut`이다. 「곡선 run의 실측 점유시간은 … 상한 추정」 줄이 이 덧붙임으로 바뀌었다고 적는다.
- [ ] **Step 2:** ADR-0059 끝에 「덧붙임 (field-report-1-4)」: R10 표의 네 갈래, `first_bad_step`과 가장 늦은 부하기 기준, 옛 기록 다시 세기, 비용(C6).
- [ ] **Step 3:** `crates/controller/CLAUDE.md`의 「`load_gen_saturated` … cause는 셋」 줄과 `INSIGHT_COLUMNS: [&str;21]` 줄을 새 규칙과 23칸으로 고친다. `crates/verify/CLAUDE.md`의 「머리글 21칸」과 「칸 이름 21개」도 23으로 고친다.
- [ ] **Step 4: 커밋한다** — `docs: 못 보낸 까닭과 포화 확정 규칙을 ADR에 덧붙임 (field-report-1-4)`

## 구현 뒤 (파이프라인 4–6단계)

- 최종 리뷰 `handicap-reviewer`(초점: 인사이트 값을 읽는 다른 곳 — 유효성·칸 수 도우미·비교·검증 도구). 보안 표면은 `/finish-slice` §0 grep으로 정한다.
- 라이브 검증은 spec §5의 표 네 줄과 요청별 목표 run 한 번. 고정 도착률 run은 고치기 전 바이너리와 같은 DB 사본으로 리포트 JSON을 맞댄다. 이미 있는 재현 run의 DB 사본으로 옛 기록의 결과(104 확정, 40~400 의심, 75.1%)도 본다.
- 폭 390·1440에서 목표 1,000,000과 `<0.1%`의 겹침·잘림을 잰다.
- spec §6은 roadmap §B에, `achieved_per_sec`의 뜻이 바뀐 것과 인사이트 23칸은 릴리즈 노트 줄에 적는다.
