use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use handicap_verify::cases::{MARK_KIND_A, MARK_KIND_B, piece_b_cases, structure_cases};
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::structure::*;

/// t0에서 start_ms에 읽고 dur_ms 뒤에 응답한 기록.
#[allow(clippy::too_many_arguments)]
fn rec(
    t0: Instant,
    seq: u64,
    step: &str,
    v: u32,
    i: u32,
    l: Option<u32>,
    start_ms: u64,
    dur_ms: u64,
) -> Record {
    let t_read = t0 + Duration::from_millis(start_ms);
    let t_head = t_read + Duration::from_millis(dur_ms);
    Record {
        seq,
        first_on_conn: false,
        t_read,
        wall_read_us: 0,
        wall_sent_us: None,
        wall_after_us: None,
        t_head: Some(t_head),
        t_last: Some(t_head),
        status: 200,
        body_bytes: 0,
        ending: Ending::Responded,
        tags: Tags {
            step: step.to_string(),
            v: Some(v),
            i: Some(i),
            l,
            k: None,
            broken: false,
        },
        mark: 0,
    }
}

fn log(records: Vec<Record>) -> CaseLog {
    CaseLog {
        records,
        overflowed: false,
    }
}

fn refs(l: &CaseLog) -> Vec<&Record> {
    l.records.iter().collect()
}

fn structure(id: &str) -> handicap_verify::cases::Structure {
    structure_cases()
        .into_iter()
        .chain(piece_b_cases())
        .find(|c| c.id == id)
        .unwrap()
        .structure
        .unwrap()
}

/// (v1, i) 한 반복의 기록들. 한 줄 = (스텝, l), 순번은 줄 순서.
fn iter_log(t0: Instant, v: u32, i: u32, lines: &[(&str, Option<u32>)]) -> Vec<Record> {
    lines
        .iter()
        .enumerate()
        .map(|(n, (s, l))| rec(t0, n as u64, s, v, i, *l, n as u64 * 100, 5))
        .collect()
}

fn order_count(id: &str, i: u32, lines: &[(&str, Option<u32>)]) -> u64 {
    let s = structure(id);
    let l = log(iter_log(Instant::now(), 1, i, lines));
    order_violations(&refs(&l), &*expected_order(&s))
}

#[test]
fn tag_problem_clean_is_false() {
    let t0 = Instant::now();
    let l = log(iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]));
    assert!(!tag_problem(&structure("steps"), &l));
}

#[test]
fn tag_problem_broken_tag() {
    let t0 = Instant::now();
    let mut r = iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]);
    r[1].tags.broken = true;
    assert!(tag_problem(&structure("steps"), &log(r)));
}

#[test]
fn tag_problem_unknown_step() {
    let t0 = Instant::now();
    let mut r = iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]);
    r[2].tags.step = "zz".to_string();
    assert!(tag_problem(&structure("steps"), &log(r)));
}

#[test]
fn tag_problem_missing_v() {
    let t0 = Instant::now();
    let mut r = iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]);
    r[0].tags.v = None;
    assert!(tag_problem(&structure("steps"), &log(r)));
}

#[test]
fn tag_problem_missing_l_in_loop() {
    let t0 = Instant::now();
    let ok = iter_log(t0, 1, 0, &[("l", Some(0)), ("t", None)]);
    assert!(!tag_problem(&structure("loop"), &log(ok)));
    let mut r = iter_log(t0, 1, 0, &[("l", Some(0)), ("t", None)]);
    r[0].tags.l = None;
    assert!(tag_problem(&structure("loop"), &log(r)));
}

#[test]
fn tag_problem_l_outside_loop_is_fine() {
    let t0 = Instant::now();
    let r = iter_log(t0, 1, 0, &[("l", Some(0)), ("t", None)]);
    assert!(r[1].tags.l.is_none());
    assert!(!tag_problem(&structure("loop"), &log(r)));
}

#[test]
fn vu_overlaps_none() {
    let t0 = Instant::now();
    let l = log(vec![
        rec(t0, 0, "a", 1, 0, None, 0, 5),
        rec(t0, 1, "b", 1, 0, None, 6, 20),
        rec(t0, 2, "a", 2, 0, None, 0, 5),
    ]);
    assert_eq!(vu_overlaps(&refs(&l)), 0);
}

