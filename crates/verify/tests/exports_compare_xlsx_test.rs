//! 비교 XLSX(`compare.xlsx`)를 run마다의 리포트와 맞댄다 — 글자와 지표 시트 셋.
//! 기다리는 칸은 spec F11·F12를 손으로 옮겨 적는다(구현의 글자 함수를 부르지 않는다).

use handicap_verify::compare::{Item, Verdict};
use handicap_verify::exports::{CellCheck, Compared};
use handicap_verify::exports_compare::{Change, Dir, Seen, Val};
use handicap_verify::exports_compare_xlsx::{
    compare_compare_xlsx, xlsx_change_text, xlsx_value_text,
};
use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
use serde_json::{Value, json};

// ---- 글자 ----

fn ct(c: Change) -> Option<String> {
    xlsx_change_text(c)
}

fn q(s: &str) -> Option<String> {
    Some(format!("\"{s}\""))
}

#[test]
fn text_pct_up() {
    assert_eq!(ct(Change::Pct(0.5)), q("▲ +50.0%"));
}

#[test]
fn text_pct_down() {
    assert_eq!(ct(Change::Pct((100.0 - 150.0) / 150.0)), q("▼ -33.3%"));
}

#[test]
fn text_pct_same() {
    assert_eq!(ct(Change::Pct(0.0)), q("+0.0%"));
}

#[test]
fn text_tiny_up() {
    assert_eq!(ct(Change::Pct(0.0001)), q("▲ +0.0%"));
}

#[test]
fn text_tiny_down() {
    assert_eq!(ct(Change::Pct(-0.0000001)), q("▼ -0.0%"));
}

#[test]
fn text_no_base() {
    assert_eq!(ct(Change::NoBase { grew: true }), q("▲ 신규"));
    assert_eq!(ct(Change::NoBase { grew: false }), q("동일"));
}

#[test]
fn text_capped() {
    assert_eq!(ct(Change::Capped(Dir::Up)), q("▲ —"));
    assert_eq!(ct(Change::Capped(Dir::Down)), q("▼ —"));
    assert_eq!(ct(Change::Capped(Dir::Flat)), q("—"));
}

#[test]
fn text_blank_and_unreadable() {
    assert_eq!(ct(Change::Blank), Some("빈 칸".to_string()));
    assert_eq!(ct(Change::Unreadable), None);
    assert_eq!(ct(Change::Pct(f64::MAX)), None);
}

#[test]
fn value_texts() {
    let num = |v: f64| Val::Num {
        v,
        us: None,
        cut: false,
    };
    assert_eq!(xlsx_value_text(Val::Missing), Some("빈 칸".to_string()));
    assert_eq!(xlsx_value_text(num(1234.567)), Some("1234.567".to_string()));
    assert_eq!(xlsx_value_text(num(0.3)), Some("0.3".to_string()));
    assert_eq!(xlsx_value_text(Val::Unreadable), None);
}

// ---- 리포트 픽스처(exports_compare_test.rs의 run 셋과 같은 값) ----

const ID1: &str = "RUNID-ONE";
const ID2: &str = "RUNID-TWO";
const ID3: &str = "RUNID-THREE";

fn ids(n: usize) -> Vec<String> {
    [ID1, ID2, ID3][..n].iter().map(|s| s.to_string()).collect()
}

fn sum_stats(v: [u64; 8]) -> Value {
    json!({
        "min_us": v[0], "mean_us": v[1], "p50_us": v[2], "p90_us": v[3],
        "p95_us": v[4], "p99_us": v[5], "max_us": v[6], "stdev_us": v[7],
        "capped": false,
    })
}

/// 순서: p95, mean, min, max, stdev, p90.
fn step_json(id: &str, count: u64, errors: u64, v: [u64; 6]) -> Value {
    json!({
        "step_id": id, "count": count, "error_count": errors,
        "stats": {
            "p95_us": v[0], "mean_us": v[1], "min_us": v[2],
            "max_us": v[3], "stdev_us": v[4], "p90_us": v[5],
            "capped": false,
        },
    })
}

fn run_json(count: u64, errors: u64, rps: f64, stats: Value, steps: Vec<Value>) -> Value {
    json!({
        "run": {
            "status": "completed",
            "started_at": 1_700_000_000_000_u64,
            "ended_at": 1_700_000_005_000_u64,
        },
        "sample": { "default": "passed" },
        "latency_basis": { "selected": "body" },
        "summary": { "count": count, "errors": errors, "rps": rps, "stats": stats },
        "steps": steps,
        "insights": [],
    })
}

/// 픽스처 run 하나(0 = run 1, 1 = run 2, 2 = run 3).
fn report_of(kind: usize) -> Value {
    match kind {
        0 => run_json(
            10,
            0,
            10.5,
            sum_stats([10000, 50000, 50000, 80000, 100000, 120000, 130000, 20000]),
            vec![
                step_json("a", 5, 0, [90000, 40000, 10000, 100000, 20000, 80000]),
                step_json("b", 5, 0, [110000, 60000, 20000, 120000, 30000, 100000]),
            ],
        ),
        1 => run_json(
            10,
            3,
            21.0,
            sum_stats([20000, 100000, 100000, 160000, 150000, 240000, 260000, 40000]),
            vec![
                step_json("a", 5, 1, [180000, 80000, 20000, 200000, 40000, 160000]),
                step_json("b", 5, 2, [165000, 120000, 40000, 240000, 60000, 200000]),
            ],
        ),
        _ => run_json(
            4,
            4,
            31.5,
            sum_stats([1000, 2000, 2000, 3000, 4000, 5000, 6000, 700]),
            vec![step_json("a", 4, 4, [1000, 2000, 3000, 4000, 5000, 6000])],
        ),
    }
}

// ---- 손으로 옮긴 칸(spec F11·F12) ----

/// run 하나의 값 칸. None = 칸 없음.
struct RunCells {
    /// p50, p90, p95, p99, mean, min, max, stdev, rps, error_rate.
    summary: [Option<f64>; 10],
    /// 스텝 a, b의 p95_ms.
    steps: [Option<f64>; 2],
    /// 스텝 a, b × p95, mean, min, max, stdev, p90.
    stats: [[Option<f64>; 6]; 2],
    count: f64,
}

