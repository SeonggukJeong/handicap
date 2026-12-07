#[derive(Clone, Debug, PartialEq)]
pub struct TruthStats {
    pub n: u64,
    pub min_us: u64,
    pub mean_us: u64,
    pub p50_us: u64,
    pub p90_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
}

/// 정렬된 표본에서 ceil(q_milli/1000 × n)번째(1부터) 값. n ≥ 1.
pub fn nearest_rank(sorted: &[u64], q_milli: u32) -> u64 {
    let n = sorted.len() as u64;
    let rank = (u64::from(q_milli) * n).div_ceil(1000).max(1);
    sorted[(rank.min(n) - 1) as usize]
}

/// 모집단 표준편차(µs, 반올림). 분산 = (n × 제곱합 − 합²) / n². 비어 있으면 None.
pub fn stdev_us(samples_us: &[u64]) -> Option<u64> {
    if samples_us.is_empty() {
        return None;
    }
    let n = samples_us.len() as u128;
    let sum: u128 = samples_us.iter().map(|&v| u128::from(v)).sum();
    let sum_sq: u128 = samples_us
        .iter()
        .map(|&v| u128::from(v) * u128::from(v))
        .sum();
    let numerator = n * sum_sq - sum * sum;
    let variance = numerator as f64 / ((n * n) as f64);
    Some(variance.sqrt().round() as u64)
}

/// 표본을 정렬해 통계를 낸다. 비어 있으면 None. 평균 = (합 + n/2) / n (반올림).
pub fn truth_stats(mut samples_us: Vec<u64>) -> Option<TruthStats> {
    if samples_us.is_empty() {
        return None;
    }
    samples_us.sort_unstable();
    let n = samples_us.len() as u128;
    let sum: u128 = samples_us.iter().map(|&v| u128::from(v)).sum();
    let mean = ((sum + n / 2) / n) as u64;
    Some(TruthStats {
        n: n as u64,
        min_us: samples_us[0],
        mean_us: mean,
        p50_us: nearest_rank(&samples_us, 500),
        p90_us: nearest_rank(&samples_us, 900),
        p95_us: nearest_rank(&samples_us, 950),
        p99_us: nearest_rank(&samples_us, 990),
        max_us: samples_us[samples_us.len() - 1],
    })
}
