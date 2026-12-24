//! 나가 있는 반복과 병렬 분기가 준비 값을 저마다 복사해 들지 않는지 본다(setup-share D14).
//!
//! 이 파일은 통합 테스트라 자기만의 바이너리로 빌드된다 — 전역 할당기를 여기서 바꿔도
//! 다른 테스트에 영향이 없다. 전역 할당기가 세는 값을 나누지 않도록 테스트는 하나만 둔다.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::time::Duration;

use handicap_engine::{MetricFlush, RampDown, RunPlan, Scenario, run_scenario_open_loop};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

struct Counting;

static LIVE_BYTES: AtomicIsize = AtomicIsize::new(0);
static PEAK_BYTES: AtomicIsize = AtomicIsize::new(0);

fn add_live(n: isize) {
    let now = LIVE_BYTES.fetch_add(n, Ordering::Relaxed) + n;
    PEAK_BYTES.fetch_max(now, Ordering::Relaxed);
}

// SAFETY: 모든 호출을 `System`에 그대로 넘기고, 살아 있는 바이트 수와 그 최댓값만 따로 센다.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add_live(layout.size() as isize);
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
            add_live(new_size as isize - layout.size() as isize);
        }
        p
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const SLOTS: usize = 4;
const BRANCHES: usize = 8;
const VALUE_BYTES: usize = 4 << 20;
const LIMIT_BYTES: isize = 64 << 20;

/// 지금 응답을 기다리는 본 요청 수.
static MAIN_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// `/setup`에는 4 MiB 값을 바로, 그 밖의 주소에는 1초 뒤 `ok`를 돌려준다. 요청은 본문 없는 GET뿐이다.
async fn serve(mut sock: TcpStream, setup_response: Arc<Vec<u8>>) {
    let mut head = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        let n = match sock.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        head.extend_from_slice(&buf[..n]);
        if !head.ends_with(b"\r\n\r\n") {
            continue;
        }
        let sent = if head.starts_with(b"GET /setup ") {
            sock.write_all(&setup_response).await
        } else {
            MAIN_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(1)).await;
            MAIN_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
            sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
                .await
        };
        if sent.is_err() {
            return;
        }
        head.clear();
    }
}

async fn spawn_responder() -> std::net::SocketAddr {
    let body = format!(r#"{{"v":"{}"}}"#, "x".repeat(VALUE_BYTES));
    let setup_response = Arc::new(
        format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            tokio::spawn(serve(sock, setup_response.clone()));
        }
    });
    addr
}

fn plan() -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 0,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(60),
        env: BTreeMap::new(),
        loop_breakdown_cap: 256,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: Some(200),
        max_in_flight: Some(SLOTS as u32),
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

/// 준비가 `big`(4 MiB)을 받고, 본 스텝은 `big`을 쓰지 않는 요청 하나씩을 가진 병렬 분기들이다.
fn scenario(base: &str) -> Arc<Scenario> {
    let mut yaml = format!(
        r#"version: 1
name: mem
setup:
  steps:
    - id: 01HX0000000000000000000010
      name: prepare
      type: http
      request: {{ method: GET, url: "{base}/setup" }}
      extract:
        - {{ from: body, var: big, path: "$.v" }}
steps:
  - id: 01HX0000000000000000000011
    name: page
    type: parallel
    branches:
"#
    );
    for b in 0..BRANCHES {
        yaml.push_str(&format!(
            r#"      - name: b{b}
        steps:
          - id: 01HX000000000000000000002{b}
            name: get{b}
            type: http
            request: {{ method: GET, url: "{base}/main" }}
"#
        ));
    }
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn in_flight_iterations_do_not_copy_setup_values() {
    let addr = spawn_responder().await;
    let sc = scenario(&format!("http://{addr}"));
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(32);
    let cancel = CancellationToken::new();
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let before = LIVE_BYTES.load(Ordering::Relaxed);
    let h = tokio::spawn(run_scenario_open_loop(sc, plan(), tx, cancel.clone()));

    let all_out = async {
        while MAIN_IN_FLIGHT.load(Ordering::SeqCst) < SLOTS * BRANCHES {
            assert!(!h.is_finished(), "본 요청이 모두 나가기 전에 run이 끝났다");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(50), all_out)
        .await
        .expect("본 요청 32개가 한꺼번에 나가 있는 순간이 없었다");
    let held = LIVE_BYTES.load(Ordering::Relaxed) - before;
    // 준비 응답을 읽고 푸는 동안의 최댓값은 여기서 끊고, 본 요청이 나가 있는 동안만 다시 잰다.
    let setup_peak =
        PEAK_BYTES.swap(LIVE_BYTES.load(Ordering::Relaxed), Ordering::Relaxed) - before;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let main_peak = PEAK_BYTES.load(Ordering::Relaxed) - before;

    cancel.cancel();
    // 취소로 끝낸 run은 `Aborted`를 돌려준다 — 그 밖의 오류만 실패로 본다.
    match h.await.unwrap() {
        Ok(()) | Err(handicap_engine::EngineError::Aborted) => {}
        Err(e) => panic!("run failed: {e:?}"),
    }
    drain.await.unwrap();

    eprintln!("held={held} main_peak={main_peak} setup_peak={setup_peak}");
    let values = (SLOTS * VALUE_BYTES) as isize;
    assert!(
        held >= values,
        "준비 값 {values}바이트가 살아 있지 않다(held={held}) — 이 측정으로는 복사를 판정할 수 없다"
    );
    assert!(
        held <= LIMIT_BYTES && main_peak <= LIMIT_BYTES,
        "본 요청 {}개가 나가 있는 동안 살아 있는 메모리가 {held}바이트(최대 {main_peak}바이트) 늘었다",
        SLOTS * BRANCHES
    );
}
