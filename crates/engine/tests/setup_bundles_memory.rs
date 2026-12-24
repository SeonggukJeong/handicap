//! 벌 값(1 MiB)이 나가 있는 도착마다 복사되지 않는다 — 살아 있는 바이트로 본다.
//!
//! 세는 할당기는 프로세스 전체를 재므로 이 파일에는 테스트가 하나뿐이다.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::Duration;

use handicap_engine::{
    MetricFlush, RampDown, RunPlan, Scenario, SetupBundle, run_scenario_open_loop,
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

/// 응답기가 받은 요청 수(응답은 3초 뒤에 한다).
static ARRIVED: AtomicU64 = AtomicU64::new(0);

async fn spawn_slow_responder() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let mut seen = Vec::new();
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => seen.extend_from_slice(&buf[..n]),
                    }
                }
                ARRIVED.fetch_add(1, Ordering::Relaxed);
                tokio::time::sleep(Duration::from_secs(3)).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
                    .await;
            });
        }
    });
    addr
}

const SLOTS: u32 = 300;
const VALUE_BYTES: usize = 1 << 20;
/// 복사하면 300 × 1 MiB = 300 MiB. 슬롯마다 클라이언트·연결·집계 창 같은 값 밖의 몫이 든다.
const LIMIT_BYTES: isize = 64 << 20;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn in_flight_iterations_do_not_copy_bundle_values() {
    let addr = spawn_slow_responder().await;
    let yaml = format!(
        "version: 1\nname: mem\nsteps:\n  - id: 01HX0000000000000000000010\n    name: get\n    type: http\n    request:\n      method: GET\n      url: http://{addr}/\n"
    );
    let scenario = Arc::new(Scenario::from_yaml(&yaml).unwrap());
    let bundle = Arc::new(SetupBundle {
        values: Arc::new(BTreeMap::from([(
            "big".to_string(),
            "x".repeat(VALUE_BYTES),
        )])),
        cookies: vec![],
    });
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
        target_rps: Some(1000),
        max_in_flight: Some(SLOTS),
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: vec![bundle.clone()],
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    };
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(32);
    let cancel = CancellationToken::new();
    let before = LIVE_BYTES.load(Ordering::Relaxed);
    let h = tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel.clone()));
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let started = std::time::Instant::now();
    while ARRIVED.load(Ordering::Relaxed) < u64::from(SLOTS) {
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "300개가 나가지 않았다: {}",
            ARRIVED.load(Ordering::Relaxed)
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // 300개 모두 응답 대기 중(3초) — 이때 살아 있는 바이트를 잰다.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let during = LIVE_BYTES.load(Ordering::Relaxed);
    cancel.cancel();
    let _ = h.await.unwrap();
    drain.await.unwrap();
    drop(bundle);

    let grown = during - before;
    eprintln!("grown={grown} limit={LIMIT_BYTES}");
    assert!(
        grown < LIMIT_BYTES,
        "나가 있는 {SLOTS}개 동안 살아 있는 바이트가 {grown} 늘었다"
    );
}
