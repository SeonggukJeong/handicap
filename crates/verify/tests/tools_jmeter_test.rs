use std::ffi::OsString;
use std::net::SocketAddr;

use handicap_verify::driver::MAX_BODY;
use handicap_verify::tools::{Lat, Values, first_version};
use handicap_verify::tools_jmeter::{JMETER_ARGS, JMETER_DROP_ENV, MAX_JTL_ROWS, parse_jtl, plan};
use handicap_verify::tools_k6::{Load, UNREADABLE};
use handicap_verify::tools_proc::kept_env;

fn stats(v: &Values) -> [f64; 7] {
    let Lat::Stats(s) = v.body.clone() else {
        panic!("{:?}", v.body)
    };
    s
}

#[test]
fn slow_jtl_values() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-slow.jtl")).unwrap();
    assert_eq!(v.requests, 12.0);
    assert_eq!(v.codes, [12.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        stats(&v),
        [
            344_000.0, 348_167.0, 345_000.0, 360_000.0, 360_000.0, 360_000.0, 360_000.0
        ]
    );
    assert_eq!(v.header, Lat::NotApplicable);
}

#[test]
fn fast_and_even_rate_jtl_values() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-fast.jtl")).unwrap();
    assert_eq!(
        (v.requests, stats(&v)),
        (
            171.0,
            [
                21_000.0, 22_778.0, 23_000.0, 23_000.0, 23_000.0, 32_000.0, 32_000.0
            ]
        )
    );
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-rate-even.jtl")).unwrap();
    assert_eq!(
        (v.requests, stats(&v)),
        (
            100.0,
            [
                20_000.0, 22_350.0, 22_000.0, 23_000.0, 24_000.0, 33_000.0, 33_000.0
            ]
        )
    );
}

#[test]
fn error_responses_are_counted_and_sampled() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-err.jtl")).unwrap();
    assert_eq!(v.codes, [0.0, 0.0, 50.0, 0.0, 0.0]);
    assert_eq!(
        stats(&v),
        [0.0, 640.0, 0.0, 1_000.0, 1_000.0, 10_000.0, 10_000.0]
    );
}

#[test]
fn cut_request_is_no_response_and_not_sampled() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-rate-random.jtl")).unwrap();
    assert_eq!((v.requests, v.codes), (100.0, [99.0, 0.0, 0.0, 1.0, 0.0]));
    assert_eq!(
        stats(&v),
        [
            20_000.0, 23_202.0, 23_000.0, 24_000.0, 33_000.0, 33_000.0, 33_000.0
        ]
    );
}

#[test]
fn runs_without_any_response_are_unreadable() {
    for bytes in [
        &include_bytes!("fixtures/tools/jm-end-rate.jtl")[..],
        &include_bytes!("fixtures/tools/jm-closed.jtl")[..],
    ] {
        assert_eq!(parse_jtl(bytes), Err(UNREADABLE));
    }
}

#[test]
fn codes_fold_into_five_slots() {
    let text = "elapsed,responseCode\n1,200\n2,404\n3,500\n4,302\n5,503\n6,99\n7,600\n8,\n9, 200\n10,Non HTTP response code: x\n";
    let v = parse_jtl(text.as_bytes()).unwrap();
    assert_eq!(v.requests, 10.0);
    assert_eq!(v.codes, [1.0, 1.0, 1.0, 5.0, 2.0]);
    let Lat::Stats(s) = v.body else { panic!() };
    // 표본 = 200·404·500·302·503 → 1·2·3·4·5 ms
    assert_eq!(s[0], 1_000.0);
    assert_eq!(s[6], 5_000.0);
}

#[test]
fn columns_are_found_by_name() {
    let v = parse_jtl(b"responseCode,label,elapsed\n200,a,7\n").unwrap();
    assert_eq!(v.requests, 1.0);
    assert_eq!(stats(&v), [7_000.0; 7]);
}

#[test]
fn quoted_fields_do_not_shift_columns() {
    let text = "timeStamp,elapsed,label,responseCode,responseMessage\n1,20,req,200,\"OK, \"\"fine\"\"\nsecond line\"\n2,30,\"a,b\",500,x\r\n";
    let v = parse_jtl(text.as_bytes()).unwrap();
    assert_eq!(v.requests, 2.0);
    assert_eq!(v.codes, [1.0, 0.0, 1.0, 0.0, 0.0]);
    let s = stats(&v);
    assert_eq!((s[0], s[6]), (20_000.0, 30_000.0));
}

#[test]
fn other_cells_may_hold_any_bytes() {
    let mut bytes = b"elapsed,responseCode,responseMessage\n5,200,".to_vec();
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    bytes.extend_from_slice(b"\n6,200,ab\"c\n");
    let v = parse_jtl(&bytes).unwrap();
    assert_eq!(v.requests, 2.0);
    assert_eq!(v.codes, [2.0, 0.0, 0.0, 0.0, 0.0]);
    let s = stats(&v);
    assert_eq!((s[0], s[6]), (5_000.0, 6_000.0));
}

