# Jennifer 지표 조각 B1 — 읽기 API와 도메인 그래프 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

REVIEW-GATE: APPROVED

(고친 판 — spec-plan-reviewer 5회, 4회 APPROVE-WITH-FIXES 뒤 clean APPROVE, 2026-11-28. 처음 판은 spec-plan-reviewer 4회 뒤 clean APPROVE, 2026-11-28. **그 뒤 구현 중 고침(같은 날)**: 사용자가 「큰 서비스는 pod가 1,000개를 넘는다」고 알려 「안 A — 도메인 값은 컨트롤러가 계산」으로 정했다(spec R29 정정). Task 1·2·3·9는 처음 판대로 구현·리뷰가 끝났고(`2b9e6eb3`..`0aa8a945`), **Task 10을 더하고 Task 4·5·6·8과 Global Constraints·Review Focus·라이브 표를 고쳤다**. 실행 순서 = 10 → 4 → 5 → 6 → 7 → 8.)

**Goal:** 끝난 run의 리포트에 「Jennifer 지표」 절을 더한다 — 조각 A가 저장한 응답 원문을 읽는 API(`GET /api/runs/{id}/jennifer`)와, 도메인별 TPS·CPU·힙·메모리·응답 시간·동시 사용자 그래프(합계 선 / pod 평균선 + 최소~최대 띠), 시각 어긋남 정보.

**Architecture:** 컨트롤러는 `run_jennifer_samples`의 gzip 원문을 도메인 하나씩, 한 행씩 풀어 **그 자리의 도메인 값(합계·평균·최소·최대·가중 평균)만 계산한** 시계열 JSON을 만든다(순수 함수 모듈 `jennifer/read.rs` + 얇은 REST 처리기) — 응답 크기와 컨트롤러가 쥐는 결과가 pod 수와 무관하다(읽는 동안 쥐는 것은 DB 행 최악 60개 — Task 4). 화면은 그 값을 단위만 바꿔(CPU 밀리코어) 직접 그리는 SVG 그래프(Recharts 아님)로 그린다. 엔진·워커·proto·DB 표는 바뀌지 않는다.

**Tech Stack:** Rust(axum·sqlx·serde·flate2 — 모두 조각 A에서 이미 의존), TypeScript/React(Zod·React Query·직접 그리는 SVG), 가짜 서버 `scripts/fake-jennifer.py`.

**Spec:** `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` — §7(R29–R44), §8의 R45–R52·R57, §11. US1·US5. **시각 기준 = `docs/superpowers/mockups/2026-11-28-jennifer-report.html`의 CSS·마크업**(참고용이 아니다 — 색·굵기·간격·칩 모양을 그대로 옮긴다). 자리 = 목업 ① 안 B, 지연 추정 = 도메인 제목 옆 칩(사용자 선택 2026-11-28).

## Global Constraints

- 엔진·워커·proto·마이그레이션은 건드리지 않는다. 새 DB 표·칸 없음.
- 토큰·Jennifer 주소는 이 API 응답에 없다(`snapshot_json`에 원래 없다 — 응답에 `base_url`·`token` 글자가 없음을 테스트로 고정).
- 이 API가 새로 만드는 응답 칸은 **늘 직렬화**한다(`skip_serializing_if` 없음) → UI Zod는 `.nullable()`(`.optional()`·`.default()` 금지, `ui/CLAUDE.md` S-D 함정). 예외 하나: `snapshot.baselines`의 안쪽 네 값은 조각 A의 `Baseline`이 빈 값을 빼고 직렬화하므로(`jennifer/config.rs`) 기존 `BaselineSchema`(`.optional()`)를 그대로 쓴다.
- 목업과 다르게 가는 곳 — **셋 다 사용자 승인(2026-11-28, 다시 묻지 않는다)**: CPU 그래프 세로축은 0–100 고정이 아니라 자동(실제 값이 「노드 대비 %」라 0.1 안팎이다 — 「좋아」) · 부하 그래프의 이름은 「보낸 요청」이 아니라 「요청 수」(「오케이」) · 그래프는 놓인 칸의 실제 폭에 맞춰 그린다(「원하던 거야」).
- 화면 문구는 모두 `ui/src/i18n/ko.ts`의 `jennifer.report` 묶음을 거친다(aria-label 포함). 문구는 아래 「화면 문구」 표 그대로(byte-exact).
- 그래프는 직접 그리는 SVG. Recharts를 쓰지 않는다(R51).
- 선은 x에 대한 단조 3차 보간(Fritsch–Carlson). 선이 끊기는 것은 `null` 자리뿐(R49).
- pod 수에 상한을 두지 않는다. 읽기 경로는 pod별 값을 자리를 넘겨 쥐지 않는다(R37) — 응답에 pod 이름·pod별 시계열이 없다.
- B2 몫은 만들지 않는다: 「튀는 pod 표시」·「기준」 조작, pod 표, pod 선, 기준선(R53–R56), pod용 읽기 API. 목업의 조작 줄 첫 줄과 `<details>` pod 표는 B1 화면에 없다.
- 공개 리포: 픽스처에는 가짜 도메인·pod 이름만(`auth-api-…`, 「로그인」 등 목업·`scripts/fake-jennifer.py`의 이름).
- 놀라운 동작을 변호하는 주석 금지(`docs/dev/working-rules.md` §7). 사실(불변식·순서)만 적는다.
- Rust는 clippy `-D warnings` 깨끗하게. UI 커밋 전 `pnpm lint && pnpm test && pnpm build`.
- 커밋·검증은 단일 FOREGROUND 호출, `| tail`·`--no-verify` 금지.

## 화면 문구 (`ko.jennifer.report`, byte-exact)

| 키 | 값 |
|---|---|
| `title` | `Jennifer 지표` |
| `foldSummary(domains, pods, poll, failed, skipped)` | `도메인 ${domains}개 · pod ${pods}개 · 갱신 주기 ${poll}초 · 실패 ${failed}회 · 건너뜀 ${skipped}회` (숫자는 `toLocaleString("ko-KR")`) |
| `toggleAria(open)` | `Jennifer 지표 ${open ? "접기" : "펼치기"}` |
| 시각 정보 줄(조각 키 — 컴포넌트가 숫자만 `<b>`로 감싸 잇는다, 목업 `.timing b`) | `timingLead` = `값의 시각 = handicap이 받은 시각 · 갱신 주기 ` · `pollUnit(n)` = `${n}초` · `elapsedLead` = ` · 요청 걸린 시간 중앙 ` · `elapsedMs(n)` = `${n} ms` · `elapsedRange(min, max)` = `(최소 ${min} ~ 최대 ${max})` · `elapsedNone` = ` · 요청 걸린 시간 –` · `failedLead` = ` · 실패 ` · `skippedLead` = ` · 건너뜀 ` · `times(n)` = `${n}회` |
| 그 줄의 이어 붙인 글자(테스트가 `textContent`로 단언) | `값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 중앙 1,500 ms(최소 1,237 ~ 최대 1,855) · 실패 3회 · 건너뜀 1회` — 굵은 글자는 `5초`·`1,500 ms`·`3회`·`1회` |
| `lagHint` | `지연 추정은 도메인 제목 옆에 있습니다(handicap 요청 수와 Jennifer TPS가 가장 잘 맞는 밀림 — 값을 보정하지는 않습니다).` |
| `clockNote` | `부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다` |
| `lag(seconds)` | `지연 추정 ${seconds}초` |
| `lagNone` | `지연 추정 불가` |
| `collecting` | `수집을 마무리하는 중입니다…` |
| `loadError` | `Jennifer 지표를 불러오지 못했습니다` |
| `loadTitle` | `부하` |
| `loadSub` | `handicap의 초당 요청 수` |
| `loadChartTitle` / `loadChartUnit` / `loadSeries` | `요청 수` / `초당` / `요청 수` |
| `hoverIdle` | `그래프 위에 올리면 모든 그래프에 같은 시각 선이 생깁니다` |
| `hoverClock(time, stage, rps)` | `시각 ${time}` + (stage가 있으면 ` · ${stage}단`) + ` · 요청 ${rps}/초` |
| `stage(n)` | `${n}단` |
| `metricsLabel` | `보일 지표` |
| `hoverLabel` | `마우스를 올렸을 때 값` |
| `hoverModes.one` / `.box` / `.line` | `올린 그래프만` / `모든 그래프에 상자로` / `모든 그래프 아래 한 줄로` |
| `metric.tps` / `.cpu` / `.heap` / `.mem` / `.rt` / `.users` | `TPS` / `CPU` / `힙 사용` / `메모리` / `응답 시간` / `동시 사용자` |
| `tickMinutes(n)` / `tickSeconds(n)` | `${n}분` / `${n}초` |
| `unitSum` | `도메인 합계` |
| `unitMbPod` / `unitMsPod` | `MB · pod별` / `ms · pod별` |
| `unitCpuPct` | `노드 대비 % · pod별` |
| `unitCpuMilli(cores)` | `m · pod별 · 노드 ${cores}코어 기준 환산(추정)` |
| `domainSub(id, pods)` | `도메인 ${id} · pod ${pods}개` (이름이 있을 때 제목 옆) |
| `domainSubNoName(pods)` | `pod ${pods}개` (이름이 없을 때 — 제목이 이미 「도메인 <id>」라 id를 두 번 적지 않는다) |
| 이름이 없는 도메인의 제목 | 기존 `ko.jennifer.domainIdOnly(id)`(= `도메인 ${id}`)를 그대로 쓴다 — 새 키를 만들지 않는다 |
| `kpiTps` / `kpiCpu` / `kpiHeap` | `최고 TPS 합계` / `pod 최고 CPU` / `pod 최고 힙` |
| `legendMean` / `legendBand` / `seriesSum` / `seriesMean` / `seriesBand` | `pod 평균` / `pod 최소~최대` / `합계` / `pod 평균` / `최소~최대` |
| `failedSlot` | `수집 실패 — 값 없음` |
| `time(m, s)` | `${m}분 ${두 자리 s}초` |

「환산(추정)」의 「(추정)」은 spec §10의 밀리코어 확인 전이라 붙인다(R41).

## Review Focus

1. **한 응답에 같은 `instanceName`이 둘** — 첫 번째만 쓴다(합계·pod 수에 두 번 세지 않는다) → Task 10 테스트.
2. **숫자가 아닌 값·없는 칸**(`"tps": "NaN"`, `null`, 칸 없음) — 그 pod의 그 값만 빼고 계산, 응답 전체는 성공 → Task 10 테스트.
3. **`started_at`보다 이른 표본·음수 `t_ms`**(시계가 뒤로 간 경우) — 패닉 없이 그대로 내고 화면은 `[0, end_ms]` 밖을 그리지 않는다 → Task 10(`build_negative_t_ms_is_kept`)·Task 7(`negative and beyond-end points`) 테스트.
4. **모든 pod의 `tps`가 0인 자리의 응답 시간** — 0으로 나누지 않고 값 없음(선 끊김) → Task 10 테스트.
5. **성공한 자리가 하나뿐인 도메인**(선분을 만들 점이 1개) — 그래프가 NaN 없이 점 하나로 그려진다 → Task 6·7 테스트.
6. **pod가 1,000개인 응답** — 상한에 걸리지 않고, 그 자리의 배열 원소는 pod 10개일 때와 같이 하나다 → Task 10 테스트·라이브 R57.

---

### Task 1: 저장소 읽기 함수

> **끝난 task(`2b9e6eb3`) — 아래는 그때의 글이다.** `samples_for_domain`과 그 테스트는 Task 10이 한 행씩 주는 `samples_stream`으로 바꾼다. `SampleRow`·`sample_domains`·`requests_by_second`는 그대로 남는다.

**Files:**
- Modify: `crates/controller/src/store/jennifer.rs`(끝의 `count_samples` 아래, 테스트는 같은 파일 `mod tests`)
- Modify: `crates/controller/src/store/metrics.rs`

**Interfaces:**
- Produces:
  ```rust
  // store/jennifer.rs
  #[derive(Debug, Clone)]
  pub struct SampleRow { pub seq: i64, pub sent_ms: i64, pub recv_ms: i64, pub ok: bool, pub body_gz: Option<Vec<u8>> }
  /// 그 run에 표본이 있는 (connection_id, domain_id) — connection_id, domain_id 오름차순.
  pub async fn sample_domains(db: &Db, run_id: &str) -> sqlx::Result<Vec<(i64, i64)>>;
  /// 한 도메인의 표본 — seq 오름차순.
  pub async fn samples_for_domain(db: &Db, run_id: &str, connection_id: i64, domain_id: i64) -> sqlx::Result<Vec<SampleRow>>;
  // store/metrics.rs
  /// 초별 요청 수(모든 워커·스텝 합) — ts_second 오름차순. (ts_second, count)
  pub async fn requests_by_second(db: &Db, run_id: &str) -> sqlx::Result<Vec<(i64, i64)>>;
  ```

