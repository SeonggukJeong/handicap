use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::server::{Behavior, BehaviorFn};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suite {
    Full,
    Short,
    /// 전체 판의 run 하나짜리 시험 — `just verify-print`가 부른다.
    Print,
    /// 전체 판의 주소 하나짜리 시험 다섯 — `just verify-tools`가 부른다(k6와 같은 정답으로 견주기).
    Tools,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LatencyMode {
    Judged,
    LowerOnly,
}

pub struct CaseSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub condition: String,
    pub behavior: BehaviorFn,
    pub profile: Value,
    pub duration_secs: u64,
    pub step_timeout_secs: Option<u32>,
    pub samples: &'static [&'static str],
    pub latency: LatencyMode,
    pub check_download: bool,
    pub check_dropped: bool,
    pub check_rate: bool,
    pub structure: Option<Structure>,
    pub prep: Prep,
    /// 초별 줄을 만든다.
    pub seconds: bool,
    /// 본문까지 표준편차 줄을 만든다.
    pub stdev: bool,
    /// 유지 구간을 준 시험이면 그 정의.
    pub steady: Option<SteadyDef>,
    /// 60초를 넘는 응답이 든 시험 — 최대·잘림 표시를 약속대로 맞댄다.
    pub over60: bool,
    /// 비교 시험이면 run마다의 정의. 그 밖의 시험은 None.
    pub compare: Option<CompareDef>,
    /// 허용 폭을 빌릴 시험의 id. None이면 자기 id의 허용 폭을 쓴다.
    pub tolerance_id: Option<&'static str>,
}

impl CaseSpec {
    /// 허용 폭 함수에 넘기는 id — 빌린 시험이 있으면 그 id.
    pub fn tol_id(&self) -> &'static str {
        self.tolerance_id.unwrap_or(self.id)
    }
}

/// 비교 시험: 같은 시나리오로 차례로 만드는 run들. run마다의 `CaseSpec`은 부모와 `id`·`title`이 같다.
pub struct CompareDef {
    pub runs: Vec<CaseSpec>,
}

/// 유지 구간 기준 시험의 시간 정의(초).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SteadyDef {
    pub ramp_secs: u32,
    pub hold_secs: u32,
    pub discard_secs: u32,
}

/// 시험을 돌리기 전에 대상 설정에 필요한 준비.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prep {
    None,
    CapacityVus(u32),
    OpenWorkers(u32),
    /// 그 VU 수가 부하기 한 대에 들어가야 한다.
    SingleWorker(u32),
    /// 대상의 run 감시 여유(초)가 이 값 이상이어야 한다. 풀 모드·붙기 방식에서도 읽기만 한다.
    BackstopGrace(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Steps,
    Loop { repeat: u32 },
    LoopWhile { max: u32 },
    Branch,
    Parallel,
    Setup,
    Redirect,
}

#[derive(Clone, Copy, Debug)]
pub struct StepDef {
    pub name: &'static str,
    pub id: &'static str,
    /// 주소에 `&l=${loop_index}`를 싣는다(반복 본문).
    pub in_loop: bool,
    /// 준비 스텝.
    pub setup: bool,
    /// 리다이렉트를 따라가서만 닿는 스텝(시나리오·리포트에 없음).
    pub followed: bool,
}

#[derive(Clone, Debug)]
pub struct Structure {
    pub shape: Shape,
    pub steps: Vec<StepDef>,
    /// loop·if·parallel 노드의 id. Steps·Setup은 None.
    pub node_id: Option<&'static str>,
    pub fanout: Option<Fanout>,
}

/// 부하기 여러 대 시험의 나눔. `total` = VU 수(`by_rate`면 슬롯 수).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fanout {
    pub workers: u32,
    pub total: u32,
    pub by_rate: bool,
}

/// 응답 종류 표시(Behavior.mark → Record.mark).
pub const MARK_KIND_A: u8 = 1;
pub const MARK_KIND_B: u8 = 2;
pub const MARK_KIND_C: u8 = 3;
pub const MARK_DONE: u8 = 1;

const NODE_ID: &str = "01HX0000000000000000000020";

/// 시나리오의 유일한 스텝 id. 리포트의 스텝별 두 기준 통계에서 이 줄을 읽는다.
pub const STEP_ID: &str = "01HX0000000000000000000001";

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn plain(delay: Duration, status: u16) -> Behavior {
    Behavior {
        head_delay: delay,
        status,
        body_bytes: 0,
        body_spread: Duration::ZERO,
        close: false,
        json: None,
        mark: 0,
        location: None,
        avoid_edge: false,
    }
}

fn closed_loop(vus: u32, secs: u64) -> Value {
    json!({ "vus": vus, "duration_seconds": secs, "latency_basis": "body" })
}

fn open_loop(rps: u32, secs: u64) -> Value {
    json!({
        "target_rps": rps, "max_in_flight": 20, "duration_seconds": secs, "latency_basis": "body"
    })
}

