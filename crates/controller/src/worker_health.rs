//! 부하기 과부하 한 초 판정 (순수) — spec §4.1–§4.2.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::store::worker_health::HealthSecondRow;

pub const CPU_SATURATED_PERMILLE: i64 = 900;
pub const STALL_US: i64 = 50_000;
pub const SWAP_GROWTH_BYTES: i64 = 67_108_864;
pub const SWAP_WINDOW_S: i64 = 10;
pub const MERGE_GAP_S: i64 = 4;
pub const LIVE_WINDOW_S: i64 = 5;
pub const LIVE_SILENT_MS: u64 = 5_000;

/// 선언 순서 = 동률일 때의 순서.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Memory,
    Load,
    OtherPrograms,
    Unknown,
}

/// 0..=1000으로 자른다. `None`은 `None`.
pub fn clamp_permille(v: Option<i64>) -> Option<i64> {
    v.map(|x| x.clamp(0, 1000))
}

/// 부하기마다 묶음 번호. 호스트 이름이 같고 비어 있지 않으면 같은 번호, `None`·빈 글자는 혼자.
pub fn bundle_index(hostnames: &[Option<&str>]) -> Vec<usize> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut next = 0;
    hostnames
        .iter()
        .map(|h| match h {
            Some(name) if !name.is_empty() => *seen.entry(name).or_insert_with(|| {
                let n = next;
                next += 1;
                n
            }),
            _ => {
                let n = next;
                next += 1;
                n
            }
        })
        .collect()
}

/// 묶음마다 `ts_second → 그 초의 부하기 CPU 합`(자른 값, `saturating_add`, 값·줄 없으면 0).
/// `rows[i]`는 i번째 부하기의 줄.
pub fn bundle_cpu(rows: &[&[HealthSecondRow]], bundle_of: &[usize]) -> Vec<HashMap<i64, i64>> {
    debug_assert_eq!(rows.len(), bundle_of.len());
    let n = bundle_of.iter().copied().max().map_or(0, |m| m + 1);
    let mut out = vec![HashMap::new(); n];
    for (worker_rows, &b) in rows.iter().zip(bundle_of) {
        for r in worker_rows.iter() {
            if let Some(cpu) = clamp_permille(r.proc_cpu_permille) {
                let e: &mut i64 = out[b].entry(r.ts_second).or_insert(0);
                *e = e.saturating_add(cpu);
            }
        }
    }
    out
}

/// 한 부하기의 줄(`ts_second` 오름차순)마다 원인. 과부하가 아니면 `None`.
pub fn judge_seconds(
    rows: &[HealthSecondRow],
    bundle_cpu: &HashMap<i64, i64>,
) -> Vec<Option<Cause>> {
    rows.iter()
        .map(|r| {
            let t = r.ts_second;
            let sys = clamp_permille(r.sys_cpu_permille);
            let c = sys.is_some_and(|s| s >= CPU_SATURATED_PERMILLE);
            let s = r.delay_max_us >= STALL_US;
            if s && swap_grew(rows, t) {
                return Some(Cause::Memory);
            }
            if c {
                let sys = sys.unwrap_or(0);
                let group = bundle_cpu.get(&t).copied().unwrap_or(0);
                return Some(if group.saturating_mul(2) >= sys {
                    Cause::Load
                } else {
                    Cause::OtherPrograms
                });
            }
            s.then_some(Cause::Unknown)
        })
        .collect()
}

