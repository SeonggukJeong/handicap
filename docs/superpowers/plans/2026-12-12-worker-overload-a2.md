# 부하기 과부하 표시 조각 A2 (판정·API) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A1이 저장한 부하기 초별 상태를 컨트롤러가 판정해(과부하 여부·원인·구간) 리포트 JSON, 초별 줄 조회, 실행 중 run 응답으로 내놓는다. 화면은 이 조각에 없다(조각 B).

**Architecture:** 판정은 DB·시계를 읽지 않는 순수 모듈 `crates/controller/src/worker_health.rs` 한 곳에 둔다. API 층(`api/runs.rs`·새 `api/worker_health.rs`)이 줄을 읽어 그 모듈에 넘기고 결과를 싣는다. 실행 중 「값이 오지 않음」은 코디네이터가 부하기별로 적어 둔 마지막 수신 시각으로 가린다.

**Tech Stack:** Rust(axum 0.8 · sqlx SQLite · serde) · TypeScript(Zod — 와이어 거울만)

**Spec:** `docs/superpowers/specs/2026-12-12-worker-overload-design.md` — 이 plan은 §4와 §5의 R17b–R24를 구현한다. US1–US4의 화면 쪽은 조각 B이고, 이 조각은 그 화면이 읽을 값을 만든다(US1·US2 = Task 5·6의 `worker_health_live`, US3 = Task 1–4의 `worker_health`, US4 = 두 응답의 부하기별 목록).

REVIEW-GATE: APPROVED

## Global Constraints

- 엔진(`crates/engine`)·워커(`crates/worker`)·proto·마이그레이션은 한 줄도 바꾸지 않는다.
- `ui/src`는 `ui/src/api/schemas.ts`와 그 테스트만 바꾼다(`ReportSchema`가 `.strict()`라 새 키를 모르면 리포트 화면이 깨진다). 화면 컴포넌트·`ko.ts`는 건드리지 않는다.
- 상수는 spec §4.1의 값 그대로, **판정 모듈 한 곳에만** 적는다: `CPU_SATURATED_PERMILLE = 900` · `STALL_US = 50_000` · `SWAP_GROWTH_BYTES = 67_108_864` · `SWAP_WINDOW_S = 10` · `MERGE_GAP_S = 4` · `LIVE_WINDOW_S = 5` · `LIVE_SILENT_MS = 5_000`(spec의 `LIVE_SILENT_S = 5`를 ms로 적은 것 — 5.9초를 5초로 내려 읽지 않으려고). SQL에 필요한 기준값은 그 상수를 bind한다(숫자를 다시 적지 않는다).
- CPU 기준 900‰와 「CPU만 넘어도 과부하」는 사용자 결정이다(2026-12-12, A1 실측을 본 뒤 — 「90% 유지」·「부하기 과부하로 말함」). 실측이 어긋나도 상수를 고쳐 덮지 않고 멈춰 보고한다.
- 읽을 때 `*_cpu_permille`은 0–1000으로 자르고, 묶음 CPU 합은 `saturating_add`(§B132 (4)).
- run의 끝 시각(`ended_at`, ms)이 있으면 `ts_second > ended_at / 1000`인 줄은 읽지 않는다(§B132 (1)).
- 없는 값은 0이 아니라 `None` → JSON `null`. 이 기능 전의 run(`run_workers` 줄 0개)은 리포트·run 응답에 **키 자체가 없다**(옛 run의 JSON 바이트가 그대로 — `tests/old_run_bytes_test.rs`).
- 호스트 이름은 부하기가 보낸 글자 그대로다 — 로그에는 `?`(Debug)로만 찍는다.
- 낱말(문서·주석): 「부하기 과부하」·「부하기 처리 지연」. 「밀렸다」류 금지(`docs/dev/working-rules.md` §8). 결함을 변호하는 주석 금지(§7).
- 값은 정확하게 — ≈·「약」 금지, 숫자마다 그것을 낸 명령.
- 커밋: `git commit -F <메시지 파일>` 단독 호출(파이프·`&&`·`;` 금지), `--no-verify` 금지, 커밋 전 `git diff --cached --name-only`. cargo 영향 커밋은 수 분 — implementer는 FOREGROUND 한 번(timeout 600000ms), 그동안 다른 cargo 금지. 커밋 전에 `cargo build -p handicap-worker`를 끝내 둔다. 메시지 끝 줄은 그 세션의 attribution 지시가 주는 줄 그대로.
- 프로세스를 죽일 때는 **띄우며 적어 둔 pid만**(`pkill`·`killall`·`kill $(lsof …)` 금지).
- `tdd-guard`: 각 task의 첫 편집은 테스트다. `ui/src`를 건드리는 task(3·6)는 UI 테스트 스텝이 먼저다.

## Review Focus

1. 기준점보다 앞선 줄만 있는 부하기(시계가 늦은 다른 PC) → 과부하 초·구간 0, 측정 여부는 `measured`, 패닉 없음. — Task 2 `rows_before_origin_are_not_judged`
2. `sys_cpu_permille`이 4,294,967,295 같은 값·음수 → 1000·0으로 잘려 판정되고 넘침 없음. — Task 1 `cpu_values_are_clamped`
3. run이 끝난 뒤 들어온 줄(풀 부하기가 옛 run id로 보냄) → 리포트·초별 조회 어디에도 안 보인다. — Task 2 `rows_after_end_are_ignored`
4. 여러 대 run에서 먼저 끝난 부하기 → 실행 중 값에서 「값이 오지 않음」도 「과부하」도 아닌 `finished`. — Task 5 `finished_worker_is_neither_silent_nor_overloaded`
5. 지표 창이 아직 없는 실행 초반 → `worker_health_live`가 상태·값은 내고 초 수 0·스왑 증가 `null`. — Task 5 `no_origin_still_reports_state`

---

## 이 plan이 spec에 더하거나 좁힌 것 (구현 뒤 roadmap §B133 「사용자 확인 대기」로 옮긴다)

1. **이 기능 전의 run은 `worker_health` 키가 없다**(R19의 넷째 상태를 값이 아니라 키 없음으로). 까닭: 옛 run의 리포트 JSON 바이트를 지킨다. 화면(B)은 키 없음을 「부하기 상태를 측정하지 않은 run」으로 읽는다.
2. **초별 줄 조회는 부하기별 「칸마다 배열」 모양**(R21) — 9대 × 8시간 = 259,200줄을 줄마다 객체로 내면 키 이름이 줄 수만큼 되풀이된다.
3. **실행 중 상태에 `finished`를 더했다**(§4.5에 없음) — 여러 대 run에서 먼저 끝난 부하기는 줄을 더 보내지 않는다. 그대로 두면 「값이 오지 않음 — 멈췄을 수 있습니다」라는 틀린 말을 한다. 조각 B의 목업에 없는 상태다(B plan 전에 사용자에게 문구를 묻는다).
4. **`worker_health`는 리포트 JSON(`BasisBlock::Attach`)에만 붙인다** — CSV·XLSX·비교 내보내기 경로는 줄을 읽지 않는다(spec §3이 내보내기를 범위 밖으로 뒀다).
5. **run 끝 뒤의 줄을 읽지 않는다**(§B132 (1)의 해소).
6. **JSON 내려받기에 호스트 이름이 실린다** — 리포트 화면의 「JSON」 내려받기(`ui/src/components/report/ReportView.tsx`의 `downloadJson(…, report)`)는 리포트를 통째로 저장하므로, Task 3 뒤에는 그 파일에 `worker_health`(호스트 이름 포함)가 들어간다. 사용자 결정(2026-12-12): 「그대로 둔다」 — 문서에 적고 조각 B에서 화면과 함께 다시 본다.
7. **첫 상태 값을 받기 전에는 「값이 오지 않음」이 아니라 `pending`**(사용자 결정 2026-12-12 — spec R17b·§4.5를 고쳐 적었다). 부하기는 데이터셋을 다 받은 뒤에 재기 시작하므로(`crates/worker/src/lib.rs`의 `load_datasets` → `health::start`), 구성원이 된 시각부터 세면 큰 데이터셋 run이 시작하자마자 틀린 경고를 낸다. 비용: 처음부터 멈춘 부하기는 「값이 오지 않음」이 아니라 `pending`으로 보인다 — 부하기 한 대 run은 기존 시작 감시가 run을 실패로 끝내지만, 시작 감시의 `first_load`는 run에 하나라(`grpc/coordinator.rs`) 여러 대 run에서 한 대만 멈추면 다른 부하기의 첫 지표가 감시를 풀어, 그 부하기는 run이 끝나거나 backstop 기한(run 길이 + 기본 120초)이 걸릴 때까지 `pending`이다. 해소: 부하기가 데이터셋을 받기 전부터 재게 하거나(부하기 변경), 다른 부하기가 값을 보내기 시작한 뒤 일정 시간 `pending`이면 `silent`로 올린다.
8. 코디네이터 메모리 표에 run이 없는 동안(run이 끝나 표를 떠난 직후·컨트롤러 재시작 뒤)에는 마지막 수신 시각을 몰라 `silent`가 나오지 않는다.
9. `run_workers`에 없는 `worker_id`의 줄은 읽지 않는다(A1의 받기가 구성원만 받으므로 정상 경로에는 없다).
10. spec R14의 「옛 부하기 흉내 run은 리포트 JSON이 이 기능 전과 같다」는 A1까지의 말이다 — A2 뒤 그런 run의 리포트에는 `worker_health`(`state: "none"`)가 생긴다.
11. `LIVE_SILENT_S = 5`(초)를 `LIVE_SILENT_MS = 5_000`으로 적었다. R24의 ⑤만 30초가 아니라 90초로 돌린다(A1에서 메모리를 채우는 프로그램이 68초 걸렸다).
12. 리포트의 `origin_ts`는 run 전체의 첫 지표 초다. 유지 구간 기준 리포트의 그림은 유지 구간 첫 초를 0으로 그리므로 두 0초가 다르다 — B가 구간 표의 초를 어떻게 적을지 정한다.

