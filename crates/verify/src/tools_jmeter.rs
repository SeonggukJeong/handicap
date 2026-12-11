//! 도구 견주기에서 JMeter에만 매인 부분 — 계획 파일 글자 만들기, 띄우는 인자, 물려주지 않을 환경 변수,
//! 결과 파일(JTL, CSV)을 값 묶음으로 읽기. JMeter를 띄우는 일은 여기서 하지 않는다.

use std::net::SocketAddr;

use crate::driver::MAX_BODY;
use crate::stats::truth_stats;
use crate::tools::{Lat, Values};
use crate::tools_k6::{Load, UNREADABLE, safe_key};

pub const PLAN_NAME: &str = "plan.jmx";
pub const RESULT_NAME: &str = "result.jtl";
pub const LOG_NAME: &str = "jmeter.log";
pub const JMETER_ARGS: [&str; 11] = [
    "-n",
    "-t",
    PLAN_NAME,
    "-l",
    RESULT_NAME,
    "-j",
    LOG_NAME,
    "-Jjmeter.save.saveservice.output_format=csv",
    "-Jjmeter.save.saveservice.print_field_names=true",
    "-Jjmeterengine.nongui.port=0",
    "-Jjmeterengine.force.system.exit=true",
];
pub const VERSION_ARGS: [&str; 3] = ["--version", "-j", LOG_NAME];
/// 이 글자로 시작하는 이름의 환경 변수는 JMeter에 물려주지 않는다.
pub const JMETER_DROP_ENV: [&str; 10] = [
    "JMETER_",
    "JVM_ARGS",
    "HEAP",
    "GC_ALGO",
    "VERBOSE_GC",
    "JAVA9_OPTS",
    "RUN_IN_DOCKER",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVA_OPTIONS",
];
/// PATH에서 찾을 이름.
#[cfg(windows)]
pub const JMETER_NAME: &str = "jmeter.bat";
#[cfg(not(windows))]
pub const JMETER_NAME: &str = "jmeter";

const VUS_PLAN: &str = include_str!("jmeter_vus.jmx");
const RATE_PLAN: &str = include_str!("jmeter_rate.jmx");

/// 정답 서버의 `/t/<case_key>`를 `Load`대로 두드리는 JMeter 계획 파일.
/// `Load::Rate`의 `slots`는 쓰지 않는다 — JMeter의 도착 수 고정에는 동시 실행 수의 상한이 없다.
pub fn plan(addr: SocketAddr, case_key: &str, load: Load) -> String {
    let (template, threads, rps, secs) = match load {
        Load::Vus { vus, secs } => (VUS_PLAN, vus, 0, secs),
        Load::Rate { rps, secs, .. } => (RATE_PLAN, 0, rps, secs),
    };
    template
        .replace("{HOST}", &addr.ip().to_string())
        .replace("{PORT}", &addr.port().to_string())
        .replace("{KEY}", &safe_key(case_key))
        .replace("{THREADS}", &threads.to_string())
        .replace("{RPS}", &rps.to_string())
        .replace("{SECS}", &secs.to_string())
}

pub const MAX_JTL_ROWS: usize = 2_000_000;

const MAX_CAPTURED: usize = 64;

/// 한 칸씩 흘려 읽는 CSV 읽개 — 머리글의 이름과 데이터 줄의 두 칸(`elapsed`·`responseCode`)만 붙든다.
struct Reader {
    header: bool,
    names: Vec<Vec<u8>>,
    elapsed_at: usize,
    code_at: usize,
    field: usize,
    cell: Vec<u8>,
    elapsed: Vec<u8>,
    code: Vec<u8>,
    rows: usize,
    samples: Vec<u64>,
    codes: [f64; 5],
}

impl Reader {
    fn new() -> Self {
        Reader {
            header: true,
            names: Vec::new(),
            elapsed_at: usize::MAX,
            code_at: usize::MAX,
            field: 0,
            cell: Vec::new(),
            elapsed: Vec::new(),
            code: Vec::new(),
            rows: 0,
            samples: Vec::new(),
            codes: [0.0; 5],
        }
    }

    fn wanted(&self) -> bool {
        self.header || self.field == self.elapsed_at || self.field == self.code_at
    }