#[test]
fn vu_overlaps_counts_adjacent_pairs() {
    let t0 = Instant::now();
    let l = log(vec![
        rec(t0, 0, "a", 1, 0, None, 0, 10),
        rec(t0, 1, "b", 1, 0, None, 5, 10),
        rec(t0, 2, "c", 1, 0, None, 30, 5),
    ]);
    assert_eq!(vu_overlaps(&refs(&l)), 1);
}

#[test]
fn vu_overlaps_missing_head_counts() {
    let t0 = Instant::now();
    let mut first = rec(t0, 0, "a", 1, 0, None, 0, 10);
    first.t_head = None;
    let l = log(vec![first, rec(t0, 1, "b", 1, 0, None, 50, 5)]);
    assert_eq!(vu_overlaps(&refs(&l)), 1);
}

#[test]
fn order_ok_and_prefix_ok() {
    let t0 = Instant::now();
    let mut r = iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]);
    let mut second = iter_log(t0, 1, 1, &[("a", None), ("b", None)]);
    for (n, x) in second.iter_mut().enumerate() {
        x.seq = 10 + n as u64;
    }
    r.extend(second);
    let l = log(r);
    assert_eq!(
        order_violations(&refs(&l), &*expected_order(&structure("steps"))),
        0
    );
}

#[test]
fn order_swapped_is_violation() {
    assert_eq!(
        order_count("steps", 0, &[("b", None), ("a", None), ("c", None)]),
        1
    );
}

#[test]
fn order_extra_step_is_violation() {
    assert_eq!(
        order_count(
            "steps",
            0,
            &[("a", None), ("b", None), ("c", None), ("a", None)]
        ),
        1
    );
}

#[test]
fn order_loop() {
    let ok = [("l", Some(0)), ("l", Some(1)), ("l", Some(2)), ("t", None)];
    assert_eq!(order_count("loop", 0, &ok), 0);
    let swapped = [("l", Some(0)), ("l", Some(2)), ("l", Some(1)), ("t", None)];
    assert_eq!(order_count("loop", 0, &swapped), 1);
    let short = [("l", Some(0)), ("l", Some(1)), ("t", None)];
    assert_eq!(order_count("loop", 0, &short), 1);
}

#[test]
fn order_loop_while_uses_i_mod_3() {
    let ok = [("w", Some(0)), ("w", Some(1)), ("t", None)];
    assert_eq!(order_count("loop_while", 4, &ok), 0);
    let early = [("w", Some(0)), ("t", None)];
    assert_eq!(order_count("loop_while", 4, &early), 1);
    let late = [("w", Some(0)), ("w", Some(1)), ("w", Some(2))];
    assert_eq!(order_count("loop_while", 4, &late), 1);
}

#[test]
fn order_branch_follows_mark() {
    let s = structure("branch");
    let count = |d_mark: u8, lines: &[(&str, Option<u32>)]| {
        let mut r = iter_log(Instant::now(), 1, 0, lines);
        r[0].mark = d_mark;
        order_violations(&refs(&log(r)), &*expected_order(&s))
    };
    assert_eq!(count(MARK_KIND_A, &[("d", None), ("ta", None)]), 0);
    assert_eq!(count(MARK_KIND_A, &[("d", None), ("tb", None)]), 1);
    assert_eq!(count(MARK_KIND_B, &[("d", None), ("tb", None)]), 0);
    assert_eq!(count(MARK_KIND_A, &[("d", None)]), 0);
}

#[test]
fn iter_gap_vus_contiguous() {
    let t0 = Instant::now();
    let l = log(vec![
        rec(t0, 0, "a", 1, 0, None, 0, 1),
        rec(t0, 1, "a", 1, 1, None, 1, 1),
        rec(t0, 2, "a", 1, 2, None, 2, 1),
        rec(t0, 3, "a", 2, 0, None, 3, 1),
    ]);
    assert_eq!(iter_gap_vus(&refs(&l)), 0);
}

#[test]
fn iter_gap_vus_missing_number() {
    let t0 = Instant::now();
    let l = log(vec![
        rec(t0, 0, "a", 1, 0, None, 0, 1),
        rec(t0, 1, "a", 1, 2, None, 1, 1),
        rec(t0, 2, "a", 2, 0, None, 2, 1),
        rec(t0, 3, "a", 2, 1, None, 3, 1),
        rec(t0, 4, "a", 3, 1, None, 4, 1),
    ]);
    assert_eq!(iter_gap_vus(&refs(&l)), 2);
}

