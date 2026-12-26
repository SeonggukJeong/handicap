// 추출 `path`·`claim`의 화면 검사기. 규칙·상한·순서·함수 이름은 엔진
// `crates/engine/src/extract_path.rs`의 `Checker`를 따르고, 엔진이 검사기를 통과한 경로를
// 라이브러리로 읽을 때 못 읽는 모양(`odd`)을 더한다. 두 쪽의 답은
// `testdata/extract_path_cases.json`으로 묶인다. 적힌 정규식은 실행하지도 컴파일하지도 않는다.
// 정규식이 잘못된 경로는 엔진이 막지만(`BadRegex`) 여기서는 됨이다.

export type PathRefusal =
  | "TooLong"
  | "FilterDepth"
  | "ParenDepth"
  | "SecondDescend"
  | "DescendInFilter"
  | "SecondList"
  | "AfterList"
  | "LongList"
  | "RootInFilter"
  | "ManyCompares"
  | "RegexNotLiteral"
  | "ManyRegexes";

export type UnreadableHint = "noDollar" | "manyCompared" | "trailingBlank" | "other";

export type PathVerdict =
  | { kind: "ok" }
  | { kind: "refused"; why: PathRefusal }
  | { kind: "unreadable"; hint: UnreadableHint };

/** 경로 글자 수(코드포인트). */
const MAX_CHARS = 1000;
/** 조건 `[?…]`이 겹치는 수. */
const MAX_FILTER_DEPTH = 5;
/** 괄호가 겹치는 수(함수 괄호 포함). */
const MAX_PAREN_DEPTH = 32;
/** 고르기 `['a','b']` 하나의 항목 수. */
const MAX_LIST = 16;
/** 어느 쪽도 직접 적은 값이 아닌 비교(`@.a == @.b`) 수. */
const MAX_VALUE_COMPARES = 4;
/** 정규식(`match`·`search`) 수. */
const MAX_REGEXES = 4;

/** 번호와 자르기에 적는 정수. */
const INT = "(?:0|-?[1-9]\\d*)";
const BLANKS = "[ \\t\\r\\n]*";
const INDEX = new RegExp(`^${INT}$`);
const SLICE = new RegExp(
  `^(?:${INT}${BLANKS})?:${BLANKS}(?:${INT}${BLANKS})?(?::${BLANKS}(?:${INT})?)?$`,
);
/** 직접 적은 수는 JSON 숫자 모양이다. */
const NUMBER = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][-+]?\d+)?$/;
const TRAILING_BLANKS = /[ \t\r\n]+$/;

/** 조건에서 읽은 피연산자. `one` = 값 하나를 가리키는 경로, `value` = 값을 주는 함수. */
type Operand =
  | { type: "literal" }
  | { type: "relative"; one: boolean }
  | { type: "root"; one: boolean }
  | { type: "function"; value: boolean };

/** 대괄호 하나를 읽은 결과. `single` = 이름이나 번호 하나, `list` = 쉼표로 여러 개를 적은 고르기. */
interface Bracket {
  single: boolean;
  list: boolean;
}

/** 읽기를 그 자리에서 끝낸다. */
class Stop {
  why: PathRefusal | "Unreadable";
  constructor(why: PathRefusal | "Unreadable") {
    this.why = why;
  }
}

function stop(why: PathRefusal | "Unreadable"): never {
  throw new Stop(why);
}

const isBlank = (c: string) => /^[ \t\r\n]$/.test(c);
const isDigit = (c: string) => /^[0-9]$/.test(c);
const isNameFirst = (c: string) => /^[A-Za-z_]$/.test(c) || c.codePointAt(0)! >= 0x80;

/** 값 자리(비교의 양쪽, `length`·`match`·`search`의 첫 자리)에 올 수 있는가. */
function isValue(operand: Operand): boolean {
  switch (operand.type) {
    case "literal":
      return true;
    case "relative":
    case "root":
      return operand.one;
    case "function":
      return operand.value;
  }
}

class Checker {
  private readonly chars: string[];
  private next = 0;
  private filters = 0;
  private parens = 0;
  private descended = false;
  private listed = false;
  private compares = 0;
  private regexes = 0;
  /** 엔진의 규칙은 지키지만 라이브러리가 읽지 못하는 모양을 봤다. 끝까지 읽은 뒤에 낸다. */
  odd = false;
  /** 값 여러 개를 가리키는 `@` 경로를 견주는 자리에서 봤다. */
  manyCompared = false;

  constructor(chars: string[]) {
    this.chars = chars;
  }

  /** 경로 전체를 읽는다. 막힘이나 읽을 수 없는 문법이면 `Stop`을 던진다. */
  path(): void {
    this.eat("$");
    this.segments();
    if (this.peek() !== undefined) stop("Unreadable");
  }