---

## File Structure

| 파일 | 일 |
|---|---|
| `crates/controller/src/worker_health.rs` (새) | 상수 · 한 초 판정 · 구간 · 리포트 값 · 실행 중 값 (순수) |
| `crates/controller/src/lib.rs` | `pub mod worker_health;` |
| `crates/controller/src/store/worker_health.rs` | 읽기 셋 더함(가장 새 줄들 · 과부하 초 수 · 첫 스왑) |
| `crates/controller/src/store/metrics.rs` | `first_metric_second` |
| `crates/controller/src/report.rs` | `ReportJson.worker_health` |
| `crates/controller/src/api/runs.rs` | 리포트에 붙이기 · `RunResponse.worker_health_live` |
| `crates/controller/src/api/worker_health.rs` (새) | `GET /api/runs/{id}/worker-health/seconds` · 실행 중 값 조립 |
| `crates/controller/src/app.rs` | 새 경로 |
| `crates/controller/src/grpc/coordinator.rs` · `coordinator/worker_health.rs` | 마지막 수신 시각(R17b) · `health_liveness` |
| `crates/controller/tests/worker_health_api_test.rs` (새) | 리포트·초별 조회·실행 중 응답 |
| `crates/controller/tests/worker_health_report_test.rs` | A1의 「리포트가 그대로」 단언을 A2의 값으로 바꿈 |
| `crates/controller/tests/worker_health_live_cost_test.rs` (새, `#[ignore]`) | R23 |
| `testdata/worker_health_report.json` · `testdata/worker_health_live.json` · `testdata/worker_health_seconds.json` (새) | Rust ↔ UI 와이어 고정 |
| `ui/src/api/schemas.ts` · `ui/src/api/__tests__/workerHealth.test.ts` (새) | Zod 거울 |
| `docs/dev/worker-health.md` · `docs/adr/0068-worker-health-measurement.md` · `crates/controller/CLAUDE.md` | 문서 |

---

### Task 1: 한 초 판정 (순수)

**Files:**
- Create: `crates/controller/tests/worker_health_judge_test.rs`, `crates/controller/src/worker_health.rs`
- Modify: `crates/controller/src/lib.rs` (`pub mod worker_health;` — `validity` 다음 줄)

**Interfaces:**
- Consumes: `crate::store::worker_health::HealthSecondRow`(칸: `worker_id, ts_second, delay_max_us: i64, proc_cpu_permille, sys_cpu_permille, proc_mem_bytes, used_mem_bytes, swap_used_bytes: Option<i64>`).
- Produces:

```rust
pub const CPU_SATURATED_PERMILLE: i64 = 900;
pub const STALL_US: i64 = 50_000;
pub const SWAP_GROWTH_BYTES: i64 = 67_108_864;
pub const SWAP_WINDOW_S: i64 = 10;
pub const MERGE_GAP_S: i64 = 4;
pub const LIVE_WINDOW_S: i64 = 5;
pub const LIVE_SILENT_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause { Memory, Load, OtherPrograms, Unknown }   // 선언 순서 = 동률일 때의 순서

/// 0..=1000으로 자른다. `None`은 `None`.
pub fn clamp_permille(v: Option<i64>) -> Option<i64>;

/// 부하기마다 묶음 번호. 호스트 이름이 같고 비어 있지 않으면 같은 번호, `None`·빈 글자는 혼자.
pub fn bundle_index(hostnames: &[Option<&str>]) -> Vec<usize>;

/// 묶음마다 `ts_second → 그 초의 부하기 CPU 합`(자른 값, `saturating_add`, 값·줄 없으면 0).
/// `rows[i]`는 i번째 부하기의 줄.
pub fn bundle_cpu(rows: &[&[HealthSecondRow]], bundle_of: &[usize]) -> Vec<HashMap<i64, i64>>;

/// 한 부하기의 줄(`ts_second` 오름차순)마다 원인. 과부하가 아니면 `None`.
pub fn judge_seconds(rows: &[HealthSecondRow], bundle_cpu: &HashMap<i64, i64>) -> Vec<Option<Cause>>;
```

규칙(spec §4.2): C = 자른 `sys_cpu_permille ≥ 900`(없으면 거짓) · S = `delay_max_us ≥ 50_000` · M = 그 부하기의 `[t, t+10]` 줄의 스왑 최대 − `[t−10, t]` 줄의 스왑 최소 ≥ 64MiB(스왑 값이 있는 줄만, 어느 쪽이든 값이 없으면 거짓). 원인: S∧M → `Memory` / C ∧ `묶음 CPU(t) × 2 ≥ 자른 sys` → `Load` / C → `OtherPrograms` / S → `Unknown` / 그 밖 → `None`. M의 두 구간은 `ts_second`로 이분 탐색해 잡는다(초당 한 줄이라 구간마다 11줄 이하).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — 순서가 `tdd-guard`에 걸린다: **먼저** 통합 테스트 파일 `crates/controller/tests/worker_health_judge_test.rs`를 만든다(이 파일이 있어야 `lib.rs` 편집이 열린다). 내용은 상수 일곱을 바깥 경로로 고정하는 테스트 하나:

```rust
use handicap_controller::worker_health as wh;

#[test]
fn constants_match_spec_4_1() {
    assert_eq!(wh::CPU_SATURATED_PERMILLE, 900);
    assert_eq!(wh::STALL_US, 50_000);
    assert_eq!(wh::SWAP_GROWTH_BYTES, 64 * 1024 * 1024);
    assert_eq!(wh::SWAP_WINDOW_S, 10);
    assert_eq!(wh::MERGE_GAP_S, 4);
    assert_eq!(wh::LIVE_WINDOW_S, 5);
    assert_eq!(wh::LIVE_SILENT_MS, 5_000);
}
```

그다음 `lib.rs`에 `pub mod worker_health;` 줄을 더하고, `worker_health.rs`를 `#[cfg(test)] mod tests`만 든 채로 만든다(본문 함수·상수는 아직 없음). 줄 도우미 `fn row(ts: i64, delay: i64, proc_: Option<i64>, sys: Option<i64>, swap: Option<i64>) -> HealthSecondRow`(`worker_id = "w"`, 메모리 두 칸 `None`).

```rust
const MIB64: i64 = 67_108_864;

#[test]
fn c_threshold_is_900() {
    let b = HashMap::new();
    assert_eq!(judge_seconds(&[row(0, 0, None, Some(900), None)], &b), vec![Some(Cause::OtherPrograms)]);
    assert_eq!(judge_seconds(&[row(0, 0, None, Some(899), None)], &b), vec![None]);
    assert_eq!(judge_seconds(&[row(0, 0, None, None, None)], &b), vec![None]);
}

#[test]
fn s_threshold_is_50ms() {
    let b = HashMap::new();
    assert_eq!(judge_seconds(&[row(0, 50_000, None, None, None)], &b), vec![Some(Cause::Unknown)]);
    assert_eq!(judge_seconds(&[row(0, 49_999, None, None, None)], &b), vec![None]);
}

#[test]
fn cpu_values_are_clamped() {
    assert_eq!(clamp_permille(Some(4_294_967_295)), Some(1000));
    assert_eq!(clamp_permille(Some(-5)), Some(0));
    assert_eq!(clamp_permille(None), None);
    // 묶음 CPU 500, sys 4,294,967,295 → 1000으로 잘려 500 × 2 ≥ 1000 → load
    let b = HashMap::from([(0_i64, 500_i64)]);
    assert_eq!(judge_seconds(&[row(0, 0, Some(500), Some(4_294_967_295), None)], &b), vec![Some(Cause::Load)]);
}

#[test]
fn load_share_boundary() {
    // sys 900: 묶음 450 → load, 449 → other_programs
    assert_eq!(judge_seconds(&[row(0, 0, None, Some(900), None)], &HashMap::from([(0, 450)])), vec![Some(Cause::Load)]);
    assert_eq!(judge_seconds(&[row(0, 0, None, Some(900), None)], &HashMap::from([(0, 449)])), vec![Some(Cause::OtherPrograms)]);
}

#[test]
fn memory_needs_stall_and_swap_growth() {
    // 0..=30초, 스왑은 15초부터 64MiB. 큰 멈춤은 5초·4초·26초.
    let mk = |stalls: &[i64]| -> Vec<HealthSecondRow> {
        (0..=30).map(|t| row(t, if stalls.contains(&t) { 60_000 } else { 0 }, None, None, Some(if t >= 15 { MIB64 } else { 0 }))).collect()
    };
    let b = HashMap::new();
    let v = judge_seconds(&mk(&[5]), &b);   // [5,15] 최대 64MiB − [-5,5] 최소 0
    assert_eq!(v[5], Some(Cause::Memory));
    let v = judge_seconds(&mk(&[4]), &b);   // [4,14] 최대 0
    assert_eq!(v[4], Some(Cause::Unknown));
    let v = judge_seconds(&mk(&[26]), &b);  // [16,26] 최소 64MiB
    assert_eq!(v[26], Some(Cause::Unknown));
    assert_eq!(v.iter().filter(|c| c.is_some()).count(), 1);
}

#[test]
fn swap_growth_one_byte_short_is_not_memory() {
    let rows = vec![row(0, 60_000, None, None, Some(0)), row(1, 0, None, None, Some(MIB64 - 1))];
    assert_eq!(judge_seconds(&rows, &HashMap::new())[0], Some(Cause::Unknown));
}

#[test]
fn swap_missing_is_not_memory() {
    let rows = vec![row(0, 60_000, None, None, None), row(1, 0, None, None, Some(MIB64))];
    assert_eq!(judge_seconds(&rows, &HashMap::new())[0], Some(Cause::Unknown)); // [−10,0]에 값 없음
}

#[test]
fn memory_wins_over_cpu() {
    let rows = vec![row(0, 60_000, Some(900), Some(1000), Some(0)), row(1, 0, None, None, Some(MIB64))];
    assert_eq!(judge_seconds(&rows, &HashMap::from([(0, 900)]))[0], Some(Cause::Memory));
}

#[test]
fn bundles_by_hostname() {
    assert_eq!(bundle_index(&[Some("a"), Some("b"), Some("a"), None, Some(""), None]), vec![0, 1, 0, 2, 3, 4]);
}

#[test]
fn bundle_cpu_sums_same_second() {
    let w0 = vec![row(10, 0, Some(300), None, None), row(11, 0, None, None, None)];
    let w1 = vec![row(10, 0, Some(200), None, None), row(12, 0, Some(5_000), None, None)];
    let sums = bundle_cpu(&[&w0, &w1], &[0, 0]);
    assert_eq!(sums.len(), 1);
    assert_eq!(sums[0].get(&10), Some(&500));
    assert_eq!(sums[0].get(&11).copied().unwrap_or(0), 0);
    assert_eq!(sums[0].get(&12), Some(&1000)); // 5,000 → 1000으로 자름
}
```

