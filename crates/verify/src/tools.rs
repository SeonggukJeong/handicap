//! 도구 견주기(verify-tools)의 순수 부분 — 도구 종류, 돌리는 차례, 값 묶음, 정답 서버 기록에서 낸 정답,
//! 비교 줄과 「Handicap의 차이가 가장 큼」 표시.

use crate::compare::{self, Unit};
use crate::record::{CaseLog, Ending};
use crate::stats::{TruthStats, truth_stats};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Handicap,
    K6,
    JMeter,
}

impl ToolKind {
    /// `raw.json`에 싣는 이름.
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Handicap => "handicap",
            ToolKind::K6 => "k6",
            ToolKind::JMeter => "jmeter",
        }
    }

    /// 터미널·보고서에 싣는 이름.
    pub fn title(self) -> &'static str {
        match self {
            ToolKind::Handicap => "Handicap",
            ToolKind::K6 => "k6",
            ToolKind::JMeter => "JMeter",
        }
    }

    /// 도구가 응답 시간을 적는 가장 작은 단위(µs). 0이면 µs 아래까지 적는다.
    pub fn resolution_us(self) -> f64 {
        match self {
            ToolKind::Handicap | ToolKind::K6 => 0.0,
            ToolKind::JMeter => 1000.0,
        }
    }

    /// 정답 서버 기록을 시험 안에서 구분하는 열쇠.
    pub fn case_key(self, id: &str) -> String {
        match self {
            ToolKind::Handicap => id.to_string(),
            ToolKind::K6 => format!("{id}-k6"),
            ToolKind::JMeter => format!("{id}-jmeter"),
        }
    }
}

pub const ALL_TOOLS: [ToolKind; 3] = [ToolKind::Handicap, ToolKind::K6, ToolKind::JMeter];

/// `tools`를 `position % tools.len()`칸 왼쪽으로 돌린다.
pub fn order_for(position: usize, tools: &[ToolKind]) -> Vec<ToolKind> {
    if tools.is_empty() {
        return Vec::new();
    }
    let mut v = tools.to_vec();
    v.rotate_left(position % tools.len());
    v
}

/// 최소·평균·p50·p90·p95·p99·최대(µs).
#[derive(Clone, Debug, PartialEq)]
pub enum Lat {
    Stats([f64; 7]),
    NotApplicable,
}

/// `codes` = [200, 404, 500, 응답 없음(0), 그 밖].
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub requests: f64,
    pub codes: [f64; 5],
    pub body: Lat,
    pub header: Lat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Truth {
    pub requests: u64,
    pub codes: [u64; 5],
    pub body: TruthStats,
    pub header: TruthStats,
    pub error_responses: u64,
    pub new_conn_requests: u64,
}

pub const NO_ANSWER_REASON: &str = "정답 기록에 응답이 없음";

