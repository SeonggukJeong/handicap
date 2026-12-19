//! 응답 본문 글자 인코딩 고르기·풀기 (본문 검사 A3, ADR-0071).
//!
//! 자동 판단 순서는 계약이다: UTF-16 BOM -> 본문 전체가 올바른 UTF-8 -> `Content-Type`의
//! `charset` -> (JSON이 아니면) 앞 1024바이트의 `<meta>` -> 손실 UTF-8.

use encoding_rs::{EUC_KR, Encoding, UTF_8, UTF_16BE, UTF_16LE};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// 스텝에 직접 지정하는 응답 글자 인코딩 (`response_charset`). 낱말은 정확히 이 글자.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseCharset {
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "euc-kr")]
    EucKr,
}

/// 고른 인코딩 + 떼어낼 BOM 길이.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    encoding: &'static Encoding,
    bom_len: usize,
}

impl Choice {
    const UTF8: Choice = Choice {
        encoding: UTF_8,
        bom_len: 0,
    };

    pub fn is_utf8(self) -> bool {
        self.encoding == UTF_8
    }

    pub fn name(self) -> &'static str {
        self.encoding.name()
    }

    pub fn decode<'b>(self, bytes: &'b [u8]) -> Cow<'b, str> {
        if self.is_utf8() {
            return String::from_utf8_lossy(bytes);
        }
        let rest = bytes.get(self.bom_len..).unwrap_or(&[]);
        self.encoding.decode_without_bom_handling(rest).0
    }
}

fn header_value<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// `Content-Type` 값의 `charset` 파라미터 (따옴표 벗김, 이름은 대소문자 무시).
fn content_type_charset(ct: &str) -> Option<&str> {
    ct.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("charset") {
            return None;
        }
        let v = v.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        (!v.is_empty()).then_some(v)
    })
}

fn is_json_content_type(ct: &str) -> bool {
    let essence = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    essence.ends_with("/json") || essence.ends_with("+json")
}

fn find_ci(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len())
        .find(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

/// 본문 앞 1024바이트의 `<meta ...>` 태그 안 `charset=` 값. UTF-16을 가리키면 UTF-8로 본다.
fn meta_charset(body: &[u8]) -> Option<&'static Encoding> {
    let head = &body[..body.len().min(1024)];
    let mut pos = 0;
    while let Some(i) = find_ci(head, b"<meta", pos) {
        let end = head[i..]
            .iter()
            .position(|&b| b == b'>')
            .map_or(head.len(), |e| i + e);
        let tag = &head[i..end];
        if let Some(c) = find_ci(tag, b"charset", 0) {
            let mut rest = &tag[c + 7..];
            while let [b, tail @ ..] = rest {
                if b.is_ascii_whitespace() {
                    rest = tail;
                } else {
                    break;
                }
            }
            if let [b'=', tail @ ..] = rest {
                let mut v = tail;
                while let [b, t @ ..] = v {
                    if b.is_ascii_whitespace() {
                        v = t;
                    } else {
                        break;
                    }
                }
                if let [b'"' | b'\'', t @ ..] = v {
                    v = t;
                }
                let n = v
                    .iter()
                    .position(|&b| {
                        matches!(b, b'"' | b'\'' | b';' | b'>' | b'/') || b.is_ascii_whitespace()
                    })
                    .unwrap_or(v.len());
                if let Some(enc) = Encoding::for_label_no_replacement(&v[..n]) {
                    return Some(if enc == UTF_16LE || enc == UTF_16BE {
                        UTF_8
                    } else {
                        enc
                    });
                }
            }
        }
        pos = i + 5;
    }
    None
}

