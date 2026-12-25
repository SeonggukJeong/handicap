pub mod path;
use regex::{Regex, RegexBuilder};
use serde_json_path::functions::{LogicalType, ValueType};
use std::{cell::RefCell, collections::HashMap};
pub fn compile(full: bool, r: &str) -> Result<Regex, regex::Error> { let s = if full { format!("(?R)^({r})$") } else { format!("(?R)({r})") }; RegexBuilder::new(&s).size_limit(1 << 20).build() }
thread_local! { pub static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; static C: RefCell<HashMap<(bool, String), Option<Regex>>> = RefCell::default(); }
fn test(full: bool, text: &ValueType, rgx: &ValueType) -> LogicalType {
    CALLS.set(CALLS.get() + 1);
    let (Some(t), Some(r)) = (text.as_value().and_then(|v| v.as_str()), rgx.as_value().and_then(|v| v.as_str())) else { return LogicalType::False };
    C.with_borrow_mut(|m| {
        // 시제품: 찾을 때마다 열쇠 글자를 만든다. 구현에서는 만들지 않는다.
        let k = (full, r.to_string());
        if !m.contains_key(&k) { if m.len() >= 32 { m.clear(); } m.insert(k.clone(), compile(full, r).ok()); }
        m[&k].as_ref().is_some_and(|x| x.is_match(t)).into()
    })
}
#[serde_json_path::function(name = "match")]
fn cached_match(text: ValueType, rgx: ValueType) -> LogicalType { test(true, &text, &rgx) }
#[serde_json_path::function(name = "search")]
fn cached_search(text: ValueType, rgx: ValueType) -> LogicalType { test(false, &text, &rgx) }

/// 등록이 이 실행 파일에 들어 있는지 실제로 한 번 불러 확인한다. 이 크레이트의 코드를 하나도 부르지 않는
/// 실행 파일에서는 등록이 통째로 빠지고 라이브러리의 느린 함수가 조용히 쓰인다.
pub fn assert_registered() {
    let n = CALLS.get();
    let q = serde_json_path::JsonPath::parse("$[?search(@,'a')]").unwrap();
    assert_eq!(q.query(&serde_json::json!(["a"])).len(), 1);
    assert_eq!(CALLS.get(), n + 1, "own search() is not linked in");
}
