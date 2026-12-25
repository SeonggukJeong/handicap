//! 추출 경로 조건의 `match()`·`search()`. `serde_json_path`는 배열 항목마다 정규식을 새로
//! 컴파일하므로, 같은 결과를 내면서 스레드마다 한 번만 준비하는 함수를 같은 이름으로 등록한다.
//! 라이브러리는 등록된 함수를 제 함수보다 먼저 찾는다.

use std::cell::RefCell;
use std::collections::HashMap;

use regex::{Regex, RegexBuilder};
use serde_json_path_macros::serde_json_path_core::spec::functions::{LogicalType, ValueType};

use crate::checks::limits::REGEX_SIZE_LIMIT;

/// 스레드 하나가 쥐는 준비된 정규식 수(`match`·`search` 합쳐). 차면 비운다.
const MAX_CACHED: usize = 32;

/// `whole` = `match`(글자 전체), 아니면 `search`(일부). 라이브러리가 만드는 정규식과 같은 글이다.
pub(crate) fn compile(whole: bool, pattern: &str) -> Result<Regex, regex::Error> {
    let text = if whole {
        format!("(?R)^({pattern})$")
    } else {
        format!("(?R)({pattern})")
    };
    RegexBuilder::new(&text)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
}

/// 준비된 정규식. 준비에 실패한 것은 `None`이고 「맞지 않음」이다.
#[derive(Default)]
struct Cache {
    whole: HashMap<String, Option<Regex>>,
    part: HashMap<String, Option<Regex>>,
}

impl Cache {
    fn is_match(&mut self, whole: bool, pattern: &str, text: &str) -> bool {
        let table = if whole { &self.whole } else { &self.part };
        if let Some(found) = table.get(pattern) {
            return found.as_ref().is_some_and(|r| r.is_match(text));
        }
        if self.whole.len() + self.part.len() >= MAX_CACHED {
            self.whole.clear();
            self.part.clear();
        }
        #[cfg(test)]
        COMPILES.set(COMPILES.get() + 1);
        let regex = compile(whole, pattern).ok();
        let hit = regex.as_ref().is_some_and(|r| r.is_match(text));
        let table = if whole {
            &mut self.whole
        } else {
            &mut self.part
        };
        table.insert(pattern.to_string(), regex);
        hit
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
    /// 이 스레드에서 우리 함수를 마지막으로 부른 쪽(`true` = `match`). [`called_during`]의 확인용.
    static CALLED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    pub(crate) static COMPILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn test(whole: bool, text: &ValueType<'_>, pattern: &ValueType<'_>) -> LogicalType {
    CALLED.set(Some(whole));
    let (Some(text), Some(pattern)) = (
        text.as_value().and_then(serde_json::Value::as_str),
        pattern.as_value().and_then(serde_json::Value::as_str),
    ) else {
        return LogicalType::False;
    };
    CACHE
        .with_borrow_mut(|c| c.is_match(whole, pattern, text))
        .into()
}

// 매크로가 만드는 코드가 `v`를 쓰므로 인자 이름으로 `v`를 쓰지 않는다.
#[serde_json_path_macros::function(name = "match")]
fn cached_match(text: ValueType, pattern: ValueType) -> LogicalType {
    test(true, &text, &pattern)
}

#[serde_json_path_macros::function(name = "search")]
fn cached_search(text: ValueType, pattern: ValueType) -> LogicalType {
    test(false, &text, &pattern)
}

/// `probe`가 우리 `match`(`whole`)나 `search`를 불렀는가. 등록이 빠지면 라이브러리의 함수가 조용히
/// 쓰인다(결과는 같고 느리다).
pub(crate) fn called_during(whole: bool, probe: impl FnOnce()) -> bool {
    CALLED.set(None);
    probe();
    CALLED.get() == Some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use serde_json_path::JsonPath;

    fn hits(path: &str, body: &serde_json::Value) -> usize {
        JsonPath::parse(path).unwrap().query(body).len()
    }

    /// 라이브러리의 함수가 하는 일(`functions/registry.rs`) 그대로: 항목마다 새로 컴파일한다.
    fn library(whole: bool, pattern: &str, text: &str) -> bool {
        let p = if whole {
            format!("(?R)^({pattern})$")
        } else {
            format!("(?R)({pattern})")
        };
        Regex::new(&p).is_ok_and(|r| r.is_match(text))
    }

    #[test]
    fn same_result_as_library() {
        const PARTS: [&str; 20] = [
            "a", "b", ".", "\\d", "\\w", "\\s", "가", "[a-c]", "[^가]", "(", "a|b", ")", "*", "+",
            "?", "{2}", "^", "$", "(?i)", "\\n",
        ];
        const TEXT: [&str; 10] = ["a", "b", "1", "가", " ", "\n", "\r", "é", "A", "z"];
        let mut state = 99u64;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let mut matched = 0;
        for _ in 0..1_000 {
            let pattern: String = (0..1 + next(6)).map(|_| PARTS[next(20)]).collect();
            let text: String = (0..next(6)).map(|_| TEXT[next(10)]).collect();
            let body = json!([text]);
            let quoted = pattern.replace('\\', "\\\\");
            for (name, whole) in [("match", true), ("search", false)] {
                let got = hits(&format!("$[?{name}(@,'{quoted}')]"), &body) == 1;
                let want = library(whole, &pattern, &text);
                assert_eq!(got, want, "{name} {pattern:?} {text:?}");
                matched += usize::from(want);
            }
        }
        assert!(matched > 30, "matched only {matched}");
    }

    #[test]
    fn non_text_is_no_match() {
        assert_eq!(hits("$[?search(@,'1')]", &json!([1, null, ["1"], "1"])), 1);
    }

    #[test]
    fn one_compile_for_a_whole_array() {
        let body: Vec<String> = (0..1300).map(|i| format!("user{i}")).collect();
        for path in ["$[?search(@,'user12[0-9]$')]", "$[?match(@,'user12[0-9]')]"] {
            let before = COMPILES.get();
            assert_eq!(hits(path, &json!(body)), 10);
            assert_eq!(hits(path, &json!(body)), 10);
            assert_eq!(COMPILES.get() - before, 1, "{path}");
        }
    }

    #[test]
    fn full_table_is_cleared_and_still_right() {
        let mut c = Cache::default();
        for i in 0..100 {
            assert!(c.is_match(i % 2 == 0, &format!("a{i}"), &format!("a{i}")));
            assert!(c.whole.len() + c.part.len() <= MAX_CACHED);
        }
        assert!(c.is_match(true, "a0", "a0"));
        assert!(!c.is_match(true, "a0", "a01"));
        assert!(c.is_match(false, "a0", "a01"));
    }

    #[test]
    fn size_limit_applies() {
        assert!(compile(false, r"\w{10}").is_ok());
        // `regex`의 기본 상한(10 MiB)은 통과하고 우리 상한에만 걸린다.
        assert!(Regex::new(r"(?R)(\w{30})").is_ok());
        assert!(compile(false, r"\w{30}").is_err());
        assert!(compile(false, "(").is_err());
    }
}
