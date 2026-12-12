# 부하기 과부하 표시 조각 B (화면) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A2가 내는 부하기 상태 값을 화면에 보인다 — 실행 화면의 「부하기 상태」 띠(한 대·여러 대)와 리포트의 「부하기 상태」 절(경고·구간 표·초별 그림). 그 전에 초별 줄 조회를 부하기 한 대씩 읽게 고친다.

**Architecture:** 화면은 판정하지 않는다 — 서버가 준 `worker_health_live`·`worker_health`·초별 줄을 글자와 모양으로 옮길 뿐이다. 무엇을 보일지는 순수 함수(`liveView.ts`·`reportView.ts`·`format.ts`)가 정하고 컴포넌트는 그 결과를 그린다. 초별 줄 조회는 `worker_id`를 받아 그 부하기의 줄만 읽고, 같은 PC의 다른 부하기는 「초 → 부하기 CPU 합」만 흘려 읽어 판정 결과가 지금과 같게 한다.

**Tech Stack:** Rust(axum 0.8 · sqlx SQLite 스트리밍 `fetch`) · TypeScript/React(Zod · React Query · recharts · Tailwind)

**Spec:** `docs/superpowers/specs/2026-12-12-worker-overload-design.md` — 이 plan은 §5의 R25–R32와 roadmap §B133 (4) 첫 줄·(6)을 구현한다. US1·US2 = Task 4(한 대 띠), US4 = Task 5(여러 대)·Task 6(리포트의 「부하기」 칸), US3 = Task 6·7(리포트 절·초별 그림).

REVIEW-GATE: APPROVED

**시각 기준(둘 다 byte 단위로 따른다 — 「참고용」이 아니다):**
- `docs/superpowers/mockups/2026-12-12-worker-overload.html` — 실행 화면 안 A · 리포트 안 A(사용자 결정 2026-12-12)
- `docs/superpowers/mockups/2026-12-12-worker-overload-b.html` — 위 파일에 없는 화면(그 밖의 상태 · 여러 대 · 리포트의 그 밖의 모습 · 펼친 초별 그림 **안 A**, 사용자 결정 2026-12-12)

## 사용자 결정 (2026-12-12, 다시 묻지 않는다)

1. 자기 몫을 먼저 끝낸 부하기(`finished`): 상태 「실행을 마침」, 값 다섯 칸은 「—」. 「K대 과부하」에 세지 않는다.
2. 초별 줄 조회는 부하기 한 대씩(`worker_id` 필수). 값은 초 단위 그대로(묶어 줄이지 않는다).
3. 1–3초짜리 짧은 구간도 길이와 무관하게 같은 모양으로 보인다. 구간 표는 긴 순서 10곳 + 「나머지 N곳 보기」.
4. 구간 표·초별 그림의 초는 기준(`?basis=`)과 무관하게 실행 시작(첫 지표 초)부터 센다. 유지 구간 기준일 때만 안내 한 줄.
5. 펼친 초별 그림은 그림 셋(부하기 처리 지연 · CPU · 스왑)을 세로로.

## 이 plan이 spec에 더하거나 좁힌 것 (구현 뒤 roadmap §B에 「사용자 확인 대기」로 옮긴다)

1. 실행 중 응답에서 `worker_health_live` 키가 빠져도 띠를 지우지 않고 마지막으로 받은 값을 둔다(§B133 (1) 「읽기 실패는 삼킨다」의 해소). 한 번도 받지 못한 run은 띠가 없다.
2. 「값이 오지 않음」인 부하기도 값 칸은 「—」(목업 b ②).
3. 여러 대의 원인 문장은 「이 PC」를 「그 PC」로 바꾼 것 넷(목업에는 하나만 있다) — Task 2의 표.
4. 표의 짧은 원인 낱말 넷(목업에는 「다른 프로그램」 하나) — Task 2의 표.
5. 값의 글자 규칙(Task 2): 처리 지연은 내림(10ms 미만 소수 한 자리 · 1초 미만 정수 ms · 그 위는 초 소수 한 자리), CPU는 ‰ ÷ 10 **내림**(spec R31은 「소수 없이」만 — 895‰가 「90%」로 보이면 기준 90%와 어긋나 보여 내림으로 정함), 메모리·스왑은 GiB를 「GB」로 적고 내림 소수 한 자리(`.0`은 뗀다), 0.1GiB 미만은 MiB를 「MB」로.
6. 붉은 값(목업 `.kv.hot`): 처리 지연 ≥ 50ms · `other_programs`면 PC 전체 CPU · `load`면 부하기 CPU · `memory`면 스왑. 목업의 가짜 값(18ms가 붉음)과 다르다 — 실제 기준에 맞춘 것.
7. 리포트에서 `origin_ts`가 `null`이거나 `measured_seconds`가 0이면 「부하기 상태 값이 기록되지 않은 run」(§B133 (5)).
8. 초별 줄 조회가 `worker_id` 없이 오면 400, 그 run의 구성원이 아닌 `worker_id`면 404. 응답 모양(`origin_ts` + `workers` 배열)은 그대로이고 `workers`에는 그 한 대만 든다.
9. 호스트 이름을 저장할 때 제어·방향 제어 글자를 `U+FFFD`로 바꾼다(§B133 (4) 셋째 — `monitor::config::replace_forbidden`).
10. **하지 않는 것**(§B133 (4)의 나머지 둘 — roadmap §B에 그대로 남긴다): ① 실행 중 읽기의 시간 위쪽 한도 — 넣으면 시계가 앞선 다른 PC의 부하기가 늘 「기다리는 중」으로 보인다(지금은 정상으로 보인다). 받을 때 이미 컨트롤러 시계에서 86,400초 넘게 벗어난 초를 버린다. ② 폴링마다 `count_hot_seconds`가 모든 줄을 훑는 것 — R23 실측 18.6–18.8ms로 기준 50ms 안.
11. 여러 대 띠의 머리를 일곱 갈래로 나눴다(Task 3) — 목업에 없는 셋: 모두 실행을 마침 「부하기가 모두 실행을 마쳤습니다」 · 정상과 그 밖의 상태가 섞임 「부하기 N대 가운데 K대 정상」 · 정상이 없고 섞임 「부하기 N대」. 과부하와 「값이 오지 않음」이 함께면 두 문장을 모두 보인다. 「정상」 낱말은 모든 부하기가 정상일 때만.
12. 리포트에 판정할 초가 없는 까닭을 둘로 가른다 — 지표 창이 없으면 목업의 「요청을 보낸 시간이 없어 판정할 초가 없습니다.」, 창은 있는데 그 안의 상태 값이 없으면 「요청을 보낸 시간 안에 받은 부하기 상태 값이 없습니다.」. 리포트 `state: none`은 모든 부하기가 옛 버전일 때만 「옛 버전 부하기」라고 말한다(새 부하기가 값을 못 보낸 run은 위 둘 가운데 하나).
13. 초별 그림의 과부하 바탕은 그림마다 600개를 넘지 않게 붙어 보이는 것끼리 합친다(Task 7 — 값은 묶지 않는다. 600초 이하인 run은 합치지 않는다).
14. 목업과 다른 작은 곳: 옛 부하기 표지는 spec R28대로 「측정하지 않음(옛 버전 부하기)」(목업 b는 「측정하지 않음」) · 「부하기 처리 지연」 곁의 도움말은 목업에 없다 · 경고의 `role="status"`는 머리 문장에만. · 스왑 그림의 단위는 최대값이 1GiB 아래면 MB(목업은 GB만).
15. 리포트 경고의 길이·측정 시간은 `durationText`로 적는다(「34초」·「5분」) — 목업의 「실행 시간 300초의 11%」·「측정한 600초의 11%」와 글자가 다르다(8시간 run에서 「28,800초」보다 읽기 쉽다).
16. 리포트 절은 목업의 흰 카드 테두리(`.sec`) 없이 이웃 절과 같은 `PageSection`으로 그린다(실제 리포트의 절은 카드가 아니다).
17. 인쇄 보고서·비교 화면·내보내기에는 싣지 않는다(spec §3).

## Global Constraints

- 엔진(`crates/engine`)·워커(`crates/worker`)·proto·마이그레이션은 한 줄도 바꾸지 않는다. 판정 규칙·상수(`crates/controller/src/worker_health.rs`의 `CPU_SATURATED_PERMILLE` 등)도 바꾸지 않는다.
- 화면은 판정하지 않는다: 과부하 여부·원인·구간은 서버 값만 쓴다. 화면이 아는 기준값은 그림의 기준선과 붉은 값에 쓰는 둘뿐이고(`STALL_US = 50_000` · `CPU_SATURATED_PERMILLE = 900`), `testdata/worker_health_constants.json` 한 파일을 Rust 테스트와 UI 테스트가 함께 읽어 맞춘다.
- 화면 문구는 모두 `ui/src/i18n/ko.ts`의 `ko.workerHealth`를 거친다(ADR-0035). 「밀렸다」류 금지, 「처리 지연」 앞에는 늘 「부하기」(`docs/dev/working-rules.md` §8). 번역투 명사구 금지.
- 호스트 이름은 React 글자 노드와 `title` 속성으로만 그린다(`dangerouslySetInnerHTML` 금지).
- 없는 값(`null`)은 「—」. 0이나 빈칸으로 그리지 않는다.
- 값·기대값은 정확하게 — 「≈」·「약」 금지(§10-1). 실측 전에는 알 수 없는 값은 이 plan이 「무엇을 재서 어떤 기준으로」를 적어 둔 곳(Task 1 Step 7 · Task 8)에서만 정한다.
- 결함을 변호하는 주석 금지(§7). 놀라운 동작이 남으면 고치거나, 못 고치면 멈춰 보고한다.
- `tdd-guard`: 각 task의 첫 편집은 테스트다. `ui/src`를 건드리는 task(2–7)는 UI 테스트 스텝이 먼저다.
- UI 게이트: `pnpm --dir ui lint` → `pnpm --dir ui test` → `pnpm --dir ui build`(셋 다, 각각 단독 호출).
- 커밋: `git commit -F <메시지 파일>` 단독 호출(파이프·`&&`·`;` 금지), `--no-verify` 금지, 커밋 전 `git diff --cached --name-only`. cargo 영향 커밋(Task 1)은 수 분 — FOREGROUND 한 번(timeout 600000ms), 그동안 다른 cargo 금지, 커밋 전에 `cargo build -p handicap-worker`. 배경으로 옮겨지면 다른 cargo를 돌리지 말고 기다렸다가 `git log -1`로 확인한다. 메시지 끝 줄은 그 세션의 attribution 지시가 주는 줄 그대로. 커밋 제목 꼴: `feat(worker-overload): … (worker-overload B)`.
- 프로세스를 죽일 때는 **띄우며 적어 둔 pid만**(`pkill`·`killall`·`kill $(lsof …)` 금지).
- 코드 파일은 Edit 도구로 고친다(python으로 소스를 고치지 않는다).

## Review Focus

이 화면을 쓰는 사람이 만날 법한데 spec이 따로 말하지 않은 입력 — 각 줄의 테스트는 적힌 task에 있다.

1. **실행 중 한 번 키가 빠진 응답** — 띠가 깜박이며 사라지면 안 된다(마지막 값 유지). → Task 4 `keeps last value when key is missing once`
2. **값 일부가 `null`인 부하기**(`sysinfo`가 못 읽음) — 「0%」·`NaN`이 아니라 「—」, 나머지 값은 그대로. → Task 2 `null은 —`, Task 4 `null 값이 섞인 띠`
3. **255자 호스트 이름 · 방향 제어 글자가 든 이름** — 표가 넘치거나 줄이 뒤집히지 않는다(칸에서 자르고 `title`로 전체). → Task 1 `hostname_forbidden_chars_replaced`, Task 5 `긴 호스트 이름`·`태그처럼 생긴 이름도 글자로만`, Task 8 실측
4. **초별 줄 조회 실패 · 판정받은 줄이 0인 부하기** — 빈 그림이나 멈춘 화면이 아니라 이유 한 줄. → Task 7 `조회 실패`·`줄이 없는 부하기`
5. **측정한 초 0 · 1초짜리 구간 · 1%에 못 미치는 비율** — 「NaN%」·「42초 – 42초」·「0%」가 아니다. → Task 2 `pctText`·`intervalText`, Task 6 `measured_seconds 0`

