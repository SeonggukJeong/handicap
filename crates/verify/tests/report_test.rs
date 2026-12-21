use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use handicap_verify::cases::{STEP_ID, Suite, suite as suite_specs};
use handicap_verify::compare::{
    CaseOutcome, Item, NO_WINDOWS_NOTE, Reference, Source, Unit, Verdict, compare_case,
    second_row_has_numbers,
};
use handicap_verify::driver::{CaseResult, SuiteResult};
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::report::{
    all_pass, fmt_diff, fmt_diff_in_row, fmt_value, raw_json, render_html, requests_csv,
    stall_line, summary_line,
};
use handicap_verify::tolerance::{Tolerances, default_edge_margin_ms};
use handicap_verify::wake::{Numbered, StallSecond, Stalls, WakeDelay, busy_p999_us};
use serde_json::{Value, json};

#[allow(clippy::too_many_arguments)]
fn item(
    label: &str,
    unit: Unit,
    truth: f64,
    measured: f64,
    lower: Option<f64>,
    upper: Option<f64>,
    verdict: Verdict,
    note: Option<&str>,
) -> Item {
    Item {
        label: label.to_string(),
        unit,
        truth,
        measured,
        lower,
        upper,
        verdict,
        note: note.map(str::to_string),
        reference: Reference::TruthServer,
        measured_by: Source::Handicap,
        section: None,
        band: None,
        cells: None,
        details: Vec::new(),
    }
}

fn count(label: &str, truth: f64, measured: f64) -> Item {
    let verdict = if truth == measured {
        Verdict::Match
    } else {
        Verdict::Mismatch
    };
    item(
        label,
        Unit::Count,
        truth,
        measured,
        Some(0.0),
        Some(0.0),
        verdict,
        None,
    )
}

fn case(id: &'static str, title: &'static str, outcome: CaseOutcome) -> CaseResult {
    CaseResult {
        id,
        title,
        condition: "20ms 고정 · VU 20 · 30초".to_string(),
        run_id: None,
        new_conn_requests: 20,
        endings: [29_412, 0, 0, 0],
        outcome,
        log: None,
        reports: BTreeMap::new(),
        export_checks: Vec::new(),
        step_new_conn: Vec::new(),
        tag_summary: None,
        has_setup: false,
        wake: None,
        stalls: None,
        fanout: false,
        redirect: false,
        seconds: None,
        steady: None,
        over60: false,
        compare: false,
        run_ids: Vec::new(),
        tools: None,
    }
}

fn suite(cases: Vec<CaseResult>) -> SuiteResult {
    SuiteResult {
        version: "0.19.0".to_string(),
        started_utc: "2026-12-02 14:20:00 UTC".to_string(),
        os: "macos",
        cores: 8,
        elapsed_secs: 372,
        tolerances_measured_here: true,
        suite: Suite::Full,
        edge_margin_ms: default_edge_margin_ms(Suite::Full),
        edge_margin_default: true,
        only: None,
        cases,
        tools: Vec::new(),
    }
}

fn simple() -> SuiteResult {
    suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 29_412.0, 29_412.0)]),
    )])
}

/// `<td>label</td>`로 시작하는 줄 하나.
fn row<'a>(html: &'a str, label: &str) -> &'a str {
    let key = format!("<td>{label}</td>");
    let at = html
        .find(&key)
        .unwrap_or_else(|| panic!("{label} 줄이 없음"));
    let start = html[..at].rfind("<tr").unwrap();
    let end = at + html[at..].find("</tr>").unwrap();
    &html[start..end]
}

fn gauge_case(diff_measured: f64, upper: Option<f64>, verdict: Verdict) -> String {
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![item(
            "평균",
            Unit::Micros,
            1_000.0,
            diff_measured,
            Some(-2_000.0),
            upper,
            verdict,
            upper
                .is_none()
                .then_some("위쪽은 판정하지 않음(새 연결 요청 포함)"),
        )]),
    )]);
    render_html(&r)
}

#[test]
fn format_values() {
    assert_eq!(fmt_value(1_234_567.0, Unit::Count), "1,234,567");
    assert_eq!(fmt_value(86.0, Unit::Micros), "86µs");
    assert_eq!(fmt_value(20_118.0, Unit::Micros), "20.118ms");
    assert_eq!(fmt_value(59_950_000.0, Unit::Micros), "59,950.000ms");
    assert_eq!(fmt_value(300.2, Unit::Millis), "300.2ms");
    assert_eq!(fmt_value(199.87, Unit::PerSec), "199.87/초");
    assert_eq!(fmt_diff(279.0, Unit::Micros), "+0.279ms");
    assert_eq!(fmt_diff(-3.0, Unit::Count), "−3");
    assert_eq!(fmt_diff(0.0, Unit::Count), "0");
    assert_eq!(fmt_diff(0.0, Unit::Micros), "0");
    assert_eq!(fmt_diff(86.0, Unit::Micros), "+0.086ms");
}

#[test]
fn nan_renders_as_missing_value() {
    assert_eq!(fmt_value(f64::NAN, Unit::Count), "값 없음");
    assert_eq!(fmt_diff(f64::NAN, Unit::Micros), "값 없음");
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![item(
            "평균",
            Unit::Micros,
            1_000.0,
            f64::NAN,
            Some(-2_000.0),
            Some(2_000.0),
            Verdict::Mismatch,
            None,
        )]),
    )]);
    let html = render_html(&r);
    assert!(!html.contains("NaN"));
    let line = row(&html, "평균");
    assert!(line.contains("값 없음"));
    assert!(!line.contains("gauge"), "{line}");
    let raw = raw_json(&r);
    assert!(raw["cases"][0]["items"][0]["measured"].is_null());
    assert!(!raw.to_string().contains("NaN"));
}

#[test]
fn html_has_all_sections() {
    let html = render_html(&simple());
    let pos: Vec<usize> = [
        "<h3>시험별 요약</h3>",
        "<h3>시험별 상세</h3>",
        "<h3>측정 정의</h3>",
        "<h3>결과 해석의 범위와 한계</h3>",
    ]
    .iter()
    .map(|h| html.find(h).unwrap_or_else(|| panic!("{h} 없음")))
    .collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
    assert!(html.contains("Handicap 측정 검증 결과 보고서"));
    assert!(html.contains(
        "Handicap 0.19.0 · 전체 판 · 2026-12-02 14:20:00 UTC · macos · 논리 코어 8 · 소요 6분 12초"
    ));
    let mut short = simple();
    short.suite = Suite::Short;
    assert!(render_html(&short).contains("Handicap 0.19.0 · 짧은 판 · "));
}

/// 「결과 해석의 범위와 한계」의 첫 줄.
fn first_limit(html: &str) -> &str {
    let at = html.find("<ul class=\"plain\">").expect("한계 목록");
    let start = at + html[at..].find("<li>").unwrap() + 4;
    &html[start..start + html[start..].find("</li>").unwrap()]
}

const FULL_CONFIRMED: &str = "이 결과로 확인된 것: 위 조건에서 Handicap이 요청 수·오류 수·상태 코드별 수를 빠짐없이 세고, 응답 시간을 두 기준(응답 헤더까지, 본문을 다 받을 때까지) 모두 허용 폭 이내로 잰다.";

#[test]
fn confirmed_sentence_full_suite_all_match() {
    let html = render_html(&simple());
    assert_eq!(first_limit(&html), FULL_CONFIRMED);
}

#[test]
fn confirmed_sentence_short_suite_all_match() {
    let mut r = simple();
    r.suite = Suite::Short;
    let html = render_html(&r);
    assert_eq!(
        first_limit(&html),
        "이 결과로 확인된 것(짧은 판): 위 조건에서 Handicap이 요청 수·오류 수·상태 코드별 수를 빠짐없이 세고, 두 기준(응답 헤더까지, 본문을 다 받을 때까지)의 응답 시간 차이가 모든 칸에서 아래쪽 한계 이상이다. 응답 시간의 위쪽 한계는 p50 칸에만 두었으며(새 연결 요청이 몰린 칸과 위쪽을 판정하지 않는 시험은 제외), 위쪽을 판정한 칸은 모두 허용 폭 이내이다. 응답 시간 허용 폭의 근거는 저장소의 docs/dev/measurement-verification.md에 있는 실측이다."
    );
    assert!(!html.contains(FULL_CONFIRMED));
}

#[test]
fn no_confirmed_sentence_when_anything_fails() {
    for suite_kind in [Suite::Full, Suite::Short] {
        let mut r = suite(vec![
            case(
                "errors",
                "오류 응답 혼합",
                CaseOutcome::Compared(vec![
                    count("요청 수", 10.0, 10.0),
                    count("오류 수", 10.0, 9.0),
                ]),
            ),
            case(
                "timeout",
                "응답 없음",
                CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
            ),
        ]);
        r.suite = suite_kind;
        let html = render_html(&r);
        assert_eq!(
            first_limit(&html),
            "이 결과로는 확인되지 않은 것: 불일치 「오류 응답 혼합 · 오류 수」, 실행 실패 「응답 없음」. 그 밖의 항목 1개는 일치하였다."
        );
        assert!(!html.contains("빠짐없이 세고"), "{suite_kind:?}");
        assert!(!html.contains("이 결과로 확인된 것"), "{suite_kind:?}");
    }

    let only_failed = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
    )]);
    assert_eq!(
        first_limit(&render_html(&only_failed)),
        "이 결과로는 확인되지 않은 것: 실행 실패 「고정 지연」. 일치한 항목은 없다."
    );
}

#[test]
fn definitions_cover_both_bases() {
    let html = render_html(&simple());
    for dt in [
        "<dt>정답 서버의 응답 시간</dt>",
        "<dt>Handicap의 응답 시간</dt>",
        "<dt>두 기준 맞대기</dt>",
    ] {
        assert!(html.contains(dt), "{dt}");
    }
    assert!(html.contains("본문 마지막 조각을 내보내기 직전 시각까지"));
    assert!(html.contains("응답 본문을 다 받은 시각까지"));
    assert!(html.contains("「본문까지 스텝 통계 = 요약 통계」"));
    assert!(!html.contains("본문을 받는 시간은 포함하지 않는다"));
    assert!(!html.contains("본문을 다 받을 때까지의 시간 집계"));
}

#[test]
fn difference_definition_says_usually_larger() {
    let html = render_html(&simple());
    assert!(html.contains("Handicap 값이 보통 조금 크다"));
    assert!(!html.contains("항상 조금 크다"));
}

#[test]
fn html_is_self_contained() {
    let html = render_html(&simple());
    for banned in ["http://", "https://", "<script", "<link", "@import", "url("] {
        assert!(!html.contains(banned), "{banned}");
    }
}

#[test]
fn html_has_no_details() {
    assert!(!render_html(&simple()).contains("<details"));
}

#[test]
fn html_mismatch_is_named() {
    let mut items: Vec<Item> = (0..41)
        .map(|i| count(&format!("항목 {i}"), 5.0, 5.0))
        .collect();
    items.push(count("오류 수", 2_134.0, 2_131.0));
    let r = suite(vec![case(
        "errors",
        "오류 응답 혼합",
        CaseOutcome::Compared(items),
    )]);
    let html = render_html(&r);
    assert!(html.contains("41 / 42 항목 일치"));
    assert!(html.contains("불일치 1건"));
    assert!(html.contains("오류 응답 혼합 · 오류 수"));
    let line = row(&html, "오류 수");
    assert!(line.contains("class=\"fail\""));
    assert!(line.contains("−3"));
}

#[test]
fn html_exec_failure_row() {
    let r = suite(vec![
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![count("요청 수", 1.0, 1.0)]),
        ),
        case(
            "timeout",
            "타임아웃",
            CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
        ),
    ]);
    let html = render_html(&r);
    assert!(html.contains("run이 failed로 끝남"));
    assert!(html.contains("실행 실패"));
    assert!(html.contains("실행 실패 1건"));
    assert!(html.contains("1 / 1 항목 일치 · 실행 실패 1건"));
    assert!(
        verdict_box_tag(&html).contains("bad"),
        "{}",
        verdict_box_tag(&html)
    );
}

/// 종합 상자 여는 태그 하나.
fn verdict_box_tag(html: &str) -> &str {
    let at = html.find("<div class=\"verdict").expect("종합 상자");
    &html[at..at + html[at..].find('>').unwrap()]
}

#[test]
fn verdict_box_is_bad_on_mismatch() {
    let r = suite(vec![case(
        "errors",
        "오류 응답 혼합",
        CaseOutcome::Compared(vec![count("오류 수", 10.0, 9.0)]),
    )]);
    let html = render_html(&r);
    assert!(
        verdict_box_tag(&html).contains("verdict bad"),
        "{}",
        verdict_box_tag(&html)
    );
    assert!(html.contains("0 / 1 항목 일치"));
    assert!(!html.contains("실행 실패 0건"));
}

#[test]
fn verdict_box_is_ok_when_all_match() {
    let html = render_html(&simple());
    let tag = verdict_box_tag(&html);
    assert!(!tag.contains("bad"), "{tag}");
    assert!(html.contains("1 / 1 항목 일치</div>"));
}

#[test]
fn sub_millisecond_rows_use_microseconds() {
    assert_eq!(fmt_diff_in_row(314.0, Unit::Micros, 86.0, 400.0), "+314µs");
    assert_eq!(fmt_diff_in_row(-21.0, Unit::Micros, 86.0, 65.0), "−21µs");
    assert_eq!(fmt_diff_in_row(0.0, Unit::Micros, 86.0, 86.0), "0");
    assert_eq!(
        fmt_diff_in_row(279.0, Unit::Micros, 20_000.0, 20_279.0),
        "+0.279ms"
    );
    assert_eq!(
        fmt_diff_in_row(314.0, Unit::Micros, 986.0, 1_300.0),
        "+0.314ms"
    );
    let r = suite(vec![case(
        "submilli",
        "1ms 미만 응답",
        CaseOutcome::Compared(vec![item(
            "평균",
            Unit::Micros,
            86.0,
            400.0,
            Some(-1.0),
            Some(300.0),
            Verdict::Mismatch,
            None,
        )]),
    )]);
    let html = render_html(&r);
    let line = row(&html, "평균");
    assert!(line.contains("<td>86µs</td>"), "{line}");
    assert!(line.contains("+314µs"), "{line}");
    assert!(line.contains("+300µs"), "{line}");
    assert!(!line.contains("0.314ms"), "{line}");
    let summary = row(&html, "1. 1ms 미만 응답");
    assert!(summary.contains("+314µs"), "{summary}");
}

#[test]
fn ms_rows_keep_milliseconds() {
    let html = gauge_case(1_500.0, Some(1_000.0), Verdict::Match);
    let line = row(&html, "평균");
    assert!(line.contains("+0.500ms"), "{line}");
    assert!(line.contains("+1.000ms"), "{line}");
}

#[test]
fn millis_differences_use_three_decimals() {
    assert_eq!(fmt_diff(0.031, Unit::Millis), "+0.031ms");
    assert_eq!(fmt_diff(6.0, Unit::Millis), "+6.000ms");
    assert_eq!(fmt_value(300.2, Unit::Millis), "300.2ms");
    let r = suite(vec![case(
        "slow_body",
        "큰 본문 지연 전송",
        CaseOutcome::Compared(vec![item(
            "본문 p50",
            Unit::Millis,
            300.2,
            300.231,
            Some(-6.0),
            Some(6.0),
            Verdict::Match,
            None,
        )]),
    )]);
    let html = render_html(&r);
    let line = row(&html, "본문 p50");
    assert!(line.contains("<td>300.2ms</td>"), "{line}");
    assert!(line.contains("+0.031ms"), "{line}");
    assert!(line.contains("+6.000ms"), "{line}");
    assert!(!line.contains("+0.0ms"), "{line}");
}

#[test]
fn count_diff_summary_states() {
    let none = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 5.0, 5.0), count("오류 수", 1.0, 1.0)]),
    )]);
    assert!(row(&render_html(&none), "1. 고정 지연").contains("<td>0</td>"));
    let one = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 5.0, 5.0), count("오류 수", 3.0, 1.0)]),
    )]);
    assert!(row(&render_html(&one), "1. 고정 지연").contains("<td class=\"bad nw\">−2</td>"));
    let two = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 5.0, 4.0), count("오류 수", 3.0, 1.0)]),
    )]);
    let line = row(&render_html(&two), "1. 고정 지연").to_string();
    assert!(
        line.contains("<td class=\"bad nw\">2개 항목</td>"),
        "{line}"
    );
}

#[test]
fn infinity_renders_as_missing_value() {
    assert_eq!(fmt_value(f64::INFINITY, Unit::Micros), "값 없음");
    assert_eq!(fmt_value(f64::NEG_INFINITY, Unit::Count), "값 없음");
    assert_eq!(fmt_diff(f64::INFINITY, Unit::Micros), "값 없음");
    assert_eq!(
        fmt_diff_in_row(f64::INFINITY, Unit::Micros, 1.0, f64::INFINITY),
        "값 없음"
    );
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![item(
            "평균",
            Unit::Micros,
            1_000.0,
            f64::INFINITY,
            Some(-2_000.0),
            Some(2_000.0),
            Verdict::Mismatch,
            None,
        )]),
    )]);
    let html = render_html(&r);
    let line = row(&html, "평균");
    assert!(!line.contains("inf"), "{line}");
    assert!(line.contains("값 없음"), "{line}");
    assert!(!line.contains("gauge"), "{line}");
}

#[test]
fn print_css_keeps_chips_and_tags_small() {
    let html = render_html(&simple());
    assert!(html.contains(".chip { display:inline-block; white-space:nowrap;"));
    assert!(html.contains("td.v { white-space:nowrap; }"));
    assert!(html.contains("td .meta { font-size:0.85em; }"));
    let print = &html[html.find("@media print").unwrap()..];
    assert!(!print.contains(".meta {"));
}

#[test]
fn html_unmeasured_os_notice() {
    let mut r = simple();
    assert!(!render_html(&r).contains("근거 실측이 없어"));
    r.tolerances_measured_here = false;
    assert!(
        render_html(&r)
            .contains("이 운영체제에서는 허용 폭의 근거 실측이 없어 macOS에서 잰 값을 썼다")
    );
}

#[test]
fn gauge_width() {
    let html = gauge_case(1_500.0, Some(1_000.0), Verdict::Match);
    let line = row(&html, "평균");
    assert!(line.contains("class=\"gauge\""), "{line}");
    assert!(line.contains("width:50%"), "{line}");

    let html = gauge_case(1_500.0, None, Verdict::Match);
    let line = row(&html, "평균");
    assert!(!line.contains("class=\"gauge"), "{line}");
    assert!(line.contains("위쪽은 판정하지 않음(새 연결 요청 포함)"));

    let html = gauge_case(3_000.0, Some(1_000.0), Verdict::Mismatch);
    let line = row(&html, "평균");
    assert!(line.contains("width:100%"), "{line}");
    assert!(line.contains("class=\"gauge bad\""), "{line}");
    assert!(line.contains("class=\"fail\""), "{line}");

    let html = gauge_case(1_000.0, Some(1_000.0), Verdict::Match);
    assert!(row(&html, "평균").contains("width:0%"));
}

#[test]
fn gauge_uses_the_side_the_difference_lies_on() {
    let html = gauge_case(500.0, Some(1_000.0), Verdict::Match);
    let line = row(&html, "평균");
    assert!(line.contains("width:25%"), "{line}");
    assert!(line.contains("−2.000ms"), "{line}");
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![item(
            "최소",
            Unit::Micros,
            1_000.0,
            500.0,
            Some(-1_000.0),
            None,
            Verdict::Match,
            Some("위쪽은 판정하지 않음(이 판의 판정 대상이 아님)"),
        )]),
    )]);
    let html = render_html(&r);
    let line = row(&html, "최소");
    assert!(line.contains("width:50%"), "{line}");
    assert!(line.contains("−1.000ms"), "{line}");
}

#[test]
fn count_rows_have_zero_bound_and_no_gauge() {
    let html = render_html(&simple());
    let line = row(&html, "요청 수");
    assert!(!line.contains("gauge"));
    assert!(line.contains("<td>0</td>"));
}

fn with_reference(mut i: Item, reference: Reference, measured_by: Source) -> Item {
    i.reference = reference;
    i.measured_by = measured_by;
    i
}

/// 표시는 행 이름이 아니라 항목의 기준값 출처를 따른다.
#[test]
fn identity_rows_tag_the_truth_cell() {
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![
            with_reference(
                count("Handicap 합계 A", 100.0, 100.0),
                Reference::HandicapTotal,
                Source::Handicap,
            ),
            count("상태 코드 합계 = 요청 수", 100.0, 100.0),
            count("요청 수", 100.0, 100.0),
        ]),
    )]);
    let html = render_html(&r);
    assert!(row(&html, "Handicap 합계 A").contains("Handicap 요청 수"));
    assert!(!row(&html, "상태 코드 합계 = 요청 수").contains("Handicap 요청 수"));
    assert!(!row(&html, "요청 수").contains("Handicap 요청 수"));
    assert!(html.contains("Handicap이 낸 값끼리"));
    assert!(html.contains("<dt>기대값과 맞대는 행</dt>"));
    assert!(html.contains("「차이」 칸은 정답 서버가 센 수에서 기대값 0을 뺀 값이다"));
}

fn arrival_rec(base: Instant, i: u64, ending: Ending) -> Record {
    let t_read = base + Duration::from_millis(i * 5);
    let t_head = t_read + Duration::from_micros(10_000);
    Record {
        seq: i,
        first_on_conn: false,
        t_read,
        wall_read_us: 0,
        wall_sent_us: None,
        wall_after_us: None,
        t_head: Some(t_head),
        t_last: Some(t_head),
        status: 200,
        body_bytes: 0,
        ending,
        tags: Tags::default(),
        mark: 0,
    }
}

