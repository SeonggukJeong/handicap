//! 응답 본문 검사의 공용 판정기 모음 (ADR-0071). 부하 run의 `assert` 본문 줄과 운영 모니터 칸 조건이 같이 쓴다.

pub mod number;

#[cfg(test)]
mod tests {}
