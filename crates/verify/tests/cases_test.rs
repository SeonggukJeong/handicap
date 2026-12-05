use std::net::SocketAddr;

use handicap_verify::cases::{
    MARK_KIND_A, MARK_KIND_B, MARK_KIND_C, Shape, Suite, scenario_yaml, steps_case,
    structure_cases, suite,
};
use handicap_verify::server::{MAX_JSON_BODY, Req};

fn addr() -> SocketAddr {
    "127.0.0.1:9".parse().unwrap()
}

#[test]
fn structure_cases_ids_and_shapes() {
    let cases = structure_cases();
    let ids: Vec<&str> = cases.iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        ["steps", "loop", "loop_while", "branch", "parallel", "setup"]
    );
    let shapes: Vec<Shape> = cases
        .iter()
        .map(|c| c.structure.as_ref().unwrap().shape)
        .collect();
    assert_eq!(
        shapes,
        [
            Shape::Steps,
            Shape::Loop { repeat: 3 },
            Shape::LoopWhile { max: 5 },
            Shape::Branch,
            Shape::Parallel,
            Shape::Setup
        ]
    );
    for c in &cases {
        let s = c.structure.as_ref().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for st in &s.steps {
            assert_eq!(st.id.len(), 26, "{}", st.id);
            assert!(!st.id.contains(['I', 'L', 'O', 'U']), "{}", st.id);
            assert!(seen.insert(st.id), "{} 중복", st.id);
            assert!(st.name.len() <= 16);
        }
        if let Some(n) = s.node_id {
            assert!(seen.insert(n));
        }
    }
}

#[test]
fn every_step_url_carries_v_and_i() {
    for c in structure_cases() {
        let y = scenario_yaml(&c, addr(), "S");
        let s = c.structure.as_ref().unwrap();
        for st in &s.steps {
            let base = format!(
                "url: \"http://127.0.0.1:9/t/{}/{}?v=${{vu_id}}&i=${{iter_id}}",
                c.id, st.name
            );
            let line = y
                .lines()
                .find(|l| l.contains(&base))
                .unwrap_or_else(|| panic!("{} {}", c.id, st.name));
            assert_eq!(
                line.contains("&l=${loop_index}"),
                st.in_loop,
                "{} {}",
                c.id,
                st.name
            );
            assert_eq!(
                line.contains("&k={{token}}"),
                c.id == "setup" && st.name == "m"
            );
        }
        assert_eq!(
            y.matches("${loop_index}").count(),
            s.steps.iter().filter(|s| s.in_loop).count()
        );
    }
}

#[test]
fn existing_case_yaml_is_unchanged() {
    let fixed = suite(Suite::Short)
        .into_iter()
        .find(|c| c.id == "fixed")
        .unwrap();
    assert_eq!(
        scenario_yaml(&fixed, addr(), "S"),
        "version: 1\nname: \"측정 검증 · 고정 지연 · S\"\nsteps:\n  - id: 01HX0000000000000000000001\n    name: fixed\n    type: http\n    request:\n      method: GET\n      url: http://127.0.0.1:9/t/fixed\n"
    );
}

fn req<'a>(step: &'a str, step_seq: u64, v: u32, i: u32, l: Option<u32>) -> Req<'a> {
    Req {
        step,
        seq: step_seq,
        step_seq,
        v: Some(v),
        i: Some(i),
        l,
    }
}

#[test]
fn behaviors_follow_the_table() {
    let cases = structure_cases();
    let get = |id: &str| cases.iter().find(|c| c.id == id).unwrap();

    let steps = get("steps");
    assert_eq!((steps.behavior)(&req("c", 0, 0, 0, None)).status, 500);
    assert_eq!((steps.behavior)(&req("c", 9, 0, 0, None)).status, 200);
    assert_eq!((steps.behavior)(&req("c", 10, 0, 0, None)).status, 500);
    assert_eq!(
        (steps.behavior)(&req("a", 0, 0, 0, None))
            .head_delay
            .as_millis(),
        5
    );
    assert_eq!((steps.behavior)(&req("nope", 0, 0, 0, None)).status, 404);

    let lw = get("loop_while");
    // i = 4 → i % 3 = 1 → l = 0은 계속, l = 1에서 끝.
    assert_eq!(
        (lw.behavior)(&req("w", 0, 0, 4, Some(0))).json.as_deref(),
        Some("{\"done\":false}")
    );
    let done = (lw.behavior)(&req("w", 0, 0, 4, Some(1)));
    assert_eq!(done.json.as_deref(), Some("{\"done\":true}"));
    assert_eq!(done.mark, handicap_verify::cases::MARK_DONE);

    let br = get("branch");
    let kinds: Vec<String> = (0..4)
        .map(|n| (br.behavior)(&req("d", n, 0, 0, None)).json.unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "{\"kind\":\"a\"}",
            "{\"kind\":\"a\"}",
            "{\"kind\":\"b\"}",
            "{\"kind\":\"c\"}"
        ]
    );
    let marks: Vec<u8> = (0..4)
        .map(|n| (br.behavior)(&req("d", n, 0, 0, None)).mark)
        .collect();
    assert_eq!(marks, [MARK_KIND_A, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C]);

    let su = get("setup");
    assert_eq!((su.behavior)(&req("s", 0, 5, 0, None)).status, 500);
    let ok = (su.behavior)(&req("s", 0, 7, 0, None));
    assert_eq!(
        (ok.status, ok.json.as_deref()),
        (200, Some("{\"token\":\"t7\"}"))
    );
    let big = (su.behavior)(&req("s", 0, u32::MAX - 1, 0, None))
        .json
        .unwrap();
    assert_eq!(big, "{\"token\":\"t4294967294\"}");
    assert!(big.len() <= MAX_JSON_BODY);
}

#[test]
fn short_steps_case_condition() {
    let c = steps_case(5, 3);
    assert_eq!(c.id, "steps");
    assert_eq!(
        c.condition,
        "스텝 a 5ms → b 20ms → c 40ms(10건 중 1건 500) · VU 5 · 3초"
    );
    assert_eq!(c.duration_secs, 3);
}

#[test]
fn suites_include_structure_cases() {
    let full: Vec<&str> = suite(Suite::Full).iter().map(|c| c.id).collect();
    assert_eq!(
        full,
        [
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
            "setup"
        ]
    );
    let short: Vec<&str> = suite(Suite::Short).iter().map(|c| c.id).collect();
    assert_eq!(short, ["fixed", "errors", "timeout", "steps"]);
}
