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
});
