// 버릴 시험 프로그램: 메모리가 모자랄 때 부하기 처리 지연이 어떻게 되는지 잰다.
// 사용: mem <max_gb> <stop_swap_gb> <hold_secs>
// 1초에 1GB씩(쪽마다 다른 값) 잡는다. 스왑 사용이 stop_swap_gb를 넘거나 max_gb에 닿으면 그만 잡고 hold_secs 뒤 끝낸다.
// 가벼운 작업 100개가 잡은 메모리의 아무 쪽이나 계속 읽는다(부하기가 자기 메모리를 쓰는 일 흉내).
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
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

const GB: usize = 1 << 30;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let max_gb: usize = args[1].parse().unwrap();
    let stop_swap_gb: f64 = args[2].parse().unwrap();
    let hold_secs: u64 = args[3].parse().unwrap();

    let os_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let tk_late: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let blocks: Arc<RwLock<Vec<usize>>> = Arc::new(RwLock::new(Vec::new()));
    let reads = Arc::new(AtomicUsize::new(0));

    {
        let os_late = os_late.clone();
        std::thread::spawn(move || {
            loop {
                let t = Instant::now();
                std::thread::sleep(Duration::from_millis(1));
                let late = (t.elapsed().as_micros() as u64).saturating_sub(1000);
                os_late.lock().unwrap().push(late);
            }
        });
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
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

    for id in 0..100u64 {
        let blocks = blocks.clone();
        let reads = reads.clone();
        rt.spawn(async move {
            let mut x: u64 = id + 1;
            loop {
                let t = Instant::now();
                while t.elapsed() < Duration::from_micros(50) {
                    x = x
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                }
                let base = {
                    let b = blocks.read().unwrap();
                    if b.is_empty() {
                        0
                    } else {
                        b[(x >> 33) as usize % b.len()]
                    }
                };
                if base != 0 {
                    let off = (x >> 20) as usize % GB;
                    // SAFETY: base는 새지 않게 leak한 1GB 블록의 시작 주소, off < 1GB.
                    let v = unsafe { std::ptr::read_volatile((base + off) as *const u8) };
                    std::hint::black_box(v);
                    reads.fetch_add(1, Ordering::Relaxed);
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
    }

    let ncpu = std::thread::available_parallelism().unwrap().get() as f32;
    let pid = sysinfo::get_current_pid().unwrap();
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, kind);
    println!(
        "sec,held_gb,os_p99_us,os_max_us,tk_p99_us,tk_max_us,proc_cpu_pct,sys_cpu_pct,total_gb,used_gb,free_gb,avail_gb,swap_used_gb,proc_mem_gb,reads,alloc_ms"
    );
    let gb = |b: u64| b as f64 / GB as f64;
    let mut held = 0usize;
    let mut stop_at: Option<u64> = None;
    let mut sec = 0u64;
    loop {
        sec += 1;
        std::thread::sleep(Duration::from_secs(1));
        let mut alloc_ms = 0u128;
        if stop_at.is_none() {
            if held >= max_gb || gb(sys.used_swap()) >= stop_swap_gb {
                stop_at = Some(sec + hold_secs);
            } else {
                let t = Instant::now();
                let mut v = vec![0u8; GB];
                let mut s: u64 = sec;
                for chunk in v.chunks_mut(8) {
                    s = s
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    chunk.copy_from_slice(&s.to_le_bytes());
                }
                let leaked: &'static mut [u8] = Box::leak(v.into_boxed_slice());
                blocks.write().unwrap().push(leaked.as_ptr() as usize);
                held += 1;
                alloc_ms = t.elapsed().as_millis();
            }
        }
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, kind);
        let p = sys.process(pid).unwrap();
        let mut o = std::mem::take(&mut *os_late.lock().unwrap());
        let mut k = std::mem::take(&mut *tk_late.lock().unwrap());
        let mut y = std::mem::take(&mut *yp_late.lock().unwrap());
        eprintln!("YP,mem,{sec},{},{}", pct(&mut y, 0.99), y.iter().max().copied().unwrap_or(0));
        let mut q = std::mem::take(&mut *sp_late.lock().unwrap());
        eprintln!("SP,mem,{sec},{},{}", pct(&mut q, 0.99), q.iter().max().copied().unwrap_or(0));
        println!(
            "{sec},{held},{},{},{},{},{:.1},{:.1},{:.1},{:.2},{:.2},{:.2},{:.2},{:.2},{},{alloc_ms}",
            pct(&mut o, 0.99),
            o.iter().max().copied().unwrap_or(0),
            pct(&mut k, 0.99),
            k.iter().max().copied().unwrap_or(0),
            p.cpu_usage() / ncpu,
            sys.global_cpu_usage(),
            gb(sys.total_memory()),
            gb(sys.used_memory()),
            gb(sys.free_memory()),
            gb(sys.available_memory()),
            gb(sys.used_swap()),
            gb(p.memory()),
            reads.swap(0, Ordering::Relaxed),
        );
        if let Some(end) = stop_at {
            if sec >= end {
                break;
            }
        }
    }
    std::process::exit(0);
}
