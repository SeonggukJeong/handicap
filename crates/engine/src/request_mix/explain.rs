//! 만들 수 없는 목표의 이유와, 어느 요청도 줄지 않게 고친 목표.

use super::solve::Table;

/// 그 시점 전체에 대한 이 비율 이하의 차이는 계산 끝자리로 본다.
const NOISE: f64 = 1e-6;
/// 차례를 정할 때 그 시점 전체에 대한 이 비율 단위로 반올림한 차이가 같으면 같은 크기로 본다.
const SAME_SIZE: f64 = 1e-9;
/// 화면에서 볼 만한 차이: 초당 이만큼 이상이거나 그 줄 목표의 1%를 넘는다.
const VISIBLE_RATE: f64 = 0.05;
const VISIBLE_SHARE: f64 = 0.01;
const MAX_PAIRS: usize = 3;

/// 만들 수 없는 시점.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub reasons: Vec<Reason>,
    pub fixed: Fixed,
}

/// `row`·`needs`·`short`·`more`의 번호는 줄 번호(0부터).
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// `row`를 `per[0]`번 보낼 때마다 `needs`가 적어도 `per[1]`번 나간다. `short`는 `needs`에 모자란 초당 횟수.
    Pair {
        row: usize,
        needs: usize,
        per: [u32; 2],
        short: f64,
    },
    /// `short`의 요청을 적은 만큼 보내려면 `more`가 적은 것보다 더 나가야 한다. 차이가 큰 순서.
    Tied { short: Vec<usize>, more: Vec<usize> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fixed {
    /// 줄마다 초당 횟수.
    pub values: Vec<f64>,
    /// 비율로 적은 설정에만 — `values` 가운데 요청 줄의 합.
    pub total_rps: Option<f64>,
}

/// `row`를 보내는 모든 흐름이 `needs`도 `per[1] / per[0]`배 이상 보낸다.
pub(super) struct Pair {
    row: usize,
    needs: usize,
    per: [u32; 2],
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// 횟수표에서 나오는 짝 전부. 시점과 무관해 한 번만 구한다.
pub(super) fn pairs(counts: &[Vec<u32>]) -> Vec<Pair> {
    let mut out = Vec::new();
    for (row, own) in counts.iter().enumerate() {
        for (needs, other) in counts.iter().enumerate() {
            if row == needs {
                continue;
            }
            if let Some([p, q]) = least_ratio(own, other) {
                let by = gcd(p, q);
                out.push(Pair {
                    row,
                    needs,
                    per: [p / by, q / by],
                });
            }
        }
    }
    out
}

/// `own`을 보내는 흐름 가운데 `other / own`이 가장 작은 흐름의 두 횟수.
/// `other`를 보내지 않는 흐름이 있으면 `None`.
fn least_ratio(own: &[u32], other: &[u32]) -> Option<[u32; 2]> {
    let mut least: Option<[u32; 2]> = None;
    for (&p, &q) in own.iter().zip(other) {
        if p == 0 {
            continue;
        }
        if q == 0 {
            return None;
        }
        let less = least
            .is_none_or(|[lp, lq]| u64::from(q) * u64::from(lp) < u64::from(lq) * u64::from(p));
        if less {
            least = Some([p, q]);
        }
    }
    least
}

pub(super) fn cannot_make(targets: &[f64], actual: &[f64]) -> bool {
    let total: f64 = targets.iter().sum();
    targets.iter().zip(actual).any(|(target, actual)| {
        let gap = (actual - target).abs();
        gap > NOISE * total && (gap >= VISIBLE_RATE || gap > VISIBLE_SHARE * target)
    })
}

pub(super) fn reasons(pairs: &[Pair], targets: &[f64], actual: &[f64]) -> Vec<Reason> {
    let total: f64 = targets.iter().sum();
    let noise = NOISE * total;
    let mut short: Vec<(&Pair, f64)> = pairs
        .iter()
        .map(|pair| {
            let [p, q] = pair.per.map(f64::from);
            (pair, targets[pair.row] * q / p - targets[pair.needs])
        })
        .filter(|(_, short)| *short > noise)
        .collect();
    if short.is_empty() {
        let short = tied_side(targets, actual, noise, total);
        let more = tied_side(actual, targets, noise, total);
        if short.is_empty() || more.is_empty() {
            return vec![];
        }
        return vec![Reason::Tied { short, more }];
    }
    largest_first(&mut short, |(_, short)| *short, total);
    short.truncate(MAX_PAIRS);
    short
        .into_iter()
        .map(|(pair, short)| Reason::Pair {
            row: pair.row,
            needs: pair.needs,
            per: pair.per,
            short,
        })
        .collect()
}

/// 큰 것부터. 안정 정렬이라 크기가 같으면 앞의 것이 먼저다.
fn largest_first<T>(items: &mut [T], size: impl Fn(&T) -> f64, total: f64) {
    let rank = |item: &T| (size(item) / (SAME_SIZE * total)).round();
    items.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
}

/// `Tied`의 한쪽. 모두 `noise` 이하면 — 작은 차이가 여러 줄에 흩어진다 —
/// `a`가 `b`보다 가장 많이 큰 줄. 그 차이와 같은 크기(`SAME_SIZE`)인 줄은 모두 적는다.
/// 가장 큰 차이의 절반도 안 되는 줄은 같은 크기가 아니다. 큰 줄이 없으면 빈 목록.
fn tied_side(a: &[f64], b: &[f64], noise: f64, total: f64) -> Vec<usize> {
    let rows = larger(a, b, noise, total);
    if !rows.is_empty() {
        return rows;
    }
    let gap = |i: &usize| a[*i] - b[*i];
    let largest = (0..a.len()).map(|i| gap(&i)).fold(0.0, f64::max);
    let same = (SAME_SIZE * total).min(largest / 2.0);
    (0..a.len())
        .filter(|i| gap(i) > 0.0 && largest - gap(i) <= same)
        .collect()
}

/// `a`가 `b`보다 `noise` 넘게 큰 줄, 차이가 큰 순서(같으면 앞).
fn larger(a: &[f64], b: &[f64], noise: f64, total: f64) -> Vec<usize> {
    let gap = |i: &usize| a[*i] - b[*i];
    let mut rows: Vec<usize> = (0..a.len()).filter(|i| gap(i) > noise).collect();
    largest_first(&mut rows, gap, total);
    rows
}

/// 가장 가까운 답 `starts`에서 시작해, 모든 줄이 적은 값 이상 나가는 목표를 만든다.
pub(super) fn raise(
    table: &Table,
    counts: &[Vec<u32>],
    targets: &[f64],
    starts: &[f64],
    actual: &[f64],
) -> Vec<f64> {
    let mut x = starts.to_vec();
    for row in larger(targets, actual, 0.0, targets.iter().sum()) {
        let row_counts = || counts[row].iter().map(|c| f64::from(*c));
        let sent: f64 = row_counts().zip(&x).map(|(c, x)| c * x).sum();
        let short = targets[row] - sent;
        if short > 0.0 {
            let squares: f64 = row_counts().map(|c| c * c).sum();
            for (x, c) in x.iter_mut().zip(row_counts()) {
                *x += short * c / squares;
            }
        }
    }
    let mut sent = table.times(&x);
    for (x, column) in x.iter_mut().zip(table.columns()) {
        let mut spare = *x;
        for ((c, sent), target) in column.iter().zip(&sent).zip(targets) {
            if *c > 0.0 {
                spare = spare.min((sent - target) / c);
            }
        }
        if spare > 0.0 {
            *x -= spare;
            for (sent, c) in sent.iter_mut().zip(column) {
                *sent -= spare * c;
            }
        }
    }
    let sent = table.times(&x);
    targets.iter().zip(sent).map(|(t, s)| t.max(s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_below_noise_names_its_largest_gap_only() {
        let targets = [10_000.0, 2.0, 2.0];
        let actual = [9_999.999, 5.0, 2.0];
        assert_eq!(
            reasons(&[], &targets, &actual),
            [Reason::Tied {
                short: vec![0],
                more: vec![1]
            }]
        );
        let targets = [10.0, 1000.0, 1000.0];
        let actual = [15.0, 999.9999, 999.999999];
        assert_eq!(
            reasons(&[], &targets, &actual),
            [Reason::Tied {
                short: vec![1],
                more: vec![0]
            }]
        );
    }

    #[test]
    fn a_side_below_noise_names_every_row_of_the_largest_size() {
        // 끝자리만 다른 둘은 같은 크기, 그보다 작은 넷째 줄은 아니다.
        let small = [1000.0, 1000.0, 10.0, 1000.0];
        let large = [999.9999, 999.999_900_001, 15.0, 999.9999 + 5e-5];
        assert_eq!(
            reasons(&[], &small, &large),
            [Reason::Tied {
                short: vec![0, 1],
                more: vec![2]
            }]
        );
        assert_eq!(
            reasons(&[], &large, &small),
            [Reason::Tied {
                short: vec![2],
                more: vec![0, 1]
            }]
        );
    }

    #[test]
    fn a_rounding_residue_is_not_the_same_size_as_a_small_gap() {
        // 전체의 1e-9(= 0.001)보다 작은 진짜 차이 0.0005와 계산 끝자리 1e-16.
        let targets = [999_990.0, 5.0, 0.3];
        let actual = [999_996.0, 4.9995, 0.3 - 1e-16];
        assert!(targets[2] > actual[2]);
        assert_eq!(
            reasons(&[], &targets, &actual),
            [Reason::Tied {
                short: vec![1],
                more: vec![0]
            }]
        );
        assert_eq!(
            reasons(&[], &actual, &targets),
            [Reason::Tied {
                short: vec![0],
                more: vec![1]
            }]
        );
    }

    #[test]
    fn a_side_with_no_gap_gives_no_tied_reason() {
        assert_eq!(reasons(&[], &[1.0, 1.0], &[1.0, 2.0]), []);
        assert_eq!(reasons(&[], &[2.0, 1.0], &[1.0, 1.0]), []);
    }
}