/// 기준이 아닌 run 하나의 변화 칸. None = 칸 없음.
struct DeltaCells {
    summary: [Option<&'static str>; 10],
    steps: [Option<&'static str>; 2],
    stats: [[Option<&'static str>; 6]; 2],
}

const RUN1: RunCells = RunCells {
    summary: [
        Some(50.0),
        Some(80.0),
        Some(100.0),
        Some(120.0),
        Some(50.0),
        Some(10.0),
        Some(130.0),
        Some(20.0),
        Some(10.5),
        Some(0.0),
    ],
    steps: [Some(90.0), Some(110.0)],
    stats: [
        [
            Some(90.0),
            Some(40.0),
            Some(10.0),
            Some(100.0),
            Some(20.0),
            Some(80.0),
        ],
        [
            Some(110.0),
            Some(60.0),
            Some(20.0),
            Some(120.0),
            Some(30.0),
            Some(100.0),
        ],
    ],
    count: 10.0,
};

const RUN2: RunCells = RunCells {
    summary: [
        Some(100.0),
        Some(160.0),
        Some(150.0),
        Some(240.0),
        Some(100.0),
        Some(20.0),
        Some(260.0),
        Some(40.0),
        Some(21.0),
        Some(0.3),
    ],
    steps: [Some(180.0), Some(165.0)],
    stats: [
        [
            Some(180.0),
            Some(80.0),
            Some(20.0),
            Some(200.0),
            Some(40.0),
            Some(160.0),
        ],
        [
            Some(165.0),
            Some(120.0),
            Some(40.0),
            Some(240.0),
            Some(60.0),
            Some(200.0),
        ],
    ],
    count: 10.0,
};

const RUN3: RunCells = RunCells {
    summary: [
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(31.5),
        Some(1.0),
    ],
    steps: [None, None],
    stats: [[None; 6]; 2],
    count: 4.0,
};

const UP100: Option<&str> = Some("▲ +100.0%");
const UP50: Option<&str> = Some("▲ +50.0%");
const DOWN50: Option<&str> = Some("▼ -50.0%");
const DOWN33: Option<&str> = Some("▼ -33.3%");
const SAME0: Option<&str> = Some("+0.0%");

/// 기준 run 1, 비교 run 2.
const D_1_2: DeltaCells = DeltaCells {
    summary: [
        UP100,
        UP100,
        UP50,
        UP100,
        UP100,
        UP100,
        UP100,
        UP100,
        UP100,
        Some("▲ 신규"),
    ],
    steps: [UP100, UP50],
    stats: [[UP100; 6], [UP50, UP100, UP100, UP100, UP100, UP100]],
};

/// 기준 run 1, 비교 run 3.
const D_1_3: DeltaCells = DeltaCells {
    summary: [
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some("▲ +200.0%"),
        Some("▲ 신규"),
    ],
    steps: [None, None],
    stats: [[None; 6]; 2],
};

/// 기준 run 2, 비교 run 1.
const D_2_1: DeltaCells = DeltaCells {
    summary: [
        DOWN50,
        DOWN50,
        DOWN33,
        DOWN50,
        DOWN50,
        DOWN50,
        DOWN50,
        DOWN50,
        DOWN50,
        Some("▼ -100.0%"),
    ],
    steps: [DOWN50, DOWN33],
    stats: [
        [DOWN50; 6],
        [DOWN33, DOWN50, DOWN50, DOWN50, DOWN50, DOWN50],
    ],
};

/// 기준 run 2, 비교 run 3.
const D_2_3: DeltaCells = DeltaCells {
    summary: [
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some("▲ +50.0%"),
        Some("▲ +233.3%"),
    ],
    steps: [None, None],
    stats: [[None; 6]; 2],
};

/// 기준·비교 모두 run 1의 리포트.
const D_SAME: DeltaCells = DeltaCells {
    summary: [
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        SAME0,
        Some("동일"),
    ],
    steps: [SAME0, SAME0],
    stats: [[SAME0; 6]; 2],
};

const SUMMARY_NAMES: [&str; 10] = [
    "p50_ms",
    "p90_ms",
    "p95_ms",
    "p99_ms",
    "mean_ms",
    "min_ms",
    "max_ms",
    "stdev_ms",
    "rps",
    "error_rate",
];
const STAT_NAMES: [&str; 6] = [
    "p95_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms", "p90_ms",
];
const STEP_NAMES: [&str; 2] = ["a", "b"];

fn run_cells(kind: usize) -> &'static RunCells {
    match kind {
        0 => &RUN1,
        1 => &RUN2,
        _ => &RUN3,
    }
}

fn delta_cells(base_kind: usize, kind: usize) -> &'static DeltaCells {
    match (base_kind, kind) {
        (0, 1) => &D_1_2,
        (0, 2) => &D_1_3,
        (1, 0) => &D_2_1,
        (1, 2) => &D_2_3,
        (0, 0) => &D_SAME,
        other => panic!("손으로 옮긴 변화 칸이 없음: {other:?}"),
    }
}

fn text(s: &str) -> Option<XCell> {
    Some(XCell::Text(s.to_string()))
}

fn num(v: Option<f64>) -> Option<XCell> {
    v.map(XCell::Num)
}

fn delta(s: Option<&str>) -> Option<XCell> {
    s.map(|s| XCell::Text(s.to_string()))
}

/// 머리 줄: 열쇠 칸들, run마다의 값 칸(`mark`면 기준 run에 ` (base)`), 기준이 아닌 run마다의 `Δ% <id>`.
fn head(keys: &[&str], run_ids: &[String], base: usize, mark: bool) -> Vec<Option<XCell>> {
    let mut row: Vec<Option<XCell>> = keys.iter().map(|k| text(k)).collect();
    for (i, id) in run_ids.iter().enumerate() {
        if mark && i == base {
            row.push(text(&format!("{id} (base)")));
        } else {
            row.push(text(id));
        }
    }
    for (i, id) in run_ids.iter().enumerate() {
        if i != base {
            row.push(text(&format!("Δ% {id}")));
        }
    }
    row
}

/// `kinds`의 run들로 일치하는 통합 문서를 만든다. 시트: Summary · Steps · Step stats · Runs.
fn book(kinds: &[usize], run_ids: &[String], base: usize) -> XBook {
    let runs: Vec<&RunCells> = kinds.iter().map(|&k| run_cells(k)).collect();
    let deltas: Vec<Option<&DeltaCells>> = kinds
        .iter()
        .enumerate()
        .map(|(i, &k)| (i != base).then(|| delta_cells(kinds[base], k)))
        .collect();

    let mut summary = vec![head(&["metric"], run_ids, base, true)];
    for (m, name) in SUMMARY_NAMES.iter().enumerate() {
        let mut row = vec![text(name)];
        row.extend(runs.iter().map(|r| num(r.summary[m])));
        row.extend(deltas.iter().flatten().map(|d| delta(d.summary[m])));
        summary.push(row);
    }

    let mut steps = vec![head(&["step_id"], run_ids, base, false)];
    for (s, name) in STEP_NAMES.iter().enumerate() {
        let mut row = vec![text(name)];
        row.extend(runs.iter().map(|r| num(r.steps[s])));
        row.extend(deltas.iter().flatten().map(|d| delta(d.steps[s])));
        steps.push(row);
    }

    let mut stats = vec![head(&["step_id", "metric"], run_ids, base, true)];
    for (s, step) in STEP_NAMES.iter().enumerate() {
        for (m, metric) in STAT_NAMES.iter().enumerate() {
            let mut row = vec![text(step), text(metric)];
            row.extend(runs.iter().map(|r| num(r.stats[s][m])));
            row.extend(deltas.iter().flatten().map(|d| delta(d.stats[s][m])));
            stats.push(row);
        }
    }

    let mut runs_sheet = vec![
        [
            "run_id",
            "label",
            "status",
            "started_at",
            "ended_at",
            "count",
            "latency_sample",
            "latency_basis",
        ]
        .iter()
        .map(|h| text(h))
        .collect::<Vec<_>>(),
    ];
    for (id, r) in run_ids.iter().zip(&runs) {
        runs_sheet.push(vec![
            text(id),
            None,
            text("completed"),
            Some(XCell::Num(1_700_000_000_000.0)),
            Some(XCell::Num(1_700_000_005_000.0)),
            Some(XCell::Num(r.count)),
            text("passed"),
            text("body"),
        ]);
    }

    let mut b = XBook {
        names: ["Summary", "Steps", "Step stats", "Runs"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        ..XBook::default()
    };
    for (name, rows) in [
        ("Summary", summary),
        ("Steps", steps),
        ("Step stats", stats),
        ("Runs", runs_sheet),
    ] {
        b.sheets.insert(name.to_string(), XSheet::from_rows(rows));
    }
    b
}

struct Doc {
    book: XBook,
    reports: Vec<Value>,
    ids: Vec<String>,
    base: usize,
}

fn doc(kinds: &[usize], base: usize) -> Doc {
    let ids = ids(kinds.len());
    Doc {
        book: book(kinds, &ids, base),
        reports: kinds.iter().map(|&k| report_of(k)).collect(),
        ids,
        base,
    }
}

/// 잘림 픽스처: run 둘에서 run 2의 `summary.stats.max_us`만 60,000,000.
fn capped_doc(base: usize) -> Doc {
    let mut d = doc(&[0, 1], base);
    d.reports[1]["summary"]["stats"]["max_us"] = json!(60_000_000);
    let run2 = if base == 1 {
        format!("{ID2} (base)")
    } else {
        ID2.to_string()
    };
    set(
        &mut d.book,
        "Summary",
        &["max_ms"],
        &run2,
        Some(XCell::Num(60000.0)),
    );
    if base == 0 {
        set(
            &mut d.book,
            "Summary",
            &["max_ms"],
            "Δ% RUNID-TWO",
            text("▲ —"),
        );
    } else {
        set(
            &mut d.book,
            "Summary",
            &["max_ms"],
            "Δ% RUNID-ONE",
            text("▼ —"),
        );
    }
    d
}

fn run(d: &Doc) -> (Compared, Seen) {
    compare_compare_xlsx(&d.book, &d.reports, &d.ids, d.base, false)
}

// ---- 시트 고치기 ----

fn sheet_mut<'a>(b: &'a mut XBook, sheet: &str) -> &'a mut XSheet {
    b.sheets.get_mut(sheet).expect("시트")
}

fn col_of(s: &XSheet, header: &str) -> u32 {
    s.cells
        .iter()
        .find(|((r, _), c)| *r == 0 && **c == XCell::Text(header.to_string()))
        .map(|((_, c), _)| *c)
        .expect("머리글")
}

fn row_of(s: &XSheet, keys: &[&str]) -> u32 {
    let last = s.cells.keys().map(|(r, _)| *r).max().unwrap_or(0);
    (1..=last)
        .find(|&r| {
            keys.iter()
                .enumerate()
                .all(|(c, k)| s.cells.get(&(r, c as u32)) == Some(&XCell::Text(k.to_string())))
        })
        .expect("줄")
}

fn set(b: &mut XBook, sheet: &str, keys: &[&str], header: &str, cell: Option<XCell>) {
    let s = sheet_mut(b, sheet);
    let at = (row_of(s, keys), col_of(s, header));
    match cell {
        Some(c) => {
            s.cells.insert(at, c);
        }
        None => {
            s.cells.remove(&at);
        }
    }
}

fn rename_header(b: &mut XBook, sheet: &str, from: &str, to: &str) {
    let s = sheet_mut(b, sheet);
    let c = col_of(s, from);
    s.cells.insert((0, c), XCell::Text(to.to_string()));
}

fn add_header(b: &mut XBook, sheet: &str, name: &str) {
    let s = sheet_mut(b, sheet);
    let next = s.cells.keys().map(|(_, c)| *c + 1).max().unwrap_or(0);
    s.cells.insert((0, next), XCell::Text(name.to_string()));
}

fn remove_row(b: &mut XBook, sheet: &str, keys: &[&str]) {
    let s = sheet_mut(b, sheet);
    let r = row_of(s, keys);
    s.cells.retain(|(row, _), _| *row != r);
}

fn keep_header_only(b: &mut XBook, sheet: &str) {
    sheet_mut(b, sheet).cells.retain(|(row, _), _| *row == 0);
}

fn append_row(b: &mut XBook, sheet: &str, cells: Vec<Option<XCell>>) {
    let s = sheet_mut(b, sheet);
    let next = s.cells.keys().map(|(r, _)| *r + 1).max().unwrap_or(0);
    for (c, cell) in cells.into_iter().enumerate() {
        if let Some(cell) = cell {
            s.cells.insert((next, c as u32), cell);
        }
    }
}

// ---- 줄 찾기 ----

const SUMMARY_VALUES: &str = "요약 시트의 run별 값";
const SUMMARY_CHANGES: &str = "요약 시트의 변화 글자";
const STEPS_VALUES: &str = "스텝 시트의 run별 값";
const STEPS_CHANGES: &str = "스텝 시트의 변화 글자";
const STATS_VALUES: &str = "스텝 통계 시트의 run별 값";
const STATS_CHANGES: &str = "스텝 통계 시트의 변화 글자";
const SIX: [&str; 6] = [
    SUMMARY_VALUES,
    SUMMARY_CHANGES,
    STEPS_VALUES,
    STEPS_CHANGES,
    STATS_VALUES,
    STATS_CHANGES,
];

fn label(base: usize, name: &str) -> String {
    format!("비교 XLSX(기준 run {}) · {name}", base + 1)
}

fn item<'a>(c: &'a Compared, base: usize, name: &str) -> &'a Item {
    let want = label(base, name);
    c.items
        .iter()
        .find(|i| i.label == want)
        .unwrap_or_else(|| panic!("줄이 없음: {want}"))
}

