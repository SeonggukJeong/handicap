import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import http from "node:http";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { freePort, startController, runVerify, filterVerifyLine, withCleanup } from "../src/spawn.mjs";

const FAKE = fileURLToPath(new URL("./fake-controller.mjs", import.meta.url));

function fake(env = {}) {
  return { bin: process.execPath, preArgs: [FAKE, `--vp-run=${process.pid}-`], workerBin: "w", uiDir: "u", dbDir: os.tmpdir(), env };
}

function leftovers() {
  try {
    const out = execFileSync("pgrep", ["-f", `fake-controller.mjs --vp-run=${process.pid}-`], { encoding: "utf8" });
    return out.split("\n").filter((l) => l.trim() !== "").length;
  } catch (e) {
    if (e.status === 1) return 0;
    throw e;
  }
}

function tmpFile() {
  const f = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "vp-spawn-")), "log");
  fs.writeFileSync(f, "");
  return f;
}

async function waitFor(cond, ms = 10000) {
  const end = Date.now() + ms;
  while (!cond()) {
    if (Date.now() > end) assert.fail("기다린 조건이 오지 않음");
    await new Promise((r) => setTimeout(r, 20));
  }
}

const logged = (f) => fs.readFileSync(f, "utf8") === "started\n";

test("startController waits for health and stop() ends the process", async () => {
  const c = await startController(fake());
  assert.equal((await fetch(c.base + "/api/health")).status, 200);
  await c.stop();
  await assert.rejects(fetch(c.base + "/api/health"));
});

test("child_exits_early: retries then gives a path-free error", async () => {
  const log = tmpFile();
  await assert.rejects(
    startController(fake({ FAKE_MODE: "die", FAKE_LOG: log })),
    (e) => e.message === "컨트롤러를 띄우지 못함",
  );
  assert.equal(fs.readFileSync(log, "utf8"), "started\n".repeat(3));
});

test("hang times out", async () => {
  await assert.rejects(startController({ ...fake({ FAKE_MODE: "hang" }), timeoutMs: 500, tries: 1 }));
  assert.equal(leftovers(), 0);
});

test("hang with default tries is not retried", async () => {
  const log = tmpFile();
  await assert.rejects(
    startController({ ...fake({ FAKE_MODE: "hang", FAKE_LOG: log }), timeoutMs: 500 }),
    (e) => e.message === "컨트롤러를 띄우지 못함",
  );
  assert.equal(fs.readFileSync(log, "utf8"), "started\n");
  assert.equal(leftovers(), 0);
});

// 다른 프로세스가 컨트롤러 포트에서 응답하는 자리. 요청마다 handler(번호, res)가 답한다.
async function withImpostor(handler, body) {
  let n = 0;
  const srv = http.createServer((req, res) => handler(++n, res));
  await new Promise((r) => srv.listen(0, "127.0.0.1", r));
  try {
    await body(srv.address().port);
  } finally {
    await new Promise((r) => {
      srv.close(r);
      srv.closeAllConnections();
    });
  }
}

test("a 200 from another listener does not count when our child dies after it", async () => {
  const go = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "vp-go-")), "go");
  await withImpostor(
    (n, res) => res.writeHead(200).end("ok", () => n === 1 && fs.writeFileSync(go, "")),
    async (taken) => {
      await assert.rejects(
        startController({
          ...fake({ FAKE_MODE: "die-on-go", FAKE_GO: go }),
          tries: 1,
          settleMs: 1500,
          pickPorts: async () => [taken, await freePort()],
        }),
        (e) => e.message === "컨트롤러를 띄우지 못함",
      );
    },
  );
  assert.equal(leftovers(), 0);
});

test("a first 200 without a second one does not make a live child ready", async () => {
  await withImpostor(
    (n, res) => res.writeHead(n === 1 ? 200 : 503).end(),
    async (taken) => {
      await assert.rejects(
        startController({
          ...fake({ FAKE_MODE: "hang" }),
          tries: 1,
          timeoutMs: 1500,
          pickPorts: async () => [taken, await freePort()],
        }),
        (e) => e.message === "컨트롤러를 띄우지 못함",
      );
    },
  );
  assert.equal(leftovers(), 0);
});

test("stop() also ends the controller's own children", async () => {
  const c = await startController(fake({ FAKE_MODE: "child" }));
  const pid = Number(await (await fetch(c.base + "/api/health")).text());
  await c.stop();
  assert.throws(() => process.kill(pid, 0));
});

test("stop() kills children that outlive the controller", async () => {
  const c = await startController(fake({ FAKE_MODE: "orphan" }));
  const pid = Number(await (await fetch(c.base + "/api/health")).text());
  await c.stop();
  assert.throws(() => process.kill(pid, 0));
});

