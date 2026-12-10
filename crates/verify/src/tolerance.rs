use crate::cases::Suite;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stat {
    Min,
    Mean,
    P50,
    P90,
    P95,
    P99,
    Max,
}

#[derive(Clone, Copy, Debug)]
enum Table {
    Full,
    Short,
    Uniform(u64),
}

#[derive(Clone, Debug)]
pub struct Tolerances {
    table: Table,
    b_ms: u64,
    rate_rel: f64,
    measured_here: bool,
    edge_margin_ms: u32,
}

/// 경계 피하기 여유(ms)의 기본값. 판마다 다른 값을 쓰게 되면 이 함수에서만 가른다.
pub fn default_edge_margin_ms(kind: Suite) -> u32 {
    match kind {
        Suite::Full | Suite::Short | Suite::Print | Suite::Tools => 10,
    }
}

// 아래 값은 macOS(Apple M4 Pro)에서 전체 판 5번·짧은 판 10번을 재어 정했다.
// 어떤 명령으로 어떻게 정했는지는 docs/dev/measurement-verification.md에 있다.
const FULL_B_MS: u64 = 20;
const FULL_RATE_REL: f64 = 0.005;
/// 전체 판 위쪽 여유 A(µs). 통계 순서 = 최소·평균·p50·p90·p95·p99.
fn full_a_us(case_id: &str, stat: Stat) -> Option<u64> {
    let row = match case_id {
        "fixed" => [1_000, 2_900, 2_700, 4_200, 5_300, 8_900],
        "mixed" => [600, 1_300, 1_400, 1_300, 1_300, 1_700],
        "errors" => [800, 2_300, 2_000, 3_300, 4_100, 7_900],
        "slow_body" => [1_400, 2_900, 2_700, 4_800, 5_800, 10_000],
        "arrival" => [800, 1_400, 1_300, 1_700, 1_800, 4_500],
        "submilli" => [300, 1_000, 800, 1_500, 2_000, 4_600],
        // 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis).
        "spread" => [600, 600, 600, 600, 700, 700],
        // 아래 두 줄은 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => [900, 600, 700, 700, 800, 1_000],
        "over60" => [700, 1_000, 600, 1_400, 1_500, 1_400],
        _ => return None,
    };
    stat_at(stat).map(|at| row[at])
}

/// 짧은 판 p50 위쪽 여유 A(µs).
fn short_p50_a_us(case_id: &str) -> Option<u64> {
    match case_id {
        "fixed" => Some(16_000),
        "errors" => Some(14_000),
        // 2026-12-07에 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-timeaxis).
        "spread" => Some(13_000),
        // 2026-12-07에 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => Some(10_000),
        _ => None,
    }
}

/// 통계 순서(최소·평균·p50·p90·p95·p99)의 자리. 최대는 위쪽을 판정하지 않는다.
fn stat_at(stat: Stat) -> Option<usize> {
    match stat {
        Stat::Min => Some(0),
        Stat::Mean => Some(1),
        Stat::P50 => Some(2),
        Stat::P90 => Some(3),
        Stat::P95 => Some(4),
        Stat::P99 => Some(5),
        Stat::Max => None,
    }
}

// 본문까지 행의 값은 같은 macOS(Apple M4 Pro)에서 전체 판 5번·짧은 판 10번을 재어 정했다(body-timing).
/// 전체 판 본문까지 행의 위쪽 여유 A(µs). 통계 순서 = 최소·평균·p50·p90·p95·p99.
fn full_body_a_us(case_id: &str, stat: Stat) -> Option<u64> {
    let row = match case_id {
        "fixed" => [1_200, 3_100, 2_900, 4_700, 5_900, 8_700],
        "mixed" => [600, 1_200, 1_500, 1_300, 1_400, 1_800],
        "errors" => [800, 2_400, 2_200, 3_500, 4_500, 8_000],
        "slow_body" => [3_900, 6_300, 6_500, 9_000, 10_600, 14_400],
        "arrival" => [900, 1_400, 1_300, 1_500, 1_600, 4_200],
        "submilli" => [300, 900, 800, 1_300, 1_800, 4_300],
        // 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis).
        "spread" => [600, 600, 600, 600, 700, 700],
        // 아래 두 줄은 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => [900, 800, 800, 800, 900, 1_000],
        "over60" => [700, 1_000, 700, 1_400, 1_600, 1_400],
        _ => return None,
    };
    stat_at(stat).map(|at| row[at])
}

