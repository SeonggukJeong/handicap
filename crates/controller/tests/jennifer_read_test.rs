use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::{app, store};
use serde_json::Value;
use tower::ServiceExt;

fn make_app(db: store::Db) -> axum::Router {
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db: db.clone(),
        coord,
        dispatcher: Arc::new(NoopDispatcher),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

async fn send_raw(
    app: &axum::Router,
    m: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let builder = Request::builder().method(m).uri(uri);
    let req = match body {
        Some(b) => builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn send(
    app: &axum::Router,
    m: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (s, t) = send_raw(app, m, uri, body).await;
    (s, serde_json::from_str(&t).unwrap_or(Value::Null))
}

#[tokio::test]
async fn unknown_run_is_404() {
    let app = make_app(store::connect("sqlite::memory:").await.unwrap());
    let (s, _) = send(&app, Method::GET, "/api/runs/nope/jennifer", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

use std::time::Duration;

use handicap_controller::jennifer::NOTE_NO_CONNECTION;
use handicap_controller::jennifer::client::gzip;
use handicap_controller::store::jennifer::{self as js, SampleInsert};
use handicap_controller::store::runs::{self, RunStatus};
use handicap_controller::store::{open_loop, scenarios};
use serde_json::json;

const SCENARIO_YAML: &str = "version: 1\nname: jennifer-read-fixture\nsteps: []\n";
const T0: i64 = 1_000_000;

async fn make_run(db: &store::Db, profile: Value) -> String {
    let scenario: handicap_engine::Scenario = serde_yaml::from_str(SCENARIO_YAML).unwrap();
    let sc = scenarios::insert(db, &scenario, SCENARIO_YAML)
        .await
        .unwrap();
    let mut p = json!({"vus": 1, "duration_seconds": 20});
    p.as_object_mut()
        .unwrap()
        .extend(profile.as_object().unwrap().clone());
    let profile: runs::Profile = serde_json::from_value(p).unwrap();
    runs::insert(db, &sc.id, SCENARIO_YAML, &profile, &json!({}), None)
        .await
        .unwrap()
        .id
}

async fn finish_run_row(db: &store::Db, id: &str, started: i64, ended: i64) {
    runs::set_status(db, id, RunStatus::Completed, Some(started), Some(ended))
        .await
        .unwrap();
}

fn snapshot_json(workers_local: bool) -> String {
    json!({
        "connection_id": 1,
        "connection_name": "Jennifer",
        "poll_seconds": 5,
        "node_cores": 8,
        "mode": "selected",
        "domain_ids": [10000],
        "baselines": {"10000": {"mem_request_mb": 2048}},
        "workers_local": workers_local,
    })
    .to_string()
}

fn pod_body(name: &str, tps: f64) -> Vec<u8> {
    gzip(format!(r#"{{"result":[{{"instanceName":"{name}","tps":{tps}}}]}}"#).as_bytes())
}

async fn sample(
    db: &store::Db,
    run: &str,
    seq: i64,
    (sent, recv): (i64, i64),
    body: Option<&[u8]>,
) {
    js::insert_sample(
        db,
        &SampleInsert {
            run_id: run,
            connection_id: 1,
            domain_id: 10000,
            seq,
            sent_ms: sent,
            recv_ms: recv,
            ok: body.is_some(),
            error_kind: if body.is_some() {
                None
            } else {
                Some("timeout")
            },
            http_status: None,
            body_gz: body,
        },
    )
    .await
    .unwrap();
}

async fn get_json(app: &axum::Router, run: &str) -> (StatusCode, Value, String) {
    let (s, t) = tokio::time::timeout(
        Duration::from_secs(10),
        send_raw(app, Method::GET, &format!("/api/runs/{run}/jennifer"), None),
    )
    .await
    .expect("응답이 제때 돌아와야 한다");
    (s, serde_json::from_str(&t).unwrap_or(Value::Null), t)
}

async fn started_run(db: &store::Db, ended: Option<i64>, local: bool) -> String {
    let id = make_run(db, json!({})).await;
    if let Some(e) = ended {
        finish_run_row(db, &id, T0, e).await;
    }
    js::insert_run(db, &id, Some(&snapshot_json(local)), T0, ended, None)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn no_record_is_404() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    let app = make_app(db);
    let (s, _, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn corrupt_domains_json_gives_null_names() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), true).await;
    js::set_domains(&db, &id, "not json").await.unwrap();
    sample(
        &db,
        &id,
        0,
        (T0 + 1000, T0 + 2000),
        Some(&pod_body("a", 1.0)),
    )
    .await;
    let app = make_app(db);
    let (s, v, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["domains"][0]["name"].is_null());
}

#[tokio::test]
async fn domain_without_name_is_null() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), true).await;
    sample(
        &db,
        &id,
        0,
        (T0 + 1000, T0 + 2000),
        Some(&pod_body("a", 1.0)),
    )
    .await;
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert!(v["domains"][0].as_object().unwrap().contains_key("name"));
    assert!(v["domains"][0]["name"].is_null());
}

#[tokio::test]
async fn uncollected_run_exact_shape() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    js::insert_run(&db, &id, None, T0, Some(T0), Some(NOTE_NO_CONNECTION))
        .await
        .unwrap();
    let app = make_app(db);
    let (s, v, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        v,
        json!({
            "collecting": false,
            "note": NOTE_NO_CONNECTION,
            "snapshot": null,
            "timing": null,
            "t0_ms": null,
            "end_ms": null,
            "load": null,
            "stair_bounds_ms": [],
            "clock_note": false,
            "domains": [],
        })
    );
    assert_eq!(v.as_object().unwrap().len(), 10);
}

#[tokio::test]
async fn never_started_run() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    js::insert_run(&db, &id, Some(&snapshot_json(true)), T0, None, None)
        .await
        .unwrap();
    let app = make_app(db);
    let (s, v, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["t0_ms"].is_null());
    assert!(v["end_ms"].is_null());
    assert!(v["load"].is_null());
    assert_eq!(
        v["timing"],
        json!({"polls": 0, "failed": 0, "skipped": 0, "elapsed_ms": null})
    );
    assert_eq!(v["domains"], json!([]));
    assert_eq!(v["stair_bounds_ms"], json!([]));
}

#[tokio::test]
async fn normal_run_series() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, None, true).await;
    finish_run_row(&db, &id, T0, T0 + 20_000).await;
    js::set_domains(&db, &id, r#"[{"domain_id":10000,"name":"로그인"}]"#)
        .await
        .unwrap();
    sample(
        &db,
        &id,
        0,
        (T0 + 1000, T0 + 2100),
        Some(&pod_body("auth-api-a", 0.2)),
    )
    .await;
    sample(&db, &id, 1, (T0 + 6000, T0 + 7103), None).await;
    sample(
        &db,
        &id,
        2,
        (T0 + 11000, T0 + 12500),
        Some(&pod_body("auth-api-a", 0.4)),
    )
    .await;
    js::finish_run(&db, &id, T0 + 20_000).await.unwrap();
    for (ts, n) in [(1000_i64, 120_i64), (1001, 131)] {
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,worker_id,count,error_count,hdr_histogram,status_counts) \
             VALUES(?,?,?,?,?,?,?,?)",
        )
        .bind(&id)
        .bind(ts)
        .bind("s")
        .bind("w")
        .bind(n)
        .bind(0_i64)
        .bind(Vec::<u8>::new())
        .bind("{}")
        .execute(&db)
        .await
        .unwrap();
    }
    let app = make_app(db);
    let (s, v, text) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["t0_ms"], json!(T0));
    assert_eq!(v["end_ms"], json!(20_000));
    assert_eq!(v["load"], json!({"t_ms": [0, 1000], "rps": [120, 131]}));
    assert_eq!(v["collecting"], json!(false));
    assert_eq!(v["clock_note"], json!(false));
    assert_eq!(v["snapshot"]["workers_local"], json!(true));
    assert!(v["snapshot"].get("domain_ids").is_none());
    let d = &v["domains"][0];
    assert_eq!(d["connection_id"], json!(1));
    assert_eq!(d["domain_id"], json!(10000));
    assert_eq!(d["name"], json!("로그인"));
    assert_eq!(d["t_ms"], json!([2100, 7103, 12500]));
    assert_eq!(d["ok"], json!([true, false, true]));
    assert!(d.as_object().unwrap().contains_key("lag_seconds"));
    assert!(d["lag_seconds"].is_null());
    assert_eq!(d["pod_count"], json!(1));
    assert_eq!(d["metrics"]["tps"]["sum"], json!([0.2, null, 0.4]));
    assert_eq!(
        d["metrics"]["proc_cpu"],
        json!({"mean": [null, null, null], "lo": [null, null, null], "hi": [null, null, null]})
    );
    assert!(d.get("pods").is_none());
    assert_eq!(
        v["timing"],
        json!({"polls": 3, "failed": 1, "skipped": 0,
               "elapsed_ms": {"min": 1100, "median": 1100, "max": 1500}})
    );
    for banned in ["token", "base_url", "http://", "auth-api-a"] {
        assert!(!text.contains(banned), "응답에 {banned}가 있다");
    }
}