/// `arrival` 시험의 기록과 리포트를 만들어 실제 `compare_case` 결과로 보고서를 그린다.
fn rendered_arrival(mid_body: bool) -> SuiteResult {
    let spec = suite_specs(Suite::Full)
        .into_iter()
        .find(|s| s.id == "arrival")
        .unwrap();
    let base = Instant::now();
    let mut records: Vec<Record> = (0..201)
        .map(|i| arrival_rec(base, i, Ending::Responded))
        .collect();
    if mid_body {
        records.push(arrival_rec(base, 100, Ending::ClosedDuringBody));
        records.last_mut().unwrap().seq = 201;
    }
    let total = records.len() as u64;
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let stats = json!({
        "min_us": 10_000, "mean_us": 10_000, "p50_us": 10_000, "p90_us": 10_000,
        "p95_us": 10_000, "p99_us": 10_000, "max_us": 10_000, "stdev_us": 0, "capped": false
    });
    let mut side = stats.clone();
    side["count"] = json!(total);
    let report: Value = json!({
        "summary": { "count": total, "errors": 0, "rps": total as f64, "stats": stats },
        "windows": [{ "count": total, "n": total }],
        "status_distribution": { "200": 201 },
        "steps": [{ "download": null }],
        "dropped": 0,
        "sample": { "selected": "all", "default": "all", "split": false },
        "latency_basis": {
            "selected": "body",
            "steps": [{ "step_id": STEP_ID, "header": side, "body": side }]
        }
    });
    let reports = BTreeMap::from([(String::new(), report)]);
    let outcome = compare_case(&spec, &log, &reports, &Tolerances::uniform(2_000, 5, 0.02));
    suite(vec![case("arrival", "초당 도착 수 고정", outcome)])
}

#[test]
fn real_compare_output_renders_reference_tags() {
    let r = rendered_arrival(false);
    let html = render_html(&r);
    for label in ["상태 코드 합계 = 요청 수", "초별 합계 = 요청 수"] {
        assert!(
            row(&html, label).contains("<span class=\"meta\">Handicap 요청 수</span>"),
            "{label}"
        );
    }
    let dropped = row(&html, "보내지 못한 도착");
    assert!(
        dropped.contains("<td>0 <span class=\"meta\">기대값</span></td><td>0</td>"),
        "{dropped}"
    );
    let mid = row(&html, "본문 도중 끊김");
    assert!(
        mid.contains(
            "<td>0 <span class=\"meta\">기대값 0</span></td><td><span class=\"meta\">해당 없음</span></td>"
        ),
        "{mid}"
    );
    assert!(!row(&html, "요청 수").contains("class=\"meta\""));
    let same = row(&html, "본문까지 스텝 통계 = 요약 통계");
    assert!(
        same.contains("<td>0 <span class=\"meta\">기대값</span></td><td>0</td>"),
        "{same}"
    );

    let raw = raw_json(&r);
    let items = raw["cases"][0]["items"].as_array().unwrap();
    let field = |label: &str, key: &str| {
        items
            .iter()
            .find(|i| i["label"] == label)
            .unwrap_or_else(|| panic!("{label} 없음"))[key]
            .clone()
    };
    assert_eq!(field("본문 도중 끊김", "reference"), "expected");
    assert_eq!(field("본문 도중 끊김", "measured_by"), "truth_server");
    assert_eq!(field("보내지 못한 도착", "reference"), "expected");
    assert_eq!(field("보내지 못한 도착", "measured_by"), "handicap");
    assert_eq!(field("초별 합계 = 요청 수", "reference"), "handicap_total");
    assert_eq!(field("요청 수", "reference"), "truth_server");
    assert!(
        items
            .iter()
            .all(|i| i["reference"].is_string() && i["measured_by"].is_string())
    );
}

#[test]
fn mid_body_count_renders_under_truth_server_as_mismatch() {
    let html = render_html(&rendered_arrival(true));
    let mid = row(&html, "본문 도중 끊김");
    assert!(mid.contains("class=\"fail\""), "{mid}");
    assert!(mid.contains("불일치"), "{mid}");
    assert!(
        mid.contains(
            "<td>1 <span class=\"meta\">기대값 0</span></td><td><span class=\"meta\">해당 없음</span></td>"
        ),
        "{mid}"
    );
}

#[test]
fn attach_mode_shows_run_id() {
    let mut r = simple();
    r.cases[0].run_id = Some("01HZZZZZZZZZZZZZZZZZZZZZZZ".to_string());
    let html = render_html(&r);
    assert!(html.contains("01HZZZZZZZZZZZZZZZZZZZZZZZ"));
    let raw = raw_json(&r);
    assert_eq!(raw["cases"][0]["run_id"], "01HZZZZZZZZZZZZZZZZZZZZZZZ");
}

#[test]
fn html_escapes_dynamic_text() {
    let mut r = simple();
    r.cases[0].condition = "<b>\"x\" & y</b>".to_string();
    let html = render_html(&r);
    assert!(!html.contains("<b>\"x\""));
    assert!(html.contains("&lt;b&gt;&quot;x&quot; &amp; y&lt;/b&gt;"));
}

#[test]
fn no_identifying_values() {
    let cwd = std::env::current_dir().unwrap().display().to_string();
    let mut failed = case(
        "timeout",
        "타임아웃",
        CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
    );
    // 리포트 원문에는 시나리오 주소와 경로가 들어 있다. 어느 출력에도 새면 안 된다.
    failed.reports.insert(
        String::new(),
        json!({
            "scenario_yaml": "url: http://127.0.0.1:41234/t/fixed",
            "path": format!("{cwd}/secret/dir"),
        }),
    );
    let mut ok = case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 1.0, 1.0)]),
    );
    ok.reports.insert(
        "passed".to_string(),
        json!({ "scenario_yaml": "http://127.0.0.1:1/t/fixed", "p": "/Users/x/y" }),
    );
    let r = suite(vec![ok, failed]);
    let html = render_html(&r);
    let raw = raw_json(&r).to_string();
    for (name, text) in [("html", &html), ("raw", &raw)] {
        assert!(!text.contains("127.0.0.1"), "{name}");
        assert!(!text.contains(&cwd), "{name}");
        assert!(!text.contains("/Users/"), "{name}");
        assert!(!text.contains("secret/dir"), "{name}");
        // 짧은 사용자 이름(root 등)은 `:root` 같은 일반 글자와 겹치므로 4글자 이상만 본다.
        if let Ok(user) = std::env::var("USER")
            && user.chars().count() >= 4
        {
            assert!(!text.contains(&user), "{name}: {user}");
        }
    }
}

#[test]
fn raw_json_shape() {
    let r = suite(vec![
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![item(
                "최대",
                Unit::Micros,
                21_902.0,
                24_640.0,
                Some(-22.0),
                None,
                Verdict::Match,
                Some("위쪽은 판정하지 않음(새 연결 요청 포함)"),
            )]),
        ),
        case(
            "timeout",
            "타임아웃",
            CaseOutcome::ExecFailed("run이 끝나지 않음".to_string()),
        ),
    ]);
    let v = raw_json(&r);
    let c = &v["cases"][0];
    assert_eq!(c["id"], "fixed");
    assert_eq!(c["condition"], "20ms 고정 · VU 20 · 30초");
    assert_eq!(c["items"][0]["label"], "최대");
    assert_eq!(c["items"][0]["truth"], 21_902.0);
    assert_eq!(c["items"][0]["measured"], 24_640.0);
    assert_eq!(c["items"][0]["lower"], -22.0);
    assert!(c["items"][0]["upper"].is_null());
    assert_eq!(c["items"][0]["verdict"], "일치");
    assert_eq!(
        c["items"][0]["note"],
        "위쪽은 판정하지 않음(새 연결 요청 포함)"
    );
    assert_eq!(c["items"][0]["reference"], "truth_server");
    assert_eq!(c["items"][0]["measured_by"], "handicap");
    assert_eq!(c["endings"]["responded"], 29_412);
    assert_eq!(c["new_conn_requests"], 20);
    assert!(c.get("run_id").is_none());
    assert!(c.get("reports").is_none());
    assert_eq!(v["cases"][1]["verdict"], "실행 실패");
    assert_eq!(v["cases"][1]["reason"], "run이 끝나지 않음");
    assert_eq!(v["version"], "0.19.0");
    assert_eq!(v["suite"], "full");
    let mut short = simple();
    short.suite = Suite::Short;
    assert_eq!(raw_json(&short)["suite"], "short");
    assert_eq!(v["cores"], 8);
}

#[test]
fn csv_header() {
    let csv = requests_csv(&CaseLog::default());
    assert_eq!(
        csv,
        "seq,first_on_conn,head_us,body_us,status,body_bytes,ending,step,v,i,l,read_ms,sent_ms\n"
    );
}

#[test]
fn csv_wall_columns() {
    let t0 = std::time::Instant::now();
    let sec = 1_700_000_000_000_000u64;
    let rec = |seq: u64, read: u64, sent: Option<u64>| Record {
        seq,
        first_on_conn: false,
        t_read: t0,
        wall_read_us: read,
        wall_sent_us: sent,
        wall_after_us: sent,
        t_head: sent.map(|_| t0),
        t_last: sent.map(|_| t0),
        status: if sent.is_some() { 200 } else { 0 },
        body_bytes: 0,
        ending: if sent.is_some() {
            Ending::Responded
        } else {
            Ending::ClosedBeforeResponse
        },
        tags: Tags::default(),
        mark: 0,
    };
    let log = CaseLog {
        records: vec![
            rec(0, sec + 400_000, Some(sec + 410_000)),
            rec(1, sec + 1_500_000, Some(sec + 1_620_000)),
            rec(2, sec + 2_100_000, None),
        ],
        overflowed: false,
    };
    let csv = requests_csv(&log);
    let lines: Vec<&str> = csv.lines().collect();
    assert!(lines[0].ends_with(",read_ms,sent_ms"));
    assert!(lines[1].ends_with(",400,410"), "{}", lines[1]);
    assert!(lines[2].ends_with(",1500,1620"), "{}", lines[2]);
    assert!(lines[3].ends_with(",2100,"), "{}", lines[3]);
}

#[test]
fn csv_rows() {
    let t0 = std::time::Instant::now();
    let log = CaseLog {
        records: vec![
            Record {
                seq: 0,
                first_on_conn: true,
                t_read: t0,
                wall_read_us: 0,
                wall_sent_us: None,
                wall_after_us: None,
                t_head: Some(t0 + std::time::Duration::from_micros(20_100)),
                t_last: Some(t0 + std::time::Duration::from_micros(20_400)),
                status: 200,
                body_bytes: 2,
                ending: Ending::Responded,
                tags: Tags::default(),
                mark: 0,
            },
            Record {
                seq: 1,
                first_on_conn: false,
                t_read: t0,
                wall_read_us: 0,
                wall_sent_us: None,
                wall_after_us: None,
                t_head: None,
                t_last: None,
                status: 0,
                body_bytes: 0,
                ending: Ending::ClosedBeforeResponse,
                tags: Tags::default(),
                mark: 0,
            },
        ],
        overflowed: false,
    };
    let csv = requests_csv(&log);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[1], "0,true,20100,300,200,2,responded,,,,,0,");
    assert_eq!(lines[2], "1,false,,,0,0,closed_before_response,,,,,0,");
}

/// 보고서 모양을 눈으로 확인할 표본을 쓴다: `cargo test -p handicap-verify --test report_test -- --ignored`.
#[test]
#[ignore]
fn write_extreme_sample() {
    let longest = "헤더 10ms 뒤 본문 1MiB를 300ms에 걸쳐 나눠 보내는 응답을 VU 10개가 30초 동안 연속으로 받는 조건 · 새 연결 요청이 섞이는 모든 경우를 포함한 아주 긴 조건 설명 글".to_string();
    let mut big = case(
        "slow_body",
        "큰 본문 지연 전송",
        CaseOutcome::Compared(vec![
            count("요청 수", 1_234_567.0, 1_234_567.0),
            count("오류 수", 2_134.0, 2_131.0),
            with_reference(
                count("본문 도중 끊김", 0.0, 3.0),
                Reference::Expected,
                Source::TruthServer,
            ),
            with_reference(
                count("상태 코드 합계 = 요청 수", 1_234_567.0, 1_234_567.0),
                Reference::HandicapTotal,
                Source::Handicap,
            ),
            with_reference(
                count("초별 합계 = 요청 수", 1_234_567.0, 1_234_567.0),
                Reference::HandicapTotal,
                Source::Handicap,
            ),
            with_reference(
                count("보내지 못한 도착", 0.0, 0.0),
                Reference::Expected,
                Source::Handicap,
            ),
            item(
                "통과한 요청 응답 시간 통계",
                Unit::Micros,
                20_118.0,
                f64::NAN,
                None,
                None,
                Verdict::Mismatch,
                Some("리포트에 응답 시간 통계가 없음(정답 서버 칸은 p50)"),
            ),
            item(
                "모든 요청 평균",
                Unit::Micros,
                59_950_000.0,
                59_950_300.0,
                Some(-59_951.0),
                Some(61_950.0),
                Verdict::Match,
                None,
            ),
            item(
                "모든 요청 최대",
                Unit::Micros,
                21_902.0,
                24_640.0,
                Some(-22.0),
                None,
                Verdict::Match,
                Some("위쪽은 판정하지 않음(새 연결 요청 포함)"),
            ),
            item(
                "모든 요청 p99",
                Unit::Micros,
                21_902.0,
                24_640.0,
                Some(-22.0),
                None,
                Verdict::Match,
                Some("위쪽은 판정하지 않음(이 판의 판정 대상이 아님)"),
            ),
            item(
                "모든 요청 p95",
                Unit::Micros,
                20_000.0,
                35_000.0,
                Some(-21.0),
                Some(2_020.0),
                Verdict::Mismatch,
                None,
            ),
            item(
                "본문 p50",
                Unit::Millis,
                300.2,
                f64::NAN,
                Some(-6.0),
                Some(6.0),
                Verdict::Mismatch,
                None,
            ),
            item(
                "초당 요청 수",
                Unit::PerSec,
                199.87,
                200.01,
                Some(-4.0),
                Some(4.0),
                Verdict::Match,
                None,
            ),
        ]),
    );
    big.condition = longest;
    big.run_id = Some("01HZZZZZZZZZZZZZZZZZZZZZZZ".to_string());
    let failed = case(
        "timeout",
        "타임아웃",
        CaseOutcome::ExecFailed("정답 서버 기록이 정착하지 않음".to_string()),
    );
    let mut submilli_items = vec![
        count("요청 수", 10_000.0, 9_990.0),
        count("오류 수", 0.0, 4.0),
        item(
            "모든 요청 평균",
            Unit::Micros,
            86.0,
            172.0,
            Some(-1.0),
            Some(300.0),
            Verdict::Match,
            None,
        ),
    ];
    submilli_items.extend(sample_export_rows());
    submilli_items.extend(sample_xlsx_rows());
    let submilli = case(
        "submilli",
        "1ms 미만 응답",
        CaseOutcome::Compared(submilli_items),
    );
    let mut spread_items = spread_items();
    spread_items.push(in_section(
        item(
            "초별 p99: 한계를 넘은 초",
            Unit::Seconds,
            0.0,
            10.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some(
                "초 60개 · 다른 초: 0(1234/1230), 1(1234/1231), 2(1234/1229), 3(1234/1228), 4(1234/1230), 5(1234/1231), 6(1234/1227), 7(1234/1230), 8(1234/1226), 9(1234/1230)",
            ),
        ),
        "초별",
    ));
    spread_items.push(in_section(
        item(
            "표준편차",
            Unit::Micros,
            11_547.0,
            11_602.0,
            Some(-1_200.0),
            Some(1_200.0),
            Verdict::Match,
            None,
        ),
        "run 전체",
    ));
    let mut spread = spread_case_result(spread_items);
    spread.wake = Some(wake(287));
    spread.stalls = Some(stalls(
        123_456,
        2_500_000,
        Some(numbered(
            (0..20).map(|k| sec(k, 9, 2_500_000 - k as u64)).collect(),
            1_037,
            1_012,
            1_876_543,
        )),
    ));
    let mut steady_items = steady_items(Verdict::Mismatch);
    steady_items.push(in_section(
        item(
            "기준 블록: 기대와 다른 칸",
            Unit::Count,
            0.0,
            3.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some("유지 구간 상태 코드별 수 · 200 · 리포트 1,234,567 / 정답 서버 1,234,560"),
        ),
        "유지 구간",
    ));
    let mut steady = steady_case_result(steady_items);
    steady.wake = Some(wake(287));
    steady.stalls = Some(stalls(
        123_456,
        2_500_000,
        Some(numbered(
            (0..20).map(|k| sec(k, 9, 2_500_000 - k as u64)).collect(),
            1_037,
            1_012,
            1_876_543,
        )),
    ));
    let expected_row = |label: &str, truth: f64| {
        with_reference(
            item(
                label,
                Unit::Micros,
                truth,
                truth,
                Some(0.0),
                Some(0.0),
                Verdict::Match,
                None,
            ),
            Reference::Expected,
            Source::Handicap,
        )
    };
    let mut capped_secs = in_section(
        item(
            "잘림 표시가 붙은 초 수",
            Unit::Seconds,
            1.0,
            1.0,
            Some(0.0),
            Some(0.0),
            Verdict::Match,
            Some("정답 서버의 실제 최대 61,234,567µs · 60초 이상인 응답이 든 초 61번"),
        ),
        "초별",
    );
    capped_secs.reference = Reference::Expected;
    let over60 = over60_case_result(CaseOutcome::Compared(vec![
        expected_row("본문까지 최대", 60_000_000.0),
        expected_row("헤더까지 최대", 60_000_000.0),
        with_reference(
            count("잘림 표시", 1.0, 1.0),
            Reference::Expected,
            Source::Handicap,
        ),
        capped_secs,
    ]));
    let mut r = suite(vec![big, submilli, failed, spread, steady, over60]);
    r.tolerances_measured_here = false;
    r.elapsed_secs = 3_725;
    let dir = std::env::var_os("VERIFY_SAMPLE_OUT").map_or_else(
        || std::env::temp_dir().join("handicap-verify-sample"),
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(&dir).unwrap();

    // 짧은 판이 모두 일치한 경우: 「이 결과로 확인된 것(짧은 판)」 문장을 보려고.
    let short_case = |id: &'static str, title: &'static str| {
        case(
            id,
            title,
            CaseOutcome::Compared(vec![
                count("요청 수", 742.0, 742.0),
                with_reference(
                    count("본문 도중 끊김", 0.0, 0.0),
                    Reference::Expected,
                    Source::TruthServer,
                ),
                item(
                    "p50",
                    Unit::Micros,
                    20_118.0,
                    21_530.0,
                    Some(-21.0),
                    Some(16_020.0),
                    Verdict::Match,
                    None,
                ),
            ]),
        )
    };
    let mut ok = suite(vec![
        short_case("fixed", "고정 지연"),
        short_case("errors", "오류 응답 혼합"),
        short_case("timeout", "응답 없음"),
    ]);
    ok.suite = Suite::Short;
    ok.elapsed_secs = 11;
    std::fs::write(dir.join("report-short-ok.html"), render_html(&ok)).unwrap();
    ok.suite = Suite::Full;
    std::fs::write(dir.join("report-full-ok.html"), render_html(&ok)).unwrap();

    // 구조 시험: 스텝 이름 하나가 16자, 띠 항목 하나는 안, 하나는 밖.
    let long = "abcdefghijklmnop";
    let step = |n: &str| format!("스텝 {n}");
    let mut st = structure_case(vec![
        in_section(count("요청 수", 4_000.0, 4_000.0), "run 전체"),
        in_section(count("요청 수", 1_000.0, 1_000.0), &step("a")),
        in_section(count("요청 수", 1_000.0, 1_000.0), &step("b")),
        in_section(count("요청 수", 1_000.0, 1_000.0), &step("c")),
        in_section(count("요청 수", 1_000.0, 1_000.0), &step(long)),
        in_section(count("VU 번호 겹침", 0.0, 0.0), "구조"),
        in_section(
            band_item(
                "분기 결정 수 then",
                3_999.0,
                4_000.0,
                3_999.0,
                Verdict::Match,
            ),
            "구조",
        ),
        in_section(
            band_item(
                "분기 결정 수 else",
                1_997.0,
                2_000.0,
                2_001.0,
                Verdict::Mismatch,
            ),
            "구조",
        ),
    ]);
    st.step_new_conn = vec![
        ("a".to_string(), 1_000, 10),
        ("b".to_string(), 1_000, 0),
        ("c".to_string(), 1_000, 0),
        (long.to_string(), 1_000, 3),
    ];
    st.tag_summary = Some((20, 1_000));
    let mut fan = case(
        "fanout_vu",
        "부하기 3대(VU 고정)",
        CaseOutcome::Compared(vec![
            in_section(count("요청 수", 1_234_567.0, 1_234_567.0), "run 전체"),
            in_section(count("부하기 수", 3.0, 3.0), "구조"),
            in_section(count("VU 번호 수", 9_999_999.0, 9_999_999.0), "구조"),
            in_section(count("범위 밖 VU 번호의 요청", 0.0, 0.0), "구조"),
            in_section(
                count("부하기별 요청 수 ①", 9_876_543.0, 9_876_543.0),
                "구조",
            ),
            in_section(
                count("부하기별 요청 수 ②", 8_765_432.0, 8_765_432.0),
                "구조",
            ),
            in_section(
                count("부하기별 요청 수 ③", 7_654_321.0, 7_654_321.0),
                "구조",
            ),
            in_section(count("부하기별 오류 수 ①", 987_654.0, 987_654.0), "구조"),
            in_section(count("부하기별 오류 수 ②", 876_543.0, 876_543.0), "구조"),
            in_section(count("부하기별 오류 수 ③", 765_432.0, 765_432.0), "구조"),
            in_section(
                count("부하기별 합계 = 요청 수", 26_296_296.0, 26_296_296.0),
                "구조",
            ),
            in_section(
                count(
                    "정답 서버가 받은 요청 수(리다이렉트 포함)",
                    2_469_134.0,
                    2_469_134.0,
                ),
                "구조",
            ),
        ]),
    );
    fan.tag_summary = Some((9_999_999, 1_000));
    fan.fanout = true;
    let mut skipped = case(
        "fanout_rate",
        "부하기 2대(도착률)",
        CaseOutcome::Skipped(
            "대상 설정(열린 루프 워커 수 상한 9223372036854775807)이 부하기 9223372036854775807대를 허용하지 않는다"
                .to_string(),
        ),
    );
    skipped.fanout = true;
    let sample = suite(vec![st, fan, skipped]);
    std::fs::write(dir.join("report-structure.html"), render_html(&sample)).unwrap();

    // 비교 내보내기 시험: 모두 일치인 것 하나, 가장 긴 모양(어긋난 칸 20개 + 나머지 줄, 64자 글자) 하나.
    use handicap_verify::exports_compare::{
        BRANCH_LABEL, BUNDLE_BASIS, BUNDLE_SETUP_CHANGES, BUNDLE_SETUP_VALUES, BUNDLE_STEP_CHANGES,
        BUNDLE_STEP_VALUES, BUNDLE_SUMMARY_CHANGES, BUNDLE_SUMMARY_VALUES, csv_label,
    };
    use handicap_verify::exports_compare_xlsx::{
        BUNDLE_X_RUNS, BUNDLE_X_SHEETS, BUNDLE_X_STATS_CHANGES, BUNDLE_X_STATS_VALUES,
        BUNDLE_X_STEPS_CHANGES, BUNDLE_X_STEPS_VALUES, BUNDLE_X_SUMMARY_CHANGES,
        BUNDLE_X_SUMMARY_VALUES, xlsx_label,
    };
    let cmp_item = |label: String, mismatched: usize, details: Vec<String>| {
        let mut i = count(&label, 0.0, mismatched as f64);
        i.reference = Reference::Expected;
        i.section = Some("내보낸 파일".to_string());
        i.cells = Some(120);
        i.details = details;
        i
    };
    let mut ok_items: Vec<Item> = Vec::new();
    for base in 0..3 {
        for name in [
            BUNDLE_SUMMARY_VALUES,
            BUNDLE_SUMMARY_CHANGES,
            BUNDLE_STEP_VALUES,
            BUNDLE_STEP_CHANGES,
            BUNDLE_SETUP_VALUES,
            BUNDLE_SETUP_CHANGES,
            BUNDLE_BASIS,
        ] {
            ok_items.push(cmp_item(csv_label(base, name), 0, Vec::new()));
        }
        for name in [
            BUNDLE_X_SHEETS,
            BUNDLE_X_SUMMARY_VALUES,
            BUNDLE_X_SUMMARY_CHANGES,
            BUNDLE_X_STEPS_VALUES,
            BUNDLE_X_STEPS_CHANGES,
            BUNDLE_X_STATS_VALUES,
            BUNDLE_X_STATS_CHANGES,
            BUNDLE_X_RUNS,
        ] {
            ok_items.push(cmp_item(xlsx_label(base, name), 0, Vec::new()));
        }
    }
    ok_items.push(cmp_item(BRANCH_LABEL.to_string(), 0, Vec::new()));
    let mut cmp_ok = compare_case_result(
        vec![
            "01HAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
            "01HBBBBBBBBBBBBBBBBBBBBBBB".to_string(),
            "01HCCCCCCCCCCCCCCCCCCCCCCC".to_string(),
        ],
        CaseOutcome::Compared(ok_items),
    );
    cmp_ok.title = "비교 CSV의 run별 값";
    let mut long_details: Vec<String> = (1..=20)
        .map(|n| format!("{} · 변화율: 파일 {n}.5, 계산 {n}.25", "k".repeat(64)))
        .collect();
    long_details.push("보이지 않은 나머지 5칸".to_string());
    let mut xlsx_details: Vec<String> = (1..=20)
        .map(|n| format!("{} · 변화 글자: 파일 {n}.5, 계산 {n}.25", "x".repeat(64)))
        .collect();
    xlsx_details.push("보이지 않은 나머지 5칸".to_string());
    let mut cmp_long = compare_case_result(
        Vec::new(),
        CaseOutcome::Compared(vec![
            cmp_item(csv_label(2, "스텝 통계의 변화율"), 25, long_details),
            cmp_item(xlsx_label(2, BUNDLE_X_STATS_CHANGES), 25, xlsx_details),
            cmp_item(BRANCH_LABEL.to_string(), 0, Vec::new()),
        ]),
    );
    cmp_long.id = "cmp_steps";
    cmp_long.title = "비교 CSV의 스텝 통계";
    r.cases.push(cmp_ok);
    r.cases.push(cmp_long);
    std::fs::write(dir.join("report.html"), render_html(&r)).unwrap();
}

/// `selector { … }` 규칙 본문 하나.
fn css_rule<'a>(html: &'a str, selector: &str) -> &'a str {
    let key = format!("{selector} {{");
    let at = html
        .find(&key)
        .unwrap_or_else(|| panic!("{selector} 규칙이 없음"));
    let body = at + key.len();
    &html[body..body + html[body..].find('}').unwrap()]
}