/// 기록에서 정답을 낸다. 본문까지·헤더까지 표본 가운데 하나라도 0건이면 Err.
pub fn truth_of(log: &CaseLog) -> Result<Truth, &'static str> {
    let all: Vec<&crate::record::Record> = log.records.iter().collect();
    let mut codes = [0u64; 5];
    for (code, n) in compare::truth_codes(&all) {
        let slot = match code {
            200 => 0,
            404 => 1,
            500 => 2,
            0 => 3,
            _ => 4,
        };
        codes[slot] += n;
    }
    let sample: Vec<&&crate::record::Record> = all
        .iter()
        .filter(|r| compare::in_sample_record(r, "all"))
        .collect();
    let body = truth_stats(
        sample
            .iter()
            .filter_map(|r| compare::capped_last_us(r))
            .collect(),
    )
    .ok_or(NO_ANSWER_REASON)?;
    let header = truth_stats(
        sample
            .iter()
            .filter_map(|r| r.head_us().map(compare::capped))
            .collect(),
    )
    .ok_or(NO_ANSWER_REASON)?;
    let error_responses = log
        .records
        .iter()
        .filter(|r| match r.ending {
            Ending::Responded => r.status >= 400,
            Ending::ClosedBeforeResponse => true,
            Ending::ClosedDuringBody | Ending::OutOfProtocol => false,
        })
        .count() as u64;
    Ok(Truth {
        requests: log.records.len() as u64,
        codes,
        body,
        header,
        error_responses,
        new_conn_requests: log.records.iter().filter(|r| r.first_on_conn).count() as u64,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum CellState {
    Value { truth: f64, measured: f64 },
    NotApplicable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub tool: ToolKind,
    pub state: CellState,
}

/// 줄이 속한 무리 — 건수 줄 → 본문까지 응답 시간 → 헤더까지 응답 시간 차례.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowGroup {
    Count,
    Body,
    Header,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolRow {
    pub label: String,
    pub group: RowGroup,
    pub unit: Unit,
    pub cells: Vec<Cell>,
    pub handicap_largest: Option<bool>,
}

impl ToolRow {
    /// 무리 이름을 뗀 줄 이름(`본문까지 최소` → `최소`). 건수 줄은 그대로.
    pub fn short_label(&self) -> &str {
        let prefix = match self.group {
            RowGroup::Count => return &self.label,
            RowGroup::Body => "본문까지 ",
            RowGroup::Header => "헤더까지 ",
        };
        self.label.strip_prefix(prefix).unwrap_or(&self.label)
    }
}

#[derive(Clone, Debug)]
pub struct Side {
    pub tool: ToolKind,
    pub truth: Truth,
    pub values: Values,
}

const CODE_LABELS: [&str; 5] = [
    "상태 코드 200",
    "상태 코드 404",
    "상태 코드 500",
    "응답 없음(상태 0)",
    "그 밖의 상태 코드",
];
const STAT_NAMES: [&str; 7] = ["최소", "평균", "p50", "p90", "p95", "p99", "최대"];

fn stat_array(t: &TruthStats) -> [f64; 7] {
    [
        t.min_us, t.mean_us, t.p50_us, t.p90_us, t.p95_us, t.p99_us, t.max_us,
    ]
    .map(|v| v as f64)
}

/// 칸마다 (정답, 값)을 내는 줄 하나를 만든다. 값이 없으면 `NotApplicable`.
fn make_row(
    label: String,
    group: RowGroup,
    unit: Unit,
    sides: &[Side],
    complete: bool,
    pick: impl Fn(&Side) -> Option<(f64, f64)>,
) -> ToolRow {
    let cells: Vec<Cell> = ALL_TOOLS
        .iter()
        .filter_map(|&tool| {
            let s = sides.iter().find(|s| s.tool == tool)?;
            let state = match pick(s) {
                Some((truth, measured)) => CellState::Value { truth, measured },
                None => CellState::NotApplicable,
            };
            Some(Cell { tool, state })
        })
        .collect();
    let handicap_largest = if complete {
        largest_mark(&cells, unit)
    } else {
        None
    };
    ToolRow {
        label,
        group,
        unit,
        cells,
        handicap_largest,
    }
}

fn largest_mark(cells: &[Cell], unit: Unit) -> Option<bool> {
    let (h_truth, h_diff) = cells.iter().find_map(|c| match (c.tool, &c.state) {
        (ToolKind::Handicap, CellState::Value { truth, measured }) => {
            Some((*truth, (measured - truth).abs()))
        }
        _ => None,
    })?;
    let mut any = false;
    let mut largest = true;
    for c in cells.iter().filter(|c| c.tool != ToolKind::Handicap) {
        if let CellState::Value { truth, measured } = &c.state {
            any = true;
            let t_diff = (measured - truth).abs();
            let beats = match unit {
                Unit::Count => h_diff > t_diff,
                Unit::Micros => h_diff > t_diff + h_truth * 0.001 + 1.0 + c.tool.resolution_us(),
                Unit::Millis | Unit::PerSec | Unit::Seconds => return None,
            };
            largest &= beats;
        }
    }
    any.then_some(largest)
}

/// `sides` = 이 시험에서 끝까지 돈 도구. `complete` = 돌리기로 한 도구가 모두 끝까지 돌았다.
pub fn build_rows(sides: &[Side], complete: bool) -> Vec<ToolRow> {
    let mut rows = vec![make_row(
        "요청 수".to_string(),
        RowGroup::Count,
        Unit::Count,
        sides,
        complete,
        |s| Some((s.truth.requests as f64, s.values.requests)),
    )];
    for (i, label) in CODE_LABELS.iter().enumerate() {
        let all_zero = sides
            .iter()
            .all(|s| s.truth.codes[i] == 0 && s.values.codes[i] == 0.0);
        if all_zero {
            continue;
        }
        rows.push(make_row(
            (*label).to_string(),
            RowGroup::Count,
            Unit::Count,
            sides,
            complete,
            |s| Some((s.truth.codes[i] as f64, s.values.codes[i])),
        ));
    }
    for (basis, is_body, group) in [
        ("본문까지", true, RowGroup::Body),
        ("헤더까지", false, RowGroup::Header),
    ] {
        for (i, stat) in STAT_NAMES.iter().enumerate() {
            rows.push(make_row(
                format!("{basis} {stat}"),
                group,
                Unit::Micros,
                sides,
                complete,
                |s| {
                    let (t, lat) = if is_body {
                        (&s.truth.body, &s.values.body)
                    } else {
                        (&s.truth.header, &s.values.header)
                    };
                    match lat {
                        Lat::Stats(v) => Some((stat_array(t)[i], v[i])),
                        Lat::NotApplicable => None,
                    }
                },
            ));
        }
    }
    rows
}

const MAX_VERSION_LEN: usize = 32;

/// 글자의 앞 4,096바이트에서 숫자와 점으로 된 첫 `N.N.N`(32바이트를 넘으면 None).
pub fn first_version(text: &[u8]) -> Option<String> {
    let t = &text[..text.len().min(4096)];
    let digits = |from: usize| t[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut i = 0;
    while i < t.len() {
        if !t[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let a = digits(i);
        let mut end = i + a;
        let mut ok = true;
        for _ in 0..2 {
            if t.get(end) != Some(&b'.') {
                ok = false;
                break;
            }
            let d = digits(end + 1);
            if d == 0 {
                ok = false;
                break;
            }
            end += 1 + d;
        }
        if ok {
            // 보고서에 싣는 글이라 길이를 막는다: 32바이트를 넘으면 판 번호로 보지 않는다.
            if end - i > MAX_VERSION_LEN {
                return None;
            }
            return Some(String::from_utf8_lossy(&t[i..end]).into_owned());
        }
        i += a;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(tool: ToolKind, truth: f64, measured: f64) -> Cell {
        Cell {
            tool,
            state: CellState::Value { truth, measured },
        }
    }

    #[test]
    fn largest_mark_only_for_units_tool_rows_use() {
        let cells = [
            cell(ToolKind::Handicap, 100.0, 150.0),
            cell(ToolKind::K6, 100.0, 100.0),
        ];
        assert_eq!(largest_mark(&cells, Unit::Count), Some(true));
        for unit in [Unit::Millis, Unit::PerSec, Unit::Seconds] {
            assert_eq!(largest_mark(&cells, unit), None, "{unit:?}");
        }
    }
}