- [ ] **Step 1: 실패하는 테스트** — `store/jennifer.rs` `mod tests`에(기존 `sample_insert_and_count`의 픽스처 방식 그대로):
  - `sample_domains_are_distinct_and_sorted`: run `r1`에 (1,10001,seq0)·(1,10000,seq0)·(1,10000,seq1), run `r2`에 (1,10002,seq0)을 넣고 `sample_domains(&db,"r1")` == `vec![(1,10000),(1,10001)]`.
  - `samples_for_domain_orders_by_seq_and_keeps_failures`: (1,10000)에 seq 2(ok, body `b"x"`)·seq 0(ok, body `b"y"`)·seq 1(실패, body 없음) 순서로 넣고 결과의 `seq` == `[0,1,2]`, `ok` == `[true,false,true]`, `body_gz` == `[Some(b"y"),None,Some(b"x")]`, `sent_ms`·`recv_ms`가 넣은 값.
  - `store/metrics.rs` `mod tests`(없으면 만든다 — 기존 `insert_batch` 테스트가 있는 파일의 방식): `requests_by_second_sums_workers_and_steps`(`run_metrics.run_id`는 `runs(id)` 외래 키가 켜져 있다 — 두 run 모두 시나리오·run 행을 먼저 넣는다): `insert_batch`로 ts 100에 (worker `w1`, step `a`, count 3)·(worker `w2`, step `a`, count 4)·(worker `w1`, step `b`, count 5), ts 102에 count 7 → `vec![(100,12),(102,7)]`. 다른 run의 행은 섞이지 않는다.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller sample_domains samples_for_domain requests_by_second` → 컴파일 실패(함수 없음).
- [ ] **Step 3:** 세 함수 구현. SQL: `SELECT DISTINCT connection_id, domain_id … ORDER BY connection_id, domain_id` / `SELECT seq,sent_ms,recv_ms,ok,body_gz … ORDER BY seq` / `SELECT ts_second, SUM(count) AS n FROM run_metrics WHERE run_id = ? GROUP BY ts_second ORDER BY ts_second`.
- [ ] **Step 4:** 같은 명령 → PASS.
- [ ] **Step 5: Commit** `feat(controller): Jennifer 표본·초별 요청 수 읽기 함수`

### Task 2: 원문 풀기와 도메인 시계열 (순수 함수)

> **끝난 task(`7f94f7cd`·`4f3db600`) — 아래는 그때의 글이다.** 이 task가 만든 pod별 타입·함수(`METRICS`·`PodValues`·`decode_body`·`PodSeries`·`PodMetricSeries`·`DomainSeries.pods`, 수정 때 더한 `MAX_PODS_PER_DOMAIN`)는 Task 10이 바꾼다. 남는 것: `client::gunzip_capped`, `tests/jennifer_read_test.rs`, `build_domain`·`tps_sum`의 이름.

**Files:**
- Create: `crates/controller/src/jennifer/read.rs`
- Create: `crates/controller/tests/jennifer_read_test.rs`(Step 0 — Task 4가 채운다)
- Modify: `crates/controller/src/jennifer/mod.rs`(`pub mod read;`), `crates/controller/src/jennifer/client.rs`(`gunzip_capped`)

**Interfaces:**
- Consumes: `store::jennifer::SampleRow`(Task 1), `jennifer::client::MAX_BODY_BYTES`(8 MiB — 수집 때의 상한).
- Produces(`client.rs`): `pub fn gunzip_capped(gz: &[u8], max: usize) -> Option<Vec<u8>>` — `Read::take(max + 1)`로 풀고, 풀기 실패거나 `max`를 넘으면 `None`(풀어 놓은 크기에 상한 — 읽을 때도 8 MiB를 넘는 본문은 실패 자리).
- Produces:
  ```rust
  /// (Jennifer 응답의 칸 이름, API의 칸 이름) — 이 순서가 `PodSeries.series`의 순서.
  pub const METRICS: [(&str, &str); 8] = [("tps","tps"),("procCPU","proc_cpu"),("procMemory","proc_memory"),("heapUsed","heap_used"),
      ("heapCommitted","heap_committed"),("responseTime","response_time"),("concurrentUser","concurrent_user"),("activeService","active_service")];
  pub struct PodValues { pub name: String, pub values: [Option<f64>; 8] }
  /// gzip 풀기·JSON 읽기·`result` 배열 찾기 중 하나라도 실패하면 None(R36).
  pub fn decode_body(gz: &[u8]) -> Option<Vec<PodValues>>;
  #[derive(Debug, Serialize, PartialEq)]
  pub struct PodSeries { pub name: String, pub first_index: usize, pub last_index: usize, pub series: PodMetricSeries }
  /// 여덟 칸을 API 이름으로 직렬화한다(`tps`, `proc_cpu`, …). 각 칸 = Vec<Option<f64>>, 길이 = 자리 수.
  #[derive(Debug, Serialize, PartialEq)] pub struct PodMetricSeries { /* tps, proc_cpu, proc_memory, heap_used, heap_committed, response_time, concurrent_user, active_service */ }
  #[derive(Debug, PartialEq)]
  pub struct DomainSeries { pub t_ms: Vec<i64>, pub ok: Vec<bool>, pub sent_recv_ok: Vec<(i64, i64)> /* 성공한 요청의 (sent_ms, recv_ms) */, pub pods: Vec<PodSeries> }
  /// 한 도메인의 표본(seq 순)을 시계열로. `t_ms[i] = recv_ms − t0_ms`. 풀어 놓은 본문은 한 행씩 쓰고 버린다(R37).
  pub fn build_domain(rows: Vec<SampleRow>, t0_ms: i64) -> DomainSeries;
  /// 성공한 자리마다 (그 자리 번호, 값이 있는 pod의 tps 합). 값이 있는 pod가 없으면 그 자리는 뺀다.
  pub fn tps_sum(d: &DomainSeries) -> Vec<(usize, f64)>;
  ```

규칙(테스트가 고정): 값은 JSON 숫자이고 유한할 때만 `Some`(문자열·`null`·없는 칸·비유한 → `None`). `instanceName`이 문자열이 아닌 항목은 버린다. 한 응답에 같은 이름이 둘이면 첫 번째만. pod 순서 = 처음 나타난 자리 순, 같은 자리 안에서는 응답 순서. `ok[i]` = 행의 `ok`가 참이고 `decode_body`가 `Some`. 실패 자리에서 모든 pod 값은 `None`. `first_index`·`last_index` = 그 pod가 응답에 있던 첫·마지막 자리.

- [ ] **Step 0: 통합 테스트 파일 먼저** — `crates/controller/tests/jennifer_read_test.rs`를 만든다: `jennifer_api_test.rs`의 `make_app`·`send_raw`·`send`를 **복사**하고(그 세 함수가 쓰는 `use`만 — `json`·`wiremock`을 같이 옮기면 쓰지 않는 import로 clippy가 실패한다) 테스트 하나 `unknown_run_is_404`(`GET /api/runs/nope/jennifer` → 404, `send`로). 경로가 아직 없어 지금도 404로 통과한다 — Task 4가 이 파일에 나머지 테스트를 더한다. 이 파일이 있어야 `tdd-guard`가 `jennifer/mod.rs`(인라인 테스트가 없는 파일) 편집을 막지 않는다.
- [ ] **Step 1: 실패하는 테스트**(`read.rs` `mod tests`, 본문은 `client::gzip(json.as_bytes())`로 만든다):
  - `gunzip_capped_limits_output`(`client.rs` `mod tests`): `gzip(&[0u8; 100])`을 `gunzip_capped(.., 100)` → `Some`(길이 100), `gunzip_capped(.., 99)` → `None`, gzip이 아닌 바이트 → `None`.
  - `decode_reads_eight_values`: `{"result":[{"instanceName":"auth-api-a","tps":0.2,"procCPU":0.127,"procMemory":2255.6,"heapUsed":1115.0,"heapCommitted":1570.0,"responseTime":0.0,"concurrentUser":0.99,"activeService":0,"arrivalRate":9.9}]}` → 이름 `auth-api-a`, 값 `[Some(0.2),Some(0.127),Some(2255.6),Some(1115.0),Some(1570.0),Some(0.0),Some(0.99),Some(0.0)]`.
  - `decode_bad_inputs_are_none`: gzip이 아닌 바이트 · gzip한 `not json` · gzip한 `{"result":5}` · gzip한 `[1]` → 모두 `None`.
  - `decode_non_numeric_and_missing_are_none_values`: `"tps":"NaN"`, `"procCPU":null`, `heapUsed` 없음 → 그 칸만 `None`, 나머지 `Some`.
  - `decode_duplicate_name_keeps_first`: 같은 `instanceName` 둘(tps 1.0, 2.0) → 항목 1개, tps `Some(1.0)`.
  - `build_series_with_failure_and_pod_change`: `t0_ms` 1000, 자리 0(recv 3100, pod `a`·`b`), 자리 1(실패 행, recv 8103), 자리 2(recv 13101, pod `b`·`c`), 자리 3(ok 행인데 본문이 깨짐, recv 18000) → `t_ms` `[2100,7103,12101,17000]`, `ok` `[true,false,true,false]`, pod 순서 `[a,b,c]`, `a`의 first/last `(0,0)`·tps `[Some,None,None,None]`, `b` `(0,2)`, `c` `(2,2)`·tps `[None,None,Some,None]`, `sent_recv_ok` 길이 2.
  - `build_negative_t_ms_is_kept`: `t0_ms` 5000, recv 4000 → `t_ms` `[-1000]`.
  - `tps_sum_skips_failed`: 위 시계열에서 `[(0, a+b), (2, b+c)]`(정확한 합을 픽스처 값으로 단언).
- [ ] **Step 2:** `cargo nextest run -p handicap-controller jennifer::read gunzip_capped` → 컴파일 실패(Step 4도 같은 필터).
- [ ] **Step 3:** 구현. `decode_body`는 `gunzip_capped(gz, MAX_BODY_BYTES)` 뒤 `serde_json::Value`로 읽어 `result` 배열을 돈다. `build_domain`은 행을 소비하며(`into_iter`) 행마다 `decode_body` → 값만 옮기고 본문을 버린다. 새 pod가 나타나면 그때까지의 자리를 `None`으로 채운 벡터를 만든다.
- [ ] **Step 4:** PASS + `cargo clippy -p handicap-controller --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** `feat(controller): Jennifer 원문에서 pod별 시계열 만들기`

### Task 3: 시각 정보와 지연 추정 (순수 함수)

**Files:**
- Modify: `crates/controller/src/jennifer/read.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Serialize, PartialEq)] pub struct Elapsed { pub min: i64, pub median: i64, pub max: i64 }
  /// 성공한 요청의 `recv − sent`. 비었으면 None. 중앙 = 정렬한 뒤 `(n − 1) / 2`번째(짝수면 가운데 둘 중 작은 값, R42).
  pub fn elapsed(sent_recv_ok: &[(i64, i64)]) -> Option<Elapsed>;
  /// R30. `run_ended_at`은 runs.ended_at(ms).
  pub fn collecting(jennifer_ended_ms: Option<i64>, run_terminal: bool, run_ended_at: Option<i64>, poll_seconds: u32, now_ms: i64) -> bool;
  /// R43. `load` = (run 시작 기준 초, 그 초의 요청 수) 오름차순. `jennifer` = (run 시작 기준 초, 그 도메인 tps 합) — 성공한 자리마다.
  pub fn lag_seconds(load: &[(i64, i64)], jennifer: &[(i64, f64)]) -> Option<u32>;
  pub const LAG_MAX_SECONDS: u32 = 30; pub const LAG_MIN_POINTS: usize = 12; pub const LAG_MIN_CORRELATION: f64 = 0.5;
  ```

`collecting`: `jennifer_ended_ms`가 `Some`이면 `false`. 아니면 `!run_terminal`이면 `true`, 끝난 run이면 `run_ended_at`이 `Some`이고 `now_ms − run_ended_at < (2 × poll_seconds + 10) × 1000`일 때만 `true`(끝난 run인데 `ended_at`이 없으면 `false` — 화면이 끝없이 다시 받지 않게).

`lag_seconds` 알고리즘(R43, 구현이 따라야 하는 정의):
1. `h(s)` = `load`에서 초 `s−4 … s`의 요청 수 합 ÷ 5(없는 초는 0).
2. `jennifer` 점이 `LAG_MIN_POINTS` 미만이면 `None`. Jennifer 값의 분산이 0이면 `None`.
3. `L = 0..=30`마다 쌍 `(v_k, h(t_k − L))`의 피어슨 상관. 그 `L`에서 `h` 쪽 분산이 0이면 그 `L`은 후보에서 뺀다.
4. 후보가 없거나 가장 큰 상관이 `0.5` 미만이면 `None`. 아니면 상관이 가장 큰 `L`(같으면 작은 `L` — 엄격한 `>` 비교로 갱신).

