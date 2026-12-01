# 응답 시간 기준 조각 B — 비교 안내·내보내기·인쇄 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 기준이 다른 run을 비교할 때 안내가 보이고, 내보내기(CSV·XLSX)와 인쇄 보고서(단독·비교)에 그 run의 응답 시간 기준 이름이 적힌다.

**Architecture:** 서버는 내보내기용 리포트에 기준 이름만 붙이는 가벼운 길(`BasisBlock::NameOnly`)을 더하고, `export.rs`의 일곱 내보내기가 `latency_basis` 블록이 있을 때만 한 행(또는 한 열·한 블록)을 더한다. 화면은 순수 함수 하나(`latencyBasisNotice`)와 안내 컴포넌트 하나, `ko.ts` 글, 인쇄 머리의 글자 줄 하나와 비교 인쇄 조건 표의 행 하나다. 새 그림·새 API·새 DB 칸은 없다.

**Tech Stack:** Rust(axum·rust_xlsxwriter·csv), TypeScript/React(vitest·RTL).

**Spec:** `docs/superpowers/specs/2026-11-30-body-timing-design.md` — R20·R22(2026-12-01 정정 포함), US4. 목업(시각 기준) `docs/superpowers/mockups/2026-11-30-body-timing.html` ④(비교 화면)와 `docs/superpowers/mockups/2026-12-01-body-timing-print.html`(인쇄 — 사용자가 2026-12-01에 ①은 「안 가」, ②는 「그린 대로」를 골랐다. 다시 묻지 않는다). 앞 조각의 기록: `docs/roadmap.md` §B109·§B110.

## Global Constraints

- 낱말: 「응답 시간 기준」·「헤더까지」·「본문 다 받을 때까지」(좁은 자리 「본문까지」). 합격선 뜻은 「응답 시간 판정 기준」. 「집계 기준」(유지/전체 구간)과 섞지 않는다(R21).
- 화면·인쇄 글은 `ui/src/i18n/ko.ts`를 거친다. 인쇄에 찍히는 글은 보고서 문체(working-rules §8).
- `latency_basis` 블록이 없는 run(옛 run)의 CSV·XLSX·비교 내보내기는 바이트가 같다 — `crates/controller/tests/old_run_bytes_test.rs`의 고정 파일을 다시 만들지 않는다(갱신 방식으로 덮어쓰기 금지). 인쇄 글자는 이 약속 밖이다(spec R22 정정).
- 내보내기의 기준 값은 와이어 글자 `header` | `body`(다른 내보내기 값 `steady`·`whole`·`passed`와 같은 층). 화면·인쇄는 한국어 이름.
- 결함을 변호하는 주석을 쓰지 않는다(working-rules §7). 새 주석은 사실(무엇을 왜)만.
- `ui/src`를 건드리는 task는 테스트 파일을 먼저 고친다(`tdd-guard`). 커밋 전 `pnpm lint && pnpm test && pnpm build`. cargo를 건드리는 task는 커밋 게이트(수 분)를 한 번의 foreground 호출로.
- 워크트리: 모든 명령은 `/Users/sgj/develop/handicap/.claude/worktrees/body-timing`에서. `git checkout`·`switch`·`stash` 금지.

## 이 plan이 정한 것 (spec에 없던 판단 — 마무리 때 roadmap §B에 옮긴다)

| # | 정한 것 | 까닭 | 틀리면 |
|---|---|---|---|
| P1 | CSV 넷(`report.csv`·`report-stairs.csv`·`report-insights.csv`·`compare-insights.csv`)은 맨 끝에 빈 줄 + 기준 블록 | 첫 표의 열을 읽는 기존 소비자를 깨지 않는다. 준비 구간 블록이 같은 「빈 줄 뒤 블록」 모양이다. 응답 시간이 실리는 내보내기 일곱 모두에 적어 한 경로만 빠지지 않게 한다(working-rules §2) | 블록 위치만 옮긴다(`export.rs` 한 곳씩) |
| P3 | 비교에 블록 없는 run이 섞이면 그 run은 `header`로 적는다(행·열·블록은 한 run이라도 블록이 있을 때만 생김) | 옛 run = 헤더까지(spec C2). `basis` 행의 `whole` 채움과 같은 규칙 | — |
| P4 | 비교 화면 안내 글: run이 둘이면 목업 글 그대로(「기준 run은 …, 비교 run은 …」), 셋 이상이면 「아래 run마다 적힌 기준을 확인하세요」. 그 아래에 목업처럼 run마다 `이름 · [기준 배지]` 줄 | 목업 ④는 두 run만 그렸고 비교는 50개까지 고른다(`MAX_COMPARE_RUNS`) | 사용자 확인 대기로 §B에 |
| P5 | 비교 화면 안내 색은 목업 `.callout`(amber) = `Callout variant="warn"` | 목업이 시각 기준(working-rules §4). 이웃 안내 셋은 `info`(indigo)라 이 줄만 색이 다르다 | 사용자 확인 대기로 §B에 |
| P6 | 단독 인쇄는 머리(`ReportHeader`)의 전체 폭 줄에 「응답 시간 기준 · 이름」을 늘 찍는다(옛 run은 「헤더까지」). 「측정 조건」 표에는 넣지 않는다 | 머리는 전체판·요약판 모두에 나온다(요약판에는 「측정 조건」이 없다). 한 곳에만 적는다. spec R18(리포트 표지)과 같은 규칙 | 사용자가 목업에서 고름(2026-12-01) — 머리 높이가 한 줄 늘어나고, 라벨 폭을 15mm → 21mm로 넓혀 기존 「집계 기준」·「참고」 줄의 값 시작 x가 6mm 오른쪽으로 옮겨지는 것까지 목업에 그렸다 |
| P7 | 비교 인쇄: 조건 대조 표 맨 끝에 「응답 시간 기준」 행을 늘 찍고, 다르면 「다름」 표시 + 다른 조건 이름 목록 맨 앞에 넣고 + 안내 한 줄. 그 결과 기준이 다르면 머리 판정 옆 「※ 참고」와 요약 줄의 조건 이름에도 「응답 시간 기준」이 든다 | 기준이 다르면 응답 시간 비교가 공정하지 않다 — 판정 규칙이 다를 때와 같은 대우 | 사용자가 목업에서 고름(2026-12-01) |
| P8 | 인쇄 목업 = `docs/superpowers/mockups/2026-12-01-body-timing-print.html`. P6은 그 ①「안 가」, P7은 ②(사용자가 고름, 2026-12-01) | 처음에는 목업 없이 가려 했으나 사용자가 목업을 먼저 보자고 했다 | — |
| P9 | 단일 run 내보내기 처리기 넷도 `NameOnly`로 리포트를 만든다 | 내보내기는 기준 이름만 쓴다 — 스텝별 두 기준 통계를 위해 창 행을 한 번 더 읽지 않는다(working-rules §10) | 처리기의 인자 하나 |

연기(§B에 적는다): 기준이 다른 두 측정의 비교 인쇄 「응답 속도 구간」 표는 헤더까지 분포와 본문까지 분포를 견준다 — 그 표의 ▲ 안내(`speed.warn`)는 구간 경계가 다를 때만 뜨고, 이번에는 조건 대조 표의 행과 안내 줄(P7)로만 알린다. 운영 모니터·TUI의 「응답 시간 기준 스텝」(어느 스텝의 응답 시간을 볼지 고르는 설정)은 같은 낱말을 다른 뜻으로 쓴다 — 이번에 바꾸지 않는다.

