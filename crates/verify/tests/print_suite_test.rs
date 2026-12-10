use handicap_verify::cases::{Suite, crit_fail_case, crit_pass_case, suite};
use handicap_verify::tolerance::{Stat, Tolerances, default_edge_margin_ms};
use serde_json::json;

fn ids(kind: Suite) -> Vec<&'static str> {
    suite(kind).iter().map(|c| c.id).collect()
}

#[test]
fn print_suite_lists_26_cases() {
    assert_eq!(
        ids(Suite::Print),
        vec![
            "fixed",
            "mixed",
            "errors",
            "slow_body",
            "arrival",
            "submilli",
            "timeout",
            "conn_close",
            "steps",
            "loop",
            "loop_while",
            "branch",
            "parallel",
            "setup",
            "spread",
            "steady",
            "over60",
            "redirect",
            "fanout_rate",
            "crit_pass",
            "crit_fail",
            "cmp_change",
            "cmp_steps",
            "cmp_setup",
            "cmp_over60",
            "cmp_crit",
        ]
    );
}

#[test]
fn print_compare_cases_match_full() {
    let full = suite(Suite::Full);
    let print = suite(Suite::Print);
    let all_cmp_ids: Vec<_> = print
        .iter()
        .filter(|c| c.compare.is_some())
        .map(|c| c.id)
        .collect();
    assert_eq!(
        all_cmp_ids,
        vec![
            "cmp_change",
            "cmp_steps",
            "cmp_setup",
            "cmp_over60",
            "cmp_crit"
        ]
    );
    let cmps: Vec<_> = print
        .iter()
        .filter(|c| c.compare.is_some() && full.iter().any(|f| f.id == c.id))
        .collect();
    assert_eq!(cmps.len(), 4);
    let mut counts = Vec::new();
    for p in cmps {
        let f = full
            .iter()
            .find(|c| c.id == p.id)
            .expect("전체 판에 같은 id");
        let (pr, fr) = (p.compare.as_ref().unwrap(), f.compare.as_ref().unwrap());
        assert_eq!(pr.runs.len(), fr.runs.len(), "{}", p.id);
        counts.push(pr.runs.len());
        for (a, b) in pr.runs.iter().zip(fr.runs.iter()) {
            assert_eq!(a.profile, b.profile, "{}", p.id);
            assert_eq!(a.duration_secs, b.duration_secs, "{}", p.id);
        }
    }
    assert_eq!(counts, vec![3, 2, 3, 2]);
}

#[test]
fn print_cases_have_full_conditions() {
    let full = suite(Suite::Full);
    let print = suite(Suite::Print);
    let only_print: Vec<_> = print
        .iter()
        .filter(|c| !full.iter().any(|f| f.id == c.id))
        .map(|c| c.id)
        .collect();
    assert_eq!(only_print, vec!["crit_pass", "crit_fail", "cmp_crit"]);
    let own: Vec<_> = print
        .into_iter()
        .filter(|c| full.iter().any(|f| f.id == c.id))
        .collect();
    assert_eq!(own.len(), 23);
    for p in own {
        let f = full
            .iter()
            .find(|c| c.id == p.id)
            .expect("전체 판에 같은 id");
        assert_eq!(p.condition, f.condition, "{}", p.id); // 조건 글자(지연·VU·길이)가 같다
        assert_eq!(p.profile, f.profile, "{}", p.id);
        assert_eq!(p.duration_secs, f.duration_secs, "{}", p.id);
    }
}

#[test]
fn full_and_short_lists_unchanged() {
    assert_eq!(ids(Suite::Full).len(), 24);
    assert!(!ids(Suite::Full).iter().any(|i| i.starts_with("crit_")));
    assert!(!ids(Suite::Full).contains(&"cmp_crit"));
    assert_eq!(
        ids(Suite::Short),
        vec![
            "fixed",
            "errors",
            "timeout",
            "steps",
            "steady",
            "cmp_change",
            "fanout_vu"
        ]
    );
}

