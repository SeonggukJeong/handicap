//! 응답 시간 표본 계산의 단일 지점: 통과한 요청(전체 − 실패)·실패한 요청·모든 요청.
//!
//! 저장된 행은 전체 분포와(워커가 나눠 보낸 경우) 실패한 요청의 분포를 가진다.
//! 통과 분포는 합쳐진 전체에서 합쳐진 실패를 빼서 구한다. 뺄 수 없으면(있을 수 없는 상태)
//! 행 단위로 다시 계산하고, 그래도 안 되는 행만 버린다.

use std::borrow::Cow;
use std::sync::OnceLock;

use handicap_engine::percentiles::decode_hdr;
use hdrhistogram::Histogram;
use serde::{Deserialize, Serialize};

use crate::store::metrics::WindowWithHdr;

const LOW: u64 = 1;
const HIGH: u64 = 60_000_000;
const SIGFIG: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Sample {
    Passed,
    Failed,
    #[default]
    All,
}

/// 리포트가 응답 시간을 어느 표본으로 계산했는지. `default`는 요청이 없을 때의 표본, `split`은 나눌 수 있는 run인지.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SampleBlock {
    pub selected: Sample,
    pub default: Sample,
    pub split: bool,
}

/// 모든 행에 실패 칸이 있어야(NULL 없음) 나눌 수 있다. 빈 목록은 나눌 수 없다.
pub fn run_is_split(rows: &[WindowWithHdr]) -> bool {
    !rows.is_empty() && rows.iter().all(|r| r.failed_hdr_histogram.is_some())
}

fn empty_hist() -> Histogram<u64> {
    Histogram::new_with_bounds(LOW, HIGH, SIGFIG).expect("fixed bounds are valid")
}

/// 고정 범위 분포(`empty_hist`)에 `add`가 받아 주는 가장 큰 `max()`.
/// `add`는 원본의 `max()`만 이 값과 견준다(원본의 `high()`는 보지 않는다).
fn fixed_top() -> u64 {
    static TOP: OnceLock<u64> = OnceLock::new();
    *TOP.get_or_init(|| {
        empty_hist()
            .iter_all()
            .last()
            .map_or(HIGH, |v| v.value_iterated_to())
    })
}

fn fits_fixed_range(h: &Histogram<u64>) -> bool {
    h.is_empty() || h.max() <= fixed_top()
}

#[derive(Debug)]
pub struct DecodedRow {
    pub all: Histogram<u64>,
    /// 실패한 요청의 분포. 실패 칸을 읽지 않았거나 비어 있으면 None.
    pub failed: Option<Histogram<u64>>,
}

/// 한 행을 한 번 디코드한다. None = 그 행을 버린다(전체 BLOB이 깨졌거나, 실패 BLOB이 비어 있지 않은데 깨졌다).
/// `failed`에 None을 넘기면 실패 칸을 읽지 않는다(나눌 수 없는 run).
pub fn decode_row(all: &[u8], failed: Option<&[u8]>) -> Option<DecodedRow> {
    let all = decode_hdr(all).ok()?.unwrap_or_else(empty_hist);
    if !fits_fixed_range(&all) {
        return None;
    }
    let failed = match failed {
        None => None,
        Some(b) => {
            let h = decode_hdr(b).ok()?;
            if h.as_ref().is_some_and(|h| !fits_fixed_range(h)) {
                return None;
            }
            h
        }
    };
    Some(DecodedRow { all, failed })
}

/// 행의 (전체 BLOB, 실패 BLOB). `SplitHist::add`의 `raw`다.
pub type RawBlobs<'a> = (&'a [u8], &'a [u8]);

/// 창 행 하나를 풀어 `SplitHist::add`의 인자 둘을 만든다. `split`이 아니면 실패 칸을 읽지 않고,
/// BLOB 짝은 실패 표본이 있는 행에만 붙는다. None = 못 푸는 행.
pub fn decode_split<'a>(
    all: &'a [u8],
    failed: Option<&'a [u8]>,
    split: bool,
) -> Option<(DecodedRow, Option<RawBlobs<'a>>)> {
    let failed = failed.filter(|_| split);
    let row = decode_row(all, failed)?;
    let raw = match (&row.failed, failed) {
        (Some(f), Some(blob)) if !f.is_empty() => Some((all, blob)),
        _ => None,
    };
    Some((row, raw))
}