fn base(
    id: &'static str,
    title: &'static str,
    condition: String,
    behavior: BehaviorFn,
    profile: Value,
    secs: u64,
) -> CaseSpec {
    CaseSpec {
        id,
        title,
        condition,
        behavior,
        profile,
        duration_secs: secs,
        step_timeout_secs: None,
        samples: &[""],
        latency: LatencyMode::Judged,
        check_download: false,
        check_dropped: false,
        check_rate: false,
        structure: None,
        prep: Prep::None,
        seconds: false,
        stdev: false,
        steady: None,
        over60: false,
        compare: None,
        tolerance_id: None,
    }
}

fn spread_behavior() -> BehaviorFn {
    // 지연 = 5,000 + (순번 × 7,919) % 40,000 µs. 7,919와 그 3배는 40,000과 서로소라
    // 통과·실패·모든 요청 어느 표본에서도 지연이 겹치거나 무리를 짓지 않는다.
    Arc::new(|r| Behavior {
        avoid_edge: true,
        ..plain(
            Duration::from_micros(5_000 + (r.seq * 7_919) % 40_000),
            if r.seq % 3 == 0 { 500 } else { 200 },
        )
    })
}

pub fn steady_case(vus: u32, def: SteadyDef) -> CaseSpec {
    let SteadyDef {
        ramp_secs: ramp,
        hold_secs: hold,
        discard_secs: discard,
    } = def;
    let total = ramp + hold;
    let mut c = base(
        "steady",
        "유지 구간 기준",
        format!(
            "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU {vus} · 상승 {ramp}초 · 유지 {hold}초(앞 {discard}초 버림)"
        ),
        spread_behavior(),
        json!({
            "vus": vus,
            "ramp_up_seconds": ramp,
            "duration_seconds": total,
            "latency_basis": "body",
            "steady": {"ramp_seconds": ramp, "hold_seconds": hold, "discard_seconds": discard}
        }),
        u64::from(total),
    );
    c.samples = &["passed", "failed", "all"];
    c.seconds = true;
    c.stdev = true;
    c.steady = Some(def);
    c.prep = Prep::SingleWorker(vus);
    c
}

pub fn over60_case() -> CaseSpec {
    let mut c = base(
        "over60",
        "60초를 넘는 응답",
        "첫 요청은 61초, 나머지는 10ms · 응답은 초 가운데 구간에만 · VU 3 · 10초 · HTTP 타임아웃 90초"
            .to_string(),
        Arc::new(|r| Behavior {
            avoid_edge: true,
            ..plain(
                if r.seq == 0 {
                    Duration::from_secs(61)
                } else {
                    ms(10)
                },
                200,
            )
        }),
        json!({
            "vus": 3, "duration_seconds": 10, "latency_basis": "body", "http_timeout_seconds": 90
        }),
        10,
    );
    c.seconds = true;
    c.stdev = true;
    c.over60 = true;
    c.prep = Prep::BackstopGrace(60);
    c
}

pub fn spread_case(vus: u32, secs: u64) -> CaseSpec {
    let mut c = base(
        "spread",
        "초별 값·퍼진 지연",
        format!(
            "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU {vus} · {secs}초"
        ),
        spread_behavior(),
        closed_loop(vus, secs),
        secs,
    );
    c.samples = &["passed", "failed", "all"];
    c.seconds = true;
    c.stdev = true;
    c
}

fn fixed(vus: u32, secs: u64) -> CaseSpec {
    base(
        "fixed",
        "고정 지연",
        format!("20ms 고정 · VU {vus} · {secs}초"),
        Arc::new(|_| plain(ms(20), 200)),
        closed_loop(vus, secs),
        secs,
    )
}

fn errors(vus: u32, secs: u64) -> CaseSpec {
    let mut c = base(
        "errors",
        "오류 응답 혼합",
        format!("20건 중 1건 500, 1건 404, 나머지 200(30ms) · VU {vus} · {secs}초"),
        Arc::new(|r| match r.seq % 20 {
            0 => plain(ms(2), 500),
            1 => plain(ms(2), 404),
            _ => plain(ms(30), 200),
        }),
        closed_loop(vus, secs),
        secs,
    );
    c.samples = &["passed", "failed", "all"];
    c
}

fn timeout(vus: u32, secs: u64) -> CaseSpec {
    let mut c = base(
        "timeout",
        "응답 없음",
        format!(
            "10건 중 1건은 3초 붙잡아 응답 없음(스텝 타임아웃 1초), 나머지 5ms · VU {vus} · {secs}초"
        ),
        Arc::new(|r| {
            if r.seq % 10 == 0 {
                plain(Duration::from_secs(3), 200)
            } else {
                plain(ms(5), 200)
            }
        }),
        closed_loop(vus, secs),
        secs,
    );
    c.step_timeout_secs = Some(1);
    c.latency = LatencyMode::LowerOnly;
    c
}

