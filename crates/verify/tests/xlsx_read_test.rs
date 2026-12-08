use std::io::Write;

use handicap_verify::xlsx_read::{
    COMPARE_READ_SHEETS, MAX_CELL_CHILDREN, MAX_COLS, MAX_ROWS, MAX_TEXT_RUN, MAX_XML_ATTRS,
    MAX_XML_DEPTH, MAX_XML_NAME, MAX_XML_TAG, XCell, XSheet, XlsxError, inflated_size,
    inflated_size_capped, is_reading, read_xlsx, read_xlsx_capped, read_xlsx_sheets,
    read_xlsx_sheets_capped,
};
use rust_xlsxwriter::Workbook;

/// 시트 이름마다 채우는 함수를 받아 XLSX 바이트를 만든다.
type Fill<'a> = &'a dyn Fn(&mut rust_xlsxwriter::Worksheet);

fn xlsx(sheets: &[(&str, Fill)]) -> Vec<u8> {
    let mut wb = Workbook::new();
    for (name, fill) in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(*name).unwrap();
        fill(ws);
    }
    wb.save_to_buffer().unwrap()
}

/// 0으로 채운 항목 하나짜리 zip(deflate).
fn zip_of_zeros(len: usize) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file("a.bin", opt).unwrap();
    w.write_all(&vec![0u8; len]).unwrap();
    w.finish().unwrap().into_inner()
}

#[test]
fn read_cell_kinds() {
    let bytes = xlsx(&[("Steps", &|ws| {
        ws.write_string(0, 0, "step_id").unwrap();
        ws.write_number(0, 1, 20.0).unwrap();
        ws.write_number(0, 2, 7001.0 / 1000.0).unwrap();
        ws.write_boolean(0, 3, true).unwrap();
        ws.write_string(2, 1, "").unwrap(); // 빈 글자는 칸이 생기지 않는다(spec F21)
        ws.write_number(2, 5, 1_700_000_001_000.0).unwrap();
    })]);
    let book = read_xlsx(&bytes).unwrap();
    assert_eq!(book.names, ["Steps"]);
    let s = &book.sheets["Steps"];
    assert_eq!(s.stray, 0);
    assert_eq!(s.cells.len(), 5);
    assert_eq!(s.cells[&(0, 0)], XCell::Text("step_id".into()));
    assert_eq!(s.cells[&(0, 1)], XCell::Num(20.0));
    // 쓴 값과 비트까지 같다(spec R11).
    let XCell::Num(v) = s.cells[&(0, 2)] else {
        panic!()
    };
    assert_eq!(v.to_bits(), (7001.0_f64 / 1000.0).to_bits());
    assert_eq!(s.cells[&(0, 3)], XCell::Bool(true));
    assert!(!s.cells.contains_key(&(2, 1)));
    assert_eq!(s.cells[&(2, 5)], XCell::Num(1_700_000_001_000.0));
}

#[test]
fn read_sheet_names_and_only_compared_sheets() {
    let one = |ws: &mut rust_xlsxwriter::Worksheet| {
        ws.write_number(0, 0, 1.0).unwrap();
    };
    let bytes = xlsx(&[
        ("Summary", &one),
        ("Insights", &one),
        ("Stairs", &one),
        ("Ghost", &one),
        ("Other basis", &one),
    ]);
    let book = read_xlsx(&bytes).unwrap();
    assert_eq!(
        book.names,
        ["Summary", "Insights", "Stairs", "Ghost", "Other basis"]
    );
    let read: Vec<&str> = book.sheets.keys().map(String::as_str).collect();
    assert_eq!(read, ["Insights", "Other basis", "Summary"]);
}

fn compare_names_file() -> Vec<u8> {
    let one = |ws: &mut rust_xlsxwriter::Worksheet| {
        ws.write_number(0, 0, 1.0).unwrap();
    };
    xlsx(&[
        ("Summary", &one),
        ("Steps", &one),
        ("Step stats", &one),
        ("Runs", &one),
        ("Insights", &one),
        ("Windows", &one),
    ])
}

#[test]
fn compare_sheets_are_opened() {
    let book = read_xlsx_sheets(&compare_names_file(), &COMPARE_READ_SHEETS).unwrap();
    let read: Vec<&str> = book.sheets.keys().map(String::as_str).collect();
    assert_eq!(read, ["Insights", "Runs", "Step stats", "Steps", "Summary"]);
    assert_eq!(book.names.len(), 6);
}

#[test]
fn single_run_read_ignores_compare_sheets() {
    let book = read_xlsx(&compare_names_file()).unwrap();
    let read: Vec<&str> = book.sheets.keys().map(String::as_str).collect();
    assert_eq!(read, ["Insights", "Steps", "Summary", "Windows"]);
}