실측 고정 테스트(A1이 모은 원본 — 값은 2026-12-12 `python3 -I`로 spec §4.2를 그대로 옮겨 센 것): CSV를 `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/superpowers/specs/2026-12-12-worker-overload-probe/real/<이름>.csv"))`로 읽어(칸 순서 `worker_id,ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,proc_mem_bytes,used_mem_bytes,swap_used_bytes`, 빈 칸 = `None`) 부하기별로 나누고, 모든 부하기를 한 묶음으로(같은 PC) 판정한다.

```rust
#[test]
fn real_probe_counts() {
    // (파일, 원인별 줄 수)
    assert_eq!(real_counts("idle"), BTreeMap::new());
    assert_eq!(real_counts("half"), BTreeMap::new());
    assert_eq!(real_counts("quiet300"), BTreeMap::new());
    assert_eq!(real_counts("ext"), BTreeMap::from([(Cause::OtherPrograms, 60)]));
    assert_eq!(real_counts("self"), BTreeMap::from([(Cause::Load, 236)]));
    assert_eq!(real_counts("mem"), BTreeMap::from([(Cause::Memory, 1)]));
}
```

`fn real_counts(name: &str) -> BTreeMap<Cause, usize>`는 테스트 모듈 안 도우미다.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller -E 'test(/^worker_health::/) | binary(worker_health_judge_test)'` → 컴파일 오류(함수·상수 없음). (`worker_health::`만 쓰면 `store::worker_health`·`grpc::coordinator::worker_health`의 테스트까지 잡힌다.)
- [ ] **Step 3: 구현** — 위 Interfaces의 상수·형·함수 넷.
- [ ] **Step 4: 통과 확인** — 같은 명령, 단위 11 + 통합 1 통과.
- [ ] **Step 5: 되돌려 확인** — `CPU_SATURATED_PERMILLE`를 901로 바꿔 `c_threshold_is_900`·`constants_match_spec_4_1`이 RED인지 본 뒤 원복(`real_probe_counts`는 GREEN으로 남는다 — CSV에 정확히 900‰인 줄이 없다: `awk -F, '$5==900' real/*.csv` 0줄). `real_probe_counts`는 `judge_seconds`의 load 가지 조건을 `묶음 CPU ≥ sys`로 바꿔 RED(`self`가 other_programs로 바뀐다)인지 본 뒤 원복. 원인 순서에서 `Memory` 가지를 `Load` 뒤로 옮겨 `memory_wins_over_cpu`가 RED인지 본 뒤 원복(한 번에 하나씩).
- [ ] **Step 6: 커밋** — `feat(worker-overload): 부하기 과부하 한 초 판정 (worker-overload A2)`

---

### Task 2: 구간과 리포트 값 (순수)

**Files:**
- Modify: `crates/controller/src/worker_health.rs`

**Interfaces:**
- Consumes: Task 1의 `Cause`·`bundle_index`·`bundle_cpu`·`judge_seconds`·`clamp_permille`·상수, `crate::store::worker_health::{RunWorkerRow, HealthSecondRow}`.
- Produces(모두 `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`, 칸 이름이 곧 JSON 키, `Option`은 `null`로 싣는다 — `overloaded_seconds_in_window`만 `#[serde(default, skip_serializing_if = "Option::is_none")]`):

```rust
#[serde(rename_all = "snake_case")] pub enum WorkerMeasured { Old, Pending, Measured }
#[serde(rename_all = "snake_case")] pub enum RunMeasured { Measured, Partial, None }

pub struct Interval {
    pub start_s: i64, pub end_s: i64,            // 기준점부터의 초
    pub length_s: i64,                           // end_s − start_s + 1
    pub overloaded_seconds: u64,
    pub cause: Cause,
    pub delay_max_us: i64,
    pub proc_cpu_max_permille: Option<i64>,
    pub sys_cpu_max_permille: Option<i64>,
    pub swap_growth_bytes: Option<i64>,
}
pub struct WorkerHealthWorker {
    pub worker_id: String, pub hostname: Option<String>,
    pub state: WorkerMeasured,
    pub cpu_count: Option<i64>, pub total_mem_bytes: Option<i64>,
    pub overloaded_seconds: u64,
    pub delay_max_us: Option<i64>,               // 판정받은 줄이 없으면 None
    pub proc_cpu_max_permille: Option<i64>, pub sys_cpu_max_permille: Option<i64>,
    pub intervals: Vec<Interval>,
}
pub struct WorkerHealthReport {
    pub state: RunMeasured,
    pub origin_ts: Option<i64>,
    pub overloaded_seconds: u64,                 // 한 대라도 과부하인 초
    pub measured_seconds: u64,                   // 기준점 이후 줄이 한 대라도 있는 초
    pub interval_count: u64,                     // 「한 대라도 과부하인 초」를 이은 구간 수
    pub overloaded_seconds_in_window: Option<u64>,
    pub workers: Vec<WorkerHealthWorker>,
}

pub struct WorkerRows { pub worker: RunWorkerRow, pub rows: Vec<HealthSecondRow> } // rows: ts 오름차순

/// 부하기별 판정받은 초. `judged[i]` = i번째 부하기의 `(ts_second, 줄 위치, 원인)` — 기준점 이후 줄만.
pub struct Judged { pub per_worker: Vec<Vec<(i64, usize, Option<Cause>)>> }

/// `end_ts`가 있으면 그보다 뒤의 줄을 먼저 버린다. `origin_ts`가 없으면 모든 목록이 빈다.
pub fn judge_run(workers: &mut [WorkerRows], origin_ts: Option<i64>, end_ts: Option<i64>) -> Judged;

/// 부하기가 하나도 없으면 `None`. `window` = 유지 구간 `[lo, hi)`(unix 초) — 있으면 `overloaded_seconds_in_window`.
pub fn build_report(workers: Vec<WorkerRows>, origin_ts: Option<i64>, end_ts: Option<i64>, window: Option<(i64, i64)>) -> Option<WorkerHealthReport>;
```

규칙(spec §4.3·§4.4):
- 판정은 `end_ts` 이하의 모든 줄로 한다(기준점보다 앞선 줄은 M의 뒤돌아보기와 묶음 CPU에 쓰인다). 「판정받은 초」는 `ts_second ≥ origin_ts`인 줄뿐이다.
- 구간: 한 부하기의 과부하 초를 시간순으로, `다음 초 − 앞 초 − 1 ≤ MERGE_GAP_S`면 잇는다. 원인 = 그 구간 과부하 초의 원인 가운데 가장 많은 것, 같으면 `Cause`의 선언 순서로 앞선 것. 최대 셋(`delay_max_us`·자른 CPU 둘)은 `[start, end]` 안 **모든** 줄에서. `swap_growth_bytes` = 구간 안 줄의 스왑 최대 − `[start − 10, start]` 줄의 스왑 최소(0보다 작으면 0, 어느 쪽이든 값이 없으면 `None`).
- 부하기 측정 여부: `reports_health`가 거짓 → `Old` / (`end_ts` 이하) 줄이 하나라도 → `Measured` / 아니면 `Pending`. run: 모두 `Measured` → `Measured` / 일부 → `Partial` / 0 → `None`.
- 부하기의 run 동안 최대 셋은 판정받은 줄에서(없으면 `None`).
- `workers`는 들어온 순서(= `worker_id` 순)대로 낸다.

- [ ] **Step 1: 실패하는 테스트** — 같은 테스트 모듈에. 도우미 `fn wr(id: &str, host: Option<&str>, reports: bool, rows: Vec<HealthSecondRow>) -> WorkerRows`(코어 수·전체 메모리 `Some(12)`·`Some(1_000)`), 과부하 줄 `fn hot(ts)` = `row(ts, 0, Some(0), Some(950), None)`, 평범한 줄 `fn calm(ts)` = `row(ts, 100, Some(10), Some(100), None)`.

```rust
#[test]
fn no_workers_is_none() {
    assert_eq!(build_report(vec![], Some(0), None, None), None);
}

#[test]
fn gap_of_four_merges_gap_of_five_splits() {
    let rows = |hots: &[i64]| (100..=120).map(|t| if hots.contains(&t) { hot(t) } else { calm(t) }).collect::<Vec<_>>();
    let r = build_report(vec![wr("w", Some("h"), true, rows(&[100, 105]))], Some(100), None, None).unwrap();
    let iv = &r.workers[0].intervals;
    assert_eq!(iv.len(), 1);
    assert_eq!((iv[0].start_s, iv[0].end_s, iv[0].length_s, iv[0].overloaded_seconds), (0, 5, 6, 2));
    let r = build_report(vec![wr("w", Some("h"), true, rows(&[100, 106]))], Some(100), None, None).unwrap();
    assert_eq!(r.workers[0].intervals.len(), 2);
    assert_eq!(r.interval_count, 2);
    assert_eq!(r.overloaded_seconds, 2);
    assert_eq!(r.measured_seconds, 21);
}

#[test]
fn interval_cause_majority_then_declaration_order() {
    // 100: other_programs(묶음 0), 101·102: load(묶음 500) → load
    let rows = vec![hot(100), row(101, 0, Some(500), Some(950), None), row(102, 0, Some(500), Some(950), None)];
    let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
    assert_eq!(r.workers[0].intervals[0].cause, Cause::Load);
    // 1 : 1 → 선언 순서(load가 other_programs보다 앞)
    let rows = vec![hot(100), row(101, 0, Some(500), Some(950), None)];
    let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
    assert_eq!(r.workers[0].intervals[0].cause, Cause::Load);
}

#[test]
fn interval_maxima_cover_every_row_in_range() {
    let rows = vec![hot(100), row(101, 7_000, Some(30), Some(100), None), hot(102)];
    let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
    let iv = &r.workers[0].intervals[0];
    assert_eq!((iv.delay_max_us, iv.proc_cpu_max_permille, iv.sys_cpu_max_permille), (7_000, Some(30), Some(950)));
    assert_eq!(iv.swap_growth_bytes, None);
}

#[test]
fn interval_swap_growth() {
    // 기준점 100. 95초 스왑 10, 100초(과부하) 50, 101초(과부하) 40 → 최대 50 − [90,100] 최소 10 = 40
    let rows = vec![row(95, 0, None, None, Some(10)), row(100, 0, None, Some(950), Some(50)), row(101, 0, None, Some(950), Some(40))];
    let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
    assert_eq!(r.workers[0].intervals[0].swap_growth_bytes, Some(40));
    // 줄어든 쪽이면 0 — 구간 첫 줄에 스왑 값이 없어 [90,100]의 최소는 95초의 90, 구간 안 최대는 101초의 50
    let rows = vec![row(95, 0, None, None, Some(90)), row(100, 0, None, Some(950), None), row(101, 0, None, Some(950), Some(50))];
    let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
    assert_eq!(r.workers[0].intervals[0].swap_growth_bytes, Some(0));
}

#[test]
fn rows_before_origin_are_not_judged() {
    let r = build_report(vec![wr("w", None, true, vec![hot(90), hot(91)])], Some(100), None, None).unwrap();
    assert_eq!(r.state, RunMeasured::Measured);
    assert_eq!(r.workers[0].state, WorkerMeasured::Measured);
    assert_eq!((r.overloaded_seconds, r.measured_seconds, r.interval_count), (0, 0, 0));
    assert!(r.workers[0].intervals.is_empty());
    assert_eq!(r.workers[0].delay_max_us, None);
}

#[test]
fn rows_after_end_are_ignored() {
    let r = build_report(vec![wr("w", None, true, vec![calm(100), hot(103)])], Some(100), Some(102), None).unwrap();
    assert_eq!((r.overloaded_seconds, r.measured_seconds), (0, 1));
    // 끝 뒤의 줄만 있으면 pending
    let r = build_report(vec![wr("w", None, true, vec![hot(103)])], Some(100), Some(102), None).unwrap();
    assert_eq!(r.workers[0].state, WorkerMeasured::Pending);
}

#[test]
fn no_origin_reports_measurement_only() {
    let r = build_report(vec![wr("w", None, true, vec![hot(100)])], None, None, None).unwrap();
    assert_eq!(r.origin_ts, None);
    assert_eq!(r.state, RunMeasured::Measured);
    assert_eq!((r.overloaded_seconds, r.measured_seconds, r.interval_count), (0, 0, 0));
}

#[test]
fn run_state_measured_partial_none() {
    let m = || wr("a", None, true, vec![calm(100)]);
    let old = || wr("b", None, false, vec![]);
    let pend = || wr("c", None, true, vec![]);
    assert_eq!(build_report(vec![m()], Some(100), None, None).unwrap().state, RunMeasured::Measured);
    let r = build_report(vec![m(), old(), pend()], Some(100), None, None).unwrap();
    assert_eq!(r.state, RunMeasured::Partial);
    assert_eq!(r.workers.iter().map(|w| w.state).collect::<Vec<_>>(), vec![WorkerMeasured::Measured, WorkerMeasured::Old, WorkerMeasured::Pending]);
    assert_eq!(build_report(vec![old(), pend()], Some(100), None, None).unwrap().state, RunMeasured::None);
}

#[test]
fn run_totals_are_union_across_workers() {
    // a: 100·101 과부하, b: 101·102 과부하(다른 PC) → 한 대라도 과부하 3초, 구간 1
    let a = wr("a", Some("pc1"), true, vec![hot(100), hot(101), calm(102)]);
    let b = wr("b", Some("pc2"), true, vec![calm(100), hot(101), hot(102)]);
    let r = build_report(vec![a, b], Some(100), None, Some((101, 103))).unwrap();
    assert_eq!((r.overloaded_seconds, r.measured_seconds, r.interval_count), (3, 3, 1));
    assert_eq!(r.overloaded_seconds_in_window, Some(2)); // 101·102
    assert_eq!(r.workers[0].overloaded_seconds, 2);
}

#[test]
fn window_absent_omits_key() {
    let r = build_report(vec![wr("w", None, true, vec![hot(100)])], Some(100), None, None).unwrap();
    let v = serde_json::to_value(&r).unwrap();
    assert!(!v.as_object().unwrap().contains_key("overloaded_seconds_in_window"));
    assert!(v["workers"][0].as_object().unwrap().contains_key("hostname"));
    assert!(v["workers"][0]["hostname"].is_null());
}

#[test]
fn real_probe_intervals() {
    // 기준점 = 그 CSV의 가장 이른 초. (파일) → 부하기별 (start_s, end_s, 과부하 초 수), run의 (과부하 초, 구간 수)
    let r = real_report("ext");
    assert_eq!(spans(&r), vec![vec![(0, 59, 60)]]);
    let r = real_report("self");
    assert_eq!(spans(&r), vec![vec![(1, 59, 59)]; 4]);
    assert_eq!((r.overloaded_seconds, r.interval_count), (59, 1));
    assert!(r.workers.iter().all(|w| w.intervals[0].cause == Cause::Load));
    let r = real_report("mem");
    assert_eq!(spans(&r), vec![vec![(51, 51, 1)]]);
    assert_eq!(r.workers[0].intervals[0].cause, Cause::Memory);
    assert_eq!(real_report("half").overloaded_seconds, 0);
}
```

`real_report(name)`은 Task 1의 CSV 읽기를 써서 모든 부하기에 같은 호스트 이름 `"pc"`를 주고 `build_report(.., Some(가장 이른 초), None, None)`을 부른다. `spans(&r)`는 부하기별 `(start_s, end_s, overloaded_seconds)`.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller -E 'test(/^worker_health::/)'` → 컴파일 오류.
- [ ] **Step 3: 구현** — `judge_run`이 묶음·판정을 하고 `build_report`가 그 위에 구간·합계를 만든다. 구간 잇기는 부하기별·run 전체가 같은 함수 하나를 쓴다(`fn merge(ts: &[i64]) -> Vec<(i64, i64)>`).
- [ ] **Step 4: 통과 확인** — 같은 명령.
- [ ] **Step 5: 되돌려 확인** — `MERGE_GAP_S`를 5로 → `gap_of_four_merges_gap_of_five_splits` RED → 원복. `end_ts` 거르기를 빼 `rows_after_end_are_ignored` RED → 원복.
- [ ] **Step 6: 커밋** — `feat(worker-overload): 부하기 과부하 구간과 리포트 값 (worker-overload A2)`

---

### Task 3: 리포트 JSON에 싣기 + 와이어 고정

**Files:**
- Modify: `crates/controller/src/report.rs`(`ReportJson`에 칸 하나 + 구조체 리터럴 자리들), `crates/controller/src/export.rs`(테스트 픽스처 리터럴), `crates/controller/src/store/metrics.rs`, `crates/controller/src/api/runs.rs`(`build_reports_for_run_with`)
- Modify: `crates/controller/tests/worker_health_report_test.rs`
- Create: `crates/controller/tests/worker_health_api_test.rs`, `testdata/worker_health_report.json`
- Create: `testdata/worker_health_enums.json`
- Modify: `ui/src/api/schemas.ts` · Create: `ui/src/api/__tests__/workerHealth.test.ts`

**Interfaces:**
- Consumes: Task 2의 `build_report`·`WorkerRows`·`WorkerHealthReport`, `store::worker_health::{run_workers, health_seconds}`(둘 다 `worker_id` 순, 줄은 `ts_second` 순).
- Produces:
  - `ReportJson.worker_health: Option<crate::worker_health::WorkerHealthReport>` — `#[serde(default, skip_serializing_if = "Option::is_none")]`, `latency_basis` 다음 칸.
  - `pub async fn first_metric_second(db: &Db, run_id: &str) -> sqlx::Result<Option<i64>>`(`store/metrics.rs`) — `SELECT MIN(ts_second) FROM run_metrics WHERE run_id = ?`.
  - `pub(crate) async fn load_worker_rows(db: &Db, run_id: &str) -> sqlx::Result<Vec<crate::worker_health::WorkerRows>>`(`api/runs.rs`가 아니라 **`store/worker_health.rs`**에) — `run_workers` + `health_seconds`를 부하기별로 묶는다. `run_workers`에 없는 `worker_id`의 줄은 버린다.
  - UI: `WorkerHealthCauseSchema`·`WorkerMeasuredSchema`·`RunMeasuredSchema`(`z.enum`, export) · `WorkerHealthReportSchema`(`.strict()`, 안쪽 객체들도 `.strict()`) + `ReportSchema`에 `worker_health: WorkerHealthReportSchema.optional()`.
  - `testdata/worker_health_enums.json` — 낱말 목록의 단일 고정 파일(Rust 선언 순서): `{"cause":["memory","load","other_programs","unknown"],"worker_measured":["old","pending","measured"],"run_measured":["measured","partial","none"]}`. Task 5가 `live_state` 목록을 더한다.

붙이는 자리: `build_reports_for_run_with`의 `BasisBlock::Attach` 가지에서만, `attach_latency_basis`가 돌려준 `(first, second)`에. 값은 한 번 판정해 두 리포트에 싣되 `overloaded_seconds_in_window`만 리포트마다 다르다 — `basis.selected == Steady`인 리포트에는 `steady_range`로 센 값, 아니면 `None`. `end_ts = row.ended_at.map(|ms| ms / 1000)`, `origin_ts = first_metric_second`. `NameOnly`·`Skip` 가지는 줄을 읽지 않는다.

- [ ] **Step 1: UI 테스트 먼저** — `testdata/worker_health_report.json`을 손으로 쓴다(아래 값 그대로) 그리고 `ui/src/api/__tests__/workerHealth.test.ts`:

```json
{
  "state": "partial",
  "origin_ts": 100,
  "overloaded_seconds": 2,
  "measured_seconds": 3,
  "interval_count": 1,
  "overloaded_seconds_in_window": 1,
  "workers": [
    {
      "worker_id": "a", "hostname": "pc1", "state": "measured", "cpu_count": 12, "total_mem_bytes": 1000,
      "overloaded_seconds": 2, "delay_max_us": 100, "proc_cpu_max_permille": 10, "sys_cpu_max_permille": 950,
      "intervals": [
        { "start_s": 0, "end_s": 1, "length_s": 2, "overloaded_seconds": 2, "cause": "other_programs",
          "delay_max_us": 0, "proc_cpu_max_permille": 0, "sys_cpu_max_permille": 950, "swap_growth_bytes": null }
      ]
    },
    {
      "worker_id": "b", "hostname": null, "state": "old", "cpu_count": null, "total_mem_bytes": null,
      "overloaded_seconds": 0, "delay_max_us": null, "proc_cpu_max_permille": null, "sys_cpu_max_permille": null,
      "intervals": []
    }
  ]
}
```

```ts
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { WorkerHealthReportSchema } from "../schemas";

// `import.meta.url`이 아니라 `__dirname` — ui/src/compare/CLAUDE.md의 fixture 읽기 함정.
const fixture = JSON.parse(
  readFileSync(nodePath.resolve(__dirname, "../../../../testdata/worker_health_report.json"), "utf8"),
);

describe("worker_health 와이어", () => {
  it("서버 고정 파일을 그대로 읽는다", () => {
    expect(WorkerHealthReportSchema.parse(fixture)).toEqual(fixture);
  });
  it("모르는 키를 거부한다", () => {
    expect(() => WorkerHealthReportSchema.parse({ ...fixture, extra: 1 })).toThrow();
  });
  it("in_window 키가 없어도 읽는다", () => {
    const rest = { ...fixture };
    delete rest.overloaded_seconds_in_window;
    expect(WorkerHealthReportSchema.parse(rest).overloaded_seconds_in_window).toBeUndefined();
  });
  it("낱말 목록이 서버와 같다", () => {
    // enums = testdata/worker_health_enums.json (같은 방식으로 읽는다)
    expect(WorkerHealthCauseSchema.options).toEqual(enums.cause);
    expect(WorkerMeasuredSchema.options).toEqual(enums.worker_measured);
    expect(RunMeasuredSchema.options).toEqual(enums.run_measured);
  });
});
```

(읽는 방식은 `ui/src/compare/__tests__/compareReports.test.ts:18`과 같다.)

- [ ] **Step 2: Rust 테스트** — (a) `worker_health.rs` 테스트 모듈에 `enum_words_match_fixture`: `Cause` 넷·`WorkerMeasured` 셋·`RunMeasured` 셋을 선언 순서대로 `serde_json::to_value`한 배열이 `testdata/worker_health_enums.json`의 세 목록과 같다(변형을 빠뜨리지 않게, 테스트 모듈에 변형 하나를 받아 `match`로 다음 변형을 돌려주는 도우미를 두고 그것으로 목록을 만든다 — 변형이 늘면 `match`가 컴파일 오류를 낸다). 그리고 `wire_fixture_matches`: 위 JSON과 같은 값이 되는 입력(`a`: 호스트 `"pc1"`·코어 12·전체 메모리 1000·줄 `hot(100)`, `hot(101)`, `calm(102)` · `b`: `reports_health` 거짓·줄 없음·호스트 정보 `None` · 기준점 100 · `window = Some((101, 103))`)으로 `build_report`를 불러 `serde_json::to_value`가 `include_str!(…/../../testdata/worker_health_report.json)`을 읽은 `Value`와 같다. (b) `tests/worker_health_api_test.rs`(`make_app`·`seed_run`·`hdr_bytes`는 `worker_health_report_test.rs`의 것을 그대로 옮긴다 — 지표 창 100·101초, `ended_at` 102,000ms):

```rust
#[tokio::test]
async fn report_has_worker_health_for_measured_run()        // 부하기 줄 100·101·102초(101초만 sys 950) → state "measured", origin_ts 100, overloaded_seconds 1, measured_seconds 3, workers[0].intervals 길이 1, start_s 1
#[tokio::test]
async fn report_omits_key_for_run_without_run_workers()     // contains_key("worker_health") == false
#[tokio::test]
async fn report_old_worker_only_is_state_none()             // run_workers에 reports_health=0 한 줄 → state "none", workers[0].state "old"
#[tokio::test]
async fn report_ignores_rows_after_run_end()                // 103초에 sys 950인 줄 추가 → overloaded_seconds 그대로 1, measured_seconds 3
#[tokio::test]
async fn csv_export_does_not_change()                       // 같은 run의 /report.csv 본문이 부하기 줄을 넣기 전과 바이트가 같다
```

(c) `worker_health_report_test.rs`: 머리 주석과 「리포트가 그대로」 단언을 바꾼다 — 두 표에 줄이 있으면 리포트에 `worker_health` 키가 생기고, **그 키를 뺀 나머지**는 줄을 넣기 전과 같다.

- [ ] **Step 3: 실패 확인** — `cd ui && pnpm test -- workerHealth` RED(스키마 없음) · `cargo nextest run -p handicap-controller -E 'test(/worker_health/) | binary(worker_health_api_test)'` RED.
- [ ] **Step 4: 구현** — `ReportJson` 칸(리터럴 자리는 컴파일러가 알려 준다: `report.rs`의 생산 코드 한 곳은 `worker_health: None`, 테스트 픽스처들도 `None`) · `first_metric_second` · `load_worker_rows` · 붙이기 · Zod.
- [ ] **Step 5: 통과 확인** — `cargo build --workspace --tests` → `cargo nextest run -p handicap-controller` 전체(옛 run 바이트 테스트 `old_run_bytes_test` 포함 통과) → `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 6: 되돌려 확인** — `skip_serializing_if`를 빼 `report_omits_key_for_run_without_run_workers`와 `old_run_bytes_test`가 RED인지 → 원복.
- [ ] **Step 7: 커밋** — `feat(worker-overload): 리포트 JSON에 worker_health (worker-overload A2)`

---

### Task 4: 초별 줄 조회

**Files:**
- Create: `crates/controller/src/api/worker_health.rs`, `testdata/worker_health_seconds.json`
- Modify: `crates/controller/src/api/mod.rs`, `crates/controller/src/app.rs`(`/runs/{id}/jennifer/pods` 다음 줄), `crates/controller/src/worker_health.rs`, `crates/controller/tests/worker_health_api_test.rs`

**Interfaces:**
- Consumes: Task 2의 `judge_run`·`WorkerRows`, Task 3의 `load_worker_rows`·`first_metric_second`.
- Produces:

```rust
// worker_health.rs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerSeconds {
    pub worker_id: String,
    pub t: Vec<i64>,                          // 기준점부터의 초
    pub delay_max_us: Vec<i64>,
    pub proc_cpu_permille: Vec<Option<i64>>,  // 자른 값
    pub sys_cpu_permille: Vec<Option<i64>>,
    pub proc_mem_bytes: Vec<Option<i64>>,
    pub used_mem_bytes: Vec<Option<i64>>,
    pub swap_used_bytes: Vec<Option<i64>>,
    pub cause: Vec<Option<Cause>>,            // null = 과부하 아님
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondsResponse { pub origin_ts: Option<i64>, pub workers: Vec<WorkerSeconds> }
pub fn build_seconds(workers: Vec<WorkerRows>, origin_ts: Option<i64>, end_ts: Option<i64>) -> SecondsResponse;

// api/worker_health.rs
pub async fn seconds(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<SecondsResponse>, ApiError>;
```

`GET /api/runs/{id}/worker-health/seconds`. run이 없으면 404. 부하기마다 판정받은 줄(기준점 이후·끝 이전)만, 여덟 배열의 길이는 같다. 기준점이 없거나 `run_workers` 줄이 없으면 `workers`의 각 배열은 비거나 `workers`가 빈다. 원인은 Task 2와 같은 `judge_run`의 결과다(다시 계산하는 다른 길을 만들지 않는다).

- [ ] **Step 1: 실패하는 테스트** — `worker_health.rs`: `seconds_wire_fixture_matches`(입력: 부하기 `a`의 줄 `row(99, 0, None, None, None)`, `hot(100)`, `row(101, 100, Some(5_000), Some(100), Some(7))`, 기준점 100 → 아래 파일과 같다) · `seconds_arrays_have_equal_length`. `tests/worker_health_api_test.rs`: `seconds_returns_judged_rows`(Task 3의 측정 run → `workers[0].t == [0,1,2]`, `cause == [null,"other_programs",null]`) · `seconds_unknown_run_is_404` · `seconds_run_without_workers_is_empty`(`{"origin_ts":100,"workers":[]}`).

`testdata/worker_health_seconds.json`:

```json
{
  "origin_ts": 100,
  "workers": [
    {
      "worker_id": "a",
      "t": [0, 1],
      "delay_max_us": [0, 100],
      "proc_cpu_permille": [0, 1000],
      "sys_cpu_permille": [950, 100],
      "proc_mem_bytes": [null, null],
      "used_mem_bytes": [null, null],
      "swap_used_bytes": [null, 7],
      "cause": ["other_programs", null]
    }
  ]
}
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller worker_health`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — 같은 명령 + `cargo clippy -p handicap-controller --tests -- -D warnings`.
- [ ] **Step 5: 커밋** — `feat(worker-overload): 부하기 초별 줄 조회 (worker-overload A2)`

---

### Task 5: 실행 중 값 (순수 + 읽기 셋)

**Files:**
- Modify: `crates/controller/src/worker_health.rs`, `crates/controller/src/store/worker_health.rs`
- Create: `testdata/worker_health_live.json` · Modify: `testdata/worker_health_enums.json`(`live_state` 목록)

**Interfaces:**
- Consumes: Task 1의 판정 함수·상수.
- Produces:

```rust
// store/worker_health.rs
/// 그 부하기의 가장 새 줄부터 `span_s`초 안의 줄(`ts_second > 가장 새 초 − span_s`), 오름차순.
pub async fn recent_health_seconds(db: &Db, run_id: &str, worker_id: &str, span_s: i64) -> sqlx::Result<Vec<HealthSecondRow>>;
/// `ts_second ≥ from_ts`이고 (`sys_cpu_permille ≥ cpu_permille` 또는 `delay_max_us ≥ stall_us`)인 줄 수.
pub async fn count_hot_seconds(db: &Db, run_id: &str, worker_id: &str, from_ts: i64, cpu_permille: i64, stall_us: i64) -> sqlx::Result<i64>;
/// `ts_second ≥ from_ts`인 첫 줄의 스왑(줄이 없거나 값이 없으면 `None`).
pub async fn first_swap_since(db: &Db, run_id: &str, worker_id: &str, from_ts: i64) -> sqlx::Result<Option<i64>>;

// worker_health.rs
pub const LIVE_READ_SPAN_S: i64 = LIVE_WINDOW_S + 2 * SWAP_WINDOW_S; // 25

#[serde(rename_all = "snake_case")] pub enum LiveState { Old, Pending, Normal, Overloaded, Silent, Finished }

pub struct LiveValues {                       // 가장 새 줄
    pub ts_second: i64, pub delay_max_us: i64,
    pub proc_cpu_permille: Option<i64>, pub sys_cpu_permille: Option<i64>,   // 자른 값
    pub proc_mem_bytes: Option<i64>, pub used_mem_bytes: Option<i64>, pub swap_used_bytes: Option<i64>,
}
pub struct LiveWorker {
    pub worker_id: String, pub hostname: Option<String>,
    pub cpu_count: Option<i64>, pub total_mem_bytes: Option<i64>,
    pub state: LiveState, pub cause: Option<Cause>,
    pub latest: Option<LiveValues>,
    pub swap_growth_bytes: Option<i64>,
    pub overloaded_seconds: u64,
}
pub struct WorkerHealthLive {
    pub worker_count: u32, pub measured: u32, pub pending: u32, pub old: u32,
    pub overloaded: u32, pub silent: u32,
    pub workers: Vec<LiveWorker>,
}
pub struct LiveInput {
    pub worker: RunWorkerRow,
    pub recent: Vec<HealthSecondRow>,         // 가장 새 25초, 오름차순
    pub overloaded_seconds: u64,              // 기준점 이후 C 또는 S인 줄 수(기준점 없으면 0)
    pub first_swap_bytes: Option<i64>,        // 기준점 이후 첫 줄의 스왑(기준점 없으면 None)
    pub silent_for_ms: Option<u64>,           // 마지막 상태 메시지 뒤 지난 시간. None = 아직 한 번도 못 받았거나 컨트롤러가 모름
    pub finished: bool,                       // 그 부하기가 끝 단계를 보고했다
}
/// 부하기가 하나도 없으면 `None`.
pub fn build_live(workers: Vec<LiveInput>) -> Option<WorkerHealthLive>;
```

규칙(spec §4.5 + 이 plan의 3번):
- 상태, 위에서부터 처음 맞는 것: `reports_health` 거짓 → `Old` / `finished` → `Finished` / `silent_for_ms`가 `Some(ms)`이고 `ms > LIVE_SILENT_MS` → `Silent` / `recent`가 빔 → `Pending` / 가장 새 줄의 초 n에 대해 `[n − 4, n]`에 과부하 초가 있음 → `Overloaded`(원인 = 그 가운데 가장 새 과부하 초의 원인) / 그 밖 → `Normal`.
- `cause`는 `Overloaded`일 때만 `Some`. `latest`는 `recent`의 마지막 줄(`Old`가 아니고 줄이 있으면 상태와 무관하게 싣는다).
- `swap_growth_bytes` = 가장 새 줄의 스왑 − `first_swap_bytes`(0보다 작으면 0, 어느 쪽이든 없으면 `None`).
- 판정은 `recent` 줄 전체에 Task 1의 `judge_seconds`를 돌린 것이다. 묶음 CPU는 같은 호스트 이름 부하기들의 `recent`로 만든다.
- 합계: `measured`·`pending`·`old`는 spec §4.4(줄이 있나·`reports_health`)로 세고 실행 중 상태와 무관하다. `overloaded`·`silent`는 그 상태인 부하기 수.

- [ ] **Step 1: 실패하는 테스트** — `worker_health.rs`. 도우미 `fn li(id, host, rows) -> LiveInput`(`reports_health` 참, 코어 수 `Some(12)`·전체 메모리 `Some(1_000)`, `overloaded_seconds` 0, `first_swap_bytes` `None`, `silent_for_ms` `Some(0)`, `finished` 거짓).

```rust
#[test] fn live_no_workers_is_none()                       // build_live(vec![]) == None
#[test] fn live_normal_then_overloaded_within_five_seconds() {
    // 줄 100..=110, 106초만 과부하 → n=110, [106,110] 안 → Overloaded/other_programs
    // 105초만 과부하 → [106,110] 밖 → Normal, cause None
}
#[test] fn live_cause_is_newest_overloaded_second()         // 107초 other_programs(묶음 0), 109초 load(proc 500) → Load
#[test] fn live_silent_after_5000ms() {
    // silent_for_ms Some(5_000) → Normal, Some(5_001) → Silent, None → Normal
    // 줄이 없는 부하기: Some(5_001) → Silent(Pending을 덮는다), Some(0) → Pending, None(첫 값을 아직 못 받음) → Pending
}
#[test] fn finished_worker_is_neither_silent_nor_overloaded() // finished=true, silent_for_ms Some(60_000), 가장 새 줄 과부하 → Finished, cause None, latest Some, 합계 overloaded 0·silent 0
#[test] fn live_old_worker()                                // reports_health 거짓 → Old, latest None, 합계 old 1
#[test] fn no_origin_still_reports_state()                  // overloaded_seconds 0·first_swap_bytes None이어도 과부하 줄이 있으면 Overloaded, swap_growth_bytes None
#[test] fn live_swap_growth()                               // 가장 새 스왑 90, first 40 → Some(50); first 95 → Some(0); 가장 새 스왑 None → None
#[test] fn live_memory_cause_appears_when_later_rows_arrive() {
    // 줄 100..=104, 100초 큰 멈춤, 스왑 모두 0 → 100초 원인 Unknown(상태 Overloaded/unknown)
    // 같은 줄 + 105..=108초 스왑 64MiB → n=108, [104,108]에 과부하 초 없음 → Normal
    // 줄 100..=104에서 104초 큰 멈춤 + 105·106초 스왑 64MiB → n=106 → Overloaded/memory
}
#[test] fn live_summary_counts()                            // measured 1 · pending 1 · old 1 · overloaded 1 · silent 1(pending인 부하기가 silent) · worker_count 3
#[test] fn live_wire_fixture_matches()                      // 아래 파일과 같다
#[test] fn live_state_words_match_fixture()                 // LiveState 여섯(선언 순서)이 testdata/worker_health_enums.json의 "live_state" 목록 ["old","pending","normal","overloaded","silent","finished"]와 같다 — 이 task가 그 파일에 목록을 더한다
```

`testdata/worker_health_live.json`(입력: `a` = 호스트 `"pc1"`·줄 `calm(100)`, `hot(101)`·`overloaded_seconds` 1·`first_swap_bytes` `None` / `b` = `reports_health` 거짓·호스트 이름·코어 수·전체 메모리 모두 `None`·줄 없음):

```json
{
  "worker_count": 2, "measured": 1, "pending": 0, "old": 1, "overloaded": 1, "silent": 0,
  "workers": [
    {
      "worker_id": "a", "hostname": "pc1", "cpu_count": 12, "total_mem_bytes": 1000,
      "state": "overloaded", "cause": "other_programs",
      "latest": { "ts_second": 101, "delay_max_us": 0, "proc_cpu_permille": 0, "sys_cpu_permille": 950,
                  "proc_mem_bytes": null, "used_mem_bytes": null, "swap_used_bytes": null },
      "swap_growth_bytes": null, "overloaded_seconds": 1
    },
    {
      "worker_id": "b", "hostname": null, "cpu_count": null, "total_mem_bytes": null,
      "state": "old", "cause": null, "latest": null, "swap_growth_bytes": null, "overloaded_seconds": 0
    }
  ]
}
```

`store/worker_health.rs` 테스트(그 파일의 기존 테스트가 DB를 여는 방식 그대로):

```rust
#[tokio::test] async fn recent_reads_only_the_newest_span()   // 줄 1..=100 → span 25 → ts 76..=100 (25줄)
#[tokio::test] async fn recent_is_per_worker()                // 다른 부하기의 가장 새 초에 끌려가지 않는다
#[tokio::test] async fn count_hot_seconds_uses_bound_thresholds() // sys 900·899, delay 50_000·49_999, from_ts 앞의 줄 → 2
#[tokio::test] async fn first_swap_since_is_first_row_not_first_value() // 첫 줄 스왑 NULL, 둘째 줄 5 → None
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller worker_health`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인.**
- [ ] **Step 5: 되돌려 확인** — 상태 순서에서 `finished` 가지를 빼 `finished_worker_is_neither_silent_nor_overloaded` RED → 원복.
- [ ] **Step 6: 커밋** — `feat(worker-overload): 실행 중 부하기 상태 값 (worker-overload A2)`

---

### Task 6: 마지막 수신 시각 + run 응답에 싣기

**Files:**
- Modify: `crates/controller/src/grpc/coordinator.rs`(`WorkerEntry`), `crates/controller/src/grpc/coordinator/worker_health.rs`, `crates/controller/src/api/worker_health.rs`, `crates/controller/src/api/runs.rs`(`RunResponse`·`get`·`to_response`), `crates/controller/tests/worker_health_api_test.rs`
- Modify: `ui/src/api/schemas.ts`, `ui/src/api/__tests__/workerHealth.test.ts`

**Interfaces:**
- Consumes: Task 5의 `build_live`·`LiveInput`·읽기 셋·`LIVE_READ_SPAN_S`, Task 3의 `first_metric_second`.
- Produces:

```rust
// coordinator.rs — WorkerEntry에 칸 하나. 첫 상태 메시지를 받기 전에는 None(R17b).
health_last: Option<tokio::time::Instant>,   // 풀 항목의 `last_seen`과 같은 형

// coordinator/worker_health.rs
pub struct HealthLiveness { pub silent_for: Option<Duration>, pub finished: bool }  // None = 아직 한 번도 못 받음
impl CoordinatorState {
    /// run이 메모리 표에 없으면 `None`. `finished` = 그 부하기의 단계가 Completed·Failed·Aborted.
    pub async fn health_liveness(&self, run_id: &str, now: Instant) -> Option<HashMap<String, HealthLiveness>>;
}

// api/worker_health.rs
pub(crate) async fn live_for_run(state: &AppState, run_id: &str) -> Result<Option<crate::worker_health::WorkerHealthLive>, ApiError>;

// api/runs.rs — RunResponse
#[serde(skip_serializing_if = "Option::is_none")]
pub worker_health_live: Option<crate::worker_health::WorkerHealthLive>,
```

- `note_health_sender`가 구성원을 찾았을 때 `health_last`를 「지금」으로 고친다(이미 잡은 runs 잠금 안에서 — 잠금을 한 번 더 잡지 않는다). 시각을 인자로 받게 한다: `note_health_sender(&self, run_id, worker_id, now: Instant)`, 부르는 쪽(`ingest_health`)이 `Instant::now()`를 넘긴다.
- `live_for_run`: `run_workers`가 비면 `None`. `origin = first_metric_second`. `liveness = state.coord.health_liveness(run_id, Instant::now())`. `reports_health`인 부하기마다 읽기 셋 — `recent_health_seconds(.., LIVE_READ_SPAN_S)`, 기준점이 있으면 `count_hot_seconds(.., origin, CPU_SATURATED_PERMILLE, STALL_US)`와 `first_swap_since(.., origin)`(없으면 0·`None`). 옛 부하기는 읽지 않는다. `liveness`에 그 부하기가 없으면 `silent_for_ms = None`·`finished = false`. 읽기가 실패하면 `warn!`(run_id는 `?`로)만 남기고 `Ok(None)`을 돌려준다 — 실행 중 run의 `GET /api/runs/{id}`를 500으로 만들지 않는다.
- `get` 핸들러: `row.status == RunStatus::Running`일 때만 `live_for_run`을 부른다. 끝난 run에는 키가 없다.
- UI: `WorkerLiveStateSchema`(`z.enum`, export) · `WorkerHealthLiveSchema`(`.strict()`) + `RunSchema`에 `worker_health_live: WorkerHealthLiveSchema.optional()`.

- [ ] **Step 1: UI 테스트 먼저** — `workerHealth.test.ts`에 `testdata/worker_health_live.json`을 `WorkerHealthLiveSchema.parse`가 그대로 읽고 모르는 키를 거부한다(둘) + `WorkerLiveStateSchema.options`가 `enums.live_state`와 같다.
- [ ] **Step 2: Rust 테스트** — `coordinator/worker_health.rs` 테스트 모듈(그 파일의 기존 도우미 `health`·`second`와 run 등록 방식 그대로, 가상 시계를 쓰지 않고 `now`에 합성 시각을 넘긴다 — `crates/controller/CLAUDE.md` 「시계-주입 메서드」):

```rust
// t0 = tokio::time::Instant::now() (등록 뒤에 한 번 잡는다). 시각은 모두 t0에 더한 합성 값이다.
#[tokio::test] async fn liveness_is_none_before_first_message()   // 등록만 → health_liveness(run, t0 + 60s)[w].silent_for == None
#[tokio::test] async fn liveness_counts_from_last_message()       // note_health_sender(run, w, t0 + 10s) → health_liveness(run, t0 + 12s)[w].silent_for == Some(2s);
                                                                  // 이어서 note_health_sender(run, w, t0 + 20s) → health_liveness(run, t0 + 21s) == Some(1s)
#[tokio::test] async fn liveness_unknown_run_is_none()
#[tokio::test] async fn liveness_marks_finished_worker()          // record_phase(Completed) 뒤 finished == true
#[tokio::test] async fn non_member_does_not_touch_liveness()      // note_health_sender(run, "w1", t0 + 10s) 뒤 note_health_sender(run, "ghost", t0 + 30s) == None,
                                                                  // health_liveness(run, t0 + 40s)["w1"].silent_for == Some(30s)
#[tokio::test] async fn ingest_health_records_receipt()           // ingest_health(구성원의 메시지) 뒤 health_liveness(run, Instant::now())[w].silent_for.is_some()
```

`tests/worker_health_api_test.rs`:

```rust
#[tokio::test] async fn get_running_run_has_worker_health_live()   // status running + run_workers 한 줄 + 줄 둘(둘째 sys 950) → worker_count 1, workers[0].state "overloaded", cause "other_programs", latest.sys_cpu_permille 950
#[tokio::test] async fn get_finished_run_has_no_live_key()         // 같은 데이터, status completed → contains_key 거짓
#[tokio::test] async fn get_running_run_without_run_workers_has_no_live_key()
#[tokio::test] async fn live_counts_only_since_origin()            // 지표 창 100초부터, 과부하 줄 95·101초 → overloaded_seconds 1
#[tokio::test] async fn live_without_metrics_reports_zero_seconds() // 지표 창 없음 → overloaded_seconds 0, swap_growth_bytes null, state는 그대로 "overloaded"
```

`get_running_run_stays_200_when_health_read_fails` — `run_worker_health_seconds` 표를 `DROP TABLE`한 뒤(`run_workers` 줄은 `insert_run_worker(.., true)`로 — 옛 부하기 줄이면 읽기를 건너뛴다) `GET /api/runs/{id}`가 200이고 `worker_health_live` 키가 없다.

(이 통합 테스트의 run은 코디네이터 메모리 표에 없다 → `silent_for_ms`가 `None`이라 `Silent`가 되지 않는다. 「값이 오지 않음」의 끝에서 끝까지는 Task 8의 실측에서 본다.)

- [ ] **Step 3: 실패 확인** — `cd ui && pnpm test -- workerHealth` · `cargo nextest run -p handicap-controller -E 'test(/worker_health/) | test(/liveness/) | binary(worker_health_api_test)'`.
- [ ] **Step 4: 구현** — `RunResponse` 리터럴 자리(`to_response` 등)는 컴파일러가 알려 준다.
- [ ] **Step 5: 통과 확인** — `cargo build --workspace --tests` → `cargo nextest run -p handicap-controller --features in-process`(풀 e2e 포함, 실행된 테스트 수를 적는다) → `cd ui && pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 6: 되돌려 확인** — `note_health_sender`의 `health_last` 고치기를 빼 `liveness_counts_from_last_message`·`ingest_health_records_receipt` RED → 원복. `get`의 `Running` 조건을 빼 `get_finished_run_has_no_live_key` RED → 원복. `live_for_run`의 읽기 실패 처리를 `?`로 바꿔 `get_running_run_stays_200_when_health_read_fails` RED → 원복(한 번에 하나씩).
- [ ] **Step 7: 커밋** — `feat(worker-overload): 실행 중 run 응답에 worker_health_live (worker-overload A2)`

---

### Task 7: 실행 중 계산 시간 (R23)

**Files:**
- Create: `crates/controller/tests/worker_health_live_cost_test.rs`

**Interfaces:**
- Consumes: `GET /api/runs/{id}`(Task 6), `store::worker_health::{insert_run_worker, insert_health_seconds}`.

- [ ] **Step 1: 테스트를 쓴다** — `#[tokio::test] #[ignore] async fn live_cost_nine_workers_eight_hours()`: 파일 DB(`tempfile`)에 running run 하나, 지표 창 한 줄(기준점 = 첫 초), 부하기 9대 × 28,800초의 줄(600줄씩 `insert_health_seconds`; 값은 `sys_cpu_permille = 100 + (ts % 900)`로 과부하 줄이 섞이게, 스왑은 `ts`에 비례)을 넣는다. `GET /api/runs/{id}`를 한 번 버리고(준비) 20번 불러 걸린 시간을 `eprintln!`으로 찍는다: 최소·중앙값·최대(ms, 소수 셋째 자리). 단언: 응답의 `worker_health_live.worker_count == 9`, 중앙값 < 50ms.
- [ ] **Step 2: 돌린다** — `cargo nextest run -p handicap-controller --release --run-ignored only live_cost_nine_workers_eight_hours --no-capture`(release — 실제 배포 빌드의 시간). 출력의 세 값을 적는다.
- [ ] **Step 3: 판정** — 중앙값이 50ms를 넘으면 **고치지 말고 멈춰 보고**한다(spec R23). 넘지 않으면 값을 Task 8의 문서에 적는다.
- [ ] **Step 4: 커밋** — `test(worker-overload): 실행 중 부하기 상태 계산 시간 (worker-overload A2)`

---

### Task 8: 실측 판정 (R24) + 문서 — orchestrator가 직접 돌린다

**Files:**
- Modify: `docs/dev/worker-health.md`, `docs/adr/0068-worker-health-measurement.md`, `crates/controller/CLAUDE.md`
- Create: `docs/superpowers/specs/2026-12-12-worker-overload-probe/real-a2/`(run마다 `report.json`의 `worker_health` 부분과 `seconds.json`, `README.md`)

**Interfaces:**
- Consumes: 이 브랜치의 release 바이너리, `docs/superpowers/specs/2026-12-12-worker-overload-probe/real/run_one.py`·`README.md`의 「어떻게 돌렸나」(응답기 넷·컨트롤러 띄우는 법·포트 확인·pid 적기), `mem_probe`(`…-probe/mem_probe.rs`).

- [ ] **Step 1: 빌드** — `cargo build --release -p handicap-worker --bin worker`, `cargo build --release -p handicap-controller --bin controller`. `pmset -g log`의 마지막 Sleep/Wake 줄을 적고 run은 `caffeinate -i`로 감싼다.
- [ ] **Step 2: 다섯 상황을 30초씩** — A1과 같은 설정으로(①`idle` VU 2·think 200ms·응답기 1 / ②`half` VU 750·응답기 4·`--worker-capacity-vus 250` / ③`ext` + `yes > /dev/null` 12개 / ④`self` VU 1000·응답기 4 / ⑤`mem` — `mem_probe`가 68초 걸렸으므로 이 상황만 90초). run마다 끝난 뒤 `GET /api/runs/{id}/report`와 `/worker-health/seconds`를 받아 둔다. ③을 도는 동안 `GET /api/runs/{id}`를 한 번 받아 `worker_health_live.workers[0].state == "overloaded"`·`cause == "other_programs"`인지 본다. 판정용 run에는 다른 조작을 섞지 않는다.
- [ ] **Step 2b: 「값이 오지 않음」은 따로 run 하나에서** — ④와 같은 설정으로 30초 run을 하나 더 돌려, 10초쯤에 부하기 하나를 `kill -STOP <pid>`(컨트롤러의 자식 — `pgrep -P <컨트롤러 pid>`로 찾아 적어 둔 pid) → 7초 뒤 `GET /api/runs/{id}`에서 그 부하기가 `silent`이고 나머지는 아닌지 → `kill -CONT`. 이 run은 Step 3의 판정에 쓰지 않는다. 또 run 시작 직후(첫 2초 안) 응답에서 줄 없는 부하기가 `silent`가 아니라 `pending`인지 본다(못 잡으면 「못 잡았다」고 적는다).
- [ ] **Step 3: 판정(spec R24 그대로)** — ①② 과부하 초 가운데 C로 잡힌 것 0(S가 나오면 수를 적는다) · ③ `overloaded_seconds ≥ 25`이고 `seconds.json`의 `null` 아닌 `cause`가 모두 `other_programs` · ④ `overloaded_seconds ≥ 25`이고 `load`인 초가 과반(`seconds.json`의 `cause`를 센다) · ⑤ 원인 `memory`인 구간 하나 이상. **어긋나면 상수·규칙을 고치지 말고 멈춰 사용자에게 보고한다.** ⑤는 A1에서 큰 멈춤이 한 초(51,796µs)뿐이었다 — 안 잡히면 그 사실과 그 run의 지연 최대·스왑 증가를 적어 보고한다.
- [ ] **Step 4: 문서** — `docs/dev/worker-health.md`: 「아직 없는 것」에서 판정·API를 빼고, 새 절 「판정」(상수 일곱과 근거, 원인 넷, 구간 잇기, 기준점, 끝 뒤 줄을 안 읽음, CPU 자르기) · 「API」(세 응답의 모양 — `testdata/worker_health_*.json`을 가리킨다) · 「A2 실측」(Step 3의 표 + Task 7의 세 값 + 돌린 명령) · 「알려진 한계」에 「CPU 기준 900‰는 대상이 같은 PC에서 돌 때 과부하 쪽 여유가 7‰(A1 실측 907‰)」. ADR-0068: 「판정 기준」 절을 더한다(C 또는 S · 원인 넷 · 사용자 결정 2026-12-12 「90% 유지」·「CPU만 넘어도 부하기 과부하」 · `finished` 상태 · 첫 값 전에는 `pending`(사용자 결정 2026-12-12) · 키 없음 = 이 기능 전의 run · JSON 내려받기에 호스트 이름이 실림(사용자 결정 「그대로 둔다」)). `crates/controller/CLAUDE.md`: 「멀티 워커 fan-out」 절 끝에 한 줄 — 판정은 `worker_health.rs` 한 곳·SQL 기준값은 상수를 bind·`worker_health`는 `Attach` 가지에만·리포트 키 없음 = 이 기능 전의 run·`health_last`는 runs 잠금 안에서.
- [ ] **Step 5: 정리** — 띄운 프로세스를 적어 둔 pid로만 끝내고 `kill -0`으로 확인. `real-a2/`의 파일에 호스트 이름·사용자 이름·홈 경로가 없는지 `grep -il` 로 확인한다(리포트의 `hostname` 값은 `"<호스트>"`로 바꿔 저장).
- [ ] **Step 6: 커밋** — `docs(worker-overload): 판정·API 문서 + A2 실측 (worker-overload A2)`

---

## 끝난 뒤 (파이프라인 4–6단계)

- 최종 리뷰 `handicap-reviewer`(와이어 1:1 — Rust 형 ↔ `testdata/*.json` ↔ Zod · Zod 객체 스키마가 export한 낱말 `z.enum`을 실제로 쓰는지 · 옛 run 바이트 · `finished`). 초점에 「`ReportJson`에 칸이 늘어 깨지는 다른 크레이트 소비자(`crates/verify`·`crates/tui`·`desktop`)」를 넣는다.
- `security-reviewer` 필수: 호스트 이름이 처음으로 API 응답에 실리고(§B132 (4)), 리포트 화면의 JSON 내려받기 파일에도 들어간다.
- 라이브 검증: Task 8이 겸한다 + UI에서 끝난 run의 리포트 화면과 실행 화면이 새 키가 있어도 그대로 열리는지(`ReportSchema` strict) 일반 모드·풀 모드 한 번씩.
- roadmap §B133에 위 「이 plan이 spec에 더하거나 좁힌 것」 열둘과 실측을 옮긴다. 9대 × 8시간 run의 **리포트** 계산 시간은 이 조각에서 재지 않는다(R23은 실행 중 값만) — §B133에 적는다.
