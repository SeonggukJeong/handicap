//! 요청별 목표에서 흐름별 시작 횟수를 구하는 계산 (request-mix A2, ADR-0073).

use std::fmt::Write as _;
use std::time::Instant;

use handicap_engine::request_mix::{
    Counts, Entry, MAX_POINTS, MAX_REPEAT, MAX_ROW_URL_CHARS, MAX_ROWS, MixPlan, PlanRow, Point,
    Reason, RequestMix, Row, StepRef, arrivals_until, plan, segments_of, step_counts,
};
use handicap_engine::{Branch, Flow, HttpStep, LoopStep, MixStep, ParallelStep, Scenario, Step};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

// ---------- 시나리오 만들기 ----------

/// 이름은 `#` 앞까지다(`배당률#2`와 `배당률#3`은 이름이 같은 다른 스텝).
fn http(id: &str) -> Step {
    let name = id.split('#').next().unwrap();
    let step: HttpStep = serde_json::from_value(serde_json::json!({
        "id": id, "name": name, "request": { "method": "GET", "url": "http://x/" }
    }))
    .unwrap();
    Step::Http(step)
}

fn repeat(n: u32, steps: Vec<Step>) -> Step {
    Step::Loop(LoopStep {
        id: "loop".into(),
        name: "loop".into(),
        repeat: Some(n),
        do_: steps,
        while_: None,
        keep_think: true,
    })
}

fn if_step(then: Vec<Step>) -> Step {
    let mut step: Step = serde_json::from_value(serde_json::json!({
        "type": "if", "id": "if", "name": "if",
        "cond": { "left": "1", "op": "eq", "right": "1" }, "then": []
    }))
    .unwrap();
    if let Step::If(i) = &mut step {
        i.then_ = then;
    }
    step
}

fn while_loop(repeat: Option<u32>, steps: Vec<Step>) -> Step {
    let mut step: Step = serde_json::from_value(serde_json::json!({
        "type": "loop", "id": "while", "name": "while",
        "while": { "left": "1", "op": "eq", "right": "1" }, "do": []
    }))
    .unwrap();
    if let Step::Loop(l) = &mut step {
        l.repeat = repeat;
        l.do_ = steps;
    }
    step
}

fn mix_step(flows: Vec<Vec<Step>>) -> Step {
    Step::Mix(MixStep {
        id: "mix".into(),
        name: "mix".into(),
        flows: flows
            .into_iter()
            .enumerate()
            .map(|(i, steps)| Flow {
                name: format!("흐름{}", i + 1),
                steps,
            })
            .collect(),
    })
}

fn scenario(steps: Vec<Step>) -> Scenario {
    let mut s = Scenario::from_yaml("version: 1\nname: t\nsteps: []\n").unwrap();
    s.steps = steps;
    s
}

fn flow_steps(flows: &[&[&str]]) -> Step {
    mix_step(
        flows
            .iter()
            .enumerate()
            .map(|(f, names)| names.iter().map(|n| http(&format!("{n}#{f}"))).collect())
            .collect(),
    )
}

/// 흐름마다 http 스텝.
fn flows(flows: &[&[&str]]) -> Scenario {
    scenario(vec![flow_steps(flows)])
}

fn steps_row(ids: &[&str]) -> Row {
    Row {
        steps: Some(
            ids.iter()
                .map(|id| StepRef {
                    id: (*id).into(),
                    url: "GET http://x/".into(),
                })
                .collect(),
        ),
        flow: None,
        start: None,
    }
}

fn flow_row(name: &str) -> Row {
    Row {
        steps: None,
        flow: Some(name.into()),
        start: None,
    }
}

fn start_row() -> Row {
    Row {
        steps: None,
        flow: None,
        start: Some(true),
    }
}

/// 셀 수 있는 스텝마다 한 줄. 이름이 같은 스텝은 한 줄에 묶는다.
fn count_rows(s: &Scenario) -> Vec<Row> {
    let mut rows: Vec<(String, Vec<String>)> = vec![];
    for step in step_counts(s).steps {
        if !matches!(step.counts, Counts::PerFlow(_)) {
            continue;
        }
        match rows.iter_mut().find(|(name, _)| *name == step.name) {
            Some((_, ids)) => ids.push(step.id),
            None => rows.push((step.name, vec![step.id])),
        }
    }
    rows.iter()
        .map(|(_, ids)| steps_row(&ids.iter().map(String::as_str).collect::<Vec<_>>()))
        .collect()
}

fn point(at_seconds: u32, values: &[f64]) -> Point {
    Point {
        name: String::new(),
        at_seconds,
        total_rps: None,
        values: values.to_vec(),
    }
}

/// 요청별 횟수로 적은 설정. 시점이 하나면 60초.
fn rate(s: &Scenario, points: &[(u32, &[f64])]) -> RequestMix {
    RequestMix {
        entry: Entry::Rate,
        rows: count_rows(s),
        points: points.iter().map(|(at, v)| point(*at, v)).collect(),
        repeat: 1,
        length_seconds: (points.len() == 1).then_some(60),
    }
}

fn share(s: &Scenario, total: f64, ratio: &[f64]) -> RequestMix {
    let mut mix = rate(s, &[(0, ratio)]);
    mix.entry = Entry::Share;
    mix.points[0].total_rps = Some(total);
    mix
}

fn alone() -> Scenario {
    flows(&[&["목록"], &["배당률"], &["구매"], &["구매 내역"]])
}

fn in_order() -> Scenario {
    flows(&[&["목록"], &["배당률"], &["배당률", "구매"], &["구매 내역"]])
}

fn first_and_two() -> Scenario {
    scenario(vec![http("앞"), flow_steps(&[&["b"], &["c"]])])
}

const RACE: [(u32, &[f64]); 5] = [
    (0, &[40.0, 40.0, 5.0, 5.0]),
    (300, &[40.0, 60.0, 20.0, 10.0]),
    (540, &[40.0, 100.0, 150.0, 40.0]),
    (600, &[40.0, 120.0, 300.0, 80.0]),
    (660, &[40.0, 30.0, 0.0, 60.0]),
];

// ---------- 비교 ----------

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

#[track_caller]
fn assert_near(got: &[f64], want: &[f64], what: &str) {
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| near(*g, *w)),
        "{what}: got {got:?} want {want:?}"
    );
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|x| x.to_bits()).collect()
}

fn counts_of(s: &Scenario, id: &str) -> Counts {
    step_counts(s)
        .steps
        .into_iter()
        .find(|c| c.id == id)
        .unwrap()
        .counts
}

// ---------- 횟수표 ----------

