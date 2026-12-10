import test from "node:test";
import assert from "node:assert/strict";
import { josa } from "../src/josa.mjs";

test("josa_table", () => {
  assert.equal(josa("0.04초", "으로/로"), "로"); // 받침 없는 한글
  assert.equal(josa("처리량", "은/는"), "은"); // 받침 있는 한글
  assert.equal(josa("오류율", "은/는"), "은"); // ㄹ 받침 + 은/는
  assert.equal(josa("1명", "으로/로"), "으로");
  assert.equal(josa("2개", "으로/로"), "로");
  assert.equal(josa("5ms", "으로/로"), "로"); // ms = 밀리초
  assert.equal(josa("10.0%", "으로/로"), "로"); // % = 퍼센트
  assert.equal(josa("1", "으로/로"), "로"); // 일(ㄹ 받침) + 으로/로
  assert.equal(josa("3", "으로/로"), "으로"); // 삼
  assert.equal(josa("7", "이/가"), "이"); // 칠
  assert.equal(josa("2", "이/가"), "가"); // 이
  assert.equal(josa("사용자", "이/가"), "가");
  assert.equal(josa("슬롯", "이/가"), "이");
  assert.equal(josa("abc", "으로/로"), "(으)로"); // 모르는 끝소리
  assert.equal(josa("", "은/는"), "(은)는");
  assert.equal(josa("3)", "으로/로"), "으로"); // 닫는 괄호는 건너뛴다
});
