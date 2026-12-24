//! 남에게 주는 파일에 적는 요청 주소. 비밀 값이 들 수 있는 호스트·자격증명·쿼리·기본값을 뺀다.
//!
//! `display_path`는 인쇄 보고서의 `ui/src/print/redact.ts` `displayPath`와 같은 답을 낸다. 두 구현의
//! 테스트가 `testdata/display_path_cases.json`을 함께 읽는다.

/// 닫힌 자리표시자를 가리는 글자와, 닫히지 않은 자리표시자부터 끝까지를 가리는 글자.
const TOKEN: char = '\u{E000}';
const OPEN: char = '\u{E001}';

/// 실행 설정에 저장된 「GET 주소」를 「GET /경로?…」로. 저장된 글자가 비면 `None`.
pub(crate) fn stored_request_line(stored: &str) -> Option<String> {
    if stored.is_empty() {
        return None;
    }
    let is_method = |m: &str| !m.is_empty() && m.bytes().all(|b| b.is_ascii_uppercase());
    let path = |address: &str| strip_defaults(&display_path(address));
    Some(match stored.split_once(' ') {
        Some((method, address)) if is_method(method) => format!("{method} {}", path(address)),
        _ => path(stored),
    })
}

/// `${이름:-기본값}` → `${이름}`. 엔진처럼 첫 `}`에서 닫힌다. 닫히지 않았으면(`display_path`가 기본값
/// 속 `?`·`#`에서 자른 경우도) 기본값이 어디까지인지 모르므로 끝까지 뺀다.
fn strip_defaults(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let token = &rest[at..];
        let end = token.find('}').map_or(token.len(), |e| e + 1);
        match token[..end].split_once(":-") {
            Some((name, _)) => {
                out.push_str(name);
                out.push('}');
            }
            None => out.push_str(&token[..end]),
        }
        rest = &token[end..];
    }
    out.push_str(rest);
    out
}

/// 풀지 않은 원형 경로. 쿼리는 `?…`, 프래그먼트는 버린다. 권한부가 모호하면 `/`.
fn display_path(url: &str) -> String {
    let url: Vec<char> = url.chars().collect();
    let path = if url.starts_with(&['/']) && !url.starts_with(&['/', '/']) {
        &url[..]
    } else {
        let rest = authority_rest(&url).unwrap_or(&url);
        match authority_end(rest) {
            Some(end) => &rest[end..],
            None => return "/".to_string(),
        }
    };
    if !path.starts_with(&['/']) {
        return "/".to_string();
    }
    let before = |s: &[char], c: char| s.iter().position(|&x| x == c).unwrap_or(s.len());
    let path = &path[..before(path, '#')];
    let query = before(path, '?');
    let mut out: String = path[..query].iter().collect();
    if query < path.len() {
        out.push_str("?…");
    }
    out
}

/// 권한부가 시작하는 자리부터: 스킴 뒤 / `//` 뒤 / 자리표시자로 시작하면 전체.
fn authority_rest(url: &[char]) -> Option<&[char]> {
    let in_scheme = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-');
    let scheme = url.iter().take_while(|c| in_scheme(c)).count();
    if url.first().is_some_and(char::is_ascii_alphabetic)
        && url[scheme..].starts_with(&[':', '/', '/'])
    {
        return Some(&url[scheme + 3..]);
    }
    if url.starts_with(&['/', '/']) {
        return Some(&url[2..]);
    }
    (url.starts_with(&['$', '{']) || url.starts_with(&['{', '{'])).then_some(url)
}

/// 권한부의 끝 — 자리표시자 밖 첫 `/`·`?`·`#`. 호스트가 호스트처럼 보이지 않는데 뒤에 `@`가 또 있으면
/// 자격증명에 그 글자들이 날로 든 것일 수 있어 `None`, 닫히지 않은 자리표시자가 걸려도 `None`.
fn authority_end(rest: &[char]) -> Option<usize> {
    let masked = mask_placeholders(rest);
    let end = masked
        .iter()
        .position(|c| matches!(*c, '/' | '?' | '#' | OPEN))
        .unwrap_or(rest.len());
    if masked.get(end) == Some(&OPEN) {
        return None;
    }
    let host = masked[..end].rsplit(|&c| c == '@').next().unwrap_or(&[]);
    (looks_like_host(host) || !rest[end..].contains(&'@')).then_some(end)
}