## File Structure

| 파일 | 맡은 일 |
|---|---|
| `crates/controller/src/worker_health.rs` | `add_sibling_cpu` · `build_worker_seconds`(한 대 판정) 추가, `build_seconds`는 테스트 모듈로 |
| `crates/controller/src/store/worker_health.rs` | `health_seconds_of` · `for_each_proc_cpu`(흘려 읽기) |
| `crates/controller/src/api/worker_health.rs` | `seconds` 핸들러를 `worker_id` 한 대로 |
| `crates/controller/src/grpc/coordinator/worker_health.rs` | 호스트 이름 금지 글자 바꾸기 |
| `crates/controller/tests/worker_health_seconds_alloc_test.rs` (새) | 한 대 조회의 최대 메모리 |
| `testdata/worker_health_constants.json` (새) | 화면이 아는 두 기준값 |
| `ui/src/api/schemas.ts` · `client.ts` · `hooks.ts` | 초별 줄 Zod · 조회 · 훅 |
| `ui/src/i18n/ko.ts` | `ko.workerHealth` |
| `ui/src/components/workerHealth/format.ts` (새) | 값 → 글자(순수) |
| `ui/src/components/workerHealth/liveView.ts` (새) | 실행 중 응답 → 띠가 보일 것(순수) |
| `ui/src/components/workerHealth/WorkerHealthStrip.tsx` (새) | 실행 화면 띠 |
| `ui/src/components/workerHealth/WorkerHealthTable.tsx` (새) | 「부하기별 상태」 표 |
| `ui/src/components/workerHealth/reportView.ts` (새) | 리포트 `worker_health` → 절이 보일 것(순수) |
| `ui/src/components/workerHealth/WorkerHealthSection.tsx` (새) | 리포트 절 + 구간 표 |
| `ui/src/components/workerHealth/secondsSeries.ts` (새) | 초별 줄 → 그림 점·과부하 띠(순수) |
| `ui/src/components/workerHealth/SecondsCharts.tsx` (새) | 펼친 초별 그림 |
| `ui/src/pages/RunDetailPage.tsx` · `ui/src/components/report/ReportView.tsx` | 마운트 두 곳 |

리포트 절은 `ReportView`에만 마운트된다(`grep -rn '<ReportView' ui/src --include=*.tsx | grep -v __tests__` → `ui/src/pages/RunDetailPage.tsx` 한 줄, 2026-12-12). 띠도 `RunDetailPage` 한 곳이다.

---

### Task 1: 초별 줄 조회를 부하기 한 대씩 (컨트롤러)

**Files:**
- Modify: `crates/controller/src/worker_health.rs` (`build_seconds` 곁 — `grep -n 'pub fn build_seconds' crates/controller/src/worker_health.rs`)
- Modify: `crates/controller/src/store/worker_health.rs` (`health_seconds` 곁)
- Modify: `crates/controller/src/api/worker_health.rs` (`seconds`)
- Modify: `crates/controller/src/grpc/coordinator/worker_health.rs` (`cut_chars` 호출 자리)
- Modify: `crates/controller/tests/worker_health_api_test.rs` (`seconds_*` 테스트 셋)
- Create: `crates/controller/tests/worker_health_seconds_alloc_test.rs`
- Create: `testdata/worker_health_constants.json`

**Interfaces:**
- Produces (HTTP): `GET /api/runs/{id}/worker-health/seconds?worker_id=<id>` → 200 `{"origin_ts": i64|null, "workers": [WorkerSeconds]}`(길이 1, 모양은 `testdata/worker_health_seconds.json` 그대로) · `worker_id` 없음 400 · run 없음 404 · 그 run의 구성원 아님 404.
- Produces (Rust):
  - `pub fn add_sibling_cpu(sum: &mut HashMap<i64, i64>, ts_second: i64, proc_cpu_permille: i64)` — 0..=1000으로 자른 뒤 `saturating_add`.
  - `pub fn bundle_siblings(workers: &[RunWorkerRow], target: usize) -> Vec<usize>` — `bundle_index`로 `target`과 같은 묶음이고 `reports_health`인 다른 부하기의 자리(오름차순). 핸들러와 동등성 테스트가 함께 부른다.
  - `pub fn build_worker_seconds(target: WorkerRows, sibling_cpu: &HashMap<i64, i64>, origin_ts: Option<i64>, end_ts: Option<i64>) -> WorkerSeconds`
  - `pub async fn health_seconds_of(db: &Db, run_id: &str, worker_id: &str, end_ts: Option<i64>) -> sqlx::Result<Vec<HealthSecondRow>>` — `ts_second` 오름차순, `end_ts`가 있으면 그 초까지.
  - `pub async fn for_each_proc_cpu(db: &Db, run_id: &str, worker_id: &str, end_ts: Option<i64>, f: impl FnMut(i64, i64)) -> sqlx::Result<()>` — `proc_cpu_permille`이 있는 줄만, 모아 두지 않고 하나씩.
- `testdata/worker_health_constants.json`: `{"cpu_saturated_permille":900,"stall_us":50000}`

- [ ] **Step 1: 한 대 판정이 전체 판정과 같다는 테스트를 쓴다** — `worker_health.rs`의 `mod tests`

`build_seconds`(지금의 전체 판정)를 정답으로 쓴다. 입력은 부하기 여섯: `a`·`b`는 호스트 `pc1`(같은 묶음), `c`는 호스트 `pc2`, `old`는 `reports_health` 거짓이고 호스트 `pc1`에 줄이 있다(102초에 `a` proc 100 · sys 950, `b`는 그 초에 줄이 없고 `old` proc 400 — `old`를 세면 `load`, 안 세면 `other_programs`), `n1`은 호스트 `None`, `n2`는 호스트 `""`(빈 이름 둘은 서로 묶이지 않는다 — 둘 다 같은 초에 CPU 줄을 둔다). `b`에도 `proc_cpu_permille` 5,000 줄을 하나 둔다(더할 때 자르는지). 줄은 기준점 앞(99)·기준점(100)·끝 뒤(105, `end_ts = 104`)를 포함하고, `a`에 `proc_cpu_permille` `None` 줄과 5,000(자르면 1,000) 줄, `sys_cpu_permille` 950인 줄을 둔다 — `a` 혼자면 `other_programs`, `b`의 CPU를 더하면 `load`가 되는 초가 하나 이상 있게(예: 101초에 `a` proc 100 · `b` proc 400 · sys 950 → 묶음 500 × 2 ≥ 950 → `load`).

```rust
#[test]
fn worker_seconds_equal_all_workers_judgment() {
    let input = equivalence_input(); // 위 설명의 여섯 대
    let members: Vec<RunWorkerRow> = input.iter().map(|w| w.worker.clone()).collect();
    let all = build_seconds(input.clone(), Some(100), Some(104));
    for (i, w) in input.iter().enumerate() {
        let mut sibling = HashMap::new();
        for j in bundle_siblings(&members, i) {
            for r in input[j].rows.iter().filter(|r| r.ts_second <= 104) {
                if let Some(cpu) = r.proc_cpu_permille {
                    add_sibling_cpu(&mut sibling, r.ts_second, cpu);
                }
            }
        }
        let one = build_worker_seconds(w.clone(), &sibling, Some(100), Some(104));
        assert_eq!(one, all.workers[i], "worker {}", w.worker.worker_id);
    }
    // 묶음이 판정을 바꾸는 초가 실제로 있다 — 없으면 이 테스트는 묶음을 보지 않는다.
    assert!(all.workers[0].cause.contains(&Some(Cause::Load)));
}

#[test]
fn constants_match_fixture() {
    let f: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"), "/../../testdata/worker_health_constants.json"))).unwrap();
    assert_eq!(f["cpu_saturated_permille"], CPU_SATURATED_PERMILLE);
    assert_eq!(f["stall_us"], STALL_US);
}
```

- [ ] **Step 2: 돌려서 실패를 본다**

Run: `cargo nextest run -p handicap-controller worker_seconds_equal constants_match`
Expected: 컴파일 실패(`build_worker_seconds`·`add_sibling_cpu`·`bundle_siblings` 없음, fixture 파일 없음).

- [ ] **Step 3: `testdata/worker_health_constants.json`을 만들고 `add_sibling_cpu`·`bundle_siblings`·`build_worker_seconds`를 구현한다**

`build_worker_seconds`: `reports_health`가 거짓이면 줄을 비운다 → `end_ts` 뒤 줄을 버린다 → 묶음 CPU = `sibling_cpu`에 자기 줄을 `add_sibling_cpu`로 더한 것 → `judge_seconds` → 기준점 이후 줄만 열 배열로(`origin_ts`가 없으면 빈 배열). 줄을 열 배열로 옮기는 부분은 `build_seconds`와 한 함수를 함께 쓴다(같은 코드를 두 번 적지 않는다). `build_seconds`는 운영 코드가 더는 부르지 않으므로 `mod tests` 안으로 옮긴다(정답 구실). `SecondsResponse`·`WorkerSeconds`는 그대로 둔다.

- [ ] **Step 4: 두 테스트가 통과하는지 본다 + 되돌려 확인**

Run: Step 2의 명령 → PASS. 그다음 `build_worker_seconds`에서 `sibling_cpu`를 더하는 줄을 잠깐 지우고 다시 돌려 `worker_seconds_equal_all_workers_judgment`가 FAIL인지 본 뒤 되돌린다. 같은 식으로 `bundle_siblings`에서 `reports_health` 거르기를 잠깐 지워 FAIL을 보고 되돌린다.

- [ ] **Step 5: 조회 테스트를 고쳐 쓴다** — `tests/worker_health_api_test.rs`

기존 셋(`seconds_returns_judged_rows` · `seconds_unknown_run_is_404` · `seconds_run_without_workers_is_empty`)을 아래로 바꾼다 — 셋째는 지운다(구성원이 없는 run은 어떤 `worker_id`로도 404이고 `seconds_non_member_worker_is_404`가 본다). 기존 도우미 `second(ts, sys)`는 부하기 CPU가 10으로 박혀 있으므로 곁에 `second_cpu(ts, proc, sys)`를 더한다. 호스트 이름은 한 번 정해지면 바뀌지 않으므로(`set_worker_host`의 `WHERE run_workers.hostname IS NULL`) 「같은 호스트」와 「다른 호스트」는 run 둘(`r-same`·`r-diff`, `seed_run`에 run id · 시나리오 id · `ended_at` ms를 인자로 — 지금은 `ended_at = 102_000`이 박혀 있고, run의 끝 초는 지표 창이 아니라 `ended_at_ms / 1000`이다: `worker_health_bounds`)로 심는다.

```rust
// seconds_returns_judged_rows: uri에 ?worker_id=w1 — 단언은 지금 그대로(origin_ts 100, t [0,1,2], cause [null,"other_programs",null])
// seconds_unknown_run_is_404: uri "/api/runs/nope/worker-health/seconds?worker_id=w1" → 404
#[tokio::test] async fn seconds_without_worker_id_is_400()      // seed_measured 뒤 쿼리 없이 → 400
#[tokio::test] async fn seconds_non_member_worker_is_404()      // ?worker_id=ghost → 404
#[tokio::test] async fn seconds_lists_only_requested_worker()   // w1·w2(다른 호스트) 둘 다 줄 → ?worker_id=w2의 workers 길이 1, worker_id "w2"
#[tokio::test] async fn seconds_same_host_sibling_changes_cause()
// run r-same: w1·w2 같은 호스트 "host-a", 101초: w1 proc 100·sys 950, w2 proc 400 → ?worker_id=w1의 그 초 cause "load"
// run r-diff: 같은 줄, w2의 호스트만 "host-b" → 그 초 cause "other_programs"
#[tokio::test] async fn seconds_sibling_rows_after_run_end_are_ignored()
// 같은 호스트 w1·w2, run의 끝 초가 103(`seed_run`의 `ended_at`을 103_000으로, 지표 창은 100초부터). w1: 103초 proc 100·sys 950, 104초에도 줄.
// w2: 104초에만 proc 400 → ?worker_id=w1의 t는 [..,3]까지, 103초 cause "other_programs"
// 그리고 w2에 103초 proc 400을 더한 run은 "load"(이 테스트가 묶음을 보고 있다는 짝)
#[tokio::test] async fn seconds_worker_id_is_percent_decoded()  // worker_id "w 1/α" 로 심고 ?worker_id=w%201%2F%CE%B1 → 200, worker_id "w 1/α"
```

