//! 도착률(open-loop) run의 메모리가 누적 반복 수에 비례해 늘지 않는지 본다.
//!
//! 이 파일은 통합 테스트라 자기만의 바이너리로 빌드된다 — 전역 할당기를 여기서 바꿔도
//! 다른 테스트에 영향이 없다. 살아 있는 바이트 수(할당 − 해제)를 run 중 두 시점에 읽어 비교한다.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::Duration;

use handicap_engine::{MetricFlush, RampDown, RunPlan, Scenario, run_scenario_open_loop};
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

/// 응답기가 지금까지 답한 요청 수 — 두 시점 사이에 돈 반복 수를 세는 데 쓴다.
static SERVED: AtomicU64 = AtomicU64::new(0);

/// keep-alive로 `ok`만 돌려주는 응답기. 받은 요청을 기억하지 않는다(wiremock은 요청을 쌓아
/// 두어 메모리 비교를 흐린다).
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
                    // 요청은 본문 없는 GET 하나씩 — 빈 줄(`\r\n\r\n`)마다 응답 하나.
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

fn plan(target_rps: u32, max_in_flight: u32, secs: u64) -> RunPlan {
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
        connection_mode: Default::default(),
    }
}

fn scenario(url: &str) -> Arc<Scenario> {
    let yaml = format!(
        "version: 1\nname: mem\nsteps:\n  - id: 01HX0000000000000000000010\n    name: get\n    type: http\n    request:\n      method: GET\n      url: {url}\n"
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

/// 응답기가 `target`번 답할 때까지 기다린다. run이 먼저 끝나면 `false`.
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

/// 첫 시점: 이만큼 답한 뒤(슬롯 풀 만들기·첫 연결이 끝난 뒤)에 잰다.
const EARLY_SERVED: u64 = 2_000;
/// 둘째 시점: 첫 시점에서 이만큼 더 답한 뒤에 잰다.
const WINDOW_SERVED: u64 = 20_000;
/// 두 시점 사이, 반복 한 번당 살아 있는 바이트 증가 상한.
///
/// 측정에는 계단 모양 흔들림이 있다: 초별 집계 창 하나가 278,528바이트(분포 둘 × 139,264)이고
/// 0.5초마다 비워지므로, 두 시점에 살아 있는 창 수가 하나 다르면 278,528 ÷ 20,000 = 13.9바이트만큼
/// 값이 움직인다. 상한 60은 그 계단 넷을 넘는 값이다.
/// 실측(디버그 빌드, 맥, 5회): 고치기 전 반복당 184 · 184 · 179 · 186 · 183바이트,
/// 고친 뒤 -10 · -13 · 0 · -4 · 0바이트.
const GROWTH_LIMIT_BYTES_PER_ARRIVAL: isize = 60;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn open_loop_memory_does_not_grow_with_arrivals() {
    let addr = spawn_responder().await;
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(32);
    let cancel = CancellationToken::new();
    // 초당 4,000 × 20초 = 80,000 반복까지. 슬롯 32개. 필요한 22,000회는 5.5초면 차고,
    // 느린 머신은 20초 안에만 채우면 된다(채우는 대로 run을 끝낸다).
    let h = tokio::spawn(run_scenario_open_loop(
        scenario(&format!("http://{addr}/")),
        plan(4000, 32, 20),
        tx,
        cancel.clone(),
    ));
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let reached_early = wait_served(EARLY_SERVED, &h).await;
    let early_bytes = LIVE_BYTES.load(Ordering::Relaxed);
    let early_served = SERVED.load(Ordering::Relaxed);
    let reached_late = reached_early && wait_served(early_served + WINDOW_SERVED, &h).await;
    let late_bytes = LIVE_BYTES.load(Ordering::Relaxed);
    let late_served = SERVED.load(Ordering::Relaxed);

    cancel.cancel();
    // 취소로 끝낸 run은 `Aborted`를 돌려준다 — 그 밖의 오류만 실패로 본다.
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
    // 끝난 반복이 메모리에 남으면 반복당 일정한 양이 는다.
    assert!(
        per_arrival < GROWTH_LIMIT_BYTES_PER_ARRIVAL,
        "반복 {arrivals}회 사이 살아 있는 메모리가 {grown}바이트(반복당 {per_arrival}바이트) 늘었다"
    );
}
