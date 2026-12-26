//! 추출에 적는 JSON 경로(`path`·`claim`)의 허용 문법과 한 번만 하는 준비 (ADR-0075).
//!
//! `serde_json_path`는 조건이 겹칠 때마다 읽는 시간이 두 배가 되고, 괄호가 많으면 스택이 넘쳐
//! 프로그램이 죽는다. 그래서 글자를 앞에서 뒤로 한 번만 읽는 검사기를 먼저 통과한 경로만 넘긴다.
//! 위험한 모양을 하나씩 막지 않고 되는 문법을 정한다.

use std::fmt;
use std::iter::Peekable;
use std::str::Chars;
use std::sync::{Arc, Once, OnceLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json_path::JsonPath;

use crate::error::EngineError;
use crate::extract_regex;
use crate::scenario::Extract;

/// 경로 글자 수(코드포인트).
const MAX_CHARS: usize = 1000;
/// 조건 `[?…]`이 겹치는 수.
const MAX_FILTER_DEPTH: usize = 5;
/// 괄호가 겹치는 수(함수 괄호 포함).
const MAX_PAREN_DEPTH: usize = 32;
/// 고르기 `['a','b']` 하나의 항목 수.
const MAX_LIST: usize = 16;
/// 어느 쪽도 직접 적은 값이 아닌 비교(`@.a == @.b`) 수. 큰 값끼리는 통째로 견준다.
const MAX_VALUE_COMPARES: usize = 4;
/// 정규식(`match`·`search`) 수.
const MAX_REGEXES: usize = 4;

/// 라이브러리에 넘기지 않는 경로의 이유.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Refusal {
    TooLong,
    FilterDepth,
    ParenDepth,
    SecondDescend,
    DescendInFilter,
    SecondList,
    AfterList,
    LongList,
    RootInFilter,
    ManyCompares,
    RegexNotLiteral,
    ManyRegexes,
    BadRegex,
}

impl Refusal {
    /// `what` = 「추출 경로」 또는 「claim 경로」. 적힌 경로·받은 값·라이브러리 오류 글은 싣지 않는다.
    fn reason(self, what: &str) -> String {
        match self {
            Refusal::TooLong => format!("{what}는 1,000자까지 쓸 수 있습니다"),
            Refusal::FilterDepth => format!("{what}의 조건 `[?…]`은 5겹까지 쓸 수 있습니다"),
            Refusal::ParenDepth => format!("{what}의 괄호는 32겹까지 쓸 수 있습니다"),
            Refusal::SecondDescend => format!("{what}에는 `..`를 한 번만 쓸 수 있습니다"),
            Refusal::DescendInFilter => {
                format!("{what}의 조건 안에서는 `..`를 쓸 수 없습니다")
            }
            Refusal::SecondList => {
                format!("{what}에서 여러 개 고르기 `[a, b]`는 한 번만 쓸 수 있습니다")
            }
            Refusal::AfterList => {
                format!("{what}에서 여러 개 고르기 `[a, b]` 뒤에는 이름과 번호만 쓸 수 있습니다")
            }
            Refusal::LongList => {
                format!("{what}에서 여러 개 고르기 `[a, b]`는 16개까지 쓸 수 있습니다")
            }
            Refusal::RootInFilter => format!(
                "{what}의 조건 안에서 `$`는 `$.a.b`처럼 값 하나를 가리켜 한쪽에만 쓸 수 있습니다"
            ),
            Refusal::ManyCompares => {
                format!("{what}에서 `@.a == @.b`처럼 값끼리 견주는 비교는 4번까지 쓸 수 있습니다")
            }
            Refusal::RegexNotLiteral => {
                format!("{what}의 `match`·`search`에는 정규식을 따옴표로 직접 적어야 합니다")
            }
            Refusal::ManyRegexes => format!("{what}의 정규식은 4개까지 쓸 수 있습니다"),
            Refusal::BadRegex => format!("{what}의 정규식이 잘못되었거나 너무 큽니다"),
        }
    }
}

/// 경로를 쓸 수 없는 까닭.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathError {
    /// JSON 경로로 읽을 수 없다.
    Unreadable,
    /// 허용 문법의 규칙을 어겼거나 정규식 준비에 실패했다.
    Refused(Refusal),
}

impl From<Refusal> for PathError {
    fn from(r: Refusal) -> Self {
        PathError::Refused(r)
    }
}

type Checked<T> = Result<T, PathError>;

/// 경로에 직접 적은 정규식. `whole` = `match`.
struct RegexText {
    whole: bool,
    pattern: String,
}

/// 허용 문법을 통과한 경로에 적힌 정규식들. 통과한 글자도 라이브러리가 못 읽을 수 있다
/// (숫자 모양·함수 인자 형은 보지 않는다).
fn check(path: &str) -> Checked<Vec<RegexText>> {
    if path.chars().nth(MAX_CHARS).is_some() {
        return Err(Refusal::TooLong.into());
    }
    let mut c = Checker {
        it: path.chars().peekable(),
        filters: 0,
        parens: 0,
        descended: false,
        listed: false,
        compares: 0,
        regexes: Vec::new(),
    };
    c.eat('$')?;
    c.segments()?;
    if c.it.next().is_some() {
        return Err(PathError::Unreadable);
    }
    Ok(c.regexes)
}

