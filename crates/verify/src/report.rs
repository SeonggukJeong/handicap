use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::cases::Suite;
use crate::compare::{
    CaseOutcome, Item, NO_WINDOWS_NOTE, Reference, SECTION_SECONDS, SECTION_STEADY, Source, Unit,
    Verdict, second_row_has_numbers,
};
use crate::driver::{CaseResult, CaseTools, SuiteResult, ToolStatus};
use crate::exports::SECTION_EXPORTS;
use crate::record::{CaseLog, Ending};
use crate::tools::CellState;
use crate::tools_run::{RunState, ToolRun};
use crate::wake::{Stalls, WakeDelay, busy_p999_us, stall_limit_us};

const MISSING: &str = "값 없음";
const MINUS: char = '−';

fn group_thousands(int_part: &str) -> String {
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 소수 자릿수를 정해 쓰고 정수부에 천 단위 쉼표를 넣는다. 부호는 호출한 쪽이 붙인다.
fn grouped(abs: f64, decimals: usize) -> String {
    let s = format!("{abs:.decimals$}");
    match s.split_once('.') {
        Some((i, d)) => format!("{}.{d}", group_thousands(i)),
        None => group_thousands(&s),
    }
}

fn abs_text(abs: f64, unit: Unit) -> String {
    match unit {
        Unit::Count | Unit::Seconds => grouped(abs.round(), 0),
        Unit::Micros => {
            if abs.round() < 1_000.0 {
                format!("{}µs", abs.round())
            } else {
                format!("{}ms", grouped(abs / 1_000.0, 3))
            }
        }
        Unit::Millis => format!("{}ms", grouped(abs, 1)),
        Unit::PerSec => format!("{}/초", grouped(abs, 2)),
    }
}

fn diff_abs_text(abs: f64, unit: Unit) -> String {
    match unit {
        Unit::Micros => format!("{}ms", grouped(abs / 1_000.0, 3)),
        Unit::Millis => format!("{}ms", grouped(abs, 3)),
        _ => abs_text(abs, unit),
    }
}

fn signed(v: f64, text: impl FnOnce(f64) -> String) -> String {
    if !v.is_finite() {
        return MISSING.to_string();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    let sign = if v > 0.0 { '+' } else { MINUS };
    format!("{sign}{}", text(v.abs()))
}

pub fn fmt_value(v: f64, unit: Unit) -> String {
    if !v.is_finite() {
        return MISSING.to_string();
    }
    let sign = if v < 0.0 {
        MINUS.to_string()
    } else {
        String::new()
    };
    format!("{sign}{}", abs_text(v.abs(), unit))
}

pub fn fmt_diff(v: f64, unit: Unit) -> String {
    signed(v, |abs| diff_abs_text(abs, unit))
}

/// 표의 차이·허용 폭 칸. 정답·측정값이 둘 다 1ms 미만인 시간 줄은 정수 µs로 적는다.
pub fn fmt_diff_in_row(diff: f64, unit: Unit, truth: f64, measured: f64) -> String {
    let sub_ms = unit == Unit::Micros
        && truth.is_finite()
        && measured.is_finite()
        && truth < 1_000.0
        && measured < 1_000.0;
    if sub_ms {
        signed(diff, |abs| format!("{}µs", grouped(abs.round(), 0)))
    } else {
        fmt_diff(diff, unit)
    }
}

fn item_diff(v: f64, item: &Item) -> String {
    fmt_diff_in_row(v, item.unit, item.truth, item.measured)
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

fn fmt_elapsed(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 {
        format!("{h}시간 {m}분 {s}초")
    } else if m > 0 {
        format!("{m}분 {s}초")
    } else {
        format!("{s}초")
    }
}

fn diff_of(item: &Item) -> f64 {
    if let Some((lo, hi)) = item.band {
        let v = item.measured;
        return if v < lo {
            v - lo
        } else if v > hi {
            v - hi
        } else if v.is_finite() {
            0.0
        } else {
            v
        };
    }
    item.measured - item.truth
}

/// 차이가 놓인 쪽의 한계. 차이가 0이면 판정하는 쪽(위쪽 먼저), 값이 없으면 위쪽 먼저.
fn side_bound(item: &Item) -> Option<f64> {
    let diff = diff_of(item);
    if diff > 0.0 {
        item.upper
    } else if diff < 0.0 {
        item.lower
    } else {
        item.upper.or(item.lower)
    }
}

/// (폭 퍼센트, 한계를 넘었는지). 건수·값 없음·그쪽 한계를 판정하지 않는 칸은 None.
fn gauge(item: &Item) -> Option<(u32, bool)> {
    let diff = diff_of(item);
    if matches!(item.unit, Unit::Count | Unit::Seconds) || !diff.is_finite() {
        return None;
    }
    let bound = side_bound(item)?;
    let pct = if diff == 0.0 {
        0.0
    } else if bound == 0.0 {
        100.0
    } else {
        (diff.abs() / bound.abs() * 100.0).round().min(100.0)
    };
    Some((pct as u32, diff.abs() > bound.abs()))
}

fn band_row(item: &Item, lo: f64, hi: f64) -> String {
    let inside = item.measured.is_finite() && (lo..=hi).contains(&item.measured);
    let bad = item.verdict == Verdict::Mismatch;
    let (tr, verdict_cell) = if bad {
        ("<tr class=\"fail\">", "<td class=\"bad v\">불일치</td>")
    } else {
        ("<tr>", "<td class=\"ok v\">일치</td>")
    };
    let diff_cell = if inside {
        "<td><span class=\"meta\">한계 안</span></td>"
    } else {
        "<td class=\"bad\">한계 밖</td>"
    };
    let (lo_t, hi_t) = (fmt_value(lo, item.unit), fmt_value(hi, item.unit));
    format!(
        "{tr}<td>{}</td><td>{lo_t}–{hi_t} <span class=\"meta\">아래–위 한계</span></td><td>{}</td>{diff_cell}<td>{lo_t}–{hi_t}</td><td></td>{verdict_cell}</tr>",
        esc(&item.label),
        esc(&fmt_value(item.measured, item.unit)),
    )
}

fn micros_text(us: u64) -> String {
    fmt_value(us as f64, Unit::Micros)
}

/// 멈춤 글의 숫자 쪽: 길이는 `fmt_value`, 횟수는 천 단위 쉼표.
fn stall_note_text(s: &Stalls) -> String {
    let len = micros_text;
    let mut t = format!(
        "이 시험이 도는 동안 PC가 멈춘 때가 있었다: 1ms 잠들기가 {} 넘게 늦게 깨어난 것이 {}번, 가장 길게는 {}.",
        len(s.limit_us),
        grouped(s.count as f64, 0),
        len(s.max_us)
    );
    if let Some(n) = &s.numbered {
        if !n.seconds.is_empty() {
            let list: Vec<String> = n
                .seconds
                .iter()
                .map(|x| format!("{}({})", x.second, len(x.max_us)))
                .collect();
            let _ = write!(t, " 멈춤이 있던 초: {}", list.join(", "));
            if n.hidden_seconds > 0 {
                let _ = write!(t, " · 그 밖 {}초", grouped(n.hidden_seconds as f64, 0));
            }
            t.push('.');
        }
        if n.outside_seconds > 0 {
            let _ = write!(
                t,
                " 요청 구간 밖: {}초(가장 길게 {}).",
                grouped(n.outside_seconds as f64, 0),
                len(n.outside_max_us)
            );
        }
    }
    t.push_str(" 초 경계나 위쪽 백분위의 차이에 섞였을 수 있다. 판정은 바꾸지 않았다.");
    t
}

/// 어긋난 초별 줄의 덧말 끝에 붙일 글. 번호 붙은 초가 없으면 None(구간 밖은 적지 않는다).
fn stall_suffix_text(s: &Stalls) -> Option<String> {
    let n = s.numbered.as_ref().filter(|n| !n.seconds.is_empty())?;
    let list: Vec<String> = n.seconds.iter().map(|x| x.second.to_string()).collect();
    let mut t = format!(" · 멈춤이 있던 초: {}", list.join(", "));
    if n.hidden_seconds > 0 {
        let _ = write!(t, " · 그 밖 {}초", grouped(n.hidden_seconds as f64, 0));
    }
    Some(t)
}

fn item_row(item: &Item, stall_suffix: Option<&str>) -> String {
    if let Some((lo, hi)) = item.band {
        return band_row(item, lo, hi);
    }
    let diff = diff_of(item);
    let bad = item.verdict == Verdict::Mismatch;
    let truth_value = esc(&fmt_value(item.truth, item.unit));
    let (truth, handicap) = match (item.reference, item.measured_by) {
        (reference @ (Reference::Expected | Reference::TruthServer), Source::TruthServer) => (
            format!(
                "{} <span class=\"meta\">{} {truth_value}</span>",
                esc(&fmt_value(item.measured, item.unit)),
                if reference == Reference::Expected {
                    "기대값"
                } else {
                    "기준"
                }
            ),
            "<span class=\"meta\">해당 없음</span>".to_string(),
        ),
        (reference, _) => {
            let tag = match reference {
                Reference::TruthServer => "",
                Reference::HandicapTotal => " <span class=\"meta\">Handicap 요청 수</span>",
                Reference::Expected => " <span class=\"meta\">기대값</span>",
            };
            (
                format!("{truth_value}{tag}"),
                esc(&fmt_value(item.measured, item.unit)),
            )
        }
    };
    let bound_cells = match side_bound(item) {
        Some(b) => {
            let g = match gauge(item) {
                Some((pct, over)) => {
                    let cls = if over { "gauge bad" } else { "gauge" };
                    format!("<div class=\"{cls}\"><i style=\"width:{pct}%\"></i></div>")
                }
                None => String::new(),
            };
            format!("<td>{}</td><td>{g}</td>", esc(&item_diff(b, item)))
        }
        None => format!(
            "<td class=\"l\" colspan=\"2\" style=\"color:var(--sub)\">{}</td>",
            esc(item.note.as_deref().unwrap_or("판정하지 않음"))
        ),
    };
    let second_note = match (item.note.as_deref(), item.section.as_deref()) {
        (Some(n), Some(SECTION_SECONDS)) => Some(n),
        (Some(n), Some(SECTION_STEADY)) if item.unit == Unit::Count => Some(n),
        _ => None,
    };
    // 멈춤 덧말은 덧말이 초마다의 수로 만들어진 초별 줄에만 붙인다(`second_row_has_numbers`).
    // 초별 창 없음·요청이 있는 초 수·잘림 표시 줄과 유지 구간 줄은 덧말에 초 번호가 없어 붙이지 않는다.
    let suffix_row = bad
        && item.section.as_deref() == Some(SECTION_SECONDS)
        && !item
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with(NO_WINDOWS_NOTE))
        && second_row_has_numbers(&item.label);
    let (fail, diff_cls, verdict_cell) = if bad {
        (true, " class=\"bad\"", "<td class=\"bad v\">불일치</td>")
    } else {
        (false, "", "<td class=\"ok v\">일치</td>")
    };
    let has_note = second_note.is_some() || !item.details.is_empty();
    let tr = match (fail, has_note) {
        (true, true) => "<tr class=\"fail has-note\">",
        (true, false) => "<tr class=\"fail\">",
        (false, true) => "<tr class=\"has-note\">",
        (false, false) => "<tr>",
    };
    let mut out = format!(
        "{tr}<td>{}</td><td>{truth}</td><td>{handicap}</td><td{diff_cls}>{}</td>{bound_cells}{verdict_cell}</tr>",
        esc(&item.label),
        esc(&item_diff(diff, item)),
    );
    if let Some(n) = second_note {
        let note_cls = if fail { "note-row fail" } else { "note-row" };
        let _ = write!(
            out,
            "\n    <tr class=\"{note_cls}\"><td colspan=\"{}\"><div class=\"note\">{}{}</div></td></tr>",
            DETAIL_HEAD.len(),
            esc(n),
            stall_suffix.filter(|_| suffix_row).unwrap_or("")
        );
    } else if !item.details.is_empty() {
        let note_cls = if fail { "note-row fail" } else { "note-row" };
        let lines: String = item
            .details
            .iter()
            .map(|d| format!("<div class=\"note\">{}</div>", esc(d)))
            .collect();
        let _ = write!(
            out,
            "\n    <tr class=\"{note_cls}\"><td colspan=\"{}\">{lines}</td></tr>",
            DETAIL_HEAD.len()
        );
    }
    out
}

const DETAIL_HEAD: [&str; 7] = [
    "<th>항목</th>",
    "<th>정답 서버</th>",
    "<th>Handicap</th>",
    "<th>차이</th>",
    "<th>허용 폭</th>",
    "<th style=\"width:150px\">허용 폭 대비</th>",
    "<th>판정</th>",
];

enum State {
    Match,
    Mismatch,
    Failed,
    Skipped,
}

fn state(c: &CaseResult) -> State {
    match &c.outcome {
        CaseOutcome::ExecFailed(_) => State::Failed,
        CaseOutcome::Skipped(_) => State::Skipped,
        CaseOutcome::Compared(items) => {
            if items.iter().any(|i| i.verdict == Verdict::Mismatch) {
                State::Mismatch
            } else {
                State::Match
            }
        }
    }
}

fn chip(s: &State) -> &'static str {
    match s {
        State::Match => "<span class=\"chip ok\">일치</span>",
        State::Mismatch => "<span class=\"chip bad\">불일치</span>",
        State::Failed => "<span class=\"chip bad\">실행 실패</span>",
        State::Skipped => "<span class=\"chip skip\">돌리지 않음</span>",
    }
}

/// 요약 표의 「건수 차이」: 어긋난 건수 항목이 없으면 0, 하나면 그 차이, 둘 이상이면 개수.
fn count_diff_text(items: &[Item]) -> String {
    let counts: Vec<&Item> = items.iter().filter(|i| i.unit == Unit::Count).collect();
    if counts.is_empty() {
        return "–".to_string();
    }
    let off: Vec<&&Item> = counts.iter().filter(|i| diff_of(i) != 0.0).collect();
    match off.as_slice() {
        [] => "0".to_string(),
        [one] => fmt_diff(diff_of(one), Unit::Count),
        many => format!("{}개 항목", many.len()),
    }
}

/// 요약 표의 「응답 시간 최대 차이」: 판정한 시간 항목 가운데 |차이|가 가장 큰 것.
/// 한계가 양쪽 다 없는 줄(값만 싣는 줄)은 고르지 않는다.
fn latency_diff_text(items: &[Item]) -> String {
    let micros = |i: &Item| match i.unit {
        Unit::Micros => diff_of(i).abs(),
        _ => diff_of(i).abs() * 1_000.0,
    };
    items
        .iter()
        .filter(|i| {
            matches!(i.unit, Unit::Micros | Unit::Millis)
                && i.band.is_none()
                && diff_of(i).is_finite()
                && (i.lower.is_some() || i.upper.is_some())
        })
        .max_by(|a, b| micros(a).total_cmp(&micros(b)))
        .map_or("–".to_string(), |i| item_diff(diff_of(i), i))
}

const STYLE: &str = r#"  :root { --ink:#1f2430; --sub:#5b6474; --line:#d9dee7; --bg:#f4f6fa; --card:#fff;
          --ok:#1a7f4b; --okbg:#e7f5ec; --bad:#b42318; --badbg:#fdecea; --accent:#4f46e5; }
  * { box-sizing: border-box; }
  body { margin:0; background:var(--bg); color:var(--ink);
         font: 14px/1.55 -apple-system, "Segoe UI", "Malgun Gothic", "Apple SD Gothic Neo", sans-serif; }
  .sheet { max-width:980px; margin:40px auto; background:var(--card); border:1px solid var(--line);
           border-radius:8px; padding:28px 32px; }
  h2 { font-size:20px; margin:0 0 4px; }
  h3 { font-size:15px; margin:28px 0 8px; padding-bottom:6px; border-bottom:2px solid var(--ink); }
  .meta { color:var(--sub); font-size:13px; }
  td .meta { font-size:0.85em; }
  .verdict { display:flex; flex-wrap:wrap; gap:8px 20px; align-items:center; margin:18px 0; padding:16px 20px;
             border-radius:8px; background:var(--okbg); border:1px solid #b7e0c6; }
  .verdict.bad { background:var(--badbg); border-color:var(--bad); color:var(--ink); font-weight:400; }
  .verdict.bad .big { color:var(--bad); }
  .verdict .big { font-size:26px; font-weight:700; color:var(--ok); white-space:nowrap; }
  .verdict .txt { font-size:13.5px; flex:1 1 280px; min-width:0; }
  td.nw { white-space:nowrap; }
  table { width:100%; border-collapse:collapse; font-variant-numeric: tabular-nums; }
  th, td { padding:6px 10px; border-bottom:1px solid var(--line); text-align:right; white-space:nowrap; }
  th { font-size:12.5px; color:var(--sub); font-weight:600; background:#fafbfd; word-break:keep-all; }
  th:first-child, td:first-child { text-align:left; }
  td.l, th.l { text-align:left; white-space:normal; }
  .ok { color:var(--ok); font-weight:600; } .bad { color:var(--bad); font-weight:700; }
  tr.fail td { background:var(--badbg); }
  .chip { display:inline-block; white-space:nowrap; padding:1px 8px; border-radius:10px; font-size:12px; font-weight:600; }
  td.v { white-space:nowrap; }
  .chip.ok { background:var(--okbg); } .chip.bad { background:var(--badbg); }
  .chip.skip { background:#eef1f6; color:var(--sub); }
  .note { font-size:12.5px; color:var(--sub); margin:6px 0 0; }
  tr.has-note td { border-bottom:0; }
  tr.note-row td { padding-top:0; white-space:normal; text-align:left; }
  tr.note-row .note { margin:0; }
  .kv { display:grid; grid-template-columns: 150px 1fr; gap:4px 14px; font-size:13.5px; }
  .kv dt { color:var(--sub); } .kv dd { margin:0; }
  ul.plain { margin:6px 0 0; padding-left:18px; } ul.plain li { margin:3px 0; }
  .gauge { position:relative; height:10px; background:#eef1f6; border-radius:5px; }
  .gauge i { position:absolute; left:0; top:0; bottom:0; border-radius:5px; background:var(--ok); }
  .gauge.bad i { background:var(--bad); }
  .gauge::after { content:""; position:absolute; right:0; top:-3px; bottom:-3px; width:2px; background:var(--ink); }
  tr.sub td { background:#f1f3f8; font-weight:600; text-align:left; border-top:2px solid var(--line); }
  tr.sub td .meta { font-weight:400; }
  .legend { font-size:12.5px; color:var(--sub); margin:8px 0 14px; }
  .pcnote { font-size:12.5px; margin:6px 0; padding:6px 10px; border-left:3px solid #b7791f; background:#fdf6e3; }
  @media (max-width:760px) { .sheet { padding:18px 16px; } }
  @page { size:A4 portrait; margin:12mm; }
  @media print {
    body { background:#fff; }
    .sheet { border:0; margin:0; padding:0; max-width:none; }
    table { font-size:11px; }
    th, td { white-space:normal; padding:4px 6px; }
    tr, .verdict { break-inside:avoid; }
    tr.has-note { break-after:avoid; }
    h3, h4 { break-after:avoid; }
  }"#;

fn suite_title(s: Suite) -> &'static str {
    match s {
        Suite::Full => "전체 판",
        Suite::Short => "짧은 판",
        Suite::Print => "인쇄 판",
        Suite::Tools => "도구 견주기 판",
    }
}

const COMPARE_CONFIRMED: &str =
    "비교 화면에서 내려받은 CSV·XLSX의 run별 값과 변화율이 리포트의 값과 같았다.";

/// 「결과 해석의 범위와 한계」의 첫 줄. 불일치나 실행 실패가 있으면 확인된 것을 말하지 않는다.
fn confirmed_text(
    suite: Suite,
    matched: usize,
    mismatches: &[String],
    failures: &[&str],
    has_structure: bool,
    total: usize,
    extra: &str,
) -> String {
    if mismatches.is_empty() && failures.is_empty() {
        if total == 0 {
            return "이 결과로 확인된 것은 없다: 판정한 항목이 없다.".to_string();
        }
        let sentence = match suite {
            Suite::Full | Suite::Print | Suite::Tools if has_structure => {
                "이 결과로 확인된 것: 위 조건에서 Handicap이 요청 수·오류 수·상태 코드별 수를 빠짐없이 세고, 응답 시간을 두 기준(응답 헤더까지, 본문을 다 받을 때까지) 모두 허용 폭 이내로 잰다. 스텝이 여러 개인 시나리오(반복·분기·동시 분기·준비 스텝 포함)에서도 스텝별 건수와 회차·분기·묶음 수가 정답 서버 기록과 맞는다."
            }
            Suite::Full | Suite::Print | Suite::Tools => {
                "이 결과로 확인된 것: 위 조건에서 Handicap이 요청 수·오류 수·상태 코드별 수를 빠짐없이 세고, 응답 시간을 두 기준(응답 헤더까지, 본문을 다 받을 때까지) 모두 허용 폭 이내로 잰다."
            }
            Suite::Short => {
                "이 결과로 확인된 것(짧은 판): 위 조건에서 Handicap이 요청 수·오류 수·상태 코드별 수를 빠짐없이 세고, 두 기준(응답 헤더까지, 본문을 다 받을 때까지)의 응답 시간 차이가 모든 칸에서 아래쪽 한계 이상이다. 응답 시간의 위쪽 한계는 p50 칸에만 두었으며(새 연결 요청이 몰린 칸과 위쪽을 판정하지 않는 시험은 제외), 위쪽을 판정한 칸은 모두 허용 폭 이내이다. 응답 시간 허용 폭의 근거는 저장소의 docs/dev/measurement-verification.md에 있는 실측이다."
            }
        };
        return format!("{sentence}{extra}");
    }
    let mut parts = Vec::new();
    if !mismatches.is_empty() {
        let list: Vec<String> = mismatches.iter().map(|m| format!("「{m}」")).collect();
        parts.push(format!("불일치 {}", list.join(", ")));
    }
    if !failures.is_empty() {
        let list: Vec<String> = failures.iter().map(|m| format!("「{m}」")).collect();
        parts.push(format!("실행 실패 {}", list.join(", ")));
    }
    let rest = if matched == 0 {
        "일치한 항목은 없다.".to_string()
    } else {
        format!("그 밖의 항목 {matched}개는 일치하였다.")
    };
    format!("이 결과로는 확인되지 않은 것: {}. {rest}", parts.join(", "))
}

pub fn render_html(r: &SuiteResult) -> String {
    let mut total = 0usize;
    let mut matched = 0usize;
    let mut mismatches: Vec<String> = Vec::new();
    let mut failures: Vec<&str> = Vec::new();
    let mut skipped: Vec<(usize, &str)> = Vec::new();
    for (n, c) in r.cases.iter().enumerate() {
        match &c.outcome {
            CaseOutcome::Compared(items) => {
                total += items.len();
                for i in items {
                    if i.verdict == Verdict::Match {
                        matched += 1;
                    } else {
                        mismatches.push(format!("{} · {}", c.title, i.label));
                    }
                }
            }
            CaseOutcome::ExecFailed(_) => failures.push(c.title),
            CaseOutcome::Skipped(reason) => skipped.push((n + 1, reason)),
        }
    }
    let compared = |c: &CaseResult| matches!(c.outcome, CaseOutcome::Compared(_));
    let fanout_cases: Vec<&CaseResult> = r.cases.iter().filter(|c| c.fanout).collect();
    let redirect_cases: Vec<&CaseResult> = r.cases.iter().filter(|c| c.redirect).collect();
    let fanout_any = fanout_cases.iter().any(|c| compared(c));
    let fanout_all = !fanout_cases.is_empty() && fanout_cases.iter().all(|c| compared(c));
    let redirect_any = redirect_cases.iter().any(|c| compared(c));
    let redirect_all = !redirect_cases.is_empty() && redirect_cases.iter().all(|c| compared(c));

    let has_structure = r.cases.iter().any(|c| c.tag_summary.is_some());
    let has_setup = r.cases.iter().any(|c| c.has_setup);
    let seconds_cases: Vec<&CaseResult> = r.cases.iter().filter(|c| c.seconds.is_some()).collect();
    let has_seconds = !seconds_cases.is_empty();
    let seconds_all_match = has_seconds
        && seconds_cases.iter().all(|c| match &c.outcome {
            CaseOutcome::Compared(items) => items.iter().all(|i| i.verdict == Verdict::Match),
            _ => false,
        });
    let all_match = |c: &CaseResult| match &c.outcome {
        CaseOutcome::Compared(items) => items.iter().all(|i| i.verdict == Verdict::Match),
        _ => false,
    };
    let steady_cases: Vec<&CaseResult> = r.cases.iter().filter(|c| c.steady.is_some()).collect();
    let steady_judged = !steady_cases.is_empty();
    let steady_all_match = steady_judged && steady_cases.iter().all(|c| all_match(c));
    let over60_cases: Vec<&CaseResult> = r.cases.iter().filter(|c| c.over60).collect();
    let over60_judged = over60_cases.iter().any(|c| compared(c));
    let over60_all_match = !over60_cases.is_empty() && over60_cases.iter().all(|c| all_match(c));
    let has_exports = r.cases.iter().any(|c| {
        !c.compare
            && match &c.outcome {
                CaseOutcome::Compared(items) => items
                    .iter()
                    .any(|i| i.section.as_deref() == Some(SECTION_EXPORTS)),
                _ => false,
            }
    });
    let has_compare = r.cases.iter().any(|c| c.compare && compared(c));
    let compare_only = has_compare && r.cases.iter().all(|c| !compared(c) || c.compare);
    let mut h = String::new();
    h.push_str("<!doctype html>\n<html lang=\"ko\">\n<head>\n<meta charset=\"utf-8\">\n");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    h.push_str("<title>Handicap 측정 검증 결과 보고서</title>\n<style>\n");
    h.push_str(STYLE);
    h.push_str("\n</style>\n</head>\n<body>\n<div class=\"sheet\">\n");
    h.push_str("  <h2>Handicap 측정 검증 결과 보고서</h2>\n");
    let _ = writeln!(
        h,
        "  <div class=\"meta\">Handicap {} · {} · {} · {} · 논리 코어 {} · 소요 {}</div>",
        esc(&r.version),
        suite_title(r.suite),
        esc(&r.started_utc),
        esc(r.os),
        r.cores,
        fmt_elapsed(r.elapsed_secs)
    );

    let mut txt = String::from(
        "정답 서버가 직접 기록한 값과 Handicap 리포트의 값을 항목별로 비교하였다. 건수 항목은 차이 0일 때만 일치로 판정하고, 응답 시간 항목은 허용 폭 이내일 때 일치로 판정한다.",
    );
    if !mismatches.is_empty() {
        let list: Vec<String> = mismatches
            .iter()
            .map(|m| format!("「{}」", esc(m)))
            .collect();
        let _ = write!(
            txt,
            " <b class=\"bad\">불일치 {}건</b>: {}.",
            mismatches.len(),
            list.join(", ")
        );
    }
    if !failures.is_empty() {
        let list: Vec<String> = failures.iter().map(|m| format!("「{}」", esc(m))).collect();
        let _ = write!(
            txt,
            " <b class=\"bad\">실행 실패 {}건</b>: {}.",
            failures.len(),
            list.join(", ")
        );
    }
    let box_class = if mismatches.is_empty() && failures.is_empty() {
        "verdict"
    } else {
        "verdict bad"
    };
    let failed_note = if failures.is_empty() {
        String::new()
    } else {
        format!(" · 실행 실패 {}건", failures.len())
    };
    let skipped_note = if skipped.is_empty() {
        String::new()
    } else {
        format!(" · 돌리지 않음 {}건", skipped.len())
    };
    let _ = write!(
        h,
        "\n  <div class=\"{box_class}\">\n    <div class=\"big\">{matched} / {total} 항목 일치{failed_note}{skipped_note}</div>\n    <div class=\"txt\">{txt}</div>\n  </div>\n"
    );

    h.push_str("\n  <h3>시험별 요약</h3>\n  <table>\n");
    h.push_str("    <tr><th>시험</th><th class=\"l\">조건</th><th>비교 항목</th><th>건수 차이</th><th>응답 시간 최대 차이</th><th>판정</th></tr>\n");
    for (n, c) in r.cases.iter().enumerate() {
        let st = state(c);
        if matches!(st, State::Skipped) {
            let _ = writeln!(
                h,
                "    <tr><td>{}. {}</td><td class=\"l\">{}</td><td>—</td><td>—</td><td>—</td><td class=\"v\">{}</td></tr>",
                n + 1,
                esc(c.title),
                esc(&c.condition),
                chip(&st)
            );
            continue;
        }
        let (tr, items): (&str, &[Item]) = match (&st, &c.outcome) {
            (State::Match, CaseOutcome::Compared(i)) => ("<tr>", i),
            (_, CaseOutcome::Compared(i)) => ("<tr class=\"fail\">", i),
            (_, CaseOutcome::ExecFailed(_) | CaseOutcome::Skipped(_)) => {
                ("<tr class=\"fail\">", &[])
            }
        };
        let (n_items, counts, lat) = if matches!(st, State::Failed) {
            ("–".to_string(), "–".to_string(), "–".to_string())
        } else {
            (
                items.len().to_string(),
                count_diff_text(items),
                latency_diff_text(items),
            )
        };
        let counts_cell = if counts == "0" || counts == "–" {
            format!("<td>{counts}</td>")
        } else {
            format!("<td class=\"bad nw\">{}</td>", esc(&counts))
        };
        let _ = writeln!(
            h,
            "    {tr}<td>{}. {}</td><td class=\"l\">{}</td><td>{n_items}</td>{counts_cell}<td>{}</td><td class=\"v\">{}</td></tr>",
            n + 1,
            esc(c.title),
            esc(&c.condition),
            esc(&lat),
            chip(&st)
        );
    }
    h.push_str("  </table>\n");
    if !skipped.is_empty() {
        let list: Vec<String> = skipped
            .iter()
            .map(|(n, reason)| format!("{n}번: {}.", esc(reason)))
            .collect();
        let _ = writeln!(
            h,
            "  <p class=\"note\">「돌리지 않음」은 판정이 아니다. {}</p>",
            list.join(" ")
        );
    }
    let busy: Vec<String> = r
        .cases
        .iter()
        .enumerate()
        .filter(|(_, c)| c.wake.as_ref().and_then(|w| w.busy(r.os)) == Some(true))
        .map(|(n, _)| (n + 1).to_string())
        .collect();
    if !busy.is_empty() {
        let _ = writeln!(
            h,
            "  <p class=\"legend\">PC가 바빴던 시험: {}. 값은 시험별 상세에 있다.</p>",
            busy.join(", ")
        );
    }

    let stalled: Vec<String> = r
        .cases
        .iter()
        .enumerate()
        .filter(|(_, c)| c.stalls.as_ref().is_some_and(|s| s.count >= 1))
        .map(|(n, _)| (n + 1).to_string())
        .collect();
    if !stalled.is_empty() {
        let _ = writeln!(
            h,
            "  <p class=\"legend\">멈춤이 있었던 시험: {}. 값은 시험별 상세에 있다.</p>",
            stalled.join(", ")
        );
    }

    h.push_str("\n  <h3>시험별 상세</h3>\n");
    h.push_str("  <p class=\"legend\">「허용 폭 대비」 막대 = 차이가 허용 폭에서 차지하는 비율(오른쪽 끝 세로선이 허용 폭). 건수 항목은 차이 0이어야 일치이므로 막대가 없다.");
    if has_structure {
        h.push_str(" 「아래–위 한계」 칸은 Handicap 값이 정답 서버 기록이 정한 두 한계 사이에 있으면 일치다.");
    }
    h.push_str("</p>\n");
    for (n, c) in r.cases.iter().enumerate() {
        let st = state(c);
        let mut extra = format!("· {}", esc(&c.condition));
        if let Some(id) = c.run_id.as_ref().filter(|_| !matches!(st, State::Skipped)) {
            let _ = write!(extra, " · run {}", esc(id));
        }
        if !c.run_ids.is_empty() && !matches!(st, State::Skipped) {
            let ids: Vec<String> = c.run_ids.iter().map(|id| esc(id)).collect();
            let _ = write!(extra, " · run {}", ids.join(", "));
        }
        if !c.compare && !matches!(st, State::Failed | State::Skipped) {
            let _ = write!(
                extra,
                " · 새 연결 요청 {}건",
                grouped(c.new_conn_requests as f64, 0)
            );
        }
        if let Some(w) = c.wake.as_ref().filter(|_| !matches!(st, State::Skipped)) {
            let _ = write!(
                extra,
                " · 깨어남 지연 p99.9 {} · 최대 {}",
                fmt_value(w.p999_us as f64, Unit::Micros),
                fmt_value(w.max_us as f64, Unit::Micros)
            );
        }
        let _ = writeln!(
            h,
            "\n  <h4 style=\"margin:16px 0 6px\">{}. {} {} <span class=\"meta\" style=\"font-weight:400\">{extra}</span></h4>",
            n + 1,
            esc(c.title),
            chip(&st)
        );
        if let Some(w) = c.wake.as_ref().filter(|w| w.busy(r.os) == Some(true)) {
            let _ = writeln!(
                h,
                "  <p class=\"pcnote\">이 시험이 도는 동안 PC가 바빴다: 1ms 잠들기가 1,000번에 1번은 {} 넘게, 가장 늦을 때는 {} 늦게 깨어났다. 응답 시간 차이에 PC 상태가 섞였을 수 있다. 판정은 바꾸지 않았다.</p>",
                fmt_value(w.p999_us as f64, Unit::Micros),
                fmt_value(w.max_us as f64, Unit::Micros)
            );
        }
        if let Some(s) = c.stalls.as_ref().filter(|s| s.count >= 1) {
            let _ = writeln!(h, "  <p class=\"pcnote\">{}</p>", stall_note_text(s));
        }
        match &c.outcome {
            CaseOutcome::ExecFailed(reason) => {
                let _ = writeln!(
                    h,
                    "  <p class=\"bad\" style=\"margin:6px 0\">실행 실패 사유: {}</p>",
                    esc(reason)
                );
            }
            CaseOutcome::Skipped(reason) => {
                let _ = writeln!(
                    h,
                    "  <p class=\"note\">돌리지 않은 이유: {}</p>",
                    esc(reason)
                );
            }
            CaseOutcome::Compared(items) => {
                let _ = writeln!(h, "  <table>\n    <tr>{}</tr>", DETAIL_HEAD.concat());
                let mut prev: Option<&str> = None;
                let suffix = c.stalls.as_ref().and_then(stall_suffix_text);
                for i in items {
                    if let Some(sec) = i.section.as_deref()
                        && prev != Some(sec)
                    {
                        let note = sec
                            .strip_prefix("스텝 ")
                            .and_then(|name| c.step_new_conn.iter().find(|s| s.0 == name))
                            .filter(|s| s.2 > 0)
                            .map_or(String::new(), |s| {
                                format!(
                                    " <span class=\"meta\">· 새 연결 요청 {}건</span>",
                                    grouped(s.2 as f64, 0)
                                )
                            });
                        let _ = writeln!(
                            h,
                            "    <tr class=\"sub\"><td colspan=\"{}\">{}{note}</td></tr>",
                            DETAIL_HEAD.len(),
                            esc(sec)
                        );
                    }
                    prev = i.section.as_deref();
                    let _ = writeln!(h, "    {}", item_row(i, suffix.as_deref()));
                }
                h.push_str("  </table>\n");
            }
        }
    }

    h.push_str("\n  <h3>측정 정의</h3>\n  <dl class=\"kv\">\n");
    let mut defs: Vec<(&str, String)> = vec![
        ("정답 서버의 응답 시간", "헤더까지는 요청을 끝까지 읽은 시각부터 응답 헤더를 내보내기 직전 시각까지, 본문까지는 요청을 끝까지 읽은 시각부터 본문 마지막 조각을 내보내기 직전 시각까지이다(본문을 나눠 보내지 않는 응답은 헤더와 본문을 한 번에 내보내므로 두 값이 같다). 설정한 지연 값이 아니라 실제로 걸린 시간이다. 요청마다 기록하고 백분위는 전체 기록을 정렬한 뒤 순위(올림한 q × 건수 번째)로 구하며, 평균은 합 ÷ 건수이다.".to_string()),
        ("Handicap의 응답 시간", "헤더까지는 요청을 보내기 시작한 시각부터 응답 헤더를 받은 시각까지, 본문까지는 요청을 보내기 시작한 시각부터 응답 본문을 다 받은 시각까지이다. 모든 시험을 본문까지 기준으로 돌리므로, 본문까지 행은 리포트 요약의 응답 시간 통계(요약·판정이 쓰는 값)를, 헤더까지 행은 리포트의 스텝별 두 기준 통계 가운데 헤더까지 쪽을 쓴다. 정답 서버는 본문 마지막 조각을 내보내기 직전에 시각을 적으므로, 그 조각을 보내고 받는 시간은 Handicap의 본문까지 값에만 들어간다.".to_string()),
        ("두 기준 맞대기", "「본문까지 표본 수」·「헤더까지 표본 수」는 리포트의 스텝별 두 기준 통계의 건수를 정답 서버의 표본 수와 맞대며 차이 0이어야 한다. 「본문까지 스텝 통계 = 요약 통계」는 스텝별 본문까지 통계의 일곱 칸(최소·평균·p50·p90·p95·p99·최대)이 리포트 요약의 같은 칸과 다른 칸 수를 기대값 0과 맞대는 Handicap 값끼리의 검사이며, 「차이」 칸은 다른 칸 수이다.".to_string()),
        ("본문 시간", "정답 서버는 응답 헤더를 내보낸 시각부터 본문 마지막 조각을 내보내기 직전 시각까지를 기록한다. Handicap은 리포트 스텝의 본문 구간 값을 쓴다.".to_string()),
        ("차이", "Handicap 값 − 정답 서버 값. 요청과 응답이 오가는 시간만큼 Handicap 값이 보통 조금 크다. 아래쪽 한계는 −(정답 값 × 0.1% + 1µs)이다.".to_string()),
        ("새 연결 요청", "새 연결로 나간 요청의 Handicap 값에는 연결을 맺는 시간이 들어가고 정답 서버는 그 시간을 볼 수 없다. 그래서 최대값의 위쪽은 판정하지 않으며, 백분위는 새 연결 요청이 그 순위에 몰릴 수 있을 때 위쪽을 판정하지 않는다. 아래쪽은 언제나 판정한다.".to_string()),
        ("처리량", "정답 서버는 요청 수 ÷ (마지막 요청을 읽은 시각 − 첫 요청을 읽은 시각)을 쓰고, Handicap은 리포트의 초당 요청 수(run 시작부터 종료까지의 시간 기준)를 쓴다. 두 값의 분모 정의가 다르다.".to_string()),
        ("합계 항등식", "「상태 코드 합계 = 요청 수」와 「초별 합계 = 요청 수」 두 행은 정답 서버와의 비교가 아니라 Handicap이 낸 값끼리 맞대는 검사이다. 이 두 행의 「정답 서버」 칸에는 Handicap의 요청 수를 적고 「Handicap 요청 수」 표시를 붙였다.".to_string()),
        ("기대값과 맞대는 행", "「본문 도중 끊김」은 정답 서버가 센 본문 도중 끊긴 응답 수를 기대값 0과 맞대는 검사이며 Handicap 값은 쓰지 않는다. 이 행의 「정답 서버」 칸에는 정답 서버가 센 수와 「기대값 0」 표시를 적고, 「Handicap」 칸에는 「해당 없음」을 적었다. 「본문 도중 끊김」 행의 「차이」 칸은 정답 서버가 센 수에서 기대값 0을 뺀 값이다(Handicap 값에서 정답 서버 값을 뺀 값이 아니다). 「보내지 못한 도착」은 Handicap 리포트의 값을 기대값 0과 맞대는 검사이며, 정답 서버는 보내지 못한 도착을 볼 수 없다. 이 행의 「정답 서버」 칸의 0은 기대값이며 「기대값」 표시를 붙였다.".to_string()),
        ("허용 폭의 근거", "허용 폭 상수는 운영체제별 표로 두며, 값마다 측정 방법과 횟수·결과를 저장소의 docs/dev/measurement-verification.md에 적었다.".to_string()),
    ];
    let busy_rule = match busy_p999_us(r.os) {
        Some(limit) => format!(
            "시험별 상세의 「깨어남 지연 p99.9」가 {} 이상이면 「PC가 바빴다」고 적는다.",
            fmt_value(limit as f64, Unit::Micros)
        ),
        None => "이 운영체제에서는 기준을 잰 적이 없어 「PC가 바빴다」는 표시를 하지 않는다."
            .to_string(),
    };
    defs.push(("PC 상태(깨어남 지연)", format!("시험이 도는 동안 검증 도구의 스레드 하나가 1ms 잠들기를 되풀이하며, 깨어나야 할 시각보다 얼마나 늦게 깨어났는지를 잰다. 이 PC의 CPU가 다른 일로 밀리면 값이 커지고, 그때는 부하기가 응답을 늦게 받아 Handicap 값만 길어질 수 있다. {busy_rule} 이 값은 판정에 쓰지 않는다.")));
    defs.push((
        "멈춤",
        match stall_limit_us(r.os) {
            Some(limit) => format!(
                "시험별 상세의 깨어남 지연에서 1ms 잠들기가 {} 넘게 늦게 깨어난 때를 멈춤 하나로 센다. 멈춤이 한 번이라도 있으면 그 시험에 「PC가 멈춘 때가 있었다」고 적는다. 초 번호는 정답 서버가 첫 요청을 읽은 초부터 센 번호이고, 초별 줄이 있는 시험에서는 그 줄의 번호와 같다. 초마다의 수는 그 초에 걸친 멈춤 수이다(두 초에 걸친 멈춤은 두 초에 모두 적는다). 「요청 구간 밖」은 첫 요청보다 앞이나 마지막 응답보다 뒤의 초이고 멈춤이 있던 초의 수로 적는다. 초별 응답 시간 줄의 덧말은 가장 어긋난 초 하나만 적는다. 재는 스레드는 하나이고 검증 도구가 도는 PC만 잰다. 기준보다 짧은 멈춤, 다른 스레드만 밀린 때, Handicap이 다른 PC에서 도는 때의 그 PC는 보지 못한다. 그래서 이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다. 이 값은 판정에 쓰지 않는다. 기준 값의 근거는 저장소의 docs/dev/measurement-verification.md 「PC 상태」에 적었다.",
                fmt_value(limit as f64, Unit::Micros)
            ),
            None => "이 운영체제에서는 기준을 잰 적이 없어 「PC가 멈춘 때가 있었다」는 표시를 하지 않는다. 이 표시가 없다는 것은 PC가 조용했다는 증거가 아니다.".to_string(),
        },
    ));
    if has_structure {
        defs.push(("요청 꼬리표", "스텝이 여러 개인 시험에서는 시나리오의 요청 주소에 VU 번호·반복 번호·반복 안 회차를 실어 보내고, 정답 서버가 요청마다 그 값과 스텝 이름(경로)을 기록한다. 꼬리표는 Handicap이 실어 보낸 값이므로 그것만 믿지 않고, 정답 서버가 직접 본 도착 순서와 시각으로 따로 확인한다: 같은 VU 번호의 요청이 겹치지 않는지(「VU 번호 겹침」), 한 반복의 스텝이 시나리오 순서대로 왔는지(「스텝 순서가 어긋난 반복」), 반복 번호가 0부터 빠짐없이 이어지는지(「반복 번호가 빠진 VU」). 이 세 행은 정답 서버가 센 수를 기대값 0과 맞댄다.".to_string()));
        defs.push(("아래–위 한계로 판정하는 행", "분기 결정 수, 조건 반복의 진입 수·시작한 회차 수·마치지 못한 반복 수는 요청으로 곧바로 드러나지 않는다. 실행 시간이 끝나면 결정이나 진입은 기록되었는데 그 뒤 요청은 나가지 않은 반복이 VU마다 하나까지 생길 수 있기 때문이다. 이 행들은 정답 서버 기록에서 센 두 값(아래 한계와 위 한계) 사이에 Handicap 값이 있으면 일치로 판정하고, 「정답 서버」 칸에 두 한계를 함께 적었다.".to_string()));
    }
    if redirect_any {
        defs.push(("리다이렉트", "리다이렉트 응답(302)을 받으면 Handicap은 알려 준 주소로 다시 보내고, 그 스텝 실행 하나를 요청 하나로 센다. 정답 서버는 처음 요청과 다시 보낸 요청을 따로 받으므로 두 번 받는다. 그래서 「요청 수」는 정답 서버가 처음 주소로 받은 요청 수와 맞대고, 상태 코드·오류 수·응답 시간은 다시 보낸 요청의 기록과 맞댄다. 「정답 서버가 받은 요청 수(리다이렉트 포함)」는 정답 서버가 받은 모든 요청 수를 기대값(처음 주소로 받은 요청 수의 두 배)과 맞대는 검사이며 Handicap 값은 쓰지 않는다. 응답 시간은 Handicap 값에 처음 요청이 오가는 시간이 더 들어 있어 아래쪽만 판정한다.".to_string()));
    }
    if fanout_any {
        defs.push(("부하기별 건수", "부하기 여러 대로 나눈 run에서 Handicap은 VU 번호(도착률 run은 슬롯 번호)를 0부터 이어진 구간으로 부하기에 나눈다. 정답 서버는 요청 주소에 실려 온 VU 번호로 요청을 같은 구간에 묶어 구간별 요청 수·오류 수를 센다. 리포트의 부하기 이름은 무작위 글자이므로 두 쪽을 각각 요청 수가 큰 것부터(같으면 오류 수가 큰 것부터) 늘어놓아 차례대로 맞댄다(①이 가장 큰 쪽이고, 같은 번호의 요청 수 행과 오류 수 행은 같은 부하기다). 이 행들이 확인하는 것은 부하기별 합의 묶음이 같다는 것까지이다. 크기가 같은 두 구간이 서로 바뀐 것과 VU 하나가 자기 구간보다 VU가 하나 적은 구간으로 옮겨 간 것은 이 행으로 보이지 않으며, 「VU 번호 겹침」·「VU 번호 수」·「범위 밖 VU 번호의 요청」이 그것을 본다. 구간 규칙은 검증 도구가 따로 구현한 것이다. 도착률 run의 반복 번호는 부하기마다 따로 센 도착 순번이어서, 구간마다 같은 번호가 두 번 오지 않았는지와 run 끝이 아닌 자리에 빠진 번호가 없는지를 본다. 뒤쪽 검사는 도착이 실행 순서를 받기까지 걸린 시간이 100ms보다 짧다고 가정하므로, PC가 바빴다고 표시된 시험에서 이 행이 어긋났다면 그 표시를 먼저 본다.".to_string()));
    }
    if has_setup {
        defs.push(("준비 스텝", "준비 스텝의 요청은 Handicap의 본 집계(요청 수·응답 시간)에 들지 않는다. 그래서 「run 전체」의 정답 쪽 값은 본 스텝 요청만으로 구하고, 준비 요청은 「구조」의 준비 행에서 따로 맞댄다. 「본 요청을 보낸 VU 수」는 정답 서버가 센 본 요청을 보낸 VU 수를 정답 서버가 센 준비에 200을 받은 VU 수와 맞대는 검사이며 Handicap 값은 쓰지 않는다. 이 행의 「정답 서버」 칸에는 본 요청을 보낸 VU 수와 「기준」 표시를 붙인 준비에 200을 받은 VU 수를 적고, 「Handicap」 칸에는 「해당 없음」을 적었다. 이 행의 「차이」 칸은 본 요청을 보낸 VU 수에서 준비에 200을 받은 VU 수를 뺀 값이다.".to_string()));
    }
    if !r.tolerances_measured_here {
        defs.push((
            "이 운영체제의 허용 폭",
            "이 운영체제에서는 허용 폭의 근거 실측이 없어 macOS에서 잰 값을 썼다.".to_string(),
        ));
    }
    if let Some(only) = &r.only {
        defs.push((
            "돌린 시험",
            format!("이 실행은 묶음 가운데 시험 {only} 하나만 돌렸다."),
        ));
    }
    let margin = r.edge_margin_ms;
    if has_seconds {
        defs.push(("초별 값", "초는 벽시계 초이다. 정답 쪽은 정답 서버가 응답을 내보낸 시각의 초, Handicap 쪽은 부하기가 그 응답을 기록한 시각의 초이다. 「한계를 넘은 초」 행은 초마다 두 쪽 값을 맞대어 한계를 넘은 초의 수를 적는다. 초마다의 값은 raw.json의 seconds에 있다. 초마다의 한계는 아래쪽이 −(정답 값 × 0.1% + 평균 1µs·백분위 1ms), 위쪽이 정답 값 × 0.1% + 실측 여유이다. 표본이 100개 미만인 초와 새 연결 요청이 그 값에 닿을 수 있는 초는 아래쪽만 본다. 초별 p99는 아래쪽만 본다. 한 초의 p99는 위쪽 표본 몇 개가 정하고, 부하기 쪽의 짧은 멈춤 한 번이 그때 진행 중이던 요청 모두에 들어가 그 값만 움직인다.".to_string()));
        let non_default = if r.edge_margin_default {
            ""
        } else {
            " 이 실행은 기본값이 아닌 여유를 썼다."
        };
        defs.push(("경계 피하기", format!("초별 값을 보는 시험에서 정답 서버는 응답을 각 초의 시작에서 {margin}ms 뒤부터 끝의 {margin}ms 앞까지에만 내보낸다. 그 밖의 순간에 준비된 응답은 다음 초의 {margin}ms 자리까지 붙잡는다. 붙잡은 시간은 정답 쪽 응답 시간에도 들어간다.{non_default}")));
        let stdev_limit = match r.suite {
            Suite::Full | Suite::Print | Suite::Tools => " 한계는 양쪽 모두 실측 허용 폭이다.",
            Suite::Short => " 짧은 판은 값만 싣고 판정하지 않는다.",
        };
        defs.push(("표준편차", format!("정답 쪽은 표본 값 그대로 낸 모집단 표준편차이다. Handicap은 응답 시간 분포(유효 숫자 3자리)에서 같은 식으로 낸다.{stdev_limit}")));
    }
    if steady_judged {
        defs.push(("유지 구간 기준", "유지 구간을 준 run은 리포트를 run 전체 기준과 유지 구간 기준으로 따로 받아 각각 맞댄다. 유지 구간의 두 끝은 리포트가 알려 준 값을 쓰고, 정답 쪽은 응답을 내보낸 초가 그 구간에 드는 기록만 골라 건수와 응답 시간을 다시 계산한다. 두 끝이 맞는 자리인지는 「측정 초 수」와 「구간 시작」 행이 아래–위 한계로 따로 본다. 「구간 시작」의 아래 한계는 검증 도구가 run을 만들기 직전의 시각에, 위 한계는 정답 서버가 첫 요청을 읽은 시각에 1,000ms를 더한 값에 각각 상승 시간과 앞부분 버림을 더한 것이며 값은 시험의 첫 초부터 센 ms이다. 유지 구간 기준에서는 본문까지 통계만 맞댄다.".to_string()));
    }
    if over60_judged {
        defs.push(("60초를 넘는 응답", "Handicap은 응답 시간을 60초까지만 기록한다. 60초를 넘은 요청이 있으면 리포트에 잘림 표시가 켜지고 최대는 60초로 나온다. 이 시험에서 정답 쪽은 표본을 60초로 자른 뒤 평균·백분위·표준편차를 계산해 맞대고, 「잘림 표시」(1 = 켜짐)와 최대는 기대값과 맞댄다. 「잘림 표시가 붙은 초 수」는 리포트의 초별 값에서 잘림 표시가 붙은 초의 수를 60초 이상인 응답이 든 정답 쪽 초의 수와 맞댄다.".to_string()));
    }
    if has_exports {
        defs.push(("내보낸 파일", "시험마다 그 run의 CSV와 XLSX를 내려받아 같은 기준의 리포트 값과 칸 하나하나 맞댄다. 허용 폭은 없다. 행 하나는 파일의 한 묶음(XLSX는 시트 하나)이고 값은 어긋난 칸 수이다. 리포트에 있는 줄이 파일에 없거나 리포트에 없는 줄이 파일에 있어도 어긋난 칸으로 센다. XLSX는 숫자 칸의 값이 리포트 값과 비트까지 같아야 하고, 숫자여야 할 칸에 글자가 들어 있으면 어긋난 칸이다. 「시트 구성」 행은 있어야 하는 시트와 파일의 시트 이름을 맞댄다. 계단 시트는 있고 없음만 본다. 진단 CSV와 XLSX의 진단 시트는 리포트의 진단 목록과 순서대로 줄마다 맞대며, 진단이 없는 run은 진단 CSV에 머리글만 있는지를 본다. 초별 값 시트의 초는 시험의 첫 초부터 센 번호로 적고, 유지 구간의 두 끝은 값 대신 리포트 값과의 차이만 적는다. 파일은 늘 그 run의 기본 표본 기준이고, 통과한 요청과 실패한 요청을 나눠 기록한 run(이 도구가 만드는 run은 모두 그렇다)에서 기본 표본은 통과한 요청이다. 맞댄 칸 하나하나는 --dump-exports를 주면 exports-<시험 id>.csv에 남는다.".to_string()));
    }
    if has_compare {
        defs.push(("비교 내보내기", "같은 시나리오로 run을 둘이나 셋 만든 뒤 비교 화면의 CSV·XLSX 내보내기를 내려받아 맞댄다. run마다의 값은 그 run의 리포트 값과, 변화율은 검증 도구가 두 run의 리포트 값으로 따로 계산한 값과 글자 하나까지 같아야 한다. XLSX는 값 칸이 숫자인지, 변화 칸의 화살표·글자가 약속과 같은지까지 본다. 기준 run을 바꿔 가며 내려받으므로 같은 run 묶음에서 행이 기준마다 한 벌씩 나온다. 비교 파일은 run마다 기본 기준(유지 구간을 준 run은 유지 구간)과 기본 표본의 값을 담는다. 「기다린 갈래」 행은 그 시험이 확인하려던 경우(기준이 0인 지표, 값이 없는 칸, 한쪽 run에만 있는 스텝, 60초로 잘린 값 등)가 받은 파일에 실제로 있었는지를 세며, 값은 나오지 않은 경우의 수이다. 비교 진단 CSV는 기준 run과 무관한 파일이라 한 번만 내려받고, 비교 XLSX의 진단 시트와 함께 run마다의 리포트 진단 목록과 순서대로 맞댄다.".to_string()));
    }
    for (k, v) in &defs {
        let _ = writeln!(h, "    <dt>{}</dt><dd>{}</dd>", esc(k), esc(v));
    }
    h.push_str("  </dl>\n");

    h.push_str("\n  <h3>결과 해석의 범위와 한계</h3>\n  <ul class=\"plain\">\n");
    let mut confirmed_extra = String::new();
    if redirect_all {
        confirmed_extra.push_str(" 리다이렉트를 따라간 요청은 한 건으로 센다.");
    }
    if fanout_all {
        confirmed_extra.push_str(
            " 부하기 여러 대로 나눈 run에서도 합계와 부하기별 건수가 정답 서버 기록과 맞는다.",
        );
    }
    if seconds_all_match {
        confirmed_extra.push_str(
            " 초마다의 요청 수·오류 수·상태 코드별 수·응답 시간 표본 수가 정답 서버 기록과 같았다.",
        );
    }
    if steady_all_match {
        confirmed_extra.push_str(
            " 유지 구간 기준 리포트의 요청 수·오류 수·상태 코드별 수가 그 구간의 정답 서버 기록과 같았다.",
        );
    }
    if over60_all_match {
        confirmed_extra
            .push_str(" 60초를 넘는 응답이 있는 run에서 잘림 표시가 켜지고 최대가 60초로 나왔다.");
    }
    if has_exports {
        confirmed_extra.push_str(" 내려받은 CSV·XLSX의 숫자가 리포트의 값과 같았다.");
    }
    if has_compare {
        confirmed_extra.push(' ');
        confirmed_extra.push_str(COMPARE_CONFIRMED);
    }
    let confirmed = if compare_only && total > 0 && mismatches.is_empty() && failures.is_empty() {
        format!("이 결과로 확인된 것: {COMPARE_CONFIRMED}")
    } else {
        confirmed_text(
            r.suite,
            matched,
            &mismatches,
            &failures,
            has_structure,
            total,
            &confirmed_extra,
        )
    };
    let steps_phrase = if !has_structure {
        "여러 스텝·반복·분기·parallel이 있는 시나리오의 집계, "
    } else if r.suite == Suite::Short {
        "반복·분기·parallel·준비 스텝이 있는 시나리오의 집계, "
    } else {
        ""
    };
    let fanout_phrase = if fanout_all {
        ""
    } else {
        "부하기 여러 대의 합산, "
    };
    let redirect_tail = if redirect_all {
        ""
    } else {
        ", 리다이렉트를 따라가는 요청의 건수 정의"
    };
    let seconds_phrase = if has_seconds {
        let short = r.suite == Suite::Short;
        let mut parts: Vec<&str> = Vec::new();
        match (steady_judged, short) {
            (false, false) => parts.push("유지 구간 기준"),
            (false, true) => parts.push("유지 구간 기준·표준편차"),
            (true, true) => parts.push("표준편차"),
            (true, false) => {}
        }
        if !over60_judged {
            parts.push("60초를 넘는 응답");
        }
        parts.push("초 경계에 걸린 요청의 초 배정");
        if steady_judged {
            parts.push("부하기 여러 대의 유지 구간");
        }
        parts.push("스텝별 초별 값");
        if over60_judged {
            parts.push("60초를 넘는 응답의 통과·실패 판정");
        }
        parts.join(", ")
    } else {
        "초별 창 값·유지 구간 기준·표준편차, 60초를 넘는 응답".to_string()
    };
    let export_phrase = match (has_exports, has_compare) {
        (true, false) => {
            "비교 내보내기·계단 내보내기·XLSX의 계단 시트·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)"
        }
        (true, true) => {
            "계단 내보내기·XLSX의 계단 시트·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트의 일치, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지, 비교 XLSX 변화 칸의 색, 통과한 요청 기준이 아닌 표본의 내보내기(내보내기는 늘 기본 표본이다), 파일에 실리지 않는 값(전송 실패 종류·조건 반복 종료 집계·보내지 못한 요청 수·묶음 응답 시간·부하기별 값·스텝별 두 기준 통계)"
        }
        (false, false) => {
            "CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치"
        }
        (false, true) => {
            "run 하나의 CSV·XLSX·인쇄 숫자(인쇄는 just verify-print가 따로 본다)와 리포트 API의 일치, 비교 XLSX 변화 칸의 색, 이 판의 run이 내지 않은 종류의 진단이 파일에 옳게 실리는지, 진단의 내용이 옳은지"
        }
    };
    let is_tools = r.suite == Suite::Tools;
    let side_by_side = if is_tools {
        ""
    } else {
        ", 다른 도구와의 나란한 비교"
    };
    let cannot = format!(
        "이 결과만으로 판단할 수 없는 것: 헤더까지 기준을 고른 run의 요약·판정 값(모든 시험을 본문까지 기준으로 돌리며, 헤더까지 값은 스텝별 두 기준 통계에서만 맞댄다), {steps_phrase}{fanout_phrase}{seconds_phrase}, {export_phrase}{side_by_side}, 부하기가 과부하일 때의 측정 오차{redirect_tail}."
    );
    let mut limits = vec![
        confirmed.as_str(),
        cannot.as_str(),
        "새 연결 요청에는 연결을 맺는 시간이 들어가 최대값의 위쪽은 판정하지 않는다.",
        "정답 서버와 부하기가 같은 PC에 있으면 서로 CPU를 나누어 쓴다. 부하기가 정답 서버와 다른 PC에 있는 구성은 이 검사의 범위 밖이다.",
    ];
    let tools_note = tools_line(r);
    if let Some(line) = &tools_note {
        limits.insert(
            2,
            "도구 견주기의 값(도구마다의 정답·값·차이)은 이 보고서가 아니라 같은 폴더의 raw.json의 tools에 있다.",
        );
        limits.insert(3, line.as_str());
    }
    if fanout_any {
        limits.push(
            "부하기 여러 대 시험의 부하기는 모두 이 PC에서 도는 프로세스이다. 부하기가 다른 PC에 있을 때의 합산은 이 검사의 범위 밖이다.",
        );
    }
    let edge_limit = format!(
        "초 경계 앞뒤 {margin}ms 안에 끝난 요청이 어느 초에 들어가는지는 이 검사가 보지 않는다."
    );
    if has_seconds {
        limits.push(edge_limit.as_str());
        limits.push("시험 도중 PC의 시계가 조정되면 초별 항목이 어긋날 수 있다.");
    }
    if steady_judged {
        limits.push("유지 구간 기준은 부하기 한 대로 돌린 VU 고정 run에서만 보았다.");
    }
    for l in limits {
        let _ = writeln!(h, "    <li>{}</li>", esc(l));
    }
    h.push_str("  </ul>\n</div>\n</body>\n</html>\n");
    h
}

fn unit_name(u: Unit) -> &'static str {
    match u {
        Unit::Count => "count",
        Unit::Micros => "micros",
        Unit::Millis => "millis",
        Unit::PerSec => "per_sec",
        Unit::Seconds => "seconds",
    }
}

fn reference_name(r: Reference) -> &'static str {
    match r {
        Reference::TruthServer => "truth_server",
        Reference::HandicapTotal => "handicap_total",
        Reference::Expected => "expected",
    }
}

fn source_name(s: Source) -> &'static str {
    match s {
        Source::Handicap => "handicap",
        Source::TruthServer => "truth_server",
    }
}

fn verdict_word(v: Verdict) -> &'static str {
    match v {
        Verdict::Match => "일치",
        Verdict::Mismatch => "불일치",
    }
}

fn case_json(c: &CaseResult, c_os: &str) -> Value {
    let mut v = json!({
        "id": c.id,
        "title": c.title,
        "condition": c.condition,
        "endings": {
            "responded": c.endings[0],
            "closed_before_response": c.endings[1],
            "closed_during_body": c.endings[2],
            "out_of_protocol": c.endings[3],
        },
        "new_conn_requests": c.new_conn_requests,
    });
    let obj = v.as_object_mut().expect("object");
    if let Some(id) = &c.run_id {
        obj.insert("run_id".to_string(), json!(id));
    }
    if c.compare {
        obj.insert("compare".to_string(), json!(true));
        if !c.run_ids.is_empty() {
            obj.insert("run_ids".to_string(), json!(c.run_ids));
        }
    }
    if let Some(rows) = &c.seconds {
        obj.insert("seconds".to_string(), rows.clone());
    }
    if let Some(info) = &c.steady {
        obj.insert("steady".to_string(), info.clone());
    }
    if let Some(w) = &c.wake {
        obj.insert(
            "wake_delay".to_string(),
            wake_json(w, c.stalls.as_ref(), c_os),
        );
    }
    if let Some(t) = &c.tools {
        obj.insert("tools".to_string(), case_tools_json(t, c_os));
    }
    if let Some((vus, iterations)) = c.tag_summary {
        let steps: Vec<Value> = c
            .step_new_conn
            .iter()
            .map(|(name, requests, new_conn)| {
                json!({"name": name, "requests": requests, "new_conn_requests": new_conn})
            })
            .collect();
        obj.insert("steps".to_string(), Value::Array(steps));
        obj.insert(
            "tags".to_string(),
            json!({"vus": vus, "iterations": iterations}),
        );
    }
    match &c.outcome {
        CaseOutcome::ExecFailed(reason) => {
            obj.insert("verdict".to_string(), json!("실행 실패"));
            obj.insert("reason".to_string(), json!(reason));
            obj.insert("items".to_string(), json!([]));
        }
        CaseOutcome::Skipped(reason) => {
            obj.insert("verdict".to_string(), json!("돌리지 않음"));
            obj.insert("reason".to_string(), json!(reason));
            obj.insert("items".to_string(), json!([]));
        }
        CaseOutcome::Compared(items) => {
            let all_match = items.iter().all(|i| i.verdict == Verdict::Match);
            obj.insert(
                "verdict".to_string(),
                json!(if all_match { "일치" } else { "불일치" }),
            );
            // 값이 없는 칸(NaN)은 json!이 null로 적는다.
            let rows: Vec<Value> = items
                .iter()
                .map(|i| {
                    json!({
                        "label": i.label,
                        "unit": unit_name(i.unit),
                        "truth": i.truth,
                        "measured": i.measured,
                        "lower": i.lower,
                        "upper": i.upper,
                        "verdict": verdict_word(i.verdict),
                        "note": i.note,
                        "reference": reference_name(i.reference),
                        "measured_by": source_name(i.measured_by),
                        "section": i.section,
                        "band_lower": i.band.map(|b| b.0),
                        "band_upper": i.band.map(|b| b.1),
                        "cells": i.cells,
                        "details": i.details,
                    })
                })
                .collect();
            obj.insert("items".to_string(), Value::Array(rows));
        }
    }
    v
}

fn wake_json(w: &WakeDelay, stalls: Option<&Stalls>, os: &str) -> Value {
    json!({
        "samples": w.n,
        "p50_us": w.p50_us,
        "p99_us": w.p99_us,
        "p999_us": w.p999_us,
        "max_us": w.max_us,
        "busy": w.busy(os),
        "stall_limit_us": stall_limit_us(os),
        "stalls": stalls.map(stalls_json),
    })
}

fn run_state_parts(s: &RunState) -> (&'static str, Option<&str>) {
    match s {
        RunState::Ran => ("ran", None),
        RunState::Failed(m) => ("failed", Some(m)),
        RunState::Skipped(m) => ("skipped", Some(m)),
    }
}

fn case_tools_json(t: &CaseTools, os: &str) -> Value {
    let runs: Vec<Value> = t
        .runs
        .iter()
        .map(|r| {
            let (state, reason) = run_state_parts(&r.state);
            json!({
                "name": r.kind.name(),
                "state": state,
                "reason": reason,
                "requests": r.requests,
                "new_conn_requests": r.new_conn_requests,
                "wake_delay": r.wake.as_ref().map(|w| wake_json(w, r.stalls.as_ref(), os)),
            })
        })
        .collect();
    let rows: Vec<Value> = t
        .rows
        .iter()
        .map(|row| {
            let cells: Vec<Value> = row
                .cells
                .iter()
                .map(|c| match c.state {
                    CellState::Value { truth, measured } => json!({
                        "tool": c.tool.name(),
                        "state": "value",
                        "truth": truth,
                        "measured": measured,
                        "diff": measured - truth,
                    }),
                    CellState::NotApplicable => json!({
                        "tool": c.tool.name(),
                        "state": "not_applicable",
                        "truth": null,
                        "measured": null,
                        "diff": null,
                    }),
                })
                .collect();
            json!({
                "label": row.label,
                "unit": unit_name(row.unit),
                "handicap_largest": row.handicap_largest,
                "cells": cells,
            })
        })
        .collect();
    json!({
        "order": t.order.iter().map(|k| k.name()).collect::<Vec<_>>(),
        "runs": runs,
        "rows": rows,
    })
}

fn tools_status_json(s: &ToolStatus) -> Value {
    json!({
        "name": s.kind.name(),
        "state": if s.skipped.is_some() { "skipped" } else { "ran" },
        "version": s.version,
        "reason": s.skipped,
    })
}

fn stalls_json(s: &Stalls) -> Value {
    let mut v = json!({"count": s.count, "max_us": s.max_us});
    if let Some(n) = &s.numbered {
        let obj = v.as_object_mut().expect("object");
        let seconds: Vec<Value> = n
            .seconds
            .iter()
            .map(|x| json!({"second": x.second, "count": x.count, "max_us": x.max_us}))
            .collect();
        obj.insert("seconds".to_string(), Value::Array(seconds));
        obj.insert("hidden_seconds".to_string(), json!(n.hidden_seconds));
        obj.insert(
            "outside".to_string(),
            json!({"seconds": n.outside_seconds, "max_us": n.outside_max_us}),
        );
    }
    v
}

pub fn raw_json(r: &SuiteResult) -> Value {
    let mut v = json!({
        "version": r.version,
        "started_utc": r.started_utc,
        "os": r.os,
        "cores": r.cores,
        "elapsed_secs": r.elapsed_secs,
        "tolerances_measured_here": r.tolerances_measured_here,
        "edge_margin_ms": r.edge_margin_ms,
        "edge_margin_default": r.edge_margin_default,
        "only": r.only,
        "suite": match r.suite {
            Suite::Full => "full",
            Suite::Short => "short",
            Suite::Print => "print",
            Suite::Tools => "tools",
        },
        "cases": r.cases.iter().map(|c| case_json(c, r.os)).collect::<Vec<_>>(),
    });
    if r.suite == Suite::Tools {
        v.as_object_mut().expect("object").insert(
            "tools".to_string(),
            Value::Array(r.tools.iter().map(tools_status_json).collect()),
        );
    }
    v
}

const LARGEST_LINES_CAP: usize = 20;

fn tools_runs(r: &SuiteResult) -> impl Iterator<Item = &ToolRun> {
    r.cases
        .iter()
        .filter_map(|c| c.tools.as_ref())
        .flat_map(|t| t.runs.iter())
}

/// 도구 견주기 판의 터미널 한 줄. 다른 판은 None.
pub fn tools_line(r: &SuiteResult) -> Option<String> {
    if r.suite != Suite::Tools {
        return None;
    }
    let statuses: Vec<String> = r
        .tools
        .iter()
        .map(|s| match (&s.version, s.skipped) {
            (_, Some(reason)) => format!("{} 돌리지 않음({reason})", s.kind.title()),
            (Some(v), None) => format!("{} {v}", s.kind.title()),
            (None, None) => s.kind.title().to_string(),
        })
        .collect();
    let rows = r
        .cases
        .iter()
        .filter_map(|c| c.tools.as_ref())
        .flat_map(|t| t.rows.iter());
    let (judged, marked) = rows.fold((0usize, 0usize), |(j, m), row| match row.handicap_largest {
        Some(true) => (j + 1, m + 1),
        Some(false) => (j + 1, m),
        None => (j, m),
    });
    let largest = if judged == 0 {
        "Handicap의 차이가 가장 큰 줄: 견줄 수 없음".to_string()
    } else {
        format!("Handicap의 차이가 가장 큰 줄 {marked}개")
    };
    let failed = tools_runs(r)
        .filter(|run| matches!(run.state, RunState::Failed(_)))
        .count();
    Some(format!(
        "도구 견주기: {} · {largest} · 실행 실패 {failed}건",
        statuses.join(", ")
    ))
}

/// 「Handicap의 차이가 가장 큼」으로 표시한 줄을 한 줄씩. 20줄을 넘으면 나머지 수 한 줄.
pub fn largest_lines(r: &SuiteResult) -> Vec<String> {
    let mut all = Vec::new();
    for c in &r.cases {
        let Some(t) = &c.tools else { continue };
        for row in t
            .rows
            .iter()
            .filter(|row| row.handicap_largest == Some(true))
        {
            let diffs: Vec<String> = row
                .cells
                .iter()
                .filter_map(|cell| match cell.state {
                    CellState::Value { truth, measured } => Some(format!(
                        "{} {}",
                        cell.tool.title(),
                        fmt_diff(measured - truth, row.unit)
                    )),
                    CellState::NotApplicable => None,
                })
                .collect();
            all.push(format!(
                "  {} · {} · {}",
                c.id,
                row.label,
                diffs.join(" · ")
            ));
        }
    }
    if all.len() > LARGEST_LINES_CAP {
        let rest = all.len() - LARGEST_LINES_CAP;
        all.truncate(LARGEST_LINES_CAP);
        all.push(format!("  … 그 밖 {rest}줄"));
    }
    all
}

/// 터미널에 찍는 한 줄 요약.
pub fn summary_line(r: &SuiteResult) -> String {
    let mut total = 0;
    let mut matched = 0;
    let mut failed = 0;
    let mut skipped = 0;
    for c in &r.cases {
        match &c.outcome {
            CaseOutcome::Compared(items) => {
                total += items.len();
                matched += items.iter().filter(|i| i.verdict == Verdict::Match).count();
            }
            CaseOutcome::ExecFailed(_) => failed += 1,
            CaseOutcome::Skipped(_) => skipped += 1,
        }
    }
    let skipped_note = if skipped > 0 {
        format!(", 돌리지 않음 {skipped}건")
    } else {
        String::new()
    };
    format!("{matched} / {total} 항목 일치, 실행 실패 {failed}건{skipped_note}")
}

/// 멈춤이 있었던 시험을 한 줄로. 없으면 None.
pub fn stall_line(r: &SuiteResult) -> Option<String> {
    let parts: Vec<String> = r
        .cases
        .iter()
        .filter_map(|c| {
            let s = c.stalls.as_ref().filter(|s| s.count >= 1)?;
            Some(format!(
                "{}({}번, 가장 긴 {})",
                c.id,
                grouped(s.count as f64, 0),
                micros_text(s.max_us)
            ))
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(format!("멈춤이 있었던 시험: {}", parts.join(", ")))
    }
}

/// 종료 코드 0 여부. 돌리지 않은 시험은 판정이 아니므로 통과로 센다. 도구 실행 실패는 통과가 아니다.
pub fn all_pass(r: &SuiteResult) -> bool {
    r.cases.iter().all(|c| match &c.outcome {
        CaseOutcome::Compared(items) => items.iter().all(|i| i.verdict == Verdict::Match),
        CaseOutcome::ExecFailed(_) => false,
        CaseOutcome::Skipped(_) => true,
    }) && !tools_runs(r).any(|run| matches!(run.state, RunState::Failed(_)))
}

fn ending_name(e: Ending) -> &'static str {
    match e {
        Ending::Responded => "responded",
        Ending::ClosedBeforeResponse => "closed_before_response",
        Ending::ClosedDuringBody => "closed_during_body",
        Ending::OutOfProtocol => "out_of_protocol",
    }
}

pub fn requests_csv(log: &CaseLog) -> String {
    let mut out = String::from(
        "seq,first_on_conn,head_us,body_us,status,body_bytes,ending,step,v,i,l,read_ms,sent_ms\n",
    );
    let opt = |v: Option<u64>| v.map_or(String::new(), |x| x.to_string());
    let base_us = log
        .records
        .iter()
        .map(|r| r.wall_read_us)
        .min()
        .map_or(0, |m| m - m % 1_000_000);
    for r in &log.records {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{}",
            r.seq,
            r.first_on_conn,
            opt(r.head_us()),
            opt(r.body_us()),
            r.status,
            r.body_bytes,
            ending_name(r.ending),
            r.tags.step,
            opt(r.tags.v.map(u64::from)),
            opt(r.tags.i.map(u64::from)),
            opt(r.tags.l.map(u64::from)),
            r.wall_read_us.saturating_sub(base_us) / 1_000,
            opt(r.wall_sent_us.map(|s| s.saturating_sub(base_us) / 1_000)),
        );
    }
    out
}
