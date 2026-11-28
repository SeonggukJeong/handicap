# Jennifer 지표 조각 B2 — pod 보기와 기준선 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 끝난 run의 「Jennifer 지표」 절에 튀는 pod 선·「pod 목록」·requests·limits 기준선·「limits의 n%」를 더한다(US3·US4).

**Architecture:** 컨트롤러에 pod용 읽기 API 둘(요약 `GET …/jennifer/pods`, 고른 pod의 선 `POST …/jennifer/pods/series`)을 더한다 — 호출마다 저장된 원문을 한 행씩 풀어 계산하고 결과를 저장하지 않는다. 화면은 절 안의 pod 호출을 한 번에 하나씩 보내는 줄(queue)을 두고, 도메인 카드가 필요할 때만 부른다. 기준선·%는 B1 응답의 `snapshot.baselines`만 쓴다(백엔드 변화 없음).

**Tech Stack:** Rust(axum 0.8, serde 스트리밍 방문자, sqlx-sqlite, flate2) · TypeScript/React(직접 그리는 SVG, React Query v5, Zod, vitest).

REVIEW-GATE: APPROVED

**Spec:** `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` — §7.4(R58–R66), §8 조각 B2(R53–R56·R67–R70), R57의 B2 문장, §11 US3·US4 행. **시각 기준:** `docs/superpowers/mockups/2026-11-28-jennifer-report-b2.html`(① 안 B, ② 안 B) — 이 파일의 CSS·마크업이 화면의 기준이다(구조만이 아니라 색·굵기·간격·칩 모양까지).

## 사용자 스토리 (US) — spec에서 옮김(원문은 spec 머리)

- **US3**: QA가 도메인 안에서 어느 pod가 유독 튀는지, pod가 죽고 새로 떴는지 알려 한다 — 성공하면 도메인 그래프에서 pod 평균선과 최소~최대 띠, 튀는 pod 3개의 선을 보고, 접힌 pod 목록에서 다른 pod를 눌러 그 pod의 선으로 바꿔 보며, 바뀐 pod는 선이 끊기고 표 비고에 적힌 것을 본다.
- **US4**: QA가 메모리·CPU가 requests·limits에 얼마나 가까운지 판단하려 한다 — 성공하면 도메인마다 적어 둔 requests·limits가 그래프에 기준선으로 그려지고 「손으로 적은 값」이라고 표시된 것을 보며, 노드 코어 수를 적었으면 CPU가 밀리코어로 보인다.

(US3의 「바꿔 보며」는 사용자 결정이다(2026-11-29) — 직접 고르면 튀는 pod 대신 고른 pod의 선을 그린다.)

## Global Constraints

- 엔진·워커·proto·DB 표는 바뀌지 않는다. B1 응답(`GET /api/runs/{id}/jennifer`)의 모양도 바뀌지 않는다.
- 상수(spec R62·R64): `MAX_PODS = 10_000`, `MAX_POD_NAME_BYTES = 512`, `SPARK_BUCKETS = 40`, 할당 상한 `33_554_432` B.
- 한 호출이 쥐는 것: 행은 한 번에 하나(R65, B1의 `CHANNEL_ROWS = 8` 통로 그대로), 풀어 놓은 본문은 자리를 넘겨 쥐지 않는다. `result` 배열을 `Vec`이나 `serde_json::Value`로 올리지 않는다.
- 본문 규칙은 B1과 같다(`result` 키 하나, 객체만). pod 구분·숫자 읽기는 R34.
- 화면 문구는 모두 `ko.ts` `jennifer.report`를 거친다(아래 표가 byte-exact). 한글 하드코딩 금지, `aria-label`도 같다.
- 공개 리포: 픽스처·테스트의 도메인·pod 이름·주소·토큰은 가짜 값만.
- 결함을 설명하거나 변호하는 주석을 새로 쓰지 않는다(코드를 고친다 — `docs/dev/working-rules.md` §7).
- UI 테스트는 `ui/src/**/__tests__/` 안에만 둔다. `ui/src`를 건드리는 task는 테스트 파일을 먼저 고친다(`tdd-guard`).
- 커밋 게이트: cargo를 건드린 커밋은 수 분 — 게이트가 도는 동안 다른 cargo 명령을 돌리지 않는다. `--no-verify` 금지, 커밋 명령에 파이프 금지.

## 화면 문구 (`ko.jennifer.report`에 더한다, byte-exact)

| 키 | 값 |
|---|---|
| `hotLabel` | `튀는 pod 표시` |
| `hotModes.off` · `hotModes.top3` | `끔` · `위에서 3개` |
| `byLabel` | `기준` |
| `byModes.cpu` · `.heap` · `.mem` | `CPU 최고` · `힙 최고` · `메모리 최고` |
| `pickHint` | `pod 목록에서 행을 누르면 그 pod를 직접 골라 볼 수 있습니다 (도메인마다 3개까지)` |
| `podList` | `pod 목록` |
| `podListCount(n)` | `` `pod 목록 (${n}개)` `` |
| `podListCountMax(n, m)` | `` `pod 목록 (${n}개 — 동시에 가장 많았을 때 ${m}개)` `` |
| `podCol.name` · `.cpuMax` · `.cpuAvg` · `.heapMax` · `.memMax` · `.tpsAvg` · `.spark` · `.note` | `pod 이름` · `최고 CPU` · `평균 CPU` · `최고 힙` · `최고 메모리` · `평균 TPS` · `CPU 흐름` · `비고` |
| `podAppeared(time)` · `podGone(time)` | `` `${time}에 나타남` `` · `` `${time}에 사라짐` `` (`time` = 기존 `time(m, s)`) |
| `podCountNote` | `목록의 수는 run 동안 나타난 적 있는 pod를 모두 센 것이라, pod가 바뀐 run에서는 제목의 pod 수보다 많습니다.` |
| `podListHint` | `머리 칸을 누르면 정렬됩니다. 행을 누르면 그 pod의 선이 위 그래프에 겹쳐집니다.` |
| `podMore(n)` | `` `${n}개 더 보기` `` |
| `podFind` | `pod 이름으로 찾기` |
| `podShowing(total, n)` | `` `${total}개 가운데 ${n}개 보는 중` `` |
| `podFound(k)` | `` `${k}개 찾음 · ` `` |
| `podNotFound` | `이 이름이 들어간 pod가 없습니다` |
| `podClearPicked` | `직접 고른 pod 해제` |
| `podsFailed` · `podsRetry` | `pod 값을 불러오지 못했습니다` · `다시 시도` |
| `podsTruncated` | `일부 pod는 목록에 없습니다(pod가 10,000개를 넘거나 이름이 너무 깁니다)` |
| `baselineRequests(v, unit)` · `baselineLimits(v, unit)` | `` `requests ${v} ${unit}` `` · `` `limits ${v} ${unit}` `` (`unit` = `MB` 또는 `m`) |
| `legendBaseline` | `requests·limits는 손으로 적은 값` |
| `legendCpuBaselineNeedsCores` | `CPU 기준선은 노드 코어 수를 적어야 그려집니다` |
| `kpiMem` | `pod 최고 메모리` |
| `pctOfLimit(n)` | `` `limits의 ${n}%` `` |
| `seriesBandMax` · `seriesBandMin` | `최대` · `최소` |
| `pctCell(n)` | `` `· ${n}%` `` |

개수(`n`·`m`·`total`·`k`)는 넘기는 쪽이 `toLocaleString("ko-KR")`한 글자를 준다.

## Review Focus

1. **pod가 run 도중 바뀐 도메인에서 첫 자리가 수집 실패** — 모든 pod가 「나타남」으로 적히면 안 된다(R61: 성공한 자리 기준). → Task 1 `appeared_uses_first_ok_slot`.
2. **이름 10,001번째 pod·이름 513바이트 pod** — 조용히 사라지지 않고 `truncated: true`와 화면 안내가 나온다. → Task 1 `cap_sets_truncated`, Task 9 화면 테스트.
3. **limits가 없는 도메인·노드 코어 수가 없는 연결** — %가 붙지 않고(0%·NaN% 금지), CPU 기준선은 그리지 않되 이유가 범례에 보인다. → Task 6·Task 7.
4. **기준을 빠르게 여러 번 바꾸거나 pod를 연달아 누름** — 낡은 호출의 결과가 늦게 와서 다른 pod의 선을 덮지 않는다(호출 키에 이름이 들어 있고, 안 쓰는 호출은 보내지 않는다). → Task 5 `queue_skips_aborted`, Task 9 `stale_series_not_drawn`.
5. **요청이 없는 pod의 응답 시간** — 띠 밖에 선이 그려지지 않는다(`tps > 0`일 때만 값). → Task 2 `series_response_time_needs_tps`.

---

### Task 1: pod 요약 계산 (컨트롤러, 순수 함수)