fn mismatched(c: &Compared) -> Vec<&str> {
    c.items
        .iter()
        .filter(|i| i.verdict == Verdict::Mismatch)
        .map(|i| i.label.as_str())
        .collect()
}

fn all_match(c: &Compared) -> bool {
    c.items.iter().all(|i| i.verdict == Verdict::Match)
}

// ---- 맞대기 ----

#[test]
fn three_sheets_match() {
    let (c, _) = run(&doc(&[0, 1], 0));
    let cells = [20, 10, 4, 2, 24, 12];
    for (name, n) in SIX.iter().zip(cells) {
        let it = item(&c, 0, name);
        assert_eq!(it.verdict, Verdict::Match, "{name}: {:?}", it.details);
        assert_eq!(it.measured, 0.0, "{name}");
        assert_eq!(it.cells, Some(n), "{name}");
    }
    assert!(all_match(&c), "{:?}", mismatched(&c));
}

#[test]
fn base_in_middle_matches() {
    let (c, _) = run(&doc(&[0, 1, 2], 1));
    for name in SIX {
        let it = item(&c, 1, name);
        assert_eq!(it.verdict, Verdict::Match, "{name}: {:?}", it.details);
        assert!(it.label.contains("(기준 run 2)"));
    }
    assert!(all_match(&c), "{:?}", mismatched(&c));
    let (c, _) = run(&doc(&[0, 1, 2], 0));
    assert!(all_match(&c), "{:?}", mismatched(&c));
}