#[tokio::test]
async fn clock_note_when_workers_not_local() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), false).await;
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["clock_note"], json!(true));
}

async fn note_with_workers(local: bool, applied: &[Option<i64>]) -> Value {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), local).await;
    for (i, a) in applied.iter().enumerate() {
        store::worker_health::insert_run_member(&db, &id, &format!("w{i}"), true, false, *a)
            .await
            .unwrap();
    }
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    v["clock_note"].clone()
}

#[tokio::test]
async fn clock_note_all_corrected_is_false() {
    assert_eq!(
        note_with_workers(false, &[Some(120), Some(-40)]).await,
        json!(false)
    );
}

#[tokio::test]
async fn clock_note_one_uncorrected_is_true() {
    assert_eq!(
        note_with_workers(false, &[Some(120), None]).await,
        json!(true)
    );
}

#[tokio::test]
async fn clock_note_no_rows_is_true() {
    assert_eq!(note_with_workers(false, &[]).await, json!(true));
}

#[tokio::test]
async fn clock_note_workers_local_is_false() {
    assert_eq!(note_with_workers(true, &[None]).await, json!(false));
}

#[tokio::test]
async fn open_run_end_ms_follows_latest_sample() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    runs::set_status(&db, &id, RunStatus::Running, Some(T0), None)
        .await
        .unwrap();
    js::insert_run(&db, &id, Some(&snapshot_json(true)), T0, None, None)
        .await
        .unwrap();
    sample(
        &db,
        &id,
        0,
        (T0 + 1000, T0 + 2000),
        Some(&pod_body("a", 1.0)),
    )
    .await;
    sample(
        &db,
        &id,
        1,
        (T0 + 6000, T0 + 7000),
        Some(&pod_body("a", 1.0)),
    )
    .await;
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["end_ms"], json!(7000));
    assert_eq!(v["collecting"], json!(true));
}