**Files:**
- Create: `crates/controller/src/jennifer/pods.rs`
- Modify: `crates/controller/src/jennifer/mod.rs`(`pub mod pods;`), `crates/controller/src/jennifer/read.rs`(읽기 경로를 넓혀 쓰는 데 필요한 만큼만 `pub(super)`로 — `Field`·`Number`·`TopKey`·`skip_seq`·`skip_map`. `gunzip_capped`·`MAX_BODY_BYTES`는 `client.rs`에 이미 `pub`)
- Test: `crates/controller/tests/jennifer_pods_test.rs`(새 파일 — `pub` 빌더만 쓴다. **이 파일을 가장 먼저 만든다**: `mod.rs`에는 `#[cfg(test)]`가 없어서, 테스트 경로의 고친 파일이 없으면 `tdd-guard`가 `pub mod pods;` 편집을 막는다)

**Interfaces:**
- Consumes: `crate::store::jennifer::SampleRow`(칸: `seq`·`sent_ms`·`recv_ms`·`ok`·`body_gz`), `read.rs`의 본문 규칙.
- Produces:

```rust
pub const MAX_PODS: usize = 10_000;
pub const MAX_POD_NAME_BYTES: usize = 512;
pub const SPARK_BUCKETS: usize = 40;

#[derive(Debug, Serialize, PartialEq)]
pub struct PodStat {
    pub name: String,
    pub cpu_max: Option<f64>, pub cpu_avg: Option<f64>,
    pub heap_max: Option<f64>, pub mem_max: Option<f64>, pub tps_avg: Option<f64>,
    pub first_ms: i64, pub last_ms: i64,
    pub appeared: bool, pub gone: bool,
    pub cpu_spark: Vec<Option<f64>>,
}
#[derive(Debug, Serialize, PartialEq)]
pub struct PodTop { pub proc_cpu: Vec<String>, pub heap_used: Vec<String>, pub proc_memory: Vec<String> }
#[derive(Debug, Serialize, PartialEq)]
pub struct PodSummary { pub slots: usize, pub truncated: bool, pub pods: Vec<PodStat>, pub top: PodTop }

/// B = min(40, max(1, floor((end_ms + 1) / (poll_seconds × 1000)))) — R62.
pub fn spark_buckets(end_ms: i64, poll_seconds: u32) -> usize;
/// k = floor(t_ms × buckets / (end_ms + 1)), 0 ≤ t_ms ≤ end_ms일 때.
pub fn spark_bucket_of(t_ms: i64, end_ms: i64, buckets: usize) -> usize;

/// 한 응답의 항목을 하나씩 `f`에 넘긴다. 이름이 512바이트를 넘는 항목은 `name: None, too_long: true`.
/// 풀기·본문 규칙 실패는 `None`(그 자리는 실패).
pub(crate) struct PodValues<'a> {
    pub name: Option<&'a str>, pub too_long: bool,
    pub tps: Option<f64>, pub proc_cpu: Option<f64>, pub heap_used: Option<f64>,
    pub proc_memory: Option<f64>, pub response_time: Option<f64>,
}
pub(crate) fn for_each_pod(gz: &[u8], f: &mut dyn FnMut(PodValues<'_>)) -> Option<()>;

pub struct PodSummaryBuilder { /* … */ }
impl PodSummaryBuilder {
    pub fn new(t0_ms: i64, end_ms: i64, poll_seconds: u32) -> Self;
    pub fn push(&mut self, row: SampleRow);
    pub fn finish(self) -> PodSummary;
}
```

규칙(spec R59–R62·R64 — 테스트가 지킨다):
- `slots` = `push`한 행 수(범위 밖·실패 포함).
- `t_ms = recv_ms − t0_ms`(포화). **범위 안** = `0 ≤ t_ms ≤ end_ms`. 범위 안이고 풀기에 성공한 자리만 통계·이름 집합에 쓴다.
- 한 응답에 같은 이름이 둘이면 첫 번째만: 쥔 pod마다 「마지막으로 본 자리 번호」를 두어 가린다(자리별 이름 집합을 만들지 않는다).
- 새 이름인데 이미 `MAX_PODS`개를 쥐고 있으면 버리고 `truncated = true`. `too_long` 항목도 `truncated = true`.
- `cpu_avg`·`tps_avg` = 값이 있었던 자리의 단순 평균, `*_max` = 최댓값, 없으면 `None`.
- `appeared` = pod의 첫 자리 > 도메인의 범위 안 첫 성공 자리. `gone` = pod의 마지막 자리 < 도메인의 범위 안 마지막 성공 자리.
- `cpu_spark` 길이 = `spark_buckets(end_ms, poll_seconds)`, 구간마다 `procCPU` 최댓값, 없으면 `None`.
- `pods`는 이름 오름차순(바이트 순). `top`은 기준마다 최댓값 내림차순 3개(같으면 이름 오름차순, `None`인 pod 제외).

- [ ] **Step 1: 실패하는 테스트 쓰기**(`tests/jennifer_pods_test.rs`) — 픽스처 도우미 `body(items: &[(&str, &str)]) -> Vec<u8>`(이름, 나머지 칸 JSON 조각 → gzip한 `{"result":[…]}`)와 `row(seq, recv_ms, ok, body)`.

공통 픽스처 `F`(t0 = 0, `end_ms` = 20_000, `poll_seconds` = 5 → 구간 4개: `floor(20_001 / 5_000) = 4`):

| seq | recv_ms | ok | 내용 |
|---|---|---|---|
| 0 | 2_000 | 실패(`body_gz` None) | – |
| 1 | 7_000 | 성공 | `a`: procCPU 0.10·heapUsed 100·procMemory 200·tps 2 / `b`: procCPU 0.30·heapUsed 90·procMemory 210·tps 4 |
| 2 | 12_000 | 성공 | `a`: procCPU 0.20·heapUsed 110·procMemory 220·tps 4 / `b`: procCPU 0.10·heapUsed 95·procMemory 205 (tps 없음) / `a` 한 번 더(procCPU 9.9 — 버려져야 한다) |
| 3 | 17_000 | 성공 | `a`: procCPU 0.40·heapUsed 105·procMemory 230·tps 6 / `c`: procCPU 0.05·heapUsed 200·procMemory 60·tps 1 |
| 4 | 22_000 | 성공 | `a`: procCPU 5.0 / `d`: procCPU 7.0 (범위 밖 — 아무 데도 쓰이지 않는다) |

```rust
#[test] fn summary_exact_values() {
    let s = build(F);
    assert_eq!(s.slots, 5);
    assert!(!s.truncated);
    assert_eq!(names(&s), ["a", "b", "c"]);                       // d는 범위 밖에만 있었다
    let a = pod(&s, "a");
    assert_eq!((a.cpu_max, a.heap_max, a.mem_max), (Some(0.40), Some(110.0), Some(230.0)));
    assert_eq!(a.cpu_avg, Some((0.10 + 0.20 + 0.40) / 3.0));      // 9.9·5.0은 들어가지 않는다
    assert_eq!(a.tps_avg, Some(4.0));
    assert_eq!((a.first_ms, a.last_ms, a.appeared, a.gone), (7_000, 17_000, false, false));
    assert_eq!(a.cpu_spark, vec![None, Some(0.10), Some(0.20), Some(0.40)]);
    let b = pod(&s, "b");
    assert_eq!(b.tps_avg, Some(4.0));                             // 값이 있었던 자리 하나
    assert_eq!((b.first_ms, b.last_ms, b.appeared, b.gone), (7_000, 12_000, false, true));
    assert_eq!(b.cpu_spark, vec![None, Some(0.30), Some(0.10), None]);
    let c = pod(&s, "c");
    assert_eq!((c.first_ms, c.last_ms, c.appeared, c.gone), (17_000, 17_000, true, false));
    assert_eq!(s.top.proc_cpu, ["a", "b", "c"]);                  // 0.40, 0.30, 0.05
    assert_eq!(s.top.heap_used, ["c", "a", "b"]);                 // 200, 110, 95 — 이름 순과 다르다
    assert_eq!(s.top.proc_memory, ["a", "b", "c"]);               // 230, 210, 60
}
#[test] fn appeared_uses_first_ok_slot()   // F에서 a.appeared == false (자리 0이 실패여도)
#[test] fn top_ties_by_name_and_skips_none() // 한 자리에 a(procCPU 0.1)·w(0.9)·x(0.5)·y(0.5)·q(procCPU 없음, heapUsed 1) → top.proc_cpu == ["w","x","y"] (a는 넷째라 빠지고 q는 값이 없어 빠진다), top.heap_used == ["q"]
#[test] fn spark_bucket_math() {
    assert_eq!(spark_buckets(20_000, 5), 4);
    assert_eq!(spark_buckets(0, 5), 1);
    assert_eq!(spark_buckets(3_600_000, 5), 40);
    assert_eq!(spark_buckets(20_000, 60), 1);
    assert_eq!(spark_bucket_of(0, 20_000, 4), 0);
    assert_eq!(spark_bucket_of(20_000, 20_000, 4), 3);
    assert_eq!(spark_bucket_of(5_000, 20_000, 4), 0);   // floor(5000×4/20001) = 0
    assert_eq!(spark_bucket_of(5_001, 20_000, 4), 1);   // floor(20004/20001) = 1
}
#[test] fn cap_sets_truncated()   // 한 자리에 서로 다른 이름 10_001개 → pods.len() == 10_000, truncated
#[test] fn long_name_sets_truncated() // 이름 513바이트 항목 하나 + 512바이트 항목 하나 → pods.len() == 1, truncated
#[test] fn name_with_escape_is_decoded() // 본문의 "instanceName":"a\"b" → 이름 a"b
#[test] fn broken_row_is_failed_slot() // ok=true인데 gzip이 깨진 행 → slots는 세고 통계에는 없음, 그 자리는 「성공 자리」가 아니다(appeared 판정에 안 쓰임)
#[test] fn out_of_range_only_pod_does_not_take_a_place() // 범위 밖 자리에 이름 10_000개, 범위 안 자리에 1개 → pods.len() == 1, truncated == false
#[test] fn empty_rows() // push 없음 → slots 0, pods [], top 모두 [], truncated false
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller --test jennifer_pods_test` → 컴파일 실패(`handicap_controller::jennifer::pods` 없음).
- [ ] **Step 3: 구현** — `for_each_pod`는 `read.rs`의 `SlotSeed`와 같은 모양(맨 위 `visit_map` → `result` 한 번 → `visit_seq`에서 항목마다 콜백)으로, 이름은 방문자가 받은 `&str`의 길이를 먼저 보고 512바이트 이하일 때만 누적기 안의 재사용 버퍼(`String`)에 복사한다(`visit_string`으로 오는 소유 글자도 길이부터 본다). 숫자 읽기는 `read.rs`의 `Number` 그대로.
- [ ] **Step 4: 통과 확인** — 같은 명령 → 10 passed.
- [ ] **Step 5: 되돌려 확인** — ① 「마지막으로 본 자리」 검사를 빼면 `summary_exact_values`가 RED(`cpu_max` 9.9) ② 범위 검사를 빼면 `summary_exact_values`가 RED(d가 나온다). 둘 다 본 뒤 원복.
- [ ] **Step 6: 커밋** — `feat(controller): Jennifer pod 요약 계산 — 통계·나타남·사라짐·CPU 흐름·위 3개`

