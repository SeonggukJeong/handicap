use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    Responded,
    ClosedBeforeResponse,
    ClosedDuringBody,
    OutOfProtocol,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub seq: u64,
    pub first_on_conn: bool,
    pub t_read: Instant,
    /// 응답 헤더를 쓰기 직전.
    pub t_head: Option<Instant>,
    /// 본문 마지막 조각을 쓰기 직전.
    pub t_last: Option<Instant>,
    /// 응답을 쓰지 않았으면 0.
    pub status: u16,
    pub body_bytes: u64,
    pub ending: Ending,
}

impl Record {
    /// t_head − t_read (마이크로초).
    pub fn head_us(&self) -> Option<u64> {
        self.t_head.map(|h| micros(h.duration_since(self.t_read)))
    }

    /// t_last − t_head (마이크로초).
    pub fn body_us(&self) -> Option<u64> {
        match (self.t_head, self.t_last) {
            (Some(h), Some(l)) => Some(micros(l.duration_since(h))),
            _ => None,
        }
    }
}

fn micros(d: std::time::Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

#[derive(Clone, Debug, Default)]
pub struct CaseLog {
    pub records: Vec<Record>,
    pub overflowed: bool,
}