- [ ] **Step 1: 실패하는 테스트:**
  - `elapsed_even_takes_lower_middle`: `[(0,1500),(0,1237),(0,1855),(0,1600)]` → `Elapsed{min:1237, median:1500, max:1855}`. 빈 입력 → `None`. 하나 `[(10,30)]` → 셋 다 20.
  - `collecting_cases`: `(Some(1), false, None, 5, 0)` → false · `(None, false, None, 5, 0)` → true · `(None, true, Some(1_000_000), 5, 1_019_999)` → true · `(None, true, Some(1_000_000), 5, 1_020_000)` → false · `(None, true, None, 5, 0)` → false.
  - `lag_recovers_known_shift`: 계단 부하 `load` = 초 0..=119, 요청 수 = `100 × (s / 40 + 1)`(정수 나눗셈). `jennifer` = `t = 10, 15, …, 115`(22점)에서 값 `h(t − 7)`(테스트 안에서 같은 정의로 계산) → `Some(7)`. (스크래치 계산: L = 7에서 상관 1.0, 다음은 L = 8의 0.9963.)
  - `lag_zero_when_aligned`: 같은 부하, 값 `h(t)` → `Some(0)`(L = 0에서 1.0, 다음은 L = 1의 0.9974 — 단 길이를 30초로 하면 L = 30도 정확히 1.0이 되어 동률이라 40초를 쓴다).  - `lag_none_cases`: 점 11개 → `None` · Jennifer 값이 모두 같음 → `None` · 부하가 모두 같은 값(모든 `L`에서 `h` 분산 0이 되도록 `t ≥ 40`만) → `None` · 상관이 낮음(Jennifer 값이 `[1,-1,1,-1,…]` 번갈아) → `None`.
- [ ] **Step 2:** 실행 → 컴파일 실패.
- [ ] **Step 3:** 구현(`f64`, 합은 한 번 훑기).
- [ ] **Step 4:** PASS + clippy.
- [ ] **Step 5: Commit** `feat(controller): Jennifer 수집 시각 정보·지연 추정 계산`

### Task 10: 원문에서 그 자리의 도메인 값만 계산하기 (Task 2의 pod별 시계열을 바꾼다 — Task 4보다 먼저)

**Files:**
- Modify: `crates/controller/src/jennifer/read.rs`(Task 2·3이 만든 파일 — Task 3의 `elapsed`·`collecting`·`lag_seconds`와 그 테스트는 건드리지 않는다)
- Modify: `crates/controller/src/store/jennifer.rs`(Task 1의 `samples_for_domain`을 한 행씩 주는 `samples_stream`으로 바꾼다)

**왜:** Task 2는 모든 pod의 여덟 값 시계열(`pod 수 × 8 × 자리 수`)을 만들었다. pod가 1,000개를 넘는 도메인에서 응답·메모리가 버티지 못한다(spec R29 정정, 사용자 결정 「안 A」). 한 행을 풀 때 그 자리의 도메인 값만 계산하고 pod별 값은 버린다.

**Interfaces:**
- 없앤다: `METRICS`(8칸), `MAX_PODS_PER_DOMAIN`, `PodValues`, `decode_body`, `PodMetricSeries`, `PodSeries`, `DomainSeries.pods`와 그 테스트(`decode_*`·`build_series_with_failure_and_pod_change`·`build_over_pod_cap_slot_fails`·`metric_api_names_match_serialized_keys`·`empty_result_array_is_ok_slot_without_pods`·`out_of_range_number_makes_whole_body_none`·`tps_sum_*` — 아래 새 테스트가 같은 규칙을 새 모양으로 다시 고정한다). 비공개 `PodAcc`와 테스트 도우미 `sample_series`·`many_pods_body`도 같이 없앤다(쓰는 곳이 없어지면 clippy `--all-targets -D warnings`가 실패한다 — 새 테스트가 쓰는 도우미만 남긴다). `store::jennifer::samples_for_domain`과 그 테스트(`samples_for_domain_orders_by_seq_and_keeps_failures`)는 `samples_stream`과 같은 단언의 새 테스트로 바꾼다. `client::gunzip_capped`와 그 테스트는 그대로.
- Produces(`store/jennifer.rs`):
  ```rust
  /// 한 도메인의 표본을 seq 오름차순으로 한 행씩 준다(행을 한꺼번에 읽지 않는다 — R37).
  pub fn samples_stream<'a>(db: &'a Db, run_id: &'a str, connection_id: i64, domain_id: i64)
      -> impl futures::Stream<Item = sqlx::Result<SampleRow>> + 'a;
  ```
  (`sqlx::query(..).fetch(db)`에 행 → `SampleRow` 변환을 `map`으로 붙인다. 칸은 `try_get`으로 읽어 읽기 실패가 스트림의 `Err`가 되게 한다 — Task 1의 `r.get`은 실패하면 패닉한다. `futures`는 이미 컨트롤러 의존이다 — `grep -n '^futures' crates/controller/Cargo.toml` → `futures.workspace = true`. 새 의존을 더하지 않는다.)
- Produces(`read.rs`) — 한 행씩 받는 조립기:
  ```rust
  pub struct DomainBuilder { /* t0_ms + 아래 DomainSeries의 벡터들 */ }
  impl DomainBuilder { pub fn new(t0_ms: i64) -> Self; pub fn push(&mut self, row: SampleRow); pub fn finish(self) -> DomainSeries; }
  ```
  `build_domain(rows, t0_ms)`은 `DomainBuilder`에 차례로 `push`하고 `finish`하는 얇은 함수로 남긴다(테스트와 작은 입력용).
- Produces:
  ```rust
  /// 한 자리의 pod 평균·최소·최대.
  #[derive(Debug, Clone, Copy, PartialEq)] pub struct Stat { pub mean: f64, pub lo: f64, pub hi: f64 }
  /// 한 응답(한 자리)의 도메인 값. `pods` = 이름이 문자열인 항목 수(같은 이름은 한 번).
  #[derive(Debug, Clone, PartialEq)]
  pub struct SlotValues { pub pods: usize, pub tps: Option<f64>, pub concurrent_user: Option<f64>,
      pub proc_cpu: Option<Stat>, pub heap_used: Option<Stat>, pub proc_memory: Option<Stat>, pub response_time: Option<Stat> }
  /// gzip 풀기(8 MiB 상한)·JSON 읽기·`result` 배열 찾기 중 하나라도 실패하면 None(R36).
  pub fn decode_slot(gz: &[u8]) -> Option<SlotValues>;
  #[derive(Debug, Serialize, PartialEq)] pub struct SumSeries { pub sum: Vec<Option<f64>> }
  #[derive(Debug, Serialize, PartialEq)] pub struct BandSeries { pub mean: Vec<Option<f64>>, pub lo: Vec<Option<f64>>, pub hi: Vec<Option<f64>> }
  /// 직렬화한 칸 이름·순서 = tps, concurrent_user, proc_cpu, heap_used, proc_memory, response_time.
  #[derive(Debug, Serialize, PartialEq)]
  pub struct DomainMetrics { pub tps: SumSeries, pub concurrent_user: SumSeries, pub proc_cpu: BandSeries, pub heap_used: BandSeries, pub proc_memory: BandSeries, pub response_time: BandSeries }
  #[derive(Debug, PartialEq)]
  pub struct DomainSeries { pub t_ms: Vec<i64>, pub ok: Vec<bool>, pub sent_recv_ok: Vec<(i64, i64)>, pub pod_count: usize, pub metrics: DomainMetrics }
  /// 한 도메인의 표본(seq 순)을 시계열로. 행마다 `decode_slot` → 그 자리 값만 옮긴다. 모든 배열 길이 = 행 수.
  pub fn build_domain(rows: Vec<SampleRow>, t0_ms: i64) -> DomainSeries;
  /// `metrics.tps.sum`이 None이 아닌 자리마다 (자리 번호, 값).
  pub fn tps_sum(d: &DomainSeries) -> Vec<(usize, f64)>;
  ```

규칙(테스트가 고정, spec R34·R38–R40):
- 값은 JSON 숫자이고 유한할 때만 쓴다(문자열·`null`·없는 칸 → 그 pod의 그 값은 없는 것). `instanceName`이 문자열이 아닌 항목은 버린다. 같은 이름이 둘이면 첫 번째만(이름 비교는 그 응답 안에서만 — 해시 집합. 이름을 자리를 넘겨 쥐지 않는다. 필요한 칸만 읽는 타입으로 읽을 때 이름을 `&str`로 빌리면 JSON 이스케이프가 든 이름에서 본문 전체가 실패한다 — `Cow<str>`로 받거나 `serde_json::Value`를 쓴다).
- `tps`·`concurrent_user` = 값이 있는 pod의 합, 없으면 `None`. `proc_cpu`(`procCPU`)·`heap_used`(`heapUsed`)·`proc_memory`(`procMemory`) = 값이 있는 pod의 단순 평균·최소·최대, 없으면 `None`.
- `response_time` = `tps > 0`이고 `responseTime`이 있는 pod만: `mean = Σ tps×rt ÷ Σ tps`, `lo`·`hi` = 그 pod들의 최소·최대. 그런 pod가 없으면 `None`.
- `build_domain`: `ok[i]` = 행의 `ok`가 참이고 `decode_slot`이 `Some`. 실패 자리에서 `metrics`의 모든 배열 값은 `None`, `sent_recv_ok`에 넣지 않는다. `pod_count` = 성공한 자리의 `pods` 최댓값(없으면 0). pod 수 상한 없음.
- 한 행의 풀어 놓은 본문과 pod 값은 그 행을 처리한 뒤 남기지 않는다(자리당 남는 것은 `Option<f64>` 14개).

