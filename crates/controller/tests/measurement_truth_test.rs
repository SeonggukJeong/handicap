//! 짧은 판: 정답 서버 기록과 Handicap 리포트를 실제로 맞댄다(커밋 게이트·CI).

use std::path::PathBuf;

#[test]
fn structure_yaml_parses_in_engine() {
    use handicap_verify::cases::{
        CaseSpec, Suite, piece_b_cases, scenario_yaml, structure_cases, suite,
    };
    let addr: std::net::SocketAddr = "127.0.0.1:9".parse().unwrap();
    let check = |c: &CaseSpec| {
        let y = scenario_yaml(c, addr, "S");
        let sc = handicap_engine::Scenario::from_yaml(&y)
            .unwrap_or_else(|e| panic!("{}: {e}\n{y}", c.id));
        let has_setup = c
            .structure
            .as_ref()
            .is_some_and(|s| s.steps.iter().any(|st| st.setup));
        assert_eq!(sc.setup.is_some(), has_setup, "{}", c.id);
    };
    for c in structure_cases().into_iter().chain(piece_b_cases()) {
        check(&c);
    }
    let mut compare_runs = 0;
    for c in suite(Suite::Full) {
        if let Some(def) = &c.compare {
            for run in &def.runs {
                check(run);
                compare_runs += 1;
            }
        }
    }
    assert_eq!(compare_runs, 10, "비교 시험의 run이 {compare_runs}개");
}

use handicap_verify::cases::{Suite, suite};
use handicap_verify::compare::{CaseOutcome, Item, Verdict, compare_any, compare_case};
use handicap_verify::driver::{CaseResult, Target, run_suite};
use handicap_verify::record::CaseLog;
use handicap_verify::tolerance::Tolerances;

async fn worker_bin_path() -> PathBuf {
    let cargo = env!("CARGO");
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    tokio::task::spawn_blocking(move || {
        let status = std::process::Command::new(cargo)
            .args(["build", "-p", "handicap-worker"])
            .status()
            .expect("cargo build -p handicap-worker");
        assert!(status.success(), "worker build failed");
    })
    .await
    .expect("worker build task");
    if let Ok(p) = std::env::var("CARGO_BIN_EXE_worker") {
        return PathBuf::from(p);
    }
    PathBuf::from(manifest_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target/debug/worker")
}

fn compared(c: &CaseResult) -> &[Item] {
    match &c.outcome {
        CaseOutcome::Compared(items) => items,
        CaseOutcome::ExecFailed(m) => panic!("{}: 실행 실패 — {m}", c.id),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

/// 진단 시트 줄(` · 진단 시트`)을 걸러 내되, 걸러 낸 줄마다 일치이고 맞댄 칸이 1 이상임을 단언한다.
fn without_insight_sheets(items: &[Item]) -> Vec<&Item> {
    let (sheets, rest): (Vec<&Item>, Vec<&Item>) = items
        .iter()
        .partition(|i| i.label.ends_with(" · 진단 시트"));
    for i in sheets {
        assert_eq!(
            i.verdict,
            Verdict::Match,
            "{} (값 {}, 세부 {:?})",
            i.label,
            i.measured,
            i.details
        );
        assert!(i.cells.is_some_and(|n| n >= 1), "{}", i.label);
    }
    rest
}

fn item<'a>(items: &'a [Item], label: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.label == label)
        .unwrap_or_else(|| panic!("항목 {label} 없음"))
}

fn item_in<'a>(items: &'a [Item], section: &str, label: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.section.as_deref() == Some(section) && i.label == label)
        .unwrap_or_else(|| panic!("항목 {section} / {label} 없음"))
}

fn tol_short() -> Tolerances {
    Tolerances::for_os(std::env::consts::OS, Suite::Short)
}