/// 비교 시험의 부모. `behavior`·`profile`·`structure`·`duration_secs`는 run 1의 것이다.
fn compare_parent(condition: String, prep: Prep, mut runs: Vec<CaseSpec>) -> CaseSpec {
    for r in &mut runs {
        r.condition.clone_from(&condition);
    }
    let first = &runs[0];
    let mut parent = base(
        first.id,
        first.title,
        condition,
        first.behavior.clone(),
        first.profile.clone(),
        first.duration_secs,
    );
    parent.structure.clone_from(&first.structure);
    parent.prep = prep;
    parent.compare = Some(CompareDef { runs });
    parent
}

/// 비교 시험의 run 하나. 조건 글은 `compare_parent`가 채운다.
fn compare_run(
    id: &'static str,
    title: &'static str,
    behavior: BehaviorFn,
    profile: Value,
    secs: u64,
    structure: Option<Structure>,
) -> CaseSpec {
    let mut c = base(id, title, String::new(), behavior, profile, secs);
    c.structure = structure;
    c
}

fn steps_structure(steps: Vec<StepDef>) -> Structure {
    Structure {
        shape: Shape::Steps,
        steps,
        node_id: None,
        fanout: None,
    }
}

const STEP_A: &str = "01HX0000000000000000000011";
const STEP_B: &str = "01HX0000000000000000000012";
const STEP_C: &str = "01HX0000000000000000000013";

/// 비교 시험 「달라진 run 셋」: 같은 시나리오(스텝 a·b)를 응답만 바꿔 세 번.
pub fn cmp_change_case(secs: u64) -> CaseSpec {
    let run = |behavior: BehaviorFn| {
        compare_run(
            "cmp_change",
            "달라진 run 셋",
            behavior,
            closed_loop(5, secs),
            secs,
            Some(steps_structure(vec![def("a", STEP_A), def("b", STEP_B)])),
        )
    };
    let runs = vec![
        run(Arc::new(|r| match r.step {
            "a" => plain(ms(5), 200),
            "b" => plain(ms(20), 200),
            _ => not_found(),
        })),
        run(Arc::new(|r| match r.step {
            "a" => plain(ms(15), 200),
            "b" => plain(ms(40), if r.step_seq % 10 == 0 { 500 } else { 200 }),
            _ => not_found(),
        })),
        run(Arc::new(|r| match r.step {
            "a" | "b" => plain(ms(2), 500),
            _ => not_found(),
        })),
    ];
    compare_parent(
        format!(
            "run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · {secs}초"
        ),
        Prep::None,
        runs,
    )
}

/// 비교 시험 「스텝 구성이 다른 run」: run 1은 스텝 a·b, run 2는 스텝 a·c.
pub fn cmp_steps_case() -> CaseSpec {
    let run = |second: &'static str, second_id: &'static str, delay: u64| {
        compare_run(
            "cmp_steps",
            "스텝 구성이 다른 run",
            Arc::new(move |r| {
                if r.step == "a" {
                    plain(ms(5), 200)
                } else if r.step == second {
                    plain(ms(delay), 200)
                } else {
                    not_found()
                }
            }),
            closed_loop(5, 5),
            5,
            Some(steps_structure(vec![
                def("a", STEP_A),
                def(second, second_id),
            ])),
        )
    };
    compare_parent(
        "run 1: a 5ms → b 20ms · run 2: a 5ms → c 40ms · VU 5 · 5초".to_string(),
        Prep::None,
        vec![run("b", STEP_B, 20), run("c", STEP_C, 40)],
    )
}

/// 비교 시험 「준비 스텝·유지 구간」: 준비 스텝이 있는 run 둘과 없는 run 하나.
pub fn cmp_setup_case() -> CaseSpec {
    let behavior: BehaviorFn = Arc::new(|r| match r.step {
        "s" => match r.v {
            Some(v) if v % 5 != 0 => {
                json_plain(ms(20), 200, Some(format!("{{\"token\":\"t{v}\"}}")), 0)
            }
            _ => plain(ms(20), 500),
        },
        "m" => plain(ms(10), 200),
        _ => not_found(),
    });
    let with_setup = || Structure {
        shape: Shape::Setup,
        steps: vec![
            StepDef {
                setup: true,
                ..def("s", STEP_A)
            },
            def("m", STEP_B),
        ],
        node_id: None,
        fanout: None,
    };
    let run = |profile: Value, secs: u64, structure: Structure| {
        compare_run(
            "cmp_setup",
            "준비 스텝·유지 구간",
            behavior.clone(),
            profile,
            secs,
            Some(structure),
        )
    };
    let runs = vec![
        run(
            json!({
                "vus": 10, "ramp_up_seconds": 0, "duration_seconds": 6, "latency_basis": "body",
                "steady": {"ramp_seconds": 0, "hold_seconds": 6, "discard_seconds": 1}
            }),
            6,
            with_setup(),
        ),
        run(closed_loop(5, 5), 5, with_setup()),
        run(
            closed_loop(5, 5),
            5,
            steps_structure(vec![def("m", STEP_B)]),
        ),
    ];
    compare_parent(
        "run 1: 준비 s 20ms(VU 10 중 2는 500) 뒤 m 10ms · VU 10 · 유지 6초(앞 1초 버림) · run 2: 같은 시나리오 · VU 5 · 5초 · run 3: 준비 없이 m 10ms · VU 5 · 5초".to_string(),
        Prep::None,
        runs,
    )
}

