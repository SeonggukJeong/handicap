use std::net::SocketAddr;

use handicap_verify::cases::{
    CaseSpec, Fanout, LatencyMode, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C, Prep, Shape, SteadyDef,
    Suite, attach_counts, cmp_change_case, cmp_over60_case, cmp_setup_case, cmp_steps_case,
    fanout_vu_case, over60_case, piece_b_cases, redirect_case, scenario_yaml, spread_case,
    steady_case, steps_case, structure_cases, suite,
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
    for c in structure_cases().into_iter().chain(piece_b_cases()) {
        let y = scenario_yaml(&c, addr(), "S");
        let s = c.structure.as_ref().unwrap();
        for st in s.steps.iter().filter(|st| !st.followed) {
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
            "setup",
            "spread",
            "steady",
            "over60",
            "cmp_change",
            "cmp_steps",
            "cmp_setup",
            "cmp_over60",
            "redirect",
            "fanout_rate",
            "fanout_vu"
        ]
    );
    let short: Vec<&str> = suite(Suite::Short).iter().map(|c| c.id).collect();
    assert_eq!(
        short,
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
    let v = suite(Suite::Short).pop().unwrap();
    assert_eq!(v.prep, Prep::CapacityVus(2));
    assert_eq!(v.structure.as_ref().unwrap().fanout.unwrap().workers, 3);
    assert_eq!(v.duration_secs, 3);
}

fn piece_b(id: &str) -> handicap_verify::cases::CaseSpec {
    piece_b_cases().into_iter().find(|c| c.id == id).unwrap()
}

#[test]
fn piece_b_ids_and_shapes() {
    let cases = piece_b_cases();
    let ids: Vec<&str> = cases.iter().map(|c| c.id).collect();
    assert_eq!(ids, ["redirect", "fanout_rate", "fanout_vu"]);

    let r = piece_b("redirect");
    let s = r.structure.as_ref().unwrap();
    assert_eq!(s.shape, Shape::Redirect);
    let names: Vec<&str> = s.steps.iter().map(|d| d.name).collect();
    assert_eq!(names, ["hop", "land"]);
    let followed: Vec<bool> = s.steps.iter().map(|d| d.followed).collect();
    assert_eq!(followed, [false, true]);
    assert_eq!(r.latency, LatencyMode::LowerOnly);
    assert_eq!(r.prep, Prep::None);
    assert_eq!(s.fanout, None);

    let v = piece_b("fanout_vu");
    assert_eq!(
        v.structure.as_ref().unwrap().fanout,
        Some(Fanout {
            workers: 3,
            total: 10,
            by_rate: false
        })
    );
    assert_eq!(v.prep, Prep::CapacityVus(4));
    assert_eq!(v.profile["vus"], 10);

    let f = piece_b("fanout_rate");
    assert_eq!(
        f.structure.as_ref().unwrap().fanout,
        Some(Fanout {
            workers: 2,
            total: 20,
            by_rate: true
        })
    );
    assert_eq!(f.prep, Prep::OpenWorkers(2));
    assert_eq!(f.profile["worker_count"], 2);
    assert_eq!(f.profile["target_rps"], 200);
    assert_eq!(f.profile["max_in_flight"], 20);
    assert!(f.check_dropped && f.check_rate);

    let full = suite(Suite::Full);
    let prep_of = |id: &str| full.iter().find(|c| c.id == id).unwrap().prep;
    assert_eq!(prep_of("steady"), Prep::SingleWorker(20));
    assert_eq!(prep_of("over60"), Prep::BackstopGrace(60));
    for c in full
        .iter()
        .filter(|c| {
            !matches!(
                c.id,
                "redirect" | "fanout_rate" | "fanout_vu" | "steady" | "over60" | "cmp_over60"
            )
        })
        .chain(structure_cases().iter())
    {
        assert_eq!(c.prep, Prep::None, "{}", c.id);
        if let Some(s) = &c.structure {
            assert_eq!(s.fanout, None, "{}", c.id);
            assert!(s.steps.iter().all(|d| !d.followed), "{}", c.id);
        }
    }
}

#[test]
fn piece_b_conditions() {
    let r = piece_b("redirect");
    assert_eq!(r.title, "리다이렉트");
    assert_eq!(
        r.condition,
        "302로 다른 주소를 알려 주고(hop) 그 주소가 10ms 뒤 200(land) · VU 5 · 10초"
    );
    let v = piece_b("fanout_vu");
    assert_eq!(v.title, "부하기 3대(VU 고정)");
    assert_eq!(
        v.condition,
        "스텝 a 5ms → b 20ms → c 40ms · VU 10 · 부하기당 VU 4 · 20초"
    );
    let f = piece_b("fanout_rate");
    assert_eq!(f.title, "부하기 2대(도착률)");
    assert_eq!(
        f.condition,
        "10ms 고정 · 초당 200회 · 슬롯 20 · 부하기 2대 · 20초"
    );
    let small = fanout_vu_case(5, 2, 3);
    assert_eq!(
        small.condition,
        "스텝 a 5ms → b 20ms → c 40ms · VU 5 · 부하기당 VU 2 · 3초"
    );
    assert_eq!(small.structure.as_ref().unwrap().fanout.unwrap().workers, 3);
}

#[test]
fn redirect_yaml_has_only_hop() {
    let y = scenario_yaml(&redirect_case(), addr(), "S");
    assert!(y.contains("/t/redirect/hop?v=${vu_id}&i=${iter_id}"), "{y}");
    assert!(!y.contains("land"), "{y}");
}

#[test]
fn piece_b_behaviors() {
    let r = piece_b("redirect");
    let hop = (r.behavior)(&req("hop", 0, 3, 7, None));
    assert_eq!(hop.status, 302);
    assert_eq!(hop.head_delay.as_millis(), 0);
    assert_eq!(hop.location.as_deref(), Some("/t/redirect/land?v=3&i=7"));
    let no_v = Req {
        step: "hop",
        seq: 0,
        step_seq: 0,
        v: None,
        i: Some(7),
        l: None,
    };
    let b = (r.behavior)(&no_v);
    assert_eq!((b.status, b.location), (404, None));
    let land = (r.behavior)(&req("land", 0, 3, 7, None));
    assert_eq!(
        (land.status, land.head_delay.as_millis(), land.location),
        (200, 10, None)
    );

    let v = piece_b("fanout_vu");
    for (step, ms) in [("a", 5), ("b", 20), ("c", 40)] {
        let b = (v.behavior)(&req(step, 0, 0, 0, None));
        assert_eq!((b.status, b.head_delay.as_millis()), (200, ms), "{step}");
    }
    let f = piece_b("fanout_rate");
    let b = (f.behavior)(&req("a", 0, 0, 0, None));
    assert_eq!((b.status, b.head_delay.as_millis()), (200, 10));

    for c in piece_b_cases() {
        assert_eq!((c.behavior)(&req("nope", 0, 0, 0, None)).status, 404);
    }
}

fn step_names(c: &CaseSpec) -> Vec<&'static str> {
    match &c.structure {
        Some(s) => s.steps.iter().map(|d| d.name).collect(),
        None => vec![""],
    }
}

