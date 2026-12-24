//! 흐름 나누기의 실행: 반복마다 앞 스텝 → 흐름 하나 → 뒤 스텝 (request-mix A1).
//! 세 부하 진입점(`run_vu`·`run_vu_curve`·`run_arrival`)은 복제된 VU 루프라 각각 직접 탄다.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use handicap_engine::{
    BindingPolicy, DataSet, FailureFieldLimits, LatencyBasis, MetricFlush, RampDown, RunClock,
    RunPlan, Scenario, Stage, ThinkTime, run_scenario, run_scenario_open_loop,
    run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{any, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const MIX: &str = "01HX00000000000000000000M1";

#[derive(Debug, Clone, Copy)]
enum Mode {
    Closed,
    Curve,
    Open,
}

const ALL_MODES: [Mode; 3] = [Mode::Closed, Mode::Curve, Mode::Open];

struct Out {
    /// (스텝 id, 갈래) → 횟수.
    branches: BTreeMap<(String, String), u64>,
    launched: u64,
}

impl Out {
    fn branch_total(&self) -> u64 {
        self.branches.values().sum()
    }
}

fn plan(mode: Mode, ms: u64) -> RunPlan {
    let mut p = RunPlan {
        clock: RunClock::default(),
        vus: 1,
        ramp_up: Duration::ZERO,
        duration: Duration::from_millis(ms),
        env: Default::default(),
        loop_breakdown_cap: 0,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: Some(ThinkTime {
            min_ms: 10,
            max_ms: 10,
        }),
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    };
    match mode {
        Mode::Closed => {}
        Mode::Curve => {
            // 1초에 걸쳐 1까지 올라간 뒤 유지한다.
            p.duration = Duration::from_millis(1000 + ms);
            p.vu_stages = Some(vec![
                Stage {
                    target: 1,
                    duration_seconds: 1,
                },
                Stage {
                    target: 1,
                    duration_seconds: 1,
                },
            ]);
        }
        Mode::Open => {
            p.think_time = None;
            p.target_rps = Some(40);
            p.max_in_flight = Some(1);
        }
    }
    p
}

async fn run(mode: Mode, yaml: &str, plan: RunPlan) -> Out {
    let scenario = Arc::new(Scenario::from_yaml(yaml).expect("parses"));
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(1024);
    let cancel = CancellationToken::new();
    let h = match mode {
        Mode::Closed => tokio::spawn(run_scenario(scenario, plan, tx, cancel)),
        Mode::Curve => tokio::spawn(run_scenario_vu_curve(scenario, plan, tx, cancel)),
        Mode::Open => tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel)),
    };
    let mut out = Out {
        branches: BTreeMap::new(),
        launched: 0,
    };
    while let Some(f) = rx.recv().await {
        for b in f.branch_stats {
            *out.branches.entry((b.step_id, b.branch)).or_default() += b.count;
        }
        out.launched += f.open_loop_seconds.iter().map(|s| s.launched).sum::<u64>();
    }
    h.await.expect("join").expect("run ok");
    out
}

async fn server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    server
}

/// 도착 순서의 경로(쿼리 포함).
async fn paths(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| match r.url.query() {
            Some(q) => format!("{}?{q}", r.url.path()),
            None => r.url.path().to_string(),
        })
        .collect()
}

fn count(paths: &[String], p: &str) -> usize {
    paths.iter().filter(|s| *s == p).count()
}

fn http(base: &str, id: &str, url: &str, extra: &str) -> String {
    format!(
        "{{ id: \"{id}\", name: \"{id}\", type: http, request: {{ method: GET, url: \"{base}{url}\" }}{extra} }}"
    )
}

/// `before` → `mix`(흐름 a, b) → `after`.
fn yaml(setup: &str, before: &[String], a: &[String], b: &[String], after: &[String]) -> String {
    let mix = format!(
        "{{ id: \"{MIX}\", name: m, type: mix, flows: [{{ name: a, steps: [{}] }}, {{ name: b, steps: [{}] }}] }}",
        a.join(", "),
        b.join(", ")
    );
    let steps: Vec<String> = before
        .iter()
        .cloned()
        .chain([mix])
        .chain(after.iter().cloned())
        .collect();
    format!(
        "version: 1\nname: t\n{setup}steps: [{}]\n",
        steps.join(", ")
    )
}

/// `/pre` → 흐름 a: `/a` · 흐름 b: `/b1`, `/b2` → `/post`.
fn basic(base: &str, setup: &str) -> String {
    yaml(
        setup,
        &[http(base, "pre", "/pre", "")],
        &[http(base, "a", "/a", "")],
        &[http(base, "b1", "/b1", ""), http(base, "b2", "/b2", "")],
        &[http(base, "post", "/post", "")],
    )
}

fn login_setup(base: &str) -> String {
    format!(
        "setup:\n  steps: [{}]\n",
        http(base, "01HX00000000000000000000S1", "/login", "")
    )
}

