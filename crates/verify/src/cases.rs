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
}

const STEP_ID: &str = "01HX0000000000000000000001";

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
    }
}

fn closed_loop(vus: u32, secs: u64) -> Value {
    json!({ "vus": vus, "duration_seconds": secs })
}

fn open_loop(rps: u32, secs: u64) -> Value {
    json!({ "target_rps": rps, "max_in_flight": 20, "duration_seconds": secs })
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
    }
}

fn fixed(vus: u32, secs: u64) -> CaseSpec {
    base(
        "fixed",
        "고정 지연",
        format!("VU {vus} · {secs}초 · 모든 요청 20ms 뒤 200"),
        Arc::new(|_| plain(ms(20), 200)),
        closed_loop(vus, secs),
        secs,
    )
}

fn errors(vus: u32, secs: u64) -> CaseSpec {
    let mut c = base(
        "errors",
        "오류 응답 혼합",
        format!(
            "VU {vus} · {secs}초 · 순번 % 20 == 0이면 500(2ms), == 1이면 404(2ms), 그 밖은 200(30ms)"
        ),
        Arc::new(|seq| match seq % 20 {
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
            "VU {vus} · {secs}초 · 순번 % 10 == 0이면 3초 붙잡음(스텝 타임아웃 1초), 그 밖은 5ms 뒤 200"
        ),
        Arc::new(|seq| {
            if seq % 10 == 0 {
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
        return vec![fixed(5, 3), errors(5, 3), timeout(5, 3)];
    }
    let mixed = base(
        "mixed",
        "지연 혼합",
        "VU 20 · 30초 · 순번 % 8 == 0이면 200ms 뒤 200, 그 밖은 5ms 뒤 200".to_string(),
        Arc::new(|seq| {
            if seq % 8 == 0 {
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
        "VU 10 · 30초 · 10ms 뒤 헤더, 본문 1 MiB를 300ms에 걸쳐 전송 · 단계별 시간 측정 켬"
            .to_string(),
        Arc::new(|_| Behavior {
            head_delay: ms(10),
            status: 200,
            body_bytes: 1 << 20,
            body_spread: ms(300),
            close: false,
        }),
        json!({ "vus": 10, "duration_seconds": 30, "measure_phases": true }),
        30,
    );
    slow_body.check_download = true;
    let mut arrival = base(
        "arrival",
        "초당 도착 수 고정",
        "초당 200건 도착 · 슬롯 20 · 30초 · 모든 요청 10ms 뒤 200".to_string(),
        Arc::new(|_| plain(ms(10), 200)),
        open_loop(200, 30),
        30,
    );
    arrival.check_dropped = true;
    arrival.check_rate = true;
    let mut submilli = base(
        "submilli",
        "1ms 미만 응답",
        "초당 500건 도착 · 슬롯 20 · 20초 · 지연 없이 200".to_string(),
        Arc::new(|_| plain(Duration::ZERO, 200)),
        open_loop(500, 20),
        20,
    );
    submilli.check_dropped = true;
    let mut conn_close = base(
        "conn_close",
        "요청마다 새 연결",
        "VU 2 · 10초 · 5ms 뒤 200, 응답마다 연결 닫음".to_string(),
        Arc::new(|_| Behavior {
            close: true,
            ..plain(ms(5), 200)
        }),
        closed_loop(2, 10),
        10,
    );
    conn_close.latency = LatencyMode::LowerOnly;
    vec![
        fixed(20, 30),
        mixed,
        errors(20, 30),
        slow_body,
        arrival,
        submilli,
        timeout(10, 30),
        conn_close,
    ]
}

/// 스텝 하나짜리 시나리오. 상태 검사는 적지 않는다.
pub fn scenario_yaml(spec: &CaseSpec, addr: SocketAddr, stamp: &str) -> String {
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