fn every_case() -> Vec<CaseSpec> {
    let mut v = suite(Suite::Full);
    v.extend(suite(Suite::Short));
    v.push(spread_case(20, 20));
    v
}

#[test]
fn spread_case_definition() {
    let c = spread_case(20, 20);
    assert_eq!(c.id, "spread");
    assert_eq!(c.title, "초별 값·퍼진 지연");
    assert_eq!(
        c.condition,
        "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 20초"
    );
    assert!(c.seconds && c.stdev);
    assert_eq!(c.samples, &["passed", "failed", "all"]);
    assert_eq!(c.prep, Prep::None);
    assert_eq!(c.latency, LatencyMode::Judged);
    assert!(c.structure.is_none());
    assert_eq!(c.duration_secs, 20);
    assert_eq!(c.profile["vus"], 20);
    assert_eq!(c.profile["duration_seconds"], 20);
    for (seq, delay_us, status) in [
        (0, 5_000, 500),
        (1, 12_919, 200),
        (2, 20_838, 200),
        (3, 28_757, 500),
        (5, 44_595, 200),
        (40, 41_760, 200),
        (5_051, 43_869, 200),
    ] {
        let b = (c.behavior)(&req("", seq, 0, 0, None));
        assert_eq!(
            (b.head_delay.as_micros(), b.status, b.avoid_edge),
            (delay_us, status, true),
            "seq {seq}"
        );
    }
}