/// 비교 시험 「60초로 잘린 값」: run 2의 첫 요청이 61초 걸린다.
pub fn cmp_over60_case() -> CaseSpec {
    let run = |first: Duration| {
        compare_run(
            "cmp_over60",
            "60초로 잘린 값",
            Arc::new(move |r| plain(if r.seq == 0 { first } else { ms(10) }, 200)),
            json!({
                "vus": 3, "duration_seconds": 10, "latency_basis": "body", "http_timeout_seconds": 90
            }),
            10,
            None,
        )
    };
    compare_parent(
        "run 1: 모두 10ms · run 2: 첫 요청은 61초, 나머지는 10ms · VU 3 · 10초 · HTTP 타임아웃 90초"
            .to_string(),
        Prep::BackstopGrace(60),
        vec![run(ms(10)), run(Duration::from_secs(61))],
    )
}

/// 비교 시험 「합격 기준을 건 쌍」: 같은 기준을 건 run 둘, run 1은 못 지키고 run 2는 지킨다.
pub fn cmp_crit_case() -> CaseSpec {
    let mut profile = closed_loop(5, 5);
    profile["criteria"] = json!({"max_p95_ms": 50, "max_mean_ms": 30, "max_error_rate": 0.01});
    let run = |behavior: BehaviorFn| {
        compare_run(
            "cmp_crit",
            "합격 기준을 건 쌍",
            behavior,
            profile.clone(),
            5,
            Some(steps_structure(vec![def("a", STEP_A), def("b", STEP_B)])),
        )
    };
    let runs = vec![
        run(Arc::new(|r| match r.step {
            "a" => plain(ms(10), 200),
            "b" => plain(ms(80), if r.step_seq % 10 == 0 { 500 } else { 200 }),
            _ => not_found(),
        })),
        run(Arc::new(|r| match r.step {
            "a" => plain(ms(10), 200),
            "b" => plain(ms(20), 200),
            _ => not_found(),
        })),
    ];
    compare_parent(
        "run 1: a 10ms → b 80ms(10건 중 1건 500) · run 2: a 10ms → b 20ms · 합격 기준 3개(95% 50ms · 평균 30ms · 오류율 1%) · VU 5 · 5초".to_string(),
        Prep::None,
        runs,
    )
}

/// 붙기 방식에서 만들 (시나리오 수, run 수). 부하기 구성을 바꿔야 하는 시험(`CapacityVus`)은 세지 않는다.
pub fn attach_counts(cases: &[CaseSpec]) -> (usize, usize) {
    cases
        .iter()
        .filter(|c| !matches!(c.prep, Prep::CapacityVus(_)))
        .fold((0, 0), |(s, r), c| {
            (s + 1, r + c.compare.as_ref().map_or(1, |d| d.runs.len()))
        })
}

pub fn suite(kind: Suite) -> Vec<CaseSpec> {
    match kind {
        Suite::Short => short_cases(),
        Suite::Full => full_cases(),
        Suite::Tools => vec![
            fixed(20, 30),
            errors(20, 30),
            slow_body_case(),
            arrival_case(),
            spread_case(20, 20),
        ],
        // 전체 판의 run 하나짜리 시험(부하기 용량을 바꾸는 `fanout_vu`는 뺀다) 뒤에
        // 합격 기준을 건 시험 둘(`steps`의 허용 폭을 빌린다)을 두고,
        // 그 뒤에 전체 판의 비교 시험을 전체 판 순서대로 싣고,
        // 끝에 합격 기준을 건 비교 시험 하나를 둔다.
        Suite::Print => {
            let (compares, singles): (Vec<CaseSpec>, Vec<CaseSpec>) =
                full_cases().into_iter().partition(|c| c.compare.is_some());
            let mut v: Vec<CaseSpec> = singles
                .into_iter()
                .filter(|c| !matches!(c.prep, Prep::CapacityVus(_)))
                .collect();
            v.push(crit_pass_case());
            v.push(crit_fail_case());
            v.extend(compares);
            v.push(cmp_crit_case());
            v
        }
    }
}

fn short_cases() -> Vec<CaseSpec> {
    vec![
        fixed(5, 3),
        errors(5, 3),
        timeout(5, 3),
        steps_case(5, 3),
        steady_case(
            5,
            SteadyDef {
                ramp_secs: 0,
                hold_secs: 6,
                discard_secs: 1,
            },
        ),
        cmp_change_case(3),
        fanout_vu_case(5, 2, 3),
    ]
}

