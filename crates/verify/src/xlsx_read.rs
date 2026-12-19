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

/// 파일 하나. `names`는 시트 이름 전부(순서대로), `sheets`는 부른 쪽이 넘긴 이름 가운데 파일에 있는 것만.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XBook {
    pub names: Vec<String>,
    pub sheets: BTreeMap<String, XSheet>,
}

pub const READ_SHEETS: [&str; 9] = [
    "Summary",
    "Steps",
    "FailureKinds",
    "Setup",
    "Windows",
    "Status",
    "Branches",
    "Insights",
    "Other basis",
];
/// 비교 XLSX에서 여는 시트.
pub const COMPARE_READ_SHEETS: [&str; 6] = [
    "Summary",
    "Steps",
    "Step stats",
    "Setup",
    "Runs",
    "Insights",
];
pub const MAX_INFLATED: u64 = 256 * 1024 * 1024;
pub const MAX_XLSX_PART: u64 = 16 * 1024 * 1024;
pub const MAX_XLSX_TEXT: usize = 64 * 1024 * 1024;
/// 시트 XML에서 한 칸이 시작한 뒤 다음 칸이 시작하기 전까지 쌓인 글자(꼴 밖) 바이트 수와, 그 가운데
/// `<t>` 안이면 꼴까지 더한 바이트 수의 상한(1 MiB = 1,048,576). 시트 항목의 `XmlLexer`가 쓴다.
/// 실제 내보내기(`crates/controller/src/export.rs`, `add_worksheet()`만 쓰고 `constant_memory`를
/// 켜지 않는다)의 시트에는 글자 마디가 없다: `rust_xlsxwriter` 0.79.4는 칸에 `<v>` 숫자와 공유 문자열
/// 번호만 적고, 글자는 `xl/sharedStrings.xml`(`MAX_XLSX_PART`에 묶인다)에 적는다. 인라인 글자를
/// 쓴다 해도 한 칸은 많아야 32,767자(`xlsx_text`) × 7바이트(제어 문자의 `_x001B_`꼴) = 229,369바이트다.
pub const MAX_TEXT_RUN: usize = 1_048_576;
/// zip의 모든 항목에서 꼴 하나(시작·끝 꼴, 처리 지시, 시트가 아닌 항목의 주석·CDATA — `<`부터 그 끝
/// `>`까지)의 바이트 수 상한(4,096바이트). quick-xml 0.31은 속성의 이름이 겹치는지 앞의 모든 속성과
/// 견주고(`check_for_duplicates`), calamine 0.26.1 `get_attribute`는 속성 목록을 끝까지 훑으므로 꼴
/// 하나의 비용은 길이의 제곱에 가깝다. 실제 내보내기(`report_to_xlsx` — 컨트롤러 테스트
/// `real_report_to_xlsx_matches_verify`의 두 파일과 스텝 200개·초별 줄 6,000개 파일)의 모든 항목에서 가장
/// 긴 꼴은 288바이트(`docProps/core.xml`의 `<cp:coreProperties …>`), 시트에서는 155바이트다.
pub const MAX_XML_TAG: usize = 4_096;
/// zip의 모든 항목에서 시작 꼴 하나에 든 `=` 바이트 수의 상한(64). quick-xml 0.31 속성 읽기가 겹침을
/// 견주는 이름은 모두 `=`로 끝나므로(`IterState::next` — `=`가 없는 이름은 `ExpectedEq` 오류로 목록에
/// 넣지 않는다) 한 번 훑을 때 견주기는 많아야 64 × 63 / 2 = 2,016번이다. 따옴표 안의 `=`도 센다 —
/// quick-xml 속성 읽기는 이름 안의 따옴표를 따옴표로 보지 않아(`a"="1"`은 이름 `a"`), 꼴의 끝을 찾는
/// 따옴표 상태로 따옴표 안인 자리도 속성 이름일 수 있다. 실제 내보내기(위의 세 파일)의 시작 꼴에서
/// 가장 많은 `=`는 6개(`<pageMargins …>`)다.
pub const MAX_XML_ATTRS: usize = 64;
/// 시트의 칸(`<c>`) 하나에 든 값 자식(`<v>`·`<is>`·`<f>`) 수의 상한. calamine 0.26.1 `read_v`는 `<v>`
/// 하나마다 부모 `<c>`의 속성 목록을 두 번 훑으므로(`s`·`t`), 자식 수를 묶지 않으면 `<v/>`를 이어 붙여
/// 그 훑기를 칸 수·글자 수 상한 밖에서 되풀이할 수 있다. `rust_xlsxwriter` 0.79.4는 칸에 `<v>` 하나
/// (수식이면 `<f>`와 `<v>`)를 적는다.
pub const MAX_CELL_CHILDREN: usize = 2;
/// 시트 XML에서 동시에 열려 있는 요소 수의 상한. quick-xml 0.31은 `check_end_names`를 꺼도 열린
/// 요소의 이름을 모두 모아 두므로(`opened_buffer`) 이 수와 `MAX_XML_NAME`의 곱(16,384바이트)이
/// 그 크기를 묶는다. 실제 내보내기의 시트가 이 상한들 안인 것은 컨트롤러 테스트
/// `real_report_to_xlsx_matches_verify`가 실제 `report_to_xlsx` 파일로 확인한다.
pub const MAX_XML_DEPTH: usize = 64;
/// 시트 XML에서 시작 꼴 이름 하나의 바이트 수 상한.
pub const MAX_XML_NAME: usize = 256;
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