#[test]
fn distinct_vus_counts() {
    let t0 = Instant::now();
    let l = log([1, 1, 2, 9]
        .iter()
        .enumerate()
        .map(|(n, v)| rec(t0, n as u64, "a", *v, 0, None, 0, 1))
        .collect());
    assert_eq!(distinct_vus(&refs(&l)), 3);
}

#[test]
fn loop_index_counts_by_l() {
    let t0 = Instant::now();
    let l = log([0, 0, 1, 2, 2, 2]
        .iter()
        .enumerate()
        .map(|(n, l)| rec(t0, n as u64, "l", 1, 0, Some(*l), 0, 1))
        .collect());
    assert_eq!(
        loop_index_counts(&refs(&l)),
        BTreeMap::from([(0, 2), (1, 1), (2, 3)])
    );
}

/// (스텝, 시작 ms, 걸린 ms)로 (v1, i0) 묶음 기록을 만든다.
fn group_log(items: &[(&str, u64, u64)]) -> CaseLog {
    let t0 = Instant::now();
    log(items
        .iter()
        .enumerate()
        .map(|(n, (s, start, dur))| rec(t0, n as u64, s, 1, 0, None, *start, *dur))
        .collect())
}

#[test]
fn parallel_groups_complete() {
    let g = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("z", 40, 5),
    ]));
    assert_eq!(g.complete, 1);
    assert_eq!(g.not_concurrent, 0);
    assert_eq!(g.p3_before_p2, 0);
    assert_eq!(g.z_before_group, 0);
    assert_eq!(g.durations_us, vec![36000]);
}

#[test]
fn parallel_groups_incomplete_not_counted() {
    let g = parallel_groups(&group_log(&[("p1", 0, 10), ("p2", 0, 30)]));
    assert_eq!(g.complete, 0);
    assert_eq!(g.not_concurrent, 0);
    assert_eq!(g.p3_before_p2, 0);
    assert!(g.durations_us.is_empty());
}

#[test]
fn parallel_groups_not_concurrent() {
    let g = parallel_groups(&group_log(&[("p1", 0, 10), ("p2", 15, 30), ("p3", 50, 5)]));
    assert_eq!(g.complete, 1);
    assert_eq!(g.not_concurrent, 1);
}

#[test]
fn parallel_groups_p3_before_p2() {
    let g = parallel_groups(&group_log(&[("p1", 0, 10), ("p2", 0, 30), ("p3", 20, 5)]));
    assert_eq!(g.complete, 1);
    assert_eq!(g.not_concurrent, 0);
    assert_eq!(g.p3_before_p2, 1);
}

#[test]
fn parallel_groups_z_early() {
    let g = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("z", 30, 5),
    ]));
    assert_eq!(g.complete, 1);
    assert_eq!(g.z_before_group, 1);
}

#[test]
fn parallel_groups_duplicate_step() {
    let normal = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("z", 40, 5),
    ]));
    assert_eq!(normal.duplicate_step, 0);
    let twice = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("p1", 37, 2),
        ("z", 40, 5),
    ]));
    assert_eq!(twice.duplicate_step, 1);
    let z_twice = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("z", 40, 5),
        ("z", 50, 5),
    ]));
    assert_eq!(z_twice.duplicate_step, 1);
    // 한 반복에 두 스텝이 겹쳐 와도 반복 하나로 센다.
    let both = parallel_groups(&group_log(&[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p2", 1, 30),
        ("p3", 31, 5),
        ("p3", 32, 5),
    ]));
    assert_eq!(both.duplicate_step, 1);
}

#[test]
fn setup_truth_s_ok_vus() {
    // v1은 s에 두 번 200을 받아도 한 VU다. v0은 500.
    let t = setup_truth(&setup_log(&[(0, 500), (1, 200), (1, 200), (2, 200)], &[]));
    assert_eq!(t.s_ok_vus, 2);
    assert_eq!(t.s_ok, 3);
    let none = setup_truth(&setup_log(&[(0, 500)], &[]));
    assert_eq!(none.s_ok_vus, 0);
}

#[test]
fn parallel_groups_z_without_group() {
    let g = parallel_groups(&group_log(&[("p1", 0, 10), ("p2", 0, 30), ("z", 40, 5)]));
    assert_eq!(g.complete, 0);
    assert_eq!(g.z_before_group, 1);
}

