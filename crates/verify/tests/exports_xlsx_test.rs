use handicap_verify::compare::{Item, SecondFrame, Verdict};
use handicap_verify::exports::SECTION_EXPORTS;
use handicap_verify::exports_xlsx::compare_xlsx;
use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
use serde_json::{Value, json};

type C = Option<XCell>;
fn t(s: &str) -> C {
    Some(XCell::Text(s.to_string()))
}
fn n(v: f64) -> C {
    Some(XCell::Num(v))
}
fn b(v: bool) -> C {
    Some(XCell::Bool(v))
}
const E: C = None;

const S11: &str = "01HX0000000000000000000011";
const S12: &str = "01HX0000000000000000000012";
const S21: &str = "01HX0000000000000000000021";
const S31: &str = "01HX0000000000000000000031";
const T0: i64 = 1_700_000_000;

fn stats() -> Value {
    json!({
        "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
        "p95_us": 5000, "p99_us": 6000, "max_us": 7001, "stdev_us": 1234, "capped": false
    })
}

/// run 전체 기준 리포트.
fn report() -> Value {
    json!({
        "summary": { "count": 30, "errors": 13, "rps": 10.5, "duration_seconds": 3, "stats": stats() },
        "steps": [
            { "step_id": S11, "count": 20, "error_count": 3, "stats": stats() },
            { "step_id": S12, "count": 10, "error_count": 10, "stats": stats() }
        ],
        "windows": [
            { "ts_second": T0, "step_id": S11, "count": 20, "error_count": 3,
              "p50_ms": 2, "p95_ms": 5, "p99_ms": 70000, "mean_us": 2500, "capped": false },
            { "ts_second": T0, "step_id": S12, "count": 10, "error_count": 10,
              "p50_ms": 0, "p95_ms": 0, "p99_ms": 0 },
            { "ts_second": T0 + 1, "step_id": S11, "count": 5, "error_count": 0,
              "p50_ms": 1, "p95_ms": 2, "p99_ms": 3, "capped": true }
        ],
        "status_distribution": { "200": 17, "500": 13 },
        "if_breakdown": [
            { "step_id": S31, "branches": [ { "branch": "then", "count": 4 }, { "branch": "none", "count": 1 } ] }
        ],
        "insights": [],
        "validity": { "level": "ok", "reasons": [] },
        "basis": {
            "selected": "whole", "default": "steady", "state": "measured",
            "config": { "ramp_seconds": 1, "hold_seconds": 2, "discard_seconds": 0 },
            "window": { "start_ms": 1_700_000_001_000_i64, "end_ms": 1_700_000_003_000_i64, "measured_seconds": 2 }
        },
        "sample": { "selected": "passed", "default": "passed", "split": true },
        "latency_basis": { "selected": "body" },
        "setup": {
            "ok": 5, "failed": 1, "interrupted": 0,
            "steps": [{
                "step_id": S21, "count": 6, "errors": 1,
                "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                "status_counts": { "0": 1, "200": 5 }, "failure_kinds": { "timeout": 1 }
            }]
        }
    })
}

/// 유지 구간 기준 리포트(반대 기준).
fn other() -> Value {
    json!({
        "summary": { "count": 12, "errors": 2, "rps": 6.0, "duration_seconds": 2, "stats": stats() },
        "steps": [
            { "step_id": S11, "count": 8, "error_count": 1, "stats": stats() },
            { "step_id": S12, "count": 4, "error_count": 1, "stats": stats() }
        ],
        "basis": { "selected": "steady" },
        "sample": { "selected": "passed", "default": "passed", "split": true }
    })
}

fn frame() -> SecondFrame {
    SecondFrame {
        base: T0,
        span: (T0 - 60)..=(T0 + 61),
    }
}

const STEP_HEAD: [&str; 12] = [
    "step_id",
    "count",
    "error_count",
    "min_ms",
    "mean_ms",
    "p50_ms",
    "p90_ms",
    "p95_ms",
    "p99_ms",
    "max_ms",
    "stdev_ms",
    "capped",
];
fn head(names: &[&str]) -> Vec<C> {
    names.iter().map(|s| t(s)).collect()
}
/// 스텝 표의 통계 아홉 칸(min, mean, p50, p90, p95, p99, max, stdev, capped).
fn stat_cells() -> Vec<C> {
    vec![
        n(1.0),
        n(2.5),
        n(2.0),
        n(4.0),
        n(5.0),
        n(6.0),
        n(7001.0 / 1000.0),
        n(1234.0 / 1000.0),
        b(false),
    ]
}
fn step_row(id: &str, count: f64, errors: f64, filled: bool) -> Vec<C> {
    let mut r = vec![t(id), n(count), n(errors)];
    if filled {
        r.extend(stat_cells());
    }
    r
}
/// 요약 숫자 13줄(count … capped)의 값 — Summary·Other basis가 같은 순서로 쓴다.
fn summary_rows(count: f64, errors: f64, rps: f64, dur: f64) -> Vec<Vec<C>> {
    vec![
        vec![t("count"), n(count)],
        vec![t("errors"), n(errors)],
        vec![t("rps"), n(rps)],
        vec![t("duration_seconds"), n(dur)],
        vec![t("p50_ms"), n(2.0)],
        vec![t("p90_ms"), n(4.0)],
        vec![t("p95_ms"), n(5.0)],
        vec![t("p99_ms"), n(6.0)],
        vec![t("mean_ms"), n(2.5)],
        vec![t("min_ms"), n(1.0)],
        vec![t("max_ms"), n(7001.0 / 1000.0)],
        vec![t("stdev_ms"), n(1234.0 / 1000.0)],
        vec![t("capped"), b(false)],
    ]
}

fn book() -> XBook {
    let mut summary = summary_rows(30.0, 13.0, 10.5, 3.0); // 줄 0–12
    summary.extend(vec![
        vec![t("validity_level"), t("ok")],                       // 13
        vec![t("validity_reason_kinds")],                         // 14 (이름만)
        vec![t("basis"), t("whole")],                             // 15
        vec![t("basis_default"), t("steady")],                    // 16
        vec![t("basis_state"), t("measured")],                    // 17
        vec![t("basis_ramp_seconds"), n(1.0)],                    // 18
        vec![t("basis_discard_seconds"), n(0.0)],                 // 19
        vec![t("basis_window_start_ms"), n(1_700_000_001_000.0)], // 20
        vec![t("basis_window_end_ms"), n(1_700_000_003_000.0)],   // 21
        vec![t("basis_measured_seconds"), n(2.0)],                // 22
        vec![t("latency_sample"), t("passed")],                   // 23
        vec![t("latency_basis"), t("body")],                      // 24
    ]);
    let steps = vec![
        head(&STEP_HEAD),
        step_row(S11, 20.0, 3.0, true),
        step_row(S12, 10.0, 10.0, false),
        step_row("*", 30.0, 13.0, true),
    ];
    let setup = vec![
        vec![t("setup_ok"), n(5.0)],
        vec![t("setup_failed"), n(1.0)],
        vec![t("setup_interrupted"), n(0.0)],
        vec![],
        head(&[
            "step_id",
            "name",
            "count",
            "error_count",
            "p50_ms",
            "p95_ms",
            "max_ms",
            "status_counts",
            "capped",
        ]),
        vec![
            t(S21),
            t("로그인"),
            n(6.0),
            n(1.0),
            n(12.0),
            n(60000.0),
            n(60000.0),
            t("0: 1, 200: 5"),
            b(true),
        ],
        vec![],
        vec![t("failure_kind"), t("count")],
        vec![t("timeout"), n(1.0)],
    ];
    let windows = vec![
        head(&[
            "ts_second",
            "step_id",
            "count",
            "error_count",
            "p50_ms",
            "p95_ms",
            "p99_ms",
            "mean_ms",
            "capped",
        ]),
        vec![
            n(T0 as f64),
            t(S11),
            n(20.0),
            n(3.0),
            n(2.0),
            n(5.0),
            n(60000.0),
            n(2.5),
            b(true),
        ],
        vec![n(T0 as f64), t(S12), n(10.0), n(10.0)],
        vec![
            n((T0 + 1) as f64),
            t(S11),
            n(5.0),
            n(0.0),
            n(1.0),
            n(2.0),
            n(3.0),
            E,
            b(true),
        ],
    ];
    let status = vec![
        head(&["status", "count"]),
        vec![t("200"), n(17.0)],
        vec![t("500"), n(13.0)],
    ];
    let branches = vec![
        head(&["step_id", "branch", "count"]),
        vec![t(S31), t("then"), n(4.0)],
        vec![t(S31), t("none"), n(1.0)],
    ];
    let mut other_basis = vec![vec![t("basis"), t("steady")]]; // 줄 0
    other_basis.extend(summary_rows(12.0, 2.0, 6.0, 2.0)); // 줄 1–13
    other_basis.extend(vec![
        vec![],                         // 14
        head(&STEP_HEAD),               // 15
        step_row(S11, 8.0, 1.0, true),  // 16
        step_row(S12, 4.0, 1.0, true),  // 17
        step_row("*", 12.0, 2.0, true), // 18
    ]);
    let sheets = [
        ("Summary", summary),
        ("Steps", steps),
        ("Setup", setup),
        ("Windows", windows),
        ("Status", status),
        ("Branches", branches),
        ("Other basis", other_basis),
    ];
    XBook {
        names: sheets.iter().map(|(name, _)| name.to_string()).collect(),
        sheets: sheets
            .into_iter()
            .map(|(name, rows)| (name.to_string(), XSheet::from_rows(rows)))
            .collect(),
    }
}

