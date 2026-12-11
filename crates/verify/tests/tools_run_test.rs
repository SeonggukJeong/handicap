#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use handicap_verify::cases::{CaseSpec, Suite, suite};
use handicap_verify::server::{Behavior, TruthServer};
use handicap_verify::tools::Lat;
use handicap_verify::tools::{NO_ANSWER_REASON, ToolKind};
use handicap_verify::tools_jmeter::{
    JMETER_ARGS, JMETER_DROP_ENV, JMETER_NAME, PLAN_NAME, RESULT_NAME, VERSION_ARGS, plan,
};
use handicap_verify::tools_k6::{K6_ARGS, Load, SUMMARY_NAME, UNREADABLE, script};
use handicap_verify::tools_proc::ScratchDir;
use handicap_verify::tools_run::{
    KILL_FAILED_PROBE, LOAD_UNSUPPORTED, LOAD_UNSUPPORTED_JMETER, NO_VERSION, NOT_RUNNABLE,
    RunState, SPAWN_FAILED, TIMED_OUT, ToolBin, ToolRun, UNSETTLED, launch_of, probe_k6,
    probe_tool, probe_tool_with, run_k6_case, run_tool_case,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const SUMMARY_3: &str = r#"{"metrics":{"http_reqs":{"values":{"count":3,"rate":3}},"st_200":{"values":{"count":3}},"http_req_duration":{"values":{"min":20.0,"avg":20.0,"med":20.0,"p(90)":20.0,"p(95)":20.0,"p(99)":20.0,"max":20.0}},"http_req_waiting":{"values":{"min":20.0,"avg":20.0,"med":20.0,"p(90)":20.0,"p(95)":20.0,"p(99)":20.0,"max":20.0}}}}"#;

const KEY: &str = "fixed-k6";
const WAIT_GO: &str = "while [ ! -e go ]; do sleep 0.05; done\n";

fn write_tool(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("fake-k6.sh");
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn bin(path: PathBuf) -> ToolBin {
    ToolBin {
        kind: ToolKind::K6,
        path,
        version: "0.0.0".to_string(),
    }
}

fn fixed_spec() -> CaseSpec {
    suite(Suite::Tools)
        .into_iter()
        .find(|c| c.id == "fixed")
        .unwrap()
}

fn summary_cmd(json: &str) -> String {
    format!("cat > summary.json <<'EOF'\n{json}\nEOF\n")
}

/// 시험 폴더에 도구 입력 파일이 나타날 때까지(= 정답 서버에 등록되고 도구가 띄워질 때까지) 기다린다.
async fn wait_for_file(scratch: &ScratchDir, key: &str, name: &str) {
    let file = scratch.path().join(key).join(name);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !file.exists() {
        assert!(tokio::time::Instant::now() < deadline, "{name}이 안 나타남");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_script(scratch: &ScratchDir) {
    wait_for_file(scratch, KEY, "script.js").await;
}

async fn read_response(stream: &mut TcpStream) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..p]).into_owned();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .map_or(0, |v| v.trim().parse().unwrap());
            while buf.len() < p + 4 + len {
                let n = stream.read(&mut tmp).await.unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&tmp[..n]);
            }
            return;
        }
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "응답 머리를 받기 전에 연결이 닫힘");
        buf.extend_from_slice(&tmp[..n]);
    }
}

/// 정답 서버의 `<key>`로 요청 n개를 연결 하나로 차례로 보낸다.
async fn send(server: &TruthServer, key: &str, n: usize) {
    let mut stream = TcpStream::connect(server.addr()).await.unwrap();
    for _ in 0..n {
        let req = format!("GET /t/{key} HTTP/1.1\r\nHost: x\r\n\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        read_response(&mut stream).await;
    }
}

async fn run_plain(fake: &str, limit: Duration) -> ToolRun {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), fake);
    run_k6_case(
        &server,
        &bin(path),
        &fixed_spec(),
        &scratch,
        limit,
        "macos",
        false,
    )
    .await
}

async fn run_with_requests(fake: &str, n: usize) -> ToolRun {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), fake);
    let spec = fixed_spec();
    let tool = bin(path);
    let run = run_k6_case(
        &server,
        &tool,
        &spec,
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    );
    let driver = async {
        wait_for_script(&scratch).await;
        send(&server, KEY, n).await;
        std::fs::write(scratch.path().join(KEY).join("go"), "").unwrap();
    };
    let (result, ()) = tokio::join!(run, driver);
    result
}