#[test]
fn steady_case_definition() {
    let def = SteadyDef {
        ramp_secs: 5,
        hold_secs: 20,
        discard_secs: 5,
    };
    let c = steady_case(20, def);
    assert_eq!(c.id, "steady");
    assert_eq!(c.title, "유지 구간 기준");
    assert_eq!(
        c.condition,
        "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 상승 5초 · 유지 20초(앞 5초 버림)"
    );
    assert_eq!(c.duration_secs, 25);
    assert!(c.seconds && c.stdev);
    assert_eq!(c.samples, &["passed", "failed", "all"]);
    assert!(c.structure.is_none());
    assert_eq!(c.steady, Some(def));
    assert_eq!(c.prep, Prep::SingleWorker(20));
    assert_eq!(
        c.profile,
        serde_json::json!({
            "vus": 20, "ramp_up_seconds": 5, "duration_seconds": 25, "latency_basis": "body",
            "steady": {"ramp_seconds": 5, "hold_seconds": 20, "discard_seconds": 5}
        })
    );
    let s = spread_case(20, 20);
    for seq in [0, 1, 7] {
        let a = (c.behavior)(&req("", seq, 0, 0, None));
        let b = (s.behavior)(&req("", seq, 0, 0, None));
        assert_eq!(
            (a.head_delay, a.status, a.avoid_edge),
            (b.head_delay, b.status, b.avoid_edge),
            "seq {seq}"
        );
    }
}

#[test]
fn steady_short_definition() {
    let c = steady_case(
        5,
        SteadyDef {
            ramp_secs: 0,
            hold_secs: 6,
            discard_secs: 1,
        },
    );
    assert_eq!(c.duration_secs, 6);
    assert_eq!(c.profile["ramp_up_seconds"], 0);
    assert_eq!(c.profile["duration_seconds"], 6);
}