fn run(book: &XBook, report: &Value) -> Vec<Item> {
    compare_xlsx(
        book,
        report,
        Some(&other()),
        Some(&frame()),
        "",
        false,
        false,
    )
    .items
}
fn bundle<'a>(items: &'a [Item], name: &str) -> &'a Item {
    let label = format!("XLSX · {name}");
    items
        .iter()
        .find(|i| i.label == label)
        .unwrap_or_else(|| panic!("줄 없음: {label}"))
}
/// 칸 하나를 바꾼 책. `cell`이 None이면 그 칸을 지운다.
fn with(sheet: &str, pos: (u32, u32), cell: C) -> XBook {
    let mut bk = book();
    let s = bk.sheets.get_mut(sheet).unwrap();
    match cell {
        Some(c) => {
            s.cells.insert(pos, c);
        }
        None => {
            assert!(
                s.cells.remove(&pos).is_some(),
                "지울 칸이 없다: {sheet} {pos:?}"
            );
        }
    }
    bk
}
/// 한 줄(그 줄의 모든 칸)을 지운 책.
fn without_row(sheet: &str, row: u32) -> XBook {
    let mut bk = book();
    let s = bk.sheets.get_mut(sheet).unwrap();
    let before = s.cells.len();
    s.cells.retain(|&(r, _), _| r != row);
    assert!(s.cells.len() < before, "지울 줄이 없다: {sheet} {row}");
    bk
}
/// 묶음 하나의 (어긋난 칸 수, 덧말)을 본다.
fn bad(bk: &XBook, rep: &Value, name: &str) -> (f64, Vec<String>) {
    let items = run(bk, rep);
    let i = bundle(&items, name);
    if i.measured > 0.0 {
        assert_eq!(i.verdict, Verdict::Mismatch);
    }
    (i.measured, i.details.clone())
}

use handicap_verify::exports_insights::BUNDLE_X_INSIGHTS;
use handicap_verify::exports_xlsx::{
    BUNDLE_SHEETS, BUNDLE_X_OTHER, BUNDLE_X_STEPS, BUNDLE_X_SUMMARY, cell_text,
};

#[test]
fn cell_text_shapes() {
    assert_eq!(cell_text(None), "빈 칸");
    assert_eq!(cell_text(n(20.0).as_ref()), "20");
    assert_eq!(cell_text(n(7001.0 / 1000.0).as_ref()), "7.001");
    assert_eq!(cell_text(b(true).as_ref()), "true");
    assert_eq!(cell_text(t("20").as_ref()), "\"20\"");
    assert_eq!(cell_text(Some(&XCell::Other)), "읽지 못한 칸");
}

#[test]
fn matching_first_bundles() {
    let items = run(&book(), &report());
    for (name, cells) in [
        (BUNDLE_SHEETS, 11),
        (BUNDLE_X_SUMMARY, 25),
        (BUNDLE_X_STEPS, 33),
        (BUNDLE_X_OTHER, 47),
    ] {
        let i = bundle(&items, name);
        assert_eq!(i.verdict, Verdict::Match, "{name} {:?}", i.details);
        assert_eq!((i.measured, i.cells), (0.0, Some(cells)), "{name}");
        assert_eq!(i.note.as_deref(), Some(format!("맞댄 칸 {cells}").as_str()));
        assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
    }
    assert_eq!(items[0].label, "XLSX · 시트 구성");
}

#[test]
fn stat_cell_off_by_one_micro() {
    // 1µs 다른 값: 1001 / 1000.
    let (m, d) = bad(
        &with("Steps", (1, 3), n(1001.0 / 1000.0)),
        &report(),
        BUNDLE_X_STEPS,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("{S11} · min_ms: 파일 1.001, 리포트 1")]);
}

#[test]
fn count_off_by_one() {
    let (m, d) = bad(&with("Steps", (3, 1), n(31.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!(
        (m, d),
        (1.0, vec!["* · count: 파일 31, 리포트 30".to_string()])
    );
}

#[test]
fn number_as_text_is_mismatch() {
    let (m, d) = bad(&with("Steps", (1, 1), t("20")), &report(), BUNDLE_X_STEPS);
    assert_eq!(
        (m, d),
        (1.0, vec![format!("{S11} · count: 파일 \"20\", 리포트 20")])
    );
}

#[test]
fn bool_as_text_is_mismatch() {
    let (m, d) = bad(
        &with("Steps", (1, 11), t("false")),
        &report(),
        BUNDLE_X_STEPS,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!("{S11} · capped: 파일 \"false\", 리포트 false")]
        )
    );
}

#[test]
fn capped_flipped() {
    let (m, _) = bad(&with("Steps", (3, 11), b(true)), &report(), BUNDLE_X_STEPS);
    assert_eq!(m, 1.0);
}

#[test]
fn steps_row_missing_and_extra() {
    let (m, d) = bad(&without_row("Steps", 2), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (11.0, vec![format!("{S12}: 파일에 없는 줄")]));
    let (m, d) = bad(
        &with("Steps", (4, 0), t("ghost")),
        &report(),
        BUNDLE_X_STEPS,
    );
    assert_eq!((m, d), (1.0, vec!["ghost: 리포트에 없는 줄".to_string()]));
    // 열쇠 자리가 글자가 아닌 줄.
    let (m, d) = bad(&with("Steps", (4, 0), n(5.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec!["5: 리포트에 없는 줄".to_string()]));
}

#[test]
fn header_renamed() {
    let (m, d) = bad(&with("Steps", (0, 7), t("p95")), &report(), BUNDLE_X_STEPS);
    // 모르는 머리글 1 + p95_ms를 기다리던 줄 셋.
    assert_eq!(m, 4.0);
    assert_eq!(d[0], "머리글 p95: 리포트에 없는 칸");
}

#[test]
fn steps_blank_and_filled() {
    // 둘째 스텝(건수 = 오류 수)은 빈 칸이 옳다 — 칸이 있으면 어긋난다.
    let (m, d) = bad(&with("Steps", (2, 3), n(1.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!(
        (m, d),
        (1.0, vec![format!("{S12} · min_ms: 파일 1, 리포트 빈 칸")])
    );
    // 차 있어야 할 칸이 비었다.
    let (m, d) = bad(&with("Steps", (1, 3), E), &report(), BUNDLE_X_STEPS);
    assert_eq!(
        (m, d),
        (1.0, vec![format!("{S11} · min_ms: 파일 빈 칸, 리포트 1")])
    );
    // 기본 표본이 all이면 둘째 스텝의 아홉 칸이 차 있어야 한다.
    let mut r = report();
    r["sample"]["default"] = json!("all");
    assert_eq!(bad(&book(), &r, BUNDLE_X_STEPS).0, 9.0);
}

#[test]
fn row_longer_than_header() {
    let (m, d) = bad(&with("Steps", (1, 12), n(1.0)), &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11}: 남는 칸")]));
}

#[test]
fn body_cell_under_headerless_column() {
    // 머리 줄의 5번 열을 비우고(5번 이후를 한 칸씩 민다) 본문 5번 열에 값을 둔다.
    let mut bk = book();
    let s = bk.sheets.get_mut("Steps").unwrap();
    let tail: Vec<((u32, u32), XCell)> = s
        .cells
        .iter()
        .filter(|((_, c), _)| *c >= 5)
        .map(|(&k, v)| (k, v.clone()))
        .collect();
    s.cells.retain(|(_, c), _| *c < 5);
    for ((r, c), v) in tail {
        s.cells.insert((r, c + 1), v);
    }
    assert_eq!(bad(&bk, &report(), BUNDLE_X_STEPS).0, 0.0);
    bk.sheets
        .get_mut("Steps")
        .unwrap()
        .cells
        .insert((1, 5), XCell::Num(1.0));
    let (m, d) = bad(&bk, &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (1.0, vec![format!("{S11}: 남는 칸")]));
    // 글자가 아닌 머리글 아래의 칸도 남는 칸이다(머리글 하나 + 본문 칸 하나).
    bk.sheets
        .get_mut("Steps")
        .unwrap()
        .cells
        .insert((0, 5), XCell::Num(9.0));
    assert_eq!(bad(&bk, &report(), BUNDLE_X_STEPS).0, 2.0);
}

#[test]
fn report_blocks_missing() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("steps");
    let items = run(&book(), &r);
    let i = bundle(&items, BUNDLE_X_STEPS);
    assert_eq!((i.verdict, i.cells), (Verdict::Mismatch, Some(0)));
    assert!(i.measured.is_nan());
    let mut r = report();
    r.as_object_mut().unwrap().remove("summary");
    let items = run(&book(), &r);
    assert!(bundle(&items, BUNDLE_X_SUMMARY).measured.is_nan());
}

#[test]
fn summary_name_missing_and_extra() {
    let (m, d) = bad(&without_row("Summary", 2), &report(), BUNDLE_X_SUMMARY);
    assert_eq!((m, d), (1.0, vec!["rps: 파일에 없는 줄".to_string()]));
    let (m, d) = bad(
        &with("Summary", (25, 0), t("ghost")),
        &report(),
        BUNDLE_X_SUMMARY,
    );
    assert_eq!((m, d), (1.0, vec!["ghost: 리포트에 없는 줄".to_string()]));
    // latency_basis 블록이 없는 리포트에서는 그 이름이 없어야 한다.
    let mut r = report();
    r.as_object_mut().unwrap().remove("latency_basis");
    let (m, d) = bad(&book(), &r, BUNDLE_X_SUMMARY);
    assert_eq!(
        (m, d),
        (1.0, vec!["latency_basis: 리포트에 없는 줄".to_string()])
    );
}

#[test]
fn rps_must_match_to_the_bit() {
    let next = f64::from_bits(10.5_f64.to_bits() + 1);
    let (m, d) = bad(
        &with("Summary", (2, 1), n(next)),
        &report(),
        BUNDLE_X_SUMMARY,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("rps · 값: 파일 {next}, 리포트 10.5")]);
}

#[test]
fn summary_blank_when_no_passed_requests() {
    // 통과한 요청이 없는 run: 통계 아홉 줄은 이름만 있어야 한다.
    let mut r = report();
    r["summary"]["errors"] = json!(30);
    let mut bk = with("Summary", (1, 1), n(30.0));
    assert_eq!(bad(&bk, &r, BUNDLE_X_SUMMARY).0, 9.0);
    for row in 4..=12 {
        bk.sheets
            .get_mut("Summary")
            .unwrap()
            .cells
            .remove(&(row, 1));
    }
    let items = run(&bk, &r);
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).verdict, Verdict::Match);
    // 이름까지 없으면 어긋난다.
    bk.sheets.get_mut("Summary").unwrap().cells.remove(&(4, 0));
    assert_eq!(
        bad(&bk, &r, BUNDLE_X_SUMMARY),
        (1.0, vec!["p50_ms: 파일에 없는 줄".to_string()])
    );
}

#[test]
fn reason_kinds_cell_present() {
    // 사유가 없으면 값 칸이 아예 없어야 한다(R12a).
    let (m, d) = bad(
        &with("Summary", (14, 1), t("")),
        &report(),
        BUNDLE_X_SUMMARY,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec!["validity_reason_kinds · 값: 파일 \"\", 리포트 빈 칸".to_string()]
        )
    );
    // 사유가 있으면 쉼표로 이은 글자.
    let mut r = report();
    r["validity"]["reasons"] =
        json!([{ "kind": "a", "severity": "info" }, { "kind": "b", "severity": "info" }]);
    let items = run(&with("Summary", (14, 1), t("a,b")), &r);
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).verdict, Verdict::Match);
}