#[tokio::test]
async fn ran_builds_a_side() {
    let fake = format!("{WAIT_GO}{}", summary_cmd(SUMMARY_3));
    let r = run_with_requests(&fake, 3).await;
    assert!(matches!(r.state, RunState::Ran), "{:?}", r.state);
    assert_eq!(r.requests, 3);
    assert_eq!(r.new_conn_requests, 1);
    assert!(r.wake.is_some());
    assert!(!r.may_still_run);
    let side = r.side.unwrap();
    assert_eq!(side.truth.requests, 3);
    assert_eq!(side.values.requests, 3.0);
    let p50 = side.truth.body.p50_us;
    assert!((20_000..60_000).contains(&p50), "{p50}");
}

#[tokio::test]
async fn nonzero_exit_is_failed_with_code_only() {
    let r = run_plain(
        "echo /secret/path >&2; echo /secret/path; exit 7\n",
        Duration::from_secs(20),
    )
    .await;
    match r.state {
        RunState::Failed(reason) => {
            assert_eq!(reason, "종료 코드 7");
            assert!(!reason.contains("secret"));
        }
        other => panic!("Failed가 아님: {other:?}"),
    }
    assert!(!r.may_still_run);
    assert!(r.side.is_none());
}

#[tokio::test]
async fn timeout_is_failed_and_continues() {
    let r = run_plain("sleep 300\n", Duration::from_secs(1)).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == TIMED_OUT),
        "{:?}",
        r.state
    );
    assert!(!r.may_still_run);
}

#[tokio::test]
async fn unreadable_summary_is_failed() {
    let broken = format!("{WAIT_GO}echo '{{' > summary.json\n");
    let r = run_with_requests(&broken, 3).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == UNREADABLE),
        "{:?}",
        r.state
    );
    assert_eq!(r.requests, 3);

    let missing = format!("{WAIT_GO}exit 0\n");
    let r = run_with_requests(&missing, 3).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == UNREADABLE),
        "{:?}",
        r.state
    );
}

async fn assert_unreadable(fake: &str) {
    let r = run_with_requests(fake, 3).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == UNREADABLE),
        "{:?}",
        r.state
    );
    assert_eq!(r.requests, 3);
    assert!(r.side.is_none());
}

#[tokio::test]
async fn summary_symlink_to_endless_file_is_unreadable() {
    assert_unreadable(&format!("{WAIT_GO}ln -s /dev/zero summary.json\n")).await;
}

#[tokio::test]
async fn summary_fifo_is_unreadable() {
    assert_unreadable(&format!("{WAIT_GO}mkfifo summary.json\n")).await;
}

#[tokio::test]
async fn summary_one_byte_over_the_cap_is_unreadable() {
    // 읽을 수 있는 JSON 뒤를 공백으로 채워 정확히 MAX_BODY + 1바이트로 만든다. 상한을 넘은 파일은 `read_result`와
    // `parse_summary`가 둘 다 거부하므로 이 테스트는 판정(UNREADABLE)만 고정하고 둘 중 누가 거부하는지는 가르지 않는다.
    let fake = format!(
        "{WAIT_GO}{}n=$(wc -c < summary.json)\nhead -c $((16777217 - n)) /dev/zero | tr '\\0' ' ' >> summary.json\n",
        summary_cmd(SUMMARY_3)
    );
    assert_unreadable(&fake).await;
}

#[tokio::test]
async fn missing_tool_is_spawn_failed() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let tool = bin(scratch.path().join("no-such"));
    let r = run_k6_case(
        &server,
        &tool,
        &fixed_spec(),
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == SPAWN_FAILED),
        "{:?}",
        r.state
    );
    assert!(!r.may_still_run);
}

#[tokio::test]
async fn unsupported_load_is_failed_before_anything_runs() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), "exit 0\n");
    let mut spec = fixed_spec();
    spec.profile
        .as_object_mut()
        .unwrap()
        .insert("vu_stages".to_string(), serde_json::json!([]));
    let r = run_k6_case(
        &server,
        &bin(path),
        &spec,
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == LOAD_UNSUPPORTED),
        "{:?}",
        r.state
    );
    assert_eq!(r.requests, 0);
    assert!(!scratch.path().join(ToolKind::K6.case_key(spec.id)).exists());
}