### Task 2: 고른 pod의 선 계산 + 할당 상한 테스트 (컨트롤러)

**Files:**
- Modify: `crates/controller/src/jennifer/pods.rs`
- Create: `crates/controller/tests/jennifer_pods_alloc_test.rs`(`#[test]` 하나뿐인 파일 — 전역 할당기가 최대치를 하나만 센다)

**Interfaces:**
- Consumes: Task 1의 `for_each_pod`·`PodSummaryBuilder`.
- Produces:

```rust
#[derive(Debug, Serialize, PartialEq)]
pub struct PodSeries {
    pub proc_cpu: Vec<Option<f64>>, pub heap_used: Vec<Option<f64>>,
    pub proc_memory: Vec<Option<f64>>, pub response_time: Vec<Option<f64>>,
}
pub struct PodSeriesBuilder { /* … */ }
impl PodSeriesBuilder {
    /// `names`: 1–3개, 겹치지 않음(호출하는 쪽이 검증한다).
    pub fn new(names: &[String]) -> Self;
    pub fn push(&mut self, row: SampleRow);
    /// (자리 수, 이름 → 선). 준 이름은 한 번도 없었어도 모두 `None`인 배열로 들어 있다.
    pub fn finish(self) -> (usize, std::collections::BTreeMap<String, PodSeries>);
}
```

규칙(R63): 모든 자리(범위 밖 포함)를 채운다. 그 자리에 그 pod가 없거나 값이 없거나 수집 실패면 `None`. `response_time`은 그 항목의 `tps`가 0보다 클 때만 값. 같은 이름이 한 응답에 둘이면 첫 번째만.

- [ ] **Step 1: 실패하는 테스트** (`tests/jennifer_pods_test.rs`에 더한다 — Task 1의 픽스처 `F` 사용)

```rust
#[test] fn series_exact_values() {
    let (slots, m) = series(F, &["a", "nope"]);
    assert_eq!(slots, 5);
    assert_eq!(m["a"].proc_cpu, vec![None, Some(0.10), Some(0.20), Some(0.40), Some(5.0)]); // 범위 밖 자리도 담는다, 9.9는 버림
    assert_eq!(m["a"].heap_used, vec![None, Some(100.0), Some(110.0), Some(105.0), None]);
    assert_eq!(m["a"].response_time, vec![None; 5]);                 // F에는 responseTime이 없다
    assert_eq!(m["nope"].proc_cpu, vec![None; 5]);
    assert_eq!(m.len(), 2);
}
#[test] fn series_response_time_needs_tps() // 항목 {tps:0, responseTime:9} → None, {tps:2, responseTime:9} → Some(9.0), {responseTime:9}(tps 없음) → None
```

할당 테스트(`jennifer_pods_alloc_test.rs`, B1의 `jennifer_decode_alloc_test.rs`와 같은 세는 할당기·`measure`):

```rust
const PEAK_MAX: usize = 33_554_432;
#[test] fn pod_read_paths_stay_under_cap() {
    // 행(gzip한 본문)은 measure를 부르기 전에 모두 만들어 둔다 — 두 측정이 각자 쓸 Vec<SampleRow> 둘. 셋 다 풀어 놓은 크기 ≤ MAX_BODY_BYTES.
    // ① 서로 다른 512바이트 이름으로 가득 찬 8 MiB 본문 — MAX_PODS가 찰 때까지 여러 자리
    // ② 이름 하나가 본문을 거의 다 차지(이스케이프 없음)
    // ③ 같은 크기, 이름 안에 역슬래시 이스케이프(\n)가 하나 이상
    // 순서는 ① … ② ③ (이름이 다 찬 뒤에 큰 이름 본문).
    let (rows_a, rows_b) = (build_rows(), build_rows());
    let (_, peak) = measure(|| { let mut b = PodSummaryBuilder::new(0, i64::MAX - 1, 5); for r in &rows_a { b.push(r.clone()) } b.finish() });
    assert!(peak <= PEAK_MAX, "summary peak {peak}");
    let (_, peak) = measure(|| { let mut b = PodSeriesBuilder::new(&three_names); for r in &rows_b { b.push(r.clone()) } b.finish() });
    // 행을 옮겨 넣지 않고 복사해 넣는다 — 옮기면 앞 행이 풀리며 비운 자리를 뒤의 할당이 다시 써서 최댓값이 낮게 찍힌다.
    assert!(peak <= PEAK_MAX, "series peak {peak}");
}
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller --test jennifer_pods_test` · `cargo nextest run -p handicap-controller --test jennifer_pods_alloc_test`.
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인**, 측정된 두 최댓값을 커밋 메시지 본문에 적는다(plan의 「구현 중 실측 확정」 값 — 상한 33,554,432 B 이하여야 한다. 넘으면 STOP → 원인을 찾아 고친다).
- [ ] **Step 5: 되돌려 확인** — 이름 길이 검사를 「복사한 뒤 길이 보기」로 바꾸면 할당 테스트의 최댓값이 얼마나 오르는지 한 번 재서(상한을 넘지 않더라도) 숫자를 커밋 메시지에 남기고 원복. `tps > 0` 조건을 빼면 `series_response_time_needs_tps`가 RED.
- [ ] **Step 6: 커밋** — `feat(controller): Jennifer 고른 pod의 선 계산, pod 읽기 할당 상한 테스트`

### Task 3: pod용 REST API 둘 (컨트롤러)

**Files:**
- Modify: `crates/controller/src/store/jennifer.rs`(`latest_recv_ms`), `crates/controller/src/api/jennifer.rs`(처리기 둘), `crates/controller/src/app.rs`(경로 둘)
- Create: `crates/controller/tests/jennifer_pods_api_test.rs`

**Interfaces:**
- Consumes: Task 1·2의 빌더, `store_jennifer::{get_run, sample_domains, samples_stream}`, `runs::get`, 처리기 `run_metrics`의 「한 행씩 받아 `spawn_blocking` 쪽으로 넘기는」 구조(`CHANNEL_ROWS`).
- Produces:
  - `pub async fn latest_recv_ms(db: &Db, run_id: &str) -> sqlx::Result<Option<i64>>` — 그 run의 모든 표본 행 가운데 `MAX(recv_ms)`(행이 없으면 `None`. `SUM`/`MAX`만 읽는 조회는 행이 없어도 NULL 행을 돌려준다 — `Option`으로 읽는다).
  - `GET /api/runs/{id}/jennifer/pods?domain_id=<i64>` → `{ "domain_id", "slots", "truncated", "pods", "top" }`
  - `POST /api/runs/{id}/jennifer/pods/series` 본문 `{ "domain_id": i64, "names": [String] }` → `{ "domain_id", "slots", "series": { "<이름>": PodSeries } }`
  - 처리기 이름 `jennifer_api::run_pods`, `jennifer_api::run_pod_series`. 경로는 `app.rs`의 `/runs/{id}/jennifer` 줄 바로 아래.