#[test]
fn basis_window_values_are_masked() {
    let (m, d) = bad(
        &with("Summary", (20, 1), n(1_700_000_001_005.0)),
        &report(),
        BUNDLE_X_SUMMARY,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec!["basis_window_start_ms · 값: 리포트 값과의 차이 5ms".to_string()]
        )
    );
    let (_, d) = bad(
        &with("Summary", (21, 1), n(1_700_000_002_000.0)),
        &report(),
        BUNDLE_X_SUMMARY,
    );
    assert_eq!(d, ["basis_window_end_ms · 값: 리포트 값과의 차이 -1000ms"]);
    for cell in [
        n(1.0),
        n(1_700_000_061_001.0),
        n(1_700_000_001_000.5),
        t("x"),
        E,
    ] {
        let (m, d) = bad(&with("Summary", (20, 1), cell), &report(), BUNDLE_X_SUMMARY);
        assert_eq!(
            (m, d),
            (1.0, vec!["basis_window_start_ms · 값: 다름".to_string()])
        );
    }
    // 덤프에도 값이 없다.
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        false,
        true,
    );
    let w = c
        .checks
        .iter()
        .find(|c| c.row == "basis_window_start_ms")
        .unwrap();
    assert_eq!(
        (w.got.as_str(), w.want.as_str(), w.same),
        ("같음", "", true)
    );
    assert!(
        c.checks
            .iter()
            .all(|c| !c.got.contains("17000000") && !c.want.contains("17000000"))
    );
}

#[test]
fn no_window_means_no_window_names_and_no_other_bundle() {
    let mut r = report();
    r["basis"]["window"] = Value::Null;
    let items = run(&book(), &r);
    // 구간 세 이름이 리포트에 없는 줄, Other basis 시트는 없어야 하는 시트.
    assert_eq!(bundle(&items, BUNDLE_X_SUMMARY).measured, 3.0);
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("XLSX · {BUNDLE_X_OTHER}"))
    );
    let s = bundle(&items, BUNDLE_SHEETS);
    assert_eq!(s.details, ["Other basis · 있음: 파일 true, 리포트 false"]);
}

#[test]
fn sheet_set() {
    // 있어야 할 시트가 없다.
    let mut bk = book();
    bk.names.retain(|x| x != "Status");
    bk.sheets.remove("Status");
    assert_eq!(
        bad(&bk, &report(), BUNDLE_SHEETS),
        (
            1.0,
            vec!["Status · 있음: 파일 false, 리포트 true".to_string()]
        )
    );
    // 모르는 시트, 같은 이름 둘.
    let mut bk = book();
    bk.names.push("Ghost".into());
    bk.names.push("Steps".into());
    let (m, d) = bad(&bk, &report(), BUNDLE_SHEETS);
    assert_eq!(m, 2.0);
    assert_eq!(d, ["Ghost: 모르는 시트", "Steps: 같은 시트가 둘"]);
    // 없어야 할 Setup 시트가 있다.
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    assert_eq!(
        bad(&book(), &r, BUNDLE_SHEETS),
        (
            1.0,
            vec!["Setup · 있음: 파일 true, 리포트 false".to_string()]
        )
    );
    // 시트 구성은 Stairs·Insights의 있고 없음만 본다. Stairs는 내용을 보지 않고,
    // Insights의 내용은 진단 시트 묶음이 본다(시트 이름만 있고 칸이 없으면 기다린 칸이 모두 어긋난다).
    let mut r = report();
    r["insights"] = json!([{ "kind": "x" }]);
    r["stair"] = json!({});
    assert_eq!(bad(&book(), &r, BUNDLE_SHEETS).0, 2.0);
    let mut bk = book();
    bk.names
        .extend(["Insights".to_string(), "Stairs".to_string()]);
    assert_eq!(bundle(&run(&bk, &r), BUNDLE_SHEETS).verdict, Verdict::Match);
    assert_eq!(bad(&bk, &r, BUNDLE_X_INSIGHTS).0, 46.0);
}

#[test]
fn sheet_missing_fails_its_bundle() {
    let mut bk = book();
    bk.names.retain(|x| x != "Steps");
    bk.sheets.remove("Steps");
    let (m, d) = bad(&bk, &report(), BUNDLE_X_STEPS);
    assert_eq!((m, d), (33.0, vec!["Steps 시트: 파일에 없음".to_string()]));
}

#[test]
fn other_basis_name_and_values() {
    // 기준 이름이 같은 기준이다.
    let (m, d) = bad(
        &with("Other basis", (0, 1), t("whole")),
        &report(),
        BUNDLE_X_OTHER,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec!["basis · 값: 파일 \"whole\", 리포트 \"steady\"".to_string()]
        )
    );
    // 같은 기준의 값을 담았다: run 전체 리포트를 반대 기준으로 넘기면 건수가 어긋난다.
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&report()),
        Some(&frame()),
        "",
        false,
        false,
    );
    let i = bundle(&c.items, BUNDLE_X_OTHER);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(
        i.details
            .iter()
            .any(|d| d == "count · 값: 파일 12, 리포트 30"),
        "{:?}",
        i.details
    );
    // 반대 기준 리포트가 없다.
    let c = compare_xlsx(&book(), &report(), None, Some(&frame()), "", false, false);
    let i = bundle(&c.items, BUNDLE_X_OTHER);
    assert_eq!(
        (i.verdict, i.note.as_deref()),
        (Verdict::Mismatch, Some("반대 기준 리포트가 없음"))
    );
    // 유지 구간 기준 파일의 다른 기준 시트는 whole이어야 한다.
    let mut r = report();
    r["basis"]["selected"] = json!("steady");
    let bk = with("Summary", (15, 1), t("steady"));
    let (m, d) = bad(&bk, &r, BUNDLE_X_OTHER);
    assert_eq!(
        (m, d),
        (
            1.0,
            vec!["basis · 값: 파일 \"steady\", 리포트 \"whole\"".to_string()]
        )
    );
}

#[test]
fn other_basis_without_step_header() {
    let (m, _) = bad(&without_row("Other basis", 15), &report(), BUNDLE_X_OTHER);
    // 스텝 표 세 줄 33칸이 파일에 없는 줄 + 머리 없이 남은 세 줄은 이름·값 줄로 읽혀 리포트에 없는 줄 3.
    assert_eq!(m, 36.0);
}