/// 지연이 무리를 짓지 않는다: 통과·실패·모든 요청 어느 표본에서도 크기순으로 이웃한 지연의 차이가 작다.
/// 20건 중 1건 500 · 40건 주기 1ms 간격이던 때는 실패한 요청의 지연이 5ms·25ms 두 무리뿐이라
/// p50 순번이 무리 경계에 놓여 어긋났다(5번에 2번).
#[test]
fn spread_delays_have_no_groups() {
    let c = spread_case(20, 20);
    // (요청 수, 실패·통과·모든 요청의 이웃 차이 최댓값 µs) — 전체 판 한 번은 약 15,000건, 짧은 판은 약 550건.
    for (n, want) in [(15_000u64, [13u128, 7, 5]), (550, [319, 181, 138])] {
        let mut sets: [Vec<u128>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for seq in 0..n {
            let b = (c.behavior)(&req("", seq, 0, 0, None));
            let us = b.head_delay.as_micros();
            assert!((5_000..45_000).contains(&us), "seq {seq}");
            assert_eq!(b.status == 500, seq % 3 == 0, "seq {seq}");
            sets[if b.status == 500 { 0 } else { 1 }].push(us);
            sets[2].push(us);
        }
        for (set, want_gap) in sets.iter_mut().zip(want) {
            set.sort_unstable();
            let gap = set.windows(2).map(|w| w[1] - w[0]).max().unwrap();
            assert_eq!(gap, want_gap, "n {n}");
        }
    }
}

#[test]
fn avoid_edge_only_on_one_shot_responses() {
    for c in every_case() {
        for name in step_names(&c) {
            for seq in 0..200 {
                let b = (c.behavior)(&req(name, seq, 0, 0, None));
                assert!(
                    !(b.avoid_edge && !b.body_spread.is_zero()),
                    "{} {name} {seq}",
                    c.id
                );
            }
        }
    }
}

#[test]
fn timeaxis_cases_avoid_edge() {
    let mut avoiding = std::collections::BTreeSet::new();
    for c in every_case() {
        for name in step_names(&c) {
            for seq in 0..200 {
                let b = (c.behavior)(&req(name, seq, 0, 0, None));
                if b.avoid_edge {
                    avoiding.insert(c.id);
                }
            }
        }
    }
    assert_eq!(
        avoiding.into_iter().collect::<Vec<_>>(),
        ["over60", "spread", "steady"]
    );
}

#[test]
fn over60_case_definition() {
    let c = over60_case();
    assert_eq!(c.id, "over60");
    assert_eq!(c.title, "60초를 넘는 응답");
    assert_eq!(
        c.condition,
        "첫 요청은 61초, 나머지는 10ms · 응답은 초 가운데 구간에만 · VU 3 · 10초 · HTTP 타임아웃 90초"
    );
    assert_eq!(c.samples, &[""]);
    assert!(c.seconds && c.stdev && c.over60);
    assert_eq!(c.prep, Prep::BackstopGrace(60));
    assert_eq!(c.latency, LatencyMode::Judged);
    assert!(c.structure.is_none());
    assert_eq!(c.duration_secs, 10);
    assert_eq!(
        c.profile,
        serde_json::json!({
            "vus": 3, "duration_seconds": 10, "latency_basis": "body", "http_timeout_seconds": 90
        })
    );
    for (seq, delay_us, status) in [(0, 61_000_000, 200), (1, 10_000, 200)] {
        let b = (c.behavior)(&req("", seq, 0, 0, None));
        assert_eq!(
            (b.head_delay.as_micros(), b.status, b.avoid_edge),
            (delay_us, status, true),
            "seq {seq}"
        );
    }
}

#[test]
fn short_suite_ids() {
    let short: Vec<&str> = suite(Suite::Short).iter().map(|c| c.id).collect();
    assert_eq!(
        short,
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
}

#[test]
fn full_suite_ends_with_compare_then_piece_b() {
    let full: Vec<&str> = suite(Suite::Full).iter().map(|c| c.id).collect();
    assert_eq!(full.len(), 24);
    assert_eq!(
        full[full.len() - 8..],
        [
            "over60",
            "cmp_change",
            "cmp_steps",
            "cmp_setup",
            "cmp_over60",
            "redirect",
            "fanout_rate",
            "fanout_vu"
        ]
    );
}

fn compare_parents() -> Vec<CaseSpec> {
    vec![
        cmp_change_case(5),
        cmp_steps_case(),
        cmp_setup_case(),
        cmp_over60_case(),
    ]
}

#[test]
fn compare_runs_share_id() {
    let counts: Vec<usize> = compare_parents()
        .iter()
        .map(|p| {
            let def = p.compare.as_ref().unwrap();
            for r in &def.runs {
                assert_eq!(r.id, p.id);
                assert_eq!(r.title, p.title);
                assert!(r.compare.is_none());
            }
            def.runs.len()
        })
        .collect();
    assert_eq!(counts, [3, 2, 3, 2]);
}

#[test]
fn compare_parents_have_no_truth_flags() {
    for p in compare_parents() {
        assert!(
            !p.over60 && !p.seconds && !p.stdev && p.steady.is_none(),
            "{}",
            p.id
        );
        let want = if p.id == "cmp_over60" {
            Prep::BackstopGrace(60)
        } else {
            Prep::None
        };
        assert_eq!(p.prep, want, "{}", p.id);
    }
}

#[test]
fn cmp_steps_yaml_differs() {
    let p = cmp_steps_case();
    let runs = &p.compare.as_ref().unwrap().runs;
    let y1 = scenario_yaml(&runs[0], addr(), "S");
    let y2 = scenario_yaml(&runs[1], addr(), "S");
    assert!(y1.contains("/t/cmp_steps/b?") && !y1.contains("/t/cmp_steps/c?"));
    assert!(y2.contains("/t/cmp_steps/c?") && !y2.contains("/t/cmp_steps/b?"));
}

#[test]
fn compare_condition_texts() {
    assert_eq!(
        cmp_change_case(3).condition,
        "run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · 3초"
    );
    assert_eq!(
        cmp_steps_case().condition,
        "run 1: a 5ms → b 20ms · run 2: a 5ms → c 40ms · VU 5 · 5초"
    );
    assert_eq!(
        cmp_setup_case().condition,
        "run 1: 준비 s 20ms(VU 10 중 2는 500) 뒤 m 10ms · VU 10 · 유지 6초(앞 1초 버림) · run 2: 같은 시나리오 · VU 5 · 5초 · run 3: 준비 없이 m 10ms · VU 5 · 5초"
    );
    assert_eq!(
        cmp_over60_case().condition,
        "run 1: 모두 10ms · run 2: 첫 요청은 61초, 나머지는 10ms · VU 3 · 10초 · HTTP 타임아웃 90초"
    );
    for p in compare_parents() {
        for r in &p.compare.as_ref().unwrap().runs {
            assert_eq!(r.condition, p.condition);
        }
    }
}

#[test]
fn attach_counts_cases() {
    assert_eq!(attach_counts(&suite(Suite::Short)), (6, 8));
    assert_eq!(attach_counts(&[cmp_steps_case()]), (1, 2));
}

#[test]
fn cmp_setup_yaml() {
    let p = cmp_setup_case();
    let runs = &p.compare.as_ref().unwrap().runs;
    let y: Vec<String> = runs.iter().map(|r| scenario_yaml(r, addr(), "S")).collect();
    assert!(y[0].contains("setup:") && y[1].contains("setup:"));
    assert!(!y[2].contains("setup:"));
    for y in &y {
        assert!(!y.contains("{{token}}"));
    }
}

#[test]
fn cmp_change_run3_all_errors() {
    let p = cmp_change_case(5);
    let r3 = &p.compare.as_ref().unwrap().runs[2];
    for step in ["a", "b"] {
        let b = (r3.behavior)(&req(step, 0, 0, 0, None));
        assert_eq!(b.status, 500, "{step}");
    }
}

#[test]
fn cmp_over60_first_is_61s() {
    let p = cmp_over60_case();
    let runs = &p.compare.as_ref().unwrap().runs;
    let at =
        |i: usize, seq: u64| (runs[i].behavior)(&req("cmp_over60", seq, 0, 0, None)).head_delay;
    assert_eq!(at(1, 0), std::time::Duration::from_secs(61));
    assert_eq!(at(1, 1), std::time::Duration::from_millis(10));
    assert_eq!(at(0, 0), std::time::Duration::from_millis(10));
}

#[test]
fn tools_suite_is_the_five_single_url_cases() {
    let ids: Vec<&str> = suite(Suite::Tools).iter().map(|c| c.id).collect();
    assert_eq!(ids, ["fixed", "errors", "slow_body", "arrival", "spread"]);
}

#[test]
fn tools_cases_are_the_full_suite_cases() {
    let full = suite(Suite::Full);
    for t in suite(Suite::Tools) {
        let f = full
            .iter()
            .find(|c| c.id == t.id)
            .expect("전체 판에 같은 id");
        assert_eq!(t.condition, f.condition, "{}", t.id);
        assert_eq!(t.profile, f.profile, "{}", t.id);
        assert_eq!(t.duration_secs, f.duration_secs, "{}", t.id);
        assert_eq!(t.samples, f.samples, "{}", t.id);
        assert_eq!(
            (
                t.check_download,
                t.check_dropped,
                t.check_rate,
                t.seconds,
                t.stdev
            ),
            (
                f.check_download,
                f.check_dropped,
                f.check_rate,
                f.seconds,
                f.stdev
            ),
            "{}",
            t.id
        );
    }
}
