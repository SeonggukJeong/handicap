// 컨트롤러·검증 도구를 띄우고 내리는 층. 내리기 규칙은 withCleanup 아래에 있다.
import net from "node:net";
import readline from "node:readline";
import { spawn } from "node:child_process";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.once("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const { port } = srv.address();
      srv.close((err) => (err ? reject(err) : resolve(port)));
    });
  });
}

function groupAlive(pid) {
  try {
    process.kill(-pid, 0);
    return true;
  } catch (e) {
    return e.code === "EPERM";
  }
}

function signalGroup(pid, sig) {
  try {
    process.kill(-pid, sig);
  } catch {
    // 신호가 가지 못한 경우(무리가 없거나 EPERM)는 뒤따르는 기다림이 판정한다: 무리가 남아 있으면 「프로세스를 내리지 못함」을 던진다.
  }
}

async function waitGroupGone(pid, ms) {
  const end = Date.now() + ms;
  while (groupAlive(pid)) {
    if (Date.now() >= end) return false;
    await sleep(100);
  }
  return true;
}

// 무리 전체를 내린다: SIGTERM, 3초 뒤에도 남으면 SIGKILL, 5초 더. 여러 번 불러도 한 번만 돈다.
function groupStopper(pid) {
  let running = null;
  return () => {
    running ??= (async () => {
      if (pid === undefined) return;
      signalGroup(pid, "SIGTERM");
      if (await waitGroupGone(pid, 3000)) return;
      signalGroup(pid, "SIGKILL");
      if (!(await waitGroupGone(pid, 5000))) throw new Error("프로세스를 내리지 못함");
    })();
    return running;
  };
}

function exitedOf(child) {
  return child.exitCode !== null || child.signalCode !== null;
}

async function healthy(base) {
  try {
    const res = await fetch(base + "/api/health", { signal: AbortSignal.timeout(1000), redirect: "error" });
    await res.body?.cancel();
    return res.status === 200;
  } catch {
    return false;
  }
}

async function twoPorts() {
  const a = await freePort();
  let b = await freePort();
  while (b === a) b = await freePort();
  return [a, b];
}

export async function startController({
  bin,
  preArgs = [],
  workerBin,
  uiDir,
  dbDir,
  env,
  pickPorts = twoPorts,
  settleMs = 200,
  timeoutMs = 30000,
  tries = 3,
  scope,
}) {
  if (process.platform === "win32") throw new Error("Windows에서는 지원하지 않음");
  for (let attempt = 1; attempt <= tries; attempt++) {
    const [restPort, grpcPort] = await pickPorts();
    const base = `http://127.0.0.1:${restPort}`;
    if (scope?.closed) throw new Error("끊김");
    const child = spawn(
      bin,
      [
        ...preArgs,
        "--db",
        `${dbDir}/verify-print.db`,
        "--rest",
        `127.0.0.1:${restPort}`,
        "--grpc",
        `127.0.0.1:${grpcPort}`,
        "--worker-bin",
        workerBin,
        "--ui-dir",
        uiDir,
      ],
      { detached: true, stdio: "ignore", env: { ...process.env, ...env } },
    );
    child.on("error", () => {});
    const stop = groupStopper(child.pid);
    scope?.register(stop);

    const deadline = Date.now() + timeoutMs;
    let ready = false;
    while (!exitedOf(child) && Date.now() < deadline) {
      if (await healthy(base)) {
        await sleep(settleMs);
        if (exitedOf(child)) break;
        if (await healthy(base)) {
          ready = true;
          break;
        }
      } else {
        await sleep(200);
      }
    }
    if (ready) return { base, stop };

    const died = exitedOf(child);
    await stop();
    if (!died) throw new Error("컨트롤러를 띄우지 못함");
  }
  throw new Error("컨트롤러를 띄우지 못함");
}

/** 검증 도구의 줄에서 「보고서:」 줄을 버리고, 띄운 주소와 이 PC의 폴더 경로(paths)를 고정 낱말로 바꾼다. 긴 경로부터 바꾼다. */
export function filterVerifyLine(line, base, paths = []) {
  if (line.startsWith("보고서: ")) return null;
  let out = line.split(base).join("(띄운 컨트롤러)");
  for (const p of [...paths].filter((x) => x).sort((a, b) => b.length - a.length)) out = out.split(p).join("(결과 폴더)");
  return out;
}