#[test]
fn basis_prefix_and_over60() {
    let mut r = report();
    r["summary"]["stats"]["max_us"] = json!(60_000_000);
    r["summary"]["stats"]["capped"] = json!(true);
    let mut bk = with("Steps", (3, 9), n(60000.0));
    bk.sheets
        .get_mut("Steps")
        .unwrap()
        .cells
        .insert((3, 11), b(true).unwrap());
    bk.sheets
        .get_mut("Summary")
        .unwrap()
        .cells
        .insert((10, 1), n(60000.0).unwrap());
    bk.sheets
        .get_mut("Summary")
        .unwrap()
        .cells
        .insert((12, 1), b(true).unwrap());
    let items = compare_xlsx(
        &bk,
        &r,
        Some(&other()),
        Some(&frame()),
        "steady",
        true,
        false,
    )
    .items;
    assert_eq!(items[0].label, "유지 구간 기준 XLSX · 시트 구성");
    let max = items
        .iter()
        .find(|i| i.label == "유지 구간 기준 XLSX · 전체 줄의 최대")
        .unwrap();
    assert_eq!(
        (max.truth, max.measured, max.verdict),
        (60000.0, 60000.0, Verdict::Match)
    );
    let cap = items
        .iter()
        .find(|i| i.label == "유지 구간 기준 XLSX · 전체 줄의 잘림 표시")
        .unwrap();
    assert_eq!(
        (cap.truth, cap.measured, cap.verdict),
        (1.0, 1.0, Verdict::Match)
    );
    assert!(
        items.iter().all(|i| i.verdict == Verdict::Match),
        "{:?}",
        items
            .iter()
            .map(|i| (&i.label, &i.details))
            .collect::<Vec<_>>()
    );

    // 잘림이 걸리지 않은 파일: 묶음 줄은 일치여도 이 두 줄은 불일치다.
    let plain = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        true,
        false,
    )
    .items;
    let max = plain
        .iter()
        .find(|i| i.label == "XLSX · 전체 줄의 최대")
        .unwrap();
    assert_eq!(
        (max.measured, max.verdict),
        (7001.0 / 1000.0, Verdict::Mismatch)
    );
    assert_eq!(max.details, ["파일 7.001, 기대 60000"]);
    let cap = plain
        .iter()
        .find(|i| i.label == "XLSX · 전체 줄의 잘림 표시")
        .unwrap();
    assert_eq!((cap.measured, cap.verdict), (0.0, Verdict::Mismatch));
}

#[test]
fn checks_carry_typed_text() {
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "whole",
        false,
        true,
    );
    assert!(
        c.checks
            .iter()
            .all(|c| c.same && c.file == "xlsx" && c.basis == "whole")
    );
    let m = c
        .checks
        .iter()
        .find(|c| c.bundle == BUNDLE_X_STEPS && c.row == "*" && c.column == "max_ms")
        .unwrap();
    assert_eq!((m.got.as_str(), m.want.as_str()), ("7.001", "7.001"));
    let v = c.checks.iter().find(|c| c.row == "validity_level").unwrap();
    assert_eq!((v.column.as_str(), v.got.as_str()), ("값", "\"ok\""));
    assert_eq!(c.dropped, 0);
    let none = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        false,
        false,
    );
    assert!(none.checks.is_empty());
    assert_eq!(none.dropped, 0);
}

#[test]
fn long_text_is_clipped() {
    let evil = format!("<b>\u{1b}[31m{}", "x".repeat(200));
    let (_, d) = bad(&with("Steps", (4, 0), t(&evil)), &report(), BUNDLE_X_STEPS);
    assert!(!d[0].contains('\u{1b}'));
    assert!(d[0].starts_with("<b>?[31mxxx"), "{}", d[0]);
    assert!(d[0].contains('…'));
    assert!(d[0].chars().count() <= 65 + ": 리포트에 없는 줄".chars().count());
}

#[test]
fn unreadable_reason_kind_never_equals_a_cell() {
    let mut r = report();
    r["validity"]["reasons"] = json!([{ "kind": 5 }]);
    assert_eq!(bad(&book(), &r, BUNDLE_X_SUMMARY).0, 1.0);
    r["validity"]["reasons"] = json!("x");
    assert_eq!(bad(&book(), &r, BUNDLE_X_SUMMARY).0, 1.0);
}

#[test]
fn capped_present_but_not_a_bool_never_equals_a_cell() {
    let mut r = report();
    r["summary"]["stats"]["capped"] = json!("yes");
    r["steps"][0]["stats"]["capped"] = json!(1);
    assert_eq!(bad(&book(), &r, BUNDLE_X_SUMMARY).0, 1.0);
    // 첫 스텝 줄과 `*` 줄(요약의 통계)이 각각 읽지 못한 값이다.
    assert_eq!(bad(&book(), &r, BUNDLE_X_STEPS).0, 2.0);
    let mut o = other();
    o["summary"]["stats"]["capped"] = json!("x");
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&o),
        Some(&frame()),
        "",
        false,
        false,
    );
    // 이름·값 줄의 `capped`와 스텝 표의 `*` 줄이 각각 읽지 못한 값이다.
    assert_eq!(bundle(&c.items, BUNDLE_X_OTHER).measured, 2.0);
}

#[test]
fn masked_window_never_says_zero_difference_on_a_mismatch() {
    let mut r = report();
    r["basis"]["window"]["start_ms"] = json!(0);
    let (m, d) = bad(&with("Summary", (20, 1), n(-0.0)), &r, BUNDLE_X_SUMMARY);
    assert_eq!(
        (m, d),
        (1.0, vec!["basis_window_start_ms · 값: 다름".to_string()])
    );
}

#[test]
fn bundles_share_one_check_budget() {
    use handicap_verify::exports::MAX_CASE_CHECKS;
    let mut r = report();
    let mut bk = book();
    let steps = r["steps"].as_array_mut().unwrap();
    let sheet = bk.sheets.get_mut("Steps").unwrap();
    sheet.cells.retain(|&(row, _), _| row == 0);
    steps.clear();
    for i in 0..5000u32 {
        steps.push(json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 1 }));
        sheet.cells.insert((1 + i, 0), XCell::Text(format!("s{i}")));
        sheet.cells.insert((1 + i, 1), XCell::Num(1.0));
        sheet.cells.insert((1 + i, 2), XCell::Num(1.0));
    }
    for (c, cell) in step_row("*", 30.0, 13.0, true).into_iter().enumerate() {
        sheet.cells.insert((5001, c as u32), cell.unwrap());
    }
    let c = compare_xlsx(&bk, &r, Some(&other()), Some(&frame()), "", false, true);
    assert!(
        c.items.iter().all(|i| i.verdict == Verdict::Match),
        "{:?}",
        c.items
            .iter()
            .map(|i| (&i.label, &i.details))
            .collect::<Vec<_>>()
    );
    // 스텝 시트만 55,011칸이다. 남긴 것 + 센 것 = 모든 묶음의 맞댄 칸 합(Task 3이 묶음을 더해도 성립).
    let total: u64 = c.items.iter().map(|i| i.cells.unwrap()).sum();
    assert_eq!(bundle(&c.items, BUNDLE_X_STEPS).cells, Some(55_011));
    assert_eq!(c.checks.len(), MAX_CASE_CHECKS);
    assert_eq!(c.checks.len() as u64 + c.dropped, total);
}

use handicap_verify::exports_xlsx::{
    BUNDLE_X_BRANCHES, BUNDLE_X_SETUP, BUNDLE_X_STATUS, BUNDLE_X_WINDOWS, MAX_REPORT_WINDOWS,
};

