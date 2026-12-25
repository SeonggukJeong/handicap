//! 비교 원시 함수 — 부하 run의 본문 검사 줄과 운영 모니터 칸 조건이 같이 쓴다 (ADR-0071, spec R6).
//!
//! 규칙은 모니터의 옛 판정(`actual_value`·`op_passes`·`normalize_cmp`·`value_text`·`parse_finite`)을
//! 그대로 옮긴 것이다 — 대소문자 무시는 유니코드 `to_lowercase` 비교이고, 빠른 길은 결과가 같을 때만 쓴다.

use std::borrow::Cow;
use std::cell::OnceCell;

use serde_json::Value;
use serde_json_path::JsonPath;

use super::CheckOp;
use super::number::number_text;
use crate::extract::stringify;
use crate::json_unwrap::{parse_body_json, unwrap_json_str, unwrap_nested};

/// 비교 옵션: 대소문자 무시(`to_lowercase`)·앞뒤 공백 무시(`str::trim`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CmpOpts {
    pub ignore_case: bool,
    pub trim: bool,
}

/// 받은 값: 비교 글자, JSON 숫자면 그 수, 빈 배열·빈 객체(`[]`·`{}`·`"[]"`·`"{}"`)인가.
#[derive(Clone, Debug, PartialEq)]
pub struct Got<'a> {
    pub text: Cow<'a, str>,
    pub num: Option<f64>,
    pub empty_container: bool,
}

/// 본문 JSON에서 찾은 값 하나를 받은 값으로. 숫자 글자는 [`number_text`], 그 밖은 `stringify`
/// (`null` = 빈 글자).
pub fn got_from_json(v: &Value) -> Got<'static> {
    let (text, num) = match v {
        Value::Number(n) => (number_text(n), n.as_f64()),
        other => (stringify(other), None),
    };
    Got {
        text: Cow::Owned(text),
        num,
        empty_container: match v {
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
            // `"[]"`·`"{}"`처럼 글자로 감싼 빈 배열·객체도 비어 있음.
            Value::String(s) => str_is_empty_container(s),
            _ => false,
        },
    }
}

/// [`got_from_json`]의 빌려 읽는 판(부하·trace 경로의 비교 줄): 글자 값·`null`·불은 복사하지 않는다.
/// 숫자·배열·객체만 글자를 만든다. `text`·`num`은 [`got_from_json`]과 같다(테스트
/// `borrowed_got_matches_owned`). 글자 값의 `empty_container`는 늘 거짓이다 — 이 경로는 비어 있음을
/// [`json_is_empty`]로만 판정하므로(`empty`/`not_empty` 경로 줄은 `Got`을 만들지 않는다), 감싼 JSON
/// 글자를 요청마다 복사·파싱하지 않는다(spec R6).
pub fn got_from_json_ref(v: &Value) -> Got<'_> {
    match v {
        Value::Number(_) | Value::Array(_) | Value::Object(_) => got_from_json(v),
        Value::String(s) => Got {
            text: Cow::Borrowed(s),
            num: None,
            empty_container: false,
        },
        Value::Null => Got {
            text: Cow::Borrowed(""),
            num: None,
            empty_container: false,
        },
        Value::Bool(b) => Got {
            text: Cow::Borrowed(if *b { "true" } else { "false" }),
            num: None,
            empty_container: false,
        },
    }
}

/// `empty`/`not_empty`가 보는 「비어 있음」(`text.is_empty() || empty_container`)을 글자를 만들지 않고.
pub fn json_is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(_) | Value::Number(_) => false,
        Value::String(s) => s.is_empty() || str_is_empty_container(s),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

/// `"[]"`·`"{}"`처럼 글자로 감싼 빈 배열·객체인가.
fn str_is_empty_container(s: &str) -> bool {
    unwrap_json_str(s).is_some_and(|u| {
        u.as_array().is_some_and(Vec::is_empty)
            || u.as_object().is_some_and(serde_json::Map::is_empty)
    })
}

/// `s.trim().parse::<f64>()`, 유한한 수만.
pub fn parse_finite(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// 옵션대로 정규화한 글자 — `trim`이면 앞뒤 공백을 떼고, `ignore_case`면 `to_lowercase`.
pub fn normalize(s: &str, opts: CmpOpts) -> Cow<'_, str> {
    let s = if opts.trim { s.trim() } else { s };
    if opts.ignore_case {
        Cow::Owned(s.to_lowercase())
    } else {
        Cow::Borrowed(s)
    }
}