/// s: (v, status), m: (v, k). 시각은 s가 0ms부터 10ms 간격 5ms 걸림, m은 1000ms 이후.
fn setup_log(s: &[(u32, u16)], m: &[(u32, &str)]) -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for (n, (v, status)) in s.iter().enumerate() {
        let mut r = rec(t0, out.len() as u64, "s", *v, 0, None, n as u64 * 10, 5);
        r.status = *status;
        out.push(r);
    }
    for (n, (v, k)) in m.iter().enumerate() {
        let mut r = rec(
            t0,
            out.len() as u64,
            "m",
            *v,
            n as u32,
            None,
            1000 + n as u64 * 10,
            5,
        );
        r.tags.k = Some(k.to_string());
        out.push(r);
    }
    log(out)
}

const S: [(u32, u16); 3] = [(0, 500), (1, 200), (2, 200)];

#[test]
fn setup_truth_counts() {
    let t = setup_truth(&setup_log(&S, &[(1, "t1"), (1, "t1"), (2, "t2")]));
    assert_eq!(t.s_total, 3);
    assert_eq!(t.s_ok, 2);
    assert_eq!(t.s_failed, 1);
    assert_eq!(t.s_vus, 3);
    assert_eq!(t.m_vus, 2);
    assert_eq!(t.m_from_failed_vu, 0);
    assert_eq!(t.wrong_k, 0);
    assert_eq!(t.m_before_s, 0);
}

#[test]
fn setup_truth_m_from_failed_vu() {
    let t = setup_truth(&setup_log(
        &S,
        &[(1, "t1"), (1, "t1"), (2, "t2"), (0, "t0")],
    ));
    assert_eq!(t.m_from_failed_vu, 1);
    assert_eq!(t.wrong_k, 0);
}

#[test]
fn setup_truth_wrong_k() {
    let t = setup_truth(&setup_log(&S, &[(1, "t2"), (1, "t1"), (2, "t2")]));
    assert_eq!(t.wrong_k, 1);
    assert_eq!(t.m_from_failed_vu, 0);
}

#[test]
fn setup_truth_m_before_s() {
    let mut l = setup_log(&S, &[(1, "t1"), (2, "t2")]);
    let s_head = l
        .records
        .iter()
        .find(|r| r.tags.step == "s" && r.tags.v == Some(1))
        .unwrap()
        .t_head
        .unwrap();
    let m = l
        .records
        .iter_mut()
        .find(|r| r.tags.step == "m" && r.tags.v == Some(1))
        .unwrap();
    m.t_read = s_head - Duration::from_millis(1);
    let t = setup_truth(&l);
    assert_eq!(t.m_before_s, 1);
    assert_eq!(t.wrong_k, 0);
}

#[test]
fn expected_order_parallel_is_empty() {
    let want = expected_order(&structure("parallel"));
    assert!(want(1, 0, &[]).is_empty());
}

#[test]
fn checks_sort_by_seq_not_vec_position() {
    let t0 = Instant::now();
    // 순번 순서로는 a(0–5ms) → b(6–26ms)라 겹침·순서 위반이 없다. Vec에는 b가 먼저 놓인다.
    let l = log(vec![
        rec(t0, 1, "b", 1, 0, None, 6, 20),
        rec(t0, 0, "a", 1, 0, None, 0, 5),
    ]);
    assert_eq!(vu_overlaps(&refs(&l)), 0);
    assert_eq!(
        order_violations(&refs(&l), &*expected_order(&structure("steps"))),
        0
    );
}

#[test]
fn tag_problem_missing_i() {
    let t0 = Instant::now();
    let mut r = iter_log(t0, 1, 0, &[("a", None), ("b", None), ("c", None)]);
    r[1].tags.i = None;
    assert!(tag_problem(&structure("steps"), &log(r)));
}

#[test]
fn setup_truth_s_without_head_counts_m_before_s() {
    let mut l = setup_log(&S, &[(1, "t1"), (2, "t2")]);
    let s = l
        .records
        .iter_mut()
        .find(|r| r.tags.step == "s" && r.tags.v == Some(1))
        .unwrap();
    s.t_head = None;
    assert_eq!(setup_truth(&l).m_before_s, 1);
}

