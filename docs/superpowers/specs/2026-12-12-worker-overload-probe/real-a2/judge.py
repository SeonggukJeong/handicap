#!/usr/bin/env python3
"""이 폴더의 `<상황>-seconds.json` · `<상황>-report-worker_health.json`에서 README의 표를 낸다.

    python3 -I judge.py

C = 그 초의 PC 전체 CPU가 900‰ 이상 · S = 그 초의 지연 최대가 50,000µs 이상(spec §4.1의 기준값을 옮겨 적은 것).
`cause`는 컨트롤러가 응답에 실은 값을 그대로 센다 — 여기서 다시 판정하지 않는다.
"""
import json, os, statistics

HERE = os.path.dirname(os.path.abspath(__file__))
NAMES = ["idle", "half", "half2", "half3", "ext", "self", "mem", "silent"]
print("| 상황 | 부하기 | 줄 | cause 있는 줄 | 그중 C | 그중 S | cause별 줄 수 | 리포트 과부하 초 / 잰 초 | 구간 수(리포트) | PC 전체 CPU 최소·중앙·최대(‰) | 지연 최대(µs) | 스왑 최대−최소(바이트) |")
print("|---|---|---|---|---|---|---|---|---|---|---|---|")
for n in NAMES:
    sec = json.load(open(os.path.join(HERE, n + "-seconds.json")))
    rep = json.load(open(os.path.join(HERE, n + "-report-worker_health.json")))
    rows = hot = c = s = 0
    causes = {}
    sysv, delays, swaps = [], [], []
    for w in sec["workers"]:
        for i, cause in enumerate(w["cause"]):
            rows += 1
            sc, d, sw = w["sys_cpu_permille"][i], w["delay_max_us"][i], w["swap_used_bytes"][i]
            if sc is not None:
                sysv.append(sc)
            delays.append(d)
            if sw is not None:
                swaps.append(sw)
            if cause is not None:
                hot += 1
                causes[cause] = causes.get(cause, 0) + 1
                if sc is not None and sc >= 900:
                    c += 1
                if d >= 50000:
                    s += 1
    cs = " · ".join(f"{k} {v}" for k, v in sorted(causes.items())) or "—"
    print(f"| {n} | {len(sec['workers'])} | {rows} | {hot} | {c} | {s} | {cs} | {rep['overloaded_seconds']} / {rep['measured_seconds']} | "
          f"{rep['interval_count']} | {min(sysv)} · {statistics.median(sysv)} · {max(sysv)} | {max(delays)} | {max(swaps) - min(swaps) if swaps else '—'} |")