- [ ] **Step 1: 실패하는 테스트**(`read.rs` `mod tests` — 옛 pod 테스트를 지우기 전에 새 테스트를 먼저 더한다. 본문은 `client::gzip`):
  - `slot_values_exact`: pod 셋 — A `{tps 3, responseTime 100, procCPU 0.25, heapUsed 1100, procMemory 2200, concurrentUser 1}`, B `{tps 1, responseTime 200, procCPU 0.5, heapUsed 1130, procMemory 2300, concurrentUser 2}`, C `{tps 0, responseTime 999, procCPU 0.75, heapUsed 1115, procMemory 2250, concurrentUser 0.5}` → `pods` 3, `tps` `Some(4.0)`, `concurrent_user` `Some(3.5)`, `proc_cpu` `Stat{mean 0.5, lo 0.25, hi 0.75}`, `heap_used` `Stat{1115.0, 1100.0, 1130.0}`, `proc_memory` `Stat{2250.0, 2200.0, 2300.0}`, `response_time` `Stat{mean 125.0, lo 100.0, hi 200.0}`(C는 `tps` 0이라 빠진다).
  - `slot_response_time_none_when_no_pod_has_tps`: 모든 pod `tps` 0 → `response_time` `None`, `tps` `Some(0.0)`. `tps`가 없고 `responseTime` 999인 pod와 `tps` 2·`responseTime` 50인 pod → `Stat{50.0, 50.0, 50.0}`(`tps`가 없는 pod의 999는 빠진다).
  - `slot_bad_inputs_are_none`: gzip이 아닌 바이트 · gzip한 `not json` · `{"result":5}` · `[1]` · `[[]]` → 모두 `None`(맨 위가 배열인 본문을 받아들이지 않는다).
  - `slot_name_with_json_escape`: `"instanceName":"a\"b"`(tps 1)와 `"instanceName":"aA"`(tps 2) → `pods` 2, `tps` `Some(3.0)`.
  - `slot_over_cap_is_none`: 풀면 `MAX_BODY_BYTES + 1`바이트인 **올바른 JSON**(`{"result":[],"pad":"aaa…"}` — 빈 `pad`일 때 22바이트라 `pad`가 `a` 8,388,587개) → `None`. 풀면 정확히 `MAX_BODY_BYTES`(8,388,608)바이트인 같은 모양(`a` 8,388,586개) → `Some`(`pods` 0). 테스트는 만든 본문의 길이도 단언한다.
  - `samples_stream_orders_by_seq_and_keeps_failures`(`store/jennifer.rs` — 옛 `samples_for_domain` 테스트와 같은 픽스처·단언, 스트림을 끝까지 모아서).
  - (`DomainBuilder`는 따로 테스트하지 않는다 — `build_domain`이 `push`·`finish`를 부르는 얇은 함수라 위 `build_*` 테스트가 조립기를 지나간다.)
  - `slot_non_numeric_and_missing_are_skipped`: pod A `{"tps":"NaN","procCPU":null}`(`heapUsed` 없음), pod B `{tps 2, procCPU 0.5, heapUsed 1000}` → `pods` 2, `tps` `Some(2.0)`, `proc_cpu` `Stat{0.5,0.5,0.5}`, `heap_used` `Stat{1000.0,1000.0,1000.0}`.
  - `slot_duplicate_name_counts_once`: 같은 `instanceName` 둘(tps 1.0, 2.0) → `pods` 1, `tps` `Some(1.0)`.
  - `slot_drops_items_without_string_name`: `instanceName`이 숫자인 항목(tps 9)과 정상 항목(tps 1) → `pods` 1, `tps` `Some(1.0)`.
  - `slot_empty_result_is_some_with_no_values`: `{"result":[]}` → `Some`, `pods` 0, 여섯 값 모두 `None`.
  - `slot_out_of_range_number_fails_whole_body`: `"tps":1e400` → `decode_slot`이 `None`(R36 — JSON 읽기 실패. 쓰는 여섯 칸 가운데 하나가 범위를 넘으면 어떤 읽기 방식에서도 serde_json이 거부한다).
  - `slot_thousand_pods_no_cap`: 이름이 서로 다른 pod 1,000개(각 tps 1) → `pods` 1000, `tps` `Some(1000.0)`.
  - `build_series_with_failures`: `t0_ms` 1000, 자리 0(recv 3100, pod 둘 tps 1·2), 자리 1(실패 행, recv 8103), 자리 2(recv 13101, pod 셋 tps 1·1·2), 자리 3(ok 행인데 본문 `b"junk"`, recv 18000) → `t_ms` `[2100,7103,12101,17000]`, `ok` `[true,false,true,false]`, `metrics.tps.sum` `[Some(3.0),None,Some(4.0),None]`, 다른 다섯 지표의 모든 배열 길이 4이고 자리 1·3이 `None`, `pod_count` 3, `sent_recv_ok` 길이 2(값도 단언).
  - `build_negative_t_ms_is_kept`(그대로): `t0_ms` 5000, recv 4000 → `t_ms` `[-1000]`.
  - `build_empty_rows`: 빈 입력 → 모든 배열 빈 것, `pod_count` 0.
  - `tps_sum_skips_null_slots`: 위 시계열 → `[(0, 3.0), (2, 4.0)]`.
  - `metrics_serialize_names_in_order`: `DomainMetrics`를 `serde_json::to_string` → 글자가 정확히 `{"tps":{"sum":[]},"concurrent_user":{"sum":[]},"proc_cpu":{"mean":[],"lo":[],"hi":[]},"heap_used":{"mean":[],"lo":[],"hi":[]},"proc_memory":{"mean":[],"lo":[],"hi":[]},"response_time":{"mean":[],"lo":[],"hi":[]}}`.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller jennifer::read samples_stream` → 컴파일 실패(새 타입·함수 없음). Step 4도 같은 필터(`store::jennifer`의 스트림 테스트가 같이 돈다).
- [ ] **Step 3:** 구현 + 옛 pod 타입·함수·테스트 삭제. 한 행의 JSON은 필요한 칸만 읽는다 — `serde_json::Value` 나무 전체를 만들어도 되지만, pod 1,000개 × 720행을 읽는 경로라 필요한 일곱 칸(`instanceName` + 여섯 값)만 읽는 쪽이 낫다(어느 쪽이든 위 규칙 테스트가 동작을 고정한다. 고른 방식을 보고서에 적는다).
- [ ] **Step 4:** PASS(Task 3의 테스트 포함 — `jennifer::read` 전체) + `cargo clippy -p handicap-controller --all-targets -- -D warnings`. `grep -rn 'MAX_PODS_PER_DOMAIN\|PodSeries\|PodMetricSeries\|PodValues\|PodAcc\|decode_body\|first_index\|samples_for_domain' crates/controller/` → 0건(바꾸기 전에는 같은 명령이 1건 이상 — 먼저 돌려 수를 보고서에 적는다).
- [ ] **Step 5: 되돌려 확인** — ① 이름 중복 검사를 빼면 `slot_duplicate_name_counts_once`가 RED ② `response_time`에서 `tps > 0` 조건을 빼면 `slot_values_exact`가 RED(C의 999가 `hi`가 된다) ③ 실패 자리를 건너뛰게(배열에 넣지 않게) 바꾸면 `build_series_with_failures`가 RED → 모두 원복.
- [ ] **Step 6: Commit** `refactor(controller): Jennifer 원문 읽기 — pod별 시계열 대신 자리마다 도메인 값만 계산`

### Task 4: `GET /api/runs/{id}/jennifer`

**Files:**
- Modify: `crates/controller/src/api/jennifer.rs`(처리기 `run_metrics`), `crates/controller/src/app.rs`(`.route("/runs/{id}/jennifer", get(jennifer_api::run_metrics))` — `/runs/{id}/label` 줄 아래)
- Modify: `crates/controller/tests/jennifer_read_test.rs`(Task 2 Step 0이 만든 파일), `crates/controller/src/jennifer/collector.rs`(`Snapshot`을 읽는 쪽과 맞대는 테스트)

**Interfaces:**
- Produces(`read.rs`): `#[derive(Debug, PartialEq, Deserialize)] pub struct StoredSnapshot { pub connection_id: i64, pub connection_name: String, pub poll_seconds: u32, pub node_cores: Option<u32>, pub mode: TargetMode, pub baselines: Baselines, pub workers_local: bool }`(모르는 칸 `domain_ids`는 무시) — 처리기가 `snapshot_json`을 이 타입으로 읽는다.
- Consumes: Task 1·3·10의 함수(`build_domain`은 Task 10의 모양 — `DomainSeries { t_ms, ok, sent_recv_ok, pod_count, metrics }`), `store::runs::get`(`RunRow.started_at`·`ended_at`·`status`·`profile.stair`), `store::open_loop::worker_starts`, `store::jennifer::get_run`.
- Produces: 응답 JSON — spec R29의 모양 그대로. 칸은 늘 직렬화한다.

조립 규칙:
- `run_jennifer` 행이 없거나 run이 없으면 404.
- `snapshot_json`이 NULL(R17) → 정확히 `{"collecting":false,"note":"…","snapshot":null,"timing":null,"t0_ms":null,"end_ms":null,"load":null,"stair_bounds_ms":[],"clock_note":false,"domains":[]}`(R31).
- `snapshot` = `snapshot_json`에서 `connection_id`·`connection_name`·`poll_seconds`·`node_cores`·`mode`·`workers_local`·`baselines`만(`domain_ids`는 내지 않는다). `snapshot_json`을 못 읽으면 500.
- `started_at`이 NULL(R32) → `t0_ms`·`end_ms`·`load` = `null`, `domains`·`stair_bounds_ms` = `[]`, `timing` = `{polls:0,failed:0,skipped:<행 값>,elapsed_ms:null}`.
- 그 밖: `t0_ms` = `started_at`. `end_ms` = `ended_at − started_at`, `ended_at`이 NULL이면(아직 도는 run을 API로 직접 부른 경우 — 화면은 끝난 run만 부른다) `max(0, 가장 늦은 recv_ms − started_at)`(표본이 없으면 0). spec R32에 적는다.
- `domains_json`을 못 읽으면 500이 아니라 모든 `name`을 `null`로 낸다(이름은 꾸밈이다).
- `load` = `requests_by_second` → `t_ms[i] = ts_second × 1000 − t0_ms`, `rps[i] = 요청 수`.
- `stair_bounds_ms`: `profile.stair`가 있고 `worker_starts`가 비지 않으면 `i = 0..targets.len()`마다 `min(started_at_ms) − t0_ms + i × (ramp_seconds + hold_seconds) × 1000`(`stair.rs` `measure_window`와 같은 단 길이). 아니면 `[]`.
- `domains`: `sample_domains` 순서대로 도메인 하나씩 — `samples_stream`(Task 10)이 주는 행을 **용량 8짜리 `tokio::sync::mpsc` 채널**로 **`tokio::task::spawn_blocking`** 안의 `DomainBuilder`에 넘긴다(받는 쪽은 `blocking_recv`로 한 행씩 `push`, 채널이 닫히면 `finish`). 행을 한꺼번에 읽지 않고(R37), 풀기·읽기가 비동기 실행기를 막지 않는다. 배선 순서(어기면 교착·패닉):
  - 스트림을 다 읽었거나 멈췄으면 **`drop(tx)`를 먼저** 하고 그 뒤에 `spawn_blocking` 핸들을 `await`한다(핸들을 먼저 기다리면 받는 쪽이 `blocking_recv`에서 영영 기다린다).
  - `tx.send(row).await`가 `Err`면(받는 쪽이 끝났다) 읽기를 멈추고 핸들을 `await`한다. 핸들의 `JoinError`는 `unwrap`하지 않고 500으로 낸다.
  - 스트림이 `Err`를 내면 `drop(tx)` 뒤 500(받는 쪽은 채널이 닫혀 스스로 끝난다 — 버리는 일은 8행 이하).
  - 동시에 살아 있는 행은 최악 60개: 채널 8 + 보내려고 쥔 1 + 처리 중 1 + sqlx-sqlite 드라이버 버퍼 50(`row_channel_size` 기본값). 행 하나의 크기는 pod 수에 비례하지만 행이 쌓이지는 않는다.
- 도메인 객체: `name` = `domains_json`에서 그 `domain_id`의 이름(없으면 `null`). 도메인 객체의 칸 = `connection_id`·`domain_id`·`name`·`t_ms`·`ok`·`lag_seconds`·`pod_count`·`metrics`(spec R29 — `pods` 배열은 없다). `lag_seconds` = `lag_seconds(load를 초로 — (ts_second×1000 − t0_ms).div_euclid(1000), tps_sum의 자리 → t_ms.div_euclid(1000))`.
- `timing` = 모든 도메인을 합쳐 `polls` = 자리 수 합, `failed` = `ok`가 거짓인 자리 수(DB의 `ok = 0` 행 + 원문을 못 읽은 행 — R36이 그 자리를 실패로 낸다. 못 읽은 행의 걸린 시간은 `elapsed_ms`에 넣지 않는다), `skipped` = `run_jennifer.skipped`, `elapsed_ms` = 모든 도메인의 `sent_recv_ok`를 합친 `elapsed`.
- `clock_note` = `!snapshot.workers_local`. `collecting` = Task 3 `collecting`(run 끝난 상태 = `completed`·`failed`·`aborted`).

- [ ] **Step 1: 실패하는 통합 테스트**(`jennifer_read_test.rs` — run 행은 `store::runs`의 삽입 함수 + `set_status`, 표본은 `store::jennifer::insert_run`·`insert_sample`·`set_domains`·`finish_run`, 본문은 `client::gzip`):
  - `no_record_is_404`: run은 있으나 `run_jennifer` 없음 → 404(없는 run id는 Task 2 Step 0의 `unknown_run_is_404`).
  - `collector_snapshot_reads_back`(`collector.rs` `mod tests`): 수집기의 `Snapshot`을 `serde_json::to_string` → `read::StoredSnapshot`으로 읽어 일곱 칸이 같다(쓰는 쪽·읽는 쪽 칸 이름이 어긋나면 RED).
  - `corrupt_domains_json_gives_null_names`: `set_domains(.., "not json")` → 200, `name` null.
  - `uncollected_run_exact_shape`: `insert_run(.., None, t, Some(t), Some(NOTE_NO_CONNECTION))` → 본문이 위 R31 JSON과 `serde_json::Value`로 같다(칸 10개 모두 있음).
  - `never_started_run`: 스냅샷은 있고 `started_at` NULL → `t0_ms`·`end_ms`·`load` null, `timing` == `{"polls":0,"failed":0,"skipped":0,"elapsed_ms":null}`, `domains` == `[]`.
  - `normal_run_series`: `started_at` 1_000_000, `ended_at` 1_020_000, 도메인 10000(이름 「로그인」)에 자리 0(sent 1_001_000, recv 1_002_100, pod `auth-api-a` tps 0.2)·자리 1(실패, sent 1_006_000, recv 1_007_103)·자리 2(sent 1_011_000, recv 1_012_500, 같은 pod tps 0.4), `run_metrics` ts 1000(count 120)·1001(count 131) → `t0_ms` 1_000_000, `end_ms` 20_000, `load` == `{"t_ms":[0,1000],"rps":[120,131]}`, 도메인 `t_ms` `[2100,7103,12500]`·`ok` `[true,false,true]`·`name` 「로그인」·`lag_seconds` null(점 12개 미만), `pod_count` 1, `metrics.tps.sum` `[0.2,null,0.4]`, `metrics.proc_cpu` == `{"mean":[null,null,null],"lo":[null,null,null],"hi":[null,null,null]}`(픽스처 pod에 `procCPU`가 없다), 도메인 객체에 `pods` 키가 없다, `timing` == `{"polls":3,"failed":1,"skipped":0,"elapsed_ms":{"min":1100,"median":1100,"max":1500}}`, `clock_note` == `!workers_local`, `collecting` false(`finish_run` 호출). 응답 글자(`send_raw`)에 `token`·`base_url`·`http://`·`auth-api-a`(pod 이름)가 없다.
  - `many_rows_stream_through`: 한 도메인에 표본 40행(채널 용량 8의 다섯 배 — 각 행 pod 하나 tps = 자리 번호) → `t_ms` 길이 40, `metrics.tps.sum[i]` == i(순서가 섞이거나 빠지지 않는다).
  - `unreadable_row_is_500`: 표본 한 행의 `sent_ms`에 글자 값을 넣는다(`sqlx::query("UPDATE run_jennifer_samples SET sent_ms = 'x' WHERE …")` — 표가 STRICT가 아니라 들어간다) → 500. 요청을 `tokio::time::timeout(Duration::from_secs(10), …)`으로 감싸 제때 돌아옴을 단언한다(처리기가 교착하면 테스트가 영영 멈추는 대신 실패한다 — 이 repo에는 nextest 시간 제한 설정이 없다). `many_rows_stream_through`도 같은 제한으로 감싼다.
  - `corrupt_row_is_failed_slot`: ok 행의 `body_gz`가 `b"junk"` → 그 자리 `ok` false, `timing.failed` 1, 나머지 자리 정상(R36).
  - `domain_without_name_is_null`: `set_domains` 안 함 → `name` null.
  - `stair_bounds`: `started_at` 1_000_000, `profile.stair` = targets `[100,200,300]`·hold 60·ramp 5·discard 10, `run_worker_starts`에 started_at_ms 1_000_500·1_000_800(`store::open_loop::insert_worker_start`) → `stair_bounds_ms` == `[500, 65_500, 130_500]`. 계단이 아닌 run → `[]`. 계단인데 `run_worker_starts` 행이 없음 → `[]`.
  - `collecting_true_while_run_running`: `ended_ms` NULL + run `running` → `collecting` true.