#[derive(Debug)]
pub enum Resolved<'a> {
    /// 표본이 1개 이상
    Hist(Cow<'a, Histogram<u64>>),
    /// 행은 계산됐는데 그 표본에 해당하는 요청이 없다
    Empty,
    /// 계산된 행이 하나도 없다
    Broken,
}

impl Resolved<'_> {
    pub fn hist(&self) -> Option<&Histogram<u64>> {
        match self {
            Resolved::Hist(c) => Some(c),
            _ => None,
        }
    }

    pub fn is_empty_sample(&self) -> bool {
        matches!(self, Resolved::Empty)
    }
}

fn merge(slot: &mut Option<Histogram<u64>>, h: &Histogram<u64>) {
    slot.get_or_insert_with(empty_hist)
        .add(h)
        .expect("row histograms are within the fixed bounds");
}

/// `a − b`를 복사본에서 계산한다. `subtract`는 실패해도 이미 뺀 부분을 남기므로 원본에는 쓰지 않는다.
fn subtracted(a: &Histogram<u64>, b: &Histogram<u64>) -> Option<Histogram<u64>> {
    let mut c = a.clone();
    c.subtract(b).ok()?;
    Some(c)
}

/// 한 누적 자리(초·스텝 창, 스텝, 워커, 전체). `'r` = 행 BLOB의 수명.
#[derive(Default)]
pub struct SplitHist<'r> {
    all: Option<Histogram<u64>>,
    failed: Option<Histogram<u64>>,
    fed: bool,
    clean_rows: usize,
    fail_rows: Vec<(&'r [u8], &'r [u8])>,
    /// 실패 표본이 있는데 `raw`를 받지 못한 행의 수.
    rows_without_raw: usize,
}

impl<'r> SplitHist<'r> {
    /// 디코드된 행을 합친다. `raw`는 그 행에 실패 표본이 있을 때만 (전체 BLOB, 실패 BLOB)을 넘긴다.
    /// 실패 표본은 `raw`와 상관없이 실패 분포에 합쳐진다. `raw` 없이 들어온 실패 행은 행 단위로
    /// 다시 계산할 수 없으므로, 합친 분포끼리 빼기가 실패하면 이 자리의 통과 표본은 `Broken`이다.
    pub fn add(&mut self, row: &DecodedRow, raw: Option<(&'r [u8], &'r [u8])>) {
        self.fed = true;
        merge(&mut self.all, &row.all);
        match &row.failed {
            Some(f) if !f.is_empty() => {
                merge(&mut self.failed, f);
                match raw {
                    Some(raw) => self.fail_rows.push(raw),
                    None => self.rows_without_raw += 1,
                }
            }
            _ => self.clean_rows += 1,
        }
    }

