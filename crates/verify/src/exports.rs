//! 내려받은 내보내기 파일(CSV)을 읽는 바탕 — 줄·칸 나누기와 덧말용 글자 자르기.

/// 파일을 줄·칸으로 읽지 못한 까닭.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ReadError {
    NotUtf8,
    UnclosedQuote,
    TooManyRows,
}

/// 읽는 줄 수의 상한. 대상이 준 줄 수만큼 메모리를 잡지 않는다.
pub const MAX_CSV_ROWS: usize = 1_000_000;

const CLIP_CHARS: usize = 64;

/// 덧말에 싣는 글자: 제어 문자는 `?`, 64자(글자 수)를 넘으면 잘라 `…`을 붙인다.
pub fn clip_text(s: &str) -> String {
    let mut out: String = s
        .chars()
        .take(CLIP_CHARS)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if s.chars().nth(CLIP_CHARS).is_some() {
        out.push('…');
    }
    out
}

/// CSV 바이트를 줄마다 칸의 목록으로 읽는다. 빈 줄은 빈 `Vec`.
pub fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, ReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ReadError::NotUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut field_quoted = false;
    let mut in_quotes = false;
    // 마지막 줄 끝의 줄바꿈이 없어도 남은 글자가 있으면 한 줄이다.
    let mut pending = false;
    let mut chars = text.chars().peekable();

    fn end_row(
        rows: &mut Vec<Vec<String>>,
        fields: &mut Vec<String>,
        field: &mut String,
        quoted: &mut bool,
    ) -> Result<(), ReadError> {
        if rows.len() >= MAX_CSV_ROWS {
            return Err(ReadError::TooManyRows);
        }
        if fields.is_empty() && field.is_empty() && !*quoted {
            rows.push(Vec::new());
        } else {
            fields.push(std::mem::take(field));
            rows.push(std::mem::take(fields));
        }
        *quoted = false;
        Ok(())
    }

    while let Some(c) = chars.next() {
        pending = true;
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !field_quoted => {
                in_quotes = true;
                field_quoted = true;
            }
            ',' => {
                fields.push(std::mem::take(&mut field));
                field_quoted = false;
            }
            '\n' => {
                end_row(&mut rows, &mut fields, &mut field, &mut field_quoted)?;
                pending = false;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err(ReadError::UnclosedQuote);
    }
    if pending {
        end_row(&mut rows, &mut fields, &mut field, &mut field_quoted)?;
    }
    Ok(rows)
}