#[tokio::test]
async fn no_requests_is_no_answer() {
    let r = run_plain(&summary_cmd(SUMMARY_3), Duration::from_secs(20)).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == NO_ANSWER_REASON),
        "{:?}",
        r.state
    );
    assert_eq!(r.requests, 0);
}

#[tokio::test]
async fn unsettled_records_stop_everything_after() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), "exit 0\n");
    let mut spec = fixed_spec();
    spec.behavior = Arc::new(|_| Behavior {
        head_delay: Duration::from_secs(8),
        status: 200,
        body_bytes: 0,
        body_spread: Duration::ZERO,
        close: false,
        json: None,
        mark: 0,
        location: None,
        avoid_edge: false,
    });
    let tool = bin(path);
    let run = run_k6_case(
        &server,
        &tool,
        &spec,
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    );
    let driver = async {
        wait_for_script(&scratch).await;
        let mut stream = TcpStream::connect(server.addr()).await.unwrap();
        let req = format!("GET /t/{KEY} HTTP/1.1\r\nHost: x\r\n\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        stream
    };
    let (r, _stream) = tokio::join!(run, driver);
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == UNSETTLED),
        "{:?}",
        r.state
    );
    assert!(r.may_still_run);
}

#[tokio::test]
async fn probe_reads_version_or_says_why() {
    let scratch = ScratchDir::create().unwrap();
    let ok = write_tool(
        scratch.path(),
        "echo \"k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)\"\n",
    );
    let found = probe_k6(Some(&ok), scratch.path()).await.unwrap();
    assert_eq!(found.version, "2.4.0");
    assert_eq!(found.kind, ToolKind::K6);

    let hello = write_tool(scratch.path(), "echo hello\n");
    assert_eq!(
        probe_k6(Some(&hello), scratch.path()).await.err(),
        Some(NO_VERSION)
    );
    let fail = write_tool(scratch.path(), "exit 1\n");
    assert_eq!(
        probe_k6(Some(&fail), scratch.path()).await.err(),
        Some(NO_VERSION)
    );
    let missing = scratch.path().join("no-such-tool");
    assert_eq!(
        probe_k6(Some(&missing), scratch.path()).await.err(),
        Some(NOT_RUNNABLE)
    );
}

#[tokio::test]
async fn script_file_is_written_where_the_tool_runs() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), "cp script.js seen.js\nexit 1\n");
    let r = run_k6_case(
        &server,
        &bin(path),
        &fixed_spec(),
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    assert!(matches!(r.state, RunState::Failed(_)));
    let seen = std::fs::read_to_string(scratch.path().join(KEY).join("seen.js")).unwrap();
    assert_eq!(
        seen,
        script(server.addr(), KEY, Load::Vus { vus: 20, secs: 30 })
    );
}

#[tokio::test]
async fn k6_gets_an_empty_config_file_next_to_the_script() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(
        scratch.path(),
        "printf '%s\\n' \"$@\" > args.txt\ncp config.json seen-config.json\nexit 1\n",
    );
    let r = run_k6_case(
        &server,
        &bin(path),
        &fixed_spec(),
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    assert!(matches!(r.state, RunState::Failed(_)));
    let dir = scratch.path().join(KEY);
    let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
    assert_eq!(
        args,
        "run\n--quiet\n--no-color\n--no-usage-report\n--config\nconfig.json\nscript.js\n"
    );
    let seen = std::fs::read(dir.join("seen-config.json")).unwrap();
    assert_eq!(seen, b"{}");
}
mod case_tools_tests {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use handicap_verify::cases::{CaseSpec, STEP_ID, Suite, suite};
    use handicap_verify::compare::{CaseOutcome, NO_REPORT_VALUE};
    use handicap_verify::driver::{
        HALTED_REASON, NOT_REACHED_REASON, SETTING_DIRTY_REASON, TOOL_HALTED, case_tools,
        handicap_run,
    };
    use handicap_verify::record::{CaseLog, Ending, Record, Tags};
    use handicap_verify::tools::{Lat, Side, ToolKind, Values, truth_of};
    use handicap_verify::tools_run::{RunState, ToolRun};
    use serde_json::{Value, json};