#[test]
fn matching_pair_is_all_match() {
    let items = run(&book(), &report());
    let got: Vec<(&str, Option<u64>)> = items.iter().map(|i| (i.label.as_str(), i.cells)).collect();
    assert_eq!(
        got,
        [
            ("XLSX · 시트 구성", Some(11)),
            ("XLSX · 요약 시트", Some(25)),
            ("XLSX · 스텝 시트", Some(33)),
            ("XLSX · 준비 스텝 시트", Some(11)),
            ("XLSX · 초별 값 시트", Some(21)),
            ("XLSX · 상태 코드 시트", Some(2)),
            ("XLSX · 분기 시트", Some(2)),
            ("XLSX · 다른 기준 시트", Some(47)),
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        false,
        true,
    );
    assert_eq!(c.checks.len(), 11 + 25 + 33 + 11 + 21 + 2 + 2 + 47);
    assert!(c.checks.iter().all(|c| c.same));
}

#[test]
fn windows_labels_use_second_numbers() {
    let (m, d) = bad(
        &with("Windows", (3, 2), n(6.0)),
        &report(),
        BUNDLE_X_WINDOWS,
    );
    assert_eq!(
        (m, d),
        (1.0, vec![format!("1초 · {S11} · count: 파일 6, 리포트 5")])
    );
    let c = compare_xlsx(
        &book(),
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        false,
        true,
    );
    let rows: Vec<&str> = c
        .checks
        .iter()
        .filter(|c| c.bundle == BUNDLE_X_WINDOWS)
        .map(|c| c.row.as_str())
        .collect();
    assert_eq!(rows.len(), 21);
    assert!(
        rows.iter()
            .all(|r| r.starts_with("0초 · ") || r.starts_with("1초 · ")),
        "{rows:?}"
    );
    for ch in &c.checks {
        for s in [&ch.row, &ch.got, &ch.want] {
            assert!(!s.contains("17000000"), "{s}");
        }
    }
}

#[test]
fn windows_out_of_span_has_no_number() {
    // 리포트와 파일이 같은 먼 초를 가진다: 맞대기는 하고 번호는 적지 않는다.
    let far = T0 + 5_000;
    let mut r = report();
    r["windows"][2]["ts_second"] = json!(far);
    let bk = with("Windows", (3, 0), n(far as f64));
    let c = compare_xlsx(&bk, &r, Some(&other()), Some(&frame()), "", false, true);
    assert_eq!(bundle(&c.items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
    assert_eq!(
        c.checks
            .iter()
            .filter(|c| c.row == format!("범위 밖의 초 · {S11}"))
            .count(),
        7
    );
    // 틀이 없으면 모든 줄이 범위 밖의 초다.
    let c = compare_xlsx(&book(), &report(), Some(&other()), None, "", false, true);
    assert_eq!(bundle(&c.items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
    assert!(
        c.checks
            .iter()
            .filter(|c| c.bundle == BUNDLE_X_WINDOWS)
            .all(|c| c.row.starts_with("범위 밖의 초 · "))
    );
}

#[test]
fn windows_row_missing_extra_and_bad_key() {
    let (m, d) = bad(&without_row("Windows", 2), &report(), BUNDLE_X_WINDOWS);
    assert_eq!((m, d), (7.0, vec![format!("0초 · {S12}: 파일에 없는 줄")]));
    // 파일에만 있는 초(범위 안): 번호로 적는다.
    let mut bk = book();
    let s = bk.sheets.get_mut("Windows").unwrap();
    s.cells.insert((4, 0), n((T0 + 2) as f64).unwrap());
    s.cells.insert((4, 1), t(S11).unwrap());
    assert_eq!(
        bad(&bk, &report(), BUNDLE_X_WINDOWS),
        (1.0, vec![format!("2초 · {S11}: 리포트에 없는 줄")])
    );
    // 정수가 아닌 초·글자인 초·아주 큰 초: 값을 적지 않는다.
    for cell in [n(T0 as f64 + 0.5), t("1700000000"), n(1e300)] {
        let (m, d) = bad(&with("Windows", (1, 0), cell), &report(), BUNDLE_X_WINDOWS);
        // 그 줄이 리포트에 없는 줄 1 + 기다리던 줄이 파일에 없는 줄 7.
        assert_eq!(m, 8.0);
        assert_eq!(
            d,
            [
                "초를 읽지 못한 줄: 리포트에 없는 줄".to_string(),
                format!("0초 · {S11}: 파일에 없는 줄")
            ]
        );
    }
}

#[test]
fn windows_cap_and_mean() {
    // 60,000을 넘는 정수 ms 칸이 잘리지 않았다.
    let (m, d) = bad(
        &with("Windows", (1, 6), n(70000.0)),
        &report(),
        BUNDLE_X_WINDOWS,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!("0초 · {S11} · p99_ms: 파일 70000, 리포트 60000")]
        )
    );
    // 잘린 값이 있는데 capped가 거짓이다.
    assert_eq!(
        bad(
            &with("Windows", (1, 8), b(false)),
            &report(),
            BUNDLE_X_WINDOWS
        )
        .0,
        1.0
    );
    // mean_us가 없는 창의 mean_ms는 비어야 한다.
    let (m, d) = bad(
        &with("Windows", (3, 7), n(1.0)),
        &report(),
        BUNDLE_X_WINDOWS,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!("1초 · {S11} · mean_ms: 파일 1, 리포트 빈 칸")]
        )
    );
    // mean_ms는 µs ÷ 1000과 비트까지 같아야 한다.
    assert_eq!(
        bad(
            &with("Windows", (1, 7), n(2.501)),
            &report(),
            BUNDLE_X_WINDOWS
        )
        .0,
        1.0
    );
    // 리포트의 창에 capped 키가 없으면 거짓이다.
    let mut r = report();
    r["windows"][2].as_object_mut().unwrap().remove("capped");
    let items = run(&with("Windows", (3, 8), b(false)), &r);
    assert_eq!(bundle(&items, BUNDLE_X_WINDOWS).verdict, Verdict::Match);
}

#[test]
fn windows_blank_when_no_passed_requests() {
    // 둘째 줄(건수 = 오류 수)은 다섯 칸이 비어야 한다.
    let (m, d) = bad(
        &with("Windows", (2, 8), b(false)),
        &report(),
        BUNDLE_X_WINDOWS,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!("0초 · {S12} · capped: 파일 false, 리포트 빈 칸")]
        )
    );
    // 기본 표본이 all이면 그 줄도 차 있어야 한다: p50·p95·p99·capped 네 칸(mean_us는 없다).
    let mut r = report();
    r["sample"]["default"] = json!("all");
    assert_eq!(bad(&book(), &r, BUNDLE_X_WINDOWS).0, 4.0);
}

#[test]
fn windows_report_limits() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("windows");
    let items = run(&book(), &r);
    let i = bundle(&items, BUNDLE_X_WINDOWS);
    assert_eq!(
        (i.verdict, i.cells, i.note.as_deref()),
        (Verdict::Mismatch, Some(0), Some("리포트에 windows가 없음"))
    );
    let mut r = report();
    let one = r["windows"][0].clone();
    r["windows"] = Value::Array(vec![one; MAX_REPORT_WINDOWS + 1]);
    let items = run(&book(), &r);
    assert_eq!(
        bundle(&items, BUNDLE_X_WINDOWS).note.as_deref(),
        Some("리포트의 초별 줄이 너무 많음")
    );
    // 맞댄 칸이 0이면 일치가 아니다(R8).
    let mut r = report();
    r["windows"] = json!([]);
    let mut bk = book();
    bk.sheets
        .get_mut("Windows")
        .unwrap()
        .cells
        .retain(|&(row, _), _| row == 0);
    let items = run(&bk, &r);
    let i = bundle(&items, BUNDLE_X_WINDOWS);
    assert_eq!(
        (i.verdict, i.cells, i.measured),
        (Verdict::Mismatch, Some(0), 0.0)
    );
}

#[test]
fn windows_report_duplicate_key() {
    let mut r = report();
    let first = r["windows"][0].clone();
    r["windows"].as_array_mut().unwrap().push(first);
    let (m, d) = bad(&book(), &r, BUNDLE_X_WINDOWS);
    assert_eq!(m, 7.0);
    assert_eq!(d, [format!("0초 · {S11}: 리포트에 같은 줄이 둘")]);
}

#[test]
fn status_sheet() {
    let (m, d) = bad(&with("Status", (1, 1), n(18.0)), &report(), BUNDLE_X_STATUS);
    assert_eq!(
        (m, d),
        (1.0, vec!["200 · count: 파일 18, 리포트 17".to_string()])
    );
    // 코드가 숫자 칸이면 열쇠가 아니다.
    let (m, d) = bad(
        &with("Status", (1, 0), n(200.0)),
        &report(),
        BUNDLE_X_STATUS,
    );
    assert_eq!(m, 2.0);
    assert_eq!(d, ["200: 리포트에 없는 줄", "200: 파일에 없는 줄"]);
    let mut r = report();
    r.as_object_mut().unwrap().remove("status_distribution");
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_STATUS).note.as_deref(),
        Some("리포트에 status_distribution이 없음")
    );
}

#[test]
fn branches_sheet() {
    let (m, d) = bad(
        &with("Branches", (2, 2), n(2.0)),
        &report(),
        BUNDLE_X_BRANCHES,
    );
    assert_eq!(
        (m, d),
        (1.0, vec![format!("{S31} · none · count: 파일 2, 리포트 1")])
    );
    let (m, d) = bad(&without_row("Branches", 1), &report(), BUNDLE_X_BRANCHES);
    assert_eq!((m, d), (1.0, vec![format!("{S31} · then: 파일에 없는 줄")]));
    // 분기가 없는 리포트: 묶음 줄이 없고, 배열이 비면 시트도 없어야 한다.
    let mut r = report();
    r["if_breakdown"] = json!([]);
    let items = run(&book(), &r);
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("XLSX · {BUNDLE_X_BRANCHES}"))
    );
    assert_eq!(
        bundle(&items, BUNDLE_SHEETS).details,
        ["Branches · 있음: 파일 true, 리포트 false"]
    );
    // 배열은 있고 분기가 0개: 시트는 있어야 하고 묶음 줄은 없다(D8).
    r["if_breakdown"] = json!([{ "step_id": S31, "branches": [] }]);
    let items = run(&book(), &r);
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("XLSX · {BUNDLE_X_BRANCHES}"))
    );
    assert_eq!(bundle(&items, BUNDLE_SHEETS).verdict, Verdict::Match);
}