test("stop() can be called twice", async () => {
  const c = await startController(fake());
  await c.stop();
  await c.stop();
});

test("filterVerifyLine hides the address and drops the report-path line", () => {
  assert.equal(
    filterVerifyLine("붙을 대상: http://127.0.0.1:5555 — 시나리오를", "http://127.0.0.1:5555"),
    "붙을 대상: (띄운 컨트롤러) — 시나리오를",
  );
  assert.equal(filterVerifyLine("보고서: /Users/x/out/report.html", "http://127.0.0.1:5555"), null);
  assert.equal(filterVerifyLine("steps … 일치", "http://127.0.0.1:5555"), "steps … 일치");
});

test("cleanup_on_error: withCleanup runs stops in reverse when fn throws", async () => {
  const order = [];
  await assert.rejects(
    withCleanup(async ({ register: reg }) => {
      reg(() => order.push(1));
      reg(() => order.push(2));
      throw new Error("x");
    }),
  );
  assert.deepEqual(order, [2, 1]);
});

test("withCleanup awaits each stop before the next", async () => {
  const order = [];
  await withCleanup(async ({ register: reg }) => {
    reg(() => order.push("controller"));
    reg(async () => {
      await new Promise((r) => setTimeout(r, 50));
      order.push("verify");
    });
  });
  assert.deepEqual(order, ["verify", "controller"]);
});

test("signal wins: stops run once in reverse and exit is 130 even if fn then returns", async () => {
  const order = [];
  const exits = [];
  let release;
  const p = withCleanup(
    async ({ register: reg }) => {
      reg(() => order.push("controller"));
      reg(async () => {
        await new Promise((r) => setTimeout(r, 50));
        order.push("verify");
        release();
      });
      await new Promise((r) => {
        release = r;
      });
      return 2;
    },
    (code) => exits.push(code),
  );
  let settled = false;
  p.then(
    () => {
      settled = true;
    },
    () => {
      settled = true;
    },
  );
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(order, ["verify", "controller"]);
  assert.deepEqual(exits, [130]);
  assert.equal(settled, false);
});

test("withCleanup removes its signal listeners on the normal path", async () => {
  const before = process.listenerCount("SIGINT");
  const beforeTerm = process.listenerCount("SIGTERM");
  await withCleanup(async () => 1);
  await assert.rejects(
    withCleanup(async () => {
      throw new Error("x");
    }),
  );
  assert.equal(process.listenerCount("SIGINT"), before);
  assert.equal(process.listenerCount("SIGTERM"), beforeTerm);
});

test("SIGINT while the controller is still starting leaves nothing behind", async () => {
  const exits = [];
  const log = tmpFile();
  void withCleanup(
    async (scope) => {
      await startController({ ...fake({ FAKE_MODE: "hang", FAKE_LOG: log }), timeoutMs: 20000, tries: 1, scope });
    },
    (code) => exits.push(code),
  );
  await waitFor(() => logged(log));
  process.emit("SIGINT");
  await waitFor(() => exits.length > 0);
  await new Promise((r) => setTimeout(r, 500));
  assert.deepEqual(exits, [130]);
  assert.equal(leftovers(), 0);
});

test("no respawn after a signal", async () => {
  const log = tmpFile();
  const exits = [];
  let regs = 0;
  void withCleanup(
    async (scope) => {
      const counted = {
        get closed() {
          return scope.closed;
        },
        register(stop) {
          regs++;
          scope.register(stop);
        },
      };
      await startController({ ...fake({ FAKE_MODE: "hang", FAKE_LOG: log }), timeoutMs: 20000, scope: counted });
    },
    (code) => exits.push(code),
  );
  await waitFor(() => logged(log));
  process.emit("SIGINT");
  await waitFor(() => exits.length > 0);
  await new Promise((r) => setTimeout(r, 500));
  assert.equal(regs, 1);
  assert.equal(fs.readFileSync(log, "utf8"), "started\n");
  assert.deepEqual(exits, [130]);
  assert.equal(leftovers(), 0);
});

test("closed scope: nothing is spawned", async () => {
  const log = tmpFile();
  const closed = {
    closed: true,
    register() {
      assert.fail("등록까지 오면 안 된다");
    },
  };
  await assert.rejects(startController({ ...fake({ FAKE_LOG: log }), scope: closed }), (e) => e.message === "끊김");
  assert.equal(fs.readFileSync(log, "utf8"), "");
  await assert.rejects(
    runVerify({ bin: "/nonexistent/handicap-verify", base: "http://127.0.0.1:1", outDir: "x", scope: closed }),
    (e) => e.message === "끊김",
  );
});

