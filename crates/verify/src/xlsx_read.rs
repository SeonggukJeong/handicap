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
/// 시트 XML에서 `<`도 `>`도 없이 이어지는 바이트 수의 상한(1 MiB = 1,048,576).
/// 실제 내보내기가 쓰는 가장 긴 글자는 한 칸 32,767자다(`crates/controller/src/export.rs`의
/// `xlsx_text`). `rust_xlsxwriter` 0.79.4가 한 글자를 XML로 가장 길게 적는 것은 제어 문자의
/// `_x001B_`꼴(7바이트)이라 32,767 × 7 = 229,369바이트 < 1 MiB다.
pub const MAX_TEXT_RUN: usize = 1_048_576;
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

/// 받은 바이트 수만 세고, `<`도 `>`도 없이 이어지는 가장 긴 무리가 `MAX_TEXT_RUN`을 넘으면
/// 쓰기를 멈춘다(`too_long`). 무리는 `write` 호출을 건너 이어 센다.
struct RunCounter {
    run: usize,
    too_long: bool,
}

impl RunCounter {
    fn new() -> RunCounter {
        RunCounter {
            run: 0,
            too_long: false,
        }
    }
}

impl std::io::Write for RunCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &b in buf {
            if b == b'<' || b == b'>' {
                self.run = 0;
            } else {
                self.run += 1;
                if self.run > MAX_TEXT_RUN {
                    self.too_long = true;
                    return Err(std::io::Error::other("text run"));
                }
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `inflated_size`와 같고, `xl/worksheets/`로 시작하지 않는 항목은 하나가 `part_cap`을 넘어도 `TooBig`이다.
/// 시트 항목은 같은 풀기에서 글자 무리의 길이도 센다: `MAX_TEXT_RUN`을 넘으면 `TooMuchText`.
pub fn inflated_size_capped(bytes: &[u8], cap: u64, part_cap: u64) -> Result<u64, XlsxError> {
    // `zip`(2.4.2)은 우리 상한이 걸리기 전에, 파일에 적힌 항목 수만큼 항목 목록 자리를 먼저 잡는다.
    // 그 수는 파일 길이에 묶인다(zip64는 항목 수 × 46바이트가 끝 기록 앞에 들어가야 하고,
    // zip32는 65,535 이하) — 본문 상한 `MAX_BODY`(16 MiB)면 많아야 364,722개다. 이 비용은
    // `MAX_BODY`에 비례해 커진다.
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
        let mut taken = entry.take(limit.saturating_add(1));
        let n = if is_sheet {
            let mut runs = RunCounter::new();
            match std::io::copy(&mut taken, &mut runs) {
                Ok(n) => n,
                Err(_) if runs.too_long => return Err(XlsxError::TooMuchText),
                Err(_) => return Err(XlsxError::Unreadable),
            }
        } else {
            std::io::copy(&mut taken, &mut std::io::sink()).map_err(|_| XlsxError::Unreadable)?
        };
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

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::{MAX_TEXT_RUN, RunCounter};

    #[test]
    fn run_counter_counts_across_writes() {
        // 한 무리를 두 번의 `write`로 나눠 받아도 이어 센다.
        let half = vec![b'a'; MAX_TEXT_RUN / 2];
        let mut w = RunCounter::new();
        w.write_all(b"<t>").unwrap();
        w.write_all(&half).unwrap();
        w.write_all(&half).unwrap();
        assert_eq!((w.run, w.too_long), (MAX_TEXT_RUN, false));
        assert!(w.write_all(b"a").is_err());
        assert!(w.too_long);
        // `<`·`>`가 무리를 끊는다.
        let mut w = RunCounter::new();
        w.write_all(&half).unwrap();
        w.write_all(b">").unwrap();
        w.write_all(&half).unwrap();
        w.write_all(b"<").unwrap();
        w.write_all(&half).unwrap();
        w.write_all(&half).unwrap();
        assert_eq!((w.run, w.too_long), (MAX_TEXT_RUN, false));
    }
}
