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
        #[cfg(test)]
        BODY_DECODES.with(|c| c.set(c.get() + 1));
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
    let essence = ct.split(';').next().unwrap_or("").trim().as_bytes();
    let ends_with = |suffix: &[u8]| {
        essence.len() >= suffix.len()
            && essence[essence.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
    };
    ends_with(b"/json") || ends_with(b"+json")
}

/// `<meta>`를 찾는 창 — 본문 앞 이만큼만 본다.
const META_WINDOW: usize = 1024;
/// 아래 위치 표의 「없음」.
const NO_POS: u16 = u16::MAX;

#[cfg(test)]
thread_local! {
    /// 테스트 전용: [`meta_charset`]이 들여다본 위치·태그 수 — 일이 창 크기에 비례하는지 잠금.
    pub(crate) static META_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline]
fn meta_step() {
    #[cfg(test)]
    META_STEPS.with(|c| c.set(c.get() + 1));
}

/// `from`부터 처음 나오는 `<meta`(대소문자 무시).
fn next_meta(head: &[u8], from: usize) -> Option<usize> {
    let last = head.len().checked_sub(5)?;
    (from..=last).find(|&q| {
        meta_step();
        head[q..q + 5].eq_ignore_ascii_case(b"<meta")
    })
}

/// `charset` 값이 끝나는 글자.
fn ends_value(b: u8) -> bool {
    matches!(b, b'"' | b'\'' | b';' | b'>' | b'/') || b.is_ascii_whitespace()
}

/// 본문 앞 1024바이트의 `<meta ...>` 태그 안 `charset=` 값. UTF-16을 가리키면 UTF-8로 본다.
///
/// 태그마다 처음 `charset` 하나만 본다. 창 안에서 한 번 오른쪽부터 훑어 위치마다 「다음 `>`」·「다음 값
/// 끝」·「다음 공백 아닌 글자」·「다음 `charset`」을 적어 두고 태그는 그 표로 읽는다 — 끝나지 않은
/// `<meta`가 창을 채워도 일은 창 크기에 비례한다. 같은 `charset`을 가리키는 태그들은 끝(`>`)도 같아
/// 답이 같으므로, 한 번 못 읽은 `charset`은 다시 읽지 않는다.
fn meta_charset(body: &[u8]) -> Option<&'static Encoding> {
    let head = &body[..body.len().min(META_WINDOW)];
    let mut i = next_meta(head, 0)?;
    let n = head.len();
    let mut next_gt = [0u16; META_WINDOW + 1];
    let mut next_stop = [0u16; META_WINDOW + 1];
    let mut next_text = [0u16; META_WINDOW + 1];
    let mut next_cs = [0u16; META_WINDOW + 1];
    // n ≤ 1024라 u16에 든다.
    let at = |q: usize| q as u16;
    next_gt[n] = at(n);
    next_stop[n] = at(n);
    next_text[n] = at(n);
    next_cs[n] = NO_POS;
    for q in (i..n).rev() {
        meta_step();
        let b = head[q];
        next_gt[q] = if b == b'>' { at(q) } else { next_gt[q + 1] };
        next_stop[q] = if ends_value(b) {
            at(q)
        } else {
            next_stop[q + 1]
        };
        next_text[q] = if b.is_ascii_whitespace() {
            next_text[q + 1]
        } else {
            at(q)
        };
        next_cs[q] = if q + 7 <= n && head[q..q + 7].eq_ignore_ascii_case(b"charset") {
            at(q)
        } else {
            next_cs[q + 1]
        };
    }
    let mut tried = NO_POS;
    loop {
        meta_step();
        let end = usize::from(next_gt[i]);
        let c = next_cs[i];
        if c != NO_POS && c != tried && usize::from(c) + 7 <= end {
            tried = c;
            // `charset` 뒤: 공백 → `=` → 공백 → 따옴표 하나(있으면) → 값.
            let p = usize::from(next_text[usize::from(c) + 7]).min(end);
            if p < end && head[p] == b'=' {
                let mut v = usize::from(next_text[p + 1]).min(end);
                if v < end && matches!(head[v], b'"' | b'\'') {
                    v += 1;
                }
                let stop = usize::from(next_stop[v]).min(end);
                if let Some(enc) = Encoding::for_label_no_replacement(&head[v..stop]) {
                    return Some(if enc == UTF_16LE || enc == UTF_16BE {
                        UTF_8
                    } else {
                        enc
                    });
                }
            }
        }
        i = next_meta(head, i + 5)?;
    }
}