#[tokio::test(flavor = "multi_thread")]
async fn short_suite_matches_truth() {
    let controller = PathBuf::from(env!("CARGO_BIN_EXE_controller"));
    let worker = worker_bin_path().await;
    let target = Target::spawn(&controller, &worker).await.unwrap();
    let result = run_suite(&target, Suite::Short, true).await;
    let settings: serde_json::Value = reqwest::get(format!("{}/api/settings", target.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    drop(target);
    let r = result.unwrap();
    if let Some(line) = handicap_verify::report::stall_line(&r) {
        eprintln!("{line}");
    }

    let capacity = settings["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "worker_capacity_vus")
        .expect("worker_capacity_vus 줄");
    assert_eq!(capacity["source"], "default", "설정이 되돌려지지 않음");

    let ids: Vec<&str> = r.cases.iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        [
            "fixed",
            "errors",
            "timeout",
            "steps",
            "steady",
            "cmp_change",
            "fanout_vu"
        ]
    );
    assert_eq!(r.suite, Suite::Short);

    for c in &r.cases {
        if c.id == "cmp_change" {
            assert!(c.compare, "cmp_change는 비교 시험");
            assert!(c.seconds.is_none() && c.steady.is_none());
            assert!(c.stalls.as_ref().is_none_or(|s| s.numbered.is_none()));
            let items = without_insight_sheets(compared(c));
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            assert_eq!(
                labels,
                [
                    "비교 CSV(기준 run 1) · 요약 지표의 run별 값",
                    "비교 CSV(기준 run 1) · 요약 지표의 변화율",
                    "비교 CSV(기준 run 1) · 스텝 통계의 run별 값",
                    "비교 CSV(기준 run 1) · 스텝 통계의 변화율",
                    "비교 CSV(기준 run 1) · 기준 줄",
                    "비교 XLSX(기준 run 1) · 시트 구성",
                    "비교 XLSX(기준 run 1) · 요약 시트의 run별 값",
                    "비교 XLSX(기준 run 1) · 요약 시트의 변화 글자",
                    "비교 XLSX(기준 run 1) · 스텝 시트의 run별 값",
                    "비교 XLSX(기준 run 1) · 스텝 시트의 변화 글자",
                    "비교 XLSX(기준 run 1) · 스텝 통계 시트의 run별 값",
                    "비교 XLSX(기준 run 1) · 스텝 통계 시트의 변화 글자",
                    "비교 XLSX(기준 run 1) · run 목록 시트",
                    "비교 CSV(기준 run 2) · 요약 지표의 run별 값",
                    "비교 CSV(기준 run 2) · 요약 지표의 변화율",
                    "비교 CSV(기준 run 2) · 스텝 통계의 run별 값",
                    "비교 CSV(기준 run 2) · 스텝 통계의 변화율",
                    "비교 CSV(기준 run 2) · 기준 줄",
                    "비교 XLSX(기준 run 2) · 시트 구성",
                    "비교 XLSX(기준 run 2) · 요약 시트의 run별 값",
                    "비교 XLSX(기준 run 2) · 요약 시트의 변화 글자",
                    "비교 XLSX(기준 run 2) · 스텝 시트의 run별 값",
                    "비교 XLSX(기준 run 2) · 스텝 시트의 변화 글자",
                    "비교 XLSX(기준 run 2) · 스텝 통계 시트의 run별 값",
                    "비교 XLSX(기준 run 2) · 스텝 통계 시트의 변화 글자",
                    "비교 XLSX(기준 run 2) · run 목록 시트",
                    "비교 CSV(기준 run 3) · 요약 지표의 run별 값",
                    "비교 CSV(기준 run 3) · 요약 지표의 변화율",
                    "비교 CSV(기준 run 3) · 스텝 통계의 run별 값",
                    "비교 CSV(기준 run 3) · 스텝 통계의 변화율",
                    "비교 CSV(기준 run 3) · 기준 줄",
                    "비교 XLSX(기준 run 3) · 시트 구성",
                    "비교 XLSX(기준 run 3) · 요약 시트의 run별 값",
                    "비교 XLSX(기준 run 3) · 요약 시트의 변화 글자",
                    "비교 XLSX(기준 run 3) · 스텝 시트의 run별 값",
                    "비교 XLSX(기준 run 3) · 스텝 시트의 변화 글자",
                    "비교 XLSX(기준 run 3) · 스텝 통계 시트의 run별 값",
                    "비교 XLSX(기준 run 3) · 스텝 통계 시트의 변화 글자",
                    "비교 XLSX(기준 run 3) · run 목록 시트",
                    "비교 진단 CSV · 진단 줄",
                    "비교 진단 CSV · 응답 시간 기준 줄",
                    "비교 진단 CSV · 연결 방식 줄",
                    "기다린 갈래",
                ],
                "cmp_change"
            );
            for i in items {
                assert_eq!(
                    i.verdict,
                    Verdict::Match,
                    "cmp_change: {} (값 {}, 세부 {:?})",
                    i.label,
                    i.measured,
                    i.details
                );
                if i.label == "기다린 갈래" {
                    assert_eq!(i.measured, 0.0, "cmp_change: 기다린 갈래");
                } else {
                    assert!(i.cells.is_some_and(|n| n > 0), "cmp_change: {}", i.label);
                }
            }
            continue;
        }
        let exports: Vec<&Item> = without_insight_sheets(compared(c))
            .into_iter()
            .filter(|i| i.section.as_deref() == Some(handicap_verify::exports::SECTION_EXPORTS))
            .collect();
        let want: &[&str] = if c.id == "steady" {
            &[
                "run 전체 기준 CSV · 스텝 표와 전체 줄",
                "run 전체 기준 CSV · 실패 종류 묶음",
                "run 전체 기준 CSV · 응답 시간 기준 줄",
                "run 전체 기준 CSV · 연결 방식 줄",
                "run 전체 기준 진단 CSV · 진단 줄",
                "run 전체 기준 진단 CSV · 응답 시간 기준 줄",
                "run 전체 기준 진단 CSV · 연결 방식 줄",
                "run 전체 기준 XLSX · 시트 구성",
                "run 전체 기준 XLSX · 요약 시트",
                "run 전체 기준 XLSX · 스텝 시트",
                "run 전체 기준 XLSX · 실패 종류 시트",
                "run 전체 기준 XLSX · 초별 값 시트",
                "run 전체 기준 XLSX · 상태 코드 시트",
                "run 전체 기준 XLSX · 다른 기준 시트",
                "유지 구간 기준 CSV · 스텝 표와 전체 줄",
                "유지 구간 기준 CSV · 실패 종류 묶음",
                "유지 구간 기준 CSV · 응답 시간 기준 줄",
                "유지 구간 기준 CSV · 연결 방식 줄",
                "유지 구간 기준 진단 CSV · 진단 줄",
                "유지 구간 기준 진단 CSV · 응답 시간 기준 줄",
                "유지 구간 기준 진단 CSV · 연결 방식 줄",
                "유지 구간 기준 XLSX · 시트 구성",
                "유지 구간 기준 XLSX · 요약 시트",
                "유지 구간 기준 XLSX · 스텝 시트",
                "유지 구간 기준 XLSX · 실패 종류 시트",
                "유지 구간 기준 XLSX · 초별 값 시트",
                "유지 구간 기준 XLSX · 상태 코드 시트",
                "유지 구간 기준 XLSX · 다른 기준 시트",
            ]
        } else {
            &[
                "CSV · 스텝 표와 전체 줄",
                "CSV · 실패 종류 묶음",
                "CSV · 응답 시간 기준 줄",
                "CSV · 연결 방식 줄",
                "진단 CSV · 진단 줄",
                "진단 CSV · 응답 시간 기준 줄",
                "진단 CSV · 연결 방식 줄",
                "XLSX · 시트 구성",
                "XLSX · 요약 시트",
                "XLSX · 스텝 시트",
                "XLSX · 실패 종류 시트",
                "XLSX · 초별 값 시트",
                "XLSX · 상태 코드 시트",
            ]
        };
        let labels: Vec<&str> = exports.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, want, "{}", c.id);
        for i in &exports {
            assert_eq!(
                i.verdict,
                Verdict::Match,
                "{}: {} {:?}",
                c.id,
                i.label,
                i.details
            );
            assert!(i.cells.is_some_and(|n| n > 0), "{}: {}", c.id, i.label);
        }
        assert!(!compared(c).is_empty(), "{}: 항목이 없음", c.id);
        match handicap_verify::wake::stall_limit_us(std::env::consts::OS) {
            Some(_) => {
                let s = c
                    .stalls
                    .as_ref()
                    .unwrap_or_else(|| panic!("{}: 멈춤 값이 없음", c.id));
                assert_eq!(s.numbered.is_some(), !c.compare, "{}: 초 번호", c.id);
            }
            None => assert!(c.stalls.is_none(), "{}", c.id),
        }
        if c.id == "steps" {
            for section in ["스텝 a", "스텝 b", "스텝 c", "구조"] {
                assert!(
                    compared(c)
                        .iter()
                        .any(|i| i.section.as_deref() == Some(section)),
                    "steps: 소제목 {section} 항목이 없음"
                );
            }
            assert!(item_in(compared(c), "스텝 a", "요청 수").truth > 0.0);
        }
        if c.id == "steady" {
            let items = compared(c);
            for label in [
                "요청이 있는 초 수",
                "요청 수가 다른 초",
                "오류 수가 다른 초",
                "상태 코드별 수가 다른 초",
                "응답 시간 표본 수가 다른 초",
            ] {
                assert_eq!(
                    item_in(items, "초별", label).verdict,
                    Verdict::Match,
                    "steady: {label}"
                );
            }
            assert!(item_in(items, "초별", "요청이 있는 초 수").truth >= 3.0);
            let steady_rows: Vec<&Item> = items
                .iter()
                .filter(|i| i.section.as_deref() == Some("유지 구간"))
                .collect();
            assert!(!steady_rows.is_empty(), "steady: 유지 구간 항목이 없음");
            for i in &steady_rows {
                assert_eq!(
                    i.verdict,
                    Verdict::Match,
                    "steady 유지 구간: {} (정답 {}, 값 {}, 띠 {:?})",
                    i.label,
                    i.truth,
                    i.measured,
                    i.band
                );
            }
            let secs = item_in(items, "유지 구간", "측정 초 수").measured;
            assert!(secs == 4.0 || secs == 5.0, "측정 초 수 {secs}");
            item_in(items, "유지 구간", "구간 시작");
            let stdevs: Vec<&Item> = items
                .iter()
                .filter(|i| i.label == "통과한 요청 본문까지 표준편차")
                .collect();
            assert_eq!(stdevs.len(), 2, "표준편차 줄은 유지 구간 안팎에 하나씩");
            assert_eq!(
                stdevs
                    .iter()
                    .filter(|i| i.section.as_deref() == Some("유지 구간"))
                    .count(),
                1
            );
            assert!(stdevs.iter().all(|i| i.measured.is_finite()));
            assert!(c.seconds.is_some(), "steady: seconds 없음");
            assert!(c.steady.is_some(), "steady: 유지 구간 정보 없음");
        }
        let prefixes: &[&str] = if matches!(c.id, "errors" | "steady") {
            &["통과한 요청 ", "실패한 요청 ", "모든 요청 "]
        } else {
            &[""]
        };
        if c.id == "fanout_vu" {
            let items = compared(c);
            let n = item_in(items, "구조", "부하기 수");
            assert!(n.truth == 3.0 && n.measured == 3.0, "부하기 수");
            assert!(item_in(items, "구조", "부하기별 요청 수 ①").truth > 0.0);
            item_in(items, "구조", "부하기별 요청 수 ②");
            item_in(items, "구조", "부하기별 요청 수 ③");
            assert_eq!(item_in(items, "구조", "VU 번호 수").measured, 5.0);
        }
        for p in prefixes
            .iter()
            .filter(|_| !matches!(c.id, "steps" | "fanout_vu"))
        {
            for label in [
                "본문까지 표본 수",
                "헤더까지 표본 수",
                "본문까지 p50",
                "헤더까지 p50",
                "본문까지 스텝 통계 = 요약 통계",
            ] {
                item(compared(c), &format!("{p}{label}"));
            }
        }
        for it in compared(c) {
            assert_eq!(
                it.verdict,
                Verdict::Match,
                "{} / {}: 정답 {} 측정 {}",
                c.id,
                it.label,
                it.truth,
                it.measured
            );
        }
    }

    // 되돌려 확인: 비교의 한쪽을 어긋나게 해 같은 비교 길을 다시 탄다.
    let spec = suite(Suite::Short)
        .into_iter()
        .find(|s| s.id == "fixed")
        .unwrap();
    let fixed = r.cases.iter().find(|c| c.id == "fixed").unwrap();
    let log = fixed.log.as_ref().expect("keep_records");
    let tol = Tolerances::for_os(std::env::consts::OS, Suite::Short);

    // 건수: 기록에 1건을 더한다.
    let mut more = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    let mut extra = more.records.last().unwrap().clone();
    extra.seq += 1;
    more.records.push(extra);
    let CaseOutcome::Compared(v) = compare_case(&spec, &more, &fixed.reports, &tol) else {
        panic!("실행 실패")
    };
    assert_eq!(item(&v, "요청 수").verdict, Verdict::Mismatch);

    // 아래 한계(헤더까지): 정답 헤더 시각을 10배로.
    let mut slow = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    for rec in &mut slow.records {
        if let Some(h) = rec.t_head {
            rec.t_head = Some(rec.t_read + 10 * h.duration_since(rec.t_read));
        }
    }
    let CaseOutcome::Compared(v) = compare_case(&spec, &slow, &fixed.reports, &tol) else {
        panic!("실행 실패")
    };
    assert_eq!(item(&v, "헤더까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(item(&v, "본문까지 p50").verdict, Verdict::Match);

    // 아래 한계(본문까지): 정답 본문 마지막 조각 시각을 10배로.
    let mut slow = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    for rec in &mut slow.records {
        if let Some(l) = rec.t_last {
            rec.t_last = Some(rec.t_read + 10 * l.duration_since(rec.t_read));
        }
    }
    let CaseOutcome::Compared(v) = compare_case(&spec, &slow, &fixed.reports, &tol) else {
        panic!("실행 실패")
    };
    assert_eq!(item(&v, "본문까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(item(&v, "헤더까지 p50").verdict, Verdict::Match);

    // 위 한계(본문까지): 리포트 요약의 p50을 10배로.
    let mut reports = fixed.reports.clone();
    let rep = reports.get_mut("").expect("fixed는 표본 이름이 빈 리포트");
    let p50 = rep["summary"]["stats"]["p50_us"].as_f64().unwrap();
    rep["summary"]["stats"]["p50_us"] = serde_json::json!(p50 * 10.0);
    let CaseOutcome::Compared(v) = compare_case(&spec, log, &reports, &tol) else {
        panic!("실행 실패")
    };
    assert_eq!(item(&v, "본문까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(
        item(&v, "본문까지 스텝 통계 = 요약 통계").verdict,
        Verdict::Mismatch
    );

    // 위 한계(헤더까지): 리포트 스텝별 헤더까지 p50을 10배로.
    let mut reports = fixed.reports.clone();
    let rep = reports.get_mut("").expect("fixed는 표본 이름이 빈 리포트");
    let header = &mut rep["latency_basis"]["steps"][0]["header"];
    let p50 = header["p50_us"].as_f64().unwrap();
    header["p50_us"] = serde_json::json!(p50 * 10.0);
    let CaseOutcome::Compared(v) = compare_case(&spec, log, &reports, &tol) else {
        panic!("실행 실패")
    };
    assert_eq!(item(&v, "헤더까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(item(&v, "본문까지 p50").verdict, Verdict::Match);

    // 되돌려 확인(구조): steps의 기록·리포트를 어긋나게 해 같은 비교 길을 다시 탄다.
    let spec = suite(Suite::Short)
        .into_iter()
        .find(|s| s.id == "steps")
        .unwrap();
    let steps = r.cases.iter().find(|c| c.id == "steps").unwrap();
    let log = steps.log.as_ref().expect("keep_records");
    let sample = spec.samples.first().copied().unwrap_or("");

    // 스텝 b 기록 하나를 복제해 순번만 올린다.
    let mut more = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    let mut extra = more
        .records
        .iter()
        .find(|rec| rec.tags.step == "b")
        .expect("스텝 b 기록")
        .clone();
    extra.seq = more.records.iter().map(|rec| rec.seq).max().unwrap() + 1;
    more.records.push(extra);
    let CaseOutcome::Compared(v) = compare_any(&spec, &more, &steps.reports, &tol_short()) else {
        panic!("실행 실패")
    };
    assert_eq!(item_in(&v, "스텝 b", "요청 수").verdict, Verdict::Mismatch);

    // 리포트 steps[]에서 스텝 b 줄의 count를 1 올린다.
    let mut reports = steps.reports.clone();
    let rep = reports.get_mut(sample).expect("steps 리포트");
    let row = rep["steps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|x| x["step_id"] == "01HX0000000000000000000012")
        .expect("스텝 b 줄");
    let n = row["count"].as_f64().unwrap();
    row["count"] = serde_json::json!(n + 1.0);
    let CaseOutcome::Compared(v) = compare_any(&spec, log, &reports, &tol_short()) else {
        panic!("실행 실패")
    };
    assert_eq!(item_in(&v, "스텝 b", "요청 수").verdict, Verdict::Mismatch);
    assert_eq!(item_in(&v, "스텝 a", "요청 수").verdict, Verdict::Match);

    // 한 VU의 기록 둘의 읽은 시각을 같게 해 겹치게 한다.
    let mut overlap = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    let vu = overlap.records[0].tags.v.expect("v 꼬리표");
    let mut same: Vec<usize> = (0..overlap.records.len())
        .filter(|&k| overlap.records[k].tags.v == Some(vu))
        .collect();
    same.sort_by_key(|&k| overlap.records[k].t_read);
    let t = overlap.records[same[0]].t_read;
    overlap.records[same[1]].t_read = t;
    let CaseOutcome::Compared(v) = compare_any(&spec, &overlap, &steps.reports, &tol_short())
    else {
        panic!("실행 실패")
    };
    assert_eq!(
        item_in(&v, "구조", "VU 번호 겹침").verdict,
        Verdict::Mismatch
    );

    // 되돌려 확인(초별): steady의 기록 하나를 다음 초로 옮긴다.
    let spec = suite(Suite::Short)
        .into_iter()
        .find(|s| s.id == "steady")
        .unwrap();
    let steady = r.cases.iter().find(|c| c.id == "steady").unwrap();
    let log = steady.log.as_ref().expect("keep_records");
    let mut shifted = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    let rec = shifted
        .records
        .iter_mut()
        .find(|rec| rec.wall_sent_us.is_some())
        .expect("응답을 내보낸 기록");
    rec.wall_sent_us = rec.wall_sent_us.map(|t| t + 1_000_000);
    rec.wall_after_us = rec.wall_after_us.map(|t| t + 1_000_000);
    let CaseOutcome::Compared(v) = compare_any(&spec, &shifted, &steady.reports, &tol_short())
    else {
        panic!("실행 실패")
    };
    assert_eq!(
        item_in(&v, "초별", "요청 수가 다른 초").verdict,
        Verdict::Mismatch
    );

    // 되돌려 확인(유지 구간): 리포트가 준 구간 시작을 1초 앞으로 옮긴다.
    let mut early = steady.reports.clone();
    for name in ["passed", "failed", "all"] {
        let window = &mut early
            .get_mut(&format!("steady:{name}"))
            .expect("유지 구간 기준 리포트")["basis"]["window"];
        let start = window["start_ms"].as_i64().expect("start_ms");
        window["start_ms"] = serde_json::json!(start - 1_000);
    }
    let CaseOutcome::Compared(v) = compare_any(&spec, log, &early, &tol_short()) else {
        panic!("실행 실패")
    };
    assert_eq!(
        item_in(&v, "유지 구간", "요청 수").verdict,
        Verdict::Mismatch
    );

    // 되돌려 확인(부하기 여러 대): fanout_vu의 기록·리포트를 어긋나게 해 같은 비교 길을 다시 탄다.
    let spec = suite(Suite::Short)
        .into_iter()
        .find(|s| s.id == "fanout_vu")
        .unwrap();
    let fan = r.cases.iter().find(|c| c.id == "fanout_vu").unwrap();
    let log = fan.log.as_ref().expect("keep_records");

    // 구간이 다른 두 VU를 섞는다: 셋째 구간(VU 4)의 요청 번호를 0으로.
    let mut mixed = CaseLog {
        records: log.records.clone(),
        overflowed: log.overflowed,
    };
    for rec in &mut mixed.records {
        if rec.tags.v == Some(4) {
            rec.tags.v = Some(0);
        }
    }
    let CaseOutcome::Compared(v) = compare_any(&spec, &mixed, &fan.reports, &tol_short()) else {
        panic!("실행 실패")
    };
    assert_eq!(item_in(&v, "구조", "VU 번호 수").verdict, Verdict::Mismatch);
    assert_eq!(
        item_in(&v, "구조", "부하기별 요청 수 ①").verdict,
        Verdict::Mismatch
    );

    // 리포트 worker_breakdown의 한 줄을 뺀다.
    let mut reports = fan.reports.clone();
    let rep = reports.values_mut().next().expect("fanout_vu 리포트");
    rep["worker_breakdown"].as_array_mut().unwrap().pop();
    let CaseOutcome::Compared(v) = compare_any(&spec, log, &reports, &tol_short()) else {
        panic!("실행 실패")
    };
    assert_eq!(item_in(&v, "구조", "부하기 수").verdict, Verdict::Mismatch);
}

fn export_fixture() -> handicap_controller::report::ReportJson {
    let stats = |max_us: u64, capped: bool| {
        serde_json::json!({
            "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
            "p95_us": 5000, "p99_us": 6000, "max_us": max_us, "stdev_us": 1234,
            "capped": capped
        })
    };
    let step = |id: &str, count: u64, error_count: u64| {
        serde_json::json!({
            "step_id": id, "count": count, "error_count": error_count,
            "status_counts": {}, "p50_ms": 2, "p95_ms": 5, "p99_ms": 6,
            "stats": stats(7001, false), "loop_breakdown": []
        })
    };
    // 첫 스텝만 실패 종류 키를 갖는다 — 둘째 스텝(오류 10)은 `not_recorded` 줄이 된다.
    let kinds = |mut s: serde_json::Value| {
        s["failure_kinds"] = serde_json::json!({ "body_check": 2, "http_status": 1 });
        s
    };
    serde_json::from_value(serde_json::json!({
        "run": {
            "id": "01HX0000000000000000000001", "scenario_id": "01HX0000000000000000000002",
            "status": "completed", "profile": {}, "env": {},
            "started_at": 1000, "ended_at": 4000, "created_at": 1000
        },
        "scenario_yaml": "",
        "summary": {
            "count": 30, "errors": 13, "rps": 10.0, "duration_seconds": 3,
            "mean_ms": 2, "p50_ms": 2, "p95_ms": 5, "p99_ms": 6,
            "stats": stats(60_000_000, true)
        },
        "windows": [],
        "steps": [
            kinds(step("01HX0000000000000000000011", 20, 3)),
            step("01HX0000000000000000000012", 10, 10)
        ],
        "status_distribution": {},
        "if_breakdown": [],
        "sample": { "selected": "passed", "default": "passed", "split": true },
        "latency_basis": { "selected": "body" },
        "setup": {
            "ok": 5, "failed": 1, "interrupted": 0,
            "steps": [{
                "step_id": "01HX0000000000000000000021", "count": 6, "errors": 1,
                "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                "status_counts": {}, "failure_kinds": {}
            }]
        }
    }))
    .expect("픽스처가 ReportJson으로 읽힌다")
}

/// 진단 셋: 23칸 모두 채운 것 · 칸이 거의 없는 것 · 빈 글자 칸이 있는 것.
fn insight_fixture() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "kind": "load_gen_saturated", "severity": "critical",
            "step_id": "=a,\"b\"\nc", "metric": "p95_ms", "value": 972.0979928970337,
            "pct": 0.25, "count": 7, "status_class": "5xx", "window_seconds": 10,
            "recommended": 3.0, "cause": "stall", "recommended_workers": 2.5,
            "onset_second": -4, "achieved_per_sec": 12.5, "target_per_sec": 100.0,
            "runner_up_ms": 0.1, "error_kind": "-reset", "typical_in_flight": 3,
            "max_in_flight": 50, "drop_seconds": 2, "measured_seconds": 16,
            "attempted_per_sec": 287.25, "sent_ratio": 0.75
        }),
        serde_json::json!({ "kind": "slo_pass", "severity": "info" }),
        serde_json::json!({ "kind": "slowest_step", "severity": "info", "metric": "" }),
    ]
}

fn insights_of(values: &[serde_json::Value]) -> Vec<handicap_controller::insights::Insight> {
    values
        .iter()
        .map(|v| serde_json::from_value(v.clone()).expect("진단이 Insight로 읽힌다"))
        .collect()
}

/// 검증 도구에 넘기는 리포트는 늘 와이어(문자열)를 한 번 거친 값이다.
fn wire(report: &handicap_controller::report::ReportJson) -> serde_json::Value {
    serde_json::from_str(&serde_json::to_string(report).unwrap()).unwrap()
}

fn all_match(items: &[Item]) {
    for i in items {
        assert_eq!(
            i.verdict,
            Verdict::Match,
            "{} (값 {}, 덧말 {:?}, 세부 {:?})",
            i.label,
            i.measured,
            i.note,
            i.details
        );
    }
}

#[test]
fn real_report_to_insights_csv_matches_verify() {
    use handicap_verify::exports::parse_csv;
    use handicap_verify::exports_insights::{INSIGHT_COLUMNS, compare_insights_csv};
    let mut report = export_fixture();
    report.insights = insights_of(&insight_fixture());
    let bytes = handicap_controller::export::report_to_insights_csv(&report);
    let rows = parse_csv(&bytes).expect("컨트롤러가 낸 진단 CSV를 읽는다");
    assert_eq!(rows[0].join(","), INSIGHT_COLUMNS.join(","));
    let json = wire(&report);

    let items = compare_insights_csv(&rows, &json, "", None, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        ["진단 CSV · 진단 줄", "진단 CSV · 응답 시간 기준 줄"]
    );
    all_match(&items);
    // 머리글 1줄 + 진단 3줄, 칸 23개씩.
    assert_eq!(items[0].cells, Some(23 * (1 + 3)));
    assert_eq!(items[0].cells, Some(92));

    // 되돌려 확인: 리포트의 값 하나를 1 ULP 바꾼다.
    let mut other = json.clone();
    other["insights"][0]["value"] = serde_json::json!(972.0979928970338);
    let items = compare_insights_csv(&rows, &other, "", None, false).items;
    assert_eq!(items[0].verdict, Verdict::Mismatch);
    assert_eq!(items[0].measured, 1.0);

    // 되돌려 확인: 두 진단의 순서를 바꾼다.
    let mut other = json.clone();
    other["insights"].as_array_mut().unwrap().swap(1, 2);
    let items = compare_insights_csv(&rows, &other, "", None, false).items;
    assert_eq!(items[0].verdict, Verdict::Mismatch);

    // 되돌려 확인: 응답 시간 기준이 없는 리포트는 끝 블록 없이 줄 하나다.
    report.latency_basis = None;
    let bytes = handicap_controller::export::report_to_insights_csv(&report);
    let rows = parse_csv(&bytes).unwrap();
    let items = compare_insights_csv(&rows, &wire(&report), "", None, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["진단 CSV · 진단 줄"]);
    all_match(&items);

    // 연결 방식 블록: 응답 시간 기준 줄 바로 뒤의 줄 하나. 새 연결 수를 모르면 빈칸끼리 맞댄다.
    for opened in [Some(48120), None] {
        let mut report = export_fixture();
        report.insights = insights_of(&insight_fixture());
        report.connections = Some(per_iteration(opened));
        let rows = parse_csv(&handicap_controller::export::report_to_insights_csv(
            &report,
        ))
        .unwrap();
        let json = wire(&report);
        let items = compare_insights_csv(&rows, &json, "", None, false).items;
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "진단 CSV · 진단 줄",
                "진단 CSV · 응답 시간 기준 줄",
                "진단 CSV · 연결 방식 줄",
            ]
        );
        all_match(&items);
        assert_eq!(items[2].cells, Some(2));
    }

    let mut report = export_fixture();
    report.insights = insights_of(&insight_fixture());
    report.connections = Some(per_iteration(Some(48120)));
    let rows = parse_csv(&handicap_controller::export::report_to_insights_csv(
        &report,
    ))
    .unwrap();
    let json = wire(&report);
    let mut other = json.clone();
    other["connections"]["opened"] = serde_json::json!(48121);
    let items = compare_insights_csv(&rows, &other, "", None, false).items;
    assert_eq!(mismatched(&items), ["진단 CSV · 연결 방식 줄"]);
    let mut other = json.clone();
    other.as_object_mut().unwrap().remove("connections");
    let items = compare_insights_csv(&rows, &other, "", None, false).items;
    assert_eq!(mismatched(&items), ["진단 CSV · 진단 줄"]);

    // 파일에는 블록이 없고 리포트에는 있다.
    report.connections = None;
    let rows = parse_csv(&handicap_controller::export::report_to_insights_csv(
        &report,
    ))
    .unwrap();
    let items = compare_insights_csv(&rows, &json, "", None, false).items;
    assert_eq!(mismatched(&items), ["진단 CSV · 연결 방식 줄"]);
    assert_eq!(item(&items, "진단 CSV · 연결 방식 줄").measured, 2.0);

    // 응답 시간 기준이 없어도 연결 방식 블록은 따로 맞댄다.
    report.latency_basis = None;
    report.connections = Some(per_iteration(Some(48120)));
    let rows = parse_csv(&handicap_controller::export::report_to_insights_csv(
        &report,
    ))
    .unwrap();
    let items = compare_insights_csv(&rows, &wire(&report), "", None, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["진단 CSV · 진단 줄", "진단 CSV · 연결 방식 줄"]);
    all_match(&items);
}

fn per_iteration(opened: Option<u64>) -> handicap_controller::connection_mode::ConnectionsReport {
    handicap_controller::connection_mode::ConnectionsReport {
        mode: "per_iteration".into(),
        opened,
    }
}

fn mismatched(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter(|i| i.verdict != Verdict::Match)
        .map(|i| i.label.as_str())
        .collect()
}

#[test]
fn real_comparison_to_insights_csv_matches_verify() {
    use handicap_verify::exports::parse_csv;
    use handicap_verify::exports_insights::compare_compare_insights_csv;
    let ids = [
        "01HX00000000000000000000A1",
        "01HX00000000000000000000A2",
        "01HX00000000000000000000A3",
    ];
    let full = insight_fixture();
    let mut reports = vec![export_fixture(), export_fixture(), export_fixture()];
    reports[0].insights = insights_of(&full);
    reports[2].insights = insights_of(&full[..1]);
    reports[1].latency_basis = None;
    for (r, id) in reports.iter_mut().zip(ids) {
        r.run.id = id.to_string();
    }
    let run_ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
    let jsons: Vec<serde_json::Value> = reports.iter().map(wire).collect();

    let bytes = handicap_controller::export::comparison_to_insights_csv(&reports);
    let rows = parse_csv(&bytes).expect("컨트롤러가 낸 비교 진단 CSV를 읽는다");
    let items = compare_compare_insights_csv(&rows, &jsons, &run_ids, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "비교 진단 CSV · 진단 줄",
            "비교 진단 CSV · 응답 시간 기준 줄"
        ]
    );
    all_match(&items);
    // 머리글 1줄 + 진단 줄 (3 + 0 + 1) = 4, 칸 24개(run_id 포함)씩.
    assert_eq!(items[0].cells, Some(24 * (1 + 4)));
    assert_eq!(items[0].cells, Some(120));
    // 끝 블록: 머리글 1줄 + run 3줄, 칸 2개씩.
    assert_eq!(items[1].cells, Some(8));

    // 되돌려 확인: 셋째 run의 진단 칸 하나.
    let mut other = jsons.clone();
    other[2]["insights"][0]["pct"] = serde_json::json!(0.26);
    let items = compare_compare_insights_csv(&rows, &other, &run_ids, false).items;
    assert_eq!(items[0].verdict, Verdict::Mismatch);
    assert_eq!(items[0].measured, 1.0);

    // 되돌려 확인: 둘째 run의 응답 시간 기준.
    let mut other = jsons.clone();
    other[1]["latency_basis"] = serde_json::json!({ "selected": "body" });
    let items = compare_compare_insights_csv(&rows, &other, &run_ids, false).items;
    assert_eq!(items[1].verdict, Verdict::Mismatch);
    assert_eq!(items[1].measured, 1.0);

    // 연결 방식 블록: 응답 시간 기준 블록이 없어도 따로 맞댄다.
    for keep_basis in [true, false] {
        // `ReportJson`은 복제할 수 없어 와이어 글자에서 다시 읽는다.
        let mut reports: Vec<handicap_controller::report::ReportJson> = jsons
            .iter()
            .map(|j| serde_json::from_value(j.clone()).expect("ReportJson"))
            .collect();
        reports[1].connections = Some(handicap_controller::connection_mode::ConnectionsReport {
            mode: "reuse".into(),
            opened: Some(312),
        });
        reports[2].connections = Some(per_iteration(None));
        if !keep_basis {
            for r in &mut reports {
                r.latency_basis = None;
            }
        }
        let jsons: Vec<serde_json::Value> = reports.iter().map(wire).collect();
        let bytes = handicap_controller::export::comparison_to_insights_csv(&reports);
        let rows = parse_csv(&bytes).unwrap();
        let items = compare_compare_insights_csv(&rows, &jsons, &run_ids, false).items;
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        let mut want = vec!["비교 진단 CSV · 진단 줄"];
        if keep_basis {
            want.push("비교 진단 CSV · 응답 시간 기준 줄");
        }
        want.push("비교 진단 CSV · 연결 방식 줄");
        assert_eq!(labels, want);
        all_match(&items);
        // 머리글 1줄 + run 3줄, 칸 3개씩.
        assert_eq!(items.last().unwrap().cells, Some(12));

        let mut other = jsons.clone();
        other[1]["connections"]["opened"] = serde_json::json!(313);
        let items = compare_compare_insights_csv(&rows, &other, &run_ids, false).items;
        assert_eq!(mismatched(&items), ["비교 진단 CSV · 연결 방식 줄"]);
        assert_eq!(items.last().unwrap().measured, 1.0);
    }
}

#[test]
fn real_report_to_csv_matches_verify() {
    use handicap_verify::exports::{compare_csv, parse_csv};
    let report = export_fixture();
    let bytes = handicap_controller::export::report_to_csv(&report);
    let text = std::str::from_utf8(&bytes).unwrap();
    // 통과한 요청이 없는 스텝(건수 = 오류 수)의 줄은 통계 칸이 비어 끝나고, `*` 줄에는 60초로 자른 최대가 있다.
    assert!(
        text.contains("\n01HX0000000000000000000012,10,10,,,,,,,,,\n"),
        "{text}"
    );
    assert!(
        text.contains("\n*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,60000.000,1.234,true\n"),
        "{text}"
    );
    let rows = parse_csv(&bytes).expect("컨트롤러가 낸 CSV를 읽는다");
    let json = serde_json::to_value(&report).unwrap();
    let items = compare_csv(&rows, &json, "", true, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "CSV · 스텝 표와 전체 줄",
            "CSV · 실패 종류 묶음",
            "CSV · 준비 스텝 블록",
            "CSV · 응답 시간 기준 줄",
            "CSV · 전체 줄의 최대",
            "CSV · 전체 줄의 잘림 표시",
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }

    // 리포트 쪽 값 하나를 바꾸면 그 묶음이 불일치다.
    let mut other = json.clone();
    other["steps"][0]["count"] = serde_json::json!(json["steps"][0]["count"].as_u64().unwrap() + 1);
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(items[0].verdict, Verdict::Mismatch);
    assert_eq!(items[0].measured, 1.0);
    let mut other = json.clone();
    other["setup"]["steps"][0]["p95_ms"] = serde_json::json!(59_999);
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(items[2].verdict, Verdict::Mismatch);

    // 실패 종류 묶음: 건수 칸 + 머리글 3칸이 실제 파일과 맞고, 건수 하나를 바꾸면 그 묶음만 불일치다.
    assert!(
        text.contains(
            "\n\nstep_id,failure_kind,count\n\
             01HX0000000000000000000011,body_check,2\n\
             01HX0000000000000000000011,http_status,1\n\
             01HX0000000000000000000012,not_recorded,\n\n"
        ),
        "{text}"
    );
    let items = compare_csv(&rows, &json, "", true, false).items;
    assert_eq!(items[1].cells, Some(3 + 3));
    let mut other = json.clone();
    other["steps"][0]["failure_kinds"]["http_status"] = serde_json::json!(2);
    let items = compare_csv(&rows, &other, "", true, false).items;
    let bad: Vec<&str> = items
        .iter()
        .filter(|i| i.verdict != Verdict::Match)
        .map(|i| i.label.as_str())
        .collect();
    assert_eq!(bad, ["CSV · 실패 종류 묶음"]);
    // 되돌려 확인: 둘째 스텝에도 키를 주면 파일의 `not_recorded` 줄이 리포트에 없는 줄이 된다.
    let mut other = json.clone();
    other["steps"][1]["failure_kinds"] = serde_json::json!({ "timeout": 10 });
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(items[1].verdict, Verdict::Mismatch);

    // 연결 방식 블록: 응답 시간 기준 줄 바로 뒤의 줄 하나. 새 연결 수를 모르면 빈칸끼리 맞댄다.
    let with_connection_labels = [
        "CSV · 스텝 표와 전체 줄",
        "CSV · 실패 종류 묶음",
        "CSV · 준비 스텝 블록",
        "CSV · 응답 시간 기준 줄",
        "CSV · 연결 방식 줄",
        "CSV · 전체 줄의 최대",
        "CSV · 전체 줄의 잘림 표시",
    ];
    for opened in [Some(48120), None] {
        let mut report = export_fixture();
        report.connections = Some(per_iteration(opened));
        let rows = parse_csv(&handicap_controller::export::report_to_csv(&report)).unwrap();
        let json = serde_json::to_value(&report).unwrap();
        let items = compare_csv(&rows, &json, "", true, false).items;
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, with_connection_labels);
        all_match(&items);
        assert_eq!(item(&items, "CSV · 연결 방식 줄").cells, Some(2));
    }

    let mut report = export_fixture();
    report.connections = Some(per_iteration(Some(48120)));
    let rows = parse_csv(&handicap_controller::export::report_to_csv(&report)).unwrap();
    let json = serde_json::to_value(&report).unwrap();
    let mut other = json.clone();
    other["connections"]["opened"] = serde_json::json!(48121);
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(mismatched(&items), ["CSV · 연결 방식 줄"]);
    let mut other = json.clone();
    other.as_object_mut().unwrap().remove("connections");
    let items = compare_csv(&rows, &other, "", true, false).items;
    assert_eq!(mismatched(&items), ["CSV · 스텝 표와 전체 줄"]);

    // 파일에는 블록이 없고 리포트에는 있다.
    report.connections = None;
    let rows = parse_csv(&handicap_controller::export::report_to_csv(&report)).unwrap();
    let items = compare_csv(&rows, &json, "", true, false).items;
    assert_eq!(mismatched(&items), ["CSV · 연결 방식 줄"]);
    assert_eq!(item(&items, "CSV · 연결 방식 줄").measured, 2.0);

    // 응답 시간 기준이 없어도 연결 방식 블록은 따로 맞댄다.
    report.latency_basis = None;
    report.connections = Some(per_iteration(Some(48120)));
    let rows = parse_csv(&handicap_controller::export::report_to_csv(&report)).unwrap();
    let json = serde_json::to_value(&report).unwrap();
    let items = compare_csv(&rows, &json, "", true, false).items;
    assert!(items.iter().any(|i| i.label == "CSV · 연결 방식 줄"));
    all_match(&items);
}

#[test]
fn real_comparison_to_csv_matches_verify() {
    use handicap_controller::report::ReportJson;
    use handicap_verify::exports::parse_csv;
    use handicap_verify::exports_compare::{
        BUNDLE_BASIS, BUNDLE_SUMMARY_CHANGES, BUNDLE_SUMMARY_VALUES, compare_compare_csv, csv_label,
    };
    let base_json = serde_json::to_value(export_fixture()).unwrap();
    let ids = [
        "01HX00000000000000000000A1",
        "01HX00000000000000000000A2",
        "01HX00000000000000000000A3",
    ];
    // ⓐ 그대로(잘림) ⓑ 잘리지 않음(p95 +1,000) ⓒ ⓐ에서 p95만 +2,000(잘림)
    let mut jsons = vec![base_json.clone(), base_json.clone(), base_json.clone()];
    jsons[1]["summary"]["stats"]["max_us"] = serde_json::json!(50_000_000);
    jsons[1]["summary"]["stats"]["capped"] = serde_json::json!(false);
    jsons[1]["summary"]["stats"]["p95_us"] = serde_json::json!(6_000);
    jsons[2]["summary"]["stats"]["p95_us"] = serde_json::json!(7_000);
    for (j, id) in jsons.iter_mut().zip(ids) {
        j["run"]["id"] = serde_json::json!(id);
    }
    let reports: Vec<ReportJson> = jsons
        .iter()
        .map(|j| serde_json::from_value(j.clone()).expect("ReportJson"))
        .collect();
    let run_ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();

    for base in 0..3 {
        let bytes = handicap_controller::export::comparison_to_csv(&reports, base);
        let rows = parse_csv(&bytes).expect("컨트롤러가 낸 비교 CSV를 읽는다");
        let (out, _) = compare_compare_csv(&rows, &jsons, &run_ids, base, false);
        assert!(!out.items.is_empty(), "기준 {base}: 줄이 없음");
        for i in &out.items {
            assert_eq!(
                i.verdict,
                Verdict::Match,
                "기준 {base}: {} (값 {}, 세부 {:?})",
                i.label,
                i.measured,
                i.details
            );
        }
    }

    // 리포트 쪽 값 하나를 바꾸면 값 묶음과 변화율 묶음이 불일치다.
    let bytes = handicap_controller::export::comparison_to_csv(&reports, 0);
    let rows = parse_csv(&bytes).unwrap();
    let mut other = jsons.clone();
    other[1]["summary"]["stats"]["p95_us"] = serde_json::json!(6_001);
    let (out, _) = compare_compare_csv(&rows, &other, &run_ids, 0, false);
    for name in [BUNDLE_SUMMARY_VALUES, BUNDLE_SUMMARY_CHANGES] {
        let label = csv_label(0, name);
        assert_eq!(
            item(&out.items, &label).verdict,
            Verdict::Mismatch,
            "{label}"
        );
    }

    // 연결 방식 두 줄은 「기준 줄」 묶음이다. 기준 블록이 없어도 그 묶음이 생긴다.
    for keep_basis in [true, false] {
        let mut jsons = jsons.clone();
        add_connections(&mut jsons, keep_basis);
        let reports: Vec<ReportJson> = jsons
            .iter()
            .map(|j| serde_json::from_value(j.clone()).expect("ReportJson"))
            .collect();
        for base in 0..3 {
            let bytes = handicap_controller::export::comparison_to_csv(&reports, base);
            let rows = parse_csv(&bytes).unwrap();
            let (out, _) = compare_compare_csv(&rows, &jsons, &run_ids, base, false);
            for i in &out.items {
                assert_eq!(
                    i.verdict,
                    Verdict::Match,
                    "기준 {base} {keep_basis}: {} {:?}",
                    i.label,
                    i.details
                );
            }
            item(&out.items, &csv_label(base, BUNDLE_BASIS));
        }
        let bytes = handicap_controller::export::comparison_to_csv(&reports, 0);
        let rows = parse_csv(&bytes).unwrap();
        let mut other = jsons.clone();
        other[1]["connections"]["opened"] = serde_json::json!(313);
        let (out, _) = compare_compare_csv(&rows, &other, &run_ids, 0, false);
        let bad: Vec<&str> = out
            .items
            .iter()
            .filter(|i| i.verdict != Verdict::Match)
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(bad, [csv_label(0, BUNDLE_BASIS)]);
    }
}

#[test]
fn real_comparison_to_xlsx_matches_verify() {
    use handicap_controller::report::ReportJson;
    use handicap_verify::exports_compare_xlsx::{
        BUNDLE_X_RUNS, BUNDLE_X_SETUP_CHANGES, BUNDLE_X_SETUP_VALUES, BUNDLE_X_SHEETS,
        BUNDLE_X_STATS_CHANGES, BUNDLE_X_STATS_VALUES, BUNDLE_X_STEPS_CHANGES,
        BUNDLE_X_STEPS_VALUES, BUNDLE_X_SUMMARY_CHANGES, BUNDLE_X_SUMMARY_VALUES,
        compare_compare_xlsx, xlsx_label,
    };
    use handicap_verify::exports_insights::BUNDLE_X_INSIGHTS;
    use handicap_verify::xlsx_read::{COMPARE_READ_SHEETS, XCell, read_xlsx_sheets};
    let base_json = serde_json::to_value(export_fixture()).unwrap();
    let ids = [
        "01HX00000000000000000000A1",
        "01HX00000000000000000000A2",
        "01HX00000000000000000000A3",
    ];
    // ⓐ 그대로(잘림) ⓑ 잘리지 않음(p95 +1,000, 이름 「둘째」) ⓒ ⓐ에서 p95만 +2,000(잘림), 준비 구간 없음
    let mut jsons = [base_json.clone(), base_json.clone(), base_json.clone()];
    jsons[1]["summary"]["stats"]["max_us"] = serde_json::json!(50_000_000);
    jsons[1]["summary"]["stats"]["capped"] = serde_json::json!(false);
    jsons[1]["summary"]["stats"]["p95_us"] = serde_json::json!(6_000);
    jsons[1]["run"]["label"] = serde_json::json!("둘째");
    jsons[2]["summary"]["stats"]["p95_us"] = serde_json::json!(7_000);
    jsons[2].as_object_mut().unwrap().remove("setup");
    let full = insight_fixture();
    jsons[0]["insights"] = serde_json::json!(full);
    jsons[1]["insights"] = serde_json::json!([]);
    jsons[2]["insights"] = serde_json::json!(full[..1]);
    for (j, id) in jsons.iter_mut().zip(ids) {
        j["run"]["id"] = serde_json::json!(id);
    }
    let reports: Vec<ReportJson> = jsons
        .iter()
        .map(|j| serde_json::from_value(j.clone()).expect("ReportJson"))
        .collect();
    let wired: Vec<serde_json::Value> = reports.iter().map(wire).collect();
    let run_ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
    let expected_names = [
        BUNDLE_X_SHEETS,
        BUNDLE_X_SUMMARY_VALUES,
        BUNDLE_X_SUMMARY_CHANGES,
        BUNDLE_X_STEPS_VALUES,
        BUNDLE_X_STEPS_CHANGES,
        BUNDLE_X_STATS_VALUES,
        BUNDLE_X_STATS_CHANGES,
        BUNDLE_X_SETUP_VALUES,
        BUNDLE_X_SETUP_CHANGES,
        BUNDLE_X_RUNS,
        BUNDLE_X_INSIGHTS,
    ];

    for base in 0..3 {
        let bytes = handicap_controller::export::comparison_to_xlsx(&reports, base);
        let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS)
            .expect("컨트롤러가 낸 비교 XLSX를 읽는다");
        assert_eq!(
            book.names,
            [
                "Summary",
                "Steps",
                "Step stats",
                "Setup",
                "Runs",
                "Insights"
            ],
            "기준 {base}"
        );
        let (out, _) = compare_compare_xlsx(&book, &wired, &run_ids, base, false);
        let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
        let want: Vec<String> = expected_names.iter().map(|n| xlsx_label(base, n)).collect();
        assert_eq!(labels, want, "기준 {base}: 줄 라벨");
        for i in &out.items {
            assert_eq!(
                i.verdict,
                Verdict::Match,
                "기준 {base}: {} (값 {}, 세부 {:?})",
                i.label,
                i.measured,
                i.details
            );
        }
        // 머리글 1줄 + 진단 줄 (3 + 0 + 1) = 4, 칸 24개(run_id 포함)씩.
        let sheet = item(&out.items, &xlsx_label(base, BUNDLE_X_INSIGHTS));
        assert_eq!(sheet.cells, Some(24 * (1 + 4)), "기준 {base}");
        assert_eq!(sheet.cells, Some(120), "기준 {base}");
    }

    // 되돌려 확인: 셋째 run의 진단 값 하나만 바꾸면 진단 시트 줄만 불일치다.
    let bytes = handicap_controller::export::comparison_to_xlsx(&reports, 0);
    let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
    let mut other = wired.clone();
    other[2]["insights"][0]["value"] = serde_json::json!(972.0979928970338);
    let (out, _) = compare_compare_xlsx(&book, &other, &run_ids, 0, false);
    let sheet = item(&out.items, &xlsx_label(0, BUNDLE_X_INSIGHTS));
    assert_eq!(sheet.verdict, Verdict::Mismatch);
    assert_eq!(sheet.measured, 1.0);

    // 기준 0: ⓐ·ⓑ·ⓒ 가운데 ⓐ가 기준 — max_ms 줄의 변화 칸(run 2 쪽 `▼ —`, run 3 쪽 `—`)을 통합 문서에서 직접 읽는다.
    let bytes = handicap_controller::export::comparison_to_xlsx(&reports, 0);
    let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
    let sheet = &book.sheets["Summary"];
    let text_at = |r: u32, c: u32| match sheet.cells.get(&(r, c)) {
        Some(XCell::Text(t)) => Some(t.clone()),
        _ => None,
    };
    let col_of = |header: String| {
        (0..64u32)
            .find(|c| text_at(0, *c).as_deref() == Some(header.as_str()))
            .unwrap_or_else(|| panic!("머리글 {header} 없음"))
    };
    let max_row = (1..64u32)
        .find(|r| text_at(*r, 0).as_deref() == Some("max_ms"))
        .expect("max_ms 줄");
    assert_eq!(
        text_at(max_row, col_of(format!("\u{0394}% {}", ids[1]))).as_deref(),
        Some("▼ —")
    );
    assert_eq!(
        text_at(max_row, col_of(format!("\u{0394}% {}", ids[2]))).as_deref(),
        Some("—")
    );

    let mismatched = |out: &handicap_verify::exports::Compared| -> Vec<String> {
        out.items
            .iter()
            .filter(|i| i.verdict == Verdict::Mismatch)
            .map(|i| i.label.clone())
            .collect()
    };

    // 기준 1(ⓑ)의 문서: 리포트 쪽 ⓑ의 p95를 바꾸면 요약 값·변화 글자 둘만 불일치다.
    let bytes = handicap_controller::export::comparison_to_xlsx(&reports, 1);
    let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
    let mut other = wired.clone();
    other[1]["summary"]["stats"]["p95_us"] = serde_json::json!(6_001);
    let (out, _) = compare_compare_xlsx(&book, &other, &run_ids, 1, false);
    assert_eq!(
        mismatched(&out),
        [
            xlsx_label(1, BUNDLE_X_SUMMARY_VALUES),
            xlsx_label(1, BUNDLE_X_SUMMARY_CHANGES)
        ]
    );

    // ⓐ의 이름만 바꾸면 run 목록 시트만 불일치다.
    let bytes = handicap_controller::export::comparison_to_xlsx(&reports, 0);
    let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
    let mut other = wired.clone();
    other[0]["run"]["label"] = serde_json::json!("x");
    let (out, _) = compare_compare_xlsx(&book, &other, &run_ids, 0, false);
    assert_eq!(mismatched(&out), [xlsx_label(0, BUNDLE_X_RUNS)]);

    // 연결 방식: ⓐ 없음 ⓑ 이어 쓰기 312 ⓒ 새 연결(수 모름). 기준 블록이 없어도 따로 맞댄다.
    for keep_basis in [true, false] {
        let mut jsons = jsons.clone();
        add_connections(&mut jsons, keep_basis);
        let reports: Vec<ReportJson> = jsons
            .iter()
            .map(|j| serde_json::from_value(j.clone()).expect("ReportJson"))
            .collect();
        let wired: Vec<serde_json::Value> = reports.iter().map(wire).collect();
        for base in 0..3 {
            let bytes = handicap_controller::export::comparison_to_xlsx(&reports, base);
            let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
            let (out, _) = compare_compare_xlsx(&book, &wired, &run_ids, base, false);
            assert!(
                mismatched(&out).is_empty(),
                "기준 {base} {keep_basis}: {:?}",
                out.items.iter().map(|i| &i.details).collect::<Vec<_>>()
            );
        }
        let bytes = handicap_controller::export::comparison_to_xlsx(&reports, 0);
        let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
        let mut other = wired.clone();
        other[1]["connections"]["opened"] = serde_json::json!(313);
        let (out, _) = compare_compare_xlsx(&book, &other, &run_ids, 0, false);
        assert_eq!(mismatched(&out), [xlsx_label(0, BUNDLE_X_RUNS)]);
    }
}