규칙(R58·R59·R63):
- 404: run 없음 · `run_jennifer` 행 없음 · `snapshot_json` NULL · `started_at` NULL · `sample_domains`에 그 `domain_id`가 없음.
- `end_ms` = `ended_at − started_at`, `ended_at`이 NULL이면 `max(0, latest_recv_ms − started_at)`. `poll_seconds`는 저장된 snapshot에서.
- 연결 = `sample_domains`가 준 쌍 가운데 그 `domain_id`의 `connection_id`.
- `names`: 1–3개, 각 1–512바이트, 겹치지 않음 — 아니면 `ApiError::BadRequest`(한국어 사유 셋: 「pod 이름은 1개 이상 3개 이하로 보내야 합니다」·「pod 이름은 1바이트 이상 512바이트 이하여야 합니다」·「같은 pod 이름을 두 번 보낼 수 없습니다」).
- 행 읽기·계산 실패는 B1 처리기와 같은 500(로그에 run id와 오류만 — 본문·이름 없음).
- 두 처리기가 함께 쓰는 「404 판정 + `t0`·`end_ms`·`poll_seconds`·`connection_id` 구하기」와 「행을 흘려 빌더에 넣기」는 함수 하나씩으로 뽑는다(B1 처리기는 건드리지 않는다).

- [ ] **Step 1: 실패하는 통합 테스트** (`tests/jennifer_api_test.rs`의 라우터·DB 세우기 도우미를 본떠서. run·`run_jennifer`·표본 행을 store 함수로 직접 넣는다)

```rust
#[tokio::test] async fn pods_returns_summary()        // Task 1의 F를 넣고 GET → 200, json["slots"]==5, pods 이름 ["a","b","c"], top.proc_cpu ["a","b","c"], pods[0]["cpu_spark"] == [null,0.1,0.2,0.4]
#[tokio::test] async fn pods_wire_keys_exact()        // 응답 객체의 키 집합 == {domain_id, slots, truncated, pods, top}, pod 객체의 키 집합 == 11개(as_object().keys()로 — 없는 키와 null을 구분)
#[tokio::test] async fn pods_404_cases()              // run 없음 / run_jennifer 없음 / snapshot NULL / 그 도메인 표본 없음 → 각각 404
#[tokio::test] async fn pods_bad_domain_id_is_400()   // ?domain_id=abc, domain_id 없음
#[tokio::test] async fn pods_unended_run_uses_latest_recv() // ended_at NULL, 다른 도메인에 recv 40_000인 행 하나 → end_ms 40_000: F의 pods에 d가 있고 cpu_spark 길이가 8(40_001 // 5_000) — 이 도메인만의 가장 늦은 값(22_000)을 쓰면 4가 된다
#[tokio::test] async fn series_returns_arrays()       // POST {domain_id, names:["a","nope"]} → series.a.proc_cpu 길이 5, series.nope 모두 null
#[tokio::test] async fn series_rejects_bad_names()    // [] / 4개 / "" / 513바이트 / ["a","a"] → 400이고 본문 error가 위 사유 글자와 같다
#[tokio::test] async fn series_needs_json_content_type() // Content-Type 없이 POST → 415
#[tokio::test] async fn b1_response_unchanged()       // 같은 run의 GET /jennifer 응답에 "pods" 키가 없다(도메인 객체 키 집합이 B1 그대로)
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller --test jennifer_pods_api_test` → 404(경로 없음)로 실패. (bundle 빌드에서는 없는 경로가 200 `index.html`이다 — 테스트는 본문을 JSON으로 읽어 단언하므로 두 구성 모두에서 실패한다.)
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — 같은 명령 + `cargo nextest run -p handicap-controller --test jennifer_api_test`(B1 회귀 없음).
- [ ] **Step 5: 커밋** — `feat(controller): Jennifer pod용 읽기 API — 요약과 고른 pod의 선`

### Task 4: UI — 응답 스키마·불러오기·기억

**Files:**
- Modify: `ui/src/api/jennifer.ts`, `ui/src/api/hooks.ts`(`queryKeys` 객체에 키 둘 — 훅은 Task 9), `ui/src/jennifer/report/viewPrefs.ts`, `ui/src/i18n/ko.ts`(위 「화면 문구」 표 전체를 이 task에서 `jennifer.report`에 넣는다 — 뒤 task들이 쓴다)
- Test: `ui/src/api/__tests__/jennifer.pods.test.ts`(새 파일 — 문구 테스트도 여기), `ui/src/jennifer/report/__tests__/viewPrefs.test.ts`(있는 파일에 더한다)

**Interfaces:**
- Produces:

```ts
export const JenniferPodSchema: z.ZodType<…>   // .strict(): name, cpu_max|cpu_avg|heap_max|mem_max|tps_avg: number|null, first_ms, last_ms: int, appeared, gone: boolean, cpu_spark: (number|null)[]
export const JenniferPodsSchema                 // .strict(): domain_id, slots, truncated, pods: JenniferPod[], top: { proc_cpu, heap_used, proc_memory: string[] }
export const JenniferPodSeriesSchema            // .strict(): domain_id, slots, series: Record<string, { proc_cpu, heap_used, proc_memory, response_time: (number|null)[] }>
export type JenniferPod, JenniferPods, JenniferPodSeries, PodLine = JenniferPodSeries["series"][string]
export function getRunJenniferPods(runId: string, domainId: number, signal?: AbortSignal): Promise<JenniferPods>
export function postRunJenniferPodSeries(runId: string, domainId: number, names: string[], signal?: AbortSignal): Promise<JenniferPodSeries>
// hooks.ts의 queryKeys
runJenniferPods: (id: string, domainId: number) => ["run-jennifer-pods", id, domainId] as const
runJenniferPodSeries: (id: string, domainId: number, names: string[]) => ["run-jennifer-pod-series", id, domainId, ...names] as const   // names는 호출하는 쪽이 정렬해 준다
// viewPrefs
export type HotMode = "off" | "top3"; export type HotBy = "cpu" | "heap" | "mem";
export type ViewPrefs = { open: boolean; metrics: Record<MetricId, boolean>; hover: HoverMode; hot: HotMode; by: HotBy };
DEFAULT_PREFS.hot = "top3"; DEFAULT_PREFS.by = "cpu";
```

서버가 보내는 값은 늘 직렬화된다(`Option<f64>` → `null`) → `.nullable()`(`.optional()`·`.nullish()` 아님). 저장소 키는 그대로 `handicap:report:jennifer-view:v1` — 옛 값에 `hot`·`by`가 없으면 처음 값.

- [ ] **Step 1: 실패하는 테스트**

```ts
it("pods 응답을 읽는다 — null 통계와 null 흐름 점")           // 실제 모양 JSON(cpu_max: null, cpu_spark: [null, 0.1]) → parse 성공
it("모르는 키가 있으면 거부한다")                              // pods[0]에 extra 키 → throw
it("series를 POST JSON으로 보낸다")                           // fetch 스파이: method POST, content-type application/json, body == {"domain_id":10000,"names":["a","b"]}
it("실패 응답은 서버 사유로 throw")                           // 400 {error:"…"} → Error(message에 사유)
it("옛 저장값에는 hot·by 처음 값을 채운다")                    // {"open":true,"hover":"box"} → hot "top3", by "cpu", open true
it("hot·by가 이상한 값이면 처음 값")                           // {"hot":"x","by":1}
it("문구 표의 값이 그대로 들어 있다")                          // ko.jennifer.report.podListCountMax("24","23") === "pod 목록 (24개 — 동시에 가장 많았을 때 23개)", pctOfLimit(84) === "limits의 84%", baselineLimits("2,000","m") === "limits 2,000 m", podMore("50") === "50개 더 보기" (리터럴과 비교)
```

- [ ] **Step 2–4:** `pnpm test jennifer.pods` · `pnpm test viewPrefs` RED → 구현 → GREEN.
- [ ] **Step 5: 커밋** — `feat(ui): Jennifer pod 응답 스키마·불러오기, 튀는 pod 보기 설정 기억`

### Task 5: UI — 순수 계산과 호출 줄

**Files:**
- Create: `ui/src/jennifer/report/podCalc.ts`, `ui/src/jennifer/report/podQueue.ts`
- Test: `ui/src/jennifer/report/__tests__/podCalc.test.ts`, `ui/src/jennifer/report/__tests__/podQueue.test.ts`

**Interfaces:**
- Produces:

