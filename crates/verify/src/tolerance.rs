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

// 아래 값은 Task 6의 실측으로 바뀌기 전까지의 초기값이다.
const FULL_A_US: u64 = 2_000;
const SHORT_P50_A_US: u64 = 100_000;

impl Tolerances {
    pub fn for_os(os: &str, kind: Suite) -> Tolerances {
        Tolerances {
            table: match kind {
                Suite::Full => Table::Full,
                Suite::Short => Table::Short,
            },
            b_ms: 5,
            rate_rel: 0.02,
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
            Table::Full => {
                if stat == Stat::Max || case_id == "timeout" || case_id == "conn_close" {
                    None
                } else {
                    Some(FULL_A_US)
                }
            }
            Table::Short => {
                if stat == Stat::P50 && (case_id == "fixed" || case_id == "errors") {
                    Some(SHORT_P50_A_US)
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