/// 비교 시험의 연결 방식: 첫 run은 `connections` 없음, 둘째는 이어 쓰기 312, 셋째는 새 연결(수 모름).
/// `keep_basis`가 거짓이면 세 run 모두 `latency_basis`·`basis`를 뺀다.
fn add_connections(jsons: &mut [serde_json::Value], keep_basis: bool) {
    jsons[1]["connections"] = serde_json::json!({ "mode": "reuse", "opened": 312 });
    jsons[2]["connections"] = serde_json::json!({ "mode": "per_iteration", "opened": null });
    if !keep_basis {
        for j in jsons {
            let o = j.as_object_mut().unwrap();
            o.remove("latency_basis");
            o.remove("basis");
        }
    }
}

/// (run 전체 기준, 유지 구간 기준)
fn xlsx_fixtures() -> (
    handicap_controller::report::ReportJson,
    handicap_controller::report::ReportJson,
) {
    let stats = |max_us: u64, capped: bool| {
        serde_json::json!({
            "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
            "p95_us": 5000, "p99_us": 6000, "max_us": max_us, "stdev_us": 1234,
            "capped": capped
        })
    };
    let step = |id: &str, count: u64, error_count: u64| {
        serde_json::json!({
            "step_id": id, "count": count, "error_count": error_count,
            "status_counts": {}, "p50_ms": 2, "p95_ms": 5, "p99_ms": 6,
            "stats": stats(7001, false), "loop_breakdown": []
        })
    };
    let (s1, s2) = ("01HX0000000000000000000011", "01HX0000000000000000000012");
    let build = |selected: &str,
                 count: u64,
                 errors: u64,
                 rps: f64,
                 duration: u64,
                 max_us: u64,
                 capped: bool,
                 steps: [serde_json::Value; 2],
                 windows: Vec<serde_json::Value>,
                 distribution: serde_json::Value| {
        serde_json::from_value::<handicap_controller::report::ReportJson>(serde_json::json!({
            "run": {
                "id": "01HX0000000000000000000001", "scenario_id": "01HX0000000000000000000002",
                "status": "completed", "profile": {}, "env": {},
                "started_at": 1000, "ended_at": 4000, "created_at": 1000
            },
            "scenario_yaml": "",
            "summary": {
                "count": count, "errors": errors, "rps": rps, "duration_seconds": duration,
                "mean_ms": 2, "p50_ms": 2, "p95_ms": 5, "p99_ms": 6,
                "stats": stats(max_us, capped)
            },
            "windows": windows,
            "steps": steps,
            "status_distribution": distribution,
            "if_breakdown": [{
                "step_id": "01HX0000000000000000000031",
                "branches": [{ "branch": "then", "count": 4 }, { "branch": "none", "count": 1 }]
            }],
            "insights": insight_fixture(),
            "validity": {
                "level": "limited",
                "reasons": [
                    { "kind": "a", "severity": "info" },
                    { "kind": "b", "severity": "info" }
                ]
            },
            "basis": {
                "selected": selected, "default": "steady", "state": "measured",
                "config": { "ramp_seconds": 1, "hold_seconds": 2, "discard_seconds": 0 },
                "window": {
                    "start_ms": 1_700_000_001_000_i64, "end_ms": 1_700_000_003_000_i64,
                    "measured_seconds": 2
                },
                "t0_estimated": false, "dropped_whole_run": false
            },
            "sample": { "selected": "passed", "default": "passed", "split": true },
            "latency_basis": { "selected": "body" },
            "setup": {
                "ok": 5, "failed": 1, "interrupted": 0,
                "steps": [{
                    "step_id": "01HX0000000000000000000021", "count": 6, "errors": 1,
                    "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                    "status_counts": { "0": 1, "200": 5 }, "failure_kinds": { "timeout": 1 }
                }]
            }
        }))
        .expect("픽스처가 ReportJson으로 읽힌다")
    };
    let w0 = serde_json::json!({
        "ts_second": 1_700_000_000_i64, "step_id": s1, "count": 20, "error_count": 3,
        "status_counts": {}, "p50_ms": 2, "p95_ms": 5, "p99_ms": 70_000,
        "mean_us": 2500, "capped": false
    });
    let w1 = serde_json::json!({
        "ts_second": 1_700_000_000_i64, "step_id": s2, "count": 10, "error_count": 10,
        "status_counts": {}, "p50_ms": 0, "p95_ms": 0, "p99_ms": 0
    });
    let w2 = serde_json::json!({
        "ts_second": 1_700_000_001_i64, "step_id": s1, "count": 5, "error_count": 0,
        "status_counts": {}, "p50_ms": 1, "p95_ms": 2, "p99_ms": 3, "capped": true
    });
    let keyed = |mut s: serde_json::Value, kinds: serde_json::Value| {
        s["failure_kinds"] = kinds;
        s
    };
    let whole = build(
        "whole",
        30,
        13,
        10.5,
        3,
        60_000_000,
        true,
        [
            keyed(
                step(s1, 20, 3),
                serde_json::json!({ "body_check": 2, "timeout": 1 }),
            ),
            step(s2, 10, 10),
        ],
        vec![w0, w1, w2.clone()],
        serde_json::json!({ "200": 17, "500": 13 }),
    );
    let steady = build(
        "steady",
        12,
        2,
        6.0,
        2,
        7_001,
        false,
        [
            keyed(step(s1, 8, 1), serde_json::json!({ "body_check": 1 })),
            step(s2, 4, 1),
        ],
        vec![w2],
        serde_json::json!({ "200": 10, "500": 2 }),
    );
    (whole, steady)
}