그리고 `grpc/coordinator/worker_health.rs`의 `mod tests`에(기존 `hostname_cut_at_255_chars_on_char_boundary` 곁):

```rust
#[tokio::test]
async fn hostname_forbidden_chars_replaced() {
    // hostname "pc\u{202E}evil\n1" 로 상태 메시지를 보낸 뒤 run_workers의 hostname == "pc\u{FFFD}evil\u{FFFD}1"
}
```

- [ ] **Step 6: 구현한다**

- `store/worker_health.rs`: `health_seconds_of`·`for_each_proc_cpu` — 둘 다 `sqlx::query(..).fetch(db)` + `futures::TryStreamExt::try_next`로 한 줄씩 읽는다(`fetch_all` 금지 — 선례 `store/jennifer.rs`의 `.fetch(db)`). `health_seconds_of`가 만드는 `HealthSecondRow.worker_id`는 인자의 글자를 줄마다 복사하지 않고 빈 `String`으로 둔다(`build_worker_seconds`는 그 칸을 읽지 않는다 — `WorkerRows.worker.worker_id`를 쓴다).
- `api/worker_health.rs` `seconds`: `Query<SecondsParams { worker_id: Option<String> }>` — 없으면 `ApiError::BadRequest("worker_id is required")`. run 조회(없으면 404) → `store_wh::run_workers` → 그 `worker_id`의 구성원 줄(없으면 404) → `worker_health_bounds` → `bundle_siblings(&구성원, 대상 자리)`가 준 구성원마다 `for_each_proc_cpu`로 `add_sibling_cpu`(같은 호스트를 고르는 글을 핸들러에 다시 적지 않는다) → 대상이 `reports_health`면 `health_seconds_of`, 아니면 빈 줄 → `build_worker_seconds`.
- `ingest_health`: `cut_chars(&h.hostname, HOSTNAME_MAX_CHARS)` 앞에서 `crate::monitor::config::replace_forbidden`을 거친다(바꾼 뒤 자른다).

Run: `cargo nextest run -p handicap-controller worker_health` → 전부 PASS.

- [ ] **Step 7: 메모리 테스트를 쓴다** — `tests/worker_health_seconds_alloc_test.rs` (`#[ignore]` — 259,200줄을 넣으므로 일반 게이트는 돌리지 않는다, 선례 `worker_health_live_cost_test.rs`. 테스트 하나짜리 파일 — 선례 `tests/jennifer_decode_alloc_test.rs`의 세는 할당자를 그대로 쓴다)

파일 DB(임시 폴더)에 부하기 9대(모두 호스트 `"pc"`) × 28,800초를 넣고(선례 `tests/worker_health_live_cost_test.rs`의 넣는 법), 라우터에 `?worker_id=<첫 부하기>`를 한 번 부른다. 부르기 직전의 `CUR`를 기준으로 그 호출 동안의 `PEAK − 기준`을 잰다.

```rust
/// 9대 × 28,800초 run에서 한 대 조회 한 번이 Rust 쪽에서 더 쥐는 최대 바이트.
const SECONDS_PEAK_MAX: usize = 16_777_216; // 16 MiB
#[test]
#[ignore = "메모리 측정 — release로 따로 돌린다"]
fn one_worker_seconds_peak_is_bounded() {
    // … 응답 200, workers 길이 1, t 길이 28_800
    assert!(peak <= SECONDS_PEAK_MAX, "peak {peak}");
}
```

Run: `cargo nextest run -p handicap-controller --release --run-ignored only one_worker_seconds_peak_is_bounded --no-capture`
Expected: PASS. 출력한 `peak` 값과 응답 바이트 수를 적어 둔다(Task 8이 문서에 옮긴다). **16 MiB를 넘으면 상수를 올리지 않고 멈춰 보고한다.** 세는 것은 Rust 할당뿐이다(SQLite의 C 할당은 세지 않는다) — 문서에 그렇게 적는다.

- [ ] **Step 8: 커밋**

`cargo build -p handicap-worker` → `git add`(위 Files) → `git diff --cached --name-only` → `git commit -F <메시지 파일>` (제목: `feat(worker-overload): 초별 줄 조회를 부하기 한 대씩 + 호스트 이름 금지 글자 (worker-overload B)`) → `git log -1`.

---

### Task 2: 글자 규칙·문구·와이어 거울 (UI 토대)

**Files:**
- Create: `ui/src/components/workerHealth/format.ts`
- Test: `ui/src/components/workerHealth/__tests__/format.test.ts`
- Modify: `ui/src/i18n/ko.ts` (맨 끝 `latencyBasis` 블록 뒤에 `workerHealth` 블록)
- Modify: `ui/src/api/schemas.ts`(`WorkerHealthReportSchema` 뒤) · `ui/src/api/client.ts`(`getRunReport` 곁) · `ui/src/api/hooks.ts`(`queryKeys` + 훅)
- Test: `ui/src/api/__tests__/workerHealth.test.ts` (기존 파일에 더한다)

**Interfaces — Produces:**

```ts
// format.ts
export const STALL_US = 50_000;
export const CPU_SATURATED_PERMILLE = 900;
export function delayText(us: number): string;
export function cpuPctText(permille: number | null): string;
export function bytesText(bytes: number | null): string;
export function durationText(seconds: number): string;
export function pctText(part: number, whole: number): string;
export function intervalText(startS: number, endS: number): string;
export function workerLabel(index: number, hostname: string | null): string; // index는 0부터
// schemas.ts
export const WorkerSecondsSchema;            // testdata/worker_health_seconds.json의 workers[0], .strict()
export const WorkerHealthSecondsSchema;      // { origin_ts: number|null, workers: WorkerSeconds[] }.strict()
export type WorkerSeconds; export type WorkerHealthSeconds;
// client.ts
api.getWorkerHealthSeconds(runId: string, workerId: string): Promise<WorkerHealthSeconds>
// hooks.ts
queryKeys.workerHealthSeconds(runId, workerId) = ["run-worker-health-seconds", runId, workerId]
export function useWorkerHealthSeconds(runId: string, workerId: string | null, enabled: boolean)
```

`useWorkerHealthSeconds`: `enabled && workerId !== null`일 때만 부른다 · `staleTime: Infinity` · `refetchInterval: false` · `refetchOnWindowFocus: false`(끝난 run의 값은 바뀌지 않는다). `getWorkerHealthSeconds`의 주소는 `` `/runs/${encodeURIComponent(runId)}/worker-health/seconds?worker_id=${encodeURIComponent(workerId)}` ``.

- [ ] **Step 1: `format.test.ts`를 쓴다** — 아래 표가 곧 단언이다(`it.each`).

| 함수 | 입력 → 기대 글자 |
|---|---|
| `delayText` | `0`→`0.0ms` · `2_100`→`2.1ms` · `9_999`→`9.9ms` · `10_000`→`10ms` · `18_000`→`18ms` · `230_000`→`230ms` · `999_999`→`999ms` · `1_000_000`→`1.0초` · `8_010_519`→`8.0초` · `9_999_999`→`9.9초` |
| `cpuPctText` | `null`→`—` · `0`→`0%` · `899`→`89%` · `900`→`90%` · `1000`→`100%` |
| `bytesText` | `null`→`—` · `0`→`0GB` · `1`→`1MB 미만` · `1_048_576`→`1MB` · `67_108_864`→`64MB` · `107_374_182`→`102MB` · `107_374_183`→`0.1GB` · `7_100_000_000`→`6.6GB` · `17_179_869_184`→`16GB` |
| `durationText` | `0`→`0초` · `12`→`12초` · `64`→`1분 4초` · `120`→`2분` · `3_723`→`1시간 2분` |
| `pctText` | `(34, 300)`→`11%` · `(1, 600)`→`1% 미만` · `(300, 300)`→`100%` · `(0, 300)`→`0%` · `(0, 0)`→`—` |
| `intervalText` | `(42, 61)`→`42초 – 61초` · `(42, 42)`→`42초` |
| `workerLabel` | `(0, "qa-pc-07")`→`부하기 1 · qa-pc-07` · `(1, null)`→`부하기 2` · `(2, "")`→`부하기 3` |

규칙(구현이 이 표와 같아야 한다): 모두 **내림**. `delayText` — 10,000µs 미만은 `Math.floor(us / 100) / 10`을 소수 한 자리로 + `ms`, 1,000,000µs 미만은 `Math.floor(us / 1000)` + `ms`, 그 위는 `Math.floor(us / 100_000) / 10`을 소수 한 자리로 + `초`. `cpuPctText` — `Math.floor(permille / 10)` + `%`. `bytesText` — GiB(1,073,741,824)로 나눠 `Math.floor(x * 10) / 10`, 0.1 이상이면 그 값(`.0`은 뗀다) + `GB`, 0이면 `0GB`, 그 사이는 `Math.floor(bytes / 1_048_576)` + `MB`(0이면 `1MB 미만`). `durationText` — 60초 미만 `N초`, 3,600초 미만 `M분 S초`(S가 0이면 `M분`), 그 위는 `H시간 M분`(M이 0이면 `H시간`). `pctText` — `whole`이 0이면 `—`, `part`가 0이면 `0%`, `Math.floor(part / whole * 100)`이 0이면 `1% 미만`.

같은 파일에 상수 테스트:

```ts
it("기준값이 서버 고정 파일과 같다", () => {
  const f = JSON.parse(readFileSync(nodePath.resolve(__dirname, "../../../../../testdata/worker_health_constants.json"), "utf8"));
  expect(STALL_US).toBe(f.stall_us);
  expect(CPU_SATURATED_PERMILLE).toBe(f.cpu_saturated_permille);
});
```

그리고 `ui/src/api/__tests__/workerHealth.test.ts`에:

```ts
const seconds = read("worker_health_seconds.json");
it("초별 줄 고정 파일을 그대로 읽는다", () => { expect(WorkerHealthSecondsSchema.parse(seconds)).toEqual(seconds); });
it("초별 줄의 모르는 키를 거부한다", () => { expect(() => WorkerHealthSecondsSchema.parse({ ...seconds, extra: 1 })).toThrow(); });
it("초별 줄 조회 주소는 run과 부하기 id를 인코딩한다", async () => {
  // fetch를 가로채 api.getWorkerHealthSeconds("r/1", "w 1/α")가 부른 주소가
  // "/api/runs/r%2F1/worker-health/seconds?worker_id=w%201%2F%CE%B1" 인지
});
```

- [ ] **Step 2: 돌려서 실패를 본다** — `pnpm --dir ui test src/components/workerHealth src/api/__tests__/workerHealth.test.ts` → FAIL(모듈 없음).

- [ ] **Step 3: `format.ts` · 스키마 · 조회 · 훅을 구현한다.**

- [ ] **Step 4: `ko.workerHealth`를 더한다** — 아래 글자 그대로(byte-exact). 함수 꼴은 인자를 그 자리에 넣는다.