#[test]
fn counts_table() {
    let s = scenario(vec![
        http("앞"),
        mix_step(vec![
            vec![
                repeat(3, vec![http("세번")]),
                Step::Parallel(ParallelStep {
                    id: "par".into(),
                    name: "par".into(),
                    branches: ["p", "q"]
                        .into_iter()
                        .map(|n| Branch {
                            name: n.into(),
                            steps: vec![http(n)],
                        })
                        .collect(),
                }),
                repeat(2, vec![repeat(3, vec![http("여섯번")])]),
                repeat(0, vec![http("안나감"), if_step(vec![http("안나감-if")])]),
                if_step(vec![http("if"), repeat(0, vec![http("if-안나감")])]),
            ],
            vec![while_loop(None, vec![http("while")])],
        ]),
        http("뒤"),
    ]);
    let per = |a, b| Counts::PerFlow(vec![a, b]);
    for (id, want) in [
        ("앞", per(1, 1)),
        ("뒤", per(1, 1)),
        ("세번", per(3, 0)),
        ("p", per(1, 0)),
        ("q", per(1, 0)),
        ("여섯번", per(6, 0)),
        ("안나감", Counts::Never),
        ("안나감-if", Counts::Never),
        ("if", Counts::Conditional),
        ("if-안나감", Counts::Never),
        ("while", Counts::Conditional),
    ] {
        assert_eq!(counts_of(&s, id), want, "{id}");
    }
    let c = step_counts(&s);
    let order: Vec<&str> = c.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!((order[0], *order.last().unwrap()), ("앞", "뒤"));
    assert_eq!(c.flows[0].name.as_deref(), Some("흐름1"));
    assert!(!c.flows[0].needs_flow_row);
    assert!(
        c.flows[1].needs_flow_row,
        "셀 수 있는 요청이 앞·뒤 스텝에만 있다"
    );
    assert!(!c.needs_start_row);
}

/// `while` loop의 `repeat: 0`은 한 번은 돈다(`LoopStep::max_passes`).
#[test]
fn while_with_repeat_zero_is_conditional() {
    let s = scenario(vec![while_loop(Some(0), vec![http("a")])]);
    assert_eq!(counts_of(&s, "a"), Counts::Conditional);
    let c = step_counts(&s);
    assert!(c.needs_start_row);
    assert_eq!(c.flows.len(), 1);
    assert_eq!(c.flows[0].name, None);
    assert!(!c.flows[0].needs_flow_row);
}

#[test]
fn nested_repeats_stop_at_u32_max() {
    let big = repeat(
        u32::MAX,
        vec![repeat(u32::MAX, vec![repeat(u32::MAX, vec![http("a")])])],
    );
    assert_eq!(
        counts_of(&scenario(vec![big]), "a"),
        Counts::PerFlow(vec![u32::MAX])
    );
}

/// 지표가 스텝 id로 모이므로 id가 같은 스텝은 한 줄이다.
#[test]
fn same_id_twice_is_one_step() {
    let s = scenario(vec![http("a"), repeat(2, vec![http("a")])]);
    let c = step_counts(&s);
    assert_eq!(c.steps.len(), 1);
    assert_eq!(c.steps[0].counts, Counts::PerFlow(vec![3]));
    let s = scenario(vec![http("a"), if_step(vec![http("a")])]);
    assert_eq!(counts_of(&s, "a"), Counts::Conditional);
}

/// 겹친 id를 합친 뒤의 횟수가 흐름 줄·시작 줄이 필요한지를 정한다.
#[test]
fn flow_and_start_rows_follow_the_merged_counts() {
    let typed = |rows: Vec<Row>, values: &[f64]| RequestMix {
        entry: Entry::Rate,
        rows,
        points: vec![point(0, values)],
        repeat: 1,
        length_seconds: Some(60),
    };

    let s = scenario(vec![mix_step(vec![
        vec![http("a")],
        vec![if_step(vec![http("a")])],
    ])]);
    assert!(step_counts(&s).flows.iter().all(|f| f.needs_flow_row));
    assert_eq!(
        plan(&s, &typed(vec![flow_row("흐름2")], &[5.0])).unwrap_err(),
        "1번째 흐름에는 목표를 적을 수 있는 요청이 없어 흐름 줄이 필요합니다"
    );
    let both = typed(vec![flow_row("흐름1"), flow_row("흐름2")], &[3.0, 5.0]);
    assert_near(
        &plan(&s, &both).unwrap().points[0].starts,
        &[3.0, 5.0],
        "흐름",
    );

    let s = scenario(vec![http("a"), if_step(vec![http("a")])]);
    assert!(step_counts(&s).needs_start_row);
    let start = typed(vec![start_row()], &[5.0]);
    assert_near(&plan(&s, &start).unwrap().points[0].starts, &[5.0], "시작");

    // 다른 흐름에서만 나가는 겹친 id는 이 흐름의 요청으로 세지 않는다.
    let s = scenario(vec![mix_step(vec![
        vec![http("a")],
        vec![repeat(0, vec![http("a")])],
    ])]);
    let needs: Vec<bool> = step_counts(&s)
        .flows
        .iter()
        .map(|f| f.needs_flow_row)
        .collect();
    assert_eq!(needs, [false, true]);
}

// ---------- 정해진 목표 ----------

struct Known<'a> {
    what: &'a str,
    s: Scenario,
    targets: &'a [f64],
    starts: &'a [f64],
    /// 없으면 목표와 같다.
    actual: Option<&'a [f64]>,
    fixed: Option<&'a [f64]>,
}