```ts
// podCalc.ts
export type PodSortKey = "name" | "cpu_max" | "cpu_avg" | "heap_max" | "mem_max" | "tps_avg";
export type PodSort = { key: PodSortKey; dir: 1 | -1 };
export const DEFAULT_POD_SORT: PodSort = { key: "cpu_max", dir: -1 };
export const POD_PAGE = 50;
export function nextSort(prev: PodSort, key: PodSortKey): PodSort;          // 같은 칸 → 방향 뒤집기, 다른 칸 → 이름 1 / 숫자 -1
export function sortPods(pods: JenniferPod[], s: PodSort): JenniferPod[];   // null은 방향과 무관하게 맨 아래, 값이 같으면 이름 오름차순, 이름 비교는 < (localeCompare 금지)
export function filterPods(pods: JenniferPod[], q: string): JenniferPod[];  // q가 비면 그대로, 아니면 name.includes(q)
export type Picked = { name: string; slot: 0 | 1 | 2 };
export function togglePick(picked: Picked[], name: string): Picked[];       // 있으면 빼고, 없으면 더한다(3개면 가장 먼저 고른 것을 빼고) — 새 pod는 비어 있는 가장 앞 slot
export function shownPods(picked: Picked[], hot: HotMode, top: string[]): Picked[]; // picked가 있으면 picked, 없고 hot=="top3"이면 top을 slot 0,1,2로, 아니면 []
export function pctOfLimit(v: number | null, limit: number | undefined): number | null; // 둘 다 유한하고 limit > 0일 때 Math.round(v / limit * 100), 아니면 null
export function sparkTop(pods: JenniferPod[]): number;                      // cpu_max의 최댓값, 없거나 0이면 1
export type RefLine = { kind: "rq" | "lm"; value: number; label: string };
export function baselineRefs(b: Baseline | undefined, metric: "cpu" | "mem", milli: boolean): RefLine[]; // mem: 있는 값만 / cpu: milli일 때만, 있는 값만. label = ko baselineRequests/Limits(toLocaleString 값, "MB"|"m")
export function cpuBaselineHidden(b: Baseline | undefined, milli: boolean): boolean; // !milli이고 cpu_request_m·cpu_limit_m 가운데 하나라도 있으면 true
export function refLabelBelow(refs: { kind: "rq" | "lm"; y: number }[]): "rq" | "lm" | null; // 둘이고 |y차| < 12이면 화면에서 아래쪽(y가 큰) 선의 kind, y가 같으면 "rq", 아니면 null

// podQueue.ts
export type PodQueue = { run<T>(task: (signal: AbortSignal) => Promise<T>, opts: { signal: AbortSignal; front: boolean }): Promise<T> };
export function createPodQueue(): PodQueue;   // 한 번에 하나. 차례가 왔을 때 opts.signal이 이미 끊겼으면 task를 부르지 않고 AbortError로 거부. front면 기다리는 back 호출들보다 앞, 먼저 기다리던 front 호출들보다는 뒤(front끼리는 넣은 순서).
```

- [ ] **Step 1: 실패하는 테스트**

```ts
// podCalc
it("nextSort — 같은 칸은 뒤집고 다른 칸은 이름 오름·숫자 내림")
it("sortPods — null은 오름·내림 모두 맨 아래, 같은 값은 이름 순")        // cpu_max [0.2, null, 0.2(name b), 0.5] 내림 → 0.5, a, b, null / 오름 → a, b, 0.5, null
it("sortPods — 이름은 글자 코드 순")                                   // ["b", "B", "a"] 오름 → ["B", "a", "b"]
it("filterPods — 대소문자 구분 부분 일치")
it("togglePick — 넷째를 고르면 첫째가 빠지고 그 색을 받는다")            // a(0) b(1) c(2) + d → b(1) c(2) d(0)
it("togglePick — 고른 것을 다시 누르면 빠지고 남은 것의 색은 그대로")
it("shownPods — 직접 고른 것이 튀는 pod를 이긴다")
it("pctOfLimit — 반올림, limit 없음·0·v null은 null")                  // (1681, 2000) → 84, (1441, 2048) → 70, (1, undefined) → null, (null, 5) → null, (1, 0) → null
it("baselineRefs — CPU는 밀리코어일 때만")                             // {cpu_request_m:500,cpu_limit_m:2000}, milli false → [], milli true → 두 줄, label "requests 500 m"·"limits 2,000 m"
it("cpuBaselineHidden — 코어 수가 없고 CPU 기준선이 적혀 있을 때만 true")
it("refLabelBelow — 12px 미만이면 아래쪽 선, 같으면 rq")                // [{rq,y:100},{lm,y:95}] → "rq" / [{rq,y:90},{lm,y:95}] → "lm" / y 같음 → "rq" / 차이 12 → null
it("sparkTop — 값이 없거나 0이면 1")
// podQueue
it("한 번에 하나만 돈다")                                              // 셋을 넣고 동시에 도는 수의 최댓값 == 1
it("front는 기다리는 back 앞에 서고, front끼리는 넣은 순서")           // A 도는 중, B(back) C(front) D(front) → 시작 순서 A, C, D, B
it("queue_skips_aborted — 차례 전에 끊긴 것은 부르지 않는다")          // task 스파이 호출 0회, AbortError로 거부
it("실패해도 다음 것이 돈다")
```

- [ ] **Step 2–4:** `pnpm test podCalc` · `pnpm test podQueue` RED → 구현 → GREEN.
- [ ] **Step 5: 커밋** — `feat(ui): Jennifer pod 목록 정렬·고르기·기준선 계산과 호출 줄`

### Task 6: UI — 그래프에 pod 선·기준선·%

**Files:**
- Modify: `ui/src/components/jennifer/report/JenniferChart.tsx`, `ui/src/components/jennifer/report/tokens.ts`
- Test: `ui/src/components/jennifer/report/__tests__/JenniferChart.test.tsx`(있는 파일에 더한다)

**Interfaces:**
- Consumes: `RefLine`·`refLabelBelow`(Task 5).
- Produces (`ChartProps`에 선택 칸 셋 — 주지 않으면 B1과 같은 DOM):

```ts
export type ChartLine = { label: string; color: string; width: number; values: (number | null)[]; short?: string };
lines?: ChartLine[];          // pod 선(폭 1.6). 평균선 아래·띠 위에 그린다. 값 표시에 한 줄씩: short ?? label
refs?: RefLine[];             // 가로 점선(stroke-dasharray "6 3", 폭 1.2) + 선 왼쪽 끝(x = ML + 4) 글자
pctOf?: number;               // 있으면 값 표시의 선·pod 선 뒤에 「 · limits의 n%」(ko pctOfLimit), 띠 줄은 「최소~최대 a ~ b」 한 줄 대신 「최대 b · limits의 n%」「최소 a · limits의 n%」 두 줄(ko seriesBandMax·seriesBandMin, 최대 먼저 — 목업 b2). 없으면 띠 줄은 B1의 한 줄 그대로
// tokens.ts C에 더한다(목업 b2 :root의 밝은 값)
s1: "#257de0", s2: "#f47230", s3: "#00b894", rq: "#9a6200", lm: "#c0362c"
export const POD_COLORS = [C.s1, C.s2, C.s3] as const;
```

목업과 다른 한 가지: 목업의 마우스 값은 숫자 뒤에 단위(「993 m」)를 붙이지만, 구현은 B1대로 단위 없이 숫자만 쓴다(단위는 그래프 제목에 있다).

규칙: 세로축 최댓값(`niceTop`)은 그려진 범위 안의 선·띠·**pod 선**·**기준선 값**을 모두 넣어 잡는다. 기준선 글자는 기본이 선 위(`y − 3`), `refLabelBelow`가 고른 선만 선 아래(`y + 11`). pod 선도 R49의 곡선·끊김·clip을 그대로 쓴다(`StaticLayer`가 그린다 — 올린 시각이 바뀌어도 다시 그려지지 않게 `lines`·`refs`는 참조가 같으면 같은 결과). 기준선 요소에는 `data-ref="rq"|"lm"`, pod 선 경로에는 `data-pod-line`.

- [ ] **Step 1: 실패하는 테스트**

```ts
it("lines·refs·pctOf가 없으면 data-pod-line·data-ref 요소가 없다")
it("pod 선을 준 수만큼 그린다")                                   // lines 3개 → [data-pod-line] 3개, stroke가 준 색
it("기준선을 점선과 글자로 그린다")                               // refs 2개 → [data-ref] line 2개, 글자 "requests 1,024 MB"·"limits 2,048 MB"
it("세로축이 기준선을 담는다")                                    // 값 최대 100, limits 2048 → 맨 위 눈금 글자가 2,048 이상인 수
it("세로축이 범위 밖 pod 값은 무시한다")                          // t > endMs 자리에만 9999인 pod 선 → 맨 위 눈금이 9999보다 작다
it("가까운 두 기준선은 아래쪽 선의 글자를 선 아래에 둔다")        // 같은 값 둘 → requests 글자의 y > 선의 y, limits 글자의 y < 선의 y
it("값 표시에 pod 줄과 %가 붙는다")                              // showValues "line", hoverMs를 표본 시각에 → "x2k4q 1,681 · limits의 84%" 글자; 띠는 두 줄 — 띠 hi 993·lo 577, pctOf 2000 → "최대 993 · limits의 50%"와 "최소 577 · limits의 29%", "최소~최대" 글자는 없다
it("pctOf가 없으면 %가 없고 띠는 「최소~최대」 한 줄")
it("pod 값이 없는 자리는 –")                                     // 그 자리 pod 선 값 null → "x2k4q –"
```

- [ ] **Step 2–4:** `pnpm test JenniferChart` RED → 구현 → GREEN. 그다음 `pnpm lint && pnpm build`.
- [ ] **Step 5: 되돌려 확인** — 세로축 계산에서 `refs`를 빼면 「세로축이 기준선을 담는다」가 RED. 원복.
- [ ] **Step 6: 커밋** — `feat(ui): Jennifer 그래프 — pod 선, 기준선, limits 대비 %`

### Task 7: UI — 도메인 카드에 기준선·메모리 요약·% (US4)