#[test]
fn failed_box_description_uses_body_text_style() {
    let html = render_html(&simple());
    assert!(!html.contains(".verdict.bad .txt"));
    let rule = css_rule(&html, ".verdict.bad");
    assert!(rule.contains("color:var(--ink)"), "{rule}");
    assert!(rule.contains("font-weight:400"), "{rule}");
    assert!(css_rule(&html, ".verdict.bad .big").contains("color:var(--bad)"));
}

#[test]
fn failure_labels_are_bold_bad_and_item_names_are_not() {
    let r = suite(vec![
        case(
            "errors",
            "오류 응답 혼합",
            CaseOutcome::Compared(vec![count("오류 수", 10.0, 9.0)]),
        ),
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
        ),
    ]);
    let html = render_html(&r);
    assert!(html.contains("<b class=\"bad\">불일치 1건</b>: 「오류 응답 혼합 · 오류 수」."));
    assert!(html.contains("<b class=\"bad\">실행 실패 1건</b>: 「고정 지연」."));
}

#[test]
fn verdict_box_wraps_and_keeps_headline_on_one_line() {
    let html = render_html(&simple());
    assert!(css_rule(&html, ".verdict").contains("flex-wrap:wrap"));
    assert!(css_rule(&html, ".verdict .txt").contains("flex:1 1 280px"));
    assert!(css_rule(&html, ".verdict .big").contains("white-space:nowrap"));
}

#[test]
fn nowrap_cell_class_survives_print_wrapping() {
    let html = render_html(&simple());
    assert!(css_rule(&html, "td.nw").contains("white-space:nowrap"));
}

#[test]
fn table_header_breaks_only_at_spaces() {
    let html = render_html(&simple());
    let rule = css_rule(&html, "th");
    assert!(rule.contains("word-break:keep-all"), "{rule}");
}

fn in_section(mut i: Item, section: &str) -> Item {
    i.section = Some(section.to_string());
    i
}

fn band_item(label: &str, lo: f64, hi: f64, measured: f64, verdict: Verdict) -> Item {
    let mut i = item(
        label,
        Unit::Count,
        lo,
        measured,
        Some(0.0),
        Some(hi - lo),
        verdict,
        None,
    );
    i.band = Some((lo, hi));
    i
}

fn structure_case(items: Vec<Item>) -> CaseResult {
    let mut c = case("parallel", "동시 분기", CaseOutcome::Compared(items));
    c.tag_summary = Some((1, 1));
    c
}

fn four_sections() -> Vec<Item> {
    vec![
        in_section(count("요청 수", 5.0, 5.0), "run 전체"),
        in_section(count("요청 수 a", 5.0, 5.0), "스텝 a"),
        in_section(count("오류 수 a", 0.0, 0.0), "스텝 a"),
        in_section(count("VU 번호 겹침", 0.0, 0.0), "구조"),
    ]
}

#[test]
fn section_rows_render_once_per_section() {
    let html = render_html(&suite(vec![structure_case(four_sections())]));
    assert_eq!(html.matches("<tr class=\"sub\">").count(), 3);
    assert_eq!(
        html.matches("<tr class=\"sub\"><td colspan=\"7\">스텝 a")
            .count(),
        1
    );
}

#[test]
fn step_section_shows_new_conn_requests() {
    let mut c = structure_case(four_sections());
    c.step_new_conn = vec![("a".to_string(), 100, 10)];
    let html = render_html(&suite(vec![c]));
    assert!(html.contains("스텝 a <span class=\"meta\">· 새 연결 요청 10건</span>"));
    let mut c = structure_case(four_sections());
    c.step_new_conn = vec![("a".to_string(), 100, 0)];
    let html = render_html(&suite(vec![c]));
    assert!(html.contains("<td colspan=\"7\">스텝 a</td>"));
    assert!(!html.contains("· 새 연결 요청 0건"));
}

#[test]
fn band_row_cells() {
    let html = render_html(&suite(vec![structure_case(vec![in_section(
        band_item(
            "분기 결정 수 then",
            3_999.0,
            4_000.0,
            3_999.0,
            Verdict::Match,
        ),
        "구조",
    )])]));
    let line = row(&html, "분기 결정 수 then");
    assert!(line.contains("<td>3,999–4,000 <span class=\"meta\">아래–위 한계</span></td><td>3,999</td><td><span class=\"meta\">한계 안</span></td><td>3,999–4,000</td><td></td><td class=\"ok v\">일치</td>"), "{line}");
}

#[test]
fn band_row_outside() {
    let html = render_html(&suite(vec![structure_case(vec![in_section(
        band_item(
            "분기 결정 수 then",
            3_999.0,
            4_000.0,
            4_001.0,
            Verdict::Mismatch,
        ),
        "구조",
    )])]));
    let line = row(&html, "분기 결정 수 then");
    assert!(line.starts_with("<tr class=\"fail\">"), "{line}");
    assert!(line.contains("<td class=\"bad\">한계 밖</td>"), "{line}");
    assert!(line.contains("불일치"));
    let nan = render_html(&suite(vec![structure_case(vec![band_item(
        "x",
        1.0,
        2.0,
        f64::NAN,
        Verdict::Mismatch,
    )])]));
    let line = row(&nan, "x");
    assert!(line.contains("<td>값 없음</td>"), "{line}");
    assert!(line.contains("한계 밖"), "{line}");
}

#[test]
fn band_in_range_is_not_a_count_diff() {
    let html = render_html(&suite(vec![structure_case(vec![band_item(
        "분기 결정 수 then",
        3_999.0,
        4_000.0,
        3_999.0,
        Verdict::Match,
    )])]));
    assert!(row(&html, "1. 동시 분기").contains("<td>0</td>"));
}

#[test]
fn definitions_added_only_with_structure() {
    let with = render_html(&suite(vec![structure_case(four_sections())]));
    for dt in ["요청 꼬리표", "아래–위 한계로 판정하는 행"] {
        assert!(with.contains(&format!("<dt>{dt}</dt>")), "{dt}");
    }
    assert!(!with.contains("<dt>준비 스텝</dt>"));
    let mut setup = structure_case(four_sections());
    setup.has_setup = true;
    let with_setup = render_html(&suite(vec![setup]));
    for dt in ["요청 꼬리표", "아래–위 한계로 판정하는 행", "준비 스텝"] {
        assert!(with_setup.contains(&format!("<dt>{dt}</dt>")), "{dt}");
    }
    let without = render_html(&simple());
    for dt in ["요청 꼬리표", "아래–위 한계로 판정하는 행", "준비 스텝"] {
        assert!(!without.contains(&format!("<dt>{dt}</dt>")), "{dt}");
    }
    assert!(with.contains("「아래–위 한계」 칸은 Handicap 값이 정답 서버 기록이 정한 두 한계 사이에 있으면 일치다.</p>"));
    assert!(!without.contains("「아래–위 한계」 칸은"));
}

#[test]
fn definitions_kept_when_every_structure_case_failed() {
    let mut failed = case(
        "steps",
        "여러 스텝",
        CaseOutcome::ExecFailed("요청 꼬리표를 읽지 못함".to_string()),
    );
    failed.tag_summary = Some((0, 0));
    let html = render_html(&suite(vec![failed]));
    for dt in ["요청 꼬리표", "아래–위 한계로 판정하는 행"] {
        assert!(html.contains(&format!("<dt>{dt}</dt>")), "{dt}");
    }
    assert!(!html.contains("<dt>준비 스텝</dt>"));
    assert!(html.contains("「아래–위 한계」 칸은"));
    assert!(!html.contains("여러 스텝·반복·분기·parallel이 있는 시나리오의 집계"));
}

#[test]
fn truth_server_both_sides_row_has_no_handicap_value() {
    let it = in_section(
        with_reference(
            count("본 요청을 보낸 VU 수", 7.0, 8.0),
            Reference::TruthServer,
            Source::TruthServer,
        ),
        "구조",
    );
    let mut c = structure_case(vec![it]);
    c.has_setup = true;
    let html = render_html(&suite(vec![c]));
    let line = row(&html, "본 요청을 보낸 VU 수");
    assert!(
        line.contains(
            "<td>8 <span class=\"meta\">기준 7</span></td><td><span class=\"meta\">해당 없음</span></td>"
        ),
        "{line}"
    );
    assert!(html.contains(
        "「Handicap」 칸에는 「해당 없음」을 적었다. 이 행의 「차이」 칸은 본 요청을 보낸 VU 수에서 준비에 200을 받은 VU 수를 뺀 값이다.</dd>"
    ));
}

#[test]
fn band_definition_lists_unfinished_loops() {
    let html = render_html(&suite(vec![structure_case(four_sections())]));
    assert!(html.contains("<dd>분기 결정 수, 조건 반복의 진입 수·시작한 회차 수·마치지 못한 반복 수는 요청으로 곧바로 드러나지 않는다. 실행 시간이 끝나면"));
}

#[test]
fn limits_text_short_with_steps() {
    let mut r = suite(vec![structure_case(four_sections())]);
    r.suite = Suite::Short;
    assert!(render_html(&r).contains("반복·분기·parallel·준비 스텝이 있는 시나리오의 집계"));
    let mut plain = simple();
    plain.suite = Suite::Short;
    let html = render_html(&plain);
    assert!(html.contains("여러 스텝·반복·분기·parallel이 있는 시나리오의 집계"));
    assert!(!html.contains("준비 스텝이 있는 시나리오의 집계"));
}

#[test]
fn limits_text_full_drops_structure_phrase() {
    let html = render_html(&suite(vec![structure_case(four_sections())]));
    assert!(!html.contains("여러 스텝·반복·분기·parallel이 있는 시나리오의 집계"));
    assert!(html.contains("스텝이 여러 개인 시나리오(반복·분기·동시 분기·준비 스텝 포함)에서도 스텝별 건수와 회차·분기·묶음 수가 정답 서버 기록과 맞는다."));
    let plain = render_html(&simple());
    assert!(plain.contains("여러 스텝·반복·분기·parallel이 있는 시나리오의 집계"));
    assert!(!plain.contains("스텝별 건수와 회차·분기·묶음 수가"));
}

#[test]
fn raw_json_has_section_and_band() {
    let mut c = structure_case(vec![
        in_section(count("요청 수 a", 5.0, 5.0), "스텝 a"),
        in_section(band_item("분기", 3.0, 4.0, 3.0, Verdict::Match), "구조"),
    ]);
    c.step_new_conn = vec![("a".to_string(), 100, 10)];
    c.tag_summary = Some((20, 150));
    let v = raw_json(&suite(vec![c]));
    let c = &v["cases"][0];
    assert_eq!(c["items"][0]["section"], "스텝 a");
    assert!(c["items"][0]["band_lower"].is_null());
    assert_eq!(c["items"][1]["band_lower"], 3.0);
    assert_eq!(c["items"][1]["band_upper"], 4.0);
    assert_eq!(c["steps"][0]["name"], "a");
    assert_eq!(c["steps"][0]["requests"], 100);
    assert_eq!(c["steps"][0]["new_conn_requests"], 10);
    assert_eq!(c["tags"]["vus"], 20);
    assert_eq!(c["tags"]["iterations"], 150);
}

#[test]
fn raw_json_plain_case_has_no_steps_key() {
    let v = raw_json(&simple());
    let c = &v["cases"][0];
    assert!(c.get("steps").is_none());
    assert!(c.get("tags").is_none());
    assert!(c["items"][0]["section"].is_null());
}

#[test]
fn csv_has_tag_columns_without_k() {
    let t0 = std::time::Instant::now();
    let log = CaseLog {
        records: vec![Record {
            seq: 3,
            first_on_conn: false,
            t_read: t0,
            wall_read_us: 0,
            wall_sent_us: None,
            wall_after_us: None,
            t_head: Some(t0 + std::time::Duration::from_micros(100)),
            t_last: Some(t0 + std::time::Duration::from_micros(100)),
            status: 200,
            body_bytes: 2,
            ending: Ending::Responded,
            tags: Tags {
                step: "a".to_string(),
                v: Some(4),
                i: Some(5),
                l: Some(6),
                k: Some("t7".to_string()),
                broken: false,
            },
            mark: 0,
        }],
        overflowed: false,
    };
    let csv = requests_csv(&log);
    assert!(csv.starts_with(
        "seq,first_on_conn,head_us,body_us,status,body_bytes,ending,step,v,i,l,read_ms,sent_ms\n"
    ));
    assert_eq!(
        csv.lines().nth(1).unwrap(),
        "3,false,100,0,200,2,responded,a,4,5,6,0,"
    );
    assert!(!csv.contains("t7"));
}

#[test]
fn style_has_sub_row_rule() {
    let html = render_html(&simple());
    assert!(html.contains("tr.sub td { background:#f1f3f8; font-weight:600; text-align:left; border-top:2px solid var(--line); }"));
    assert!(html.contains("tr.sub td .meta { font-weight:400; }"));
}

fn wake(p999_us: u64) -> WakeDelay {
    WakeDelay {
        n: 23_000,
        p50_us: 256,
        p99_us: 266,
        p999_us,
        max_us: p999_us + 4_000,
    }
}

fn two_cases() -> SuiteResult {
    suite(vec![
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![count("요청 수", 29_412.0, 29_412.0)]),
        ),
        case(
            "steps",
            "스텝 둘",
            CaseOutcome::Compared(vec![count("요청 수", 10.0, 11.0)]),
        ),
    ])
}

#[test]
fn quiet_case_shows_wake_delay_without_busy_note() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(287));
    let html = render_html(&r);
    assert!(html.contains(" · 깨어남 지연 p99.9 287µs · 최대 4.287ms</span></h4>"));
    assert!(!html.contains("이 시험이 도는 동안 PC가 바빴다"));
    assert!(!html.contains("PC가 바빴던 시험"));
    let v = raw_json(&r);
    assert_eq!(
        v["cases"][0]["wake_delay"],
        json!({"samples": 23_000, "p50_us": 256, "p99_us": 266, "p999_us": 287, "max_us": 4_287, "busy": false, "stall_limit_us": 5000, "stalls": null})
    );
}

#[test]
fn busy_case_gets_note_and_keeps_verdict() {
    let mut r = two_cases();
    let limit = busy_p999_us("macos").expect("macOS는 실측이 있다");
    r.cases[0].wake = Some(wake(limit - 1));
    r.cases[1].wake = Some(wake(3_510));
    let html = render_html(&r);
    assert_eq!(html.matches("이 시험이 도는 동안 PC가 바빴다").count(), 1);
    assert!(html.contains(
        "<p class=\"pcnote\">이 시험이 도는 동안 PC가 바빴다: 1ms 잠들기가 1,000번에 1번은 3.510ms 넘게, 가장 늦을 때는 7.510ms 늦게 깨어났다. 응답 시간 차이에 PC 상태가 섞였을 수 있다. 판정은 바꾸지 않았다.</p>"
    ));
    assert!(html.contains("<p class=\"legend\">PC가 바빴던 시험: 2. 값은 시험별 상세에 있다.</p>"));
    let v = raw_json(&r);
    assert_eq!(v["cases"][1]["wake_delay"]["busy"], json!(true));
    assert_eq!(v["cases"][1]["verdict"], json!("불일치"));
}

#[test]
fn os_without_threshold_shows_value_only() {
    let mut r = two_cases();
    r.os = "windows";
    r.tolerances_measured_here = false;
    r.cases[1].wake = Some(wake(50_000));
    let html = render_html(&r);
    assert!(html.contains(" · 깨어남 지연 p99.9 50.000ms · 최대 54.000ms</span></h4>"));
    assert!(!html.contains("이 시험이 도는 동안 PC가 바빴다"));
    assert!(!html.contains("PC가 바빴던 시험"));
    assert!(
        html.contains(
            "이 운영체제에서는 기준을 잰 적이 없어 「PC가 바빴다」는 표시를 하지 않는다."
        )
    );
    assert_eq!(raw_json(&r)["cases"][1]["wake_delay"]["busy"], Value::Null);
}

#[test]
fn case_without_wake_delay_has_no_key() {
    let v = raw_json(&simple());
    assert!(v["cases"][0].get("wake_delay").is_none());
    assert!(!render_html(&simple()).contains(" · 깨어남 지연 p99.9 "));
}