pub fn slow_body_case() -> CaseSpec {
    let mut slow_body = base(
        "slow_body",
        "큰 본문 지연 전송",
        "헤더 10ms, 본문 1MiB를 300ms에 걸쳐 전송 · VU 10 · 30초 · 단계별 시간 측정 켬".to_string(),
        Arc::new(|_| Behavior {
            head_delay: ms(10),
            status: 200,
            body_bytes: 1 << 20,
            body_spread: ms(300),
            close: false,
            json: None,
            mark: 0,
            location: None,
            avoid_edge: false,
        }),
        json!({
            "vus": 10, "duration_seconds": 30, "measure_phases": true, "latency_basis": "body"
        }),
        30,
    );
    slow_body.check_download = true;
    slow_body
}

pub fn arrival_case() -> CaseSpec {
    let mut arrival = base(
        "arrival",
        "초당 도착 수 고정",
        "10ms 고정 · 초당 200회 · 슬롯 20 · 30초".to_string(),
        Arc::new(|_| plain(ms(10), 200)),
        open_loop(200, 30),
        30,
    );
    arrival.check_dropped = true;
    arrival.check_rate = true;
    arrival
}

fn full_cases() -> Vec<CaseSpec> {
    let mixed = base(
        "mixed",
        "지연 혼합",
        "8건 중 7건 5ms, 1건 200ms · VU 20 · 30초".to_string(),
        Arc::new(|r| {
            if r.seq % 8 == 0 {
                plain(ms(200), 200)
            } else {
                plain(ms(5), 200)
            }
        }),
        closed_loop(20, 30),
        30,
    );
    let slow_body = slow_body_case();
    let arrival = arrival_case();
    let mut submilli = base(
        "submilli",
        "1ms 미만 응답",
        "지연 없음 · 초당 500회 · 슬롯 20 · 20초".to_string(),
        Arc::new(|_| plain(Duration::ZERO, 200)),
        open_loop(500, 20),
        20,
    );
    submilli.check_dropped = true;
    let mut conn_close = base(
        "conn_close",
        "요청마다 새 연결",
        "5ms 고정 · 요청마다 새 연결 · VU 2 · 10초".to_string(),
        Arc::new(|_| Behavior {
            close: true,
            ..plain(ms(5), 200)
        }),
        closed_loop(2, 10),
        10,
    );
    conn_close.latency = LatencyMode::LowerOnly;
    let mut cases = vec![
        fixed(20, 30),
        mixed,
        errors(20, 30),
        slow_body,
        arrival,
        submilli,
        timeout(10, 30),
        conn_close,
    ];
    cases.extend(structure_cases());
    cases.push(spread_case(20, 20));
    cases.push(steady_case(
        20,
        SteadyDef {
            ramp_secs: 5,
            hold_secs: 20,
            discard_secs: 5,
        },
    ));
    cases.push(over60_case());
    cases.push(cmp_change_case(5));
    cases.push(cmp_steps_case());
    cases.push(cmp_setup_case());
    cases.push(cmp_over60_case());
    cases.extend(piece_b_cases());
    cases
}

fn def(name: &'static str, id: &'static str) -> StepDef {
    StepDef {
        name,
        id,
        in_loop: false,
        setup: false,
        followed: false,
    }
}

fn json_plain(delay: Duration, status: u16, json: Option<String>, mark: u8) -> Behavior {
    Behavior {
        json,
        mark,
        ..plain(delay, status)
    }
}

fn not_found() -> Behavior {
    plain(Duration::ZERO, 404)
}

fn structure_case(
    id: &'static str,
    title: &'static str,
    condition: String,
    behavior: BehaviorFn,
    vus: u32,
    secs: u64,
    structure: Structure,
) -> CaseSpec {
    let mut c = base(id, title, condition, behavior, closed_loop(vus, secs), secs);
    c.structure = Some(structure);
    c
}

/// 짧은 판의 steps(VU 5 · 3초).
pub fn steps_case(vus: u32, secs: u64) -> CaseSpec {
    structure_case(
        "steps",
        "여러 스텝",
        format!("스텝 a 5ms → b 20ms → c 40ms(10건 중 1건 500) · VU {vus} · {secs}초"),
        Arc::new(|r| match r.step {
            "a" => plain(ms(5), 200),
            "b" => plain(ms(20), 200),
            "c" => plain(ms(40), if r.step_seq % 10 == 0 { 500 } else { 200 }),
            _ => not_found(),
        }),
        vus,
        secs,
        Structure {
            shape: Shape::Steps,
            steps: vec![
                def("a", "01HX0000000000000000000011"),
                def("b", "01HX0000000000000000000012"),
                def("c", "01HX0000000000000000000013"),
            ],
            node_id: None,
            fanout: None,
        },
    )
}