/// 자리표시자 `${…}`(첫 `}`까지)·`{{…}}`(첫 `}}`까지)를 같은 길이의 글자로 가린다. 기본값 속
/// `/`·`@`가 구분 글자로 보이지 않는다.
fn mask_placeholders(s: &[char]) -> Vec<char> {
    let mut out = s.to_vec();
    let mut i = 0;
    while i < s.len() {
        let close: &[char] = if s[i..].starts_with(&['$', '{']) {
            &['}']
        } else if s[i..].starts_with(&['{', '{']) {
            &['}', '}']
        } else {
            i += 1;
            continue;
        };
        let inner = i + 2;
        let Some(at) = s[inner..].windows(close.len()).position(|w| w == close) else {
            out[i..].fill(OPEN);
            break;
        };
        let end = inner + at + close.len();
        out[i..end].fill(TOKEN);
        i = end;
    }
    out
}

/// 가린 호스트 후보가 호스트처럼 보이나: 자리표시자만 / IPv6 `[…]` / `localhost` / `.`이 든 이름.
/// 끝에 숫자나 자리표시자인 포트가 붙을 수 있다.
fn looks_like_host(masked: &[char]) -> bool {
    let is_port = |p: &[char]| {
        !p.is_empty() && (p.iter().all(char::is_ascii_digit) || p.iter().all(|&c| c == TOKEN))
    };
    let host = match masked.iter().rposition(|&c| c == ':') {
        Some(at) if is_port(&masked[at + 1..]) => &masked[..at],
        _ => masked,
    };
    if host.is_empty() {
        return false;
    }
    if host.iter().all(|&c| c == TOKEN) {
        return true;
    }
    if let ['[', inside @ .., ']'] = host
        && !inside.is_empty()
        && inside
            .iter()
            .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
    {
        return true;
    }
    if host
        .iter()
        .any(|&c| matches!(c, ':' | '@' | OPEN) || is_js_space(c))
    {
        return false;
    }
    host.contains(&'.')
        || host
            .iter()
            .collect::<String>()
            .eq_ignore_ascii_case("localhost")
}

/// 자바스크립트 정규식의 `\s`. 유니코드 공백에서 U+0085가 빠지고 U+FEFF가 더 든다.
fn is_js_space(c: char) -> bool {
    c == '\u{FEFF}' || (c.is_whitespace() && c != '\u{0085}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_path_matches_the_print_report() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/display_path_cases.json"
        )))
        .unwrap();
        assert!(!cases.is_empty());
        for case in &cases {
            let url = case["url"].as_str().unwrap();
            assert_eq!(display_path(url), case["path"].as_str().unwrap(), "{url:?}");
        }
    }

    #[test]
    fn defaults_are_left_out_of_the_path() {
        for (address, want) in [
            ("https://h.example/a/${T:-SECRET}/b", "/a/${T}/b"),
            ("/a/${T:-SEC/RE@T}/${N}/{{id}}", "/a/${T}/${N}/{{id}}"),
            ("/${A:-SECRET}${B:-SECRET}", "/${A}${B}"),
            ("/a/${T:-}/b", "/a/${T}/b"),
            // 기본값 속 `?`·`#`에서 잘려 닫는 `}`가 없는 것과, 처음부터 없는 것.
            ("/a/${T:-SECRET?SECRET}/b", "/a/${T}"),
            ("/a/${T:-SECRET#SECRET}/b", "/a/${T}"),
            ("/a/${T:-SECRET", "/a/${T}"),
            ("/a/${T", "/a/${T"),
            ("/a:-b/{{x}}", "/a:-b/{{x}}"),
        ] {
            assert_eq!(strip_defaults(&display_path(address)), want, "{address}");
        }
    }

    #[test]
    fn stored_line_keeps_the_method() {
        for (stored, want) in [
            ("GET https://u:SECRET@h/a?t=SECRET", Some("GET /a?…")),
            ("DELETE ${BASE}/주문/{{id}}", Some("DELETE /주문/{{id}}")),
            ("GET ", Some("GET /")),
            // 방식이 없으면 모두 주소로 본다.
            ("https://u:SECRET@h/a", Some("/a")),
            ("https://u:SEC RET@h/a", Some("/a")),
            ("get https://u:SECRET@h/a", Some("/")),
            ("", None),
        ] {
            assert_eq!(stored_request_line(stored).as_deref(), want, "{stored:?}");
        }
    }
}
