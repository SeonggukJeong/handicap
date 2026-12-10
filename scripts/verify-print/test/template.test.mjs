import test from "node:test";
import assert from "node:assert/strict";
import { tpl, splitTpl } from "../src/template.mjs";
import { W } from "../src/words.mjs";

test("tpl: 칸은 차례대로 캡처 그룹, 고정 글자는 이스케이프", () => {
  const re = tpl((a, b) => W.sentSlow("c (1)", a, b), [".+?", ".+?"]);
  const m = re.exec("'c (1)'(은)는 느립니다 (95% 응답 43ms, 기준 1ms)");
  assert.deepEqual(m.slice(1), ["43ms", "1ms"]);
  assert.equal(re.exec("'c 1'(은)는 느립니다 (95% 응답 43ms, 기준 1ms)"), null);
});

test("tpl: 이름 속 \\u0001<숫자>\\u0001은 칸이 아니라 글자다", () => {
  for (const name of ["\u00010\u0001", "\u00011\u0001", "\u0001", "a\u00019\u0001b"]) {
    const re = tpl((p) => W.sentScattered(name, p), ["\\d+"]);
    assert.equal(re.exec("오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '7' 49%)."), null, JSON.stringify(name));
    const m = re.exec(`오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '${name}' 49%).`);
    assert.deepEqual(m?.slice(1), ["49"], JSON.stringify(name));
  }
});

test("splitTpl: 칸 앞·뒤 고정 글자, 글 속 \\u0001은 자르는 자리가 아니다", () => {
  assert.deepEqual(splitTpl((x) => W.remainderLine(3, x)), { head: "나머지 3개 단계: ", tail: " (전체 목록은 표준판)" });
  assert.deepEqual(splitTpl((x) => W.foldNote("a\u0001b", x)), { head: "※ a\u0001b: ", tail: "" });
});