```ts
workerHealth: {
  title: "부하기 상태",
  normal: "정상",
  // 값 이름
  delay: "부하기 처리 지연",
  procCpu: "부하기 CPU",
  sysCpu: "PC 전체 CPU",
  mem: "PC 메모리",
  swap: "스왑",
  overloadedFor: "과부하였던 시간",
  workers: (n: number) => `${n}대`,
  swapGrew: (text: string) => `— 실행 중 ${text} 늘어남`,
  procMem: (text: string) => `(부하기 ${text})`,
  swapHelp: "스왑은 메모리가 모자랄 때 디스크를 메모리처럼 쓰는 양입니다. 실행 중에 빠르게 늘면 PC의 메모리가 부족하다는 뜻입니다.",
  delayHelp: "부하기가 제때 일하지 못하고 늦어진 시간입니다. 그 1초 동안 가장 컸던 값을 보입니다. 응답 시간과는 다른 값입니다.",
  // 한 대 — 원인별 머리 문장·조치
  head: {
    other_programs: "부하기 과부하 — 이 PC의 다른 프로그램이 자원을 사용 중입니다",
    load: "부하기 과부하 — 부하량이 이 PC의 처리 한계를 넘었습니다",
    memory: "부하기 과부하 — 이 PC의 메모리가 부족합니다",
    unknown: "부하기 과부하 — 원인을 가르지 못했습니다",
  },
  effect: "지금 기록되는 응답 시간은 실제보다 길 수 있습니다.",
  effectMemory: "지금 기록되는 응답 시간은 실제보다 길 수 있고, 부하기가 중간에 멈출 수 있습니다.",
  action: {
    other_programs: "자원을 많이 쓰는 다른 작업을 멈추면 사라집니다.",
    load: "부하기를 늘리거나 VU·목표 처리량을 줄여 다시 실행해 보세요.",
    memory: "다른 프로그램을 닫거나 VU·목표 처리량을 줄여 다시 실행해 보세요.",
    unknown: "CPU와 스왑은 여유가 있습니다. 이 PC에서 디스크·보안 프로그램 등 다른 작업이 돌고 있는지 확인해 보세요.",
  },
  pending: "부하기 상태 값을 기다리는 중입니다",
  oldOnly: "부하기 상태를 측정하지 않는 옛 버전 부하기입니다",
  finishedOnly: "부하기가 실행을 마쳤습니다",
  silentHead: "부하기에서 상태 값이 오지 않습니다 — 부하기가 멈췄을 수 있습니다",
  silentAction: "부하기 PC가 켜져 있는지, 네트워크가 이어져 있는지 확인해 보세요.",
  // 여러 대
  multiHead: (n: number, k: number, cause: string) => `부하기 ${n}대 가운데 ${k}대 과부하 — ${cause}`,
  multiCause: {
    other_programs: "그 PC의 다른 프로그램이 자원을 사용 중입니다",
    load: "부하량이 그 PC의 처리 한계를 넘었습니다",
    memory: "그 PC의 메모리가 부족합니다",
    unknown: "원인을 가르지 못했습니다",
  },
  multiCauseMixed: "부하기마다 원인이 다릅니다",
  multiEffect: "과부하인 부하기가 보낸 요청의 응답 시간은 실제보다 길 수 있습니다.",
  multiActionMixed: "아래 「부하기별 상태」에서 부하기마다 원인을 확인해 보세요.",
  multiAllFinished: "부하기가 모두 실행을 마쳤습니다",
  multiSomeNormal: (n: number, k: number) => `부하기 ${n}대 가운데 ${k}대 정상`,
  multiCountOnly: (n: number) => `부하기 ${n}대`,
  multiSilentHead: (n: number, s: number) =>
    `부하기 ${n}대 가운데 ${s}대에서 상태 값이 오지 않습니다 — 부하기가 멈췄을 수 있습니다`,
  tableTitle: "부하기별 상태",
  tableAllNormal: (n: number) => `${n}대 · 모두 정상`,
  tableOverloaded: (n: number, k: number) => `${n}대 · 과부하 ${k}대`,
  tableSilent: (n: number, s: number) => `${n}대 · 값이 오지 않음 ${s}대`,
  tableBoth: (n: number, k: number, s: number) => `${n}대 · 과부하 ${k}대 · 값이 오지 않음 ${s}대`,
  tableCount: (n: number) => `${n}대`,
  colWorker: "부하기",
  colState: "상태",
  tag: {
    normal: "정상",
    overloaded: (cause: string) => `과부하 · ${cause}`,
    pending: "기다리는 중",
    old: "측정하지 않음(옛 버전 부하기)",
    silent: "값이 오지 않음",
    finished: "실행을 마침",
  },
  causeShort: {
    other_programs: "다른 프로그램",
    load: "부하량 초과",
    memory: "메모리 부족",
    unknown: "원인 모름",
  },
  // 리포트
  reportWarnHead: (n: number, dur: string, measured: string, pct: string) =>
    `부하기 과부하 구간 ${n}곳 · 모두 ${dur} (측정한 ${measured}의 ${pct})`,
  reportWarnBody: "이 구간의 응답 시간은 실제보다 길게 기록됐을 수 있습니다. 이 구간이 결과에 중요하면 다시 실행해 보세요.",
  reportInWindow: (dur: string) => `이 가운데 측정 구간 안: ${dur}`,
  reportOriginNote: (s: number) => `구간의 초는 실행 시작부터 셉니다. 측정 구간은 ${s}초부터입니다.`,
  reportOk: "부하기 과부하 없음",
  reportOkMax: (parts: string[]) => `실행하는 동안 ${parts.join(" · ")}`,
  maxDelay: (t: string) => `부하기 처리 지연 최대 ${t}`,
  maxProcCpu: (t: string) => `부하기 CPU 최대 ${t}`,
  maxSysCpu: (t: string) => `PC 전체 CPU 최대 ${t}`,
  reportPartial: (n: number, k: number) => `부하기 ${n}대 가운데 ${k}대는 측정하지 않았습니다.`,
  reportNone: "부하기 상태를 측정하지 않은 run",
  reportNoneOldRun: "이 run은 부하기 상태를 기록하기 전 버전으로 실행했습니다.",
  reportNoneOldWorker: "부하기 상태를 측정하지 않는 옛 버전 부하기로 실행했습니다.",
  reportNoSeconds: "부하기 상태 값이 기록되지 않은 run",
  reportNoSecondsBody: "요청을 보낸 시간이 없어 판정할 초가 없습니다.",
  reportNoSecondsInWindow: "요청을 보낸 시간 안에 받은 부하기 상태 값이 없습니다.",
  colInterval: "구간",
  colLength: "길이",
  colCause: "원인",
  colDelayMax: "부하기 처리 지연 (최대)",
  colSwapGrowth: "스왑 (늘어난 양)",
  causeLong: {
    other_programs: "이 PC의 다른 프로그램이 자원을 사용",
    load: "부하량이 이 PC의 처리 한계를 넘음",
    memory: "이 PC의 메모리가 부족",
    unknown: "원인을 가르지 못함",
  },
  moreIntervals: (n: number) => `나머지 ${n}곳 보기`,
  secondsTitle: "초별 그림",
  secondsSub: "부하기 처리 지연 · CPU · 스왑",
  pickWorker: "부하기",
  pickOption: (label: string, dur: string | null) => (dur ? `${label} (과부하 ${dur})` : label),
  chartDelay: "부하기 처리 지연 (ms)",
  chartCpu: "CPU (PC 전체에 대한 %)",
  chartSwap: (unit: "GB" | "MB") => `스왑 (${unit})`,
  tickSeconds: (n: number) => `${n}초`,
  chartAria: (name: string) => `초별 ${name} 그림`,
  legendOverloaded: "부하기 과부하였던 초",
  secondsLoading: "초별 값을 불러오는 중입니다",
  secondsFailed: "초별 값을 불러오지 못했습니다",
  secondsEmpty: "이 부하기는 판정받은 초가 없습니다",
},
```

- [ ] **Step 5: 게이트** — `pnpm --dir ui lint`, `pnpm --dir ui test`, `pnpm --dir ui build` 각각 통과.

- [ ] **Step 6: 커밋** — `feat(worker-overload): 부하기 상태 글자 규칙 · 문구 · 초별 줄 와이어 (worker-overload B)`

---

### Task 3: 실행 중 응답 → 띠가 보일 것 (순수 함수)

**Files:**
- Create: `ui/src/components/workerHealth/liveView.ts`
- Test: `ui/src/components/workerHealth/__tests__/liveView.test.ts`

**Interfaces:**
- Consumes: `WorkerHealthLive`(`ui/src/api/schemas.ts`) · Task 2의 `format.ts`.
- Produces:

```ts
export type Cause = "memory" | "load" | "other_programs" | "unknown";
export type ValueCell = { text: string; hot: boolean; extra?: string }; // extra = 「— 실행 중 4.8GB 늘어남」·「/ 16GB (부하기 3.9GB)」 같은 뒷글. 없으면 키 자체가 없다(빈 글자·앞 공백 금지)
export type Values = { delay: ValueCell; procCpu: ValueCell; sysCpu: ValueCell; mem: ValueCell; swap: ValueCell };
export type WorkerRow = {
  workerId: string; label: string; hostname: string | null;
  state: "old" | "pending" | "normal" | "overloaded" | "silent" | "finished";
  cause: Cause | null;
  values: Values | null;            // normal·overloaded만 값, 나머지는 null(칸마다 「—」)
  overloadedSeconds: number;
};
export type StripView =
  | { kind: "single-normal"; values: Values }
  | { kind: "single-overloaded"; cause: Cause; values: Values; overloadedSeconds: number }
  | { kind: "message"; tone: "plain" | "warn"; text: "pending" | "oldOnly" | "finishedOnly" | "silent" }
  | { kind: "multi"; total: number; overloaded: number; silent: number;
      normal: number;
      head: "overloaded" | "silent" | "allPending" | "allOld" | "allFinished" | "allNormal" | "mixed";
      headCause: Cause | "mixed" | null;   // overloaded > 0일 때만 값
      rows: WorkerRow[]; tableOpenByDefault: boolean; tableSummary: string };
export function workerRows(live: WorkerHealthLive): WorkerRow[];
export function liveStripView(live: WorkerHealthLive): StripView | null; // workers가 비면 null
```

규칙:
- `values`의 글자: `delay` = `delayText(latest.delay_max_us)` · `procCpu`/`sysCpu` = `cpuPctText` · `mem.text` = `bytesText(used_mem_bytes)`, `mem.extra` = 다음 두 조각 가운데 있는 것을 빈칸 하나로 이은 글(둘 다 없으면 `extra` 키가 없다): `total_mem_bytes`가 있으면 `/ {bytesText(total)}`, 원인이 `memory`이고 `proc_mem_bytes`가 있으면 `ko.workerHealth.procMem(…)` · `swap.text` = `bytesText(swap_used_bytes)`, 원인이 `memory`이고 `swap_growth_bytes`가 있으면 `swap.extra` = `ko.workerHealth.swapGrew(bytesText(growth))`.
- `hot`: `delay` = `delay_max_us ≥ STALL_US` · `sysCpu` = 원인 `other_programs` · `procCpu` = 원인 `load` · `swap` = 원인 `memory` · `mem` = 늘 거짓. 상태가 `normal`이면 `delay`만 규칙대로(나머지 거짓).
- `latest`가 `null`인 `normal`·`overloaded`(있을 수 없지만 와이어가 허용)는 `values`를 다섯 칸 모두 「—」로.
- 한 대(`workers.length === 1`): `normal` → `single-normal` · `overloaded` → `single-overloaded`(원인이 `null`이면 `unknown`) · `pending`/`old`/`finished`/`silent` → `message`(`silent`만 `tone: "warn"`).
- 여러 대: `overloaded`·`silent`·`normal`은 **부하기별 `state`를 세어** 낸다(요약의 수는 겹칠 수 있다 — `docs/dev/worker-health.md` 「실행 중 지금」). `head`는 위에서부터 처음 맞는 것: `overloaded > 0` → `"overloaded"` · `silent > 0` → `"silent"` · 모두 `pending` → `"allPending"` · 모두 `old` → `"allOld"` · 모두 `finished` → `"allFinished"` · 모두 `normal` → `"allNormal"` · 그 밖 → `"mixed"`. `headCause` = 과부하인 부하기의 원인(`null`이면 한 대와 같이 `unknown`으로 본 뒤)이 모두 같으면 그 원인, 다르면 `"mixed"`. `WorkerRow.cause`도 `overloaded`이면 `null` 대신 `unknown`. `tableOpenByDefault` = `overloaded > 0 || silent > 0`. `tableSummary` = 과부하·값이 오지 않음 둘 다 있으면 `tableBoth`, 하나면 `tableOverloaded`/`tableSilent`, `head`가 `"allNormal"`이면 `tableAllNormal`, 그 밖에는 `tableCount`.
- `label` = `workerLabel(배열 자리, hostname)` — 서버가 `worker_id` 순으로 준다. 리포트 「워커별」 표의 「워커 N」은 지표를 보낸 부하기만 세므로, 지표를 한 줄도 못 보낸 부하기가 있으면 두 번호가 어긋난다(Task 8이 문서의 알려진 한계에 적는다).