#[tokio::test]
async fn many_rows_stream_through() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 200_000), true).await;
    for i in 0..40_i64 {
        sample(
            &db,
            &id,
            i,
            (T0 + i * 5000, T0 + i * 5000 + 100),
            Some(&pod_body("p", i as f64)),
        )
        .await;
    }
    let app = make_app(db);
    let (s, v, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    let d = &v["domains"][0];
    assert_eq!(d["t_ms"].as_array().unwrap().len(), 40);
    let sums = d["metrics"]["tps"]["sum"].as_array().unwrap();
    for (i, x) in sums.iter().enumerate() {
        assert_eq!(x.as_f64(), Some(i as f64));
    }
}

#[tokio::test]
async fn unreadable_row_is_500() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 200_000), true).await;
    for i in 0..20_i64 {
        sample(
            &db,
            &id,
            i,
            (T0 + i * 5000, T0 + i * 5000 + 100),
            Some(&pod_body("p", 1.0)),
        )
        .await;
    }
    sqlx::query("UPDATE run_jennifer_samples SET sent_ms = 'x' WHERE run_id = ? AND seq = 3")
        .bind(&id)
        .execute(&db)
        .await
        .unwrap();
    let app = make_app(db);
    let (s, _, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn corrupt_row_is_failed_slot() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), true).await;
    sample(
        &db,
        &id,
        0,
        (T0 + 1000, T0 + 2000),
        Some(&pod_body("a", 0.5)),
    )
    .await;
    sample(&db, &id, 1, (T0 + 6000, T0 + 11_000), Some(b"junk")).await;
    sample(
        &db,
        &id,
        2,
        (T0 + 11000, T0 + 12000),
        Some(&pod_body("a", 0.7)),
    )
    .await;
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    let d = &v["domains"][0];
    assert_eq!(d["ok"], json!([true, false, true]));
    assert_eq!(d["metrics"]["tps"]["sum"], json!([0.5, null, 0.7]));
    assert_eq!(v["timing"]["failed"], json!(1));
    assert_eq!(v["timing"]["polls"], json!(3));
    assert_eq!(
        v["timing"]["elapsed_ms"],
        json!({"min": 1000, "median": 1000, "max": 1000})
    );
}

#[tokio::test]
async fn finished_run_past_grace_is_not_collecting() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    finish_run_row(&db, &id, T0, store::now_ms() - 60_000).await;
    js::insert_run(&db, &id, Some(&snapshot_json(true)), T0, None, None)
        .await
        .unwrap();
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["collecting"], json!(false));
}

#[tokio::test]
async fn timing_skipped_comes_from_record() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 20_000), true).await;
    js::add_skipped(&db, &id, 2).await.unwrap();
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["timing"]["skipped"], json!(2));
}