#[test]
fn known_points() {
    let two_four_one = scenario(vec![
        repeat(2, vec![http("p")]),
        repeat(4, vec![http("q")]),
        http("r"),
    ]);
    let third = |n: f64| n / 3.0;
    let x = 57.0 / 21.0;
    let cases = [
        Known {
            what: "홀로",
            s: alone(),
            targets: &[40.0, 120.0, 300.0, 80.0],
            starts: &[40.0, 120.0, 300.0, 80.0],
            actual: None,
            fixed: None,
        },
        Known {
            what: "순서 1",
            s: in_order(),
            targets: &[40.0, 40.0, 5.0, 5.0],
            starts: &[40.0, 35.0, 5.0, 5.0],
            actual: None,
            fixed: None,
        },
        Known {
            what: "순서 2",
            s: in_order(),
            targets: &[40.0, 60.0, 20.0, 10.0],
            starts: &[40.0, 40.0, 20.0, 10.0],
            actual: None,
            fixed: None,
        },
        Known {
            what: "순서 3",
            s: in_order(),
            targets: &[40.0, 100.0, 150.0, 40.0],
            starts: &[40.0, 0.0, 125.0, 40.0],
            actual: Some(&[40.0, 125.0, 125.0, 40.0]),
            fixed: Some(&[40.0, 150.0, 150.0, 40.0]),
        },
        Known {
            what: "순서 4",
            s: in_order(),
            targets: &[40.0, 120.0, 300.0, 80.0],
            starts: &[40.0, 0.0, 210.0, 80.0],
            actual: Some(&[40.0, 210.0, 210.0, 80.0]),
            fixed: Some(&[40.0, 300.0, 300.0, 80.0]),
        },
        Known {
            what: "순서 5",
            s: in_order(),
            targets: &[40.0, 30.0, 0.0, 60.0],
            starts: &[40.0, 30.0, 0.0, 60.0],
            actual: None,
            fixed: None,
        },
        Known {
            what: "앞 스텝이 모자람",
            s: first_and_two(),
            targets: &[100.0, 60.0, 60.0],
            starts: &[third(160.0), third(160.0)],
            actual: Some(&[third(320.0), third(160.0), third(160.0)]),
            fixed: Some(&[120.0, 60.0, 60.0]),
        },
        Known {
            what: "앞 스텝이 남음",
            s: first_and_two(),
            targets: &[100.0, 30.0, 30.0],
            starts: &[third(130.0), third(130.0)],
            actual: Some(&[third(260.0), third(130.0), third(130.0)]),
            fixed: Some(&[100.0, 50.0, 50.0]),
        },
        Known {
            what: "횟수 2·4·1",
            s: two_four_one,
            targets: &[10.0, 8.0, 5.0],
            starts: &[x],
            actual: Some(&[2.0 * x, 4.0 * x, x]),
            fixed: Some(&[10.0, 20.0, 5.0]),
        },
        // p를 보내는 흐름 둘을 12씩 올린 뒤 q 때문에 둘째를 6 더 올리면 p가 6 남는다 —
        // 첫째 흐름을 6 줄여야 66이 된다.
        Known {
            what: "올린 뒤 줄이기",
            s: scenario(vec![http("앞"), flow_steps(&[&["p"], &["p", "q"]])]),
            targets: &[0.0, 66.0, 60.0],
            starts: &[0.0, 42.0],
            actual: Some(&[42.0, 42.0, 42.0]),
            fixed: Some(&[66.0, 66.0, 60.0]),
        },
    ];
    for c in &cases {
        let p = plan(&c.s, &rate(&c.s, &[(0, c.targets)])).unwrap();
        let got = &p.points[0];
        assert_near(&got.targets, c.targets, c.what);
        assert_near(&got.starts, c.starts, c.what);
        assert_near(&got.actual, c.actual.unwrap_or(c.targets), c.what);
        match (&got.problem, c.fixed) {
            (None, None) => {}
            (Some(problem), Some(want)) => {
                assert_near(&problem.fixed.values, want, c.what);
                assert_eq!(problem.fixed.total_rps, None, "{}", c.what);
            }
            (got, want) => panic!("{}: got {got:?} want {want:?}", c.what),
        }
    }

    let three = flows(&[&["a"], &["b"], &["c"]]);
    let p = plan(&three, &share(&three, 100.0, &[70.0, 20.0, 10.0])).unwrap();
    assert_near(&p.points[0].starts, &[70.0, 20.0, 10.0], "비율 starts");
    assert_near(&p.points[0].actual, &[70.0, 20.0, 10.0], "비율 actual");
    assert_eq!(p.points[0].problem, None);
    // 비율은 합이 100이 아니어도 된다.
    let p = plan(&three, &share(&three, 100.0, &[7.0, 2.0, 1.0])).unwrap();
    assert_near(&p.points[0].targets, &[70.0, 20.0, 10.0], "비율 7:2:1");
}

#[test]
fn race_points_flag_exactly_two() {
    let s = in_order();
    let p = plan(&s, &rate(&s, &RACE)).unwrap();
    let flagged: Vec<usize> = (0..5).filter(|i| p.points[*i].problem.is_some()).collect();
    assert_eq!(flagged, [2, 3]);
    for (i, want) in [(2, 50.0), (3, 180.0)] {
        let reasons = &p.points[i].problem.as_ref().unwrap().reasons;
        assert_eq!(reasons.len(), 1, "{reasons:?}");
        let Reason::Pair {
            row,
            needs,
            per,
            short,
        } = &reasons[0]
        else {
            panic!("{reasons:?}")
        };
        assert_eq!((*row, *needs, *per), (2, 1, [1, 1]));
        assert!(near(*short, want), "{short}");
    }
}

/// 짝의 횟수는 최대공약수로 줄이고, 큰 것부터 셋까지다.
#[test]
fn pair_reasons_are_reduced_sorted_and_capped() {
    // 한 번에 p 4번 · q 2번 · r 1번 · s 6번 · t 1번.
    let s = scenario(vec![
        repeat(4, vec![http("p")]),
        repeat(2, vec![http("q")]),
        http("r"),
        repeat(6, vec![http("s")]),
        http("t"),
    ]);
    let p = plan(&s, &rate(&s, &[(0, &[100.0, 10.0, 5.0, 30.0, 5.0])])).unwrap();
    let reasons = &p.points[0].problem.as_ref().unwrap().reasons;
    let got: Vec<(usize, usize, [u32; 2], f64)> = reasons
        .iter()
        .map(|r| match r {
            Reason::Pair {
                row,
                needs,
                per,
                short,
            } => (*row, *needs, *per, *short),
            Reason::Tied { .. } => panic!("{reasons:?}"),
        })
        .collect();
    assert_eq!(
        got,
        [
            (0, 3, [2, 3], 120.0),
            (0, 1, [2, 1], 40.0),
            (0, 2, [4, 1], 20.0)
        ]
    );
}

/// 한쪽 차이가 모두 계산 끝자리 크기여도 그쪽에서 가장 큰 줄 하나는 적는다.
#[test]
fn tied_reasons_name_a_row_on_both_sides() {
    let looped = |name: &str| repeat(1000, vec![http(name)]);
    // 흐름마다 같은 item 1000번 + 자기 요청 1번. 줄 순서: item, a, b.
    let own_once = scenario(vec![mix_step(vec![
        vec![looped("item#0"), http("a#0")],
        vec![looped("item#1"), http("b#1")],
    ])]);
    // 앞 요청 하나 + 흐름마다 자기 요청 1000번. 줄 순서: 앞, b, c.
    let shared_first = scenario(vec![
        http("앞"),
        mix_step(vec![vec![looped("b#0")], vec![looped("c#1")]]),
    ]);
    for (s, targets, short_from, more_from) in [
        (own_once, [10000.0, 2.0, 2.0], &[0][..], &[1, 2][..]),
        (shared_first, [5.0, 2000.0, 2000.0], &[0][..], &[1, 2][..]),
    ] {
        let p = plan(&s, &rate(&s, &[(0, &targets)])).unwrap();
        let reasons = &p.points[0].problem.as_ref().unwrap().reasons;
        let [Reason::Tied { short, more }] = reasons.as_slice() else {
            panic!("{targets:?}: {reasons:?}");
        };
        for (side, from) in [(short, short_from), (more, more_from)] {
            assert!(
                !side.is_empty() && side.iter().all(|row| from.contains(row)),
                "{targets:?}: {reasons:?}"
            );
        }
    }
}

#[test]
fn tied_reasons() {
    let s = first_and_two();
    for (targets, short, more) in [
        ([100.0, 60.0, 60.0], vec![1, 2], vec![0]),
        ([100.0, 30.0, 30.0], vec![0], vec![1, 2]),
    ] {
        let p = plan(&s, &rate(&s, &[(0, &targets)])).unwrap();
        assert_eq!(
            p.points[0].problem.as_ref().unwrap().reasons,
            [Reason::Tied { short, more }],
            "{targets:?}"
        );
    }
}