#[test]
fn setup_sheet_values() {
    let (m, d) = bad(&with("Setup", (1, 1), n(2.0)), &report(), BUNDLE_X_SETUP);
    assert_eq!(
        (m, d),
        (1.0, vec!["setup_failed · 값: 파일 2, 리포트 1".to_string()])
    );
    // 60,000을 넘는 값이 잘리지 않았다.
    let (m, d) = bad(
        &with("Setup", (5, 5), n(70000.0)),
        &report(),
        BUNDLE_X_SETUP,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!("{S21} · p95_ms: 파일 70000, 리포트 60000")]
        )
    );
    assert_eq!(
        bad(&with("Setup", (5, 8), b(false)), &report(), BUNDLE_X_SETUP).0,
        1.0
    );
    // name 칸은 보지 않는다.
    let items = run(&with("Setup", (5, 1), t("다른 이름")), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
    let items = run(&with("Setup", (5, 1), E), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
}

#[test]
fn setup_status_counts() {
    // 순서가 달라도 같다.
    let items = run(&with("Setup", (5, 7), t("200: 5, 0: 1")), &report());
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
    for wrong in [
        "0: 1, 200: 6",
        "0: 1",
        "0: 1, 200: 5, 500: 1",
        "0: 1, 200: 5, 200: 5",
        "0:1,200:5",
        "0: 1, 200: x",
        "0: +1, 200: 5",
        "0: 01, 200: 5",
    ] {
        let (m, d) = bad(&with("Setup", (5, 7), t(wrong)), &report(), BUNDLE_X_SETUP);
        assert_eq!(m, 1.0, "{wrong}");
        assert_eq!(
            d,
            [format!(
                "{S21} · status_counts: 파일 \"{wrong}\", 리포트 \"0: 1, 200: 5\""
            )]
        );
    }
    assert_eq!(
        bad(&with("Setup", (5, 7), n(1.0)), &report(), BUNDLE_X_SETUP).0,
        1.0
    );
}

#[test]
fn status_counts_cell_present() {
    // 코드가 없는 스텝은 칸이 아예 없어야 한다(R12a).
    let mut r = report();
    r["setup"]["steps"][0]["status_counts"] = json!({});
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!(
                "{S21} · status_counts: 파일 \"0: 1, 200: 5\", 리포트 빈 칸"
            )]
        )
    );
    let items = run(&with("Setup", (5, 7), E), &r);
    assert_eq!(bundle(&items, BUNDLE_X_SETUP).verdict, Verdict::Match);
}

#[test]
fn setup_failure_kinds() {
    let (m, d) = bad(&with("Setup", (8, 1), n(2.0)), &report(), BUNDLE_X_SETUP);
    assert_eq!(
        (m, d),
        (1.0, vec!["timeout · count: 파일 2, 리포트 1".to_string()])
    );
    // 스텝 둘의 종류를 더한다.
    let mut r = report();
    let mut second = r["setup"]["steps"][0].clone();
    second["step_id"] = json!("01HX0000000000000000000022");
    second["failure_kinds"] = json!({ "timeout": 2, "dns": 1 });
    r["setup"]["steps"].as_array_mut().unwrap().push(second);
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    // 둘째 스텝 줄 7칸 + timeout 값 1 + dns 줄 1.
    assert_eq!(m, 9.0);
    assert!(
        d.contains(&"timeout · count: 파일 1, 리포트 3".to_string()),
        "{d:?}"
    );
    assert!(d.contains(&"dns: 파일에 없는 줄".to_string()), "{d:?}");
    // 실패 종류가 없는 리포트: 표가 없어야 한다.
    let mut r = report();
    r["setup"]["steps"][0]["failure_kinds"] = json!({});
    let (m, d) = bad(&book(), &r, BUNDLE_X_SETUP);
    assert_eq!(m, 2.0);
    assert_eq!(d, ["모르는 줄: \"failure_kind\"", "모르는 줄: \"timeout\""]);
    // 실패 종류가 너무 많은 리포트.
    let mut r = report();
    let many: serde_json::Map<String, Value> =
        (0..10_001).map(|i| (format!("k{i}"), json!(1))).collect();
    r["setup"]["steps"][0]["failure_kinds"] = Value::Object(many);
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_SETUP).note.as_deref(),
        Some("리포트의 실패 종류가 너무 많음")
    );
    // 있어야 하는데 표가 없다.
    let mut bk = without_row("Setup", 7);
    bk.sheets
        .get_mut("Setup")
        .unwrap()
        .cells
        .retain(|&(row, _), _| row != 8);
    assert_eq!(
        bad(&bk, &report(), BUNDLE_X_SETUP),
        (1.0, vec!["timeout: 파일에 없는 줄".to_string()])
    );
}

#[test]
fn setup_absent_in_report_has_no_bundle() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    let items = run(&book(), &r);
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("XLSX · {BUNDLE_X_SETUP}"))
    );
}

#[test]
fn stray_cells_are_mismatch() {
    let mut bk = book();
    bk.sheets.get_mut("Windows").unwrap().stray = 3;
    let (m, d) = bad(&bk, &report(), BUNDLE_X_WINDOWS);
    assert_eq!(
        (m, d),
        (3.0, vec!["자리가 범위 밖이거나 겹친 칸 3개".to_string()])
    );
}

#[test]
fn details_are_capped() {
    let mut bk = book();
    let s = bk.sheets.get_mut("Status").unwrap();
    for i in 0..5000u32 {
        s.cells.insert((3 + i, 0), t(&format!("ghost{i}")).unwrap());
    }
    let items = run(&bk, &report());
    let i = bundle(&items, BUNDLE_X_STATUS);
    assert_eq!(i.measured, 5000.0);
    assert_eq!(i.details.len(), 21);
    assert_eq!(i.details[20], "보이지 않은 나머지 4980칸");
    let c = compare_xlsx(
        &bk,
        &report(),
        Some(&other()),
        Some(&frame()),
        "",
        false,
        true,
    );
    assert_eq!(
        c.checks
            .iter()
            .filter(|c| c.bundle == BUNDLE_X_STATUS)
            .count(),
        2 + 20 + 1
    );
}

/// 어느 덧말·검사 줄에도 UNIX 시각의 숫자가 없다. 그런 값이 있던 자리의 글자를 돌려준다.
fn assert_no_time(bk: &XBook, rep: &Value, frame: Option<&SecondFrame>) -> Vec<String> {
    let c = compare_xlsx(bk, rep, Some(&other()), frame, "", false, true);
    let mut all: Vec<String> = c.items.iter().flat_map(|i| i.details.clone()).collect();
    for ch in &c.checks {
        all.extend([ch.row.clone(), ch.got.clone(), ch.want.clone()]);
    }
    for s in &all {
        assert!(!s.contains("17000000"), "{s}");
    }
    all
}

#[test]
fn time_never_shown_when_header_row_holds_data() {
    for fr in [Some(&frame()), None] {
        let all = assert_no_time(&with("Windows", (0, 0), n(T0 as f64)), &report(), fr);
        assert!(
            all.iter()
                .any(|s| s == "머리글 글자가 아닌 머리글: 리포트에 없는 칸"),
            "{all:?}"
        );
    }
}

#[test]
fn time_never_shown_in_shifted_windows_rows() {
    let mut bk = book();
    let s = bk.sheets.get_mut("Windows").unwrap();
    let row: Vec<(u32, XCell)> = s
        .cells
        .iter()
        .filter(|((r, _), _)| *r == 1)
        .map(|((_, c), v)| (*c, v.clone()))
        .collect();
    s.cells.retain(|&(r, _), _| r != 1);
    for (c, v) in row {
        s.cells.insert((1, c + 1), v);
    }
    assert_no_time(&bk, &report(), Some(&frame()));
    assert_no_time(&bk, &report(), None);
    // 초가 건수 칸에 놓이면 값이 아니라 고정 글자를 적는다.
    let (m, d) = bad(
        &with("Windows", (1, 2), n(T0 as f64)),
        &report(),
        BUNDLE_X_WINDOWS,
    );
    assert_eq!(
        (m, d),
        (
            1.0,
            vec![format!(
                "0초 · {S11} · count: 파일 시각으로 보이는 값, 리포트 20"
            )]
        )
    );
    assert_no_time(
        &with("Windows", (1, 2), n(T0 as f64)),
        &report(),
        Some(&frame()),
    );
}

#[test]
fn time_never_shown_as_a_summary_row_name() {
    let bk = with("Summary", (20, 0), n(1_700_000_001_000.0));
    let all = assert_no_time(&bk, &report(), Some(&frame()));
    assert!(
        all.iter()
            .any(|s| s == "시각으로 보이는 값: 리포트에 없는 줄"),
        "{all:?}"
    );
    assert_no_time(&with("Summary", (20, 0), E), &report(), Some(&frame()));
}

#[test]
fn time_never_shown_without_a_frame() {
    let bk = with("Summary", (20, 0), n(1_700_000_001_000.0));
    let all = assert_no_time(&bk, &report(), None);
    assert!(
        all.iter()
            .any(|s| s == "시각으로 보이는 값: 리포트에 없는 줄"),
        "{all:?}"
    );
    let all = assert_no_time(&with("Windows", (1, 2), n(T0 as f64)), &report(), None);
    assert!(
        all.iter()
            .any(|s| s.contains("파일 시각으로 보이는 값, 리포트 20")),
        "{all:?}"
    );
}

