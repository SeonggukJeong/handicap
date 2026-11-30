//! 응답 시간 기준(`Profile.latency_basis`): 헤더까지 | 본문 다 받을 때까지.
//! 없음 = 헤더까지. 와이어는 `pb::Profile.latency_basis`(0 = 헤더, 1 = 본문, 그 밖 = 헤더).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::latency_stats::{LatencyStats, latency_stats};
use crate::sample::{Sample, SplitHist, decode_row};
use crate::store::Db;
use crate::store::runs::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// 리포트의 `latency_basis` 블록. 기준이 적혔거나 본문까지 행이 하나라도 있는 run에만 붙는다(R13).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LatencyBasisBlock {
    pub selected: LatencyBasis,
    /// 모든 창 행에 본문까지 분포가 있을 때만(`BodyCoverage::Full`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<LatencyBasisStep>>,
}

/// 한 스텝의 두 기준 통계. 표본이 없거나 계산하지 못한 쪽은 `null`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LatencyBasisStep {
    pub step_id: String,
    pub header: Option<BasisStats>,
    pub body: Option<BasisStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BasisStats {
    /// 그 표본의 요청 수(분포의 건수).
    pub count: u64,
    #[serde(flatten)]
    pub stats: LatencyStats,
}

fn basis_stats(acc: SplitHist<'static>, sample: Sample) -> Option<BasisStats> {
    let h = acc.into_hist(sample)?;
    let stats = latency_stats(&h)?;
    Some(BasisStats {
        count: h.len(),
        stats,
    })
}

/// 스텝마다 (헤더까지, 본문까지) 누적.
type StepAcc = BTreeMap<String, (SplitHist<'static>, SplitHist<'static>)>;

/// 구간마다(`None` = 전체, `Some((lo, hi))` = `lo <= ts_second < hi`) 스텝별 두 기준 통계를 한 번의 읽기로 낸다.
/// 반환 = `scopes`와 같은 순서, 각 구간 안은 `step_id` 순. 본문까지 행이 있는 창만 읽는다(`JOIN`).
/// 행은 스트림으로 한 행씩 읽어 구간·스텝·기준별 분포에 합치고 버린다 — 메모리는 스텝 수에 비례한다(R14).
/// 행마다 실패 BLOB을 함께 디코드한다. 디코드하지 못한 행은 분포에서 빠진다(그 스텝은 건수가 없어도 목록에 남는다).
pub async fn basis_step_stats(
    db: &Db,
    run_id: &str,
    scopes: &[Option<(i64, i64)>],
    sample: Sample,
) -> sqlx::Result<Vec<Vec<LatencyBasisStep>>> {
    use futures::TryStreamExt;
    let mut accs: Vec<StepAcc> = scopes.iter().map(|_| BTreeMap::new()).collect();
    let mut stream = sqlx::query(
        "SELECT m.ts_second AS ts_second, m.step_id AS step_id, \
                m.hdr_histogram AS h_all, m.failed_hdr_histogram AS h_failed, \
                b.hdr_histogram AS b_all, b.failed_hdr_histogram AS b_failed \
         FROM run_metrics m JOIN run_metrics_body b \
           ON b.run_id = m.run_id AND b.ts_second = m.ts_second \
          AND b.step_id = m.step_id AND b.worker_id = m.worker_id \
         WHERE m.run_id = ?",
    )
    .bind(run_id)
    .fetch(db);
    while let Some(r) = stream.try_next().await? {
        let ts: i64 = r.try_get("ts_second")?;
        let step_id: &str = r.try_get("step_id")?;
        let h_all: &[u8] = r.try_get("h_all")?;
        let h_failed: Option<&[u8]> = r.try_get("h_failed")?;
        let b_all: &[u8] = r.try_get("b_all")?;
        let b_failed: Option<&[u8]> = r.try_get("b_failed")?;
        let mut header: Option<Option<_>> = None;
        let mut body: Option<Option<_>> = None;
        for (scope, acc) in scopes.iter().zip(accs.iter_mut()) {
            if scope.is_some_and(|(lo, hi)| ts < lo || ts >= hi) {
                continue;
            }
            if !acc.contains_key(step_id) {
                acc.insert(step_id.to_owned(), Default::default());
            }
            let Some((h_acc, b_acc)) = acc.get_mut(step_id) else {
                continue;
            };
            if let Some(d) = header.get_or_insert_with(|| decode_row(h_all, h_failed)) {
                h_acc.add(d, None);
            }
            if let Some(d) = body.get_or_insert_with(|| decode_row(b_all, b_failed)) {
                b_acc.add(d, None);
            }
        }
    }
    Ok(accs
        .into_iter()
        .map(|acc| {
            acc.into_iter()
                .map(|(step_id, (h, b))| LatencyBasisStep {
                    step_id,
                    header: basis_stats(h, sample),
                    body: basis_stats(b, sample),
                })
                .collect()
        })
        .collect())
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
