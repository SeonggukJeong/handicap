use std::collections::{BTreeMap, BTreeSet};

use crate::cases::{MARK_KIND_A, MARK_KIND_B, MARK_KIND_C, Shape, Structure};
use crate::record::{CaseLog, Ending, Record};

pub const TAG_PROBLEM_REASON: &str = "요청 꼬리표를 읽지 못함";

type Line = (&'static str, Option<u32>);
type ExpectedFn = dyn Fn(u32, u32, &[&Record]) -> Vec<Line>;

fn sorted<'a>(records: &[&'a Record]) -> Vec<&'a Record> {
    let mut v = records.to_vec();
    v.sort_by_key(|r| r.seq);
    v
}

/// 순번 순서로 (v, i)마다 묶는다. v·i가 없는 기록은 뺀다.
fn by_iteration<'a>(records: &[&'a Record]) -> BTreeMap<(u32, u32), Vec<&'a Record>> {
    let mut m: BTreeMap<(u32, u32), Vec<&Record>> = BTreeMap::new();
    for r in sorted(records) {
        if let (Some(v), Some(i)) = (r.tags.v, r.tags.i) {
            m.entry((v, i)).or_default().push(r);
        }
    }
    m
}

/// R4. 깨진 꼬리표, 시험 정의에 없는 스텝 이름, 실어야 할 꼬리표(v·i, in_loop면 l)가 없는 요청이 있으면 true.
pub fn tag_problem(s: &Structure, log: &CaseLog) -> bool {
    log.records.iter().any(|r| {
        if r.tags.broken || r.tags.v.is_none() || r.tags.i.is_none() {
            return true;
        }
        match s.steps.iter().find(|d| d.name == r.tags.step) {
            None => true,
            Some(d) => d.in_loop && r.tags.l.is_none(),
        }
    })
}

/// 스텝 이름 → 그 스텝의 기록(순번 순서).
pub fn by_step(log: &CaseLog) -> BTreeMap<&str, Vec<&Record>> {
    let all: Vec<&Record> = log.records.iter().collect();
    let mut m: BTreeMap<&str, Vec<&Record>> = BTreeMap::new();
    for r in sorted(&all) {
        m.entry(r.tags.step.as_str()).or_default().push(r);
    }
    m
}

/// R6. 같은 v의 요청을 순번 순서로 놓고 이웃한 둘이 겹친 수
/// (앞의 t_head가 없거나, 뒤의 t_read가 앞의 t_head보다 이르면 겹침).
pub fn vu_overlaps(records: &[&Record]) -> u64 {
    let mut per_vu: BTreeMap<u32, Vec<&Record>> = BTreeMap::new();
    for r in sorted(records) {
        if let Some(v) = r.tags.v {
            per_vu.entry(v).or_default().push(r);
        }
    }
    per_vu
        .values()
        .flat_map(|rs| rs.windows(2))
        .filter(|w| match w[0].t_head {
            None => true,
            Some(h) => w[1].t_read < h,
        })
        .count() as u64
}

/// R7. (v, i)마다 순번 순서의 (스텝 이름, l) 줄이 expected(v, i, 그 반복의 기록들)의 앞부분이 아닌 반복 수.
pub fn order_violations(records: &[&Record], expected: &ExpectedFn) -> u64 {
    by_iteration(records)
        .into_iter()
        .filter(|((v, i), rs)| {
            let actual: Vec<(&str, Option<u32>)> = rs
                .iter()
                .map(|r| (r.tags.step.as_str(), r.tags.l))
                .collect();
            let want = expected(*v, *i, rs);
            actual.len() > want.len() || actual.iter().zip(want.iter()).any(|(a, b)| a != b)
        })
        .count() as u64
}

/// R8. i의 집합이 0부터 이어진 정수가 아닌 v의 수.
pub fn iter_gap_vus(records: &[&Record]) -> u64 {
    let mut per_vu: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for r in records {
        if let (Some(v), Some(i)) = (r.tags.v, r.tags.i) {
            per_vu.entry(v).or_default().insert(i);
        }
    }
    per_vu
        .values()
        .filter(|set| set.iter().copied().ne(0..set.len() as u32))
        .count() as u64
}

/// 번호 0..total을 n대에 이어진 구간으로 나눈다: 몫 total / n, 앞쪽 total % n대가 하나씩 더.
/// 돌려주는 값은 (시작 번호, 개수)이고 길이는 n. n이 0이면 빈 벡터.
pub fn shard_ranges(total: u32, n: u32) -> Vec<(u32, u32)> {
    if n == 0 {
        return Vec::new();
    }
    let (base, extra) = (total / n, total % n);
    let mut start = 0;
    (0..n)
        .map(|k| {
            let count = base + u32::from(k < extra);
            let range = (start, count);
            start += count;
            range
        })
        .collect()
}

