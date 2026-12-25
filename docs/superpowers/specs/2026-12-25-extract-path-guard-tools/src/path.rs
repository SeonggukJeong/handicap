//! 추출 경로의 허용 문법 — 글자를 앞에서 뒤로 한 번만 읽는다.
use std::iter::Peekable;
use std::str::Chars;

pub const MAX_FILTER_DEPTH: usize = 5;
pub const MAX_PAREN_DEPTH: usize = 32;
pub const MAX_REGEX_PER_PATH: usize = 4;
/// 어느 쪽도 직접 적은 값이 아닌 비교(`@.a == @.b`) 수 — 큰 값끼리는 통째로 견준다.
pub const MAX_VALUE_COMPARE: usize = 4;
pub const MAX_LIST: usize = 16;
pub const MAX_CHARS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reject { Syntax, FilterDepth, ParenDepth, Descend, DescendInFilter, ManyLists, LongList, AfterList, ManyCompares, TooLong, RootInFilter, RegexNotLiteral, RegexMany, RegexBad }
use Reject::*;
type R<T> = Result<T, Reject>;

#[derive(Default, Debug)]
pub struct Shape { pub regexes: Vec<(bool, String)> }

struct P<'a> { it: Peekable<Chars<'a>>, filter: usize, paren: usize, descended: bool, listed: bool, compares: usize, shape: Shape }

#[derive(PartialEq, Clone, Copy)]
enum Operand { Literal, Rel, RootOne, RootMany, Func }

pub fn check(path: &str) -> R<Shape> {
    if path.chars().nth(MAX_CHARS).is_some() { return Err(TooLong); }
    let mut p = P { it: path.chars().peekable(), filter: 0, paren: 0, descended: false, listed: false, compares: 0, shape: Shape::default() };
    p.eat('$')?;
    p.segments()?;
    if p.it.next().is_some() { return Err(Syntax); }
    Ok(p.shape)
}

