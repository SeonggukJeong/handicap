/// run의 응답 시간 기준. 판정·대표 숫자가 어느 분포를 따르는지 정한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LatencyBasis {
    /// 보내기 시작부터 응답 헤더를 받을 때까지.
    #[default]
    Header,
    /// 보내기 시작부터 본문을 다 받을 때까지.
    Body,
}

impl LatencyBasis {
    /// 두 값 가운데 이 기준의 값을 고른다.
    pub fn pick(self, header_us: u64, body_us: u64) -> u64 {
        match self {
            LatencyBasis::Header => header_us,
            LatencyBasis::Body => body_us,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_header() {
        assert_eq!(LatencyBasis::default(), LatencyBasis::Header);
    }

    #[test]
    fn pick_chooses_by_basis() {
        assert_eq!(LatencyBasis::Header.pick(1, 2), 1);
        assert_eq!(LatencyBasis::Body.pick(1, 2), 2);
    }
}
