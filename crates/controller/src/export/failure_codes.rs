//! 실패 응답 코드(body-check B3, ADR-0072)의 내보내기 — CSV 덧붙인 묶음과 XLSX `FailureFields` 시트.
//! 두 표면은 같은 줄 목록(`rows_of`)에서 나온다. 서버 값이라 `Debug`·로그로 찍지 않는다.

use super::{XLSX_MAX_ROWS, csv_text, failure_kinds_plan, failure_kinds_truncated_text, put_text};
use crate::report::{
    FailureFieldCounts, FailureFieldsReport, FirstMessage, MessageState, ReportJson, ReportStep,
};
use rust_xlsxwriter::Workbook;
use std::collections::HashMap;

const CSV_HEAD: [&str; 8] = [
    "step_id",
    "kind",
    "code",
    "code_truncated",
    "count",
    "message_state",
    "message",
    "message_truncated",
];

const XLSX_HEAD: [&str; 14] = [
    "step_id",
    "name",
    "kind",
    "label",
    "code",
    "code_truncated",
    "count",
    "message_state",
    "message",
    "message_truncated",
    "code_path",
    "message_path",
    "max_values",
    "max_chars",
];

/// 한 줄(스텝 하나의 코드 한 줄·갈래 한 줄·기록 없음 한 줄).
struct Line<'a> {
    step: &'a ReportStep,
    fields: &'a FailureFieldsReport,
    kind: &'static str,
    label: &'static str,
    code: Option<&'a str>,
    code_truncated: Option<bool>,
    count: Option<u64>,
    message_state: &'static str,
    message: Option<&'a str>,
    message_truncated: Option<bool>,
}

pub(super) fn has_fields(report: &ReportJson) -> bool {
    report.steps.iter().any(|s| s.failure_fields.is_some())
}

fn message_cells(m: &MessageState) -> (&'static str, Option<&str>, Option<bool>) {
    match m {
        MessageState::Same { text, truncated } => ("same", Some(text), Some(*truncated)),
        MessageState::NoMessage => ("no_message", None, None),
        MessageState::Varies { first } => match first {
            FirstMessage::Text { text, truncated } => ("varies", Some(text), Some(*truncated)),
            FirstMessage::NoMessage => ("varies_no_message", None, None),
            FirstMessage::Unrecorded => ("varies_unrecorded", None, None),
        },
        MessageState::Unknown => ("unknown", None, None),
    }
}

/// 키 가진 스텝마다 `report.steps` 순서로: 코드 줄들(서버 순서) + 갈래 다섯 줄, 기록이 없으면
/// 오류가 있을 때만 `not_recorded` 한 줄.
fn rows_of(report: &ReportJson) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    for step in &report.steps {
        let Some(fields) = &step.failure_fields else {
            continue;
        };
        let base = |kind, label, count| Line {
            step,
            fields,
            kind,
            label,
            code: None,
            code_truncated: None,
            count,
            message_state: "",
            message: None,
            message_truncated: None,
        };
        match &fields.counts {
            None => {
                if step.error_count > 0 {
                    out.push(base("not_recorded", "기록 없음", None));
                }
            }
            Some(FailureFieldCounts {
                codes,
                no_body,
                not_json,
                missing,
                not_scalar,
                other,
            }) => {
                for c in codes {
                    let (state, message, message_truncated) = match &c.message {
                        Some(m) => message_cells(m),
                        None => ("", None, None),
                    };
                    out.push(Line {
                        code: Some(&c.value),
                        code_truncated: Some(c.truncated),
                        message_state: state,
                        message,
                        message_truncated,
                        ..base("code", "코드", Some(c.count))
                    });
                }
                for (kind, label, n) in [
                    ("no_body", "값을 뽑지 못함 — 본문 없음", *no_body),
                    ("not_json", "값을 뽑지 못함 — JSON 아님", *not_json),
                    ("missing", "값을 뽑지 못함 — 칸 없음", *missing),
                    ("not_scalar", "값을 뽑지 못함 — 객체·배열·null", *not_scalar),
                    ("other", "그 밖의 값", *other),
                ] {
                    out.push(base(kind, label, Some(n)));
                }
            }
        }
    }
    out
}

fn bool_text(b: Option<bool>) -> String {
    b.map(|b| b.to_string()).unwrap_or_default()
}