    fn spec() -> CaseSpec {
        suite(Suite::Tools)
            .into_iter()
            .find(|c| c.id == "fixed")
            .unwrap()
    }

    fn record(base: Instant, i: u64) -> Record {
        let t_read = base + Duration::from_millis(i);
        Record {
            seq: i,
            first_on_conn: i == 0,
            t_read,
            wall_read_us: 0,
            wall_sent_us: None,
            wall_after_us: None,
            t_head: Some(t_read + Duration::from_micros(20_000)),
            t_last: Some(t_read + Duration::from_micros(20_000)),
            status: 200,
            body_bytes: 0,
            ending: Ending::Responded,
            tags: Tags::default(),
            mark: 0,
        }
    }

    fn log3() -> CaseLog {
        let base = Instant::now();
        CaseLog {
            records: (0..3).map(|i| record(base, i)).collect(),
            overflowed: false,
        }
    }

    fn stats(base: u64) -> Value {
        json!({
            "min_us": base, "mean_us": base, "p50_us": base, "p90_us": base,
            "p95_us": base, "p99_us": base, "max_us": base, "stdev_us": 0, "capped": false
        })
    }

    fn reports() -> BTreeMap<String, Value> {
        BTreeMap::from([(
            String::new(),
            json!({
                "summary": { "count": 3, "stats": stats(20_000) },
                "status_distribution": { "200": 3 },
                "latency_basis": {
                    "selected": "body",
                    "steps": [{ "step_id": STEP_ID, "header": stats(20_000), "body": stats(20_000) }]
                }
            }),
        )])
    }

    fn handicap(outcome: &CaseOutcome, rep: &BTreeMap<String, Value>) -> ToolRun {
        handicap_run(&spec(), outcome, &log3(), rep, None, None)
    }

    fn k6(state: RunState, with_side: bool) -> ToolRun {
        let side = with_side.then(|| Side {
            tool: ToolKind::K6,
            truth: truth_of(&log3()).unwrap(),
            values: Values {
                requests: 3.0,
                codes: [3.0, 0.0, 0.0, 0.0, 0.0],
                body: Lat::Stats([20_000.0; 7]),
                header: Lat::Stats([20_000.0; 7]),
            },
        });
        ToolRun {
            kind: ToolKind::K6,
            state,
            requests: 3,
            new_conn_requests: 1,
            wake: None,
            stalls: None,
            side,
            log: None,
            may_still_run: false,
        }
    }

