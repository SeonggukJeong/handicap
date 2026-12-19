use hdrhistogram::{Histogram, serialization::Deserializer};
use std::io::Cursor;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Percentiles {
    pub p50_ms: u64,
    pub p95_ms: u64,
    pub p99_ms: u64,
}

impl Percentiles {
    pub fn empty() -> Self {
        Self {
            p50_ms: 0,
            p95_ms: 0,
            p99_ms: 0,
        }
    }
}

#[derive(Debug, Error)]
pub enum PercentileError {
    #[error("failed to decode HDR Histogram V2 blob: {0}")]
    Decode(String),
}

/// Deserialize a V2-serialized HDR Histogram BLOB (microseconds).
/// Empty BLOB returns Ok(None) — caller can use Percentiles::empty().
pub fn decode_hdr(bytes: &[u8]) -> Result<Option<Histogram<u64>>, PercentileError> {
    if bytes.is_empty() {
        return Ok(None);
    }
    check_header(bytes)?;
    let mut cur = Cursor::new(bytes);
    let mut deser = Deserializer::new();
    deser
        .deserialize(&mut cur)
        .map(Some)
        .map_err(|e| PercentileError::Decode(e.to_string()))
}

/// V2 쿠키(`hdrhistogram` `serialization` 모듈의 `V2_COOKIE` = `0x1c84_9303 | 0x10`).
const V2_COOKIE: u32 = 0x1c84_9313;
/// 압축 V2 쿠키(`V2_COMPRESSED_COOKIE` = `0x1c84_9304 | 0x10`).
const V2_COMPRESSED_COOKIE: u32 = 0x1c84_9314;
/// V2 머리 길이: 쿠키 4 + 본문 길이 4 + normalizing offset 4 + 유효 자릿수 4 + low 8 + high 8
/// + int/double 비 8.
const V2_HEADER_LEN: usize = 40;
/// Handicap의 모든 버전이 분포를 `new_with_bounds(1, 60_000_000, 3)`으로 만든다. 유효 자릿수 3
/// 이하면 세는 칸 배열은 low·high가 무엇이든 56,320칸(450,560바이트)을 넘지 않는다.
const MAX_SIGFIG: u32 = 3;

