"""끝난 부하기의 늦은 보고 재현. 사용: python3 live.py <빌드 폴더> <임시 폴더> <부하기 A 보고 지연 ms> [ok]

계단 2개 x (상승 1초 + 유지 20초) = 42초. 부하기 둘, B가 10초 늦게 시작한다.
A의 마지막 3초 요청은 4초 뒤 500으로 답해 A의 스케줄 끝 뒤에 실패로 도착한다. B는 늘 200.
끝에 ok를 붙이면 그 요청도 4초 뒤 200으로 답한다(멈추면 안 되는 경우).
"""
import asyncio, json, os, signal, subprocess, sys, time, urllib.error, urllib.request

BIN, TMP, DELAY = sys.argv[1], sys.argv[2], sys.argv[3]
LATE_OK = sys.argv[4:] == ["ok"]
HERE = os.path.dirname(os.path.abspath(__file__))
PROXY = os.path.join(HERE, "../2026-12-17-late-report-tools/proxy.py")
REST, GRPC, PROXIED, SUT = 18099, 18098, 18097, 19999
SLOTS = 400  # A = vu 0..199, B = 200..399
FIRST = {}
COUNT = {"A ok": 0, "A late": 0, "B ok": 0}


async def serve(r, w):
    try:
        while True:
            head = (await r.readuntil(b"\r\n\r\n")).decode().lower()
            vu = int(head.split("x-vu: ")[1].split("\r\n")[0])
            who = "A" if vu < SLOTS // 2 else "B"
            now = time.monotonic()
            FIRST.setdefault(who, now)
            bad = who == "A" and now - FIRST["A"] >= 39
            COUNT["A late" if bad else who + " ok"] += 1
            await asyncio.sleep(4 if bad else 0.02)
            line = b"500 Internal Server Error" if bad and not LATE_OK else b"200 OK"
            w.write(b"HTTP/1.1 " + line + b"\r\ncontent-length: 2\r\n\r\nok")
            await w.drain()
    except (asyncio.IncompleteReadError, ConnectionError):
        pass
    finally:
        w.close()


def req(method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    q = urllib.request.Request(f"http://127.0.0.1:{REST}{path}", method=method, data=data,
                               headers={"content-type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(q, timeout=10).read())
    except urllib.error.HTTPError as e:
        raise SystemExit(f"{method} {path}: {e.code} {e.read().decode()}") from None


async def main():
    await asyncio.start_server(serve, "127.0.0.1", SUT, backlog=1024)
    delay = os.path.join(TMP, "delay")
    db = os.path.join(TMP, "late.db")
    for s in ("", "-wal", "-shm"):
        if os.path.exists(db + s):
            os.remove(db + s)
    open(delay, "w").write("0")
    log = open(os.path.join(TMP, "live.log"), "w")
    procs = []

    def start(*a):
        procs.append(subprocess.Popen(a, stdout=log, stderr=log))
        return procs[-1]

    try:
        start(f"{BIN}/controller", "--db", db, "--rest", f"127.0.0.1:{REST}",
              "--grpc", f"127.0.0.1:{GRPC}", "--worker-mode", "pool")
        start(sys.executable, PROXY, str(PROXIED), str(GRPC), delay)
        await asyncio.sleep(2)
        start(f"{BIN}/worker", "--controller", f"http://127.0.0.1:{PROXIED}", "--worker-id", "late-a")
        b = start(f"{BIN}/worker", "--controller", f"http://127.0.0.1:{GRPC}", "--worker-id", "late-b")
        await asyncio.sleep(4)
        y = ('version: 1\nname: late\nsteps:\n  - id: 01HZ0000000000000000000001\n    type: http\n'
             '    name: a\n    request:\n      method: GET\n      url: "http://127.0.0.1:%d/"\n'
             '      headers: {X-Vu: "${vu_id}"}\n' % SUT)
        sid = (await asyncio.to_thread(req, "POST", "/api/scenarios", {"yaml": y}))["id"]
        b.send_signal(signal.SIGSTOP)
        prof = {"max_in_flight": SLOTS, "stair": {
            "targets": [40, 80], "hold_seconds": 20, "ramp_seconds": 1, "discard_seconds": 2,
            "auto_stop": {"saturation": None, "emergency": {
                "error_rate_pct": 5, "p99_ms": 60000, "consecutive_seconds": 3, "min_requests": 20}}}}
        rid = (await asyncio.to_thread(req, "POST", "/api/runs",
                                       {"scenario_id": sid, "profile": prof, "env": {}}))["id"]
        await asyncio.sleep(10)
        b.send_signal(signal.SIGCONT)
        await asyncio.sleep(3)
        open(delay, "w").write(DELAY)
        for _ in range(140):
            await asyncio.sleep(0.5)
            run = await asyncio.to_thread(req, "GET", f"/api/runs/{rid}")
            if run["status"] not in ("pending", "running"):
                break
        rep = await asyncio.to_thread(req, "GET", f"/api/runs/{rid}/report")
        secs = {}
        for x in rep["windows"]:
            c = secs.setdefault(x["ts_second"], [0, 0])
            c[0] += x["count"]
            c[1] += x["error_count"]
        t0 = min(secs)
        print("status", run["status"], "auto_stop", json.dumps(run.get("auto_stop")))
        print("responder", COUNT, "B-A start %.1fs" % (FIRST["B"] - FIRST["A"]))
        print("초(건수/오류)", " ".join(f"+{t - t0}:{c}/{e}" for t, (c, e) in sorted(secs.items()) if t - t0 >= 38))
    finally:
        for p in procs:
            try:
                p.send_signal(signal.SIGCONT)
                p.terminate()
            except ProcessLookupError:
                pass
        log.close()


asyncio.run(main())