/// CSV 묶음: 빈 줄 + 머리 + 줄들. 키 가진 스텝이 없으면 `out` 그대로.
pub(super) fn write_csv_block(out: Vec<u8>, report: &ReportJson) -> Vec<u8> {
    if !has_fields(report) {
        return out;
    }
    let mut out = out;
    out.push(b'\n');
    let mut w = csv::Writer::from_writer(out);
    w.write_record(CSV_HEAD).expect("csv header");
    for l in rows_of(report) {
        w.write_record([
            csv_text(&l.step.step_id).into_owned(),
            l.kind.to_string(),
            l.code.map(|c| csv_text(c).into_owned()).unwrap_or_default(),
            bool_text(l.code_truncated),
            l.count.map(|n| n.to_string()).unwrap_or_default(),
            l.message_state.to_string(),
            l.message
                .map(|m| csv_text(m).into_owned())
                .unwrap_or_default(),
            bool_text(l.message_truncated),
        ])
        .expect("csv row");
    }
    w.into_inner().expect("csv flush")
}

/// `FailureFields` 시트(`FailureKinds` 바로 뒤에 부른다). 키 가진 스텝이 없으면 시트를 만들지 않는다.
pub(super) fn write_sheet(wb: &mut Workbook, report: &ReportJson, names: &HashMap<String, String>) {
    write_sheet_limited(wb, report, names, XLSX_MAX_ROWS);
}