#[test]
fn cell_cap_spans_compare_sheets() {
    let five = |ws: &mut rust_xlsxwriter::Worksheet| {
        for r in 0..5u32 {
            ws.write_number(r, 0, 1.0).unwrap();
        }
    };
    let bytes = xlsx(&[("Step stats", &five), ("Runs", &five)]);
    assert_eq!(
        read_xlsx_sheets_capped(&bytes, &COMPARE_READ_SHEETS, u64::MAX, 10, usize::MAX)
            .map(|b| b.sheets.len()),
        Ok(2)
    );
    assert_eq!(
        read_xlsx_sheets_capped(&bytes, &COMPARE_READ_SHEETS, u64::MAX, 9, usize::MAX),
        Err(XlsxError::TooManyCells)
    );
}

#[test]
fn text_cap_spans_compare_sheets() {
    let bytes = xlsx(&[
        ("Step stats", &|ws| {
            ws.write_string(0, 0, "abc").unwrap();
        }),
        ("Runs", &|ws| {
            ws.write_string(0, 0, "defgh").unwrap();
        }),
    ]);
    assert_eq!(
        read_xlsx_sheets_capped(&bytes, &COMPARE_READ_SHEETS, u64::MAX, usize::MAX, 8)
            .map(|b| b.sheets.len()),
        Ok(2)
    );
    assert_eq!(
        read_xlsx_sheets_capped(&bytes, &COMPARE_READ_SHEETS, u64::MAX, usize::MAX, 7),
        Err(XlsxError::TooMuchText)
    );
}

#[test]
fn col_cap_applies_to_runs_sheet() {
    let bytes = xlsx(&[("Runs", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
        ws.write_number(0, MAX_COLS as u16, 2.0).unwrap();
    })]);
    let book = read_xlsx_sheets(&bytes, &COMPARE_READ_SHEETS).unwrap();
    assert_eq!(book.sheets["Runs"].cells.len(), 1);
    assert_eq!(book.sheets["Runs"].stray, 1);
}

#[test]
fn read_far_cell_is_stray() {
    // 마지막 줄·마지막 칸에 칸 하나: 담지 않고 수만 센다. 빽빽한 표를 잡지 않는다.
    let bytes = xlsx(&[("Windows", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
        ws.write_number(1_048_575, 16_383, 2.0).unwrap();
        ws.write_number(0, MAX_COLS as u16, 3.0).unwrap();
    })]);
    let s = &read_xlsx(&bytes).unwrap().sheets["Windows"];
    assert_eq!(s.cells.len(), 1);
    assert_eq!(s.stray, 2);
}

#[test]
fn read_last_allowed_position_is_kept() {
    let bytes = xlsx(&[("Windows", &|ws| {
        ws.write_number(MAX_ROWS - 1, (MAX_COLS - 1) as u16, 2.0)
            .unwrap();
    })]);
    let s = &read_xlsx(&bytes).unwrap().sheets["Windows"];
    assert_eq!((s.cells.len(), s.stray), (1, 0));
}

#[test]
fn read_too_many_cells() {
    let fill = |ws: &mut rust_xlsxwriter::Worksheet| {
        for r in 0..4u32 {
            ws.write_number(r, 0, 1.0).unwrap();
        }
    };
    let bytes = xlsx(&[("Summary", &fill), ("Steps", &fill)]);
    assert_eq!(
        read_xlsx_capped(&bytes, u64::MAX, 8, usize::MAX).map(|b| b.sheets.len()),
        Ok(2)
    );
    assert_eq!(
        read_xlsx_capped(&bytes, u64::MAX, 7, usize::MAX),
        Err(XlsxError::TooManyCells)
    );
    // 읽지 않는 시트의 칸은 세지 않는다.
    let bytes = xlsx(&[("Summary", &fill), ("Stairs", &fill)]);
    assert_eq!(
        read_xlsx_capped(&bytes, u64::MAX, 4, usize::MAX).map(|b| b.sheets.len()),
        Ok(1)
    );
}

#[test]
fn read_not_a_zip() {
    assert_eq!(read_xlsx(b"{\"id\":\"x\"}"), Err(XlsxError::Unreadable));
    assert_eq!(read_xlsx(b""), Err(XlsxError::Unreadable));
}

#[test]
fn read_zip_that_is_not_xlsx() {
    assert_eq!(read_xlsx(&zip_of_zeros(10)), Err(XlsxError::Unreadable));
}

#[test]
fn inflated_size_counts_real_bytes() {
    let z = zip_of_zeros(100_000);
    assert!(z.len() < 1_000, "압축된 크기 {}", z.len());
    assert_eq!(inflated_size(&z, 100_000), Ok(100_000));
    assert_eq!(inflated_size(&z, 99_999), Err(XlsxError::TooBig));
}

#[test]
fn inflated_size_ignores_declared_size() {
    // 적힌 풀린 크기를 10으로 고친다: 로컬 머리(서명 PK\x03\x04)의 22–25바이트, 중앙 목록(서명 PK\x01\x02)의 24–27바이트.
    let mut z = zip_of_zeros(100_000);
    let find = |z: &[u8], sig: &[u8; 4]| z.windows(4).position(|w| w == sig).unwrap();
    let local = find(&z, b"PK\x03\x04");
    let central = find(&z, b"PK\x01\x02");
    z[local + 22..local + 26].copy_from_slice(&10u32.to_le_bytes());
    z[central + 24..central + 28].copy_from_slice(&10u32.to_le_bytes());
    assert_eq!(inflated_size(&z, 99_999), Err(XlsxError::TooBig));
}

