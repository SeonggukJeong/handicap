//! 저장된 Jennifer 원문 한 행을 읽을 때 최대 메모리가 항목 수에 비례하지 않음을 잡는 회귀 테스트.
//! 전역 할당기가 최대치를 하나만 세므로 이 파일엔 `#[test]`가 하나뿐이다(nextest는 테스트마다
//! 프로세스를 따로 띄우고, `cargo test`에서도 같은 프로세스에 다른 테스트가 없다).

use handicap_controller::jennifer::client::{MAX_BODY_BYTES, gzip};
use handicap_controller::jennifer::read::{DomainBuilder, decode_slot};
use handicap_controller::store::jennifer::SampleRow;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// 풀어 놓은 본문(8 MiB)을 포함한 `decode_slot` 한 번의 최대 추가 바이트.
const DECODE_PEAK_MAX: usize = 33_554_432;
/// pod 200,000개 행 뒤 pod 1개 행을 `push`할 때의 최대 추가 바이트.
const SMALL_ROW_PEAK_MAX: usize = 1_048_576;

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
/// `realloc`은 새 크기의 블록 하나로 센다(옛 블록과 겹치는 순간은 세지 않는다).
fn measure<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let base = CUR.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let out = f();
    let peak = PEAK.load(Ordering::SeqCst);
    (out, peak - base)
}

/// `prefix` + `"0,"` 반복 + `"0"` + `suffix`로 정확히 `MAX_BODY_BYTES` 바이트인 JSON.
fn zeros_body(prefix: &str, suffix: &str) -> String {
    let mut s = String::with_capacity(MAX_BODY_BYTES);
    s.push_str(prefix);
    if (MAX_BODY_BYTES - prefix.len() - 1 - suffix.len()) % 2 == 1 {
        s.push(' ');
    }
    while s.len() + 1 + suffix.len() < MAX_BODY_BYTES {
        s.push_str("0,");
    }
    s.push('0');
    s.push_str(suffix);
    assert_eq!(s.len(), MAX_BODY_BYTES);
    s
}

/// `{"result":[{"instanceName":"<base36>"},…]}` — 본문이 `MAX_BODY_BYTES` 이하인 한 최대한 많은 서로 다른 짧은 이름.
fn names_body() -> String {
    fn base36(mut n: u64) -> String {
        const D: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut out = Vec::new();
        loop {
            out.push(D[(n % 36) as usize]);
            n /= 36;
            if n == 0 {
                break;
            }
        }
        out.reverse();
        String::from_utf8(out).unwrap()
    }
    let mut s = String::with_capacity(MAX_BODY_BYTES);
    s.push_str(r#"{"result":["#);
    let mut i = 0u64;
    loop {
        let item = format!(r#"{{"instanceName":"{}"}}"#, base36(i));
        let sep = usize::from(i > 0);
        if s.len() + sep + item.len() + 2 > MAX_BODY_BYTES {
            break;
        }
        if i > 0 {
            s.push(',');
        }
        s.push_str(&item);
        i += 1;
    }
    s.push_str("]}");
    s
}

fn row(seq: i64, body_gz: Vec<u8>) -> SampleRow {
    SampleRow {
        seq,
        sent_ms: seq * 5000,
        recv_ms: seq * 5000 + 100,
        ok: true,
        body_gz: Some(body_gz),
    }
}

#[test]
fn decode_peak_does_not_grow_with_item_count() {
    // 네 경우의 최대 추가 바이트를 모두 잰 뒤 한꺼번에 단언한다(실패 글에 넷이 함께 보인다).
    let mut peaks = Vec::new();

    // (a) 항목 4,194,298개 — 모두 숫자 0(객체가 아니라 버리는 항목).
    let json = zeros_body(r#"{"result":["#, "]}");
    assert_eq!(json.matches('0').count(), 4_194_298);
    let gz = gzip(json.as_bytes());
    drop(json);
    let (v, peak) = measure(|| decode_slot(&gz));
    let v = v.expect("올바른 본문");
    assert_eq!(v.pods, 0);
    peaks.push(("result 숫자 배열", peak, DECODE_PEAK_MAX));
    drop(gz);

    // (b) pod 하나의 tps가 큰 배열 — 숫자가 아닌 값은 만들지 않고 건너뛴다.
    let json = zeros_body(r#"{"result":[{"instanceName":"a","tps":["#, "]}]}");
    let gz = gzip(json.as_bytes());
    drop(json);
    let (v, peak) = measure(|| decode_slot(&gz));
    let v = v.expect("올바른 본문");
    assert_eq!(v.pods, 1);
    assert_eq!(v.tps, None);
    peaks.push(("tps 배열", peak, DECODE_PEAK_MAX));
    drop(gz);

    // (d) 이름이 서로 다른 pod 항목을 본문 한도까지 채운 본문.
    let json = names_body();
    assert!(json.len() <= MAX_BODY_BYTES);
    assert_eq!(json.matches("instanceName").count(), 351_524);
    let gz = gzip(json.as_bytes());
    drop(json);
    let (v, peak) = measure(|| decode_slot(&gz));
    let v = v.expect("올바른 본문");
    assert_eq!(v.pods, 351_524);
    peaks.push(("서로 다른 이름 항목", peak, DECODE_PEAK_MAX));
    drop(gz);

    // (c) pod 200,000개 행 뒤의 pod 1개 행 — 이름 집합의 처음 크기가 앞 행의 pod 수를 따라가지 않는다.
    let items: Vec<String> = (0..200_000)
        .map(|i| format!(r#"{{"instanceName":"p{i}","tps":1}}"#))
        .collect();
    let big = gzip(format!(r#"{{"result":[{}]}}"#, items.join(",")).as_bytes());
    drop(items);
    let small = gzip(br#"{"result":[{"instanceName":"a","tps":1}]}"#);
    let mut b = DomainBuilder::new(0);
    b.push(row(0, big));
    let ((), peak) = measure(|| b.push(row(1, small)));
    let d = b.finish();
    assert_eq!(d.ok, vec![true, true]);
    assert_eq!(d.metrics.tps.sum, vec![Some(200_000.0), Some(1.0)]);
    assert_eq!(d.pod_count, 200_000);
    peaks.push(("pod 200,000개 행 뒤의 작은 행", peak, SMALL_ROW_PEAK_MAX));

    eprintln!("최대 추가 바이트: {peaks:?}");
    let over: Vec<String> = peaks
        .iter()
        .filter(|(_, peak, max)| peak > max)
        .map(|(what, peak, max)| format!("{what}: 최대 추가 {peak} B > {max} B"))
        .collect();
    assert!(over.is_empty(), "{peaks:?} — {over:?}");
}
