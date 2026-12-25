pub mod path;
use regex::{Regex, RegexBuilder};
use serde_json_path::functions::{LogicalType, ValueType};
use std::{cell::RefCell, collections::HashMap};
pub fn compile(full: bool, r: &str) -> Result<Regex, regex::Error> { let s = if full { format!("(?R)^({r})$") } else { format!("(?R)({r})") }; RegexBuilder::new(&s).size_limit(1 << 20).build() }
thread_local! { pub static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; static C: RefCell<[HashMap<String, Option<Regex>>; 2]> = RefCell::default(); }
fn test(full: bool, text: &ValueType, rgx: &ValueType) -> LogicalType {
    CALLS.set(CALLS.get() + 1);
    let (Some(t), Some(r)) = (text.as_value().and_then(|v| v.as_str()), rgx.as_value().and_then(|v| v.as_str())) else { return LogicalType::False };
    C.with_borrow_mut(|c| { let m = &mut c[full as usize]; if !m.contains_key(r) { if m.len() >= 64 { m.clear(); } m.insert(r.to_string(), compile(full, r).ok()); } m[r].as_ref().is_some_and(|x| x.is_match(t)).into() })
}
#[serde_json_path::function(name = "match")]
fn cached_match(text: ValueType, rgx: ValueType) -> LogicalType { test(true, &text, &rgx) }
#[serde_json_path::function(name = "search")]
fn cached_search(text: ValueType, rgx: ValueType) -> LogicalType { test(false, &text, &rgx) }