fn stalls(count: u64, max_us: u64, numbered: Option<Numbered>) -> Stalls {
    Stalls {
        limit_us: 5_000,
        count,
        max_us,
        numbered,
    }
}

fn sec(second: i64, count: u64, max_us: u64) -> StallSecond {
    StallSecond {
        second,
        count,
        max_us,
    }
}

fn numbered(seconds: Vec<StallSecond>, hidden: u64, outside: u64, outside_max: u64) -> Numbered {
    Numbered {
        seconds,
        hidden_seconds: hidden,
        outside_seconds: outside,
        outside_max_us: outside_max,
    }
}

#[test]
fn head_line_always_shows_max() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(287));
    let html = render_html(&r);
    assert!(html.contains(" · 깨어남 지연 p99.9 287µs · 최대 4.287ms</span></h4>"));
}

#[test]
fn stalled_case_gets_note_without_busy_mark() {
    let mut r = two_cases();
    r.cases[1].wake = Some(wake(287));
    r.cases[1].stalls = Some(stalls(
        3,
        101_199,
        Some(numbered(
            vec![sec(3, 2, 101_199), sec(16, 1, 7_074)],
            0,
            2,
            6_100,
        )),
    ));
    let html = render_html(&r);
    assert!(html.contains("<p class=\"pcnote\">이 시험이 도는 동안 PC가 멈춘 때가 있었다: 1ms 잠들기가 5.000ms 넘게 늦게 깨어난 것이 3번, 가장 길게는 101.199ms. 멈춤이 있던 초: 3(101.199ms), 16(7.074ms). 요청 구간 밖: 2초(가장 길게 6.100ms). 초 경계나 위쪽 백분위의 차이에 섞였을 수 있다. 판정은 바꾸지 않았다.</p>"));
    assert!(!html.contains("이 시험이 도는 동안 PC가 바빴다"));
    assert!(
        html.contains("<p class=\"legend\">멈춤이 있었던 시험: 2. 값은 시험별 상세에 있다.</p>")
    );
    let v = raw_json(&r);
    assert_eq!(v["cases"][1]["verdict"], json!("불일치"));
    assert_eq!(
        v["cases"][1]["wake_delay"]["stalls"],
        json!({"count": 3, "max_us": 101_199, "seconds": [{"second": 3, "count": 2, "max_us": 101_199}, {"second": 16, "count": 1, "max_us": 7_074}], "hidden_seconds": 0, "outside": {"seconds": 2, "max_us": 6_100}})
    );
    assert_eq!(v["cases"][1]["wake_delay"]["stall_limit_us"], json!(5_000));
}

#[test]
fn hidden_seconds_are_counted_in_the_note() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(287));
    r.cases[0].stalls = Some(stalls(
        9,
        101_199,
        Some(numbered(
            vec![sec(3, 2, 101_199), sec(16, 1, 7_074)],
            4,
            0,
            0,
        )),
    ));
    let html = render_html(&r);
    assert!(html.contains(" 멈춤이 있던 초: 3(101.199ms), 16(7.074ms) · 그 밖 4초. 초 경계나"));
    assert!(!html.contains("요청 구간 밖:"));
}

#[test]
fn unnumbered_stalls_show_count_only() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(287));
    r.cases[0].stalls = Some(stalls(2, 9_000, None));
    let html = render_html(&r);
    assert!(html.contains("넘게 늦게 깨어난 것이 2번, 가장 길게는 9.000ms. 초 경계나"));
    assert!(!html.contains("멈춤이 있던 초:"));
    let v = raw_json(&r);
    assert_eq!(
        v["cases"][0]["wake_delay"]["stalls"],
        json!({"count": 2, "max_us": 9_000})
    );
}

#[test]
fn zero_stalls_has_no_note_but_keeps_json() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(287));
    r.cases[0].stalls = Some(stalls(0, 0, Some(numbered(vec![], 0, 0, 0))));
    let html = render_html(&r);
    assert!(!html.contains("PC가 멈춘 때가 있었다:"));
    assert!(!html.contains("멈춤이 있었던 시험"));
    let v = raw_json(&r);
    assert_eq!(
        v["cases"][0]["wake_delay"]["stalls"],
        json!({"count": 0, "max_us": 0, "seconds": [], "hidden_seconds": 0, "outside": {"seconds": 0, "max_us": 0}})
    );
}

#[test]
fn stall_and_busy_notes_both_show_busy_first() {
    let mut r = simple();
    r.cases[0].wake = Some(wake(3_510));
    r.cases[0].stalls = Some(stalls(1, 9_000, None));
    let html = render_html(&r);
    let busy = html
        .find("이 시험이 도는 동안 PC가 바빴다")
        .expect("바쁨 글");
    let stall = html.find("PC가 멈춘 때가 있었다:").expect("멈춤 글");
    assert!(busy < stall);
}

#[test]
fn failed_case_keeps_stall_note() {
    let mut r = suite(vec![case(
        "timeout",
        "타임아웃",
        CaseOutcome::ExecFailed("정답 서버 기록이 정착하지 않음".to_string()),
    )]);
    r.cases[0].wake = Some(wake(287));
    r.cases[0].stalls = Some(stalls(1, 9_000, None));
    let html = render_html(&r);
    assert!(html.contains("PC가 멈춘 때가 있었다: 1ms 잠들기가 5.000ms 넘게"));
}

#[test]
fn os_without_stall_limit() {
    let mut r = simple();
    r.os = "windows";
    r.tolerances_measured_here = false;
    r.cases[0].wake = Some(wake(50_000));
    let html = render_html(&r);
    assert!(html.contains(
        "이 운영체제에서는 기준을 잰 적이 없어 「PC가 멈춘 때가 있었다」는 표시를 하지 않는다."
    ));
    let v = raw_json(&r);
    assert_eq!(v["cases"][0]["wake_delay"]["stall_limit_us"], Value::Null);
    assert_eq!(v["cases"][0]["wake_delay"]["stalls"], Value::Null);
}

#[test]
fn definitions_explain_stalls() {
    let html = render_html(&simple());
    assert!(html.contains("<dt>멈춤</dt>"));
    assert!(html.contains("시험별 상세의 깨어남 지연에서 1ms 잠들기가 5.000ms 넘게 늦게 깨어난 때를 멈춤 하나로 센다. 멈춤이 한 번이라도 있으면 그 시험에 「PC가 멈춘 때가 있었다」고 적는다. 초 번호는 정답 서버가 첫 요청을 읽은 초부터 센 번호이고, 초별 줄이 있는 시험에서는 그 줄의 번호와 같다. 초마다의 수는 그 초에 걸친 멈춤 수이다(두 초에 걸친 멈춤은 두 초에 모두 적는다). 「요청 구간 밖」은 첫 요청보다 앞이나 마지막 응답보다 뒤의 초이고 멈춤이 있던 초의 수로 적는다. 초별 응답 시간 줄의 덧말은 가장 어긋난 초 하나만 적는다. 재는 스레드는 하나이고 검증 도구가 도는 PC만 잰다. 기준보다 짧은 멈춤, 다른 스레드만 밀린 때, Handicap이 다른 PC에서 도는 때의 그 PC는 보지 못한다. 그래서 이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다. 이 값은 판정에 쓰지 않는다. 기준 값의 근거는 저장소의 docs/dev/measurement-verification.md 「PC 상태」에 적었다."));
}

fn second_row_case(stalls_value: Stalls) -> SuiteResult {
    let note = "초 5개 · 다른 초: 16(746/745)";
    let bad = in_section(
        item(
            "요청 수가 다른 초",
            Unit::Count,
            0.0,
            1.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some(note),
        ),
        "초별",
    );
    let good = in_section(
        item(
            "오류 수가 다른 초",
            Unit::Count,
            0.0,
            0.0,
            Some(0.0),
            Some(0.0),
            Verdict::Match,
            Some(note),
        ),
        "초별",
    );
    let mut c = case("fixed", "고정 지연", CaseOutcome::Compared(vec![bad, good]));
    c.wake = Some(wake(287));
    c.stalls = Some(stalls_value);
    suite(vec![c])
}

#[test]
fn mismatched_second_row_gets_stall_suffix() {
    let html = render_html(&second_row_case(stalls(
        3,
        9_000,
        Some(numbered(
            vec![sec(16, 2, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    )));
    assert!(html.contains("초 5개 · 다른 초: 16(746/745) · 멈춤이 있던 초: 16, 17</div>"));
    let html = render_html(&second_row_case(stalls(
        3,
        9_000,
        Some(numbered(
            vec![sec(16, 2, 9_000), sec(17, 1, 6_000)],
            3,
            0,
            0,
        )),
    )));
    assert!(
        html.contains("초 5개 · 다른 초: 16(746/745) · 멈춤이 있던 초: 16, 17 · 그 밖 3초</div>")
    );
}

#[test]
fn mismatched_steady_row_gets_no_stall_suffix() {
    let steady_note = "유지 selected, 유지 state";
    let mut items = steady_items(Verdict::Match);
    items.push(in_section(
        item(
            "기준 블록: 기대와 다른 칸",
            Unit::Count,
            0.0,
            3.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some(steady_note),
        ),
        "유지 구간",
    ));
    let mut c = steady_case_result(items);
    c.wake = Some(wake(287));
    c.stalls = Some(stalls(
        2,
        9_000,
        Some(numbered(
            vec![sec(16, 1, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    ));
    let html = render_html(&suite(vec![c]));
    assert!(html.contains(&format!("{steady_note}</div>")));
    assert_eq!(html.matches(" · 멈춤이 있던 초: ").count(), 0);
}

#[test]
fn no_windows_second_row_gets_no_stall_suffix() {
    let count_note = "초 5개 · 다른 초: 16(746/745)";
    let rows = vec![
        in_section(
            item(
                "초별 p99: 한계를 넘은 초",
                Unit::Seconds,
                0.0,
                1.0,
                Some(0.0),
                Some(0.0),
                Verdict::Mismatch,
                Some(NO_WINDOWS_NOTE),
            ),
            "초별",
        ),
        in_section(
            item(
                "요청 수가 다른 초",
                Unit::Count,
                0.0,
                1.0,
                Some(0.0),
                Some(0.0),
                Verdict::Mismatch,
                Some(count_note),
            ),
            "초별",
        ),
    ];
    let mut c = case("fixed", "고정 지연", CaseOutcome::Compared(rows));
    c.wake = Some(wake(287));
    c.stalls = Some(stalls(
        2,
        9_000,
        Some(numbered(
            vec![sec(16, 1, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    ));
    let html = render_html(&suite(vec![c]));
    assert!(html.contains(&format!("{NO_WINDOWS_NOTE}</div>")));
    assert!(html.contains(&format!("{count_note} · 멈춤이 있던 초: 16, 17</div>")));
    assert_eq!(html.matches(" · 멈춤이 있던 초: ").count(), 1);
}

fn no_number_second_row_case(label: &str, unit: Unit, note: &str) -> SuiteResult {
    let rows = vec![in_section(
        item(
            label,
            unit,
            0.0,
            1.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some(note),
        ),
        "초별",
    )];
    let mut c = case("fixed", "고정 지연", CaseOutcome::Compared(rows));
    c.wake = Some(wake(287));
    c.stalls = Some(stalls(
        2,
        9_000,
        Some(numbered(
            vec![sec(16, 1, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    ));
    suite(vec![c])
}

#[test]
fn stray_second_row_gets_no_stall_suffix() {
    let note = "정답 기록의 앞뒤 60초 밖인 리포트 초 줄 3개(초 번호는 싣지 않음)";
    let html = render_html(&no_number_second_row_case(
        "요청이 있는 초 수",
        Unit::Count,
        note,
    ));
    assert!(html.contains(&format!("{note}</div>")));
    assert_eq!(html.matches(" · 멈춤이 있던 초: ").count(), 0);
}

#[test]
fn capped_second_row_gets_no_stall_suffix() {
    let note = "정답 서버의 실제 최대 61.001s";
    let html = render_html(&no_number_second_row_case(
        "잘림 표시가 붙은 초 수",
        Unit::Count,
        note,
    ));
    assert!(html.contains(&format!("{note}</div>")));
    assert_eq!(html.matches(" · 멈춤이 있던 초: ").count(), 0);
}

#[test]
fn second_row_has_numbers_lists_only_numbered_rows() {
    for l in [
        "요청 수가 다른 초",
        "오류 수가 다른 초",
        "상태 코드별 수가 다른 초",
        "응답 시간 표본 수가 다른 초",
        "초별 평균: 한계를 넘은 초",
        "초별 p50: 한계를 넘은 초",
        "초별 p95: 한계를 넘은 초",
        "초별 p99: 한계를 넘은 초",
    ] {
        assert!(second_row_has_numbers(l), "{l}");
    }
    for l in [
        "요청이 있는 초 수",
        "잘림 표시가 붙은 초 수",
        "초별 p90: 한계를 넘은 초",
        "초별 합계 = 요청 수",
        "아무 줄",
    ] {
        assert!(!second_row_has_numbers(l), "{l}");
    }
}

#[test]
fn mismatched_second_latency_row_gets_stall_suffix() {
    let note = "초 60개 · 가장 큰 차이 +3.000ms(초 16)";
    let rows = vec![in_section(
        item(
            "초별 p99: 한계를 넘은 초",
            Unit::Seconds,
            0.0,
            10.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some(note),
        ),
        "초별",
    )];
    let mut c = case("fixed", "고정 지연", CaseOutcome::Compared(rows));
    c.wake = Some(wake(287));
    c.stalls = Some(stalls(
        2,
        9_000,
        Some(numbered(
            vec![sec(16, 1, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    ));
    let html = render_html(&suite(vec![c]));
    assert!(html.contains("가장 큰 차이 +3.000ms(초 16) · 멈춤이 있던 초: 16, 17</div>"));
}

#[test]
fn matching_second_row_gets_no_stall_suffix() {
    let html = render_html(&second_row_case(stalls(
        3,
        9_000,
        Some(numbered(
            vec![sec(16, 2, 9_000), sec(17, 1, 6_000)],
            0,
            0,
            0,
        )),
    )));
    assert_eq!(html.matches(" · 멈춤이 있던 초: ").count(), 1);
    assert_eq!(
        html.matches("초 5개 · 다른 초: 16(746/745)</div>").count(),
        1
    );
}

#[test]
fn outside_only_stalls_add_no_suffix() {
    let html = render_html(&second_row_case(stalls(
        1,
        9_000,
        Some(numbered(vec![], 0, 1, 9_000)),
    )));
    assert!(!html.contains(" · 멈춤이 있던 초: "));
}

#[test]
fn definitions_explain_wake_delay() {
    let html = render_html(&simple());
    assert!(html.contains("<dt>PC 상태(깨어남 지연)</dt>"));
    assert!(html.contains("「깨어남 지연 p99.9」가 1.700ms 이상이면 「PC가 바빴다」고 적는다."));
}
const SKIP_A: &str = "대상 설정(열린 루프 워커 수 상한 2)이 부하기 3대를 허용하지 않는다";
const SKIP_B: &str =
    "풀 모드 대상은 붙어 있는 부하기를 모두 쓰므로 부하기 수를 시험이 정할 수 없다";

fn skipped_case(id: &'static str, title: &'static str, reason: &str) -> CaseResult {
    let mut c = case(id, title, CaseOutcome::Skipped(reason.to_string()));
    c.fanout = true;
    c
}

fn fixed_case() -> CaseResult {
    case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 29_412.0, 29_412.0)]),
    )
}

fn fanout_vu_skipped() -> SuiteResult {
    suite(vec![
        fixed_case(),
        skipped_case("fanout_vu", "부하기 3대(VU 고정)", SKIP_A),
    ])
}

fn big_text(html: &str) -> &str {
    let open = "<div class=\"big\">";
    let at = html.find(open).expect("큰 글자") + open.len();
    &html[at..at + html[at..].find("</div>").unwrap()]
}

#[test]
fn skipped_row_and_reason() {
    let html = render_html(&fanout_vu_skipped());
    let row = row(&html, "2. 부하기 3대(VU 고정)");
    assert!(row.starts_with("<tr><td>"), "{row}");
    assert!(!row.contains("class=\"fail\""), "{row}");
    assert!(row.contains("<td>—</td><td>—</td><td>—</td>"), "{row}");
    assert!(
        row.contains("<span class=\"chip skip\">돌리지 않음</span>"),
        "{row}"
    );
    assert!(html.contains(&format!(
        "<p class=\"note\">「돌리지 않음」은 판정이 아니다. 2번: {SKIP_A}.</p>"
    )));
    let detail = format!("<p class=\"note\">돌리지 않은 이유: {SKIP_A}</p>");
    let at = html.find(&detail).expect("상세 사유");
    let head = html[..at].rfind("<h4").unwrap();
    let title_line = &html[head..at];
    assert!(title_line.contains("부하기 3대(VU 고정)"));
    assert!(title_line.contains("chip skip"));
    assert!(!title_line.contains("<table>"));
    assert!(!title_line.contains("새 연결 요청"));
    assert!(!title_line.contains("깨어남 지연"));
    assert!(!title_line.contains("run "));
    let after = &html[at..];
    let next = after.find("<h3>").unwrap();
    assert!(!after[..next].contains("<table>"));
}

#[test]
fn skipped_is_not_counted() {
    let html = render_html(&fanout_vu_skipped());
    assert_eq!(big_text(&html), "1 / 1 항목 일치 · 돌리지 않음 1건");
    assert_eq!(verdict_box_tag(&html), "<div class=\"verdict\"");
}

#[test]
fn skipped_with_failure_keeps_order() {
    let r = suite(vec![
        fixed_case(),
        case(
            "timeout",
            "응답 없음",
            CaseOutcome::ExecFailed("run이 끝나지 않음".to_string()),
        ),
        skipped_case("fanout_vu", "부하기 3대(VU 고정)", SKIP_A),
    ]);
    let html = render_html(&r);
    assert_eq!(
        big_text(&html),
        "1 / 1 항목 일치 · 실행 실패 1건 · 돌리지 않음 1건"
    );
    assert_eq!(verdict_box_tag(&html), "<div class=\"verdict bad\"");
}

#[test]
fn two_skipped_reasons_are_joined() {
    let r = suite(vec![
        fixed_case(),
        skipped_case("fanout_vu", "부하기 3대(VU 고정)", SKIP_A),
        skipped_case("fanout_rate", "부하기 2대(도착률)", SKIP_B),
    ]);
    let html = render_html(&r);
    assert!(html.contains(&format!(
        "<p class=\"note\">「돌리지 않음」은 판정이 아니다. 2번: {SKIP_A}. 3번: {SKIP_B}.</p>"
    )));
    assert_eq!(big_text(&html), "1 / 1 항목 일치 · 돌리지 않음 2건");
}

#[test]
fn skipped_only_says_nothing_confirmed() {
    let r = suite(vec![skipped_case(
        "fanout_vu",
        "부하기 3대(VU 고정)",
        SKIP_A,
    )]);
    let html = render_html(&r);
    assert_eq!(big_text(&html), "0 / 0 항목 일치 · 돌리지 않음 1건");
    assert_eq!(
        first_limit(&html),
        "이 결과로 확인된 것은 없다: 판정한 항목이 없다."
    );
}

#[test]
fn skip_note_sits_before_the_busy_legend() {
    let mut r = fanout_vu_skipped();
    r.cases[0].wake = Some(WakeDelay {
        n: 1_000,
        p50_us: 1_100,
        p99_us: 1_300,
        p999_us: 2_500,
        max_us: 9_000,
    });
    let html = render_html(&r);
    let note = html.find("「돌리지 않음」은 판정이 아니다.").unwrap();
    let busy = html.find("PC가 바빴던 시험").unwrap();
    assert!(note < busy);
}

#[test]
fn skip_css_rules_present() {
    let html = render_html(&simple());
    assert!(html.contains(".chip.skip { background:#eef1f6; color:var(--sub); }"));
    assert!(html.contains(".note { font-size:12.5px; color:var(--sub); margin:6px 0 0; }"));
}

#[test]
fn skipped_reason_is_escaped() {
    let r = suite(vec![skipped_case(
        "fanout_vu",
        "부하기 3대(VU 고정)",
        "<b>x</b>",
    )]);
    let html = render_html(&r);
    assert!(html.contains("돌리지 않은 이유: &lt;b&gt;x&lt;/b&gt;"));
    assert!(!html.contains("<b>x</b>"));
}

#[test]
fn raw_json_skipped_shape() {
    let v = raw_json(&fanout_vu_skipped());
    let c = &v["cases"][1];
    assert_eq!(c["verdict"], "돌리지 않음");
    assert_eq!(c["reason"], SKIP_A);
    assert_eq!(c["items"], json!([]));
}

fn compared_case(
    id: &'static str,
    title: &'static str,
    fanout: bool,
    redirect: bool,
) -> CaseResult {
    let mut c = case(
        id,
        title,
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
    );
    c.fanout = fanout;
    c.redirect = redirect;
    c
}

const FANOUT_CANNOT: &str = "부하기 여러 대의 합산";
const FANOUT_SCOPE: &str = "부하기 여러 대 시험의 부하기는 모두 이 PC에서 도는 프로세스이다.";
const REDIRECT_CANNOT: &str = "리다이렉트를 따라가는 요청의 건수 정의";

#[test]
fn fanout_and_redirect_definitions_follow_outcome() {
    let done = render_html(&suite(vec![compared_case(
        "fanout_vu",
        "부하기 3대(VU 고정)",
        true,
        false,
    )]));
    assert!(done.contains("<dt>부하기별 건수</dt>"));
    assert!(done.contains(FANOUT_SCOPE));
    assert!(!done.contains(FANOUT_CANNOT));
    assert!(!done.contains("<dt>리다이렉트</dt>"));
    assert!(done.contains(REDIRECT_CANNOT));

    let skipped = render_html(&fanout_vu_skipped());
    assert!(!skipped.contains("<dt>부하기별 건수</dt>"));
    assert!(!skipped.contains(FANOUT_SCOPE));
    assert!(skipped.contains(FANOUT_CANNOT));

    let mixed = render_html(&suite(vec![
        compared_case("fanout_vu", "부하기 3대(VU 고정)", true, false),
        skipped_case("fanout_rate", "부하기 2대(도착률)", SKIP_A),
    ]));
    assert!(mixed.contains("<dt>부하기별 건수</dt>"));
    assert!(mixed.contains(FANOUT_SCOPE));
    assert!(mixed.contains(FANOUT_CANNOT));
    assert!(!mixed.contains("부하기 여러 대로 나눈 run에서도"));

    let redirect = render_html(&suite(vec![compared_case(
        "redirect",
        "리다이렉트",
        false,
        true,
    )]));
    assert!(redirect.contains("<dt>리다이렉트</dt>"));
    assert!(!redirect.contains(REDIRECT_CANNOT));
    assert!(redirect.contains(FANOUT_CANNOT));
    assert!(!redirect.contains("<dt>부하기별 건수</dt>"));

    let mut skipped_redirect = case(
        "redirect",
        "리다이렉트",
        CaseOutcome::Skipped("사유".to_string()),
    );
    skipped_redirect.redirect = true;
    let none = render_html(&suite(vec![skipped_redirect]));
    assert!(!none.contains("<dt>리다이렉트</dt>"));
    assert!(none.contains(REDIRECT_CANNOT));

    let mut failed_redirect = case(
        "redirect",
        "리다이렉트",
        CaseOutcome::ExecFailed("run이 끝나지 않음".to_string()),
    );
    failed_redirect.redirect = true;
    let failed = render_html(&suite(vec![failed_redirect]));
    assert!(!failed.contains("<dt>리다이렉트</dt>"));
    assert!(failed.contains(REDIRECT_CANNOT));
}

#[test]
fn confirmed_sentence_mentions_fanout_and_redirect() {
    let html = render_html(&suite(vec![
        compared_case("redirect", "리다이렉트", false, true),
        compared_case("fanout_vu", "부하기 3대(VU 고정)", true, false),
    ]));
    assert_eq!(
        first_limit(&html),
        format!(
            "{FULL_CONFIRMED} 리다이렉트를 따라간 요청은 한 건으로 센다. 부하기 여러 대로 나눈 run에서도 합계와 부하기별 건수가 정답 서버 기록과 맞는다."
        )
    );
    let mut short = suite(vec![compared_case("redirect", "리다이렉트", false, true)]);
    short.suite = Suite::Short;
    assert!(
        first_limit(&render_html(&short)).ends_with(" 리다이렉트를 따라간 요청은 한 건으로 센다.")
    );
    assert_eq!(first_limit(&render_html(&simple())), FULL_CONFIRMED);
}

#[test]
fn summary_line_and_all_pass() {
    let ok = suite(vec![fixed_case()]);
    assert_eq!(summary_line(&ok), "1 / 1 항목 일치, 실행 실패 0건");
    assert!(all_pass(&ok));
    let with_skip = fanout_vu_skipped();
    assert_eq!(
        summary_line(&with_skip),
        "1 / 1 항목 일치, 실행 실패 0건, 돌리지 않음 1건"
    );
    assert!(all_pass(&with_skip));
    let bad = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 9.0)]),
    )]);
    assert!(!all_pass(&bad));
    let failed = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::ExecFailed("x".to_string()),
    )]);
    assert!(!all_pass(&failed));
}

#[test]
fn raw_json_carries_seconds() {
    let mut with = case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
    );
    with.seconds = Some(json!([{"sec": 0, "truth": {"count": 10}, "handicap": null}]));
    let without = case(
        "errors",
        "오류 응답 혼합",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
    );
    let raw = raw_json(&suite(vec![with, without]));
    assert_eq!(raw["cases"][0]["seconds"][0]["truth"]["count"], json!(10));
    assert!(raw["cases"][1].get("seconds").is_none());
}

#[test]
fn seconds_unit_not_in_count_diff() {
    let mut late = item(
        "초별 평균: 한계를 넘은 초",
        Unit::Seconds,
        0.0,
        1.0,
        Some(0.0),
        Some(0.0),
        Verdict::Mismatch,
        None,
    );
    late.section = Some("초별".to_string());
    let r = suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0), late]),
    )]);
    let html = render_html(&r);
    let line = row(&html, "1. 고정 지연");
    assert!(line.contains("<td>0</td>"), "{line}");
    assert!(
        line.contains("<span class=\"chip bad\">불일치</span>"),
        "{line}"
    );
    assert_eq!(fmt_value(3.0, Unit::Seconds), "3");
    assert_eq!(fmt_diff(-2.0, Unit::Seconds), "−2");
}