#[test]
fn steps_sheet_header_has_no_base_mark() {
    let plain = doc(&[0, 1], 0);
    let (c, _) = run(&plain);
    assert_eq!(item(&c, 0, STEPS_VALUES).verdict, Verdict::Match);
    let mut d = doc(&[0, 1], 0);
    rename_header(&mut d.book, "Steps", ID1, &format!("{ID1} (base)"));
    let (c, _) = run(&d);
    assert_eq!(item(&c, 0, STEPS_VALUES).verdict, Verdict::Mismatch);
}

#[test]
fn value_off_by_one_us() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        ID2,
        Some(XCell::Num(150.001)),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES)]);
    assert_eq!(item(&c, 0, SUMMARY_VALUES).measured, 1.0);
}

#[test]
fn change_arrow_only() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        "Δ% RUNID-TWO",
        text("▼ +50.0%"),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn change_last_digit() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        "Δ% RUNID-TWO",
        text("▲ +50.1%"),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn change_from_wrong_base() {
    let mut d = doc(&[0, 1, 2], 0);
    // run 3의 rps를 run 2 기준으로: (31.5 − 21) ÷ 21 = 0.5.
    set(
        &mut d.book,
        "Summary",
        &["rps"],
        "Δ% RUNID-THREE",
        text("▲ +50.0%"),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn capped_expected_but_pct() {
    let d = capped_doc(0);
    let (c, seen) = run(&d);
    assert!(all_match(&c), "{:?}", mismatched(&c));
    assert!(seen.capped_up);
    let mut d = capped_doc(0);
    set(
        &mut d.book,
        "Summary",
        &["max_ms"],
        "Δ% RUNID-TWO",
        text("▲ +100.0%"),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn capped_down_seen() {
    let (c, seen) = run(&capped_doc(1));
    assert!(all_match(&c), "{:?}", mismatched(&c));
    assert!(seen.capped_down);
    assert!(!seen.capped_up);
}

#[test]
fn blank_expected_but_text() {
    let mut d = doc(&[0, 1, 2], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        "Δ% RUNID-THREE",
        text("동일"),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn number_cell_as_text() {
    let mut d = doc(&[0, 1], 0);
    set(&mut d.book, "Summary", &["p95_ms"], ID2, text("150"));
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES)]);
}

#[test]
fn change_cell_as_number() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        "Δ% RUNID-TWO",
        Some(XCell::Num(0.5)),
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
}

#[test]
fn one_sided_step_has_value() {
    let mut d = doc(&[0, 1, 2], 0);
    set(&mut d.book, "Steps", &["b"], ID3, Some(XCell::Num(1.0)));
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, STEPS_VALUES)]);
}

#[test]
fn step_stats_row_missing() {
    let mut d = doc(&[0, 1], 0);
    remove_row(&mut d.book, "Step stats", &["a", "p95_ms"]);
    let (c, _) = run(&d);
    assert_eq!(
        mismatched(&c),
        [label(0, STATS_VALUES), label(0, STATS_CHANGES)]
    );
    assert_eq!(item(&c, 0, STATS_VALUES).measured, 2.0);
    assert_eq!(item(&c, 0, STATS_CHANGES).measured, 1.0);
}

#[test]
fn step_stats_row_extra() {
    let mut d = doc(&[0, 1], 0);
    append_row(
        &mut d.book,
        "Step stats",
        vec![
            text("zz"),
            text("p95_ms"),
            Some(XCell::Num(1.0)),
            Some(XCell::Num(2.0)),
            text("▲ +100.0%"),
        ],
    );
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, STATS_VALUES)]);
    assert_eq!(item(&c, 0, STATS_VALUES).measured, 1.0);
}

#[test]
fn base_mark_on_wrong_run() {
    let mut d = doc(&[0, 1], 0);
    rename_header(&mut d.book, "Summary", &format!("{ID1} (base)"), ID1);
    rename_header(&mut d.book, "Summary", ID2, &format!("{ID2} (base)"));
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES)]);
    assert_eq!(item(&c, 0, SUMMARY_VALUES).measured, 22.0);
    assert_eq!(item(&c, 0, SUMMARY_CHANGES).verdict, Verdict::Match);
    for it in &c.items {
        for text in it.details.iter().chain(it.note.iter()) {
            assert!(!text.contains("RUNID"), "{text}");
        }
    }
}