## Review Focus

1. **옛 run 둘만 비교해 내보낼 때** 새 행·열·블록이 생기지 않아야 한다(고정 파일 그대로) — Task 2 Step 5.
2. **기준을 적지 않고 새 부하기로 돈 run**(블록은 있고 `selected`는 `header`)이 내보내기에서 `header`로 찍혀야 한다 — Task 1 테스트 (c).
3. **옛 run과 「헤더까지」를 적어 돈 새 run의 비교 인쇄**에서 「그 밖의 설정: 다름」이 생기지 않아야 한다(프로필에 `latency_basis` 키가 한쪽에만 있다) — Task 6 테스트 (e).
4. **run 셋 이상을 비교하는데 하나만 기준이 다를 때** 안내가 run을 모두 늘어놓아야 한다 — Task 4 테스트 (c).
5. **인쇄 머리가 한 줄 늘어** 첫 쪽·요약판이 넘치지 않아야 한다(유지 구간 run은 머리 줄이 이미 둘이다) — 마무리 라이브 L4.

---

### Task 1: 내보내기용 리포트에 기준 이름 붙이기 (`BasisBlock::NameOnly`)

**Files:**
- Modify: `crates/controller/src/api/runs.rs` — `enum BasisBlock`(`grep -n 'pub enum BasisBlock'`), `build_reports_for_run_with`, `resolve_comparison`, 단일 run 내보내기 처리기 넷(`report_csv`·`report_xlsx`·`report_insights_csv`·`report_stairs_csv`)
- Test: `crates/controller/tests/latency_basis_report_test.rs`

**Interfaces:**
- Produces: `BasisBlock::NameOnly` — `build_reports_for_run_with(.., BasisBlock::NameOnly)`가 돌려주는 리포트는 `latency_basis`가 `Attach`와 같은 조건으로 `Some`/`None`이고, `Some`이면 `selected`는 `Attach`와 같으며 `steps`는 늘 `None`이다. 나머지 필드는 `Skip`과 같다.
- `resolve_comparison`과 단일 run 내보내기 처리기 넷이 `NameOnly`로 리포트를 만든다 → Task 2의 내보내기가 `r.latency_basis`를 읽는다. `/report` JSON 처리기는 `Attach` 그대로.
- `Skip`은 그대로 남는다(`grpc/coordinator.rs`의 판정 저장이 쓴다).

- [ ] **Step 1: 실패하는 테스트 쓰기** — `latency_basis_report_test.rs` 끝에 `name_only_block_has_selected_without_steps`. 이 파일의 `seed`·`Seed`·`BodyRows`를 쓴다.

```rust
#[tokio::test]
async fn name_only_block_has_selected_without_steps() {
    use handicap_controller::api::runs::{BasisBlock, build_reports_for_run_with};
    use handicap_controller::latency_basis::LatencyBasis;
    let db = store::connect("sqlite::memory:").await.unwrap();
    // (a) 본문까지 run  (b) 헤더까지를 적은 run  (c) 기준을 적지 않았지만 본문까지 행이 있는 run
    // (d) 옛 run: 기준 없음 + 본문까지 행 없음
    let cases = [
        (Seed { steady: true, ..Seed::new(Some("body")) }, Some(LatencyBasis::Body)),
        (Seed { body: BodyRows::None, ..Seed::new(Some("header")) }, Some(LatencyBasis::Header)),
        (Seed::new(None), Some(LatencyBasis::Header)),
        (Seed { body: BodyRows::None, ..Seed::new(None) }, None),
    ];
    for (s, want) in cases {
        let id = seed(&db, s).await;
        let (named, named_other) =
            build_reports_for_run_with(&db, &id, None, None, BasisBlock::NameOnly).await.unwrap();
        let (skipped, _) =
            build_reports_for_run_with(&db, &id, None, None, BasisBlock::Skip).await.unwrap();
        for r in std::iter::once(&named).chain(named_other.as_ref()) {
            assert_eq!(r.latency_basis.as_ref().map(|b| b.selected), want, "{id}");
            assert!(r.latency_basis.as_ref().is_none_or(|b| b.steps.is_none()), "{id}");
        }
        // 블록 말고는 Skip과 같다
        let mut a = serde_json::to_value(&named).unwrap();
        a.as_object_mut().unwrap().remove("latency_basis");
        assert_eq!(a, serde_json::to_value(&skipped).unwrap(), "{id}");
    }
}
```

(a)는 `steady: true`라 둘째 리포트도 블록을 가져야 한다 — 위 `chain`이 그것을 본다.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller --test latency_basis_report_test name_only` → 컴파일 오류(`NameOnly` 없음).

- [ ] **Step 3: 구현** — `BasisBlock`에 `NameOnly` 가지(문서 주석: 「기준 이름만 붙인다 — 스텝별 통계를 위한 창 읽기는 하지 않는다」). `build_reports_for_run_with`의 `match`에 가지를 더한다. 「블록을 붙이는가」의 조건(`profile.latency_basis.is_none() && body_coverage == BodyCoverage::None`이면 붙이지 않는다)은 `attach_latency_basis`와 `NameOnly`가 함께 쓰는 한 곳에만 둔다. `NameOnly` 길은 `profile.latency_basis`가 `Some`이면 `body_coverage`를 부르지 않는다(행 수를 세는 조회를 아낀다). `attach_latency_basis`는 `Full` 여부가 필요하므로 지금처럼 `body_coverage`를 늘 부른다. `resolve_comparison`의 `BasisBlock::Skip`과 단일 run 내보내기 처리기 넷의 리포트 만들기를 `NameOnly`로 바꾼다(`report_xlsx`는 두 리포트를 받는 `build_reports_for_run_with`).

- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-controller --test latency_basis_report_test`와 `--test old_run_bytes_test`, `--test export_routes_test` 통과(기존 `skipping_the_block_changes_only_the_block` 포함).

- [ ] **Step 5: 되돌려 확인** — `NameOnly` 가지를 `Skip`과 같은 동작으로 잠깐 바꿔 Step 1 테스트가 실패하는지 보고 원복한다. 결과를 보고서에 적는다.

- [ ] **Step 6: 커밋** — `feat(controller): 내보내기용 리포트에 응답 시간 기준 이름만 붙이는 길`

---

### Task 2: 내보내기 일곱 곳에 기준 + 파일 이름 고정

**Files:**
- Modify: `crates/controller/src/export.rs` — `report_to_csv`, `report_to_xlsx`, `report_to_stairs_csv`, `report_to_insights_csv`, `comparison_to_csv`, `comparison_to_xlsx`, `comparison_to_insights_csv`(자리는 `grep -n '^pub fn' crates/controller/src/export.rs`)
- Test: `crates/controller/src/export.rs`의 `mod tests`(픽스처: `report_with_steps`, 준비 구간 `report_with_setup`, 계단 `saturated_sample` — `grep -n 'fn report_with_steps\|fn report_with_setup\|fn saturated_sample' crates/controller/src/export.rs`), `crates/controller/tests/old_run_bytes_test.rs`, `crates/controller/tests/latency_basis_report_test.rs`

**Interfaces:**
- Consumes: Task 1 — 내보내기 처리기가 넘기는 리포트의 `latency_basis`.
- Produces(와이어 — 그대로 지킨다):