fn spread_items() -> Vec<Item> {
    vec![
        in_section(count("요청 수", 1_190.0, 1_190.0), "run 전체"),
        in_section(count("요청이 있는 초 수", 30.0, 30.0), "초별"),
        in_section(count("요청 수가 다른 초", 0.0, 0.0), "초별"),
        in_section(
            item(
                "초별 p50: 한계를 넘은 초",
                Unit::Seconds,
                0.0,
                0.0,
                Some(0.0),
                Some(0.0),
                Verdict::Match,
                Some("초 30개"),
            ),
            "초별",
        ),
    ]
}

fn spread_case_result(items: Vec<Item>) -> CaseResult {
    let mut c = case("spread", "초별 값·퍼진 지연", CaseOutcome::Compared(items));
    c.seconds = Some(json!({}));
    c
}

fn spread_report() -> SuiteResult {
    suite(vec![
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![count("요청 수", 29_412.0, 29_412.0)]),
        ),
        spread_case_result(spread_items()),
    ])
}

const SPREAD_CONFIRMED: &str =
    "초마다의 요청 수·오류 수·상태 코드별 수·응답 시간 표본 수가 정답 서버 기록과 같았다.";
const OLD_CANNOT: &str = "초별 창 값·유지 구간 기준·표준편차, 60초를 넘는 응답";
const SHORT_CANNOT: &str =
    "유지 구간 기준·표준편차, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 스텝별 초별 값";
const NEW_CANNOT: &str =
    "유지 구간 기준, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 스텝별 초별 값";

#[test]
fn spread_report_texts() {
    let html = render_html(&spread_report());
    for s in [
        "<dt>초별 값</dt>",
        "초는 벽시계 초이다. 정답 쪽은 정답 서버가 응답을 내보낸 시각의 초, Handicap 쪽은 부하기가 그 응답을 기록한 시각의 초이다. 「한계를 넘은 초」 행은 초마다 두 쪽 값을 맞대어 한계를 넘은 초의 수를 적는다. 초마다의 값은 raw.json의 seconds에 있다. 초마다의 한계는 아래쪽이 −(정답 값 × 0.1% + 평균 1µs·백분위 1ms), 위쪽이 정답 값 × 0.1% + 실측 여유이다. 표본이 100개 미만인 초와 새 연결 요청이 그 값에 닿을 수 있는 초는 아래쪽만 본다. 초별 p99는 아래쪽만 본다. 한 초의 p99는 위쪽 표본 몇 개가 정하고, 부하기 쪽의 짧은 멈춤 한 번이 그때 진행 중이던 요청 모두에 들어가 그 값만 움직인다.",
        "<dt>경계 피하기</dt>",
        "초별 값을 보는 시험에서 정답 서버는 응답을 각 초의 시작에서 10ms 뒤부터 끝의 10ms 앞까지에만 내보낸다. 그 밖의 순간에 준비된 응답은 다음 초의 10ms 자리까지 붙잡는다. 붙잡은 시간은 정답 쪽 응답 시간에도 들어간다.",
        "<dt>표준편차</dt>",
        "정답 쪽은 표본 값 그대로 낸 모집단 표준편차이다. Handicap은 응답 시간 분포(유효 숫자 3자리)에서 같은 식으로 낸다. 한계는 양쪽 모두 실측 허용 폭이다.",
        "초 경계 앞뒤 10ms 안에 끝난 요청이 어느 초에 들어가는지는 이 검사가 보지 않는다.",
        "시험 도중 PC의 시계가 조정되면 초별 항목이 어긋날 수 있다.",
        NEW_CANNOT,
        SPREAD_CONFIRMED,
    ] {
        assert!(html.contains(s), "{s}");
    }
    assert!(!html.contains(OLD_CANNOT));
    assert!(!html.contains("초별 창 값"));
    assert!(!html.contains("기본값이 아닌 여유"));

    let mut short = spread_report();
    short.suite = Suite::Short;
    let html = render_html(&short);
    assert!(!html.contains("한계는 양쪽 모두 실측 허용 폭이다."));
    assert!(html.contains("짧은 판은 값만 싣고 판정하지 않는다."));
    assert!(html.contains(SPREAD_CONFIRMED));
    // 짧은 판은 표준편차를 판정하지 않으므로 「판단할 수 없는 것」에 표준편차가 남는다.
    assert!(html.contains(SHORT_CANNOT));
    assert!(!html.contains(NEW_CANNOT));
}

#[test]
fn spread_absent_keeps_old_texts() {
    let failed = suite(vec![
        case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
        ),
        case(
            "spread",
            "초별 값·퍼진 지연",
            CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
        ),
    ]);
    for r in [simple(), failed] {
        let html = render_html(&r);
        assert!(html.contains(OLD_CANNOT));
        for s in [
            "<dt>초별 값</dt>",
            "<dt>경계 피하기</dt>",
            "<dt>표준편차</dt>",
            "이 검사가 보지 않는다.",
            "시계가 조정되면",
            SPREAD_CONFIRMED,
            NEW_CANNOT,
        ] {
            assert!(!html.contains(s), "{s}");
        }
    }
}

#[test]
fn non_default_margin_is_stated() {
    let mut r = spread_report();
    r.edge_margin_ms = 180;
    r.edge_margin_default = false;
    let html = render_html(&r);
    assert!(html.contains("각 초의 시작에서 180ms 뒤부터 끝의 180ms 앞까지에만"));
    assert!(html.contains("초 경계 앞뒤 180ms 안에"));
    assert!(html.contains("이 실행은 기본값이 아닌 여유를 썼다."));
}

#[test]
fn spread_mismatch_has_no_confirmed_sentence() {
    let mut items = spread_items();
    items.push(in_section(count("오류 수가 다른 초", 0.0, 2.0), "초별"));
    let html = render_html(&suite(vec![spread_case_result(items)]));
    assert!(!html.contains(SPREAD_CONFIRMED));
    assert!(html.contains("<dt>초별 값</dt>"));
}

#[test]
fn second_note_under_label() {
    let mut items = spread_items();
    items.push(in_section(
        item(
            "초별 p95: 한계를 넘은 초",
            Unit::Seconds,
            0.0,
            1.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some("초 30개 · 다른 초: <b>3</b>"),
        ),
        "초별",
    ));
    let html = render_html(&suite(vec![spread_case_result(items)]));
    let line = row(&html, "초별 p95: 한계를 넘은 초");
    assert!(!line.contains("class=\"note\""), "{line}");
    let at = html.find(line).unwrap() + line.len();
    let after = &html[at..];
    let after = after.strip_prefix("</tr>\n    ").unwrap_or(after);
    assert!(after.starts_with("<tr class=\"note-row"), "{after}");
    let note_row = &after[..after.find("</tr>").unwrap()];
    assert!(
        note_row.contains("<div class=\"note\">초 30개 · 다른 초: &lt;b&gt;3&lt;/b&gt;</div></td>"),
        "{note_row}"
    );
    assert!(!html.contains("<b>3</b>"));
    assert!(!html.contains("td .note"));
    // 불일치 줄은 항목 줄과 덧말 줄 둘 다 붉은 바탕이다.
    assert!(html.contains("<tr class=\"fail has-note\"><td>초별 p95: 한계를 넘은 초</td>"));
    assert!(
        note_row.starts_with("<tr class=\"note-row fail\">"),
        "{note_row}"
    );
}

#[test]
fn second_note_stays_with_its_row_in_print() {
    let html = render_html(&spread_report());
    let print = &html[html.find("@media print").unwrap()..];
    assert!(print.contains("tr.has-note { break-after:avoid; }"));
}

#[test]
fn second_note_row_spans_all_columns() {
    let html = render_html(&spread_report());
    let head = html.find("<tr><th>항목</th>").unwrap();
    let head_row = &html[head..head + html[head..].find("</tr>").unwrap()];
    let columns = head_row.matches("<th").count();
    assert!(columns > 1);
    let note_row = html.find("<tr class=\"note-row").unwrap();
    let td = &html[note_row..note_row + html[note_row..].find("</tr>").unwrap()];
    assert!(td.contains(&format!("<td colspan=\"{columns}\">")), "{td}");
}

#[test]
fn note_markup_only_in_seconds_section() {
    for section in [None, Some("구조")] {
        let mut i = item(
            "표시 시험",
            Unit::Micros,
            100.0,
            110.0,
            Some(-1.0),
            Some(50.0),
            Verdict::Match,
            Some("글 하나"),
        );
        i.section = section.map(str::to_string);
        let html = render_html(&suite(vec![case(
            "fixed",
            "고정 지연",
            CaseOutcome::Compared(vec![i]),
        )]));
        let line = row(&html, "표시 시험");
        assert!(
            !line.contains("<div class=\"note\">"),
            "{section:?}: {line}"
        );
    }
}

#[test]
fn only_run_is_stated() {
    let mut r = spread_report();
    assert!(!render_html(&r).contains("하나만 돌렸다"));
    assert_eq!(raw_json(&r)["only"], Value::Null);
    r.only = Some("spread".to_string());
    let html = render_html(&r);
    assert!(html.contains("<dt>돌린 시험</dt>"));
    assert!(html.contains("이 실행은 묶음 가운데 시험 spread 하나만 돌렸다."));
    assert_eq!(raw_json(&r)["only"], json!("spread"));
}

#[test]
fn raw_json_has_edge_margin() {
    let mut r = spread_report();
    let v = raw_json(&r);
    assert_eq!(v["edge_margin_ms"], json!(10));
    assert_eq!(v["edge_margin_default"], json!(true));
    r.edge_margin_ms = 180;
    r.edge_margin_default = false;
    let v = raw_json(&r);
    assert_eq!(v["edge_margin_ms"], json!(180));
    assert_eq!(v["edge_margin_default"], json!(false));
}

/// 요약 표의 「응답 시간 최대 차이」는 판정한 줄에서만 고른다(짧은 판의 표준편차처럼 값만 싣는 줄은 뺀다).
#[test]
fn summary_latency_diff_skips_unjudged_rows() {
    let judged = item(
        "본문까지 p50",
        Unit::Micros,
        10_000.0,
        10_200.0,
        Some(-11.0),
        Some(600.0),
        Verdict::Match,
        None,
    );
    let unjudged = item(
        "본문까지 표준편차",
        Unit::Micros,
        10_000.0,
        19_000.0,
        None,
        None,
        Verdict::Match,
        Some("판정하지 않음(이 판의 판정 대상이 아님)"),
    );
    let html = render_html(&suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![judged, unjudged]),
    )]));
    // 판정한 줄의 차이는 요약 표와 상세 표에 한 번씩, 값만 싣는 줄의 차이는 상세 표에만.
    assert_eq!(html.matches("+0.200ms").count(), 2, "{html}");
    assert_eq!(html.matches("+9.000ms").count(), 1, "{html}");
}

fn steady_band(measured: f64) -> Item {
    let mut i = band_item("구간 시작", 10_100.0, 11_400.0, measured, Verdict::Match);
    i.unit = Unit::Millis;
    i.section = Some("유지 구간".to_string());
    i
}

#[test]
fn band_row_is_not_a_latency_diff() {
    let mut start = steady_band(20_000.0);
    start.verdict = Verdict::Mismatch;
    let p50 = item(
        "본문까지 p50",
        Unit::Micros,
        10_000.0,
        10_300.0,
        Some(-11.0),
        Some(600.0),
        Verdict::Match,
        None,
    );
    let html = render_html(&suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![start, p50]),
    )]));
    let summary = row(&html, "1. 고정 지연");
    assert!(summary.contains("+0.300ms"), "{summary}");
}

#[test]
fn steady_note_row_is_drawn() {
    let make = |section: Option<&str>| {
        let mut i = item(
            "기준 블록: 기대와 다른 칸",
            Unit::Count,
            0.0,
            1.0,
            Some(0.0),
            Some(0.0),
            Verdict::Mismatch,
            Some("유지 state"),
        );
        i.section = section.map(str::to_string);
        render_html(&suite(vec![case(
            "steady",
            "유지 구간 기준",
            CaseOutcome::Compared(vec![i]),
        )]))
    };
    let with = make(Some("유지 구간"));
    let at = with.find("<tr class=\"note-row").expect("덧말 줄");
    let note_row = &with[at..at + with[at..].find("</tr>").unwrap()];
    assert!(note_row.contains("유지 state"), "{note_row}");
    assert!(!make(None).contains("<tr class=\"note-row"));
}

#[test]
fn steady_note_row_is_for_count_rows_only() {
    let render = |label: &str, unit: Unit, upper: Option<f64>, note: &str, section: &str| {
        let mut i = item(
            label,
            unit,
            1_000.0,
            1_000.0,
            None,
            upper,
            Verdict::Match,
            Some(note),
        );
        i.section = Some(section.to_string());
        render_html(&suite(vec![case(
            "steady",
            "유지 구간 기준",
            CaseOutcome::Compared(vec![i]),
        )]))
    };
    let max_note = "위쪽은 판정하지 않음(새 연결 요청 포함)";
    let html = render(
        "본문까지 최대",
        Unit::Micros,
        Some(500.0),
        max_note,
        "유지 구간",
    );
    assert!(!html.contains("<tr class=\"note-row"), "{html}");

    let stdev_note = "판정하지 않음(이 판의 판정 대상이 아님)";
    let html = render(
        "본문까지 표준편차",
        Unit::Micros,
        None,
        stdev_note,
        "유지 구간",
    );
    assert!(!html.contains("<tr class=\"note-row"), "{html}");
    assert_eq!(html.matches(stdev_note).count(), 1, "{html}");

    let html = render("본문까지 p50", Unit::Micros, Some(500.0), "초 덧말", "초별");
    assert!(html.contains("<tr class=\"note-row"), "{html}");
}

#[test]
fn band_row_uses_item_unit() {
    let html = render_html(&suite(vec![case(
        "steady",
        "유지 구간 기준",
        CaseOutcome::Compared(vec![steady_band(11_000.0)]),
    )]));
    let line = row(&html, "구간 시작");
    for v in [10_100.0, 11_400.0, 11_000.0] {
        let text = fmt_value(v, Unit::Millis);
        assert!(line.contains(&text), "{text}: {line}");
    }
    for plain in ["10,100", "11,400", "11,000"] {
        assert!(line.contains(plain), "{plain}: {line}");
    }
}

#[test]
fn raw_json_carries_steady() {
    let mut with = case(
        "steady",
        "유지 구간 기준",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
    );
    with.steady = Some(json!({"start_sec": 11, "end_sec": 25, "measured_seconds": 14.0}));
    let without = case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
    );
    let raw = raw_json(&suite(vec![with, without]));
    assert_eq!(raw["cases"][0]["steady"]["start_sec"], json!(11));
    assert_eq!(raw["cases"][0]["steady"]["measured_seconds"], json!(14.0));
    assert!(raw["cases"][1].get("steady").is_none());
}

fn steady_case_result(items: Vec<Item>) -> CaseResult {
    let mut c = case("steady", "유지 구간 기준", CaseOutcome::Compared(items));
    c.seconds = Some(json!({}));
    c.steady = Some(json!({"start_sec": 11, "end_sec": 25, "measured_seconds": 14.0}));
    c
}

fn steady_items(verdict: Verdict) -> Vec<Item> {
    let mut start = steady_band(11_000.0);
    start.verdict = verdict;
    vec![
        in_section(count("요청 수", 800.0, 800.0), "유지 구간"),
        start,
    ]
}

fn over60_case_result(outcome: CaseOutcome) -> CaseResult {
    let mut c = case("over60", "60초를 넘는 응답", outcome);
    c.over60 = true;
    c
}

fn over60_items() -> Vec<Item> {
    vec![count("요청 수", 120.0, 120.0), count("잘림 표시", 1.0, 1.0)]
}

const STEADY_DEF_KEY: &str = "<dt>유지 구간 기준</dt>";
const OVER60_DEF_KEY: &str = "<dt>60초를 넘는 응답</dt>";
const STEADY_LIMIT: &str = "유지 구간 기준은 부하기 한 대로 돌린 VU 고정 run에서만 보았다.";
const STEADY_CONFIRMED: &str =
    "유지 구간 기준 리포트의 요청 수·오류 수·상태 코드별 수가 그 구간의 정답 서버 기록과 같았다.";
const OVER60_CONFIRMED: &str =
    "60초를 넘는 응답이 있는 run에서 잘림 표시가 켜지고 최대가 60초로 나왔다.";
const OVER60_NOT_JUDGED: &str = "60초를 넘는 응답의 통과·실패 판정";

#[test]
fn timeaxis_b_absent_keeps_texts() {
    let mut short = spread_report();
    short.suite = Suite::Short;
    for (r, phrase) in [(spread_report(), NEW_CANNOT), (short, SHORT_CANNOT)] {
        let html = render_html(&r);
        assert!(html.contains(phrase), "{phrase}");
        for s in [
            STEADY_DEF_KEY,
            OVER60_DEF_KEY,
            STEADY_LIMIT,
            STEADY_CONFIRMED,
            OVER60_CONFIRMED,
            "부하기 여러 대의 유지 구간",
            OVER60_NOT_JUDGED,
        ] {
            assert!(!html.contains(s), "{s}");
        }
    }
}