**Files:**
- Modify: `ui/src/components/jennifer/report/DomainCard.tsx`, `ui/src/jennifer/report/domainCalc.ts`(`DomainView.peakMem`), `ui/src/jennifer/report/format.ts`(`fmtAuto`를 옮겨 온다), `ui/src/components/jennifer/report/JenniferReportSection.tsx`(카드에 `baseline` 넘기기). 문구는 Task 4가 이미 넣었다 — `ko.ts`는 고치지 않는다.
- Test: `ui/src/components/jennifer/report/__tests__/DomainCard.test.tsx`(새 파일), `ui/src/jennifer/report/__tests__/domainCalc.test.ts`(있는 파일에 더한다)

**Interfaces:**
- Consumes: Task 5 `baselineRefs`·`cpuBaselineHidden`·`pctOfLimit`, Task 6 `refs`·`pctOf`.
- Produces: `fmtAuto(v: number): string`을 `DomainCard.tsx`에서 `ui/src/jennifer/report/format.ts`로 옮겨 export한다(Task 8이 쓴다). `DomainCard` props에 `baseline: Baseline | undefined`(절이 `snapshot.baselines[String(domain_id)]`로 넘긴다). `DomainView.peakMem: number | null`(그려진 범위 안 `proc_memory.hi`의 최댓값).

화면(R56·R69 ⓐⓑⓓ, 목업 ① 안 B):
- 요약 줄: 「pod 최고 CPU 1,681 m (limits의 84%)」 — 밀리코어이고 `cpu_limit_m`이 있을 때만 괄호. 새 칸 「pod 최고 메모리 1,441 MB」는 늘 있고 `mem_limit_mb`가 있으면 「 (limits의 70%)」. 괄호 부분은 목업 `.pct`(흐린 색·보통 굵기).
- 메모리 그래프에 `refs = baselineRefs(b, "mem", milli)`·`pctOf = b?.mem_limit_mb`, CPU 그래프에 `refs = baselineRefs(b, "cpu", milli)`·`pctOf = milli ? b?.cpu_limit_m : undefined`.
- 범례: 기준선을 하나라도 그렸으면 점선 견본 둘(`--rq`·`--lm` 색) + 「requests·limits는 손으로 적은 값」. `cpuBaselineHidden`이면 「CPU 기준선은 노드 코어 수를 적어야 그려집니다」. 범례 줄은 띠 그래프가 하나도 안 켜져 있어도 이 두 글이 있으면 보인다.
- `refs`·`charts`는 `useMemo`로 참조를 유지한다(올린 시각이 바뀔 때 정적 층이 다시 그려지지 않게 — 지금 `charts` memo의 의존에 `baseline`만 더한다).

- [ ] **Step 1: 실패하는 테스트**

```ts
it("메모리 요약은 늘 보이고 limits가 있으면 %가 붙는다")        // peakMem 1441, mem_limit_mb 2048 → "pod 최고 메모리" 옆 "1,441 MB"와 "(limits의 70%)"; limits 없음 → "limits의" 글자 없음
it("CPU 요약 %는 밀리코어이고 cpu_limit_m이 있을 때만")         // nodeCores 8 + limit 2000 → 있음 / nodeCores null → 없음 / limit 없음 → 없음
it("기준선이 있으면 그래프에 넘기고 범례에 적는다")              // [data-ref] 4개(mem 2 + cpu 2), 범례 "requests·limits는 손으로 적은 값"
it("기준선이 없으면 범례 글도 없다")
it("코어 수가 없으면 CPU 기준선을 안 그리고 이유를 적는다")      // CPU 그래프 안 [data-ref] 0개, "CPU 기준선은 노드 코어 수를 적어야 그려집니다"
it("그려진 범위 밖의 메모리 값은 요약에 안 쓰인다")              // domainCalc: t > endMs 자리의 hi 9999 → peakMem은 범위 안 최댓값
```

- [ ] **Step 2–4:** RED → 구현 → GREEN → `pnpm lint && pnpm test && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): Jennifer 도메인 카드 — requests·limits 기준선, pod 최고 메모리, limits 대비 %`
- [ ] **Step 6 (orchestrator, 커밋 뒤): 목업과 나란히 대조** — 가짜 서버 + 기준선·노드 코어 수를 적은 run 하나로 컨트롤러를 띄워 도메인 카드와 목업 b2의 카드를 스크린샷 둘로 나란히 본다(점선 색·글자 자리·요약 괄호의 흐린 색·범례 견본). 다르면 이 task 안에서 고친다.

### Task 8: UI — 「pod 목록」 컴포넌트

**Files:**
- Create: `ui/src/components/jennifer/report/PodList.tsx`
- Test: `ui/src/components/jennifer/report/__tests__/PodList.test.tsx`

**Interfaces:**
- Consumes: Task 4 `JenniferPod`, Task 5 `sortPods`·`filterPods`·`nextSort`·`DEFAULT_POD_SORT`·`POD_PAGE`·`sparkTop`·`pctOfLimit`·`Picked`, `fmtClock`·`fmtValue`·`fmtAuto`(`ui/src/jennifer/report/format.ts`), `linePath`(`curve.ts`), `cpuScale`.
- Produces:

```ts
type Props = {
  pods: JenniferPod[];
  truncated: boolean;
  shown: Picked[];                 // 지금 그래프에 선이 그려진 pod(색 견본·aria-selected)
  onPick: (name: string) => void;
  nodeCores: number | null;
  baseline: Baseline | undefined;
};
export function PodList(p: Props): JSX.Element;   // 표와 그 위아래 줄만. 접기(<details>)와 제목은 카드가 갖는다(Task 9).
```

화면(R54·R55·R68·R69 ⓒ, 목업 ② 안 B — `.tbl`·`table`·`th`·`td.name`·`td.note`·`.find`·`.more`·`.hint` CSS 그대로):
- 상자 `max-height: 340px; overflow: auto`, 머리 줄 `position: sticky; top: 0`. 상자에 `tabIndex={0}`(키보드로 스크롤).
- 칸 8개. 정렬되는 머리 칸 6개는 `<th tabIndex={0} aria-sort>` + Enter·Space, 정렬 중인 칸에 「 ▼」/「 ▲」. 「CPU 흐름」·「비고」는 정렬 없음.
- 행 `<tr tabIndex={0} aria-selected>` — 누르거나 Enter·Space면 `onPick(name)`. `shown`에 든 pod는 이름 앞에 그 색 견본(`POD_COLORS[slot]`).
- CPU 칸: 밀리코어면 `1,681 m`(값 × `cpuScale` factor, 소수 0), 아니면 노드 대비 %(`format.ts`의 `fmtAuto` — Task 7이 옮겨 둔다) + `%`. 최고 CPU·최고 메모리 칸은 limits가 있으면 뒤에 흐린 「· 84%」(CPU는 밀리코어일 때만). `null`은 「–」.
- CPU 흐름: 80×18 SVG, `cpu_spark`를 `linePath`(R49 곡선, `null`에서 끊김)로, 세로 범위 = `sparkTop(pods)`. `aria-hidden`.
- 비고: `appeared` → `podAppeared(time(m, s))`, `gone` → `podGone(…)`, 둘 다면 「, 」로 잇는다.
- pod가 `POD_PAGE`(50)개를 넘을 때만 위에 찾기 칸(`type="search"`, `aria-label`·placeholder = `podFind`)과 「N개 가운데 n개 보는 중」(찾는 중이면 앞에 「k개 찾음 · 」). 그릴 행 = 정렬·찾기 결과의 앞 `shownCount`개(처음 50), 더 있으면 상자 아래 `podMore(min(50, 남은 수))` 단추. 정렬·찾기를 바꾸면 `shownCount`를 50으로.
- 찾은 것이 없으면 한 행 `podNotFound`. `truncated`면 표 위에 `podsTruncated`(목업 `.note` 모양). 표 아래 `podListHint`.
- 긴 이름(63자)은 줄바꿈 없이(`white-space: nowrap`) — 상자가 가로로 스크롤한다.

- [ ] **Step 1: 실패하는 테스트**

```ts
it("처음엔 최고 CPU 내림차순")                                   // 첫 행 이름 == cpu_max가 가장 큰 pod, 그 th aria-sort="descending"
it("머리 칸을 누르면 정렬되고 다시 누르면 뒤집힌다 — Enter로도")
it("행을 누르거나 Enter·Space면 onPick")                         // user.click(row) → onPick("…"), keyboard
it("그려진 pod는 색 견본과 aria-selected")
it("50개 이하면 찾기 칸·더 보기가 없다")
it("51개면 50행 + 「1개 더 보기」, 누르면 51행")                  // tbody tr 수로 단언
it("120개면 「50개 더 보기」 → 100행 → 「20개 더 보기」")
it("찾으면 걸린 것만, 「k개 찾음 · N개 가운데 n개 보는 중」")     // 글자에 숫자가 실제로 들어 있는지 따로 단언(toContain("3"))
it("찾은 것이 없으면 안내 한 행")
it("정렬·찾기를 바꾸면 다시 50개부터")
it("비고 — 나타남·사라짐·둘 다")                                 // first_ms 370_000 appeared → "6분 10초에 나타남"
it("limits가 있으면 최고 CPU·최고 메모리 칸에 %")                // "1,681 m"과 "· 84%"; 코어 수 없으면 CPU 칸에 % 없음
it("null 통계는 –")
it("truncated면 안내가 보인다")
```

