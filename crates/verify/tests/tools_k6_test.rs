use std::net::SocketAddr;

use handicap_verify::cases::{Suite, suite};
use handicap_verify::driver::MAX_BODY;
use handicap_verify::tools::{Lat, first_version};
use handicap_verify::tools_k6::{K6_ARGS, Load, UNREADABLE, load_of, parse_summary, script};
use serde_json::{Value, json};

const SLOW: &[u8] = include_bytes!("fixtures/tools/k6-slow.json");

#[test]
fn slow_summary_values() {
    let v = parse_summary(SLOW).unwrap();
    assert_eq!(v.requests, 12.0);
    assert_eq!(v.codes, [12.0, 0.0, 0.0, 0.0, 0.0]);
    let Lat::Stats(b) = v.body else { panic!() };
    assert_eq!(
        (b[0], b[3], b[4], b[6]),
        (342_916.0, 346_932.0, 347_085.0, 347_206.0)
    ); // 최소·p90·p95·최대
    let Lat::Stats(h) = v.header else { panic!() };
    assert_eq!((h[0], h[3], h[6]), (12_078.0, 12_476.0, 12_545.0));
}

#[test]
fn missing_counter_is_zero() {
    let v = parse_summary(include_bytes!("fixtures/tools/k6-err.json")).unwrap();
    assert_eq!(v.requests, 63_109.0);
    assert_eq!(v.codes, [0.0, 0.0, 63_109.0, 0.0, 0.0]);
}

#[test]
fn no_response_run_has_no_latency() {
    let v = parse_summary(include_bytes!("fixtures/tools/k6-closed.json")).unwrap();
    assert_eq!(v.codes, [0.0, 0.0, 0.0, 69_362.0, 0.0]);
    assert_eq!((v.body, v.header), (Lat::NotApplicable, Lat::NotApplicable));
}

fn slow_json() -> Value {
    serde_json::from_slice(SLOW).unwrap()
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn assert_unreadable(label: &str, input: &[u8]) {
    assert_eq!(parse_summary(input), Err(UNREADABLE), "{label}");
}

#[test]
fn broken_summaries_are_unreadable() {
    assert_unreadable("빈 입력", b"");
    assert_unreadable("닫히지 않은 JSON", b"{");
    assert_unreadable("배열", b"[]");
    assert_unreadable("metrics가 배열", br#"{"metrics":[]}"#);

    let mut v = slow_json();
    v["metrics"].as_object_mut().unwrap().remove("http_reqs");
    assert_unreadable("http_reqs 없음", &bytes(&v));

    let mut v = slow_json();
    v["metrics"]["http_req_duration"]["values"]
        .as_object_mut()
        .unwrap()
        .remove("max");
    assert_unreadable("max 없음", &bytes(&v));

    let mut v = slow_json();
    v["metrics"]["http_req_duration"]["values"]["max"] = Value::Null;
    assert_unreadable("max가 null", &bytes(&v));

    let mut v = slow_json();
    v["metrics"]["http_req_duration"]["values"]["max"] = json!(-1);
    assert_unreadable("max가 -1", &bytes(&v));

    // 1e400은 f64 범위 밖이라 문서 전체를 읽지 못한다. 글자를 `http_req_duration`의 `p(99)` 자리에 넣는다.
    let text = String::from_utf8(bytes(&slow_json())).unwrap();
    let metric = text.find("\"http_req_duration\":").unwrap();
    let key = "\"p(99)\":";
    let at = metric + text[metric..].find(key).unwrap() + key.len();
    let end = at + text[at..].find([',', '}']).unwrap();
    let broken = format!("{}1e400{}", &text[..at], &text[end..]);
    let mut v = slow_json();
    v["metrics"]["http_req_duration"]["values"]["p(99)"] = json!(7.5);
    let marked = String::from_utf8(bytes(&v)).unwrap();
    assert_eq!(
        format!("{}7.5{}", &text[..at], &text[end..]),
        marked,
        "1e400을 넣은 자리가 http_req_duration의 p(99)가 아님"
    );
    assert_unreadable("http_req_duration p(99)가 1e400", broken.as_bytes());

    // 1e306은 읽히지만 ms → µs(× 1,000)에서 무한대가 된다.
    let mut v = slow_json();
    v["metrics"]["http_req_duration"]["values"]["p(99)"] = json!(1e306);
    assert_unreadable("http_req_duration p(99)가 1e306", &bytes(&v));

    let mut v = slow_json();
    v["metrics"]["st_200"]["values"]["count"] = json!("12");
    assert_unreadable("st_200 count가 글자", &bytes(&v));

    assert_unreadable("MAX_BODY보다 큼", &vec![b' '; MAX_BODY + 1]);
}

#[test]
fn k6_args_pin_the_config_file() {
    assert_eq!(
        K6_ARGS.to_vec(),
        vec![
            "run",
            "--quiet",
            "--no-color",
            "--no-usage-report",
            "--config",
            "config.json",
            "script.js",
        ]
    );
}

#[test]
fn version_fixture_reads_as_2_4_0() {
    assert_eq!(
        first_version(include_bytes!("fixtures/tools/k6-version.txt")).as_deref(),
        Some("2.4.0")
    );
}

#[test]
fn load_of_reads_the_five_cases() {
    let loads: Vec<_> = suite(Suite::Tools)
        .iter()
        .map(|c| load_of(&c.profile))
        .collect();
    assert_eq!(
        loads,
        [
            Some(Load::Vus { vus: 20, secs: 30 }),
            Some(Load::Vus { vus: 20, secs: 30 }),
            Some(Load::Vus { vus: 10, secs: 30 }),
            Some(Load::Rate {
                rps: 200,
                slots: 20,
                secs: 30
            }),
            Some(Load::Vus { vus: 20, secs: 20 }),
        ]
    );
    assert_eq!(
        load_of(&json!({"vus": 5, "duration_seconds": 3, "vu_stages": []})),
        None
    );
}

#[test]
fn script_text_for_both_loads() {
    let addr: SocketAddr = "127.0.0.1:4567".parse().unwrap();
    let s = script(addr, "fixed-k6", Load::Vus { vus: 20, secs: 30 });
    assert!(
        s.contains("main: { executor: 'constant-vus', vus: 20, duration: '30s' }"),
        "{s}"
    );
    assert!(
        s.contains("http.get('http://127.0.0.1:4567/t/fixed-k6', { redirects: 0 })"),
        "{s}"
    );
    assert!(
        s.contains("return { 'summary.json': JSON.stringify(data) };"),
        "{s}"
    );
    assert!(!s.contains("discardResponseBodies"));
    let r = script(
        addr,
        "arrival-k6",
        Load::Rate {
            rps: 200,
            slots: 20,
            secs: 30,
        },
    );
    assert!(
        r.contains(
            "main: { executor: 'constant-arrival-rate', rate: 200, timeUnit: '1s', duration: '30s', preAllocatedVUs: 20, maxVUs: 20 }"
        ),
        "{r}"
    );
}