fn write_sheet_limited(
    wb: &mut Workbook,
    report: &ReportJson,
    names: &HashMap<String, String>,
    max_rows: usize,
) {
    if !has_fields(report) {
        return;
    }
    let ws = wb.add_worksheet();
    ws.set_name("FailureFields").expect("sheet name");
    for (c, h) in XLSX_HEAD.iter().enumerate() {
        put_text(ws, 0, c as u16, h);
    }
    let lines = rows_of(report);
    let (keep, dropped) = failure_kinds_plan(lines.len(), max_rows);
    for (i, l) in lines.iter().take(keep).enumerate() {
        let r = (i + 1) as u32;
        put_text(ws, r, 0, &l.step.step_id);
        if let Some(name) = names.get(&l.step.step_id) {
            put_text(ws, r, 1, name);
        }
        put_text(ws, r, 2, l.kind);
        put_text(ws, r, 3, l.label);
        if let Some(code) = l.code {
            put_text(ws, r, 4, code);
        }
        if let Some(t) = l.code_truncated {
            ws.write_boolean(r, 5, t).expect("w");
        }
        if let Some(n) = l.count {
            ws.write_number(r, 6, n as f64).expect("w");
        }
        if !l.message_state.is_empty() {
            put_text(ws, r, 7, l.message_state);
        }
        if let Some(m) = l.message {
            put_text(ws, r, 8, m);
        }
        if let Some(t) = l.message_truncated {
            ws.write_boolean(r, 9, t).expect("w");
        }
        put_text(ws, r, 10, &l.fields.code_path);
        if let Some(p) = &l.fields.message_path {
            put_text(ws, r, 11, p);
        }
        ws.write_number(r, 12, l.fields.max_values as f64)
            .expect("w");
        ws.write_number(r, 13, l.fields.max_chars as f64)
            .expect("w");
    }
    if let Some(d) = dropped {
        put_text(ws, (keep + 1) as u32, 0, &failure_kinds_truncated_text(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::tests::{report_with_steps, step};
    use crate::report::FailureCodeRow;

    fn code(v: &str, n: u64, m: Option<MessageState>) -> FailureCodeRow {
        FailureCodeRow {
            value: v.into(),
            truncated: false,
            count: n,
            message: m,
        }
    }

    fn counts(codes: Vec<FailureCodeRow>, nb: u64, nj: u64, mi: u64) -> FailureFieldCounts {
        FailureFieldCounts {
            codes,
            no_body: nb,
            not_json: nj,
            missing: mi,
            not_scalar: 0,
            other: 0,
        }
    }

    fn fstep(
        id: &str,
        errors: u64,
        msg_path: Option<&str>,
        c: Option<FailureFieldCounts>,
    ) -> ReportStep {
        let mut s = step(id, 100, 10);
        s.error_count = errors;
        s.failure_fields = Some(FailureFieldsReport {
            code_path: "$.code".into(),
            message_path: msg_path.map(String::from),
            max_values: 100,
            max_chars: 200,
            counts: c,
        });
        s
    }

    fn block(r: &ReportJson) -> String {
        String::from_utf8(write_csv_block(Vec::new(), r)).unwrap()
    }

    fn same(t: &str) -> MessageState {
        MessageState::Same {
            text: t.into(),
            truncated: false,
        }
    }

    #[test]
    fn csv_block_rows_and_zero_branches() {
        let varies = MessageState::Varies {
            first: FirstMessage::Text {
                text: "주문 user_4821의 결제 수단이 만료되었습니다".into(),
                truncated: false,
            },
        };
        let s = fstep(
            "01J9ORDER",
            208,
            Some("$.message"),
            Some(counts(
                vec![
                    code("E1001", 150, Some(same("재고가 부족합니다"))),
                    code("E2002", 40, Some(varies)),
                    code("E3003", 6, Some(MessageState::NoMessage)),
                ],
                0,
                8,
                4,
            )),
        );
        let r = report_with_steps(vec![s]);
        assert_eq!(
            block(&r),
            "\nstep_id,kind,code,code_truncated,count,message_state,message,message_truncated\n\
01J9ORDER,code,E1001,false,150,same,재고가 부족합니다,false\n\
01J9ORDER,code,E2002,false,40,varies,주문 user_4821의 결제 수단이 만료되었습니다,false\n\
01J9ORDER,code,E3003,false,6,no_message,,\n\
01J9ORDER,no_body,,,0,,,\n\
01J9ORDER,not_json,,,8,,,\n\
01J9ORDER,missing,,,4,,,\n\
01J9ORDER,not_scalar,,,0,,,\n\
01J9ORDER,other,,,0,,,\n"
        );
    }

    #[test]
    fn csv_absent_without_key() {
        let r = report_with_steps(vec![step("a", 10, 5)]);
        assert_eq!(write_csv_block(b"x\n".to_vec(), &r), b"x\n".to_vec());
    }

    #[test]
    fn csv_not_recorded_only_with_errors() {
        let r = report_with_steps(vec![
            fstep("sid", 3, None, None),
            fstep("zero", 0, None, None),
        ]);
        let b = block(&r);
        assert!(b.ends_with("sid,not_recorded,,,,,,\n"), "{b}");
        assert!(!b.contains("zero"), "{b}");
        // 모든 스텝이 오류 0이어도 키가 있으니 묶음(머리)은 있다.
        let r = report_with_steps(vec![fstep("zero", 0, None, None)]);
        assert!(block(&r).contains("step_id,kind"));
    }

    #[test]
    fn csv_formula_guard_and_newlines() {
        let s = fstep(
            "s",
            1,
            Some("$.message"),
            Some(counts(
                vec![code("=HYPERLINK(\"x\")", 1, Some(same("-1\r\n2")))],
                0,
                0,
                0,
            )),
        );
        let b = block(&report_with_steps(vec![s]));
        let mut rd = csv::ReaderBuilder::new()
            .flexible(false)
            .from_reader(b.trim_start_matches('\n').as_bytes());
        let recs: Vec<csv::StringRecord> = rd.records().map(|r| r.unwrap()).collect();
        assert_eq!(recs.len(), 6); // 코드 1 + 갈래 5
        assert_eq!(recs[0].len(), 8);
        assert!(recs[0][2].starts_with("'=HYPERLINK"), "{:?}", recs[0]);
        assert!(recs[0][6].starts_with("'-1"), "{:?}", recs[0]);
        assert_eq!(&recs[0][6], "'-1\r\n2");
    }

    #[test]
    fn csv_message_state_words() {
        let mk = |m: Option<MessageState>, path: Option<&str>| {
            let s = fstep("s", 1, path, Some(counts(vec![code("E", 1, m)], 0, 0, 0)));
            let b = block(&report_with_steps(vec![s]));
            b.lines().nth(2).unwrap().to_string()
        };
        let vnm = MessageState::Varies {
            first: FirstMessage::NoMessage,
        };
        let vur = MessageState::Varies {
            first: FirstMessage::Unrecorded,
        };
        assert_eq!(
            mk(Some(vnm), Some("$.m")),
            "s,code,E,false,1,varies_no_message,,"
        );
        assert_eq!(
            mk(Some(vur), Some("$.m")),
            "s,code,E,false,1,varies_unrecorded,,"
        );
        assert_eq!(
            mk(Some(MessageState::Unknown), Some("$.m")),
            "s,code,E,false,1,unknown,,"
        );
        assert_eq!(mk(None, None), "s,code,E,false,1,,,");
    }

    #[test]
    fn xlsx_sheet_rows_and_limit() {
        use calamine::{Data, Reader};
        // 코드 2 + 갈래 5 = 7줄.
        let s = fstep(
            "sid",
            9,
            Some("$.message"),
            Some(counts(
                vec![
                    FailureCodeRow {
                        value: "E1".into(),
                        truncated: true,
                        count: 5,
                        message: Some(same("m")),
                    },
                    code("E2", 2, None),
                ],
                0,
                2,
                0,
            )),
        );
        let r = report_with_steps(vec![s]);
        let mut wb = Workbook::new();
        write_sheet_limited(&mut wb, &r, &HashMap::new(), 6);
        let mut x: calamine::Xlsx<std::io::Cursor<Vec<u8>>> =
            calamine::open_workbook_from_rs(std::io::Cursor::new(wb.save_to_buffer().unwrap()))
                .unwrap();
        let ws = x.worksheet_range("FailureFields").unwrap();
        assert_eq!(ws.height(), 6); // 머리 + 자료 4 + 표지 1
        let head: Vec<String> = (0..14)
            .map(|c| ws.get_value((0, c)).unwrap().to_string())
            .collect();
        assert_eq!(head, XLSX_HEAD);
        assert_eq!(ws.get_value((1, 5)), Some(&Data::Bool(true)));
        assert_eq!(ws.get_value((1, 6)), Some(&Data::Float(5.0)));
        assert_eq!(ws.get_value((1, 3)), Some(&Data::String("코드".into())));
        assert_eq!(ws.get_value((1, 10)), Some(&Data::String("$.code".into())));
        assert_eq!(ws.get_value((1, 12)), Some(&Data::Float(100.0)));
        assert_eq!(
            ws.get_value((4, 3)),
            Some(&Data::String("값을 뽑지 못함 — JSON 아님".into()))
        );
        assert_eq!(
            ws.get_value((5, 0)),
            Some(&Data::String("… (잘림: 나머지 3줄)".into()))
        );
    }

    #[test]
    fn xlsx_not_recorded_row() {
        use calamine::{Data, Reader};
        let r = report_with_steps(vec![fstep("sid", 3, None, None)]);
        let mut wb = Workbook::new();
        write_sheet(&mut wb, &r, &HashMap::new());
        let mut x: calamine::Xlsx<std::io::Cursor<Vec<u8>>> =
            calamine::open_workbook_from_rs(std::io::Cursor::new(wb.save_to_buffer().unwrap()))
                .unwrap();
        let ws = x.worksheet_range("FailureFields").unwrap();
        assert_eq!(ws.height(), 2);
        let cell = |c| ws.get_value((1, c));
        assert_eq!(cell(0), Some(&Data::String("sid".into())));
        assert_eq!(cell(2), Some(&Data::String("not_recorded".into())));
        assert_eq!(cell(3), Some(&Data::String("기록 없음".into())));
        assert_eq!(cell(10), Some(&Data::String("$.code".into())));
        assert_eq!(cell(12), Some(&Data::Float(100.0)));
        assert_eq!(cell(13), Some(&Data::Float(200.0)));
        // 이름(1)·코드(4)·잘림(5)·건수(6)·메시지 상태(7)·메시지(8)·메시지 잘림(9)·메시지 경로(11)는 빈 칸.
        for c in [1, 4, 5, 6, 7, 8, 9, 11] {
            assert!(
                matches!(cell(c), None | Some(Data::Empty)),
                "열 {c}는 비어야 한다"
            );
        }
    }

    #[test]
    fn xlsx_sheet_follows_failure_kinds() {
        use calamine::Reader;
        let mut s = fstep("sid", 3, None, None);
        s.failure_kinds = Some(std::collections::BTreeMap::new());
        let r = report_with_steps(vec![s]);
        let x: calamine::Xlsx<std::io::Cursor<Vec<u8>>> = calamine::open_workbook_from_rs(
            std::io::Cursor::new(crate::export::report_to_xlsx(&r, None)),
        )
        .unwrap();
        let names = x.sheet_names();
        let i = names.iter().position(|n| n == "FailureKinds").unwrap();
        assert_eq!(names[i + 1], "FailureFields", "{names:?}");
    }
}
