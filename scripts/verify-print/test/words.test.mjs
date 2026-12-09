import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { W } from "../src/words.mjs";

const koTs = readFileSync(new URL("../../../ui/src/i18n/ko.ts", import.meta.url), "utf8");

// ko.ts는 NBSP를   이스케이프로 적는다.
const inKo = (text) => koTs.includes(text.replaceAll(" ", "\\u00a0"));

test("plain words are in ko.ts as quoted strings", () => {
  const plain = {
    dash: W.dash,
    speedDash: W.speedDash,
    msUnderOne: W.msUnderOne,
    capSec: W.capSec,
    pctUnderTenth: W.pctUnderTenth,
    statCapped: W.statCapped,
    rpsUnit: W.rpsUnit,
  };
  for (const [name, text] of Object.entries(plain)) {
    assert.ok(inKo(`"${text}"`), `W.${name} = ${JSON.stringify(text)} not found in ko.ts`);
  }
});

test("function words keep ko.ts's template shape", () => {
  // 함수 꼴은 ko.ts에 적힌 템플릿 조각과 같은 모양으로 나와야 한다.
  assert.ok(koTs.includes("orMore: (s: string) => `${s} 이상`"));
  assert.equal(W.orMore("X"), "X 이상");
  assert.ok(koTs.includes("ms: (n: number) => `${n}ms`"));
  assert.equal(W.msUnit(9), "9ms");
  assert.ok(koTs.includes("sec: (v: string) => `${v}초`"));
  assert.equal(W.secUnit("0.01"), "0.01초");
  assert.ok(koTs.includes("us: (n: number) => `${n}µs`"));
  assert.equal(W.statUs(999), "999µs");
});