struct Checker<'a> {
    it: Peekable<Chars<'a>>,
    filters: usize,
    parens: usize,
    descended: bool,
    listed: bool,
    compares: usize,
    regexes: Vec<RegexText>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    Literal,
    Relative,
    /// 이름·번호만 있는 `$` 경로.
    RootOne,
    RootMany,
    Function,
}

impl Operand {
    fn is_root(self) -> bool {
        matches!(self, Operand::RootOne | Operand::RootMany)
    }
}

/// 대괄호 하나를 읽은 결과.
struct Bracket {
    /// 이름이나 번호 하나.
    single: bool,
    /// 쉼표로 여러 개를 적은 고르기.
    list: bool,
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

fn is_name_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c >= '\u{80}'
}

impl Checker<'_> {
    fn blanks(&mut self) {
        while self.it.next_if(|c| is_blank(*c)).is_some() {}
    }

    fn eat(&mut self, c: char) -> Checked<()> {
        self.it
            .next_if_eq(&c)
            .map(|_| ())
            .ok_or(PathError::Unreadable)
    }

    fn at(&mut self, c: char) -> bool {
        self.it.peek() == Some(&c)
    }

    /// 경로 조각들. 돌려주는 값 = 이름·번호만 있는가.
    fn segments(&mut self) -> Checked<bool> {
        let mut single = true;
        let mut after_list = false;
        loop {
            self.blanks();
            if self.it.next_if_eq(&'.').is_some() {
                if self.it.next_if_eq(&'.').is_some() {
                    if self.filters > 0 {
                        return Err(Refusal::DescendInFilter.into());
                    }
                    if self.descended {
                        return Err(Refusal::SecondDescend.into());
                    }
                    if after_list {
                        return Err(Refusal::AfterList.into());
                    }
                    self.descended = true;
                    single = false;
                    if self.at('[') {
                        after_list |= self.bracket()?.list;
                        continue;
                    }
                }
                if self.it.next_if_eq(&'*').is_some() {
                    if after_list {
                        return Err(Refusal::AfterList.into());
                    }
                    single = false;
                } else {
                    self.name()?;
                }
            } else if self.at('[') {
                let b = self.bracket()?;
                if after_list && !b.single {
                    return Err(Refusal::AfterList.into());
                }
                after_list |= b.list;
                single &= b.single;
            } else {
                return Ok(single);
            }
        }
    }

    fn name(&mut self) -> Checked<()> {
        self.it
            .next_if(|c| is_name_first(*c))
            .ok_or(PathError::Unreadable)?;
        while self
            .it
            .next_if(|c| is_name_first(*c) || c.is_ascii_digit())
            .is_some()
        {}
        Ok(())
    }

    fn bracket(&mut self) -> Checked<Bracket> {
        self.eat('[')?;
        let mut single = true;
        let mut items = 0;
        loop {
            self.blanks();
            if matches!(self.it.peek(), Some(']') | None) {
                return Err(PathError::Unreadable);
            }
            items += 1;
            if items > MAX_LIST {
                return Err(Refusal::LongList.into());
            }
            if items == 2 {
                if self.listed {
                    return Err(Refusal::SecondList.into());
                }
                self.listed = true;
                single = false;
            }
            match self.it.peek().copied() {
                Some('*') => {
                    self.it.next();
                    single = false;
                }
                Some('\'' | '"') => {
                    self.string()?;
                }
                Some('?') => {
                    self.it.next();
                    single = false;
                    self.filters += 1;
                    if self.filters > MAX_FILTER_DEPTH {
                        return Err(Refusal::FilterDepth.into());
                    }
                    self.conditions()?;
                    self.filters -= 1;
                }
                Some(c) if c == '-' || c == ':' || c.is_ascii_digit() => {
                    while let Some(c) = self
                        .it
                        .next_if(|c| matches!(c, '-' | ':') || is_blank(*c) || c.is_ascii_digit())
                    {
                        single &= c != ':';
                    }
                }
                _ => return Err(PathError::Unreadable),
            }
            self.blanks();
            if self.it.next_if_eq(&',').is_some() {
                continue;
            }
            self.eat(']')?;
            return Ok(Bracket {
                single,
                list: items > 1,
            });
        }
    }

    /// 따옴표 글자. 돌려주는 값 = 이스케이프를 푼 글자.
    fn string(&mut self) -> Checked<String> {
        let quote = self.it.next().ok_or(PathError::Unreadable)?;
        let mut json = String::from("\"");
        loop {
            match self.it.next().ok_or(PathError::Unreadable)? {
                c if c == quote => break,
                '\\' => match self.it.next().ok_or(PathError::Unreadable)? {
                    '\'' if quote == '\'' => json.push('\''),
                    c => {
                        json.push('\\');
                        json.push(c);
                    }
                },
                '"' => json.push_str("\\\""),
                c => json.push(c),
            }
        }
        json.push('"');
        serde_json::from_str(&json).map_err(|_| PathError::Unreadable)
    }

    /// `&&`·`||`로 이은 조건들.
    fn conditions(&mut self) -> Checked<()> {
        loop {
            self.blanks();
            self.condition()?;
            self.blanks();
            let Some(c) = self.it.next_if(|c| matches!(c, '&' | '|')) else {
                return Ok(());
            };
            self.eat(c)?;
        }
    }

    fn open(&mut self) -> Checked<()> {
        self.eat('(')?;
        self.parens += 1;
        if self.parens > MAX_PAREN_DEPTH {
            return Err(Refusal::ParenDepth.into());
        }
        Ok(())
    }

    fn close(&mut self) -> Checked<()> {
        self.blanks();
        self.eat(')')?;
        self.parens -= 1;
        Ok(())
    }

    fn condition(&mut self) -> Checked<()> {
        let negated = self.it.next_if_eq(&'!').is_some();
        self.blanks();
        if self.at('(') {
            self.open()?;
            self.conditions()?;
            return self.close();
        }
        let left = self.operand()?;
        if left == Operand::RootMany {
            return Err(Refusal::RootInFilter.into());
        }
        if negated {
            return Ok(());
        }
        self.blanks();
        match self.it.peek() {
            Some('=' | '!') => {
                self.it.next();
                self.eat('=')?;
            }
            Some('<' | '>') => {
                self.it.next();
                self.it.next_if_eq(&'=');
            }
            _ => return Ok(()),
        }
        self.blanks();
        let right = self.operand()?;
        if left != Operand::Literal && right != Operand::Literal {
            self.compares += 1;
            if self.compares > MAX_VALUE_COMPARES {
                return Err(Refusal::ManyCompares.into());
            }
        }
        if right == Operand::RootMany || (left.is_root() && right.is_root()) {
            return Err(Refusal::RootInFilter.into());
        }
        Ok(())
    }

    fn operand(&mut self) -> Checked<Operand> {
        match self.it.peek().copied().ok_or(PathError::Unreadable)? {
            '@' => {
                self.it.next();
                self.segments()?;
                Ok(Operand::Relative)
            }
            '$' => {
                self.it.next();
                Ok(if self.segments()? {
                    Operand::RootOne
                } else {
                    Operand::RootMany
                })
            }
            '\'' | '"' => {
                self.string()?;
                Ok(Operand::Literal)
            }
            c if c == '-' || c.is_ascii_digit() => {
                while self
                    .it
                    .next_if(|c| matches!(c, '-' | '+' | '.' | 'e' | 'E') || c.is_ascii_digit())
                    .is_some()
                {}
                Ok(Operand::Literal)
            }
            c if c.is_ascii_lowercase() => self.word(),
            _ => Err(PathError::Unreadable),
        }
    }

    /// 함수의 첫 인자.
    fn argument(&mut self) -> Checked<()> {
        self.open()?;
        self.blanks();
        if self.operand()?.is_root() {
            return Err(Refusal::RootInFilter.into());
        }
        Ok(())
    }

    /// `true`·`false`·`null`이나 함수 하나.
    fn word(&mut self) -> Checked<Operand> {
        let mut word = String::new();
        while let Some(c) = self
            .it
            .next_if(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
        {
            word.push(c);
        }
        match word.as_str() {
            "true" | "false" | "null" => return Ok(Operand::Literal),
            "length" | "count" | "value" => self.argument()?,
            "match" | "search" => {
                self.argument()?;
                self.blanks();
                self.eat(',')?;
                self.blanks();
                if matches!(self.it.peek(), None | Some(')')) {
                    return Err(PathError::Unreadable);
                }
                if !matches!(self.it.peek(), Some('\'' | '"')) {
                    return Err(Refusal::RegexNotLiteral.into());
                }
                let pattern = self.string()?;
                self.regexes.push(RegexText {
                    whole: word == "match",
                    pattern,
                });
                if self.regexes.len() > MAX_REGEXES {
                    return Err(Refusal::ManyRegexes.into());
                }
            }
            _ => return Err(PathError::Unreadable),
        }
        self.close()?;
        Ok(Operand::Function)
    }
}