/// 구간마다 v가 그 구간에 든 기록(순번 순서). v가 없거나 어느 구간에도 들지 않는 기록은 빠진다.
pub fn by_range<'a>(records: &[&'a Record], ranges: &[(u32, u32)]) -> Vec<Vec<&'a Record>> {
    let mut groups: Vec<Vec<&Record>> = vec![Vec::new(); ranges.len()];
    for r in sorted(records) {
        let Some(v) = r.tags.v else { continue };
        let found = ranges
            .iter()
            .position(|(start, count)| v >= *start && v - *start < *count);
        if let Some(k) = found {
            groups[k].push(r);
        }
    }
    groups
}

/// v가 total 이상인 기록 수.
pub fn out_of_range(records: &[&Record], total: u32) -> u64 {
    records
        .iter()
        .filter(|r| r.tags.v.is_some_and(|v| v >= total))
        .count() as u64
}

/// 같은 i가 둘 이상인 i의 수.
pub fn iter_duplicates(records: &[&Record]) -> u64 {
    let mut counts: BTreeMap<u32, u64> = BTreeMap::new();
    for i in records.iter().filter_map(|r| r.tags.i) {
        *counts.entry(i).or_insert(0) += 1;
    }
    counts.values().filter(|c| **c >= 2).count() as u64
}

/// 가장 큰 i를 M이라 할 때 0..=M 가운데 기록에 없는 k로서 k + slots <= M인 것의 수. 기록에 i가 하나도 없으면 0.
pub fn iter_holes_before_tail(records: &[&Record], slots: u32) -> u64 {
    let present: BTreeSet<u32> = records.iter().filter_map(|r| r.tags.i).collect();
    let Some(max) = present.last().copied() else {
        return 0;
    };
    (0..=max)
        .filter(|k| !present.contains(k) && u64::from(*k) + u64::from(slots) <= u64::from(max))
        .count() as u64
}

/// 서로 다른 v의 수.
pub fn distinct_vus(records: &[&Record]) -> u64 {
    records
        .iter()
        .filter_map(|r| r.tags.v)
        .collect::<BTreeSet<_>>()
        .len() as u64
}

/// R11. l 값 → 요청 수.
pub fn loop_index_counts(records: &[&Record]) -> BTreeMap<u32, u64> {
    let mut m = BTreeMap::new();
    for l in records.iter().filter_map(|r| r.tags.l) {
        *m.entry(l).or_insert(0) += 1;
    }
    m
}

/// 시험 모양별 기대 순서(R7). Parallel은 R7을 두지 않으므로 빈 줄이다.
pub fn expected_order(s: &Structure) -> Box<ExpectedFn> {
    let names: Vec<&'static str> = s.steps.iter().map(|d| d.name).collect();
    match s.shape {
        Shape::Steps => Box::new(move |_, _, _| names.iter().map(|n| (*n, None)).collect()),
        Shape::Redirect => Box::new(|_, _, _| vec![("hop", None), ("land", None)]),
        Shape::Loop { repeat } => Box::new(move |_, _, _| {
            let mut w: Vec<Line> = (0..repeat).map(|l| ("l", Some(l))).collect();
            w.push(("t", None));
            w
        }),
        Shape::LoopWhile { .. } => Box::new(move |_, i, _| {
            let mut w: Vec<Line> = (0..=i % 3).map(|l| ("w", Some(l))).collect();
            w.push(("t", None));
            w
        }),
        Shape::Branch => Box::new(move |_, _, rs| {
            let mut w: Vec<Line> = vec![("d", None)];
            let mark = rs.iter().find(|r| r.tags.step == "d").map_or(0, |r| r.mark);
            match mark {
                MARK_KIND_A => w.push(("ta", None)),
                MARK_KIND_B => w.push(("tb", None)),
                MARK_KIND_C => w.push(("tc", None)),
                _ => {}
            }
            w
        }),
        Shape::Setup => Box::new(move |_, _, _| vec![("m", None)]),
        Shape::Parallel => Box::new(|_, _, _| Vec::new()),
    }
}

/// R15. (v, i)마다의 묶음.
pub struct Groups {
    /// p1·p2·p3가 모두 「응답함」으로 끝난 묶음 수.
    pub complete: u64,
    /// 그 가운데 p1·p2가 겹치지 않은 수.
    pub not_concurrent: u64,
    /// 그 가운데 p3의 t_read가 p2의 t_head보다 이른 수.
    pub p3_before_p2: u64,
    /// z가 있는데 묶음이 다 끝나지 않았거나 z의 t_read가 p1·p3의 t_head보다 이른 반복 수.
    pub z_before_group: u64,
    /// p1·p2·p3·z 가운데 같은 스텝 이름의 기록이 둘 이상인 반복 수.
    pub duplicate_step: u64,
    /// 끝난 묶음의 시간(가장 늦은 t_head − 가장 이른 t_read, µs).
    pub durations_us: Vec<u64>,
}