#[test]
fn setup_truth_m_from_vu_without_s() {
    let t = setup_truth(&setup_log(&S, &[(1, "t1"), (7, "t7")]));
    assert_eq!(t.m_from_failed_vu, 1);
    assert_eq!(t.wrong_k, 0);
}

#[test]
fn shard_ranges_hand_table() {
    assert_eq!(shard_ranges(10, 3), [(0, 4), (4, 3), (7, 3)]);
    assert_eq!(shard_ranges(5, 3), [(0, 2), (2, 2), (4, 1)]);
    assert_eq!(shard_ranges(20, 2), [(0, 10), (10, 10)]);
    assert_eq!(shard_ranges(7, 3), [(0, 3), (3, 2), (5, 2)]);
    assert_eq!(shard_ranges(2, 3), [(0, 1), (1, 1), (2, 0)]);
    assert_eq!(shard_ranges(4, 1), [(0, 4)]);
    assert!(shard_ranges(4, 0).is_empty());
}

/// v가 0·3·4·9·12인 기록 다섯과 v가 없는 기록 하나.
fn v_log() -> CaseLog {
    let t0 = Instant::now();
    let mut records: Vec<Record> = [0u32, 3, 4, 9, 12]
        .iter()
        .enumerate()
        .map(|(n, v)| rec(t0, n as u64, "a", *v, 0, None, n as u64 * 100, 5))
        .collect();
    let mut no_v = rec(t0, 5, "a", 0, 0, None, 500, 5);
    no_v.tags.v = None;
    records.push(no_v);
    log(records)
}

#[test]
fn by_range_groups_by_v() {
    let l = v_log();
    let groups = by_range(&refs(&l), &shard_ranges(10, 3));
    let lens: Vec<usize> = groups.iter().map(|g| g.len()).collect();
    assert_eq!(lens, [2, 1, 1]);
}

#[test]
fn out_of_range_counts() {
    let l = v_log();
    assert_eq!(out_of_range(&refs(&l), 10), 1);
    assert_eq!(out_of_range(&refs(&l), 13), 0);
}

/// i 번호들을 가진 기록(순번은 줄 순서).
fn i_log(numbers: &[u32]) -> CaseLog {
    let t0 = Instant::now();
    log(numbers
        .iter()
        .enumerate()
        .map(|(n, i)| rec(t0, n as u64, "a", 0, *i, None, n as u64 * 100, 5))
        .collect())
}

#[test]
fn iter_duplicates_counts_numbers_not_records() {
    let l = i_log(&[0, 1, 1, 1, 2, 3, 3]);
    assert_eq!(iter_duplicates(&refs(&l)), 2);
}

#[test]
fn iter_holes_before_tail_cases() {
    let with_holes: Vec<u32> = (0..=20).filter(|i| *i != 5 && *i != 19).collect();
    let l = i_log(&with_holes);
    assert_eq!(iter_holes_before_tail(&refs(&l), 3), 1);
    assert_eq!(iter_holes_before_tail(&refs(&l), 16), 0);
    assert_eq!(iter_holes_before_tail(&refs(&l), 15), 1);
    let full: Vec<u32> = (0..=20).collect();
    let l = i_log(&full);
    assert_eq!(iter_holes_before_tail(&refs(&l), 3), 0);
    let l = i_log(&[]);
    assert_eq!(iter_holes_before_tail(&refs(&l), 3), 0);
    let l = i_log(&[7]);
    assert_eq!(iter_holes_before_tail(&refs(&l), 3), 5);
}

#[test]
fn order_redirect() {
    let id = "redirect";
    assert_eq!(order_count(id, 0, &[("hop", None), ("land", None)]), 0);
    assert_eq!(order_count(id, 0, &[("hop", None)]), 0);
    assert_eq!(order_count(id, 0, &[("land", None), ("hop", None)]), 1);
    assert_eq!(order_count(id, 0, &[("hop", None), ("hop", None)]), 1);
}

#[test]
fn tag_problem_redirect_land_is_known_step() {
    let t0 = Instant::now();
    let s = structure("redirect");
    let ok = log(iter_log(t0, 1, 0, &[("hop", None), ("land", None)]));
    assert!(!tag_problem(&s, &ok));
    let mut r = iter_log(t0, 1, 0, &[("hop", None), ("land", None)]);
    r[1].tags.v = None;
    assert!(tag_problem(&s, &log(r)));
}