- [ ] **Step 2:** `cargo nextest run -p handicap-controller --test jennifer_read_test` → 404(경로 없음)로 실패.
- [ ] **Step 3:** 처리기·응답 구조체(`#[derive(Serialize)]`, `Option` 칸에 `skip_serializing_if` 없음)·경로 구현.
- [ ] **Step 4:** PASS. `cargo build --workspace` + clippy + `cargo nextest run -p handicap-controller`(전체).
- [ ] **Step 5: 되돌려 확인** — `stair_bounds`의 `min`을 `max`로 바꿔 RED(`[800, …]`) 확인 → 원복. `corrupt_row_is_failed_slot`의 `decode_slot` 실패 처리를 「자리를 건너뜀」으로 바꿔 RED 확인 → 원복. 핸들을 `await`하는 동안 `tx`가 살아 있게 바꾼다(`drop(tx)`를 `await` 뒤로 옮기거나 `await` 직전에 `let _hold = tx.clone();`) → **이 테스트 하나만** 돌려 10초 제한으로 RED인지 확인: `cargo nextest run -p handicap-controller --test jennifer_read_test many_rows_stream_through` → 원복. (이 변이에서는 도메인을 읽는 다른 테스트가 모두 멈춘다 — 파일 전체를 돌리지 않는다.)
- [ ] **Step 6: Commit** `feat(controller): GET /api/runs/{id}/jennifer — 수집한 Jennifer 지표 읽기`

### Task 5: UI — 응답 스키마·불러오기

**Files:**
- Modify: `ui/src/api/jennifer.ts`, `ui/src/api/hooks.ts`
- Test: `ui/src/api/__tests__/jennifer.test.ts`(기존 파일에 더한다), `ui/src/api/__tests__/useRunJennifer.test.tsx`(`renderHook` + `QueryClientProvider` — `useTestRun.test.tsx`의 방식)

**Interfaces:**
- Produces:
  ```ts
  export const RunJenniferSchema: z.ZodType<RunJennifer>;   // 모든 객체 .strict()
  export type RunJennifer = { collecting: boolean; note: string | null;
    snapshot: { connection_id: number; connection_name: string; poll_seconds: number; node_cores: number | null; mode: "all" | "selected"; workers_local: boolean; baselines: Baselines } | null;
    timing: { polls: number; failed: number; skipped: number; elapsed_ms: { min: number; median: number; max: number } | null } | null;
    t0_ms: number | null; end_ms: number | null; load: { t_ms: number[]; rps: number[] } | null;
    stair_bounds_ms: number[]; clock_note: boolean; domains: JenniferDomainSeries[] };
  export type Series = (number | null)[];
  export type SumSeries = { sum: Series };
  export type BandSeries = { mean: Series; lo: Series; hi: Series };
  export type JenniferDomainMetrics = { tps: SumSeries; concurrent_user: SumSeries; proc_cpu: BandSeries; heap_used: BandSeries; proc_memory: BandSeries; response_time: BandSeries };
  export type JenniferDomainSeries = { connection_id: number; domain_id: number; name: string | null; t_ms: number[]; ok: boolean[]; lag_seconds: number | null; pod_count: number; metrics: JenniferDomainMetrics };
  /** 404 → null(그 run에는 수집 기록이 없다). 그 밖의 실패는 throw. */
  export async function getRunJennifer(runId: string): Promise<RunJennifer | null>;
  // hooks.ts — queryKey ["run-jennifer", runId](["runs", id] 접두사 밖 — 라벨 수정의 invalidate가 큰 응답을 다시 받지 않게);
  // data.collecting이 참인 동안 refetchInterval 5000·staleTime 0, 아니면 refetchInterval false·staleTime Infinity(R30)
  export function useRunJennifer(runId: string): UseQueryResult<RunJennifer | null>;
  ```

- [ ] **Step 1: 실패하는 테스트**(테스트 파일 먼저 — tdd-guard):
  - `parses server shape with nulls`: Task 4 `normal_run_series`의 응답을 그대로 적은 리터럴(`name` 있음, `lag_seconds: null`, `pod_count: 1`, `metrics.tps.sum: [0.2, null, 0.4]`, 띠 지표는 `[null, null, null]` 셋, `node_cores: null`) → 파싱 성공. 리터럴은 Task 4 테스트가 실제로 받은 응답에서 옮긴다(`cargo nextest run -p handicap-controller --test jennifer_read_test normal_run_series --no-capture`에 응답을 찍거나 테스트의 단언 값에서 — 손으로 지어내지 않는다).
  - `rejects pods key`: 도메인 객체에 `pods: []`를 더하면 throw(`.strict()` — 옛 모양을 받지 않는다).
  - `parses uncollected run`: R31의 정확한 JSON 리터럴 → 성공, `snapshot === null`.
  - `rejects absent nullable key`: 위 리터럴에서 `note` 키를 지우면 throw(서버는 늘 직렬화 — absent를 받지 않는다).
  - `404 is null`: `fetch` 목이 404 → `null`. 500 → throw.
  - `refetches only while collecting`(`useRunJennifer.test.tsx`): `useRunJennifer`를 `renderHook`으로 — 첫 응답 `collecting: true`, 둘째 `collecting: false`, fake timers로 5,000 ms 뒤 두 번째 호출, 그 뒤 10,000 ms 동안 세 번째 호출 없음.
- [ ] **Step 2:** `pnpm test jennifer.test useRunJennifer` → FAIL.
- [ ] **Step 3:** 구현. 선택 칸은 `.nullable()`.
- [ ] **Step 4:** `pnpm test jennifer.test useRunJennifer` PASS, `pnpm lint && pnpm build`.
- [ ] **Step 5: Commit** `feat(ui): run의 Jennifer 지표 응답 스키마·불러오기`

### Task 6: UI — 도메인 값 계산·곡선·기억 (순수 함수)

**Files:**
- Create: `ui/src/jennifer/report/domainCalc.ts`, `ui/src/jennifer/report/curve.ts`, `ui/src/jennifer/report/viewPrefs.ts`, `ui/src/jennifer/report/format.ts`
- Test: `ui/src/jennifer/report/__tests__/{domainCalc,curve,viewPrefs,format}.test.ts`

**Interfaces:**
- Consumes: Task 5의 타입.
- Produces:
  ```ts
  // domainCalc.ts
  // 합계·평균·최소·최대·가중 평균은 컨트롤러가 계산해 보낸다(Task 10, spec R38–R40) — 화면은 다시 계산하지 않는다.
  export type { Series } from "../../api/jennifer";
  export type Band = BandSeries;                                                            // Task 5의 { mean, lo, hi }
  export function cpuScale(nodeCores: number | null): { factor: number; milli: boolean };  // R41 — 있으면 {factor: cores × 10, milli: true}, 없으면 {factor: 1, milli: false}
  export function scale(s: Series, factor: number): Series;
  export function seriesMax(s: Series): number | null;
  export function nearestIndex(tMs: number[], t: number): number;                           // 가장 가까운 자리(같으면 앞). 빈 배열 → -1
  export function stageAt(boundsMs: number[], t: number): number | null;                    // 1부터. 첫 경계 앞·빈 배열 → null
  export type MetricId = "tps" | "cpu" | "heap" | "mem" | "rt" | "users";
  export const METRIC_IDS: MetricId[];                                                      // 이 순서로 그린다
  export type DomainView = { metrics: Record<MetricId, { kind: "sum"; line: Series } | { kind: "band"; band: Band }>; peakTps: number | null; peakCpu: number | null; peakHeap: number | null };
  export function buildDomainView(d: JenniferDomainSeries, nodeCores: number | null): DomainView;
  // tps→metrics.tps.sum, cpu→metrics.proc_cpu 띠(mean·lo·hi 각각 ×factor), heap→metrics.heap_used, mem→metrics.proc_memory, rt→metrics.response_time, users→metrics.concurrent_user.sum
  // peakTps = tps 합의 최대, peakCpu = cpu 띠 hi의 최대(환산 뒤), peakHeap = heap 띠 hi의 최대

  // curve.ts — 점은 [x, y] (픽셀), null은 끊김
  export type Pt = [number, number];
  export function linePath(points: (Pt | null)[]): string;                 // 끊긴 구간마다 "M…C…"; 점 하나짜리 구간은 "M x y h0.01"
  export function bandPath(hi: (Pt | null)[], lo: (Pt | null)[]): string;  // 구간마다 hi 곡선 → lo 끝점으로 L → lo 곡선 역방향 → Z. 점 하나짜리 구간은 그리지 않는다

  // viewPrefs.ts — 키 "handicap:report:jennifer-view:v1"
  export type HoverMode = "one" | "box" | "line";
  export type ViewPrefs = { open: boolean; metrics: Record<MetricId, boolean>; hover: HoverMode };
  export const DEFAULT_PREFS: ViewPrefs;   // open false, metrics {tps,cpu,heap,mem: true, rt,users: false}, hover "one"
  export function loadPrefs(): ViewPrefs;  // 없는 값·깨진 JSON·틀린 타입 → 그 칸만 기본값, throw 없음
  export function savePrefs(p: ViewPrefs): void;  // 저장 실패는 삼킨다

  // format.ts
  export function fmtClock(ms: number): { m: number; s: number };          // floor(ms/1000) → 분·초
  export function niceTop(max: number): number;                            // 목업 nice(m × 1.05): 1·2·2.5·5·10 × 10^k. max ≤ 0 → 1
  export function digitsFor(top: number): number;                          // top < 10 → 2, < 100 → 1, 그 밖 0
  export function fmtValue(v: number | null, digits: number): string;      // null → "–", ko-KR 쉼표
  export function tickLabels(endMs: number): { ms: number; unit: "m" | "s"; n: string }[];
  // 눈금 6개(0, endMs/5, …, endMs). endMs < 300,000이면 초(반올림한 정수), 아니면 분(소수 한 자리로 반올림, 정수면 소수 없이 — "2", "2.4")
  /** 포인터 x(화면 픽셀) → 시각(ms). 그래프 폭을 모르면(rectWidth ≤ 0) null. 결과는 [0, endMs]로 자른다. */
  export function pxToMs(clientX: number, rectLeft: number, rectWidth: number, viewW: number, ml: number, mr: number, endMs: number): number | null;
  ```

`curve.ts`의 곡선 = 목업 `segs()`와 같은 식: 기울기 `d_k`, 접선 `m_0 = d_0`, `m_k = d_{k−1}·d_k ≤ 0 ? 0 : (d_{k−1} + d_k)/2`, `m_n = d_{n−1}`, `d_k = 0`이면 양 끝 접선 0, `a² + b² > 9`이면 `3/√(a²+b²)`로 줄임, 제어점 = `(x_k + h/3, y_k + m_k·h/3)`·`(x_{k+1} − h/3, y_{k+1} − m_{k+1}·h/3)`. 좌표는 소수 한 자리(`toFixed(1)`).