/// 짧은 판 본문까지 p50 위쪽 여유 A(µs).
fn short_body_p50_a_us(case_id: &str) -> Option<u64> {
    match case_id {
        "fixed" => Some(17_000),
        "errors" => Some(14_000),
        // 2026-12-07에 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-timeaxis).
        "spread" => Some(13_000),
        // 2026-12-07에 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => Some(10_000),
        _ => None,
    }
}

// 구조 시험의 값은 같은 macOS(Apple M4 Pro)에서 2026-12-06에 전체 판 5번(릴리즈 빌드)·
// 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-structure).
/// 전체 판 구조 시험의 본문까지 위쪽 여유 A(µs). step이 빈 글자면 run 전체 줄.
/// 통계 순서 = 최소·평균·p50·p95·p99(구조 시험은 p90 행을 내지 않는다).
fn full_step_a_us(case_id: &str, step: &str, stat: Stat) -> Option<u64> {
    let row = match (case_id, step) {
        ("steps", "") => [1_100, 1_300, 1_500, 1_600, 1_800],
        ("steps", "a") => [1_100, 1_200, 1_400, 1_600, 2_000],
        ("steps", "b") => [1_600, 1_300, 1_500, 1_600, 1_900],
        ("steps", "c") => [1_400, 1_500, 1_500, 1_800, 2_400],
        ("loop", "") => [1_100, 1_300, 1_300, 1_600, 1_700],
        ("loop", "l") => [1_000, 1_300, 1_400, 1_600, 1_700],
        ("loop", "t") => [1_100, 1_200, 1_000, 1_600, 1_800],
        ("loop_while", "") => [900, 1_200, 1_100, 1_500, 1_900],
        ("loop_while", "t") => [900, 1_100, 1_100, 1_500, 1_900],
        ("loop_while", "w") => [1_000, 1_200, 1_300, 1_600, 1_900],
        ("branch", "") => [800, 1_200, 1_400, 1_500, 1_700],
        ("branch", "d") => [1_400, 1_300, 1_500, 1_600, 1_800],
        ("branch", "ta") => [900, 1_200, 1_300, 1_500, 1_900],
        ("branch", "tb") => [1_200, 1_200, 1_300, 1_400, 1_700],
        ("branch", "tc") => [1_100, 1_200, 1_300, 1_400, 1_800],
        // parallel 다섯 줄은 z를 20ms로 바꾼 뒤 전체 판 5번을 다시 재어 정했다(2026-12-06).
        ("parallel", "") => [900, 1_200, 1_300, 1_300, 1_500],
        ("parallel", "p1") => [1_100, 1_300, 1_400, 1_700, 2_100],
        ("parallel", "p2") => [1_300, 1_300, 1_300, 1_500, 1_800],
        ("parallel", "p3") => [900, 1_000, 1_000, 1_300, 1_600],
        ("parallel", "z") => [1_100, 1_100, 1_200, 1_400, 1_600],
        ("setup", "") => [800, 1_100, 1_100, 1_500, 1_600],
        ("setup", "m") => [800, 1_100, 1_100, 1_500, 1_600],
        // 아래 여섯 줄은 같은 기기에서 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-structure B).
        // redirect는 위쪽을 판정하지 않으므로 줄이 없다.
        ("fanout_rate", "") | ("fanout_rate", "a") => [600, 700, 700, 800, 900],
        ("fanout_vu", "") => [1_300, 1_600, 1_700, 2_000, 2_400],
        ("fanout_vu", "a") => [1_300, 1_600, 1_400, 2_200, 2_800],
        ("fanout_vu", "b") => [1_200, 1_500, 1_700, 2_100, 2_600],
        ("fanout_vu", "c") => [1_600, 1_800, 1_800, 2_400, 2_700],
        _ => return None,
    };
    let at = match stat {
        Stat::Min => 0,
        Stat::Mean => 1,
        Stat::P50 => 2,
        Stat::P95 => 3,
        Stat::P99 => 4,
        Stat::P90 | Stat::Max => return None,
    };
    Some(row[at])
}

