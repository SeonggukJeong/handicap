//! 도구 견주기에서 k6에만 매인 부분 — 시험의 부하 조건 읽기, k6 스크립트 글자 만들기,
//! `handleSummary`가 쓴 JSON을 값 묶음으로 읽기. k6를 띄우는 일은 여기서 하지 않는다.

use std::net::SocketAddr;

use serde_json::Value;

use crate::driver::MAX_BODY;
use crate::tools::{Lat, Values};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    Vus { vus: u32, secs: u64 },
    Rate { rps: u32, slots: u32, secs: u64 },
}

/// 시험의 run 설정에서 부하 조건. `vus`+`duration_seconds` 또는 `target_rps`+`max_in_flight`+`duration_seconds`
/// 꼴이 아니면 None(곡선·계단은 이 판에 없다).
pub fn load_of(profile: &Value) -> Option<Load> {
    let obj = profile.as_object()?;
    const CURVE_KEYS: [&str; 4] = [
        "vu_stages",
        "stages",
        "ramp_up_seconds",
        "ramp_down_seconds",
    ];
    if CURVE_KEYS.iter().any(|k| obj.contains_key(*k)) {
        return None;
    }
    let num = |key: &str| obj.get(key).and_then(Value::as_u64);
    let secs = num("duration_seconds")?;
    match (obj.contains_key("vus"), obj.contains_key("target_rps")) {
        (true, false) => Some(Load::Vus {
            vus: u32::try_from(num("vus")?).ok()?,
            secs,
        }),
        (false, true) => Some(Load::Rate {
            rps: u32::try_from(num("target_rps")?).ok()?,
            slots: u32::try_from(num("max_in_flight")?).ok()?,
            secs,
        }),
        _ => None,
    }
}

pub const SCRIPT_NAME: &str = "script.js";
pub const SUMMARY_NAME: &str = "summary.json";
/// 시험 폴더에 쓰는 빈 설정 파일(`{}`). `--config`로 주지 않으면 k6는 홈 폴더의 기본 설정 파일을 읽는다 —
/// 그 파일의 `out`이 결과를 이 PC 밖으로 보내거나 부하 설정을 바꿀 수 있다(R7).
pub const CONFIG_NAME: &str = "config.json";
pub const CONFIG_TEXT: &str = "{}";
pub const K6_ARGS: [&str; 7] = [
    "run",
    "--quiet",
    "--no-color",
    "--no-usage-report",
    "--config",
    CONFIG_NAME,
    SCRIPT_NAME,
];

/// `case_key`는 이 크레이트가 만든 값이라 `[A-Za-z0-9_-]`뿐이다 — 다른 글자는 `_`로 바꾼다.
pub(crate) fn safe_key(case_key: &str) -> String {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    debug_assert!(case_key.chars().all(allowed), "case_key: {case_key}");
    case_key
        .chars()
        .map(|c| if allowed(c) { c } else { '_' })
        .collect()
}

/// 정답 서버의 `/t/<case_key>`를 `Load`대로 두드리는 k6 스크립트.
pub fn script(addr: SocketAddr, case_key: &str, load: Load) -> String {
    let key = safe_key(case_key);
    let scenario = match load {
        Load::Vus { vus, secs } => {
            format!("{{ executor: 'constant-vus', vus: {vus}, duration: '{secs}s' }}")
        }
        Load::Rate { rps, slots, secs } => format!(
            "{{ executor: 'constant-arrival-rate', rate: {rps}, timeUnit: '1s', duration: '{secs}s', preAllocatedVUs: {slots}, maxVUs: {slots} }}"
        ),
    };
    format!(
        "import http from 'k6/http';
import {{ Counter }} from 'k6/metrics';
const st200 = new Counter('st_200');
const st404 = new Counter('st_404');
const st500 = new Counter('st_500');
const st0 = new Counter('st_0');
const stOther = new Counter('st_other');
export const options = {{
  scenarios: {{ main: {scenario} }},
  summaryTrendStats: ['min', 'avg', 'med', 'p(90)', 'p(95)', 'p(99)', 'max', 'count'],
}};
export default function () {{
  const r = http.get('http://{addr}/t/{key}', {{ redirects: 0 }});
  if (r.status === 200) st200.add(1);
  else if (r.status === 404) st404.add(1);
  else if (r.status === 500) st500.add(1);
  else if (r.status === 0) st0.add(1);
  else stOther.add(1);
}}
export function handleSummary(data) {{
  return {{ 'summary.json': JSON.stringify(data) }};
}}
"
    )
}

pub const UNREADABLE: &str = "결과를 읽지 못함";

const COUNTERS: [&str; 5] = ["st_200", "st_404", "st_500", "st_0", "st_other"];
const TREND_KEYS: [&str; 7] = ["min", "avg", "med", "p(90)", "p(95)", "p(99)", "max"];

/// 0 이상의 유한한 수만.
fn non_negative(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

/// 이름 붙은 지표의 `values` 객체.
fn metric_values<'a>(metrics: &'a Value, name: &str) -> Option<&'a Value> {
    metrics.get(name)?.get("values")
}

/// 응답 시간 지표의 일곱 값(µs). ms → µs로 바꾼 값도 유한해야 한다(`1e306`은 바꾸면 무한대).
fn trend_us(metrics: &Value, name: &str) -> Option<[f64; 7]> {
    let values = metric_values(metrics, name)?;
    let mut out = [0.0; 7];
    for (slot, key) in out.iter_mut().zip(TREND_KEYS) {
        let us = (non_negative(values.get(key)?)? * 1000.0).round();
        if !us.is_finite() {
            return None;
        }
        *slot = us;
    }
    Some(out)
}

/// k6 `handleSummary` JSON → 값 묶음(응답 시간은 µs로). 읽지 못하면 Err(UNREADABLE).
pub fn parse_summary(bytes: &[u8]) -> Result<Values, &'static str> {
    if bytes.len() > MAX_BODY {
        return Err(UNREADABLE);
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|_| UNREADABLE)?;
    let metrics = root
        .get("metrics")
        .filter(|m| m.is_object())
        .ok_or(UNREADABLE)?;

    let requests = metric_values(metrics, "http_reqs")
        .and_then(|v| v.get("count"))
        .and_then(non_negative)
        .ok_or(UNREADABLE)?;

    let mut codes = [0.0; 5];
    for (slot, name) in codes.iter_mut().zip(COUNTERS) {
        if metrics.get(name).is_some() {
            *slot = metric_values(metrics, name)
                .and_then(|v| v.get("count"))
                .and_then(non_negative)
                .ok_or(UNREADABLE)?;
        }
    }

    let body = trend_us(metrics, "http_req_duration").ok_or(UNREADABLE)?;
    let header = trend_us(metrics, "http_req_waiting").ok_or(UNREADABLE)?;
    if codes[3] >= 1.0 {
        return Ok(Values {
            requests,
            codes,
            body: Lat::NotApplicable,
            header: Lat::NotApplicable,
        });
    }
    Ok(Values {
        requests,
        codes,
        body: Lat::Stats(body),
        header: Lat::Stats(header),
    })
}