#[test]
fn delta_header_for_base_is_extra() {
    let mut d = doc(&[0, 1], 0);
    add_header(&mut d.book, "Summary", &format!("Δ% {ID1}"));
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES)]);
    assert_eq!(item(&c, 0, SUMMARY_VALUES).measured, 1.0);
}

#[test]
fn no_steps_headers_only_match() {
    let mut d = doc(&[0, 1], 0);
    for r in &mut d.reports {
        r["steps"] = json!([]);
    }
    keep_header_only(&mut d.book, "Steps");
    keep_header_only(&mut d.book, "Step stats");
    let (c, _) = run(&d);
    for (name, n) in [
        (STEPS_VALUES, 3),
        (STEPS_CHANGES, 1),
        (STATS_VALUES, 4),
        (STATS_CHANGES, 1),
    ] {
        let it = item(&c, 0, name);
        assert_eq!(it.verdict, Verdict::Match, "{name}: {:?}", it.details);
        assert_eq!(it.cells, Some(n), "{name}");
    }
}

#[test]
fn report_steps_not_array() {
    let mut d = doc(&[0, 1], 0);
    d.reports[1]["steps"] = json!("x");
    let (c, _) = run(&d);
    for name in [STEPS_VALUES, STEPS_CHANGES, STATS_VALUES, STATS_CHANGES] {
        let it = item(&c, 0, name);
        assert_eq!(it.verdict, Verdict::Mismatch, "{name}");
        assert_eq!(it.cells, Some(0), "{name}");
        assert!(it.measured.is_nan(), "{name}");
        assert_eq!(it.note.as_deref(), Some("리포트에 steps가 없음"), "{name}");
    }
    assert_eq!(item(&c, 0, SUMMARY_VALUES).verdict, Verdict::Match);
    assert_eq!(item(&c, 0, SUMMARY_CHANGES).verdict, Verdict::Match);
}

#[test]
fn stray_cells_are_mismatch() {
    let mut d = doc(&[0, 1], 0);
    sheet_mut(&mut d.book, "Summary").stray = 3;
    let (c, _) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES)]);
    assert_eq!(item(&c, 0, SUMMARY_VALUES).measured, 3.0);
}

#[test]
fn seen_branches_xlsx() {
    let (c, seen) = run(&doc(&[0, 1, 2], 0));
    assert!(all_match(&c), "{:?}", mismatched(&c));
    assert_eq!(
        seen,
        Seen {
            new_text: true,
            ..Seen::default()
        }
    );
    let (c, seen) = run(&doc(&[0, 0], 0));
    assert!(all_match(&c), "{:?}", mismatched(&c));
    assert_eq!(
        seen,
        Seen {
            same_text: true,
            ..Seen::default()
        }
    );
}

#[test]
fn seen_not_set_on_mismatch() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Summary",
        &["error_rate"],
        "Δ% RUNID-TWO",
        text("동일"),
    );
    let (c, seen) = run(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_CHANGES)]);
    assert!(!seen.new_text);
    assert!(!seen.same_text);
}

#[test]
fn report_without_summary() {
    let mut d = doc(&[0, 1], 0);
    d.reports[1].as_object_mut().unwrap().remove("summary");
    let (c, _) = run(&d);
    for name in [SUMMARY_VALUES, SUMMARY_CHANGES] {
        let it = item(&c, 0, name);
        assert_eq!(it.verdict, Verdict::Mismatch, "{name}");
        assert!(it.measured.is_nan(), "{name}");
        assert_eq!(it.cells, Some(0), "{name}");
        assert_eq!(
            it.note.as_deref(),
            Some("리포트에 summary가 없음"),
            "{name}"
        );
    }
    for name in [STEPS_VALUES, STEPS_CHANGES, STATS_VALUES, STATS_CHANGES] {
        assert_eq!(item(&c, 0, name).verdict, Verdict::Match, "{name}");
    }
}

// ---- 머리글·줄의 어긋난 칸 ----

/// 다른 묶음은 모두 일치하고 `name` 묶음만 `bad`칸 어긋남(맞댄 칸 `cells`).
fn only_bundle_off(c: &Compared, name: &str, bad: f64, cells: u64) {
    assert_eq!(mismatched(c), [label(0, name)]);
    let it = item(c, 0, name);
    assert_eq!(it.measured, bad, "{:?}", it.details);
    assert_eq!(it.cells, Some(cells));
}

#[test]
fn duplicate_key_row_is_extra() {
    let mut d = doc(&[0, 1], 0);
    append_row(
        &mut d.book,
        "Summary",
        vec![
            text("p95_ms"),
            Some(XCell::Num(100.0)),
            Some(XCell::Num(150.0)),
            text("▲ +50.0%"),
        ],
    );
    let (c, _) = run(&d);
    only_bundle_off(&c, SUMMARY_VALUES, 1.0, 20);
    assert!(
        item(&c, 0, SUMMARY_VALUES)
            .details
            .iter()
            .any(|t| t == "p95_ms: 같은 줄이 둘")
    );
}

#[test]
fn non_text_key_cell_is_extra() {
    let mut d = doc(&[0, 1], 0);
    append_row(
        &mut d.book,
        "Summary",
        vec![Some(XCell::Num(7.0)), Some(XCell::Num(1.0))],
    );
    let (c, _) = run(&d);
    only_bundle_off(&c, SUMMARY_VALUES, 1.0, 20);
}

#[test]
fn non_text_header_is_extra() {
    let mut d = doc(&[0, 1], 0);
    let s = sheet_mut(&mut d.book, "Summary");
    let next = s.cells.keys().map(|(_, c)| *c + 1).max().unwrap_or(0);
    s.cells.insert((0, next), XCell::Num(3.0));
    let (c, _) = run(&d);
    only_bundle_off(&c, SUMMARY_VALUES, 1.0, 20);
    assert!(
        item(&c, 0, SUMMARY_VALUES)
            .details
            .iter()
            .any(|t| t == "머리글 3: 글자가 아닌 칸"),
        "{:?}",
        item(&c, 0, SUMMARY_VALUES).details
    );
}