#[test]
fn steady_and_over60_texts() {
    let r = suite(vec![
        spread_case_result(spread_items()),
        steady_case_result(steady_items(Verdict::Match)),
        over60_case_result(CaseOutcome::Compared(over60_items())),
    ]);
    let html = render_html(&r);
    for s in [
        "초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값, 60초를 넘는 응답의 통과·실패 판정",
        STEADY_DEF_KEY,
        OVER60_DEF_KEY,
        "유지 구간을 준 run은 리포트를 run 전체 기준과 유지 구간 기준으로 따로 받아 각각 맞댄다. 유지 구간의 두 끝은 리포트가 알려 준 값을 쓰고, 정답 쪽은 응답을 내보낸 초가 그 구간에 드는 기록만 골라 건수와 응답 시간을 다시 계산한다. 두 끝이 맞는 자리인지는 「측정 초 수」와 「구간 시작」 행이 아래–위 한계로 따로 본다. 「구간 시작」의 아래 한계는 검증 도구가 run을 만들기 직전의 시각에, 위 한계는 정답 서버가 첫 요청을 읽은 시각에 1,000ms를 더한 값에 각각 상승 시간과 앞부분 버림을 더한 것이며 값은 시험의 첫 초부터 센 ms이다. 유지 구간 기준에서는 본문까지 통계만 맞댄다.",
        "Handicap은 응답 시간을 60초까지만 기록한다. 60초를 넘은 요청이 있으면 리포트에 잘림 표시가 켜지고 최대는 60초로 나온다. 이 시험에서 정답 쪽은 표본을 60초로 자른 뒤 평균·백분위·표준편차를 계산해 맞대고, 「잘림 표시」(1 = 켜짐)와 최대는 기대값과 맞댄다. 「잘림 표시가 붙은 초 수」는 리포트의 초별 값에서 잘림 표시가 붙은 초의 수를 60초 이상인 응답이 든 정답 쪽 초의 수와 맞댄다.",
        STEADY_LIMIT,
    ] {
        assert!(html.contains(s), "{s}");
    }
    let confirmed = format!("{SPREAD_CONFIRMED} {STEADY_CONFIRMED} {OVER60_CONFIRMED}");
    assert!(html.contains(&confirmed), "{confirmed}");
    assert!(!html.contains("60초를 넘는 응답, 초 경계에 걸린"));
    assert!(!html.contains("유지 구간 기준, 60초를 넘는 응답"));
}

#[test]
fn steady_only_texts() {
    let r = suite(vec![steady_case_result(steady_items(Verdict::Match))]);
    let html = render_html(&r);
    assert!(html.contains(
        "60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값"
    ));
    assert!(!html.contains(OVER60_NOT_JUDGED));
    assert!(!html.contains(OVER60_DEF_KEY));
    assert!(html.contains(STEADY_DEF_KEY));
    assert!(html.contains(STEADY_LIMIT));
    assert!(html.contains(STEADY_CONFIRMED));
    assert!(!html.contains(OVER60_CONFIRMED));

    let mut short = r;
    short.suite = Suite::Short;
    let html = render_html(&short);
    assert!(html.contains(
        "표준편차, 60초를 넘는 응답, 초 경계에 걸린 요청의 초 배정, 부하기 여러 대의 유지 구간, 스텝별 초별 값"
    ));
    assert!(!html.contains("유지 구간 기준·표준편차"));
}

#[test]
fn over60_skipped_or_failed_keeps_phrase() {
    for outcome in [
        CaseOutcome::Skipped("붙기 방식".to_string()),
        CaseOutcome::ExecFailed("run이 failed로 끝남".to_string()),
    ] {
        let r = suite(vec![
            spread_case_result(spread_items()),
            over60_case_result(outcome),
        ]);
        let html = render_html(&r);
        assert!(html.contains(NEW_CANNOT), "{NEW_CANNOT}");
        for s in [OVER60_NOT_JUDGED, OVER60_DEF_KEY, OVER60_CONFIRMED] {
            assert!(!html.contains(s), "{s}");
        }
    }
}

#[test]
fn steady_mismatch_has_no_confirmed_sentence() {
    let r = suite(vec![steady_case_result(steady_items(Verdict::Mismatch))]);
    let html = render_html(&r);
    assert!(!html.contains(STEADY_CONFIRMED));
    assert!(html.contains(STEADY_DEF_KEY));
}

fn export_rows() -> Vec<Item> {
    use handicap_verify::exports::{compare_csv, parse_csv, unreadable_item};
    let report = serde_json::json!({
        "summary": { "count": 2, "errors": 0 },
        "steps": [{ "step_id": "01HX0000000000000000000011", "count": 2, "error_count": 0 }],
        "sample": { "default": "all" }
    });
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let good = format!("{head}01HX0000000000000000000011,2,0,,,,,,,,,\n*,2,0,,,,,,,,,\n");
    let bad = format!(
        "{head}01HX0000000000000000000011,3,0,,,,,,,,,\n<script>x</script>,1,0,,,,,,,,,\n*,2,0,,,,,,,,,\n"
    );
    let mut rows = compare_csv(
        &parse_csv(good.as_bytes()).unwrap(),
        &report,
        "",
        false,
        false,
    )
    .items;
    rows.extend(
        compare_csv(
            &parse_csv(bad.as_bytes()).unwrap(),
            &report,
            "steady",
            false,
            false,
        )
        .items,
    );
    rows.push(unreadable_item("CSV", "whole", "HTTP 404"));
    rows
}

/// 표본 보고서용: 「일치」 묶음 줄 셋, 어긋난 칸 25개인 묶음 줄 하나, 읽지 못한 파일 줄 하나.
fn sample_export_rows() -> Vec<Item> {
    use handicap_verify::exports::{compare_csv, parse_csv, unreadable_item};
    let report = serde_json::json!({
        "summary": { "count": 2, "errors": 0 },
        "steps": [{ "step_id": "01HX0000000000000000000011", "count": 2, "error_count": 0 }],
        "sample": { "default": "all" }
    });
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let good = format!("{head}01HX0000000000000000000011,2,0,,,,,,,,,\n*,2,0,,,,,,,,,\n");
    let mut bad = good.clone();
    for n in 0..25 {
        let key = if n == 0 {
            "k".repeat(64)
        } else {
            format!("extra-{n}")
        };
        bad.push_str(&format!("{key},1,0,,,,,,,,,\n"));
    }
    let compare = |text: &str, basis: &'static str| {
        compare_csv(
            &parse_csv(text.as_bytes()).unwrap(),
            &report,
            basis,
            false,
            false,
        )
        .items
    };
    let mut rows = Vec::new();
    for basis in ["", "whole", "steady"] {
        rows.extend(compare(&good, basis));
    }
    let bad_rows = compare(&bad, "");
    assert_eq!(bad_rows.len(), 1);
    assert_eq!(bad_rows[0].measured, 25.0);
    assert_eq!(bad_rows[0].details.len(), 21);
    assert_eq!(bad_rows[0].details[20], "보이지 않은 나머지 5칸");
    assert!(
        bad_rows[0].details[..20]
            .iter()
            .any(|d| d.starts_with(&"k".repeat(64)))
    );
    rows.extend(bad_rows);
    rows.push(unreadable_item("CSV", "whole", "HTTP 404"));
    rows
}

#[test]
fn sample_export_rows_shape() {
    let rows = sample_export_rows();
    assert_eq!(rows.len(), 5);
    assert!(rows[..3].iter().all(|i| i.verdict == Verdict::Match));
}

/// 일치하는 일반 줄 하나에 `extra`를 붙인 시험 하나짜리 결과.
fn with_exports(extra: Vec<Item>) -> SuiteResult {
    let mut items = vec![count("요청 수", 2.0, 2.0)];
    items.extend(extra);
    suite(vec![case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(items),
    )])
}

#[test]
fn export_section_rows() {
    let html = render_html(&with_exports(export_rows()));
    assert!(html.contains(">내보낸 파일</td></tr>"));
    assert!(html.contains("맞댄 칸 22"));
    assert!(html.contains(
        "<div class=\"note\">01HX0000000000000000000011 · count: 파일 3, 리포트 2</div>"
    ));
    assert!(html.contains("HTTP 404"));
}

#[test]
fn export_details_are_escaped() {
    let html = render_html(&with_exports(export_rows()));
    assert!(!html.contains("<script>x</script>"));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;: 리포트에 없는 줄"));
}

#[test]
fn export_rows_in_raw_json() {
    let raw = raw_json(&with_exports(export_rows()));
    let items = raw["cases"][0]["items"].as_array().unwrap();
    let good = items
        .iter()
        .find(|i| i["label"] == "CSV · 스텝 표와 전체 줄")
        .unwrap();
    assert_eq!(good["cells"], 22);
    assert_eq!(good["details"], serde_json::json!([]));
    let bad = items
        .iter()
        .find(|i| i["label"] == "유지 구간 기준 CSV · 스텝 표와 전체 줄")
        .unwrap();
    assert_eq!(bad["details"].as_array().unwrap().len(), 2);
    // 내보낸 파일 줄이 아닌 줄에는 cells가 null, details가 빈 배열이다.
    assert!(items[0].as_object().unwrap().contains_key("cells"));
    assert_eq!(items[0]["cells"], serde_json::Value::Null);
    assert_eq!(items[0]["details"], serde_json::json!([]));
}

#[test]
fn export_texts() {
    let with = render_html(&with_exports(export_rows()));
    assert!(with.contains("<dt>내보낸 파일</dt>"));
    assert!(with.contains("시험마다 그 run의 CSV와 XLSX를 내려받아 같은 기준의 리포트 값과 칸 하나하나 맞댄다. 허용 폭은 없다. 행 하나는 파일의 한 묶음(XLSX는 시트 하나)이고 값은 어긋난 칸 수이다. 리포트에 있는 줄이 파일에 없거나 리포트에 없는 줄이 파일에 있어도 어긋난 칸으로 센다. XLSX는 숫자 칸의 값이 리포트 값과 비트까지 같아야 하고, 숫자여야 할 칸에 글자가 들어 있으면 어긋난 칸이다. 「시트 구성」 행은 있어야 하는 시트와 파일의 시트 이름을 맞댄다. 계단 시트는 있고 없음만 본다. 진단 CSV와 XLSX의 진단 시트는 리포트의 진단 목록과 순서대로 줄마다 맞대며, 진단이 없는 run은 진단 CSV에 머리글만 있는지를 본다. 초별 값 시트의 초는 시험의 첫 초부터 센 번호로 적고, 유지 구간의 두 끝은 값 대신 리포트 값과의 차이만 적는다. 파일은 늘 그 run의 기본 표본 기준이고, 통과한 요청과 실패한 요청을 나눠 기록한 run(이 도구가 만드는 run은 모두 그렇다)에서 기본 표본은 통과한 요청이다. 맞댄 칸 하나하나는 --dump-exports를 주면 exports-&lt;시험 id&gt;.csv에 남는다."));
    assert!(with.contains("비교 내보내기·계단 내보내기·XLSX의 계단 시트·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)"));
    assert!(!with.contains("XLSX·비교 내보내기"));
    assert!(
        !with.contains(
            "CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치"
        )
    );
    let all_match = render_html(&with_exports(export_rows().into_iter().take(1).collect()));
    assert!(all_match.contains(" 내려받은 CSV·XLSX의 숫자가 리포트의 값과 같았다."));
    assert!(!all_match.contains(" 내려받은 CSV의 숫자가 리포트의 값과 같았다."));
    let without = render_html(&with_exports(Vec::new()));
    assert!(!without.contains("<dt>내보낸 파일</dt>"));
    assert!(
        without.contains(
            "CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치"
        )
    );
    assert!(!without.contains("내려받은 CSV의 숫자가"));
}

fn xlsx_fixture() -> (
    handicap_verify::xlsx_read::XBook,
    serde_json::Value,
    handicap_verify::compare::SecondFrame,
) {
    use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
    let t = |s: &str| Some(XCell::Text(s.to_string()));
    let n = |v: f64| Some(XCell::Num(v));
    let report = serde_json::json!({
        "summary": { "count": 2, "errors": 0, "rps": 1.0, "duration_seconds": 2 },
        "steps": [{ "step_id": "01HX0000000000000000000011", "count": 2, "error_count": 0 }],
        "windows": [{ "ts_second": 1_700_000_000_i64, "step_id": "01HX0000000000000000000011",
                      "count": 2, "error_count": 0, "p50_ms": 1, "p95_ms": 1, "p99_ms": 1, "capped": false }],
        "status_distribution": { "200": 2 },
        "validity": { "level": "ok", "reasons": [] },
        "sample": { "default": "all" }
    });
    let sheets = [
        (
            "Summary",
            vec![
                vec![t("count"), n(2.0)],
                vec![t("errors"), n(0.0)],
                vec![t("rps"), n(1.0)],
                vec![t("duration_seconds"), n(2.0)],
                vec![t("p50_ms")],
                vec![t("p90_ms")],
                vec![t("p95_ms")],
                vec![t("p99_ms")],
                vec![t("mean_ms")],
                vec![t("min_ms")],
                vec![t("max_ms")],
                vec![t("stdev_ms")],
                vec![t("capped")],
                vec![t("validity_level"), t("ok")],
                vec![t("validity_reason_kinds")],
                vec![t("latency_sample"), t("all")],
            ],
        ),
        (
            "Steps",
            vec![
                [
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
                ]
                .iter()
                .map(|s| t(s))
                .collect(),
                vec![t("01HX0000000000000000000011"), n(3.0), n(0.0)],
                vec![t("<script>x</script>"), n(1.0), n(0.0)],
                vec![t("*"), n(2.0), n(0.0)],
            ],
        ),
        (
            "Windows",
            vec![
                [
                    "ts_second",
                    "step_id",
                    "count",
                    "error_count",
                    "p50_ms",
                    "p95_ms",
                    "p99_ms",
                    "mean_ms",
                    "capped",
                ]
                .iter()
                .map(|s| t(s))
                .collect(),
                vec![
                    n(1_700_000_000.0),
                    t("01HX0000000000000000000011"),
                    n(2.0),
                    n(0.0),
                    n(1.0),
                    n(1.0),
                    n(9.0),
                    None,
                    Some(XCell::Bool(false)),
                ],
            ],
        ),
        (
            "Status",
            vec![vec![t("status"), t("count")], vec![t("200"), n(2.0)]],
        ),
    ];
    let book = XBook {
        names: sheets.iter().map(|(name, _)| name.to_string()).collect(),
        sheets: sheets
            .into_iter()
            .map(|(name, rows)| (name.to_string(), XSheet::from_rows(rows)))
            .collect(),
    };
    let frame = handicap_verify::compare::SecondFrame {
        base: 1_700_000_000,
        span: 1_699_999_940..=1_700_000_060,
    };
    (book, report, frame)
}

fn xlsx_rows() -> Vec<Item> {
    use handicap_verify::exports_xlsx::compare_xlsx;
    let (book, report, frame) = xlsx_fixture();
    let mut rows = compare_xlsx(&book, &report, None, Some(&frame), "", false, false).items;
    rows.push(handicap_verify::exports::unreadable_item(
        "XLSX",
        "",
        "풀린 크기가 상한을 넘음",
    ));
    rows
}

#[test]
fn xlsx_rows_render() {
    let html = render_html(&with_exports(xlsx_rows()));
    assert!(html.contains("XLSX · 시트 구성"));
    assert!(html.contains("맞댄 칸 11"));
    assert!(html.contains(
        "<div class=\"note\">01HX0000000000000000000011 · count: 파일 3, 리포트 2</div>"
    ));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;: 리포트에 없는 줄"));
    assert!(!html.contains("<script>x</script>"));
    assert!(html.contains(
        "<div class=\"note\">0초 · 01HX0000000000000000000011 · p99_ms: 파일 9, 리포트 1</div>"
    ));
    assert!(!html.contains("1700000000"));
    assert!(html.contains("XLSX · 파일을 읽지 못함"));
    assert!(html.contains("풀린 크기가 상한을 넘음"));
}

#[test]
fn xlsx_rows_in_raw_json() {
    let raw = raw_json(&with_exports(xlsx_rows()));
    let text = serde_json::to_string(&raw).unwrap();
    assert!(!text.contains("1700000000"));
    let items = raw["cases"][0]["items"].as_array().unwrap();
    let steps = items
        .iter()
        .find(|i| i["label"] == "XLSX · 스텝 시트")
        .unwrap();
    assert_eq!(steps["cells"], 22);
    assert_eq!(steps["details"].as_array().unwrap().len(), 2);
}

/// 표본 보고서용: 「일치」 XLSX 묶음 줄 넷, 어긋난 칸 25개인 요약 시트 줄 하나, 읽지 못한 파일 줄 하나.
fn sample_xlsx_rows() -> Vec<Item> {
    use handicap_verify::exports_xlsx::compare_xlsx;
    use handicap_verify::xlsx_read::{XCell, XSheet};
    let (mut book, mut plain_report, frame) = xlsx_fixture();
    // 진단이 없는 리포트(빈 목록)는 진단 시트 줄을 만들지 않는다 — 줄 넷이 모두 「일치」여야 한다.
    plain_report["insights"] = serde_json::json!([]);
    {
        let steps = book.sheets.get_mut("Steps").unwrap();
        steps.cells.insert((1, 1), XCell::Num(2.0));
        steps.cells.retain(|&(r, _), _| r != 2);
        let windows = book.sheets.get_mut("Windows").unwrap();
        windows.cells.insert((1, 6), XCell::Num(1.0));
    }
    let mut report = plain_report.clone();
    report["basis"] = serde_json::json!({
        "selected": "whole", "default": "steady", "state": "measured",
        "config": { "ramp_seconds": 1, "hold_seconds": 2, "discard_seconds": 0 },
        "window": { "start_ms": 1_700_000_001_000_i64, "end_ms": 1_700_000_003_000_i64, "measured_seconds": 2 }
    });
    report["sample"] = serde_json::json!({ "selected": "all", "default": "all" });
    report["latency_basis"] = serde_json::json!({ "selected": "body" });
    let t = |s: &str| Some(XCell::Text(s.to_string()));
    let n = |v: f64| Some(XCell::Num(v));
    let long = "k".repeat(64);
    let summary = vec![
        vec![t("count"), n(2.0)],
        vec![t("errors"), n(0.0)],
        vec![t("rps"), n(1.0)],
        vec![t("duration_seconds"), n(2.0)],
        vec![t("p50_ms")],
        vec![t("p90_ms")],
        vec![t("p95_ms")],
        vec![t("p99_ms")],
        vec![t("mean_ms")],
        vec![t("min_ms")],
        vec![t("max_ms")],
        vec![t("stdev_ms")],
        vec![t("capped")],
        vec![t("validity_level"), t(&long)],
        vec![t("validity_reason_kinds"), t("x")],
        vec![t("basis"), t("steady")],
        vec![t("basis_default"), t("whole")],
        vec![t("basis_state"), t("none")],
        vec![t("basis_ramp_seconds"), n(86.0)],
        vec![t("basis_discard_seconds"), n(85.0)],
        vec![t("basis_window_start_ms"), n(1_699_999_941_000.0)],
        vec![t("basis_window_end_ms"), n(1_699_999_943_000.0)],
        vec![t("basis_measured_seconds"), n(84.0)],
        vec![t("latency_sample"), t("passed")],
        vec![t("latency_basis"), t("headers")],
    ];
    let mut summary = summary;
    summary.extend((1..=13).map(|k| vec![t(&format!("extra-{k}")), n(1.0)]));
    let good = compare_xlsx(&book, &plain_report, None, Some(&frame), "", false, false).items;
    book.sheets
        .insert("Summary".to_string(), XSheet::from_rows(summary));
    let bad = compare_xlsx(&book, &report, None, Some(&frame), "", false, false).items;
    let mut rows: Vec<Item> = good
        .into_iter()
        .filter(|i| i.label != "XLSX · 요약 시트")
        .collect();
    let summary_row = bad
        .into_iter()
        .find(|i| i.label == "XLSX · 요약 시트")
        .unwrap();
    let labels: Vec<_> = rows.iter().map(|i| (&i.label, i.verdict)).collect();
    assert_eq!(rows.len(), 4, "{labels:?}");
    assert!(rows.iter().all(|i| i.verdict == Verdict::Match));
    assert_eq!(summary_row.measured, 25.0);
    assert_eq!(summary_row.details.len(), 21);
    assert_eq!(summary_row.details[20], "보이지 않은 나머지 5칸");
    assert!(
        summary_row.details[..20]
            .iter()
            .any(|d| d.contains(&"k".repeat(60))),
        "{:?}",
        summary_row.details
    );
    assert!(
        summary_row.details[..20]
            .iter()
            .any(|d| d.contains("basis_window_start_ms · 값: 리포트 값과의 차이 -60000ms"))
    );
    rows.push(summary_row);
    rows.push(handicap_verify::exports::unreadable_item(
        "XLSX",
        "",
        "풀린 크기가 상한을 넘음",
    ));
    rows
}