- [ ] **Step 1: 실패하는 테스트**(정확한 값):
  - `cpuScale(8)` → `{factor: 80, milli: true}`; `scale([0.127, null], 80)` → `[10.16, null]`(toBeCloseTo). `cpuScale(null)` → `{factor: 1, milli: false}`.
  - `nearestIndex([2100, 7103, 12101], 9000)` → 1; `(…, 4601.5)` → 0(같은 거리면 앞); `([], 5)` → −1.
  - `stageAt([500, 65500, 130500], 499)` → null; `500` → 1; `65500` → 2; `999999` → 3; `([], 0)` → null.
  - `buildDomainView`: 자리 둘 픽스처 — `metrics.tps.sum` `[3, 5]`, `concurrent_user.sum` `[1, null]`, `proc_cpu` `{mean [0.25, 0.5], lo [0.125, 0.25], hi [0.5, 0.75]}`, `heap_used` `{mean [1000, 1100], lo [900, 1000], hi [1100, 1200]}`, `proc_memory`·`response_time`은 모두 `[null, null]`. `nodeCores` 8 → `metrics.tps` == `{kind: "sum", line: [3, 5]}`, `metrics.cpu` == `{kind: "band", band: {mean [20, 40], lo [10, 20], hi [40, 60]}}`, `metrics.rt.kind === "band"`이고 값이 모두 null, `peakTps` 5, `peakCpu` 60, `peakHeap` 1200. `nodeCores` null → `metrics.cpu.band.hi` `[0.5, 0.75]`, `peakCpu` 0.75. 둘째 픽스처 — 여섯 지표의 값이 모두 `[null, null]` → `peakTps`·`peakCpu`·`peakHeap` 모두 `null`.
  - `linePath`: `[[0,0],[10,10],[20,0]]` → `"M0.0 0.0C3.3 3.3 6.7 10.0 10.0 10.0C13.3 10.0 16.7 3.3 20.0 0.0"`(봉우리에서 접선 0 — 값을 넘지 않는다). `[[0,0],null,[20,5]]` → `"M0.0 0.0h0.01M20.0 5.0h0.01"`. 직선 세 점 `[[0,0],[10,10],[20,20]]` → `"M0.0 0.0C3.3 3.3 6.7 6.7 10.0 10.0C13.3 13.3 16.7 16.7 20.0 20.0"`. 빈 배열 → `""`. 어떤 입력에도 `NaN`이 없다.
  - **값을 넘지 않음(성질)**: 비대칭 봉우리 `[[0,0],[10,100],[20,90]]`의 path에 든 모든 y가 `[0,100]` 안(「부호가 바뀌면 접선 0」을 지우면 둘째 구간 첫 제어점 y가 109.76이 된다 — 대칭 봉우리나 평평한 꼭대기는 그 규칙이 없어도 통과해 가드가 못 된다).
  - `tickLabels(600_000)` → 분 `["0","2","4","6","8","10"]`; `tickLabels(720_000)` → `["0","2.4","4.8","7.2","9.6","12"]`; `tickLabels(90_000)` → 초 `["0","18","36","54","72","90"]`.
  - `pxToMs(196, 0, 360, 360, 40, 8, 10_000)` → `5000`; `pxToMs(0, 0, 360, 360, 40, 8, 10_000)` → `0`(왼쪽 밖은 0으로); `pxToMs(999, 0, 360, 360, 40, 8, 10_000)` → `10_000`; 화면 폭이 두 배(`rectWidth` 720, `clientX` 392) → `5000`; `rectWidth` 0 → `null`.
  - `bandPath`: hi `[[0,0],[10,0]]`, lo `[[0,10],[10,10]]` → `"M0.0 0.0C3.3 0.0 6.7 0.0 10.0 0.0L10.0 10.0C6.7 10.0 3.3 10.0 0.0 10.0Z"`. 점 하나짜리 구간 → `""`.
  - `viewPrefs`: 저장 없음 → `DEFAULT_PREFS`; `savePrefs` 뒤 `loadPrefs` 같음; `"{broken"` → 기본값; `{"open":"yes","hover":"zzz","metrics":{"tps":false}}` → `open` false, `hover` "one", `metrics.tps` false·나머지 기본값. 파일 `beforeEach`에서 `localStorage.clear()`.
  - `format`: `niceTop(616)` → 1000, `niceTop(99)` → 200, `niceTop(0)` → 1, `niceTop(1140)` → 2000; `digitsFor(1)` → 2, `(50)` → 1, `(1000)` → 0; `fmtValue(null, 0)` → `"–"`, `(3034.4, 0)` → `"3,034"`, `(0.127, 2)` → `"0.13"`; `fmtClock(215_900)` → `{m: 3, s: 35}`.
- [ ] **Step 2:** `pnpm test jennifer/report` → FAIL.
- [ ] **Step 3:** 구현.
- [ ] **Step 4:** PASS, `pnpm lint && pnpm build`.
- [ ] **Step 5: 되돌려 확인** — `curve.ts`의 「부호가 바뀌면 접선 0」(`d_{k−1}·d_k ≤ 0 ? 0 : …`)을 평균으로 바꿔 「값을 넘지 않음」 테스트가 RED(109.76 > 100)인지 확인 → 원복.
- [ ] **Step 6: Commit** `feat(ui): Jennifer 도메인 값 계산·단조 곡선·보기 설정 기억`

### Task 7: UI — SVG 그래프 컴포넌트

**Files:**
- Create: `ui/src/components/jennifer/report/JenniferChart.tsx`, `ui/src/components/jennifer/report/tokens.ts`
- Test: `ui/src/components/jennifer/report/__tests__/JenniferChart.test.tsx`

**Interfaces:**
- Consumes: Task 6 `linePath`·`bandPath`·`niceTop`·`digitsFor`·`fmtValue`·`fmtClock`·`nearestIndex`·`stageAt`.
- Produces:
  ```tsx
  export type ChartLine = { label: string; color: string; width: number; values: (number | null)[] };
  export type ChartProps = {
    title: string; unit: string;
    tMs: number[];                    // 이 그래프 점들의 시각
    endMs: number;                    // 가로축 = [0, endMs] (R48)
    line: ChartLine;                  // 합계 선 또는 평균선
    band?: { label: string; lo: (number | null)[]; hi: (number | null)[] };
    stairBoundsMs: number[];          // 단 경계선(첫 경계는 선을 긋지 않는다)
    stageLabels?: boolean;            // 맨 위 부하 그래프만 「n단」
    fallbackWidth?: number;           // 폭을 잴 수 없을 때(jsdom)의 viewBox 폭, 기본 360
    hoverMs: number | null;           // 절 전체가 함께 쓰는 올린 시각
    onHover: (ms: number | null) => void;
    showValues: "none" | "box" | "line";  // 이 그래프에 값을 어떻게 보일지(절이 hover 방식과 「올린 그래프인가」로 정해 준다)
    failedText: string;               // ko.jennifer.report.failedSlot
  };
  export function JenniferChart(props: ChartProps): JSX.Element;
  // tokens.ts — 목업 :root의 밝은 값
  export const C = { fg: "#1b1e2b", muted: "#5d6377", line: "#dfe2ec", grid: "#eceef5", mean: "#2b3044", band: "#c9cede", accent: "#4f46e5", accentSoft: "#eef0ff", surface: "#ffffff", warnBg: "#fff6e0", warnFg: "#7a5200" } as const;
  ```

그리기 규칙(목업 `chart()`와 같은 치수 — `H=168, ML=40, MR=8, MT=14, MB=22`):
- **viewBox 폭 = 그래프가 놓인 칸의 실제 폭**(`ResizeObserver`로 잰 `clientWidth`, 280 미만이면 280). 높이는 168 고정 — 어떤 창 폭에서도 글자가 10px로 그려진다(목업은 viewBox를 늘려 그려서 좁은 창에서 부하 그래프 글자가 3.5px가 된다 — 그 점은 목업을 따르지 않는다). `ResizeObserver`가 없거나 폭이 0이면 `fallbackWidth`.
- `X(t) = ML + t/max(endMs, 1) × PW`, `Y(v) = MT + PH − v/top × PH`, `top = niceTop(선·띠의 최댓값)`(`niceTop`이 1.05를 곱한다. 값이 하나도 없으면 1).
- 가로 눈금선 3개(0·top/2·top)와 값 글자(`text-anchor="end"`), 세로축 아래 시간 눈금 6개(`tickLabels(endMs)` → `tickMinutes`/`tickSeconds`), 첫 눈금 `start`·끝 눈금 `end`·나머지 `middle`.
- 단 경계: `stairBoundsMs[i]`(i ≥ 1)에 점선(`stroke-dasharray="2 3"`, 색 `C.line`). `stageLabels`면 단 가운데 위에 「n단」.
- 띠 → 선 순서로 그린다. 띠 `fill={C.band} fill-opacity=0.55`. 선 `stroke-linejoin="round" stroke-linecap="round"`.
- **plot 영역을 `<clipPath>`로 자른다** — `[0, endMs]` 밖의 점(마지막 차례)은 보이지 않고, 그 점으로 가는 선은 오른쪽 끝에서 잘린다(R48). 점 자체는 곡선 계산에 넣는다.
- 올린 시각 세로선: `hoverMs`가 있고 `[0, endMs]` 안이면 `x = X(hoverMs)`에 `<line data-crosshair>`(색 `C.muted`). 없으면 그 요소가 DOM에 없다.
- `pointermove`·`pointerdown` → `pxToMs(e.clientX, svg rect.left, rect.width, viewBox 폭, ML, MR, endMs)`가 `null`이 아니면 `onHover(그 값)`, `pointerleave` → `onHover(null)`. `svg`에 `touch-action: pan-y`.
- 값 표시: `showValues`가 `"box"`면 떠 있는 상자(목업 `.tip` — 올린 자리가 오른쪽 절반이면 왼쪽에), `"line"`이면 그래프 아래 한 줄(목업 `.vals`, 높이 예약 `min-height: 36px`). 내용 = `m분 ss초`(+ 단이 있으면 ` · n단` — `stageAt(stairBoundsMs, hoverMs)`, 목업 `.tip` 첫 줄) · 선 값 · (띠가 있으면) `lo ~ hi`. 그 자리 값이 `null`이면 `failedText`. 자리 = `nearestIndex(tMs, hoverMs)`.
- **다시 그리기 비용**: 눈금·띠·선(정적인 부분)은 `React.memo`한 안쪽 컴포넌트로 떼고, 올린 시각이 바뀔 때는 세로선·값 표시만 다시 그린다(그래프가 수십 개다 — R57).
- `svg`는 `role="img"` `aria-label={title}`. 글자 크기 10px, `font-variant-numeric: tabular-nums`.

- [ ] **Step 1: 실패하는 테스트:**
  - `renders line and band paths`: tMs `[0, 5000, 10000]`, 값 `[1, 2, 3]`, 띠 → `path` 둘, `d`에 `NaN` 없음, 띠 path의 `fill` = `C.band`.
  - `line breaks at null`: 값 `[1, null, 3]` → 선 `d`에 `M`이 두 번.
  - `single point renders`: 값 `[5]` → `d`가 `h0.01`로 끝난다.
  - `clips plot area`: 선·띠를 감싼 `<g>`에 `clip-path` 속성이 있고 같은 svg 안에 그 id의 `<clipPath>`가 있다.
  - `stage bounds`: `stairBoundsMs` `[0, 5000]` → 점선 1개(`stroke-dasharray`), `stageLabels` → 「1단」·「2단」 글자.
  - 테스트 준비(파일 머리): jsdom에는 `PointerEvent`가 없다 — `class PointerEventPolyfill extends MouseEvent {}`를 `window.PointerEvent`가 없을 때 `window`와 `globalThis` 둘 다에 넣는다(그래야 `fireEvent.pointerMove(svg, { clientX })`의 `clientX`가 전달된다). `SVGElement.prototype.getBoundingClientRect`를 `{ left: 0, width: 360, … }`로 스파이하고 `afterEach`에서 되돌린다. `ui/src/test/setup.ts`의 `ResizeObserver` 스텁은 콜백을 부르지 않는다 — 컴포넌트는 잰 폭이 아직 없거나 0이면 `fallbackWidth`(360)를 쓴다.
  - `hover line follows hoverMs`: `hoverMs` 5000·`endMs` 10000·폭 360 → `[data-crosshair]`의 `x1` = `40 + 0.5 × 312` = `196`. `hoverMs` null → `[data-crosshair]` 없음. `hoverMs` 20000(범위 밖) → 없음.
  - `pointer move reports time`: `fireEvent.pointerMove(svg, { clientX: 196 })` → `onHover(5000)`. rect 폭 0(스파이를 `width: 0`으로) → `onHover`가 불리지 않는다.
  - `negative and beyond-end points`: tMs `[-1000, 5000, 12000]`·`endMs` 10000 → path에 `NaN` 없음, 세 점 모두 path에 있고(잘라 내는 것은 `clip-path`) throw 없음.
  - `zero endMs`: `endMs` 0 → `NaN` 없음.
  - `stage in tooltip`: `stairBoundsMs` `[0, 5000]`·`hoverMs` 6000·`showValues="box"` → 상자에 「2단」.
  - `shows failed text at null slot`: `showValues="line"`, `hoverMs` 5000, 값 `[1, null, 3]` → `failedText`가 보인다.
  - `box and line modes`: `"box"` → `role="tooltip"` 요소, `"line"` → 없음 + 아래 줄에 값 글자, `"none"` → 둘 다 없음.
  - `empty series`: tMs `[]` → path `d` 빈 글자·throw 없음.
  - `pointerleave clears`: `fireEvent.pointerLeave(svg)` → `onHover(null)`.