fn assert_cycles(got: &[String], cycle: &[&str], ctx: &str) {
    let want: Vec<&str> = cycle.iter().cycle().take(got.len()).copied().collect();
    assert_eq!(got, want.as_slice(), "{ctx}");
    assert!(got.len() >= cycle.len(), "{ctx}: {got:?}");
}

/// 흐름별 기록이 서버가 받은 흐름 첫 요청 수와 맞는가.
/// 기한에 잘린 마지막 반복 하나는 기록만 되고 요청이 없을 수 있다.
fn assert_flow_counts(out: &Out, got: &[String], ctx: &str) {
    let keys: Vec<(&str, &str)> = out
        .branches
        .keys()
        .map(|(id, b)| (id.as_str(), b.as_str()))
        .collect();
    assert_eq!(keys, [(MIX, "flow_0"), (MIX, "flow_1")], "{ctx}");
    let extra: Vec<i128> = [("flow_0", "/a"), ("flow_1", "/b1")]
        .iter()
        .map(|(flow, first)| {
            let recorded = out.branches[&(MIX.to_string(), flow.to_string())];
            i128::from(recorded) - count(got, first) as i128
        })
        .collect();
    assert!(
        extra.iter().all(|d| *d >= 0) && extra.iter().sum::<i128>() <= 1,
        "{ctx}: 기록 - 요청 = {extra:?}, {:?}",
        out.branches
    );
}

#[tokio::test]
async fn each_iteration_runs_one_flow_between_pre_and_post() {
    for mode in ALL_MODES {
        let server = server().await;
        let out = run(mode, &basic(&server.uri(), ""), plan(mode, 500)).await;
        let got = paths(&server).await;
        assert_cycles(
            &got,
            &["/pre", "/a", "/post", "/pre", "/b1", "/b2", "/post"],
            &format!("{mode:?}"),
        );
        assert_flow_counts(&out, &got, &format!("{mode:?}"));
    }
}

#[tokio::test]
async fn closed_start_flow_follows_vu_id() {
    for mode in [Mode::Closed, Mode::Curve] {
        let server = server().await;
        let mut p = plan(mode, 300);
        p.vu_offset = 1;
        let out = run(mode, &basic(&server.uri(), ""), p).await;
        let got = paths(&server).await;
        assert_eq!(got[1], "/b1", "{mode:?}");
        assert_flow_counts(&out, &got, &format!("{mode:?}"));
        let of = |flow: &str| out.branches[&(MIX.to_string(), flow.to_string())];
        assert!(of("flow_1") >= of("flow_0"), "{mode:?}: {:?}", out.branches);
    }
}

#[tokio::test]
async fn open_start_flow_follows_shard_not_offset() {
    for (shard, first) in [(0, "/a"), (1, "/b1")] {
        let server = server().await;
        let mut p = plan(Mode::Open, 300);
        p.vu_offset = 101 - shard;
        p.shard_index = shard;
        run(Mode::Open, &basic(&server.uri(), ""), p).await;
        assert_eq!(paths(&server).await[1], first, "shard={shard}");
    }
}

fn open_plan(rps: u32, slots: u32) -> RunPlan {
    let mut p = plan(Mode::Open, 500);
    p.target_rps = Some(rps);
    p.max_in_flight = Some(slots);
    p
}

fn unique_rows(n: usize) -> Arc<DataSet> {
    Arc::new(DataSet {
        policy: BindingPolicy::Unique,
        seed: 0,
        rows: (0..n)
            .map(|i| BTreeMap::from([("row".to_string(), i.to_string())]))
            .collect(),
    })
}

#[tokio::test]
async fn open_flow_counts_equal_launched() {
    // (이름, 준비 있음, 처음 몇 번의 준비를 실패시키나, 데이터셋 행 수, 슬롯 수)
    let cases: [(&str, bool, u64, Option<usize>, u32); 5] = [
        ("준비 없음", false, 0, None, 5),
        ("준비 있음", true, 0, None, 5),
        ("준비가 일부 슬롯에서 실패", true, 2, None, 5),
        // 행이 슬롯 수 이상이면 준비 안 된 슬롯의 도착이 소진을 만나지 않는다.
        ("unique 소진 + 준비", true, 0, Some(2), 5),
        ("unique 소진", false, 0, Some(7), 3),
    ];
    for (name, has_setup, failures, rows, slots) in cases {
        let server = MockServer::start().await;
        if failures > 0 {
            Mock::given(path("/login"))
                .respond_with(ResponseTemplate::new(500))
                .up_to_n_times(failures)
                .with_priority(1)
                .mount(&server)
                .await;
        }
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let setup = if has_setup {
            login_setup(&server.uri())
        } else {
            String::new()
        };
        let mut p = open_plan(200, slots);
        if let Some(n) = rows {
            p.data_bindings = vec![unique_rows(n)];
        }
        let out = run(Mode::Open, &basic(&server.uri(), &setup), p).await;
        assert!(out.launched > 0, "{name}");
        assert_eq!(
            out.branch_total(),
            out.launched,
            "{name}: {:?}",
            out.branches
        );
        assert!(
            out.branches
                .keys()
                .all(|(id, b)| id == MIX && (b == "flow_0" || b == "flow_1")),
            "{name}: {:?}",
            out.branches
        );
    }
}