- [ ] **Step 2–4:** `pnpm test PodList` RED → 구현 → GREEN → `pnpm lint && pnpm build`.
- [ ] **Step 5: 커밋** — `feat(ui): Jennifer 「pod 목록」 — 정렬·찾기·더 보기·비고`

### Task 9: UI — 조작 줄·카드 배선(튀는 pod·직접 고르기·불러오기) (US3)

**Files:**
- Modify: `ui/src/components/jennifer/report/JenniferReportSection.tsx`(조작 줄 한 줄 더, 호출 줄 제공), `ui/src/components/jennifer/report/DomainCard.tsx`, `ui/src/api/hooks.ts`
- Create: `ui/src/components/jennifer/report/podQueueContext.ts`
- Test: `ui/src/components/jennifer/report/__tests__/DomainCard.pods.test.tsx`(새 파일), `ui/src/components/jennifer/report/__tests__/JenniferReportSection.test.tsx`(있는 파일에 더한다), `ui/src/components/jennifer/report/__tests__/DomainCard.test.tsx`(Task 7의 파일 — 새 필수 props와 감싸개를 맞춘다)
- **기존 테스트가 깨지는 곳**: 카드가 `useQuery`를 부르기 시작하므로 `QueryClientProvider` 없이 실제 `DomainCard`를 그리는 테스트는 던진다 — `JenniferReportSection.test.tsx`(지금은 `useRunJennifer`만 모킹)와 `DomainCard.test.tsx`. 두 파일 모두 `QueryClientProvider`로 감싸고, pod 불러오기 둘은 아래 Step 1의 `vi.mock` 펼침 방식으로 모킹한다(기본값: 끝나지 않는 promise — B1 테스트의 단언이 pod 선 때문에 달라지지 않게). 이 고침을 테스트 편집의 첫 순서로 한다.

**Interfaces:**
- Consumes: Task 4(불러오기·키·`HotMode`·`HotBy`), Task 5(`createPodQueue`·`shownPods`·`togglePick`), Task 6(`lines`), Task 8(`PodList`).
- Produces:

```ts
// podQueueContext.ts
export const PodQueueContext: React.Context<PodQueue | null>;
// hooks.ts
export function useRunJenniferPods(runId: string, domainId: number, opts: { enabled: boolean; front: boolean }): UseQueryResult<JenniferPods>;
export function useRunJenniferPodSeries(runId: string, domainId: number, names: string[], opts: { enabled: boolean; front: boolean }): UseQueryResult<JenniferPodSeries>;
// 둘 다 staleTime: Infinity, retry: false, queryFn = ({ signal }) => queue.run((s) => 불러오기(…, s), { signal, front }). names는 정렬해 키에 넣는다.
// PodQueueContext가 null이면(절 밖에서 카드만 그린 경우) 줄 없이 바로 부른다: 불러오기(…, signal).
// DomainCard props에 더한다
runId: string; collecting: boolean; hot: HotMode; by: HotBy;
```

화면(R53·R54·R67·R70):
- 절: 조작 줄 맨 위에 한 줄 — 「튀는 pod 표시」(끔 / 위에서 3개), 「기준」(CPU 최고 / 힙 최고 / 메모리 최고) — B1의 단추 묶음(`role="group"`·`aria-pressed`·`segBtnStyle`)과 같은 모양, 고르면 `prefs.hot`·`prefs.by` 저장. 그 아래 `pickHint` 한 줄. 절은 `createPodQueue()`를 한 번 만들어(`useState(() => createPodQueue())`) `PodQueueContext`로 내려 준다.
- 카드: 범례 아래에 `<details>` — 제목은 받기 전 `podList`, 받은 뒤 `podListCount(N)`, N > `pod_count`이면 `podListCountMax(N, M)`과 표 아래 `podCountNote`. 펼침 여부는 카드 상태(저장하지 않는다).
- 요약 호출 조건: `!collecting && (hot === "top3" || 목록 펼침)`. `front` = 목록 펼침.
- 그릴 pod = `shownPods(picked, hot, top[by])` — `by` → `proc_cpu`·`heap_used`·`proc_memory`. 선 호출 조건: `!collecting && 그릴 pod ≥ 1`, 이름 = 그릴 pod 이름(정렬). **선 호출은 늘 `front: true`**(직접 고르기·기준 바꾸기·표시 바꾸기로 생긴 호출이 아직 줄에 남은 다른 카드의 요약 호출보다 먼저 나간다 — R67. 처음 펼칠 때는 카드마다 요약 → 그 카드의 선 순서로 위에서부터 채워진다).
- 선 응답이 오면 띠 그래프 넷(CPU·힙·메모리·응답 시간)에 `lines` — CPU 값은 `cpuScale` factor를 곱한다. `label` = pod 이름, `short` = 이름 끝 5자, 색 = `POD_COLORS[slot]`. `lines` 배열은 `useMemo`로 만든다(의존: 선 응답·그릴 pod·`nodeCores`) — 올린 시각이 바뀔 때 그래프의 정적 층이 다시 그려지지 않게(`JenniferReportSection.test.tsx`의 다시 그리기 횟수 테스트가 지킨다). **응답의 `series`에 지금 그릴 이름이 없으면 그 pod의 선은 그리지 않는다**(낡은 응답으로 다른 pod를 그리지 않는다 — 키에 이름이 들어 있어 React Query가 가른다).
- 범례: 그려진 pod마다 색 견본 + 이름(목업 `.legend .name` — 고정폭 11.5px). `picked`가 있으면 `podClearPicked` 단추(목업 `.linkbtn`) → `picked = []`.
- 요약이나 선 호출이 실패하면 카드 안에 `podsFailed` + `podsRetry` 단추(`refetch`). 도메인 그래프는 그대로.
- `PodList`에는 `shown` = 그릴 pod, `onPick` = `togglePick`.

- [ ] **Step 1: 실패하는 테스트** (불러오기 둘은 `vi.mock("../../../../api/jennifer", async (orig) => ({ ...(await orig()), getRunJenniferPods: vi.fn(), postRunJenniferPodSeries: vi.fn() }))`, 카드는 `QueryClientProvider` + `PodQueueContext.Provider`로 감싼다)

```ts
it("튀는 pod가 꺼져 있고 목록이 접혀 있으면 아무것도 부르지 않는다")
it("위에서 3개면 요약을 부르고, 기준의 이름으로 선을 부른다")        // by "heap" → postRunJenniferPodSeries(run, domain, top.heap_used를 정렬한 것)
it("선이 오면 띠 그래프 넷에 pod 선이 3개씩 그려진다")              // 켜진 지표 cpu·heap·mem·rt → [data-pod-line] 12개, TPS 그래프에는 0개
it("CPU pod 선은 밀리코어로 환산된다")                              // nodeCores 8, 도메인 띠 hi 최댓값 2.0(→ 160 m, 세로축 200 → 소수 0자리), pod 값 0.21 → 값 표시 "17"(0.21 × 80 = 16.8)
it("collecting이면 부르지 않는다")
it("목록을 펼치면 요약을 부르고 제목에 수가 붙는다")                 // "pod 목록" → "pod 목록 (24개 — 동시에 가장 많았을 때 23개)", N ≤ M이면 "pod 목록 (23개)"이고 podCountNote 없음
it("행을 누르면 그 pod의 선으로 바뀌고, 해제하면 튀는 pod로 돌아온다") // 누른 뒤 postRunJenniferPodSeries 마지막 호출의 names == [누른 이름], 범례에 「직접 고른 pod 해제」
it("stale_series_not_drawn — 응답에 없는 이름의 선은 그리지 않는다") // 선 응답 series에 다른 이름만 → [data-pod-line] 0개
it("기준을 바꾸면 아직 보내지 않은 옛 선 호출은 나가지 않는다")       // 도메인 2개(둘째 카드의 top.proc_cpu 이름 셋과 top.heap_used 이름 셋은 서로 겹치지 않게): 두 카드의 요약이 온 뒤 첫 카드의 선 호출을 손으로 푸는 promise로 붙잡아 둔 채 by를 heap으로 → 붙잡은 것을 풀고 기다린 뒤, postRunJenniferPodSeries 호출 가운데 둘째 카드의 top.proc_cpu 이름으로 부른 것이 0회
it("실패하면 안내와 다시 시도, 누르면 다시 부른다")
it("truncated면 목록 위에 안내")
// 절
it("조작 줄에 튀는 pod·기준 단추가 있고 고르면 저장된다")            // localStorage 값의 hot·by
it("pod 호출은 한 번에 하나만 나간다")                               // 도메인 3개, 요약 불러오기를 손으로 푸는 promise로 → 동시에 진행 중인 수의 최댓값 1
```