- [ ] **Step 2:** `pnpm test JenniferChart` → FAIL.
- [ ] **Step 3:** 구현.
- [ ] **Step 4:** PASS, `pnpm lint && pnpm build`.
- [ ] **Step 5: Commit** `feat(ui): Jennifer 절의 SVG 그래프(곡선·띠·같은 시각 선)`

### Task 8: UI — 「Jennifer 지표」 절과 리포트 배선

**Files:**
- Create: `ui/src/components/jennifer/report/JenniferReportSection.tsx`, `ui/src/components/jennifer/report/DomainCard.tsx`
- Modify: `ui/src/i18n/ko.ts`(`jennifer.report` 묶음 — 위 「화면 문구」 표), `ui/src/components/report/ReportView.tsx`(`ActiveVuChart` 블록 바로 아래·`WorkerBreakdownTable` 위에 `<JenniferReportSection runId={report.run.id} />`)
- Test: `ui/src/components/jennifer/report/__tests__/JenniferReportSection.test.tsx`, `ui/src/components/report/__tests__/ReportView.jennifer.test.tsx`

**Interfaces:**
- Consumes: `useRunJennifer`(Task 5), Task 6 전부, `JenniferChart`·`C`(Task 7).
- Produces: `export function JenniferReportSection({ runId }: { runId: string }): JSX.Element | null`.

동작:
- 데이터가 `null`(404)·불러오는 중 → 아무것도 그리지 않는다(`null`). 실패 → `role="alert"`로 `loadError`.
- `snapshot === null` → `<section aria-label="Jennifer 지표">` 안에 제목 `<h3>`와 `note` 상자(`role="note"`)만. 접지 않는다(R45).
- 그 밖: 제목 줄은 접기 단추 하나(`<button aria-expanded aria-controls aria-label={toggleAria(open)}>` — 보이는 글자 `▸`/`▾`(aria-hidden) + 「Jennifer 지표」, 목업 `.fold`의 모양) + 형제로 `foldSummary`(단추 밖 — 단추 접근명에 섞지 않는다). `open`은 `loadPrefs().open`에서 시작하고 바꿀 때 `savePrefs`. **접힌 동안 본문(그래프)은 DOM에 없다.**
- 펼친 본문 순서(목업 순서): ① 시각 정보 줄(조각 키를 이어 붙이고 숫자만 `<b>` — `elapsed_ms`가 null이면 `elapsedNone` 조각) ② `note`가 있으면 상자 ③ `collecting`이면 `role="status"`로 `collecting` ④ **`t0_ms`가 null이거나 도메인이 없으면 여기서 끝**(R32·목업 「그 밖의 상태」: 시각 정보 줄과 안내 상자만) ⑤ `lagHint` 줄(+ `clock_note`면 뒤에 한 칸 띄고 `clockNote`) — 목업에서는 안내 상자 위다: ①과 ② 사이에 그린다(표본이 있을 때만) ⑥ 부하 카드(제목 `loadTitle` + `loadSub`, 오른쪽에 `hoverIdle` 또는 `hoverClock`, `JenniferChart` `fallbackWidth` 1100·`stageLabels`·선 색 `C.accent`) ⑦ 조작 카드(「보일 지표」 여섯 단추 `aria-pressed` — 여러 개 켤 수 있다, 「마우스를 올렸을 때 값」 세 단추 중 하나) ⑧ 도메인 카드들.
- `hoverClock`의 `rps` = `load`에서 올린 시각에 가장 가까운 초의 값, `stage` = `stageAt(stair_bounds_ms, hoverMs)`.
- `DomainCard`: 제목 `<h4>`(도메인 이름, 없으면 `ko.jennifer.domainIdOnly(id)`) + 형제 `domainSub`(이름이 없으면 `domainSubNoName`)와 지연 추정 칩(`lag`/`lagNone`, 목업 `.lag`) + 요약 숫자 셋(`kpi*` — CPU는 밀리코어면 `1,016 m`, 아니면 `0.13%`; 힙 `… MB`; 값 없으면 「–」) + 켜진 지표의 그래프 격자(넓으면 3열, 860px 미만 1열 — 목업 `.charts`) + 범례(`legendMean`·`legendBand`). 합계 지표는 선 색 `C.accent`·굵기 2, 띠 지표는 평균선 `C.mean`·굵기 2 + 띠. pod 수 = 그 도메인의 `pod_count`. 접힌 요약의 pod 수 = 모든 도메인 `pod_count`의 합.
- 그래프마다 `showValues`: hover `"one"` → 올린 그래프만 `"box"`·나머지 `"none"`; `"box"` → 모두 `"box"`; `"line"` → 모두 `"line"`. 「올린 그래프」는 절이 `hoveredChartId` 상태로 안다(각 그래프의 `onHover`를 감싼다).
- `buildDomainView`는 도메인마다 `useMemo`(데이터·`node_cores`가 같으면 다시 계산하지 않는다). 올린 시각 상태는 절에 하나.
- 색·간격·글자 크기는 목업 CSS 값을 Tailwind 임의값/인라인 스타일로 옮긴다(카드 = 흰 바탕·테두리 `C.line`·둥근 8px·안쪽 여백 14px 16px, 칩 = 둥근 999px·12px, 안내 상자 = 왼쪽 3px 띠 `C.warnFg`·바탕 `C.warnBg`). 실제 페이지 바탕은 `bg-slate-50`(`ui/index.html`)이라 목업의 흰 카드 전제와 맞는다.

- [ ] **Step 1: 실패하는 테스트**(`useRunJennifer`는 `vi.mock("../../../../api/hooks", importOriginal 펼침 + 그 훅만 vi.fn())`; 파일 `beforeEach`에서 `localStorage.clear()`; hover 테스트는 Task 7과 같은 `PointerEvent` 폴리필·rect 스파이):
  - `renders nothing for 404`: 훅 data `null` → 컨테이너가 비었다.
  - `note only when snapshot is null`: R31 데이터 → 제목과 「Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다」, 단추 없음, 그래프 없음.
  - `collapsed by default with summary`: 도메인 2개(`pod_count` 3과 2)·`poll_seconds` 5·`failed` 3·`skipped` 1 → 「도메인 2개 · pod 5개 · 갱신 주기 5초 · 실패 3회 · 건너뜀 1회」(리터럴로 단언), `aria-expanded="false"`, `role="img"` 없음.
  - `expands and remembers`: 단추를 누르면 그래프가 보이고 `localStorage`의 `handicap:report:jennifer-view:v1`에 `"open":true`; 다시 마운트하면 펼쳐진 채.
  - `timing line literal`: `elapsed_ms` `{min:1237, median:1500, max:1855}` → 그 줄의 `textContent`가 정확히 「값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 중앙 1,500 ms(최소 1,237 ~ 최대 1,855) · 실패 3회 · 건너뜀 1회」이고 `<b>`의 글자가 순서대로 `["5초","1,500 ms","3회","1회"]`; `elapsed_ms` null → 「값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 – · 실패 3회 · 건너뜀 1회」.
  - `lag chips`: 도메인 `lag_seconds` 5·null → 「지연 추정 5초」·「지연 추정 불가」가 각 카드 안(`within(카드)`).
  - `clock note only when flagged`: `clock_note` true → 「부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다」, false → 없음.
  - `metric toggles`: 처음 도메인 카드마다 그래프 4개(TPS·CPU·힙 사용·메모리); 「응답 시간」을 켜면 5개; 「TPS」를 끄면 그 그래프가 없다; 선택이 저장소에 남는다.
  - `cpu unit follows node_cores`: `node_cores` 8 → 그래프 단위 「m · pod별 · 노드 8코어 기준 환산(추정)」, null → 「노드 대비 % · pod별」.
  - `domain name fallback`: `name` null·`domain_id` 10000·`pod_count` 2 → 제목 「도메인 10000」, 그 옆 글자는 「pod 2개」(「도메인 10000」이 카드 안에 한 번만).
  - `no samples`: `t0_ms` null·`note` 「run이 수집을 시작하기 전에 끝나 모은 값이 없습니다」 → 시각 정보 줄과 안내 상자만, 그래프·조작 줄·`lagHint` 없음.
  - `hover syncs every chart`: 한 그래프에서 `pointerMove` → 절 안 모든 `svg`에 세로선(`[data-crosshair]`)이 하나씩, 부하 카드에 「시각 …」 글자; `pointerLeave` → 모두 없어지고 `hoverIdle` 글자.
  - `hover modes`: 「모든 그래프 아래 한 줄로」를 누르고 올리면 `role="tooltip"`이 없고 모든 그래프 아래에 값 줄; 「올린 그래프만」이면 `role="tooltip"`이 정확히 1개.
  - `ReportView.jennifer.test.tsx`: `ReportView.test.tsx`의 `FIXTURE`(그 파일의 지역 상수라 export되지 않는다)를 이 파일에 복사하고 `active_vu_series`(점 2개)와 `worker_breakdown` 2개를 더한다 — 둘이 없으면 `ActiveVuChart`·`WorkerBreakdownTable`이 그려지지 않아 순서를 잴 수 없다. 훅이 데이터를 주면 「Jennifer 지표」 `section`이 「활성 VU (시간별)」 구역 뒤·워커별 분해 구역 앞에 있다(`compareDocumentPosition`). 훅이 `null`이면 「Jennifer」 글자가 없다.
- [ ] **Step 2:** `pnpm test JenniferReportSection ReportView.jennifer` → FAIL.
- [ ] **Step 3:** `ko.ts` 묶음 → 컴포넌트 → `ReportView` 배선. **기존 테스트 7개 파일이 깨진다 — 같은 부분 모킹(`useRunJennifer` → data `null`)을 더한다**: `ui/src/components/report/__tests__/ReportView.test.tsx`·`ReportView.basis.test.tsx`·`ReportView.setup.test.tsx`(`QueryClientProvider` 없이 그려서 「No QueryClient set」으로 전부 실패), `ui/src/pages/__tests__/RunDetailPage.test.tsx`·`RunDetailPage.basis.test.tsx`·`RunDetailPage.sample.test.tsx`·`RunDetailPage.setupLive.test.tsx`(주소별 `fetchMock`에 새 주소가 없어 `loadError` 알림이 뜬다). 다른 파일이 더 깨지면 같은 방식으로.
- [ ] **Step 4:** `pnpm lint && pnpm test && pnpm build`(전체) PASS.
- [ ] **Step 5: 되돌려 확인** — ① 접힌 동안 본문을 그리도록 바꿔 `collapsed by default`가 RED ② 요약 줄의 `failed`를 `skipped`로 바꿔 RED ③ `hoverMs`를 그래프마다 따로 갖게 바꿔 `hover syncs every chart`가 RED → 모두 원복.
- [ ] **Step 6: Commit** `feat(ui): 리포트의 「Jennifer 지표」 절 — 도메인별 그래프·시각 정보`
- [ ] **Step 7 (orchestrator, 커밋 뒤 바로): 목업 대조** — 워크트리 바이너리로 컨트롤러(`./target/debug/controller --db /tmp/jennifer-b1.db --ui-dir ui/dist --rest 127.0.0.1:8099 --grpc 127.0.0.1:8098`, 포트가 비었는지 먼저 확인)와 `scripts/fake-jennifer.py`를 띄워 run 하나를 돌리고, 리포트 화면과 목업(`docs/superpowers/mockups/2026-11-28-jennifer-report.html`)을 같은 폭 스크린샷으로 나란히 본다. 다른 곳(색·굵기·간격·칩·카드)은 이 task에 고쳐 넣는다.

### Task 9: 가짜 서버 — 받은 요청을 따라가는 TPS

**Files:**
- Modify: `scripts/fake-jennifer.py`
- Create: `scripts/test_fake_jennifer.py`(표준 라이브러리 `unittest`, `python3 scripts/test_fake_jennifer.py`로 돈다)

US5 라이브(「가짜 서버가 `tps`를 실제 받은 요청보다 K초 늦게 내도록 했을 때 지연 추정이 K − 5초 이상 K + 5초 이하」)를 하려면 가짜 서버가 handicap의 부하를 알아야 한다. 가짜 서버가 부하 대상도 겸하게 한다.