/// 같음 판정. 받은 값이 JSON 숫자이고 기대값이 유한한 숫자로 읽히면 수로, 아니면 정규화한 글자로.
/// `expected_norm`은 `normalize(expected_raw, opts)`, `expected_num`은 `parse_finite(expected_raw)`.
pub fn eq_passes(
    got: &Got,
    expected_raw: &str,
    expected_norm: &str,
    expected_num: Option<f64>,
    opts: CmpOpts,
) -> bool {
    if let Some(n) = got.num
        && let Some(v) = expected_num
    {
        return n == v;
    }
    if !opts.ignore_case && !opts.trim {
        return got.text == expected_raw;
    }
    normalize(&got.text, opts) == expected_norm
}

/// 포함 판정 = `normalize(hay).contains(needle_norm)`. `needle_norm`은 바늘을 같은 옵션으로 정규화한
/// 글자(`trim`은 받은 값에만 여기서 적용한다). 대소문자 무시는 결과가 같은 빠른 길 둘을 먼저 본다(R6):
/// ① 바늘이 대소문자 없는 글자뿐 → 그냥 포함 검사 ② 바늘이 ASCII이고 본문에 U+212A·U+0130이 없음 →
/// ASCII 대소문자 무시 검색. 전제는 전수 테스트(`caseless_chars_never_appear_as_lowercase_of_other`·
/// `only_kelvin_and_dotted_i_lower_into_ascii`)가 지킨다.
pub fn contains_passes(hay: &str, needle_raw: &str, needle_norm: &str, opts: CmpOpts) -> bool {
    debug_assert_eq!(
        normalize(needle_raw, opts),
        needle_norm,
        "바늘 정규화가 옵션과 다르다"
    );
    let hay = if opts.trim { hay.trim() } else { hay };
    if !opts.ignore_case {
        return hay.contains(needle_norm);
    }
    if needle_norm.chars().all(is_caseless) {
        return hay.contains(needle_norm);
    }
    if needle_norm.is_ascii() && !has_kelvin_or_dotted_i(hay) {
        return ascii_contains_ignore_case(hay.as_bytes(), needle_norm.as_bytes());
    }
    hay.to_lowercase().contains(needle_norm)
}

/// 본문에 U+212A(켈빈 K)·U+0130(İ)가 있는가. 올바른 UTF-8에서 바이트열 일치는 글자 일치와 같다 —
/// 둘의 UTF-8은 `E2 84 AA`·`C4 B0`이고 앞 바이트(`E2`·`C4`)로 건너뛴 뒤 뒤따르는 바이트만 본다.
fn has_kelvin_or_dotted_i(hay: &str) -> bool {
    let b = hay.as_bytes();
    let mut from = 0;
    while let Some(off) = memchr::memchr2(0xE2, 0xC4, &b[from..]) {
        let i = from + off;
        let hit = if b[i] == 0xE2 {
            b[i + 1..].starts_with(&[0x84, 0xAA])
        } else {
            b[i + 1..].starts_with(&[0xB0])
        };
        if hit {
            return true;
        }
        from = i + 1;
    }
    false
}

/// 대소문자 없는 글자 — 빠른 길 1의 바늘 조건. U+0307(윗점)은 `İ`의 소문자에 나오므로 뺀다.
fn is_caseless(c: char) -> bool {
    c != '\u{307}' && single(c.to_lowercase()) == Some(c) && single(c.to_uppercase()) == Some(c)
}

fn single(mut it: impl Iterator<Item = char>) -> Option<char> {
    let c = it.next()?;
    it.next().is_none().then_some(c)
}