fn pick(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &[u8],
    utf8_ok: bool,
) -> Choice {
    match explicit {
        Some(ResponseCharset::Utf8) => return Choice::UTF8,
        Some(ResponseCharset::EucKr) => {
            return Choice {
                encoding: EUC_KR,
                bom_len: 0,
            };
        }
        None => {}
    }
    if body.starts_with(&[0xFF, 0xFE]) {
        return Choice {
            encoding: UTF_16LE,
            bom_len: 2,
        };
    }
    if body.starts_with(&[0xFE, 0xFF]) {
        return Choice {
            encoding: UTF_16BE,
            bom_len: 2,
        };
    }
    if utf8_ok {
        return Choice::UTF8;
    }
    let ct = header_value(headers, "content-type");
    if let Some(enc) = ct
        .and_then(content_type_charset)
        .and_then(|l| Encoding::for_label_no_replacement(l.as_bytes()))
    {
        return Choice {
            encoding: enc,
            bom_len: 0,
        };
    }
    if !ct.is_some_and(is_json_content_type)
        && let Some(enc) = meta_charset(body)
    {
        return Choice {
            encoding: enc,
            bom_len: 0,
        };
    }
    Choice::UTF8
}

/// 인코딩만 고른다. 자동이면 본문 전체의 UTF-8 확인을 한 번 한다.
pub fn choose(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &[u8],
) -> Choice {
    let utf8_ok = explicit.is_none() && std::str::from_utf8(body).is_ok();
    pick(explicit, headers, body, utf8_ok)
}

#[cfg(test)]
thread_local! {
    /// 테스트 전용: 이 스레드에서 [`decode_body`]를 부른 횟수 — 「경로 줄만 있는 UTF-8 JSON은 UTF-8
    /// 확인을 따로 하지 않는다」(A3 부하 경로 비용) 잠금.
    pub(crate) static BODY_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 판정용 전체 풀기. 올바른 UTF-8이면 확인한 `&str`을 그대로 빌린다(UTF-8 확인 1회).
pub fn decode_body<'b>(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &'b [u8],
) -> (Cow<'b, str>, Choice) {
    #[cfg(test)]
    BODY_DECODES.with(|c| c.set(c.get() + 1));
    let utf8 = if explicit == Some(ResponseCharset::EucKr) {
        None
    } else {
        std::str::from_utf8(body).ok()
    };
    let choice = pick(explicit, headers, body, utf8.is_some());
    if choice.is_utf8()
        && let Some(s) = utf8
    {
        return (Cow::Borrowed(s), choice);
    }
    (choice.decode(body), choice)
}