    #[test]
    fn both_ran_gives_rows_with_marks() {
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &reports());
        assert!(matches!(h.state, RunState::Ran), "{:?}", h.state);
        assert_eq!(h.requests, 3);
        assert_eq!(h.new_conn_requests, 1);
        let ct = case_tools(
            vec![ToolKind::Handicap, ToolKind::K6],
            vec![k6(RunState::Ran, true), h],
        );
        assert!(!ct.rows.is_empty());
        let row = ct.rows.iter().find(|r| r.label == "요청 수").unwrap();
        assert!(row.handicap_largest.is_some());
    }

    #[test]
    fn k6_failed_keeps_handicap_rows_without_marks() {
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &reports());
        let ct = case_tools(
            vec![ToolKind::Handicap, ToolKind::K6],
            vec![h, k6(RunState::Failed("종료 코드 1".to_string()), false)],
        );
        assert_eq!(ct.runs.len(), 2);
        assert!(!ct.rows.is_empty());
        for r in &ct.rows {
            assert_eq!(r.cells.len(), 1, "{}", r.label);
            assert_eq!(r.cells[0].tool, ToolKind::Handicap);
            assert_eq!(r.handicap_largest, None, "{}", r.label);
        }
    }

    #[test]
    fn marks_need_every_planned_tool_to_have_run() {
        // k6가 `Failed`인데 칸(side)을 지닌 입력은 두 도구 코드가 만들지 않는다 — 「돌기로 한 도구가 끝까지 돌지 못함」을 대신해 `complete`만 시험한다.
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &reports());
        let ct = case_tools(
            vec![ToolKind::Handicap, ToolKind::K6],
            vec![h, k6(RunState::Failed("종료 코드 1".to_string()), true)],
        );
        assert!(!ct.rows.is_empty());
        for r in &ct.rows {
            assert_eq!(r.handicap_largest, None, "{}", r.label);
        }
    }

    #[test]
    fn handicap_exec_failed_keeps_its_counts() {
        let h = handicap(
            &CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
            &BTreeMap::new(),
        );
        assert!(
            matches!(&h.state, RunState::Failed(m) if m == "run이 failed로 끝남"),
            "{:?}",
            h.state
        );
        assert_eq!(h.requests, 3);
        assert!(h.side.is_none());
        let ct = case_tools(
            vec![ToolKind::Handicap, ToolKind::K6],
            vec![h, k6(RunState::Ran, true)],
        );
        assert!(!ct.rows.is_empty());
        for r in &ct.rows {
            assert_eq!(r.cells.len(), 1, "{}", r.label);
            assert_eq!(r.cells[0].tool, ToolKind::K6);
            assert_eq!(r.handicap_largest, None, "{}", r.label);
        }
    }

    #[test]
    fn handicap_skipped_is_skipped_not_failed() {
        let h = handicap(
            &CaseOutcome::Skipped("조건을 만들 수 없음".to_string()),
            &BTreeMap::new(),
        );
        assert!(
            matches!(&h.state, RunState::Skipped(m) if m == "조건을 만들 수 없음"),
            "{:?}",
            h.state
        );
        for reason in [
            TOOL_HALTED,
            HALTED_REASON,
            NOT_REACHED_REASON,
            SETTING_DIRTY_REASON,
        ] {
            let h = handicap(
                &CaseOutcome::ExecFailed(reason.to_string()),
                &BTreeMap::new(),
            );
            assert!(
                matches!(&h.state, RunState::Skipped(m) if m == reason),
                "{reason}: {:?}",
                h.state
            );
        }
    }

    #[test]
    fn handicap_report_without_stats_is_failed_run() {
        let mut rep = reports();
        rep.get_mut("").unwrap()["summary"]
            .as_object_mut()
            .unwrap()
            .remove("stats");
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &rep);
        assert!(
            matches!(&h.state, RunState::Failed(m) if m == NO_REPORT_VALUE),
            "{:?}",
            h.state
        );
        assert!(h.side.is_none());
    }

    #[test]
    fn k6_not_planned_is_absent_and_marks_are_none() {
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &reports());
        let ct = case_tools(vec![ToolKind::Handicap], vec![h]);
        assert_eq!(ct.runs.len(), 1);
        assert!(!ct.rows.is_empty());
        for r in &ct.rows {
            assert_eq!(r.cells.len(), 1, "{}", r.label);
            assert_eq!(r.handicap_largest, None, "{}", r.label);
        }
    }

    #[test]
    fn runs_are_listed_in_tool_order_whatever_the_run_order() {
        let h = handicap(&CaseOutcome::Compared(Vec::new()), &reports());
        let ct = case_tools(
            vec![ToolKind::K6, ToolKind::Handicap],
            vec![k6(RunState::Ran, true), h],
        );
        assert_eq!(ct.runs[0].kind, ToolKind::Handicap);
        assert_eq!(ct.runs[1].kind, ToolKind::K6);
        assert_eq!(ct.order, [ToolKind::K6, ToolKind::Handicap]);
    }
}

const JTL_3: &str =
    "timeStamp,elapsed,label,responseCode\n0,20,req,200\n1,20,req,200\n2,20,req,200\n";
const JKEY: &str = "fixed-jmeter";

fn jmeter_bin(path: PathBuf) -> ToolBin {
    ToolBin {
        kind: ToolKind::JMeter,
        path,
        version: "0.0.0".to_string(),
    }
}

async fn jmeter_with_requests(fake: &str, n: usize) -> ToolRun {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), fake);
    let spec = fixed_spec();
    let tool = jmeter_bin(path);
    let run = run_tool_case(
        ToolKind::JMeter,
        &server,
        &tool,
        &spec,
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    );
    let driver = async {
        wait_for_file(&scratch, JKEY, PLAN_NAME).await;
        send(&server, JKEY, n).await;
        std::fs::write(scratch.path().join(JKEY).join("go"), "").unwrap();
    };
    let (result, ()) = tokio::join!(run, driver);
    result
}

async fn jmeter_plain(fake: &str) -> (ToolRun, ScratchDir, TruthServer) {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), fake);
    let r = run_tool_case(
        ToolKind::JMeter,
        &server,
        &jmeter_bin(path),
        &fixed_spec(),
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    (r, scratch, server)
}

