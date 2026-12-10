use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use handicap_verify::cases::{
    CaseSpec, MARK_DONE, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C, STEP_ID, Shape, Suite,
    crit_fail_case, crit_pass_case, piece_b_cases, structure_cases, suite,
};
use handicap_verify::compare::{
    CaseOutcome, EXTRA_ROWS, Item, Reference, Source, Verdict, compare_any, compare_structured,
};
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::stats::{nearest_rank, truth_stats};
use handicap_verify::structure::{TAG_PROBLEM_REASON, parallel_groups};
use handicap_verify::tolerance::Tolerances;
use serde_json::{Value, json};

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

fn spec(id: &str) -> CaseSpec {
    structure_cases()
        .into_iter()
        .chain(piece_b_cases())
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("시험 {id} 없음"))
}

fn node(spec: &CaseSpec) -> &'static str {
    spec.structure.as_ref().unwrap().node_id.unwrap()
}

fn step_id(spec: &CaseSpec, name: &str) -> &'static str {
    spec.structure
        .as_ref()
        .unwrap()
        .steps
        .iter()
        .find(|d| d.name == name)
        .unwrap()
        .id
}

fn tol() -> Tolerances {
    Tolerances::uniform(5_000, 20, 0.005)
}

fn one(r: Value) -> BTreeMap<String, Value> {
    BTreeMap::from([(String::new(), r)])
}

fn items(o: CaseOutcome) -> Vec<Item> {
    match o {
        CaseOutcome::Compared(v) => v,
        CaseOutcome::ExecFailed(m) => panic!("ExecFailed: {m}"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

fn find<'a>(items: &'a [Item], section: &str, label: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.section.as_deref() == Some(section) && i.label == label)
        .unwrap_or_else(|| panic!("{section} / {label} 없음"))
}

fn run(spec: &CaseSpec, l: &CaseLog, report: Value) -> Vec<Item> {
    items(compare_structured(spec, l, &one(report), &tol()))
}

fn assert_all_match(v: &[Item]) {
    for i in v {
        assert_eq!(
            i.verdict,
            Verdict::Match,
            "{:?} / {} : 정답 {} · 값 {}",
            i.section,
            i.label,
            i.truth,
            i.measured
        );
    }
}

fn last_us(r: &Record) -> u64 {
    r.t_last.unwrap().duration_since(r.t_read).as_micros() as u64
}

fn stats_json(samples: Vec<u64>) -> Value {
    match truth_stats(samples) {
        None => Value::Null,
        Some(t) => json!({
            "count": t.n, "min_us": t.min_us, "mean_us": t.mean_us, "p50_us": t.p50_us,
            "p90_us": t.p90_us, "p95_us": t.p95_us, "p99_us": t.p99_us, "max_us": t.max_us,
            "stdev_us": 0, "capped": false
        }),
    }
}

fn codes(rs: &[&Record]) -> Value {
    let mut m: BTreeMap<String, u64> = BTreeMap::new();
    for r in rs {
        match r.ending {
            Ending::Responded => *m.entry(r.status.to_string()).or_default() += 1,
            Ending::ClosedBeforeResponse => *m.entry("0".to_string()).or_default() += 1,
            _ => {}
        }
    }
    json!(m)
}

fn errors(rs: &[&Record]) -> u64 {
    rs.iter()
        .filter(|r| match r.ending {
            Ending::Responded => r.status >= 400,
            Ending::ClosedBeforeResponse => true,
            _ => false,
        })
        .count() as u64
}

fn passed(rs: &[&Record]) -> Vec<u64> {
    rs.iter()
        .filter(|r| r.t_head.is_some() && r.status < 400)
        .map(|r| last_us(r))
        .collect()
}

/// 기록에 맞는 리포트. 시험 정의의 본 스텝마다 줄을 낸다(기록 0건 스텝 포함). 구조 칸은 비어 있다.
/// 리다이렉트 시험은 요청 수를 처음 요청(hop)에서, 상태 코드·통계를 마지막 응답에서 만든다.
fn matching_report(spec: &CaseSpec, l: &CaseLog) -> Value {
    let s = spec.structure.as_ref().unwrap();
    let redirect = s.shape == Shape::Redirect;
    let setup: Vec<&str> = s.steps.iter().filter(|d| d.setup).map(|d| d.name).collect();
    let followed: Vec<&str> = s
        .steps
        .iter()
        .filter(|d| d.followed)
        .map(|d| d.name)
        .collect();
    let main: Vec<&Record> = l
        .records
        .iter()
        .filter(|r| !setup.contains(&r.tags.step.as_str()))
        .collect();
    let counted: Vec<&Record> = main
        .iter()
        .copied()
        .filter(|r| !followed.contains(&r.tags.step.as_str()))
        .collect();
    let answered: Vec<&Record> = if redirect {
        main.iter()
            .copied()
            .filter(|r| followed.contains(&r.tags.step.as_str()) || r.status != 302)
            .collect()
    } else {
        counted.clone()
    };
    let mut steps = Vec::new();
    let mut basis = Vec::new();
    for d in s.steps.iter().filter(|d| !d.setup && !d.followed) {
        let rs: Vec<&Record> = counted
            .iter()
            .copied()
            .filter(|r| r.tags.step == d.name)
            .collect();
        let ans: &[&Record] = if redirect { &answered } else { &rs };
        steps.push(json!({
            "step_id": d.id, "count": rs.len(), "error_count": errors(ans),
            "status_counts": codes(ans), "loop_breakdown": []
        }));
        basis.push(json!({ "step_id": d.id, "header": null, "body": stats_json(passed(ans)) }));
    }
    let all = passed(&answered);
    json!({
        "summary": {
            "count": counted.len(), "errors": errors(&answered), "rps": 0.0,
            "stats": stats_json(all.clone())
        },
        "status_distribution": codes(&answered),
        "windows": [{ "count": counted.len(), "n": all.len() }],
        "steps": steps,
        "sample": { "selected": "passed", "default": "passed", "split": false },
        "latency_basis": { "selected": "body", "steps": basis }
    })
}

/// 리포트의 `worker_breakdown`에 (요청 수, 오류 수) 줄을 차례로 넣는다.
fn with_workers(mut report: Value, rows: &[(u64, u64)]) -> Value {
    report["worker_breakdown"] = json!(
        rows.iter()
            .enumerate()
            .map(|(k, (count, errors))| json!({
                "worker_id": format!("W{k}"), "count": count, "errors": errors,
                "p50_ms": 0, "p95_ms": 0, "p99_ms": 0
            }))
            .collect::<Vec<_>>()
    );
    report
}

fn step_row<'a>(r: &'a mut Value, id: &str) -> &'a mut Value {
    r["steps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|x| x["step_id"] == id)
        .unwrap()
}

/// 한 스텝 기록의 l별 건수로 만든 `loop_breakdown`.
fn breakdown(l: &CaseLog, step: &str) -> Value {
    let mut m: BTreeMap<u32, u64> = BTreeMap::new();
    for r in l.records.iter().filter(|r| r.tags.step == step) {
        *m.entry(r.tags.l.unwrap()).or_default() += 1;
    }
    json!(
        m.into_iter()
            .map(|(k, c)| json!({ "loop_index": k, "count": c, "error_count": 0 }))
            .collect::<Vec<_>>()
    )
}

fn sections(v: &[Item]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in v {
        let s = i.section.clone().expect("소제목");
        if out.last() != Some(&s) {
            out.push(s);
        }
    }
    out
}

// ── steps ──

/// VU 0·1 × 반복 3, 스텝 a 5ms → b 20ms → c 40ms. v0 i0의 c는 500.
fn steps_log() -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for v in 0..2u32 {
        for i in 0..3u32 {
            for (n, (step, dur)) in [("a", 5), ("b", 20), ("c", 40)].into_iter().enumerate() {
                let start = u64::from(v) * 10_000 + u64::from(i) * 300 + n as u64 * 100;
                out.push(rec(t0, out.len() as u64, step, v, i, None, start, dur));
            }
        }
    }
    out[2].status = 500;
    log(out)
}

#[test]
fn steps_all_match() {
    let sp = spec("steps");
    let l = steps_log();
    let v = run(&sp, &l, matching_report(&sp, &l));
    assert_all_match(&v);
    assert_eq!(
        sections(&v),
        vec!["run 전체", "스텝 a", "스텝 b", "스텝 c", "구조"]
    );
    assert_eq!(find(&v, "스텝 c", "상태 코드 500").truth, 1.0);
    for label in [
        "본문까지 최소",
        "본문까지 평균",
        "본문까지 p50",
        "본문까지 p95",
        "본문까지 p99",
    ] {
        find(&v, "run 전체", label);
        find(&v, "스텝 b", label);
    }
    for label in [
        "요청 수",
        "오류 수",
        "상태 코드 합계 = 요청 수",
        "초별 합계 = 요청 수",
    ] {
        find(&v, "run 전체", label);
    }
    assert!(v.iter().all(|i| i.band.is_none()));
}

#[test]
fn step_count_off_by_one_is_mismatch() {
    let sp = spec("steps");
    let mut l = steps_log();
    let report = matching_report(&sp, &l);
    let t0 = l.records[0].t_read;
    let seq = l.records.len() as u64;
    l.records.push(rec(t0, seq, "b", 0, 3, None, 5_000, 20));
    let v = run(&sp, &l, report);
    assert_eq!(find(&v, "스텝 b", "요청 수").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "run 전체", "요청 수").verdict, Verdict::Mismatch);
}

