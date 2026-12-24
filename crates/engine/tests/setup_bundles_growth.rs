//! 벌을 쓰는 open-loop run의 메모리가 누적 반복 수에 비례해 늘지 않는다(§B112와 같은 일이
//! 이 길에 없는지). `open_loop_memory.rs`와 같은 방법 — 세는 할당기라 테스트는 하나뿐이다.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::Duration;

use handicap_engine::{
    MetricFlush, RampDown, RunPlan, Scenario, SetCookie, SetupBundle, run_scenario_open_loop,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

struct Counting;

static LIVE_BYTES: AtomicIsize = AtomicIsize::new(0);

// SAFETY: 모든 호출을 `System`에 그대로 넘기고, 살아 있는 바이트 수만 따로 센다.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            LIVE_BYTES.fetch_add(layout.size() as isize, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE_BYTES.fetch_sub(layout.size() as isize, Ordering::Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            LIVE_BYTES.fetch_add(
                new_size as isize - layout.size() as isize,
                Ordering::Relaxed,
            );
        }
        p
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

static SERVED: AtomicU64 = AtomicU64::new(0);

async fn spawn_responder() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let mut tail = [0u8; 4];
                loop {
                    let n = match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    let mut responses = 0;
                    for &b in &buf[..n] {
                        tail = [tail[1], tail[2], tail[3], b];
                        if &tail == b"\r\n\r\n" {
                            responses += 1;
                        }
                    }
                    for _ in 0..responses {
                        if sock
                            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
                            .await
                            .is_err()
                        {
                            return;
                        }
                        SERVED.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    addr
}

async fn wait_served(
    target: u64,
    run: &tokio::task::JoinHandle<handicap_engine::Result<()>>,
) -> bool {
    while SERVED.load(Ordering::Relaxed) < target {
        if run.is_finished() {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    true
}

const EARLY_SERVED: u64 = 2_000;
const WINDOW_SERVED: u64 = 20_000;
/// `open_loop_memory.rs`와 같은 상한(집계 창 계단 흔들림 포함).
const GROWTH_LIMIT_BYTES_PER_ARRIVAL: isize = 60;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bundle_run_memory_does_not_grow_with_arrivals() {
    let addr = spawn_responder().await;
    let yaml = format!(
        "version: 1\nname: mem\nsteps:\n  - id: 01HX0000000000000000000010\n    name: get\n    type: http\n    request:\n      method: GET\n      url: http://{addr}/\n      headers: {{ Authorization: \"Bearer {{{{token}}}}\" }}\n"
    );
    let scenario = Arc::new(Scenario::from_yaml(&yaml).unwrap());
    let bundles: Vec<Arc<SetupBundle>> = (0..4)
        .map(|i| {
            Arc::new(SetupBundle {
                values: Arc::new(BTreeMap::from([("token".to_string(), format!("t{i}"))])),
                cookies: vec![SetCookie {
                    url: format!("http://{addr}/"),
                    header: format!("sid=c{i}; Path=/").into_bytes(),
                }],
            })
        })
        .collect();
    let plan = RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 0,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(20),
        env: BTreeMap::new(),
        loop_breakdown_cap: 256,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: Some(4000),
        max_in_flight: Some(32),
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: bundles,
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    };
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(32);
    let cancel = CancellationToken::new();
    let h = tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel.clone()));
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let reached_early = wait_served(EARLY_SERVED, &h).await;
    let early_bytes = LIVE_BYTES.load(Ordering::Relaxed);
    let early_served = SERVED.load(Ordering::Relaxed);
    let reached_late = reached_early && wait_served(early_served + WINDOW_SERVED, &h).await;
    let late_bytes = LIVE_BYTES.load(Ordering::Relaxed);
    let late_served = SERVED.load(Ordering::Relaxed);

    cancel.cancel();
    match h.await.unwrap() {
        Ok(()) | Err(handicap_engine::EngineError::Aborted) => {}
        Err(e) => panic!("run failed: {e:?}"),
    }
    drain.await.unwrap();

    assert!(
        reached_late,
        "20초 안에 {}회를 못 채워 판정할 수 없다: served={late_served}",
        EARLY_SERVED + WINDOW_SERVED
    );
    let arrivals = (late_served - early_served) as isize;
    let grown = late_bytes - early_bytes;
    let per_arrival = grown / arrivals;
    eprintln!("grown={grown} arrivals={arrivals} per_arrival={per_arrival}");
    assert!(
        per_arrival < GROWTH_LIMIT_BYTES_PER_ARRIVAL,
        "반복 {arrivals}회 사이 살아 있는 메모리가 {grown}바이트(반복당 {per_arrival}바이트) 늘었다"
    );
}