    pub fn resolve(&self, s: Sample) -> Resolved<'_> {
        if !self.fed {
            return Resolved::Broken;
        }
        match s {
            Sample::All => borrowed(self.all.as_ref()),
            Sample::Failed => borrowed(self.failed.as_ref()),
            Sample::Passed => match (&self.all, &self.failed) {
                (Some(all), Some(failed)) => match subtracted(all, failed) {
                    Some(h) if h.is_empty() => Resolved::Empty,
                    Some(h) => Resolved::Hist(Cow::Owned(h)),
                    None => self.passed_by_rows(),
                },
                (all, _) => borrowed(all.as_ref()),
            },
        }
    }

    /// resolve와 같은 결과를 소유권으로. 빼기가 필요 없으면 복사 없이 옮긴다.
    pub fn into_hist(self, s: Sample) -> Option<Histogram<u64>> {
        match self.into_resolved(s) {
            Resolved::Hist(c) => Some(c.into_owned()),
            _ => None,
        }
    }

    /// `resolve`와 같은 결과를 소유권으로(`Empty`·`Broken` 구분 유지). 빼기가 필요 없으면 복사 없이 옮긴다.
    pub fn into_resolved(self, s: Sample) -> Resolved<'static> {
        if !self.fed {
            return Resolved::Broken;
        }
        let owned = |h: Option<Histogram<u64>>| match h {
            Some(h) if !h.is_empty() => Resolved::Hist(Cow::Owned(h)),
            _ => Resolved::Empty,
        };
        match s {
            Sample::All => owned(self.all),
            Sample::Failed => owned(self.failed),
            Sample::Passed if self.failed.is_none() => owned(self.all),
            Sample::Passed => match self.resolve(Sample::Passed) {
                Resolved::Hist(c) => Resolved::Hist(Cow::Owned(c.into_owned())),
                Resolved::Empty => Resolved::Empty,
                Resolved::Broken => Resolved::Broken,
            },
        }
    }

    /// 합친 분포끼리 뺄 수 없을 때: 행마다 (전체 − 실패)를 따로 구해 못 되는 행만 버린다.
    fn passed_by_rows(&self) -> Resolved<'_> {
        let Some(mut acc) = self.all.clone() else {
            return Resolved::Broken;
        };
        if self.rows_without_raw > 0 {
            return Resolved::Broken;
        }
        for (a, _) in &self.fail_rows {
            match decode_hdr(a) {
                Ok(Some(h)) => {
                    if acc.subtract(&h).is_err() {
                        return Resolved::Broken;
                    }
                }
                Ok(None) => {}
                Err(_) => return Resolved::Broken,
            }
        }
        let mut survivors = self.clean_rows;
        for (a, f) in &self.fail_rows {
            let (Ok(Some(a)), Ok(Some(f))) = (decode_hdr(a), decode_hdr(f)) else {
                continue;
            };
            if let Some(h) = subtracted(&a, &f)
                && acc.add(&h).is_ok()
            {
                survivors += 1;
            }
        }
        if survivors == 0 {
            Resolved::Broken
        } else if acc.is_empty() {
            Resolved::Empty
        } else {
            Resolved::Hist(Cow::Owned(acc))
        }
    }
}

fn borrowed(h: Option<&Histogram<u64>>) -> Resolved<'_> {
    match h {
        Some(h) if !h.is_empty() => Resolved::Hist(Cow::Borrowed(h)),
        _ => Resolved::Empty,
    }
}

/// 계단용: 실패 칸이 있으면(Some) 통과 표본, 없으면 전체. 계산 실패·표본 0은 None.
pub fn window_hist_per_window(all: &[u8], failed: Option<&[u8]>) -> Option<Histogram<u64>> {
    let (row, raw) = decode_split(all, failed, true)?;
    let mut sh = SplitHist::default();
    sh.add(&row, raw);
    sh.into_hist(Sample::Passed)
}

#[cfg(test)]
mod tests {
    use hdrhistogram::serialization::{Serializer, V2Serializer};

    use super::*;

    fn blob(samples: &[u64]) -> Vec<u8> {
        let mut h = empty_hist();
        for &v in samples {
            h.record(v).unwrap();
        }
        let mut buf = Vec::new();
        V2Serializer::new().serialize(&h, &mut buf).unwrap();
        buf
    }

    #[test]
    fn no_split_does_not_read_the_failed_blob() {
        let all = blob(&[1_000, 2_000]);
        let (row, raw) = decode_split(&all, Some(&[1, 2, 3]), false).unwrap();
        assert_eq!(row.all.len(), 2);
        assert!(row.failed.is_none());
        assert!(raw.is_none());
    }

    #[test]
    fn empty_failed_sample_has_no_raw() {
        let all = blob(&[1_000]);
        for failed in [blob(&[]), Vec::new()] {
            let (row, raw) = decode_split(&all, Some(&failed), true).unwrap();
            assert!(row.failed.is_none_or(|h| h.is_empty()));
            assert!(raw.is_none());
        }
    }

    #[test]
    fn failed_sample_keeps_both_blobs() {
        let all = blob(&[1_000, 2_000]);
        let failed = blob(&[2_000]);
        let (row, raw) = decode_split(&all, Some(&failed), true).unwrap();
        assert_eq!(row.failed.map(|h| h.len()), Some(1));
        assert_eq!(raw, Some((all.as_slice(), failed.as_slice())));
    }

    #[test]
    fn broken_blob_gives_nothing() {
        let good = blob(&[1_000]);
        assert!(decode_split(&[1, 2, 3], None, true).is_none());
        assert!(decode_split(&good, Some(&[1, 2, 3]), true).is_none());
    }
}
