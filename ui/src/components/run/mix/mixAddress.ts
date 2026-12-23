// 요청 줄을 묶을 때의 주소 비교 열쇠 (spec R8).

export type AddressKey = { base: string; full: string }; // base = `?` 앞까지, full = 뒤까지

/** `{{…}}`와 `${…}`의 자리. `…`에 `}`는 없다. 한 번 훑는다 — 다음 `}`의 자리를 들고 다닌다. */
function tokensOf(s: string): { from: number; to: number }[] {
  const found: { from: number; to: number }[] = [];
  let close = -1;
  for (let at = 0; at < s.length; at++) {
    const double = s.startsWith("{{", at);
    if (!double && !s.startsWith("${", at)) continue;
    if (close < at + 2) close = s.indexOf("}", at + 2);
    if (close < 0) break;
    if (double && s[close + 1] !== "}") continue;
    const to = close + (double ? 2 : 1);
    found.push({ from: at, to });
    at = to - 1;
  }
  return found;
}

function replaceTokens(s: string, by: (length: number) => string): string {
  let out = "";
  let at = 0;
  for (const { from, to } of tokensOf(s)) {
    out += s.slice(at, from) + by(to - from);
    at = to;
  }
  return out + s.slice(at);
}

/** 토큰을 같은 길이의 `_`로 덮는다 — 토큰 안의 `/?#&=`를 구분 글자로 보지 않으려고. */
const mask = (s: string): string => replaceTokens(s, (n) => "_".repeat(n));

const hasToken = (s: string): boolean => tokensOf(s).length > 0;

/** 토큰 밖의 `sep`에서 모두 가른다. */
function splitOutsideTokens(s: string, sep: string): string[] {
  let at = 0;
  return mask(s)
    .split(sep)
    .map((piece) => {
      const part = s.slice(at, at + piece.length);
      at += piece.length + sep.length;
      return part;
    });
}

export function addressKey(method: string, url: string): AddressKey {
  const noFragment = splitOutsideTokens(url, "#")[0];
  const [head, ...rest] = splitOutsideTokens(noFragment, "?");
  const query = rest.join("?");

  // 서버 앞부분은 적은 글자 그대로. `scheme://…`이나 토큰으로 시작하면 그다음 첫 `/` 앞까지.
  const masked = mask(head);
  const scheme = /^[^/]*:\/\//.exec(masked);
  let prefixEnd = 0;
  if (scheme !== null || tokensOf(head)[0]?.from === 0) {
    const slash = masked.indexOf("/", scheme === null ? 0 : scheme[0].length);
    prefixEnd = slash < 0 ? head.length : slash;
  }
  const path = replaceTokens(head.slice(prefixEnd), () => "{}").replace(/\/$/, "");

  const items = splitOutsideTokens(query, "&")
    .filter((item) => {
      if (item === "") return false;
      const [name, ...value] = splitOutsideTokens(item, "=");
      return !hasToken(value.length === 0 ? name : value.join("="));
    })
    .sort();

  const base = `${method.toUpperCase()} ${head.slice(0, prefixEnd)}${path}`;
  return { base, full: items.length === 0 ? base : `${base}?${items.join("&")}` };
}