fn is_xml_space(b: u8) -> bool {
    matches!(b, b' ' | b'\r' | b'\n' | b'\t')
}

/// 이름 바이트를 `MAX_XML_NAME + 1`개까지 담고, 실제 길이는 따로 센다.
#[derive(Clone, Copy)]
struct NameBuf {
    buf: [u8; MAX_XML_NAME + 1],
    len: usize,
}

impl NameBuf {
    const EMPTY: NameBuf = NameBuf {
        buf: [0; MAX_XML_NAME + 1],
        len: 0,
    };

    fn push(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
        }
        self.len = self.len.saturating_add(1);
    }

    /// 앞 `len`바이트. 다 담지 못했으면 `None`(담은 어떤 이름과도 같지 않다).
    fn prefix(&self, len: usize) -> Option<&[u8]> {
        (len <= self.buf.len()).then(|| &self.buf[..len])
    }

    fn get(&self) -> Option<&[u8]> {
        self.prefix(self.len)
    }
}

/// 꼴 하나의 이름: quick-xml 0.31과 같게 전체 이름(끝 공백을 뺀다)과 첫 `:` 뒤(지역 이름)를 함께 센다.
#[derive(Clone, Copy)]
struct TagName {
    full: NameBuf,
    full_trim: usize,
    colon: bool,
    local: NameBuf,
    local_trim: usize,
}

impl TagName {
    const EMPTY: TagName = TagName {
        full: NameBuf::EMPTY,
        full_trim: 0,
        colon: false,
        local: NameBuf::EMPTY,
        local_trim: 0,
    };

    fn push(&mut self, b: u8) {
        self.full.push(b);
        if !is_xml_space(b) {
            self.full_trim = self.full.len;
        }
        if self.colon {
            self.local.push(b);
            if !is_xml_space(b) {
                self.local_trim = self.local.len;
            }
        } else if b == b':' {
            self.colon = true;
        }
    }

    /// 시작 꼴 이름의 마지막 바이트(스스로 닫는 꼴의 `/`)를 뺀다. 시작 꼴 이름에는 공백이 없다.
    fn pop(&mut self) {
        if self.colon {
            self.local.len = self.local.len.saturating_sub(1);
            self.local_trim = self.local.len;
        }
        self.full.len = self.full.len.saturating_sub(1);
        self.full_trim = self.full.len;
    }

    /// quick-xml 0.31 `emit_end`처럼 끝 공백을 뺀다. 모두 공백이면 빼지 않는다.
    fn full(&self) -> Option<&[u8]> {
        if self.full_trim == 0 {
            self.full.get()
        } else {
            self.full.prefix(self.full_trim)
        }
    }

    fn local(&self) -> Option<&[u8]> {
        if self.colon {
            self.local.prefix(self.local_trim)
        } else {
            self.full()
        }
    }
}