#[test]
fn number_key_does_not_match_text_step_id() {
    let mut d = doc(&[0, 1], 0);
    for r in &mut d.reports {
        r["steps"][0]["step_id"] = json!("7");
    }
    let stats = sheet_mut(&mut d.book, "Step stats");
    for ((_, c), cell) in stats.cells.iter_mut() {
        if *c == 0 && *cell == XCell::Text("a".to_string()) {
            *cell = XCell::Text("7".to_string());
        }
    }
    let steps = sheet_mut(&mut d.book, "Steps");
    let r = row_of(steps, &["a"]);
    steps.cells.insert((r, 0), XCell::Num(7.0));
    let (c, _) = run(&d);
    assert_eq!(
        mismatched(&c),
        [label(0, STEPS_VALUES), label(0, STEPS_CHANGES)]
    );
    let values = item(&c, 0, STEPS_VALUES);
    assert_eq!(values.verdict, Verdict::Mismatch);
    assert_eq!(values.measured, 3.0, "{:?}", values.details);
    let changes = item(&c, 0, STEPS_CHANGES);
    assert_eq!(changes.verdict, Verdict::Mismatch);
    assert_eq!(changes.measured, 1.0, "{:?}", changes.details);
}

#[test]
fn cells_beyond_header_width_are_extra() {
    let mut d = doc(&[0, 1], 0);
    let s = sheet_mut(&mut d.book, "Summary");
    let width = s.cells.keys().map(|(_, c)| *c + 1).max().unwrap_or(0);
    let r = row_of(s, &["p95_ms"]);
    s.cells.insert((r, width + 2), XCell::Num(5.0));
    let (c, _) = run(&d);
    only_bundle_off(&c, SUMMARY_VALUES, 1.0, 20);
    assert!(
        item(&c, 0, SUMMARY_VALUES)
            .details
            .iter()
            .any(|t| t == "p95_ms: 남는 칸")
    );
}

// ---- 시트 구성 · 준비 · run 목록 ----

const SHEETS: &str = "시트 구성";
const INSIGHTS: &str = "진단 시트";
const SETUP_VALUES: &str = "준비 스텝 시트의 run별 값";
const SETUP_CHANGES: &str = "준비 스텝 시트의 변화 글자";
const RUNS: &str = "run 목록 시트";
const ALL_IDS: [&str; 3] = [ID1, ID2, ID3];

fn run_keep(d: &Doc) -> (Compared, Seen) {
    compare_compare_xlsx(&d.book, &d.reports, &d.ids, d.base, true)
}

fn nm(v: f64) -> Option<XCell> {
    Some(XCell::Num(v))
}

fn labels(c: &Compared) -> Vec<&str> {
    c.items.iter().map(|i| i.label.as_str()).collect()
}

fn check<'a>(c: &'a Compared, bundle: &str, row: &str, column: &str) -> &'a CellCheck {
    c.checks
        .iter()
        .find(|k| k.bundle == bundle && k.row == row && k.column == column)
        .unwrap_or_else(|| panic!("맞댄 칸이 없음: {bundle} · {row} · {column}"))
}

/// 준비 픽스처: run 셋(기준 0). 리포트 1·2에 `setup`, 리포트 3에는 없음. 리포트 1에
/// `basis.selected = steady`·`run.label = "첫 run"`. `Setup` 시트와 `Runs`의 `basis`·`label` 칸은
/// 손으로 적는다 — `s p95_ms`: run 1은 70,000을 60,000에서 자른 값, 변화는 기준 쪽만 잘려 `▼ —`.
fn setup_doc() -> Doc {
    let mut d = doc(&[0, 1, 2], 0);
    d.reports[0]["setup"] = json!({
        "ok": 8, "failed": 2,
        "steps": [{ "step_id": "s", "p95_ms": 70000, "errors": 1 }],
    });
    d.reports[1]["setup"] = json!({
        "ok": 4, "failed": 1,
        "steps": [{ "step_id": "s", "p95_ms": 20, "errors": 0 }],
    });
    d.reports[0]["basis"] = json!({ "selected": "steady" });
    d.reports[0]["run"]["label"] = json!("첫 run");
    let setup = vec![
        head(&["metric"], &d.ids, 0, true),
        vec![
            text("setup_ok"),
            nm(8.0),
            nm(4.0),
            None,
            text("▼ -50.0%"),
            None,
        ],
        vec![
            text("setup_failed"),
            nm(2.0),
            nm(1.0),
            None,
            text("▼ -50.0%"),
            None,
        ],
        vec![
            text("s p95_ms"),
            nm(60000.0),
            nm(20.0),
            None,
            text("▼ —"),
            None,
        ],
        vec![
            text("s error_count"),
            nm(1.0),
            nm(0.0),
            None,
            text("▼ -100.0%"),
            None,
        ],
    ];
    d.book
        .sheets
        .insert("Setup".to_string(), XSheet::from_rows(setup));
    d.book.names.push("Setup".to_string());
    add_header(&mut d.book, "Runs", "basis");
    for (id, basis) in [(ID1, "steady"), (ID2, "whole"), (ID3, "whole")] {
        set(&mut d.book, "Runs", &[id], "basis", text(basis));
    }
    set(&mut d.book, "Runs", &[ID1], "label", text("첫 run"));
    d
}

#[test]
fn matching_book_all_match() {
    let (c, _) = run(&doc(&[0, 1], 0));
    let names = [
        SHEETS,
        SUMMARY_VALUES,
        SUMMARY_CHANGES,
        STEPS_VALUES,
        STEPS_CHANGES,
        STATS_VALUES,
        STATS_CHANGES,
        RUNS,
    ];
    let want: Vec<String> = names.iter().map(|n| label(0, n)).collect();
    assert_eq!(labels(&c), want);
    for (name, n) in names.iter().zip([6, 20, 10, 4, 2, 24, 12, 16]) {
        let it = item(&c, 0, name);
        assert_eq!(it.verdict, Verdict::Match, "{name}: {:?}", it.details);
        assert_eq!(it.cells, Some(n), "{name}");
    }
}

#[test]
fn runs_row_missing() {
    let mut d = doc(&[0, 1], 0);
    remove_row(&mut d.book, "Runs", &[ID2]);
    let (c, _) = run_keep(&d);
    only_bundle_off(&c, RUNS, 8.0, 16);
    for column in ["started_at", "ended_at"] {
        let k = check(&c, RUNS, "run 2", column);
        assert!(!k.same);
        assert_eq!(k.want, "", "{column}");
    }
}