#[test]
fn missing_step_row_is_mismatch() {
    let sp = spec("steps");
    let l = steps_log();
    let mut report = matching_report(&sp, &l);
    let c = step_id(&sp, "c");
    report["steps"]
        .as_array_mut()
        .unwrap()
        .retain(|x| x["step_id"] != c);
    let v = run(&sp, &l, report);
    let it = find(&v, "스텝 c", "요청 수");
    assert!(it.measured.is_nan());
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(
        find(&v, "run 전체", "스텝 합계 = 요청 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn extra_report_step_is_mismatch() {
    let sp = spec("steps");
    let l = steps_log();
    let mut report = matching_report(&sp, &l);
    report["steps"].as_array_mut().unwrap().push(json!({
        "step_id": "01HX0000000000000000000099", "count": 0, "error_count": 0,
        "status_counts": {}, "loop_breakdown": []
    }));
    let v = run(&sp, &l, report);
    let it = find(&v, "run 전체", "리포트에만 있는 스텝 수");
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(it.measured, 1.0);
}

#[test]
fn tag_problem_is_exec_failure() {
    let sp = spec("steps");
    let mut l = steps_log();
    let report = matching_report(&sp, &l);
    l.records[4].tags.broken = true;
    match compare_structured(&sp, &l, &one(report), &tol()) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, TAG_PROBLEM_REASON),
        CaseOutcome::Compared(_) => panic!("실행 실패여야 한다"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

#[test]
fn overlap_and_order_and_gap_rows() {
    let sp = spec("steps");
    let l = steps_log();
    let v = run(&sp, &l, matching_report(&sp, &l));
    for label in [
        "VU 번호 겹침",
        "스텝 순서가 어긋난 반복",
        "반복 번호가 빠진 VU",
    ] {
        let it = find(&v, "구조", label);
        assert_eq!(it.reference, Reference::Expected, "{label}");
        assert_eq!(it.measured_by, Source::TruthServer, "{label}");
        assert_eq!(it.verdict, Verdict::Match, "{label}");
    }
}

#[test]
fn overlap_is_mismatch() {
    let sp = spec("steps");
    let mut l = steps_log();
    // v0 i0의 b(100ms 시작)를 a(0–5ms) 안으로 옮긴다.
    let shift = Duration::from_millis(98);
    let b = &mut l.records[1];
    b.t_read -= shift;
    b.t_head = b.t_head.map(|h| h - shift);
    b.t_last = b.t_last.map(|h| h - shift);
    let v = run(&sp, &l, matching_report(&sp, &l));
    let it = find(&v, "구조", "VU 번호 겹침");
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(it.measured, 1.0);
}

#[test]
fn order_is_mismatch() {
    let sp = spec("steps");
    let mut l = steps_log();
    l.records[0].seq = 1;
    l.records[1].seq = 0;
    let v = run(&sp, &l, matching_report(&sp, &l));
    assert_eq!(
        find(&v, "구조", "스텝 순서가 어긋난 반복").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn gap_is_mismatch() {
    let sp = spec("steps");
    let mut l = steps_log();
    l.records
        .retain(|r| !(r.tags.v == Some(0) && r.tags.i == Some(1)));
    let v = run(&sp, &l, matching_report(&sp, &l));
    assert_eq!(
        find(&v, "구조", "반복 번호가 빠진 VU").verdict,
        Verdict::Mismatch
    );
}

// ── loop ──

/// VU 0·1 × 반복 2, 한 반복 = l(0) l(1) l(2) t.
fn loop_log() -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for v in 0..2u32 {
        for i in 0..2u32 {
            let lines = [("l", Some(0)), ("l", Some(1)), ("l", Some(2)), ("t", None)];
            for (n, (step, l)) in lines.into_iter().enumerate() {
                let start = u64::from(v) * 10_000 + u64::from(i) * 500 + n as u64 * 100;
                out.push(rec(t0, out.len() as u64, step, v, i, l, start, 10));
            }
        }
    }
    log(out)
}

fn loop_report(sp: &CaseSpec, l: &CaseLog) -> Value {
    let mut r = matching_report(sp, l);
    step_row(&mut r, step_id(sp, "l"))["loop_breakdown"] = json!([
        { "loop_index": 0, "count": 4, "error_count": 0 },
        { "loop_index": 1, "count": 4, "error_count": 0 },
        { "loop_index": 2, "count": 4, "error_count": 0 }
    ]);
    r
}

#[test]
fn loop_counts_match() {
    let sp = spec("loop");
    let l = loop_log();
    let v = run(&sp, &l, loop_report(&sp, &l));
    assert_all_match(&v);
    for label in [
        "회차 1 요청 수",
        "회차 2 요청 수",
        "회차 3 요청 수",
        "회차 줄 수",
    ] {
        assert_eq!(find(&v, "구조", label).verdict, Verdict::Match);
    }
    assert_eq!(find(&v, "구조", "회차 줄 수").truth, 3.0);
}

#[test]
fn loop_moved_tag_is_mismatch() {
    let sp = spec("loop");
    let l0 = loop_log();
    let report = loop_report(&sp, &l0);
    let mut l = l0;
    let r = l.records.iter_mut().find(|r| r.tags.l == Some(2)).unwrap();
    r.tags.l = Some(1);
    let v = run(&sp, &l, report);
    assert_eq!(
        find(&v, "구조", "회차 2 요청 수").verdict,
        Verdict::Mismatch
    );
    assert_eq!(
        find(&v, "구조", "회차 3 요청 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn loop_overflow_row_is_mismatch() {
    let sp = spec("loop");
    let l = loop_log();
    let mut report = loop_report(&sp, &l);
    step_row(&mut report, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "loop_index": null, "count": 1, "error_count": 0 }));
    let v = run(&sp, &l, report);
    assert_eq!(
        find(&v, "구조", "상한을 넘은 회차 줄").verdict,
        Verdict::Mismatch
    );
}

// ── loop_while ──

/// v1의 반복 i마다 w(l=0)…w(l=i%3, done) → t.
fn while_log(iters: &[u32]) -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for &i in iters {
        let last = i % 3;
        let mut n = 0u64;
        for l in 0..=last {
            let mut r = rec(
                t0,
                out.len() as u64,
                "w",
                1,
                i,
                Some(l),
                u64::from(i) * 1_000 + n * 100,
                10,
            );
            if l == last {
                r.mark = MARK_DONE;
            }
            out.push(r);
            n += 1;
        }
        out.push(rec(
            t0,
            out.len() as u64,
            "t",
            1,
            i,
            None,
            u64::from(i) * 1_000 + n * 100,
            5,
        ));
    }
    log(out)
}

fn while_report(sp: &CaseSpec, l: &CaseLog, entered: u64, passes: u64, buckets: Value) -> Value {
    let mut r = matching_report(sp, l);
    step_row(&mut r, step_id(sp, "w"))["loop_breakdown"] = breakdown(l, "w");
    r["loop_exits"] = json!([{
        "step_id": node(sp), "entered": entered, "passes": passes,
        "exhausted": 0, "truncated": 0, "buckets": buckets
    }]);
    r
}

fn bucket(pass: Value, completed: u64) -> Value {
    json!({ "pass": pass, "completed": completed, "exhausted": 0, "truncated": 0 })
}

fn three_buckets() -> Value {
    json!([
        bucket(json!(1), 1),
        bucket(json!(2), 1),
        bucket(json!(3), 1)
    ])
}

#[test]
fn while_completed_exact() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, three_buckets()));
    assert_all_match(&v);
    for label in [
        "1회차에서 끝난 반복 수",
        "2회차에서 끝난 반복 수",
        "3회차에서 끝난 반복 수",
        "회차 칸을 넘은 종료 줄",
        "시작한 회차 수",
        "반복 진입 수",
        "최대 횟수에 닿은 반복 수",
        "마치지 못한 반복 수",
        "회차 1 요청 수",
        "상한을 넘은 회차 줄",
    ] {
        find(&v, "구조", label);
    }
    assert_eq!(find(&v, "구조", "회차 1 요청 수").truth, 3.0);
}

#[test]
fn while_completed_off_is_mismatch() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let b = json!([
        bucket(json!(1), 1),
        bucket(json!(2), 2),
        bucket(json!(3), 1)
    ]);
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, b));
    assert_eq!(
        find(&v, "구조", "2회차에서 끝난 반복 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn while_missing_bucket_is_zero() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1]);
    let b = json!([bucket(json!(1), 1), bucket(json!(2), 1)]);
    let v = run(&sp, &l, while_report(&sp, &l, 2, 3, b));
    let it = find(&v, "구조", "3회차에서 끝난 반복 수");
    assert_eq!((it.truth, it.measured), (0.0, 0.0));
    assert_eq!(it.verdict, Verdict::Match);
}

#[test]
fn while_extra_pass_bucket_is_judged() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut b = three_buckets();
    b.as_array_mut().unwrap().push(bucket(json!(4), 1));
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, b));
    assert_eq!(
        find(&v, "구조", "4회차에서 끝난 반복 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn missing_loop_exits_block_is_mismatch() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut report = while_report(&sp, &l, 3, 6, three_buckets());
    report.as_object_mut().unwrap().remove("loop_exits");
    let v = run(&sp, &l, report);
    for label in ["시작한 회차 수", "1회차에서 끝난 반복 수"] {
        let it = find(&v, "구조", label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
}

#[test]
fn while_null_pass_bucket_is_mismatch() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut b = three_buckets();
    b.as_array_mut().unwrap().push(bucket(Value::Null, 1));
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, b));
    assert_eq!(
        find(&v, "구조", "회차 칸을 넘은 종료 줄").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn band_edges() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    for (passes, want) in [
        (5, Verdict::Mismatch),
        (6, Verdict::Match),
        (7, Verdict::Match),
        (8, Verdict::Mismatch),
    ] {
        let v = run(&sp, &l, while_report(&sp, &l, 3, passes, three_buckets()));
        let it = find(&v, "구조", "시작한 회차 수");
        assert_eq!(it.verdict, want, "passes {passes}");
        assert_eq!(it.band, Some((6.0, 7.0)));
    }
    for (entered, want) in [
        (2, Verdict::Mismatch),
        (3, Verdict::Match),
        (4, Verdict::Match),
        (5, Verdict::Mismatch),
    ] {
        let v = run(&sp, &l, while_report(&sp, &l, entered, 6, three_buckets()));
        let it = find(&v, "구조", "반복 진입 수");
        assert_eq!(it.verdict, want, "entered {entered}");
        assert_eq!(it.band, Some((3.0, 4.0)));
    }
}

// ── branch ──

/// v1의 반복마다 d(그 kind로 답함) → 분기 스텝. cut_last면 마지막 반복의 분기 스텝이 없다.
fn branch_log(kinds: &[u8], cut_last: bool) -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for (i, &kind) in kinds.iter().enumerate() {
        let start = i as u64 * 1_000;
        let mut d = rec(t0, out.len() as u64, "d", 1, i as u32, None, start, 10);
        d.mark = kind;
        out.push(d);
        if cut_last && i + 1 == kinds.len() {
            continue;
        }
        let step = match kind {
            MARK_KIND_A => "ta",
            MARK_KIND_B => "tb",
            _ => "tc",
        };
        out.push(rec(
            t0,
            out.len() as u64,
            step,
            1,
            i as u32,
            None,
            start + 100,
            10,
        ));
    }
    log(out)
}