/// `calamine` 0.26.1의 칸 읽기(`XlsxCellReader::new`·`next_cell`·`read_value`·`read_string`)가 지금
/// 어디에 있는지. 글자를 한 값에 붙여 모으는 곳은 `Value`·`Inline`·`Run`이다.
#[derive(Clone, Copy, PartialEq, Debug)]
enum CellMode {
    /// `<sheetData>` 앞.
    Header,
    /// 칸 밖(`next_cell`의 바깥 고리).
    Rows,
    /// `<c>` 안, 값 요소 밖.
    Cell,
    /// `<v>` 안: 같은 이름의 끝 꼴까지 글자를 붙인다.
    Value,
    /// `<is>` 안: 지역 이름이 `closing`인 끝 꼴까지. `<r>`가 있었으면 `<t>`마다 붙인다.
    Inline,
    /// `<is>`의 `<t>` 안: 같은 이름의 끝 꼴까지 글자를 붙인다.
    Run,
    /// `read_to_end_into`: 같은 이름의 끝 꼴까지 건너뛴다(같은 이름의 시작 꼴은 깊이를 더한다).
    Skip,
    /// calamine이 읽기를 마쳤거나 오류로 멈춘 뒤.
    Done,
}

/// zip 항목 하나를 풀면서 바이트마다 훑는다(`write` 호출을 건너 상태를 잇고, 메모리는 고정). 모든
/// 항목에서 거부하는 것: 꼴 하나가 `MAX_XML_TAG`바이트를 넘거나 시작 꼴 하나의 `=`가
/// `MAX_XML_ATTRS`개를 넘는다. 시트가 아닌 항목(`sheet` 거짓)은 이 둘만 본다 — `<!`는 quick-xml 0.31과
/// 같게 주석(`<!-`)은 `<`부터 7바이트째 이후의 `>` 가운데 앞 두 바이트가 `--`인 첫 `>`에서,
/// CDATA(`<![`)는 앞 두 바이트가 `]]`인 첫 `>`에서 끝난다고 보고 그때까지를 꼴 하나로 세며,
/// DOCTYPE(`<!D`·`<!d`)과 그 밖의 `<!`는 거부한다(quick-xml은 DOCTYPE의 끝을 읽기 버퍼 한 덩이 안의
/// `<`·`>` 수로 찾아 끝이 덩이 경계에 따라 다르고, 그 밖의 `<!`는 오류로 멈춘다). 꼴의 끝은 quick-xml 0.31과 같다: 시작 꼴은 따옴표 밖의 첫 `>`, 끝 꼴은 첫
/// `>`(따옴표를 보지 않는다). 처리 지시는 `?` 바로 뒤의 `>`에서 끝난다고 보고 그때까지를 꼴 하나로
/// 센다 — quick-xml은 첫 `>`에서 끝내고 그 앞이 `?`가 아니면 오류로 멈추므로, quick-xml이 받는 처리
/// 지시에서는 두 끝이 같고 오류로 멈추는 파일에서는 이 훑기가 더 길게 센다.
/// 시트 항목(`sheet` 참)은 더해서 넘으면 거부한다: (가) `calamine`이 새 칸을 시작한 뒤 다음 칸을
/// 시작하기 전까지의 글자(꼴 밖 바이트)가 `MAX_TEXT_RUN`바이트(첫 칸 앞은 항목 처음부터 센다). `<t>`
/// 안(`CellMode::Run`)에서는 꼴의 바이트도 같은 수에 더한다 — calamine 0.26.1 `read_string`의 `<t>`
/// 고리는 버퍼(`val_buf`)를 사건마다 비우지 않아 꼴도 쌓인다(다른 고리는 사건마다 비우거나
/// `read_to_end_into`로 건너뛴다) (나) 열린 요소 `MAX_XML_DEPTH`개 · 시작 꼴 이름 `MAX_XML_NAME`바이트
/// (다) `<!` (주석·CDATA·DOCTYPE — 실제 내보내기는 쓰지 않는다). (가)의 「새 칸」은 calamine이 실제로
/// 칸을 시작하는 자리만이다 — 글자 칸 안(`<t>`·`<v>`·`<is>`)의 `<c>`는 calamine이 건너뛰며 글자를 계속
/// 붙이므로 새로 세지 않는다.
struct XmlLexer {
    sheet: bool,
    lex: Lex,
    construct: usize,
    eqs: usize,
    chars: usize,
    kids: usize,
    name: TagName,
    name_open: bool,
    last: Option<u8>,
    depth: usize,
    mode: CellMode,
    closing: NameBuf,
    inner: NameBuf,
    rich: bool,
    phonetic: bool,
    skip_depth: u64,
    refused: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Quote {
    None,
    Single,
    Double,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Lex {
    Text,
    AfterLt,
    Start(Quote),
    End,
    Pi {
        after_q: bool,
    },
    /// `<!` 바로 뒤(시트가 아닌 항목).
    Bang,
    /// 주석(`cdata` 거짓) 또는 CDATA 안. `prev`는 앞의 두 바이트(`<!` 뒤에서만 센다).
    Skip {
        cdata: bool,
        prev: [u8; 2],
    },
}

impl XmlLexer {
    fn new(sheet: bool) -> XmlLexer {
        XmlLexer {
            sheet,
            lex: Lex::Text,
            construct: 0,
            eqs: 0,
            chars: 0,
            kids: 0,
            name: TagName::EMPTY,
            name_open: false,
            last: None,
            depth: 0,
            mode: CellMode::Header,
            closing: NameBuf::EMPTY,
            inner: NameBuf::EMPTY,
            rich: false,
            phonetic: false,
            skip_depth: 0,
            refused: false,
        }
    }

    fn step(&mut self, b: u8) -> Result<(), ()> {
        // 꼴 밖 글자는 `write`가 먼저 세므로 여기 오는 바이트는 `<`이거나 꼴 안이다. `<t>` 안이면 꼴의
        // 바이트(`<`·`>` 포함)도 칸의 수에 더한다. 꼴이 끝나 모드가 바뀌기 전에 세므로 `</t>`는 세고 `<t>`는
        // 세지 않는다(시트가 아닌 항목은 모드가 늘 `Header`다).
        if self.mode == CellMode::Run {
            self.chars = self.chars.saturating_add(1);
            if self.chars > MAX_TEXT_RUN {
                return Err(());
            }
        }
        if self.lex == Lex::Text {
            if b == b'<' {
                self.lex = Lex::AfterLt;
                self.construct = 1;
            }
            return Ok(());
        }
        self.construct += 1;
        if self.construct > MAX_XML_TAG {
            return Err(());
        }
        match self.lex {
            Lex::Text => {}
            Lex::AfterLt => match b {
                b'!' if self.sheet => return Err(()),
                b'!' => self.lex = Lex::Bang,
                b'/' => {
                    self.lex = Lex::End;
                    self.name = TagName::EMPTY;
                }
                b'?' => self.lex = Lex::Pi { after_q: false },
                _ => {
                    self.lex = Lex::Start(Quote::None);
                    self.name = TagName::EMPTY;
                    self.name_open = true;
                    self.last = None;
                    self.eqs = 0;
                    return self.start_byte(b, Quote::None);
                }
            },
            Lex::Start(q) => return self.start_byte(b, q),
            Lex::End => {
                if b == b'>' {
                    self.lex = Lex::Text;
                    if self.sheet {
                        self.depth = self.depth.saturating_sub(1);
                        let name = self.name;
                        self.on_end(name.full(), name.local());
                    }
                } else {
                    self.name.push(b);
                }
            }
            Lex::Pi { after_q } => {
                self.lex = if b == b'>' && after_q {
                    Lex::Text
                } else {
                    Lex::Pi { after_q: b == b'?' }
                };
            }
            // quick-xml 0.31 `BangType::new`: `<!` 다음 바이트가 종류를 정한다.
            Lex::Bang => match b {
                b'-' | b'[' => {
                    self.lex = Lex::Skip {
                        cdata: b == b'[',
                        prev: [0, b],
                    }
                }
                _ => return Err(()),
            },
            // quick-xml 0.31 `BangType::parse`: 주석은 `!`에서 5바이트 넘게 떨어진(`<`부터 7바이트째 이후)
            // `>` 가운데 앞 두 바이트가 `--`인 첫 `>`, CDATA는 앞 두 바이트가 `]]`인 첫 `>`에서 끝난다.
            Lex::Skip { cdata, prev } => {
                let end = if cdata {
                    prev == *b"]]"
                } else {
                    prev == *b"--" && self.construct >= 7
                };
                self.lex = if b == b'>' && end {
                    Lex::Text
                } else {
                    Lex::Skip {
                        cdata,
                        prev: [prev[1], b],
                    }
                };
            }
        }
        Ok(())
    }

    fn start_byte(&mut self, b: u8, q: Quote) -> Result<(), ()> {
        if q == Quote::None && b == b'>' {
            self.lex = Lex::Text;
            return self.finish_start();
        }
        // 시작 꼴의 `=`는 따옴표 안이든 밖이든 센다(`MAX_XML_ATTRS`).
        if b == b'=' {
            self.eqs += 1;
            if self.eqs > MAX_XML_ATTRS {
                return Err(());
            }
        }
        self.lex = Lex::Start(match (q, b) {
            (Quote::None, b'\'') => Quote::Single,
            (Quote::None, b'"') => Quote::Double,
            (Quote::Single, b'\'') | (Quote::Double, b'"') => Quote::None,
            _ => q,
        });
        self.last = Some(b);
        if self.name_open {
            if is_xml_space(b) {
                self.name_open = false;
            } else {
                self.name.push(b);
            }
        }
        Ok(())
    }

    /// quick-xml 0.31 `emit_start`: 이름은 첫 공백 앞까지, 내용이 `/`로 끝나면 스스로 닫는 꼴이고 공백이
    /// 없으면 그 `/`는 이름이 아니다. `expand_empty_elements(true)`라 스스로 닫는 꼴은 시작과 끝이다.
    fn finish_start(&mut self) -> Result<(), ()> {
        if !self.sheet {
            return Ok(());
        }
        let empty = self.last == Some(b'/');
        if empty && self.name_open {
            self.name.pop();
        }
        if self.name.full.len > MAX_XML_NAME || self.depth >= MAX_XML_DEPTH {
            return Err(());
        }
        let name = self.name;
        // 이름이 `MAX_XML_NAME` 이하라 `full`·`local`은 늘 있다.
        let (full, local) = (name.full().unwrap_or(&[]), name.local().unwrap_or(&[]));
        self.on_start(full, local)?;
        if empty {
            self.on_end(Some(full), Some(local));
        } else {
            self.depth += 1;
        }
        Ok(())
    }

    fn on_start(&mut self, full: &[u8], local: &[u8]) -> Result<(), ()> {
        match self.mode {
            CellMode::Header if local == b"sheetData" => self.mode = CellMode::Rows,
            CellMode::Rows if local == b"c" => {
                self.mode = CellMode::Cell;
                self.chars = 0;
                self.kids = 0;
            }
            CellMode::Cell => {
                self.kids += 1;
                if self.kids > MAX_CELL_CHILDREN {
                    return Err(());
                }
                self.mode = match local {
                    b"is" => {
                        set_name(&mut self.closing, full);
                        self.rich = false;
                        self.phonetic = false;
                        CellMode::Inline
                    }
                    b"v" => {
                        set_name(&mut self.inner, full);
                        CellMode::Value
                    }
                    b"f" => {
                        set_name(&mut self.inner, full);
                        self.skip_depth = 0;
                        CellMode::Skip
                    }
                    // `read_value`의 `UnexpectedNode` 오류: calamine이 멈춘다.
                    _ => CellMode::Done,
                }
            }
            CellMode::Inline => {
                if local == b"r" {
                    self.rich = true;
                } else if local == b"rPh" {
                    self.phonetic = true;
                } else if local == b"t" && !self.phonetic {
                    set_name(&mut self.inner, full);
                    self.mode = CellMode::Run;
                }
            }
            CellMode::Skip if self.inner.get() == Some(full) => {
                self.skip_depth = self.skip_depth.saturating_add(1);
            }
            _ => {}
        }
        Ok(())
    }

    fn on_end(&mut self, full: Option<&[u8]>, local: Option<&[u8]>) {
        let inner = self.inner.get();
        let closing = self.closing.get();
        match self.mode {
            CellMode::Rows if local == Some(b"sheetData") => self.mode = CellMode::Done,
            CellMode::Cell if local == Some(b"c") => self.mode = CellMode::Rows,
            CellMode::Value if full.is_some() && full == inner => self.mode = CellMode::Cell,
            CellMode::Inline => {
                if local.is_some() && local == closing {
                    self.mode = CellMode::Cell;
                } else if local == Some(b"rPh") {
                    self.phonetic = false;
                }
            }
            CellMode::Run if full.is_some() && full == inner => {
                if self.rich {
                    self.mode = CellMode::Inline;
                } else {
                    // 리치 글자가 아니면 `read_to_end_into(closing)`로 `</is>`까지 건너뛴다.
                    self.inner = self.closing;
                    self.skip_depth = 0;
                    self.mode = CellMode::Skip;
                }
            }
            CellMode::Skip if full.is_some() && full == inner => {
                if self.skip_depth == 0 {
                    self.mode = CellMode::Cell;
                } else {
                    self.skip_depth -= 1;
                }
            }
            _ => {}
        }
    }
}

fn set_name(dst: &mut NameBuf, name: &[u8]) {
    *dst = NameBuf::EMPTY;
    for &b in name {
        dst.push(b);
    }
}

impl std::io::Write for XmlLexer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut i = 0;
        while i < buf.len() {
            if self.lex == Lex::Text {
                // 글자는 다음 `<`까지 한 번에 센다(시트 항목만).
                let n = buf[i..]
                    .iter()
                    .position(|&b| b == b'<')
                    .unwrap_or(buf.len() - i);
                if self.sheet {
                    self.chars = self.chars.saturating_add(n);
                }
                if self.chars > MAX_TEXT_RUN {
                    self.refused = true;
                    return Err(std::io::Error::other("xml"));
                }
                i += n;
                if i == buf.len() {
                    break;
                }
            }
            if self.step(buf[i]).is_err() {
                self.refused = true;
                return Err(std::io::Error::other("xml"));
            }
            i += 1;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `calamine` 0.26.1이 시트로 열 수 있는 항목 이름인가. calamine은 통합 문서 관계의 대상을 `xl/`로
/// 시작하게 고친 뒤(`/xl/…` → `xl/…`, `xl/…` 그대로, 그 밖은 앞에 `xl/`) 둘째 마디가 `worksheets`·
/// `chartsheets`·`dialogsheets`가 아니면 거부하고(`read_workbook`), 그 경로와 대소문자만 다른 항목을
/// 연다(`xml_reader`의 `eq_ignore_ascii_case`). 그래서 열리는 항목의 이름은 ASCII 대소문자를 무시하면
/// `xl/` + 그 셋 가운데 하나로 시작하고 그 뒤는 끝이거나 `/`다.
fn is_sheet_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["xl/worksheets", "xl/chartsheets", "xl/dialogsheets"]
        .iter()
        .any(|p| {
            lower
                .strip_prefix(p)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
}

/// `inflated_size`와 같고, 시트가 아닌 항목(`is_sheet_entry`)은 하나가 `part_cap`을 넘어도 `TooBig`이다.
/// 모든 항목을 같은 풀기에서 XML로 보고 `XmlLexer`로도 훑는다(시트 항목은 시트 규칙까지): 그 상한을
/// 넘으면 `TooMuchText`. 실제 내보내기의 항목 17개는 모두 XML이다(이진 항목이 없다).
pub fn inflated_size_capped(bytes: &[u8], cap: u64, part_cap: u64) -> Result<u64, XlsxError> {
    // `zip`(2.4.2)은 우리 상한이 걸리기 전에, 파일에 적힌 항목 수만큼 항목 목록 자리를 먼저 잡는다.
    // 그 수는 파일 길이에 묶인다(zip64는 항목 수 × 46바이트가 끝 기록 앞에 들어가야 하고,
    // zip32는 65,535 이하) — 본문 상한 `MAX_BODY`(16 MiB)면 많아야 364,722개다. 항목 하나의 자리
    // (`ZipFileData`)는 208바이트라(zip 2.4.2, 64비트 빌드에서 `size_of`로 잰 값) 목록 자리를 먼저
    // 잡는 것만 많아야 364,722 × 208 = 75,862,176바이트다. 항목이 모두 읽히면 `zip`은 첫 목록이 살아
    // 있는 동안 같은 수의 둘째 목록(이름으로 찾는 표, `SharedBuilder::build`)을 만들고 항목마다 이름
    // 글자도 따로 잡는다 — 그때의 최고 메모리는 재지 않았다. 이 비용은 `MAX_BODY`에 비례해 커진다.
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| XlsxError::Unreadable)?;
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| XlsxError::Unreadable)?;
        let is_sheet = is_sheet_entry(entry.name());
        let remaining = cap.saturating_sub(total);
        let limit = if is_sheet {
            remaining
        } else {
            remaining.min(part_cap)
        };
        let mut taken = entry.take(limit.saturating_add(1));
        let mut lexer = XmlLexer::new(is_sheet);
        let n = match std::io::copy(&mut taken, &mut lexer) {
            Ok(n) => n,
            Err(_) if lexer.refused => return Err(XlsxError::TooMuchText),
            Err(_) => return Err(XlsxError::Unreadable),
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
    read_xlsx_sheets(bytes, &READ_SHEETS)
}

/// `sheets`에 든 이름 가운데 파일에 있는 시트만 연다. 상한은 `read_xlsx`와 같다.
pub fn read_xlsx_sheets(bytes: &[u8], sheets: &[&str]) -> Result<XBook, XlsxError> {
    read_xlsx_sheets_capped(bytes, sheets, MAX_INFLATED, MAX_XLSX_CELLS, MAX_XLSX_TEXT)
}

pub fn read_xlsx_capped(
    bytes: &[u8],
    inflated_cap: u64,
    cell_cap: usize,
    text_cap: usize,
) -> Result<XBook, XlsxError> {
    read_xlsx_sheets_capped(bytes, &READ_SHEETS, inflated_cap, cell_cap, text_cap)
}

/// `read_xlsx_capped`와 같되 여는 이름을 받는다.
pub fn read_xlsx_sheets_capped(
    bytes: &[u8],
    sheets: &[&str],
    inflated_cap: u64,
    cell_cap: usize,
    text_cap: usize,
) -> Result<XBook, XlsxError> {
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(XlsxError::Unreadable);
    }
    READING.with(|r| r.set(true));
    let out = catch_unwind(AssertUnwindSafe(|| {
        read_book(bytes, sheets, inflated_cap, cell_cap, text_cap)
    }));
    READING.with(|r| r.set(false));
    out.unwrap_or(Err(XlsxError::Unreadable))
}

fn read_book(
    bytes: &[u8],
    wanted: &[&str],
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
    for &name in wanted {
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

    use super::{CellMode, Lex, MAX_TEXT_RUN, MAX_XML_ATTRS, XmlLexer};

    fn feed(w: &mut XmlLexer, parts: &[&[u8]]) -> std::io::Result<()> {
        for p in parts {
            w.write_all(p)?;
        }
        Ok(())
    }

    #[test]
    fn lexer_counts_characters_across_writes() {
        let half = vec![b'a'; MAX_TEXT_RUN / 2];
        let mut w = XmlLexer::new(true);
        feed(&mut w, &[b"<sheetData><c><v>", &half, &half]).unwrap();
        assert_eq!((w.chars, w.refused), (MAX_TEXT_RUN, false));
        assert!(w.write_all(b"a").is_err());
        assert!(w.refused);
    }

    #[test]
    fn lexer_carries_a_split_tag_name() {
        // `<` · `c` · `>`를 따로 받아도 칸의 시작이다: 글자 수를 새로 센다.
        let full = vec![b'a'; MAX_TEXT_RUN];
        let mut w = XmlLexer::new(true);
        feed(&mut w, &[b"<sheetData><c>", &full, b"</c><", b"c", b">"]).unwrap();
        assert_eq!((w.mode, w.chars), (CellMode::Cell, 0));
        feed(&mut w, &[&full, b"</", b"c", b"><x", b":", b"c/", b">"]).unwrap();
        assert_eq!((w.mode, w.chars), (CellMode::Rows, 0));
        assert!(w.write_all(&full).is_ok());
    }

    #[test]
    fn lexer_carries_a_split_quote() {
        // 따옴표 값 안의 `>`는 나뉘어 와도 꼴을 끝내지 않는다: 꼴 하나가 상한을 넘는다.
        let half = vec![b'a'; MAX_TEXT_RUN / 2];
        let mut w = XmlLexer::new(true);
        let r = feed(&mut w, &[b"<sheetData><c x=\"", &half, b">", &half, b"\">"]);
        assert!(r.is_err() && w.refused);
        // `'` 안의 `"`는 따옴표를 닫지 않는다.
        let mut w = XmlLexer::new(true);
        feed(&mut w, &[b"<sheetData><c x='", b"\"", b">", b"'", b">"]).unwrap();
        assert_eq!((w.mode, w.depth), (CellMode::Cell, 2));
    }

    #[test]
    fn lexer_carries_a_split_pi_end() {
        // `?` · `>`를 따로 받아도 처리 지시가 끝난다: 뒤의 바이트는 처리 지시가 아니다.
        let full = vec![b'a'; MAX_TEXT_RUN];
        let mut w = XmlLexer::new(true);
        feed(&mut w, &[b"<?p x ?", b">", b"<sheetData><c/>", &full]).unwrap();
        assert_eq!(w.mode, CellMode::Rows);
        // `?`와 `>` 사이에 다른 바이트가 있으면 끝이 아니다.
        let mut w = XmlLexer::new(true);
        let r = feed(&mut w, &[b"<?p ?", b" >", b"<sheetData><c/>", &full]);
        assert!(r.is_err() && w.refused);
    }

    #[test]
    fn lexer_refuses_bang_split_from_lt() {
        let mut w = XmlLexer::new(true);
        assert!(feed(&mut w, &[b"<sheetData><", b"!--x-->"]).is_err());
        assert!(w.refused);
    }

    #[test]
    fn lexer_carries_a_split_comment_end() {
        // 시트가 아닌 항목: `-` · `-` · `>`를 따로 받아도 주석이 끝난다.
        let mut w = XmlLexer::new(false);
        feed(&mut w, &[b"<r><!-- a -", b"-", b">"]).unwrap();
        assert_eq!(w.lex, Lex::Text);
        // `]` · `]>`도 같다.
        let mut w = XmlLexer::new(false);
        feed(&mut w, &[b"<![CDATA[ x ]", b"]>"]).unwrap();
        assert_eq!(w.lex, Lex::Text);
        // `- ->`는 끝이 아니다.
        let mut w = XmlLexer::new(false);
        feed(&mut w, &[b"<!-- a -", b" ->"]).unwrap();
        assert!(matches!(w.lex, Lex::Skip { cdata: false, .. }));
    }

    #[test]
    fn lexer_counts_equals_across_writes_and_resets_per_tag() {
        let eqs = vec![b'='; MAX_XML_ATTRS];
        let mut w = XmlLexer::new(false);
        // 꼴마다 새로 센다.
        feed(&mut w, &[b"<a", &eqs, b">", b"<b", &eqs, b">"]).unwrap();
        // 나뉘어 와도 한 꼴의 `=`는 함께 센다.
        let mut w = XmlLexer::new(false);
        let r = feed(&mut w, &[b"<a", &eqs[..10], &eqs[10..], b"=", b">"]);
        assert!(r.is_err() && w.refused);
        // 끝 꼴·처리 지시의 `=`는 세지 않는다.
        let mut w = XmlLexer::new(false);
        feed(
            &mut w,
            &[b"</a", &eqs, &eqs, b">", b"<?p ", &eqs, &eqs, b"?>"],
        )
        .unwrap();
    }

    #[test]
    fn lexer_skips_text_rules_outside_sheets() {
        // 시트가 아닌 항목에는 글자 길이·깊이·이름 상한이 없다.
        let long = vec![b'a'; MAX_TEXT_RUN + 1];
        let name = vec![b'n'; 300];
        let mut w = XmlLexer::new(false);
        feed(
            &mut w,
            &[&long, b"<", &name, b">", &"<a>".repeat(100).into_bytes()],
        )
        .unwrap();
        assert!(!w.refused);
    }
}