#[test]
fn real_report_to_xlsx_matches_verify() {
    use handicap_verify::compare::SecondFrame;
    use handicap_verify::exports_xlsx::compare_xlsx;
    use handicap_verify::xlsx_read::read_xlsx;
    let (whole, steady) = xlsx_fixtures();
    let frame = SecondFrame {
        base: 1_700_000_000,
        span: 1_699_999_940..=1_700_000_061,
    };
    let (jw, js) = (wire(&whole), wire(&steady));

    let bytes = handicap_controller::export::report_to_xlsx(&whole, Some(&steady));
    let book = read_xlsx(&bytes).expect("컨트롤러가 낸 XLSX를 읽는다");
    assert_eq!(
        book.names,
        [
            "Summary",
            "Steps",
            "FailureKinds",
            "Setup",
            "Windows",
            "Status",
            "Branches",
            "Insights",
            "Other basis"
        ]
    );
    let items = compare_xlsx(&book, &jw, Some(&js), Some(&frame), "whole", true, false).items;
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 XLSX · 시트 구성",
            "run 전체 기준 XLSX · 요약 시트",
            "run 전체 기준 XLSX · 스텝 시트",
            "run 전체 기준 XLSX · 실패 종류 시트",
            "run 전체 기준 XLSX · 준비 스텝 시트",
            "run 전체 기준 XLSX · 초별 값 시트",
            "run 전체 기준 XLSX · 상태 코드 시트",
            "run 전체 기준 XLSX · 분기 시트",
            "run 전체 기준 XLSX · 진단 시트",
            "run 전체 기준 XLSX · 다른 기준 시트",
            "run 전체 기준 XLSX · 전체 줄의 최대",
            "run 전체 기준 XLSX · 전체 줄의 잘림 표시",
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }
    // 머리글 1줄 + 진단 3줄, 칸 23개씩. 셋째 진단의 빈 글자 칸(`metric: ""`)은 빈 칸으로 맞는다.
    let sheet = item(&items, "run 전체 기준 XLSX · 진단 시트");
    assert_eq!(sheet.cells, Some(23 * (1 + 3)));
    assert_eq!(sheet.cells, Some(92));

    // 되돌려 확인: 첫 진단의 count 하나만 바꾸면 진단 시트 줄만 불일치다.
    let mut r = jw.clone();
    r["insights"][0]["count"] = serde_json::json!(8);
    let items = compare_xlsx(&book, &r, Some(&js), Some(&frame), "whole", true, false).items;
    let sheet = item(&items, "run 전체 기준 XLSX · 진단 시트");
    assert_eq!(sheet.verdict, Verdict::Mismatch);
    assert_eq!(sheet.measured, 1.0);

    // 유지 구간 기준 파일: 다른 기준 시트가 run 전체 값을 담는다.
    let bytes = handicap_controller::export::report_to_xlsx(&steady, Some(&whole));
    let book_s = read_xlsx(&bytes).unwrap();
    let items = compare_xlsx(
        &book_s,
        &js,
        Some(&jw),
        Some(&frame),
        "steady",
        false,
        false,
    )
    .items;
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }

    // 리포트 쪽 값 하나를 바꾸면 그 묶음만 불일치다.
    let only_bad = |report: &serde_json::Value, other: &serde_json::Value, label: &str| {
        let items = compare_xlsx(
            &book,
            report,
            Some(other),
            Some(&frame),
            "whole",
            true,
            false,
        )
        .items;
        let bad: Vec<&str> = items
            .iter()
            .filter(|i| i.verdict != Verdict::Match)
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(bad, [label]);
    };
    let mut r = jw.clone();
    let rps = r["summary"]["rps"].as_f64().unwrap();
    r["summary"]["rps"] = serde_json::json!(f64::from_bits(rps.to_bits() + 1));
    only_bad(&r, &js, "run 전체 기준 XLSX · 요약 시트");
    let mut r = jw.clone();
    r["windows"][0]["p99_ms"] = serde_json::json!(59_999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 초별 값 시트");
    let mut r = jw.clone();
    r["status_distribution"]["200"] =
        serde_json::json!(r["status_distribution"]["200"].as_u64().unwrap() + 1);
    only_bad(&r, &js, "run 전체 기준 XLSX · 상태 코드 시트");
    let mut r = jw.clone();
    r["if_breakdown"][0]["branches"][0]["count"] = serde_json::json!(999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 분기 시트");
    let mut r = jw.clone();
    r["setup"]["steps"][0]["status_counts"]["200"] = serde_json::json!(999);
    only_bad(&r, &js, "run 전체 기준 XLSX · 준비 스텝 시트");
    let mut o = js.clone();
    o["steps"][0]["count"] = serde_json::json!(o["steps"][0]["count"].as_u64().unwrap() + 1);
    only_bad(&jw, &o, "run 전체 기준 XLSX · 다른 기준 시트");
    // 실패 종류 시트: 머리글 5칸 + 줄 셋(`not_recorded` 포함)의 건수 칸.
    let items = compare_xlsx(&book, &jw, Some(&js), Some(&frame), "whole", true, false).items;
    assert_eq!(
        item(&items, "run 전체 기준 XLSX · 실패 종류 시트").cells,
        Some(5 + 3)
    );
    let mut r = jw.clone();
    r["steps"][0]["failure_kinds"]["timeout"] = serde_json::json!(2);
    only_bad(&r, &js, "run 전체 기준 XLSX · 실패 종류 시트");

    // 연결 방식 두 줄: 요약 시트가 맞댄다. 새 연결 수를 모르면 빈 칸끼리 맞고, 응답 시간 기준과 서로
    // 기대지 않는다.
    for (opened, has_basis) in [
        (Some(48120), true),
        (None, true),
        (Some(48120), false),
        (None, false),
    ] {
        let (mut whole, mut steady) = xlsx_fixtures();
        for r in [&mut whole, &mut steady] {
            r.connections = Some(per_iteration(opened));
            if !has_basis {
                r.latency_basis = None;
            }
        }
        let (jw, js) = (wire(&whole), wire(&steady));
        let bytes = handicap_controller::export::report_to_xlsx(&whole, Some(&steady));
        let book = read_xlsx(&bytes).unwrap();
        let run = |report: &serde_json::Value| {
            compare_xlsx(&book, report, Some(&js), Some(&frame), "whole", true, false).items
        };
        let items = run(&jw);
        for i in &items {
            assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
        }
        let summary = "run 전체 기준 XLSX · 요약 시트";
        let mut r = jw.clone();
        r["connections"]["mode"] = serde_json::json!("reuse");
        let items = run(&r);
        assert_eq!(mismatched(&items), [summary]);
        assert_eq!(item(&items, summary).measured, 1.0);
        let mut r = jw.clone();
        r["connections"]["opened"] = serde_json::json!(48121);
        assert_eq!(mismatched(&run(&r)), [summary]);
        // 파일에는 두 줄이 있고 리포트에는 블록이 없다.
        let mut r = jw.clone();
        r.as_object_mut().unwrap().remove("connections");
        let items = run(&r);
        assert_eq!(mismatched(&items), [summary]);
        assert_eq!(item(&items, summary).measured, 2.0);
    }
}
