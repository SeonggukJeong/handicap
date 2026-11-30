//! 응답 시간 기준(`Profile.latency_basis`): 헤더까지 | 본문 다 받을 때까지.
//! 없음 = 헤더까지. 와이어는 `pb::Profile.latency_basis`(0 = 헤더, 1 = 본문, 그 밖 = 헤더).

use serde::Serialize;

use crate::store::runs::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LatencyBasis {
    Header,
    Body,
}

impl LatencyBasis {
    pub fn parse(s: &str) -> Option<LatencyBasis> {
        match s {
            "header" => Some(LatencyBasis::Header),
            "body" => Some(LatencyBasis::Body),
            _ => None,
        }
    }

    /// 프로필의 기준. 없음·알 수 없는 값은 헤더까지.
    pub fn of(profile: &Profile) -> LatencyBasis {
        profile
            .latency_basis
            .as_deref()
            .and_then(LatencyBasis::parse)
            .unwrap_or(LatencyBasis::Header)
    }

    pub fn from_wire(v: u32) -> LatencyBasis {
        if v == 1 {
            LatencyBasis::Body
        } else {
            LatencyBasis::Header
        }
    }

    pub fn to_wire(self) -> u32 {
        match self {
            LatencyBasis::Header => 0,
            LatencyBasis::Body => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_only_the_two_names() {
        assert_eq!(LatencyBasis::parse("header"), Some(LatencyBasis::Header));
        assert_eq!(LatencyBasis::parse("body"), Some(LatencyBasis::Body));
        assert_eq!(LatencyBasis::parse("ttfb"), None);
        assert_eq!(LatencyBasis::parse(""), None);
        assert_eq!(LatencyBasis::parse("Body"), None);
    }

    #[test]
    fn of_reads_profile_field_unknown_or_absent_is_header() {
        let base: Profile = serde_json::from_value(serde_json::json!({})).unwrap();
        let cases: [(Option<&str>, LatencyBasis); 4] = [
            (None, LatencyBasis::Header),
            (Some("header"), LatencyBasis::Header),
            (Some("body"), LatencyBasis::Body),
            (Some("ttfb"), LatencyBasis::Header),
        ];
        for (field, want) in cases {
            let p = Profile {
                latency_basis: field.map(str::to_string),
                ..base.clone()
            };
            assert_eq!(LatencyBasis::of(&p), want, "latency_basis = {field:?}");
        }
    }

    #[test]
    fn wire_round_trip() {
        for b in [LatencyBasis::Header, LatencyBasis::Body] {
            assert_eq!(LatencyBasis::from_wire(b.to_wire()), b);
        }
        assert_eq!(LatencyBasis::Body.to_wire(), 1);
        assert_eq!(LatencyBasis::Header.to_wire(), 0);
        assert_eq!(LatencyBasis::from_wire(2), LatencyBasis::Header);
        assert_eq!(LatencyBasis::from_wire(u32::MAX), LatencyBasis::Header);
    }

    #[test]
    fn serializes_as_lowercase_names() {
        assert_eq!(
            serde_json::to_string(&LatencyBasis::Header).unwrap(),
            "\"header\""
        );
        assert_eq!(
            serde_json::to_string(&LatencyBasis::Body).unwrap(),
            "\"body\""
        );
    }
}