#[test]
fn broken_jtl_is_unreadable() {
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"elapsed,responseCode\n".to_vec(),
        b"label,responseCode\nx,200\n".to_vec(),
        b"elapsed,label\n5,x\n".to_vec(),
        b"elapsed,responseCode,elapsed\n5,200,6\n".to_vec(),
        b"elapsed,responseCode\n5\n".to_vec(),
        b"elapsed,responseCode\nabc,200\n".to_vec(),
        b"elapsed,responseCode\n-1,200\n".to_vec(),
        b"elapsed,responseCode\n1.5,200\n".to_vec(),
        b"elapsed,responseCode\n99999999999999999999,200\n".to_vec(),
        b"elapsed,responseCode\n18446744073709552,200\n".to_vec(),
        b"elapsed,responseCode,m\n1,200,\"never closed\n".to_vec(),
        jtl_of_size(MAX_BODY + 1),
    ];
    for (i, bytes) in cases.iter().enumerate() {
        assert_eq!(parse_jtl(bytes), Err(UNREADABLE), "case {i}");
    }
}

/// 머리글 `elapsed,responseCode,pad`와 `1,200,<채움>` 줄들로 정확히 `total`바이트인 맞는 JTL.
fn jtl_of_size(total: usize) -> Vec<u8> {
    const FILL: usize = 1000;
    let row = |fill: usize| {
        let mut r = b"1,200,".to_vec();
        r.resize(6 + fill, b'x');
        r.push(b'\n');
        r
    };
    let mut bytes = b"elapsed,responseCode,pad\n".to_vec();
    while total - bytes.len() > 2 * (FILL + 7) {
        bytes.extend_from_slice(&row(FILL));
    }
    let last = total - bytes.len() - 7;
    bytes.extend_from_slice(&row(last));
    assert_eq!(bytes.len(), total);
    bytes
}

#[test]
fn size_cap_is_exact() {
    let at_cap = jtl_of_size(MAX_BODY);
    let rows = at_cap.iter().filter(|&&b| b == b'\n').count() - 1;
    assert!(rows <= MAX_JTL_ROWS, "{rows}");
    let v = parse_jtl(&at_cap).unwrap();
    assert_eq!(v.requests, rows as f64);
    assert_eq!(parse_jtl(&jtl_of_size(MAX_BODY + 1)), Err(UNREADABLE));
}

#[test]
fn header_of_only_commas_is_unreadable() {
    assert_eq!(parse_jtl(&vec![b','; MAX_BODY]), Err(UNREADABLE));
}

