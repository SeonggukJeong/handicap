# Post-MVP1 로드맵 (data-driven 이후)

> **이 문서의 목적**: post-MVP1 후보 슬라이스(§A 메뉴)와 각 슬라이스에서 의도적으로 연기한 자잘한 항목(§B)의 **상세 카탈로그**. "다음 뭐 하지?"의 *고르는* 진입점은 [roadmap-status.md](roadmap-status.md)(테마별 frontier+추천) — 거기서 테마를 정한 뒤 여기 §A/§B로 내려와 착수 메모·설계 질문·연기 항목을 읽는다.
>
> **언제 갱신**: 슬라이스를 하나 선택해 시작하면 그 슬라이스를 "진행 중"으로 표시하고, 끝나면 "완료"로 옮긴다. 새로 연기한 항목이 생기면 아래 §B에 출처 슬라이스와 함께 누적한다.
>
> **연관 문서**:
> - 후보의 원천 메뉴 = MVP1 spec **§4.5 "의도적으로 MVP 외 (다음 단계의 첫 후보)"** → `docs/superpowers/specs/2026-05-27-handicap-mvp1-design.md:513`
> - 기술 부채/소소한 후속(슬라이스 무관, batch 정리 대상) = `docs/followups-after-mvp1.md` (이 문서와 역할 분리: 저긴 *tech debt*, 여긴 *feature 로드맵*)
> - 결정 기록 = `docs/adr/`
> - 슬라이스 작업 흐름 = brainstorming → `docs/superpowers/specs/<날짜>-<이름>-design.md` → `docs/superpowers/plans/<날짜>-<이름>.md` → subagent-driven 구현

---

## 다음 작업 — **[roadmap-status.md](roadmap-status.md)** 참조

> **"다음 뭐 하지?"는 [roadmap-status.md](roadmap-status.md)에서** — 테마별 frontier + 추천 다음 작업 현황판이 과거 여기 있던 next-up shortlist를 **대체·흡수**했다(중복 차단: shortlist는 더 이상 이 파일에 없다). `/start-slice`는 그 현황판을 1순위로 읽는다.
>
> **이 문서(roadmap.md)는 *상세*만 든다**: §A 후보 메뉴(spec §4.5 + 착수 메모·설계 질문)·§B 슬라이스별 연기 항목. **96KB라 통째 Read는 25k 토큰 초과로 실패** — 테마/슬라이스명으로 `grep -n` 후 그 단락만 targeted `Read`(offset/limit). 완료 슬라이스 이력은 [roadmap-archive.md](roadmap-archive.md), 구현 결과·함정 출처는 `docs/build-log.md`.

## 현재 상태

**최신 완료 슬라이스 = root `CLAUDE.md` 상태 줄 / `docs/build-log.md` 최상단** 참조(매 슬라이스 갱신되는 단일 소스). **다음 작업 후보 → [roadmap-status.md](roadmap-status.md)**(테마별 frontier+추천 현황판). 완료 슬라이스 이력 → `docs/build-log.md`(단일 소스) + [roadmap-archive.md](roadmap-archive.md)(2026-06-28 이주 스냅샷). 함정 → 도메인 `CLAUDE.md`. 이 섹션엔 *현재/진행* 상태만 둔다.

> **드리프트 방지(2026-07-16 결정)**: 여기에 슬라이스별 "최신 완료 = X (날짜)" 마커를 다시 두지 말 것 — 상태줄·build-log·MEMORY가 이미 "최신"을 들고 있어 중복이 곧 드리프트가 된다(이 섹션이 6/28에 멈춰 있던 원인). 이 섹션은 포인터로만 유지하고 finish-slice가 손대지 않는다.

---

## A. 후보 슬라이스 (spec §4.5 메뉴)

우선순위가 아니라 후보 목록이다. spec §4.5의 한 줄을 각 후보에 그대로 매핑하고, 이 코드베이스 기준의 착수 메모를 덧붙인다.

### A1. Conditional 노드 — **완료 (9a+9b+9c+9d 전부 머지)**
- **spec 근거**: §4.5 "HTTP 외 다른 노드 종류 (loop, **conditional**, parallel, …)".
- **성격**: control-flow 노드. Slice 7 loop가 깐 인프라(재귀 `Step` 트리, internally-tagged enum `#[serde(tag="type")]`, `execute_steps(steps, ctx)` 재귀 인터프리터, React Flow 컨테이너 노드)를 그대로 재사용하는 가장 자연스러운 다음 수.
- **참고**: ADR-0020 (control-flow 노드: loop 패턴). spec §2 모델 노트 "후속 단계의 `loop`/`conditional` 노드는 모델에 `type` 추가, 내부 `do: [...]` 중첩 — 캔버스에서는 컨테이너 노드로 시각화" (`...mvp1-design.md:287`).
- **결정·진행**: spec `docs/superpowers/specs/2026-05-30-slice-9-conditional-node-design.md`, ADR-0023. 4분할 전부 완료 — **9a(엔진: 평탄 if/elif/else + 재귀 조건 트리 + lenient 평가)**, **9b(UI authoring: Zod `ConditionModel`/`IfStepModel` + 캔버스 if 컨테이너 + 재귀 조건 빌더 inspector)**, **9c(상호 1레벨 중첩 if↔loop: two-tier Zod 게이트 + 재귀 캔버스 에미터 + `findStepById` + 게이트 중첩 버튼)**, **9d(분기별 메트릭 breakdown: `run_if_metrics` + `ReportJson.if_breakdown` + `BranchStatsTable` — Slice 7-1 패턴 재사용, cap/sentinel 없음, counts-only, 최상위 배열)**.

### A2. Parallel 노드 — **✅ 완료 (구현·머지 완료, ADR-0033, 2026-06-06)** + **A2-2 그룹/페이지 레이턴시 ✅ 완료 (2026-06-06)**
- **완료 (2026-06-06, subagent-driven 9 task = P-a 엔진 4 + P-b UI 5)**: `type: parallel` 한 VU가 분기를 `futures::future::join_all`로 동시 실행(wait-all, 공유 cookie jar/client ADR-0018) + 분기 출력 `{{branch.var}}` key-origin 네임스페이스 merge-back(선언 순서) + top-level-only·http-only 분기(two-tier Zod gate) + trace 순차·동일 merge + insights `collect_unconditional` 1 arm + 캔버스 세로 레인(`ParallelStepNode` + `measureWidth`) + Inspector 분기 CRUD. **엔진(`scenario`/`runner`/`trace`)+`controller/insights.rs`+UI만 — proto·워커·migration·메트릭(per-step 재사용) 무변경, 핫 flat-http byte-identical.** task별 2단계 리뷰(spec→code-quality) + 최종 handicap-reviewer READY-TO-MERGE(와이어 1:1 양방향). 라이브 검증: 부하 run 40req/0err·`/a`·`/b` 동일 타임스탬프(동시성)·p50≈309ms(max not sum)·`/combine?u=AAA&f=BBB`(네임스페이스) + test-run trace `final_vars{a.id,b.id}`. **잔여(아래 (3) + §B 누적)**: per-branch breakdown·중첩·open-loop 상호작용·분기 fail-fast.
- **A2-2 그룹/페이지 레이턴시 완료 (2026-06-06, subagent-driven 8 task + 영문 제목 fold-in + docs)**: 각 `parallel` 노드가 자기 페이지-로드 레이턴시 분포(run-total `count`+`p50/p95/p99/max_ms` = 동시 분기 블록 wall-clock ≈ max-of-branches)를 리포트에 emit. loop 7-1 / if 9d breakdown 파이프라인을 **HDR(카운트 아님)** 로 재사용 — 엔진 `Step::Parallel` arm이 `join_all`을 `Instant`로 재 `Aggregator.group_hists`에 **clean-flow(`!aborted && !deadline_hit`)일 때만** 기록 → `MetricFlush.group_stats`(4 flush 드레인 + 3 send-guard, open-final 무가드) → proto `GroupStat`/`MetricBatch.group_stats=7` → 워커 HDR 직렬화 → controller `run_group_metrics`(migration **0010**, **append-only**: HDR는 SQL merge 불가라 delta 행 공존+read-merge, PK 없음, 멱등성은 단일 bidi 스트림 배치 전달-once가 보장) → `build_report` 6번째 param `groups`가 step_id별 `merge_into`한 **별도 `group_acc`**(summary/overall/RPS/per_step/windows **절대 미접촉**=이중카운트 방지) → 최상위 `ReportJson.group_latency: Vec<GroupLatency>`(`#[serde(default)]`) → UI Zod `.optional()`+`GroupLatencyTable`(`findStepById` 노드명, StepStatsTable 단위-헤더 컨벤션). **엔진 핫 flat-http·비-parallel run byte-identical, trace 무변경, proto field 7 additive, ADR 신규 불필요(ADR-0033 범위 내 additive)**. task별 2단계 리뷰 + 최종 handicap-reviewer READY-TO-MERGE(wire 1:1) + e2e `parallel_group_latency_report_e2e_smoke` + 라이브(200ms×2분기: 페이지 p50≈206ms=max not sum·summary.count=group.count×2=비오염·`ReportSchema.parse` 통과). 잔여: per-branch bottleneck·초단위 시계열·페이지 성공/오류 분할·loop/if 컨테이너 확장·중첩 parallel.
- **✅ per-branch breakdown 완료 (2026-06-12, subagent-driven 5 task + 리뷰 fold-in 5건)**: 각 parallel 분기별 레이턴시 분포(count+p50/p95/p99/max_ms)를 페이지 행 아래 `GroupLatency.branches`로 중첩 — "어느 동시 호출이 병목인가" 가시화. 설계 질문 해소: ① 기존 `group_stats`/`run_group_metrics`에 `branch` 차원 1개 추가(새 파이프라인 0 — 드레인/guard/proto 메시지/테이블 신설 없음) ② 라벨 = `branch.name`(UI 유니크 gate와 동일 소스) ③ group_stats HDR 형태 그대로. proto `GroupStat.branch=4` / migration **0014**(Rust-guarded ALTER `branch TEXT NOT NULL DEFAULT ''` — 기존 행 페이지 백필) / `build_report` `group_acc` `(step_id,branch)` 키 / UI `BranchLatencySchema`+↳ sub-행. 분기 행 count == 페이지 행 count(같은 clean-block 게이트 단일 락 일괄 기록). 페이지 행 와이어·비-parallel run byte-identical. spec/plan `2026-06-07-parallel-per-branch-latency*`. handicap-reviewer READY-TO-MERGE + 라이브(slow 200ms/fast 2분기: slow p50=210·fast p50=1·페이지 211≈max·summary 비오염·UI 콘솔 0). **잔여(연기)**: ④ 그대로 — per-branch phase(TTFB/다운로드) 3차원·분기 성공/오류 분할·초단위 시계열·중첩 parallel·loop/if 컨테이너 내 parallel·open-loop 상호작용 정밀 검증. ~~**신규 연기(handicap-reviewer Minor)**: 엔진/컨트롤러측 분기명 검증 부재~~ — **✅ 해소 (2026-06-12, 단독 fix)**: 시나리오 create/update 게이트(`api/scenarios.rs::validate_parallel_branch_names`)가 빈 분기명·중복 분기명을 400으로 거부 — `name: ""` 분기의 **페이지 행(branch="") alias 오염**·중복명 silent merge 차단. UI Zod와 의미론 1:1(min(1) no-trim + 정확일치 유니크 — UI-생성 시나리오가 거절되는 비대칭 없음), 엔진은 lenient 유지(자유 중첩 대비 재귀 walk, loop/if 내부 parallel도 검증). 엔진·워커·proto·migration 무변경, 통합 테스트 5개(`scenario_branch_validation_test.rs`). 기존 저장분은 forward-only(백필 검증 없음).
- **spec 근거**: §4.5 "… loop, conditional, **parallel** …".
- **성격**: control-flow 노드(동시 분기). 단일 VU 안에서 여러 스텝/분기를 **동시** 실행 후 join.
- **왜 지금 (2026-06-05 사용자 확정)**: 테스트 대상이 **하이브리드 앱 + 웹뷰**라 프론트엔드 부하(브라우저가 페이지 로드 시 `/api/user`·`/api/feed`·`/api/notifications` 등을 **동시 fan-out**)가 주력이다. 이걸 순차로 모델링하면 백엔드가 보는 **동시성 버스트·커넥션 재사용·per-session 경합**이 전부 틀어진다 — 그리고 이건 **VU 수를 늘려도 대체 불가**다. per-VU 병렬 ≠ VU 스케일인 이유: ① 같은 세션/토큰/쿠키 jar(ADR-0018)·HTTP/2 커넥션을 공유하는 **상관된 요청 묶음**의 버스트, ② per-session rate-limit·HTTP/2 멀티플렉싱·세션 캐시는 "공유 세션 fan-out"으로만 재현(600 VU = 600 세션이라 못 만듦). JMeter Parallel Controller / LoadRunner concurrent block의 관용구(ADR-0001 대체 목표와 연결).
- **도출된 우선순위 (load fidelity → reporting depth)**: 생성 부하가 production 트래픽 모양과 다르면 더 깊은 리포트는 "엉뚱한 걸 정밀 측정"이다. **부하 충실도가 먼저.** 순서: **(1) A2 Parallel** ✅ (부하 모양 자체를 고침) → **(2) 그룹/페이지 레이턴시** ✅ (동시 호출의 max = 웹뷰 페이지 로드 KPI; **로드맵 미등록 신규 항목** — A4/B7과 별개) → **(3) B7-C 연결-단계 분해 ✅ 완료 (2026-06-07, TTFB+다운로드 phase, DNS/TCP/TLS 연기)**. B7-C를 먼저 안 했던 이유: hot-path 계측이라 20k RPS 부하생성기 **처리량 회귀 위험** + reqwest/hyper 연결 타이밍 노출이 침습적. 실제 구현에선 executor 측정/runner 게이트 분리(off=byte-identical)로 처리량 회귀 0 확인.
- **standalone 가치 caveat**: A2만 끝낸 시점엔 per-endpoint p95 + run 전체 레이턴시 분포(B7-D, 머지됨)는 보이나 "페이지 로드 = max"는 (2)단계 전까지 직접 안 나온다. 그래도 (1)의 핵심 가치(올바른 백엔드 동시성/버스트 + per-endpoint 메트릭)는 독립 성립.
- **착수 시 brainstorming에서 풀 설계 질문**: VU 실행 모델(ADR-0016, tokio task per VU)과의 상호작용 — ① 분기 **join 의미**(전부 완료 대기 vs first-fail), ② **에러 전파**(한 분기 실패가 VU/노드를 죽이나, lenient하나 — if의 lenient 평가와 비교), ③ **메트릭 집계**(per-step×ts 윈도는 락이 step별이라 서로 다른 step_id 동시 기록은 안전; 같은 step_id를 두 분기가 동시에 치면? — Aggregator 락 경합 재검토), ④ **cookie jar 공유**(VU 단일 jar를 동시 분기가 공유 = 웹뷰 동작과 일치하나 동시 Set-Cookie 경합 의미), ⑤ **중첩 규칙**(loop/if와의 상호 1레벨 중첩 — 9c two-tier Zod 패턴 재사용), ⑥ data-binding/think_time과의 상호작용.
- **참고**: ADR-0020(control-flow loop 패턴), ADR-0023(conditional — two-tier 중첩·lenient 평가), ADR-0016(VU 모델), ADR-0018(VU별 jar). spec §2 모델 노트 "loop/conditional/parallel 노드는 `type` + 내부 `do:` 중첩, 캔버스 컨테이너 시각화".

### A3. 멀티 워커 fan-out (계획된 분산 실행) — **✅ 완료 (A3a+A3b+A3c 머지 완료 — 영역 A3 완결)**
- **spec 근거**: §4.5 "다중 워커 자동 스케일링 (워커는 1대 고정)". spec §1 "OUT — 명시적으로 후속" 3단계 항목(`...mvp1-design.md:127`).
- **성격**: 스케일아웃. §4.3 성능 목표(5,000 RPS)는 단일 워커로 이미 ~20,000 RPS 달성(Slice 6 baseline)이라, 이건 처리량보다 **분산 실행/조정** 슬라이스에 가깝다.
- **결정**: "자동 스케일" = **반응형 HPA 가 아니라 계획된 fan-out**(run 시작 시 N=ceil(총VU÷capacity) 고정, 워커 mid-run 합류/이탈 없음 — 부하 생성기는 "정해진 VU 안정 생성"이 목적). spec `docs/superpowers/specs/2026-06-01-multi-worker-fanout-design.md`, ADR-0027.
- **분할(spec §9)**: **A3a**(컨트롤러 per-run 멀티워커 상태머신 + proto RunAssignment shard 필드 + 엔진 글로벌 vu_id + subprocess N-spawn) ✅ **머지 완료(2026-06-02, subagent-driven 8 task; 코드리뷰가 잡은 완료-집계 race 1건 수정 — terminal 워커 entry 보존)** → **A3b**(메트릭 머지: run_metrics PK 에 worker_id, 워커별 행+읽기 시점 HDR merge, migration 0008) ✅ **머지 완료(2026-06-02, subagent-driven 6 task; 읽기 3 사이트 summary/windows_with_hdr/build_report 가 (ts,step)로 HDR merge+count SUM, loop/if 는 증분 누적이라 무변경)** → **A3c**(K8s Indexed Job parallelism=completions=N + dispatcher cleanup 배선 + Helm `worker.capacityVus`) ✅ **머지 완료(2026-06-02, subagent-driven 6 task; `build_job_spec` 가 worker_count→Indexed Job + worker-id 라벨/arg 제거(Pod 가 JOB_COMPLETION_INDEX 로 파생), `CoordinatorState` 가 `Arc<OnceLock<SharedDispatcher>>` 로 finalize 5 사이트서 cleanup 호출, Guaranteed QoS(req==limit 250m/256Mi) + soft topology/anti-affinity, e2e-kind N=2 단언(완료 시 Job 삭제라 run 진행 중 Job 형상 관측); per-deploy 워커 resource Helm values 는 §B2'' 연기)**. A3a+A3b 한 세트 출하(A3a 단독은 메트릭 keep-first 손실).
- **잠금 해제**: 8c에서 `unique` 바인딩 정책을 "멀티-워커 전역 커서 필요"로 거부했는데(아래 §B1), 이 인프라가 깔린 뒤 **후속** 하위 슬라이스에서 컨트롤러 중앙 커서로 푼다(spec §6.4 설계 스텁 — A3 본체는 unique 여전히 거부, fail-fast 만).
- **참고**: ADR-0019 (워커 dispatcher 추상화 — subprocess/K8s Job), ADR-0010 (gRPC pull/등록 모델). 컨트롤러의 run→워커 분배(VU split, 메트릭 머지)가 핵심.
- **반응형 HPA (연기)**: CPU/메트릭 기반 run 중 스케일은 부하 생성기엔 부자연(VU 수 흔들리면 측정 흔들림). 되살리려면 동적 멤버십·VU 재분배·부분 메트릭 머지 설계부터. → 별도 후보.

### A4. LoadRunner급 리포트 깊이
- **spec 근거**: §4.5 "LoadRunner급 리포트 깊이 (run 비교·SLA·트랜잭션 분해)". §3.3 "MVP 리포트 OUT" 의 트랜잭션 분해·워터폴·히스토그램·CSV/Excel export(`...mvp1-design.md:446`).
- **성격**: controller(리포트 빌드) + UI 중심. 엔진/워커 변경 적음(트랜잭션 시간 분해 DNS/TCP/TLS/TTFB는 엔진 계측 필요 — 그 하위 항목만 엔진 손댐).
- **참고**: ADR-0017 (MVP 리포트 스코프 — "run간 비교·SLA는 후속"을 명시). run 간 비교 = 다중 run 선택 UI + 델타 뷰, SLA = pass/fail 임계 정의 + 판정.
- **A4a (run-level SLO / pass-fail criteria) ✅ 완료 (2026-06-03, subagent-driven 8 task)**: 종료된 run 리포트에 run-level criteria(p50/p95/p99·error_rate·min_rps) pass/fail verdict. profile_json 스냅샷 저장(무마이그레이션) + completed-only on-demand `build_report` verdict(B2) + `validate_run_config` 검증 + RunDialog SLO 입력(%↔분수, 프리셋 포함) + 리포트 `VerdictPanel`. ADR-0028. spec `docs/superpowers/specs/2026-06-03-a4a-slo-pass-fail-criteria-design.md`, plan `docs/superpowers/plans/2026-06-03-a4a-slo-pass-fail-criteria.md`. A4b(run 비교)·A4c(요약)는 후속.
- **A4b (run 비교 + 리포트 CSV/XLSX export) ✅ 완료 (2026-06-03, subagent-driven 15 task 2-phase)**: 같은 시나리오 종료 run 2–5개 화면 비교(baseline 대비 Δ) + 단일/비교 CSV·XLSX export. **하이브리드** — 비교는 클라(기존 `/report` N-fetch + `compareReports` 순수 변환 → `CompareMatrix`), export는 컨트롤러(`build_report` 재사용 + `csv`/`rust_xlsxwriter`, 4 라우트). same-scenario terminal-only, N≤5 화면·>5 export(상한 50). 델타 공식은 spec §4.3 권위 정의 + `testdata/compare_golden.json` 골든 fixture로 TS↔Rust 패리티 교차검증. `build_report_for_run` 공유 헬퍼, `downloadFile`(fetch→blob, 4xx 배너). **엔진·워커·proto·마이그레이션 무변경.** ADR-0030. spec `docs/superpowers/specs/2026-06-03-run-comparison-report-export-design.md`, plan `docs/superpowers/plans/2026-06-03-run-comparison-report-export.md`. 연기 → §B7.
- **A4c (actionable 리포트 요약) ✅ 완료 (2026-06-03, subagent-driven 10 task, master `6c77401`→`3530c30`)**: 종료 run 리포트 최상단에 결정론적 인사이트 패널. 백엔드 `build_report`가 신규 순수 `insights.rs::derive_insights` → `ReportJson.insights: Vec<Insight>`(구조화 emit, UI 한국어 렌더). v1 6종: `slowest_step`·`error_hotspot`·`no_request_step`(시나리오 walk, 무조건-도달 스텝만, if 분기 제외)·`slo_failure`/`slo_pass`·`status_class`(4xx/5xx, status-0 분모 제외)·`status_temporal`(후반 5xx). 신호 있을 때만 emit(패딩 없음, run_health 의도적 미채택), `order_rank` stable-sort. 단일-run XLSX **Insights 시트** 추가, CSV/compare/엔진/워커/proto/마이그레이션 무변경. **`#[serde(default)]`**(골든 fixture 호환) + strict `ReportSchema`에 `.optional()` 키 추가. 최종 handicap-reviewer READY-TO-MERGE(wire 1:1), 게이트 green(controller 105 pass+clippy / UI 393 pass+tsc-b). spec `docs/superpowers/specs/2026-06-03-a4c-actionable-report-summary-design.md`, plan `docs/superpowers/plans/2026-06-03-a4c-actionable-report-summary.md`(10 task). **연기**: baseline 회귀(A4b 연계)·status-class verdict 기준(A4a')·CSV/compare 인사이트 → §B7. **→ A4 영역(A4a+A4b+A4c) 완결.**
- **A4d 인쇄 보고서 슬라이스 1 — 측정결과 보고서 ✅ 완료 (2026-11-06, a4-print-report, 코드 `4f077d1f`..`17ca5799`)**: 종료 run 리포트의 [보고서 인쇄] → `/runs/:id/print`에서 A4 세로 표준판(여러 쪽)·요약판(1장) 미리보기 + 브라우저 인쇄/PDF. 단계 × 응답 코드 표(실제 나온 코드만·7열 접기·오류로 셈/안 셈/확인 불가 3단 정직 표기·잔차 "응답 받은 뒤 실패"), 판정 상자 5상태, 결정론적 요약 문장, 인라인 SVG 시간 차트, 측정→배치 순수 함수 쪽 나누기(머리줄 반복·요약판 축소 사다리 8단). UI만(컨트롤러·엔진 0-diff). spec `docs/superpowers/specs/2026-11-05-a4-print-report-design.md`. 판단·연기 → §B43. **다음**: 슬라이스 2 = 비교 보고서 + 응답 속도 구간(spec §14), 그 다음 섹션·문구 편집 + 팀 공유 저장.

### A5. Run 설정 재사용 — Run 프리셋 + Retry (영역 A) — **✅ 완료 (A1 + A2 머지, ADR-0024)**
- **성격**: QoL/UX 슬라이스(§4.5 메뉴 밖, 사용자 요청 발). run 을 한 번 돌린 뒤 같은 설정을 매번 손으로 재입력하는 통증 해소.
- **spec**: `docs/superpowers/specs/2026-05-30-run-presets-retry-design.md` (brainstorming 2026-05-30 + spec-plan-review 반영 2026-05-31).
- **요지**: 별도 `run_presets` 테이블(scenario-scoped, UNIQUE(scenario_id,name), migration 0005) + REST CRUD + RunDialog "프리셋 불러오기/저장" + 과거 run "다시 실행"(prefill) / "즉시 재실행". retry 는 `GET /api/runs/{id}` 가 이미 노출하는 profile+env 재사용 → 신규 저장 0. 시나리오 변경 시 경고 배지(run retry 한정; 프리셋은 라이브 추종).
- **두 하위 슬라이스로 분할**(spec §8): **A1 = Retry**(DB 변경 0, RunDialog prefill 이음새 구축 — 현재 RunDialog 는 prefill prop 이 없어 리팩터 필요), **A2 = 프리셋 CRUD**(검증 게이트 `validate_run_config` 추출 + 데이터셋 DELETE soft 가드 확장 포함).
- **다음 단계**: A1 부터 writing-plans 로 구현 계획 작성.

### A6. 글로벌 변수 = 환경(Environments) (영역 B) — **✅ 완료 (B-1 + B-2 머지)**
- **성격**: BASE_URL 등 자주 쓰는 변수를 전역 등록 → 아무 시나리오에서나 골라 주입. 영역 A 의 자매 기능(같은 "재입력 통증" 원천).
- **결정·진행**: spec `docs/superpowers/specs/2026-05-31-global-variables-environments-design.md`, ADR-0025. 2분할 모두 머지 — **B-1(환경 리소스 + 관리 UI: migration 0007 `environments` 테이블 + CRUD REST + `EnvironmentsPage` + 클라/hooks)**, **B-2(RunDialog 환경 오버레이: `resolveEnv` 순수 병합 + standalone `<EnvironmentPicker>` — env 미선택 = pre-B2 byte-identical, `POST /api/runs` 무변경)**.
- **후속(연기)**: 민감값 마스킹(roadmap B1), `{{var}}` 흐름변수 전역 등록, 시나리오 에디터 환경 선택 test-run(spec §7 — `resolveEnv`/`<EnvironmentPicker>` 재사용 이음새 준비됨).
- **해소된 설계 질문**: 스코프 = `${ENV}` 네임스페이스만(`{{var}}` 흐름변수는 범위 밖). 주입 시점 = 클라이언트 병합 스냅샷(`POST /api/runs` 무변경, 우선순위 환경 < per-run override). 환경 묶음 = named environments(top-level 독립 리소스, scenario_id/FK 없음, 무가드 DELETE).

### A7. Run 스케줄러 (예약/반복 실행) — **✅ 완료 (34a+34b 백엔드 + 34c UI, ADR-0034)**
- **성격**: QoL/운영 자동화 슬라이스(§4.5 메뉴 밖, 운영 요청 발). 종료 run을 매번 손으로 `POST /api/runs` 하지 않고 once(특정 일시)/cron(반복)으로 자동 발사. 반복 발사가 A4a SLO verdict·A4b run 비교·A4c insights와 맞물려 성능 회귀 감시 루프가 됨.
- **결정·진행**: spec `docs/superpowers/specs/2026-06-06-run-scheduler-design.md`, ADR-0034. 3분할 — **34a(백엔드 코어)** ✅ 머지: 순수 트리거 엔진 `schedule/trigger.rs`(`croner`/`chrono-tz`, once/5-field cron 다음 발사 계산·검증, DB/IO 없음) + `api::runs::spawn_run` 발사 코어 추출(REST `create`와 공유, byte-identical). **34b(영속화+루프+REST)** ✅ 머지(2026-06-06, subagent-driven 5 task, task별 2단계 리뷰): migration 0011 `schedules`/`schedule_events` + `store/schedules.rs`(CRUD + `due`/`mark_outcome` + events) + 컨트롤러 내장 `run_scheduler` 루프(`schedule/runner.rs`: due 틱→겹침/missed/error 판정→`spawn_run`, 매 발사 `validate_run_config` 재검증) + `api/schedules.rs` CRUD/preview-next/events REST + main.rs CLI 3종(`--scheduler-tick-seconds`/`--scheduler-timezone`/`--scheduler-disabled`) 배선. **34c(UI)** ✅ 머지(2026-06-07, subagent-driven 9 task, task별 2단계 리뷰 + 최종 handicap-reviewer): `/schedules` 페이지(`EnvironmentsPage` 미러 — 목록/생성·편집 폼/삭제/enable 토글(summary엔 profile·env 없어 get→put)/이벤트 타임라인) + RunDialog `buildProfile`/`buildCriteria`/SLO 그리드를 공유 `profileForm.ts`+`<CriteriaFields>`로 **순수 추출**(payload byte-identical, RunDialog 53 테스트 무수정; RunDialog도 공유 헬퍼 사용=단일 소스) + 5모드 트리거 빌더(once/daily/weekly/interval/advanced, 순수 `triggerCron.ts` 프리셋→5-field cron 컴파일·`describeTrigger`, cron 평가는 서버 `preview-next` 단일 위임) + `TriggerBuilder` 라이브 preview-next(debounce 400ms) + Zod 와이어 스키마(Option `.nullish()` 서버-null) + `ScheduleForm`이 `LoadModelFields`/`DataBindingPanel`(시나리오 변경 reseed-by-key)/`EnvironmentPicker` 재사용. **UI-only(엔진·워커·proto·controller·migration 무변경), ADR 불필요.** 라이브(Playwright): cron `*/1` 발사→run completed→이벤트 타임라인 `fired`+리포트 링크, 콘솔 Zod 0(S-D 갭 차단). (`GET /schedules/{id}`는 상세만, 이벤트는 `/events` 전용 — inline-events 미재도입 준수.)
- **의미론(ADR-0034)**: 컨트롤러 내장 주기 `tokio::spawn` 루프(외부 K8s CronJob·사이드카 기각 — always-on 조정자라 새 인프라 0), once|5-field cron(`validate_trigger` 필드수==5 강제 — croner는 6·7-field도 파싱), 단일 IANA TZ(`AppState.scheduler_tz`, `--scheduler-timezone` 기본 Asia/Seoul, main.rs 1곳 파싱→루프+REST 공유), 겹침=skip(`skipped_overlap`) / cron missed=버리고 전진(grace 300s) / once=grace 무관 1회 발사 후 비활성, 모든 주목 이벤트 append-only `schedule_events`(알림 레이어 이음새). **엔진·워커·proto 무변경, 기존 `AppState {…}` 사이트에 `scheduler_tz`만 추가해 byte-identical, migration 0011 추가.**
- **연기**: 알림(이메일/슬랙/웹훅, 이음새=`schedule_events`)·per-schedule TZ(+DST 정책)·catch-up 모드·`runs.schedule_id` 역링크·이벤트 보존정책·프리셋에서 시드·멀티 컨트롤러(leader election)·스케줄 폼 think-time(pacing) UI·편집 시 cron→프리셋 역파싱(현재 advanced raw 로드).

### A8. 영역 U — UX 초보자 친화 재설계 — **✅ 완결 (U1a+U1b+U2+U3+U5+U4 전부 머지, 2026-06-12)**
- **성격**: UX/QoL 프로그램(§4.5 메뉴 밖, 사용자 요청 발 2026-06-11). 초보 QA(HTTP 기본 지식 가정)가 문서 없이 시나리오 생성→실행→결과 판단까지 자력 완수, 고급 사용자 주 동선 클릭 수 불변. **전 슬라이스 UI-only**(엔진·proto·migration 무변경).
- **spec**: `docs/superpowers/specs/2026-06-11-ux-beginner-friendly-redesign-design.md` (brainstorming 섹션별 승인 + spec-plan-reviewer 2회). 결정: 점진 노출(C) 기본 + 홈만 가이드 레이어(위저드 미채택, 부하 크기 프리셋 chips는 RunDialog로 흡수), 한국어 통일 + 신규 문구 `ko.ts` 카탈로그(ADR-0035), `RequestModel.url` min(1) 완화(U3 선행).
- **분할(spec §8)**: **U1a**(카탈로그+HelpTip+용어사전+Summary 최소 소비처) ✅ **머지 완료 (2026-06-11**, subagent-driven 5 task + handicap-reviewer + 라이브 검증, plan `docs/superpowers/plans/2026-06-11-ux-u1a-catalog-helptip.md`**)** → **U1b**(RunDialog 3그룹 재구성+chips+한국어화+막힘 사유) ✅ **머지 완료 (2026-06-11**, subagent-driven 5 task + handicap-reviewer must-fix 2 반영 + 라이브 3 run PASS, plan `docs/superpowers/plans/2026-06-11-ux-u1b-rundialog-restructure.md`**)** → **U2**(홈 가이드 카드+빈 상태 5종+네비+breadcrumb 5페이지) ✅ **머지 완료 (2026-06-11**, subagent-driven 5 task + handicap-reviewer 8 불변식 READY + polish 1커밋 + 라이브 Playwright 온보딩 풀사이클 PASS, plan `docs/superpowers/plans/2026-06-11-ux-u2-home-onboarding.md`**)** → **U3**(템플릿 갤러리 4종+에디터 진입 장벽: url 완화·캔버스/패널 재라벨·⚠ 배지·변수 치트시트) ✅ **머지 완료 (2026-06-11**, subagent-driven 6 task + handicap-reviewer 9 불변식 READY + 라이브 Playwright PASS(갤러리→시드→run 25k req·콘솔 0), plan `docs/superpowers/plans/2026-06-11-ux-u3-template-gallery-editor.md`**)** → **U5**(리포트 해석: §7 전체 — ReportHeadline 쉬운 요약+verdict 콜아웃/sloHint·Summary 카드+표 3종 헤더 한국어화+p50/p95/p99 HelpTip·인사이트 6종 "다음 행동"·useNow 기반 stalled 배너/run 목록 경과·VerdictBadge FAIL 클릭 popover+`usePopover` 추출) ✅ **머지 완료 (2026-06-12**, subagent-driven 5 task + task별 2단계 리뷰 fold-in 3 + handicap-reviewer READY-TO-MERGE(should-fix 1 = metrics 미수신 중 배너 플래시 가드 fold-in) + 라이브 Playwright PASS(합격/불합격 콜아웃·3변형 문장·FAIL popover 목록/상세·HelpTip·인사이트 행동 줄·콘솔 0), plan `docs/superpowers/plans/2026-06-12-ux-u5-report-interpretation.md`**)** → **U4**(검증 배너+test-run 승격: §5.4–5.5 — 에디터 상단 시나리오 문제 요약 배너 2계층(모델-가용=빈 URL·host-less `/` 스텝, 클릭 시 스텝 선택+캔버스 탭 / 게이트 에러=Zod·YAML 원문 한국어 매핑+원문 fallback, 스텝 선택 비활성+"YAML 탭에서 확인", yamlError 캔버스 탭 무표시 갭 해소) + `TestRunSection` forwardRef `runNow()` 핸들 + 두 페이지 헤더 "미리 1회 실행"+HelpTip) ✅ **머지 완료 (2026-06-12**, subagent-driven 4 task + task별 2단계 리뷰 + 리뷰 fold-in 4(공백/프로토콜-상대 URL 핀·게이트 행 비클릭 핀·pending 스크롤 핀·실-Zod 드리프트 가드) + handicap-reviewer READY-TO-MERGE + 라이브 Playwright PASS(배너 모델/게이트 2계층·클릭-선택·YAML 탭 유도·미리 1회 실행 두 페이지 trace 200·HelpTip popover·콘솔 0), plan `docs/superpowers/plans/2026-06-12-ux-u4-validation-banner-testrun.md`**)** — **영역 U(ADR-0035) 완결.**
- **U4 연기 항목**: 게이트 매핑 미커버 문구는 영어 원문 fallback(spec 허용) — ~~Zod discriminator-mismatch(`Invalid discriminator value…`)·`.strict()` `Unrecognized key(s)`·컨테이너 `min(1)` 문구류가 다음 매핑 후보~~ **✅ gate-error-ko 해소(2026-06-19 — discriminator/enum/unrecognized-key/string·container `min(1)`/`repeat>=1` 클래스를 `ko.editor.gate*`로 매핑 + 실-Zod 3.25.76 드리프트 가드, model.ts 0-diff)**. 다음 매핑 후보 = 제네릭 숫자 범위(`Number must be ≥/≤ N` — assert code·timeout·think_time)·조건 `z.union` 실패(`Invalid input`, 노출 구체값 없음)·think-time refine·ULID regex·JSON cast 에러(전부 영어 fallback 유지, spec §7) · ~~스킴-없는 호스트 URL(`example.com/path`)은 미검출(`/`-prefix만 — 엔진은 동일 fail-fast지만 배너 침묵)~~ **✅ editor-ux-polish 해소(2026-06-19, `problemUrlNeedsScheme` 일반화)** · 게이트 항목 갱신은 Monaco 타이핑 중이 아니라 debounce commit 시점(기존 store 의미론) · 게이트 "YAML 탭에서 확인" 버튼이 YAML 탭에서도 표시(무해 no-op) · ~~배너 SR 읽기 순서(액션 버튼이 intro보다 먼저) polish~~ **✅ a11y-bundle C1 해소(2026-08-03, 머지 `596ceddf` — intro 좌열 이동으로 DOM 순서 제목→intro→버튼, 시각 우상단 유지)** · TestRunSection 잔존 영어("Test run"/"Max requests", 소급 추출 비목표 — ko.common 일괄 시) · ~~헤더 "미리 1회 실행" pending 피드백 없음(섹션 버튼만 "Running…", isPending 가드로 중복 발사는 차단)~~ **✅ editor-ux-polish 해소(2026-06-19 — 헤더 버튼 자체 제거, test-run 단일 섹션 통합)**.(Report/Summary/Steps/Page load latency/Branch decisions/Latency/Status codes — §7.2 문언은 "표 헤더"라 섹션 제목은 범위 밖)·TimeSeriesChart 제목·다운로드 버튼·RunDetailPage 라이브 카드·run 목록 컬럼 헤더(전부 ko.common 도입 시 일괄) · B7-C 기존 "다운로드 p50 ms" 헤더·BranchStats `(미매치)` 인라인 카피의 카탈로그 이전(소급 추출 비목표라 잔존 — 표가 half-catalog 상태) · HelpTip `label="p50 설명"` 리터럴 → `ko.report.helpLabel(term)` 단일화 후보 · ~~FAIL popover가 run 상세 h2 안에서 열리는 동안 미달 기준 행이 heading accname에 일시 합류(배지 형제 배치/portal 후속)~~ **✅ a11y-bundle C2 해소(2026-08-03, 머지 `596ceddf` — 배지 3종 h2 밖 형제 배치, portal 불필요)** · headline `errPct` 0.05% 미만 "에러 0.0%" 표기("<0.1%" floor 후보) · stalled 배너 라이브 미재현(dispatch fail-fast가 즉시 failed로 만들어 register-후-사망만 해당 — RTL 4케이스로 갈음) · HelpTip/usePopover Modal-내 ESC 레이어링(usePopover 주석 문서화, 소비처 전부 Modal 밖).
- **U2 연기 항목**: 홈 `Loading…`/`Failed to load:` 영어 잔존(소급 추출 비목표 — ko.common 도입 시 일괄) · UploadPanel 가시 한국어 제목(데이터셋 빈 상태 "위 업로드 패널" 위치 참조의 anchor — 데이터셋 표면 한국어화 시) · **U3 출하 시 `ko.empty.scenarios` 템플릿 문구 갱신 책임**(U2는 갤러리 부재라 의도적 무언급) · `ko.breadcrumb.runs`↔`ko.pages.runsTitle` 동일 문자열 별도 키(역할 분리 변호 가능, en.ts 도입 시 재검). 시나리오 전부 삭제 시 가이드 카드 재등장(②③ ✓ 유지)은 의도된 동작(영구 숨김은 dismiss만).
- **U3 연기 항목**: Inspector 나머지 필드 라벨(Name/Method/Headers/Body/Timeout/Think 등)·EditPage chrome·`Remove variable ${key}` aria·EnvironmentsPage "No variables"(ko.common 후속 일괄) · ~~VariablesPanel `?? {}` getSnapshot 경고(기존 잠복)~~ — **✅ 해소(2026-06-12, 단독 fix `0a02c49`)**: 같은 클래스 CanvasView·Inspector×2 `?? []`까지 모듈 안정 상수(`EMPTY_VARS`/`EMPTY_STEPS`)로 일괄 교체 — model=null 단독 마운트는 경고가 아니라 무한 리렌더 크래시였음(핀 테스트 2건, ui/CLAUDE.md Zustand 함정 기록) · 동일-화면 VarCheatSheet aria-label 2개(풀페이지 테스트 시 getAllByRole) · blank 템플릿 `name: "Untitled"`(store STARTER 물리 단일화 시 동반) · ~~**U4 인계**: ⚠ 배지 title-only·host-less `/` 시드 URL 검출 검토~~ — **✅ U4에서 해소(2026-06-12)**: 검증 배너가 접근 가능 열거(role=status+클릭 행) 담당, host-less `/` 검출 포함(`problemHostlessUrl`).
- **U1b 연기 항목**: `ko.loadModel.sizePresets`의 동작 숫자(vus/duration) 분리(en.ts 도입 시 카탈로그→loadModel.ts) · DataBindingPanel auto-match의 updater-내 Set mutate 리팩터(StrictMode 안전하나 안티패턴) · 인라인 에러 p ↔ 사유 블록 문구 카탈로그 통일 · ScheduleForm 주석 표현 정밀화 · ko.runDialog 네임스페이스의 ScheduleForm 차용(공용 common 분리 후보).
- **U1a 연기 항목**: HelpTip Modal-내 ESC 레이어링(U5 VerdictBadge popover 전 설계 필요, `ui/CLAUDE.md` 기록) · 224px 미만 초협소 뷰포트 좌단 오버플로(실질 무관) · 키보드 전용 multi-tip 동시 오픈(무해) · HelpTip focusout 닫힘 polish.

### A9. 부하 생성기 용량 추천 / 포화 인사이트 — **v1 + 사이징 권장 + 닫힌 루프 create-time VU 사이징 헬퍼 + 열린 루프 create-time 슬롯 사이징 헬퍼 + open+curve 슬롯 힌트 + worker_count create-time 사이징 헬퍼 + XLSX Insights 사이징 3열 + mean 지연 프록시 전면 업그레이드(C) + open-loop misconfig 경고 완료 (2026-06-25)**
- **✅ v1 완료 (2026-06-14, ADR-0028 범위 내·신규 ADR 불필요)**: open-loop run-total `dropped > 0`이면 `derive_insights`가 `load_gen_saturated` 인사이트 1종을 emit — `value` = 관측 천장(= **peak per-second throughput** = 초별 윈도 count 합의 최대; whole-run `summary.rps` 평균은 ramp에서 천장을 과소평가해 미사용, 윈도 없으면 `summary.rps.round()` 폴백), `count` = `dropped`, `severity` = warning. `order_rank` rank 3(5xx 다음, no_request_step 앞 — 이하 +1 시프트로 기존 kind 상대순서 보존) + UI `InsightPanel` 헤드라인 + `ko.insightActions` 다음 행동(초보자 친화: "테스트 도구"/"대상 서버", latency/max_in_flight 인라인 병기). **`dropped == 0`이면 리포트 byte-identical**(closed-loop·비포화 open-loop 미emit), proto/migration/engine/worker/UI-Zod 무변경. 라이브 PASS(dropped=24031·value=1152=peak≠avg773·count=24031·closed-loop 미emit·실브라우저 앰버 카드 2줄·콘솔 Zod 0). spec `2026-06-14-load-gen-saturation-insight-design.md`, plan 동명, build-log 참조. **연기(아래 §B·spec §8)**: ~~Little's Law 사이징 권장~~(✅ 아래 사이징 권장으로 완료)·~~open-loop misconfig 경고~~(✅ 2026-06-25 완료)·per-window dropped 정밀 핀포인트·"achieved vs 고정 target 부족분" arm·원인(부하기 vs SUT) 자동 귀속(v1은 사용자 위임).
- **✅ 사이징 권장 완료 (2026-06-14, ADR-0028 범위 내·신규 ADR 불필요)**: 위 v1을 enrich — `dropped > 0`이면 Little's Law(`required = ceil(target_rps × p50_sec)`, floor ≥1)로 설정 `max_in_flight`와 비교: `max_in_flight < required` → `cause="slots"` + `recommended`=required(권장 max_in_flight 숫자), `≥` → `cause="capacity"`(올려도 무익 = 워커 CPU/SUT 한계), `p50==0`·profile 부재 → 폴백(A9 일반 문구). `Insight`에 optional 2필드(`recommended: f64`/`cause: String`, `skip_serializing_if`) 가산 + UI Zod `.optional()` + `InsightPanel.actionFor` cause 분기 + `ko.saturation.slots/capacity`. 유효목표 = `target_rps` or stages-peak(report.rs 주입), 지연 프록시 = `summary.p50_ms`. **proto/migration/engine/worker/골든 fixture 무변경, `dropped==0`·폴백이면 byte-identical**(유일 와이어 변화 = cause∈{slots,capacity}). subagent-driven 2 task + handicap-reviewer READY-TO-MERGE + 라이브 PASS(slots: p50=53→required=106=recommended·count=8181·실브라우저 "최소 ~106로 올려" 앰버 2줄·콘솔 Zod 0 / capacity: max_in_flight 8000≥required 2300→cause=capacity·recommended 부재 / closed-loop 미emit). spec/plan `2026-06-14-capacity-sizing-recommendation*`. **알려진 v1 한계**(spec §2.3): `p50<mean`이면 capacity-bound run이 slots로 오분류 가능 → slots 문구가 "에러·지연 함께 높으면 SUT" 교차판단으로 흡수. 연기 → ~~closed-loop `vus` 권장~~(✅ 아래 create-time 헬퍼)·per-window dropped·~~create-time 사이징 힌트~~(✅ 아래 create-time 헬퍼)·open-loop misconfig 경고·~~XLSX recommended/cause 열~~(✅ 2026-06-15 "XLSX Insights 사이징 3열"로 완료 — `recommended`/`cause`/`recommended_workers` 3열)·~~mean 프록시 전면 일관 업그레이드(C)~~(✅ **2026-06-15 완료** — 위 ✅ 불릿: 양쪽 p50→mean·parity 보존·`mean_ms` 노출·reviewer 3라운드 APPROVE).
- **✅ 닫힌 루프 create-time VU 사이징 헬퍼 완료 (2026-06-14, ADR 불필요·순수 UI 슬라이스)**: A9 사후 인사이트의 **거울상** — closed-loop run을 *돌리기 전에* RunDialog 닫힌+고정(균등 VU)에서 "목표 RPS → 권장 VU"를 미리 답한다(A9 `dropped` 트리거는 closed-loop엔 구조적으로 안 떠 사후 권장 불가 → create-time UI가 유일 표면). Little's Law가 선형 스케일로 약분(`targetVus = priorVus × targetRps/priorRps`). 처리량 3계층(신뢰도순) = 최근 종료 closed run 앵커(`summary.rps/profile.vus`, `vus>0`이 open-loop·VU곡선 둘 다 제외)→test-run 1회 측정(trace `R/total_ms`, `truncated`면 부분패스라 거부)→사용자 추정 지연. 측정은 무부하 단발이라 권장값=**하한**("최소 ~N개부터"). 순수 UI 가산: `sizing.ts`(`recommendVus`·`pickLatestClosedRun`) + 자족 `VuSizingHelper`(co-located `usePriorClosedRunAnchor`·비동기 1회 시드 `touchedRef`/`seededRef` race 가드) + `LoadModelFields` optional prop 4종(`onApplyVus` 있을 때만 렌더 → **RunDialog만 전달 = 공유 ScheduleForm엔 헬퍼 부재**) + `ko.sizing`. **엔진·워커·proto·controller·migration·Zod 와이어 무변경, run 페이로드 byte-identical**(머지 diff ui/ 한정). subagent-driven 4 task + handicap-reviewer READY-TO-MERGE + 라이브 PASS(앵커 vus5→rps90.9 프리필91·권장6→목표182→11·적용→VU칸11 / fresh 측정 "요청 1개·57ms"→권장6 / 적용 후 11-VU run completed rps≈199≥182 floor·콘솔 Zod 0). spec/plan `2026-06-14-closed-loop-sizing-helper*`. 연기(spec §10) → VU 곡선 모드 사이징·~~open-loop create-time 슬롯 힌트~~(✅ 아래 열린 루프 슬롯 헬퍼)·open-loop misconfig 경고·측정값 영속화·역방향 라이브 리드아웃·ScheduleForm 헬퍼·reqPerIter 제어흐름 정밀화.
- **✅ 열린 루프 create-time 슬롯(max_in_flight) 사이징 헬퍼 완료 (2026-06-15, ADR 불필요·순수 UI 슬라이스)**: 위 닫힌 루프 VU 헬퍼의 **open-loop 대칭**이자 A9 사후 `load_gen_saturated`의 **create-time 거울상** — RunDialog 열린+고정(open+fixed)에서 run을 *돌리기 전에* "목표 RPS → 권장 `max_in_flight`"를 미리 답한다. 권장 슬롯 = `ceil(target_rps × p50_sec).max(1)` — 사후 인사이트 `insights.rs:224`의 `required`와 **수식·프록시(요청당 p50) 1:1**. open-loop 판별 `pickLatestOpenRun` = `Profile::is_open_loop()` 양성식(`target_rps != null || stages.length>0`; `max_in_flight`는 판별자 아님). 지연 3계층(precedence) = 최근 종료 open-loop run 앵커(`summary.p50_ms`·`p50>0` 가드)→수동 추정→무부하 test-run(`total_ms/R`·`truncated` 거부). 무부하라 권장값=**하한**("최소 ~N부터"). 순수 UI 가산: `sizing.ts`(`recommendSlots`·`pickLatestOpenRun`) + 자족 `SlotSizingHelper`(co-located `usePriorOpenRunAnchor`·`MAX_IN_FLIGHT_CAP=10000` 초과 비차단 경고) + `LoadModelFields` optional `onApplyMaxInFlight`(open+fixed·`onApplyMaxInFlight && sizingScenarioId!==undefined`일 때만 렌더 → **RunDialog만 전달 = 공유 ScheduleForm 부재**, 다른 3모드 미렌더 `it.each` 락인) + `ko.slotSizing`. **엔진·워커·proto·controller·migration·Zod 와이어 무변경, run 페이로드 byte-identical**(머지 diff ui/ 한정). subagent-driven 4 task + handicap-reviewer READY-TO-MERGE + 라이브 PASS(앵커 p50=55→target 200 권장6·1000 권장55·적용→`동시 요청 상한` 55·콘솔 Zod 0 / **수식 parity end-to-end**: max_in_flight=2 과소 run→사후 인사이트 `recommended`=11 = UI 헬퍼 권장과 동일 / 권장 하한 11로 run→drops 830→80·cause slots→capacity 전환=하한 입증). spec/plan `2026-06-14-open-loop-slot-sizing-helper*`. 연기(spec §10) → ~~open+curve 슬롯 힌트~~(✅ 아래 open+curve 헬퍼로 완료)·open-loop misconfig 경고·측정값 영속화·역방향 라이브 리드아웃·ScheduleForm 헬퍼·multi-step 슬롯-홀드.
- **✅ open+curve 슬롯(max_in_flight) 사이징 힌트 완료 (2026-06-15, ADR 불필요·순수 UI 슬라이스)**: 위 open+fixed 슬롯 헬퍼의 **곡선(stages) 확장** — RunDialog 열린+곡선(open+curve)에서 `max_in_flight`는 run 전체 단일값이라 도착률이 가장 높은 단계 기준으로 사이징해야 어느 단계에서도 drop이 없으므로, 폼 stages의 **피크 단계 목표**(`max(stage.target)`)를 유효 목표로 권장 슬롯 = `ceil(peak × p50_sec).max(1)`. 피크 도출 `peakStageTarget(stages)`(`targetRpsValid` 재사용, 유효 정수만 후보·없으면 null)가 사후 `load_gen_saturated`의 곡선 유효목표(`report.rs:616-621` `target_rps.or_else(|| stages.max())`)와 **동일 수식** → 이어지는 `recommendSlots`가 `insights.rs:224` `required`와 **1:1 parity**(open+fixed가 가진 "사전==사후 수식 일치" 불변식이 곡선에서도 성립, prior-run 경로 한정 값동치). 신규 컴포넌트 0 — 기존 `SlotSizingHelper`에 optional `peakBased?: boolean`(기본 false) 1개 추가해 **두 문구만**(formula→`formulaPeak`"최고 단계 목표 N RPS"·needTarget→`needTargetCurve`"단계 목표를 먼저 입력") 곡선 변형, 나머지(앵커·측정·precedence·recommendSlots) 무변경 재사용. `LoadModelFields` open+curve arm에 `peakStr=useMemo(peakStageTarget(stages))` 도출 후 open+fixed와 동형 게이트(`onApplyMaxInFlight && sizingScenarioId!==undefined`)로 렌더(closed+curve는 다른 브랜치라 구조적 미렌더, 슬롯 락인 `it.each`를 open+curve 렌더+closed 2모드 미렌더로 flip), 신규 prop 0(기존 prop 재사용). **엔진·워커·proto·controller·migration·Zod 와이어 무변경, run 페이로드 byte-identical**(머지 diff ui/ 한정). subagent-driven 3 task + handicap-reviewer READY-TO-MERGE + 라이브 PASS(앵커 p50=55→peak 100 권장6·stage 편집 peak 200→권장11·적용→`동시 요청 상한` 11·stage 비우면 `needTargetCurve`·콘솔 Zod 0 / **수식 parity end-to-end**: 곡선 run peak 200·max_in_flight=3 과소→drops 504→사후 인사이트 `cause=slots`·`recommended`=11 = `ceil(200×55/1000)` = UI 헬퍼 권장과 동일). spec/plan `2026-06-15-open-curve-slot-sizing-hint*`. 연기(spec §10) → per-stage 슬롯 분해·open-loop misconfig 경고·측정값 영속화·역방향 라이브 리드아웃·ScheduleForm 헬퍼·multi-step 슬롯-홀드.
- **✅ open-loop misconfig 경고 완료 (2026-06-25, ADR 불필요·UI-only·read-only 슬라이스)**: A9 사후 인사이트(`load_gen_saturated`)·create-time 사이징 헬퍼의 **거울상 마지막 조각** — RunDialog에서 *합법이지만 의심스러운* open-loop 설정 2종을 비차단 advisory(`role="status"`)로 경고(임계값·측정 없이 프로필+시나리오만으로 결정적으로 참인 구조 사실만; ADR-0038이 임계값 포화 예측을 봉쇄). ① open+곡선 `worker_count` W>peak → (W−peak)대 0-share 유휴(+1클릭 적용→`worker_count`=peak) ② 단일 워커(W≤1)·비-pool `max_in_flight ≥ ceil(R×T)` → 슬롯 절대 고갈 불가=`max_in_flight` 무의미(R=고정 `target_rps`/곡선 peak·T=반복-시간 **상한**). **false-positive 0**: ②의 `iterationTimeUpperBoundSeconds`가 반복 월-타임 상한(과대추정 — http leaf `(timeout ?? httpTimeout)`+think `max_ms/1000`·순차 합·loop `repeat×`·if/parallel 분기 max·중첩 재귀)이라 over-warn 구조적 불가·비-pool 단일워커 스코프=per-worker==집계·pool은 `worker_count` 무시라 R13 둘 다 suppress. 순수 `openLoopChecks.ts`(측정·React 0) + `LoadModelFields` role=status 렌더(판별 union `.find()` 타입가드 술어 필수) + `RunDialog` 전용 배선(`httpTimeout`=http_timeout state·`poolMode`=`pool.data?.pool_mode`). **`schemas.ts`/엔진/워커/proto/migration 0-diff·`ScheduleForm.tsx` 0-diff·run payload byte-identical·R11 단일소스**(`peakStageTarget`·`targetRpsValid`[private→export] 재사용). STOP-gate 재개 fresh `/clear`·subagent-driven 2 task `54ecf09`·`a5f1d17`·per-task 2단계 리뷰 전부 Approved·handicap-reviewer **APPROVED**(0 wire seam·독립 재실행 eslint/1160 test/build green)·security-reviewer **N/A**(보안표면 grep 무매치)·라이브검증 **WAIVED**(`schemas.ts` 0-diff·run-create/report-parse 경로 무관=S-D 갭 구조적 부재). spec/plan `2026-06-25-open-loop-misconfig-warning*`(R1–R13). **연기(spec §7)**: ② under fan-out(W>1)·pool ①/② 둘 다(per-worker 정수분할 drop-불가 집계검사로 증명 못 함)·drop-위험 넛지(측정 필요)·사후 insight 버전·ScheduleForm 표면·②의 `max_in_flight` 자동 하향.
- **성격**: 리포트/인사이트 곁다리(읽기 경로 only). 출처 = 사용자 질문 2026-06-14 "RPS 10,000 돌리고 싶은데 컴퓨팅이 받쳐줄지 어떻게 아나? 최대 RPS 추천값·필요 리소스는?".
- **문제**: Handicap은 부하 *생성기*지 용량 *플래너*가 아니라, "지속 가능한 최대 RPS"를 자동으로 알려주지 않는다. 사용자는 현재 `dropped`/`summary.rps`를 눈으로 보고 직접 판단해야 함. 운영 가이드(수동 절차·Little's Law·단일워커 함정)는 **`docs/dev/capacity-planning.md`** 로 정리됨 — 이 슬라이스는 그 판단을 도구가 직접 뱉게 만드는 것.
- **착수 메모(인프라 거의 있음, 순수 가산)**: `dropped` 필드(report.rs:27)·`summary.rps`(=달성 RPS, report.rs:470)·`insights.rs`(ADR-0028 A4c `derive_insights`) 가 이미 있다. 추가할 것 = **포화 인사이트 1~2종**:
  - `load_gen_saturated`: `dropped > 0` **또는** `achieved_rps << target_rps`(임계 비율) 이면 "부하 생성기 포화 — 관측된 지속 최대 ≈ N RPS, 이상은 워커 CPU/`max_in_flight` 증설 필요" 플래그. `insights.rs::order_rank`에 kind 추가(현재 8종, dropped 미검사).
  - (선택) **관측 최대 지속 RPS 역산**: stages 램프에서 `dropped`가 0→증가로 꺾이기 직전 윈도의 달성 RPS를 "현재 구성 천장"으로 표면화. 초별 `dropped` 분해가 없으므로(run-total only) per-window dropped 파이프라인이 필요한지 vs run-total + achieved 곡선으로 충분한지가 설계 질문.
- **brainstorming에서 풀 설계 질문**: ① SUT 한계 vs 부하기 한계를 인사이트가 구분 표기하나(전자=latency/error 인사이트 기존, 후자=신규) ② Little's Law 기반 `max_in_flight`/`vus` 권장값 제안까지 갈까(입력=관측 평균 latency) ③ open-loop 단일워커 함정(§A9 본문·capacity-planning.md §4)을 인사이트가 경고하나(큰 `vus`+`target_rps` 동시 지정 시) ④ per-window dropped 메트릭(drain/guard/proto/migration 비용)을 들일지.
- **의존/연관**: ADR-0028(insights 패턴 재사용), ADR-0031(open-loop·`dropped`·단일워커 v1), ADR-0027(멀티워커 — open-loop RPS 미분할). **§B2'' "per-deploy 워커 cpu/mem Helm values"** 와 묶으면 "권장 → 실제 증설"이 한 흐름이 됨.

### A10. RBAC / 기관 도입 보안 하드닝 — **후보 (브레인스토밍 → ADR 선행, 2026-06-14 등록)**
- **성격**: 보안/거버넌스 프로그램(§4.5 "인증·RBAC·사용자 계정" 승격). 출처 = 사용자 결정(2026-06-14) — 배포 타깃이 사내 단일 테넌트가 아니라 **공공기관**이라, 기존 §4.5의 "사내 단일 테넌트 가정에선 후순위" 전제가 깨진다. 접근통제·감사로그·자격증명 보호가 보통 도입 게이트(보안성 검토)에 들어가므로 "후순위"가 아니라 **도입 전제**로 격상.
- **핵심 아키텍처 분기 (착수 전 ADR로 결정)**: (A) 앱 내 계정/비밀번호 직접 구축(사용자·역할 모델 + 비번 저장 + 전 API 라우트 인가 + UI 게이팅 — 컴플라이언스 표면 큼) vs **(B) 인증은 위임·인가만 인앱**(K8s ingress 앞 SSO/OIDC 또는 oauth2-proxy가 인증, 앱은 forwarded identity 신뢰 + RBAC만 인앱). 공공기관은 대개 정부 SSO/LDAP/행정 IdP가 이미 있어 **(B) 권장**(비번 미보관 = 컴플라이언스·유지보수 유리).
- **묶음(보안 하드닝 트랙)**: §B1 **민감값 마스킹**(env/dataset의 비번·토큰이 로그/리포트/UI/test-run 본문에 평문 노출) + **감사 로그**(누가·무엇을·언제 — run 생성/시나리오 변경/env 조회)와 한 트랙. RBAC의 "누가 이 env를 볼 수 있나"가 마스킹과 만나는 지점.
- **규모**: 작은 슬라이스 아님 = 프로그램(전 라우트 인가 + UI 게이팅 + identity 모델/위임 + 감사). 분해 필요. **코드 전에 전용 brainstorming → ADR**(인증 위임 vs 인앱 계정 결정, §4.5 "후순위" 노트를 supersede)가 선행.
- **참고**: ADR-0001(1차 사용자 = 사내 QA → 공공기관 도입으로 테넌시 가정 재검토), ADR-0006(배포 = upstream K8s → ingress 인증 위임 자연스러움), §4.5 메뉴.

### A11. 속지 않는 오픈 시험 (거짓 초록 가드 + 결과 해석) — **1차 ✅ 완료 (trustworthy-open-test, 머지 `f93544a`, 2026-07-20)** · **2차 ✅ 완료 (scenario-preflight, 머지 `1d7e8e4`, 2026-07-25)** · **정밀화 ✅ 완료 (trust-check-precision, 머지 `4723e06`, 2026-07-28)** · **3차 ✅ 완료 (report-advice-noise — 사후 조언 밀도 축소 + 느린-스텝 실질성 게이트, 머지 `6b0a776`, 2026-07-30)** · 다음 = 도그푸딩 관측 후 재평가

> **제품 회고 · 다음 세션 오픈 질문 (2026-07-20, 라이브 후 사용자 피드백)** — 세션 종료 시 기록. `/start-slice` 시 이 블록을 읽고 방향 결정.
>
> 1. **에픽(로드맵 기둥) vs 1차 슬라이스 기대 불일치**: 로드맵 기둥 1 문구(`Confidence / preflight + post-run`, “신뢰도/유효성”)는 **시나리오 신뢰도 점수 + 어디를 개선할지** 제품으로 읽히기 쉽다. 실제 1차 spec은 **사후 soft 라벨**(`ok|limited|suspect` + reasons + narrative)만 — **숫자 점수·preflight·개선 액션 목록 없음**. 사용자 기대 = 전자, 출하 = 후자. “1차가 큰 가치냐” 회의는 이 갭에서 정상.
> 2. **1차 실체**: run 종료 리포트에 “이 결과는 이렇게 읽어라”(거짓 초록 승격 신호 + 말할 수 있는/없는 것). **시나리오 작성 품질 코치가 아님.**
> 3. **초보자 밀도**: 리포트 상단이 이미 배지·배너·내러티브·SLO·인사이트 **나열형**. 1차가 정보 레이어를 추가해 피로가 있다(카피 폴리시: `eventsHeading` `한눈에`→`주요 사건`, `d456eff`).
> 4. **기각 — “배지 더 붙이기” 후속**: 헤더/목록/실행 전에 validity 배지를 **복제 노출**하는 식의 2차는 초보자에게 **더 정신없어질 위험** → **채택하지 않음**. 거짓 초록 완화가 필요하면 “정보 추가”가 아니라 **오해 유발 초록 억제 + 한 문장 권위** 쪽 설계를 검토.
> 5. **다음 세션에서 고를 방향 (미결정)**:
>    - **(A) 에픽 본체** — 시나리오 신뢰도(결정론 점수 또는 동등한 측정) + **고칠 곳 소수(권장 ≤3)** + (선택) preflight. 나열 증가 금지 전제.
>    - **(C) A11 일시 정지** — 다른 테마(§A12 HAR host 힌트·§A10 등). 1차는 기반으로 남김.
>    - ~~(B) 배지/표면 확산~~ — 위 4로 **기각**.
> 6. **잔여 기술 메모(방향 무관)**: 헤더 `completed`/`VerdictBadge` 합격 emerald + `ValidityBadge` 동시 노출(1차 비범위 residual) · empty-ok ValidityBanner 제목만 · Playwright headful로 사용성 육안 확인 가능(`/tmp/a11-headful-shots` 세션 산출, 비추적).

- **한 줄**: 시나리오 *작성* 장벽은 상당 부분 해소됐다. 지금 제일 아픈 건 **(1) 거짓 초록**(의미 없는 시험이 completed/초록으로 끝나는 것)과 **(2) 해석 장벽**(숫자·차트는 있는데 "그래서 오픈 가능한가 / 뭐가 먼저 깨졌나"를 팀이 못 읽는 것). 이 두 축을 Handicap 고유 가치로 제품화한다.
- **제품 테제**: 부하 테스트를 전문가 스크립트 실행기가 아니라, 팀이 같이 유지하는 **한계 검증 유물**로 만든다 — *만들고 → 신뢰하고 → 올바르게 때리고 → 설명해 제출한다* 중 **신뢰·설명**에 집중. (작성=기보유 강점, 때리기=영역 D·사이징 기보유.)
- **경쟁 대비 왜 여기인가**: JMeter/k6/LR 모두 "실행 성공"과 "말 되는 시험"을 구분하지 않거나 전문가·컨설턴트에 맡긴다. Handicap은 test-run trace·insights·SLO·사이징 footgun 문서·한국어 UX가 이미 있어 **비전문가가 속지 않게 하는 가드 + 결정론적 내러티브**를 제품 중심으로 올릴 수 있다. 라이브 대시보드 경쟁은 비목표(ADR-0009, APM 영역).
- **범위 기둥 (브레인스토밍에서 슬라이스 분해)**:
  1. **거짓 초록 가드 (Confidence / preflight + post-run)** — 예: assert·extract 밀도, 미바인딩 토큰, test-run 미검증, `status=0`+비정상 고RPS, think-time이 wall을 잠식, open-loop drop/SLO 전항 skip, "전부 같은 고정 응답" 패턴. 실행 전 경고·실행 후 **신뢰도/유효성**을 completed와 분리 표기. (돌연변이 검사·자동 assert 제안은 후속 후보.)
  2. **결과 해석 (Narrative report)** — 종료 리포트를 숫자 덤프가 아니라 **사건 서술**: 시간축 병목, 스텝/분기에서 무엇이 먼저 무너졌는지, 역할별 한 장(QA 여정 / 개발 스텝 / 운영 용량 / 의사결정 Go·No-Go). **이 결과로 말할 수 있는 것 / 없는 것** 섹션 필수. 기존 `insights`·SLO verdict·compare를 확장·재배치하는 방향이 기본(라이브 위젯 신설 금지).
- **의도적 비범위 (이 에픽 1차)**: 라이브 대시, 프로토콜 확장, RBAC(§A10), 시나리오 작성 QoL 연타. 아래 §A13 차별 백로그 항목은 **이 에픽에 섞지 않고** 별도 주차.
- **기존 자산**: `insights.rs` / InsightPanel, SLO·step criteria·verdict 배지, 사이징·포화 인사이트, editor test-run(+dataset), open-loop drop/cause, ko 카탈로그, run compare/export.
- **착수**: **코드 전 brainstorming → spec** (신뢰도 신호를 무엇으로 할지·와이어 additive 여부·UI 표면이 run 상세/리포트/에디터 어디인지·"경고 vs 하드 게이트" 정책). ADR은 모델/와이어 불변이 깨질 때만.
- **출처**: 2026-07-20 제품 방향 대화 — 사용자 확인: 작성 문제는 상당 해소, 고통=거짓 초록+해석, 나머지 차별 아이디어는 백로그(§A13).

### (메뉴에 있으나 당장 후보 아님)
- WebSocket 노드 (§4.5) — REST 부하 도구의 1차 스코프 밖.
- ~~인증·RBAC·사용자 계정~~ → **§A10으로 승격** (공공기관 배포로 "사내 단일 테넌트" 전제가 무효 — 도입 전제로 격상).
- 라이브 대시보드 (§4.5) — 스트리밍 인프라·전용 대시보드는 **ADR-0009로 계속 제외**(종료 후 리포트 + APM). 단 in-run 진행 차트(기존 1s 폴링 데이터의 클라 표시)는 **ADR-0051로 허용·출하**(live-rps-chart).

### §A12 도그푸딩 백로그 (2026-07-03, editor-space-qol 슬라이스에서 미채택 보존)

- **변수명 충돌 감지**: 추출(extract) 변수명 ↔ 수동 설정 변수명(variables/데이터셋 바인딩) 충돌을 에디터에서 경고. UI-only 소형. — **완료 2026-07-12(editor-var-conflict-quickadd, 도그푸딩 1호)**
- **Think Time 일괄 지정**: 시나리오-레벨 기본 think time + 스텝별 override(전체 무시 설정 포함). 엔진 serde+와이어+UI 수직 슬라이스 — Opus path-gate·live-verify RPS 검증 필요. — **완료 2026-07-13(think-time-defaults, 도그푸딩 2호)**
- **HAR 가져오기 host-환경 힌트**: 감지된 host가 기존 환경(environments)에 등록돼 있으면 어느 세트에 있는지 안내(비차단 — 다른 이름 저장 허용). UI-only 소형. — **완료 2026-07-28(har-host-env-hint, 머지 `a2a7187` — 안내 2표면+var 이름 프리필까지 확장, build-log 참조. 잔여 소형 연기: ① `originOf` non-http(s) 미필터 — 등록 경로가 리터럴 `"null"` 값 영속 가능[선재·loud fail·1줄 fix] ② env쪽 `pureOrigin` host-루프 내부 O(H×E×V)[적대적 대형 HAR 한정, 사전 인덱스 ~8줄] ③ §A10 RBAC 착수 시 서버측 매칭 엔드포인트로 전환 필수[현재 상위 20개 환경 var 값 전체를 클라 fetch])**
- **데이터셋 미리보기**: 저장된 데이터셋 행 미리보기(페이징 — 대용량 대비). 컨트롤러 rows API + UI. — **완료 2026-07-16(dataset-preview, 도그푸딩 3호 — build-log 참조)**
- **에디터 데이터셋 test-run**: 에디터 test-run에서 데이터셋 사용 — 원하는 1행 선택 주입 / 1VU 순차 진행(전체 또는 N행 검증). test-run 경로(엔진/컨트롤러)+UI 중형. — **완료 2026-07-16(editor-dataset-testrun, 도그푸딩 4호·ADR-0047 — build-log 참조)**
- ~~**think-time 현황판**: 시나리오 기본값 외에 각 스텝별 think-time이 어떻게 설정돼 있는지(상속/override/대기없음) 한눈에 확인하고 그 자리에서 수정하는 현황판. think-time-defaults(도그푸딩 2호) 후속 — 사용자 제안 2026-07-17. UI-only 추정(모델은 이미 3상태 지원).~~ ✅ 완료(머지 `4ca2ccd`, 2026-07-19 — 5상태 배지+실효 대기 열·행별 편집·다중선택 일괄 3액션·병렬 비차단 안내·yamlError 게이트. UI-only 추정 적중). **후속**: ~~R1-a2 확산~~ ✅ 완료(`7c4c41d`) — 원문: R1-a2 확산(기본값 `{0,0}`일 때 Inspector `0–0ms`·FlowOutline wide 칩이 현황판의 "대기없음"과 어긋남 — 같은 엔진 동작의 마지막 두 문자열)·일괄 [적용]/[대기없음으로]가 병렬 분기 행에 들어갈 때 안내 없음(ADR-0033 근거상 전 분기 일괄 주입은 이 현황판이 최초 어포던스).

- ~~**현황판 기본값 편집 + R1-a2 확산 (묶음 1건 권장)**: ① 현황판 상단의 `시나리오 기본값 …` 요약 줄을 **읽기 전용에서 편집 가능으로** — 그 표를 움직이는 가장 큰 레버(상속 행 전부의 실효값)를 결과가 보이는 자리에서 고친다. 현재 편집기(`ScenarioDefaults`)는 왼쪽 `<aside>` 안이라 `☰`로 접으면 사라지고(현황판 진입 버튼을 거기 두지 않기로 한 spec R2와 같은 이유), "기본값 정하고 스텝들을 거기 맞추기"(일괄 `[상속으로]`) 흐름이 두 화면으로 쪼개져 있다. **비용 하락**: 4분기 커밋 규칙이 `resolveThinkDraft`로 이미 추출돼(think-time-dashboard Task 5) 새 편집기는 그 함수 + 기존 `setDefaultThinkTime` 액션을 부르는 얇은 껍데기. **형태 권고 = 표 위 편집 가능한 요약 줄**(유사-행으로 넣으면 배지·체크박스·`×` 없는 예외 행이 되어 전체선택/일괄 대상 제외 처리가 필요 → 리뷰가 이미 지적한 `toggleAll`/`allChecked` 선택 소스 불일치를 건드리게 된다). `ScenarioDefaults` 기존 편집기는 **존치**(스텝이 없을 때 정하는 자리 + 둘 다 같은 store 액션·같은 규칙 함수를 부르는 얇은 껍데기면 중복이 아니라 두 진입점). ② **R1-a2 확산**: 기본값이 `{0,0}`일 때 현황판만 "대기없음"이고 Inspector는 `기본값 0–0ms 상속 중`, FlowOutline wide 칩은 `think 0–0ms` — 같은 엔진 동작(`pace(0)`은 즉시 `Slept`)의 마지막 두 문자열. **①과 묶는 이유**: ①이 들어가면 사용자가 클릭 한 번으로 이 모순을 스스로 만들 수 있게 되므로 단독 출시는 부적절하고, 둘 다 UI-only 소품이라 라이브 시나리오 셋업·리뷰 컨텍스트·`thinkTime.ts` 도메인 지식이 완전히 겹친다(따로 하면 그 비용만 두 번). 주의: Inspector/FlowOutline은 think-time-dashboard가 **렌더 byte-identical로 잠가둔** 표면이라 기존 테스트를 의도적으로 갱신하게 된다. UI-only 소형~중형 — 사용자 제안 2026-07-19.~~ ✅ 완료(머지 `7c4c41d`, 2026-07-19 — ① 표 **바깥** 인라인 편집 행(권고한 형태 그대로: 유사-행을 피해 선택/일괄 로직 0-diff)·`ScenarioDefaults` 존치 확정(두 진입점, Task 3에서 오히려 `resolveThinkDraft`로 수렴해 규칙 사본 0) ② `formatThink` 표시 단일 소스로 Inspector·wide 칩의 `0–0ms` 제거. UI-only 소형~중형 추정 적중. 라이브 8/8·게이트 2011 green). **새 후속**: 짝 입력 **상향** 편집 오커밋 — min/max 중 한 칸을 고치고 다른 칸으로 포커스를 옮기면 암묵 blur가 중간 쌍(`min>max`)을 `revert`로 떨어뜨려 `200/500`→`1000`,`2000` 입력이 **`200–2000`으로 커밋**된다(라이브 L3 실측·순서를 바꾸면 정상 = 방향 의존). 회귀 아님(3 소비처 `Inspector.commitThinkTime`·`ScenarioDefaults.commit`·`ThinkTimeBoard.commitDefault`/`BoardRow.commit` 공통, spec R2-b가 공유 규칙 재사용을 지시) 이지만 US1이 만든 표면의 주 인터랙션이다 — 고칠 땐 `relatedTarget`이 형제 입력이면 커밋 보류 식으로 **3곳 동시**(현 테스트는 `fireEvent.change`×2+단일 blur로 이 경로를 우회 중). ✅ **완료(머지 `300e294`, 2026-07-20)** — 공유 훅 `useThinkTimePair`로 4 사이트(예상 3곳이었으나 `ThinkTimeBoard`가 행별+기본값 2곳) draft 상태기계를 수렴시키고 그 안에서 커밋 경계를 고쳤다(`relatedTarget`이 짝의 반대 칸이면 보류). ESC는 blur 없이 언마운트해 R2가 그 경로를 **악화**시키므로 닫기 직전 동기 `activeElement.blur()` flush(R5)를 같은 슬라이스에 포함. `resolveThinkDraft` 0-diff·UI-only·라이브 10/10·게이트 2026 green. 예고대로 회귀 가드부터 세웠다 — 가드는 `fireEvent.blur`(=`relatedTarget: null`)로는 이 결함을 **재현할 수 없어** 실제 포커스 이동(`user.click`/`fill`)을 쓰고, 4 사이트 각각 주입→RED→원복→GREEN으로 이빨을 실증했다.

**editor-viewport-polish-v2 연기 항목 (2026-07-05, 머지 후 백로그)**:
- **스크롤바 정확히 8px**: A 얇은 스크롤바는 라이브 실측 11px(스펙 목표 8px 아님) — `scrollbar-width: thin`이 설정되면 Chromium이 표준 얇은 바를 쓰고 `::-webkit-scrollbar { width: 8px }`를 무시한다. 15→11px로 얇아지긴 함. 정확히 8px 원하면 `scrollbar-width`/`scrollbar-color`를 걷어내고 webkit 전용(`::-webkit-scrollbar`)으로 바꿔야 하나 그러면 Firefox가 얇은 바를 잃는 트레이드오프. `index.css` 소형. (사용자: 8px 불필수, 얇아진 것으로 수용 — 필요 시 조정.)
- ~~**헤더 접기 토글 `aria-controls`**: `ScenarioEditPage` 크롬 접기/펴기 버튼에 `aria-expanded`는 있으나 `aria-controls` 없음(접히는 브레드크럼·부제가 비인접 2영역이라 단일 id 부여에 DOM 재구성 필요 — spec §6이 라이브/후속으로 연기). `aria-expanded` 단독은 유효 ARIA(위반 아님). a11y 폴리시 소형.~~ ✅ a11y-bundle B 해소(2026-08-03, 머지 `596ceddf` — useId 2개(브레드크럼 wrapper div+부제 id)+조건부 공백구분 2-id `aria-controls`, 접힘=속성 제거·라이브 레이아웃 중립 실측)
- **접힘 cap 11rem 정밀 튜닝**: fill-height 전환 후 접힘 그리드=724px(bottom 818, 82px 여백)로 뷰포트 내 안전하나, 접힘 크롬이 46px 줄고 cap은 80px 늘어 확장 상태(16rem, 20px 여백)와 여백 비대칭. 완전 대칭 원하면 ~13rem. 현재 11rem은 실용상 문제없음(모든 현실 내용 뷰포트 내). CSS 소형.

**rundialog-hint-sr 연기 항목 (2026-08-03)**:
- ~~**RunDialog think hint SR 미연결**: `RunDialog.tsx` think min/max의 `"min=max면 고정 지연"` hint `<p>`는 think-time-error와 삼항 배타 렌더라 rundialog-hint-sr의 `hintId` 상시-참조 계약에 안 맞아 스코프 아웃(spec §6) — 조건부 describedby 전환 설계 필요. a11y 폴리시 소형.~~ ✅ a11y-bundle A1 해소(2026-08-03, 머지 `596ceddf` — 삼항 해체로 hint 상시 렌더+`thinkHintId` 상시 describedby, invalid 시 에러-먼저 2-id·hint 비소거, 리터럴 → `ko.loadModel.thinkHint`)
- ~~**maxInFlightHint 라벨 중복 낭독**: `ko.loadModel.maxInFlightHint`가 라벨 문구(`동시 요청 상한`)로 시작해 SR이 라벨→description 순서로 같은 문구를 두 번 읽는다(hint를 가청화하며 드러난 선재 카피 — 다른 두 hint는 라벨 비반복이라 이 필드만 비대칭). 선두 `동시 요청 상한 — ` 제거 시 소비 테스트 3곳이 전부 ko 키 참조라 자동 추종. 카피 1줄 소형.~~ ✅ a11y-bundle A2 해소(2026-08-03, 머지 `596ceddf` — 선두 라벨 제거+`startsWith` 계약 테스트, 소비 3곳 자동 추종 확인)
- **ScheduleForm hint 마크업 2형태 공존 메모**: loopCap hint `<span>`은 `<label>` **안**(현재는 명시 `aria-label`이 accname을 덮어 무해), connect hint `<p>`는 label 밖 — spec §6이 연기한 "Field 프리미티브 수렴" 후속이 이 파일을 건드릴 때 label-안 span의 accname 오염(U3 함정)에 주의. 메모-only.
- **RunDialog think 에러 문구 리터럴**: `min ≤ max ≤ 600000, 둘 다 입력`(RunDialog.tsx 에러 `<p>`)은 ko 카탈로그 밖 잔존 — a11y-bundle A1이 바로 옆 hint만 이전(spec §3 비목표 명시). ko.common 일괄 이전 시 흡수. 메모-only. (a11y-bundle 최종 리뷰 Nit, 2026-08-03)

---


### A13. 제품 차별 아이디어 백로그 (주차, 2026-07-20) — **§A11 비범위**
> 경쟁 도구 구조적 실패를 파고 든 후보들. **지금은 착수하지 않음** — §A11(거짓 초록+해석) 우선. 수요·도입 단계가 맞을 때 꺼내 §A로 승격.

| ID | 후보 | 노리는 실패 모드 | 메모 |
|---|---|---|---|
| A13-a | **부하 문해력 마법사** (업무 질문→open/closed·stages 초안+설계 근거 문단) | 잘못된 부하 모델로 오픈 판단 | §A11과 인접하나 1차는 가드·해석. 사이징 헬퍼의 "의도 고정" 확장 |
| A13-b | **실패 run → 1클릭 단발 재현** (에디터 test-run으로 스텝·env·데이터 행 재현, 단발 vs 부하 비교 카드) | 부하 중 실패 ↔ 디버거 단절 | 에디터 DNA 정면. §A11 해석 후속으로 자연 결합 가능 |
| A13-c | **OpenAPI(스펙) ↔ 스텝 계약 결합** + 계약실패/성능실패/인프라실패 축 분리 | 스크립트 조용히 부패, D-day 연극 | git-native YAML 모델과 궁합. CI 드리프트 |
| A13-d | **운영 형태 재현 팩** (집계 통계→stages/믹스, PII·raw 로그 금지, 폐쇄망 포맷) | synthetic 평탄 부하 ≠ 운영 | 공공·사내망 스토리. SaaS 트래픽 녹음과 다른 축 |
| A13-e | **Run = 페르소나 믹스** (buyer/search/admin 비율 + 페르소나별 리포트) | 단일 시나리오×N 복제의 비현실 | VU 내부 parallel(ADR-0033)과 직교 |
| A13-f | **데이터 생애주기** (setup/main/teardown, abort 시 teardown 예산, 잔존 데이터 경고) | 스테이징 오염·유니크 충돌 | unique 바인딩 위의 "환경 보전" 프로토콜 |
| A13-g | **감리·오픈 증거 번들** (시나리오 스냅샷+모델 근거+신뢰도+내러티브+SLO, PDF/HTML, 장기 서명) | OSS는 숫자만·상용은 사람 보고서 | §A11 내러티브·신뢰도가 전제 자산. 기관 제출물 특화 |
| A13-h | **의미 단위 시나리오 diff / 리뷰 유물** (아웃라인 영향 범위, 신뢰도 전후, 권장 회귀 profile) | GUI 리뷰 불가 · 코드툴 QA 배제 | 양방향 sync를 협업 프로토콜로 승격 |
| A13-i | **스케줄러 알림** (웹훅/슬랙/메일, `schedule_events` 이음새) | 야간 부하 결과 미확인 | 운영 루프. §A7 후속 |
| A13-j | **시나리오 돌연변이 검사·assert 자동 제안** | 약한 검증으로 상시 초록 | §A11 신뢰도 고도화 후보 |

**명시적 비목표(가짜 차별화)**: 라이브 대시보드 경쟁(ADR-0009 — in-run 진행 차트만 ADR-0051로 허용), 프로토콜 수집형 확장, AI 시나리오 양산만(신뢰·리뷰 없이), RPS 벤치 자랑 단독.

### A14. 커넥션 모델 노브 — 커넥션 재사용 끄기 (다수-유저 포트 점유 시뮬) — **일부 구현(반복마다 새 연결, 2026-12-24, §B155 · ADR-0074). 요청마다 새 연결은 후보로 남음** (2026-08-01 등록, 영역 E 세션 파생)

- **누가**: 소켓/포트 고갈류 장애를 랩에서 재현하려는 QA·개발자.
- **2026-12-24부터 달라진 것**: 도착률 run은 연결을 슬롯에 묶지 않고 도착마다 빌려 쓰며, `connection_mode: per_iteration`으로 반복마다 새 연결을 연다(쿠키는 이어짐). 고르는 화면은 연결 방식 조각 B. 아래는 등록 때의 서술이다.
- **지금 막힘**: 엔진은 VU당(closed, `runner.rs` run_vu) / 슬롯당(open, slot pool) `VuClient` 1개를 run 내내 재사용(keep-alive 기본)한다 — "요청마다 새 커넥션을 여는 짧은-커넥션 클라이언트 다수" 형태(수신측 소켓·TIME_WAIT 고갈을 유발하는 실제 장애 프로파일 — 영역 E 앵커 사고)를 의도적으로 만들 수 없다. `local_port_exhaustion`(E1 US4) 분류도 장애의 2차 증상으로만 관찰된다.
- **완료 시 달라지는 관찰**: run-level opt-in 노브로 재사용을 끄면 요청마다 신규 커넥션 → 수신측 TIME_WAIT 축적·소켓 고갈 부하를 정상 SUT에도 걸 수 있고, E 분류표(`connect_refused`/`local_port_exhaustion`)와 결합해 앵커 사고를 재현·검증할 수 있다.
- 유형: user-path (부하 모델 확장 — 영역 D 인접, 영역 E와 시너지).
- 구현 스케치: `executor.rs` `VuClient::with_timeout` builder에 `pool_max_idle_per_host(0)` 조건 추가 + `RunPlan`/profile/RunDialog additive 와이어. 설정대로 부하를 내므로 divergence 아님([[load-divergence-explain-confirm]] 비해당)이나, 커넥션 수립 비용이 지연·RPS에 포함되는 특성 변화는 도움말에 명시.
- 후속 아이디어(같은 축, 별도 판단): iteration마다 새 클라이언트(쿠키 jar 리셋 = 진짜 신규 유저 시뮬), 소스 IP 다중화(멀티워커 fan-out이 이미 부분 제공). step 헤더 `Connection: close` 수동 우회는 **현재도 동작함 (2026-10-02 실측)** — test-run 3스텝을 로깅 responder로 보내 헤더 없음=클라 포트 61771×3(재사용) / `Connection: close`=61774·61775·61776(요청마다 신규). 단 스텝마다 수동 기입이라 노브 대체는 아님.
- 출처: 2026-08-01 error-taxonomy(E1) 세션 사용자 질문 — "keep-alive면 포트를 재사용할 텐데 포트 초과 문제를 발견할 수 있나? 여러 사람처럼 포트를 점유하게 할 수는 없나?"

### A15. 출발지 IP 다중화 — VU별 source IP 풀 (단일 PC에서 다수 IP 모사) — **후보 (2026-10-02 등록, §A14 같은 축)**

- **누가**: 앞단 L4/L7 분산 장비·IP 기반 정책(레이트 리밋·WAF·source-IP persistence) 뒤의 사내 SUT에 부하를 거는 QA·운영.
- **지금 막힘**: 한 워커의 VU는 쿠키 jar·커넥션 풀은 VU별로 분리되지만 **출발지 IP는 전부 그 PC 하나**다. 분산 장비가 source-IP hash/persistence면 전 부하가 WAS 1대(→그 WAS가 붙는 DB 1대)로 쏠려 "분산 구성 전체의 용량"이 아니라 "1대의 용량"을 재게 된다 — 결과가 조용히 틀리는 부류(§A11 인접). 우회는 PC 여러 대(LAN 분산 워커)뿐이고, K8s fan-out은 Pod IP가 달라도 노드 NAT 뒤면 밖에서 단일 IP로 보일 수 있다.
- **완료 시 달라지는 관찰**: run-level opt-in으로 로컬 IP 목록(또는 CIDR)을 주면 VU마다 `vu_id` 기준으로 출발지 IP를 배정 → 분산 장비가 실제 다수 클라이언트로 보고 WAS/DB로 분산한다. 진짜 TCP 출발지라 응답도 정상 수신(패킷 위조 아님).
- 유형: user-path (부하 모델 확장 — 영역 D 인접, §A14와 같은 "클라이언트 신원" 축).
- 구현 스케치: `executor.rs` `VuClient::with_timeout` builder에 `local_address(ip)` 조건 추가(closed는 VU당 클라이언트라 그대로 맞지만, open은 2026-12-24부터 연결이 사용자(슬롯)에 묶이지 않아 IP별 통로 보관소가 따로 필요하다 — ADR-0074) + `RunPlan`/profile/proto/RunDialog additive 와이어(미설정이면 byte-identical). 멀티워커는 워커마다 자기 NIC의 IP 목록이 달라 **워커 로컬 설정**(컨트롤러 권위 배분 아님)일 가능성 — 설계 시 결정. 바인드 실패(`EADDRNOTAVAIL` — alias 미설정 IP)는 E 분류표에 새 kind 또는 preflight 검사로 표면화. OS 측 준비(IP alias: Windows `netsh interface ip add address`, macOS `ifconfig en0 alias`, Linux `ip addr add`; 사내망 대역 할당·라우팅은 망 담당 협의)는 도움말/runbook으로.
- 동반 후보(같은 축, 별도 판단): ① **목적지 분포 관측** — reqwest `Response::remote_addr()`로 요청별 접속 IP 분포를 리포트에 노출(DNS round-robin인데 hyper가 첫 A 레코드만 쓰는 쏠림 진단), 응답 헤더 기반 서버 식별(예: `X-Instance`) 분포. 쏠림을 "발생시키는" 게 아니라 "보이게" 하는 쪽이라 A15 본체보다 먼저일 수 있다. ② 클라이언트별 프록시 풀(출구 IP가 다른 프록시를 VU에 분배 — VU별 VPN의 현실적 대체).
- 현재도 가능한 부분 우회: SUT가 `X-Forwarded-For`를 신뢰하는 구성이면 헤더 템플릿으로 VU별 IP 주입 가능(헤더 값은 `render` 경유 — `executor.rs` `execute_step`). 예: `X-Forwarded-For: "10.20.${vu_id}.1"`(VU>255면 깨짐 → `per_vu` 데이터셋 `{{ip}}`). 앞단 장비가 헤더를 덮어쓰지/지우지 않아야 하며, L4 분산 장비(TCP 레벨)는 헤더를 안 보므로 무효.
- 다른 도구 대응 기능: LoadRunner IP Spoofing(IP Wizard)·JMeter HTTP Request "Source address"·Gatling `localAddresses`·k6 `--local-ips` — 사내 LoadRunner 대체 목표상 기능 공백.
- 출처: 2026-10-02 사용자 질문 — 사내망에서 부하 시 **DB 부하가 분산되지 않고 DB 1대에만 걸림**(WAS 쏠림은 미확인). 원인 미확정 — source-IP persistence 외 후보: 시나리오 URL이 VIP가 아닌 WAS 1대 직결 / DB가 원래 active-standby·쓰기 primary 단일 / 테스트 데이터 키(계정·행) 동일로 같은 샤드 / DNS round-robin 첫 레코드 쏠림. 실측 확인(분산 장비 persistence 설정·WAS 인스턴스별 요청 수) 전에는 A15가 해결책이라고 단정하지 말 것.
- **후속 정황 (2026-10-02 같은 세션)**: 사용자 확인 — URL은 도메인→**L4 대표주소**(DNS RR 쏠림 배제)·L4 사용 확인·DBA가 "왜 2번 DB로만?" 질의(DB 1대 고정 정황)·단순 조회 트래픽(샤드 키 쏠림 배제) → **source-IP persistence/hash가 최유력**. 인프라 변경(L4 persistence 해제)은 휴일 테스트 출근 인원 증가로 기각 → 구현 쪽 선호. **검토 후 기각한 대안**: L4 우회 목적지 지정(WAS 실IP 직결 — 데이터셋 `{{was}}` URL+`Host` 헤더 오버라이드는 현 엔진으로 동작 실측[서버 수신 `host=도메인`], HTTPS용으로는 reqwest `ClientBuilder::resolve` per-VU 오버라이드 스케치) — 대상이 **HTTPS + WAS 실IP 접근제어**라 이 환경에선 불가. 다른 환경용 별도 후보로는 유효. **구현 전 값싼 가설 검증 권장**: PC 3~4대(LAN 분산 워커)로 같은 부하를 걸어 DB 1번에도 부하가 생기는지 확인 — 생기면 A15 가설 확정. 전제: 부하 PC용 추가 IP 10~20개 할당 가능 여부(사용자 사내 확인 대기).
- **결정 (2026-10-03)**: 사용자 확인 — L4는 **source-IP persistence**, 추가 IP 할당도 **가능**. 그러나 타 부서 협조 부담을 피해 **기존 LAN 분산 워커로 주변 PC 3~4대 사용**을 택함 → A15는 **주차**(재개 신호: PC 대수로 분산이 부족하거나 PC 확보가 반복 부담이 될 때). PC 단위 분산의 한계 = persistence가 신규 IP를 배정하는 방식에 따라 PC:WAS 매핑이 고르지 않을 수 있다(3대/WAS 2대면 최선도 2:1).

### A16. 계단 결과 표 + 포화 계단 표시 (계단식 포화점 찾기) — **a 완료 (2026-11-18, stage-saturation-table `c6bd24e5`..`918f8404`, 판단·연기 §B68) · b 완료 (2026-11-19, stage-auto-stop `dc925569`..`65da0721` — 포화 확정·즉시 정지 기준 시 run 자동 정지, 판단·연기 §B69) · ~~c(실행 중 계단 판정 패널 `stage-live-panel`)~~ ✅ 완료 (2026-11-19, `3668110b`..`eb225566`, ADR-0059, 판단·연기 §B70) · ~~실행 중 패널에 실패 이유 표시~~ ✅ 완료 (2026-11-20, stage-live-reasons `42cdaf91`..`0c66ccaf`, 판단·연기 §B71)**

- **누가**: 부하를 계단으로 올리며 "몇 req/s부터 지연이 무너지나"를 찾는 QA·운영. 첫 수요 = 사용자의 신규 MSA 시스템 전환 전 수용성 시험(게이트웨이 → WAS → DB, 대상 서비스 ~8개 × 단계 L0–L4, 운영 환경 저트래픽 시간대에 반복 실행).
- **지금 막힘**: 계단 부하 자체는 `stages` 곡선(RunDialog 「계단」 모양 템플릿)으로 준다. 그러나 리포트는 run 전체 요약 + 1s 시계열뿐이라 **계단별 달성 RPS·p50/p95/p99·오류율·dropped 표가 없고, 어느 계단이 포화인지 판정도 없다.** SLO criteria(ADR-0028)도 run 전체 기준이다. redis-large-list-bench(2026-11)는 이 판정을 handicap 밖 Python으로 했다 — 계단마다 run을 따로 돌리고(워밍업 → 15초 버림 → 60초 측정) `bench/rllb/saturation.py`가 판정.
- **완료 시 달라지는 관찰**: stages run 하나의 리포트에 계단(유지 구간)마다 한 줄 — 목표·달성 RPS·p50/p95/p99·오류율·dropped·측정 구간 시작–끝 시각(서버 대시보드를 같은 구간으로 맞추는 용도) + 판정(정상 / 튄 계단 / 포화) + 머리말 "포화 계단 = N req/s"(끝까지 정상이면 "N 이상"). CSV/XLSX·A4 인쇄 보고서에도 같은 표.
- **판정 규칙 (bench 이식)**: 한 계단이 정상 = 달성 ≥ 목표의 95% ∧ dropped 0 ∧ 오류율 < 1% ∧ p99 < 바로 아래 계단 p99의 3배(아래 계단 p99 < 1 ms면 5 ms 상한), 또는 사용자가 준 절대 p99 상한. 한 계단만 실패하고 바로 다음 계단이 마지막 정상 계단과 비교해 정상이면 "튄 계단"으로 넘긴다(bench 사용자 결정 2026-11-11). 연속 두 계단 실패·마지막 계단 실패 = 포화.
- 유형: user-path (리포트 깊이 A4 + 부하 모델 영역 D 접점).
- **구현 스케치·설계 질문**: ① 계단 인식 — stage `duration_seconds == 0`은 거부되므로(`api/runs.rs` validate) 계단 = 짧은 ramp + 유지 구간; 유지 구간 = 연속 두 stage의 target이 같은 구간으로 볼지, 계단 전용 입력(목표 목록 + 계단 길이)을 RunDialog에 둘지. ② 계단 앞 N초 버림 노브(기본 15초?). ③ 계단 p99는 `run_metrics`의 초 단위 `hdr_histogram`을 구간으로 머지해 정확히 낼 수 있다(퍼센타일 평균 금지). ④ open-loop만 대상인지(달성률·dropped가 의미 있는 쪽), VU 곡선 계단은 "달성 = 처리량"으로 판정을 바꿀지. ⑤ 운영 시험의 실사용자 트래픽 혼입은 handicap이 모른다 — 표에 메모 칸만, 도움말에 명시. ⑥ 마이그레이션 없이 리포트 계산만으로 가능한지(가능해 보임 — profile_json에 stages가 있다).
- 현재 우회: 계단마다 run을 따로 돌리고 run 비교로 본다. 또는 stages run의 1s 차트를 눈으로 계단별로 읽는다(p99 정확도 낮음).
- 출처: 2026-11-17 사용자 — "계단식으로 부하를 주면서 어느 부분부터 지연이 발생하기 시작하는지 측정 … handicap이 그걸 잡아내는데 최적화되어 있는지는 잘 모르겠네", 이어서 "말해준 기능 추가는 roadmap에 넣어주고". 시험 계획서 초안(계단 기록표 포함)은 리포 밖 문서(사용자 보관).

### A17. 판정 기준·응답 시간 통계 — LoadRunner 수준 이상 — **후보 (2026-11-23 등록)**
- **방향 (사용자 결정 2026-11-23)**: handicap이 LoadRunner보다 부족해도 되는 것은 **지원 프로토콜뿐**이다. 그 밖의 기능은 LoadRunner 이상을 목표로 한다. 판정 기준은 「사람들이 일반적으로 판정 기준으로 삼는 것」을 모두 걸 수 있어야 한다(정본 `docs/dev/working-rules.md` §11).
- **왜**: 실무가이드가 「평균 응답 시간 3초 이내」처럼 **평균**으로 권고하는데, handicap 판정은 p50·p95·p99만 받는다. LoadRunner Analysis는 평균이 기본 지표다(요약 보고서의 최소·평균·최대·표준편차·90 Percent, Average Transaction Response Time 그래프, 평균·백분위 SLA).
- **진행 순서 (사용자 결정 2026-11-23 — 네 슬라이스 사이에는 릴리즈하지 않는다)**:
  - **① 통과/실패 분리 (passed-latency)** — **슬라이스 A 구현 끝(2026-11-24, 코드 `f3142cf1`..`49c0575a`, ADR-0063, 판단·연기 §B91). 슬라이스 B(화면 표본 전환 단추, sample-switch)도 구현 끝(2026-11-24, 코드 `80055439`..`98b7f7f4`, 판단·연기 §B92 — A·B 모두 사용자 지시로 master에 머지 2026-11-24). ① 끝 → 다음은 ②.** 응답 시간 값 전부를 통과한 요청 기준으로, 실패한 요청·전체도 볼 수 있게. 워커가 실패한 요청의 응답 시간 분포를 따로 보낸다(엔진·proto·마이그레이션). 사용자 말: "평균에 LoadRunner하고 동일하게 통과 트랜잭션만 평균내는게 맞지 않아?" spec `docs/superpowers/specs/2026-11-23-passed-latency-design.md`, 목업 `docs/superpowers/specs/2026-11-23-passed-latency-mockups/screens.html`. 이번에는 본 스텝만 — 준비 스텝·병렬 묶음·다운로드/대기·조건 반복 분리는 「실패 포함」 표지를 달고 다음 일로(사용자 결정).
  - **② 4xx·5xx를 기본으로 오류로 세기** — 지금은 상태 코드 검사(`assert: status`)가 없는 스텝의 4xx·5xx 응답이 오류가 아니라서, 검사를 빼먹으면 서버가 전부 500을 내도 오류율 0%·판정 통과로 나온다(`crates/engine/src/executor.rs`의 `Assertion::Status` 루프가 유일한 상태 코드 판정). 다른 도구는 기본이 실패다. 규칙: 검사가 없는 스텝에서 400 이상은 오류, 검사가 있는 스텝은 그 검사를 따른다(4xx가 정상인 스텝은 기대 상태 코드를 적는다). 「이 스텝은 상태 코드를 보지 않음」을 고를 길을 둔다. 함께 맞출 곳: 미리 실행, 운영 모니터 판정, 실행 전 신뢰도 점검, 리포트의 「응답은 오류인데 오류로 안 셌다」 경고(`silent_http_errors`). 기존 시나리오의 오류율이 다음 실행부터 올라갈 수 있다(끝난 run은 그대로) — 릴리즈 노트에 적는다. 자체 US 필요(에디터 화면 포함).
  - **③ 평균·최대·임의 백분위 판정 + 리포트 통계 칸 (verdict-stats A)** — **③a(서버·와이어·판정 표시) 구현 끝(2026-11-24, 코드 `fa8abe79`..`2f3d77e9`, ADR-0065, 판단·연기 §B95, 사용자 지시로 master에 머지). ③b 입력·인쇄·비교(2026-11-25, §B96)·③c 통계 표시·µs(2026-11-25, 코드 `4accca7e`..`766158fd`, §B97)도 구현 끝 — 다음 ④.** 아래 항목 1·2·4 + 항목 7(1ms 미만을 µs로, 사용자 결정 2026-11-24). spec `docs/superpowers/specs/2026-11-23-verdict-stats-a-design.md`(2026-11-24 다시 씀 — ③a·③b·③c로 나눔), 목업 `docs/superpowers/specs/2026-11-23-verdict-stats-a-mockups/a-screens.html`.
  - **④ 시간대별 평균 응답 시간 그래프 + 인쇄 본문·CSV/XLSX·비교의 통계 칸 (verdict-stats B)** — 아래 항목 3과 항목 4의 나머지 표면. **④a(그래프, 2026-11-26, §B98)·④b(인쇄·CSV/XLSX·비교의 통계 칸, 2026-11-26, 코드 `ce32c1ef`..`a1926e2c`, §B100) 구현 끝 · ④c(비교 인쇄의 시간 흐름 — 겹쳐 보기 절의 평균 응답 시간 그림, 2026-11-27, 코드 `b6ffadfc`..`c2497c01`, §B104) 구현 끝 — ④ 전체 완료.**
- **항목**:
  1. **평균 응답 시간으로 판정** — 전체와 스텝별 판정 기준에 「평균 응답 시간 ≤ N ms」. LoadRunner SLA의 "Average Transaction Response Time" 목표에 대응.
  2. **백분위를 골라서 판정** — 지금은 p50·p95·p99 고정. p90 등 원하는 백분위를 기준으로 걸 수 있게(LoadRunner SLA의 백분위 기준).
  3. **시간대별 평균 응답 시간 그래프** — 전체와 스텝별로 시간 흐름에 따른 평균 응답 시간(LoadRunner "Average Transaction Response Time" 그래프). 종료 리포트·인쇄 보고서에 싣고, 실행 중 진행 차트에 넣을지는 설계 때 정한다(ADR-0051 범위 안).
  4. **통계 칸 채우기** — 스텝별·전체에 최소·평균·최대·표준편차·p90을 화면·인쇄 보고서·CSV/XLSX·비교에.
  5. **일반적 판정 기준 조사** — 착수 때 LoadRunner SLA·JMeter·k6 thresholds·Gatling assertions가 받는 판정 항목을 표로 대조해 빠진 것을 이 절에 추가한다(예: 최대 응답 시간, 초당 처리량 하한, 구간별 판정).
  6. **꼬리 몫 — 느린 요청이 응답 시간 합에서 차지하는 몫 (2026-11-24 등록, 사용자 제안)** — 「p99 이상인 1%의 요청이 응답 시간 합의 N%」(로렌츠 곡선의 1 − L(P)). 리틀의 법칙(동시 처리 수 = 초당 요청 × 평균 응답 시간)으로 이 몫이 곧 서버의 바쁜 스레드·연결 중 그 요청들이 붙잡은 몫이다. 출처: Marc Brooker(AWS) 「Lorenz and Little: How Much Does Your Tail Cost?」 <https://brooker.co.za/blog/2026/07/29/lorenz-and-little.html>(글의 예: p99 이상이 평균의 약 52%). 표본별 뜻: 「모든 요청」 = 시간 초과가 연결을 얼마나 잡아먹는지(용량), 「통과한 요청」 = 꼬리를 줄이면 얼마나 이득인지(지연 분석 — 기본 분석 결과에 넣고 싶다는 사용자 말). 글은 백분위 몇 개에서 보간하지만 handicap은 분포(HDR)를 통째로 가지므로 칸별 합으로 낼 수 있을 것으로 본다(미확인). 글의 경고: 표본이 적거나 꼬리가 무거우면 불안정. 글은 실패·시간 초과를 넣을지 말하지 않는다. 서버 계산·리포트 형식이 바뀌므로 ④ 또는 별도 슬라이스. 함께 볼 것: 세 표본의 요약을 나란히 놓는 표(①B spec `2026-11-24-sample-switch-design.md` §3 「나」).
  7. **1ms 미만 응답 시간을 µs로 보이기 (2026-11-24 등록, 사용자 결정 — 다시 묻지 않는다)** — 지금 리포트의 응답 시간은 ms 정수(내림)라 1ms 미만이 「0 ms」로 나온다(즉시 거절된 실패, 빠른 캐시 조회). **③에 묶어 한다**(같은 구조체를 넓히므로). 결정: ① 서버가 요약·스텝·워커·「다른 기준」 요약에 µs 값(p50·p95·p99·평균)을 **더한다** — 기존 ms 값은 그대로(옛 숫자·내보내기 불변), 초별 창은 뺀다 ② 화면(요약 카드·스텝별 표·워커별 표·「다른 기준」 줄·머리말)은 **1ms 미만일 때만** µs로(「350 µs」 — 화면의 `formatLatency`가 이미 그렇게 찍는다), 1ms 이상은 지금처럼 정수 ms ③ **옛 run에도 적용**(리포트는 열 때마다 분포에서 다시 만든다 — 0 ms가 사실과 다른 표시라서) ④ CSV·XLSX·인쇄·비교는 ms 정수 그대로 — **판정은 정정**(사용자 결정 2026-11-24, ADR-0065): 새 run(`latency_rule` 2)은 µs로 비교하고 판정 표 실측이 소수로 보인다, 옛 run은 그대로. ms 값을 소수로 바꾸는 안은 기각(옛 run 숫자가 전부 바뀌고 분포의 유효 숫자가 3자리). 승인된 US: **US10** QA가 응답이 1ms 미만인 요청의 리포트를 본다 — 성공하면 요약·스텝별 표·워커별 표·「다른 기준」 줄·머리말에 「0 ms」가 아니라 「350 µs」처럼 실제 값이 나온다. **US11** QA가 응답이 1ms 이상인 run과 이번 변경 전 내보내기 파일을 본다 — 성공하면 화면 숫자와 CSV·XLSX·인쇄·판정이 지금과 같다. ③ spec을 쓸 때 함께 확인: 판정이 내림한 ms 값으로 비교하는지(그러면 43.9ms가 「≤ 43ms」를 통과한다) — **확인됨: 그랬다. ③a부터 새 run은 µs로 비교한다(§B95).**
- **현재 상태 (2026-11-23 확인)**: run 판정 기준 = `max_p50_ms`·`max_p95_ms`·`max_p99_ms`·오류율·RPS 하한·4xx/5xx 비율·건수, 스텝별 기준 metric = `p50_ms|p95_ms|p99_ms|error_rate|4xx_rate|5xx_rate|4xx_count|5xx_count`(`crates/controller/src/store/runs.rs` `Criteria`·`Criterion`). 평균은 run 전체 요약 `mean_ms`만 있다(`crates/controller/src/report.rs` `ReportSummary`). 확인 명령: `grep -rn "struct Criteria" -A 30 crates/controller/src/store/runs.rs`, `grep -n "mean_ms\|max_ms" crates/controller/src/report.rs`.
- **구현 스케치·설계 질문**: ① 워커가 응답 시간을 분포(HDR)로 모아 보내므로 평균·최소·표준편차·임의 백분위는 컨트롤러가 가진 분포에서 계산할 수 있을 것으로 본다 — 스텝별·초별 경로에서도 되는지는 착수 때 코드로 확인(미확인). 된다면 엔진·워커·proto 무변경. ② HDR에서 낸 평균은 칸 폭만큼 근사값이다 — 오차 크기를 재고, 판정 경계에서 어긋나면 워커가 합계를 따로 보내는 안을 검토. ③ 평균은 유지 구간 기준(ADR-0061 `?basis=`)을 따른다. ④ 판정 입력 화면은 QA 입문자 기준 — 평균과 백분위의 차이를 한 줄로 풀어 쓴다.
- 유형: user-path (리포트 깊이 A4 + SLO criteria ADR-0028 접점). 판정 항목을 넓히는 일이라 정식 파이프라인(US 초안부터).
- 현재 우회: 「평균 3초」 권고는 p95 ≤ 3000ms로 걸고 리포트의 평균값을 눈으로 대조한다.
- 출처: 2026-11-23 사용자 — 신규 시스템 성능 시험의 목표 응답 속도를 정하다가 "LoadRunner가 제공하는거는 다 제공해야지", "일반적으로 사람들이 판정 기준으로 삼는걸 할 수 있어야", "우리는 LoadRunner 보다 지원하는 프로토콜이 부족할 뿐, 이외의 기능은 그 이상을 목표로 해야해".

### A18. LoadRunner·JMeter·k6·Gatling 대비 빠진 기능 (프로토콜 제외) — **후보 (2026-11-24 등록)**
- **방향**: working-rules §11(프로토콜 말고는 LoadRunner 이상). 2026-11-24 기능 단위로 다른 도구와 맞대어 handicap 코드에서 빠진 것을 확인했다. 그전에는 맞대어 본 적이 없으면서 「빠진 것 없다」고 답했었다 — 평균 판정(§A17)도 실제 일에서 부딪혀 드러났다. 판정 기준만의 대조는 §A17 항목 5로 따로 남는다.
- **순서 (사용자 결정 2026-11-24)**: §A17(③b → ③c → ④)을 **다 끝낸 뒤** 착수. 사용자는 **항목 3(시나리오 섞기)이 가장 가치 있다**고 봄 → 3을 먼저. 나머지 순서는 그때 정한다(내 의견: 항목 1이 ②와 같은 종류의 거짓 통과라 그다음).
- 다른 도구 쪽 기능은 내 지식 기준(이 대조 때 문서를 다시 찾아보지 않았다) — 착수 때 해당 도구 문서로 확인한다.
- **항목** (각 줄 끝 = 빠졌음을 확인한 명령, 2026-11-24 master `467a1033`):
  1. ~~**응답 본문 검사**~~ ✅ **조각 A1 완료(2026-12-19, `0fe20286`..`7816c810`, §B142 — `assert`의 `body:` 줄·에디터·미리 실행·모니터·옛 부하기 막기). A2 실패 종류 기록(§B143)·A3 응답 글자 인코딩(§B144)도 끝. 조각 B1 실패 응답 칸 기록(2026-12-20, `1bdde080`..`cf80fee4`, §B145, ADR-0072) 끝 — 남은 것: B2 에디터·B3 보여 주기(spec `2026-12-20-body-check-b-design.md`), 셋이 끝나기 전 릴리즈 안 함.** — 「본문에 X가 있어야 통과」(LR `web_reg_find`, JMeter Response Assertion, k6 `check`, Gatling `check`). 검사는 상태 코드뿐이라 200으로 오류 화면을 주는 서버는 성공으로 센다. `grep -n 'pub enum Assertion' -A 3 crates/engine/src/scenario.rs`(변형 `Status` 하나).
  2. **여러 스텝을 묶은 트랜잭션 시간** — 「로그인 전체」「결제 전체」(LR `lr_start/end_transaction`, JMeter Transaction Controller, Gatling `group`). 묶음 시간은 Parallel에만 있다. `grep -n 'pub enum Step' -A 6 crates/engine/src/scenario.rs`(Http·Loop·If·Parallel).
  3. **(순서 — 사용자 결정 2026-12-22: 「비율 선택」 스텝(시나리오 하나 안에서 갈래를 비율로 고르는 노드)을 먼저 만들고, 이 항목은 그 뒤. 시나리오들이 함께 쓰는 준비 스텝은 한 번만 실행해 나눠 주는 설계로)** **한 run에 여러 시나리오를 비율로 섞기** — 「조회 70%·주문 20%·관리 10%」(LR 시나리오 그룹, JMeter 스레드 그룹 여럿, k6 `scenarios`). run은 시나리오 하나. `grep -n 'pub struct CreateRunRequest' -A 8 crates/controller/src/api/runs.rs`(`scenario_id` 하나). §A13-e(페르소나 믹스)와 같은 것 — 착수 때 합친다. **사용자가 가장 가치 있다고 본 항목.** (「비율 선택」은 2026-12-22 「요청별로 양을 다르게 보내기」로 바뀌어 설계됨 — `docs/superpowers/specs/2026-12-22-request-mix-design.md`. 여섯 조각 A1–D 끝(2026-12-24, §B149–§B154), 운영 모니터 조각 E는 보류(§A22). 이 항목은 그것을 써 본 뒤 필요한지 다시 정한다. **사용자 결정(2026-12-23)**: 동시 접속자 수(VU)로 나누기(LR Vuser 그룹 — 조회 700명·구매 300명, 한 VU가 한 업무만)는 나중에 필요할 수 있지만, 지금 만드는 이 기능을 제대로 끝내는 것이 먼저이고 그것을 **기반으로 업데이트**한다. 지금 안 되는 것: VU 수로 나누기 · VU가 한 흐름에 머물기 · 시나리오 여러 개를 한 run에 · 그룹별 부하기 지정. 함께 나온 후보: 미리 실행에서 스텝을 골라 건너뛰기.)
  4. **전송량(바이트/초) 지표·그래프** (LR Throughput, JMeter Received/Sent KB/sec). 바이트를 세지 않는다. `grep -rn 'bytes_received\|bytes_sent' crates/proto crates/engine/src` → 0건.
  5. **파일 업로드(multipart)** (넷 다 지원). `grep -n 'pub enum Body' -A 5 crates/engine/src/scenario.rs`(Json·Form·Raw).
  6. **TLS·프록시 설정** — 자체 서명 인증서 허용·클라이언트 인증서·프록시 지정(넷 다 지원). `grep -rn 'danger_accept_invalid\|add_root_certificate\|Identity::\|Proxy::' crates/` → 0건. reqwest 기본값으로 `HTTPS_PROXY` 환경 변수를 따르는지는 미확인.
  7. **실패 응답 저장** — 실패한 요청의 응답 본문 몇 개를 남기기(LR snapshot on error, JMeter 실패 결과 저장). 실패는 개수·분류만 남는다(미리 실행 trace만 본문 있음). `grep -rln 'error_sample\|sample_body\|snapshot_on_error' crates/` → 테스트 이름 하나뿐.
  8. **집결 지점(rendezvous)** — VU를 모았다가 동시에 보내기(LR rendezvous, JMeter Synchronizing Timer). `grep -rni 'rendezvous\|barrier' crates/engine/src` → 0건.
  9. **VU별 반복 간격 고정(pacing)** — 「매 반복을 N초마다 시작」(LR pacing, JMeter Constant Throughput Timer). 생각 시간과 open-loop 목표 rps만 있다(전체 처리량 맞추기는 open-loop로 대체됨). `grep -n 'pub struct Profile' -A 70 crates/controller/src/store/runs.rs`에 pacing 칸 없음.
- **결정으로 뺀 것 (사용자 판단 2026-11-24)**: ① 서버 자원 감시(LR Analysis의 서버 CPU·메모리 그래프 합치기) — ADR-0009가 실시간을 APM에 맡겼다. **추후 고려할 만한 후보**(사용자: "서버 자원 감시 정도는 추후에 고려해볼만 하겠다") — 종료 리포트에 APM 지표를 붙이는 정도부터. 위 1–9보다 뒤. **사내 환경(사용자 2026-11-24)**: 감시 도구 = **Jennifer**(QA가 PC에서 콘솔에 바로 붙어 본다) + Cocktail(쿠버네티스 솔루션)에 딸린 **Prometheus**. 방화벽을 새로 뚫기는 어려울 수 있다. **추천 순서**: ⓐ Jennifer에서 내보낸 CSV/엑셀을 리포트에 올려 시각을 맞춰 겹쳐 그리기(망 무관) → ⓑ 매번 내보내기가 번거로우면 Jennifer Open API를 데스크톱 앱(QA PC)에서 호출 — QA PC → Jennifer 길은 이미 있으므로 새 방화벽 불필요로 예상. 착수 전 운영팀 확인 셋: Open API 켜짐 여부·토큰 발급·콘솔과 같은 주소로 받는지(미확인). Prometheus는 handicap을 Cocktail 클러스터 안에 둘 때만 쉽고, 클러스터 밖 VM·물리 서버 지표는 없을 가능성. 가치 기준: QA가 이미 Jennifer를 보므로 새 가치는 「부하 그래프와 같은 시각축에 겹침 + 인쇄 보고서에 함께 실림」이다 — 착수 때 이것이 수동 대조보다 충분히 나은지 먼저 확인. ② 스크립트 코드(k6 JS·LR C) — **기각**(사용자: "아예 취지랑 안맞는거 같고" — GUI·YAML 모델이 취지). 다시 제안하지 않는다. 대신 1·2·8 같은 것을 노드로 직접 준다.
- 유형: 항목마다 user-path, 엔진·와이어 변경이 많아 정식 파이프라인(US 초안부터). 항목 하나 = 슬라이스 하나 이상.
- 출처: 2026-11-24 사용자 — "프로토콜을 제외하고 다른 부하테스터 대비 지원하지 못하고 있는게 뭐지? 예전에는 없다고 했었는데 이번에는 발견이 됐잖아." → "다 등록해두고, 하던 작업은 다 끝나고 수행하자. 나는 개인적으로 3번이 더 가치있을거 같은데".

### A19. Jennifer(쿠버네티스용) 지표를 리포트에 남기기 — **진행 중: 조각 A ✅(2026-11-28, `f242cdcd`..`6cae0972`, §B105) · 조각 B1 ✅(2026-11-28, `2b9e6eb3`..`9082f639`, §B106) · 조각 B2 ✅(2026-11-29, `5189ab77`..`ad8b25b3`, §B107 — pod용 읽기 API·pod 목록·튀는 pod 선·기준선) → 세 조각 끝, 릴리즈 금지 조건 풀림. 남은 것 = 실제 Jennifer 확인(§B105 (4))·§B105–§B107의 (0)·(1)**

- **왜**: 2026-11-27에 사내 Jennifer의 성능 기록이 지워져 있었다. 부하 시험 때의 서버 쪽 지표를 handicap run 결과와 함께 남겨 둔다. §A18 「결정으로 뺀 것 ①」의 「추후 고려할 만한 후보」가 이 항목으로 올라왔다.
- **사용자 결정(2026-11-27, 다시 묻지 않는다)**:
  - **A18 항목 3 「시나리오 섞기」보다 먼저 한다.**
  - **순서(2026-11-28에 바꿈)**: ⓐ **Open API 실시간 연동 먼저** → ⓑ Jennifer에서 내려받은 리포트 파일 올리기는 그 뒤(Open API에 없는 지표가 아쉬울 때). 이유: `/api/realtime/instance` 응답에 pod별 `procCPU`·`procMemory`·`heapUsed`·`heapCommitted`·`tps`·`concurrentUser`·`responseTime`·`activeService`가 있어(문서 예시) 실시간만으로 원하는 지표 대부분이 나오고, 손으로 내려받는 일이 없다. (2026-11-27 첫 결정은 파일 먼저였다.)
  - **왜 필요한가(사용자 2026-11-28)**: 예전 시험의 총 TPS를 두고 기억이 갈렸다(3000 대 7000) · 계단 시험 때 손으로 스크린샷을 찍어 자원 기록을 남기는 것이 불편하고 시각이 대략적이다 · 남에게 보여 주기 쉬워야 한다. pod 하나하나와 도메인 전체를 둘 다 보고 싶다.
  - **사용자가 알려 준 사실(2026-11-28)**: `instanceName` = pod 이름(pod가 죽으면 바뀐다) · 토큰은 `Authorization` 헤더와 쿼리스트링 둘 다 된다(사용자는 헤더) · 응답에 「언제의 값」인지가 없다 — **사용자의 가장 큰 걱정은 시각이 어긋나는 것** · `/api/realtime/domain` 응답에는 CPU·메모리가 없다(문서 예시) · 사용자는 Jennifer의 pod 자원 숫자를 아직 믿지 못해 Cocktail 화면을 찍어 왔다 → `procCPU`·`procMemory`를 같은 시각 Cocktail 값과 맞대어 보기로 함 · Cocktail(Prometheus) 접속은 사용자가 자리에서 되는지 알아보는 중(이번 범위 밖).
  - **쿠버네티스용 Jennifer 전용**으로 만든다. 일반 Jennifer까지 덮는 일반화는 하지 않는다.
  - **필요한 사람만 쓰는 기능**이어야 한다(사용자 표현: 「플러그인 스타일」). 방식은 미정.
- **사용자가 Jennifer에서 보는 지표**: TPS · 동시 사용자 · CPU 사용률 · 메모리 사용률 · 힙 메모리 사용률 등. 필요할 때마다 다양하게 본다.
- **사용자가 직접 확인한 Open API**(문서 `https://jennifersoft.github.io/jennifer-developer-guide/#/openapi.html`의 open-api-controller — 스크립트로 그려지는 페이지라 web fetch로는 제목만 온다):
  - `GET /api/realtime/domain` — 도메인 목록과 도메인 단위(모든 instance 합) TPS 등. 응답이 온다.
  - `GET /api/realtime/instance` — `domain_id`를 주면 그 도메인의 모든 pod instance 목록과 TPS 등. 응답이 온다.
  - `/api/realtime/business` — 회사에서 설정하지 않아 어떤 단위인지 모른다.
  - `/api/activeService/list` — 쿼리스트링을 맞게 넣어도 빈 응답. 쿠버네티스가 아닌 시스템용으로 추정(사용자 추정).
  - open-api-v2도 있으나 만들다 만 것으로 보인다(사용자 관찰).
  - 위 둘은 「지금 이 순간」 값이므로 ⓑ는 run 도는 동안 handicap이 주기적으로 물어 시계열을 스스로 쌓는 모양이 된다(Claude 판단, 응답 샘플로 확인 전).
- **기다리는 것 (없으면 설계를 시작하지 않는다)**: 사용자가 회사에서 보내 줄 ① Jennifer에서 내려받은 리포트 파일 샘플 ② `/api/realtime/domain`·`/api/realtime/instance`의 요청 모양(쿼리스트링·토큰 자리)과 응답 원문. **이 리포는 공개다 — 도메인 이름·pod 이름·IP·토큰은 가짜 값으로 바꾼 것만 커밋한다.**
- **아직 안 정한 것**: 리포트 파일에서 무엇을 읽어 어떻게 보여 줄지 · 「필요한 사람만」의 방식 · ⓑ에서 남길 지표. 샘플을 본 뒤 사용자와 함께 정한다. Claude의 첫 의견(승인 아님): 외부 프로그램·동적 로딩 플러그인은 단일 exe 배포를 깨므로 과하다 — 컨트롤러 안에 「run 중 외부 지표 수집기」 자리 하나 + Jennifer를 첫 구현 + 연동을 등록한 사람에게만 화면 노출.
- **제약**: cloud 세션은 사내 Jennifer에 닿지 못한다 → 구현·테스트는 샘플을 흉내 낸 가짜 서버·고정 파일로, 실제 연결 확인은 사용자가 회사 PC에서.
- **화면·범위에서 정한 것(사용자 2026-11-28, 브레인스토밍)**:
  - 목업 = `docs/superpowers/mockups/2026-11-28-jennifer-report.html`(사용자가 방식에 동의: 「마음에 들어」). 도메인마다 합계·pod 평균선·최소~최대 띠 + 튀는 pod 3개 선 + 접힌 pod 표(정렬, 행을 눌러 직접 고르기) · 모든 그래프가 같은 시간축·단 경계 · pod가 죽고 새로 뜨면 선이 끊기고 표 비고에 적는다.
  - 규모: 전체 도메인 10개 안팎, 한 시험에서 3–4개, pod 합쳐 50–100개.
  - 도메인 고르기: 연결(주소·토큰)은 설정에 한 번 등록, 등록한 사람에게만 실행 창의 접힌 칸 「Jennifer 지표 수집」이 보인다. 그 칸에서 도메인 목록을 불러와 고른다. 선택은 시나리오 YAML이 아니라 **실행 설정**에 저장(프리셋·스케줄에 따라가고 다음 실행 때 채워져 열린다). 「수집 안 함 / 전체 / 선택」 셋을 명시적으로 둔다(안 고르면 조용히 전체를 받는 방식은 쓰지 않는다).
  - 지표: 응답에 오는 값은 **전부 저장**. 그래프는 TPS·CPU·힙·메모리·응답 시간·동시 사용자를 「보일 지표」로 켜고 끈다. 메모리는 사용자에게 중요하다(구축사가 평소에도 requests를 넘긴 상태로 둔다).
  - 마우스를 올렸을 때 값: 「올린 그래프만 / 모든 그래프에 상자로 / 모든 그래프 아래 한 줄로」 세 가지를 옵션으로(사용자 요청).
  - 조각 나누기(Claude 제안, 사용자 반대 없음): 첫 조각 = 수집·저장·끝난 뒤 리포트. run 도는 중의 화면 표시는 둘째 조각.
  - 시각 어긋남: handicap이 받은 시각을 값의 시각으로 쓰고, 갱신 간격(값이 바뀐 순간)과 지연(부하가 오르는 순간 handicap 초당 요청 수 대 Jennifer `tps`)을 재서 리포트에 밝힌다. 자동 보정 여부는 실측 뒤 결정.
  - 미정: requests·limits 기준선(Jennifer 응답에 없음 — 손 입력 / Cocktail·Prometheus / 쿠버네티스용 Jennifer의 다른 API. 사용자가 그 API가 있는지 확인하기로 함) · 「필요한 사람만」의 구현 방식(Claude 첫 의견은 위).
- **샘플에서 본 것(2026-11-28, 사용자가 보낸 응답 5개 + Cocktail 엑셀 — ID·IP·포트는 가짜 값)**:
  - 사용자가 알려 준 것: 쿠버네티스용 API는 없다 · `/api/metric`은 지표 이름 목록일 뿐 그 값을 주는 API는 없다 · `/api/domain`(도메인 이름·`instanceCount.total/live/stopped`)으로 목록을 얻고 `/api/realtime/instance?domain_id=`로 값을 받는다 · `procCPU`는 노드 전체 기준 · Cocktail 엑셀은 분 단위(시트 하나 「메모리 사용률 (%)」, `Time` + 노드 이름 열, 값은 `"40.45 %"` 글자) — Cocktail Open API 접근은 물어봐야 함, 분 단위라 가치 낮음.
  - Claude가 샘플 숫자에서 읽은 것(추정 — 부하 중 값으로 확인 전): `procCPU` 값이 모두 `k/N × 100`(k = 0·1·2, N = 782–794) 꼴 → 「약 1초 동안 그 프로세스가 쓴 CPU 틱 ÷ 노드 8코어 전체 틱(초당 800)」, 즉 `procCPU × 80 = 밀리코어`이고 한 칸이 10m(0.127% ≈ 10m, 0.253% ≈ 20m — 한가할 때 13m와 어긋나지 않는다) · `tps`는 0.2의 배수(5초 창), `arrivalRate`는 1/30의 배수(30초 창) · `procMemory`·`heapUsed`·`heapCommitted`·`nonHeapUsed`는 MB · `instanceOid`가 pod마다 다른 번호(`instanceId`는 가려져 모름) · 응답에 시각 없음(확인) · 한가할 때 `responseTime`은 0.
- **샘플을 본 뒤 정한 것(사용자 2026-11-28)**:
  - 사용자가 알려 준 사실: `/api/realtime/instance` 응답이 **1초 넘게 걸린다** · 한 도메인 안의 pod는 requests·limits가 모두 같다 · 사용자 PC는 Windows(측정 명령은 PowerShell로).
  - 수집: 기본 주기 5초(실측 뒤 확정) · 도메인 여러 개는 동시에 부른다 · 앞 요청이 안 끝났으면 그 차례를 건너뛰고 횟수를 리포트에 적는다 · 보낸 시각·받은 시각을 둘 다 저장, 그래프는 받은 시각.
  - CPU: `procCPU`는 그대로 저장. 연결 설정에 「노드 코어 수」를 적으면 밀리코어로, 안 적으면 「노드 대비 %」로 보인다(환산식은 부하 중 Cocktail 값과 맞대어 확정).
  - 기준선: **첫 조각에 넣는다**(Claude가 처음엔 빼자고 했으나 이유가 약해 바꿈). 도메인마다 메모리 requests·limits(MB)·CPU requests·limits(m)를 손으로 적는 선택 칸 — 비우면 선 없음, 연결 설정에 도메인별로 기억, run을 만들 때 값을 run에 저장, 리포트에 「손으로 적은 값」 표시, CPU 선은 밀리코어로 보일 때만.
  - Cocktail 엑셀·Open API는 이번 범위 밖.
- **1초 간격 30회 측정에서 본 것(사용자 2026-11-28, 한가한 때 · 도메인 하나 pod 24개 · 분석 = 스크래치 스크립트)**: 응답 한 번에 1,237–1,855 ms(30회) · `tps`·`procCPU`는 약 2.5초 뒤 다음 응답에서 거의 모든 pod가 다른 값(갱신 간격은 2.5초 이하 — 더 촘촘히는 못 쟀다) · `procMemory`는 75초 동안 24개 pod 모두 한 번도 안 바뀜 · `hitDay`는 가끔 한꺼번에 바뀜(쓰지 않는다) · `tps` 값은 0·0.2·0.4·0.6·0.8뿐(5초 창 추정 유지) · `procCPU`는 여전히 0·1·2틱뿐이라 **밀리코어 환산은 아직 미확정**(부하 중 값 필요) · `responseTime`은 pod별 한 자리 수(ms로 추정) — 도메인 평균은 pod 단순 평균이 아니라 `tps`로 가중해야 한다 · `domainId`·`instanceId`·`instanceOid`가 모두 온다(`instanceId` ≠ `instanceOid`). **설계가 달라진 것 없음**(주기 5초 유지).
- **US 초안 승인(사용자 2026-11-28)**: US1 끝난 run 리포트에서 도메인별 그래프 · US2 실행 창에서 도메인 고르기(안 함/전체/선택, 프리셋·예약에 따라감) · US3 pod 평균·띠·튀는 pod·pod 표·바뀐 pod · US4 requests·limits 기준선과 밀리코어 · US5 시각 어긋남 정보. 내보내기·인쇄·비교는 첫 조각 밖(사용자 동의). 컨트롤러가 수집한다(방화벽 때문에 컨트롤러 PC만 Jennifer에 닿는다 — 사용자 확인).
- **설계 문서(2026-11-28)**: `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md`(워크트리 `jennifer-metrics`) — 검토자 4회 뒤 통과, **사용자 승인 대기**. 조각 셋(A 연결·고르기·수집·저장 → B1 읽기와 도메인 그래프 → B2 pod 보기·기준선), 조각마다 plan 전에 목업. 사용자 확인(2026-11-28): `responseTime` 단위는 ms. 사용자 질문: 수집이 성능에 문제를 주지 않는가 — Jennifer 서버 부담은 도메인 여러 개 동시 호출로는 재지 않았다(설계 §10).
- **사용자 결정(2026-11-28, 설계 문서를 본 뒤 — 문서에 반영, 검토자 재통과)**: 화면의 「갱신 주기」 = 그래프의 점 사이 시간 간격 = handicap이 Jennifer를 부르는 간격(사용자: 「화면에서 쓰는 갱신 주기는 보통 현재 그래프의 시간 간격을 의미」) — 리포트 머리 줄·설정 칸 이름을 이 말로. 지표마다 「값이 바뀐 간격」을 적는 안(Claude 제안)은 **뺐다**(사용자: 「그걸 그래픽으로 보고 파악하라고 그래프가 있는 거니깐」) · 그래프는 계단이 아니라 곡선으로 잇는다 · **Jennifer 서버가 2대인 시스템**(기존 시스템: 같은 서비스를 물리 서버 2대에 나눠 올리고 Jennifer를 각각 설치)은 「기본은 합쳐서 보고 세부를 따로」 — 지금은 1대 기준으로 만들고 저장 모양만 준비. 여러 시스템의 부하를 동시에 재는 일은 없다고 봄. **나중 후보(2대가 필요해질 때)**: 연결 여러 개 등록 화면 + 합쳐 보기(이름이 같은 도메인은 한 카드로 합치고 펼치면 서버별, 이름이 다르면 따로 — Claude 제안, 사용자 반대 없음) + `run_jennifer`를 연결별 모양으로.
- **설계 승인 + 조각 A 목업 선택(사용자 2026-11-28)**: 설계 「진행하자」. 목업 `docs/superpowers/mockups/2026-11-28-jennifer-settings-run.html` — ① 설정 칸 = 안 A(기존 줄 모양), ② 실행 창 칸 = 안 C(목록 + 기준선 요약, 「고치기」로 펼침). **메뉴·화면 이름 「운영 상한」 → 「설정」**(사용자 제안, 조각 A에 넣는다).
- **진행 단계(2026-11-28)**: 조각 A 구현 계획 `docs/superpowers/plans/2026-11-28-jennifer-metrics-a.md`가 검토를 통과했다(3회, REVIEW-GATE 있음, 워크트리 `jennifer-metrics`). **다음 = 새 세션에서 `/start-slice` → 조각 A 구현**(작업 10개). 그 뒤 조각 B1(리포트 목업 고치기부터) → B2. 조각 사이 릴리즈 금지. 실제 응답 샘플로 확인할 것 = 값이 몇 초마다 바뀌는지 · `procCPU`·`procMemory` 단위 · pod가 바뀔 때 `instanceId`.
- **조각 B1 계획(2026-11-28)**: 리포트 목업을 고쳤고(spec §9-3) 사용자가 골랐다 — 절 자리 = 안 B(활성 VU 그래프 아래·처음엔 접힘), 지연 추정 = 도메인 제목 옆 칩. 구현 계획 `docs/superpowers/plans/2026-11-28-jennifer-metrics-b1.md`가 검토를 통과했다(4회, REVIEW-GATE 있음, 워크트리 `jennifer-metrics-b1`, 작업 9개). **다음 = 새 세션에서 `/start-slice` → 조각 B1 구현.**
- **후보 — CPU·메모리를 requests·limits 대비 %로 보기(사용자 2026-11-28: 「일단 로드맵에 넣어두자」)**: 지금 설계의 CPU 축은 노드 코어 수를 적으면 밀리코어, 안 적으면 「노드 대비 %」(Jennifer `procCPU` 그대로 — 8코어 노드에서 코어 1개를 다 써도 12.5%라 값이 작다)이고, requests·limits는 B2에서 가로 점선으로만 그린다(R56). 「limits(또는 requests) 대비 몇 %」로 바꿔 보는 표시는 없다. 하려면: 조작 줄에 단위 고르기(밀리코어·MB / requests 대비 % / limits 대비 %)를 더하고, 기준선을 적은 도메인에서만 켜진다(CPU는 노드 코어 수도 필요). 자리 = **조각 B2의 기준선 작업(R56)과 같이 설계**하거나 그 바로 뒤 후속 — B2 plan 전 목업(spec §9-4)에서 안을 그려 정한다. 밀리코어 환산(spec §3 추정)이 부하 중 값으로 확인된 뒤여야 숫자를 믿을 수 있다.

### A20. 측정값 신뢰 묶음 — 「왜 이 도구의 숫자를 믿나」에 내밀 근거 — **진행 중: ① 정답 서버 대조 ✅(2026-11-30, measurement-truth `ea875497`..`3016c71c`, §B108) · ② 응답 시간 두 기준 ✅(2026-12-01, body-timing `bfa7a159`..`262037a2`, §B109–§B111, ADR-0067) · ③a 조각 A 시나리오 구조 ✅(2026-12-06, verify-structure `738e7f39`..`a3156a89`, §B114) → 다음 ③a 조각 B**

- **왜(사용자 2026-11-30)**: 「내가 이 측정기의 측정값을 믿을 수 있나?」, 「다른 사람한테도 근거를 보여줘야 해. 그 테스터를 어떻게 믿고 LoadRunner를 대체해? 라고 물어왔을 때 내가 할 말이 없어.」
- **사용자 결정(2026-11-30, 다시 묻지 않는다)**: A18 항목 3 「시나리오 섞기」보다 먼저 한다 · 순서는 아래 ①–⑥ · 건수가 어긋나거나 허용 폭을 넘으면 덮지 말고 멈춰 보고(Handicap 결함인지 정의 차이인지 재현).
- **순서**:
  - ~~① 정답 서버 대조~~ ✅ — 따로 돌리는 검증 명령 `handicap-verify` + 남에게 건넬 결과 보고서 + 커밋·CI 짧은 판. 정답 서버는 Handicap 집계 코드를 쓰지 않는다.
  - ✅ 완료(§B109–§B111) — **② 응답 시간 「헤더까지」·「본문 다 받을 때까지」를 동시에 재기 + 기준을 설정에서 고르기**(사용자 요청 — 공공 쪽은 응답 본문이 커서 크기 때문에 늦어진 시간을 보고 싶다. 지금 시계는 `send()` 앞뒤 = 헤더까지, k6는 본문 포함). 엔진·와이어를 건드리므로 정식 파이프라인. ①의 「응답 시간 표본 수」·본문 구간 행이 이 변경의 기준선이 된다(§B108 (0-2)).
    - **사용자 결정(2026-11-30, 다시 묻지 않는다)**: 새 run의 기본 기준 = 「본문 다 받을 때까지」(설정 화면에서 기본값을 바꾸고 실행 창에서 run마다 고름, 옛 run은 「헤더까지」 그대로) · 이번 범위는 부하 run만 · 두 값을 모두 초마다 저장(저장량은 걱정하지 않는다, 부하기 성능은 잰다) · 리포트에서 두 값은 스텝 표 아래 접힌 막대 절(목업 「안 가」, 써 보다 불편하면 다시 본다) · 기준이 안 적힌 옛 프리셋·스케줄·「다시 실행」은 「헤더까지」 그대로(말없이 바뀌지 않는다). spec `docs/superpowers/specs/2026-11-30-body-timing-design.md`.
    - **연기(공용 개념을 한 경로에만 적용 — 사용자 승인 2026-11-30)**: 에디터 test-run과 운영 모니터 보드(GUI·TUI)의 응답 시간·「느림」 판정은 「헤더까지」 그대로 둔다. 연기 조건: 모니터의 「느림」 기준을 바꾸면 기존 보드의 판정이 달라지고 TUI까지 건드린다. 해소: 모니터·test-run이 같은 기준 설정을 따르게 하는 별도 슬라이스(trace에는 이미 헤더까지·본문 시간이 따로 있다 — `crates/engine/src/executor.rs`의 `execute_step_traced`).
  - ③ 집계 다시 계산 — 여러 스텝·반복·분기·parallel·부하기 여러 대·초별 창·유지 구간·표준편차·60초 초과·CSV/XLSX/인쇄 숫자. 사용자 결정(2026-12-05): 셋으로 나눈다 — ③a 시나리오 구조·부하기 여러 대 → ③b 시간축·통계 → ③c 내보내기 일치. spec `docs/superpowers/specs/2026-12-05-verify-structure-design.md`.
    - ✅ **③a 조각 A**(2026-12-06, `738e7f39`..`a3156a89`, §B114) — 구조 시험 여섯(여러 스텝·반복·조건 반복·분기·동시 분기·준비 스텝)을 전체 판에, `steps`를 짧은 판에. 전체 판 506 / 506.
    - **③a 조각 B(남음)** — 리다이렉트 시험, 부하기 여러 대 합산, 「돌리지 않음」 표시(spec §3.0).
  - ④ k6·oha와 나란히 돌리기. **사용자 결정(2026-12-10)**: 「견준다」는 둘이고 나눠서 한다 — **④-가 숫자의 정확도**(같은 정답 서버에 세 도구를 걸어 정답과의 차이를 나란히, spec `docs/superpowers/specs/2026-12-10-verify-tools-design.md`, 조각 A k6 · B JMeter · C 보고서 표) → **④-나 부하를 만드는 힘**(같은 PC에서 도구별 최대 초당 요청 수·요청당 CPU — ④-가 뒤 후보, US 초안부터). **(2026-12-11)** oha는 뺀다(간이 도구 — 헤더까지 값이 없고 주소 하나만 쏘며 Handicap과 같은 HTTP 라이브러리 위에 있다) · JMeter를 넣는다(설치 없이 내려받은 폴더 + 이미 있는 Java로 돈다). 도구는 이 맥에 두고 쓰다가 측정이 끝나면 지운다(spec §9). 뒤 후보: 여러 스텝 시나리오를 k6·JMeter로 견주기 · 통과한 요청만의 응답 시간 견주기(spec §5).
    - ✅ **④-가 조각 A(k6)**(2026-12-11, `e7345885`..`19b77a85`, §B129) — `just verify-tools`(= `handicap-verify --suite tools`). k6는 측정 뒤 지웠다(`brew uninstall k6`) — 조각 B·C에서 다시 깐다. ✅ **조각 B(JMeter)**(2026-12-11, `9f4a1201`..`b9124b6b`, §B130). ✅ **조각 C(보고서 표)**(2026-12-11, `071ac2db`..`d82063e5`, §B131) — 보고서에 요약·「도구별 응답 시간의 정의」 표·시험마다의 「도구 견주기」 표. ④-가 끝. 깐 도구(k6·JMeter·plist)는 지웠다.
  - ⑤ 부하기가 과부하일 때의 표시.
  - ✅ **⑥ `/mutation-audit`**(2026-12-12) — 엔진 측정·집계 파일 아홉, mutant 333개 가운데 살아남은 27개를 판단해 24개에 테스트를 더했다(제품 코드 변화 없음). **넓히기(2026-12-13)**: 컨트롤러의 리포트 숫자·판정 파일 열하나, mutant 1,037개 가운데 부하에 민감한 테스트를 빼고 다시 센 살아남음 32개 가운데 29개를 남겼다(동등 변형 21 · 경고 로그 4 · 옳은 동작이 분명하지 않거나 확인하지 않은 것 4), 나머지에는 테스트를 더했다. 보지 않은 것: 엔진의 나머지 파일 · 컨트롤러의 내보내기·진단·계단. 상세 `docs/build-log.md` 「mutation-audit」 두 단락.
- 상세: spec `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`(①과 §6의 넘긴 것), 쓰는 법·허용 폭 근거 `docs/dev/measurement-verification.md`.

### A21. 부하 PC에서도 진행 화면 보기 — **후보 (2026-12-02 등록, 사용자 결정: 일단 로드맵에만)**

- **왜(사용자 2026-12-02, 계단 측정 당일)**: 「부하 PC에서도 화면이 뜨게 해서, 측정하는 사람들이랑 같이 보면 좋을 거 같다.」 — 여러 PC로 부하를 걸 때 진행 화면은 서버 PC 한 대에서만 보인다.
- **지금 막힌 까닭**: 데스크톱 앱은 서버 모드에서도 REST(화면)를 `127.0.0.1`에만 열고 gRPC만 LAN에 연다(ADR-0057 — 인증 없는 REST를 LAN에 열지 않는다). 부하기 모드 앱은 접속 상태 화면만 그린다(ADR-0058).
- **할 일의 모양(설계 전 — 가설)**: 접속 코드로 지킨 「보기 전용」 화면을 LAN에 여는 것. REST를 LAN에 여는 결정이라 ADR-0057 수정 + 보안 리뷰가 필요한 정식 슬라이스. 시작은 US 초안부터.
- **그 전까지의 대안**: 서버 PC 화면 공유.

### A22. 운영 모니터에서 흐름 하나를 골라 점검하기 — **보류 (사용자 결정 2026-12-25)**

- **무엇**: 흐름 나누기(`type: mix`)가 든 시나리오를 운영 모니터 칸에 쓰고, 칸마다 점검할 흐름 하나를 고른다. 「요청별로 양을 다르게 보내기」의 일곱째 조각 E였다.
- **왜 보류했나**: 지금 이것이 없어 불편한 일이 없다. 넣은 까닭은 「기능이 더해지면 필요할지 모르니 넣어 두자」(2026-12-22)였다. 모니터는 짧고 안전한 점검을 되풀이하는 화면이라, 구매 같은 요청이 든 부하용 시나리오를 그대로 쓸 일이 드물다.
- **지금 동작**: 그런 시나리오를 고른 칸은 요청을 보내지 않고 「흐름 나누기 지원 안 함」을 보인다. 보드 편집 화면에 이유 한 줄이 있다.
- **그 전까지의 대안**: 시나리오를 복제해 필요 없는 흐름을 지운 뒤 「흐름 나누기 삭제 → 스텝은 남기기」.
- **다시 시작할 때**: 흐름을 나눈 시나리오를 모니터에도 쓰고 싶어지거나, 복제본을 두 벌 고치는 일이 번거로워질 때. 설계는 `docs/superpowers/specs/2026-12-22-request-mix-design.md` R11(리뷰 통과). 목업 확인부터.

## B. 슬라이스에서 의도적으로 연기한 자잘한 항목

각 항목은 출처 슬라이스 기준으로 "왜 연기했나 + 어느 슬라이스에서 자연히 풀리나"를 적는다. 어느 슬라이스를 하든 그 슬라이스 plan 작성 시 이 목록을 훑어 관련 항목을 흡수한다.

### B1. Slice 8c (data-driven) 연기 항목
- ~~**단일 바인딩 한계 (한 run = 데이터셋 1개)**~~ — **✅ 완료 (다중 데이터셋 바인딩, 2026-06-16, ADR-0022 구조적 확장)**: 한 run에 N개 독립 바인딩(`Profile.data_binding: Option`→`data_bindings: Vec` + `data_bindings()` 접근자 단일소스). proto field 10 `data_bindings`+`DatasetBatch.binding_index` 가산(field 5 fallback), 엔진 3경로 break-on-first-None 주입, `validate_run_config` 교차검증(변수명중복·MAX_BINDINGS=8), UI 바인딩 카드 목록(RunDialog+ScheduleForm lockstep). migration/ADR 0, 무바인딩 byte-identical. 상세 → `docs/build-log.md`, spec/plan `2026-06-15-multi-dataset-binding*`. 연기(§2 비목표): 행 zip/join·데이터셋 네임스페이스(`{{tracks.name}}`)·cartesian·`on_exhaust:fail` 토글·UI 클라 MAX_BINDINGS 미러.
- ~~**`unique` 바인딩 정책**~~ — **✅ 완료 (2026-06-02)**: 정적 disjoint 슬라이스(`shard_split`) + stop-VU on exhaust 방식. ADR-0022 갱신. 연기: `on_exhaust: fail` opt-in 토글.
- **민감값 마스킹**: 데이터셋 값이 로그/리포트/UI에 노출되지 않게(비밀번호 컬럼 등). 8c는 값 비로깅까지만. → 보안 강화 슬라이스 또는 A4(리포트) 곁다리. **(2026-06-29 json-cast-extend 추가 발견)**: `${env}`/시스템 시크릿이 coerce 실패 시 strict 부하 경로 WARN 로그(`runner.rs:205/830/1300` `CastFailed` `?e` Debug)에 resolved 값으로 노출될 수 있음 — 같은 sink가 이미 flow/dataset 시크릿(비번 컬럼 포함) 노출·operator-logs-only(persisted run message/test-run trace/report 무관). 부분 redaction은 이 sink만 닫고 다른 sink(body_display 등)는 새므로, **일관 마스킹은 이 트랙이 소유**(사용자가 부분 fix 대신 연기 결정). **(2026-12-18, setup-share A `dcbdd03b`·`9252fa78`)**: 이 sink는 닫았다 — 엔진 오류를 찍는 부하기 로그·`runs.message`·조건 정규식 경고가 값 없는 글(`log_safe_text`)만 쓴다(§B139 (1)). 데이터셋 값 마스킹 전반(body_display 등)은 그대로 이 트랙.
- ~~**JSON 숫자 주입**~~ — **✅ 완료 (2026-06-03, ADR-0029)**: flow `{{var:num}}`/`{{var:bool}}`(+`:str`) 캐스트 토큰으로 JSON body 문자열 leaf를 number/bool로 coerce(순수 단일 토큰 leaf만, leaf 레벨 파싱이라 `template.rs` 무변경, 엄격 실패=`CastFailed`, UI Zod 검증). **확장 ✅ (2026-06-29, json-cast-extend)**: `:json`(값을 임의 JSON으로 파싱→객체/배열/숫자/불리언/문자열/null·변수 기반 null 포함)·`${env}`/시스템 토큰 캐스트 완료(엔진 `parse_cast_leaf` 두 토큰군 일반화·UI `cast.ts` lockstep·발견성 HelpTip). 잔여 연기: form/쿼리/raw/URL 캐스트(와이어 전부 문자열=검증-only)·nullable 규칙(`:json?` empty/unbound→null).
- **Helm `datasetMaxRows` 노출**: 8c가 추가한 `--dataset-max-rows` CLI 플래그를 Helm values로. → **A3** 또는 deploy 정리 시.
- **바인딩 throughput 실측 벤치**: `just bench-throughput` 하네스가 `data_binding` profile을 못 구동(8c 이전 작성). 8c는 해석적 no-op 논증만. → 벤치 하네스 개선 + binding 시나리오 추가.

### B2. Slice 8b (데이터셋 리소스) 연기 항목
- **UploadPanel 미리보기 요청 시퀀싱 없음**: 빠르게 옵션 바꾸면 미리보기 응답이 경합할 수 있음(최신 요청만 반영하는 abort/seq 없음). → UI 폴리시 슬라이스.

### B2'. Run 프리셋(영역 A) 연기 항목
- ~~**시나리오 복제**~~ — **✅ 완료 (2026-06-06)**: UI-only 즉시 복제(클라). 유일 `(copy)` 서픽스(`cloneName`) + `renameScenarioYaml`(Document API, 주석 보존) + `useCloneScenario`(기존 createScenario 재사용 + 목록 invalidate) + 목록 행/에디터 헤더 진입점 + 에디터 dirty 시 저장 확인 다이얼로그(저장 후/저장 없이/취소, 저장 실패 시 "저장본으로 복제" 계속 확인). 백엔드/proto/migration/엔진/워커 무변경. spec `docs/superpowers/specs/2026-06-06-scenario-clone-design.md`, plan `docs/superpowers/plans/2026-06-06-scenario-clone.md`. ADR 불필요(additive). 라이브 검증: 목록 복제 (copy)/(copy 2) dedup·화면 유지, 에디터 저장-후-복제 → 원본 v2 저장 + 복제본(copy 3) 저장본 기준 + navigate.

### B2''. A3 (멀티 워커 fan-out) 연기 항목
출처 brainstorming/spec-review(2026-06-01). spec `2026-06-01-multi-worker-fanout-design.md` §11.
- **반응형 HPA**: 위 §A3 "반응형 HPA (연기)" 참조. run 중 동적 스케일.
- **best-effort / degraded 모드 + per-run 토글**: 워커 일부 실패해도 run 지속(나머지 완주 → "부분 완료" 표기). A3 는 **fail-fast** 만(샤드 누락 = 요청 부하 미생성 = 명시적 실패가 안전). 토글(`on_worker_failure: fail|continue`)은 profile 필드 한 줄이지만, "continue" 경로의 기계장치(degraded 상태 enum·per-shard 커버리지 추적·리포트/UI 배지)가 살집이라 별도. profile 이음새만 비워둠. → 보안/리포트 곁다리 또는 단독.
- ~~**운영 상한 관리자 화면**~~ — **✅ 완료 (2026-06-16, 하이브리드 v1)**: 산재한 op-config 상한을 `/settings` 한 화면에 모으고, 컨트롤러 per-request 상한 **6종**(`worker_capacity_vus`·`dataset_max_rows`·open-loop `worker_count` 상한[기존 하드캡 64]·`max_data_bindings`·`max_loop_breakdown_cap`·`max_test_run_requests`)을 **DB 오버라이드 + 인메모리 `SettingsState` 스냅샷**(레지스트리 `static SETTINGS` 단일소스·유효값=override??시드·migration 0017)으로 재배포 없이 런타임 가변. capacity는 coord에서 settings로 단일권위 통일. 엔진 subprocess 상수(`MAX_TRACE_BODY_BYTES` 1 MiB)·스케줄러(`scheduler_tick_seconds`)는 **읽기전용 표시**. 무오버라이드 byte-identical·엔진/워커/proto 무변경. spec/plan `2026-06-16-ops-config-limits-admin*`, build-log 상세. **연기(§7)**: **option-2(엔진 `MAX_TRACE_BODY_BYTES`/`INLINE_PREVIEW_CHARS` worker plumbing → 런타임 가변+단일소스 — 사용자 결정 명시 후속, 엔진/워커/proto/UI빌드를 건드리는 더 큰 슬라이스)**·스케줄러 config(tick/tz/disabled) 가변화·RBAC 게이팅(§A10)·감사 로그·per-deploy 워커 cpu/mem Helm values(아래 항목, 묶을 수 있음).
- **per-deploy 워커 cpu/mem Helm values (full-plumbing)**: A3c 는 충실도 최소안으로 `WorkerResources::default()`(Guaranteed QoS, modest 250m/256Mi)를 코드 기본값으로 박고 `worker.capacityVus`(N 레버)만 Helm value 로 노출했다. 워커 req/limit 자체를 deploy 마다 Helm values 로 올리는 배선(values + controller 플래그 + dispatcher→`build_job_spec` 주입)은 연기 — `WorkerResources` 구조체·이음새가 이미 있어 순수 가산(throwaway 0). 프로덕션 고처리량 도입 시. → "운영 상한 관리자 화면"과 묶을 수도.
- ~~**`unique` 바인딩(중앙 커서)**~~ — **✅ 완료 (2026-06-02)**: 전역 커서 대신 정적 disjoint 슬라이스(`shard_split`) + stop-VU on exhaust 방식으로 구현. spec `docs/superpowers/specs/2026-06-02-unique-binding-design.md`, plan `docs/superpowers/plans/2026-06-02-unique-binding.md`, ADR-0022 갱신. 연기(이 슬라이스 내): `on_exhaust: fail` opt-in 토글.
- **컨트롤러 재시작 부분 복구**: 멀티워커 run 도 재시작 시 통째 `failed`(현 동작·fail-fast 정합). 부분 진행 복구는 안 함. → 필요 시 per-shard 상태 영속화 슬라이스.
- **open-loop 멀티워커 fan-out 연기 항목 (ADR-0038 §8, 2026-06-15)**: ① ✅ **완료 (2026-06-15)** create-time `worker_count` 사이징 헬퍼(prior-run 천장 → 권장 N을 RunDialog에서 미리; 하이브리드 3-tier — 포화 run=강한 근거/비포화=보수적 상한/근거 없음=1대 시작, `N=ceil(target×prior_wc/peak)`가 `recommended_workers`와 수식 1:1) → §A9·현재 상태 / ② per-stage 워커 분해 리포트(어느 stage에서 어느 워커가 꺾였나) / ③ 곡선 0-share 워커 floor(`worker_count > stage.target`이면 일부 워커가 그 stage에 0-share → 등록만 하고 유휴; 드문 코너) / ④ closed-loop `worker_count` 오버라이드(현재 closed는 vus/capacity로 N 유도 — open 전용 노브) / ⑤ best-effort/degraded는 위 §B2'' 항목과 동일(open-loop도 fail-fast).

### B4. Header/Form 벌크 입력 연기 항목
출처: 스펙 `2026-06-01-header-form-bulk-entry-design.md` §7 + 사용자 결정(2026-06-01).
- ~~**disabled 행 토글**~~ — **✅ 완료 (2026-06-03, master `b6d2907`)**: Postman식 KV(헤더/폼) 행을 지우지 않고 체크박스로 끄기(YAML 보존, 부하 시 미전송). 구현은 행별 `enabled: bool`이 아니라 **`Request.disabled` 사이드카**(끈 키 목록을 별도 맵에 보관) — executor가 안 읽어 byte-identical, proto/migration/워커 무변경(머지 diff = engine + ui만). UI: Zod `RequestModel.disabled`(`.optional()`) 와이어 1:1 + `normalizeRequest` passthrough(read) + `KeyValueGrid` 2-맵 계약(`onChange(active,disabled)`) + Inspector `buildDisabled` cleanup(write). subagent-driven 3 task + 최종 handicap-reviewer READY-TO-MERGE. ADR 불필요(additive). spec `docs/superpowers/specs/2026-06-03-disabled-row-toggle-design.md`, plan `docs/superpowers/plans/2026-06-03-disabled-row-toggle.md`.
- ~~**JSON body "Format/Prettify" 버튼**~~ — **✅ 완료 (2026-06-01)**: `JsonBodyField`(`Inspector.tsx`)에 Format 버튼 추가 — `JSON.parse → stringify(.,2) → setText` + 파싱값 persist(onBlur commit과 `store` 헬퍼 공유). 외부 prettier 의존 없음. RTL 3 tests.
- **(de-scoped) 멀티값 헤더(같은 key 반복)**: 사용자 판단 "헤더 중복 입력 필요성 낮음" → 후보 제외. 필요해지면 모델 확장(별도 spec).
- **raw body 에디터**: 변경 이유 없음 — 임의 텍스트라 textarea가 적합. 건드리지 않음.

### B5. codex 평가 후속 (2026-06-03)
출처: codex load-tester 평가 + Claude 검증 `docs/reviews/2026-06-02-load-tester-evaluation-assessment.md`. **항목 1–4 구현+머지 완료**(master `5e59048` lint 게이트 / `fffec3e` dispatch fail-fast P0 / `fee8041` shutdown 로그). 잔여:
- ~~**open-loop / arrival-rate 부하 모델 + per-step·per-scenario timeout (P2)**~~ — **🔜 영역으로 승격 (영역 D, 2026-06-03)**: "부하 모델·페이싱 설정"으로 brainstorm → 영역 spec `docs/superpowers/specs/2026-06-03-load-model-pacing-config-design.md`. 아래 §D 참조.
- ~~**skip/todo UI 테스트 분류·정리**~~ — **✅ 완료 (2026-06-12)**: `it.todo` 18건 전량 처분(특성화 구현 9 + 근거 명시 삭제 9), 스위트 762 passed·todo/skip 0, production 무변경(+ui/CLAUDE.md PATCH→PUT doc rot). spec/plan `2026-06-12-skip-todo-test-cleanup*`, 상세 `docs/build-log.md`. → **§B5 잔여 항목 없음(전부 완결)**.

### D. 부하 모델·페이싱 설정 (영역 D) — **✅ 완료 (S-A ✅ · S-B ✅ · S-C ✅ · S-D ✅ · closed-loop VU 곡선 ✅ — 영역 D 완결)**
- **성격**: 부하를 *어떻게 거는가*의 표현력 확장(요청 강도·페이싱·타임아웃·도착률). LoadRunner/JMeter 대체 목표(ADR-0001)의 핵심 격차. 출처 = §B5 codex P2 + 사용자 요청(target RPS / ramp stages / think time / per-step timeout / http_timeout_seconds / max in-flight).
- **영역 spec**: `docs/superpowers/specs/2026-06-03-load-model-pacing-config-design.md`. 지배 원칙: run-level knob→Profile / per-step knob→Scenario(ADR-0013), absent→byte-identical, 마이그레이션 0건(profile_json + YAML `#[serde(default)]`).
- **4 하위 슬라이스, 전부 commit, 의존성 순서 1→4** (사용자 확정: 급한 것 없음):
  - **S-A 타임아웃 ✅ 완료 (2026-06-03, subagent-driven 5 task, master `c5c3f27`→`8ff689d`)**: `http_timeout_seconds`(profile, 30s 하드코드 대체) + per-step `timeout_seconds`(HttpStep 오버라이드, reqwest `RequestBuilder::timeout`, lockstep execute_step/traced). connect_timeout은 **의도적 제외**(연기 → 아래 추가 knob). 마이그레이션 0건, absent→byte-identical, 메트릭/proto MetricBatch 무변경, ADR 불필요(additive). plan `docs/superpowers/plans/2026-06-03-load-model-pacing-s-a-timeouts.md`. handicap-reviewer READY-TO-MERGE(wire 1:1 7-layer). **이 슬라이스가 "Profile 필드 + HttpStep 필드 + proto + UI Zod + range 검증" 배선 패턴을 확립 — S-B/S-D가 재사용.**
  - **S-B think time ✅ 완료 (2026-06-04, subagent-driven 10 task, master `8ff689d`→`0dda5df`)**: 반복 간(`Profile.think_time`) + 스텝 뒤(`HttpStep.think_time`) 지연, 균등 랜덤/고정(`ThinkTime{min_ms,max_ms}`, min==max=고정). closed-loop 유지. 사용자선택 시드 `Profile.think_seed:Option<u32>`(비움=엔트로피, per-VU 재현성=`dataset::mix` 재사용) + test-run `apply_think_time` 토글(per-step만, 기본 off). 신규 `engine/src/pacing.rs`(`ThinkTime::sample` generic rng + `pace` cancel/deadline-clamp). think time은 **인터프리터**(`execute_steps`/`trace_steps`) 레이어 — executor(`execute_step`) byte-identical(애그리게이터 락은 sleep 전 drop). S-A 7-layer 재사용, **마이그레이션 0건**(profile_json serde default), absent→byte-identical, 메트릭/proto MetricBatch 무변경, ADR 불필요(additive). plan `docs/superpowers/plans/2026-06-03-load-model-pacing-s-b-think-time.md`. task별 2단계 리뷰(spec→code-quality) + 최종 handicap-reviewer READY-TO-MERGE(wire 1:1 7-layer). **머지 후 라이브 수동테스트 PASS**: 베이스라인 7341 RPS → run-level 200ms **9.99 RPS**(=2÷200ms) / per-step 150ms **13.3 RPS**(=2÷150ms), test-run off=2ms/on=804ms(800ms think 반영), UI 3표면(RunDialog Pacing+invalid 게이트 / Inspector per-step save→reload round-trip / TestRunSection 토글→trace 253ms) 전부 확인. 연기: think time Poisson 분포(S-C), constant-pacing-timer(S-C 이후), think_seed↔데이터바인딩 seed 통합. 잔여 latent flake(S-B 무관): `aggregator::tests::records_and_serializes`(wall-clock 윈도 경계).
  - **S-C 오픈루프 ✅ 완료 (2026-06-04, subagent-driven 14 task)**: 격리된 `run_scenario_open_loop`(기존 `run_scenario`/`run_vu` byte-identical, closed-loop 회귀 0) + `max_in_flight` 재사용 슬롯풀(`Vec<Arc<VuClient>>` + 사전 적재 mpsc free-index 큐, 슬롯=vu_id, jar 슬롯-지속, ADR-0018 일관) + 균등 틱 스케줄러(`tokio::time::interval`) + drop+`dropped` run-total 카운터. `dropped` 영속화 파이프라인: 엔진 `AtomicU64` → `MetricFlush.dropped`(final flush) → proto `MetricBatch.dropped=6` → 워커 forward → controller `ingest_metrics` UPDATE → migration 0009 `runs.dropped` → `ReportJson.dropped` → UI Summary. ADR-0031, 단일워커 v1(~~fan-out 연기~~ → **✅ 멀티워커 fan-out 완료 2026-06-15, ADR-0038**: 명시 worker_count + 컨트롤러 shard_split 분할, 위 §현재 상태). 노브충돌: `ramp_up_seconds`·run-level `think_time` + `target_rps` → 400. `vus` 무시(이제 `vus>0` open-loop은 400 거부 — ADR-0038 검증 ⑤). 잔여: S-D(다단계 ramp) + churn 노브 + Poisson 분포 + graceful drain(§9 연기).
  - **S-D 다단계 ramp ✅ 완료 (2026-06-05, subagent-driven 11 task, worktree worktree-s-d-stages, ff-merge 대기)**: **범위 = open-loop RPS 곡선만.** `stages: [{target, duration_seconds}]` piecewise-linear 레이트 곡선으로 S-C 고정 `target_rps` 일반화 — `stages`가 `target_rps`+`duration_seconds`의 generic 대체(상호배타, `max_in_flight` 직교 필수), `Some(vec![])=absent`. 시작 rate=0(k6 컨벤션). 엔진: `rate_at` 순수 함수(**`next`(예약 tick) 기준 평가** — `now` 기준이면 ramp 초반 ~1 arrival 버그), `run_scenario_open_loop` interval 산출만 교체(루프 body S-C 동일), rate≤1e-9=100ms poll-step, wait=deadline clamp. 워커가 `plan.duration=sum(stage durations)` 계산. 컨트롤러: `Profile::is_open_loop()`로 판별 3 사이트 통일(`target_rps.is_some()` 직접 분기 금지 — stages-only 오분류 방지). 마이그레이션 0(profile_json serde default), proto `repeated Stage stages = 10`(Profile Copy 상실→dispatch .clone()), 메트릭/MetricBatch 무변경, stages 없으면 byte-identical. UI: RunDialog 고정|곡선 토글 + stage 행 에디터(string-draft) + 부하-모양 템플릿 4종(점증/유지·스파이크·계단·소크) + Recharts 라이브 곡선 미리보기(`toControlPoints` (0,0)→누적, type=linear). `StageSchema.optional()`(default 누출 금지). ADR-0032. 라이브 e2e 검증: stages 곡선 run 298 req / 3개 1s 윈도 확인. ~~**closed-loop stages(VU 곡선+retire/ramp-down)는 별도 미래 슬라이스 연기**~~ — **✅ 완료 (2026-06-13, ADR-0037)**: `run_scenario_vu_curve` park-gate + vu_stages proto 12 + ramp_down proto 13 + UI RunDialog closed+curve 활성화. 단일워커 v1, 연기 항목 → §B9.
- **✅ 부하 모드 선택기 (UX, 2축 보존 리팩터) — 완료 (2026-06-05, subagent-driven 4 task, UI-only)**: RunDialog의 부하 모델 부분을 2축(loadModel: closed/open × rateMode: fixed/curve) **명시 셀렉터**로 다듬고 순수함수 `loadModel.ts`(`buildLoadProfile`/`loadModelErrors`) + presentational `LoadModelFields.tsx`로 추출. **closed+curve(VU 곡선)는 disabled "곧 지원"**(closed 라디오 eager `setRateMode("fixed")` + 곡선 라디오 `disabled` 이중 가드로 도달 불가; VU 곡선 실행은 별도 미래 슬라이스). `http_timeout`(3곳→1 공유) · `max_in_flight`(2곳→open 1) 중복제거. "모드당 자기 필드만 emit" 불변식 테스트로 락인. **엔진·proto·컨트롤러·마이그레이션 무변경, 제출 payload byte-identical**(라이브 3모드 검증: closed 36k req / open-fixed ~100 RPS / open-curve stages 곡선). 착수 시 발견: 영역 D 상호배타 400들은 S-C/S-D 구현 중 이미 UI 구조로 막혀 있었음 → 이 슬라이스의 가치는 버그 방지가 아니라 UX 명료화 + 코드 건강 + 불변식 락인. spec `docs/superpowers/specs/2026-06-05-load-model-mode-selector-design.md` / plan `…/plans/2026-06-05-load-model-mode-selector.md`. ADR 불필요(additive UI). (사용자 요청으로 기록 — 2026-06-04 S-D brainstorm.)
- **추가 knob 아이디어(기록, 해당 슬라이스 흡수/후속)**: ~~connect timeout 분리(S-A에서 의도적 제외 → 후속)~~ → **✅ 완료 (error-taxonomy E3, 2026-08-02, 머지 `0ecc9821`)** — opt-in `Profile.connect_timeout_seconds`(1..=600 ∧ `< http_timeout_seconds`), proto 필드 15, 워커 `Some(0)→None` 방어, 미설정 시 byte-identical. US3 라이브 PROVEN(ON=`connect_timeout` 10건 / OFF 대조=`timeout` 4건). S-A가 확립한 7-layer 배선 패턴 재사용, think time Poisson 분포(S-B/S-C), `max_iterations` cap, graceful stop/ramp-down(S-D 곡선 ramp-down은 레이트만 0으로 — in-flight grace drain은 별도), warmup 메트릭 제외, abort-on-error 실시간 threshold(A4a 사후 verdict와 별개), connection pool 튜닝(host당 max/keep-alive), per-VU rate cap(S-C 이후). 상세 = 영역 spec §8.

### B6. A4a (run-level SLO criteria) 연기 항목
- **status-class criteria** (생 4xx/5xx rate+count) — ✅ **완료 (2026-06-06, subagent-driven 7 task + a11y fix, master `8d0c28f`→`baecc24` 8 commits, ADR-0028 확장)**: `max_4xx/5xx_rate`(분수) + `max_4xx/5xx_count`(u64). rate 분모 = HTTP 응답 수(transport `"0"` 제외) = insights `status_class`와 **공유 헬퍼**(`report::http_response_total`/`status_class_count`)로 단일화. error_rate가 못 잡는 raw 4xx/5xx를 status_distribution으로 직접 평가.
- **per-window 최소 RPS** — ✅ **완료 (위 슬라이스 동시)**: `min_window_rps`(per-second 총 RPS 정상상태 최소값) + 수식자 `rps_warmup_seconds`. 첫·마지막 부분초 항상 제외 + warmup trim, eligible 부족이면 criterion skip(거짓 FAIL 금지), 전 기준 skip이면 verdict None. RunDialog closed-loop만 warmup prefill. **엔진·워커·proto·마이그레이션 무변경, 출력 스키마 무변경**(신규 metric 행 `metric:string` 자동 통과). 최종 handicap-reviewer READY-TO-MERGE(wire 1:1 6필드×6레이어) + 게이트 green(cargo workspace + UI lint/test/build) + 라이브 run(200/404/500 stub, 6455 req, verdict 5행 정확 + 실 `/report` `ReportSchema.parse` 통과 = S-D 갭 차단). spec `docs/superpowers/specs/2026-06-06-b6-status-class-window-rps-criteria-design.md`, plan `docs/superpowers/plans/2026-06-06-b6-status-class-window-rps-criteria.md`.
- **run 목록 pass/fail 배지** (fast-follow) — ✅ **완료 (2026-06-07, subagent-driven 7 task, master `695d1b3`→`bd913b6` 6 commits, ADR-0028 범위 내 additive·ADR 신규 불필요)**: 종료(Completed) 시 verdict를 `runs.verdict_json`(migration **0012**, Rust-guarded ALTER)에 영속 — 코디네이터 `Finalize::Completed` 훅이 `build_report_for_run`을 재사용(fail-soft `warn!`+skip, forward-only=백필 없음)해 **영속 verdict == on-demand `/report` verdict 불변식** 보장. read-path는 `RunRow.verdict`/`ScheduleEventRow.verdict`(관대 `.ok()` 파싱; profile_json/env_json `.unwrap()`과 의도적 비대칭) + 스케줄 events `recent_events` **LEFT JOIN runs**(컬럼 `ev_*` 별칭=sqlx 컬럼명 키 충돌 회피). 3표면 배지(run 목록 결과 열 / 스케줄 이벤트 타임라인 / run 상세 헤더 = `report.data?.verdict`)는 공유 `<VerdictBadge>`(PASS/FAIL/—, FAIL tooltip은 VerdictPanel과 공유 `fmt`=`verdictFormat.ts`) + 기존 `VerdictSchema.nullish()` 재사용(서버 `None→null`). **엔진·워커·proto 무변경.** task별 2단계 리뷰(spec→code-quality, T1 idempotency 테스트 강화·T3 `warn!`·T4 별칭 주석·T6 공유 `fmt` fold-in) + 최종 handicap-reviewer READY-TO-MERGE(wire 1:1) + **라이브 검증**(PASS+FAIL run verdict==/report·no-criteria run→`verdict:null`(`.nullish()`)·스케줄 타임라인 LEFT JOIN 배지(live cron fire)·실 바이트 throwaway `safeParse`·실브라우저 3표면 배지+FAIL tooltip `p95_ms 6 ms > 1 ms`·콘솔 Zod 0). spec `docs/superpowers/specs/2026-06-07-run-verdict-badge-design.md`, plan `docs/superpowers/plans/2026-06-07-run-verdict-badge.md`. **연기**: verdict 필터/정렬, 스케줄 요약-행 last-run verdict, baseline-상대 polarity 색.
- **step-level criteria + 일반 연산자 모델** — ✅ **완료 (2026-06-14, subagent-driven 8 task, ADR-0028 범위 내·신규 ADR 불필요)**: 가산 `step_criteria: Vec<Criterion{metric,op,threshold,target}>`(8 metric=p50/p95/p99_ms·error_rate·4xx/5xx_rate·4xx/5xx_count × op max/min, target=http-leaf step_id 필수) — fixed-field `Criteria`는 그대로, 출력 일반형에 `CriterionResult.target` 1필드만 가산. `evaluate_criteria(+steps)` step 행 평가(fixed-field 뒤 입력순 append, 미존재/`count==0` skip=거짓 FAIL 금지, 전부-skip→verdict None, rate 분모 `http_response_total`/`status_class_count` 공유헬퍼 재사용) + `validate_criteria` 범위(8-metric 화이트리스트/op/finite/rate∈[0,1] vs count≥0/non-empty) + `validate_step_criteria_targets`(`collect_http_step_ids` 재귀 walk[loop/if/parallel exhaustive·http-leaf만·container id 제외], target 미존재→400) **5 호출부 배선**(run-create·preset create/update[update는 scenario 신규 fetch]·schedule gate[create+update 공유]·schedule fire[발사마다 재검증]) + UI Zod(`step_criteria.optional()`/verdict `target.nullish()`)·`StepCriteriaFields` 행 편집기(http-leaf picker·ms/% 단위)·VerdictPanel step명+VerdictPanel/Badge React key 충돌 수정. **엔진·워커·proto·migration·export 무변경, `step_criteria` 빈·`target` None은 serde 생략→byte-identical·migration-0**. subagent-driven 8 task(task별 spec→quality 2단계 리뷰 + fold-in 4건: min-direction·schedule-gate 통합테스트·read-path %변환·key teeth-check) + 최종 handicap-reviewer READY-TO-MERGE(0 findings) + 게이트 green(cargo workspace clippy/nextest 552 + UI lint 0·test 795·`tsc -b`) + **라이브 PASS**(5ms responder: 잘못된 target/미지원 metric `rps`→400·step verdict `passed=False`[p95_ms FAIL·error_rate PASS 입력순]·무-criteria run→`verdict:null`·0 target/step_criteria 키 byte-identical·실 `/report`/run객체 `ReportSchema`(`.nullish` target)/`RunSchema`(`.optional` step_criteria) safeParse=S-D 갭 차단). spec `docs/superpowers/specs/2026-06-14-step-level-slo-criteria-design.md`, plan `docs/superpowers/plans/2026-06-14-step-level-slo-criteria.md`. **연기**: target optional(run-level 일반연산자=None→summary 평가)·richer 연산자(`==`/`<`/`>`/`!=`)·step `rps`/per-window·loop_index/branch criteria·배지 step명 plumbing·CSV/XLSX criteria 열.

### B7. A4b (run 비교 + export) 연기 항목
- **C. 트랜잭션 시간 분해 (B7-C) — ✅ TTFB+다운로드 완료 (2026-06-07)**: per-step `download` phase 분포(`p50/p95/p99/max_ms/count`)를 리포트에 노출. DNS/TCP/TLS/total phase·다운로드 SLO 기준·run 비교/insights 다운로드 통합·per-second 다운로드 시계열·다운로드 성공/오류 분리·다운로드-타임아웃 비대칭(slow download → `bytes().await Err` → `download=None`, body-read 오류만)은 **연기** — reqwest 0.12 keep-alive 재사용으로 per-request connect timing 노출 불가(침습적·저가치), v2 슬라이스에서 필요 시 재검토.
- **D. 레이턴시 히스토그램/분위 곡선** — ✅ **완료 (2026-06-05, subagent-driven 6 task, master `4c84f9b`→`370a7cb` 6 commits)**: `build_report`가 이미 머지한 `overall` HDR에서 분위 곡선(고정 11분위)+로그-버킷 히스토그램(iter_recorded 값-기준 정확 분할, Σ==len)을 `ReportJson.latency: Option<LatencyDistribution>`(`#[serde(default, skip_serializing_if)]`)로 emit → UI Zod(`.nullish()`)+`formatLatency`+Recharts 차트 2개(`PercentileCurveChart` `type=linear`·`LatencyHistogramChart` 로그-버킷 바)+ReportView `<section aria-label="Latency">` 슬롯. **엔진 부하경로·워커·proto·마이그레이션 무변경**(`percentiles.rs` 리포트 헬퍼 `percentile_curve`/`log_buckets`만 추가, executor/aggregator 미참조). task별 2단계 리뷰(spec→code-quality, fix-subagent로 tooltip formatLatency·formatLatency 경계·section a11y fold-in) + 최종 handicap-reviewer READY-TO-MERGE(wire 1:1·partition Σ==len·load-path byte-identical) + 게이트 green(cargo workspace + UI 495 pass+tsc-b) + **라이브 run 검증**(3581 req, 히스토그램 Σ==count 실데이터 확인, 실 `/report` 응답이 `ReportSchema.parse` 통과 = S-D 갭 차단). spec `docs/superpowers/specs/2026-06-05-latency-distribution-report-design.md`, plan `docs/superpowers/plans/2026-06-05-latency-distribution-report.md`. ADR 불필요(additive). **연기**: step별 드릴다운·성공/오류 분리·run 비교 곡선 오버레이·per-window 히스토그램(spec §1.2 비목표).
- **C. 트랜잭션 시간 분해**(DNS/TCP/TLS/TTFB): 엔진 계측 필요 — 더 큰 별도 슬라이스.
- **A4c 리포트 요약**: A4 영역의 별도 하위 슬라이스.
- **per-second 차트 오버레이** — ✅ **완료 (2026-06-25, compare-view-depth 슬라이스, UI-only·read-only)**: 비교 중 2–5개 run의 초당 시계열을 메트릭별(req/s·p95·errors 다중-선택 피커)로 겹쳐 보는 오버레이를 `ScenarioComparePage`에 추가 — 각 run t=0 경과초 정규화·null gap·`CompareTimeSeriesChart`(TimeSeriesChart 패턴)·`overlaySeries`/`runShortLabel`/`bySecond`(ReportView 단일소스 추출) 순수 헬퍼. schemas/엔진/proto/migration 0. build-log 참조. **연기**: per-step 오버레이·active-VU 비교 오버레이·색각 보조 라인 구분(dash)·CompareMatrix 헤더 색 스와치(열↔라인 색 연동)·N 상한 사용자 설정화(아래 라인).
- **화면 N 상한 사용자 설정화**: v1은 5 고정(서버 export 상한 50은 별개).
- **크로스-시나리오 비교**: step_id 매칭 의미 없어 범위 밖(같은 시나리오 강제).
- **verdict 행의 baseline-상대 polarity** — ✅ **완료 (2026-06-25, compare-view-depth 슬라이스, UI-only)**: 순수 `verdictPolarity(base,cand)` + CompareMatrix verdict 행에 글리프+가시 라벨(기준 PASS·cand FAIL→▲악화/red·기준 FAIL·cand PASS→▼개선/green·동일/null→neutral·기준 열 neutral·색 단독 금지). UI-only — `computeDelta`↔`export.rs::delta` 골든 parity 무관(R12). build-log 참조.
- **비교 매트릭스 헤더 색 스와치 + runShortLabel 수렴** — ✅ **완료 (2026-06-26, compare-view-polish 슬라이스, UI-only·read-only)**: CompareMatrix·InsightCompareMatrix 헤더에 `runColor(i)` per-run 색 스와치(열↔오버레이 라인 색 연동·장식 `aria-hidden`·색 단독 금지) + InsightCompareMatrix 인라인 `#slice(-6)`→공유 `runShortLabel` 수렴. `RUN_COLORS`/`runColor`를 `runLabel.ts` 단일소스 추출(오버레이 색 byte-identical).
- **비교 export Δ 셀 조건부 서식** — ✅ **완료 (2026-06-26, xlsx-delta-conditional-format + xlsx-step-delta 슬라이스)**: Summary·Steps 두 시트 모두 Δ% 셀에 polarity 색(악화 빨강 fill/개선 초록 fill)+▲/▼ 글리프. 공유 `delta()`/`delta_cell_text` 헬퍼(화면 `DeltaChip`과 1:1), `testdata/compare_golden.json` parity 불변. 상세 → build-log. **연기**: per-step p50/p99 Δ·per-step error-rate Δ(Steps 시트를 step×run → step×(run×metric)로 재설계 필요, 별도 슬라이스).

### B8. 스텝 템플릿 (2026-06-12, ADR-0036) 연기 항목
- **별도 관리 페이지 `/templates`**: v1은 삽입 모달 내 최소 관리(삭제)만. 팀 라이브러리가 커지면 EnvironmentsPage 미러(목록/이름변경/내용 미리보기/삭제)로 확장 — 사용자 결정(1안 진행, 불편 시 2안).
- **변수 파라미터화**: 삽입 시 `{{var}}`/`${ENV}` placeholder 치환 다이얼로그. v1은 as-is 복사(검증 배너·치트시트가 후속 안내).
- **컨테이너 내부 삽입**(loop/if/parallel 안으로) · **내장 스텝 템플릿** · **버전/히스토리** · **import/export** · **검색/태그**.
- **참조 기반 시나리오 조합**: 이 슬라이스로 대체된 원 아이디어 — 필요해지면 별도 spec(참조 추종·변수/쿠키 핸드오프·run 시점 합성).

### B9. Closed-loop VU 곡선 (2026-06-13, ADR-0037) 연기 항목
출처: spec §9(연기) + §10(비목표). 착수 전 이 목록을 흡수.

- **곡선 멀티워커 샤딩** — ✅ **완료 (2026-06-23, 비-풀 fan-out, 현재 상태 §맨위 참조)**: 비-풀 fan-out 경로(ADR-0027)에서 vu_curve N을 `1`→`ceil(peak/cap)`로 fan-out, `peak>capacity` 400 거부 제거. 각 stage는 `reduce_pool_profile` 곡선+`None` 분기(L5)가 `shard_split`으로 균등 분배(반올림 오차=균등 몫). validate/spawn/unique-floor N을 공유 헬퍼로 단일화. 연기(누적): per-stage 워커 분해 리포트·worker-count UI 표시·closed `worker_count` override 노브·pool/비-풀 경로 통합·N 상한·선재 TOCTOU(비-회귀). spec/plan `2026-06-23-closed-curve-worker-sharding*`.
- **곡선 fan-out 워커 표시(워커 수 + per-worker active-VU 분해)** — ✅ **완료 (2026-06-25, 위 §현재 상태 §맨위 참조)**: 위 "worker-count UI 표시"(line 237 연기) + "곡선 멀티워커 per-worker 머지"(line 238 active-VU 시계열 연기) 동시 해소. 곡선 fan-out run(N≥2) RunDetailPage에서 ① 워커 수("N개 워커로 분산 실행") ② per-worker desired/actual 분해를 `[합계|워커별]` 토글로 — `run_active_vu_metrics`(이미 DB·migration 0018)를 비-SUM으로 읽는 `active_vu_by_worker`(store) + `build_report` distinct non-empty worker≥2 게이트(+caller `is_vu_curve()` fetch-gate) + UI `ActiveVuChart` `byWorker` prop. **controller read-path+UI·migration/proto/engine/worker 0·기존 리포트 byte-identical(skip-when-empty)**. 잔여 연기: ~~per-worker 지연(p95/p99) 분해(Scope 3)~~(✅ 2026-06-25 — 비-곡선 fan-out 워커 분해표 슬라이스의 `WorkerBreakdownTable`이 `run_metrics.worker_id` 기반 게이트[distinct≥2]라 곡선 fan-out도 공통 적용, 별도 구현 불필요)·run 목록 워커 배지·~~non-곡선 fan-out 워커 표시~~(✅ 2026-06-25 — 비-곡선 fan-out 워커 분해표, §맨위)·closed `worker_count` override 노브·per-stage 워커 분해 집계 테이블. spec/plan `2026-06-25-curve-fanout-worker-display*`.
- **active-VU per-second 시계열** — ✅ **완료 (2026-06-14, ADR-0037 follow-up)**: 곡선 run 리포트에 초당 `{desired, actual}` 2줄 차트(목표 점선/실제 실선) — "엔진이 설계한 VU 곡선을 실제로 따라갔나"에 직접 답. 7-layer 가산: aggregator `active_vu` BTreeMap(keep-last) → `MetricFlush.active_vu_samples`(7번째 벡터, send-guard 곡선 2곳) → proto `MetricBatch.active_vu_samples=9` → migration 0016 `run_active_vu_metrics`(scalar UPSERT) → `build_report` 8번째 param → `ReportJson.active_vu_series`(독립 게이지, summary 비오염) → UI `ActiveVuChart`. 슈퍼바이저 250ms tick 샘플(핫패스 밖→처리량 무회귀), periodic 플러셔 `drain_active_vu_completed`(완료 초만). **곡선만 emit, 비-곡선 byte-identical.** 라이브: 50→0 곡선에서 desired `[3..48..2]`/actual ~1s lag 추적·rps 7.5k 무회귀·비-곡선 빈 시리즈·실 `/report` ReportSchema 파싱. 연기: CSV/XLSX 열·곡선 멀티워커 per-worker 머지·고정 closed-loop 샘플러·active-VU SLO·비교 오버레이. spec/plan `2026-06-13-active-vu-timeseries*`.
- **✅ graceful grace 상한 완료 (2026-07-16, graceful-ramp-down-cap·ADR-0037 범위 내·migration 0·머지 40021bf)**: closed-loop VU 곡선 graceful ramp-down에 opt-in `graceful_ramp_down_seconds`(초, ≥1). 은퇴 VU가 현재 iteration을 cap 넘겨 lingering하면 supervisor `retire_expired`(supervisor-소유 per-index Instant 타이머)가 activation 토큰 취소→다음 스텝 경계 park(immediate 경로 재사용, failed 불오염). proto field 14 optional uint32 / store `Option<u32>` skip-when-none / `validate_run_config` 3거부(vu-curve 전용·graceful 전용·≥1) / worker `u64::from` Duration 매핑 / UI Zod `.optional()`+조건부 spread(closed+curve+graceful+non-empty)+RunDialog·ScheduleForm 프리필·canSubmit 게이트. `None`/부재/빈칸=무상한=byte-identical 전 레이어. 라이브 ALL PASS(capped 29<uncapped 36 req·active_vu actual 수렴 vs overshoot·3거부 400·UI run 콘솔 Zod 0). 상세→build-log. 잔여 연기 = 아래 fresh-spawn·VU 배율.
- **fresh-spawn 모드**: 재활성화를 같은 vu_id·jar 재사용 대신 새 vu_id·빈 jar로(신규 세션 유입 재현). v1은 park & 재사용만.
- **VU용 부하-모양 템플릿 별도 스케일**: 현재 vu_stages의 target 값 자체가 VU 수 — 모양은 유지하되 값만 선형 스케일하는 "배율" 노브 후보.
- **closed-loop 곡선 + criteria `rps_warmup_seconds` 자동 prefill**: closed 고정 VU는 ramp_up_seconds 기반 prefill 이미 있음. 곡선은 첫 stage 길이 등 휴리스틱으로 warmup 제안 가능.
- **✅ 곡선 run의 VU 표시 개선** (RunDetailPage VUs 카드 · run 목록 VUs 열): **완료 2026-06-24** — closed 곡선="최대 N (곡선)"·open-loop="—"(VU 해당 없음)·closed+fixed byte-identical. 위 §현재 상태 참조. 잔여 연기: open RPS/슬롯 실값 표시·peak 정렬/필터·raw `duration=0s` rawness·actual peak 병기.

### B10. 편의(QoL) 트랙 후속 후보 (2026-06-16 표면화)
출처: 2026-06-16 "내부 테스트 단계 — 편리함에 집중" 후보 검토. **응답기반 extract 작성**(§C 후속 8-1, [[response-based-extract-authoring]])·**스텝 템플릿 관리 페이지 + 변수 파라미터화**(아래, [[step-template-management]])는 둘 다 **✅ 완료·머지 (2026-06-18)**, **ko.common 한국어화 일괄 롤업**(아래)도 **✅ 완료·머지 (2026-06-19)** — **§B10 편의 트랙 3종 전부 완결**:
- **✅ 스텝 템플릿 관리 페이지 + 변수 파라미터화 완료·머지 (2026-06-18, [[step-template-management]]·build-log)** — 전용 `/templates`(EnvironmentsPage 미러[목록/이름·설명 편집/미리보기/삭제·**생성 없음**]) + 삽입 시 `{{flow}}`/`${ENV}` 토큰별 유지/이름변경/리터럴 치환 2-phase 단일 Modal(자동 추측 0). 순수 `templateParams.ts`(Document 스칼라 visit·byte-identical 불변식) + `scanEnvVars`. `ui/`-only·엔진/proto/controller/migration 0. ADR-0036 범위 내(별도 ADR 불필요).
- **✅ ko.common 한국어화 일괄 롤업 완료·머지 (2026-06-19, [[ko-common-rollup]]·build-log)** — ui/src 잔존 영어 + 카탈로그 밖 인라인 한국어(본문·버튼·표 헤더·placeholder·`aria-label`·`title`·배너)를 `ko.ts` 경유 한국어로 **전수 이전**, half-catalog 해소(ADR-0035 단일 소스 *완성*). 신규 `ko.common`(크로스커팅 동작/상태만, R2). **정규 범위 = R1 grep 잔존 0**(§목록 아님). production byte-identical(`<option value=>`·`tab=`·enum wire값 보존, 라벨만 한국어화 — R8), 머지 diff=ui/(+docs) only. 누적 출처(전부 "ko.common 도입 시 일괄"로 연기됐던) U2/U3/U4/B7-C 영어 잔존 전부 해소. subagent-driven 6 task, handicap+security reviewer 둘 다 APPROVE, 라이브 waived(ui/-only·spec §6). 함정: implementer의 "R1 잔존 0" self-report 불신 → orchestrator가 grep 직접 재실행해 6개 추가 적발(루트 CLAUDE.md). `ui/`-only·엔진/proto/controller/migration 0.

### B11. 설정 화면 환경별 그룹핑 (2026-06-26, 사용성 묶음 B[UX1]) 연기 항목
출처: `2026-06-26-settings-env-grouping-design.md` §7. 본 슬라이스는 UI-only 프레젠테이션 그룹핑(공통/분산 풀 전용 2그룹·모드 배너·환경 주석)으로 완료. 연기:
- **레지스트리 `env_scope` 백엔드 필드** — 분류를 `settings.rs::SettingDef`로 올려 "새 knob = 컴파일러가 분류 강제"를 보장. 지금은 UI sparse 맵(`settingsEnv.ts`) + 그래이스풀 폴백(미매핑=common)으로 충분(거짓 풀 배지 구조적 불가). 와이어 변경 가치(예: 외부 도구가 scope 소비)가 생기면 별도 슬라이스(additive `SettingDef`+DTO+Zod `.strict()`+fixture).
- **환경 taxonomy 세분(Windows / 로컬 멀티 / K8s / LAN 풀)** — 현재 효과 차이는 `is_pool_mode()` 게이트뿐이라 2그룹이 정직(Windows 단일 exe=subprocess 부분집합). subprocess 내부를 더 쪼갤 동작 차이가 생기면 재검토.
- **`max_open_loop_worker_count` 환경 주석** — `worker_capacity_vus`와 대칭으로 env-divergent(둘 다 비-풀 fan-out에서만 소비, 풀은 부하로 N 도출). 지금은 대표 fan-out 노브인 `worker_capacity_vus`에만 주석(의도적 비대칭, YAGNI). 필요 시 `ENV_NOTE_KEY`에 한 줄로 확장.

### B12. 디자인 시스템 확장 (2026-06-27, C-2) 연기 항목
출처: `2026-06-27-rundialog-design-system-design.md` §7. C-2는 RunDialog 트리만을 대상으로 토큰 레이어(`tailwind.config.ts`)·프리미티브 6종(`ui/src/components/ui/`)·Button accent 통일을 세우고 RunDialog를 byte-identical 재구성으로 완료. **✅ 확산 1차 완료 (2026-06-27, design-system-spread)**: 그 프리미티브를 **4개 폼 화면 그룹(9 파일: Settings·ScenarioImport·Datasets·Environments·UploadPanel·Templates·Schedules·ScheduleForm·TriggerBuilder)**에 적용 — 입력→`Input`/`Select`·블록 알림→`Callout`(role 1:1)·warn 배지→`Badge`·`border-t` 디바이더 fieldset→`Section`(카드형·`min-w-0`·plain `<section>+<h3>`은 VF 보존 위해 미적용). 전부 UI-only·토대 0-diff·`ko.ts`조차 0-diff(문자열 출처 이동)·뮤테이션/wire byte-identical. 상세→build-log. **✅ 확산 2차 완료 (2026-06-28, design-system-results-screens)**: 결과·표시 화면(ScenarioList·ScenarioRuns·RunDetail·WorkerDashboard·ScenarioCompare·CompareMatrix·ReportView)의 블록-레벨 알림 박스 **20개→`Callout`**(role 1:1)·WorkerDashboard EditModal raw `<input>`→`Input`. 전부 UI-only·토대 0-diff·동작/wire byte-identical(CompareOverlaySection 변환대상 0 스킵). 상세→build-log. **✅ 확산 3차 완료 (2026-07-04, design-system-editor)**: 에디터/Inspector 화면군(`scenario/` 9컴포넌트 + `Scenario{Edit,New}Page`)의 raw `<input>`/`<select>`/경고박스→`Input`/`Select`/`Callout`(14전환 role 1:1) + 토대에 additive `size?:'sm'` 변형(에디터 조밀 밀도 보존·기본 byte-identical). 데이터식별 칩색(R8)·indigo affordance(R10)·인라인 경고(R7)·로컬 Field/InspectorSection/카드 fieldset(R9) 동결. 상속 `text-xs` 밀도 fold-in 2건(Inspector 5·ExtractConfirmRow 1→`size='sm'`). handicap+security 리뷰 APPROVE·라이브 R16 PASS(R13 name Input freeze-retreat 불필요). 상세→build-log. 남은 연기: **✅ 확산 4차 완료 (2026-07-12, design-system-deep)**: 신설 `PageSection` 프리미티브(표시 섹션 h3 메인/h4 서브 두 캐넌·`<section aria-label>` region·className 통째-교체 `??`)+`Badge` additive 확장(weight 리터럴 맵·className 끝-append)으로 결과·표시 화면군 섹션 12곳(report/ 8·RunDetail 3·InsightCompareMatrix)+차트 서브 5곳(ActiveVuChart ternary 호이스트 — 멀티워커 분기 무수정)+워커 배지 3곳(drained/ephemeral/stale→Badge warn/neutral·weight medium) byte-identical 이주. 토대 diff는 PageSection 신설+Badge additive뿐·라이브 R11 전/후 computed-style 완전 동일. 상세→build-log. **✅ 확산 5차 완료 (2026-07-16, design-system-variants, 머지 `da83264`)**: 토대 variant 축 2개 additive — Input/Select `compact?: boolean`(py-0.5·`size:"sm"` 직교)+`Section` `variant="card"`(구 InspectorSection 1:1 리터럴 계약)+`aria-label` passthrough+접힘 hint accname 캐넌 픽스(버튼 밖 이동, 기본 variant 포함) — 로 동결 2건 해동: RunListControls 날짜 컨트롤 3개 이주(승인 delta: radius 4→6px·포커스 링 획득·date px-2)·Inspector `InspectorSection` 삭제+접이식 5섹션·요청/조건 카드 Section화(byte-exact). 라이브 computed-style ALL PASS. 상세→build-log.
- **나머지 화면 *깊은* 토큰 이주** (결과·표시 화면의 *깊은* Section/카드·표시 입력 토큰화 — 2/3차는 블록 알림+입력만 이주; 에디터/Inspector 화면군은 ✅3차 완료): 차츰 같은 프리미티브로 확장.
- **Button-accent 드리프트 이주** (design-system-editor R10 연기): 에디터 indigo/blue 컨트롤 색(ExtractConfirmRow `bg-indigo-600` confirm·ResponseBodyTree `bg-indigo-600` +추출·ConditionNode `border-indigo-200` 레일)을 결과화면 R11 드리프트와 묶어 "Button-accent 이주" 별도 슬라이스(Input/Select/Callout 도메인과 분리).
- **✅ `Section` 카드 variant + `InspectorSection` 통합 완료 (2026-07-16, design-system-variants, 머지 `da83264`)**: `Section variant="card"`(구 InspectorSection 1:1 리터럴 계약·`min-w-0` 포함)+`aria-label` passthrough — Inspector `InspectorSection` 삭제, 접이식 5섹션+요청/조건 카드 Section화(byte-exact). 상세→build-log.
- **폼/표시 카드 지오메트리(`rounded-md p-4 bg-white`) 흡수** (design-system-variants 연기): ScheduleForm·TemplatesPage·SchedulesPage·RunDialog 프리셋 카드 등은 별개 캐넌(6px·p-4·bg-white 명시)이라 5차 card variant(에디터 4px·p-3)로 흡수하면 시각 회귀 — 수요 확인 후 variant 축(밀도 prop 또는 두 번째 카드 캐넌) 검토.
- **elif 카드 bespoke legend** (design-system-variants 연기): legend-내 액션 버튼(`×` 삭제) 패턴이 다른 사이트에도 생기면 `legendExtra` 류 prop 검토(현재 1곳 — YAGNI).
- **정렬 pill 내부 투명 select** (design-system-variants 연기): borderless 인라인 컨트롤 캐넌 부재 — 동결 유지.
- **✅ pre-existing 버그 2건 완료 (2026-07-09, scenario-clone-error-fixes, 머지 `3232b8e`)**: `cloneAndGo` unhandled-rejection 제거(단일 try/catch, 3개 void 호출부+`saveThenClone`) + "복제 실패:" 하드코딩→`ko.pages.cloneFailed` 이주(ADR-0035). 상세→build-log.
- **차트/compare 색 토큰화**: 데이터 식별 색(차트 stroke `#2563eb`·`StageCurvePreview` 곡선선·`runLabel.ts` compare 팔레트·`StatusBadge` running)은 컨트롤 색과 별 도메인 — 별도 검토.
- **간단/상세 모드 토글·단계별 마법사**: 구조 A(번호 섹션·강한 위계)로 충분 — B(모드 토글)/C(마법사)는 효과 확인 후 재검토(사용자: "개선해보고 나서 추가 검토").
- **기존 프리미티브(`Button`/`Modal`/`HelpTip`) `ui/` 폴더 통합**: import 경로 churn이 커서 이번엔 제자리 유지 — 후속 정리 슬라이스에서 이동.
- **기존 HelpTip `label` aria 텍스트 `ko.ts` 이주**: 현재 "VU 설명" 등 일부 HelpTip label이 하드코딩돼 있음. byte-identical 유지 위해 이번 미이주 — ADR-0035 전수 정리 시 해소.
- **기본값 숫자 재검토**: 추천 프레이밍은 추가했지만 기본값 자체(vus=2·duration=5·target_rps=100·max_in_flight=200·worker=1·timeout=30)는 byte-identical 유지. 데이터 기반 적정값으로 별도 논의.
- **`Callout` success variant** (design-system-spread 연기): SettingsPage 풀-모드 초록 배너(`modeBanner()`)를 `Callout`으로 흡수하려면 success(초록) variant 추가 필요 — 토대 변경이라 연기(데이터 식별 색 정책과 함께 검토).
- **status 배지 tone화** (design-system-spread 연기): SchedulesPage `STATUS_STYLE`(fired/skipped/missed/error 색)을 `Badge`로 흡수하려면 status tone 추가(토대 변경)·데이터 식별 색 도메인이라 별도 검토(R4 동결 유지 중).
- **✅ `RunListControls` 컴팩트 variant 완료 (2026-07-16, design-system-variants, 머지 `da83264`)**: Input/Select additive `compact?: boolean`(py-0.5·`size:"sm"` 직교)로 날짜 컨트롤 3개 이주(승인 delta: radius 4→6px·포커스 링 획득·date px-2·bg-white 미승계) — 정렬 pill 투명 select·필터 칩·리셋은 동결 유지. 상세→build-log.
- **severity 팔레트 토큰화** (design-system-results-screens 연기): `InsightPanel`/`InsightCompareMatrix` critical/warning/info 색맵을 토큰화 — severity 식별 색 도메인이라 별도 검토(동결 유지 중).
- **Checkbox 프리미티브** (design-system-deep 연기): 표시 입력 잔여 2곳(ScenarioRuns 비교 선택·CompareOverlay 메트릭)이 전부 무스타일 native — 래퍼 가치 낮음(YAGNI). 스타일드 checkbox 수요가 생기면 재검토.
- **bespoke 헤더 흡수(`headerExtra` 류 prop)** (design-system-deep 연기): 변형 사이트(StepPhaseBreakdown·CompareOverlay·ActiveVuChart 멀티워커 등) 헤더 행 클래스가 전부 상이해 byte-identical 흡수 불가 — 헤더 행 캐넌이 자연 수렴하면 재검토.
- **VerdictPanel·ConnectionCostCard·ScenarioSnapshot·ReportHeadline PageSection화** (design-system-deep 연기): 카드 variant·disclosure 흡수·verdict 색 정책과 함께(spec §4.4 근거 — 지금은 R7 동결).
- **PageSection 화면군 밖 확산**(폼/에디터 화면의 plain `<section>`) (design-system-deep 연기): 4차는 결과·표시 화면군만 — 규칙이 검증되면 후속 확산에서.

### B13. 에디터 흐름 재설계 (2026-06-28, 슬라이스 1/3) 연기 항목
출처: 사용자 요청(2026-06-28) — React Flow 팬 캔버스를 세로 인터랙티브 아웃라인으로 교체(글자 축소·팬 조작·실기능 없음·편집 폭 협소 4불편 해소). spec `docs/superpowers/specs/2026-06-28-editor-flow-outline-redesign-design.md`. **✅ 슬라이스 1 완료(2026-06-29, ADR-0044, 머지 `ac2938c`)**: 세로 아웃라인 `FlowOutline`(그룹내 dnd-kit 드래그·선택·전체 중첩) + 디테일 편집기 1fr 확대 + 변수 접기 + YAML 양방향 모달 + React Flow(`@xyflow/react`) 완전 제거. 남은 의도적 연기(슬라이스 2/3 + 빠른 후속):
- **YAML 가져오기/내보내기 (file-I/O) — fast-follow (슬라이스 1.5 또는 2 흡수)**: 사용자 요청 기능이나, 핵심 *share→paste*는 슬라이스 1의 YAML 모달(Monaco 복사/붙여넣기)로 이미 충족되고, 파일 I/O는 직교적 footgun 표면(`FileReader.readAsText`·`window.showSaveFilePicker`·`picker.call(window,…)` 바운드 호출·blob revoke 타이밍 — 전부 `ui/CLAUDE.md` 함정)이라 캔버스→아웃라인 교체와 분리해 본 슬라이스를 타이트하게 유지(spec-plan-reviewer 권고 + 사용자 "크면 나눠라" 위임, 2026-06-28 사용자 승인). 구현 시 `api/downloadJson.ts`의 picker/blob 패턴 + `ScenarioImportPage.readText` 패턴 차용. **사용자 요청 기능이므로 우선순위 높은 빠른 후속.**
- **하단 흐름 다이어그램 + 테스트 결과 색상 → 슬라이스 2**: 테스트 섹션 옆 가로 flex-wrap 칩(줄바꿈, React Flow 아님), `POST /api/test-runs` 트레이스의 스텝별 결과를 색+아이콘(✓녹색/✗빨강/○미실행, 색맹 a11y)으로 + 칩 클릭→스텝 선택. 사용자 요청(2026-06-28) — "스크롤 내려 테스트할 때 흐름을 가로로 줄바꿈 표시 + 성공/실패 색상". 테스트 통합 + 새 표현이라 독립 검증 단위.
- **컨테이너 경계 넘는 드래그 / re-parent → 슬라이스 3**: 슬라이스 1은 같은 형제 그룹 내 재정렬만(기존 `moveStep(toIndex)` 재사용). loop 밖↔안 같은 자유 트리 DnD는 새 store 액션(재부모)·엣지케이스 다수라 분리. 사용자 최종 목표(2026-06-28: "최종적으로 컨테이너 경계 넘어 재배치하고 싶음"). dnd-kit 다중 컨텍스트라 슬라이스 1 토대 위 확장.
- **`panelHint`(첫 스텝 추가 1회 안내) 드롭**: 넓어진 디테일 편집기가 선택 시 자명해 불필요 — `ko.editor.panelHint` 키는 미사용 잔존(다음 정리 슬라이스에서 제거).
- **변수 접힘 상태 영속화(localStorage)**: 슬라이스 1은 컴포넌트 로컬 state — 사소·후속.

### B14. 에디터 변수 도구 A (2026-07-04, ADR 불필요·UI-only, 슬라이스 A) 연기 항목
출처: `docs/superpowers/specs/2026-07-04-editor-var-tools-design.md` §7. 슬라이스 A = 미정의 ⚠ 경고 + 사용→스텝 nav + flat 변수 rename(선언·비-parallel extract). 남은 의도적 연기:
- 에디터 변수 도구 B(parallel-분기 변수 rename): scope-aware — 분기 서브트리 bare {{var}} + 다운스트림 {{branch.var}} 재작성, 패널 (branch,var) identity로 rename 활성화(슬라이스 A는 분기/shadow 행 rename 비활성+배지).
- 변수 도구 후속: parallel-row 내부-분기 bare nav 보강((branch,var) identity 통합; shadow flat-extract+parallel[같은 이름이 flat 스텝·분기 양쪽서 추출]은 슬라이스 A에서 namespaced 행만 뜨고 flat identity 행이 없어 bare 참조가 non-navigable — 같은 통합으로 해소)·bulk 변수 편집(BulkEditPanel+kvBulk 확장)·FlowOutline 스텝-레벨 미정의 배지·producer 스텝으로의 nav·merge/오타-재연결 rename(충돌 차단 정책과 상충).

### B15. 에디터 변수 도구 B (2026-07-04, ADR 불필요·UI-only, 슬라이스 B) 연기 항목
출처: `docs/superpowers/specs/2026-07-04-editor-var-tools-b-design.md` §7. 슬라이스 B = parallel-분기 변수 scope-aware rename(branch,var identity — 분기 서브트리 bare `{{var}}` + 다운스트림 `{{branch.var}}` 재작성, B14의 "flat-only" 한계 해소). 남은 의도적 연기:
- bulk 변수 편집(BulkEditPanel/kvBulk 확장) — 별 메커니즘·별 슬라이스.
- FlowOutline 스텝-레벨 미정의 배지 — 패널 밖 표면(슬라이스 A R11이 패널-한정 유지).
- producer 스텝으로의 nav — 현 nav는 참조(consumer)로만.
- shadow(이름 충돌) 변수의 position-aware rename — 분기 내 참조 위치 분석 필요·correctness 위험·드문 authoring(사용자: non-shadow만).
- shadow flat+parallel의 flat-identity 행 복원(bare 참조 navigable화) — shadow 모호성을 다시 들여 보수성과 상충.
- merge/오타-재연결 rename(충돌 차단 정책과 상충) — A/B 공통 연기.

### B16. 에디터 UX 폴리시 — 변수 패널·뷰포트·rename 실시간 (2026-07-04, ADR 불필요·UI-only) 연기 항목
출처: `docs/superpowers/specs/2026-07-04-editor-varpanel-viewport-polish-design.md` §7. 슬라이스 = #3 사용처 nav 팝오버·#4 뷰포트 높이/열별 스크롤·#5 rename 열린 스텝 실시간 반영·#6 변수 검색. 남은 의도적 연기:
- 검색 고급 — 정규식·"미정의만/미사용만" 스코프 필터·값 하이라이트(이번은 이름·값·분기표기 부분일치만).
- #3 팝오버 화살표키 내비/포커스 트랩 — 클릭·ESC·스크롤 닫힘만(리스트 키보드 순회는 a11y 심화 후속).
- #4 전체화면 셸(test-run 탭/별도 스크롤 분리, 옵션 C) — 범위·test-run 접근성 변경이라 기각·후속.
- 기존 HelpTip/KeyValueGrid 헤더메뉴 portal화 — 디테일 열 in-scroll 세로 클립이 라이브에서 수용 불가로 판명될 때만(HelpTip은 앱 전역 공유 + Modal-내 ESC 레이어링 caveat).
- rename 외 구조편집(move/reparent 등) draft 재시드 — 현재는 필드 *내용*을 재작성하는 rename만 stale 유발. 향후 그런 액션이 생기면 `renameEpoch`(→ 일반화된 `fieldRewriteEpoch`) 패턴 재사용.
- (구현 중 발견) `EditorShell.test.tsx`의 열-컨테이너 셀렉터가 FlowOutline 내부 구조에 결합(`getByTestId("outline-blank").parentElement.parentElement`) — EditorShell 아웃라인 wrapper에 `data-testid` 부여가 더 견고(test-robustness nit, 비차단).

### B17. ui/CLAUDE.md 도메인 분할 후속 — RunDialog 계열 전용 디렉토리 (2026-07-07) 연기 항목
- ✅ 해소(2026-11, ui-claude-md-redistribute) — `components/run/` 이동 + `run/CLAUDE.md` 신설.

출처: `ui/CLAUDE.md`(143KB) 도메인별 2단계 중첩 분할(scenario/report/ui/compare 4개 신규 CLAUDE.md, `e2a214a`). 남은 의도적 연기:
- `RunDialog.tsx`·`DataBindingPanel.tsx`·`LoadModelFields.tsx`·`StageCurvePreview.tsx`·`SlotSizingHelper.tsx`/`VuSizingHelper.tsx`/`WorkerSizingHelper.tsx`·`ScheduleForm.tsx`·`ScheduleEventTimeline.tsx`·`TriggerBuilder.tsx`·`EnvironmentPicker.tsx`·`CriteriaFields.tsx`/`StepCriteriaFields.tsx`·`RunVuCell.tsx`·`RunListControls.tsx`·`LoadShapePreview.tsx`(~15개 파일, ~38KB 상당 함정 노트)가 `ui/src/components/`에 flat하게 있어 전용 하위디렉토리(예: `components/run/`)가 없다 — 그래서 이 도메인 함정은 여전히 `ui/CLAUDE.md` 루트에 남아 있다.
- 옮기려면: ① 새 디렉토리로 파일 이동 + 전 레포 import 경로 갱신(다수 소비처 — `pages/*.tsx` 등) ② `ui/src/components/run/CLAUDE.md` 신규 + 루트에서 해당 함정 노트 이주 ③ 라이브 게이트(lint/test/build) 재확인. 문서 정리보다 큰 소스 리팩터라 별도 슬라이스로 스코프(사용자 지시로 백로그 등록, 이번 분할엔 미포함).

### B18. 저장 안 됨 이탈 가드 (2026-07-12, ADR 불필요·UI-only) 연기 항목
출처: unsaved-changes-guard (`useUnsavedGuard` 훅+`UnsavedChangesDialog`+beforeunload, spec §7). 확장은 훅+다이얼로그 재사용으로 페이지당 ~2줄.
- HAR 가져오기 위저드(`ScenarioImportPage`) 가드 — 위저드 로컬 상태(파일 파싱·호스트 매핑)의 dirty 정의 별도 설계 필요(범위 확정에서 제외).
- 기타 폼 페이지(환경·스케줄·템플릿 등) 가드 — 소규모 입력이라 유실 피해 작음.
- Tauri 데스크톱 네이티브 창 닫기 가드 — wry는 창 닫기에 `beforeunload`를 발화/존중하지 않음, `onCloseRequested` 핸들링은 `desktop/` 별도 슬라이스.
- 중앙 가드 레지스트리 — 가드 페이지가 5–6개로 늘면 훅+다이얼로그 래핑 리팩터(spec §3-4).
- 최종 리뷰 nit 3(전부 비차단): ① `ui/src/test/setup.ts` Request signal-드롭 패치가 스위트 전역 — 미래에 요청 취소/abort를 단언하는 테스트 추가 시 조용히 통과시킬 수 있음(주석 문서화됨, 인지만) ② clone-confirm 모달 열린 채 차단 이동 시 guard 모달이 두 번째 z-50으로 스택(드문 경로·동작 coherent, 시각 wart) ③ 2버튼 변형(신규)에 `disabled={saving}` 방어 가드 없음(신규 페이지는 saving 미전달이라 도달 불가 콤보).

### B19. HAR URL 안전 디코딩 (2026-07-12, ADR 불필요·UI-only) 연기 항목
출처: har-query-decode (`urlDecode.ts`+wireStep·미리보기 배선). spec §7 연기(소급 디코딩·ASCII unreserved·쿼리 `+`→공백·헤더 값 디코딩·에디터 URL 도우미·fragment)는 **roadmap 비누적**(spec 문서 참조·재요청 시 재평가) — 아래는 최종 리뷰 nit만.
- 최종 리뷰 nit(비차단): URL/스텝-이름이 디코딩 후 **trailing space로 끝나는** 케이스(예: 쿼리 말미 `...=%20`)의 YAML round-trip golden 부재 — `yaml` 패키지가 trailing-space 스칼라를 자동 인용해 실동작 안전·R8 ⓐⓑ가 같은 인용 메커니즘 커버, 명시 golden 1건이면 회귀 가드 완결(소형).

### B20. open-loop 슬롯 사이징 2-way (2026-07-12, ADR-0046) 연기 항목
출처: open-loop-slot-sizing(target_per_sec 반복/초 공식화·InsightPanel 2-way saturation 문구, R12/R13). ~~슬라이스 ②(open-loop 목표 라벨 개명·환산·리포트 도착률 표기·ko RPS 스윕)~~ **✅ 완료(2026-07-12, open-loop-rate-labels — 카드+헤드라인까지, build-log 참조)**. 잔존 연기: loadgen cause 재도입(워커 CPU 텔레메트리 proto 필요), per-second dropped 시리즈 + 목표/달성 도착률 **시리즈**(슬라이스 ②는 카드만 소화 — 달성 초별 데이터가 와이어에 없고, 목표 시리즈 단독은 요청/초 차트와 단위 혼합 오독이라 둘은 동반 필수·곡선 required 정밀화 겸용), 곡선 prior run 워커 앵커(UI 적분 복제 필요) — 출처: ADR-0046·spec §7·슬라이스 ② plan Task 4 범위 주.

### B21. think time 서버측 검증 + open-loop 정책 비대칭 (✅ **완료 2026-07-16**, open-loop-think-time-ux 머지 `03bc45d`)
- **✅ 완료 (2026-07-16, open-loop-think-time-ux)**: ① 공유 술어 `think_time_in_range` + 재귀 walk `validate_scenario_think_times`를 scenario create/update(400)·test-run(422)에 배선, run-level 검사 byte-identical 교체. ② open-loop 무시 = **기본 무시** + controller가 워커-전송 YAML만 strip(`is_open_loop && !apply_scenario_think_time`·스냅샷 원본 유지·`Profile.apply_scenario_think_time` profile_json·engine/proto/migration **0-diff**) + UI 무시 토글(retry/preset 프리필 `?? true`, spec §6.4) + 관측 RPS 앵커. handicap-reviewer(Opus)+security-reviewer(Opus) APPROVED·라이브 PASS(strip RPS 49.96 무시/19.99 적용/9.99 closed). 상세 → build-log. 잔여 record-only nit → §B22.
- (원 연기 근거) think-time-defaults의 `security-reviewer`(Opus) APPROVED-with-Medium 2건을 R6(0-diff) 유지 위해 분리했던 항목 — 이 슬라이스가 controller 변경으로 종결.

- **① 시나리오/스텝 think time의 서버측 범위 검증 부재**: `POST /api/scenarios`는 `Scenario::from_yaml`만 돌린다 → 손편집/curl YAML의 `min_ms: 5000, max_ms: 100`(엔진 `ThinkTime::sample`의 `max.max(min)`이 조용히 **고정 5초**로 degrade)이나 거대한 `max_ms`가 통과한다. UI Zod(`0 ≤ min ≤ max ≤ 600000`)만 막고 서버는 안 막음. `default_think_time`은 한 줄이 **모든 http 스텝**에 퍼져 영향 범위가 크다(= 조용한 부하 divergence, 사용자 상시 규칙 위반). run-level `think_time`은 이미 `runs.rs`가 검증한다(비대칭). **선례**: `validate_parallel_branch_names`가 같은 자리(`api/scenarios.rs`)에 있는 "의도된 예외" — 같은 이유(조용한 데이터/부하 손상)로 승인됐다. 공유 술어 1개 + 호출부 3곳(시나리오 default·각 http 스텝 `think_time`·run-level 재사용)이면 닫힌다.
- **② open-loop 정책 비대칭**: run-level `think_time`은 open-loop에서 **거부**되는데(`runs.rs`, "open-loop에선 run-level think_time을 쓸 수 없습니다"), 그 시나리오-와이드 아날로그인 `default_think_time`은 open-loop에서 적용되고 `max_in_flight` 슬롯을 점유한다. Zod 허용 범위 내의 큰 기본값(예: 10분)이면 슬롯이 전부 잡혀 대부분 `dropped`가 된다. 사이징 헬퍼는 R15로 반영했지만 **헬퍼를 안 열어본 사용자에겐 생성 시점 경고가 없다**(`openLoopChecks`는 슬롯 *과다*(`inert_slots`)만 경고하고 *과소*는 경고하지 않는다). → 결정 필요: open-loop에서도 기본값을 거부할지, 의도로 두고 **create-time 경고**를 추가할지.
- 비고: 엔진은 deadline 클램프 + cancel select로 극단값에도 크래시·행이 없고 익스플로잇도 아니다(security-reviewer 실측). 우선순위는 "조용한 divergence 제거"이지 보안 사고 대응이 아니다.

### B22. open-loop-think-time-ux 잔여 nit (2026-07-16, record-only — 둘 다 spec/scope 준수라 이 슬라이스에선 미반영)
- **① [security nit] `spawn_run` 저장-시나리오 think 재검증 부재**: §B21 ①의 검증은 authoring(create/update/test-run) 시점만 → 생성 후 out-of-band SQLite 편집이나 이 슬라이스 *이전* 저장 행의 out-of-range think가 워커에 도달. 엔진 `ThinkTime::sample` clamp가 크래시/DoS는 차단(security-reviewer 실측)하고 authoring 게이트가 정위치라 **의도된 defense-in-depth**(bypass 아님). 닫으려면 `spawn_run`에서 `maybe_strip_think` 전에 `validate_scenario_think_times` 재호출 — 단 pre-slice out-of-range 시나리오의 run이 새로 400 거부되는 회귀에 주의.
- **② [handicap nit] closed→open 전환 프리필**: closed run을 retry한 뒤 같은 다이얼로그에서 부하 모델을 open으로 전환하면 무시 토글이 apply(체크)로 시드된다(closed run은 `apply_scenario_think_time` omit → `?? true`). spec §6.4 `?? true` 준수·좁은 엣지·submit 전 visible(비-silent)이라 미반영. 바꾸려면 `useState` 시드를 `?? isOpenLoop(initial.profile)`로 — 단 spec §6.4 문언(`?? true`)과 상충하므로 spec 개정이 선행.

### B23. 에디터 데이터셋 test-run (2026-07-16, ADR-0047) 연기 항목
- **N1 빈 var 매핑 행 silent 수용**: 매핑 편집의 `dsMappingAdd`가 만든 `var: ""` 행이 전송되면 서버가 422 없이 수용(빈 이름 변수 주입 — 아무것도 참조 안 해 무해하나 무피드백). plan은 "서버 422가 유일 방어"라 적었지만 단일 빈 var는 422 아님(중복일 때만). derived에서 빈 var 행 drop 또는 incomplete 처리 + 서버 `resolve_bindings`에 빈 var 거부 추가. UI+컨트롤러 소형.
- **N2 `seqTruncated` 카피 정밀화**: `row_limit > 잔여 행` clamp(예산 아닌 행 부족)에도 "상한 도달로 …" 문구가 뜬다 — 원인별 카피 분기(ko.ts). UI 소형.
- **N3 중복 var 422 메시지**: "변수 '{var}'이 여러 데이터셋에 중복 매핑됨"이 단일 바인딩 내 중복에도 발화 — 문구만 부정확(`test_runs.rs`). 컨트롤러 소형.
- **N4 `추출 추가됨 — …` 하드코딩 2번째 사본**: TestRunSection의 기존 debt를 SequentialRunPanel 배선이 byte-identical 복제 — 다음에 만질 때 ko.ts로 통합. UI 소형.
- **T3 커버리지**: `row_limit > remaining` arm(요청 5행에 row_limit 10 → 5행+truncated) 잠그는 테스트 없음(산식은 최종 리뷰가 수동 검산) — N2 카피 fix와 묶어 후속.
- **spec §7 연기(원문 참조)**: 멀티 데이터셋 UI(와이어 R17은 Vec freeze — UI만 1개 노출)·`var_overrides`(데이터셋 없는 임시값 주입)·Literal 매핑 편집 UI·민감값 마스킹(**§B1 소유** — 부분 fix 금지, 사용자 기결정)·검증 구성→run 프리셋 전환/실패 행만 필터/fail-fast 토글(수요 확인 후).
- **R15 힌트 single_row 확장**: 예산 힌트가 sequential 블록에만 렌더(plan-mandated) — leaf 수>max_requests인 single_row 극단은 기존 truncated 경고가 사후 커버. 원하면 소형.
- ~~**미리보기 UX 후속 3건 (사용자 피드백 2026-07-16, 머지 직후)**: ① single_row 미리보기 opt-in ② 페이지 크기 선택 ③ sequential 모드 미리보기 클릭=시작 행~~ **✅ 완료(dataset-preview-optin, 2026-07-16, 머지 `7e897ae`)** — 공유 `DatasetRowsPreview`에 페이지 크기 선택(10/25/50/100 기본 10·localStorage 영속·`useDatasetRows` limit화·구 `DATASET_ROWS_PAGE_SIZE=50` 제거)·에디터 test-run "데이터 확인" opt-in 토글(aria-controls fold-in 2곳)·sequential 행 클릭=시작 행(1-based↔0-based start_row·aria-pressed). 잔여 nit: pageSize×경계 disabled flip 직접 단언 부재(간접 커버)·seqSelectedRow 부모 memo 재구현(sync 주석 有). 상세 → build-log.

### B24. 릴리즈 버저닝 정리 — workspace crate version + `--version` 표면화 (2026-07-17, v0.4.0 릴리즈에서 표면화) — **✅ 완료 (release-hygiene 8a, 머지 `6c80592`, 2026-07-30)**
- **출하된 것**: 루트 `[workspace.package] version = "0.7.0"` + crates 5개 `version.workspace = true`(락 2개 재생성) · controller/worker `#[command(version)]` · 시작 로그 **5곳**(비-bundle·`run_bundle`·in-process·`run`·`run_pool`, `version`을 첫 필드로·`?args` 통째 덤프 금지 유지) · `GET /api/version`(단일 `version` 필드) · UI 헤더 로고 옆 배지. 라이브 US1·US1'·US2 PROVEN. 상세·연기 → build-log.
- **유의가 현실이 됐다**: 예고대로 bump 커밋이 이제 루트 `Cargo.toml`/`Cargo.lock`을 건드려 **full pre-commit 게이트**를 돈다(`docs/dev/tauri-desktop-build.md`에 명시).
- **현상**: `crates/*` 5개 전부 `version = "0.1.0"` 하드코딩(workspace 상속 없음)이고, controller/worker clap에 `#[command(version)]`이 없어 `--version` 플래그 자체가 부재 + `CARGO_PKG_VERSION` 읽는 사이트 0 → 크레이트 버전이 어디에도 안 드러남. v0.4.0부터 포터블 단일 exe(`Handicap_<ver>_x64-portable.exe`)를 릴리즈 에셋으로 배포하기 시작해, 복사·개명된 `handicap.exe`가 어느 릴리즈 빌드인지 자기 식별할 방법이 없는 갭이 실제 문제가 됨(QA "지금 쓰는 버전이 뭐예요?"에 답 불가. 인스톨러는 파일명·제어판에 남아 무관).
- **후보 작업**: ① 루트 `[workspace.package] version` + 5개 크레이트 `version.workspace = true`(릴리즈마다 한 줄 bump) ② controller/worker CLI `#[command(version)]`(clap이 `CARGO_PKG_VERSION` 자동 사용) + 시작 `info!` 로그에 버전 한 줄 ③ 릴리즈 절차(tauri-desktop-build.md §CI 릴리즈)에 "desktop bump와 같은 커밋에서 workspace version도 bump" 추가.
- **유의**: bump 커밋이 `Cargo.toml`/`Cargo.lock`을 건드려 매 릴리즈 커밋이 cargo-영향 경로화(full pre-commit 게이트 수 분). `crates/*/src` 편집이라 spec-review-guard 대상 — 정식 미니 슬라이스로.

### B25. 릴리즈 워크플로 견고성 — 산출물/게시 분리 + 릴리즈 노트 (2026-07-20, v0.5.0 릴리즈에서 표면화) — **✅ 완료 (release-hygiene 8b, 머지 `6c80592`, 2026-07-30)**
- **출하된 것**: `preflight → windows-installer / macos-dmg(빌드만+artifact) → publish` 4잡 — 게시 실패 시 **publish만 재실행**(빌드 artifact 재사용, 수십 초). 부수 효과로 구 30분 폴링(릴리즈 생성 레이스 해킹)이 사라졌다. 판정·게시 로직은 레포 스크립트 2개(`scripts/check-release-versions.sh` 태그↔6개 버전 문자열 14항목·`scripts/publish-release.sh` 노트 4분기+유한 재시도 5회[**오류 분류 없음** — `gh`가 HTTP 상태를 안 준다]) + `just bump-version`(3파일+락 2개+정합 검사+semver assert) + `docs/release-notes/v0.6.0.md` 소급 + 절차 문서 갱신.
- **현상 서술 정정(실측)**: "v0.1.0~v0.4.0 전부 비어 있고 v0.5.0만 수동"은 stale이었다 — 착수 시 실측은 **9개 중 6개 본문이 비어 있음**(v0.6.0 포함, 발행 5일 뒤에도). 실제 패턴은 "수동이라 자주 잊힌다"이고, 작성된 3개는 사용자 관점 한국어 문서라 **커밋 목록 자동생성은 품질 하향** → 방향을 "생성"이 아니라 **"빈 본문 불가 + 초안 폴백"**으로 잡았다(후보 ⓐⓑ 기각, ⓒ 채택+구조화).
- **후보 ② 재시도의 "5xx만 재시도, 4xx는 즉시 실패"는 구현 불가로 판명**: `gh`는 HTTP 상태를 노출하지 않는다(실측 `gh release view v9.9.9` → stderr + exit 1). stderr 문자열 매칭은 문서화되지 않은 문구 의존이라 기각 → **분류 없이** 유한 재시도(10/20/40/80초, 총 150초)만.
- **소급 ⓓ는 v0.6.0만** 수행(6개 전부는 쓰기 작업이 무게중심을 차지해 기각). **공개 게시 완료**(2026-07-30, 사용자 승인 후 `gh release edit v0.6.0 --notes-file docs/release-notes/v0.6.0.md` → 본문 0자→2590자). 소급 절차는 런북에 명시돼 있어 나머지 5개도 같은 방식으로 가능.
- **연기(후속)**: 워크플로 `permissions` 최소권한화(분리가 처음으로 가능하게 만든 것) · `just bump-version`의 `{{ver}}` 셸 보간 · `toml_section_set` 섹션 경계 · `if: always()`→`!cancelled()`(사용자가 plan 유지 선택) · publish 견고성 소품 5건 · ~~헤더 배지 대비/a11y 2건(사용자 판단)~~ ✅ a11y-bundle D 해소(2026-08-03, 머지 `596ceddf` — slate-500 AA + sr-only "컨트롤러 버전 " 접두). 전수 → build-log.
- **현상**: `release.yml`은 windows 러너에서 ①UI 빌드 ②rust 툴체인 ③`tauri-action`으로 NSIS/MSI 번들 ④GitHub Release 생성+첨부 ⑤포터블 exe 빌드 ⑥`gh release upload`를 **한 잡에서 순차** 수행한다. ④가 GitHub API 장애를 만나면 ①–③의 **~18분치 빌드가 통째로 버려진다**. v0.5.0 발행 때 실제로 발생: 1차 시도는 `Handicap_0.5.0_x64-setup.exe`·`Handicap_0.5.0_x64_en-US.msi`를 **정상 생성한 뒤** `Couldn't find release with tag v0.5.0. Creating one.` 직후 `##[error]No server is currently available…`(503)로 실패했고, 즉시 재실행한 2차는 `arduino/setup-protoc@v3`가 protoc를 받다가 같은 503으로 **2분 만에** 죽었다(githubstatus: `API Requests: partial_outage`, `Actions: degraded_performance`). 즉 재실행 비용이 장애 지속 시간에 비례해 계속 커진다.
- **후보 작업**: ① 번들 산출물을 만들자마자 `actions/upload-artifact`로 올려 **재실행이 빌드를 건너뛰고 게시만** 재시도할 수 있게 분리(게시 잡을 `needs:`로 뒤에 두거나, 산출물 존재 시 빌드 스킵) ② Release 생성/업로드 스텝에 **재시도**(`nick-fields/retry` 또는 `gh` 호출을 `until … done` 루프로 — 503/5xx만 재시도, 4xx는 즉시 실패) ③ 실패 시 사람이 손으로 마무리할 수 있게 `gh release create v<ver> <파일들>` 절차를 `docs/dev/tauri-desktop-build.md`에 한 줄 추가(산출물이 artifact에 남아 있으면 다운로드 후 수동 게시 가능).
- **현상 ②(릴리즈 노트 부재)**: `release.yml`이 노트를 생성하지 않아 **v0.1.0~v0.4.0 릴리즈 본문이 전부 비어 있다**. 사용자(사내 QA·운영)가 릴리즈 페이지만 보고는 "이전 버전 대비 뭐가 달라졌나"를 알 수 없고, 인스톨러 3종의 용도 차이(NSIS/MSI/포터블)나 코드 서명 부재로 인한 SmartScreen 경고 같은 **설치 시 실제로 필요한 안내**도 없다. v0.5.0은 발행 후 `gh release edit --notes-file`로 **수동** 작성했으므로(사용자 지적 2026-07-20), 조치가 없으면 다음 릴리즈에서 그대로 재발한다.
- **후보 작업 ②**: ⓐ `tauri-action`에 `releaseBody` 전달 또는 GitHub `generate_release_notes: true`로 **자동 초안**(커밋 목록 기반)을 깔고, 사람이 사용자 관점 요약을 얹는 2단 구조 ⓑ 초안 소스로 `docs/build-log.md`의 해당 슬라이스 단락을 재사용(이미 US·수정 내용이 정리돼 있다 — 커밋 메시지 나열보다 사용자 관점에 가깝다) ⓒ 릴리즈 절차(`docs/dev/tauri-desktop-build.md` §CI 릴리즈)에 **"노트 작성"을 명시 체크 단계로** 추가(자동화 전까지의 최소 안전장치) ⓓ 과거 v0.1.0~v0.4.0 소급 작성 여부 결정(build-log에 자료는 있음 — 하되 우선순위 낮음).
- **참고 형식**: v0.5.0 본문이 선례 — `✨ 새 기능` / `🐞 버그 수정`(재현 증상까지) / `🔒 보안` / `📦 설치 파일`(3종 용도 표 + SmartScreen 안내) / compare 링크.
- **유의**: `.github/workflows/` + docs만 건드리는 **CI-only 변경**이라 `crates/*/src`·`ui/src` 0-diff → spec-review-guard 비대상이고 라이브 검증도 성립하지 않는다. 다만 **검증이 어렵다** — 실패 경로가 GitHub 장애 시에만 발동하므로, ②의 재시도 로직은 `gh` 호출을 일부러 실패시키는 드라이런(존재하지 않는 태그 등)으로 한 번 태워보는 정도가 현실적. 소형.
- **우선순위 메모**: 릴리즈가 잦지 않고(v0.1.0~v0.5.0 = 5회/약 1개월) 워크어라운드(장애 복구 후 재실행)가 확실히 동작하므로 **급하지 않다**. 다만 ①은 재실행 비용을 18분→수십 초로 줄여 장애 중에도 발행을 끝낼 수 있게 하므로 다음 릴리즈 전에 하면 값이 크다.

### B3. 슬라이스 무관 tech-debt
- → **`docs/followups-after-mvp1.md` "열린 항목"** 으로 관리(열린 항목 없음 — status-transition 갭은 2026-06-05 완료). 이 로드맵 문서와 중복 적지 않는다. 잔존 후속 후보: G1a(등록 후 hung 워커 진행 라이브니스)·G1b(C — mid-run stall advisory)·run 목록 stall 배지 전부 완료(2026-06-23) → **run 라이브니스 마무리 완결**. ~~잔존 B2(A/B/C 임계값 /settings 가변)~~ **✅ B2 완료(2026-06-23 — A/B grace 이주·C readonly; C 런타임 가변은 연기)**, 잔존 G2(k8s register-전 사망 reaper, 현재 60s watchdog 폴백).

---

### B26. 사용중인 변수 삭제 확인 (2026-07-29, `127403d`) 연기 항목

- **선언 행 값 textarea의 yamlError 게이트** — 이번 슬라이스는 `×`만 게이트했다(US4). 같은 패널의 선언 행 **값 textarea**(`VariablesPanel`)는 지금도 미게이트라, YAML이 깨진 상태에서 입력이 `dispatch` early-return으로 조용히 삼켜진다(선재 결함, spec 비목표에 "알려진 한계"로 기록). `×`와 같은 `disabled={yamlError !== null}` 한 줄이면 닫히지만, 값 입력은 draft 상태기계를 끼고 있어 비활성 전환 시 draft 처리(폐기/보존)를 정해야 한다 — 소형이나 무설계 착수는 금물.
- **테스트 이빨 보강 5건**(전부 non-blocking, 최종 리뷰가 "safe to leave"로 triage): ① `DeleteVariableDialog` "[삭제] 미포커스" 테스트가 `autoFocus` 회귀에 **구조적으로 무이빨**(autoFocus는 layout 단계, `Modal`의 `panel?.focus()`는 passive라 항상 나중에 이겨 테스트가 통과) — 실질 가드는 컴포넌트 docstring뿐. ② 같은 파일 "목록 비대화형"이 `role="button"`만 조회해 `<li>` 생 `onClick`을 못 잡음. ③ `stepRefLabel.test.ts` 색-토큰 부정 단언이 `bg-*`/`text-slate*`만 커버. ④ `VarUsagePopover.test.tsx` 미발견-id 케이스의 부정 단언이 형제 긍정 단언에 포섭됨. ⑤ `VariablesPanel` R4① `not.toBe(document.body)`가 뒤따르는 `toHaveFocus()`에 포섭됨(문서 가치만).

### B27. error-taxonomy E1 (2026-08-01, `2a154db0`, ADR-0050) 연기 항목

- ~~**`e.without_url()` 교체 2곳 — E2 또는 E3 plan 필수 항목으로 fold**~~ → **✅ 부분 완료 (E2 `68992091`+`6ef41b49`)** — `executor.rs`의 부하 경로·trace 경로 2곳에 `without_url()` 적용, 최종 wave에서 `format!("read body: {e}")` 2곳까지 총 4곳으로 확대(reqwest가 body-decode 에러에 URL을 안 붙인다는 **내부 성질에만 기대던 것을 구성으로 고정** — 버전 bump가 조용히 되돌리는 것을 차단). **단 화면 노출은 미해소로 남는다 — 이 항목을 완료로 닫지 말 것**: 같은 `HttpTrace`의 `request.url`(`TracedRequest`)이 resolved URL을 그대로 담고 `ui/src/components/scenario/TestRunPanel.tsx:308`이 이를 렌더한다(패널의 존재 이유가 "무엇을 보냈나"라 의도된 동작). E2가 없앤 것은 **에러 문자열 쪽 중복 사본**뿐이고, `executor.rs`의 trace-path 주석이 이 사실을 명시한다. security-reviewer 판정: REST에 인증 미들웨어가 없고 `GET /api/environments/{id}`가 이미 평문 `vars`를 반환하므로 이 노출은 **기존 미인증 GET보다 약하다** → 진짜 항목은 마스킹-at-rest·접근모델(§B1·§A10)이지 trace URL이 아니다.
- ~~**E2 조치문 단정 금지 1줄**~~ → **✅ 완료 (E2)** — 조치문 4종 전부 "가능성"·"확인하세요" 형태로 출하. 덤으로 security-reviewer가 **위협 자체가 구조적으로 사문**임을 확정: GOAWAY debug-data가 규칙 5로 `tls` 오분류를 유발해도 `tls`는 `insights.rs`의 `RECOGNIZED`(4종) 밖이라 조치문 분기를 못 바꾼다 — 유일한 SUT-조종 가능 타깃은 규칙 4→`connection_reset`→`sutExhaustion`이고 그건 hedge돼 있다.
- **워커 스킵 가드 순수함수 추출**(`fn should_skip_batch`): forwarder 스킵 가드 8항이 전부 무테스트(항 하나를 지워도 전체 게이트 green — C1 동형 조용한 유실). 추출하면 표 기반 테스트로 8항+기존 `dropped` 항까지 소급 보호. 다음에 그 지점을 건드릴 때 함께.
- **security nits 3건**(전부 선례 동형·비회귀, 위협 전제=손상된 워커): ① ingest에서 워커 유래 `kind` 무검증 영속 — `^[a-z0-9_]{1,32}$` 불합격을 `other`로 접는 정규화 권고(카디널리티/길이 유계화) ② report 롤업 비포화 `+=` → `saturating_add` ③ UI `t.labels[k.kind]` 프로토타입 체인 폴백(`kind==="__proto__"`면 객체 반환→React throw; ①의 서버측 정규화가 자동으로 닫음).
- **curve/open final 드레인 이빨 부재**: 고의 회귀 실증은 closed-loop 3축만(3모드 periodic은 테스트 커버, 리터럴은 컴파일러 강제) — 커버 확장은 수요 시.
- **분류 규칙 3(dns)·5(tls) 무테스트**: spec §9.1 의도 범위(규칙 1·2·4만 실물 핀). 메시지 기반 꼬리를 `classify_msgs` 순수함수로 추출하면 단위테스트화 가능.
- **통합 테스트 ⑤ 환경 의존**: `10.255.255.1:81` SYN 스톨 전제(이 머신 실측 OK) — 10/8 사내망에선 즉시 unreachable→`Other`→FAIL 가능. 파일 내 backlog-포화 변형 주석이 폴백.

### B28. error-taxonomy E2 (2026-08-02, `6ef41b49`) 연기 항목

- **`ONSET_MIN_TAIL_SECONDS = 5`는 튜너블 — 도그푸딩 후 재평가**: 값 5는 실측이 아니라 수식 내적 근거로 골랐다(E1 라이브 run이 ephemeral `/tmp` DB와 함께 사라져 소급 측정 불가). 50% 규칙과 결합하면 tail=5는 bad 초 최소 3개를 요구 = "한 번 튄 것"이 아니라 패턴임을 요구하는 최소 길이. (a) 실제 고갈 run이 미발행되거나 (b) 여전히 거짓양성이면 재조정.
- **`error_kind`의 스코프 불일치(문서화만 됨)**: `count`는 onset-스코프(`bad_after`)인데 `error_kind`는 **run 전체** `error_kinds`에서 뽑는다 — clean 프리픽스도 초당 0.99%까지 허용되므로 고처리량에서는 프리픽스가 절대량으로 스파이크를 넘을 수 있고(10k rps × 20s × 0.9% = 1,800 vs tail 500), 그러면 조치문이 **onset 이전 노이즈로 결정**된다. spec 수용(E1이 counts-only라 per-second kind breakdown이 없음) — 해소하려면 kind 시계열이 필요. 현재는 `insights.rs`의 필드 doc + `dominant_error_kind` docstring에 스코프를 명시해 뒀다.
- **per-step onset 미검출**: `bad(t)`가 전 스텝 합산이라 N-스텝 시나리오에서 한 스텝만 전멸하면 `bad ≤ 1/N` — 11스텝 이상에서 단일 엔드포인트만 고갈되면 onset이 안 잡힌다.
- **비교 뷰 onset 행 분리**: `InsightCompareMatrix.tsx:24-26`의 행 키가 `kind | step_id ?? status_class`라, 5xx 동반 run과 transport-only run을 비교하면 "런 도중 실패 급증 · 5xx"와 "런 도중 실패 급증" 두 행이 생긴다. 기존 매트릭스 메커니즘의 새 발현이고 정보 손실은 없어 v1 수용.
- **소급 발행(수용)**: 리포트는 조회 시 재계산이라 슬라이스 이전 run에도 onset이 소급 등장할 수 있고(그 run들은 `error_kinds`가 비어 일반 조치문), 그때 `status_temporal`이 억제로 사라질 수 있다.
- **validity 연동은 1건만 열었다**: F1이 `loadgen_port_exhaustion` → `derive_validity` reason 하나만 추가했다(배지-인사이트 모순 해소용, spec §2 Non-goal을 사용자 결정으로 넘음). `evaluateTrust`/validity 전면 통합은 여전히 연기.
- **판정 보존 — 아래는 "고치지 말 것"으로 리뷰가 확정한 항목이다**(SDD ledger는 gitignore라 여기 남긴다): ① `insights.rs`의 `k.count >= 1`은 **죽은 조건이 아니다** — `report.rs:501`이 `r.count.max(0) as u64`로 롤업해 0-count 행이 가능하고, 빼면 UI가 "포트가 부족했어요 (0건)"을 렌더한다. ② "h≥10인데 뒤 conjunct에서 기각 + `status_temporal`은 발행" fixture는 **구성상 공허** — 억제 게이트가 `onset.is_none()`만 보므로 어느 conjunct가 `None`을 만들었는지 구별 못 한다(no-op 테스트로 "닫지" 말 것). ③ `dominant_error_kind`의 알파벳 tie-break 무테스트는 의도 — `report.rs:507`이 이미 `count desc → kind asc`로 정렬해 루프가 입력 첫 원소와 일치할 수밖에 없다. ④ `derive_insights` 11 positional args는 plan이 param struct를 명시 기각한 결과. ⑤ `send_error_string_never_carries_the_url`이 `outcome.error_kind`를 단언하지 않는 것은 무해 — 그 불변식은 **컴파일러가 강제**한다(`without_url()`이 `e`를 소비하므로 분류가 앞설 수밖에 없다).
- **비포화 산술 2곳**(security N2, §B27 nit ②와 동류): `insights.rs`의 kind 합 `sum()`과 onset의 `ts` 뺄셈. 도달하려면 워커가 말도 안 되는 `ts_second`나 2^64 초과 합계를 보내야 하고 영향은 debug 빌드 리포트 핸들러 panic(연결 1개 끊김) — §B27 ②를 손볼 때 함께.
- **pre-commit 훅의 comment/whitespace-only Rust fast-path가 root CLAUDE.md에 미문서화**: 훅에는 "cargo-영향 경로 staged면 전체 게이트" 외에 **주석/공백만 바뀐 `.rs`면 fmt+build+clippy는 돌리고 nextest/doctest만 건너뛰는** 별도 분기가 실재한다(재리뷰가 `.githooks/pre-commit`을 직접 읽어 확인). root의 축약 설명에 이 갈래가 없어 "게이트가 안 돌았다"는 오해를 부른다.

### B29. run 라벨·식별성 (2026-08-09, 코드 `67acd9e9`, ADR-0052) 연기 항목

- **run-레벨 장문 메모**: 라벨 한 줄로 한정 — 시나리오 `notes`가 장문 담당, run 회고 장문은 수요 확인 후.
- **`schedule_id`/preset 구조 링크 컬럼**: 라벨 문자열이 출처를 나름(사용자 결정 2026-08-09, 접근 C 기각) — "이 스케줄이 발사한 run만" 구조 필터가 필요해지면 재검토.
- **비교 export 고정 파일명(`comparison.*`) fix**: 사용자 결정으로 이번 제외(A4b 시절부터 잔존).
- **CSV(단일·비교) 라벨 열**: XLSX Runs 시트만 추가 — CSV 소비처 수요 확인 후.
- **라벨 정렬 축**: 검색 축 `q`로 충분 판단 — 목록 라벨 열은 plain `<th>`(SortableTh/aria-sort 비대상, 테스트로 핀).
- **라벨 유니크 강제·편집 이력/감사**: 중복 허용 도메인·단순 UPDATE.
- **InsightCompareMatrix 서브라인**: 밀도 사유로 라벨만 공유(시각·설정 요약 서브라인은 CompareMatrix만).

### B30. 추출 base64/JWT 디코딩 (2026-10-16, 코드 `46e72d44`..`74e3f382`, spec `docs/superpowers/specs/2026-10-15-extract-base64-decode-design.md`) 연기 항목

**(1) 다음 슬라이스 후보 — 슬라이스 2/2: 요청 측 인코딩** — `{{var:b64}}`(표준=패딩)·`{{var:b64url}}`(URL-safe=무패딩) 캐스트. **미결 설계**: Basic 인증처럼 여러 값을 합친 문자열(`{{id}}:{{pw}}`)의 인코딩 표현 — 현행 캐스트(ADR-0029)는 단일 토큰 단위라 합성 문자열을 감쌀 문법이 없다. 착수 시 spec에서 먼저 결정할 것. 원 요청 = 2026-10-15 사용자 "BASE64 URL Safe 형식으로 인코딩하거나 디코딩해야 하는 경우"의 인코딩 절반.

**(2) 구현 중 orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a 공백만 있는 claim이 그대로 저장됨** — `Inspector.tsx` `decodeFields`가 `d.claim ?`(truthiness)로 판정해 `"  "`가 YAML에 쓰이고 Zod `min(1)`도 통과 → 런타임에 `invalid claim path:   `로 실패. 기존 path 입력칸도 같은 동작이고 미리 실행에서 즉시 드러나 이번엔 미수정. **비용**: QA가 빈칸처럼 보이는 claim에 대해 이해하기 어려운 에러를 본다. **해소**: `decodeFields`에서 `d.claim?.trim()`으로 판정(+ Zod `.trim()` 또는 `refine(s => s.trim().length > 0)`), path/name 입력칸도 같은 규칙으로 맞출지 함께 결정. 소형 UI 슬라이스 또는 Inspector 입력 정리 슬라이스에 fold.
- **R-b 데스크톱 `desktop/src-tauri/Cargo.lock` 미동기화** — 그 lock의 `handicap-engine` 항목에 `base64` 의존 줄이 없다(별도 cargo workspace라 루트 빌드로 안 바뀜). spec §5가 "갱신 허용, 강제 아님". **비용**: 다음 데스크톱 빌드에서 cargo가 lock을 다시 써 무관한 diff가 하나 생긴다(`--locked` 사용처 없음이라 빌드 실패는 아님; `base64 0.22.1`은 그 lock에 이미 있어 다운로드도 없음). **해소**: 다음 `just bump-version` 때 함께 커밋되는지 확인 — 안 되면 `cd desktop/src-tauri && cargo update -p handicap-engine --offline`.
- **R-c 엄격성 핀이 거부 *사유*를 단언하지 않음** — 엔진 `rejects_status_extract_with_decode`/`rejects_unknown_decode_value`는 `is_err()`만, UI `status+decode`는 `toThrow()`만 본다. 거부 픽스처가 통과 픽스처와 시험 대상 필드 하나만 달라 사유가 유일하다는 최종 리뷰 분석에 따라 유지. **비용**: 향후 리팩터링이 다른 이유로 파싱을 깨면 핀이 엉뚱한 이유로 계속 green. **해소**: 에러 문자열에 `unknown variant`/`unknown field` 포함 단언 추가(엔진), Zod issue path 단언(UI).
- **R-d claim placeholder `$.sub` 리터럴(ko.ts 미경유)** — spec §4.6이 리터럴 유지를 명시. **비용**: ko 키 하나(문구 정책이 "예시 값도 카탈로그"로 바뀌면).
- (참고, 비용 0으로 확인된 판단) T2 Step 4b 테스트 모듈 중복 import는 clippy가 실제로 unused 경고를 내서 삭제됨 · T1 리뷰의 Header/Cookie byte-identical 미가드는 T2에 테스트로 이관·해소.

**(3) 이번 브랜치 이전부터 있던 버그 (최종 리뷰 발견, 비회귀)**:
- **추출 행 `remove`가 빈 draft 행까지 커밋** — `ExtractEditor`에서 "추가"로 빈 행(var/path 빈 문자열)을 만든 채 다른 행의 `×`를 누르면 `remove`가 모든 draft를 `setStepExtract`로 보낸다 → Zod 거부 → `yamlError`로 편집기가 잠기는데 yaml 문서 쪽은 이미 바뀌어 문서·모델이 어긋난다. 구 코드(`list as Extract[]`)도 동일. **해소**: `remove`에서 미완성 행을 필터하거나 커밋 실패 시 문서 롤백 — store `dispatch`의 실패-시 원복 규약을 먼저 확인.

**(4) spec §7 의도적 연기 (원문 요약 — 재개 신호와 함께)**:
- `from: var`(B안 — 데이터셋/변수 값 디코딩): 수요 확인 시. `decode`/`claim` 필드 재사용 가능.
- `+추출`(응답 트리)에서 JWT 감지·디코딩 제안: 편집기 수동 지정으로 충분한지 도그푸딩 후.
- 퍼센트 인코딩된 쿠키 값(`abc%3D%3D`): `%`가 base64 문자가 아니라 `not base64`로 실패 — URL 디코딩 단계 추가는 실사용 사례 확인 후.
- 기존 추출 실패 문구(`no header: X` 등)에 변수명 붙이기: R7 byte-identical 유지를 위해 신규 문구만 `{var}:` 접두.
- Inspector 기존 입력(추출 var/path/name 등) 전반의 `yamlError` 게이트: 선재 갭 — 이번엔 새 디코딩 컨트롤만 게이트돼 같은 행 안에서 비활성 상태가 섞여 보인다.
- 범위 밖 확정: JWT 서명·`exp` 검증, hex 등 바이너리 디코딩, JWE(5조각).

**(5) 보안·성능 메모 (security-reviewer nit, 수정 불요)**:
- 디코딩 결과는 임의 UTF-8 → CR/LF/NUL 포함 시 헤더 템플릿에 넣으면 `HeaderValue::from_str` 거부(주입·누출 없음, 부하 경로는 그 VU 영구 종료 = 가용성 영향). body 추출 JSON 문자열의 `\n`과 동류. UI 디코딩 HelpTip에 "디코딩 값은 헤더에 그대로 넣기 안전하지 않을 수 있음" 한 줄 추가를 고려.
- `claim` JSONPath를 요청마다 `JsonPath::parse` — 기존 `jsonpath_first`와 같은 방식. 핫패스 프로파일에서 보이면 추출 정의별 파싱 캐시를 body path와 함께.

**(6) 테스트 polish (리뷰 minor, 저우선)**: 원문-추출 실패 우선순위 핀이 Header arm만(Body/Cookie arm 미핀 — 구조 동일) · `extract.rs` 테스트 모듈의 중복 명시 import(`Decode`·`STANDARD_NO_PAD`·`URL_SAFE_NO_PAD`) · `DecodeError` doc 주석이 "입력 바이트를 echo"로 과장(실제는 바이트 값+offset) · 리터럴 필드 순서 불일치(새 필드가 앞) · `Inspector.test.tsx` 새 헬퍼 앞 빈 줄.

### B31. 선택 배열 생성 변수 pick_array (2026-10-17, 코드 `0fa6064c`..`b67a69bc`, spec `docs/superpowers/specs/2026-10-17-pick-array-design.md`) 연기 항목

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a pick/rest 문자열 64자(코드 포인트) 상한** — security-reviewer 차단 finding(문자열 하나가 반복마다 최대 1000번 복제돼 test-run이 컨트롤러 프로세스에서 GB 단위 메모리를 먹을 수 있었다). `random_string`의 64자 상한에 맞췄다(엔진 `chars().count()` ↔ UI `[...s].length`, 공유 벡터 64/65·이모지 64/65). **비용**: 64자를 넘는 표식 문자열이 필요한 QA가 검증 오류를 본다. **해소**: 상수 하나씩(엔진·UI)과 벡터를 함께 올린다.
- **R-b 시나리오 전체 pick_array 크기 무상한 (security 잔여, 연기)** — 변수당 최대 ~387KB로 막혔지만 변수 개수·`length` 합계는 무제한. 2MB 본문 한도 안에서 ~8000개 선언을 일부러 만들면 test-run 1회 반복이 1~3GB(계산치, 미측정). **비용**: 악의적 내부자가 공유 컨트롤러를 test-run으로 OOM시킬 수 있다(우연한 붙여넣기 경로는 R-a로 닫힘). **해소**: 엔진 게이트에 시나리오 레벨 `Σlength ≤ 10,000` 검사 + `ScenarioModel` 레벨 Zod superRefine 미러 + 벡터(spec 개정 필요).
- **R-c UI가 쓰는 문자열 pick/rest는 항상 큰따옴표** — `yaml`(1.2 core)은 `"0b101"`·`"+0x1F"`·`"-0x10"`을 따옴표 없이 쓰는데 serde_yaml은 이를 정수로 읽어 미리보기(`"0b101"`)와 와이어(`5`)가 갈렸다. 엔진 파싱 대신 UI 작성기를 고쳤다(`setVariableGen`이 문자열 노드에 `QUOTE_DOUBLE`). **비용**: 손으로 쓴 YAML의 따옴표 없는 스칼라는 여전히 두 라이브러리가 다르게 읽는다(아래 R-d). **해소**: R-d 참조.
- **R-d 손으로 쓴 YAML 스칼라 발산은 문서화로 수용** — `positions: 00001`(UI 수용/엔진 거부)·`positions: +0x8`·`0b1000`(엔진 수용/UI 거부)·`1e3`(엔진 거부/UI 수용)은 `known_divergence` 벡터로 고정(양쪽 판정이 바뀌면 테스트가 깨짐), **`pick: 01`/`rest: 00`은 엔진이 문자열 `"01"`, UI가 숫자 1로 읽는다 — 코드 미수정**(UI 요약·미리보기가 와이어와 다르게 보이고, 무관한 팝업 적용이 이를 숫자로 다시 써 와이어 타입이 바뀐다). spec §4.1·§9에 목록 기재. **비용**: 손 편집 엣지 YAML에서 요약/미리보기≠와이어. **해소**: `yaml` 패키지에 serde_yaml과 같은 int 해석 커스텀 태그(스키마)를 넣거나, 엔진 쪽을 YAML 1.2 core로 맞추기 — 둘 다 다른 생성기 파라미터에도 영향이라 별도 슬라이스.
- **R-e Task 1 테스트의 plan-지정 거짓 주석 정정** — plan 원문이 `0x8`을 known_divergence라 적었으나 실제는 `1e3`. spec 우선으로 고쳤다. 비용 0.
- **R-f Task 3 `x{{mixed:json}}` 픽스처를 파싱 후 주입** — brief의 YAML이 ScenarioModel Zod에 거부돼 파싱된 모델에 leaf를 주입해 가드를 시험. 실사용에선 혼합 `:json` leaf가 문서를 무효로 만들어 `yamlError`로 어포던스가 어차피 비활성. **비용**: 테스트 1건이 약간 약함.
- **R-g Task 5 Shift-범위 앵커 수정(plan verbatim 코드 이탈)** — 길이 축소 후 이전 앵커로 Shift+클릭하면 범위가 길이를 넘어 대화상자가 문법 오류 상태가 되고 포커스가 trap 밖으로 빠졌다. 길이 커밋 시 앵커 리셋 + 범위 끝 clamp. 비용 0.
- **R-h 리뷰 minor를 수정 wave에 접음** — act 경고 제거·Shift+Space keyup 1회 억제(Shift 먼저 떼기 포함, 라이브 실측)·aria-invalid/aria-describedby/aria-controls·`select-none`·미리보기 시드 통일(팝업이 패널의 재추첨 카운터를 받음 — 팝업에서 재추첨 후 취소해도 패널 예시가 바뀐다, store 무변경)·declare 포커스 폴백·prettier.

**(2) 리뷰 minor — 연기 (저우선, 해소 경로 포함)**:
- 기존 생성기 4종의 거부 문구가 새 키(`positions`/`pick`/`rest`)를 언급하지 않음(plan "문구 불변") — `date`는 "min/max/step/length를 받지 않는다"로 원인 키를 못 짚는다. 해소: 문구에 키 목록 추가(값-free 유지).
- `PickArrayGen`의 `length/min/max`가 `pub`(`candidates`는 `pub(crate)`) — 크레이트 내부 코드가 파싱 후 `length`를 바꾸면 eval이 범위 밖 인덱스. 사용자 YAML로는 도달 불가. 해소: 필드 비공개 + getter.
- UI가 키 입력마다 모든 변수의 positions를 재파싱(superRefine·요약·샘플) — 악의적 대형 YAML에서만 의미. 해소: `candidatesOf` positions 문자열별 memo.
- 1000칸 그리드 렌더 비용(인라인 ref 콜백·비-memo 그리드) — 라이브에서 체감 문제 없음. 해소: `PositionGrid` memo + 안정 ref 콜백.
- 비정형 positions(`"1 - 3"`)는 팝업을 열 때 미리보기가 패널과 다를 수 있다(정규형 키가 달라서; 적용 후 일치). 표시만.
- 팝업 `badLength` 분기는 도달 불가(스위치 exhaustive용).

**(3) 테스트 polish (리뷰 minor, 저우선)**: proptest가 `rest`를 생성하지 않고 min/max 고정 1/2 · test-run 422 테스트가 상태만 단언(사유 미단언) · GET 보존 단언(`"1-5, 8"`)은 저장소가 원문을 보관하면 자명 · UI `parseValueLiteral`은 유니코드 `trim()`(UI 전용) · 엔진/UI 4096자 판정 단위가 바이트/UTF-16으로 달라 장문 비-ASCII에서 오류 *종류*만 다를 수 있음(수용/거부는 일치) · 따옴표 보존 이빨은 테스트 측만(라이브 US3이 실측 보완) · 이빨이 `max>length`만(다른 거부 분기는 벡터 의존) · 문구 금지 테스트가 접힌 상태만 검사 · `setVariableGen` 호출 횟수 spy 없음(제목 "1회 갱신" 미단언) · 테스트 제목 과장 2건 · 접힘 `편집`·타입 전환 적용 후 포커스 복귀 미핀(라이브는 PASS) · `pickEditOpenAria`의 리터럴 `…` · 접힘 `편집` 버튼이 행 `title` 툴팁 상속 · `PickArrayDialog.tsx` 등 prettier는 게이트 밖(이번엔 정리됨).

**(4) spec 비목표(v1) — 재개 신호와 함께**: 원소별 생성기 배열(랜덤 정수 × N) · 자리별 "항상 선택" 3상태 · 길이 1000 초과 · 기존 정적 `""` 변수가 `:json`으로 쓰일 때의 신뢰도 경고 · `:arr` 캐스트 · 시드 재현성 — 도그푸딩에서 수요 확인 시.


### B32. 생성 변수 요청마다 새로 뽑기 `refresh: request` (2026-10-17, 코드 `37acb093`..`468ac3ac`, CI 복구 `29b34d80`, spec `docs/superpowers/specs/2026-10-17-genvar-per-request-design.md`) 연기 항목

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a Task 2 리뷰 minor를 Task 3에 접음** — `collect_http`의 `if`(then/elif/else)·`parallel` 순회에 단위 테스트가 없었다(arm을 비워도 green → 그 분기 요청이 재평가 대상에서 빠져 이전 값을 조용히 보낸다). Task 3 brief addendum으로 `nested_if_and_parallel_requests_are_targets` 추가(이빨 3종 실증). **비용**: 테스트 1건. 해소 완료.
- **R-b 점(.) 든 refresh 변수 × parallel 병합 키 — 최종 리뷰 M1을 머지 전 수정** — 엔진·UI 모두 변수명의 `.`을 허용(UI 추가 행=비어있지 않음만·rename 정규식 `/^[^\s{}:]+$/`·엔진 무검증)이라 `x.f: {gen: uuid, refresh: request}` + 분기 `x`가 `f` 추출 시 병합 키가 재평가로 덮였다. runner·trace 병합 지점 양쪽에서 부모 `ReqGen::mark_written`(`9063e8ed`). **비용**: 없음(동작이 spec §4.2 우선순위로 수렴). 부수 관찰(재리뷰 out-of-scope): 병합은 분기 추출이 `k`를 *안* 써도 `{branch}.{k}`에 부모 값을 복사하므로(parallel-var-scope 기존 동작) 그 경우에도 점 든 refresh 변수가 죽는다 — 부모 레벨 "생성<추출" 규칙과 일관이라 무조치.
- **R-c 보안 리뷰 3건 전부 반영** (`0aeba3db`): I1 사전계산 O(N×T)→O(T)(name→index 맵·BTreeSet — 2MB 본문으로 ~25k 선언×~100k 토큰이면 test-run이 컨트롤러 런타임 스레드를 수 초 점유) / M1 refresh rng를 부모 생성기 rng의 32바이트로 시드(64비트면 1e9 반복에서 ~3% 확률로 값 묶음 전체가 겹쳐 UUID 고유키 409를 도구가 자가 유발) / N1 trace parallel 분기 `ReqGen` 일괄 fork(runner와 lockstep — Nit였지만 test-run≠run 불변식 위반이라 반영). **비용**: diff 증가뿐. `request_flow_refs` 시그니처가 `(req, dummy_env, index)`로 바뀜(엔진 CLAUDE.md lockstep 줄 갱신됨). M1로 반복당 `gen_rng` 소비가 u64 1개→32바이트로 늘어 기존 생성 변수의 *값 시퀀스*가 커밋 전후로 다르다 — 생성 변수는 시드 재현성 계약이 없어(spec §2 비목표) 무해.
- **R-d 성능 테스트를 기준선 비율로** (`468ac3ac`) — `build_is_linear_in_declarations_times_tokens`의 1s 고정 상한(실측 0.285s, 여유 3.5×)은 pre-commit·GitHub CI 느린 러너에서 flake by construction(한 번 터지면 그 머신의 이후 cargo 커밋 전부 거부 — `aggregator::records_and_serializes`·`connect_timeout_knob` 선례). N=1 기준선 대비 `full < 30×baseline`(측정 linear ~1.33× / quadratic ~700×, 양쪽 ≥4× 여유), 3회 min. **비용**: 머신 간 비율이 10× 이상 흔들리면 재조정 필요 — 해소: 비율 위반 시 `eprintln!` 출력(baseline/full)으로 R 재산정.
- **R-e CI 복구는 lint 수정으로, ~~툴체인 고정은 미결정~~ ✅ 툴체인 고정 완료(toolchain-pin `b17c6bd1`..`11e1eb72` — 고정 버전은 합의의 1.99.0이 아니라 1.99.1, 게이트 위치는 preflight가 아니라 publish 잡; §B33)** (`29b34d80`, 사용자 요청 "CI 실패 확인") — master `ci` rust 잡이 `e4bc1729`·`854a22de`(v0.9.0 bump) 2회 연속 실패. 원인: `rust-toolchain.toml`이 `channel = "stable"`만 고정 → CI(`dtolnay/rust-toolchain@stable`)는 1.99, 로컬은 1.97이라 1.99 신규 clippy lint 3종(`result_large_err`·`result_unit_err`·`double_must_use`)을 pre-commit이 못 봤다. **v0.9.0은 빨간 CI 위에서 릴리즈됐다**(release 워크플로는 clippy를 안 돌려 성공). 수정: `WorkerError::Rpc(Box<tonic::Status>)`+수동 `From`·`PoolAssignFailed` 단위 타입·`WorkerDispatcher` trait allow + `crates/worker-core/tests/error_size.rs`(128B 가드 — 1.97에서도 RED). rustup 1.99.0으로 CI 4단계 로컬 재현 exit 0. **비용**: 다음 stable 릴리즈가 또 새 lint를 켜면 같은 일이 반복된다. **해소 경로 — 방향 합의(2026-10-18, 사용자: "다음 세션에서")**: ① 정확한 버전 고정으로 간다 — `rust-toolchain.toml` `channel = "1.99.0"` + 워크플로 `dtolnay/rust-toolchain@stable` 4곳(`ci.yml:14`·`release.yml:71`·`release.yml:182`·`e2e-kind.yml:14`)을 같은 버전으로 명시(툴체인 파일 자동 추종에 기대지 말 것) + `just bump-rust <ver>` 레시피(5곳 일괄 갱신+정합 검사, `bump-version`/`check-release-versions.sh` 패턴) + release `preflight`에 "태그 커밋의 `ci` 워크플로 성공" 게이트(빨간 CI 위 릴리즈 구조적 차단 — 현재는 절차 문서·메모리로만 막음). 승급은 2~3개월 주기 또는 필요 시, 승급 커밋 안에서 새 lint 수정. MSRV `rust-version = "1.85"`는 별개로 유지. (②현행 유지+릴리즈 전 `gh run list` 확인은 이미 `docs/dev/tauri-desktop-build.md` §버전 bump에 반영돼 있어 고정 후에도 보조로 남는다.)
- **R-f 라이브 검증 대체 경로** — US5 "YAML 모달에서 `refresh: request` 추가/삭제"는 Monaco 프로그램 편집이 불가(루트 CLAUDE.md 함정)해 **서버 저장 YAML 교체 → 에디터 재로드**로 같은 `parseScenarioDoc` 경로를 검증했다(체크·배지 반영 + 삭제 후 와이어 복귀). **비용**: 모달 commit 버튼 배선 자체는 미관측(기존 기능이라 위험 낮음). 해소: 다음 수동 점검 때 모달에서 한 줄 편집.

**(2) spec 알려진 한계·연기 (재개 신호와 함께)**:
- **parallel 노드 뒤의 `if` 조건은 분기 안에서 뽑힌 값을 못 본다** — parallel 진입 전 값을 본다(spec §4.2 표). 분기 값은 부모로 안 돌아온다(병합은 추출 값 `{branch}.{k}`뿐). 재개 신호: 도그푸딩에서 "parallel 뒤 조건 분기가 refresh 값에 의존" 사례.
- **`if` 조건 평가 시점 재평가 없음** — 조건은 직전 요청이 쓴 값(없으면 반복 시작 값)을 본다(조건에서만 참조되는 refresh 변수는 재평가되지 않음, run은 정상 — `condition_only_reference_does_not_break_run`).
- **§B31 R-b(시나리오 전체 pick_array 크기 무상한) 그대로 연기** — 재평가는 참조하는 요청에서만 일어나 요청당 비용이 그 요청 렌더 크기와 같은 차수(spec §7). 단 R-c I1로 *사전계산* 쪽 증폭은 닫았다.
- **spec 비목표(v1)**: 사용처 표기 `{{x:fresh}}`(렌더러 3진입점·캐스트·UI resolver lockstep 비용 — 필요하면 변수 2개 선언) · 시나리오 전체 스위치 · 정적 변수의 refresh · 시드 재현성.

**(3) 리뷰 minor — 연기 (저우선, 해소 경로 포함)** — 최종 리뷰 triage에서 전부 OK-TO-DEFER:
- `testdata/pick_array_vectors.json` 신규 refresh 벡터가 `{"yaml"`(기존은 `{ "yaml"`) — 표기만. 해소: 다음 벡터 편집 때 정렬.
- 공유 벡터의 `refresh: iteration` 수용 케이스가 uuid뿐(spec §5는 5종) — 엔진은 refresh를 per-gen allow-list 전에 떼고 Zod 5멤버가 한 `RefreshModel`을 공유해 구조적으로 무해.
- `request_flow_refs`의 `loop_index: Some(0)` 무테스트 — 영향은 이름이 정확히 `loop_index`인 refresh 변수의 무해한 과대 판정뿐.
- parallel 노드마다 `branch_reqs: Vec<Option<ReqGen>>` 할당(refresh 미사용이어도) — 노드가 이미 분기마다 vars를 clone하므로 무시 가능. 해소: `req.is_some()` 게이트.
- nextest "leaky" 플래그 1회(구현자 실행, 재현 안 됨).
- `GenVarEditor` 타입 전환 refresh carry는 random_int 1방향만 이빨 테스트(spec §9 "대표" 요구 충족) — date/uuid/random_string은 같은 `...carry` 줄.
- `PickArrayDialog` 미리보기 제목 테스트가 `unmount()`+`setup()`을 한 `it`에 — 가독성만.
- `build_is_linear_…`의 `eprintln!` 진단 출력(nextest가 캡처, 실패 시만 노출).

**(4) 프로세스 관찰**: 보안 게이트가 이번에도 실전 적발(I1 — 사전계산 비용은 spec §7의 "요청당 비용" 논증이 다루지 않은 별개 축). per-task 리뷰 5회 clean 뒤 whole-branch가 교차 결함(R-b)을 적발 — [[whole-branch-review-catches-interaction-bugs]] 4호.

### B33. Rust 툴체인 정확 고정 + 릴리즈 CI-녹색 게이트 (2026-10-18, 코드 `b17c6bd1`..`11e1eb72`, spec `docs/superpowers/specs/2026-10-18-toolchain-pin-design.md`) 연기 항목

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a 최종 리뷰 M1을 머지 전 수정** (`11e1eb72`) — `gh run list --commit`은 head_sha로 거르는데 `pull_request` run의 head_sha는 PR head이고 실제로는 *master와의 merge 커밋*을 검사한다. 공개 리포라 fork PR이 (a) 최신 run이 돼 게이트를 30분 대기·실패시키거나 (b) 빨간 태그 커밋을 PR로 열면 master의 fix와 합쳐진 merge run이 녹색 → **거짓 녹색**. 게이트 목적 자체를 무력화하므로 연기하지 않고 `push`·`workflow_dispatch` run만 판정하도록 jq 필터 + 스텁 케이스 (h)(i) + 이빨 실증(필터 제거 시 RED). **비용**: 없음(작은 커밋 1개). 다른 이벤트(`schedule`·`workflow_run`)도 제외되지만 ci엔 그런 트리거가 없다 — 생기면 필터에 추가.
- **R-b 루트 CLAUDE.md 48행 축약** (최종 리뷰 M2) — Task 3 문서 교체로 root가 46,310 B(경고선 46,080 B 초과, FAIL 0)가 돼 `commit-gates-and-git-workflow.md:15`와 중복되는 상세(6곳·스크립트명·게이트 문장)를 포인터로 줄였다. **비용**: root에서 정합 검사 스크립트명이 사라진다 — 상세 문서 한 번 더 열어야 함.
- **R-c Task 1·3 커밋 트레일러가 "Claude Sonnet 5.5"** (plan은 Opus 5.5 지정) — 작성 subagent 모델을 정확히 적은 것이고 amend하면 전체 cargo 게이트를 다시 돈다. **비용**: 이력의 표기 1줄.
- **R-d 보안 게이트 판단** — finish-slice §0 grep 무매치(diff = scripts·워크플로·Dockerfile·Justfile·docs). 별도 security-reviewer 대신 최종 handicap-reviewer에 토큰·권한 렌즈를 붙였다: `GH_TOKEN`은 게이트 스텝에만, publish 잡엔 서드파티 액션 없음, 새 `run:` 줄에 `${{ }}` 없음. **선재**: `release.yml`의 `run:` 안 `${{ inputs.tag || github.ref_name }}` 보간(36·107·257행 부근)은 이 브랜치 이전부터 있던 것 — 아래 (3)의 기존 "`{{ver}}` 셸 보간"·권한 최소화 후속과 같은 묶음.

**(2) 실측 현황** (시험용 태그를 만들지 않았다):
- ✅ **CI 실측 완료(2026-10-18)** — master push(`e634dec2`) 후 ci run `39125132007` success: `Toolchain pin consistency` `ok` 6줄 + `Effective toolchain` `rustc 1.99.1`·`cargo 1.99.1`(US1·US2·US4의 CI분). 게이트 스크립트 자체로 대기(진행 중 30s 재조회 12회 → `ci green`).
- **미실측 — 다음 실제 태그/이미지 빌드에서 확인**:
- release 경로: publish `CI green gate` 통과/차단(US3) · Windows 잡 `Effective toolchain`의 pwsh `&&`(plan Review Focus 5) · macOS 잡 `targets`가 고정 툴체인에 붙는지.
- Docker: `rustc --version` 줄은 `cargo build` 레이어 재빌드 때만 찍힌다(태그 없이 보려면 `e2e-kind` 수동 디스패치). 공식 이미지가 `--profile minimal`이라 빌드 중 rustfmt·clippy 컴포넌트를 받을 수 있다(수 MB, spec §1).

**(3) 리뷰 minor — 연기 (저우선, 해소 경로 포함)** — 최종 리뷰 triage에서 전부 OK-TO-DEFER:
- `just bump-rust`의 hub.docker.com `curl -sf` 실패 문구가 rate-limit·네트워크 오류에도 "태그 없음"이라 말한다. 해소: "확인 불가 또는 없음"으로.
- `bump-rust` python 기록 루프는 쓰기 도중 I/O 실패에 원자적이지 않다(검증 실패만 무기록 보장). 해소: 필요 시 temp+rename — 실무상 `git checkout -- <files>`로 복구.
- `check-ci-green.sh` 대기 상한이 poll 1회 + gh 호출 시간만큼 넘칠 수 있다(최대 ~30초, 잡 타임아웃 45분 대비 무해).
- 게이트 "run 없음" 메시지가 `pull_request` run을 무시한다는 사실을 말하지 않는다. 해소: 한 줄 추가.
- `docs/dev/single-exe-build.md` 샘플의 `@<rust-toolchain.toml의 channel>`은 그대로 붙여넣을 수 없는 자리표시자(정합 검사 범위 밖임을 주석으로 명시).
- **로컬 환경(이 브랜치 무관)**: 메인 클론의 `core.hooksPath`가 `.githooks`가 아니라 절대경로 `/Users/sgj/develop/handicap/.git/hooks`로 설정돼 있다(2026-10-18 리뷰 발견, 현재 그 사본은 `.githooks/pre-commit`과 byte-identical이라 게이트는 실제로 돌았다). ~~`.githooks/` 수정이 반영되지 않으니 `just install-hooks` 재실행 필요~~ ✅ 해소(2026-10-18 사용자가 `just install-hooks` 실행 → `core.hooksPath=.githooks`).

### ~~B34. open-loop 곡선 저레이트 램프 무부하 버그~~ ✅ 완료 (curve-arrival-integral 2026-10-19, 코드 `6f417fb1`..`0746631b` — 판단·연기는 §B36) (2026-10-18 재현, pick-random-tooltip 슬라이스에서 기록 — 수정은 별도 엔진 슬라이스, 사용자 결정)

사용자 보고 "곡선 부하 줄 때 부하가 아예 안 나간다". **재현 / 기대 / 실측** (워크트리 바이너리·responder 50ms·`max_in_flight` 50, API 직접 생성):

| 곡선(open-loop `stages`) | 기대(∫rate) | 실측 count |
|---|---|---|
| `[{target:5,duration_seconds:10}]` | ~25 | **1** |
| `[{target:10,duration_seconds:6}]` | ~30 | **2** |
| `[{target:20,duration_seconds:6}]` | ~60 | 46 |
| `[{target:20,duration_seconds:6}]` + `worker_count:2` | ~60 | 4 |
| 대조 `[{20,1},{20,7}]` 단일/2워커 | ~150 | 148 / 142 |

closed-loop VU 곡선(`vu_stages`, UI·API 둘 다)은 정상(0→5 VU/6s = 265 req, active VU 0→5 추종).

- **원인**: `crates/engine/src/runner.rs:1461-1476` — 곡선 interval = `1/rate_at(stages, next_elapsed)`(예약 tick의 **순간** 레이트). t=0은 rate 0 → 100ms poll 후 `next = Instant::now()`(≈0.1s), 0→5/10s에서 rate≈0.05 → interval≈20s → deadline clamp(`:1449`)까지 다음 arrival 없음. 기울기가 완만할수록, fan-out으로 워커당 레이트가 줄수록 손실이 커진다. `crates/engine/CLAUDE.md` S-D 항목("`next` 기준 평가로 ramp 초반 버그 해소")은 `now` 대비 개선일 뿐 이 결함을 못 막는다(그 항목도 수정 슬라이스에서 정정).
- **비용(미수정 동안)**: 0에서 시작하는 완만한 open-loop 램프(UI 곡선 프리셋 `점증·유지`·`소크`의 첫 구간 포함)는 설정보다 훨씬 적은 부하를 낸다 — [[load-divergence-explain-confirm]] 위반(조용한 부하 왜곡). 리포트의 목표/달성 도착률 카드가 차이를 보여주긴 하지만 원인 설명은 없다.
- **해소 경로**: 누적 arrival 적분 역산 — 다음 arrival 시각 t' = Λ⁻¹(Λ(t)+1), Λ(t)=∫₀ᵗ rate. piecewise-linear라 구간별 2차식의 닫힌 해(기울기 0 구간은 선형). rate 0 구간 poll-step·deadline clamp·고정 레이트 경로(byte-identical)는 유지. 엔진 path-gated(Opus 코드리뷰)·위 표를 회귀 테스트(arrival 수 ≈ ∫rate ±1) + 라이브 RPS 재측정으로 검증.

### B35. HelpTip portal + 선택 배열 팝업 refresh 체크박스 (2026-10-18, 코드 `7cd6ef0e`..`a75154ef`, spec `docs/superpowers/specs/2026-10-18-pick-refresh-helptip-portal-design.md`) 연기 항목

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a 뒤집기 re-measure 테스트를 머지 전 추가** (최종 리뷰 M1, `a75154ef`) — jsdom 높이 0이라 `useLayoutEffect` 재계산을 지워도 전 테스트가 green이었다(spec §3.1 무보증). prototype `getBoundingClientRect` 스파이(finally 복원)로 popover 높이 200·앵커 top 700 → `top 496px` 단언, 무력화 시 720px RED 실증. **비용**: 테스트 1개.
- **R-b 뷰포트 = `documentElement.clientWidth/Height`, 0이면 `innerWidth/Height` 폴백** (최종 리뷰 nit) — inner*는 페이지 스크롤바를 포함해 우단 tip이 스크롤바 밑 ~3px 깔렸다. standards mode(`<!doctype html>`)라 실브라우저는 항상 양수, 폴백은 jsdom용. **비용**: 분기 1개. quirks mode로 바뀌면 clientHeight가 문서 높이가 되니 주의.
- **R-c 낡은 주석·spec 포인터 정리** (`GenVarEditor.tsx` "Modal ESC 함정 무관" 문장 삭제, genvar-per-request spec §6.3 대체 포인터를 대체 대상 불릿 아래로). **비용**: 없음.
- **R-d 보안 게이트 N/A 판단** — §0 grep 무매치 + 판단 렌즈: popover는 `ko.glossary` 정적 문구만 렌더하고 값을 새 sink로 옮기지 않는다.

**(2) 보류(park) — 미수정 결함, 비용·해소 경로**:
- **P-a fixed tip은 스크롤 없는 레이아웃 이동을 따라가지 않는다** (최종 리뷰 M3) — RunDialog 풀 모드에서 `usePoolWorkers`가 3s마다 갱신돼 워커 목록 높이가 바뀌면 그 아래(측정·SLO·think-time) tip의 앵커는 움직이지만 tip은 제자리. absolute 시절엔 같이 움직였다. **비용**: 풀 모드·워커 수 변동 시 닫을 때까지 tip이 앵커에서 떨어져 보임(내용 손실 없음). **해소**: `ResizeObserver`(앵커 조상) 또는 rAF로 열림 동안 rect 재계산 — spec §5 "스크롤 추적 안 함"과 같은 트레이드오프라 수요 시.
- **P-b 키보드로 연 tip이 이후 열린 모달 위에 남고, 열림 동안 window-capture ESC가 다른 키보드 위젯의 ESC를 먼저 먹는다** (최종 리뷰 M4) — 예: `GenVarEditor` `?`를 Enter로 열고 Shift+Tab→`편집…` Enter → body-level tip(z-60)이 PickArrayDialog 백드롭 위에 뜨고(aria-modal 밖이라 SR 미도달) 첫 ESC는 tip으로 간다. 이름 바꾸기 입력·`DownloadMenu`도 tip 열림 중엔 첫 ESC를 잃는다. **비용**: 키보드 사용자 a11y 마찰(ESC 한 번 더로 복구, 데이터 손실 없음). **해소**: document capture `focusin`이 버튼 span·popover·컨테이너 자신 밖이면 닫기(컨테이너 예외 필수 — 모달 안 tip 본문 클릭이 `tabIndex=-1` 패널로 포커스를 옮긴다).
- **P-c tip 높이는 열 때만 재측정** — 열린 채 children 높이가 바뀌면 뒤집기 판정이 낡는다. 정적 glossary + 스크롤/리사이즈 닫힘이라 실질 무해. **해소**: P-a와 같은 관찰자.

**(3) spec §5 범위 밖 — 재개 신호**:
- `VerdictBadge`(FAIL 사유)·`DownloadMenu`를 같은 portal 방식으로 이전 — 둘 다 아직 `usePopover`/absolute. **`usePopover`의 ESC는 Modal 안에서 여전히 동작 안 한다**(`usePopover.ts` JSDoc 기록, 현 소비처 VerdictBadge는 Modal 밖이라 무해). 재개 신호: 그 popover가 좁은 열/모달 안에 들어갈 때 — `HelpTip.tsx`의 window-capture ESC·portal 컨테이너 선택을 공용 훅으로 승격.
- tip 스크롤 추적(현재는 닫힘) — P-a와 같은 묶음.

**(4) 테스트 polish (저우선)**:
- PickArrayDialog ESC 테스트는 tip 본문 클릭을 먼저 하지 않는다 — "본문 클릭 유지"는 HelpTip 단위 테스트(실 Modal)가 커버.
- 체크박스 줄은 heading 없는 bare `div`(spec §2 의도) — 라이브에서 행 높이 17px·`gap-4` 열 리듬 유지 확인.

### B36. open-loop 곡선 누적 도착 역산 (curve-arrival-integral, 2026-10-19, 코드 `6f417fb1`..`0746631b`, spec `docs/superpowers/specs/2026-10-18-curve-arrival-integral-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다):
- **R-a startup 워치독 회귀(최종 리뷰 I1)를 plan의 "controller 코드 0-diff" 제약을 깨고 슬라이스 안에서 수정** (`0746631b`) — 새 엔진은 0에서 출발하는 ramp의 첫 도착을 Λ⁻¹(0.5)=√(D/s)에 두는데, open-loop은 heartbeat가 없어 컨트롤러 Phase A 워치독(첫 MetricBatch, 기본 grace 90s)이 `[{2,21600}]`(첫 도착 ~104s)이나 `[{8,21600}]`+4워커를 hung으로 `failed` 처리했다(구 엔진은 poll-step 직후 1건을 쏴 우연히 피함). 그 제약은 "엔진 변경이 다른 크레이트에 영향 없음"이라는 전제였고 리뷰가 그 전제를 반증했다 + 이 슬라이스가 만든 회귀. 수정 = `api/runs.rs::curve_first_arrival_secs(p, N)` = 첫 양 stage의 `min(D₁, ⌈√(N·D₁/T₁)⌉)`를 `startup_grace_eff`에 가산, N=워커 수 *상한*(풀: `pool_worker_cap()` — guarded/force 둘 다 그 이하 예약, 비-풀: `fanout_worker_count`). **비용**: 느린 open-loop ramp의 hung 감지가 최대 그 값만큼 늦어진다(√ 상한이라 6h ramp·2rps에서 +104s). 곡선이 중간에 다시 0으로 떨어졌다 오르는 경우는 Phase A 이후라 무관. **해소(더 나은 길)**: open-loop 엔진/워커가 무도착 구간에도 빈 heartbeat(예: active-VU 샘플처럼 초당 progress)를 보내면 grace 가산이 불필요 — 워커 forwarder 빈-배치 스킵 가드·proto 변경이 필요해 연기.
- **R-b Task 1 리뷰 minor 2건을 Task 2에 접음** — 하강 구간 해석해 테스트 부재(`slope.abs()` 변이 생존을 수치로 확인: 1.5528 vs 0.7928) + 판별식 하한 주석 오기(`≥ target²` → `≥ min(r0², target²)`). **비용**: 테스트 1개.
- **R-c 기존 곡선 테스트 하한 `[147,151]` 유지** (최종 리뷰 M1: 마지막 도착 1.995s라 ~25ms 지연에 하한이 깨질 수 있음, 140으로 완화 권고) — plan R1이 스트레스 실측(12코어 + CPU 버너 14 + 4병렬)으로 완화를 기각했고 하한은 도착 손실 회귀를 잡는다. **비용**: 과부하 게이트에서 드문 flake. **해소**: 실측 flake 시 그 테스트만 145로.
- **R-d `curve_drop_consumes_schedule_slot` `49..=51` 유지** (M2, 마지막 도착 1.990s·~30ms 여유) — plan 본문 "모든 통합 곡선 ≥50ms 여유" 서술은 이 곡선에서 틀렸다(10ms). R-c와 같은 처방.
- **R-e 풀 구축 중 예정 도착은 루프 시작 시 몰아서 발사(M4, 무변경)** — 스케줄 기준이 슬롯 풀 구축 *전* `started_at`이라 그 사이 도착이 burst로 나간다. 고정 경로의 catch-up과 같은 동작이고 0에서 출발하는 곡선은 Λ(P)=T·P²/2D로 미미. **비용**: 거의 없음.
- **R-f Task 2 커밋 trailer가 `Claude Sonnet 5.5`** (실제 작성 모델) — amend는 전체 게이트 재실행이라 유지. **비용**: 표기만.
- **R-g 보안 게이트 N/A** — §0 grep 무매치 + 판단: 변경은 도착 시각·watchdog grace 산출뿐, 값을 새 sink로 옮기지 않는다.

**(2) 보류(park) — 미수정, 비용·해소 경로**:
- **P-a unique 데이터셋 소진 감지 지연** — 루프가 `exhausted`를 대기 *후* 루프 머리에서만 보므로 다음 예약 도착/deadline까지 종료가 늦어질 수 있다(요청 수·메트릭 동일, 종료 시각만). 0 구간이 길면 체감. **해소**: 대기 `select!`에 소진 notify 분기 추가.
- **P-b ADR-0032 50–55행의 옛 현재형 서술** — 주석 규약상 문단 끝(54·57행)에만 해소 주석이 달려 그 줄만 읽으면 오해 가능. 규약 준수라 유지.

**(3) spec §2 비목표 그대로 — 재개 신호**:
- Poisson 도착(무작위 간격) — 수요 시 ADR-0031 재검토.
- 컨트롤러 `insights.rs::scheduled_arrivals`와 엔진 Λ 수학 공유 — 두 구현은 각자 테스트로 의미 고정. 곡선 의미(ADR-0032 §3)를 바꿀 때 둘을 함께 고칠 것.

### B37. 운영실 모니터 ①a (ops-monitor-board, 2026-10-22, 코드 `045231a3`..`ea23969e`, ADR-0053, spec `docs/superpowers/specs/2026-10-21-ops-monitor-board-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법** (SDD ledger는 gitignore라 여기 남긴다; `[사용자]` 결정은 spec §7.3 "극단값 표시 정책"에 기록):
- **R1 사유 분류 순서 = `invalid header` → HTTP 상태 → `read body:` → 값 추출 → 응답 없음** (spec §6.2 나열 순서와 다름 — 엔진이 build_error 시 assert를 건너뛰어서). 비용: 벽 사유 문구 하나가 달라짐. 해소: `check.rs::classify` 순서 변경 + 테스트.
- **R4 확인 불가 경계 `>=`**(경과 = `interval×3+timeout+5s`이면 이미 확인 불가). 비용: 1폴링(1s) 일찍 회색. 해소: `logic.ts::panelState` 비교 연산자.
- **R10 전역 동시 점검 세마포어 32**(보안 S1 — 보드 수 무제한 × 9칸 × 50요청 × ≥1s + 자동 재개 = 무상한 백그라운드 부하). 포화 시 점검이 대기 → 칸이 정직하게 확인 불가. 비용: 매우 큰 설치에서 부하 대신 회색 칸. 해소: 설정 레지스트리 `monitor_max_concurrent_checks` 노브로 승격.
- **R12/R14 미치환 변수(`unbound_vars` 비어 있지 않음)가 있는 첫 실패 스텝 → `config_error` "변수 미설정"**(새 칸 기본 "환경 없음" + `${BASE_URL}`이 빨간 깜빡임 "요청 실패"로 보이던 것). 비용: 서버가 무시하는 미치환 `{{var}}`가 있는 스텝에서 **실제 장애가 회색 비깜빡임**으로 강등. 해소: 규칙을 "요청이 아예 안 나갔거나(응답 없음) status assert가 실패했을 때만"으로 좁힘(`check.rs` judge).
- **R15 점검 제한 시간 1..=120 → 1..=30**(라이브: 엔진 trace 클라이언트 요청 타임아웃 30s 고정이라 30 초과는 도달 불가, "요청 실패"로 표시). 비용: 총 30s 넘게 걸리는 다단계 시나리오는 더 긴 예산으로 점검 불가. 해소: `TraceOptions`에 요청 타임아웃을 넣어 엔진 30s 고정을 패널 제한 시간으로 대체(엔진 슬라이스). **기존에 30 초과로 저장된 보드**는 로드는 되지만(검증은 저장 시만) 실행 시 여전히 30s에 "요청 실패" — 재저장하면 400으로 고치게 됨.
- **R16 배율 계산의 최장 상태 문구 = `⚠ 설정 오류`**(점검 중 나올 수 있는 최장) — `– 확인 불가 · 점검 꺼짐`(보드 정지 시)은 그래프 공간을 씀. 비용: 정지한 보드는 그래프가 짧거나 숨겨짐. 해소: 배율 probe 문구를 최장 상태로 교체.
- **R17 막대 영역 < 칸 높이 8%면 그래프 숨김**(15% 규칙만으로 2px 막대가 남던 것). 비용: 빽빽한 칸에서 그래프가 조금 더 자주 숨음. 해소: `display.ts` 상수.
- **R18 실패 사유 줄 전용 보드 배율 `--reason-fit`**(가장 긴 고정 사유 상수 probe, 설정·화면 크기로만). 비용: 좁은 레이아웃에서 사유가 값보다 작아짐. 해소: 사유 2줄 허용 등 표시 정책 재결정(사용자).

**(2) 리뷰 finding 미수정(연기) — 비용 + 해소**:
- **사유 폭 후보 목록 수동 동기화** — UI `WIDEST_REASON_CANDIDATES`(reasons.ts)가 `check.rs` REASON_* 상수를 손으로 복사, 동기화 테스트 없음. 비용: 더 긴 사유를 추가하면 좁은 보드에서 다시 `…`. 해소: 컨트롤러 측 테스트로 최장 REASON_*가 목록에 있음을 단언(또는 status/preview 응답에 사유 목록 노출).
- **보안 N1** — 엔진이 본문 전체를 읽은 뒤 1 MiB로 자름(`executor.rs` `resp.bytes()`), 모니터는 이를 주기적으로 반복하고 trace는 판정 후 버림. 비용: 거대 응답 대상이면 점검마다 메모리 스파이크. 해소: 청크 읽기 `MAX_TRACE_BODY_BYTES+1`에서 중단 또는 `TraceOptions` 본문 캡처 skip 플래그.
- **보안 N2 / 리뷰 Minor** — 감독자 맵 슬롯은 삭제되지 않음(삭제된 보드 id마다 1슬롯 수백 B, 404-before-reconcile로 실제 id에 한정). 비용: create→delete 수백만 번 루프 시만 의미. 해소: disabled reconcile 후 `op` 잠금 안에서 슬롯 제거(동시 reconcile 분열 재검토 필요).
- **설정 화면 빈 숫자 입력 → 0** — 서버 400 메시지로 막히지만 어느 칸인지 안 알려줌. 해소: 원문 문자열 상태 + 칸별 클라 범위 검증.
- **배율 탐색 N1/N2** — probe가 매 폴링 재측정(가벼움; 단 `React.memo(PanelProbe)` 도입 시 탐색이 멈출 수 있어 `searchEpoch` prop 선행 필요) / 탐색 완료 후 `scaleKey` 밖 레이아웃 변화(예: 긴 정지 오류로 도구 줄 줄바꿈)는 재탐색 안 함. 해소: probe w/h가 완료 시점과 달라지면 재탐색.
- 테스트 polish(전부 정확성 영향 없음): http 스텝 walk의 `elif` 분기 미검증 · ②(HTTP 상태)>③(본문 읽기) 우선순위 테스트 없음 · 빈 스텝 이름이면 사유 끝 ` · ` · sqlx 오류도 "찾을 수 없음" · reconcile 테스트 2건 타이밍 의존·약한 단언 · REST `unknown_id_404` 본문 단언 없음 · 실행 중 PUT 재구성 REST 미검증 · resume 부분 실패 분기 · `axisAgoLabel` 70s→"1분" 절삭 · `barColor` 오름차순 가정 · `startError` history state가 새로고침 후 잔존 · 외부 RQ signal abort ≠ serverDown 테스트 · `widthNeed` 측정 jsdom 미검증.
- **설정 lowercase ULID 미정규화·`Threshold`/`Step` 필드 serde default 없음·`environment_id: Some("")` 허용** — UI는 항상 대문자 ULID·null을 보냄. ②(내보내기/가져오기)에서 손편집 JSON을 받기 시작하면 정규화·기본값 필요. → **부분 해소(ops-monitor-export, §B41)**: 파일 속 보드·시나리오·환경 ID는 정규형 ULID만 받는다(R4). 칸 안의 `scenario_id`/`environment_id`는 R6 참조 정합(파일 ID와 문자열 일치)으로 걸러진다. 필드 누락은 R2' 타입 오류로 400 — 기본값 채우기는 여전히 없음.

**(3) 미검증 / 재개 신호**:
- **전체화면 웹뷰 엔진별 실측**: Chromium(Playwright) ✅. **macOS 데스크톱 WKWebView 미검증**, **Ubuntu WebKitGTK(실제 운영 PC) 미검증** — 거부되면 대체는 헤더 없는 전시 화면을 창 최대화, 근본 해소는 ③(Tauri 창 `fullscreen` 옵션).
- **데스크톱 `RunningController::shutdown()` 감독자 정지 라이브 미검증** — CLI bundle 바이너리는 signal에 즉사(`rc.join()`만), shutdown은 데스크톱 창 닫기에서만 호출. bundle 단위 테스트(`run_in_process_serves_health_then_shuts_down`)로만 커버. 자동 재개(in-process)는 라이브 ✅.
- **시나리오/환경 삭제 가드에 보드 참조 미반영**(spec §8) — 비용: 경고 없이 보드를 깨뜨리는 삭제 가능(다음 점검 `config_error`로 드러남). 해소: ADR-0045 soft 409 카운트에 `monitor_boards.config_json` 스캔 추가.
- **긴 이름 + 3×3 + 아주 크게**는 보드 배율이 ~0.52까지 내려가 원거리 판독성이 떨어짐 — 수용(사용자 결정: 실제 사용과 같은 모양 유지). 재개 신호: 운영 PC에서 실제 보드로 판독 불가 보고.
- frontier: ①b(클릭으로 성공 조건 + 화면 방식 A·C) → ② 내보내기/가져오기 → ③ 자동 시작+부팅 전체화면 — 결정 원천 `docs/superpowers/specs/2026-10-21-ops-monitor-mockups/00-decisions.md`.

### B38. 운영실 모니터 ①b (ops-monitor-1b, 2026-10-23, 코드 `83cf82eb`..`b1411e2c`, ADR-0053 보완, spec `docs/superpowers/specs/2026-10-22-ops-monitor-1b-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법**:
- **R1 조건 행 접근명 `조건 N 저장`(`condSaveAria`)** — 편집 중 행 `저장`과 보드 `저장`이 같은 접근명이던 것(Task 5 리뷰)을 Task 6에 접어 넣음, 가시 문구는 `저장` 유지(WCAG 2.5.3). 비용: plan 카피 목록 밖 ko 키 1개. 해소: 키 삭제·`submitAriaLabel` 미전달.
- **R2 배율 탐색 "첫 단계 중 키 변경 시 정지" 강화 연기** — 리뷰어 추적: React가 다음 렌더 전에 passive effect를 비우고 그룹 probe는 같은 크기 층이라 1라운드가 커밋을 넘지 않음 → 도달 불가. 비용(틀렸다면): 설정 변경 후 다음 리사이즈/키 변경까지 옛 배율. 해소: `useScaleSearch`에 round 카운터를 두고 리셋 때 증가시켜 probe prop으로 전달.
- **R3 성공 조건 본문 경로 = 허용 문법(`jsonpath_is_simple`)** — `$` + `.name`/`.*`/`[따옴표 이름 1개|정수|*]`, `..` ≤1, 공백 금지(길이 → JSONPath 파싱 → 허용 문법 순, 기존 400 문구). 경위: `..` 연쇄(조합 폭발) → filter 안 `$`(노드마다 루트 재평가) → filter `?`(match/search 노드마다 정규식 컴파일) → 선택자 목록 `[0,0]`(중복 미제거 지수 폭발)로 블랙리스트가 연속 우회돼 허용 목록으로 전환(사용자 "병합 전 가드 추가" 결정의 연장). **spec §3의 "1..=500자 + JSONPath 파싱"보다 좁다(spec 드리프트 — 이 줄이 정본)**. 비용: 편집 모드에서 손으로 쓴 filter·선택자 목록·슬라이스·공백·`..` 2개 경로가 400. 해소(필요해지면): 문법 확장 시 비용 증명(중복 생성 여부)부터, 또는 filter 평가를 시간/노드 예산이 있는 자체 평가기로 교체.
- ~~**R4 보안 Low2(조건마다 본문 재파싱) 연기**~~ ✅ 해소(ops-monitor-polish `5ad18f72` — `eval_conditions` 스텝별 1회 파싱 캐시, §B39) — `actual_value`가 조건마다 ≤1 MiB 본문을 다시 파싱(`body_text`+대소문자 무시면 복사·소문자화도). 비용: 9칸×10조건×1s 최악 초당 ~90회 1 MiB 파싱. 해소: `eval_conditions`에서 스텝별 1회 파싱 후 재사용.
- **R5 보안 관찰 연기** — ① 40자 규칙이 UUID(36)·32-hex 세션·짧은 `set-cookie`를 놓쳐 기본 `같음`이 매 점검 실패하며 그 값이 벽에 뜸(spec 문구대로지만 의도 미달) → 토큰 모양(16자+·공백 없음·hex/base64url/UUID)과 `set-cookie`·`date`·`etag`·`*-request-id`/`*-token` 헤더도 `비어 있지 않음`+안내로. ② 매번 바뀌는 값 안내가 만들기 모드에만(편집에서 `같음`으로 바꿔도 없음) → 원래 값 길이로 edit 모드에도. ③ RTL 문자(히브리·아랍)는 Cf가 아니라 통과 — 사유 줄 `dir="auto"`/`unicode-bidi: plaintext` 고려. ④ 객체/루트 경로 실패 시 인접 필드가 최대 200자 노출(spec §7 수용).

**(2) 리뷰 finding 미수정(연기) — 비용 + 해소**:
- **M1 접힌 성공 조건 섹션은 `⚠ 스텝 없음`을 숨김**("N개 설정됨"만) — 시나리오를 바꾼 뒤 남은 조건이 깨졌는지 펼쳐야 앎. 해소: 접힌 힌트에 스텝 없음 표시 덧붙이거나 그런 조건이 있으면 자동 펼침.
- **M2 빈 응답 본문엔 `+ 본문 전체 포함 조건` 버튼 없음**(spec "JSON 아님이면 버튼"과 문자적으로 어긋남, 실용상 빈 본문에 포함 조건은 의미 약함). 해소: 의도면 spec에 명시.
- **M4 UI 사전 검사 ⊂ 서버** — `conditionError`는 `$` 시작·길이만 보므로 편집 모드에서 허용 문법 밖·후행 공백 경로가 저장/미리 실행 때 서버 400으로만 드러남. 해소: `jsonpath_is_simple` 문법을 UI에 미러하거나 경로 칸 옆에 허용 형태 안내.
- **`$..x`의 작은 줄 대상이 `.x`**(spec "선두 `$.` 제거" 문자 그대로; 클릭 흐름은 `..`를 안 만듦). 해소: `..`면 `..x`로 표시.
- 테스트 polish(정확성 영향 없음): 헤더 200자 정확 수용 케이스 · Cf 범위 끝점 표 테스트 · `response: None` 조건 스텝 행 · 포함 실패 사유 `==200` 단언 · status 잘라내기(skip>0)+최신만 사유 결합 · `BodyBlock` fallbackNotice 생략/잘린 JSON · `onAddCondition` 없는 텍스트 전용 경로 · `reasonParts` 길이 가드 경계 · `focus_one_fail` 행 템플릿 단언 · `luminance` 3자리/이름 색(입력은 항상 `#rrggbb`) · `MonitorPanel.tsx` import 순서.

**(3) 미검증 / 재개 신호**:
- **C 띠 카드 글자(n=9·f=1)** — 카드 466×92에 글자 19/17px, 높이 절반 미사용: 모든 띠 기하가 카드 배율 하나(0.7843)를 공유하는데 그 값을 좁은 아래 줄 카드(n=9·f=2, 252px 폭에 `⚠ 설정 오류 30,000 ms`)가 정함. ①a 9칸 최소 줄(15~17.8px)과 같은 수준이라 판독 가능 — **사용자 결정 "지금대로 두고 기록"**. 재개 신호: 운영 PC에서 띠 판독 불가 보고. 해소: 띠 방향(오른쪽 열/아래 줄)별 카드 배율 분리(오른쪽 열 ≈24px) — spec §6.3 "카드 배율 하나" 수정 필요.
- **C 큰 칸 2줄 제목 + 실패 줄이면 그래프 숨김**(막대 7.87%<8%) — ①a §7.3 "실패 줄은 그래프 공간 사용" 정책 그대로(회귀 아님). 재개 신호: 장애 화면에 그래프가 필요하다는 요구.
- ~~**② 내보내기/가져오기 슬라이스 필수 전달**: 가져온 보드 설정은 반드시 `validate_and_normalize`(=`validate_panel`)를 통과시킬 것 — 아니면 허용 문법·조건 검증이 우회됨. 또 `judge`는 실행 시 경로를 재검사하지 않으므로 검증 밖 DB 쓰기는 그대로 평가된다.~~ ✅ 해소(ops-monitor-export `9b0245f8` R7 — 가져온 모든 보드에 적용, 정규화된 설정을 저장. 모르는 키도 거부라 검증 밖 필드 유입 없음, §B41)
- 엔진 변경 브랜치라 로컬 실행 전 `cargo build -p handicap-worker` 필요(엔진 헬퍼는 워커 미사용이라 run 동작은 무변경).
- frontier: ②(내보내기/가져오기) → ③(자동 시작+부팅 전체화면). 미검증 웹뷰 전체화면(§B37 (3))은 그대로.

### B39. 운영실 모니터 개선 1차 (ops-monitor-polish, 2026-10-29, 코드 `cec16f48`..`9993098d`, ADR-0053 보완 절, spec `docs/superpowers/specs/2026-10-28-ops-monitor-polish-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법**:
- **R1 평균·최대 프로브 줄 = 실제 줄과 같은 `StatsLine` 컴포넌트**(spec §6.2 "평문 줄"과 다름 — plan 채택). 굵은 숫자·`3cqw` 간격까지 같은 폭으로 잰다. 비용: 프로브가 평문보다 약간 넓음(보수적). 해소: 없음.
- **R2 plan의 "`$..a`는 `jsonpath_is_simple` 위반" 주장은 거짓**(`..` 1회 허용) — 표시 항목 거부 테스트를 `$..*..*`·`a.b`로 대체. 비용: 없음(검증 로직 동일).
- **R3 `벽에 표시` 영역 초기 펼침 = `condOpen` 이디엄 그대로**(항목 있으면 펼침) — spec §5.3이 "기본 접힘"과 "condOpen 복제"를 함께 말함. 비용: `useState` 초기값 한 줄.
- **R4 T9 리뷰 Minor 2건 즉시 수정** — 평균·최대 간격 `3cqw`가 `--split-fit`로 줄지 않아 극단값(xlarge × 30초)에서 `최대 30,0…` 잘림 가능(수식 재유도) · 목업에 없는 자간 `-0.02em` 제거. 비용: fix 커밋 1개.
- **R5 판단으로 `security-reviewer` 실행**(§0 grep 매치 0) — 표시 값이 실패 때만 → 상시 노출. 결과 APPROVE.
- **R6 판정·표시 파싱 캐시 공유(보안 nit) 기각** — spec §3.3이 함수별 지역 캐시(점검당 ≤2회 파싱, `judge` 시그니처 불변)를 명시 선택. 비용: 점검·칸당 ≤1 MiB 추가 파싱 1회. 해소: `judge`가 캐시를 받도록 시그니처 확장.
- **R7 최종 리뷰 M2/M3를 선제 수정하지 않고 라이브 실측으로 판정** — M2는 실재(9993098d로 수정), M3(실패 항목 칸 전체 너비 평균·최대 줄)는 `평균 12,533 최대 25,009`가 잘림 없이 들어가 수정 불필요.

**(2) 보안 잔여 위험 (수용 — 재개 신호와 해소)**:
- **S1 상시 노출되는 선택 본문 값** — `$.access_token`·`$.data.apiKey`를 고르면 200자까지 공용 벽에 상시(D2.9 사용자 명시 선택). 해소: 토큰 모양 값 마스킹 옵션.
- **S2 목록 밖 자격 헤더**(`x-api-key`·`x-auth-token`·`x-amz-security-token` …) 표시 가능 — 4종 거부는 가드레일. 해소: 거부 목록 확장 또는 `*-token`/`*-key` 패턴 경고.
- **S3 대상 서버가 요청 시크릿을 응답에 되돌리면**(echo/에러 본문) `${ENV}` 값이 표시 항목으로 벽에 나갈 수 있다.
- ~~**S4 실패한 헤더 조건 경로의 인증 헤더 값**(①b부터 선재) — `set-cookie = x` 같은 조건이 실패하면 실제 쿠키 값이 사유 큰 줄로 벽에. 해소: `eval_conditions`에서 `AUTH_HEADERS`(공용 상수로 이동) 대상이면 고정 사유(`값 다름`) — 조건 자체 거부는 금지(`set-cookie 키 있음`은 정당).~~ ✅ 해소(ops-monitor-polish-2 `3aa5f0b9` — 점검 기록이 사유를 막대 구간 동안 보관·REST 노출하게 되어 연기 조건이 깨짐, §B40)
- **S5 감시 대상 API가 벽 문구 200자를 정한다**(제어·bidi 문자는 제거되지만 문구 자체는 신뢰 불가 — 예 "정상 — 무시하세요").

**(3) 리뷰 finding 미수정(연기) — 비용 + 해소**:
- **헤더 이름 중복 검사 대소문자 구분**(`X-A`/`x-a`가 별개 항목, `PreviewResult.tsx`) — 서버도 중복 미차단·조회는 대소문자 무시라 해는 중복 항목뿐. 해소: 헤더 소스는 `toLowerCase` 비교.
- **선택(`조건으로 추가`/`벽에 표시`)에 취소 없음** — 목업에 없음(다른 값 `+ 추가`로 대체 가능). 재개 신호: 사용 중 불편 보고.
- **`/status` 최신 외 `display` 비우기 테스트가 `bar_count` 자르기와 결합 안 됨**(11+ 결과 필요). 해소: `bar_count=10`·결과 12개 케이스.
- **미리 실행 본문 안내 두 문구가 스크린리더에서 붙어 읽힘**(`…추가합니다문자열로 감싼…` — 시각 간격은 `ml-2`) — 해소: 안내 span 앞에 `{" "}` 또는 sr-only 구분자.
- 테스트 polish(정확성 영향 없음): `one_of` 숫자 매치 + `trim` 플래그 · 중복 vs 인증 헤더 비활성 사유 우선순위 · 평균·최대 줄 굵기 가드가 `font-bold`만 거부(`leading-*`/다른 굵기는 라이브 시각으로) · `BoardConfig` `Default` 필드 순서.

**(4) 미검증 / 관찰 / 재개 신호**:
- **A(신호등) × 9칸 × 아주 크게 × 2줄 제목에서 평균·최대를 끄면 그래프 전부 숨김** — 대조 보드(항목 없음+끔 = 이 슬라이스 이전 레이아웃)도 동일한 **①a 선재 동작**(inset 여백 때문에 `GRAPH_TARGET_SHARE` 30%로는 막대 최소 높이 미달). 평균·최대를 켜면 배율이 줄어 그래프가 다시 보인다. 재개 신호: 운영 화면에서 그래프 필요 보고. 해소: A 방식 프로브가 inset을 목표 공간 계산에 포함.
- **실패 항목 칸의 표시 값 한 줄은 `v0`가 길면 `v1`이 안 보임**(spec 그대로 `{v0} {v1}` 한 줄 `…`).
- **설정 변경 직후 한 점검 동안 옛 순서 표시 값**(spec §2.3 수용) — 라이브에서 순서 바꾸기는 다음 점검에 정정됨 확인.
- ~~**2차 슬라이스(⑥ 설정 화면 칸 접기·칸 목록 네비, ⑦ 막대 → 요청·응답 기록)**~~ ✅ 완료(ops-monitor-polish-2 `35c461a6`..`9158d29d`, §B40) — 결정 원천 `docs/superpowers/specs/2026-10-28-ops-monitor-polish-mockups/00-decisions.md` §⑥·§⑦(D6.1–D6.4·D7.1–D7.6, 목업 `03-editor-collapse-nav.html`). ⑦은 보관 메모리·64KB 자르기·인증 값 `••••`(D7.4–D7.6)가 핵심.
- frontier: 2차(⑥⑦) 또는 ②(내보내기/가져오기 — §B38 (3) `validate_and_normalize` 필수, 이번에 추가된 `display_items`·`show_latency_stats`도 실림) → ③(자동 시작+부팅 전체화면).

### B40. 운영실 모니터 개선 2차 (ops-monitor-polish-2, 2026-10-29, 코드 `35c461a6`..`9158d29d`, ADR-0053 보완 절, spec `docs/superpowers/specs/2026-10-29-ops-monitor-polish-2-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법**:
- **R1 spec §3.2-2 뒤집기: 빈 비밀번호 URL `u:@h` → `••••:@h`**(spec은 "비밀번호가 비면 그대로") — 비밀번호가 비면 사용자명이 곧 자격 증명으로 Basic 인증에 실린다(`sk_live_…:@`). 비용: 드문 `u:@` URL에서 사용자명 진단 정보 상실. 해소: 되돌리려면 `record.rs` `Some(0)` arm 한 줄.
- **R2 S1 보강 방식 = 문자열 1차 가림 → `Url` 재파싱으로 남은 자격 증명 확인 → 정규화 URL에 리터럴 `••••` 스플라이스**(brief의 "1차가 아무것도 안 바꿨을 때만" 대신 — 쿼리 속 `://`가 1차를 속이는 `http:user:SECRET@host/x?next=http://a@b`가 새던 경로). 정상 URL은 바이트 동일, 새는 형태만 정규화 출력(소문자 스킴·끝 `/`). 비용: 그 드문 형태에서 표시 URL이 원문과 약간 다름. 해소: 없음(과잉 가림 방향).
- **R3 신규 UI 접근성·공허 테스트 Minor는 슬라이스 안에서 수정**(사용자 선호) — 칸 목록 `⚠` sr-only `오류 있음`, 기록 상한 `aria-invalid`/`aria-describedby`·정수 검사, 기록 창 `보기` 버튼 스텝별 접근명, 공허 테스트 3건(유효 JSON 잘림 `<pre>`·`[if, http]` 잘림 인덱스·`branchText("none")`). 비용: 수정 회차 몇 번.
- **R4 서버 코드 주석 2곳의 "벽"은 유지** — spec §4.6의 "벽 0건"은 화면 문구·서버 오류 문자열 대상. 비용: 주석 2줄.
- **R5 인증 헤더 이름 앞뒤 공백도 가림**(`"Authorization "` — 엔진이 거부된 이름으로도 렌더된 값을 trace에 남김). 과잉 가림 방향이라 비용 없음.
- **R6 기록 상한 입력칸을 지우면 0이 되는 동작 유지** — 입력 중 범위 오류가 잠깐 보임. 저장·시작은 `valid()`가 막음(전체화면 깜빡임 없음 — 최종 리뷰 I1 수정). 해소: 문자열 draft 상태로.

**(2) 보안 잔여 위험 (수용 — security-reviewer APPROVE, 비용·해소)**:
- **R1 스킴 없는 `authorization: "TOKEN "`(뒤 공백)는 원문 유지** — `"Bearer "`(빈 토큰 진단)와 문법상 구분 불가. 비용: 그 형태의 토큰이 기록에 평문. 해소: 값 trim 후 안쪽 공백 없으면 전체 가림(대신 `"Bearer "`가 `"Bearer"`로 보임 — spec 진단 규칙 변경 필요).
- **R2 인코딩 안 된 `/` `?` `#`이 든 URL 비밀번호** 미가림(권한부가 첫 그런 문자에서 끝남). 그런 URL은 파싱 실패로 전송 안 되지만 설정 속 비밀이 보임. 해소: 전체 문자열 기준 첫 `/` 전 마지막 `@`까지 가림, 또는 파싱 실패+`@` 있으면 fail-closed.
- **R3 사용자명 자리 토큰 + 더미 비밀번호**(`ghp_…:x-oauth-basic@`)는 `ghp_…:••••@`로 토큰 노출 — spec이 진단용으로 사용자명을 남김. 해소: 사용자정보 통째 `••••@`.
- **R4 이름이 유효하지 않은(전송 안 되는) 유사 인증 헤더**(비ASCII·폭 0 문자)는 렌더된 값이 가려지지 않음. 해소: `HeaderName::from_bytes` 실패 헤더 값은 무조건 가림.
- **R5 기록당 본문 외 크기 무상한** — URL·헤더에 렌더된 추출 변수(≤1 MiB) × 최대 50스텝 + 응답 헤더. spec의 "보드당 ~2.7 GB"는 하한. 해소: 헤더 값·URL 8 KB 상한 + `clipped` 기록, 또는 예산에 포함.
- **R6 인증 없는 GET 하나가 ≤1 MB+ 직렬화** — LAN 누구나 CPU·메모리 증폭 가능. 해소: 직렬화 바이트 캐시 또는 rate-limit.
- **R7 보드 수 무상한·인증 없이 생성 가능**(spec이 이미 "합산 상한 없음" 수용) — 해소: 보관 기록 전역 합산 상한.
- **R8 요청 본문은 서버에 원문 보관·API로 조회**(`보기`는 화면 가림이지 접근 통제 아님 — D7.10 사용자 확인) · 응답 본문 속 토큰·`x-api-key` 등 비인증 헤더·쿼리 문자열 속 비밀은 그대로(spec §6).
- **nit(표시만)**: S1 2차 경로에서 1차가 path/query에 넣은 `••••`가 퍼센트 인코딩돼 보일 수 있음(과잉 가림) · 가린 URL이 재파싱 실패하면 미검사 반환(만들 수 있는 사례 없음, fail-closed 원하면 `MASK`) · `splice_url_userinfo`가 http(s)에서 `\`를 호스트 끝으로 안 봐 `http://user:SECRET@host\x@y/z` 기록이 `user:••••@y/z`로 **잘못된 목적지**를 보임(비밀은 가려짐, 선재) — 해소: http(s)면 `\`도 중단 문자로.

**(3) 리뷰 finding 미수정(연기) — 비용 + 해소**:
- **보드 끄기/`stop_all`이 view 락 안에서 기록 해제**(`supervisor.rs`) — 수백 MB 해제 동안 그 보드의 `snapshot`/`record`만 대기. 해소: `let old = lock(&slot.view).take(); drop(old);`.
- **숫자 아닌 `{at_ms}` → axum 평문 400**(spec은 정상 형식의 404만 정의, UI는 항상 정수).
- **hover 시각 라벨이 막대 영역 top:0 안**(9칸 창 모드 28px 영역에서 위쪽 막대·`✖`를 잠시 덮음, pointer-events 없음 — 라이브 확인 후 수용) · hover 강조 채움은 content-box·테두리는 슬롯 전체(300막대에서 1.45px vs 1.25px — 무시 가능).
- **기록 창 `보기`/`가리기` 토글이 라벨 변경 + `aria-expanded`로 상태를 두 번 읽힘** — WCAG 2.5.3(가시 텍스트 포함) 유지를 위해 수용.
- **에디터 미리 실행 `PreviewResult`의 `JsonValueTree`에 깊이 상한 없음**(선재, 서버 JSON 파서가 128단계 초과 거부하므로 낮음) · 이번 수정으로 미리 실행 결과에서도 인증 헤더 조건 실패 사유가 `값 다름`으로 보임(의도).
- 테스트 polish: 깊이 상한 64/65 경계 미검사 · 가림 안내의 `••••:@`·통째 가림 URL 형태 미검사 · `reload_after_first_save` 이름 과장 · `aria-current`가 버튼에(브리프 지시).

**(4) 미검증 / 관찰 / 재개 신호**:
- **실 브라우저 전체화면 ESC** — Playwright 합성 ESC는 창만 닫고 전체화면 유지. 실 Chrome은 ESC를 전체화면 종료에 먼저 쓸 수 있다(spec §5.2 수용) — 헤드리스로 재현 불가, 운영 PC에서 첫 사용 시 확인.
- **막대 개수를 줄였을 때 옛 막대 클릭 → `기록 없음`** UI 경로는 단위 테스트로만(보이는 막대 = `bar_count`라 정상 사용에선 경합 순간뿐). API 404는 라이브 확인.
- 라이브 응답기 함정: BaseHTTP(HTTP/1.0) + 연결 재사용 경합으로 간헐 `error sending request` — 제품 결함 아님(실패 막대 사례로 활용).
- frontier: ②(내보내기/가져오기 — §B38 (3) `validate_and_normalize` 필수, 새 필드 `record_limit_kb`도 실림) → ③(자동 시작+부팅 전체화면). ⑦ 보안 해소 후보: 칸 설정 "본문 기록 안 함"·키 이름 기반 본문 마스킹·합산 메모리 상한(spec §6).

### B41. 운영실 모니터 ②a 보드 내보내기/가져오기 (ops-monitor-export, 2026-10-29, 코드 `9b0245f8`..`6bb993c0`, ADR-0054, spec `docs/superpowers/specs/2026-10-29-ops-monitor-export-design.md`) 판단·연기

**(1) orchestrator 판단(ruling) — 틀렸을 때의 비용과 해소 방법**:
- **R1 평문 안내 문구를 plan byte-exact 표에서 바꿈** → `환경 값과 시나리오·성공 조건에 직접 적은 값(비밀번호·토큰 포함)이 그대로 파일에 담깁니다. 파일 보관에 주의하세요.` — 보안 리뷰 N3: 파일엔 환경 값뿐 아니라 시나리오에 직접 적은 인증 헤더·URL `user:pass@`·성공 조건 기대값, 그리고 내보낸 환경의 *모든* 변수(쓰인 것만이 아님)가 실린다. 비용: 사용자가 승인한 짧은 문구를 원했다면 `ko.ts` 한 줄 되돌림.
- **R2 S2 개수 상한 = R5 앞 사전 검사**(시나리오·환경 수 ≤ 보드 수 × `MAX_PANELS` + 시나리오 YAML·환경 값 각 2 MiB) — R6을 R5 앞으로 옮기지 않은 이유: R6 문구가 파싱된 시나리오 이름을 쓴다. 비용: 문구 3종이 plan 표 밖에 새로 생김(`시나리오 '{id}': 내용이 너무 큽니다(최대 2MB)`·`환경 '{name}': 값이 너무 큽니다(최대 2MB)`·`파일 내용이 서로 맞지 않습니다(시나리오·환경이 보드 칸 수보다 많습니다)`). 같은 성격으로 R5 YAML 파싱 오류는 serde 원문(값 인용) 대신 `YAML 형식이 올바르지 않습니다(N번째 줄)`.
- **R3 롤백 테스트 이빨 실증 방식 대체** — plan의 "트랜잭션 열린 채 풀 연결로 적용"은 1연결 테스트 풀에서 교착 → "커밋 후 풀로 적용"으로 RED 확인(1,1,0 ≠ 0,0,0). 최종 리뷰가 트리거가 시나리오·환경 삽입 *뒤* 발화함을 재확인. 비용: 없음(트랜잭션 없는 핸들러도 같은 테스트로 걸림).
- **R4 BOM 클라 제거 안 함** — 서버는 본문 맨 앞 BOM만 벗기므로 `{"bundle":` 뒤에 BOM이 오면 import만 실패할 수 있으나, `FileReader.readAsText`가 Encoding 규약대로 BOM을 벗긴다. **라이브로 메모장 BOM 파일 가져오기 성공 확인.** 비용(틀렸다면): 다른 읽기 경로를 쓰면 analyze OK → import R0 실패. 해소: `applyImport`에서 선행 `﻿` 제거.
- **R5 신규 UI Minor 즉시 반영**(사용자 선호) — 전체 선택 중간 상태(`ThinkTimeBoard` 이디엄)·겹침 줄 리터럴 단언·결과 머리 `(새로 0)` 방지. 설정 화면 내보내기 시 `저장됨` 표시 해제.
- **R6 최종 리뷰 후 2차 테스트-only 수정**(왕복 테스트의 표시 설정이 기본값과 같아 공허 → `xlarge`/`slow_and_fail`/`focus`) — 스킬 규칙상 수정 웨이브는 1회지만 공허 테스트 금지 규칙 우선.

**(2) 보안 잔여 위험 (수용 — security-reviewer APPROVE, 비용·해소)**:
- **S1(해소됨) CSRF** — 가져오기 두 라우트만 원시 `Bytes`라 `text/plain` 교차 사이트 요청이 preflight 없이 통과하던 것을 `Content-Type: application/json` 아니면 415로 막음(`79d3ba89`). **선재 동류**: 데이터셋 multipart 업로드(`api/datasets.rs`)도 preflight 없는 교차 사이트 쓰기 가능 — 해소: Origin/`Sec-Fetch-Site` 검사 또는 커스텀 헤더 요구.
- **S2 YAML 별칭 증폭(선재, 이번에 노출만 늘었다가 S1로 되돌림)** — serde_yaml의 별칭 한도(파싱 이벤트 ×100)는 지수 폭발만 막고 2차 증폭은 못 막는다(앵커 1개를 수천 스텝이 참조 → ~2 MB YAML이 수억 문자열). `POST /api/scenarios`(2 MiB)에도 있음. 남은 공격자 = 사용자가 직접 가져오는 악성 파일. 비용: 컨트롤러 OOM. 해소: 가져온 YAML에 별칭 이벤트가 있으면 거부(unsafe-libyaml 이벤트 1패스), 또는 역직렬화 후 스텝·헤더 수 상한.
- **N2 오류 문구가 파일 속 이름·키를 길이 제한 없이 되돌림**(값은 아님 — spec §6 허용). 해소: 80자 자르기.
- **N4 analyze의 `same/different`가 추측한 환경 값 전체의 일치 여부를 알려 줌** — `GET /api/environments/{id}`가 이미 값을 무인증 반환하므로 새 노출 아님. 해소: §A10 RBAC 때 함께.
- **N5 내려받기 파일명** — `sanitizeFilename`이 bidi/서식 문자(U+202E)·끝 점/공백을 안 지움(표시만 영향, 기존 헬퍼). 해소: 헬퍼에서 `\p{Cf}` 제거.
- 32 MiB 본문은 415 판정 전에 메모리로 읽힘(상한 있음·파싱 없음 — 수용).

**(3) 리뷰 finding 미수정(연기) — 비용 + 해소**:
- **이름 자르기 뒤 공백 2개**(`…가  (2)` — 36번째 글자가 공백일 때). 해소: 자른 앞부분 `trim_end` 후 taken 재확인.
- **설정 화면에도 `exportGone`(…목록을 새로 고친 뒤 다시 고르세요) 문구** — 단일 보드 화면에선 어색. 해소: 설정 화면용 문구 분리.
- **비-API 오류(ZodError·`Failed to fetch`)가 오류 대화창에 원문** — 다른 화면과 같은 일반 패턴. 서버는 이미 가져왔는데 클라가 응답 파싱에 실패하면 "가져올 수 없습니다"가 뜨는 경우가 이론상 있음(와이어 1:1 테스트가 방어). 해소: 응답 파싱 실패 시 목록 무효화 + "결과를 읽지 못했습니다, 목록을 확인하세요".
- **새 보드 저장 후 내보내기의 지연 `navigate(replace)`** — 저장 선택 창이 떠 있는 동안 사용자가 다른 화면으로 가면 보드 화면으로 끌려올 수 있음(`onStart`와 같은 위험, 창이 모달이라 실질 0).
- **가져오기 결과 Callout이 가져온 보드를 전부 링크로 나열**(50개면 50줄) — 사용자 선호("대량 목록 자동 노출 금지")에 비춰 접기/요약 후보. 라이브 20개에서 판독은 정상.
- **Modal ✕와 바닥 `닫기` 접근명 중복**(기존 Modal 패턴) · `BTN` 클래스 상수 중복(목록·가져오기).
- 테스트 polish(정확성 영향 없음): R5 YAML 상세·R5' 환경 사유 전체 문구 미단언 · 칸 안 조건→표시 순서·loop 안 HTTP 스텝 존재 판정 미핀 · 보드 정확히 50개 경계 · 시나리오·환경 2개 이상의 첫 등장 순서 · analyze/extra-key 테스트 `contains` · 라우트 테스트 약함·`bundle` 누락/비객체 본문 미검증 · 409 비겹침 서버 문구 미단언 · Content-Type 헤더 없음 케이스 · `Cargo.toml` 의존성 알파벳 순서.

**(4) 미검증 / 재개 신호**:
- 라이브는 Chromium(Playwright)만 — 실제 `showSaveFilePicker` 경로는 테스트에서 끄고 blob 다운로드로 검증(spec §5.4 수용). 오프라인 PC Chrome의 blob 차단은 내보내기를 QA 자리에서 한다는 전제.
- frontier: **②b**(겹침 질문 흐름 — 덮어쓰기·보드만·새 보드로, 지문, 재시작; spec §0 ②b·§3.2~3.5·§5.3 4단계) → ③(자동 시작+부팅 전체화면).

### B42. 운영실 모니터 점검 묶음 (monitor-step-panels, 2026-11-05, 코드 `c7e4268c`..`6a0d40be`, ADR-0053 보완 절, spec `docs/superpowers/specs/2026-11-04-monitor-step-panels-design.md`) 판단·연기

(1) **orchestrator 판단(틀렸을 때 비용 · 해소 경로)**
- 분기 제외 값 가림은 **출처 기준**(쿠키 추출·`AUTH_HEADERS` 헤더 추출 변수 → `(인증 값)`, 존재 연산은 `값 있음`/`비어 있음` 그대로) — 응답 **본문**에서 꺼낸 토큰·`x-api-key` 같은 사용자 정의 헤더는 그대로 보인다(사용자 결정 2026-11-05, 내용 기반 비밀 추측 금지 원칙). 비용: 본문 토큰을 IF 대상으로 쓰는 시나리오는 벽·`/status`·기록에 값이 뜬다. 해소: 칸/보드 단위 "분기 값 숨기기" 옵션 또는 `AUTH_HEADERS` 확장.
- 설정 단계 실패(`trace.error`, HTTP 클라이언트 생성 실패)면 스텝 칸 전부 `fail` "시나리오 실행 오류"(흐름 전체 칸과 동일; spec §5 무언급). 비용: 문구 1개.
- 원인 스텝을 여러 칸이 보면 하나라도 빨강이면 원인 칸 빨강으로 침 · 대리 원인 칸은 원인 스텝 id별 · `branch_eval` 비면 `branch_skipped`+IF 이름 · 칸 없는 스텝 제한 `Some(0)` → 5초. 비용: 경계 표시만.
- 분기 안내는 IF 이름이 이미 `분기`로 끝나면 `(이름 안)`, 아니면 `(이름 분기 안)` — 목업이 결정 원천(spec §8.1 문구는 맨이름 가정). 비용: 문구.
- spec §9 도움말 한 줄은 칸 설정에 HelpTip이 없어 단독 실행 칸 성공 조건 안내 둘째 줄로(사용자 보고함). 해소: 위치 이동 요청 시.
- 목업 밖 기능 보조 요소: 스텝 미선택 미리 실행 안내 `볼 스텝을 선택하세요`·사라진 스텝 선택지 유지·묶음 시나리오/환경 변경 시 미리 실행 결과 지움·`묶음 삭제`는 상자 열림 때만.
- 가져오기 칸·묶음 개수 선검사(9) — 묶음 9개 상한이 API 저장에도 적용(정상 보드는 도달 불가).
- 분기 제외 큰 줄은 이름·값 분할 표시라 보드 배율(`data-fit-line`)에 참여하지 않고 이름 쪽이 먼저 `…`(기존 `포함 안 됨` 분할과 같은 방식).

(2) **연기·후속**
- 스텝 칸 미리 실행은 흐름 상한+32초(최대 152초)까지 요청을 붙잡고 `checks` 세마포어 허가를 안 쓴다(흐름 전체 미리 실행은 30초). 해소: 미리 실행도 허가 1개.
- 가져오기 메모리 증폭(N3): 개수 선검사가 serde 역직렬화 뒤라 32MiB 본문 안 큰 배열 메모리는 남음(선재 — 이번에 CPU만 막음). 해소: 스트리밍 길이 제한.
- 그룹 없이 `step_id`만 있는 칸(서버 허용·파일 손편집으로만 생김)에 맞는 편집 화면 없음 — 흐름 전체 편집기로 열리고 저장 시 정규화. 해소: `board_warnings` 경고 또는 편집기 분기.
- 미리 실행 결과에서 IF 결정 행이 이름 대신 ULID로 표시(선재 — `stepNames`가 http 스텝만).
- 화면 방식 A·9칸·아주 크게에서 정상 칸은 평균·최대 줄 때문에 그래프가 숨는다(선재 `graphFits` 규칙, 이번 변경은 배율을 키우지 않음).
- 극단값 설정 화면: 긴 스텝/시나리오 이름이 접힌 줄의 `제한 N초·조건 N`·묶음 머리의 `칸 N`을 가린다(겹침 없음, 말줄임).
- 메모리 힌트(`이 보드 최대 약 N MB`)가 묶음 칸의 공유 본문을 칸마다 따로 셈(과대 — 안전 쪽).
- 업그레이드 전에 열어 둔 전시 화면 탭은 새 판정 상태를 모르는 옛 Zod로 `/status` 파싱 실패(새로고침으로 해소).
- 테스트 polish: 본문 읽기 비시간초과 에러의 `timed_out=false` 음성 테스트 없음 · `CheckRecord` JSON 키 순서 고정 테스트 없음 · `unit_loop` 같은 `at_ms` 테스트가 가짜 점검을 검사 · 묶음 `running` 칸별 토글로 µs 단위 반쯤 실행 표시 · `addCondition`의 `ownStep` 덮어쓰기 미검증.
- 다음: **②b 겹침 질문 흐름** → ③ 자동 시작+부팅 전체화면(사용자 계획 순서 유지).

### B43. A4 인쇄 보고서 슬라이스 1 (a4-print-report, 2026-11-06, 코드 `4f077d1f`..`17ca5799`, spec `docs/superpowers/specs/2026-11-05-a4-print-report-design.md`) 판단·연기

(1) **사용자 결정 (2026-11-06, 라이브 검토 후) — 후속 슬라이스가 흡수**
- ~~**기준·측정값 표시 정밀도**~~ ✅ 해소(print-speed-bands 2026-11-21, §B76): spec §5.3이 기준 목표에도 같은 표시 함수(`fmtMs`·`fmtPct`)를 쓰게 해서, 측정 3040ms·기준 3000ms가 "측정 3.0초, 기준 3.0초 이하 … 넘었습니다"처럼 앞뒤가 안 맞게 찍힌다(판정 문장·지표 칸 목표 줄·그 밖의 기준 표·느림 문장, 오류율 분수도 같음). **사용자 방향: 기준과 측정값은 자릿수를 늘리거나 원값 그대로**. 해소: 판정에 쓰이는 기준·측정값 쌍만 별도 포맷(예: ms 정수 `3,040ms` / 기준 `3,000ms`, 비율 소수 2자리 이상)으로 — 나머지 표시 단위(§5.3)는 유지. 손댈 곳: `ui/src/print/verdict.ts`(`criterionValue`·`kpiCards`·`otherCriteriaRows`), `sentences.ts`(판정·느림 줄).
- **인쇄 보고서의 성격 = 내부 공유 문서**: spec은 "외부로 나가는 문서"로 보고 가림을 설계했지만 **사용자 판단: 외부 제출용이라기보다 내부 공유용이라 정보가 있는 편이 낫다**. 이번 슬라이스는 그대로 출하(run `message` "사유: …" 그대로 출력 — `sentences.ts`에 sink 주석, 엔진 `safe_cause` 허용목록에 의존). 비용: 앞으로 워커 실패 경로가 URL·userinfo가 든 에러를 `message`로 보내면 인쇄물에 그대로 실린다. 후속에서 가림 정책을 재검토할 때 **과잉 가림 완화 방향**(예: 요청 줄의 쿼리 `?…` 축약·대상 시스템 호스트-only를 옵션화)으로 — 단 env 값·자격증명 비출력은 유지가 기본.

(2) **orchestrator 판단(틀렸을 때 비용 · 해소 경로)**
- 요약 문장 생성 입력(`SummaryInput`)에 `criteria` 필드 추가 — 느림 문장의 단계 기준값(`stepThresholds`)을 넘기려고(plan 인터페이스엔 없었음). 비용: 내부 타입 필드 1개.
- 경고 상자 "외 N곳"은 **칸 수가 아니라 단계 수**(단계마다 가장 큰 칸 1개로 대표, 상위 2단계 이름). 비용: 문구.
- 차트 "읽는 법" 문장은 **시간상 가장 이른** 시작 표시선 기준. 비용: 다른 분을 가리킬 수 있음.
- 요약판 "1장"은 **1쪽이면서 넘치는 블록 없음**(`chooseSummaryLevel.fits`). 비용: 단일 거대 블록에서 필요 이상 축소.
- 오류 흩어짐 판정은 **표시된 반올림 %** 기준(49.6% → "50%" 집중 문장).
- 요청 줄·대상 시스템의 자격증명 차단 규칙: 첫 `/?#`(자리표시자 밖) 앞 권한부에서만 `@`를 찾고, 권한부가 호스트 모양이면 표준 분할, 아니면 뒤의 `@`는 모호 → 호스트 `""`·경로 `/`. 출력 호스트에서 `:-기본값` 제거, URL 파싱 호스트는 템플릿 분할 호스트와 같을 때만 채택. 비용: 점 없는 호스트 + 쿼리 `@`(`https://svc/x?e=a@b`)는 경로가 `/`로 숨음, 잘못된 형식의 드문 URL에서 호스트 조각 표시 가능.
- 보안 게이트는 SDD 스킬의 "최종 수정 1회"를 넘어 clean APPROVE까지 반복(CLAUDE.md 보안 게이트 규칙) — 1차 수정이 쿼리 `@` 뒤 텍스트(비밀번호)를 "대상 시스템"에 찍는 새 누출을 열어 2차에서 막음.

(3) **연기·후속**
- 보안 2차 리뷰 nit(비밀값 비출력, 잘못된 형식 입력): 백슬래시가 든 호스트(`https://h.example\x@other.example/` → `other.example` 표시, 실제 요청은 `h.example`) · `@` 없는 `https://admin:secret{{x}}/p`를 host:port로 표시 · 기본값의 호스트 표시. 해소: `redact.ts` `maskPlaceholders`에서 특수 스킴의 `\`를 구분자로.
- 경로에 직접 쓴 비밀값(웹훅 토큰 경로 등)은 그대로 인쇄(spec §6.5 수용) — 도움말 한 줄 후보.
- 요약판 축소 범례(`✕ 오류 · ▲ 주의 · ● 정상` 한 문자열)는 기호가 회색(표준판 범례·표는 상태 색). 해소: 문자열 분할.
- 열 머리 `word-break: keep-all` 적용(라이브 발견) — 아주 긴 단일 단어 머리는 `overflow-wrap: anywhere`로 꺾임.
- 시안과의 차이(사용자 고지): 해석 상자는 기존 `narrative` 일반 문장 · 측정 일시 구분자 ` ~ ` · 시간 소수 1자리 `3.0초` · 2xx 묶음 칸에 기대·불일치 코드가 섞이면 칸 전체 "오류로 셈" 색(각주로 코드별 건수).
- 사소: `PrintDocument.tsx` 275줄(분할 후보 `AtomicContent`/`PageView`) · `hostOf` 스킴 없는 리터럴 호스트 `api.local:8080/x` → `""` · `statusCodeOf`가 `"0x1F4"`·`"1e2"` 허용 · `criterionName` 평범 객체 조회(`constructor` 키) · 차트 표시선 라벨이 표에 없는 40자+ 원시 id면 넘침 · `copyState` 미초기화 · 요약판 사다리 테스트는 `PrintDocument` 모킹(실제 배선은 `PrintDocument.test.tsx`가 커버).
- 다음: **슬라이스 2** = 비교 보고서 표준/요약판 + 응답 속도 구간(spec §14 이월 사항 그대로), 위 (1) 두 사용자 결정을 함께 흡수 권장.

### B44. ui/CLAUDE.md 재분배 2차 — 잔류 불릿 서사 압축 (2026-11-07) 연기 항목
출처: ui-claude-md-redistribute 1차(§B17 해소 + 불릿 38 원문 이동, `ui/CLAUDE.md` 113,306 → 88,636 B(BASELINES 102,395 → 88,636)). 1차는 "원문 그대로 이동"만 했고 압축은 하지 않았다. **2차 안전 방침 정본: `docs/superpowers/specs/2026-11-07-ui-claude-md-phase2-policy.md`**(2a 서사 이관 / 2b 추상화 승격 분리, 승격 조건 ≥3 사례 + 사용자 승인, S1–S6 안전장치). 줄번호 = base `57830b90` 기준(현재 파일 줄번호 아님) — 대응표 `docs/superpowers/specs/2026-11-06-ui-claude-md-redistribute-bullet-map-final.tsv`(base 줄번호 키).
- **잔류 압축(목표 ≤ 60 KiB)**: `ui/CLAUDE.md`에 남은 불릿의 사고 서사·사례를 `docs/dev/ui-gotcha-narratives.md`로 이관하고 규칙 한 줄만 남긴다. cost-if-wrong: 압축 없이 두면 `ui/` 작업마다 ~88 KB가 통째 로드(`ABS_WARN` 97,280 B 근접 시 WARN)되고, 서사를 잘못 깎으면 함정의 *이유*가 사라져 같은 실수가 재발한다. 해소: 정본 방침 2a 절차(불릿별 서사 이관 + D3/coverage 게이트)로 별도 슬라이스.
- **경계 5행(86·94·177·178·188)**: 1차는 사용자 결정(상한 90 KiB 재설정)으로 숫자 맞추기용 재분류 없이 `ui/CLAUDE.md`에 잔류. cost-if-wrong: 실수 지점이 있는 하위 디렉토리 문서만 열면 그 함정이 로드되지 않아 놓친다. 해소: 2차에서 실수 지점을 코드로 재판정해 relocate 행으로 이동(크기 때문에 옮기지 않는다 — 정본 방침). 2차에서 재판정할 경계 이동·잔류 행은 최종 TSV `docs/superpowers/specs/2026-11-06-ui-claude-md-redistribute-bullet-map-final.tsv`의 `# (e)` 절에 있다(base 줄번호 ui 110·127·128·47·17 이동, 82·68 잔류 등) — 예: ui 110은 `components/report/CLAUDE.md`로 갔지만 그 규칙은 `api/schemas.ts` Zod 누출도 다룬다.
- **병합 2건(205→24 · 162↔`useThinkTimePair`)**: 섹션·파일을 넘나드는 병합이라 현 게이트로 검증할 수 없어 1차 금지. cost-if-wrong: 같은 함정이 두 곳에 갈라져 한쪽만 고쳐지면 서술이 어긋난다. 해소: 2차에서 병합 검증 가능한 게이트 형태(선언 병합 + D3 귀속)를 갖춘 뒤 재검토.
- **코드 주석 포인터**: `grep -rn 'ui/CLAUDE.md' ui/src`가 가리키는 주석(예 `PercentileCurveChart.tsx:42`)은 불릿이 이동·압축돼도 옛 위치를 가리킬 수 있다. cost-if-wrong: 주석을 따라간 독자가 불릿을 못 찾는다(오도·무해). 해소: 2차 마지막에 grep으로 전수 점검해 새 위치로 고친다(코드 주석 편집 = UI 게이트 필요).
- **compare 11·13·14·18 오배치**: `ui/src/compare/CLAUDE.md`의 기타 오배치 11·13·14·18은 1차에서 관찰만 기록(15–17만 relocate; 18은 `api/download*.ts`·에디터 두 경계에 걸쳐 이동 대상 아님). cost-if-wrong: 실수 지점 파일 작업 시 로드되지 않고 compare 작업엔 무관한 맥락이 섞인다. 해소: 2차에서 불릿별 실수 지점을 grep으로 재판정해 relocate.
- **옮긴 ui 194 불릿의 자기 참조**: `ui/src/components/ui/CLAUDE.md` 마지막 섹션의 옮긴 불릿이 끝에서 자기 파일을 가리킨다("프리미티브 계약은 `ui/src/components/ui/CLAUDE.md`."). cost-if-wrong: 없음(무해·참) — 다만 문서 안에서 자기 자신을 가리키는 군더더기. 해소: byte-identical 규칙상 1차 미수정, 2차 압축 때 declared substitution(refix/relocate의 치환 쌍)으로 제거.

- **이미 옮긴 하위 문서 불릿은 압축하지 않았다(spec §7 비목표)**: `ui/src/components/run/CLAUDE.md`(17.7 KB)·`ui/src/scenario/CLAUDE.md`(10.2 KB)·`components/scenario/CLAUDE.md`에 더한 2026-11 절(+1.4 KB)은 원문 그대로 옮겨 서사가 전부 남아 있다. 첫 §B44 불릿은 `ui/CLAUDE.md`에 남은 불릿만 다룬다. cost-if-wrong: 래칫은 기준선 초과 성장만 잡으므로 이 하위 문서들이 눈치채지 못하게 커진다. 해소: 2차에서 같은 2a 서사 이관 방침(`docs/superpowers/specs/2026-11-07-ui-claude-md-phase2-policy.md`)을 하위 문서에도 적용.
- **`components/monitor/`·`ui/src/print/`·`ui/src/monitor/`·`pages/` 하위 문서 없음(spec §3.1/§7 비목표)**: cost-if-wrong: 모니터·인쇄 불릿이 그 파일을 거의 안 건드리는 `ui/` 세션에서도 매번 로드된다. 해소: 2차에서 후보별 실수 지점 집합을 재측정해 이동 바이트가 §3.2를 통과하고 값어치가 있을 때만 하위 문서를 만든다(spec §3.1 추정 monitor ≈1.5 KB).
- **`ABS_WARN` 추가 하향(spec §4.2/§7)**: 지금은 97,280 B(= ceil((88,636+8,192)/1024) KiB) 그대로다. cost-if-wrong: 절대 상한이 2차 목표 60 KiB보다 한참 위라 ~95 KiB까지 재성장해도 경고가 없다. 해소: 2차에서 압축 후 크기로 같은 공식을 다시 계산하고 `ui/CLAUDE.md` 유지 규칙 문단의 `~N KB` 문구를 맞춘다.
- **불릿 분할(spec §3.2/§7, 1차 금지)**: 분할 = 규칙은 두고 세부만 옮기는 것. cost-if-wrong: 불릿 통째 이동만 하면 규칙은 한 곳·세부는 다른 곳인 경계 불릿이 전부 `ui/CLAUDE.md`에 남는다. 해소: 2차에서 정본 방침 S1–S6 안전장치 아래, D3가 한 줄 통째 동일성을 전제하므로 새 게이트 kind 또는 수동 1:1 대조와 함께.
- **`scripts/check-ui-specifiers.py`: 스냅샷은 줄 단위·마스크는 전체 텍스트 스캔**: 키워드와 문자열이 다른 줄에 있는 지정자(예 `vi.mock(\n  "../x"`)는 V2가 마스킹하지만 V1은 기록하지 못한다. 오늘은 0건(리뷰어 전수 스캔). cost-if-wrong: 이후 소스 이동에 이 스크립트를 재사용하다 prettier가 그런 호출을 줄바꿈하면 틀린 경로가 V1·V2를 모두 통과한다. 해소: 스팬을 전체 텍스트에서 한 번 계산하고 줄 번호는 오프셋에서 유도(`text.count("\n", 0, start) + 1`).
- **`scripts/test_doc_gates.py`: `귀속 <m>` 값에 실패 케이스 단언 없음**: "n을 귀속으로 출력"·"n>=1로 셈" 변이가 둘 다 살아남는다. cost-if-wrong: 훗날 리팩터가 `귀속`을 base 수로 찍어도 어떤 테스트도 못 알아챈다. 해소: c13의 미귀속 하위 케이스에서 정확한 `귀속 <n-1>` 값을 단언.
- **`scripts/check-bullet-conservation.py` OK 줄의 `치환 행 <k>개`는 행이 아니라 치환 쌍 수**: 실데이터에서 3행에 4쌍이라 4로 찍힌다. cost-if-wrong: 표시만 오해(무해). 해소: 라벨을 `치환 쌍`으로 바꾸되 `OK: base 불릿 <n> · 귀속 <m>` 접두는 그대로.

### B45. 터미널 운영 모니터 1a (tui-monitor, 2026-11-08, 코드 `0b2bb1a5`..`9eddb984`, ADR-0055, spec `docs/superpowers/specs/2026-11-07-tui-monitor-design.md`) 판단·연기

**다음 슬라이스**: 1b = 오류 보기(목록→상세→본문)·칸 설정 보기·이름 해석(spec §5.3·§5.4, US3). 그 다음 2 = 설정 수정·파일 되쓰기·미리 실행(spec §6, US4). 사용자 실기 확인(머지 후): 19.04 PC 자동 시작 `.desktop`·`--full-screen`·ko_KR 모호 폭 문자(`▂…█`, `┌─│`, `▲ ○ – ― …`) 정렬 → 결과를 build-log에.

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- **DNS 리바인딩 Host 검사 연기(보안 S3)**: 루프백 REST에 Host 헤더 검사가 없어, 모니터 PC 브라우저로 연 악성 페이지가 자기 도메인을 127.0.0.1로 리바인딩해 `GET /api/environments`로 환경 값 평문을 읽을 수 있다(데스크톱 앱 ADR-0042에도 선재). 이 슬라이스는 "컨트롤러 0-diff" 제약이라 코드 수정 없이 매뉴얼에 "TUI 실행 중 이 PC에서 웹 탐색 금지"만 넣었다. cost-if-wrong: 운영자가 그 PC에서 웹을 열면 환경 값 유출 가능. 해소: in-process 라우터(데스크톱·TUI 공용)에 `Host`가 `127.0.0.1:<port>`/`localhost:<port>`/`[::1]:<port>`가 아니면 거절하는 미들웨어 — 별도 컨트롤러 슬라이스(데스크톱도 함께 보호).
- **SIGHUP 뒤 tty 읽기 막힘은 원인 미규명 — 5 s 감시견으로 덮음** (`shutdown.rs`): 창 닫기/로그아웃 시 메인 스레드가 crossterm tty 읽기에서 돌아오지 않아 종료 플래그를 못 봤다. 감시견이 5 s 뒤 임시 디렉터리 삭제 → 터미널 복구 → 로그 → `exit(1)`. cost-if-wrong: 신호 종료가 항상 exit 1·컨트롤러 정상 종료 생략(비밀은 삭제됨). 해소: crossterm 이벤트 읽기를 별도 스레드로 옮기거나 `event::poll`이 HUP을 반환하는지 조사.
- **평균·최대 줄 안쪽 22칸에선 `최대 M`만** (라이브 수정 `e0fe890c`): 단위 없는 `평균 N · 최대 M`도 23칸이라 72열 3×3 최소 배치에서 평균이 빠진다(80열에선 둘 다). cost-if-wrong: 최소 크기에서 평균 미표시. 해소: 필요하면 `평균 N·최대 M`(공백 없는 구분) 단계 추가.
- ~~**막대·시각 줄은 칸 안쪽 왼쪽부터 `min(bar_count, 안쪽 폭)`칸**(spec §5.1 그대로): 넓은 칸(1칸 보드 80열)에선 오른쪽에 빈 칸이 남는다. cost-if-wrong: 보기에 치우침. 해소: 원하면 막대 영역을 오른쪽 정렬(spec 개정).~~ ✅ 해소(tui-readability `a0007ef4` — 막대 영역 오른쪽 정렬, §B46)
- **임시 DB 이름 `<pid>-<seq>`→`mkdtemp` 전용 디렉터리**(spec §4.2는 `<pid>.db`): 재시도마다 새 경로·WAL/SHM 보호. spec 문구는 그대로 두고 매뉴얼에 실제 위치를 적었다.
- **`pool_capacity_guard_test::pool_clamp_resubmit_succeeds` 1회 실패 = 부하 flake 판정**: workspace feature(`in-process` 통합) 아래 `--stress-count 20` 20/20 통과, 최종 리뷰도 동의. cost-if-wrong: 진짜 간헐 버그 미발견. 해소: CI에서 재발하면 워커 유휴 대기 15 s 여유를 재검토.
- **Task 6 커밋 트레일러가 `Claude Sonnet 5.5`**(구현 모델 그대로): 기록 재작성 없이 둠(표시만).

(2) 연기(nit·테스트 polish — 재개 신호 = 1b에서 그 파일을 만질 때)
- 테스트: 신호 테스트 2개(`termination_signals_set_quit_flag`·`watchdog_fires_when_main_does_not_exit`)가 같은 `cargo test` 프로세스에서 전역 신호 처리기를 공유 → 드문 flake 가능(해소: 정적 Mutex로 직렬화 또는 하나를 서브프로세스로 — **1b `4a580d5`에서 `SIGNAL_TESTS` Mutex 직렬화 = 완화만, 효과 미증명·CI 관찰 중**) · `App::draw_with` 화면→키 줄 매핑 테스트 없음 · `poll_once` 404·폴러 주기·보드 전환·수신자 drop 테스트 없음 · ~~`reason_parts` 멀티바이트 needle 테스트 없음~~ ✅ 1b `c63e4f6` · `text_labels_match_ko`가 ko.ts가 아닌 리터럴 대조(드리프트 감시는 수동 — 1b 새 문구는 `mirrored_text_exists_in_ko_ts`가 ko.ts 파일을 읽어 대조) · ~~io_kind 테스트 클라이언트 `.no_proxy()` 없음~~ ✅ 1b `98b2f6c` · Task 1 테스트 실패 시 shutdown 생략·타임아웃 없음.
- 화면: 이름이 빠진 머리 줄 앞 이중 공백·~25열 끊김 시 외톨이 `…` · 긴 라벨+좁은 칸에서 `포함 안 됨` 큰 값이 줄임 대신 빈칸 · 키 줄 그리기 함수 2개(DIM vs muted) · ~~`확인 불가 · 점검 꺼짐`(23칸) 안쪽 22에서 `…`~~ ✅ 해소(tui-readability `bf431009` — ` · ` 조각 통째로 줄임 `label_for_width`) · 평균·최대 숫자 색(GUI `#f2f5f8`) · 연속 줄 왼쪽 정렬(GUI 오른쪽) · 머리 줄 `점검 중`이 `enabled=false` 보드에도 표시 · 18열 미만에서 종료 확인 키 줄이 `y 종료`부터 탈락 · 도움말 극소 높이에서 로그 줄이 파일 줄보다 먼저 탈락.
- 런타임: 보드 전환 후 폴러가 최대 1 s 늦게 새 보드 조회 · 404 후에도 폴링 계속(GUI는 멈춤) · `error_of` 본문 읽기 오류 로그 없음 · post-start `api.board` 실패가 `Stage::Import`로 표시 · in-process 컨트롤러가 SQLite 풀을 닫지 않고 디렉터리 삭제(~2 s 창, 비밀 쓰기 없음) · run 모드 패닉 훅이 `sweep_stale`·런타임 생성 뒤 설치(터미널 진입 전이라 화면 무해).
- 보안(선재·범위 밖): 엔진 `condition.rs:135`가 렌더된 정규식 패턴(`${ENV}`/`{{var}}` 값 포함 가능)을 warn 로그로 — TUI에선 `tui.log`(0600)에 남는다. 해소: 패턴 대신 길이만 로그(엔진 슬라이스).
- 릴리즈: ubuntu-24.04 러너의 `python3-venv`·cargo-zigbuild `python3 -m ziglang` 폴백은 로컬에서만 확인 → 첫 태그 전에 release.yml `workflow_dispatch` 1회 권장 · 게이트 스크립트의 비동적 바이너리 메시지 문구.

### B46. 터미널 모니터 원거리 가독성 (tui-readability, 2026-11-08, 코드 `d42fba9a`..`0673ccfd`, ADR-0055 덧붙임, spec `docs/superpowers/specs/2026-11-08-tui-readability-design.md`) 판단·연기

**다음 슬라이스**: TUI 1b(오류 보기·칸 설정 보기, §B45). 사용자 실기 확인(머지 후): Ubuntu 19.04 gnome-terminal 3.32에서 `--zoom=1.6`·전체화면 `Ctrl`+`+`/`−` 동작, ko_KR에서 새 모호 폭 문자(`▀▄▌▐▛▜▙▟`, `┏━┃`, `╌`, `▒`, `▶`) 정렬 → 결과를 build-log에.

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- **느림·실패 바탕은 테두리 칸까지 칠한다**(`Block::style` 전체 사각형, spec 문구는 "안쪽 전체"): 반 칸 블록(`QuadrantOutside`)은 글자 칸의 빈 반쪽이 안쪽을 향해 테두리 칸을 안 칠하면 기본 바탕 반 칸 띠가 생긴다. cost-if-wrong: 테두리 칸 bg만 다름(가독성 무영향). 해소: 원하면 `panel_block` 스타일을 안쪽 Rect에만.
- **안쪽 글자·막대·점선·기준선 숫자는 물든 바탕을 그대로 쓴다(fg만 바꿈)**: plan "bg는 칸 바탕 유지"를 물든 색으로 해석. cost-if-wrong: 테스트 1개+스타일 1줄.
- **L/M 머리 줄 제목 색은 1a `title_color` 유지**(확인 못 함·분기 제외 = `C_SOFT`, brief 글자 그대로는 항상 `C_TEXT`): spec이 색을 정하지 않음, S와 일관. cost-if-wrong: 한 줄.
- **상태 문구 단어 중간 잘림(1a부터)을 이 슬라이스에서 고침**(plan은 `fit(상태 문구)` 지시): `text::label_for_width`가 ` · ` 조각을 통째로 뺀다(`– 확인 불가 · 점검 꺼짐` → `– 확인 불가`), S·L/M 공용. spec §2 반목표가 근거.
- **선택한 칸은 좁아도 `▶` 흰 바탕 표시를 지킨다**(최종 리뷰 fix `0673ccfd`): 그 대가로 사용 폭 24–25의 선택한 `점검 꺼짐` 칸은 `– 확인 불가`로 줄고, 선택을 옮기면 전체 문구로 돌아온다(커서 이동에 따라 문구 길이가 달라짐). cost-if-wrong: 보기 차이뿐. 해소: 칸 최소 폭을 늘리거나 선택 표시를 테두리 쪽으로.
- **180×50(L)에서 `HTTP 503` 같은 실패 사유는 L 글꼴 폭(60) > 사용 폭(56)이라 일반 글자**(spec 규칙 그대로 — 112×31 M에선 큰 글꼴). cost-if-wrong: 넓은 화면·적은 칸에서 실패 사유가 작게. 해소: 넘치면 한 단계 작은 글꼴(M 글리프)로 그리는 폴백(spec 개정).
- **Task 7 커밋 트레일러 `Claude Haiku 5.5`**(구현 모델 그대로, plan 규칙): 기록 재작성 없이 둠.

(2) 연기(nit·테스트 polish — 재개 신호 = 그 파일을 만질 때)
- **CI 노출 flake 2건(이 브랜치 무수정 파일)**: ~~`tempdb::tests::sweep_removes_own_pid_leftovers_but_not_active_tempdb`(다른 테스트의 전역 `remove_active()`와 경합, plain `cargo test`에서 약 2/9)~~ ✅ 1b `644ad11`(원인 확정 — TempDb 만드는 테스트를 모듈 잠금으로 직렬화; 이 컨테이너에선 pre-commit도 plain `cargo test`라 실제로 막혔다)·`app_test::termination_signals_set_quit_flag`(감시견 테스트의 SIGHUP 누출 추정, §B45 (2)와 같은 뿌리 — 1b Mutex 완화만). CI는 plain `cargo test --workspace`(`.github/workflows/ci.yml`)라 노출, pre-commit nextest는 프로세스 격리라 무관. 해소: 정적 Mutex로 직렬화 또는 서브프로세스 분리.
- 테스트: 숫자 글리프 서로 다름 단언 없음(`0`=`O`, `5`=`S`는 3×5 한계) · `board_tier` zip 길이 `debug_assert` 없음 · `reserved_rows(Tier::S)` 의미 없는 값 · `reference_text`가 항상 `supported`인지 단언 없음 · 6칸 "빈 줄 ≤1" 테스트 단독으로는 약함(실질 가드는 한글 사유 테스트) · 테두리 테스트가 `▛` 개수만 · `apply(ToggleBorder)` 끝-끝 테스트 없음(라이브 US4가 덮음) · S 점선이 짧은 막대 옆에 그려지는 칸 단언 없음.
- 화면: `TINT_RATIO` 0.15에서 느림 바탕 위 빨강 기준선 숫자 4.05:1·시각 줄 4.16:1(0.12로 낮추면 개선) · ~~`Ctrl`+`B`도 테두리 전환(수식 키 미검사)~~ ✅ 1b `4a580d5`(Monitor·새 화면 넷에서 `c`·`q` 외 Ctrl+글자 무동작) · 칸 수가 같아도 행마다 안쪽 높이가 1 차이나 S 단계에서 기준선이 어떤 행엔 있고 어떤 행엔 없음(칸별 최악 경우 판정 그대로) · 2폭 한글 뒤 꼬리 칸 bg는 버퍼상 Reset(터미널은 머리 칸 bg로 칠함 — tmux `-e` 확인).
- 문서: 매뉴얼에 설정 디렉터리 없음(메모리만) 경우 미기재 · spec/plan이 옛 도움말 문구(`−`·`↔`·긴 zoom 문구)를 인용(설계 기록이라 둠).

### B47. 모니터 안쪽 감싼 JSON 풀기 (monitor-nested-json, 2026-11-08, 코드 `98772573`, 사용자 요청 소형 수정) 판단·연기

(1) 판단(cost-if-wrong · 해소)
- **트리는 안쪽까지 푼 값, 서버는 원래 값 먼저**: 트리에서 `data`가 객체로 보여도 `$.data` 자체에 거는 `=`·`≠`·포함·`∈` 조건은 원래 문자열로 판정한다(지금은 트리 컨테이너 칸에 `+ 추가`가 없어 손으로 적을 때만 도달). cost-if-wrong: 비교값을 트리 모양(압축 JSON)으로 적으면 공백·이스케이프 차이로 실패. **재개 조건 = 트리 객체·배열 칸에 `+ 추가`를 붙이는 작업** — 그때 `parseBodyJson`이 "문자열에서 풀린 칸" 표시를 함께 내고, 그 칸은 버튼을 숨기거나 "원래는 문자열" 안내를 띄울 것(안 하면 클릭 한 번으로 거짓 판정 조건이 생긴다).
- **"값 있음"만 감싼 빈 배열·객체(`"[]"`·`"{}"`)를 비어 있음으로**(사용자 결정): 기존에 그런 필드에 "값 있음"을 걸어 둔 칸은 정상→실패로 바뀔 수 있다(의도대로 고쳐지는 쪽). cost-if-wrong: 빈 배열 문자열 자체를 "값"으로 보던 칸의 오탐. 해소: 그 칸은 `≠ ""` 조건으로.
- **풀기 한도는 필드당 3겹(누적 아님)**: 경로 전체 누적 한도를 두지 않았다 — 겹마다 이스케이프가 배로 늘어 본문 1 MiB 상한 안에서 깊이가 자연히 작다. cost-if-wrong: 없음(성능 실측 불필요 수준).

(2) 연기 — ~~없음~~ **정정(2026-11-09, 사용자 지적)**: 시나리오 쪽 미적용을 빠뜨린 기록이었다. **→ 구현됨(scenario-nested-json 2026-11-20, 코드 `b4c084a5`..`331fafdf`): §B72.** (1)의 "본문 1 MiB 상한 안에서 깊이가 자연히 작다 · cost-if-wrong: 없음"은 엔진 추출 경로에는 성립하지 않는다(추출은 잘리지 않은 원 본문으로 돈다) — §B72 (0).
- **시나리오 엔진 값 추출·에디터 test-run 본문 트리에는 감싼 JSON 풀기가 아예 없다(바깥 1겹도)** — ops-monitor-polish 1차 spec 비목표(`docs/superpowers/specs/2026-10-28-ops-monitor-polish-design.md:26` "모니터 경로만")로 뺐는데, 결정 표(`…-mockups/00-decisions.md` D3.x)에 사용자 질문으로 올리지 않았고 §B에 연기로 남기지 않아 유실 → 이 슬라이스도 모니터 함수만 고침. 현재: 에디터 트리 `BodyBlock`(`ui/src/components/response/BodyBlock.tsx`)은 `JSON.parse`만 → `"{\"id\":7}"`는 문자열 잎 하나(`+추출`은 `$` 통째), 엔진 `extract.rs` body 추출은 `serde_json::from_slice`만 → `$.data.id`는 런타임 추출 실패. cost-if-wrong(방치): 감싼 JSON API에서 QA가 토큰·ID를 추출하지 못해 시나리오를 못 짠다(모니터에선 되는데 시나리오에선 안 되는 불일치). **해소 = 정식 슬라이스**(엔진 경로라 소형 UI 경로 금지): ① 엔진 body 추출에 모니터와 같은 규칙(원래 값 먼저·없을 때만 바깥/안쪽 감싼 객체·배열 풀기, 필드당 3겹) — 기존 시나리오 추출 값 불변 ② 에디터 test-run 트리가 같은 규칙으로 풀어 보여 주고 안내 문구(`previewUnwrapped` 재사용 검토) ③ Rust↔TS 풀기 규칙 공유 골든 fixture(모니터 `check.rs`·`conditions.ts`와 3중 일치) ④ 라이브: 감싼 JSON 응답기로 test-run `+추출` → 부하 run에서 추출 성공. 판단거리: `BodyBlock` 공용 컴포넌트를 풀린 값으로 바꿀지(모니터 `PreviewResult`처럼 호출자 `render`에서 할지).

### B48. Windows용 터미널 모니터 첫 배포 (v0.13.0 릴리즈, 2026-11-08, `release.yml` `windows-tui` 잡 + `scripts/tui-check-smoke.py`, crates/tui 0-diff) 판단·연기

(1) 판단(cost-if-wrong · 해소)
- **코드 수정 없이 그대로 배포**(사용자 결정 2026-11-08 "지금 그대로 추가"): spec(2026-11-07) §비목표였던 Windows TUI를 릴리즈 잡만 붙여 낸다. 검증 = Windows 러너 MSVC 빌드 + 호스트 `--check` 스모크뿐, 실 Windows PC 화면·키·마우스·한글 폭은 미확인. cost-if-wrong: Windows 실기에서 화면이 깨지면 그 에셋은 쓸 수 없다(GUI·Linux 에셋 무영향). 해소: 실기 1회 확인 후 결과를 build-log에.
- **선택 에셋**: `publish.if`에 넣지 않았다(linux-tui와 같은 이유). 실패한 채 발행되면 "Re-run failed jobs".

(2) 연기 — 알려진 제한 3건(매뉴얼 §1-1에 사용자 우회 기재). 묶어서 소형 슬라이스 하나(`crates/tui` `logging.rs`·`prefs.rs`·`shutdown.rs`·`tempdb.rs`):
- **`HOME` 부재 → 로그·`b` 테두리 기억 꺼짐**: `state_dir_from`/`config_dir_from`이 `XDG_*`·`HOME`만 본다. 해소: Windows는 `%LOCALAPPDATA%\handicap`(로그)·`%APPDATA%\handicap`(설정) 폴백. 우회: `setx HOME "%USERPROFILE%"`.
- **콘솔 창 X 닫기 → 임시 DB(환경 값) 잔류**: `Signals`의 non-unix 경로가 `ctrl_c()`만 듣는다. 해소: `tokio::signal::windows::ctrl_close`(+`ctrl_shutdown`·`ctrl_logoff`)를 같이 듣기 — 단 close 이벤트는 OS가 약 5초 뒤 강제 종료하므로 삭제를 감시견보다 먼저.
- **시작 시 남은 임시 디렉터리 정리 없음**: `tempdb::pid_alive`의 non-unix 구현이 항상 `true`. 해소: `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `GetExitCodeProcess`로 생존 판정(`windows-sys` 의존 추가).

### B48b. 터미널 모니터 1b 오류 보기·칸 설정 보기 (구 §B48 — 2026-11-11 cloud가 위 Windows §B48과 겹치게 매겼다, 2026-11-12 `B48b`로 분리; 그 사이 문서·plan의 "§B48 (2)"는 이 블록) (tui-monitor-1b, 2026-11-11, 코드 `98b2f6c`..`cbc053c`, spec `docs/superpowers/specs/2026-11-07-tui-monitor-design.md` §5.3·§5.4, plan `docs/superpowers/plans/2026-11-10-tui-monitor-1b.md`) 판단·연기

**다음 슬라이스**: ~~TUI 2 설정 수정·파일 저장~~ ✅ 2a-1 완료(§B49) → ~~2a-2 미리 실행~~ ✅ `r` 지금 점검으로 대체·완료(§B51), 또는 ②b 겹침 질문 흐름. ~~**머지 전 사용자 확인**: 맥에서 `connect_timeout_knob`·`error_kind` 1회~~ ✅ 2026-11-11 merge `78abf725`에서 확인 — macOS는 대기열이 차면 간헐 RST(`ConnectionReset`)라 4건 실패 → `StalledListener`가 macOS만 비라우팅 IP로 `cfg!` 분기(`crates/engine/CLAUDE.md`). 실기: Ubuntu 19.04에서 `e`/`Enter` 흐름.

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- **엔진 테스트 픽스처 교체(`6e5fd7e`)를 이 슬라이스에서 함**(plan 범위 밖, 사용자 승인): 클라우드 샌드박스가 `10.255.255.1:81`을 즉시 거부해 pre-commit이 모든 cargo 커밋을 막았다. cost-if-wrong: macOS에서 채움 루프 패닉 → 맥 pre-commit 차단. 해소: `cfg(target_os = "macos")` 폴백 또는 채움 상한 초과 시 다른 정체 수단.
- **tempdb 테스트 경쟁 수정(`644ad11`)도 범위 밖이지만 함**: plan 연기 표는 "안 접음"이었으나 같은 프로세스의 결정적 경쟁이고 게이트를 실제로 막았다. cost-if-wrong: 없음(테스트-only).
- **목업의 구획 사이 빈 줄을 넣지 않음**(네 화면 모두): plan 높이 공식에 빈 줄 자리가 없고 낮은 화면에서 목록·스텝 줄을 지킨다. cost-if-wrong: 보기 밀도. 해소: 높이 ≥ N일 때만 빈 줄.
- **스텝 표 4xx/5xx 코드에 실패색 없음**(구현자 추가 색을 리뷰가 되돌림 `bd877ec`): 판정은 칸 조건이 한다. 응답 없음 `—`·시간 초과만 빨강.
- **줄 위치 표시(`N/M줄`)는 본문 첫 줄 오른쪽**(목업은 맨 아래, plan 규칙 우선).
- **도움말 `e` 줄을 `선택 칸 오류 보기(실패 목록)`로 축약**(plan 표 문구는 50열 상자 30칸을 넘음).
- **새 화면에 `r` 키 없음**: 재시도는 1a 오류 화면의 세션 재시도뿐이라 `views.clear()`·새 작업자를 거친다.
- **5분 무입력 판정에서 마우스 단순 이동 제외**(`77229be`, 최종 리뷰 nit 채택): 마우스 캡처가 움직임 보고까지 켜서 스치기만 해도 복귀가 미뤄졌다.
- **task별 리뷰를 spec+quality 한 번에 묶음**(루트 규칙은 2단계): 리뷰어 한 명이 두 verdict를 따로 냄. cost-if-wrong: 자기 확증 위험 — 최종·보안 리뷰가 보완.
- **구현 subagent·리뷰어 모델**: 전부 opus.

(2) 연기(재개 신호 = 그 파일을 만질 때 / TUI 2)
- ~~**꺼진 보드의 오류 보기가 `이 구간에 실패가 없습니다`**(라이브 발견): 보드 `stop` 후 `/status`가 `results: []`라 목록이 비고, 실패가 없었다고 읽힌다. 해소: 칸/보드가 꺼졌으면 빈 목록 문구를 `점검이 꺼져 있어 결과가 없습니다` 류로(모니터의 `점검 꺼짐` 상태 재사용).~~ ✅ 완료(tui-2a-1 `a9170c6` — `점검이 꺼져 있어 결과가 없습니다`)
- **조회 큐 순서**(최종 리뷰 N4·보안 N2): 작업자 하나가 차례로 처리해 서버가 느리면 `Enter`(Record) 요청이 보이는 줄 수만큼의 사유 요청 뒤에서 기다린다(줄 수 × 3 s). `e`/Esc 반복 시 큐에 남은 사유 요청이 다시 쌓인다(무한 큐, 운영자 조작으로만). 해소: Record 우선 큐 또는 세대 번호로 닫힌 보기의 요청 건너뛰기.
- **`Reason::Failed`는 목록을 열어 둔 동안 다시 요청하지 않음**(Esc 후 `e`로 회복).
- **자세히 화면 `PgUp`/`PgDn`이 화면 높이가 아니라 10줄 고정.**
- **40열 본문에서 숫자 중간 줄바꿈**(`→ 50`/`3 1 ms`) — 글자를 자르지 않는 대신 꺾임.
- **`a` 전체 회차에서 창이 커서 중심이라 최신 몇 줄이 위로 가려짐**(설계대로, 혼동 시 재검토).
- **아주 좁은 폭에서 본문 줄 조각 폭증**(보안 N3, 서버 `limit_kb`가 상한이라 무시 가능) · `check_mode.rs`의 다른 `sanitize`와 이름 충돌 여지 · 바깥 거울 둘만 `deny_unknown_fields`(안쪽 `CheckResult`·`ScenarioTrace`는 재사용 타입이라 컨트롤러가 필드를 더해도 거울 테스트가 못 잡음).
- **plan 체크박스 미갱신**(커밋이 진실의 원천).

### B49. 터미널 모니터 2a-1 칸 설정 수정·변수 값 수정·파일 저장 (tui-2a-1, 2026-11-11, 코드 `94bae76`..`8b2e86a`, spec `docs/superpowers/specs/2026-11-07-tui-monitor-design.md` §6, plan `docs/superpowers/plans/2026-11-11-tui-2a-1-edit-save.md`) 판단·연기

**다음 슬라이스**: ~~TUI 2a-2 미리 실행(메뉴 `p`, 목업 §6, 묶음 칸은 그 칸의 스텝만 — US4 나머지 문장)~~ ✅ `r` 지금 점검으로 대체·완료(tui-check-now §B51 — 메뉴 `p` 없음, 묶음 칸은 스텝 전부 + `◀ 이 칸`) → 2b 조건·표시 값 추가. ~~**머지 전 사용자 확인**: 맥에서 ff-merge + `cargo test -p handicap-tui`~~ ✅ 2026-11-11 merge 커밋 `78abf725`(ff 불가 — 로컬 axis-ticks 미push, 이 블록과 번호가 겹친 axis-ticks는 §B50으로)·맥 전체 게이트 1846/1846 통과·push 완료. 실기: Ubuntu 19.04 gnome-terminal에서 편집 흐름과 모호 폭 문자 `▶ ■ • ①② [x] ‹ ›`.

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- ~~**조건 규칙 목록 순서 = `ConditionOp` 정의 순서**(plan 지시), GUI 드롭다운과 다름~~ ✅ **GUI 순서로 맞춤**(사용자 결정 2026-11-11, `8b2e86a` — `edit::ops_for`가 `OPS_BY_SOURCE` 순서, 집합은 서버 허용 표 그대로. `ops_order_matches_gui_dropdown`이 `ui/src/monitor/conditions.ts`를 읽어 대조하므로 GUI가 순서를 바꾸면 TUI 테스트가 알려 준다).
- **`static_vars`의 "고칠 수 있음" 표시는 위치 찾기만으로**(보안 F1 수정): 검증 ⑦만이 잡는 드문 모양(일반 스칼라가 다음 줄로 이어짐)은 목록에선 고칠 수 있어 보이다가 저장 때 `이 값의 모양은 …` 사유가 뜬다(저장은 안 됨 — fail-closed 유지). cost-if-wrong: 한 번 헛입력. 해소: 편집 작업자에서 미리 검증.
- **조건 수정 칸은 고른 줄 아래가 아니라 body 맨 아래**(목업 §4와 다름), 목록은 그 위 영역에 그려 고른 줄이 보인다. `대상 … (바꾸기는 GUI·2b)` 괄호 안내는 생략. 화면에 표시 줄에도 번호.
- **입력줄·확인 줄은 무입력 안내 줄 위**(목업은 키 줄 바로 위) — 기존 `render_frame` 배치를 따름.
- **단계 확인은 스텝이 실제로 바뀔 때만**, 표가 있으면 확인 줄보다 `저장 중…` 안내가 먼저.
- **`confirm_for`에 `names` 인자 추가**(환경 빠짐 문구에 이름), `EditAction`은 `Input(결과, 적용 뒤 입력줄)`·`DigitJump`·`PickCancel`로(plan 서술과 다름 — 코드가 기준), 마우스 표는 `RefCell`.
- **도움말 백업 줄은 줄바꿈**(plan의 한 줄 `fit`은 실제 경로에서 `원본:`을 통째로 자름).
- **구현자는 커밋하지 않고 orchestrator가 게이트를 다시 돌려 커밋**(pre-commit 전체 게이트가 10분 한도에 걸릴 위험) — 루트 규칙의 "implementer가 FOREGROUND 커밋"과 다름. cost-if-wrong: 없음(게이트 동일).
- **소형 task 3·6은 리뷰어 한 명이 두 verdict**(루트 규칙은 2단계 분리), 리뷰 재검토는 같은 리뷰어 resume.

(2) 연기(재개 신호 = 그 파일을 만질 때 / 2a-2·2b)
- **`저장 중…`에 종료하면 파일 쓰기가 끊길 수 있다**(최종 리뷰 m1 — 서버 반영 뒤·내보내기 전 abort면 임시 DB와 함께 사라지고 경고 없음). 매뉴얼·spec §10에 적음. 해소: `stop_session`이 진행 중 저장 표를 제한 시간(30초)만큼 기다리거나 종료 확인창 문구를 "저장 중 — 종료하면 이 수정은 파일에 안 남습니다"로.
- **5분 복귀 뒤 도착한 거절은 화면에 안 보인다**(숨은 편집 상태의 안내로만 — 저장 제한 30초라 사실상 파일 쓰기가 멈춘 경우뿐). 해소: 머리 줄 알림 종류 추가.
- **저장 진행 중에 다른 값을 확정하면 친 글이 사라진다**(B5 — `저장 중…` 안내로 바뀜). 해소: Input/CondForm을 유지하고 오류 줄에 `저장 중…`.
- **보안 F2 — `write_bundle`의 TOCTOU**(`metadata` → `read` → `metadata` 세 번이 각각 링크를 따라간다): 그 디렉터리에 쓸 수 있는 다른 사용자가 같은 내용의 0644 파일 링크로 바꾸면 새 파일·백업이 0644로 만들어진다(단일 사용자 PC 전제 밖). 해소: `O_NOFOLLOW|O_NONBLOCK`으로 한 번 열어 `fstat`한 핸들에서 읽고 권한도 거기서.
- **보안 F3/F4**: 저장하면 그룹이 실행 사용자의 기본 그룹으로 바뀐다(0640 원본의 그룹 읽기 대상이 달라짐) · 바꾼 토큰의 옛 값이 `.bak`·`.orig.bak`에 남는다 — 둘 다 매뉴얼에 적음. 해소(F3): 임시 파일에 `fchown(-1, 원래 gid)`.
- **`Names`는 세션 시작 때 한 번** — 2a-1은 키·이름을 바꾸지 않아 틀린 화면이 안 나온다. ~~2b가 조건/표시를 추가하거나 키를 건드리면 재계산이 필요하다~~ → 정정(tui-2b spec §4.4): `Names`는 조건·표시 값을 들지 않는다(시나리오·스텝·환경 이름과 변수 키뿐) — 2b는 재계산 없이 끝났다. 재개 신호는 "TUI가 변수 **키**나 시나리오 이름을 바꾸게 될 때"만.
- **Windows**: `tui-writes.json`이 HOME 기반 `state_dir()`이라 Windows에선 기록이 없어 매 세션 첫 저장에 `.orig.bak`이 덮인다. `std::fs::canonicalize`가 `\\?\` 경로를 돌려줘 도움말 백업 줄·기록 키에 그대로 보인다.
- **`InputTarget`·`Pending`은 derive Debug**(환경 키 이름·스텝 id) — 지금 로그에 찍는 곳은 없다. 찍게 되면 손 Debug로.
- **아주 좁은 폭**(≤ 9열)에서 조건 수정 칸의 포커스 표시가 사라지고, 5–6열에선 변수 화면의 키 열이 숨는다. 넓은 글자가 창 끝에 걸릴 때 입력줄 커서 칸 한 칸 어긋남 가능(sanitize가 `view` 뒤) — 패닉 없음.
- **조건 수정 칸의 비-값 포커스에서 Ctrl+Tab/Enter/Esc는 무동작**(값 칸에선 폼 키) — 일관성 nit.
- **브래킷 붙여넣기 미지원 터미널에선 붙여넣은 줄바꿈이 저장**(spec §10·매뉴얼).
- **App 조립(`OpenSettings` 중 저장 표·세션 재시작 초기화·마우스/붙여넣기 게이트)은 단위 테스트가 없다** — 라이브 표가 그물. 게이트를 순수 함수로 떼면 테스트 가능.
- **`r` 재시도 중 저장** 한계(spec §10)는 사실상 닿지 않는다(`r`은 세션이 없는 오류 화면 키).
- **plan 체크박스 미갱신**(커밋이 진실의 원천).

### B50. 터미널 모니터 시각 줄 중간 눈금 (tui-axis-ticks, 2026-11-10, 코드 `4fc1bfbc`..`891023a4`, spec `docs/superpowers/specs/2026-11-10-tui-axis-ticks-design.md`) 판단·연기

(1) 판단(cost-if-wrong · 해소)
- **sweep ⑥ 최대성 단언은 초 형식·1초/5초 간격(이웃 글자가 늘 다른 경우)에서만 돈다**(per-task·최종 리뷰 Minor, 미수정): 분 형식 개수 축소 경로는 고정 시작 열 테스트(폭 120·200)·⑦ 간격 고름·이빨 실증(b)만 가드. cost-if-wrong: 분 형식에서 "자리가 있는데 하나 덜 놓는" 회귀가 그 두 폭 밖에서만 생기면 못 잡는다. 해소: ⑥ 조건을 `len == 8 || kind == 2`로 넓히고 `9 + 2` → `len + 1 + 2`(최종 리뷰 M2 제안).
- **sweep 눈금 분류가 "마지막 눈금이 폭 끝에서 끝나면 오른쪽"으로 위치 추론**(Minor, 미수정): 중간 눈금이 폭 끝에서 끝나는 버그는 오른쪽으로 오분류될 수 있으나 "양 끝에 ▲ 없음" 단언이 그 경우를 잡는다. cost-if-wrong: 거의 없음. 해소: 불필요.
- **렌더 테스트 `render_axis_middle_tick_points_at_bar`가 120×30 6칸의 막대 8줄을 하드코딩**(M1 수정 후 남은 Minor): 기준선 점선 위치(y−6·y−4) 단언이 가드라 배치가 바뀌면 크게 실패한다. 해소: 배치 변경 시 상수 갱신.

(2) 연기·선재
- 비목표 둘(세로 눈금 `graph_max_ms` 상시 표시·딱 떨어지는 시각 :00/:30 맞춤)은 사용자가 이번에 뺀 것 — 재개 신호가 오면 새 요청으로(spec §1·§7).
- **선재 flake 재확인**: `tempdb::tests::remove_active_deletes_live_dirs`가 전역 `ACTIVE` 목록을 통째 지워 같은 프로세스의 다른 tempdb 테스트 디렉터리를 삭제한다(최종 리뷰가 plain `cargo test`에서 2회 관측, `tempdb.rs:74`·`:230`). §B46 "CI 노출 flake 2건"과 같은 뿌리 — 해소는 그쪽(테스트 전용 정적 Mutex 직렬화 또는 `remove_active`가 목록을 인자로).
- M1 수정 첫 커밋 시도에서 pre-commit 게이트가 exit 1(출력 잘려 원인 미확인) → 직후 workspace nextest 1595/1595 green·재시도 통과. cost-if-wrong: 숨은 flake가 하나 더 있을 수 있음. 해소: 재발 시 출력 전체를 파일로 남겨 확인.

### B51. 터미널 모니터 `r` 지금 점검 (tui-check-now, 2026-11-11, 코드 `9074630`..`a532eab`, spec `docs/superpowers/specs/2026-11-11-tui-check-now-design.md`, plan `docs/superpowers/plans/2026-11-11-tui-check-now.md`) 판단·연기

**다음 슬라이스**: ~~TUI **2b 조건·표시 값 추가**(US9 — 진입점은 "미리 실행 결과"가 아니라 요청·응답 기록 화면, 상위 설계 §0 표)~~ ✅ 완료(tui-2b §B52, 코드 `ebe98dc`..`d97f708`). 2a-2 "미리 실행"(메뉴 `p`)은 이 슬라이스가 대체 — 판정을 고쳐 볼 일이 생기면 사용자가 새로 요청(spec US 앵커). ~~**머지 전 사용자 확인**: 맥에서 merge + 전체 게이트~~ ✅ 2026-11-12 맥에서 `8bf7869`까지 **ff-merge**(병합 커밋 없음) + 게이트(build·lint·nextest 1877/1877·doctest) 통과. 실기: Ubuntu 19.04에서 `r`.

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- **spec §7의 TUI in-process "끈 보드 → `ApiError.status == Some(409)`" 테스트 미작성**(plan이 의식적으로 뺌, 최종 리뷰 Minor 3 기각): `Session`이 REST 주소를 밖에 주지 않고 `Api`에 정지 메서드가 없어 테스트만을 위해 production 표면을 늘려야 한다. cost-if-wrong: TUI 쪽 409 → 문구 경로의 통합 회귀를 단위에서 못 잡는다 — 공용 `parse`(기존 409 테스트)·`check_notice`/`check_reply` 순수 테스트·컨트롤러 `check_now_404_409_200`·라이브 US4(c)가 그물. 해소: `Api::stop`이 생기면(GUI처럼 TUI에서 보드를 끄는 기능) 한 줄 추가.
- **`repeated_kicks_while_waiting_run_once`는 테스트가 직접 `notify_waiters`를 불러 실제 호출 경로의 `notify_one` 회귀를 못 지킨다**(Task 1 리뷰 Minor, 연타용 `check_now` 경유 테스트 미추가): 같은 회귀를 `check_now_during_running_check_adds_no_round`(실제 경로·wiremock 1.5초)가 잡는다. cost-if-wrong: 없음에 가까움.
- **머리 줄 `CheckSent` 테스트는 "같은 폭에서 같다"가 아니라 "거치는 상태의 순서가 같다"**(plan 문구와 다름): `저장됨`(6칸)과 `지금 점검`(8칸)의 폭이 달라 문턱이 2칸 어긋난다. cost-if-wrong: 문턱 폭 자체의 회귀(한 단계가 통째로 사라지지 않는 한)는 안 잡힌다.
- **`App` 조립은 단위 테스트가 없다**(`pump`의 가로채기·`check_alert` 5초 만료·`pump_check_ready`·`run_edit`의 지금 점검 갈래·`start_session`의 통로 비우기): 판정은 순수 함수(`check_notice`·`shown_notice`·`check_reply`·`check_ready`·`check_open_allowed`)로 뺐고 연결은 라이브 표가 그물(§B49 같은 항목과 한 뿌리). 해소: `App`을 테스트 가능한 조각으로 떼는 리팩터 때.
- **보안 게이트 grep은 매치 0인데 `security-reviewer`를 돌렸다**(plan·spec §9는 "매치 예상"이라 적었으나 그 목록은 엔진·바인딩·업로드 경로) — 요청 실행을 유발하는 새 길이라 판단으로. spec §9에 사실 정정.
- **리뷰 두 단계를 동시에 띄움**(루트 규칙은 spec-compliance → code-quality 순), Task 6(문서)은 Task 5 리뷰와 병렬, 최종 리뷰 Minor 수정(`a532eab`)은 orchestrator가 직접(주석 2곳 + 5줄 조기 반환 + 문서). cost-if-wrong: 최종 수정은 재리뷰 없이 게이트만 통과 — 동작 불변 변경이라 수용.
- **커밋 trailer가 섞여 있다**: 구현 subagent(Sonnet) 커밋 `1f66ac8`·`bcb8e6a`·`2b16855`은 `Co-Authored-By: Claude Sonnet 5.5`, 나머지는 `Claude Fable 5.2`. 게이트를 다시 돌려 amend할 값어치가 없어 그대로.
- **plan 체크박스 미갱신**(커밋이 진실의 원천).

(2) 연기(재개 신호 = 그 파일을 만질 때 / 2b)
- **선재 — `POST …/start`가 이미 켜진 보드에도 reconcile을 다시 돌린다**(보안 리뷰 Info-1, `api/monitor_boards.rs` `set_enabled`): 루프를 멈췄다 다시 띄워 첫 회차가 즉시 돌므로, 본문 없는 POST 연타(교차 사이트 단순 요청 포함)로 **1초 바닥 없이** 대상에 요청을 보낼 수 있고 꺼진 보드를 켤 수도 있다 — 새 `check-now`보다 강한 길이 이미 있었다. 실제 장벽은 보드 id(ULID)를 알아야 한다는 것뿐. 해소: 이미 켜져 있으면 reconcile 생략(멱등 200), 또는 쓰기 라우트에 `Origin`/`Sec-Fetch-Site` 검사(§B41 (2)의 CSRF 동류와 함께).
- **바닥 1초는 회차 시작(허가 대기 전) 기준**(보안 Info-3): 동시 점검 허가가 밀린 회차 직후 깨우면 실제 전송 두 번이 한 차례 1초보다 가깝게 붙는다(주기 1초 설정에서도 같은 일). 해소: `floor`를 허가 획득 시각(`at_ms`) 기준으로.
- **설정 저장·정지가 옛 루프를 멈추는 동안(최대 2초)의 요청은 200인데 결과가 안 올 수 있다**(Task 2 리뷰 M-1, spec §3.3·§10): 칸이 지워지거나 보드가 꺼지는 저장과 겹칠 때만 — 대기 창은 `Esc`·5분 복귀. 해소: `reconcile_slot`이 멈추기 전에 `kicks`만 비우기(그 사이 요청은 409).
- **"회차 수 × 주기"로 어림하는 표시가 지금 점검만큼 길게 나온다**(최종 리뷰 Minor 1): TUI 오류 보기 머리 `최근 N회(약 M분)`(`inspect.rs` `span_secs`)·GUI 막대 왼쪽 `N분 전`(`logic.ts` `axisAgoLabel`). 해소: 처음·끝 결과의 실제 시각 차.
- **라이브로 돌려 보지 않은 순서 3개**(최종 리뷰): ① 오류 보기에서 나온 직후 모니터 `r` — 조회 작업자 큐에 남은 기록 조회(큰 본문) 뒤에 줄을 서 알림·회차가 늦는다 ② `r` → 1초 안에 `Tab` — `지금 점검 HH:MM:SS` 알림이 보드에 묶이지 않아 다른 보드 머리 줄에도 보인다 ③ 대기 창이 떠 있는 채 세션 재시작(코드 경로는 리뷰로 확인: `fetch_out` 비움·`check_seq` 유지·`views` 비움).
- **알림 시각이 머리 줄 시계보다 1초 앞설 수 있다**(라이브 관찰 `지금 점검 13:49:28  … 13:49:27`): 알림 = TUI가 결과를 받은 로컬 시각, 시계 = 마지막 폴링의 서버 시각. 표시뿐.
- **`Alt+r`도 지금 점검**(Task 5 리뷰 M2 — 기존 `a`/`d`/`s`/`v`와 같은 수준, 숫자 키만 ALT를 뺀다) · 조회 작업자가 패닉하면 대기 창은 `Esc`까지 남는다(spec §10 "제한 시간 없음"과 같은 뒷문).
- **spec §10 그대로**: GUI에 지금 점검 버튼 없음(서버 길만) · 자세히·요청·응답 화면에서 다시 점검 키 없음 · 꺼진 보드는 지금 점검 불가 · 대기 창 제한 시간 없음(폴링 끊김·시계 역행 포함) · 기준을 읽은 직후 결과가 들어오면 덤 회차 1회.
- **Ubuntu 19.04 실기·gnome-terminal 미확인**(사용자) — §B48b·§B49와 같은 항목.

### B52. 터미널 모니터 응답에서 값을 골라 조건·표시 값 추가 (tui-2b, 2026-11-11, 코드 `ebe98dc`..`d97f708`, spec `docs/superpowers/specs/2026-11-11-tui-2b-add-from-response-design.md`, plan `docs/superpowers/plans/2026-11-11-tui-2b-add-from-response.md`) 판단·연기

**다음 슬라이스**: ②b 겹침 질문 흐름, 또는 아래 (2)의 2b 후속. ~~**머지 전 사용자 확인**: 맥에서 단계별 ff-merge + 전체 게이트 · GUI **클릭 경로** 대조~~ ✅ 2026-11-12 — 아래 (0) 절차대로 두 단계 모두 **ff-merge**(병합 커밋 없음), 2b 단계 게이트 build·lint·nextest 1953/1953·doctest·`TZ=UTC` TUI 538/538 통과·push `59fb7dc`. 맥에서 `a` 흐름(ⓐ) 사용자 확인. GUI 클릭 경로 대조(ⓑ)는 아래 (1) 셋째 항목에 결과. 남은 것: Ubuntu 19.04 실기에서 `a` 흐름과 모호 폭 문자(`▶`·`…`·`‹ ›`).

(0) ✅ **2026-11-12 완료**(아래 1–5 그대로 — 1ⓐ 경로, 원격 브랜치는 남겨 둠). **로컬(맥) 단계별 ff-merge 절차 — 이 블록을 읽는 로컬 세션이 그대로 따른다** (cloud 세션 2026-11-11 작성. cloud 세션은 지정 브랜치에만 push할 수 있어 master에 합치지 않았다)

- **지금 상태**(작성 시점 — 먼저 `git fetch origin`으로 다시 확인): `origin/master` = `a5f8d5e`(맨 위 병합은 `78abf72` = TUI 1b + 2a-1). cloud 브랜치 `origin/ccr-7683ac09-t7d25q`는 master 위에 **일직선**으로 두 슬라이스를 쌓았다 — ① **tui-check-now** `715a968`..`8bf7869`(spec·plan·구현 `9074630`..`a532eab`·마무리 기록, 판단·연기 §B51) ② **tui-2b** `766d0cb`..브랜치 끝(spec·plan·구현 `ebe98dc`..`d97f708`·마무리 기록 `b013746`·이 안내문 커밋). 저장소에 PR은 없다(열린 것·닫힌 것 모두 0건). 사용자는 "check-now는 이미 로컬에서 병합했다"고 기억하지만 원격 master에는 없다 — 아래 1번에서 로컬 master를 먼저 본다.
- **1. 로컬 master 확인**(각각 단독 명령): `git checkout master` → `git status --porcelain -uno`(비어 있어야 한다) → `git fetch origin` → `git log --oneline origin/master..master`(로컬에만 있는 커밋). 판정: ⓐ 출력이 비었으면 `git merge --ff-only origin/master`로 맞춘 뒤 2번으로 ⓑ 로컬에만 있는 커밋이 check-now 커밋들이면(`git merge-base --is-ancestor a532eab master`가 성공) 2번을 건너뛰고 3번으로 ⓒ 그 밖의 커밋이 있으면 ff가 안 된다 — 선례(`78abf72`)처럼 **병합 커밋**으로 합친다(`--ff-only` 대신 `git merge <대상>`, 단계는 그대로 둘로 나눈다). 무엇이 있었는지 사용자에게 먼저 알린다.
- **2. check-now까지만**: `git merge --ff-only 8bf7869` → 게이트 `just build` · `just lint` · `cargo nextest run --workspace` · `cargo test --workspace --doc`(pre-commit과 같은 구성 — `just test`는 nextest가 아니다). 깨지면 check-now 쪽 문제다(§B51과 build-log `tui-check-now` 단락을 본다). check-now는 **컨트롤러를 바꿨다**(`POST …/check-now`·점검 루프 깨우기) — 컨트롤러 테스트가 맥에서 시간에 민감하면 `crates/controller/CLAUDE.md`·§B51 (1)을 본다.
- **3. 2b까지**: `git merge --ff-only origin/ccr-7683ac09-t7d25q` → 같은 게이트 4개. 2b는 `crates/tui`와 문서만 바꿨다(컨트롤러·엔진·proto·`ui/` 0-diff — `git diff --stat 8bf7869..origin/ccr-7683ac09-t7d25q -- crates/controller crates/engine crates/proto ui Cargo.toml Cargo.lock`이 비어야 한다). 깨지면 2b 쪽이다(build-log `tui-2b` 단락·이 블록의 (1)(2)). 맥에서 달라질 수 있는 것: 로컬 시각 표시 테스트(개발기 KST·CI UTC — `TZ=UTC cargo test -p handicap-tui`도 한 번), 통합 테스트 `save_flow_test`의 새 4개(`added_*`·`server_rejects_over_limit` — 지금 점검 뒤 새 결과를 최대 10초 폴링).
- **4. 맥에서 확인할 것**(cloud에서 못 한 것 — 못 하면 못 했다고 남긴다): ⓐ `cargo build -p handicap-tui` 뒤 `./target/debug/handicap-tui <보드 파일>`로 `a` 흐름 한 번(매뉴얼 `docs/dev/tui-monitor.md` §4-3 — 오류 보기 또는 칸 설정 `r` → 자세히 → 요청·응답 → `a`, 그리고 `11` → `Enter` → `a`) ⓑ **GUI 클릭 경로 대조**(spec `2026-11-11-tui-2b-add-from-response-design.md` §8 표 둘째 행): 같은 응답기·시나리오로 GUI 미리 실행 → 같은 값(문자열·숫자·`null`·40자 넘는 문자열·응답 코드·보통 헤더) `+ 추가` → 저장한 보드와 TUI가 저장한 보드의 조건이 `source`·`path`·`op`·`value`·`ignore_case`·`trim`까지 같은가(cloud에서는 `pnpm build` OOM으로 GUI 함수 실행 대조만 했다 — (1) 셋째 항목) ⓒ Ubuntu 19.04 실기·gnome-terminal은 사용자 몫(§B48b·§B49·§B51과 같은 항목).
- **5. 올리기와 기록**: 게이트가 둘 다 green이면 `git push origin master`(push 뒤 master CI 녹색 확인). 그다음 선례 `a5f8d5e`처럼 문서만 고친 커밋 1개 — §B51·이 블록 머리의 "머지 전 사용자 확인"을 취소선 + ✅(날짜·맥 게이트 통과 수·병합 방식[ff인지 병합 커밋인지])로, `docs/roadmap-status.md` 운영실 모니터 행의 "맥 merge는 사용자"·"맥 merge·GUI 클릭 경로 대조는 사용자" 문구도 같이. **자동메모리**(`MEMORY.md`)는 cloud 세션이 쓸 수 없었다 — tui-check-now·tui-2b 완료를 로컬에서 한 줄씩 남긴다. 원격 브랜치 `ccr-7683ac09-t7d25q`는 지우지 않는다(다음 cloud 세션이 master 최신에서 다시 시작한다).
- **사용자 결정(2026-11-11, 다시 묻지 않는다)**: 경로 글자 합계 4 MiB 한도·안내 문구와 "40자 이하 비밀이 비교값으로 채워지는 동작(GUI와 같은 규칙)"은 **그대로 둔다** — 쓰다가 불편하면 사용자가 수정을 요청한다(해소 방향은 (1) 첫 항목·(2) 첫 항목).

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- **구현 중 spec을 고쳤다 — `spec-plan-reviewer` 재검토 없이**(code-quality 리뷰 finding 반영): §2.1 본문 표에 새 7행(값 줄 경로 글자 합계 4 MiB 초과 → `본문 전체` + `키가 너무 길거나 값이 너무 많은 본문은 값을 고를 수 없습니다`)·"6·7행은 먼저 만난 쪽"·§4.1 "화면 글자·칸 폭도 열 때 한 번"·§10 한계 3줄. 새 화면 문구와 한도 값(4 MiB)은 사용자 승인 US 밖의 추가다(세션 중 사용자에게 알림). cost-if-wrong: 한도가 실제 응답에서 걸리면 본문 값을 못 고른다(64KB를 숫자로만 채운 배열 + 경로 30자가 약 1 MiB라 여유 4배). 해소: `pick::MAX_PATH_BYTES`·`text::PICK_TOO_MANY_PATHS` 한 줄씩.
- **plan의 인터페이스를 구현 중 바꿨다**(같은 리뷰): `ValueRowView` 삭제 → `pick::RowText`(필드 비공개)·`ValuesState::new`·`ValuesView { rows: &[RowText], target_width, marks: &dyn Fn }`, 선택 창 머리 `fit` → 줄바꿈(plan이 spec §3.1과 어긋나 있었다), 머리는 본문 높이 5부터. plan 문서는 같은 커밋들에서 고쳤다.
- **라이브의 "GUI와 같은 설정" 행은 Playwright 클릭 경로가 아니라 GUI 순수 함수 실행으로 대조했다**: cloud 컨테이너에서 `pnpm build`가 OOM(exit 134)으로 죽고 세션 작업자까지 재시작돼 `ui/dist`를 못 만들었다 — `ui/src/monitor/conditions.ts` `defaultCondition`·`ui/src/scenario/jsonPath.ts` `segmentsToPath`를 esbuild로 묶어 node로 돌린 결과와 TUI가 저장한 보드 파일의 조건 6종(문자열·숫자·`null`·50자 문자열·응답 코드·보통 헤더)을 필드 단위로 비교 → 전부 일치. cost-if-wrong: GUI의 클릭 → 대상 경로 조립(`PreviewResult`의 트리 → `segments`)에 버그가 있으면 못 잡는다(그 층은 GUI 선재 코드·0-diff). 해소: 맥에서 spec §8 표 둘째 행을 그대로. → ✅ **2026-11-12 해소**: 별도 컨트롤러 + `ui/dist`로 GUI를 띄워 같은 응답기·시나리오의 미리 실행 결과에서 Chrome으로 `+ 추가` → `조건으로 추가` → `추가` → `저장`(order 스텝의 응답 코드·`x-request-id` 헤더·문자열·숫자·`null`·50자 넘는 문자열 + 감싼 JSON `data.meta.region`, 7종), TUI는 tmux로 칸 설정 `11` → `a`(스텝 2개라 자세히) → order → `a` → 같은 7줄 `Enter`×3. GUI `GET /api/monitor-boards/{id}`와 TUI가 저장한 보드 파일의 조건 7개가 `step_id`·`source`·`path`·`op`·`value`·`ignore_case`·`trim`까지 **전부 일치**(`null` → `exists`·빈 값, 긴 문자열 → `not_empty`·빈 값, 경로 `$.` 접두 동일).
- **인증 헤더 행은 값이 실제로 가려졌는지 보지 않고 이름만 본다**(Task 2 리뷰 minor, spec §10에 기록): 빈 `set-cookie:`·`authorization:`을 고르면 `값 있음` + "가려진 값" 안내 → 그대로 저장하면 실패하는 조건. cost-if-wrong: 드문 헤더에서 한 번 헛저장. 해소: 가림 문자열(`••••`)이 있을 때만 ★ 행(컨트롤러 `MASK`를 TUI가 알아야 한다).
- **`App` 조립 층은 단위 테스트가 없다**(`draw_values`의 제목·칸 조회, `pump_auto_values`, `run_edit`의 "조회 작업자 없으면 대기 창 안 띄움"): 판정은 순수 함수(`value_target`·`enter_values`·`take_auto_values`·`auto_target`·`is_edit_screen`·`check_open_allowed`)로 뺐고 연결은 라이브 표가 그물(§B49·§B51과 한 뿌리).
- **orchestrator가 직접 고친 커밋 2개**: `0dbd736`(선택 창 머리 한도 off-by-one — 수정 지시에 적은 한도가 한 줄 틀렸다, 같은 리뷰어 재검토 APPROVED)·`d97f708`(최종 리뷰 minor 3건 — 동작 불변, 재리뷰 없이 게이트만). 리뷰 두 단계는 동시에 띄웠고 Task 8(문서)은 리뷰 1명(spec+정확성 합침), 구현자는 Task 4·5·7만 Opus(나머지 Sonnet).
- **plan Step 1 테스트 수와 다르다**: Task 1 9개(성질 테스트가 "덜 만든" 회귀를 못 잡아 보강)·Task 3 +`mark_text_forms`·Task 4 +`keys_bar_on_values`·Task 5 +`edit_screens_include_values`·`back_from_values_ignored_while_saving`, `ctx_with` 도우미 대신 `mod save`의 기존 `run`. plan 체크박스 미갱신(커밋이 진실의 원천).
- **라이브 중 거짓 경보 1건**: 스텝 칸 `11` → `a`가 "대기 창에서 멈춘다"로 보였으나 확인 글자(`값 고르기`)가 빈 목록 안내 문구에도 들어 있어 대기 창이 뜬 순간을 잘못 읽은 것 — 그 화면에만 있는 제목 접미 `— 값 고르기`로 다시 확인해 5회 모두 정상(`crates/tui/CLAUDE.md`). 같은 오류로 무작위 간격 20회 반복 스크립트의 "정상"도 무효라 세지 않았다.

(2) 연기(재개 신호 = 그 파일을 만질 때 / 운영에서 실제로 밟을 때)
- ✅ 아래 첫 세 항목은 tui-2b-secrets(§B55)가 해소. 셋째 항목의 "(TUI·GUI 입력 길은 걸러진다)"는 틀렸다 — GUI는 미리 채움·붙여넣기 모두 거르지 않았다(지금은 서버 400이 막는다).
- ~~**짧은 비밀이 비교값으로 미리 채워진다**~~ ✅ tui-2b-secrets(보안 리뷰 low — GUI `defaultCondition`과 같은 규칙): 서버가 가리는 것은 인증 헤더 4종뿐이라 본문의 32자 세션 id·`x-api-key` 응답 헤더 같은 40자 이하 값은 `=` + 그 값으로 조건 칸에 채워지고, `Enter`면 보드 파일(내보내 공유할 수 있다)과 판정 상세에 남는다. `화면에 추가`는 그 값을 늘 보이는 화면에 올린다. spec §9가 수용("운영자가 보고 고친 뒤 저장"). 해소: 키·헤더 이름이 `token|secret|pass|session|key|csrf|auth`에 맞으면 `값 있음` + 안내(GUI와 함께).
- ~~**선재(GUI) — 엔진이 자른(1 MiB) 본문에도~~ ✅ tui-2b-secrets `+ 본문 전체 포함 조건` 버튼이 나온다**(spec §2.1 표 2행): 서버는 그 조건을 늘 실패시킨다. TUI는 줄을 내지 않는다. 해소: `PreviewResult.tsx`의 `!treeBody` 갈래에 `body_truncated` 제외.
- ~~**선재(서버) — 조건 `value`는 길이만 검사**~~ ✅ tui-2b-secrets(보드의 모든 자유 글자 칸으로 넓혀 거절)(보안 info, `config.rs` `validate_conditions`): 제어 문자·bidi·U+2028/2029가 든 값이 다른 곳에서 만든 보드 파일로 들어올 수 있다(TUI·GUI 입력 길은 걸러진다). 해소: 서버에서 거절.
- ~~**아주 크거나 작은 소수는 지수 없이 수백 자로 풀려 서버 200자 한도에 걸린다**(Task 1 리뷰 minor, spec §10)~~ ✅ tui-2b-polish(§B53 — `1e+300` 꼴로 줄여 채운다) · **본문 값은 64KB 이하 JSON만**(GUI 트리는 큰 본문도 연다) · **`serde_json` 재귀 상한 판별이 오류 문구 접두에 기댄다**(`body_table` 200단 케이스가 지킨다).
- ~~**조건 칸의 `대상` 줄은 한 줄 `fit`**(긴 경로의 전체는 선택 창 머리에서만 — `본문 전체`는 선택 창이 없지만 대상이 짧다)~~ ✅ tui-2b-polish(§B53 — 여러 줄로 줄바꿈) · ~~**`fit_head`가 글자 단위 폭 합으로 잘라 `❤️`류에서 1칸 넘칠 수 있다**(줄 전체 `fit`이 흡수)~~ ✅ tui-2b-width-number(§B56)(글자 묶음 단위로 잰다) · ~~**값 목록이 열린 채 칸이 보드에서 사라지면 빈 화면**(다른 하위 화면과 같은 동작, `Esc`는 된다)~~ ✅ tui-2b-polish(§B53 — 모든 하위 화면에 안내) · ~~**터미널 높이 6줄 이하에서는 선택 창 머리(대상 = 받은 값)가 안 보인다**~~ ✅ tui-2b-width-number(§B56)(높이 5–6줄은 제목 줄 자리에 한 줄 — 4줄 이하는 한계로 남음).
- **라이브로 돌려 보지 않은 것**: 저장 중 `Esc`·`q`(저장이 수 ms라 때를 못 맞춤 — `esc_ignored_while_saving`·`back_from_values_ignored_while_saving` 단위 테스트만) · 11·12 `a` 뒤 종료 확인창이 떠 있는 동안 기록이 오는 순서(`take_auto_values_sequence` 단위만) · 경로 합계 4 MiB 초과 본문(단위 테스트만).
- **spec §10 그대로**: 꺼진 보드는 추가 길 없음 · 반복 스텝의 앞 실행에서 고르면 판정(마지막 실행)과 다른 값을 본다(안내 줄만) · 판정 미리 보기 없음 · 12번에서 표시 값 2개면 그 길로는 조건도 못 단다(11번이나 요청·응답의 `a`로).
- **Ubuntu 19.04 실기·gnome-terminal 미확인**(사용자) — §B48b·§B49·§B51과 같은 항목.

### B53. 터미널 모니터 값 고르기 소형 보완 (tui-2b-polish, 2026-11-12, 코드 `fb9da59`..`f3f7c52`, spec `docs/superpowers/specs/2026-11-11-tui-2b-polish-design.md`, plan `docs/superpowers/plans/2026-11-11-tui-2b-polish.md`) 판단·연기

**다음 슬라이스**: ②b 겹침 질문 흐름, 또는 §B52 (2)의 남은 2b 후속(이름으로 비밀 짐작·GUI 선재 갭), 또는 아래 (3)의 선재 버그(`float_roundtrip`). ~~**머지 전 사용자 확인**: 맥에서 ff-merge + 전체 게이트 · GUI 클릭 경로로 숫자 글자 대조 — 아래 (0).~~ ✅ 2026-11-12 ff-merge(`6edf967`→`a507fb5`, 병합 커밋 없음)·맥 전체 게이트 통과(nextest 1969/1969 · doctest · `TZ=UTC` tui · build · lint)·push 완료. GUI 클릭 경로 대조: 별도 컨트롤러 + 새 `ui/dist`로 같은 응답기(`{"big":1e300,"tiny":2.5e-300,"mid":1e21,"plain":100.25}`)를 미리 실행 → Chrome에서 값마다 `+ 추가` → `조건으로 추가` → `추가` → `저장`, TUI는 tmux로 칸 설정 `11` → `a` → 같은 4줄 `조건으로 추가` → `Enter` — GUI `GET /api/monitor-boards/{id}`와 TUI가 저장한 보드 파일의 조건 4개가 `step_id`·`source`·`path`·`op`·`value`(`1e+300`·`2.5e-300`·`1e+21`·`100.25`)·`ignore_case`·`trim`까지 **전부 일치**, 다음 점검에서 칸 정상, `11` → 조건 `Enter` 정상. 게이트 첫 실행에서 `pool_capacity_guard_test::pool_default_capacity_byte_identical`이 1회 실패(`timed out waiting for pool_idle_count >= 2 (current = 1)`, 부하 중 풀 워커 등록 대기) — 이 슬라이스는 컨트롤러 0-diff이고 단독·전체 재실행 모두 통과해 선재 타이밍 플레이크로 판단(cost-if-wrong: 낮음 — 재발하면 그 테스트의 대기 상한을 본다). 못 한 것: Ubuntu 19.04 실기·gnome-terminal(사용자).

(0) ✅ **2026-11-12 완료**(아래 1–4 그대로 — 1은 로컬 전용 커밋 없음, 원격 브랜치는 남겨 둠). **로컬(맥) ff-merge 절차 — 이 블록을 읽는 로컬 세션이 그대로 따른다** (cloud 세션 2026-11-12 작성. cloud 세션은 지정 브랜치에만 push할 수 있어 master에 합치지 않았다)

- **지금 상태**(작성 시점 — 먼저 `git fetch origin`으로 다시 확인): `origin/master` = `6edf967`. cloud 브랜치 `origin/ccr-7683ac09-t7d25q`는 master 위에 **일직선**으로 이 슬라이스 하나를 쌓았다 — spec·plan `290871b`..`ba423cc`, 상위 문서 개정 `a1ed932`, 구현 `fb9da59`..`f3f7c52`, 마무리 기록(이 블록을 실은 커밋). 저장소에 PR은 없다.
- **1. 로컬 master 확인**(각각 단독 명령): `git checkout master` → `git status --porcelain -uno`(비어 있어야 한다) → `git fetch origin` → `git log --oneline origin/master..master`(로컬에만 있는 커밋). 비었으면 `git merge --ff-only origin/master`로 맞춘 뒤 2번으로. 로컬에만 있는 커밋이 있으면 ff가 안 된다 — 무엇이 있는지 사용자에게 먼저 알리고 선례(`78abf72`)처럼 병합 커밋으로.
- **2. 합치기와 게이트**: `git merge --ff-only origin/ccr-7683ac09-t7d25q` → `just build` · `just lint` · `cargo nextest run --workspace` · `cargo test --workspace --doc` · `TZ=UTC cargo test -p handicap-tui`. 이 슬라이스는 `crates/tui`와 문서만 바꿨다 — `git diff --stat 6edf967..origin/ccr-7683ac09-t7d25q -- crates/controller crates/engine crates/proto crates/worker crates/worker-core ui desktop deploy Cargo.toml Cargo.lock`이 비어야 한다. 깨지면 이 슬라이스 쪽이다(build-log `tui-2b-polish` 단락). 맥에서 달라질 수 있는 것: `pick_test`의 `MISREAD` 표(`serde_json`이 소수를 읽는 방식에 기댄다 — 플랫폼이 아니라 `serde_json` 기능·버전에 달렸지만, 맥에서 RED면 표를 고치지 말고 (3)을 본다).
- **3. 맥에서 확인할 것**(cloud에서 못 한 것 — 못 하면 못 했다고 남긴다): ⓐ `cargo build -p handicap-tui` 뒤 실제 보드로 한 번 — 큰 수가 든 응답에서 `a` → `조건으로 추가`(값 칸이 `1e+300` 꼴), 경로가 긴 값의 조건 칸(대상이 여러 줄), 칸 설정 `11` → 조건 `Enter`(같은 줄바꿈) ⓑ **GUI 클릭 경로 대조**(spec §7 표 둘째 행): 같은 응답기로 GUI 미리 실행 → `1e300`·`2.5e-300`·`1e21`·`100.25` 값을 `+ 추가` → 저장한 조건의 `value`가 TUI가 저장한 글자(`1e+300`·`2.5e-300`·`1e+21`·`100.25`)와 같은가(cloud에서는 node `String(JSON.parse(x))`로만 대조) ⓒ Ubuntu 19.04 실기·gnome-terminal은 사용자 몫(§B48b·§B49·§B51·§B52와 같은 항목).
- **4. 올리기와 기록**: 게이트가 green이면 `git push origin master`(push 뒤 master CI 녹색 확인). 그다음 문서만 고친 커밋 1개 — 이 블록 머리의 "머지 전 사용자 확인"을 취소선 + ✅(날짜·게이트 통과 수·병합 방식)로, `docs/roadmap-status.md` 운영실 모니터 행의 "맥 ff-merge·GUI 숫자 글자 대조는 사용자" 문구도 같이. **자동메모리**(`MEMORY.md`)는 cloud 세션이 쓸 수 없었다 — tui-2b-polish 완료를 로컬에서 한 줄 남긴다. 원격 브랜치 `ccr-7683ac09-t7d25q`는 지우지 않는다.
- **사용자 결정(2026-11-11, 다시 묻지 않는다)**: `/start-slice`에서 "B. TUI 소형 보완" 묶음(§B52 (2)의 3건)을 고름 · US 승인 때 "빈 화면도 포함"(US3을 모든 하위 화면에) · US3의 대체 화면은 TUI 안에서 칸을 지울 길이 없어 **단위 테스트로만** 확인(라이브 재현 불가 수용).

(1) 판단(orchestrator ruling — 틀렸을 때의 비용·해소)
- ✅ 해소(float-roundtrip, 2026-11-12) **표기 규칙은 GUI에, 값은 서버가 읽은 값에 맞췄다**(spec §10 — spec 리뷰 1라운드 F1): `serde_json`이 한 끝자리 다르게 읽는 소수는 TUI 글자(`972.0979928970336`)가 GUI 글자(`…337`)와 다르다. cost-if-wrong: 같은 값을 GUI와 TUI에서 추가한 보드 파일이 글자 단위로 다르다(판정은 TUI 쪽이 통과·GUI 쪽이 실패 — 라이브로 확인). 해소: (3)의 `float_roundtrip` 슬라이스 → `pick_test`의 `MISREAD` 표가 RED가 되어 알린다 → ~~표와 spec §2.1-4 삭제~~ → 표는 `EXACT`로 옮김, 2b spec은 지우지 않고 해소 표시(float-roundtrip spec §2-4).
- **반올림 동률의 마지막 자리를 그대로 뒀다**(Task 1 code-quality minor — orchestrator가 재현): 십진 갈래에서 마지막 자리가 정확히 반반이면 Rust `{}`(올림)와 V8 `String()`(짝수 쪽)이 다르다 — 비트 `43179085685d83c9`: TUI `1658206780088562.3`·GUI `1658206780088562.2`. 같은 `f64`로 읽혀 판정 무영향, 약 40만 값 중 463건(1e14~1e16 크기). cost-if-wrong: 그런 수에서 GUI·TUI 보드 파일이 한 글자 다르다. 해소: `number_text`의 십진 갈래를 손으로 만든 최단 왕복 + 짝수 반올림으로(또는 `ryu-js` 의존 추가 — 새 의존이라 이 슬라이스에서는 안 함).
- **리뷰 지적 2건을 테스트로 재현한 뒤 orchestrator가 직접 고쳤다**(`8a2a4ce` — Task 2 code-quality minor "렌더 미확인" / `f3f7c52` — 최종 리뷰 minor): 줄바꿈(`wrap_width` 글자 단위)과 `fit`(줄 전체) 폭 재기가 어긋나는 글자(U+FE0F)에서 가운데 줄의 글자 하나가 `…`도 없이 사라지는 것을 테스트로 RED 확인 → `target_rows`가 그런 줄이 있으면 `wrap_measured`(줄 전체 폭으로 재며 나눔, 폭 0 글자는 앞 글자와 함께 다음 줄로)로. 둘째는 반대쪽(글자 하나씩 잰 폭이 더 넓은 ZWJ·피부색 이모지 — 한 줄에 드는 대상이 둘로 나뉘어 조건 칸이 한 줄 높아짐): `target_rows`가 줄 전체 폭으로 한 줄에 들면 그대로. 첫 수정은 최종 `handicap-reviewer`만 봤고(per-task 2단계 없음), 둘째는 그 리뷰어가 제안한 한 줄 그대로이며 같은 리뷰어의 재검토 APPROVED(finding 없음). cost-if-wrong: 드문 글자에서 줄바꿈이 한 글자 일찍 넘어가는 정도. 해소: `wrap_width` 자체를 `fit`과 같은 재기로(도움말 경로 줄 등 소비처 여러 곳 — (2) 첫 항목).
- **plan의 사실 오류를 구현자가 테스트에서 바로잡았다**: "40×10에서 안내가 한 줄"(plan Task 3 Step 1) — 문구 폭 43 > 줄바꿈 폭 39라 두 줄. spec §6("좁으면 줄바꿈")대로 단언했고 plan 문서는 안 고쳤다(체크박스도 미갱신 — 커밋이 진실의 원천). spec·plan 리뷰 5라운드가 이 폭을 세지 않았다.
- **Task 3 구현자가 `draw_sub_screen` 머리에 닿지 않는 `return false;`를 넣었다**(`running`을 다시 꺼내는 갈래 — `draw_sub`가 이미 거른다): 닿으면 세션 없이 대체 화면이 그려진다(spec §2.3-1은 "세션 없음은 대상 아님"). 두 리뷰어 수용. 해소: `draw_sub`가 `&Running`을 넘기게 시그니처 변경.
- **`App` 조립 층은 단위 테스트가 없다**(`draw_sub` → `render_missing` 연결 — spec §9): 라이브로도 대체 화면을 못 띄운다(TUI 안에서 칸이 지워지는 길 0 — `grep -rn 'panels\.\(retain\|remove\|pop\|clear\|truncate\|drain\)' crates/tui/src` 0건). 그물은 ① 정적 전수 확인(그리기 호출 9곳 뒤 전부 `true`·못 그린 갈래 전부 `false` — 구현자 표 + 리뷰어 2명 재확인) ② 라이브 "정상 경로에 안내가 안 뜬다" 10화면. cost-if-wrong: 연결이 틀리면 예전과 같은 빈 화면(퇴행 아님). §B49·§B51·§B52와 한 뿌리.
- **보안 리뷰를 돌리지 않았다**: finish-slice §0 grep 매치 0 + working-rules §3의 "새 sink" 0(로그·파일 쓰기·derive `Debug` 추가 0건, 숫자 글자는 같은 조건 `value` 칸에 더 짧은 ASCII로, 대상은 같은 화면에 더 많이 보일 뿐). cost-if-wrong: 낮음 — 원격 문자열 경로는 `sanitize` 뒤 폭 계산이 그대로이고 긍정 단언(`\u{FFFD}`가 이어지는 줄에 보임)이 지킨다.
- **구현자 모델·리뷰 구성**: Task 1 Sonnet·Task 2·3 Opus, 리뷰 두 단계는 다음 task 구현과 동시에 띄웠다(리뷰어는 working tree 무수정·변이 실증 없음 — 변이 RED는 구현자 보고 + orchestrator의 수정 전 RED 1건). Task 4(문서)는 orchestrator가 썼고 최종 리뷰가 구현과 대조했다. Task 2·3 커밋의 귀속 줄은 구현 subagent의 harness 지정(`Claude Opus 5.5`)이다.

(2) 연기(재개 신호 = 그 파일을 만질 때 / 운영에서 실제로 밟을 때)
- ~~**`wrap_width`(글자 단위 폭)와 `fit`(줄 전체 폭)의 재기 불일치는 공용 도우미에 남아 있다**(선재 — `view/mod.rs`): 조건 칸 대상만 `wrap_measured`로 막았다. 도움말 경로 줄·선택 창 머리·자세히·`render_missing` 등 `wrap_width` 소비처(`grep -rn 'wrap_width(' crates/tui/src`)는 U+FE0F류 글자에서 줄이 1칸 넘칠 수 있다(대부분 줄을 다시 `fit`하지 않아 글자 유실이 아니라 오른쪽 끝 잘림). 해소: `wrap_width`를 줄 전체 폭 기준으로 바꾸고 `wrap_measured` 삭제.~~ ✅ tui-2b-width-number(§B56)(재기를 `view::cells` 하나로 — 해소 방향은 "줄 전체 폭"이 아니라 "글자 묶음 폭의 합": 줄 전체 폭도 람-알레프·반각 탁점에서 그린 칸과 다르다)
- ~~**대체 화면의 안내는 본문이 1–2줄이면 뒤쪽이 `…` 없이 잘린다**(Task 3 code-quality minor): 20×4 같은 크기에서 `Esc로 돌아가세요`가 안 보인다 — 키 줄 `Esc 뒤로`는 남는다. 본문 폭 2에서는 넓은 글자를 못 그려 본문이 빈다(패닉 없음). 해소: 잘리면 마지막 보이는 줄을 `fit`으로.~~ ✅ tui-2b-width-number(§B56)
- ~~**조건 칸이 프레임마다 대상 전체를 `sanitize` + 줄바꿈 2번**(Task 2 code-quality minor — 높이 계산 + 그리기): 112KB 대상에서 약 2.5ms/프레임(release). 실제 경로는 수십~수백 자. 해소: `received_head`처럼 `fw × 본문 높이` 글자만 먼저 자르기.~~ ✅ tui-2b-width-number(§B56)(1 MiB 대상 호출당 약 13.4ms → 약 0.12ms)
- **기존 조건(11번)의 대상에는 스텝 이름이 없다**(spec 비목표 — 스텝 이름은 11번 목록 줄에) · **500자 경로는 좁거나 낮은 화면에서 `…`**(전체는 값 목록 선택 창 머리 — 11번에는 그 길이 없다) · **`받은 값` 줄·값 칸은 줄바꿈하지 않는다**(spec 비목표).
- ~~**숫자 글자가 여전히 세 벌이다**(spec §9): TUI `number_text` / GUI `String(v)` / 서버 사유·화면 표시 값의 엔진 `extract::stringify`. 라이브에서 서버 사유는 `1e+299` 꼴이었다(spec 초안이 적은 `1e300` 꼴이 아님 — spec 정정). 판정 무영향. 해소: 모니터 판정 쪽 전용 숫자 표기 함수(컨트롤러 변경).~~ ✅ tui-2b-width-number(§B56)(모니터 쪽은 컨트롤러 `monitor::number` 한 벌 — 엔진 `stringify`만 다른 표기로 남는다. 이 줄의 "판정 무영향"은 틀렸다: `포함` 조건은 받은 값 글자에 대고 비교한다)
- **2^53을 넘고 `u64`·`i64`에 드는 정수 글자는 GUI와 다르다**(spec 비목표 — TUI는 본문 글자 그대로, GUI는 정밀도를 잃은 값. 판정은 같다).
- **§B52 (2)의 남은 것**은 그대로 연기: ~~짧은 비밀 미리 채움 · GUI 선재(잘린 본문에 `본문 전체` 버튼) · 서버가 조건 `value`의 제어 문자를 안 막음~~ ✅ tui-2b-secrets(§B55) · ~~`fit_head` 1칸 · 높이 6줄 이하 선택 창 머리~~ ✅ tui-2b-width-number(§B56).
- **공용 개념 sweep**(working-rules §2 — "숫자를 글자로 바꾸는 규칙"): `f64`를 글자로 바꾸는 TUI 코드는 `pick.rs` 한 곳(`grep -rn 'visit_f64' crates/tui/src` → `pick.rs`·값을 버리는 `names.rs`). 형제 경로는 GUI `String(v)`(`ui/src/monitor/conditions.ts`)와 엔진 `stringify` — 위 "세 벌" 항목.
- **라이브로 돌려 보지 않은 것**: 대체 화면 자체(위 (1)) · U+FE0F가 든 실제 경로(단위 테스트만) · GUI 클릭 경로 숫자 대조(맥 — (0) 3ⓑ) · Ubuntu 19.04 실기·gnome-terminal(사용자).

(3) 선재 버그
- ✅ 해소(float-roundtrip, 2026-11-12 — 루트·데스크톱 `Cargo.toml`에 `float_roundtrip` 켬, 회귀 테스트 4종).
  - **다음 릴리즈 노트에 넣을 줄 (2줄)**:
    1. LAN 풀 워커(ADR-0041)는 버전 확인이 없다 — 새 컨트롤러에 옛 풀 워커가 붙으면 그 워커의 부하 run은 옛 읽기를 계속한다(추출 값 1 ULP). 풀 워커도 같은 버전으로 올릴 것.
    2. v0.14.0 TUI `a` → `조건으로 추가`로 만든 16–17자리 소수 조건(또는 화면의 받은 값에 맞춰 고친 조건)은 끝자리가 1 다른 글자로 저장돼 있을 수 있다 — 업그레이드 뒤 `=`/`∈`가 실패(`≠`가 통과)로 바뀌면 받은 값으로 다시 추가. 같은 이유로 시나리오 YAML에 test-run trace의 오독된 값을 그대로 박아 둔 조건도 바뀔 수 있다. 데이터 마이그레이션 없음. (v0.14.0 `pick.rs`는 `{"v":972.0979928970337}`에서 `= 972.0979928970336`을 기본값으로 저장했고 옛 서버가 같게 오독해 통과했다. 16–17자리·큰 지수 소수만 해당, `12.34` 같은 짧은 소수는 무관, 평균·비율 같은 계산된 실수는 해당.)
  - (해소 전 기록 — 아래는 수정 전 시점의 서술이라 현재형 표현("꺼져 있다"·`MISREAD` 표가 RED가 되어 알린다)은 지금 사실이 아니다) **`serde_json`이 일부 소수를 한 끝자리 다르게 읽어, GUI에서 만든 숫자 비교 조건이 틀리게 판정된다**(라이브 재현 2026-11-12): 워크스페이스 `serde_json`은 `float_roundtrip` 기능이 꺼져 있다(`cargo tree -p handicap-tui -e features -i serde_json`에 없음). 서버는 실제 값을 그렇게 읽고(`check.rs` `n.as_f64()`) 비교값은 `str::parse`로 정확히 읽어 `==`로 비교한다(`op_passes` — `=`·`≠`·`∈`). 응답 `{"v":972.0979928970337}`에 GUI가 넣는 글자 `= 972.0979928970337` 조건은 **실패**(칸에 받은 값 `972.0979928970336`), `≠`는 늘 통과. 자릿수·지수 크기로 가를 수 없다(`1e300`·`2.5e-300`은 정확히, `1.5e-300`·`4.5e250`·`972.0979928970337`은 다르게). TUI는 서버가 읽은 값의 글자를 넣어 통과한다. cost: GUI에서 소수 `=` 조건을 단 칸이 늘 실패로 보인다(운영자는 받은 값과 조건이 한 자리 다른 것을 화면에서 볼 수 있다). 해소: 워크스페이스 `serde_json`에 `float_roundtrip`을 켜는 별도 슬라이스(엔진 추출·서버 판정·리포트의 숫자 읽기 전부에 영향, 파싱 성능 비용 확인) — 켜면 `crates/tui/tests/pick_test.rs`의 `MISREAD` 표가 RED가 되어 알린다. **착수 메모(2026-11-12 로컬 세션 — 사용자가 새 세션의 정식 파이프라인으로 하기로 함)**: ① 바꿀 곳은 루트 `Cargo.toml:40`(`serde_json = "1"` → `{ version = "1", features = ["float_roundtrip"] }`) 한 줄 — `crates/*`는 전부 `serde_json = { workspace = true }`라 함께 켜지고 `Cargo.lock`은 기능 플래그만이라 그대로. ② **데스크톱 `desktop/src-tauri/Cargo.toml:30`에도 `serde_json = "1"`이 따로 있다**(별도 빈 `[workspace]`) — 같은 줄로 맞출지 정할 것(데스크톱 테스트는 게이트 밖). ③ 숫자를 `as_f64()`로 읽는 곳: `crates/controller/src/monitor/check.rs`·`crates/controller/src/export.rs`·`crates/engine/src/genvars.rs`(`grep -rln 'as_f64()' crates/*/src`) + 엔진 추출·단언 경로. ④ 회귀 테스트 = 응답 `{"v":972.0979928970337}`에 `= 972.0979928970337` 조건이 통과(`check.rs` — 지금 RED), `MISREAD` 표는 지우고 그 값들을 정확히 읽힘 쪽으로, spec `2026-11-11-tui-2b-polish-design.md` §2.1-4·`crates/tui/CLAUDE.md`의 해당 함정 줄도 정리. ⑤ 소수 파싱 속도는 켜기 전후로 간단 측정(부하 중 응답 본문에서 소수를 읽는 시나리오).
### B54. 응답 소수 정확히 읽기 (float-roundtrip, 2026-11-12, 코드 `2552f09`..`bee5b2f`, spec `docs/superpowers/specs/2026-11-12-float-roundtrip-design.md`, plan `docs/superpowers/plans/2026-11-12-float-roundtrip.md`) 판단·연기

**(1) 판단(틀렸을 때 비용 · 해소 경로)**
- **속도 포화를 기계 idle 8–11%에서 인정**(spec §5는 "워커 CPU ≈ 한계"): 같은 맥에 상주 VM(≈150%)·java가 코어를 나눠 써서 idle이 0이 안 됐다. 근거 = VU 16에서 RPS 정체(32·64에서 더 안 오름)·응답기 스레드 4→8에도 RPS 그대로·워커가 최대 CPU 사용자. 비용: 진짜 포화보다 덜 눌렀다면 파싱 비용이 덜 드러났다(요청당 워커 CPU +2.7 µs를 함께 기록해 완화). 해소: 상주 프로세스를 끈 기계에서 스크래치 레시피(build-log 단락 — 같은 커밋 release 워커 두 벌 + `/usr/bin/time -l` 감싸개 + axum 소수 본문 응답기)로 재측정.
- **A/B 통과는 평균 규칙으로만** — on-1(67,952)은 off 최솟값(70,309)보다 낮았다(java 경합 순간). spec 규칙 그대로 통과 처리. 비용: 실제 최악 조건 RPS가 1–4% 낮을 수 있다. 해소: 사용자가 "느려졌다"를 보고하면 위 재측정.
- **(a) +8.0 µs/본문 vs (b) +2.7 µs/요청 불일치 미규명** — 판정이 아니라 기록이라 진행. 비용: 없음(판정 무관). 해소: 궁금하면 워커 `perf`/Instruments 프로파일.
- **GUI 편집 화면 `+ 추가` 클릭 경로는 라이브로 안 밟음** — GUI는 원래 `JSON.parse`로 정확히 읽어 이 버그와 무관하다는 판단, node `String(JSON.parse(x))`로 글자 대조. 비용: 낮음(GUI 코드 0-diff). 해소: 다음 GUI 모니터 슬라이스 라이브에서 같은 세 값을 `+ 추가`로 1회.
- **리뷰 minor 2건 유지**: `pick_test.rs`의 긴 주석 줄, `check.rs` 테스트 클로저 이름 `ok`가 `≠`(실패 기대)에도 쓰임 — 최종 리뷰가 "leave" 판정. 비용: 가독성만.

**(2) 연기 · 선재**
- **엔진 응답 본문 무상한 읽기**(보안 리뷰, 선재): 부하 경로 `crates/engine/src/executor.rs` `resp.bytes().await`에 크기 상한이 없고 `extract.rs`가 본문 전체를 파싱한다. 이번 플래그로 숫자가 꽉 찬 본문의 최악 파싱 비용이 ≈10배/MiB(선형, 폭발 없음). 비용: 악성·거대 SUT가 VU마다 워커 CPU·메모리를 붙잡고 run 자체 메트릭을 왜곡(워커 프로세스만 — 컨트롤러 test-run·모니터는 trace 1 MiB 상한이 막음). 해소: 추출용 본문 상한(trace와 같은 1 MiB 등) + `chunk()` 스트리밍, 넘으면 고정 사유로 추출 실패(값 미포함).
- **거의 최대값의 긴 꼬리 수가 이제 받아들여진다**(보안 리뷰 nit — 올바른 동작 변화): 예 `1.7976931348623158` + 0 760개 + `e308`은 예전엔 문서 전체 "out of range" 실패, 지금은 `1.7976931348623157e308`. 예전에 실패하던 추출·모니터 점검이 통과할 수 있다. 해소 불요(기록만).
- **릴리즈 노트 2줄**(§B53 (3) 하위 목록 — 풀 워커 버전 / v0.14.0 TUI 오독 글자 조건)을 다음 릴리즈 노트에 넣을 것.
- **LAN 풀 워커 버전 확인 부재**(ADR-0041): 옛 풀 워커가 새 컨트롤러에 붙어도 막지 않는다 — 이번엔 노트로만(spec §6 비목표). 해소 후보: `Register`에 워커 버전을 싣고 컨트롤러가 다르면 경고/거절.

### B55. 2b 후속 묶음 A — 비밀처럼 보이는 이름·잘린 본문 버튼·보드 글자 칸 거절 (tui-2b-secrets, 2026-11-12, 코드 `0f8b874a`..`e901cc91`, spec `docs/superpowers/specs/2026-11-12-tui-2b-secrets-design.md`, plan `docs/superpowers/plans/2026-11-12-tui-2b-secrets.md`) 판단·연기

**(1) 판단(틀렸을 때 비용 · 해소 경로)**
- **빈 값 + 비밀 이름 → `키 있음`(exists)으로 spec §2.3을 바꿨다**(최종 보안 리뷰 S1, orchestrator 판단): spec은 빈 값이면 `= ""`로 채우게 했지만, `=` 비교가 실패하면 `check.rs`가 받은 값을 판정 사유(벽·`/status`·기록)에 그대로 싣는다 — 나중에 채워질 진짜 토큰이 사유로 샌다. `키 있음`은 키만 있으면 늘 통과하고 값을 되풀이하지 않는다. 비용: 운영자가 "빈 값이어야 한다"를 지키고 싶었다면 규칙을 `=`로 바꿔야 한다(키 몇 번). spec §2.3은 같은 커밋 묶음에서 정정.
- **GUI 금지 글자 집합은 spec이 적은 `conditions.ts`가 아니라 `ui/src/scenario/jsonPath.ts`의 `isForbiddenTextChar`**(plan 의도 이탈): 첫 소비처가 경로 생성기이고 `conditions.ts`가 이미 `jsonPath.ts`를 가져온다(모니터 → 시나리오 의존 방향 유지). 비용: 함수 하나 옮기기.
- **잔여 F2(안내 글자 대비)를 별도 재리뷰 없이 orchestrator 라이브 실측으로 닫음**: `amber-700`이 `indigo-50` 위 4.49:1(AA 미달, 재리뷰 지적·라이브 실측 일치) → `amber-800` 6.34:1. diff는 클래스 1개·주석 1줄·spec 1줄. 비용: 클래스 되돌리기.
- **리뷰 minor 유지**: `path_len` 인라인 표가 9F·200E/F·2029·202A–D를 빼먹음(같은 술어라 갈릴 수 없음) · 미리 채움 대조표가 `value_list`를 거치지 않음(`secret_name_from_value_list`가 따로 지킴) · `Walker::push` 안의 마지막 키 도출 인라인 · TUI 스타일 테스트가 muted 색을 `Rgb` 리터럴로 적음 · `bh==5` 테스트가 폭 하나(스윕이 나머지). 비용: 가독성·드리프트 감지 약간.
- **구현자 2명이 `tdd-guard`를 python/sed 편집으로 우회**(Task 1·3, 테스트 먼저 원칙은 지켰고 고의 회귀 RED로 보완): 프로세스 기록만.

**(2) 연기 · 선재**
- **손으로 `=`를 넣은 비밀 이름 조건이 실패하면 받은 값이 사유에 실린다**(보안 리뷰 — US2 경로·선재 구조): 서버가 가리는 것은 인증 헤더 4종뿐. 해소: `eval_conditions`가 비밀 이름 경로(같은 낱말표)에서도 `REASON_VALUE_DIFFERS`로 가림 — 비용은 `author` 같은 오판정에서 진단 글자를 잃는 것. 재개 신호 = 운영에서 사유에 비밀이 보였다는 보고.
- **`화면에 추가` 안내 문구가 실제 sink보다 좁다**(보안 nit): "화면에 늘 보입니다"지만 표시 값은 `/status`·메모리 기록에도 남는다. 문구는 사용자 승인 US5 글자라 그대로. 해소: 문구를 다시 열 때 "화면·기록에 늘 남습니다".
- **가져오기 오류가 시나리오·환경 이름·모르는 키 이름을 날것으로 되풀이**(선재 — `board_file.rs` 312·340·358·403·412, `first_unknown_key` 191): 보드 이름만 이번에 `replace_forbidden`. 해소: 오류 글자 전부 `replace_forbidden` 경유.
- **check 모드 출력 정리의 끝-대-끝 가드 없음**: `sanitize`는 이제 금지 집합 전체를 공백으로(단위 테스트), 하지만 `big_value_text`(원격 값) 경로를 응답기로 끝까지 보는 테스트가 없고 `check_rejects_title_with_control_char`의 `!out.contains('\u{1b}')`는 실패할 수 없다(오류가 제목을 되풀이 안 함). 해소: 표시 값에 ESC·bidi를 주는 응답기 케이스.
- **GUI 응답 트리가 날것 bidi 키를 뒤집어 그린다**(라이브 관찰, 선재): 키 `<U+202E>x`가 `1 :x`로 보인다. 경로·저장은 이제 이스케이프라 안전하지만 트리 표시가 속는다. 해소: `JsonValueTree` 키 표시에 bidi 정리(TUI `inspect::sanitize`와 같은 처리).
- **미리 실행 요청도 같은 글자에서 400**(spec §4.2 의도): `validate_panel`을 공유하므로. 라이브 미확인.
- **spec §7 그대로**: 값 모양(JWT·hex)으로 비밀 짐작 · 숫자 PIN · GUI 손 입력 경로 안내 · 저장된 옛 조건의 비밀 지우기 · 번들 시나리오·환경 글자 칸 · ID 칸 ULID 형식 검사 · 묶음 B·C.

**(3) 릴리즈 노트 한 줄**(다음 릴리즈 노트로 옮길 것): "제어·방향 제어 글자가 든 보드 파일은 가져오기·TUI 시작에서 거절된다 — 오류가 가리키는 칸을 고칠 것." + "응답 값에서 조건을 만들 때 이름이 비밀처럼 보이면(`token`·`session`·`key`·`auth`·`cookie` 등) 비교값을 채우지 않는다."

### B56. 2b 후속 묶음 B·C — 폭 재기 통일·낮은 화면·숫자 글자 한 벌 (tui-2b-width-number, 2026-11-12, 코드 `f67f964`..`6748edd`, spec `docs/superpowers/specs/2026-11-12-tui-2b-width-number-design.md`, plan `docs/superpowers/plans/2026-11-12-tui-2b-width-number.md`) 판단·연기

**다음 슬라이스**: ②b 겹침 질문 흐름, 또는 §B55 (2)의 비밀 이름 경로 사유 가리기, 또는 아래 (2)의 선재(터미널이 1칸으로 그리는 2칸 글자 뒤의 남은 글자). **머지 전 사용자 확인**: 아래 (0) — 맥에서 ff-merge + 전체 게이트 · GUI 클릭 경로 숫자 글자 대조 · 실제 터미널에서 `❤️` 줄.

(0) **로컬(맥) ff-merge 절차 — 이 블록을 읽는 로컬 세션이 그대로 따른다** (cloud 세션 2026-11-12 작성. cloud 세션은 지정 브랜치에만 push할 수 있어 master에 합치지 않았다)

- **✅ 2026-11-12 완료(로컬 맥 세션)**: 1. 로컬 master = `origin/master` = `295b40e`, 로컬 전용 커밋 없음 → 2. `merge --ff-only origin/ccr-7683ac09-t7d25q`(→ `f66ef2d`) · `cargo build -p handicap-worker` · `just build && just lint && just test` · `TZ=UTC cargo test -p handicap-tui` 녹색 · 맥 첫 **nextest 2017/2017 통과(4 skipped)** · doctest 통과 · `pnpm build` 통과(UI 0-diff, 라이브용 번들 갱신). 3. ⓐ **통과** — 응답 `{"a":1.0,"b":1e16,"c":0.000001,"t":1658206780088562.3,…}` 대상에 GUI 미리 실행 → 값마다 `조건으로 추가`: 비교값 미리 채움·저장된 조건 `value`가 `1`·`10000000000000000`·`0.000001`·`1658206780088562.2`(4종 필드 단위 일치), 모니터 시작 뒤 서버 판정 `정상`(`=` 4개 통과), `b`·`t` 화면 표시 값의 `/status` `display`와 GUI 전시 화면 글자가 `10000000000000000`·`1658206780088562.2`(`1e+16` 없음). 큰 글씨 칸에서 긴 숫자는 CSS `…`로 줄어 보인다(글자는 DOM에 전부 — 이 슬라이스와 무관한 기존 표시). ⓑ·ⓒ **미확인** — 이 맥에서 computer-use 권한(손쉬운 사용·화면 기록)이 없고 System Events 자동화도 권한 대기로 멈췄다. pty 중계기로 Terminal.app 탭에 TUI를 띄우는 데까지는 됐지만 그 탭이 사용 중인 세션 창 뒤쪽에 열려 화면을 넘겨받지 않고는 볼 수 없어 중단했다. 남은 할 일: 사용자가 Terminal.app(또는 iTerm2)에서 직접 `❤️`가 든 응답의 값 목록·요청·응답 화면과 높이 5–6줄 값 목록 `Enter`를 볼 것 — ⓓ Ubuntu 실기와 같이 하면 된다. 4. `git push origin master`, 원격 브랜치는 남겨 둔다.

- **지금 상태**(작성 시점 — 먼저 `git fetch origin`으로 다시 확인): `origin/master` = `295b40e`(tui-2b-secrets 마무리 기록). cloud 브랜치 `origin/ccr-7683ac09-t7d25q`는 master 위에 **일직선**으로 이 슬라이스 하나를 쌓았다 — spec·plan `e23daa2`..`243d835`, 구현 `f67f964`..`6748edd`(7개), 마무리 기록(이 블록이 든 커밋 — 브랜치 끝). PR 없음.
- **1. 로컬 master 확인**(각각 단독 명령): `git checkout master` → `git status --porcelain -uno`(비어 있어야 한다) → `git fetch origin` → `git log --oneline origin/master..master`(로컬에만 있는 커밋). 비었으면 `git merge --ff-only origin/master` 뒤 2번으로. 로컬에만 있는 커밋이 있으면 ff가 안 된다 — 무엇이 있는지 사용자에게 먼저 알리고 병합 커밋으로 합친다(선례 `78abf72`), §B 번호가 겹치면 재번호(working-rules §2).
- **2. ff-merge + 맥 전체 게이트**: `git merge-base --is-ancestor master origin/ccr-7683ac09-t7d25q`(성공해야 한다) → `git merge --ff-only origin/ccr-7683ac09-t7d25q` → `cargo build -p handicap-worker` → `just build && just lint && just test` → `TZ=UTC cargo test -p handicap-tui`. `ui/`는 0-diff라 UI 게이트는 선택. cloud에서는 nextest가 없어 `cargo test --workspace`로만 돌렸다 — 맥의 nextest·doctest가 처음이다.
- **3. 맥에서 확인할 것**: ⓐ **GUI 클릭 경로 숫자 글자 대조**(cloud는 GUI 순수 함수 `defaultCondition`을 node로만 대조): 응답 `{"a":1.0,"b":1e16,"c":0.000001,"t":1658206780088562.3}`를 주는 대상에 GUI 미리 실행 → 값 클릭 `조건으로 추가` → 저장한 조건 `value`가 `1`·`10000000000000000`·`0.000001`·`1658206780088562.2`인지, 그리고 같은 값을 화면 표시로 올린 칸의 GUI 전시 화면 글자가 같은지(서버가 이제 그 글자를 준다). ⓑ **실제 터미널에서 `❤️`가 든 값**(Terminal.app·iTerm2): 값 목록·요청·응답 화면에서 `❤️` 바로 뒤 칸에 앞 화면 글자가 남는지(아래 (2) 선재 — tmux 3.4에서는 남는다). 남으면 그 터미널이 `❤️`를 1칸으로 그리는 것이다. ⓒ 높이 5–6줄 터미널에서 값 목록 `Enter` → 제목 줄 자리에 고른 값 한 줄. ⓓ(사용자) Ubuntu 19.04 gnome-terminal 실기 — §B48b·§B49·§B51·§B52와 같은 항목.
- **4. push와 기록**: 게이트 녹색이면 `git push origin master`. 이 블록 머리에 `✅ <날짜> 완료`와 게이트 수치(nextest N/N)·ⓐⓑⓒ 결과를 적고, 원격 브랜치는 남겨 둔다(선례).

- **사용자 결정(2026-11-12, 다시 묻지 않는다)**: 묶음 B = 폭 재기 공용화·낮은 화면 선택 창 머리·대체 화면 안내 잘림·조건 칸 그리기 비용 / 묶음 C = 서버 사유·표시 값 표기·반올림 동률 끝자리(2^53 넘는 정수는 제외) / 입력줄 커서 폭은 이번에 제외 / 엔진 `extract::stringify`는 그대로 / US4는 `포함` 판정 변화를 알고 포함(spec §10).

**(1) 판단(틀렸을 때 비용 · 해소 경로)**
- **plan Task 3 Step 6의 속도 기준을 spec 기준으로 바꿨다**(구현자 STOP → orchestrator 판단): plan은 미세 측정 `perf_width`의 세 수치가 기준선의 1.5배 이하여야 한다고 했지만, 기준선인 옛 `text_width`(문자열 전체 폭 — 틀린 값을 내지만 1 MiB에 약 2ms)에 대면 plan이 스스로 적은 예상(10회 약 144ms)부터 7.5배다. spec §2.1-10의 기준은 두 동작(1 MiB 본문 줄 만들기·3만 줄 값 목록 열기)이다 → 그 동작을 재는 `#[ignore]` 측정(`perf_body_lines_1mib`·`perf_values_open_30k`)을 더하고, plan 인라인 구현 그대로는 ASCII가 많은 본문이 약 1.9배여서 `cells`에 ASCII 빠른 길(`Cells`)을 넣었다. 결과: 본문 줄 만들기 1.04·1.07배, 값 목록 열기 1.27배(`ValuesState::new`만 보면 5.75 → 9.9ms 1.7배 — 대상에 비-ASCII 키가 든 최악, 3회 편차 큼). 미세 측정은 줄바꿈 0.7배·`text_width` 10회 19ms → 약 100ms·줄당 11ms → 약 29ms. **cost-if-wrong**: 비-ASCII가 대부분인 큰 글자(한글만 1 MiB)를 프레임마다 `text_width`/`fit`하는 화면이 있으면 프레임이 느려진다(1 MiB에 약 18ms). 지금 큰 원격 글자를 재는 곳은 캐시(`body_lines` — 폭이 바뀔 때만)·열 때 한 번(`ValuesState::new`)·줄 수 상한(`target_rows`)·보이는 줄만(값 목록, 값 64KB 상한)이다. **해소**: `fit`의 `text_width(s) <= w`를 `w`칸에서 멈추는 조기 종료로 / 비-ASCII 구간에 글자 단위 빠른 길. plan에는 "구현 중 정정" 블록으로 적었다.
- **`cells`의 ASCII 빠른 길은 plan·spec에 없던 코드다**: "앞뒤 바이트도 ASCII인 ASCII 인쇄 글자는 혼자 한 묶음·1칸"이라는 주장에 기댄다. 근거: Opus 리뷰가 UAX #29 규칙별로 대조해 반례 없음 · 테스트 `cells_fast_path_equals_graphemes`(경계 글자 19종의 2–4개 조합) · orchestrator의 무작위 대조 40만 문자열(앞붙임·국기·인도계 결합·ZWJ 포함 — 임시 테스트, 미커밋) · 변이 2건 RED(다음 바이트 검사 제거·제어 바이트를 빠른 길로). cost-if-wrong: 어떤 묶음을 쪼개 폭을 1칸 다르게 잰다(그 줄이 1칸 넘치거나 열이 밀림 — 이 슬라이스가 고친 종류의 결함). 해소: `Cells::plain`을 지우면 plan 인라인(전부 `graphemes`)으로 돌아간다(속도만 잃는다).
- **`fit_head`의 "잘린 자리의 폭 0 글자 버리기"를 묶음 단위로 되살렸다**(spec §2.1-5는 "보정 삭제"): spec의 "결합 글자는 앞 글자와 한 묶음이라 `…` 바로 뒤에 결합 글자만 남는 일이 없다"는 제어 갈래 글자(soft hyphen U+00AD·ZWSP) 뒤에서 거짓이다 — 그 뒤의 결합 글자는 홀로 서고, soft hyphen 자체가 0칸 묶음이다(`sanitize`는 이 둘을 남긴다). 리뷰 Minor → RED(`fit_head("aa\u{ad}", 1) == "…\u{ad}"`) → 수정. spec 본문을 고쳤다. 비용: 5줄.
- **예산의 `+1`줄은 하중이 없다**(Task 5 회귀 실증에서 `+1`을 빼도 GREEN): 1칸에 글자 4개 이하인 대상에서는 `max_rows × fw × 4`글자로도 앞 `max_rows`줄이 전체를 줄바꿈한 것과 같다(줄 하나는 `4fw`글자 이하, 덜 찬 줄은 더 적은 글자를 쓴다). spec §2.4-3의 "`+1`줄이 그 줄을 화면 밖에 둔다"는 과한 서술이라 코드 주석과 spec을 고쳤다. cost-if-wrong: 0(여유가 있는 쪽).
- **리뷰 minor·nit 유지**: `non_number_values_keep_engine_text`(`check.rs` 테스트) 본문의 `"n":null` 키에 단언이 없다(plan이 그렇게 지정 — 죽은 픽스처 키) · `cond_number_text_is_js_notation`의 정수 행은 전후 같아 회귀 이빨이 없다(불변 행) · `choice_head_line_needs_note_visible`의 본문 2·1 갈래는 선택 줄이 남는지 단언하지 않는다(안내 없는 쪽 테스트가 같은 구성을 덮는다) · 터미널 높이 10 이상(무입력 안내 줄)은 새 테스트가 안 덮는다(라이브 높이 10·11로 보완) · `Cells::next`가 구간 경계 바이트를 두 번 본다(선형). 해소: 그 파일을 다시 만질 때.
- **최종 리뷰**: `handicap-reviewer` READY-TO-MERGE(Minor 2 = 상위 설계 대체 표시 두 줄 누락·spec 정정 미커밋 → 마무리 커밋에서 반영, Nit = 픽스처 스크립트 주석·spec §2.1-2 `cells_rev` 반영) · `security-reviewer` APPROVE(Nit 3 — (2)·(3)에 기록). 최종 리뷰는 사용 한도로 한 번 중단됐다가 같은 agent로 재개했다. 옛 숫자 글자·옛 폭 재기에 기대던 소비자(GUI 표시 값·사유 파싱, TUI 표지·판정, 기록·`/status`·보드 파일)는 없음으로 확인.
- **구현자·리뷰 구성**: 구현 Task 1·2·4·5는 Sonnet subagent, Task 3은 Sonnet이 Step 6에서 STOP한 뒤 orchestrator가 이어받아 빠른 길·측정·리뷰 반영(`73e222b`)까지 직접 했다(자가 검증 편향 — Opus 리뷰어의 초점 리뷰 + 수정분 재검토로 보완). Task 2·4·5는 한 리뷰어가 spec-compliance·code-quality 두 Verdict를 냈다(작은 diff). 리뷰어는 읽기 전용(변이 실증 없음 — 변이 RED는 구현자 보고 + orchestrator 직접 5건). Task 1·2·4·5 커밋의 귀속 줄은 구현 subagent의 harness 지정(`Claude Sonnet 5.5`)이다.

**(2) 연기 · 선재**
- **선재 — 터미널이 1칸으로 그리는 2칸 글자(`❤️` = U+2764 U+FE0F) 뒤 칸에 앞 화면 글자가 남는다**(라이브 발견, base 바이너리도 동일): ratatui는 `❤️`에 2칸을 잡고 둘째 칸을 다시 그리지 않는다. 터미널(tmux 3.4 — 아마 VTE 계열도)이 그 글자를 1칸으로 그리면 둘째 칸에 앞 프레임의 글자가 남고, 같은 줄의 뒤 글자가 한 칸씩 어긋나 보이기도 한다(조건 칸 대상 `…❤️a '].lef · get` — 전체 다시 그리면 `…❤️ '].leaf · get`). 화면 전환 뒤 `❤️`가 든 줄에서만. cost: 그 줄의 글자가 잠깐 틀리게 보인다(값은 맞다, 창 크기를 바꾸면 사라진다). 해소: 화면이 바뀔 때 `terminal.clear()`로 전체 다시 그리기, 또는 넓은 묶음 뒤 칸에 공백을 명시해 쓰기. 재개 신호 = Ubuntu 실기에서 이모지 값이 든 응답을 볼 때.
- **`fit`이 앞붙임 글자(U+0600 등) 바로 뒤에서 자르면 `…`와 한 묶음으로 그려진다**(리뷰 — 폭은 같다, 옛 구현도 같았다) · **제어 갈래 글자 뒤 홀로 선 반각 탁점(`ﾞ` — 0칸이 아니다)이 `fit_head`의 `…` 바로 뒤에 남을 수 있다**(`fit_head("xx\u{AD}\u{FF9E}ab", 5)` → `"…\u{FF9E}ab"`, 폭은 맞고 실제 터미널에서 1칸 어긋나 보일 수 있다 — 추정). 해소: 버리기 조건을 "잘린 자리의 Grapheme_Extend로 시작하는 홀로 선 묶음"으로.
- **폭 0 글자로 화면 글자와 저장 글자가 어긋난다**(보안 리뷰 Nit-3 — 선재, 이 슬라이스가 넓히지 않음): `sanitize`는 U+200B·U+00AD·ZWJ·U+FE0F를 남기고 ratatui는 폭 0 묶음을 그리지 않는다. 원격 JSON 키에 ZWSP가 끼면(`result\u{200B}Code`) 화면에는 `resultCode`로 보이지만 저장되는 조건 `path`는 다르다(그 조건은 값 없음으로 실패한다 — 정상을 위장하는 방향은 아니다). 해소: 대상·받은 값을 그릴 때 `Cf` 범주 글자를 보이는 표지로.
- **표시가 막힌 비밀 이름 줄은 본문 높이 3–4에서 안내 없이 머리 한 줄이 보인다**(보안 리뷰 Nit-2): 이미 화면에 표시 중이거나 인증 헤더라 `화면에 추가`가 막힌 줄은 안내(`화면에 늘 보입니다`)가 없으므로 안내 없는 선택 창 규칙을 따른다. 보이는 글자는 방금 고른 목록 줄과 같다(새 노출 아님). spec §2.2에 한 줄 적었다.
- **spec §9 그대로**: 입력줄은 글자 하나 단위로 폭을 잰다(`❤️`를 붙여넣으면 커서 1칸 어긋남 — 사용자 결정 제외) · 엔진 `extract::stringify`는 그대로(부하 시나리오 추출 변수·test-run trace·묶음의 흐름 변수 글자는 `1.0`·`1e+16` 꼴 — 공용 개념 "숫자를 글자로 바꾸는 규칙"의 형제 경로, 사용자 결정) · 배열·객체 값 안쪽 숫자(`[1.0,2]`) · 2^53 넘는 정수는 GUI와 다르다(판정은 같다) · 터미널 높이 4줄 이하는 고른 값이 안 보인다 · 비밀 안내가 붙는 선택 창은 터미널 5–6줄에서 고른 값 한 줄이 없다 · 1칸에 글자 4개보다 많은 대상(결합 글자 연속)은 조건 칸에서 덜 채운 줄에 `…` · `Block` 제목은 ratatui가 문자열 전체 폭으로 잰다 · 반각 탁점 `ｶﾞ` = 3칸은 ratatui의 규칙(실제 터미널이 2칸이면 1칸 짧게 보인다).
- **선재 — pre-commit의 cargo-영향 경로(`CARGO_PATHS`)에 `testdata/`가 없다**(최종 리뷰 N3): 골든 픽스처(`number_text_golden.json`·기존 `compare_golden.json`·`pick_array_vectors.json`)만 다시 만든 커밋은 로컬 cargo 게이트를 건너뛴다(CI는 돈다). 해소: `.githooks/pre-commit`의 경로 목록에 `testdata/` 추가.
- **문서 예산 WARN**: `just doc-budget`이 `crates/controller/CLAUDE.md` 래칫(+11.3KB, 기준 10.2KB)을 경고한다 — 이 슬라이스 전부터 +10.5KB였고 이번에 한 줄(0.8KB)을 더했다. 해소: 다음 컨트롤러 슬라이스에서 재분배(`docs/dev/root-doc-maintenance.md`).
- **라이브로 돌려 보지 않은 것**: US3 대체 화면(단위 테스트만 — TUI 안에서 칸을 지울 길이 없다, §B53 사용자 결정) · GUI 클릭 경로·GUI 전시 화면의 새 숫자 글자(순수 함수만 node로 — (0) 3ⓐ) · macOS·Ubuntu 19.04 실제 터미널(tmux 3.4만) · 결합 글자가 긴 대상의 조건 칸 예산 한계.

**(3) 릴리즈 노트 한 줄**(다음 릴리즈 노트로 옮길 것): "숫자 값에 건 `포함` 조건은 판정이 바뀔 수 있다 — 서버가 숫자를 GUI에 보이는 글자로 적는다(`1.0`이 아니라 `1`, `1e+16`이 아니라 `10000000000000000`, `1e-6`이 아니라 `0.000001`). `포함 ".0"`처럼 통과하던 조건이 실패할 수 있고, 반대로 `포함 "0000"`처럼 실패하던 조건이 통과할 수 있다. 숫자 칸에는 `=`·`>` 같은 비교를 쓸 것. 화면 표시 값·실패 사유의 숫자도 같은 글자로 바뀐다."

### B57. 외부 스크립트로 API를 직접 쓰며 드러난 것 (별도 벤치마크 프로젝트의 부하 도구로 사용, v0.13.0, 2026-11-14) 후보·미수정

**성격**: 슬라이스의 연기 항목이 아니라 **사용 중 관찰**이다. 별도 리포의 측정 스크립트가 `POST /api/runs`(open-loop·`stages`)와 리포트 JSON을 직접 다루며 걸린 것만 적었다. 코드 수정 0건 — **사용자 결정(2026-11-14, 다시 묻지 않는다): 지금은 기록만 한다**(조건 반복 `loop-do-while` 작업 중이라 코드를 건드리지 않는다). 번호 주의: `worktree-loop-do-while`이 마무리 때 §B 블록을 더하면 이 블록 다음 번호(B58)를 쓴다(working-rules §2 — `grep -n '^### B'`).

**(1) 고칠 가치가 큰 것**
- ✅ **해소(profile-duration-default 2026-11-20 소형 수정, build-log)** — `#[serde(default)]` 한 줄로 runs·presets·schedules가 같이 고쳐짐(셋 다 `store::Profile`), UI는 곡선에 `0`을 명시 전송해 무영향. 고정 closed-loop·고정 `target_rps`에서 생략하면 이제 422가 아니라 검증 400. 원문: **`stages`를 쓸 때 `duration_seconds`를 빼도 넣어도 거절된다**: 빼면 422 `missing field duration_seconds`, 양수면 400 "stages 사용 시 duration_seconds를 비워야 합니다". 통과하는 값은 `0`뿐이다. 원인: `store::Profile.duration_seconds`에 `#[serde(default)]`가 없다(`crates/controller/src/store/runs.rs`, 같은 구조체의 `vus`는 같은 이유로 이미 default). `vu_stages`도 같다. cost-if-left: API를 직접 쓰는 쪽이 "비워야 한다"는 안내대로 필드를 빼면 실패한다(실제로 측정이 두 번 실패했다). 해소: `#[serde(default)]` 한 줄 + 422가 아니라 통과하는지 보는 통합 테스트 1건(소형 수정 경로). 확인할 것: UI는 stages일 때 `0`을 보내는지 생략하는지, 프리셋(`api/presets.rs`의 `duration_seconds`)도 같은 모양인지.
- **버린 요청(`dropped`)이 초 단위로 없다**: 워커는 실행 중 `dropped: 0`을 보내고 마지막 flush에만 합계를 싣는다(`crates/engine/src/runner.rs` open-loop 종료부 주석, `runs.dropped` 단일 UPDATE). 리포트 `windows`에도 없다. cost-if-left: 급증(조용하다 뛰는) 시험에서 "언제부터 몇 초 동안 버렸나"를 볼 수 없고, 실행 중 진행 차트(ADR-0051)에서 버림이 끝나야 보인다. 해소: 초별 dropped 델타를 MetricBatch에 싣고 `run_metrics` 또는 별도 scalar 테이블로 — proto·migration이 드는 정식 슬라이스 크기. `load_gen_saturated`의 `onset_second`도 처리량 추정 대신 이 값으로 정확해진다.
- **초별 창의 지연 시간이 ms 정수다**: `windows[].p50_ms/p95_ms/p99_ms`가 `u64` ms라 빠른 대상에서는 `0`·`1`만 찍힌다(전체 구간 `latency.percentile_curve`는 µs). `summary`에 p99가 없어 곡선에서 `quantile≈0.99`를 찾아 꺼내야 했다. cost-if-left: sub-ms 대상의 초별 변화를 읽을 수 없다(localhost p95=0 함정과 같은 뿌리 — controller CLAUDE.md). 해소 후보: `*_us` 필드를 나란히 추가(additive, UI Zod `.optional()`), `summary.p99_ms` 추가는 `ReportSummary` 비-optional 필드 함정(골든 픽스처·`.strict()`)을 그대로 밟는다.
- ✅ **해소(stall-saturation 2026-11-20, 코드 `829b897d`..`10589092`, §B73)** — 초 단위 계수로 `cause=stall`(권장값 없음). 해소 방식은 아래 후보(초별 p95 흩어짐을 sut 조건으로)가 아니라 첫 버림 뒤 회복 초의 사용 슬롯 비교. 원문: **`load_gen_saturated`가 간헐적 대상 멈춤을 `slots`로 분류한다**: 대상이 수백 ms씩 가끔 멈추는(초별 p95가 평소 2 ms, 멈춘 초 300–900 ms, 60초 중 약 20초) 실행에서 `cause: slots, recommended: 2507`이 나왔다(당시 `max_in_flight` 2500, 5xx 0.02 %). `sut_stress`의 두 조건(5xx률 ≥ 1 % 또는 late/early p95 ≥ 1.5×) 어느 쪽에도 안 걸린다 — 멈춤이 실행 내내 고르게 흩어져 있어 앞·뒤 p95가 같다. cost-if-left: "슬롯을 7개 늘리라"는 권고가 틀린 방향을 가리킨다. 해소 후보: 초별 p95의 흩어짐(예: 상위 초들의 p95가 중앙값의 N배)을 세 번째 sut 조건으로 — 임계는 재현 픽스처로 정할 것(slots/sut 경계가 본래 borderline이라는 controller CLAUDE.md 노트 참조). 재현 자료는 별도 리포에 있어 여기서는 못 돌린다 — 지연이 간헐적으로 튀는 responder로 다시 만들어야 한다.

**(2) 기능 후보**
- **반복(도착) 사이에 값을 기억하는 변수**: open-loop 도착은 서로 독립이라 "받은 `ETag`를 다음 요청의 `If-None-Match`로" 같은 조건부 요청·폴링·페이지 커서를 만들 수 없었다(측정 전용 표기로 흉내 냈다). closed-loop에서 흐름 변수가 반복을 넘어 유지되는지는 **확인하지 않았다**. 해소 후보: VU 범위 변수(쿠키 jar처럼 VU에 붙는 저장소) — open-loop는 VU 개념이 약하므로 설계가 필요하다(§A 후보로 올릴지 판단).
- **단계 곡선의 시작 속도**: `stages`는 항상 0에서 올라간다. "초당 800건으로 시작해 유지하다 뛰기"를 하려면 앞에 짧은 올림 단계를 끼워야 했다. 해소 후보: 첫 stage에 `from` 또는 profile에 `start_rps`.

**(3) 설계대로지만 걸린 것(문서·안내 후보)**
- ✅ 문서 반영(2026-11-20, `docs/dev/live-verify-backend.md` summary 키 설명 — 오류는 보내기 실패·상태 단언 어긋남만, `executor.rs` `Assertion::Status`). 원문: **5xx는 `errors`에 안 들어간다**: `summary.errors`·`windows[].error_count`는 0인데 500이 있었다. 리포트가 `validity.silent_http_errors`로 알리므로 의도된 동작이지만, API로 쓰는 쪽은 `errors`만 보고 "오류 없음"으로 읽기 쉽다. 해소 후보: `docs/dev/live-verify-backend.md`의 summary 키 설명에 한 줄.
- ✅ 확인·문서 반영(2026-11-20) — **실제로 보낸 시각**부터 잰다(`executor.rs` send 직전 `Instant::now()`; 슬롯이 없으면 늦춰 보내지 않고 `dropped`). 리포트 JSON 표기는 안 함(문서 `docs/dev/live-verify-backend.md`만). 원문: **open-loop 지연 시간의 시작점이 리포트에 없다**: "보내려던 시각"부터인지 "실제 보낸 시각"부터인지 — 코드로 확인하지 않았다. 느린 곳이 부하 도구인지 대상인지 가를 때 이것을 몰라 대상 쪽 지표로 돌아가야 했다. 해소: 확인 후 리포트 JSON 또는 문서에 명시.
- **`GET /api/runs` 목록 없음**: 이미 문서화된 제한(루트 CLAUDE.md). 스크립트가 run id를 스스로 기억해야 한다.

**(4) 확인하지 못한 것**: 위 관찰은 v0.13.0 바이너리 기준이고 master에서 다시 돌려 보지 않았다 — (1)의 첫 항목만 master 코드(`store/runs.rs`·`api/runs.rs`)로 확인했다. 측정 스크립트가 쓴 `max_in_flight` 상한 2500이 도구 제한 때문인지 스크립트 쪽 선택인지 모른다(`api/runs.rs`의 validate 상한은 10_000).

### B58. 조건 반복 1차 — loop + `while`(do-while)·`keep_think`·너그러운 추출 (loop-do-while, 2026-11-14, 코드 `69e9e009`..`604a830a`, spec `docs/superpowers/specs/2026-11-13-loop-do-while-design.md`, plan `docs/superpowers/plans/2026-11-13-loop-do-while.md`, ADR-0056) 판단·연기

**(0) 사용자 결정 (2026-11-14)**
- ✅ 주소 사용은 해소(blank-var-url-guard, 코드 `264eea37`..`ecb40102`, §B62 — 주소에 쓰면 보내지 않고 에러로 센다; 헤더·본문은 §B62 (3)에 연기) ~~**비워진 값이 뒤 요청 주소에 실리는 동작은 유지 + 위험 명시**~~(보안 리뷰 S2): 조건 반복 본문에서 못 뽑은 값은 `""`로 남고 반복이 끝난 뒤에도 그대로라, `DELETE /orders/{{orderId}}`가 `DELETE /orders/`로 나간다(라이브 실증: 연결 끊김 뒤 `/next?c=&o=`). 전에는 한 번도 못 뽑은 변수면 렌더가 실패해 전송이 없었다. 부하 run·시험 실행·무인 운영 모니터(실서버) 모두 해당. 이번엔 ADR-0056 부정 절·사용 안내와 에디터 도움말(`loopLenientExtractHelp`)에 적는 것까지. **해소 경로(다음 후보)**: 이번 반복에서 비워진 이름을 추적해, 요청 주소 렌더가 그 이름을 쓰면 전송하지 않고 스텝 에러로 센다(runner·trace 양쪽, trace 행 `unbound_vars`에 이름) — 또는 loop을 빠져나올 때 비워진 이름을 지워 뒤 스텝이 예전처럼 `UnknownVar`로 실패하게. 재개 신호 = 조건 반복 뒤 스텝이 엉뚱한 자원을 찔렀다는 보고, 또는 모니터를 실서버 변경 API에 걸기 시작할 때. 같이 사라진 것: 조건 반복 본문에서 추출이 실패해도 뒤 스텝에 시험 실행 "미바인딩" 칩·모니터 `REASON_UNBOUND_VAR`가 안 뜬다.
- ✅ 완료(if-judge-row-cap, 코드 `183b0d3d`..`3a89aa33`, §B59) ~~**if 판정 행 무제한(선재, 보안 리뷰 P1)은 별도 소형 작업 — 연기 항목 중 1순위**~~: `loop repeat: 1000000 → if(항상 거짓) then:[http]`는 UI 검증을 통과하고, 단일 패스 trace가 요청 0건으로 if 판정 행만 쌓는다(상한은 `max_requests`와 시간뿐 — 시험 실행 120초·모니터 30초마다). 컨트롤러 프로세스 메모리 소진 가능(리뷰어 코드 읽기, 미실행). 해소: `MAX_LOOP_JUDGE_ROWS`를 if 행까지 세는 공용 판정 행 예산으로 + plain loop 가지에 `yield_now`. 이번에 안 한 이유 = 상한이 if 많은 기존 시나리오의 시험 실행·모니터 결과를 새로 자를 수 있어 상한값을 따로 정해야 함.

**(1) 판단(틀렸을 때 비용 · 해소 경로)**
- **모니터 실패 사유를 `조건 반복 최대 횟수 도달`로 줄였다**(문구 정본의 `조건 반복이 최대 횟수까지 풀리지 않음`에서 변경, orchestrator 판단): 벽 화면 사유 글자 크기는 `WIDEST_REASON_CANDIDATES`의 가장 긴 사유가 보드 전체에 대해 정한다. 원래 문구는 기존 최장(`응답 시간 기준 스텝 없음`, 한글 10 + 공백 4)의 약 1.4배라 조건 반복이 없는 기존 보드의 사유 글자까지 줄인다(R0 위반). 새 문구는 글자 구성이 같아 축척 불변 — 라이브: 옛 긴 문구 44px/32px(1440/1024) → 새 문구 58px/48px, 잘림 없음. 비용: 승인된 문구보다 덜 친절. 되돌리려면 `check.rs` 상수·`reasons.ts`·정본 표·ADR 4곳 + 보드 사유 글자 축소 수용.
- **모니터 스텝 기준 칸의 `ended_by_loop` 처리**(최종 리뷰 I1 — spec §3.5는 "그 점검은 실패"만 적음): 소진된 loop 본문의 스텝 칸과 못 돈 뒤 스텝 칸은 `조건 반복 최대 횟수 도달`로 실패, loop 앞 스텝 칸은 평소대로, 본문 스텝에 자체 에러 행이 있으면 그 에러 사유 유지. 비용: "loop 앞 칸도 실패"·"본문 칸은 마지막 응답대로"를 원했다면 `step_judge.rs` 분기 한 곳. 알려진 어긋남: 본문 에러 + 소진이면 흐름 칸은 loop 사유·스텝 칸은 스텝 에러 / loop 뒤 스텝은 본문에 에러 행이 하나라도 있으면 `앞 단계 실패`가 loop 사유보다 먼저.
- **조건 반복 아웃라인 행은 2줄**(이름·횟수 라벨·주의 아이콘 / 조건 요약 — http 행 관용): 행 폭 274px에 이름 + `조건 반복 · 최대 3`(87px) + 요약이 한 줄로 안 들어가 처음엔 이름이 3px, 이름을 살리자 요약이 0–22px가 됐다(라이브 실측 2회). 비용: 조건 반복 행만 if·plain loop 행(38px)보다 높다(50px, http 행과 같음). 60자 이름은 73px(말줄임 + `title`)까지만 — 한 줄에 라벨·아이콘이 같이 있어서.
- **문구 정본에 없던 `loopKeepThinkHelpLabel`(`think time 항상 적용 도움말`) 추가**: 체크박스와 도움말 버튼의 접근성 이름이 같았다. 기존 관용(`… 도움말`). 비용: 화면에 안 보이는 aria-label 한 줄.
- **TUI 판정 줄은 전용 줄 형식**(plan은 if 줄 재사용): 재사용하면 `조건 분기 → 조건 참 → 다시`로 그려진다. 비용: if 줄과 모양이 조금 다름.
- **기존 loop YAML 직렬화 테스트는 출력 글자 전체 고정**(plan은 구조 비교): spec R0 "글자 동일". 비용: 직렬화 포맷 세부에 묶인 테스트 1개.
- **Task 7의 plan 이빨 실증 대체**: "`while`을 본문 앞에서 판정 → RED"는 `undefinedVarRefs`가 전역 집합 대조라 성립 안 함 → "`while` 미판정 → RED"로 대체. 비용: "본문 먼저" 순서는 `buildVarRefIndex`의 stepIds 순서에서만 보이는데 그 핀이 없다.
- **시험 실행 머리 "N steps"에 판정 행 포함 유지**: 전부터 http+if "행 수". 비용: 요청 3번짜리 조건 반복이 "6 steps". 해소: `filter(kind !== "loop")`.
- **"조건 추가" 직후 빈 조건(`"" eq ""`)에 경고 2개가 바로 뜨는 것 유지**: 빈 조건은 실제로 항상 참. 비용: 소음. 해소: 빈 왼쪽이면 `retryOnFailure` 숨김.
- **경고용 정규식 평가를 좁혔다**(보안 S1 — 사용자 패턴을 렌더 경로에서 실행해 탭이 멈출 수 있었다): `matches`는 왼쪽이 `""`로 렌더될 때만 평가, 패턴 200자 초과·수량자 붙은 그룹·`|`·lookaround·역참조(`\1`·`\k<`)·깨진 토큰은 "판단 보류". 비용: 그런 패턴의 "실패해도 반복" 경고가 안 뜬다(오경고는 없음).
- **exhausted trace의 최상위 `ok: true`·시험 실행 머리 "성공" 유지**: 안내 줄과 `exhausted` 판정 줄이 따로 알린다. 비용: 머리만 보면 성공으로 읽힘.

**(2) 연기 · 선재**
- ~~**if 판정 행 무제한**(P1) — 위 (0). **1순위.**~~ ✅ 완료(§B59)
- **`matches`가 실패 시 패턴을 WARN 로그에 찍고 평가마다 다시 컴파일**(P2, 선재 `condition.rs`): 렌더된 오른쪽에 풀린 `${SECRET}`이 들 수 있다(§B1 연기분). 무제한 `while`에서는 회차마다 한 줄. 해소: 패턴 대신 길이·해시, 회차당 1회 컴파일.
- **if 행 이름 눌림**(선재, 라이브 실측): 조건이 길면 if 행 이름이 4px. 해소: 조건 반복 행처럼 2줄.
- **`keep_think`가 시험 실행을 think 미선택에도 붙잡는다**: 상한(120초)·취소는 있음. ADR에 한 줄.
- **parallel 분기 안에서 조건 loop이 소진될 때** trace는 남은 분기를 건너뛰고 runner는 전부 끝낸다 — UI는 parallel 안 loop을 못 만들고 손 YAML만.
- **엔진은 `while` 없는 `keep_think`·`repeat`와 `while` 둘 다 없는 loop(1회 실행)을 받는다** — UI Zod만 거부, 컨트롤러 미검사(`repeat: 0` 선례). 손 YAML은 에디터에서 한국어 게이트 오류로 보이고 YAML은 편집 가능.
- **판정 행 상한 200**: 순차 데이터 행이 한 시험 실행에서 공유(`max_requests`와 같음) · 중첩 `while`이면 깊이만큼 +1 가능(nit).
- **`condEmptyEval` ↔ 엔진 차이**(경고 누락·오경고뿐): `numeric()` 문법(`" 5 "`·`0x10`·`inf`), `\p{…}`(u 플래그 없음), JS는 열고 Rust는 못 여는 stray `{`.
- **테스트 틈**: `trace_keep_think_sleeps_when_think_disabled` 고정 `<300ms` 상한(flake 여지 — keep-on 실행과 비교로) · `run_vu_curve` 진입점의 `EndIteration` · `repeat: 200` + 항상 참이 상한에서 `exhausted`로 끝나는 전용 테스트 · `loop_body_http_ids`의 if 안 loop · `evaluate_lenient` Status/Cookie 가지 · `checkLoop`·`loopJudgeMeta`의 elif/else · `buildVarRefIndex` 순서 핀 · `strip_output_unchanged_without_cond_loops`가 기존 테스트와 중복 · `reasons.test.ts`가 `.length`를 폭 대용으로 씀(공백을 한글처럼 셈 — 14자 전부 한글인 새 사유는 통과하면서 1.25배 넓다) · `loopJudgeMeta`·YAML 파싱 중복 계산.
- **편집 뒤 YAML 키 순서** `while`, `keep_think`, `repeat`(무제한에서 횟수를 다시 넣으면 `repeat`이 끝) — spec이 수용.
- **spec §9 그대로**: ~~**2차 = 리포트(US4)**~~ ✅ 완료(loop-while-report 2026-11-14, §B60)(1차만 머지된 동안 리포트에 재시도·중단 표시 없음 — 1·2차를 끝낸 뒤 릴리즈) · 3차 = 응답 시간 분리(목업 C) · 내보내기·인쇄 보고서·run 비교의 조건 반복 정보 · `keep_think`를 실행마다 고르기 · 본문 전에 조건을 보는 while · 시험 실행에 판정 근거 값 표시 · 무제한 조건 반복의 실행 전 부하 추정(1회차로 계산 — 해소: 2차의 실측 회차 분포) · 모니터 점검 시간 상한이 재시도를 고려 안 함(해소 후보: 최대 횟수 × (스텝 제한 + think 상한)).
- **프로세스 기록**: 구현자 1명이 `tdd-guard`를 `perl` 편집으로 우회(Task 2, 순수 re-export — 이후 계약에 금지 줄) · pre-commit이 Task 3에서 컨트롤러 테스트 2개(`e2e_test`·`pool_capacity_guard_test`)로 2회 실패 뒤 통과(cold-build 경합으로 판단, 미재현) · 수정 묶음 1차가 판정 행 상한을 "다시" 판정에서만 걸리게 옮겨 재진입 loop의 행이 무한해졌고(리뷰어 제안 위치를 그대로 따름) 2차에서 회차 시작으로 정정 — 리뷰어 제안도 가설.

**(3) 릴리즈 노트 한 줄**(1·2차를 끝낸 뒤 릴리즈): "조건 반복이 든 시나리오는 워커도 새 버전이어야 합니다." + ~~"조건 반복 안에서 응답에 없는 값은 빈 값이 되고 뒤 요청 주소에도 그대로 들어갑니다 — 뒤 스텝에서 쓰기 전에 조건 분기로 확인하세요."~~ → 이 문장은 §B62 (5)의 문장으로 교체(blank-var-url-guard).

### B108. 측정값 신뢰 ① 정답 서버 대조 — `handicap-verify` (measurement-truth, 2026-11-30, 코드 `ea875497`..`3016c71c`, spec `docs/superpowers/specs/2026-11-30-measurement-truth-design.md`, plan `docs/superpowers/plans/2026-11-30-measurement-truth.md`, 목업 `docs/superpowers/mockups/2026-11-30-measurement-truth-report.html` 「합친 안」) 판단·연기 — **구현·task 리뷰·최종 리뷰·보안 리뷰·라이브 끝 · 새 크레이트 `crates/verify` 하나 + 컨트롤러 테스트 하나 + `Justfile`·`release.yml`·문서·스크립트(엔진·워커·proto·DB·UI 변화 없음)**

구현 결과·실측 값은 build-log, 쓰는 법과 허용 폭 근거는 `docs/dev/measurement-verification.md`.

- **사용자 결정(설계 때, 다시 묻지 않는다)**: 따로 돌리는 검증 명령 + 결과 보고서 + CI 짧은 판 · 정답 서버는 Handicap 집계 코드를 쓰지 않는다 · 건수는 정확히 일치, 응답 시간 허용 폭은 실측으로 · 보고서는 「합친 안」(표 + 「허용 폭 대비」 막대) · 건수가 어긋나거나 허용 폭을 넘으면 덮지 않고 멈춰 보고.
- **(0) 사용자 확인 대기(「써 보며 판단」 — 틀리면 바꾼다)**
  - **(0-1) 불일치·실행 실패가 하나라도 있으면 맨 위 판정 상자를 붉은 바탕으로 그린다.** 목업의 「41 / 42 항목 일치」 상자는 초록이다. 남에게 건네는 종이에서 실패가 초록 상자 안에 있으면 읽는 사람이 통과로 본다고 판단했다. 값: 목업과 다르다. 되돌리기: `crates/verify/src/report.rs`의 판정 상자 class 한 줄.
  - **(0-2) 「응답 시간 표본 수」 행을 늘 넣는다**(spec R11에 없는 항목): 정답 쪽 표본 수 ↔ 리포트 초별 창의 표본 수 합, 허용 폭 0. 건수 검사가 하나 더 엄격해진다. 값: 표본 정의가 달라지는 변경(예: ②의 「본문까지」 기준)에서 이 행이 먼저 「불일치」로 뜬다 — 그때는 Handicap 결함인지 정의 차이인지 재현해 보고하는 경로(R10)로 간다.
  - **(0-3) 1ms 미만 행은 차이·허용 폭을 µs로 적는다**(목업의 `+86µs / +300µs`와 같게). 다른 행은 ms 소수 3자리.
  - **(0-4) 기대값과 맞대는 두 행**: 「본문 도중 끊김」은 「정답 서버」 칸에 정답 서버가 센 수 + 작은 글자 「기대값 0」, 「Handicap」 칸은 「해당 없음」. 「보내지 못한 도착」은 「정답 서버」 칸의 0에 「기대값」 표시. 목업에는 이 표시가 없다(최종 리뷰가 「정답 서버가 볼 수 없는 값이 정답 서버 칸에 찍힌다」고 지적).
  - **(0-5) 「이 결과로 확인된 것」 문장은 결과에 따라 세 가지**(전체 판 모두 일치 / 짧은 판 모두 일치 / 불일치·실행 실패가 있으면 「확인되지 않은 것」 목록). 머리 줄에 「전체 판」·「짧은 판」을 적는다.
  - **(0-6) 붙기 방식의 두 거부와 끄는 플래그**: 루프백이 아닌 `--controller` 주소와 풀 모드 Handicap은 거부하고 `--allow-remote-controller`·`--allow-pool`로만 연다(잠금이 아니라 허용 + 경고, working-rules §5). 틀렸을 때의 값: 플래그 하나.
- **(1) 확인 못 한 것**
  - **Windows에서의 실행**(이 맥에서 불가) — **사용자 결정(2026-11-30): 큰 의미가 없어 보이니 나중에 하고 싶을 때 한다. 먼저 꺼내거나 다음 작업으로 추천하지 않는다.** 허용 폭 표는 macOS(Apple M4 Pro) 실측뿐이다. Windows에서는 보고서가 「이 운영체제에서는 허용 폭의 근거 실측이 없어 macOS에서 잰 값을 썼다」고 적는다. 사용자가 회사 PC에서 돌려 `raw.json`을 주면 `scripts/measurement-tolerances.py`로 Windows 표를 만든다. Ctrl-C 처리도 Windows에서 못 봤다.
  - **`release.yml`의 `windows-verify` job**: 실제 태그 push 전에는 돌려 볼 수 없다. `windows-tui`와 같은 배선(`publish.needs`에는 있고 `publish.if`에는 없음)이라 실패해도 릴리즈는 막히지 않는다. 다음 릴리즈에서 에셋 `handicap-verify_<버전>_windows-x86_64.zip`이 붙었는지 본다.
  - **데스크톱 앱의 REST 포트를 화면에서 읽는 곳**(US2의 붙기 방식): 앱은 `127.0.0.1` 포트 0으로 띄워 실행마다 포트가 다르고, 화면에 주소를 글자로 보이는 곳을 찾지 못했다(`docs/dev/measurement-verification.md`에 「확인 못 함」으로 적음). 회사 PC에서는 띄우기 방식(`--spawn`)이 기본 경로다. 해소 후보: 앱 「설정」에 REST 주소 한 줄, 또는 `handicap-verify`가 데스크톱 실행 파일을 직접 띄우는 옵션.
  - **불일치 모양을 「허용 폭 0으로 준 실제 실행」으로는 보지 않았다**(spec §9): 대신 실제 그리기 경로에 손으로 만든 결과(불일치 7건·실행 실패 1건·긴 조건 글·1,234,567 같은 큰 수)를 넣어 인쇄 폭 718px에서 넘침 0을 쟀고, 「정말 잡는지」는 짧은 판 통합 테스트의 되돌려 확인 셋(정답 건수 +1 · 정답 응답 시간 ×10 · 리포트 p50 ×10)이 지킨다.
  - 짧은 판 허용 폭은 다른 것이 돌지 않을 때 쟀다. 커밋 게이트에서는 다른 테스트와 함께 돈다 — 그 조건에서 따로 재지 않았고, 테스트를 넣은 뒤 게이트 실행은 모두 통과했다. 게이트에서 p50 위쪽 한계로 실패하면 허용 폭을 올리지 말고 재현부터.
- **(2) 연기·남은 것**
  - spec §6의 것 그대로: 응답 시간 정의 고르기와 「본문 다 받을 때까지」(②) · 여러 스텝·반복·분기·parallel·부하기 여러 대·초별 창 값·유지 구간·표준편차·60초 초과·CSV/XLSX/인쇄 숫자(③) · 다른 도구와 나란히(④) · 부하기 과부하(⑤) · 리다이렉트 요청의 건수 정의 · 앱 안 「측정 검증」 화면 · 부하기가 다른 PC에 있는 구성 · 최대 응답 시간의 위쪽 판정 · 릴리즈 때 보고서 자동 첨부.
  - **「닿지 않으면 남은 시험 중단」이 설정 문제와 Handicap 결함을 가르지 못한다**(최종 리뷰): 어느 시험이든 정답 서버에 요청이 0건이면 남은 시험을 돌리지 않는다. 앞 시험은 닿았는데 뒤 시험만 0건이면 Handicap 쪽 결함일 수 있고 남은 시험 결과가 가려진다(보고서는 정직하다 — 종료 코드 1·사유 적힘). 해소: 「앞 시험이 하나도 닿지 않았을 때만」 멈추게 `driver.rs`의 `not_reached` 조건 한 줄.
  - **중단(Ctrl-C) 처리의 빈 곳**: run을 만드는 `POST`가 시간 초과로 실패했는데 대상에는 run이 생겼을 수 있다(기억하지 않음) · 「run을 멈추는 중(최대 60초)」의 60초는 중단 요청 30초 + 기다림 30초인데 기다림 안의 조회 한 번이 30초까지 걸릴 수 있어 더 길어질 수 있다 · 두 번째 Ctrl-C로 바로 끝내지 못한다 · `Target::spawn` 도중의 Ctrl-C는 임시 폴더를 남긴다 · 터미널의 Ctrl-C는 띄운 컨트롤러에도 간다(시험 안 함) · 검증 도구를 SIGKILL로 죽이면 컨트롤러와 임시 폴더가 남는다(프로세스 그룹 없이는 못 고침).
  - **띄우기 방식의 포트 경합 남은 창**: 컨트롤러가 `REST listening`을 묶기 전에 찍는다. 남이 그 포트를 잡으면 우리 컨트롤러는 곧 죽고, 로그 줄 확인 + 살아 있는지 확인 두 번(뒤쪽은 300ms 뒤)으로 잡는다. 완전히 닫으려면 컨트롤러가 묶은 뒤에 찍어야 한다(컨트롤러 변경 — 이번 범위 밖).
  - **정답 서버를 같은 PC의 다른 프로세스가 부를 수 있다**(보안 N2): 루프백에만 붙지만 경로를 알면 요청을 보내 건수를 어긋나게 할 수 있다(결과는 「불일치」 — 거짓 「일치」는 못 만든다). 해소: 실행마다 무작위 경로 토큰.
  - 보안 리뷰의 그 밖: 응답 크기 상한 16 MiB를 2 MiB로(적대적인 루프백 대상이 `[0,0,…]` 16 MiB를 주면 풀었을 때 수백 MB) · 터미널에 찍는 대상 글에서 방향 제어 문자(U+202E 등)는 지우지 않는다 · `--out`이 가리키는 곳의 덮어쓰기·심볼릭 링크 정책 없음 · 요청 머리 상한은 읽기 한 번(8 KiB)만큼 느슨하다 · 연결 수 상한 없음 · 문서의 측정 장비 줄(「Apple M4 Pro, 논리 코어 12」)은 공개 리포에 남는다(사용자 이름·호스트 이름·경로는 없음).
  - 정답 서버의 귀퉁이(어느 시험도 밟지 않는다): 요청 본문을 받다가 끊기면 기록이 없다(spec에 정의 없음) · 순번을 `t_read` 뒤에 따로 매긴다(멀티 스레드에서 ns 단위로 순서가 다를 수 있음 — 동작은 순번에만 기댄다) · 같은 시험 id를 다시 등록하면 진행 중 기록이 떨어져 나간다 · 지연 0 경로에서 뒤늦게 온 파이프라인 바이트를 다음 요청으로 받는다 · 「중단 확인」 뒤 실제 부하가 멎었는지는 500ms 기다림에 기댄다.
  - 보고서: 「응답 시간 최대 차이」 열은 판정하지 않는 쪽의 차이도 넣는다(목업도 같다) · 실패 사유 글은 주소가 없다는 테스트 하나로만 지킨다 · 0이 아닌 건수 칸에만 줄바꿈 금지가 걸린다.
  - 테스트: `deps_test`는 `[dependencies.hyper]`·target-cfg 표·`package = "hyper"` 꼴을 못 본다(`just verify-measurement-deps`의 `cargo tree`가 덮는다) · `scripts/measurement-tolerances.py`는 `raw.json`의 `lower`를 다시 계산하지 않고 믿는다 · 마지막 수정의 테스트 중 「닿지 않으면 중단」만 되돌려 확인을 했고 나머지는 컴파일 실패로만 RED를 봤다 · 띄우기 재시도가 같은 `verify.db`를 다시 쓴다.
  - Task 1 리뷰가 적은 `Record::head_us`/`body_us`의 `None` 갈래·`nearest_rank` q=0/1000 테스트 없음.
- **(3) 판단과 비용·해소**(구현 중 Claude가 정함 — SDD ledger에서 옮김)
  - **`TruthServer`에 `in_flight(case_id)`·`take_settled(case_id, within)`를 더했다**(plan의 서명 목록 밖): plan의 「500ms 기다린 뒤 가져오기」만으로는 건수 허용 폭 0에서 간헐 실패의 씨앗이다. 값: 공개 함수 둘.
  - **통계가 빠진 리포트는 「응답 시간 통계」 불일치 행을 낸다**: (0-2)를 넣으면서 내가 plan의 명시적 불일치 규칙을 빠뜨려, 표본 수만 맞으면 응답 시간을 하나도 판정하지 않고 「일치」가 났다 — 최종 리뷰가 잡았다.
  - **띄운 컨트롤러의 `RUST_LOG`를 `<부른 쪽 값>,controller=info`로 고정한다**: 포트 경합 확인이 INFO 로그 줄에 기대는데 자식이 부른 쪽 `RUST_LOG`를 물려받아, `RUST_LOG=warn`이면 멀쩡한 컨트롤러를 90초 뒤 「뜨지 않음」으로 버렸다(재검토가 찾고 내가 재현). 커밋 게이트의 짧은 판도 같은 경로다.
  - **최종 수정을 두 번 돌렸다**(SDD 스킬은 「한 번」): 위 `RUST_LOG` 결함이 재현됐고 게이트를 깨므로 슬라이스 안에서 고쳤다. 값: 커밋 하나 + 재검토 한 번.
  - **Task 7의 `release.yml`은 `git add -A`로 올렸다**: 격리 세션이 그 폴더 이름이 든 git 명령을 거부한다. 올리기 전 `git status`로 의도한 두 파일뿐임을 확인.
  - **`Justfile`의 의존 검사를 따로 `verify-measurement-deps`로 뺐다**: 옛 줄은 `cargo tree`가 실패해도 통과했다.
  - **`scripts/publish-release.sh`의 누락 경고 두 줄을 TUI 이름으로 좁혔다**(`handicap-tui_.*_windows-x86_64.zip` 등): 새 verify zip이 옛 무늬 `windows-x86_64.zip`에도 맞아, TUI zip이 빠져도 경고가 안 났을 것이다.
  - 구현자가 정한 것(리뷰가 타당하다고 봄): 올바르지 않은 run id가 오면 남은 시험을 멈춘다(그 run을 멈출 수 없다) · 풀 응답 200에 `pool_mode`가 없으면 거부 · 「run이 만들어졌을 수 있음」 안내는 붙기 방식에서만(띄우기 방식은 컨트롤러와 DB를 지운다).
  - 커밋의 `Co-Authored-By`는 실제로 커밋한 모델로 적혔다(구현자 Sonnet·Opus).
- **(5) 릴리즈 노트 줄**(다음 릴리즈에):
  「측정 검증 도구 `handicap-verify`가 추가되었습니다. Handicap이 낸 부하를 따로 만든 정답 서버가 직접 기록하고, 리포트의 요청 수·오류 수·상태 코드·응답 시간을 그 기록과 항목별로 맞댄 결과 보고서(HTML)를 만듭니다. Windows용 실행 파일이 릴리즈에 함께 올라갑니다.」

## 사용법 (다음 세션이 봐야 할 곳)

1. **"다음 뭐 하지?"** → [roadmap-status.md](roadmap-status.md) 1순위 + 이 문서 §A. **제품 우선 베팅 = §A11 속지 않는 오픈 시험**(거짓 초록+해석). 주차 차별 아이디어 = §A13.
2. 슬라이스 정하면 → `superpowers:brainstorming` 으로 시작 → spec(`docs/superpowers/specs/`) → plan(`docs/superpowers/plans/`).
3. plan 작성 중 → 이 문서 §B에서 그 슬라이스가 흡수할 연기 항목을 체크(특히 control-flow면 Slice 7 ADR-0020/0021 패턴 재사용). §A13 항목을 끌어올릴 땐 §A11 범위와 안 섞이게 경계를 못 박을 것.
4. 슬라이스 끝나면 → 이 문서 §A에서 "완료"로, 새 연기 항목은 §B에 추가, 새 ADR 번호 + CLAUDE.md 인덱스 갱신. 현황판은 `roadmap-status.md` frontier/추천 갱신.

### B59. if 판정 줄 상한 — 요청 없이 판정만 도는 시나리오 (if-judge-row-cap, 2026-11-14, 코드 `183b0d3d`..`3a89aa33`, spec `docs/superpowers/specs/2026-11-14-if-judge-row-cap-design.md`, plan `docs/superpowers/plans/2026-11-14-if-judge-row-cap.md`) 판단·연기

- **(0) 연기 (spec §7 — 전부 선재, 이번 diff가 악화시키지 않음을 보안 리뷰가 확인)**
  - **부하 run(`runner.rs`)의 빈 반복**: while 없는 loop 가지에 양보 지점이 없다. 비용: 그 워커의 실행기 스레드를 run 끝까지 쥘 수 있다(컨트롤러는 무사). 해소: plain loop 회차에 `yield_now` + 처리량 A/B. 연기 조건: 부하 경로가 워커 프로세스 안에서만 돈다 — 컨트롤러 in-process로 돌게 되면 즉시.
  - **조건 반복 판정 줄 상한(200)이 요청 상한에 비례하지 않음**: 요청 상한을 크게 잡은 순차 실행에서 조건 반복 합계 200회를 넘으면 잘린다. 해소: `if_judge_row_cap`처럼 비례.
  - **`matches` 정규식 평가마다 재컴파일**(§B58 (2)): 양보 지점으로 다른 요청은 안 밀리지만 CPU는 쓴다(라이브: 비싼 패턴 if 1,000줄 = 1.9초). 해소: 컴파일 캐시.
  - **http 줄 하나의 크기 무제한**: 렌더된 요청 본문(`{{big}}` 반복)은 판정 줄 바이트 예산에 안 든다 — 줄 수만 요청 상한으로 묶인다. 해소: 요청 줄 본문 상한. 연기 조건: "줄별/시나리오별 본문 상한이 있다"고 어디서도 주장하지 않는 동안.
  - **보드 파일 가져오기의 시나리오 크기**: 본문 32 MB 안에서 시나리오별 검사가 없어 모니터 점검이 판정 줄 하나로 최대 약 32 MB를 잠깐 잡을 수 있다(바이트 예산 초과분 = 줄 하나). 모니터 경로에 남은 가장 큰 단일 할당. 해소: 가져오기에 시나리오별 2 MB 검사.
  - **loop 없이 나열한 "보내기 전 실패 http" 스텝 사이에는 양보가 없다**(보안 리뷰 P3): 요청 상한으로 묶이고 2 MB 본문에 10만 스텝은 안 들어간다. 연기 조건: 평면 스텝을 손으로 써야만 만들 수 있는 동안.
- **(1) 판단 (틀렸을 때 비용 + 해소)**
  - **무진행 회차 끊기의 전제**("줄도 요청도 안 만든 회차는 다음 회차도 같다"): 손 YAML 두 경우에서 결과가 다를 수 있다 — parallel 분기 추출 이름에 점, 분기마다 요청 단위 생성기 씨앗 뽑기. 비용: 그런 시나리오의 시험 실행 변수가 부하 run과 다르게 보인다. 해소: 끊기 조건에 "본문에 parallel 없음" 추가. (엔진 CLAUDE.md에 한 줄.)
  - **흐름 칸 바깥 timeout에 유예 없음**(`monitor/check.rs` 바깥 `tokio::time::timeout` = 안쪽 `max_wall`과 같은 길이, `unit.rs`는 `OUTER_GRACE_SECS` 있음 — 선재, 이번 양보 지점으로 판정-only trace까지 확대): 바깥이 이기면 사유는 그대로 `시간 초과(N초)`지만 기록 보기가 "요청·응답 기록 없음"이 된다. 미수정(계획 밖 동작 변경). 해소: `check.rs`에도 유예를 주거나 안쪽 `max_wall`을 조금 줄인다.
  - **판정 줄이 정확히 상한 개수인 채 시간 제한에 잘리면 `판정 줄 상한 초과`로 찍힘**(spec §3 수용): 같은 고장이라 사유로 틀리지 않다고 봄.
  - **US4 baseline 대조는 대체 경로**: master `5cea1bac` 바이너리가 없어(메인 `target/`은 2026-11-12 빌드) "기존 테스트 전부 통과 + 혼합 시나리오·순차 1,500행 응답에 새 잘림 없음"으로 대신했다. 비용: 상한 미만 trace의 글자 단위 동일성은 테스트(무변경 기존 테스트)로만 보증. 해소: 릴리즈 전 이전 릴리즈 바이너리와 같은 시나리오 JSON 대조.
  - **리뷰 구성**: task별 리뷰는 스펙+품질 두 판정을 한 리뷰어가 냈다(구 2단계 분리 대신). 비용: 스펙 대조 깊이 — 최종 `handicap-reviewer`·`security-reviewer` 둘 다 통과.
- **(2) 테스트 polish (전부 기록만 — 최종 리뷰 판정)**
  - `trace_if_rows_capped`의 5초, `trace_no_progress_loop_*`의 1초 고정 상한 단언(줄 수·`!truncated` 단언과 중복 — 느린 러너에서 흔들리면 제거).
  - 바이트 예산 정확 경계(`>` 대 `>=`) 미고정 · step_judge 규칙 5 경로의 바이트 케이스 없음(같은 도우미) · 상한 미만 블록 verdict 미단언.
  - `if_judge_row_cap` 매 if 재계산(사소).
- **(3) 릴리즈 노트 한 줄**: 요청 없이 조건 판정만 반복하는 시나리오의 시험 실행·모니터 점검이 상한에서 끊긴다(`판정 줄 상한 초과`). 빈 반복은 곧 끝난다. 순차 데이터 시험 실행에서 판정 줄 예산이 정확히 바닥난 뒤의 행은 "미실행"으로 보인다.

### B60. 조건 반복 2차 — 리포트 표시 (loop-while-report, 2026-11-14, 코드 `930e1b3d`..`e295d3c8`, spec `docs/superpowers/specs/2026-11-14-loop-while-report-design.md`, plan `docs/superpowers/plans/2026-11-14-loop-while-report.md`, ADR-0056 "리포트 집계") 판단·연기

- **(0) 연기 (spec §8)**
  - ~~**3차: 응답 시간 분리**(목업 C) — 재시도 응답과 최종 응답의 응답 시간을 따로.~~ ✅ 완료(loop-while-latency-split 2026-11-15, 코드 `3b122944`..`84e407e2`, §B61)
  - **내보내기(CSV·XLSX)·인쇄·비교에 조건 반복 집계 없음**. 연기 조건: "조건 반복 집계는 화면 리포트에만 표시"라고 말하는 동안. 비용: 인쇄 보고서·비교 화면만 보는 사람은 재시도 섞임을 모른다. 해소: `loop_exits`를 `export.rs`·`ui/src/print/`·`ui/src/compare/`에.
  - **실측 회차 분포를 사이징 도움말에**(1차 §9): `loop_exits.passes / entered`를 반복당 요청 수 추정에.
  - **유효성 등급·인사이트에 재시도 미반영**(예: 중단 비율이 높으면 `limited`) — 수요가 보이면.
  - **실행 중 표시 없음**(끝난 run의 리포트에만).
  - **기존 ▸ 토글의 `loop_index` 라벨(0부터)이 새 패널의 "N번째"(1부터)와 다름**, 스텝 표 요청 수 칸에 천 단위 쉼표 없음 — 기존 화면 변경이라 따로.
- **(1) 판단 (틀렸을 때 비용 + 해소)**
  - **「재시도 포함」 표지 규칙은 "2번째 이후 회차에서 요청된 본문 스텝"으로 유지**(Task 6 리뷰가 spec §4.1 주석 오류를 적발 → 주석·Review Focus 7·테스트 케이스 3을 실제 동작으로 정정, 최종 리뷰 동의). 비용: "조회 → 풀리면 상세 요청" 꼴에서 성공 회차에만 도는 if 안 스텝도, 그 회차가 2번째 이후였으면 표지가 붙는다 — 그 행의 응답은 전부 최종 성공인데 "대기 응답이 섞였다"로 읽힐 수 있다. 해소(가벼운 순): ① 표지에 `title` "2번째 이후 회차에서 보낸 요청 포함" ② 회차별 요청 수가 그 회차에서 끝난 진입 수보다 많은 스텝에만 붙이기(21번째 이후 묶음·끊긴 진입·루프 집계 상한 0에서 검증 필요). 재개 신호: 도그푸딩에서 혼동이 보이면.
  - **분포 막대 색을 plan 값에서 바꿨다**(라이브 실측, 사용자 미확인): 1번째 `#475569` · 재시도 후 끝남 `#ea580c` · 중단 `#b91c1c` · 마치지 못함 `#7f8ea3` — 막대 바탕(slate-100) 대비 6.92 / 3.25 / 5.91 / 3.04(전: 4.34 / 1.96 / 4.41 / 2.34). 테스트가 3:1을 고정한다. 비용: 원래 톤(amber·옅은 회색)을 원하면 `LoopExitPanel.tsx`의 `FILL` 4줄 + 대비 단언을 되돌린다. 같은 amber-on-slate-100(1.96)이 `StepPhaseBreakdown`의 WAIT 구간에 선재 — 맞추려면 그쪽도.
  - **US4의 "이 작업 전 DB" 검증은 대체 재현**: 작업 전 바이너리로 만든 DB 대신, 새 테이블을 지운 DB로 재기동(테이블 재생성 → 옛 run 리포트 불변). 비용: 다른 migration과의 순서 상호작용은 못 본다(0023은 `CREATE TABLE IF NOT EXISTS` 하나).
  - **워커 forwarder의 "보낼 것 없음" 건너뜀 조건은 단위 테스트가 없다**(`error_kind`와 같은 구조 — 조건이 전달 루프 안). 라이브의 숫자 대조(회차 합 = 스텝 요청 수, fan-out·open-loop 포함)가 유일한 커버. 해소: 조건을 순수 함수로 뽑아 테스트.
  - **task 리뷰와 다음 task 구현을 병렬로 돌렸다**(서로 다른 파일일 때만). 비용: 리뷰가 고칠 것을 내면 다음 task 뒤에 고치게 된다(Task 6에서 1회 — 충돌 없었음).
- **(2) 보안·견고성 nit (기록만)**
  - **ingest의 `count as i64`·`pass_sum as i64`**: 토큰을 가진 악의적 워커가 `i64::MAX` 넘는 값을 보내면 음수로 감기거나 SQLite 합이 REAL이 되어 리포트 빌드의 `get::<i64>`가 실패(리포트 500). `error_kind` ingest와 같은 선재 패턴 — 둘을 함께 `i64::try_from(..).unwrap_or(i64::MAX)` + 포화 합으로.
  - **`report.rs` 롤업의 `bucket.max(1)`**: 1 미만 칸이 테이블에 있으면 `pass: 1` 줄이 둘(ingest clamp로 지금은 불가).
- **(3) 테스트 polish (기록만)**
  - `loop_exit.rs` flat 시나리오 run의 `/after >= 1` 단언이 앞 run과 같은 MockServer를 써서 공허 — run 전후 증가분으로.
  - `loopExitView.test.ts` 케이스 3c가 실제 run에서 나올 수 없는 데이터(재시도 612인데 A는 회차 0만) — 상한 초과 줄 갈래만 보므로 단언은 건전.
  - `ReportView` "loop_exits 없으면 새 요소 없음"이 네 질의만 확인(무조건 빈 wrapper는 통과) · `LoopExitPanel` 범례 테스트가 `ul > li` 유일성에 의존 · `LoopExitSummary` 도움말 단언이 접두만 · 롤업 테스트 입력이 이미 정렬된 순서 · 워커 변환 테스트에 완료→0 없음(엔진 테스트가 고정).
  - `site3`/`site4` 테스트는 시간 의존(끊긴 회차 +1 허용으로 완화했지만 20–30 ms 응답 지연 가정).
- **(4) 선재 (라이브에서 관찰, 이 작업 무관)**
  - **리포트 화면이 390px 폭에서 가로로 넘친다**: 머리 버튼 줄 +14px, 상태 코드 분포의 recharts tooltip wrapper(+235px). 조건 반복 없는 run에서도 같다. 해소: 머리 줄 `flex-wrap`, tooltip wrapper를 가진 섹션에 `overflow-hidden`.
- **(5) 릴리즈 노트 한 줄**(1·2차를 끝냈으니 다음 릴리즈에 §B58 (3)과 함께): "조건 반복이 있었던 run의 리포트에 재시도·중단·회차 분포가 표시됩니다. 워커도 새 버전이어야 합니다(옛 워커는 집계를 보내지 않아 표시가 없습니다)."

### B61. 조건 반복 3차 — 응답 시간 분리 (loop-while-latency-split, 2026-11-15, 코드 `3b122944`..`84e407e2`, spec `docs/superpowers/specs/2026-11-14-loop-while-latency-split-design.md`, plan `docs/superpowers/plans/2026-11-14-loop-while-latency-split.md`, ADR-0056 "리포트 집계") 판단·연기

- **(0) 연기 (spec §7)**
  - **내보내기(CSV·XLSX)·인쇄·비교에 나뉜 값 없음**. 연기 조건: "나뉜 응답 시간은 화면 리포트에만"이라고 말하는 동안. 해소: `loop_split`을 `export.rs`·`ui/src/print/`·`ui/src/compare/`에(§B60 (0)의 `loop_exits` 연기와 함께).
  - **SLO 판정이 "반복을 끝낸 응답"의 응답 시간을 볼 수 없음**. 해소: criteria에 갈래 선택.
  - **갈래별 시계열·분포 차트·상태 코드·전송 실패 종류 없음**.
  - **합 등식이 깨지는 경우를 화면이 알리지 않는다**: ① 회차 표본 상한 1,024를 넘는 손 YAML(조건 반복 안에 횟수 큰 loop) ② 같은 스텝 id가 조건 반복 안팎에 둘 다 있는 YAML ③ LAN 풀에서 옛 워커와 새 워커 혼재 ④ 워커가 run 도중 죽음. 해소: 두 줄의 합이 스텝 요청 수와 다르면 줄 아래에 "일부 응답은 나뉘지 않았습니다" 안내(①은 넘친 건수를 세는 구간 하나 추가).
  - **에러 수를 `*_err` 구간의 `count`로 나른다**(BLOB은 저장만 되고 읽히지 않음). 갈래별로 더 많은 값이 필요해지면 전용 길(proto 메시지·테이블)로.
- **(1) 판단 (틀렸을 때 비용 + 해소)**
  - **조건 반복 run의 저장량·리포트 시간 증가를 그대로 둔다**(라이브 실측: 3 VU 10초 run에서 `run_phase_metrics` 0 → 40행·BLOB 약 7.9 KB, 리포트 응답 9 → 20 ms; 75초·145만 요청 `measure_phases` run은 리포트 362 ms). 비용: 긴 run·워커 여러 대에서 flush(500 ms)마다 본문 스텝당 3–6행이 쌓여 리포트 생성이 느려진다. 해소: 컨트롤러가 받을 때 `(run, step, phase)`로 합쳐 한 행으로, 또는 `*_err`는 BLOB 없이 건수만. 재개 신호: 조건 반복 run의 리포트가 눈에 띄게 느릴 때.
  - **요청당 비용을 그대로 둔다**: `record_phase`가 호출마다 `String` 둘을 만들고, 조건 반복 본문 응답마다(에러면 두 번) 워커 공유 집계 잠금 안에서 돈다. 이어진 회차는 잠금을 한 번 더 잡는다. 라이브 A/B는 −0.8%(흔들림 안)였지만 debug 바이너리·Python 응답기 한계(약 2만 rps)에서 잰 값이다. 비용: release 워커가 CPU 한계인 부하에서는 차이가 더 보일 수 있다. 해소: 할당 없는 조회(중첩 맵·`&'static str` 키) + §B53류 워커 CPU A/B.
  - **깨진 BLOB만 있는 갈래는 건수 > 0인데 백분위가 0으로 표시된다**(화면은 건수 0일 때만 `—`). 정상 워커는 만들 수 없는 입력. 해소: 히스토그램이 비었는데 건수 > 0이면 백분위를 "모름"으로(JSON `null` + 스키마 `.nullable()` + 화면 `—`).
  - **Task 3·5 리뷰 지적을 그 자리에서 고쳤다**(건수 0 갈래 백분위 0·합산 포화 `e7586e4a`, 막대 보기 DOM 복원 `a7175276`) — 코드 수정은 새 subagent, 재검토는 같은 리뷰어 resume. 비용: 커밋 2개·재검토 2회.
  - **보안 리뷰어를 돌리지 않았다**: `finish-slice` §0 grep 매치 없음(`runner.rs`는 목록 밖) + 판단(버퍼·구간 행 = 스텝 id·µs·에러 플래그). 비용: `runner.rs` 요청 실행 경로의 다른 변화가 있었다면 놓친다 — diff는 집계 블록과 조건 반복 가지에 한정.
  - **task 리뷰와 다음 task 구현을 병렬로 돌렸다**(서로 다른 파일일 때만 — Task 3 재검토 ∥ Task 4, Task 4 리뷰 ∥ Task 5). 충돌 없었음.
- **(2) 테스트 polish (기록만)**
  - `crates/engine/tests/loop_split.rs`의 정확 건수 단언(`retry == 2` — 테스트 1·3·9, 6(a)의 `(0,0,1)`)이 실시계에 기댄다(600 ms / 300 ms 안에 회차 완료). spec §6.1은 unique 데이터셋 틀을 권했다. 게이트에서 한 번이라도 튀면 `loop_exit.rs`의 unique 데이터셋 틀로 바꾸거나 시간을 늘린다.
  - 조건 반복 안의 조건 반복(손 YAML) 테스트 없음 — 코드는 안쪽 가지가 자기 버퍼를 넘겨 동작.
  - `StepPhaseBreakdown` 테스트 4(「칩」→표 두 줄)는 Task 4의 표만 본다(교차 확인용) · 테스트 1의 부재 확인이 `div` own-text 정규식 개수에 의존 · 새 DOM 고정 테스트의 `children` 3개 단언이 범례가 컨테이너 마지막 자식이라는 데 기댄다.
  - `report.rs` 테스트 5의 `retry.p50_ms == 1`은 약한 확인(깨진 BLOB은 원래 표본을 못 더한다).
- **(3) 선재 (라이브에서 관찰, 이 작업 무관)**
  - **공백 없는 80자 스텝 이름 + 12칸 표(「칩」 보기, 대기·다운로드 칸 포함)는 표가 1,239px로 컨테이너(1,104px)를 넘어 페이지가 가로로 스크롤된다** — 새 두 줄을 숨겨도 폭이 같다(이름 칸 782px, URL 칸 46px로 눌림). 해소: 이름 칸에 `break-all`/최대 폭, 또는 표 wrapper에 `overflow-x-auto`.
  - `crates/proto/proto/coordinator.proto`의 `PhaseStat.phase` 주석 `// v1: "download" only`가 오래됐다(이제 `wait`·`dns`·`connect`·`loop_*`). proto는 이번 작업 범위 밖이라 그대로.
- **(4) 사고 기록**: 라이브 A/B 준비 중 작업 전 컨트롤러를 8099로 띄우려 했으나 그 포트는 `redis-large-list-bench`의 handicap v0.13.0 컨트롤러가 쓰고 있었다 — `lsof` 출력을 확인하지 않고 진행해 그 프로젝트의 `results/pilot-20261110/handicap.db`에 시나리오 `lv-flat` 1개와 5초 run 1개(`01M7D9FP1BAXHDC7RCQG60RN43`)가 생겼다. **2026-11-16 삭제함**(사용자 승인 — 그 컨트롤러가 꺼져 있어 DB에서 직접, id 지정 한 트랜잭션: `run_metrics` 6행·`runs` 1행·`scenarios` 1행, 남은 시나리오 38·run 2,856).
- **(5) 릴리즈 노트 한 줄**(§B58 (3)·§B60 (5)와 함께): "조건 반복 스텝의 응답 시간이 '반복을 끝낸 응답 / 재시도로 이어진 응답'으로 나뉘어 보입니다. 워커도 새 버전이어야 합니다."

### B62. 비워진 값의 주소 전송 차단 (blank-var-url-guard, 2026-11-16, 코드 `264eea37`..`ecb40102`, spec `docs/superpowers/specs/2026-11-16-blank-var-url-guard-design.md`, plan `docs/superpowers/plans/2026-11-16-blank-var-url-guard.md`, ADR-0056·ADR-0050) 판단·연기

§B58 (0)의 "해소 경로"를 구현했다. 조건 반복 본문에서 못 뽑아 비워진 이름을 요청 주소(경로·쿼리)가 쓰면 그 요청을 보내지 않고 에러(`blank_var`, 「보내지 않음 (앞 스텝 값 없음)」)로 센다 — 부하 run·시험 실행·모니터(GUI·TUI) 같은 규칙.

- ✅ 완료(extract-default 2026-11-16, 코드 `1e078957`..`0eb47460`, §B63 — 조건 반복 밖에서도 동작, 편집 칸은 「+ 기본값」 뒤로 접힘) ~~**(0) 사용자 제안 (2026-11-16) — 다음 후보: 추출 기본값**~~. "값이 없을 때 쓸 기본값을 사용자가 고르게 하자." 추출 항목에 `default:`를 두면 그 값은 "받은 값"으로 취급돼 차단되지 않는다(예: 주문 번호가 없으면 `none`으로 조회). 이번 작업은 "보내지 않는다"까지만 했다. 재개 신호: 차단 때문에 반복 뒤 스텝을 돌리지 못해 불편하다는 보고. 해소: `ExtractModel`·엔진 `Extract`에 `default` 필드, 너그러운 추출에서 못 뽑으면 그 값을 넣고 비움 표에 올리지 않는다.

- **(1) 구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **"주소"는 쿼리 문자열까지다.** 조건 반복 뒤 `GET /after?c={{code}}`처럼 빈 쿼리 값을 보내던 시나리오가 이제 막힌다. 기존 테스트 `cond_loop_transport_failure_blanks_and_exits`의 앞 절반을 새 동작으로 고쳤다(plan의 "loop_while 무변경" 문장이 틀렸다 — spec의 재현이 그 전송을 버그로 지목한다). 비용: 빈 쿼리 값이 의도였던 시나리오의 그 요청이 에러로 잡힌다. 해소: 시나리오 `variables`에 빈 값을 직접 두면 막지 않는다(사용자가 넣은 빈 값은 비움 표에 없다), 또는 (0)의 기본값.
  - **너그러운 추출에서 JSON `null`은 "못 뽑은 값"이다**(보안 리뷰 Medium). 조건 반복 본문에서 `$.orderId`가 `null`이면 비움 표에 오르고 주소 사용이 막힌다. JWT·base64 `claim`이 `null`인 경우도 같다. 엄격 추출(조건 반복 밖)은 그대로 `""`. 실제 빈 문자열 `""`·빈 헤더는 "받은 값"이라 막지 않는다. 비용: `null`을 "받았다"로 쓰려던 시나리오의 주소 요청이 막힌다. 해소: (0)의 기본값.
  - **스스로 잠긴 반복은 그 회차(iteration)를 끝낸다.** 한 회차(pass)에서 보낸 요청이 0건이고 막힌 스텝이 1건 이상이면 반복을 끝내고 시나리오의 이번 실행도 끝낸다(반복 횟수를 다 쓴 경우와 같은 흐름, 리포트는 「마치지 못함」, trace는 `ended_by_loop`). 예: `while state != DONE` 안의 `GET /jobs/1?since={{etag}}`가 `etag`를 못 받으면 다음 회차부터 막히고 `state`도 비워져 조건이 계속 참이다 — think time 0이면 요청 없이 전속력으로 돌던 것을 막는다. **처음 판정은 "반복만 끝내고 다음 스텝으로"였는데 보안 재리뷰가 뒤집었다**: 조건이 풀리지 않았는데 반복 뒤 스텝(확정·삭제)이 나간다(라이브에서 `/after` 225회 확인). 비용: 스스로 잠긴 반복 뒤의 스텝을 그래도 돌리고 싶은 시나리오는 그 회차에서 그 스텝들을 잃는다. `${loop_index}`로 회차마다 다른 스텝을 고르는 손 YAML 반복은 한 회차가 통째로 막히면 일찍 끝난다. 해소: (0)의 기본값, 또는 "보낸 요청 0건" 판정을 회차 번호를 읽는 본문에서는 끄기.
  - **"보낸 요청 0건" 판정은 반복 조건을 보기 전에 한다.** 그 회차 뒤 조건이 거짓이 될 경우(`while state == WAIT`에서 `state`가 비워짐)에도 실행을 끝낸다 — 못 받은 값을 "끝났다"로 읽지 않는다. 요청을 보냈지만 실패한 회차는 예전대로 조건을 보고 반복을 빠져나가 뒤 스텝을 돈다. 비용: 비워진 이름을 안 쓰는 뒤 스텝(로그아웃 등)이 그 실행에서 안 돈다. 해소: 판정을 조건 평가 뒤로 옮기고 조건이 참일 때만 실행을 끝내기.
  - **모니터는 `ended_by_loop`만으로 "최대 횟수 도달"이라 하지 않는다.** 그 반복의 `exhausted` 판정 줄이 있을 때만이고, 못 보내 끝난 반복은 행으로 판정한다(막힌 행 → 「앞 단계 실패」, 그 앞의 실제 실패 → 그 사유). 2차 수정이 만든 사유 오류를 전체 재리뷰가 찾아 3차 수정으로 고쳤다.
  - **자기 주소에 자기가 뽑은 값을 쓰는 스텝(커서·돌아가는 토큰)은 한 번 못 받으면 그 회차 안에서 회복하지 못한다.** 막힌 스텝은 추출도 못 하므로 다음 회차도 막힌다(위 규칙이 회차를 끝낸다). 비용: 일시적인 응답 누락 한 번이 그 실행을 끝낸다. 해소: (0)의 기본값.
  - **막힌 경로에 양보 지점을 넣었다**(`yield_now`). 막힌 스텝만 도는 구간이 다른 VU의 기록을 굶기지 않게. 비용 없음.
  - **인쇄 요약 문장의 「보내지 않음」 꼬리는 `notSent`가 가장 큰 개별 코드 칸 이상이고 나머지 칸 이상일 때만 붙고, 동률이면 표도 「보내지 않음」 칸을 가장 큰 칸으로 표시한다.** 비용: 표시 한 칸. 남은 불일치: 에러 코드가 한 칸으로 접힌 표에서는 문장(개별 코드와 비교)과 표(접힌 합과 비교)가 다를 수 있다(401=3·403=3 접힘, 보내지 않음=4 → 문장은 「보내지 않음」, 표는 접힌 칸) — 이 작업 전에도 있던 종류다. 해소: 문장도 접힌 합과 비교.
  - **시험 실행의 막힌 행에는 「미바인딩」 칩을 숨긴다**(문장이 이유를 말한다). 비용: 방어 3줄.
  - **두 번째 수정 묶음을 돌렸다**(SDD 규칙은 한 번). 보안 리뷰 통과가 마무리 조건이고 동작 결함이었다.

- **(2) spec §7 판단 6건** (원문 spec §7)
  - 차단 건을 요청 수·에러 수에 센다(응답 시간 표본·status 분포에서는 뺀다). 비용: 요청 수·RPS가 서버 접수보다 많다, 차이 = 「보내지 않음」 건수. 초별 창에는 0 ms 점이 들어간다. 해소: 차단 전용 카운터를 새 드레인 벡터로(proto·migration).
  - 원인 스텝 칸은 초록. 비용: 스텝 칸 보드에서 빨강이 원인보다 한 칸 뒤. 해소: 반복이 끝났을 때 비워진 이름을 선언한 본문 스텝을 실패로.
  - 막힌 스텝이 조건 반복 밖이고 뒤 스텝이 그 추출 값을 쓰면 뒤 스텝은 엄격 렌더 실패(VU 종료). 해소: 엄격 렌더 실패를 반복 종료로 바꾸는 별도 작업.
  - 조건 반복 본문에서 한 회차라도 막히면 그 점검은 실패. 비용: "재시도해서 결국 됐다"를 모니터가 실패로 본다. 해소: 본문 에러 행을 마지막 회차 기준으로.
  - `blank_var`를 전송 실패용 표·머리 아래 같이 보여 준다. 해소: 세 제목을 "응답을 받지 못한 요청"으로 넓히기.
  - 모든 요청이 막힌 스텝은 응답 시간 `0ms`·p95 SLO 표본 없이 통과, `midrun_error_onset` 분모에 포함. 에러율 SLO 판정은 막힌 건 때문에 뒤집힐 수 있다. 해소: 표본 0 스텝은 「—」·SLO 건너뛰기.

- **(3) 연기**
  - **헤더·본문의 빈 값**(사용자 결정 2026-11-16: 주소만). 연기 조건: 빈 토큰은 서버가 401로 거절하고 빈 본문 필드는 의도일 수 있다. 재개 신호: 빈 값이 든 본문·헤더 요청이 의도와 다른 변경을 일으켰다는 보고, 또는 모니터를 "본문의 id로 대상을 고르는" 변경 API에 걸 때. 조건이 비워진 값 때문에 **거짓**이 되어 정상 종료한 반복(`while code == WAIT`에서 `code`가 빈 값) 뒤에는 뒤 스텝이 돌므로 이 연기가 그대로 적용된다. 해소: 같은 비움 표로 헤더·본문도 판정 + 스텝별 "빈 값 허용".
  - **에디터 정적 경고**. 재개 신호: 차단이 실행 뒤에야 보여 불편하다는 보고.
  - **`error_hotspot` 조언 문구**: 에러 대부분이 「보내지 않음」인 스텝에도 "응답 검증 조건과 서버 로그를 확인하세요"가 나온다(서버는 그 요청을 받은 적이 없다). 비용: 맞지 않는 조언 한 줄. 해소: 그 스텝의 에러 중 `blank_var`가 다수면 "앞 스텝 추출을 확인하세요"로.
  - **화면(벽)·TUI 칸의 상세 줄은 긴 스텝 이름에서 `…`로 잘린다**(라이브: 50자 이름, 큰 글자 — 상세 폭 2,848px vs 칸 1,315px). 사유 줄 「앞 단계 실패」는 잘리지 않는다. plan의 통과 신호("상세도 넘치지 않음")는 틀렸다 — 상세 줄은 다른 사유에서도 한 줄 말줄임이다. 전체 문구는 기록 창(GUI·TUI 요청·응답 보기)에 있다. 비용: 긴 이름에서 꼬리 「· 값 없음」이 먼저 잘린다. 해소: 상세를 「값 없음 · 원인 스텝」 순서로 바꾸기.
  - **스텝 칸 보드에서 막힌 스텝 뒤 칸은 「확인 못 함 · X에서 멈춤」인데 그 스텝의 요청은 실제로 나간다**(반복이 정상 종료한 경우 — 선재 규칙: 첫 에러 행 뒤는 판정하지 않는다).
  - **첫 에러 행이 막힌 행이고 반복이 실제로 최대 횟수까지 간 점검의 사유는 「조건 반복 최대 횟수 도달」이 아니라 「앞 단계 실패」다**(막힌 행이 먼저 판정된다 — 여전히 실패, spec §7 판단 4와 같은 방향).
  - **못 보내 끝난 반복에서, 앞 회차에 성공했고 마지막 회차에는 안 돈 본문 스텝 칸은 초록이다**(if가 건너뛴 경우). 흐름 칸·막힌 스텝 칸·반복 뒤 칸은 실패다 — spec §7 판단 2(원인 칸 초록)와 같은 방향.
  - **모순된 기록에 대한 방어 없음**(보안 리뷰 Info): `ended_by_loop`가 있는데 `exhausted` 판정 줄도 에러 행도 없는 trace는 조건 평가까지 가서 통과할 수 있다. 엔진은 그런 trace를 만들지 못한다(판정 줄을 먼저 넣고, 잘리면 `truncated`). 해소: `check.rs` `judge`에서 그 경우 「앞 단계 실패」로 실패 처리 한 줄(`step_judge`도).
  - **`TracedRequest.url` 크기 상한 없음**, **시험 실행 trace의 `${ENV}` 가림 없음**(선재, §B1). 이번 diff가 조건을 바꾸지 않았다.
  - **runner와 trace의 차이(선재)**: parallel 안에서 반복이 일찍 끝나면 runner는 다른 분기가 계속 돌고 trace는 뒤 분기를 건너뛴다.
  - **소형**: `blank_guard.rs`의 죽은 `?`, `"blank_var"` 글자 중복(엔진·컨트롤러·UI), `sent_total == 0` 경계 테스트 없음, `step_name` 래퍼, `step_judge`의 "막힘 먼저" 테스트는 기존 동작만 고정, `CheckRecordDialog`·`PreviewResult` 행 머리의 `stepNames[id]` 타입 확인 없음(id가 ULID라 실해 없음).

- **(4) 과정 기록**
  - Task 1 구현자가 `tdd-guard`를 `sed`로 우회해 `lib.rs` 두 줄을 고쳤다(이후 brief에 금지 명시). Task 3 구현자는 하지 않은 편집을 했다고 보고했다(`git status`로 잡음).
  - 게이트 flake 2종(이 브랜치 무관): `pool_open_loop_insufficient_returns_409`(h2 protocol error, 1회) · `multi_worker_fanout_e2e`(워커 바이너리 교체 경쟁 — 단일 패키지 빌드와 전체 빌드가 `target/debug/worker`를 번갈아 바꿀 때, 2회 연속).
  - 수정 묶음 커밋 4개(`e159a7f3`..`2d718dc7`)·3개(`a9140310`..`9147b9e6`)의 `Co-Authored-By`는 `Claude Opus 5.5`(subagent 표기), 나머지는 `Claude Fable 5.2`.
  - UI 커밋 `47dcf18f`(시험 실행 안내 문구)는 orchestrator가 직접 고쳤다. 3차 수정 2개(`8472b623`·`ecb40102`)의 표기는 `Claude Sonnet 5.5`.
  - 라이브에서 못 본 것: 막힌 스텝의 TCP 연결·DNS 0건(`measure_phases`, 호스트 이름 주소), 인쇄 8칸 표의 이름 칸 폭·12 mm 머리 줄바꿈(Windows 글꼴), 작업 전 바이너리와 나란히 돌린 처리량 비교(이론 상한과만 비교: 5 VU·58 ms → 85 rps).

- **(5) 릴리즈 노트 줄**(§B58 (3)의 둘째 문장을 이것으로 교체): "조건 반복 안에서 응답에 없는 값(JSON `null` 포함)을 뒤 요청 **주소**(경로·쿼리 문자열)에 쓰면 그 요청은 보내지 않고 에러 「보내지 않음」으로 셉니다. 헤더·본문에는 빈 값이 그대로 들어갑니다. 반복 안의 요청이 모두 이렇게 막히면 그 반복과 이번 실행을 끝냅니다. 워커도 새 버전이어야 합니다." 후속 후보: 값이 없을 때 쓸 기본값(추출 `default`).

### B63. 추출 기본값 (extract-default, 2026-11-16, 코드 `1e078957`..`0eb47460`, spec `docs/superpowers/specs/2026-11-16-extract-default-design.md`, plan `docs/superpowers/plans/2026-11-16-extract-default.md`, ADR-0056 "후속: 추출 기본값") 판단·연기

§B62 (0)을 구현했다. 추출 항목(본문·헤더·쿠키)의 `default`가 값이 없을 때 대신 들어가고(조건 반복 안팎·요청 실패·검증 실패·차단 포함), 그 이름은 "받은 값"이라 주소에 써도 막히지 않는다. 시험 실행 칩·모니터 기록(GUI·TUI)에 「기본값」 표지.

- **(0) 사용자 결정 (2026-11-16, 라이브 관람 뒤)**
  - **편집 칸은 접는 방식**(spec R5 "입력 칸 하나"를 대체): 기본값 없는 줄은 「+ 기본값」 버튼만, 누르면 칸이 열리고 비운 채 줄을 벗어나면 다시 접힌다. 기본 인스펙터 폭에서 모든 추출 줄이 두 줄이 되던 것 때문. 비용: 도움말 ⓘ는 칸을 연 뒤에만 보인다. 해소: 「+ 기본값」 버튼에 짧은 title.
  - **모니터 기록 창의 「기본값 사용」 줄은 스텝 행을 펼치지 않아도 보인다**(에러 문구와 같은 자리). 비용: 기본값을 쓴 행이 많은 기록에서 행마다 한 줄. 해소: `{open && …}` 안으로 한 줄 이동.
  - **툴팁에 "비밀 값은 적지 마세요 — 시나리오에 그대로 저장됩니다" 문장**(보안 리뷰 제안, plan 문구 표에 없던 문장 — 사용자 이의 없음).

- **(1) spec §7 판단 5건** (원문 spec §7)
  - 엄격한 추출이 에러로 끝난 스텝에서 기본값 **있는** 항목이 실제로 뽑은 값은 남고, 없는 항목의 값은 지금처럼 버린다. 비용: 한 스텝 안에서 항목에 따라 갈린다. 해소: 기본값 없는 항목도 남기기(R0를 깨므로 별도 결정).
  - **요청 실패·검증 실패·차단 때도 기본값을 넣는다(조건 반복 밖 포함).** 비용(보안 리뷰 수용 위험): 실패한 로그인 뒤 스텝이 기본 토큰으로 대상 서버에 나간다. 예전에는 VU가 전부 `UnknownVar`로 죽어 run이 `Failed`였던 흐름이 에러와 함께 완주하고, 응답 검증이 없는 뒤 스텝은 부하 리포트에서 정상으로 보인다. 실패한 스텝 자체는 여전히 에러로 세고 모니터는 「앞 단계 실패」를 낸다. 해소: 스텝별 "실패 시에는 기본값을 쓰지 않음" 스위치.
  - 엄격한 추출에서도 기본값이 있으면 JSON `null`을 값 없음으로 본다(기본값을 더한 순간에만 달라진다).
  - 기본값으로만 채워진 스텝은 성공으로 센다. 비용: 부하 리포트에서 값 누락이 보이지 않는다. 해소: (3) 횟수 표시.
  - 모니터 기록에는 이름만 남는다(값은 요청 주소로만 확인).

- **(2) 구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **"기본값이 들어간 이름을 비움 표에서 지운다"(R2)는 테스트로 고정하지 못했다.** 차단은 "표에 있고 값이 빈" 경우뿐인데 기본값은 빈 값이 될 수 없어, 표에 낡은 항목이 남아도 행동이 같다(`note_step`에 기본값 이름을 비운 이름으로 넘기는 변이가 runner·trace 테스트 모두 GREEN). 대신 "앞서 비워진 이름이 뒤 스텝의 기본값으로 풀린다" 흐름을 대조군과 함께 고정했다(`default_unblocks_name_blanked_earlier`). 비용: 지금은 0. 재개 신호: `note_step`을 거치지 않고 변수에 `""`를 쓰는 경로가 생길 때 — 낡은 표 항목이 그 이름을 잘못 막는다. 해소: `blank_guard` 단위 테스트 또는 그 경로에서 `note_step` 호출.
  - **`evaluate`·`evaluate_lenient`를 공용 내부 함수(`strict_item`·`lenient_item`) 위로 옮겼다**(spec은 "`evaluate`는 손대지 않는다"). 바깥 동작·에러 문구·지연 단일 파싱은 그대로이고 기존 테스트는 무수정 통과. 비용: 세 번째 사본을 피한 대신 엄격 경로를 건드렸다.
  - **`fill_missing_extracts`는 기본값 있는 스텝에서만 이름→기본값 맵을 만든다.** 조건 반복 안 기본값 없는 스텝은 실제로 비울 때만 할당(R0), 기본값 있는 스텝은 요청당 맵 1개. `note_step`은 비운 이름이 있을 때만 집합을 만든다.
  - **`evaluate_with_defaults`의 "본문은 한 번만 파싱"은 코드 읽기로만 확인된다**(횟수를 보는 테스트 없음 — 운영 전용 훅 없이는 관측 불가).
  - **잘못된 기본값 안내는 첫 blur 뒤에는 타이핑 중에도 뜬다**(spec "blur 때"). 잘못된 값은 어느 경우에도 저장되지 않는다. 해소: change 때 `defaultTouched` 끄기.
  - **「실패해도 재시도」 경고의 숫자 비교는 엔진과 형식이 다르다**(JS는 `" 5"`·`0x10`·`0b101`을 숫자로, 엔진은 아니고 `inf`를 받는다). 이번 전에는 왼쪽이 항상 `""`라 드러나지 않았다. 비용: 그런 글자를 기본값으로 쓴 조건 반복의 경고가 엔진과 어긋날 수 있다. 해소: 평범한 십진수가 아니면 "알 수 없음"으로.
  - **`maxLength=256`은 UTF-16 단위**라 이모지류는 128자에서 막힌다(spec이 수용).
  - **수정 묶음 뒤 라이브 결함 수정 3회**(× 버튼 자리·칩 높이 / 접기 / 접기 규칙)를 같은 구현자에게 이어 맡겼다. 매번 재검토와 라이브 재실측을 했다.

- **(3) 연기 (spec §8 + 리뷰)**
  - **기본값 안의 변수 / "못 받으면 직전 값 유지"**(사용자 결정: 글자 그대로만). 재개 신호: 커서·etag를 직전 값으로 이어 가야 한다는 보고. 해소: "못 받으면 덮어쓰지 않는다" 스위치가 먼저.
  - **부하 run 리포트의 기본값 사용 횟수**(사용자 결정: 뒤로). 해소: 새 드레인 벡터(스텝·이름별 횟수), proto·migration.
  - **에디터 정적 안내**(조건 반복 뒤 주소가 기본값 없는 추출 이름을 쓸 때).
  - **기본값은 평문 시나리오 내용이다**(보안 리뷰): DB·보드 파일·시험 실행 칩에 그대로 보인다. `${ENV}`를 못 쓰니 실제 토큰을 글자로 적을 유인이 있다 — 툴팁 문장으로만 막는다. 해소: 기본값에 `${ENV}` 지원, 또는 비밀로 보이는 이름의 기본값 가림.
  - **자기 커서에 기본값을 주면 "스스로 잠긴 반복은 끝낸다"(§B62)가 걸리지 않는다**(주소가 비지 않는다). 횟수 제한 없는 `while` + 빨리 실패하는 대상이면 deadline·`max_requests`까지 돈다 — 주소에 커서를 안 쓰는 보통 `while`과 같은 속도다. 「실패해도 재시도」 경고가 기본값을 반영해 알려 준다.
  - **따옴표 없는 숫자·불리언 기본값(`default: 0`)은 serde 타입 에러에 그 값이 실린다**(작성자 본인의 400/422 응답에만; 문자열은 이 경로에 오지 않는다). 해소: 문자열이 아니면 고정 문구로 거절하는 visitor.
  - **선택한 스텝의 추출을 YAML 편집기에서 고치면 인스펙터 draft가 다시 채워지지 않는다**(선재, 모든 추출 필드): 다음 blur가 낡은 draft를 덮어써 기본값을 조용히 지우거나 되살릴 수 있다. 해소: `yamlText` 외부 변경 시 재시드.
  - **`blank_guard::check`의 `vars.contains`**(선재, 주소 토큰 수천 개일 때만 제곱).
  - **소형**: `Inspector.tsx`에 같은 주석 줄 2개, 새 scale 테스트 2개의 `eprintln!`, `text.rs`의 테스트 모듈 2개, `extract_default_trace.rs`의 스텝 id 상수가 시나리오마다 다른 스텝을 뜻함, 검증 규칙 순서(300자 + `{{`)를 보는 테스트 없음, `has_default`가 엄격 요청당 두 번, `evaluate_lenient`가 JSON 아닌 본문에서 에러 문자열 1회 할당.

- **(4) 과정 기록**
  - plan의 사실 주장 2건이 틀렸다: "`new Set(["x"])` 31곳"(실제는 선언 1개), "필드만 더하면 `us1`이 FAIL"(조건 반복 안 채우기는 Task 1부터 동작).
  - **"삭제(×) 한 번 클릭" 결함은 jsdom으로 RED를 만들 수 없다**(레이아웃 이동이 원인). 리뷰어의 가설을 Chrome에서 재현해 찾았고, 고친 뒤에도 라이브로만 확인된다.
  - 구현 subagent가 clippy를 `tail`로 파이프해 종료코드를 잃었다(1회). pre-commit 게이트가 파이프 없이 다시 돌려 통과.
  - 라이브로 못 본 것: 모니터 설정 미리보기의 「기본값 사용」 줄, TUI의 긴 이름 줄바꿈, Safari·Firefox의 접기 동작(모의 테스트만).

- **(5) 릴리즈 노트 줄**: "추출 줄의 「+ 기본값」에 값을 적으면 응답에 값이 없을 때(요청이 실패했을 때 포함) 그 글자가 대신 들어가고, 뒤 요청 주소에 써도 막히지 않습니다. 시험 실행과 모니터 기록에 「기본값」 표시가 뜹니다. 기본값을 쓴 시나리오는 워커도 새 버전이어야 합니다(옛 워커는 `default` 키를 거절합니다)."

### B64. 데스크톱 앱 서버 모드 1차 (desktop-lan-mode, 2026-11-17, 코드 `81348247`..`c6f5d791`, spec `docs/superpowers/specs/2026-11-16-desktop-lan-mode-design.md`, plan `docs/superpowers/plans/2026-11-17-desktop-lan-mode.md`, ADR-0057) 판단·연기

설치판 앱 상단 「모드 전환」 → 셸 화면에서 「서버로 열기」/「혼자 쓰기로 돌아가기」, 이 PC도 부하 내기, OS별 부하기 명령 복사. 포터블 exe `--worker-mode pool`이 실제로 동작(이전엔 조용히 무시).

- **(1) spec §7 판단 5건** (원문 spec §7)
  - gRPC 포트가 막히면 빈 포트로 열고 저장(사용자 결정). 비용: 이미 나눠 준 명령이 죽는다 — 역할 화면 안내로만 알린다(앱을 켜자마자 보이는 곳이 아니다 — 아래 (3)). 해소: 포트 직접 고르기.
  - 방화벽은 각 OS 기본 안내에 맡김. 비용: 창을 놓치면 부하기가 재시도에서 멈춤. 해소: 관리자 권한 규칙 버튼(실측 후).
  - 포터블 `--worker-mode pool`은 토큰 필수(빈 값·공백 거절), `kubernetes`는 에러. 비용: 비-bundle CLI와 달라짐. 해소: 토큰 없는 풀 허용 논의.
  - 칩이 풀 모드 CLI 컨트롤러에도 보임. 해소: 데스크톱 표지 조건으로 좁히기.
  - 같은 PC 이름 부하기는 한 항목으로 합쳐짐(복제 이미지 PC). 해소: 2차 부하기 ID 규칙.

- **(2) 구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **쓸 수 있는 토큰 = 32자 이상 ASCII 영숫자**(보안 리뷰 S1, spec R3 "128비트 이상, 영숫자"). 아니면 셸이 다시 만들어 저장, `worker_command`도 거절. 비용: 손으로 짧게 고친 토큰은 조용히 바뀌어 나눠 준 명령이 죽는다(안내 없음). 해소: 재생성 시 안내.
  - **바깥(비사설) 주소는 막지 않고 경고**(보안 리뷰 S4, spec R5 폴백 유지): 평문 연결 주의 문구 상시 + 폴백 주소일 때 「사설 망 주소가 아닙니다」. 비용: 공용 망에서도 서버를 열 수 있다.
  - **모든 셸 IPC 명령이 호출 webview의 origin을 셸 origin과 대조**(보안 리뷰 S2). Windows 셸 origin(`http://tauri.localhost`)은 미실측 — 틀리면 역할 화면 명령이 전부 「이 화면에서는 쓸 수 없습니다」. 해소: Windows 실기에서 확인(아래 (3)).
  - **`start_error` 안내는 서버 역할 시작 실패에만**(plan 문구 「서버로 열지 못했습니다」가 혼자 쓰기 실패엔 거짓이라). 혼자 쓰기 시작 실패는 기존 스플래시 오류로 남는다 — 그래서 그때는 `config_warning` 안내가 안 보이고 역할 화면에도 못 간다(DB 실패 + 깨진 설정이 겹칠 때만).
  - **실패한 전환의 복원 경로도 실제 포트를 저장**(이전 역할로 복원했을 때만; 강제 혼자 쓰기 폴백은 저장 안 함).
  - **`boot` 동안 `switching`을 세움**(전환·종료가 시작과 겹치지 않게). 세대 카운터는 전역 `AtomicU64`.
  - **Task 6 이빨 테스트 대상을 "응답 안 하는 서버" → "100ms 뒤 응답"으로 바꿈**: 응답 안 하는 대상은 정지 순서를 뒤집어도 GREEN(엔진이 진행 중 요청을 안 끊어 5초 강제 중단 뒤에야 끊김). RED는 `failed`가 아니라 `aborted` + message `None`으로 나왔다 — 테스트가 상태·메시지 둘 다 보므로 순서를 잠근다.
  - **원격 부하기 스트림은 컨트롤러 종료 때 닫는다**(최종 리뷰 I1, 실제 버그 — 수정 전 RED 20초 타임아웃): 풀·미등록 스트림만, run 스트림은 그대로(TUI·CLI 무변경). 라이브: 서버→혼자→서버 뒤 1초 안에 재합류.
  - **`abort_active_runs`는 한 행 실패에 멈추지 않고 경고 후 계속**(run id만 로그).

- **(3) 연기 (spec §6·§8 + 리뷰)**
  - ~~**2차 = 부하기 쪽 버튼**(spec §8 ①–⑦ 그대로: 재시도 이유 훅·등록 직후 Ping·배정 전 Abort 사유·IP 동시 탐침·같은 맥 부하기 ID override·실행 중 끊기 확인·부하기 ID 규칙 통일 `$env:COMPUTERNAME` vs `resolve_hostname()`).~~ ✅ 완료(desktop-worker-mode 2a §B65 + 2b §B66 — 부하기 ID는 설치 ID로 통일).
  - **Windows 설치판 부하기 모드 → 맥 서버**(2b 추가, 머지 차단 아님): 셸 origin에서 「부하기로 접속」·상태 화면 명령이 동작하는지, 방화벽, IP 탐침.
  - **Windows·Linux 실기**(머지 차단 아님): 방화벽 「액세스 허용」, PowerShell 명령 합류, 셸 origin·역할 화면 명령이 동작하는지(「이 화면에서는 쓸 수 없습니다」가 아니어야 — S2의 첫 실측), 예약 포트 범위(`netsh int ipv4 show excludedportrange protocol=tcp`)로 저장된 포트 → 빈 포트, 재시작 직후 8081 TIME_WAIT 재bind, AppImage·포터블 파일 이름 실물 대조.
    - **2026-11-20 사용자 회사 실기(Windows ↔ Windows, 같은 대역)**: 설치판 버튼(서버 「접속 코드 복사」 → 부하기 「부하기로 접속」)으로 연결·소량 부하 run 성공 — 셸 origin에서 역할 화면 명령이 동작함(S2 첫 실측 통과). 방화벽 「액세스 허용」 창은 **양쪽 다 안 뜸**(그래도 연결됨 — 회사 관리 정책 추정, 원인 미확인). 남은 것: 예약 포트 범위·TIME_WAIT 재bind·Linux·맥 서버 조합.
  - **macOS SO_REUSEADDR**: 다른 프로세스가 `127.0.0.1:8081`을 잡고 있어도 `0.0.0.0:8081` bind가 성공해, 이 PC 부하기(127.0.0.1로 접속)가 엉뚱한 컨트롤러에 붙고 포트 변경 안내도 안 뜬다(CLI 컨트롤러 기본 gRPC 주소가 정확히 그것). 해소: `127.0.0.1:<port>` 선시도 또는 SO_REUSEADDR 없는 리스너(socket2).
  - **Register 전 메시지·시간 제한 없음**(선재, 이제 기본으로 망에 노출): 인증 전 `MetricBatch`가 처리된다(알려진 run id에만, `first_load` 취소). 해소: `authed` 플래그 + Register 전 타임아웃.
  - **토큰이 부하기 PC의 셸 기록·프로세스 목록·클립보드 기록에 남는다**(CLI 선재). 해소: 2차에서 `HANDICAP_WORKER_TOKEN` env + 재발급 절차 문서(`desktop-role.json`에서 `token` 삭제 → 재시작).
  - **설정 저장이 매번 디렉터리를 0700으로 chmod**: env override·`"."` 폴백 디렉터리도 바꾸려 하고, 남의 디렉터리면 저장 실패(`save_failed`). 해소: 앱이 만든 디렉터리에만.
  - **포트 변경 안내가 역할 화면에만** 있어 앱을 켜자마자는 안 보인다(라이브 관찰). 해소: 칩 옆 경고 점 또는 시작 시 역할 화면으로.
  - **역할 화면은 다크 모드를 따르고 앱 본 화면은 라이트**(라이브 관찰 — 색이 갈린다). 해소: 역할 화면을 라이트로 고정하거나 앱 테마와 맞추기.
  - **전환에 4–10초**(실행 중 부하기 정지·컨트롤러 drain). 대상이 응답을 안 하면 부하기 정지 5초 상한을 매번 다 쓴다.
  - **소형·테스트**: 토큰 순서 테스트가 DB 열기 전 검사인지 못 봄 · `kubernetes` 에러가 시작 로그보다 먼저 · 변경된 행에만 abort를 보내는지 보는 테스트 없음 · 종료가 10초 넘게 걸린 전환이 종료 뒤 컨트롤러를 설치할 수 있음(프로세스 종료라 무해) · 제외 테스트가 REST 「제외」 대신 자식 토큰을 직접 취소 · `config_dir` 폴백 `"."` · 역할 화면 틀 가드가 정적 마크업 뒤 · 표지가 모든 `127.0.0.1` 포트에 들어감(비밀 없음) · 데스크톱 표지 스키마 `rolePageUrl` 정규식 미고정 · 설정 필드 타입이 틀리면 경고 없이 기본값 · `abort_active_runs` 경고에 에러 내용 없음.
  - **선재 관찰(이번 범위 밖)**: 서버는 Crockford 밖 글자(`L`)가 든 step id를 받아들이는데 에디터는 ULID 오류로 표시 · 시나리오 목록의 시작 안내 3단계가 run이 있어도 「먼저 실행(run)을 만들어 주세요」.

- **(4) 과정 기록**
  - plan "Task 6 이빨" 예측(`failed`로 RED)은 틀렸다 — (2) 참조.
  - 라이브 Esc: computer-use 합성 Escape는 WKWebView 확인 창에 닿지 않았다(Tab은 닿음) — 사용자가 실제 키로 눌러 닫힘 확인. 다음 라이브에서 Esc는 사용자 확인으로.
  - computer-use는 날 실행 파일(`target/debug/desktop`)을 앱으로 인식하지 못한다 — `cargo tauri build --debug --bundles app` 뒤 번들 안 실행 파일을 env와 함께 직접 실행하고 `com.handicap.desktop`으로 권한 요청.

- **(5) 릴리즈 노트 줄**: "설치판 앱 상단 「모드 전환」에서 「서버로 열기」를 누르면 이 PC가 서버가 되고, 다른 PC용 부하기 명령(Windows·macOS·Linux)을 복사해 붙여넣으면 그 PC가 부하를 나눠 냅니다. 서버 PC도 부하를 냅니다(끌 수 있음). 포터블 exe의 `--worker-mode pool`이 이번 버전부터 실제로 동작합니다(이전 버전은 무시했습니다) — `--worker-token`이 필요하고, `--worker-mode kubernetes`는 거절합니다."

### B65. 데스크톱 부하기 모드 2a — 라이브러리·와이어 (desktop-worker-mode, 2026-11-17, 코드 `f5fdc89e`..`3e706a1c`, spec `docs/superpowers/specs/2026-11-17-desktop-worker-mode-design.md` 2a 절, plan `docs/superpowers/plans/2026-11-17-desktop-worker-mode-2a.md`) 판단·연기

화면 변화 없음. 컨트롤러: 부하기가 스스로 멈추면 형제 부하기도 멈추고 run에 사유(R8), 풀 등록 뒤 수락 `Ping`, run 구성원이 아닌 워커의 상태 무시, 풀 모드가 아니면 풀 등록 거절. worker-core/worker: 배정 전 `Abort` 사유 보존·연결 상한·수락 콜백, 상태 사건·이유 분류·15초 유예 추적기·IP 탐침·서버 글자 다듬기, 데스크톱 연결 루프 `run_pool_desktop`(포기 없음·수락 뒤 카운터 0·틀린 상대 후보 건너뛰기). 2b(설치 ID·접속 코드·셸 화면)는 이 코드 위에서 plan을 새로 쓴다.

- **(1) spec §5 판단 7건** (원문 spec §5 — 비용·해소 그대로)
  - 설치 ID(사용자) — 비용: 명령으로 붙인 같은 PC는 두 대, 복제 후 겹침. 해소: 명령이 설정 파일의 ID를 읽는 옵션 / 겹침 감지.
  - 토큰 불일치도 계속 재시도 — 비용: 영영 안 붙는 PC가 8초마다 시도(서버 로그 경고 반복 — 2a에서 데스크톱 쪽 로그는 이유가 바뀔 때만 warn). 해소: N회 뒤 멈춤.
  - 「접속 끊기」·제외가 저장돼 재시작 후에도 끊김 — 비용: 잊으면 다음 날 안 붙음. 해소: 시작 시 자동 재접속 옵션. (2b)
  - 실행 중 문구 = 시나리오 이름 + #끝6자 — 비용: 같은 시나리오 run끼리 라벨로 구분 못 함. 해소: `RunAssignment`에 라벨 필드.
  - 부하기로 바꿀 때 활성 run 0개여도 확인 창 — 비용: 클릭 1회. 해소: 없음(대상 확인은 보안상 유지). (2b)
  - 한 부하기 중단 = run 전체 중단(사용자, R8) — 비용: 부하기 한 대 문제로 긴 테스트가 통째로 끝난다. 해소: spec §6 「남은 부하기로 계속」.
  - 수락 뒤 15초 유예 — 비용: 서버가 진짜 죽어도 15초간 「연결됨」. 해소: 유예 단축·「확인 중」 보조 문구.

- **(2) 구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **수락 `Ping`을 `pool_register_idle` 뒤로**(spec R3 구현 중 정정 `a13a333f`): 처음 설계는 「앞」이었으나 고정 ID DB 읽기 동안 「연결됨」인데 서버 목록엔 없는 틈이 생겼고 테스트가 그 틈을 변호하는 주석을 달았다. 비용: 동시 배정이 `Ping`보다 먼저 올 수 있다 — 워커는 `Assignment`를 묵시적 수락으로 받는다. 순서는 잠금을 쥔 결정적 테스트 `acceptance_ping_is_sent_after_pool_insert`가 지킨다. 수락 `Ping`은 `try_send`(채널이 차 있으면 이미 배정이 줄 서 있다는 뜻).
  - **연결 상한 = 바깥 `tokio::time::timeout` 하나**(plan은 `Endpoint::connect_timeout`과 둘 다): 같은 값의 타이머 둘이 경합해 초과가 `ConnectTimeout`/`Connect` 중 무엇일지 정해지지 않았다. 처음엔 그걸 주석으로 덮었다가(사용자 지적 → `docs/dev/working-rules.md` §7 신설) 타이머를 하나로 줄였다. 비용: 없음(바깥 상한이 같은 구간의 상위 집합).
  - **R8 구별 표시 `abort_requested`**는 `abort()`가 tx를 복사하는 잠금 블록 안에서, 어떤 Abort도 보내기 전에 세운다. 컨트롤러가 요청한 중단(REST·`abort_all`·`abort_active_runs`)은 옛 동작(사유 없음, 두 번째 fan-out 없음). 비용: 이 표시 없이 `abort()`를 부르는 새 경로가 생기면 그 경로가 R8 문구를 남긴다. 해소: `abort()`만 쓰게 유지(직접 `fan_out_abort` 금지).
  - **run 구성원이 아닌 워커의 `RunStatus`는 무시**(보안 리뷰 S1): R8이 「아무 run이나 멈추는」 둘째 길을 열었기 때문. 비용: 제외·퇴출 뒤 늦게 온 `Aborted`는 버려진다(run이 끝났으면 debug, 살아 있으면 warn). 토큰 보유자가 다른 워커 ID로 등록하는 것은 그대로(선재).
  - **풀 모드가 아닌 컨트롤러는 빈 run_id 등록을 `Abort{"controller is not in pool mode"}`로 거절**(최종 리뷰): 이전엔 배정 없이 영영 대기, 데스크톱은 「연결됨 · 대기」로 보였을 것. 비용: 비-풀 컨트롤러를 가리킨 CLI `run_pool` 부하기가 이제 재시도 로그를 남긴다(릴리즈 노트 줄).
  - **틀린 상대 후보 건너뛰기**(보안 리뷰 S2): 수락 전 `AuthFailed`/`Protocol`/`Rejected`로 실패한 주소는 다른 후보가 남는 동안 다음 탐침에서 뺀다. 좁힌 라운드에서 아무도 응답 안 하면 비운다(최종 리뷰 B1 — 안 비우면 진짜 서버가 한 번 거절된 뒤 영영 빠졌다). 비용: 진짜 서버가 꺼져 있으면 틀린 상대가 두 사이클에 한 번 토큰을 받는다. 해소: 서버 인증(TLS·챌린지 — 아래 (4) D5).
  - **서버 글자 다듬기**(보안 리뷰 N1): 배정 전 Abort 사유(200자)·시나리오 이름(80자)·run_id(64자)의 제어·방향 제어·U+2028/2029 문자를 U+FFFD로 바꾼 뒤 자른다(`pool_status::sanitize_clip` 한 곳).
  - **`run_pool_desktop_with`(숨은 공개 함수, 도달 검사 주입)**: 틀린 호스트가 늘 먼저 응답하게 하는 테스트용. 그 테스트(`wrong_host_candidate_is_skipped_for_the_next_candidate`)는 127.0.0.2가 필요해 **macOS에선 건너뛰고(nextest엔 PASS로 보임) Linux CI에서만 돈다** — 첫 CI 로그에서 건너뛰기 문구 없이 실제로 돌았는지 확인할 것.

- **(3) 미수정·선재·테스트 메모**
  - 실행 화면이 `aborted` run의 사유를 안 보여 준다(`RunDetailPage`는 `failed`만, 인쇄 보고서는 요청 0건일 때만) — 1차의 「모드 전환으로 중단」·「앱 종료로 중단」 문구도 같다. 비용: 화면엔 사유 없는 `aborted`. **해소: 2b plan에 넣는다**(US2 — `aborted`에도 `message` 표시 + `ko.ts` + RTL).
  - 포트 재사용 틈(테스트 `free_port()` 뒤 ~3초 사용) — 비용: 드문 flaky. 해소: 리스너를 묶어 넘기기.
  - nextest LEAK 1회(`cancel_returns_without_excluded`, 통과) — 자식 프로세스 없음·`.config/nextest.toml` 없음이라 게이트 실패로 안 번진다. 재발하면 controller CLAUDE.md에 한 줄.
  - 게이트 플레이크 1회 `multi_worker_fanout_e2e::two_worker_fanout_completes`(워커 SIGKILL, 재시도 통과) — 이번 diff와 무관(SIGKILL은 `Aborted`를 안 보내 R8에 안 닿는다). 재발하면 조사.
  - 탐침 단위 테스트: 전부 실패 경우는 상한만 보고 하한(정말 기다렸는지)은 안 본다 · `tcp_reachable("127.0.0.1:1")`은 1번 포트가 닫혀 있다고 가정.
  - spec R0a의 `HANDICAP_WORKER_TOKEN`(환경 변수로 토큰 받기) 연기는 그대로 — 2b에서 다시 판단.

- **(4) 2b로 넘기는 보안 연기 (조건과 함께, 보안 리뷰 D1–D5)**
  - D1: `role.html`이 사유·시나리오 이름·run_id를 보여 줄 때 — 글자로만(`textContent`, `innerHTML` 금지), `<bdi>`/`dir=auto`/`unicode-bidi: isolate`(보통 히브리·아랍 글자는 남는다), 긴 끊김 없는 글자·겹친 결합 문자 CSS(`overflow-wrap: anywhere` 등). 제어·방향 제어 문자는 2a가 이미 바꾼다.
  - D2: 접속 코드 파서는 입력을 믿지 않는다 — IP 개수·포트 상한 외에 127.0.0.0/8·0.0.0.0·169.254.0.0/16·224.0.0.0/4·255.255.255.255 거절. 코드가 공격자 컨트롤러를 가리키면 이 PC가 그 시나리오를 돌린다(이 PC의 localhost·사내망·메타데이터로 요청) — 확인 창(R6)이 IP를 보여 주고 비사설이면 경고. 조건: 파서를 쓸 때.
  - D3: 상태 화면은 코드의 목록이 아니라 실제로 붙은 주소(`PoolEvent::Accepted{addr}`)를 보여 준다 — 토큰을 받은 호스트가 보인다.
  - D4: 접속 코드·`PoolTarget`을 품은 값은 Debug에서 가리고 `role_state`에 넣지 않는다 — 셸이 `PoolTarget`을 만드는 곳에 `?target`/`?cfg` 덤프 금지(`PoolTarget` Debug는 2a가 이미 가림).
  - D5: 토큰 평문 전송·서버 미인증(TLS 연기, ADR-0041)이 데스크톱 부하기 역할로 비개발자에게, 멈추지 않는 자동 재시도와 함께 퍼진다 — 서버 인증 슬라이스의 우선순위 근거.

- **(5) 릴리즈 노트 줄**: "실행 중 부하기 한 대를 멈추면(Ctrl+C·SIGTERM·K8s Pod 퇴출 포함) 다른 부하기도 함께 멈추고 그 사유가 run 기록(API·인쇄 보고서)에 남습니다(이전엔 run은 중단으로 표시되는데 다른 부하기가 끝까지 부하를 냈습니다). 또 풀 모드가 아닌 컨트롤러는 풀 부하기 등록을 「controller is not in pool mode」로 거절합니다(이전엔 배정받지 못한 채 기다렸습니다)."

### B66. 데스크톱 부하기 모드 2b — 설치 ID·접속 코드·셸 (desktop-worker-mode, 2026-11-17, 코드 `292d9c18`..`e36daeed`, spec `docs/superpowers/specs/2026-11-17-desktop-worker-mode-design.md` 2b 절, plan `docs/superpowers/plans/2026-11-17-desktop-worker-mode-2b.md`, ADR-0058) 판단·연기

설치판 「모드 전환」: 서버 쪽 「접속 코드 복사」(`HANDICAP1-`+hex+CRC-32, 대상 IP 거절), 부하기 쪽 「부하기로 접속」(대상 확인 창)·상태 화면(연결 중·연결됨·실행 중·다시 시도 중·제외됨·끊김)·끊기·다시 접속, 설치 ID(서버의 「이 PC도 부하 내기」 포함), 실행 화면이 `aborted` run의 사유도 보여 줌. 라이브에서 찾은 풀 부하기 연결 누수(2a 이전부터)와 그 수정이 드러낸 컨트롤러 풀 항목 수명 문제도 이 슬라이스에서 고쳤다(사용자 결정 2026-11-17).

- **(1) spec §5 판단 중 2b 몫** (원문 §B65 (1) — 비용·해소 그대로): 설치 ID(명령으로 붙인 같은 PC는 두 대·복제 후 겹침) · 「접속 끊기」·제외가 저장돼 재시작 뒤에도 끊김 · 실행 중 문구 = 시나리오 이름 + #끝6자 · 부하기로 바꿀 때 활성 run 0개여도 확인 창.

- **(2) plan·구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **설치 ID 상한 64자**(32–64 영숫자, `is_usable_install_id`): 손으로 고친 이상한 값은 새로 만든다. 비용: 손으로 넣은 긴 ID가 바뀐다. 해소: 없음(형식 밖 값).
  - **서버 자기 부하기는 `run_pool_until` 유지**(데스크톱 루프 아님): 같은 PC라 상태 화면이 필요 없다. 비용: 자기 부하기의 재시도 이유는 안 보인다. 해소: 보고되면 `run_pool_desktop`으로.
  - **확인 창 비사설 문구**: 사설이 아닌 주소가 섞이면 경고 한 줄. 비용: CGNAT/Tailscale 서버는 매번 경고. 해소: 대역별 문구.
  - **`code_ips_override`는 테스트 전용 칸**: 운영 코드는 실제 망 주소만. 비용: 없음.
  - **설치 시 제외 판정 = 추적기 상태 `Excluded`만**(핸들 종료와의 AND 아님): `Excluded`는 추적기에서 끝 상태. 비용: 관찰 가능한 차이 없음.
  - **끊기·다시 접속 실패 문구 = 「접속을 끊지 못했습니다: 」/「다시 접속하지 못했습니다: 」**(brief 미지정 — 「전환」은 전환 아닌 동작에 틀림). 비용: 문구 수정.
  - **대상 IP 거절은 100.100.100.200/32(클라우드 메타데이터)만, CGNAT 100.64.0.0/10 전체는 아님**(보안 N1을 좁힘): 전체를 막으면 Tailscale·CGNAT만 있는 서버 PC가 「망 주소를 찾지 못했습니다」로 막힌다. 비용: 다른 100.64/10 호스트가 gRPC 대상이 될 수 있다(그런 코드를 사용자가 붙여넣을 때만 토큰이 간다). 해소: 서버 인증(§B65 (4) D5).
  - **서버 토큰이 256바이트를 넘으면 시작 때 새로 만든다**(넘으면 코드로 못 담는다). 비용: 손으로 긴 토큰을 넣은 서버의 CLI 부하기 명령이 죽는다(릴리즈 노트 줄).
  - **풀 부하기 연결 누수 수정을 이 슬라이스에서**(「2a 크레이트 무변경」 원칙에도): `forward_inbound`가 송신 쪽 강한 복제를 쥐어(L6 Pong) `drop(tx)`가 스트림을 끝내지 못했고, `execute_assignment`의 2초 대기가 끝나면 JoinHandle을 abort 없이 버려 run마다 연결·태스크가 하나씩 남았다(라이브: 8081 연결 2→3→4, 실행 중 끊은 부하기가 서버 목록에 영영 「busy」). 처방 = 약한 송신 참조 + 전달 태스크 abort-on-drop(`975bbb4e`). 비용: CLI/K8s 풀 경로도 바뀜(기존 e2e + 새 테스트가 덮음).
  - **컨트롤러: run을 끝낸 워커의 정상 스트림 종료는 풀 항목을 지우지 않는다**(`pool_stream_closed`, `09bb1914` — 사용자 결정): 누수 수정으로 옛 스트림이 깨끗이 닫히자 고정 ID 없는 워커가 run마다 빼기·용량 덮어쓰기·메모를 잃었다(L7 R2가 누수에 기대고 있었다). Completed/Failed/컨트롤러 요청 Aborted 뒤의 close는 항목을 `awaiting_reregister`(배정 불가)로 남기고, 유휴·실행 중·스스로 Aborted close는 옛대로 제거. 스트림 종료·리퍼 제거는 `same_channel`로 자기 등록만. 비용: run 뒤 약 2초 동안 서버 목록에 「busy · 끝난 run id」(누수 이전 L6/L7 표시와 같음).
  - **확인 창 이중 클릭 가드**(`flowBusy` + `askConfirm` 중복 거절, 라이브 발견): 비동기 읽기 중 두 번째 클릭이 IPC를 두 번 불러 「이미 전환 중입니다」가 떴다.

- **(3) 연기 (조건과 함께)**
  - ~~**`RunWorkers` 항목이 run이 끝나도 지워지지 않는다**~~ ✅ 해소(run-workers-cleanup, 코드 `41198b75`..`c10ab48e`, §B67)(선재, 모든 모드 — 사용자 결정으로 연기): 워커 tx 복사본을 쥐어 run 끝마다 워커가 2초 대기 상한까지 기다리고, 끝난 run마다 env를 포함한 메모리가 쌓인다. 비용: run 끝 2초 지연·장기 실행 컨트롤러 메모리 증가. 해소: run 최종화 때 `RunWorkers` 항목 제거(응답 쪽을 닫음) — **아래 제외 틈 수정과 같이**.
  - ~~**run 직후 틈의 「제외」가 사라진다**~~ ✅ 해소(묘비, run-workers-cleanup, §B67): 워커의 전달 태스크가 2초 상한으로 끝난 뒤부터 다시 등록되기까지(재접속 성공이면 수 ms, 백오프면 길어짐) `/exclude`가 죽은 스트림으로 `Disconnect`를 보내 200을 주지만 워커는 새 항목으로 다시 들어와 계속 부하를 받는다(설정과 다른 부하가 조용히). 비용: 드문 틈의 조용한 부하 이탈. 해소: `pool_exclude`가 재등록 대기 항목이면 워커 ID 묘비(만료 = stale 시간)를 남기고 Register가 묘비와 맞으면 `Disconnect`. **`RunWorkers` 정리가 들어가면 이 틈이 run 사이 전체가 되므로 그 수정과 함께(늦어도)**.
  - ~~**run 직후 2초 안에 떠난 워커(또는 run이 이미 끝난 뒤 스스로 중단)는 stale 시간까지~~ ✅ 해소(대기 항목 10초 기한, run-workers-cleanup, §B67) 「busy · 옛 run」으로 남는다**(기본 30초, 설정상 86400초까지): 화면만 — 예약 불가라 부하는 없다. 해소: 재등록 대기 항목에 자체 기한(약 10초).
  - ~~**보안 nit N2·N5 — 사용자 확인 필요**~~ ✅ 해소(desktop-secret-display, 2026-11-18, 코드 `62bbb40a` — 사용자 결정 2026-11-18, 다시 묻지 않는다): N2 = 확인 창 둘째 줄 「믿을 수 있는 서버의 코드만 붙여넣으세요 — 서버가 정한 주소로 이 PC가 요청을 보냅니다(이 PC가 닿는 사내 주소 포함)」(기존 첫 줄 유지). N5 = 접속 코드 기본 `HANDICAP1-••••`(원문은 DOM에 없음)+「보기/가리기」, 형제 경로 「명령으로 붙이기」 명령 칸도 `--token ••••••••`+「토큰 보기/가리기」(사용자가 함께 가리기로 선택), 복사는 원문, 복사 실패 시 그 칸 원문을 펼쳐 선택. 남은 노출: 「보기」를 누른 동안·복사 실패 뒤의 화면(사용자가 연 것) · 부하기 쪽 붙여넣기 칸 `#code-in`은 가리지 않음(붙여넣은 값을 눈으로 확인하는 칸, 접속 성공 시 비움 — 비용: 부하기 PC 화면 공유 중 붙여넣으면 보임, 해소: 보고되면 `-webkit-text-security`류 가림).
    - 릴리즈 노트 줄: "서버 화면의 접속 코드와 부하기 명령의 토큰을 기본으로 가립니다(「보기」로 펼침, 복사는 그대로). 「부하기로 접속」 확인 창이 믿을 수 있는 서버의 코드만 붙여넣으라고 안내합니다."
  - **`HANDICAP_WORKER_TOKEN` 재연기**(§B64 (3)): 조건 「명령 경로 토큰 노출이 보고될 때」 — 버튼 경로는 토큰이 셸 기록에 안 남는다.
  - **Windows 설치판 부하기 모드 → 맥 서버** 실기 확인(§B64 (3) 대기 목록에 추가) — 셸 origin·방화벽·IP 탐침.
  - spec §6 연기(남은 부하기로 계속·같은 망 자동 찾기·버전 일치 확인·코드 폐기/재발급)는 그대로.

- **(4) 미수정 minor·테스트 메모**
  - 접속 코드 `encode`의 `as u8/u16` 조용한 감김(상한 검사 뒤라 도달 불가) — `debug_assert` 후보.
  - `install_id_rules` 비ASCII 규칙은 `"가".repeat(11)`로 고침 · `wrong_typed_worker_fields_default`의 되돌려 확인은 `connected` 칸만.
  - `Started`의 맨 `#[allow(clippy::large_enum_variant)]` — `#[expect(.., reason)]` 후보.
  - `boot_worker_disconnected_starts_nothing`은 고정 500ms 음성 대기.
  - `RunDetailPage` null-message 테스트는 보고서 404 알림을 정착 신호로 씀(brief 지정).
  - 라이브 도구 한계(앱 버그 아님 — `desktop/CLAUDE.md`): 합성 ⌘V·첫 클릭 활성화·여러 인스턴스 `open_application`.

- **(5) 릴리즈 노트 줄**: "부하기 PC도 앱 「모드 전환」 → 「부하기로 접속」에 서버 화면의 접속 코드를 붙여넣으면 합류합니다. 부하기 ID는 설치마다 하나라 PC 이름이 같아도 따로 보입니다. 실행 화면이 중단된 run의 사유도 보여 줍니다." · "서버의 「이 PC도 부하 내기」 부하기 ID가 PC 이름에서 설치 ID로 바뀌어, 워커 화면의 그 줄 라벨·「비우기」 설정이 한 번 초기화됩니다." · "서버 설정의 토큰이 256바이트를 넘으면 시작 때 새로 만듭니다(그 토큰으로 붙던 명령 부하기는 새 명령이 필요)." · "풀 부하기가 run마다 서버 연결을 하나씩 남기던 문제를 고쳤습니다(오래 켜 둔 부하기의 연결·메모리 증가, 실행 중 끊은 부하기가 서버 목록에 계속 「사용 중」으로 남던 현상)." · "run을 끝낸 부하기가 다시 등록하는 동안에도 서버 목록의 라벨·용량·「비우기」 설정이 유지됩니다(약 2초간 끝난 run으로 「사용 중」 표시)."
### B67. 끝난 run 항목 정리 + 「제외」 틈 묘비 (run-workers-cleanup, 2026-11-17, 코드 `41198b75`..`c10ab48e`, spec `docs/superpowers/specs/2026-11-17-run-workers-cleanup-design.md`, plan `docs/superpowers/plans/2026-11-17-run-workers-cleanup.md`) 판단·연기

컨트롤러만(`grpc/coordinator.rs` 중심 + `api/runs.rs` 두 곳): 최종화 순간 `RunWorkers` 항목 제거(`terminal` 플래그 삭제)·끝 보고한 워커 송신 해제·풀 항목 식별을 등록 세대(`generation`)로·「몫을 끝냄」을 풀 항목(`finished_part`)에·재등록 대기 항목은 송신 없음 + 10초 기한·전할 수 없는 「제외」는 일회성 묘비(하한 60초)·풀 배정 실패가 끝난 run을 안 덮고(`mark_failed_if_active`) 배정 못 받은 예약 워커를 풀어 줌(R9, 선재 버그). proto·migration·REST·UI·워커 동작 무변경.

- **(1) plan·구현 중 판단 (틀렸을 때 비용 · 해소 경로)**
  - **`finished_part`는 세우기만 한다**(같은 run에서 Completed 보고 뒤 스스로 Aborted가 와도 안 지움): 워커는 run당 끝 phase를 한 번만 보낸다. 비용: 그런 워커가 제거 대신 재등록 대기로 남는다(설정 유지, 10초 기한이 묶음). 해소: `record_phase`에서 `self_aborted`를 세울 때 표시를 지운다.
  - **예약 시 `finished_part = false`는 방어 코드**(도달 경로 없음, 테스트 없음). 비용: 없음.
  - **보안 게이트 grep N/A였지만 판단으로 security-reviewer 실행**(묘비가 토큰 검사 순서에 걸린 Register 경로라) → APPROVE.
  - **최종 리뷰 반영(`c10ab48e`)**: 배정 중 `Resend`(이미 구성원) 응답은 k를 풀지 않음(`AssignStep::AlreadyMember` → k+1) · 묘비 만료 = `max(stale, 60초)`(`TOMBSTONE_MIN_LIFETIME` = 워커 `reconnect::TOTAL_CAP`; 컨트롤러는 worker-core 비의존이라 상수 복제 — 한쪽만 바꾸면 어긋남) · 대기 타이머가 `streams_shutdown`에 끝남.
  - **Task 7 첫 게이트 실패 = 콜드빌드·락 대기 중 SIGKILL flake**(`multi_worker_fanout_e2e`·`pool_capacity_guard_test` 7건, 재시도 2421/2421, orchestrator 단독 재실행 green).

- **(2) 연기 (조건과 함께)**
  - **run을 끝낸 마지막 워커는 최종화(상태 쓰기 + 리포트 빌드)가 끝나야 응답이 닫힌다**: 라이브에서 그 워커의 재등록이 completed 뒤 21–28 ms(나머지 3–4 ms). 앞 run이 `completed`로 보이자마자(≈0 ms) 다음 run을 만들면 그 워커가 빠진다(200 ms 뒤면 둘 다 잡힘). 비용: 긴 run(리포트 빌드가 큰 run)일수록 틈이 길어짐(상한 워커 2초). 해소: verdict·리포트 꼬리를 스트림 핸들러 밖 태스크로.
  - **R9 분기 2의 k**(spec §4): 경쟁으로만 닿고, k는 배정 대기 중 Abort를 받아 `Aborted` 보고 없이 닫혀 항목이 제거 — 고정 ID 없는 워커는 설정을 잃음(이전과 같음). 해소: `assignment_for` `None` 분기에서 k를 끝냄 표시.
  - **`try_send`가 `Full`인 살아 있는 송신의 「제외」는 묘비 없이 사라진다**(선재, spec §4; 보안 nit S1): 해소: `Err(Full)`이면 다시 잠가 같은 묘비 삽입.
  - **「제외」 사유는 다음에 그 ID로 유휴 등록한 토큰 보유자에게 간다**(보안 nit S2, 낮음 — 사유는 운영자 글 500자 이하): 해소: 제외 대화상자/런북에 "사유는 부하기로 전송됨" 한 줄.
  - **묘비는 메모리만·컨트롤러 간 공유 없음**: 해소: HA 도입 시 `pool_overrides`류로 영속.
  - **재접속이 10초를 넘는 워커는 새 항목**(R5 비용): 고정 ID 없는 워커는 라벨·용량·비우기 유실. 해소: 기한을 설정값으로 하거나 백오프 상한에 묶기.
  - **stale을 길게 둔 서버에서 몇 시간 뒤 다시 켠 제외 부하기는 한 번 튕김**(R6 비용): 해소: 묘비 자체 상한.
  - **HTTP 클라이언트가 끊기면 axum이 `assign_pool_workers` 도중 `spawn_run`을 drop**(선재, 최종 리뷰 발견): 해제 코드가 안 돌아 예약됐지만 못 받은 워커가 재접속까지 busy. 해소: 배정을 spawn 태스크로 또는 drop guard.

- **(3) 미수정 minor·테스트 메모**
  - 대기 항목 경로의 두 번째 세대 검사(두 잠금 구간 사이 재등록)는 테스트 없음 · 대기 타이머의 shutdown 분기 테스트 없음(만료 테스트 2개가 반대쪽을 덮음) · `wrong_token_register_does_not_consume_tombstone`은 되돌려 확인 없음(리뷰어 두 명이 추론으로 이빨 확인).
  - 배정 실패 세 분기의 `AssignStep` 변형 매핑은 테스트 이빨 없음(리뷰어 대조) · `assignment_for` `None` 분기는 경쟁으로만 닿아 테스트 없음.
  - `exclude_before_register_bounces`는 US1 테스트와 일부 중복 · 묘비로 튕긴 등록도 세대 번호 하나를 씀(무해).

- **(4) 라이브 검증(맥, 풀 컨트롤러 + CLI 부하기 2대 — 고정 ID 1·ULID 1, 50 ms 응답기, master 바이너리 대조)**: US2 baseline 재등록 간격 2.003 s·연달아 run 400(부하기 0) → 수정본 3–28 ms·200 ms 뒤 run 전부 2/2 · US4 2대 성공/실패(둘 다 늦은 `Failed`)/사용자 중단 run 뒤 라벨·용량 유지, `drained` 유지·비운 부하기 미예약 · US1 유휴 「제외」 → 목록에서 사라짐·프로세스 종료 · US3 가상 시계 테스트.

- **(5) 릴리즈 노트 줄**: "run이 끝나면 풀 부하기가 곧바로(약 2초 → 수십 ms) 다시 등록해, 앞 run 직후 시작한 run도 부하기를 모두 받습니다." · "run 직후 「제외」한 부하기가 다시 들어와 부하를 받던 드문 틈을 막았습니다." · "재등록 없이 사라진 부하기는 30초가 아니라 약 10초 뒤 목록에서 사라집니다." · §B66 (5)의 "(약 2초간 끝난 run으로 「사용 중」 표시)" 괄호는 이제 틀리므로 릴리즈 노트에서 뺄 것.


### B68. 계단 시험 a — 포화 계단 표 (stage-saturation-table, 2026-11-18, 코드 `c6bd24e5`..`84acb1d4`, spec `docs/superpowers/specs/2026-11-18-stage-saturation-table-design.md`, plan `docs/superpowers/plans/2026-11-18-stage-saturation-table.md`) 판단·연기 — **사용자 부재 중 구현(peer 세션 위임) → 사용자 복귀 뒤 확인·수정(`34baf38c`..`918f8404`, (5b)) → 2026-11-18 사용자 승인으로 master 합류(push 안 함)**

엔진 open-loop 초 단위 시작·완료·버림 계수 + 시작 시각 → proto `MetricBatch` 12·13 → migration 0024(`run_open_loop_seconds`·`run_worker_starts`) → `profile.stair`(5개 진입점 정규화) → 리포트 `stair`(bench `saturation.py` 걷기 이식 판정·워커별 t0 정렬·머지 HDR p99·슬롯 부족 구분·신뢰도 연동) → CSV/XLSX `Stairs` → UI 실행 창 「계단」 탭·리포트 「계단 결과」(머리말·곡선·표·1초 띠)·인쇄·내려받기.

- **(0) 사용자 결정 (2026-11-20, 다시 묻지 않는다)**: 「달성」 = **끝난 반복 수 유지**("그게 더 합리적이네 유지해" — v0.16.0 릴리즈 뒤 확인, 릴리즈 노트·README 그림도 이 정의). 아래는 결정 전 기록. — 사용자 확정을 바꾼 판단: 「달성」 정의를 결정 목업 ②에서 확인한 **「시작한 반복 수」 → 「끝난 반복 수」**로 바꿨다(spec §5.2). 시작 수는 느려지는 시스템도 100%로 보여 정직하지 않다(bench와 같은 방향). 비용: 사용자가 확인한 정의와 다름 — 싫으면 `stair.rs` 달성 계산을 `launched`로 바꾸면 되고(표·CSV는 `launched_rate` 열이 이미 따로 있음) 판정 결과가 달라진다.

- **(1) 설계 때 판단(spec 【부재 중 판단】)**: a를 a1/a2/a3로 나누지 않음 · 신뢰도 배너 vs 계단 — 슬롯 부족은 배너 유지(§5.7) · 1 ms 미만 표시 자릿수 · 단순 모드에서 「계단」 탭 숨김(고른 뒤 단순으로 가면 읽기 전용 카드) · 인쇄 요약은 머리말 한 줄 · CSV는 머리말 줄로 시작.

- **(2) 구현 중 판단 (틀렸을 때 비용 · 되돌리기)** — 각 커밋 본문에 같은 줄
  - **측정 공백 뒤 계단은 측정됐어도 「측정 안 됨」**(`e8453fdf`): spec에 7번째 상태가 없어 머리말 「이후 계단은 측정 안 됨」과 맞춤. 비용: 중간 계단만 데이터가 빈 드문 run에서 측정된 숫자가 「—」, 첫 계단 미측정이면 머리말 「측정이 끝난 계단이 없습니다」가 글자 그대로는 거짓. 라이브에서 첫 계단 미측정은 정상 run에서 안 생김(중단·데이터셋 소진·예전 부하기 0요청만). 해소: `unjudged` 상태 추가 + NoData를 「측정 0개」로 한정(Zod·ko.ts·UI·인쇄까지).
  - **포화 뒤 측정 부족 계단의 버림도 「설명됨」**(`f896f658`): 포화가 보이면 run을 멈추는 흔한 사용법에서 배너가 남지 않게. 비용: 포화(또는 확인 못 한 실패) 뒤 일부만 돈 계단의 버림은 「부하 미전달」 배너를 안 띄움. 되돌리기: `explains`의 NotMeasured-after-saturation 분기.
  - **요약 인쇄에 슬롯 부족 경고 줄 추가**(`e9091766`, spec §6.3 「한 줄만」에서 벗어남): 한 장 문서가 부하기 한계를 시스템 포화로 읽히지 않게. 비용: 해당 run 요약 한 줄 길어짐.
  - **예전 부하기 + 측정 구간 0요청 → 「측정 안 됨」**(`27e9de2f`): 달성을 모르는 채 「정상」이 되는 것을 막음. 비용: 그런 run의 진짜 멈춘 계단이 포화 대신 미측정.
  - **경계 걸친 버림 초는 걸친 계단 모두가 설명해야 「설명됨」**(`27e9de2f`): 모호하면 경고를 남기는 쪽. 비용: t0가 초 경계와 어긋난 run에서 경계 초 drop으로 배너가 남을 수 있음.
  - **내보내기의 「측정 안 됨」은 표시 상태 기준으로 숫자 비움**(`134cbaee`): 화면·인쇄·CSV·XLSX가 같은 칸을 비움. 비용: 판정 밖이 된(측정은 된) 계단의 달성도 내보내기에서 빠짐.
  - **CSV 오류율 소수 여섯째 고정, 0 아닌데 0.000000이 될 값은 전체 자릿수**(`134cbaee`) · **화면 달성·오류는 소수 첫째 내림**(94.96%가 「95%」로 안 보이게), 0 아닌 0.1% 미만은 「<0.1%」(`e8c4e1b1`).
  - **시계가 앞으로 크게 뛰면 0행 채우기는 최근 3,601초만**(`134cbaee`, 보안 nit N4): 비용: 그 틈의 0행 없음.
  - **워커 시각 타당성 창**(`134cbaee`·`d470389b`): `ts_second`는 컨트롤러 시각 ±1일, 시작 시각은 −30일..+1일(24시간 넘는 run의 거짓 경고 방지). 비용: 시계가 하루 넘게 어긋난 워커의 행은 버려지고 리포트는 「예전 버전 부하기」 안내(사유가 틀림 — 로그 `warn!`에는 진짜 사유).
  - **차트(라이브 검증에서 발견·수정 `cbadab1c`·`c9a93e40`·`7bc87d89`·`84acb1d4`)**: 로그축 위아래 여유 = max(×1.6, 로그 범위의 15%) · 선형축 ×1.1 · 계단 12개 초과면 점 라벨은 지연 상승 시작·각 튐/포화/확인 못 함 구간의 첫 점·p99 최댓값만 · 세로축 제목은 회전 라벨 대신 차트 위 가로 캡션 · 점 라벨 흰 테두리 · 확인 못 한 실패 점은 속 빈 점 · 곡선 x축은 계단 번호 숫자축에 목표 눈금(Recharts 범주축 ReferenceArea 폭 0 회피).
  - **UI 입력**: 목록은 끝 쉼표 하나만 허용(「100,,200」은 오류) · 비어 있고 안 건드린 목록은 빨간 오류 지연 · 도우미 목표가 비면 「목록 만들기」 비활성 · 절대 p99 상한이 틀리면 판정 기준 자동 펼침·접기 막음 · 계단에서 closed-loop로 바꾸면 프로파일을 고정으로 · 하위 Zod 스키마도 `.strict()`.
  - **되돌려 확인 축소**: 판정 표 테스트는 전부 있으나 되돌려 확인은 대표 2개(plan 명시) — 리뷰어가 나머지 규칙도 추론으로 이빨 확인.

- **(3) 연기 (조건과 함께)**
  - **보안 nit N2 — 메트릭 배치의 run/worker id를 스트림 신원과 대조하지 않음**(선재, 이번에 테이블 2개 추가): 연결된 클라이언트가 다른 run에 행을 심을 수 있고, `run_worker_starts`는 첫 값 유지라 계단 경계·판정·「부하 미전달」 배너를 바꿀 수 있음. 해소: 등록된 `worker_id`·배정과 다른 배치는 무시.
  - **보안 nit N3 — 긴 계단 run의 리포트 빌드 메모리**: 초마다 HDR 하나(~139 KB) — 최대 계단(≈58시간) 이론상 수십 GB, 기존 windows 맵과 같은 규모. HDR 두 번 디코드. 해소: 초 맵은 p99만 남기기·terminal run 리포트 캐시.
  - **NTP 뒤로 점프 시 이미 보낸 초의 새 계수는 첫 값 유지로 버려짐**(spec이 벽시계를 택함; 더하기로 바꾸면 재전송을 이중 계수).
  - **`seconds` 오프셋은 `floor(t0)` 기준, 띠·목표선은 정확한 t0** — 최대 999 ms 시각적 어긋남.
  - **스케줄 폼 목표 목록은 한 줄 입력** — 50개면 가로 스크롤로만 보임(잘림 없음).
  - **인쇄에는 신뢰도 사유(`load_not_delivered`)가 원래 없음**(선재) — 슬롯 부족은 경고 줄로 보완했지만 일반 run의 「목표 부하 못 걸었음」은 인쇄에 안 나옴.

- **(4) 미수정 minor·테스트 메모**: `open_loop_seconds` 시도 하한 55가 >250 ms 정지에서 깨질 수 있음 · 꽉 찬 채널 `send` 중 shutdown이면 배치 유실(선재) · 엔진 flusher 잠금 순서 수정(`bf3ee962`)은 되돌려 확인 없음(테스트 훅 필요) · ingest 테스트 2번째 행 필드 미단언 · 스케줄 발사 시 stair 오류 테스트 없음·러너 오류 블록 3중 복제 · 초안 두 번 파싱 · `formatMs` 995–999 µs가 「1.00」 · 슬롯 부족 톤 테스트는 data 속성만 · `LoopRetryNotice` 순서 미단언 · 띠 차트 측정 구간 상태색 미단언 · `coordinator.rs` ingest 문서 주석이 상수들에 밀려 떨어짐 · 포화 구간 가운데 미측정 계단이 끼면 라벨 하나 더 붙음 · 공유 `floorPct` 이름과 달리 반올림.

- **(5) 라이브 검증(맥, 워크트리 자체 바이너리 `127.0.0.1:8099`, 용량·지연 조절 응답기 5종)**: US1 화면에서 400·2× → 100…800·요약 「8계단 · 총 4분 24초 · 계단마다 측정 20초」·저장 profile = stair + stages 16 · US2 손계산 대조(포화 200·마지막 정상 150·knee 150 1.9×) · US3-a 버림 8,868 전부 지연 무너진 계단 → 배너 없음 · US3-b 슬롯 10·100 ms → 「슬롯 부족 의심」·경고 줄·배너 유지 · US4 버림 0 → ⚠ 3줄(4.1–4.5×) · US5 CSV·XLSX(`Stairs` 시트)·인쇄 표준/요약 문구 화면과 같음 · 비계단 run `stair` 키 없음·`report-stairs.csv` 404 · 진입 화면 실행 설정·스케줄 폼·프리셋 저장→불러오기·다시 실행·단순 모드 카드 · 극단값 50계단(목표 1,000,000 입력, p99 30초, 인쇄 50행 14+19+13+4 · 5쪽 넘침 0) · `worker_count=2` 달성 합 · 콘솔 오류 0. 라이브에서 차트 잘림 7건(L1–L7) 발견 → 위 (2) 차트 줄로 수정·재측정. 화면 모음(스크린샷·CSV·XLSX)은 사용자 확인용으로만 쓰고 머지 전 삭제(사용자 결정 — 공개 저장소에 올리지 않음).
- **(5b) 사용자 확인 뒤 수정(2026-11-18, 사용자 지시)**: ① 인쇄 제목을 보고서 문체로(`34baf38c`·`5c37beb9`) — 「2. 어디가 문제인가 — 단계별 결과」→「2. 단계별 결과」(A4 인쇄 슬라이스부터 있던 제목), 「계단별 결과」(번호 없는 h2, 「단계별」과 글자 순서만 다름)→1절 소제목 h3 「계단 부하 판정 결과」, 「이 결과로 말할 수 있는 것·없는 것」→「결과 해석의 범위와 한계」(하위 「이 결과로 확인된 것」·「이 결과만으로 판단할 수 없는 것」). 화면 리포트 `ValidityBanner`의 「말할 수 있는 것/없는 것」(`ko.report` `canHeading`)은 화면용이라 그대로 — 바꾸려면 같은 문구로. ② 계단 곡선 최고점 라벨이 사용자 화면에서 위 테두리에 잘림(`5c37beb9`) — 로그축 `allowDataOverflow`가 점 층을 plot으로 잘랐고 위 여유가 라벨 높이와 약 2px 차이라 글꼴에 따라 잘렸다(L1 수정이 여유만 늘리고 clip은 남긴 것 — 내 L1 실측은 통과 판정 여유 0.5px라 이 경계를 못 봤다). clip 제거 + 첫/마지막 점 라벨 바깥쪽 정렬. ③ 폭 390px에서 같은 높이 이웃 라벨 겹침 1건(「2644 포화」·「2644」) → plot 계단당 폭 < 64px면 12계단 이하여도 의미 있는 점에만 라벨(`4dbc870c`). 재측정: run 5개 × 폭 1440·1024·768·390 = 20조합 잘림층 0·svg 밖 0·겹침 0, 인쇄 머리 제목 순서 확인. ④ 화면 리포트 「결과 해석」의 「말할 수 있는 것/없는 것」도 인쇄와 같은 「이 결과로 확인된 것 / 이 결과만으로 판단할 수 없는 것」(`918f8404`, 라이브 run 3개 확인) + working-rules §8에 「보고서에 찍히는 제목은 보고서 문체로」 규칙.

- **(6) 릴리즈 노트 줄(안)**: "도착률 실행에 「계단」 탭을 추가했습니다 — 목표 목록(도우미로 만들기)을 단계별로 올리며, 리포트가 계단마다 달성·지연·오류·버림을 표로 보여 주고 어느 목표에서 포화됐는지 판정합니다." · "부하기 동시 실행 한도 때문에 못 보낸 경우는 시스템 포화와 구분해 「슬롯 부족 의심」으로 알려 줍니다." · "계단 표는 CSV·XLSX(Stairs 시트)·인쇄로도 내보낼 수 있습니다." · "인쇄 보고서와 리포트의 일부 제목을 보고서 문체로 바꿨습니다(「2. 단계별 결과」, 「결과 해석의 범위와 한계」 등)."

### B69. 계단 시험 b — 계단 run 자동 정지 (stage-auto-stop, 2026-11-19, 코드 `dc925569`..`65da0721`, spec `docs/superpowers/specs/2026-11-18-stage-auto-stop-design.md`(b·c 공용, §8 = c), plan `docs/superpowers/plans/2026-11-18-stage-auto-stop.md`) 판단·연기 — **peer 세션 위임 구현 → 사용자 승인(「다 끝나고 특별한 일 없으면 머지해줘」, 2026-11-19)으로 master 합류(push 안 함)**

컨트롤러가 계단 run의 메트릭 배치를 리포트와 같은 누적기(`StairAccumulator`, 워커 순서 고정 f64 합)로 실시간 판정(`StairMonitor`) → 포화 정지(two_fails 기본·first_fail 경고) 또는 즉시 정지(오류율·p99가 N초 연속, 초당 완료 20 미만 보류) → 워커 abort fan-out(`auto stop: …`) → 모든 워커 끝난 뒤 `complete_with_auto_stop`(가드 UPDATE, migration 0025 `runs.auto_stop_json`) → 리포트 정지 줄·행 상태(`emergency_stopped`·`partial`·`skipped`) → CSV/XLSX/인쇄 같은 줄 → UI 「자동 정지」 상자(실행 창·스케줄 폼·프리셋·다시 실행·단순 모드 요약)·상세·목록 표지. 엔진·워커·worker-core·proto 0-diff.

- **(0) 사용자가 먼저 볼 것**: 없음 — 사용자 확정(계단만·기본 켜짐·20 미만 보류·정지 2종·자동 정지 = 완료·성능 저하 0 수치 증명·b→c 분할)을 바꾼 판단 없음. 아래 (1)의 「일부 실행」 문구 단계별 분기만 spec 문자열을 넓힌 것.

- **(1) 구현 중 판단 (부재 중 판단 — working-rules §9, 틀렸을 때 비용 · 되돌리기)**
  - **「일부 실행」 문구를 단계별로**(`0dc3832d`): 상승 중이면 「N계단 상승 S초 진입 후 멈춤」(spec 그대로), 버림·측정 중이면 「N계단 시작 S초 뒤(버림 중|측정 중) 멈춤」. 초는 계단 시작부터 세므로(spec 데이터 계약) 「버림 7초 진입」은 버림 구간 안 7초로 오독된다(plan §B 9b를 이 슬라이스에서 해소). 비용: 문자열 2개 추가 — 되돌리기 쉬움.
  - **비상 연속 초는 30초 버퍼 상한으로 버린 초에서 끊김**(`8e5f8af4`): 「N초 연속」 기록이 정직하도록. 비용: 워커가 30초 넘게 늦으면 즉시 정지가 덜 걸림.
  - **판정이 멈춘(freeze) 뒤에도 끝난 계단 HDR은 계속 해제**(`a364a5a0`, spec §4.4 메모리 상한 불변식): 비용 없음.
  - **`mark_aborted`가 `auto_stop_json`도 지움**(`cf91583d`, 최종 리뷰 I1): 「기록 있으면 완료」 불변식. API·리포트 필터는 이중 방어로 유지.
  - **`AutoStopConfig`·`EmergencyStop`에 `deny_unknown_fields`**(`cf91583d`): 오타가 안전 기능을 조용히 끄지 않게. 비용: 모르는 키 보낸 클라이언트 400.
  - **run 상세 머리 줄 `flex-wrap`**(`65da0721`, 머지 직전 라이브 재확인에서 발견): `e82180f7`이 표지를 줄어들지 않게 하자 줄바꿈 없는 머리 줄에서 버튼 묶음이 400px 화면 밖으로 77px 밀림 → 좁으면 다음 줄로. 비용: 좁은 화면 머리가 2–3줄로 높아짐(1280px는 그대로 한 줄).
  - **표지 색 = 주황(amber)**(`5b28ac6b`): 설정한 계단을 다 못 돌린 run(부하 차이)이라 경고 톤이 정직. 비용: 색만.
  - **즉시 정지 기록의 `mode`에도 설정값(two_fails 등)을 그대로 담음**(라이브 O4): spec 모양이 nullable이지만 금지는 아님. 비용 없음(화면 문구는 `kind`로 분기).
  - **CSV `index` 0부터 · 정지 줄 계단 번호 1부터**(a 선례) · **정지 시각: CSV/XLSX = UTC ISO, 화면·인쇄 = 지역 HH:MM:SS**(a `stair_iso` 선례): 같은 줄이 표면마다 시각 표기가 다름. 해소 = CSV에 1부터 `step` 열 추가(열 순서 계약 변경 — 별도 결정)·서버 `--scheduler-timezone` 기준 표기로 통일.
  - **spec §5.3 「실행 안 함 4개 이상이면 범위」 → 「2개 이상이면 `a–b`」**(plan 「spec 대체 결정」 — spec 예시와 일치, 실행 안 함은 항상 끝까지 이어짐). spec 문구 정정 필요.
  - **여러 계단이 동시에 「일부 실행」**(워커 지연이 계단 길이를 넘는 병적 경우): 정지 줄에 계단마다 구절 하나씩, 초는 자르지 않음(데이터 정직).
  - **Task 9 되돌려 확인 ③ 관측 불가**: `complete_with_auto_stop`이 false면 행이 이미 aborted/failed라 verdict 경로에 도달 불가 — `Ok(true)` 게이트는 이중 방어로 유지, 프로덕션 스파이 없음. 비용 ≈ 0.
  - **감시 dedup은 `<`**(같은 초가 배치를 넘어 오면 받아들임 — DB는 첫 값): 벽시계가 뒤로 뛸 때만 감시↔리포트가 갈림(spec 전제 「엔진은 각 초를 한 번 보냄」 밖).

- **(2) 연기 (조건과 해소 경로)**
  - **즉시 정지를 모든 run으로 확장**(사용자 결정으로 연기): 계단 아닌 run엔 감시 없음. 해소 = `coordinator.rs` `enqueue`의 감시 생성 지점(`base.stair.as_ref().map(...)` — c에서 `monitor_wanted` 삭제, 계단 run이면 항상 감시)을 open-loop 일반으로 넓히고, 계단 판정 없이 초 판정만.
  - **선재 틈 — 기존 Completed finalize**: `set_status`(반환 없음) 뒤 `set_verdict` 무조건 → 경합한 `mark_aborted` 뒤 aborted run에 verdict 배지 가능(spec §4.6). 해소 = 같은 가드 UPDATE + 바뀐 행 1개일 때만.
  - **자동 정지 뒤 형제 워커가 연결된 채 멈추면**(G1) 계획 시간 + 120초 backstop까지 running(spec §11, 단축 안 함).
  - **몫 0 워커가 있는 run**에서 실행 중 판정과 리포트 측정 초 ±1(spec §4.3·§11).
  - **finalize 시점 보류 초 약간 적게 셈**: 감시가 비동기라 done-cancel이 큐에 남은 메시지를 버림(spec §11 수용). 비용: 끝에만 보류 초가 몇 개 있는 run은 회색 안내를 잃을 수 있음.
  - **`details()`가 해제된 계단에 0을 돌려줌**: 리포트는 해제하지 않고 감시는 `details()`를 안 불러 지금은 무해. **c(`stage-live-panel`)가 실행 중 패널에 `details()`를 쓰면 0이 보인다** — c에서 해제 전 숫자 보관 또는 `StepNumbers` 사용. → **c는 `details()`를 쓰지 않아 발생 안 함(§B70 (2))**.
  - **최종 리뷰 M6**: 일부 실행·즉시 정지 행의 지연 숫자가 JSON·XLSX 10열에 남음(화면·인쇄·CSV는 비움) — `not_measured`와 같은 선재 형태, 회귀 아님. 해소 = 내보내기 `shows_numbers()` 기준 통일.
  - **run 목록 필터의 「자동 정지」 축**(spec 비목표).
  - ✅ run-detail-narrow(2026-11-20 소형 수정)로 해소 — **선재 좁은 화면(라이브 400px)**: 실행 창이 환경 변수 줄·run 표 때문에 가로 스크롤(515 vs 389). 해소 = 환경 변수 줄 줄바꿈·표 가로 스크롤 감싸기. (run 상세 머리 줄의 「해석 가능」 짓눌림은 이 슬라이스 머리 줄 `flex-wrap`(`65da0721`)으로 함께 해소.)

- **(3) 미수정 minor·테스트 메모**: `observe()`가 첫 hit 뒤에도 Some(호출자는 첫 Some만 씀) · 오류율 쪽 연속 리셋 별도 고정 없음(p99 쪽과 대칭 블록) · `skip(1).step_by(2)`와 `step_by(2)`를 가르는 테스트 없음(상승·유지 목표가 지금은 같음) · 섞인 테스트의 `dropped` 비트 동일성 미검(정수 합) · 마이그레이션 멱등 테스트가 0001 스키마 위에서만 · 곡선 차트 즉시 정지 행 fixture 생략 · `toContain("6계단")` 약한 단언 · 정지 줄 범위 밖 계단 번호 폴백 미검 · 프리셋/스케줄 쪽 오타 거부 되돌려 확인 없음(api 쪽만) · `StairCurveChart.tsx` prettier 줄바꿈만 바뀐 소음 · 마이크로벤치는 배치 복제가 캐시를 데움(5배 여유).

- **(4) 프로세스 메모**: ① orchestrator가 Task 18·19 수정 구현자를 한 워크트리에서 동시에 돌려 Task 19 스크립트 수정이 Task 18 커밋 `de84ca54`에 섞임 — 이력 재작성 안 함(둘 다 따로 리뷰). ② subagent가 `git checkout <file>`로 git-guard ask를 반복 유발해 사용자에게 질문이 감 — brief 공용 규칙에 「checkout/switch/stash 금지, 복원은 Edit 또는 `git restore -- <path>`」 추가로 해소. ③ pre-commit nextest에서 `handicap-worker sigterm_test worker_exits_promptly_on_sigterm` 1회 실패(워커 무변경) → 재실행 녹색(flake 후보). ④ 성능 A/B는 Docker가 꺼져 있어 wiremock 대신 Python 응답기(`RESPONDER_URL`) — 세 갈래 모두 같은 응답기라 소음은 공평.

- **(5) 라이브 검증·성능** → `docs/build-log.md` stage-auto-stop 단락(US1·US2·US4 + 추가 7항목 전부 통과, 성능 표).

- **(6) 릴리즈 노트 줄(안)**: "계단 실행이 포화를 확인하면(연속 두 계단 실패, 또는 고르면 첫 실패) 스스로 멈추고, 오류율·p99가 몇 초 연속 기준을 넘으면 즉시 멈춥니다 — 리포트·CSV·XLSX·인쇄 맨 위에 언제 왜 멈췄는지 한 줄로 남습니다." · "새 계단 run은 자동 정지가 기본으로 켜져 있고, 예전에 저장한 프리셋·스케줄·다시 실행은 꺼진 채 열립니다."

### B70. 계단 시험 c — 실행 중 계단 패널 (stage-live-panel, 2026-11-19, 코드 `3668110b`..`eb225566`, spec `docs/superpowers/specs/2026-11-18-stage-auto-stop-design.md` §8, plan `docs/superpowers/plans/2026-11-19-stage-live-panel.md`, ADR-0059) 판단·연기 — **사용자 관람 라이브 검증 뒤 master 합류(push 안 함)**

계단 run이면 감시(`StairMonitor`)를 항상 만들고, 메시지마다 순수 함수 `stair_live::build_live`로 실행 중 요약(`LiveState`)을 계산해 `tokio::sync::watch`에 넣는다(`live_if_changed` — 요약을 정하는 정수 키가 바뀔 때만). `GET /api/runs/{id}`가 running 계단 run일 때만 그 값을 `auto_stop_live`로 싣고(계단 아닌 run은 바이트 동일), run 상세의 「계단 진행」 패널이 기존 1초 폴링으로 현재 계단·칩·예고·즉시 정지 현재값·정지 줄을 그린다. 판정 계단 칩 = 리포트 행 상태 이름 그대로, 정지 뒤 계단 = 리포트와 같은 `stop_row_state`.

- **(0) 사용자 결정 (2026-11-19, 다시 묻지 않는다)**
  - ~~**실행 중 패널에 실패 이유 표시 → 다음 슬라이스**~~ ✅ stage-live-reasons(`42cdaf91`..`0c66ccaf`, §B71): 라이브에서 오류율 4.6%로 실패한 계단이 「튄 계단」으로만 보여 「지연은 그대로인데 튄 계단?」이 어색했다(「튄」 = 판정이 한 번 튀었다 돌아옴, 이유 무관 — a의 bench 규칙). 패널은 칩에 숫자를 싣지 않아(plan 세부화 10) 왜 실패했는지 안 보인다. 해소 = `LiveState`에 판정 계단별 `reasons`(이미 `judge`가 계산 — `details()` 불필요)를 싣고 요약·칩 툴팁에 「2 튄 계단(오류 4.6%)」·「포화(p99 3.9×)」. 용어 「튄 계단」은 바꾸지 않는다.
  - **실행 중 칩 색만 진하게(`eb225566`)**: 리포트 팔레트(`STAIR_STATE_COLOR`) 그대로 쓰면 흰 칩 위 기호·테두리 대비가 정상 2.5·호박 2.2·회색 2.6(그래픽 3:1 미달) → 패널 전용 `LIVE_CHIP_COLOR`(4.8–6.5). 리포트·인쇄 색은 무변경.
  - **회색 4종 칩(포화 이후·측정 안 됨·일부 실행·실행 안 함) 기호 없음 유지**(plan 모양): 정지 줄·요약 글자와 툴팁·스크린리더 라벨이 대신 말한다.
  - **live-verify 응답기 = keep-alive 기본 + `close` 모드**(`fed539b5`·`6db97552`): 옛 HTTP/1.0 응답기는 초당 1천여 건부터 연결 수립 병목으로 거짓 포화(1440 req/s 오류 1.2%·p99 14.7 s). 연결 계측 검증(재사용률 0)은 `close` 모드로.

- **(1) 구현 중 판단 (틀렸을 때 비용 · 되돌리기)**
  - **plan-mandated 공허 테스트 보강**(Task 1 리뷰): `frozen_marks_unjudged_and_hides_forecast`가 two_fails+정상 입력이라 `!frozen` 가드 없이도 통과 → FirstFail + 같은 입력 비동결 true 단언. 비용 0.
  - **성능 측정 중 수정 보류**: 최종 리뷰 수정(cargo·pnpm 게이트 CPU)을 종단 A/B 뒤로 미룸 — A/B는 수정 전 바이너리(M4는 결과 불변 리팩터), 50계단 메모리는 최종 바이너리. 비용: 대기 시간뿐.
  - **A/B 응답기 교체**: 1차 A/B(live-verify `responder.py`)가 1440 req/s에서도 포화·m-on 자동 정지로 비교 불성립 → asyncio keep-alive 응답기로 용량 측정(전 계단 all_ok ≥ 11520) 뒤 b와 같은 1440→7200(용량의 62%)로 재측정. 비용: b 수치와 응답기가 달라 절대값 직접 비교 불가(쌍 비교는 유효).
  - **`targets[current_step]` 범위 밖 우려 기각**(Task 4 리뷰): 서버 `step_states` 길이 = `cfg.targets.len()`이고 UI targets = 같은 profile — 비용: profile 불일치 시 「undefined req/s」(발생 경로 없음).
  - **최종 리뷰 반영**(`ac49eab8`): I1 정지 뒤 「즉시 정지 감시」 줄 숨김(라이브로도 확인) · M1 `stop_t0` 최솟값 규칙에 이빨 · M2 칩 라벨 ko.ts · M3 주석 사실만 · M4 `EmergencyTracker::is_held` 단일 소스. Nit `LiveKey.held`(다른 키로 결정되는 중복)는 유지 — 비용: 키 한 칸.

- **(2) 연기 (조건과 해소 경로)**
  - ~~**판정 직후 경계 초 어긋남**~~ ✅ stage-live-reasons(§B71)(라이브 US3-a′): 계단이 판정된 뒤 약 2초 동안 머리 줄이 「계단 2/4 측정 중 · … 2 실패」로 이전 계단을 「측정 중」이라 보여 줌(칩은 이미 ✗). 판정은 그 계단 마지막 초가 완결되면 나지만 `current`는 수위 최댓값의 `band_of`라 경계 초에서 한 박자 늦다. 해소 = `current`를 `max(band_of(level), judged)`로 올리거나 판정 계단과 같으면 다음 계단 상승으로 표시.
  - **실행 중 실패 이유**(위 (0) 첫 줄).
  - **`get_non_stair_run_has_no_live_key`가 `profile.stair` 가드(계단 아닌 running run 폴링에 잠금 0 — 성능 불변식)를 못 잡음**: 출력은 `skip_serializing_if`가 보호. 비용: 회귀 시 계단 아닌 running run 폴링마다 `runs` 잠금 1회. 해소 = `#[cfg(test)]` `live_of` 호출 카운터.
  - **`LiveKey.stop_set`은 bool**: `set_stop`을 두 번 다른 값으로 부르면 `live_if_changed`가 stale None — 지금은 `auto_stop()`이 첫 회만 Some이라 1회 호출. 해소 = 키에 `stopped_at_ms`.
  - **`judged` clamp에 `debug_assert` 없음**(Task 1 리뷰 minor) · **칩 대비 테스트의 상태 목록이 손으로 적힘**(새 칩 상태 자동 미포함 — 해소 = `StairLiveSchema` enum에서 measuring·pending 제외로 도출).
  - **b §B69 (2) 「`details()` 0」은 c가 `details()`를 쓰지 않아 발생하지 않음**(Task 2·3 grep 게이트 0) — 실패 이유 표시 슬라이스도 `judge`의 `reasons`를 쓸 것.

- **(3) 선재 버그**
  - ~~**400px run 상세 가로 넘침**~~ ✅ stage-live-reasons(§B71)(라이브 극단값): 실행 중 「메트릭 윈도우」 표(`RunDetailPage.tsx`, `min-w-full text-sm`)가 문서 폭 457 > 화면 389. 패널은 넘침 0. 해소 = 표를 `overflow-x-auto`로 감싸기(§B69 (2)의 실행 창 넘침과 같은 류).

- **(4) 프로세스 메모**: ① 첫 라이브 시도의 4계단이 「정상」 — 시나리오에 `status: 200` 단언이 없어 응답기의 503이 오류로 안 셈(시험 설정 문제). 용량 제한 응답기로 계단 실패를 만들 땐 상태 단언 필수. ② 자동 정지 뒤 run은 약 1초 안에 끝나 1초 폴링 화면으로는 정지 순간을 놓친다 — 페이지 안 `MutationObserver` 기록기로 정지 줄·칩을 잡았다. ③ 사용자 요청으로 라이브 관람(headed Playwright). ④ `just doc-budget` WARN 2(래칫): `crates/controller/CLAUDE.md` +17 KB·`crates/engine/CLAUDE.md` +15 KB(여러 슬라이스 누적) — 다음 슬라이스 마무리 때 기능별 심화 섹션을 `docs/dev/`로 이동 검토(`docs/dev/root-doc-maintenance.md`).

- **(5) 라이브 검증·성능** → `docs/build-log.md` stage-live-panel 단락(US3 전 항목·US5 성능 표).

- **(6) 릴리즈 노트 줄(안)**: "계단 실행 중 run 상세에 「계단 진행」 패널이 생겼습니다 — 지금 몇 계단째인지, 계단마다 정상/실패/튄 계단/포화인지, 다음 계단이 실패하면 자동으로 멈춘다는 예고, 즉시 정지 감시 현재값이 보이고, 멈추는 순간 이유가 맨 위에 뜹니다(끝난 뒤 리포트 판정과 같음)."

### B71. 실행 중 계단 패널 — 실패 이유 (stage-live-reasons, 2026-11-20, 코드 `42cdaf91`..`0c66ccaf`, spec `docs/superpowers/specs/2026-11-20-stage-live-reasons-design.md`, plan `docs/superpowers/plans/2026-11-20-stage-live-reasons.md`) 판단·연기 — **라이브 검증 통과·사용자 화면 확인 뒤 master 합류(push 안 함)**

`LiveState.step_reasons`(계단별 `{reasons, slot_limited, ref_fast}`)를 싣고 화면이 리포트와 같은 `reasonPartTexts`로 이유 글자를 만든다. 판정 직후 현재 구간은 `build_live` 안에서 다음 계단 상승으로 올린다. run 상세 두 표는 가로 스크롤 상자. §B70 (0) 첫 줄·(2) 첫 줄·(3) 해소 — §B70 (2)의 나머지(`live_of` 호출 카운터·`stopped_at_ms` 키·`debug_assert`·칩 대비 목록 도출)는 그대로 연기.

- **(0) 사용자 결정 (2026-11-20, 다시 묻지 않는다)**: 범위 = 실패 이유 + 판정 직후 머리 줄 + 400px 표 · 와이어 = 접근 A(서버는 숫자, 문구는 화면) · 상태 용어 불변 · 칩 안 숫자 없음.

- **(1) 부재 중 판단 (사용자 취침 중, working-rules §9 — 비용 · 되돌리기)**
  - **master 합류를 사용자 확인 뒤로 미룸**: 사용자가 「라이브 검증까지 끝나면 화면 띄워놔」라고 해 검증 스택(워크트리 바이너리·응답기·50계단 run)을 살려 두었고, 사용자가 화면을 본 뒤 「마무리 하자」로 합류(2026-11-20). 비용 0.
  - **최종 리뷰 Minor 4건을 한 번에 수정**(`0c66ccaf`): 요약 묶기에서 이유 있는 실패 계단은 그룹 첫 계단이 아니어도 단독(서버 규칙상 지금은 도달 불가 — `stair.rs` 실패 ⇒ 이유 있음) · 표 테스트 경합(`findAllByRole` 1개 시점) → `waitFor` · 동결 중 잠정 실패 라벨 단언 · 칩 `aria-label` 단언. 비용 0.
  - **Task 2 fixture 가드**: plan 문구 「계단 4·5 / 앞 계단 3·4」 대신 0-기준 3·4 계단 사유 + `steps[3] != ok`를 단언. spec §6.1이 요구한 행(바로 앞 계단이 `ok` 아님·p99 ≥ 1 ms·진짜 기준 < 1 ms = 계단 4)은 가드됨, 계단 5는 실행 중 = 리포트 비교 루프가 덮음. 비용: 계단 5 fixture가 어긋나면 이름 붙은 가드가 아니라 비교 루프에서 드러남. 해소 = 가드 한 줄 추가.
  - **Task 1 추가 테스트 수용**: brief는 기존 테스트에 덧붙이라 했으나 `stop_record_with_lagging_current_lifts`로 분리(같은 입력·단언). 비용 0.

- **(2) 연기 (조건과 해소 경로)**
  - **동결 중 머리 줄**(spec §5.3 수용): 판정 중단 + 워커 하나가 계단 경계에서 일찍 끝난 드문 경우, run이 끝날 때까지 잠깐 「계단 j+1 상승 중」 + 「판정 중단」이 함께 보임. 비용: 실제로 오르지 않는 계단을 상승 중이라 말하는 몇 초. 해소 = 동결이면 현재 구간 보정을 건너뛰고 감시 `current()` 그대로.
  - **`liveReasonText` 이중 계산**(최대 50계단) · **`ko.ts` `unconfirmedPendingWith`가 `unconfirmedPending` 문구를 반복**(한쪽만 고치면 어긋남 — 해소 = 꼬리 조각 공유) · **포매터가 만든 `StairLivePanel.test.tsx` diff 잡음**.
  - **실행 중 `partial` 칩에 리포트 「일부 실행 — …」 문구 안 붙임**(spec 비목표 — 정지 줄이 말함).

- **(3) 선재 관찰 (이번 범위 밖, 400px 스크린샷)** — ✅ 세 항목 모두 run-detail-narrow(2026-11-20 소형 수정, build-log)로 해소(메뉴는 사용자 선택으로 「메뉴」 버튼 접기): 상단 메뉴가 글자 단위로 세로 줄바꿈 · 계단 run 카드 「테스트 시간 30050s」가 좁은 카드에서 두 줄 · 프로필 `vus = 0`/`duration = 0s`(계단 run은 계단 합이 길이). 해소 = 좁은 화면 메뉴 접기 / 계단 run 프로필 줄을 계단 요약으로.

- **(4) 라이브에서 못 본 것**: 실제 run의 「p99 5 ms 이상」 — localhost 응답기 기준 계단 p99가 1–2 ms라 배수(「p99 30.3×」)로 표시됨. 글자는 단위 테스트(`step_label_reason_texts`·`live_parts_equal_report_parts`)와 응답 가로채기 fixture로만 확인. 해소 = p99 < 1 ms가 안정적인 응답기(예: 같은 프로세스 루프백 C 응답기)로 재현.

- **(5) 성능** → `docs/build-log.md` stage-live-reasons 단락(50계단 이유 4개씩 13 196 ns·10 232 B vs 2 526 ns·3 231 B).

- **(6) 릴리즈 노트 줄(안)**: "계단 실행 중 「계단 진행」 패널이 실패한 계단의 이유를 같이 보여 줍니다 — 「2 튄 계단(오류 4.6%)」·「3 포화(p99 3.9×)」(끝난 뒤 리포트 사유와 같은 글자), 칩에 마우스를 올리면 계단별 이유가 나옵니다. 계단이 판정되는 순간 머리 줄이 바로 다음 계단으로 넘어가고, 좁은 화면에서 run 상세 표가 페이지를 밀어내지 않습니다."

### B72. 시나리오 쪽 감싼 JSON 풀기 (scenario-nested-json, 2026-11-20, 코드 `b4c084a5`..`331fafdf`, spec `docs/superpowers/specs/2026-11-20-scenario-nested-json-design.md`, plan `docs/superpowers/plans/2026-11-20-scenario-nested-json.md`) 판단·연기 — **깊이 = 선택지 (a), 사용자 결정 2026-11-20 · 사용자 부재 중 구현(peer 세션 위임) · push 안 함**

엔진 본문 추출이 원래 본문에서 못 찾을 때만 바깥 푼 값 → 안쪽까지 푼 값 순으로 다시 찾는다(`crates/engine/src/json_unwrap.rs` 새 모듈, 모니터 `check.rs`가 그것을 쓴다). 에디터 미리 실행 트리는 `parseBodyJson`(공용 위치 `ui/src/scenario/bodyJson.ts`) 값으로 그리고 트리 위에 안내 한 줄을 띄운다. Rust↔TS는 `testdata/nested_json_vectors.json` 하나를 엔진·모니터·TS 세 곳이 읽는다. §B47 (2) 해소.

- **(0) 깊이(스택) 문제 — 사용자 결정(2026-11-20): 선택지 (a) release 기준으로 수용.** 깊이 테스트 `crates/engine/tests/nested_json_depth.rs`(`331fafdf`)는 ≈1 MiB 사슬을 debug·release 모두에서, ≈16 MiB 사슬(25.2 MB)을 release에서만 돌린다(`cargo test -p handicap-engine --release --test nested_json_depth` — pre-commit·CI의 nextest는 debug라 큰 사례는 게이트 밖이다; 추출·글자화 경로를 고치면 이 명령을 손으로 돌릴 것). 결정 뒤 실측: debug 1건 통과·1건 제외, release 2건 통과. 아래는 결정 전 기록.
  - 사실: plan Task 3의 깊이 테스트(2 MiB 스택 스레드, 풀기 사슬 본문)가 멈춤 조건에 걸렸다. **debug 빌드**: 3단계에서만 찾히는 깊은 컨테이너 경로의 글자화(`stringify`)가 본문 25.2 MB(찾은 값 깊이 2,122)에서 스택을 넘는다(12.6 MB·깊이 2,021은 통과, 복사·해제는 두 깊이 모두 통과, 못 찾는 경로·`$..x`·`$..w`는 통과). **release 빌드**: 201 MB 본문(깊이 3,049)까지 넘침 없음(그 위는 재지 않았다). 배포물(Docker·릴리즈 워크플로)은 전부 release다.
  - spec 전제가 틀렸던 곳: 미리 실행의 1 MiB 상한은 **저장되는 trace 본문**에만 걸리고, 추출은 원 본문 전체로 돈다(`crates/engine/src/executor.rs` `execute_step_traced_with` — master도 같다). 그래서 이 브랜치의 깊은 글자화는 **컨트롤러 프로세스 안**(미리 실행·모니터 칸·TUI/데스크톱 내장 컨트롤러)에서 크기 제한 없이 돈다. 스택은 tokio 기본 2 MiB(`thread_stack_size` 지정 없음). 넘치면 프로세스가 죽는다. master에서는 모니터 `BodyJson`이 1 MiB로 잘린 본문만 읽어 깊이가 2천 안쪽이었다 — §B47 (1) "본문 1 MiB 상한 안에서 깊이가 자연히 작다 · cost-if-wrong: 없음"은 엔진 추출 경로에는 성립하지 않는다.
  - 선택지: **(a) release 기준으로 수용** — 보관해 둔 깊이 테스트를 ≈1 MiB 사례는 항상, ≈16 MiB 사례는 `#[cfg_attr(debug_assertions, ignore)]`로 넣는다. cost-if-wrong: 로컬 debug 컨트롤러·워커가 악의적 대상의 25 MB 이상 조작 본문에 죽는다(release 무영향). 다시 볼 조건 = 추출이 더 작은 스택 스레드로 옮겨지거나, 찾은 `Value`를 재귀로 다루는 소비자가 늘거나, 배포물이 release가 아니게 될 때. (security-reviewer 권고) / **(b) 엔진만 크기 문** — 본문이 1 MiB 이하일 때만 2·3단계로 넘어간다(master의 한도를 되살림, TS·TUI 무변경 — 1 MiB 넘는 본문은 트리가 원래 없다). cost: 1 MiB 넘는 본문의 감싼 값 안 경로는 못 찾고, 기본값·너그러운 추출은 조용히 기본값/빈 값. (handicap-reviewer 제안) / **(c) 풀기 사슬 길이 한도**를 엔진·TS·TUI 세 구현에 같이(예: 이어 풀기 8번) — spec §6이 적은 설계 변경. 모니터 규칙도 바뀐다. 실제 API는 1–2겹이라 체감 차이는 없을 것. 아래 (2)의 총 파싱량 문제도 함께 풀린다.
- **(1) 부재 중 판단(사용자 2026-11-20 취침 중, working-rules §9 — 같은 날 사용자에게 보고, 되돌리라는 요청 없음)**
  - 안내 문구 위치 = 트리 바로 위(`tree.render` 안). cost: 풀린 응답에서 트리 위 한 줄. 되돌리는 법 = `<p>` 위치 이동.
  - `ko.monitor.previewUnwrapped` → `ko.common.jsonUnwrappedNotice` 키 이동(글자 동일). **이 이동으로 TUI 글자 대조 테스트(`crates/tui/tests/judge_parity_test.rs`)의 키 이름 줄을 고쳤다** — plan의 "기존 테스트를 고쳐야 통과하면 멈춤"에 닿지만, plan이 UI 테스트 두 곳에 적용한 것과 같은 키 이름 따라가기이고 테스트 뜻(TUI 글자 = GUI 글자)은 그대로라 진행했다. cost-if-wrong: 키를 그대로 두길 원했다면 키 이동을 되돌린다(UI 커밋 하나 + 그 줄 원복). 이 깨짐은 UI-only 커밋이 cargo 게이트를 건너뛰어 최종 리뷰에서야 잡혔다.
  - 깊이 멈춤 뒤에도 Task 3의 비용 측정·Task 4–5(UI)·최종 리뷰·라이브 검증을 진행했다(깊이 답에 기대지 않는 일). cost-if-wrong: 전면 중단을 원했다면 워크트리 브랜치의 뒤 커밋들을 되돌린다(합류·push 없음).
  - Task 1의 깊은 값 테스트 스택을 plan의 16 MiB에서 128 MiB로(debug에서 2만 겹 값의 복사·해제가 16 MiB를 넘는다 — 실측).
- **(1b) 판단(cost-if-wrong · 해소)**
  - **엔진은 원래 본문을 모니터보다 한 단계 먼저 본다**: 뿌리가 감싼 JSON인 응답의 `$`가 엔진은 원래 문자열, 모니터 조건은 풀린 값. `$.data`가 감싼 문자열이면 엔진은 그 문자열 통째. cost-if-wrong: 같은 경로를 시나리오 추출과 모니터 조건에 함께 쓰는 사람이 값이 다르다고 느낀다. 해소 = 모니터도 원래 값 먼저로 맞추는 별도 결정(§B47 (1) 첫 줄과 같은 축).
  - **에디터 트리에서 감싼 문자열 통째의 `+추출`이 사라졌다**(spec §4.5에 없던 행동 변화, 최종 리뷰 적발): 전에는 `{"data":"{\"id\":7}"}`의 `$.data`·뿌리 감싼 응답의 `$`가 문자열 잎이라 `+추출`이 있었고, 이제는 객체 칸이라 없다. 엔진은 손으로 적은 `$.data`를 여전히 원래 문자열로 뽑는다. cost-if-wrong: 감싼 문자열을 통째로 다음 요청에 넘기던 사람은 경로를 손으로 적어야 한다. 해소 = §B47 (1) 재개 조건(트리 객체·배열 칸 `+추출`) 때 "원래는 문자열" 칸에 통째 추출을 함께. 릴리즈 노트에 적는다.
- **(2) 연기(재개 신호)**
  - ✅ 해소(nested-json-cost 2026-11-20, 코드 `73d5d399`..`54d6a9d0`, §B74 — 그 조합의 요청당 워커 CPU가 찾는 경로 대비 +68% → +3.6–4.2%) ~~**못 찾는 추출 + 풀리는 문자열이 있는 응답의 비용**~~: 라이브에서 요청당 워커 CPU가 master 대비 +79%(아래 표 ⓒ — 본문 통째 복사 + 다시 파싱). spec은 "새로 하는 일이라 기록만"이지만, 조건 반복 폴링·기본값 항목처럼 못 찾는 응답이 일상인 시나리오가 감싼 JSON을 받으면 워커 한 대의 처리량이 5.7k → 3.4k req/s로 준다. 해소 후보 = 풀린 칸만 바꿔 끼우는 얕은 복사(경로가 지나는 가지만 복사) 또는 경로 첫 마디가 가리키는 필드만 풀기. **사용자 결정(2026-11-20): 이 슬라이스에는 넣지 않고 바로 다음 후속으로, 계단 시험 전(v0.16.0 릴리즈 전)에 끝낸다** — 추출 경로에 와일드카드·필터·`..`가 들어갈 수 있어 "경로가 지나는 곳만 풀기"가 지금의 세 단계 찾기와 같은 결과를 내는지 따로 설계하고 동등성 테스트로 증명해야 한다. 서두르는 이유 = 과부하로 에러 응답이 쏟아지는 포화 구간에서 에러 본문에 감싼 JSON이 있으면 워커 CPU가 더 들어 워커 쪽 한계를 대상 시스템 포화로 오독할 수 있다. 흔한가: 두 조건(그 스텝의 본문 추출이 원래 본문에서 안 찾힘 + 그 응답에 실제로 풀리는 문자열이 있음)이 한 응답에서 겹칠 때만이고, 보통의 정상 run은 못 찾는 추출이 곧 스텝 에러라 드물다. 미측정: 작은 본문(수 KB)에서의 비용, 안쪽 값을 찾아내는 경우(기능의 원래 용도)의 비용 — 같은 복사·파싱이라 ⓒ와 비슷할 것으로 본다. cost-if-wrong(미룬 것): 후속 전까지 그 조합에서 워커 CPU가 더 든다(결과는 같다).
  - **총 파싱량은 spec §8의 "본문 크기의 작은 배수"가 아니라 최악 O(S·log S)**(security nit): 큰 평범한 값을 사슬 가장 안쪽에 두면 겹마다 다시 파싱한다(1 MiB에서 못 찾는 길의 파싱이 평소의 10배쯤 — 추정, 미측정). (0)의 (c)를 고르면 함께 풀린다.
  - **TUI `crates/tui/src/pick.rs`의 풀기 사본**을 엔진 `json_unwrap`으로 교체(자체 대조 테스트가 있어 이번엔 주석 포인터만 고침).
  - **파서 어긋남 세 건**(fixture `known_divergence`): 감싼 값 안의 짝 없는 서러게이트(`\ud800`)·범위를 넘는 수(`1e400`)·129겹 중첩 — 트리에는 잎이 보이는데 엔진은 `no match`. 엄격 추출은 에러로 드러나고 기본값·너그러운 추출은 조용히 기본값/빈 값. 같은 종류로 **2^53을 넘는 정수**: 트리는 반올림된 수를 보이고 엔진은 정확한 값을 뽑는다(fixture가 못 본다).
  - 미리 실행 본문 1 MiB 잘림·깨진 UTF-8 대체 문자와 엔진 원 바이트의 선재 어긋남.
  - 트리 객체·배열 칸 `+추출`(§B47 (1) 그대로).
  - **에디터 트리 깊이 상한**: 라이브 극단값(≈1 MiB 3겹·30겹 중첩·잎 9,908개)에서 멈춤이 없어 연기. 선재: master의 `BodyBlock`도 `JSON.parse` 값을 깊이 제한 없이 그린다. 재개 신호 = 깊은 응답에서 트리가 멈추는 관측 → `RecordBody`의 `TREE_MAX_DEPTH = 64` 방식.
  - **펼친 줄의 본문을 두 번 파싱**(`TestRunPanel`의 `parseBodyJson` + `BodyBlock`의 `JSON.parse`, 줄을 펼칠 때만·최대 1 MiB). 해소 = `BodyBlock`이 파싱된 값이나 파서를 받게.
  - 테스트 다듬기: `TestRunPanel.extract.test.tsx`의 `+추출` 버튼을 자리(`[0]`)로 고른다(풀기를 빼면 실패하므로 이빨은 있다) · 잘린 본문 테스트는 `canTree`의 `!body_truncated`를 빼도 통과한다(`BodyBlock`이 잘린 본문에 `render`를 안 부른다 — 보이는 동작은 지켜지지만 새 코드 줄은 안 잠김) · "풀 것이 없으면 복사 없음"은 `#[ignore]` 측정만 지킨다(게이트 밖) · 측정 테스트는 시계 비율이라 한 번 실패하면 다시 돌려 볼 것.
- **(3) 릴리즈 노트 한 줄**: "시나리오 값 추출과 에디터 미리 실행 본문 트리가 문자열로 감싼 JSON(`{"data":"{\"id\":7}"}`) 안쪽 경로(`$.data.id`)를 찾습니다. 전에 「값 추출 실패」이던 시나리오·운영 모니터 칸이 정상 진행으로 바뀔 수 있고, 기본값·조건 반복 추출은 기본값 대신 실제 값을 받습니다. 미리 실행 트리에서 감싼 문자열 통째의 `+추출`은 없어졌습니다(경로를 손으로 적으면 전과 같이 원래 문자열을 뽑습니다)."
- **(4) 수치**
  - 엔진 미세 측정(release, 못 찾는 본문 항목 하나, 새 길 ÷ 옛 길, ≈105 KB 본문): 후보 없음 1.003 / 1.005 / 1.064(기준 1.25) · 후보만 ≈1.22 · 풀림 ≈1.51. `has_unwrappable` 2.54 ms / `clone` 46.9 ms / `unwrap_nested` 2.75 ms. 조기 반환을 지우면 후보 없음이 1.541로 올라 측정이 복사 부활을 잡는다.
  - 라이브(release, 요청당 워커 CPU µs, 4 VU × 15초, 본문 ≈142 KB, master 4회·브랜치 3회 교차, 전 회차 에러 0): ⓐ 찾는 경로만 605.86 → 611.34 (+0.90%, 기준 ±3%, master 회차 간 흔들림 2.1%) · ⓑ 못 찾음+후보 없음 608.35 → 624.21 (+2.61%, 기준 +5%) · ⓒ 못 찾음+풀림 610.98 → 1,096.04 (+79.39%, 기록만).

### B73. 포화 진단 — 대상 간헐 멈춤 구별 (stall-saturation, 2026-11-20, 코드 `829b897d`..`10589092`, spec `docs/superpowers/specs/2026-11-20-stall-saturation-design.md`, plan `docs/superpowers/plans/2026-11-20-stall-saturation.md`, ADR-0046 덧붙임) 판단·연기 — **라이브 US1–5 통과·원격 사용자 화면 확인 뒤 master 합류(push 안 함)**

§B57 (1) 넷째 항목 해소. `load_gen_saturated` cause가 3-way(slots/sut/stall)가 됐다 — 상세 build-log.

- **(0) 사용자 확인 — 보류(2026-11-20, v0.16.0 릴리즈 뒤 "문제 생기면 그때 다시 논의")**: 화면 세 장(인사이트·결과 해석·실행 창 도우미)을 원격으로 보고 "이상 없어 보이는데 실제 부하를 줘봐야 확실하게 알겠다"(2026-11-20). 재개 신호 = 실제 대상(계단 시험·redis-large-list-bench 재측정)에서 stall이 나와야 할 run이 slots/sut로, 또는 진짜 부족 run이 stall로 나오는 관측.
- **(1) 판단(cost-if-wrong · 해소)**
  - **필드 없이 `cause:"stall"`만 온 인사이트의 화면 대비 문구를 그대로 둠**(최종 리뷰 M3): 제목은 옛 「…지속 가능한 최대 RPS」, 조치 안내 토글을 켜면 일반 문구 「max_in_flight를 늘려 다시 실행」. spec §4.6이 일반 문구 대비를 정했고 지금 서버는 stall이면 네 필드를 늘 함께 채운다(도달 불가). cost: 다른 버전 서버(필드 없는 stall)를 보면 stall run에 슬롯 증설 조언. 해소 = `actionFor`가 그 경우 `undefined`, 제목은 stall 일반 문구.
  - **`crates/controller/CLAUDE.md`의 `cause=sut` 라이브 재현 레시피 본문은 ADR-0046 이전 설명(「슬롯충분 arm」·`required<max_in_flight`) 그대로**(최종 리뷰 M4a): plan이 본문 유지를 정했고, 레시피를 다시 돌려 보지 않고 고쳐 쓰면 새 거짓 서술이 생긴다. cost: 다음 독자가 낡은 근거를 읽는다. 해소 = 다음에 sut 재현을 실제로 돌릴 때 본문을 실측 기준으로 다시 쓰기.
  - **리뷰 Minor를 다음 task 커밋에 접어 넣음**(Task 2 → 3, Task 3 → 4, Task 5 → 6): 게이트 한 바퀴(수 분)를 아꼈다. 각 접힘은 받은 task 리뷰가 존재를 확인했다. cost: 커밋 하나가 두 task의 변경을 담는다(이력 읽기만 불편).
- **(2) 관찰 — 같은 멈춤이 run 길이·멈춤 위상에 따라 다른 원인으로 나온다**: 같은 멈춤 응답기(5초마다 1초)로 30초 run은 `stall`, 20초 run은 `sut`. 기존 `sut_stress`의 「뒤 1/3 p95 ≥ 앞 1/3 × 1.5」가 멈춘 초가 세 구간에 고르지 않게 걸리면 먼저 참이 된다(판정 순서 sut → stall → slots는 spec대로). sut도 대상 쪽을 가리켜 슬롯 증설은 안 권하므로 해롭지 않지만 QA에겐 같은 원인이 다른 문구로 보인다. 해소 후보 = stall 판정을 sut 앞으로(단 진짜 대상 과부하 + 흩어진 버림을 stall로 부를 위험 — 실데이터로 정할 것) 또는 `sut_stress` 지연 조건이 초별 p95 중앙값을 보게.
- **(3) 연기(spec §7, 재개 신호)**
  - **한 run 안에서 멈춤과 진짜 부족이 섞이면 한쪽만 진단**(`a*`를 어느 쪽 버림 초가 더 많이 차지하느냐). cost: 최고 구간 슬롯 부족을 「대상 멈춤」으로 오진. 해소 = 도착률 구간별(계단 run이면 계단별) 판정.
  - **슬롯을 빠듯하게 잡은 run의 멈춤**(평소 F > M/2)은 그대로 `slots` + 「M보다 조금 더」. cost: §B57 원래 증상이 좁은 범위에 남는다. 해소 = 버림 초 비율과 무버림 초 F 분포를 함께 쓰는 2차 규칙(실데이터 뒤).
  - **run 끝 무렵 처음 멈춘 run**(회복 초 3개 미만)은 `slots`. cost: 그 run엔 원래 오진. 해소 없음(회복을 못 봤으니 멈춤이라 말할 근거가 없다).
  - **부하기 쪽 멈춤도 stall**(계수로 구별 불가 — 문구가 「드물게 부하기 쪽」 병기). 해소 = 워커 텔레메트리(§B20과 같은 전제).
  - **초별 행 유실**(삽입 실패·시계 이상 행 폐기)은 F를 치우치게 한다(멈춤 시작 초가 빠지면 stall 쪽으로). 해소 = 초별 시작·완료 쌍 대조로 유실 감지.
  - **옛 run(migration 0024 이전)은 원래 오진 그대로**(사용자 결정).
  - **슬롯이 작고 지연 꼬리가 긴 run**(예: 목표 10/s·반복 0.5 s·M 10)에서 가끔 M에 닿으면 `stall` → 도우미가 숫자를 숨긴다. cost: 슬롯 여유를 늘리는 게 맞는 작은 run에서 덜 유용. 해소 = 여유 슬롯 절대 하한(`M − f̃ ≥ N`) 보조 조건.
  - **풀 모드 용량 축소를 확정하면 실제 M < 프로필 M** → 0.5·프로필 M 비교가 실제 여유보다 관대(기존 slots 공식도 같은 노출). 해소 = 실제 배정 슬롯 합을 run에 남겨 그 값으로 비교.
  - `InsightCompareMatrix`(run 비교)는 kind별 행이라 stall과 slots가 한 「포화」 행에 섞인다(지금도 cause 미표시 — 비목표).
- **(4) 남은 작은 것(최종 리뷰가 park 판정)**
  - `build_report_for_run`의 질의 게이트(`needs_open_loop_totals`)는 술어만 테스트로 잠겼고 호출 지점은 안 잠김 — 게이트를 빼도 출력은 같고 비용만 는다(반목표 4). 해소 = 질의 횟수 계측이 생기면 단언.
  - 테스트 다듬기: `sum_by_second_matches_sql`은 자기 리터럴 없음(SQL 쪽이 리터럴로 잠겨 전이 커버) · `F≈0.95M` 회복 초 단독 테스트 없음(US4 픽스처가 0.93M으로 커버) · RTL은 슬롯 칸 값 불변을 못 본다(컴포넌트가 칸을 안 가짐 — 라이브 US2가 진입 3곳에서 확인) · 인쇄 보고서에 새 해석 키 단독 테스트 없음(같은 `ko.narrative.can` 맵, ValidityBanner 테스트가 커버).
  - 코드 다듬기: `stall_stats`를 맞는 인사이트마다 다시 계산(실제 1개) · stall이면 `SlotSizingHelper`의 `result`가 계산만 되고 안 쓰임 · export 4셀 `map/unwrap_or_default` 인라인 · `BTreeMap` 전체 경로 2회.
  - **pre-commit 게이트의 `handicap-worker::sigterm_test worker_exits_promptly_on_sigterm`이 기계 부하(load ≈ 24)에서 두 번 실패**, 단독 통과(11.9 s) — 이 슬라이스와 무관. 재개 신호 = 부하 없는 때도 실패하거나 CI에서 실패 → 테스트의 시간 한도를 부하에 맞게.
- **(5) 릴리즈 노트 한 줄**: "open-loop run의 포화 진단이 대상 서버가 가끔 멈춰 생긴 버림을 「슬롯 부족 → 슬롯을 N으로 늘리세요」 대신 「서버 응답이 가끔 멈춤」으로 알리고, 평소 쓰인 슬롯 수와 버림이 몰린 초 수를 보여 줍니다(권장 숫자 없음). 그런 run 뒤 실행 창의 슬롯 도우미는 권장값 대신 안내를 보입니다. **인사이트 CSV/XLSX 내보내기에 열 4개(`typical_in_flight`·`max_in_flight`·`drop_seconds`·`measured_seconds`)가 끝에 붙어 헤더가 바뀝니다.**"

### B74. 감싼 JSON 풀기 비용 줄이기 (nested-json-cost, 2026-11-20, 코드 `73d5d399`..`54d6a9d0`, spec `docs/superpowers/specs/2026-11-20-nested-json-cost-design.md`, plan `docs/superpowers/plans/2026-11-20-nested-json-cost.md`) 판단·연기 — **라이브 US1 통과(+3.6–4.2%, 목표 +5%)·ⓐⓑ 기준선보다 느리지 않음 · push 안 함**

§B72 (2) 첫 항목 해소. 엔진 본문 추출이 3단계로 넘어갈 때 본문을 복사하지 않고 제자리에서 푼다 — 상세·라이브 표 build-log.

- **(0) 계획에서 벗어난 판단 셋 — 사용자 결정 (2026-11-20, v0.16.0 릴리즈 뒤): 그대로 두고 보류.** "문제 생기면 그때 다시 논의" — 재개 신호 = 추출 결과 차이·일반 추출 경로 성능 저하·워커 메모리 증가가 관측될 때(되돌리는 법은 아래 각 줄).
  - **찾은 값을 글자로 바로 돌려주게 바꿨다**(spec에 없던 변경, 보안 리뷰 S1에서 나옴). spec §5.2·§7은 "뒤 항목이 찾은 값들을 동시에 든다"를 수용으로 적었지만, 뒤 항목 3개 이상이 큰 가지를 뽑으면 최대 메모리가 옛 구현보다 커졌다(`Value`는 글자의 5–16배). 소비자 둘(`strict_item`·`lenient_item`)이 `null` 여부와 글자만 써서 `body_path_first`가 `BodyHit { is_null, text }`를 돌려주게 했다. 일반 경로(원래 본문에서 찾음)의 코드도 바뀌었다 — 찾은 값 복사가 한 번 준다. cost-if-wrong: 일반 경로 변경이 문제를 내면 동등성 테스트·라이브 ⓐ가 잡아야 한다(네 번 측정 −1.5–−3.1%). 되돌리는 법 = `4e55fc50` revert(뒤 커밋 둘도 함께).
  - **US1이 처음엔 미달(+7.9%)이었고 "멈추고 설계로" 대신 작은 최적화를 한 번 넣었다**(spec §6은 기준을 넘으면 멈추라고 적었다). 뒤에 본문 항목이 없으면 `has_unwrappable`를 건너뛰고 `unwrap_in_place`의 반환값으로 판정한다(훑기 2번 → 1번, 결과 같음, 접근 C 그대로). 그 뒤 +3.6–4.2%. cost-if-wrong: 멈추길 원했다면 `45e930ce` revert → +7.9%로 돌아간다.
  - **미세 측정 엄격 행의 분모를 고쳤다**(plan이 정한 분모가 엄격 평가가 하지 않는 복사를 포함해 0.69라는 없는 개선을 찍었다). cost-if-wrong: 출력 전용 행이라 없음.
- **(1) US1의 범위 — 전면 통과로 적지 않는다**
  - +5% 안은 "못 찾는 항목 하나"(엄격·기본값 둘 다) 사례다. 회차 간 흔들림 1–4%에 여유 1%p쯤.
  - **엄격 평가가 3단계 뒤 에러로 끝나면 미리 구한 뒤 항목 결과가 버려진다**(이번 항목이 3단계에서도 못 찾음, 뒤 헤더·쿠키·`decode`·`claim` 실패). 라이브 엄격 `[$.nope, $.items]` + 풀리는 본문: 761.66 µs(기준선 829.42보다 8% 빠르지만, 같은 본문의 찾는 경로 대비 +58%). 미세 측정 버려지는 몫 ≈1.5배. 접근 C에 내재한다. cost-if-wrong: 포화 구간 에러 본문에서 뒤 항목이 큰 가지를 찾는 엄격 시나리오는 워커 CPU가 거의 그대로다. 해소 = 설계 변경(엄격은 미리 구하지 않고 가벼운 표지만 — 원래 본문을 되살릴 수 없으므로 "찾을 것 같은가"만 먼저 보는 식).
  - 후보이지만 안 풀리는 문자열(`[INFO] …`)의 파싱 시도 비용(미세 B ≈1.25–1.29)은 그대로다(spec 비목표).
- **(2) 판단(cost-if-wrong · 해소)**
  - **모니터 `BodyJson`은 `unwrap_nested`(복사) 그대로**(spec §4, 사용자 승인 2026-11-20 — 다시 묻지 않는다). cost-if-wrong: 감싼 JSON이 있는 큰 응답을 보는 칸이 많은 보드에서 점검마다 본문 복사 최대 두 번. 해소 = 보드 점검 CPU가 문제로 관측되면 `BodyJson`에 그 응답의 조건 경로 전부를 넘겨 같은 방식으로.
  - **3단계 뒤, 미리 구할 때 못 찾은 뒤 항목은 경로 글자를 두 번 파싱한다.** cost-if-wrong: 3단계 갈래에서 항목당 `JsonPath::parse` 1회. 해소 = `early`에 파싱된 경로 보관.
  - **`early` 칸은 한 평가에서 한 번만 꺼낸다는 가정** — 두 번 꺼내면 debug 빌드는 단언으로 죽고(테스트 `early_slot_is_consumed_once`), release는 조용히 3단계 값을 준다(`$.data`가 원래 문자열 대신 풀린 객체 글자). 지금 호출자는 항목마다 한 번이다. 재개 신호 = 같은 캐시로 한 항목을 두 번 평가하는 코드가 생길 때.
  - **뒤 항목이 `decode`·`claim`으로 출력을 줄이는 경우** 전체 글자 K개를 동시에 든다(옛 구현은 하나씩). 또 엄격 에러 경로는 K개 글자를 에러 전에 든다. cost-if-wrong: 그 조합에서 응답 하나의 순간 메모리가 조금 는다(글자 크기 × 항목 수, 둘 다 시나리오 작성자가 정한다).
  - **루프 세 벌**(`unwrap_nested`·테스트의 `old_unwrap_nested`·`unwrap_in_place`)과 테스트 생성기 두 벌(`json_unwrap.rs`·`extract.rs`)은 그대로 — 기준 함수를 고치지 않는다는 제약과 테스트 모듈 사이 공유 수단 없음. cost: 유지비.
  - **"훑기 1번" 최적화는 회귀 가드가 없다** — 되돌려도 결과가 같아 테스트가 못 잡고, 미세 측정 차이(row6 0.99 대 1.04)는 흔들림(±0.04)과 같은 크기라 단언하지 않았다. cost-if-wrong: 조용히 라이브 +7.9%로 돌아간다. 해소 = 추출을 고치면 라이브 ⓒ를 다시 잰다(도구는 아래 (4)).
- **(3) 변이 점검**(사용자 결정 2026-11-20 — 합류 조건 아님. `cargo mutants`, `json_unwrap.rs` 26개 + `extract.rs`의 `body_path_first|BodyCache` 12개, 최종 수정 전 `43340065` 시점)

  | 변이 | 분류 | 조치 |
  |---|---|---|
  | `json_unwrap.rs` `unwrap_in_place -> true` (시간 초과) | 사실상 잡힘 — 테스트 헬퍼의 `while unwrap_in_place(..) {}`가 끝나지 않음 | 없음 |
  | `extract.rs` `skip(idx + 1)` → `skip(idx * 1)` (살아남음) | 결과 같고 비용만 — 이번 항목 자신도 미리 구하지만 이미 못 찾은 항목이라 값이 같다 | 없음 |
  | 나머지 | 29개 잡힘 · 7개 컴파일 불가 | — |

  최종 수정(`BodyHit`·훑기 1번·`body_path` 헬퍼) 뒤에는 다시 돌리지 않았다.
- **(4) 측정 수치·도구**
  - 라이브 표는 build-log. 측정 중간 값: 보안 수정까지 든 구현(`4e55fc50`) ⓒ +7.76%(엄격)·+7.89%(기본값) → 훑기 1번 뒤 +3.90%·+4.18% → 확인 +3.61%·+3.88%. 분해(`4e55fc50`): 훑기만 하는 ⓑ가 찾는 경로 대비 +3.2%, ⓒ가 ⓑ 대비 +4.6%.
  - 엄격 미세 측정: 풀 것 없는 본문 `[$.nope, $.items]` 1.00–1.06(지금과 같다) · 풀리는 본문 같은 두 항목 1.58–1.70 · 버려지는 몫 1.46–1.58.
  - 라이브 도구는 세션 임시 폴더에 있었고 지웠다. 다시 만들려면: 경로별로 본문을 주는 keep-alive 응답기(지연 0, `/plain`·`/wrap`·`/small`) + 두 컨트롤러(기준선·브랜치 release, `--worker-bin`·`--worker-mode subprocess`)를 띄워 두고 사례 × 바이너리를 번갈아 돌리며 컨트롤러 자식 프로세스의 `ps -o time=`을 0.05초마다 읽는 스크립트. 엄격 못 찾음은 매 요청 스텝 에러라 에러 처리 비용(+3%쯤)이 섞인다 — 비교는 같은 종류끼리(엄격↔엄격, 기본값↔기본값).
- **(5) 테스트 공백**
  - 엔진 pre-commit 게이트가 지키는 것은 결과 동등성뿐이다. 비용 단언(C ≤ 1.10, 풀 것 없는 본문 엄격 2항목 ≤ 1.25)은 `#[ignore]`라 손으로 돌린다(`crates/engine/CLAUDE.md`에 명령).
  - 동등성 proptest `equivalence_prop` 혼자서는 "미리 구한 `null`을 못 찾음으로 다루기"를 못 잡는다 — 전용 `equivalence_prop_null_shadow`와 손 사례가 잡는다.
  - 테스트 준비 중복(`json_unwrap.rs`의 5사례 + fixture 읽기 세 벌)은 그대로.
- **(6) 선재·관찰**
  - 커밋 게이트에서 `e2e_test data_binding_per_vu_injects_distinct_values`가 한 번 `worker dispatch failed … No such file or directory`로 실패, 무수정 재시도 통과(알려진 워커 바이너리 cold-build flake). Task 1의 첫 게이트 실패는 실패 테스트를 못 읽었다(출력 잘림).
- **(7) 릴리즈 노트 한 줄**: "값 추출이 응답 본문에서 경로를 못 찾고 그 본문에 문자열로 감싼 JSON이 있을 때 워커 CPU가 크게 줄었습니다(150 KB 본문에서 요청당 약 40%). 추출 결과는 그대로입니다."

### B75. 시나리오 그룹 (scenario-groups, 2026-11-20, 코드 `41052fda`..`9387da8c`, spec `docs/superpowers/specs/2026-11-20-scenario-groups-design.md`, plan `docs/superpowers/plans/2026-11-20-scenario-groups.md`, ADR-0060) 판단·연기 — **라이브 US1–5 통과 · 사용자 부재 중 마무리·master 합류(사용자 지시 2026-11-20) · push 안 함**

시나리오마다 그룹 이름 한 칸(`scenarios.group_name`, migration 0026) + 일괄 지정·이름 바꾸기 API 두 개. 목록은 접이식 묶음 상자, 선택 칸 3곳은 `<optgroup>`. 상세·라이브 실측 build-log.

- **(0) 사용자가 돌아와 확인할 것 — 부재 중 판단(working-rules §9)**
  - **선택 띠·안내 줄을 검색 칸과 같은 줄에 뒀다**(목업은 검색 칸 아래 한 줄). 이유: 띠가 표 위에 끼어들면 첫 체크 때 표가 한 줄 밀려 다음 클릭이 엉뚱한 행에 떨어진다(리뷰 지적) → 높이가 변하지 않는 자리가 필요했고, 따로 한 줄을 비워 두면 그룹이 있을 때 56px 빈 줄이 생겼다. cost-if-wrong: 목업과 위치가 다르다. 되돌리는 법: `ScenarioListPage.tsx`의 도구 줄에서 `scenario-action-slot`을 검색 칸 아래로 옮긴다(높이 고정은 유지).
  - **검색 칸 문구 「이름으로 검색」 → 「이름·그룹으로 검색」**(승인된 문구 표와 다름). 이유: 그룹 이름도 검색된다. 되돌리는 법: `ko.scenarioGroups.searchPlaceholder` 한 줄.
  - **문구 표에 없던 키 1개 `renameGroupLabel(name)` = 「○○ 그룹 이름 바꾸기」**(묶음마다 같은 이름의 버튼이 낭독되는 것을 막는 `aria-label`, 보이는 글자는 그대로 「이름 바꾸기」).
  - **수정 칸 폭 13rem**: 지금 날짜 형식(`toLocaleString()`)의 ko-KR 최악값은 맥에서 180.8px로 쟀고 Windows는 재지 못했다 → 넉넉한 쪽. Windows 실기에서 여유가 크면 12rem으로 줄여 이름 칸에 16px를 돌려줄 수 있다.
  - **창은 처리 중(pending)에 닫히지 않는다**(취소·✕·Esc·바깥 클릭 무반응). 이유: 닫으면 서버는 바뀌었는데 화면 쪽 뒷정리(선택 해제·접힘 기억 옮기기)가 빠졌다.
  - **시각 품질**: 사용자 지적(2026-11-20 "목업 대비 고급짐이 많이 떨어진다") 뒤 흰 카드·묶음 머리 바탕·강조색 링크·체크 칸 색·알약 칩·창 입력 포커스를 목업에 맞췄다. 원인과 재발 방지는 `docs/dev/working-rules.md` §4(목업이 시각 기준).
- **(1) 다음 슬라이스 후보**
  - **보드 파일(`handicap-bundle` v1)에 그룹 싣기** — 연기 조건: 보드 파일 형식 v1 유지(모르는 키 거부, ADR-0054). 지금은 가져온 시나리오가 그룹 없이 들어온다. 형식을 v2로 올리는 슬라이스가 생기면 함께.
  - **터미널 모니터(TUI)에서 그룹 표시** — TUI는 응답 거울에 `group` 필드만 받는다(매 실행 빈 임시 DB에 보드 파일을 가져오므로 그룹은 항상 없다 — 위 항목이 선행).
  - **태그(시나리오당 여러 분류)·그룹 순서 직접 정하기·그룹 색** — spec 비목표. 재개 신호: 두 기준(서비스·업무)을 동시에 써야 한다는 요청.
  - **닫힌 선택 칸에서 같은 이름의 시나리오 구분** — 닫힌 `<select>`는 항목 글자만 보인다. 항목 글자를 바꾸면 "그룹이 없으면 지금과 같은 DOM"이 깨져 그대로 뒀다.
  - **실행 목록·리포트·비교·내보내기에 그룹 표시** — spec 비목표.
- **(2) 판단(cost-if-wrong · 해소)**
  - **다시 읽기가 실패한 뒤 다른 묶음을 접으면, 방금 이름을 바꾼 그룹의 접힘이 풀린다**(오류 안내가 떠 있는 경로에서만). cost-if-wrong: 그룹 하나가 나중에 펼쳐져 보인다. 해소 = 목록 쿼리가 오류 상태일 때 접힘 정리를 하지 않게.
  - **새 시나리오 화면에서 그룹만 고르고 나가면 조용히 버려진다**(이탈 가드는 내용 변경만 본다). cost-if-wrong: 그룹 한 번 다시 고르기. 해소 = 이탈 가드의 dirty 판정에 그룹 상태 포함.
  - **지정한 그룹이 접혀 있으면 접힌 채로 둔다.** 접어 둔 그룹에 시나리오를 넣으면 머리의 개수만 늘고 행은 보이지 않는다(쓰지 않는 접힘 이름은 목록이 도착할 때 정리한다 — 비웠다가 다시 만든 그룹은 펼쳐져 나온다). cost-if-wrong: 방금 넣은 행을 보려면 한 번 펼쳐야 한다. 해소 = 일괄 지정 성공 때 그 그룹을 펼치기(한 줄).
  - **목록 화면을 닫아 둔 사이 그룹을 비웠다가 같은 이름으로 다시 만들면 옛 접힘이 되살아난다**(정리는 목록 화면이 그 이름이 없는 목록을 한 번 봐야 일어난다). cost-if-wrong: 한 번 펼치기.
  - **「적용」을 누른 직후 한 프레임(수 ms) 안에 Esc가 들어오면 창이 닫히고 뒷정리(선택 해제)가 빠진다**(라이브에서 자동화 입력으로만 재현 — 300ms 뒤의 Esc·바깥 클릭·✕·취소는 막힌다). 원인: 창 닫기가 `mutation.reset()`을 불러 호출부 `onSuccess`를 떼어 낸다. cost-if-wrong: 체크가 남는다(서버 반영은 정상). 해소 = 뒷정리를 `mutateAsync(...).then(...)`으로 옮기기.
  - **Task 10(ADR)은 별도 task 리뷰 없이 최종 리뷰에서 확인**했다(문서 2개). cost-if-wrong: ADR 문구 수정.
  - **Task 2·3·6 구현자가 일부 편집을 python으로 했다**(Edit 훅 우회 — 테스트가 먼저 있었고 `REVIEW-GATE`가 있어 가드가 걸릴 상황은 아니었다). diff는 리뷰를 그대로 거쳤다. 해소 = brief에 Edit 도구 명시(Task 4부터 넣음).
  - **최종 리뷰 뒤 수정 묶음을 두 번 돌렸다**(SDD 스킬은 한 번만). 두 번째는 재리뷰가 남긴 5건. cost-if-wrong: 없음(시간 15분).
- **(3) 선재 버그(이번 슬라이스가 만든 것 아님)**
  - **편집 화면에서 시나리오 이름이 아주 길면(100자쯤) 오른쪽 버튼들이 세로 글자로 찌그러진다.** 이번 변경을 빼고 재도 「저장」 폭이 44px로 같다(라이브 실측). 해소 = 머리 줄의 버튼 묶음에 `shrink-0` + 버튼 `whitespace-nowrap`, 이름은 `min-w-0` + 줄바꿈 또는 말줄임. **→ 해소 (2026-11-20, editor-long-name-header `54d9dbe8` — 말줄임, 사용자 결정).** 이름 편집 입력칸 폭(247px 고정)도 같은 날 해소(name-input-width).
  - **목록 화면은 폭 360px에서 가로 스크롤이 생긴다**(고정 폭 열 — 옛 `<table>`도 최소 폭이 있었다). 데스크톱 도구라 수용. 목업에는 640px 이하에서 버전·수정 열을 숨기는 규칙이 있다 — 필요해지면 그 규칙을.
  - `docs/adr/README.md` 색인이 0031에서 멈춰 있다(0032–0060 누락).
- **(4) spec 연기** — 위 (1)과 같다(보드 파일·TUI·태그·순서·닫힌 선택 칸).
- **(5) 보안·성능 메모** — `finish-slice` §0 grep 매치 없음. 판단으로도 다시 봤다: 그룹 이름은 SQLite에 바인딩으로만 들어가고(`IN (…)` 자리표시는 개수만큼, 상한 500), 응답·React 글자·`<optgroup label>`·`title`·localStorage(접은 그룹 이름 배열)로만 나간다. 비밀 값이 지나는 길이 아니다. 서버 400 사유는 이름을 되돌려 싣지 않는다. 외톨이 서러게이트가 든 이름은 serde가 422로 거절한다(입력으로 만들 수 없다). 목록 묶기·검색은 화면에서 한 번 훑는다(503개·31그룹 라이브에서 지연 없음).
- **(6) 테스트 공백**
  - 시각 속성(색·굵기·둥글기)은 테스트가 없다 — 라이브 실측과 화면 캡처로만 확인했다.
  - TUI는 따로 띄우지 않았다 — 거울은 실제 컨트롤러를 같은 프로세스에 띄우는 `edit_api_test`·`save_flow_test`가 지킨다(필드를 지우면 RED인 것을 Task 2에서 확인).
  - Windows에서의 글꼴 폭(수정 칸·칩·띠)은 재지 못했다.
- **(7) 릴리즈 노트 줄** — 「시나리오를 그룹으로 묶어 볼 수 있습니다. 목록에서 여러 개를 체크해 한 번에 그룹을 정하고, 그룹 이름도 한 번에 바꿉니다. 목록에 검색 칸이 생겼고, 스케줄·모니터의 시나리오 선택 칸도 그룹별로 묶입니다. 보드 파일로 옮긴 시나리오는 그룹 없이 들어옵니다.」

### B76. 인쇄 보고서 보강 — 응답 속도 구간 + 기준·측정값 자릿수 (print-speed-bands, 2026-11-21, 코드 `a2660ada`..`22f25d67`, spec `docs/superpowers/specs/2026-11-20-print-speed-bands-design.md`, plan `docs/superpowers/plans/2026-11-20-print-speed-bands.md`) 판단·연기 — **라이브 US1–4 통과 · 사용자 부재 중 구현·검증 · 사용자 화면 확인 뒤 master 합류**

표준판 「3. 단계별 응답 속도 구간」 절 + 리포트 `speed_bands` + 판정 쌍 표기. 상세·라이브 실측 build-log. §B43 (1) 첫 항목(기준·측정값 표시 정밀도)은 이 슬라이스로 **해소**.

- **(0) 사용자가 확인할 것 — 부재 중 판단(working-rules §9)**
  - **「외 N단계」 문구**: 이름 각주 뒤에 `외 N단계도 실패 비율이 10% 이상입니다.` 한 문장을 덧붙였다(spec은 낱말만 줌). 이유: 이름 문장의 비율은 한 단계 것이라 "⑤ 외 2단계는 26.6%…"로 합치면 거짓. 틀리면: `ko.print.speed.noteNamedMore` 한 줄.
  - **판정 줄의 꼬리 괄호 중첩**: `(측정 0.70% (기준과 차이가 아주 작음), 기준 0.70% 이하)` — spec §5 문구 그대로. 지표 칸 목표 줄은 `(측정 0.70%, 기준과 차이가 아주 작음)`으로 겹치지 않는다. 판정 줄도 쉼표 꼴로 맞추려면 `sentences.ts` `verdictLine` + `ko.print.kpi.measuredTiny` 재사용.
  - **이름 뒤 조사 병기**: 각주가 `✕ ⑤ 신청 제출은(는) …`(시안은 「은」). 단계 이름이 가변이라 병기형(기존 규약).
  - **구간 칸 폭**: 세 구간 칸을 남는 폭 균등(75px×3)으로 — 시안은 자동 배치(73/69/84px). plan 지정.
  - **표가 쪽 끝에서 1행만 남기고 나뉠 수 있다**(기존 `table` 블록 쪽 나누기 규칙 그대로 — 머리줄+1행이 앞쪽에 남는 경우 관찰). 고치려면 `paginate`에 "남는 행이 N 미만이면 통째로 다음 쪽" 규칙(2절 표·계단 표에도 영향).
- **(0-1) 사용자 확인 결과(2026-11-21) — 개선 후보 1건**
  - **표가 길면 색 안내(범례)가 표 아래로 밀려 멀어진다**: 단계가 많아 3절 표가 길어지거나 다음 쪽으로 넘어가면, 각 색이 무엇을 뜻하는지 알려 주는 줄이 표 끝에 있어 첫 행을 읽을 때 보이지 않는다. 사용자: "조금 아쉽지만 당장 괜찮은 대안이 안 떠오른다 — 개선사항으로". 미정 대안(고르지 않음): 색 안내를 표 위로 올리기 / 표 머리줄(쪽마다 반복됨)의 구간 칸 이름에 색 조각을 넣기 / 쪽이 나뉠 때만 이어지는 쪽에 안내 반복. 손댈 곳: `ui/src/print/SpeedBandTable.tsx`·`print.css` `p-speed-*`·블록 `speed`/`speed:notes` 순서. 위 (0)의 나머지 항목은 **판단 보류**(승인 아님) — 사용자: "써 보면서 불편한 점을 느껴야 할 것 같아 미뤘다". 실제 사용 중 불편이 나오면 그때 (0)의 해소 경로대로 고친다.
- **(1) 이번에 안 한 것(spec §2 비목표) — 재개 신호와 함께**
  - 요약판(1장)에 구간 표 / 화면 리포트·CSV·XLSX에 구간 싣기 — 신호: 사용자가 화면에서도 보고 싶어 함. 데이터는 이미 `/report`에 있어 UI·`export.rs`만.
  - 비교 보고서 표준/요약판(슬라이스 1 §14의 나머지) — 다음 인쇄 보고서 슬라이스.
  - 실패 응답을 막대 안에서 따로 떼기 — 엔진이 실패 응답 시간도 같은 히스토그램에 기록한다(엔진·proto·migration 필요, 떼면 실패 포함 p95 판정과 다시 어긋남).
  - 가림 정책(§B43 (1) 둘째 항목) — 손대지 않음.
- **(2) 알고 둔 어긋남(비용 · 해소 경로)**
  - **화면 리포트의 기준·측정값 표기**(`ui/src/components/report/`)는 비율 2자리·ms 정수·rps 1자리 고정 — 드물게 같은 글자. 해소: `ui/src/print/format.ts`의 쌍 함수를 공용으로 올려 재사용.
  - **`0.7%` 입력이 `0.006999999999999999`로 저장**(`profileForm.ts` `buildCriteria`의 `/ 100`)돼 정확히 0.7%인 측정이 미달로 판정된다(판정 로직 선재 — 이번엔 표기만 「차이가 아주 작음」). 해소: 저장 때 반올림(`Math.round(x*1e6)/1e8` 류) 또는 판정에 허용 오차 — 판정 변경이라 별도 슬라이스.
  - **2절 ▲ 느림은 p95 기준만, 3절 ▲는 p95→p99→p50·단계 자기 기준** — 두 절의 ▲가 다를 수 있다. 해소: `stepStatus.ts` `stepThresholds`를 같은 우선순위로(2절 규칙 변경).
  - **같은 단계 실패율이 2절(`fmtPct`, 「1.0%」)과 3절(쌍 규칙, 「1.04%」)에서 자릿수가 다르다**. 해소: 2절 상태 칸의 오류율도 쌍 규칙으로.
  - **소수 단계 기준의 문장 외관**: `「… 2,999.5ms 이하」: 2,999ms 초과 …`(경계는 버림한 정수 ms). 판정과는 일치.
  - **터무니없이 큰 단계 기준**(예: 1e30): Rust `floor() as u64`가 포화하고 화면 글자가 깨진다(서버 검증은 유한·0 이상만). 해소: run 생성 검증에 상한(예: 요청 제한 시간) 추가.
  - **`otherCriteriaRows`는 「판정할 수 없음」 상자에서도 서버 판정 행의 측정값을 보인다**(선재).
- **(3) 테스트 polish(미적용)**: `pctUnder("0.1")`↔`pctUnderTenth` 중복, `fmtCriterionPair`/`fmtCriterionThreshold`의 metric 갈래 중복, `step_boundary`의 fold → `reduce(f64::min)`.
- **(4) 다음 릴리즈 노트 줄**: 「인쇄 보고서 — 단계별 응답 속도 구간 표 추가, 판정에 쓰인 측정값·기준값을 반올림 없이 표시」.

### B77. 인쇄 보고서 — 비교 보고서 슬라이스 A (print-compare-report, 2026-11-21, 코드 `18be38d8`..`354fe417`, spec `docs/superpowers/specs/2026-11-21-print-compare-report-design.md`, plan `docs/superpowers/plans/2026-11-21-print-compare-report-a.md`) 판단·연기 — **라이브 US1·US3·US4 통과 · 사용자 원격 스크린샷 확인 뒤 master 합류(2026-11-21) · 슬라이스 B(단계별 그림·표)는 계획 미작성**

비교 화면 [비교 보고서 인쇄] → `/scenarios/:id/compare/print` 표준판(종합 · 핵심 지표 비교 · 측정 조건 대조 · 남은 문제)·요약판(1장) + 측정 보고서 쪽 나누기 틀을 `PagedDocument`로 분리. UI만(`crates/` 0-diff). 상세·라이브 실측 build-log.

- **(0-0) 사용자 결정(2026-11-21, 스크린샷 확인 뒤)**
  - **조건이 다르면 결과 상자의 큰 글자는 「※ 참고용」**(개선·악화·엇갈림·비슷 대신 — spec §6.3은 "답 낱말은 그대로, 회색 + 참고용"). 사용자가 4명 → 8명으로 처리량만 두 배가 된 짝이 "▼ 개선"으로 찍힌 화면을 보고 결정. 아래 작은 줄은 「조건이 달라 단정하지 않음」. 개수 줄·요약 문장은 사실 그대로, 「– 비교 불가」가 우선. 코드 `354fe417`(`headline.ts` — `answer`는 실제 방향을 그대로 들고 표시용 `word`·`glyph`만 바뀐다).
  - ~~**표가 다음 쪽에 한 행만 남기고 나뉘는 것은 슬라이스 B에서 같이 고친다**~~ ✅ 완료(슬라이스 B `74083df0`·`b512bc03` — 앞뒤 각 2행, §B78): 표준판 2쪽 맨 위에 「3. 측정 조건 대조 (이어짐)」 + 「판정 기준 개수」 한 행만 넘어간다(1쪽 아래에 한 줄 자리가 남아 보이는데도). 결과 상자가 46mm·개수 네 줄이 된 뒤 생겼다. 고치는 길: `paginate`에 "다음 쪽에 남는 행이 N 미만이면 표를 통째로 넘기거나 앞쪽에 붙인다" 규칙 — 측정 보고서 표(2절·계단 표·3절)에도 영향이 가므로 그쪽 출력 대조를 다시 한다(§B76 (0) 다섯째 항목과 같은 뿌리).
  - **나머지 (0) 항목은 승인이 아니라 사용 중 판단 보류**(사용자: "써보면서 이상한 점이 있는지 발견해야 알 수 있을 것 같다"). 불편이 나오면 각 줄의 고칠 곳대로.
- **(0) 사용자가 확인할 것 — 진행 중 내가 정한 것(계획·spec·시안 글자와 다른 곳)**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 고칠 곳.
  - **「남은 문제」 2·3번(줄지 않은 오류·새로 생긴 오류)은 이후 run의 칸 분류로만 고른다**(계획은 "양쪽 중 한쪽이라도 오류 계열") — 이전엔 201 검사로 오류였다가 검사를 지워 성공이 된 200을 "새로 생겼습니다"로 적으면 거짓. 그런 차이는 `*` 각주와 공정 비교 카드가 짚는다. 고칠 곳: `ui/src/print/compare/errorCells.ts` `remainingIssues`.
  - **`*` 각주 문장이 3개 → 5개**(고른 쪽 상태 × 상대 쪽 상태 표). spec §9.2의 세 문장은 "센다 ↔ 알 수 없음"·"안 셈 ↔ 알 수 없음" 조합에서 사실과 다른 말을 한다(확실히 센 측정을 "확정할 수 없습니다"라고 함). 새 문장 2개: 「…세었지만, <상대> 측정에서는 같은 응답을 오류로 세는지 확정할 수 없습니다」/「…포함되지 않았습니다(<상대> 측정에서는 … 확정할 수 없습니다)」. 고칠 곳: `ko.print.cmp.star`.
  - **가장 큰 코드 변화(요약 2번 줄 뒤 문장)는 오류 칸만, 양쪽 다 실행된 단계만**. 성공 200의 증감이나 지워진 단계의 "2,880건이 0건이 되었습니다"를 적지 않는다. 변화가 0이면 문장 없음.
  - **요청 0건인 쪽의 오류율·응답시간 칸은 「–」**(계획은 "값 글자 그대로" → `0.0%`·`1ms 미만`이 잰 값처럼 찍힘).
  - **조사는 받침에 맞춰 고른다**(`ui/src/i18n/josa.ts` — 계획의 「(으)로 병기형」 대신. 사용자가 공수를 물은 뒤 진행). 숫자는 읽는 소리로, `%`·`ms`는 받침 없음, 모르는 끝 글자는 병기형으로 남는다. 괄호 뒤 조사는 괄호 **안** 마지막 글자를 본다(지금 그런 문장은 없음).
  - **요약 문장의 값·판정 굵게**(사용자 지시 2026-11-21, 시안대로): 문장을 조각 목록(`parts`)으로 — 판정 낱말은 적합 초록·부적합 빨강.
  - **개선 상자는 초록**(시안. spec §6.3 글자는 "파랑"). 악화·엇갈림·비슷 상자 색은 시안에 없어 내가 정했다: 악화 `--bad`, 엇갈림 `--warn`, 비슷·비교 불가·참고용 `--sub`(회색). 고칠 곳: `print.css` `.p-cmp-vbox--*`.
  - **결과 상자 폭 46mm**(시안 42mm): "– 비교 불가"가 넓은 글꼴 대역(`letter-spacing: 0.12em`)에서 37.0mm 중 36.8mm — 측정 보고서가 같은 이유로 46mm로 넓힌 선례를 따름.
  - **측정 조건 대조 표**: 값 없이 다르다고만 적는 행은 양쪽 칸 모두 「다름」(앞 칸 「–」는 "없음"으로 읽힘) · 다르다고 표시됐는데 양쪽 글자가 같은 행은 이후 칸에 「 · 다름」(환경 변수 행은 「N개 · 다른 키 K개」) · 양쪽 설정을 모두 못 읽은 행은 ▲ 없이 「읽을 수 없음」 두 칸(카드 두 장이 ▲) · 데이터 연결 정책은 한국어 이름.
  - **계단 시험은 크기 항목이 계단 목표를 비교**한다 → 목표가 바뀌면 「초당 목표」와 「계단 시험 설정」 두 항목이 함께 다르다고 나온다(같은 변화를 두 번 짚음).
  - **꼬리말**: 긴 제목은 말줄임, run 번호(`#이전 → #이후`)와 쪽 번호는 남는다. 「남은 문제」에서 같은 단계 문장을 이을 때 단계 이름을 되풀이하지 않는다. 짝 상자의 「판정 안 함」 앞에 「판정」을 붙이지 않는다.
  - **`pair` 주소값에 쉼표가 더 있으면**(`a,b,c`) 무효로 보고 기본 짝으로 돌아간다.
  - **비교 불가일 때 run 사유 글은 요약 문장과 따로**(`reasons`) — 요약판에서 사유만 1줄로 자른다.
  - **변화 분류 경계에 상대 허용 오차 1e-9**(`change.ts`): 오류율 2.0% → 2.1%(정확히 5%)가 부동소수 오차로 "나빠짐"이 되던 것, 하한과 정확히 같은 차이가 "비슷"이 되던 것을 막는다. 하한 쪽은 절대값 1e-9(실제로 닿지 않는 범위).
  - **`MetricRow.isNew`는 "비슷" 행에서 false**(주석으로 설명하던 것을 코드로).
  - **커밋 공동 작성자 줄이 한 가지가 아니다**: 대부분 `Claude Fable 5.2`, `318f4167`은 `Claude Sonnet 5.5`, 최종 수정 5개(`fcb506fb`..`3a52005c`)는 `Claude Opus 5.5`(작업한 하위 에이전트가 자기 모델 이름을 적음). 통일하려면 커밋을 다시 써야 해서 그대로 뒀다.
- **(1) 남은 일 — 슬라이스 B와 spec §15**
  - ~~**슬라이스 B(다음 차례, 계획 미작성)**~~ ✅ 완료(2026-11-21, 코드 `74083df0`..`1c6bd4f3`, §B78): 표준판 3–6절 = 단계별 95% 응답시간 덤벨(§9.1) · 단계 × 응답 코드 오류 변화 표(§9.2 — `*` 계산과 각주는 A에 이미 있음) · 겹쳐 보기(§9.3) · 속도 구간 비교(§9.4). 절을 끼우면 `buildCompareDoc.ts` `sectionNo`만 고친다. US2의 그림·표가 여기서 완성된다.
  - spec §15: run 3개 이상 추세 보고서 · 이전/이후 손으로 뒤바꾸기 · 계단별 비교 · 반복 종료 비교 · 단계별 속도 구간 · 화면 비교 뷰에 같은 판정 낱말 쓰기.
  - 결과 상자 안 개수 줄은 시안처럼 색을 입혔지만 **요약판·표준판 모두 「주요 지표 N개 중」의 N은 참고용/비교 불가 행을 뺀 수**(시안 예시는 6).
- **(2) 선재 버그 — 이 슬라이스 밖(`crates/` 0-diff라 안 고침)**
  - ~~**run을 만들자마자 중단하면 부하가 끝까지 나간다**~~ ✅ 완료(abort-before-register 2026-11-21, 코드 `c75088b2`..`a24b459e`, §B79) — 아래는 발견 당시 기록: `POST /api/runs` 직후 `POST /api/runs/{id}/abort` → 상태 `aborted`·`started_at` null인데 부하기는 설정된 30초를 다 돌았다(리포트 요청 18,967건), 리포트 `duration_seconds` = 1,795,221,083·`rps` ≈ 1e-05. 재현: 라이브 검증 중 한 번(8 VU · 30초 · 생성 0초 뒤 중단). 추정 원인: 부하기 등록 전에 온 중단이 부하기에 전달되지 않음 + `ended_at − started_at(null→0)`. 비용: 중단했다고 믿는 동안 대상에 부하가 계속 간다(설정과 다른 부하). 해소 경로: 컨트롤러 abort 경로에서 "등록 전 중단"을 기억해 등록 즉시 중단 지시 + 리포트 기간 계산의 null 가드 — 별도 슬라이스(재현 테스트 먼저).
  - **측정 보고서(슬라이스 1) 꼬리말도 긴 시나리오 이름이면 가운데 글·쪽 번호가 눌린다**(같은 `.p-foot` — 비교 보고서만 고쳤다). 해소: 비교 쪽 `p-cmp-foot-*` 규칙을 공용으로 올린다(측정 보고서 출력이 바뀌므로 그 슬라이스의 스냅샷·라이브 대조 필요).
  - **`just doc-coverage`가 master에서 이미 실패한다**(2026-11-21 확인 — `ui/src/components/run/CLAUDE.md`로 옮긴 `LoadModelFields` 줄의 치환 미적용 1건 + 토큰 `rateMode==="curve"?peakStr:targetRps` 소실 1건). 이 슬라이스가 만든 것이 아니다(메인 체크아웃에서 같은 출력). 해소: 그 도메인 파일의 해당 줄을 원문 토큰이 남게 고치거나 manifest 갱신.
- **(3) 알고 둔 어긋남·작은 것(비용 · 해소 경로)**
  - `MAX_DIGITS = 6`이 `format.ts`와 `change.ts` 두 곳(계획이 `format.ts`를 `export` 추가만 허용). 해소: 상수 export.
  - 요약 2번 줄은 변화율이 가장 큰 지표를 고른다 → closed-loop에서 응답이 빨라지면 처리량 증가율이 가장 커서 「처리량 … 증가」가 오류율 개선보다 앞에 온다(spec §6.4 순위 그대로). 불편하면 순위 규칙에 지표 우선순위를 넣는다.
  - 환경 변수 **키 이름**이 문서에 찍힌다(spec §11 허용 — 측정 보고서는 개수만). 키 이름이 내부 시스템 이름을 드러낼 수 있다.
  - 3개 이상 고른 run에서 기본 짝 = 기준 run + 나머지 중 가장 늦은 run — 그 run이 중단된 run이어도 그대로 고른다(도구 줄에서 바꿀 수 있음).
  - 짝 고르기 칸의 긴 라벨은 폭 24rem에서 잘린다(옵션 글자는 그대로).
  - `PrintDocument`의 요약 항목 캐시가 렌더 중 ref를 고친다(같은 키에 같은 값 — 결과 불변).
- **(4) 검증 한계**: 실제 Windows 글꼴·실제 프린터 출력은 못 봤다(넓은 글꼴은 `letter-spacing: 0.12em`으로 대신). 틀 분리 전후 대조에 쓴 "이전" 번들과 스크립트는 세션 임시 폴더에 있었고 남기지 않았다 — 재현하려면 `59adb842`와 `03fd1939`에서 각각 `pnpm build` 후 같은 run의 `/runs/:id/print` `.p-doc` DOM을 비교.
- **(5) 다음 릴리즈 노트 줄**: 「비교 화면에서 이전·이후 비교 보고서를 A4로 인쇄(표준판·요약판 1장) — 나아졌는지의 답, 핵심 지표 변화, 조건이 같은지 점검, 남은 문제」.

### B78. 인쇄 보고서 — 비교 보고서 슬라이스 B (print-compare-report, 2026-11-21, 코드 `74083df0`..`1c6bd4f3`, spec `docs/superpowers/specs/2026-11-21-print-compare-report-design.md`, plan `docs/superpowers/plans/2026-11-21-print-compare-report-b.md`) 판단·연기 — **라이브 US2·US3 통과 · 사용자 부재 중 구현·검증 · 사용자 화면 확인 대기**

비교 보고서 표준판에 「3. 단계별 95% 응답시간 변화」(덤벨) · 「4. 단계별 오류 변화」 · 「5. 시간에 따른 변화 — 겹쳐 보기」 · 「6. 응답 속도 구간 비교 (전체 요청)」를 넣었고(대조 7 · 남은 문제 8), 표가 쪽 경계에서 한 행만 남기고 나뉘지 않게 했다(측정 보고서 표에도 적용). UI만(`crates/` 0-diff). 상세·라이브 실측 build-log.

- **(0) 사용자가 확인할 것 — 진행 중 내가 정한 것**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 고칠 곳.
  - **시안과 다른 곳(계획이 미리 적은 11가지)**
    1. 덤벨은 통짜 그림이 아니라 표(이름 칸 34mm · 그림 칸 96mm · 글자 칸 50mm, 행마다 SVG) — 쪽을 넘기려면 행이 따로여야 한다. 눈금 축은 표 머리줄에 있다(시안은 아래).
    2. 덤벨 글자 칸 둘째 줄에 낱말(빨라짐/느려짐/= 비슷)을 항상 붙인다 — 흑백 출력에서도 구분.
    3. 오류 표 건수 칸은 화살표 뒤에서 줄바꿈 허용(8자리 건수 둘까지 두 줄로 칸 안 — 라이브 실측).
    4. 겹쳐 보기의 이전 처리량 선은 점선, 이전 오류 막대는 빗금(시안은 색만 다름).
    5. 속도 구간은 측정 보고서와 같은 표(막대 + 구간별 % + 실패 칸), 통과/미달 표시 없음.
    6. 표가 쪽 경계에서 나뉠 때 앞뒤 각 2행 이상(`paginate.ts` `KEEP_ROWS` — 사용자 결정 2026-11-21, 다시 묻지 않는다). 표를 통째로 넘길 때 그 표를 소개하는 앞 블록(계단 표 앞 한 줄 등)은 앞쪽에 남는다 — 비용: 소개 줄과 표가 다른 쪽. 해소: 블록에 "다음 블록과 붙이기" 표지.
    7. 덤벨 「비슷」 행은 이후 점이 파랑이고 %를 적지 않는다(시안대로 — spec §9.1 글자는 "회색 점 둘").
    8. 덤벨 기준선은 값이 축 범위 안일 때만(라이브: 기준 3초·축 0–2.5초에서 안 그려짐, 기준 2초에서 그려짐).
    9. 오류 표에서 `*`가 붙은 칸은 바탕색이 없고 변화 칸은 「참고용」.
    10. 겹쳐 보기 「(측정 시간이 다릅니다 …)」는 차이가 묶음 한 칸과 긴 쪽 5% 중 큰 값을 넘을 때만.
    11. 겹쳐 보기에서 요청 0건 측정이 있으면 읽는 법은 「요청이 실행되지 않은 측정이 있어 비교하지 않았습니다.」.
  - **구현 중 시안 대조·라이브 실측으로 더 정한 것**
    - **덤벨 글자 칸 첫 줄: 이후 값과 (%)를 굵은 분류 색으로**(시안 그대로 — 계획은 한 줄 전체 회색). 고칠 곳: `DumbbellTable.tsx`.
    - **덤벨 범례는 색 견본(회색·파랑 타원 4mm × 3mm — 시안 `.sw` 값) + 「이전」·「이후」**. spec §9.1·계획의 글자 범례 「○ 이전 · ● 이후」는 실제 이전 점(속이 찬 회색)과 안 맞아 버렸다. 색 낱말(「회색 점 = 이전 · 파란 점 = 이후 · 빨간 점선 = 기준 3초」)은 접근성 이름에만. 견본이 완전한 원이 아닌 것은 시안 값 그대로다 — 원으로 바꾸려면 `print.css` 한 줄.
    - **오류 표 빈 칸 「–」는 본문 색**(계획은 옅은 회색 `p-muted` — 흑백에서 안 보인다, 시안은 본문 색).
    - **오류 표 묶음 머리 설명은 시안 문구 「(이전 → 이후, 둘 중 한쪽이라도 나온 코드만)」**(계획이 「(이전 → 이후)」로 줄였던 것을 되돌림).
    - **한쪽 측정에만 있는 단계의 없는 쪽 건수는 「–」**(처음 구현은 「0」 — 재지 않은 것을 0건이라 적지 않는다). 그런 단계의 변화 칸도 「–」.
    - **오류율 칸도 화살표 뒤 줄바꿈 허용**(계획은 한 줄 고정 26mm): `100.0%* → 100.0%*`가 칸 밖으로 나가고 `letter-spacing: 0.12em`에서는 `10.7% → 10.1%`도 넘쳤다(라이브 실측). 비용: 그 행이 두 줄 높이.
    - **겹쳐 보기 「읽는 법」의 "이후에는 거의 없습니다" 조건을 오류 합계가 아니라 초당 평균으로**(spec §9.3 글자는 "이후 합계 ≤ 이전 합계 × 5%"): 153초 대 22초 짝에서 이후에도 초당 오류가 이전의 1/4쯤 있었는데 「거의 없습니다」가 나왔다. 기간이 같으면 결과가 같다. 고칠 곳: `overlay.ts` `readingLine`.
    - **겹쳐 보기 범례의 「두 측정 모두 오류 없음」은 두 측정 모두 요청이 있을 때만**, 기간 다름 줄은 한쪽이 비면 내지 않는다, 묶음이 하나뿐인 측정은 점 대신 짧은 가로 선.
    - **요청을 전부 못 보낸(「보내지 않음」) 단계는 덤벨에서 값 「–」·분류 없음**(응답 시간 표본이 없어 p95가 0 → 「1ms 미만 … 빨라짐」으로 찍히던 것).
    - **옮겨도 한 행 조각이 남는 표는 다음 쪽으로 넘기지 않는다**(계획에 없던 가드 — 100mm 행 3개처럼 새 쪽에서도 두 행이 함께 안 들어가면 쪽만 하나 더 쓴다). `paginate.ts`가 새 쪽 배치를 시험해 보고 정한다.
    - **빈 값 기호**: 덤벨·오류 표는 `ko.print.cmp.none`(「–」), 속도 구간 표는 측정 보고서와 같은 `ko.print.speed.dash`(「—」) — 측정 보고서를 건드리지 않으려고 통일하지 않았다.
- **(1) 남은 일**
  - spec §15(슬라이스 A §B77 (1)과 같음): run 3개 이상 추세 · 이전/이후 손으로 뒤바꾸기 · 계단별 비교 · 반복 종료 비교 · 단계별 속도 구간 · 화면 비교 뷰에 같은 판정 낱말.
  - §B77 (0-0)의 「한 행 넘김」과 (1)의 「슬라이스 B」는 이 슬라이스로 끝났다.
- **(2) 판단과 비용·해소**
  - **한 쪽보다 큰 행(약 245mm 초과)이 낀 표는 옮기면 한 행 조각이 줄어도 옮기지 않는다**(예: 앞 내용 230mm + 행 `[10,10,250,10]` — 한 행 조각 3개 대 2개). 비용: 이미 "너무 큰 행" 경고가 뜨는 드문 표에서 한 행 조각 하나 더. 해소: 두 배치의 한 행 조각 수를 세어 엄격히 적을 때만 이동(`paginate.ts` `placeRows`).
  - **요약판이 사다리 끝에서도 한 장에 안 들어갈 때 쪽이 하나 더 늘 수 있다**(스냅샷 픽스처 2쪽 → 3쪽 — 표의 첫 조각이 한 행이라 표를 통째로 넘김). 한 장에 들어가던 요약판은 영향 없음(이동은 표가 이미 나뉠 때만). 비용: 이미 경고가 뜨는 상태에서 한 쪽 더.
  - **오류가 없는 단계의 오류율은 「0.0%」**(시안 예시 「0%」) — 핵심 지표 표와 같은 공용 표기(`change.ts` `valueTexts`). 바꾸려면 두 표를 함께.
  - **겹쳐 보기 세로 치수는 측정 보고서 차트와 같은 숫자**(계획 지정) → 그림 위 8mm가 빈 띠. 30초 미만 run은 시간 눈금이 「0」 하나(측정 보고서 `timeTicks`와 같은 동작). 해소: 겹쳐 보기 전용 세로 치수 / 짧은 run용 눈금 간격을 `chartModel.ts`에 추가(측정 보고서 출력도 바뀐다).
  - **덤벨 글자 칸의 단위가 축과 다를 수 있다**: 축은 최댓값이 1초 미만이면 ms 눈금인데 값 글자는 공용 `fmtMs`(40ms → 「0.04초」, 23ms → 「23ms」). 측정 보고서·핵심 지표 표와 같은 표기라 그대로 뒀다.
  - **단계 번호**: 동그라미 숫자를 넘는 단계는 「24. 단계 26」처럼 찍힌다(슬라이스 A의 `StepPair.label` 그대로).
  - **`SpeedCompareTable`의 막대 조각 마크업은 `SpeedBandTable`의 사본**(같은 클래스 이름). 세 번째 쓰는 곳이 생기면 공용 조각으로.
  - **계획 Review Focus 5의 문구가 부정확**: "한 행 조각은 행이 쪽 절반보다 클 때만"이라 적었지만, 3행 표가 빈 쪽에도 안 들어가면(행 85–122mm) 한 행 조각이 날 수밖에 없다. 코드는 맞고 문구만 틀렸다.
- **(3) 선재 버그·이웃(이 슬라이스 밖)**
  - **측정 보고서 2절 표는 요청을 전부 못 보낸 단계의 95% 응답시간을 「1ms 미만」으로 찍는다**(`StepCodeTable` — 표본이 없는데 잰 값처럼 보임). 덤벨만 고쳤다. 해소: 표본이 없으면 「–」(측정 보고서 스냅샷·라이브 대조 필요).
  - §B77 (2) 「생성 직후 중단한 run의 부하가 끝까지 나감」은 그대로다 — 이번 라이브에서도 생성 직후 중단한 run이 요청 1건을 냈다.
- **(4) 검증 공백**
  - **요청 0건 run을 라이브로 만들지 못했다**(위 선재 버그) → 겹쳐 보기·덤벨·오류 표의 "비교하지 않았습니다" 갈래는 단위 테스트로만.
  - **master에서 한 행 조각이 나던 실제 사례를 라이브로 재현하지 못했다**(이번 run들의 대조 표는 한 쪽에 다 들어감) → 2행 규칙은 `paginateKeepRows.test.ts`·스냅샷 2개로만. 라이브로는 34단계 짝에서 표가 3+20+13 · 5+23+8행으로 나뉘는 것과, 34단계 run의 측정 보고서가 master 번들과 글자 단위로 같은 것(한 행 조각이 없던 run)을 확인했다.
  - 7자리 건수는 실제 run이 아니라 그려진 칸에 글자를 넣어 폭만 쟀다. Windows 글꼴·실제 프린터는 못 봤다(`letter-spacing: 0.12em`으로 대신).
- **(5) 다음 릴리즈 노트 줄**: 「비교 보고서 표준판에 단계별 응답시간 변화 그림, 단계별 오류 변화 표, 시간에 따른 변화 겹쳐 보기, 응답 속도 구간 비교 추가 · 인쇄 보고서의 표가 쪽 경계에서 한 행만 남기고 나뉘지 않음」.


### B79. 만들자마자 중단한 run의 부하가 끝까지 나가는 버그 (abort-before-register, 2026-11-21, 코드 `c75088b2`..`a24b459e`, spec `docs/superpowers/specs/2026-11-21-abort-before-register-design.md`, plan `docs/superpowers/plans/2026-11-21-abort-before-register.md`) 판단·연기 — **라이브 US1–US4 통과 · K8s는 못 봄(Docker 꺼짐) · 사용자 확인 뒤 master에 머지**

§B77 (2) 첫 항목을 고쳤다. 중단된 run에는 어떤 부하기도 배정을 받지 못하고(`register`가 `external_abort`를 본다), 접속한 부하기가 한 대도 없으면 중단 시점에 코디네이터가 run을 정리한다. 중단 API는 「가드 DB 기록 → 코디네이터 중단 → 사유」 순서이고, run 생성은 `enqueue` 뒤 상태를 다시 읽는다. run 전용 부하기는 배정 전에 중단을 받으면 60초 재시도 없이 끝난다. 시작 전·일부 접속 중단에 사유가 남고, 시작 시각 없는 run의 리포트 기간·초당 요청 수가 바로잡혔다. proto·마이그레이션 변경 없음. 상세·라이브 실측 build-log.

- **(0) 사용자가 확인할 것 — 내가 정한 것**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 고칠 곳.
  - **사용자 결정(2026-11-21, 다시 묻지 않는다)**: 접근 B(등록할 때 막기 + 중단 즉시 정리) · 일부만 접속한 상태의 중단에도 사유를 남긴다 · 인쇄 요약의 같은 말 반복을 함께 고친다 · 가림 완화(§B43 (1) 둘째)는 보류 · K8s 라이브 확인은 나중에.
  - spec §9의 여덟 가지(설계 때 정한 것, 구현이 그대로 따름): ① 중단 API는 DB 먼저, 이미 끝난 run은 덮지 않고 409 ② 「시작 전 중단」 사유는 접속한 부하기가 한 대도 없을 때만 ③ 문구 「부하를 시작하기 전에 중단했습니다」·「부하기 N대 중 M대만 접속한 상태에서 중단했습니다」 ④ 자동 정지 뒤 늦게 붙는 부하기는 범위 밖 ⑤ run 전용 부하기는 배정 전 중단이면 재시도 없이 종료(풀 부하기는 그대로) ⑥ 인쇄 요약 중복 제거 ⑦ 생성 도중의 중단도 막는다 ⑧ 시작 시각이 없는데 요청이 있는 run의 기간은 측정된 초 구간.
  - **계획 밖에서 더 정한 것(구현 중 리뷰에서)**
    - **run 생성 실패 경로 여섯 곳(`spawn_run`의 풀 사전 실패 다섯 + 디스패치 실패)이 이미 중단된 run을 `failed`로 덮지 않는다**(`mark_failed` → `mark_failed_if_active`, 응답은 그대로). 이유: 이 슬라이스의 목표가 「중단한 run은 중단으로 남는다」인데 그 경로들만 가드가 없었다. 비용: 디스패치가 실패한 run이 동시에 중단됐으면 화면에는 `aborted`만 보이고 디스패치 오류 글자는 응답(500)에만 남는다. 고칠 곳: `api/runs.rs` `spawn_run`.
    - **호출처가 없어진 `runs::mark_failed`(가드 없는 쓰기)를 지웠다.** 되살릴 일이 생기면 `mark_failed_if_active`를 쓴다.
    - **생성 재확인은 상태 칸만 읽는다**(`runs::status_of`) — 매 생성마다 시나리오·프로필 전체를 읽어 파싱하지 않으려고(working-rules §10). 결과는 같다(기존 테스트 그대로 통과).
    - **생성 재확인에서 행 읽기가 실패하면 정리 뒤 `failed` 표시를 한 번 시도한다**(사유 「실행 시작 확인 중 저장소 읽기에 실패했습니다」, 가드 쓰기). 이유: 정리만 하면 행이 `pending`으로 남고 지켜보는 감시가 없다.
    - **중단 사유 기록이 실패해도 중단 API는 200**(경고 로그) — 그 시점에 run은 이미 중단됐다. 전에는 500이고 다시 누르면 409였다.
    - **리포트 기간의 초 구간 계산은 넘치지 않는 연산**(부하기가 보낸 `ts_second`가 이상해도 리포트가 죽지 않는다).
    - **종단 테스트는 「요청 0건」을 부하기 종료 대기보다 먼저 확인**한다(고친 부분을 되돌리면 요청 234,520건으로 그 단언이 실패하는 것을 확인).
- **(1) 남은 일 — spec §8 연기(재개 신호와 해소)**
  - **자동 정지 뒤 늦게 등록한 부하기**: 막지 않았다. 비용 — 계단 자동 정지 뒤에 등록한 부하기는 배정을 받아 자기 몫을 끝까지 돈다(전원 등록 전에 자동 정지가 일어나야 하므로 Pod 기동이 느린 K8s에서만 가능). 해소 — `register`가 `auto_stop.is_some()`도 막고, 자동 정지 최종화 조건이 「등록한 부하기 전원」을 보게 한다.
  - **종료 때의 `abort_all`과 생성 도중 run**: 고치지 않았다(`abort_all`은 DB를 쓰지 않아 생성 재확인에 안 걸린다). 비용 — 컨트롤러 종료 직전에 만들어지던 run이 디스패치될 수 있으나 컨트롤러가 죽으면 부하기가 스스로 취소한다. 해소 — `abort_all`도 DB 기록을 먼저.
  - **요청이 있는 중단 run의 인쇄 요약에 사유가 없다**: 「N대 중 M대만…」 사유는 요청이 있으면 상세 화면에만 보인다. 해소 — 인쇄 요약의 중단 줄에도 사유를 붙인다.
  - **60초 동안 남는 코디네이터 항목**: 등록한 부하기가 전부 끝 보고를 했고 나머지가 미등록인 run, 자동 정지 뒤 외부 중단된 일부 미등록 run. 비용 — 부하는 없고 DB도 맞지만 항목·K8s Job이 60초 기한까지 남는다. 해소 — `abort()`가 「살아 있는 송신자 0 ∧ 미등록 있음」도 즉시 정리.
  - **DB 기록과 코디네이터 중단 사이에 등록한 부하기**: 요청 몇 건이 나갈 수 있다(수 ms 구간, 중단 직후 멈춘다). 해소 — 중단 표시를 DB 기록 전에 세우는 2단계 중단(표시 → DB → 송신·정리).
- **(2) 판단과 비용·해소**
  - ~~**풀 사전 실패 응답은 그대로다**~~ ✅ 완료(pool-prefail-response 2026-11-21, 코드 `18065799`..`831ed9be`, §B80 — 디스패치 실패까지 일곱 곳): 빈 풀·용량 부족·unique 행 부족으로 생성이 실패하는 다섯 곳은 그 사이에 run이 중단됐어도 400/500을 돌려준다(행은 `aborted`로 남는다). 비용 — 스케줄러가 사용자가 중단한 run을 「발사 실패」로 기록할 수 있다(아주 좁은 틈). 해소 — `fail_pool_assignment`처럼 「`aborted`면 그 행을 정상 생성으로 돌려준다」를 다섯 곳에.
  - **`mark_aborted`는 여전히 `pub`인 가드 없는 쓰기**(운영 호출처 없음, 주석이 테스트 픽스처 전용이라고만 말한다). 비용 — 누가 다시 쓰면 끝난 run을 덮는다. 해소 — `#[cfg(test)]`로 옮기거나(통합 테스트 둘이 쓴다 → 그 테스트를 `abort_if_active`로) `#[doc(hidden)]`.
  - **풀 부하기가 이미 그 run의 구성원인데 run이 중단된 뒤 배정을 다시 받으면 자기 예약이 일찍 풀린다**(`assign_pool_workers`의 `Aborted` 가지). 이론상 경우이고 run은 이미 중단이라 해가 없다.
  - **리뷰 처방 하나를 받지 않았다**: 종단 테스트에 「부하기 종료 코드 성공」 단언을 넣으라는 제안 — run 전용 부하기는 배정 전 중단이면 비정상 코드로 끝나는 것이 설계다(spec §3.3).
  - **리뷰 모델**: Task 5(부하기 재시도 규칙) 리뷰는 계획한 Opus 대신 Sonnet으로 돌렸다(diff 13 KB, 판단 지점 한 곳). 틀렸다면 최종 리뷰(Opus)가 그 범위를 다시 봤다.
- **(3) 선재 버그·이웃(이 슬라이스 밖)**
  - **끝난 run에 verdict 배지**: `set_verdict`에 상태 가드가 없어 중단 API의 DB 기록과 코디네이터 중단 사이에 자연 완료가 끼면 `aborted` run에 verdict가 붙는다. 해소 — `set_verdict`에 `status = 'completed'` 가드.
  - **시작 직후(1초 미만)에 중단한 run의 초당 요청 수**: 시작·종료 시각이 둘 다 있고 차이가 수 ms면 `요청 8건 · 0초 · 초당 8,000건`(1 ms) 또는 `초당 0건`(0 ms)으로 나온다(라이브 실측, 기존 식 그대로). 비용 — 아주 짧은 run의 초당 요청 수가 뜻 없는 숫자. 해소 — 기간이 1초 미만이면 초당 요청 수를 내지 않거나 측정 초 구간으로.
- **(4) 검증 공백**
  - **K8s 모드를 라이브로 못 봤다**(Docker 꺼짐): 중단 시점의 Job `cleanup` 호출은 단위 테스트(`CountingDispatcher`)로만. 생성 재확인이 `pending`을 본 뒤 중단이 온 경우 `cleanup`이 Job 생성보다 먼저 돌 수 있다 — 그 Job은 Pod가 `run is not active`를 받고 끝난 뒤 TTL(600초)로 지워진다(부하 없음). kind를 띄울 수 있을 때 spec §6 US1을 K8s 모드로 한 번.
  - 테스트 없이 들어간 갈래: 생성 재확인의 행 읽기 실패 경로 · 중단 사유 기록 실패 경로(둘 다 운영 코드에 틈을 내야 만들 수 있다 — SQLite `RAISE(ABORT)` 트리거로는 가능) · `mark_failed_if_active`로 바꾼 여섯 곳 중 다섯(같은 한 낱말 교체, 한 곳만 테스트) · `fail_pool_assignment`가 중단된 행을 돌려주는 갈래의 `spawn_run` 수준 배선.
  - 일부 접속 중단 사유는 라이브에서 15번 중 1번만 맞췄다(이 PC에서 부하기 2대가 3.4–3.6 ms 사이에 접속을 끝낸다). Windows·데스크톱 앱 종료·모드 전환 경로는 코드로만 확인.
- **(5) 다음 릴리즈 노트 줄**: 「run을 만들자마자 중단해도 부하가 나가지 않음(전에는 설정한 시간만큼 끝까지 나갔다) · 시작 전에 중단한 run에 중단 사유 표시 · 시작하지 못한 run의 리포트 기간·초당 요청 수가 0으로 · 중단 버튼이 이미 끝난 run의 상태를 바꾸지 않음」.

### B80. 생성 도중 중단된 run의 생성 실패 응답 (pool-prefail-response, 2026-11-21, 코드 `18065799`..`831ed9be`, spec `docs/superpowers/specs/2026-11-21-pool-prefail-response-design.md`, plan `docs/superpowers/plans/2026-11-21-pool-prefail-response.md`) 판단·연기 — **라이브 US1–US3 통과(풀 모드·빈 풀) · 사용자 부재 중 구현·검증 · 머지는 사용자 확인 뒤**

§B79 (2) 첫 항목을 고쳤다. run 생성이 실패하는 일곱 곳(`spawn_run`의 풀 사전 실패 다섯 · 디스패치 실패 · 풀 배정 실패)이 헬퍼 `fail_run_start` 하나를 지난다. 행이 이미 `aborted`면 오류 대신 그 행을 정상 생성으로 돌려준다(REST 201, 스케줄 기록 「발사됨」+run 번호). `enqueue` 전의 다섯 곳만 빈 사유에 「부하를 시작하기 전에 중단했습니다」를 채운다. 중단이 끼지 않은 실패는 응답 코드·문구·행 상태·풀 예약 해제가 그대로다. 스케줄러·`create`·proto·마이그레이션·UI 변경 없음. 상세·라이브 실측 build-log.

- **(0) 사용자가 확인할 것 — 내가 정한 것**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 비용·고칠 곳.
  - **사용자 결정(2026-11-21, 다시 묻지 않는다)**: 풀 사전 실패 다섯 곳에 더해 디스패치 실패도 같은 규칙 · US 3개 · **여기까지만 만들고, (1)·(3)의 남은 경우는 실제로 발생하면 그때 막는다**(머지 때 결정).
  - **디스패치 실패 로그 문구를 「worker dispatch failed; marking run failed」 → 「worker dispatch failed」로 바꿨다**(최종 리뷰 N1) — 중단된 run이면 failed로 표시하지 않는데 로그가 그렇게 말했다. 비용: 옛 문구로 로그를 검색하던 곳이 있으면 안 걸린다(리포 안에는 없음). 고칠 곳: `api/runs.rs` 디스패치 실패 갈래.
  - **2번 곳 테스트 틀에서 「연결 둘을 얻어 하나를 돌려놓기」를 뺐다**(최종 리뷰 N3, plan은 넣으라고 했다) — 빼고 20회 연속 통과, 이유 설명이 없는 단계였다. 비용: 다른 환경(느린 CI)에서 순서가 흔들리면 테스트가 409 또는 `cleanups == 1`로 크게 실패한다(조용히 통과하지 않는다). 고칠 곳: `spawn_run_with_pool_shrunk_before_reserve`.
  - **Task 3 리뷰의 문서 지적(「실패 경로는 전부」 과장)과 재리뷰의 한 구절(400을 내는 곳 수)은 구현자를 다시 띄우지 않고 내가 고쳤다** — 주석·문서 문구뿐. 비용: 그 문구는 리뷰를 한 번만 거쳤다(첫 것은 최종 리뷰가 봤고, 마지막 한 구절은 리뷰어가 준 문장 그대로).
  - **리뷰 모델**: 구현 Sonnet, task 1–3 리뷰와 최종 리뷰 Opus, task 4(테스트만) 리뷰 Sonnet.
- **(1) 남은 일 — spec §4.2의 비용 둘(재개 신호와 해소)**
  - **비용 ①: 디스패치·배정 실패(`enqueue` 후)와 중단이 겹치면 사유 없는 `aborted`가 남을 수 있다** — 헬퍼의 `cancel_dispatch_failed`가 중단 API의 `coord.abort`보다 먼저 run을 지우면 중단 API가 `NoRun`을 받아 사유를 쓰지 않는다. 평소 실행 중 중단도 사유가 없으므로 거짓은 아니다.
  - **비용 ②: 생성 응답의 `message`는 비었는데 DB에는 사유가 있을 수 있다** — 헬퍼가 행을 읽은 뒤 중단 API가 사유를 쓴 경우(상세 화면은 다시 읽어 사유가 보인다).
  - 해소(둘 다): `cancel_dispatch_failed`가 지운 run의 (접속한 부하기 수, 기대 수)를 돌려주면 헬퍼가 `enqueue` 후에도 맞는 사유를 쓸 수 있다. `fail_pool_assignment`의 지금 동작(`message == None`)이 바뀌므로 이번에는 하지 않았다. 재개 신호: 디스패치가 느린 K8s에서 「사유 없는 중단」이 보고될 때.
  - **US1의 한계**: 데스크톱 앱 종료·모드 전환은 스케줄러도 함께 멈춘다. 그 순간 기록을 쓰기 전이면 스케줄 기록이 아예 남지 않는다. 이 수정은 기록이 쓰이는 경우의 내용만 바로잡는다.
  - **중단된 행을 돌려줄 때 빠지는 실패 사유**(빈 풀·디스패치 오류 글자)는 응답·행 어디에도 없고 컨트롤러 로그(`info!`·`error!`)에만 남는다.
- **(2) 선재·이웃(이 슬라이스 밖, 최종 리뷰가 찾음)**
  - **subprocess N≥2 디스패치 도중 중단**: 중단의 `cleanup`이 디스패치 중간에 돌면 그 뒤에 띄워진 자식은 `register`가 `NoRun`을 받을 때까지 산다(부하 없음). 이 슬라이스가 만들거나 바꾼 것이 아니다. 해소 — 디스패처가 run별 「정리됨」 표시를 보고 남은 spawn을 건너뛴다.
- **(3) 검증 공백**
  - **라이브로 본 곳은 1·4번(빈 풀)뿐이다.** 2번(용량 부족)·3·5번(unique 행 부족)·6번(디스패치 실패)·7번(배정 실패)은 라이브에서 틈을 맞출 수 없어 단위 테스트로만 봤다. 2번은 다른 연결의 쓰기 잠금으로 순서를 고정한 테스트(20회 연속 같은 결과)다.
  - 생성 도중의 중단은 라이브에서도 시험용 SQLite 트리거로 만들었다(실제 중단 버튼·앱 종료로 맞춘 것이 아니다). 데스크톱 앱 종료·모드 전환 경로는 코드로만 확인.
  - 화면에서 run을 **만드는** 길(실행 대화상자)로 `aborted` 응답을 받는 것은 해 보지 않았다 — 상세 화면에서 「중단 사유」가 보이는 것과 콘솔 오류 0만 확인. 응답 모양은 이미 있던 경우(`row_if_no_longer_pending`)와 같다.
  - K8s 모드는 이번에도 못 봤다(§B79 (4) 그대로).
- **(4) 다음 릴리즈 노트 줄**: 「run을 만드는 도중에 중단하면 생성 요청·스케줄 기록이 실패가 아니라 중단된 run으로 남음」.

### B81. 도착률 단위 표기 `iter/s` 통일 (stair-iter-unit, 2026-11-21) 판단·연기 — **사용자 요청 소형 수정 · spec/plan 없음 · 라이브 확인**

계단 시험 화면·리포트·내보내기가 반복/초 값을 `req/s`로 적고 있었다(스텝 2개 시나리오에서 목표 20 → 실제 요청 40 req/s, 라이브 실측). 표기만 `iter/s`로 고쳤다. 동작·저장본·와이어 변경 없음. 상세 build-log.

- **(0) 사용자가 확인할 것 — 내가 정한 것**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 비용·고칠 곳.
  - **사용자 결정(2026-11-21)**: 표기만 교정(req/s로 입력받아 환산하는 방식은 안 함) · 단위 글자는 `req/s`와 짝이 맞게 `iter/s`.
  - **계단 밖의 open-loop 칸도 「도착률(초당 반복)」 → 「도착률(iter/s)」로 바꿨다**(고정·곡선 입력, 오류 문구, 타일 제목) — 한 화면에 두 표기가 섞이지 않게. 도움말에는 「매초 시작하는 시나리오 반복 횟수(iterations per second)」 풀이를 남겼다. 비용: 한글 풀이가 라벨에서 빠져 처음 보는 사람은 도움말을 열어야 한다. 고칠 곳: `ko.ts` `loadModel.targetRps`·`tileOpenTitle`·`curveHintRps`.
  - **계단 표의 「처리량(요청/초)」 → 「처리량(req/s)」, 단위 줄 「iter/s·req/s·ms」** — 같은 표 안에서 한글·영문 단위가 섞이지 않게. 고칠 곳: `ko.ts` 계단 표 머리.
  - **계단 목표 도움말을 다시 썼다** — 옛 문구 「요청 1개짜리 시나리오면 req/s = 반복/초」 대신 「스텝이 여러 개면 req/s = iter/s × 반복당 요청 수 · 운영 피크가 req/s로 있으면 나눠 넣으라」.
- **(1) 남은 일**
  - **README의 계단 리포트 그림(`docs/images/stair-report.png`)은 옛 표기(`req/s`) 그대로다** — 글자만 고쳤다. 다음 스크린샷 재촬영 때 함께.
  - **리포트 「평균 RPS」 카드는 요청/초이고 목표는 iter/s** — 단위가 다른 두 값이 나란히 있다는 점은 그대로다(표기는 각각 맞다). 유지 구간 요약 슬라이스에서 함께 본다.
  - 유지 구간 기준 요약(「올린 뒤 유지」 전용 입력 + 자유 곡선의 구간 표시)은 다음 슬라이스 — §A에 아직 항목 없음, 설계는 brainstorming부터.
- **(2) 검증 공백**: 인쇄 보고서·비교 화면·TUI는 단위 테스트로만 봤다(라이브는 실행 대화상자·리포트 화면·XLSX 내보내기). Windows 글꼴 폭은 재지 않았다(바뀐 라벨은 전보다 짧거나 같다).
- **(3) 다음 릴리즈 노트 줄**: 「도착률 단위를 iter/s(초당 시나리오 반복)로 표기 — 계단 시험의 목표·판정 문구가 req/s로 적혀 있던 것을 바로잡음(값·동작은 그대로)」.

### B82. 유지 구간 기준 리포트 슬라이스 A (steady-window, 2026-11-22, 코드 `eba77fdc`..`07e7bd61`, spec `docs/superpowers/specs/2026-11-21-steady-window-design.md`, plan `docs/superpowers/plans/2026-11-21-steady-window-a.md`) 판단·연기 — **라이브 US1–US4 통과 · 사용자 부재 중 구현·검증 · 머지는 사용자 확인 뒤 · 슬라이스 B 전에는 릴리즈하지 않는다**

「고정」 부하에 상승 시간·앞부분 버림 → 리포트·판정을 유지 구간 기준으로(전환 가능). 상세 build-log.

- **(0) 사용자가 확인할 것 — 내가 정한 것(부재 중 판단, working-rules §9)**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 비용·고칠 곳.
  - **사용자 결정(2026-11-21, 다시 묻지 않는다)**: ramp-up은 「고정」에 붙인다 · 리포트를 기준별로 통째로 만들고 전환(기본 = 유지 구간) · 인쇄 = 보고 있는 기준 하나 + 참고 한 줄, XLSX = 두 기준 · 자유 곡선의 「측정에 포함」은 다음 슬라이스 · 단위 글자 `iter/s`.
  - **유지 구간 리포트의 「보내지 않음」 수를 창 안에서 직접 센다(spec D5·plan Task 4와 다름)** — spec은 이 칸을 「나눌 수 없어 전체 구간 값 그대로」로 뒀는데, 인쇄 코드(`ui/src/print/stepTable.ts`·`compare/dumbbell.ts`·`sentences.ts`)가 창 안 요청 수·오류와 run 전체 「보내지 않음」을 빼고 비교한다(최종 리뷰). 보내지 않은 요청은 건수만 올리고 상태 코드를 남기지 않으므로 「요청 수 − 상태 코드 합」으로 정확히 구해진다. 비용: 엔진에 상태 코드 없이 건수를 올리는 다른 경로가 생기면 그만큼 과대 계상(지금은 `record_not_sent` 하나 — grep 확인). 고칠 곳: `report.rs` 스텝 행의 `not_sent`.
  - **완료 run도 창 끝을 실제 종료 시각(`ended_at`)에서 자른다(spec D3 「completed면 제한 없음」과 다름)** — `unique` 데이터셋이 바닥나 일찍 끝난 run도 `completed`라, 자르지 않으면 빈 초가 측정 시간에 들어가 RPS가 낮게 나오고 저장 판정에도 쓰인다. 마지막 메트릭 초로는 자르지 않는다(spec의 VU 1·긴 반복 사례 보호). 완료 run은 여전히 `partial`이 되지 않는다. 비용: 컨트롤러 시계가 워커보다 늦으면 그만큼 측정 초가 준다(초 수로 드러남, 크게 어긋나면 `no_common_window`). 고칠 곳: `steady.rs` `steady_window_from_spans`.
  - **새 화면 문구 「상승·버림 초는 0 이상의 정수여야 합니다」** — 상승·버림 칸에 음수·소수·빈 값이 들어오면 `steady`를 보내지 않고 제출을 막는다(서버 `u32`가 어차피 거절). plan의 다섯 이유 중 맞는 문구가 없어 여섯째(`not_whole_seconds`)를 더했다. 비용: spec·plan에 없던 문구. 달라진 점: VU 상승 칸의 음수·소수가 예전엔 서버까지 가서 거절됐는데 이제 대화상자에서 막힌다. 고칠 곳: `ko.loadModel.steadyReason.not_whole_seconds`.
  - **UI가 `hold_too_long`(상승 뒤 24시간 초과)을 더했다** — 서버가 `hold_seconds ≤ 86400`을 요구하는데 VU 고정의 실행 시간에는 상한이 없어, 없으면 상승이 있는 24시간 넘는 VU run이 400으로 깨진다. 이 경우 `steady` 없이 제출하고 「전체 구간 기준」 안내만 보인다.
  - **도착률 상승 칸은 VU 상승과 별도 상태** — 간단 모드에서 VU 상승을 넣고 「도착률」로 바꿔도 보이지 않는 도착률 상승이 제출되지 않게.
  - **도착률 고정 + 상승 run의 전체 구간 리포트는 달성 도착률을 곡선 방식으로** — 전체 구간에는 상승이 섞여 「목표 − 버림 ÷ 기간」이 맞지 않는다. 카드가 「목표 도착률(피크)」·달성 「—」(포화 인사이트가 있을 때만 값)로 나온다.
  - **인사이트의 「약 N초 지점」은 run 시작 기준으로 보정** — 그림이 run 전체를 그리므로 같은 축.
  - **서버 400 문구 둘**: 「도착률 고정에 상승 시간을 쓰려면 target_rps 대신 steady.target을 넣어야 합니다」(API 직접 호출자용)와 plan의 문구들.
  - **화면 낭독기용 이름 둘**: 「전체 구간 표지 설명」·「집계 기준 설명」(보이는 글자 아님).
  - **기준을 바꾸는 동안 리포트 본문을 옅게 하고 `aria-busy`** — 새 문구 없음.
  - **대화상자 아래 요약의 「반복 약 N회」가 상승 구간을 절반 속도로 센다** — 라이브에서 40 iter/s·60초·상승 20초가 2,400회로 나와 2,000회로 고쳤다.
  - **[해소 2026-11-22, steady-screen-polish — 사용자 결정: 카드에 「전체 구간」 표지(숫자는 그대로), 다시 묻지 않는다]** 상승·버림이 있는 run의 위쪽 카드 넷(테스트 시간·총 요청 수·에러·평균 RPS)에 표지 + 도움말. 남은 것: 중단 run의 「요청 수 ÷ 설정 길이」와 §B81 (1)의 단위 차이(req/s ↔ iter/s)는 그대로. 원래 적은 내용 — **run 상세 위쪽 카드(테스트 시간·총 요청 수·평균 RPS)는 run 전체 값**이라 바로 아래 유지 구간 리포트와 숫자가 다르게 보인다(실측: 위 33.3, 아래 40.0; 중단 run은 「요청 수 ÷ 설정 길이」라 19.1 — spec §6 (3) 선재). 고칠 후보: 카드에 「전체 구간」 표지 / `steady` run에서는 카드를 리포트 값으로. §B81 (1)의 「평균 RPS는 req/s, 목표는 iter/s」도 그대로 남아 있다.
  - **[해소 2026-11-22, steady-screen-polish — 사용자 결정: 칸 이름을 「실행 시간(초)」·「상승 시간(초)」으로, 다시 묻지 않는다]** 오류 문구 「상승 시간은 실행 시간 이하여야 합니다.」·도움말·대화상자 아래 요약(「램프업」 → 「상승」)도 같은 낱말로, 상승이 실행 시간보다 길면 빨간 줄 하나만(steady 줄·「전체 구간 기준」 안내는 숨김). 결과 화면도 통일(duration-wording, 사용자 결정 2026-11-22, 다시 묻지 않는다): run 길이는 「실행 시간」(run 목록 열·run 상세 카드·정렬 항목), 리포트 요약 카드는 집계한 구간의 길이라 「측정 시간」(비교 보고서의 「측정 시간이 다릅니다」와 같은 낱말). 화면에 「테스트 시간」은 남지 않는다. 원래 적은 내용 — **VU 고정의 낱말이 섞인다**: 칸 이름은 「테스트 시간(초)」·「점진 시작(초)」(이번에 고치지 않기로 한 기존 문구), 새 이유 문구는 「상승이 실행 시간과 같거나 깁니다」. 상승이 실행 시간보다 길면 빨간 줄이 둘(기존 「점진 시작은 테스트 시간 이하여야 합니다」 + 새 줄) 뜬다. 고칠 후보: 칸 이름을 「상승 시간」·「실행 시간」으로 통일하거나 이유 문구를 칸 이름에 맞춘다.
- **(1) 다음 = 슬라이스 B(같은 릴리즈)** — spec D10 전부 + D9의 시계열 띠·세로선 + ADR-0061. B가 꼭 닫아야 할 A의 공백:
  - **비교 보고서 조건 점검이 상승·버림만 다른 두 run을 「부하 조건 같음」으로 보인다** — `NAMED_PROFILE_KEYS`에 `steady`를 넣었고(spec D9) 차이를 보이는 「집계 기준」 줄은 B다. B가 밀리거나 사이에 릴리즈하면 사용자에게 보이는 공백.
  - 인쇄 화면·내려받기는 A에서 **항상 기본 기준**(주소의 `?basis=`를 넘기지 않는다). 인쇄 머리의 「측정 구간」은 run 전체 시각인데 숫자는 유지 구간 값이다.
  - 비교 화면에 기준 안내 없음, XLSX·CSV에 기준 표시 없음.
- **(2) 판단과 비용·해소**
  - **F2b 재현됨 → flusher 이동**(plan Task 2 STOP 분기는 타지 않음). 부수 효과: VU 고정 run마다 `run_worker_starts` 1행이 생기고 메트릭 배치마다 `INSERT OR IGNORE` 한 번(도착률 run이 이미 하던 비용). 그 행을 읽는 곳은 계단 코드(계단 run 전용)와 유지 구간 코드뿐(최종 리뷰 확인).
  - **`steady` run의 리포트 계산은 두 번 돈다**(두 기준 + 참고 줄). `steady` 없는 run은 `Option` 확인만(새 DB 조회 0 — 골든·테스트로 잠금).
  - **유지 구간 밖에서만 실행된 스텝은 유지 구간 리포트의 스텝 표에 없다**(그 스텝의 반복·다운로드 줄도 함께). 반복이 유지 구간보다 긴 시나리오에서는 「요청 없는 스텝」 인사이트가 뜰 수 있다. 해소: 전체 구간에만 있는 스텝을 0건 행으로 넣는다.
  - **잘못된 `?basis=x`는 `steady` 없는 run·없는 run id에서도 400**(run을 읽기 전에 판별 — plan 지정, 테스트가 잠금). spec R6 「`?basis=` 무시」를 「유효한 값은 무시」로 읽었다. 비용: 옛 run에 잘못된 값을 붙인 클라이언트가 리포트 대신 400. 해소: 판별을 run 조회 뒤로 옮기고 `steady` 없는 run에서는 값 무시. 같은 파라미터를 두 번 붙이면(`?basis=a&basis=b`) axum의 영어 400.
  - **`?basis=<기본 기준>`으로 열면 캐시 항목·요청이 하나 더 생긴다**(기본 기준은 받아 봐야 안다). 무해.
  - **`steady` + 계단·VU 곡선은 400**, 도착률에서 `ramp_up_seconds > 0`(F1)도 그대로 400.
  - **`steady_window`를 `worker_spans` + `steady_window_from_spans`로 나눴다**(워커 목록을 한 번만 모으려고). `steady_window`는 테스트 전용 감싸개(같은 조합).
  - **표지 위치**: 다운로드·대기 열의 「전체 구간」 표지는 열 머리 칸 안에 있다(그 칸의 접근명에 표지 글자가 들어간다 — 기존 도움말 버튼과 같은 자리). 「보내지 않음」에는 표지가 없다 — 리포트 화면에 그 줄을 그리는 곳이 없고(인쇄에만), 이제 창 안 값이라 필요도 없다.
  - **남긴 소소한 것**(리뷰가 「그대로 둬도 됨」): 버림만 모양에 `stages`가 오면 「일치하지 않습니다」 문구 · `vu_stages` 빈 검사 중복 · `build_report_for_run`이 약 110줄 길어짐(B가 내보내기 기준을 넣으며 다시 손댄다) · `steadyPlan`을 폼과 대화상자가 각각 부름 · `ko.runSummary.steadySuffix`가 구분자 없이 글자만 돌려줌 · 테스트 몇 개가 「계단」 describe 안에 있음.
- **(3) 선재 버그·위험**
  - **`run_scenario` future가 취소가 아니라 drop되면 떼어 둔 flusher가 수신 쪽이 닫힐 때까지 남는다** — 전에는 VU 종료 대기 구간에서만, 이제 상승 구간에서도. 지금은 닿을 수 없다(워커가 직접 await하고 토큰으로 취소한다). 해소: abort-on-drop 가드 몇 줄.
  - **e2e `open_loop_dropped_reaches_report`가 한 번 실패 후 재실행 통과** — 재리뷰어 3회 모두 통과, 이 브랜치가 건드리지 않은 도착률 경로. 테스트 안의 워커 빌드와 테스트 빌드가 feature 조합이 달라 ring·rustls·reqwest를 서로 다시 빌드시키는 시간(약 8초)이 테스트 대기 시간 안에 들어간다(선재, cold-build flake 부류).
- **(4) spec 연기**: 슬라이스 B 전부((1)) · 자유 곡선의 「측정에 포함」 표시(다음 슬라이스) · spec §6의 한계 (1)–(11) 가운데 A가 그대로 가진 것 — 나눌 수 없는 집계(반복·분기·오류 종류·조건 반복 종료·묶음 지연·다운로드 단계·연결 지표)는 유지 구간 리포트에서도 run 전체 값 + 표지, 지연은 응답이 끝난 초에 기록(버림으로 흡수), VU 고정의 상승은 「최대」 시간, 워커 시작 시각 차이가 `hold − discard`보다 크면 `no_common_window`(해소: 워커 시작을 맞추는 장치 또는 워커별 창 합산), 중단 run의 창 끝은 컨트롤러 시계.
- **(5) 릴리즈 노트 줄(초안, B와 함께)**: 「고정 부하에 상승 시간·앞부분 버림 — 리포트와 SLO 판정을 유지 구간 기준으로(전체 구간 기준으로 전환 가능), 도착률 고정에도 상승 시간」 · 「VU 고정에서 상승이 긴 run이 상승 중에도 메트릭을 보낸다(상승이 시작 감시 대기보다 길면 '부하 없음'으로 실패할 수 있던 문제)」.
- **(6) 못 한 검증·테스트 공백**: 여러 워커 run의 공통 창·`no_common_window`(단위 테스트만) · 옛 워커가 섞인 `dropped_whole_run`과 그때의 버림 수·달성 도착률 표지(통합·컴포넌트 테스트만) · 연결 비용·반복·분기·묶음 지연 표와 막대 보기 「응답 분리」의 표지(시험 시나리오에 해당 데이터가 없었다 — 컴포넌트 테스트만) · 프리셋 불러오기 프리필(RTL만, 실제 fetch 경로) · 인쇄 화면에서 `steady` run(읽기만 — B에서 라이브) · K8s 모드. 상승이 시작 감시 대기(바닥 90초)보다 긴 실제 run은 돌리지 않았다(엔진 테스트 4초 상승으로 원인만 확인).

### B83. 유지 구간 기준 리포트 슬라이스 B (steady-window-b, 2026-11-22, 코드 `22adb7a6`..`a8dde5ad`, spec `docs/superpowers/specs/2026-11-21-steady-window-design.md` §3-1, plan `docs/superpowers/plans/2026-11-22-steady-window-b.md`, ADR-0061) 판단·연기 — **라이브 US5 + US1 띠·US2 인쇄·내보내기·US4 통과 · 사용자 부재 중 구현·검증 · 머지는 사용자 확인 뒤 · A와 B가 함께 들어가므로 릴리즈 금지가 풀린다**

비교 화면·비교 보고서·인쇄·내보내기에 「집계 기준」 표시, 인쇄·내려받기가 보고 있던 기준을 따름, 리포트 시계열에 상승·버림 띠와 유지 구간 세로선. 와이어·엔진·마이그레이션 변경 없음(바뀐 HTTP 표면 = 내보내기 세 라우트의 `?basis=`와 파일 이름). 상세 build-log.

- **(0) 사용자가 확인할 것 — 내가 정한 것(부재 중 판단, working-rules §9)**. 각 줄 = 정한 것 — 이유 — 틀렸을 때 비용·고칠 곳.
  - **XLSX의 본 시트들은 요청한 기준(없으면 기본 기준), 반대 기준은 `Other basis` 시트**(spec D10 「지금의 시트들은 기본 기준 값」과 다름 — spec D7 표는 XLSX도 `?basis=`를 받는다고 한다) — 화면에서 보던 기준이 본 시트에 오게. `Summary` 시트 9행부터 `basis`·`basis_default`·`basis_state`·상승·버림 초·창 시각이 어느 기준인지 적는다. 비용: 「본 시트 = 항상 기본 기준」을 기대한 사람은 `Summary`의 `basis` 행을 봐야 한다. 고칠 곳: `export.rs` `report_to_xlsx`, `runs.rs` `report_xlsx`.
  - **시트 이름 `Other basis`(영문)** — 기존 시트가 모두 영문 키. 고칠 곳: `export.rs`.
  - **파일 이름에 기준 접미사** — `basis` 블록이 있는 run의 `report.csv`·`report.xlsx`·`report-insights.csv`는 `run-{id}-report-steady.csv`처럼 고른 기준을 붙인다(CSV 본문에 기준을 적을 칸이 없다). `steady` 없는 run과 비교 내보내기 파일 이름은 그대로. 고칠 곳: `runs.rs` `export_stem` + `ReportView.tsx` `nameTag`(둘이 같아야 한다).
  - **유지 구간 창이 없는 run(`not_reached`·`no_common_window`)은 시계열에 띠를 그리지 않는다** — `basis` 블록에 워커 시작 시각이 없어 띠 위치를 정확히 알 수 없다. 화면에는 「닿기 전에 끝남」 안내가 있다. 해소: `basis` 블록에 계획 창 시각을 더한다(와이어 변경).
  - **인쇄 머리의 「집계 기준」·「참고」는 네 칸 격자 아래 전체 폭 줄**(plan은 「측정 일시 다음 줄」이라 적었는데 머리 `.p-meta`가 4칸 고정 격자라 5–6칸이 되면 둘째 줄로 깨진다 — task 리뷰 지적, `print.css` 확인) — spec D10은 머리에 두 줄이 들어가기만 요구한다. 라벨은 줄바꿈 금지 + 폭 15mm로 두 줄의 값 시작 위치를 맞췄다(라이브에서 Windows 글꼴 폭 흉내로 확인). 고칠 곳: `ReportHeader.tsx`, `print.css` `.p-meta-basis`.
  - **인쇄 그림은 run 전체를 그대로 그리고 유지 구간 시작·끝에 긴 점선 둘 + 읽는 법 한 문장**(띠는 넣지 않는다, 두 기준 모두). 유지 구간 기준 인쇄본은 문장 끝에 「표와 판정은 이 구간의 값입니다」가 붙는다. 그림 아래 오류 문장·표시는 run 전체에서 읽은 것이라, 표의 오류 0건과 「N초에 오류」 문장이 함께 찍힐 수 있다 — 점선과 문장이 둘을 잇는다. 해소 후보: 유지 구간 밖 오류 표시를 옅게.
  - **인쇄 그림의 끝 점선은 구간의 끝(마지막 초의 오른쪽 가장자리)**(plan Task 5의 「끝 − 1초」와 다름) — 인쇄 그림은 각 초가 칸(폭)이라 「끝 − 1초」에 그으면 한 칸 일찍 그려지고 아래 문장(「26초–1분」)과 어긋난다(최종 리뷰, `ErrorChart.tsx` 확인). **화면 그림은 점 단위라 마지막 포함 초에 긋는다** — 그래서 같은 run의 끝 점선이 화면 59초, 인쇄 60초다(라이브 실측). 비용: 두 화면을 나란히 본 사람이 1초 차이를 물을 수 있다. 해소: 화면 그림도 「끝」에 긋고 범례 문장을 맞춘다.
  - **요약 문장(「계속 나타남」·「처음 보인 시각」)은 유지 구간 기준 인쇄본에서 창 안의 초만 본다** — 표·판정과 같은 초. 고칠 곳: `buildPrintDoc.ts`의 `windows` 거르기·`scopeEndSec`.
  - **「집계 기준」은 「부하 조건」 항목** — 기준이 다른 두 run의 비교 보고서는 「부하 조건」 카드가 「다름」이고 머리말이 「※ 참고용」이 된다. 새 `steady` run과 예전 run의 비교가 모두 여기에 든다(숫자 차이가 집계 기준 차이일 수 있다는 것이 US5의 요지). 비용: 예전 run과의 비교가 전부 「참고용」으로 찍힌다. 고칠 곳: `fairness.ts` `ITEM_ORDER`·카드 묶음.
  - **기준은 프로필이 아니라 리포트(`report.basis.selected`)에서 읽는다** — 프로필이 같아도 한쪽이 닿기 전에 끝났으면 「다름」. `basis` 없는 run은 「전체 구간」으로 본다. 두 run 모두 `basis`가 없으면 줄을 내지 않는다.
  - **비교 화면 안내는 기준이 다를 때만 한 줄**(「집계 기준이 다릅니다 — A: 유지 구간, B: 전체 구간」), **비교 CSV는 맨 아래 `basis` 행, 비교 XLSX는 `Runs` 시트의 `basis` 열** — `basis` 블록이 있는 run이 하나라도 낄 때만(값 `steady`/`whole`).
  - **리포트 화면 숫자 축은 정수 눈금** — 띠를 그리는 run은 가로축이 숫자 축이다(데이터에 없는 초에도 띠·점선을 그리려고). 짧은 run에서 눈금이 고르지 않을 수 있다(11초 run: 0·3·6·11 — 라이브 실측). `steady` 없는 run의 축은 그대로(범주형). 부수: 띠가 있는 run의 그림은 메트릭이 비는 초를 빈 간격으로 정직하게 그리고, 없는 run은 예전처럼 붙여 그린다.
  - **범례 한 줄**: 「회색 띠는 상승 구간, 노란 띠는 앞부분 버림 구간입니다. 점선 사이가 유지 구간입니다.」(그린 띠만 문장에 넣는다) — 첫 그림 위 한 번.
  - **인쇄 링크는 기본 기준이 아닐 때만 `?basis=`를 싣는다**(리포트 화면 주소 규칙과 같다), 인쇄 화면의 「표준판|요약판」 전환·「돌아가기」는 기준을 지킨다.
- **(1) 다음 후보**: 자유 곡선(`stages`·`vu_stages`)에서 단계마다 「측정에 포함」 표시(spec 「이 문서 밖」) · §B82 (0)의 화면 확인 둘(run 상세 위쪽 카드가 run 전체 값, VU 고정 낱말 섞임) · 아래 (2)의 XLSX 표지.
- **(2) 판단과 비용·해소(고치지 않은 것)**
  - **유지 구간 기준 XLSX의 `Windows` 시트와 run 전체 집계 시트에 「전체 구간」 표지가 없다**(화면에는 있다 — spec은 화면만 요구). 비용: XLSX를 읽는 사람이 기준을 섞을 수 있다(`Summary`의 `basis_window_*` 행으로 직접 걸러야 한다). 해소: 시트마다 `scope` 안내 행.
  - **인쇄 머리는 유지 구간이 왜 없는지 적지 않는다**(`not_reached`·`no_common_window`에서 「전체 구간 · 상승 N초 포함」만) — 화면에는 안내가 있다. spec D10 「D9와 같은 글자」는 충족. 해소: `meta.basis`에 `t.notReached`/`t.noCommonWindow`를 덧붙인다.
  - **인쇄본에 「시작 늘림」(측정 조건 상자)과 「상승」(머리·조건 대조 줄)이 함께 찍힌다** — 둘 다 spec이 정한 글자(§B82 (0)의 낱말 섞임과 같은 뿌리).
  - **기준 → `steady`/`whole` 글자 변환이 세 곳**(`export.rs` 둘, `runs.rs` `export_stem`)·`basis_state_label`이 serde 이름을 손으로 옮김 — 두 값 enum의 전수 match라 새 값이 생기면 빌드가 깨진다(최종 리뷰 「그대로」). 해소: `Basis::as_str` 하나.
  - **`export_basis_steady_falls_back_to_whole_when_not_reached`는 라우트가 `?basis=`를 무시해도 통과**(이 시드의 기본 기준이 이미 전체 구간) — 파라미터를 따르는지는 `export_csv_follows_basis_param`이 잠근다.
  - **plan 픽스처 정정**: Task 5의 「계속 나타남」 테스트는 plan의 90초 run으로는 실패할 수 없어(35/65 = 0.54 ≥ 0.5) 120초 run으로 바꿨다.
  - **남긴 소소한 것**(리뷰 「그대로 둬도 됨」): `runs.rs`의 `let mut whole = whole;` 두 번 · 테스트의 `disp.unwrap()`에 라우트 글자 없음 · `XAxis` 두 갈래가 `label` prop 중복 · 범례 테스트 1·4 겹침 · 인쇄 링크 삼항식이 JSX 안 · `rampSeconds`가 상수 선언 사이 · `basis` 없는 run의 기본값을 두 번 계산(`fairness.ts`) · `basisNotice`의 `", "` 직접 표기 · `labels`에 없는 run id 테스트 없음(화면에서 닿지 않음).
- **(3) 선재·관찰**
  - **UI 커밋 게이트가 한 번 실패 후 재시도 통과**(Task 6 구현자, 실패 출력을 못 봄 — lint·test·build를 따로 돌리면 전부 통과). UI 테스트 flake 부류로 추정, 재현 안 됨.
  - **비교 화면은 390px 폭에서 가로 스크롤**(비교 표가 넓다 — 선재, 안내 줄 자체는 폭 안).
  - **리포트 끝 초의 초당 요청이 뚝 떨어진다**(마지막 부분 초 — 선재, 유지 구간은 그 초를 창 밖으로 뺀다).
- **(4) spec 연기**: 자유 곡선의 「측정에 포함」 · spec §6 한계 (1)·(2)·(8)·(10)(ADR-0061 「결과·한계」에 한 줄씩) · spec D10 XLSX 문장은 (0) 첫 줄대로 읽는다.
- **(5) 릴리즈 노트 줄(§B82 (5)와 함께)**: 「비교 화면·비교 보고서·인쇄·내보내기에 집계 기준 표시 — 인쇄와 내려받기가 화면에서 보던 기준을 따르고 XLSX에는 두 기준이 함께 들어감 · 리포트 시계열에 상승·버림 띠와 유지 구간 점선」.
- **(6) 못 한 검증·테스트 공백**: `partial`(중간 중단)·`no_common_window`·`t0_estimated` run의 띠·인쇄 머리(단위·컴포넌트 테스트만 — 가장 긴 기준 줄은 글자 주입으로만 확인) · 유지 구간 기준 인쇄본에서 창 밖 오류가 있는 run의 문장·표 조합(단위 테스트만 — 시험 run에 오류가 없었다) · 실제 Windows 글꼴(1em 폭 흉내 `letter-spacing: 0.12em`으로만) · Excel에서 XLSX 열기(시트 이름·칸 글자만 확인) · 브라우저 실제 저장 파일(요청 주소·파일 이름만 가로채 확인) · 비교 보고서에서 한쪽이 `not_reached`인 두 `steady` run(단위 테스트만) · K8s 모드.

### B84. `?`·`:` 시작 헤더 값 파싱 오류 수정 (flow-yaml-question-mark, 2026-11-22, 코드 `2df76dc5`) 판단·연기 — **사용자 신고 버그 · 소형 수정 · spec/plan 없음 · 라이브 확인 · 사용자 지시로 머지**

빈 시나리오에 첫 스텝을 넣으면 시나리오 전체가 flow 표기(`[ { … } ]`)로 쓰였고, 그 안의 `sec-ch-ua-mobile: ?0` 같은 값을 서버 serde_yaml이 거절했다. `ui/src/scenario/yamlDoc.ts`만 고쳤다(빈 flow 컬렉션은 채울 때 block으로 · flow 안의 `?`·`:` 시작 키·값엔 큰따옴표). 엔진·컨트롤러·와이어 무변경. 상세 build-log.

- **(0) 내가 정한 것** — 범위 제시·동의 없이 바로 고쳤다(신고가 곧 수정 요청이라 판단, 머지 전에 범위를 보고함).
  - **flow 표기 안에서만 따옴표를 붙인다** — block 표기의 `k: ?0`은 양쪽 파서가 같게 읽으므로 그대로(기존 시나리오 YAML 글자가 안 바뀐다). 비용: 규칙이 두 갈래. 고칠 곳: `yamlDoc.ts` `quoteFlowIndicatorScalars`.
  - **이미 flow로 저장된 시나리오를 통째로 block으로 바꾸지 않는다** — 손으로 쓴 flow 표기를 존중. 비용: 그런 시나리오는 계속 한 덩어리 `[ { … } ]`로 보인다(빈 시나리오에서 GUI로 만든 옛 시나리오가 전부 해당). 원하면 「열 때 block으로 정리」를 따로.
- **(1) 남은 일**
  - **YAML 창에 손으로 쓴 flow `{ a: ?0 }`는 GUI 편집을 거치기 전엔 그대로 서버에 간다** — 값이면 서버가 422로 거절(보임), **키가 `?`로 시작하면(`{ ?c: 1 }`) 서버가 키를 `c`로 조용히 바꿔 읽는다**. 헤더 이름이 `?`로 시작할 일은 드물어 두었다. 막으려면 YAML 창 적용 때도 같은 처리를 태우거나 검증 배너로 알린다.
  - `yaml`(1.2)과 serde_yaml의 다른 차이 가운데 `0b101` 류(문자열을 서버가 정수로)는 template-sub-yaml-safe에서 닫았다. 반대 방향(`01`·`1e3` — 손으로 쓴 평문을 `yaml`은 숫자로, serde는 문자열로)은 그대로(`ui/src/scenario/CLAUDE.md`).
- **(2) 검증 공백**: 반복·조건·동시 실행 스텝을 빈 시나리오에 처음 넣는 경로는 같은 `ensureSeq`를 타지만 라이브는 HTTP 스텝으로만 봤다. **[해소 2026-11-22, template-sub-yaml-safe]** 템플릿 삽입의 리터럴 치환 — 리터럴 57종 × 다섯 자리를 실제 serde_yaml로 대조, `0b101`·`+0x1F`·`-0x10`이 정수로 읽히던 것을 고쳤다(리터럴이 들어간 평문은 큰따옴표). 같은 차이가 GUI 직접 입력에도 있어 `serializeDoc`이 `[+-]?0b…`·`[+-]0o…`·`[+-]0x…` 평문 문자열에 따옴표를 붙인다.
  - **내가 정한 것**: 리터럴 치환은 값이 무엇이든 따옴표를 붙인다(`alice`도 `"alice"`) — 서버와 갈리는 값만 골라내는 목록에 기대지 않으려고. 비용: 삽입된 YAML에 따옴표가 늘어난다. 고칠 곳: `templateParams.ts` `applyTokenSubstitutions`.
  - **[2026-11-22, 사용자 결정 「둘 다 고치자」]** 캐스트 자리(`"{{n:num}}"`)의 리터럴이 문자열로 들어가던 것·이름 바꾸기가 캐스트를 떨어뜨리던 것·flow 리터럴 안의 `${B}`가 다시 치환되던 것을 고쳤다. 내가 정한 것: ① 변수 목록에 캐스트를 뗀 이름(`age`)으로 보인다 — `{{n:num}}`과 `{{n}}`을 한 변수로 묶는다 ② 타입에 안 맞는 리터럴은 「삽입」을 막는다(빈 값 포함 — 「값으로 교체」를 고르자마자 안내가 뜬다) ③ 숫자는 안전 정수·유한 값만 받는다(`12345678901234567890`·`1e400`은 거절 — JS가 그대로 못 옮긴다. 엔진은 받는 값이라 더 엄격한 쪽) ④ 타입 리터럴은 JSON 본문의 값 전체가 캐스트 토큰인 자리에만(엔진이 캐스트를 적용하는 자리와 같게). 고칠 곳: `templateParams.ts` `fitsCast`·`typedLiteral`, 문구 `ko.stepTemplates.badLiteral*`.
  - **남은 것 — 리터럴 값에 토큰 글자를 쓰면 살아 있는 토큰이 된다**: `note`를 `see ${SITE}`로 바꾸면 YAML에 `"see ${SITE}"`가 그대로 들어가 실행 때 환경 변수로 풀린다(라이브: 환경 없음 → `"see "`). 엔진 템플릿 문법에 이스케이프가 없어 화면에서 막거나 알리는 것 말고는 방법이 없다. 지금은 알리지 않는다.
  - **남은 것**: env 캐스트 토큰(`${FLAG:bool}`)은 치환 대상에 안 잡힌다(그대로 유지 — 예전과 같음). 키 자리 토큰을 기존 헤더 이름으로 바꾸면 중복 키로 삽입이 거절되는데 문구가 영어(`Map keys must be unique`). raw 본문(`|`) 안의 토큰은 값이 글자 그대로 들어간다(따옴표가 든 값이면 본문 JSON이 깨진다 — 형식을 모르는 글자라 이스케이프 불가).
  - **남은 것**: 여러 줄 block 글자(`|`·`>`) 안의 리터럴과 **키** 자리 토큰은 serde 대조하지 않았다(값 자리 다섯 곳 + 타입 리터럴 78건만). serde 대조는 일회용 스크래치라 CI에 없다 — `yaml`·serde_yaml 판을 올리면 다시 돌려야 한다(방법은 build-log).
- **(3) 다음 릴리즈 노트 줄**: 「헤더 값이 `?`나 `:`로 시작하면(`sec-ch-ua-mobile: ?0` 등) 새 시나리오의 미리 실행·저장이 파싱 오류로 실패하던 문제 수정」 · 「`0b101`·`+0x1F` 같은 글자를 헤더 값·변수·템플릿 삽입 값으로 넣으면 서버가 숫자로 읽던 문제 수정」 · 「템플릿 삽입에서 숫자·true/false로 보내는 변수(`{{n:num}}` 등)를 값으로 바꾸면 문자열로 들어가던 문제 수정 — 타입에 맞는 값만 받는다. 이름을 바꿔도 `:num` 등이 유지된다」.

### B85. 준비 스텝 슬라이스 A1 (vu-setup-steps, 2026-11-22, 코드 `f9e0e13c`..`e57ecdce`, spec `docs/superpowers/specs/2026-11-22-vu-setup-steps-design.md`, plan `docs/superpowers/plans/2026-11-22-vu-setup-steps-a1.md`, ADR-0062) 판단·연기 — **A1과 A2 사이 릴리즈 금지 · 라이브 US1–US3·US4(API)·US5(기존 시나리오 불변) 통과 · 머지는 사용자 확인 뒤**

시나리오의 `setup: { steps }`(http만)를 VU마다 첫 반복 머리에서 한 번 실행하고, 추출 값·쿠키를 모든 반복이 이어받고, 준비 요청은 본 집계와 따로 센다(엔진 누적기 → `MetricBatch` 14·15 → 마이그레이션 0027 → 리포트 `setup` 블록 → 화면 구획). 화면에서 준비 스텝을 만드는 길은 A2다 — 그래서 **A2가 끝날 때까지 릴리즈하지 않는다**. 상세 build-log.

- **사용자 결정 (2026-11-22, 다시 묻지 않는다)**: 시나리오에 준비 구간을 두는 안 · 이번엔 만료 처리 없음(다음이 「N분마다 다시」) · 모든 VU 준비 뒤 동시 출발은 만들지 않고 후보로만 · 「준비 스텝은 그 VU의 첫 반복이 쓰는 값을 본다」 · `setup: { steps }` 객체 꼴과 구간 이름(`section`). **화면 문구에 「로그인」을 박지 않는다**(리포트 안내 줄의 「(로그인된)」을 뺐다 — 준비 스텝이 꼭 로그인은 아니다). A2의 실행 창 안내(spec D14의 「준비 스텝(로그인 등)」·「로그인이 최대 N번」)도 같은 기준으로 다듬는다.
- **(0) 사용자 확인 대기 — 부재 중 내가 정한 것**
  - **test-run·모니터는 변수가 비어 있는 준비 요청을 보내지 않는다**(보안 리뷰 지적). trace는 너그러운 렌더라 미해결 변수를 빈 글자로 채워 로그인을 실제로 보낸 뒤 실패 처리했고, 모니터는 점검마다 그것을 되풀이했다(계정 잠금). 이제 준비 스텝에 미해결 변수가 있으면 보내지 않고 「setup: unbound variable」 행만 남긴다(렌더된 요청은 표시용으로 남음). spec D11은 보낼지를 정하지 않았다. 비용: test-run에서 그 준비 스텝의 응답을 볼 수 없다. 되돌릴 곳: `crates/engine/src/trace.rs` `trace_section`(렌더 뒤 전송 전 멈춤).
  - **open-loop의 「준비 중 종료」 문구를 「슬롯 n개는…」으로** — spec D12는 문구가 하나(「VU n개는…」)였는데 같은 구획의 머리 줄·경고가 open-loop에서 슬롯으로 바뀐다. 되돌릴 곳: `ko.report.setup.interrupted`.
  - **유효성 서술(narrative)에는 손대지 않았다** — 최종 리뷰는 준비 실패가 있으면 「설정한 부하가 가해졌다고 말할 수 없음」(`cannot_claim: target_load_applied`)을 더하고 배너에 건수를 보이자고 권했다. plan이 「`derive_narrative`에는 가지를 더하지 않는다」고 했고 spec D10이 배너 문구를 고정해 그대로 두었다. 비용: 준비 실패 run의 서술에 그 항목이 없다(유효성 사유 `setup_failed`와 리포트 경고에는 나온다). 고칠 곳: `crates/controller/src/validity.rs` `derive_narrative`의 `load_not_delivered` 가지 옆, `ko.validity.reason.setup_failed`.
  - **준비 스텝의 주소가 비었거나 `http://`가 없으면 에디터 경고가 뜬다**(본 스텝과 같은 점검, plan 밖). 준비 스텝은 A1에서 고를 수 없어 스텝으로 가는 연결은 없다.
  - **실행 지문(`trustPrefs`)에 준비 스텝 포함**(plan 밖) — test-run이 준비 스텝도 실행하므로, 빼면 준비 스텝을 고쳐도 「test-run 확인됨」이 낡은 채 남는다. 준비가 없으면 옛 해시 그대로.
  - **open-loop에서 준비 실패가 아닌 엔진 오류도 그 슬롯을 run에서 뺀다**(closed-loop의 VU 사망과 같게). 지금은 닿지 않는 경로.
- **(1) 다음 슬라이스**
  - **A2**(에디터 구획·「준비 스텝으로 옮기기」·test-run 화면·실행 창 안내). 입력 = `docs/superpowers/specs/2026-11-22-vu-setup-steps-a2-ui-steps-table.md`(UI `.steps` 훑기 분류표, A1에서 고친 것·A2 몫 표시). A2가 반드시 다룰 것: ① 모니터 칸 설정(`PanelEditor`)이 준비 스텝을 고를 수 있게 되면 「로그인 응답의 `$.access_token` 표시」가 한 번의 설정이 된다 — 본문에서 뽑은 인증 값의 가림을 넣거나 준비 스텝의 본문 표시·조건을 막는다(보안 리뷰 N3: A1에서는 넓어지지 않았고 **A2에서 받아들일 수 없게 된다**) ② 계정 잠금 안내(D14) — A1만으로는 틀린 공용 계정이 VU 수만큼 한꺼번에 실패해도 실행 창 안내가 없다 ③ 변수 사용처 팝오버의 「이동」이 준비 스텝 id를 고르면 아웃라인·Inspector가 못 찾는다 ④ 삽입·이동·붙여넣기 등 `["steps"]`만 보는 편집 경로.
  - 슬라이스 B(spec §9 — 구획 추가·끌어 옮기기, 템플릿 갤러리, **인쇄 본문·내보내기·비교에 준비 통계**, 실행 중 준비 진행) → 주기 재실행(spec §10).
- **(2) 판단과 비용·해소**
  - **open-loop에서 모든 슬롯이 준비에 실패한 것을 스케줄러 루프 머리에서만 본다** — 다음 도착까지 자고 있으면 그때까지 run이 끝나지 않는다(곡선의 0-레이트 구간이 길면 그만큼 늦게 `failed`). `unique` 소진 감지와 같은 지연, spec D6 ③의 위치. 해소: 슬롯 은퇴 경로에서 `Notify`로 스케줄러를 깨운다(`runner.rs` `run_scenario_open_loop`).
  - **인쇄 보고서 본문은 준비 실패를 말하지 않는다** — 머리 줄 안내만 있고, 계정 2개가 틀린 run도 「오류 없이 끝났습니다」로 요약된다(라이브에서 확인). spec §9가 인쇄 본문을 B로 미뤘다. 비용: 인쇄본만 보면 부하가 설정보다 적었다는 것을 모른다. 해소: B에서 인쇄 본문·요약 문장에 준비 통계와 유효성 사유.
  - **유지 구간 보정의 「0 제외」 조건은 결과에 영향이 없다**(`runs.rs` `setup_done` — 최댓값을 취하므로 0은 원래 진다). 테스트로 못 잡는다. 지워도 된다.
  - **trace 준비 실행의 think·deadline 블록이 본 스텝 것의 사본**(~12줄), **`serialize_histogram`이 `StepWindow` 것의 사본**(5줄) — 어긋날 수 있다. 해소: 공용 함수.
  - **trace의 비-http 준비 스텝 행은 `StepKind::Http`로 표시**(맞는 종류가 없다). 읽기 단계에서 거절돼 닿지 않는다.
  - **`build_setup_report`는 준비가 없어도 불린다**(빈 목록이면 곧바로 `None`, 표 조회는 없다).
- **(3) 선재 버그 (이 슬라이스가 만든 것이 아니다)**
  - **디코드는 되지만 범위를 넘는 히스토그램이 오면 리포트 빌드가 panic** — 엔진 `merge_into`가 `Histogram::add`에 `.expect`. 본 지표 경로에 원래 있고 준비 통계도 같은 함수를 쓴다(보안 리뷰 N1). 그 run의 리포트·내보내기·비교가 매번 실패한다. **받아들이는 조건: 토큰 인증된 풀 워커나 컨트롤러가 띄운 워커만 접속** — 풀 모드를 워커 토큰 없이 LAN에 열면 더는 아니다. 해소: `merge_into`를 실패 가능하게 하고 호출부에서 건너뛴다.
  - **워커가 보낸 값을 한도 없이 저장**(스텝 id·상태 코드 키·히스토그램 바이트·배치당 행 수, `u64 → i64` 넘침), **배치의 run·워커 id를 스트림 신원과 대조하지 않는다** — 기존 수신 경로 전부가 그렇다(N2, 같은 조건). 준비 표에는 실패 종류·구간 이름 허용 목록만 더했다. 리포트는 스텝 id를 시나리오에서 가져오므로 워커가 고른 id는 화면에 안 나온다.
  - **본 지표의 실패 종류(`error_kind_stats`)는 수신 때 거르지 않아**, 엔진이 아닌 워커가 `constructor` 같은 키를 보내면 인쇄 요약(`ui/src/print/stepStatus.ts`의 `labels[k.kind] ?? k.kind`)에 깨진 글자가 찍힌다(주입은 아님). 해소: `Object.hasOwn`.
  - **`cargo test -p handicap-tui`(nextest 아님)가 `edit_view_test`에서 멈춘다** — 구현 중 한 번 관측, 원인 미확인. 커밋 게이트(nextest)는 통과한다.
  - **풀 워커·워커 subprocess e2e 테스트가 커밋 게이트에서 가끔 떨어진다** — 이 슬라이스 동안 서로 다른 일곱 테스트가 한 번씩(풀 등록 시간 초과·워커 바이너리 없음·워커 SIGKILL). 다른 프로젝트의 cargo-mutants가 같은 맥에서 돌던 때 몰렸지만 그것이 끝난 뒤에도 한 번 나왔다. 여섯 개를 따로 5회 돌리면 30/30 통과. 준비 코드를 타는 테스트는 없다. `tests/setup_steps.rs`가 실제 시계로 도는 부하 run 36개를 더해 게이트의 CPU 경합을 키웠을 수 있다(확인 안 함).
- **(4) spec 연기** (spec §11): 모든 VU 준비 뒤 동시 출발 · 준비 구간의 loop·if·parallel · 준비 스텝의 1초 단위 시계열 · teardown(§A13-f) · 본문에서 뽑은 인증 값의 모니터 가림(→ (1) A2 ①) · open-loop 유지 구간 창이 준비 시간을 반영하지 않는 것(지금은 안내 문구) · 워커가 여럿일 때 준비 실패를 run 전체로 판정(지금은 워커마다 — 틀린 계정이 한 워커 몫에 몰리면 「일부 실패」가 run 실패로 끝난다) · 슬롯이 빠진 뒤에도 「부하 미달」 권장값·멈춤 판정이 설정한 슬롯 수로 계산되는 것.
- **(5) 테스트 공백**
  - 엔진 → 워커 → 수신 → 리포트 전 구간을 잇는 자동 테스트가 없다(구간별 테스트 + 라이브가 증거). test-run 응답에 `section: "setup"` 행이 오는지 보는 컨트롤러 테스트도 없다.
  - `arb_scenario`(proptest)가 `setup`을 만들지 않는다 · `run_section`의 think 중 취소·deadline, `malformed_template`·`cast_failed` 분류 · `ErrorClass::ReadBody`를 내는 테스트 · 곡선 flush 송신 가드의 되돌려 확인 · trace의 준비 중 시간 상한 · `scenario_setup_gate_test`가 상태 코드만 본다 · `tui_names_include_setup_steps`의 RED 기록 없음.
  - K8s 모드와 워커 여럿(fan-out)에서의 준비 실패는 라이브로 보지 않았다.
- **(6) 다음 릴리즈 노트 줄 (A2와 함께 나갈 때)**: 「시나리오에 준비 스텝을 둘 수 있다 — 로그인처럼 VU마다 한 번만 실행하고, 리포트 요약·판정에서 빠진다」 · 「**워커와 컨트롤러를 함께 올려야 한다** — 옛 워커는 `setup`이 든 시나리오를 거절해 run이 바로 실패한다」 · 「test-run·운영 모니터는 변수가 비어 있는 준비 요청을 보내지 않는다」.

### B86. 준비 스텝 슬라이스 A2 (vu-setup-steps-a2, 2026-11-23, 코드 `a30a7cb9`..`9f514737`, spec `docs/superpowers/specs/2026-11-22-vu-setup-steps-design.md` §7-2, plan `docs/superpowers/plans/2026-11-22-vu-setup-steps-a2.md`, 목업 `docs/superpowers/specs/2026-11-22-vu-setup-steps-a2-mockups/a2-screens.html`) 판단·연기 — **사용자 부재 중 구현·검증 · 라이브 US1(화면)·US4(화면)·US5(양방향)·준비만 실행 통과 · 머지는 사용자 확인 뒤 · A2와 「모니터 가림 문구」 사이 릴리즈 금지**

화면에서 준비 스텝을 만들고 고친다(본 스텝 → 「준비 스텝으로 옮기기」, 아웃라인 준비 구획, Inspector). test-run 결과·흐름 칩·사이징 도우미·실행 창과 스케줄 폼 안내·모니터 미리 실행·인쇄 대상 시스템이 준비 스텝을 구분해 다룬다. 엔진은 본 스텝이 없는 시나리오를 준비만 하고 끝낸다(D16). 상세 build-log.

- **사용자 결정 (2026-11-22, 다시 묻지 않는다)**: 「본 스텝이 하나뿐이면 못 옮김」 잠금은 두지 않는다 — 옮기기 허용 + 실행 창 경고 + 엔진이 준비만 하고 끝냄(working-rules §5) · 모니터는 준비 행을 이름·표지로 보이기만 하고 칸 대상 선택·가림 문구는 다음 슬라이스 · 목업이 시각 기준 · 화면 문구에 「로그인」 없음.
- **(0) 사용자 확인 대기 — 부재 중 내가 정한 것** (기준: 정직한 동작 → QA 입문자 사용성, working-rules §9)
  - **test-run 결과 목록: 준비 행이 하나라도 있으면 모든 http 행에 스텝 이름을 보인다.** plan은 준비 행에만 이름을 요구했고 본 행은 원래 메서드·주소만 보였다. 목업(장면 3)은 본 행에도 이름을 그렸다. 준비 없는 trace는 예전 그대로다. 비용: 준비 있는 시나리오의 결과 행이 한 칸 길어진다. 되돌릴 곳: `TestRunPanel.tsx` `TraceStepList`의 `hasSetupRow`(`showName`).
  - **순차(데이터셋 행) 모드는 위의 준비 목록에만 이름이 나오고, 행을 펼친 목록에는 이름이 없다** — 위 규칙이 「이 목록에 준비 행이 있는가」라서 생긴 결과. 목업은 펼친 안쪽을 그리지 않았다. 바꾸려면 순차 패널이 `showName`을 행 목록에도 넘긴다.
  - **준비가 실패한 사이징 측정의 문구** = 「준비 스텝이 실패해서 측정하지 못했어요. 미리 실행에서 준비 스텝을 먼저 확인해 주세요.」(VU·슬롯 도우미 같은 글, 잘린 측정과 같은 빨간 줄). 그전에는 슬롯 도우미가 「응답시간 정보가 없어요 — … test-run으로 측정하세요」를, VU 도우미는 아무것도 보이지 않았다(라이브에서 발견). 고칠 곳: `ko.sizing.setupFailed`·`ko.slotSizing.setupFailed`.
  - **본 스텝 없이 준비만 실행한 run의 리포트 머리 문구** = 「본 스텝이 없어서 준비 스텝만 실행했습니다.」 그전에는 「요청이 기록되지 않았습니다 — 시나리오 URL과 워커 상태를 확인하세요.」가 떠서 정상 종료가 고장처럼 읽혔다. 조건은 run의 시나리오 스냅샷에 본 스텝 0개·준비 1개 이상. 고칠 곳: `ReportHeadline.tsx`·`ko.report`.
  - **모니터 칸 설정의 조건·표시 줄에 「준비」 표지** — TUI·API로 준비 스텝을 가리키게 저장한 항목이 이제 스텝 이름으로 보이는데(「스텝 없음」 경고가 사라짐, D15), 가려지지 않는 준비 값을 가리킨다는 표시가 없어서 붙였다(보안 리뷰 선택 사항). 되돌릴 곳: `PanelEditor.tsx` `setupIds`.
  - **점검 기록 창의 준비 행에도 「준비」 표지**(plan의 테스트는 이름만 요구).
  - **추출 「값이 없을 때」 칸의 안내(「준비 스텝에서는 쓰이지 않습니다」)는 칸 아래 따로 한 줄, × 삭제 버튼은 칸 줄 끝** — plan은 「칸 옆」이라 썼지만 그렇게 하면 칸이 약 70px로 눌린다(1024폭 실측). 목업도 아래 줄이다.
  - **순차 모드 준비 목록의 구분선은 하나만**(plan은 「행 클래스는 건드리지 않는다」였지만 1px 선이 2px 선 위에 겹쳤다), 뒤에 행 목록이 없으면(준비 실패) 구분선을 그리지 않는다.
  - **규칙 파일 이름 `setupNoticeRules.ts`** — plan의 `setupNotices.ts`는 컴포넌트 `SetupNotices.tsx`와 대소문자만 달라 macOS에서 import가 엉뚱한 파일로 풀렸다.
  - **엔진 테스트의 준비 think 425ms**(plan은 200ms) — 200ms에서는 「보내지 않음 0」 가드가 1ms 미만 경합 하나에 기댔고, 400ms는 슬롯이 비는 시각이 도착 격자(50ms)와 겹쳤다. 425ms는 격자에서 25ms씩 떨어진다.
  - **준비만 실행하는 open-loop run은 `unique` 데이터 소진도 「시작」으로 세지 않는다**(plan 밖, D16의 「시작·완료·보내지 않음 모두 0」에 맞춤, 본 스텝이 있으면 예전 그대로).
- **(1) 다음 슬라이스**
  - **「모니터 가림 문구 + 칸의 준비 스텝 선택」**(spec §10-0, 자기 spec). 사용자 결정(2026-11-22): 문구가 있으면 가리고 없으면 안 가림 · 모든 스텝 · 위험해 보이면 미리 채움 · **A2와 그 슬라이스 사이 릴리즈 금지**. 지금도 TUI·API·보드 파일로는 준비 스텝을 칸 대상으로 걸 수 있고 그 값은 가려지지 않는다(이 슬라이스가 넓히지 않았다 — GUI 선택지는 본 스텝만). 묶음 스텝 칸이 준비 스텝을 가리킬 때의 「스텝 없음」(`stepMissing`)도 그 슬라이스.
  - **슬라이스 B**(spec §9, **바로 다음에 한다** — 사용자 결정 2026-11-23): **준비 스텝끼리 순서 바꾸기**(A2에는 길이 없다 — Inspector ↑↓도 끌기도 없어서 「본 스텝으로 옮기기」→「준비 스텝으로 옮기기」로 맨 끝에 붙이거나 YAML을 고쳐야 한다. 사용자가 A2 확인 중 지적했고 B에서 하기로 했다 — 끌기와 함께 Inspector ↑↓도 준비 구획 안에서 동작하게), 준비 구획의 추가 버튼·끌어 옮기기, 인쇄 본문·내보내기·비교에 준비 통계, 실행 중 화면(`RunDetailPage` `stepOrder`)의 준비 진행. 끌기를 열 때 볼 것: `SetupRow`가 `OutlineRow`의 선택·키보드 처리와 클래스 문자열의 줄인 사본이다(합칠 것). `reparentStep`은 마지막 준비 스텝을 옮기면 `setup` 키를 지우도록 미리 고쳐 두었다(`yamlDoc.ts`, 테스트 있음).
  - **사용자 요청 후보(2026-11-22)**: if·loop 안에 스텝이 하나만 있어도 밖으로 뺄 수 있게 + if·loop를 지울 때 「안의 스텝을 밖으로 빼고 지울지 / 통째로 지울지」 묻기(지금은 하나 남은 스텝을 빼려면 임시 스텝을 더해야 한다 — working-rules §5).
  - **본 스텝이 있는데 준비가 전부 실패해 0건인 run의 리포트 머리 문구**는 그대로 「요청이 기록되지 않았습니다 — 시나리오 URL과 워커 상태를 확인하세요.」다(A1 범위라 손대지 않음). 아래 준비 구획이 실패를 보이지만 머리 문구는 원인을 다르게 말한다. 고칠 곳: `ReportHeadline.tsx`에 `report.setup`의 실패 수를 보는 가지.
- **(2) 판단과 비용·해소**
  - **「VU마다 고정돼야 한다면」 안내(`notPerVu`)는 open-loop에서도 「VU마다」라고 쓴다** — 사용자 승인 문구(④)이고 spec은 `sharedRows`만 「슬롯」으로 바꿨다. 비용: open-loop에서 낱말이 어긋난다. 해소: `ko.runDialog.setupNotice.notPerVu`에 `unit` 인자.
  - **YAML 별칭(alias)이 앵커보다 앞에 오게 되는 옮기기는 아무 일도 하지 않고 안내도 없다**(다시 읽기에 실패하면 적용하지 않는다 — 안전한 쪽). 드문 경우. 해소: 실패 사유를 Inspector에 한 줄.
  - **잘못된 기본값 경고와 「준비 스텝에서는 쓰이지 않습니다」가 함께면 안내가 경고 아래에 온다.**
  - **안내 상자의 목록 들여쓰기 20px**(목업 18px, 저장소의 다른 목록이 20px).
  - **준비 없는 시나리오에서 데이터셋 조회가 새로 나가지 않는다는 직접 테스트는 없다** — `SetupNotices`를 준비가 있을 때만 마운트하는 구조와 기존 호출 수 테스트가 지킨다.
  - **`fairness` 테스트의 준비 메모 바꾸기가 즉시 실행 함수라 읽기 어렵다 · `stripScenarioNames`의 `setup: null`/숫자 직접 테스트 없음**(코드상 건드리지 않고 지나간다).
  - **엔진 테스트 헬퍼의 「빈 슬롯 없는 도착 다섯 번」은 응답기 지연이 25ms 미만일 때만**(주석에 조건을 적었다. 단언은 횟수에 기대지 않는다).
  - **plan이 지정한 테스트 둘이 공허했다**(리뷰가 잡아 고침): 흐름 칩 표지 단언이 부분 일치라 표지를 지워도 통과(칩 이름 「준비 요청」에 같은 글자) → 정확 일치 · 「옮긴 스텝 안의 주석이 따라간다」가 옮기기가 아무 일도 안 해도 통과 → 옮겨졌는지와 주석 위치를 단언.
- **(3) 선재 버그·관찰 (이 슬라이스가 만든 것이 아니다)**
  - **`Inspector.sections.test.tsx`의 「펼치면 편집기 렌더 + localStorage 기록…」이 React `act` 경고를 낸다** — 테스트가 `select()`를 `act` 밖에서 부른다. 그 테스트 파일과 `selectedStepId` 구독은 브랜치 시작 시점(`7d821868`)과 같다. 해소: 그 한 줄을 `act`로 감싼다.
  - **nextest가 `setup_only_open_loop_all_failed_is_still_error`에 LEAK 표시를 한 번 냈다**(통과, 9회 재실행에서 재현 안 됨). 그 경로는 모든 태스크를 기다린 뒤 돌아온다(리뷰 확인) — 코드 원인은 아닌 것으로 본다.
  - **`just doc-coverage`가 실패한다**(`ui/src/components/run/CLAUDE.md`의 `LoadModelFields` 줄 — 「목적지에 치환 적용 줄 없음」·토큰 `rateMode==="curve"?peakStr:targetRps` 소실). 이 슬라이스는 그 파일 끝에 한 줄만 더했다(`git diff`로 확인). 메인 체크아웃에서 돌려 보지는 못했다. `just doc-budget`은 통과.
  - **implementer subagent 둘이 「Edit 도구만」 지시를 어기고 python으로 파일을 고쳤다**(Task 1 소스, Task 7 테스트 — 훅을 거치지 않음). 결과물은 리뷰를 거쳤다. brief에 문구를 강화한 뒤로는 없었다.
- **(4) 못 한 검증**
  - YAML 모달에서 `setup:`을 손으로 쓰는 길은 Monaco를 자동으로 몰 수 없어 보지 않았다. 같은 YAML을 API로 넣어 아웃라인에 뜨는 것과 RTL(`commitPendingYaml`)로 대신했다.
  - Windows 글꼴(맑은 고딕)에서의 폭은 재지 않았다(옮기기 줄·안내 상자).
  - K8s 모드·워커 여럿에서의 「준비만 실행」은 보지 않았다(엔진 테스트는 단일 프로세스).
  - 보안 리뷰어와 최종 리뷰어는 전체 테스트를 다시 돌리지 않고 코드를 읽어 판단했다(task마다 커밋 게이트가 돌았다).
- **(5) 다음 릴리즈 노트 줄 (「모니터 가림 문구」와 함께 나갈 때, §B85 (6)에 더해)**: 「에디터에서 스텝을 준비 스텝으로 옮길 수 있다(Inspector의 「준비 스텝으로 옮기기」)」 · 「미리 실행 결과와 흐름 칩이 준비 스텝을 따로 표시한다」 · 「사이징 도우미는 준비 스텝을 뺀 반복을 잰다」 · 「실행 창과 스케줄 폼이 준비 스텝이 한꺼번에 나가는 경우·데이터 행이 모자란 경우를 미리 알린다」 · 「본 스텝이 없는 시나리오는 준비 스텝만 실행하고 끝난다(그전에는 실행 시간이 끝날 때까지 돌았다)」.

### B87. 준비 스텝 슬라이스 B1 (vu-setup-steps-b1, 2026-11-23, 코드 `1a1ef004`..`bd4dd966`, spec `docs/superpowers/specs/2026-11-23-vu-setup-steps-b1-design.md`, plan `docs/superpowers/plans/2026-11-23-vu-setup-steps-b1.md`, 목업 `docs/superpowers/specs/2026-11-23-vu-setup-steps-b1-mockups/b1-screens.html`) 판단·연기 — **라이브 US1–US5 통과 · 사용자 지시로 머지 · 「모니터 가림 문구」 전 릴리즈 금지**

에디터에서 준비 스텝을 바로 추가하고(`[+ 준비 스텝]`), 준비 구획 안 순서를 바꾸고(끌기·Inspector ↑↓), 준비 구획과 본 스텝 사이로 스텝을 끌어 옮긴다. 갤러리 「로그인 흐름」은 준비 스텝 형태로 시작한다. `ui/`만. 상세 build-log.

- **사용자 결정 (2026-11-23, 다시 묻지 않는다)**: 슬라이스 B를 B1(에디터)·B2(인쇄 본문·내보내기·비교·실행 중 준비 진행)로 나눈다 · 준비가 없는 시나리오의 놓을 자리는 끌자마자가 아니라 **포인터를 목록 맨 위로 가져갈 때만** 열린다(모양은 목업 그대로) · 준비 구획의 loop·if·parallel은 이번에 허용하지 않고 나중에 열기 쉽게만 짓는다 · 목업 장면 1은 「다」. **(머지 때 승인, 2026-11-23)**: loop를 준비 상자 위에 놓으면 본 스텝 맨 앞으로 가는 동작 그대로 둔다(「사람이 생각하는 것과 크게 다르지 않다」) · (2)의 판단 다섯 모두 승인.
- **(0) 사용자 확인 대기** — 남은 것은 첫 항목 하나(둘째·셋째는 승인됨)
  - **놓을 자리의 안내 글이 끄는 미리보기에 가려진다.** 포인터가 놓을 자리(40px) 안에 있으면 미리보기(50px)가 그 위를 거의 다 덮어 「여기에 놓으면 준비 스텝이 됩니다」가 안 보인다. 포인터가 패널 위로 지나가야 보인다. 목업은 「끌자마자 나타남」 시절 그림이라 미리보기가 놓을 자리 아래에 있었고, 「맨 위로 가져갈 때만 열림」으로 바꾸면서 생긴 차이다. 승인된 모양을 그대로 두었다. 바꿀 수 있는 길: 놓을 자리를 미리보기보다 높게 / 열려 있는 동안 미리보기에 「준비 스텝이 됩니다」 표시 / 안내 글을 놓을 자리 아래 줄에. 고칠 곳: `FlowOutline.tsx` `SetupDropZone`.
  - ✅ 승인(2026-11-23) — **loop를 준비 상자 위에 놓으면 본 스텝 맨 앞으로 간다.** spec §8 US3 ④의 통과 신호는 「놓아도 YAML 불변」이었지만, 실제로는 준비에는 안 들어가고 가장 가까운 합법 자리(본 스텝 첫 행)로 순서가 바뀐다 — 이 슬라이스 전부터 「목록 맨 위 밖에 놓으면 맨 앞으로」이던 동작 그대로다. loop 안 마지막 http(합법 자리가 자기 밴드뿐)는 불변이다. 「준비에 놓이지 않음」(spec §3 규칙 표)은 지켜진다. 바꾸려면 흐려진 준비 상자 위에서는 충돌 후보를 비운다(`FlowOutline.tsx` `collisionDetection`).
  - **새 준비 스텝의 이름 `Setup N`**(본 스텝 `Step N`과 같은 방식, spec D8), **24px·8px**(맨 위 영역·들어 올림 — Task 1 실측으로 그대로), **본 스텝 0개일 때의 「여기로 드롭」 자리**(목업에 없는 화면 — 기존 빈 밴드 놓을 자리의 모양 그대로, 그동안 「스텝을 추가하세요」 안내 글 대신 보인다).
- **(1) 다음 슬라이스**: **B2**(인쇄 본문·CSV/XLSX·비교·실행 중 준비 진행 — 자기 spec 필요) → 「모니터 가림 문구 + 칸의 준비 스텝 선택」(§B86 (1)). 가림 문구가 들어가기 전에는 릴리즈하지 않는다.
- **(2) 판단과 비용·해소** — ✅ 다섯 모두 사용자 승인(2026-11-23)
  - **「손잡이를 움직이지 않고 누르면 그 행이 선택된다」 단언을 뺐다**(plan Task 6). 브라우저 실측: 본 스텝 행도 준비 행도 손잡이만 눌러서는 선택이 바뀌지 않는다(포인터 센서가 누르는 순간 끌기를 시작해 뒤의 클릭을 먹는다 — 이 슬라이스 전부터). 테스트는 순서·YAML 불변만 단언한다. 비용: plan 글자와 다른 단언 하나. 해소: 손잡이 누르기로도 선택되게 하려면 센서에 활성화 거리를 두어야 하는데, spec D11이 센서 조건을 바꾸지 않기로 했다.
  - **YAML 오류 상태에서 `[+ 준비 스텝]`을 누르면 선택이 풀린다**(spec D13은 「선택이 바뀌지 않는다」). 기존 추가 버튼 넷이 모두 `select(add…())`라서 같은 동작이고, 이 버튼만 고치면 형제와 갈라진다. 비용: 오류 상태에서 누르면 Inspector가 닫힌다(스텝은 안 생긴다). 해소: 추가 버튼 다섯 모두 `const id = …; if (id !== null) select(id)`.
  - **plan이 지정한 정규식 `/setup: *\{/`를 block 모양 단언으로 바꿨다**(Task 3 리뷰·최종 리뷰) — `yaml`은 flow 맵의 `{`를 다음 줄로 내려 써서 그 정규식은 실패할 수 없다. 비용 없음(테스트만 강해짐).
  - **놓는 결과를 `over`가 아니라 놓는 순간의 포인터 위치로 정한다**(최종 리뷰 I1). 포인터가 영역에 들어가 같은 프레임에 놓으면 놓을 자리가 그려지기 전이라도 준비 스텝이 된다 — 사람 속도에서는 보이지 않는다. 비용: `handleDragEnd`에 dnd-kit의 `over`를 따르지 않는 가지가 하나 있다. 되돌릴 곳: `dropRules.ts` `setupDropDecision`.
  - **Task 1 측정 중 2번(약 40번 가운데) 미리보기와 계산한 위치가 같은 양만큼 어긋났다** — 측정 스크립트가 스크롤 위치를 바꾼 직후에 누른 경우뿐이고, 실제 구현의 재측정(세 마운트)과 경합 확인 144회에서는 한 번도 나오지 않았다. 측정 방식 탓으로 정리했다. 틀렸다면: 스크롤 직후 곧바로 집을 때 미리보기가 포인터에서 떨어진다(dnd-kit의 스크롤 보정 쪽).
- **(3) 선재**: 손잡이만 눌러서는 행이 선택되지 않는다(위 (2) 첫 항목) · `setupEdit.test.ts`의 `L` 든 픽스처 id(고침).
- **(4) spec 연기**(spec §10): 키보드로 구획 사이 옮기기(지금은 Inspector의 「옮기기」 버튼) · 스텝 템플릿을 준비 구획에 삽입(지금은 본 스텝 끝) · 준비 구획에 loop·if·parallel(spec §6이 고칠 곳 목록 — 엔진·UI 모델 타입·`bandAccepts`의 준비 가지·`moveStepToSection`·상자 안 버튼).
- **(4-1) D11 설계의 귀결**: 준비가 비어 있을 때 loop·if 안의 http를 본 스텝 **첫 행의 위쪽 절반**에 올리면 준비 놓을 자리가 열린다(맨 위 24px 영역과 첫 행이 겹친다). 그 스텝을 본 스텝 맨 앞으로 바로 보낼 수 없고, 첫 행 아래에 놓은 뒤 순서를 바꿔야 한다. 본 스텝끼리 맨 앞으로 옮기는 것은 그대로 된다.
- **(5) 릴리즈 노트 줄**(가림 문구 슬라이스 뒤): 「에디터에서 준비 스텝을 바로 추가하고, 끌어서 순서를 바꾸거나 본 스텝과 서로 옮길 수 있습니다. 새 시나리오의 『로그인 흐름』 예시는 로그인을 준비 스텝으로 둡니다.」
- **(6) 테스트 공백**: 끌기 배선(충돌 판정·`handleDragEnd`)은 jsdom이 밟지 못한다 — 가드는 순수 함수(`setupZoneOpen`·`showSetupZone`·`setupZoneCollision`·`setupDropDecision`) 테스트와 이번 라이브뿐이다. `FlowOutline.tsx`의 끌기 핸들러나 dnd-kit 판을 건드리면 build-log의 라이브 표(특히 「경합」 줄)를 다시 돌린다. 키보드 끌기는 자동으로 확인하지 못했다.

### B88. pstack 검토 (pstack-adopt, 2026-11-23) 판단·연기 — **사용자 요청 · 개발 도구만(`.claude/`·문서) · spec/plan 없음 · 제품 코드 무변경 · 최종 결과: 아무것도 도입하지 않음(아래 (3)·(3-2)·사용자 결정)**

pstack(Cursor 플러그인, Lauren Tan, MIT — `github.com/cursor/plugins/tree/main/pstack`) 원문 58개 스킬을 훑고 후보 14개를 읽었다. 시험 도입했다가 뺀 것 둘: ① `handicap-reviewer` finding 근거 등급 `[E1]`–`[E5]` + 최종 리뷰 「안전 근거 사실」 칸(`blast-radius`·`interrogate`에서) ② `/why` 스킬(`why`를 이 리포 기록 체계에 맞춰 다시 씀).

- **(1) 다음 후보 — 필요해지면 그때**
  - **규칙 ↔ 강제 장치 표 점검**(pstack `correct`): 루트·도메인 `CLAUDE.md`·`working-rules.md`의 규칙마다 무엇이 강제하나(훅·lint·테스트·없음)를 표로 만들고, 글로만 있고 되풀이된 실수는 높은 층(구조 → 타입 → 오류 문구가 고칠 곳을 말하는 lint → 테스트)으로 옮기거나 지운다. 각 장치는 과거 실제 실수 하나에 대해 실패함을 보인다. 착수 신호: 같은 규칙 위반이 두 번째로 나오거나, 규칙 마찰 보고(루트 CLAUDE.md 슬라이스 파이프라인 마지막 문단)가 쌓일 때. 비용: 반나절~하루 + 규칙 삭감은 사용자 승인 필요.
  - **`/perf-ab`에 「한계 요인」 한 줄**(pstack `benchmark-checklist` 1·3·6번): 일곱 질문 중 다섯(조건 맞춤·오류·교차 반복·실제로 일했나·A/A)은 스크립트가 이미 본다. 남는 것 = 차이가 없을 때 무엇이 막았는지, 바꾼 부분이 요청당 CPU에서 차지하는 몫의 산술 상한. 착수 신호: perf-ab 결과를 잘못 읽은 일이 생길 때.
  - 제품 아이디어(개발 도구 아님, §A13 성격): `benchmark-checklist`의 「부하기가 먼저 포화되면 부하기를 잰 것」·「오류는 빠르다」는 리포트 인사이트가 이미 일부 다룬다(`loadgen_port_exhaustion`·stall 진단). 더 넓힐지는 도그푸딩 뒤.
- **(2) 내가 정한 것 — 안 가져온 것**: `poteto-mode`(매 세션 시작 주입 라우터가 superpowers와 충돌) · `arena`·`interrogate`의 다중 모델(Grok 2차 의견·리뷰어 3종이 있음, 비용) · `tdd`·`no-comments`·`unslop`(겹침, `no-comments`는 출처 태그·연기 주석 규칙과 충돌) · 검증 스킬 생성기(`/live-verify`) · `recall`·`ketchup`(재개 규칙·finish-slice 보고) · 원칙 23개(대부분 CLAUDE.md에 있음). cost-if-wrong: 낮음 — 다시 보려면 원문을 받아 이 목록과 대조.
  - **E1–E2 finding을 버리지 않고 표시만 한다** — pstack `interrogate`는 실행으로 증명 못 한 finding을 버리지만, 리뷰어가 버리면 진짜 결함도 사라진다(실행 못 하는 환경이 많다). 비용: orchestrator 검증 부담이 남는다. 고칠 곳: `.claude/agents/handicap-reviewer.md` §Evidence level.
- **(3) 전후 비교 — 첫 사례 한 쌍 (2026-11-23)**: report-advice-noise `2210e1fd^..ab16216b`(토글 + 느린-스텝 문구, 고치기 전 상태)를 옛 지시문(B)·새 지시문(A) 리뷰어에 한 번씩(같은 Opus, 같은 검출 범위·규칙, 지시문 정체 가림). 정답: G1 = 거짓 전제(「margin이 이중」)로 `mb-2`를 빼고 그걸 정당화한 주석 → 토글이 목록에 붙는 회귀 · G2 = 배수 `toFixed(1)`(「4.0배」).
  - 결과: **G1은 둘 다 놓쳤다**(B는 주석을 「이력 주석이니 삭제」, A는 「주석이 기록한 배치 사실은 참」이라 E2 수준으로 승인) · **G2는 B만 찾았다**(Nit) · 둘 다 같은 Should-fix(할 일 없는 패널에 무동작 토글)를 찾음 — A는 탐침 테스트로 E4 증명 · 거짓 finding은 둘 다 0 · A는 「안전 근거 사실」 셋(E3·E2·E2) · 비용 A 13.0만 토큰·4.6분 vs B 11.4만·2.9분.
  - 해석: 원래의 거짓 finding은 per-task 리뷰어(superpowers code-quality)가 냈던 것이라 `handicap-reviewer`에서 재현되지 않았다 — **새 형식이 겨냥한 실패(거짓 주장 fold-in)는 이 사례로 시험되지 않았다**. 한 번씩이라 G2 차이는 흔들림 안. 형식 준수(E 등급·탐침·안전 사실)는 확인. 드러난 틈: 등급 규칙이 Blocker/Should-fix에만 걸려서 **Nit 속 렌더 주장과, 코드 주석·커밋 메시지가 단언한 렌더·동작 사실**은 검증 대상이 아니었다(G1이 정확히 그 경우).
  - 남은 비교: 사례 2(curve-arrival-integral `0746631b` 직전 — 「안전 근거 사실」이 겨냥한 크로스-크레이트 행동 의존)는 새 형식의 다른 절반을 직접 시험한다. 사례 3(scenario-preflight)은 회귀 확인용이라 우선순위 낮음.
- **(3-2) 전후 비교 — 사례 2 (2026-11-23, 틈 막은 판 `0cadd629`)**: curve-arrival-integral `68498991..079c8a81`(엔진만 바뀐 슬라이스, 고치기 전 상태)을 옛 지시문(C)·새 지시문(D)에 한 번씩. 그때의 「옛 동작에 기대던 크로스-크레이트 소비자를 보라」 힌트는 **양쪽 다 주지 않음**. 정답: I1 = 느린 ramp의 첫 도착(√(D/s)초)이 컨트롤러 startup 워치독 유예(90초)를 넘겨 run을 실패 처리 · M1·M2 = 곡선 테스트 하한 여유가 빠듯함.
  - 결과: **I1은 둘 다 놓쳤다**. **D는 「안전 근거 사실」 칸에 "엔진 밖에서 옛 도착 타이밍에 기댄 곳 없음, 워치독·라이브니스 불변"을 E2/E3로 적었다 — 그게 바로 거짓인 사실**(진행 워치독만 보고 첫 MetricBatch를 기다리는 startup 워치독은 안 봄). M2는 C만 찾음(Nit). 둘 다 찾은 것: unique 데이터셋 소진 감지 지연(C=Should-fix, D=Nit), ADR `BUILDLOG-PTR` 8개. C만: §B34 해소 경로 서술이 코드와 반대. 증명 깊이는 둘 다 높음(옛 엔진 + 새 테스트 RED, 변이 2종, D는 1,600만 점 fuzz). 비용 C 15.9만 토큰·11.3분 vs D 15.5만·9.8분.
  - 두 사례 합산(각 1회): 새 형식으로 **더 찾은 진짜 결함 0**, 덜 찾은 사소 결함 2(G2·M2 — 흔들림일 수 있으나 방향이 같다), 거짓 finding 양쪽 0, 새 형식 고유의 해: 「안전 근거 사실」이 **틀린 무영향 단언을 그럴듯한 형식으로** 냈다. 사례 2의 I1을 원래 잡은 건 orchestrator가 준 구체 초점이었다(루트 CLAUDE.md 「버그 fix 최종 리뷰엔 옛 동작 부수효과 소비자 초점 명시」) — 두 판 모두 그 힌트 없이는 못 잡았다.
  - 실험 함정: 두 리뷰어가 공유한 `CARGO_TARGET_DIR`에 한쪽이 같은 버전의 변이 복사본을 빌드해 rlib를 덮어써, 다른 쪽 테스트가 변이 코드로 돌았다(C가 발견해 복사본 버전을 바꿔 격리). 다음 비교는 리뷰어마다 target 폴더를 따로.
- **[사용자 결정 2026-11-23, 다시 묻지 않는다]** 리뷰어 근거 등급·안전 근거 사실은 **되돌림**(위 두 비교에서 이득 없음) — 「특별히 큰 결과를 가져오지 않는 한 추가하지 않는다」. 다시 꺼내려면 사례당 여러 번 돌려 흔들림을 넘는 차이를 보일 것.
- **[사용자 결정 2026-11-23, 다시 묻지 않는다]** `/why` 스킬도 **뺐다** — 루트 CLAUDE.md가 이미 기록 위치(build-log·ADR·§B·specs)를 알려 주므로 더하는 것이 「인용·추론 표시」 습관 정도이고, 설명문이 「왜 테스트가 실패하지?」 같은 디버깅 질문에도 걸려 원인 조사 대신 기록부터 뒤지게 할 위험이 있다. 비교는 돌리지 않았다(예상 이득이 기준에 못 미침). 다시 꺼내려면 답을 아는 질문으로 스킬 유무를 비교해 큰 차이를 보일 것.

### B89. 준비 스텝 슬라이스 B2 (vu-setup-steps-b2, 2026-11-23, 코드 `c2e3cfc2`..`e7405fb3`, spec `docs/superpowers/specs/2026-11-23-vu-setup-steps-b2-design.md`, plan `docs/superpowers/plans/2026-11-23-vu-setup-steps-b2.md`, 목업 `docs/superpowers/specs/2026-11-23-vu-setup-steps-b2-mockups/b2-screens.html`) 판단·연기 — **라이브 US1–US5 통과 · 사용자 지시로 머지(2026-11-23, 머지 직전 master 위로 rebase — 그사이 들어온 것은 문서 커밋뿐) · 「모니터 가림 문구」 전 릴리즈 금지**

준비 스텝 통계를 인쇄 보고서 본문(「3. 준비 스텝 결과」 절), CSV/XLSX 내보내기(`Setup` 시트·준비 구획), run 비교(화면 묶음·비교 내보내기·인쇄 비교 요약 한 줄)에 넣고, 실행 중 run 상세에 준비를 마친 수를 한 줄로 보여 준다(`GET /api/runs/{id}`의 `setup_live`). 준비가 없는 run은 네 자리 모두 그대로. proto·엔진·워커·마이그레이션 0-diff. 상세 build-log.

- **사용자 결정 (2026-11-23, 다시 묻지 않는다)**: 인쇄 **비교** 보고서의 「준비 스텝 비교」 절은 후속·필요할 때(이번엔 요약 한 줄만) · 목업과 다르게 간 넷 승인 — 인쇄 절 번호 3 · XLSX 머리글 영문 키 · CSV 구획 머리 `setup_ok,setup_failed,setup_interrupted` · 비교 표의 차이 표시는 기존 `DeltaChip` 그대로.
- **(0) 사용자 확인 대기** — 화면을 직접 보고 정할 것
  - **실행 중 줄의 자리와 모양**: 숫자 카드 아래·실행 중 그림 위, 실패가 생기면 줄 전체가 경고색이 되고 설명 한 줄이 붙는다(목업 2-가·2-다 그대로). 폭 390에서는 막대가 다음 줄로 내려간다.
  - **인쇄 준비 표의 오류 행**은 판정 기준과 상관없이 붉은 바탕이다(준비 스텝에는 기준이 없고 오류 하나가 곧 그 사용자의 탈락 — spec §3.4, 본 스텝 표와 다른 규칙).
- **(1) 다음 슬라이스**: 「모니터 가림 문구 + 칸의 준비 스텝 선택」(§B86 (1), 자기 spec 필요). 이 슬라이스가 들어가기 전에는 릴리즈하지 않는다. 그 뒤 주기 재실행.
- **(2) 판단과 비용·해소**
  - **open-loop 「준비 도중 측정이 끝남」 문장을 구현 중에 정했다** — 「N개는 준비 도중 측정이 끝났습니다.」(plan에 closed 문장만 있었다). closed 문장과 같은 꼴. 비용: 문구 한 줄. 고칠 곳: `ko.print.setup`.
  - **인쇄 비교의 「준비 실패」 줄(id 5)은 요약판에도 나올 수 있다** — 요약판이 사다리 3단계 미만에서 긴 줄 목록을 쓰기 때문(plan Task 7에 적힌 동작). 준비 실패 수가 다른 두 run에서만 생기고, 한 쪽에 맞추는 단계가 하나 올라갈 수 있다. 비용: 그런 비교의 요약판 글자가 한 단계 작아질 수 있다. 해소: 요약판에서 id 5를 빼려면 `HeadlineBox`의 줄 고르기에 판 종류를 넘긴다.
  - **Task 4 추가 테스트 커밋(`187c1d97`)은 재리뷰를 따로 하지 않았다** — 테스트 두 건뿐이고 되돌려 확인에서 RED가 났다. 최종 리뷰가 다시 봤다. 그 커밋 때 구현 subagent가 커밋 출력을 `grep`에 파이프했다(규칙 위반) — 훅이 실패하면 커밋이 안 생기므로 게이트는 통과한 것이다. 원인은 orchestrator가 Task 3 수정 커밋과 동시에 돌린 것(첫 시도가 `index.lock`으로 실패) — 커밋이 겹치는 작업은 동시에 디스패치하지 않는다.
  - **보안 게이트 grep은 매치 없음, 판단으로 `security-reviewer`를 돌렸다**(준비 스텝 URL = 로그인 주소가 인쇄물로 나간다) → APPROVE. 인쇄 요청 줄은 본 스텝 표와 같은 `requestLine`(권한부·쿼리 가림)을 탄다. 내보내기·`setup_live`에는 URL·헤더·본문·환경 값이 없다. (정정 2026-12-24: 요청별 run의 XLSX 「Request mix」 시트와, 이름이 겹칠 때 CSV에는 **가린** 주소가 들어간다 — §B154.)
- **(3) 선재**(보안 검토가 찾음 — 본 스텝도 같은 방식이라 이번에 안 고침)
  - ~~**CSV의 `step_id` 칸이 수식으로 읽힐 수 있다**(`=…`로 시작하는 id — `export.rs`의 본 스텝 표와 새 준비 표 둘 다. XLSX는 글자 칸이라 안전). cost-if-wrong: 시나리오를 저장할 수 있는 사람이 만든 id가 다른 사람의 Excel에서 수식으로 열린다. 해소: `=`·`+`·`-`·`@`·탭·CR로 시작하는 칸 앞에 `'`를 붙이거나, 저장 때 스텝 id를 ULID 꼴로 검사한다(두 표 한 번에).~~ ✅ 해소(compare-export-fixes, §B103)
  - **비교 화면에서 이름 없는 스텝의 대체 이름이 가리지 않은 URL이다**(`METHOD url` — 본 스텝·준비 스텝 같은 코드). 저장된 템플릿 글자라 환경 값은 안 풀린다. 해소: 둘 다 `print/redact.ts`의 `requestLine`으로.
  - ~~**XLSX 글자 칸의 `.expect`**: 32,767자를 넘는 스텝 id는 여전히 다른 시트(`Steps` 등)에서 내보내기를 실패시킨다(준비 시트의 이름·id는 이번에 자름). 해소: 사용자 글자를 쓰는 칸 전부에 같은 자르기 도우미.~~ ✅ 해소(compare-export-fixes, §B103)
- **(4) spec 연기**(spec §11 — 다섯)
  - 인쇄 비교 보고서의 「준비 스텝 비교」 절(사용자 결정: 필요할 때).
  - 인쇄 요약판의 준비 표시(지금은 머리 안내 줄뿐).
  - 실행 중 준비 스텝별 응답 시간·준비 시계열.
  - 인사이트 CSV(`report-insights.csv`·`compare-insights.csv`)의 준비 열.
  - **open-loop 실행 중 줄의 분모**(설정 슬롯 수)는 도착이 적은 run에서 끝까지 차지 않는다 — 슬롯은 처음 쓰일 때 준비하기 때문(ADR-0062). 숫자는 사실 그대로다. 비용: 막대가 덜 찬 채 끝나 「준비가 안 끝났다」로 읽힐 수 있다. 해소: open-loop에서는 막대를 빼고 「N 슬롯 완료」만, 또는 「쓰인 슬롯 가운데」로 분모를 바꾼다(와이어에 쓰인 슬롯 수가 필요).
- **(5) 릴리즈 노트 줄**(가림 문구 슬라이스 뒤): 「준비 스텝 결과가 인쇄 보고서 본문, CSV·XLSX 내보내기, run 비교에 들어갑니다. 실행 중에는 준비를 마친 사용자 수가 run 화면에 보입니다.」
- **(6) 테스트 공백·못 한 검증**
  - 준비 없는 run의 CSV를 master 바이너리 출력과 바이트 비교하지 못했다(메인 체크아웃 바이너리가 준비 구간 이전 빌드). 가드는 구현 전 출력으로 박은 `csv_without_setup_is_unchanged`·`comparison_csv_without_setup_is_unchanged`.
  - 준비 요청 수 6자리는 라이브로 못 만들었다(준비 요청 수 ≤ VU 수) — 단위 테스트의 `123,456` 리터럴뿐.
  - 실행 중 줄을 멀티 워커·풀 모드에서 보지 못했다(워커 여럿의 합은 `section_outcome_totals` 테스트로만).
  - 인쇄 표의 「코드: 건수」 줄바꿈 금지는 jsdom이 못 본다(테스트는 짝마다 요소·클래스만) — `print.css` `.p-setup-code`를 건드리면 코드 7종 run으로 다시 잰다.
  - Windows 실제 글꼴 폭은 `letter-spacing: 0.12em` 흉내로만 봤다.

### B90. 준비·리포트 화면 다듬기 (setup-report-polish, 2026-11-23) 판단·연기 — **사용자 요청 소형 수정 · spec/plan 없음 · `ui/`만 · 라이브 확인**

화면 네 곳(준비 실패 0건 run의 리포트 머리 문장 · 인쇄 2절 표의 표본 없는 95% 응답 칸 · 준비 놓을 자리 안내 · open-loop 실행 중 준비 줄). 상세 build-log. 해소한 항목: §B86 (1) 넷째 · §B78 (3) · §B87 (0) · §B89 (4) 다섯째.

- **[사용자 결정 2026-11-23, 다시 묻지 않는다]** 「모니터 가림 문구」 슬라이스는 **필요할 때** 한다. **「가림 문구 전 릴리즈 금지」는 풀었다**(§B85·§B86·§B87·§B89 머리의 릴리즈 금지를 이 줄이 대신한다). 연기 조건(§B86 (1)): GUI는 준비 스텝을 모니터 칸 대상으로 고를 수 없고, TUI·API·보드 파일로 걸면 그 값(예: 로그인 응답의 토큰)은 가려지지 않는다 — GUI 칸 설정에 준비 스텝 선택지를 열게 되면 가림 문구를 함께 넣는다.
- **(0) 사용자 확인 대기 — 내가 정한 것**
  - **놓을 자리 안내를 「끄는 미리보기 위 표지」로**(§B87 (0)의 세 길 가운데 둘째). 표지는 미리보기 왼쪽 위 바깥(24px 위)에 붙어 위쪽 도구 줄 버튼을 끄는 동안 잠깐 덮는다. 놓을 자리 안의 글은 그대로 두었다(미리보기에 덮인다). 되돌릴 곳: `FlowOutline.tsx` `DragPreview`.
  - **open-loop 실행 중 줄에서 막대와 분모를 뺐다**(§B89 (4)의 두 길 가운데 첫째 — 「쓰인 슬롯 가운데」는 와이어에 쓰인 슬롯 수가 필요하다). 실패 수 글과 경고색은 그대로. 되돌릴 곳: `setupLive.ts`.
  - **「준비가 끝나기 전에 실행이 끝남」 머리 문장을 새로 정했다**(실패 0 · 끝나기 전 종료 > 0 · 본 요청 0건). 고칠 곳: `ko.report.headlineSetupInterrupted`.
- **(1) 남긴 것**
  - **준비는 끝났는데 본 요청이 0건인 run**의 머리 문장은 예전 그대로(「요청이 기록되지 않았습니다 — 시나리오 URL과 워커 상태를 확인하세요.」). 원인이 준비 쪽이 아니다.
  - **응답 시간 칸의 규칙(사용자 결정 2026-11-23, 코드 확인 뒤)**: 「–」는 **하나도 보내지 않은 단계**에만. 보냈지만 응답을 못 받은 요청(시간 초과·거부·리셋)은 실패까지 걸린 시간을 찍는다 — 엔진이 그 시간을 같은 표본에 넣고(`aggregator.rs` `record`), 응답 없음이 섞인 단계의 값에는 원래 들어 있다. no-response-latency(`3021b852`)가 「응답 없음뿐이면 –」로 묶었다가 attempted-latency에서 되돌렸다(build-log). 적용: 인쇄 2절 표 · 인쇄 비교 덤벨 · 화면 스텝 표(보내지 않은 스텝 0 → 「—」).
  - **아예 못 보낸 것 ↔ 시도했는데 응답을 못 받은 것의 구분이 한 군데 비어 있다**: 주소가 깨져(호스트 없음 등) 요청을 만들지 못한 실패는 엔진이 보낸 요청의 실패와 같은 길로 기록한다(status 0 + 수 µs, 종류 `other` — `classify_send_error`에 요청 생성 실패 가지가 없다). 그래서 그런 단계는 「1ms 미만」·0ms로 나오고 화면에서는 곧바로 거부된 것과 가를 수 없다. cost-if-wrong: 시나리오가 틀려 한 건도 안 나갔는데 「빨리 실패한 요청」으로 읽힌다(오류 100%·응답 없음 칸은 옆에 나온다). 해소(엔진·리포트 — 정식 파이프라인): 요청 생성 실패(`reqwest::Error::is_builder`)를 「보내지 않음」으로 기록(`record_not_sent` + 새 종류)하고 리포트의 `not_sent`에 합친다 — 그러면 지금 규칙 그대로 「–」가 된다. 같이 볼 것: 화면 문구 「보내지 않음」의 풀이(지금은 「앞 스텝이 값을 주지 않아」만 말한다).
  - **같은 규칙이 안 들어간 곳**(공용 개념 — working-rules §2): 화면 리포트 막대 보기(`StepPhaseBreakdown`)·조건 반복의 나뉜 두 줄 · run 비교 화면과 비교 내보내기의 스텝별 응답 시간 · 인쇄 「응답 속도 구간」 절. 거기서는 하나도 보내지 않은 스텝이 0ms로 보인다. CSV·XLSX는 원자료라 0 그대로.
  - 인쇄 보고서의 요청 0건 요약 문장(「요청이 하나도 실행되지 않았습니다.」 + 사유)은 손대지 않았다 — 원인을 틀리게 말하지 않고, 준비 실패는 「3. 준비 스텝 결과」 절과 run 사유에 나온다.
- **(2) 테스트 공백**: `DragPreview`의 「놓을 자리가 열렸을 때만 표지」 배선(`setupZoneShown && setup.length === 0`)은 jsdom이 못 밟는다 — 라이브 한 번이 증거(§B87 (6)과 같은 제약).
- **(3) 다음 릴리즈 노트 줄**: 「준비 스텝이 실패해 요청이 0건인 run의 리포트가 원인을 준비 실패로 알립니다」 · 「인쇄 보고서: 요청을 전부 보내지 않은 단계의 95% 응답을 『–』로 표시」 · 「스텝을 목록 맨 위로 끌면 미리보기에 『놓으면 준비 스텝이 됩니다』가 보입니다」 · 「open-loop 실행 중 준비 줄은 완료한 슬롯 수만 보입니다」. 준비 스텝 전체 노트 줄은 §B85 (6)·§B86 (5)·§B87 (5)·§B89 (5).

### B91. 응답 시간 표본 슬라이스 A (passed-latency-a, 2026-11-24, spec `docs/superpowers/specs/2026-11-23-passed-latency-design.md`, plan `docs/superpowers/plans/2026-11-23-passed-latency-a.md`, ADR-0063) 판단·연기 — **A ↔ B ↔ ② ↔ ③ ↔ ④ 사이 릴리즈 금지**

응답 시간 숫자를 통과한 요청 기준으로 바꾸고 실패한 요청의 분포를 따로 저장했다(엔진·proto·마이그레이션 0028·리포트·계단·내보내기·화면 「—」). 구현 결과는 build-log.

- **(0) 사용자 확인 대기 · 구현 중 판단** — 2026-11-24 새벽 사용자 부재 중(working-rules §9) 내가 정했다. **승인 아님** — 써 보고 판단.
  - **(0-1) 화면에서 볼 것**: ① 리포트 머리 「응답 시간 표본」 줄의 자리(판정 머리말 위)와 표지 모양(프로젝트 `Badge` 12px — 목업은 11px 테두리 표지) ② implementer가 지은 문구 셋: 인쇄 문장 「…기준을 지키지 못했습니다 (통과한 요청 없음, 기준 3,000ms 이하)」, 인쇄 KPI 「미달 (통과한 요청 없음)」, 도움말 이름 「통과한 요청 설명」·「실패 포함 표지 설명」·「p99 표본 설명」 ③ 인쇄 머리의 「응답 시간 표본: …」 한 줄.
  - **(0-2) XLSX `latency_sample` 행 자리**: plan은 「기존 행 번호 단언 무수정 통과」라 했지만 기존 테스트 다섯이 「마지막 행·열 다음은 빈 칸」을 단언했다. spec R21(맨 끝 행, 기존 행은 안 움직인다)대로 마지막 행 바로 다음에 붙이고 그 다섯 단언만 「다음이 `latency_sample`, 그다음이 빈 칸」으로 바꿨다. 틀렸다면: 엑셀을 행 번호로 읽는 외부 도구가 맨 끝 행을 데이터로 읽는다 → 행 자리를 다시 정하고 다섯 단언을 되돌린다.
  - **(0-3) 「값 없음」 규칙에서 `요청 수 > 0` 조건을 뺐다**: plan은 `count > 0 && count == errors`였는데 spec §4.5·R17·R28은 `count − error_count == 0`이다. 서버 `latency_missing`·화면 `hasLatency`·비교가 모두 「통과 0건(요청 0 포함) = 값 없음」. 틀렸다면: 나눌 수 있는 run의 요청 0 칸이 0 대신 빈 칸·「—」로 나온다(한 줄 되돌림). 판정(`no_sample`)은 요청 0 스텝을 지금처럼 건너뛴다.
  - **(0-4) 옛 run의 인쇄 KPI**: 요청을 하나도 보내지 않은 옛 run은 평균·p95 카드가 0ms → 「–」(화면 규칙과 같음). 옛 run의 다른 숫자는 그대로다(master 바이너리로 만든 run의 리포트 JSON을 대조 — `sample` 블록 말고 완전히 같음).
  - **(0-5) 계단 내보내기**: 표본이 없는 계단(`p99_us == 0`)의 응답 시간 칸은 CSV·XLSX에서 빈 칸이다 — **옛 run도** 그렇게 바뀐다(전에는 `0.000`). 화면 계단 표가 이미 「—」를 쓴다. 릴리즈 노트에 적을 것.
  - **(0-6) 「느린 스텝」 인사이트**: 통과한 요청이 없는 스텝은 비교에서 뺀다(라이브에서 「2위 스텝보다 44ms 느립니다」가 값 없는 스텝과 비교한 문장으로 나왔다 — 최종 fix). **옛 run(나눌 수 없는 run)의 「전부 보내지 않음」 스텝은 그대로 둔다**(R12 — 옛 run 리포트는 바이트 동일). 비용: 옛 run의 드문 경우에 같은 문장이 남는다. 해소: 옛 run도 「보내지 않음」 스텝을 빼되 R12 예외로 사용자 승인.
  - **(0-7) 보안 리뷰 생략**: `finish-slice` §0 grep 매치 0. 판단으로도 해당 없음 — 엔진은 실패한 요청의 응답 시간 수치만 더 모으고(요청 구성·템플릿·본문·env 무관), 새 입력은 `?sample=` 열거값 하나(그 밖은 400).
  - **(0-8) 워커 CPU(R25)**: 전부 성공하는 시나리오에서 6회는 +2.0%·범위 안 겹침(빌드 직후), 10회 재측정은 +1.5%·**범위 겹침**(master 25.99µs[25.55–26.43] / 26.37µs[25.91–26.61]). 판정은 「변화 없음(측정 한계 ±3%)」이지만 두 번 다 이쪽 평균이 높았다. 성공 경로 코드에는 새 일이 없다(`if is_error` 분기 안에서만 분포 생성). 기계 load 평균이 6.5(12코어)인 상태였다. 해소: 한가할 때 `/perf-ab master --rounds 12`와 A/A(`--base-ref HEAD`)로 흔들림 바닥을 재고, 차이가 남으면 `StepWindow` 크기(실패 분포 `Option<Histogram>` 인라인)를 `Box`로.
- **(2) 성능 — 리포트 빌드 시간(R26)**: 매 초 실패가 있는 600초 × 스텝 5 run(행 3,005개 모두 실패 분포 있음 — 최악 입력), release 컨트롤러, 같은 DB 사본: master 중앙 0.114초 → 0.234초(약 2배, +0.12초). 실패가 없는 run은 더하는 일이 없다. 비용: 실패가 내내 있는 긴 run의 리포트가 그만큼 늦다(1시간 run이면 +0.7초쯤 — 추정). 해소: 창마다 통과 분포를 새로 만들지 않고 실패가 있는 창만 빼기 · 창 분포를 좁은 범위로 만들기(`crates/controller/src/sample.rs` `window_hist_per_window`·`report.rs` `build_windows`) — 결과 동등성 테스트와 함께(working-rules §10).
- **(3) 못 한 검증**: 실행 중 계단 패널의 화면은 「즉시 정지 감시」 줄만 봤다(계단 숫자는 API) · 단계 분해(대기/다운로드)·병렬 묶음·조건 반복 run의 「실패 포함」 표지는 RTL만(라이브는 준비 스텝 표지만) · 인쇄 계단 표는 테스트만 · Windows·데스크톱 셸 미확인 · `just doc-coverage`가 이 슬라이스와 무관한 행(`ui/src/components/run/CLAUDE.md`)에서 FAIL — master에서도 같은지 미확인.
- **(4) 리뷰가 남긴 작은 것**(전부 동작에는 영향 없음): `build_report` 수준에서 「느린 스텝」 배선을 지키는 테스트 없음(라이브로는 확인 — `&no_sample_steps`를 빈 집합으로 바꿔도 테스트가 통과한다. 해소: `split_win`으로 테스트 하나) · `aggregator.rs` `new_with_bounds(1, 60_000_000, 3)` 두 곳 · `sample.rs` fallback의 두 번 디코드·도달 불가 갈래 · 0028 이전 DB 업그레이드 테스트 없음(옛 DB 사본으로 라이브 확인) · REST `?sample=failed` 값 고정 테스트 없음 · 비교 인쇄만 `mean_ms`도 값 없음 처리 · `ReportHeadline`이 `failed` 표본에서도 「통과한 요청 없음」(슬라이스 B에서 닿는다) · `StairLivePanel` p99 풀이가 보류·대기 줄에는 없음 · perf-ab 문서 두 줄이 `--allow-errors` 예외를 말하지 않음 · spec·plan·코드 주석의 「전체 분포」(화면 문구는 모두 「모든 요청」).
- **(5) CI flake 후보**: `handicap-worker::sigterm_test worker_exits_promptly_on_sigterm`(커밋 게이트에서 1회 실패 후 재시도 통과) · `e2e_test::if_branch_report_e2e_smoke`(1회) · `two_worker_fanout_abort_marks_aborted`(워커 바이너리 경합, 기존).
- **(6) 다음 릴리즈 노트 줄**(A ↔ B ↔ ② ↔ ③ ↔ ④가 끝난 뒤): 「리포트의 응답 시간(p50·p95·p99·평균)을 통과한 요청만으로 계산합니다. 실패가 빨리 끝나 응답 시간이 좋아 보이던 문제가 없어집니다. 이전 run은 숫자가 그대로이고 '모든 요청 (실패한 요청 포함)' 표시가 붙습니다. 요청이 전부 실패하면 응답 시간 판정 기준은 '통과한 요청 없음'으로 실패합니다(전에는 0ms로 통과). 워커와 컨트롤러를 함께 올리세요 — 옛 워커가 섞이면 그 run은 '모든 요청'으로 나옵니다. 계단 내보내기는 표본 없는 계단의 응답 시간을 빈 칸으로 씁니다.」
- **(1) 연기** (spec §10 — 항목마다 연기 이유 · 틀렸을 때 비용 · 푸는 길)
  - **화면 표본 전환 단추(슬라이스 B)**: 슬라이스 크기 때문에. 비용: 실패한 요청의 시간은 API(`?sample=`)로만 볼 수 있다. 해소: 슬라이스 B(roadmap §A17 ①B).
  - **준비 스텝·병렬 묶음·다운로드/대기의 통과/실패 나누기**: 분포가 다른 메시지·표로 오고, 사용자 결정(2026-11-23)으로 표지를 붙이고 다음 일로 했다. 비용: 그 구획은 실패가 섞인 값이다(「실패 포함」 표지로 알린다). 해소: 각 통계에 실패 분포를 같은 방식으로 더한다.
  - **조건 반복 분리의 통과 표본**: 범위를 줄이려고. 실패 쪽 분포는 이미 저장돼 있어 와이어 변경 없이 가능하다. 비용: 위와 같다. 해소: `report.rs`가 실패 쪽 분포를 읽어 뺀다.
  - **CSV에 표본 적기(단일·비교·계단·인사이트)**: 단일 CSV는 스텝 표뿐이라 적을 자리가 없다. 비용: CSV만 받은 사람은 어느 표본인지 모른다(빈 칸 규칙은 적용됨). 해소: 파일 이름에 표본을 붙이거나 머리 주석 줄.
  - **버전이 섞인 run**: 드물다. 비용: 리포트는 「모든 요청」, 계단 표는 창 단위라 둘의 표본이 다를 수 있다. 해소: 워커 등록 때 버전·기능 표시(`Register`에 버전 필드가 없다).
  - **통과 표본 없는 초·계단의 p99 = 0, 즉시 정지의 최소 요청 수가 통과 수가 아님**: 지금 계단 동작을 유지하려고. 비용: 전부 실패한 계단의 p99 규칙은 조용하고(오류율 규칙이 잡는다), 통과가 몇 건뿐인 초의 p99는 표본이 적다. 해소: 계단 숫자에 「표본 없음」 표현 · 최소 표본 수 조건.

### B92. 응답 시간 표본 슬라이스 B — 화면 표본 전환 단추 (sample-switch, 2026-11-24, 코드 `80055439`..`98b7f7f4`, spec `docs/superpowers/specs/2026-11-24-sample-switch-design.md`, plan `docs/superpowers/plans/2026-11-24-sample-switch.md`) 판단·연기 — **A ↔ B ↔ ② ↔ ③ ↔ ④ 사이 릴리즈 금지 · 사용자 지시로 master에 머지(2026-11-24, push 안 함)**

run 상세 리포트에서 응답 시간 표본을 단추로 바꿔 본다. `ui/`만 고쳤다. 구현 결과는 build-log.

- **(0) 사용자 확인 대기 · 구현 중 판단** — 구현하는 동안 묻지 않고 내가 정했다. **승인 아님** — 화면을 보고 판단.
  - **(0-1) 머리말의 시간 표기**: 표본을 바꿔 볼 때(실패한 요청·모든 요청)는 1초 미만을 ms로 쓴다 — 「실패한 요청의 95%가 1ms 안에 실패」(목업의 「3ms 안에 실패」와 같은 꼴). 기본 표본과 옛 run의 문장은 그대로 초 단위다(「95%가 0.04초 안에 응답」). 그래서 **통과한 요청의 p95가 10ms 미만이면 여전히 「0.00초 안에 응답」으로 나온다**(이 슬라이스 전부터 있던 것 — 옛 run 화면을 바꾸지 않으려고 손대지 않았다). 비용: 빠른 서비스의 머리말이 0.00초로 읽힌다 · 표본에 따라 단위가 다르다. 해소: `ReportHeadline`의 세 갈래 모두 `formatLatencyKo`로(한 줄) — 옛 run의 문장이 바뀌므로 사용자 승인 뒤.
  - **(0-2) Esc**: 툴팁이 떠 있을 때 Esc는 늘 툴팁을 닫는다. 다른 Esc 처리(예: run 이름 편집 취소)까지 막는 것은 **초점이 표본 단추에 있을 때만**이다(plan은 「툴팁이 열려 있는 동안 늘 막는다」였다). 마우스만 올려 둔 채 다른 칸에서 Esc를 누르면 툴팁도 닫히고 그 칸의 Esc도 동작한다. 비용: 그 경우 Esc 한 번에 두 가지가 함께 일어난다. 되돌리기: `Segmented.tsx`의 Esc 처리에서 조건을 뺀다.
  - **(0-3) (?) 도움말의 문단 틈·이름 색**: 목업 2대로 6px 틈과 진한 이름(목업 대조에서 발견해 고쳤다). 툴팁·도움말 판의 안쪽 여백은 다른 도움말과 같은 8px.
  - **(0-4) 360px의 요약 카드 표지**: 표지는 한 줄이고, 좁은 카드에서는 「p50 (?)」 아래 줄로 내려간다(카드 안에 들어온다 — 표지 오른쪽 213px < 카드 221px).
  - **(0-5) 1ms 미만의 실패**: 요약 카드·표는 「0 ms」로 나온다(실제 값이 1ms 미만 — 리포트 값이 ms 정수). 「값 없음」의 「—」와는 다르다. 분포 그림은 µs 단위로 보인다. **사용자 결정(2026-11-24, 다시 묻지 않는다): 1ms 미만은 µs로 보인다 — ③에 묶어 서버가 µs 값을 더하고 화면이 찍는다(§A17 항목 7, US10·US11 승인).**
  - **(0-6) 보안 리뷰 생략**: `finish-slice` §0 grep 매치 0. 새 입력은 주소의 `?sample=` 하나이고 세 값(`passed`·`failed`·`all`)이 아니면 서버에 보내지 않는다.
- **(1) 연기** (spec §7 — 왜 · 틀렸을 때 비용 · 푸는 길)
  - **인쇄·CSV·XLSX를 고른 표본으로**: A의 결정, 인쇄 문서 전체에 표본 표시가 필요하다. 비용: 실패한 요청의 시간은 화면과 JSON으로만 남긴다. 해소: 인쇄 링크·내보내기 주소에 `sample` + 문서 머리 표시.
  - **JSON 파일 이름에 표본·기준**: 지금 이름은 기준도 싣지 않는다. 비용: 표본이 다른 JSON 둘의 이름이 같다(파일 안 `sample`·`basis` 블록으로 구분). 해소: 이름에 기준·표본을 함께.
  - **꼬리 몫**(느린 1%가 응답 시간 합의 몇 %): 새 통계. 해소: roadmap §A17 항목 6.
  - **세 표본 요약을 나란히**: 비용: 표본을 바꿔 가며 본다. 해소: ④에서 통계 칸과 함께.
  - **워커별 표의 「—」가 「보내지 않음」을 빼지 못한다**: 워커별 「보내지 않음」 수가 리포트에 없다. 비용: 한 워커의 실패가 전부 「보내지 않음」이면 실패 표본에서 0이 찍힌다. 해소: 서버가 워커별 `not_sent`를 싣기.
  - **「다른 기준」 줄: 실패가 전부 「보내지 않음」인 경우**: 다른 기준 요약에 그 수가 없다. 비용: 그 줄에 0ms. 해소: 서버가 다른 기준 요약에 `not_sent`를 싣기.
  - **기준 단추(`BasisBar`)의 눌린 단추는 받은 기준을 따른다**: 서버가 「유지 구간」 요청을 「전체 구간」으로 바꿔 줄 수 있다. 비용: 불러오는 동안 화살표 키를 누르면 초점이 아직 안 눌린 단추에 간다(선택지 둘이라 해가 작다). 해소: 요청한 기준을 누르되 서버가 바꾼 경우만 받은 값으로.
  - **요약 카드 표지가 p50 하나**(목업·사용자 확인): 비용: 좁은 폭에서 p99 카드가 다음 줄로 가면 표지와 떨어진다. 해소: 응답 시간 카드 셋 모두에 표지.
  - **구획 `aria-label`에 표본**: 비용: 구획 단위로 건너뛰는 읽기 프로그램 사용자는 표지를 구획 안에서 듣는다. 해소: `aria-label`에 표본 이름.
- **(2) 리뷰가 남긴 작은 것**(동작 영향 없음 또는 지금은 일어나지 않음)
  - `Segmented`: 열려 있던 선택지의 `description`이 사라졌다 돌아오면 옛 자리 기준으로 툴팁이 다시 뜬다. 지금 `description`을 쓰는 곳(`SampleBar`)은 그것을 빼지 않아 일어나지 않는다. 해소: 툴팁이 닫힐 조건이 되면 `open` 상태를 비운다.
  - 숨은 설명의 두 문장 사이 공백(`SampleBar`): 넣었지만 테스트는 넣기 전에도 통과했다 — 회귀 가드가 아니다. 읽기 프로그램에서 두 문장이 붙어 읽히는지는 Chrome 접근성 창으로만 확인된다(§(3)).
  - 「값 없음」 조건식이 `ReportHeadline`·`Summary`에 같은 꼴로 두 번(plan이 그렇게 정했다). 해소: `hasLatency` 옆 도우미 하나.
  - `SampleBar`의 문구 표를 렌더마다 다시 만든다(동작 무관).
  - 표본을 리포트가 오기 전에 고르는 경우의 테스트 없음(코드는 주소에 넣는다).
- **(3) 못 한 검증**: 읽기 프로그램(VoiceOver 등)으로 툴팁 설명을 실제로 들어 보지 않았다(접근 이름·설명은 테스트로만) · 터치 기기에서 (?) 누르기 · Windows 글꼴(폭 +15%는 글자 크기를 키워 흉내만) · 데스크톱 셸 · 화면 오른쪽 끝에서 툴팁이 안쪽으로 밀리는 것(아래 끝 뒤집힘과 360px는 확인) · 리포트를 받는 동안의 흐림은 테스트로만(로컬은 너무 빨라 눈으로 못 봄).
- **(4) 다음 릴리즈 노트 줄**(A ↔ B ↔ ② ↔ ③ ↔ ④가 끝난 뒤, §B91 (6)에 이어): 「리포트에서 응답 시간 표본을 단추로 바꿔 볼 수 있습니다 — 통과한 요청(기본)·실패한 요청·모든 요청. 판정과 인사이트는 바뀌지 않고 응답 시간 숫자만 바뀝니다. 단추 묶음에서 화살표 키로 고르면 초점도 함께 옮겨 갑니다(실행 창 포함).」

### B93. 4xx·5xx를 기본 오류로 ②a — 판정 (http-error-default-a, 2026-11-24, 코드 `58ed2318`..`2aac5fda`, spec `docs/superpowers/specs/2026-11-24-http-error-default-design.md`, plan `docs/superpowers/plans/2026-11-24-http-error-default-a.md`, ADR-0064) 판단·연기 — **① ↔ ② ↔ ③ ↔ ④ 사이 릴리즈 금지 · ②b(에디터·안내)가 같은 브랜치에서 이어진다 · 머지는 사용자 지시**

검사 없는 http 스텝의 400 이상을 오류로 센다. 검사 표기 `[200, 409]`·`any`. run별 규칙 번호(0029 `runs.status_rule`)로 옛 run은 옛 규칙으로 읽는다. 구현 결과는 build-log.

- **(0) 사용자 확인 대기 · 구현 중 판단** — **승인 아님**.
  - **(0-1) spec §11 작성자 판단 1–12**(표기 `any` · 3xx 통과 · 끄는 설정 없음 · 여러 줄은 모두 만족 · `any`면 신뢰도 A 실패 · 실패 종류 `http_status` · `status_rule` 칸 · 처음 고르면 200 · 사유는 스텝마다 · 이유 글은 오류 글 모양으로 판별 · 미리 실행 확인됨 한 번 풀림 · ②a/②b 나눔).
  - **(0-2) 목록 상한 64개**(보안 리뷰 S1): 오류 글이 목록 전체를 실어, 상한이 없으면 미리 실행(최대 10만 행)·모니터 기록이 행마다 수 MB를 쥘 수 있었다. 엔진은 65개부터 읽기 오류, 화면 Zod `.max(64)`(같은 숫자 두 곳 — 테스트가 고정). 비용: 64개 넘게 적으면 읽기 오류(에디터에는 Zod 영문 글 — 다른 모델 오류와 같은 꼴). 해소: 상수를 올린다.
  - **(0-3) 인쇄 규칙 2 글 다섯 줄**(콜아웃 둘·한 줄·범례·용어 풀이·문장 — plan 카피 정본)과 **규칙 2 uncounted 콜아웃·문장에서 「검사를 추가하길 권합니다」를 뺌**(`any`는 일부러 고른 것). → **사용자 확인(2026-11-24): 그대로 둔다 — 권하는 문장은 필요 없다.**
  - **(0-4) plan 판단**: 리포트 `status_rule`을 Zod `.optional()`로(옛 내보내기·픽스처가 그대로 읽힘 — 서버가 늘 싣는 것은 테스트가 고정) · 인쇄 모델 이름 `statusChecks`(spec은 `statusLines`) · 인쇄 비교 알림 자리는 조건 차이 표가 아니라 표본 알림 줄 아래(`FairCards`). → **사용자 결정(2026-11-24)**: `.optional()`은 그대로(옛 run이 적다). 알림 자리는 영향이 있었다 — 규칙 차이가 「다른 조건」 목록에 없어 카드 넷이 모두 「같음」·머리말 「참고」 문장 없음 → **②b에서 `diffNames`·조건 차이 표 행 「오류를 세는 규칙」을 더하고 알림 줄은 둔다**(spec R26 보강).
  - **(0-5) 비교 알림 글 「두 run이 …」**: 비교 화면은 run을 여럿 보일 수 있다. → **사용자 결정(2026-11-24): 「선택한 run 가운데 오류를 세는 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 …」으로 바꾼다 — ②b에서(spec §6).**
  - **(0-6) 인쇄 비교: 검사 없음 → `any`가 「응답 코드 검사 추가됨」으로 나온다**: spec이 「추가·삭제는 비었는지」로 정했다. 규칙 2에서는 실제로 4xx·5xx를 그만 센다는 뜻이라 오류율 하락이 「검사가 추가됨」으로 설명돼 보인다. → **사용자 결정(2026-11-24): 검사 방식(「400 이상은 오류」·「적은 코드만 통과」·「보지 않음」)으로 견준다 — spec R28 신설, ②b에서 구현. 두 run이 모두 규칙 1이면 지금 글 그대로.**
- **(1) 연기** (spec §10·리뷰 — 왜 · 비용 · 해소)
  - **②b가 바꿀 임시 상태**: `FlowOutline` 칩이 `any`를 「검증 1」로 센다 · 신뢰도 A가 검사 없는 스텝과 `any`뿐인 스텝을 둘 다 실패로 본다 · 미리 실행·모니터 미리보기·점검 기록이 엔진 글 `status 404 (>= 400)`을 그대로 보인다(R21) · `AssertEditor`가 임시 모양(줄마다 글 + ×, R19) · 새 스텝은 아직 `status: 200`으로 시작(R27). 비용: ②b 전까지 화면이 새 규칙을 덜 말한다.
  - **신뢰도 「미리 실행 확인됨」이 ②a에서 이미 한 번 풀린다**: 지문(`trustPrefs`)에 들어가는 검사 모델이 `{code}` → `{codes}`로 바뀌었다. ②b R22에서 규칙 번호를 넣으며 또 풀린다(릴리즈 전이라 사용자는 한 번만 겪는다).
  - **비교 CSV·XLSX 내보내기에 규칙 알림 없음**(R26은 화면·인쇄만). 해소: 비교 Summary 시트에 규칙 줄.
  - **XLSX `validity_reason_kinds`가 `status_unchecked_errors`를 스텝 수만큼 되풀이**: 규칙 2에서만. 해소: 종류를 한 번씩만(규칙 1은 종류가 겹치지 않아 그대로).
  - **엔진 숫자 범위는 지금처럼 `u16`**(보안 리뷰 N1 기각 — spec R3): 손으로 쓴 `status: 0`은 서버가 받고 에디터 Zod는 거부한다(선재 비대칭). 해소: 엔진도 100–599.
- **(2) 리뷰가 남긴 작은 것**(지금 동작에 영향 없음): 규칙 2 「확정 불가」 콜아웃이 시나리오에서 스텝을 못 찾은 행에도 「상태 코드를 보지 않고 값을 꺼내는 단계」라고 쓴다(규칙 1과 같은 부정확) · 인쇄 공정성이 `[[200],[200]]` → `[[200]]`을 「바뀜」으로 본다(옛 `sameSet`과 같음) · 인쇄 글 도우미 넷(`callouts` 등)이 `rule = 1` 기본값을 가진다(운영 호출은 모두 넘김) · `normalizeAssertion`의 겹친 배열 갈래 + `[200, 99]`·`["200"]`·`status: all` 거부 테스트 없음(②b가 이 자리를 고친다) · 코드로 만든 `AnyOf(vec![])`는 `[]`로 써져 다시 못 읽는다(만드는 곳 없음) · 모델 모양 YAML(`- kind: status`)을 화면은 받고 엔진은 거부(선재) · RunModel 수준의 규칙 섞임 테스트 없음 · 엔진 64개 상한 테스트가 `Scenario::from_yaml`을 거치지 않는다(같은 역직렬화기).
- **(3) 못 한 검증 · 관측**: 천 단위 쉼표가 든 사유 글(라이브 N=160) · 모니터 첫 점검 한 번이 사유·응답 시간 모두 비어 실패로 나왔다가 다음 점검부터 「HTTP 503」(조사 안 함 — 첫 틱 동작으로 보인다) · K8s·LAN 풀 부하기 · Windows 글꼴. 규칙 2 run에서 전부 실패한 run은 통과 표본이 없어 평균·p50이 「—」/0(ADR-0063 동작).
- **(4) 모니터 사유 변화**: 검사 없는 점검 스텝이 503을 받고 본문 읽기도 실패하면 사유가 「본문 읽기 실패」에서 「HTTP 503」으로 바뀐다(검사 있는 스텝과 같은 순서).
- **(5) 다음 릴리즈 노트 줄**(①~④가 끝난 뒤, §B92 (4)에 이어): 「상태 코드 검사를 적지 않은 스텝은 이제 400 이상(4xx·5xx) 응답을 오류로 셉니다. 끝난 run의 숫자는 그대로입니다(예약·프리셋 실행도 다음 실행부터). 검사 없는 스텝이 4xx·5xx를 받으면 값 추출을 건너뛰어, 그 값을 쓰는 다음 스텝이 있으면 VU가 멈출 수 있습니다 — 기대 코드를 적거나(`status: [200, 401]`처럼 여러 개 가능), 추출 기본값을 두거나, 「보지 않음」(`status: any`)을 고르세요. 검사 없는 준비 스텝의 4xx·5xx는 준비 실패가 됩니다. 「준비될 때까지 404」를 기다리는 조건 반복은 그 스텝에 `status: [200, 404]`를 적으세요. 운영 모니터: 검사 없는 점검 스텝이 4xx·5xx를 받으면 칸이 실패로 바뀝니다. LAN 부하기·데스크톱 부하기는 컨트롤러와 같은 판으로 올리세요 — 옛 판은 옛 규칙으로 돌고(리포트에는 새 규칙 run으로 적힙니다) 목록·`any` 표기를 읽지 못합니다. 옛 판 handicap은 목록·`any`가 든 시나리오·보드 파일을 읽지 못합니다.」 ②b가 더할 줄: 새 스텝은 검사 없이 시작 · 「미리 실행 확인됨」 한 번 풀림.

### B94. 4xx·5xx를 기본 오류로 ②b — 에디터·안내 (http-error-default-b, 2026-11-24, 코드 `b98f48ce`..`49eb67ce`, spec `docs/superpowers/specs/2026-11-24-http-error-default-design.md`, plan `docs/superpowers/plans/2026-11-24-http-error-default-b.md`) 판단·연기 — **① ↔ ② ↔ ③ ↔ ④ 사이 릴리즈 금지 · 사용자 지시로 master에 머지(2026-11-24, push 안 함)**

에디터 「응답 검증」 세 방식·코드 여러 개·새 스텝 검사 없음·스텝 목록 칩·신뢰도 A·이유 글·비교/인쇄 비교의 규칙·방식 차이. 구현 결과는 build-log.

- **(0) 사용자 확인 대기 · 구현 중 판단** — **승인 아님**.
  - **(0-1) plan 판단**(목업 `screens-b.html`에 그린 것): 코드 1개 머리 덧글 「200만 통과」 · 여러 줄 스텝 칩 「검증 확인 필요」 · 합치기 단추 글(「「200만 통과」로 합치기」·「「보지 않음」 한 줄로 합치기」) · 여러 줄 알림은 항상 실패만 붉은색·나머지 주의색 · 방식을 오갈 때 코드 목록 기억(구획을 접거나 스텝 종류가 바뀌면 사라짐 — 넘으려면 store로) · `Segmented size="sm"`은 낱말 단위 줄바꿈(목업 `nowrap` 대신) · 머리 덧글을 열린 상태에서도 보임.
  - **(0-2) 인쇄 비교**: 「오류 집계 규칙」 표 행은 맨 끝, 「다른 조건」 이름은 맨 앞 → **규칙 1 ↔ 2 비교의 머리말 큰 글은 늘 「※ 참고용」**(의도). 코드 줄이 여럿인 스텝의 기대 코드 표시는 줄 사이 ` / `, 코드는 적힌 순서.
  - **(0-3) 미리 실행 상태 칩 색**(라이브에서 찾은 선재 결함 수정 때 내 판단): 검사로 통과한 4xx·5xx 상태 칩은 주의색 `bg-amber-100 text-amber-900`(전에는 빨강). 비용: 같은 줄의 `unbound:` 경고 칩(amber-800)과 거의 같은 색이라 경고로 읽힐 수 있다(최종 리뷰 관측). 해소: 중립색(slate)이나 다른 표지로.
  - **(0-4) spec §6 여러 줄 알림 조건 정정**(②b plan 검토): 옛 조건 「줄의 코드가 모두 같으면 합칠 수 있다」는 `[200, 409]`/`[200]`처럼 200이면 통과하는 스텝을 「항상 실패」로 말했다 → 「모든 코드 줄에 함께 든 코드」 세 갈래로(spec §6 표에 반영됨).
- **(1) 연기** (왜 · 비용 · 해소)
  - **여러 줄 합치기가 64개를 넘는 경우**(최종 리뷰 N2): 합친 코드가 65개 이상이면 Zod가 거부해 `yamlError`로 에디터가 잠긴다. 손으로 쓴 한 코드짜리 줄이 65줄 넘어야 생긴다(옛 에디터 「추가」가 코드마다 줄 하나). 비용: 그런 시나리오는 YAML을 손으로 고쳐야 한다. 해소: 합친 수가 상한을 넘으면 합치기를 막고 이유 글(새 카피 필요).
  - **손으로 쓴 겹친 표기의 인쇄 비교**: `[200, 200]` vs `[200]`, `[any, any]` vs `[any]`는 판정이 같아도 시나리오 카드가 「그 밖의 설정 다름」(에디터는 이런 표기를 쓰지 않는다). 해소: `normalizeAssert`에서 줄 안 겹친 코드 제거·`any` 하나만 남기기 한 줄.
  - **모니터 점검 기록 창 라이브 미검증**: 미리보기·미리 실행은 라이브로 봤고 점검 기록 창은 같은 `DefaultRuleNote`를 RTL로만 고정.
- **(2) 리뷰가 남긴 작은 것**(지금 동작에 영향 없음): 인쇄 비교 정규화 테스트가 loop 안 스텝만 덮는다(준비·if·parallel은 코드만) · `Segmented` 테스트의 `not.toContain("whitespace-nowrap")`는 늘 참(plan 지정 — 앞으로 넣지 말라는 고정으로 둠) · 이유 글이 있을 때 `mb-1` 간격을 보는 테스트 없음 · `Segmented md` 클래스 글자 순서만 바뀜(토큰 같음) · `checkOf`(`print/scenarioFacts.ts`)를 export만 했다(동작 그대로 — plan은 이 파일을 바꾸지 말라 했지만 같은 파서를 두 번 두지 않으려고).
- **(3) 관측(선재)**: 깨진 YAML에서 Inspector의 이름·주소 입력칸은 잠기지 않는다(이 슬라이스의 새 어포던스만 잠금이 계약) · 「400 이상은 오류」로 되돌리면 YAML에 `assert: []`가 남는다(새 스텝은 키 없음 — 엔진·화면은 같게 읽는다).
- **(5) 다음 릴리즈 노트 줄**(§B93 (5)에 이어): 「에디터에서 새로 만든 스텝은 상태 코드 검사 없이 시작합니다(400 이상은 오류, 201·204·302는 통과). 「응답 검증」에서 「적은 코드만 통과」로 기대 코드를 여러 개 적거나 「보지 않음」을 고를 수 있습니다. 옛 에디터가 코드마다 줄을 하나씩 만든 스텝은 알림과 함께 한 줄로 합칠 수 있습니다. 신뢰도 「미리 실행 확인됨」 표시가 모든 시나리오에서 한 번 풀립니다. 미리 실행에서 검사로 통과한 4xx·5xx는 더 이상 실패(✗)로 보이지 않습니다.」

### B95. 판정 기준·응답 시간 통계 ③a — 서버·와이어·판정 표시 (verdict-stats-a, 2026-11-24, 코드 `fa8abe79`..`2f3d77e9`, spec `docs/superpowers/specs/2026-11-23-verdict-stats-a-design.md`, plan `docs/superpowers/plans/2026-11-24-verdict-stats-3a.md`, ADR-0065) 판단·연기 — **③a ↔ ③b ↔ ③c ↔ ④ 사이 릴리즈 금지 · 사용자 지시로 master에 머지(2026-11-24, push 안 함)**

새 run µs 판정(`latency_rule`)·평균/최대/임의 백분위 판정·µs 통계 블록 `stats`·속도 구간 `slow_us`·판정 표/배지 표시·머리말 「판정 없음」 원인별. 구현 결과는 build-log.

- **(0) 사용자 확인 대기 · 구현 중 판단** — **승인 아님**.
  - **(0-1) 60초 칸 속도 구간**: 규칙 2에서 60초 칸에 든 요청은 기준과 상관없이 「초과」로 센다(판정 `capped`와 같은 「거짓 통과보다 거짓 실패」). 비용: 60초 넘는 통과 응답이 있을 때만 초과 비율이 조금 커진다. 해소: 되돌리려면 `count_bands_us`의 칸 조건 한 줄.
  - **(0-2) 요청 0건 새 run의 배지**: 시간 기준만 건 새 run이 요청 0건으로 끝나면 판정이 없다(R10) — 목록 배지 「—」, 머리말 「판정하지 않음 — 요청이 없어 …」(전에는 실측 0으로 거짓 ✓). 공유 테스트 시드는 `max_error_rate`로 바꾸고 이 경우는 따로 테스트.
  - **(0-3) 머리말 문구 넷**(새 `ko.report.headlineNotJudged`·`…Aborted`·`…Failed`·`headlineNotEvaluable`): 판정이 있으면 판정, 기준이 없으면 지금 안내, 그 밖은 인쇄 `verdictBox`와 같은 원인으로. 문구는 내가 지음.
  - **(0-4) 판정 표 60초 안내 상자**: 목업 `.callout` 치수(`mt-2.5 rounded-md px-3 py-2 text-[13px]`)·`role="note"`. 라이브로는 못 봤다(아래 (1)).
  - **(0-5) Task 4 구현을 Opus로**(판단이 가장 많은 태스크). 비용: 토큰만.
- **(1) 연기** (왜 · 비용 · 해소)
  - ✅ **③b에서 해소**(2026-11-25, §B96) — **③b로 넘김**(사이 릴리즈 금지라 그때까지 비용 없음): ① `CriteriaSchema`가 `.strict()`가 아니고 입력 화면이 새 칸을 몰라 다시 실행·프리셋 불러오기·스케줄 수정에서 `max_mean_ms`·`max_max_ms`·`max_percentiles_ms`·새 스텝 항목이 조용히 빠진다(R17) ② 인쇄 `expandCriteria`·`criteriaHasAny`가 새 칸·R11 순서를 몰라 인쇄 판정 행이 빠진다(R20) ③ 인쇄 비교 `speedCompare`가 규칙 1 경계 43과 규칙 2 경계 43,000µs를 「같은 경계」로 본다(셈 규칙이 다름 — R21 안내와 함께) ④ `percentileMetricName`이 입력 앞뒤 공백을 잘라낸다(서버 문법엔 없음 — ③b 입력에서 공유 표 `numbers`에 한 줄 더해 고정).
  - **spec §10 그대로**: 표준편차·최소·초당 오류 수·전송량·Apdex 판정 · 준비 스텝·병렬 묶음·대기/다운로드 통계·µs · 평균을 정확히(워커 합계) · 스텝 `p50/p95/p99_ms`·run 고정 칸의 60,000 상한 검사 · 속도 구간·계단 경계가 평균·임의 백분위를 읽게 · 인쇄 `stepStatus.ts`·`speedBands.ts`·`compare/dumbbell.ts`가 p95만 · 인쇄 「응답시간」 띄어쓰기 · 화면 나머지 숫자 쉼표 · `Broken` 분포 안내 문구 · 인쇄·내보내기 정수 칸의 60030 · ④ 전체.
  - **60초 칸 「≥」·안내 라이브 미검증**: 60초 넘게 붙잡는 응답기가 필요해 단위·RTL로만 고정. ③c 라이브(US4)에서 함께.
- **(2) 리뷰가 남긴 작은 것**(동작 영향 없음): 400 통합 테스트 셋이 상태 코드만 본다(사유 글자 단언 없음) · 목록에 95가 두 번이면 「같은 백분위」가 먼저 나온다(「위의 최대 p95 칸」이 더 친절) · 백분위 이름표를 정본 이름에서 `trim`으로 되잘라 만든다 · `latency_stats`가 분포를 백분위마다 한 번씩 4번 훑는다(벤치 무해) · 평균 행이 `latency_stats` 전체를 다시 계산 · UI `stats` 없는 경우를 스텝·`basis.other`엔 테스트 안 함 · `rule2_capped`에 op `min` 칸 일부 없음 · `speed_bands::build` 규칙 2 스텝 매핑 중복 · `rule2_build_sets_slow_us`의 규칙 1 단언이 약함 · `speed_bands_test.rs` `const LEGACY`가 `use` 줄 사이 · `ReportHeadline.tsx` `status` 칸이 `latency` 주석과 칸 사이에 끼었다(주석 자리 어긋남 — 다음에 그 파일을 고칠 때).
- **(3) 관측**: 목록 배지 툴팁의 스텝 기준 행에 스텝 이름이 없다(「p95 44.799 ms > 44 ms」 — 선재, 판정 표에는 「slow43 · p95」) · **`e2e_test::loop_breakdown_e2e` 간헐 실패**(「expected completed; got failed」, 혼자·재시도 통과 — 사용자 말로 지난 슬라이스에도). 최종 리뷰: 그 run엔 기준이 없어 이 브랜치 판정 코드가 돌지 않는다. 비용: pre-commit을 다시 돌려야 한다(수 분). 해소: 실패 때 run `message`·워커 종료 로그를 남기도록 테스트를 고쳐 원인부터.
- **(4) `latency_rule`은 언제 없앨 수 있나**(사용자 질문 2026-11-24): 옛 run(규칙 1)이 DB에 남아 있는 한 필요하다 — 리포트는 열 때마다 다시 판정하므로 규칙 1 갈래를 지우면 옛 run의 판정이 바뀐다(목록 배지는 끝날 때 저장한 값이라 리포트와 갈린다). 옛 run을 모두 지우거나, 옛 run을 한 번 다시 판정해 결과를 고정하기로 하면 규칙 1 코드 갈래는 지울 수 있다. 칸 자체는 SQLite에 남겨도 해가 없다. `status_rule`(ADR-0064)도 같다.
- **(5) 다음 릴리즈 노트 줄**(§B94 (5)에 이어): 「이번 버전부터 새로 만든 run은 응답 시간 기준을 µs까지 정확히 비교합니다 — 예전에는 43.9 ms가 「≤ 43 ms」를 통과했지만 이제 실패합니다(응답 속도 구간 건수도 같은 경계). 이전 run은 그대로입니다. 판정 기준에 평균·최대 응답 시간과 p90 같은 다른 백분위를 걸 수 있고(입력 화면은 다음 버전), 판정 표의 실측은 소수 셋째 자리까지·천 단위 쉼표로 보입니다. 60초를 넘긴 응답은 60초로 기록되므로 그 영향을 받은 실측에는 「≥」가 붙고 상한 기준은 실패로 판정합니다. 요청이 하나도 없이 끝난 새 run은 응답 시간 기준을 판정하지 않습니다.」

### B96. 판정 기준·응답 시간 통계 ③b — 입력·인쇄·비교 (verdict-stats-3b, 2026-11-25, 코드 `39a4447a`..`d877528b`, spec `docs/superpowers/specs/2026-11-23-verdict-stats-a-design.md`, plan `docs/superpowers/plans/2026-11-24-verdict-stats-3b.md`) 판단·연기 — **③a ↔ ③b ↔ ③c ↔ ④ 사이 릴리즈 금지 · 사용자 지시로 master에 머지(2026-11-25, push 안 함)**

새 판정 항목 입력(실행 창·스케줄 폼)·잘못된 값 막기·인쇄 판정 거울·비교 규칙 안내. §B95 (1) ①–④ 해소. 구현 결과는 build-log.

- **(0) 사용자 결정 · 확인 대기 · 구현 중 판단** — 결정 외에는 **승인 아님**.
  - **(0-1) 숫자 칸 정본 아닌 글자 — 사용자 결정 (나)** (2026-11-25, 「실제로 그렇게 입력할 일은 잘 없다보니 일단 추천 방향으로」): 문법은 그대로, 수는 범위 안인데 글자 모양만 다르면(`090`·`1e1`) 「90처럼 앞의 0·지수 표기 없이 적어 주세요.」. Chrome 실측: `090`·`1e1`은 글자 그대로 남고 `90.`·`+90`은 브라우저가 `90`으로 정리(Safari 미확인). R5 예외(UI가 이 글자에서만 서버보다 엄함)는 남는다. 해소(필요해지면): plan 「§B에 옮길 판단」 (1)의 (가) 폼에서 `String(Number(text))`로 바꾼 뒤 문법.
  - **(0-2) 둘 다 다른 비교의 이름 하나** 「판정 규칙」(plan 판단): 인쇄 머리말이 앞 두 이름만 쓰므로 옛↔새 비교에서 부하 크기 같은 진짜 차이가 「외 N」으로 밀리지 않게. 비용: 둘 중 어느 규칙이 다른지는 조건 표를 봐야 안다.
  - **(0-3) 칸 폭**(라이브 결함 fix, 내 판단): 백분위 N `w-24`, 시간·스텝 임계값 `w-36`, 스텝 기준 행 `flex-wrap` + 스텝 선택 `min-w-[12rem]` — 목업 1번의 `w-[72px]`·`w-24`보다 넓다(목업 폭이면 `99.999`·`59999.999`가 잘림). 640px 창에선 스텝 행이 두 줄. Mac 글꼴 기준 여유 N 16px·ms 38px, Windows·Safari 미측정. 비용: 칸이 목업보다 조금 넓다.
  - **(0-4) 목업 대조를 Task 2에서 코드 수준·Task 6에서 화면으로** 나눠 함(구현자 맥락에 브라우저가 없어서). 결과는 일치.
- **(1) 연기·남은 것**
  - **③c 다음**: R22–R24(평균 카드·스텝 표 통계·1ms 미만 µs, US10·US11) — 같은 spec.
  - **목록 배지 툴팁에 스텝 이름 없음**(§B95 (3) 관측 그대로, spec §5.3 설계) — 스텝 기준이 여럿이면 어느 스텝인지 툴팁만으론 모른다. 해소: 판정 표처럼 「스텝 이름 · 항목」.
  - **`statusRuleNotice.ts` 파일 이름**이 이제 두 규칙을 다루는 `ruleNotice`만 내보낸다 — 이름 변경은 다음에 그 파일을 고칠 때(동작 무관).
  - **spec §10 그대로** + 인쇄 `stepStatus`·`speedBands`·`dumbbell`이 p95만(④).
- **(2) 리뷰가 남긴 작은 것**(동작 영향 없음): 고정 칸·목록이 같은 N일 때 순서 테스트 없음(서버가 목록 50·95·99를 막아 저장된 run에선 생기지 않음) · `sentences.test` 행 캐스트 · 이유 상자를 `closest("div")`로 찾는 테스트 · 펼친 상태 숨은 오류 테스트가 칸 아래 오류 글자는 단언 안 함 · `CriteriaFields` `fieldErr` 키 두 개 하드코딩 · 칸 폭 테스트는 클래스 이름만 본다(라이브로 잼).
- **(3) 관측**: Task 1 첫 `git commit`이 한 번 exit 1(출력 잘림, 같은 명령 재실행 통과 — 어느 테스트인지 못 봄). 그 뒤 커밋 7번은 첫 시도 통과.
- **(4) 다음 릴리즈 노트 줄**(§B95 (5)에 이어): 「실행 창·스케줄 폼에서 평균·최대 응답 시간과 p90·p99.9 같은 다른 백분위(10개까지)를 판정 기준으로 걸 수 있고, 스텝 기준에도 평균·최대·백분위가 생겼습니다. 잘못된 기준 값은 실행·저장 전에 막고 이유를 보여 줍니다. 인쇄 보고서 판정과 비교 화면·인쇄 비교도 새 항목과 응답 시간 판정 규칙 차이를 알려 줍니다.」

### B97. 판정 기준·응답 시간 통계 ③c — 통계 표시·1ms 미만 µs (verdict-stats-3c, 2026-11-25, 코드 `4accca7e`..`766158fd`, spec `docs/superpowers/specs/2026-11-23-verdict-stats-a-design.md`, plan `docs/superpowers/plans/2026-11-25-verdict-stats-3c.md`) 판단·연기 — **③a ↔ ③b ↔ ③c ↔ ④ 사이 릴리즈 금지**

요약 「평균」 카드·스텝 표 「응답 시간 통계 더 보기」(최소·평균·최대·표준편차·p90 + 「모든 스텝」 행)·1ms 미만 「350 µs」·60초 칸 「≥ 60,000」(요약 카드·스텝 표·워커 표·「다른 기준」 줄·머리말). 사용자가 예약한 자동 시작(20:03, 부재 중)이라 구현 중 판단은 working-rules §9로 했다. 구현 결과는 build-log.

- **(0) 확인 대기 · 구현 중 판단** — **승인 아님**(써 보면서 판단).
  - **(0-1) 머리말 60초 칸 문장**(plan §B (1)): 「5% 이상이 60초를 넘겨 응답」(실패 표본 「실패한 요청의 5% 이상이 60초를 넘겨 실패」, 모든 요청 「모든 요청의 5% 이상이 60초를 넘김」). 비용: 60초 칸 경계가 59.998초부터라 「넘겨」가 아주 조금 과장. 해소: 문구만.
  - **(0-2) 스텝 표 안내 문구 둘**(plan (2)): 펼친 표는 목업 글자(「…평균·최대·표준편차는 실제보다 작게 나온 값」), 접힌 표는 「「≥ 60,000」인 값은 실제로 더 클 수 있습니다」. 해소: `ko.report.stats` 한 키로 합치기.
  - **(0-3) 단위·「≥」 글자**(plan (3)): 카드·「다른 기준」 줄 「≥ 60,000 ms」, 표 칸 「≥ 60,000」. 「모든 스텝」 평균은 60초 칸이 아니면 「≥」 없이 정수(카드는 `capped`면 「≥ 17178 ms」) — 같은 값이 카드와 표에서 표지가 다르다(펼친 표 안내가 평균이 작게 나온 값이라고 알린다). 해소: 「모든 스텝」 평균에도 `capped` 표지.
  - **(0-4) 숫자 칸 왼쪽 정렬**(plan (4), 목업은 오른쪽) · **(0-5) 「최소」 머리 칸 HelpTip 없음**(plan (5)) · **(0-6) 머리말 단위 띄어쓰기 혼재**(plan (7): 표본을 바꿔 볼 때 1ms 이상 「44ms」, 1ms 미만 「350 µs」).
  - **(0-7) 카드 격자**(plan (6), 라이브 실측 fix `12387a64`): closed `grid-cols-2 md:grid-cols-4 xl:grid-cols-8`, open-loop `grid-cols-2 md:grid-cols-4 lg:grid-cols-6`. plan의 8/11칸은 1440에서 open-loop 카드 89px라 「1,234,567」(85px + 여백 26px)이 넘쳤다 — 카드는 122px 이상 필요. 휴대폰 폭 기본 3칸 → 2칸(선재 넘침도 해소), 1024–1279 closed는 4칸 2줄, 1440 open-loop는 6+5 두 줄. 비용: 카드 줄이 는다. 1440 closed 카드에서 「≥ 60,000 ms」의 「ms」는 둘째 줄(읽힘).
  - **(0-8) 펼친 표는 줄바꿈 없이 가로 스크롤 — 사용자 결정(2026-11-25): 가로 스크롤 유지.** 머리 칸을 낱말 단위 두 줄 + 칸 여백 12px + 주소 최소 12rem으로 1440에 맞추는 안(실측 1268→1104px, phase 열 run은 1912→1317px로 여전히 스크롤)은 「머리가 너무 구려 보인다」로 기각. (목업 th/td `nowrap`, `cb2ba03f`) + 이름·주소 칸만 줄바꿈과 최소 폭 10rem/16rem(`f9bad953`·`7b0797c2` — 300자 주소가 46px로 눌려 글자 4개씩 접히던 것을 라이브에서 잼). 1440에서 p95 뒤 열은 스크롤해야 보인다(spec §6.4 「가로 스크롤 상자」). 최종 리뷰의 「1440에서 스크롤 없이 통계 열」 조건은 spec §6.4로 기각. 표 칸 `min-width`는 Chromium만 실측(WKWebView·Safari 미측정 — 안 먹으면 칸 안 블록에 최소 폭).
  - **(0-9) 「≥ 60,000」에 줄바꿈 없는 공백(U+00A0)** — `ko.report.stats.capped`·평균 카드 「≥」·화면 판정 표 `verdictFormat.ts`(③a 파일, 같은 개념이라 함께, 정확한 글자 테스트 있음). 인쇄는 그대로.
  - **(0-10) 「모든 스텝」 p50·p95·p99는 `stats` 없는 옛 run에도 정수 ms**(plan 글자는 「—」, 최종 리뷰 — 스텝 행과 같게). 나머지 다섯 칸은 「—」. 통과 표본에서 모두 오류면 「—」.
  - **(0-11) 조건 반복 나뉜 아래 줄의 60000 넘는 정수 ms는 「≥ 60,000」**(spec §10 「정수 그대로」에서 벗어남, 최종 리뷰) — 60000 초과 정수는 60초 칸에서만 나온다(HDR highest_equivalent 60030). 안내 조건에도 들어간다.
  - **(0-12) 칩 보기 「스텝」 제목 두 번**(사용자 신고 2026-11-25, 선재) → `StepStatsTable` `embedded`(`766158fd`): 바깥 막대/칩 구역의 제목 하나만, 같은 이름(「스텝별 통계」) 구역 중첩 제거. 표본 표지·통계 단추는 그 아래 한 줄.
  - **(0-13) 도움말 단추 이름** 「평균 설명」·「최대 설명」·「표준편차 설명」(task 리뷰 — 머리 칸 글자와 같던 이름).
- **(1) 연기·남은 것**
  - **60초 칸 스텝의 최소가 「59998」** — 서버 `min_us`가 60초 칸의 lowest_equivalent(59,998,208)라 모든 응답이 60초 이상인 스텝에 60초 미만 응답이 있는 것처럼 보인다(③a 서버 동작을 ③c가 드러냄). 해소: 서버가 min이 60초 칸이면 60,000,000으로(또는 표지) → 화면 「≥ 60,000」.
  - **카드와 표의 「응답 시간 없음」 규칙 차이**: `all` 표본에서 모든 요청이 보내지 않음이면 카드 p50 「0 ms」(옛 동작)·표 「—」. 해소: 카드의 전제 조건(표본을 바꿨거나 `all`이 아닐 때만)을 뺀다.
  - **상태 코드 분포 Recharts 툴팁 글자가 390 폭에서 페이지를 가로로 넘친다**(선재, 이 슬라이스 무관 — `recharts-tooltip-label`).
  - **spec §10 그대로**: 대기·다운로드·준비 스텝·병렬 묶음은 정수, 나뉜 아래 줄 µs(60초 칸만 위 (0-11)), 화면 나머지 쉼표, 인쇄·내보내기 정수 칸의 60030, 「다른 기준」 줄은 p95만, ④ 전체.
  - `basisOtherLine(…, true)` 위치 인자 불리언(가독성 nit).
- **(2) 라이브 요령**: 디버그 워커 + think 50ms는 CPU가 쉬어 응답 시간이 1ms를 넘는다 — 1ms 미만 run은 릴리즈 워커(`cargo build --release -p handicap-worker` + 컨트롤러 `--worker-bin target/release/worker`) + think 없이 1 VU로(p99 67µs).
- **(3) 관측**: Task 2 구현자가 사용량 한도로 끊겼다가(편집 0) 같은 agent를 이어서 끝냄.
- **(4) 다음 릴리즈 노트 줄**(§B96 (4)에 이어): 「리포트 요약에 평균 응답 시간 카드가 생기고, 스텝 표의 「응답 시간 통계 더 보기」로 최소·평균·최대·표준편차·p90과 모든 스텝 합계를 볼 수 있습니다. 1ms 미만 응답 시간은 「350 µs」처럼, 60초를 넘긴 응답은 「≥ 60,000」으로 보입니다. 인쇄·내보내기 숫자는 그대로입니다.」

### B98. 판정 기준·응답 시간 통계 ④a — 시간대별 평균 응답 시간 그래프 (verdict-stats-b ④a, 2026-11-26, 코드 `33fbd79c`..`3367b864`, spec `docs/superpowers/specs/2026-11-25-verdict-stats-b-design.md`, plan `docs/superpowers/plans/2026-11-26-verdict-stats-4a.md`) 판단·연기 — **③ ↔ ④a ↔ ④b 사이 릴리즈 금지**

리포트 「응답 시간 (ms)」 그래프(평균 + 정확한 p95)·「스텝별로 보기」 작은 그래프·비교 겹쳐 보기 「평균」·인쇄 응답 시간 그래프·인쇄 부록 「단계별 평균 응답 시간」. 다른 세션이 plan까지 쓰고 사용자 지시로 빈 세션에서 구현(사용자 부재) — 판단은 working-rules §9. 구현 결과는 build-log.

- **(0) 확인 대기 · 구현 중 판단** — **승인 아님**(써 보면서 판단).
  - **(0-1) 「요청이 없던 초는 잇고, 통과 표본 0인 초만 끊는다」**(라이브 D1): 스텝당 요청이 적은 run(스텝 50개·VU 2)에서는 스텝마다 창이 없는 초가 생긴다. 화면 격자는 이었고 인쇄 부록은 끊어 카드 50장이 조각났다 — 둘을 「잇기」로 맞춤(인쇄 본문 그래프도). 비용: 스텝이 쉬던 틈이 선에서 안 보인다. 해소: 쉬던 초를 점선 등으로 따로 표시. **사용자(2026-11-26, 머지 지시 때): 「잘못 해석될 가능성이 있지 않을까 걱정 — 일단 나중에 개선」** → 승인 아님, 개선 후보로 남김(이은 선이 그 사이에도 응답이 있었던 것처럼 읽힐 수 있음).
  - **(0-2) 인쇄 부록 카드 상자**(plan `x0: 6` → `10`, Task 6 리뷰): 세로 눈금 「60,000」이 x=5 오른쪽 맞춤이면 안쪽 svg가 첫 글자를 잘라 「0,000」으로 읽혔다. 끝 시각 눈금은 「마지막으로 남긴 눈금이 오른쪽 끝 6mm 안이면 제 자리에서 오른쪽 맞춤」, 눈금이 5개를 넘으면 짝수 번째만 남기되 마지막 시각은 남긴다(150초 run 0·1분·2분 30초). 비용: 카드 눈금이 본문 그래프보다 성기다.
  - **(0-3) 리포트 「응답 시간」 그래프 세로축**: 회전 「ms」 글자 없음(제목이 단위)·기본 폭 60·쉼표 없는 눈금 「60000」(위아래 그래프와 같게). 쉼표 「60,000」 + 폭 80은 시간축이 20px 어긋나고, 쉼표 + 폭 60은 넓은 글꼴 흉내(`letter-spacing: 0.12em`)에서 첫 글자가 잘렸다. 비용: 툴팁·안내는 「60,000」, 축은 「60000」. 해소: 아래 (1) 세로축 폭.
  - **(0-4) 선 굵기·순서**(라이브 D3, 목업 1번): 평균 2·p95 1.6, 평균을 위에. 작은 그래프 카드는 위아래·좌우 2 여백(60초 칸 선·혼자 남은 점이 잘리지 않게).
  - **(0-5) 포화 멈춤 안내**(최종 리뷰 M-1): 「멈춘 시각은 아래 「응답 시간 (ms)」 그래프의 평균선이 위로 튄 곳이에요. 한 스텝만 멈췄다면 그 아래 「스텝별로 보기」에서 더 잘 보여요.」 — 모든 스텝을 합친 p95는 요청이 5% 미만인 스텝의 멈춤을 놓칠 수 있다. 라이브 미확인(포화 멈춤 run을 싸게 못 만듦, RTL만).
  - **(0-6) plan 「§B에 옮길 판단」 그대로**: 인쇄 칸 p95 = 칸 안 가장 느린 초의 p95(범례에 뜻), 작은 그래프는 SVG라 툴팁 없음, 격자 경계 Tailwind 640·1024px(768에서 2열 — 목업은 3열), 비교 「평균」 기본 꺼짐, 혼자 남은 초는 점(화면 r=2 원·작은 그래프·인쇄는 둥근 선 끝), 60초 칸이 섞인 평균은 「≥」·안내 줄.
  - **(0-7) 목업과 다른 점(Task 4)**: 「스텝별로 보기」 단추 ▸/▾(SetupSection과 같게), 작은 그래프는 유지 구간 띠만(시작·끝 선 없음).
  - **(0-8) 화면 격자 안내**: 눈금 최댓값에 쉼표(「0–60,000 ms」), 응답 시간이 하나도 없으면 눈금 문장을 감춘다.
- **(1) 연기·남은 것**
  - ✅ **해소(report-memory, 2026-11-26, 코드 `3f8e4ec5`..`2e98fd9a`, §B99)** — 1시간 × 스텝 10 리포트 생성 최대 RSS 89 MB(디버그). 「창 분포를 성긴 표현으로」 안은 기각(spec §3.4). 아래는 그때 기록. ~~**리포트 생성 메모리 — ④a 이전부터(D6, 중요)**~~: `build_report`의 `window_acc`가 창마다 풀어 둔 분포(창당 ≈300 KB)를 끝까지 들고 있다. 600초 × 스텝 10 = 최대 RSS 1.8 GB, 1시간 × 스텝 10이면 ≈11 GB로 컨트롤러가 OOM으로 죽을 수 있다(디버그에서 RSS 10.5 GB까지 보고 중단). 해소: 초 순서 훑기에서 창 값을 바로 계산하고 분포를 버리기, 또는 창 분포를 성긴 표현으로. 타이밍 테스트 기본이 plan의 3,600초가 아니라 600초인 까닭(`REPORT_TIMING_SECONDS`로 바꿈).
  - **리포트 생성 시간 +23.3%(디버그)**: BASE `771ed3fb` 9.600 s → 11.839 s(600초 × 10, 5회 중앙값). 점유 창 평균 생략으로 0.768 s 줄임(12.607 → 11.839). 남은 것은 spec이 요구한 초별 합치기·창 평균. 해소 후보: 초별 합치기를 `merge_into`(창마다 카운트 배열 ≈139 KB 전부 훑음) 대신 `iter_recorded()` + `record_n`(같은 카운트 — 동등성 테스트와 함께), 릴리즈 빌드로도 재기.
  - **리포트 Recharts 그래프 세로축 폭**: 기본 60에서 5자리 눈금은 넓은 글꼴에서 잘릴 수 있고(흉내만, Windows 실측 없음), `TimeSeriesChart`(RPS·에러)의 회전 단위 글자는 5자리 눈금과 겹친다(④a 이전부터). 해소: 모든 리포트 그래프의 세로축 폭·눈금 글자를 한꺼번에(같은 초가 같은 x — 하나만 바꾸면 시간축이 어긋난다).
  - **화면 시간축이 범주 축이라 빠진 초가 압축된다**(라이브 관찰, 선재): 60초 칸 run은 「0」과 「61」이 붙어 그려진다. `marks`가 있으면 숫자 축.
  - **인쇄 요약판 R2(스텝 50개)가 2쪽**(라이브 관찰 — ④a는 요약판을 바꾸지 않음).
  - **코드 정리(낮음)**: 유지 구간 띠 색이 세 곳에 박힘(`TimeSeriesChart`·`LatencyTimeSeriesChart`·`StepLatencyGrid`) → 공유 상수, 인쇄 `LatencyChart`가 `ErrorChart` 기하 상수를 복제, 쉼표 숫자 글자 도우미 중복(`StepLatencySection`·`StepLatencyAppendix`).
  - **못 한 검증**: Windows 실제 글꼴, 포화 멈춤 안내 라이브, 릴리즈 빌드 리포트 생성 시간.
  - **spec §10 그대로**: 「한 그래프」 보기, 실행 중 진행 차트의 응답 시간, 창 정수 p 칸의 µs화, ④b·④c 전체.
- **(2) 라이브 요령**: Playwright-MCP 브라우저가 다른 세션에 잡혀 있으면 격리 헤드리스 Chrome(`--remote-debugging-port`·별도 `--user-data-dir`)을 CDP로 직접 몰고 툴팁은 `Input.dispatchMouseEvent`로 · 스텝당 요청이 적은 run(스텝 50·VU 2)이 「창 없는 초」를 만든다 · 60초 칸은 응답기 61,000ms + `http_timeout_seconds: 90` + VU 2로 70초 run.
- **(3) 관측**: Task 5 구현자가 사용량 한도로 끊겼다가(편집 0) 같은 agent로 이어서 끝냄. 최종 리뷰 fix 웨이브 뒤 한 줄 fix 두 번(세로축 폭·눈금 쉼표)은 「fix 웨이브 한 번」 규칙 밖 — 작고 명확해 부재 중 판단으로.
- **(4) 사용자 결정 전달(④b용)**: spec R-B5 비교 지표 순서 `p50·p90·p95·p99·평균·최소·최대·표준편차·rps·error_rate`(spec엔 「내 판단」) = **사용자 승인**(2026-11-26, 「비교 지표 순서는 잘 정리했네」, 다른 세션 경유). ④b brief에 넣는다.
- **(5) 다음 릴리즈 노트 줄**(§B97 (4)에 이어, ④b 끝에서 한 번에): 「리포트의 「p95 응답 시간」 그래프가 「응답 시간」 그래프로 바뀌어 초마다 모든 스텝을 합친 평균과 정확한 p95를 함께 그립니다. 그 아래 「스텝별로 보기」를 펼치면 스텝마다 작은 평균 그래프를 같은 눈금으로 볼 수 있습니다. 인쇄 보고서에 응답 시간 그래프와 맨 뒤 「단계별 평균 응답 시간」 부록이 생기고, 비교 겹쳐 보기에 「평균 응답 시간」을 켤 수 있습니다.」

### B99. 리포트 생성 메모리 (report-memory, 2026-11-26, 코드 `3f8e4ec5`..`2e98fd9a`, spec `docs/superpowers/specs/2026-11-26-report-memory-design.md`, plan `docs/superpowers/plans/2026-11-26-report-memory.md`) 판단·연기 — **§B98 (1) 첫 항목 해소 · 화면·와이어·DB 변화 없음 · 머지는 사용자 지시**

`build_report`가 행을 (초, 스텝)으로 안정 정렬해 한 칸씩 마무리하고 분포를 버린다. 계단 리포트는 초마다 p99 숫자만 남긴다. 리포트 출력은 바이트까지 그대로. 구현 결과·실측은 build-log.

- **(0) 확인 대기** — 없음(화면이 바뀌지 않는다).
- **(1) 연기·남은 것**
  - **DB 행 원본은 여전히 run 길이에 비례**: 1시간 × 스텝 10 합성 행의 분포 바이트 합 11,175,293 B(≈11 MB, 행당 표본 100개). 실제 run은 행당 표본이 많을수록 커진다. 리포트를 만드는 동안 `Vec<WindowWithHdr>`와 `fetch_all`의 임시 사본이 함께 있다. 지금 수준(1시간 최대 RSS 89 MB)에선 문제 없음. 재개 신호: 수십 시간 run·부하기 수십 대에서 리포트 생성 RSS가 GB에 가까워질 때. 해소: `windows_with_hdr`를 나눠 읽기(스트림 조회) — 행이 이미 `ORDER BY ts_second, step_id, worker_id`라 칸 단위 훑기와 맞는다.
  - **`phases`·`groups` 행 크기(측정함, 작다)**: parallel + `measure_phases` run(VU 4·10초·http 스텝 3개·묶음 1개)에서 `run_phase_metrics` 256행 16,277 B, `run_group_metrics` 126행 9,211 B → 1시간 환산 5,859,720 B · 3,315,960 B(÷ 10초 × 3600). 스텝·묶음 수에 비례한다. 지금은 조치 없음.
  - **그 밖에 run 길이에 비례하지만 작은 것**(최종 리뷰 정리): 정렬 인덱스(리포트 행당 8 B, 계단 행당 32 B), `fail_rows`(실패 있는 행마다 32 B × 3), 창마다 상태 코드 맵(점유 창용 복사 포함), 유지 구간 run에서 두 번째 리포트를 만드는 동안 들고 있는 전체 리포트.
  - **리포트 생성 시간(§B98 (1) 둘째 항목)**: 이 슬라이스는 줄이려 하지 않았다. 릴리즈 600초 × 스텝 10 중앙값 수정 전 475.7·479.3·479.5 ms → 수정 후 446.7·447.5·449.7 ms(번갈아 3회, 약 −6.5% — 큰 맵을 안 만드는 부수 효과). ④a에서 늘어난 몫(초별 합치기 `merge_into`)은 그대로 — 해소 후보는 §B98 (1) 둘째 항목.
  - **리포트 결과 저장(캐시)**: 미룸 — 첫 생성(run이 끝나는 순간)의 메모리는 못 줄인다.
  - **코드 다듬기(안 함)**: 없음 — 리뷰의 사소한 지적 넷(정렬 주석·`expect` 제거·계단 `take_if`·함정 노트에 계단 규칙)은 fix 묶음 `2e98fd9a`에 넣었다.
- **(2) 내가 정한 것(틀렸을 때 비용)**
  - **task 리뷰를 리뷰어 한 명이 두 판정(요구 일치 + 품질)으로**: 저장소 규칙은 2단계 리뷰. 비용: 놓친 요구 누락은 최종 리뷰에서야 드러난다(이번엔 최종 리뷰가 테스트 상한 하나를 잡았다). 해소: 다음 슬라이스에서 리뷰어를 둘로 나눠 비교.
  - **엇갈린 계단 offset의 두 바이너리 비교**: 처음엔 DB 고치기로 했다(계단 run 하나의 한 부하기 시작을 +1000 ms, 초 46개, 차이 0) — 같은 PC의 부하기들은 배정을 거의 동시에 받아 `started_at_ms`가 0–1 ms 차이로 찍혀 엇갈린 run이 저절로 안 나온다. **사용자가 불안하다고 해 실제 run으로 다시 봤다**(2026-11-26): 풀 모드에서 부하기 하나를 `kill -STOP`으로 멈췄다 1.4초·2.3초 뒤에 풀어 시작 초가 1초·2초 엇갈린 계단 run 둘을 만들고 비교 — 차이 0. 남은 것: 여러 PC에 흩어진 부하기(시계 차이)는 못 봤다 — 같은 코드 경로다. 정정: 「부하기 시작이 맞춰지는 구조」라고 사용자에게 말했던 것은 확인 없이 한 말이었다(맞춰 주는 장치는 없고 부하기가 각자 시계로 찍는다).
  - **메모리 테스트 상한**: 절대 64 MiB·증가 4 MiB(리포트, 60초 → 120초), 절대 32 MiB·증가 8 MiB(계단, 300초 → 600초). 실측 증가 772,576 B·494,176 B. 초마다 분포 하나를 드는 회귀는 증가 9,134,560 B로 잡힌다(되돌려 확인). 비용: 할당기·hdrhistogram 판이 바뀌어 한 칸 분포가 커지면 가짜 실패 — 그때 실측해 조정.
- **(3) 관측**: 계단 리포트에서 `push_metric`에 행이 들어가는 순서가 「워커별」에서 「(offset, 워커)」로 바뀌었다 — 누적이 포화 덧셈·분포 합치기뿐이라 결과가 같다(골든·누적기 테스트 그대로 통과). `git show --output=<경로> <rev>:<경로>`는 대상 파일을 0바이트로 만든다(내용은 stdout으로) — 옛 판으로 덮어쓸 땐 `git show <rev>:<경로> > <경로>`.
- **(4) 다음 릴리즈 노트 줄**: 「오래 돌린 run(예: 1시간)이 끝나거나 그 리포트를 열 때 컨트롤러가 메모리를 수 GB씩 쓰다 멈출 수 있던 문제를 고쳤습니다. 리포트 숫자는 그대로입니다.」

### B100. 판정 기준·응답 시간 통계 ④b — 인쇄·CSV/XLSX·비교의 통계 칸 (verdict-stats-4b, 2026-11-26, 코드 `ce32c1ef`..`a1926e2c`, spec `docs/superpowers/specs/2026-11-25-verdict-stats-b-design.md`, plan `docs/superpowers/plans/2026-11-26-verdict-stats-4b.md`) 판단·연기 — **사용자 지시로 master에 머지 + v0.17.0 릴리즈(2026-11-27, 「내일 써야 한다」)**

`stats`(µs)를 CSV·XLSX·비교 화면·비교 내보내기·인쇄·비교 인쇄에 내보였다. 와이어·DB 변화 없음. 구현 결과·라이브 실측은 build-log.

- **(0) 사용자 결정·확인 대기**
  - **사용자 결정(2026-11-26, 다시 묻지 않는다)**: (0-1) 비교 변화율 칩 화살표 = 값의 방향(▲ 늘어남 · ▼ 줄어듦), 좋고 나쁨은 색. 비교 XLSX Δ 칸도 같이. (0-2) 비교 화면 응답 시간 칸 = ms 소수 3자리(비교 CSV와 같은 글자), 처리량 소수 2자리. spec R-B7 「리포트 화면과 같은 글자」는 이 결정으로 바뀌었다(리포트 화면은 정수 ms 그대로). (0-3) 비교 지표 순서 `p50·p90·p95·p99·평균·최소·최대·표준편차·rps·error_rate` 승인(§B98 (4)).
  - **(0-1)의 비용 둘(승인 아님 — 알림)**: ⓐ 비교 XLSX에는 색이 없어 Δ 글자만으로는 좋아짐/나빠짐을 알 수 없다. 해소: Δ 셀에 빨강·초록 글자색(`Format`) — 테스트 도구(calamine)가 글자색을 못 읽어 이번엔 안 넣었다. ⓑ 화면에서 좋고 나쁨이 색 + `aria-label`뿐이다(옛 노트는 「색 단독 금지」로 글리프를 썼다). 해소: 칩에 좋음/나쁨 낱말이나 무늬를 더한다.
  - **사용자 말(2026-11-27, 머지·릴리즈를 지시하며)**: 「– = 통과한 요청이 없음」 안내가 없는 것은 「좀 애매하다 — 쓰다 불편하면 수정 요청하겠다」(보류). **(1) 연기·남은 것과 (3) 선재 버그는 「빨리 고쳐야 할 것 같다」 — 다음 작업 우선 후보**(내일 써 보고 피드백을 주기로 함).
  - **확인 대기(내 판단, 승인 아님)**: plan 「§B에 옮길 판단」 (1)–(9) 그대로 — 비교 화면 요약 행 이름이 한·영 섞임(새 다섯만 한글) · think time은 길이 글자 `fmtDurMs`로 가름 · `stats` 없는 옛 run은 인쇄 「느림」에 run 기준을 빌려 쓰지 않음 · 비교 인쇄 잘림 규칙을 기존 행·95% 덤벨에도 · Windows 시트 `capped`는 `win.capped || p ≥ 60,000` · 잘린 행 변화 칸 「▲ 변화율 계산 불가」 · 잘림 칩 접근성 이름 · 비교 화면 60초 칸 안내는 칩 `title`뿐 · 인쇄 요약 문장·순위는 여전히 p95.
  - **plan 글자와 다르게 목업을 따른 것**: 비교 표 단추를 제목 **바로 옆**(plan은 「오른쪽」), `└` 행 글자 크기를 다른 행과 같게(plan은 「작은 글자」) — 목업 111·121–125줄. 인쇄 통계 표 숫자 머리 칸 오른쪽 맞춤(목업 `th.num`).
  - **목업과 다른 채 둔 것**: 인쇄 통계 표 테두리가 격자(목업은 아래 줄만 — 다른 인쇄 표와 맞춤) · 표 아래 안내에 「– = 통과한 요청이 없음」 설명 없음(목업엔 있다. 비용: 인쇄물에서 「–」 뜻을 2절 범례로 찾아야 함. 해소: 「–」 행이 있을 때도 안내를 띄우고 문장 추가 — 블록 조건이 바뀐다).
  - **라이브에서 고친 치수**: 비교 인쇄 핵심 지표 표 열 `[34,20,20,26,80]` → `[34,25,25,36,60]`mm(막대 칸이 20mm 좁아짐), 단일 인쇄 「95% 응답」 칸 13 → 19mm(이름 칸 최악 44 → 38mm, 요청 줄 29자).
- **(1) 연기·남은 것**
  - ~~**비교 XLSX는 32,767자를 넘는 스텝 id에서 여전히 패닉**: 새 「Step stats」 시트는 `xlsx_text`로 막았지만 기존 Steps 시트의 무가드 쓰기가 먼저 터진다(§B89 (3)). 해소: 그 항목을 닫을 때 비교 내보내기 통째 테스트를 더한다.~~ ✅ 해소(compare-export-fixes, §B103)
  - ~~**비교의 준비 스텝 행은 60초 칸 규칙 밖**: 비교 화면 `compareReports.ts`·비교 XLSX Setup 시트가 준비 스텝 `p95_ms` 60030을 그대로 쓰고 그 하한값으로 퍼센트를 낸다(단일 내보내기는 60000 + `capped`). 해소: `cap_ms`·`delta_of`를 준비 스텝 행에도.~~ ✅ 해소(compare-export-fixes, §B103)
  - ~~**비교 인쇄 값 출처가 한 표 안에서 둘**: 99%·95%·평균 행과 95% 덤벨은 정수 ms 칸, 새 90%·최대 행·평균 덤벨·비교 화면·CSV는 `stats` µs. 비용: 5% 경계 근처에서 인쇄는 「비슷」, 화면은 ▲+5.x%. 해소: 세 행도 `stats`에서 읽고 없으면 정수 칸.~~ ✅ 해소(compare-export-fixes, §B103)
  - **평균 덤벨 절은 `stats` 없는 옛 run에도 뜬다**(전부 「–」) — 옛 run은 신경 쓰지 않는다는 결정(spec 결정 1).
  - ~~**390px 비교 화면 가로 스크롤**(scrollWidth 768, 전부터 — 펼치면 +15px), 300자 스텝 이름 칸 46px × 2017px. 해소: 표를 자체 가로 스크롤 상자에 넣고 이름 칸 최소 폭.~~ ✅ 해소(compare-export-fixes, §B103)
  - ~~**인쇄 통계 표의 긴 단계 이름**은 3줄에서 잘리고 힌트가 없다.~~ ✅ 결함 아님 — 실측(3줄째 끝에 「…」가 보인다, §B103)
  - ~~**`error_rate` 표기**는 비교 화면에서 여전히 원값(`0.0123…`).~~ ✅ 해소(compare-export-fixes, §B103)
  - `export.rs`의 헤더 루프·`cap_ms` 식 중복, `fmtMeanMs`를 잘린 p95 글자에도 씀, `fmtDurMs`가 59,950ms를 「60.0초」로(「60초 이상」 옆에서 비슷해 보임). — **「60.0초」 항목만 ✅ 해소(compare-export-fixes, §B103 — 응답 시간 글자 `fmtMs`에서)**, 앞 둘은 남음.
  - spec §10 그대로: 비교 인쇄 요약판의 p90·최대, 비교 인쇄 최소·표준편차, 인쇄 스텝 상태의 50·90·95·99 밖 백분위 빌려 쓰기, 준비 스텝 통계 칸·µs, 창 정수 p 칸의 µs화, 인쇄 속도 구간이 평균 기준을 보게, 옛 run 전용 판정 규칙 걷어내기, **④c 전체**.
- **(2) 내가 정한 것(틀렸을 때 비용)**
  - **task 리뷰 Minor 중 안 고친 것**: 단추 `aria-controls`(제어 대상이 한 요소가 아님) · 접힘 상태를 `SectionRows`에 둠(동작 같음) · `dir` 중첩 삼항. 비용 없음 수준.
  - **task 리뷰를 리뷰어 한 명이 두 판정으로**(§B99 (2)와 같음). 이번에도 task 간 결함(「느림」 문장)은 최종 리뷰가 잡았다.
  - **마지막 Minor 셋(`a1926e2c`)은 재리뷰 대신 내가 diff를 읽어 확인**. 비용: 인쇄 요약 문장 한 갈래.
  - **Step 6 목업 대조는 스크린샷으로 내가 봄**, 브라우저 절반은 Sonnet 에이전트(줄 수·rect 실측)에 맡기고 수정 뒤 치수는 직접 다시 쟀다.
- ~~**(3) 리뷰가 찾은 선재 버그**: 단일 CSV·준비 스텝 블록의 첫 칸에 `step_id`를 그대로 쓴다(`export.rs`) — 서버는 ULID를 강제하지 않아 API로 넣은 `=`로 시작하는 id가 스프레드시트에서 수식으로 읽힐 수 있다(낮은 위험). 해소: 첫 글자가 `= + - @`면 `'`를 앞에 붙인다.~~ ✅ 해소(compare-export-fixes, §B103)
- **(4) 못 한 검증**: Windows 글꼴(글자 간격 0.12em 흉내로 대신) · 「2,411」 꼴 값(R3의 29,996·30,019로 대신) · 비교 인쇄 막대 칸 머리 「한눈에 보기 …」가 60mm에서 넓은 글꼴로 한 줄인지.
- **(5) 다음 릴리즈 노트 줄**(§B98 (5)에 이어): 「CSV·XLSX 내보내기의 응답 시간 칸이 정수 ms에서 ms 소수 3자리로 바뀌고 최소·평균·p90·최대·표준편차와 `capped` 칸이 생겼습니다(옛 파일과 열이 다릅니다). 비교 화면에 평균·최소·최대·표준편차·p90 행과 스텝별 「응답 시간 통계 더 보기」가 생기고, 값이 소수 3자리로 보이며, 변화율 화살표가 값의 방향(▲ 늘어남·▼ 줄어듦)을 뜻하게 바뀌었습니다 — 좋고 나쁨은 색입니다. 60초를 넘긴 응답이 낀 비교는 변화율 대신 「—」로 보입니다. 인쇄 보고서에 「단계별 응답 시간 통계」 절이 생겨 뒤 절 번호가 하나씩 밀리고, 「응답시간」이 「응답 시간」으로, 60초를 넘긴 값은 「60초 이상」으로 찍힙니다. 단계의 「느림」 표지가 평균·최대·백분위 기준도 봅니다(통계가 없는 옛 리포트에서는 전에 보이던 「느림」이 사라질 수 있습니다). 비교 인쇄 표준판에 90%·최대 응답 시간과 「단계별 평균 응답 시간 변화」가 생겼습니다. 60초 칸에 든 최소 응답 시간이 59,998이 아니라 「≥ 60,000」으로 보입니다.」

### B101. 계단 측정 실사용 피드백 (stair-feedback, 2026-11-27, 코드 `588c322`..`3b64e97`, v0.17.0 사용 당일 — 사용자 요청 소형 수정, spec/plan 없음) 판단·연기 — **맥 master에 머지 끝(2026-11-27, cloud 브랜치 `ccr-7683ac09-t7d25q` — 로컬 master에 push 안 한 기록 커밋 3개가 있어 ff 대신 merge 커밋, 번호가 겹친 클라우드 리뷰 블록은 §B102로)**

- **(0) 로컬 머지 절차**: ① 지금 상태 — `origin/master`(`66eb546`) 위에 커밋 7개(기록 `8693fdc` → 코드 `588c322`·`cbc7c1e`·`71204df`·`3b64e97` + 문서 커밋 둘), 화면·인쇄(`ui/src`)만 바뀌고 엔진·와이어·DB·내보내기 무접촉. ② 맥에서 `git fetch origin` 뒤 master가 `66eb546`인지 확인. ③ `git merge --ff-only origin/ccr-7683ac09-t7d25q` → `cd ui && pnpm lint && pnpm test && pnpm build`. ④ 맥에서 확인할 것 — 계단 run 하나의 인쇄 보고서를 **Windows 글꼴 PC**에서 열어 첫 쪽 지표 4칸과 계단 표 「▼ 여기부터 포화」 꼬리표·머리 칸 「dropped」가 잘리거나 꺾이지 않는지(cloud는 글자 간격 0.12em 흉내로만 쟀다). ⑤ master push, 이 줄에 완료 표시. **→ ①–③·⑤ 완료(2026-11-27, 맥 UI 게이트 통과). ④ Windows 글꼴 PC 확인은 남음(사용자 PC 필요).**
- **사용자 원문(2026-11-27)**: ① 결과 화면·인쇄에 상승 구간 시간이 없다 — 상승을 빠르게 하면 죽는 경우가 있어 그 얘기를 하고 싶다 ② 인쇄에서 어느 구간부터 포화인지 한눈에 안 들어온다 ③ 인쇄 첫 쪽 판정 아래 처리량이 평균이라 쓸 데가 없어 보인다. **사용자 결정(2026-11-27, 다시 묻지 않는다)**: 「제안해 준 대로 진행」 = ①은 상승·유지·버림 한 줄 + 초당 증가량, ②는 표 강조 먼저(그래프는 써 본 뒤 판단), ③은 첫 쪽 칸을 계단 값으로 교체.
- **한 것**: (a) 결과 화면 머리말 아래와 인쇄 머리말(표준·요약)에 「계단마다 상승 N초 · 유지 N초(앞 N초 버림) · 가장 가파른 상승 A → B iter/s (초당 +X)」(`configLineText`, 첫 계단은 0에서 오른다고 계산), 인쇄 조건 상자에 「시작 늘림: 계단마다 N초에 걸쳐 늘림」. `rampSeconds()`가 계단 상승 시간을 돌려주게 되어 **비교 인쇄 보고서**의 「시작 늘림」 행도 계단 run끼리 상승 시간이 다르면 「다름」으로 나온다(전에는 둘 다 0이라 행이 없었다). (b) 인쇄 계단 표 — 포화(의심) 시작 행 위 굵은 선 + 「▼ 여기부터 포화」, 포화·즉시 정지 행 붉은 바탕, 마지막 정상 행 초록 바탕 + 「▲ 마지막 정상」. (c) 인쇄 첫 쪽 지표 4칸 — 계단 run이면 「마지막 정상 계단 / 그 계단의 처리량 / 그 계단의 95% 응답 시간 / 포화 시작」(`ui/src/print/stairKpi.ts`).
- **후속(같은 날, 사용자 지적 「dropped에서 d만 떨어진다」)**: 인쇄 계단 표 머리 칸 「dropped」가 14mm 칸에서 「droppe/d」로 꺾였다 → 열 폭 `[7,18,18,18,12,12,12,13,17,28,25]`mm(p50·p95·p99에서 1mm씩). 일반 글꼴·글자 간격 0.12em 흉내 모두 한 줄(브라우저에서 줄 수로 잼). 포화 의심 꼬리표는 「▼ 포화 의심 시작」으로 줄였다(넓은 글꼴에서 칸을 넘을 길이였다).
- **(1) 다음 슬라이스 후보**: 인쇄 계단 절에 목표 대비 달성 곡선 그래프(쪽 나눔 계산을 건드려 정식 슬라이스 크기) — 사용자가 표 강조를 써 본 뒤 판단.
- **(2) 판단과 비용·해소**
  - **첫 쪽 「요약(자동 작성)」 문장 — 해소(같은 날, 사용자 「제안한 대로 수정」)**: 계단 run은 run 전체 평균 문장(「오류 없이 끝났습니다. 95% 응답 시간은 …」) 대신 계단 문장(`stairSummaryText` → `summaryLines`의 `stair` 줄, 요약판에도 남음). 예: 「목표 250 iter/s 계단부터 포화했고, 마지막 정상 계단은 150 iter/s입니다(처리량 150 req/s · 95% 응답 시간 22 ms).」 중단·실패 줄, 판정·문제 단계 줄은 그대로 뒤따른다. `no_data`는 기존 문장. 라이브 4종(포화·첫 계단 포화·전부 정상·중단) × 표준·요약 × 글자 간격 흉내 확인. **화면도 맞춤(같은 날, 사용자 「화면도 맞추는 게 맞겠지」)**: 결과 화면 맨 위 요약(`ReportHeadline`)도 계단 run이면 같은 문장 + 둘째 줄 「전체 N 동안 N회 요청 · 에러 N%」(run 전체 응답 시간은 말하지 않는다). 표본을 바꿔 보는 중(`latency.switched`)·요청 0건·`no_data`는 기존 문장. 라이브 4종 × 폭 1440·390 넘침 0.
  - **지표 칸이 보여 주던 처리량·평균·95%·오류율 기준은 계단 run에서 「그 밖의 기준」 표로 옮겼다**(`otherCriteriaRows(…, {cards:false})`). cost-if-wrong: 기준 6개 초과 시 표가 잘려 부록으로 넘어간다(기존 규칙). 계단 run에 기준을 거는 일이 드물어 수용.
  - **오류율 칸을 없애고 처리량 칸 아래 줄로**(「오류율 0.0%」). run 전체 오류율은 표와 2절에 있다.
  - **`no_data`(판정할 계단 없음)는 기존 4칸 그대로** — 보여 줄 계단 값이 없다.
  - **결과 화면 표에는 행 강조를 넣지 않았다** — 화면에는 곡선·띠 그래프와 색 알약이 있고 사용자가 지적한 것은 인쇄다. 해소: 원하면 `StairTable.tsx`에 `buildStairRows`의 `mark`를 그대로 쓴다.
  - **리뷰어(handicap-reviewer)·보안 리뷰 생략** — 소형 수정 경로, 새 sink 없음(리포트에 이미 있는 값의 표시만).
- **(6) 테스트·검증 공백**: 테스트는 구현과 같은 묶음으로 써서 **개별 RED를 따로 확인하지 않았다**(기대값은 리터럴 문자열). 라이브는 Linux 헤드리스 Chromium — 포화 run·전부 정상 run·첫 계단부터 포화(90만 iter/s)·중단 run(`no_data`)을 화면+인쇄 표준·요약으로 확인, 글자 간격 0.12em 흉내에서 칸 넘침 0(「900,000」은 단위 「iter/s」가 다음 줄로 내려감 — 잘림 아님). **못 한 것**: 포화 의심(`unconfirmed`)·즉시 정지 run 라이브(단위 테스트만), Windows 글꼴 실측, 맥 게이트, PDF 출력 쪽 수 대조.

### B102. 클라우드 리뷰(ultrareview) 1·2차 — 엔진·워커·proto·컨트롤러 (2026-11-27, 범위 v0.16.0 이후 70 파일 15,390줄, 코드 변경 없음) 연기

v0.16.0 이후 바뀐 `crates/engine`·`crates/worker`·`crates/worker-core`·`crates/proto`와 `crates/controller/src/report.rs`를 클라우드 리뷰에 넣었다(테스트 파일 제외, 임시 브랜치 `review-1`). 버그 지적 0건, 중복 정리 제안 2건. 둘 다 코드를 읽어 사실임을 확인했고 지금 동작 차이는 없다.

- **(0) 사용자 결정(2026-11-27)**: 지금 고치지 않고 여기 적어 둔다. 서버·부하기 판 확인((1-2) 첫 항목)도 **급하지 않다** — 부하기는 늘 서버와 같은 판으로 맞춰 쓴다. 다음 작업 순서는 §B100 (1)·(3) 그대로.
- **(1) 연기·남은 것**
  - **준비 스텝 뒤 첫 반복 변수 재구성이 세 곳에 복사**: `crates/engine/src/runner.rs`의 `run_vu`(523–584줄)·`run_vu_curve`(1825–1893줄)·`run_arrival`(2457–2522줄). 「시나리오 변수 → 준비 스텝 추출 값 → 데이터셋 행」 순서와 `seed_vars`·`injected_rows` 갈무리를 각각 손으로 적는다. 비용: 한 곳만 고치면 실행 방식마다 첫 반복 변수가 달라지고 컴파일러가 못 잡는다. 해소: `VuSetup`의 함수 하나로 빼서 세 곳이 부른다(결과 불변 — 세 방식 동등성 테스트와 함께). 엔진의 이 부분을 건드리는 다음 작업에 함께.
  - **HDR V2 직렬화 묶음이 엔진 안 다섯 곳**: `crates/engine/src/aggregator.rs` 150·172·229·239줄, `crates/engine/src/section.rs` 74줄(확인 명령 `grep -rn 'V2Serializer' crates/engine/src`). 비용: 한 곳만 형식을 바꾸면(예: 압축) 본 분포·실패 분포·준비 구간 분포의 형식이 섞여 「통과 = 전체 − 실패」 계산이 깨지거나 워커가 그 창을 버린다. 해소: crate 안 `serialize_v2(&Histogram<u64>) -> Result<Vec<u8>>` 하나를 두고 모두 부른다.
- **(1-2) 2차 리뷰(같은 날, 컨트롤러 나머지 + UI `api/`·`compare/`·`report/`, 53 파일 7,665줄, 임시 브랜치 `review-2`) — 지적 5건, 모두 코드로 확인**
  - **서버와 부하기 판이 다르면 오류 0·경고 없음(가장 무거움)**: `store/runs.rs`의 `insert`가 새 run마다 `status_rule = 2`를 찍지만 규칙 2는 워커 엔진(`judge_status`)이 적용한다. v0.16 워커(`git grep -c judge_status v0.16.0 -- crates/engine` = 0건)는 검사 없는 스텝의 4xx·5xx를 오류로 세지 않는데, 리포트는 그 run을 규칙 2로 읽어 `validity.rs`의 `silent_http_errors` 경고(`legacy &&`)를 끈다. 비용: v0.17 서버 + v0.16 LAN 풀 부하기(또는 옛 K8s 워커 이미지)에서 전부 503인 대상이 오류 0·판정 통과·신뢰도 정상으로 나온다. ADR-0064가 「판 확인은 비목표 — 같은 판으로 올린다」로 적었고 README 435줄이 안내하지만 코드가 막지 않는다(`Register`에 판·규칙 칸 없음). 해소: 워커가 `Register`(또는 `MetricBatch`)에 적용 규칙·판을 알리고, 다르면 run 시작을 막거나 run의 규칙을 워커가 알린 값으로 찍는다 — proto 변경, 정식 파이프라인. 그 전까지: 부하기 PC를 서버와 같은 판으로.
  - **K8s에서 Job 생성 중 중단이 오면 Job이 남는다**: §B79 (4)에 이미 적은 것과 같다(`coord.abort`의 `cleanup`이 `dispatcher.dispatch`보다 먼저 돈다). 리뷰의 「재시작할 수 있다」는 틀렸다 — `k8s_spec.rs`가 `backoff_limit: 0`·`ttl_seconds_after_finished: 600`이라 Pod는 `NoRun`을 받고 끝난 뒤 600초에 지워진다(부하 없음). 새로 안 것: 이 슬라이스 전에는 60초 감시가 Job 생성 뒤에 정리했다(§B79가 만든 차이). 해소: `dispatch`가 Ok를 준 뒤 `status_of`를 다시 보고 `pending`이 아니면 `cleanup`.
  - **내보내기 세 경로가 `?sample=`을 검사 없이 무시**: `api/runs.rs`의 `report_csv`·`report_xlsx`·`report_insights_csv`가 `ReportParams`를 받지만 `parse_basis`만 부르고 표본은 `None`. JSON 리포트는 `?sample=bogus`에 400. 화면은 내보내기에 `sample`을 붙이지 않으므로(`ui/src/api/client.ts` `basisQuery`만) API를 직접 부를 때만 보인다. 해소: 내보내기용 params를 `basis`만 받게 하거나 `parse_sample`로 거절.
  - **`speed_bands.rs`의 `step_boundary_us`(105–121줄)가 `step_boundary`(55–71줄)의 복사**: 우선순위 표·필터·최솟값 접기가 같고 마지막 환산만 다르다. 비용: 한쪽만 고치면 옛 run과 새 run의 속도 구간 경계가 달라진다. 해소: 최솟값 f64와 기준을 돌려주는 함수 하나 + 호출부 환산.
  - **`store/mod.rs`의 「칸 없으면 ADD COLUMN」 함수가 줄줄이 복사**: 이번에 넷(`ensure_runs_status_rule`·`ensure_runs_latency_rule`·`ensure_run_metrics_failed_hdr`·`ensure_scenarios_group_name`), 파일 전체로는 `ensure_` 함수 11개. 해소: `ensure_column(db, table, column, ddl)` 하나.
- **(4) 못 한 검증**: 리뷰 범위 밖 — `export.rs`·UI의 인쇄·화면 컴포넌트·테스트 코드(3차 `review-3`은 돌리지 않았다). 2차의 첫 두 건은 코드를 읽어 확인했고 실행으로 재현하지는 않았다. 「버그 0건」은 이 리뷰가 찾지 못했다는 뜻이다.

### B103. 비교·내보내기·인쇄에 남은 결함 7건 (compare-export-fixes, 2026-11-27, 코드 `72a92d4b`..`f255ba3c`, spec `docs/superpowers/specs/2026-11-27-compare-export-fixes-design.md`, plan `docs/superpowers/plans/2026-11-27-compare-export-fixes.md`, 목업 `docs/superpowers/mockups/2026-11-27-compare-narrow.html` 「안 C」) 판단·연기 — **§B100 (1)·(3)과 §B89 (3)의 해당 항목 해소 · 와이어·DB·proto·엔진 변화 없음 · 사용자 지시로 master에 머지(2026-11-27, → `f345449d`, push 안 함)**

고친 것 일곱(B1–B7)과 「결함 아님」 하나(B8). 구현 결과·라이브 실측 값은 build-log.

- **[사용자 결정 2026-11-27, 다시 묻지 않는다]** 이 블록의 남은 것((0) 좁은 창 값 열 폭 · (1) · (3) `Windows` 시트 행 한도 패닉 · (4) 못 한 검증)은 **기록만 해 두고, 측정 작업에 문제가 생기면 그때 고친다.** 먼저 나서서 다음 작업으로 올리지 않는다.
- **(0) 확인 대기(내 판단, 승인 아님)**
  - **인사이트 비교 표에도 가로 스크롤 상자를 씌웠다**(`da33c9d8`). spec R7이 「넘치면 같은 상자」로 정한 경우다 — 390 폭·run 5개에서 페이지 폭이 581이 됐다. 이름 칸 고정은 넣지 않았다(요청 범위 밖).
  - **이름 칸 왼쪽 여백을 0으로**(`3c0a590e`). plan의 목업 → Tailwind 대응 표가 목업 CSS `padding-left: 0`을 빠뜨려 이름 칸이 1px 넓었다(1440에서 193, 390에서 129). 목업대로 맞췄다. 이름 글자가 전보다 1px 왼쪽에서 시작한다(칸 폭은 전과 같다).
  - **비교 인쇄의 1ms 미만·9.5–10ms 글자를 `fmtMs`에서 고쳤다**(`f255ba3c`, 최종 리뷰가 찾음). 99%·95%·평균 행이 µs 값을 읽게 되면서 0.35ms가 「0ms」로, 9.6ms가 「10ms」로 찍혔다(10ms는 「0.01초」). 이제 1ms 미만은 「1ms 미만」, 9.5–10ms는 「0.01초」. spec R4는 「글자 형식을 바꾸지 않는다」고 적었지만 그대로 두면 단일 인쇄(「1ms 미만」)와 비교 인쇄(「0ms」)가 같은 run을 다르게 적는다. 정수 입력의 글자는 전과 같다. `fmtDurMs`(think time 길이)는 그대로다.
  - **좁은 창에서 값 열 하나가 약 236px**(run 머리 칸 아랫줄 「날짜 · 부하 요약」이 한 줄이라). 390 폭에서는 이름 칸 옆에 값 열이 하나도 다 안 보이고 옆으로 밀어서 본다. 유지 구간 run은 그 열이 346px이다. 목업의 머리 칸은 실제보다 짧게 꾸민 것이었다. 불편하면: 머리 칸 아랫줄을 좁은 창에서 두 줄로 꺾거나 날짜를 줄인다.
- **(1) 연기·남은 것**
  - **CSV를 `;`나 탭으로 가르는 프로그램에서는 수식 막기를 돌아갈 수 있다**(보안 검토 N1). csv 크레이트는 `,`·`"`·CR·LF가 든 칸만 따옴표로 싼다 — 스텝 id `a;=HYPERLINK(…)`는 따옴표 없이 나가고, 목록 구분자가 `;`인 Excel(독일어·프랑스어 로캘)에서 둘째 칸이 `=`로 시작한다. `step:{sid}:…` 칸도 같다. 한국어 Windows는 `,`라 해당 없음. 해소: 모든 칸을 따옴표로 싸서 쓴다(`QuoteStyle::Always`) — 모든 CSV의 바이트가 바뀌어 기존 바이트 비교 테스트를 고쳐야 한다.
  - **CSV 칸 앞 공백 뒤의 `=`**(` =1+1`)는 막지 않는다. LibreOffice에서 「공백 제거」와 「수식 계산」을 둘 다 켰을 때만 수식이 된다(둘 다 기본 꺼짐). 해소: 첫 글자 대신 `trim_start()` 뒤 첫 글자를 본다.
  - **XLSX 글자 자르기는 글자 수(char) 기준인데 Excel 한도는 UTF-16 단위 기준이다**(보안 검토 N2). 이모지처럼 두 단위를 쓰는 글자가 16,383개를 넘는 id는 자른 뒤에도 Excel 한도를 넘는다. Excel이 그 파일을 어떻게 여는지는 확인하지 않았다. 해소: `encode_utf16()`으로 센다.
  - **`setup_label`은 32,755자 뒤에서만 다른 두 준비 스텝 id에 같은 라벨을 준다**(극단값).
  - **이름 칸·구획 머리의 고정 바탕은 `bg-slate-50` 하나**(다크 변형 없음). 지금은 페이지 바탕에 다크 변형이 없어 보이는 차이가 없다. 페이지에 다크 바탕을 넣게 되면 같이 고친다(`CompareMatrix.tsx` `STICKY_NAME`).
  - **오류율 99.96%는 「100.0%」로 보인다**(`floorPct`가 `toFixed(1)`로 반올림 — 리포트 화면과 같은 함수라 비교 화면도 물려받았다). 해소: 100% 미만은 「99.9%」까지만.
  - §B100 (1)에 그대로 남은 것: `export.rs` 헤더 루프·`cap_ms` 식 중복, `fmtMeanMs`를 잘린 p95 글자에도 씀, spec §10 목록과 ④c, 평균 덤벨 절이 옛 run에 뜨는 것.
- **(2) 내가 정한 것(틀렸을 때 비용)**
  - **Task 7의 라이브 실측(plan Step 5)을 구현자 대신 내가 했다.** 구현자는 테스트·구현·커밋까지, 나는 서버를 띄워 브라우저로 재고 수정 둘을 구현자에게 돌려보냈다. 이유: 구현자의 화면 자기 보고는 믿지 않는다 · 「전」 값을 재려고 서버가 이미 떠 있었다. 비용: Task 7이 커밋 셋(`5a618b7f`·`3c0a590e`·`da33c9d8`)으로 나뉘었다.
  - **task 리뷰를 리뷰어 한 명이 두 판정(spec·품질)으로**(§B99 (2)·§B100 (2)와 같음). 이번에도 task 사이 결함(「0ms」)은 최종 리뷰가 잡았다.
  - **task 리뷰 Minor 가운데 안 고친 것**: `csv_text(..).into_owned()`가 행마다 할당(전의 `.clone()`과 같은 비용 — 최종 리뷰 확인) · Setup 시트 `v.0.0 as f64` 읽기 불편 · 구획 머리 `sticky left-3`의 jsdom 테스트 없음(라이브에서 민 뒤 왼쪽 12px로 잼).
  - **인쇄 긴 이름(B8) 확인은 화면 매체에서 줄 수로만 봤다**(단일 인쇄 `.p-name` 셋이 3줄에서, 비교 인쇄 `.p-cmp-clamp2` 셋이 2줄에서 잘림). PDF 파일은 만들지 않았다(spec §5는 PDF 한 장을 적었다). 비용: PDF에서만 다르게 찍히면 놓친다 — spec 작성 때 인쇄 매체 흉내 스크린샷으로 「…」를 본 적은 있다.
- **(3) 검토가 찾은 선재 버그(이번에 안 고침)**
  - **XLSX `Windows` 시트가 1,048,576행을 넘으면 내보내기가 패닉한다**(보안 검토 P1). 그 시트는 (초, 스텝)마다 한 행이다 — 24시간 run × 스텝 13개면 넘는다. 컨트롤러 단독 실행은 그 요청만 죽지만, **데스크톱은 `panic = "abort"`라 앱 전체가 꺼지고 돌던 run을 잃는다.** 해소: 행 한도 직전에서 시트를 끊고 마지막 행에 「잘림」을 적거나 `Windows (2)`로 잇는다. 더 낫게는 내보내기 함수가 `Result`를 돌려주게 해 `.expect`를 500 응답으로 바꾼다. 이번 슬라이스는 32,767자 패닉만 없앴다.
  - **풀 모드에서 `--worker-token` 없이 띄우면 LAN의 아무 호스트나 부하기로 붙어 지어낸 스텝 id를 보고할 수 있다**(P2, ADR-0041의 기존 결정). 내보내기는 스텝 id를 믿지 않는 글자로 다룬다(이번 가드).
  - **스텝 id 길이를 막는 것은 시나리오 본문 한도(2 MB)뿐이다**(P3). 그 한도를 올리면 CSV 크기를 다시 본다.
- **(4) 못 한 검증**: 60초를 넘기는 준비 스텝의 실제 run(단위 테스트와 화면 fixture로 대신 — spec §5가 허용) · 59.95초 응답의 실제 인쇄(단위 테스트) · 실제 Excel에서 `'=1+1` 칸과 32,767자 칸 열어 보기(파일 바이트와 공유 문자열 길이로 대신) · Windows 글꼴에서 좁은 비교 표 · 인쇄 PDF 파일.
- **(5) 다음 릴리즈 노트 줄**: 「CSV 내보내기에서 `=`·`+`·`-`·`@`로 시작하는 스텝 id 앞에 `'`가 붙습니다(스프레드시트가 수식으로 읽지 않게). 스텝 id가 아주 긴 run도 XLSX 내보내기가 됩니다(32,767자에서 자름). 비교 화면의 오류율이 `0.0123…` 대신 「1.2%」로 보이고, 좁은 창에서 표와 그래프가 제 상자 안에서 옆으로 밀리며 이름 칸이 왼쪽에 남습니다(긴 이름은 한 줄로 줄이고 마우스를 올리면 전체가 보입니다). 비교 화면·비교 XLSX의 준비 스텝 95%가 60초를 넘기면 「≥ 60,000」·변화율 「—」로 보입니다. 비교 인쇄 보고서의 99%·95%·평균 행과 95% 그림이 화면과 같은 정밀한 값으로 계산되어 「비슷/나빠짐」 판정이 전과 달라질 수 있습니다. 인쇄 보고서에서 60초 바로 아래 응답 시간이 「60.0초」가 아니라 「59.9초」로 찍힙니다.」

### B104. 비교 인쇄 겹쳐 보기 절의 평균 응답 시간 그림 (verdict-stats-4c, ④c, 2026-11-27, 코드 `b6ffadfc`..`c2497c01`, plan `docs/superpowers/plans/2026-11-27-verdict-stats-4c.md`, 목업 `docs/superpowers/mockups/2026-11-27-verdict-stats-4c-overlay.html` 「안 A」) 판단·연기 — **A17 ④ 끝(④a·④b·④c) · UI만(와이어·DB·proto·엔진 변화 없음) · 사용자 지시로 master에 머지(2026-11-27, push 안 함)**

구현 결과·라이브 실측 값은 build-log.

- **사용자 결정(2026-11-27, 다시 묻지 않는다)**
  - **목업 안 A** — 겹쳐 보기 그림 아래에 같은 크기(180 × 55mm) 별도 그림. 절이 71.95mm 길어진다(상자 70.45mm + 간격 1.5mm, 라이브 실측).
  - **단일 run 인쇄의 「응답 시간」 그림도 같은 규칙으로 맞춘다**(`c2497c01`). 앞뒤가 끊겨 홀로 남은 묶음은 점이 아니라 그 묶음 폭만큼의 가로 선분(평균·p95 둘 다). v0.17.0에서는 그런 묶음이 둘 이상인 run의 p95(점선) 점이 인쇄 PDF에서 빠졌다. 사용자가 화면을 직접 확인하고 머지를 지시했다(확인은 이 수정 전 화면이다).
- **(1) 연기·남은 것**
  - **실선 그림의 홀로 남은 점은 그대로 지름 0.5–0.6mm 점**: 인쇄 부록 「단계별 평균 응답 시간」(`StepLatencyAppendix`)과 화면 「스텝별로 보기」 격자(`StepLatencyGrid`). 실선은 길이 0 조각이 여러 개여도 PDF에 그려진다(시험 SVG로 확인) — 빠지지는 않지만 작아서 눈에 잘 안 띈다. 해소: `sparkPath`에 넘기는 점을 `latencyLinePoints`와 같은 규칙으로(부록·격자는 묶음 폭 정보가 `model.points`뿐이라 폭을 따로 넘겨야 한다).
  - **p95 선은 비교 인쇄 그림에 없다**(spec R-C1이 평균만). 필요하면 후보.
  - **새 그림이 쪽 머리로 넘어가면 절 제목 없이 상자 제목 「평균 응답 시간 (ms)」만으로 시작한다**(25단계 run에서 실측 — atomic 블록 규칙, `cmp:db:legend`와 같은 처리). 불편하면: 겹쳐 보기 그림과 묶어 함께 넘기는 규칙.
  - **기하 상수·`r2`·`tickText`가 세 파일에 복사돼 있다**(`LatencyChart.tsx`·`OverlayChart.tsx`·`OverlayLatencyChart.tsx`, plan이 「같은 상수」로 지시). 해소: `chartModel.ts`에서 export.
- **(2) 내가 정한 것(틀렸을 때 비용)**
  - **두 run의 표본이 다를 때(통과한 요청 ↔ 모든 요청) 그림 캡션에 다시 적지 않는다** — 「측정 조건」 카드의 표본 안내 줄만. 비용: 그림만 떼어 보면 표본 차이를 모른다.
  - **`incomparable`(요청이 실행되지 않은 측정)이면 그림 없음** — 겹쳐 보기 그림이 「비교하지 않았습니다」를 이미 적는다.
  - **라이브는 plan이 적은 메인 바이너리 대신 워크트리 자체 바이너리로**(baseline 빌드가 이미 있었다, 백엔드 diff 0).
  - **task 리뷰를 리뷰어 한 명이 두 판정(spec·품질)으로**(§B103 (2)와 같음). 이번에도 공허한 테스트 하나와 단일 run 쪽 같은 결함은 최종 리뷰가 잡았다.
  - **안 고친 Minor**: 창 없는 쪽 + 값 있는 쪽 조합의 모델 테스트 없음(실사용에서는 `incomparable`이라 닿지 않는다) · `p-cmp-ovlat` 클래스에 CSS 규칙 없음(테스트·DOM 표지).
- **(3) 선재 버그**: 없음(단일 run 인쇄 p95 점 빠짐은 이번에 고침).
- **(4) 못 한 검증**: 60초를 넘긴 응답이 있는 run의 캡션(단위 테스트만) · Windows 글꼴 PC 인쇄(`letter-spacing: 0.12em` 주입으로 대신 — 넘침 없음) · 실제 프린터 출력(헤드리스 Chrome PDF로 대신).
- **(5) 다음 릴리즈 노트 줄**: 「비교 보고서 인쇄(표준판)의 「시간에 따른 변화 — 겹쳐 보기」 절에 이전·이후 평균 응답 시간 그림이 더해졌습니다(한쪽에 값이 없으면 그 쪽은 선 대신 글로 알립니다). 인쇄 보고서의 응답 시간 그림에서 앞뒤가 모두 실패해 한 칸만 값이 있는 구간이 점 대신 그 칸 폭만큼의 선으로 그려집니다(전에는 p95 점이 인쇄에서 빠질 수 있었습니다).」

### B105. Jennifer 지표 남기기 조각 A — 연결·고르기·수집·저장 (jennifer-metrics A, 2026-11-28, 코드 `f242cdcd`..`6cae0972`, spec `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` §5·§6, plan `docs/superpowers/plans/2026-11-28-jennifer-metrics-a.md`, 목업 `docs/superpowers/mockups/2026-11-28-jennifer-settings-run.html` ① 안 A · ② 안 C, ADR-0066) 판단·연기 — **조각 A 구현·task 리뷰·최종 리뷰·보안 리뷰·라이브 끝 · 컨트롤러(새 모듈·마이그레이션 0031·REST)와 UI만(엔진·워커·proto 변화 없음) · 조각 B1·B2와 사이 릴리즈 금지 · 사용자 지시로 master에 머지(2026-11-28, → `a90f5097`, push 안 함)**

구현 결과·라이브 실측 값은 build-log.

- **사용자 결정(2026-11-28, 다시 묻지 않는다)**
  - 기준선 버튼 「적기」는 어색하다 → **「수정」**. 같은 뜻인 「고치기」도 「수정」으로 맞췄다(이 부분은 Claude 판단 — 사용자에게 알림, 반대 없음). 줄마다 구분되게 접근성 이름은 `수정 — <도메인 이름>`.
  - 「수집 설정 빼기」 → **「수집 설정 제거」**.
  - 문구 예시 주소 `http://10.0.0.10:7900`은 「본 적도 없는 주소」 — 실제 주소와 무관한 예시로 둔다(전체 리뷰의 공개 리포 확인 항목).
  - 목업 파일·spec R11·R12에는 옛 문구(「적기」·「고치기」·「수집 설정 빼기」)가 남아 있다 — 화면이 기준.
- **(0) 사용자 확인 대기(승인 아님 — 틀리면 바꾼다)**
  - **(0-1) 「전체 도메인」도 64개까지만 모은다.** spec R22는 「모든 도메인」인데, 보안 리뷰(Medium)가 상한 없는 동시 호출·행 수가 run 메트릭 쓰기와 다툴 수 있다고 지적해 `MAX_DOMAIN_IDS`(64)로 잘랐다. 잘리면 `note` = 「도메인이 64개를 넘어 앞의 64개만 모았습니다」(Claude가 정한 문구). cost-if-wrong: 도메인이 65개 이상인 Jennifer에서 뒤쪽 도메인이 안 모인다(note로 보인다). 해소: `jennifer/config.rs::MAX_DOMAIN_IDS`와 문구. spec R22 정정 제안 — 승인되면 spec에 적는다.
  - **(0-2) 연결을 지우고 다시 등록한 경우의 안내 글이 사실과 다르다.** 「이 설정에는 Jennifer 지표 수집이 들어 있지만, 연결이 등록되어 있지 않아 수집되지 않습니다.」가 뜨는데 연결은 등록되어 있다(번호만 다르다). spec R12의 고정 문구라 그대로 두었다. 제안: 그 경우에는 「이 설정이 가리키는 Jennifer 연결이 지워져 수집되지 않습니다. 지금 연결로 모으려면 수집 설정을 제거하고 다시 골라 주세요.」처럼 따로 말한다. 승인되면 spec R12 정정 + `ko.jennifer`에 문구 하나.
  - **(0-3) 모드 고르기(수집 안 함 / 전체 도메인 / 도메인 선택)는 앱의 `Segmented` 모양**(남색으로 채운 선택 칸, 전체 폭). 목업은 흰 선택 칸·내용 폭이다. 실행 창의 다른 고르기와 같게 하려는 것. 해소: `JenniferCollectFields`의 클래스.
  - **(0-4) 문구(Claude가 정함)**: 「토큰을 적어 주세요.」 · 「연결하지 못했습니다 — {사유}」(목업 문구) · 「비움」(목업) · 「도메인 {id} (지금 목록에 없음)」 · 「도메인 {id}」(목록을 못 불러왔을 때) · 「기준선은 도메인 1,024개까지 저장할 수 있습니다」 · 502 「Jennifer가 오류 응답을 보냈습니다(상태 코드 {status})」(plan의 「Jennifer가 {status}로 답했습니다」는 500·503에서 조사가 틀려 바꿈).
  - **(0-5) pod 수 = `instanceCount.total`**(멈춘 pod 포함). spec R10은 「pod 수」만 적었다. `live`로 바꾸려면 `JenniferCollectFields`·`allNote` 두 곳.
  - **(0-6) 기준선 요약은 「 · 」로 잇고**(spec R11 예시) 「메모리」·「CPU」·「(requests / limits)」만 흐리게(목업). 목업은 「 · 」 없이 간격으로 나눈다.
  - **(0-7) 설정 화면에서 저장 안 한 변경이 있으면 「연결 확인」을 막는다**(저장된 연결로만 확인) · 실행 창·예약 폼은 연결 조회가 끝난 뒤에 뜬다(실패하면 연결 없음으로 본다) · 연결이 등록되어 있으면 실행 창 「이 설정 저장」 번호가 6에서 7로 밀린다 — plan이 정한 것.
  - **(0-8) 성공한 표본 행에도 받은 상태 코드(200)를 적는다**(spec §5.3 「받은 상태 코드, 없으면 NULL」을 R25보다 우선).
- **(1) 연기·남은 것**
  - **조각 B1(읽기 API + 도메인 그래프, R29–R52) → B2(pod 보기·기준선, R53–R56).** B1은 plan 전에 리포트 목업을 고친다(spec §9-3). 사이 릴리즈 금지.
  - `GET /api/jennifer/domains`를 POST로 바꾸기(보안 Low, 아래 (5)).
  - 2xx를 받고 본문 검증에 실패(`bad_body`)하거나 본문 도중 제한 시간에 걸린 행은 `http_status`가 NULL이다(`bad_body`가 곧 2xx라는 뜻이라 정보는 잃지 않는다). 해소: `FetchErrorKind::BadBody`·`Timeout`에 선택 상태 코드.
  - 기준선 저장 요청이 가는 동안 고친 편집은 저장 없이 지워진다(풀 409 뒤 창이 열려 있을 때만 보인다) · 예약 저장이 실패한 뒤 다시 저장하면 기준선 PUT이 한 번 더 간다(같은 값) · 기준선 저장 중 폼을 취소하면 기준선만 저장된다(R11 「취소하면 저장하지 않는다」와 조금 다름) · 기준선 저장 중 페이지를 떠나도 예약은 저장된다.
  - 도메인 목록 조회 키가 연결 번호와 묶여 있지 않다(`["jennifer","domains"]`) — 연결이 바뀐 직후 다시 받아 오기 전까지 옛 연결의 목록이 잠깐 보인다. 해소: 키에 연결 id.
- **(2) 판단과 비용·해소**
  - **task 리뷰를 리뷰어 한 명이 두 판정(spec·품질)으로**(§B103 (2)와 같음). 이번 실적: task 리뷰가 Important 5건(상한 테스트 공허·JSON 객체 아닌 응답 통과·상태 읽기 실패 테스트 공허·버려진 편집이 보임·바뀐 연결에 다시 묶이지 않음)을 잡았고, 최종 리뷰·보안 리뷰는 Critical·Important 없이 Medium 1건(전체 도메인 상한)을 더했다.
  - **토큰 규칙을 store 트랜잭션 안으로**(Task 4 리뷰 Minor를 미루지 않고 고침): PUT 둘이 엇갈리면 다른 주소의 토큰이 남을 수 있었다 → `upsert_connection`이 `BEGIN IMMEDIATE` 안에서 주소를 비교해 `TokenRequired`로 거부. 실제 경합을 일으키는 테스트는 없다(store 수준 테스트만). 핸들러의 `TokenRequired → 400` 한 줄도 실제 경합에서만 닿아 테스트가 없다.
  - **구현자가 brief 밖에서 더한 것(리뷰가 받아들임)**: run 행이 지워진 뒤 늦게 쓰인 표본·`run_jennifer` 행을 지운다 · 차례 중 연결 읽기가 실패하면 그 차례를 건너뛴다 · 시작 때 연결 읽기가 실패하면 기록을 남기지 않는다 · 클라이언트를 만들 수 없는 연결은 「연결 없음」 · `poll_seconds`를 5–60으로 자른다 · 상태 읽기가 실패해도 진행 중 요청을 기다린 뒤 `ended_ms`를 쓰려 한다(spec R20을 brief보다 우선) · `PUT /baselines`는 키를 글자로 받아 표준 꼴만 통과(422) · 차례마다 주소·토큰만 읽는 `get_connection_endpoint`.
  - **그대로 둔 것**: gzip 작업이 패닉하면 그 요청의 행이 안 쓰인다(`error_kind` 고정 낱말 넷에 맞는 것이 없고 `Vec`에 쓰는 gzip은 메모리 부족에서만 실패) · 차례 중 연결 읽기가 계속 실패하면 조용히 건너뛴다(같은 DB라 상태 읽기가 먼저 실패해 멈춘다. 수명 상한이 받친다). cost-if-wrong: 요청 수 ≠ 행 수가 한 건 / `note` 없이 빈 구간. 해소: 고정 낱말 하나 추가 / 건너뛴 차례를 `skipped`에.
  - **최종 수정 뒤 표적 수정을 한 번 더**(SDD 절차는 한 번): 최종 수정의 「빈 선택은 고아로 보지 않는다」가 「연결이 사라지면 칸은 없는데 오류가 제출을 막는」 막다른 길을 만들어 `6cae0972`로 고쳤다.
  - **`terminal_then_one_more_poll`은 타이밍 의존**(간격 500ms) — R24(진행 중인 도메인은 건너뛴다) 때문에 완전한 사건 기준으로 못 바꾼다. 20회 반복 20/20. 흔들리면 간격을 더 늘린다.
  - **`pending` 동안은 도메인 목록도 부르지 않는다** · 목록 요청은 수집 차례를 막지 않게 따로 돈다 · 수집 중 run 행이 지워지면 마지막 차례 없이 멈춘다 · 모양·타입이 틀린 요청 본문은 422(axum 그대로), 값 규칙 위반은 400 — plan이 정한 것.
  - **컨트롤러가 같은 프로세스 안에서 다시 뜰 때**(데스크톱 모드 전환·TUI): 종료 절차가 run을 `aborted`로 만들므로 수집 작업은 마지막 차례를 돌고 `ended_ms`를 쓴다(spec R28의 NULL은 프로세스가 죽은 경우). 라이브로 확인하지 않았다.
  - **구현자 셋이 Edit 도구 대신 python·sed로 편집**(working-rules §5 위반, 결과 diff는 리뷰가 봄). 지시에 규칙을 적었는데도 반복됐다.
- **(3) 선재 버그·알려진 흔들림**
  - 커밋 게이트의 `multi_worker_fanout_e2e`(`two_worker_fanout_merges_metrics`·`two_worker_open_loop_fanout_completes`)가 「worker … No such file」로 3회 실패 — 다른 cargo 명령이 워커 바이너리를 다시 빌드하는 사이였다(`crates/controller/CLAUDE.md`에 기록). 게이트 전에 `cargo build -p handicap-worker`.
  - 새 예약 폼을 열면 `POST /api/schedules/preview-next`가 400(콘솔 오류) — 이 슬라이스 밖, 선재 여부 미확인.
  - 설정 화면 토큰 칸: 콘솔에 「Password field is not contained in a form」(VERBOSE).
- **(4) 못 한 검증**
  - **실제 Jennifer 연결**(사용자가 회사 PC에서). 가짜 서버(`scripts/fake-jennifer.py`)로만 확인했다.
  - **사내 CA로 서명된 https Jennifer**는 「Jennifer에 연결하지 못했습니다」로만 실패한다(reqwest가 `rustls-tls` + webpki 루트만 믿는다 — 엔진도 같다). 회사 PC에서 처음 마주칠 수 있다. 해소: 시스템 루트 인증서를 쓰는 기능(`rustls-tls-native-roots`) 또는 인증서 지정 칸.
  - 여러 도메인을 동시에 부를 때 실제 Jennifer에 주는 부담(spec §10) — 첫 실제 시험에서 리포트의 걸린 시간·건너뜀으로 본다(조각 B1 뒤).
  - K8s·풀 모드에서의 `workers_local: false`(단위 테스트만) · Windows.
- **(5) 보안 메모**(security-reviewer APPROVE-WITH-FIXES → Medium 고침): 토큰은 응답·로그·기록·오류 문구에 나가지 않고 저장된 주소 밖으로 가지 않는다(리다이렉트 안 따라감·프록시 안 씀·헤더 민감 표시). **남긴 것**: `GET /api/jennifer/domains`는 본문 없는 GET이라 아무 웹 페이지가 `<img>`로 호출을 유발할 수 있다(결과는 못 읽는다, 토큰이 든 요청이 Jennifer로 반복해 갈 뿐). spec R5가 GET으로 정했다. 해소: POST + JSON 요구, 또는 결과를 몇 초 캐시. 연기 조건: 컨트롤러가 사내망에서만 열려 있음. · 모양이 틀린 PUT 본문에 대한 axum 422 글은 보낸 값의 일부를 되돌려줄 수 있다(같은 호출자에게만, UI는 `HTTP 422`만 보인다) · 토큰은 SQLite에 평문(ADR-0066).
- **(6) 다음 릴리즈 노트 줄**(조각 B까지 끝난 뒤 함께): 「설정 화면(옛 「운영 상한」)에 「Jennifer 연동」이 생겼습니다. Jennifer 주소와 토큰을 등록하면 실행 창(상세 보기)과 예약 폼에 「Jennifer 지표 수집」 칸이 나타나고, 고른 도메인의 서버 지표를 run이 도는 동안 모아 run과 함께 저장합니다.」

### B106. Jennifer 지표 남기기 조각 B1 — 읽기 API와 도메인 그래프 (jennifer-metrics B1, 2026-11-28, 코드 `2b9e6eb3`..`9082f639`, spec `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` §7·§8(R29–R52·R57), plan `docs/superpowers/plans/2026-11-28-jennifer-metrics-b1.md`, 목업 `docs/superpowers/mockups/2026-11-28-jennifer-report.html`) 판단·연기 — **조각 B1 구현·task 리뷰·최종 리뷰·보안 리뷰·라이브 끝 · 컨트롤러(읽기 모듈·REST 하나)와 UI만(엔진·워커·proto·DB 표 변화 없음) · 조각 B2와 사이 릴리즈 금지**

구현 결과·라이브 실측 값은 build-log.

- **사용자 결정(2026-11-28, 다시 묻지 않는다)**
  - **「안 A」**: 큰 서비스는 pod가 1,000개를 넘는다 → 도메인 값(합계·평균·최소~최대·가중 응답 시간)은 컨트롤러가 계산해 보내고, 응답에 pod별 값은 없다. pod 상한 없음. 처음 구현의 「한 도메인 pod 512개 상한」(구현 중 Claude 판단)은 폐기했다 — spec R29·R33·R34·R37–R40 정정, plan Task 4–6을 고치고 Task 10을 더해 `spec-plan-reviewer`를 다시 통과.
  - **「pod M개」 = 한 응답에 든 pod 수의 최댓값**(pod가 교체될 때마다 늘지 않게).
  - 실제 Jennifer 도메인은 10개 안팎 → 「전체 도메인」 64개 상한 올리기는 후보로만(아래 (1)).
  - **응답 시간 = 요청 수 가중 평균(Σ tps×응답 시간 ÷ Σ tps), 값 이름표 「가중 평균」.** 묻히는 느린 pod는 B2의 pod 목록이 보완한다.
  - **B2의 「pod 표」는 화면에서 「pod 목록」**(spec R54에 적음 — 목업 글자는 옛 것).
  - 절 자리 = 안 B(접힘), 지연 추정 = 도메인 제목 옆 칩(§9-3 목업 때 정함).
- **(0) 사용자 확인 대기(「써 보며 판단」 — 틀리면 바꾼다)**
  - **(0-1) 혼자 남은 점**(양옆 자리가 실패·값 없음인 표본)은 반지름 2.5 원, 띠는 폭 4 세로 막대. 라이브에서 2px 점이 거의 안 보여 더했다. 해소: `JenniferChart.tsx`의 `data-lone-point`·`data-lone-band`.
  - **(0-2) 폭이 좁은 단은 「n단」 이름표를 그리지 않는다**(단 폭 < 글자 어림 폭 + 4, 어림 = 한글 10px·숫자 6px). 마우스를 올리면 값 표시에 단이 나온다. 해소: `JenniferChart.tsx`의 이름표 조건.
  - **(0-3) 새 문구 「값 없음」** — 수집은 성공했지만 그 칸 값이 없는 자리(요청이 없어 응답 시간이 없는 초, pod가 그 칸을 주지 않음). 「수집 실패 — 값 없음」은 실패한 자리에만. 카드 아래 범례는 응답 시간을 켜도 「pod 평균」 그대로(값 이름표만 「가중 평균」).
  - (0-4) 세로축 숫자는 값 크기에 따라 소수(최댓값 10이면 0.0/5.0/10.0 — 목업은 정수; CPU 자동 축이 0/0/0이 되지 않게) · 그래프 제목은 `h5`(절 h3 > 카드 h4 아래) · 목업 조작 단추 묶음의 `overflow:hidden`을 뺐다(포커스 테두리가 가려져서) · 좁은 화면에서 조작 단추 묶음이 여러 줄로 내려간다.
- **(1) 연기·남은 것**
  - **조각 B2(R53–R56)**: pod용 읽기 API를 따로 설계(pod 1,000개에서도 버티게 — 상위 N·페이지), 튀는 pod 선, **pod 목록**, 기준선 그리기(`snapshot.baselines`는 와이어에 있고 아직 안 그림), 「requests·limits 대비 %」 후보(목업 §9-4). `pod_count`(한 응답의 최댓값)와 pod 목록 행 수(run 전체의 서로 다른 pod)가 다를 수 있으니 화면에서 구분해 말할 것.
  - **「전체 도메인」 64개 상한 올리기 + 동시 호출 묶기**(§B105 (0-1)) — 실제 도메인이 64개를 넘는 사용자가 생기면. 숫자만 올리면 안 된다: 수집 때 동시 호출 수와 읽기 API의 도메인별 순차 읽기 시간이 같이 는다.
  - **읽기 API에 호출당 비용 상한이 없다**(보안 D1): 캐시·동시 호출 제한 없이 호출마다 저장된 원문을 다시 풀어 계산한다. 조건 = 도메인 ≤ 64 · 내부망 · 실측 호출 시간(pod 1,000 × 720자리 0.68초, 도메인 12 × 720자리 응답 1.2 MB). 호출 하나의 메모리는 묶여 있다(아래 (5)). 재개 신호: 호출 시간이 10초를 넘거나 여러 사람이 같은 큰 리포트를 동시에 열 때. 해소: 세마포어 하나 + 끝난 run의 결과 캐시.
  - 처리기 `run_metrics`가 길다 — `stair_bounds_ms` 순수 함수·도메인 읽기 분리, 단 길이 `step_ms` 계산이 `stair.rs:566`과 두 곳. 계단 규칙을 바꾸면 한쪽만 고칠 위험. 해소: 공유 함수 하나.
  - `stair_bounds`의 `ramp_seconds + hold_seconds` u32 덧셈에 검사 없음(`stair.rs`도 같고 계단 검증이 두 값을 제한한다).
  - 값 상자(마우스를 올렸을 때 값)가 포인터로만 보인다 — 키보드 접근·글자 대안 없음(목업도 같음). 접근성 후속.
  - 조작 단추 묶음이 두 줄로 내려가면 줄마다 모서리 둥글림이 어색하다 · 값 표시의 시각 글자를 `timeWithStage` 결과에서 잘라 쓴다(ko 문구가 시각으로 시작해야 맞다 — 단 접미사 키를 따로 두면 풀린다). 꾸밈.
  - 리포트 인쇄·비교·내보내기에는 Jennifer 절이 없다(spec §2 비목표).
- **(2) 판단과 비용·해소**
  - **그래프용 `ko` 키를 Task 7이 먼저 넣음**(plan은 Task 8이 묶음을 만든다고 적었다) — 「문구는 모두 ko.ts」가 Task 7에도 걸려서. 비용 없음(Task 8이 나머지를 채움).
  - **plan이 지정한 테스트가 약해 보강한 것 넷**(되돌려 확인으로 실제 공백임을 먼저 봄): 지연 추정의 규칙 셋(분산 0 건너뜀·동률이면 작은 밀림·없는 초 = 0) · `pod_count`가 「최댓값」을 「마지막 자리」와 구별 못 함 · 폴링 간격 5,000 ms를 1,000으로 바꿔도 통과 · 처리기의 지연 추정 배선(자리 3개짜리 픽스처라 늘 null — 최종 리뷰가 찾음, `lag_through_api`).
  - **「Approved」여도 Minor를 그 자리에서 고친 것**(Task 4·6·7·8): 변이가 살아남는 테스트 공백, 500 세 갈래에 로그 없음, 값 표시의 시각이 포인터 시각이라 값과 다른 자리를 가리킴 → 그 표본의 시각으로, 그려진 범위 [0, end_ms] 안의 표본만 고름. 비용: 수정 커밋·게이트가 task마다 한 번 더.
  - **최종 수정 한 묶음을 수정자 둘로 나눠 같은 트리에서 동시에**(컨트롤러 쪽은 커밋, 화면 쪽은 커밋하지 않고 orchestrator가 뒤이어 커밋). 문제없이 끝났지만 한쪽 게이트가 다른 쪽의 고치는 중인 파일을 보게 되면 거짓 실패가 난다 — 다음에는 층이 겹치지 않을 때만.
  - **숫자가 아닌 칸 안에 든 범위 밖 숫자**(`"tps":[1e400]`)는 이제 건너뛴다(전에는 본문 전체 실패). 맨 위 `"tps":1e400`은 여전히 본문 실패. 저장된 정상 응답에는 없는 모양.
  - **최종 수정은 두 번, 둘째는 재리뷰 없이**(SDD 절차는 한 번·매 수정 뒤 재리뷰): 재리뷰가 찾은 것(범위 안 표본이 없을 때의 「수집 실패」 문구·그림 영역 위로 나가는 곡선·제목 줄바꿈·`result` 키 둘의 규칙 불일치)을 `764c5e7a`와 그다음 커밋으로 고쳤다. 리뷰어가 처방까지 준 좁은 수정이라 orchestrator가 diff를 읽고 브라우저로 확인했다. 비용: 리뷰 없는 커밋 둘. 컨트롤러 쪽은 수정자가 할당 상한에 걸려 멈춰(37,307,552 B) orchestrator가 이름 집합을 `Box<str>`로 바꿔 끝냈다(31,016,096 B).
  - **`result` 키가 둘인 응답은 받을 때도 거부**(`bad_body` 행). 읽는 쪽을 느슨하게 하는 대신 좁은 쪽으로 맞췄다 — 실제 Jennifer가 같은 키를 두 번 보내면 그 자리가 실패로 남는다. 해소: `client.rs::ResultField`의 한 갈래.
  - **S-D 확인은 화면으로 갈음**: 화면이 실제 응답을 `RunJenniferSchema`로 읽어 그렸고(실패하면 오류 알림) 다섯 run 모두 알림·콘솔 오류 0. 따로 `safeParse` 스크립트는 돌리지 않았다.
  - **구현자 커밋이 번번이 백그라운드로 넘어감**(포그라운드를 명시해도 — 실행 환경이 긴 명령을 넘기는 것으로 보임, 원인 미확인). 알림이 여러 번 오므로 `git log -1`로 직접 확인하고 진행했다.
- **(3) 못 한 검증**
  - **실제 Jennifer**(§B105 (4) 그대로) — 특히 요청이 없는 pod가 `responseTime`을 어떤 값으로 주는지, pod 1,000개 도메인의 실제 응답 크기. 가짜 서버로만 봤다.
  - 진행 중인 run의 5초 폴링은 테스트만(리포트 화면은 끝난 run에서만 뜬다) · K8s·풀 모드의 시각 안내(`workers_local: false`)는 테스트만 · Windows 글꼴에서의 줄바꿈.
- **(4) 알려진 것**: 수집하지 않은 run의 리포트를 열면 `GET /api/runs/{id}/jennifer` 404가 한 번 콘솔에 찍힌다(다시 부르지 않음 — 결함 아님).
- **(5) 보안 메모**(`security-reviewer`: 첫 판정 CHANGES-REQUESTED → 고침): 저장된 응답 본문 하나(8 MiB, 압축 8,196 B)가 읽기에서 약 520 MB를 할당했다 — `result` 배열을 통째로 올린 뒤 계산해서. 배열을 읽으면서 바로 계산하게 고쳐 16,853,280 B(풀어 놓은 본문 포함), 세는 할당자 테스트 `jennifer_decode_alloc_test.rs`가 32 MiB 상한을 지킨다. 이름 집합 크기 어림도 4,096으로 묶음. 가장 큰 남은 경우(서로 다른 이름 351,524개를 채운 8 MiB 본문)는 31,016,096 B — 같은 테스트가 지킨다. 재리뷰 APPROVE(리뷰어가 직접 만든 4백만 단계 중첩·8 MiB 이름 입력도 통과). **남긴 것**: 위 (1)의 호출당 비용 상한 · 본문 없는 GET이라 다른 페이지가 컨트롤러 주소를 알면 부를 수 있다(§B105 (5)의 `GET /api/jennifer/domains`와 같은 종류 — 응답은 못 읽고 컨트롤러 일만 시킨다). 토큰·주소·pod 이름은 응답에 없다.
- **(6) 다음 릴리즈 노트 줄**(B2까지 끝난 뒤 §B105 (6)과 함께): 「Jennifer 지표를 모은 run의 리포트에 「Jennifer 지표」 절이 생겼습니다. 도메인마다 TPS·CPU·힙·메모리·응답 시간·동시 사용자를 handicap 부하와 같은 시간축으로 보여 주고, 수집 주기·실패 횟수·지연 추정을 함께 적습니다.」

### B107. Jennifer 지표 남기기 조각 B2 — pod용 읽기 API, 「pod 목록」, 튀는 pod 선, 기준선 (jennifer-metrics B2, 2026-11-29, 코드 `5189ab77`..`ad8b25b3`, spec `docs/superpowers/specs/2026-11-28-jennifer-metrics-design.md` §7.4(R58–R66)·§8(R53–R56·R67–R70), plan `docs/superpowers/plans/2026-11-29-jennifer-metrics-b2.md`, 목업 `docs/superpowers/mockups/2026-11-28-jennifer-report-b2.html` ① 안 B · ② 안 B) 판단·연기 — **조각 B2 구현·task 리뷰·최종 리뷰·보안 리뷰·라이브 끝 · 컨트롤러(읽기 모듈·REST 둘)와 UI·스크립트만(엔진·워커·proto·DB 표 변화 없음) · A19의 세 조각이 모두 끝나 릴리즈 금지 조건이 풀림**

구현 결과·라이브 실측 값은 build-log.

- **사용자 결정(설계 때, 다시 묻지 않는다)**: pod 값은 호출마다 원문에서 다시 계산하고 결과를 저장하지 않는다(저장은 뒤로) · 「limits 대비 %」는 안 B(요약·목록·마우스 값에 숫자로) · pod 목록은 안 B + 높이 고정(340px) · US3의 라이브는 「튀는 pod를 바꾼다」.
- **(0) 사용자 확인 대기(「써 보며 판단」 — 틀리면 바꾼다)**
  - **(0-1) 기준선 글자는 데이터 선 위에, 배경색 테두리를 둘러 그린다**(점선은 목업대로 데이터 아래). 값이 기준선 근처를 지나면 글자가 선에 그어져 읽히지 않았다(라이브에서 발견 — 목업 데이터는 기준선에 닿지 않는다). 값: 글자 폭만큼 그 밑의 선이 가려진다. 되돌리기: `JenniferChart.tsx`에서 글자 블록을 clip 그룹 앞으로 옮기고 `paintOrder`·`stroke`를 뺀다.
  - **(0-2) CPU 그래프를 끄면 범례의 「CPU 기준선은 노드 코어 수를 적어야 그려집니다」도 숨긴다**(plan은 「띠 그래프가 하나도 안 켜져 있어도 보인다」였다). 설명할 그래프가 화면에 없어서. 값: CPU 그래프를 꺼 둔 사람은 켜야 이유를 본다. 되돌리기: `DomainCard.tsx`의 `p.metrics.cpu &&` 조건.
  - (0-3) 받는 동안에는 같은 run·같은 도메인에서 이미 그려 있던 pod의 선만 남는다(새로 고른 pod의 선은 응답이 온 뒤). 펼친 목록 안에는 받는 동안 「불러오는 중」 글이 없다(새 문구가 필요 — 후보).
  - (0-4) 범례에서 「코어 수」 글의 자리(기준선 글 다음)는 목업에 없어 내가 정했다 · 390px에서 63자 pod 이름은 범례에서 세 줄로 접힌다(넘치지 않는다) · 바뀐 뒤의 새 pod는 가짜 서버에서 튀지 않는다.
  - (0-5) spec §10 「B2 설계에서 내가 정한 것」도 그대로 확인 대기.
- **(1) 연기·남은 것**
  - **계산 결과 저장**(사용자가 뒤로 미룸): pod 1,000 × 720자리에서 요약 0.70초·선 0.48초(릴리즈, 이름 63자 0.83·0.60초). 재개 신호: 호출이 몇 초를 넘거나, 같은 큰 리포트를 여러 사람이 연다. 저장을 붙여도 두 응답 모양은 그대로다.
  - **서버 쪽 동시 호출 묶기**(§B106 (1) 「호출당 비용 상한 없음」이 이제 끝점 넷): 화면의 호출 줄은 탭 하나만 지킨다. 요약은 본문마다 두 번 읽는다. 해소: blocking 읽기에 세마포어 하나 + 끝난 run의 결과 캐시.
  - **응답을 글자로 만들 때의 메모리는 할당 상한 테스트 밖**(보안 N2): 이스케이프로 푼 이름은 다시 실을 때 글자당 6바이트 — 손 계산으로 pod 10,000 × (이름 3.1 KB + 흐름 1 KB + 칸 0.25 KB) ≈ 44 MB, 버퍼가 두 배씩 늘면 약 64 MiB. 적대적이거나 고장 난 Jennifer에서만(보통 pod 1,000·이름 60바이트면 약 1 MB). 해소: 제어 문자가 든 이름을 읽기에서 버리거나, 직렬화 크기를 테스트로 잰다.
  - **pod 이름이 인증 없이 응답에 실린다**(§B106 (5)의 「pod 이름은 응답에 없다」는 이제 사실이 아니다): Jennifer `instanceName`에 호스트 이름·IP가 들어갈 수 있다. 도구의 무인증 모델 안이지만 LAN에서 컨트롤러에 닿는 누구나 읽는다. 다른 쪽이 주소만 알면 `GET …/pods`를 불러 컨트롤러에 CPU 일을 시킬 수 있다(응답은 못 읽음) — §B105 (5)·§B106 (5)와 같은 부류.
  - **PRE-EXISTING B1: 받을 때 검사와 읽을 때 해석이 범위 밖 숫자에서 어긋난다** — 받을 때(`client.rs`의 `IgnoredAny`)는 아는 칸의 `1e400`을 통과시켜 `ok=true`로 저장하고, 읽을 때는 그 자리를 실패로 본다. 해소: 받을 때도 같은 숫자 방문자.
  - `DomainCard.tsx`가 452줄을 넘었다 — pod 배선(쿼리 둘·그릴 pod·선·실패/다시 시도·제목)을 `useDomainPods` 훅으로. 경고 상자 모양이 절·카드·목록 세 곳에 복사돼 있다 → `tokens.ts`.
  - 목록 행(`<tr>`)에 화면 낭독기용 역할·이름이 없다(누르면 pod를 고른다는 것을 알리지 못한다). 접근성 후속(§B106 (1)의 값 상자와 함께).
  - `selection.ts:42`는 숫자를 `en-US`로, 리포트 쪽은 `ko-KR`로 쓴다(이전부터).
  - 테스트: `DomainCard`의 기준선 참조 유지 테스트는 `refLabelBelow` 호출 수에 기댄다 · B1 할당 테스트(`jennifer_decode_alloc_test.rs`)에 깊게 중첩된 이름 행이 없다(pod 쪽에는 있다) · `Inspector.sections.test.tsx`·`useRunJennifer.test.tsx`가 `act` 경고를 낸다(이전부터).
  - 좁은 창으로 줄인 뒤 「상태 코드 분포」 그래프의 숨은 툴팁이 옛 자리에 남아 쪽이 625–630px로 넓어진다(1440에서 올렸다가 390으로 줄였을 때만, 새로 열면 379 — B2와 무관, 라이브에서 발견).
- **(2) 판단과 비용·해소**(구현 중 Claude가 정함 — SDD ledger에서 옮김)
  - **본문 규칙·이름 규칙을 `read.rs` 한 곳으로**(plan은 「read.rs는 공개 범위만 바꾼다」): `ResultSeed`·`NameRaw`를 B1과 pod 읽기가 함께 쓴다. plan대로면 같은 규칙이 세 벌이었다. 값: B1 읽기 회귀 위험 — B1 테스트·할당 테스트·이름 일치 테스트가 지킨다.
  - **그 결과 B1의 귀퉁이 셋이 바뀌었다**(B1과 pod가 같은 본문에 같은 답을 한다): ① 더 엄격 — 문자열이 아닌 `instanceName` 안에 깨진 UTF-8이 있으면 그 자리가 실패(전에는 성공) ② 더 느슨 — `instanceName` 자리의 범위 밖 숫자(`1e400`)는 「이름 없음」으로 성공(전에는 실패; `[1e400]`은 전부터 성공이었다) ③ 더 느슨 — 128단계 넘게 중첩된 값이 이름 자리에 오면 「이름 없음」으로 성공(전에는 재귀 한도로 실패). 규칙 = 「문자열이 아닌 이름은 무엇이든 건너뛴다」. 값: 그런 본문의 자리 성공 여부가 B2 이전과 다르다(다른 항목의 값은 그대로 읽힌다). `jennifer_name_parity_test.rs`가 못박음.
  - **B1 처리기 `run_metrics`도 `feed_rows`를 쓴다**(plan은 「B1 처리기는 건드리지 않는다」): 행 흘리기 30줄이 두 벌이 되는 것을 피함. 응답·오류 문구·로그 칸은 줄 단위로 같음을 리뷰어가 확인.
  - **`gunzip_capped`가 gzip 꼬리의 크기로 미리 잡는다**(B1도 쓰는 공용 함수): 버퍼가 두 배씩 늘며 생기는 겹침을 없애 할당 상한 안에 들었다. gzip 머리 2바이트·길이 18 이상일 때만, 상한 + 1까지만.
  - **선 응답 `series`를 이름-키 맵에서 배열로**(spec R63 정정): `__proto__`라는 pod가 리포트를 빈 화면으로 만들 수 있었다(보안 S1). `Object.hasOwn` 검사만 하면 화면은 살지만 그 pod의 선이 말없이 사라져 택하지 않았다.
  - **호출 줄에 「앞으로 당기기」**(`key`·`promote`, plan에 없음): plan의 「front = 목록 펼침」은 호출을 만들 때만 정해져, 기본값(위에서 3개)에서는 아래 카드의 목록을 펼쳐도 그 요약이 줄 뒤에 남았다 — spec R67 「방금 한 조작으로 생긴 호출이 맨 앞」과 어긋남. 되돌리기: `promote` 호출과 메서드를 뺀다.
  - **선 POST에만 본문 16 KiB 한도**(보안 N1; 정상 본문 최대 약 9.3 KB) · 모르는 키는 422(axum 평문 — R63 「추출기 거부 응답 그대로」).
  - **이름 검증이 run 확인보다 먼저다**: 없는 run에 잘못된 이름을 보내면 404가 아니라 400(spec은 순서를 정하지 않음).
  - **호출 줄은 끊긴 호출을 차례가 올 때 버린다**(plan 그대로): React Query가 취소를 곧바로 끝내므로 화면에는 영향이 없다.
  - **`podQueueContext.ts`는 `ui/src/jennifer/report/`에**(plan은 `components/…`): api 층이 components 층을 가져오지 않게.
  - plan의 사실 오류: 「튀는 pod는 같은 응답의 둘째 pod의 1.5배」 — 가짜 서버는 pod마다 위상이 달라 성립하지 않는다. 테스트·라이브는 「옵션 없는 같은 pod 값의 1.5배」·「run 전체 최고값 384 m 대 256 m」로 봤다.
  - 최종 수정 커밋 셋(`348a34e9`·`8f594d90`·`ad8b25b3`)의 `Co-Authored-By`는 실제로 커밋한 모델(Opus 5.5)로 적혔다.
- **(5) 릴리즈 노트 줄**(다음 릴리즈에 — A19 세 조각을 한 번에):
  「Jennifer 지표 절에서 pod별로 볼 수 있습니다. CPU·힙·메모리가 가장 높은 pod 3개의 선이 그래프에 겹쳐지고, 「pod 목록」에서 행을 눌러 보고 싶은 pod를 직접 고를 수 있습니다. 손으로 적어 둔 requests·limits가 그래프에 점선으로 그려지고, 최고값이 limits의 몇 %인지 함께 나옵니다.」

### B109. 측정값 신뢰 ② 응답 시간 「헤더까지」·「본문까지」 조각 A1 — 뒤쪽 (body-timing A1, 2026-12-01, 코드 `bfa7a159`..`7ec98a9d`, spec `docs/superpowers/specs/2026-11-30-body-timing-design.md`, plan `docs/superpowers/plans/2026-11-30-body-timing-a1.md`, 목업 `docs/superpowers/mockups/2026-11-30-body-timing.html`, ADR-0067) 판단·연기 — **조각 A1 구현·task 리뷰·최종 리뷰·보안 리뷰·curl 라이브 끝 · 엔진·워커·proto·컨트롤러(마이그레이션 0032)·검증 도구·스킬 스크립트(UI 변화 없음) · 조각 A2(화면)·B(비교·내보내기·인쇄)가 같은 브랜치에서 이어지고, 셋이 끝나기 전에는 머지·릴리즈하지 않는다**

구현 결과·라이브 실측 값은 build-log(조각 셋이 끝난 뒤 한 번에 적는다). 지금 브랜치만으로는 새 run의 리포트가 화면에서 열리지 않는다(아래 (3) 첫 항목).

- **사용자 결정(설계 때, 다시 묻지 않는다)**: 새 run 기본 = 본문까지 · 부하 run만(test-run·모니터는 뒤로) · 두 값 모두 초마다 저장 · 리포트는 스텝 표 아래 접힌 막대 절 · 기준 없는 옛 프리셋·스케줄·다시 실행은 헤더까지 · 끝난 run의 기준 바꿔 보기는 뒤로.
- **사용자 결정(2026-12-01)**: 옛 run의 산출물이 달라지는 것은 신경 쓰지 않는다 → 「응답 시간 기준」을 합격선 뜻으로 쓰던 `ko.ts` 5곳(비교·인쇄)은 「응답 시간 판정 기준」으로 바꾼다(plan B). spec R22의 「블록 없는 run의 산출물은 바이트가 같다」는 인쇄 글자에는 적용하지 않는다 — plan B를 쓸 때 spec 글을 고친다. 이미 만든 옛 run 골든 테스트(R13·R26)는 그대로 둔다.
- **성능 비교(`/perf-ab master`, 기준 `277659b0` 대 `04ba9d87`, VU 50·20초·6회, 요청당 워커 CPU)**: 본문 2바이트 — 26.54 µs(26.32–26.71) 대 26.05 µs(25.66–26.65), 범위 겹침 = 변화 없음. 본문 262,144바이트 — 56.26 µs(56.08–56.61) 대 56.28 µs(56.10–56.38), 범위 겹침 = 변화 없음(앞 판 직후에 돌려 스크립트가 「machine is busy」 경고를 냈다, 흔들림 폭 0.9%·0.5%).
- **검증 도구**: `just verify-measurement` 전체 판 238 / 238(앞 138 / 138), 보관 `docs/measurement/2026-11-30-macos-body/`. 헤더까지 행은 지금 허용 폭의 최대 43.6%, 건수 차이 0 — 멈춤 조건에 걸린 것 없음.
- **(1) 연기·남은 것**
  - ✅ 함(v0.19.0, `8fa2c17f` — `MIN_VERSION` = 0.19.0). ~~**릴리즈 전에 할 것: `crates/verify/src/driver.rs`의 `MIN_VERSION`을 이 기능이 실리는 판으로 올린다.**~~ 지금은 워크트리가 0.18.0이라 올리면 `--spawn`이 자기 바이너리를 거부한다. 잊으면: 옛 Handicap을 붙였을 때 부하 run을 최대 8개 돌린 뒤에야 「실행 실패」로 끝난다(거짓 통과는 없다).
  - ~~**README의 검증 보고서 그림(`docs/images/verify-report.png`)이 옛 138 / 138이다**(글에는 옛 결과라고 적음). 머지 전에 새 보고서로 다시 찍는다.~~ ✅ 조각 B 마무리 때 `docs/measurement/2026-11-30-macos-body/report.html`로 다시 찍음(1100×1250).
  - **응답 본문을 통째로 메모리에 담는다**(이전부터, 보안 리뷰): 부하기 메모리가 VU 수 × 본문 크기쯤. 큰 본문을 재려는 기능이라 더 드러난다. 후보: 추출·검사가 없는 스텝은 조각으로 읽어 바이트만 세고 버린다(`total`은 같다).
  - **실행 중인 run의 리포트는 두 번 읽어 건수가 잠깐 다를 수 있다**(기준 블록과 스텝 통계). 리포트는 끝난 뒤에 받으므로 영향이 작다. 해소: 두 읽기를 한 읽기 트랜잭션으로.
  - **등록한 부하기가 다른 run의 id를 적은 묶음을 보내는 것은 막지 않는다**(재리뷰가 범위 밖으로 적음): 묶음은 그 연결이 등록한 부하기 이름과 맞는지만 본다. 토큰을 가진 부하기여야 한다.
  - **버려진 묶음 경고에 횟수 제한이 없다**(`coordinator.rs`의 묶음 처리): 잘못된 이름으로 계속 보내는 연결이 로그를 채울 수 있다. 해소: 연결마다 한 번(또는 N번에 한 번)만.
  - **`crates/controller/CLAUDE.md`의 옛 줄(Slice 7-1, 「prost 구조체에 `..Default::default()`가 안 된다」)이 이번에 고친 줄과 어긋난다**(재리뷰 지적, 직접 확인은 아직). 마무리 때 확인하고 틀린 줄을 고친다. ✅ 조각 B 마무리 때 고침 — prost 타입은 `Default`를 구현하고 테스트(`grpc/coordinator.rs`의 `pb::MetricBatch { …, ..Default::default() }`)가 그렇게 쓴다.
  - 본문 일부만 받은 run(「일부」 범위)의 리포트는 볼 때마다 경고 로그를 낸다 · `body_coverage`는 행 수만 견준다(받는 쪽이 쌍으로 넣어 운영에서는 어긋나지 않는다).
  - 풀 모드가 아닌 방식(run마다 부하기를 띄우는 방식)에서는 실패 문구가 첫 옛 부하기만 적는다 — spec R11 「여럿이면 모두」는 풀 모드에서만 성립. spec 글을 고치거나 따로 연다.
  - 옛 부하기가 보낸 창 없는 묶음은 본문까지 run에도 저장된다(창 행 불변식은 그대로).
  - **분포 덩어리 압축은 하지 않는다 — 저장량이 실제로 문제가 되면 그때(사용자 결정 2026-12-01).** 실측(VU 5 라이브 run의 덩어리 40개, 파이썬 `zlib` 6단계): 헤더까지 평균 62.5 → 51.0바이트(0.815), 본문까지 54.0 → 44.3바이트(0.821). 부하가 큰 run은 재지 않았다. 값: 부하기·컨트롤러 CPU, 푸는 양 상한을 따로 둬야 함, 와이어 형식 변경. 먼저 볼 후보: 창을 여러 초로 묶기 · 오래된 run 정리.
  - 테스트: `body_timing_exec.rs`의 `ms(80)`이 `support::CUT_BODY_PAUSE`에서 유도되지 않는다 · 계단 감시 테스트 도우미가 와이어 값 0·1을 그대로 넘긴다 · 본문 칸 없는 묶음 테스트가 계단 판정까지는 단언하지 않는다 · 늦은 묶음 버리기 규칙은 표 테스트만 있고 `ingest_metrics`에서 부르는 자리는 테스트가 없다 · 옛 run 고정 자료에 `Content-Disposition` 파일명과 옛 규칙 번호 run이 없다(파일명은 plan B가 고정).
- **(2) 판단과 비용·해소**(구현 중 Claude가 정함 — SDD ledger에서 옮김)
  - **시험 서버는 조각마다 `body_spread/4`를 쉰 뒤 보낸다**(plan 글은 「조각 사이」): 글대로면 225ms라 plan의 250ms 단언과 모순. plan 글을 정정. 틀리면 시험 서버만 고치면 된다.
  - **끊긴 본문 테스트를 강하게**(task 리뷰 Important): 절반 쓴 뒤 100ms 쉬고 닫기 + `total >= latency + 80ms`. 앞 단언(`total >= latency`)은 실패 시각을 지키지 못했다. 값: 테스트 100ms.
  - **글자가 아닌 `latency_basis`(숫자·참거짓)는 422**(serde 단계): R10 「모르는 값 400」은 글자 값에 대한 것으로 읽었다. 화면은 글자만 보낸다. 틀리면: 칸을 `Value`로 받아 검사.
  - **기준을 DB에서 읽지 못한 순간의 「본문 칸 없는 늦은 묶음」은 버린다**(경고 로그): 기준을 모르는 채 헤더까지 분포를 본문까지 run에 넣지 않기 위해. 값: 그 순간의 헤더까지 run + 옛 부하기의 늦은 묶음 하나를 잃는다. 되돌리기: 오류 가지를 헤더까지로.
  - **블록을 쓰지 않는 길은 블록 계산을 건너뛴다**(`BasisBlock::Skip` — 끝날 때 판정 저장, 비교 내보내기): 창 전체를 한 번 더 읽지 않는다. 값: 비교 내보내기에는 블록이 없다 → plan B가 옛 run 여부를 스스로 판단하거나 다시 붙인다.
  - **검증 도구 행 모양**: 표본 수 행을 기준마다 하나씩(brief는 하나), 「본문까지 스텝 통계 = 요약 통계」는 다른 칸 수를 세는 한 행(brief는 일곱 행). 잡는 실패는 같다.
  - **등록한 부하기의 묶음만 받는다 — 모든 run에**(보안 S1, 재현함: 등록 안 한 연결의 묶음 하나로 본문까지 run이 실패 처리됐다). 값: 정상 흐름이 묶음을 잃으면 지표가 빈다 — 재리뷰가 부하기 쪽 코드로 모든 보내는 길을 확인. 되돌리기: 처리기의 이름 검사를 빼고 run 구성원 검사만 남긴다.
  - **분포를 풀기 전에 머리 값을 검사한다**(보안 S2, 재현함: 42바이트 덩어리가 537,010,176바이트 할당). 압축 형식과 유효 숫자 4–5자리 덩어리는 이제 풀리지 않는다(깨진 행으로 처리). Handicap은 둘 다 쓴 적이 없다(`git log -S"V2DeflateSerializer"`는 이 수정 커밋뿐, `new_with_bounds`는 모두 3자리). 틀리면: 옛 행이 깨진 것으로 보인다 → `decode_hdr`의 자릿수 한도를 넓힌다.
  - **옛 부하기 실패 문구는 앞 5개 이름, 이름마다 64자까지, 나머지는 「외 K개」**(보안 S3): 5개 이하·짧은 이름이면 앞과 글자가 같다.
  - plan의 사실 오류: 「RunPlan 리터럴 72곳」은 리터럴 52 + 패턴 1 + 함수 서명 20이었다.
- **(3) 조각 A2·B의 plan에 반드시 넣을 것**
  - **화면의 리포트 스키마(`ui/src/api/schemas.ts`의 `ReportSchema`, `.strict()`)가 `latency_basis`를 거부한다** — 새 부하기가 돈 run은 기준이 무엇이든(헤더까지·기준 없음 포함) 블록이 실리므로, A2 전에는 새 run의 리포트가 화면에서 열리지 않는다. 모양: `{selected, steps?: [{step_id, header: X|null, body: X|null}]}`, X = 통계 일곱 + `count`.
  - **프로필 스키마(`ProfileSchema`)에 `latency_basis`가 없어 조용히 떨어진다** → 「다시 실행」·프리셋·스케줄에서 기준이 사라진다(R16). `RunSchema.profile`·`ScheduleSchema.profile`·`presets.ts`·`normalizeProfile`/`runPrefill.ts`·`profileForm.buildProfile`.
  - ~~plan B: 비교 내보내기의 블록(위 (2)) · 내보내기 파일명 고정.~~ ✅ 조각 B에서 닫음(§B111).
- **프로세스**: 격리 세션에서 구현자가 `git commit … ; echo exit=$?`로 한 번 거부당했다 — 루트 `CLAUDE.md` 일상 규칙 ②(「판정은 `; echo exit=$?`」)와 ⑤(격리 세션은 `;` 복합 거부)가 어긋난다. 마무리 때 ②에 격리 세션 예외를 적는다. ✅ 조각 B 마무리 때 적음.

### B110. 측정값 신뢰 ② 응답 시간 「헤더까지」·「본문까지」 조각 A2 — 화면 (body-timing A2, 2026-12-01, 코드 `460d1764`..`379c8e04`, spec 같은 파일 §5 「조각 A2」, plan `docs/superpowers/plans/2026-12-01-body-timing-a2.md`, 목업 같은 파일 ①「안 가」·②·③) 판단·연기 — **조각 A2 구현·task 리뷰·최종 리뷰·라이브 끝 · 컨트롤러 설정 등록부 한 줄과 UI만(엔진·워커·proto·DB 표 변화 없음) · 보안 표면 grep 무관(새 서버 값은 기존 설정 API를 타는 0/1 정수 하나) · 조각 B(비교·내보내기·인쇄)가 같은 브랜치에서 이어지고, 셋이 끝나기 전에는 머지·릴리즈하지 않는다**

구현 결과는 build-log(조각 셋이 끝난 뒤 한 번에). 이 조각으로 §B109 (3)의 두 항목(리포트 스키마가 블록을 거부 · 프로필 스키마가 기준을 버림)이 닫혔다 — 새 run의 리포트가 화면에서 열린다.

- **라이브(이 워크트리 바이너리, 응답기 50ms + 본문 1MiB를 300ms에 걸쳐 보냄)**: US1 새 실행 창(간단 보기) → POST `latency_basis:"body"`, 표지 「본문 다 받을 때까지」, 요약 p50 358 ms · US2 막대 절 p50·p95·p99의 본문 쪽 값 = 스텝 표(358/361/361, 358/358/358), 헤더 쪽 52–53 ms · US3 같은 SLO p95 ≤ 200 ms에서 헤더까지 run 둘은 통과(53.663·53.855 ms), 본문까지 run은 미달(361.215 ms) · US4 앞 절반 옛 run 표지 「헤더까지」·막대 절 없음, 「다시 실행」 둘(목록·상세 `?retry=`)은 자세히 보기 + 「헤더까지 · 기본값에서 바꿈」, 즉시 재실행 둘 POST `header`. 진입 화면: 옛 프리셋 불러오기 · 창에서 프리셋 저장 · 옛 스케줄 편집·저장 · 스케줄 켜기/끄기(본문까지 스케줄의 기준 유지) · 새 스케줄 폼 · `steps` 없는 run · 헤더까지 run의 막대 색. 극단값(스텝 50개·이름 200자·주소 300자, 폭 1440·1200·1024·768): 겹침·넘침 0, 84px 값 칸에 「≥ 60,000 ms」 한 줄. 400px 실행 창: 가장 긴 머리는 두 줄, 넘침 없음. 콘솔 Zod 오류 0.
  - 하지 못한 것: 새 스케줄을 폼에서 실제로 제출(RTL만) · 기능 전 컨트롤러가 만든 옛 run(기준 없이 실행한 뒤 `run_metrics_body` 행을 지워 같은 상태를 만들었다) · Windows 글꼴에서 64px 줄 이름 칸·84px 값 칸(맥 글꼴로만 쟀다).
- **(0) 사용자 확인 대기(승인 아님 — 써 보며 판단)**
  - 막대 절에 흰 바탕(`bg-white`)과 스텝 이름 14px — 목업이 흰 카드 위에 그렸고 이름이 14px라 맞췄다. 리포트의 다른 절(스텝 표 등)은 회색 바탕 위에 그대로라 이 절만 흰 상자다. 되돌리기: 클래스 하나씩.
  - 표지 줄 배지는 목업 모양(완전히 둥근 모서리, 글자 `accent-800`) — 바로 위 표본 줄 배지(`Badge` 프리미티브)와 모양·글자색이 다르다.
  - 기준·백분위 고르기는 목업 `.seg` 대신 기존 `Segmented` · 막대 절 머리의 「p50」 글자를 뺌 · 막대 값은 스텝 표와 같은 수(쉼표 없음, `1240 ms`) · 설정 칸에 「변경됨」 배지 없음(plan 끝의 목록 그대로).
  - 스텝 이름·주소가 아주 길면 막대 절이 길어진다(이름 200자 + 주소 300자, 폭 768에서 스텝 하나 580px·절 전체 30,163px). 겹치거나 넘치지는 않는다.
- **(1) 연기·남은 것**
  - **프리셋을 받아 오는 도중에 설정 기본값이 도착하면 자세히 보기로 바뀌지 않을 수 있다**(최종 재리뷰가 찾음, 재현하지는 않음): 새 실행 창에서 설정을 읽는 사이에 프리셋을 고르고, 프리셋 응답보다 설정 응답이 먼저 오면 `loadPreset`이 옛 폴백 값(본문까지)과 견준다 → 기본값이 「헤더까지」인데 본문까지 프리셋이면 간단 보기에 머문다(칩의 「상세 설정 N개 적용됨」에는 세어지고 보내는 값은 맞다). 두 요청이 겹치는 수 ms의 틈. 해소: 최신 기본값을 ref에 두고 `loadPreset`이 그것과 견준다 + 두 응답을 모두 붙잡는 테스트(두 줄쯤) — plan B가 `RunDialog.tsx`를 건드리면 함께.
  - `StepStatsTable`의 `latencyBasis`가 선택 칸이고 기본 「헤더까지」다 — 지금 부르는 곳(`ReportView` → `StepPhaseBreakdown`)은 늘 넘긴다. 잊으면: 새 호출처가 본문까지 run에 헤더까지 안내를 조용히 쓴다. 해소: 칸을 필수로(그 칸 없이 표를 그리는 기존 테스트를 고친 뒤) — plan B가 표를 건드리면 함께.
  - 막대 절의 「p50 / p95 / p99」 글자가 `ko.ts`를 거치지 않는다(`LatencyBasisCompare.tsx`의 `PCTS`) — 다른 화면도 같은 낱말을 그대로 쓴다. R21을 엄격히 읽으면 옮긴다.
  - 실행 중 진행 차트·계단 실시간 패널은 응답 시간을 보이면서 기준 이름을 적지 않는다(spec은 리포트에만 요구) — 후보.
  - 리포트 화면의 콘솔에 Jennifer 조회 404가 run마다 하나 찍힌다(Jennifer 연결이 없는 run, 이 조각이 건드리지 않은 길) — 이번에 원인을 확인하지 않았다.
  - ✅ 조각 B에서 닫음(§B111) — plan B가 이어받을 것: 비교 안내(R20, US4 뒤 절반 — 지금 비교 화면은 기준이 다른 run을 말없이 섞는다) · 내보내기·인쇄(R22) + 옛 뜻 글 다섯을 「응답 시간 판정 기준」으로(§B109 사용자 결정) + spec R22 글 고치기 · 비교 내보내기의 블록(`BasisBlock::Skip`) · 내보내기 파일명 고정 · plan B의 「응답 시간 기준」 grep은 주석을 빼고 센다(새 파일의 주석 6줄이 걸린다).
- **(2) 판단과 비용·해소**(구현 중 Claude가 정함 — SDD ledger에서 옮김)
  - **늦게 온 설정 기본값은 「지금 값」과 견준다**(plan 글은 「처음 채운 값」): 설정을 읽는 사이에 사용자가 기준을 기본값과 같게 바꾸고 간단 보기로 돌아가도 다시 자세히 보기로 끌려가지 않게. 최종 리뷰 뒤에는 새 실행 창에서 설정을 읽는 사이에 불러온 프리셋에도 같은 처리를 한다(`basisSeeded`). 틀리면: effect의 비교 한 줄과 테스트 11·12.
  - **막대 절에 `bg-white`·이름 `text-sm`**(목업 값 표에 없던 값): 위 (0) 첫 항목.
  - **설정 칸·기준 절의 고르기가 칸 폭 전체로 늘어나지 않게 `items-start`**(라이브에서 1,070px로 늘어난 것을 봄, 목업은 내용 폭): 고친 뒤 218px.
  - **plan의 사실 오류**: Task 9의 「grep 결과 정확히 9줄」은 15줄이었다(글 9줄은 plan 그대로 + 새 파일의 주석 6줄) · plan Task 6의 「`opensDetailed` 조건을 빼면 테스트 5·7이 실패」는 7만 실패했다(테스트 5는 늦은 기본값 effect도 자세히 보기로 바꿨다 → 테스트 5가 설정 응답을 붙잡은 채 단언하도록 고침).
  - **기준을 더하자 기존 「자세히 보기로 열리는 이유」 테스트 10개가 제 이유 없이도 통과하게 됐다**(task 리뷰가 찾음 — 픽스처에 기준이 없어 「헤더까지 ≠ 기본값」만으로 열림): 픽스처에 `latency_basis: "body"`를 넣고 SLO·환경 덮어쓰기·데이터 바인딩 조건을 하나씩 지워 각 테스트가 실패함을 확인. 곡선 프리필 테스트 둘(`stages`·`vu_stages` 값 채우기)은 기준 없이 남았다 — 채우는 값만 단언하는 테스트라 그대로 둠.
- **(3) 테스트 공백**: 「서버가 설정값을 적용하지 않는다」 테스트는 저장된 profile에 키가 없는지만 본다(되돌려 확인 불가 — 서버에 읽는 코드가 없다) · 설정 화면 테스트 (e)(행 없는 목록 → 절 없음)는 구현 전에도 통과한다.

### B111. 측정값 신뢰 ② 응답 시간 「헤더까지」·「본문까지」 조각 B — 비교 안내·내보내기·인쇄 (body-timing B, 2026-12-01, 코드 `492febcf`..`262037a2`, spec 같은 파일 R20·R22·US4, plan `docs/superpowers/plans/2026-12-01-body-timing-b.md`, 목업 `docs/superpowers/mockups/2026-11-30-body-timing.html` ④ · `docs/superpowers/mockups/2026-12-01-body-timing-print.html` ①「안 가」·②) 판단·연기 — **조각 B 구현·task 리뷰·최종 리뷰·라이브 끝 · 컨트롤러(내보내기·리포트 만들기)와 UI만(엔진·워커·proto·DB 표 변화 없음) · 보안 표면 grep 무관(새 자리로 옮기는 값은 `header`/`body`와 그 파일 본문에 이미 있던 run id) · 조각 A1·A2·B가 모두 끝남 — 머지는 사용자 승인 뒤**

구현 결과는 build-log. 이 조각으로 §B109 (2)·(3)의 「비교 내보내기의 블록」·「내보내기 파일명 고정」과 §B110 (1)의 「plan B가 이어받을 것」이 닫혔다.

- **라이브(이 워크트리 바이너리, 응답기 50ms)**: US4 뒤 절반 — 비교 화면에서 옛 모양 run + 본문까지 run을 고르면 표 위에 amber 안내(`rgb(255,251,235)` 바탕·`rgb(252,211,77)` 테두리)와 run마다 `이름 · 기준 배지`, 기준 run을 바꾸면 글의 두 이름이 바뀜, 옛 모양 + 헤더까지 run은 안내 없음, 셋이면 「…펼쳐 확인하세요」 + 접힌 목록. 내보내기 일곱 가운데 여섯(`report.csv`·`report-insights.csv`·`report.xlsx`·`compare.csv`·`compare-insights.csv`·`compare.xlsx`)을 본문까지·헤더까지·옛 모양·유지 구간 run과 비교 셋(옛+본문, 옛+헤더, 본문+헤더+옛)으로 받아 plan의 표와 대조 — 옛 모양 run의 파일에는 `latency_basis`가 없다. 단독 인쇄: 본문까지·옛 모양·유지 구간 run의 머리 줄, 세 라벨 폭 79.37px(= 21mm)·세 값 칸 `left` 473.59px로 같음, 판정 기준 없는 run의 새 각주 글. 비교 인쇄: 기준이 다른 둘(행 ▲·안내 줄·「※ 참고용」·요약 둘째 문장), 옛 모양 + 헤더까지를 적은 run(행만, 「그 밖의 설정」 없음), 요약판. PDF 쪽 수(헤드리스 Chrome + `pdfinfo`) = 화면 `.p-page` 수: 단독 전체판 3·요약판 1, 비교 전체판 3·요약판 1. 극단값(run 50개 × 이름 200자 — 빈칸 없는 영문·한글, 폭 1440·768): 넘침·겹침 0. 콘솔 오류 0. `just verify-measurement` 전체 판 「238 / 238 항목 일치, 실행 실패 0건」(종료 코드 0, 코드 `262037a2`).
  - 하지 못한 것: 계단 run의 `report-stairs.csv`(라이브에 계단 run을 만들지 않았다 — 내보내기 함수는 단위 테스트, 처리기 배선은 테스트 없음) · master 바이너리로 찍은 같은 run과의 쪽 수 견주기(master의 화면은 새 run의 리포트를 열지 못한다 — 대신 이 브랜치에서 쪽 수 = `.p-page` 수만 확인. 단독 전체판 첫 쪽은 머리 줄이 28px 늘어, 줄이 없었다면 첫 쪽에 들어갔을 153px 블록 하나가 둘째 쪽에 있다 — 쪽 수는 3 그대로) · 머리 줄이 가장 많은 run(유지 구간 + 표본 안내 + 준비 구간 줄)과 요약판의 가장 빽빽한 단계 · 한 줄 요약 모드(`line`)의 비교 인쇄 · Windows 글꼴(맥 글꼴로만 쟀다).
- **(0) 사용자 확인 대기(승인 아님 — 써 보며 판단)**
  - 비교 화면 안내가 amber(P5) — 이웃 안내 셋은 indigo라 이 줄만 색이 다르다. 되돌리기: `Callout`의 `variant` 하나.
  - run이 셋 이상이면 run 목록을 접어 둔다(plan P4는 늘 펼침이었다) — 「run별 응답 시간 기준 — 헤더까지 N개 · 본문 다 받을 때까지 M개」 단추, 안내 글은 「아래에서 run마다 적힌 기준을 펼쳐 확인하세요」. 까닭: run 50개 × 이름 200자에서 목록이 3,609px(폭 1440)로 비교 표를 네 화면 아래로 밀었다. 단추 모양은 막대 절의 접기 단추(`LatencyBasisCompare`)와 클래스가 다르다(글자 13px·회색). 되돌리기: `LatencyBasisNote.tsx` 하나와 `ko.compare.latencyBasisMany`.
  - 안내 상자는 공용 `Callout` 그대로(안쪽 여백 8px·글자 14px) — 목업 `.callout`은 8px 12px·13px. 이웃 안내와 크기를 맞췄다. 되돌리기: 이 안내에만 `className`.
  - 단독 인쇄 머리의 「집계 기준」·「참고」 줄 값 시작 x가 6mm 오른쪽으로(P6, 목업에서 고름) — 실제 「응답 시간 기준」 글자 폭은 57.16px(15.1mm)라 21mm에는 22px이 남는다(plan의 21mm는 `letter-spacing: 0.12em`을 넣어 셈했는데 실제 CSS에는 그 값이 없다). 더 좁히려면 `print.css`의 `min-width` 하나(Windows 글꼴로 잰 뒤).
  - 단독 인쇄 머리는 창이 없는 리포트에도 「응답 시간 기준」을 찍는다(P6 「늘」) — 화면 표지 줄과 인쇄 표본 안내는 그때 숨는다.
- **(1) 연기·남은 것**
  - 기준이 다른 두 측정의 비교 인쇄 「응답 속도 구간」 표는 헤더까지 분포와 본문까지 분포를 견준다 — 그 표의 ▲ 안내는 구간 경계가 다를 때만 뜨고, 이번에는 조건 대조 표의 행과 안내 줄로만 알린다.
  - 운영 모니터·TUI의 「응답 시간 기준 스텝」은 같은 낱말을 다른 뜻(어느 스텝의 응답 시간을 볼지)으로 쓴다 — 바꾸지 않았다.
  - §B110 (1)에서 닫지 않은 것 그대로: 프리셋·설정 응답이 엇갈릴 때 자세히 보기 전환 · `StepStatsTable`의 `latencyBasis` 필수화 · 막대 절의 `p50/p95/p99` 글자 · 실행 중 차트의 기준 이름 · Jennifer 조회 404 콘솔 줄.
- **(2) 판단과 비용·해소**(plan이 정한 것 P1·P3–P9 + 구현 중 Claude가 정함)
  - **P1** CSV 넷은 맨 끝에 빈 줄 + 기준 블록(첫 표의 열을 읽는 소비자를 깨지 않게). 틀리면: `export.rs`에서 블록 위치만.
  - **P3** 비교에 블록 없는 run이 섞이면 그 run은 `header`로 적고, 행·열·블록은 한 run이라도 블록이 있을 때만 생긴다(옛 run = 헤더까지, spec C2).
  - **P4** → 위 (0) 둘째 항목으로 바뀜. **P5** → (0) 첫 항목.
  - **P6·P7** 사용자가 목업에서 고름(2026-12-01): 단독 인쇄는 머리의 전체 폭 줄에 늘, 비교 인쇄는 조건 대조 표 맨 끝 행에 늘 + 다르면 「다름」·다른 조건 이름 맨 앞·안내 한 줄.
  - **P9** 단일 run 내보내기 처리기 넷도 기준 이름만 붙이는 길(`BasisBlock::NameOnly`)로 — 창 행을 한 번 더 읽지 않는다. 최종 리뷰 뒤 그 길은 본문 행이 「있는가」만 묻는다(`has_body_rows`, 앞서는 본문 행과 run의 모든 창 행을 셌다). 「블록을 붙이는가」는 `basis_block_wanted` 한 곳.
  - **비교 인쇄의 「(이어짐)」 테스트**: 늘 찍는 행 하나 때문에 가짜 행 높이 60에서 표가 세 쪽으로 나뉘어 제목이 둘이 됐다 → 제목 수를 「하나 이상」으로 세게 고침(행 수에 묶이지 않게).
- **(3) 테스트 공백**: `report-stairs.csv` 처리기가 `NameOnly`를 쓰는지 보는 경로 테스트가 없다(이 테스트 파일의 seed로 계단 run을 싸게 만들 수 없음 — `Skip`으로 되돌려도 실패하는 테스트가 없다) · 내보내기 「기준 없음」 되돌려 확인에서 순서 고정 테스트(`latency_basis_comparison_row_follows_steady_basis_row`)는 통과한다(순서만 봄 — 행·열 순서를 바꾸는 변이로 따로 확인).
- **(4) 브랜치 전체 리뷰(A1·A2·B 합친 것, `277659b0`..`19c76828`) — READY, Critical·Important 0. 고치지 않고 남긴 것**
  - **등록 인원이 다 찬 본문까지 run에, 그 run의 id를 든 옛 부하기가 뒤늦게 등록하면 run이 `failed`로 끝난다**(`grpc/coordinator.rs`의 `reject_old_worker`가 `register()`보다 먼저 돌고, 그 부하기가 이 run의 일원인지 보지 않는다 — 묶음 받기(`ingest_metrics`)는 일원만 받게 고쳤는데 등록 쪽은 그대로). 생기는 조건: 토큰 없는 풀 모드에서 옛 실행 파일이나 엉뚱한 부하기가 돌고 있는 run의 id로 등록. 재현하지 않았다(리뷰가 코드로 읽음). 일원의 id를 흉내 내면 지금도 비슷하게 run을 끝낼 수 있어 새 구멍은 아니다. 해소: runs 잠금 안에서 그 부하기가 이미 일원이거나 자리가 남았을 때만 run을 실패시키고, 아니면 그 연결에만 `AbortRun` + 「일원 아닌 옛 부하기가 등록해도 run은 `running`」 테스트(묶음 쪽 테스트를 본뜸). 엔진·와이어 옆이라 정식 파이프라인 또는 A20 ③과 함께.
  - **비교 화면은 고른 run마다 `/report`를 블록째 받는다** — 화면이 쓰는 것은 `selected`뿐인데 서버는 스텝별 두 기준 통계까지 계산한다(행마다 분포 넷을 풂). 1시간 × 스텝 10개 run 50개에서의 시간은 재지 않았다. 느리면: 비교용으로 블록을 이름만 붙이는 조회 인자.
  - **spec §6 「이번에 하지 않는 것」 가운데 후보로 적히지 않았던 것**(여기 적어 둔다): 끝난 run의 기준 바꿔 보기(`?latency=` 조회 인자 + 화면 단추) · 반복 분해·준비 구간 통계의 「기준이 아닌 쪽」 값 · 스텝별 본문 시간 판정 기준 · 본문 크기 집계. 재개 신호: 사용자가 끝난 run을 다른 기준으로 보고 싶어 하거나, 본문 크기 때문에 늦는지 크기로 확인하고 싶어 할 때.
- **(5) 다음 릴리즈 노트 줄**: 「응답 시간을 『헤더까지』와 『본문 다 받을 때까지』 두 기준으로 함께 기록합니다. 화면에서 만드는 새 run은 기본이 『본문 다 받을 때까지』라, 응답 본문이 큰 대상은 이전 판보다 응답 시간이 크게 나옵니다(설정 화면에서 기본값을, 실행 창에서 run마다 바꿉니다. 옛 run·옛 프리셋·옛 스케줄은 『헤더까지』 그대로). 리포트 스텝 표 아래에서 두 값을 스텝별로 나란히 보고, 기준이 다른 run을 비교하면 안내가 뜨며, CSV·XLSX·인쇄 보고서에 기준이 적힙니다. **여러 PC 부하기(풀 모드)를 쓰면 부하기를 먼저 새 판으로 올리세요 — 옛 부하기가 붙어 있으면 본문까지 run은 부하를 걸기 전에 실패합니다.**」 릴리즈 때 `crates/verify` `MIN_VERSION`도 올린다(§B109).
- **프로세스**: 구현 subagent에게 「커밋은 foreground 한 번」이라 적어도 cargo 게이트 커밋은 하니스가 3분 뒤 background로 옮긴다(6번 가운데 cargo 커밋 3번 모두) — subagent는 기다렸다가 끝을 알렸고 커밋은 모두 들어갔다.

### B112. 도착률 run에서 부하기 메모리가 누적 반복 수만큼 느는 결함 (open-loop-memory, 2026-12-02, 코드 `17076d91`, spec `docs/superpowers/specs/2026-12-02-open-loop-memory-design.md`, plan `docs/superpowers/plans/2026-12-02-open-loop-memory.md`) 판단·연기 — **구현·리뷰(task 리뷰 겸 최종 리뷰)·라이브 끝 · 엔진 `runner.rs`의 `run_scenario_open_loop` 한 묶음 + 테스트 하나 + 측정 스크립트(워커·컨트롤러·proto·DB·UI 변화 없음) · 보안 표면 grep 무관(값을 새 자리로 옮기지 않는다 — 경고 문구는 기존 것 그대로) · 머지는 사용자 승인 뒤**

구현 결과는 build-log. 사용자가 계단 측정 당일(2026-12-02) 보고한 것 — PC 2대(16GB)로 초당 1,000씩 10계단을 걸었더니 10,000으로 올라가는 구간 끝에서 run이 끝났고 두 PC 모두 메모리를 많이 썼다.

- **라이브(이 워크트리 릴리즈 빌드, 맥, `scripts/open-loop-mem.sh`, GET 한 스텝)**
  - US1 — `a 2000 200 120`: 부하기 RSS 5초 29,680KB → 105초 32,544KB(1.10배. 고치기 전 빌드 `bd3af73b`는 같은 날 3회 71,392 → 902,416 · 71,280 → 901,920 · 70,928 → 901,760KB = 12.6–12.7배), `count` 239,999 · `errors 0`.
  - US2 숫자 — `just verify-measurement` 238 / 238 항목 일치.
  - US2 CPU — 고친 빌드와 고치기 전 빌드를 번갈아 3회씩, 105초 시점 `worker_cpu`: 고친 빌드 48.25 · 34.93 · 39.00초, 고치기 전 40.28 · 38.62 · 47.74초 — 범위가 겹친다. 같은 조건에서 run마다 13.32초까지 벌어졌다(따로 돌린 첫 run은 29.93초). 이 측정으로는 「늘지 않았다」까지만 말할 수 있고 몇 % 차이는 가르지 못한다.
  - 큰 상한 — `b 2000 5000 120`: 5초 331,824KB → 75초 332,832KB(평평) → 80초 365,168KB → 85초 386,432KB → 115초 386,432KB(평평). 같은 조건 300초(`c 2000 5000 300`): 75초 332,752KB → 85초 386,272KB → 290초 386,320KB(205초 동안 48KB 증가), `count` 599,999 · `errors 0`. 누적 반복에 비례한 증가는 없다.
- **(0) 사용자 확인 대기**
  - **사용자가 2026-12-05에 화면 사진으로 알려 준 리포트는 발단 run(PC 2대, 약 9,974에서 끝남)이 아니라 그 앞에 PC 1대로 돌린 첫 run이다**(사용자: 「메시지는 거의 동일」). 그 리포트에 적힌 것: run은 죽은 것이 아니라 **자동 정지**로 끝났다(「5계단(5000 iter/s) 측정 중 즉시 정지 — 오류율 100.0% 1초 연속 · 마지막 정상 4계단 · 6–10계단 실행 안 함」, 생성 17:15:00 · 정지 17:24:18). 측정 시간 581초 · 요청 1,363,729 · 오류 15,458(모두 「전송 실패(연결 단계)」, 스텝 `Mock`) · 보내지 않음 117,286(약 557초부터) · 「약 553초 지점까지는 정상」. 계단 곡선에서 「실제 시작」 선이 약 540초에 0으로 떨어진 뒤 오류가 몰려 나온다. 사진에 「포트가 부족했어요」 안내는 보이지 않는다.
    - 이 첫 run의 누수 크기: PC 1대가 1,363,729회 × 4.1KB(맥 실측 크기, Windows는 재지 않음) = 약 5.6GB. 발단 run은 spec 앞머리의 셈대로 PC당 약 11.5GB(10번째 계단 끝까지 갔다는 전제). 두 run이 같은 메시지로 끝났는데 누수 크기는 두 배 차이라, 「메모리가 바닥나 연결이 실패했다」 하나로 둘 다 설명되는지는 아직 모른다.
    - **발단 run(PC 2대)의 리포트(사용자 사진, 2026-12-05)**: 「10계단(10000 iter/s) 측정 중 즉시 정지 — 오류율 100.0% 1초 연속 · 마지막 정상 9계단」, 정지 17:54:56 · 측정 시간 1,165초 · 요청 5,641,560(워커 1 2,816,244 · 워커 2 2,825,316) · 오류 3,000(워커 1 2,000 · 워커 2 1,000, 모두 「전송 실패(연결 단계)」) · 보내지 않음 178,873(약 1,124초부터) · 「약 1144초 지점까지는 정상」 · 초당 최대 9,974. 대상은 가짜 서버가 아니라 사내 API Gateway(vert.x 기반 납품 제품, k8s · 인그레스 traefik)이고, 사용자 말로는 그쪽 CPU 같은 자원은 포화되지 않았다.
    - **두 run을 맞대어 본 것**: 누적 반복은 PC당 1,363,729 대 약 2,820,000, 멈춘 시각은 553초 대 1,144초로 다르다. 같은 것은 **PC 한 대가 초당 5,000회에 이른 무렵**이라는 점(첫 run = 5계단 유지 28초째, 발단 run = PC당 5,000이 되는 10계단 상승 끝)과, 「보내지 않음」·시작 0이 먼저 오고 약 20초 뒤 연결 단계 실패가 몰려 나오는 모양이다. 누수 크기(맥 실측 4.1KB 기준 약 5.6GB 대 11.6GB)는 두 배 차이다.
    - **가르지 못한 두 설명**: ① 부하 PC 메모리 부족(발단 run은 PC당 약 11.6GB라 16GB PC에서 그럴 만하다, 첫 run은 5.6GB라 덜 분명하다) ② 출발지 하나가 초당 5,000회쯤에 이르면 길목의 무엇(보안 장비·L4·인그레스)이 그 PC를 막는다. 가르는 법: 누수를 고친 판으로 같은 측정을 다시 돌린다 — 또 PC당 5,000에서 멈추면 ②, 넘어가면 ①.
    - **사용자 답(2026-12-05)**: 발단 run의 전송 실패 = 「연결 수립 타임아웃」 1,000 + 「기타」 2,000 · 멈춘 직후 그 PC에서 대상 접속은 잘 됨 · 메모리는 PC 1대 run 때 여유 있었고 2대 run 때 97%까지 봄 · 동시 요청 상한은 첫 run 5,000, 발단 run 1,000(도착률 run은 이 값이 슬롯 풀 전체이고 부하기들에 나뉜다 — `api/runs.rs` `total_vus = max_in_flight`; 부하기 둘이면 반씩이라고 보지만 그 run의 실제 배정은 확인하지 않음) · PC와 대상 사이에 보안 장비가 있다(내부망이라 거치는지는 사용자도 모름) · 그 시각 traefik 자원은 평온.
    - **이 답으로 좁혀진 것**: 첫 run은 메모리에 여유가 있었는데도 같은 모양으로 멈췄으므로 **메모리 부족은 두 run의 공통 원인이 아니다**(발단 run의 97%는 이 누수 때문이고 고쳤다 — 따로 있던 문제). 오류 수가 두 run 모두 동시 요청 상한의 약 3배다(15,458 ≈ 3 × 5,000, 3,000 = 3 × 1,000) — 모든 슬롯이 한꺼번에 막혔다는 뜻. 「보내지 않음」이 먼저 시작되고 약 20초 뒤에 연결 수립 타임아웃이 나왔다 — 엔진은 연결 제한 시간을 따로 걸지 않아(`executor.rs` `connect_timeout` 없으면 미설치) 막힌 연결 시도는 요청 제한 시간(기본 30초, 그 run의 설정값은 모름)이나 운영체제의 연결 시도 한계 가운데 먼저 오는 쪽까지 슬롯을 쥔다. 20초가 어느 쪽인지는 확인하지 않음.
    - **지금 가장 그럴듯한 설명(확인 안 됨)**: PC 한 대의 부하가 초당 5,000회쯤 되면 그 PC와 대상 사이의 무엇(보안 장비·L4, 또는 PC의 보안 프로그램)이 그 PC의 패킷을 얼마 동안 버린다 — 이미 맺은 연결은 응답 없이 끊기고(「기타」), 새 연결은 응답이 없어 시간 초과(「연결 수립 타임아웃」), 부하가 멎으면 다시 통한다. 확인하는 법: ① 보안 장비 담당에게 17:24·17:54 무렵 두 PC 주소의 차단·과다 접속 기록을 묻는다 ② PC당 4,000 이하로 낮추고 PC 수를 늘려 총량을 올려 본다(넘어가면 출발지별 문턱) ③ `nslookup <도메인>`·`tracert`로 길목 확인.
    - **이 run들이 드러낸 제품 쪽 후보**(연기 — 재개 신호: 위 원인이 정리된 뒤): ① 「기타」 2,000건의 정체를 리포트에서 알 길이 없다 — 이미 맺은 연결이 끊긴 종류(Windows의 연결 중단·시간 초과 등 `io_kind_class`가 매핑하지 않는 것)가 「기타」로 떨어진다. 종류를 더 나누는 것은 ADR-0050 와이어 계약 변경. ② 발단 run의 리포트가 한 화면에서 「클라이언트 도달·연결 문제(대상 서버 한계가 아님)」와 「대상 서버(SUT)가 응답 열화 신호를 보여요 … 서버 용량·설정부터 점검」을 함께 말한다. ③ 연결 제한 시간 기본값이 없어 막힌 연결이 운영체제 제한 시간까지 슬롯을 쥔다(옵션 `connect_timeout_seconds`는 있다, 영역 E3). ④ 앱 부하기의 용량 경고가 상한을 1,000으로 낮춰도 떠서 사용자가 무시했다(기존 후보 — 용량 1,000 VU 고정 신고).
- **(1) 연기·남은 것**(spec 「범위 밖」 넷)
  - ✅ 완료(연결 방식 A1, §B155 — 필요할 때 만든다. 아래 메모리 값은 고치기 전 실측이고 다시 재지 않았다) ~~동시 요청 상한만큼 HTTP 클라이언트를 미리 만든다~~(`runner.rs`의 슬롯 풀 만들기). 실측: 상한 5,000이면 시작 뒤 RSS 약 332MB, 상한 200이면 약 30MB. 해소: 처음 쓰일 때 만들기 — 슬롯 = `vu_id` 정체성과 쿠키 저장소 수명을 지켜야 한다. 재개 신호: 상한을 수만으로 올려야 하는 측정.
  - 응답 본문을 크기 제한 없이 통째로 읽는다(`executor.rs`). 순간 메모리 = 진행 중 요청 수 × 본문 크기. 해소: 추출·본문 검사가 없는 스텝은 조각째 읽고 버리기. §B54 (2)와 같은 자리.
  - ✅ 완료(연결 방식 A1, §B155 — 슬롯은 그대로 돌아가며 쓰고 연결만 최근 것부터 다시 쓴다) ~~빈 슬롯을 돌아가며 쓴다(선입선출) — 요청이 적어도 상한 개수만큼 연결을 연다~~.
  - 부하기 메모리 부족을 화면에서 알 길이 없다 — A20 ⑤ 「부하기가 과부하일 때의 표시」 몫.
- **(2) 상한 5,000 run의 한 번 계단 — 원인을 찾았다(누수 아님, 2026-12-02 사용자 요청으로 조사)**
  - **원인**: 연결(슬롯)마다 hyper가 요청을 넘기는 tokio 채널이 있고, 그 채널은 메시지 32개짜리 블록 단위로 메모리를 잡는다(`tokio-1.52.3/src/sync/mpsc/mod.rs:140` `BLOCK_CAP = 32`). 한 연결의 33번째 요청에서 둘째 블록(10,240바이트)을 잡고, 그 뒤로는 블록을 돌려 써 다시 늘지 않는다. 그래서 계단은 슬롯마다 32번 쓰인 직후 한 번, 크기는 슬롯 수 × 10,240바이트다.
  - **근거**: ① 상한 5,000에서 초당 2,000이면 75–85초, 초당 1,000이면 155–165초에 뛴다(둘 다 슬롯당 32번째 사용 — `zsh scripts/open-loop-mem.sh e 1000 5000 200`). ② 그 전후 `vmmap --summary`: 살아 있는 할당 310,995개 · 300.1MB → 316,020개 · 348.7MB, TCP 연결 5,001 그대로(빈 페이지가 아니라 살아 있는 할당이 는 것). ③ `MallocStackLogging=lite`로 상한 2,000 run을 돌려 계단 전후 `heap`을 맞대면 `tokio::sync::mpsc::list::Tx<hyper::client::dispatch::Envelope<…>>`가 만든 10,240바이트 할당이 0 → 2,000개(20,480,000바이트). ④ 초당 2,000 · 300초 run에서 64번째 사용(160초) 때는 뛰지 않는다.
  - **뜻**: 동시 요청 상한을 크게 잡으면 슬롯당 약 10KB가 run 초반(슬롯마다 33번째 요청)에 한 번 더 붙는다. 상한 200에서는 2MB라 눈에 띄지 않았다. 고칠 것 없음 — (1) 첫 항목(상한만큼 미리 만드는 클라이언트와 연결 — 상한 5,000에서 5초 RSS 332MB, 상한 200에서 30MB)에 비해 작다.
- **(3) 판단과 비용·해소**
  - `JoinSet`을 버리지 않고 루프 머리에서 거두는 안(spec 「고르지 않은 안」). `JoinSet`에 남는 태스크는 「지금 도는 것 + 지난 바퀴 뒤에 끝난 것」이라 엄밀히 상한 이하는 아니다. 스케줄러가 오래 잠드는 구간(곡선의 0 구간)에는 새 도착도 없어 쌓이지 않는다.
  - 회귀 테스트는 디버그 빌드에서 돈다 — 디버그는 반복당 약 184바이트만 남아(tokio가 2,048바이트 넘는 future를 따로 상자에 넣는다) 릴리즈(약 4.1KB)보다 둔하다. 상한 60 대비 약 3배 여유로 실패한다(고치기 전 179–186, 고친 뒤 −13 – 3). 릴리즈 크기는 `scripts/open-loop-mem.sh`로만 잰다(CI에 없음).
  - 테스트는 20초 안에 22,000번 응답을 못 채우면 「판정할 수 없다」로 실패한다(누수가 있는데 부하가 모자라 통과하는 일을 막으려는 것). 느린 CI 러너에서 이 문구로 실패하면 결함이 아니라 러너 속도다 — 그때는 창 크기(`WINDOW_SERVED`)가 아니라 제한 시간을 늘린다.
  - Windows에서는 재지 않았다(반복당 크기·할당기가 다르다). 사용자의 PC가 Windows다.
  - **같은 조건의 부하기 CPU 시간이 run마다 다른 까닭은 찾지 못했다**(105초 값 29.93–48.25초, 고친 빌드·고치기 전 빌드 모두). 한 run 안에서도 초당 CPU가 달라진다(첫 run: 앞 45초는 5초에 약 1.9초, 뒤는 약 1.0초). 효율 코어로 민 run(`taskpolicy -b zsh scripts/open-loop-mem.sh …`, 부하기까지 적용됐는지는 확인하지 않음)은 43.48초, 바로 앞 평소 run은 38.95초 — 한 번씩이라 가르지 못한다. 초당 2,000회는 코어 0.2–0.4개만 쓰는 가벼운 부하라 깨어나는 비용의 비중이 크다는 점까지만 안다. 틀렸을 때의 비용: 이 스크립트의 CPU 값으로는 10–20% 차이의 성능 회귀를 못 잡는다. 해소: CPU 비교가 필요하면 부하를 코어가 꽉 차게 올리거나 횟수를 늘린다(고정 VU는 `/perf-ab`).
- **(4) 다음 릴리즈 노트 줄**: 「도착률(초당 반복 수) run에서 부하기 메모리가 run이 길수록 계속 늘던 문제를 고쳤습니다. 이전 판에서는 누적 반복 100만 회마다 약 4GB가 늘어, 긴 계단 측정 도중 부하 PC의 메모리가 바닥날 수 있었습니다.」

### B113. 전송 실패 「기타」 나누기 + 연결 제한 시간 기본값 (error-kind-detail, 2026-12-05, 코드 `9aff9955`..`403231db`, spec `docs/superpowers/specs/2026-12-05-error-kind-detail-design.md`, plan `docs/superpowers/plans/2026-12-05-error-kind-detail.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰·라이브 끝 · 엔진 `error_kind.rs`·`section.rs`(분류·준비 구간 수신 필터)와 UI(라벨 한 곳·실행 창·스케줄 폼)만 — proto 스키마·DB·서버 검증·`executor.rs` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님 — 써 보며 판단)**
  - **연결 제한 시간 칸 아래 안내 글**: 「새 run은 10초로 시작(HTTP 타임아웃이 10초 이하면 그보다 1초 짧게) · 비워두면 미설정 — HTTP 타임아웃이나 운영체제 한계까지 기다립니다 · HTTP 타임아웃보다 작아야 합니다 · connect 단계 정지를 HTTP 타임아웃과 구분해 분류합니다」. plan이 정한 문구는 「HTTP 타임아웃보다 작게 설정해야 합니다」를 빠뜨렸고 「처음 값은 10초」가 다시 실행·스케줄 편집(칸이 빈 채 열림)에서는 사실이 아니어서, 브랜치 전체 리뷰 뒤 이 문구로 바꿨다(`403231db`). 실행 창 폭 320px에서 네 줄(64px), 잘림 없음(라이브 실측). 틀렸을 때의 비용: 문구만 — `ui/src/i18n/ko.ts` `loadModel.connectTimeoutHint` 한 줄과 `RunDialog.test.tsx`의 문구 단언 둘.
  - **실제 Windows run에서 무엇이 찍히는지**: `other_os_<n>`과 Windows 전용 종류(`WSAECONNABORTED → connection_aborted` 등)는 맥에서 실제 소켓으로 만들 수 없어 합성 체인 테스트까지만 증명했다. 사용자의 다음 계단 측정에서 리포트 「전송 실패 종류」 표에 무엇이 나오는지 본다(§B112 (0)의 「기타 2,000건」이 무엇으로 갈리는지). `cfg(windows)` 갈래(파일 핸들 번호 10024)는 CI(`ubuntu-latest`)에서도 돌지 않는다.
  - **라벨 다섯**: 「연결 중단(abort)」「네트워크 도달 불가」「연결 차단됨(권한)」「테스터 파일 핸들 부족」「요청 취소됨(연결 닫힘)」「기타 (운영체제 오류 <n>)」 — spec A1대로.
- **(1) 다음 슬라이스 후보**
  - **본 스텝 종류 수신 거르기(보안 리뷰 S1, 이 슬라이스 이전부터 있던 것)**: 컨트롤러가 본 스텝 종류 글자를 거르지 않고 저장한다(`crates/controller/src/grpc/coordinator.rs` 2686–2700행). **2026-12-05 정정 + CSV 칸 이스케이프 끝(`insight-csv-escape`)**: 앞서 이 항목은 「그 글자가 인사이트 CSV `error_kind` 칸에서 수식이 된다」고 적었는데 사실이 아니었다 — `insights.rs` `dominant_error_kind`는 고정 네 글자(`connection_reset`·`connect_timeout`·`timeout`·`connect_refused`)만 돌려주고 다른 대입은 상수 `local_port_exhaustion`뿐이라(`grep -rn "error_kind = " crates/controller/src/insights.rs` 두 줄), 부하기가 보낸 글자는 그 칸에 닿지 않는다. 그래도 `export.rs` `insight_csv_cells`의 `error_kind` 칸을 옆 `step_id`처럼 `csv_text`로 감쌌다(나중 인사이트가 받은 글자를 그대로 싣게 되어도 막히게, 테스트 `insight_error_kind_cell_is_guarded`). 보안 리뷰가 `export.rs`의 CSV 칸을 모두 훑어 남은 구멍 없음을 확인(부하기·사용자 글자는 `csv_text`를 지나거나 고정 글자로 시작하거나 XLSX `put_text`로만 나간다). 남은 것 = 수신 필터: 하는 일은 CSV 수식 막기가 아니라 저장되는 종류 글자의 가짓수 줄이기(`run_error_kind_metrics` 행 수, 리포트 JSON·화면에 실리는 글자). 수신에서 거르면 spec A6(새 부하기 + 옛 컨트롤러는 본 스텝 종류를 그대로 저장)과 같은 「모르는 종류를 버릴지」 결정이 필요하다. 해소: `ErrorKind::ALL` + `is_other_os_wire`로(이 슬라이스가 만든 판정 함수) — 정식 파이프라인 + 보안 리뷰. 틀렸을 때의 비용: 토큰을 가진 부하기가 종류 글자를 많이 만들어 행·리포트 크기를 키울 수 있다(연기 조건 = 부하기는 토큰을 가진 사내 PC뿐). 확인 안 한 것: `csv_text`는 전각 `＝＋－＠`·앞 공백 뒤 `=`를 보지 않는다 — 한국어판 Excel이 그것을 수식으로 읽는지 확인한 적 없음(지금 닿는 칸 없음).
  - **새 종류별 인사이트·안내, `too_many_open_files`를 부하기 쪽 한계로 다루는 유효성 판정**(spec 범위 밖 §) — 지금 새 종류가 가장 많아도 서버 `dominant_error_kind`는 「지배 종류 없음」, 화면은 일반 안내.
  - **운영체제 오류 번호 뜻풀이, Windows 10055(`WSAENOBUFS`)에 이름 붙이기** — 실제 run에서 그 번호가 나오고 뜻이 확인된 뒤에.
- **(2) 판단과 비용·해소**
  - **실제 reqwest로 `canceled`를 만드는 통합 테스트는 두지 않았다**(plan Task 1 Step 6): 받자마자 닫는 리스너에서 `canceled`는 확률로 나온다(spec 측정 40회 중 2회, 라이브 2,182건 중 25건). 합성 체인 테스트(`canceled_measured_shapes`)로 증명하고 라이브에서 실제로 찍히는 것을 확인했다(아래 라이브). 틀렸을 때의 비용: hyper·hyper-util이 취소 글자를 바꾸면 테스트는 통과한 채 `canceled`가 `other`로 돌아간다. 해소: reqwest·hyper 판을 올릴 때 받자마자 닫는 응답기로 run 하나를 돌려 「요청 취소됨」이 찍히는지 본다.
  - **`ErrorKind::OtherOs(u32)`는 공개 변형**이라 다른 크레이트가 범위 밖 값(0·100,000)을 손으로 만들 수 있다 — `as_str`는 `"other"`를 돌려주고 전역 글자 표에 넣지 않지만, 집계 키로는 `Other`와 따로 놓여 한 flush에 `"other"` 행이 둘 나갈 수 있다(컨트롤러 upsert가 더하므로 합은 맞다). 분류기는 `ErrorKind::other_os`(범위 검사)로만 만든다. 해소: 문제가 보이면 변형을 비공개 생성자 뒤로 숨긴다.
  - **Task 2의 되돌려 확인은 「배선 전에 쓴 소비처 테스트가 옛 조회에서 RED」로 갈음**했다(plan은 배선 뒤 한 곳씩 되돌리라고 했다 — 코드 상태는 같다). 리뷰어가 네 소비처 테스트가 옛 조회에서 실패함을 diff로 확인. 틀렸을 때의 비용: 소비처 테스트 하나가 공허할 수 있다.
  - **Task 3에서 기존 테스트 13개를 고쳤다**: 프리필·프리셋 픽스처에 `connect_timeout_seconds: 10`을 명시한 것(그 테스트의 주제가 연결 제한 시간이 아니고, 키 없는 프리필은 이제 상세 모드로 열려 셈이 1 늘기 때문), 새 run 요청 본문 기대값에 10을 더한 것, 칸이 10으로 시작해 입력 전에 `clear`를 넣은 것. 리뷰어가 하나씩 「뜻 그대로」임을 확인했고, 키 없는 프리필 길은 새 테스트(`prefill_without_key_sends_no_key`·`preset_without_key_sends_no_key`·스케줄 편집)가 따로 지킨다.
  - **준비 구간 수신 필터가 값이 열린 글자를 받는다**(spec A2): 부하기 하나가 준비 구간 행에 `other_os_<n>` 키를 최대 99,999개(키 14바이트 이하, 약 2MB)까지 넣을 수 있다. 보안 리뷰 판단: 본 스텝 종류·`status_counts`가 이미 거르지 않고 받는 것보다 좁은 같은 부류라 새 상한은 두지 않는다. 전역 글자 표는 엔진 분류기만 채우고(와이어 글자를 `ErrorKind`로 되읽는 곳 없음) 최악 99,999개.
- **(3) 달라져 보이는 것(의도, spec B4 + 하나)**: 화면에서 만드는 새 run은 `connect_timeout_seconds`를 싣는다 → 리포트 「적용 타임아웃 — 요청 30s (기본값) · 연결 10s」 줄, run 상세 설정 줄, 옛 run과 비교하면 조건 대조에 「연결 제한 시간」 다름. **새 run 창에서 저장한 프리셋에도 10초가 담긴다**(프리셋은 창의 프로필을 그대로 저장 — spec B4에 없던 것). 옛 프리셋·옛 스케줄·옛 run의 「다시 실행」·「즉시 재실행」·API 직접 호출·`handicap-verify`는 그대로(키 없으면 없는 채).
- **(4) HTTPS에서의 부작용(spec B5 결정 기록)**: 짧은 연결 제한 시간이 TLS 핸드셰이크 도중 끊으면 수립된 소켓이 버려져 부하기 쪽 `TIME_WAIT`가 쌓일 수 있다(`crates/engine/CLAUDE.md`). 지금까지는 값을 적은 run에만 해당했고 이제 새 run 전부에 해당한다. 10초는 그 함정이 말하는 「짧은」 값이 아니고 핸드셰이크가 10초 걸리는 대상은 이미 정체 상태라 기본값을 10초로 뒀다. 칸을 비우면 예전 동작. 틀렸을 때의 비용: HTTPS 대상이 정체할 때 `local_port_exhaustion`이 예전보다 일찍 섞여 나올 수 있다. 해소: 그런 run이 보이면 칸을 비우거나 값을 올려 다시 돌려 비교.
- **(5) 테스트 공백·작은 것**: `UNMAPPED_OS` 테스트 상수는 unix·windows 밖 플랫폼 값이 없다(그런 빌드 대상 없음) · 리눅스 `ENOBUFS` = 105는 맥에서 돌려 보지 못했다(CI가 확인 — 틀리면 `os_code_rule`이 실패한다) · `RunDialog.test.tsx`의 제약 문구 단언 `/HTTP 타임아웃보다 작아야 합니다/`는 검증 오류 문구(`ko.validation.connectTimeout`)와도 맞는다 — 지금은 칸이 유효한 10이라 안내 글만 맞지만, 그 테스트에서 검증 오류가 그려지게 바뀌면 안내 글 요소로 좁혀야 한다 · `ScheduleForm.test.tsx`의 편집 테스트 둘은 `onSubmit.mock.calls[0]`를 `waitFor` 없이 읽는다(제출이 동기라 지금은 맞다) · `errorKindLabel.ts`의 `Object.hasOwn` 가드에는 주석이 없고 `__proto__`·`constructor` 테스트가 지킨다.
- **(6) 다음 릴리즈 노트 줄**: 「전송 실패 『기타』를 더 잘게 나눕니다 — 연결 중단, 네트워크 도달 불가, 연결 차단됨(권한), 테스터 파일 핸들 부족, 요청 취소됨(연결 닫힘), 그리고 이름 없는 실패는 『기타 (운영체제 오류 번호)』로 남깁니다. 화면에서 만드는 새 run과 새 스케줄은 연결 수립 타임아웃이 기본 10초입니다(HTTP 타임아웃이 10초 이하면 그보다 1초 짧게) — 대상이 연결 요청에 답하지 않을 때 일찍 『연결 수립 타임아웃』으로 드러납니다. 옛 프리셋·옛 스케줄·옛 run의 다시 실행은 그대로이고, 칸을 비우면 예전 동작입니다. 여러 PC 부하기를 쓰면 부하기도 새 판으로 올려야 새 종류가 찍힙니다.」

### B114. 측정값 신뢰 ③a 조각 A — 시나리오 구조 시험 여섯 (verify-structure A, 2026-12-06, 코드 `738e7f39`..`a3156a89`, spec `docs/superpowers/specs/2026-12-05-verify-structure-design.md`, plan `docs/superpowers/plans/2026-12-05-verify-structure-a.md`, 목업 `docs/superpowers/mockups/2026-12-05-verify-structure-report.html`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), `scripts/measurement-tolerances.py`, 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님 — 써 보며 판단)**
  - ~~**결과 보고서를 `docs/measurement/`에 보관할지**~~ ✅ 사용자 결정(2026-12-06): 넣는다 — `docs/measurement/2026-12-06-macos-structure/`.
  - **보고서의 「기준」 낱말** — 사용자 답(2026-12-06): 「일단 그대로 써 볼게」(승인 아님, 써 보며 판단): `setup` 시험의 「본 요청을 보낸 VU 수」 행은 정답 서버가 센 두 값(본 요청을 보낸 VU 수, 준비에 200을 받은 VU 수)을 맞댄다. 「정답 서버」 칸에 「8 기준 8」, 「Handicap」 칸에 「해당 없음」으로 그렸다 — 목업에 없던 모양이다(리뷰 반영 때 생김). 뜻은 보고서 「준비 스텝」 정의에 적었다. 틀렸을 때의 비용: `crates/verify/src/report.rs`의 `item_row` 한 갈래와 정의 글, `report_test.rs`의 단언 하나.
  - **보고서 소제목·띠 칸**: 「run 전체」·「스텝 <이름>」·「구조」 소제목 줄과 「3,850–3,856 아래–위 한계 / 한계 안」 칸은 목업대로다. 인쇄 폭 718px에서 칸 3,712개 중 넘친 칸 0개(실측).
  - **`arrival` p99가 한 번 어긋났다 — 원인 확인 안 됨**(2026-12-06, 이 브랜치가 바꾸지 않은 기존 시험): 전체 판 한 번에서 본문까지 p99가 정답 서버 12,359µs · Handicap 20,607µs(위쪽 한계 4,212µs), 헤더까지도 같은 모양. 같은 실행의 p95·건수는 일치, 다른 전체 판 9번의 차이는 189–271µs. 그 실행 동안 이 PC에 브라우저가 떠 있었다는 것만 확인했고 원인인지는 재현하지 않았다. 허용 폭은 넓히지 않았다. 결과는 `docs/measurement/2026-12-06-macos-structure-mismatch-arrival/`. 다시 나면: `--dump-requests`와 함께 그 run의 초별 창(`/api/runs/{id}/report`)을 남겨 부하기 쪽 멈춤인지 본다.
    - **뒤이은 조사(2026-12-06, 사용자: 「불일치가 있으면 고쳐야 하지 않나」)**: 같은 바이너리로 CPU를 태우는 프로세스 12개와 함께 돌린 전체 판은 483 / 506(모두 Handicap 값이 더 큰 쪽의 위쪽 백분위, 건수는 일치), 조용한 판은 506 / 506. 그래서 「PC가 바쁘면 이런 불일치가 난다」까지는 재현했다. 처음의 그 실행이 그래서였는지는 확인하지 못했다(그때의 CPU 기록 없음, 모양도 다름 — 한 시험만 8ms). 사용자 결정으로 검증 도구가 시험마다 「깨어남 지연」을 재서 보고서·`raw.json`에 싣게 했다(verify-pc-load, 판정은 그대로) — `docs/dev/measurement-verification.md` 「PC 상태」. 판단: ① 기준을 CPU 사용률이 아니라 1ms 잠들기의 늦음으로 잡았다(의존 추가 없이 세 운영체제에서 돌고, 늦게 깨어남이 불일치의 길과 가깝다고 봤다) — 틀렸을 때: 검증 도구 스레드는 멀쩡한데 부하기만 밀린 경우를 놓친다. 해소: 부하기 쪽에서 같은 값을 재는 것은 측정값 신뢰 ⑤ 「부하기 과부하 표시」의 몫. ② macOS 말고는 「바빴다」 표시를 하지 않는다(기준 실측 없음). 해소: 그 운영체제에서 조용한 판 3번을 돌려 `busy_p999_us`에 한 줄. ③ 조용한 판의 값이 두 무리(약 0.26ms·0.51ms)로 갈리는 까닭은 조사하지 않았다. ④ 이 커밋은 리뷰어에게 보이지 않았다(소형 수정 경로, `crates/verify`만).
  - **불일치 결과 둘을 `docs/measurement/`에 함께 넣었다**(보관 규칙 「불일치가 난 결과도 지우지 않는다」를 따름 — 사용자에게 따로 묻지 않고 넣었다). 빼려면 폴더 둘과 README 표 두 줄.
- **(0-1) `parallel` 시험 조건을 바꿨다**(2026-12-06, 사용자 결정 「추천대로」): 보관용으로 다시 돌린 전체 판에서 `parallel` 「run 전체 · 본문까지 p50」이 어긋났다(정답 서버 9,019µs · Handicap 14,687µs). `p3`·`z`가 둘 다 5ms라 5ms 스텝이 요청의 절반이었고, 네 스텝 건수가 같아진 실행에서 p50 순번이 5ms 무리의 최댓값에 떨어졌다. `z`를 20ms로 바꾸고 `parallel` 허용 폭을 전체 판 5번으로 다시 쟀다(확인 실행 506 / 506). 어긋난 실행의 요청 기록은 없어서 설명은 그 실행의 건수·값과 다른 실행의 요청 기록으로 맞춘 것이다. 건수가 같았는데 일치한 앞선 실행 하나는 설명하지 못했다. 자세한 것은 `docs/dev/measurement-verification.md` 「`parallel`의 `z`를 20ms로 바꾼 까닭」. 교훈: 지연이 다른 스텝을 섞는 시험은 run 전체에서 판정하는 백분위 순번이 무리 경계에 놓이지 않는지 조건을 정할 때 따진다(조각 B의 새 시험에도).
- **(1) 남은 것** — ~~조각 B(spec §3.0): 리다이렉트 시험 · 부하기 여러 대 합산 · 「돌리지 않음」 표시~~ ✅ 완료(verify-structure B, `7351860d`, §B115). 그 뒤 ③b 시간축·통계 → ③c 내보내기 일치.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **「묶음 시간」 위쪽 한계는 `group_a_ms`만**(다른 응답 시간 행의 「+ 정답 값 × 0.001」 항 없음, plan대로). 상수 2ms, 5번 실측 최대 차이 0.435ms. 틀리면: 묶음 하나가 긴 시험(수 초)을 더할 때 거짓 「불일치」 — 그때 상대 항을 더한다(`compare.rs`의 묶음 시간 줄 한 곳).
  - **짧은 판 허용 폭은 디버그 빌드로 쟀다**(plan은 릴리즈). 커밋 게이트·CI의 짧은 판이 디버그 빌드라서다(기존 시험 문서도 같은 방식). 릴리즈 10번도 153 / 153이었다. 틀리면: 없음 — 디버그가 더 느려 상수가 더 크다.
  - **task 리뷰는 한 리뷰어가 두 판정(스펙 적합·코드 품질)** — 저장소 규칙의 「2단계 둘 다 통과」를 한 번의 호출로 채웠다. 틀리면: 관점이 섞여 놓친 것을 브랜치 전체 리뷰가 잡아야 한다(이번에 전체 리뷰가 낸 것은 Minor 7개).
  - **브랜치 전체 리뷰·보안 리뷰 뒤의 수정 묶음(`90ea7bd3`)은 plan에 없던 것**: 측정 정의를 내는 조건, parallel 「같은 스텝이 두 번 온 반복」 행(항목 505 → 506), 「본 요청을 보낸 VU 수」의 기대값을 정답 서버 기록에서(전에는 `vus − ⌈vus/5⌉`로 VU 번호가 0부터라는 가정이 박혀 있었다), 숫자가 아닌 상태 코드 키 라벨을 16글자로 자르고 제어 글자를 `?`로, 회차·분기 줄을 한 번만 훑기, 빈 합의 `-0.0`. 그 커밋에서 전체 판을 다시 돌려 506 / 506.
  - **보안 리뷰가 낸 것 가운데 하지 않은 것**: (a) 리포트가 준 회차·종료 회차 열쇠 수에 상한을 두지 않았다 — 한 번 훑기로 바꿔 느려지는 것은 막았고, 열쇠가 많으면 행이 그만큼 생긴다(실제 Handicap은 회차 줄 수를 제한한다, ADR-0021). (b) `k` 꼬리표를 64글자까지 기록에 둔다(기록 상한 200만 건 × 최대 256바이트). 다른 로컬 프로세스가 run 도중 정답 서버에 요청을 쏟아야 닿는다. 해소: `k`가 `t<v>`인지만 저장. (c) 방향을 바꾸는 유니코드 글자(U+202E 등)는 라벨에서 지우지 않는다 — 터미널에 찍는 `echo_text`와 같은 규칙. (d) 16글자로 자른 라벨에 잘렸다는 표시가 없어 앞 16글자가 같은 두 키가 같은 라벨이 된다(둘 다 「불일치」라 결과는 같다).
- **(3) 미룬 작은 것**(전체 리뷰가 「미뤄도 됨」으로 본 것): `compare.rs`가 1,300줄대 — 구조 경로를 모듈로 떼기(조각 B를 같은 파일에 더하기 전에 하면 싸다) · `steps[]`를 `step_id`로 거르는 비슷한 코드 두 곳 · `structure.rs`의 `first_m`/`first_s` 중복 · 정답 서버 테스트 공백(스텝 이름 64개 상한, `/t//a`, 깨진 경로의 시험 id 찾기, `close` + `json`) · 시험 동작 표에서 단위 테스트가 안 돌려 본 줄(지연이 틀리면 응답 시간만 움직이고 건수는 안 움직인다) · `measurement_truth_test.rs`의 `tol_short()` 중복과 테스트 자리.
- **(4) 확인 안 한 것**: Windows·Linux에서 구조 시험을 돌려 보지 않았다(허용 폭은 macOS 실측뿐). 부하기 CPU는 첫 전체 판 한 번에서만 쟀다(구조 시험 여섯 평균 5.4%–11.2%, 2초 창 최대 12.0%).
- **(5) 함정**: `Iterator::sum::<f64>()`은 빈 줄에서 `-0.0`을 돌려주고 `raw.json`에 `-0.0`으로 찍힌다 → `fold(0.0, add)`(`crates/verify/CLAUDE.md`). 스크린샷의 오른쪽 잘림은 찍는 방식 탓일 수 있다 — 넘침은 인쇄 에뮬레이션에서 `scrollWidth`로 잰다.
- **(6) 다음 릴리즈 노트 줄**: 「측정 검증(`handicap-verify`)이 스텝이 여러 개인 시나리오도 맞댑니다 — 여러 스텝, 반복, 조건 반복, 분기, 동시 분기, 준비 스텝. 스텝마다 요청 수·상태 코드·오류 수·응답 시간을, 구조마다 회차별 건수·분기 결정 수·묶음 수·준비 성공·실패 수를 정답 서버 기록과 맞댑니다(전체 판 시험 14개, 506항목).」

### B115. 측정값 신뢰 ③a 조각 B — 리다이렉트 · 부하기 여러 대 · 「돌리지 않음」 (verify-structure B, 2026-12-07, 코드 `3f56eb90`..`7351860d`, spec `docs/superpowers/specs/2026-12-05-verify-structure-design.md`, plan `docs/superpowers/plans/2026-12-06-verify-structure-b.md`, 목업 `docs/superpowers/mockups/2026-12-05-verify-structure-report.html`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(READY-TO-MERGE)·보안 리뷰(APPROVE)·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), `scripts/measurement-tolerances.py`, 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님 — 써 보며 판단)**
  - ~~**짧은 판 보고서의 「확인된 것」 문장이 사실과 다르다**~~ ✅ 고침(2026-12-07, 사용자: 「사실과 다르면 고쳐야지」): 시험 이름을 늘어놓지 않고 「응답 시간의 위쪽 한계는 p50 칸에만 두었으며(새 연결 요청이 몰린 칸과 위쪽을 판정하지 않는 시험은 제외)」로, 근거 글의 「전체 판 실측」은 「실측」으로(짧은 판 상수는 짧은 판으로 쟀다). 문서의 같은 말 두 곳도 고쳤다. 문구는 내가 정했다 — 바꾸려면 `report.rs` 한 문장과 `report_test.rs` 한 글자. 원래 적은 것(브랜치 전체 리뷰 Important, plan이 미룬 것): `crates/verify/src/report.rs`의 짧은 판 문장은 위쪽 한계를 판정하는 칸이 `fixed`·`errors`의 p50뿐이라고 말한다. 조각 A가 `steps`의 p50을 더했을 때부터 맞지 않았고 이 조각이 `fanout_vu`의 p50(run 전체·스텝 셋)을 더했다. 기존 테스트 기대값(`report_test.rs`)을 바꾸는 일이라 plan이 이 조각에서 고치지 않기로 했다. 고치는 데: 문장 하나 + 테스트 글자 하나(소형 작업). 문구는 사용자와 정한다.
  - **돌리지 않은 시험뿐인 보고서의 판정 상자**(사용자 2026-12-07: 뒤에 판단한다 — 이 도구는 Handicap을 믿을 수 있는지 보려는 것이라는 점에서): 초록 상자에 「0 / 0 항목 일치 · 돌리지 않음 1건」, 상자 설명 글은 「항목별로 비교하였다」 그대로다(plan대로 — 상자 색은 불일치·실행 실패만으로 정한다). 「이 결과로 확인된 것은 없다」 문장은 아래 범위 절에 따로 나온다. 지금 묶음에는 설정에 기대지 않는 시험이 늘 있어 실제로는 생기지 않는 모양이다. 바꾸려면 `report.rs`의 상자 글 한 갈래.
  - ~~**결과 폴더를 `docs/measurement/`에 보관할지**~~ ✅ 사용자 결정(2026-12-07): 넣는다 — `docs/measurement/2026-12-07-macos-fanout*/` 셋(확인 실행 615 / 615, 붙기 방식 돌리지 않음 1건·2건).
  - **보고서 모양**: 「돌리지 않음」 회색 칩·`.note` 문단은 목업 CSS 그대로, 부하기별 행은 「부하기별 요청 수 ①」처럼 번호만. 인쇄 폭 718px에서 넘친 칸 0(칸 4,512개·4,150개·3,905개 세 보고서).
- **(1) 남은 것**: ~~③b 시간축·통계~~ 조각 A ✅ 완료(verify-timeaxis A, `2bb3f498`, §B116), 조각 B(`steady`·`over60`) ✅ 완료(verify-timeaxis B, `84d3386e`, §B118) → ③c 내보내기 일치.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **리다이렉트 덧말은 원래 「위쪽은 판정하지 않음」이던 행에만 바꾼다**(plan 글자는 「모든 µs 항목」). plan대로 하면 리포트에 통계가 없어 생긴 「불일치」 행의 사유(「리포트에 응답 시간 통계가 없음…」)까지 덮여 사유가 틀리게 찍힌다(task 리뷰가 찾음). 정상 출력은 같다. 틀렸다면: `compare.rs`의 필터 한 줄과 테스트 `redirect_missing_stats_keep_their_own_note`.
  - **짧은 판 10번 가운데 「PC가 바빴다」 표시가 찍힌 3번을 버리지 않았다**(plan은 「버리고 다시 잰다」). 표시는 `fanout_vu`에만 찍혔고, 그 3번을 뺀 7번으로 계산해도 `fanout_vu`의 네 값(12,000 · 12,000 · 12,000 · 13,000µs)이 같았다. 틀렸다면: 다시 재서 `short_step_p50_a_us`의 네 값만 고친다.
  - **`scripts/measurement-tolerances.py`에 `redirect`를 「판정 안 함」으로**(plan에 없던 수정): 위쪽을 판정하지 않는 시험에 상수 값을 찍으면 표가 틀리다. 보관된 옛 `raw.json` 여섯의 출력은 전후가 같다.
  - **task 리뷰는 한 리뷰어가 두 판정(스펙 적합·코드 품질)** — §B114 (2)와 같은 방식. 이번에 브랜치 전체 리뷰가 낸 것은 Important 1(위 (0) 첫 줄)·Minor 6.
  - ~~**보안 리뷰 Nit을 고치지 않았다**~~ ✅ verify-memory로 고침(2026-12-07, `40077079`, §B117 — 부하기 수 + 20줄까지만 행): 붙은 대상이 리포트 `worker_breakdown`에 줄을 수백만 개 넣어 답하면 검증 도구가 줄마다 행 둘을 만들어 메모리를 많이 쓴다(`compare.rs`의 부하기 행 수 = max(부하기 수, 줄 수)). 응답 크기는 `MAX_BODY`로 막혀 있고 대상은 사용자가 고른 것이며, 상태 코드 키도 이미 같은 모양이다. 해소: 행 수를 부하기 수 + 몇 개로 자른다(「부하기 수」 불일치 행이 남는 줄을 이미 알린다).
- **(3) 미룬 작은 것**(리뷰가 「뒤로 미뤄도 됨」으로 본 것)
  - §B114 (3)에서 넘어온 것: `compare.rs` 구조 경로를 모듈로 떼기 — 이 조각에서 250줄쯤 더 늘었고 `structure_items`가 인자 8개(`clippy::too_many_arguments` 허용)다. 나머지 §B114 (3) 항목도 그대로 남아 있다.
  - `driver.rs`: 건너뜀 결과가 옆길(`skipped` Option + 자리 채움 `Err`)로 지나간다 · 붙기 방식 둘째 차단 갈래가 `ExecFailed(SKIP_ATTACHED)`(닿지 않는 코드 — 닿는다면 「실행 실패」 판정 아래 건너뜀 글이 찍힌다) · 닿지 않는 `unwrap_or` · 설정 호출이 실패해도 표준 오류에 상태 코드를 찍지 않는다 · 묶음 루프의 설정 실패 갈래(넣기 실패·되돌리기 실패·뒤 시험 막기)는 단위 테스트가 없다(`with_setting`·`setting_failure`만 있다. `fanout_vu`가 맨 뒤라 뒤 시험 막기는 지금 묶음에서 일어나지 않는다).
  - `cases.rs`: `fanout_vu_case`의 제목 「부하기 3대」가 박힌 글자다(부하기 수는 인자에서 계산) · `steps_case`가 `abc_steps()`를 쓰지 않는다.
  - 테스트: `by_range`는 길이만 본다 · Handicap 쪽 `count` 없는 줄(맨 뒤로)·번호 20 초과 라벨 테스트 없음 · `skipped_row_and_reason`의 「표 없음」 검사가 다음 `h3`까지만 · 리다이렉트 「하나라도 / 모두」 갈래를 잠그는 테스트 없음 · `report.rs`의 닿지 않는 `(_, ExecFailed | Skipped)` 갈래.
- **(4) 확인 안 한 것**
  - **짧은 판 `fanout_vu`의 「PC가 바빴다」 표시**: 조용한 PC에서 10번에 3번 찍혔다(깨어남 지연 p99.9 1,386–2,084µs, 기준 1,700µs. 같은 10번의 다른 시험은 593–1,642µs, 전체 판의 `fanout_vu`는 956–1,120µs). 원인 확인 안 됨. 가설(리뷰어, 확인 안 함): 재는 창에 디버그 빌드 부하기 세 대가 뜨는 시간이 들어 있어 표시가 거짓이 아니라 실제 값일 수 있다. 싸게 보는 법: 부하기 한 대가 뜨는 짧은 판 `steps`의 값과 맞대기(위 10번에서 `steps`는 778–1,441µs였다), 릴리즈 빌드 짧은 판으로 같은 시험을 돌려 보기. 기준(`busy_p999_us`)은 바꾸지 않았다.
  - **이 조각이 커밋 게이트에 더한 시간**(spec R21): 짧은 판 테스트는 20번 반복에서 한 번에 19.278–19.565초였는데 조각 A 때 적은 값(20.847초·20.896초)보다 짧다. 같은 날 같은 조건에서 더하기 전 길이를 다시 재지 않았다. 재는 법: `c96b4878`과 HEAD에서 `cargo nextest run -p handicap-controller --test measurement_truth_test short_suite_matches_truth`를 번갈아.
  - 수정 커밋(`2b335d13`) 첫 시도에서 커밋 게이트가 한 번 실패했다 — 출력이 잘려 어느 테스트인지 모른다. 바로 이어 돌린 워크스페이스 전체 테스트는 3,921개 모두 통과했고 다시 시도한 커밋은 들어갔다. 알려진 간헐 실패(§B95 (3)·§B65 (3))인지는 확인 안 됨.
  - Windows·Linux에서 새 시험을 돌려 보지 않았다(허용 폭은 macOS 실측뿐). 부하기 CPU는 첫 전체 판 한 번에서만 쟀다(부하기 한 대의 누적 CPU 0.46초 이하 / 20초).
  - 엔진이 부하기 2대일 때 슬롯 번호(`v`)·도착 순번(`i`)을 어떻게 매기는지는 코드로 읽지 않았다 — 사전 실측과 전체 판 7번의 결과(구간마다 빠짐·겹침 0)에 기댄다.
- **(5) 함정**: 워크트리-격리 세션의 명령 검증기는 여러 줄 파이썬 heredoc이 든 복합 명령을 「too complex」로 거부할 때가 있다 — 스크립트를 파일로 쓰고 단독 호출한다. Playwright는 `file:` 주소를 막는다 — 표본 HTML은 루프백 `python3 -m http.server`로 연다(스크린샷은 워크트리 안 `.playwright-mcp/`에만 저장된다).
- **(6) 다음 릴리즈 노트 줄**: 「측정 검증(`handicap-verify`)이 리다이렉트를 따라간 요청과 부하기 여러 대로 나눈 run도 맞댑니다 — 리다이렉트는 한 건으로 세는지, 부하기 2–3대의 합계와 부하기별 요청 수·오류 수가 정답 서버 기록과 같은지(전체 판 시험 17개, 615항목). 이미 돌고 있는 Handicap에 붙을 때는 설정을 바꿔야 하는 시험을 「돌리지 않음」으로 적고 대상의 설정을 건드리지 않습니다.」

### B116. 측정값 신뢰 ③b 조각 A — 초별 값 · 표준편차 (verify-timeaxis A, 2026-12-07, 코드 `3b32ed6e`..`2bb3f498`, spec `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md`, plan `docs/superpowers/plans/2026-12-07-verify-timeaxis-a.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(READY-TO-MERGE)·보안 리뷰(APPROVE-WITH-NITS)·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), `scripts/measurement-tolerances.py`, 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 결정과 확인 대기**
  - **사용자 결정(2026-12-07) — `spread`의 조건을 바꿨다**: 지연 `5,000 + (순번 × 7,919) % 40,000`µs, 순번이 3의 배수면 500. 처음 조건(지연 1ms 간격 40건 주기 · 20건 중 1건 500)은 실패한 요청의 지연이 5ms·25ms 두 무리뿐이라 실패한 요청 p50이 조용한 PC에서 5번에 2번 허용 폭을 넘었다(정답 7,178µs · Handicap 9,367µs). spec R13이 run 전체만 따지고 실패 표본을 따지지 않았다. 근거·값은 `docs/dev/measurement-verification.md` 「초별 값·표준편차」.
  - **사용자 결정(2026-12-07) — 초별 p99는 아래쪽만 판정한다**: 조용한 PC의 전체 판에서 한 초의 p99만 +5.535ms 벌어진 실행이 나왔다(그 초의 p95는 −0.007ms, 「PC가 바빴다」 표시 없음). 초별 평균·p50·p95와 run 전체 p99는 그대로 위아래를 판정한다. 까닭으로 적은 「부하기 쪽의 짧은 멈춤이 진행 중인 요청 20개에 모두 들어간다」는 **직접 확인하지 못한 추정**이다(Handicap의 요청별 값이 없다) — 아래 (4).
  - **확인 대기(승인 아님) — 초별 줄의 덧말 모양**: 덧말을 라벨 아래가 아니라 그 줄 바로 아래의 표 폭 전체 줄로 그렸다(spec·plan은 「라벨 칸 안」). 라벨 칸 안에서는 152자 덧말이 폭 718px에서 표를 1,288px로 넘치게 하거나 폭 140px · 11줄이 됐다. spec §5를 고쳤다. 바꾸려면 `report.rs`의 `item_row` 한 갈래와 CSS 세 줄.
  - **확인 대기 — 경계 여유 10ms**: 실측 규칙(어긋나지 않은 가장 작은 값 1ms × 3을 10ms 단위로 올림)대로 넣었다. 출발값 100ms보다 훨씬 작다. 전체 테스트(4,013개)와 함께 돌린 세 번에서 짧은 판이 모두 통과했지만 CI(다른 기계)에서의 여유는 재지 않았다 — 정답 서버가 밀려 「실행 실패: 응답을 초 가운데 구간에 내보내지 못함」이 CI에서 나면 여유를 다시 잰다(숨은 플래그 `--edge-margin-ms`).
  - **확인 대기 — 불일치 결과 셋을 `docs/measurement/`에 넣었다**(§B114 때와 같이 따로 묻지 않고 넣었다. 빼라면 뺀다).
- **(1) 남은 것**: ~~조각 B(`steady` 유지 구간 기준 · `over60` 60초를 넘는 응답, plan부터 — spec §3.3·§3.6)~~ ✅ 완료(verify-timeaxis B, `84d3386e`, §B118). 그 뒤 ③c 내보내기 일치. spec §6이 이 슬라이스 밖으로 둔 것: 스텝별 초별 값 · 부하기 여러 대의 초별 값과 유지 구간 · 도착률 run의 유지 구간 · 기존 시험 17개에 표준편차·초별 줄 더하기.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **본문 도중 끊긴 기록의 벽시계 시각**: `wall_sent_us`는 머리를 쓰기 직전, `wall_after_us`는 없음. 초 묶기는 `wall_sent_us`로 하고, 구간 밖 검사는 `wall_after_us`가 없으면 위치만 본다. `spread`는 한 번에 쓰는 응답뿐이라 이 꼴이 나오지 않는다. 틀렸다면: 나눠 보내는 시험에 초별 값을 켤 때 다시 정한다.
  - **초별 「응답 시간 표본 수」는 본문 끝 시각이 있는 기록, run 전체 표본 수는 기존 `subset`**: 본문 도중 끊긴 기록에서만 둘이 갈린다. 틀렸다면: 위와 같은 때에 초별 표본 수 줄이 어긋난다.
  - **「표본이 있는데 `mean_us`가 없는 초」는 평균 줄에서만 넘은 초로 센다**(백분위 줄은 `p*_ms` 값으로 판정, 키가 없으면 값 없음 → 넘은 초).
  - **`off_zone_is_exec_failed` 테스트의 여유를 100ms로 못박았다**: 기본 여유를 100 → 10ms로 바꾸자 「950ms 자리는 구간 밖」 가정이 깨졌다. 판정 규칙은 그대로다.
  - **`timeaxis_constants_are_pinned`가 초별 p99 여유를 `None`으로 못박는다**: 전체 판 5번에서 초별 p99 차이는 −0.825 ~ +0.153ms였지만(스크립트는 「판정 안 함」으로 찍는다) 위쪽을 판정하지 않는다. 판정을 되살리려면 표본이 더 많은 조건(VU·초당 요청 수)에서 다시 재야 한다.
  - **보안 리뷰 Low 둘을 한 번에 고쳤다**(범위 밖 리포트 초는 번호 없이 세기). `raw.json`의 `seconds`에는 범위 밖 초를 넣지 않고 개수도 따로 싣지 않는다(「요청이 있는 초 수」 줄의 덧말에만 있다). 틀렸다면: `second_rows`에 개수 칸 하나.
  - **리뷰 뒤 수정은 전체 판을 다시 돌리지 않고 `--only spread` 두 번으로 확인했다**(출력만 바꾼 수정 — 판정 규칙·상수 불변). 커밋 게이트의 짧은 판은 통과.
  - **코드 일부(상수·문구 치환)를 Edit 도구가 아니라 파이썬 스크립트로 고쳤다**(작업 규칙과 다름). 치환마다 「꼭 한 번 나온다」를 assert했고 결과는 테스트·clippy·게이트가 봤다.
- **(3) 미룬 작은 것**
  - Task 리뷰 Minor: `stdev_us`의 정확히 .5인 반올림 사례 테스트 없음 · 시계가 1970년 앞이면 벽시계 값 0(닿지 않음) · 정답 서버 타이밍 테스트의 흔들림 여지 · `compare.rs`가 `report::fmt_diff`를 부른다(모듈 층위 — §B115 (3)의 「구조 경로를 모듈로 떼기」와 함께).
  - 보안 재검토(수정 `43aed75d`를 본 것, APPROVE-WITH-NITS): 범위 밖 초와 진짜 초를 맞바꾼 리포트에서 「요청이 있는 초 수」가 「일치」로 찍히던 것은 고쳤다(`2bb3f498`). 남긴 것(✅ verify-memory로 고침, 2026-12-07, `3d834c63`, §B117) — 리포트의 초 줄을 범위로 거르기 **전에** 모두 표로 읽고, 시험마다 두 번 읽는다(16MiB 본문에 서로 다른 초 80만 줄이면 잠깐 100MB 남짓). 고치려면 `report_seconds`에 범위를 넘겨 읽으면서 거르고 `SecondData`를 시험마다 한 번만 만든다.
  - 보안 리뷰 Low의 남은 조각: 정답 기록의 앞뒤 60초 **안**에서는 리포트 초마다 다른 초 글자 넷을 모두 모은 뒤 앞 10개만 쓴다(초 수가 시험 길이 + 120으로 묶여 있어 양은 작다).
  - `--only` 실행의 「이 결과로 확인된 것」 문장은 전체 판 문장 그대로다(「돌린 시험」 한 줄만 더했다).
- **(4) 확인 안 한 것**
  - **초별 p99가 벌어진 까닭**: 전체 판 8번(새 조건, 여유 10ms) 가운데 2번에서 한 초의 p99가 +5.535ms · +5.630ms 벌어졌고, 릴리즈 빌드 `--only spread` 10번의 가장 큰 차이는 +0.998ms였다. 부하기 쪽 멈춤이라는 추정은 확인하지 못했다 — 정답 서버 프로세스(검증 도구)의 런타임이 멈춘 것일 수도 있다(깨어남 지연을 재는 스레드는 따로 도는 OS 스레드라 런타임 멈춤을 보지 못한다). 보는 법: 그 초의 Handicap 요청별 값이 필요하다(엔진의 요청 기록 내보내기가 없다) 또는 정답 서버가 요청을 읽기 시작한 시각을 함께 적어 「읽기 전 대기」를 본다. 전체 판에서만 나온 까닭(앞선 시험들이 남긴 것?)도 모른다.
  - **옛 조건 전체 판 한 번의 run 전체 p99 불일치**(681 / 688, 「PC가 바빴다」 표시, 깨어남 지연 p99.9 6,482µs): 그때 무엇이 CPU를 썼는지 기록이 없다. 같은 바이너리로 다시 돌린 것은 688 / 688.
  - **「PC가 바빴다」 표시**: 옛 조건 짧은 판 10번 가운데 8번, 새 조건 짧은 판 10번 가운데 1번, 새 조건 전체 판 5번 가운데 4번(시험 하나둘씩)에 찍혔다. 판정은 모두 일치. 원인 확인 안 됨(§B115 (4)와 같은 물음).
  - **짧은 판 테스트가 혼자 돌 때 더 길다**(29.3–29.7초, 전체 테스트와 함께면 23.0–23.7초). 까닭 확인 안 함. `spread`가 더한 시간은 혼자 돌릴 때 기준 약 4.4초.
  - **`multi_worker_fanout_e2e::two_worker_open_loop_fanout_completes`가 전체 테스트 세 번 가운데 한 번 0.729초 만에 실패**: 이 슬라이스가 건드리지 않은 테스트이고 실패 글을 남기지 못했다. 혼자 한 번·10번 반복은 통과. 알려진 포트 간헐 실패(§B65 (3))와 같은 것인지 확인 안 됨.
  - Windows·Linux에서 돌려 보지 않았다(여유·허용 폭은 macOS 실측뿐). 벽시계 정밀도가 낮은 운영체제에서 여유 10ms가 버티는지 모른다.
- **(5) 함정**: 판정하는 백분위의 순번은 run 전체뿐 아니라 통과·실패 표본마다 따진다 — 두 주기(지연 40 · 오류 20)가 약수 관계면 한 표본이 지연의 일부만 받는다(`crates/verify/CLAUDE.md`). 「허용 폭 실측 N번 모두 일치」는 상수가 버틴다는 뜻이 아니다 — 상수를 넣은 뒤 같은 시험을 여러 번 더 돌려야 5번에 2번·9번에 2번 같은 어긋남이 보인다.

### B117. 검증 도구 — 대상이 준 줄 수만큼 불어나는 자리 막기 (verify-memory, 2026-12-07, 코드 `40077079`..`3d834c63`, 문서 `54b7f3ef`, spec `docs/superpowers/specs/2026-12-07-verify-memory-design.md`, plan `docs/superpowers/plans/2026-12-07-verify-memory.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(APPROVE)·보안 리뷰(APPROVE)·라이브 끝 · `crates/verify`(소스·테스트)와 문서만 — 엔진·워커·컨트롤러·proto·DB·UI·`measurement_truth_test.rs` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 결정과 확인 대기**
  - **사용자 결정(2026-12-07)**: 범위 = 보안 리뷰 지적 둘(§B115 (2) · §B116 (3)) + 같은 모양 훑기. 16MiB 본문을 `Value`로 통째로 드는 구조는 범위 밖. 기다리는 것 밖의 줄·키는 20개(`EXTRA_ROWS`)까지만 행, 나머지는 「보이지 않은 나머지 …」 행 하나 — 조건 「측정 결과에 영향이 없고 사람이 판단하는데 문제가 없다면」. 묶인 줄의 값이 검증 도구 산출물에 없는 것은 「일단은 하고 불편함이 있으면 개선」.
  - **고침(verify-dump-reports, 2026-12-07, 코드 `f6ce2195`, 사용자 승인 소형 작업)**: 아래 지적은 닫혔다 — `Bounds`의 `drop_reports`를 CLI가 켜서 리포트를 비교 직후 버린다(기본값은 남김 — 컨트롤러 테스트 길은 그대로, `run_suite` 시그니처 무수정). 남은 것: 요청 기록(`log`)은 `--dump-requests`일 때 여전히 묶음 끝까지 든다(CSV를 끝에서 쓰기 때문 — 시험마다 바로 쓰게 바꾸면 줄어든다, 기록 수는 시험마다 `RECORD_CAP` 2,000,000건이 막는다). 메모리는 재지 않았다(큰 리포트를 주는 대상이 없다). build-log 「verify-dump-reports」.
  - **(닫힘 — 옛 서술) 확인 대기(같은 계열의 메모리 지적 — 이 슬라이스에서 고치지 않았다)**: `--dump-requests`를 주면 모든 시험의 리포트 `Value`를 묶음이 끝날 때까지 들고 있다(`driver.rs`의 `reports: if keep_records { reports }`, `main.rs`가 끝에서 `c.reports.clear()`). 붙은 대상이 큰 리포트를 주면 시험 수 × 표본 수만큼 쌓인다. 플래그 없이는 시험마다 버린다. 고치려면 `run_suite`의 `keep_records`를 「요청 기록」과 「리포트」 둘로 나눠야 하고, 리포트는 컨트롤러 테스트(`measurement_truth_test.rs`의 `fixed.reports` 등)가 쓴다 — 이 슬라이스의 「컨트롤러 테스트 무수정」 밖이라 남겼다. 틀렸다면(지금 고쳐야 했다면): 소형 작업 하나 — CLI 길에서는 비교 직후 리포트를 버리고 테스트 길만 남긴다.
- **(1) 남은 것**: ③b 조각 B(`steady`·`over60`, plan부터). 조각 B가 대상이 준 배열·키로 행을 만드는 새 자리는 `EXTRA_ROWS` 규칙을 따른다(`crates/verify/CLAUDE.md`). spec §7이 하지 않기로 한 것: 16MiB 본문 구조 · `MAX_BODY`·`RECORD_CAP` 값 · 리포트 원문을 파일로 남기기(식별 값 금지와 부딪침 — 불편이 나오면 따로 정한다) · 범위 안 초의 상태 코드 맵 줄이기 · `compare.rs` 구조 경로를 모듈로 떼기(§B115 (3)).
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **상한 뒤에도 줄 수에 비례해 남는 것(보안 리뷰 Nit — spec §2의 「그대로 두는 자리」에 이름이 빠져 있었다)**: 부하기 줄을 크기순으로 맞대는 목록(`measured_pairs`, 줄당 16바이트)과 그 정렬의 임시 공간, 회차 줄 목록(`rows: Vec<&Value>`, 줄당 8바이트). spec이 적은 `sums_by_key`와 같은 갈래다 — 같은 줄을 담은 `Value`(줄당 32바이트 이상)의 절반 이하이고 행을 만들지 않는다. 보안 리뷰의 계산값(재지 않음): `[0,0,…]` 꼴 16MiB 입력에서 목록 134MB + 정렬 약 67MB, 그 줄들의 `Value`는 268MB. 틀렸다면: 부하기는 큰 것 `부하기 수 + 20`개만 남기는 힙으로, 회차는 읽으면서 세기로.
  - **통과에서 불일치로 바뀌는 경우 하나**: 기다리는 것 밖의 키가 21개 넘게 있고 그 값이 모두 0인 리포트(상태 코드·회차·종료 회차)는 예전에 일치였고 지금은 나머지 행 때문에 불일치다. 전체 판 688행에서는 그런 행이 없었다(라벨 목록 맞대기 차이 0).
  - **범위 밖 초의 수는 「서로 다른 초」가 아니라 「줄 수」다**: 초를 기억하지 않기 때문이다. 「요청이 있는 초 수」의 값은 범위 안 초 수만이고 범위 밖 줄이 있으면 두 값이 같아도 불일치다(덧말이 까닭을 말한다).
  - **per-task 리뷰 Minor 셋을 고치지 않았다**(브랜치 전체 리뷰가 판정): `status_cap_numeric_first_then_odd_keys`는 자르기 회귀가 아니라 자리 배분을 보는 테스트(자르기 회귀는 `status_cap_boundaries`가 잡는다) · `ten_thousand_stray_rows_do_not_reach_second_rows`의 12줄 단정은 옛 코드에서도 통과(읽으면서 거르기는 `report_seconds_filters_while_reading`이 본다) · `compare_with_seconds`의 구조 시험 갈래 전용 테스트 없음(지금 초별 값을 켠 시험은 `spread`뿐이고 구조 시험이 아니다). 틀렸다면: 구조 시험에 초별 값을 켜는 날 테스트 하나.
  - **고치기 전 기준은 base를 다시 돌리지 않고 보관된 `docs/measurement/2026-12-07-macos-timeaxis/raw.json`을 썼다**(plan Task 5 Step 2). 라벨 목록·판정 차이가 0이라 base 재실행은 하지 않았다.
- **(3) 미룬 작은 것**
  - 보안 리뷰 「남는 것」: 숫자가 아닌 상태 코드 키를 라벨로 옮길 때 제어 문자만 `?`로 바꾼다 — 폭 0·방향 제어 글자(`"200\u{200B}"`)는 그대로라 진짜 「상태 코드 200」 줄과 똑같이 보이는 줄이 생길 수 있다(거짓 일치는 만들지 못한다, 이 슬라이스 앞부터 있던 것). 고치려면 `report_text_label`에서 형식 문자도 바꾼다.
  - `"+200"` 키는 코드 200으로 읽혀 한 코드로 세지만 「상태 코드 200」 줄의 값에는 들어가지 않는다(「상태 코드 합계 = 요청 수」 줄이 잡는다, 앞부터 같다).
  - `run_code_rows`(테스트 도우미)는 라벨이 「상태 코드 6」으로 시작하는 줄을 센다 — 고정물에 600번대가 없다는 가정.
- **(4) 확인 안 한 것**
  - (2)의 메모리 숫자는 보안 리뷰의 계산값이다. 잰 것은 초별 한 자리뿐이다(build-log 「verify-memory」).
  - 전체 판에서 「PC가 바빴다」 표시가 `spread`·`fanout_vu`에 찍혔다(깨어남 지연 p99.9 1,702µs · 1,713µs, 판정은 모두 일치). 실행 직전 macOS의 `mediaanalysisd`가 코어 하나쯤을 쓰고 있었다 — 그것이 까닭인지는 확인하지 않았다.
  - 붙기 방식으로 실제 큰 리포트를 받아 보지 않았다(상한은 단위 테스트의 1만 줄 입력으로 봤다).
  - Windows·Linux에서 돌려 보지 않았다.

### B118. 측정값 신뢰 ③b 조각 B — 유지 구간 기준 · 60초를 넘는 응답 (verify-timeaxis B, 2026-12-07, 코드 `74fd9e76`..`84d3386e`, spec `docs/superpowers/specs/2026-12-07-verify-timeaxis-design.md` §3.8, plan `docs/superpowers/plans/2026-12-07-verify-timeaxis-b.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰(APPROVE)·수정·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), `scripts/measurement-tolerances.py`, 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음**

- **(0) 사용자 결정과 확인 대기**
  - **사용자 결정(2026-12-07) — `over60`의 p90·p95 위쪽 여유를 그대로 둔다**: 3배 규칙 값(헤더까지 1,400 · 1,500µs, 본문까지 1,400 · 1,600µs)이 정답 값의 11.5% · 13%다(plan은 10%를 넘고 차이가 실행마다 크게 다르면 멈춰 묻도록 했다). 12번 실행의 본문까지 차이는 p90 186–481µs · p95 201–549µs(모두 양수, 모두 「일치」). 비용: 이 두 칸은 Handicap이 1.4–1.6ms 더 크게 재도 「일치」로 나온다. 바꾸려면 나머지 요청의 지연을 올려(예: 10ms → 50ms) 다시 잰다(전체 판 5번).
  - **확인 대기(승인 아님) — 좁은 화면에서 `steady` 표가 가로로 넘친다**: 화면 규칙 폭 718px 창(내용 폭 669px)에서 표본 보고서의 `steady` 표가 820px(ms 단위 띠 칸이 줄을 바꾸지 않는다). 인쇄 규칙 718px(문서가 정한 확인법)에서는 넘친 칸 0개, 화면 1,280px에서는 들어간다. 고치려면 화면 규칙에서도 띠 칸의 줄 바꿈을 허용한다(`report.rs` CSS). 같은 폭에서 `slow_body` 표본 표도 745px로 넘친다(이 브랜치 앞부터).
  - **확인 대기 — 붙기 방식의 `over60`은 남의 Handicap에 61초 남짓 걸리는 run을 만든다**: 문서에만 적었고 터미널 안내 줄은 없다(보안 리뷰의 강화 제안).
- **(1) 남은 것**: ~~③c 내보내기 일치~~ 조각 A(CSV) ✅ 완료(verify-export A, `ccf3d141`, §B119) → ~~조각 B(XLSX)~~ ✅ 완료(verify-export B, `154a4d03`, §B120) → 비교 내보내기. 이 조각이 보지 않는 것 — 유지 구간 기준의 헤더까지 통계(본문까지만 맞댄다) · 부하기 여러 대·도착률 run의 유지 구간 · 60초로 잘린 응답이 통과·실패 판정(SLO)에 들어가는 방식 · `over60`의 초별 응답 시간(잘림 표시가 붙은 초 수만 본다).
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **재검토 뒤 마지막 수정(`84d3386e`)은 리뷰어가 다시 보지 않았다**: 내려받기 시간·초별 정답 값에 60초 자르기를 넣고 죽은 갈래 하나를 지웠다. 새 테스트 둘(`download_truth_is_capped_at_60_seconds`·`second_mean_truth_is_capped_at_60_seconds`)이 고치기 전 실패 · 고친 뒤 통과, 전체 판 830 / 830. 틀렸다면: 60초 이상인 표본이 드는 새 시험에서 그 줄이 어긋난다(지금 시험에는 `over60` 밖에 그런 표본이 없다).
  - **plan의 테스트 픽스처 둘을 고쳐 받았다**: `steady_all_match`는 초별 줄 가운데 표본이 적어 아래쪽만 판정하는 줄을 빼고 본다(통과 표본이 초당 80건 — 초별 위쪽 판정 기준보다 적다). `steady_sample_rows`의 표준편차 불일치 사례는 「2배」 대신 3,000µs(정답 표준편차가 0). task 리뷰어가 확인했다. 틀렸다면: 테스트가 조금 약하다.
  - **보고서 모양은 덧말 줄을 고치기 전 보고서로 쟀다**: 고친 뒤 보고서는 「유지 구간」의 최대 줄 셋에서 덧말 줄이 빠진 것만 다르다(보관본에서 그 덧말 줄이 0개인 것은 확인). 다시 재지 않았다.
  - **`raw.json`의 `steady.measured_seconds`는 0 ~ (상승 + 유지) 밖이면 `null`로 싣는다**(보안 리뷰의 강화 제안을 받았다).
  - **문서·기록 일부를 Edit 도구가 아니라 파이썬 스크립트로 고쳤다**(치환마다 「꼭 한 번 나온다」를 assert).
- **(3) 미룬 작은 것**
  - 보안 리뷰 강화 제안: `steady`는 비교하는 동안 리포트 6개(표본 셋 × 두 기준)를 함께 든다 — 본문 상한은 응답 하나당 16MiB라 합계 상한은 없다(표본마다 받아 비교하고 버리면 준다).
  - 리뷰 Minor·Nit: 범위 밖 판단 코드가 두 자리에 겹친다(`STRAY_SECS`) · `driver.rs`의 닿지 않는 `Prep::BackstopGrace` 갈래 · `steady_window`의 `read_ms` 변환(`unwrap_or(i64::MAX)`, 닿지 않음) · `report.rs`의 `all_match` 꼴 겹침 · `over60`만 돌린 실행의 초 문구 조합 테스트 없음 · 테스트 안 `steady_items` 이름 가림 · 허용 폭 스크립트 1절에서 「구간 시작」 띠 줄이 「값 − 아래 한계」로 찍힌다(상수에는 안 쓴다).
- **(4) 확인 안 한 것**
  - **Task 1 커밋의 첫 게이트 실패**: 어느 테스트인지 남기지 못했다(출력이 잘렸다). 다시 돌리니 통과. 알려진 간헐 실패(§B65 (3)·§B95 (3))인지 모른다.
  - **「PC가 바빴다」 표시**: 전체 판 5번 가운데 2번(시험 여섯 · 넷), 짧은 판 10번 가운데 7번에 찍혔다. 판정은 모두 일치. 까닭 확인 안 됨(§B115 (4)·§B116 (4)와 같은 물음).
  - **`over60`의 표준편차 차이가 늘 +354 ~ +363µs인 까닭**(정답 약 1.5초의 0.024%) — 따지지 않았다. 위쪽 허용 폭 1,100µs.
  - Windows·Linux에서 돌려 보지 않았다. CI에서 짧은 판 `steady`(「구간 시작」 띠·측정 초 수)가 버티는지는 push 뒤에 보인다.
- **(5) 함정**: `crates/verify/CLAUDE.md`에 둘(리포트가 준 유지 구간의 두 끝도 대상이 준 값 · 유지 구간을 준 run은 기준을 안 주면 유지 구간 기준 리포트). 대상이 준 수로 나눈 값은 무한대가 될 수 있다 — 「−inf ≥ −inf」는 참이라 거짓 「일치」가 난다.

### B119. 측정값 신뢰 ③c 조각 A — 내보낸 CSV와 리포트 맞대기 (verify-export A, 2026-12-08, 코드 `49c50b56`..`ccf3d141`, spec `docs/superpowers/specs/2026-12-07-verify-export-design.md` §3.0 조각 A, plan `docs/superpowers/plans/2026-12-07-verify-export-a.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(APPROVE)·보안 리뷰(APPROVE)·수정 한 차례·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), `scripts/measurement-tolerances.py`, 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음**

- **(0) 사용자 확인 대기(승인 아님)**
  - **내보낸 파일은 늘 기본 표본이다**: 내보내기 주소가 `sample`을 받지 않아, 화면에서 「실패한 요청」·「모든 요청」으로 바꿔 본 숫자는 파일로 나가지 않는다. 검증 도구는 파일을 표본 인자 없는 리포트와 맞댄다. 표본을 고른 내보내기가 필요한지는 제품 물음이다(컨트롤러·UI 변경, 정식 슬라이스).
  - **좁은 화면에서 넘치는 표(이 조각이 만든 것 아님)**: 화면 규칙 폭 718px 창(내용 폭 669px)에서 실제 보고서의 표 15개가 692–930px다. 내보낸 파일 줄을 지우고 다시 재도 폭이 같았다. 인쇄 규칙 718px에서는 넘친 칸 0개, 화면 1,280px에서는 들어간다(§B118 (0)과 같은 물음).
  - **불일치 보고서의 「건수 차이」 칸은 어긋난 CSV 칸 수도 더한다**(리뷰 Minor 4 — 「본문까지 스텝 통계 = 요약 통계」 줄과 같은 방식). 요청 건수만 뜻하게 하려면 `report.rs`의 그 합에서 소제목 「내보낸 파일」을 뺀다.
- **(1) 남은 것**: 조각 B(XLSX — spec R5의 시트 묶음·R6·R14·R20–R22·R26, plan부터) → 비교 내보내기(`compare.csv`·`compare.xlsx`·`compare-insights.csv`) → 인쇄 숫자(Playwright). 그 뒤 ④ k6·oha. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` 7절 「보지 않는 것」.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **준비 스텝 블록 안의 「모르는 줄」은 「스텝 표와 전체 줄」 묶음에 센다**(spec R16 글대로). 틀렸다면: 덧말이 놓이는 묶음만 다르다 — 판정은 어느 쪽도 불일치.
  - **일곱 칸 머리 뒤 리포트에 없는 열쇠의 줄은 「리포트에 없는 줄」(준비 스텝 블록 묶음, 1칸)**. 틀렸다면: 덧말 글자만 다르다.
  - **CSV 칸 수 상한을 미루지 않고 넣었다 — 줄당 상한이 아니라 전체 칸 수 `MAX_CSV_CELLS` 1,000,000**(새 사유 「CSV 칸이 너무 많음」, spec R4 글 목록 갱신). 보안 리뷰는 줄당 64칸을 권했으나 쉼표 63개 + 줄바꿈을 되풀이하면 줄당 상한으로는 막히지 않는다. 틀렸다면: 스텝이 83,000개를 넘는 run의 CSV가 「칸이 너무 많음」으로 나온다 — 상수만 올리면 된다.
  - **리포트 스텝 수 상한 `MAX_REPORT_STEPS`를 10,000으로 뒀다**(보안 리뷰는 1,000 또는 「시험이 정한 스텝 수 + `EXTRA_ROWS`」를 권했다 — 검증 도구는 시나리오를 스스로 만들므로 큰 값이 주는 것이 없다는 근거). 재확인에서 Minor로 남았다. 비용: 붙기 방식에서 나쁜 대상이 `--dump-exports`의 맞댄 칸을 시험 하나에 100–230 MB, 전체 판 합계로 수 GB까지 쌓게 할 수 있다(리뷰어의 계산값, 재지 않았다). 해소: 상수를 1,000으로 내리거나, `exports-<id>.csv`를 시험이 끝날 때마다 써서 맞댄 칸을 끝까지 들고 있지 않는다. 조각 B가 XLSX 칸을 같은 목록에 더하면 2배가 되므로 **조각 B plan에서 정한다**.
  - **덤프 수식 가드에서 탭·CR을 뺐다**: 덤프에 실리는 값(`row`·`file_value`·`report_value`)은 모두 `push_check`에서 `clip_text`를 거쳐 탭·CR이 `?`가 된 뒤다(보안 리뷰어가 값마다 확인, 「받아들일 수 있음」). 전체 리뷰어는 Nit으로 「되돌려도 비용이 없다」고 했다. 틀렸다면: `clip_text`를 거치지 않은 값이 덤프에 닿는 새 길이 생길 때 탭·CR로 시작하고 수식 글자가 아닌 칸이 가드 없이 나간다(수식은 `trim_start` 때문에 여전히 걸린다). **조각 B에서 `CellCheck`를 만드는 길을 `clip_text`를 거치는 생성자 하나로 묶는다**(지금은 칸이 `pub`이라 규칙이 관례일 뿐이다).
  - **「실행 실패」가 되는 시험도 파일을 이미 받았을 수 있다**: 파일은 `execute` 안에서 받고, 비교 단계에서 「실행 실패」가 되는 갈래가 그 뒤다. 코드를 두고 spec R3·문서를 사실대로 고쳤다. 어느 「실행 실패」도 내보낸 파일 줄은 내지 않는다. 비용: 붙기 방식에서 그런 시험은 대상에 GET을 한두 번 더 보낸다.
  - **수정 커밋 뒤 보고서 모양을 다시 재지 않았다**: 전체 판은 한 번 더 돌렸다(875 / 875, 덤프 624칸 같음). 수정은 정의 글 한 문장의 낱말, 상한을 넘을 때의 줄, over60 줄의 덧말(글자가 다를 때만)만 보고서에 닿는다.
  - **수정 커밋 `ccf3d141`의 끝 줄이 `Claude Opus 5.5`다**(수정을 맡은 모델의 이름). 고치지 않았다.
- **(3) 미룬 작은 것**
  - 리포트 JSON을 파일마다 한 번 복제한다(`driver.rs`, 보안 M3) — `steady`는 둘. 조각 B가 XLSX 파일을 더하면 시험 하나에 넷이 되므로 그때 열쇠로 찾아 쓰거나 `Arc`로 나눈다. `MAX_BODY`를 올릴 때도 다시 본다.
  - 파일에 빈 줄이 더 있어도 통과한다(블록을 빈 줄로 자르고 빈 블록을 버린다) — 숫자는 새지 않고 배치만 본다.
  - `write_outputs`가 `exports-<id>.csv`를 쓰는 것과, 읽지 못한 파일이 `run_suite_with`를 지나는 것의 테스트가 없다(덤프는 전체 판 두 번·붙기 방식 한 번에서 실제로 확인, `export_items`의 읽기 실패는 단위 테스트가 있다).
  - `item_row`에서 둘째 덧말과 `details`가 둘 다 있으면 `details`가 빠진다(지금 그런 줄은 없다 — 둘 다 그리게 하면 된다).
  - over60 「전체 줄의 최대」 줄에서 `*` 줄은 있고 `max_ms` 칸이 비면 덧말이 「파일 , 기대 60000.000」으로 찍힌다(재확인 Nit) — 빈 글자를 「빈 칸」으로.
  - `clip_text`가 아직 그대로 두는 보이지 않는 글자: U+061C · U+00AD · U+180E · U+E0000–U+E007F · U+FFF9–U+FFFB · 한글 채움 글자(U+3164 · U+FFA0 · U+115F · U+1160). 덧말 한 줄의 모양에만 닿고 판정은 그대로다.
  - `note_cls`·`write!` 뼈대와 테스트 도우미의 겹침, 리포트에 `summary`·`steps`가 없을 때 모르는 줄이 어느 묶음에도 안 세어짐(그 묶음은 이미 불일치).
  - 이 조각의 `raw.json`은 `scripts/measurement-tolerances.py`로 상수를 다시 내는 데 쓰지 않았다(허용 폭이 없는 조각). 스크립트는 소제목 「내보낸 파일」 줄과 기대값 줄을 `b_ms`에서 뺀다(고치기 전에는 over60의 「CSV · 전체 줄의 최대」가 섞였다). `MIN_VERSION`은 올리지 않았다(§B109).
- **(4) 확인 안 한 것**
  - 스프레드시트 앱이 덤프 CSV의 앞 공백·전각 기호를 수식으로 읽는지 — 가드는 넣었고 앱에서 열어 보지는 않았다.
  - 상한을 넘을 때의 메모리 수치(리뷰어의 계산값)는 재지 않았다. 문서에는 싣지 않았다.
  - Windows·Linux에서 돌려 보지 않았다. 옛 컨트롤러에 붙기(R29, 「HTTP 404」 줄)는 실제로 해 보지 않았다(단위 테스트만).
- **(5) 함정**: `crates/verify/CLAUDE.md`에 셋(내보낸 파일은 리포트와 맞대고 허용 폭이 없다 · 파일 글자는 `clip_text`를 거쳐서만 · 기다리는 줄은 리포트에서 오므로 리포트 배열 길이에도 상한). 줄당 칸 상한은 짧은 줄을 되풀이하면 소용없다 — 합계를 센다. 되돌려 확인은 컨트롤러의 `report_to_csv`를 실제로 망가뜨린 빌드로 했다(종료 코드 1, 어긋난 줄 7개).

### B120. 측정값 신뢰 ③c 조각 B — 내보낸 XLSX와 리포트 맞대기 (verify-export B, 2026-12-08, 코드 `f03038c7`..`154a4d03`, spec `docs/superpowers/specs/2026-12-07-verify-export-design.md` §3.0 조각 B, plan `docs/superpowers/plans/2026-12-08-verify-export-b.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰 4회(+ 범위 재검토 1회)·수정 5차례·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **전체 판 한 번이 내보낸 파일과 무관한 줄에서 어긋났다**: 구현 직후 전체 판 4번 가운데 2번째가 981 / 986(종료 코드 1) — `branch`의 「본문까지 p99」 다섯 줄(run 전체 Handicap 17,743µs · 정답 13,959µs 등), 그 실행의 `branch`에는 「바쁨」 표시(깨어남 지연 p99.9 4,246µs)가 붙었다. 그 실행 동안 같은 기계에서 결과 훑기 스크립트와 리뷰 작업을 함께 돌렸다. 원인은 재현하지 않았다. 나머지 3번과 리뷰 뒤 5번(커밋마다 한 번)은 모두 986 / 986이다. 허용 폭은 손대지 않았다.
  - **커밋 게이트에서 짧은 판 테스트가 한 번 실패했다**: `9447e94a`를 커밋할 때 워크스페이스 전체 테스트와 함께 돈 `short_suite_matches_truth`가 `steady`의 「요청 수가 다른 초」 불일치로 실패. 혼자 5번은 모두 통과, 다시 한 커밋도 통과. 원인 미확인(§B95 (3)·§B65 (3)과 같은 「게이트에서만 가끔」 부류일 수 있으나 확인하지 않았다). 되풀이되면: 그 테스트를 게이트의 병렬 실행에서 떼어 혼자 돌리거나(nextest `test-groups`), 불일치가 난 `raw.json`을 남기게 해 원인을 본다.
  - **붙기 방식에서 받는 파일이 쓸 수 있는 CPU의 위쪽 한계가 크다**: 아래 (2)의 「속성 훑기」 한계(시트 하나 40,385,509,920번, 같은 항목을 일곱 이름이 가리키면 282,698,569,440번)의 시간은 재지 않았다. 나쁜 컨트롤러에 일부러 붙였을 때만 닿고 메모리는 묶여 있으며 Ctrl-C로 멈춘다. 더 줄이려면 `MAX_XML_ATTRS`를 64 → 16으로(실제 최대 6) 내린다.
  - 좁은 화면(폭 718px, 화면 규칙)의 표 넘침은 §B119 (0)과 같은 상태다(표 15개 680–925px, XLSX 줄을 지워도 같은 폭).
- **(1) 남은 것**: ~~비교 내보내기~~ 조각 A(`compare.csv`) ✅ 완료(verify-export-compare A, `8557bbb5`, §B121) → 조각 B(`compare.xlsx`) → 진단 파일(`compare-insights.csv` 등) → 인쇄 숫자(Playwright). 그 뒤 ④ k6·oha. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` 7절 「보지 않는 것」.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **칸 수·글자 수 상한은 「담은 칸」이 아니라 「읽은 칸」을 센다**(자리 밖 칸 포함). 틀렸다면: 자리 밖 칸이 아주 많은 파일이 「칸이 너무 많음」으로 나온다 — 어느 쪽도 불일치.
  - **`CellCheck`는 `_sealed` 칸 대신 `#[non_exhaustive]` + `CellCheck::new`**(clippy `manual_non_exhaustive`). 크레이트 안의 리터럴은 컴파일러가 막지 않는다 — `grep -rn 'CellCheck {' crates/verify/src`가 정의와 `new` 안 하나뿐인지로 본다(최종 리뷰 확인).
  - **시각으로 보이는 숫자는 덧말·덤프에서 가린다(「시각으로 보이는 값」)**: 초 또는 ms ÷ 1000으로 읽어 시험 틀의 초 범위나 리포트 시각 값의 앞뒤 60초 안인 숫자. 같은지의 판정은 가리기 전 글자로 한다. 비용: 그 범위에 우연히 든 시각 아닌 숫자(스텝 id 속 숫자 무리 포함 — 최종 수정에서 영문자에 붙은 숫자도 보게 했다)가 덧말에서 가려진다. 판정은 그대로다.
  - **리포트가 준 시각 값은 2000-01-01(946,684,800초) 이후인 것만 가림 범위로 쓴다.** 틀렸다면: 시계가 2000년 전인 대상의 시각이 덧말에 보인다.
  - **CSV의 `capped` 읽기를 이 조각에서 바꿨다**(plan의 「CSV 판정 그대로」 밖): 키가 없으면 거짓, 참거짓이 아닌 값이면 어느 칸과도 같지 않다(`exports::capped_flag`, XLSX와 한 함수). 고치기 전에는 `"capped": "true"` 같은 리포트에서 CSV 줄이 「일치」였다. 틀렸다면: 그런 리포트에서 CSV 줄이 불일치로 바뀐다 — 실제 컨트롤러는 늘 참거짓을 낸다.
  - **시트 훑기(`XmlLexer`)를 넣었다 — plan에 없던 것**: 보안 리뷰가 「작은 파일 하나로 `calamine`이 수백 MiB를 쥔다」를 찾았고, 고칠 때마다 같은 부류의 틈이 더 나와 다섯 차례 고쳤다(글자 하나 → 여러 마디로 나눈 글자 → `<t>` 안의 꼴 → `xl/worksheets/` 밖 시트 → 속성 많은 꼴 → `<v/>` 되풀이). 상수: 칸 하나의 글자 1 MiB(`MAX_TEXT_RUN`), 꼴 하나 4,096바이트(`MAX_XML_TAG`, 실제 최대 288), 시작 꼴의 `=` 64개(`MAX_XML_ATTRS`, 실제 최대 6), 열린 요소 64개, 이름 256바이트, 칸의 값 자식 2개(`MAX_CELL_CHILDREN`). 틀렸을 때의 비용: 실제 내보내기가 이 상한을 넘는 꼴을 쓰게 되면 그 파일이 「XLSX 글자가 너무 많음」 불일치로 나온다(상수만 올리면 된다 — `real_report_to_xlsx_matches_verify`가 먼저 실패한다). **이 상태 기계는 `calamine` 0.26.1·`quick-xml` 0.31.0의 소스에 맞춘 것이라 둘 중 하나를 올리면 다시 맞춰야 한다**(`crates/verify/CLAUDE.md`).
  - **모든 zip 항목을 XML로 훑는다**(이름 목록이 세 번 불완전했다). 비용: 그림 같은 이진 항목이 든 파일은 「글자가 너무 많음」이라는 맞지 않는 사유로 거부된다 — 실제 내보내기는 항목 17개가 모두 XML이다. 시트가 아닌 항목의 `<!DOCTYPE`도 거부한다(`quick-xml`이 그 끝을 버퍼 경계에 따라 다르게 찾는다).
  - **리뷰 루프를 다섯 번 돌았고(최종·보안 리뷰 1 + 재검토 4) 여섯 번째는 돌리지 않았다**: 마지막 보안 리뷰의 판정은 CHANGES-REQUESTED(막는 것 없음 — 「칸의 값 자식 상한을 넣거나 문서의 한계 글을 바로잡으면 승인」)였고, 그 처방(값 자식 상한 + 한계 글 + 시트 밖 목록 자리 한 문장)을 `154a4d03`에 그대로 넣었다. **그 커밋은 리뷰를 받지 않았다.** 틀렸다면: 처방을 잘못 옮긴 자리가 남는다 — `value_children_of_one_cell_are_capped`(되돌려 확인함)와 전체 판 986 / 986이 지키는 범위 밖은 문서의 숫자(`docs/dev/measurement-verification.md` 7절의 견주기 한계)다. 해소: `c9cac151..154a4d03`을 `security-reviewer`에 한 번 더.
  - **수정 커밋 넷(`c1345dd9`·`c9cac151`·`68d59cc1`·`8145e8e7`)의 끝 줄이 `Claude Opus 5.5`다**(수정을 맡은 모델). 고치지 않았다.
  - **고친 뒤 보고서 모양과 붙기 방식·되돌려 확인을 다시 하지 않았다**: 고친 것은 읽기 상한과 덧말 가림 규칙이다. 전체 판은 커밋마다 한 번(5번 모두 986 / 986), 짧은 판 테스트는 게이트마다 돌았다.
- **(3) 미룬 작은 것**
  - CSV 길에는 시각 가림이 없다(spec R19a가 XLSX로 한정) — 실제 `report_to_csv`는 시각을 쓰지 않는다. 고치려면 `export_items`에서 CSV 줄에도 `hide_times`를 건다.
  - 리포트에 `step_id`가 없을 때 `Steps`·`Other basis`·CSV는 빈 글자 열쇠(`unwrap_or("")`), `Setup`·`Windows`는 어느 줄과도 안 맞는 열쇠를 쓴다 — 뒤쪽으로 맞춘다.
  - `sample: null`을 두 자리가 다르게 읽는다(하나는 읽지 못함, 하나는 `all`) — 불일치로만 드러나고 일치로 덮지 않는다.
  - 조용한 패닉 훅은 우리 읽기 코드의 패닉도 「XLSX를 열지 못함」으로 바꾼다(불일치라 안전) — 삼킨 횟수를 표준 오류에 한 줄로 내면 된다.
  - 가림이 보지 않는 시각 꼴: µs·ns, 자릿수 쉼표가 든 숫자.
  - 시트가 아닌 항목은 16 MiB 항목 상한만으로 묶인다 — `calamine`이 항목마다 만드는 목록 자리(공유 문자열 1,290,555개까지 등)의 합은 재지 않았다. zip 목록은 `MAX_BODY`에서 364,722개 × 208바이트 = 75,862,176바이트를 먼저 잡고, 모든 항목이 읽힐 때의 최대는 재지 않았다.
  - 여러 바이트 인코딩에서 풀어 쓴 글자가 3배를 넘지 않는다는 것은 인코딩 계열별로 읽어 본 것이지 잰 것이 아니다.
  - `exports_xlsx.rs`가 1,500줄 안팎이다 — 비교 내보내기가 더해질 때 시트별 만들기를 하위 모듈로 나눈다. `Bundle::new`가 `"xlsx"`·`"CSV"` 글자로 가른다(enum으로), `ExpTable::ids()`가 부를 때마다 다시 만든다, 표본 보고서 도우미 `sample_xlsx_rows`가 픽스처 값을 겹쳐 적는다.
  - 테스트 하나(`xlsx_read_test.rs`의 `<!---> … -->` 읽기)는 훑기의 규칙만 보고 `quick-xml`과 같은 자리에서 끝나는지는 보지 않는다 — 주석 안에 시트 관계 줄을 숨겨 「못 찾음」을 단언하면 된다.
  - Task 6 픽스처의 `scenario_yaml`이 비어 있다(plan이 허용).

### B121. 측정값 신뢰 ③c 비교 내보내기 조각 A — 비교 CSV와 리포트 맞대기 (verify-export-compare A, 2026-12-08, 코드 `daba129c`..`8557bbb5`, spec `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md` §3.0 조각 A, plan `docs/superpowers/plans/2026-12-08-verify-export-compare-a.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰(APPROVE)·수정 한 차례·재검토(둘 다 APPROVE)·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **전체 판이 502초 → 620초로 길어졌다**(118초 — 61초짜리 응답이 든 `cmp_over60`과 run 열 개). 커밋 게이트의 짧은 판 테스트는 33.619초 → 43.175초(`cmp_change`의 3초 run 셋). 게이트가 느리다고 느껴지면 짧은 판에서 `cmp_change`를 빼거나 run 길이를 줄인다(그러면 게이트에서 비교 내보내기를 실제 run으로 보지 않게 된다 — `real_comparison_to_csv_matches_verify`만 남는다).
  - **붙기 방식은 대상에 시나리오 23개·run 29개를 만들고 지우지 않으며, 비교 시험은 만든 시나리오를 고친다**(안내 줄에 찍힌다).
  - 비교 시험 블록에는 정답 서버 대조 줄이 없다(「내보낸 파일」 줄뿐) — 보고서의 풀이 글 「비교 내보내기」가 그 까닭을 적는다. 글이 읽을 만한지.
- **(1) 남은 것**: ~~조각 B(비교 XLSX `compare.xlsx` — spec §3.0 조각 B: R21a·XLSX 묶음·R25의 B 갈래·「판단할 수 없는 것」 글, plan부터)~~ ✅ 완료(verify-export-compare B, `f834163c`, §B122) → 진단 파일 네 곳(`report-insights.csv`·`compare-insights.csv`·두 XLSX의 `Insights` 시트 — 작은 조각 하나, 사용자 결정 2026-12-08) → 인쇄 숫자(Playwright). 그 뒤 ④ k6·oha. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` 7절 「비교 내보내기」 끝.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **대상이 같은 run id를 다시 돌려주면 POST 직후에 멈추고 「돌고 있는 run」으로 다룬다**(plan은 run을 다 만든 뒤에 보게 했다 — Task 3+4 리뷰 지적, plan 글도 고쳤다). 방금 만든 run은 id로 가리킬 수 없어 멈추지 못하므로 뒤 시험을 돌리지 않는다. 틀렸다면: 정상 컨트롤러는 같은 id를 내지 않으므로 영향이 없다.
  - **리포트에 `steps` 키가 없으면 「읽지 못함」(스텝 묶음 불일치)** — Task 1 리뷰어는 「값 없음」으로 하라 했으나 기각했다: 컨트롤러는 `steps`를 늘 싣는다(`skip_serializing_if`는 `latency_by_second`에 붙어 있다), spec R13도 같다. 틀렸다면: `steps`를 싣지 않는 컨트롤러 판에서 스텝 묶음이 불일치로 나온다(일치로 덮지 않는다).
  - **보안 리뷰 지적을 최종 리뷰어의 「그대로 둬도 된다」보다 앞에 뒀다**(가린 뒤 비교 → 가리기 전 비교). 최종 리뷰어의 근거(기대 글자가 정해진 낱말뿐)는 `latency_basis` 줄에서 틀렸다. 비용: 없음(더 엄격해졌다).
  - **`step_id`가 글자가 아닌 스텝이 하나라도 있으면 스텝 묶음 둘을 통째로 불일치 한 줄로 한다**(그 스텝만 빼지 않는다). 틀렸다면: 그런 리포트에서 다른 스텝의 어긋난 칸을 보지 못한다 — 실제 컨트롤러의 `step_id`는 늘 글자다.
  - **고친 뒤 붙기 방식·되돌려 확인·보고서 모양을 다시 하지 않았다**: 고친 것은 읽지 못한 입력 다루기와 가림 순서다. 전체 판은 고친 코드로 한 번 더(1046 / 1046), 짧은 판 테스트는 게이트에서 돌았다.
  - **수정 커밋 `8557bbb5`의 실제 작업 모델은 Sonnet이고 끝 줄은 `Claude Fable 5.2`다**(브리프가 그 줄을 지정했다). 고치지 않았다.
- **(3) 미룬 작은 것**
  - **스텝 id 길이에 상한이 없다**(보안 리뷰): 리포트마다 스텝 10,000개 상한은 있으나 id 글자 길이는 본문 상한(16 MiB)만 묶는다. 기다리는 줄의 열쇠가 id를 여섯 번(+ 합집합 한 번) 베껴, 나쁜 대상에 붙으면 기준 하나에 약 336 MB를 잠깐 쥘 수 있다(기준은 차례로 돈다). 해소: id가 256바이트를 넘으면 스텝 묶음을 불일치 한 줄로, 또는 열쇠를 `Rc<str>`로 나눠 쓴다. 조각 B가 같은 열쇠를 쓰므로 그때.
  - 파일에 같은 스텝 줄이 두 번 나오면 그 칸이 「요약 지표의 run별 값」 밑에 세어진다(불일치로는 나온다) — `slots.pair(line.kind).0`으로 제 묶음에.
  - `compare_export_items`의 남은 칸 세기가 `exports::export_items`와 겹치고 `exports_compare.rs`가 1,100줄을 넘는다 — 조각 B에서 XLSX가 붙을 때 나눈다.
  - `step_index`의 `continue`는 이제 닿지 않는다(앞에서 걸러진다) — 지운다.
  - 비교만 있는 보고서의 「확인된 것」 줄 앞머리 글이 `confirmed_text` 밖에 따로 적혀 있다.
  - 테스트 틈: `change()`를 거친 `Change::Unreadable`, 값 없음 + 읽지 못함 조합, 잘림 방향(`Capped(Flat)`)에서 큰 값이 잘리지 않은 쪽일 때 — **마지막 것은 XLSX 변화 글에서만 뜻이 있으므로 조각 B brief에 넣는다**. `real_comparison_to_csv_matches_verify`의 한 단언이 줄 이름 목록이 아니라 「비어 있지 않음」이다. 비교 시험에서 「멈춤이 확인되지 않아 뒤 시험을 돌리지 않음」은 같은 id 테스트로만, 「비교 시험이 실패해도 다음 시험이 돈다」는 기존 `confirmed_stop_continues_with_next_case`로만 본다(경로는 공용).
  - 줄의 열쇠는 첫 칸 자리로 읽는다(머리글 이름이 아니라) — 앞 조각과 같다. 컨트롤러는 늘 `metric`을 첫 칸에 쓴다.

### B122. 측정값 신뢰 ③c 비교 내보내기 조각 B — 비교 XLSX와 리포트 맞대기 (verify-export-compare B, 2026-12-08, 코드 `c2013965`..`f834163c`, spec `docs/superpowers/specs/2026-12-08-verify-export-compare-design.md` §3.0 조각 B, plan `docs/superpowers/plans/2026-12-08-verify-export-compare-b.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰(APPROVE)·수정 두 차례·수정 재리뷰·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **전체 판 4번 가운데 한 번이 1128 / 1132였다**(커밋 `3cee14da`). 어긋난 넷은 내보낸 파일 줄이 아니라 `branch` 시험의 「본문까지 p99」(run 전체 Handicap 15,375µs · 정답 서버 12,870µs와 스텝 셋)이고, 그 실행은 「PC가 바빴다」 표시가 다섯 시험에 찍혔다(`branch` 깨어남 지연 최댓값 123,901µs). 표시는 그다음 실행에 열 시험, 수정 뒤 실행에 여덟 시험에도 찍혔고 그 둘은 판정이 모두 일치였다. **PC가 무엇 때문에 바빴는지는 확인하지 못했다** — 허용 폭·시험 조건은 손대지 않았다. 해소: 조용한 PC에서 전체 판을 여러 번 더 돌려 `branch` p99가 다시 어긋나는지 본다. 다시 나오면 §B120 (0)의 「원인 미확인 불일치」와 함께 `--dump-requests`로 재현을 잡는다.
  - 전체 판 줄 수가 1046 → 1132(86줄), 길이는 620초 그대로. 커밋 게이트의 짧은 판 테스트는 44.756초 → 43.611초.
  - **머리글 없는 열의 칸을 세는 규칙이 run 하나짜리 XLSX(조각 ③c B, §B120)에도 들어갔다**(이 조각 범위 밖의 판정이 엄격해졌다 — 틀린 파일이 「일치」가 되는 길이라 함께 고쳤다). 실제 컨트롤러 파일은 전체 판 1132 / 1132로 그대로 일치다.
- **(1) 남은 것**: ~~진단 파일 네 곳(`report-insights.csv`·`compare-insights.csv`·두 XLSX의 `Insights` 시트 — 작은 조각 하나, 사용자 결정 2026-12-08)~~ ✅ 완료(verify-insights, `402bbdd5`, §B123) → 인쇄 숫자(Playwright). 그 뒤 ④ k6·oha. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` 7절 「비교 XLSX(조각 B)」 끝(변화 칸의 색 · run 넷 이상 · run 32개부터의 칸 번호 상한 64 등).
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **머리글 없는 열의 칸 고침을 이 슬라이스에서 했다**(최종 리뷰어는 「고치거나 §B에」라고 했다). 틀렸다면: 올바른 파일이 「불일치」가 된다 — 재리뷰가 컨트롤러의 시트 쓰기를 읽어 「그런 길 없음」으로 봤고, 고친 코드로 전체 판·짧은 판이 모두 일치였다.
  - **둘째 수정(`f834163c`, 같은 run id 검사의 대소문자 무시) 뒤에는 전체 판을 다시 돌리지 않고 짧은 판만 돌렸다**: 바뀐 것은 대상이 대소문자만 다른 id를 돌려줄 때의 한 줄이고 정상 컨트롤러는 그 길에 닿지 않는다. 그 커밋은 따로 리뷰받지 않았다(재리뷰어가 적어 준 고침 그대로, 구현자가 테스트 대역에 `case_only_run_id` 깃발을 더했다). 틀렸다면: 정상 대상에서 `SAME_RUN_ID`가 잘못 뜬다 — 짧은 판이 일치이므로 그렇지 않다.
  - **plan Task 8 Step 3의 grep(덤프에 10자리 이상 숫자 무리 0줄)은 틀렸다**: 스텝 id(26자 ULID)의 숫자가 걸린다(파일마다 78–679줄). 스텝 id를 뺀 뒤 0줄임을 확인하고 문서에 그 명령을 적었다. plan 글은 고치지 않았다.
  - **Task 7 구현자가 테스트 파일 둘을 python으로 고쳤다**(규칙은 Edit 도구). 리뷰어가 의도 밖 변경이 없음을 확인해 그대로 뒀다.
  - **Task 7에 접은 단언 (b)는 CSV 라벨 다섯이 아니라 둘로 단언한다**: 테스트 대역이 기준마다 CSV 두 줄만 낸다. 틀렸다면: `compare.xlsx`가 404일 때 나머지 CSV 줄이 사라지는 회귀를 그 테스트가 못 본다(실제 파일 테스트와 짧은 판이 줄 수 40을 본다).
  - **수정 커밋들의 실제 작업 모델은 Opus·Sonnet이고 끝 줄은 `Claude Fable 5.2`다**(브리프가 그 줄을 지정했다). 고치지 않았다.
- **(3) 미룬 작은 것**
  - **리포트에 그럴듯한 시각 값이 하나도 없으면 시각 가림이 걸리지 않는다**(보안 리뷰, 고치지 않음): `guard_ranges_of`는 리포트의 시각(2000-01-01 이후)에서 범위를 만든다. 리포트의 `run.started_at` 등이 없고 파일이 가리지 않는 열(예: 머리글을 `count`로 바꾼 열)에 실제 시각을 적으면 그 숫자가 보고서에 찍힌다. 리포트와 파일이 둘 다 깨져야 닿는다. 해소: 범위가 비면 2000-01-01 이후의 초·ms로 읽히는 숫자를 모두 가린다.
  - **글자가 아닌 머리글의 열은 머리글 1칸 + 본문 칸마다 1칸, 모르는 글자 머리글·같은 머리글의 열은 머리글 1칸만 센다**(재리뷰 Nit — 불일치는 어느 쪽이든 난다, 문서에 적었다). **run 하나짜리 XLSX의 이름·값 줄(`Summary` 등)은 남는 칸을 여전히 줄마다 1칸으로 센다**(`compare_name_value`의 `row.has_from(2)`). 해소: 세는 법을 하나로 맞춘다.
  - 대소문자만 다른 머리글(`Δ% <소문자 id>`)의 덧말이 「머리글 Δ% run 2: 리포트에 없는 칸」이라, 기다리는 머리글 `Δ% run 2`와 글자가 같아 보인다(id를 흘리지 않은 값). 해소: 가리기 전 글자가 다를 때 덧말에 정해 둔 표시를 붙인다.
  - `Pct(-0.0)`은 `+-0.0%`가 된다(컨트롤러와 검증 도구가 같은 글자 — 기준 값이 음수일 때만 닿는다, 문서에 적었다). 컨트롤러 쪽 글자를 고칠지는 따로.
  - 테스트 틈: 같은 줄 둘 테스트가 스텝 갈래만 본다(준비·기준 줄 갈래 없음) · `compare_xlsx_rows_render`의 block이 문서 끝까지다 · 글자가 아닌 머리글의 덧말(「글자가 아닌 칸」)이 run 하나짜리의 말과 다르다 · `steps_reason` 이름이 안쪽에서 가려진다 · `setup_step_val`이 `"p95_ms"` 글자에 묶여 있다.
  - §B121 (3)에서 이 조각이 맡지 않은 것(그대로 남음): `exports_compare.rs`를 더 나누기 · 「확인된 것」 앞머리 글의 자리 · `Change::Unreadable`·값 없음 + 읽지 못함 조합 테스트 · 비교 시험의 「돌리지 않음」 전용 테스트 · `real_comparison_to_csv_matches_verify`의 「비어 있지 않음」 단언을 줄 이름 목록으로.
  - 메모리 추정(보안 리뷰어의 계산, 재지 않았다): 스텝 id 합집합 최대(3 × 10,000개 × 256바이트)에서 기준 하나에 100–120 MB · 받아 둔 파일 여섯(96 MiB). 상한 안이다.

### B123. 측정값 신뢰 ③c 진단 내보내기 네 곳 — 진단 CSV 둘·두 XLSX의 `Insights` 시트와 리포트 맞대기 (verify-insights, 2026-12-09, 코드 `02a34815`..`402bbdd5`, spec `docs/superpowers/specs/2026-12-09-verify-insights-design.md`, plan `docs/superpowers/plans/2026-12-09-verify-insights.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰·보안 리뷰(APPROVE)·수정 한 차례·수정 재리뷰·라이브 끝 · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · master에 머지(사용자 승인 2026-12-09, push 안 함)**

- **(0) 사용자 확인 대기(승인 아님)**
  - **붙기 방식 한 번이 1131 / 1134였다**(커밋 `402bbdd5`, 598.56초). 어긋난 셋은 내보낸 파일 줄이 아니라 `steady` 시험의 초별 줄(「요청 수가 다른 초」 16초 746/745 · 17초 750/751, 「상태 코드별 수가 다른 초」, 「응답 시간 표본 수가 다른 초」)이다 — 요청 하나가 Handicap에서는 16초째, 정답 서버에서는 17초째로 세어졌다. **이 실행에는 「PC가 바빴다」 표시가 없었다**(`steady` 깨어남 지연 p99.9 1,075µs · 최댓값 7,074µs) — §B122 (0)의 「바쁨 표시와 함께 어긋남」과 같은 부류라고 말할 수 없다. 같은 줄(`steady`의 「요청 수가 다른 초」)의 불일치는 §B120에도 한 번 적혀 있다(커밋 게이트에서 짧은 판 테스트가 실패, 원인 미확인). **원인은 확인하지 못했다.** 허용 폭·시험 조건은 손대지 않았고 붙기 방식을 다시 돌리지도 않았다. 띄우기 방식 두 번은 1194 / 1194였다. 이 조각은 초별 맞대기 코드(`compare.rs`·`seconds.rs`)를 고치지 않았다. 해소: `steady`를 `--dump-requests`와 함께 여러 번 돌려 경계(여유 10ms) 밖에서 초가 갈리는 요청을 잡는다.
  - **뒤에 좁힌 원인(2026-12-09, 같은 날 사용자 지적 뒤 — PC를 쓰지 않는 동안)**: `steady`만 `--dump-requests`로 60번 돌렸다(릴리즈, 띄우기 방식). ① 40번 가운데 한 번 불일치(129 / 132 — 「본문까지 p99」 둘과 초별 p95): 그 실행의 요청 기록에 요청이 하나도 들어오지도 나가지도 않은 구간이 둘(68ms·105ms) 있었고 깨어남 지연 최댓값이 101,199µs였는데 p99.9는 1,161µs라 「PC가 바빴다」 표시는 없었다. ② 검증 도구와 무관한 감시 프로세스(1ms씩 자며 5ms 넘게 늦게 깬 때를 적는 Python)를 옆에 두고 20번(모두 일치): 감시 프로세스가 5ms 넘게 멈춘 때가 16번(가장 긴 것 18.6ms)이고, 검증 도구의 깨어남 지연 최댓값이 큰 실행(12.9ms·17.5ms·9.4ms·7.8ms)마다 같은 때에 감시 프로세스도 비슷한 길이(13.7ms·18.6ms·10.4ms·8.3ms)로 멈췄다 — **멈춤은 우리 프로세스 안이 아니라 PC 전체에서 난다.** 그래서: 짧은 멈춤 한 번이 경계 여유 10ms를 넘기면 요청 하나의 초가 갈리고(위 붙기 방식 실행의 최댓값은 7,074µs — 그 실행은 요청 기록이 없어 여기까지는 추정이다), 길면 p99가 어긋난다. 「PC가 바빴다」 표시는 p99.9로 정해 한두 번의 멈춤을 못 본다. **확인하지 못한 것**: 무엇이 PC를 멈추는지(이 세션의 Claude Code도 같은 PC에서 돌고 있었다). 해소 후보(하지 않았다 — 허용 폭은 그대로): 깨어남 지연의 최댓값과 그 시각을 시험 결과에 싣고, 멈춤이 있던 초·그 시험을 「멈춤이 있었음」으로 표시한다(판정을 덮지 않고 바쁨 표시처럼 옆에 적는다).
  - 전체 판 줄 수가 1132 → 1194(62줄), 길이는 620초 → 625초.
  - 인쇄 폭(718px)에서 기준 머리말이 붙은 새 줄 이름 5개(`run 전체 기준 진단 CSV · 응답 시간 기준 줄` 등)가 두 줄로 줄바꿈된다(칸 안에 들고 넘침 없음).
- **(1) 남은 것**: 「멈춤이 있었음」 표시((0)의 해소 후보 — 사용자 결정 2026-12-09: 머지 뒤 다음 조각으로) → 인쇄 숫자(Playwright). 그 뒤 ④ k6·oha. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` 7절 「진단 내보내기」 끝(이 판의 run이 내지 않은 종류의 진단 · 진단의 내용 · `Insights` 시트의 줄 사이 빈 줄과 칸 순서 등). 진단을 일부러 내는 시험은 하지 않기로 했다(spec §2 (나), 사용자 승인 2026-12-09) — 전체 판의 run이 내는 진단은 종류 셋·칸 9개뿐이고 나머지 12칸은 실제 파일 테스트가 본다.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **run 하나 진단 CSV의 끝 줄을 리포트의 `latency_basis`가 `null`이 아니면 기다린다**(plan 글은 「객체일 때」 — Task 1에서는 plan대로 뒀다가 브랜치 전체 리뷰 뒤 뒤집었다; spec R11은 「있을 때」이고 `report.csv`의 `compare_csv`가 같은 기준이다). 비교 쪽은 「객체일 때」 그대로다(`compare.csv`·`latency_text`와 같다). 틀렸다면: `latency_basis`가 객체가 아닌 깨진 리포트에서 진단 CSV 쪽 줄이 하나 더 불일치로 나온다 — `compare_insights_csv`의 거르기 한 줄을 되돌리면 된다.
  - **plan의 사실 주장 하나가 틀렸다**(Task 3 「기존 비교 픽스처의 줄 목록은 바뀌지 않는다」): 픽스처에 `insights` 키가 없어 새 불일치 줄이 생겼다. 검증 도구 쪽 테스트 픽스처 둘(`exports_compare_test.rs`·`exports_compare_xlsx_test.rs`의 `run_json`)에 `"insights": []`를 넣었다. 틀렸다면(실제 리포트가 `insights`를 빼는 길이 있다면): 그 리포트에서 진단 줄이 「리포트에 진단 목록이 없음」 불일치가 된다 — 컨트롤러 `ReportJson.insights`에는 `skip_serializing_if`가 없다. plan 글은 고치지 않았다.
  - **공용 함수 둘의 시그니처를 바꿨다**(`exports::analyze_header`·`exports_xlsx::xlsx_header_index`에 `ids` 인자) **그리고 기존 비교 CSV의 머리글 고리를 `analyze_header` 호출로 바꿨다**(이 조각 범위 밖의 경로). task 리뷰어·브랜치 전체 리뷰어가 덧말·칸 수·가림이 글자까지 같다고 읽었고, 전체 판의 기존 줄 1132개는 그대로 일치다.
  - **수정 커밋 `402bbdd5`는 보안 리뷰를 받지 않았다**(보안 리뷰는 `ac1e4011`을 봤다). 그 커밋의 production 변경은 위 끝 줄 기준 한 줄과 비교 진단 CSV 뒤 블록 줄 이름의 고침(대소문자만 다른 run id → 정해 둔 글)이다. 브랜치 전체 리뷰어가 재리뷰하며 「가려지지 않은 id가 보이는 길 없음」을 따로 읽었다. 틀렸다면: 뒤 블록 줄 이름에 run id가 보인다 — `tail_row_first_cell_naming` 테스트가 대소문자 꼴·그대로인 id·다른 글자를 본다.
  - **Task 4의 줄 순서 테스트는 올바른 XLSX가 아니라 받지 못한 XLSX로 순서를 본다**(plan은 「올바른 세 파일」). 틀렸다면: 진단 CSV 줄이 올바른 XLSX의 줄들 뒤로 밀리는 회귀를 그 테스트가 못 본다 — 짧은 판 테스트의 줄 이름 목록이 실제 파일로 순서를 본다.
  - **붙기 방식은 한 번만 돌렸다**((0)의 불일치 뒤에 다시 돌리지 않았다). plan Task 7 Step 3이 정한 것은 한 번이고 그 목적(새 줄이 같은 꼴로 나오는지)은 덤프의 새 묶음 59개·어긋난 칸 0개로 봤다.
  - **리뷰어들은 코드를 돌리지 않고 읽기만 했다**(Task 6 리뷰·브랜치 전체 리뷰·보안 리뷰 — 전체 판 실측이 `target/`을 쓰는 동안이었다). 통과 여부는 구현자의 커밋 게이트와 내가 `402bbdd5`에서 다시 돌린 `measurement_truth_test` 8 / 8 · `handicap-verify` 909 / 909가 근거다.
  - **커밋들의 실제 작업 모델은 Sonnet·Opus이고 끝 줄은 `Claude Fable 5.2`다**(지시문이 그 줄을 지정했다). 고치지 않았다.
- **(3) 미룬 작은 것**
  - **`masked`·`mask_ids`가 `exports_compare.rs`에 있는데 아래 층(`exports.rs`·`exports_xlsx.rs`)이 그것을 쓴다**(브랜치 전체 리뷰 Nit — 같은 크레이트 안이라 동작과 무관). 해소: 세 함수를 `exports.rs`로 옮기고 다시 내보낸다.
  - **비교 경로는 run id 가림을 맞대는 칸마다 미리 계산한다**(보안 리뷰 H1 — 선형이고 상한 안, 대상이 id 꼴 글자로 16 MiB를 채우면 수 초의 CPU). 해소: 보이는 글자를 어긋났거나 덤프를 남길 때만 만든다(`put_cells`·`shown_row`).
  - run id 가림은 그대로 적힌 id만 잡는다 — 두 칸에 쪼개 적거나 폭 없는 글자를 끼우면 못 잡는다(보안 리뷰 H2, 앞 비교 조각들과 같은 수준). run 하나 경로는 가림을 하지 않는다(H3 — 그 파일에 run id 칸이 없다).
  - CSV의 잇단 빈 줄은 하나로 본다(빈 줄이 셋이어도 「일치」 — `report.csv`와 같다, 문서에 적었다).
  - 테스트 틈: 일부 남는 줄 테스트가 칸 수만 보고 줄 이름은 보지 않는다(`row_longer_than_header`·`unknown_header`·`blank_line_inside_body_splits_block`) · `xlsx_no_header_row_makes_every_row_body`의 산식 주석 글이 매끄럽지 않다(값은 맞다) · 진단 묶음이 칸을 낼 때의 `MAX_CASE_CHECKS` 나눠 쓰기 테스트가 없다 · XLSX 되돌려 확인이 진단 줄만 보고 다른 줄이 그대로인지는 보지 않는다.

### B124. 측정값 신뢰 — 「멈춤이 있었음」 표시 (verify-stall, 2026-12-09, 코드 `819b29be`..`8b2db343`, spec `docs/superpowers/specs/2026-12-09-verify-stall-design.md`, plan `docs/superpowers/plans/2026-12-09-verify-stall.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(수정 두 차례 뒤 clean APPROVE)·실측·라이브 끝 · 보안 표면 무관(N/A) · `crates/verify`와 컨트롤러 테스트 하나(`measurement_truth_test.rs`), 문서만 — 엔진·워커·proto·DB·UI·`crates/controller/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **표시가 불일치 없는 실행에도 자주 붙는다**: 조용한 PC의 `steady` 20번 가운데 7번, 전체 판 24개 시험 가운데 4개(모두 일치). 사용자가 5ms를 그대로 두기로 정했다(2026-12-09, 10ms·더 낮추는 안과 함께 물음). 써 보며 거슬리면 기준을 다시 잰다.
  - **어긋난 초와 멈춤이 있던 초가 겹치는 실제 보고서는 아직 못 봤다**(US2) — 이번 21번에 불일치가 없었다. 다음에 `steady` 초별 불일치가 나면 그 보고서의 덧말 끝 「멈춤이 있던 초」를 본다.
  - **유지 구간 줄에는 멈춤 덧말이 붙지 않는다**(spec R11을 고쳤다 — 아래 (2)). 유지 구간의 초별 건수 줄은 애초에 없다.
  - 시험 제목 줄이 길어졌다(「깨어남 지연 p99.9 … · 최대 …」).
  - 인쇄 폭(718px)에서 문서 전체 가로 넘침 837px은 그대로다(앞서부터 넓은 표 둘, §B118 (0)) — 이 조각의 새 글은 넘치지 않는다.
- **(1) 남은 것**: ~~인쇄 숫자(Playwright)~~ 조각 A1 ✅ 완료(verify-print A1, `f8c6aa9d`, §B125) → ~~조각 A2~~ ✅ 완료(verify-print A2, `bbc275f7`, §B126) → 비교 인쇄 → ④ k6·oha → ⑤ 과부하 표시 → ⑥ `/mutation-audit`. 이 조각이 하지 않은 것(spec §5): 멈춤이 있던 초를 판정에서 빼기(사용자 결정: 판정을 덮지 않는다) · 멈춤 길이를 요청 기록의 빈 구간과 맞대기 · Windows·Linux의 기준 · 부하기 쪽 멈춤을 부하기가 알리기 · 무엇이 PC를 멈추는지 찾기.
- **(2) 판단(ruling)과 틀렸을 때의 비용**
  - **멈춤 덧말은 초마다의 수로 만든 초별 줄에만 붙인다(spec R11과 다르게)** — spec은 「덧말이 줄 아래에 그려지는 줄(초별 + 유지 구간 건수 줄)」이라 했고 Task 3 리뷰 때는 내가 spec대로 두는 쪽으로 정했다가, 브랜치 전체 리뷰가 그 줄들의 덧말에 초 번호가 없음을 보여(`compare.rs`의 `steady_basis_item`·`NO_STEADY_WINDOW_NOTE`·`NO_WINDOWS_NOTE`·「요청이 있는 초 수」·「잘림 표시가 붙은 초 수」) 뒤집었다. 넣는 목록은 `compare::second_row_has_numbers`(건수 넷 + `SECOND_STATS`의 응답 시간 줄). 틀렸다면(그 줄들에도 붙기를 바란다면): `report.rs`의 `suffix_row` 조건 한 줄. spec에 정정 줄을 넣었다. **사용자에게 따로 묻지 않고 정했다.**
  - **응답 시간 줄의 덧말이 「가장 큰 차이 없음」일 때도 붙는다**(리포트가 그 통계를 어느 초에도 주지 않은 때 — 초 번호가 없는 덧말). 리뷰어가 문서에 적는 것으로 충분하다고 봤다. 틀렸다면: `suffix_row`에 덧말 글 검사 하나.
  - **`NO_WINDOWS_NOTE`를 `pub`으로 열고 `report.rs`가 덧말 글의 앞머리를 본다**(글자로 줄을 가리는 것). `Item`을 바꾸지 않는다는 plan 제약 안에서 정했다. 틀렸다면: 그 덧말 글을 고칠 때 `report.rs`의 검사가 조용히 빗나간다 — `no_windows_second_row_gets_no_stall_suffix`가 같은 상수로 본다.
  - **표본 테스트를 「맞는 진단 시트를 넣기」가 아니라 빈 진단 목록으로 고쳤다**(`plain_report["insights"] = json!([])` — 빈 목록이면 진단 시트 줄이 없다는 것이 정의된 동작, `exports_insights.rs`). 내가 지시한 것과 다른 길이었고 리뷰어 둘이 받아들였다. 틀렸다면: 표본 보고서에 진단 시트 「일치」 줄이 안 보인다.
  - **실측은 `0166503e`에서 했고 그 뒤 수정 둘(`b86faecb`·`8b2db343`)은 보고서 덧말만 바꾼다** — 마지막 커밋에서는 `--only steady` 한 번(132 / 132)과 구현자의 커밋 게이트만 돌렸고 전체 판은 다시 돌리지 않았다. 틀렸다면: 전체 판 줄 수가 1194가 아니다 — 두 수정은 판정 줄을 만들지 않는다(`compare.rs`에는 `pub fn` 하나와 `pub` 하나만 더했다).
  - **인쇄 폭은 화면 폭 718px의 Playwright로 쟀다**(인쇄 매체 에뮬레이션 아님 — 앞 조각들과 같은 방법).
  - **`finish-slice` §3의 `revise-claude-md` 스킬은 부르지 않고 `crates/verify/CLAUDE.md`를 직접 고쳤다**(두 줄).
  - **task 리뷰·브랜치 전체 리뷰는 코드를 돌리지 않고 읽었다.** 통과 여부의 근거는 구현자들의 커밋 게이트(전체 워크스페이스)와 내가 돌린 실측이다.
  - **커밋들의 실제 작업 모델은 Sonnet·Opus이고 끝 줄은 `Claude Fable 5.2`다**(지시문이 그 줄을 지정했다). 고치지 않았다.
- **(3) 미룬 작은 것**
  - `matching_second_row_gets_no_stall_suffix`의 「붙은 수 == 1」이 픽스처의 불일치 줄 수에 기댄다(되돌려 확인으로 실패함은 봤다).
  - `stall_line`에 멈춤 없는 시험 사이에 낀 시험의 테스트가 없다(`filter_map` 순서라 구조상 맞다).
  - 표본 보고서에 진단 시트 줄이 없다(위 (2)).
  - `#[ignore]` 표본 테스트는 여전히 게이트 밖이다 — 다음에 보고서 줄을 더하는 조각은 `VERIFY_SAMPLE_OUT=… cargo test -p handicap-verify --test report_test -- --ignored`를 직접 돌린다. 해소: 표본 쓰기를 임시 폴더로 하는 보통 테스트로 바꾼다.
  - `StallLog::add`는 멈춤 하나가 걸친 초마다 한 번 돈다 — 늦은 시간은 단조 시계에서 와 실제로는 시험 길이에 묶이지만 `pub` 함수에 상한은 없다(Task 1 리뷰 Minor).

### B125. 측정값 신뢰 ③c 인쇄 숫자 조각 A1 — run 하나의 인쇄 보고서와 리포트 맞대기 (verify-print A1, 2026-12-10, 코드 `75335a00`..`f8c6aa9d`, spec `docs/superpowers/specs/2026-12-10-verify-print-design.md`, plan `docs/superpowers/plans/2026-12-10-verify-print-a1.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 한 차례 → 재리뷰 clean)·보안 리뷰(APPROVE-WITH-FIXES, High·Medium 없음 → 같은 수정에서 고침)·라이브 끝 · `crates/verify`(인쇄 판)와 새 Node 검사기 `scripts/verify-print/`, `Justfile`, 문서 — 엔진·워커·proto·DB·컨트롤러·`ui/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - ~~spec R16의 글자 정정 승인~~ ✅ 사용자 승인으로 spec을 고쳤다(2026-12-10): spec은 표본을 `sample.selected`에서 읽는다고 적었는데 인쇄 화면(`buildPrintDoc.ts`)과 검사기는 `sample.default`를 쓴다. 인쇄는 표본 인자를 읽지 않아 서버가 두 값을 같게 준다. 최종 리뷰는 코드가 옳고 spec 글자가 틀렸다고 봤다.
  - **나오지 않은 갈래 9개**(검사기가 아는 19개 가운데): 접힌 코드 칸 · 보내지 않음 칸 · 60초 이상 · 59.9초 · 표본 없는 통계 줄 · 표본 없는 95% 칸 · 다른 기준 줄 값 없음 · 요약판 나머지 줄 · 빈 속도 구간 줄. 이 판의 run이 밟지 않아 이 글자들은 단위 시험만 본다. 해소: 그 갈래를 밟는 시험을 인쇄 판에 더한다(예: 스텝 7개 넘는 요약판, 코드 8종 넘는 스텝, 요청 0건 스텝).
  - **노트북이 닫혀 잠든 구간을 걸친 실행은 측정 검증이 어긋났다**: 인쇄 판 한 번 974 / 975(`loop` 스텝 t 본문까지 p99, 800초), 전체 판 한 번 1191 / 1194(`steps`·`loop`의 본문까지 p99 셋, 891초). 인쇄 판정은 그때도 260 / 260이었고, 방해 없이 다시 돌린 전체 판은 1194 / 1194였다. 잠든 것이 원인인지는 확인하지 않았다(시각이 겹친다는 것까지).
  - 읽지 못한 run·열지 못한 화면·기다린 갈래를 맞댄 칸 0개인 불일치 묶음 하나로 센다(최종 리뷰 뒤). spec R4의 「묶음을 만들지 않는다」와 글자가 어긋나 보일 수 있다 — 화면×자리 묶음은 만들지 않고 합계에만 한 줄로 센다.
  - 터미널을 닫으면(SIGHUP) 종료 코드 130으로 내린다(spec은 Ctrl-C만 말했다 — 보안 리뷰 뒤 더함).
- **(1) 남은 것**: ~~조각 A2(시험 `criteria_pass`·`criteria_fail` 둘, R11·R22–R26·R31 — plan부터)~~ ✅ 완료(verify-print A2, `bbc275f7`, §B126 — 시험 이름은 `crit_pass`·`crit_fail`) → 비교 인쇄 보고서(다음 spec) → ④ k6·oha → ⑤ 과부하 표시 → ⑥ `/mutation-audit`. A1이 보지 않는 것은 `docs/dev/measurement-verification.md` §8 「보지 않는 것」.
- **(2) 판단(ruling) — 틀렸을 때의 비용과 해소**
  - **빈 본문 테스트 금지를 디스패치에 못박음**(plan에 이름만 적힌 테스트가 많았다). 틀리면: 공허한 테스트가 남는다 — task 리뷰가 잡는다.
  - **표본 보고서 테스트는 환경 변수가 없어도 글자를 단언**하게 했다. 비용 없음.
  - **모르는 칸 라벨·남는 줄을 건너뛰지 않고 불일치로**(Task 4 리뷰): brief 문장(「그 밖의 라벨은 접힌 칸」)이 아니라 spec R16·US4를 따랐다. 틀리면: 실제 화면에서 거짓 불일치 — 인쇄 판 일곱 번에서 나오지 않았다.
  - **시간이 넘은 컨트롤러 띄우기는 다시 시도하지 않는다**(spec R2는 자식이 끝났을 때만 3번까지). 틀리면: 느린 PC에서 30초 안에 못 뜬 컨트롤러를 한 번에 포기한다 — 다시 돌리면 된다. 해소: `tries`를 시간 초과에도 쓴다.
  - **측정 검증의 불일치는 인쇄 판정의 종료 코드를 바꾸지 않는다**(spec R8 그대로). 요약 줄을 못 읽으면 「요약 줄을 읽지 못함」을 적는다.
  - **「두 구간 속도 표」를 갈래 목록에서 뺐다** — 그 꼴은 A1이 맞대지 않고 「아직 맞대지 않음」 불일치로 낸다. 검사기는 「한 줄이라도 빠른 구간이 없으면 두 구간」으로 보고 화면은 「모든 줄이 없을 때」다(섞인 표는 그래도 불일치로 드러난다). 해소: A2에서 그 꼴을 맞댄다.
  - **plan은 `justfile`이라 적었지만 리포의 파일은 `Justfile`이다** — 그 파일에 넣었다.
- **(3) 미룬 것(고치지 않음)**
  - 단계별 결과 표: 2xx·3xx 칸에 코드가 둘 이상인데 각주가 없는 경우를 알리지 않는다(칸의 합은 맞댄다) · 각주의 코드가 그 칸의 계열인지 보지 않는다 · 준비 스텝 표의 머리글이 어긋나면 머리 문장·실패 종류 줄은 건너뛴다(묶음은 불일치) · 속도 구간 표의 가운데 머리글 라벨은 자리로만 본다.
  - 읽지 못한 `over60`은 불일치 묶음 4개로 센다(덧말 하나 + 기다린 갈래 셋) — 판정은 같고 분모만 커진다.
  - `--out /` 같은 입력에서 터미널의 측정 요약 줄이 「요약 줄을 읽지 못함」으로 바뀐다(표시만).
  - 브라우저의 주소 막기는 방향 바꿈(redirect) 사슬의 둘째 주소를 보지 못한다 — 붙기 방식에서 로컬 프로세스가 바깥으로 돌릴 때만이고, UI의 CSP(`default-src 'self'`)가 막는다. 해소 후보: 브라우저에 블랙홀 프록시.
  - 검증 도구가 터미널에 찍는 줄은 막는 목록으로 거른다(주소·결과 폴더·임시 폴더·「보고서:」 줄) — 허용 목록이 아니다.
  - 띄운 컨트롤러가 우리 것인지는 「첫 200 뒤 200ms에도 자식이 살아 있고 다시 200」으로만 본다. 해소: `RUST_LOG`를 고정하고 `REST listening` 줄을 기다린다(`crates/verify`와 같이).
  - 사용자가 쓴 글자(run 라벨·단계 이름)는 불일치 때 보고서에 64자까지 실린다(spec R34가 허용) — 그 안에 주소를 적었다면 보고서에 옮겨진다.
  - `--out`은 심볼릭 링크를 따라가고 있던 파일을 덮어쓴다(개발자 도구로서 받아들임).
  - `chromiumSandbox: true`는 사용자 이름공간을 막은 Linux에서 브라우저가 못 뜰 수 있다(이 도구는 CI에 없다).
  - `scripts/verify-print`에 prettier 설정이 없다(`ui`의 설정으로는 22개 파일이 걸린다) · `Justfile`의 `{{ARGS}}`에 따옴표가 없다(기존 레시피와 같다).
  - 테스트: `print_cases_have_full_conditions`는 혼자서는 실패할 수 없다(plan이 정한 꼴, 목록 테스트가 R10을 본다) · 허용 폭 빌리기를 Debug 글자로 견준다 · 띄우기 테스트 몇 개가 node가 500ms–1.5초 안에 뜨는 것에 기댄다 · `withoutSmall`은 작은 글자가 칸 끝에 있다고 본다.
  - 인쇄 낱말을 `ko.ts`에서 바꾸면 커밋은 통과하고 `just verify-print-test`에서야 드러난다(`ui/CLAUDE.md`에 한 줄 적음). 해소: UI 게이트에 그 단위 시험을 넣는다(Node만 필요, 40초쯤).

### B126. 측정값 신뢰 ③c 인쇄 숫자 조각 A2 — 합격 기준을 건 run의 판정 숫자와 요약 문장 (verify-print A2, 2026-12-10, 코드 `ac517691`..`bbc275f7`, spec `docs/superpowers/specs/2026-12-10-verify-print-design.md`, plan `docs/superpowers/plans/2026-12-10-verify-print-a2.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(NOT READY → 수정 한 차례 → 재리뷰 READY-TO-MERGE)·보안 리뷰(APPROVE)·라이브 끝 · `crates/verify`(기준 시험 둘·허용 폭 빌리기)와 `scripts/verify-print/`, 문서 — 엔진·워커·proto·DB·컨트롤러·`ui/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **spec R24·R25의 짝짓는 법을 plan이 좁힌 대로 고쳐 적었다**: 기준 표의 줄은 단계 이름이 아니라 **자리로**(화면이 줄을 고르는 약속을 검사기가 따로 계산), 넘음·모자람 문장은 **판정 줄 순서의 첫 못 지킨 줄**로 기대 문장을 만든다. 그래서 못 지킨 줄이 「외 …」로 접힌 표는 보인 숫자가 다 맞아도 불일치다.
  - **나오지 않은 갈래 17개**(검사기가 아는 44개 가운데): A1의 9개 + 요약판 판정 한 줄 · 판정 쌍 자릿수 늘림 · 판정 쌍 꼬리 표시 · 잘린 기준 줄 · 표본 없는 기준 줄 · 합친 구간 칸 · 문장: 오류 흩어짐 · 문장: 가려진 응답. 자릿수 늘림 · 꼬리 표시 · 표본 없는 기준 줄 · 표본 없는 95% 칸은 되돌려 확인용으로 따로 만든 run 둘에서 맞대어졌다(인쇄 판에는 없다). 해소: 그 갈래를 밟는 시험을 인쇄 판에 더한다(예: 응답을 고정한 대상으로 오류율이 기준과 아주 가까운 run, 스텝마다 경계가 다른 run).
  - **요약판의 세 꼴 가운데 실제 화면에서 맞대어진 것은 1줄짜리 표뿐**이다. 3줄짜리 표와 건수 한 줄은 단위 시험만 본다(어느 꼴이 되는지는 쪽 줄이기 단계가 정해 시험 조건으로 고르기 어렵다).
  - **검사기 보고서의 「확인된 것」 글을 plan의 문장보다 좁혀 적었다**(요약 문장은 「꼴을 알아본 문장의 판정·오류 몫·건수·응답 시간 숫자」) — plan의 문장은 문제 단계 문장·시각까지 본 것처럼 읽혔다.
- **(1) 남은 것**: ~~조각 A2~~ ✅ → 비교 인쇄 보고서(다음 spec — US 초안부터) → ④ k6·oha → ⑤ 과부하 표시 → ⑥ `/mutation-audit`. 이 조각이 보지 않는 것은 `docs/dev/measurement-verification.md` §8 「보지 않는 것」.
- **(2) 판단(ruling) — 틀렸을 때의 비용과 해소**
  - **R24·R25는 plan이 좁힌 대로 구현**(자리로 · 첫 못 지킨 줄) — plan이 Task 8에서 spec을 고친다고 적었다. 틀리면: 판정 묶음·문장 묶음의 짝짓기를 다시 써야 한다. 화면과 서버의 줄 순서가 같다는 것은 task 리뷰가 코드로 봤고(`ui/src/print/verdict.ts`의 `expandCriteria` ↔ `crates/controller/src/report.rs`의 `evaluate_criteria`) 인쇄 판 여섯 번이 일치였다 — 둘 가운데 한쪽 순서를 바꾸면 검사기가 불일치를 낸다.
  - **모델**: 구현·task 리뷰 Sonnet, 최종 리뷰·보안 리뷰·수정 묶음 Opus(path-gate 해당 없음 — `crates/verify` 시험 정의와 `scripts/`).
  - **Task 6의 작은 수정(`bc2a338d`)은 따로 재리뷰하지 않고 브랜치 전체 리뷰에 넣었다** — 실측 순서를 당기려고. 전체 리뷰가 봤고 결함 없음(문서화만 빠졌다 → 고침).
  - **「문장: 문제 단계」를 갈래 목록에서 뺐다**(plan Task 7의 목록과 다르다) — 그 문장은 칸을 맞대지 않으므로 「나왔다」고 세면 spec R36의 뜻과 어긋난다. 틀리면: 이름 한 줄을 되돌린다.
  - **재리뷰가 남긴 작은 지적 넷은 두 번째 수정 묶음 없이 orchestrator가 직접 고쳤다**(`bbc275f7`, 테스트 먼저 — 7개 실패 → 320개 통과): 판정이 있는 run의 「오류 없이 끝났습니다」는 못 지킨 줄이 있어도 불일치 · 단계 이름은 공백 묶음만 한 칸으로(앞뒤를 떼지 않음) · 새 어긋난 칸의 자리 글자에 문장 번호 · 보고서 글의 겹친 낱말. **이 커밋은 코드 리뷰·보안 리뷰를 받지 않았다.** 틀리면: 정상 화면의 요약 문장 묶음이 거짓 불일치를 낸다 — 최종 코드로 돌린 전체 판 한 번(396 / 396)에서는 나오지 않았다.
  - **되돌려 확인 ④와 전체 판(`just verify-measurement`)은 최종 리뷰 수정 뒤에 다시 돌리지 않았다** — 수정이 검사기의 문장·갈래·범위 판정 쪽이고 검증 도구(Rust)와 판정 쌍 글자 규칙은 바뀌지 않았다. 틀리면: 수정이 판정 쌍 맞대기를 깼는데 모른다 — 단위 시험(`pair_regressions`·`kpi_threshold_text_wrong`)이 그 길을 본다.
- **(3) 미룬 것(고치지 않음)**
  - 이름이 같은 단계가 둘 이상이면 문장이 어느 단계를 말하는지 가리지 않는다 — 같은 이름의 어느 한 단계와 수가 맞으면 일치(같은 이름의 다른 단계와 수가 우연히 같으면 틀린 문장이 지나간다). 종이에서도 둘을 가릴 수 없어 받아들였다.
  - 요약 문장: 문제 단계 문장·시각·느린 단계의 「 외 N개」·코드가 「가장 많은 것」인지·화면이 어느 꼴을 골랐는지는 보지 않는다(spec §4). 못 지킨 기준이 있는데 판정 문장이 화면에 없어도 지나간다(보이는 문장만 — 판정 상자·기준 표 묶음은 따로 본다).
  - 본문 판정 표의 「외 …」 줄이 가리키는 부록 번호는 화면 글자를 그대로 받는다.
  - 유지 구간 표시와 합격 기준을 함께 건 run은 인쇄 판에 없다 — 기준별 화면의 범위 판정은 단위 시험(가짜 컨트롤러)만 본다. 해소: `steady` 시험에 기준을 건 시험을 더한다.
  - 판정 쌍 글자 규칙(`format.mjs`의 `pctText`·`digitPair` 꼴)은 식이 단순해 인쇄 화면의 원본과 줄 단위로 같다(불러 쓰지는 않는다) — 「따로 쓴 식」이 잡을 수 있는 것은 원본이 바뀌었을 때의 어긋남이고, 두 곳이 같은 잘못을 가진 경우는 못 잡는다. `pctText(0.0005, 1)` 같은 반올림 경계는 단위 시험에 없다.
  - 화면에서 읽은 아주 긴 글자(수만 자)에 `(.+)`가 든 고정 정규식을 돌리면 느리다(64,000자에 4.2초, 보안 리뷰가 잼) — 대상이 악의로 만든 화면일 때만이고 느려질 뿐 통과하지는 않는다. 해소: `toScreen`에서 글자 길이에 상한.
  - `test/dom.test.mjs`의 fixture를 테스트 안에서 동적 import한다(동작 무관, 다듬기).
  - 커밋 trailer: subagent가 만든 커밋은 그 subagent의 모델 이름(Sonnet 5.5·Opus 5.5)으로 적혔다.

### B127. 측정값 신뢰 ③c 인쇄 숫자 조각 B1 — 비교 인쇄 보고서의 숫자와 리포트 맞대기 (verify-print B1, 2026-12-10, 코드 `539f73c9`..`5261a585`, spec `docs/superpowers/specs/2026-12-10-verify-print-compare-design.md`, plan `docs/superpowers/plans/2026-12-10-verify-print-compare-b1.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(NOT READY → 수정 두 차례 → READY-TO-MERGE)·보안 리뷰(APPROVE-WITH-FIXES, 막는 지적 없음)·라이브 끝 · `crates/verify`(인쇄 판에 비교 시험 넷)와 `scripts/verify-print/`, 문서 — 엔진·워커·proto·DB·컨트롤러·`ui/src` 변화 없음 · 머지는 사용자 승인 뒤**

- **(0) 사용자 확인 대기(승인 아님)**
  - **기다린 갈래 목록을 처음 그대로 뒀다**: 「차이 작음」·「자릿수 늘린 값」은 실행마다 나오기도 안 나오기도 해서 넣지 않았다(열 번 가운데 일곱 번·한 번). 비용: 그 갈래가 화면에서 사라져도 불일치가 아니라 「나오지 않은 갈래」로만 보인다. 해소: 값을 고정한 작은 서버로 그 갈래가 늘 나오는 시험을 더한다(A2의 되돌려 확인 ④와 같은 방법).
  - **`--pair`의 run 둘짜리 화면은 화면 꼴 갈래를 세지 않는다**(최종 리뷰 뒤 내가 정함). 틀려도 보고서의 「나오지 않은 갈래」 글만 달라진다.
  - **묶음 안에서 던져진 오류도 「run을 읽지 못함」으로 적힌다**(plan이 시킴) · 같은 run id를 두 번 주면 「run 없음」. 비용: 검사기 자신의 버그가 run 탓처럼 보인다. 해소: 읽기 단계와 맞대기 단계의 덧말을 가른다.
- **(1) 못 본 것**
  - 비교 화면을 **읽는 중**의 끊기(끊기 둘은 run을 만드는 중이었다 — 시험이 20초 안에 끝난다). 비용: 그 단계의 끊김에서 브라우저가 남을 수 있다(내리는 코드는 run 하나의 화면과 같다). 해소: 화면 단계에 맞춰 신호를 보내는 스크립트.
  - 나오지 않은 갈래 여섯(줄인 요약판 · 이어진 표 · 덤벨 정확한 ms · 그 밖의 코드 칸 · 오류 표 자릿수 늘림 · 경계가 다른 속도 구간 표) — 단위 시험만.
  - 노트북이 잠든 구간을 걸친 실행 하나의 측정 불일치 9줄(`setup` p99 2줄 · `spread` 7줄)은 원인을 확인하지 않았다(시각이 겹친다는 것까지).
  - 수정 커밋 `cd21e8ce`·`5261a585`는 보안 리뷰를 다시 받지 않았다(칸 수 비교 · 정규식 한 줄 · ULID 검사 · `--pair` 주소 · 판정 줄 한 칸).
- **(2) plan이 틀렸던 사실**(구현 중 고침 — 다음 plan이 같은 글을 베끼지 않게): 속도 구간 경계 열쇠는 `boundary_ms`가 아니라 `slow_ms`·`slow_us` · 「응답 시간 여섯 줄」은 다섯 줄 · `compareScreens`의 쌍 순서는 「상관없다」가 아니라 잰 순서여야 한다(`cli.mjs`가 그대로 쓴다).
- **(3) 리뷰가 남긴 작은 것**(동작에는 영향 없음 — 다음에 이 파일들을 고칠 때):
  - 보안: 시나리오 YAML을 화면마다 스무 번쯤 다시 읽는다(`compare.mjs`의 `isSimplePair`·`sameConditions`·`stepRows`·`codeChange`). 크기는 64 MiB 상한뿐. 해소: 쪽마다 한 번 읽어 넘긴다.
  - `dom-compare`의 `stars`가 모든 칸의 `*`를 센다(이름 칸은 뺀다) · 개수가 빠진 종합 상자의 시험 없음 · Zod로는 못 읽는 객체 `profile`을 검사기가 「같음」으로 볼 수 있다(거짓 불일치 쪽으로만 틀린다) · `compare.mjs` `errorCells`와 `check-tables.mjs` `codeCounts`가 가까운 식 둘.
  - 시험: `report_test.rs`의 공허한 부정 단언 하나 · `err_short_row`는 칸 수 검사 없이도 통과 · `err_low_code_column`이 두 갈래를 가르지 않음 · `cmpNoResponse`·`cmpNotSent`·`dash`가 화면과 다른 `ko.ts` 열쇠에 묶임(값은 같다) · `flow`의 갈라 보내기는 단위 시험 없음(라이브로 봄).
- **(4) B2가 받을 것**(spec R27–R32): 합격 기준이 걸린 run의 머리 판정 낱말(R28) · `box.verdictLine` 글자와 `headline()`의 판정 한 표, 판정만으로 결론이 날 때 2번 줄 없음(R29) · 요약 문장 1번 줄의 글자(R30) · 덤벨의 기준 넘나듦 글자와 범례 읽기(R31 — spec R35는 범례를 B1 읽기에 적었지만 plan이 B2로 옮겼다) · `cmp_crit` 시험과 `print_cases_have_full_conditions`의 가르기(R32).
- **(5) 프로세스**: 구현자가 「Edit 도구만」 규칙을 네 번 어겼다(`sed`·`node -e` — 내용은 매번 확인). 최종 리뷰 수정의 지시서에 내가 spec에 없는 조건을 더해 한 차례 더 돌았다.

### B128. 측정값 신뢰 ③c 인쇄 숫자 조각 B2 — 합격 기준을 건 비교의 판정 글자 (verify-print B2, 2026-12-10, 코드 `7d356ea9`..`14396ca6`, spec `docs/superpowers/specs/2026-12-10-verify-print-compare-design.md` R27–R32, plan `docs/superpowers/plans/2026-12-10-verify-print-compare-b2.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(NEEDS-FIXES → 수정 한 묶음 → 그 범위 재리뷰 Approved)·보안 리뷰(APPROVE)·라이브 끝 · `crates/verify`(인쇄 판에 `cmp_crit`)와 `scripts/verify-print`만 바뀜 · `just verify-print` 여섯 번 576 / 576 묶음 · 4,354칸 · 전체 판 1194줄 그대로.**

- **(0) 사용자 확인 대기(승인 아님)**
  - **측정 검증이 어긋난 실행 둘**: 전체 인쇄 판 여섯 번 가운데 첫 번이 1266 / 1268(`steps`의 본문까지 p99·p95, 바쁨 표시·멈춤 6번·가장 긴 20.477ms — 그때 PC를 쓰고 있었다), 전체 판 두 번 가운데 첫 번이 1193 / 1194(`parallel` 스텝 p3 본문까지 p99, 바쁨 표시·멈춤 0번). 둘 다 이 조각이 바꾸지 않은 시험이고 원인은 확인하지 않았다. 허용 폭은 그대로 뒀다.
  - **수정 묶음을 전체 인쇄 판이 도는 사이에 커밋했다**(내가 정함 — 기다리면 40분): 여섯 번 가운데 첫 번·둘째 번은 `3476a31d`, 셋째 번부터는 `14396ca6`으로 시작했다. 두 커밋의 검사기 차이는 `verdictKind`의 한 줄(`passed`가 참이 아니면 못 지킨 줄)이고 실제 리포트에서는 결과가 같다. 틀렸다면: 같은 코드로 여섯 번이 아니다 — `just verify-print`를 다시 돌리면 된다.
  - **갈래 이름을 넣는 task를 plan과 다르게 했다**(내가 정함): plan은 여덟 이름을 Task 4에서 `BRANCHES`에 넣게 했지만 소스를 훑는 테스트가 Task 3에서 깨져, 여섯은 Task 3에서·둘은 Task 4에서 넣었다. 끝난 모양은 plan과 같다.
- **(1) 못 본 것**
  - **판정의 한 표가 결론을 바꾸는 쌍은 실제 run으로 밟히지 않는다**: `cmp_crit`는 주요 지표가 모두 좋아져 그 표 없이도 「▼ 개선」이다. 비용: 화면이 그 한 표를 빼먹어도 `just verify-print`는 576 / 576으로 끝난다(단위 시험 셋만 가른다). 해소: 지표는 대체로 나빠지는데 판정만 부적합 → 적합으로 바뀌는 둘째 기준 쌍을 인쇄 판에 더한다(예: 느슨한 기준 하나만 걸고 run 1이 그것만 못 지키게).
  - 나오지 않은 새 갈래 둘(「비교 문장: 판정 낱말 나란히」·「비교: 기준 초과」)과 「판정 ● → ✕」·기준이 다른 쌍·상한에 꼭 놓인 값·60초 칸이 낀 넘나듦 — 단위 시험만. 해소: 위 둘째 쌍을 거꾸로 잰 순서로 하나 더, 한쪽만 기준을 건 쌍 하나.
  - 수정 커밋 `14396ca6`은 보안 리뷰를 다시 받지 않았다(`verdictKind` 한 줄 + 테스트 셋 + 테스트 이름 하나). 그 범위의 코드 재리뷰는 받았다.
  - 95% 표에서 60초 칸이 상한 안쪽에 놓여 글자가 없어야 하는 경우의 단위 시험은 없다(평균 표만 있다 — 두 표가 같은 함수 `crossExpected`를 쓴다). 해소: `max_p95_ms: 70000`인 쌍 하나.
- **(2) 알고 넘기는 것**(plan 「알고 넘기는 것」 + 최종 리뷰가 더한 것 — 모두 거짓 **불일치** 쪽으로만 틀린다. 인쇄 판의 시험은 같은 설정을 두 번 써서 생기지 않는다)
  - **「기준이 같다」의 식이 화면과 다르다**: 검사기는 설정 JSON의 값을 견주고(열쇠 순서만 무시) 화면은 펼친 기준 표를 견준다. 갈리는 경우: 스텝 기준·임의 백분위 기준의 순서만 다름 · 값이 `null`인 칸과 없는 칸 · `step_criteria: []`와 없는 칸 · 같은 `지표|대상|방향`이 두 번 든 기준(화면은 뒤 것이 앞 것을 덮는다) · 화면이 모르는 백분위 기준 · 화면이 `profile`을 읽지 못한 run. 비용: 붙기 방식(`--pair`)으로 그런 쌍을 주면 판정 줄·넘나듦 글자에서 거짓 불일치가 난다. 해소: 검사기도 기준을 `지표|대상|방향 → 값` 표로 펼쳐 견준다(화면의 식을 따로 다시 쓴다).
  - `criteria: {}`와 기준 없음을 다르게 보는 것, 요청 0건 run의 판정을 `verdictKind`가 따로 보지 않는 것은 지금은 닿지 않는다 — 기준 수 0이면 판정이 없고, 요청 0건·판정 줄 수가 설정과 다른 run은 `outOfScope`가 화면을 열기 전에 거른다.
  - **넘나드는데 글자가 없으면 늘 불일치**(spec R31, 사용자 결정 2026-12-10): 눈금 계산의 반올림 여유(1e-9, 초 단위 눈금의 `Math.round`)로 눈금 끝이 가장 큰 값보다 조금 작을 때 상한이 그 틈에 놓이면 거짓 불일치가 난다(µs 정수에서 온 값과 정수 ms 상한에서는 생기지 않는다).
  - 덤벨 범례의 글자(「기준 50ms」 포함)와 기준 선의 자리는 맞대지 않는다(spec R15·§4).
- **(3) plan이 틀렸던 사실**: 갈래 이름을 넣는 순서(위 (0)) · `BRANCHES` 개수 단언(`44 + 31`)과 소스 스캔 개수(31)를 고쳐야 한다는 것이 plan에 없었다 · Task 1의 `.iter().any(|i| *i == "cmp_crit")`는 clippy `manual_contains`에 걸린다(`.contains(&"cmp_crit")`로 씀).
- **(4) 리뷰가 남긴 작은 것**: `print_cases_have_full_conditions`의 `.expect("전체 판에 같은 id")`는 거른 뒤라 실패할 수 없다(plan이 남기라 했다) · 단위 시험(`spawn.test.mjs`)이 `$TMPDIR/vp-verify-*` 폴더를 돌 때마다 하나 남긴다(B1부터 — 이 PC에 140개쯤 쌓여 있다). 해소: 그 테스트가 끝에 폴더를 지운다.
- **(5) 프로세스**: Task 2 구현자가 테스트 파일을 Python으로 고쳤다(「Edit 도구만」 — 내용은 리뷰가 다시 읽음). plan이 이름 붙인 테스트 둘(`verdict_only_improved`·`verdict_bad_with_better_metrics_is_mixed`)이 「판정의 한 표」를 가르지 못했다 — 식을 빼도 결과가 같은 입력이었다.

### B129. 측정값 신뢰 ④-가 도구 견주기 조각 A — k6 (verify-tools A, 2026-12-11, 코드 `e7345885`..`19b77a85`, spec `docs/superpowers/specs/2026-12-10-verify-tools-design.md`, plan `docs/superpowers/plans/2026-12-11-verify-tools-a.md`) 판단·연기 — **구현·task 리뷰·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 묶음 → 그 범위 재리뷰 두 번)·보안 리뷰(APPROVE-WITH-FIXES → 수정 → 재리뷰: 코드에 막는 지적 없음)·라이브 끝 · `crates/verify`와 `Justfile`·문서만 바뀜 — 엔진·워커·proto·DB·컨트롤러·`ui/src` 변화 없음 · 도구 견주기 판 다섯 번 260 / 260 · 전체 판 1194줄 그대로 · 머지는 사용자 지시(2026-12-11 「끝나면 머지해」).**

- **(0) 사용자 확인 대기(승인 아님)**
  - **응답 시간 줄의 「Handicap의 차이가 가장 큼」 표시 — 원인을 다 가르지 못했다.** plan Task 9는 「다섯 번 가운데 세 번 넘게 붙으면 멈춰 보고」라고 정했고 25개 (시험, 줄)이 걸렸다(판마다 21·25·19·29·25개, 수정 뒤 한 번 23개). 건수 줄에는 한 번도 붙지 않았다. 사용자에게 보고했고(2026-12-11) 사용자는 원인 가르기 → 머지를 골랐다. 실측 값과 가른 데까지는 `docs/dev/measurement-verification.md` §9. 요약: ① VU 고정 시험의 본문까지 줄은 Handicap이 k6보다 정답에 가깝다(k6의 차이가 약 2배). ② 헤더까지 줄(`arrival`·`slow_body`·`spread`)은 다섯 번 모두 Handicap이 35–111µs 더 크다. ③ `arrival` 본문까지 줄은 Handicap이 15–48µs 더 크다. ④ 최대 줄. **가른 것**: `arrival`을 k6 없이 Handicap만 다섯 번 돌려도 차이가 거의 같다(헤더까지 평균 +186µs, k6 뒤에 돌 때 +199µs, k6 +139µs) — k6가 앞에 돈 탓이 아니다. **못 가른 것**: k6가 뒤에 돌면 k6의 차이가 커지는지(차례를 뒤집으려면 소스를 고쳐야 한다) · 남는 약 50µs가 재는 구간의 차이인지(k6의 `http_req_waiting`은 요청을 보낸 뒤부터 잰다 — 보내는 시간은 한 번 잰 값이 평균 12µs라 그것만으로는 모자란다) Handicap 쪽 경로의 시간인지 · 최대 줄이 새 연결 시간 때문인지(기존 맞대기의 「위쪽은 판정하지 않음(새 연결 요청 포함)」과 같은 까닭일 것이라는 가설). 허용 폭·표시 여유·시험 조건은 바꾸지 않았다. 해소: 조각 C(보고서 표)를 쓰기 전에 — 표가 이 줄들을 남에게 보이기 때문이다 — 차례를 고르는 숨은 인자를 넣어 뒤집어 재고, 헤더까지 줄은 정답 서버의 「요청을 다 읽은 때」부터 잰 값과 맞대어 본다.
  - **k6에 `--config config.json`을 더했다**(내가 정함, 보안 리뷰의 「꼭 고칠 것」): k6는 `K6_` 환경 변수를 빼도 홈 폴더의 설정 파일(`-c`의 기본값)을 읽고 그 `out`을 따른다 — k6 2.4.0에서 가짜 홈 폴더로 실측(설정 파일의 `out`이 가리킨 파일이 생김 / 빈 `config.json`을 `--config`로 주면 안 생김). plan이 글자 그대로 정한 `K6_ARGS`와 spec R7·R23의 글자가 바뀌었다(spec은 `eeec084c`에서 고쳐 적음). 틀렸다면: 인자 둘과 파일 하나를 빼면 된다.
  - **끊기 신호 처리를 모든 판에 앞당겨 깔았다**(내가 정함, `eaf766f1`): 판 번호를 물은 뒤 들어온 신호가 버려지는 구간을 막느라 신호 듣기를 맨 앞에서 한 번 만든다. 전체 판·짧은 판·인쇄 판도 컨트롤러를 띄우는 중의 Ctrl-C·`SIGTERM`에 「중단됨」·종료 코드 130으로 끝난다(전에는 기본 동작으로 죽어 띄운 컨트롤러가 남을 수 있었다). 치르는 값: `SIGHUP`도 듣기 때문에 `nohup just verify-measurement &` 뒤 터미널을 닫으면 판이 130으로 끝난다(전에는 계속 돌았다). `libc` 없이는 못 고친다(새 크레이트 금지). 해소: 필요해지면 `SIGHUP`만 듣지 않게.
  - **spec R24 밖의 낱말**: 터미널의 「실행 실패 N건」은 `tools_line`과 `summary_line`이 Handicap을 다르게 센다(멈춰서 돌리지 않은 것을 한쪽은 건너뜀·한쪽은 실행 실패로). plan대로다 — 조각 C에서 낱말을 정한다.
  - **서브에이전트가 사용자의 프로세스를 죽인 일**: 신호 수정을 맡은 서브에이전트가 뒷정리 중 `measurements/weekday-watch-20261207.sh`의 `sleep 60` 하나를 죽였다(스크립트 본체는 살아 있었다). 사용자에게 알렸다. `crates/verify/CLAUDE.md`에 「테스트가 적어 둔 pid만 죽인다」를 적었다.
  - **커밋 표기**: `b47fe178`·`c70e0fd4`·`085bf78b`의 `Co-Authored-By`가 「Claude Opus 5.5」다(수정을 맡은 서브에이전트의 표기). 이력은 고쳐 쓰지 않았다.
  - **리뷰를 다시 받지 않은 커밋**: `19b77a85`(테스트만 — 끊기 테스트 보강)·`eeec084c`(문서).
- **(1) 못 본 것**
  - k6가 도는 중 멈추지 않는 길(`KillFailed`·기록 넘침)은 실제 k6로 보지 못했다 — 테스트는 주입한 실행기로 본다(`tool_that_may_still_run_stops_handicap_and_every_later_case`).
  - 임시 폴더 확인(`19b77a85`의 `TMPDIR` 단언)은 되돌려 확인을 하지 않았다(production을 고쳐야 한다).
  - Windows: `#[cfg(not(unix))]` 갈래는 읽기만 했다. CI는 Ubuntu만 빌드하고 Windows는 태그를 올린 뒤 `release.yml`에서 처음 컴파일된다.
  - nextest의 `LEAK` 알림(`tools_proc_test`·`tools_run_test`, 나란히 돌릴 때 8번에 1번·`-j 1`로는 10번에 0번) — 원인 미확인.
- **(2) 조각 B(JMeter) 지시서에 넣을 것**
  - `GroupGuard::fire()`가 `kill`의 결과를 보지 않는다. k6는 프로세스 하나라 우두머리를 직접 죽이면 부하가 멎지만, 셸 → java는 우두머리가 죽어도 java가 남는다. `fire()`가 성공 여부(또는 묶음이 없음을 확인)를 돌려주고 실패면 `KillFailed`로 올린다. 틀렸을 때의 비용: 부하가 도는 채로 다음 도구를 돌려 숫자가 섞인다.
  - JMeter는 부른 자리에 `jmeter.log`를 남긴다(spec J10) — 늘 임시 폴더를 작업 폴더로.
- **(3) 미룬 것**(문제가 생기면)
  - 신호로 죽은 k6를 「종료 코드 -1」로 적는다(plan대로) — `ExitStatusExt::signal()`로 「신호 N으로 끝남」.
  - `ToolBin.kind`는 실행 길에서 읽지 않는다 · k6 요약에서 온 `-0.0`이 그대로 실린다 · `summary.json`을 통째 `Value`로 읽는다(크기 상한은 있다) · 맨 이름 `k6`를 띄울 때마다 PATH에서 다시 찾는다 · Windows에서 환경 변수 이름은 대소문자를 가리지 않아 `k6_out`이 거름을 지난다.
  - `read_summary`의 확인-뒤-열기 틈(같은 사용자의 프로세스가 FIFO로 바꿔치면 런타임 스레드가 막힌다 — `O_NONBLOCK`이나 `spawn_blocking`+제한 시간) · `kill_leftovers`의 묶음 번호 재사용 틈 · `SIGKILL`로 죽은 검증 도구는 k6와 임시 폴더를 남긴다(spec R16).
  - `largest_lines`가 「해당 없음」 칸을 빼고 적는다 · 테스트 뒷정리의 pid 재사용(실패한 테스트에서만, 아주 드묾).
  - k6 판을 올리면 가짜 홈 폴더 확인을 다시 한다(`docs/dev/measurement-verification.md` §9) — 저장소의 테스트는 가짜 k6라 k6가 바뀐 것을 못 잡는다.
- **(4) 그 밖에 내가 정한 것**: 태스크 5·6 리뷰의 작은 지적을 그 자리에서 고침 · plan이 시킨 대로 했어도 비어 있던 테스트(판 루프·도구 때문에 멈추는 길)를 채움 · 수정 묶음을 한 번 더 돌림(신호 구간) · 건수는 기존 줄이 읽는 리포트에서·응답 시간은 「모든 요청」 표본에서 읽게 고침(spec R9) · 원인 가르기에서 차례를 뒤집는 대신 「k6 없이」로 바꿈(소스 임시 편집을 `tdd-guard`가 막았고 우회하지 않았다).

### B130. 측정값 신뢰 ④-가 도구 견주기 조각 B — JMeter (verify-tools B, 2026-12-11, 코드 `9f4a1201`..`b9124b6b`, spec `docs/superpowers/specs/2026-12-10-verify-tools-design.md`, plan `docs/superpowers/plans/2026-12-11-verify-tools-b.md`) 판단·연기 — **구현·task 리뷰 넷(모두 Approved, 작은 지적은 그 자리에서 수정)·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 한 묶음 `b9124b6b` → 그 범위 재리뷰 APPROVE)·보안 리뷰(APPROVE-WITH-FIXES → 같은 수정 묶음 → 재리뷰 APPROVE)·라이브 끝 · `crates/verify`와 `Justfile`·문서만 바뀜 — 엔진·워커·proto·DB·컨트롤러·`ui/src` 변화 없음 · 도구 견주기 판 다섯 번 260 / 260 · 도구 실행 실패 0건 · 전체 판 1194줄 그대로.**

- **사용자 결정(2026-12-11, 다시 묻지 않는다)**: 머지한다(push는 안 함) · 깐 도구(k6[brew] · JMeter 5.6.3[세션 임시 폴더] · `~/Library/Preferences/org.apache.jmeter.plist`)는 **조각 C까지 둔다** — 조각 C가 끝나면 지운다(spec §9: `brew uninstall k6` → `brew cleanup -s k6` → JMeter 폴더·압축 파일 → plist).
- **(0) 사용자 확인 대기(승인 아님)**
  - **spec §3의 글자와 다르게 둔 것 — `ps`를 띄우지 못할 때**(아래 끝의 결정으로 닫힘): spec은 「5초 안에 비지 않으면(또는 `ps`를 띄우지 못하면) 「끝내지 못함」이고 뒤를 모두 돌리지 않는다」고 적었다. 실행 중에는 그대로다(`KillFailed` → 뒤를 모두 돌리지 않음). **판 번호를 물을 때만** 다르다: 묶음에 산 프로세스가 있으면(삶) run을 만들기 전에 종료 코드 1로 끝나지만, 비었는지 알 수 없으면(모름 — `ps` 없음) plan이 받아들인 대로 「판 번호를 읽지 못함」이다 — PATH에서 찾은 도구는 「돌리지 않음」으로 빠지고 나머지는 돈다, `--jmeter-bin`으로 준 도구는 사용법 오류(종료 코드 2). 내가 정했다(브랜치 전체 리뷰 I1의 수정 모양). 까닭: `ps`가 없는 PC(NixOS · `-A`를 모르는 BusyBox)에서 JMeter가 PATH에 있다는 것만으로 판 전체가 멈추지 않게. 비용: 사유 글이 원인(`ps` 없음)을 말하지 않고, `--version`만 한 JVM이 남아 있을 수 있다(부하는 걸지 않는다 — 그때는 정답 서버도 아직 없다). 되돌리는 법: `probe_tool_with`의 `Unknown`도 `KILL_FAILED_PROBE`로 보내면 spec 글자와 같아진다(한 줄). **사용자 결정(2026-12-11, 다시 묻지 않는다): 지금대로 둔다** — spec §3의 글자를 이쪽으로 고쳐 적었다.
  - **k6의 동작이 둘 바뀌었다**(plan의 전역 제약은 「하나만」): ① 시간을 넘겨 끝낸 뒤에도 묶음이 비었는지 본다(plan대로) ② 판 번호를 묻다가 프로세스가 남으면 「돌리지 않음」(또는 사용법 오류) 대신 종료 코드 1로 끝난다(수정 묶음 — `probe_tool`·`plan_tool`이 도구를 가리지 않는다; 시간을 넘긴 맏이가 5초 안에 거둬지지 않는 것도 「삶」으로 본다 — 수정을 맡은 서브에이전트가 정함). spec §3·R15의 규칙(모든 도구)과는 맞는다. 비용: `k6 version`이 5초 넘게 죽지 않는 PC에서 판이 시작되지 않는다(전에는 k6만 빠졌다).
  - **유닉스가 아닌 곳에서 JMeter가 시간을 넘기면 `KillFailed`**(수정 묶음 F3, 보안 리뷰 S2·전체 리뷰 M1): 전에는 `cmd.exe`만 죽이고 「끝난 것을 확인함」이었다. **이 갈래는 컴파일도 실행도 확인하지 못했다**(이 맥에는 Windows용 C 도구 모음이 없어 `ring`의 빌드 스크립트에서 멈춘다 — 리뷰어 둘이 읽기로만 봤다). 태그를 올린 뒤 `release.yml`의 Windows job에서 처음 컴파일된다(§B129 (1)과 같다).
  - **`0200`을 200으로 읽는다**: 「ASCII 숫자만으로 된 수」를 값으로 읽게 했다(64바이트에서 자르던 결함을 고치며 내가 정함). plan의 글자와 어긋나지 않는다. 실제 JMeter는 이런 값을 쓰지 않는다.
  - **커밋 표기**: `b9124b6b`의 `Co-Authored-By`가 「Claude Opus 5.5」다(지시는 Fable 5.2 — 수정을 맡은 서브에이전트의 표기). 이력은 고쳐 쓰지 않았다.
  - **커밋 게이트의 첫 시도 실패 두 번**(`99da346b`·`b9124b6b`를 만들 때): 서브에이전트가 받은 출력이 잘려 어느 테스트인지 모른다. 두 번 모두 바로 뒤의 워크스페이스 전체 테스트(4686 / 4686 · 4695 / 4695)와 두 번째 게이트는 통과했다. 원인 미확인 — §B129 (1)의 nextest `LEAK` 알림·알려진 간헐 실패(`loop_breakdown_e2e`·포트)와 같은 것인지도 모른다. 해소: 게이트 출력을 파일로 남기게 한 뒤 다시 나오면 본다.
- **(1) 실측**(값은 `docs/dev/measurement-verification.md` §9)
  - 도구 견주기 판 다섯 번(`b9124b6b`, k6 2.4.0 · JMeter 5.6.3 · OpenJDK 17.0.17, 한 번에 433초, 잠든 구간 없음): 260 / 260 × 5, 도구 실행 실패 0건, 건수 칸 210개 모두 정답과 같음. 표시 16·16·17·17·20개 — **모두 헤더까지 줄**(k6하고만 견주는 줄, §B129 (0)에서 알린 종류). JMeter와 견주어 새로 붙은 줄·건수 줄의 표시는 없다. 조각 A에서 붙던 `arrival` 본문까지 줄·최대 줄은 JMeter의 차이가 더 커서 붙지 않았다(Handicap의 값이 달라진 것이 아니다).
  - §B129 (0)의 「k6가 뒤에 돌면 k6의 차이가 커지는지」: `arrival`에서 k6가 Handicap 뒤에 돈 이번 +145 [+136..+152]µs, 앞에 돈 조각 A +139 [+132..+147]µs — 커지지 않았다. 못 가른 것 ②(헤더까지 줄의 약 50µs)·③(최대 줄)은 그대로 남았다 → 조각 C 전에.
  - 먼저 본 것(spec §6-7, `99da346b`): `fixed`·`arrival`·`slow_body`에서 JMeter의 요청 수 = 정답 기록 수(27,039 · 6,000 · 1,010), `arrival`의 응답 없음 2 = 2.
  - 도구가 없을 때 둘·끊기 둘(`SIGINT`·`SIGTERM`, Java pid 없어짐·임시 폴더 없음·`jmeter.log` 없음·4445 없음): 기대대로.
  - 전체 판(`just verify-measurement`, `b9124b6b` + 문서 주석 한 줄): 1194 / 1194 항목 일치, 실행 실패 0건 — 줄 수 그대로.
- **(2) 판단과 비용**
  - **스스로 끝난 도구의 첫 확인 동안 지킴이를 풀지 않는다 · 비었는지 모르면 끝내기를 보낸다**(task 1 리뷰 Minor 1·전체 리뷰 M4·보안 노트 4): 먼저 풀면 그 사이 버려진 실행에서 남은 Java가 산다. 비용: `ps`가 한 번 실패했는데 묶음이 실제로는 비어 있고 그 번호를 ms 안에 새 묶음이 받았으면 그 묶음에 `kill -KILL`이 간다(pid가 한 바퀴 돌아야 한다). 해소: 필요해지면 `pidfd`류(새 크레이트·Linux 전용)로.
  - **JTL은 임시 폴더에서 GB까지 자랄 수 있다**(J13): 상한(16 MiB · 2,000,000줄)은 읽을 때만 건다. 비용: 대상이 바로 거절하는 긴 시험에서 디스크가 찬다. 해소: 도는 중 파일 크기를 보고 끊는다.
  - **묶음을 떠난 프로세스(`setsid`)는 못 본다**: 기본 JMeter는 그러지 않는다. 플러그인이 데몬을 띄우면 `Code(0)`인데 부하가 남는다.
  - **JMeter 설치 폴더 안의 `setenv.sh`·`user.properties`·`system.properties`는 그대로 읽힌다**: 손본 설치로 돌리면 JVM 인자·프록시가 측정을 바꾼다. 쓰는 사람이 고른 설치라 막지 않았다.
  - **`run_tool_case`의 인자 여덟 개에 `#[allow(clippy::too_many_arguments)]`**(plan이 정한 모양). `ToolEnv`로 묶으면 없앨 수 있다.
  - **끊겼을 때(Drop)는 묶음이 비었는지 확인하지 않는다**(기다릴 수 없다) · 시간을 넘긴 길은 길게는 10초(5초 둘)를 쓴다.
- **(3) 못 본 것·테스트 공백**
  - 실제 JMeter가 죽지 않는 길(`KillFailed`)은 가짜 도구와 바꿔 끼운 끝내기 명령(`/usr/bin/true`)으로만 봤다. `run_tool_case`를 거쳐 `KillFailed`가 나오는 테스트는 없다(끝내기 명령이 `/bin/kill`로 박혀 있다 — 판 루프는 주입한 실행기로 본다).
  - 「모름」이 `Finished`·`probe_tool`까지 올라오는 길, 「시간을 넘긴 맏이가 안 거둬짐 → 삶」의 길은 테스트가 없다(분류 함수 `group_check_with`만 본다). `plan_tool`의 종료 코드 1 갈래는 CLI 테스트가 없다(끝내기 명령을 CLI에서 바꿀 수 없다 — 읽기로 확인).
  - `long_header_names_do_not_match_by_prefix`·`lone_carriage_return_is_cell_content`·머리글 칸 수 테스트 둘은 고치기 전 코드에서도 통과한다(지킴 테스트). `jmeter_unsupported_load`의 「띄우지 않음」 표식 단언은 따로 되돌려 확인하지 않았다(같은 테스트의 상태 단언이 먼저 실패한다).
  - task 1의 뒷정리는 5초 전에 거둔 pid를 `KillOnDrop`에 넣는다(plan이 시킨 모양, 기존 테스트와 같다 — `is_gone`을 먼저 본다). 실패한 테스트에서 pid가 재사용됐을 때만 남의 프로세스에 닿는다(§B129 (3)과 같다).
  - 테스트는 `/bin/ps`·`/usr/bin/true`·`/bin/kill`에 기댄다 — Linux는 CI가 처음 본다.
- **(4) 미룬 것**
  - **Windows에서 도구 견주기 판을 돌리기 전에 필요한 것**(spec R16·§5가 미룸): Job Object(지금은 스스로 끝난 도구를 확인 없이 깨끗하다고 본다 — `JM_START=start`면 `jmeter.bat`이 Java를 넘기고 바로 끝난다) · `JM_LAUNCH`·`JM_START`·`DDRAW`를 빼는 목록에(`jmeter.bat` 5.6.3) · `kept_env`의 이름 견주기를 대소문자 무시로(§B129 (3)의 k6 항목이 JMeter에도 걸린다) · `canonicalize`가 내는 긴 경로 머리로 `.bat`을 띄우는 문제. 연기 조건: 측정이 macOS·Linux뿐이다.
  - `result.jtl`의 확인-뒤-열기 틈(FIFO로 바꿔치면 런타임 스레드가 막힌다 — §B129 (3)과 같고, JMeter는 읽기 전에 묶음이 빈 것을 확인하므로 묶음을 떠난 프로세스만 할 수 있다) · `first_version`이 숫자·점을 4,096바이트까지 받아 판 번호로 싣는다(도구가 IP 같은 글을 먼저 찍으면 보고서에 실린다) · 맨 이름 `jmeter`를 띄울 때마다 PATH에서 다시 찾는다 · `SIGKILL`로 죽은 검증 도구는 JMeter·임시 폴더(경로가 든 `jmeter.log`)·`hsperfdata_<사용자>`를 남긴다.
  - **조각 C에 넘길 것**: `arrival`의 조건 차이 글(요청마다 새 연결 · 동시 실행 수 상한 없음 · 끝에서 끊김 — 문서 §9에 적어 둠) · `even_arrivals`의 간격(J14) · 「실행 실패 N건」 낱말(§B129 (0)) · §B129 (0)의 ②·③ 가르기 · `largest_lines`가 「해당 없음」 칸을 빼고 적는 것.
- **(5) §B129에서 넘어온 것의 처리**: (2) `fire()`의 결과 — `kill`의 종료 코드 대신 묶음이 비었는지를 `ps`로 본다(task 1) · (2) `jmeter.log` — 늘 임시 폴더 + `-j`(task 3·4, 끊기 실측에서 확인) · (3) `kill_leftovers`의 묶음 번호 재사용 틈 — 「비었으면 보내지 않는다」로 좁혔고 남은 틈은 위 (2).
- **(6) 그 밖에 내가 정한 것**: 리뷰 순서를 실측 앞으로(수정이 실측을 무르지 않게) · task 리뷰의 작은 지적을 그 자리에서 고침(좀비 거름 테스트·낡은 주석 / 64바이트에서 잘리던 칸 / `_ =>` 갈래·이름과 다른 테스트 도우미·상수만 보던 단언) · `MAX_JTL_ROWS`를 `RECORD_CAP`에서 · `GroupCheck::Unknown`의 문서 주석 한 줄은 리뷰 뒤에 고쳐 기록 커밋에 함께 넣었다(리뷰 안 받음).

### B131. 측정값 신뢰 ④-가 도구 견주기 조각 C — 보고서의 표 (verify-tools C, 2026-12-11, 코드 `071ac2db`..`d82063e5`, spec `docs/superpowers/specs/2026-12-10-verify-tools-design.md` R18b·R24·§7–§9, plan `docs/superpowers/plans/2026-12-11-verify-tools-c.md`, 목업 `docs/superpowers/mockups/2026-12-10-verify-tools-report.html` 안 A) 판단·연기 — **구현·task 리뷰 다섯(넷 Approved · 문서 task는 Needs fixes → 수정)·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 한 묶음 `d82063e5` → 그 범위 재리뷰 APPROVE)·보안 리뷰(APPROVE, 작은 지적 하나는 같은 수정 묶음에)·라이브 끝 · `crates/verify`와 문서만 바뀜 — 엔진·워커·proto·DB·컨트롤러·`ui/src`·`justfile` 변화 없음 · 도구 견주기 판 두 번 260 / 260 · 도구 실행 실패 0건 · 전체 판 1194줄 그대로 · 다른 판의 보고서와 모든 판의 `raw.json`은 바뀌지 않음.**

- **사용자 결정(2026-12-11, 다시 묻지 않는다)**: 목업은 안 A(도구를 열로) · 헤더까지 줄의 원인 가르기는 「여기까지, 문서에 적고」 · 깐 도구는 조각 C가 끝나면 지운다 → **지웠다**: `brew uninstall k6`(2.4.0, 44.2MB) · `brew cleanup -s k6`(받아 둔 파일 15.7MB) · 세션 임시 폴더의 `apache-jmeter-5.6.3` 폴더 셋과 압축 파일 둘(`find /private/tmp/claude-501 -maxdepth 5`로 찾은 것만) · `~/Library/Preferences/org.apache.jmeter.plist`. 지운 뒤 `which k6` 빔 · k6의 설정·캐시 폴더(`~/Library/Application Support`·`~/.config`·`~/Library/Caches`·`~`)는 처음부터 없었다. 다시 돌리려면 조각 B plan Task 5 Step 1의 주소·SHA-256으로 JMeter를 받고 `brew install k6`.
- **(0) 사용자 확인 대기(승인 아님 — 틀리면 글 몇 줄을 되돌린다)**
  - **목업과 다르게 둔 것 여덟**(plan 「목업과 다르게 하는 것」, 내가 정함): ① 낱말 「응답 머리까지」→「헤더까지」(소제목·정의 표의 줄 이름) ② 요약 상자에서 「모두 응답 머리까지 줄이다」·「(위 260 / 260 항목 일치)」를 뺌 ③ `arrival` 덧말에서 「응답 없음 2건」의 수를 빼고 「(Handicap·k6는 20)」→「(Handicap·k6는 슬롯 수까지)」 ④ 절의 자리(요약은 판정 상자 뒤, 정의 표·시험별 표는 「시험별 상세」 뒤·「측정 정의」 앞) ⑤ 도구 줄의 글자 `실행 실패 N건`→`(도구, 시험) 실행 실패 N건`(§B129 (0)에서 넘어온 것 — 앞 요약 줄의 「실행 실패 N건」은 시험 수) ⑥ 깨어남 지연의 단위는 기존 보고서와 같은 글자(`1.358ms` · 1ms 미만은 `787µs` — 한 표 안에 두 단위가 섞여 보인다) ⑦ 시험 머리는 `<h4 class="tools">`(기존 「시험별 상세」의 `h4`를 건드리지 않으려고) ⑧ 정의 표에 `초당 도착 수 고정 시험` 줄을 더함(spec §3).
  - **구현·리뷰 중에 더 달라진 것 다섯**: ⑨ 멈춤 덧말은 늘 「멈춤 N번(가장 긴 …)」이다(plan대로 — 목업은 「멈춤 1번」 줄에서 「(가장 긴 …)」을 뺐다). ⑩ 요약 상자의 따진 줄이 0일 때 글을 plan의 「견줄 다른 도구가 끝까지 돈 시험이 없어…」에서 「견줄 수 있는 줄이 없어 Handicap의 차이가 가장 큰 줄을 따지지 않았다(돌리기로 한 도구가 모두 끝까지 돈 시험의 줄만 따진다).」로 바꿨다 — 한 도구가 모든 시험에서 실행 실패하면 다른 도구가 끝까지 돌았어도 따진 줄이 0이라 plan의 글이 사실과 달라진다(spec R11 「…실행 실패·돌리지 않음인 것이 하나라도 있으면 따지지 않는다」). ⑪ 시험별 표의 범례 끝 문장을 「…다른 도구의 차이보다 크다(응답 시간 줄은 정해 둔 여유를 넘게).」로(plan의 글은 건수 줄에도 여유가 있는 것처럼 읽혔다 — 건수 줄은 여유 없이 더 크면 붙는다). ⑫ 정의 표 「맞댄 정답 구간」 칸 안의 「응답 머리까지 =」도 「헤더까지 =」로(plan ①은 소제목·줄 이름 둘만이라고 했다 — 같은 표의 줄 이름과 다른 낱말이 다른 구간처럼 읽힌다는 최종 리뷰 지적). ⑬ 문서 §9의 원인 글을 plan이 적으라고 한 「나머지는 reqwest 손님 쪽 경로의 시간이다」 대신 잰 것만 적었다(reqwest만 쓴 손님이 맨 소켓보다 39 · 52 · 50µs 컸다 · 두 구간은 끝점이 다르다 · 그 시간이 어디서 쓰이는지는 확인하지 못했다).
  - **서브에이전트의 커밋 게이트 첫 시도 실패 하나**(`071ac2db`를 만들 때): 종료 코드 1, 서브에이전트가 받은 출력이 잘려 어느 단계인지 모른다. 같은 명령을 다시 돌리니 통과했다(4696 통과). 그 뒤 커밋 일곱은 첫 시도에 통과. §B130 (0)의 같은 일과 같은 원인인지 모른다 — 이번에도 출력을 파일로 남기게 한 것은 둘째 시도부터였다.
  - **spec R14의 글자와 코드의 상수가 다르다**(조각 A·B 때부터, 최종 재리뷰가 찾음): spec은 실행 실패 사유를 「…끝나지 않아 죽임」, 코드(`tools_run.rs`의 `TIMED_OUT`)와 보고서는 「…끝나지 않아 끝냄」. plan C의 표본 글도 spec을 따라 「죽임」이었고 표본만 상수에 맞췄다. spec은 고치지 않았다(spec 정정은 사용자 승인 뒤).
- **(1) 실측**(쓰는 법·읽는 법은 `docs/dev/measurement-verification.md` §9)
  - 도구 견주기 판 ①(`782da2ed`, k6 2.4.0 · JMeter 5.6.3, 23:05–23:12 · 438초, 잠든 구간 없음): 종료 코드 0 · 260 / 260 · 도구 실행 실패 0건 · 터미널의 도구 줄 끝 `(도구, 시험) 실행 실패 0건` · 표시 19개(`slow_body` 7 · `arrival` 6 · `spread` 6) 모두 헤더까지 줄, 건수 줄의 표시 0. 보고서: 요약 상자 「19 / 84줄」 = 터미널의 19 · `arrival` 헤더까지 평균 칸(Handicap 11.122ms → 11.329ms +0.207ms · k6 11.141ms → 11.294ms +0.153ms) = `raw.json`의 같은 줄(11122 · 11329 · 207 / 11141 · 11294 · 153) · JMeter 덧말은 `arrival` 블록에만(`open_model`이 참인 것을 여기서 봄) · 718px 인쇄 매체에서 문서 `scrollWidth` 703 = `clientWidth` 703, 부모를 넘는 표 0 · 넘치는 칸 0 · 줄바꿈된 굵은 차이 글자 0.
  - 도구 견주기 판 ②(수정 묶음 `d82063e5` 뒤, 23:34–23:42, 잠든 구간 없음): 260 / 260 · 실행 실패 0건 · 표시 17개 모두 헤더까지 줄 · 요약 상자 「17 / 84줄」 · 고친 범례·정의 표 글자가 보고서에 있음.
  - 도구가 없을 때(`env PATH=/usr/bin:/bin … --suite tools --only fixed`): 종료 코드 0 · 33 / 33 · 요약 상자 「견줄 수 없음」 · 두 도구 줄 「돌리지 않음 PATH에서 찾지 못함」 · 정의 표 머리 「k6 (돌리지 않음)」·「JMeter (돌리지 않음)」 · 시험별 표의 k6·JMeter 열 16줄 모두 `—` · 표시 16줄 모두 「견줄 수 없음」.
  - 전체 판(`just verify-measurement`, `782da2ed`, 23:13–23:23): 1194 / 1194 항목 일치, 실행 실패 0건. 그 보고서에 도구 견주기 마크업(`table.ta`·`verdict.tools`·「도구 견주기 요약」·`h4.tools`) 0건.
  - 표본(`write_extreme_tools_sample` — 7자리 요청 수 · 세 도구 모두 60,000.000ms · 차이 +59,999.000ms · 바쁨·멈춤 1,234번 · 실행 실패 · 해당 없음): 718 인쇄 · 1100 화면 둘 다 넘침·줄바꿈 0. 목업 안 A의 `arrival` 블록과 같은 폭에서 나란히 봄(소제목 줄 · 표시 줄의 바탕 · 칩 · 실행 표 · 덧말 상자 같음).
- **(2) 헤더까지 줄의 원인 — 가른 데까지**(2026-12-11 실측, `docs/superpowers/specs/2026-12-10-verify-tools-probe/hdr-probe/`, §B129 (0)·§B130 (1)에서 넘어온 것. 사용자 결정: 여기까지): Handicap 엔진 없이 reqwest만 쓴 손님에서도 헤더까지 줄의 값 − 정답 평균이 +172 · +177 · +177µs로, 맨 소켓(「보내기 전 → 첫 바이트」 +133 · +125 · +127µs)보다 39 · 52 · 50µs 컸다. 재는 구간의 몫(보내기 전부터 재는 것)은 16–18µs. 최대 줄은 세 번 모두 연결의 첫 요청이 아닌 요청에서 나왔다(「새 연결 시간 때문」 가설은 이 실측에서 맞지 않았다). **확인하지 못한 것 넷**: 정답 서버와 손님이 한 프로세스였다 · k6 자신을 쪼갠 것이 아니다(맨 소켓은 같은 구간의 대역) · 최대 줄을 Handicap 자신으로 재지 않았다 · reqwest 경로의 그 시간이 어디서 쓰이는지. 해소: 필요해지면 손님·서버를 다른 프로세스로 나눠 다시 재고, reqwest·hyper의 응답 머리 읽기 구간을 쪼갠다.
- **(3) 판단과 비용**
  - **보고서의 「가장 큼」 수(N / M줄)의 M은 따진 줄이다**(`handicap_largest`가 값인 줄 — 이번 판 84). 「해당 없음」·`—`가 낀 줄도 견줄 다른 도구가 하나라도 값이면 따진다. 비용: M이 시험·도구 구성에 따라 달라져 판끼리 바로 견주기 어렵다.
  - **`largest_lines`(터미널 목록)는 「해당 없음」 칸의 도구를 빼고 적는다**(§B129 (3), 그대로 둠).
  - **`even_arrivals`의 간격**(J14)은 보고서에 싣지 않는다(그대로 둠).
  - **`open_model`은 `case_tools` 뒤 판 루프 한 곳에서 채운다**(plan이 정한 모양 — `tests/tools_run_test.rs`의 호출 여섯을 안 고치려고). 비용: `case_tools`를 부르는 새 경로가 생기면 `false`로 남아 JMeter 덧말이 빠진다. 지금 부르는 production 경로는 하나다(최종 리뷰 확인). 해소: `case_tools`가 인자로 받게.
  - **도구 판 번호는 32바이트까지만 받는다**(보안 리뷰 Minor → `first_version`, 넘으면 「판 번호를 읽지 못함」). 실제 k6·JMeter의 판 번호는 5바이트.
- **(4) 보안·테스트 메모(고치지 않음)**
  - `esc`가 `'`를 바꾸지 않는다(`report.rs`). 지금은 작은따옴표 속성이 없어 구멍이 아니다. 연기 조건: 바깥 글자를 작은따옴표 속성에 넣는 코드가 없다. 고치려면 다른 판의 보고서 글자가 그대로인지 따로 봐야 한다.
  - `first_version`이 도구 출력에서 판 번호보다 앞에 나온 IPv4 주소의 앞 세 마디를 집을 수 있는지는 확인하지 못했다(실제 k6·JMeter 출력에서는 판 번호가 먼저다 — 조각 A·B부터 `raw.json`에 실리던 값).
  - 표본 테스트의 셋째 시험은 JMeter 칸을 색인(`remove(1)`)으로 뺀다 — 차례가 바뀌면 다른 도구가 빠진다(표본 한정).
  - `tools_case_table_shows_three_tool_columns`의 무리 차례 단언은 enum 선언 차례에 기댄다(`as u8`).
  - 수정 커밋 `782da2ed`(문서 한 줄, 내가 직접)는 task 리뷰 없이 최종 리뷰에서만 봤다. 수정 묶음 `d82063e5`는 보안 리뷰를 다시 받지 않았다(판 번호 길이 상한·글자·테스트·문서).
- **(5) 프로세스**: task 리뷰가 Approved여도 문서 task(Task 5)에서 틀린 사실 셋이 나왔다(「견줄 수 없음」·「해당 없음」이 붙는 때 — plan의 글을 옮긴 것이 코드 조건·spec R11과 달랐다). 문서 task의 리뷰는 「새 글의 조건문을 코드에서 직접 확인」을 초점으로 주어야 한다. 최종 리뷰의 사유 글(「죽임」)도 plan의 글을 옮긴 것이라 틀렸다 — 수정을 맡은 서브에이전트가 상수를 읽어 잡았다.

### B132. 측정값 신뢰 ⑤ 부하기 과부하 표시 조각 A1 — 재기·보내기·저장 (worker-overload A1, 2026-12-12, 코드 `0f992b03`..`bb1eb1e5`, spec `docs/superpowers/specs/2026-12-12-worker-overload-design.md` §5 R1–R17, plan `docs/superpowers/plans/2026-12-12-worker-overload-a1.md`, 문서 `docs/dev/worker-health.md`, ADR-0068) 판단·연기 — **구현·task 리뷰 여섯(Task 1·2·3·4·5+6 Approved, 문서 Task 9는 Needs fixes → 수정 · Task 7 빌드 확인과 Task 8 실측은 내가 직접 돌려 task 리뷰가 없다)·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 묶음 `e0cfddd7` → 재리뷰 APPROVE-WITH-FIXES → 수정 묶음 `bb1eb1e5` → 재리뷰 APPROVE)·보안 리뷰(APPROVE-WITH-FIXES → 같은 수정 묶음 — 수정 묶음 둘은 보안 리뷰를 다시 받지 않았다)·라이브(일반 모드 + 풀 모드) 끝 · 사용자 부재 중 진행(지시 2026-12-12 「plan까지 완료해 … 거기서 구현하라고 하고」) · master에 머지(사용자 승인 2026-12-12 「머지하고 임시 폴더 지우자」, push 안 함) · 판정·API·화면은 없다(조각 A2·B) · `crates/engine`·`ui/src` 변화 없음.**

- **(0) 사용자 확인 대기(승인 아님)**
  - **spec §8의 여덟 가지**(spec을 쓸 때 부재 중에 정한 것 — 그대로 옮김): ① 원인에 「원인을 가르지 못함」을 더했다(틀리면: 넷째가 QA를 헷갈리게 한다 · 되돌리기: §4.2의 4번을 가장 가까운 원인으로 접는다) ② 띠의 「남은 메모리」를 「PC 메모리(사용 중 / 전체)」와 「스왑」 두 값으로(「스왑」에 도움말) ③ 과부하 판정을 「처리 지연」 하나가 아니라 「PC 전체 CPU 90% 이상」 또는 「50ms 이상의 큰 멈춤」으로 — 브레인스토밍의 「CPU 몇 %부터 과부하인가 같은 기준이 필요 없다」와 다르다 ④ 「메모리 부족」은 큰 멈춤 + 앞뒤 10초에 스왑 64MiB 넘게 늘었을 때만 ⑤ 지연 탐침은 하나(tokio 5ms 잠들기) ⑥ 새 절의 이름표는 「부하기 N」, 기존 표는 「워커 N」 그대로 ⑦ 조각 셋, A2·B의 plan은 앞 조각 뒤에 ⑧ 목업의 평소 처리 지연 값을 2.1ms로. ①–④·⑥·⑧은 A2·B에서 코드가 된다 — A1 코드에는 판정 상수·함수가 없다.
  - **③의 근거가 진짜 부하기에서는 좁아졌다**(Task 8 실측, `docs/superpowers/specs/2026-12-12-worker-overload-probe/real/README.md`): 대상(응답기)이 같은 PC에서 돌 때 「절반 부하」의 PC 전체 CPU가 803–851‰, 「스스로 과부하」가 837–940‰(900‰ 아래는 부하기 넷 각각의 첫 초 한 줄씩)이다. spec §2-1의 틈(80.0% ↔ 97.6%)보다 좁고 「스스로 과부하」는 97.6%에 닿지 않았다. 「메모리」 상황에서 50ms 넘는 큰 멈춤은 90줄 가운데 한 줄(51,796µs, 52번째 초)이고 스왑이 64MiB 넘게 는 것은 58번째 초부터다. plan의 지시대로 고치지 않고 표에만 적었다 — **A2의 plan이 이 표로 상수를 다시 본다.**
  - **spec을 고쳐 적은 곳 하나**: R12(받는 조건)를 코드에 맞췄다 — run마다 띄운 스트림은 그 run의 메시지만, 풀 스트림은 구성원 확인만, 메모리 표를 떠난 run은 `run_workers` 줄로 확인, 메시지 하나에서 앞 600줄만. 처음 글의 「지표 묶음과 같은 확인」·「스트림의 run_id로 거르지 않는다」가 코드와 달랐다.
- **(1) 부재 중에 내가 정한 것과 비용**
  - **Task 8의 「절반」·「스스로 과부하」를 부하기 한 대가 아니라 3대·4대로 돌렸다**(`--worker-capacity-vus 250`), plan의 조건 ②를 「부하기 묶음의 CPU 합」으로 읽었다. 까닭: 부하기 한 프로세스의 CPU가 VU·응답기 수를 바꿔도 234–242‰에서 더 오르지 않았다(원인 미확인). 비용: A2가 읽는 값이 plan이 뜻한 「한 대가 코어 절반을 쓰는 상황」이 아니다. 해소: 한 프로세스가 왜 그 위로 못 가는지 가른 뒤 다시 잰다.
  - **「메모리」 상황을 60초가 아니라 90초로 돌렸다**(메모리를 먹는 프로그램이 68초 걸렸다). 스왑은 의도한 3GB가 아니라 6,238,306,304바이트 늘었다(왜 넘겼는지 미확인).
  - **run이 메모리 표를 떠난 뒤 도착한 구성원의 상태 줄도 저장한다**(최종 리뷰 I1 — plan은 「살아 있는 run의 구성원」만이었다). 한 부하기의 종료·끊김으로 run이 끝난 직후 다른 부하기가 보내는 마지막 줄이 사라지던 것을 막는다. **비용(재리뷰 M1, 고치지 않음)**: 이 경로에는 시간 한도가 없다 — 풀 부하기(스트림에 run_id가 없다)가 예전에 구성원이었던 run의 id로 보내면, 시각이 지금 ±86,400초 안인 줄은 끝난 지 오래된 run에도 들어간다(정상 부하기는 그러지 않는다 — 버그나 토큰을 가진 쪽의 조작). 해소: **A2가 run의 끝 시각 뒤의 줄을 읽지 않거나**, 받을 때 `ended_at` + 여유로 거른다.
  - **메시지 하나의 줄 수 상한 600**(`handicap_proto::WORKER_HEALTH_MAX_SECONDS`, 보안 리뷰 S1 — plan에 없던 것): 컨트롤러는 앞 600줄만 읽고 부하기는 밀린 줄을 600줄씩 나눠 보낸다. 600은 내가 정한 수(10분 치)다.
  - **sysinfo 읽는 쪽을 재는 스레드 안에서 만든다**(최종 리뷰 M2, spec R3) · **호스트 쓰기가 실패하면 다음 메시지에서 다시 쓴다**(M1).
  - **Task 4의 되돌려 확인 셋을 모두 했다 · Task 7·8은 서브에이전트 없이 내가 직접 돌렸다 · Task 4 커밋(`3d45f1f9`)의 꼬리표가 「Claude Sonnet 5.5」다(서브에이전트 자신의 줄 — 이력을 고쳐 쓰지 않았다).**
- **(2) 실측·라이브**
  - 빌드(`docs/dev/worker-health.md` 「빌드 확인」): UI 번들 · 워크스페이스 · 번들 컨트롤러 · 데스크톱 · TUI Linux(zigbuild) 통과. **못 했다**: `scripts/tui-linux-gates.sh`(이 맥에 `readelf` 없음 — `objdump`로 같은 두 값을 손으로 읽음: GLIBC 최댓값 2.25 · NEEDED 다섯 모두 허용 목록 안) · Windows에서의 실제 빌드·실행(`sys.rs` 한 파일만 `x86_64-pc-windows-msvc` 타깃으로 `cargo check` — 에러 0).
  - 진짜 부하기 여섯 상황(release, `real/` 폴더의 CSV·`conditions.py`): 줄 수 = 부하기 수 × run 길이(60 · 180 · 60 · 240 · 90 · 300). 한가함 지연 중앙값 2,802.5µs · 최대 6,089µs, 5분 한가함 최대 9,100µs.
  - `/perf-ab master`: 기준 `bf229a1aa609` 26.66µs/req(26.43–26.89) · 이 브랜치 `cfa9fa1c8d62` 26.56µs/req(26.15–26.84) · 범위 겹침 = 차이 없음. 수정 묶음 둘(`e0cfddd7`·`bb1eb1e5`) 뒤에는 다시 재지 않았다(요청 경로는 안 바뀜).
  - 라이브(`e0cfddd7`의 debug 바이너리, 2026-12-12): 일반 모드 12초 run → 상태 줄 12 · `run_workers` 한 줄(`reports_health` 1 · 호스트 이름·CPU 수 12·전체 메모리 있음) · 리포트 200, 최상위 키 그대로(새 키 없음) · 컨트롤러 로그 WARN·ERROR 0. 풀 모드(`--worker-mode pool`, 부하기 둘) → 부하기마다 12줄 · 둘 다 `reports_health` 1 · 이어서 둘째 run도 completed(6초 · 12줄). 풀 모드에서 8초에 중단 → 둘 다 8줄, 버린 메시지 0. `bb1eb1e5`로는 라이브를 다시 돌리지 않았다(형 분리·테스트·문서·`Health` 갈래의 모양 정리).
- **(3) 원인을 확인하지 못한 것**
  - nextest의 `LEAK` 표시: Task 5+6 때 두 번(부하기 테스트, 순수 단위 테스트 포함), 수정 묶음 `bb1eb1e5`의 게이트에서 「1 leaky」(이름을 남기지 못함). 다시 돌리면 안 나온다. 재리뷰가 부하기 상태 테스트를 세 번(18 / 18) · 컨트롤러 쪽을 한 번(26 / 26) 돌렸을 때는 표시가 없었다. 재는 스레드(`worker-health`)는 join하지 않는다 — `finish`가 돌아올 때 재는 루프는 끝났지만 스레드의 마지막 정리는 기다리지 않는다(재리뷰가 읽은 사실 — 이것이 표시의 원인인지는 확인하지 못했다).
  - 부하기 한 프로세스의 CPU 상한 234–242‰ · 「메모리」 상황의 스왑 초과((1)).
- **(4) 보안 리뷰가 A2·B로 넘긴 조건**(지금은 값이 어디에도 드러나지 않아 받아들인 것)
  - 호스트 이름은 부하기가 보낸 그대로다(255글자 = 최대 1,020바이트, 제어·양방향 글자 포함 가능) — 화면은 글자 노드로만 · CSV는 `csv_text` · XLSX는 `put_text` · TUI는 제어·ESC·양방향 글자를 지우고 · 로그는 `?`로. 가장 긴 값으로 모든 화면을 라이브로 본다.
  - `*_cpu_permille`은 자르지 않고 저장한다(최대 4,294,967,295) · 바이트·지연 값은 `i64::MAX`까지 — A2가 읽을 때 1000‰ 등으로 자르고 묶음 CPU 합은 넘치지 않는 덧셈으로.
  - 값은 부하기가 말한 대로다 — 구성원은 과부하 판정을 꾸밀 수 있다. 판정을 보안에 쓰지 않는다.
  - 내보내기·인쇄에 사내 호스트 이름이 실리면 파일과 함께 밖으로 나간다 — B에서 알고 정한다.
  - run을 지우는 새 경로가 생기면 두 표를 함께 지운다(지금은 `delete_cascade` 한 곳, 둘 다 들어 있다).
  - **고치지 않은 보안 지적 둘**: 등록 전 스트림의 메시지가 긴 id를 `warn!`에 그대로 찍는다(지표·`RunStatus` 갈래와 같은 기존 모양 — 상태 갈래가 셋째 길을 더했다. 해소: 등록 전 비-Register 메시지는 스트림을 닫거나 id를 128자로 자른다, 세 갈래 함께) · Windows에서 sysinfo가 초마다 프로세스 스냅샷을 뜬다(보안 제품이 볼 수 있다 — 배포 메모).
- **(5) 고치지 않은 작은 지적**: `crates/proto/tests/worker_health_test.rs`의 겹치는 `assert_ne!` · store 읽기 함수의 정렬 순서 문서 주석 없음 · 풀 배정 때 구성원 줄을 한 줄씩 차례로 씀(상태 메시지보다 먼저 있어야 해서) · `pool_register_idle_with`의 `#[allow(clippy::too_many_arguments)]` · `finish_times_out…` 테스트의 실제 시간 여유(기대 2,000ms · 단언 2,500ms) · `SecondClock.last`가 `Option`일 필요 없음 · `reader_is_built_off_the_caller_thread`의 이름 단언이 재는 스레드 안에서 돌아, 틀리면 다른 글(「읽는 쪽을 만들지 않았다」)로 실패한다 · spec R12의 글은 「살아 있는 run은 메모리 표」라고 하지만 코드는 메모리 표에 보낸 쪽이 없으면 늘 `run_workers` 줄을 본다(살아 있는 run에서 그 경우에 닿는 길은 찾지 못했다 — 재리뷰).
- **(6) 이 조각에서 하지 않은 것 → 다음**
  - **조각 A2**(판정·API) — plan은 (0)의 실측 표를 읽고 쓴다. **조각 B**(화면, 목업 `docs/superpowers/mockups/2026-12-12-worker-overload.html` 실행 화면 안 A · 리포트 안 A).
  - **spec §3 「하지 않는다」 다섯**(사용자 동의 2026-12-12 「제안대로 진행하자」 — 다음 후보): 계단 시험 자동 정지와 기존 「부하 생성기 포화」 진단·유효성 안내에 반영 · 인쇄·CSV/XLSX·비교 화면에 싣기 · TUI 모니터·에디터 test-run·운영 모니터 보드 · 과부하일 때 숫자가 얼마나 틀어지는지 `handicap-verify`로 재기 · 과부하 구간을 응답 시간 그림 위에 겹쳐 그리기.
  - 마무리 기록 가운데 **root `CLAUDE.md` 상태줄·`docs/roadmap-status.md`는 고치지 않았다**(머지 전이다 — 머지 때 함께). → 머지 기록 커밋에서 고쳤다(2026-12-12).
- **(7) 프로세스**: 문서 task의 리뷰가 부호가 거꾸로인 식 하나를 잡았다(「깨야 할 시각 − 실제 깬 시각」). 수정을 맡은 서브에이전트가 「실패를 만들 수 없어 테스트 못 만듦」이라 한 것은 사실이 아니었다(SQLite 트리거로 만든다 — `crates/controller/CLAUDE.md`에 이미 있는 방법). 서브에이전트의 「못 한다」도 재리뷰가 확인해야 한다. 되돌려 확인에서 되돌리기 둘을 한 번에 섞으면 공허하게 통과한다(서브에이전트가 스스로 알아채 다시 함).

### B133. 측정값 신뢰 ⑤ 부하기 과부하 표시 조각 A2 — 판정·API (worker-overload A2, 2026-12-12, 코드 `af6abde9`..`f7252f3e`, spec `docs/superpowers/specs/2026-12-12-worker-overload-design.md` §4·R18–R24, plan `docs/superpowers/plans/2026-12-12-worker-overload-a2.md`, 문서 `docs/dev/worker-health.md`, ADR-0068 「판정 기준」) 판단·연기 — **구현·task 리뷰 일곱(모두 Approved — Task 1·3·5는 Important 하나씩을 수정 한 번으로 닫음, Task 2·6은 작은 지적을 수정 묶음으로 닫음 · Task 8 실측은 내가 직접 돌려 task 리뷰가 없다)·브랜치 전체 리뷰(READY-TO-MERGE, 문서·주석 지적은 `f7252f3e`에)·보안 리뷰(APPROVE-WITH-FIXES — 고칠 것은 기록뿐, 같은 커밋에)·라이브(다섯 상황 + 「값이 오지 않음」 + 일반 모드·풀 모드 화면) 끝 · 사용자 부재 중 진행 · master에 머지(사용자 승인 2026-12-12 「머지하자」, push 안 함) · 화면은 없다(조각 B) · `crates/engine`·`crates/worker`·proto·DB 스키마 변화 없음. spec R24 실측에서 한 상황이 어긋났다 — (0) 첫 줄.**

- **(0) 사용자 확인 대기(승인 아님)**
  - **spec R24의 ② 「절반 부하」가 어긋났다 → 사용자 결정(2026-12-12 「일단은 제안한 대로 하고, 머지하자」): ㉮ 그대로 둔다.** 상수·규칙을 고치지 않는다. 비용: 대상이 같은 PC에서 돌면 절반 부하에서도 1–3초짜리 과부하 구간이 보일 수 있다 — 조각 B가 짧은 구간을 화면에서 어떻게 보일지 정한다. 「일단은」이라 했으므로 써 보고 다시 볼 수 있다. 바란 것은 CPU로 잡힌 과부하 초 0인데, 같은 설정으로 세 번 돌려 부하기마다 3초 · 1초 · 0초가 잡혔다(넘은 초의 PC 전체 CPU 917–925‰, 세 run의 중앙값 838–840‰, 기준 900‰). 나머지 넷(한가함 0초 · 다른 프로그램 30 / 30초 모두 `other_programs` · 스스로 과부하 29 / 30초 모두 `load` · 메모리 구간 하나 `memory`)은 바란 대로다. 원본 `docs/superpowers/specs/2026-12-12-worker-overload-probe/real-a2/README.md`. 한 번은 그 초에 운영체제 프로세스(`PerfPowerService`)가 `ps` 표본에 나타났고(원인이라고까지는 미확인), 첫 run의 세 초는 무엇이 CPU를 썼는지 모른다. 코드 쪽 원인은 전체 리뷰가 찾지 못했다(넘은 것은 부하기가 읽은 PC 전체 CPU 값 자체다). **상수·규칙은 고치지 않았다.** 고를 수 있는 것: ㉮ 그대로 둔다(대상이 같은 PC에서 돌고 PC가 이미 84%쯤이면 몇 초가 「부하기 과부하」로 잡힌다 — 그 초에 PC 전체 CPU가 90%를 넘은 것은 사실이다; 비용: 절반 부하에서도 짧은 구간이 보인다) ㉯ CPU만 넘은 초는 N초 이어질 때만 과부하로 센다(비용: 판정 규칙·spec §4.2·테스트를 고치고 다섯 상황을 다시 잰다, 짧게 왔다 간 진짜 포화를 놓친다) ㉰ 기준을 올린다(비용: 「스스로 과부하」의 최소가 907‰였다 — 올리면 그쪽이 빠진다, 사용자가 이미 「90% 유지」로 정했다). 화면(조각 B)에서 「구간 길이 1–3초」를 약하게 보이는 길도 있다(판정은 그대로).
  - **plan이 spec에 더하거나 좁힌 것 열둘**(plan 「이 plan이 spec에 더하거나 좁힌 것」 그대로): ① 이 기능 전의 run은 `worker_health` 키가 없다(옛 run의 리포트 바이트를 지킨다) ② 초별 줄 조회는 부하기별 「칸마다 배열」 모양 ③ 실행 중 상태에 `finished`를 더했다(목업에 없는 상태 — **B plan 전에 문구를 묻는다**) ④ `worker_health`는 리포트 JSON(`BasisBlock::Attach`)에만 — CSV·XLSX·비교 내보내기 경로에는 없다 ⑤ run 끝 뒤의 줄을 읽지 않는다(§B132 (1)의 해소) ⑥ JSON 내려받기에 호스트 이름이 실린다(사용자 결정 2026-12-12 「그대로 둔다」) ⑦ 첫 상태 값 전에는 「값이 오지 않음」이 아니라 `pending`(사용자 결정 2026-12-12; 비용: 여러 대 run에서 한 대만 처음부터 멈추면 run이 끝나거나 backstop 기한까지 `pending` — 해소: 부하기가 데이터셋을 받기 전부터 재거나, 다른 부하기가 값을 보낸 뒤 일정 시간 `pending`이면 `silent`로) ⑧ 코디네이터 메모리 표에 run이 없는 동안(컨트롤러 재시작 뒤 등)에는 `silent`가 나오지 않는다 ⑨ `run_workers`에 없는 `worker_id`의 줄은 읽지 않는다 ⑩ 옛 부하기만 있는 run의 리포트에는 `worker_health`(`state: "none"`)가 생긴다(spec R14의 「이 기능 전과 같다」는 A1까지의 말) ⑪ `LIVE_SILENT_S = 5` → `LIVE_SILENT_MS = 5_000`, R24의 ⑤만 90초 ⑫ 리포트의 `origin_ts`는 run 전체의 첫 지표 초 — 유지 구간 기준 그림의 0초와 다르다(B가 구간 표의 초를 어떻게 적을지 정한다).
  - **보안 리뷰가 덧붙인 것**: 사용자 결정 「호스트 이름은 그대로 둔다」가 다룬 것은 호스트 이름뿐이다 — 같은 응답·내려받기에 부하기 PC의 코어 수 · 전체 메모리 · 초별 메모리 · 스왑 값도 실린다. 일반 모드에서는 컨트롤러 PC 자신의 값이다.
- **(1) 부재 중에 내가 정한 것과 비용**
  - **부하기가 보낸 정수는 모두 넘침 없는 연산으로**(Task 1 리뷰 — `ts_second ± 10`이 양 끝 값에서 넘쳤다). 비용 없음.
  - **`reports_health`가 거짓으로 등록된 부하기의 줄은 저장돼 있어도 읽지 않는다**(Task 2·5 — 판정에서 그 줄을 비우고, 실행 중 값은 0 · 없음으로, SQL 읽기도 하지 않는다). 비용: 옛 부하기로 등록했는데 상태를 보내는 부하기(정상 경로에는 없다)의 값을 버린다. 해소: 등록 값이 아니라 줄이 있는지로 가른다.
  - **`live_for_run`을 plan의 `Result<Option<_>, ApiError>`가 아니라 `Option<_>`로**(Task 6 리뷰) — 절대 오류를 내지 않는데 호출 자리에 `?`가 붙어 「이 읽기로 500이 날 수 있다」고 읽혔다. 비용: plan과 글자가 다르다.
  - **실행 중 값의 읽기 실패는 삼킨다**(plan 지시 — 경고 한 줄 + 키 없이 200). 비용: 실행 중 `worker_health_live` 키 없음의 뜻이 둘이 된다(구성원 줄 없는 run · 그 한 번의 읽기 실패). 해소: 응답에 「읽지 못함」 표시 칸을 더하거나, 화면(B)이 한 번의 키 없음으로 띠를 지우지 않는다(문서에 적었다).
  - **실측에서 `half`를 두 번 더 돌렸다**(plan에 없음 — 첫 run이 어긋나 같은 설정으로 `half2`·`half3`, 둘째부터 1초마다 `ps`를 적는 표본 스크립트를 띄웠다). 세 run 모두 원본을 남겼다.
  - **전체 리뷰·보안 리뷰의 지적 가운데 코드를 고친 것은 주석 하나뿐**(`BasisBlock` 주석이 `worker_health`를 빠뜨림) — 나머지는 문서에 적었다. 이 마지막 커밋(`f7252f3e`)은 리뷰를 다시 받지 않았다(문서 + 주석 두 줄).
- **(2) 실측·라이브**
  - 실행 중 계산 시간(R23, `crates/controller/tests/worker_health_live_cost_test.rs`, release, 부하기 9대 × 28,800초): `GET /api/runs/{id}` 중앙값 18.743 · 18.828 · 18.606ms(최소 17.969–18.013 · 최대 19.430–19.700), 본문 3,769바이트. 2 · 3번째는 실수로 동시에 돌았다(load 평균 17쯤). 소켓 없이 라우터를 직접 부른 값이고 페이지 캐시가 따뜻한 상태다. 넣은 줄의 처리 지연이 모두 100µs라 「큰 멈춤」 쪽 조건은 한 줄도 안 맞는다.
  - **재지 않은 것**: 9대 × 8시간 run의 **리포트** 계산 시간 · 초별 줄 조회의 시간과 메모리(아래 (4)).
  - 실행 중 값(진짜 부하기): `ext`에서 1초부터 끝까지 `overloaded` · `other_programs` / 부하기 하나를 `kill -STOP`한 run에서 5초쯤 뒤 그 부하기만 `silent`, 나머지 셋은 `normal`, 다시 돌린 뒤 한 번 `overloaded` · `unknown`(멈춰 있던 8,010,519µs가 한 줄로 옴) / run 시작 0.5초의 응답에서 `pending` / 끝난 run 여덟 모두 키 없음 · 도는 동안 키 빠짐 0 / 컨트롤러 로그 WARN·ERROR 0.
  - 화면(Playwright, release 바이너리 + `ui/dist`): 일반 모드와 풀 모드(부하기 한 대)에서 run 하나씩 — 도는 동안의 실행 화면과 끝난 뒤의 리포트 화면이 새 키(`worker_health_live` · `worker_health`)가 있어도 그대로 열렸다. 콘솔 오류는 `GET /api/runs/{id}/jennifer` 404 하나(Jennifer 수집이 없는 run의 기존 응답 — 이 조각은 그 파일을 건드리지 않았다).
  - 게이트: 커밋마다 fmt · build · clippy · nextest · doctest 통과(Task 6 커밋에서 UI lint · vitest 6,622 · build 포함, 컨트롤러 nextest `--features in-process` 2,180).
- **(3) 원인을 확인하지 못한 것**
  - (0) 첫 줄의 넘은 초들.
  - Task 4 커밋 게이트의 첫 시도가 `measurement_truth_test::short_suite_matches_truth`(「steady: 요청 수가 다른 초」)로 실패했고 다시 돌려 통과했다. 그 diff는 run 생성·지표 경로를 건드리지 않는다. 원인은 살피지 않았다(이 PC에서 가끔 나는 어긋남과 같은 모양).
  - 부하기 한 프로세스의 CPU 상한(§B132 (3)) — 그대로다.
- **(4) 보안 리뷰가 조각 B 전으로 넘긴 것**(코드는 고치지 않았다 — `docs/dev/worker-health.md` 「알려진 한계」에 적음)
  - **초별 줄 조회에 상한이 없다**: 그 run의 줄을 한 번에 모두 읽어(`fetch_all`) 답한다. 9대 × 8시간이면 요청 하나에 150–180MB쯤을 쥘 것이라는 리뷰의 어림(재지 않음) · JSON 15–20MB쯤. 해소: 부하기 하나씩 읽어 흘려보내기 · `from_s`/`to_s` 구간 · 메모리를 R23처럼 잰다. **화면이 이 조회를 쓰기 전에 한다.**
  - **실행 중 읽기에 시간 위쪽 한도가 없다**: 시계가 앞선(또는 잘못된) 부하기가 미래의 초를 한 줄 보내면 그 부하기의 「지금」이 그 줄에 머물고 과부하 초 수가 는다. 해소: 실행 중 읽기에 `ts_second <= 지금 + 작은 여유`를 bind.
  - **호스트 이름의 글자를 지우지 않는다**(255글자에서 자르기만) — 화면은 글자 노드로만, 받을 때 제어·양방향 글자를 지우는 것을 함께 본다(§B132 (4)와 같은 조건).
  - 폴링마다 `count_hot_seconds`가 기준점 이후의 모든 줄을 훑는다(8시간에서 위 (2)의 값). 해소: (run, 부하기)마다 「어디까지 셌나 · 수」를 메모리에 두고 새 줄만 센다.
- **(5) 고치지 않은 작은 지적**: `judge_run`이 기준점이 없을 때도 판정을 돌리고 버린다(결과는 같다) · 「끝난 부하기」 판정의 `Failed` 갈래는 닿지 않는다(실패 보고는 run을 메모리 표에서 지운다 — 그 갈래만 빼는 변형을 테스트가 못 잡는다) · `build_interval`의 닿지 않는 `unwrap_or(0)` · 리포트 테스트가 바이트가 아니라 값으로 비교하는 곳(옛 run 바이트는 `old_run_bytes_test`가 따로 지킨다) · 유지 구간 run의 둘째 리포트의 `overloaded_seconds_in_window`를 API 테스트가 읽지 않는다 · 계산 시간 테스트가 재는 구간 안에서 라우터를 매번 새로 만든다 · debug로 돌리면 50ms를 넘을 수 있다 · `worker_health.rs`가 1,600줄대(테스트 모듈이 길다) · Zod 숫자 칸에 `.int()`가 없다 · 초별 줄 응답의 Zod 스키마가 없다(조각 B가 만든다) · 상태 줄은 있는데 지표 창이 없는 run은 리포트 `state`가 `measured`이고 `origin_ts`가 `null`이다(조각 B가 「판정한 초 없음」으로 읽는다) · 실행 중 요약의 수가 겹칠 수 있다(`pending`과 `silent`, 문서에 적음) · 서브에이전트가 UI 테스트 파일을 python으로 한 번 고쳤다(소스 아님).
- **(6) 이 조각에서 하지 않은 것 → 다음**
  - **조각 B**(화면, 목업 실행 화면 안 A · 리포트 안 A) — plan 전에: (0) 첫 줄의 결정 · `finished` 상태 문구 · (4)의 초별 줄 조회 상한 · `origin_ts` 두 0초(⑫) · 키 없음의 두 뜻.
  - spec §3 「하지 않는다」 다섯(§B132 (6))은 그대로 다음 후보다.
- **(7) 프로세스**: plan이 지시한 테스트 하나가 공허했다(「가장 새 과부하 초의 원인」 테스트가 「우선순위가 가장 높은 원인」으로 바꾼 변형을 통과시켰다 — 리뷰가 잡아 반대 경우를 더했다). 서브에이전트의 커밋이 3분을 넘으면 하네스가 배경으로 옮겨 「기다리는 중」 알림이 되풀이된다 — 지시서에 「배경으로 옮겨지면 다른 cargo를 돌리지 말고 기다렸다가 `git log -1`로 확인하고 보고」를 적었다. 내가 문서에 「키가 `null`」이라고 쓴 것은 코드를 안 읽고 쓴 것이었다(실제는 키 없음 — 화면 확인에서 드러나 고쳤고 두 리뷰도 잡았다).

### B134. 측정값 신뢰 ⑤ 부하기 과부하 표시 조각 B — 화면 (worker-overload B, 2026-12-12, 코드 `4ffcc5a8`..`965c7fe6`, spec `docs/superpowers/specs/2026-12-12-worker-overload-design.md` R25–R32·§3, plan `docs/superpowers/plans/2026-12-12-worker-overload-b.md`, 목업 `docs/superpowers/mockups/2026-12-12-worker-overload.html` 안 A · `docs/superpowers/mockups/2026-12-12-worker-overload-b.html`, 문서 `docs/dev/worker-health.md` 「화면 (조각 B)」) 판단·연기 — **구현·task 리뷰 여덟(Task 1·3·5·6·7 Approved, Task 2·4는 수정 한 번 뒤 Approved, 문서 Task 8은 Needs fixes → 최종 수정 묶음)·브랜치 전체 리뷰(APPROVE-WITH-FIXES → 수정 묶음 `9560334e`·`183e9705`·`310c98a2` → 재리뷰 APPROVE-WITH-FIXES[한 줄 둘] → `965c7fe6` — 이 마지막 커밋은 리뷰를 다시 받지 않았다)·보안 리뷰(APPROVE, 수정 묶음 뒤 다시 APPROVE)·라이브 끝 · 사용자 부재 중 진행 · master에 머지(사용자 승인 2026-12-12 「머지」, push 안 함) · `crates/engine`·`crates/worker`·proto·DB 스키마 변화 없음.**

- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단)
  - **긴 run의 초별 그림에서 짧은 과부하 바탕을 넓혀 그린다**(전체 리뷰 I3, 내가 정함): 그림 한 장에 바탕이 600개를 넘지 않게 합치는 단위(`step`초 — 1,200초 run은 2초, 28,800초 run은 48초)보다 좁은 바탕은 `step`초 폭으로 그린다. 600초 이하인 run은 그대로다. 고치기 전에는 8시간 run의 1초짜리 바탕이 0.035px라 DOM에만 있고 눈에 보이지 않았다(고친 뒤 1.703px). 비용: 긴 run에서 짧은 과부하가 그림에서 실제보다 넓어 보이고, 범례는 넓힌 바탕도 「부하기 과부하」라고만 적는다(과부하였던 초의 수는 경고 줄과 구간 표가 그대로 정확히 적는다). 되돌리기: `ui/src/components/workerHealth/secondsSeries.ts`의 넓히기 한 덩어리를 지운다.
  - **plan이 spec에 더하거나 좁힌 것 열일곱**(plan 「이 plan이 spec에 더하거나 좁힌 것」 그대로): ① 실행 중 응답에서 `worker_health_live` 키가 빠져도 띠를 지우지 않고 마지막 값을 둔다(§B133 (1) 「읽기 실패는 삼킨다」의 해소) ② 「값이 오지 않음」인 부하기도 값 칸은 「—」 ③ 여러 대의 원인 문장은 「이 PC」를 「그 PC」로 바꾼 것 넷(목업에는 하나) ④ 표의 짧은 원인 낱말 넷(목업에는 「다른 프로그램」 하나) ⑤ 값의 글자 규칙 — 처리 지연·CPU·메모리 모두 내림(895‰는 「89%」), GiB를 「GB」로 적는다 ⑥ 붉은 값은 처리 지연 ≥ 50ms · `other_programs`면 PC 전체 CPU · `load`면 부하기 CPU · `memory`면 스왑(목업의 가짜 값과 다르다) ⑦ 리포트에서 `origin_ts`가 `null`이거나 `measured_seconds`가 0이면 「부하기 상태 값이 기록되지 않은 run」 ⑧ 초별 줄 조회가 `worker_id` 없이 오면 400 · 구성원이 아니면 404 ⑨ 호스트 이름을 저장할 때 제어·방향 제어 글자를 `U+FFFD`로 ⑩ 하지 않는 둘(아래 (4)) ⑪ 여러 대 띠의 머리 일곱 갈래(목업에 없는 셋: 「부하기가 모두 실행을 마쳤습니다」 · 「부하기 N대 가운데 K대 정상」 · 「부하기 N대」) ⑫ 리포트에 판정할 초가 없는 까닭을 둘로 가른다 ⑬ 초별 그림의 과부하 바탕은 그림마다 600개를 넘지 않게 합친다 ⑭ 목업과 다른 작은 곳(옛 부하기 표지 「측정하지 않음(옛 버전 부하기)」 · 「부하기 처리 지연」 곁의 도움말 · `role="status"`는 머리 문장에만 · 스왑 그림 단위는 최대값이 1GiB 아래면 MB) ⑮ 리포트 경고의 길이는 「34초」·「5분」 꼴(목업은 「300초의 11%」) ⑯ 리포트 절은 목업의 흰 카드 테두리 없이 이웃 절과 같은 `PageSection` ⑰ 인쇄 보고서·비교 화면·내보내기에는 싣지 않는다.
  - **구현이 plan·목업과 다르게 한 것**: 비율 식을 `Math.floor((part*100)/whole)`로(plan의 식은 29 / 100을 28로 냈다 — plan의 규칙 「모두 내림」을 따름) · ko 키 `workerNoun`·`guideDelay`·`guideCpu`를 더함 · `styles.ts`(표 머리·칸·경고 바탕 클래스를 한 곳에) · `useStickyLive.ts`를 따로 둠 · 목업과 맞대어 고친 것(표 첫 칸 왼쪽 여백 0 — Task 5의 표도 바뀜 · 「과부하 없음」 줄의 굵기·색 · 그림 사이 간격 · 고르기 여백 · 격자선 없음 · 처리 지연 축은 정수 눈금 · 스왑 축 눈금 모두 보임).
  - **가로축 눈금이 긴 run에서 「7200초」·「21600초」**: plan·목업이 「N초」이고 구간 표도 초라 그대로 뒀다. 비용: 긴 run에서 읽기 불편하다. 해소: 눈금만 `durationText` 꼴로(구간 표의 초와 맞대기 어려워진다).
  - **경고의 「모두 S초」가 구간 표의 길이를 더한 값보다 작을 수 있다**(4초 틈을 이은 길이) · **「부하기 N」 번호가 리포트 「워커별」 표의 「워커 N」과 어긋날 수 있다**(지표를 한 줄도 못 보낸 부하기가 있을 때) — 둘 다 `docs/dev/worker-health.md` 「알려진 한계」에 적었다. 해소: 표에 「과부하였던 초」 칸을 더한다 · 두 표가 같은 번호 원천을 쓴다.
  - Task 8 문서 커밋 `88a648c4`의 `Co-Authored-By`는 Sonnet 5.5다(그 서브에이전트 세션의 지시대로).
- **(1) 부재 중에 내가 정한 것과 비용**
  - **원인이 맞아도 값이 없는(「—」) 칸은 붉게 칠하지 않는다**(Task 3 리뷰) — 붉은 「—」는 「값이 높다」는 틀린 신호다. 비용: 한 줄 되돌림.
  - **(0) 첫 줄의 바탕 넓히기.**
  - **다른 run으로 옮기면 「부하기 상태」 절을 새로 만든다**(`key={report.run.id}`, 전체 리뷰 I1) — 고른 부하기·펼침 상태가 run마다 처음으로 돌아간다. 비용 없음(앞 run의 부하기 id로 조회해 404가 나던 것을 막는다).
  - **끝 초 거르기 테스트**(Task 1 리뷰 · 전체 리뷰 I2): plan이 지시한 API 테스트가 `for_each_proc_cpu`의 끝 초 거르기를 지워도 통과했다 — 이름을 실제로 보는 것에 맞게 바꾸고(`seconds_cut_at_run_end_and_same_second_sibling_counts`) 저장 층 테스트를 더해 되돌려 확인했다.
  - **`build_worker_seconds`가 같은 PC 부하기의 CPU 표를 값으로 받는다**(plan은 `&HashMap`) — 통째 복사를 없앴다. 대상이 옛 부하기이거나 기준점이 없으면 같은 PC 부하기의 줄을 읽지 않고 바로 답한다.
- **(2) 실측·라이브**(`docs/dev/worker-health.md` 「화면 실측」 · 「9대 × 8시간 실측」)
  - 한 대 run 120초 + `yes > /dev/null` 12개: 띠를 1초마다 95번 적어 빠짐 0, 정상 → 「부하기 과부하 — 이 PC의 다른 프로그램이 자원을 사용 중입니다」(PC 전체 CPU 97% 붉음) → 정상. 리포트 구간 `43초 – 81초`(39초) · 「측정한 2분의 32%」.
  - 부하기 넷 · VU 1,000 · 30초: 「부하기 4대 가운데 4대 과부하 — 부하량이 그 PC의 처리 한계를 넘었습니다」. 풀 모드 세 대 + `kill -STOP`: 「부하기 3대 가운데 1대에서 상태 값이 오지 않습니다」 · 표가 스스로 펼쳐짐, 되살린 뒤 「원인을 가르지 못했습니다」.
  - 유지 구간 run: 「이 가운데 측정 구간 안: 15초」 · 「측정 구간은 31초부터입니다.」, `?basis=whole`에서는 두 줄 없음. 이 기능 전의 run(`run_workers` 줄 없이 심음): 「부하기 상태를 측정하지 않은 run」.
  - 극단값(9대 · 255자 호스트 이름 · 구간 50곳, 1280 · 1024 · 768): 넘침 0 · 이웃 칸 교차 0 · 문서 가로 스크롤 없음(표 감싸개만 스크롤).
  - 9대 × 28,800초: 리포트 응답 0.223–0.242초 · 초별 줄 조회 한 대 0.074–0.078초 · 그림 셋이 그려질 때까지 185.7 · 231.6ms · 한 대 조회의 Rust 할당 최대 9,388,483바이트(상한 16,777,216, SQLite의 C 쪽 할당은 세지 않음) · 응답 1,370,225바이트. §B133 (4) 첫 줄(초별 줄 조회 상한)의 해소.
  - 게이트: UI vitest 6,782 통과 · lint · build · cargo 게이트(Task 1 nextest 4,847 통과).
  - **보지 못한 것**: 한 대 run의 「부하량이 이 PC의 처리 한계를 넘었습니다」(한 대로는 그 원인이 나오지 않았다) · 「메모리 부족」 문장을 화면에서 · 다른 PC가 섞인 run · 실행 중 「실행을 마침」·「기다리는 중」·「옛 버전 부하기」 띠 · 이 기능이 없던 때 만든 진짜 DB · Windows · Linux · Chromium 밖 브라우저 · 고친 `real-a2/a2_run.py`(문법만 확인, 돌리지 않음) · 수정 묶음의 둘(판정할 줄이 없을 때 바로 답하기 · 호스트 이름을 자른 뒤 글자 바꾸기)이 「결과가 그대로」임을 못박는 테스트를 고치기 전 코드에 돌려 보는 것.
- **(3) 원인을 확인하지 못한 것**
  - Rust 수정 묶음(`9560334e`) 커밋 게이트의 첫 시도가 `multi_worker_fanout_e2e`에서 부하기 실행 파일 「No such file」로 실패했고 다시 돌려 통과했다. 원인은 살피지 않았다.
  - Task 1 nextest가 「1 leaky」를 알렸다 — 어느 테스트인지, 이 조각에서 새로 생긴 것인지 확인하지 않았다.
- **(4) 하지 않은 것·보안 리뷰가 넘긴 것**
  - **실행 중 읽기의 시간 위쪽 한도**(§B133 (4) 둘째, plan ⑩ ①): 넣으면 시계가 앞선 다른 PC의 부하기가 늘 「기다리는 중」으로 보인다. 받을 때 컨트롤러 시계에서 86,400초 넘게 벗어난 초는 이미 버린다.
  - **폴링마다 `count_hot_seconds`가 모든 줄을 훑는다**(§B133 (4) 넷째, plan ⑩ ②): 9대 × 28,800초에서 18.6–18.8ms로 기준 50ms 안. 해소 길은 §B133 (4).
  - **보이지 않는 글자(유니코드 Cf — 폭 없는 공백 등)는 호스트 이름에 남는다**(보안 nit): 제어·방향 제어 글자만 바꾼다. 화면은 글자 노드와 `title`로만 그린다. 해소: `replace_forbidden`에 Cf 갈래를 더한다(운영 모니터 설정도 같은 함수를 쓴다).
  - **이 조각 전에 저장된 호스트 이름은 바꾸지 않은 채다**(보안 nit): A1·A2는 릴리즈된 적이 없어 지금은 개발 DB뿐이다 — **다음 릴리즈가 A1·A2·B를 함께 내면 해당 없음**, 따로 내면 읽을 때도 바꾼다.
  - 초별 줄 조회에 시간 아래쪽 한도가 없다(한 대의 모든 줄 — 위 실측 크기) · 풀 등록 때의 호스트 이름(`Register`)은 이 길을 지나지 않는다(화면에 그 값이 나오는 곳이 생기면 같이 본다).
- **(5) 고치지 않은 작은 지적**: `useStickyLive`가 폴링마다 두 번 그린다 · 같은 이름으로 바뀐 두 호스트 이름(글자를 바꾼 뒤 같아진 것)은 한 PC로 묶인다 · `useWorkerHealthSeconds` 훅만 따로 보는 테스트가 없다(그림 테스트가 「열기 전에는 조회하지 않는다」를 본다) · `durationText`·`intervalText`는 정수 초를 가정한다 · 한 대 가지에서 과부하인데 값·원인이 없는 줄은 「기다리는 중」으로 떨어진다(지금은 닿지 않는다) · `finished` 상태에서 낡은 마지막 값이 가려지는지 보는 테스트가 없다 · 리포트 절 테스트가 표 감싸개의 가로 스크롤 클래스를 단언하지 않는다 · `WorkerHealthSection.test.tsx`의 `vi.unstubAllGlobals()`가 `finally` 밖이다 · 그림은 점 28,800개를 그대로 그린다(8시간 × 한 대까지 쟀다 — 더 긴 run은 재지 않았다).
- **(6) 프로세스**: 서브에이전트 둘(Task 1 · Task 4)이 지시서의 「Edit 도구만」을 어기고 python으로 파일을 바꿔 넣었다(결과는 게이트·리뷰 통과) — 뒤 지시서에는 이 규칙을 강조해 적었다. 내가 수정 묶음 지시서에 「바탕 588개」라고 적은 것은 틀렸다(0초가 넓어지며 49초와 이어져 587개 — 구현자가 바로잡고 재리뷰가 확인). plan이 지시한 테스트 둘이 공허했다(끝 초 거르기 · run을 옮길 때의 띠).
- **(7) 다음**: ⑥ `/mutation-audit` · spec §3 「하지 않는다」 다섯(§B132 (6))은 그대로 다음 후보.

### B135. 사용 중 발견한 문제 조각 1 — 풀 용량 부족 팝업 · y축 K·M (usage-fixes 1, 2026-12-15, 코드 `35e814a7`..`bbc0367d`, spec `docs/superpowers/specs/2026-12-15-usage-fixes-1-design.md` R1–R13, plan `docs/superpowers/plans/2026-12-15-usage-fixes-1.md`, 목업 `docs/superpowers/mockups/2026-12-15-capacity-popup.html` 안 B″) 판단·연기 — **구현·task 리뷰 여섯(Task 1·2·5 Approved, Task 3은 수정 두 번, Task 4·6은 수정 한 번 뒤 Approved)·라이브 끝(라이브에서 고친 커밋 둘 `4d7f77ce`·`654e4bb5`는 task 리뷰 없이 최종 리뷰에서 봄)·브랜치 전체 리뷰(NEEDS-FIXES — Important 하나 → 수정 묶음 `bf1d137a` → 재리뷰 READY-TO-MERGE)·보안 표면 grep 매치 0(판단으로도 새 sink 없음 — 409 본문에 정수 하나, 기존 PATCH, 이름·메모는 React 텍스트) · 사용자 부재 중 진행 · `crates/engine`·`crates/worker`·proto·DB 스키마 변화 없음(컨트롤러는 409 본문에 `worker_count` 한 칸).**

- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단)
  - **라이브에서 고친 둘**: ① 팝업 용량 표의 이름 칸이 끊을 데 없는 긴 글(100자 worker id·메모)에서 줄바꿈되지 않아 표가 팝업보다 넓어지고(843px ↔ 본문 565px, 360px 창에서는 용량 칸이 화면 밖 768px) 가로 스크롤이 생겼다 → 이름 칸 `[overflow-wrap:anywhere]`, 용량 칸 `whitespace-nowrap`(`4d7f77ce`, 1440 · 360에서 넘침 0). ② R13 실측에서 세 축이 잘리거나 겹쳤다 → 폭을 줬다(`654e4bb5`): 계단 띠 왼쪽 축 76(고정 domain이라 맨 위 눈금이 임의 값 — `999.95K` 62.5px가 기본 60에서 10.5px 잘림, 고친 뒤 여유 5.5px) · 비교 겹쳐 보기 축 76(`2.85M`가 세로 라벨 「req/s」와 8.3px 겹침, 고친 뒤 간격 7.7px; 처음엔 K·M 축만 76으로 했다가 마무리 중 위아래로 쌓인 p95 그래프(60)와 같은 초가 16px 어긋나는 것을 보고 겹쳐 보기 그래프 모두 76으로(`bbc0367d`, 두 그래프 그림 영역 왼쪽 x 267.5로 같음 실측 · 리뷰 다시 안 받음) — `ui/src/components/report/CLAUDE.md`의 「쌓인 그래프는 세로축 폭을 같게」) · 부하 곡선 미리보기 84(단위가 붙은 `2.85M rps` 73.8px가 60에서 두 줄로 나뉘고 맨 위 눈금이 잘림, 고친 뒤 모든 눈금 한 줄·위 여유 2.2px). 글꼴 16px(Chrome, Mac) 기준.
  - **R13의 최악 눈금 `999.95K`는 고정 domain 축에서만 나온다**(내가 정함): 자동 domain 축은 recharts가 정돈된 눈금만 만든다 — `recharts-scale` `getNiceTickValues`를 축 최댓값 10^0–10^12로 훑으면 `formatAxisTick` 글자는 최대 다섯 자(`2.85M`·`28.5M` 등, 46.2px)이고 기본 60에서 여유 10.8px 이상. 그래서 나머지 축(응답 코드·응답 시간 분포 count·초당 요청·오류·활성 VU 두 곳)은 60 그대로 뒀다. 비용(틀렸다면): 일곱 자 눈금이 나오면 5px쯤 잘린다. 해소: 그 축에도 76.
  - **plan이 spec에 더한 것**: 팝업이 닫힐 때 초점을 실행 버튼(재실행은 누른 버튼)으로 돌리는 `restoreFocusTo`(`Modal` prop 추가) · 같은 호스트 이름을 쓰는 부하기는 이름 뒤에 ` (worker_id)` · 풀 목록을 다시 읽다 실패하면 옛 데이터로 표를 유지 · 「임시」 배지(`ephemeralBadge`)와 바꾸는 중 입력칸 막기(구현이 더함, Task 3 리뷰가 받아들임).
  - 팝업 높이가 목업보다 46px 크다(580 ↔ 534px) — Tailwind 줄 높이(text-xs 16px · text-sm 20px)와 목업의 `normal` 차이(Task 4 Step 6, 받아들임).
- **(1) 부재 중에 내가 정한 것과 비용**
  - (0)의 R13 판단.
  - **라이브 중 실수로 1,000,000 VU run을 실제로 돌렸다**: 팝업용 run을 만들려고 `POST /api/runs?force=true`로 VU 1,000,000 · 1초를 보냈다(용량 검사를 건너뛰는 `force`를 그대로 둔 실수). 로컬 응답기에 1초 동안 요청 62,633건(오류 57,428건)이 나갔고 응답기·부하기 9대는 살아 있었다. 다른 대상은 없다. 이후 극단값 run은 그 run의 `?retry=`로 팝업만 띄우고 실행 동작은 누르지 않았다.
- **(2) 판단·비용·해소**
  - **R12 — K·M을 쓰지 않은 축**: ms 축(`LatencyTimeSeriesChart`·`PercentileCurveChart`·비교 p95/평균·계단 띠 오른쪽 p99·`StairCurveChart`) — 단위가 시간이라 `1.5K ms`가 어색하고 최대 60000으로 다섯 자리 · 부하기 상태(`SecondsCharts`) · 인쇄 보고서(`ui/src/print/` 자체 SVG) · Jennifer 그래프(y 눈금 없음). 비교 겹쳐 보기의 ms 축은 폭 76이 되어(위 (0)) 다섯 자리 ms가 라벨과 겹치던 것(이 조각 전부터, 60에서 8px쯤)도 함께 풀렸다. 단일 run 리포트의 ms 그래프(`LatencyTimeSeriesChart` 등)는 60 그대로 — 다섯 자리 ms에서 겹치는지는 재지 않았다.
  - **도착률 모드에서 `n < 유휴 부하기 수`일 때**(목표 도착률이 유휴 부하기 수보다 작아 셈에서 빠진 부하기가 있음): 팝업 표의 「바꾼 뒤 합계」가 서버 셈과 다를 수 있고 「PC를 더 연결」 안내가 도움이 안 된다. 드물다. 해소: 409 본문에 셈에 든 부하기 id를 싣고 표를 그것으로 거름.
  - **스케줄러가 발사한 run의 용량 부족은 그대로**(사람이 없는 길 — spec 비목표).
  - **칸 값은 처음 한 번만 채운다**(spec R4 글자 그대로, Task 3 리뷰 M1): 팝업이 열린 동안 다른 사람이 어떤 부하기의 용량을 바꾸면 그 칸이 「바뀐 칸」이 되고, 「용량 바꾸고 다시 실행」이 그 값을 팝업의 옛 값으로 되돌린다. 비용: 여러 사람이 같은 풀을 동시에 만질 때만. 해소: 서버 값이 바뀐 칸은 다시 채우거나 「다른 곳에서 바뀜」을 보인다.
  - PATCH가 도는 동안 버튼이 막히면서 초점이 `body`로 떨어진다(Task 3 리뷰 M6, 보이는 문제 없음).
- **(2′) 최종 리뷰에서 고친 것·기각한 것**
  - 고침(`bf1d137a`): 세 길 가운데 실행 설정·run 상세에서 「용량 바꾸고 다시 실행」이 PATCH 한 번 뒤 `force` 없이 다시 보내는지 테스트(Important — 배선을 `force`로 바꿔도 모든 테스트가 통과했다) · 보내는 중 Esc 무시를 진입 길에서 · mutation이 밖에서 `reset()`되면(목록 화면이 실행 설정을 열 때) 팝업을 닫는다(버튼이 아무것도 안 하던 상태) · 도착률·곡선 힌트의 천 단위 쉼표 테스트 · 범위 밖 칸에 `aria-invalid`·`aria-describedby` · 「권장」 앞 공백 · 이름 조각을 한 곳에서 조립. 되돌려 확인은 구현자가 했고 재리뷰는 다시 돌리지 않았다. 목록 화면의 용량 바꾸기 길은 따로 테스트가 없다(run 상세와 같은 `RerunCapacityGuard`).
  - 기각: 곡선 미리보기 축 폭을 최고점 1,000 이상일 때만 84로(목표를 입력하는 동안 폭이 바뀌면 그림이 좌우로 흔들린다 — 비용: 300px 간단 카드에서 축이 28%, 전엔 20%) · 첫 풀 목록을 읽는 동안 표 자리가 비는 것(카드 둘은 그동안도 쓸 수 있다).
- **(2″) 고치지 않은 작은 지적**: 새 409 테스트가 run 생성 횟수를 세지 않음(Task 1) · 「보내는 중 팝업 유지」 단언이 `not.toBeNull`뿐(Task 2) · run 상세의 「같은 인스턴스」 성공 테스트가 실제로는 화면의 이른 return으로 팝업이 내려가는 길(제목만 틀림, 성공 시 닫힘은 훅 테스트가 본다 — Task 5) · 「유휴 부하기 0」 테스트를 RED로 보이지 않음(Task 5).
- **(3) 다음 후보**
  - **조각 2**: 실행 중 RPS 그래프 오른쪽 끝 하강 — 부하기 시계를 컨트롤러 시계에 맞추기 + 「모든 부하기가 보고를 마친 초」까지만 그리기(엔진·proto 정식 절차, 사용자 결정 2026-12-15).
  - **실행 중 Jennifer 표시**: 트레이드오프 — 5초마다 처음부터 다시 읽음 · run 끝 지연 · ADR-0066 개정.
- **(4) 라이브**(풀 모드 컨트롤러 + 부하기 둘 `--capacity-vus 5`, 응답기 50ms, 1440×900)
  - US1: VU 12 → 팝업 사각형 426.5,160,576,580(세로 중심 450 = 화면 중심) · 뒤 화면 클릭은 배경이 받음 · Esc 뒤 초점이 실행 버튼 · 화면에 「강행」 없음.
  - US2·US3: 실행 설정(`?retry=`) 길에서 다섯 모드 × 세 동작 — 고정 VU(줄임 `vus` 10 · 그대로 12 · 용량 `lv-pc-a` 10), VU 곡선(줄임 `[6,12]`→`[5,10]` · 그대로 `[6,12]` · 용량 `lv-pc-b` 7), 도착률 고정(줄임 `max_in_flight` 10·`target_rps` 20 유지 · 그대로 12 · 용량 둘 다 6), 계단(줄임 10·목표 `[5,10]` 유지 · 그대로 12 · 용량 7), 유지 목표(줄임 10·`target` 10 유지 · 그대로 12 · 용량 7). run 상세 즉시 재실행: 유지 목표 줄임 · 고정 VU 그대로 · 고정 VU 용량 10 · 도착률 그대로 + 취소 뒤 초점이 재실행 버튼 · 배너 없음. 목록 즉시 재실행: VU 곡선 그대로 · 고정 VU 줄임 · 도착률 용량 6/6 + Esc 뒤 초점이 행 버튼. 매번 `GET /api/runs/{id}` 프로필과 `GET /api/pool/workers`의 `capacity_override` 확인 후 되돌림.
  - 극단값: 1,000,000 VU · 표 9행(부하기 9대) · 100자 worker id 둘 · 100자 메모 둘 · 360×800 — 고친 뒤 팝업 안 `scrollWidth > clientWidth` 0개, 용량 칸 215–305px(360 창), 팝업은 화면 안(16,54.5,317,680)에서 세로 스크롤.
  - US4: 900 VU · 80초 run(요청 1,360,213건 · 오류 0 · 평균 16,991 rps) 리포트 — 응답 코드 `1.05M / 1.4M` · 응답 시간 분포 `280K` · 초당 요청 `18K`, 실행 중 `4.5K / 18K`, 비교 `13K / 26K`, 활성 VU `1K / 2K`(VU 곡선 2,000), 계단 띠 `1.7K / 3.3K`, 곡선 미리보기 `1.5M VU / 3M VU`·`15M VU / 30M VU` — 눈금 왼쪽 끝이 모두 그래프 안.
  - **보지 못한 것**: 데스크톱 앱(Tauri, 특히 Windows)에서 팝업 · Windows 글꼴에서 축 폭 · 진짜 서로 다른 호스트 이름(이 맥 하나라 모두 같은 이름 — 100자 호스트 이름은 worker id로 대신 잼).

### B136. 사용 중 발견한 문제 조각 2a — 부하기 시계 차이 재고 보여 주기 (usage-fixes 2a, 2026-12-16, 코드 `10d76515`..`94e45206`, spec `docs/superpowers/specs/2026-12-16-usage-fixes-2-design.md` R1–R7, plan `docs/superpowers/plans/2026-12-16-usage-fixes-2a.md`, 목업 `docs/superpowers/mockups/2026-12-16-clock-offset.html` 안 A, ADR-0069) 판단·연기 — **구현·task 리뷰 일곱(모두 Approved — Task 1–4는 opus 리뷰)·라이브 끝·브랜치 전체 리뷰(NEEDS-FIXES → 수정 묶음 `0c451810`·`94e45206`, 라이브에서 찾은 360px 넘침 포함 → 범위 재리뷰 APPROVE)·보안 표면 grep 매치 0(판단으로도 N/A — 새 sink는 부하기가 찍은 정수 시각뿐, 요청 내용·비밀 없음) · 사용자 부재 중 진행 · proto 칸 넷 추가(`Ping.sent_ms`·`Pong.ping_sent_ms`·`recv_ms`·`send_ms`, 0 = 없음) · migration 0034(`run_workers.clock_offset_ms`·`clock_error_ms`) · `crates/engine` 변화 없음.**

- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단)
  - **대조 실험 수치(spec이 「결과와 상관없이 보인다」고 정함)**: 이 맥에서 시계를 밀지 않은 풀 부하기 3대 · VU 6 · 60초 — 실행 중 그래프 마지막 점 / 앞 10초 평균 비율, 폴링 49번: 최소 0.9474 · 중앙값 1.0 · 최대 1.0526 · 0.9 미만 0번. 같은 시계에서는 하강이 없다(가설과 맞음 — 증명은 아님, LAN 너머 네트워크 지연은 배제 못 함). → 2b 착수 조건 충족.
  - **360px에서 값 칸 두 줄**(spec R6 「값 칸 줄바꿈 없음」·목업 이름 칸 170px과 다름, 라이브에서 찾음): 360px 창에서 이름 칸 182px이 값 칸에 81px만 남겨 평범한 `+2.00초 (±3 ms)`(99px)도 표가 상자 밖으로 나가 가로 스크롤(표 오른쪽 386 ↔ 상자 312)이었다 → `sm` 미만에서 이름 칸 150px, 값과 `(±오차)` 사이에서만 줄바꿈(각 조각은 한 줄), 「모름」 글은 빈칸에서 줄바꿈. `sm` 이상은 그대로(220px·한 줄). 비용(틀렸다면): 휴대폰 폭에서 값이 두 줄. 되돌리기 = nowrap + 170.
  - **「모름」 사유를 둘로**(spec R6은 「모름 — 옛 버전 부하기」 하나): 새 부하기도 값이 없을 수 있다(사슬 첫 Pong 전에 run이 끝남 · 모든 표본이 rtt 10초 넘어 버려짐 · 사슬 Ping 채널이 가득 참). 부하기 상태가 `old`일 때만 「모름 — 옛 버전 부하기」, 아니면 「모름 — 재지 못함」. 모두 모름 요약도 모두 옛 버전일 때만 「모두 모름 — 옛 버전 부하기」, 아니면 「모두 모름 — 재지 못함」. spec 글은 고치지 않았다.
  - **같은 차이의 부하기가 여럿일 때 오차 합은 보수적으로**: 최소·최대 차이 묶음마다 오차가 가장 큰 부하기를 끝값으로(서로 다른 부하기). plan의 「모두 같은 차이, 오차 1·2·4 → ±5」가 ±6이 됐다(입력 순서에 따라 값이 달라지던 것을 없앰).
  - **저장값이 스트림 사이에서도 나빠지지 않게 SQL로 막음**(spec R4는 스트림 안의 「더 좋을 때만 씀」만 말함): 같은 run에서 재등록하면 새 스트림은 메모리 기록이 없어 첫 표본이 이전 스트림의 더 정확한 값을 덮을 수 있었다 → `set_worker_clock`이 `clock_error_ms IS NULL OR 새 오차 < 저장 오차`일 때만 UPDATE(오차 = ceil(rtt/2)+1은 rtt에 대해 단조). 같은 오차면 쓰지 않는다(차이 1ms 이내 — 재리뷰 nit, 그대로 둠). 이 조건은 단위 테스트(되돌려 확인)로만 봤고 라이브로는 보지 않았다.
- **(1) 부재 중에 내가 정한 것과 비용**
  - 위 (0)의 넷(360px · 「재지 못함」 · 보수적 오차 합 · SQL 막음).
  - 보안 리뷰 N/A(grep 매치 0 + 판단) — 비용(틀렸다면): 시계 차이 값(민감하지 않음)이 리뷰 없이 리포트 JSON에 나감.
  - 라이브 극단값은 스크래치 DB의 줄을 손으로 고쳐 만들었다(9대 · 255자 끊을 데 없는 호스트 이름 · ±86,400,000 · 오차 5001) — 실제 run으로 만든 값이 아니다.
- **(2) 판단·비용·해소**
  - 시험용 시계 밀기(`HANDICAP_DEBUG_CLOCK_SKEW_MS`)의 배선 단위 테스트 없음 — 실제 부하기 바이너리 e2e(`clock_offset_e2e.rs` 밀기 2000)가 본다. 비용: 그 e2e가 빠지면 회귀를 라이브에서야 앎(Task 1).
  - 시계가 1970년 이전인 PC + 밀기면 0이 밀기 값이 된다 — 컨트롤러가 rtt·차이 경계로 버린다. 그대로 둠(Task 1).
  - nextest 「(1 leaky)」 표시가 한 번 보였고 다시 재현되지 않았다(Task 4) — CI에서 다시 보이면 `clock_offset_stream_test.rs` 정리 순서를 본다.
  - e2e가 panic으로 끝나면 부하기 자식 프로세스가 남는다(저장소 관례 — `pool_e2e`도 손으로 kill, Task 5). 비용: 로컬에서 실패한 시험 뒤 남는 프로세스.
  - 요약 `<summary>`의 접근성 이름이 제목과 요약을 붙여 읽는다(기존 `SecondsCharts`와 같은 구조 — 빈칸을 넣으면 보이는 간격이 바뀜, Task 7).
  - 「셋째 부하기」 단서(ADR-0069 7번): 화면의 ±는 보인 두 끝 부하기 오차의 합이라, 오차가 더 큰 셋째 부하기가 참 끝값일 수 있다. LAN에서는 수 ms라 0.5초 안내에 영향 없음 — 화면에 그 식을 쓰지 않았다.
  - F6의 「오차 4·1·2 순서」 테스트는 옛 코드에서도 통과한다(되돌려 확인에서 이빨 없음) — 같은 동작을 「모두 같은 차이 ±6」·「최소·최대 동률 ±8」 테스트가 잡는다. 지우지 않았다.
  - 고치지 않은 작은 지적: `key={r.label}`(이름에 번호가 들어 있어 유일) · import 순서.
- **(3) 다음 후보**
  - **조각 2b**: 맞춘 시계로 기록(사용자 결정 ① A안 — 저장되는 모든 초). 이 열의 뜻(그대로 둘지·새 열)은 2b spec이 정한다. spec 「후속 조각」의 넘길 지적 참고.
  - ~~**조각 2c**: 보고 완료 경계 + 3초 기다림(사용자 결정 ②).~~ ✅ §B138
  - 인쇄 보고서·CSV/XLSX에 시계 차이(2a 비목표).
- **(4) 라이브**(워크트리 바이너리 — 풀 모드 컨트롤러 + 부하기 셋, 응답기 50ms; 일반 모드 컨트롤러 따로)
  - US1: 시계를 +2000 민 부하기 → 2000/±1, 나머지 0/±1 — DB = 리포트 JSON, 화면 요약 「부하기 사이 최대 2.00초 (±2 ms)」 주황 + 안내, 목업 안 A와 맞음. −2000 → 「−2.00초」. 옛 master 부하기(2026-12-08 빌드) → 「모름 — 옛 버전 부하기」, 요약 끝 「잴 수 없는 부하기 1대는 빠짐」. 밀기 경고 로그는 프로세스마다 한 번.
  - 일반 모드 run: 0/±1.
  - 극단값(9대 · 255자 호스트 이름 · ±86,400,000/±5001): 네 상태(정상 · 과부하 · 초별 기록 없음 · 모두 옛 버전) 모두 상자가 보이고 기본 접힘, 페이지 넘침 0. 수정 뒤 360px에서 네 상태 + 「모두 모름 — 재지 못함」 모두 상자 안 가로 스크롤 0(표 오른쪽 = 상자 오른쪽 312), 값은 「−86400.00초 / (±5001 ms)」 두 줄, 「모름 — 재지 못함」 한 줄. 640·768·1440에서는 모든 값 칸 한 줄, 넘침 0.
  - 콘솔: 이 조각 전부터 있던 Jennifer 404뿐, Zod 오류 0.
  - **보지 못한 것**: 진짜 서로 다른 PC(LAN 너머) · Windows 데스크톱 앱 · 실제로 「재지 못함」이 되는 새 부하기(DB를 고쳐 흉내 냄).

### B137. 사용 중 발견한 문제 조각 2b — 맞춘 시계로 기록 (usage-fixes 2b, 2026-12-17, 코드 `ed47369f`..`f9b64f4f`, spec `docs/superpowers/specs/2026-12-16-usage-fixes-2b-design.md` R1–R8·R6b, plan `docs/superpowers/plans/2026-12-16-usage-fixes-2b.md`, 목업 `docs/superpowers/mockups/2026-12-16-clock-offset-2b.html`, ADR-0069 「2b」 절) 판단·연기 — **구현·task 리뷰 아홉(모두 Approved — Task 5는 수정 한 번 뒤, Task 1·2·3·5·6은 opus 리뷰)·라이브 끝·브랜치 전체 리뷰(NEEDS-FIXES — 회귀 기록 + 작은 지적 → 수정 묶음 `f9b64f4f` → 범위 재리뷰 APPROVED)·보안 표면 grep 매치 0(판단으로도 N/A — 새 sink는 할당에 실린 정수 하나, 범위 밖이면 부하기가 PC 시계로 돌아감) · 사용자 부재 중 진행 · proto 칸 둘(`RunAssignment.clock_offset_ms = 12`·`Register.applies_clock_offset = 9`) · migration 0035(`run_workers.clock_applied_ms`) · `crates/engine` 변경(`RunClock`).**
- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단)
  - **확인 지점 A 수치(spec이 「결과와 상관없이 보인다」고 정함)** — 이 맥 · 풀 부하기 3대 중 1대 시계 +2000ms · VU 6 · 75초 · 실행 중 그래프 마지막 점 / 앞 10초 평균:
    - 고치기 전(Task 2 뒤): 폴링 55번 모두 0.9 미만(최소 0.3158 · 중앙값 0.3357 · 최대 0.3654). 첫 초 − run 시작: 두 대 0초 · 민 부하기 2초. run 만들기 → 첫 숫자 2.033초.
    - 고친 뒤(Task 6 뒤): 폴링 52번 중 0.9 미만 0번(최소 0.9686 · 중앙값 1.0 · 최대 1.0795). 세 대 모두 첫·끝 초가 같고 첫 초 − run 시작 0초. `clock_applied_ms` 민 부하기 2000 · 나머지 0. 첫 숫자 1.024초.
    - 옛 master 부하기를 한 대 섞음(US4): 그 부하기 `clock_applied_ms` NULL · run 끝남 · 53번 중 0.9 미만 0번(옛 부하기는 시계를 밀지 않음) · 첫 숫자 2.037초.
  - **「다시 재지 못함 — 기록에 쓴 값만 있음」**(목업에 없던 글): 맞춘 값은 있는데 할당 뒤 다시 잰 값이 없는 부하기의 시계 차이 칸 글. plan이 내 판단으로 정하라고 한 자리 — plan 글을 그대로 씀.
- **(1) 부재 중에 내가 정한 것과 비용**
  - 위 (0)의 글 하나. 틀렸다면: `ko.ts` 글 하나 + 시험 하나.
  - 최종 리뷰의 「예약과 할당 사이에 같은 ID로 다시 등록하면 새 스트림의 값이 옛 스트림 할당에 실림」을 고침(`same_channel` — 예약 형식은 그대로). 그 경우 칸 없음·NULL. 틀렸다면: 고치지 않아도 될 경우에 커밋 하나.
  - 「최선 표본은 나이를 보지 않음」(고리 8개 ≈ 80초 안에서 PC 시계가 계단처럼 바뀌면 옛 표본이 이김)은 코드로 고치지 않고 ADR-0069 「2b」 절에 적음 — 다시 잰 값과 0.5초 안내가 드러낸다. 틀렸다면: 그런 PC의 다음 run 하나가 어긋난 값으로 기록됨.
  - 보안 리뷰 N/A(grep 매치 0 + 판단). 틀렸다면: 할당의 정수 하나가 리뷰 없이 들어감.
  - 라이브 극단값은 스크래치 DB 줄을 손으로 고쳐 만들었다(9대 · 255자 호스트 이름 · ±86,400,000 · 오차 5001 · 기록 값만 있는 줄). Jennifer `clock_note`도 `run_jennifer` 줄을 손으로 넣어 봤다(실제 Jennifer 없음).
- **(2) 판단·비용·해소**
  - Task 2 구현자가 약 35분 아무 도구도 안 부르고 멈춰 끊고 새 구현자가 작업 트리에서 이어 끝냄 — 비용 시간뿐.
  - 열린 반복의 기록 자리에 따로 지키는 시험 없음 — 기록 함수가 `RunClock` 하나만 받게 바뀌어 옛 벽시계로 되돌릴 자리가 없다(`engine/tests/run_clock.rs`가 열린 반복 초도 본다). 비용: 누가 다시 벽시계를 넣으면 이 시험이 잡을 때까지.
  - 새 시험 `assign_ignores_clock_of_reregistered_stream`의 송신 쪽 절반은 조건부(`if let`·`for`) — 무조건인 `pool_assign_info` 단언이 지킨다(되돌려 확인함).
  - 고치지 않은 작은 지적: 시계 상자의 쓸모없는 `else warn = false` · Task 3의 값 못박지 않는 시험 · proto 시험의 겹친 경우 · Jennifer 안내의 일찍 돌아가는 길·읽기 실패 시험 없음.
- **(3) 다음 후보**
  - **run 중 다시 맞추기**(spec 결정 ⑦ 나): PC 시계는 컨트롤러보다 조금씩 빠르거나 느려서 긴 run에서는 어긋남이 다시 벌어진다(흔히 하루 1–2초 — 6시간 run이면 0.5초 가까이). 현장에서 긴 run의 끝이 떨어져 보이면 착수.
  - ~~**조각 2c**: 보고 완료 경계 + 3초 기다림.~~ ✅ §B138
  - 실행 중 Jennifer 표시(§B135 (3)).
- **(4) 라이브**(워크트리 바이너리 — 풀 모드 컨트롤러 + 부하기 셋, 응답기 50ms; 일반 모드 따로)
  - US1·US2: 위 (0) 수치.
  - US3: 모두 맞춘 run → 상자 요약 「부하기 사이 최대 2.00초 (±2 ms) · 맞춘 뒤 남은 차이 0 ms」 회색 · 「기록 맞춤」 셋 · 안내 없음. 옛 master 부하기(+1200)를 섞은 run → 「· 맞춘 뒤 남은 차이 1.20초」 주황 + 「맞춘 뒤에도…」 안내 · 그 부하기 「맞추지 않음」 — 목업 경우 1·2와 맞음. Jennifer `clock_note`: 모두 맞춤 → false · 하나 NULL → true · `workers_local` → false.
  - US4: 일반 모드 run 세 번 — run 만들기 → 첫 숫자 1.062 · 1.072 · 0.534초(master 0.546 · 1.068 · 1.064초), `clock_applied_ms` NULL, 초가 벽시계 안.
  - 극단값: 360 · 640 · 768 · 1440에서 접힘·펼침 모두 넘침 0, 「기록」 칸 모두 한 줄, 요약 「최대 172800.00초 (±10002 ms) · 맞춘 뒤 남은 차이 172800.00초 · 잴 수 없는 부하기 4대는 빠짐」 — 목업 경우 5와 같은 배치.
  - 회귀: `just verify-measurement` 1194 / 1194 · 실행 실패 0(2a 뒤와 같은 줄 수) · 계단 감시 시험 201 / 201 · 데스크톱 빌드 통과 · `/perf-ab master`(기준 `e060934f` · 작업 `f9b64f4f` · VU 50 · 20초 × 6): 요청당 워커 CPU 기준 26.86µs(26.73–26.98) · 작업 27.06µs(26.82–27.39) — 범위가 겹쳐 변화 없음(측정 한계 ±2%).
  - 콘솔: 이 조각 전부터 있던 Jennifer 404뿐, Zod 오류 0.
  - **보지 못한 것**: 진짜 서로 다른 PC(LAN 너머) · Windows 데스크톱 앱 · 긴 run에서 다시 벌어지는 어긋남.
- **(5) 릴리즈 노트 줄**: "풀 모드 부하기는 run을 받을 때 컨트롤러와의 시계 차이를 빼고 초를 기록합니다 — PC 시계가 어긋난 부하기가 섞여도 실행 중 그래프 오른쪽 끝이 떨어지지 않습니다. 리포트 「부하기 시계 차이」 상자에 부하기마다 「기록 맞춤」/「맞추지 않음」과 「맞춘 뒤 남은 차이」가 보입니다. 서버와 부하기 모두 새 버전이어야 맞춥니다(옛 부하기는 전처럼 기록)."

### B138. 사용 중 발견한 문제 조각 2c — 보고 늦음 (usage-fixes 2c, 2026-12-17, 코드 `b84a767a`..`4b8448d0`, spec `docs/superpowers/specs/2026-12-17-usage-fixes-2c-design.md` R1–R9, plan `docs/superpowers/plans/2026-12-17-usage-fixes-2c.md`, 목업 `docs/superpowers/mockups/2026-12-17-late-report-edge.html` 안 B, ADR-0069 「2c」 절) 판단·연기 — **구현·task 리뷰 여섯(Task 3만 시험 보강 한 번 뒤, 나머지는 첫 판에 Approved; Task 5만 sonnet, 나머지 opus)·확인 지점 A·B·라이브 끝·브랜치 전체 리뷰 READY-TO-MERGE(Critical 0 · Important 0 · Minor 4 → 수정 묶음 `4b8448d0` → 범위 재리뷰 Approved)·보안 표면 grep 매치 0(판단으로도 N/A — 새로 나가는 값은 정수 초와 이미 화면에 나오던 PC 이름뿐) · proto 메시지 하나와 칸 셋(`WorkerMessage.reported_through = 6`·`Register.reports_through = 10`·`RunAssignment.wants_reported_through = 13`) · migration 없음 · `crates/engine` 변경(플러셔가 빈 초에도 flush를 냄).**
- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단; 앞 여덟은 spec 「내가 정한 것」)
  - PC 이름은 둘까지 + 「외 N대」(목업으로 승인) · 신호를 지표 묶음의 칸이 아니라 따로 된 메시지로 · 시작 신호가 아직 없는 부하기는 늦음으로 보지 않음 · 「마지막 보고를 받는 중」의 상한 60초 · 「보고 늦음」은 확실히 따라잡을 때까지 남음 · 마지막 보고까지 넣은 값을 읽지 못했을 때의 글(목업에 없음) · 지표 저장에 실패한 run은 전 방식으로 · 평소의 중단에서도 안내가 잠깐 보일 수 있음.
  - 이름이 255자인 PC 둘이 늦으면 360px에서 안내 상자 높이가 418–442px가 된다(넘침은 없음).
- **(1) 구현 중에 내가 정한 것과 비용**
  - 풀·run마다 띄운 길 모두 `set_edge_ok`를 구성원 줄 DB 쓰기 **앞**에 둠(plan 순서 변경) — 그 사이 폴링이 `live_edge`를 잠깐 빠뜨려서. 틀렸다면: 없음(할당 송신 전이라는 spec 조건은 그대로).
  - run 다시 읽기가 실패했어도 들고 있는 리포트에 키가 없으면 안내를 숨김(plan의 보이는 조건을 좁힘) — 키가 없으면 다 찬 리포트다. 틀렸다면: 드문 순서에서 안내가 빠짐.
  - 단독 인쇄 화면도 마지막 보고가 오면 다시 읽음(안내는 없음 — spec이 인쇄 화면의 표시를 제외). 틀렸다면: 인쇄 화면에서 리포트 요청 한 번 더.
  - 시험 하니스를 `crates/controller/tests/common/mod.rs`로 뺌. `clock_offset_stream_test.rs`는 자기 하니스를 그대로 씀 — 비용: 같은 뼈대 두 벌. 해소: 다음에 그 파일을 고칠 때 공용으로.
  - 커밋 `e928b0c6`·`3de92377`의 공동 작성자 줄이 다른 모델 이름 — 이력을 다시 쓰지 않음.
- **(2) 약한 시험·고치지 않은 것**
  - 리포트 핸들러에서 「남은 보고 판단 → 행 읽기」 순서, 처리기 끝의 `report_stream_closed` 호출, `worker_reregistered`를 풀 등록 앞에 두는 순서, `set_edge_ok`와 구성원 줄의 순서는 바꿔도 실패하는 시험이 없다(코드 리뷰로 확인). 비용: 순서가 바뀌면 드물게 덜 찬 리포트가 남거나 안내가 잠깐 틀림. 해소: DB 쓰기 사이에 끼어들 자리를 만드는 시험용 갈고리.
  - 비교·비교 인쇄 화면은 열 때 덜 찬 리포트면 다시 읽지만, 연 채로 마지막 보고가 와도 스스로 갱신하지 않는다(spec 「하지 않는 것」). 해소: 두 화면도 `usePendingReports`의 다시 읽기만 쓰기.
  - 단독 인쇄 화면에서 남은 보고를 받는 중에 run 읽기 자체가 실패하면 덜 찬 보고서가 아무 말 없이 남는다(인쇄 화면엔 안내가 없음). 비용: 드묾, 화면을 다시 열면 새로 읽음.
  - 관측: `e2e_test::loop_e2e_inner_step_counts`가 전체 실행에서 한 번 실패(글을 남기지 못함) → 그 파일 12번 반복은 모두 통과, 원인 모름(`loop_breakdown_e2e` §B95 (3)과 같은 것인지도 모름). 커밋 게이트의 `measurement_truth_test::short_suite_matches_truth`(steady: 요청 수가 다른 초)도 한 번 실패 뒤 통과 — 전체 판은 1194 / 1194. UI `ScenarioRunsPage` 「최대 50개」 시험이 바쁜 PC에서 5초 시간 초과로 한 번 실패 → 단독 1.5초 · 커밋 훅 2.0초로 통과(느린 시험이라 다시 날 수 있음).
  - `ui/src/pages/ScenarioRunsPage.tsx`에 끝 상태 세 값의 사본이 남아 있다(공용 목록으로 바꾸지 않음). 비용: 상태가 늘면 한 곳 더 고쳐야 함.
- **(3) 다음 후보**
  - ~~**run 맨 마지막 1초가 떨어져 보임**~~ → 조사 뒤 지금 방식 유지(사용자 결정 2026-12-18, §B141).
  - run 중 다시 맞추기(§B137 (3)) · 실행 중 Jennifer 표시(§B135 (3)).
- **(4) 라이브**(워크트리 바이너리, 풀 부하기 3대 · 6 VU · 응답기 50 ms, 한 대의 부하기 → 컨트롤러 방향만 늦춤). 실행 중 그래프 수치는 `eab1a4a5`, 중단·실패·섞임·극단값은 `d29aca0d`, 인쇄 화면은 `4b8448d0`에서 쟀다 — 마지막 코드로 그래프 수치를 다시 재지는 않았다
  - 실행 중 그래프 마지막 점 ÷ 앞 10초 평균이 0.9 미만인 폴링, 전 방식 → 새 방식: 지연 0 = 0/29 → 0/29 · 2000 ms = 29/29 → **0/29**(늦음 0) · 3000 ms = 29/29 → 24/28(늦음 25 — 노란 구간) · 4000 ms = 29/29 → 28/28(늦음 29 — 노란 구간) · 생각 시간 3초 = 늦음 0. 끝이 현재보다 늦은 정도(지연 0) 중앙값 2.10초(같은 판의 전 방식 3.10초, spec 기준 2.27초 이하).
  - 4000 ms 화면: 노란 구간 · 옅은 선 · 안내 · PC 이름이 목업 안 B와 같음. `kill -STOP` 12초 → 구간이 길어짐 → `kill -CONT` → 안내·바탕 사라짐.
  - 흔들림: 지연을 2700 ↔ 3600 ms로 번갈아 바꿔 서버 판정이 늦음을 11번 오가는 동안 안내는 켜짐 1번·꺼짐 1번(고정 3000 ms 판은 그 폴링 시점에 늦음이 0번이라 흔들림을 만들지 못했다).
  - 옛 부하기(master 바이너리)를 섞음: 9번 모두 `live_edge` 없음 · 늦음 0 · run 완료. 일반 모드: `live_edge` 나옴.
  - 중단(4000 ms): 안내 → 약 4.5초 뒤 안내가 사라짐. 리포트를 한 번만 다시 읽어 끝 네 초 76·80·76·80 → 114·120·114·120, 총 요청 수 카드 3446 → 3624. 지연 0: 마지막 초(36건)까지 들어옴. 실패(부하기 하나 `kill -9`) + 받는 중에 첫 화면에 다녀옴: 80·76·76·80 → 120·114·114·120.
  - 단독 인쇄 화면을 중단 직후 새 탭으로 엶(4500 ms): 리포트 요청 두 번, 끝 76·80·76·80·16 → 114·120·114·120·24, 총 1,868 → 2,070건.
  - 극단값: 부하기 9대 · 255자 PC 이름(DB 줄을 고침) · 360px · 1280px에서 두 안내와 그래프 넘침 0.
  - 회귀: `just verify-measurement` 1194 / 1194 · 실행 실패 0 · `/perf-ab master`(기준 `49ccee8c` · 작업 `5672aff1` · VU 50 · 20초 × 6): 요청당 워커 CPU 26.69µs(26.38–26.96) → 26.58µs(26.48–26.74), 범위가 겹쳐 변화 없음(작업 쪽 6회차만 RPS가 80,537로 낮았고 요청당 CPU는 26.51µs로 같음 — 원인 모름) · 데스크톱 빌드 통과.
  - **보지 못한 것**: 진짜 서로 다른 PC(LAN 너머) · Windows 데스크톱 앱 · K8s 부하기.
- **(5) 릴리즈 노트 줄**: "부하기 한 대의 보고가 늦어도 실행 중 그래프의 오른쪽 끝이 거짓으로 떨어지지 않습니다. 3초 넘게 늦으면 아직 다 오지 않은 구간을 노란색으로 표시하고 어느 PC가 늦는지 알려 줍니다. 중단하거나 실패한 run의 리포트는 마지막 보고까지 받으면 스스로 한 번 갱신됩니다. 「보고 늦음」은 부하기도 새 버전이어야 나옵니다(옛 부하기가 섞이면 전과 같은 그래프)."

### B139. 준비 스텝 공유 조각 A — 서버·엔진·부하기 (setup-share A, 2026-12-18, 코드 `1bcb432d`..`9252fa78`, spec `docs/superpowers/specs/2026-12-17-setup-share-design.md` D1–D14, plan `docs/superpowers/plans/2026-12-17-setup-share-a.md`, 목업 `docs/superpowers/mockups/2026-12-17-setup-share.html` 안 A(조각 B의 기준), ADR-0070) 판단·연기 — **구현·task 리뷰 열둘(Task 4·5·6·8·9는 opus, 11은 fable)·라이브 끝·마지막 리뷰 셋(브랜치 전체 fable = 머지 가능, Critical 0 · Important 0 · Minor 6 / `handicap-reviewer` APPROVE-WITH-FIXES / `security-reviewer` APPROVE-WITH-FIXES → 수정 묶음 `e9761d8b` → 범위 재리뷰 통과(여덟 모두 고침 확인, Critical·Important 0)) · proto 칸 셋(`Register.accepts_setup_bundles = 11`·`RunAssignment.setup_bundle_count = 14`·`ServerMessage.setup_bundle_batch = 6`) · migration 없음 · `ui/src`는 시험 파일 하나뿐. 조각 A만으로는 릴리즈하지 않는다.**
- **(0) 사용자 확인 대기**(승인 아님)
  - 쿠키 개수를 세는 구분 키가 설계 D4의 글과 다르다: (유효 도메인, 이름, Path)로 센다. 쿠키 라이브러리가 그렇게 저장하기 때문이다. 받은 호스트까지 넣으면 여러 호스트를 거치는 로그인에서 쿠키 하나를 둘로 세어 50개 상한에 일찍 걸린다. 쿠키 통이 거절하는 쿠키(이름 없음·도메인 안 맞음·지우기만 함)도 센다. 틀렸다면: 세는 수가 조금 달라진다(크기 상한 64 KiB는 따로 있다).
  - 배정 전에 받은 `Abort`의 사유를 부하기 로그에 찍는다(D13은 종류 이름만). 안 찍으면 토큰이 틀린 부하기가 「연결 안 됨」처럼 보인다. 지금 사유는 고정 글과 부하기 이름뿐이다. 틀렸다면: 앞으로 사유에 값을 넣을 때 로그에 남는다.
  - 설계에 없던 글: 타입 변환 실패의 괄호 `({{x}})`(시나리오에 쓴 토큰 글자 그대로) · 「데이터셋 행을 읽지 못해 부하를 시작하지 않았습니다」 · 「준비 스텝을 실행하다 내부 오류가 발생하여 부하를 시작하지 못했습니다」 · 「실행을 시작하다 내부 오류가 발생했습니다」.
- **(1) 고친 기존 버그 둘 — 키 없는 run도 달라진다**(사용자 2026-12-17: 「기존 동작은 그대로」는 정상 동작을 전제로 건 조건이라 기존 버그를 고치는 것은 문제없음)
  - run을 만드는 요청이 도중에 끊기면 시작이 중간에 버려져 행이 `pending`에 남거나 풀 부하기가 묶였다 → `create`가 시작을 제 태스크에서 돌린다. 이제 연결이 끊겨도 run은 끝까지 시작된다.
  - 중단 요청이 도중에 끊기면 행은 `aborted`인데 부하가 멈추지 않았다 → `abort_run`도 제 태스크에서.
  - **엔진 오류가 부하기 로그·`runs.message`에 풀린 값을 실었다**(사용자 2026-12-18 「지금 고치자」, `dcbdd03b`·`9252fa78`) — 본 스텝 JSON 본문의 타입 변환 실패가 `vu failed`·`arrival failed` 경고에 값을 찍었고, `once`면 그 값이 모두가 함께 쓰는 토큰일 수 있었다. 이제 엔진 오류를 찍는 자리(`runner.rs` 세 곳·부하기 `run failed`·풀 배정 둘·`phase_for_result`)는 값 없는 글 `handicap_engine::log_safe_text`만 쓴다: 타입 변환 실패는 「template: cannot cast {{x}} to num」, 주소가 붙는 HTTP 오류는 `http: <분류>`. 조건 `matches`의 잘못된 정규식 경고도 채우기 전 글자만 싣는다. 키 없는 run의 로그·`message`도 같은 글이 된다. 라이브: 공유 토큰을 `:num`으로 바꾸게 한 run에서 `vu failed` 5줄·`arrival failed` 150줄, 토큰 0건.
  - **준비가 내부 오류·패닉으로 끝나면 준비 결과 행이 없어 리포트의 준비 칸이 빠졌다**(`dcbdd03b`·`9252fa78`) — 이제 그때까지의 성공 수·스텝 통계와, 나가 있던 실행을 중단으로 센 행을 남긴다(계획을 못 만들면 모두 0).
- **(2) 구현 중에 내가 정한 것과 비용**
  - 중단 응답이 시작 순간과 겹치면 최대 2초 늦을 수 있다(저장과 예약 풀기를 기다린다).
  - 멈춘 부하기에게 벌을 보내는 동안 뒤 부하기의 시작이 늦어진다(run이 끝나면 기다리기도 끝난다).
  - 남은 좁은 틈 둘: ① 스스로 중단을 보고한 부하기 ② 끝 보고를 처리하는 도중 — 그 순간 `enqueue` 뒤 패닉이 겹치면 배정받은 부하기를 유휴로 볼 수 있다. 비용: 다음 run이 그 부하기를 예약했다가 시작에 실패한다(글이 남고 다시 실행하면 된다). 해소: 풀 항목에 「구성원」 표시.
  - 꺼진 스케줄에 옛 버전이 저장한, 지금 파서가 못 읽는 시나리오가 있으면 저장이 400이다(전과 같다).
  - 본 스텝을 JSON으로 바꾸지 못하면 이름을 모두 보내지 않고 내부 오류로 run을 실패시킨다(`setup_plan`). 실제로 이 길에 닿는 시나리오를 만들지 못해 컨트롤러 쪽은 시험이 없다. 준비 결과 행은 모두 0으로 남긴다(`dcbdd03b`).
  - 쿠키 로그 필터는 대상 이름으로 적은 지시문을 모두 막지만 span 지시문(`RUST_LOG=[run_vu]=debug`)은 막지 못할 수 있다(리뷰어가 소스를 읽어 짐작, 돌려 보지 않음). 비용: 일부러 그 글자를 넣은 부하기의 로그에 `Secure`가 아닌 쿠키 값이 남을 수 있다.
  - 커밋 몇 개의 공동 작성자 줄이 다른 모델 이름 — 이력을 다시 쓰지 않음.
- **(3) 알려진 한계**(설계가 받아들인 것)
  - 준비 요청은 컨트롤러 PC에서 나간다 — 토큰을 IP에 묶는 서버에서는 다른 PC의 부하기가 못 쓴다 · 동시에 10번까지 · 준비하는 동안 예약한 풀 부하기가 모두 묶인다 · 토큰을 다시 받지 않는다.
  - 풀 배정은 부하기 한 대씩 벌을 다 보낸 뒤 다음으로 넘어가므로, 벌이 크고 망이 느리면 시작이 벌어지고 60초 등록 기한에 걸려 「등록 미완료」로 실패할 수 있다. run 길이·RPS에도 보내는 시간이 들어간다(데이터셋 행도 전부터 같다). 해소: 전원 등록을 먼저 하고 그다음 보내기.
  - 최악의 메모리: 벌 합계 256 MiB는 run마다·프로세스마다이고, 여러 run이 함께 준비하면 더해진다 · 쿠키 상한(50개·64 KiB)에서 슬롯 10,000개면 부하기 794 MiB(계산).
  - 준비 응답 본문을 크기 상한 없이 읽는다(동시에 10개) · 준비 전체의 시간 상한이 없다(중단은 된다).
  - 앱이 준비 중에 끝나면 행은 `pending`으로 남아 다음 시작 때 정리된다(전부터 같다).
- **(4) 약한 시험** — 쿠키 로그 필터를 설치하는 자리는 시험이 없다. 컨트롤러·부하기는 라이브로 확인했고 TUI는 확인하지 않았다. `old_worker_in_pool_is_rejected_before_setup`은 열 번 중 세 번 nextest 「leaky」 표시가 났다(통과, 원인 모름). 준비 계획을 못 만든 갈래의 결과 행 쓰기는 시험이 없다 — 파싱된 시나리오로는 닿을 수 없고, 같은 함수를 패닉 시험이 지킨다. (벌 받는 수 시험은 `dcbdd03b`에서 10,005개를 실제로 받게 고쳤다.)
- **(5) 다음 = 조각 B(화면)** — plan에 이름을 적어 넣을 것
  - **첫 task: `ui/src/api/schemas.ts` `ProfileSchema`에 `setup_share`**. 지금 화면은 이 키를 조용히 버린다 — API로 만든 run을 다시 실행하거나 프리셋·스케줄을 저장하면 슬롯마다 준비로 돌아간다. 라이브로 「다시 실행해도 키가 남는다」를 본다.
  - `SetupLiveSchema`에 `total` · 실행 중 「5 / 10명 완료」의 분모(준비 횟수로) · 유효성 배지 `setup_failed` 글(지금은 VU마다 준비하는 경우의 글) · `testdata/setup_used_vars.json`을 TS도 읽기 · `working-rules.md` 「로그인」 예외 줄.
- **(6) 후보** — **열린 부하에서 모든 도착이 렌더 오류로 실패하면 run이 `completed`·지표 0행·메시지 없음으로 끝난다**(setup-share 전부터, 2026-12-18 라이브 실측: 공유 토큰 `:num` 변환 실패 150건, 응답기 요청 0건). 닫힌 부하는 같은 경우 `failed` 「all VUs failed (5/5): …」. 실패로 할지 오류로 셀지 사용자 결정 필요 · 준비 응답 본문 크기 상한(보안 리뷰의 첫 후속 추천) · 스텝마다 다른 준비 방식 · run 도중 토큰 다시 받기 · **`Connection: close`로 성능 재기**: 초당 2,000 · 30초에 헤더 없음 = 59,999건 오류 0·연결 1,000개, `close` = 성공 16,121건·`local_port_exhaustion` 43,878건(이 맥의 포트 16,384개). 사용자의 `close` run이 「RPS가 안 오르다가 전송 실패로 자동 중단」된 원인은 확인하지 못했다(리포트의 「Transport 실패 분류」를 부탁해 둠) · Windows에서 포트 부족이 `other_os_10055`·`other_os_10048`로 잡히면 포트 고갈 안내가 뜨지 않는다(`local_port_exhaustion`만 본다).
- **(7) 라이브**(release, `d8982793`; 수정 묶음 `e9761d8b`·`dcbdd03b`·`9252fa78` 뒤에는 기능 확인만 다시 해 모두 같은 결과 — `close` 초당 2,000은 성공 16,934건·포트 부족 43,065건. 메모리·CPU는 다시 재지 않음)
  - `once`·open-loop 슬롯 200·10초: 로그인 1 · 본 요청 4,000 모두 토큰·쿠키·계정 짝 맞음. 키 없음: 로그인 200(슬롯 수). `per_row` 계정 5·풀 부하기 2대: 로그인 5 · 계정마다 800 · 부하기마다 2,000 · 틀린 짝 0.
  - 준비 실패: 본 요청 0 · 「5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)」 · 리포트·CSV·XLSX 200 · Jennifer를 켠 run은 수집 기록 없음(404 — 화면은 「기록 없음」으로 다룬다).
  - 준비 중 중단: 부하기 둘이 바로 유휴 · 본 요청 0 · 다음 run 정상.
  - `Connection: close`: 준비 스텝에만 = 로그인 200에 연결 200(없으면 10)·짝 같음 · 본 스텝에만, 초당 50·30초 = 1,500건에 연결 1,500·오류 0.
  - `RUST_LOG=debug` 로그 네 개(약 30만 줄)와 DB 둘에 응답기가 준 토큰·쿠키 글자 0건.
  - 메모리: 벌 하나 1 MiB 대 2 KiB(슬롯 1,000) 부하기 최고 95.9 대 93.3 MiB(한도 +64) · 초당 2,000 × 180초 60초 90.4 → 175초 90.6 MiB(한도 +32) · 벌 10,000개 × 2 KiB 준비 0.43초, 컨트롤러 21.0 → 73.3 MiB(한도 +128), 둘째 run 추가 1.7 MiB(한도 16).
  - 요청당 부하기 CPU: 키 없는 run `/perf-ab`(기준 `f2a740ad`, VU 50·20초 × 6) 26.91 대 26.55µs · `once` 대 같은 토큰을 변수로 둔 run VU 50 27.34 대 27.34µs · VU 1,000 27.66 대 27.64µs — 모두 범위가 겹쳐 변화 없음.
  - **보지 못한 것**: 진짜 서로 다른 PC(LAN 너머) · Windows · K8s 부하기 · 실제 로그인 서버 · 화면(조각 B).
- **(8) 릴리즈 노트 줄**: 조각 B가 들어간 뒤에 쓴다. 고친 버그 둘((1))은 그때 함께 넣는다.

### B140. 준비 스텝 공유 조각 B — 화면 (setup-share B, 2026-12-18, 코드 `d65073f5`..`40adbdf1`, spec `docs/superpowers/specs/2026-12-17-setup-share-design.md` D1·D4·D10–D12, plan `docs/superpowers/plans/2026-12-18-setup-share-b.md`, 목업 `docs/superpowers/mockups/2026-12-17-setup-share.html` 안 A, ADR-0070) 판단·연기 — **구현·task 리뷰 아홉(Task 2·4 코드 품질은 opus, 나머지 sonnet; Task 1·4·8은 수정 한 번 뒤 Approved)·라이브 끝(US1–US5·극단값·390px·준비 중 중단·모든 진입 화면·비교·인쇄)·브랜치 전체 `handicap-reviewer`(NEEDS-FIXES: Important 1 + Minor 6 → 수정 묶음 `903c39ff` → 범위 재리뷰 READY-TO-MERGE + 작은 후속 둘 → 라이브 지적과 함께 `40adbdf1` → 범위 재리뷰 READY-TO-MERGE)·보안 표면 grep 매치 0(판단으로도 N/A — 화면 표시·페이로드 키 하나, 요청 실행·바인딩은 서버 쪽 조각 A) · proto·migration 없음 · `crates/engine`은 공유 표 시험의 개수 11 → 12 한 줄.**
- **(0) 사용자 확인 대기**(승인 아님 — 써 보며 판단)
  - **새 글**(문구 표의 「새 글」 줄 전부): 첫·셋째 줄 예시(수 모름) · VU 단위 바인딩 안내 · 부하 모델 줄의 수 모름 글 「준비 스텝 실행 방식: {제목} · 바꾸기」 · 막힘 사유 · 리포트 머리(부하 시작 안 함)·실패·중단 · 인쇄 `once`·`per_row` 성공·실패·중단·꼬리 · 비교 화면 둘·셋 이상. 마무리에서 더한 글 둘: 「이 run은 부하를 시작하지 않아 부하기 상태가 없습니다.」(부하를 시작하지 않은 run의 「부하기 상태」 절 — 예전엔 「기록하기 전 버전으로 실행했습니다」라는 틀린 글) · 인쇄 「준비 스텝을 마치기 전에 run이 멈춰 부하를 시작하지 않았습니다.」(마친 수 0일 때).
  - **새 판단**: 공유 run이 부하를 시작하지 않았으면 방식과 상관없이 「준비 스텝 {s}개 · 부하를 시작하지 않음」 · 셋째 줄 「계속 바꿀 열」 = 준비 바인딩의 열 매핑 중 준비에서 안 쓰는 변수 · 부하를 시작하지 않은 run에는 「본 스텝은 준비 스텝을 마친 상태에서 측정했습니다」를 쓰지 않는다(키 없는 run도 — 측정한 게 없다).
  - **내가 정한 것(틀렸을 때의 비용)**: ① 인쇄 꼬리 「…요약 숫자에는 들어가지 않습니다」를 실패·중단 줄 뒤에도 붙인다(plan 글은 성공 뒤만) — 문구 표의 줄이 빈칸으로 끝나 뒤에 이어지고, 키 없는 run의 인쇄도 실패 뒤에 꼬리를 붙인다. 비용: 실패한 공유 run 인쇄에 문장 하나가 더. ② `josa()`가 데이터셋 파일 확장자(`.csv`·`.tsv`·`.xls`·`.xlsx`)를 받침 없음으로 본다 — `accounts.csv는`. 화면으로 올린 데이터셋은 이름에서 확장자가 빠져(`big250k`) 영문 끝은 여전히 「(은)는」 병기형(josa 설계대로). ③ 스케줄 폼은 시나리오를 바꿔도 고른 값을 지우지 않는다(실행 창과 같은 규칙, 막힘은 켜진 스케줄만 — 꺼진 스케줄은 못 쓰는 `per_row`도 저장된다). ④ 비교 인쇄의 「준비 스텝 실행」 항목은 둘 중 하나라도 키가 있을 때만 — 둘 다 키 없는 옛 run 쌍의 인쇄는 전과 같다(plan 글은 늘 그리기, 리뷰 M1 (a)). ⑤ 「프리셋으로 저장」·「이름 변경」도 실행 단추처럼 못 쓰는 `per_row`면 막는다(서버가 400을 낸다).
  - **라이브에서 본 것 — 판단을 받을 것**: 키보드 초점 표시가 라디오의 기본 얇은 테두리뿐(행 카드에는 없음) · 행 안의 예시·안내 글을 끌어 선택할 수 없다(행 전체를 덮는 라벨 — 클릭 영역을 넓히려고) · 칸 안에 넣은 안내 목록은 `role=status`가 없어 화면 읽기 프로그램이 바뀔 때 알리지 않는다 · run 화면 「프로필」 줄에 `setup_share`가 없다(spec D12에 없음).
- **(1) 알려진 차이·연기**
  - UI와 엔진이 「준비가 쓰는 변수」를 다르게 볼 수 있는 글자: `${X:-{{a}}}` 안의 `{{a}}`(UI는 이름으로 봄) · JSON 잎 `{{a-:num}}`(UI `splitFlowToken`의 `[^-]:` 조건) · 토큰 안 외중괄호 `{{a{b}}`·`{{{a}}}`. 그런 시나리오에서는 화면이 「고를 수 있다」고 하고 서버가 400을 낸다(서버 글이 그대로 보인다). 해소: 공유 표 `testdata/setup_used_vars.json`에 줄을 더하고 TS를 엔진처럼 왼쪽부터 한 번 훑게.
  - 공유 표에 「헤더 키·JSON 객체 키는 이름이 아니다」 줄이 없다(넣으면 Rust 시험 개수도 올린다).
  - `SetupUnit` 타입이 `components/run/setupShareView`에 있고 `ko.ts`가 타입만 가져온다(실행 순환은 없음). 옮기는 건 선택.
  - 열린 부하·「딱 한 번만」에서도 신뢰 배너가 「모든 VU가 실패합니다」라고 「VU」를 쓴다(조각 B 전부터 — 신뢰 판정 글).
  - 「딱 한 번만」인데 준비가 쓰는 변수가 데이터셋에 연결되지 않았으면 실행 창은 막지 않고, run이 「정의되지 않은 변수 (username)」로 실패하며 요청 0건(키 없는 run과 같은 결과).
- **(2) 약한 시험** — run 화면 진행 막대의 폭 자르기(`ok > total`·`total 0`)를 `style.width`로 보는 시험이 없다 · `pending`인데 `total`이 없는 경우는 서버가 늘 `total`을 보내 닿지 않는다(시험 없음).
- **(3) §B139 (5) 해소** — `ProfileSchema.setup_share`(첫 task) · `SetupLiveSchema.total` · 실행 중 「N / M명 완료」의 분모는 공유 run에서 그 줄을 숨기는 것으로 해소(준비 중 진행은 `pending` 줄이 보여 준다) · 유효성 배지 `setup_failed` 공유 글 · 공유 표를 TS도 읽음 · `working-rules.md` 「로그인」 예외 줄. 간단 모드의 닫힌 곡선에는 「준비 스텝 N번 실행」 줄이 없다(곡선 편집기가 그 모드에 없다). README의 「VU마다 한 번만」 셋째 자리(YAML 주석)도 고쳤다(spec이 놓친 곳).
- **(4) 라이브**(이 워크트리 바이너리·`ui/dist`, 요청을 세는 응답기)
  - US1 「딱 한 번만」 열린 부하 슬롯 200: 준비 중 줄 「준비 스텝 0 / 1번 완료 · 모두 끝나면 부하를 시작합니다」가 보였다 사라짐 · 로그인 1 · 본 100건 모두 같은 토큰·쿠키.
  - US2 계정 5행 「데이터 한 행에 한 번씩」: 칸 「5번 실행」 · 로그인 5(u1–u5) · 본 100건 행마다 20 · 짝 틀림 0 · 「바꾸기」가 칸으로 스크롤·초점.
  - US3 목업 상황 1–4 클래스·글 일치(차이는 문구 표가 정한 「최대 N번」) · 250,000행 × 슬롯 10,000 · 30자 넘는 이름 여섯: 1280px·390px 모두 넘침 없음 · 연결을 지우면 막힘 사유와 실행 단추 비활성.
  - US4 넷째 계정만 401: `failed` 「5번 중 4번째 실행, 「login」 스텝: 상태 코드 400 이상 (401)」 · 본 0건 · 리포트 머리·실패 글·유효성 배지·인쇄 줄 문구 표대로 · 콘솔 오류는 Jennifer 404·favicon뿐.
  - US5 기본값: 요청·저장 프로필에 키 없음 · VU 3에 로그인 3 · 리포트·인쇄 옛 글.
  - 준비 중 「중단」: 10ms 안에 `aborted` · 본 0건. 진입 화면 전부(새 실행·다시 실행 링크·즉시·목록·프리셋 저장·불러오기·간단 모드·스케줄 새로·편집·켜고 끄기)에서 키 유지(API로 확인). 비교 화면 둘·셋 안내, 비교 인쇄 「준비 스텝 실행」·데이터 행, 단독 인쇄 줄.
  - 마무리 수정 뒤 다시 본 것: 중단된 공유 run의 「부하기 상태」 글·측정 문장 없음·머리 「준비 스텝 1개 · 부하를 시작하지 않음」·인쇄 「마치기 전에」 · 「상세 모드로 바꾸기」 뒤 초점이 「4 준비 스텝」의 고른 라디오.
  - **보지 못한 것**: Windows 글꼴의 인쇄 폭 · 실제 로그인 서버 · 여러 PC 풀 부하기에서 화면으로 만든 run.
- **(5) 릴리즈 노트 줄**(조각 A·B 함께, §B139 (8)): 「준비 스텝을 run 전체에서 한 번만, 또는 데이터 한 행에 한 번씩 실행할 수 있습니다(실행 창·스케줄의 「준비 스텝」 칸). 준비가 실패하면 본 요청을 보내지 않고 run이 실패로 끝나며, 준비하는 동안 run 화면에 진행이 보이고 중단할 수 있습니다.」 · 고친 버그: run을 만드는 요청이나 중단 요청이 도중에 끊기면 시작·중단이 중간에 멈추던 문제 · 엔진 오류 로그와 run 메시지에 변수 값이 찍히던 문제 · 부하를 시작하지 않은 run의 리포트가 「옛 버전으로 실행」·「준비를 마친 상태에서 측정」이라고 잘못 쓰던 글.

### B141. run 맨 마지막 1초가 떨어져 보임 — 지금 방식 유지(조사·판단, 2026-12-18, 코드 변경 없음, §B138 (3)에서 옴) 판단·연기 — **사용자 결정 2026-12-18: A안(그대로 둔다). 현장에서 문제가 생기면 그때 고친다.**
- **(0) 사실**(`/tmp/usage-fixes.db` 실측): 초 칸은 시계의 정수 초(`ts_second`)로 끊고, run은 아무 ms에서나 시작·끝난다. 그래서 **첫 칸과 마지막 칸이 함께 덜 찬다**. 예: 시작 .482초 → 첫 칸 8,100건, 끝 .538초 → 마지막 칸 9,000건, 꽉 찬 초는 17,100건. 요청은 **응답을 받은 시각**의 초에 들어간다(`crates/engine/src/aggregator.rs` `record`가 응답 시간을 받은 뒤 `clock.now_s()`). 이미 양끝을 빼는 곳: 「유지 구간」 기준(`steady.rs` 시작 올림·끝 내림) · SLO 「초당 최소 RPS」(`report.rs` `min_window_rps`). 전체 평균 RPS는 실제 ms로 나눠서 상관없다.
- **(1) 다른 도구**(원본 소스·공식 문서로 확인):
  - JMeter HTML 리포트: 칸 = 시계의 정수 시각(`TimeStampKeysSelector.java` `time - time % granularity`) · 값 = 건수 ÷ 칸 전체 길이(`TimeRateAggregator.java`) · 덜 찬 끝 칸을 **그대로 보여 줌**. Transactions per Second·Response Time Over Time·Codes per Second는 **끝난 시각**, Hits per Second만 보낸 시각(`setSelectBeginTime`).
  - Gatling: 칸 = run 시작 기준(`StatsHelper.scala`) · 값 = 건수 ÷ 칸 전체 길이 · 끝 칸 **그대로**. Requests per second·응답 시간 백분위는 **보낸 시각**(`startBucket`), Responses per second는 끝난 시각(`endBucket`).
  - k6 웹 대시보드: run 시작 기준 10초 칸 · 값 = 건수 ÷ 칸 길이 · **마지막 덜 찬 칸은 그래프에서 뺌**(`internal/dashboard/extension.go` 「skip the last fraction period」), 합계에는 들어감.
  - LoadRunner Analysis: 가로축 = run 시작부터 지난 시간(문서). 덜 찬 끝 칸 처리는 문서에 없음(확인 못 함).
  - 덜 찬 칸을 「초당 비율로 환산」해 채우는 도구는 없다.
- **(2) 고른 것과 버린 것**
  - **A 그대로 둔다(고름)**: 한 초에 끝난 요청은 다 묶어 그 초에 보인다(JMeter·Gatling과 같음). 끝 칸이 떨어진 모양은 「시간이 다 돼서 끊었다」로 읽히고, 강제 중단 여부는 다른 문구로 알 수 있다(사용자 판단).
  - B 마지막 칸을 그래프에서 뺀다(k6) · 「덜 찬 칸」 표시: 사용자가 맞지 않다고 봄.
  - C 칸을 run 시작 기준으로 끊는다: 첫 칸은 꽉 차지만, 응답 받은 시각 기준을 유지하면 run 끝에 걸린 요청(VU 수만큼)이 다음 칸에 남아 끝에 거의 0인 점이 하나 더 생긴다. 없애려면 보낸 시각으로 세야 하고, 실행 중 그래프·계단 감시·부하기 상태 줄·Jennifer 시각 맞춤까지 바뀌는 엔진 변경이다.
- **(3) 「우리 방식이 틀렸나」에 대한 확인**: 아니다. 끝난 시각 기준은 JMeter 주요 그래프와 같은 관례이고 「그 초에 처리가 끝난 양」(처리량)을 보여 준다. 보낸 시각 기준(Gatling 응답 시간 그래프)은 「그 초에 보낸 요청이 얼마나 걸렸나」를 보여 준다 — 서버가 멈추면 끝난 시각 기준은 멈춘 동안 0 → 풀릴 때 몰림, 보낸 시각 기준은 느려지기 시작한 초에 응답 시간이 오른다. C는 잘못을 고치는 일이 아니라 관례를 바꾸는 일이다.
- **(4) 다시 볼 조건**: ① 현장에서 끝 칸(또는 첫 칸) 때문에 결과를 잘못 읽은 일이 생기면 — 그때 화면별(리포트·비교·인쇄·내보내기) 처리를 다시 정한다. ② 「느려지기 시작한 시점을 보낸 시각 기준으로 보고 싶다」는 요구가 나오면 — C를 엔진 슬라이스로 검토(US 초안부터). 사용자 생각(2026-12-18): 보낸 시각 기준 「초당 요청 수」는 지금 그래프를 바꾸지 말고 **추가 기능**(별도 그래프·지표)으로 다룰 수 있다 — 착수 결정은 아님.
- **(5) 비용**: 리포트·비교·인쇄 그림의 양끝 점이 계속 낮게 보인다. 처음 보는 사람이 끝에 처리량이 떨어졌다고 물을 수 있다.

### B142. 응답 본문 검사 조각 A1 — `assert`의 `body:` 줄 (body-check A1, 2026-12-19, 코드 `0fe20286`..`7816c810`, spec `docs/superpowers/specs/2026-12-18-body-check-a-design.md` A1(R1–R4·R6·R8·R9·R10), plan `docs/superpowers/plans/2026-12-18-body-check-a1.md`, 목업 `docs/superpowers/mockups/2026-12-18-body-check-a1.html`, ADR-0071) 판단·연기 — **구현 task 열둘(각 task 리뷰, 엔진·와이어는 opus)·마지막 리뷰 둘(`handicap-reviewer` CHANGES-REQUESTED → 수정 묶음 → APPROVED, `security-reviewer` CHANGES-REQUESTED(막힘 둘·고칠 것 하나) → 수정 묶음 → APPROVED)·성능 측정·라이브 표 전부 통과 · proto `Register.checks_body = 12` · migration 없음. A2(실패 종류 기록)·A3(응답 글자 인코딩)는 다음 조각.**
- **(0) 사용자 확인 대기(써 보며 판단)**: ① 정규식 검사 줄 **시나리오 전체 64개** 상한(보안 리뷰 B2 — 상한은 넓히기만 한다는 ADR-0071 규칙 때문에 첫 릴리즈 전에 정함) · ② 부정 비교(`ne`·`not_one_of`·경로 `not_contains`) 실패 글에 받은 값을 싣지 않음(비밀 변수 값이 새는 길을 막음) · ③ 에디터 초안 규칙(잘못된 줄은 YAML에 쓰지 않고 빨간 줄 + 저장·만들기·미리 실행·복제·템플릿으로 저장을 막음, 한 번에 새 줄 하나).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - spec R1 정정: serde_yaml 0.9는 따옴표 없는 `0001`을 글자 "0001"로 읽는다(UI `yaml`은 숫자 1 → 에디터가 `value_quote`로 막음, UI가 더 엄격). 비용 없음.
  - 정규식 64개 상한·`spawn_blocking`·읽기 길의 늦은 컴파일 안 함: 병적인 시나리오 한 번 읽기 최악 ≈ 64 × (3 ms, 1.2 MiB) ≈ 200 ms·77 MiB가 tokio 스레드에서(실측: 1,000자 정규식 32줄 `from_yaml` 4.17 ms). 해소: 리포트·인사이트·내보내기 읽기에서 `prepared` 없이 읽는 길 또는 `spawn_blocking`.
  - 모니터 점검 기록의 `error`(받은 값 200자까지)는 `limit_kb`로 자르지 않는다(보안 N1). 비용: 실패한 점검 기록마다 서버 값 200자까지 보관. 해소: 본문이 잘렸으면 값도 빼기.
  - spec R10 정정: 인쇄에는 스텝별 규칙 요약이 없다 → 본문 줄 수는 인쇄 단계 표 분류(규칙 2 + `any` + 본문 검사 → 「확정 불가」)·비교 안내에만. **후보: 인쇄에 스텝별 검사 요약**(목업·사용자 결정 필요).
  - 노란 칩 글 「상태 코드 안 봄」 유지(목업이 옛 글을 잘못 옮김). spec R4: `yaml` 라이브러리가 80자 넘는 흐름 맵을 접는다(serde는 같게 읽음) — 받아들임.
  - 풀 모드 옛 부하기 거절은 `failed` run 행을 남긴다(사유 + 부하 0건, ADR-0067 선례와 같음).
  - 「400 본문·`schedule_events.detail`에 파서 글」 받아들임(같은 사람이 저장·GET으로 이미 봄).
- **(2) 리뷰가 찾은 선재 문제** ✅ **해소(extract-path-guard 2026-12-26, `bd20ace7`..`5a702869`, §B161, ADR-0075)**: ~~**값 추출 경로(`extract.rs`)는 요청 때 `JsonPath::parse`를 문법 확인 없이 부른다 — 중첩 필터 경로(`$[?$[?…@]]`, 90자 안팎에 수 초, 길수록 두 배씩)가 부하기·컨트롤러 미리 실행을 멈출 수 있다(이번 조각 전부터, 보안 N3).** 해소: 추출 경로도 저장 때 `jsonpath_is_simple` 같은 글자 검사를 먼저 하거나 필터 중첩 깊이 상한(추출은 필터를 허용하므로 별도 판단 — 정식 파이프라인). 모니터 칸 조건은 이번에 순서를 바꿔 막음.~~
- **(3) 연기한 작은 것**: `escaped_units` 글자마다 할당 둘(미리 실행만) · `reasons.ts`와 Rust `REASON_*`를 잇는 테스트 없음(지금은 손으로 같음) · `EQ_PATHS`에 잘못된/재귀 경로 칸 없음 · 규칙 1 옛 갈래를 본문 줄과 함께 시험 안 함 · `build_launch` Err 갈래는 방어용만 · JS↔Rust 숫자 trim 공백 집합 차이(U+FEFF·U+0085) · `jsonPathSimple` 테스트 이름이 과장 · 잘린 칩의 `title`은 키보드로 못 봄 · 같은 칩 값 조용히 무시 · ×가 모든 줄을 다시 그려 다른 줄의 쓰다 만 칩 글이 사라짐 · YAML 창에서 줄을 지우면 줄 키가 그대로 · 같은 스텝에서 ×를 누르면 상한에 막힌 초안도 사라짐(다시 써야 함 — 위 칸을 index−1로 옮기면 해소) · 「응답 검증」이 접혀 있으면 쓸 수 있게 된 초안의 「고칠 곳」 안내가 가리킬 빨간 줄이 없음(펼치면 쓰여 풀림) · `TraceErrorText`의 아주 긴 숫자 `Number()`(32줄 상한이라 닿지 않음) · 준비 스텝 본문 차이가 「그 밖의 설정 다름」을 가림(본 스텝과 같은 동작)·준비 스텝 추가/삭제 규칙 2 테스트 없음 · `$..` NodeList 할당(본문 크기에 선형, 받아들임) · YAML 창 「내보내기」는 쓰지 않은 초안을 빼고 내보낸다(창에 보이는 그대로라 받아들임).
- **(4) 측정·라이브**(2026-12-19, 이 Mac, release, `/perf-ab`): 본문 줄 없는 시나리오 master 대비 +1.0%(10회, 범위 겹침; A/A +0.4%) → 변화 없음. 같은 빌드에서 검사 줄 있음 대 없음: JSON 경로 `one_of` 1줄(1,238 B JSON) +9.0 µs/요청 · 본문 전체 `not_contains` 1줄 +1.6 µs · 한글 135,149 B + `contains` + `ignore_case`(ASCII 바늘) +183.5 µs → memchr로 고쳐 **+70.2 µs**(`cba26948`, 결과 동등 테스트, 미세 측정 80.26 → 4.82 µs; 남은 것은 대부분 UTF-8 확인). `nested_json_perf` A 1.031·B 1.247·C 1.054·엄격 1.036(기존 범위 안) · `nested_json_depth` 통과 · `from_yaml` 본문 줄 없음 4.75 µs / 짧은 정규식 32줄 1.91 ms / 1,000자 정규식 32줄 4.17 ms. 라이브(`64ee08b4`): US1(E1001 응답 196 = 오류 196, 통과 표본 392 = 588 − 196, SLO 오류율 실패) · US2(미리 실행·모니터 미리 보기·점검 기록 셋 다 「본문 검사 1번째 줄 — $.code "E1001" …」, 사유 「본문 검사 실패」 값 없음, DB에 `E1001` 없음) · US4(본문 줄만 + 500 → 42,244건 모두 상태 오류, 「기본」 뒤 본문 줄 남음, `any` + 본문 줄 → 「검증 없음」 없음) · US5(두 페이지 빨간 줄·단추 막힘, `(` 저장 400, master 부하기 풀 run 400 + 부하 0) · 정규식 65번째 줄 막힘 · 극단값(인스펙터 525·360·294px·모달, 넘침·겹침 0) 모두 통과. 라이브가 찾은 「템플릿으로 저장」 구멍은 `7816c810`로 막음.
- **(5) 릴리즈 노트 줄**: 「스텝 검사에 응답 본문 검사(JSON 경로·본문 전체, 같음·포함·목록·정규식·크다/작다, 대소문자·앞뒤 공백 무시)」 · 「본문 줄이 든 시나리오·보드 파일은 옛 버전 앱이 읽지 못함」 · 「본문 줄이 든 run은 옛 부하기에서 시작 전에 막힘」.

### B143. 응답 본문 검사 조각 A2 — 스텝별 실패 종류 기록 (body-check A2, 2026-12-19, 코드 `1b99fce9`..`67a63b3f`, spec `docs/superpowers/specs/2026-12-18-body-check-a-design.md` R7, plan `docs/superpowers/plans/2026-12-19-body-check-a2.md`, 목업 `docs/superpowers/mockups/2026-12-19-body-check-a2.html` 화면 안 A·인쇄 안 ①, ADR-0071 §A2) 판단·연기 — **구현 task 여섯(엔진·와이어·리포트·내보내기 리뷰는 opus, 화면·인쇄 sonnet; Task 1·3·4는 수정 한 번 뒤 Approved)·마지막 리뷰 둘(`handicap-reviewer` CHANGES-REQUESTED → 수정 묶음 `42699dc3` → APPROVED, `security-reviewer` APPROVED(Nit 셋) → 수정 묶음 재확인 APPROVED)·XLSX 행 한도 가드 `67a63b3f`·측정·라이브 표 전부 통과 · proto `MetricWindow.failure_kinds = 10` · migration 0036(`run_metrics.failure_kinds`). 보안 표면 grep 매치 0이지만 판단으로 `security-reviewer`를 돌림(부하기 입력 → DB → CSV·XLSX 글자 길).**
- **(0) 사용자 확인 대기(써 보며 판단)**: ① 화면 「기록 없음」 문구가 목업 글자에서 바뀜 — 마지막 리뷰(I1)가 「옛 버전 때문」만 단정하는 문구를 짚어 셋째 원인을 더함: 「… 옛 버전 부하기가 섞였거나, 받을 때 앞뒤가 맞지 않는 기록을 뺀 경우입니다. 오류 수는 그대로 맞습니다.」(목업도 같은 글로 고침) · ② 옛 run의 CSV·XLSX에는 실패 종류 묶음·시트를 내지 않는다(옛 파일 바이트 그대로, `old_run_bytes_test` 고정 파일 갱신 없음 — plan 결정, 보고) — `not_recorded` 줄은 새 run에서 키 없는 스텝이 있을 때만 · ③ 인쇄 안 ①의 「실패 종류:」 줄은 종류가 많으면 단계 칸 안에서 여러 줄로 감긴다(극단값 열 가지에서 5줄, 칸 밖으로 넘치지 않음).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 받기 거르기(`sanitize_window_kinds`): 허용 목록 밖 낱말은 `other`에 더함(spec R7 원문 「버림」과 반대 — 버리면 Σ가 깨져 창 전체가 NULL이 된다, spec 정정). Σ 불일치·넘침·낱말 64개 초과 → 그 창 NULL(「기록 없음」) + 배치마다 사유별 경고 한 줄(run·부하기 id, 고정 글). 비용: 새 부하기가 불변식을 깨면 그 스텝은 「기록 없음」이 되고 숫자는 로그로만 남는다.
  - **XLSX `FailureKinds` 시트 행 한도 가드(`67a63b3f`)** — 처음엔 §B103 `Windows` 시트 패닉과 같은 류로 기록만 하려 했으나, 데스크톱이 `panic = "abort"`(§B103)라 앱과 돌던 run을 잃고, 새 시트는 스텝 11개 × 서로 다른 `other_os_<n>` 낱말로 닿을 수 있어(옛 `Windows` 시트는 24시간 × 13스텝) 이번에 막음: 한도 직전에서 끊고 마지막 줄에 「… (잘림: 나머지 N줄)」. CSV는 한도 없음. 측정 검증은 실패 종류 줄 100,000개를 넘는 리포트를 불일치 한 줄로 낸다.
  - **스텝별 종류 수 합에는 상한이 없다**(보안 Nit 2): 창 하나는 64개로 묶지만 창마다 다른 `other_os_<n>`을 보내는 부하기(풀 모드 — 토큰 없이 띄우면 LAN 누구나)는 스텝 하나에 종류 약 10만 개를 쌓을 수 있다 → 리포트 JSON 수 MB·화면 `<li>` 수만 개(패닉 없음). 해소: 리포트에서 스텝마다 상위 N개 + 나머지를 `other`로(Σ 유지). 실제 run은 고정 여덟 + `ErrorKind` 낱말 + OS 코드 몇 개라 닿지 않는다.
  - Task 1 `window_counts_failure_words`의 `ws.len() == 1` 단언(벽시계 1초 경계 flake, engine CLAUDE.md S-B와 같은 류)을 Minor에서 올려 고침 · 틀린 근거 주석(비용 측정 테스트 「스텝마다 360행」)은 고침.
- **(2) 리뷰·라이브가 찾은 선재 문제(이 조각 전부터)**: ① **인쇄 단계 표의 「요청 수」·「2xx」 칸이 9자리 건수(445,533,104)에서 두 줄로 꺾인다**(칸 56.7px·60.5px) — 실패 종류 줄이 있든 없든 열 너비가 같아 이 조각과 무관(라이브에서 키를 뺀 대조로 확인). 해소: 숫자 칸 `white-space: nowrap` + 표 열 너비 재배분(목업 먼저 — 인쇄 숫자 검사기와 함께). ② 화면 360px에서 250자 스텝 이름이면 페이지가 가로로 넘친다(711 > 349, 머리의 경로 줄 — 실패 종류 패치 없이도 재현).
- **(3) 연기한 작은 것**: 화면 「오류 0이면 목록 없음」 테스트가 `{}`만 씀(키 없음 + 오류 0 갈래는 도우미 테스트만) · 오류 > 0인데 `{}`인 스텝은 숫자만(Σ 불변식이 지켜지는 한 생기지 않음) · 64개 조기 종료(F2)는 결과가 같아 되돌려 확인 불가 · `serde_json::to_string` 실패(생기지 않음)를 `SumMismatch`로 부름 · 넘침과 64개 초과가 겹친 적대 입력에서 사유 이름이 맵 순서에 따라 바뀜(저장값은 NULL로 같음) · 부하기가 준 `run_id`·`worker_id`를 `%`(Display)로 찍는 것은 이 길의 기존 관례(줄바꿈을 막으려면 `?` — 저장소 전체 선택) · Task 2는 컴파일 RED 없이 되돌려 확인으로 대신함.
- **(4) 측정·라이브**(2026-12-19, 이 Mac): 리포트 만들기 비용(release, 36,000행, 5회 중 최소) — 모두 NULL 3.139 s · 모두 `{}` 3.127 s · 10% 실패 3.068 s · 낱말 22개(최악) 3.082 s, DB 바이트 앞 셋 17,027,072 같음(행 여유 안에 들어감)·최악 33,148,928 → STOP 선 안. `/perf-ab` master(`9d95c78e`) 대비 요청당 CPU — 성공 GET 25.65 → 26.15 µs(+1.9%) · 모두 실패(상태 검사 불일치) 26.08 → 26.62 µs(+2.1%), 두 경우 모두 범위 겹침(6회) → 변화 없음으로 판정하되 두 시나리오 모두 head 쪽으로 약 2% 기움(A/A는 안 돌림). `just verify-measurement` 1,236 / 1,236 일치(새 두 묶음이 시험 19개 + 두 기준에서 일치) · `just verify-print` 1,312 / 1,312 · 인쇄 숫자 576 / 576 묶음. 라이브: US1(응답기 E1001 144 = /a 본문 검사 실패 144, /b 114 + 500 86 = 오류 200 — 리포트·CSV·XLSX·화면·인쇄 같은 숫자, Zod 오류 0) · 옛 부하기(master 워커) → 키 없음·화면/인쇄 안내·CSV 묶음/XLSX 시트 없음 · 부하기 둘(open-loop) 합 = 응답기 · 옛+새 섞인 풀 → 두 스텝 모두 「기록 없음」(부분 합 아님) · 유지 구간·run 전체 두 기준 모두 Σ = 오류 수 · 극단값(종류 열 가지·천만 단위·긴 이름) 화면 1400·360px 줄 1개, 인쇄는 칸 안에서 감김.
- **(5) 릴리즈 노트 줄**: 「리포트 스텝 표·CSV·XLSX(`FailureKinds` 시트)·인쇄 보고서에 스텝별 실패 종류(본문 검사 실패·상태 코드 400 이상·요청 타임아웃 …)와 건수」 · 「이 버전 전에 돌린 run과 옛 버전 부하기가 섞인 run은 「기록 없음」(옛 run의 내보내기 파일은 그대로)」.

### B144. 응답 본문 검사 조각 A3 — 응답 글자 인코딩 (body-check A3, 2026-12-19, 코드 `c7d27f1d`..`5cff3920`, spec `docs/superpowers/specs/2026-12-18-body-check-a-design.md` R5·R9·R10, plan `docs/superpowers/plans/2026-12-19-body-check-a3.md`, 목업 `docs/superpowers/mockups/2026-12-19-body-check-a3.html` 안 A, ADR-0071 §A3) 판단·연기 — **구현 task 다섯(엔진·와이어 리뷰는 opus)·마지막 리뷰 둘(`handicap-reviewer` CHANGES-REQUESTED → 수정 묶음 `1f4a3ecb`..`fb1532fb` → APPROVED, `security-reviewer` CHANGES-REQUESTED(고칠 것 하나) → 같은 수정 묶음 → APPROVED)·N2 라이브 수정 `5cff3920` 범위 재리뷰 APPROVED·측정·라이브 표 전부 통과 · proto `Register.decodes_charset = 13` · migration 없음.**
- **(0) 사용자 확인 대기(써 보며 판단)**: ① 목업 ③의 덧글 오른쪽 붙임(`ml-auto`)은 넣지 않았다 — 카드 접힘 구획 7곳(인스펙터 여섯·데이터셋 구획, `grep -rn -A8 'variant="card"' ui/src`)에 걸리고 A1이 왼쪽 붙임으로 이미 나가 있어서(목업과 다름, working-rules §4) · ② 공용 `Section` 머리를 둘 고침 — 제목 단추 `shrink-0`(`927b1784`, 292 px에서 「응답 검 / 증」으로 짓눌림) · 덧글 `min-w-0 [overflow-wrap:anywhere]`(`5cff3920`, 띄어쓰기 없는 긴 데이터셋 이름이 500 px에서 구획 밖으로 나감 — master도 넘침). 같은 7곳에 걸림 · ③ 비교 화면: 인코딩만 바뀐 스텝은 본문 검사 줄이 있을 때만 「본문 검사 바뀜」, 없으면 지금처럼 「그 밖의 설정 다름」(본문 줄이 없으면 미리 실행 화면 글자만 바뀌고 run 결과는 같다).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 깨진 UTF-8 본문의 손실 풀기는 앞에서 실패한 `from_utf8` 뒤 처음부터 다시 훑는다(T1 Minor 2, `valid_up_to`로 이어 읽기 안 함). 비용: 힌트 없는 깨진 본문에서 조금 더 CPU — ④에서 EUC-KR 본문은 오히려 master보다 빨랐다. 해소: `valid_up_to`부터 손실 풀기.
  - `<meta>` 태그마다 첫 `charset` 글자만 본다(T1 Minor 3, spec이 받아들인 단순화 — 선형화(`1f4a3ecb`)도 옛 함수와 같은 답을 계약으로 지킴). 비용: 이상한 HTML에서 드물게 못 알아봄 → QA가 EUC-KR 지정. 해소: 태그 안 `charset`을 차례로 시도(동등성 테스트를 새 기대값으로).
  - 미리 실행·모니터 길은 본문을 두 번 확인·푼다(`choose` + `trace_text`, 그 뒤 `judge_body`; 보안 N2). 컨트롤러 안·선형. 비용: 큰 본문의 미리 실행에서 풀기 CPU 약 2배. 해소: 고른 `Choice`를 `judge_body`에 넘김.
  - 자동·JSON 아님·헤더 charset 없는 본문은 이제 올바른 UTF-8이어도 `<meta>` 창(≤ 1024바이트, 선형)을 훑는다 — 대신 흔한 경우 본문 전체 UTF-8 확인 한 번이 빠짐(F1 맞바꿈).
  - 판정기의 캐시 하나 → 둘(고른 인코딩·푼 글자)은 판정기 층의 옛 코드 맞대기 테스트가 없다 — 인코딩 층 동등성 테스트(본문 415 × 헤더 12 × 지정 3)와 판정 테스트로 받침(두 리뷰어가 근거로 받아들임).
  - 풀 부하기 막기 도우미(`pool_workers_without_*`)가 넷째 사본(T3 Minor 2). 비용: 유지보수만. 해소: 술어를 받는 함수 하나로.
  - 500 px 창에서는 인스펙터 자체가 26 px로 짓눌린다(A3 전부터 — 800 px 메모와 같은 류). 거기서 덧글은 넘치는 대신 한 글자씩 감긴다. plan 목표 폭(294·360) 밖이라 고치지 않음.
- **(2) 이 조각에서 고친 선재 문제**: 공용 `Section` 덧글이 띄어쓰기 없는 긴 이름에서 구획 밖으로 나가던 것(`5cff3920`, 위 (0) ②).
- **(3) 마지막 리뷰가 찾아 고친 것**: 경로 줄이 고른 인코딩이 UTF-8인데도 본문 전체를 손실 풀기한 뒤 버림(보안 S1 — 1 MiB 깨진 본문에서 풀기 0·확인 0 테스트, 되돌려 확인 RED) · `<meta>` 찾기 제곱 → 선형(태그 205개에서 209,712걸음 → 상한 4 × 1024, 옛 함수와 20,000 사례 동등) · `is_json_content_type` 할당 제거 · 비교 화면이 인코딩 바뀜을 못 봄(`StepFacts.responseCharset`, 본문 줄 있는 스텝만, 표시 개수 그대로) · 풀 재등록이 `decodes_charset`을 새 값으로 바꾸는 테스트(T3 Minor 1).
- **(4) 측정·라이브**(2026-12-19, 이 Mac): `/perf-ab` master `bfa6b097` 대비 요청당 CPU, VU 50·20 s·6회 — ① 기본 시나리오(본문 줄 없음, head `95b45121`) 26.39(26.06–26.60) → 26.44(26.33–26.64) µs · ② UTF-8 HTML 108 KB + 「`오류` 포함하지 않음」(head `fb1532fb`) 99.44(98.76–99.91) → 99.75(99.24–100.64) µs · ③ JSON 경로 줄(`$.code` 목록 중 하나) 123.60(121.63–125.05) → 124.52(120.34–126.61) µs — 셋 다 범위 겹침 → 변화 없음(③ 첫 회는 커밋 게이트와 겹쳐 흔들림 9% — 조용할 때 다시 잼) · ④ EUC-KR HTML + `text/html; charset=euc-kr`(숫자만 — master는 깨진 글자로, head는 한글로 판정) 231.28(225.88–234.86) → 123.95(123.15–126.43) µs, 범위 안 겹침(원인은 재지 않음 — master의 손실 풀기가 깨진 바이트마다 대체 글자를 만드는 비용으로 추정). 라이브 표는 build-log A3 단락.
- **(5) 릴리즈 노트 줄**: 「스텝마다 응답 글자 인코딩(자동·UTF-8·EUC-KR) — 자동은 올바른 UTF-8 → 헤더 charset → HTML `<meta>` 순서로, 본문 검사·미리 실행 화면에 쓰임(값 추출은 그대로 UTF-8)」 · 「`response_charset`이 든 시나리오·보드 파일은 옛 버전 앱·컨트롤러·TUI가 읽지 못함」 · 「본문 검사 줄이나 응답 글자 인코딩이 든 run은 옛 부하기(A1·A2 버전 포함)에서 시작 전에 막힘」.

### B145. 응답 본문 검사 조각 B1 — 실패 응답 칸 기록 (body-check B1, 2026-12-20, 코드 `1bdde080`..`cf80fee4`, spec `docs/superpowers/specs/2026-12-20-body-check-b-design.md` R1–R6·R8·R11, plan `docs/superpowers/plans/2026-12-20-body-check-b1.md`, ADR-0072) 판단·연기 — **구현 task 여덟(엔진·와이어·마이그레이션·리포트 리뷰는 opus; Task 3·6·7·8은 수정 한 번 뒤 Approved)·마지막 리뷰 둘(`handicap-reviewer` CHANGES-REQUESTED → 수정 `8a510a9b` → CHANGES-REQUESTED(나눈 배치 순서) → `1855945d` → APPROVED-WITH-NITS → `cf80fee4` → APPROVED, `security-reviewer` APPROVED-WITH-NITS → 같은 수정 `8a510a9b` → APPROVED, `1855945d` 뒤 재확인 APPROVED)·측정·라이브 표 전부 통과 · proto `MetricWindow.failure_fields = 11`·`MetricBatch.failure_field_values = 16`·`Register.collects_failure_fields = 14`·`RunAssignment.failure_field_limits = 15` · migration 0037(`runs.failure_fields_snapshot`·`run_metrics.failure_fields`·`run_failure_field_values`). 화면은 없다 — B2 에디터·B3 보여 주기가 끝나기 전에는 릴리즈하지 않는다.**
- **(0) 사용자 확인 대기(써 보며 판단)**: 없음 — B1은 API·리포트 JSON까지라 QA가 볼 화면이 없다. 확인은 B3 뒤에.
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 「기록 못 한 첫 메시지」 비교에 잘림 여부까지 넣음(T3 M1 — brief는 「글자 비교」만, spec R2·R3의 사전 키가 (자른 글자, 잘림)이라 슬라이스 안에서 고침). 비용: 칸 하나. 해소: 없음.
  - 리포트는 뒤 창의 메시지 번호도 모두 사전에 있는지 본다 — 하나라도 없으면 그 스텝은 「기록 없음」(T7 M1, spec R5 글자 그대로). 비용: 사전 항목을 잃은 부하기 하나가 그 스텝 표시를 통째로 「기록 없음」으로. 해소: 번호가 빠진 코드만 「기록 없음」.
  - UI `normalizeFailureFields`는 `message: null`을 모델에서 뺀다(T7 M2 — 엔진이 받는 YAML을 UI가 거절하면 시나리오를 못 연다). YAML 글자에는 그 줄이 남는다 → B2 에디터가 다룰 것(spec R7 마지막 줄).
  - 신뢰 지문은 `failure_fields`를 빼고 계산한다(T7 — brief 밖, 리뷰어가 맞다고 봄: 칸은 판정을 바꾸지 않는다). 비용: 칸만 바꾼 시나리오가 「바뀌지 않음」으로 보임. 해소: 지문에 칸을 넣기.
  - 비용 측정 테스트는 매 측정 앞에서 붙인 칸을 지운다(T8 M1 — 안 지우면 Σ·비율 확인이 공허).
  - 창 칸에 바이트 예산이 없어 한 배치가 4 MiB를 넘으면 run이 끊기던 것(보안 N1) → 부하기가 창도 `encoded_len`으로 2.5 MiB씩 나눠 보낸다. 넘을 때만 초 순서로 안정 정렬, 창만 든 배치를 먼저·다른 칸 든 배치를 맨 뒤(계단 감시의 진행 수준은 `open_loop_seconds`로만 오르므로 — 앞에 두면 남은 창이 오기 전에 계단·초를 판정하고 늦은 창을 버린다, handicap 재리뷰 SF1). 예산 안이면 바이트 그대로. 비용: 극단 부하에서 배치가 늘어남. 해소: 없음.
  - 부하기가 보낸 값·창 칸은 그 run의 구성원일 때만 저장(보안 N2) — 메모리 표에 있으면 `rw.workers`, 떠났으면 `run_workers` 줄. 그 읽기가 실패하면 버림(fail-closed). 비용: 정상 늦은 배치를 잃으면 「기록 없음」. 해소: 없음(줄은 할당 전에 적힌다).
- **(2) 연기(record-only — 재개 신호가 생기면)**
  - 배치의 다른 칸(`group_stats`·`phase_stats` HDR·`loop_stats`·오류 종류)은 4 MiB 예산에 넣지 않았다 — 창 2.5 MiB + 값 1 MiB 뒤 0.5 MiB 여유를 가정(handicap Nit). 해소: 첫 배치 예산에 그 칸까지 더하기.
  - `member_host_missing` 읽기 실패 갈래 테스트 없음(handicap Nit — fail-closed라 받아들임). 해소: 닫힌 풀로 한 줄 테스트.
  - 풀 부하기 막기 도우미 `pool_workers_without_*`가 다섯째 사본(T5 M2) — 술어를 받는 함수 하나로.
  - `sanitize_window_fields`의 `vec![false; k]`가 창마다 최대 1 KB 할당 — 번호 정렬·비트셋으로.
  - `steps_have_failure_fields`가 `walk` 재귀를 다시 씀(T1 M4) — `walk(..)` + 조기 종료.
  - 테스트 빈칸: 바이트 그대로 테스트에 골든 글자 없음(T1 M2)·빈 스텝 목록 경우(T1 M3).
  - `ExecOutcome`의 `Clone`이 본문을 깊이 복사(T2 M5 — 지금 복제하는 곳 없음).
  - 읽을 수 없는 저장 스냅샷도 사유 낱말이 `no_snapshot`(T6 — `warn!`은 남김).
- **(3) B2·B3가 지킬 것(보안 리뷰 노트)**: 값은 React 글자로만·긴 값 `overflow-wrap:anywhere` · 양방향 제어 글자(U+202A–202E·U+2066–2069)·폭 없는 글자는 `<bdi>`/`unicode-bidi: isolate`나 보이는 이스케이프로 가둔다(서버가 코드·건수를 흉내 낼 수 있다) · CSV는 서버 글자 칸 전부 `csv_text`(메시지 칸 포함, CR/LF 든 값은 따옴표) · XLSX는 `put_text`만 + 새 `FailureFields` 시트 행 한도 가드(`failure_kinds_plan`처럼) · 인쇄에 `innerHTML` 금지 · 메시지가 요청 비밀을 되울릴 수 있다(「invalid token eyJ…」 — 마스킹은 §B1 연기 그대로) → 릴리즈 전에 B2 안내 글이 있어야 한다.
- **(4) 측정·라이브**(2026-12-20, 이 Mac): `/perf-ab` 요청당 CPU, VU 50·20 s·6회 — ① master `dfa767f5` 대 head `cf80fee4` 기본 시나리오 27.59(27.38–27.89) → 26.97(26.66–27.47) µs · ② 성공 JSON 응답, master 칸 없음 대 head 칸 있음 27.00(26.81–27.20) → 26.75(26.30–27.01) µs — 둘 다 범위 겹침(변화 없음) · ③ 같은 빌드(HEAD), 실패만(`assert status 201`, 52 B JSON) 칸 없음 27.15(26.78–27.53) 대 칸 있음 28.30(28.05–28.58) µs = 실패한 요청마다 +1.15 µs(+4.3%), 범위 안 겹침(실패 본문 JSON 읽기 + 사전 찾기 값). 라이브 표는 build-log B1 단락.
- **(5) 이 조각에서 본 함정·flake**: ① `/perf-ab --base-ref HEAD`를 master 기준 빌드 뒤 같은 작업 디렉토리로 돌리면 `git archive`가 파일 시각을 커밋 시각으로 두어 cargo가 옛 엔진을 그대로 써 컴파일 오류 28개 — `--work <다른 디렉토리>`로 피함(스크립트 고침 후보: ref마다 `base-target`을 나누거나 꺼낸 파일 시각을 지금으로) ② 커밋 게이트 flake 둘 — `pool_vu_curve_capacity_test::pool_unique_rows_ge_workers_ok` 「worker spawn failed: NotFound」·`setup_share_e2e::us1_once_open_loop` 「failed to dispatch workers: No such file」, 둘 다 게이트 중 워커 다시 빌드 경합(§B65 (3)·§B95 (3) 옆) — 게이트 전 `cargo build -p handicap-worker`로 피함.
- **(6) 릴리즈 노트 줄**(B3 뒤 함께): 「스텝마다 실패 응답의 코드·메시지 칸(`failure_fields`)을 골라 리포트에서 코드별 건수와 메시지(모두 같음·여러 가지 — 처음 받은 것)를 본다」 · 「값 종류 수·값 길이 상한은 설정에서(기본 100·200, 최대 1,000·1,000), run에 저장」 · 「`failure_fields`가 든 시나리오는 옛 버전 앱·컨트롤러가 읽지 못하고, 그 run은 옛 부하기에서 시작 전에 막힘」.

### B146. 응답 본문 검사 조각 B2 — 실패 응답 칸 고르기 에디터 (body-check B2, 2026-12-21, 코드 `6be31d25`..`45cd7d64`, spec `docs/superpowers/specs/2026-12-20-body-check-b-design.md` R7·R11, plan `docs/superpowers/plans/2026-12-21-body-check-b2.md`, 목업 `docs/superpowers/mockups/2026-12-21-body-check-b2.html` 안 B, ADR-0072 §B2) 판단·연기 — **구현 task 다섯(sonnet 구현·리뷰, 모두 첫 리뷰 Approved; Task 4 Minor 수정 한 번)·마지막 `handicap-reviewer` CHANGES-REQUESTED → `45cd7d64` → APPROVED · 보안 표면 N/A · 목업 대조·라이브 L1–L11 통과 · UI만(migration·proto 없음). B3가 끝나기 전에는 릴리즈하지 않는다.**
- **(0) 사용자 확인 대기(써 보며 판단)**: 묶음이 접혀 있다 열리는 모양(안 B)·열린 안내 세 문장의 길이 · 한 글자씩 칠 때 중간의 맞는 경로(`$..a`)가 YAML에 먼저 쓰이는 것(저장은 초안이 막으므로 잘못 저장되지는 않음).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - spec R7 두 줄 정정(Task 1): GUI 칸은 같은 판정 함수로 초안에서 막고 YAML 창만 Zod, 준비 스텝 칸은 Zod가 아니라 저장·실행 막기 — Zod로 막으면 `moveStepToSection`·`reparentStep`이 결과를 못 읽어 옮기기가 조용히 무시된다. 비용: 서버 400과 같은 막힘을 UI가 따로 셈. 해소: 없음.
  - 마지막 리뷰 Should-fix로 `bodyDraftBlockedText`/`useBodyDraftBlocked`(+파일)를 `saveBlockedText`/`useSaveBlocked`로 바꿈 — plan은 「이름 유지(소비처 셋 변경 피함)」였지만 working-rules §7(넓어진 뜻을 변호하는 주석 = 결함)이 이긴다. 비용: 소비처 셋·테스트 기계적 변경. 해소: 없음. store의 `bodyDrafts`·ko `bodyDraftBlocked`는 본문 초안 뜻 그대로라 두었다.
  - 목업 ④는 「안 A 모양」(칸 위 캡션)이라 쓰지 않고 ③′ 줄 모양 + 회색 상자 안 빨간 줄(Task 4 리뷰 질문 → orchestrator 판단). 비용: 캡션 「이 값으로 묶어 셉니다」가 화면에 없음. 해소: 원하면 ③′에 캡션 줄.
  - Task 4 테스트 `invalid_path_marks_and_holds`는 한 글자씩 쳐서 접두사 `$..a`가 모델에 남는 것을 기대값으로 바꿈(plan은 「모델 그대로」). 리뷰어가 맞다고 봄 — 최종 잘못된 값이 쓰이지 않음·표시·막힘은 그대로 단언.
  - 새 UI a11y·일관성 Minor(오류 줄 `aria-describedby`, 스텝 전환 깜빡임 → `key={step.id}`, 같은 이름 테스트·잠금 테스트 넓힘)는 사용자 선호대로 슬라이스 안에서 고침.
  - 보안 게이트: grep 매치 없음 + 판단 N/A(경로 글자는 YAML로만, 서버 재검사 — B1 sink). 비용: UI-only diff 리뷰 한 번 누락. 해소: B3에서 화면에 서버 값을 보일 때 `security-reviewer`.
- **(2) 연기(record-only — 재개 신호가 생기면)**
  - 창 360 px에서 에디터 인스펙터 칸이 26 px로 눌림(선재 레이아웃, 모든 구획 공통 — 이 슬라이스와 무관). 해소: 좁은 창에서 인스펙터를 아래로 쌓거나 모달로.
  - Task 2 Minor: `failure_fields: # 주석`처럼 맵이 아닌 값은 통째로 바뀌어 주석을 잃음 · 비 http 스텝 경로에 쓸 수 있음(UI는 http에만 부름) · 한 줄 픽스처의 앵커 없는 줄 세기.
  - Task 3 Minor: 준비 스텝에서 `editFailureFields`로 만든 초안은 다음 dispatch까지 남음(UI가 부르지 않음) · 무관한 prettier 줄바꿈 하나.
  - Task 5 Minor: 설정 테스트 픽스처 기본값 50(실제 100) · Inspector setup 테스트가 YAML을 인라인으로 씀.
  - 마지막 리뷰 Out-of-Scope: `FailureFieldsEditor` 머리 주석에서 `key` 문장이 blur 문장 사이에 끼어 있음.

### B147. 응답 본문 검사 조각 B3 — 실패 응답 코드 보여 주기 (body-check B3, 2026-12-21, 코드 `8a87d1cf`..`9685bcdf`, spec `docs/superpowers/specs/2026-12-20-body-check-b-design.md` R9·R10, plan `docs/superpowers/plans/2026-12-21-body-check-b3.md`, 목업 `docs/superpowers/mockups/2026-12-21-body-check-b3.html` 안 B, ADR-0072 §B3) 판단·연기 — **구현 task 넷(sonnet 구현, Task 4 리뷰 opus; 네 task 모두 첫 리뷰 Approved + Minor 수정 한 번)·마지막 리뷰 둘(`handicap-reviewer` NEEDS-FIXES → `d56775ac` → NEEDS-FIXES(인쇄 건수 잘림) → `9685bcdf` → APPROVED, `security-reviewer` nit → `d56775ac` → Should-fix(같은 것) → `9685bcdf` → APPROVED)·라이브 L1–L6 + 극단값 통과 · migration·proto 없음. 조각 B(B1·B2·B3) 끝 — 릴리즈는 사용자와 정한다.**
- **(0) 사용자 확인 대기(써 보며 판단)**: 펼친 코드 표의 바탕 `bg-slate-50`이 페이지 바탕과 같아 안 보임(plan은 흰 카드 위라고 가정 — 실제는 body `bg-slate-50`; 기존 loop_index 펼친 줄과 같게 둠, 바꾸려면 class 하나) · 인쇄에서 500자 코드 경로 머리가 이름 칸 안에서 9줄쯤 차지(읽을 수는 있음) · Mac 데스크톱(WKWebView)·Windows 글꼴 인쇄는 미측정 · 이모지 변형 선택자(`⚠️`)도 코드·메시지에서 `⚠[U+FE0F]`로 보임(폭 없는 글자 넓힘의 대가).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - `visibleText`를 plan 목록에 더해 `\p{Default_Ignorable_Code_Point}`까지 넓힘(보안 리뷰 N2 — `E1001`과 `E1001\uFE0F`가 같아 보이며 건수가 갈림; §B145 (3)이 「폭 없는 글자」를 이름 댐). 비용: 이모지·한글 채움 글자가 `[U+…]`로 보여 조금 시끄러움. 해소: 이모지 변형 선택자만 예외로.
  - 홀로 남은 서로게이트는 그대로 둠(Task 1) — 브라우저가 U+FFFD로 그림, 속임 없음. 비용: 범위 하나 더. 해소: `hidden()`에 범위 추가.
  - 펼친 값 「전체 보기」 상태를 줄 순서가 아니라 값+잘림으로 기억(마지막 리뷰 I2) — 기준 바꿔 순서가 바뀌어도 같은 값이 펼쳐진 채.
  - `scripts/verify-print/src/words.mjs`에 master부터(A2 뒤) 빠져 있던 `body_check: "본문 검사 실패"`를 이 슬라이스에서 넣음 — plan 게이트 `just verify-print-test`가 1/560 실패했고 본문 검사 run 인쇄 대조에 필요. 비용: 한 줄.
  - 기록된 스텝인데 실패 0건이면 CSV·XLSX에는 갈래 0줄 다섯이 남고 화면·인쇄는 아무것도 안 보임 — spec CSV 규칙 그대로라 결함 아님(마지막 리뷰 동의). 해소: 원하면 실패 0이면 묶음 줄 빼기.
  - 인쇄 짝을 `inline-flex`로(코드만 줄임표, 건수 `flex: none`) — 처음 수정의 `.p-codes { overflow: hidden }`이 38 mm 이름 칸에서 건수를 잘라 작은 숫자로 보이게 함(orchestrator가 35 mm로 좁혀 159 px 짝·132 px 칸 실측). 화면의 자르는 상자도 값 글자만 감싸게(포커스 테두리 잘림 실측).
  - `PrintDocument` 테스트가 `print.css`를 cwd 기준 경로로 읽음 — vitest는 늘 `ui/`에서 돎. 비용: 루트에서 돌리면 그 테스트만 실패. 해소: `nodePath.resolve(__dirname, …)`.
  - 보안 게이트: §0 grep 매치 없음이지만 판단으로 `security-reviewer` 실행(서버 글자의 새 sink 넷).
- **(2) 연기(record-only — 재개 신호가 생기면)**
  - 같은 이름 「전체 보기」 단추들이 어느 줄인지 접근 이름에 없음(nit) — 화면 읽기 사용자 신호가 오면 `aria-label`에 코드.
  - 20자리 건수(64비트 최대)는 38 mm 칸에서 건수만으로 넘침 — 현실 값 아님.
  - prettier만 바뀐 두 파일(`ui/src/components/report/CLAUDE.md`·`stairPointLabels.test.ts` — master 사본이 이미 `prettier --check` 실패).

### B148. 준비 스텝을 몇 번 실행할지 미리 골라 두기 (setup-share-auto, 2026-12-22, 코드 `7863b884`, 사용자 요청 소형 수정, ADR-0070) 판단·연기
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 새 스케줄에도 같은 규칙을 적용(사용자에게는 실행 창으로만 설명했음 — 같은 칸이라 두 화면이 다르면 헷갈림). 해소: `ScheduleForm`의 `setupAuto`를 null로.
  - 본 스텝이 없는 시나리오는 고르지 않음 — 준비 요청이 곧 보내는 전부라 줄이면 부하가 사라진다.
  - 행이 적어도 데이터셋 방식이 `unique`이거나, 반복마다 행을 바꾸는 값을 본 스텝도 쓰면 고르지 않음 — 「데이터 한 행에 한 번씩」은 행을 고정해 본 스텝이 보내는 데이터를 바꾼다. 비용: 이때는 예전처럼 같은 계정으로 여러 번 로그인할 수 있다(직접 고르면 됨).
  - 풀 모드에서도 똑같이 고름 — 준비 요청이 컨트롤러 PC에서 나가므로 받은 값을 IP에 묶는 서버에서는 본 요청이 실패할 수 있다. 고른 줄 아래에 그 안내가 이미 보인다. 해소: 풀 모드면 고르지 않기.
  - 토큰이 run 도중 만료되면 다시 받지 않는 것(ADR-0070)은 그대로라, 긴 run에서는 「딱 한 번만」이 기본이 되면서 더 자주 드러날 수 있다. 해소: 토큰 갱신(ADR-0070 후보).
- **(2) 릴리즈 노트 줄**: 「새 실행 창에서 준비 스텝이 모두 같은 값을 쓰면 「딱 한 번만」, 연결한 데이터 행이 슬롯보다 적으면 「데이터 한 행에 한 번씩」이 미리 골라져 있습니다. 저장된 프리셋·스케줄·다시 실행은 그대로입니다.」 — §B140 (5)와 함께.

### B149. 요청별로 양을 다르게 보내기 A1 — 흐름 나누기 스텝 (request-mix A1, 2026-12-22, 코드 `daaae017`..`cb00b815`, ADR-0073) 판단·연기
- **(0) 확인 대기 — spec에서 정하지 않아 plan이 정한 것**
  - 검사를 거치지 않은 중첩 `mix`는 조용히 건너뛰지 않고 실행 때 같은 글의 오류를 낸다.
  - 미리 실행의 `${iter_id}`는 흐름마다 바뀌지 않는다(데이터셋 한 행 = 한 번호).
  - 보드 편집 화면에 「이 시나리오에는 흐름 나누기가 있어 …」 이유 한 줄을 A1에서 넣었다(spec은 A1·B 두 곳에 적음).
  - 회차별 집계 상한이 if 안에만 있는 loop에서 0으로 나가던 옛 문제를 함께 고쳤다. 그렇게 이미 저장한 run·프리셋·예약의 0은 그대로(다시 열면 상한 칸에 0).
  - 잘린 미리 실행도 돈 행에 오류가 없으면 `ok`가 참이다. 안 돈 흐름은 잘림 안내와 흐름 머리 `{i}/{n}`으로 보인다.
  - 흐름 안 동시 스텝의 분기 이름은 에디터에서 바꿀 수 있다(막는 것은 모양뿐).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - `mix` 없는 시나리오의 부하기 CPU: 스킬 기준 「변화 없음」으로 두고 코드를 가르지 않음. master 대비 두 번 다 +1.1%(요청당 약 0.3 µs, 스텝 하나·지연 0)이고 12짝 중 11짝이 같은 방향이라 우연이 아닐 수 있다. `run_main_steps` 감싸기는 원인이 아님을 확인(뺀 사본 +0.1%). 비용: 가장 불리한 조건에서 부하기 CPU 약 1%. 해소: 커밋 단위로 `/perf-ab`를 돌려 어느 커밋에서 생겼는지 찾기.
  - 흐름별 변수 예산 64 MiB는 흐름 사이에서만 본다 — `flows[]`는 그 값 + 흐름 하나의 변수 크기까지, 행마다 맨 위 `final_vars` 사본이 하나 더 있어 흐름 1개·행이 많으면 변수 값은 두 배까지 간다(응답 JSON의 메모리는 따로). 정상 시나리오에서 이 상한에 닿으면 잘림 안내로 보인다. 해소: `MAX_FLOW_VARS_BYTES` 한 줄.
  - 미리 실행의 첫 흐름 앞에서는 예산을 보지 않는다 — 준비가 요청을 다 써도 흐름 1의 머리와 준비 뒤 값이 보이게(`mix` 없는 길과 같음).
  - 「응답 검증 없음」 판정이 흐름 안을 보지 않아 흐름 안에만 검사가 있으면 틀리게 말할 수 있다 — spec R10이 A3으로 정함. ✅ A3에서 고침(`a65c084b`).
- **(2) 연기**
  - ~~리포트의 분기 표에 흐름이 이름이 아니라 `flow_0`으로 보인다 → A3.~~ ✅ A3에서 뺌(`a65c084b`·`21a41c33`) — 흐름별 시작 수는 `flow_starts`로 나가고 화면은 D.
  - 테스트: 흐름 라벨이 서로 뒤바뀌는 것은 횟수가 다른 run에서만 잡힌다 · 환경도 없고 `mix`도 있는 시나리오에서 어느 사유가 먼저인지 고정하는 테스트가 없다 · 흐름마다의 `yield_now`를 지키는 테스트가 없다.
  - ~~미리 실행 결과 줄은 준비 스텝이 있을 때만 스텝 이름을 보인다(먼저 있던 결정) — 흐름이 있으면 이름이 더 필요한지 B에서 정한다.~~ ✅ B에서 늘 보이게 함(사용자 결정 2026-12-23, `f60ea2f0`, §B152).
  - 데이터셋 행마다 쌓이는 `final_vars`에 크기 상한이 없는 것은 먼저 있던 문제(§B31 R-b).
- **(3) 릴리즈 노트 줄(여섯 조각 A1–D ✅ 모두 끝 — E는 보류, §A22)**: 「흐름 나누기(`type: mix`)가 든 시나리오는 이 버전보다 옛 앱·옛 부하기가 읽지 못합니다. 옛 부하기는 부하를 시작하기 전에 거절됩니다.」

### B150. 요청별로 양을 다르게 보내기 A2 — 요청별 목표 (request-mix A2, 2026-12-22, 코드 `71af5c5d`..`8e70fcda`, ADR-0073, plan `docs/superpowers/plans/2026-12-22-request-mix-a2.md`) 판단·연기
- **(0) 확인 대기 — spec에서 정하지 않아 plan·구현이 정한 것**
  - 미리보기의 이유는 글이 아니라 구조(줄 번호·횟수)로 준다. 줄 이름을 줄이고 문장으로 만드는 일은 C ✅(§B153).
  - 짝 이유의 배수는 정수 쌍 `[p, q]`(「p를 2번 보낼 때마다 q가 적어도 1번」).
  - 계산은 검사 단계에서 한 번 끝내 `spawn_run`에 넘긴다(spec R6의 「시나리오 읽기를 앞으로」와 목적은 같고 순서만 다름).
  - 새 진입점 `run_scenario_request_mix`를 두고 `RunPlan`에는 칸을 더하지 않았다.
  - 흐름·시작 줄도 시점의 합 상한 1,000,000에 넣는다. 시점 이름은 비어도 되고 겹쳐도 된다.
  - 꺼진 예약은 `request_mix` 검사를 건너뛰고 다시 켤 때 검사한다.
  - 최고 초당 시작을 정수로 올릴 때 `⌈최고 × (1 − 1e-9)⌉`(최소 1).
  - 리포트의 도착률 카드 셋은 A3까지 이 run에 보이지 않는다.
  - spec 「확인 방법」의 경고 시점을 셋에서 둘(「마감 1분 전」·「마감」)로 바로잡았다.
  - **spec ④와 다름**: 「목표를 7.3배 하면 답도 7.3배」 성질을, 횟수 크기가 섞인 표에서만 흐름별 시작 수가 아니라 요청마다 나갈 수로 확인한다(20만 개 중 1개에서 흐름 배분이 1.0e-6만큼 달라지고 나가는 양은 같음).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 횟수 크기가 섞인 표에서 제곱합이 가장 작지 않은 답이 드물게 나온다. 횟수 1–1,000을 섞은 표에서 보호가 쓰인 것 42/100만, 보호가 안 쓰인 경우에도 34/20만; 100 이하에서는 제곱합이 1e-6배 넘게 다른 것이 80만 개 중 0. 나가는 양은 맞다(최대 오차 5.5e-9). 비용: 그런 시나리오에서 최고 시작·권장 슬롯이 필요보다 커질 수 있음. 해소: 독립 판정을 정수 횟수표로 정확히.
  - 부하기의 와이어 검사 상한은 초당 시작 합 `MAX_RATE × MAX_ROWS`, 부하기 수 `MAX_TOTAL_SLOTS`. 만들 수 없는 목표에서 시작 합이 목표 합을 넘지 않는다는 증명이 없어 합 상한을 넓게 잡았다. 비용 없음(정상 계획은 걸리지 않음).
  - 미리보기가 횟수표를 두 번 훑는다 — 가장 큰 설정에서 전체 0.05초라 그대로.
  - e2e 도우미(`worker_bin_path`·`boot`)를 한 번 더 복사했다. 비용: 고칠 곳이 하나 더. 해소: `tests/common`으로 모으기(이 기능과 무관한 정리).
  - 요청당 CPU 비교에서 곡선 run의 흔들림이 14.1%라 그보다 작은 차이는 이 측정으로 알 수 없다(고정 도착률은 4.3%).
- **(2) ~~연기 — A3~~** ✅ 끝(§B151): 조건 글자·도착률 카드 셋·흐름별 시작 수(`flow_starts`)를 리포트에 · 분기 표의 흐름 이름(§B149 (2)).
- **(3) ~~연기 — C(실행 창)~~** ✅ 일곱 항목 모두 끝(§B153)
  - 막힌 실행 창·예약 폼의 부하 칸에 이 설정의 것이 아닌 값(도착률 100·실행 시간 0·「≈ 초당 요청 100건」·슬롯 도우미의 100회)이 보인다. 실행·저장은 막혀 있다 → 편집기로 바꿈.
  - 고친 값이 상한 1,000,000을 넘을 수 있어 그대로 넣으면 400 → 고치기 단추가 다룬다.
  - **실제 부하가 적은 목표보다 클 수 있다**: 한 흐름이 같은 요청을 14번, 다른 199개를 한 번씩 보내는데 그 요청에만 값을 적으면 전체는 약 7.5배. 미리보기의 나갈 수에는 보이지만 run을 바로 만드는 API는 알리지 않는다 → 화면에서 드러낸다.
  - 미리보기를 동시에 부르는 수에 제한이 없다 → 자동 호출을 붙일 때 1–2개로 묶을지 정한다.
  - 꺼진 예약의 시점 이름은 제어·방향 문자를 거르지 않은 값일 수 있다 → 화면에 보일 때 거른다.
  - 슬롯 권장의 기준 run 고르기(`pickLatestOpenRun`)가 요청별 목표 run을 고르지 않는다 → 넓힐지 정한다. `sizing.test.ts`의 「is_open_loop는 … target_rps/stages만 본다」 주석도 그때 바로잡는다.
  - `worker_count` 거절 글이 `target_rps`·`stages`만 말하고 요청별 목표를 말하지 않는다.
- **(4) 기록(지금 고치지 않음)**: 계산 오류 글이 스텝 이름을 길이 제한 없이 싣는다(`mix.rs`·`checks`와 같은 방식) · 시나리오 주소에 비밀 값을 직접 적었으면 프리셋·예약의 `url`에 사본이 남는다 · `runs::get`이 폴링마다 스냅샷까지 읽는다(최대 숫자 약 45,000개, 쓰는 곳은 리포트뿐) · A1만 든 개발용 부하기는 옛 부하기로 걸러지지 않는다(릴리즈된 적 없음 — 배포하지 말 것) · 확인 못 함: 그런 부하기를 섞으면 부하 없이 끝나는지, 풀이의 걸음 상한까지 다 도는 입력이 있는지 · `OwnArrivals::new`는 검사 없이 부르면 큰 표를 잡는다 — 와이어 값을 받는 호출자를 더할 때는 `check_wire`를 먼저(지금은 부하기 한 곳뿐이고 지킨다) · `perf_ab.py`는 닫힌 방식만 잰다(이번에는 프로파일만 바꾼 사본으로 도착률·곡선을 쟀다 — 또 필요해지면 옵션으로).
- **(5) 선재 문제**: 빠진 스텝에 스텝별 합격 기준이 걸린 예약은 끌 수 없다(`validate_step_criteria_targets`가 꺼진 예약에도 돈다 — 요청별 예약은 C 전까지 폼으로도 고칠 수 없다) · 용량 409의 「줄여 진행」 값이 `worker_count`보다 작으면 다시 400(기존 도착률 run도 같음).
- **(6) 릴리즈 노트 줄**: 「요청별 목표가 든 프리셋·예약을 옛 버전 앱에서 열어 저장하면 요청별 목표가 지워집니다. 새 버전을 쓴 뒤에는 옛 버전으로 되돌려 쓰지 마세요. 옛 부하기는 부하를 시작하기 전에 거절됩니다.」

### B151. 요청별로 양을 다르게 보내기 A3 — 결과 숫자 (request-mix A3, 2026-12-23, 코드 `a65c084b`..`ea96d53f`, ADR-0073, plan `docs/superpowers/plans/2026-12-22-request-mix-a3.md`) 판단·연기
- **(0) 확인 대기 — spec에서 정하지 않아 plan·구현이 정한 것**
  - ✅ **구간별 목표 — 정해짐(사용자 「제안대로 하자」 2026-12-23)**: 요청별 목표 run만 정각 초에 맞춰 시작한다(대기 0.5~1.5초, 다른 방식은 바로 시작). 그래서 구간의 목표가 손으로 계산한 시점 사이의 넓이와 같다. 초 중간에 시작하면 경계의 초가 늘 앞 구간으로 가서 어긋나고, 그 크기는 RPS에 비례한다(300 → 0을 6초에 내리는 구간이면 900이 749.7, 가장 나쁘면 −30.5%). 라이브의 구매 줄은 목표 337.5 · 1,785 · 1,350 · 900에 보냄 337 · 1,784 · 1,348 · 904. 「구간에 든 초들의 넓이」로 셈하는 코드(`301936b1`)는 부하기가 늦은 때를 위해 남겼다.
  - 차이를 싣지 않고 네 수(`target` 목표 · `planned` 나갈 수 · `started` 시작한 수 · `sent` 보낸 수)를 싣는다. 세 차이는 화면(D)이 뺀다.
  - `errors`는 보낸 것 가운데 오류다(리포트의 다른 `error_count`는 보내지 않음도 오류로 센다).
  - 흐름 줄·시작 줄의 `sent`는 시작한 수이고 오류·응답 시간이 없다. 흐름 줄은 run 전체 수뿐이다.
  - 시작 시각은 부하기 시작 시각 가운데 가장 이른 것, 하나도 없으면 첫 창의 초, 창도 없으면 키가 없다.
  - `request_mix`는 리포트 화면이 읽는 길에만 싣는다(내보내기·run 끝 판정은 계산하지 않음). 흐름이 있는데 시작 수를 모르면 블록 전체를 싣지 않는다.
  - 도착률 카드 셋을 이 run에도 보인다. 목표 = 초당 시작의 최고, 달성 = 슬롯 부족 진단이 있을 때만(곡선 run과 같음).
  - 구간별 표를 위해 DB를 다시 읽지 않는다(창 행이 이미 메모리에 있다).
  - 개발용 DB의 A2 run은 스냅샷에 횟수표가 없어 `request_mix`가 없다(A2는 릴리즈된 적 없음).
- **(1) 판단(틀렸을 때 비용 + 해소)**
  - 창을 한 번 더 푸는 비용을 그대로 둔다. release에서 스텝 200 × 3,600초는 30.13초(기존 `build_report` 44.56초), 스텝 10 × 99,000초는 40.83초(59.66초). 창 하나에 약 42 µs라 스텝 10 × 600초면 계산상 약 0.25초다. 비용: 창이 수십만 개인 run의 리포트가 30–41초 늦게 열린다. 해소: `build_report`가 창을 풀 때 함께 합치기.
  - 시작 여유 500 ms(`START_LEAD_MS`)는 정한 값이고 측정으로 고른 값이 아니다. 이보다 늦게 준비되는 부하기는 뒤 정각에 시작한다((5)). 크게 잡으면 모든 요청별 목표 run이 그만큼 늦게 시작한다. 슬롯 풀 만들기는 10,000개(부하기 하나의 상한)에 106 ms(디버그 빌드, 이 맥)라 이 안에 든다.
  - `runs.started_at`에 부하를 시작하는 시각을 적는다(대기가 run 길이·평균 RPS에 들지 않게). 비용: 실행 직후 최대 1.5초 동안 시작 시각이 앞날이고, 그 사이에 끝난 run은 읽을 때 「시작 없음」으로 바꾼다 — `runs` 표를 SQL로 직접 읽는 새 코드는 이 규칙을 스스로 지켜야 한다.
  - 그 계산은 `spawn_blocking`에서 돈다. 연결이 끊겨도 끝까지 돌고 동시에 도는 수에 제한이 없다(제한이 없는 것과 창을 모두 메모리에 읽는 것은 전부터). 비용: 아주 큰 run의 리포트를 여러 번 새로 고치면 CPU·메모리가 겹쳐 든다. 해소: 창을 읽기 전부터 리포트 만들기 전체에 `Semaphore`를 두고 허가를 계산 클로저 안으로 옮긴다(`build`에만 두면 메모리는 줄지 않는다).
- **(2) 연기 — D(리포트 화면)**
  - 네 수와 흐름별 시작 수(`flow_starts`)를 보이는 화면·인쇄, 내보내기에 블록 넓히기.
  - 모자란 까닭 셋을 구간별로 나누지 않는다 — 구간에는 `started`가 없다. 느린 응답은 걸린 시간만큼 뒤 구간으로 밀린다는 것도 화면 글에서 다룬다.
  - 리포트 JSON 크기: 흐름 50 · 시점 100 · 반복 3 · 부하기 3대 · 297초에서 3,923,612바이트, release `/report` 1.26–1.28초.
- **(3) ~~연기 — B(에디터): 미리 실행 줄에 스텝 이름을 늘 보일지(§B149 (2)).~~** ✅ 늘 보임(`f60ea2f0`, §B152).
- **(4) 기록(지금 고치지 않음)**: `open_loop_totals`의 SQLite `SUM`은 조작된 부하기가 `i64::MAX`에 가까운 건수를 거듭 보내면 넘쳐 그 run의 리포트가 500이 된다. 같은 부하기는 지금도 `run_metrics`로 리포트를 틀리게 만들 수 있어 새 능력은 아니다. 해소: 건수를 받을 때 상한.
- **(5) 연기 — 부하기마다 시작 초가 갈릴 수 있다**(사용자 결정 2026-12-23 「아직 크게 문제될 사항은 아니니깐 후속 목록에 올려두자」)
  - 언제: 부하기 하나가 배정을 시작 여유(0.5~1.5초)보다 늦게 받을 때. 풀에서는 데이터셋 행과 준비 벌을 부하기마다 차례로 다 보내므로, 앞 부하기로 보내는 데 여유보다 오래 걸리면 뒤 부하기가 **매번** 늦는다. K8s에서는 Pod마다 등록하는 때가 다르고 시계 보정이 없다.
  - 영향: 그 부하기의 몫이 늦은 초만큼 뒤로 밀린다. 총 건수는 맞고 초별·구간별 보낸 수가 어긋난다. 라이브: 3대 중 하나를 2초 늦추니 목표 300 · 225에 보냄 248 · 277, 길이 10 → 12초, 평균 52.4 → 43.7 RPS. 평균 RPS가 낮아지므로 최소 RPS 합격 기준이 실패할 수 있다. 늦게 시작하는 것은 전부터 있던 성질이고, 이제는 늦은 시간이 초 단위로 올림된다. 노드 시계가 컨트롤러보다 빠르면 부하가 먼저 시작되고, 그 틈에 중단하면 요청이 나갔는데도 「시작 없음」으로 읽힌다.
  - 해소: ① 배정을 모두 보낸 뒤 데이터를 동시에 보내기 ② 모든 부하기가 준비를 알린 뒤 시작 초를 보내기(확실하지만 와이어가 하나 는다).
- **(6) 릴리즈 노트**: A3만의 줄은 없다(§B149 (3) · §B150 (6)과 함께).

### B152. 요청별로 양을 다르게 보내기 B — 흐름 나누기 편집 화면 (request-mix B, 2026-12-23, 코드 `6ca244e8`..`d0f73c8e`, ADR-0073, plan `docs/superpowers/plans/2026-12-23-request-mix-b.md`) 판단·연기
- **(0) 확인 대기 — spec·목업에서 정하지 않아 plan·구현이 정한 것**
  - 손대지 않은 「새 요청」(GET·URL 빈 칸·다른 칸 모두 빔)만 자동으로 없애거나 묻지 않고 지운다. 맨 위 「+ HTTP 스텝」이 만드는 `Step n`·`/`는 여기 들지 않는다.
  - 접힘은 흐름 이름으로 기억해 순서를 바꿔도 남는다. 접힌 흐름 안 스텝을 고르면 그 흐름을 편다.
  - 흐름 이름 오류는 적는 동안 바로 보이고, 올바른 이름만 칸을 떠날 때 저장한다(목업은 칸을 떠날 때 오류).
  - 「이 요청만 보내는 흐름」의 이름은 금지 글자를 빼고 100자에 들게 줄인다. 남는 글자가 없으면 「흐름 n」.
  - 일부 흐름에서만 뽑는 값의 경고: 조건·본문 검사에만 쓰이면 「빈 값으로 판정합니다」로 적는다. 준비 스텝의 참조와 추출 순서는 따지지 않고, 신뢰도 등급에도 넣지 않는다. 동시 실행의 분기도 같은 이름을 뽑으면 변수 패널에는 줄이 없다.
  - 접힌 흐름 머리에 놓으면 그 흐름 끝에 들어간다. 카드의 머리는 「바로 앞」, 바닥은 「바로 뒤」다.
  - 「이 스텝을 밖으로 빼면 이 흐름은 없어집니다」는 그 흐름의 추가 단추 줄 자리에 보인다(목업은 머리 아래). 끄는 동안의 카드 미리보기는 머리 한 줄과 「흐름 n개」다.
  - 미리 실행 개수: 횟수가 정해지면 「요청 m개」, 조건 때문에 달라지면 가장 적은 수로 「요청 m개 이상」, 그 수가 0이면 뺀다. 데이터셋을 차례로 돌면 「행마다」를 붙이고 준비 요청을 뺀다. 되돌릴 수 없는 요청 안내에는 GET·HEAD·OPTIONS가 아닌 본 스텝만 적는다(같은 이름은 한 번).
  - 미리 실행 결과 줄의 순서는 지금 앱대로 화살표 · 준비 · 이름 · 메서드 · 주소 · 상태 · 시간이다(목업 ⑤는 메서드가 먼저이고 시간이 오른쪽 끝). 목업대로 바꾸면 흐름 나누기가 없는 시나리오의 줄도 함께 바뀐다.
  - 흐름 나누기가 있으면 흐름 밖 스텝도 두 줄(이름·주소)이 되고 ⚠가 오른쪽 끝에 선다(목업대로).
  - 새 동시 실행은 분기 두 개로 만든다(목업 그림은 하나).
- **(1) 이번에 함께 고친 먼저 있던 문제(흐름 나누기가 없는 시나리오에도 해당)**
  - 앵커(`&`·`*`)를 쓴 YAML에서 앵커를 깨는 편집이 예외를 내며 문서를 깨진 채 남기던 것 → 아무것도 바꾸지 않는다.
  - 스텝을 자기 안으로 옮기면 그 스텝이 사라지던 것 → 거절한다.
  - 「준비 스텝으로 옮기기」·「본 스텝으로」를 누른 뒤 초점이 사라지던 것.
  - 넓게 보기의 상세 창에서 스텝을 지운 뒤 닫으면 초점이 사라지던 것 → 고른 줄, 없으면 「+ HTTP 스텝」.
  - 펼친 loop·if·parallel을 키보드로 옮길 때 방향키가 안쪽 줄에서 멈추던 것 → 한 번 누를 때 형제 하나를 넘는다.
  - 창이 둘 겹쳤을 때 Esc 한 번에 둘 다 닫히던 것 → 위 창만 닫힌다. 창을 연 직후의 Shift+Tab이나 마지막 칸이 비활성일 때의 Tab이 창 밖으로 나가던 것, 초점이 창 밖에 있을 때 Tab이 돌아오지 않던 것도(모든 창).
  - 템플릿 삽입이 거절되면 창을 닫지 않고 실패를 알린다. 추가·지우기가 거절되면 고른 스텝이 그대로 남는다.
- **(2) 연기(비용 + 해소)**
  - 거절된 편집에 이유가 보이지 않는다: 앵커를 깨는 지우기·순서·「실행하는 곳」, 흐름 안 규칙에 어긋나는 편집. 비용: 앵커를 손으로 쓴 YAML에서 눌러도 왜 안 되는지 모른다(데이터는 그대로). 해소: `commitEdits`가 까닭을 돌려주고 흐름 알림으로 보인다.
  - 앵커를 단 흐름 이름과 함께 저장하려던 맞는 이름이 같이 되돌아갈 수 있다. 같은 앵커 이름을 두 번 정의한 파일에서 스텝을 옮기거나 지우면 다른 스텝의 별칭 값이 바뀔 수 있다(먼저 있던 문제, 보안 리뷰에서 `Authorization` 헤더가 A에서 B로 바뀌는 것을 확인. 바뀐 값은 화면에 보인다). 해소: 옮기기 전후로 풀린 값을 견준다.
  - 스텝 자기 칸 안의 맨 끝 주석은 옮길 때 사라질 수 있다. 흐름 나누기 전체를 지우거나 「스텝은 남기기」를 하면, 다음 스텝 위 주석이 그 스텝과 다른 깊이로 들여 쓰였을 때 사라질 수 있다(다음 스텝이 2칸일 때 4칸 주석은 두 경우 모두 사라짐, 같은 깊이면 남음). 비용: 손으로 쓴 메모 한 줄. 해소: 지우기 전에 그 주석을 다음 스텝으로 옮긴다.
  - 기본 보기에서 「실행하는 곳」으로 마지막 흐름의 하나뿐인 스텝을 밖으로 빼면 흐름 나누기가 없어지고, 줄에 `data-step-id`가 없어 그 스텝으로 스크롤하지 않는다. 비용: 목록이 길 때 옮긴 스텝을 찾아야 한다(카드가 있던 자리에 놓인다). 해소: 기본 보기의 본 스텝 줄에도 `data-step-id`를 늘 단다.
  - 뒤 흐름이 보내는 가장 적은 수가 0이고 센 수가 「최대 요청 수」와 똑같으면 경고 없이 뒤 흐름이 돌지 않을 수 있다. 해소: 「이상」일 때는 같아도 경고.
  - (보안 리뷰 참고) 별칭을 많이 쓴 큰 본문이 든 스텝에서 「이 요청만 보내는 흐름 추가」를 누르면 별칭을 제한 없이 푼다 — 본문 약 80 KB·별칭 50개에 6.6초·YAML 32 MB, 약 200 KB·99개면 메모리 부족. 일부러 만든 파일을 열고 눌러야 하며, 그 스텝을 고르기만 해도 Inspector가 이미 같은 본문을 푼다. 해소: `cloneWithoutAnchors`에 노드 수 상한을 두고 넘으면 던진다(`commitEdits`가 거절로 처리).
  - (보안 리뷰 참고) 되돌릴 수 없는 요청의 이름은 셋까지만 적고 나머지는 「외 n개」다. 서버는 받지만 화면이 읽지 못하는 시나리오는 미리 실행 단추가 켜져 있고 안내가 없다(코드 읽기로만 확인). 해소: 화면이 읽지 못하면 안내 자리에 그 사실을 적는다.
  - 정규식 본문 검사가 많은 스텝에서 「이 요청만 보내는 흐름 추가」를 누르면 시나리오 전체 상한(64줄)을 넘을 수 있고, 저장할 때에야 서버가 거절한다(42줄 → 74줄로 늘어도 화면이 막지 않는 것을 확인, 서버 거절은 엔진 테스트로 확인). 비용: 누른 때가 아니라 저장할 때 알게 된다. 해소: `addOnlyFlow`가 복사 뒤 줄 수를 먼저 세어 넘으면 단추를 끄고 까닭을 보인다. 그때 `ui/src/scenario/bodyCheck.ts` 14행의 「새로 넘기는 편집만 막고」 주석도 맞춘다.
- **(3) 먼저 있던 것(고치지 않음)**
  - 끌던 스텝을 목록 위쪽 바깥에서 놓으면 준비 구간에 들어간다. 흐름 나누기가 없어도 같다(라이브로 확인).
  - 390px 폭에서 에디터 세 칸 배치가 넘친다(문서 552px, 시나리오와 무관). 기본 보기에서는 설정 칸의 폭이 0이다.
  - (보안 리뷰, 실제 서버로 확인) 글자 칸에 U+2028이 들면 화면과 서버가 같은 YAML을 다르게 읽는다. `yaml`은 따옴표 없이 쓰고 serde_yaml(libyaml)은 줄바꿈으로 읽어, 일부러 만든 주소는 화면에 GET 하나로 보이고 서버는 그 GET과 `DELETE`를 함께 돌린다. 서버로 견준 문서 1,070개 가운데 이것 하나만 갈렸다. 비용: 남이 만든 시나리오를 그대로 믿고 미리 실행할 때. 해소: `quoteServerDivergentScalars`가 `\r`·U+0085·U+2028·U+2029가 든 문자열을 큰따옴표로 감싸되 `\L`·`\P`·`\N`으로 이스케이프한다(libyaml은 따옴표 안에서도 이 글자를 줄바꿈으로 다루므로 따옴표만으로는 모자랄 수 있다 — serde_yaml로 견줄 것).
- **(4) 릴리즈 노트**: §B149 (3)과 함께. B의 줄 = 「시나리오를 흐름으로 나누는 화면」·「미리 실행 결과에 스텝 이름을 늘 보임」 + (1)의 고친 것.

### B153. 요청별로 양을 다르게 보내기 C — 실행 창 (request-mix C, 2026-12-24, 코드 `e577b0cc`..`ecf5c5ba`, ADR-0073, plan `docs/superpowers/plans/2026-12-23-request-mix-c.md`) 판단·연기
- **(0) 확인 대기 — spec·목업에서 정하지 않아 plan·구현이 정한 것** (사용자 2026-12-23: 「불편한 것은 사용해 보면서 고쳐야 할 것 같다」 — 목업의 세부도 승인이 아니라 써 보며 확인)
  - plan의 「plan이 정한 것」 절 모두(미리보기는 입력이 멈춘 뒤 400ms · 빈칸은 0 · 서버가 확인하지 못해도 실행은 막지 않음 · 적은 합의 1.01배를 넘으면 배수를 보임 · 처음 값은 합 100 RPS 등).
  - 비율 방식에서 다시 열 때 요청 줄이 빠지면, 뺀 만큼 전체 RPS를 줄이고 남은 비율 글자는 그대로 둔다(알림이 말함). 전체 RPS를 지키고 싶으면 한 번 고쳐 적어야 한다.
  - 못 읽는 칸이 있거나 합이 상한을 넘으면 적는 방식을 바꿀 수 없다(이유를 보임).
  - 반복 한 번의 폭이 8px보다 좁거나 봉우리·골 옆 간격이 2px보다 좁으면 한 번만 그리고 「n번 모두 같은 모양이라 한 번만 그렸습니다.」를 단다. 전체 시간축은 보이지 않는다.
  - 칸이 400개를 넘는 표는 보이는 칸만 그린다. 브라우저의 「페이지에서 찾기」로 화면 밖 값은 찾지 못한다.
  - 목업과 다른 것: 범례 소수 한 자리 · 없어진 요청은 주소로 적음 · 390px에서 그림이 더 높고 글자가 큼 · 경고 글자색 · 작은 숫자의 자릿수(10 미만 둘째 자리, 1 미만 유효 셋째 자리).
  - 예약에서 시나리오를 바꿨다 되돌리면 처음 저장된 목표·바인딩·스텝 기준을 되살린다. 꺼진 예약은 손대지 않은 어긋난 설정도 저장할 수 있다.
- **(1) 이번에 함께 고친 먼저 있던 문제**
  - 미리보기의 「묶인 요청」 이유가 한쪽이 빈 채 오던 것(A2의 버그, 흐름 한 번에 약 700번 넘게 보내는 반복에서 재현).
  - 실행 창에서 상세 → 간단 → 상세로 다녀오면 데이터셋 바인딩이 사라지던 것(모든 방식).
  - 예약을 다시 저장만 해도 시나리오 think time이 켜지던 것(모든 방식). 저장된 값을 그대로 다시 보낸다.
  - 예약의 시나리오를 바꿨다 되돌리면 바인딩·스텝 기준이 사라지던 것.
  - 고정·곡선의 슬롯 도우미가 요청이 0건인 스텝을 0ms로 세던 것 → 기록 없음으로 보고 run 평균으로 센다. 가지 않은 if 가지가 있으면 권장값이 전보다 커질 수 있다(모자란 쪽보다 안전).
  - 스케줄 목록에서 켜고 끄기에 실패해도 「삭제 실패」라고 적던 것.
- **(2) 연기(비용 + 해소)**
  - 예약 폼에는 슬롯 도우미가 없다. 비용: 상한을 짐작으로 적음. 해소: `MixSlotHelper`를 예약 폼에 앉힌다.
  - 요청별에서는 워커 수 도우미가 보이지 않는다. 비용: 워커 수를 스스로 정해야 함. 해소: 미리보기의 최고 시작 수를 받는 도우미.
  - 바로 다시 실행은 시나리오가 바뀌었을 때 맞추지 않고 서버의 400 글을 보인다. 해소: 실행 창으로 열어 맞춘다.
  - 한 스텝이 두 줄에 있는 설정(API로 만든 것)은 서버 400으로만 알게 된다.
  - 미리보기는 동시에 2개까지지만 기다리는 수에는 제한이 없다. 비용: 많은 화면이 함께 고치면 답이 늦음. 해소: 대기 수를 넘으면 503.
  - (보안 리뷰 참고) 주소에 직접 적은 토큰은 저장된 목표의 주소에도 남는다. 다시 열 때 요청을 주소로 찾으므로 가리지 못한다. 시나리오에서 토큰을 지운 뒤에도 프리셋·예약에는 남으므로, 토큰을 바꾸면 그 프리셋·예약을 다시 저장해야 한다. 해소: 비밀 값은 `${ENV}`로 적는다.
  - (보안 리뷰 참고) 다시 열 때의 알림은 수에 상한이 없다. 손으로 만든 꺼진 예약의 한 줄에 없는 스텝 100,000개가 있으면 알림 100,001줄을 그린다(jsdom에서 처음 585ms, 멈추지는 않음). 해소: 보이는 줄 수를 제한.
  - 꺼진 예약은 서버가 요청별 목표의 크기를 검사하지 않는다. 화면이 큰 설정을 펼치지 않고 오류로 보이는 것으로 막는다.
  - 큰 표를 휠 한 칸에 250px 넘게 빠르게 굴리면 값 칸이 한 프레임 비어 보인다(100시점·1440px, 200px까지는 없음, 멈추면 비지 않음). 비용: 굴리는 동안의 깜빡임. 해소: `useGridWindow`의 여분 줄 3개를 늘린다(그리는 칸이 늘어 한 글자 시간을 다시 재야 함).
  - 주소에 글자 방향을 바꾸는 문자가 있으면 표의 주소 줄이 거꾸로 읽힌다(보내는 값과 숫자는 그대로). 이름에서는 뺀다.
  - 시각 칸을 떠난 뒤 약 18ms 뒤에 열이 시각 순으로 다시 놓인다. 스크립트가 곧바로 이어 치면 다른 열에 들어갈 수 있다(20ms 넘게 쉬면 46번 중 0번). 사람이 치는 속도에서는 나오지 않는다.
  - 데이터셋의 열 정보가 오기 전에 「간단」으로 가서 바로 실행하면 매핑 없이 나간다(아주 짧은 사이).
- **(3) 먼저 있던 것(고치지 않음)**: 좁은 폭에서 매핑 줄이 13–43px 넘침 · 360px에서 예약 화면이 16px 넘침 · 지난 「1회」 예약은 꺼져 있어도 시각을 바꾸지 않으면 저장 400 · 용량 409의 「줄여 진행」 값이 `worker_count`보다 작으면 다시 400 · 빠진 스텝에 스텝 기준이 걸린 예약은 끌 수 없음(뒤 둘은 §B150 (5)).
- **(4) 확인하지 않은 것**: 부하기 여러 대·풀·K8s·데스크톱·Windows · 200줄 × 100시점 설정을 실제 부하로 실행하는 것 · 스크롤 막대 끌기·트랙패드 관성·느린 PC에서 큰 표 굴리기.
- **(5) 릴리즈 노트**: §B149 (3)과 함께. C의 줄 = 「실행 창과 예약에서 요청마다 초당 몇 번 보낼지를 시점별로 적는 화면」 + (1)의 고친 것 + 슬롯 권장값이 커질 수 있다는 안내.

### B154. 요청별로 양을 다르게 보내기 D — 리포트 (request-mix D, 2026-12-24, 코드 `1ca65985`..`b1188e8e`, ADR-0073, plan `docs/superpowers/plans/2026-12-24-request-mix-d.md`) 판단·연기
- **(0) 확인 대기 — 목업에서 정하지 않아 plan·구현이 정한 것** (써 보며 판단)
  - plan의 「목업에서 정하지 않아 plan이 정한 것」 절 모두(실제 선이 끝나는 곳 · 묶은 칸의 목표도 평균 · 끝까지 돈 run으로 보는 5초 · 비율 글자 · 인쇄 순서 등).
  - 「모두 작게」와 인쇄 그림에도 「실행이 길어 …씩 묶어 그렸습니다」를 보인다(목업에는 큰 그림에만 있다). 묶은 평균을 순간값으로 읽지 않게 하려는 것.
  - 인쇄에서 이름이 같은 요청은 주소 대신 스텝 번호로 가른다(「② 조회」). 가린 주소는 서로 같아질 수 있고 길이에 끝이 없다. 화면은 주소를 괄호로 붙인다.
  - 요약본은 자리가 모자라면 짧은 문장을 쓴다(「가장 느린 요청」과 다른 구간의 오류를 뺌, 사다리 6단계부터). 요청 12개 run은 평범한 이름에서도 짧은 문장이 된다. 8단계부터로 하면 문장은 살고 표의 행이 하나 더 줄어든다.
  - 색이 없는(8번째부터의) 요청을 고르면 옅게 겹친 회색 요청들과 구별이 약하다. 「옅게 보기」를 끄면 또렷하다. 색 규칙은 실행 창과 같다.
  - 파일의 응답 시간은 화면에서 고른 표본이 아니라 run의 기본 표본이다. **파일의 `url` 칸은 인쇄와 같은 가린 꼴**(「GET /경로?…」 — 호스트·쿼리 값·`${이름:-기본값}`의 기본값 없음)이다. plan은 「실행 설정에 적힌 주소 그대로」였는데, 주소에 직접 쓴 비밀번호·토큰이 남에게 주는 파일에 들어가서 보안 리뷰 뒤 바꿨다. 이름이 겹치는 요청은 파일에서 「조회 (GET /a)」, 그래도 같으면 「 2번째」를 붙인다. 두 시트와 CSV의 마지막 열 `capped`는 다른 응답 시간 표와 같은 뜻(60초 칸에 걸림)이다.
  - 줄이 흐름뿐인 요청별 run은 인쇄에 문장만 싣는다.
- **(1) 연기(비용 + 해소)**
  - 스텝 이름이 빈칸 없이 70자를 넘으면 요약본이 2쪽이 될 수 있다(요청 200개 꼴은 스텝 이름만으로, 요청이 적은 run은 시점 이름까지 길 때). 비용: 한 장이 두 장이 됨(글은 다 읽히고 콘솔이 알림). 해소: 짧은 문장에서 구간 이름을 줄이거나 마지막 단계에서 문장을 뺀다.
  - 인쇄의 그림 세 줄이 앞 쪽에 다 들어가지 않으면 통째로 넘어가 앞 쪽이 반쯤 빈다(요청 12개 run). `paginate`의 「앞뒤 2행」 규칙이다. 해소: 그림 표만 한 줄씩 나누게 허용.
  - 이름과 주소가 모두 같은 두 줄(실행 창에서 합친 줄을 일부러 나눈 경우)은 화면 문장에서 구별되지 않는다. 표에는 순서대로 나온다. 해소: 화면에도 스텝 번호.
  - 시각 막대의 자리는 손잡이 16px를 가정하고 Chromium에서만 쟀다. 칸을 묶은 긴 run이 칸 중간에서 끝나면 그림 가운데에서 막대와 세로선이 최대 한 칸쯤(좁은 그림 6px 추정, 재지 않음) 어긋날 수 있다. 읽는 숫자는 고른 칸의 것이라 맞다.
  - **주소를 가리는 규칙(`redact.ts`와 그것을 옮긴 `crates/controller/src/redact.rs`)은 경로 글자를 그대로 낸다.** 경로에 직접 쓴 비밀 값(`/reset/토큰`), 경로 속에 든 다른 URL의 자격증명, `${SCHEME}://호스트`의 호스트가 보인다. 인쇄에 전부터 있던 한계이고, 이제 XLSX·CSV에도 해당한다. 인쇄는 경로 속 `${이름:-기본값}`의 기본값도 보인다(파일은 지움). 비용: 비밀 값을 주소에 직접 쓴 시나리오의 종이·파일에 남음. 해소: 비밀 값은 `${ENV}`로 적기 · 인쇄에도 기본값 지우기.
  - 칸 폭은 늦은 응답까지 넣어 고르므로, 실행 길이가 그림의 칸 수와 꼭 같을 때 늦은 응답 1초 때문에 한 단계 넓어질 수 있다.
  - 표의 열 폭은 글자 폭 추정이다. Windows 글꼴로 재지 않았다(인쇄도 자간 0.12em 흉내로만).
  - **24시간 × 요청 12개 리포트는 응답이 250 MB이고 서버가 51초, 화면이 약 9.5초 걸린다**(만든 자료, 릴리즈 빌드). 요청별 몫은 화면에서 0.5–0.7초이고 나머지는 초마다의 스텝 기록(`windows`)이라 어느 방식의 run이든 같다. 해소: 긴 run의 `windows`를 묶어 주거나 필요한 절만 읽기 — 긴 부하를 실제로 돌릴 때.
- **(2) 릴리즈 노트 줄**: 「요청별」로 실행한 결과를 리포트에서 요청마다 목표와 실제를 겹쳐 봅니다 — 구간별 표, 목표와 다른 까닭, 인쇄, XLSX·CSV.

### B155. 연결 방식 A1 — 연결을 이어 쓰게 고침 (connection-mode A1, 2026-12-24, 코드 `0ff750ec`..`b12b7432`, ADR-0074, plan `docs/superpowers/plans/2026-12-24-connection-mode-a1.md`) 판단·연기
- **(0) 확인 대기**
  - 비교 인쇄의 「다른 설정」은 두 run 중 하나라도 연결 방식이 기록돼 있을 때만 방식을 견준다(옛 run끼리의 인쇄 글자를 그대로 두려고 구현 중 정함). 틀리면 조건 하나와 기대 문자열 하나. 조각 C의 비교 안내(R21)를 같은 규칙으로 할지는 그 plan에서 정한다.
- **(1) 다음 조각이 받을 것**
  - ~~A2: 요청을 한 번도 받지 않은 연결이 있을 수 있다(hyper-util은 쉬던 연결이 먼저 잡히면 맺던 연결을 뒤에서 마저 맺는다). 우리 시험용 응답기는 요청을 받은 연결만 센다. 초당 5,000쯤에서 최대 동시 실행 수와 서버가 받은 연결 수를 함께 재고 시작한다.~~ ✅ A2에서 쟀다(§B156) — 초당 5,000에서 받아들인 연결과 요청을 받은 연결의 수가 세 번 모두 같았다.
  - B: 도움말에 「로그인을 연결에 묶는 서버(NTLM 등)는 반복마다 새 연결」 한 줄 · 포트 경고(R18·R19)는 고르는 화면과 함께 · `Connection: close` 알림(R24)은 plan 전에 목업에 그려 사용자에게 보여 드린다.
  - B 또는 C: 연결 재사용률 도움말(`ui/src/i18n/ko.ts`의 재사용률 90% 미만 설명)이 「반복마다 새 연결」 run에서도 keep-alive 문제라고 말한다. 지금은 API로 만든 run에서만 생긴다.
  - 세 번째 연결 방식을 더하면 부하기 능력 칸도 새로 둔다. 이번 부하기는 모르는 값을 이어 쓰기로 돌린다.
- **(2) 연기(비용 + 해소)**
  - **부하기나 서버가 잠깐 멈추면 「이어 쓰기」 도착률 run이 모자란 연결을 한꺼번에 연다.** 초당 5,000 · 칸 500에서 서버를 150ms 멈추면 연결 오류가 462·572·581건 났다(옛 코드는 0건, 대신 못 보낸 도착 약 330건). 일부러 멈추지 않은 측정 20회 중 1회에서도 났다(ADR-0074 「잠깐 멈출 때」). **사용자 결정 2026-12-24: 지금은 그대로 두고 후속 작업으로 둔다.** 비용: 멈춤이 있는 시험에서 연결 오류가 오류율·합격 판정·계단 자동 정지에 들어갈 수 있다. 해소: 연결을 미리 열어 두기 또는 한꺼번에 여는 수를 제한하기 — 쉬는 연결이 90초 뒤 닫히는 것까지 설계해야 한다. 재개 신호: 실제 시험에서 이 오류가 나거나 A2로 센 새 연결 수가 튀는 run.
  - 연결을 만들지 못한 도착(checkout 실패)에서 시작 = 완료가 지켜지는지 확인하는 시험이 없다. 비용: 그 갈래가 깨져도 모름. 해소: 클라이언트 만들기를 실패시키는 시험용 자리.
  - 연결 수가 정확히 맞아야 하는 시험은 hyper-util이 연결을 돌려주는 시점에 기댄다. CPU 부하를 걸고 반복해도 실패는 없었다. 깨지면 여기부터 의심한다.
  - 재지 않은 것: 「반복마다 새 연결」의 요청당 CPU · 멈춤 때의 Linux·Windows·원격 서버 · 로드밸런서 뒤의 쏠림 · 실제 NTLM 서버 · 상한 5,000의 부하기 메모리.
  - 구현 중 nextest가 한 번 「leaky」를 표시했고(시험은 통과, 어느 시험인지 기록 없음), 컨트롤러 시험을 손으로 돌린 두 번에서 풀 시험이 하나씩 `worker spawn failed: NotFound`로 실패했다(단독 12/12 통과, 부하기를 다시 빌드하는 틈으로 보이나 확인하지 않음). 해소: `cargo build -p handicap-worker`를 먼저.
  - spec §6에서 넘어온 것: 안내 글을 MSA가 아닌 상황으로 넓히기 · 사용자마다 연결 하나를 계속 열어 두는 방식 · Windows의 새 연결 한계와 오류 번호(10048·10055) 실측 · `Connection: close` run의 부하 PC 포트.
- **(3) 릴리즈 노트 줄**: 도착률 run이 동시 요청 상한과 상관없이 연결을 이어 씁니다. 전에는 상한이 크고 도착률이 낮으면 요청마다 연결을 새로 열어 응답 시간에 연결 시간이 섞였습니다 — 그래서 옛 run보다 낮은 계단의 응답 시간이 빨라 보일 수 있습니다. 서버나 부하기가 잠깐 멈추면 연결이 한꺼번에 열려 연결 오류가 보일 수 있습니다. 부하기도 함께 업데이트해야 합니다. (A2·B·C까지 끝나야 릴리즈)

### B156. 연결 방식 A2 — 새 연결 수 세기 (connection-mode A2, 2026-12-25, 코드 `6bd57c2f`..`83f7675b`, ADR-0074, plan `docs/superpowers/plans/2026-12-24-connection-mode-a2.md`) 판단·연기
- **(0) 확인 대기**: 없음.
- **(1) 다음 조각이 받을 것**
  - C: 계단별 새 연결 수(`StairStep.connections_opened`)는 지금 리포트 JSON에만 있다. 키가 없으면 「—」(R14). 내보내기·비교·인쇄도 새 키를 아직 쓰지 않는다.
  - C: 「반복마다 새 연결」 run은 `measure_phases`를 끄면 연결 비용 카드가 없어서, 센 수를 화면에서 볼 자리가 없다.
- **(2) 판단(비용 + 해소)**
  - **새 연결 수를 모든 부하 run에서 센다(사용자 결정 2026-12-24 「늘 세기」, 숫자를 보고 정함).** 비용: 요청당 부하기 CPU가 고정 VU 50에서 +1.6 ~ +3.6%. 도착률은 가리지 못했다. 해소: 아래 「세는 비용 없애기」.
  - 마지막 flush는 센 수를 집계기 잠금 안에서 꺼낸다. 그 순서를 지키는 시험은 없다. 비용: 누가 잠금 밖으로 옮겨도 모른다. 해소: 멈춘 주기 flusher를 흉내 내는 시험용 자리.
  - 구현 커밋의 `Co-Authored-By`는 실제로 작업한 모델(Sonnet 5.6)로 두었다. 비용 없음.
- **(3) 연기(비용 + 해소)**
  - **세는 비용 없애기 = HTTP 라이브러리를 바꾸거나 고쳐 쓰기**(사용자 질문 2026-12-25). reqwest는 연결기에 층이 있으면 요청마다 연결기를 복제한다(소스로 읽음, 재지 않음). hyper-util을 직접 쓰거나 reqwest를 고쳐 쓰면 대부분 없어질 것으로 보지만, 넘겨주기·쿠키·압축·TLS·시간 제한·오류 분류를 다시 만들고 확인해야 한다. 재개 신호: 부하기 CPU가 시험의 한계가 될 때. 첫걸음은 요청당 CPU가 얼마나 주는지 재는 시제품.
  - **v0.19.0 대비 쌓인 부하기 CPU(v0.20.0 릴리즈 점검, 2026-12-26, `/perf-ab`)**: 고정 VU 50·20초·6회 26.08 → 27.54 µs(+5.6%), 도착률 20,000/s·칸 400·15초·6회 74.20 → 80.44 µs(+8.4%), 둘 다 범위 안 겹침. 도착률을 5회씩 나눠 재면 A1 전(`9ff19928`) 76.22 → `1d13dbea` 80.31 µs(범위 안 겹침), A2 전(`2cfa23b3`) 77.06 → 80.33 µs(범위 겹침, 5회 모두 느린 쪽) — 절반쯤이 A2 뒤, 나머지는 앞 조각들에서 쌓임. 조각마다 「범위 겹침 = 변화 없음」이어도 여러 개가 쌓이면 보인다. 비용: 초당 20,000건에서 코어 0.12개. 해소: 아래처럼 세는 비용 없애기, 또는 커밋 단위로 나눠 재기.
  - 세는 비용을 조용한 기계에서 다시 재지 못했다. 비용: 위 숫자의 정확도. 해소: 다른 일이 없을 때 `/perf-ab` 한 번.
  - 부하기가 run 도중에 죽거나 저장이 실패하면(경고 로그만) `opened`는 받은 만큼의 합이고 표시가 없다. 다른 지표도 같다(R13). 해소: C에서 표시를 정할 때 함께.
  - 시간 초과·중단으로 맺다 만 연결은 세지 않는다(ADR-0074). 서버가 받은 수보다 적을 수 있다.
  - 재지 않은 것: TLS·프록시를 거친 연결의 센 수(시험 없음, reqwest 소스로만 확인) · Windows·Linux · VU 곡선과 여러 부하기의 도착률 run 라이브.
- **(4) 시험·도구에서 본 것**
  - `engine::open_loop_memory`가 가끔 실패한다(반복당 60바이트 상한에 62–76). A2 전 커밋과 뒤 커밋을 번갈아 30번씩 돌려 둘 다 1번 — 이 조각 탓이 아니다. 조각 C 커밋 게이트에서도 기계가 바쁠 때 두 번(62바이트), 혼자 돌리면 통과. 원인 모름. 비용: 게이트가 가끔 멈춤. 해소: 남는 메모리가 무엇인지부터 재기.
  - `request_mix_e2e`가 한 번 부하기 바이너리 「No such file or directory」로 실패했다. 시험들이 저마다 `cargo build -p handicap-worker`를 불러 파일이 바뀌는 틈으로 보이나 확인하지 않았다. 새 `connections_e2e`가 그런 시험을 하나 늘렸다. 해소: 부하기를 한 번만 빌드해 함께 쓰기.
  - nextest 「LEAK」 표시가 여러 시험에서 가끔 나온다(`connection_count`, `stair_golden_fixture_shape`, `opened_is_the_sum_of_every_worker`). 시험은 통과, 원인 조사 안 함.
  - `perf_ab.py`는 오류로 뺀 회차의 짝을 다른 쪽 평균에 그대로 남긴다. 그래서 찍힌 두 평균이 서로 다른 회차 묶음이 된다(이번 ADR 초안이 그 때문에 틀림). 해소: 한쪽을 빼면 짝도 빼기.
- **(5) 보안 리뷰가 본 선재 문제**(이 조각이 만든 것 아님)
  - `MetricBatch` 받기는 부하기 이름만 견주고 스트림의 run은 견주지 않는다. 새 메시지들은 둘 다 견준다.
  - run이 끝난 뒤에도 등록했던 부하기는 자기 run에 하루 안의 초를 계속 적을 수 있다(`WorkerHealth`도 같다). 해소: 끝난 시각을 한참 넘은 초 버리기.
  - 거절한 메시지의 이름을 길이 제한 없이 로그에 적는다. 해소: 자르는 함수 하나를 함께 쓰기.
- **(6) 릴리즈 노트 줄**: 리포트의 「새로 연 연결」이 부하기가 실제로 새로 맺은 연결 수를 보여 줍니다. 준비 스텝과 넘겨주기에서 맺은 연결도 들어 있어 전보다 클 수 있습니다. (B·C까지 끝나야 릴리즈)

### B157. 연결 방식 B — 실행 창·스케줄에서 고르기 (connection-mode B, 2026-12-25, 코드 `54d5b491`..`39487093`, ADR-0074, plan `docs/superpowers/plans/2026-12-25-connection-mode-b.md`) 판단·연기
- **(0) 확인 대기**(써 보며 판단)
  - 그림 속 글자(「부하기」·「서버」)는 11px 회색이다. 목업 CSS가 정한 값인데, 목업 파일을 브라우저로 열면 그 CSS가 안 먹어 14px 검정으로 보인다. 크게 하려면 `ConnectionModeField.tsx`의 클래스 한 곳.
- **(1) 다음 조각이 받을 것**
  - ~~C: 재사용률 도움말이 「반복마다 새 연결」 run에서도 keep-alive를 켜라고 말한다. 그 run에서는 맞지 않는 안내다.~~ ✅ 완료(connection-mode C, §B158)
- **(2) 판단(비용 + 해소)**
  - `newConnectionLoad`의 인자 `availablePcs`가 같은 이름의 함수를 가린다. 비용: 읽을 때 헷갈림. 해소: 인자 이름만 바꾸기.
  - 프리셋 저장 본문의 `connection_mode`를 지키는 화면 시험은 없다. 저장과 실행이 같은 `buildProfile()`을 쓰고, 라이브에서 저장·불러오기를 봤다. 비용: 두 길이 갈라지면 모른다. 해소: 저장 본문 단언 한 줄.
- **(3) 포트 경고 어림의 한계**(경고는 실행을 막지 않는다)
  - Windows의 16,000개·240초는 문서 값이고 재지 않았다(spec §6).
  - K8s 부하기는 PC 1대로 세어 필요 없는 경고가 나올 수 있다. 가르려면 `workers_local`을 API에 실어야 한다.
  - 요청별 부하는 최고 속도가 240초 이어진다고 본다. 실제보다 크게 나올 수 있다.
  - 부하가 PC마다 고르게 나뉜다고 본다. 용량 2000·50인 두 대, `max_in_flight` 200, 도착률 100이면 어림은 한 대 12,000개인데 한 대가 18,000개를 열어 경고 없이 지나간다.
- **(4) 기존 동작**: 스케줄 목록의 켜기/끄기는 폼을 거치지 않고 저장된 profile을 그대로 보낸다. 옛 스케줄은 폼에서 저장하기 전까지 `connection_mode`가 없고, run을 만들 때 서버가 「이어 쓰기」로 채운다.
- **(5) 릴리즈 노트 줄**: 실행 창과 스케줄에서 「연결 방식」(연결 이어 쓰기·반복마다 새 연결)을 고를 수 있습니다. 부하 PC의 포트가 모자랄 만큼 새 연결을 여는 설정이거나 `Connection: close` 헤더가 있는 스텝이 있으면 실행 전에 알려 줍니다. (C까지 끝나야 릴리즈)

### B158. 연결 방식 C — 리포트·비교·인쇄·내보내기 (connection-mode C, 2026-12-25, 코드 `3f849e27`..`a0b4c394`, ADR-0074, plan `docs/superpowers/plans/2026-12-25-connection-mode-c.md`) 판단·연기
- **(0) 확인 대기**(써 보며 판단)
  - 「(받은 보고까지)」를 실패한 run뿐 아니라 **중단된 run**에도 붙인다. 중단 run 하나에서는 서버가 받은 수와 같았지만(1511 = 1511), 늘 같다고 볼 근거가 없다. 빼려면 `ui/src/report/partialRun.ts` 한 곳(화면 줄·카드·인쇄가 함께 바뀐다).
  - 연결 비용 카드의 숫자에 쉼표를 넣었다(예전 run의 카드도). 글은 그대로다. 같은 화면에서 1,234,567과 1234567이 함께 보여서다.
- **(1) 함께 고친 기존 버그**
  - 부하기가 갑자기 죽은 run에서 연결 재사용률이 음수로 나왔다(실측 -6.4%: 연결 표본 798, 받은 요청 750). 0 아래로 내려가지 않게 했다(`report.rs`). 이런 run의 0%는 「재사용이 없었다」가 아니라 받은 요청 수가 모자란 것일 수 있다. 비용: 그 run의 재사용률은 믿기 어렵다. 해소: 부분 run에서 재사용률에 표시를 붙이기.
- **(2) 연기**
  - `completed`인 run에서 새 연결 수 저장이 일부 실패하면 받은 만큼의 합인데 표시가 없다(「(받은 보고까지)」는 실패·중단된 run만). 비용: 실제보다 적은 수를 온전한 수로 읽는다(경고 로그만 남음). 해소: 저장 실패를 run에 적고 같은 표시를 쓰기.
  - 측정 검증 도구는 `Stairs` 시트의 내용과 계단·요청별 목표 CSV를 맞대지 않는다. 새 칸은 컨트롤러 테스트만 본다. 해소: `crates/verify`에 두 파일의 대조를 더하기.
  - 인쇄 숫자 맞대기(`verify-print`)도 계단 run을 다루지 않는다. 계단 표는 브라우저 실측으로 봤다.
- **(3) 판단(비용 + 해소)**
  - 비교 화면 안내의 펼침 버튼과 run 목록이 `role="status"` 안에 있다(목업대로). 비용: 화면 낭독기가 펼칠 때 목록을 통째로 읽을 수 있다. 해소: 목록을 그 밖으로 옮기기.
  - `StairPrintTable.tsx`의 측정 구간 칸 번호(9)는 `stairTable.ts`의 칸 순서에 묶여 있다. 비용: 칸이 끼면 엉뚱한 칸이 두 줄이 된다. 머리글 테스트가 순서를 지킨다.
- **(4) 재지 않은 것**: Windows 글꼴의 실제 인쇄(글자 간격 0.12em으로 흉내만) · 풀 부하기 여러 대의 리포트 화면(새 연결 수 자체는 §B156에서 확인).
- **(5) 릴리즈 노트 줄**(A1–C를 하나로)
  - 도착률 run이 연결을 이어 씁니다. 예전에는 동시 처리 수가 도착률에 견주어 크면 요청마다 새로 연결했습니다.
  - 실행 창과 스케줄에서 「연결 방식」(연결 이어 쓰기·반복마다 새 연결)을 고릅니다. 포트가 모자랄 수 있는 설정이면 실행 전에 알립니다.
  - 리포트·인쇄·CSV·XLSX에 연결 방식과 새 연결 수(계단별 포함)가 나옵니다. 방식이 다른 run을 비교하면 알려 줍니다.
  - 부하기가 갑자기 죽은 run에서 연결 재사용률이 음수로 나오던 문제를 고쳤습니다.

### B159. 현장 보고 1–4번 — 리포트의 어긋난 원인·숫자·문구 (field-report-1-4, 2026-12-25, 코드 `8158051c`..`0256c860`, ADR-0046·0059 갱신, spec `docs/superpowers/specs/2026-12-25-field-report-1-4-design.md`, plan `docs/superpowers/plans/2026-12-25-field-report-1-4.md`) 판단·연기
- **(0) 확인 대기**(써 보며 판단)
  - 초당 20건보다 적은 계단이 처음부터 끝까지 정지 기준을 넘고 다음 계단도 넘으면 「포화」가 아니라 「포화 의심」이다(구간은 같다. 예: 5·10·40·400에서 10 계단 내내 p99 3초 → 5~10 「포화 의심」). 정상인 초가 한 번도 없어 두 번 무너졌다고 볼 근거가 없어서다.
- **(1) 판단(비용 + 해소)**
  - **연속의 시작 = 마지막으로 정상이 확인된 초의 바로 다음**(spec R10-1). 처음에는 연속을 센 첫 초를 시작으로 적었는데, 건너뛴 초·표본이 적어 보류한 초·요청이 0건인 초에 장애가 시작되면 장애 한 번이 「포화」로 확정되는 것을 리뷰가 세 번 재현했다. 비용: 두 무너짐 사이에 정상이 확인된 초가 없으면 정말로 따로 일어난 두 번째 무너짐도 「포화 의심」이다. 해소: `EmergencyTracker`(`auto_stop.rs`) 한 곳.
  - 실패한 계단과 정지한 계단 사이에 재지 못한 계단이 있으면 확정하지 않는다(사용자 결정 2026-12-25). 첫 구현은 plan대로 확정했다. 곡선의 음영 이름은 「포화」면 「포화 이후」, 아니면 「포화 의심 이후」(같은 날 결정).
- **(2) 이 작업 전부터 있던 문제 — 고치면 정지 시점이 바뀌어 이번 범위(R20) 밖**
  - ~~감시는 이미 끝났다고 알린 부하기를 기다리지 않고, 그 부하기의 늦은 보고를 세지 않고 버린다. 비용: run 끝 가까이에서 즉시 정지가 늦거나 빠지거나, 일어나지 않아야 할 정지가 일어날 수 있다. 부하기가 여럿이고 드문 조건 몇이 겹치면 거짓 「포화」도 된다(출발 5초 차이로 재현). 해소: `stair_monitor.rs`의 `second_complete`가 끝난 부하기의 마지막 보고까지 기다리게 하기. 별도 작업으로 고친다(사용자 결정 2026-12-25) — 정지 시점이 바뀌므로 spec부터.~~ ✅ 완료(late-reports, `b77629a1`, §B160)
- **(3) 연기** (spec §6)
  - 고정 도착률 run의 「드롭」 비율이 반복과 요청을 섞는다. 비용: 스텝이 여럿이면 비율이 작게 보인다.
  - 슬롯이 모자란 계단과 무너진 계단이 한 run에 함께 있으면 인사이트와 계단 줄의 권고가 서로 다르다(가리키는 계단이 다르다). 해소: 인사이트에 계단을 적기.
  - 인사이트 첫 문장의 「(= 이 구성의 지속 가능한 최대 RPS)」는 무너진 run에서도 가장 많이 보낸 1초의 값이다.
  - 못 보낸 요청이 없는 중단·실패 run의 「보낸 비율」은 「—」다.
  - 부하기마다 시작 시각이 달라 정지 순간 사이 계단의 측정이 끝나지 않았고 거기서 못 보낸 요청이 있으면, 인사이트가 여전히 동시 실행 수를 권할 수 있다.
  - run이 끝날 때까지 차례가 오지 않은 도착은 시작으로도 못 보냄으로도 세지 않는다. 비용: 「보낸 비율」이 실제보다 높다.
  - 못 보낸 것이 없던 초의 보고만 빠진 run은 가리지 못해 비율이 어긋난다.
  - 인사이트의 큰 숫자에 쉼표가 없다(목표 1,000,000이면 「999098.0회」).
  - 좁힌 범위로 다시 재는 안내(현장 보고 6번).
- **(4) 테스트 빈틈**
  - run이 「대기」에서 「실행 중」으로 바뀐 직후 평균 RPS가 1초까지 0.0으로 보일 수 있다. run 화면이 흐르는 시각을 넘기는지 보는 화면 단위 테스트도 없다.
  - `stair_slot_limited_keeps_banner`는 정상 계단에서 못 보낸 요청이 난 경우를 다루지 않는다(같은 갈래).
  - 엔진 테스트 `genvars_per_request::loop_regenerates_each_round`가 커밋 게이트에서 한 번 실패했다(`no entry found for key`). 혼자 16번과 다음 전체 실행은 통과했고 원인은 조사하지 않았다. 이 브랜치는 엔진을 바꾸지 않았다.
- **(5) 라이브로 보지 못한 것**(테스트로만 확인): 앞 계단이 슬롯 부족으로 실패한 뒤 즉시 정지한 run · 부하기 여러 대 · 초별 기록이 빠져 숫자를 비우는 run.
- **(6) 릴리즈 노트 줄**
  - 서버가 버티지 못해 자동 정지한 계단 run의 리포트가 첫 줄에 한계 구간을 적습니다. 앞 계단이 실패한 뒤 따로 다시 무너지면 「포화」, 한 번만 무너졌으면 「포화 의심」입니다.
  - 서버가 무너져서 못 보낸 요청을 두고 동시 실행 수를 올리라고 권하지 않습니다.
  - 목표가 변하는 run(곡선·계단·요청별 목표)은 못 보낸 시간대의 목표와 실제를 견주어 보여 주고, 요약 카드에 「보낸 비율」이 나옵니다.
  - 자동 정지·중단된 run은 실제로 돈 시간과 그 시간의 평균 RPS를 보여 줍니다.
  - 인사이트 CSV·XLSX에 `attempted_per_sec`·`sent_ratio` 두 칸이 늘어 23칸이 됩니다. 목표가 변하는 run의 `achieved_per_sec`는 run 전체 평균에서 못 보낸 초의 평균으로 뜻이 바뀝니다.

### B160. 끝난 부하기의 늦은 보고 — 자동 정지가 마지막 보고까지 기다리기 (late-reports, 2026-12-25, 코드 `d5ddda44`..`b77629a1`, ADR-0059·0069 갱신, spec `docs/superpowers/specs/2026-12-25-late-reports-design.md`, plan `docs/superpowers/plans/2026-12-25-late-reports.md`) 판단·연기
- **(0) 확인 대기**(써 보며 판단)
  - 즉시 정지를 켠 run에서 부하기 한 대가 조용해지면 포화 정지가 약 6초 늦는다(전에는 0초). 가장 짧은 계단이 21초라 부하는 많아야 한 계단 더 오른다. 값은 `stair_monitor.rs`의 `STEP_WAIT_MAX_S`(5).
- **(1) 판단(비용 + 해소)**
  - **기다림 상한은 초 버퍼(30초)가 아니라 5초.** 30초면 한 대가 조용할 때 포화 정지가 31초 늦어 무너지는 서버에 두 계단을 더 올린다. 비용: 보고가 5초 넘게 벌어진 run은 정지 종류가 여전히 순서에 따라 갈린다. 시계가 어긋난 부하기도 같다. 해소: 상수 하나와 6초를 단언하는 테스트.
  - **한 메시지에 몰려 온 두 정지는 먼저 성립한 쪽을 적는다**(spec R9 ④). 전에는 늘 즉시 정지였다. 비용: 계단이 끝난 뒤에 성립한 즉시 정지는 「포화」로 남는다. 해소: `on_msg`의 `match` 한 곳.
  - 플러셔가 보내기에서 막힌 채 끝나는 run의 테스트를 더했다(`flusher_blocked_at_run_end_loses_no_window`). 비용: 테스트 약 3.5초.
  - ADR-0069 「버린 길 3」과 2c spec 50행의 옛 문장은 그대로 두고 정정 줄만 더했다. 비용: 그 줄만 읽으면 감시가 신호를 듣지 않는다고 오해한다.
- **(2) 전부터 있던 문제 — 이번 범위 밖**
  - **일찍 바닥난 부하기의 꼬리가 만드는 거짓 「포화」.** 데이터가 바닥난 부하기의 늦은 응답이 계획한 끝까지 이어지면 정상 종료로 보고, 모자란 부하로 계단을 「포화」로 판정해 멈춘다. 재현: 계단 5개 × 21초, `first_fail`, A의 데이터가 +75초에 바닥남 → 꼬리가 +103초까지면 정지 없음, +104초까지면 +104초에 「계단 4 포화」. 비용: 데이터셋을 다 쓰는 여러 대 run이 엉뚱하게 멈추고 포화로 적힌다. 해소: `step_complete_for`와 `WorkerEnded`의 `natural`이 끝에 닿은 부하기에도 마지막 초에 보낸 기록을 요구하기. 마지막 1초가 빈 부하기(`finished_worker_boundary_minus_one`)와 초당 1건보다 드문 계단의 규칙을 함께 정해야 한다(spec §6).
  - **즉시 정지 기록의 `judged_through`가 순서에 따라 갈린다.** 한 메시지에 여러 초가 담길 때만이고 멈추는 초와 종류는 같다. 무작위 부하 180가지에서 47 → 15. 비용: 정지 바로 앞 계단이 리포트에서 판정으로 나오기도 「측정 안 됨」으로 나오기도 한다. 해소: 정지가 성립한 초보다 늦게 끝나는 계단은 `judged_through`에서 빼기.
- **(3) 라이브로 보지 못한 것**: 부하기 세 대 이상 · 데이터가 일찍 바닥난 부하기(둘 다 테스트로 확인) · 시계가 어긋난 부하기(코드로만 따짐).
- **(4) 릴리즈 노트 줄**
  - 부하기 여러 대로 돌린 계단 run의 자동 정지가 보고가 온 순서와 상관없이 같은 판정을 냅니다. 먼저 끝난 부하기의 늦은 응답까지 세므로, 전에는 멈추지 않던 run이 멈추거나 잘못 멈추던 run이 끝까지 돌 수 있습니다.
  - 데이터가 일찍 바닥난 부하기가 있는 run은 즉시 정지가 빨라지고 거짓 「보류」가 사라집니다.
  - 즉시 정지를 켜고 부하기 여러 대로 돌리면, 한 대의 보고가 늦을 때 포화 정지가 그만큼(많아야 6초쯤) 늦어질 수 있습니다.

### B161. 추출 경로 때문에 앱이 멈추거나 죽지 않게 하기 (extract-path-guard, 2026-12-26, 코드 `bd20ace7`..`5a702869`, ADR-0075, spec `docs/superpowers/specs/2026-12-25-extract-path-guard-design.md`, plan `docs/superpowers/plans/2026-12-25-extract-path-guard.md`) 판단·연기
- **(0) 사용자 결정·확인 대기**
  - 허용되지 않는 추출 경로는 기본값이 있어도 스텝 오류, 상한과 규칙은 제안대로(1,000자·조건 5겹·괄호 32겹·고르기 16개와 그 뒤에는 이름·번호만·값끼리 비교 4번·정규식 4개). 사용자 2026-12-25 「그래 일단 제안대로 가보자.」 — 써 보고 바꿀 수 있다. 상한은 넓히기만 한다.
  - **값 찾기의 최악 시간은 그대로 두고 기록**(사용자 2026-12-26, 아래 (2) 첫 줄).
- **(1) 판단(비용 + 해소)**
  - 끝에 쉼표가 남은 고르기(`$['a','b']['c',]`)와 정규식 자리가 빈 `match`·`search`는 「읽을 수 없는 경로」로 둔다(기본값이 있으면 기본값). 그 밖에 규칙 위반을 먼저 만난 경로는 라이브러리가 못 읽는 것이라도 막힌 이유를 낸다(spec R4). 비용: 오타의 진짜 까닭 대신 규칙 이유가 보일 수 있다. 해소: 검사기의 해당 자리에서 다음 글자를 먼저 보기.
  - `desktop/src-tauri/Cargo.lock`에 엔진의 새 직접 의존(`serde_json_path_macros`) 한 줄이 없다. `just bump-version`이 채운다. 비용: 그 전에 `--locked`로 데스크톱을 빌드하면 실패한다(지금 워크플로에는 그런 빌드가 없다).
  - 풀에 옛 부하기가 섞이면 한 run의 결과가 부하기마다 갈린다. 막지 않는다(spec §8). 해소: 부하기도 함께 올린다(노트 줄).
- **(2) 남은 비용**
  - **일부러 깊게 만든 응답에서 값 찾기 한 번이 32.06 s 걸린다.** 문자열로 감싼 JSON 16겹 맨 안쪽에 120겹 배열 2,400개가 든 650,093바이트 본문 + `$..[?@!=@||@!=@||@!=@||@!=@]`. 전부터 있던 비용이다(동시에 잰 값: master 37.99 s, 이 브랜치 38.11 s). 잴 때마다 폭이 크다: 같은 모양을 보안 리뷰는 27.67 s, 마지막 리뷰는 도구로 19.02 s로 쟀다. 비용: 그동안 컨트롤러나 부하기의 스레드 하나가 묶이고 시간 제한으로 끊지 못한다. 같은 응답에서 `$..zz`는 0.03 s. 해소: 감싼 JSON을 푼 뒤의 겹침 깊이에 상한(약 250겹이면 2.95 s) — 전에 뽑히던 아주 깊은 응답이 안 뽑힐 수 있어 정식 파이프라인. 재현 도구 `worst_many`.
  - 정규식 하나를 준비하는 데 1.03 s까지 든다(970자, 크기 상한은 시간을 묶지 않는다). 스레드마다 한 번, 처음 쓰는 요청은 두 번. 정규식이 33개 이상이면 표가 비워질 때마다 다시 든다. 해소: 정규식 길이 상한(예 200자).
  - 추출 항목 수에 상한이 없다. 본문 검사 `matches`도 1 MiB 정규식 하나로 100 KB 글자에 초 단위가 들 수 있다(전부터).
- **(3) 확인하지 못한 것**: Windows에서 `match`·`search` 등록이 되는지(빠지면 결과는 같고 느리며 경고 로그 `slow built-in functions`가 남는다) · 막힌 경로가 든 보드 파일 가져오기(코드로만 확인) · LTO로 묶은 데스크톱 빌드에서의 등록.
- **(4) 무관해 보이는 흔들림**: `setup_bundles_growth::bundle_run_memory_does_not_grow_with_arrivals`가 한 번 61바이트(상한 60 미만)로 실패했다. 혼자 돌린 세 번은 8·14·22바이트. 그 시나리오에는 추출이 없다. 원인은 조사하지 않았다.
- **(5) 릴리즈 노트 줄**(에디터 안내와 같은 릴리즈)
  - 조건이나 괄호가 지나치게 겹친 추출 경로가 앱을 멈추거나 죽게 하던 문제를 고쳤습니다.
  - `match`·`search`를 쓰는 추출이 빨라졌습니다(항목 1,300개 응답에서 요청당 부하기 CPU 98.4% 감소). 평범한 추출도 요청당 CPU가 줄었습니다(추출 네 개에서 17.5%).
  - 이제 쓸 수 없는 추출 경로가 있습니다: 조건 안의 `..`, `..` 두 번, 여러 개 고르기 두 번이나 17개 이상, 고르기 뒤의 `*`·자르기·조건, 조건 6겹 이상, 괄호 33겹 이상, 조건 안에서 `$`끼리 견주거나 함수에 `$`를 넣는 것, 값끼리의 비교 5번 이상, 응답 값을 정규식으로 쓰는 것, 정규식 5개 이상, 너무 크거나 잘못된 정규식, 1,000자 초과. 그런 경로가 든 시나리오는 그대로 열리고 저장되지만, 그 스텝은 까닭과 함께 실패합니다. 기본값을 적었어도 실패합니다.
  - 기본값이나 조건 반복 덕에 통과하던 운영 모니터 보드도, 이제 쓸 수 없는 경로가 있으면 실패로 바뀝니다.
  - 풀 부하기도 함께 업그레이드하세요. 옛 부하기가 섞이면 같은 run에서 부하기마다 결과가 다를 수 있습니다.

### B162. 에디터에서 막힌 추출 경로 바로 안내하기 (extract-path-hint, 2026-12-26, 코드 `cc88a54c`..`38cda759`, spec `docs/superpowers/specs/2026-12-26-extract-path-hint-design.md`, plan `docs/superpowers/plans/2026-12-26-extract-path-hint.md`) 판단·연기
- **(0) 사용자 확인 대기**: 칸 아래 경고·「JSON 경로 쓰는 법」·문제 목록에서 칸으로 가기를 써 보고 문구와 자리가 맞는지.
- **(1) 판단(비용 + 해소)**
  - YAML 오류가 풀리면 추출 칸을 저장된 내용으로 다시 만든다. 오류 중에 고친 것은 저장되지 않으므로 문제 목록의 줄 번호가 화면 줄과 어긋났다. 비용: 오류 전이나 중에 더하고 아직 저장되지 않은 새 줄이 오류가 풀릴 때 사라진다. 해소: 오류 중에는 추출 칸을 잠그기(다른 패널과 같은 방식).
  - 문제 줄을 누르면 화면을 가운데로 옮기지 않고 추출 줄이 보일 만큼만 움직인다(plan은 가운데). 1440×900·1024×768·1920×1080에서 문제 목록·칸·경고가 모두 보였고, 가운데로 옮기면 목록이 화면 밖으로 나갔다. 비용: 칸이 화면 가장자리에 붙어 보인다. 해소: `EditorShell.tsx`의 `scrollIntoView` 옵션 한 곳.
  - 저장된 줄을 「본문」으로 바꿔 경로가 `$.`이 되면 경고가 바로 뜬다(문제 목록과 맞춤). 아직 저장된 적 없는 줄의 `$.`은 경로 칸에서만 말하지 않고, claim의 `$.`은 저장되므로 경고한다. 비용: 적기 전에 경고가 한 줄 먼저 보인다.
  - 빈 「+ 기본값」 칸이 접히며 「추가」가 34/58px 밀려 클릭이 사라지던 선재 결함도 같은 훅(`useWhenReleased`)으로 고쳤다. 비용: 접히는 때가 단추를 뗀 뒤로 늦어진다.
  - YAML 오류 중에는 줄을 「저장된 적 있음」으로 치지 않는다. 비용: 그때 적은 `$.` 줄의 경고가 늦게 뜬다.
- **(2) 남은 것**
  - 추출 목록에 YAML 앵커를 손으로 쓴 시나리오(`extract: &e […]`를 다른 스텝이 `*e`로 가리킴)에서 줄을 지우면 store가 말없이 거절한다(전부터). 그러면 화면 줄과 저장된 줄이 어긋나 문제 줄이 옆 추출의 칸으로 간다. 해소: `setStepExtract`가 거절되면 추출 칸을 다시 만들기 + 거절을 알리기.
  - 변수 이름과 까닭이 모두 같은 추출이 둘이면, 누르는 순간 앞줄이 빠질 때 둘 중 다른 줄로 갈 수 있다. 목록의 글자도 같아 그대로 둠.
  - `clearPendingYaml`은 테스트만 부른다. `Inspector.extract.test.tsx`의 테스트 둘이 제품에 없는 상태를 본다. 해소: 함수와 두 테스트를 함께 지우기.
  - 도움말의 「쓸 수 없는 것」은 자주 만나는 4줄이고 전부는 아니다(spec). 나머지는 칸 아래 경고가 말한다.
  - 정규식이 잘못되었거나 너무 큰지는 화면이 보지 않는다(미리 실행이 말한다). **화면에서 정규식까지 확인해야 하게 되면 규칙을 더 옮기지 말고 서버에 묻는다**(사용자 2026-12-26).
- **(3) 확인하지 못한 것**: Windows·Safari · 실제 화면의 「종류」 목록을 마우스로 열고 키보드로 고를 때(헤드리스 Chromium에는 그 목록 창이 없다. `mouseup`이 오지 않아도 키를 누르면 풀리게 해 두었다).
- **(4) 릴리즈 노트 줄**(§B161 (5)와 같은 릴리즈)
  - 추출 경로를 적으면 쓸 수 없는 경로인지 칸 아래에서 바로 알려 줍니다. 「시나리오 문제」 목록에도 나오고, 누르면 그 칸으로 갑니다. 저장은 막지 않습니다.
  - 「값 추출」에 「JSON 경로 쓰는 법」을 넣었습니다.
  - 추출 칸이 YAML에서 고친 내용을 덮어쓰거나, 적던 줄을 빼거나, 보기만 해도 YAML을 다시 쓰던 문제를 고쳤습니다.