#[test]
fn runs_times_are_never_printed() {
    let mut d = doc(&[0, 1], 0);
    set(
        &mut d.book,
        "Runs",
        &[ID1],
        "started_at",
        nm(1_700_000_000_123.0),
    );
    set(
        &mut d.book,
        "Runs",
        &[ID2],
        "count",
        nm(1_700_000_000_000.0),
    );
    set(&mut d.book, "Runs", &[ID2], "status", nm(1_700_000_000.0));
    let (c, _) = run_keep(&d);
    only_bundle_off(&c, RUNS, 3.0, 16);
    for it in &c.items {
        for t in &it.details {
            assert!(!t.contains("1700000000"), "{t}");
        }
    }
    for k in &c.checks {
        for t in [&k.row, &k.got, &k.want] {
            assert!(!t.contains("1700000000"), "{t}");
        }
    }
    let it = item(&c, 0, RUNS);
    assert!(
        it.details
            .iter()
            .any(|t| t == "run 1 · started_at: 리포트 값과의 차이 123ms"),
        "{:?}",
        it.details
    );
}

#[test]
fn created_at_alone_hides_a_time() {
    let mut d = doc(&[0, 1], 0);
    d.reports[0]["run"]["created_at"] = json!(1_650_000_000_000_u64);
    set(
        &mut d.book,
        "Runs",
        &[ID2],
        "count",
        nm(1_650_000_000_000.0),
    );
    let (c, _) = run_keep(&d);
    assert_eq!(item(&c, 0, RUNS).verdict, Verdict::Mismatch);
    for it in &c.items {
        for t in &it.details {
            assert!(!t.contains("1650000000"), "{t}");
        }
    }
    for k in &c.checks {
        for t in [&k.row, &k.got, &k.want] {
            assert!(!t.contains("1650000000"), "{t}");
        }
    }
}

#[test]
fn label_blank_when_absent() {
    let mut d = doc(&[0, 1], 0);
    set(&mut d.book, "Runs", &[ID1], "label", text(""));
    let (c, _) = run(&d);
    only_bundle_off(&c, RUNS, 1.0, 16);
    let (c, _) = run(&setup_doc());
    assert_eq!(item(&c, 0, RUNS).verdict, Verdict::Match);
    let mut d = setup_doc();
    set(&mut d.book, "Runs", &[ID1], "label", None);
    let (c, _) = run(&d);
    assert_eq!(item(&c, 0, RUNS).verdict, Verdict::Mismatch);
}

#[test]
fn setup_sheet_matches() {
    let (c, seen) = run_keep(&setup_doc());
    let names = [
        SHEETS,
        SUMMARY_VALUES,
        SUMMARY_CHANGES,
        STEPS_VALUES,
        STEPS_CHANGES,
        STATS_VALUES,
        STATS_CHANGES,
        SETUP_VALUES,
        SETUP_CHANGES,
        RUNS,
    ];
    let want: Vec<String> = names.iter().map(|n| label(0, n)).collect();
    assert_eq!(labels(&c), want);
    assert!(all_match(&c), "{:?}", mismatched(&c));
    for (name, n) in [(SETUP_VALUES, 12), (SETUP_CHANGES, 8), (RUNS, 27)] {
        assert_eq!(item(&c, 0, name).cells, Some(n), "{name}");
    }
    let k = check(&c, SETUP_VALUES, "s p95_ms", "run 1");
    assert_eq!((k.got.as_str(), k.same), ("60000", true));
    let k = check(&c, SETUP_VALUES, "s p95_ms", "run 2");
    assert_eq!((k.got.as_str(), k.same), ("20", true));
    let k = check(&c, SETUP_VALUES, "s p95_ms", "run 3");
    assert_eq!((k.got.as_str(), k.want.as_str()), ("빈 칸", "빈 칸"));
    let k = check(&c, SETUP_CHANGES, "s p95_ms", "Δ% run 2");
    assert_eq!((k.got.as_str(), k.same), ("\"▼ —\"", true));
    let k = check(&c, SETUP_CHANGES, "s p95_ms", "Δ% run 3");
    assert_eq!((k.got.as_str(), k.want.as_str()), ("빈 칸", "빈 칸"));
    assert!(seen.setup_sheet);
}

#[test]
fn setup_sheet_missing() {
    let mut d = setup_doc();
    d.book.sheets.remove("Setup");
    d.book.names.retain(|n| n != "Setup");
    let (c, seen) = run(&d);
    assert_eq!(
        mismatched(&c),
        [
            label(0, SHEETS),
            label(0, SETUP_VALUES),
            label(0, SETUP_CHANGES)
        ]
    );
    assert_eq!(item(&c, 0, SHEETS).measured, 1.0);
    for (name, n) in [(SETUP_VALUES, 12.0), (SETUP_CHANGES, 8.0)] {
        let it = item(&c, 0, name);
        assert_eq!(it.measured, n, "{name}");
        assert!(
            it.details.iter().any(|t| t == "Setup 시트: 파일에 없음"),
            "{name}: {:?}",
            it.details
        );
    }
    assert!(!seen.setup_sheet);
}

#[test]
fn unknown_sheet() {
    let mut d = doc(&[0, 1], 0);
    d.book.names.push("Extra".to_string());
    let (c, _) = run(&d);
    only_bundle_off(&c, SHEETS, 1.0, 6);
    assert!(
        item(&c, 0, SHEETS)
            .details
            .iter()
            .any(|t| t == "Extra: 모르는 시트")
    );
}

#[test]
fn insights_sheet_name_without_cells() {
    let mut d = doc(&[0, 1], 0);
    d.reports[1]["insights"] = json!([{}]);
    let (c, _) = run(&d);
    // 시트 구성은 이름이 없는 `Insights` 1칸이 어긋나고,
    // 진단 시트 묶음은 시트가 없어 기다린 칸 44개(머리글 22 + run 2의 진단 하나 22)가 모두 어긋난다.
    assert_eq!(mismatched(&c), [label(0, SHEETS), label(0, INSIGHTS)]);
    assert_eq!(item(&c, 0, SHEETS).measured, 1.0);
    assert_eq!(item(&c, 0, INSIGHTS).measured, 44.0);
    assert_eq!(item(&c, 0, INSIGHTS).cells, Some(44));
    // 이름만 있고 칸이 없는 시트도 시트 구성은 맞고, 진단 시트 묶음은 44칸 그대로 어긋난다.
    d.book.names.push("Insights".to_string());
    let (c, _) = run(&d);
    only_bundle_off(&c, INSIGHTS, 44.0, 44);
}