/// `steps`(전체 판 조건)에 합격 기준을 건 시험. 허용 폭은 `steps`에서 빌린다.
fn crit_case(id: &'static str, title: &'static str, extra: &str, criteria: Value) -> CaseSpec {
    let mut c = steps_case(10, 20);
    c.id = id;
    c.title = title;
    c.condition = format!("{} · 합격 기준 {extra}", c.condition);
    c.tolerance_id = Some("steps");
    c.profile
        .as_object_mut()
        .expect("profile은 객체")
        .insert("criteria".to_string(), criteria);
    c
}

pub fn crit_pass_case() -> CaseSpec {
    crit_case(
        "crit_pass",
        "합격 기준 — 모두 지킴",
        "3개",
        json!({"max_error_rate": 0.5, "max_p95_ms": 5000, "min_rps": 1}),
    )
}

pub fn crit_fail_case() -> CaseSpec {
    crit_case(
        "crit_fail",
        "합격 기준 — 못 지킴",
        "12개",
        json!({
            "max_error_rate": 0.01, "max_p95_ms": 1, "max_mean_ms": 5000, "min_rps": 100000,
            "max_p50_ms": 5000, "max_p99_ms": 1, "max_max_ms": 1,
            "max_percentiles_ms": [{ "percentile": 90, "max_ms": 1 }],
            "max_4xx_count": 0, "max_5xx_count": 0,
            "step_criteria": [
                { "metric": "p95_ms", "op": "max", "threshold": 1, "target": "01HX0000000000000000000013" },
                { "metric": "error_rate", "op": "max", "threshold": 0.5, "target": "01HX0000000000000000000011" }
            ]
        }),
    )
}

/// 조각 B의 시험 셋(전체 판 조건). 순서 = redirect, fanout_rate, fanout_vu(10, 4, 20) — 설정을 바꾸는 시험이 맨 뒤.
pub fn piece_b_cases() -> Vec<CaseSpec> {
    vec![
        redirect_case(),
        fanout_rate_case(),
        fanout_vu_case(10, 4, 20),
    ]
}

pub fn redirect_case() -> CaseSpec {
    let mut c = structure_case(
        "redirect",
        "리다이렉트",
        "302로 다른 주소를 알려 주고(hop) 그 주소가 10ms 뒤 200(land) · VU 5 · 10초".to_string(),
        Arc::new(|r| match (r.step, r.v, r.i) {
            ("hop", Some(v), Some(i)) => Behavior {
                location: Some(format!("/t/redirect/land?v={v}&i={i}")),
                ..plain(Duration::ZERO, 302)
            },
            ("land", _, _) => plain(ms(10), 200),
            _ => not_found(),
        }),
        5,
        10,
        Structure {
            shape: Shape::Redirect,
            steps: vec![
                def("hop", "01HX0000000000000000000011"),
                StepDef {
                    followed: true,
                    ..def("land", "")
                },
            ],
            node_id: None,
            fanout: None,
        },
    );
    c.latency = LatencyMode::LowerOnly;
    c
}

fn abc_steps() -> Vec<StepDef> {
    vec![
        def("a", "01HX0000000000000000000011"),
        def("b", "01HX0000000000000000000012"),
        def("c", "01HX0000000000000000000013"),
    ]
}

/// VU를 `cap`씩 나눠 부하기 `vus.div_ceil(cap)`대로 도는 VU 고정 시험.
pub fn fanout_vu_case(vus: u32, cap: u32, secs: u64) -> CaseSpec {
    let mut c = structure_case(
        "fanout_vu",
        "부하기 3대(VU 고정)",
        format!("스텝 a 5ms → b 20ms → c 40ms · VU {vus} · 부하기당 VU {cap} · {secs}초"),
        Arc::new(|r| match r.step {
            "a" => plain(ms(5), 200),
            "b" => plain(ms(20), 200),
            "c" => plain(ms(40), 200),
            _ => not_found(),
        }),
        vus,
        secs,
        Structure {
            shape: Shape::Steps,
            steps: abc_steps(),
            node_id: None,
            fanout: Some(Fanout {
                workers: vus.div_ceil(cap),
                total: vus,
                by_rate: false,
            }),
        },
    );
    c.prep = Prep::CapacityVus(cap);
    c
}

pub fn fanout_rate_case() -> CaseSpec {
    let mut profile = open_loop(200, 20);
    profile["worker_count"] = json!(2);
    let mut c = base(
        "fanout_rate",
        "부하기 2대(도착률)",
        "10ms 고정 · 초당 200회 · 슬롯 20 · 부하기 2대 · 20초".to_string(),
        Arc::new(|r| match r.step {
            "a" => plain(ms(10), 200),
            _ => not_found(),
        }),
        profile,
        20,
    );
    c.check_dropped = true;
    c.check_rate = true;
    c.prep = Prep::OpenWorkers(2);
    c.structure = Some(Structure {
        shape: Shape::Steps,
        steps: vec![def("a", "01HX0000000000000000000011")],
        node_id: None,
        fanout: Some(Fanout {
            workers: 2,
            total: 20,
            by_rate: true,
        }),
    });
    c
}

