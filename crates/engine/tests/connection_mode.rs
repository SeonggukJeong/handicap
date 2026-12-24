//! 연결 방식(connection-mode) — 사용자(칸: 쿠키 통·vu_id·데이터 행·준비 상태)와
//! 연결(통로: HTTP 클라이언트)이 따로 움직인다.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use handicap_engine::{
    ConnectionMode, MetricFlush, RampDown, RunPlan, Scenario, SetCookie, SetupBundle, Stage,
    ThinkTime, run_scenario, run_scenario_open_loop, run_scenario_vu_curve,
};
use support::{ConnServer, LATE, Seen, spawn_conn_server};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn open_plan(target_rps: u32, max_in_flight: u32, secs: u64, mode: ConnectionMode) -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 0,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(secs),
        env: BTreeMap::new(),
        loop_breakdown_cap: 256,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: Some(target_rps),
        max_in_flight: Some(max_in_flight),
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: mode,
    }
}

fn http_step(id: u32, url: String) -> String {
    format!(
        "  - id: 01HX00000000000000000000{id:02}\n    name: s{id}\n    type: http\n    request:\n      method: GET\n      url: \"{url}\"\n"
    )
}

/// 본 스텝 `GET /x`(또는 `path`) 하나.
fn one_step(server: &ConnServer, path: &str) -> Arc<Scenario> {
    let yaml = format!(
        "version: 1\nname: one\nsteps:\n{}",
        http_step(10, format!("http://{}{path}", server.addr))
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

/// 시나리오 A: 준비 `GET /login/${vu_id}`, 본 `GET /m/${vu_id}`.
fn login_scenario(server: &ConnServer, cookie_jar: &str) -> Arc<Scenario> {
    let base = format!("http://{}", server.addr);
    let setup: String = http_step(11, format!("{base}/login/${{vu_id}}"))
        .lines()
        .map(|line| format!("  {line}\n"))
        .collect();
    let yaml = format!(
        "version: 1\nname: login\ncookie_jar: {cookie_jar}\nsetup:\n  steps:\n{setup}steps:\n{}",
        http_step(12, format!("{base}/m/${{vu_id}}"))
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

async fn run_open(scenario: Arc<Scenario>, plan: RunPlan) -> Vec<MetricFlush> {
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let run = tokio::spawn(run_scenario_open_loop(
        scenario,
        plan,
        tx,
        CancellationToken::new(),
    ));
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    run.await.unwrap().unwrap();
    flushes
}

// 초당 20번 · 3초 = 도착 60번, 칸 40개. 칸마다 연결이면 40개가 열린다.
// 20개가 되려면 도착 하나가 1초 넘게 걸려야 한다.
#[tokio::test(flavor = "multi_thread")]
async fn open_loop_reuses_connections_and_keeps_every_user() {
    // 지연 100ms — 도착이 겹쳐 서로 다른 사용자가 여러 통로를 동시에 쓴다.
    let server = spawn_conn_server(Duration::from_millis(100)).await;
    let plan = open_plan(20, 40, 3, ConnectionMode::Reuse);
    run_open(login_scenario(&server, "auto"), plan).await;

    assert!(server.conns() >= 2, "연결 {}개", server.conns());
    assert!(server.conns() < 20, "연결 {}개", server.conns());
    let seen = server.seen();
    let main: Vec<_> = seen.iter().filter(|s| s.path.starts_with("/m/")).collect();
    let users: BTreeSet<&str> = main.iter().map(|s| &s.path[3..]).collect();
    assert_eq!(users.len(), 40, "모든 칸이 쓰인다");
    let homes: Vec<_> = seen
        .iter()
        .filter(|s| s.path.starts_with("/home/"))
        .collect();
    assert_eq!(homes.len(), 40, "넘겨주기를 따라간다");
    let by_user = main
        .iter()
        .map(|s| (s, &s.path[3..]))
        .chain(homes.iter().map(|s| (s, &s.path[6..])));
    for (s, user) in by_user {
        let want = format!("s{user}-");
        assert!(
            s.sid.as_deref().is_some_and(|v| v.starts_with(&want)),
            "{s:?}"
        );
    }
    let logins = seen
        .iter()
        .filter(|s| s.path.starts_with("/login/"))
        .count();
    assert_eq!(logins, 40, "칸마다 준비 한 번");
}

// 칸이 다 차는 부하에서도 통로가 칸 수를 넘지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn lanes_never_exceed_max_in_flight() {
    let server = spawn_conn_server(Duration::from_millis(100)).await;
    let plan = open_plan(100, 5, 3, ConnectionMode::Reuse);
    run_open(one_step(&server, "/x"), plan).await;

    let requests = server.seen().len();
    assert!(requests >= 50, "요청 {requests}건");
    assert!(server.conns() <= 5, "연결 {}개", server.conns());
}

#[tokio::test(flavor = "multi_thread")]
async fn cookies_off_sends_none_on_shared_lanes() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let plan = open_plan(20, 10, 2, ConnectionMode::Reuse);
    run_open(login_scenario(&server, "off"), plan).await;

    let seen = server.seen();
    assert!(seen.iter().any(|s| s.path.starts_with("/m/")));
    assert!(seen.iter().all(|s| s.sid.is_none()), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn lane_recovers_after_a_timed_out_request() {
    let server = spawn_conn_server(Duration::ZERO).await;
    let mut plan = open_plan(2, 1, 4, ConnectionMode::Reuse);
    plan.http_timeout = Duration::from_secs(1);
    let flushes = run_open(one_step(&server, "/hang"), plan).await;

    let seen = server.seen();
    assert!(seen.len() >= 2, "시간 초과 뒤에도 요청이 나간다");
    assert_ne!(seen[0].conn, seen[1].conn);
    let total_errors: u64 = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .map(|w| w.error_count)
        .sum();
    assert_eq!(total_errors, 1, "첫 요청의 시간 초과뿐");
}

/// 고정 VU run의 계획.
fn closed_plan(vus: u32, secs: u64, mode: ConnectionMode) -> RunPlan {
    let mut plan = open_plan(1, 1, secs, mode);
    plan.vus = vus;
    plan.target_rps = None;
    plan.max_in_flight = None;
    plan
}

/// VU 곡선 계획. `(길이(초), 끝 VU 수)` 구간들이고 길이 0은 계단이다.
fn curve_plan(stages: &[(u32, u32)], mode: ConnectionMode) -> RunPlan {
    let secs = stages.iter().map(|(d, _)| u64::from(*d)).sum();
    let mut plan = closed_plan(0, secs, mode);
    plan.vu_stages = Some(
        stages
            .iter()
            .map(|&(duration_seconds, target)| Stage {
                target,
                duration_seconds,
            })
            .collect(),
    );
    plan
}

async fn run_vus(scenario: Arc<Scenario>, plan: RunPlan) {
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let cancel = CancellationToken::new();
    let run = if plan.vu_stages.is_some() {
        tokio::spawn(run_scenario_vu_curve(scenario, plan, tx, cancel))
    } else {
        tokio::spawn(run_scenario(scenario, plan, tx, cancel))
    };
    while rx.recv().await.is_some() {}
    run.await.unwrap().unwrap();
}

/// 서버가 연결 `conn`의 닫힘을 적을 때까지 기다린다.
async fn closed_at(server: &ConnServer, conn: u32) -> Instant {
    for _ in 0..200 {
        if let Some(at) = server.closed_at(conn) {
            return at;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("연결 {conn}이 닫히지 않았다");
}

fn count(seen: &[Seen], prefix: &str) -> usize {
    seen.iter().filter(|s| s.path.starts_with(prefix)).count()
}

/// `/m/<vu>`마다 그 VU의 로그인 쿠키가 실렸다.
fn assert_own_sid(seen: &[Seen]) {
    for s in seen.iter().filter(|s| s.path.starts_with("/m/")) {
        let want = format!("s{}-", &s.path[3..]);
        assert!(
            s.sid.as_deref().is_some_and(|v| v.starts_with(&want)),
            "{s:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_open_loop_opens_one_connection_per_iteration() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let yaml = format!(
        "version: 1\nname: two\nsteps:\n{}{}",
        http_step(13, format!("http://{}/a/${{vu_id}}", server.addr)),
        http_step(14, format!("http://{}/b/${{vu_id}}", server.addr)),
    );
    let scenario = Arc::new(serde_yaml::from_str(&yaml).unwrap());
    let plan = open_plan(20, 10, 2, ConnectionMode::PerIteration);
    run_open(scenario, plan).await;

    let seen = server.seen();
    let iterations = count(&seen, "/a/");
    assert!(iterations >= 30, "반복 {iterations}번");
    assert_eq!(server.conns(), iterations);
    let mut per_conn: BTreeMap<u32, u32> = BTreeMap::new();
    for s in &seen {
        *per_conn.entry(s.conn).or_default() += 1;
    }
    assert!(per_conn.values().all(|&n| n <= 2), "{per_conn:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_closed_loop_keeps_the_session() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let mut plan = closed_plan(2, 2, ConnectionMode::PerIteration);
    plan.think_time = Some(ThinkTime {
        min_ms: 200,
        max_ms: 200,
    });
    run_vus(login_scenario(&server, "auto"), plan).await;

    let seen = server.seen();
    let iterations = count(&seen, "/m/");
    assert!(iterations >= 6, "반복 {iterations}번");
    // 준비와 첫 본 반복이 한 연결이다.
    assert_eq!(server.conns(), iterations);
    assert_own_sid(&seen);
    assert_eq!(count(&seen, "/login/"), 2, "VU마다 로그인 한 번");
}

#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_closes_before_run_think() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let mut plan = closed_plan(1, 3, ConnectionMode::PerIteration);
    plan.think_time = Some(ThinkTime {
        min_ms: 1000,
        max_ms: 1000,
    });
    run_vus(one_step(&server, "/a/0"), plan).await;

    let first = server.seen().remove(0);
    let held = closed_at(&server, first.conn).await - first.at;
    assert!(held < Duration::from_millis(500), "연결을 {held:?} 쥐었다");
}

#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_vu_curve_keeps_session_across_park() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let mut scenario = (*login_scenario(&server, "auto")).clone();
    scenario.default_think_time = Some(ThinkTime {
        min_ms: 100,
        max_ms: 100,
    });
    // 1명 2초 → 0명 2초 → 1명 2초.
    let plan = curve_plan(
        &[(0, 1), (2, 1), (0, 0), (2, 0), (0, 1), (2, 1)],
        ConnectionMode::PerIteration,
    );
    run_vus(Arc::new(scenario), plan).await;

    let seen = server.seen();
    let mid_park = seen[0].at + Duration::from_secs(3);
    let quiet = Duration::from_millis(500);
    assert!(
        seen.iter()
            .all(|s| s.at < mid_park - quiet || s.at > mid_park + quiet),
        "쉬는 구간에는 요청이 없다"
    );
    assert!(seen.iter().any(|s| s.at > mid_park), "다시 켜진다");
    assert_eq!(count(&seen, "/login/"), 1);
    assert_own_sid(&seen);
    let sids: BTreeSet<_> = seen
        .iter()
        .filter(|s| s.path.starts_with("/m/"))
        .map(|s| s.sid.clone())
        .collect();
    assert_eq!(sids.len(), 1, "{sids:?}");
    assert_eq!(server.open_at(mid_park), 0);
}

// 준비 중에 물러난 VU도 쉬는 동안 연결을 쥐지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_vu_curve_closes_when_retired_during_setup() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let mut scenario = (*login_scenario(&server, "auto")).clone();
    // 준비 스텝 뒤 3초 쉬는 사이에 물러난다.
    scenario.default_think_time = Some(ThinkTime {
        min_ms: 3000,
        max_ms: 3000,
    });
    let mut plan = curve_plan(
        &[(0, 1), (1, 1), (0, 0), (3, 0)],
        ConnectionMode::PerIteration,
    );
    plan.ramp_down = RampDown::Immediate;
    run_vus(Arc::new(scenario), plan).await;

    let seen = server.seen();
    assert_eq!(count(&seen, "/m/"), 0, "준비를 마치지 못했다");
    let held = closed_at(&server, seen[0].conn).await - seen[0].at;
    assert!(held < Duration::from_millis(2500), "연결을 {held:?} 쥐었다");
}

#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_keeps_bundle_cookies() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let bundle = Arc::new(SetupBundle {
        values: Arc::new(BTreeMap::new()),
        cookies: vec![SetCookie {
            url: format!("http://{}/", server.addr),
            header: b"sid=bundle; Path=/".to_vec(),
        }],
    });

    let mut closed = closed_plan(1, 1, ConnectionMode::PerIteration);
    closed.setup_bundles = vec![bundle.clone()];
    run_vus(one_step(&server, "/closed"), closed).await;

    let mut open = open_plan(20, 2, 1, ConnectionMode::PerIteration);
    open.setup_bundles = vec![bundle];
    run_open(one_step(&server, "/open"), open).await;

    let seen = server.seen();
    assert!(count(&seen, "/closed") >= 2);
    assert!(count(&seen, "/open") >= 2);
    assert!(
        seen.iter().all(|s| s.sid.as_deref() == Some("bundle")),
        "{seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn reuse_keeps_one_connection_per_vu() {
    let fixed = closed_plan(3, 1, ConnectionMode::Reuse);
    let curve = curve_plan(&[(0, 3), (1, 3)], ConnectionMode::Reuse);
    for plan in [fixed, curve] {
        let server = spawn_conn_server(Duration::from_millis(5)).await;
        run_vus(one_step(&server, "/x"), plan).await;
        assert_eq!(server.conns(), 3);
    }
}

// 도착률에서는 칸이 곧 사용자다 — 반복마다 새 연결이어도 준비에서 받은 세션이 다음 반복에 실린다.
#[tokio::test(flavor = "multi_thread")]
async fn per_iteration_open_loop_keeps_the_session_across_iterations() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    // 초당 20번 · 2초 = 도착 40번, 칸 5개.
    let plan = open_plan(20, 5, 2, ConnectionMode::PerIteration);
    run_open(login_scenario(&server, "auto"), plan).await;

    let seen = server.seen();
    let mut sids: BTreeMap<&str, Vec<Option<&str>>> = BTreeMap::new();
    for s in seen.iter().filter(|s| s.path.starts_with("/m/")) {
        sids.entry(&s.path[3..]).or_default().push(s.sid.as_deref());
    }
    assert_eq!(sids.len(), 5, "{sids:?}");
    for (user, sids) in &sids {
        assert!(sids.len() >= 2, "칸 {user}: 반복 {}번", sids.len());
        let want = format!("s{user}-");
        assert!(
            sids[0].is_some_and(|v| v.starts_with(&want)),
            "칸 {user}: {sids:?}"
        );
        assert!(sids.iter().all(|v| *v == sids[0]), "칸 {user}: {sids:?}");
    }
    assert_eq!(count(&seen, "/login/"), 5, "칸마다 로그인 한 번");
}

/// `GET /late/${vu_id}`(`parallel`이면 두 갈래에서 하나씩)를 초당 2번 · 4초, 칸 3개로 이어 쓰기 run한 요청들.
async fn run_late(parallel: bool, http_timeout: Duration) -> Vec<Seen> {
    let server = spawn_conn_server(Duration::ZERO).await;
    let url = format!("http://{}/late/${{vu_id}}", server.addr);
    let steps = if parallel {
        let branch = |name: &str, id: u32| {
            let step: String = http_step(id, url.clone())
                .lines()
                .map(|line| format!("        {line}\n"))
                .collect();
            format!("      - name: {name}\n        steps:\n{step}")
        };
        format!(
            "  - id: 01HX0000000000000000000020\n    name: fan\n    type: parallel\n    branches:\n{}{}",
            branch("a", 21),
            branch("b", 22)
        )
    } else {
        http_step(20, url)
    };
    let yaml = format!("version: 1\nname: late\nsteps:\n{steps}");
    let mut plan = open_plan(2, 3, 4, ConnectionMode::Reuse);
    plan.http_timeout = http_timeout;
    run_open(Arc::new(serde_yaml::from_str(&yaml).unwrap()), plan).await;
    server.seen()
}

/// 시간 초과 뒤에 온 응답의 쿠키는 어느 사용자에게도 남지 않는다. 시간 안에 오면 그 사용자에게만 남는다.
async fn assert_late_cookie_stays_out(parallel: bool) {
    let timeout = Duration::from_millis(300);
    let (cut, kept) = tokio::join!(
        run_late(parallel, timeout),
        run_late(parallel, Duration::from_secs(30))
    );

    let users: BTreeSet<&str> = cut.iter().map(|s| s.path.as_str()).collect();
    assert!(users.len() >= 2, "{cut:?}");
    let answered_during_next = cut.iter().any(|a| {
        cut.iter().any(|b| {
            let answer = a.at + LATE;
            a.path != b.path && b.at < answer && answer < b.at + timeout
        })
    });
    assert!(answered_during_next, "{cut:?}");
    let last = cut.last().unwrap();
    assert!(
        cut.iter()
            .any(|s| s.path == last.path && s.at + LATE < last.at),
        "늦은 응답 뒤에 같은 사용자가 다시 보낸다: {cut:?}"
    );
    assert!(cut.iter().all(|s| s.sid.is_none()), "{cut:?}");

    let users: BTreeSet<&str> = kept.iter().map(|s| s.path.as_str()).collect();
    assert!(users.len() >= 2, "{kept:?}");
    assert!(kept.iter().any(|s| s.sid.is_some()), "{kept:?}");
    for s in &kept {
        let own = format!("late-{}", &s.path["/late/".len()..]);
        assert!(s.sid.as_ref().is_none_or(|sid| *sid == own), "{s:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn late_response_cookie_never_reaches_the_next_user() {
    assert_late_cookie_stays_out(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn late_response_cookie_never_reaches_the_next_user_from_parallel() {
    assert_late_cookie_stays_out(true).await;
}