#[test]
fn read_refuses_over_inflated_cap() {
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
    })]);
    let real = inflated_size(&bytes, u64::MAX).unwrap();
    assert!(read_xlsx_capped(&bytes, real, usize::MAX, usize::MAX).is_ok());
    assert_eq!(
        read_xlsx_capped(&bytes, real - 1, usize::MAX, usize::MAX),
        Err(XlsxError::TooBig)
    );
}

#[test]
fn read_survives_bad_shared_string_index() {
    // 공유 문자열 번호를 없는 번호로 바꾼 파일: 죽지 않고 Unreadable.
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_string(0, 0, "a").unwrap();
    })]);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut body).unwrap();
        if name == "xl/worksheets/sheet1.xml" {
            let text = String::from_utf8(body).unwrap();
            assert!(text.contains("<v>0</v>"), "{text}");
            body = text.replace("<v>0</v>", "<v>999999</v>").into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&body).unwrap();
    }
    let broken = out.finish().unwrap().into_inner();
    assert_eq!(read_xlsx(&broken), Err(XlsxError::Unreadable));
    assert!(!is_reading());
}

#[test]
fn read_refuses_bytes_before_the_zip() {
    // 앞에 다른 바이트(CFB 서명)가 붙은 맞는 XLSX: calamine에 넘기지 않는다(D9).
    let good = xlsx(&[("Summary", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
    })]);
    assert!(read_xlsx(&good).is_ok());
    let mut bad = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bad.resize(512, 0xFF);
    bad.extend_from_slice(&good);
    assert_eq!(read_xlsx(&bad), Err(XlsxError::Unreadable));
    assert_eq!(read_xlsx(b"PK"), Err(XlsxError::Unreadable));
}