/// `needle`(ASCII 소문자로 정규화된 바늘)이 `hay` 어딘가에 ASCII 대소문자 무시로 있는가 — 할당 없음.
/// 바늘이 ASCII라 맞는 창은 ASCII 바이트뿐이고, 그래서 글자 경계에서만 맞는다.
fn ascii_contains_ignore_case(hay: &[u8], needle: &[u8]) -> bool {
    let Some(&first) = needle.first() else {
        return true;
    };
    if hay.len() < needle.len() {
        return false;
    }
    // 맞는 창의 첫 바이트(대·소문자 둘)로만 건너뛰고, 후보에서만 창 전체를 비교한다.
    let (lo, hi) = (first.to_ascii_lowercase(), first.to_ascii_uppercase());
    let caseless_first = lo == hi;
    let search_end = hay.len() - needle.len() + 1; // 후보 시작 위치는 이 값 미만
    let mut i = 0;
    while i < search_end {
        let found = if caseless_first {
            memchr::memchr(lo, &hay[i..search_end])
        } else {
            memchr::memchr2(lo, hi, &hay[i..search_end])
        };
        let Some(off) = found else {
            return false;
        };
        let at = i + off;
        if hay[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            return true;
        }
        i = at + 1;
    }
    false
}

/// 크다/작다(`gt`·`gte`·`lt`·`lte`). 받은 글자가 유한한 숫자로 안 읽히면 거짓. 다른 op도 거짓.
pub fn order_passes(op: CheckOp, got_text: &str, expected: f64) -> bool {
    let Some(a) = parse_finite(got_text) else {
        return false;
    };
    match op {
        CheckOp::Gt => a > expected,
        CheckOp::Gte => a >= expected,
        CheckOp::Lt => a < expected,
        CheckOp::Lte => a <= expected,
        _ => false,
    }
}

/// 조건·검사가 읽는 본문 JSON. 경로는 얕은 값(바깥만 푼 본문)에서 먼저 찾고, 없을 때만 안쪽 필드의
/// 감싼 JSON까지 푼 사본에서 다시 찾는다. 사본은 처음 필요할 때 한 번 만들고, 풀 것이 없으면 만들지 않는다.
/// 얕은 값 = 날 파싱 결과의 뿌리가 감싼 JSON 글자로 풀리면 그 푼 값, 아니면 날 파싱 결과.
pub struct BodyJson<'a> {
    shallow: Cow<'a, Value>,
    nested: OnceCell<Option<Value>>,
}