/// deserializer를 부르기 전에 머리 값을 본다. deserializer는 머리를 믿고 세는 칸 배열(low·high·
/// 유효 자릿수로 정해짐)과 본문 버퍼(본문 길이)를 먼저 할당한 뒤 본문을 읽는다.
/// - 압축 V2: 안쪽 머리의 본문 길이를 풀기 전엔 알 수 없어 받지 않는다(Handicap은 압축 V2를
///   쓴 적이 없다 — 모든 직렬화가 `V2Serializer`).
/// - V2: 유효 자릿수가 `MAX_SIGFIG`를 넘거나, 본문 길이가 실제로 남은 바이트보다 길면 거부한다
///   (뒤의 경우 deserializer도 `read_exact`에서 실패한다).
/// - 머리를 다 못 갖췄거나 모르는 쿠키: deserializer가 머리를 읽다 실패한다(할당 전).
fn check_header(bytes: &[u8]) -> Result<(), PercentileError> {
    let be32 =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    if bytes.len() < 4 {
        return Ok(());
    }
    match be32(0) {
        V2_COMPRESSED_COOKIE => Err(PercentileError::Decode(
            "compressed V2 blobs are not accepted".to_string(),
        )),
        V2_COOKIE if bytes.len() >= V2_HEADER_LEN => {
            let payload_len = be32(4) as usize;
            let digits = be32(12);
            if digits > MAX_SIGFIG {
                return Err(PercentileError::Decode(format!(
                    "significant digits {digits} exceed {MAX_SIGFIG}"
                )));
            }
            if payload_len > bytes.len() - V2_HEADER_LEN {
                return Err(PercentileError::Decode(format!(
                    "payload length {payload_len} exceeds the {} bytes present",
                    bytes.len() - V2_HEADER_LEN
                )));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Read percentiles in milliseconds. Histogram stores microseconds; we divide.
pub fn percentiles_of(h: &Histogram<u64>) -> Percentiles {
    Percentiles {
        p50_ms: h.value_at_quantile(0.50) / 1_000,
        p95_ms: h.value_at_quantile(0.95) / 1_000,
        p99_ms: h.value_at_quantile(0.99) / 1_000,
    }
}

/// Merge `other` into `acc`. Both must have the same scale (microseconds).
/// HDR Histogram add is lossless when ranges overlap.
pub fn merge_into(acc: &mut Histogram<u64>, other: &Histogram<u64>) {
    acc.add(other).expect("histograms have compatible bounds");
}

/// Quantiles for the report percentile-distribution curve. Bookended by q=0.0
/// (min recorded) and q=1.0 (max) so the chart shows the full spread.
pub const CURVE_QUANTILES: [f64; 11] = [
    0.0, 0.10, 0.25, 0.50, 0.75, 0.90, 0.95, 0.99, 0.999, 0.9999, 1.0,
];

/// Number of log-spaced display bins for the latency histogram.
pub const HISTOGRAM_BINS: usize = 40;

/// Value (microseconds) at each requested quantile, paired with the quantile.
/// Caller skips this when the histogram is empty (`h.len() == 0`).
pub fn percentile_curve(h: &Histogram<u64>, quantiles: &[f64]) -> Vec<(f64, u64)> {
    quantiles
        .iter()
        .map(|&q| (q, h.value_at_quantile(q)))
        .collect()
}

/// Log-spaced histogram buckets as `(lower_us, upper_us, count)`.
///
/// Counts are an EXACT partition of the recorded samples: each recorded HDR
/// sub-bucket (yielded once by `iter_recorded`) is assigned to exactly one bin
/// by its value, so the per-bin counts sum to `h.len()`. We deliberately do NOT
/// use `count_between` half-open subtraction — its inclusive boundaries snap to
/// HDR sub-bucket edges and double-count at fine resolution.
pub fn log_buckets(h: &Histogram<u64>, bins: usize) -> Vec<(u64, u64, u64)> {
    if h.is_empty() || bins == 0 {
        return Vec::new();
    }
    let lo = h.min().max(1);
    let hi = h.max();
    if lo >= hi {
        // Degenerate min==max histogram — single bucket. (NB: identical recorded
        // samples normally have min<max via HDR sub-bucket bounds, so they instead
        // flow through the general loop below and still land in one bin.)
        return vec![(lo, hi, h.len())];
    }
    let log_lo = (lo as f64).ln();
    let span = (hi as f64).ln() - log_lo;
    let edge = |i: usize| -> f64 { (log_lo + span * (i as f64) / (bins as f64)).exp() };

    let mut counts = vec![0u64; bins];
    for it in h.iter_recorded() {
        let c = it.count_since_last_iteration();
        if c == 0 {
            continue;
        }
        let v = it.value_iterated_to().max(1);
        let frac = ((v as f64).ln() - log_lo) / span;
        let j = (frac * bins as f64).floor() as isize;
        let j = j.clamp(0, bins as isize - 1) as usize;
        counts[j] += c;
    }

    (0..bins)
        .map(|i| {
            (
                edge(i).round() as u64,
                edge(i + 1).round() as u64,
                counts[i],
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregator::Aggregator;
    use hdrhistogram::serialization::{Serializer, V2DeflateSerializer, V2Serializer};

    /// 머리 검사 없이 deserializer만 부르는 길 — 이 슬라이스 전의 `decode_hdr`.
    fn raw(bytes: &[u8]) -> Option<Histogram<u64>> {
        if bytes.is_empty() {
            return None;
        }
        Some(
            Deserializer::new()
                .deserialize(&mut Cursor::new(bytes))
                .unwrap(),
        )
    }

    fn assert_same(a: &Histogram<u64>, b: &Histogram<u64>) {
        assert_eq!(
            (a.low(), a.high(), a.sigfig(), a.len(), a.distinct_values()),
            (b.low(), b.high(), b.sigfig(), b.len(), b.distinct_values())
        );
        let pairs = |h: &Histogram<u64>| -> Vec<(u64, u64)> {
            h.iter_recorded()
                .map(|v| (v.value_iterated_to(), v.count_at_value()))
                .collect()
        };
        assert_eq!(pairs(a), pairs(b));
        assert_eq!((a.min(), a.max()), (b.min(), b.max()));
    }

    fn assert_decodes_like_before(bytes: &[u8]) {
        let before = raw(bytes);
        let now = decode_hdr(bytes).expect("decodes");
        match (before, now) {
            (None, None) => {}
            (Some(b), Some(n)) => assert_same(&b, &n),
            (b, n) => panic!("before {:?} now {:?}", b.is_some(), n.is_some()),
        }
    }

    fn v2(low: u64, high: u64, sigfig: u8, values: &[u64]) -> Vec<u8> {
        let mut h = Histogram::<u64>::new_with_bounds(low, high, sigfig).unwrap();
        for v in values {
            h.record(*v).unwrap();
        }
        let mut out = Vec::new();
        V2Serializer::new().serialize(&h, &mut out).unwrap();
        out
    }

    /// V2 머리 40바이트를 직접 만든다.
    fn header(payload_len: u32, digits: u32, low: u64, high: u64) -> Vec<u8> {
        let mut b = Vec::with_capacity(V2_HEADER_LEN);
        b.extend_from_slice(&V2_COOKIE.to_be_bytes());
        b.extend_from_slice(&payload_len.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&digits.to_be_bytes());
        b.extend_from_slice(&low.to_be_bytes());
        b.extend_from_slice(&high.to_be_bytes());
        b.extend_from_slice(&1.0f64.to_be_bytes());
        b
    }

    #[test]
    fn cookies_match_the_crate_serializers() {
        let h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        let mut plain = Vec::new();
        V2Serializer::new().serialize(&h, &mut plain).unwrap();
        assert_eq!(plain[..4], V2_COOKIE.to_be_bytes());
        assert_eq!(plain.len(), V2_HEADER_LEN + plain_payload_len(&plain));
        let mut deflated = Vec::new();
        V2DeflateSerializer::new()
            .serialize(&h, &mut deflated)
            .unwrap();
        assert_eq!(deflated[..4], V2_COMPRESSED_COOKIE.to_be_bytes());
    }

    fn plain_payload_len(b: &[u8]) -> usize {
        u32::from_be_bytes(b[4..8].try_into().unwrap()) as usize
    }

    /// 창 직렬화 넷(모든 요청·실패·본문까지·본문까지 실패)이 만든 BLOB은 전과 같게 풀린다.
    #[test]
    fn window_serializers_decode_like_before() {
        let mut agg = Aggregator::new(256);
        for (h, b, err) in [
            (1, 1, false),
            (40_000, 41_000, false),
            (60_000_000, 60_000_000, true),
            (999_999, 1_500_000, true),
            (70_000_000, 90_000_000, false),
        ] {
            agg.record(
                "s",
                h,
                b,
                if err { 500 } else { 200 },
                err.then_some("http_status"),
                None,
            );
        }
        agg.record("ok-only", 1234, 5678, 200, None, None);
        let windows = agg.drain_all();
        assert!(!windows.is_empty());
        for w in &windows {
            for blob in [
                w.serialize_histogram().unwrap(),
                w.serialize_failed_histogram().unwrap(),
                w.serialize_body_histogram().unwrap(),
                w.serialize_body_failed_histogram().unwrap(),
            ] {
                assert_decodes_like_before(&blob);
            }
        }
    }

    #[test]
    fn fixed_bounds_blobs_decode_like_before() {
        assert_decodes_like_before(&[]);
        assert_decodes_like_before(&v2(1, 60_000_000, 3, &[]));
        assert_decodes_like_before(&v2(1, 60_000_000, 3, &[1]));
        assert_decodes_like_before(&v2(1, 60_000_000, 3, &[60_000_000]));
        assert_decodes_like_before(&v2(1, 60_000_000, 3, &[1, 2_000, 40_000, 60_000_000]));
    }

    /// 다른 high로 만든 BLOB도 컨트롤러(`sample.rs`)는 최댓값만 보고 받는다 — 그대로 풀린다.
    /// 유효 자릿수 3의 세는 칸 배열 최대는 high = u64::MAX일 때 56,320칸이다.
    #[test]
    fn other_highs_at_three_digits_decode_like_before() {
        assert_decodes_like_before(&v2(1, 120_000_000, 3, &[40_000]));
        assert_decodes_like_before(&v2(1, 200_000_000, 3, &[70_000_000]));
        assert_decodes_like_before(&v2(1, u64::MAX, 3, &[40_000, u64::MAX / 4]));
        assert_decodes_like_before(&v2(1_000, 60_000_000, 3, &[40_000]));
        assert_decodes_like_before(&v2(1, 60_000_000, 1, &[40_000]));
        assert_eq!(
            Histogram::<u64>::new_with_bounds(1, u64::MAX, 3)
                .unwrap()
                .distinct_values(),
            56_320
        );
        assert_eq!(
            Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
                .unwrap()
                .distinct_values(),
            17_408
        );
    }

    /// 본문 뒤에 남는 바이트는 deserializer가 읽지 않는다 — 그대로 풀린다.
    #[test]
    fn trailing_bytes_decode_like_before() {
        let mut b = v2(1, 60_000_000, 3, &[40_000]);
        b.extend_from_slice(&[0xff; 7]);
        assert_decodes_like_before(&b);
    }

    #[test]
    fn payload_longer_than_present_is_rejected() {
        let good = v2(1, 60_000_000, 3, &[40_000]);
        let n = plain_payload_len(&good);
        let mut short = good.clone();
        short.pop();
        assert!(decode_hdr(&short).is_err());
        assert!(raw_result(&short).is_err(), "deserializer also fails");
        let mut huge = header(u32::MAX, 3, 1, 60_000_000);
        huge.extend_from_slice(&good[V2_HEADER_LEN..]);
        assert!(decode_hdr(&huge).is_err());
        assert_eq!(n, good.len() - V2_HEADER_LEN);
    }

    /// 머리 검사 자체가 거부한다(deserializer가 본문 버퍼를 잡기 전) — 본문 길이가 남은
    /// 바이트보다 1만 길어도, 쿠키 4바이트뿐인 압축 BLOB도.
    #[test]
    fn header_check_rejects_before_the_deserializer() {
        let good = v2(1, 60_000_000, 3, &[40_000]);
        let n = plain_payload_len(&good);
        assert!(check_header(&good).is_ok());
        let mut one_over = header(n as u32 + 1, 3, 1, 60_000_000);
        one_over.extend_from_slice(&good[V2_HEADER_LEN..]);
        assert!(check_header(&one_over).is_err());
        assert!(check_header(&V2_COMPRESSED_COOKIE.to_be_bytes()).is_err());
    }

    /// 칸의 경계와 칸마다의 건수를 값으로 고정한다(2–2000µs를 세 칸: 2·20·200·2000).
    #[test]
    fn log_buckets_exact_edges_and_counts() {
        let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        for v in [2, 9, 90, 900, 2_000] {
            h.record(v).unwrap();
        }
        assert_eq!(
            log_buckets(&h, 3),
            vec![(2, 20, 2), (20, 200, 1), (200, 2_000, 2)]
        );
    }

    fn raw_result(bytes: &[u8]) -> Result<Histogram<u64>, String> {
        Deserializer::new()
            .deserialize(&mut Cursor::new(bytes))
            .map_err(|e| e.to_string())
    }

    #[test]
    fn more_than_three_digits_is_rejected() {
        for digits in [4u32, 5] {
            let h = header(0, digits, 1, u64::MAX);
            assert!(decode_hdr(&h).is_err(), "digits {digits}");
        }
        assert!(decode_hdr(&header(0, 3, 1, u64::MAX)).unwrap().is_some());
    }

    #[test]
    fn compressed_blob_is_rejected() {
        let h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        let mut deflated = Vec::new();
        V2DeflateSerializer::new()
            .serialize(&h, &mut deflated)
            .unwrap();
        assert!(raw_result(&deflated).is_ok());
        assert!(decode_hdr(&deflated).is_err());
    }

    /// 머리를 다 못 갖춘 BLOB·모르는 쿠키는 deserializer가 내던 대로 실패한다.
    #[test]
    fn short_and_unknown_blobs_still_fail() {
        let good = v2(1, 60_000_000, 3, &[40_000]);
        for n in [1, 3, 4, 20, V2_HEADER_LEN - 1] {
            assert!(decode_hdr(&good[..n]).is_err(), "len {n}");
        }
        assert!(decode_hdr(b"garbage-bytes").is_err());
    }
}