#[test]
fn columns_are_found_after_many_other_header_cells() {
    let others = 100_000;
    let header = format!("{}elapsed,responseCode", "x,".repeat(others));
    let row = format!("{}5,200", ",".repeat(others));
    let v = parse_jtl(&jtl(&header, &[row])).unwrap();
    assert_eq!(v.requests, 1.0);
    assert_eq!(v.codes, [1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(stats(&v), [5_000.0; 7]);
}

#[test]
fn row_cap() {
    let mut bytes = b"elapsed,responseCode\n".to_vec();
    for _ in 0..MAX_JTL_ROWS {
        bytes.extend_from_slice(b"1,200\n");
    }
    let v = parse_jtl(&bytes).unwrap();
    assert_eq!(v.requests, 2_000_000.0);
    bytes.extend_from_slice(b"1,200\n");
    assert_eq!(parse_jtl(&bytes), Err(UNREADABLE));
}

#[test]
fn version_fixture_reads_as_5_6_3() {
    assert_eq!(
        first_version(include_bytes!("fixtures/tools/jmeter-version.txt")).as_deref(),
        Some("5.6.3")
    );
}

#[test]
fn plan_text_for_both_loads() {
    let addr: SocketAddr = "127.0.0.1:4567".parse().unwrap();
    let p = plan(addr, "fixed-jmeter", Load::Vus { vus: 20, secs: 30 });
    for want in [
        r#"<stringProp name="ThreadGroup.num_threads">20</stringProp>"#,
        r#"<stringProp name="ThreadGroup.duration">30</stringProp>"#,
        r#"<intProp name="ThreadGroup.ramp_time">0</intProp>"#,
        r#"<intProp name="LoopController.loops">-1</intProp>"#,
        r#"<stringProp name="HTTPSampler.domain">127.0.0.1</stringProp>"#,
        r#"<stringProp name="HTTPSampler.port">4567</stringProp>"#,
        r#"<stringProp name="HTTPSampler.path">/t/fixed-jmeter</stringProp>"#,
        r#"<boolProp name="HTTPSampler.follow_redirects">false</boolProp>"#,
        r#"<boolProp name="HTTPSampler.auto_redirects">false</boolProp>"#,
        r#"<boolProp name="HTTPSampler.use_keepalive">true</boolProp>"#,
    ] {
        assert!(p.contains(want), "{want}\n{p}");
    }
    let r = plan(
        addr,
        "arrival-jmeter",
        Load::Rate {
            rps: 200,
            slots: 20,
            secs: 30,
        },
    );
    assert!(
        r.contains(r#"<stringProp name="OpenModelThreadGroup.schedule">rate(200/sec) even_arrivals(30 sec)</stringProp>"#),
        "{r}"
    );
    assert!(
        r.contains(r#"<stringProp name="HTTPSampler.path">/t/arrival-jmeter</stringProp>"#),
        "{r}"
    );
    for text in [&p, &r] {
        for banned in ["ResultCollector", "Timer", "Assertion", "{", "${"] {
            assert!(!text.contains(banned), "{banned}");
        }
    }
}

#[test]
fn args_and_dropped_env() {
    assert_eq!(
        JMETER_ARGS.to_vec(),
        [
            "-n",
            "-t",
            "plan.jmx",
            "-l",
            "result.jtl",
            "-j",
            "jmeter.log",
            "-Jjmeter.save.saveservice.output_format=csv",
            "-Jjmeter.save.saveservice.print_field_names=true",
            "-Jjmeterengine.nongui.port=0",
            "-Jjmeterengine.force.system.exit=true"
        ]
    );
    let vars = [
        "JVM_ARGS",
        "JMETER_HOME",
        "JMETER_OPTS",
        "HEAP",
        "GC_ALGO",
        "VERBOSE_GC",
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "JAVA_HOME",
        "JRE_HOME",
        "PATH",
        "HOME",
    ]
    .map(|n| (OsString::from(n), OsString::from("x")));
    let kept: Vec<String> = kept_env(vars.into_iter(), &JMETER_DROP_ENV)
        .into_iter()
        .map(|(n, _)| n.to_string_lossy().into_owned())
        .collect();
    assert_eq!(kept, ["JAVA_HOME", "JRE_HOME", "PATH", "HOME"]);
}
fn jtl(header: &str, rows: &[String]) -> Vec<u8> {
    let mut text = format!("{header}\n");
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    text.into_bytes()
}

#[test]
fn long_elapsed_cells_are_read_whole() {
    let junk_tail = format!("{}x,200", "0".repeat(64));
    assert_eq!(
        parse_jtl(&jtl("elapsed,responseCode", &[junk_tail])),
        Err(UNREADABLE)
    );
    let padded = format!("{}5,200", "0".repeat(70));
    let v = parse_jtl(&jtl("elapsed,responseCode", &[padded])).unwrap();
    assert_eq!(stats(&v), [5_000.0; 7]);
    let overflow = format!("1{},200", "0".repeat(70));
    assert_eq!(
        parse_jtl(&jtl("elapsed,responseCode", &[overflow])),
        Err(UNREADABLE)
    );
}

#[test]
fn long_response_code_cells_are_read_whole() {
    let rows = [
        format!("1,{}200", "0".repeat(70)),
        format!("2,{}x", "0".repeat(70)),
        format!("3,1{}", "0".repeat(70)),
        "4,200".to_string(),
    ];
    let v = parse_jtl(&jtl("elapsed,responseCode", &rows)).unwrap();
    assert_eq!(v.requests, 4.0);
    assert_eq!(v.codes, [2.0, 0.0, 0.0, 2.0, 0.0]);
    let s = stats(&v);
    assert_eq!((s[0], s[6]), (1_000.0, 4_000.0));
}

#[test]
fn long_header_names_do_not_match_by_prefix() {
    let long = format!("elapsed{}", "x".repeat(70));
    assert_eq!(
        parse_jtl(&jtl(
            &format!("{long},responseCode"),
            &["5,200".to_string()]
        )),
        Err(UNREADABLE)
    );
    let other = format!("{}elapsed", "x".repeat(70));
    let v = parse_jtl(&jtl(
        &format!("{other},elapsed,responseCode"),
        &["1,5,200".to_string()],
    ))
    .unwrap();
    assert_eq!(stats(&v), [5_000.0; 7]);
}

#[test]
fn lone_carriage_return_is_cell_content() {
    let v = parse_jtl(b"elapsed,responseCode\n5,200\n6,200\r").unwrap();
    assert_eq!(v.requests, 2.0);
    assert_eq!(v.codes, [1.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(stats(&v), [5_000.0; 7]);
    assert_eq!(
        parse_jtl(b"elapsed,responseCode\n6\r,200\r\n"),
        Err(UNREADABLE)
    );
}