fn branch_report(sp: &CaseSpec, l: &CaseLog, branches: Value) -> Value {
    let mut r = matching_report(sp, l);
    r["if_breakdown"] = json!([{ "step_id": node(sp), "branches": branches }]);
    r
}

fn branch(name: &str, count: u64) -> Value {
    json!({ "branch": name, "count": count })
}

#[test]
fn branch_all_match() {
    let sp = spec("branch");
    let l = branch_log(&[MARK_KIND_A, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C], false);
    let b = json!([branch("then", 2), branch("elif_0", 1), branch("else", 1)]);
    let v = run(&sp, &l, branch_report(&sp, &l, b));
    assert_all_match(&v);
    let it = find(&v, "구조", "분기 결정 수 then (kind = a)");
    assert_eq!(it.band, Some((2.0, 2.0)));
    find(&v, "구조", "분기 결정 수 elif_0 (kind = b)");
    find(&v, "구조", "분기 결정 수 else (kind = c)");
    find(&v, "구조", "분기 결정 수 none");
    find(&v, "구조", "모르는 분기 이름의 결정 수");
}

#[test]
fn branch_unknown_label_is_mismatch() {
    let sp = spec("branch");
    let l = branch_log(&[MARK_KIND_A, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C], false);
    let b = json!([
        branch("then", 2),
        branch("elif_0", 1),
        branch("else", 1),
        branch("elif_1", 1)
    ]);
    let v = run(&sp, &l, branch_report(&sp, &l, b));
    assert_eq!(
        find(&v, "구조", "모르는 분기 이름의 결정 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn branch_band_both_sides() {
    let sp = spec("branch");
    let kinds = [MARK_KIND_A; 4];
    let l = branch_log(&kinds, true);
    for (then, want) in [
        (2, Verdict::Mismatch),
        (3, Verdict::Match),
        (4, Verdict::Match),
        (5, Verdict::Mismatch),
    ] {
        let v = run(
            &sp,
            &l,
            branch_report(&sp, &l, json!([branch("then", then)])),
        );
        let it = find(&v, "구조", "분기 결정 수 then (kind = a)");
        assert_eq!(it.verdict, want, "then {then}");
        assert_eq!(it.band, Some((3.0, 4.0)));
    }
}

#[test]
fn branch_none_row_must_be_absent_or_zero() {
    let sp = spec("branch");
    let l = branch_log(&[MARK_KIND_A, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C], false);
    let b = json!([
        branch("then", 2),
        branch("elif_0", 1),
        branch("else", 1),
        branch("none", 1)
    ]);
    let v = run(&sp, &l, branch_report(&sp, &l, b));
    assert_eq!(
        find(&v, "구조", "분기 결정 수 none").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn absent_branch_rows_measure_positive_zero() {
    let sp = spec("branch");
    let l = branch_log(&[MARK_KIND_A, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C], false);
    let b = json!([branch("then", 2), branch("elif_0", 1), branch("else", 1)]);
    let v = run(&sp, &l, branch_report(&sp, &l, b));
    for label in ["분기 결정 수 none", "모르는 분기 이름의 결정 수"] {
        let it = find(&v, "구조", label);
        assert_eq!(it.verdict, Verdict::Match, "{label}");
        assert_eq!(it.measured.to_bits(), 0.0_f64.to_bits(), "{label}");
    }
}

// ── parallel ──

/// v1의 반복마다 (스텝, 반복 안 시작 ms, 걸린 ms).
fn parallel_log(iters: &[&[(&str, u64, u64)]]) -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for (i, lines) in iters.iter().enumerate() {
        for &(step, start, dur) in lines.iter() {
            let s = i as u64 * 1_000 + start;
            out.push(rec(t0, out.len() as u64, step, 1, i as u32, None, s, dur));
        }
    }
    log(out)
}

const GROUP: &[(&str, u64, u64)] = &[("p1", 0, 10), ("p2", 0, 30), ("p3", 31, 5), ("z", 40, 5)];

/// 묶음 시간 p50·p95는 정답 서버 기록의 값(ms 내림).
fn parallel_report(sp: &CaseSpec, l: &CaseLog, count: u64) -> Value {
    let mut d = parallel_groups(l).durations_us;
    d.sort_unstable();
    let ms = |q| {
        if d.is_empty() {
            0
        } else {
            nearest_rank(&d, q) / 1000
        }
    };
    let mut r = matching_report(sp, l);
    r["group_latency"] = json!([{
        "step_id": node(sp), "count": count, "p50_ms": ms(500), "p95_ms": ms(950),
        "p99_ms": ms(990), "max_ms": ms(1000), "branches": []
    }]);
    r
}

#[test]
fn parallel_group_count_exact() {
    let sp = spec("parallel");
    let l = parallel_log(&[GROUP, GROUP, &[("p1", 0, 10), ("p2", 0, 30)]]);
    let v = run(&sp, &l, parallel_report(&sp, &l, 2));
    assert_all_match(&v);
    assert_eq!(find(&v, "구조", "동시 분기 묶음 수").truth, 2.0);
    for label in [
        "p1·p2가 겹치지 않은 묶음",
        "p3이 p2보다 먼저 나간 묶음",
        "z가 묶음보다 먼저 나간 반복",
        "묶음 시간 p50",
        "묶음 시간 p95",
    ] {
        find(&v, "구조", label);
    }
    let v = run(&sp, &l, parallel_report(&sp, &l, 3));
    assert_eq!(
        find(&v, "구조", "동시 분기 묶음 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn parallel_not_concurrent_is_mismatch() {
    let sp = spec("parallel");
    let l = parallel_log(&[
        GROUP,
        &[("p1", 0, 10), ("p2", 15, 30), ("p3", 50, 5), ("z", 60, 5)],
    ]);
    let v = run(&sp, &l, parallel_report(&sp, &l, 2));
    assert_eq!(
        find(&v, "구조", "p1·p2가 겹치지 않은 묶음").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn parallel_has_no_overlap_or_order_rows() {
    let sp = spec("parallel");
    let l = parallel_log(&[GROUP, GROUP]);
    let v = run(&sp, &l, parallel_report(&sp, &l, 2));
    let labels: Vec<&str> = v
        .iter()
        .filter(|i| i.section.as_deref() == Some("구조"))
        .map(|i| i.label.as_str())
        .collect();
    assert!(!labels.contains(&"VU 번호 겹침"));
    assert!(!labels.contains(&"스텝 순서가 어긋난 반복"));
    assert!(labels.contains(&"반복 번호가 빠진 VU"));
}

#[test]
fn parallel_duplicate_step_row() {
    let sp = spec("parallel");
    let label = "같은 스텝이 두 번 온 반복";
    let l = parallel_log(&[GROUP, GROUP]);
    let v = run(&sp, &l, parallel_report(&sp, &l, 2));
    assert_all_match(&v);
    let it = find(&v, "구조", label);
    assert_eq!((it.truth, it.measured), (0.0, 0.0));
    assert_eq!(
        (it.reference, it.measured_by),
        (Reference::Expected, Source::TruthServer)
    );
    let labels: Vec<&str> = v
        .iter()
        .filter(|i| i.section.as_deref() == Some("구조"))
        .map(|i| i.label.as_str())
        .collect();
    let at = |x: &str| labels.iter().position(|l| *l == x).unwrap();
    assert_eq!(at(label), at("z가 묶음보다 먼저 나간 반복") + 1);
    assert_eq!(at("묶음 시간 p50"), at(label) + 1);

    let twice: &[(&str, u64, u64)] = &[
        ("p1", 0, 10),
        ("p2", 0, 30),
        ("p3", 31, 5),
        ("p1", 37, 2),
        ("z", 40, 5),
    ];
    let l = parallel_log(&[GROUP, twice]);
    let v = run(&sp, &l, parallel_report(&sp, &l, 2));
    let it = find(&v, "구조", label);
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "스텝 p1", "요청 수").verdict, Verdict::Match);
}

#[test]
fn group_time_lower_bound() {
    let sp = spec("parallel");
    let l = parallel_log(&[GROUP]);
    let mut report = parallel_report(&sp, &l, 1);
    assert_eq!(report["group_latency"][0]["p50_ms"], 36);
    report["group_latency"][0]["p50_ms"] = json!(30);
    let v = run(&sp, &l, report);
    let it = find(&v, "구조", "묶음 시간 p50");
    assert_eq!(it.truth, 36.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

// ── setup ──

/// s: VU 0–9가 0ms부터 20ms(v0·v5는 500). m: 그 밖의 8 VU가 2건씩(k = t<v>).
fn setup_log() -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for v in 0..10u32 {
        let mut s = rec(t0, out.len() as u64, "s", v, 0, None, 0, 20);
        if v % 5 == 0 {
            s.status = 500;
        }
        out.push(s);
    }
    for v in (0..10u32).filter(|v| v % 5 != 0) {
        for i in 0..2u32 {
            let start = 1_000 + u64::from(i) * 100;
            let mut m = rec(t0, out.len() as u64, "m", v, i, None, start, 10);
            m.tags.k = Some(format!("t{v}"));
            out.push(m);
        }
    }
    log(out)
}

fn setup_report(sp: &CaseSpec, l: &CaseLog) -> Value {
    let mut r = matching_report(sp, l);
    r["setup"] = json!({
        "ok": 8, "failed": 2, "interrupted": 0,
        "steps": [{
            "step_id": step_id(sp, "s"), "count": 10, "errors": 2,
            "p50_ms": 20, "p95_ms": 20, "max_ms": 20,
            "status_counts": { "200": 8, "500": 2 },
            "failure_kinds": { "http_status": 2 }
        }]
    });
    r
}

#[test]
fn setup_counts_match() {
    let sp = spec("setup");
    let l = setup_log();
    let v = run(&sp, &l, setup_report(&sp, &l));
    assert_all_match(&v);
    assert_eq!(find(&v, "run 전체", "요청 수").truth, 16.0);
    for label in [
        "준비 요청 수",
        "준비 오류 수",
        "준비 상태 코드 200",
        "준비 상태 코드 500",
        "준비 실패 종류 http_status",
        "준비 성공 VU",
        "준비 실패 VU",
        "준비 중단 VU",
        "준비 요청을 보낸 VU 수",
        "본 스텝 줄에 섞인 준비 스텝",
        "준비에 실패한 VU가 보낸 본 요청",
        "본 요청을 보낸 VU 수",
        "넘겨받은 값이 다른 요청",
        "준비보다 먼저 나간 본 요청의 VU",
        "준비 응답 시간 p50",
    ] {
        find(&v, "구조", label);
    }
    assert_eq!(find(&v, "구조", "본 요청을 보낸 VU 수").truth, 8.0);
    assert_eq!(find(&v, "구조", "준비 요청을 보낸 VU 수").truth, 10.0);
    assert_eq!(sections(&v), vec!["run 전체", "스텝 m", "구조"]);
}

#[test]
fn main_vus_compared_to_setup_ok_vus() {
    let sp = spec("setup");
    let l = setup_log();
    let v = run(&sp, &l, setup_report(&sp, &l));
    let it = find(&v, "구조", "본 요청을 보낸 VU 수");
    assert_eq!(
        (it.reference, it.measured_by),
        (Reference::TruthServer, Source::TruthServer)
    );

    // s에 200을 받은 VU는 7인데 m을 보낸 VU는 8.
    let mut l = setup_log();
    let s1 = l
        .records
        .iter_mut()
        .find(|r| r.tags.step == "s" && r.tags.v == Some(1))
        .unwrap();
    s1.status = 500;
    let v = run(&sp, &l, setup_report(&sp, &l));
    let it = find(&v, "구조", "본 요청을 보낸 VU 수");
    assert_eq!((it.truth, it.measured), (7.0, 8.0));
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(
        (it.reference, it.measured_by),
        (Reference::TruthServer, Source::TruthServer)
    );
}

#[test]
fn setup_failed_off_is_mismatch() {
    let sp = spec("setup");
    let l = setup_log();
    let mut report = setup_report(&sp, &l);
    report["setup"]["failed"] = json!(1);
    let v = run(&sp, &l, report);
    assert_eq!(find(&v, "구조", "준비 실패 VU").verdict, Verdict::Mismatch);
}

#[test]
fn setup_wrong_k_is_mismatch() {
    let sp = spec("setup");
    let mut l = setup_log();
    let m = l.records.iter_mut().find(|r| r.tags.step == "m").unwrap();
    m.tags.k = Some("t9".to_string());
    let v = run(&sp, &l, setup_report(&sp, &l));
    assert_eq!(
        find(&v, "구조", "넘겨받은 값이 다른 요청").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn setup_step_in_main_rows_is_mismatch() {
    let sp = spec("setup");
    let l = setup_log();
    let mut report = setup_report(&sp, &l);
    report["steps"].as_array_mut().unwrap().push(json!({
        "step_id": step_id(&sp, "s"), "count": 0, "error_count": 0,
        "status_counts": {}, "loop_breakdown": []
    }));
    let v = run(&sp, &l, report);
    assert_eq!(
        find(&v, "구조", "본 스텝 줄에 섞인 준비 스텝").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn missing_setup_block_is_mismatch() {
    let sp = spec("setup");
    let l = setup_log();
    let v = run(&sp, &l, matching_report(&sp, &l));
    for label in ["준비 요청 수", "준비 성공 VU", "준비 응답 시간 p50"] {
        let it = find(&v, "구조", label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
}

// ── 기존 시험 ──

fn fixed_case() -> (CaseSpec, CaseLog, Value) {
    let sp = suite(Suite::Full)
        .into_iter()
        .find(|c| c.id == "fixed")
        .unwrap();
    let t0 = Instant::now();
    let l = log((0..10u64)
        .map(|n| {
            let mut r = rec(t0, n, "", 0, 0, None, n * 10, 20);
            r.tags = Tags::default();
            r
        })
        .collect());
    let stats = stats_json(vec![20_000; 10]);
    let report = json!({
        "summary": { "count": 10, "errors": 0, "rps": 100.0, "stats": stats },
        "windows": [{ "count": 10, "n": 10 }],
        "status_distribution": { "200": 10 },
        "steps": [{ "download": null }],
        "dropped": 0,
        "sample": { "selected": "all", "default": "all", "split": false },
        "latency_basis": {
            "selected": "body",
            "steps": [{ "step_id": STEP_ID, "header": stats, "body": stats }]
        }
    });
    (sp, l, report)
}

#[test]
fn compare_any_dispatches() {
    let (sp, l, report) = fixed_case();
    let v = items(compare_any(&sp, &l, &one(report), &tol()));
    assert!(!v.is_empty());
    assert!(v.iter().all(|i| i.section.is_none()));

    let sp = spec("steps");
    let l = steps_log();
    let v = items(compare_any(&sp, &l, &one(matching_report(&sp, &l)), &tol()));
    assert!(!v.is_empty());
    assert!(v.iter().all(|i| i.section.is_some()));
}

#[test]
fn existing_case_items_have_no_section_or_band() {
    let (sp, l, report) = fixed_case();
    let v = items(compare_any(&sp, &l, &one(report), &tol()));
    assert!(v.iter().all(|i| i.section.is_none() && i.band.is_none()));
}

#[test]
fn no_latency_basis_is_exec_failure() {
    let sp = spec("steps");
    let l = steps_log();
    let mut report = matching_report(&sp, &l);
    report.as_object_mut().unwrap().remove("latency_basis");
    assert!(matches!(
        compare_structured(&sp, &l, &one(report), &tol()),
        CaseOutcome::ExecFailed(_)
    ));
}

#[test]
fn missing_step_basis_row_is_one_mismatch() {
    let sp = spec("steps");
    let l = steps_log();
    let mut report = matching_report(&sp, &l);
    let b = step_id(&sp, "b");
    report["latency_basis"]["steps"]
        .as_array_mut()
        .unwrap()
        .retain(|x| x["step_id"] != b);
    let v = run(&sp, &l, report);
    let it = find(&v, "스텝 b", "본문까지 응답 시간 통계");
    assert!(it.measured.is_nan());
    assert_eq!(it.verdict, Verdict::Mismatch);
}

// ── 같은 열쇠의 줄이 둘 · 블록 없음 ──

#[test]
fn while_duplicate_bucket_is_mismatch() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut b = three_buckets();
    b.as_array_mut().unwrap().push(bucket(json!(2), 1));
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, b));
    let it = find(&v, "구조", "2회차에서 끝난 반복 수");
    assert_eq!(it.measured, 2.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

#[test]
fn loop_duplicate_index_row_is_mismatch() {
    let sp = spec("loop");
    let l = loop_log();
    let mut report = loop_report(&sp, &l);
    step_row(&mut report, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "loop_index": 1, "count": 4, "error_count": 0 }));
    let v = run(&sp, &l, report);
    let it = find(&v, "구조", "회차 2 요청 수");
    assert_eq!(it.measured, 8.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

#[test]
fn branch_duplicate_entry_is_mismatch() {
    let sp = spec("branch");
    let l = branch_log(&[MARK_KIND_A; 4], true);
    let b = json!([branch("then", 4), branch("then", 1)]);
    let v = run(&sp, &l, branch_report(&sp, &l, b));
    let it = find(&v, "구조", "분기 결정 수 then (kind = a)");
    assert_eq!(it.band, Some((3.0, 4.0)));
    assert_eq!(it.measured, 5.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

#[test]
fn missing_if_breakdown_block_is_mismatch() {
    let sp = spec("branch");
    // c로 답한 반복이 없어 else 띠는 [0, 0]이다.
    let l = branch_log(&[MARK_KIND_A, MARK_KIND_A, MARK_KIND_B], false);
    let v = run(&sp, &l, matching_report(&sp, &l));
    assert_eq!(
        find(&v, "구조", "분기 결정 수 else (kind = c)").band,
        Some((0.0, 0.0))
    );
    for label in [
        "분기 결정 수 then (kind = a)",
        "분기 결정 수 elif_0 (kind = b)",
        "분기 결정 수 else (kind = c)",
        "분기 결정 수 none",
    ] {
        let it = find(&v, "구조", label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
}

#[test]
fn missing_group_latency_block_is_mismatch() {
    let sp = spec("parallel");
    let l = parallel_log(&[GROUP, GROUP]);
    let v = run(&sp, &l, matching_report(&sp, &l));
    let it = find(&v, "구조", "동시 분기 묶음 수");
    assert!(it.measured.is_nan());
    assert_eq!(it.verdict, Verdict::Mismatch);
}

// ── 실측한 허용 폭 표 ──

#[test]
fn full_table_has_measured_values() {
    use handicap_verify::tolerance::Stat;
    const STATS: [Stat; 5] = [Stat::Min, Stat::Mean, Stat::P50, Stat::P95, Stat::P99];

    let full = Tolerances::for_os("macos", Suite::Full);
    for c in structure_cases() {
        let s = c.structure.as_ref().unwrap();
        let mut names = vec![""];
        names.extend(s.steps.iter().filter(|d| !d.setup).map(|d| d.name));
        for name in names {
            for st in STATS {
                let a = full.step_a_us(c.id, name, st);
                assert!(
                    a.is_some_and(|a| a >= 300),
                    "{} {name:?} {st:?}: {a:?}",
                    c.id
                );
            }
        }
    }
    assert!(full.group_a_ms("parallel", Stat::P50).is_some());
    assert!(full.group_a_ms("parallel", Stat::P95).is_some());
    assert_eq!(full.group_a_ms("steps", Stat::P50), None);
    assert_eq!(full.step_a_us("fixed", "", Stat::P50), None);

    let short = Tolerances::for_os("macos", Suite::Short);
    for name in ["", "a", "b", "c"] {
        assert!(
            short.step_a_us("steps", name, Stat::P50).is_some(),
            "{name:?}"
        );
        for st in [Stat::Min, Stat::Mean, Stat::P95, Stat::P99] {
            assert_eq!(short.step_a_us("steps", name, st), None, "{name:?} {st:?}");
        }
    }
    assert_eq!(short.group_a_ms("parallel", Stat::P50), None);
}

#[test]
fn structure_constants_are_pinned() {
    use handicap_verify::tolerance::Stat;
    let full = Tolerances::for_os("macos", Suite::Full);
    assert_eq!(full.step_a_us("steps", "", Stat::P50), Some(1_500));
    assert_eq!(full.step_a_us("steps", "c", Stat::P99), Some(2_400));
    assert_eq!(full.step_a_us("loop", "t", Stat::P50), Some(1_000));
    assert_eq!(full.step_a_us("loop_while", "w", Stat::Min), Some(1_000));
    assert_eq!(full.step_a_us("branch", "d", Stat::Mean), Some(1_300));
    assert_eq!(full.step_a_us("parallel", "p1", Stat::P99), Some(2_100));
    assert_eq!(full.step_a_us("parallel", "", Stat::P50), Some(1_300));
    assert_eq!(full.step_a_us("parallel", "z", Stat::P50), Some(1_200));
    assert_eq!(full.step_a_us("setup", "m", Stat::P95), Some(1_500));
    assert_eq!(full.step_a_us("setup", "s", Stat::P50), None);
    assert_eq!(full.step_a_us("steps", "a", Stat::P90), None);
    assert_eq!(full.step_a_us("steps", "a", Stat::Max), None);
    assert_eq!(full.group_a_ms("parallel", Stat::P50), Some(2));
    assert_eq!(full.group_a_ms("parallel", Stat::P95), Some(2));
    let short = Tolerances::for_os("macos", Suite::Short);
    assert_eq!(short.step_a_us("steps", "", Stat::P50), Some(11_000));
    assert_eq!(short.step_a_us("steps", "c", Stat::P50), Some(13_000));
}

// ── 리다이렉트 ──

/// (v, i)마다 hop(302, 1ms) 뒤 land(200, 10ms)가 겹치지 않게 이어진다.
fn redirect_log(n_vus: u32, n_iters: u32) -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for v in 0..n_vus {
        for i in 0..n_iters {
            let start = u64::from(v) * 10_000 + u64::from(i) * 100;
            let mut hop = rec(t0, out.len() as u64, "hop", v, i, None, start, 1);
            hop.status = 302;
            out.push(hop);
            out.push(rec(t0, out.len() as u64, "land", v, i, None, start + 2, 10));
        }
    }
    log(out)
}

const RAW_LABEL: &str = "정답 서버가 받은 요청 수(리다이렉트 포함)";
const REDIRECT_NOTE: &str = "위쪽은 판정하지 않음(리다이렉트 응답을 받고 다시 보내는 시간 포함)";

fn remove_where(l: &mut CaseLog, f: impl Fn(&Record) -> bool) {
    let pos = l.records.iter().position(f).expect("지울 기록");
    l.records.remove(pos);
}

#[test]
fn redirect_all_match() {
    let sp = spec("redirect");
    let l = redirect_log(5, 4);
    let v = run(&sp, &l, matching_report(&sp, &l));
    assert_all_match(&v);
    assert_eq!(find(&v, "run 전체", "요청 수").truth, 20.0);
    assert_eq!(find(&v, "run 전체", "상태 코드 200").truth, 20.0);
    assert!(v.iter().all(|i| i.label != "상태 코드 302"));
    let raw = find(&v, "구조", RAW_LABEL);
    assert_eq!((raw.measured, raw.truth), (40.0, 40.0));
    assert_eq!(raw.measured_by, Source::TruthServer);
    assert_eq!(sections(&v), vec!["run 전체", "스텝 hop", "구조"]);
}

#[test]
fn redirect_missing_land_is_mismatch() {
    let sp = spec("redirect");
    let mut l = redirect_log(5, 4);
    let report = matching_report(&sp, &l);
    remove_where(&mut l, |r| r.tags.step == "land");
    let v = run(&sp, &l, report);
    let raw = find(&v, "구조", RAW_LABEL);
    assert_eq!((raw.measured, raw.truth), (39.0, 40.0));
    assert_eq!(raw.verdict, Verdict::Mismatch);
    let c200 = find(&v, "run 전체", "상태 코드 200");
    assert_eq!((c200.measured, c200.truth), (20.0, 19.0));
    assert_eq!(c200.verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "run 전체", "요청 수").verdict, Verdict::Match);
}

#[test]
fn redirect_count_follows_hop_not_total() {
    let sp = spec("redirect");
    let l = redirect_log(5, 4);
    let mut report = matching_report(&sp, &l);
    report["summary"]["count"] = json!(40);
    step_row(&mut report, step_id(&sp, "hop"))["count"] = json!(40);
    let v = run(&sp, &l, report);
    assert_eq!(find(&v, "run 전체", "요청 수").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "스텝 hop", "요청 수").verdict, Verdict::Mismatch);
}

fn scale_stats(stats: &mut Value, f: impl Fn(u64) -> u64) {
    for k in ["min_us", "mean_us", "p50_us", "p95_us", "p99_us"] {
        let x = stats[k].as_u64().unwrap();
        stats[k] = json!(f(x));
    }
}

#[test]
fn redirect_latency_is_lower_only() {
    use handicap_verify::compare::Unit;
    let sp = spec("redirect");
    let l = redirect_log(5, 4);
    let hop = step_id(&sp, "hop");
    let scaled = |f: &dyn Fn(u64) -> u64| {
        let mut r = matching_report(&sp, &l);
        scale_stats(&mut r["summary"]["stats"], f);
        let row = r["latency_basis"]["steps"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|x| x["step_id"] == hop)
            .unwrap();
        scale_stats(&mut row["body"], f);
        run(&sp, &l, r)
    };
    let v = scaled(&|x| x * 100);
    let micros: Vec<&Item> = v.iter().filter(|i| i.unit == Unit::Micros).collect();
    assert_eq!(micros.len(), 10);
    for i in micros {
        assert_eq!(i.verdict, Verdict::Match, "{}", i.label);
        assert_eq!(i.upper, None);
        assert_eq!(i.note.as_deref(), Some(REDIRECT_NOTE));
    }
    let v = scaled(&|x| x / 2);
    assert!(
        v.iter()
            .filter(|i| i.unit == Unit::Micros)
            .any(|i| i.verdict == Verdict::Mismatch)
    );
}

#[test]
fn redirect_missing_stats_keep_their_own_note() {
    let sp = spec("redirect");
    let l = redirect_log(5, 4);
    let mut report = matching_report(&sp, &l);
    report["summary"]["stats"] = Value::Null;
    let v = run(&sp, &l, report);
    let it = find(&v, "run 전체", "본문까지 응답 시간 통계");
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(
        it.note.as_deref(),
        Some("리포트에 응답 시간 통계가 없음(정답 서버 칸은 p50)")
    );

    let mut report = matching_report(&sp, &l);
    let hop = step_id(&sp, "hop");
    let row = report["latency_basis"]["steps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|x| x["step_id"] == hop)
        .unwrap();
    row["body"] = Value::Null;
    let v = run(&sp, &l, report);
    let it = find(&v, "스텝 hop", "본문까지 응답 시간 통계");
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(
        it.note.as_deref(),
        Some("리포트에 이 스텝의 본문까지 통계가 없음(정답 서버 칸은 p50)")
    );
}

#[test]
fn redirect_hop_404_counts_as_last_response() {
    use handicap_verify::compare::Unit;
    let sp = spec("redirect");
    let mut l = redirect_log(5, 4);
    let first_hop = l.records.iter().position(|r| r.tags.step == "hop").unwrap();
    l.records[first_hop].status = 404;
    let (v0, i0) = (l.records[first_hop].tags.v, l.records[first_hop].tags.i);
    l.records
        .retain(|r| !(r.tags.step == "land" && r.tags.v == v0 && r.tags.i == i0));
    let report = matching_report(&sp, &l);
    assert_eq!(report["summary"]["count"], 20);
    assert_eq!(report["status_distribution"]["200"], 19);
    assert_eq!(report["status_distribution"]["404"], 1);
    assert_eq!(report["summary"]["errors"], 1);
    let v = run(&sp, &l, report);
    for i in v
        .iter()
        .filter(|i| i.unit == Unit::Count)
        .filter(|i| i.section.as_deref() != Some("구조"))
    {
        assert_eq!(i.verdict, Verdict::Match, "{:?} / {}", i.section, i.label);
    }
    let raw = find(&v, "구조", RAW_LABEL);
    assert_eq!((raw.measured, raw.truth), (39.0, 40.0));
    assert_eq!(raw.verdict, Verdict::Mismatch);
}

// ── 부하기 여러 대 ──

/// v 0..10 × i 0..3, 반복마다 a·b·c(200)가 이어진다. 구간 합 36·27·27.
fn fanout_vu_log() -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for v in 0..10u32 {
        for i in 0..3u32 {
            for (n, (step, dur)) in [("a", 5), ("b", 20), ("c", 40)].into_iter().enumerate() {
                let start = u64::from(v) * 10_000 + u64::from(i) * 300 + n as u64 * 100;
                out.push(rec(t0, out.len() as u64, step, v, i, None, start, dur));
            }
        }
    }
    log(out)
}

fn labels_of(v: &[Item], section: &str) -> Vec<String> {
    v.iter()
        .filter(|i| i.section.as_deref() == Some(section))
        .map(|i| i.label.clone())
        .collect()
}

const VU_WORKERS: &[(u64, u64)] = &[(27, 0), (36, 0), (27, 0)];

#[test]
fn fanout_vu_all_match() {
    let sp = spec("fanout_vu");
    let l = fanout_vu_log();
    let v = run(&sp, &l, with_workers(matching_report(&sp, &l), VU_WORKERS));
    assert_all_match(&v);
    assert_eq!(
        labels_of(&v, "구조"),
        vec![
            "VU 번호 겹침",
            "스텝 순서가 어긋난 반복",
            "반복 번호가 빠진 VU",
            "부하기 수",
            "VU 번호 수",
            "범위 밖 VU 번호의 요청",
            "부하기별 요청 수 ①",
            "부하기별 요청 수 ②",
            "부하기별 요청 수 ③",
            "부하기별 오류 수 ①",
            "부하기별 오류 수 ②",
            "부하기별 오류 수 ③",
            "부하기별 합계 = 요청 수",
        ]
    );
    assert_eq!(find(&v, "구조", "부하기별 요청 수 ①").truth, 36.0);
}

#[test]
fn fanout_moved_vu_is_mismatch() {
    let sp = spec("fanout_vu");
    let mut l = fanout_vu_log();
    let report = with_workers(matching_report(&sp, &l), VU_WORKERS);
    for r in l.records.iter_mut().filter(|r| r.tags.v == Some(9)) {
        r.tags.v = Some(0);
    }
    let v = run(&sp, &l, report);
    let first = find(&v, "구조", "부하기별 요청 수 ①");
    assert_eq!((first.truth, first.measured), (45.0, 36.0));
    assert_eq!(first.verdict, Verdict::Mismatch);
    let third = find(&v, "구조", "부하기별 요청 수 ③");
    assert_eq!((third.truth, third.measured), (18.0, 27.0));
    assert_eq!(third.verdict, Verdict::Mismatch);
}

#[test]
fn fanout_moved_vu_to_smaller_range_is_caught_by_vu_count() {
    let sp = spec("fanout_vu");
    let mut l = fanout_vu_log();
    let report = with_workers(matching_report(&sp, &l), VU_WORKERS);
    for r in l.records.iter_mut().filter(|r| r.tags.v == Some(3)) {
        r.tags.v = Some(4);
    }
    let v = run(&sp, &l, report);
    for label in [
        "부하기별 요청 수 ①",
        "부하기별 요청 수 ②",
        "부하기별 요청 수 ③",
    ] {
        assert_eq!(find(&v, "구조", label).verdict, Verdict::Match, "{label}");
    }
    let vus = find(&v, "구조", "VU 번호 수");
    assert_eq!((vus.truth, vus.measured), (10.0, 9.0));
    assert_eq!(vus.verdict, Verdict::Mismatch);
}

#[test]
fn fanout_total_identity_is_mismatch() {
    let sp = spec("fanout_vu");
    let l = fanout_vu_log();
    let v = run(
        &sp,
        &l,
        with_workers(matching_report(&sp, &l), &[(36, 0), (27, 0), (28, 0)]),
    );
    let it = find(&v, "구조", "부하기별 합계 = 요청 수");
    assert_eq!((it.truth, it.measured), (90.0, 91.0));
    assert_eq!(it.verdict, Verdict::Mismatch);
}

fn fanout_log_with_failed_c() -> CaseLog {
    fanout_log_with_failed_c_on(5)
}

fn fanout_log_with_failed_c_on(v: u32) -> CaseLog {
    let mut l = fanout_vu_log();
    let r = l
        .records
        .iter_mut()
        .find(|r| r.tags.v == Some(v) && r.tags.step == "c")
        .unwrap();
    r.status = 500;
    l
}

#[test]
fn fanout_worker_error_is_mismatch() {
    let sp = spec("fanout_vu");
    let l = fanout_log_with_failed_c();
    let report = with_workers(
        matching_report(&sp, &fanout_vu_log()),
        &[(36, 0), (27, 0), (27, 0)],
    );
    let v = run(&sp, &l, report);
    let it = find(&v, "구조", "부하기별 오류 수 ②");
    assert_eq!((it.truth, it.measured), (1.0, 0.0));
    assert_eq!(it.verdict, Verdict::Mismatch);
}

#[test]
fn fanout_missing_worker_row_is_mismatch() {
    let sp = spec("fanout_vu");
    let l = fanout_vu_log();
    let v = run(
        &sp,
        &l,
        with_workers(matching_report(&sp, &l), &[(36, 0), (27, 0)]),
    );
    let n = find(&v, "구조", "부하기 수");
    assert_eq!((n.truth, n.measured), (3.0, 2.0));
    assert_eq!(n.verdict, Verdict::Mismatch);
    let third = find(&v, "구조", "부하기별 요청 수 ③");
    assert!(third.measured.is_nan());
    assert_eq!(third.verdict, Verdict::Mismatch);
    assert_eq!(
        find(&v, "구조", "부하기별 합계 = 요청 수").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn fanout_extra_worker_row_is_mismatch() {
    let sp = spec("fanout_vu");
    let l = fanout_vu_log();
    let v = run(
        &sp,
        &l,
        with_workers(
            matching_report(&sp, &l),
            &[(36, 0), (27, 0), (27, 0), (0, 0)],
        ),
    );
    assert_eq!(find(&v, "구조", "부하기 수").verdict, Verdict::Mismatch);
    let fourth = find(&v, "구조", "부하기별 요청 수 ④");
    assert_eq!((fourth.truth, fourth.measured), (0.0, 0.0));
    assert_eq!(fourth.verdict, Verdict::Match);
}

#[test]
fn fanout_without_breakdown_is_mismatch() {
    let sp = spec("fanout_vu");
    let l = fanout_vu_log();
    let v = run(&sp, &l, matching_report(&sp, &l));
    for label in [
        "부하기 수",
        "부하기별 요청 수 ①",
        "부하기별 요청 수 ②",
        "부하기별 요청 수 ③",
        "부하기별 오류 수 ①",
        "부하기별 오류 수 ②",
        "부하기별 오류 수 ③",
        "부하기별 합계 = 요청 수",
    ] {
        let it = find(&v, "구조", label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
}

#[test]
fn fanout_worker_errors_follow_their_worker() {
    let sp = spec("fanout_vu");
    let l = fanout_log_with_failed_c();
    let v = run(
        &sp,
        &l,
        with_workers(matching_report(&sp, &l), &[(27, 0), (36, 0), (27, 1)]),
    );
    assert_all_match(&v);
    assert_eq!(find(&v, "구조", "부하기별 오류 수 ②").truth, 1.0);
    assert_eq!(find(&v, "구조", "부하기별 오류 수 ①").truth, 0.0);
    assert_eq!(find(&v, "구조", "부하기별 오류 수 ③").truth, 0.0);
}

#[test]
fn fanout_worker_error_tie_break_on_later_range() {
    let sp = spec("fanout_vu");
    let l = fanout_log_with_failed_c_on(8);
    let v = run(
        &sp,
        &l,
        with_workers(matching_report(&sp, &l), &[(27, 0), (36, 0), (27, 1)]),
    );
    assert_all_match(&v);
    assert_eq!(find(&v, "구조", "부하기별 오류 수 ②").truth, 1.0);
    assert_eq!(find(&v, "구조", "부하기별 오류 수 ③").truth, 0.0);
}

#[test]
fn fanout_out_of_range_vu() {
    let sp = spec("fanout_vu");
    let mut l = fanout_vu_log();
    let report = with_workers(matching_report(&sp, &l), VU_WORKERS);
    l.records[0].tags.v = Some(10);
    let v = run(&sp, &l, report);
    let it = find(&v, "구조", "범위 밖 VU 번호의 요청");
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

// ── 부하기 여러 대(도착률) ──

/// v 0..20. 구간 0–9는 i 0..40, 구간 10–19는 i 0..38을 구간 안의 v에 돌아가며 나눈 a 기록.
fn fanout_rate_log() -> CaseLog {
    let t0 = Instant::now();
    let mut out = Vec::new();
    for (range, n) in [(0u32, 40u32), (1, 38)] {
        for i in 0..n {
            let v = range * 10 + i % 10;
            let start = u64::from(i) * 20;
            out.push(rec(t0, out.len() as u64, "a", v, i, None, start, 10));
        }
    }
    log(out)
}

fn rate_report(sp: &CaseSpec, l: &CaseLog, workers: &[(u64, u64)]) -> Value {
    let first = l.records.iter().map(|r| r.t_read).min().unwrap();
    let last = l.records.iter().map(|r| r.t_read).max().unwrap();
    let mut r = matching_report(sp, l);
    r["summary"]["rps"] = json!(l.records.len() as f64 / last.duration_since(first).as_secs_f64());
    r["dropped"] = json!(0);
    with_workers(r, workers)
}

const RATE_WORKERS: &[(u64, u64)] = &[(38, 0), (40, 0)];

fn in_first_range(r: &Record) -> bool {
    r.tags.v.is_some_and(|v| v < 10)
}

#[test]
fn fanout_rate_all_match() {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let v = run(&sp, &l, rate_report(&sp, &l, RATE_WORKERS));
    assert_all_match(&v);
    let rows = labels_of(&v, "구조");
    assert!(!rows.contains(&"반복 번호가 빠진 VU".to_string()));
    assert!(!rows.contains(&"VU 번호 수".to_string()));
    assert!(rows.contains(&"반복 번호 겹침".to_string()));
    assert!(rows.contains(&"run 끝이 아닌 자리의 빠진 반복 번호".to_string()));
    let all = labels_of(&v, "run 전체");
    assert!(all.contains(&"보내지 못한 도착".to_string()));
    assert!(all.contains(&"초당 요청 수".to_string()));
}

#[test]
fn fanout_rate_duplicate_iter_is_mismatch() {
    let sp = spec("fanout_rate");
    let mut l = fanout_rate_log();
    let report = rate_report(&sp, &l, RATE_WORKERS);
    let r = l
        .records
        .iter_mut()
        .find(|r| in_first_range(r) && r.tags.i == Some(6))
        .unwrap();
    r.tags.i = Some(5);
    let v = run(&sp, &l, report);
    assert_eq!(
        find(&v, "구조", "반복 번호 겹침").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn fanout_rate_hole_in_middle_is_mismatch() {
    let sp = spec("fanout_rate");
    let mut l = fanout_rate_log();
    remove_where(&mut l, |r| in_first_range(r) && r.tags.i == Some(5));
    let v = run(&sp, &l, rate_report(&sp, &l, &[(38, 0), (39, 0)]));
    let it = find(&v, "구조", "run 끝이 아닌 자리의 빠진 반복 번호");
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.verdict, Verdict::Mismatch);
}

#[test]
fn fanout_rate_hole_at_tail_is_match() {
    let sp = spec("fanout_rate");
    let mut l = fanout_rate_log();
    remove_where(&mut l, |r| in_first_range(r) && r.tags.i == Some(35));
    let v = run(&sp, &l, rate_report(&sp, &l, &[(38, 0), (39, 0)]));
    let it = find(&v, "구조", "run 끝이 아닌 자리의 빠진 반복 번호");
    assert_eq!(it.verdict, Verdict::Match);
    let first = find(&v, "구조", "부하기별 요청 수 ①");
    assert_eq!(first.truth, 39.0);
    assert_eq!(first.verdict, Verdict::Match);
}

#[test]
fn fanout_rate_same_i_in_two_ranges_is_fine() {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let v = run(&sp, &l, rate_report(&sp, &l, RATE_WORKERS));
    let it = find(&v, "구조", "반복 번호 겹침");
    assert_eq!((it.measured, it.verdict), (0.0, Verdict::Match));
}

#[test]
fn fanout_rate_dropped_is_mismatch() {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let mut report = rate_report(&sp, &l, RATE_WORKERS);
    report["dropped"] = json!(3);
    let v = run(&sp, &l, report);
    assert_eq!(
        find(&v, "run 전체", "보내지 못한 도착").verdict,
        Verdict::Mismatch
    );
}

#[test]
fn existing_structure_cases_unchanged() {
    type MakeReport = Box<dyn Fn(&CaseSpec, &CaseLog) -> Value>;
    let new_labels = [
        RAW_LABEL,
        "부하기 수",
        "VU 번호 수",
        "범위 밖 VU 번호의 요청",
        "부하기별 요청 수 ①",
        "부하기별 오류 수 ①",
        "부하기별 합계 = 요청 수",
        "반복 번호 겹침",
        "run 끝이 아닌 자리의 빠진 반복 번호",
    ];
    let cases: Vec<(&str, CaseLog, MakeReport)> = vec![
        ("steps", steps_log(), Box::new(matching_report)),
        ("loop", loop_log(), Box::new(loop_report)),
        (
            "loop_while",
            while_log(&[0, 1, 2]),
            Box::new(|s, l| while_report(s, l, 3, 6, three_buckets())),
        ),
        (
            "branch",
            branch_log(&[MARK_KIND_A, MARK_KIND_B], false),
            Box::new(|s, l| branch_report(s, l, json!([branch("then", 1), branch("elif_0", 1)]))),
        ),
        (
            "parallel",
            parallel_log(&[GROUP, GROUP]),
            Box::new(|s, l| parallel_report(s, l, 2)),
        ),
        ("setup", setup_log(), Box::new(setup_report)),
    ];
    assert_eq!(cases.len(), 6);
    for (id, l, make) in cases {
        let sp = spec(id);
        let v = run(&sp, &l, make(&sp, &l));
        for i in &v {
            assert!(!new_labels.contains(&i.label.as_str()), "{id}: {}", i.label);
        }
    }
}

#[test]
fn piece_b_table_has_measured_values() {
    use handicap_verify::tolerance::Stat;
    const STATS: [Stat; 5] = [Stat::Min, Stat::Mean, Stat::P50, Stat::P95, Stat::P99];

    let full = Tolerances::for_os("macos", Suite::Full);
    for (id, names) in [
        ("fanout_vu", &["", "a", "b", "c"][..]),
        ("fanout_rate", &["", "a"][..]),
    ] {
        for name in names {
            for st in STATS {
                let a = full.step_a_us(id, name, st);
                assert!(a.is_some_and(|a| a >= 300), "{id} {name:?} {st:?}: {a:?}");
            }
        }
    }
    for name in ["", "hop"] {
        for st in STATS {
            assert_eq!(
                full.step_a_us("redirect", name, st),
                None,
                "{name:?} {st:?}"
            );
        }
    }

    let short = Tolerances::for_os("macos", Suite::Short);
    for name in ["", "a", "b", "c"] {
        assert!(
            short.step_a_us("fanout_vu", name, Stat::P50).is_some(),
            "{name:?}"
        );
        for st in [Stat::Min, Stat::Mean, Stat::P95, Stat::P99] {
            assert_eq!(
                short.step_a_us("fanout_vu", name, st),
                None,
                "{name:?} {st:?}"
            );
        }
    }
}

fn find_opt<'a>(items: &'a [Item], section: &str, label: &str) -> Option<&'a Item> {
    items
        .iter()
        .find(|i| i.section.as_deref() == Some(section) && i.label == label)
}

fn label_count(v: &[Item], prefix: &str) -> usize {
    v.iter().filter(|i| i.label.starts_with(prefix)).count()
}

fn by_label<'a>(v: &'a [Item], label: &str) -> Option<&'a Item> {
    v.iter().find(|i| i.label == label)
}

/// 부하기 2대(fanout_rate, 요청 수 38·40) + 요청 수 count인 줄 extra개.
fn rate_run_with_extra(extra: usize, count: u64) -> Vec<Item> {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let mut rows = RATE_WORKERS.to_vec();
    rows.extend(std::iter::repeat_n((count, 0), extra));
    run(&sp, &l, rate_report(&sp, &l, &rows))
}

const REST_WORKERS: &str = "보이지 않은 나머지 부하기 줄";

#[test]
fn extra_rows_is_twenty() {
    assert_eq!(EXTRA_ROWS, 20);
}

/// spec T1: 부하기 2대. 줄 22개까지는 모두 보이고, 23개부터 나머지 행.
#[test]
fn fanout_cap_boundaries() {
    let v = rate_run_with_extra(20, 0); // 줄 22개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    assert!(by_label(&v, REST_WORKERS).is_none());

    let v = rate_run_with_extra(21, 0); // 줄 23개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    let rest = by_label(&v, REST_WORKERS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    // 자리: 오류 수 묶음 뒤, 합계 앞.
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_WORKERS).unwrap();
    assert!(labels[at - 1].starts_with("부하기별 오류 수 "));
    assert_eq!(labels[at + 1], "부하기별 합계 = 요청 수");
}

#[test]
fn fanout_cap_holds_for_ten_thousand_rows() {
    let v = rate_run_with_extra(9_998, 1); // 줄 10,000개
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(label_count(&v, "부하기별 오류 수 "), 22);
    assert_eq!(by_label(&v, REST_WORKERS).unwrap().measured, 9_978.0);
    // 「부하기 수」와 합계는 모든 줄로 계산한다: 38 + 40 + 9,998 = 10,076.
    assert_eq!(find(&v, "구조", "부하기 수").measured, 10_000.0);
    assert_eq!(
        find(&v, "구조", "부하기별 합계 = 요청 수").measured,
        10_076.0
    );
}

/// Review Focus 3: count가 없는 줄이 잔뜩이어도 행 수는 상한을 지킨다.
#[test]
fn fanout_cap_holds_for_nan_rows() {
    let sp = spec("fanout_rate");
    let l = fanout_rate_log();
    let mut r = rate_report(&sp, &l, RATE_WORKERS);
    let rows = r["worker_breakdown"].as_array_mut().unwrap();
    for _ in 0..100 {
        rows.push(json!({ "worker_id": "X" }));
    }
    let v = run(&sp, &l, r);
    assert_eq!(label_count(&v, "부하기별 요청 수 "), 22);
    assert_eq!(by_label(&v, REST_WORKERS).unwrap().measured, 80.0);
}

/// run 전체 상태 코드에 리포트에만 있는 숫자 코드 n개(값 1)를 더한다: 600, 601, …
fn steps_run_with_codes(n: u64, odd: &[&str]) -> Vec<Item> {
    let sp = spec("steps");
    let l = steps_log();
    let mut r = matching_report(&sp, &l);
    let dist = r["status_distribution"].as_object_mut().unwrap();
    for c in 0..n {
        dist.insert((600 + c).to_string(), json!(1));
    }
    for k in odd {
        dist.insert((*k).to_string(), json!(1));
    }
    run(&sp, &l, r)
}

const REST_CODES: &str = "보이지 않은 나머지 상태 코드";

fn run_code_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.section.as_deref() == Some("run 전체") && i.label.starts_with("상태 코드 6"))
        .count()
}

/// spec T2.
#[test]
fn status_cap_boundaries() {
    let v = steps_run_with_codes(20, &[]);
    assert_eq!(run_code_rows(&v), 20);
    assert!(find_opt(&v, "run 전체", REST_CODES).is_none());

    let v = steps_run_with_codes(21, &[]);
    assert_eq!(run_code_rows(&v), 20);
    // 작은 코드부터 보인다: 600…619는 있고 620은 없다.
    assert!(find_opt(&v, "run 전체", "상태 코드 619").is_some());
    assert!(find_opt(&v, "run 전체", "상태 코드 620").is_none());
    let rest = find_opt(&v, "run 전체", REST_CODES).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
}

/// 숫자 15개 + 숫자 아닌 키 10개 → 숫자 15 · 숫자 아닌 키 5 · 나머지 5.
#[test]
fn status_cap_numeric_first_then_odd_keys() {
    let odd = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"];
    let v = steps_run_with_codes(15, &odd);
    assert_eq!(run_code_rows(&v), 15);
    for k in &odd[..5] {
        assert!(
            find_opt(&v, "run 전체", &format!("상태 코드 {k}")).is_some(),
            "{k}"
        );
    }
    for k in &odd[5..] {
        assert!(
            find_opt(&v, "run 전체", &format!("상태 코드 {k}")).is_none(),
            "{k}"
        );
    }
    assert_eq!(find_opt(&v, "run 전체", REST_CODES).unwrap().measured, 5.0);
}

/// Review Focus 2: "0600"…은 600…과 같은 코드라 나머지 수에 따로 세지 않는다.
#[test]
fn status_rest_counts_distinct_codes() {
    let sp = spec("steps");
    let l = steps_log();
    let mut r = matching_report(&sp, &l);
    let dist = r["status_distribution"].as_object_mut().unwrap();
    for c in 0..21u64 {
        dist.insert((600 + c).to_string(), json!(1));
        dist.insert(format!("0{}", 600 + c), json!(1));
    }
    let v = run(&sp, &l, r);
    assert_eq!(find_opt(&v, "run 전체", REST_CODES).unwrap().measured, 1.0);
}

/// 앞말이 나머지 행 라벨에 붙는다(준비 구간).
#[test]
fn status_rest_label_keeps_prefix() {
    let sp = spec("setup");
    let l = setup_log();
    let mut r = setup_report(&sp, &l);
    let dist = r["setup"]["steps"][0]["status_counts"]
        .as_object_mut()
        .unwrap();
    for c in 0..21u64 {
        dist.insert((600 + c).to_string(), json!(1));
    }
    let v = run(&sp, &l, r);
    assert_eq!(
        by_label(&v, "준비 보이지 않은 나머지 상태 코드")
            .unwrap()
            .measured,
        1.0
    );
}

/// 큰 입력: 숫자 코드 10,000개(600…10599)여도 run 전체의 리포트-전용 행은 20개.
#[test]
fn status_cap_holds_for_ten_thousand_codes() {
    let v = steps_run_with_codes(10_000, &[]);
    let extra = v
        .iter()
        .filter(|i| {
            i.section.as_deref() == Some("run 전체")
                && i.label.starts_with("상태 코드 ")
                && i.truth == 0.0
        })
        .count();
    assert_eq!(extra, 20);
    assert_eq!(
        find_opt(&v, "run 전체", REST_CODES).unwrap().measured,
        9_980.0
    );
}

const REST_LOOPS: &str = "보이지 않은 나머지 회차";
const REST_EXITS: &str = "보이지 않은 나머지 종료 회차";

/// 횟수 반복(repeat 3)의 리포트 loop_breakdown에 범위 밖 loop_index를 extra개 더한다: 3, 4, …
fn loop_run_with_extra(extra: u64) -> Vec<Item> {
    let sp = spec("loop");
    let l = loop_log();
    let mut r = loop_report(&sp, &l);
    let rows = step_row(&mut r, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    for k in 0..extra {
        rows.push(json!({ "loop_index": 3 + k, "count": 1, "error_count": 0 }));
    }
    run(&sp, &l, r)
}

fn loop_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.label.starts_with("회차 ") && i.label.ends_with(" 요청 수"))
        .count()
}

/// spec T3 (C, 리포트 쪽).
#[test]
fn loop_cap_boundaries() {
    let v = loop_run_with_extra(20);
    assert_eq!(loop_rows(&v), 23); // 범위 안 3 + 범위 밖 20
    assert!(by_label(&v, REST_LOOPS).is_none());

    let v = loop_run_with_extra(21);
    assert_eq!(loop_rows(&v), 23);
    assert!(by_label(&v, "회차 23 요청 수").is_some()); // loop_index 22
    assert!(by_label(&v, "회차 24 요청 수").is_none()); // loop_index 23
    let rest = by_label(&v, REST_LOOPS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_LOOPS).unwrap();
    assert_eq!(labels[at - 1], "회차 23 요청 수");
    assert_eq!(labels[at + 1], "상한을 넘은 회차 줄");

    let v = loop_run_with_extra(10_000);
    assert_eq!(loop_rows(&v), 23);
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 9_980.0);
    // 「회차 줄 수」는 모든 줄로 센다.
    assert_eq!(find(&v, "구조", "회차 줄 수").measured, 10_003.0);
}

/// spec T3 (C, 정답 기록 쪽): 대상이 l=3…23(21개)을 지어 보낸 경우.
#[test]
fn loop_cap_counts_truth_side_keys() {
    let sp = spec("loop");
    let mut l = loop_log();
    let report = loop_report(&sp, &l);
    let t0 = Instant::now();
    for k in 0..21u32 {
        let seq = l.records.len() as u64;
        l.records.push(rec(
            t0,
            seq,
            "l",
            0,
            0,
            Some(3 + k),
            50_000 + u64::from(k) * 100,
            10,
        ));
    }
    let v = items(compare_structured(&sp, &l, &one(report), &tol()));
    assert_eq!(loop_rows(&v), 23);
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
}

/// 정답 쪽 11개(l=3…13) + 리포트 쪽 10개(loop_index 14…23) = 범위 밖 21개 → 작은 값부터 20개.
#[test]
fn loop_cap_merges_both_sides() {
    let sp = spec("loop");
    let mut l = loop_log();
    let mut report = loop_report(&sp, &l);
    let rows = step_row(&mut report, step_id(&sp, "l"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    for k in 14..24u64 {
        rows.push(json!({ "loop_index": k, "count": 1, "error_count": 0 }));
    }
    let t0 = Instant::now();
    for k in 3..14u32 {
        let seq = l.records.len() as u64;
        l.records.push(rec(
            t0,
            seq,
            "l",
            0,
            0,
            Some(k),
            50_000 + u64::from(k) * 100,
            10,
        ));
    }
    let v = items(compare_structured(&sp, &l, &one(report), &tol()));
    assert_eq!(loop_rows(&v), 23);
    assert!(by_label(&v, "회차 23 요청 수").is_some());
    assert!(by_label(&v, "회차 24 요청 수").is_none());
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
}

fn exit_rows(v: &[Item]) -> usize {
    v.iter()
        .filter(|i| i.label.ends_with("회차에서 끝난 반복 수"))
        .count()
}

/// 조건 반복(max 5)의 buckets에 pass를 from부터 n개 더한다.
fn while_run_with_passes(from: u64, n: u64) -> Vec<Item> {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut b = three_buckets();
    for k in 0..n {
        b.as_array_mut().unwrap().push(bucket(json!(from + k), 1));
    }
    run(&sp, &l, while_report(&sp, &l, 3, 6, b))
}

/// spec T3 (D).
#[test]
fn while_cap_boundaries() {
    // 범위 안(1…5)은 세지 않는다: pass 4·5를 더해도 나머지 행이 없다.
    let v = while_run_with_passes(4, 2);
    assert_eq!(exit_rows(&v), 5);
    assert!(by_label(&v, REST_EXITS).is_none());

    // 범위 밖 6…25(20개): 모두 보인다.
    let v = while_run_with_passes(6, 20);
    assert_eq!(exit_rows(&v), 23); // 1·2·3 + 20
    assert!(by_label(&v, REST_EXITS).is_none());

    // 범위 밖 6…26(21개): 20개 + 나머지 행.
    let v = while_run_with_passes(6, 21);
    assert_eq!(exit_rows(&v), 23);
    assert!(by_label(&v, "25회차에서 끝난 반복 수").is_some());
    assert!(by_label(&v, "26회차에서 끝난 반복 수").is_none());
    let rest = by_label(&v, REST_EXITS).expect("나머지 행");
    assert_eq!((rest.truth, rest.measured), (0.0, 1.0));
    assert_eq!(rest.verdict, Verdict::Mismatch);
    let labels = labels_of(&v, "구조");
    let at = labels.iter().position(|x| x == REST_EXITS).unwrap();
    assert_eq!(labels[at - 1], "25회차에서 끝난 반복 수");
    assert_eq!(labels[at + 1], "회차 칸을 넘은 종료 줄");

    let v = while_run_with_passes(6, 10_000);
    assert_eq!(exit_rows(&v), 23);
    assert_eq!(by_label(&v, REST_EXITS).unwrap().measured, 9_980.0);
}

/// 조건 반복의 회차 요청 수(C)도 max 5가 범위다: 정답 회차 0…2는 범위 밖 수에 들지 않고,
/// 리포트에만 있는 loop_index 5…25(21개)는 20개 + 나머지 행.
#[test]
fn while_loop_rows_use_max_as_bound() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let mut r = while_report(&sp, &l, 3, 6, three_buckets());
    let rows = step_row(&mut r, step_id(&sp, "w"))["loop_breakdown"]
        .as_array_mut()
        .unwrap();
    rows.push(json!({ "loop_index": 3, "count": 1, "error_count": 0 }));
    rows.push(json!({ "loop_index": 4, "count": 1, "error_count": 0 }));
    for k in 5..26u64 {
        rows.push(json!({ "loop_index": k, "count": 1, "error_count": 0 }));
    }
    let v = run(&sp, &l, r);
    assert_eq!(loop_rows(&v), 25); // 범위 안 0…4 다섯 + 범위 밖 20
    assert_eq!(by_label(&v, REST_LOOPS).unwrap().measured, 1.0);
    // 조건 반복에는 「회차 줄 수」 행을 만들지 않는다(지금과 같다).
    assert!(by_label(&v, "회차 줄 수").is_none());
}

/// 범위 안이어도 어느 쪽에도 없는 키는 행으로 만들지 않는다(US3): 정상 조건 반복에 4·5회차 행이 없다.
#[test]
fn in_range_keys_are_not_forced() {
    let sp = spec("loop_while");
    let l = while_log(&[0, 1, 2]);
    let v = run(&sp, &l, while_report(&sp, &l, 3, 6, three_buckets()));
    assert_eq!(exit_rows(&v), 3);
    assert_eq!(loop_rows(&v), 3);
}

#[test]
fn crit_cases_get_upper_limits() {
    let t = Tolerances::for_os("macos", Suite::Print);
    let base = spec("steps");
    let l = steps_log();
    let ref_items = items(compare_structured(
        &base,
        &l,
        &one(matching_report(&base, &l)),
        &t,
    ));
    for sp in [crit_pass_case(), crit_fail_case()] {
        let v = items(compare_structured(
            &sp,
            &l,
            &one(matching_report(&sp, &l)),
            &t,
        ));
        for section in ["run 전체", "스텝 a", "스텝 b", "스텝 c"] {
            for label in [
                "본문까지 최소",
                "본문까지 평균",
                "본문까지 p50",
                "본문까지 p95",
                "본문까지 p99",
            ] {
                let got = find(&v, section, label);
                let want = find(&ref_items, section, label);
                assert!(got.upper.is_some(), "{} {section} / {label}", sp.id);
                assert_eq!(got.upper, want.upper, "{} {section} / {label}", sp.id);
            }
        }
    }
}
