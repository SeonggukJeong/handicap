import { describe, expect, it } from "vitest";
import { addressKey } from "../mixAddress";

const full = (url: string, method = "GET") => addressKey(method, url).full;
const base = (url: string, method = "GET") => addressKey(method, url).base;

describe("addressKey", () => {
  it.each([
    ["{{base}}/odds", "{{base}}/odds/"],
    ["/bets/{{id}}", "/bets/{{bet_id}}"],
    ["/s?q={{w}}&type=a", "/s?type=a&q={{x}}"],
    ["/s?a=1&b=2", "/s?b=2&a=1"],
    ["/s?q={{w}}", "/s"],
    ["/s?a=1#top", "/s?a=1"],
    ["https://a.test/", "https://a.test"],
  ])("same_address: %s = %s", (a, b) => {
    expect(full(a)).toBe(full(b));
    expect(base(a)).toBe(base(b));
  });

  it("method_case_does_not_matter", () => {
    expect(addressKey("get", "/s")).toEqual(addressKey("GET", "/s"));
  });

  it("literal_query_splits_only_full", () => {
    expect(base("/s?type=horse")).toBe(base("/s?type=jockey"));
    expect(full("/s?type=horse")).not.toBe(full("/s?type=jockey"));
  });

  it.each([
    ["{{base}}/a", "{{admin_base}}/a"],
    ["https://a.test/x", "https://b.test/x"],
    ["/bets/{{id}}", "/bets/mine"],
  ])("different_address: %s ≠ %s", (a, b) => {
    expect(base(a)).not.toBe(base(b));
    expect(full(a)).not.toBe(full(b));
  });

  it("different_method", () => {
    expect(base("/a", "GET")).not.toBe(base("/a", "POST"));
    expect(full("/a", "GET")).not.toBe(full("/a", "POST"));
  });

  it("bare_token_item_is_a_variable", () => {
    expect(full("/s?{{qs}}")).toBe(full("/s"));
  });

  it("token_name_with_a_literal_value_stays", () => {
    expect(full("/s?{{k}}=1")).not.toBe(full("/s"));
  });

  it("question_mark_inside_a_token", () => {
    const url = "${HOST:-http://x/?a}/p?b=1";
    expect(addressKey("GET", url)).toEqual({
      base: "GET ${HOST:-http://x/?a}/p",
      full: "GET ${HOST:-http://x/?a}/p?b=1",
    });
  });

  it("separators_inside_a_token_in_the_query", () => {
    expect(full("/s?a=${X:-p&q=1}&b=2")).toBe(full("/s?b=2"));
  });

  it("scanning_tokens_gives_the_same_answer_as_the_regex", () => {
    let seed = 7;
    const next = (n: number) => {
      seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
      return Math.floor((seed / 2_147_483_648) * n);
    };
    const PARTS = ["{", "}", "$", "{{", "}}", "${", "/", "?", "#", "&", "=", "a", "b", "_", "://"];
    let withToken = 0;
    for (let i = 0; i < 40_000; i++) {
      const url = Array.from({ length: next(16) }, () => PARTS[next(PARTS.length)]).join("");
      if (regexHasToken(url)) withToken++;
      expect(addressKey("get", url), url).toEqual(regexAddressKey("get", url));
    }
    expect(withToken).toBeGreaterThan(4_000);
  });

  it("unclosed_braces_cost_no_more_than_their_length", () => {
    const time = (url: string) => {
      const start = performance.now();
      addressKey("GET", url);
      return performance.now() - start;
    };
    const plain = Math.max(1, time(`/x/${"a".repeat(40_000)}`));
    for (const open of ["{", "${"]) {
      expect(time(`/x/${open.repeat(40_000)}`), open).toBeLessThan(plain * 300);
    }
  });
});

// 토큰을 정규식으로 찾던 앞 구현 — 견줄 때만 쓴다.
const TOKEN = /\{\{[^}]*\}\}|\$\{[^}]*\}/g;
const regexMask = (s: string): string => s.replace(TOKEN, (t) => "_".repeat(t.length));
const regexHasToken = (s: string): boolean => regexMask(s) !== s;

function regexSplit(s: string, sep: string): string[] {
  let at = 0;
  return regexMask(s)
    .split(sep)
    .map((piece) => {
      const part = s.slice(at, at + piece.length);
      at += piece.length + sep.length;
      return part;
    });
}

function regexAddressKey(method: string, url: string) {
  const noFragment = regexSplit(url, "#")[0];
  const [head, ...rest] = regexSplit(noFragment, "?");
  const query = rest.join("?");
  const masked = regexMask(head);
  const scheme = /^[^/]*:\/\//.exec(masked);
  let prefixEnd = 0;
  if (scheme !== null || head.search(TOKEN) === 0) {
    const slash = masked.indexOf("/", scheme === null ? 0 : scheme[0].length);
    prefixEnd = slash < 0 ? head.length : slash;
  }
  const path = head.slice(prefixEnd).replace(TOKEN, "{}").replace(/\/$/, "");
  const items = regexSplit(query, "&")
    .filter((item) => {
      if (item === "") return false;
      const [name, ...value] = regexSplit(item, "=");
      return !regexHasToken(value.length === 0 ? name : value.join("="));
    })
    .sort();
  const base = `${method.toUpperCase()} ${head.slice(0, prefixEnd)}${path}`;
  return { base, full: items.length === 0 ? base : `${base}?${items.join("&")}` };
}