/// `[t, t+10]` 줄의 스왑 최대 − `[t−10, t]` 줄의 스왑 최소 ≥ 64MiB (값 있는 줄만).
fn swap_grew(rows: &[HealthSecondRow], t: i64) -> bool {
    let range = |lo: i64, hi: i64| {
        let a = rows.partition_point(|r| r.ts_second < lo);
        let b = rows.partition_point(|r| r.ts_second <= hi);
        rows[a..b].iter().filter_map(|r| r.swap_used_bytes)
    };
    let after = range(t, t.saturating_add(SWAP_WINDOW_S)).max();
    let before = range(t.saturating_sub(SWAP_WINDOW_S), t).min();
    match (after, before) {
        (Some(a), Some(b)) => a.saturating_sub(b) >= SWAP_GROWTH_BYTES,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::worker_health::HealthSecondRow;
    use std::collections::{BTreeMap, HashMap};

    fn row(
        ts: i64,
        delay: i64,
        proc_: Option<i64>,
        sys: Option<i64>,
        swap: Option<i64>,
    ) -> HealthSecondRow {
        HealthSecondRow {
            worker_id: "w".into(),
            ts_second: ts,
            delay_max_us: delay,
            proc_cpu_permille: proc_,
            sys_cpu_permille: sys,
            proc_mem_bytes: None,
            used_mem_bytes: None,
            swap_used_bytes: swap,
        }
    }

    const MIB64: i64 = 67_108_864;

    #[test]
    fn c_threshold_is_900() {
        let b = HashMap::new();
        assert_eq!(
            judge_seconds(&[row(0, 0, None, Some(900), None)], &b),
            vec![Some(Cause::OtherPrograms)]
        );
        assert_eq!(
            judge_seconds(&[row(0, 0, None, Some(899), None)], &b),
            vec![None]
        );
        assert_eq!(
            judge_seconds(&[row(0, 0, None, None, None)], &b),
            vec![None]
        );
    }

    #[test]
    fn s_threshold_is_50ms() {
        let b = HashMap::new();
        assert_eq!(
            judge_seconds(&[row(0, 50_000, None, None, None)], &b),
            vec![Some(Cause::Unknown)]
        );
        assert_eq!(
            judge_seconds(&[row(0, 49_999, None, None, None)], &b),
            vec![None]
        );
    }

    #[test]
    fn cpu_values_are_clamped() {
        assert_eq!(clamp_permille(Some(4_294_967_295)), Some(1000));
        assert_eq!(clamp_permille(Some(-5)), Some(0));
        assert_eq!(clamp_permille(None), None);
        // 묶음 CPU 500, sys 4,294,967,295 → 1000으로 잘려 500 × 2 ≥ 1000 → load
        let b = HashMap::from([(0_i64, 500_i64)]);
        assert_eq!(
            judge_seconds(&[row(0, 0, Some(500), Some(4_294_967_295), None)], &b),
            vec![Some(Cause::Load)]
        );
    }

    #[test]
    fn load_share_boundary() {
        // sys 900: 묶음 450 → load, 449 → other_programs
        assert_eq!(
            judge_seconds(
                &[row(0, 0, None, Some(900), None)],
                &HashMap::from([(0, 450)])
            ),
            vec![Some(Cause::Load)]
        );
        assert_eq!(
            judge_seconds(
                &[row(0, 0, None, Some(900), None)],
                &HashMap::from([(0, 449)])
            ),
            vec![Some(Cause::OtherPrograms)]
        );
    }

    #[test]
    fn memory_needs_stall_and_swap_growth() {
        // 0..=30초, 스왑은 15초부터 64MiB. 큰 멈춤은 5초·4초·26초.
        let mk = |stalls: &[i64]| -> Vec<HealthSecondRow> {
            (0..=30)
                .map(|t| {
                    row(
                        t,
                        if stalls.contains(&t) { 60_000 } else { 0 },
                        None,
                        None,
                        Some(if t >= 15 { MIB64 } else { 0 }),
                    )
                })
                .collect()
        };
        let b = HashMap::new();
        let v = judge_seconds(&mk(&[5]), &b); // [5,15] 최대 64MiB − [-5,5] 최소 0
        assert_eq!(v[5], Some(Cause::Memory));
        let v = judge_seconds(&mk(&[4]), &b); // [4,14] 최대 0
        assert_eq!(v[4], Some(Cause::Unknown));
        let v = judge_seconds(&mk(&[26]), &b); // [16,26] 최소 64MiB
        assert_eq!(v[26], Some(Cause::Unknown));
        assert_eq!(v.iter().filter(|c| c.is_some()).count(), 1);
    }

    #[test]
    fn swap_growth_one_byte_short_is_not_memory() {
        let rows = vec![
            row(0, 60_000, None, None, Some(0)),
            row(1, 0, None, None, Some(MIB64 - 1)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::new())[0],
            Some(Cause::Unknown)
        );
    }

    #[test]
    fn swap_missing_is_not_memory() {
        let rows = vec![
            row(0, 60_000, None, None, None),
            row(1, 0, None, None, Some(MIB64)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::new())[0],
            Some(Cause::Unknown)
        ); // [−10,0]에 값 없음
    }

    #[test]
    fn memory_wins_over_cpu() {
        let rows = vec![
            row(0, 60_000, Some(900), Some(1000), Some(0)),
            row(1, 0, None, None, Some(MIB64)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::from([(0, 900)]))[0],
            Some(Cause::Memory)
        );
    }

    #[test]
    fn bundles_by_hostname() {
        assert_eq!(
            bundle_index(&[Some("a"), Some("b"), Some("a"), None, Some(""), None]),
            vec![0, 1, 0, 2, 3, 4]
        );
    }

    #[test]
    fn bundle_cpu_sums_same_second() {
        let w0 = vec![
            row(10, 0, Some(300), None, None),
            row(11, 0, None, None, None),
        ];
        let w1 = vec![
            row(10, 0, Some(200), None, None),
            row(12, 0, Some(5_000), None, None),
        ];
        let sums = bundle_cpu(&[&w0, &w1], &[0, 0]);
        assert_eq!(sums.len(), 1);
        assert_eq!(sums[0].get(&10), Some(&500));
        assert_eq!(sums[0].get(&11).copied().unwrap_or(0), 0);
        assert_eq!(sums[0].get(&12), Some(&1000)); // 5,000 → 1000으로 자름
    }

    #[test]
    fn extreme_ts_second_does_not_overflow() {
        let rows = vec![
            row(i64::MIN, 60_000, None, None, Some(0)),
            row(i64::MAX, 60_000, None, None, Some(MIB64)),
        ];
        // 각 줄의 구간에는 자기 자신뿐이라 스왑 증가가 0 → memory 아님
        assert_eq!(
            judge_seconds(&rows, &HashMap::new()),
            vec![Some(Cause::Unknown), Some(Cause::Unknown)]
        );
    }

    fn opt(s: &str) -> Option<i64> {
        if s.is_empty() {
            None
        } else {
            Some(s.parse().unwrap())
        }
    }

    fn real_counts(name: &str) -> BTreeMap<Cause, usize> {
        let path = format!(
            "{}/../../docs/superpowers/specs/2026-12-12-worker-overload-probe/real/{name}.csv",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).unwrap();
        let mut per: BTreeMap<String, Vec<HealthSecondRow>> = BTreeMap::new();
        for line in text.lines().skip(1).filter(|l| !l.is_empty()) {
            let c: Vec<&str> = line.split(',').collect();
            let r = HealthSecondRow {
                worker_id: c[0].to_string(),
                ts_second: c[1].parse().unwrap(),
                delay_max_us: c[2].parse().unwrap(),
                proc_cpu_permille: opt(c[3]),
                sys_cpu_permille: opt(c[4]),
                proc_mem_bytes: opt(c[5]),
                used_mem_bytes: opt(c[6]),
                swap_used_bytes: opt(c[7]),
            };
            per.entry(c[0].to_string()).or_default().push(r);
        }
        let mut all: Vec<Vec<HealthSecondRow>> = per.into_values().collect();
        for v in &mut all {
            v.sort_by_key(|r| r.ts_second);
        }
        let refs: Vec<&[HealthSecondRow]> = all.iter().map(|v| v.as_slice()).collect();
        let bundle_of = vec![0; all.len()];
        let sums = bundle_cpu(&refs, &bundle_of);
        let mut counts = BTreeMap::new();
        for v in &all {
            for cause in judge_seconds(v, &sums[0]).into_iter().flatten() {
                *counts.entry(cause).or_insert(0) += 1;
            }
        }
        counts
    }

    #[test]
    fn real_probe_counts() {
        assert_eq!(real_counts("idle"), BTreeMap::new());
        assert_eq!(real_counts("half"), BTreeMap::new());
        assert_eq!(real_counts("quiet300"), BTreeMap::new());
        assert_eq!(
            real_counts("ext"),
            BTreeMap::from([(Cause::OtherPrograms, 60)])
        );
        assert_eq!(real_counts("self"), BTreeMap::from([(Cause::Load, 236)]));
        assert_eq!(real_counts("mem"), BTreeMap::from([(Cause::Memory, 1)]));
    }
}
