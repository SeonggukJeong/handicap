#!/usr/bin/env python3
"""A2 Task 8 driver: one run against local responders. Polls GET /api/runs/{id} every 0.5 s and logs
worker_health_live; after the run saves report.worker_health and /worker-health/seconds (hostnames redacted).

usage: a2_run.py --name idle --vus 2 --think-ms 200 --seconds 30 --rest 18299 --resp-ports 19990 --out <dir>
Loopback only. Prints JSON lines on stdout.
"""
import argparse, json, os, time, urllib.parse, urllib.request

p = argparse.ArgumentParser()
p.add_argument("--name", required=True)
p.add_argument("--vus", type=int, required=True)
p.add_argument("--think-ms", type=int, default=0)
p.add_argument("--seconds", type=int, required=True)
p.add_argument("--rest", type=int, required=True)
p.add_argument("--resp-ports", required=True)
p.add_argument("--out", required=True)
a = p.parse_args()
base = f"http://127.0.0.1:{a.rest}"
REDACT = "<호스트>"


def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(base + path, data=data, method=method,
                                 headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode())


def redact(o):
    if isinstance(o, dict):
        return {k: (REDACT if k == "hostname" and isinstance(v, str) else redact(v)) for k, v in o.items()}
    if isinstance(o, list):
        return [redact(x) for x in o]
    return o


ports = [int(x) for x in a.resp_ports.split(",")]
lines = ["version: 1", f"name: a2-{a.name}-{int(time.time())}", "steps:"]
for i, port in enumerate(ports):
    lines += [f"  - id: 0123456789ABCDEFGHJKMNPQ{i:02d}", "    type: http", f"    name: s{i}",
              "    request:", "      method: GET", f"      url: http://127.0.0.1:{port}/"]
    if a.think_ms > 0:
        lines.append(f"    think_time: {{ min_ms: {a.think_ms}, max_ms: {a.think_ms} }}")
sid = call("POST", "/api/scenarios", {"yaml": "\n".join(lines) + "\n"})["id"]
t0 = time.time()
call("POST", "/api/runs", {"scenario_id": sid, "profile": {"vus": a.vus, "duration_seconds": a.seconds}, "env": {}})
rid = call("GET", f"/api/scenarios/{sid}/runs")["runs"][0]["id"]
print(json.dumps({"event": "started", "name": a.name, "run_id": rid, "t": t0}), flush=True)

os.makedirs(a.out, exist_ok=True)
live_path = os.path.join(a.out, f"{a.name}-live.jsonl")
status = "?"
polls = 0
key_missing_while_running = 0
with open(live_path, "w") as lf:
    deadline = time.time() + a.seconds + 120
    while time.time() < deadline:
        r = call("GET", f"/api/runs/{rid}")
        status = r["status"]
        polls += 1
        live = r.get("worker_health_live")
        if status == "running" and live is None:
            key_missing_while_running += 1
        lf.write(json.dumps({"at_s": round(time.time() - t0, 2), "status": status,
                             "has_key": "worker_health_live" in r, "live": redact(live)},
                            ensure_ascii=False) + "\n")
        if status in ("completed", "failed", "aborted"):
            break
        time.sleep(0.5)

final = call("GET", f"/api/runs/{rid}")
rep = call("GET", f"/api/runs/{rid}/report")
wh = rep.get("worker_health")
# 초별 줄 조회는 부하기 한 대씩(worker_id 필수) — 합쳐서 judge.py가 읽는 모양으로 만든다.
sec = {"origin_ts": None, "workers": []}
for w in (wh or {}).get("workers", []):
    one = call("GET", f"/api/runs/{rid}/worker-health/seconds?worker_id={urllib.parse.quote(w['worker_id'], safe='')}")
    sec["origin_ts"] = one["origin_ts"]
    sec["workers"].extend(one["workers"])
with open(os.path.join(a.out, f"{a.name}-report-worker_health.json"), "w") as f:
    json.dump(redact(wh), f, ensure_ascii=False, indent=1)
with open(os.path.join(a.out, f"{a.name}-seconds.json"), "w") as f:
    json.dump(redact(sec), f, ensure_ascii=False)
summ = rep.get("summary", {})
print(json.dumps({"event": "done", "name": a.name, "run_id": rid, "status": status, "message": final.get("message"),
                  "polls": polls, "key_missing_while_running": key_missing_while_running,
                  "final_has_live_key": "worker_health_live" in final,
                  "count": summ.get("count"), "errors": summ.get("errors"), "rps": summ.get("rps"),
                  "wh_state": None if wh is None else wh.get("state"),
                  "overloaded_seconds": None if wh is None else wh.get("overloaded_seconds"),
                  "measured_seconds": None if wh is None else wh.get("measured_seconds"),
                  "interval_count": None if wh is None else wh.get("interval_count")}), flush=True)
