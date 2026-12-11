//! 도구 견주기 판 보고서의 요약·정의 표·한계 글. 모양은 목업 `docs/superpowers/mockups/2026-12-10-verify-tools-report.html`의 「안 A」.

use std::fmt::Write as _;

use crate::compare::Unit;
use crate::driver::{CaseTools, SuiteResult, ToolStatus};
use crate::report::{esc, fmt_diff_in_row, fmt_value, grouped, micros_text, tools_runs};
use crate::tools::{ALL_TOOLS, CellState, RowGroup, ToolKind, ToolRow};
use crate::tools_run::{RunState, ToolRun};

/// 도구 견주기 판의 `<style>` 끝에만 덧붙이는 규칙.
pub(crate) const TOOLS_STYLE: &str = r#"
  h4.tools { margin:22px 0 4px; font-size:14px; }
  .verdict.tools { background:#eef0fb; border-color:#c7cbf3; } .verdict.tools .big { color:var(--accent); }
  .chip.big { background:#eef0fb; color:var(--accent); }
  tr.mk td { background:#f6f7fe; }
  td.na { color:var(--sub); }
  table.runs { margin:4px 0 8px; } table.runs td, table.runs th { font-size:12.5px; padding:3px 10px; }
  table.ta td { vertical-align:top; } table.ta td .meta { font-size:11.5px; }
  table.defs td { vertical-align:top; } table.defs td:first-child { white-space:nowrap; font-weight:600; }
  code { font-size:0.92em; }"#;

const SKIP_CHIP: &str = "<span class=\"chip skip\">돌리지 않음</span>";

fn status_of(r: &SuiteResult, kind: ToolKind) -> Option<&ToolStatus> {
    r.tools.iter().find(|s| s.kind == kind)
}

/// (따진 줄, 표시가 붙은 줄). 따진 줄 = `handicap_largest`가 `Some`인 줄.
pub(crate) fn largest_counts(r: &SuiteResult) -> (usize, usize) {
    r.cases
        .iter()
        .filter_map(|c| c.tools.as_ref())
        .flat_map(|t| t.rows.iter())
        .fold((0, 0), |(j, m), row| match row.handicap_largest {
            Some(true) => (j + 1, m + 1),
            Some(false) => (j + 1, m),
            None => (j, m),
        })
}

fn run_count(r: &SuiteResult, kind: ToolKind, failed: bool) -> usize {
    tools_runs(r)
        .filter(|run| run.kind == kind)
        .filter(|run| {
            if failed {
                matches!(run.state, RunState::Failed(_))
            } else {
                matches!(run.state, RunState::Ran)
            }
        })
        .count()
}

fn status_cell(r: &SuiteResult, kind: ToolKind) -> String {
    if kind == ToolKind::Handicap {
        return esc(&r.version);
    }
    match status_of(r, kind) {
        None => SKIP_CHIP.to_string(),
        Some(s) => match (&s.version, s.skipped) {
            (_, Some(reason)) => format!("{SKIP_CHIP} {}", esc(reason)),
            (Some(v), None) => esc(v),
            (None, None) => String::new(),
        },
    }
}

/// 정의 표의 열 머리글: `Handicap 0.19.0` · `k6 2.4.0` · `k6 (돌리지 않음)`.
fn defs_header(r: &SuiteResult, kind: ToolKind) -> String {
    let title = kind.title();
    if kind == ToolKind::Handicap {
        return format!("{title} {}", esc(&r.version));
    }
    match status_of(r, kind) {
        Some(s) if s.skipped.is_none() => match &s.version {
            Some(v) => format!("{title} {}", esc(v)),
            None => title.to_string(),
        },
        _ => format!("{title} (돌리지 않음)"),
    }
}

pub(crate) fn summary_html(r: &SuiteResult) -> String {
    let mut h = String::from("\n  <h3>도구 견주기 요약</h3>\n  <table>\n");
    h.push_str(
        "    <tr><th>도구</th><th class=\"l\">상태</th><th>돌린 시험</th><th>실행 실패</th></tr>\n",
    );
    for kind in ALL_TOOLS {
        let _ = writeln!(
            h,
            "    <tr><td>{}</td><td class=\"l\">{}</td><td>{}</td><td>{}</td></tr>",
            kind.title(),
            status_cell(r, kind),
            run_count(r, kind, false),
            run_count(r, kind, true)
        );
    }
    h.push_str("  </table>\n");
    let (judged, marked) = largest_counts(r);
    if judged == 0 {
        h.push_str("  <div class=\"verdict tools\">\n    <div class=\"big\">견줄 수 없음</div>\n    <div class=\"txt\">견줄 다른 도구가 끝까지 돈 시험이 없어 Handicap의 차이가 가장 큰 줄을 따지지 않았다.</div>\n  </div>\n");
    } else {
        let _ = write!(
            h,
            "  <div class=\"verdict tools\">\n    <div class=\"big\">{marked} / {judged}줄</div>\n    <div class=\"txt\"><b>Handicap의 차이가 가장 큰 줄</b>(견준 {judged}줄 가운데). 이 표시는 볼 곳을 가리킬 뿐 Handicap의 판정을 바꾸지 않는다 — 차이에는 도구마다 다른 정의가 함께 들어 있다(아래 「도구별 응답 시간의 정의」).</div>\n  </div>\n"
        );
    }
    h
}

pub(crate) fn defs_html(r: &SuiteResult) -> String {
    let mut h = String::from(
        "\n  <h3>도구별 응답 시간의 정의</h3>\n  <table class=\"defs\">\n    <tr><th></th>",
    );
    for kind in ALL_TOOLS {
        let _ = write!(h, "<th class=\"l\">{}</th>", defs_header(r, kind));
    }
    h.push_str("</tr>\n");
    let rows: [(&str, [&str; 3]); 6] = [
        (
            "본문까지",
            [
                "요청을 보내기 시작하기 전부터 본문을 다 받을 때까지",
                "<code>http_req_duration</code> — 요청을 보내기 시작할 때부터 본문을 다 받을 때까지",
                "결과 파일의 <code>elapsed</code> — 본문을 다 받을 때까지",
            ],
        ),
        (
            "헤더까지",
            [
                "요청을 보내기 시작하기 전부터 응답 머리를 받을 때까지",
                "<code>http_req_waiting</code> — 요청을 다 보낸 뒤부터 응답의 첫 바이트까지",
                "없음(해당 없음) — <code>Latency</code>는 응답 머리까지의 시간이 아니다",
            ],
        ),
        (
            "새 연결의 첫 요청",
            [
                "연결 맺는 시간이 들어간다",
                "들어가지 않는다(따로 잰다)",
                "들어간다",
            ],
        ),
        (
            "값의 자릿수",
            [
                "유효 숫자 셋(히스토그램)",
                "µs",
                "정수 ms — 차이에 1ms까지의 자릿수 몫이 들어간다",
            ],
        ),
        (
            "백분위 계산",
            [
                "히스토그램에서",
                "표본 사이를 보간",
                "검증 도구가 표본에서 직접(정답과 같은 식)",
            ],
        ),
        (
            "초당 도착 수 고정 시험",
            [
                "슬롯 수까지 동시에 · 연결 재사용",
                "슬롯 수까지 동시에 · 연결 재사용",
                "요청마다 새 연결 · 동시에 도는 수의 상한 없음 · 일정이 끝나면 진행 중인 요청을 끊음",
            ],
        ),
    ];
    for (name, cols) in rows {
        let _ = write!(h, "    <tr><td>{name}</td>");
        for c in cols {
            let _ = write!(h, "<td class=\"l\">{c}</td>");
        }
        h.push_str("</tr>\n");
    }
    h.push_str("    <tr><td>맞댄 정답 구간</td><td class=\"l\" colspan=\"3\">본문까지 = 정답 서버가 요청을 다 읽은 때부터 본문 마지막 조각을 쓰기 직전까지 · 응답 머리까지 = 요청을 다 읽은 때부터 응답 머리를 쓰기 직전까지. 백분위의 정답은 가장 가까운 순번이다. 도구마다 그 도구가 보낸 요청의 기록에서 따로 계산한다.</td></tr>\n  </table>\n");
    h
}

pub(crate) fn limits_text() -> &'static str {
    "도구 견주기에서 이 결과만으로 판단할 수 없는 것: 한 PC에서 한 번 돌린 결과다 · 정답 서버도 같은 PC에서 돈다 · k6·JMeter의 차이에는 허용 폭이 없다(일치·불일치를 붙이지 않는다) · 차이에는 도구마다 다른 정의가 함께 들어 있다 · 부하를 만드는 힘(최대 초당 요청 수)은 재지 않았다 · 여러 스텝 시나리오는 견주지 않았다."
}
const OPEN_MODEL_NOTE: &str = "이 시험의 JMeter는 조건이 다르다: 요청마다 새 연결을 맺고(모든 값이 연결 맺는 시간을 품는다), 동시에 도는 수의 상한이 없으며(Handicap·k6는 슬롯 수까지), 일정이 끝나면 진행 중인 요청을 끊는다(그 요청은 「응답 없음」으로 센다).";

const CASES_LEGEND: &str = "차이 = 도구의 값 − 정답 서버의 값. 정답은 도구마다 그 도구가 보낸 요청의 기록에서 따로 계산한다(도구마다 다른 실행이라 정답 값도 조금씩 다르다). 「가장 큼」 = 그 줄에서 Handicap의 차이가 다른 도구의 차이보다 정해 둔 여유 넘게 크다.";

fn group_title(group: RowGroup) -> &'static str {
    match group {
        RowGroup::Count => "건수",
        RowGroup::Body => "응답 시간 — 본문을 다 받을 때까지",
        RowGroup::Header => "응답 시간 — 헤더까지",
    }
}

fn wake_text(r: &SuiteResult, run: &ToolRun) -> String {
    let Some(w) = &run.wake else {
        return "재지 않음".to_string();
    };
    let mut t = format!("p99.9 {}", micros_text(w.p999_us));
    if w.busy(r.os) == Some(true) {
        t.push_str(" · PC가 바빴다");
    }
    if let Some(s) = run.stalls.as_ref().filter(|s| s.count >= 1) {
        let _ = write!(
            t,
            " · 멈춤 {}번(가장 긴 {})",
            grouped(s.count as f64, 0),
            micros_text(s.max_us)
        );
    }
    t
}

fn run_line(r: &SuiteResult, t: &CaseTools, run: &ToolRun) -> String {
    let nth = t
        .order
        .iter()
        .position(|k| *k == run.kind)
        .map_or_else(String::new, |i| format!("{}번째", i + 1));
    let head = format!("<td>{}</td><td>{nth}</td>", run.kind.title());
    let (chip, reason) = match &run.state {
        RunState::Ran => {
            return format!(
                "<tr>{head}<td>{}</td><td>{}</td><td class=\"l\">{}</td></tr>",
                grouped(run.requests as f64, 0),
                grouped(run.new_conn_requests as f64, 0),
                wake_text(r, run)
            );
        }
        RunState::Failed(reason) => ("<span class=\"chip bad\">실행 실패</span>", reason),
        RunState::Skipped(reason) => (SKIP_CHIP, reason),
    };
    format!(
        "<tr>{head}<td colspan=\"3\" class=\"l\">{chip} <span class=\"meta\">{}</span></td></tr>",
        esc(reason)
    )
}

fn value_cell(row: &ToolRow, kind: ToolKind) -> String {
    match row.cells.iter().find(|c| c.tool == kind).map(|c| &c.state) {
        None => "<td class=\"na\">—</td>".to_string(),
        Some(CellState::NotApplicable) => "<td class=\"na\">해당 없음</td>".to_string(),
        Some(CellState::Value { truth, measured }) => {
            let unit: Unit = row.unit;
            format!(
                "<td><b>{}</b><br><span class=\"meta\">{} → {}</span></td>",
                fmt_diff_in_row(measured - truth, unit, *truth, *measured),
                fmt_value(*truth, unit),
                fmt_value(*measured, unit)
            )
        }
    }
}

fn compare_table(rows: &[ToolRow]) -> String {
    let mut h = String::from(
        "<table class=\"ta\"><tr><th>줄</th><th>Handicap</th><th>k6</th><th>JMeter</th><th>표시</th></tr>\n",
    );
    let mut prev: Option<RowGroup> = None;
    for row in rows {
        if prev != Some(row.group) {
            let _ = writeln!(
                h,
                "<tr class=\"sub\"><td colspan=\"5\">{}</td></tr>",
                group_title(row.group)
            );
            prev = Some(row.group);
        }
        let (tr, mark) = match row.handicap_largest {
            Some(true) => (
                "<tr class=\"mk\">",
                "<span class=\"chip big\">가장 큼</span>",
            ),
            None => ("<tr>", "<span class=\"meta\">견줄 수 없음</span>"),
            Some(false) => ("<tr>", ""),
        };
        let _ = write!(h, "{tr}<td>{}</td>", esc(row.short_label()));
        for kind in ALL_TOOLS {
            h.push_str(&value_cell(row, kind));
        }
        let _ = writeln!(h, "<td>{mark}</td></tr>");
    }
    h.push_str("</table>\n");
    h
}

/// 「도구 견주기 — 시험별」 절. `tools`가 없는 시험은 건너뛴다.
pub(crate) fn cases_html(r: &SuiteResult) -> String {
    let mut h = String::from("\n  <h3>도구 견주기 — 시험별</h3>\n");
    let _ = writeln!(h, "  <p class=\"legend\">{CASES_LEGEND}</p>");
    for (n, c) in r.cases.iter().enumerate() {
        let Some(t) = &c.tools else { continue };
        let _ = writeln!(
            h,
            "<h4 class=\"tools\">{}. {} <span class=\"meta\" style=\"font-weight:400\">· {}</span></h4>",
            n + 1,
            esc(c.title),
            esc(&c.condition)
        );
        let order: Vec<&str> = t.order.iter().map(|k| k.title()).collect();
        let _ = writeln!(h, "<p class=\"note\">돈 차례: {}</p>", order.join(" → "));
        h.push_str("<table class=\"runs\"><tr><th>도구</th><th>돈 차례</th><th>요청 수</th><th>새 연결 요청</th><th class=\"l\">깨어남 지연(그 도구가 도는 동안의 PC)</th></tr>\n");
        for kind in ALL_TOOLS {
            if let Some(run) = t.runs.iter().find(|run| run.kind == kind) {
                let _ = writeln!(h, "{}", run_line(r, t, run));
            }
        }
        h.push_str("</table>\n");
        let jmeter_ran = t
            .runs
            .iter()
            .any(|run| run.kind == ToolKind::JMeter && !matches!(run.state, RunState::Skipped(_)));
        if t.open_model && jmeter_ran {
            let _ = writeln!(h, "<p class=\"pcnote\">{OPEN_MODEL_NOTE}</p>");
        }
        if t.rows.is_empty() {
            h.push_str("<p class=\"note\">이 시험에서 끝까지 돈 도구가 없어 견줄 줄이 없다.</p>\n");
        } else {
            h.push_str(&compare_table(&t.rows));
        }
    }
    h
}
