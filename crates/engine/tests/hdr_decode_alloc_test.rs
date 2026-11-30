//! 부하기가 보낸(또는 저장된) 분포 BLOB의 머리 값이 `decode_hdr`에 큰 할당을 시키지 못함을 잡는 회귀 테스트.
//! 전역 할당기가 최대치를 하나만 세므로 이 파일엔 `#[test]`가 하나뿐이다(nextest는 테스트마다
//! 프로세스를 따로 띄우고, `cargo test`에서도 같은 프로세스에 다른 테스트가 없다).

use handicap_engine::percentiles::decode_hdr;
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

/// 거부되는 BLOB 하나를 읽을 때의 최대 추가 바이트(오류 글자만 할당한다).
const REJECT_PEAK_MAX: usize = 65_536;
/// 머리가 약속하는 본문 길이 512 MiB.
const HUGE_PAYLOAD: u32 = 536_870_912;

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
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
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

/// V2 머리 40바이트: 쿠키·본문 길이·normalizing offset·유효 자릿수·low·high·int/double 비.
fn v2_header(payload_len: u32, digits: u32, low: u64, high: u64) -> Vec<u8> {
    let mut b = Vec::with_capacity(40);
    b.extend_from_slice(&0x1c84_9313u32.to_be_bytes());
    b.extend_from_slice(&payload_len.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&digits.to_be_bytes());
    b.extend_from_slice(&low.to_be_bytes());
    b.extend_from_slice(&high.to_be_bytes());
    b.extend_from_slice(&1.0f64.to_be_bytes());
    b
}

#[test]
fn crafted_headers_do_not_force_large_allocations() {
    // (1) 본문 길이 512 MiB를 약속하고 2바이트만 있는 V2.
    let mut huge_payload = v2_header(HUGE_PAYLOAD, 3, 1, 60_000_000);
    huge_payload.extend_from_slice(&[0, 0]);

    // (2) 유효 자릿수 5·high u64::MAX — 세는 칸 배열이 6,291,456칸(50,331,648바이트)이 된다.
    let wide_range = v2_header(0, 5, 1, u64::MAX);

    // (3) 압축 V2 안쪽 머리가 본문 길이 512 MiB를 약속한다.
    let mut inner = v2_header(HUGE_PAYLOAD, 3, 1, 60_000_000);
    inner.extend_from_slice(&[0, 0]);
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&inner).unwrap();
    let z = enc.finish().unwrap();
    let mut compressed = Vec::new();
    compressed.extend_from_slice(&0x1c84_9314u32.to_be_bytes());
    compressed.extend_from_slice(&(z.len() as u32).to_be_bytes());
    compressed.extend_from_slice(&z);

    let mut bad = Vec::new();
    for (name, blob) in [
        ("huge payload", &huge_payload),
        ("wide range", &wide_range),
        ("compressed huge payload", &compressed),
    ] {
        let (res, peak) = measure(|| decode_hdr(blob).map(|h| h.is_some()));
        if res.is_ok() || peak > REJECT_PEAK_MAX {
            bad.push(format!("{name}: ok={} peak={peak}", res.is_ok()));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