#[tokio::test]
async fn stair_bounds() {
    let stair = json!({"stair": {"targets": [100, 200, 300], "hold_seconds": 60, "ramp_seconds": 5, "discard_seconds": 10}});
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, stair).await;
    finish_run_row(&db, &id, T0, T0 + 200_000).await;
    js::insert_run(
        &db,
        &id,
        Some(&snapshot_json(true)),
        T0,
        Some(T0 + 200_000),
        None,
    )
    .await
    .unwrap();
    let app = make_app(db.clone());
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["stair_bounds_ms"], json!([]));
    open_loop::insert_worker_start(&db, &id, "w0", T0 + 500)
        .await
        .unwrap();
    open_loop::insert_worker_start(&db, &id, "w1", T0 + 800)
        .await
        .unwrap();
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["stair_bounds_ms"], json!([500, 65_500, 130_500]));

    let db2 = store::connect("sqlite::memory:").await.unwrap();
    let id2 = started_run(&db2, Some(T0 + 20_000), true).await;
    open_loop::insert_worker_start(&db2, &id2, "w0", T0 + 500)
        .await
        .unwrap();
    let app2 = make_app(db2);
    let (_, v, _) = get_json(&app2, &id2).await;
    assert_eq!(v["stair_bounds_ms"], json!([]));
}

/// 초 `s`(run 시작 기준)의 요청 수: 0–39초 10, 40–79초 40, 80–119초 20, 그 밖 0.
fn step_count(s: i64) -> i64 {
    match s {
        0..=39 => 10,
        40..=79 => 40,
        80..=119 => 20,
        _ => 0,
    }
}

/// 초 `s − 4 … s`의 요청 수 합 ÷ 5.
fn five_second_avg(s: i64) -> f64 {
    (s - 4..=s).map(step_count).sum::<i64>() as f64 / 5.0
}

fn pearson(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    (va > 0.0 && vb > 0.0).then(|| cov / (va * vb).sqrt())
}

#[tokio::test]
async fn lag_through_api() {
    use handicap_controller::jennifer::read::{LAG_MAX_SECONDS, lag_seconds};
    const LAG: i64 = 7;
    let times: Vec<i64> = (0..22).map(|i| 10 + 5 * i).collect();
    assert_eq!((times[0], times[21]), (10, 115));
    let tps: Vec<f64> = times.iter().map(|&t| five_second_avg(t - LAG)).collect();

    // 같은 입력에서 순수 함수가 7을 고르고, 7의 상관이 다른 모든 L보다 크다.
    let load: Vec<(i64, i64)> = (0..120).map(|s| (s, step_count(s))).collect();
    let jen: Vec<(i64, f64)> = times.iter().copied().zip(tps.iter().copied()).collect();
    assert_eq!(lag_seconds(&load, &jen), Some(7));
    let r_at = |l: i64| {
        let h: Vec<f64> = times.iter().map(|&t| five_second_avg(t - l)).collect();
        pearson(&tps, &h)
    };
    let best = r_at(LAG).unwrap();
    for l in (0..=i64::from(LAG_MAX_SECONDS)).filter(|&l| l != LAG) {
        if let Some(r) = r_at(l) {
            assert!(r < best, "L = {l}: {r} ≥ {best}");
        }
    }

    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = started_run(&db, Some(T0 + 120_000), true).await;
    for (seq, (&t, &v)) in times.iter().zip(&tps).enumerate() {
        let recv = T0 + t * 1000;
        sample(
            &db,
            &id,
            seq as i64,
            (recv - 100, recv),
            Some(&pod_body("auth-api-a", v)),
        )
        .await;
    }
    for s in 0..120_i64 {
        sqlx::query(
            "INSERT INTO run_metrics(run_id,ts_second,step_id,worker_id,count,error_count,hdr_histogram,status_counts) \
             VALUES(?,?,?,?,?,?,?,?)",
        )
        .bind(&id)
        .bind(T0 / 1000 + s)
        .bind("s")
        .bind("w")
        .bind(step_count(s))
        .bind(0_i64)
        .bind(Vec::<u8>::new())
        .bind("{}")
        .execute(&db)
        .await
        .unwrap();
    }
    let app = make_app(db);
    let (s, v, _) = get_json(&app, &id).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["load"]["rps"].as_array().unwrap().len(), 120);
    assert_eq!(v["domains"][0]["ok"].as_array().unwrap().len(), 22);
    assert_eq!(v["domains"][0]["lag_seconds"], json!(7));
}

#[tokio::test]
async fn collecting_true_while_run_running() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db, json!({})).await;
    runs::set_status(&db, &id, RunStatus::Running, Some(T0), None)
        .await
        .unwrap();
    js::insert_run(&db, &id, Some(&snapshot_json(true)), T0, None, None)
        .await
        .unwrap();
    let app = make_app(db);
    let (_, v, _) = get_json(&app, &id).await;
    assert_eq!(v["collecting"], json!(true));
}