/// 조각 A의 구조 시험 여섯(전체 판 조건). 순서 = steps, loop, loop_while, branch, parallel, setup.
pub fn structure_cases() -> Vec<CaseSpec> {
    let looped = |name, id| StepDef {
        in_loop: true,
        ..def(name, id)
    };
    let kind =
        |k: &str, mark: u8| json_plain(ms(10), 200, Some(format!("{{\"kind\":\"{k}\"}}")), mark);
    let lp = structure_case(
        "loop",
        "횟수 반복",
        "반복 3회(l 10ms) 뒤 t 5ms · VU 10 · 20초".to_string(),
        Arc::new(|r| match r.step {
            "l" => plain(ms(10), 200),
            "t" => plain(ms(5), 200),
            _ => not_found(),
        }),
        10,
        20,
        Structure {
            shape: Shape::Loop { repeat: 3 },
            steps: vec![
                looped("l", "01HX0000000000000000000011"),
                def("t", "01HX0000000000000000000012"),
            ],
            node_id: Some(NODE_ID),
            fanout: None,
        },
    );
    let lw = structure_case(
        "loop_while",
        "조건 반복",
        "응답이 끝내라고 할 때까지 반복(w 10ms, 1–3회) 뒤 t 5ms · VU 10 · 20초".to_string(),
        Arc::new(|r| match r.step {
            "w" => {
                let done = match (r.l, r.i) {
                    (Some(l), Some(i)) => l == i % 3,
                    _ => true,
                };
                if done {
                    json_plain(ms(10), 200, Some("{\"done\":true}".into()), MARK_DONE)
                } else {
                    json_plain(ms(10), 200, Some("{\"done\":false}".into()), 0)
                }
            }
            "t" => plain(ms(5), 200),
            _ => not_found(),
        }),
        10,
        20,
        Structure {
            shape: Shape::LoopWhile { max: 5 },
            steps: vec![
                looped("w", "01HX0000000000000000000011"),
                def("t", "01HX0000000000000000000012"),
            ],
            node_id: Some(NODE_ID),
            fanout: None,
        },
    );
    let br = structure_case(
        "branch",
        "분기",
        "스텝 d의 응답이 정하는 세 갈래(a 2 : b 1 : c 1) · VU 10 · 20초".to_string(),
        Arc::new(move |r| match r.step {
            "d" => match r.step_seq % 4 {
                0 | 1 => kind("a", MARK_KIND_A),
                2 => kind("b", MARK_KIND_B),
                _ => kind("c", MARK_KIND_C),
            },
            "ta" | "tb" | "tc" => plain(ms(10), 200),
            _ => not_found(),
        }),
        10,
        20,
        Structure {
            shape: Shape::Branch,
            steps: vec![
                def("d", "01HX0000000000000000000011"),
                def("ta", "01HX0000000000000000000012"),
                def("tb", "01HX0000000000000000000013"),
                def("tc", "01HX0000000000000000000014"),
            ],
            node_id: Some(NODE_ID),
            fanout: None,
        },
    );
    let pa = structure_case(
        "parallel",
        "동시 분기",
        "두 갈래 동시(p1 20ms / p2 30ms → p3 5ms) 뒤 z 20ms · VU 10 · 20초".to_string(),
        // z는 p1과 같은 20ms다. 5ms로 두면 5ms 스텝이 요청의 절반이 되어 run 전체 p50의
        // 순번이 5ms 무리와 20ms 무리 사이(표본이 없는 자리)에 떨어진다.
        Arc::new(|r| match r.step {
            "p1" | "z" => plain(ms(20), 200),
            "p2" => plain(ms(30), 200),
            "p3" => plain(ms(5), 200),
            _ => not_found(),
        }),
        10,
        20,
        Structure {
            shape: Shape::Parallel,
            steps: vec![
                def("p1", "01HX0000000000000000000011"),
                def("p2", "01HX0000000000000000000012"),
                def("p3", "01HX0000000000000000000013"),
                def("z", "01HX0000000000000000000014"),
            ],
            node_id: Some(NODE_ID),
            fanout: None,
        },
    );
    let su = structure_case(
        "setup",
        "준비 스텝",
        "준비 s 20ms(VU 10 중 2는 500) 뒤 본 스텝 m 10ms · VU 10 · 20초".to_string(),
        Arc::new(|r| match r.step {
            "s" => match r.v {
                Some(v) if v % 5 != 0 => {
                    json_plain(ms(20), 200, Some(format!("{{\"token\":\"t{v}\"}}")), 0)
                }
                _ => plain(ms(20), 500),
            },
            "m" => plain(ms(10), 200),
            _ => not_found(),
        }),
        10,
        20,
        Structure {
            shape: Shape::Setup,
            steps: vec![
                StepDef {
                    setup: true,
                    ..def("s", "01HX0000000000000000000011")
                },
                def("m", "01HX0000000000000000000012"),
            ],
            node_id: None,
            fanout: None,
        },
    );
    vec![steps_case(10, 20), lp, lw, br, pa, su]
}

