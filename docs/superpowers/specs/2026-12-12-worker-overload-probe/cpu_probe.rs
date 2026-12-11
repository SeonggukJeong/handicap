// 버릴 시험 프로그램: 부하기 과부하를 무엇으로 알아낼 수 있는지 재 본다.
// 사용: overload_spike <label> <seconds> [--self-busy N] [--self-io N] [--alloc-gb G]
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

fn pct(v: &mut [u64], p: f64) -> u64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    let rank = ((p * v.len() as f64).ceil() as usize).clamp(1, v.len());
    v[rank - 1]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let label = args[1].clone();
    let seconds: u64 = args[2].parse().unwrap();
    let mut self_busy = 0usize;
    let mut self_io = 0usize;
    let mut alloc_gb = 0usize;
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--self-busy" => self_busy = args[i + 1].parse().unwrap(),
            "--self-io" => self_io = args[i + 1].parse().unwrap(),
            "--alloc-gb" => alloc_gb = args[i + 1].parse().unwrap(),
            other => panic!("unknown arg {other}"),
        }
        i += 2;
    }

    let os_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let tk_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));

    // ① 운영체제 스레드 탐침: 1ms 잠들기가 얼마나 늦게 깨는가
    {
        let os_late = os_late.clone();
        std::thread::spawn(move || {
            loop {
                let t = Instant::now();
                std::thread::sleep(Duration::from_millis(1));
                let late = t.elapsed().as_micros() as u64 - 1000;
                os_late.lock().unwrap().push(late);
            }
        });
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    // ② tokio 작업 탐침: 런타임 안의 5ms 잠들기가 얼마나 늦게 깨는가
    {
        let tk_late = tk_late.clone();
        rt.spawn(async move {
            loop {
                let t = Instant::now();
                tokio::time::sleep(Duration::from_millis(5)).await;
                let late = (t.elapsed().as_micros() as u64).saturating_sub(5000);
                tk_late.lock().unwrap().push(late);
            }
        });
    }

    // ④ 양보 탐침: 5ms 쉬고, 양보(yield)한 뒤 다시 실행될 때까지의 시간 = 실행 대기줄을 한 바퀴 도는 시간
    let yp_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let yp_late = yp_late.clone();
        rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let t = Instant::now();
                tokio::task::yield_now().await;
                let d = t.elapsed().as_micros() as u64;
                yp_late.lock().unwrap().push(d);
            }
        });
    }

    // ③ 작업 시작 탐침: 5ms마다 런타임에 빈 작업을 넣고, 넣은 때부터 처음 실행될 때까지의 시간
    let sp_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let sp_late = sp_late.clone();
        let h = rt.handle().clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(5));
            let t = Instant::now();
            let sp = sp_late.clone();
            h.spawn(async move {
                let d = t.elapsed().as_micros() as u64;
                sp.lock().unwrap().push(d);
            });
        });
    }

    // 부하기 스스로 바쁜 상황: CPU를 200µs 쓰고 양보하는 작업 N개 (VU가 요청을 만들고 응답을 푸는 일 흉내)
    for _ in 0..self_busy {
        rt.spawn(async move {
            let mut x: u64 = 1;
            loop {
                let t = Instant::now();
                while t.elapsed() < Duration::from_micros(200) {
                    x = x
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                }
                std::hint::black_box(x);
                tokio::task::yield_now().await;
            }
        });
    }
    // 가벼운 VU 흉내: CPU 50µs 쓰고 1ms 쉬는 작업 N개
    for _ in 0..self_io {
        rt.spawn(async move {
            let mut x: u64 = 1;
            loop {
                let t = Instant::now();
                while t.elapsed() < Duration::from_micros(50) {
                    x = x
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                }
                std::hint::black_box(x);
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
    }

    // 메모리 쓰기: G GB를 잡고 쪽마다 다른 값을 써 넣는다
    let mut hold: Vec<Vec<u8>> = Vec::new();

    let ncpu = std::thread::available_parallelism().unwrap().get() as f32;
    let pid = sysinfo::get_current_pid().unwrap();
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    println!(
        "label,sec,os_p99_us,os_max_us,tk_p99_us,tk_max_us,proc_cpu_pct,sys_cpu_pct,avail_gb,total_gb,proc_mem_gb,refresh_us"
    );
    for sec in 1..=seconds {
        std::thread::sleep(Duration::from_secs(1));
        if alloc_gb > 0 && sec >= 3 && hold.len() < alloc_gb {
            let mut v = vec![0u8; 1 << 30];
            let mut s: u64 = sec;
            for chunk in v.chunks_mut(8) {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let b = s.to_le_bytes();
                chunk.copy_from_slice(&b[..chunk.len()]);
            }
            hold.push(v);
        }
        let t = Instant::now();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let refresh_us = t.elapsed().as_micros();
        let p = sys.process(pid).unwrap();
        let mut o = std::mem::take(&mut *os_late.lock().unwrap());
        let mut k = std::mem::take(&mut *tk_late.lock().unwrap());
        let mut y = std::mem::take(&mut *yp_late.lock().unwrap());
        eprintln!("YP,{label},{sec},{},{}", pct(&mut y, 0.99), y.iter().max().copied().unwrap_or(0));
        let mut q = std::mem::take(&mut *sp_late.lock().unwrap());
        eprintln!("SP,{label},{sec},{},{}", pct(&mut q, 0.99), q.iter().max().copied().unwrap_or(0));
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        println!(
            "{label},{sec},{},{},{},{},{:.1},{:.1},{:.2},{:.1},{:.2},{refresh_us}",
            pct(&mut o, 0.99),
            o.iter().max().copied().unwrap_or(0),
            pct(&mut k, 0.99),
            k.iter().max().copied().unwrap_or(0),
            p.cpu_usage() / ncpu,
            sys.global_cpu_usage(),
            gb(sys.available_memory()),
            gb(sys.total_memory()),
            gb(p.memory()),
        );
        eprintln!("mem sec={sec} free={:.2} used={:.2} avail={:.2} swap_used={:.2}", gb(sys.free_memory()), gb(sys.used_memory()), gb(sys.available_memory()), gb(sys.used_swap()));
    }
    std::hint::black_box(&hold);
    std::process::exit(0);
}