impl<'a> BodyJson<'a> {
    /// 본문 글자를 읽어 소유한다(모니터). JSON이 아니면 `None`.
    pub fn parse(text: &str) -> Option<BodyJson<'static>> {
        parse_body_json(text).map(|v| BodyJson {
            shallow: Cow::Owned(v),
            nested: OnceCell::new(),
        })
    }

    /// 이미 읽은 얕은 값을 소유한다(실패 응답 칸 — executor가 옮겨 준 값, 복사 없음).
    pub fn owned(v: Value) -> BodyJson<'static> {
        BodyJson {
            shallow: Cow::Owned(v),
            nested: OnceCell::new(),
        }
    }

    /// 이미 읽은 얕은 값을 빌린다(부하 경로 — 복사 없음).
    pub fn borrowed(v: &'a Value) -> Self {
        BodyJson {
            shallow: Cow::Borrowed(v),
            nested: OnceCell::new(),
        }
    }

    /// 경로의 첫 값.
    pub fn find(&self, p: &JsonPath) -> Option<&Value> {
        if let Some(v) = p.query(&self.shallow).first() {
            return Some(v);
        }
        self.nested
            .get_or_init(|| unwrap_nested(&self.shallow))
            .as_ref()
            .and_then(|n| p.query(n).first())
    }

    /// 글자 경로의 첫 값(복사) — 경로를 읽을 수 없거나 허용 문법 밖이면 `None`. 모니터 호환.
    pub fn path_first(&self, path: &str) -> Option<Value> {
        let p = crate::extract_path::parse_allowed(path).ok()?;
        self.find(&p).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BOTH: CmpOpts = CmpOpts {
        ignore_case: true,
        trim: true,
    };
    const IC: CmpOpts = CmpOpts {
        ignore_case: true,
        trim: false,
    };
    const NONE: CmpOpts = CmpOpts {
        ignore_case: false,
        trim: false,
    };

    /// 모니터 `normalize_cmp`의 사본 — 빠른 길이 이 길과 같은 답인지 대조한다.
    fn slow_norm(s: &str, opts: CmpOpts) -> String {
        let s = if opts.trim { s.trim() } else { s };
        if opts.ignore_case {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    }

    #[test]
    fn normalize_matches_monitor_rule() {
        for s in ["", "  Ab ", "ÄÖ", "İ", "ΣΑΣ", "\u{212A}", " \t한글 "] {
            for opts in [
                NONE,
                IC,
                BOTH,
                CmpOpts {
                    ignore_case: false,
                    trim: true,
                },
            ] {
                assert_eq!(normalize(s, opts), slow_norm(s, opts), "{s:?} {opts:?}");
            }
        }
        assert!(matches!(
            normalize(
                " ab ",
                CmpOpts {
                    ignore_case: false,
                    trim: true
                }
            ),
            Cow::Borrowed("ab")
        ));
        assert!(matches!(normalize("Ab", NONE), Cow::Borrowed("Ab")));
    }

    #[test]
    fn parse_finite_rules() {
        assert_eq!(parse_finite(" 1.5 "), Some(1.5));
        assert_eq!(parse_finite("0001"), Some(1.0));
        assert_eq!(parse_finite("abc"), None);
        assert_eq!(parse_finite("inf"), None);
        assert_eq!(parse_finite("NaN"), None);
        assert_eq!(parse_finite("1e400"), None);
        assert_eq!(parse_finite(""), None);
    }

    #[test]
    fn got_from_json_rules() {
        let g = got_from_json(&json!(1.0));
        assert_eq!(
            (g.text.as_ref(), g.num, g.empty_container),
            ("1", Some(1.0), false)
        );
        let g = got_from_json(&json!(10));
        assert_eq!((g.text.as_ref(), g.num), ("10", Some(10.0)));
        let g = got_from_json(&json!(null));
        assert_eq!(
            (g.text.as_ref(), g.num, g.empty_container),
            ("", None, false)
        );
        let g = got_from_json(&json!("x"));
        assert_eq!(
            (g.text.as_ref(), g.num, g.empty_container),
            ("x", None, false)
        );
        let g = got_from_json(&json!(true));
        assert_eq!(g.text, "true");
        for v in [
            json!([]),
            json!({}),
            json!("[]"),
            json!("{}"),
            json!(" [ ] "),
        ] {
            assert!(got_from_json(&v).empty_container, "{v}");
        }
        for v in [
            json!([1]),
            json!({"a": 1}),
            json!("[1]"),
            json!("x"),
            json!(0),
        ] {
            assert!(!got_from_json(&v).empty_container, "{v}");
        }
        let g = got_from_json(&json!({"b": 1, "a": [2]}));
        assert_eq!(g.text, json!({"b": 1, "a": [2]}).to_string());
    }

    /// 부하 경로의 빌려 읽는 길(`got_from_json_ref`·`json_is_empty`)이 `got_from_json`과 같은 답.
    #[test]
    fn borrowed_got_matches_owned() {
        let values = [
            json!(1.0),
            json!(10),
            json!(-0.5),
            json!(1e300),
            json!(u64::MAX),
            json!(i64::MIN),
            json!(null),
            json!(""),
            json!("x"),
            json!(" 오류 "),
            json!("K\u{212A}İ"),
            json!(true),
            json!(false),
            json!([]),
            json!({}),
            json!("[]"),
            json!("{}"),
            json!(" [ ] "),
            json!("[1]"),
            json!("\"[]\""),
            json!([1]),
            json!([[]]),
            json!({"a": 1}),
            json!({"b": 1, "a": [2]}),
            json!([null]),
            json!({"": ""}),
        ];
        for v in &values {
            let owned = got_from_json(v);
            let borrowed = got_from_json_ref(v);
            assert_eq!(borrowed.text, owned.text, "{v}");
            assert_eq!(borrowed.num, owned.num, "{v}");
            assert_eq!(
                json_is_empty(v),
                owned.text.is_empty() || owned.empty_container,
                "{v}"
            );
        }
        // 글자·null·불은 빌린다(복사 없음).
        for v in [json!("x"), json!(null), json!(true), json!(false)] {
            assert!(
                matches!(got_from_json_ref(&v).text, Cow::Borrowed(_)),
                "{v}"
            );
        }
    }

    fn got(text: &str, num: Option<f64>) -> Got<'static> {
        Got {
            text: Cow::Owned(text.to_string()),
            num,
            empty_container: false,
        }
    }

    #[test]
    fn eq_rules() {
        // JSON 숫자 + 유한한 기대값 → 수 비교
        assert!(eq_passes(
            &got("1", Some(1.0)),
            "1.0",
            "1.0",
            Some(1.0),
            NONE
        ));
        // 글자 "0000"은 수가 아니다 → 글자 비교
        assert!(!eq_passes(&got("0000", None), "0", "0", Some(0.0), NONE));
        assert!(eq_passes(&got(" OK ", None), " ok", "ok", None, BOTH));
        assert!(!eq_passes(&got(" OK ", None), " ok", " ok", None, NONE));
        assert!(eq_passes(&got("Ab", None), "ab", "ab", None, IC));
    }

    #[test]
    fn order_rules() {
        assert!(order_passes(CheckOp::Gte, "5", 5.0));
        assert!(!order_passes(CheckOp::Gt, "5", 5.0));
        assert!(order_passes(CheckOp::Lt, " 4 ", 5.0));
        assert!(order_passes(CheckOp::Lte, "5", 5.0));
        assert!(!order_passes(CheckOp::Gt, "abc", 1.0));
        assert!(!order_passes(CheckOp::Gt, "inf", 1.0));
        assert!(!order_passes(CheckOp::Eq, "5", 5.0));
    }

    #[test]
    fn contains_without_ignore_case() {
        assert!(contains_passes(" abc ", "abc", "abc", NONE));
        assert!(!contains_passes("ABC", "abc", "abc", NONE));
        // trim: 받은 값은 여기서 떼고, 바늘은 `needle_norm`에 이미 반영돼 있다
        let trim = CmpOpts {
            ignore_case: false,
            trim: true,
        };
        assert!(contains_passes("  a b  ", " a b ", "a b", trim));
        assert!(!contains_passes(" a", " a ", " a ", NONE));
        // 빈 바늘
        assert!(contains_passes("", "", "", NONE));
        assert!(contains_passes("", "", "", IC));
        assert!(ascii_contains_ignore_case(b"", b""));
        assert!(!ascii_contains_ignore_case(b"ab", b"abc"));
        assert!(ascii_contains_ignore_case("가XyZ".as_bytes(), b"xyz"));
    }

    /// 옛 구현(글자 하나씩 도는 바이트 루프) — 새 구현과 같은 답인지 대조하는 기준.
    fn old_ascii_contains_ignore_case(hay: &[u8], needle: &[u8]) -> bool {
        let Some(&first) = needle.first() else {
            return true;
        };
        if hay.len() < needle.len() {
            return false;
        }
        let last_start = hay.len() - needle.len();
        let mut i = 0;
        while i <= last_start {
            if hay[i].eq_ignore_ascii_case(&first)
                && hay[i..i + needle.len()].eq_ignore_ascii_case(needle)
            {
                return true;
            }
            i += 1;
        }
        false
    }

    /// 새 ASCII 대소문자 무시 검색·켈빈/İ 검사가 옛 구현과 모든 입력에서 같은 답.
    #[test]
    fn ascii_search_and_special_scan_match_old() {
        let pieces = [
            "a",
            "A",
            "k",
            "K",
            "\u{212A}",
            "\u{130}",
            "i",
            "I",
            "한",
            "글",
            "0",
            "9",
            "-",
            " ",
            "é",
            "Status OK",
            "status ok",
            "STATUS",
            "ok",
            "OK",
            "\u{307}",
            "😀",
            "ab",
            "aB",
            "Ab",
        ];
        let needles = [
            "",
            "a",
            "k",
            "i",
            "0",
            "-",
            " ",
            "ab",
            "abab",
            "status ok",
            "ok",
            "status",
            "k-",
            "0a",
            "-a",
            "9",
            "tus o",
            "aa",
            "aaa",
            "ka",
            "ik",
        ];
        let mut hays: Vec<String> = vec![String::new()];
        for a in pieces {
            for b in pieces {
                hays.push(format!("{a}{b}"));
                for c in pieces {
                    hays.push(format!("{a}{b}{c}"));
                }
            }
        }
        // 긴 본문: 끝·시작·중간·근접 실패
        let filler = "한글 본문 가나다 ".repeat(50);
        for n in ["status ok", "k-", "ab"] {
            let up = n.to_uppercase();
            hays.push(format!("{filler}{n}"));
            hays.push(format!("{filler}{up}"));
            hays.push(format!("{n}{filler}"));
            hays.push(format!("{filler}{n}{filler}"));
            hays.push(format!("{filler}{}", &n[..n.len() - 1]));
            hays.push(format!("{filler}{}x", &n[..n.len() - 1]));
            hays.push(format!("{filler}\u{212A}{n}"));
        }
        hays.push("aaaaaaaaab".repeat(20));
        let mut checked = 0usize;
        for hay in &hays {
            assert_eq!(
                has_kelvin_or_dotted_i(hay),
                hay.contains(['\u{212A}', '\u{130}']),
                "special {hay:?}"
            );
            for needle in needles {
                assert_eq!(
                    ascii_contains_ignore_case(hay.as_bytes(), needle.as_bytes()),
                    old_ascii_contains_ignore_case(hay.as_bytes(), needle.as_bytes()),
                    "hay={hay:?} needle={needle:?}"
                );
                for opts in [IC, BOTH] {
                    let norm = slow_norm(needle, opts);
                    assert_eq!(
                        contains_passes(hay, needle, &norm, opts),
                        slow_norm(hay, opts).contains(norm.as_str()),
                        "hay={hay:?} needle={needle:?} opts={opts:?}"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 100_000, "{checked}");
    }

    /// 켈빈·İ 검사의 거짓 양성 방향 — 앞 바이트(E2·C4)만 같은 가까운 글자에서도 `contains`와 같은 답.
    #[test]
    fn special_scan_near_misses_match_contains() {
        let near = ["\u{2126}", "\u{212B}", "\u{2026}", "\u{100}", "\u{131}"];
        let real = ["\u{212A}", "\u{130}"];
        let mut cases: Vec<String> = Vec::new();
        for a in near {
            cases.push(a.to_string());
            cases.push(format!("가{a}나"));
            for r in real {
                cases.push(format!("{a}{r}"));
                cases.push(format!("{r}{a}"));
                cases.push(format!("x{a}y{r}z"));
            }
            for b in near {
                cases.push(format!("{a}{b}"));
            }
        }
        for r in real {
            cases.push(r.to_string());
        }
        for c in &cases {
            assert_eq!(
                has_kelvin_or_dotted_i(c),
                c.contains(['\u{212A}', '\u{130}']),
                "{c:?}"
            );
        }
        assert!(!has_kelvin_or_dotted_i("\u{2026}"));
        assert!(!has_kelvin_or_dotted_i("\u{131}"));
    }

    /// 수동 측정(`--ignored --nocapture`): 한글 135,149바이트(끝에 바늘)·ASCII 96,000바이트(바늘 없음).
    #[test]
    #[ignore]
    fn perf_ascii_ignore_case() {
        use std::hint::black_box;
        use std::time::Instant;
        let mut korean = "가나다라 본문 응답 ".repeat(5_000);
        while korean.len() < 135_149 - 9 {
            korean.push('x');
        }
        korean.push_str("Status OK");
        let ascii = "abcdefghij klmnop ".repeat(6_000)[..96_000].to_string();
        for (name, hay) in [("korean135149", &korean), ("ascii96000", &ascii)] {
            let mut best = f64::MAX;
            for _ in 0..7 {
                let reps = 2_000;
                let t = Instant::now();
                for _ in 0..reps {
                    black_box(contains_passes(
                        black_box(hay),
                        "status ok",
                        "status ok",
                        IC,
                    ));
                }
                best = best.min(t.elapsed().as_secs_f64() * 1e6 / reps as f64);
            }
            println!("{name} len={} best_us_per_call={best:.2}", hay.len());
        }
    }

    /// 빠른 길 셋이 `to_lowercase` 길(모니터 규칙)과 모든 조합에서 같은 답인지.
    #[test]
    fn fast_paths_match_lowercase_path() {
        let pieces = [
            "", "a", "A", "k", "K", "\u{212A}", "i", "I", "İ", "i\u{307}", "\u{307}", "ß", "SS",
            "ss", "ẞ", "Σ", "σ", "ς", "ΣΑΣ", "한", "한글", "0", "123", "-", " ", "\t", "é", "É",
            "Ǆ", "ǅ", "ǆ", "ﬀ", "ﬃ", "Ω", "\u{2126}", "å", "\u{212B}",
        ];
        let mut texts: Vec<String> = Vec::new();
        for a in pieces {
            for b in pieces {
                texts.push(format!("{a}{b}"));
            }
        }
        texts.push("xx Error 42 yy".into());
        texts.push(" Kelvin \u{212A} k ".into());
        texts.push("İSTANBUL istanbul".into());
        texts.push("ΣΟΦΟΣ σοφος".into());
        texts.push("HeLLo 한글 WoRLD".into());
        let mut checked = 0usize;
        for hay in &texts {
            for needle in &texts {
                for opts in [IC, BOTH] {
                    let norm = slow_norm(needle, opts);
                    let want = slow_norm(hay, opts).contains(norm.as_str());
                    assert_eq!(
                        contains_passes(hay, needle, &norm, opts),
                        want,
                        "hay={hay:?} needle={needle:?} opts={opts:?}"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 1_000_000, "{checked}");
    }

    /// 대소문자 없는 글자(`to_lowercase`·`to_uppercase`가 자기 자신, U+0307 아님)는 다른 글자의
    /// 소문자에 나오지 않는다 — 빠른 길 1(그냥 포함 검사)의 전제(R6).
    ///
    /// 모든 `char`(1,112,064개)를 돈다 — debug에서도 1초 안(2026-12-18 이 Mac 0.13초, 아래 테스트와 함께).
    #[test]
    fn caseless_chars_never_appear_as_lowercase_of_other() {
        let mut n = 0u32;
        for d in char::MIN..=char::MAX {
            for c in d.to_lowercase() {
                if is_caseless(c) {
                    assert_eq!(c, d, "{:?}의 소문자에 대소문자 없는 {:?}", d, c);
                }
            }
            n += 1;
        }
        assert_eq!(n, 0x10FFFF + 1 - 0x800);
    }

    /// 소문자로 바꿔 ASCII가 섞이는 ASCII 밖 글자는 U+212A(켈빈 K)·U+0130(İ)뿐 — 빠른 길 2의 전제(R6).
    ///
    /// 모든 `char`를 돈다 — debug에서도 1초 안.
    #[test]
    fn only_kelvin_and_dotted_i_lower_into_ascii() {
        let mut found: Vec<char> = Vec::new();
        for d in char::MIN..=char::MAX {
            if !d.is_ascii() && d.to_lowercase().any(|c| c.is_ascii()) {
                found.push(d);
            }
        }
        assert_eq!(found, vec!['\u{130}', '\u{212A}']);
    }

    #[test]
    fn body_json_shallow_first_then_nested() {
        let j = BodyJson::parse(r#"{"d":1,"w":"{\"d\":2,\"e\":3}"}"#).unwrap();
        assert_eq!(j.path_first("$.d"), Some(json!(1)));
        assert_eq!(j.path_first("$.w.e"), Some(json!(3)));
        assert_eq!(j.path_first("$.w.d"), Some(json!(2)));
        assert_eq!(j.path_first("$.zz"), None);
        assert_eq!(j.path_first("$["), None);
        // 뿌리가 감싼 JSON 글자면 푼 값이 얕은 값
        let j = BodyJson::parse(r#""{\"code\":\"0000\"}""#).unwrap();
        assert_eq!(j.path_first("$.code"), Some(json!("0000")));
        assert!(BodyJson::parse("<html>").is_none());
        let v = json!({"a": "{\"b\":1}"});
        let j = BodyJson::borrowed(&v);
        let p = JsonPath::parse("$.a.b").unwrap();
        assert_eq!(j.find(&p), Some(&json!(1)));
        let p = JsonPath::parse("$.a").unwrap();
        assert_eq!(j.find(&p), Some(&json!("{\"b\":1}")));
    }

    #[test]
    fn body_json_borrowed_does_not_copy_when_found() {
        let v = json!({"a": 1, "w": "{\"x\":1}"});
        let j = BodyJson::borrowed(&v);
        let p = JsonPath::parse("$.a").unwrap();
        assert_eq!(j.find(&p), Some(&json!(1)));
        assert!(
            j.nested.get().is_none(),
            "얕은 값에서 찾으면 사본을 만들지 않는다"
        );
    }
}