#[test]
fn plan_keeps_the_count_table() {
    let s = scenario(vec![
        http("앞"),
        flow_steps(&[&["배당률"], &["배당률", "구매"]]),
    ]);
    let mix = rate(&s, &[(0, &[30.0, 30.0, 10.0]), (60, &[60.0, 60.0, 45.0])]);
    let p = plan(&s, &mix).unwrap();
    assert_eq!(p.counts, [[1, 1], [1, 1], [0, 1]]);
    for point in &p.points {
        let made: Vec<f64> = p
            .counts
            .iter()
            .map(|row| {
                row.iter()
                    .zip(&point.starts)
                    .map(|(c, x)| f64::from(*c) * x)
                    .sum()
            })
            .collect();
        assert_near(&made, &point.actual, "횟수표 × 시작 횟수");
    }

    let s = scenario(vec![mix_step(vec![
        vec![http("a")],
        vec![while_loop(None, vec![http("w")])],
    ])]);
    let mut mix = rate(&s, &[(0, &[5.0, 0.3])]);
    mix.rows.push(flow_row("흐름2"));
    assert_eq!(plan(&s, &mix).unwrap().counts, [[1, 0], [0, 1]]);

    let s = scenario(vec![while_loop(None, vec![http("w")])]);
    let mut mix = rate(&s, &[(0, &[20.0])]);
    mix.rows = vec![start_row()];
    assert_eq!(plan(&s, &mix).unwrap().counts, [[1]]);
}

#[test]
fn flow_and_start_rows() {
    let s = scenario(vec![mix_step(vec![
        vec![http("a")],
        vec![while_loop(None, vec![http("w")])],
    ])]);
    let mut mix = rate(&s, &[(0, &[5.0, 0.3])]);
    mix.rows.push(flow_row("흐름2"));
    let p = plan(&s, &mix).unwrap();
    assert_near(&p.points[0].starts, &[5.0, 0.3], "흐름 줄");
    assert_eq!(p.points[0].problem, None);
    assert!(matches!(p.rows[0], PlanRow::Steps(ref v) if v[0].id == "a"));
    assert_eq!(p.rows[1], PlanRow::Flow(1));
    assert_eq!(
        p.flows,
        [Some("흐름1".to_string()), Some("흐름2".to_string())]
    );

    // 비율 방식에서도 흐름 줄은 초당 시작 횟수이고 비율의 합에 들지 않는다.
    mix.entry = Entry::Share;
    mix.points[0].total_rps = Some(80.0);
    let p = plan(&s, &mix).unwrap();
    assert_near(&p.points[0].starts, &[80.0, 0.3], "비율 + 흐름 줄");

    let s = scenario(vec![while_loop(None, vec![http("w")])]);
    let mut mix = rate(&s, &[(0, &[20.0])]);
    mix.rows = vec![start_row()];
    let p = plan(&s, &mix).unwrap();
    assert_eq!(p.points[0].starts, [20.0]);
    assert_eq!(p.rows, [PlanRow::Start]);
    assert_eq!(p.flows, [None]);
}

#[test]
fn ties_are_shared() {
    let same = flows(&[&["a"], &["a"], &["a"]]);
    let p = plan(&same, &rate(&same, &[(0, &[90.0])])).unwrap();
    let x = &p.points[0].starts;
    assert_near(x, &[30.0; 3], "같은 흐름 셋");
    assert!(x.iter().all(|v| v.to_bits() == x[0].to_bits()), "{x:?}");

    let s = flows(&[&["a"], &["b"], &["a", "b"]]);
    for (targets, want) in [
        ([10.0, 10.0], [10.0 / 3.0, 10.0 / 3.0, 20.0 / 3.0]),
        ([30.0, 3.0], [27.0, 0.0, 3.0]),
    ] {
        let p = plan(&s, &rate(&s, &[(0, &targets)])).unwrap();
        assert_near(&p.points[0].starts, &want, "제곱합이 가장 작은 답");
        assert_eq!(p.points[0].problem, None);
    }
}

#[test]
fn small_decimal_mismatch_is_not_a_problem() {
    let s = flows(&[&["배당률"], &["배당률", "구매"]]);
    let p = plan(&s, &rate(&s, &[(0, &[33.3, 33.33])])).unwrap();
    assert_eq!(p.points[0].problem, None);
    assert_near(&p.points[0].actual, &[33.315, 33.315], "나갈 수");
}

#[test]
fn share_fix_keeps_every_count() {
    let s = in_order();
    let mut mix = share(&s, 540.0, &[40.0, 120.0, 300.0, 80.0]);
    let p = plan(&s, &mix).unwrap();
    let fixed = &p.points[0].problem.as_ref().unwrap().fixed;
    assert_near(&fixed.values, &[40.0, 300.0, 300.0, 80.0], "고친 값");
    assert_near(&[fixed.total_rps.unwrap()], &[720.0], "고친 전체 RPS");
    mix.points[0].total_rps = fixed.total_rps;
    mix.points[0].values = fixed.values.clone();
    let again = plan(&s, &mix).unwrap();
    assert_eq!(again.points[0].problem, None);
    for (new, old) in again.points[0].targets.iter().zip(&p.points[0].targets) {
        assert!(*new >= *old * (1.0 - 1e-12), "{new} < {old}");
    }
}

/// 흐름 줄은 요청 수가 아니라 고친 전체 RPS에 들지 않는다.
#[test]
fn share_fix_leaves_flow_rows_out_of_the_total() {
    let s = scenario(vec![mix_step(vec![
        vec![http("배당률#0")],
        vec![http("배당률#1"), http("구매")],
        vec![while_loop(None, vec![http("w")])],
    ])]);
    let mut mix = share(&s, 400.0, &[100.0, 300.0, 7.0]);
    mix.rows.push(flow_row("흐름3"));
    let p = plan(&s, &mix).unwrap();
    let fixed = &p.points[0].problem.as_ref().unwrap().fixed;
    assert_near(&fixed.values, &[300.0, 300.0, 7.0], "고친 값");
    assert_near(&[fixed.total_rps.unwrap()], &[600.0], "고친 전체 RPS");
}

// ---------- 성질 ----------

/// 줄 × 흐름 횟수표 하나와 그 표가 나오는 시나리오.
struct Table {
    counts: Vec<Vec<u32>>,
    s: Scenario,
    rows: Vec<Row>,
    /// 한 표 안에 작은 횟수와 큰 횟수를 섞어 뽑았다.
    mixed: bool,
}

impl Table {
    fn new(counts: Vec<Vec<u32>>) -> Self {
        let flows = counts[0].len();
        let id = |r: usize, f: usize| format!("{r}-{f}");
        let steps = (0..flows)
            .map(|f| {
                (0..counts.len())
                    .filter(|r| counts[*r][f] > 0)
                    .map(|r| repeat(counts[r][f], vec![http(&id(r, f))]))
                    .collect()
            })
            .collect();
        let rows = (0..counts.len())
            .map(|r| {
                let ids: Vec<String> = (0..flows)
                    .filter(|f| counts[r][*f] > 0)
                    .map(|f| id(r, f))
                    .collect();
                steps_row(&ids.iter().map(String::as_str).collect::<Vec<_>>())
            })
            .collect();
        Self {
            counts,
            s: scenario(vec![mix_step(steps)]),
            rows,
            mixed: false,
        }
    }