/// 짧은 판 구조 시험의 본문까지 p50 위쪽 여유 A(µs).
fn short_step_p50_a_us(case_id: &str, step: &str) -> Option<u64> {
    match (case_id, step) {
        ("steps", "") | ("steps", "a") | ("steps", "b") => Some(11_000),
        ("steps", "c") => Some(13_000),
        // 2026-12-07에 짧은 판 10번(디버그 빌드)을 재어 정했다(verify-structure B).
        ("fanout_vu", "") | ("fanout_vu", "a") | ("fanout_vu", "b") => Some(12_000),
        ("fanout_vu", "c") => Some(13_000),
        _ => None,
    }
}

/// 전체 판 parallel 묶음 시간의 위쪽 여유(ms).
fn full_group_a_ms(case_id: &str, stat: Stat) -> Option<u64> {
    match (case_id, stat) {
        ("parallel", Stat::P50) | ("parallel", Stat::P95) => Some(2),
        _ => None,
    }
}

// 초별 값·표준편차의 값은 같은 macOS(Apple M4 Pro)에서 2026-12-07에 전체 판 5번(릴리즈 빌드)을
// 재어 정했다(verify-timeaxis). 짧은 판은 이 칸들의 위쪽을 판정하지 않으므로 값이 없다.
/// 전체 판 초별 평균의 위쪽 여유 A(µs).
fn full_second_mean_a_us(case_id: &str) -> Option<u64> {
    match case_id {
        "spread" => Some(700),
        // 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => Some(1_000),
        _ => None,
    }
}

/// 전체 판 초별 백분위(p50·p95)의 위쪽 여유 A(ms).
fn full_second_pct_a_ms(case_id: &str, stat: Stat) -> Option<u64> {
    match (case_id, stat) {
        ("spread", Stat::P50) | ("spread", Stat::P95) => Some(1),
        // 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        ("steady", Stat::P50) | ("steady", Stat::P95) => Some(1),
        _ => None,
    }
}

/// 전체 판 본문까지 표준편차의 (아래쪽, 위쪽) 허용 폭(µs).
fn full_stdev_a_us(case_id: &str) -> Option<(u64, u64)> {
    match case_id {
        "spread" => Some((300, 300)),
        // 아래 두 줄은 2026-12-07에 전체 판 5번(릴리즈 빌드)을 재어 정했다(verify-timeaxis 조각 B).
        "steady" => Some((300, 300)),
        "over60" => Some((300, 1_100)),
        _ => None,
    }
}

impl Tolerances {
    pub fn for_os(os: &str, kind: Suite) -> Tolerances {
        Tolerances {
            table: match kind {
                Suite::Full | Suite::Print | Suite::Tools => Table::Full,
                Suite::Short => Table::Short,
            },
            b_ms: FULL_B_MS,
            rate_rel: FULL_RATE_REL,
            measured_here: os == "macos",
            edge_margin_ms: default_edge_margin_ms(kind),
        }
    }

    pub fn uniform(a_us: u64, b_ms: u64, rate_rel: f64) -> Tolerances {
        Tolerances {
            table: Table::Uniform(a_us),
            b_ms,
            rate_rel,
            measured_here: true,
            edge_margin_ms: default_edge_margin_ms(Suite::Full),
        }
    }