- [ ] **Step 2–4:** RED → 구현 → GREEN → `pnpm lint && pnpm test && pnpm build`(전체).
- [ ] **Step 5: 되돌려 확인** — ① 호출 줄을 거치지 않고 바로 부르게 바꾸면 「한 번에 하나만」이 RED ② 호출 줄의 「차례 전에 끊겼으면 부르지 않는다」 검사를 빼면 「기준을 바꾸면 … 나가지 않는다」가 RED. 둘 다 본 뒤 원복.
- [ ] **Step 6: 커밋** — `feat(ui): Jennifer 절 — 튀는 pod 선, pod 목록에서 직접 고르기`
- [ ] **Step 7 (orchestrator, 커밋 뒤): 목업과 나란히 대조** — 조작 줄, pod 선 색, 범례의 pod 이름, 펼친 pod 목록(머리 줄·행 높이·고른 행 바탕·작은 선·비고)을 목업 b2와 스크린샷 둘로 나란히 본다. 다르면 이 task 안에서 고친다.

### Task 10: 가짜 서버·큰 run 넣기 스크립트 — 튀는 pod와 그 pod 바꾸기

**Files:**
- Modify: `scripts/fake-jennifer.py`, `scripts/seed-jennifer-run.py`
- Test: `scripts/test_fake_jennifer.py`(있는 파일에 더한다 — 그 파일의 실행 방법 그대로)

**Interfaces:**
- Produces:
  - `fake-jennifer.py --hot-pod`: 첫 도메인의 첫 pod가 `procCPU`를 다른 pod의 1.5배로 낸다. `--pod-swap-after S`와 함께 쓰면 **바뀌는 pod가 그 튀는 pod**다(spec §11 US3 행). 주지 않으면 지금과 같은 응답.
  - `seed-jennifer-run.py --hot-pod`·`--swap-at-slot N`: 넣는 run에서도 같은 모양(첫 도메인 첫 pod 1.5배, N번째 자리부터 그 pod 대신 새 이름).

- [ ] **Step 1:** `scripts/test_fake_jennifer.py`에 테스트 둘을 먼저 쓴다 — ① `--hot-pod`면 첫 도메인 첫 pod의 `procCPU`가 같은 응답 둘째 pod 값의 1.5배 ② `--hot-pod --pod-swap-after`면 바꾼 뒤 응답에 그 pod 이름이 없고 새 이름이 있다. 실패를 본 뒤 두 스크립트에 옵션을 더한다(옵션 없는 출력은 그대로 — 그 파일의 기존 테스트가 통과).
- [ ] **Step 2: 손 확인** — `--hot-pod --pod-swap-after 20`으로 띄우고 `curl -H 'Authorization: tok-test-1' 'http://127.0.0.1:7900/api/realtime/instance?domain_id=<첫 도메인>'`을 0초·25초에 불러, 첫 pod의 `procCPU`가 둘째 pod의 1.5배이고 25초 응답에 그 이름이 없고 새 이름이 있는지 본다.
- [ ] **Step 3: 커밋** — `chore(scripts): 가짜 Jennifer — 튀는 pod와 그 pod 바꾸기`

---

## 구현 뒤 (orchestrator)

1. **전체 게이트**: `just build && just lint && just test`, `cd ui && pnpm lint && pnpm test && pnpm build`, `find ui/src -name '*.test.ts*' | grep -v __tests__`(출력 0), `cargo nextest run -p handicap-controller --features in-process`.
2. **최종 리뷰**: `handicap-reviewer`(와이어 1:1 — Rust `PodStat`·`PodSummary`·`PodSeries` ↔ Zod 스키마 키·`null` 처리, B1 응답 불변, deferral 추적).
3. **보안 리뷰**: `security-reviewer` 필수(spec §10 — pod 이름이 응답에 실리고, 바깥 응답을 다시 읽는 경로가 늘었다). 초점: 할당 상한, `names` 검증, 로그에 이름·본문이 나가지 않는지, POST의 `Content-Type` 검사.
4. **라이브 검증**(`/live-verify`, spec §11·R57 — 워크트리 자체 바이너리로):
   - US3: `fake-jennifer.py --hot-pod --pod-swap-after <run 중간>` + 계단 run → 튀는 pod 3개 선, 첫째가 1.5배 pod, 그 선이 바뀐 시각에서 끊김, 목록 비고 「사라짐」·「나타남」, 행 누르기·해제, 목록의 최고 CPU = DB 원문에서 따로 계산한 값(스크래치 Python).
   - US4: 기준선·노드 코어 수를 적고 run → 점선·값·CPU 단위 m·요약·목록·마우스 값의 %(손으로 계산한 값과 같다). 노드 코어 수를 지우고 다시 run → CPU 기준선 없음 + 범례 이유.
   - 극단값(R57): 도메인 12 · pod 합쳐 100 · 720자리 · 이름 63자 · 390px에서 pod 선·목록·기준선 글자의 겹침·잘림을 rect로 잰다. 기준선 둘이 같은 값, limits가 값의 10배인 run도. 글자 폭은 `letter-spacing: 0.12em`을 넣어 Windows 글꼴 폭도 흉내 낸다.
   - 큰 도메인: `seed-jennifer-run.py`로 pod 1,000개 · 720자리 run을 넣고 `--release` 컨트롤러에서 R58·R63 응답 시간, 각 호출의 RSS 증가(≤ 32 MiB), 도메인 12개 run에서 절을 펼쳐 모든 pod 호출이 끝날 때까지의 RSS 증가(≤ 32 MiB), pod 1,000개 목록의 「더 보기」·찾기 글자 하나·정렬 뒤 다시 그려질 때까지의 시간(각 ≤ 200 ms)을 재서 build-log에 적는다.
   - 진입 화면: 「Jennifer 지표」 절이 그려지는 곳을 `grep -rn 'JenniferReportSection' ui/src --include='*.tsx'`로 열거해 각각에서 본다.
   - S-D: 실제 응답 둘을 파일로 받아 `JenniferPodsSchema`·`JenniferPodSeriesSchema`로 읽는다(화면이 오류 없이 그리면 그것으로 갈음해도 된다 — 어느 쪽으로 했는지 build-log에).
5. **마무리**(`/finish-slice`): build-log 한 단락, roadmap §B 새 블록(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1) — 사용자 결정(매번 계산·저장은 뒤로, % 안 B, 목록 안 B + 높이 고정, US3 「바꾸기」), 확인 대기(spec §10 「B2 설계에서 내가 정한 것」), 후보(계산 결과 저장, 서버 쪽 동시 호출 묶기), §A19 상태 줄, 릴리즈 노트 줄.

## 사실 주장과 그 명령

| 주장 | 명령 |
|---|---|
| B1 읽기 처리기는 `run_metrics`이고 경로는 `/runs/{id}/jennifer` | `grep -n 'jennifer_api::run_metrics' crates/controller/src/app.rs` |
| 표본 행을 한 행씩 받는 함수·도메인 쌍 함수 | `grep -n -E 'pub (async )?fn (samples_stream\|sample_domains\|get_run)' crates/controller/src/store/jennifer.rs` |
| `read.rs`의 읽기 부품은 비공개 타입이다 | `grep -n -E '^(struct\|enum\|fn) (PodItem\|Field\|Number\|Name\|TopKey\|SlotSeed\|ItemsSeed\|skip_seq\|skip_map)' crates/controller/src/jennifer/read.rs` |
| B1의 이름 읽기는 길이를 보기 전에 글자를 만든다 | `grep -n -A3 'fn visit_str<E>(self, s: &str) -> Result<Name, E>' crates/controller/src/jennifer/read.rs` |
| 세는 할당기 테스트 선례 | `ls crates/controller/tests/jennifer_decode_alloc_test.rs` |
| `MAX_BODY_BYTES` = 8 MiB, `gunzip_capped` | `grep -n -E 'pub const MAX_BODY_BYTES\|pub fn gunzip_capped' crates/controller/src/jennifer/client.rs` |
| B1 그래프의 props와 값 표시 줄 | `grep -n -E 'export type (ChartLine\|ChartProps)' ui/src/components/jennifer/report/JenniferChart.tsx` |
| 카드의 요약 칸 셋·범례 | `grep -n -E 'kpiTps\|kpiCpu\|kpiHeap\|legendMean\|legendBand' ui/src/components/jennifer/report/DomainCard.tsx` |
| 보기 설정 키와 칸 | `grep -n -E 'const KEY\|export type ViewPrefs' ui/src/jennifer/report/viewPrefs.ts` |
| 기준선 스키마의 네 칸(선택) | `grep -n -A7 'export const BaselineSchema' ui/src/api/jennifer.ts` |
| 색 토큰 파일에 pod 색·기준선 색이 아직 없다 | `grep -c -E 's1\|rq:' ui/src/components/jennifer/report/tokens.ts` → 0 |
| 시각 글자 함수 | `grep -n 'export function fmtClock' ui/src/jennifer/report/format.ts`, `grep -n 'time: (m: number, s: number)' ui/src/i18n/ko.ts` |
| 가짜 서버의 pod 바꾸기 옵션 | `grep -n 'pod-swap-after' scripts/fake-jennifer.py` |
| 구간 수 계산 예 | `python3 -c "print(20001//5000, min(40, 3600001//5000), 20000*4//20001, 5000*4//20001, 5001*4//20001)"` → `4 40 3 0 1` |
| % 예 | `python3 -c "print(round(1681/2000*100), round(1441/2048*100))"` → `84 70` |