- [ ] **Step 1: 테스트를 쓴다.** 입력은 `testdata/worker_health_live.json`을 읽어 고쳐 쓴다(스키마를 통과하는 값만 쓰게). 단언:

```ts
it("한 대 · 정상", …)          // kind "single-normal", values.delay.text "2.1ms"(delay_max_us 2_100), sysCpu "21%"(210), mem "6.6GB"(used 7_100_000_000) + extra "/ 16GB"(total 17_179_869_184), swap "0GB", 모든 hot false
it("한 대 · 다른 프로그램", …)   // kind "single-overloaded", cause "other_programs", sysCpu.hot true, procCpu.hot false, overloadedSeconds 12
it("한 대 · 부하량", …)         // procCpu.hot true, sysCpu.hot false
it("한 대 · 메모리", …)         // swap.hot true, swap.extra "— 실행 중 4.8GB 늘어남"(growth 5_200_000_000), mem.extra "/ 16GB (부하기 3.9GB)"(proc_mem 4_200_000_000)
it("처리 지연 50ms부터 붉다", …) // delay_max_us 49_999 → hot false, 50_000 → true (정상·과부하 모두)
it("null 값이 섞인 띠", …)      // sys_cpu_permille null → sysCpu.text "—", delay는 그대로
it("PC 메모리 전체 값이 없으면 뒷글이 없다", …) // total_mem_bytes null → "extra" in values.mem === false
it("한 대 · 그 밖의 상태", …)    // pending/old/finished → message plain, silent → message warn
it("여러 대 · 모두 정상", …)     // head "allNormal", overloaded 0, silent 0, tableOpenByDefault false, tableSummary "3대 · 모두 정상"
it("여러 대 · 머리 일곱 갈래", …) // it.each: [pending×3]→allPending · [old×3]→allOld · [finished×3]→allFinished · [normal,finished,finished]→mixed(normal 1) · [old,pending,finished]→mixed(normal 0) · [normal,pending]→mixed — mixed·allFinished의 tableSummary는 "3대"/"2대"
it("여러 대 · 원인이 같다", …)    // headCause "other_programs", tableSummary "3대 · 과부하 1대", open true
it("여러 대 · 원인이 다르다", …)  // headCause "mixed"
it("여러 대 · 원인 값이 없는 과부하", …) // overloaded + cause null 둘 → headCause "unknown", rows[i].cause "unknown"
it("여러 대 · 값이 오지 않음과 끝난 부하기", …) // silent 1, finished 행 values null, tableSummary "4대 · 값이 오지 않음 1대"
it("끝난 부하기는 과부하에 세지 않는다", …)     // state finished + cause 있음(서버는 null이지만) → overloaded 0
it("요약의 수가 아니라 부하기별 상태로 센다", …) // live.overloaded = 9로 바꿔도 view.overloaded는 workers로 센 값
it("부하기 번호는 배열 자리", …)  // rows[1].label "부하기 2 · qa-pc-07"
it("workers가 비면 null", …)
```

- [ ] **Step 2: 실패를 본다** — `pnpm --dir ui test src/components/workerHealth/__tests__/liveView.test.ts`
- [ ] **Step 3: `liveView.ts`를 구현한다.**
- [ ] **Step 4: 통과 + 게이트 셋.**
- [ ] **Step 5: 커밋** — `feat(worker-overload): 실행 중 부하기 상태가 보일 것을 정하는 함수 (worker-overload B)`

---

### Task 4: 실행 화면 띠 — 부하기 한 대 (US1·US2)

**Files:**
- Create: `ui/src/components/workerHealth/WorkerHealthStrip.tsx`
- Test: `ui/src/components/workerHealth/__tests__/WorkerHealthStrip.test.tsx`
- Modify: `ui/src/pages/RunDetailPage.tsx` (`<SetupLiveLine …/>` 블록 바로 아래 — `grep -n 'SetupLiveLine view' ui/src/pages/RunDetailPage.tsx`)
- Test: `ui/src/pages/__tests__/RunDetailPage.workerHealth.test.tsx` (새 — `RunDetailPage.setupLive.test.tsx`의 차림을 따른다)

**Interfaces:**
- Consumes: Task 3 `liveStripView`·`StripView`.
- Produces: `export function WorkerHealthStrip({ live }: { live: WorkerHealthLive })` · `export function useStickyLive(runId: string, running: boolean, live: WorkerHealthLive | undefined): WorkerHealthLive | undefined`(같은 파일).

모양(목업의 CSS를 Tailwind로 옮긴다 — 값이 같아야 한다):

| 목업 클래스 | Tailwind |
|---|---|
| `.strip` | `mb-6 flex flex-wrap items-baseline gap-x-[18px] gap-y-1 rounded-md border border-slate-200 bg-white px-3 py-2 text-[13px]` |
| `.strip .name` | `font-semibold text-slate-700` |
| `.strip .ok` | `font-semibold text-green-700` |
| `.strip .wait` | `text-slate-500` |
| `.kv` / `.kv b` | `whitespace-nowrap text-slate-500` / `font-semibold tabular-nums text-slate-800` |
| `.warn` | `mb-6 flex flex-col gap-1.5 rounded-md border border-amber-300 bg-amber-50 px-3 py-2.5 text-[13px] text-amber-800` |
| `.warn .head` / `.do` | `text-sm font-bold` / `text-amber-900` |
| `.warn .nums` | `flex flex-wrap gap-x-[18px] gap-y-1 border-t border-amber-200 pt-1.5` |
| `.warn .kv` / `b` / `.hot b` | `text-amber-800` / `text-amber-900` / `text-red-700` |

- `single-normal`: `.strip` — 이름 「부하기 상태」 · 「정상」 · 값 다섯(이름 + `<b>` 값 + `extra`).
- `single-overloaded`: `.warn` — 머리 문장(`head[cause]`, **이 줄에만** `role="status"` — 값은 1초마다 바뀌므로 상자 전체에 걸면 화면 낭독기가 매초 다시 읽는다) · `effect`(원인이 `memory`면 `effectMemory`) · `action[cause]` · `.nums`에 값 다섯 + 「과부하였던 시간 `durationText(overloadedSeconds)`」.
- `message`: `plain`은 `.strip`(이름 + `.wait` 글자), `warn`은 `.warn`(`silentHead`[`role="status"`] + `silentAction`).
- 값 한 칸 = 이름 + 빈칸 + `<b>`값`</b>` + (`extra`가 있으면 빈칸 + `extra`). 스왑의 `extra`는 「— 실행 중 4.8GB 늘어남」처럼 줄표로 시작한다(목업 「원인: 메모리」).
- `multi`: 이 task에서는 `null`을 그린다(Task 5가 채운다 — 그 사이 여러 대 run에는 띠가 없다).
- 「스왑」 이름 곁에 `HelpTip`(`ko.workerHealth.swapHelp`), 「부하기 처리 지연」 곁에 `HelpTip`(`delayHelp`) — 정상 띠와 경고 둘 다(`ui/src/components/HelpTip.tsx`).
- `useStickyLive`: `running`이고 `live`가 있으면 그것을 기억해 돌려주고, `running`인데 `live`가 없으면 같은 `runId`에서 마지막으로 기억한 값을 돌려준다. `running`이 거짓이거나 `runId`가 바뀌면 기억을 지우고 `undefined`.
- 마운트: 훅은 이른 `return` 앞(`const liveSeconds = useMemo(…)` 곁)에 둔다 — 그 자리에는 `r`이 아직 없으므로 `const stickyLive = useStickyLive(id ?? "", run.data?.status === "running", run.data?.worker_health_live)`(`id`는 `useParams`의 값). 그리는 자리: `{r.status === "running" && stickyLive && <WorkerHealthStrip live={stickyLive} />}`.

- [ ] **Step 1: 컴포넌트 테스트를 쓴다**

```tsx
it("정상: 값 다섯과 「정상」", …)                 // getByText("정상"), "2.1ms", "9%", "21%", "6.6GB", "/ 16GB", "0GB"
it("과부하: 원인 문장 셋과 과부하였던 시간", …)
// getByRole("status")의 글자가 head.other_programs 그대로(값·조치는 그 밖에) · effect · action.other_programs · "12초"가 보인다
it("메모리 원인: 다른 안내 문장과 스왑 뒷글", …)    // effectMemory, "— 실행 중 4.8GB 늘어남"
it("붉은 값은 hot인 칸만", …)                    // sysCpu의 <b>에 text-red-700, procCpu의 <b>에는 없음
it("기다리는 중 · 옛 버전 · 실행을 마침은 한 줄", …)
it("값이 오지 않음은 경고", …)                    // getByRole("status")의 글자가 silentHead, silentAction이 보인다
it("null 값이 섞인 띠", …)                       // "—"가 보이고 container.textContent에 "NaN"·"null"·"undefined"가 없다
```

`RunDetailPage.workerHealth.test.tsx`:

```tsx
it("running이고 worker_health_live가 있으면 띠가 보인다", …)
it("keeps last value when key is missing once", …)
// 첫 응답(키 있음) → 다시 그릴 때 키 없는 응답 → 띠가 그대로 「정상」과 값을 보인다
it("한 번도 받지 못했으면 띠가 없다", …)
it("끝난 run에는 띠가 없다", …)                   // status completed + (있을 수 없지만) 키가 있어도
it("다른 run으로 옮기면 앞 run의 값을 보이지 않는다", …)
```

- [ ] **Step 2: 실패를 본다.**
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과 + 되돌려 확인** — `useStickyLive`가 기억한 값을 돌려주는 가지를 잠깐 지우면 `keeps last value…`가 FAIL인지 보고 되돌린다. 게이트 셋.
- [ ] **Step 5: 목업과 나란히 본다(화면이 처음 그려지는 task — working-rules §4).** 워크트리 루트에서 `cargo build -p handicap-controller -p handicap-worker` → `pnpm --dir ui build` → `/live-verify` 스킬의 차림으로 워크트리 바이너리(`./target/debug/controller --db /tmp/worker-overload-b.db --ui-dir ui/dist …`, 포트는 `lsof`로 빈 것을 확인하고)와 응답기를 띄워 60초 run 하나를 만든다. Playwright로 실행 화면을 열어 띠를 찍고, 목업 파일의 「안 A · 평소」도 찍어 두 그림을 눈으로 맞댄다(글자 크기·굵기·색·간격). 그다음 `yes > /dev/null`을 코어 수만큼 띄워(pid를 적어 둔다) 경고로 바뀐 화면과 목업 「안 A · 과부하 — 원인: 다른 프로그램」을 맞대고, 적어 둔 pid만 죽인다. 다른 곳이 있으면 고친다. 찍은 그림은 스크래치 폴더에(커밋하지 않는다).
- [ ] **Step 6: 커밋** — `feat(worker-overload): 실행 화면 부하기 상태 띠 (worker-overload B)`

---

### Task 5: 실행 화면 — 부하기 여러 대 (US4)

**Files:**
- Create: `ui/src/components/workerHealth/WorkerHealthTable.tsx`
- Test: `ui/src/components/workerHealth/__tests__/WorkerHealthTable.test.tsx`
- Modify: `ui/src/components/workerHealth/WorkerHealthStrip.tsx` (`multi` 가지)
- Modify: `ui/src/components/workerHealth/__tests__/WorkerHealthStrip.test.tsx`

**Interfaces:**
- Consumes: Task 3 `StripView`의 `multi`·`WorkerRow`.
- Produces: `export function WorkerHealthTable({ rows, summary, openByDefault }: { rows: WorkerRow[]; summary: string; openByDefault: boolean })`