| 내보내기 | 블록이 있을 때 더해지는 것 | 블록이 없을 때 |
|---|---|---|
| `report.csv` | 파일 맨 끝(준비 구간 블록이 있으면 그 뒤)에 `\n` + `latency_basis,<값>\n` | 변화 없음 |
| `report-stairs.csv` | 파일 맨 끝에 `\n` + `latency_basis,<값>\n` | 변화 없음 |
| `report-insights.csv` | 파일 맨 끝에 `\n` + `latency_basis,<값>\n` | 변화 없음 |
| `report.xlsx` `Summary` 시트 | `latency_sample` 행 바로 다음 행: A칸 `latency_basis`, B칸 `<값>` | 변화 없음 |
| `compare.csv` | 맨 끝 행(`basis` 행이 있으면 그 뒤): `latency_basis`, run마다 `<값>`, 그 뒤 변화율 칸은 빈 칸 `(run 수 − 1)`개 | 모든 run에 블록이 없으면 변화 없음 |
| `compare.xlsx` `Runs` 시트 | `latency_sample` 열 바로 오른쪽 열: 머리 `latency_basis`, run마다 `<값>` | 모든 run에 블록이 없으면 변화 없음 |
| `compare-insights.csv` | 파일 맨 끝에 `\n` + `run_id,latency_basis\n` + run마다(고른 순서) `<run id>,<값>\n` | 모든 run에 블록이 없으면 변화 없음 |

`<값>` = `header` | `body`. 비교에서 블록 없는 run은 `header`(P3). `Other basis` 시트·`Stairs` 시트·`Insights` 시트는 건드리지 않는다(같은 통합 문서의 `Summary`·`Runs`에 기준이 있다).

- [ ] **Step 1: 실패하는 테스트 쓰기** — `export.rs` `mod tests`에 아래. 블록 있는 픽스처는 기존 픽스처에 `latency_basis: Some(LatencyBasisBlock { selected, steps: None })`를 얹어 만든다(테스트 모듈에 도우미 `with_basis(r: ReportJson, b: LatencyBasis) -> ReportJson` 하나). 테스트 이름은 모두 `latency_basis`를 포함한다(Step 2·4의 이름 필터가 고른다). XLSX는 이 모듈의 기존 calamine 읽기 방식을 쓴다(`xlsx_summary_has_latency_sample_last_row`·`compare_xlsx_runs_has_latency_sample_last_column` 참고).

```rust
#[test]
fn latency_basis_csv_block_is_last() {
    let plain = report_with_steps(vec![]);
    let base = String::from_utf8(report_to_csv(&plain)).unwrap();
    let got = String::from_utf8(report_to_csv(&with_basis(plain, LatencyBasis::Body))).unwrap();
    assert_eq!(got, format!("{base}\nlatency_basis,body\n"));
}

#[test]
fn latency_basis_csv_block_follows_setup_block() {
    let plain = report_with_setup();
    let base = String::from_utf8(report_to_csv(&plain)).unwrap();
    let got = String::from_utf8(report_to_csv(&with_basis(plain, LatencyBasis::Header))).unwrap();
    assert_eq!(got, format!("{base}\nlatency_basis,header\n"));
}

#[test]
fn latency_basis_stairs_and_insights_csv_blocks_are_last() {
    // 계단 리포트(saturated_sample로 만든 것): 블록 없는 report_to_stairs_csv 출력 + "\nlatency_basis,body\n"
    // 인사이트가 하나 이상 있는 리포트: 블록 없는 report_to_insights_csv 출력 + "\nlatency_basis,body\n"
    // 인사이트가 없는 리포트(머리 줄만 있는 CSV)에도 같은 블록이 붙는다
}

#[test]
fn latency_basis_xlsx_summary_row_follows_latency_sample() {
    // Summary 시트에서 A칸이 "latency_sample"인 행 r →
    // 블록 있음: (r+1, 0) == "latency_basis", (r+1, 1) == "body", (r+2, 0)은 비어 있음(None | Data::Empty)
    // 블록 없음: (r+1, 0)이 비어 있음
}

#[test]
fn latency_basis_comparison_exports() {
    // reports = [블록 없음(run id "A"), Body("B"), Header("C")], baseline 0
    // compare.csv: 마지막 줄 == "latency_basis,header,body,header,,"
    // compare.xlsx Runs: 머리 행에서 "latency_sample" 열 c → (0, c+1) == "latency_basis",
    //                    (1, c+1) == "header", (2, c+1) == "body", (3, c+1) == "header"
    // compare-insights.csv: 끝이 "\nrun_id,latency_basis\nA,header\nB,body\nC,header\n"
    // reports 셋 모두 블록 없음: 두 CSV 어디에도 "latency_basis" 글자가 없고, XLSX는 Runs 머리의 (0, c+1)이 비어 있음
}

#[test]
fn latency_basis_comparison_row_follows_steady_basis_row() {
    // reports 가운데 하나가 유지 구간 리포트(`basis: Some(..)` — 이 모듈의 기존 basis 픽스처)이고 하나가 Body 블록:
    // compare.csv 끝 두 줄이 차례로 "basis,…"로 시작하는 줄, "latency_basis,…"로 시작하는 줄
    // compare.xlsx Runs 머리: "basis" 열, 그 오른쪽 "latency_sample", 그 오른쪽 "latency_basis"
}
```

`latency_basis_report_test.rs`에 경로 테스트 둘(처리기 배선이 응답까지 닿는지):

```rust
#[tokio::test]
async fn latency_basis_in_compare_csv_route() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let old = seed(&db, Seed { body: BodyRows::None, ..Seed::new(None) }).await;
    let body = seed(&db, Seed::new(Some("body"))).await;
    let csv = String::from_utf8(
        get_bytes(&db, &format!("/api/scenarios/S-lb/runs/compare.csv?run_ids={old},{body}&baseline={old}")).await,
    ).unwrap();
    assert_eq!(csv.lines().last(), Some("latency_basis,header,body,"));
}

#[tokio::test]
async fn latency_basis_in_single_csv_route() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let body = seed(&db, Seed::new(Some("body"))).await;
    let old = seed(&db, Seed { body: BodyRows::None, ..Seed::new(None) }).await;
    let get = |id: String| { let db = db.clone(); async move {
        String::from_utf8(get_bytes(&db, &format!("/api/runs/{id}/report.csv")).await).unwrap()
    }};
    assert!(get(body).await.ends_with("\nlatency_basis,body\n"));
    assert!(!get(old).await.contains("latency_basis"));
}
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller latency_basis` → 새 테스트 여덟이 실패(구현만 없음).

- [ ] **Step 3: 구현** — `export.rs`에 `fn latency_basis_label(r: &ReportJson) -> Option<&'static str>`(`Header` → `"header"`, `Body` → `"body"`, 블록 없음 → `None`) 하나를 두고 일곱 곳이 쓴다. CSV 끝 블록은 준비 구간 블록처럼 `out.push(b'\n')` 뒤 새 `csv::Writer`로 쓴다(`csv` 크레이트는 한 writer 안에서 칸 수가 다른 레코드를 거부한다) — 네 CSV가 함께 쓰는 작은 함수 하나로. `report_to_csv`는 준비 구간이 없을 때 일찍 돌아가는 길(`let Some(s) = &report.setup else { return out; }`)이 있다 — 두 길 모두 끝에 기준 블록이 붙어야 한다. `compare-insights.csv` 끝 블록의 run id는 그 파일 본문 행이 run id를 쓰는 방식과 같게 쓴다. XLSX 글자 칸은 `put_text`로만 쓴다. `report_to_stairs_csv`의 문서 주석이 파일 구성을 적고 있으면 끝 블록을 더해 고친다.

- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-controller latency_basis` 통과, `cargo nextest run -p handicap-controller export` 통과.

- [ ] **Step 5: 옛 run 고정 파일이 그대로인지 확인** — `cargo nextest run -p handicap-controller --test old_run_bytes_test` 통과(고정 파일을 다시 만들지 않는다). 그 뒤 `git status --porcelain crates/controller/tests`에 고정 파일 변경이 없어야 한다. 실패하면 구현이 옛 run의 출력을 바꾼 것이다 — 고정 파일이 아니라 구현을 고친다.

- [ ] **Step 6: 내보내기 파일 이름 고정(테스트만 — §B109 테스트 공백)** — `old_run_bytes_test.rs`에 `export_file_names_are_pinned`. 이 파일의 `seeded_app`·`RUN_PLAIN`·`RUN_STEADY`와 비교 요청의 `base`·`q`(기존 `old_run_outputs_are_pinned` 안의 것)를 쓰고, 응답 머리 `content-disposition`을 읽는 도우미를 더한다. 기대값(지금 코드에서 나오는 그대로 — `api/runs.rs`의 `export_stem`과 `compare_*` 처리기):

| 요청 | `content-disposition` |
|---|---|
| `/api/runs/{RUN_PLAIN}/report.csv` | `attachment; filename="run-{RUN_PLAIN}-report.csv"` |
| `/api/runs/{RUN_PLAIN}/report.xlsx` | `attachment; filename="run-{RUN_PLAIN}-report.xlsx"` |
| `/api/runs/{RUN_PLAIN}/report-insights.csv` | `attachment; filename="run-{RUN_PLAIN}-insights.csv"` |
| `/api/runs/{RUN_STEADY}/report.csv` | `attachment; filename="run-{RUN_STEADY}-report-steady.csv"` |
| `/api/runs/{RUN_STEADY}/report.csv?basis=whole` | `attachment; filename="run-{RUN_STEADY}-report-whole.csv"` |
| `/api/runs/{RUN_STEADY}/report.xlsx?basis=whole` | `attachment; filename="run-{RUN_STEADY}-report-whole.xlsx"` |
| `/api/runs/{RUN_STEADY}/report-insights.csv?basis=whole` | `attachment; filename="run-{RUN_STEADY}-insights-whole.csv"` |
| 비교 `compare.csv` | `attachment; filename="comparison.csv"` |
| 비교 `compare.xlsx` | `attachment; filename="comparison.xlsx"` |
| 비교 `compare-insights.csv` | `attachment; filename="comparison-insights.csv"` |

이 테스트는 구현 없이 바로 통과해야 한다(지금 동작을 고정하는 것). 통과하지 않으면 멈추고 보고한다(표의 기대값이 틀린 것 — 코드를 바꾸지 않는다). 되돌려 확인: `export_stem`의 `"steady"`를 잠깐 다른 글자로 바꿔 실패를 보고 원복한다.

- [ ] **Step 7: 되돌려 확인(기준)** — `latency_basis_label`이 늘 `None`을 돌려주게 잠깐 바꿔 Step 1의 여덟 테스트가 실패하는지 보고 원복한다.

- [ ] **Step 8: 커밋** — `feat(export): CSV·XLSX·비교 내보내기에 응답 시간 기준, 내보내기 파일 이름 고정 테스트`

---

### Task 3: 합격선 뜻의 「응답 시간 기준」을 「응답 시간 판정 기준」으로

**Files:**
- Modify: `ui/src/i18n/ko.ts` — 자리: `grep -n '응답 시간 기준' ui/src/i18n/ko.ts`(지금 8줄). 고칠 키 다섯: `compare.latencyRuleNotice`, `compare.bothRulesNotice`, 비교 인쇄 속도 구간의 `speed.warn`, 단독 인쇄 속도 구간의 `noteDefault`·`noteDefaultMixed`.
- Modify: `README.md` — 「응답 시간은 통과한 요청 기준」 항목의 끝 문장(`grep -n '응답 시간 기준을 통과시키지' README.md` → 1줄)
- Test: `ui/src/print/__tests__/speedBands.test.ts`, `ui/src/print/compare/__tests__/speedCompare.test.ts`(옛 글자를 적은 테스트는 이 둘뿐 — `grep -rln '응답 시간 기준이 달라\|응답 시간 기준이 없\|응답 시간 기준을 ms' ui/src crates testdata`)

**Interfaces:**
- Produces: 키 이름은 그대로, 값만 바뀐다. 바뀐 뒤의 값(이 글자 그대로):

| 키 | 새 값 |
|---|---|
| `latencyRuleNotice` | `선택한 run 가운데 응답 시간 판정 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 응답 시간 판정 기준을 ms 정수로 내려 비교했습니다(예: 43.9 ms가 「≤ 43 ms」를 통과) — 기준 ±1 ms 안쪽의 판정과 응답 속도 구간 건수를 그대로 견주지 마세요.` |
| `bothRulesNotice` | `선택한 run 가운데 판정 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 상태 코드 검사가 없는 스텝의 4xx·5xx를 오류로 세지 않았고, 응답 시간 판정 기준을 ms 정수로 내려 비교했습니다 — 오류율과 기준 ±1 ms 안쪽의 판정을 그대로 견주지 마세요.` |
| `speed.warn` | `▲ 두 측정의 응답 시간 판정 기준이 달라 구간을 그대로 비교할 수 없습니다.` |
| `noteDefault` | `※ 이 측정에는 응답 시간 판정 기준이 없어 1초·3초로 나눠 보였습니다(판정과 무관).` |
| `noteDefaultMixed` | `※ 응답 시간 판정 기준이 없는 단계와 모든 단계 합계는 1초·3초로 나눠 보였습니다(판정과 무관).` |

README의 그 문장: `요청이 전부 실패한 run은 응답 시간 기준을 통과시키지 않습니다.` → `요청이 전부 실패한 run은 응답 시간 판정 기준을 통과시키지 않습니다.`

- [ ] **Step 1: 테스트 먼저** — 두 테스트 파일에서 옛 글자를 적은 단언을 새 글자로 바꾼다. `ui/src/print/__tests__/stairPrint.test.tsx`의 테스트 이름 하나(`grep -n '응답 시간 기준은' ui/src/print/__tests__/stairPrint.test.tsx`)도 합격선 뜻이라 「응답 시간 판정 기준은」으로 고친다(이름만 — 단언은 그대로). 이어서: 두 테스트 파일의 단언을 고친다(글자를 직접 적은 단언은 그대로 글자로 둔다 — `ko.…` 참조로 바꾸면 자기 참조 단언이 된다). `pnpm test speedBands speedCompare` → 실패 확인.

- [ ] **Step 2: `ko.ts` 다섯 값과 README 한 문장 바꾸기** — 위 그대로.

- [ ] **Step 3: 확인** — `pnpm test speedBands speedCompare` 통과. `grep -n '응답 시간 기준' ui/src/i18n/ko.ts` → 정확히 3줄(다운로드 구간 안내 `…응답 시간 기준이 「헤더까지」인 run은…`, `latencyBasis.title`, `latencyBasis.settingLabel`). `grep -c '응답 시간 판정 기준' ui/src/i18n/ko.ts` → 5. Rust 쪽이 이 글자를 읽는지: `grep -rn '응답 시간 기준이 달라\|응답 시간 기준이 없\|응답 시간 기준을 ms' crates/` → 0줄.

- [ ] **Step 4: 인쇄 스냅샷** — `pnpm test` 전체. `ui/src/print/__tests__/__snapshots__/`가 옛 글자로 실패하면 그 스냅샷만 갱신하고(`pnpm test <파일> -u`), 갱신된 diff가 위 글자 말고는 없는지 `git diff`로 확인한다.

- [ ] **Step 5: 커밋** — `pnpm lint && pnpm test && pnpm build` 뒤 `fix(ui): 합격선을 뜻하던 「응답 시간 기준」을 「응답 시간 판정 기준」으로`

---

### Task 4: 비교 화면 — 응답 시간 기준이 다르면 안내

**Files:**
- Create: `ui/src/compare/latencyBasisNotice.ts`, `ui/src/compare/__tests__/latencyBasisNotice.test.ts`
- Create: `ui/src/components/compare/LatencyBasisNote.tsx`, `ui/src/components/compare/__tests__/LatencyBasisNote.test.tsx`
- Modify: `ui/src/components/report/LatencyBasisBar.tsx`(배지를 `LatencyBasisBadge`로 뽑아 내보낸다 — 모양은 그대로), `ui/src/i18n/ko.ts`(`compare` 묶음, `basisMismatch` 아래), `ui/src/pages/ScenarioComparePage.tsx`(`{notice && …}` 블록 — `grep -n '{notice &&' ui/src/pages/ScenarioComparePage.tsx` → 1줄)
- Test: `ui/src/pages/__tests__/ScenarioComparePage.test.tsx`

**Interfaces:**
- Consumes: `reportLatencyBasis(r)`(`ui/src/api/latencyBasis.ts` — 블록 없으면 `"header"`), `ko.latencyBasis.name`.
- Produces:
  - `ko.compare.latencyBasisPair: (base: string, other: string) => string` = `` `응답 시간 기준이 다릅니다 — 기준 run은 「${base}」, 비교 run은 「${other}」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.` `` (목업 ④의 글)
  - `ko.compare.latencyBasisMany` = `응답 시간 기준이 다릅니다 — 아래 run마다 적힌 기준을 확인하세요. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.`
  - `ko.compare.latencyBasisBaseRun` = `기준 run`, `ko.compare.latencyBasisOtherRun` = `비교 run`
  - `latencyBasisNotice(reports: Array<Pick<Report, "run" | "latency_basis">>, baselineId: string): { text: string; runs: Array<{ id: string; basis: LatencyBasis; baseline: boolean }> } | null` — 모든 run의 기준이 같으면 `null`. 다르면 `runs`는 `reports` 순서 그대로, `text`는 run이 둘이면 `latencyBasisPair(기준 run의 기준 이름, 다른 run의 기준 이름)`(기준 이름 = `ko.latencyBasis.name[…]` — run 이름표가 아니다), 셋 이상이면 `latencyBasisMany`. `baselineId`가 `reports`에 없으면 첫 run을 기준 run으로 본다.
  - `LatencyBasisBadge({ basis }: { basis: LatencyBasis })` — `LatencyBasisBar`가 지금 그리는 배지 `span` 그대로(클래스 `inline-block rounded-full px-2.5 py-px text-xs font-medium` + 본문까지 `bg-accent-50 text-accent-800` / 헤더까지 `bg-slate-100 text-slate-600`). `LatencyBasisBar`의 DOM은 바뀌지 않는다.
  - `LatencyBasisNote({ notice, labels }: { notice: NonNullable<ReturnType<typeof latencyBasisNotice>>; labels: Record<string, string> })` — 목업 ④의 카드 안 두 줄: ① `<Callout variant="warn" role="status">`에 `notice.text` ② 그 아래 줄(목업 `.kv`: `flex flex-wrap gap-x-5 gap-y-1 text-[13px] mt-2.5`)에 run마다 `<span>{기준 run | 비교 run} <b>{labels[id] ?? id}</b> · <LatencyBasisBadge /></span>`. 이름 `b`는 `font-semibold text-slate-900`, 긴 이름이 넘치지 않게 줄 요소에 `min-w-0 [overflow-wrap:anywhere]`(flex 줄에서는 `break-words`가 최소 폭 계산에 들지 않는다 — `components/jennifer/report/tokens.ts`의 `WRAP` 선례). 바깥 묶음은 `mb-4`.
  - Task 6은 `latencyBasisNotice`가 아니라 `reportLatencyBasis`를 직접 쓴다(인쇄 글은 「이전」·「이후」로 따로 짓는다).

- [ ] **Step 1: 실패하는 테스트 쓰기** — 리포트 조각은 `{ run: { id }, latency_basis: { selected } }` 꼴로 짓는다(형 맞추기는 `basisNotice.test.ts`의 방식).

```ts
// latencyBasisNotice.test.ts
// (a) 모두 같음(header 둘, 그중 하나는 블록 없음) → null
// (b) 둘이 다름 — 기준 run "a"(블록 없음), 다른 run "b"(body):
expect(latencyBasisNotice([old, body], "a")).toEqual({
  text: "응답 시간 기준이 다릅니다 — 기준 run은 「헤더까지」, 비교 run은 「본문 다 받을 때까지」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.",
  runs: [
    { id: "a", basis: "header", baseline: true },
    { id: "b", basis: "body", baseline: false },
  ],
});
// (b') 같은 둘에서 기준 run이 "b" → text의 두 이름이 서로 바뀐다(「본문 다 받을 때까지」가 앞), runs의 baseline도 바뀐다
// (c) 셋(b body, c body, d header), 기준 run "c":
expect(latencyBasisNotice([bodyB, bodyC, headerD], "c")).toEqual({
  text: "응답 시간 기준이 다릅니다 — 아래 run마다 적힌 기준을 확인하세요. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.",
  runs: [
    { id: "b", basis: "body", baseline: false },
    { id: "c", basis: "body", baseline: true },
    { id: "d", basis: "header", baseline: false },
  ],
});
// (d) baselineId가 목록에 없음 → 첫 run이 baseline: true