const SUMMARY = /^\d+ \/ \d+ 항목 일치, 실행 실패 \d+건/;

export async function runVerify({ bin, preArgs = [], env, base, outDir, only, scope, hide = [] }) {
  if (scope?.closed) throw new Error("끊김");
  const args = [...preArgs, "--controller", base, "--suite", "print", "--out", outDir];
  if (only) args.push("--only", only);
  const child = spawn(bin, args, {
    detached: true,
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, ...env },
  });
  let exitedFlag = false;
  const exited = new Promise((resolve) => child.once("exit", () => resolve()));
  child.once("exit", () => {
    exitedFlag = true;
  });
  let stopping = null;
  const stop = () => {
    stopping ??= (async () => {
      if (exitedFlag || child.pid === undefined) return;
      child.kill("SIGINT");
      let timer;
      const done = await Promise.race([
        exited.then(() => true),
        new Promise((r) => {
          timer = setTimeout(() => r(false), 90000);
        }),
      ]);
      clearTimeout(timer);
      if (!done) {
        child.kill("SIGKILL");
        await exited;
      }
    })();
    return stopping;
  };
  scope?.register(stop);

  let summaryLine = null;
  const lines = [];
  for (const stream of [child.stdout, child.stderr]) {
    const rl = readline.createInterface({ input: stream });
    lines.push(
      new Promise((resolve) => {
        rl.on("line", (raw) => {
          const line = filterVerifyLine(raw, base, [outDir, ...hide]);
          if (line === null) return;
          if (SUMMARY.test(line)) summaryLine = line;
          process.stderr.write(line + "\n");
        });
        rl.on("close", resolve);
      }),
    );
  }
  const code = await new Promise((resolve, reject) => {
    child.on("error", () => reject(new Error("검증 도구를 띄우지 못함")));
    child.once("close", (c) => resolve(c ?? 2));
  });
  await Promise.all(lines);
  return { code, summaryLine };
}

export async function withCleanup(fn, exit = process.exit, { graceMs = 10000 } = {}) {
  const stops = [];
  const late = [];
  let closed = false;
  let signalled = false;
  let stopError = null;
  let down = null;

  const runStop = async (stop) => {
    try {
      await stop();
    } catch (e) {
      stopError ??= e;
    }
  };
  const startDown = () => {
    closed = true;
    down ??= (async () => {
      while (stops.length > 0) await runStop(stops.pop());
    })();
    return down;
  };
  const drainLate = async () => {
    let n;
    do {
      n = late.length;
      await Promise.all(late);
    } while (late.length !== n);
  };
  const scope = {
    register(stop) {
      if (closed) late.push(runStop(stop));
      else stops.push(stop);
    },
    get closed() {
      return closed;
    },
  };

  let onSignal;
  const signalSeen = new Promise((resolve) => {
    onSignal = () => {
      signalled = true;
      startDown();
      resolve();
    };
  });
  process.on("SIGINT", onSignal);
  process.on("SIGTERM", onSignal);
  process.on("SIGHUP", onSignal);
  const removeListeners = () => {
    process.off("SIGINT", onSignal);
    process.off("SIGTERM", onSignal);
    process.off("SIGHUP", onSignal);
  };

  const fnDone = (async () => fn(scope))().then(
    (value) => {
      startDown();
      return { ok: true, value };
    },
    (error) => {
      startDown();
      return { ok: false, error };
    },
  );

  const first = await Promise.race([fnDone, signalSeen]);
  await startDown();
  await drainLate();

  if (signalled) {
    let timer;
    await Promise.race([fnDone, new Promise((r) => (timer = setTimeout(r, graceMs)))]);
    clearTimeout(timer);
    await drainLate();
    removeListeners();
    exit(130);
    return new Promise(() => {});
  }

  removeListeners();
  const result = first;
  if (!result.ok) throw result.error;
  if (stopError) throw stopError;
  return result.value;
}