/// 요청마다 1씩 느는 번호를 `{key: "<tag>-<n>"}`으로 돌려준다.
struct Numbered {
    key: &'static str,
    tag: &'static str,
    next: AtomicUsize,
}

impl Respond for Numbered {
    fn respond(&self, _req: &Request) -> ResponseTemplate {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({ self.key: format!("{}-{n}", self.tag) }))
    }
}

async fn numbered(server: &MockServer, at: &str, key: &'static str, tag: &'static str) {
    Mock::given(path(at))
        .respond_with(Numbered {
            key,
            tag,
            next: AtomicUsize::new(0),
        })
        .with_priority(1)
        .mount(server)
        .await;
}

fn extract(var: &str) -> String {
    format!(", extract: [{{ from: body, var: {var}, path: \"$.{var}\" }}]")
}

#[tokio::test]
async fn value_extracted_in_flow_is_used_by_next_step() {
    for mode in ALL_MODES {
        let server = server().await;
        numbered(&server, "/b1", "odds", "o").await;
        let base = server.uri();
        let y = yaml(
            "",
            &[],
            &[http(&base, "a", "/a", "")],
            &[
                http(&base, "b1", "/b1", &extract("odds")),
                http(&base, "b2", "/b2?odds={{odds}}", ""),
            ],
            &[],
        );
        run(mode, &y, plan(mode, 500)).await;
        let got: Vec<String> = paths(&server)
            .await
            .into_iter()
            .filter(|p| p.starts_with("/b2"))
            .collect();
        assert!(got.len() >= 2, "{mode:?}: {got:?}");
        for (n, p) in got.iter().enumerate() {
            assert_eq!(p, &format!("/b2?odds=o-{n}"), "{mode:?}");
        }
    }
}

#[tokio::test]
async fn extracted_value_reaches_post() {
    for mode in ALL_MODES {
        let server = server().await;
        numbered(&server, "/a", "tok", "a").await;
        numbered(&server, "/b1", "tok", "b").await;
        let base = server.uri();
        let y = yaml(
            "",
            &[],
            &[http(&base, "a", "/a", &extract("tok"))],
            &[http(&base, "b1", "/b1", &extract("tok"))],
            &[http(&base, "post", "/post?t={{tok}}", "")],
        );
        run(mode, &y, plan(mode, 500)).await;
        let got = paths(&server).await;
        let posts: Vec<&String> = got.iter().filter(|p| p.starts_with("/post")).collect();
        assert!(posts.len() >= 2, "{mode:?}: {got:?}");
        for (n, p) in posts.iter().enumerate() {
            let tag = if n % 2 == 0 { "a" } else { "b" };
            assert_eq!(**p, format!("/post?t={tag}-{}", n / 2), "{mode:?}");
        }
    }
}

#[tokio::test]
async fn end_iteration_in_flow_skips_post() {
    for mode in ALL_MODES {
        let server = server().await;
        let base = server.uri();
        let poll = format!(
            "{{ id: \"l\", name: l, type: loop, repeat: 2, while: {{ left: \"1\", op: eq, right: \"1\" }}, do: [{}] }}",
            http(&base, "w", "/w", "")
        );
        let y = yaml(
            "",
            &[http(&base, "pre", "/pre", "")],
            &[poll],
            &[http(&base, "b1", "/b1", "")],
            &[http(&base, "post", "/post", "")],
        );
        run(mode, &y, plan(mode, 500)).await;
        assert_cycles(
            &paths(&server).await,
            &["/pre", "/w", "/w", "/pre", "/b1", "/post"],
            &format!("{mode:?}"),
        );
    }
}

#[tokio::test]
async fn setup_runs_once_per_slot_regardless_of_flows() {
    for mode in ALL_MODES {
        let server = server().await;
        let y = basic(&server.uri(), &login_setup(&server.uri()));
        let mut p = plan(mode, 600);
        match mode {
            Mode::Closed => p.vus = 2,
            Mode::Curve => {
                p.vus = 2;
                for s in p.vu_stages.as_mut().unwrap() {
                    s.target = 2;
                }
            }
            Mode::Open => p.max_in_flight = Some(2),
        }
        run(mode, &y, p).await;
        let got = paths(&server).await;
        assert_eq!(count(&got, "/login"), 2, "{mode:?}: {got:?}");
        assert!(count(&got, "/pre") > 2, "{mode:?}: {got:?}");
    }
}

#[tokio::test]
async fn no_mix_records_no_branch() {
    for mode in ALL_MODES {
        let server = server().await;
        let y = format!(
            "version: 1\nname: t\nsteps: [{}]\n",
            http(&server.uri(), "a", "/a", "")
        );
        let out = run(mode, &y, plan(mode, 300)).await;
        assert!(out.branches.is_empty(), "{mode:?}: {:?}", out.branches);
        assert!(count(&paths(&server).await, "/a") > 0, "{mode:?}");
    }
}