test("late register is stopped at once and exit waits for it", async () => {
  const seq = [];
  let go;
  void withCleanup(
    async ({ register }) => {
      await new Promise((r) => {
        go = r;
      });
      register(async () => {
        await new Promise((r) => setTimeout(r, 50));
        seq.push("late");
      });
    },
    () => seq.push("exit"),
  );
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 50));
  go();
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(seq, ["late", "exit"]);
});

test("fn that never settles: exit after graceMs", async () => {
  const exits = [];
  const t0 = Date.now();
  let at;
  void withCleanup(
    () => new Promise(() => {}),
    (code) => {
      exits.push(code);
      at = Date.now() - t0;
    },
    { graceMs: 200 },
  );
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 600));
  assert.deepEqual(exits, [130]);
  assert.ok(at >= 200);
});

test("a second signal does not run the stops again", async () => {
  const order = [];
  const exits = [];
  void withCleanup(
    async ({ register }) => {
      register(async () => {
        await new Promise((r) => setTimeout(r, 100));
        order.push("stop");
      });
      await new Promise(() => {});
    },
    (code) => exits.push(code),
    { graceMs: 50 },
  );
  process.emit("SIGINT");
  process.emit("SIGINT");
  await new Promise((r) => setTimeout(r, 500));
  assert.deepEqual(order, ["stop"]);
  assert.deepEqual(exits, [130]);
});

test("runVerify filters output, finds the summary line and stop() sends SIGINT", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vp-verify-"));
  const script = path.join(dir, "v.mjs");
  fs.writeFileSync(
    script,
    [
      'import fs from "node:fs";',
      'const base = process.argv[process.argv.indexOf("--controller") + 1];',
      "console.error(`붙을 대상: ${base} — x`);",
      'console.log("3 / 4 항목 일치, 실행 실패 0건");',
      'console.log("보고서: /some/where/report.html");',
      'if (process.env.V_WAIT) { process.on("SIGINT", () => process.exit(7)); setInterval(() => {}, 1000); fs.writeFileSync(process.env.V_WAIT, "ready"); }',
    ].join("\n"),
  );
  const r = await runVerify({
    bin: process.execPath,
    preArgs: [script],
    base: "http://127.0.0.1:1",
    outDir: dir,
    only: "a",
  });
  assert.deepEqual(r, { code: 0, summaryLine: "3 / 4 항목 일치, 실행 실패 0건" });

  const readyFile = path.join(dir, "ready");
  let stopFn;
  const scope = {
    closed: false,
    register(s) {
      stopFn = s;
    },
  };
  const running = runVerify({
    bin: process.execPath,
    preArgs: [script],
    env: { V_WAIT: readyFile },
    base: "http://127.0.0.1:1",
    outDir: dir,
    scope,
  });
  await waitFor(() => fs.existsSync(readyFile));
  await stopFn();
  assert.equal((await running).code, 7);
});

test("freePort gives a loopback port", async () => {
  const p = await freePort();
  assert.ok(p > 1024 && p < 65536);
});

test("filterVerifyLine hides the out dir and other local paths, longest first", () => {
  const base = "http://127.0.0.1:5555";
  const out = "/Users/x/out/measure";
  const tmp = "/tmp/verify-print-abc";
  assert.equal(filterVerifyLine(`결과를 쓰지 못함: ${out}/raw.json (권한)`, base, [out]), "결과를 쓰지 못함: (결과 폴더)/raw.json (권한)");
  assert.equal(filterVerifyLine(`${tmp}/a ${out}/b ${base}`, base, [tmp, out]), "(결과 폴더)/a (결과 폴더)/b (띄운 컨트롤러)");
  assert.equal(filterVerifyLine(`/Users/x/out/other ${out}`, base, ["/Users/x/out", out]), "(결과 폴더)/other (결과 폴더)");
  assert.equal(filterVerifyLine(`보고서: ${out}/report.html`, base, [out]), null);
  assert.equal(filterVerifyLine("붙을 대상: http://127.0.0.1:5555", base, [out]), "붙을 대상: (띄운 컨트롤러)");
});

test("withCleanup also handles SIGHUP like SIGTERM and removes its listener", async () => {
  const before = process.listenerCount("SIGHUP");
  const order = [];
  const exits = [];
  withCleanup(
    async (scope) => {
      scope.register(() => order.push("stop"));
      await new Promise((r) => setTimeout(r, 5000));
    },
    (c) => exits.push(c),
    { graceMs: 50 },
  );
  await new Promise((r) => setTimeout(r, 50));
  assert.equal(process.listenerCount("SIGHUP"), before + 1);
  process.emit("SIGHUP");
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(order, ["stop"]);
  assert.deepEqual(exits, [130]);
  assert.equal(process.listenerCount("SIGHUP"), before);
});