#[test]
fn empty_book_is_all_mismatch() {
    let d = doc(&[0, 1], 0);
    let (c, _) = compare_compare_xlsx(&XBook::default(), &d.reports, &d.ids, 0, true);
    assert_eq!(c.items.len(), 8);
    for it in &c.items {
        assert_eq!(it.verdict, Verdict::Mismatch, "{}", it.label);
    }
}

#[test]
fn notes_and_checks_have_no_run_id() {
    let mut d = doc(&[0, 1, 2], 0);
    set(
        &mut d.book,
        "Summary",
        &["p95_ms"],
        ID2,
        Some(XCell::Num(150.001)),
    );
    append_row(&mut d.book, "Runs", vec![text("RUNID-ZZZ")]);
    let (c, _) = run_keep(&d);
    assert_eq!(mismatched(&c), [label(0, SUMMARY_VALUES), label(0, RUNS)]);
    let mut texts: Vec<&str> = Vec::new();
    for it in &c.items {
        texts.extend(it.details.iter().map(String::as_str));
    }
    for k in &c.checks {
        assert_eq!(k.file, "비교 XLSX(기준 run 1)");
        texts.extend([
            k.row.as_str(),
            k.column.as_str(),
            k.got.as_str(),
            k.want.as_str(),
        ]);
    }
    for t in &texts {
        for id in ALL_IDS {
            assert!(!t.contains(id), "{t}");
        }
    }
    assert!(texts.iter().any(|t| t.contains("run 2")));
}

/// 덧말·맞댄 칸의 모든 글자에 run id가 대소문자 어느 꼴로도 없다.
fn assert_no_id_any_case(c: &Compared) {
    let mut texts: Vec<&str> = Vec::new();
    for it in &c.items {
        texts.extend(it.details.iter().map(String::as_str));
    }
    for k in &c.checks {
        texts.extend([
            k.row.as_str(),
            k.column.as_str(),
            k.got.as_str(),
            k.want.as_str(),
        ]);
    }
    for t in &texts {
        let upper = t.to_ascii_uppercase();
        for id in ALL_IDS {
            assert!(!upper.contains(id), "{t}");
        }
    }
}

#[test]
fn raw_file_text_is_compared_not_masked_text() {
    let mut d = doc(&[0, 1], 0);
    d.reports[0]["latency_basis"]["selected"] = json!("run 1");
    set(&mut d.book, "Runs", &[ID1], "latency_basis", text(ID1));
    let (c, _) = run_keep(&d);
    only_bundle_off(&c, RUNS, 1.0, 16);
    let k = check(&c, RUNS, "run 1", "latency_basis");
    assert!(!k.same);
    assert_eq!(
        (k.got.as_str(), k.want.as_str()),
        ("\"run 1\"", "\"run 1\"")
    );
    assert_no_id_any_case(&c);
}

#[test]
fn body_cell_under_headerless_column_is_extra() {
    let mut d = doc(&[0, 1], 0);
    let s = sheet_mut(&mut d.book, "Runs");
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
    let r = row_of(s, &[ID1]);
    s.cells.insert((r, 5), XCell::Num(7.0));
    let (c, _) = run_keep(&d);
    only_bundle_off(&c, RUNS, 1.0, 16);
    assert_eq!(item(&c, 0, RUNS).details, ["run 1: 남는 칸"]);
}

#[test]
fn every_headerless_body_cell_counts() {
    let mut d = doc(&[0, 1], 0);
    let s = sheet_mut(&mut d.book, "Summary");
    let width = s.cells.keys().map(|(_, c)| *c + 1).max().unwrap_or(0);
    let r = row_of(s, &["p95_ms"]);
    s.cells.insert((r, width), XCell::Num(1.0));
    s.cells.insert((r, width + 3), XCell::Num(2.0));
    s.cells.insert((0, width + 3), XCell::Bool(true));
    let (c, _) = run(&d);
    only_bundle_off(&c, SUMMARY_VALUES, 3.0, 20);
}

#[test]
fn lower_case_run_id_is_masked_but_mismatch() {
    let mut d = doc(&[0, 1], 0);
    let lower = ID1.to_ascii_lowercase();
    set(&mut d.book, "Runs", &[ID1], "run_id", text(&lower));
    let delta = format!("Δ% {ID2}");
    let lower_delta = format!("Δ% {}", ID2.to_ascii_lowercase());
    rename_header(&mut d.book, "Summary", &delta, &lower_delta);
    let (c, _) = run_keep(&d);
    assert_eq!(
        mismatched(&c),
        [
            label(0, SUMMARY_VALUES),
            label(0, SUMMARY_CHANGES),
            label(0, RUNS)
        ]
    );
    let details = |name: &str| item(&c, 0, name).details.clone();
    assert!(
        details(SUMMARY_VALUES).contains(&"머리글 Δ% run 2: 리포트에 없는 칸".to_string()),
        "{:?}",
        details(SUMMARY_VALUES)
    );
    assert!(
        details(RUNS).contains(&"run 1: 리포트에 없는 줄".to_string()),
        "{:?}",
        details(RUNS)
    );
    assert!(c.checks.iter().any(|k| k.row == "Δ% run 2"));
    assert_no_id_any_case(&c);
}

#[test]
fn report_without_summary_runs_count() {
    let mut d = doc(&[0, 1], 0);
    d.reports[1].as_object_mut().unwrap().remove("summary");
    let (c, _) = run_keep(&d);
    let it = item(&c, 0, RUNS);
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.cells, Some(16));
    assert!(!check(&c, RUNS, "run 2", "count").same);
}

#[test]
fn long_setup_step_id_is_one_line() {
    let mut d = setup_doc();
    d.reports[0]["setup"]["steps"][0]["step_id"] = json!("s".repeat(257));
    let (c, _) = run(&d);
    assert_eq!(
        mismatched(&c),
        [label(0, SETUP_VALUES), label(0, SETUP_CHANGES)]
    );
    for name in [SETUP_VALUES, SETUP_CHANGES] {
        let it = item(&c, 0, name);
        assert_eq!(it.cells, Some(0), "{name}");
        assert_eq!(
            it.note.as_deref(),
            Some("리포트의 스텝 id가 너무 김"),
            "{name}"
        );
    }
}

#[test]
fn bad_run_shape_is_one_line() {
    let d = doc(&[0, 1], 0);
    let (c, _) = compare_compare_xlsx(&d.book, &d.reports[..1], &d.ids, 0, false);
    assert_eq!(c.items.len(), 1);
    assert_eq!(
        c.items[0].label,
        "비교 XLSX(기준 run 1) · run 구성이 맞지 않음"
    );
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
}