#[test]
fn parts_outside_worksheets_have_their_own_cap() {
    // 시트 하나에 칸 2,000개: 시트 XML이 가장 큰 항목이다.
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_string(0, 0, "abcdefgh").unwrap();
        for r in 1..2000u32 {
            ws.write_number(r, 0, 1.0).unwrap();
        }
    })]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut sizes = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut body).unwrap();
        sizes.push((f.name().to_string(), body));
    }
    let part = sizes
        .iter()
        .filter(|(n, _)| !n.starts_with("xl/worksheets/"))
        .map(|(_, b)| b.len() as u64)
        .max()
        .unwrap();
    let sheet = sizes
        .iter()
        .filter(|(n, _)| n.starts_with("xl/worksheets/"))
        .map(|(_, b)| b.len() as u64)
        .max()
        .unwrap();
    assert!(sheet > part, "시트 {sheet} · 그 밖 {part}");
    // 시트는 이 상한에 걸리지 않고, 그 밖의 항목은 걸린다.
    assert!(inflated_size_capped(&bytes, u64::MAX, part).is_ok());
    assert_eq!(
        inflated_size_capped(&bytes, u64::MAX, part - 1),
        Err(XlsxError::TooBig)
    );
    assert!(inflated_size_capped(&bytes, u64::MAX, u64::MAX).is_ok());

    // 시트 이름의 대소문자: `XL/Worksheets/…`도 시트로 본다.
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in &sizes {
        out.start_file(
            name.replace("xl/worksheets/", "XL/Worksheets/"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        out.write_all(body).unwrap();
    }
    assert!(inflated_size_capped(&out.finish().unwrap().into_inner(), u64::MAX, part).is_ok());
}

#[test]
fn text_bytes_are_capped_before_cloning() {
    // 같은 글자(1,000바이트)를 칸 10개가 가리킨다: 파일에는 한 번, 읽으면 10,000바이트.
    let long = "가".repeat(1000 / 3) + "a"; // 333 × 3 + 1 = 1,000바이트
    assert_eq!(long.len(), 1000);
    let bytes = xlsx(&[("Summary", &|ws| {
        for r in 0..10u32 {
            ws.write_string(r, 0, &long).unwrap();
        }
    })]);
    // 파일에는 그 글자가 한 번만 들어 있다.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut sst = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name("xl/sharedStrings.xml").unwrap(), &mut sst).unwrap();
    assert!(sst.len() < 2_000, "{}", sst.len());
    assert_eq!(
        read_xlsx_capped(&bytes, u64::MAX, usize::MAX, 10_000)
            .map(|b| b.sheets["Summary"].cells.len()),
        Ok(10)
    );
    assert_eq!(
        read_xlsx_capped(&bytes, u64::MAX, usize::MAX, 9_999),
        Err(XlsxError::TooMuchText)
    );
}

/// Summary 시트의 A1이 `len`바이트 `a`의 인라인 글자 칸인 XLSX(deflate).
fn inline_text_xlsx(len: usize) -> Vec<u8> {
    sheet_with(&format!(
        r#"<c r="A1" t="inlineStr"><is><t>{}</t></is></c>"#,
        "a".repeat(len)
    ))
}

/// Summary 시트의 A1 칸(`<c r="A1"><v>1</v></c>`) 자리에 `xml`을 그대로 넣은 XLSX(deflate).
fn sheet_with(xml: &str) -> Vec<u8> {
    sheet_moved(xml, "xl/worksheets/sheet1.xml", "worksheets/sheet1.xml")
}

/// `sheet_with`와 같고, 그 시트 항목의 이름을 `entry`로, 통합 문서 관계의 대상을 `target`으로 바꾼다.
fn sheet_moved(xml: &str, entry: &str, target: &str) -> Vec<u8> {
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
    })]);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let mut name = f.name().to_string();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut body).unwrap();
        if name == "xl/worksheets/sheet1.xml" {
            let text = String::from_utf8(body).unwrap();
            let cell = r#"<c r="A1"><v>1</v></c>"#;
            assert_eq!(text.matches(cell).count(), 1, "{text}");
            body = text.replace(cell, xml).into_bytes();
            name = entry.to_string();
        } else if name == "xl/_rels/workbook.xml.rels" {
            let text = String::from_utf8(body).unwrap();
            let old = r#"Target="worksheets/sheet1.xml""#;
            assert_eq!(text.matches(old).count(), 1, "{text}");
            body = text
                .replace(old, &format!(r#"Target="{target}""#))
                .into_bytes();
        }
        out.start_file(name, opt).unwrap();
        out.write_all(&body).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// `<t>` 끝 꼴의 바이트 수.
const T_END: usize = "</t>".len();

#[test]
fn one_long_text_run_in_a_sheet_is_refused_while_inflating() {
    assert_eq!(MAX_TEXT_RUN, 1_048_576);
    let over = inline_text_xlsx(MAX_TEXT_RUN + 1);
    // 압축하면 작다: 본문 상한(16 MiB)·풀린 합 상한에 걸리지 않는다.
    assert!(over.len() < 64 * 1024, "{}", over.len());
    assert_eq!(inflated_size(&over, u64::MAX), Err(XlsxError::TooMuchText));
    assert_eq!(read_xlsx(&over), Err(XlsxError::TooMuchText));
    assert!(!is_reading());
    // `<t>` 안은 끝 꼴 `</t>`까지 센다: 글자와 `</t>`가 꼭 상한이면 읽는다.
    assert_eq!(
        inflated_size(&inline_text_xlsx(MAX_TEXT_RUN - T_END + 1), u64::MAX),
        Err(XlsxError::TooMuchText)
    );
    let exact = inline_text_xlsx(MAX_TEXT_RUN - T_END);
    assert!(inflated_size(&exact, u64::MAX).is_ok());
    let book = read_xlsx(&exact).unwrap();
    assert_eq!(
        book.sheets["Summary"].cells[&(0, 0)],
        XCell::Text("a".repeat(MAX_TEXT_RUN - T_END))
    );
}

fn a(n: usize) -> String {
    "a".repeat(n)
}

/// 풀기에서 `TooMuchText`로 거부되고, 읽기도 같은 오류다.
fn assert_refused(bytes: &[u8]) {
    assert_eq!(inflated_size(bytes, u64::MAX), Err(XlsxError::TooMuchText));
    assert_eq!(read_xlsx(bytes), Err(XlsxError::TooMuchText));
    assert!(!is_reading());
}

/// Summary 시트 A1의 값.
fn a1(bytes: &[u8]) -> XCell {
    assert!(inflated_size(bytes, u64::MAX).is_ok());
    read_xlsx(bytes).unwrap().sheets["Summary"].cells[&(0, 0)].clone()
}

const HALF: usize = MAX_TEXT_RUN / 2;

#[test]
fn rich_text_runs_of_one_cell_are_counted_together() {
    // calamine은 한 칸의 `<r><t>…</t></r>`를 모두 한 글자에 붙인다.
    let rich = |x: usize, y: usize, between: &str| {
        sheet_with(&format!(
            r#"<c r="A1" t="inlineStr"><is><r><t>{}</t></r>{between}<r><t>{}</t></r></is></c>"#,
            a(x),
            a(y)
        ))
    };
    assert_refused(&rich(HALF, HALF + 1, ""));
    // 칸 사이에 `<c/>`를 끼워도 calamine은 이어 붙인다(글자 칸 안의 `<c>`는 칸의 시작이 아니다).
    assert_refused(&rich(HALF, HALF + 1, "<c/>"));
    // `<t>` 안은 끝 꼴 `</t>`까지 센다(`<t>` 둘 = `T_END` × 2).
    assert_refused(&rich(HALF - T_END, HALF - T_END + 1, ""));
    assert_eq!(
        a1(&rich(HALF - T_END, HALF - T_END, "")),
        XCell::Text(a(MAX_TEXT_RUN - 2 * T_END))
    );
}

#[test]
fn text_split_by_markup_inside_t_is_counted_together() {
    // `<t>` 안에서 calamine은 다른 꼴을 건너뛰고 글자를 모두 붙인다.
    let split = |x: usize, y: usize, mark: &str| {
        sheet_with(&format!(
            r#"<c r="A1" t="inlineStr"><is><t>{}{mark}{}</t></is></c>"#,
            a(x),
            a(y)
        ))
    };
    assert_refused(&split(HALF, HALF + 1, "<x/>"));
    assert_refused(&split(HALF, HALF + 1, "<c/>"));
    assert_refused(&split(HALF, HALF + 1, "</c><c>"));
    // `<t>`는 이름이 꼭 같은 `</t>`에서만 끝난다: `</x:t>` 뒤의 칸 꼴도 글자 안이다.
    assert_refused(&split(HALF, HALF + 1, "</x:t></is></c><c/>"));
    // `<t>` 안의 꼴도 센다: 글자 + `<x/>`(4) + `</t>`(4)가 꼭 상한이면 읽는다.
    assert_refused(&split(HALF - 4, HALF - T_END + 1, "<x/>"));
    assert_eq!(
        a1(&split(HALF - 4, HALF - T_END, "<x/>")),
        XCell::Text(a(MAX_TEXT_RUN - 4 - T_END))
    );
}

#[test]
fn text_split_by_markup_inside_v_is_counted_together() {
    let split = |x: usize, y: usize, mark: &str| {
        sheet_with(&format!(
            r#"<c r="A1" t="str"><v>{}{mark}{}</v></c>"#,
            a(x),
            a(y)
        ))
    };
    assert_refused(&split(HALF, HALF + 1, "<x/>"));
    assert_refused(&split(HALF, HALF + 1, "<c/>"));
    // `<v>`는 이름이 꼭 같은 `</v>`에서만 끝난다.
    assert_refused(&split(HALF, HALF + 1, "</x:v></c><c/>"));
    assert_eq!(a1(&split(HALF, HALF, "<x/>")), XCell::Text(a(MAX_TEXT_RUN)));
}

#[test]
fn prefixed_is_never_ends_so_later_cells_count_together() {
    // `<x:is>`는 calamine이 끝을 찾지 못해 뒤 칸의 `<t>`까지 한 글자에 붙인다.
    let bytes = sheet_with(&format!(
        r#"<c r="A1" t="inlineStr"><x:is><r/><t>{}</t></x:is></c><c r="B1" t="inlineStr"><is><t>{}</t></is></c>"#,
        a(HALF),
        a(HALF + 1)
    ));
    assert_refused(&bytes);
}

/// 길이가 꼭 `len`바이트이고 따옴표 값 안에 `>`가 든 `<c …>` 꼴.
fn tag_of_len(len: usize) -> String {
    let (head, tail) = (r#"<c r="A1" x=""#, r#"">"#);
    let fill = len - head.len() - tail.len() - 1;
    let tag = format!("{head}{}>{}{tail}", a(fill / 2), a(fill - fill / 2));
    assert_eq!(tag.len(), len);
    tag
}

#[test]
fn one_long_tag_is_refused_even_with_gt_in_quotes() {
    assert_eq!(MAX_XML_TAG, 4_096);
    assert_refused(&sheet_with(&format!(
        "{}<v>1</v></c>",
        tag_of_len(MAX_XML_TAG + 1)
    )));
    assert_eq!(
        a1(&sheet_with(&format!(
            "{}<v>1</v></c>",
            tag_of_len(MAX_XML_TAG)
        ))),
        XCell::Num(1.0)
    );
    // 끝 꼴도 꼴 하나다(칸 밖, `check_end_names`가 꺼져 있어 이름이 다른 끝 꼴은 오류가 아니다).
    let after = |end: String| sheet_with(&format!(r#"<c r="A1"><v>1</v></c>{end}"#));
    assert_refused(&after(end_tag_of_len(MAX_XML_TAG + 1)));
    assert_eq!(a1(&after(end_tag_of_len(MAX_XML_TAG))), XCell::Num(1.0));
}

/// 기본 XLSX(Summary A1 = 1)에서 항목마다 `edit(이름, 글자)`로 고친 XLSX(deflate). 모든 항목은 UTF-8 XML이다.
fn rebuilt(edit: &dyn Fn(&str, String) -> String) -> Vec<u8> {
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
    })]);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut body = String::new();
        std::io::Read::read_to_string(&mut f, &mut body).unwrap();
        out.start_file(name.clone(), opt).unwrap();
        out.write_all(edit(&name, body).as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

const RELS: &str = "xl/_rels/workbook.xml.rels";
const SHEET_TARGET: &str = r#"Target="worksheets/sheet1.xml""#;

/// 통합 문서 관계(시트가 아닌 항목)에서 시트를 가리키는 `<Relationship …>` 꼴의 `Target` 뒤에 `extra`를
/// 넣은 XLSX와, 그 꼴의 바이트 수.
fn rels_tag(extra: &str) -> (Vec<u8>, usize) {
    let edit = |name: &str, body: String| {
        if name != RELS {
            return body;
        }
        assert_eq!(body.matches(SHEET_TARGET).count(), 1, "{body}");
        body.replace(SHEET_TARGET, &format!("{SHEET_TARGET}{extra}"))
    };
    let bytes = rebuilt(&edit);
    let body = edit(RELS, base_rels());
    let at = body.find(SHEET_TARGET).unwrap();
    let start = body[..at].rfind('<').unwrap();
    let end = at + body[at..].find('>').unwrap();
    (bytes, end + 1 - start)
}

fn base_rels() -> String {
    let bytes = xlsx(&[("Summary", &|ws| {
        ws.write_number(0, 0, 1.0).unwrap();
    })]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let mut body = String::new();
    std::io::Read::read_to_string(&mut z.by_name(RELS).unwrap(), &mut body).unwrap();
    body
}

/// 통합 문서 관계의 `<Relationships …>` 시작 꼴 바로 뒤에 `xml`을 넣은 XLSX.
fn rels_inner(xml: &str) -> Vec<u8> {
    rebuilt(&|name, body| {
        if name != RELS {
            return body;
        }
        let at = body.find("<Relationships").unwrap();
        let end = at + body[at..].find('>').unwrap() + 1;
        format!("{}{xml}{}", &body[..end], &body[end..])
    })
}

/// ` x0="" x1="" …` — 속성 `n`개.
fn attrs(n: usize) -> String {
    (0..n).map(|i| format!(r#" x{i}="""#)).collect()
}

#[test]
fn a_long_tag_in_a_part_that_is_not_a_sheet_is_refused() {
    // `calamine`은 `Xlsx::new`에서 시트가 아닌 항목(관계·통합 문서·스타일·공유 문자열)도 읽는다.
    let (_, base) = rels_tag("");
    let pad = |len: usize| format!(r#" p="{}""#, a(len - base - r#" p="""#.len()));
    let (exact, len) = rels_tag(&pad(MAX_XML_TAG));
    assert_eq!(len, MAX_XML_TAG);
    assert_eq!(a1(&exact), XCell::Num(1.0));
    let (over, len) = rels_tag(&pad(MAX_XML_TAG + 1));
    assert_eq!(len, MAX_XML_TAG + 1);
    assert_refused(&over);
}

#[test]
fn value_children_of_one_cell_are_capped() {
    // `calamine` 0.26.1 `read_v`는 `<v>` 하나마다 부모 `<c>`의 속성 목록을 두 번 훑는다(`s`·`t`).
    // 칸 하나에 `<v/>`를 이어 붙이면 그 훑기가 칸 수·글자 수 상한에 걸리지 않고 되풀이된다.
    assert_eq!(MAX_CELL_CHILDREN, 2);
    let cell = |n: usize| sheet_with(&format!(r#"<c r="A1">{}</c>"#, "<v>1</v>".repeat(n)));
    assert!(inflated_size(&cell(MAX_CELL_CHILDREN), u64::MAX).is_ok());
    assert_refused(&cell(MAX_CELL_CHILDREN + 1));
    assert_refused(&sheet_with(&format!(
        r#"<c r="A1">{}</c>"#,
        "<v/>".repeat(MAX_CELL_CHILDREN + 1)
    )));
    // 다음 칸에서 다시 센다.
    let two = sheet_with(r#"<c r="A1"><v>1</v><v>1</v></c><c r="B1"><v>2</v><v>2</v></c>"#);
    assert!(inflated_size(&two, u64::MAX).is_ok());
}

#[test]
fn attributes_of_one_start_tag_are_capped_in_every_part() {
    assert_eq!(MAX_XML_ATTRS, 64);
    // 관계 꼴에는 이미 속성 셋(`Id`·`Type`·`Target`)이 있다.
    assert_eq!(base_rels().matches(SHEET_TARGET).count(), 1);
    assert_eq!(a1(&rels_tag(&attrs(MAX_XML_ATTRS - 3)).0), XCell::Num(1.0));
    assert_refused(&rels_tag(&attrs(MAX_XML_ATTRS - 2)).0);
    // 시트의 칸 꼴: `r` 하나 + 나머지.
    let cell = |n: usize| sheet_with(&format!(r#"<c r="A1"{}><v>1</v></c>"#, attrs(n)));
    assert_eq!(a1(&cell(MAX_XML_ATTRS - 1)), XCell::Num(1.0));
    assert_refused(&cell(MAX_XML_ATTRS));
}

#[test]
fn every_equals_sign_in_a_start_tag_is_counted() {
    // `quick-xml` 0.31 속성 읽기는 이름 안의 따옴표를 따옴표로 보지 않는다: `a"="1"`은 이름 `a"`·값 `1`인
    // 속성이고, 그 뒤 `k="1"`들은 꼴의 끝을 찾는 따옴표 상태로는 따옴표 안이지만 모두 속성이다
    // (`calamine`이 아래 64개짜리 칸을 오류 없이 읽는다). 그래서 따옴표 안의 `=`도 센다.
    let trick = |n: usize| {
        let ks: String = (0..n).map(|i| format!(r#" k{i}="1""#)).collect();
        sheet_with(&format!(r#"<c r="A1" a"="1"{ks} z"="1"><v>1</v></c>"#))
    };
    assert_eq!(a1(&trick(MAX_XML_ATTRS - 3)), XCell::Num(1.0));
    assert_refused(&trick(MAX_XML_ATTRS - 2));
    // 따옴표로 싼 값 안의 `=`도 하나로 센다.
    let valued = |v: &str| {
        sheet_with(&format!(
            r#"<c r="A1"{} y="{v}"><v>1</v></c>"#,
            attrs(MAX_XML_ATTRS - 2)
        ))
    };
    assert_eq!(a1(&valued("ab")), XCell::Num(1.0));
    assert_refused(&valued("a=b"));
}

#[test]
fn comments_and_cdata_in_parts_that_are_not_sheets_are_skipped_like_quick_xml() {
    // 주석·CDATA 안의 `<`·`>`·`=`는 꼴이 아니다. `quick-xml` 0.31은 주석을 `--` 바로 뒤의 `>`에서,
    // CDATA를 `]]` 바로 뒤의 `>`에서 끝낸다.
    let many_eq = "=".repeat(MAX_XML_ATTRS + 1);
    for xml in [
        format!("<!-- > <x a{many_eq}> -- -> -->"),
        format!("<![CDATA[ > ]> <x a{many_eq}> ]]>"),
        "<!---->".to_string(),
    ] {
        assert_eq!(a1(&rels_inner(&xml)), XCell::Num(1.0), "{xml}");
    }
    // 주석이 `<!---->`보다 짧게 끝나지 않는다: `<!--->` 뒤도 주석이다.
    assert_eq!(
        a1(&rels_inner(&format!("<!---> <x a{many_eq}> -->"))),
        XCell::Num(1.0)
    );
    // 주석·CDATA도 꼴 하나다.
    let comment = |len: usize| format!("<!--{}-->", a(len - 7));
    assert_eq!(a1(&rels_inner(&comment(MAX_XML_TAG))), XCell::Num(1.0));
    assert_refused(&rels_inner(&comment(MAX_XML_TAG + 1)));
    let cdata = |len: usize| format!("<![CDATA[{}]]>", a(len - 12));
    assert_eq!(a1(&rels_inner(&cdata(MAX_XML_TAG))), XCell::Num(1.0));
    assert_refused(&rels_inner(&cdata(MAX_XML_TAG + 1)));
}

#[test]
fn doctype_is_refused_in_every_part() {
    // `quick-xml` 0.31은 DOCTYPE의 끝을 읽기 버퍼 한 덩이 안의 `<`·`>` 수로 찾아, 끝이 덩이의 경계에
    // 따라 달라진다 — 훑기가 같은 끝을 정할 수 없다.
    assert_refused(&rels_inner("<!DOCTYPE x>"));
    assert_refused(&rels_inner("<!doctype x>"));
}

#[test]
fn comment_cdata_and_doctype_are_refused_at_any_size() {
    assert_refused(&sheet_with(r#"<c r="A1"><v>1</v></c><!--x-->"#));
    assert_refused(&sheet_with(r#"<c r="A1" t="str"><v><![CDATA[1]]></v></c>"#));
    assert_refused(&sheet_with(r#"<!DOCTYPE x><c r="A1"><v>1</v></c>"#));
}

/// 길이가 꼭 `len`바이트이고 안에 `<`가 든 처리 지시(`<?p …?>`).
fn pi_of_len(len: usize) -> String {
    let (head, tail) = ("<?p ", "?>");
    let fill = len - head.len() - tail.len() - 1;
    let pi = format!("{head}{}<{}{tail}", a(fill / 2), a(fill - fill / 2));
    assert_eq!(pi.len(), len);
    pi
}

#[test]
fn one_long_processing_instruction_is_refused() {
    assert_refused(&sheet_with(&format!(
        r#"<c r="A1"><v>1</v></c>{}"#,
        pi_of_len(MAX_XML_TAG + 1)
    )));
    assert_eq!(
        a1(&sheet_with(&format!(
            r#"<c r="A1"><v>1</v></c>{}"#,
            pi_of_len(MAX_XML_TAG)
        ))),
        XCell::Num(1.0)
    );
}

#[test]
fn open_elements_and_their_names_are_capped() {
    // quick-xml은 닫히지 않은 요소의 이름을 모두 모아 둔다. A1 자리는 `worksheet`·`sheetData`·`row`
    // 안(깊이 3)이다.
    let nested = |n: usize| sheet_with(&format!(r#"<c r="A1"><v>1</v></c>{}"#, "<a>".repeat(n)));
    assert_eq!((MAX_XML_DEPTH, MAX_XML_NAME), (64, 256));
    assert_eq!(a1(&nested(MAX_XML_DEPTH - 3)), XCell::Num(1.0));
    assert_refused(&nested(MAX_XML_DEPTH - 2));
    let named = |n: usize| sheet_with(&format!(r#"<c r="A1"><v>1</v></c><{}/>"#, a(n)));
    assert_eq!(a1(&named(MAX_XML_NAME)), XCell::Num(1.0));
    assert_refused(&named(MAX_XML_NAME + 1));
}

#[test]
fn many_small_text_cells_read_fine() {
    // 칸마다 1,000바이트, 2,000칸 = 2,000,000바이트 > `MAX_TEXT_RUN`: 칸이 시작할 때마다 새로 센다.
    let cells: String = (1..=2000)
        .map(|r| {
            format!(
                r#"<c r="A{r}" t="inlineStr"><is><t>{}</t></is></c>"#,
                a(1000)
            )
        })
        .collect();
    let bytes = sheet_with(&cells);
    assert!(inflated_size(&bytes, u64::MAX).is_ok());
    let s = &read_xlsx(&bytes).unwrap().sheets["Summary"];
    assert_eq!((s.cells.len(), s.stray), (2000, 0));
    assert_eq!(s.cells[&(1999, 0)], XCell::Text(a(1000)));
}

/// 길이가 꼭 `len`바이트인 스스로 닫는 꼴(`<x a="…"/>`).
fn empty_tag_of_len(len: usize) -> String {
    let (head, tail) = (r#"<x a=""#, r#""/>"#);
    let tag = format!("{head}{}{tail}", a(len - head.len() - tail.len()));
    assert_eq!(tag.len(), len);
    tag
}

/// 길이가 꼭 `len`바이트인 끝 꼴(`</x   …>`, 이름 뒤 공백).
fn end_tag_of_len(len: usize) -> String {
    let tag = format!("</x{}>", " ".repeat(len - 4));
    assert_eq!(tag.len(), len);
    tag
}

#[test]
fn markup_inside_t_counts_toward_the_cell() {
    // `calamine` 0.26.1 `read_string`은 `<t>` 안에서 버퍼를 비우지 않고 사건을 읽어 꼴의 바이트도
    // 쌓는다: `<t>` 안은 꼴을 포함해 `</t>`까지 센다.
    let cell = |inner: &str, text: usize| {
        sheet_with(&format!(
            r#"<c r="A1" t="inlineStr"><is><t>{inner}{}</t></is></c>"#,
            a(text)
        ))
    };
    let n = MAX_TEXT_RUN / MAX_XML_TAG;
    assert_eq!(n, 256);
    let tag = empty_tag_of_len(MAX_XML_TAG);
    // 꼴 하나하나는 꼴 상한 안이지만 글자 없이도 합이 넘는다.
    assert_refused(&cell(&tag.repeat(n), 0));
    let text = MAX_TEXT_RUN - (n - 1) * MAX_XML_TAG - T_END;
    assert_eq!(a1(&cell(&tag.repeat(n - 1), text)), XCell::Text(a(text)));
    assert_refused(&cell(&tag.repeat(n - 1), text + 1));
    // 끝 꼴도 같다(`check_end_names`가 꺼져 있어 이름이 다른 끝 꼴은 오류가 아니다).
    let end = end_tag_of_len(MAX_XML_TAG);
    assert_refused(&cell(&end.repeat(n), 0));
    assert_eq!(a1(&cell(&end.repeat(n - 1), text)), XCell::Text(a(text)));
    // `<v>`는 사건마다 버퍼를 비운다: 꼴은 세지 않는다.
    let v = sheet_with(&format!(
        r#"<c r="A1" t="str"><v>{}{}</v></c>"#,
        tag.repeat(n),
        a(MAX_TEXT_RUN)
    ));
    assert_eq!(a1(&v), XCell::Text(a(MAX_TEXT_RUN)));
}

#[test]
fn sheets_outside_worksheets_are_scanned_too() {
    // `calamine` 0.26.1은 통합 문서 관계가 가리키는 `xl/chartsheets`·`xl/dialogsheets` 항목도 시트로 읽고,
    // 항목 이름은 대소문자를 가리지 않고 찾는다.
    let over = format!(
        r#"<c r="A1" t="inlineStr"><is><t>{}</t></is></c>"#,
        a(MAX_TEXT_RUN + 1)
    );
    let one = r#"<c r="A1"><v>1</v></c>"#;
    for (entry, target) in [
        ("xl/chartsheets/sheet1.xml", "chartsheets/sheet1.xml"),
        ("XL/ChartSheets/Sheet1.XML", "chartsheets/sheet1.xml"),
        ("xl/dialogsheets/sheet1.xml", "/xl/dialogsheets/sheet1.xml"),
        ("xl/worksheets", "worksheets"),
        ("Xl/WorkSheets/s.xml", "xl/worksheets/s.xml"),
    ] {
        // 정상 칸이면 calamine이 그 항목을 시트로 읽는다.
        assert_eq!(
            a1(&sheet_moved(one, entry, target)),
            XCell::Num(1.0),
            "{entry}"
        );
        assert_refused(&sheet_moved(&over, entry, target));
    }
}

#[test]
fn from_rows_places_cells() {
    let s = XSheet::from_rows(vec![
        vec![Some(XCell::Num(1.0)), None, Some(XCell::Bool(true))],
        vec![],
        vec![None, Some(XCell::Other)],
    ]);
    assert_eq!(s.cells.len(), 3);
    assert_eq!(s.cells[&(0, 2)], XCell::Bool(true));
    assert_eq!(s.cells[&(2, 1)], XCell::Other);
    assert_eq!(s.stray, 0);
}