#[test]
fn cmp_crit_runs_share_criteria() {
    let c = handicap_verify::cases::cmp_crit_case();
    assert_eq!(c.id, "cmp_crit");
    assert_eq!(c.title, "합격 기준을 건 쌍");
    assert_eq!(c.tolerance_id, None);
    assert_eq!(
        c.condition,
        "run 1: a 10ms → b 80ms(10건 중 1건 500) · run 2: a 10ms → b 20ms · 합격 기준 3개(95% 50ms · 평균 30ms · 오류율 1%) · VU 5 · 5초"
    );
    let runs = &c.compare.as_ref().expect("비교 시험").runs;
    assert_eq!(runs.len(), 2);
    let want = json!({
        "vus": 5, "duration_seconds": 5, "latency_basis": "body",
        "criteria": {"max_p95_ms": 50, "max_mean_ms": 30, "max_error_rate": 0.01}
    });
    for r in runs {
        assert_eq!(r.profile, want);
        assert_eq!(r.duration_secs, 5);
        assert_eq!(r.condition, c.condition);
        let steps: Vec<_> = r
            .structure
            .as_ref()
            .unwrap()
            .steps
            .iter()
            .map(|d| (d.name, d.id))
            .collect();
        assert_eq!(
            steps,
            vec![
                ("a", "01HX0000000000000000000011"),
                ("b", "01HX0000000000000000000012")
            ]
        );
    }
    assert_eq!(c.profile, want); // 부모는 run 1의 것
    assert!(c.profile["criteria"].get("step_criteria").is_none()); // 스텝 기준을 걸면 덤벨의 기준 선이 사라진다(spec R27)
}

#[test]
fn print_uses_full_tolerances() {
    assert_eq!(
        default_edge_margin_ms(Suite::Print),
        default_edge_margin_ms(Suite::Full)
    );
    let p = format!("{:?}", Tolerances::for_os("macos", Suite::Print));
    let f = format!("{:?}", Tolerances::for_os("macos", Suite::Full));
    assert_eq!(p, f);
}

fn steps_of(id: &str) -> handicap_verify::cases::CaseSpec {
    suite(Suite::Full)
        .into_iter()
        .find(|c| c.id == id)
        .expect("전체 판에 steps")
}

#[test]
fn crit_cases_carry_spec_criteria() {
    let steps = steps_of("steps");
    let pass = crit_pass_case();
    let fail = crit_fail_case();
    assert_eq!(
        pass.profile["criteria"],
        json!({"max_error_rate": 0.5, "max_p95_ms": 5000, "min_rps": 1})
    );
    assert_eq!(
        fail.profile["criteria"],
        json!({
            "max_error_rate": 0.01, "max_p95_ms": 1, "max_mean_ms": 5000, "min_rps": 100000,
            "max_p50_ms": 5000, "max_p99_ms": 1, "max_max_ms": 1,
            "max_percentiles_ms": [{ "percentile": 90, "max_ms": 1 }],
            "max_4xx_count": 0, "max_5xx_count": 0,
            "step_criteria": [
                { "metric": "p95_ms", "op": "max", "threshold": 1, "target": "01HX0000000000000000000013" },
                { "metric": "error_rate", "op": "max", "threshold": 0.5, "target": "01HX0000000000000000000011" }
            ]
        })
    );
    assert_eq!(
        pass.condition,
        format!("{} · 합격 기준 3개", steps.condition)
    );
    assert_eq!(
        fail.condition,
        format!("{} · 합격 기준 12개", steps.condition)
    );
    assert_eq!(pass.title, "합격 기준 — 모두 지킴");
    assert_eq!(fail.title, "합격 기준 — 못 지킴");
    for c in [&pass, &fail] {
        let mut profile = c.profile.clone();
        profile.as_object_mut().unwrap().remove("criteria");
        assert_eq!(profile, steps.profile, "{}", c.id);
        assert_eq!(c.duration_secs, steps.duration_secs, "{}", c.id);
        let a: Vec<_> = c
            .structure
            .as_ref()
            .unwrap()
            .steps
            .iter()
            .map(|d| (d.name, d.id))
            .collect();
        let b: Vec<_> = steps
            .structure
            .as_ref()
            .unwrap()
            .steps
            .iter()
            .map(|d| (d.name, d.id))
            .collect();
        assert_eq!(a, b, "{}", c.id);
    }
}

#[test]
fn crit_cases_borrow_steps_tolerance() {
    let t = Tolerances::for_os("macos", Suite::Print);
    for c in [crit_pass_case(), crit_fail_case()] {
        assert_eq!(c.tol_id(), "steps");
        for step in ["", "a", "b", "c"] {
            for stat in [Stat::Min, Stat::Mean, Stat::P50, Stat::P95, Stat::P99] {
                let got = t.step_a_us(c.tol_id(), step, stat);
                assert!(got.is_some(), "{} {step} {stat:?}", c.id);
                assert_eq!(got, t.step_a_us("steps", step, stat), "{} {step}", c.id);
            }
        }
        assert_eq!(t.step_a_us(c.id, "c", Stat::P95), None, "{}", c.id);
    }
}