/// 허용 문법을 통과한 경로만 라이브러리로 읽는다. 돌려주는 `bool` = 정규식이 있는가.
fn read(path: &str) -> Checked<(JsonPath, bool)> {
    let regexes = check(path)?;
    let parsed = JsonPath::parse(path).map_err(|_| PathError::Unreadable)?;
    for r in &regexes {
        extract_regex::compile(r.whole, &r.pattern).map_err(|_| Refusal::BadRegex)?;
    }
    Ok((parsed, !regexes.is_empty()))
}

/// 라이브러리가 우리 `match`와 `search`를 둘 다 쓰는가 — 하나씩 불러 보고 답한다.
pub fn regex_functions_linked() -> bool {
    [(true, "$[?match(@,'a')]"), (false, "$[?search(@,'a')]")]
        .into_iter()
        .all(|(whole, path)| {
            extract_regex::called_during(whole, || {
                if let Ok((p, _)) = read(path) {
                    p.query(&serde_json::json!(["a"])).len();
                }
            })
        })
}

/// 경로를 검사하고 읽는다. 엔진의 제품 코드에서 `JsonPath::parse`를 부르는 길은 이것과 더 좁은
/// 문법을 쓰는 `checks::compile_check_path` 둘뿐이다.
pub(crate) fn parse_allowed(path: &str) -> Checked<JsonPath> {
    static LINK_CHECK: Once = Once::new();
    let (parsed, has_regex) = read(path)?;
    if has_regex {
        LINK_CHECK.call_once(|| {
            if !regex_functions_linked() {
                tracing::warn!(
                    "extract path match()/search() use the slow built-in functions in this build"
                );
            }
        });
    }
    Ok(parsed)
}