    /// 줄마다·흐름마다 적어도 한 번은 나가는 무작위 표.
    fn random(rng: &mut StdRng) -> Self {
        let (rows, flows) = (rng.gen_range(1..=12), rng.gen_range(1..=10));
        // 0·1은 작은 횟수, 2는 큰 횟수, 3은 한 표 안에 둘을 섞는다.
        let shape = rng.gen_range(0..4);
        let one_in = rng.gen_range(2..=5);
        let mut t = vec![vec![0u32; flows]; rows];
        for f in 0..flows {
            for row in t.iter_mut() {
                if rng.gen_ratio(1, one_in) {
                    let top = match shape {
                        2 => 1000,
                        3 if rng.gen_bool(0.5) => 100,
                        _ => 3,
                    };
                    row[f] = rng.gen_range(1..=top);
                }
            }
            if t.iter().all(|row| row[f] == 0) {
                t[rng.gen_range(0..rows)][f] = 1;
            }
        }
        let twins = flows > 2 && rng.gen_ratio(1, 3);
        if twins {
            for row in &mut t {
                row[flows - 1] = row[0];
            }
        }
        for row in &mut t {
            if row.iter().all(|c| *c == 0) {
                row[rng.gen_range(0..flows)] = 1;
                if twins {
                    let c = row[0].max(row[flows - 1]);
                    row[0] = c;
                    row[flows - 1] = c;
                }
            }
        }
        Self {
            mixed: shape == 3,
            ..Self::new(t)
        }
    }

    fn times(&self, x: &[f64]) -> Vec<f64> {
        self.counts
            .iter()
            .map(|row| row.iter().zip(x).map(|(c, x)| f64::from(*c) * x).sum())
            .collect()
    }

    fn plan(&self, values: &[f64]) -> MixPlan {
        let mix = RequestMix {
            entry: Entry::Rate,
            rows: self.rows.clone(),
            points: vec![point(0, values)],
            repeat: 1,
            length_seconds: Some(2_678_400),
        };
        plan(&self.s, &mix).unwrap()
    }
}

/// 합이 `total`이 되게 늘이거나 줄인다. 합이 0이면 `None`.
fn scaled(mut v: Vec<f64>, total: f64) -> Option<Vec<f64>> {
    let sum: f64 = v.iter().sum();
    if sum <= 0.0 {
        return None;
    }
    v.iter_mut().for_each(|x| *x *= total / sum);
    Some(v)
}

fn sum(v: &[f64]) -> f64 {
    v.iter().sum()
}

fn largest(v: &[f64]) -> f64 {
    v.iter().copied().fold(0.0, f64::max)
}

fn squares(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum()
}

/// 어긋난 성질의 이름. 없으면 빈 글.
fn broken(t: &Table, targets: &[f64], known: Option<&[f64]>) -> String {
    let mut out = String::new();
    let total = sum(targets);
    let p = t.plan(targets);
    let x = &p.points[0].starts;
    if !x.iter().all(|v| v.is_finite() && *v >= 0.0) {
        let _ = write!(out, " 유한하지 않거나 음수 {x:?}");
        return out;
    }
    if bits(&t.plan(targets).points[0].starts) != bits(x) {
        out.push_str(" 두 번 푼 값이 다름");
    }
    let y = t.times(x);
    if (y.iter().zip(&p.points[0].actual)).any(|(a, b)| (a - b).abs() > 1e-9 * total) {
        out.push_str(" 나갈 수가 횟수표 × 시작과 다름");
    }
    let column = |f: usize| t.counts.iter().map(move |row| f64::from(row[f]));
    for f in 0..x.len() {
        for g in 0..f {
            if column(f).eq(column(g)) && x[f].to_bits() != x[g].to_bits() {
                let _ = write!(out, " 같은 열 {g}·{f}의 값이 다름");
            }
        }
    }
    let more: Vec<f64> = targets.iter().map(|v| v * 7.3).collect();
    let p7 = t.plan(&more);
    // 답이 여럿인 표에서 횟수 크기가 섞이면 배분은 달라질 수 있고 나갈 수는 같다.
    let (got, once, scale) = if t.mixed {
        (&p7.points[0].actual, &p.points[0].actual, total)
    } else {
        (&p7.points[0].starts, x, largest(x))
    };
    for (a, b) in got.iter().zip(once) {
        let e = (a - 7.3 * b).abs() / (7.3 * scale);
        if e > 1e-9 {
            let _ = write!(out, " 7.3배 오차 {e:e}");
        }
    }
    if let Some(known) = known {
        for (a, b) in y.iter().zip(targets) {
            let e = (a - b).abs() / total;
            if e > 1e-9 {
                let _ = write!(out, " 만들 수 있는 목표의 오차 {e:e}");
            }
        }
        if squares(x) > squares(known) * (1.0 + 1e-9) {
            out.push_str(" 제곱합이 더 작은 답이 있음");
        }
        if p.points[0].problem.is_some() {
            out.push_str(" 만들 수 있는 목표에 이유가 붙음");
        }
    }
    let residual: Vec<f64> = (targets.iter().zip(&y))
        .map(|(b, y)| (b - y) / total)
        .collect();
    for f in 0..x.len() {
        let size = column(f).map(|c| c * c).sum::<f64>().sqrt();
        let w = column(f).zip(&residual).map(|(c, r)| c * r).sum::<f64>() / size;
        if w > 1e-9 || (x[f] > 1e-9 * largest(x) && w.abs() > 1e-9) {
            let _ = write!(out, " KKT 열 {f} w={w:e} x={}", x[f]);
        }
    }
    if let Some(problem) = &p.points[0].problem {
        let fixed = &problem.fixed.values;
        if fixed.iter().zip(targets).any(|(a, b)| a < b) {
            out.push_str(" 고친 값이 적은 값보다 작음");
        }
        if t.plan(fixed).points[0].problem.is_some() {
            out.push_str(" 고친 값도 만들 수 없음");
        }
        if problem.reasons.is_empty() {
            out.push_str(" 이유가 비어 있음");
        }
    }
    out
}

/// 목표의 합은 50 이하 — 고친 값의 합이 가장 커도 `50 × 줄 12 × 횟수 1,000 = 600,000`이라
/// 값의 상한에 닿지 않는다.
fn check_solver(cases: u32) {
    const SEED: u64 = 20_261_222;
    let mut rng = StdRng::seed_from_u64(SEED);
    for case in 0..cases {
        let t = Table::random(&mut rng);
        let total = rng.gen_range(1.0..=50.0);
        let raw: Vec<f64> = (0..t.counts[0].len())
            .map(|_| {
                if rng.gen_ratio(1, 3) {
                    0.0
                } else {
                    rng.r#gen::<f64>()
                }
            })
            .collect();
        let any: Vec<f64> = (0..t.counts.len())
            .map(|_| {
                if rng.gen_ratio(1, 4) {
                    0.0
                } else {
                    rng.r#gen::<f64>()
                }
            })
            .collect();
        let made = t.times(&raw);
        let by = total / sum(&made);
        if let Some(b) = scaled(made, total) {
            let known: Vec<f64> = raw.iter().map(|x| x * by).collect();
            let e = broken(&t, &b, Some(&known));
            assert!(
                e.is_empty(),
                "seed {SEED} case {case}:{e}\n{:?} {b:?}",
                t.counts
            );
        }
        if let Some(b) = scaled(any, total) {
            let e = broken(&t, &b, None);
            assert!(
                e.is_empty(),
                "seed {SEED} case {case}:{e}\n{:?} {b:?}",
                t.counts
            );
        }
    }
}