/// 미리 실행 화면 글자: 앞 `min(len, cap)` 바이트만 풀고 자르지 않는다.
pub fn trace_text(choice: Choice, body: &[u8], cap: usize) -> String {
    choice.decode(&body[..body.len().min(cap)]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn euc(s: &str) -> Vec<u8> {
        EUC_KR.encode(s).0.into_owned()
    }
    fn hdr(ct: &str) -> Vec<(String, String)> {
        vec![("content-type".into(), ct.into())]
    }
    fn utf16le(s: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    }

    #[test]
    fn choose_table() {
        let utf8 = "오류".as_bytes().to_vec();
        let e = euc("오류");
        let mut meta1 = b"<meta charset=\"euc-kr\">".to_vec();
        meta1.extend_from_slice(&e);
        let mut meta2 =
            b"<META http-equiv=\"Content-Type\" content=\"text/html; charset=EUC-KR\">".to_vec();
        meta2.extend_from_slice(&e);
        let mut late = vec![b' '; 1100];
        late.extend_from_slice(b"<meta charset=\"euc-kr\">");
        late.extend_from_slice(&e);
        let mut meta16 = b"<meta charset=\"utf-16\">".to_vec();
        meta16.extend_from_slice(&e);
        let mut bom8 = vec![0xEF, 0xBB, 0xBF];
        bom8.extend_from_slice("오류".as_bytes());
        let none: Vec<(String, String)> = vec![];
        let mut meta_w = b"<meta charset=\"windows-1252\">".to_vec();
        meta_w.extend_from_slice(&e);
        let two_ct: Vec<(String, String)> = vec![
            ("content-type".into(), "text/html; charset=euc-kr".into()),
            (
                "content-type".into(),
                "text/html; charset=windows-1252".into(),
            ),
        ];

        #[allow(clippy::type_complexity)]
        let rows: Vec<(
            Option<ResponseCharset>,
            Vec<(String, String)>,
            Vec<u8>,
            &str,
        )> = vec![
            (
                None,
                hdr("text/html; charset=ISO-8859-1"),
                utf8.clone(),
                "UTF-8",
            ),
            (None, hdr("text/html; charset=euc-kr"), e.clone(), "EUC-KR"),
            (
                None,
                hdr("text/html; Charset=\"EUC-KR\""),
                e.clone(),
                "EUC-KR",
            ),
            (None, none.clone(), meta1.clone(), "EUC-KR"),
            (None, none.clone(), meta2, "EUC-KR"),
            (None, hdr("application/json"), meta1.clone(), "UTF-8"),
            (
                None,
                hdr("application/problem+json"),
                meta1.clone(),
                "UTF-8",
            ),
            (None, hdr("text/html; charset=foo"), meta1.clone(), "EUC-KR"),
            (None, hdr("text/html; charset=euc-kr"), meta_w, "EUC-KR"),
            (
                None,
                hdr("text/html; charset=euc-kr"),
                utf16le("오류"),
                "UTF-16LE",
            ),
            (None, two_ct, e.clone(), "EUC-KR"),
            (
                None,
                hdr("text/html; charset=iso-2022-kr"),
                e.clone(),
                "UTF-8",
            ),
            (None, none.clone(), late, "UTF-8"),
            (None, none.clone(), meta16, "UTF-8"),
            (None, none.clone(), utf16le("오류"), "UTF-16LE"),
            (None, none.clone(), bom8, "UTF-8"),
            (None, none.clone(), vec![], "UTF-8"),
            (
                Some(ResponseCharset::EucKr),
                hdr("text/html; charset=utf-8"),
                utf8.clone(),
                "EUC-KR",
            ),
            (
                Some(ResponseCharset::Utf8),
                hdr("text/html; charset=euc-kr"),
                e.clone(),
                "UTF-8",
            ),
        ];
        for (i, (ex, h, b, want)) in rows.iter().enumerate() {
            assert_eq!(choose(*ex, h, b).name(), *want, "row {i}");
        }
    }

    #[test]
    fn decode_body_borrows_valid_utf8() {
        let (s, c) = decode_body(None, &[], "오류 ok".as_bytes());
        assert!(matches!(s, Cow::Borrowed(_)));
        assert_eq!(s, "오류 ok");
        assert!(c.is_utf8());
    }

    #[test]
    fn decode_euc_kr_and_utf16() {
        let b = euc("오류가 있습니다");
        let (s, _) = decode_body(None, &hdr("text/html; charset=euc-kr"), &b);
        assert_eq!(s, "오류가 있습니다");
        let b = utf16le("오류");
        let (s, _) = decode_body(None, &[], &b);
        assert_eq!(s, "오류");
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice("오류".as_bytes());
        let (s, _) = decode_body(None, &[], &b);
        assert_eq!(s, "\u{feff}오류");
    }

    #[test]
    fn trace_text_prefix() {
        let cap = 1024 * 1024;
        let body = "가".repeat(400_000).into_bytes();
        let c = choose(None, &[], &body);
        assert_eq!(
            trace_text(c, &body, cap),
            String::from_utf8_lossy(&body[..cap]).into_owned()
        );
        let c = choose(Some(ResponseCharset::EucKr), &[], &[]);
        let b = euc(&"가".repeat(400_000));
        assert_eq!(b.len(), 800_000);
        assert_eq!(trace_text(c, &b, cap), "가".repeat(400_000));
        let b = euc(&"가".repeat(600_000));
        assert_eq!(trace_text(c, &b, cap), "가".repeat(524_288));
    }
}