pub fn parallel_groups(log: &CaseLog) -> Groups {
    let mut g = Groups {
        complete: 0,
        not_concurrent: 0,
        p3_before_p2: 0,
        z_before_group: 0,
        duplicate_step: 0,
        durations_us: Vec::new(),
    };
    let all: Vec<&Record> = log.records.iter().collect();
    for rs in by_iteration(&all).values() {
        let twice = ["p1", "p2", "p3", "z"]
            .iter()
            .any(|&name| rs.iter().filter(|r| r.tags.step == name).count() > 1);
        if twice {
            g.duplicate_step += 1;
        }
        let first = |name: &str| rs.iter().copied().find(|r| r.tags.step == name);
        let done = |name: &str| {
            first(name).and_then(|r| match (r.ending, r.t_head) {
                (Ending::Responded, Some(h)) => Some((r, h)),
                _ => None,
            })
        };
        let group = match (done("p1"), done("p2"), done("p3")) {
            (Some(a), Some(b), Some(c)) => Some((a, b, c)),
            _ => None,
        };
        let z = first("z");
        match group {
            Some(((r1, h1), (r2, h2), (r3, h3))) => {
                g.complete += 1;
                if !(r1.t_read < h2 && r2.t_read < h1) {
                    g.not_concurrent += 1;
                }
                if r3.t_read < h2 {
                    g.p3_before_p2 += 1;
                }
                if z.is_some_and(|z| z.t_read < h1.max(h3)) {
                    g.z_before_group += 1;
                }
                let start = r1.t_read.min(r2.t_read).min(r3.t_read);
                let end = h1.max(h2).max(h3);
                let us = u64::try_from(end.duration_since(start).as_micros()).unwrap_or(u64::MAX);
                g.durations_us.push(us);
            }
            None => {
                if z.is_some() {
                    g.z_before_group += 1;
                }
            }
        }
    }
    g
}

/// R16.
pub struct SetupTruth {
    pub s_total: u64,
    pub s_ok: u64,             // 200
    pub s_failed: u64,         // 400 이상
    pub s_vus: u64,            // s를 보낸 서로 다른 v
    pub s_ok_vus: u64,         // s에 200을 받은 서로 다른 v
    pub m_vus: u64,            // m을 보낸 서로 다른 v
    pub m_from_failed_vu: u64, // s에 200을 받지 않은 v가 보낸 m 수
    pub wrong_k: u64,          // k != "t<v>"인 m 수
    pub m_before_s: u64,       // 첫 m의 t_read가 s의 t_head보다 이른 v 수
}

pub fn setup_truth(log: &CaseLog) -> SetupTruth {
    let steps = by_step(log);
    let empty = Vec::new();
    let s = steps.get("s").unwrap_or(&empty);
    let m = steps.get("m").unwrap_or(&empty);
    let ok_vus: BTreeSet<u32> = s
        .iter()
        .filter(|r| r.status == 200)
        .filter_map(|r| r.tags.v)
        .collect();
    let mut first_m: BTreeMap<u32, &Record> = BTreeMap::new();
    for r in m.iter() {
        if let Some(v) = r.tags.v {
            first_m.entry(v).or_insert(r);
        }
    }
    let mut first_s: BTreeMap<u32, &Record> = BTreeMap::new();
    for r in s.iter() {
        if let Some(v) = r.tags.v {
            first_s.entry(v).or_insert(r);
        }
    }
    SetupTruth {
        s_total: s.len() as u64,
        s_ok: s.iter().filter(|r| r.status == 200).count() as u64,
        s_failed: s.iter().filter(|r| r.status >= 400).count() as u64,
        s_vus: distinct_vus(s),
        s_ok_vus: ok_vus.len() as u64,
        m_vus: distinct_vus(m),
        m_from_failed_vu: m
            .iter()
            .filter(|r| r.tags.v.is_none_or(|v| !ok_vus.contains(&v)))
            .count() as u64,
        wrong_k: m
            .iter()
            .filter(|r| {
                let want = r.tags.v.map(|v| format!("t{v}"));
                want.is_none() || r.tags.k != want
            })
            .count() as u64,
        m_before_s: first_m
            .iter()
            .filter(|(v, m1)| {
                first_s.get(v).is_some_and(|s1| match s1.t_head {
                    Some(h) => m1.t_read < h,
                    None => true,
                })
            })
            .count() as u64,
    }
}
