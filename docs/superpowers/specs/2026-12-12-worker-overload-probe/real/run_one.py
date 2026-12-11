#!/usr/bin/env python3
"""Task 8 driver: one run against local responders, then dump run_worker_health_seconds to CSV.

usage: run_one.py --name idle --vus 2 --think-ms 200 --seconds 60 --rest 18299 \
                  --resp-ports 19990 --db <db> --out <dir>
Loopback only. Prints a one-line JSON summary on stdout.
"""
import argparse, json, sqlite3, statistics, sys, time, urllib.request, csv, os

p = argparse.ArgumentParser()
p.add_argument("--name", required=True)
p.add_argument("--vus", type=int, required=True)
p.add_argument("--think-ms", type=int, default=0)
p.add_argument("--seconds", type=int, required=True)
p.add_argument("--rest", type=int, required=True)
p.add_argument("--resp-ports", required=True, help="comma separated responder ports; one http step per port")
p.add_argument("--db", required=True)
p.add_argument("--out", required=True)
a = p.parse_args()
base = f"http://127.0.0.1:{a.rest}"


def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(base + path, data=data, method=method,
                                 headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode())


ports = [int(x) for x in a.resp_ports.split(",")]
lines = ["version: 1", f"name: t8-{a.name}-{int(time.time())}", "steps:"]
for i, port in enumerate(ports):
    lines += [
        f"  - id: 0123456789ABCDEFGHJKMNPQ{i:02d}",
        "    type: http",
        f"    name: s{i}",
        "    request:",
        "      method: GET",
        f"      url: http://127.0.0.1:{port}/",
    ]
    if a.think_ms > 0:
        lines.append(f"    think_time: {{ min_ms: {a.think_ms}, max_ms: {a.think_ms} }}")
yaml = "\n".join(lines) + "\n"
sid = call("POST", "/api/scenarios", {"yaml": yaml})["id"]
t_start = time.time()
call("POST", "/api/runs", {"scenario_id": sid, "profile": {"vus": a.vus, "duration_seconds": a.seconds}, "env": {}})
rid = call("GET", f"/api/scenarios/{sid}/runs")["runs"][0]["id"]
print(json.dumps({"event": "started", "name": a.name, "run_id": rid, "t": t_start}), flush=True)
status = "?"
deadline = time.time() + a.seconds + 120
while time.time() < deadline:
    r = call("GET", f"/api/runs/{rid}")
    status = r["status"]
    if status in ("completed", "failed", "aborted"):
        break
    time.sleep(1)
msg = r.get("message")
summ = {}
try:
    summ = call("GET", f"/api/runs/{rid}/report")["summary"]
except Exception as e:  # report may not exist for a failed run
    summ = {"report_error": str(e)}

con = sqlite3.connect(f"file:{a.db}?mode=ro", uri=True)
cols = "worker_id,ts_second,delay_max_us,proc_cpu_permille,sys_cpu_permille,proc_mem_bytes,used_mem_bytes,swap_used_bytes"
rows = con.execute(f"SELECT {cols} FROM run_worker_health_seconds WHERE run_id=? ORDER BY worker_id,ts_second", (rid,)).fetchall()
members = con.execute("SELECT worker_id,reports_health,cpu_count,total_mem_bytes,(hostname IS NOT NULL) FROM run_workers WHERE run_id=?", (rid,)).fetchall()
con.close()
os.makedirs(a.out, exist_ok=True)
path = os.path.join(a.out, f"{a.name}.csv")
with open(path, "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(cols.split(","))
    for row in rows:
        w.writerow(["" if v is None else v for v in row])


def med(i):
    v = [r[i] for r in rows if r[i] is not None]
    return statistics.median(v) if v else None


print(json.dumps({
    "event": "done", "name": a.name, "run_id": rid, "status": status, "message": msg,
    "vus": a.vus, "think_ms": a.think_ms, "seconds": a.seconds, "responders": len(ports),
    "rows": len(rows), "workers": len({r[0] for r in rows}), "members": members,
    "count": summ.get("count"), "errors": summ.get("errors"), "rps": summ.get("rps"),
    "delay_med_us": med(2), "delay_max_us": max((r[2] for r in rows), default=None),
    "proc_cpu_med": med(3), "sys_cpu_med": med(4),
    "swap_min": min((r[7] for r in rows if r[7] is not None), default=None),
    "swap_max": max((r[7] for r in rows if r[7] is not None), default=None),
    "csv": path,
}), flush=True)