/// 작은 횟수와 큰 횟수가 섞인 표. 제곱합을 줄이는 단계가 끝자리 오차로 어긋나도 나가는 양은 지킨다.
#[test]
fn mixed_counts_keep_the_nearest_load() {
    let t = Table::new(vec![
        vec![835, 1, 0, 0, 0, 0, 0, 835, 1, 835],
        vec![0, 272, 216, 797, 956, 92, 1, 907, 0, 0],
        vec![1, 0, 469, 0, 0, 3, 0, 0, 0, 1],
    ]);
    let targets = [
        0.253_138_648_138_103_83,
        0.219_984_730_596_906_6,
        0.735_599_942_252_182_2,
    ];
    let e = broken(&t, &targets, None);
    assert!(e.is_empty(), "{e}");
}

#[test]
fn solver_properties() {
    check_solver(5_000);
}

#[test]
#[ignore = "오래 걸린다 — release에서 손으로"]
fn solver_properties_many() {
    check_solver(200_000);
}

// ---------- 검사 ----------

#[test]
fn rejects() {
    // 앞 a, 흐름1 = b, 흐름2 = 셀 수 없는 w·안 나가는 n, 준비 스텝 s.
    let mut s = scenario(vec![
        http("a"),
        mix_step(vec![
            vec![http("b")],
            vec![
                while_loop(None, vec![http("w")]),
                repeat(0, vec![http("n")]),
            ],
        ]),
    ]);
    s.setup = Some(handicap_engine::SetupSection {
        steps: vec![http("s")],
    });
    let base = RequestMix {
        entry: Entry::Rate,
        rows: vec![steps_row(&["a"]), steps_row(&["b"]), flow_row("흐름2")],
        points: vec![
            point(0, &[3.0, 2.0, 1.0]),
            point(10, &[3.0, 2.0, 1.0]),
            point(20, &[3.0, 2.0, 1.0]),
        ],
        repeat: 1,
        length_seconds: None,
    };
    assert!(plan(&s, &base).is_ok());

    let one = |m: &mut RequestMix| {
        m.points.truncate(1);
        m.length_seconds = Some(60);
    };
    let as_share = |m: &mut RequestMix| {
        m.entry = Entry::Share;
        m.points.iter_mut().for_each(|p| p.total_rps = Some(5.0));
    };
    type Change<'a> = Box<dyn Fn(&mut RequestMix) + 'a>;
    let cases: Vec<(Change, &str)> = vec![
        (Box::new(|m| m.rows.clear()), "줄이 하나 이상 필요합니다"),
        (
            Box::new(|m| m.rows = vec![steps_row(&["a"]); MAX_ROWS + 1]),
            "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다",
        ),
        (
            Box::new(|m| m.rows[1].flow = Some("흐름2".into())),
            "2번째 줄에는 steps·flow·start 가운데 하나만 적습니다",
        ),
        (
            Box::new(|m| m.rows[2].flow = None),
            "3번째 줄에는 steps·flow·start 가운데 하나만 적습니다",
        ),
        (
            Box::new(|m| {
                m.rows[2] = Row {
                    start: Some(false),
                    ..start_row()
                }
            }),
            "3번째 줄에는 steps·flow·start 가운데 하나만 적습니다",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&[])),
            "2번째 줄에 스텝이 없습니다",
        ),
        (
            Box::new(|m| {
                m.rows[1].steps.as_mut().unwrap()[0].url = "가".repeat(MAX_ROW_URL_CHARS + 1)
            }),
            "2번째 줄의 주소가 2,000자를 넘습니다",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["b", "없음\n\u{202E}"])),
            "2번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: 없음??",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["s"])),
            "2번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: s",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["mix"])),
            "2번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: mix",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["b", "w"])),
            "스텝 「w」은 조건에 따라 달라 목표를 적을 수 없습니다",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["b", "n"])),
            "스텝 「n」은 나가지 않는 요청이라 목표를 적을 수 없습니다",
        ),
        (
            Box::new(|m| m.rows[1] = steps_row(&["b", "a"])),
            "스텝 「a」이 두 번 들어 있습니다",
        ),
        (
            Box::new(|m| m.rows[2] = flow_row("없음")),
            "3번째 줄의 흐름을 시나리오에서 찾을 수 없습니다",
        ),
        (
            Box::new(|m| m.rows[2] = flow_row("흐름1")),
            "1번째 흐름에는 목표를 적을 수 있는 요청이 있어 흐름 줄을 쓸 수 없습니다",
        ),
        (
            Box::new(|m| m.rows.push(flow_row("흐름2"))),
            "2번째 흐름의 줄이 두 번 들어 있습니다",
        ),
        (
            Box::new(|m| m.rows.push(start_row())),
            "시작 줄은 흐름 나누기가 없고 목표를 적을 수 있는 요청도 없는 시나리오에만 쓸 수 있습니다",
        ),
        (
            Box::new(|m| {
                m.rows.remove(1);
            }),
            "스텝 「b」의 목표가 없습니다",
        ),
        (
            Box::new(|m| {
                m.rows.pop();
            }),
            "2번째 흐름에는 목표를 적을 수 있는 요청이 없어 흐름 줄이 필요합니다",
        ),
        (
            Box::new(|m| m.points.clear()),
            "시점은 1개 이상 100개 이하여야 합니다",
        ),
        (
            Box::new(|m| m.points = vec![m.points[0].clone(); MAX_POINTS + 1]),
            "시점은 1개 이상 100개 이하여야 합니다",
        ),
        (
            Box::new(|m| m.points[1].name = "가".repeat(101)),
            "2번째 시점의 이름은 100자 이하여야 합니다",
        ),
        (
            Box::new(|m| {
                m.points[0].name = "\n".into();
                m.points[1].name = "가".repeat(101);
            }),
            "2번째 시점의 이름은 100자 이하여야 합니다",
        ),
        (
            Box::new(|m| m.points[1].name = "가\u{2028}".into()),
            "2번째 시점의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다",
        ),
        (
            Box::new(move |m| {
                one(m);
                m.points[0].at_seconds = 5;
            }),
            "시점이 하나면 at_seconds는 0이어야 합니다",
        ),
        (
            Box::new(move |m| {
                one(m);
                m.length_seconds = None;
            }),
            "시점이 하나면 length_seconds(1 이상)가 필요합니다",
        ),
        (
            Box::new(move |m| {
                one(m);
                m.length_seconds = Some(0);
            }),
            "시점이 하나면 length_seconds(1 이상)가 필요합니다",
        ),
        (
            Box::new(|m| m.points[2].at_seconds = 10),
            "3번째 시점의 시각은 앞 시점보다 뒤여야 합니다",
        ),
        (
            Box::new(|m| m.length_seconds = Some(20)),
            "시점이 둘 이상이면 length_seconds를 쓸 수 없습니다",
        ),
        (
            Box::new(|m| m.repeat = 0),
            "반복은 1 이상 1,000 이하여야 합니다",
        ),
        (
            Box::new(|m| m.repeat = MAX_REPEAT + 1),
            "반복은 1 이상 1,000 이하여야 합니다",
        ),
        (
            Box::new(|m| {
                m.points[2].at_seconds = 1_339_201;
                m.repeat = 2;
            }),
            "전체 길이는 2,678,400초(31일) 이하여야 합니다",
        ),
        (
            Box::new(|m| {
                m.points[1].values.pop();
            }),
            "2번째 시점의 값 개수가 줄 개수와 다릅니다",
        ),
        (
            Box::new(|m| m.points[1].values[0] = f64::NAN),
            "2번째 시점의 값은 0 이상 1,000,000 이하여야 합니다",
        ),
        (
            Box::new(|m| m.points[1].values[0] = -1.0),
            "2번째 시점의 값은 0 이상 1,000,000 이하여야 합니다",
        ),
        (
            Box::new(|m| m.points[1].values[0] = 1_000_000.5),
            "2번째 시점의 값은 0 이상 1,000,000 이하여야 합니다",
        ),
        (
            Box::new(move |m| {
                as_share(m);
                m.points[2].total_rps = Some(f64::INFINITY);
            }),
            "3번째 시점의 값은 0 이상 1,000,000 이하여야 합니다",
        ),
        (
            Box::new(move |m| {
                as_share(m);
                m.points[1].total_rps = None;
            }),
            "2번째 시점에 total_rps가 필요합니다",
        ),
        (
            Box::new(|m| m.points[1].total_rps = Some(5.0)),
            "횟수로 적을 때는 total_rps를 쓸 수 없습니다",
        ),
        (
            // 흐름 줄의 값은 비율이 아니다.
            Box::new(move |m| {
                as_share(m);
                m.points[1].values = vec![0.0, 0.0, 1.0];
            }),
            "2번째 시점의 비율 합이 0입니다",
        ),
        (
            Box::new(|m| m.points[1].values = vec![999_999.0, 0.0, 2.0]),
            "2번째 시점의 합이 1,000,000을 넘습니다",
        ),
        (
            Box::new(move |m| {
                as_share(m);
                m.points[1].total_rps = Some(1_000_000.0);
            }),
            "2번째 시점의 합이 1,000,000을 넘습니다",
        ),
        (
            Box::new(|m| m.points.iter_mut().for_each(|p| p.values = vec![0.0; 3])),
            "적어도 한 시점에 0보다 큰 값이 있어야 합니다",
        ),
        (
            // 흐름 줄만 0.025/초 × 20초 = 0.5번.
            Box::new(|m| {
                (m.points.iter_mut()).for_each(|p| p.values = vec![0.025, 0.0, 0.025]);
            }),
            "보낼 요청이 없습니다",
        ),
    ];
    for (change, want) in &cases {
        let mut mix = base.clone();
        change(&mut mix);
        assert_eq!(plan(&s, &mix).unwrap_err(), *want);
    }

    let empty = scenario(vec![]);
    assert_eq!(
        plan(&empty, &base).unwrap_err(),
        "본 스텝이 없는 시나리오는 요청별 목표로 실행할 수 없습니다"
    );
    let only_while = scenario(vec![while_loop(None, vec![http("w")])]);
    let mut mix = rate(&only_while, &[(0, &[1.0, 1.0])]);
    mix.rows = vec![start_row(), start_row()];
    assert_eq!(
        plan(&only_while, &mix).unwrap_err(),
        "시작 줄은 하나만 쓸 수 있습니다"
    );
}

