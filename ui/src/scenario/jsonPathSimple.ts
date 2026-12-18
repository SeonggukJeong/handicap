/**
 * 엔진 `extract::jsonpath_is_simple`의 이식 — 반복 평가해도 안전한 작은 JSON 경로 문법만 참.
 * 공백 없음:
 *
 *   path    := '$' segment*            (경로 전체에 '..'는 한 번까지)
 *   segment := '.' name | '.*' | '[' bracket ']' | '..' (name | '*' | '[' bracket ']')
 *   bracket := quoted | '-'? digit+ | '*'
 *   quoted  := '…' 또는 "…" 하나, 역슬래시 escape (선택 목록 없음)
 *   name    := (ALPHA | '_' | >= U+0080) (ALPHA | '_' | DIGIT | >= U+0080)*
 *
 * 글자 단위는 코드포인트(엔진 `chars()`와 같다). 어휘만 본다 — escape 유효성(`jsonpath_is_valid`)은
 * 서버가 본다. 같은 답은 공용 픽스처 `testdata/jsonpath_simple_cases.json`이 묶는다.
 */
export function jsonPathIsSimple(path: string): boolean {
  const cs = [...path];
  let i = 0;
  const next = (): string | undefined => cs[i++];
  const peek = (): string | undefined => cs[i];
  if (next() !== "$") return false;
  let descended = false;
  for (let c = next(); c !== undefined; c = next()) {
    let ok: boolean;
    if (c === "." && peek() === ".") {
      next();
      if (descended) return false;
      descended = true;
      const d = next();
      if (d === "*") ok = true;
      else if (d === "[") ok = simpleBracket();
      else if (d !== undefined) ok = simpleName(d);
      else ok = false;
    } else if (c === ".") {
      const d = next();
      if (d === "*") ok = true;
      else if (d !== undefined) ok = simpleName(d);
      else ok = false;
    } else if (c === "[") {
      ok = simpleBracket();
    } else {
      ok = false;
    }
    if (!ok) return false;
  }
  return true;

  function simpleName(first: string): boolean {
    if (!isNameFirst(first)) return false;
    for (let p = peek(); p !== undefined && (isNameFirst(p) || isAsciiDigit(p)); p = peek()) next();
    return true;
  }

  function simpleBracket(): boolean {
    const c = next();
    if (c === "*") {
      // 별표 하나
    } else if (c === "'" || c === '"') {
      for (;;) {
        const d = next();
        if (d === undefined) return false;
        if (d === "\\") {
          if (next() === undefined) return false;
        } else if (d === c) {
          break;
        }
      }
    } else if (c !== undefined && (c === "-" || isAsciiDigit(c))) {
      let digits = c === "-" ? 0 : 1;
      for (let p = peek(); p !== undefined && isAsciiDigit(p); p = peek()) {
        next();
        digits += 1;
      }
      if (digits === 0) return false;
    } else {
      return false;
    }
    return next() === "]";
  }
}

function isAsciiDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}

function isNameFirst(c: string): boolean {
  const cp = c.codePointAt(0) ?? 0;
  return (c >= "a" && c <= "z") || (c >= "A" && c <= "Z") || c === "_" || cp >= 0x80;
}