**Interfaces:**
- Produces(명령줄): `--follow-load`(끄면 지금과 같다) · `--tps-lag <초>`(기본 0, `--follow-load`일 때만 뜻이 있다) · `--pod-counts 20,10,…`(도메인 순서대로 pod 수 — 없으면 지금의 `POD_COUNTS`) · `--long-pod-names`(pod 이름을 63자로: `app-` + sha1 16진 59자 — 40자 해시를 이어 붙여 자른다).
- 새 경로 `GET /hit` — 받은 시각(초)을 세고 본문 `ok`를 낸다. **요청 번호(`next_request_number`)·접근 로그·`--fail-every`·`--redirect`·`--delay-ms`·토큰 검사를 모두 거치지 않는다**(부하 요청이 Jennifer 쪽 실패 주기를 밀거나 로그로 느려지지 않게 — `do_GET` 맨 앞에서 갈라낸다).
- Create: `scripts/seed-jennifer-run.py` — R57 라이브용. 끝난 run 하나에 1시간 치 표본을 DB에 직접 넣는다: `--db <파일> --run-id <id> --domains 12 --pod-counts … --long-pod-names --slots 720 --poll-seconds 5`. 하는 일: 그 run의 `run_jennifer_samples`를 지우고 도메인마다 `seq 0..slots`를 넣는다(`sent_ms = started_at + seq × poll × 1000`, `recv_ms = sent_ms + 1500`, 본문 = 가짜 서버 `State.instances()`를 고정 시계로 불러 `{"result": …}`를 `gzip.compress(.., 6)`), `runs.ended_at = started_at + slots × poll × 1000`, `run_jennifer.domains_json`·`ended_ms`를 맞춘다. `run_metrics`는 건드리지 않는다(부하 그래프는 실제로 돈 구간만 그려진다). 컨트롤러가 꺼져 있을 때 돌린다.
- `--follow-load`일 때 `instances()`의 `tps`: 창 `[now − lag − 5, now − lag)`에 받은 `/hit` 수 ÷ 5를 도메인 수와 그 도메인 pod 수로 고르게 나눈 값(소수 둘째 자리 반올림). 나머지 칸은 지금 그대로.
- `build_parser() -> argparse.ArgumentParser`를 `main()`에서 떼어 낸다(테스트가 `build_parser().parse_args([...])`로 `State`를 만든다).
- `seed-jennifer-run.py`: `seed(conn: sqlite3.Connection, run_id: str, args) -> int`(넣은 행 수). `connection_id`는 그 run의 `run_jennifer.snapshot_json`의 `connection_id`(스냅샷이 없으면 오류로 끝낸다).
- `State.hits_between(lo: float, hi: float) -> int`(초 키 `k`가 `lo ≤ k < hi`인 것의 합), `State.record_hit(now: float)`(키 = `int(now)`). 초별 카운터는 `dict[int, int]`(잠금 아래), 120초보다 오래된 키는 `record_hit`에서 지운다.

- [ ] **Step 1: 실패하는 테스트** — `test_fake_jennifer.py`: `State`를 직접 만들어(`importlib`로 하이픈 든 파일을 읽는다) ① `record_hit`를 초 100에 10번·101에 20번 → `hits_between(100, 102)` == 30, `hits_between(101, 102)` == 20 ② `--follow-load --tps-lag 7 --domains 2 --pod-counts 2,2`에서 시계를 고정(주입한 `now` 함수)하고 초 100–104에 초당 100번 기록 → `now = 112`일 때 도메인 0의 두 pod `tps`가 각각 `25.0`(= 100 ÷ 도메인 2 ÷ pod 2, 합 50.0), `now = 105`일 때(창이 `[93, 98)`) 둘 다 0 ③ `--follow-load` 없이는 `tps`가 지금 공식 그대로(0.2의 배수) ④ 200초 뒤 `record_hit` → 초 100 키가 지워졌다 ⑤ `--pod-counts 20,10` → 도메인 0의 pod 20개·도메인 1의 pod 10개, 옵션이 없으면 24·12 ⑥ `--long-pod-names` → 모든 pod 이름 길이 63, 없으면 20 ⑦ `/hit` 100번 뒤 `state.requests` == 0(요청 번호를 올리지 않는다 — 처리기를 `http.server`로 실제 띄워 `urllib`로 부른다, 포트 0) ⑧ `seed-jennifer-run.py`의 넣기 함수를 임시 SQLite(표 셋을 0031 SQL 파일로 만들고 `runs`는 필요한 칸만 든 최소 표, `run_jennifer`에는 `snapshot_json`의 `connection_id`가 1인 행을 넣어 둔다)에 대고 `--domains 2 --slots 3` → `run_jennifer_samples` 6행, 모든 행의 `connection_id` 1, `seq` 0–2, 본문을 풀면 `result` 배열, `runs.ended_at − started_at` == 15,000.
- [ ] **Step 2:** `python3 scripts/test_fake_jennifer.py` → FAIL.
- [ ] **Step 3:** 구현(`State`가 `now` 함수를 받게 — 기본 `time.monotonic`).
- [ ] **Step 4:** PASS. 손으로 한 번: 서버를 띄워 `curl -s localhost:7900/hit` → `ok`.
- [ ] **Step 5: Commit** `feat(scripts): 가짜 Jennifer — 받은 요청을 따라가는 TPS, pod 수·긴 이름 옵션, 1시간 치 표본 넣기`

---

## 구현 뒤 (orchestrator)

**최종 리뷰**: `handicap-reviewer`(와이어 1:1 — Rust 응답 구조체 ↔ `RunJenniferSchema`, R29–R52 추적). **`security-reviewer`도 돌린다** — 저장된 원문(DB)이 새 API 응답으로 나간다(값이 새 sink로 옮겨짐, `docs/dev/working-rules.md` §3). 초점: 응답에 토큰·주소가 없는가, 깨진·거대한 `body_gz`가 처리기를 죽이거나 메모리를 터뜨리지 않는가(읽을 때도 `gunzip_capped`로 8 MiB 상한 — Task 2. pod 수가 아주 많은 도메인에서 행을 한꺼번에 읽지 않고(최악 60행) 남는 결과가 자리 수에만 비례하는가 — Task 10·Task 4), 응답에 pod 이름이 없는가.

**라이브 검증**(`/live-verify`, 워크트리 자체 바이너리, 가짜 서버):

| US | 절차 | 통과 신호 |
|---|---|---|
| US1 | 가짜 서버 `--domains 3 --follow-load` + 대상 `http://127.0.0.1:7900/hit` 계단 run(3단) → 리포트에서 절 펼침 | 도메인 카드 3개 · 절 안 모든 그래프의 plot 영역 왼쪽·오른쪽 x가 같은 열에서 같다(rect 실측) · 모든 그래프 가로축이 `[0, end_ms]`(첫·끝 눈금 글자) · 단 경계선 x가 부하 그래프와 같다 |
| US5 | `--delay-ms 1500 --fail-every 7 --tps-lag 8` 계단 run | 시각 정보 줄의 숫자 = DB에서 센 값(`SELECT COUNT(*), SUM(ok = 0) FROM run_jennifer_samples WHERE run_id = ?`, `run_jennifer.skipped`, `recv_ms − sent_ms`의 최소·중앙·최대) · 지연 추정 3초 이상 13초 이하 · 실패 자리에서 선이 끊긴다(스크린샷) |
| R45 | 연결 없이 `profile.jennifer`만 든 run · Jennifer 수집 안 한 run | 앞은 제목 + 안내 상자만, 뒤는 절 없음(리포트가 이 조각 전과 같다) |
| R57 | 가짜 서버 `--domains 12 --pod-counts 24,16,12,10,8,8,6,6,4,2,2,2 --long-pod-names`(합 100)로 짧은 run을 돌린 뒤 컨트롤러를 내리고 `scripts/seed-jennifer-run.py`로 720자리를 넣는다(같은 옵션) → 컨트롤러를 다시 띄워 리포트 · 창 폭 390·768·1280 | 가로 스크롤 없음 · 글자 겹침·잘림 없음(rect 교차·`scrollWidth > clientWidth` 실측) · 절을 펼친 뒤 처음 그려질 때까지 2,000 ms 이하(`performance.now()`로 응답 받은 뒤부터) · 마우스를 올려 움직일 때 끊기지 않는다 |
| R57 큰 도메인 | 가짜 서버 `--domains 1 --pod-counts 1000 --long-pod-names`로 짧은 run → 컨트롤러를 내리고 `scripts/seed-jennifer-run.py --domains 1 --pod-counts 1000 --long-pod-names --slots 720` → **`cargo build --release -p handicap-controller -p handicap-worker`로 만든 `./target/release/controller`**를 다시 띄워, **리포트 화면을 열기 전에**: 부르기 직전 `ps -o rss= -p <pid>`(단위 KiB) → `curl -s -o <파일> -w '%{time_total} %{size_download}\n' …/api/runs/<id>/jennifer`를 돌리는 동안 50 ms마다 `ps -o rss= -p <pid>`를 찍어 최댓값을 얻는다(스크립트 파일로 — curl을 백그라운드로 띄우고 그 PID가 살아 있는 동안 도는 루프). 그 뒤 리포트(창 폭 1280) | `domains[0]`의 키가 정확히 `connection_id`·`domain_id`·`name`·`t_ms`·`ok`·`lag_seconds`·`pod_count`·`metrics` · `pod_count` == 1000 · `metrics` 아래 배열 14개의 길이가 모두 720 · `grep -c 'app-' <파일>` == 0(가짜 서버의 긴 pod 이름 머리글자 — 응답에 pod 이름이 없다) · 절이 2,000 ms 이하로 그려진다 · `time_total`을 build-log에 적는다(10초를 넘으면 roadmap §B에 후속) · RSS가 는 양(호출 중 최댓값 − 직전) ≤ 32,768 KiB(행을 한꺼번에 읽으면 압축 원문 52,816,551 B만으로 넘는다) |
| S-D | 실제 응답을 파일로 받아 `RunJenniferSchema.safeParse` | 성공 |

리포트 진입 화면은 `RunDetailPage` 하나다(`grep -rn 'ReportView' ui/src --include='*.tsx' -l`에서 테스트를 뺀 결과: `ReportView.tsx`·`VerdictPanel.tsx`(타입만)·`RunDetailPage.tsx`).

**마무리**: build-log · roadmap §B(새 번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1) · 현황판 · spec 상태 줄. **B2 전까지 릴리즈 금지.**

## 사실 주장과 그 명령

| 주장 | 명령 |
|---|---|
| `snapshot_json`의 칸 = `connection_id`·`connection_name`·`poll_seconds`·`node_cores`·`mode`·`domain_ids`·`baselines`·`workers_local` | `grep -n 'struct Snapshot' -A9 crates/controller/src/jennifer/collector.rs` |
| `domains_json` 항목 = `domain_id`·`name`(Option) | `grep -n 'struct DomainName' -A4 crates/controller/src/jennifer/collector.rs` |
| `gzip`·`gunzip`이 `jennifer/client.rs`에 있다 | `grep -n 'pub fn gzip\|pub fn gunzip' crates/controller/src/jennifer/client.rs` |
| `runs.started_at`은 ms(`now_ms()`) | `grep -n 'RunStatus::Running' -A3 crates/controller/src/grpc/coordinator.rs` |
| 계단 한 단 길이 = `(ramp_seconds + hold_seconds) × 1000` ms, 시작 = 가장 이른 부하기 시작 | `grep -n 'step_ms' crates/controller/src/stair.rs` |
| `worker_starts` 읽기 함수 | `grep -n 'pub async fn worker_starts' crates/controller/src/store/open_loop.rs` |
| `run_metrics`의 요청 수 칸 = `count` | `grep -n 'CREATE TABLE IF NOT EXISTS run_metrics' -A8 crates/controller/src/store/migrations/0001_initial.sql` |
| 경로는 `app.rs`에 있고 `/runs/{id}/label` 줄이 있다 | `grep -n '"/runs/{id}' crates/controller/src/app.rs` |
| `ko.jennifer` 묶음이 이미 있다 | `grep -n '^  jennifer: {' ui/src/i18n/ko.ts` |
| 리포트에서 활성 VU 그래프 다음이 `WorkerBreakdownTable` | `grep -n 'ActiveVuChart\|WorkerBreakdownTable' ui/src/components/report/ReportView.tsx` |
| 페이지 바탕 `bg-slate-50` | `grep -n '<body' ui/index.html` |
| 가짜 서버의 지금 옵션 | `grep -n 'add_argument' scripts/fake-jennifer.py` |
| 가짜 서버 pod 1,000개 · 720자리 한 도메인: 압축 원문 합 52,816,551 B, 풀면 256,500,803 B | 스크래치 Python — `scripts/fake-jennifer.py`를 `importlib`로 읽어 `build_parser().parse_args(["--domains","1","--pod-counts","1000","--long-pod-names"])`로 `State`(시계 주입)를 만들고, `seq = 0..720`마다 시계를 `seq × 5`초로 두고 `json.dumps({"result": state.instances(BASE_DOMAIN_ID)}, ensure_ascii=False)`의 UTF-8 길이와 `gzip.compress(.., 6)` 길이를 더한다(`scripts/seed-jennifer-run.py`가 본문을 만드는 방식과 같다). 2026-11-28에 두 번 돌려 같은 값 |
| sqlx-sqlite의 행 버퍼 기본 50 | `grep -n 'row_channel_size' ~/.cargo/registry/src/*/sqlx-sqlite-0.8.6/src/options/mod.rs` → `row_channel_size: 50` |
| `futures`가 컨트롤러 의존에 있다 | `grep -n '^futures' crates/controller/Cargo.toml` |
| `samples_for_domain`을 부르는 곳이 정의·테스트뿐 | `grep -rn 'samples_for_domain' crates/` |