모양:
- `multi`의 머리(`head`로 가른다): `"overloaded"` → `.warn` — `multiHead(total, overloaded, headCause === "mixed" ? multiCauseMixed : multiCause[headCause])` · `multiEffect` · `headCause`가 `"mixed"`일 때만 조치 줄 `multiActionMixed`(원인이 하나면 조치 줄이 없다 — 목업 안 A 「부하기 여러 대」) · `silent > 0`이면 그 아래 한 줄 `multiSilentHead(total, silent)`. / `"silent"` → `.warn` — `multiSilentHead` + `silentAction`. / `"allPending"` → `.strip` + `pending`. / `"allOld"` → `.strip` + `oldOnly`. / `"allFinished"` → `.strip` + `multiAllFinished`. / `"allNormal"` → `.strip` — 「부하기 상태」 · 「정상」 · `부하기 <b>N대</b>`(목업 b ② 「평소」). / `"mixed"` → `.strip` — 「부하기 상태」 + `.wait` 글자(`normal > 0`이면 `multiSomeNormal(total, normal)`, 0이면 `multiCountOnly(total)`) — 초록 「정상」 표지(`.ok`)는 그리지 않는다. `.warn`의 `role="status"`는 첫 머리 문장에만.
- 머리 아래에 늘 `WorkerHealthTable`.
- 표: `<details open={열림}>` — `열림`은 사용자가 여닫은 적이 없으면 `openByDefault`를 따르고, 한 번 여닫으면 그 뒤로는 사용자의 선택을 따른다(1초마다 다시 그려져도 닫은 표가 다시 열리지 않는다). 사용자의 여닫기는 `<summary>`의 `onClick`에서 `preventDefault()` 뒤 상태를 직접 바꿔서 잡는다(선례 `ui/src/components/jennifer/report/DomainCard.tsx`의 `preventDefault`) — `onToggle`은 `open` 속성이 코드로 바뀔 때도 불리므로 쓰지 않는다. `<summary>` = `tableTitle` + 옅은 글자 `summary`. 칸: 부하기 · 상태 · 부하기 처리 지연 · 부하기 CPU · PC 전체 CPU · PC 메모리 · 스왑. `values`가 `null`이면 값 칸 다섯 모두 「—」. PC 메모리·스왑 칸 = `text`, `extra`가 있으면 빈칸 + `extra`.
- 목업 → Tailwind: `details` = `mb-6 rounded-md border border-slate-200 bg-white` · `summary` = `cursor-pointer px-3 py-2 text-[13px] font-semibold text-slate-700` · `.sub` = `ml-1.5 font-normal text-slate-500` · `.in` = `overflow-x-auto px-3 pb-3` · `th` = `whitespace-nowrap border-b border-slate-200 py-1.5 pr-3 text-left font-medium text-slate-500` · `td` = `whitespace-nowrap border-b border-slate-100 py-1.5 pr-3 tabular-nums` · `table` = `w-full border-collapse text-[13px]` · 부하기 칸 = `td` 안에 `<span className="block max-w-[220px] truncate" title={label}>`(폭 제한과 말줄임은 칸이 아니라 안쪽 `span`에 건다) · `.tag` = `inline-block rounded-full px-2 text-xs font-semibold leading-5` + 색(정상 `bg-green-100 text-green-800` · 과부하·값이 오지 않음 `bg-amber-100 text-amber-800` · 나머지 `bg-slate-100 text-slate-500`). 띠와 표 사이 간격은 목업의 12px — 머리의 `mb-6`을 여러 대에서는 `mb-3`으로.

- [ ] **Step 1: 테스트를 쓴다**

```tsx
// WorkerHealthTable.test.tsx
it("칸 일곱과 부하기마다 한 줄", …)
it("상태 표지 여섯", …)            // 정상 / 과부하 · 다른 프로그램 / 기다리는 중 / 측정하지 않음(옛 버전 부하기) / 값이 오지 않음 / 실행을 마침
it("값이 없는 부하기는 다섯 칸 모두 —", …)
it("긴 호스트 이름", …)            // 255자 이름: 부하기 칸 안 span에 max-w-[220px]·truncate 클래스, title이 전체 라벨 (실제 폭은 Task 8 Step 3이 rect로 잰다)
it("태그처럼 생긴 이름도 글자로만", …) // hostname `<img src=x onerror=alert(1)>` → container.querySelector("img") === null, 칸의 textContent에 그 글자 그대로
it("openByDefault가 참이면 열려 있다", …)
it("사용자가 닫으면 다시 그려도 닫혀 있다", …) // open → summary 클릭 → 같은 props로 rerender → 닫힘
it("사용자가 건드리지 않았으면 openByDefault를 따른다", …) // false로 그린 뒤 true로 rerender → 열림 → 다시 false로 rerender → 닫힘(스스로 펼친 것은 사용자의 선택이 아니다)
// WorkerHealthStrip.test.tsx 에 더한다
it("여러 대 · 평소: 정상 + N대 + 접힌 표", …)
it("여러 대 · 과부하: 「부하기 3대 가운데 1대 과부하 — 그 PC의 다른 프로그램이 자원을 사용 중입니다」", …)
it("여러 대 · 원인이 다르다: multiCauseMixed + multiActionMixed", …)
it("여러 대 · 값이 오지 않음: multiSilentHead + silentAction", …)
it("여러 대 · 과부하와 값이 오지 않음이 함께", …) // 두 문장 모두
it("여러 대 · 모두 기다리는 중 / 모두 옛 버전 / 모두 실행을 마침", …)
it("여러 대 · 정상과 끝난 부하기가 섞이면 초록 「정상」 표지가 없다", …) // "부하기 3대 가운데 1대 정상"이 보이고, 글자가 정확히 "정상"인 요소는 표의 표지 하나뿐
it("여러 대 · 정상이 하나도 없으면 「부하기 3대」만", …)
it("role=status는 첫 머리 문장에만", …)
```

- [ ] **Step 2: 실패를 본다.** **Step 3: 구현한다.** **Step 4: 통과 + 게이트 셋.**
- [ ] **Step 5: 커밋** — `feat(worker-overload): 실행 화면 부하기별 상태 표 (worker-overload B)`

---

### Task 6: 리포트 「부하기 상태」 절 (US3·US4)

**Files:**
- Create: `ui/src/components/workerHealth/reportView.ts` · `ui/src/components/workerHealth/WorkerHealthSection.tsx`
- Test: `ui/src/components/workerHealth/__tests__/reportView.test.ts` · `…/__tests__/WorkerHealthSection.test.tsx`
- Modify: `ui/src/components/report/ReportView.tsx` (`<ValidityBanner … />` 바로 아래, `<LoopRetryNotice` 위 — `grep -n '<ValidityBanner' ui/src/components/report/ReportView.tsx`)

**Interfaces:**
- Consumes: `WorkerHealthReport` · `ReportBasis`(`ui/src/api/schemas.ts`) · Task 2 `format.ts`.
- Produces:

```ts
export type IntervalRow = {
  key: string; workerLabel: string; workerId: string;
  interval: string; length: string; cause: Cause;
  delayMax: string; procCpuMax: string; sysCpuMax: string; swapGrowth: string;
};
export type ChartWorker = { workerId: string; label: string; overloadedSeconds: number };
export type SectionView =
  | { kind: "none"; reason: "oldRun" | "oldWorker" }
  | { kind: "noSeconds"; reason: "noWindow" | "inWindow" }
  | { kind: "ok"; maxParts: string[]; partial: { total: number; unmeasured: number } | null; chartWorkers: ChartWorker[] }
  | { kind: "overloaded"; head: string; inWindow: string | null; originNote: string | null;
      partial: { total: number; unmeasured: number } | null;
      multi: boolean; rows: IntervalRow[]; chartWorkers: ChartWorker[] };
export const INTERVAL_ROWS_SHOWN = 10;
export function sectionView(wh: WorkerHealthReport | undefined, basis: ReportBasis | undefined): SectionView;
export function WorkerHealthSection(props: { runId: string; workerHealth: WorkerHealthReport | undefined; basis: ReportBasis | undefined }): JSX.Element;
```

규칙(`sectionView`, 위에서부터 처음 맞는 것):
1. `wh`가 없다 → `none`·`oldRun`.
2. `wh.workers`의 모든 부하기가 `state: "old"` → `none`·`oldWorker`.
3. `wh.origin_ts === null` → `noSeconds`·`noWindow`.
4. `wh.state === "none"`(새 부하기인데 값을 한 줄도 못 보냄 — 서버는 그런 부하기를 `pending`으로 센다) 또는 `wh.measured_seconds === 0` → `noSeconds`·`inWindow`.
5. `wh.overloaded_seconds === 0` → `ok`. `maxParts` = 부하기들에 걸친 최대(값이 있는 것만): `maxDelay(delayText(…))` · `maxProcCpu(cpuPctText(…))` · `maxSysCpu(cpuPctText(…))` — 셋 다 없으면 빈 배열.
6. 그 밖 → `overloaded`. `head` = `reportWarnHead(wh.interval_count, durationText(wh.overloaded_seconds), durationText(wh.measured_seconds), pctText(wh.overloaded_seconds, wh.measured_seconds))`. `inWindow` = `wh.overloaded_seconds_in_window`가 있으면 `reportInWindow(durationText(…))`. `originNote` = `basis?.selected === "steady"`이고 `basis.window`가 있으면 `reportOriginNote(Math.floor(basis.window.start_ms / 1000) - wh.origin_ts)`.
- `partial` = `wh.state === "partial"`이면 `{ total: workers.length, unmeasured: state가 "measured"가 아닌 부하기 수 }`.
- `multi` = `wh.workers.length > 1`.
- `rows` = 모든 부하기의 구간을 한데 모아 **길이 긴 순, 같으면 시작이 이른 순, 그것도 같으면 부하기 자리 순**. `interval` = `intervalText(start_s, end_s)` · `length` = `durationText(length_s)` · `swapGrowth` = `bytesText(swap_growth_bytes)` · `workerLabel` = `workerLabel(자리, hostname)` · `key` = `` `${worker_id}:${start_s}` ``.
- `chartWorkers` = `state === "measured"`인 부하기를 **과부하 초 많은 순, 같으면 자리 순**.

모양(`WorkerHealthSection`):
- 바깥: `PageSection ariaLabel={title} title={title}`(`ui/src/components/ui/PageSection.tsx`) — 목업의 `.sec` 카드 테두리는 쓰지 않는다(실제 리포트의 다른 절이 카드가 아니다 — 목업이 전제한 흰 카드 바탕과 다르다. 절 제목·간격은 이웃 절과 같게).
- `none`·`noSeconds`: `.plain` 한 줄 — `<b>`제목`</b>` + ` — ` + 본문(`reportNone` + `reportNoneOldRun`/`reportNoneOldWorker`, `reportNoSeconds` + `noWindow`면 `reportNoSecondsBody`·`inWindow`면 `reportNoSecondsInWindow`). Tailwind: `rounded-md border border-slate-200 bg-white px-3 py-2 text-[13px] text-slate-500`.
- `ok`: `.okline` — `<b>부하기 과부하 없음</b>`, `maxParts`가 있으면 ` — ` + `reportOkMax(maxParts)`. Tailwind: `rounded-md border border-green-200 bg-green-50 px-3 py-2 text-[13px] text-green-700`. `partial`이면 아래 `reportPartial` 한 줄(`mt-2 text-[13px] text-slate-600`). 그 아래 `SecondsCharts`의 접힌 자리(Task 7이 채운다 — 이 task에서는 그리지 않는다).
- `overloaded`: `.warn`(Task 4의 값, `role`은 달지 않는다 — 끝난 run의 글이다)에 `head` · `reportWarnBody` · `inWindow`. 그 아래 `originNote`·`partial` 줄. 그 아래 구간 표(`overflow-x-auto`로 감싼다 — 목업). 표 = `w-full border-collapse text-[13px]`, `th`·`td`는 Task 5의 값. 칸: (`multi`면 「부하기」 — Task 5와 같이 `td` 안 `<span className="block max-w-[220px] truncate" title={workerLabel}>`) · 구간 · 길이 · 원인(`causeLong`, `whitespace-normal min-w-[170px]`) · 부하기 처리 지연 (최대) · 부하기 CPU · PC 전체 CPU · 스왑 (늘어난 양). 표는 `rows`의 앞 `INTERVAL_ROWS_SHOWN`줄만 그리고, 남은 줄이 있으면 표 아래 단추 `moreIntervals(남은 수)` — 누르면 모든 줄을 그리고 단추는 사라진다. 단추(목업 b `.more`): `<button type="button" className="mt-2 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[13px] font-semibold text-accent-600">`.
- `ReportView` 마운트: `<WorkerHealthSection runId={report.run.id} workerHealth={report.worker_health} basis={report.basis} />`.