/// 추출에 적은 JSON 경로. 처음 쓸 때 한 번 준비하고 `Clone`한 것끼리 그 결과를 나눠 쓴다.
/// 비교·직렬화·`Debug`는 적힌 글자만 본다. 허용하지 않는 경로도 시나리오를 읽고 쓰는 데는 지장이 없다.
#[derive(Clone)]
pub struct ExtractPath {
    text: String,
    prepared: Arc<OnceLock<Checked<JsonPath>>>,
}

impl ExtractPath {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub(crate) fn parsed(&self) -> Result<&JsonPath, PathError> {
        self.prepared
            .get_or_init(|| {
                #[cfg(test)]
                PREPARES
                    .lock()
                    .unwrap()
                    .entry(self.text.clone())
                    .and_modify(|n| *n += 1)
                    .or_insert(1);
                parse_allowed(&self.text)
            })
            .as_ref()
            .map_err(|e| *e)
    }

    fn refusal(&self) -> Option<Refusal> {
        match self.parsed() {
            Err(PathError::Refused(r)) => Some(r),
            Ok(_) | Err(PathError::Unreadable) => None,
        }
    }
}

/// 테스트 전용: 경로 글자마다 준비한 횟수(여러 스레드 합).
#[cfg(test)]
pub(crate) static PREPARES: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

impl From<String> for ExtractPath {
    fn from(text: String) -> Self {
        Self {
            text,
            prepared: Arc::default(),
        }
    }
}

impl From<&str> for ExtractPath {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

impl PartialEq for ExtractPath {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for ExtractPath {}

impl PartialEq<str> for ExtractPath {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl PartialEq<&str> for ExtractPath {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl fmt::Debug for ExtractPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text.fmt(f)
    }
}

impl fmt::Display for ExtractPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Serialize for ExtractPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.text.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ExtractPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Self::from)
    }
}

/// 항목 하나의 허용되지 않는 추출 경로. 본문 경로가 `claim`보다 먼저다.
pub(crate) fn refused_item(e: &Extract) -> Option<EngineError> {
    let (var, path, claim) = match e {
        Extract::Body {
            var, path, claim, ..
        } => (var, Some(path), claim.as_ref()),
        Extract::Header { var, claim, .. } | Extract::Cookie { var, claim, .. } => {
            (var, None, claim.as_ref())
        }
        Extract::Status { .. } => return None,
    };
    let reason = path
        .and_then(ExtractPath::refusal)
        .map(|r| r.reason("추출 경로"))
        .or_else(|| {
            claim
                .and_then(ExtractPath::refusal)
                .map(|r| r.reason("claim 경로"))
        })?;
    Some(EngineError::ExtractFailed(format!("{var}: {reason}")))
}