#[test]
fn one_wrong_report_time_does_not_hide_counts() {
    let mut wrong_window = report();
    wrong_window["windows"].as_array_mut().unwrap().push(json!({
        "step_id": S11, "ts_second": 1_000_000, "count": 1, "error_count": 0,
        "p50_ms": 1, "p95_ms": 1, "p99_ms": 1
    }));
    let mut wrong_start = report();
    wrong_start["basis"]["window"]["start_ms"] = json!(1_000_000_000_i64);
    for mut r in [wrong_window, wrong_start] {
        r["summary"]["count"] = json!(1_500_000);
        let bk = with("Steps", (3, 1), n(1_500_001.0));
        let (m, d) = bad(&bk, &r, BUNDLE_X_STEPS);
        assert_eq!(
            (m, d),
            (
                1.0,
                vec!["* · count: 파일 1500001, 리포트 1500000".to_string()]
            )
        );
        let bk = with("Summary", (20, 0), n(1_700_000_001_000.0));
        let all = assert_no_time(&bk, &r, Some(&frame()));
        assert!(
            all.iter()
                .any(|s| s == "시각으로 보이는 값: 리포트에 없는 줄"),
            "{all:?}"
        );
    }
}

/// Steps 표에 리포트에 없는 줄 이름 하나를 둔 책의 덧말.
fn row_name_details(name: &str, rep: &Value, fr: Option<&SecondFrame>) -> Vec<String> {
    let bk = with("Steps", (4, 0), t(name));
    let c = compare_xlsx(&bk, rep, Some(&other()), fr, "", false, false);
    bundle(&c.items, BUNDLE_X_STEPS).details.clone()
}

#[test]
fn time_hidden_even_next_to_letters() {
    for name in [
        format!("ts{T0}"),
        format!("{T0}ms"),
        format!("ts{T0}000ms"),
        format!("x_{T0}_y"),
        format!("12.{T0}"),
    ] {
        assert_no_time(&with("Steps", (4, 0), t(&name)), &report(), Some(&frame()));
        let d = row_name_details(&name, &report(), Some(&frame()));
        assert!(
            d.iter().any(|s| s.contains("시각으로 보이는 값")),
            "{name}: {d:?}"
        );
    }
    // 글자 사이의 숫자라도 시각이 아니면 그대로 적는다.
    for name in ["01HX0000000000000000000001", "v30x", "a30"] {
        assert_eq!(
            row_name_details(name, &report(), Some(&frame())),
            [format!("{name}: 리포트에 없는 줄")]
        );
    }
}

#[test]
fn implausible_report_time_does_not_hide_small_numbers() {
    // 리포트의 초 값이 5(2000년 이전): 그 앞뒤 60초를 가리지 않는다.
    let mut r = report();
    r["windows"].as_array_mut().unwrap().push(json!({
        "step_id": S11, "ts_second": 5, "count": 1, "error_count": 0,
        "p50_ms": 1, "p95_ms": 1, "p99_ms": 1
    }));
    let (m, d) = bad(&with("Steps", (3, 1), n(31.0)), &r, BUNDLE_X_STEPS);
    assert_eq!(
        (m, d),
        (1.0, vec!["* · count: 파일 31, 리포트 30".to_string()])
    );
    // `basis.window`의 끝이 0 가까운 ms여도 같다.
    let mut r = report();
    r["basis"]["window"]["start_ms"] = json!(5_000);
    let c = compare_xlsx(
        &with("Steps", (3, 1), n(31.0)),
        &r,
        Some(&other()),
        None,
        "",
        false,
        false,
    );
    assert_eq!(
        bundle(&c.items, BUNDLE_X_STEPS).details,
        ["* · count: 파일 31, 리포트 30"]
    );
    // 그럴듯한 리포트 시각의 앞뒤는 여전히 가린다(틀 없이).
    let mut r = report();
    r["windows"].as_array_mut().unwrap().push(json!({
        "step_id": S11, "ts_second": 1_733_650_000_i64, "count": 1, "error_count": 0,
        "p50_ms": 1, "p95_ms": 1, "p99_ms": 1
    }));
    let c = compare_xlsx(
        &with("Steps", (3, 1), n(1_733_650_010.0)),
        &r,
        Some(&other()),
        None,
        "",
        false,
        false,
    );
    assert_eq!(
        bundle(&c.items, BUNDLE_X_STEPS).details,
        ["* · count: 파일 시각으로 보이는 값, 리포트 30"]
    );
}

#[test]
fn file_max_value_never_reaches_measured_as_a_time() {
    let bk = with("Steps", (3, 9), n(1_700_000_001_000.0));
    for fr in [Some(&frame()), None] {
        let c = compare_xlsx(&bk, &report(), Some(&other()), fr, "", true, true);
        let max = c
            .items
            .iter()
            .find(|i| i.label == "XLSX · 전체 줄의 최대")
            .unwrap();
        assert!(max.measured.is_nan(), "{}", max.measured);
        for d in &max.details {
            assert!(!d.contains("17000000"), "{d}");
        }
    }
}

#[test]
fn float_report_times_also_bound_the_guard() {
    let mut r = report();
    for w in r["windows"].as_array_mut().unwrap() {
        let ts = w["ts_second"].as_i64().unwrap();
        w["ts_second"] = json!(ts as f64);
    }
    r["basis"].as_object_mut().unwrap().remove("window");
    let bk = with("Summary", (20, 0), n(1_700_000_001_000.0));
    let all = assert_no_time(&bk, &r, None);
    assert!(
        all.iter()
            .any(|s| s == "시각으로 보이는 값: 리포트에 없는 줄"),
        "{all:?}"
    );
}

#[test]
fn two_out_of_span_seconds_of_one_step_are_not_duplicates() {
    let (far1, far2) = (T0 + 5_000, T0 + 6_000);
    let mut r = report();
    r["windows"][0]["ts_second"] = json!(far1);
    r["windows"][2]["ts_second"] = json!(far2);
    let bk = with("Windows", (1, 0), n(far1 as f64));
    let mut bk2 = bk;
    bk2.sheets
        .get_mut("Windows")
        .unwrap()
        .cells
        .insert((3, 0), n(far2 as f64).unwrap());
    let items = run(&bk2, &r);
    let i = bundle(&items, BUNDLE_X_WINDOWS);
    assert_eq!(i.verdict, Verdict::Match, "{:?}", i.details);
}

#[test]
fn failure_kind_sum_over_two_to_the_53_never_equals() {
    let mut r = report();
    r["setup"]["steps"][0]["failure_kinds"] = json!({ "timeout": (1u64 << 53) + 1 });
    let (m, d) = bad(
        &with("Setup", (8, 1), n((1u64 << 53) as f64)),
        &r,
        BUNDLE_X_SETUP,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d.len(), 1);
    assert!(
        d[0].starts_with("timeout · count: 파일 9007199254740992, 리포트"),
        "{d:?}"
    );
}

#[test]
fn report_overflow_reasons_and_missing_setup_steps() {
    let mut r = report();
    let many: serde_json::Map<String, Value> =
        (0..10_001).map(|i| (format!("{i}"), json!(1))).collect();
    r["status_distribution"] = Value::Object(many);
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_STATUS).note.as_deref(),
        Some("리포트의 상태 코드 줄이 너무 많음")
    );
    let mut r = report();
    let branches: Vec<Value> = (0..10_001)
        .map(|i| json!({ "branch": format!("b{i}"), "count": 1 }))
        .collect();
    r["if_breakdown"] = json!([{ "step_id": S31, "branches": branches }]);
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_BRANCHES).note.as_deref(),
        Some("리포트의 분기 줄이 너무 많음")
    );
    let mut r = report();
    let one = r["setup"]["steps"][0].clone();
    r["setup"]["steps"] = Value::Array(vec![one; 10_001]);
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_SETUP).note.as_deref(),
        Some("리포트의 스텝 줄이 너무 많음")
    );
    let mut r = report();
    r["setup"].as_object_mut().unwrap().remove("steps");
    assert_eq!(
        bundle(&run(&book(), &r), BUNDLE_X_SETUP).note.as_deref(),
        Some("리포트의 setup에 steps가 없음")
    );
}

#[test]
fn status_code_with_a_separator_never_equals() {
    let mut r = report();
    r["setup"]["steps"][0]["status_counts"] = json!({ "0, 1": 1 });
    let (m, _) = bad(&with("Setup", (5, 7), t("0, 1: 1")), &r, BUNDLE_X_SETUP);
    assert_eq!(m, 1.0);
}

// ---- 실패 종류 시트 (A2) ----

use handicap_verify::exports_kinds::BUNDLE_X_FAILURE_KINDS;

/// 첫 스텝에 실패 종류 키가 있고 둘째 스텝(오류 10)은 키가 없는 리포트.
fn kinds_report() -> Value {
    let mut r = report();
    r["steps"][0]["failure_kinds"] = json!({ "body_check": 2, "timeout": 1 });
    r
}

fn kinds_rows() -> Vec<Vec<C>> {
    vec![
        head(&["step_id", "name", "failure_kind", "label", "count"]),
        vec![
            t(S11),
            t("주문"),
            t("body_check"),
            t("본문 검사 실패"),
            n(2.0),
        ],
        vec![t(S11), t("주문"), t("timeout"), t("요청 타임아웃"), n(1.0)],
        vec![t(S12), E, t("not_recorded"), t("기록 없음"), E],
    ]
}