const COMPARE_DEF: &str = "같은 시나리오로 run을 둘이나 셋 만든 뒤 비교 화면의 CSV·XLSX 내보내기를 내려받아 맞댄다. run마다의 값은 그 run의 리포트 값과, 변화율은 검증 도구가 두 run의 리포트 값으로 따로 계산한 값과 글자 하나까지 같아야 한다. XLSX는 값 칸이 숫자인지, 변화 칸의 화살표·글자가 약속과 같은지까지 본다. 기준 run을 바꿔 가며 내려받으므로 같은 run 묶음에서 행이 기준마다 한 벌씩 나온다. 비교 파일은 run마다 기본 기준(유지 구간을 준 run은 유지 구간)과 기본 표본의 값을 담는다. 「기다린 갈래」 행은 그 시험이 확인하려던 경우(기준이 0인 지표, 값이 없는 칸, 한쪽 run에만 있는 스텝, 60초로 잘린 값 등)가 받은 파일에 실제로 있었는지를 세며, 값은 나오지 않은 경우의 수이다. 비교 진단 CSV는 기준 run과 무관한 파일이라 한 번만 내려받고, 비교 XLSX의 진단 시트와 함께 run마다의 리포트 진단 목록과 순서대로 맞댄다.";
const COMPARE_CONFIRMED: &str =
    "비교 화면에서 내려받은 CSV·XLSX의 run별 값과 변화율이 리포트의 값과 같았다.";

fn compare_item(label: &str, verdict: Verdict) -> Item {
    let mut i = count(
        label,
        0.0,
        if verdict == Verdict::Match { 0.0 } else { 1.0 },
    );
    i.section = Some("내보낸 파일".to_string());
    i.cells = Some(4);
    i
}

fn compare_case_result(run_ids: Vec<String>, outcome: CaseOutcome) -> CaseResult {
    let mut c = case("cmp_change", "비교 CSV의 변화율", outcome);
    c.compare = true;
    c.run_ids = run_ids;
    c.new_conn_requests = 0;
    c
}

fn compare_ok(run_ids: Vec<String>) -> CaseResult {
    compare_case_result(
        run_ids,
        CaseOutcome::Compared(vec![
            compare_item(
                "비교 CSV(기준 run 1) · 요약 지표의 run별 값",
                Verdict::Match,
            ),
            compare_item("기다린 갈래", Verdict::Match),
        ]),
    )
}

fn h4_of(html: &str, n: usize) -> String {
    let start = html
        .find(&format!("<h4 style=\"margin:16px 0 6px\">{n}. "))
        .unwrap();
    let end = start + html[start..].find("</h4>").unwrap();
    html[start..end].to_string()
}

fn exports_case() -> CaseResult {
    case(
        "fixed",
        "고정 지연",
        CaseOutcome::Compared(vec![
            count("요청 수", 2.0, 2.0),
            compare_item("CSV · 스텝 표와 전체 줄", Verdict::Match),
        ]),
    )
}

#[test]
fn compare_block_has_no_new_conn_text() {
    let html = render_html(&suite(vec![
        simple().cases.remove(0),
        compare_ok(Vec::new()),
    ]));
    assert!(h4_of(&html, 1).contains("· 새 연결 요청 20건"));
    assert!(!h4_of(&html, 2).contains("새 연결 요청"));
}

#[test]
fn compare_block_lists_run_ids() {
    let ids = vec![
        "01HAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
        "01HBBBBBBBBBBBBBBBBBBBBBBB".to_string(),
    ];
    let html = render_html(&suite(vec![compare_ok(ids)]));
    assert!(
        h4_of(&html, 1).contains("· run 01HAAAAAAAAAAAAAAAAAAAAAAA, 01HBBBBBBBBBBBBBBBBBBBBBBB")
    );
    let html = render_html(&suite(vec![compare_ok(Vec::new())]));
    assert!(!h4_of(&html, 1).contains("· run "));
}

#[test]
fn compare_definition_present_only_with_compare_cases() {
    let with = render_html(&suite(vec![exports_case(), compare_ok(Vec::new())]));
    assert!(with.contains("<dt>비교 내보내기</dt>"));
    assert!(with.contains(&format!("<dd>{COMPARE_DEF}</dd>")));
    let without = render_html(&suite(vec![exports_case()]));
    assert!(!without.contains("<dt>비교 내보내기</dt>"));
    let failed = render_html(&suite(vec![compare_case_result(
        Vec::new(),
        CaseOutcome::ExecFailed("x".to_string()),
    )]));
    assert!(!failed.contains("<dt>비교 내보내기</dt>"));
}

#[test]
fn confirmed_sentence_mentions_compare_csv() {
    let with = render_html(&suite(vec![
        simple().cases.remove(0),
        compare_ok(Vec::new()),
    ]));
    assert!(with.contains(&format!(" {COMPARE_CONFIRMED}")));
    let without = render_html(&simple());
    assert!(!without.contains(COMPARE_CONFIRMED));
}

#[test]
fn compare_only_run_says_nothing_about_single_run_files() {
    let html = render_html(&suite(vec![compare_ok(Vec::new())]));
    assert!(!html.contains("<dt>내보낸 파일</dt>"));
    assert!(!html.contains("내려받은 CSV·XLSX의 숫자가"));
    assert!(html.contains("<dt>비교 내보내기</dt>"));
    assert!(html.contains(&format!(
        "<li>이 결과로 확인된 것: {COMPARE_CONFIRMED}</li>"
    )));
    assert!(!html.contains("빠짐없이 세고"));
    assert!(
        html.contains("run 하나의 CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치, 비교 XLSX 변화 칸의 색")
    );
}

#[test]
fn compare_xlsx_rows_render() {
    use handicap_verify::exports_compare_xlsx::{BUNDLE_X_SUMMARY_CHANGES, xlsx_label};
    let label = xlsx_label(0, BUNDLE_X_SUMMARY_CHANGES);
    assert_eq!(label, "비교 XLSX(기준 run 1) · 요약 시트의 변화 글자");
    let c = compare_case_result(
        Vec::new(),
        CaseOutcome::Compared(vec![
            compare_item("기다린 갈래", Verdict::Match),
            compare_item(&label, Verdict::Match),
        ]),
    );
    let html = render_html(&suite(vec![simple().cases.remove(0), c]));
    let block_start = html.find("<h4 style=\"margin:16px 0 6px\">2. ").unwrap();
    let block = &html[block_start..];
    let sub = block.find("내보낸 파일").unwrap();
    let at = block.find(&label).unwrap();
    assert!(sub < at, "소제목 아래에 있어야 한다");
    assert!(!html[..block_start].contains(&label));
}

#[test]
fn cannot_sentence_with_compare() {
    let both = render_html(&suite(vec![exports_case(), compare_ok(Vec::new())]));
    assert!(both.contains("계단 내보내기·XLSX의 계단 시트·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 비교 XLSX 변화 칸의 색, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)"));
    assert!(!both.contains("비교 내보내기·계단"));
    assert!(!both.contains("비교 XLSX·계단"));
    let plain = render_html(&suite(vec![exports_case()]));
    assert!(plain.contains(
        "비교 내보내기·계단 내보내기·XLSX의 계단 시트·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지"
    ));
    let only_compare = render_html(&suite(vec![compare_ok(Vec::new())]));
    assert!(only_compare.contains("run 하나의 CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치, 비교 XLSX 변화 칸의 색, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지"));
    assert!(!both.contains("진단 내보내기"));
    assert!(!plain.contains("진단 내보내기"));
    assert!(!only_compare.contains("진단 내보내기"));
    assert!(!plain.contains("·XLSX의 진단"));
    let neither = render_html(&simple());
    assert!(
        neither.contains(
            "CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치"
        )
    );
}

#[test]
fn raw_json_compare_case() {
    let ids = vec![
        "01HAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
        "01HBBBBBBBBBBBBBBBBBBBBBBB".to_string(),
    ];
    let raw = raw_json(&suite(vec![simple().cases.remove(0), compare_ok(ids)]));
    let c = &raw["cases"][1];
    assert_eq!(c["compare"], true);
    assert_eq!(
        c["run_ids"],
        json!(["01HAAAAAAAAAAAAAAAAAAAAAAA", "01HBBBBBBBBBBBBBBBBBBBBBBB"])
    );
    assert!(c.get("run_id").is_none());
    assert!(raw["cases"][0].get("compare").is_none());
    assert!(raw["cases"][0].get("run_ids").is_none());
    let none = raw_json(&suite(vec![compare_ok(Vec::new())]));
    assert!(none["cases"][0].get("run_ids").is_none());
    assert_eq!(none["cases"][0]["compare"], true);
}

#[test]
fn stall_line_lists_stalled_cases() {
    let mut r = two_cases();
    assert_eq!(stall_line(&r), None);
    r.cases[0].stalls = Some(stalls(0, 0, None));
    assert_eq!(stall_line(&r), None);
    r.cases[0].stalls = Some(stalls(12_345, 7_074, None));
    r.cases[1].stalls = Some(stalls(1, 101_199, None));
    assert_eq!(
        stall_line(&r).as_deref(),
        Some("멈춤이 있었던 시험: fixed(12,345번, 가장 긴 7.074ms), steps(1번, 가장 긴 101.199ms)")
    );
}

mod tools_output {
    use super::*;
    use handicap_verify::driver::{CaseTools, ToolStatus};
    use handicap_verify::report::{largest_lines, tools_line};
    use handicap_verify::tools::{Cell, CellState, RowGroup, ToolKind, ToolRow};
    use handicap_verify::tools_run::{NOT_FOUND, RunState, ToolRun};

    fn run(kind: ToolKind, state: RunState) -> ToolRun {
        ToolRun {
            kind,
            state,
            requests: 100,
            new_conn_requests: 4,
            wake: None,
            stalls: None,
            side: None,
            log: None,
            may_still_run: false,
        }
    }

    fn value_cell(tool: ToolKind, truth: f64, measured: f64) -> Cell {
        Cell {
            tool,
            state: CellState::Value { truth, measured },
        }
    }

    fn row_of(label: &str, largest: Option<bool>) -> ToolRow {
        // 테스트 도우미만 줄 이름의 머리글자로 무리를 정한다(production은 글자로 정하지 않는다).
        let group = if label.starts_with("본문까지 ") {
            RowGroup::Body
        } else if label.starts_with("헤더까지 ") {
            RowGroup::Header
        } else {
            RowGroup::Count
        };
        ToolRow {
            label: label.to_string(),
            group,
            unit: Unit::Micros,
            cells: vec![
                value_cell(ToolKind::Handicap, 1_000.0, 1_412.0),
                value_cell(ToolKind::K6, 1_000.0, 1_035.0),
            ],
            handicap_largest: largest,
        }
    }

    fn tools_case(
        id: &'static str,
        handicap: RunState,
        k6: RunState,
        rows: Vec<ToolRow>,
    ) -> CaseResult {
        let mut c = case(
            id,
            "고정 지연",
            CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
        );
        c.tools = Some(CaseTools {
            order: vec![ToolKind::K6, ToolKind::Handicap],
            runs: vec![run(ToolKind::K6, k6), run(ToolKind::Handicap, handicap)],
            rows,
            open_model: false,
        });
        c
    }

    fn tools_suite(cases: Vec<CaseResult>, status: ToolStatus) -> SuiteResult {
        let mut r = suite(cases);
        r.suite = Suite::Tools;
        r.tools = vec![status];
        r
    }

    fn k6_ran() -> ToolStatus {
        ToolStatus {
            kind: ToolKind::K6,
            version: Some("2.4.0".to_string()),
            skipped: None,
        }
    }

    fn k6_missing() -> ToolStatus {
        ToolStatus {
            kind: ToolKind::K6,
            version: None,
            skipped: Some(NOT_FOUND),
        }
    }

    fn two_tool_cases() -> Vec<CaseResult> {
        let mut na = row_of("본문까지 p50", None);
        na.cells[1].state = CellState::NotApplicable;
        vec![
            tools_case(
                "fixed",
                RunState::Ran,
                RunState::Ran,
                vec![row_of("본문까지 p99", Some(true)), na],
            ),
            tools_case(
                "spread",
                RunState::Ran,
                RunState::Failed("종료 코드 7".to_string()),
                vec![],
            ),
        ]
    }

