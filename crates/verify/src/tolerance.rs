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
        _ => return None,
    };
    let at = match stat {
        Stat::Min => 0,
        Stat::Mean => 1,
        Stat::P50 => 2,
        Stat::P90 => 3,
        Stat::P95 => 4,
        Stat::P99 => 5,
        Stat::Max => return None,
    };
    Some(row[at])
}

/// 짧은 판 p50 위쪽 여유 A(µs).
fn short_p50_a_us(case_id: &str) -> Option<u64> {
    match case_id {
        "fixed" => Some(16_000),
        "errors" => Some(14_000),
        _ => None,
    }
}

impl Tolerances {
    pub fn for_os(os: &str, kind: Suite) -> Tolerances {
        Tolerances {
            table: match kind {
                Suite::Full => Table::Full,
                Suite::Short => Table::Short,
            },
            b_ms: FULL_B_MS,
            rate_rel: FULL_RATE_REL,
            measured_here: os == "macos",
        }
    }

    pub fn uniform(a_us: u64, b_ms: u64, rate_rel: f64) -> Tolerances {
        Tolerances {
            table: Table::Uniform(a_us),
            b_ms,
            rate_rel,
            measured_here: true,
        }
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