  private peek(): string | undefined {
    return this.chars[this.next];
  }

  private at(c: string): boolean {
    return this.peek() === c;
  }

  private take(c: string): boolean {
    if (!this.at(c)) return false;
    this.next++;
    return true;
  }

  private eat(c: string): void {
    if (!this.take(c)) stop("Unreadable");
  }

  /** `accepts`에 맞는 글자를 이어서 읽는다. */
  private run(accepts: (c: string) => boolean): string {
    const from = this.next;
    while (this.next < this.chars.length && accepts(this.chars[this.next])) this.next++;
    return this.chars.slice(from, this.next).join("");
  }

  private blanks(): string {
    return this.run(isBlank);
  }

  private oddIf(broken: boolean): void {
    if (broken) this.odd = true;
  }

  /** 경로 조각들. 돌려주는 값 = 이름·번호만 있는가. */
  private segments(): boolean {
    let single = true;
    let afterList = false;
    for (;;) {
      const gap = this.blanks() !== "";
      if (this.take(".")) {
        if (this.take(".")) {
          // `..` 앞의 빈칸.
          this.oddIf(gap);
          if (this.filters > 0) stop("DescendInFilter");
          if (this.descended) stop("SecondDescend");
          if (afterList) stop("AfterList");
          this.descended = true;
          single = false;
          if (this.at("[")) {
            if (this.bracket().list) afterList = true;
            continue;
          }
        }
        if (this.take("*")) {
          if (afterList) stop("AfterList");
          single = false;
        } else {
          this.name();
        }
      } else if (this.at("[")) {
        const b = this.bracket();
        if (afterList && !b.single) stop("AfterList");
        afterList ||= b.list;
        single &&= b.single;
      } else {
        return single;
      }
    }
  }

  private name(): void {
    const first = this.peek();
    if (first === undefined || !isNameFirst(first)) stop("Unreadable");
    this.next++;
    this.run((c) => isNameFirst(c) || isDigit(c));
  }

  private bracket(): Bracket {
    this.eat("[");
    let single = true;
    let items = 0;
    for (;;) {
      this.blanks();
      const c = this.peek();
      if (c === undefined || c === "]") stop("Unreadable");
      items++;
      if (items > MAX_LIST) stop("LongList");
      if (items === 2) {
        if (this.listed) stop("SecondList");
        this.listed = true;
        single = false;
      }
      if (this.take("*")) {
        single = false;
      } else if (c === "'" || c === '"') {
        this.string();
      } else if (this.take("?")) {
        single = false;
        this.filters++;
        if (this.filters > MAX_FILTER_DEPTH) stop("FilterDepth");
        this.conditions();
        this.filters--;
      } else if (c === "-" || c === ":" || isDigit(c)) {
        if (this.indexOrSlice()) single = false;
      } else {
        stop("Unreadable");
      }
      this.blanks();
      if (this.take(",")) continue;
      this.eat("]");
      return { single, list: items > 1 };
    }
  }

  /** 번호나 자르기. 돌려주는 값 = 자르기인가. */
  private indexOrSlice(): boolean {
    const text = this.run((c) => c === "-" || c === ":" || isBlank(c) || isDigit(c)).replace(
      TRAILING_BLANKS,
      "",
    );
    const slice = text.includes(":");
    this.oddIf(!(slice ? SLICE : INDEX).test(text));
    this.oddIf((text.match(/\d+/g) ?? []).some((n) => Number(n) > Number.MAX_SAFE_INTEGER));
    return slice;
  }

  /** 따옴표 글자. 이스케이프를 풀 수 있어야 한다. */
  private string(): void {
    const quote = this.chars[this.next++];
    let json = '"';
    for (;;) {
      if (this.next >= this.chars.length) stop("Unreadable");
      const c = this.chars[this.next++];
      if (c === quote) break;
      if (c === "\\") {
        if (this.next >= this.chars.length) stop("Unreadable");
        const escaped = this.chars[this.next++];
        if (escaped === "'" && quote === "'") {
          json += "'";
          continue;
        }
        this.oddIf(escaped === '"' && quote === "'");
        if (escaped === "u") {
          // 앞쪽 대리 이스케이프의 첫 두 글자는 대문자여야 한다.
          const head = this.chars.slice(this.next, this.next + 2).join("");
          this.oddIf(/^d[89ab]$/i.test(head) && !/^D[89AB]$/.test(head));
        }
        json += "\\" + escaped;
      } else {
        json += c === '"' ? '\\"' : c;
      }
    }
    let value = "";
    try {
      value = JSON.parse(json + '"') as string;
    } catch {
      stop("Unreadable");
    }
    // 짝 없는 대리 문자.
    if (/\p{Surrogate}/u.test(value)) stop("Unreadable");
  }