impl P<'_> {
    fn ws(&mut self) { while self.it.next_if(|c| matches!(c, ' ' | '\t' | '\r' | '\n')).is_some() {} }
    fn eat(&mut self, c: char) -> R<()> { if self.it.next_if_eq(&c).is_some() { Ok(()) } else { Err(Syntax) } }
    fn at(&mut self, c: char) -> bool { self.it.peek() == Some(&c) }

    /// 경로 조각들. 돌려주는 값 = 이름·번호만 있는 「한 자리」 경로인가.
    fn segments(&mut self) -> R<bool> {
        let mut single = true;
        let mut after_list = false;
        loop {
            // 조각 앞 빈칸은 조각이 이어질 때만 뜻이 있지만, 먹어도 뒤 문법이 같다.
            self.ws();
            if self.it.next_if_eq(&'.').is_some() {
                if self.it.next_if_eq(&'.').is_some() {
                    if self.filter > 0 { return Err(DescendInFilter); }
                    if self.descended { return Err(Descend); }
                    if after_list { return Err(AfterList); }
                    self.descended = true;
                    single = false;
                    if self.at('[') { let had = self.listed; self.bracket()?; after_list |= self.listed && !had; continue; }
                }
                if self.it.next_if_eq(&'*').is_some() { if after_list { return Err(AfterList); } single = false; } else { self.name()?; }
            } else if self.at('[') {
                let had = self.listed;
                let one = self.bracket()?;
                if after_list && !one { return Err(AfterList); }
                after_list |= self.listed && !had;
                single &= one;
            } else { return Ok(single); }
        }
    }
    fn name(&mut self) -> R<()> {
        let first = |c: &char| c.is_ascii_alphabetic() || *c == '_' || *c >= '\u{80}';
        self.it.next_if(first).ok_or(Syntax)?;
        while self.it.next_if(|c| first(c) || c.is_ascii_digit()).is_some() {}
        Ok(())
    }
    fn bracket(&mut self) -> R<bool> {
        self.eat('[')?;
        let mut single = true;
        let mut n = 0;
        loop {
            self.ws();
            n += 1;
            if n > MAX_LIST { return Err(LongList); }
            if n == 2 {
                if self.listed { return Err(ManyLists); }
                self.listed = true;
                single = false;
            }
            match self.it.peek().copied() {
                Some('*') => { self.it.next(); single = false; }
                Some('\'' | '"') => { self.string()?; }
                Some('?') => {
                    self.it.next();
                    single = false;
                    self.filter += 1;
                    if self.filter > MAX_FILTER_DEPTH { return Err(FilterDepth); }
                    self.or_expr()?;
                    self.filter -= 1;
                }
                Some(c) if c == '-' || c == ':' || c.is_ascii_digit() => {
                    // 번호나 자르기 — 값의 옳고 그름은 라이브러리가 본다.
                    while let Some(c) = self.it.next_if(|c| matches!(c, '-' | ':' | ' ' | '\t' | '\r' | '\n') || c.is_ascii_digit()) { single &= c != ':'; }
                }
                _ => return Err(Syntax),
            }
            self.ws();
            if self.it.next_if_eq(&',').is_some() { continue; }
            self.eat(']')?;
            return Ok(single);
        }
    }
    fn string(&mut self) -> R<String> {
        let q = self.it.next().ok_or(Syntax)?;
        let mut json = String::from("\"");
        loop {
            match self.it.next().ok_or(Syntax)? {
                c if c == q => break,
                '\\' => match self.it.next().ok_or(Syntax)? {
                    '\'' if q == '\'' => json.push('\''),
                    c => { json.push('\\'); json.push(c); }
                },
                '"' => json.push_str("\\\""),
                c => json.push(c),
            }
        }
        json.push('"');
        serde_json::from_str(&json).map_err(|_| Syntax)
    }
    fn or_expr(&mut self) -> R<()> {
        loop {
            self.ws();
            self.basic()?;
            self.ws();
            match self.it.peek().copied() {
                Some(c @ ('&' | '|')) => { self.it.next(); self.eat(c)?; }
                _ => return Ok(()),
            }
        }
    }
    fn open(&mut self) -> R<()> {
        self.eat('(')?;
        self.paren += 1;
        if self.paren > MAX_PAREN_DEPTH { return Err(ParenDepth); }
        Ok(())
    }
    fn close(&mut self) -> R<()> { self.ws(); self.eat(')')?; self.paren -= 1; Ok(()) }
    fn basic(&mut self) -> R<()> {
        let neg = self.it.next_if_eq(&'!').is_some();
        self.ws();
        if self.at('(') { self.open()?; self.or_expr()?; return self.close(); }
        let a = self.operand()?;
        if a == Operand::RootMany { return Err(RootInFilter); }
        if neg { return Ok(()); }
        self.ws();
        match self.it.peek() {
            Some('=' | '!') => { self.it.next(); self.eat('=')?; }
            Some('<' | '>') => { self.it.next(); self.it.next_if_eq(&'='); }
            _ => return Ok(()),
        }
        self.ws();
        let b = self.operand()?;
        if a != Operand::Literal && b != Operand::Literal {
            self.compares += 1;
            if self.compares > MAX_VALUE_COMPARE { return Err(ManyCompares); }
        }
        if b == Operand::RootMany || (a == Operand::RootOne && b == Operand::RootOne) { return Err(RootInFilter); }
        Ok(())
    }
    fn operand(&mut self) -> R<Operand> {
        match self.it.peek().copied().ok_or(Syntax)? {
            '@' => { self.it.next(); self.segments()?; Ok(Operand::Rel) }
            '$' => { self.it.next(); Ok(if self.segments()? { Operand::RootOne } else { Operand::RootMany }) }
            '\'' | '"' => { self.string()?; Ok(Operand::Literal) }
            c if c == '-' || c.is_ascii_digit() => {
                while self.it.next_if(|c| matches!(c, '-' | '+' | '.' | 'e' | 'E') || c.is_ascii_digit()).is_some() {}
                Ok(Operand::Literal)
            }
            c if c.is_ascii_lowercase() => self.word(),
            _ => Err(Syntax),
        }
    }
    fn word(&mut self) -> R<Operand> {
        let mut w = String::new();
        while let Some(c) = self.it.next_if(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_') { w.push(c); }
        match w.as_str() {
            "true" | "false" | "null" => return Ok(Operand::Literal),
            "length" | "count" | "value" => {
                self.open()?;
                self.ws();
                if matches!(self.operand()?, Operand::RootOne | Operand::RootMany) { return Err(RootInFilter); }
            }
            "match" | "search" => {
                self.open()?;
                self.ws();
                if matches!(self.operand()?, Operand::RootOne | Operand::RootMany) { return Err(RootInFilter); }
                self.ws();
                self.eat(',')?;
                self.ws();
                if !matches!(self.it.peek(), Some('\'' | '"')) { return Err(RegexNotLiteral); }
                let re = self.string()?;
                self.shape.regexes.push((w == "match", re));
                if self.shape.regexes.len() > MAX_REGEX_PER_PATH { return Err(RegexMany); }
            }
            _ => return Err(Syntax),
        }
        self.close()?;
        Ok(Operand::Func)
    }
}