/// 표의 순서대로 — 뒤 줄의 앞선 검사가 앞 줄의 나중 검사를 이긴다.
#[test]
fn first_check_in_the_table_wins() {
    let s = flows(&[&["a"], &["b"]]);
    let mut mix = rate(&s, &[(0, &[1.0, 1.0])]);
    mix.rows[0] = steps_row(&["없음"]);
    mix.rows[1] = steps_row(&[]);
    mix.repeat = 0;
    assert_eq!(plan(&s, &mix).unwrap_err(), "2번째 줄에 스텝이 없습니다");
}

#[test]
fn unknown_id_is_cut_to_100_chars() {
    let s = flows(&[&["a"]]);
    let mut mix = rate(&s, &[(0, &[1.0])]);
    mix.rows[0] = steps_row(&["가".repeat(150).as_str()]);
    assert_eq!(
        plan(&s, &mix).unwrap_err(),
        format!(
            "1번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: {}",
            "가".repeat(100)
        )
    );
}

#[test]
fn limits_are_inclusive() {
    let ids: Vec<String> = (0..MAX_ROWS).map(|i| format!("s{i}")).collect();
    let s = scenario(ids.iter().map(|id| http(id)).collect());
    let mut mix = rate(&s, &[(0, &[1.0; MAX_ROWS])]);
    assert_eq!(mix.rows.len(), MAX_ROWS);
    mix.rows[0].steps.as_mut().unwrap()[0].url = "가".repeat(MAX_ROW_URL_CHARS);
    mix.points[0].name = "가".repeat(100);
    plan(&s, &mix).unwrap();

    let s = flows(&[&["a"]]);
    let points: Vec<(u32, &[f64])> = (0..MAX_POINTS as u32)
        .map(|i| (i, [1_000_000.0].as_slice()))
        .collect();
    plan(&s, &rate(&s, &points)).unwrap();

    let mut mix = rate(&s, &[(0, &[1.0])]);
    mix.repeat = MAX_REPEAT;
    plan(&s, &mix).unwrap();
    mix.repeat = 2;
    mix.length_seconds = Some(1_339_200);
    assert_eq!(plan(&s, &mix).unwrap().total_seconds, 2_678_400);

    // 비율로 나눈 끝자리 때문에 전체 1,000,000이 넘는 것으로 세지 않는다.
    let three = flows(&[&["a"], &["b"], &["c"], &["d"], &["e"], &["f"]]);
    let ratio = [0.1, 0.2, 0.3, 0.7, 1.1, 1.3];
    plan(&three, &share(&three, 1_000_000.0, &ratio)).unwrap();
}

// ---------- 구간과 넓이 ----------

#[test]
fn plan_shape() {
    let s = flows(&[&["a"]]);
    let p = plan(&s, &rate(&s, &[(30, &[4.0]), (90, &[10.0])])).unwrap();
    let shape: Vec<(u32, f64, f64)> = p
        .segments
        .iter()
        .map(|g| (g.duration_seconds, g.start[0], g.end[0]))
        .collect();
    assert_eq!(shape, [(30, 4.0, 4.0), (60, 4.0, 10.0)]);
    assert_eq!((p.length_seconds, p.total_seconds), (90, 90));

    let p = plan(&s, &rate(&s, &[(0, &[4.0])])).unwrap();
    assert_eq!(p.segments.len(), 1);
    assert_eq!(p.segments[0].duration_seconds, 60);
    assert_eq!(p.length_seconds, 60);

    let s = alone();
    let mut mix = rate(&s, &RACE);
    mix.repeat = 2;
    let p = plan(&s, &mix).unwrap();
    assert_eq!(
        (p.repeat, p.length_seconds, p.total_seconds),
        (2, 660, 1320)
    );
    assert!(near(p.peak_starts, 540.0));
    assert_eq!(p.peak_starts_ceil(), 540);
    assert_near(
        &p.expected_requests(),
        &[52_800.0, 90_600.0, 93_300.0, 32_100.0],
        "나갈 수",
    );
    let until = |t| arrivals_until(&p.segments, p.repeat, t);
    assert_near(
        &[until(660.0), until(9999.0), until(960.0)],
        &[134_400.0, 268_800.0, 134_400.0 + 33_000.0],
        "반복 경계를 넘는 넓이",
    );
    assert_eq!((until(0.0), until(-1.0), until(f64::NAN)), (0.0, 0.0, 0.0));
}