- [ ] **Step 1: 테스트를 쓴다.** 입력은 `testdata/worker_health_report.json`을 읽어 고쳐 쓴다.

```ts
// reportView.test.ts
it("키가 없으면 옛 run", …)                 // sectionView(undefined, undefined) → { kind: "none", reason: "oldRun" }
it("모든 부하기가 old일 때만 옛 부하기", …)   // state none + workers [old, old] → oldWorker
it("값을 못 보낸 새 부하기만 있는 run", …)    // state none + workers [pending] + origin_ts 100 → { kind: "noSeconds", reason: "inWindow" } (「옛 버전 부하기」가 아니다)
it("origin_ts가 null이면 기록되지 않은 run", …) // { kind: "noSeconds", reason: "noWindow" } — workers가 pending뿐이어도
it("measured_seconds 0", …)                // { kind: "noSeconds", reason: "inWindow" } — head를 만들지 않는다(「NaN%」 없음)
it("과부하 없음: 최대 값 셋", …)             // ["부하기 처리 지연 최대 6.2ms","부하기 CPU 최대 14%","PC 전체 CPU 최대 33%"] (6_200µs · 140‰ · 330‰)
it("과부하 없음: 값이 없는 최대는 뺀다", …)
it("과부하: 머리 문장", …)                  // interval_count 2 · overloaded 34 · measured 300 → "부하기 과부하 구간 2곳 · 모두 34초 (측정한 5분의 11%)"
it("유지 구간 기준: 측정 구간 안 + 0초 안내", …) // in_window 52, basis.selected steady, window.start_ms 160_000, origin_ts 100 → inWindow "이 가운데 측정 구간 안: 52초", originNote "구간의 초는 실행 시작부터 셉니다. 측정 구간은 60초부터입니다."
it("전체 기준이면 안내가 없다", …)
it("구간은 긴 순 · 같으면 이른 순", …)        // 길이 [14, 20, 14(더 이른 시작)] → 20, 14(이른), 14
it("1초짜리 구간", …)                       // interval "42초", length "1초"
it("일부만 측정", …)                        // partial { total: 3, unmeasured: 1 }
it("그림을 고를 부하기는 과부하 초 많은 순, measured만", …)
// WorkerHealthSection.test.tsx
it("옛 run 한 줄", …)  it("과부하 없음 한 줄", …)
it("과부하: 경고와 표", …)                   // 한 대면 「부하기」 칸이 없다
it("여러 대면 「부하기」 칸", …)
it("구간 12곳: 10줄 + 「나머지 2곳 보기」 → 누르면 12줄, 단추 없음", …)
it("구간 10곳이면 단추가 없다", …)
it("기록되지 않은 run의 두 문장", …)          // noWindow → reportNoSecondsBody, inWindow → reportNoSecondsInWindow
it("여러 대 표의 긴 호스트 이름", …)          // 255자 이름: 「부하기」 칸 안 span에 max-w-[220px]·truncate, title이 전체 라벨
it("ReportView가 유효성 안내 바로 아래에 절을 그린다", …) // ReportView 기존 테스트 차림으로: 「부하기 상태」 제목이 ValidityBanner 자리 뒤 · VerdictPanel 앞
```

머리 문장의 「측정한 5분」: `durationText(300)` = `5분`. 목업의 「실행 시간 300초의 11%」와 글자가 다르다(spec R29의 「측정한 M초」를 `durationText`로 적은 것 — 8시간 run에서 「28,800초」보다 읽기 쉽다).

- [ ] **Step 2: 실패를 본다.** **Step 3: 구현한다.** **Step 4: 통과 + 게이트 셋**(기존 `ReportView` 테스트의 fixture에 `worker_health`가 없으면 「옛 run 한 줄」이 새로 그려진다 — 그 줄을 세는 단언이 깨지면 단언을 고친다, 줄을 숨기지 않는다).
- [ ] **Step 5: 커밋** — `feat(worker-overload): 리포트 부하기 상태 절 · 구간 표 (worker-overload B)`

---

### Task 7: 리포트 「초별 그림」 (US3)

**Files:**
- Create: `ui/src/components/workerHealth/secondsSeries.ts` · `ui/src/components/workerHealth/SecondsCharts.tsx`
- Test: `ui/src/components/workerHealth/__tests__/secondsSeries.test.ts` · `…/__tests__/SecondsCharts.test.tsx`
- Modify: `ui/src/components/workerHealth/WorkerHealthSection.tsx` (`ok`·`overloaded`에서 `chartWorkers`가 하나 이상이면 표 아래에)

**Interfaces:**
- Consumes: Task 2 `useWorkerHealthSeconds`·`WorkerSeconds` · Task 6 `ChartWorker`.
- Produces:

```ts
export type SwapUnit = "GB" | "MB";
export type SecondPoint = { x: number; delayMs: number; procPct: number | null; sysPct: number | null; swap: number | null };
export function swapUnitOf(w: WorkerSeconds): SwapUnit; // swap_used_bytes의 최대가 1_073_741_824 이상이면 "GB", 아니면(값이 없어도) "MB"
export type Band = { x1: number; x2: number };
export function secondsPoints(w: WorkerSeconds, unit: SwapUnit): SecondPoint[];
export function secondTicks(first: number, last: number): number[]; // 가로축 눈금(정수 초)
export const MAX_BANDS = 600;
export function overloadedBands(w: WorkerSeconds, maxBands?: number): Band[]; // maxBands 기본 MAX_BANDS
export function SecondsCharts({ runId, workers }: { runId: string; workers: ChartWorker[] }): JSX.Element;
```

- `secondsPoints`: `x = t[i]` · `delayMs = delay_max_us[i] / 1000` · `procPct`/`sysPct` = ‰ ÷ 10(`null`은 `null`) · `swap = swap_used_bytes[i]`를 `unit`이 `"GB"`면 1,073,741,824로, `"MB"`면 1,048,576으로 나눈 값(스왑이 작은 run에서 세로축 눈금이 「0.003」처럼 찍히지 않게 단위를 고른다).
- `overloadedBands`: `cause[i]`가 `null`이 아닌 초를 이어서 — `t`가 1씩 이어지는 동안 한 띠, `x1 = 첫 초 − 0.5`, `x2 = 끝 초 + 0.5`(1초짜리도 폭이 있게). 서버의 구간(4초 틈을 잇는다)과 다르다 — 여기서는 과부하였던 초만 칠한다(spec R29 「과부하 초에 옅은 바탕」). 그림 하나에 띠가 수천 개 그려지지 않게, `step = Math.ceil((t[끝] − t[0] + 1) / maxBands)`가 2 이상이면 사이의 초 수(`다음 띠의 첫 초 − 앞 띠의 끝 초 − 1` — `t`의 값으로 센다, 줄이 없는 초도 센다)가 `step`보다 적은 이웃 띠를 하나로 합친다(화면에서 붙어 보이는 띠 — 600초 이하인 run은 `step`이 1이라 합치지 않는다). 값(선)은 묶지 않는다.
- `SecondsCharts`: `<details>`(Task 5의 `details`·`summary` 값) — `summary` = `secondsTitle` + 옅은 글자 `secondsSub`. **처음에는 닫혀 있고, 열기 전에는 조회하지 않는다**(`onToggle`로 열림을 기억해 `useWorkerHealthSeconds(runId, 고른 부하기, 열림)`). 한 번 연 뒤 닫아도 받은 값은 React Query가 쥐고 있다.
  - 부하기가 둘 이상이면 위에 고르기: `<label>` `pickWorker` + `ui/src/components/ui/Select.tsx`(`compact`), 선택지 = `pickOption(label, overloadedSeconds > 0 ? durationText(overloadedSeconds) : null)`, 처음 값 = `workers[0]`. 한 대면 고르기를 그리지 않는다.
  - 불러오는 중 `secondsLoading` · 실패 `secondsFailed`(`Callout variant="error"`) · `t`가 빈 배열 `secondsEmpty`.
  - 그림 셋을 세로로(목업 b ④ 안 A), 각각 `ResponsiveContainer width="100%"` 높이 160 · 160 · 130, recharts `LineChart`(`isAnimationActive={false}` · `dot={false}` · `XAxis dataKey="x" type="number" domain={[-0.5, (max: number) => max + 0.5]} ticks={secondTicks(t[0], t[끝])}`) — 선례 `ui/src/components/report/TimeSeriesChart.tsx`. 가로축을 양쪽으로 0.5씩 넓히는 까닭: recharts의 `ReferenceArea`는 축 범위를 벗어나면 통째로 그리지 않는다(기본 `ifOverflow="discard"`) — 0초에서 시작하거나 마지막 초에서 끝나는 띠가 사라진다. 띠의 `ifOverflow`는 건드리지 않는다. 범위를 고정하면 recharts가 눈금을 범위의 양 끝(-0.5 · 59.5 …)에 찍으므로 눈금은 `secondTicks`로 직접 준다.
  - `secondTicks(first, last)`: `step` = `[1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200]` 가운데 `(last − first) / step ≤ 6`인 가장 작은 값(없으면 `3600 × Math.ceil((last − first) / 6 / 3600)`), 눈금 = `first` 이상 `last` 이하인 `step`의 배수.
    1. `chartDelay`: 선 `delayMs`(`#4f46e5`) · 세로축은 recharts 기본 범위 그대로 · `ReferenceLine y={STALL_US / 1000} ifOverflow="extendDomain"`(`#f59e0b`, `strokeDasharray="4 3"`, 라벨 `50ms`) — 처리 지연이 50ms 아래인 run에서도 축이 50을 담아 기준선이 그려지고, 눈금은 recharts가 고른 깔끔한 값으로 남는다(범위를 함수로 고정하면 맨 위 눈금이 「62.3」 같은 날것 최대값이 된다).
    2. `chartCpu`: 선 `procPct`(`#4f46e5`) · `sysPct`(`#0f766e`) · `YAxis domain={[0, 100]}` · `ReferenceLine y={CPU_SATURATED_PERMILLE / 10}`(라벨 `90%`). 아래 범례: 부하기 CPU · PC 전체 CPU · 옅은 네모 `legendOverloaded`.
    3. `chartSwap(unit)`: 선 `swap`(`#4f46e5`) · `YAxis allowDecimals={unit === "GB"}`.
  - 세 그림의 가로축 눈금 글자는 목업대로 「0초 · 60초 …」: `tickFormatter={ko.workerHealth.tickSeconds}`.
  - 세 그림 모두 `overloadedBands`마다 `ReferenceArea x1 x2 fill="#fef3c7" fillOpacity={1} stroke="none"`(선보다 먼저 그린다). 각 그림은 `role="img"` + `aria-label={chartAria(이름)}`인 `div`로 감싼다.

- [ ] **Step 1: 테스트를 쓴다**

