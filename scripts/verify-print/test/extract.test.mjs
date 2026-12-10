import { test } from "node:test";
import assert from "node:assert/strict";
import { allowedBy } from "../src/extract.mjs";

test("allowedBy: only the controller's own origin, plus data:/blob:/about:", () => {
  const ok = allowedBy("http://127.0.0.1:8123");
  assert.equal(ok("http://127.0.0.1:8123/runs/x/print"), true);
  assert.equal(ok("http://127.0.0.1:8124/x"), false);
  assert.equal(ok("http://localhost:8123/x"), false);
  assert.equal(ok("https://127.0.0.1:8123/x"), false);
  assert.equal(ok("http://example.com/x"), false);
  assert.equal(ok("http://127.0.0.1/x"), false);
  assert.equal(ok("not a url"), false);
  for (const u of ["data:text/plain,a", "blob:http://127.0.0.1:8123/uuid", "about:blank"]) assert.equal(ok(u), true, u);
});
