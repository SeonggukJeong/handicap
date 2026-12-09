use handicap_verify::cases::{Suite, suite};
use handicap_verify::tolerance::{Tolerances, default_edge_margin_ms};

fn ids(kind: Suite) -> Vec<&'static str> {
    suite(kind).iter().map(|c| c.id).collect()
}

#[test]
fn print_suite_is_full_single_runs_without_fanout_vu() {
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
        ]
    );
}

#[test]
fn print_cases_have_full_conditions() {
    let full = suite(Suite::Full);
    for p in suite(Suite::Print) {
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
fn print_uses_full_tolerances() {
    assert_eq!(
        default_edge_margin_ms(Suite::Print),
        default_edge_margin_ms(Suite::Full)
    );
    let p = format!("{:?}", Tolerances::for_os("macos", Suite::Print));
    let f = format!("{:?}", Tolerances::for_os("macos", Suite::Full));
    assert_eq!(p, f);
}
