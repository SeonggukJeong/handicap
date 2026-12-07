use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    Responded,
    ClosedBeforeResponse,
    ClosedDuringBody,
    OutOfProtocol,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    /// 경로의 스텝 이름. 없으면 빈 글자.
    pub step: String,
    pub v: Option<u32>,
    pub i: Option<u32>,
    pub l: Option<u32>,
    /// 64자까지.
    pub k: Option<String>,
    /// 경로·쿼리를 규칙대로 읽지 못함.
    pub broken: bool,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub seq: u64,
    pub first_on_conn: bool,
    pub t_read: Instant,
    /// 요청을 다 읽은 때의 UNIX 마이크로초.
    pub wall_read_us: u64,
    /// 응답을 쓰기 직전의 UNIX 마이크로초. 한 번에 쓰는 응답과 끝까지 보낸 응답은 마지막 조각을
    /// 쓰기 직전(`t_last` 자리), 본문 도중 끊긴 응답은 머리를 쓰기 직전. 응답을 쓰지 못했으면 None.
    pub wall_sent_us: Option<u64>,
    /// 응답을 다 쓴 직후의 UNIX 마이크로초. 응답을 쓰지 못했으면 None.
    pub wall_after_us: Option<u64>,
    /// 응답 헤더를 쓰기 직전.
    pub t_head: Option<Instant>,
    /// 본문 마지막 조각을 쓰기 직전.
    pub t_last: Option<Instant>,
    /// 응답을 쓰지 않았으면 0.
    pub status: u16,
    pub body_bytes: u64,
    pub ending: Ending,
    pub tags: Tags,
    /// 동작이 정한 응답 종류 표시.
    pub mark: u8,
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