#[test]
fn segments_of_holds_both_ends() {
    let (a, b) = ([1.0, 2.0], [3.0, 4.0]);
    let got = segments_of(&[(5, &a), (15, &b)], 20);
    let shape: Vec<(u32, &[f64], &[f64])> = got
        .iter()
        .map(|g| (g.duration_seconds, g.start.as_slice(), g.end.as_slice()))
        .collect();
    let want: [(u32, &[f64], &[f64]); 3] = [(5, &a, &a), (10, &a, &b), (5, &b, &b)];
    assert_eq!(shape, want);
}

#[test]
fn peak_is_rounded_up_but_not_by_noise() {
    let s = flows(&[&["a"]]);
    for (v, want) in [(540.0, 540), (540.000_000_1, 540), (540.2, 541), (0.3, 1)] {
        let p = plan(&s, &rate(&s, &[(0, &[v])])).unwrap();
        assert_eq!(p.peak_starts_ceil(), want, "{v}");
    }
}

#[test]
fn first_arrival() {
    let s = flows(&[&["a"]]);
    let at = |mix: &RequestMix| plan(&s, mix).unwrap().first_arrival_seconds;
    assert_eq!(at(&rate(&s, &[(0, &[40.0])])), 1);
    // 600초까지 0, 그 뒤 60초에 0 → 10: √6 = 2.449초.
    let late: [(u32, &[f64]); 3] = [(0, &[0.0]), (600, &[0.0]), (660, &[10.0])];
    assert_eq!(at(&rate(&s, &late)), 603);
    // 한 번에 0.4번뿐이라 둘째 반복의 2.5초에 나간다.
    let mut slow = rate(&s, &[(0, &[0.04])]);
    slow.length_seconds = Some(10);
    slow.repeat = 5;
    assert_eq!(at(&slow), 13);
}

// ---------- 설정 읽고 쓰기 ----------

#[test]
fn config_round_trip() {
    let json = r#"{
      "entry": "rate",
      "rows": [
        {"steps": [{"id": "01A", "url": "GET {{base}}/races"}]},
        {"steps": [{"id": "01B", "url": "GET {{base}}/odds"}, {"id": "01C", "url": "GET {{base}}/odds/"}]},
        {"flow": "대기열 확인"}
      ],
      "points": [
        {"name": "발매 시작", "at_seconds": 0,   "values": [40, 40, 1]},
        {"name": "마감",      "at_seconds": 600, "values": [40, 300, 1]}
      ],
      "repeat": 2
    }"#;
    let mix: RequestMix = serde_json::from_str(json).unwrap();
    assert_eq!(mix.points[1].values, [40.0, 300.0, 1.0]);
    let written = serde_json::to_string(&mix).unwrap();
    assert_eq!(serde_json::from_str::<RequestMix>(&written).unwrap(), mix);
    for key in ["length_seconds", "total_rps", "start", "null"] {
        assert!(!written.contains(key), "{key}: {written}");
    }
    assert_eq!(written.matches("\"flow\"").count(), 1);
    assert_eq!(written.matches("\"steps\"").count(), 2);

    let shared = r#"{"entry":"share","rows":[{"start":true}],"points":[{"name":"","at_seconds":0,"total_rps":5.0,"values":[1.0]}],"repeat":1,"length_seconds":60}"#;
    let mix: RequestMix = serde_json::from_str(shared).unwrap();
    assert_eq!(serde_json::to_string(&mix).unwrap(), shared);

    for (from, to) in [
        ("\"repeat\"", "\"x\": 1, \"repeat\""),
        ("{\"flow\"", "{\"x\": 1, \"flow\""),
        ("{\"name\": \"마감\"", "{\"x\": 1, \"name\": \"마감\""),
        ("{\"id\": \"01A\"", "{\"x\": 1, \"id\": \"01A\""),
    ] {
        let bad = json.replacen(from, to, 1);
        assert_ne!(bad, json, "{from}");
        assert!(serde_json::from_str::<RequestMix>(&bad).is_err(), "{to}");
    }
}

// ---------- 시간 ----------

/// 흐름 50 × 시점 100. 다섯 모양에서 `plan` 한 번의 최댓값을 찍는다. 줄 200의 셋은 모두 만들 수
/// 없는 목표이고, 줄이 흐름보다 적은 둘은 흐름 대부분이 0인 만들 수 있는 목표다(`smallest`의 걸음이 많다).
#[test]
#[ignore = "시간 재기 — release에서 --nocapture로"]
fn plan_cost() {
    for (what, rows, distinct_rows, top, one_in) in [
        ("빽빽함", 200, 200, 3, 5),
        ("계수 부족", 200, 30, 3, 5),
        ("횟수 1–1000", 200, 200, 1000, 5),
        ("줄 20 빽빽함", 20, 20, 3, 1),
        ("줄 25 횟수 u32::MAX까지 섞음", 25, 25, u32::MAX, 3),
    ] {
        let few_rows = rows < 50;
        let mut worst = 0.0f64;
        for seed in 0..6 {
            let mut rng = StdRng::seed_from_u64(12_345 + seed * 7_919);
            let mut counts: Vec<Vec<u32>> = vec![];
            for r in 0..rows {
                let row = if r < distinct_rows {
                    let mut row: Vec<u32> = (0..50)
                        .map(|_| {
                            if !rng.gen_ratio(1, one_in) {
                                return 0;
                            }
                            let top = if top == u32::MAX && rng.gen_bool(0.5) {
                                3
                            } else {
                                top
                            };
                            rng.gen_range(1..=top)
                        })
                        .collect();
                    if row.iter().all(|c| *c == 0) {
                        row[r % 50] = 1;
                    }
                    row
                } else {
                    counts[r % distinct_rows].clone()
                };
                counts.push(row);
            }
            let t = Table::new(counts);
            let points: Vec<Point> = (0..100)
                .map(|i| {
                    let v: Vec<f64> = if few_rows {
                        let mut x: Vec<f64> = (0..50)
                            .map(|_| {
                                if rng.gen_ratio(1, 10) {
                                    rng.r#gen()
                                } else {
                                    0.0
                                }
                            })
                            .collect();
                        x[i as usize % 50] = 1.0;
                        scaled(t.times(&x), 500_000.0).unwrap()
                    } else {
                        (0..rows).map(|_| rng.gen_range(0.0..300.0)).collect()
                    };
                    point(i * 26_000, &v)
                })
                .collect();
            let mix = RequestMix {
                entry: Entry::Rate,
                rows: t.rows.clone(),
                points,
                repeat: 1,
                length_seconds: None,
            };
            let began = Instant::now();
            let p = plan(&t.s, &mix).unwrap();
            worst = worst.max(began.elapsed().as_secs_f64());
            assert!(few_rows || p.points.iter().all(|p| p.problem.is_some()));
        }
        println!("{what}: 최댓값 {worst:.3}초");
    }
}
