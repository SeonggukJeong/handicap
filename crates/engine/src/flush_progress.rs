//! 플러셔가 「몇 초까지 다 냈는지」를 알리는 값을 만든다(usage-fixes 2c).
//!
//! 세 플러셔(고정 VU·VU 곡선·open-loop)가 같은 규칙을 쓰도록 한 곳에 둔다.

/// 지금까지 알린 가장 큰 「다 낸 초」를 기억한다.
#[derive(Debug, Default)]
pub(crate) struct FlushProgress {
    sent: Option<i64>,
}

impl FlushProgress {
    /// `now_s`로 `drain_completed`를 한 직후에 부른다 — `now_s - 1`초까지(포함)는 이미
    /// 다 꺼냈다. 이전보다 커진 때만 기억하고 `Some`, 아니면 `None`.
    pub(crate) fn advance(&mut self, now_s: i64) -> Option<i64> {
        let through = now_s.saturating_sub(1);
        if self.sent.is_none_or(|s| through > s) {
            self.sent = Some(through);
            Some(through)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_is_strictly_increasing() {
        let mut p = FlushProgress::default();
        assert_eq!(p.advance(100), Some(99));
        assert_eq!(p.advance(100), None);
        assert_eq!(p.advance(99), None);
        assert_eq!(p.advance(103), Some(102));
    }

    #[test]
    fn advance_saturates() {
        let mut p = FlushProgress::default();
        assert_eq!(p.advance(i64::MIN), Some(i64::MIN));
    }
}
