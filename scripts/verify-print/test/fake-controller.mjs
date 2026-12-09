// 테스트용 가짜 컨트롤러. 사용법은 spawn.test.mjs 참고.
import fs from "node:fs";
import http from "node:http";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const mode = process.env.FAKE_MODE ?? "";

if (mode === "sleeper" || mode === "sleeper-deaf") {
  if (mode === "sleeper-deaf") process.on("SIGTERM", () => {});
  setInterval(() => {}, 1000);
} else {
  if (process.env.FAKE_LOG) fs.appendFileSync(process.env.FAKE_LOG, "started\n");
  if (mode === "die") process.exit(1);
  if (mode === "die-on-go") {
    setInterval(() => {
      if (fs.existsSync(process.env.FAKE_GO)) process.exit(1);
    }, 10);
  } else if (mode === "hang") {
    setInterval(() => {}, 1000);
  } else {
    let body = "ok";
    if (mode === "child" || mode === "orphan") {
      const kid = spawn(process.execPath, [fileURLToPath(import.meta.url), ...process.argv.slice(2)], {
        stdio: "ignore",
        env: { ...process.env, FAKE_MODE: mode === "orphan" ? "sleeper-deaf" : "sleeper", FAKE_LOG: "" },
      });
      kid.unref();
      body = String(kid.pid);
    }
    if (mode === "orphan") process.on("SIGTERM", () => process.exit(0));
    const i = process.argv.indexOf("--rest");
    const port = Number(process.argv[i + 1].split(":").pop());
    http
      .createServer((req, res) => {
        if (req.url === "/api/health") {
          res.writeHead(200, { "content-type": "text/plain" });
          res.end(body);
        } else {
          res.writeHead(404).end();
        }
      })
      .listen(port, "127.0.0.1");
  }
}