#[cfg(test)]
fn find_ci(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len())
        .find(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

/// 옛 [`meta_charset`](태그마다 `>`·`charset`을 다시 찾던 것) — 같은 답 확인용.
#[cfg(test)]
fn meta_charset_reference(body: &[u8]) -> Option<&'static Encoding> {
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

#[cfg(test)]
thread_local! {
    /// 테스트 전용: 이 스레드에서 실제로 본문을 푼 횟수([`Choice::decode`] — 손실 UTF-8·다른 인코딩
    /// 사본을 만드는 자리). 「경로 줄만 있으면 풀지 않는다」(A3 부하 경로 비용) 잠금.
    pub(crate) static BODY_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// 테스트 전용: 고르는 길에서 본문 전체를 UTF-8로 확인한 횟수.
    pub(crate) static UTF8_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 인코딩을 고른다. 고르는 길에 본문 전체를 올바른 UTF-8로 확인했다면 그 글자도 돌려준다(그때 고른
/// 것은 늘 UTF-8).
///
/// 「본문 전체가 올바른 UTF-8」은 다른 후보(헤더 `charset` 또는 `<meta>`)가 UTF-8이 아닐 때만 답을
/// 바꾼다 — 후보가 없거나 UTF-8이면 어느 쪽이든 UTF-8이므로 확인하지 않는다.
pub fn choose_checked<'b>(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &'b [u8],
) -> (Choice, Option<&'b str>) {
    match explicit {
        Some(ResponseCharset::Utf8) => return (Choice::UTF8, None),
        Some(ResponseCharset::EucKr) => {
            return (
                Choice {
                    encoding: EUC_KR,
                    bom_len: 0,
                },
                None,
            );
        }
        None => {}
    }
    if body.starts_with(&[0xFF, 0xFE]) {
        return (
            Choice {
                encoding: UTF_16LE,
                bom_len: 2,
            },
            None,
        );
    }
    if body.starts_with(&[0xFE, 0xFF]) {
        return (
            Choice {
                encoding: UTF_16BE,
                bom_len: 2,
            },
            None,
        );
    }
    let ct = header_value(headers, "content-type");
    let candidate = match ct
        .and_then(content_type_charset)
        .and_then(|l| Encoding::for_label_no_replacement(l.as_bytes()))
    {
        Some(enc) => Some(enc),
        None if !ct.is_some_and(is_json_content_type) => meta_charset(body),
        None => None,
    };
    match candidate {
        Some(enc) if enc != UTF_8 => {
            #[cfg(test)]
            UTF8_CHECKS.with(|c| c.set(c.get() + 1));
            match std::str::from_utf8(body) {
                Ok(s) => (Choice::UTF8, Some(s)),
                Err(_) => (
                    Choice {
                        encoding: enc,
                        bom_len: 0,
                    },
                    None,
                ),
            }
        }
        _ => (Choice::UTF8, None),
    }
}

/// 인코딩만 고른다.
pub fn choose(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &[u8],
) -> Choice {
    choose_checked(explicit, headers, body).0
}

/// [`choose_checked`]의 결과로 본문 전체를 푼다. 확인한 UTF-8 글자가 있으면 그대로 빌린다.
pub fn text_of<'b>(choice: Choice, checked: Option<&'b str>, body: &'b [u8]) -> Cow<'b, str> {
    match checked {
        Some(s) => Cow::Borrowed(s),
        None => choice.decode(body),
    }
}

/// 판정용 전체 풀기 = 고르기 + 풀기. 올바른 UTF-8이면 빌린다.
pub fn decode_body<'b>(
    explicit: Option<ResponseCharset>,
    headers: &[(String, String)],
    body: &'b [u8],
) -> (Cow<'b, str>, Choice) {
    let (choice, checked) = choose_checked(explicit, headers, body);
    (text_of(choice, checked, body), choice)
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
            (None, hdr("Application/JSON"), meta1.clone(), "UTF-8"),
            (
                None,
                hdr(" application/Problem+Json ; x=1"),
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

    /// 옛 `is_json_content_type`(소문자 사본을 만들던 것) — 같은 답 확인용.
    fn is_json_content_type_reference(ct: &str) -> bool {
        let essence = ct
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        essence.ends_with("/json") || essence.ends_with("+json")
    }

    #[test]
    fn json_content_type_ignores_case_like_before() {
        for ct in [
            "application/json",
            "Application/JSON",
            "application/Problem+Json; charset=utf-8",
            "  TEXT/JSON ; x=1",
            "text/html",
            "json",
            "/json",
            "+JSON",
            "application/jsonx",
            "application/x-json\u{a0}",
            "응답/JSON",
            "",
        ] {
            assert_eq!(
                is_json_content_type(ct),
                is_json_content_type_reference(ct),
                "{ct:?}"
            );
        }
    }

    /// 무작위 글 조각 — `<meta` 꼴 태그를 쪼개고 섞는 토큰 + 아무 바이트 + 여러 바이트 UTF-8.
    fn meta_corpus_case(rng: &mut rand::rngs::StdRng) -> Vec<u8> {
        use rand::Rng;
        const TOKENS: &[&[u8]] = &[
            b"<meta",
            b"<META",
            b"<Meta ",
            b"<meta charset=",
            b" charset=\"",
            b"charset=",
            b"charset",
            b"CharSet",
            b"CHARSET",
            b"=",
            b"\"",
            b"'",
            b" ",
            b"\t",
            b"\n",
            b">",
            b"/",
            b";",
            b"euc-kr",
            b"EUC-KR",
            b"utf-16le",
            b"utf-16",
            b"utf-8",
            b"windows-1252",
            b"bogus",
            b"x",
            b"<",
            b"content=\"text/html; ",
            "가".as_bytes(),
            "é".as_bytes(),
        ];
        let mut out = Vec::new();
        // 창 경계(1024) 앞뒤에 태그가 걸리도록 앞을 채우기도 한다.
        if rng.gen_bool(0.3) {
            out.resize(rng.gen_range(980..1030), b' ');
        }
        let target = match rng.gen_range(0..4) {
            0 => rng.gen_range(0..64),
            1 => rng.gen_range(0..400),
            2 => rng.gen_range(1000..1060),
            _ => rng.gen_range(0..1400),
        } + out.len();
        while out.len() < target {
            if rng.gen_bool(0.1) {
                out.push(rng.r#gen::<u8>());
            } else {
                out.extend_from_slice(TOKENS[rng.gen_range(0..TOKENS.len())]);
            }
        }
        out
    }

    #[test]
    fn meta_charset_matches_reference() {
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(0xA3_5EED);
        let mut found = 0usize;
        for case in 0..20_000 {
            let body = meta_corpus_case(&mut rng);
            let want = meta_charset_reference(&body);
            assert_eq!(
                meta_charset(&body).map(Encoding::name),
                want.map(Encoding::name),
                "case {case}: {:?}",
                String::from_utf8_lossy(&body)
            );
            found += usize::from(want.is_some());
        }
        // 무작위 글이 「찾음」 갈래도 넉넉히 밟는지.
        assert!(found > 2_000, "found {found}");
        // 손으로 고른 경계.
        for body in [
            &b"<meta charset=bogus <meta charset=euc-kr"[..],
            b"<meta<meta<meta charset=euc-kr",
            b"<meta charset=x<metacharset=euc-kr",
            b"<meta charset=\"euc-kr",
            b"<meta charset = 'euc-kr'>",
            b"<meta charset=>",
            b"<meta charset",
            b"<meta",
            b"<met",
            b"",
        ] {
            assert_eq!(
                meta_charset(body).map(Encoding::name),
                meta_charset_reference(body).map(Encoding::name),
                "{:?}",
                String::from_utf8_lossy(body)
            );
        }
        let mut edge = vec![b' '; 1024 - 22];
        edge.extend_from_slice(b"<meta charset=euc-kr>");
        assert_eq!(edge.len(), 1023);
        assert_eq!(meta_charset(&edge).map(Encoding::name), Some("EUC-KR"));
        edge.insert(0, b' ');
        edge.insert(0, b' ');
        // 창 끝에서 값이 `euc-k`로 잘린다 — 옛 함수와 같은 답(못 찾음).
        assert_eq!(
            meta_charset(&edge).map(Encoding::name),
            meta_charset_reference(&edge).map(Encoding::name)
        );
    }

    /// 끝나지 않은 `<meta`가 창을 채워도 일은 창 크기에 비례한다(고정 시간 상한 대신 걸음 수).
    #[test]
    fn meta_charset_work_is_linear_in_window() {
        let mut cases: Vec<Vec<u8>> = vec![
            b"<meta".repeat(205),
            b"<meta charset".repeat(80),
            b"<meta charset=x".repeat(70),
            b"<metacharset=x".repeat(74),
            b"<meta charset=\"".repeat(64),
        ];
        let mut tail = b"<meta".repeat(204);
        tail.extend_from_slice(b"charset=bogus");
        cases.push(tail);
        for body in &cases {
            META_STEPS.with(|c| c.set(0));
            let got = meta_charset(body);
            let steps = META_STEPS.with(|c| c.get());
            assert!(
                steps <= 4 * 1024,
                "steps {steps} for {:?}…",
                String::from_utf8_lossy(&body[..20])
            );
            assert_eq!(
                got.map(Encoding::name),
                meta_charset_reference(body).map(Encoding::name)
            );
        }
    }

    /// 옛 고르기(자동이면 늘 본문 전체 UTF-8 확인을 먼저 한 것) — 같은 답 확인용.
    mod reference {
        use super::super::*;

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
                && let Some(enc) = meta_charset_reference(body)
            {
                return Choice {
                    encoding: enc,
                    bom_len: 0,
                };
            }
            Choice::UTF8
        }

        pub(super) fn choose(
            explicit: Option<ResponseCharset>,
            headers: &[(String, String)],
            body: &[u8],
        ) -> Choice {
            let utf8_ok = explicit.is_none() && std::str::from_utf8(body).is_ok();
            pick(explicit, headers, body, utf8_ok)
        }

        pub(super) fn decode_body<'b>(
            explicit: Option<ResponseCharset>,
            headers: &[(String, String)],
            body: &'b [u8],
        ) -> (Cow<'b, str>, Choice) {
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
    }

    /// 고르기를 「다른 후보가 UTF-8이 아닐 때만 UTF-8 확인」으로 바꿔도 고른 인코딩·푼 글자가 옛 것과 같다.
    #[test]
    fn choose_and_decode_match_reference() {
        use rand::SeedableRng;
        let e = euc("오류가 있습니다");
        let cat = |a: &[u8], b: &[u8]| [a, b].concat();
        let mut bodies: Vec<Vec<u8>> = vec![
            vec![],
            "오류 ok".as_bytes().to_vec(),
            e.clone(),
            utf16le("오류"),
            vec![0xFE, 0xFF, 0x00, 0x41],
            cat(&[0xEF, 0xBB, 0xBF], "오류".as_bytes()),
            vec![0x80; 300],
            cat(b"<meta charset=\"euc-kr\">", &e),
            cat(b"<meta charset=\"euc-kr\">", "오류".as_bytes()),
            cat(b"<meta charset=\"utf-8\">", &e),
            cat(b"<meta charset=\"utf-16\">", &e),
            cat(b"<meta charset=\"windows-1252\">", &e),
            cat(&[b' '; 1100], &cat(b"<meta charset=\"euc-kr\">", &e)),
            r#"{"msg":"성공"}"#.as_bytes().to_vec(),
            euc(r#"{"msg":"성공"}"#),
        ];
        let mut rng = rand::rngs::StdRng::seed_from_u64(0xA3_F1);
        for _ in 0..400 {
            bodies.push(meta_corpus_case(&mut rng));
        }
        let headers: Vec<Vec<(String, String)>> = vec![
            vec![],
            hdr("text/html"),
            hdr("text/html; charset=euc-kr"),
            hdr("text/html; charset=utf-8"),
            hdr("text/html; charset=ISO-8859-1"),
            hdr("text/html; charset=foo"),
            hdr("text/html; charset=utf-16le"),
            hdr("text/html; charset=iso-2022-kr"),
            hdr("application/json"),
            hdr("Application/JSON"),
            hdr("application/problem+json; charset=euc-kr"),
            vec![
                ("content-type".into(), "text/html; charset=euc-kr".into()),
                (
                    "content-type".into(),
                    "text/html; charset=windows-1252".into(),
                ),
            ],
        ];
        let mut checked = 0usize;
        for b in &bodies {
            for h in &headers {
                for ex in [
                    None,
                    Some(ResponseCharset::Utf8),
                    Some(ResponseCharset::EucKr),
                ] {
                    let want = reference::choose(ex, h, b);
                    assert_eq!(choose(ex, h, b), want, "{ex:?} {h:?} {b:?}");
                    let (wt, wc) = reference::decode_body(ex, h, b);
                    let (gt, gc) = decode_body(ex, h, b);
                    assert_eq!(gc, wc);
                    assert_eq!(gt, wt);
                    let (cc, s) = choose_checked(ex, h, b);
                    assert_eq!(cc, want);
                    if let Some(s) = s {
                        assert!(cc.is_utf8());
                        assert_eq!(Some(s), std::str::from_utf8(b).ok());
                        checked += 1;
                    }
                }
            }
        }
        // 「다른 후보가 있어 UTF-8 확인을 한」 갈래를 밟았는지.
        assert!(checked > 100, "checked {checked}");
    }

    /// UTF-8 확인은 다른 후보(헤더 charset·`<meta>`)가 UTF-8이 아닐 때만 한다(A3 최종 리뷰 F1·N3).
    #[test]
    fn utf8_check_only_when_another_candidate_exists() {
        let ok = "오류 ok".as_bytes();
        let count = |ex: Option<ResponseCharset>, h: &[(String, String)], b: &[u8]| {
            UTF8_CHECKS.with(|c| c.set(0));
            let _ = choose(ex, h, b);
            UTF8_CHECKS.with(|c| c.get())
        };
        assert_eq!(count(None, &[], ok), 0);
        assert_eq!(count(None, &hdr("text/html; charset=utf-8"), ok), 0);
        assert_eq!(count(None, &hdr("application/json"), ok), 0);
        assert_eq!(count(None, &hdr("text/html; charset=foo"), ok), 0);
        assert_eq!(count(Some(ResponseCharset::Utf8), &[], ok), 0);
        assert_eq!(count(None, &hdr("text/html; charset=euc-kr"), ok), 1);
        let meta = [&b"<meta charset=euc-kr>"[..], ok].concat();
        assert_eq!(count(None, &[], &meta), 1);
        assert_eq!(count(None, &hdr("application/json"), &meta), 0);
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