/// http 스텝 한 개를 `indent`칸 들여 쓴다. 첫 줄이 `- id:`.
fn http_yaml(
    spec: &CaseSpec,
    addr: SocketAddr,
    st: &StepDef,
    indent: usize,
    extract: Option<&str>,
) -> String {
    let p = " ".repeat(indent);
    let mut url = format!(
        "http://{addr}/t/{}/{}?v=${{vu_id}}&i=${{iter_id}}",
        spec.id, st.name
    );
    if st.in_loop {
        url.push_str("&l=${loop_index}");
    }
    if spec.id == "setup" && !st.setup {
        url.push_str("&k={{token}}");
    }
    let mut y = format!(
        "{p}- id: {}\n{p}  name: {}\n{p}  type: http\n{p}  request:\n{p}    method: GET\n{p}    url: \"{url}\"\n",
        st.id, st.name
    );
    if let Some(v) = extract {
        y.push_str(&format!(
            "{p}  extract:\n{p}    - {{ var: {v}, from: body, path: \"$.{v}\" }}\n"
        ));
    }
    y
}

fn structure_yaml(spec: &CaseSpec, addr: SocketAddr, stamp: &str, s: &Structure) -> String {
    let mut y = format!(
        "version: 1\nname: \"측정 검증 · {} · {}\"\n",
        spec.title, stamp
    );
    let h = |name: &str, indent: usize, ex: Option<&str>| {
        let st = s.steps.iter().find(|d| d.name == name).expect("스텝 정의");
        http_yaml(spec, addr, st, indent, ex)
    };
    match s.shape {
        Shape::Steps | Shape::Redirect => {
            y.push_str("steps:\n");
            for d in s.steps.iter().filter(|d| !d.followed) {
                y.push_str(&http_yaml(spec, addr, d, 2, None));
            }
        }
        Shape::Loop { repeat } => {
            y.push_str(&format!(
                "steps:\n  - id: {NODE_ID}\n    name: rep\n    type: loop\n    repeat: {repeat}\n    do:\n"
            ));
            y.push_str(&h("l", 6, None));
            y.push_str(&h("t", 2, None));
        }
        Shape::LoopWhile { max } => {
            y.push_str(&format!(
                "steps:\n  - id: {NODE_ID}\n    name: until\n    type: loop\n    repeat: {max}\n    while: {{ left: \"{{{{done}}}}\", op: eq, right: \"false\" }}\n    do:\n"
            ));
            y.push_str(&h("w", 6, Some("done")));
            y.push_str(&h("t", 2, None));
        }
        Shape::Branch => {
            y.push_str("steps:\n");
            y.push_str(&h("d", 2, Some("kind")));
            y.push_str(&format!(
                "  - id: {NODE_ID}\n    name: pick\n    type: if\n    cond: {{ left: \"{{{{kind}}}}\", op: eq, right: \"a\" }}\n    then:\n"
            ));
            y.push_str(&h("ta", 6, None));
            y.push_str(
                "    elif:\n      - cond: { left: \"{{kind}}\", op: eq, right: \"b\" }\n        then:\n",
            );
            y.push_str(&h("tb", 10, None));
            y.push_str("    else:\n");
            y.push_str(&h("tc", 6, None));
        }
        Shape::Parallel => {
            y.push_str(&format!(
                "steps:\n  - id: {NODE_ID}\n    name: fan\n    type: parallel\n    branches:\n      - name: x\n        steps:\n"
            ));
            y.push_str(&h("p1", 10, None));
            y.push_str("      - name: y\n        steps:\n");
            y.push_str(&h("p2", 10, None));
            y.push_str(&h("p3", 10, None));
            y.push_str(&h("z", 2, None));
        }
        Shape::Setup => {
            y.push_str("setup:\n  steps:\n");
            y.push_str(&h("s", 4, Some("token")));
            y.push_str("steps:\n");
            y.push_str(&h("m", 2, None));
        }
    }
    y
}

/// 스텝 하나짜리 시나리오. 상태 검사는 적지 않는다.
pub fn scenario_yaml(spec: &CaseSpec, addr: SocketAddr, stamp: &str) -> String {
    if let Some(s) = &spec.structure {
        return structure_yaml(spec, addr, stamp, s);
    }
    let mut y = format!(
        "version: 1\nname: \"측정 검증 · {} · {}\"\nsteps:\n  - id: {}\n    name: {}\n    type: http\n",
        spec.title, stamp, STEP_ID, spec.id
    );
    if let Some(t) = spec.step_timeout_secs {
        y.push_str(&format!("    timeout_seconds: {t}\n"));
    }
    y.push_str(&format!(
        "    request:\n      method: GET\n      url: http://{addr}/t/{}\n",
        spec.id
    ));
    y
}