  /** `&&`·`||`로 이은 조건들. */
  private conditions(): void {
    for (;;) {
      this.blanks();
      this.condition();
      this.blanks();
      const c = this.peek();
      if (c !== "&" && c !== "|") return;
      this.next++;
      this.eat(c);
    }
  }

  private open(): void {
    this.eat("(");
    this.parens++;
    if (this.parens > MAX_PAREN_DEPTH) stop("ParenDepth");
  }

  private close(): void {
    this.blanks();
    this.eat(")");
    this.parens--;
  }

  private condition(): void {
    const negated = this.take("!");
    this.blanks();
    if (this.at("(")) {
      this.open();
      this.conditions();
      this.close();
      return;
    }
    const left = this.operand();
    if (left.type === "root" && !left.one) stop("RootInFilter");
    // 견주지 않는 자리에는 직접 적은 값이나 값을 주는 함수를 홀로 둘 수 없다.
    const alone = () =>
      this.oddIf(left.type === "literal" || (left.type === "function" && left.value));
    if (negated) {
      alone();
      return;
    }
    this.blanks();
    if (this.take("=") || this.take("!")) {
      this.eat("=");
    } else if (this.take("<") || this.take(">")) {
      this.take("=");
    } else {
      alone();
      return;
    }
    this.blanks();
    const right = this.operand();
    if (left.type !== "literal" && right.type !== "literal") {
      this.compares++;
      if (this.compares > MAX_VALUE_COMPARES) stop("ManyCompares");
    }
    if (right.type === "root" && (!right.one || left.type === "root")) stop("RootInFilter");
    for (const side of [left, right]) {
      this.oddIf(!isValue(side));
      if (side.type === "relative" && !side.one) this.manyCompared = true;
    }
  }

  private operand(): Operand {
    const c = this.peek();
    if (c === undefined) stop("Unreadable");
    if (this.take("@")) return { type: "relative", one: this.segments() };
    if (this.take("$")) return { type: "root", one: this.segments() };
    if (c === "'" || c === '"') {
      this.string();
      return { type: "literal" };
    }
    if (c === "-" || isDigit(c)) {
      const text = this.run((d) => /^[-+.eE0-9]$/.test(d));
      this.oddIf(!NUMBER.test(text) || !Number.isFinite(Number(text)));
      return { type: "literal" };
    }
    if (/^[a-z]$/.test(c)) return this.word();
    return stop("Unreadable");
  }

  /** 함수의 첫 인자. */
  private argument(): Operand {
    this.open();
    this.blanks();
    const operand = this.operand();
    if (operand.type === "root") stop("RootInFilter");
    return operand;
  }

  /** `true`·`false`·`null`이나 함수 하나. */
  private word(): Operand {
    const word = this.run((c) => /^[a-z0-9_]$/.test(c));
    switch (word) {
      case "true":
      case "false":
      case "null":
        return { type: "literal" };
      case "length":
        this.oddIf(!isValue(this.argument()));
        break;
      case "count":
      case "value":
        this.oddIf(this.argument().type !== "relative");
        break;
      case "match":
      case "search": {
        this.oddIf(!isValue(this.argument()));
        this.blanks();
        this.eat(",");
        this.blanks();
        const c = this.peek();
        if (c === undefined || c === ")") stop("Unreadable");
        if (c !== "'" && c !== '"') stop("RegexNotLiteral");
        this.string();
        this.regexes++;
        if (this.regexes > MAX_REGEXES) stop("ManyRegexes");
        break;
      }
      default:
        stop("Unreadable");
    }
    this.close();
    return { type: "function", value: word !== "match" && word !== "search" };
  }
}

/** 읽을 수 없는 경로에 어떤 고치는 말을 붙일지. 위에서부터 먼저 맞는 것. */
function hintFor(path: string, manyCompared: boolean): UnreadableHint {
  if (!path.startsWith("$")) return "noDollar";
  if (manyCompared) return "manyCompared";
  const trimmed = path.replace(TRAILING_BLANKS, "");
  if (trimmed !== path && checkExtractPath(trimmed).kind === "ok") return "trailingBlank";
  return "other";
}

export function checkExtractPath(path: string): PathVerdict {
  const chars = [...path];
  if (chars.length > MAX_CHARS) return { kind: "refused", why: "TooLong" };
  const checker = new Checker(chars);
  try {
    checker.path();
  } catch (e) {
    if (!(e instanceof Stop)) throw e;
    if (e.why !== "Unreadable") return { kind: "refused", why: e.why };
    return { kind: "unreadable", hint: hintFor(path, checker.manyCompared) };
  }
  if (checker.odd || TRAILING_BLANKS.test(path)) {
    return { kind: "unreadable", hint: hintFor(path, checker.manyCompared) };
  }
  return { kind: "ok" };
}