#[tokio::test]
async fn jmeter_ran_builds_a_side() {
    let fake = format!("{WAIT_GO}cat > result.jtl <<'EOF'\n{JTL_3}EOF\n");
    let r = jmeter_with_requests(&fake, 3).await;
    assert!(matches!(r.state, RunState::Ran), "{:?}", r.state);
    assert_eq!(r.kind, ToolKind::JMeter);
    assert_eq!(r.requests, 3);
    assert!(!r.may_still_run);
    let side = r.side.unwrap();
    assert_eq!(side.tool, ToolKind::JMeter);
    assert_eq!(side.values.requests, 3.0);
    assert_eq!(side.values.body, Lat::Stats([20_000.0; 7]));
    assert_eq!(side.values.header, Lat::NotApplicable);
}

#[tokio::test]
async fn jmeter_plan_file_is_written_where_the_tool_runs() {
    let (r, scratch, server) = jmeter_plain("cp plan.jmx seen.jmx\nls > files.txt\nexit 1\n").await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == "종료 코드 1"),
        "{:?}",
        r.state
    );
    let dir = scratch.path().join(JKEY);
    let seen = std::fs::read_to_string(dir.join("seen.jmx")).unwrap();
    assert_eq!(
        seen,
        plan(server.addr(), JKEY, Load::Vus { vus: 20, secs: 30 })
    );
    let files = std::fs::read_to_string(dir.join("files.txt")).unwrap();
    assert!(!files.lines().any(|l| l == "script.js"), "{files}");
    assert!(!files.lines().any(|l| l == "config.json"), "{files}");
}

#[tokio::test]
async fn jmeter_gets_its_arguments() {
    let (_r, scratch, _server) = jmeter_plain("printf '%s\\n' \"$@\" > args.txt\nexit 1\n").await;
    let args = std::fs::read_to_string(scratch.path().join(JKEY).join("args.txt")).unwrap();
    let lines: Vec<&str> = args.lines().collect();
    assert_eq!(lines, JMETER_ARGS);
}

#[tokio::test]
async fn jmeter_missing_result_is_unreadable() {
    let r = jmeter_with_requests(&format!("{WAIT_GO}exit 0\n"), 3).await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == UNREADABLE),
        "{:?}",
        r.state
    );
    assert_eq!(r.requests, 3);
    assert!(!r.may_still_run);
}