    #[test]
    fn raw_json_tools_shape() {
        let raw = raw_json(&tools_suite(two_tool_cases(), k6_ran()));
        assert_eq!(
            raw["tools"],
            json!([{"name": "k6", "state": "ran", "version": "2.4.0", "reason": null}])
        );
        let t = &raw["cases"][0]["tools"];
        assert_eq!(t["order"], json!(["k6", "handicap"]));
        assert_eq!(t["runs"][0]["name"], "k6");
        assert_eq!(t["runs"][0]["state"], "ran");
        assert_eq!(t["runs"][0]["reason"], Value::Null);
        assert_eq!(t["runs"][0]["requests"], 100);
        assert_eq!(t["runs"][0]["new_conn_requests"], 4);
        assert_eq!(t["runs"][0]["wake_delay"], Value::Null);
        let rows = &t["rows"];
        assert_eq!(rows[0]["label"], "본문까지 p99");
        assert_eq!(rows[0]["unit"], "micros");
        assert_eq!(rows[0]["handicap_largest"], true);
        assert_eq!(rows[0]["cells"][0]["tool"], "handicap");
        assert_eq!(rows[0]["cells"][0]["state"], "value");
        assert_eq!(rows[0]["cells"][0]["truth"], 1_000.0);
        assert_eq!(rows[0]["cells"][0]["measured"], 1_412.0);
        assert_eq!(rows[0]["cells"][0]["diff"], 412.0);
        assert_eq!(rows[0]["cells"][1]["diff"], 35.0);
        assert_eq!(rows[1]["handicap_largest"], Value::Null);
        let keys = |v: &Value| -> Vec<String> {
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(
            keys(&rows[0]),
            ["cells", "handicap_largest", "label", "unit"]
        );
        assert_eq!(keys(t), ["order", "rows", "runs"]);
        let na = &rows[1]["cells"][1];
        assert_eq!(na["state"], "not_applicable");
        assert_eq!(na["truth"], Value::Null);
        assert_eq!(na["measured"], Value::Null);
        assert_eq!(na["diff"], Value::Null);
        let failed = &raw["cases"][1]["tools"]["runs"][0];
        assert_eq!(failed["state"], "failed");
        assert_eq!(failed["reason"], "종료 코드 7");
    }

    #[test]
    fn raw_json_tools_wake_delay_and_skipped() {
        let mut cases = two_tool_cases();
        let tools = cases[0].tools.as_mut().unwrap();
        tools.runs[0].wake = Some(WakeDelay {
            n: 10,
            p50_us: 1,
            p99_us: 2,
            p999_us: 3,
            max_us: 4,
        });
        tools.runs[0].stalls = Some(Stalls {
            limit_us: 5_000,
            count: 2,
            max_us: 9_000,
            numbered: None,
        });
        tools.runs[1].state = RunState::Skipped("사유".to_string());
        let raw = raw_json(&tools_suite(cases, k6_missing()));
        assert_eq!(
            raw["tools"],
            json!([{"name": "k6", "state": "skipped", "version": null, "reason": NOT_FOUND}])
        );
        let w = &raw["cases"][0]["tools"]["runs"][0]["wake_delay"];
        assert_eq!(w["samples"], 10);
        assert_eq!(w["p999_us"], 3);
        assert_eq!(w["stalls"], json!({"count": 2, "max_us": 9_000}));
        assert_eq!(raw["cases"][0]["tools"]["runs"][1]["state"], "skipped");
    }

    fn has_key(v: &Value, key: &str) -> bool {
        match v {
            Value::Object(m) => m.contains_key(key) || m.values().any(|x| has_key(x, key)),
            Value::Array(a) => a.iter().any(|x| has_key(x, key)),
            _ => false,
        }
    }

    #[test]
    fn raw_json_of_other_suites_has_no_tools_key() {
        let raw = raw_json(&simple());
        assert!(!has_key(&raw, "tools"));
    }

    #[test]
    fn tools_line_variants() {
        let r = tools_suite(two_tool_cases(), k6_ran());
        assert_eq!(
            tools_line(&r).unwrap(),
            "도구 견주기: k6 2.4.0 · Handicap의 차이가 가장 큰 줄 1개 · (도구, 시험) 실행 실패 1건"
        );

        let mut r = tools_suite(two_tool_cases(), k6_ran());
        r.cases.push(tools_case(
            "x",
            RunState::Failed("종료 코드 1".to_string()),
            RunState::Ran,
            vec![],
        ));
        assert!(
            tools_line(&r)
                .unwrap()
                .ends_with("(도구, 시험) 실행 실패 2건")
        );
        r.cases.push(tools_case(
            "y",
            RunState::Skipped("사유".to_string()),
            RunState::Ran,
            vec![],
        ));
        assert!(
            tools_line(&r)
                .unwrap()
                .ends_with("(도구, 시험) 실행 실패 2건")
        );

        let r = tools_suite(
            vec![tools_case(
                "fixed",
                RunState::Ran,
                RunState::Skipped(NOT_FOUND.to_string()),
                vec![row_of("본문까지 p99", None)],
            )],
            k6_missing(),
        );
        assert_eq!(
            tools_line(&r).unwrap(),
            "도구 견주기: k6 돌리지 않음(PATH에서 찾지 못함) · Handicap의 차이가 가장 큰 줄: 견줄 수 없음 · (도구, 시험) 실행 실패 0건"
        );
        assert_eq!(tools_line(&simple()), None);
    }

    #[test]
    fn largest_lines_one_line() {
        let r = tools_suite(two_tool_cases(), k6_ran());
        assert_eq!(
            largest_lines(&r),
            vec![format!(
                "  fixed · 본문까지 p99 · Handicap {} · k6 {}",
                fmt_diff(412.0, Unit::Micros),
                fmt_diff(35.0, Unit::Micros)
            )]
        );
        assert!(largest_lines(&simple()).is_empty());
    }

    fn jmeter_ran() -> ToolStatus {
        ToolStatus {
            kind: ToolKind::JMeter,
            version: Some("5.6.3".to_string()),
            skipped: None,
        }
    }

    fn jmeter_missing() -> ToolStatus {
        ToolStatus {
            kind: ToolKind::JMeter,
            version: None,
            skipped: Some(NOT_FOUND),
        }
    }

    fn with_tools(mut r: SuiteResult, tools: Vec<ToolStatus>) -> SuiteResult {
        r.tools = tools;
        r
    }

    fn row_with_jmeter(label: &str, largest: Option<bool>, jmeter: CellState) -> ToolRow {
        let mut row = row_of(label, largest);
        row.cells.push(Cell {
            tool: ToolKind::JMeter,
            state: jmeter,
        });
        row
    }

    #[test]
    fn tools_line_lists_every_tool() {
        let r = with_tools(
            tools_suite(two_tool_cases(), k6_ran()),
            vec![k6_ran(), jmeter_ran()],
        );
        assert!(
            tools_line(&r)
                .unwrap()
                .starts_with("도구 견주기: k6 2.4.0, JMeter 5.6.3 · "),
            "{}",
            tools_line(&r).unwrap()
        );
        let r = with_tools(
            tools_suite(two_tool_cases(), k6_ran()),
            vec![k6_ran(), jmeter_missing()],
        );
        assert!(
            tools_line(&r)
                .unwrap()
                .starts_with("도구 견주기: k6 2.4.0, JMeter 돌리지 않음(PATH에서 찾지 못함) · "),
            "{}",
            tools_line(&r).unwrap()
        );
    }

    #[test]
    fn raw_json_carries_the_jmeter_cells() {
        let rows = vec![
            row_with_jmeter("헤더까지 p50", None, CellState::NotApplicable),
            row_with_jmeter(
                "본문까지 p50",
                Some(true),
                CellState::Value {
                    truth: 1_000.0,
                    measured: 1_300.0,
                },
            ),
        ];
        let r = with_tools(
            tools_suite(
                vec![tools_case("fixed", RunState::Ran, RunState::Ran, rows)],
                k6_ran(),
            ),
            vec![k6_ran(), jmeter_ran()],
        );
        let raw = raw_json(&r);
        assert_eq!(
            raw["tools"],
            json!([
                {"name": "k6", "state": "ran", "version": "2.4.0", "reason": null},
                {"name": "jmeter", "state": "ran", "version": "5.6.3", "reason": null}
            ])
        );
        let rows = &raw["cases"][0]["tools"]["rows"];
        let header = &rows[0]["cells"][2];
        assert_eq!(header["tool"], "jmeter");
        assert_eq!(header["state"], "not_applicable");
        assert_eq!(header["truth"], Value::Null);
        assert_eq!(header["measured"], Value::Null);
        assert_eq!(header["diff"], Value::Null);
        let body = &rows[1]["cells"][2];
        assert_eq!(body["tool"], "jmeter");
        assert_eq!(body["state"], "value");
        assert_eq!(body["truth"], 1_000.0);
        assert_eq!(body["measured"], 1_300.0);
        assert_eq!(body["diff"], 300.0);
    }

    #[test]
    fn largest_lines_name_every_tool_with_a_value() {
        let rows = vec![row_with_jmeter(
            "본문까지 p99",
            Some(true),
            CellState::Value {
                truth: 1_000.0,
                measured: 1_300.0,
            },
        )];
        let r = with_tools(
            tools_suite(
                vec![tools_case("fixed", RunState::Ran, RunState::Ran, rows)],
                k6_ran(),
            ),
            vec![k6_ran(), jmeter_ran()],
        );
        assert_eq!(
            largest_lines(&r),
            vec![format!(
                "  fixed · 본문까지 p99 · Handicap {} · k6 {} · JMeter {}",
                fmt_diff(412.0, Unit::Micros),
                fmt_diff(35.0, Unit::Micros),
                fmt_diff(300.0, Unit::Micros)
            )]
        );
    }

    #[test]
    fn largest_lines_are_capped_at_20() {
        let rows: Vec<ToolRow> = (0..23)
            .map(|i| row_of(&format!("줄 {i}"), Some(true)))
            .collect();
        let r = tools_suite(
            vec![tools_case("fixed", RunState::Ran, RunState::Ran, rows)],
            k6_ran(),
        );
        let lines = largest_lines(&r);
        assert_eq!(lines.len(), 21);
        assert!(lines[0].contains("줄 0"));
        assert!(lines[19].contains("줄 19"));
        assert_eq!(lines[20], "  … 그 밖 3줄");
        let rows: Vec<ToolRow> = (0..20)
            .map(|i| row_of(&format!("줄 {i}"), Some(true)))
            .collect();
        let r = tools_suite(
            vec![tools_case("fixed", RunState::Ran, RunState::Ran, rows)],
            k6_ran(),
        );
        assert_eq!(largest_lines(&r).len(), 20);
    }

    #[test]
    fn exit_code_rules() {
        let r = tools_suite(
            vec![tools_case(
                "fixed",
                RunState::Ran,
                RunState::Skipped(NOT_FOUND.to_string()),
                vec![],
            )],
            k6_missing(),
        );
        assert!(all_pass(&r));
        let r = tools_suite(
            vec![tools_case(
                "fixed",
                RunState::Ran,
                RunState::Failed("종료 코드 7".to_string()),
                vec![],
            )],
            k6_ran(),
        );
        assert!(!all_pass(&r));
        let r = tools_suite(
            vec![tools_case(
                "fixed",
                RunState::Ran,
                RunState::Ran,
                vec![row_of("본문까지 p99", Some(true))],
            )],
            k6_ran(),
        );
        assert!(all_pass(&r));
    }

    #[test]
    fn tools_report_text() {
        let r = tools_suite(two_tool_cases(), k6_ran());
        let html = render_html(&r);
        assert!(html.contains("도구 견주기 판"));
        assert!(!html.contains("다른 도구와의 나란한 비교"));
        let full = render_html(&simple());
        assert!(full.contains("다른 도구와의 나란한 비교"));
        assert!(!full.contains("raw.json의 tools"));
    }

    #[test]
    fn tools_report_has_summary_and_definitions() {
        let r = tools_suite(two_tool_cases(), k6_ran());
        let html = render_html(&r);
        let pos: Vec<usize> = [
            "<h3>도구 견주기 요약</h3>",
            "<h3>시험별 요약</h3>",
            "<h3>시험별 상세</h3>",
            "<h3>도구별 응답 시간의 정의</h3>",
            "<h3>측정 정의</h3>",
        ]
        .iter()
        .map(|h| html.find(h).unwrap_or_else(|| panic!("{h} 없음")))
        .collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
        assert!(html.contains("<div class=\"big\">1 / 1줄</div>"));
        assert!(html.contains("<th class=\"l\">k6 2.4.0</th>"));
        assert!(html.contains("<code>http_req_waiting</code>"));
        assert!(html.contains(
            "도구 견주기에서 이 결과만으로 판단할 수 없는 것: 한 PC에서 한 번 돌린 결과다"
        ));
        assert!(html.contains("헤더까지 = 요청을 다 읽은 때부터 응답 머리를 쓰기 직전까지"));
        assert!(!html.contains("응답 머리까지 ="));
        assert!(!html.contains("raw.json의 tools"));
        assert!(!html.contains(&tools_line(&r).unwrap()));
    }

    #[test]
    fn tools_summary_counts_runs_per_tool() {
        // two_tool_cases: fixed = 둘 다 돌림, spread = Handicap 돌림 · k6 실행 실패
        let r = tools_suite(two_tool_cases(), k6_ran());
        let html = render_html(&r);
        assert!(
            html.contains(
                "<tr><td>Handicap</td><td class=\"l\">0.19.0</td><td>2</td><td>0</td></tr>"
            )
        );
        assert!(
            html.contains("<tr><td>k6</td><td class=\"l\">2.4.0</td><td>1</td><td>1</td></tr>")
        );
        assert!(
            tools_line(&r)
                .unwrap()
                .ends_with("(도구, 시험) 실행 실패 1건")
        );
    }

    #[test]
    fn tools_summary_without_any_other_tool() {
        let mut cases = two_tool_cases();
        for c in &mut cases {
            let t = c.tools.as_mut().unwrap();
            t.runs.retain(|run| run.kind == ToolKind::Handicap);
            t.order.retain(|k| *k == ToolKind::Handicap);
            for row in &mut t.rows {
                row.cells.retain(|cell| cell.tool == ToolKind::Handicap);
                row.handicap_largest = None;
            }
        }
        let r = with_tools(
            tools_suite(cases, k6_missing()),
            vec![k6_missing(), jmeter_missing()],
        );
        let html = render_html(&r);
        assert!(html.contains("<div class=\"big\">견줄 수 없음</div>"));
        assert!(html.contains(
            "견줄 수 있는 줄이 없어 Handicap의 차이가 가장 큰 줄을 따지지 않았다(돌리기로 한 도구가 모두 끝까지 돈 시험의 줄만 따진다)."
        ));
        assert_eq!(
            html.matches("<span class=\"chip skip\">돌리지 않음</span> PATH에서 찾지 못함")
                .count(),
            2
        );
        assert!(html.contains("<th class=\"l\">k6 (돌리지 않음)</th>"));
        assert!(html.contains("<th class=\"l\">JMeter (돌리지 않음)</th>"));
    }

    #[test]
    fn tools_summary_escapes_version() {
        let status = ToolStatus {
            kind: ToolKind::K6,
            version: Some("<b>&".to_string()),
            skipped: None,
        };
        let html = render_html(&tools_suite(two_tool_cases(), status));
        assert!(html.contains("<tr><td>k6</td><td class=\"l\">&lt;b&gt;&amp;</td>"));
        assert!(html.contains("<th class=\"l\">k6 &lt;b&gt;&amp;</th>"));
        assert!(!html.contains("<b>&"));
    }

    fn tools_block(html: &str, n: usize) -> &str {
        let from = html.find("<h3>도구 견주기 — 시험별</h3>").unwrap();
        let rest = &html[from..];
        let start = rest.find(&format!("<h4 class=\"tools\">{n}. ")).unwrap();
        let end = rest[start + 4..].find("<h4 class=\"tools\">").map_or_else(
            || rest.find("<h3>측정 정의</h3>").unwrap(),
            |e| start + 4 + e,
        );
        &rest[start..end]
    }

    #[test]
    fn tools_case_table_shows_three_tool_columns() {
        let html = render_html(&tools_suite(two_tool_cases(), k6_ran()));
        let b = tools_block(&html, 1);
        assert!(b.contains("<p class=\"note\">돈 차례: k6 → Handicap</p>"));
        assert!(b.contains(
            "<tr><th>줄</th><th>Handicap</th><th>k6</th><th>JMeter</th><th>표시</th></tr>"
        ));
        assert!(b.contains(
            "<tr class=\"sub\"><td colspan=\"5\">응답 시간 — 본문을 다 받을 때까지</td></tr>"
        ));
        // row_of: Handicap 1,000 → 1,412µs, k6 1,000 → 1,035µs
        assert!(b.contains("<tr class=\"mk\"><td>p99</td><td><b>+0.412ms</b><br><span class=\"meta\">1.000ms → 1.412ms</span></td><td><b>+0.035ms</b><br><span class=\"meta\">1.000ms → 1.035ms</span></td><td class=\"na\">—</td><td><span class=\"chip big\">가장 큼</span></td></tr>"));
        // 둘째 줄: k6 해당 없음, 표시 None
        assert!(b.contains("<td class=\"na\">해당 없음</td><td class=\"na\">—</td><td><span class=\"meta\">견줄 수 없음</span></td></tr>"));
        assert!(!b.contains("일치") && !b.contains("불일치"));
        assert!(html.contains("차이보다 크다(응답 시간 줄은 정해 둔 여유를 넘게)."));
    }

    #[test]
    fn tools_case_table_shows_failed_run_and_no_rows() {
        // production(`case_tools`)에서는 Handicap이 돌았으면 줄이 생긴다 — 줄이 없는 시험은 둘 다 못 돈 시험이다.
        let mut cases = two_tool_cases();
        cases[1].tools.as_mut().unwrap().runs[1].state =
            RunState::Failed("종료 코드 9".to_string());
        let html = render_html(&tools_suite(cases, k6_ran()));
        let b = tools_block(&html, 2);
        assert!(b.contains("<td>k6</td><td>1번째</td><td colspan=\"3\" class=\"l\"><span class=\"chip bad\">실행 실패</span> <span class=\"meta\">종료 코드 7</span></td>"));
        assert!(b.contains("<td>Handicap</td><td>2번째</td><td colspan=\"3\" class=\"l\"><span class=\"chip bad\">실행 실패</span> <span class=\"meta\">종료 코드 9</span></td>"));
        let b1 = tools_block(&html, 1);
        assert!(b1.contains(
            "<td>Handicap</td><td>2번째</td><td>100</td><td>4</td><td class=\"l\">재지 않음</td>"
        ));
        assert!(b.contains("이 시험에서 끝까지 돈 도구가 없어 견줄 줄이 없다."));
    }

    #[test]
    fn tools_run_line_shows_wake_delay_busy_and_stalls() {
        let mut cases = two_tool_cases();
        let limit = busy_p999_us("macos").expect("macOS는 실측이 있다");
        let t = cases[0].tools.as_mut().unwrap();
        t.runs[0].requests = 1_234_567;
        t.runs[0].wake = Some(WakeDelay {
            n: 1,
            p50_us: 1,
            p99_us: 1,
            p999_us: limit + 1,
            max_us: 9_000,
        });
        t.runs[0].stalls = Some(Stalls {
            limit_us: 5_000,
            count: 3,
            max_us: 123_456,
            numbered: None,
        });
        let mut r = tools_suite(cases, k6_ran());
        r.os = "macos";
        let b_html = render_html(&r);
        let b = tools_block(&b_html, 1);
        assert!(b.contains("<td>1,234,567</td>"));
        assert!(b.contains(" · PC가 바빴다 · 멈춤 3번(가장 긴 123.456ms)</td>"));
    }

    #[test]
    fn open_model_note_only_with_jmeter_on_rate_case() {
        let mut cases = two_tool_cases();
        cases[0].tools.as_mut().unwrap().open_model = true;
        let html = render_html(&tools_suite(cases, k6_ran()));
        assert!(
            !html.contains("이 시험의 JMeter는 조건이 다르다"),
            "JMeter가 돌지 않은 시험에는 없다"
        );
        // 같은 시험에 JMeter 실행을 더하면 덧말이 나온다(블록 1에만).
        let mut cases = two_tool_cases();
        let t = cases[0].tools.as_mut().unwrap();
        t.open_model = true;
        t.order.push(ToolKind::JMeter);
        t.runs.push(run(ToolKind::JMeter, RunState::Ran));
        let html = render_html(&tools_suite(cases, k6_ran()));
        assert!(tools_block(&html, 1).contains(
            "<p class=\"pcnote\">이 시험의 JMeter는 조건이 다르다: 요청마다 새 연결을 맺고"
        ));
        assert!(!tools_block(&html, 2).contains("조건이 다르다"));
        // JMeter 실행이 Skipped면 덧말이 없다.
        let mut cases = two_tool_cases();
        let t = cases[0].tools.as_mut().unwrap();
        t.open_model = true;
        t.order.push(ToolKind::JMeter);
        t.runs
            .push(run(ToolKind::JMeter, RunState::Skipped("사유".to_string())));
        let html = render_html(&tools_suite(cases, k6_ran()));
        assert!(!html.contains("이 시험의 JMeter는 조건이 다르다"));
    }

    #[test]
    fn failed_tool_column_is_dash_and_others_keep_values() {
        // k6가 실행 실패해 칸이 없고 Handicap의 값만 있는 줄(Review Focus 1·2).
        let mut cases = two_tool_cases();
        let t = cases[0].tools.as_mut().unwrap();
        t.runs[0].state = RunState::Failed("종료 코드 7".to_string());
        for row in &mut t.rows {
            row.cells.retain(|cell| cell.tool == ToolKind::Handicap);
            row.handicap_largest = None;
        }
        let html = render_html(&tools_suite(cases, k6_ran()));
        let b = tools_block(&html, 1);
        assert!(b.contains("<tr><td>p99</td><td><b>+0.412ms</b><br><span class=\"meta\">1.000ms → 1.412ms</span></td><td class=\"na\">—</td><td class=\"na\">—</td><td><span class=\"meta\">견줄 수 없음</span></td></tr>"));
        assert!(!b.contains("class=\"mk\""));
    }

    #[test]
    fn tools_case_table_escapes_reason() {
        let mut cases = two_tool_cases();
        cases[1].tools.as_mut().unwrap().runs[0].state = RunState::Failed("<script>&".to_string());
        let html = render_html(&tools_suite(cases, k6_ran()));
        assert!(html.contains("&lt;script&gt;&amp;"));
        assert!(!html.contains("<script>&"));
    }

    #[test]
    fn summary_failed_column_sums_to_tools_line_count() {
        // 실행 실패 (도구, 시험) 셋: two_tool_cases의 k6 하나 + 아래 시험의 Handicap·k6.
        let mut r = tools_suite(two_tool_cases(), k6_ran());
        r.cases.push(tools_case(
            "x",
            RunState::Failed("종료 코드 1".to_string()),
            RunState::Failed("종료 코드 2".to_string()),
            vec![],
        ));
        let html = render_html(&r);
        let failed_of = |title: &str| -> usize {
            let at = html.find(&format!("<tr><td>{title}</td>")).unwrap();
            let line = &html[at..at + html[at..].find("</tr>").unwrap()];
            line.rsplit("<td>")
                .next()
                .unwrap()
                .trim_end_matches("</td>")
                .parse()
                .unwrap()
        };
        let sum: usize = ["Handicap", "k6", "JMeter"]
            .iter()
            .map(|t| failed_of(t))
            .sum();
        assert_eq!(sum, 3);
        assert!(
            tools_line(&r)
                .unwrap()
                .ends_with("(도구, 시험) 실행 실패 3건")
        );
    }

    #[test]
    fn handicap_version_is_escaped_in_summary_and_defs() {
        let mut r = tools_suite(two_tool_cases(), k6_ran());
        r.version = "<i>&".to_string();
        let html = render_html(&r);
        assert!(html.contains("<tr><td>Handicap</td><td class=\"l\">&lt;i&gt;&amp;</td>"));
        assert!(html.contains("<th class=\"l\">Handicap &lt;i&gt;&amp;</th>"));
        assert!(!html.contains("<i>&"));
    }

    #[test]
    fn short_and_print_suites_carry_no_tools_markup() {
        for kind in [Suite::Full, Suite::Short, Suite::Print] {
            let mut r = simple();
            r.suite = kind;
            let html = render_html(&r);
            for needle in [
                "table.ta",
                "verdict.tools",
                "도구 견주기 요약",
                "도구별 응답 시간의 정의",
                "도구 견주기 — 시험별",
                "h4.tools",
                "<h4 class=\"tools\">",
                "도구 견주기에서 이 결과만으로 판단할 수 없는 것",
            ] {
                assert!(!html.contains(needle), "{kind:?} {needle}");
            }
        }
    }

    /// 도구 견주기 보고서의 극단 표본을 쓴다: `VERIFY_SAMPLE_OUT=<폴더> cargo test -p handicap-verify --test report_test -- --ignored`.
    #[test]
    #[ignore]
    fn write_extreme_tools_sample() {
        let longest = "헤더 10ms 뒤 본문 1MiB를 300ms에 걸쳐 나눠 보내는 응답을 VU 10개가 30초 동안 연속으로 받는 조건 · 새 연결 요청이 섞이는 모든 경우를 포함한 아주 긴 조건 설명 글".to_string();
        let three = [ToolKind::K6, ToolKind::JMeter, ToolKind::Handicap];
        let sample_row = |label: &str,
                          group: RowGroup,
                          unit: Unit,
                          values: [(f64, f64); 3],
                          largest: Option<bool>| ToolRow {
            label: label.to_string(),
            group,
            unit,
            cells: three
                .iter()
                .zip(values)
                .map(|(tool, (truth, measured))| value_cell(*tool, truth, measured))
                .collect(),
            handicap_largest: largest,
        };
        let sample_case = |id: &'static str,
                           title: &'static str,
                           states: [RunState; 3],
                           rows: Vec<ToolRow>,
                           open_model: bool| {
            let mut c = case(
                id,
                title,
                CaseOutcome::Compared(vec![count("요청 수", 10.0, 10.0)]),
            );
            c.condition = longest.clone();
            let runs: Vec<ToolRun> = three
                .iter()
                .zip(states)
                .map(|(k, st)| run(*k, st))
                .collect();
            c.tools = Some(CaseTools {
                order: three.to_vec(),
                runs,
                rows,
                open_model,
            });
            c
        };
        let ran = || [RunState::Ran, RunState::Ran, RunState::Ran];

        // 1. 도착 수 고정: 건수 · 상태 코드 · 응답 없음 · 본문까지 일곱 · 헤더까지 일곱(JMeter 해당 없음).
        let body_labels = ["최소", "p50", "p90", "p95", "p99", "p99.9", "최대"];
        let mut rows = vec![
            sample_row(
                "요청 수",
                RowGroup::Count,
                Unit::Count,
                [(1_200.0, 1_200.0), (1_200.0, 1_198.0), (1_200.0, 1_200.0)],
                None,
            ),
            sample_row(
                "상태 코드 200",
                RowGroup::Count,
                Unit::Count,
                [(1_198.0, 1_198.0), (1_198.0, 1_196.0), (1_198.0, 1_198.0)],
                None,
            ),
            sample_row(
                "응답 없음(상태 0)",
                RowGroup::Count,
                Unit::Count,
                [(2.0, 2.0), (2.0, 2.0), (2.0, 2.0)],
                None,
            ),
        ];
        for l in body_labels {
            rows.push(sample_row(
                &format!("본문까지 {l}"),
                RowGroup::Body,
                Unit::Micros,
                [
                    (20_100.0, 20_380.0),
                    (20_100.0, 20_900.0),
                    (20_100.0, 20_150.0),
                ],
                None,
            ));
        }
        for (i, l) in body_labels.iter().enumerate() {
            let mut r = sample_row(
                &format!("헤더까지 {l}"),
                RowGroup::Header,
                Unit::Micros,
                [
                    (10_100.0, 10_300.0),
                    (10_100.0, 10_100.0),
                    (10_100.0, 10_900.0),
                ],
                (3..7).contains(&i).then_some(true),
            );
            r.cells[1].state = CellState::NotApplicable;
            rows.push(r);
        }
        let arrival = sample_case("arrival", "초당 도착 수 고정", ran(), rows, true);

        // 2. 극단값: 건수 1,234,567 · 응답 시간 60초대 · 모든 줄에 표시.
        let mut rows = vec![sample_row(
            "요청 수",
            RowGroup::Count,
            Unit::Count,
            [(1_234_567.0, 1_234_567.0); 3],
            Some(true),
        )];
        for l in body_labels {
            let (truth, measured) = if l == "최대" {
                (1_000.0, 60_000_000.0)
            } else {
                (60_000_000.0, 60_000_000.0)
            };
            rows.push(sample_row(
                &format!("본문까지 {l}"),
                RowGroup::Body,
                Unit::Micros,
                [(truth, measured); 3],
                Some(true),
            ));
        }
        let mut extreme = sample_case("extreme", "극단값", ran(), rows, false);
        for r in &mut extreme.tools.as_mut().unwrap().runs {
            r.requests = 1_234_567;
        }
        let limit = busy_p999_us("macos").expect("macOS는 실측이 있다");
        let h = extreme.tools.as_mut().unwrap().runs.last_mut().unwrap();
        h.wake = Some(WakeDelay {
            n: 1_234_567,
            p50_us: 12,
            p99_us: 345,
            p999_us: limit + 1,
            max_us: 12_345_678,
        });
        h.stalls = Some(Stalls {
            limit_us: 5_000,
            count: 1_234,
            max_us: 123_456,
            numbered: None,
        });

        // 3. 실패가 섞인 것: JMeter 실행 실패 · k6 응답 시간 줄 해당 없음 · 표시 없음.
        let mut rows = vec![sample_row(
            "요청 수",
            RowGroup::Count,
            Unit::Count,
            [(500.0, 500.0), (500.0, 0.0), (500.0, 500.0)],
            None,
        )];
        for l in ["p50", "p99"] {
            let mut r = sample_row(
                &format!("본문까지 {l}"),
                RowGroup::Body,
                Unit::Micros,
                [
                    (20_100.0, 20_100.0),
                    (20_100.0, 20_100.0),
                    (20_100.0, 20_200.0),
                ],
                None,
            );
            r.cells[0].state = CellState::NotApplicable;
            r.cells.remove(1);
            rows.push(r);
        }
        rows[0].cells.remove(1);
        let mixed = sample_case(
            "mixed",
            "실패가 섞인 시험",
            [
                RunState::Ran,
                RunState::Failed("정한 시간 안에 끝나지 않아 끝냄".to_string()),
                RunState::Ran,
            ],
            rows,
            false,
        );

        let mut r = tools_suite(vec![arrival, extreme, mixed], k6_ran());
        r.tools = vec![k6_ran(), jmeter_ran()];
        r.os = "macos";
        let dir = std::env::var_os("VERIFY_SAMPLE_OUT").map_or_else(
            || std::env::temp_dir().join("handicap-verify-sample"),
            std::path::PathBuf::from,
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report-tools.html"), render_html(&r)).unwrap();
    }

    #[test]
    fn no_paths_or_tool_output_in_outputs() {
        let r = tools_suite(two_tool_cases(), k6_ran());
        let all = format!(
            "{}\n{}\n{}",
            raw_json(&r),
            render_html(&r),
            tools_line(&r).unwrap()
        );
        assert!(all.contains("종료 코드 7"));
        for needle in ["/private", "/Users", "/tmp", "/var"] {
            assert!(!all.contains(needle), "{needle}");
        }
    }
}
