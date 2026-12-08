//! 내보낸 XLSX를 칸으로 읽는다. 대상이 준 바이트는 믿지 않는다 — 풀린 크기를 먼저 실제로 세고,
//! 시트는 칸 하나씩 흘려 읽으며, 읽다가 나는 패닉은 「읽지 못함」으로 바꾼다.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};

use calamine::{DataRef, Reader, Xlsx};

/// 한 칸의 값. `Num`은 늘 유한하다.
#[derive(Debug, Clone, PartialEq)]
pub enum XCell {
    Num(f64),
    Text(String),
    Bool(bool),
    Other,
}

/// 시트 하나. 열쇠는 0부터 센 (줄, 칸). `stray`는 담지 않은 칸 수(자리가 범위 밖이거나 같은 자리에 둘째로 온 칸).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XSheet {
    pub cells: BTreeMap<(u32, u32), XCell>,
    pub stray: u64,
}

impl XSheet {
    pub fn from_rows(rows: Vec<Vec<Option<XCell>>>) -> XSheet {
        let mut cells = BTreeMap::new();
        for (r, row) in rows.into_iter().enumerate() {
            for (c, cell) in row.into_iter().enumerate() {
                if let Some(cell) = cell {
                    cells.insert((r as u32, c as u32), cell);
                }
            }
        }
        XSheet { cells, stray: 0 }
    }
}

/// 파일 하나. `names`는 시트 이름 전부(순서대로), `sheets`는 `READ_SHEETS`에 든 이름 가운데 파일에 있는 것만.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XBook {
    pub names: Vec<String>,
    pub sheets: BTreeMap<String, XSheet>,
}

pub const READ_SHEETS: [&str; 7] = [
    "Summary",
    "Steps",
    "Setup",
    "Windows",
    "Status",
    "Branches",
    "Other basis",
];
pub const MAX_INFLATED: u64 = 256 * 1024 * 1024;
pub const MAX_XLSX_PART: u64 = 16 * 1024 * 1024;
pub const MAX_XLSX_TEXT: usize = 64 * 1024 * 1024;
pub const MAX_XLSX_CELLS: usize = 4_000_000;
pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 64;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum XlsxError {
    Unreadable,
    TooBig,
    TooManyCells,
    TooMuchText,
}

thread_local! {
    static READING: Cell<bool> = const { Cell::new(false) };
}

/// 이 스레드가 지금 XLSX를 읽는 중인가.
pub fn is_reading() -> bool {
    READING.with(Cell::get)
}

/// 읽는 동안 난 패닉은 터미널에 찍지 않는 패닉 훅을 단다. 읽는 중이 아니면 받아 둔 훅을 부른다.
pub fn install_quiet_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !is_reading() {
            previous(info);
        }
    }));
}

/// zip의 항목을 하나씩 실제로 풀어 바이트 합을 센다. 적힌 크기는 읽지 않는다.
pub fn inflated_size(bytes: &[u8], cap: u64) -> Result<u64, XlsxError> {
    inflated_size_capped(bytes, cap, MAX_XLSX_PART)
}

/// `inflated_size`와 같고, `xl/worksheets/`로 시작하지 않는 항목은 하나가 `part_cap`을 넘어도 `TooBig`이다.
pub fn inflated_size_capped(bytes: &[u8], cap: u64, part_cap: u64) -> Result<u64, XlsxError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| XlsxError::Unreadable)?;
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| XlsxError::Unreadable)?;
        let is_sheet = entry
            .name()
            .to_ascii_lowercase()
            .starts_with("xl/worksheets/");
        let remaining = cap.saturating_sub(total);
        let limit = if is_sheet {
            remaining
        } else {
            remaining.min(part_cap)
        };
        let n = std::io::copy(
            &mut entry.take(limit.saturating_add(1)),
            &mut std::io::sink(),
        )
        .map_err(|_| XlsxError::Unreadable)?;
        if !is_sheet && n > part_cap {
            return Err(XlsxError::TooBig);
        }
        total = total.saturating_add(n);
        if total > cap {
            return Err(XlsxError::TooBig);
        }
    }
    Ok(total)
}

pub fn read_xlsx(bytes: &[u8]) -> Result<XBook, XlsxError> {
    read_xlsx_capped(bytes, MAX_INFLATED, MAX_XLSX_CELLS, MAX_XLSX_TEXT)
}

pub fn read_xlsx_capped(
    bytes: &[u8],
    inflated_cap: u64,
    cell_cap: usize,
    text_cap: usize,
) -> Result<XBook, XlsxError> {
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(XlsxError::Unreadable);
    }
    READING.with(|r| r.set(true));
    let out = catch_unwind(AssertUnwindSafe(|| {
        read_book(bytes, inflated_cap, cell_cap, text_cap)
    }));
    READING.with(|r| r.set(false));
    out.unwrap_or(Err(XlsxError::Unreadable))
}

fn read_book(
    bytes: &[u8],
    inflated_cap: u64,
    cell_cap: usize,
    text_cap: usize,
) -> Result<XBook, XlsxError> {
    inflated_size(bytes, inflated_cap)?;
    let mut xlsx: Xlsx<Cursor<&[u8]>> =
        Xlsx::new(Cursor::new(bytes)).map_err(|_| XlsxError::Unreadable)?;
    let names = xlsx.sheet_names();
    let mut sheets = BTreeMap::new();
    let mut cell_total: usize = 0;
    let mut text_total: usize = 0;
    for name in READ_SHEETS {
        if !names.iter().any(|n| n == name) {
            continue;
        }
        let mut reader = xlsx
            .worksheet_cells_reader(name)
            .map_err(|_| XlsxError::Unreadable)?;
        let mut sheet = XSheet::default();
        while let Some(cell) = reader.next_cell().map_err(|_| XlsxError::Unreadable)? {
            let value = match cell.get_value() {
                DataRef::Empty => continue,
                DataRef::Float(v) if v.is_finite() => XCell::Num(*v),
                DataRef::Int(i) if i.unsigned_abs() <= 1 << 53 => XCell::Num(*i as f64),
                DataRef::Bool(b) => XCell::Bool(*b),
                DataRef::String(s) => {
                    text_total = text_total.saturating_add(s.len());
                    if text_total > text_cap {
                        return Err(XlsxError::TooMuchText);
                    }
                    XCell::Text(s.clone())
                }
                DataRef::SharedString(s) => {
                    text_total = text_total.saturating_add(s.len());
                    if text_total > text_cap {
                        return Err(XlsxError::TooMuchText);
                    }
                    XCell::Text((*s).to_string())
                }
                _ => XCell::Other,
            };
            cell_total += 1;
            if cell_total > cell_cap {
                return Err(XlsxError::TooManyCells);
            }
            let (row, col) = cell.get_position();
            if row >= MAX_ROWS || col >= MAX_COLS || sheet.cells.contains_key(&(row, col)) {
                sheet.stray = sheet.stray.saturating_add(1);
                continue;
            }
            sheet.cells.insert((row, col), value);
        }
        sheets.insert(name.to_string(), sheet);
    }
    Ok(XBook { names, sheets })
}