#[tokio::test]
async fn jmeter_leftover_child_is_gone_after_the_run() {
    let (r, scratch, _server) = jmeter_plain("sleep 300 & echo $! > child.pid\nexit 0\n").await;
    let child = read_pid(&scratch.path().join(JKEY).join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert!(!r.may_still_run);
    assert!(
        gone_within(child, Duration::from_secs(2)).await,
        "남은 자식이 안 끝남"
    );
}

#[tokio::test]
async fn jmeter_unsupported_load() {
    let server = TruthServer::start().await.unwrap();
    let scratch = ScratchDir::create().unwrap();
    let path = write_tool(scratch.path(), "touch \"${0%/*}/launched\"\nexit 0\n");
    let mut spec = fixed_spec();
    spec.profile
        .as_object_mut()
        .unwrap()
        .insert("vu_stages".to_string(), serde_json::json!([]));
    let r = run_tool_case(
        ToolKind::JMeter,
        &server,
        &jmeter_bin(path),
        &spec,
        &scratch,
        Duration::from_secs(20),
        "macos",
        false,
    )
    .await;
    assert!(
        matches!(&r.state, RunState::Failed(m) if m == LOAD_UNSUPPORTED_JMETER),
        "{:?}",
        r.state
    );
    assert_eq!(r.kind, ToolKind::JMeter);
    assert_eq!(r.requests, 0);
    assert!(!scratch.path().join("launched").exists(), "도구가 띄워짐");
    assert!(!scratch.path().join(JKEY).join(PLAN_NAME).exists());
    let settled = server.take_settled(JKEY, Duration::from_millis(200)).await;
    assert_eq!(settled.log.records.len(), 0);
}

#[tokio::test]
async fn probe_tool_asks_jmeter_for_its_version() {
    let scratch = ScratchDir::create().unwrap();
    let text = include_str!("fixtures/tools/jmeter-version.txt");
    let ok = write_tool(
        scratch.path(),
        &format!("[ \"$1\" = \"--version\" ] || exit 9\ncat <<'EOF'\n{text}\nEOF\n"),
    );
    let found = probe_tool(ToolKind::JMeter, Some(&ok), scratch.path())
        .await
        .unwrap();
    assert_eq!(found.version, "5.6.3");
    assert_eq!(found.kind, ToolKind::JMeter);

    let hello = write_tool(scratch.path(), "echo hello\n");
    assert_eq!(
        probe_tool(ToolKind::JMeter, Some(&hello), scratch.path())
            .await
            .err(),
        Some(NO_VERSION)
    );
    let missing = scratch.path().join("no-such-tool");
    assert_eq!(
        probe_tool(ToolKind::JMeter, Some(&missing), scratch.path())
            .await
            .err(),
        Some(NOT_RUNNABLE)
    );
    assert_eq!(
        probe_tool(ToolKind::Handicap, Some(&ok), scratch.path())
            .await
            .err(),
        Some(NOT_RUNNABLE)
    );
}

const VERSION_WITH_LEFTOVER: &str =
    "[ \"$1\" = \"--version\" ] || exit 9\nsleep 300 & echo $! > child.pid\necho 5.6.3\n";

#[tokio::test]
async fn probe_leftover_that_cannot_be_killed_is_kill_failed() {
    let scratch = ScratchDir::create().unwrap();
    let fake = write_tool(scratch.path(), VERSION_WITH_LEFTOVER);
    let got = probe_tool_with(
        ToolKind::JMeter,
        Some(&fake),
        scratch.path(),
        Path::new("/usr/bin/true"),
    )
    .await;
    let child = read_pid(&scratch.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(got.err(), Some(KILL_FAILED_PROBE));
    assert!(!is_gone(child), "끝내기가 아무것도 안 했는데 자식이 끝남");
}

#[tokio::test]
async fn probe_leftover_that_is_killed_reads_the_version() {
    let scratch = ScratchDir::create().unwrap();
    let fake = write_tool(scratch.path(), VERSION_WITH_LEFTOVER);
    let got = probe_tool(ToolKind::JMeter, Some(&fake), scratch.path()).await;
    let child = read_pid(&scratch.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(got.map(|b| b.version).ok(), Some("5.6.3".to_string()));
    assert!(
        gone_within(child, Duration::from_secs(2)).await,
        "남은 자식이 안 끝남"
    );
}

#[test]
fn launch_of_each_tool() {
    let j = launch_of(ToolKind::JMeter).unwrap();
    assert_eq!(j.program, JMETER_NAME);
    assert_eq!(j.version_args, &VERSION_ARGS[..]);
    assert_eq!(j.run_args, &JMETER_ARGS[..]);
    assert_eq!(j.drop_env, &JMETER_DROP_ENV[..]);
    assert!(j.kill_leftovers);
    assert_eq!(j.result_name, RESULT_NAME);
    assert_eq!(j.result_name, "result.jtl");

    let k = launch_of(ToolKind::K6).unwrap();
    assert_eq!(k.program, "k6");
    assert_eq!(k.version_args, &["version"][..]);
    assert_eq!(k.run_args, &K6_ARGS[..]);
    assert_eq!(k.drop_env, &["K6_"][..]);
    assert!(!k.kill_leftovers);
    assert_eq!(k.result_name, SUMMARY_NAME);
    assert_eq!(k.result_name, "summary.json");

    assert!(launch_of(ToolKind::Handicap).is_none());
}

fn is_gone(pid: i32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    stat.is_empty() || stat.starts_with('Z')
}

async fn gone_within(pid: i32, limit: Duration) -> bool {
    let deadline = std::time::Instant::now() + limit;
    loop {
        if is_gone(pid) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn kill_now(pid: i32) {
    let _ = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
}

async fn read_pid(path: &Path) -> i32 {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse::<i32>()
        {
            return pid;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "pid 파일이 나타나지 않음"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// 시험이 단언에서 멈춰도 기록해 둔 프로세스를 남기지 않는다. 이미 끝난 번호는 다른 프로세스가 받았을 수 있어 보내지 않는다.
struct KillOnDrop(Vec<i32>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        for pid in &self.0 {
            if !is_gone(*pid) {
                kill_now(*pid);
            }
        }
    }
}