/// `book()`의 `Steps` 뒤에 `FailureKinds` 시트(`rows`)를 넣은 책.
fn kinds_book_of(rows: Vec<Vec<C>>) -> XBook {
    let mut bk = book();
    bk.names.insert(2, "FailureKinds".to_string());
    bk.sheets
        .insert("FailureKinds".to_string(), XSheet::from_rows(rows));
    bk
}

fn kinds_book() -> XBook {
    kinds_book_of(kinds_rows())
}

/// `kinds_book()`의 `FailureKinds` 칸 하나를 바꾼 책. `cell`이 None이면 그 칸을 지운다.
fn kinds_with(pos: (u32, u32), cell: C) -> XBook {
    let mut bk = kinds_book();
    let s = bk.sheets.get_mut("FailureKinds").unwrap();
    match cell {
        Some(c) => {
            s.cells.insert(pos, c);
        }
        None => {
            assert!(s.cells.remove(&pos).is_some(), "지울 칸이 없다: {pos:?}");
        }
    }
    bk
}

#[test]
fn kinds_sheet_matching_pair_is_all_match() {
    let items = run(&kinds_book(), &kinds_report());
    let got: Vec<(&str, Option<u64>)> = items.iter().map(|i| (i.label.as_str(), i.cells)).collect();
    assert_eq!(
        got,
        [
            ("XLSX · 시트 구성", Some(11)),
            ("XLSX · 요약 시트", Some(25)),
            ("XLSX · 스텝 시트", Some(33)),
            ("XLSX · 실패 종류 시트", Some(8)),
            ("XLSX · 준비 스텝 시트", Some(11)),
            ("XLSX · 초별 값 시트", Some(21)),
            ("XLSX · 상태 코드 시트", Some(2)),
            ("XLSX · 분기 시트", Some(2)),
            ("XLSX · 다른 기준 시트", Some(47)),
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }
}

#[test]
fn kinds_sheet_count_changed_is_mismatch() {
    let (m, d) = bad(
        &kinds_with((1, 4), n(3.0)),
        &kinds_report(),
        BUNDLE_X_FAILURE_KINDS,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("{S11} · body_check · count: 파일 3, 리포트 2")]);
}

#[test]
fn kinds_sheet_count_as_text_is_mismatch() {
    let (m, _) = bad(
        &kinds_with((1, 4), t("2")),
        &kinds_report(),
        BUNDLE_X_FAILURE_KINDS,
    );
    assert_eq!(m, 1.0);
}

#[test]
fn kinds_sheet_missing_is_mismatch() {
    let items = run(&book(), &kinds_report());
    let i = bundle(&items, BUNDLE_X_FAILURE_KINDS);
    assert_eq!(
        (i.verdict, i.measured, i.cells),
        (Verdict::Mismatch, 8.0, Some(8))
    );
    let s = bundle(&items, BUNDLE_SHEETS);
    assert_eq!((s.verdict, s.measured), (Verdict::Mismatch, 1.0));
}

#[test]
fn kinds_sheet_not_recorded_row_missing_is_mismatch() {
    let mut rows = kinds_rows();
    rows.pop();
    let (m, d) = bad(
        &kinds_book_of(rows),
        &kinds_report(),
        BUNDLE_X_FAILURE_KINDS,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("{S12} · not_recorded: 파일에 없는 줄")]);
}

#[test]
fn kinds_sheet_not_recorded_with_count_is_mismatch() {
    let (m, _) = bad(
        &kinds_with((3, 4), n(0.0)),
        &kinds_report(),
        BUNDLE_X_FAILURE_KINDS,
    );
    assert_eq!(m, 1.0);
}

#[test]
fn kinds_sheet_row_not_in_report_is_mismatch() {
    let mut rows = kinds_rows();
    rows.push(vec![t(S11), E, t("dns"), E, n(1.0)]);
    let (m, d) = bad(
        &kinds_book_of(rows),
        &kinds_report(),
        BUNDLE_X_FAILURE_KINDS,
    );
    assert_eq!(m, 1.0);
    assert_eq!(d, [format!("{S11} · dns: 리포트에 없는 줄")]);
}

#[test]
fn kinds_sheet_header_swapped_is_mismatch() {
    let bk = kinds_with((0, 1), t("label"));
    let bk = {
        let mut bk = bk;
        let s = bk.sheets.get_mut("FailureKinds").unwrap();
        s.cells.insert((0, 3), XCell::Text("name".to_string()));
        bk
    };
    let (m, _) = bad(&bk, &kinds_report(), BUNDLE_X_FAILURE_KINDS);
    assert_eq!(m, 2.0);
}

#[test]
fn kinds_sheet_name_and_label_are_not_compared() {
    let bk = kinds_with((1, 1), t("다른 이름"));
    let bk = {
        let mut bk = bk;
        let s = bk.sheets.get_mut("FailureKinds").unwrap();
        s.cells.insert((2, 3), XCell::Text("다른 낱말".to_string()));
        s.cells.remove(&(1, 3));
        bk
    };
    let (m, d) = bad(&bk, &kinds_report(), BUNDLE_X_FAILURE_KINDS);
    assert_eq!(m, 0.0, "{d:?}");
}

#[test]
fn kinds_sheet_header_only_when_no_errors_is_match() {
    let mut r = report();
    r["steps"][0]["failure_kinds"] = json!({});
    r["steps"][1]["failure_kinds"] = json!({});
    let items = run(&kinds_book_of(vec![kinds_rows().remove(0)]), &r);
    let i = bundle(&items, BUNDLE_X_FAILURE_KINDS);
    assert_eq!((i.verdict, i.cells), (Verdict::Match, Some(5)));
}

#[test]
fn old_report_without_kinds_has_no_kinds_sheet_line() {
    let items = run(&book(), &report());
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("XLSX · {BUNDLE_X_FAILURE_KINDS}"))
    );
    // 옛 run 리포트에 시트가 붙은 파일: 시트 구성만 어긋난다.
    let items = run(&kinds_book(), &report());
    let s = bundle(&items, BUNDLE_SHEETS);
    assert_eq!((s.verdict, s.measured), (Verdict::Mismatch, 1.0));
    assert_eq!(s.details, ["FailureKinds · 있음: 파일 true, 리포트 false"]);
}

#[test]
fn kinds_sheet_not_an_object_is_one_line() {
    let mut r = kinds_report();
    r["steps"][1]["failure_kinds"] = json!(null);
    let items = run(&kinds_book(), &r);
    let i = bundle(&items, BUNDLE_X_FAILURE_KINDS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.cells, Some(0));
    assert_eq!(
        i.note.as_deref(),
        Some("리포트의 failure_kinds를 읽지 못함")
    );
}

/// 맞대는 시트는 모두 읽어야 한다 — `KNOWN_SHEETS`에 넣고 `READ_SHEETS`에 빠뜨리면 실제 파일에서
/// 「시트: 파일에 없음」이 난다(`XBook`을 손으로 만드는 이 파일의 다른 테스트로는 안 보인다).
/// `Stairs`·`FailureFields`만 예외다: `compare_xlsx`는 그 시트들의 있고 없음만 본다(`sheet_wanted`의 갈래, 묶음 없음).
#[test]
fn every_compared_sheet_is_read() {
    use handicap_verify::exports_xlsx::KNOWN_SHEETS;
    use handicap_verify::xlsx_read::READ_SHEETS;
    for name in KNOWN_SHEETS
        .iter()
        .filter(|n| **n != "Stairs" && **n != "FailureFields")
    {
        assert!(READ_SHEETS.contains(name), "READ_SHEETS에 {name}가 없다");
    }
    assert!(!READ_SHEETS.contains(&"Stairs"));
    assert!(!READ_SHEETS.contains(&"FailureFields"));
    assert_eq!(READ_SHEETS.len(), KNOWN_SHEETS.len() - 2);
}

/// `FailureFields` 시트(body-check B3)는 있고 없음만 본다 — 내용은 맞대지 않는다(검증 도구의 시험
/// 시나리오는 칸을 고르지 않아 이 시트가 생기지 않는다).
#[test]
fn failure_fields_sheet_known() {
    let mut r = report();
    r["steps"][0]["failure_fields"] = json!({ "code_path": "$.code", "counts": null });
    let mut bk = book();
    bk.names.push("FailureFields".to_string());
    let items = run(&bk, &r);
    let s = bundle(&items, BUNDLE_SHEETS);
    assert!(
        !s.details.iter().any(|d| d.contains("모르는 시트")),
        "{:?}",
        s.details
    );
    assert!(
        !s.details.iter().any(|d| d.contains("FailureFields")),
        "{:?}",
        s.details
    );
    // 키 없는 리포트에 그 시트가 있으면 있음 칸이 어긋난다.
    let (m, d) = bad(&bk, &report(), BUNDLE_SHEETS);
    assert_eq!(m, 1.0);
    assert_eq!(d, ["FailureFields · 있음: 파일 true, 리포트 false"]);
    // 키 있는 리포트에 시트가 없으면 반대로 어긋난다.
    let (m, d) = bad(&book(), &r, BUNDLE_SHEETS);
    assert_eq!(m, 1.0);
    assert_eq!(d, ["FailureFields · 있음: 파일 false, 리포트 true"]);
}