// LatencyBasisNote.test.tsx — (b)의 notice + labels { a: "#AAAAAA" }:
//   role="status" 요소 하나, 글 == (b)의 text, 클래스에 "border-amber-300"
//   "기준 run"과 "#AAAAAA"가 같은 줄 요소 안에, 그 안에 글 "헤더까지"인 배지(클래스 "bg-slate-100")
//   "비교 run"과 "b"(이름표 없음 → id)가 같은 줄 요소 안에, 그 안에 글 "본문 다 받을 때까지"인 배지(클래스 "bg-accent-50")

// ScenarioComparePage.test.tsx
//   ① 집계 기준도 다르고 응답 시간 기준도 다른 두 리포트: 「집계 기준이 다릅니다」 Callout의 다음 형제가
//      「응답 시간 기준이 다릅니다」로 시작하는 role="status"를 품은 묶음이다
//   ② 응답 시간 기준만 다른 두 리포트: 그 안내가 하나 있다
//   ③ 기준이 같은 두 리포트(둘 다 블록 없음): 「응답 시간 기준이 다릅니다」가 없다
```

글자는 위처럼 직접 적는다. 기존 `LatencyBasisBar` 테스트(`ls ui/src/components/report/__tests__ | grep -i LatencyBasisBar`)는 고치지 않고 통과해야 한다.

- [ ] **Step 2: 실패 확인** — `pnpm test latencyBasisNotice LatencyBasisNote ScenarioComparePage`.

- [ ] **Step 3: 구현** — 위 Interfaces 그대로. `ScenarioComparePage.tsx`: `const latencyBasisNote = useMemo(() => latencyBasisNotice(reports, baseline), [reports, baseline])`, `{notice && …}` 블록 바로 아래에 `{latencyBasisNote && <LatencyBasisNote notice={latencyBasisNote} labels={runLabels} />}`. 시각 기준은 목업 ④의 `.callout`·`.kv`·`.badge` CSS다 — 목업 파일을 열어 색·간격·글자 크기를 맞춘다.

- [ ] **Step 4: 통과 확인 + 되돌려 확인** — 세 테스트 묶음과 `pnpm test LatencyBasisBar` 통과. `latencyBasisNotice`가 늘 `null`을 돌려주게 잠깐 바꿔 화면 테스트 ①·②가 실패하는지 보고 원복한다.

- [ ] **Step 5: 커밋** — `pnpm lint && pnpm test && pnpm build` 뒤 `feat(compare): 응답 시간 기준이 다른 run을 비교하면 안내한다`

---

### Task 5: 단독 인쇄 보고서 — 머리에 응답 시간 기준 줄

**Files:**
- Modify: `ui/src/print/buildPrintDoc.ts`(`meta` 형과 `meta`를 짓는 곳 — `grep -n 'basisOther' ui/src/print/buildPrintDoc.ts`), `ui/src/print/components/ReportHeader.tsx`, `ui/src/print/print.css`(`.p-root .p-meta-basis span`의 `min-width`), `ui/src/i18n/ko.ts`(`print.doc` 묶음, `metaBasis` 옆)
- Test: `ui/src/print/__tests__/buildPrintDoc.test.ts`, `ui/src/pages/__tests__/RunPrintPage.basis.test.tsx`(머리 줄을 단언하는 기존 테스트가 여기 있다 — `grep -n 'p-meta-basis' ui/src/pages/__tests__/RunPrintPage.basis.test.tsx`), `ui/src/print/__tests__/ReportHeader.setup.test.tsx`

**Interfaces:**
- Produces:
  - `PrintDoc.meta.latencyBasis: string` — 필수 칸. 값 = `ko.latencyBasis.name[reportLatencyBasis(report)]`(옛 run = 「헤더까지」, P6).
  - `ko.print.doc.metaLatencyBasis` = `응답 시간 기준`
  - 시각 기준: 인쇄 목업 ①「안 가」(그 파일의 CSS는 `print.css`에서 옮긴 값이고, 새 줄의 옅은 남색 바탕은 목업 표시일 뿐 실제에는 없다).
  - `ReportHeader`: `.p-meta` 격자 바로 아래에 `<div className="p-meta-basis">`를 **늘** 그리고, 그 첫 줄이 `<div><span>{D.metaLatencyBasis}</span><div className="p-meta-basis-value">{doc.meta.latencyBasis}</div></div>`다. 지금의 「집계 기준」·「참고」 줄(`doc.meta.basis`가 있을 때)은 같은 `.p-meta-basis` 묶음 안에서 그 뒤 줄로 온다(줄 사이 선은 기존 CSS `div + div`가 그린다). `p-meta-sample`·준비 구간 줄은 그대로.
  - `print.css`: `.p-root .p-meta-basis span`의 `min-width`를 `15mm`에서 `21mm`로(「응답 시간 기준」이 「집계 기준」보다 길어, 세 라벨의 값 시작 x를 맞춘다). 21mm는 계산값이다 — 7.5pt(2.646mm) 글자에서 한글 6자 × 1em + 빈칸 2개 × 0.3em + 글자 사이 0.12em × 8 = 20.0mm를 올림한 뒤 1mm 여유. 이 `span`은 `white-space: nowrap`·`flex-shrink: 0`이라 글자가 21mm를 넘으면 넘치지 않고 `span`이 넓어져 값 시작 x가 어긋난다. 그래서 라이브 L3에서 `letter-spacing: 0.12em`을 넣은 채, 세 줄(응답 시간 기준·집계 기준·참고)이 다 있는 run에서 ① 세 라벨 `span`의 `getBoundingClientRect().width`가 모두 21mm의 px 값과 같고 ② 세 값 칸(`.p-meta-basis-value`)의 `left`가 모두 같은지 재서 확정한다(「응답 시간 기준」 라벨이 더 넓으면 그 폭을 mm로 올림한 값으로 고친다).

- [ ] **Step 1: 실패하는 테스트 쓰기**

```ts
// buildPrintDoc.test.ts
// (a) latency_basis 블록 { selected: "body" }인 리포트 → doc.meta.latencyBasis === "본문 다 받을 때까지"
// (b) 블록 없는 리포트 → "헤더까지"
```

`RunPrintPage.basis.test.tsx`의 「머리 격자와 집계 기준 줄」 묶음에서 기존 단언 넷을 새 기대값으로 고친다(이 파일의 픽스처 리포트에는 `latency_basis` 블록이 없다 → 값은 「헤더까지」):

| 기존 테스트(이름으로 찾는다) | 지금 기대 | 새 기대 |
|---|---|---|
| `steady 기준 리포트: p-meta-basis에 집계 기준, 참고 두 줄` | 라벨 `["집계 기준", "참고"]`, `children[0]`이 `/^집계 기준유지 구간 · /` | 라벨 `["응답 시간 기준", "집계 기준", "참고"]`, `children[0].textContent === "응답 시간 기준헤더까지"`, `children[1]`이 `/^집계 기준유지 구간 · /` |
| `p-meta-basis 줄은 라벨 span 하나 다음에 값 요소 하나 …` | CSS `min-width: 15mm` | `min-width: 21mm`(줄 모양 단언은 그대로 — 새 줄도 같은 모양이어야 통과한다) |
| `whole(not_reached) 리포트: 참고 줄 없이 한 줄` | 라벨 `["집계 기준"]` | 라벨 `["응답 시간 기준", "집계 기준"]` |
| `basis 블록이 없는 리포트: p-meta-basis가 없다` | `.p-meta-basis` 0개 | `.p-meta-basis` 묶음마다 라벨 `["응답 시간 기준"]`, 묶음이 하나 이상(테스트 이름도 「basis 블록이 없는 리포트: 응답 시간 기준 한 줄만」으로) |

같은 묶음에 하나 더: `latency_basis: { selected: "body" }`를 얹은 리포트 → 첫 줄 글이 `응답 시간 기준본문 다 받을 때까지`. `ReportHeader.setup.test.tsx`의 `docWith`는 `as PrintDoc`로 형을 덮어 `tsc`가 빠진 칸을 알려 주지 않는다 — `meta`에 `latencyBasis: "헤더까지"`를 채운다(빠지면 값이 빈 줄이 그려진다).

- [ ] **Step 2: 실패 확인** — `pnpm test buildPrintDoc RunPrintPage.basis`.

- [ ] **Step 3: 구현** — 위 Interfaces 그대로. `PrintDoc`을 직접 짓는 다른 테스트·픽스처는 `grep -rn 'as PrintDoc\|: PrintDoc = ' ui/src`로 찾아 `latencyBasis`를 채운다.

- [ ] **Step 4: 통과 확인** — `pnpm test` 전체. 인쇄 스냅샷(`ui/src/print/__tests__/__snapshots__/`)은 머리 줄 하나 때문에 바뀐다 — 그 스냅샷만 갱신하고 diff가 「응답 시간 기준」 줄 말고는 없는지 `git diff`로 확인한다(디렉터리 통째 `prettier --write` 금지). 되돌려 확인: `ReportHeader`에서 새 줄을 잠깐 빼 위 표의 테스트들이 실패하는지.

- [ ] **Step 5: 커밋** — `pnpm lint && pnpm test && pnpm build` 뒤 `feat(print): 인쇄 보고서 머리에 응답 시간 기준`

---

### Task 6: 비교 인쇄 보고서 — 조건 대조 표의 행 + 다를 때 안내 줄

**Files:**
- Modify: `ui/src/print/compare/fairness.ts`(`NAMED_PROFILE_KEYS`, `Fairness` 형, `condRows`를 쌓는 곳 — `grep -n 'NAMED_PROFILE_KEYS\|latencyDiffers\|ruleLine' ui/src/print/compare/fairness.ts`), `ui/src/print/compare/components/FairCards.tsx`(`RuleLine`을 그리는 두 자리), `ui/src/i18n/ko.ts`(`print.cmp.fair` 묶음)
- Test: `ui/src/print/compare/__tests__/fairness.test.ts`, `ui/src/print/compare/__tests__/CompareDocument.test.tsx`, `ui/src/print/compare/__tests__/headline.test.ts`, 도우미 `ui/src/print/compare/__tests__/scene.ts`

**Interfaces:**
- Consumes: `reportLatencyBasis`, `ko.latencyBasis.title`·`.name`.
- Produces:
  - `NAMED_PROFILE_KEYS`에 `"latency_basis"`를 더한다 — 「그 밖의 설정」 견주기(`otherValues`)에서 빠지고, 기준은 아래 전용 행이 리포트의 블록으로 견준다. (지금은 옛 run의 프로필에 이 키가 없고 새 run에는 있어, 둘 다 헤더까지인데도 「그 밖의 설정: 다름」이 된다.)
  - `ko.print.cmp.fair.latencyBasisLine: (before: string, after: string) => string` = `` `응답 시간 기준이 다릅니다 — 이전 측정은 「${before}」, 이후 측정은 「${after}」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.` ``
  - `Fairness.latencyBasisLine: string | null` — 두 측정의 기준이 다르면 위 글(`before`·`after` = `ko.latencyBasis.name[…]`), 같으면 `null`.
  - `condRows`: 표의 **맨 끝**(「응답 시간 판정 규칙」 행을 넣는 자리 뒤)에 `{ label: ko.latencyBasis.title, before: 이름, after: 이름, differs }` 행을 늘 넣는다. 프로필을 읽지 못한 측정이어도 넣는다(기준은 리포트의 블록에서 읽는다).
  - 기준이 다르면 `diffNames`의 맨 앞에 `ko.latencyBasis.title`을 넣는다(판정 규칙 이름을 넣는 `unshift` 뒤에 실행 — 그래서 기준 이름이 가장 앞). 같으면 `diffNames`·`anyDiff`·`oneLine`·카드는 지금과 같다.
  - 시각 기준: 인쇄 목업 ②(행의 ▲ 표시·「이후」 칸 강조·안내 줄 모양 — 옅은 남색 바탕은 목업 표시일 뿐).
  - `FairCards`: `<RuleLine … />` 바로 아래(두 자리 모두)에 `latencyBasisLine`이 `null`이 아니면 `<div className="p-cmp-sample p-cmp-latency-basis">`로 그린다(`RuleLine`의 `p-cmp-rule`처럼 구별용 클래스 하나 — 새 CSS 규칙 없음).

- [ ] **Step 1: 기존 단언 둘을 먼저 고친다** — `fairness.test.ts`의 「규칙 차이를 다른 조건으로 (R26 보강)」 묶음에서 `f.condRows[f.condRows.length - 1]`로 「오류 집계 규칙」 행을 집는 단언 둘(`grep -n 'condRows\[f.condRows.length - 1\]' ui/src/print/compare/__tests__/fairness.test.ts` → 2줄)을 `f.condRows.find((r) => r.label === "오류 집계 규칙")`로 바꾼다. 기대값은 그대로. 이 변경만으로는 테스트가 통과한다(준비 리팩터).

- [ ] **Step 2: 실패하는 테스트 쓰기** — `fairness.test.ts`의 도우미 `fair()`·`prof()`를 쓴다. 리포트의 블록을 얹을 길을 먼저 낸다: 그 파일의 `Opts`에 `latencyBasis?: "header" | "body"` 칸을 더하고 `model()`이 `mkReport`로 만든 리포트에 `...(o.latencyBasis ? { latency_basis: { selected: o.latencyBasis } } : {})`를 펼친다(`model()` 안의 `ReportSchema.safeParse` 단언을 통과해야 한다). `headline.test.ts`·`CompareDocument.test.tsx`가 쓰는 장면 도우미(`scene.ts`의 `SceneRun`·`sceneModel`)에도 같은 칸을 같은 방식으로 더한다. 프로필의 키는 `prof({ latency_basis: "header" })`로 넣는다.

```ts
// (a) 이전 = 블록 없음, 이후 = body:
//   condRows의 마지막 행 == { label: "응답 시간 기준", before: "헤더까지", after: "본문 다 받을 때까지", differs: true }
//   diffNames[0] == "응답 시간 기준", anyDiff == true
//   latencyBasisLine == "응답 시간 기준이 다릅니다 — 이전 측정은 「헤더까지」, 이후 측정은 「본문 다 받을 때까지」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다."
// (b) 둘 다 body: 마지막 행 == { label: "응답 시간 기준", before: "본문 다 받을 때까지", after: "본문 다 받을 때까지", differs: false },
//   latencyBasisLine == null, diffNames는 블록을 얹기 전 같은 픽스처의 diffNames와 같다
// (c) 둘 다 블록 없음(기존 픽스처 그대로): 마지막 행의 before·after == "헤더까지", differs false, latencyBasisLine == null
// (d) 한쪽 프로필을 읽을 수 없는 픽스처(기존 테스트에 있는 것) + 기준 다름: 「응답 시간 기준」 행이 있고 differs true
// (e) 이전 = 프로필에 latency_basis 키 없음 + 블록 없음, 이후 = 프로필 latency_basis: "header" + 블록 { selected: "header" },
//     그 밖은 같음: 부하 조건 카드 same == true, condRows에 「그 밖의 설정」(ko.print.cmp.fair.other) 행이 없다,
//     diffNames == [], latencyBasisLine == null
// (f) (e)의 이후를 프로필 latency_basis: "body" + 블록 body로: 「그 밖의 설정」 행이 없고 「응답 시간 기준」 행만 differs true
```

`fair()` 도우미가 거는 불변식(글자가 다르면 다름 / 다름이면 글자가 다르거나 둘 다 「다름」)을 새 행도 통과해야 한다. `CompareDocument.test.tsx`: 기준이 다른 두 측정으로 그리면 `.p-cmp-latency-basis`가 하나 있고 글이 (a)의 안내 글, 같은 두 측정이면 `.p-cmp-latency-basis`가 없다. 그 파일의 `.p-cmp-sample` 개수 단언(`grep -n 'p-cmp-sample' ui/src/print/compare/__tests__/CompareDocument.test.tsx`)은 기준이 같은 픽스처라 그대로 통과해야 한다. `headline.test.ts`: 판정 규칙이 달라 조건 이름이 요약에 드는 기존 테스트 옆에, 기준만 다른 두 측정에서 같은 자리(그 테스트가 단언하는 요약 줄·머리 표시)에 「응답 시간 기준」이 드는지 같은 모양의 단언 하나.

- [ ] **Step 3: 실패 확인** — `pnpm test fairness CompareDocument headline`.

- [ ] **Step 4: 구현** — 위 Interfaces 그대로.

- [ ] **Step 5: 통과 확인** — `pnpm test` 전체(비교 인쇄 스냅샷이 있으면 행 하나 차이만 갱신하고 diff 확인). 되돌려 확인 둘: ① `latencyBasisLine`을 늘 `null`로 잠깐 바꿔 (a)와 문서 테스트가 실패하는지 ② `NAMED_PROFILE_KEYS`에서 `"latency_basis"`를 잠깐 빼 (e)·(f)가 실패하는지.

- [ ] **Step 6: 커밋** — `pnpm lint && pnpm test && pnpm build` 뒤 `feat(print): 비교 인쇄 보고서에 응답 시간 기준 행과 다를 때의 안내`

---

## 마무리 (orchestrator — subagent task 아님)

1. **화면이 처음 그려진 직후 대조**(working-rules §4): Task 4가 끝나면 컨트롤러를 띄워 비교 화면의 안내를 목업 ④와 나란히 본다(스크린샷 둘). Task 5·6이 끝나면 인쇄 머리 줄과 비교 인쇄의 행·안내 줄을 인쇄 목업과 나란히 본다.
2. **최종 리뷰**: `handicap-reviewer`(이 plan의 커밋 범위 — 와이어 표 1:1, 옛 run 고정 파일 무변경, §B109·§B110이 plan B에 넘긴 항목이 다 닫혔는지). 조각 A1·A2·B를 합친 브랜치 전체 리뷰도 머지 전에 한 번(`git diff $(git merge-base master HEAD)..HEAD`).
3. **보안**: `finish-slice` §0 grep을 직접 돌린다. 이 조각이 새 자리로 옮기는 값은 기준 이름(`header`/`body`)과, `compare-insights.csv` 끝 블록의 run id(이미 그 파일 본문에 있는 값)다(spec R27) — grep이 걸리면 `security-reviewer`.
4. **라이브(`/live-verify`, 이 워크트리 바이너리, 지연 본문 응답기)** — 관람 없이.
   - L1 (US4): 같은 시나리오에 본문까지 run 하나·헤더까지 run 하나·기능 전 모양의 run(기준 없이 실행 뒤 `run_metrics_body` 행을 지움) 하나. 비교 화면에서 둘·셋을 골라 안내 글·색(amber, `getComputedStyle`)·자리(「집계 기준이 다릅니다」 아래)·배지 줄을 본다. 기준 run을 바꾸면 글의 두 이름이 바뀐다. 기준이 같은 둘이면 안내가 없다. 극단값: run 50개(비교 상한) × 이름 200자(이름표 상한 — 빈칸 없는 영문 200자와 한글 200자 둘 다)에서 배지 줄이 넘치거나 겹치지 않는지(`scrollWidth <= clientWidth`, 사각형 교차), 폭 1440·768.
   - L2: 일곱 내보내기를 curl로 받아 표의 행·열·블록을 확인(XLSX는 `unzip -p … xl/sharedStrings.xml`에서 `latency_basis`). 옛 모양 run의 `report.csv`에는 `latency_basis` 줄이 없다. 계단 run의 `report-stairs.csv` 끝 줄.
   - L3: 단독 인쇄(`/runs/{id}/print`, 전체판·요약판) — 본문까지·헤더까지·옛 모양 run 각각 머리의 「응답 시간 기준」 줄. 유지 구간 run(세 줄)에서 `letter-spacing: 0.12em`을 넣은 채 세 라벨 `span`의 폭이 21mm의 px 값과 같고 세 값 칸의 `left`가 같은지(Task 5의 21mm 확정). 「집계 기준」 줄의 값 시작 x가 master보다 6mm 오른쪽으로 옮겨진 모습도 스크린샷으로 남긴다(§B 사용자 확인 대기). 속도 구간 각주의 새 글(판정 기준 없는 run).
   - L4 (쪽 넘침): 머리 줄이 가장 많은 run(유지 구간 + 「참고」 줄 + 표본 안내 + 준비 구간 줄)과 요약판의 가장 빽빽한 단계에서 첫 쪽이 본문 한계를 넘지 않는지 — 헤드리스 Chrome `--print-to-pdf` + `pdfinfo` 쪽 수 == 화면 `.p-page` 수, master 바이너리로 찍은 같은 run의 쪽 수와 견준다(늘었으면 어느 블록이 밀렸는지 적는다).
   - L5: 비교 인쇄 — 기준이 다른 두 run(조건 대조 표의 행·「다름」 표시·안내 줄·머리 「※ 참고」·쪽 수), 같은 두 run(행만, 안내 없음), 옛 run + 헤더까지를 적은 새 run(「그 밖의 설정」 행이 없는지). 한 줄 요약 모드(`line`)와 카드 모드 둘 다.
5. **`just verify-measurement`** 전체 판 — 이 조각은 엔진을 건드리지 않으므로 238 / 238 그대로여야 한다.
6. **기록**: roadmap에 새 §B(번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1)로 위 「이 plan이 정한 것」 표·사용자 확인 대기(P4·P5)·사용자 결정(P6·P7 — 목업에서 고름)·연기 둘을 옮기고, §B109·§B110의 「plan B가 이어받을 것」에 닫힌 것을 표시한다. 닫지 않고 남기는 것(이 plan 범위 밖 — §B110 (1)): 프리셋·설정 응답이 엇갈릴 때 자세히 보기 전환, `StepStatsTable`의 `latencyBasis` 필수화, 막대 절의 `p50/p95/p99` 글자, 실행 중 차트의 기준 이름.
7. **앞 조각이 「마무리 때」로 넘긴 것**(§B109): `crates/controller/CLAUDE.md`의 옛 줄(Slice 7-1, 「prost 구조체에 `..Default::default()`가 안 된다」)을 코드로 확인해 틀린 쪽을 고친다 · 루트 `CLAUDE.md` 일상 규칙 ②에 격리 세션 예외(`; echo exit=$?`를 쓸 수 없음)를 적는다.
8. **머지 전 할 것**(§B109): README 검증 보고서 그림 다시 찍기 · build-log 한 단락(조각 셋을 한 번에) · 머지는 사용자 승인 뒤. `MIN_VERSION`은 릴리즈 때.

spec-plan-reviewer 검토 3회(APPROVE-WITH-FIXES → APPROVE-WITH-FIXES → APPROVE, 2026-12-01).

REVIEW-GATE: APPROVED