/// 적힌 순서로 첫 번째 허용되지 않는 추출 경로의 오류. 있으면 기본값·조건 반복과 상관없이 스텝 오류다.
pub(crate) fn refused_path(extracts: &[Extract]) -> Option<EngineError> {
    extracts.iter().find_map(refused_item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{
        ResponseFacts, evaluate, evaluate_lenient, evaluate_with_defaults, jsonpath_first,
    };
    use serde_json::json;

    fn refusal(path: &str) -> Option<Refusal> {
        ExtractPath::from(path).refusal()
    }

    fn nested(n: usize) -> String {
        format!("${}@.a{}", "[?@".repeat(n - 1) + "[?", "]".repeat(n))
    }

    fn list(n: usize) -> String {
        format!("$[{}]", vec!["0"; n].join(","))
    }

    fn joined(item: &str, n: usize) -> String {
        format!("$[?{}]", vec![item; n].join("||"))
    }

    /// (이유, 막히는 경로, 같은 규칙의 경계에서 되는 경로).
    fn table() -> Vec<(Refusal, Vec<String>, Vec<String>)> {
        let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let parens = |n: usize| format!("$[?{}@.a{}]", "(".repeat(n), ")".repeat(n));
        vec![
            (
                Refusal::TooLong,
                vec![format!("$.{}", "a".repeat(999))],
                vec![
                    format!("$.{}", "a".repeat(998)),
                    format!("$.{}", "가".repeat(998)),
                ],
            ),
            (
                Refusal::FilterDepth,
                vec![nested(6), nested(25)],
                vec![nested(5)],
            ),
            (
                Refusal::ParenDepth,
                vec![parens(33), format!("$[?{}", "(".repeat(900))],
                vec![parens(32)],
            ),
            (
                Refusal::SecondDescend,
                own(&["$..a..b", "$..*..a"]),
                own(&["$..id", "$..[?@.id==5].id"]),
            ),
            (
                Refusal::DescendInFilter,
                own(&["$.items[?@..id]", "$.items[?@.id==$..selected].id"]),
                own(&["$..items[?@.id]"]),
            ),
            (
                Refusal::SecondList,
                own(&[
                    "$['a','b']['c','d']",
                    "$[?@['a','b'],'c']",
                    "$[?@[0,1]][0,1]",
                    "$[?@['a','b']]['c','d']",
                ]),
                own(&[
                    "$.items[*]['id','name']",
                    "$.items[?(length(@.name)>4 && (count(@.*)>1))]['id','name']",
                ]),
            ),
            (
                Refusal::AfterList,
                own(&[
                    "$['a','b'][?@.x]",
                    "$[0,1].*",
                    "$[0,1][*]",
                    "$[0,1]..a",
                    "$[0,1][1:]",
                    "$['a','b'].c[?(length(@.x)>0)]",
                ]),
                own(&[
                    "$['a','b'].c[0]",
                    "$.items[?@['a','b']].tags[*].x",
                    "$.items[?@['a','b']].tags[0:2]",
                    "$[?@[?@[0,1]].*]",
                ]),
            ),
            (Refusal::LongList, vec![list(17)], vec![list(16)]),
            (
                Refusal::RootInFilter,
                own(&[
                    "$[?$.*]",
                    "$[?@.a==$[0:1]]",
                    "$[?$.a==$.b]",
                    "$[?length($.a)>1]",
                    "$[?(@.b && (length($.a)>1))]",
                ]),
                own(&[
                    "$.items[?@.id==$.selected]",
                    "$.items[?$.enabled]",
                    "$[?(length(@.a)>1) && @.b==$.c]",
                ]),
            ),
            (
                Refusal::ManyCompares,
                vec![joined("@.a==@.b", 5)],
                vec![joined("@.a==@.b", 4), joined("@.a==1", 20)],
            ),
            (
                Refusal::RegexNotLiteral,
                own(&["$[?match(@.name,@.pattern)]"]),
                own(&["$[?match(@.name,'a.*')]"]),
            ),
            (
                Refusal::ManyRegexes,
                vec![joined("search(@,'a')", 5)],
                vec![joined("search(@,'a')", 4)],
            ),
            (
                Refusal::BadRegex,
                own(&["$[?search(@,'(')]", "$[?search(@,'(\\\\w{50}){20}')]"]),
                own(&["$[?search(@,'\\\\w{10}')]"]),
            ),
        ]
    }

    #[test]
    fn each_rule_refuses_and_allows() {
        for (why, refused, allowed) in table() {
            for p in refused {
                assert_eq!(refusal(&p), Some(why), "{p}");
            }
            for p in allowed {
                assert!(parse_allowed(&p).is_ok(), "{why:?}: {p}");
            }
        }
    }

    #[test]
    fn everyday_paths_are_allowed() {
        for p in [
            "$",
            "$.data.token",
            "$..id",
            "$.items[0].id",
            "$.items[-1]",
            "$.items[0:3].id",
            "$['가 나']",
            "$.a[*].b",
            "$.items[?@.type=='A' && @.on==true].id",
            "$.items[?@.tags[?@.k=='x']].id",
            "$.items[?(@.a==1 || @.b==2) && @.c].id",
            "$.items[?length(@.name)>4].id",
            "$.items[?search(@.name,'할인')].id",
            "$.items[?count(@.*)>1 && !@.off].id",
        ] {
            assert!(parse_allowed(p).is_ok(), "{p}");
        }
    }

    /// 화면 검사기(`ui/src/scenario/extractPath.ts`)와 함께 읽는 목록. 까닭의 `{무엇}`은 부르는 쪽 이름 자리다.
    #[test]
    fn shared_cases_match_the_engine() {
        #[derive(serde::Deserialize)]
        struct Shared {
            reasons: std::collections::BTreeMap<String, String>,
            cases: Vec<(String, String)>,
        }
        let shared: Shared = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/extract_path_cases.json"
        )))
        .expect("extract_path_cases.json");
        let reasons: std::collections::BTreeMap<String, String> = table()
            .into_iter()
            .map(|(why, _, _)| (format!("{why:?}"), why.reason("{무엇}")))
            .collect();
        assert_eq!(shared.reasons, reasons);
        // `table()`은 손으로 적으므로 규칙 이름은 선언에서 읽는다.
        let names: Vec<&str> = include_str!("extract_path.rs")
            .split_once("enum Refusal {")
            .and_then(|(_, rest)| rest.split_once('}'))
            .expect("enum Refusal")
            .0
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        for name in &names {
            assert!(shared.reasons.contains_key(*name), "{name}");
        }
        assert_eq!(names.len(), shared.reasons.len());
        for (path, want) in &shared.cases {
            let got = match read(path) {
                Ok(_) => "ok".to_string(),
                Err(PathError::Unreadable) => "Unreadable".to_string(),
                Err(PathError::Refused(why)) => format!("{why:?}"),
            };
            assert_eq!(&got, want, "{path}");
        }
        for why in reasons.keys() {
            assert!(shared.cases.iter().any(|(_, a)| a == why), "{why}");
        }
    }

    /// 마지막 쉼표 뒤에 항목이 없는 고르기와 `match`·`search`는 읽을 수 없는 경로다. 고르기는
    /// 개수 상한과 「한 번만」보다 먼저다.
    #[test]
    fn trailing_comma_is_unreadable_not_refused() {
        let sixteen = format!("$[{},]", vec!["0"; 16].join(","));
        let second = "$['a','b']['c',]".to_string();
        for p in [sixteen, second] {
            let cut = p.strip_suffix(']').unwrap().to_string();
            for p in [p, cut] {
                assert_eq!(refusal(&p), None, "{p}");
                assert!(matches!(check(&p), Err(PathError::Unreadable)), "{p}");
            }
        }
        assert_eq!(refusal(&list(17)), Some(Refusal::LongList));
        let failing: Vec<&str> = [
            "$.a[?search(@.n,)].id",
            "$.a[?match(@.n, )].id",
            "$.a[?search(@.n,",
            "$.a[?match(@.n, ",
        ]
        .into_iter()
        .filter(|p| refusal(p).is_some() || !matches!(check(p), Err(PathError::Unreadable)))
        .collect();
        assert_eq!(failing, Vec::<&str>::new());
    }

    /// 25겹·2,000개 괄호가 라이브러리에 닿으면 이 테스트는 끝나지 않거나 프로세스가 죽는다.
    #[test]
    fn dangerous_paths_never_reach_the_library() {
        let deep = format!("$[?{}@.a{}]", "(".repeat(490), ")".repeat(490));
        for p in [nested(25), nested(200), deep] {
            assert!(refusal(&p).is_some(), "{p}");
            assert_eq!(jsonpath_first(&json!({"a": 1}), &p), None);
        }
    }

    /// `\u` 이스케이프 중간에서 끝나는 이 글들은 라이브러리에 닿으면 `unreachable!`로 패닉한다.
    #[test]
    fn cut_unicode_escapes_never_reach_the_library() {
        for p in [r"$['\u", r"$['\uD800\u"] {
            assert!(matches!(check(p), Err(PathError::Unreadable)), "{p}");
            assert_eq!(jsonpath_first(&json!({"a": 1}), p), None);
        }
    }

    /// 라이브러리가 읽는 경로를 「읽을 수 없음」으로 막지 않는다(R3). 돌려주는 값 = (둘 다 읽음, 거부).
    fn compare_with_library(seed: u64, paths: usize) -> (usize, usize) {
        let mut g = Gen(seed);
        let mut both = 0;
        let mut refused = 0;
        for _ in 0..paths {
            let mut p = String::from("$");
            g.segments(3, &mut p);
            if g.below(5) == 0 && p.len() > 2 {
                let i = g.below(p.len());
                if p.is_char_boundary(i) {
                    p.remove(i);
                }
            }
            if p.len() > 400 {
                continue;
            }
            match check(&p) {
                Ok(_) => both += usize::from(JsonPath::parse(&p).is_ok()),
                Err(PathError::Refused(why)) => {
                    refused += 1;
                    if JsonPath::parse(&p).is_ok() {
                        assert!(can_break(why, &p), "{why:?} without its shape: {p}");
                    }
                }
                Err(PathError::Unreadable) => {
                    assert!(JsonPath::parse(&p).is_err(), "library reads {p}");
                }
            }
        }
        (both, refused)
    }

    /// 이유마다 그 글자에 반드시 있어야 하는 모양. 검사기와 따로 글자만 보고 센다.
    fn can_break(why: Refusal, p: &str) -> bool {
        let count = |s: &str| p.matches(s).count();
        let regexes = count("match(") + count("search(");
        match why {
            Refusal::TooLong => p.chars().count() > 1000,
            Refusal::FilterDepth => count("?") >= 6,
            Refusal::ParenDepth => count("(") >= 33,
            Refusal::SecondDescend => count("..") >= 2,
            Refusal::DescendInFilter => p.contains('?') && p.contains(".."),
            Refusal::SecondList | Refusal::AfterList => p.contains(','),
            Refusal::LongList => count(",") >= 16,
            Refusal::RootInFilter => count("$") >= 2,
            Refusal::ManyCompares => comparisons(p) >= 5,
            Refusal::RegexNotLiteral | Refusal::BadRegex => regexes >= 1,
            Refusal::ManyRegexes => regexes >= 5,
        }
    }

    /// `==`·`!=`·`<`·`<=`·`>`·`>=`의 수.
    fn comparisons(p: &str) -> usize {
        let mut it = p.chars().peekable();
        let mut n = 0;
        while let Some(c) = it.next() {
            let found = match c {
                '<' | '>' => {
                    it.next_if_eq(&'=');
                    true
                }
                '=' | '!' => it.next_if_eq(&'=').is_some(),
                _ => false,
            };
            n += usize::from(found);
        }
        n
    }

    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

    #[test]
    fn checker_reads_what_the_library_reads() {
        let (both, refused) = compare_with_library(SEED, 40_000);
        assert!(both > 10_000, "both={both}");
        assert!(refused > 100, "refused={refused}");
    }

    /// 긴 비교. 손으로 돌린다: 씨앗 넷을 스레드 넷에서.
    #[test]
    #[ignore = "long; run by hand in release"]
    fn checker_reads_what_the_library_reads_long() {
        let threads: Vec<_> = (1..=4u64)
            .map(|n| {
                std::thread::spawn(move || {
                    compare_with_library(SEED.wrapping_mul(2 * n + 1), 5_000_000)
                })
            })
            .collect();
        for t in threads {
            println!("(both read, refused) = {:?}", t.join().unwrap());
        }
    }

    /// 무작위 경로를 만드는 작은 생성기(고정 씨앗).
    struct Gen(u64);

    impl Gen {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }

        fn push(&mut self, from: &[&str], out: &mut String) {
            let i = self.below(from.len());
            out.push_str(from[i]);
        }

        fn segments(&mut self, depth: usize, out: &mut String) {
            for _ in 0..self.below(4) {
                match self.below(14) {
                    0..=4 => {
                        self.push(&[".a", ".b", "['a']", "[\"b c\"]", " .c", ".가"], out);
                    }
                    5 => out.push_str(".*"),
                    6 => self.push(&["[0]", "[-1]", "[ 1 ]"], out),
                    7 => self.push(&["[1:3]", "[::2]", "[ 1 : 3 : -1 ]", "[:]"], out),
                    8 => self.push(&["", "", "..a", "..*", "..[0]", "..['a',1]"], out),
                    9 => self.push(&["['a','b']", "[0, 1]", "[*, 'a']"], out),
                    _ if depth > 0 => {
                        self.push(&["[?", "[ ? ", "[0,?"], out);
                        self.conditions(depth - 1, out);
                        self.push(&["]", " ]"], out);
                    }
                    _ => {}
                }
            }
        }

        fn query(&mut self, depth: usize, out: &mut String) {
            self.push(&["@", "@", "@", "$"], out);
            self.segments(depth, out);
        }

        fn operand(&mut self, depth: usize, out: &mut String) {
            match self.below(5) {
                0 | 1 => self.push(
                    &[
                        "1",
                        "-2.5",
                        "1e3",
                        "'x'",
                        "\"y'\"",
                        "'\\u0041\\'\"'",
                        "true",
                        "null",
                    ],
                    out,
                ),
                2 => {
                    self.push(&["length(", "count(", "value("], out);
                    self.query(depth, out);
                    out.push(')');
                }
                _ => self.query(depth, out),
            }
        }

        fn conditions(&mut self, depth: usize, out: &mut String) {
            self.condition(depth, out);
            while self.below(3) == 0 {
                self.push(&["&&", "||", " && ", " || "], out);
                self.condition(depth, out);
            }
        }

        fn condition(&mut self, depth: usize, out: &mut String) {
            match self.below(8) {
                0 => {
                    self.push(&["(", "!( ", "! ("], out);
                    self.conditions(depth.saturating_sub(1), out);
                    self.push(&[")", " )"], out);
                }
                1 | 2 => {
                    self.push(&["", "", "!"], out);
                    self.query(depth, out);
                }
                3 => {
                    self.push(&["match(", "search(", "!match("], out);
                    self.query(depth, out);
                    self.push(&[",'a.*'", ", \"x|y\" ", ",@.b", ",'\\\\d+'"], out);
                    out.push(')');
                }
                _ => {
                    self.operand(depth, out);
                    self.push(&["==", " == ", "!=", "<", " >= "], out);
                    self.operand(depth, out);
                }
            }
        }
    }

    fn body(var: &str, path: &str, default: Option<&str>) -> Extract {
        Extract::Body {
            var: var.into(),
            path: path.into(),
            decode: None,
            claim: None,
            default: default.map(String::from),
        }
    }

    fn message(extracts: &[Extract]) -> Option<String> {
        refused_path(extracts).map(|e| e.to_string())
    }

    #[test]
    fn reason_names_the_variable_and_nothing_received() {
        assert_eq!(
            message(&[body("tok", "$.items[?@.id==$..selected].id", None)]).as_deref(),
            Some("extract failed: tok: 추출 경로의 조건 안에서는 `..`를 쓸 수 없습니다")
        );
        let claim = Extract::Header {
            var: "sub".into(),
            name: "x-token".into(),
            decode: Some(crate::scenario::Decode::Jwt),
            claim: Some("$..a..b".into()),
            default: None,
        };
        assert_eq!(
            message(&[body("ok", "$.a", None), claim]).as_deref(),
            Some("extract failed: sub: claim 경로에는 `..`를 한 번만 쓸 수 있습니다")
        );
        // 적힌 정규식은 글에 싣지 않는다.
        assert_eq!(
            message(&[body("r", "$[?search(@,'(secret')]", None)]).as_deref(),
            Some("extract failed: r: 추출 경로의 정규식이 잘못되었거나 너무 큽니다")
        );
        assert_eq!(
            message(&[body("a", "$.a", None), body("b", "$[", None)]),
            None
        );
    }

    #[test]
    fn limits_match_the_reason_text() {
        for (r, n) in [
            (Refusal::TooLong, "1,000자"),
            (Refusal::FilterDepth, "5겹"),
            (Refusal::ParenDepth, "32겹"),
            (Refusal::LongList, "16개"),
            (Refusal::ManyCompares, "4번"),
            (Refusal::ManyRegexes, "4개"),
        ] {
            assert!(r.reason("추출 경로").contains(n), "{r:?}");
        }
        assert_eq!(
            (MAX_CHARS, MAX_FILTER_DEPTH, MAX_PAREN_DEPTH, MAX_LIST),
            (1000, 5, 32, 16)
        );
        assert_eq!((MAX_VALUE_COMPARES, MAX_REGEXES), (4, 4));
    }

    #[test]
    fn unreadable_paths_keep_the_old_messages() {
        let facts = ResponseFacts {
            status: 200,
            headers: &[],
            set_cookies: &[],
            body: br#"{"a":"eyJrIjoxfQ=="}"#,
        };
        let e = evaluate(&[body("a", "$[", None)], &facts).unwrap_err();
        assert_eq!(e.to_string(), "extract failed: no match: $[");
        let claim = Extract::Body {
            var: "a".into(),
            path: "$.a".into(),
            decode: Some(crate::scenario::Decode::Base64),
            claim: Some("$[".into()),
            default: None,
        };
        let e = evaluate(&[claim], &facts).unwrap_err();
        assert_eq!(e.to_string(), "extract failed: a: invalid claim path: $[");
    }

    #[test]
    fn evaluators_called_directly_do_not_parse_a_refused_path() {
        let facts = ResponseFacts {
            status: 200,
            headers: &[],
            set_cookies: &[],
            body: br#"{"a":1}"#,
        };
        let danger = nested(200);
        let strict = evaluate(&[body("x", &danger, None)], &facts).unwrap_err();
        assert!(strict.to_string().contains("5겹"), "{strict}");
        let items = [body("x", &danger, Some("d")), body("a", "$.a", None)];
        let with_default = evaluate_with_defaults(&items, &facts);
        assert!(with_default.error.is_none());
        assert_eq!(with_default.extracted.len(), 1);
        assert_eq!(evaluate_lenient(&items, &facts).len(), 1);
    }

    /// 여러 스레드가 복제본을 함께 써도 한 번만 준비한다(R8).
    #[test]
    fn clones_share_one_preparation() {
        const PATH: &str = "$.clones_share_one_preparation";
        let items = vec![body("a", PATH, None)];
        std::thread::scope(|s| {
            for _ in 0..8 {
                let items = items.clone();
                s.spawn(move || {
                    let facts = ResponseFacts {
                        status: 200,
                        headers: &[],
                        set_cookies: &[],
                        body: br#"{"clones_share_one_preparation":1}"#,
                    };
                    for _ in 0..50 {
                        assert_eq!(evaluate(&items, &facts).unwrap()["a"], "1");
                        assert!(refused_path(&items).is_none());
                    }
                });
            }
        });
        assert_eq!(PREPARES.lock().unwrap().get(PATH), Some(&1));
    }

    #[test]
    fn yaml_round_trip_keeps_a_refused_path() {
        let yaml = "from: body\nvar: x\npath: $.items[?@.id==$..selected].id\nclaim: $..a..b\n";
        let e: Extract = serde_yaml::from_str(yaml).unwrap();
        assert!(refused_item(&e).is_some());
        assert_eq!(serde_yaml::to_string(&e).unwrap(), yaml);
        assert_eq!(
            format!("{:?}", ExtractPath::from("$.a")),
            format!("{:?}", "$.a")
        );
    }
}
