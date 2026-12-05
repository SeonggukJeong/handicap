//! 짧은 판: 정답 서버 기록과 Handicap 리포트를 실제로 맞댄다(커밋 게이트·CI).

use std::path::PathBuf;

#[test]
fn structure_yaml_parses_in_engine() {
    use handicap_verify::cases::{scenario_yaml, structure_cases};
    let addr: std::net::SocketAddr = "127.0.0.1:9".parse().unwrap();
    for c in structure_cases() {
        let y = scenario_yaml(&c, addr, "S");
        let sc = handicap_engine::Scenario::from_yaml(&y)
            .unwrap_or_else(|e| panic!("{}: {e}\n{y}", c.id));
        let s = c.structure.as_ref().unwrap();
        let has_setup = s.steps.iter().any(|st| st.setup);
        assert_eq!(sc.setup.is_some(), has_setup, "{}", c.id);
    }
}

use handicap_verify::cases::{Suite, suite};
use handicap_verify::compare::{CaseOutcome, Item, Verdict, compare_case};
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
    }
}

fn item<'a>(items: &'a [Item], label: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.label == label)
        .unwrap_or_else(|| panic!("항목 {label} 없음"))
}

#[tokio::test(flavor = "multi_thread")]
async fn short_suite_matches_truth() {
    let controller = PathBuf::from(env!("CARGO_BIN_EXE_controller"));
    let worker = worker_bin_path().await;
    let target = Target::spawn(&controller, &worker).await.unwrap();
    let result = run_suite(&target, Suite::Short, true).await;
    drop(target);
    let r = result.unwrap();

    let ids: Vec<&str> = r.cases.iter().map(|c| c.id).collect();
    assert_eq!(ids, ["fixed", "errors", "timeout"]);
    assert_eq!(r.suite, Suite::Short);

    for c in &r.cases {
        assert!(!compared(c).is_empty(), "{}: 항목이 없음", c.id);
        let prefixes: &[&str] = if c.id == "errors" {
            &["통과한 요청 ", "실패한 요청 ", "모든 요청 "]
        } else {
            &[""]
        };
        for p in prefixes {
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
}