    fn push(&mut self, b: u8) {
        if self.wanted() && self.cell.len() < MAX_CAPTURED {
            self.cell.push(b);
        }
    }

    fn end_field(&mut self) {
        let cell = std::mem::take(&mut self.cell);
        if self.header {
            self.names.push(cell);
        } else if self.field == self.elapsed_at {
            self.elapsed = cell;
        } else if self.field == self.code_at {
            self.code = cell;
        }
        self.field += 1;
    }

    fn end_row(&mut self) -> Result<(), &'static str> {
        self.end_field();
        let fields = self.field;
        self.field = 0;
        if self.header {
            self.header = false;
            self.elapsed_at = unique_position(&self.names, b"elapsed")?;
            self.code_at = unique_position(&self.names, b"responseCode")?;
            self.names = Vec::new();
            return Ok(());
        }
        self.rows += 1;
        if self.rows > MAX_JTL_ROWS || fields <= self.elapsed_at.max(self.code_at) {
            return Err(UNREADABLE);
        }
        let ms = digits_value(&self.elapsed).ok_or(UNREADABLE)?;
        let us = ms.checked_mul(1000).ok_or(UNREADABLE)?;
        match digits_value(&self.code).filter(|c| (100..=599).contains(c)) {
            Some(code) => {
                let slot = match code {
                    200 => 0,
                    404 => 1,
                    500 => 2,
                    _ => 4,
                };
                self.codes[slot] += 1.0;
                self.samples.push(us);
            }
            None => self.codes[3] += 1.0,
        }
        Ok(())
    }
}

fn unique_position(names: &[Vec<u8>], want: &[u8]) -> Result<usize, &'static str> {
    let mut found = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.as_slice() == want)
        .map(|(i, _)| i);
    match (found.next(), found.next()) {
        (Some(i), None) => Ok(i),
        _ => Err(UNREADABLE),
    }
}

/// ASCII 숫자만으로 된 비지 않은 글자의 값. 넘치면 None.
fn digits_value(text: &[u8]) -> Option<u64> {
    if text.is_empty() || !text.iter().all(u8::is_ascii_digit) {
        return None;
    }
    text.iter().try_fold(0u64, |acc, d| {
        acc.checked_mul(10)?.checked_add(u64::from(d - b'0'))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Plain,
    Quoted,
    QuoteSeen,
}

/// JTL(CSV) → 값 묶음(응답 시간은 µs로). 읽지 못하면 Err(UNREADABLE).
pub fn parse_jtl(bytes: &[u8]) -> Result<Values, &'static str> {
    if bytes.len() > MAX_BODY {
        return Err(UNREADABLE);
    }
    let mut r = Reader::new();
    let mut state = State::Plain;
    let mut at_field_start = true;
    let mut row_has_content = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        match state {
            State::Quoted => {
                if b == b'"' {
                    state = State::QuoteSeen;
                } else {
                    r.push(b);
                }
            }
            State::Plain | State::QuoteSeen => match b {
                b'"' if state == State::QuoteSeen => {
                    r.push(b'"');
                    state = State::Quoted;
                }
                b'"' if at_field_start => {
                    state = State::Quoted;
                    row_has_content = true;
                    at_field_start = false;
                }
                b',' => {
                    r.end_field();
                    state = State::Plain;
                    at_field_start = true;
                    row_has_content = true;
                }
                b'\n' => {
                    if row_has_content {
                        r.end_row()?;
                    }
                    state = State::Plain;
                    at_field_start = true;
                    row_has_content = false;
                }
                b'\r' if bytes.get(i) == Some(&b'\n') => {}
                _ => {
                    r.push(b);
                    state = State::Plain;
                    at_field_start = false;
                    row_has_content = true;
                }
            },
        }
    }
    if state == State::Quoted {
        return Err(UNREADABLE);
    }
    if row_has_content {
        r.end_row()?;
    }

    let stats = truth_stats(r.samples).ok_or(UNREADABLE)?;
    Ok(Values {
        requests: r.rows as f64,
        codes: r.codes,
        body: Lat::Stats(
            [
                stats.min_us,
                stats.mean_us,
                stats.p50_us,
                stats.p90_us,
                stats.p95_us,
                stats.p99_us,
                stats.max_us,
            ]
            .map(|v| v as f64),
        ),
        header: Lat::NotApplicable,
    })
}
