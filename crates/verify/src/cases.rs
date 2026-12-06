use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::server::{Behavior, BehaviorFn};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suite {
    Full,
    Short,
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Steps,
    Loop { repeat: u32 },
    LoopWhile { max: u32 },
    Branch,
    Parallel,
    Setup,
}

#[derive(Clone, Copy, Debug)]
pub struct StepDef {
    pub name: &'static str,
    pub id: &'static str,
    /// 주소에 `&l=${loop_index}`를 싣는다(반복 본문).
    pub in_loop: bool,
    /// 준비 스텝.
    pub setup: bool,
}

#[derive(Clone, Debug)]
pub struct Structure {
    pub shape: Shape,
    pub steps: Vec<StepDef>,
    /// loop·if·parallel 노드의 id. Steps·Setup은 None.
    pub node_id: Option<&'static str>,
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
    }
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

pub fn suite(kind: Suite) -> Vec<CaseSpec> {
    if kind == Suite::Short {
        return vec![fixed(5, 3), errors(5, 3), timeout(5, 3), steps_case(5, 3)];
    }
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
        }),
        json!({
            "vus": 10, "duration_seconds": 30, "measure_phases": true, "latency_basis": "body"
        }),
        30,
    );
    slow_body.check_download = true;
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
    cases
}

fn def(name: &'static str, id: &'static str) -> StepDef {
    StepDef {
        name,
        id,
        in_loop: false,
        setup: false,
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
        },
    )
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
        Shape::Steps => {
            y.push_str("steps:\n");
            for d in &s.steps {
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