    /// 초별 평균의 위쪽 여유 A(µs). None = 위쪽은 판정하지 않음.
    pub fn second_mean_a_us(&self, case_id: &str) -> Option<u64> {
        match self.table {
            Table::Uniform(a) => Some(a),
            Table::Full => full_second_mean_a_us(case_id),
            Table::Short => None,
        }
    }

    /// 초별 백분위(p50·p95)의 위쪽 여유 A(ms). None = 위쪽은 판정하지 않음.
    /// 초별 p99는 어느 표에서도 None이다 — 한 초의 p99는 위쪽 표본 몇 개가 정한다.
    pub fn second_pct_a_ms(&self, case_id: &str, stat: Stat) -> Option<u64> {
        if !matches!(stat, Stat::P50 | Stat::P95) {
            return None;
        }
        match self.table {
            Table::Uniform(a) => Some(a.div_ceil(1000)),
            Table::Full => full_second_pct_a_ms(case_id, stat),
            Table::Short => None,
        }
    }

    /// 본문까지 표준편차의 (아래쪽, 위쪽) 허용 폭(µs). None = 판정하지 않음.
    pub fn stdev_a_us(&self, case_id: &str) -> Option<(u64, u64)> {
        match self.table {
            Table::Uniform(a) => Some((a, a)),
            Table::Full => full_stdev_a_us(case_id),
            Table::Short => None,
        }
    }

    pub fn edge_margin_ms(&self) -> u32 {
        self.edge_margin_ms
    }

    pub fn with_edge_margin_ms(mut self, m: u32) -> Tolerances {
        assert!(
            (1..=250).contains(&m),
            "경계 피하기 여유는 1–250ms여야 한다: {m}"
        );
        self.edge_margin_ms = m;
        self
    }

    /// 위쪽 여유 A(마이크로초). None = 이 칸의 위쪽은 판정하지 않음.
    pub fn a_us(&self, case_id: &str, stat: Stat) -> Option<u64> {
        match self.table {
            Table::Uniform(a) => Some(a),
            Table::Full => full_a_us(case_id, stat),
            Table::Short => {
                if stat == Stat::P50 {
                    short_p50_a_us(case_id)
                } else {
                    None
                }
            }
        }
    }

    /// 본문까지 행의 위쪽 여유 A(마이크로초). None = 이 칸의 위쪽은 판정하지 않음.
    pub fn body_a_us(&self, case_id: &str, stat: Stat) -> Option<u64> {
        match self.table {
            Table::Uniform(a) => Some(a),
            Table::Full => full_body_a_us(case_id, stat),
            Table::Short => {
                if stat == Stat::P50 {
                    short_body_p50_a_us(case_id)
                } else {
                    None
                }
            }
        }
    }

    /// 구조 시험의 본문까지 위쪽 여유 A(µs). step이 빈 글자면 run 전체 줄.
    pub fn step_a_us(&self, case_id: &str, step: &str, stat: Stat) -> Option<u64> {
        match self.table {
            Table::Uniform(a) => Some(a),
            Table::Full => full_step_a_us(case_id, step, stat),
            Table::Short => {
                if stat == Stat::P50 {
                    short_step_p50_a_us(case_id, step)
                } else {
                    None
                }
            }
        }
    }

    /// parallel 묶음 시간의 위쪽 여유(ms).
    pub fn group_a_ms(&self, case_id: &str, stat: Stat) -> Option<u64> {
        match self.table {
            Table::Uniform(a) => Some(a.div_ceil(1000)),
            Table::Full => full_group_a_ms(case_id, stat),
            Table::Short => None,
        }
    }

    pub fn b_ms(&self) -> u64 {
        self.b_ms
    }

    pub fn rate_rel(&self) -> f64 {
        self.rate_rel
    }

    pub fn measured_here(&self) -> bool {
        self.measured_here
    }
}