```ts
// secondsSeries.test.ts — 입력은 testdata/worker_health_seconds.json의 workers[0]을 고쳐 쓴다
it("점: 단위 바꾸기와 null", …)      // delay 2_100 → 2.1, proc 250 → 25, sys null → null, swap 1_073_741_824 → unit "GB"면 1 · "MB"면 1024
it("스왑 단위", …)                   // 최대 1_073_741_824 → "GB" · 최대 1_073_741_823 → "MB" · 모두 null → "MB"
it("띠: 이어진 과부하 초는 하나", …)   // t [0,1,2,3,4], cause [null,x,x,null,x] → [{x1:0.5,x2:2.5},{x1:3.5,x2:4.5}]
it("띠: 초가 건너뛰면 끊는다", …)      // t [10,11,15], cause [x,x,x] → [{9.5,11.5},{14.5,15.5}]
it("띠: 과부하가 없으면 빈 배열", …)
it("눈금: 정수 초", …) // secondTicks(0,59) → [0,10,20,30,40,50] · (0,599) → [0,120,240,360,480] · (0,28799) → [0,7200,14400,21600] · (0,0) → [0] · (3,9) → [3,4,5,6,7,8,9] · (3,20) → [5,10,15,20]
it("띠: 첫 초와 마지막 초의 과부하", …) // t [0,1,2], cause [x,null,x] → [{x1:-0.5,x2:0.5},{x1:1.5,x2:2.5}]
it("띠: 600초 이하는 합치지 않는다", …)  // t 0..599, 짝수 초만 과부하 → 띠 300개
it("띠: 긴 run은 붙어 보이는 띠를 합친다", …)
// t 0..1199(step 2), 짝수 초만 과부하(사이 1초 < 2) → 띠 하나 {x1:-0.5, x2:1198.5}
// t 0..1199, 0·1초와 4·5초만 과부하(사이 2초, 2 < 2 아님) → 띠 둘
// t 0..28799, 짝수 초만 과부하 → 띠 하나 (길이 ≤ MAX_BANDS)
// SecondsCharts.test.tsx — recharts는 jsdom에서 크기가 0이라 그림 안은 보지 않는다(선례: 리포트 그림 테스트). 조회와 글자만.
it("열기 전에는 조회하지 않는다", …)   // fetch 0번 → summary 클릭 → 1번, 주소에 worker_id=<첫 부하기>
it("부하기를 바꾸면 그 부하기로 다시 조회", …)
it("한 대면 고르기가 없다", …)
it("고르기 선택지에 과부하였던 시간", …) // "부하기 2 · qa-pc-07 (과부하 34초)" / 과부하 0인 부하기는 라벨만
it("조회 실패", …)                    // secondsFailed가 보인다
it("줄이 없는 부하기", …)              // t [] → secondsEmpty
it("그림 셋의 이름표", …)              // getByRole("img", { name: "초별 부하기 처리 지연 (ms) 그림" }) · "초별 CPU (PC 전체에 대한 %) 그림" · "초별 스왑 (MB) 그림"(스왑 최대가 1GiB 아래인 입력)
```

- [ ] **Step 2: 실패를 본다.** **Step 3: 구현한다.** **Step 4: 통과 + 게이트 셋.**
- [ ] **Step 5: 실제 브라우저에서 띠와 기준선을 센다(jsdom은 그림 안을 못 본다).** Task 4 Step 5의 차림으로 60초 run을 둘 만든다 — ① 처음부터 끝까지 `yes`를 띄워 둔 run(과부하가 첫 초·마지막 초에 닿는다) ② 한가한 run(처리 지연 최대가 50ms 아래). 리포트에서 「초별 그림」을 펴고 Playwright `evaluate`로 센다: 그림마다 `.recharts-reference-area`의 수 == 조회 응답으로 계산한 `overloadedBands`의 길이(①은 1 이상), 처리 지연 그림과 CPU 그림의 `.recharts-reference-line` 수 == 1(②에서도), 가로축 눈금 글자(`.recharts-xAxis .recharts-cartesian-axis-tick-value`)가 모두 `/^\d+초$/`이고, 처리 지연 그림의 세로축 눈금 글자가 모두 정수다. 다르면 고친다. 목업 b ④ 안 A와 나란히 찍어 글자·색·순서를 맞댄다.
- [ ] **Step 6: 커밋** — `feat(worker-overload): 리포트 초별 부하기 상태 그림 (worker-overload B)`

---

### Task 8: 라이브 확인 · 극단값 · 문서

코드를 고치는 task가 아니다 — 확인하고 적는다. 어긋나면 덮지 않고 고치거나(화면) 멈춰 보고한다(판정).

**Files:**
- Modify: `docs/dev/worker-health.md` (「API」 표의 초별 줄 줄 · 「알려진 한계」 · 「아직 없는 것」 · 새 절 「화면 (조각 B)」)
- Modify: `crates/controller/CLAUDE.md`(worker-overload 줄에 한 문장) · `ui/CLAUDE.md` 또는 `ui/src/components/report/CLAUDE.md`(함정이 나왔을 때만)

- [ ] **Step 1: 차림.** 워크트리 루트에서 `cargo build --release -p handicap-controller -p handicap-worker` → `pnpm --dir ui build` → 워크트리 바이너리로 컨트롤러(`--ui-dir ui/dist`, 빈 포트를 `lsof`로 확인)와 keep-alive 응답기를 띄운다. 띄운 pid를 모두 적는다.

- [ ] **Step 2: US별 확인(Playwright, 보이는 값은 스크린샷 + rect로).**

| US | 하는 일 | 보여야 하는 것 |
|---|---|---|
| US1 | 한 대 run 120초. 40초쯤 `yes > /dev/null` × 코어 수, 80초쯤 그 pid들을 죽인다 | 정상 띠(값 다섯) → 경고(「과부하였던 시간」이 늘어난다) → 다시 정상 띠 |
| US2 | 위 run의 경고 | 원인 「이 PC의 다른 프로그램이 자원을 사용 중입니다」 + 조치 문장. A2 실측의 「스스로 과부하」 상황(`docs/superpowers/specs/2026-12-12-worker-overload-probe/real-a2/a2_run.py`가 쓴 run 설정)으로 한 번 더 → 「부하량이 이 PC의 처리 한계를 넘었습니다」 |
| US3 | 위 두 run의 리포트 + 한가한 run의 리포트 + 이 기능 전에 만든 run(메인 체크아웃의 옛 DB를 복사해 열거나, `run_workers` 줄 없이 심은 run) | 경고 + 구간 표 + 펼친 초별 그림 셋(과부하 초에 옅은 바탕, 50ms·90% 선) / 「부하기 과부하 없음 — …」 / 「부하기 상태를 측정하지 않은 run」 |
| US3 | 유지 구간 run(상승 시간 + 앞부분 버림)을 과부하와 함께 돌려 기준을 바꿔 본다 | 「이 가운데 측정 구간 안」 줄과 0초 안내가 유지 구간 기준에만. 구간의 초는 두 기준에서 같다 |
| US4 | 풀 모드 부하기 3대(같은 PC) run + 한 대를 `kill -STOP`(pid 적기) → `kill -CONT` | 「부하기 3대 가운데 …」 머리 · 표가 스스로 펼쳐짐 · 그 부하기 「값이 오지 않음」 · 값 「—」. 리포트 표에 「부하기」 칸, 초별 그림에서 부하기 고르기 |
| — | 실행 중 띠가 깜박이지 않는지: 60초 run 동안 1초마다 띠의 유무를 적는다 | 처음 값이 온 뒤로 끝까지 「있음」 |

- [ ] **Step 3: 극단값(R32, working-rules §4).** **컨트롤러를 띄운 뒤에** DB에 직접 심은 run으로(띄울 때 `mark_orphans_failed`가 `running`인 run을 실패로 바꾼다 — `crates/controller/src/in_process.rs`. 심는 SQL은 `crates/controller/tests/worker_health_live_cost_test.rs`의 넣는 법) — 실행 중 화면도 `status = 'running'`으로 심은 run으로 본다(`worker_health_live`는 DB의 줄로 `normal`·`overloaded`·`pending`·`old`를 낸다. `silent`·`finished`는 코디네이터 메모리가 있어야 나오므로 Step 2의 US4에서 본다).
  - 부하기 9대 · 호스트 이름 255자(한글·공백 없는 영문 둘 다) · 처리 지연 9,999,999µs · 메모리 1TiB · 스왑 증가 512GiB.
  - 구간 50곳(한 대) · 구간 50곳(9대에 나뉨).
  - 재는 것: 화면 폭 1280·1024·768에서 ① 띠·경고·표·구간 표의 `scrollWidth > clientWidth`인 요소(가로 스크롤을 둔 표 감싸개는 빼고) ② 이웃 값 칸끼리의 rect 교차 ③ 255자 이름 칸의 폭이 220px 이하이고 `title`이 전체 글자인지 ④ 「나머지 40곳 보기」를 누른 뒤 표 50줄. 넘침·겹침이 있으면 결함이다 — 고친다.

- [ ] **Step 4: 8시간 × 9대 run의 리포트와 초별 그림.** 띄운 컨트롤러의 DB에 끝난 run 둘을 스크래치 폴더의 스크립트(`sqlite3` — `runs`·`run_workers`·`run_worker_health_seconds`·지표 창, 넣는 값은 `worker_health_live_cost_test.rs`와 같게 9대 × 28,800초)로 심는다: ⓐ 그 테스트의 값 그대로 ⓑ 한 부하기가 **49초마다 1초** 과부하(`(ts − run의 첫 초) % 49 == 0`인 초만 `sys_cpu_permille` 950, 나머지 100 — `step`이 48이라 합쳐지지 않아 띠가 588개: `node -e 'console.log(Math.ceil(28800/600), Math.ceil(28800/49))'` → `48 588`). 리포트를 열고 「초별 그림」을 편다. 적는 것(run마다): 리포트 응답 시간(`GET /api/runs/{id}/report` — 이 경로는 지금도 run의 모든 줄을 한 번에 읽는다) · 초별 줄 조회 응답 시간과 바이트 · 펼친 뒤 그림 셋이 다 그려질 때까지의 시간(Playwright `performance.now()` 차이) · 부하기를 바꿀 때의 시간 · ⓑ에서 그림마다 `.recharts-reference-area`의 수(588이어야 한다). 5초를 넘으면 멈춰 보고한다(그림을 묶어 줄일지는 사용자 결정 2에 걸려 있다).

- [ ] **Step 5: 문서.** `docs/dev/worker-health.md` — API 표의 초별 줄 줄을 `?worker_id=` 꼴로(400·404 포함), 「알려진 한계」의 「초별 줄 조회에 상한이 없다」를 「초별 줄 조회는 부하기 한 대씩 — 리포트(`worker_health`)는 지금도 run의 모든 줄을 한 번에 읽는다」로 고쳐 Task 1 Step 7의 실측(최대 바이트 · 응답 바이트 · 「Rust 할당만 센다」)과 Step 4의 리포트 응답 시간을 적는다, 「알려진 한계」에 셋을 더한다(① 경고의 「모두 S초」는 과부하였던 초의 수이고 구간 표의 「길이」는 4초 틈을 이은 길이라, 표의 길이를 더한 값이 더 클 수 있다 ② 「부하기 N」 번호는 `run_workers`의 `worker_id` 순서 — 지표를 한 줄도 못 보낸 부하기가 있으면 리포트 「워커별」 표의 「워커 N」과 어긋난다 ③ 다른 PC가 섞인 여러 대 run은 라이브로 보지 못했다 — 같은 PC 세 대와 테스트로만), 「호스트 이름의 글자를 지우지 않는다」를 「저장할 때 제어·방향 제어 글자를 U+FFFD로 바꾼다」로, 「아직 없는 것」에서 화면을 뺀다, 새 절 「화면 (조각 B)」에 글자 규칙 표(Task 2) · 띠의 상태별 모양 · 「키가 한 번 빠져도 마지막 값」 · 「구간의 초는 늘 실행 시작부터」 · Step 2–4의 실측을 적는다. 하지 않은 둘(이 plan 「더하거나 좁힌 것」 10)은 「알려진 한계」에 그대로 둔다.

- [ ] **Step 6: 뒷정리 + 커밋.** 적어 둔 pid만 죽이고(`pgrep -f`로 남은 것이 없는지 본다), 임시 DB를 지운다. `docs(worker-overload): 화면 문서 + B 실측 (worker-overload B)`.

---

## 끝난 뒤 (orchestrator)

- 최종 리뷰 `handicap-reviewer` — 와이어 1:1(초별 줄 응답 ↔ Zod, `testdata/worker_health_seconds.json`·`worker_health_constants.json`을 두 쪽이 읽는지) · `ko.ts` 경유 · 목업 대조.
- 보안 표면: 호스트 이름이 새 화면에 그려지고 조회에 새 쿼리 인자가 생겼다 → `finish-slice` §0 grep 결과와 무관하게 `security-reviewer`.
- `/finish-slice` — roadmap 새 §B(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1)에 「이 plan이 spec에 더하거나 좁힌 것」을 「사용자 확인 대기」로, 그 10번의 하지 않은 둘을 연기로 옮긴다.
