//! pod 읽기 두 경로(요약·선)가 본문 크기 상한 안에서 최대 메모리를 지키는지 잡는 회귀 테스트.
//! 전역 할당기가 최대치를 하나만 세므로 이 파일엔 `#[test]`가 하나뿐이다.

use handicap_controller::jennifer::client::{MAX_BODY_BYTES, gzip};
use handicap_controller::jennifer::pods::{
    MAX_POD_NAME_BYTES, PodSeriesBuilder, PodSummaryBuilder,
};
use handicap_controller::store::jennifer::SampleRow;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

const PEAK_MAX: usize = 33_554_432;

static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(n: usize) {
    let cur = CUR.fetch_add(n, Ordering::SeqCst) + n;
    PEAK.fetch_max(cur, Ordering::SeqCst);
}

// SAFETY: 모든 호출을 System에 그대로 위임하고 크기만 센다.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CUR.fetch_sub(layout.size(), Ordering::SeqCst);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                add(new_size - layout.size());
            } else {
                CUR.fetch_sub(layout.size() - new_size, Ordering::SeqCst);
            }
        }
        p
    }
}

#[global_allocator]
static A: Counting = Counting;

/// `f`가 도는 동안 살아 있던 바이트의 최댓값 − `f`를 부르기 직전에 살아 있던 바이트.
fn measure<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let base = CUR.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let out = f();
    let peak = PEAK.load(Ordering::SeqCst);
    (out, peak - base)
}

/// 정확히 512바이트인 서로 다른 이름.
fn long_name(i: u64) -> String {
    format!("{:x<MAX_POD_NAME_BYTES$}", format!("n{i:07}"))
}

/// 본문이 `MAX_BODY_BYTES`를 넘지 않는 한 최대한 많은 512바이트 이름 항목(번호 `first`부터).
fn distinct_names_body(first: u64) -> String {
    let mut s = String::with_capacity(MAX_BODY_BYTES);
    s.push_str(r#"{"result":["#);
    let mut i = first;
    loop {
        let item = format!(r#"{{"instanceName":"{}","procCPU":0.5}}"#, long_name(i));
        let sep = usize::from(i > first);
        if s.len() + sep + item.len() + 2 > MAX_BODY_BYTES {
            break;
        }
        if i > first {
            s.push(',');
        }
        s.push_str(&item);
        i += 1;
    }
    s.push_str("]}");
    s
}

/// 이름 하나가 본문을 거의 다 차지한다. `escaped`면 이름 안에 역슬래시 이스케이프(`\n`)가 들어 있다.
fn one_huge_name_body(escaped: bool) -> String {
    let head = r#"{"result":[{"instanceName":""#;
    let tail = r#"","procCPU":0.5}]}"#;
    let esc = if escaped { r"\n" } else { "" };
    let fill = MAX_BODY_BYTES - head.len() - tail.len() - 2 * esc.len() - 16;
    let mut s = String::with_capacity(MAX_BODY_BYTES);
    s.push_str(head);
    s.push_str(esc);
    s.push_str(&"x".repeat(fill));
    s.push_str(esc);
    s.push_str(tail);
    assert!(s.len() <= MAX_BODY_BYTES);
    s
}

/// 이름 칸이 글자가 아니라 본문을 거의 다 채우는 깊은 배열(`[[[…]]]`)이다.
fn deep_array_name_body() -> String {
    let head = r#"{"result":[{"instanceName":"#;
    let tail = r#"}]}"#;
    let depth = (MAX_BODY_BYTES - head.len() - tail.len()) / 2;
    let mut s = String::with_capacity(MAX_BODY_BYTES);
    s.push_str(head);
    s.push_str(&"[".repeat(depth));
    s.push_str(&"]".repeat(depth));
    s.push_str(tail);
    assert!(s.len() <= MAX_BODY_BYTES && s.len() + 2 > MAX_BODY_BYTES);
    s
}

fn row(seq: i64, json: &str) -> SampleRow {
    SampleRow {
        seq,
        sent_ms: seq * 5000,
        recv_ms: seq * 5000 + 100,
        ok: true,
        body_gz: Some(gzip(json.as_bytes())),
    }
}

fn build_rows() -> Vec<SampleRow> {
    let a = distinct_names_body(0);
    let b = distinct_names_body(1_000_000);
    assert!(a.matches("instanceName").count() > 10_000);
    vec![
        row(0, &a),
        row(1, &b),
        row(2, &one_huge_name_body(false)),
        row(3, &one_huge_name_body(true)),
        // pod 맵이 이미 가득 찬 뒤에 온다.
        row(4, &deep_array_name_body()),
    ]
}

#[test]
fn pod_read_paths_stay_under_cap() {
    let (rows_a, rows_b) = (build_rows(), build_rows());
    let three_names = vec![long_name(0), long_name(1_000_000), long_name(5)];

    let (summary, peak_summary) = measure(|| {
        let mut b = PodSummaryBuilder::new(0, i64::MAX - 1, 5);
        for r in &rows_a {
            b.push(r.clone());
        }
        b.finish()
    });
    assert_eq!(summary.pods.len(), 10_000);
    assert!(summary.truncated);

    let (series, peak_series) = measure(|| {
        let mut b = PodSeriesBuilder::new(&three_names);
        for r in &rows_b {
            b.push(r.clone());
        }
        b.finish()
    });
    let (slots, lines) = series;
    assert_eq!(slots, 5);
    let names: Vec<&str> = lines.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, three_names);
    assert_eq!(lines[0].proc_cpu[0], Some(0.5));
    assert_eq!(lines[1].proc_cpu, vec![None, Some(0.5), None, None, None]);

    eprintln!("최대 추가 바이트: summary {peak_summary}, series {peak_series}");
    assert!(peak_summary <= PEAK_MAX, "summary peak {peak_summary}");
    assert!(peak_series <= PEAK_MAX, "series peak {peak_series}");
}
