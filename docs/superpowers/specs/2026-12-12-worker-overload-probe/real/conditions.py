#!/usr/bin/env python3
"""진짜 부하기로 잰 초별 상태 CSV에서 spec §4.1의 조건이 몇 줄에서 참인지 센다.

실행: python3 -I real/conditions.py   (이 폴더의 *.csv 를 모두 읽는다, 표준 라이브러리만)

제품 코드가 아니다 — 판정 모듈은 조각 A2가 만든다. 아래 세 기준값은
docs/superpowers/specs/2026-12-12-worker-overload-design.md §4.1 에서 옮겨 적은 것이다.
"""
import csv
import glob
import os
import statistics
from collections import defaultdict

CPU_SATURATED_PERMILLE = 900      # C: PC 전체 CPU ‰ 가 이 값 이상
STALL_US = 50_000                 # S: 부하기 처리 지연 최대(µs)가 이 값 이상
SWAP_GROWTH_BYTES = 67_108_864    # M: 스왑이 이만큼(64MiB) 이상 늘어남
SWAP_WINDOW_S = 10                # M 이 앞뒤로 보는 초

HERE = os.path.dirname(os.path.abspath(__file__))


def num(s):
    return int(s) if s != "" else None


def med(values):
    values = [v for v in values if v is not None]
    return statistics.median(values) if values else None


def fmt(v):
    if v is None:
        return "없음"
    if isinstance(v, float) and v.is_integer():
        v = int(v)
    return str(v)


def one(path):
    by_worker = defaultdict(list)
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            by_worker[r["worker_id"]].append({
                "ts": int(r["ts_second"]),
                "delay": int(r["delay_max_us"]),
                "proc": num(r["proc_cpu_permille"]),
                "sys": num(r["sys_cpu_permille"]),
                "swap": num(r["swap_used_bytes"]),
            })
    rows = [r for rs in by_worker.values() for r in rs]
    c = sum(1 for r in rows if r["sys"] is not None and r["sys"] >= CPU_SATURATED_PERMILLE)
    s = sum(1 for r in rows if r["delay"] >= STALL_US)
    m = 0
    for rs in by_worker.values():
        for r in rs:
            t = r["ts"]
            after = [x["swap"] for x in rs if t <= x["ts"] <= t + SWAP_WINDOW_S and x["swap"] is not None]
            before = [x["swap"] for x in rs if t - SWAP_WINDOW_S <= x["ts"] <= t and x["swap"] is not None]
            if after and before and max(after) - min(before) >= SWAP_GROWTH_BYTES:
                m += 1
    # 묶음 CPU: 같은 초의 부하기 CPU 합 (이 CSV 들은 모두 한 PC 에서 잰 것이다)
    group = defaultdict(int)
    for r in rows:
        if r["proc"] is not None:
            group[r["ts"]] += r["proc"]
    swaps = [r["swap"] for r in rows if r["swap"] is not None]
    return [
        os.path.basename(path)[:-4],
        len(by_worker),
        len(rows),
        c,
        s,
        m,
        fmt(med(r["delay"] for r in rows)),
        fmt(max((r["delay"] for r in rows), default=None)),
        fmt(med(r["proc"] for r in rows)),
        fmt(med(group.values())),
        fmt(med(r["sys"] for r in rows)),
        fmt(min((r["sys"] for r in rows if r["sys"] is not None), default=None)),
        fmt(max((r["sys"] for r in rows if r["sys"] is not None), default=None)),
        fmt(max(swaps) - min(swaps) if swaps else None),
    ]


HEAD = [
    "상황", "부하기 수", "줄 수", "C인 줄", "S인 줄", "M인 줄",
    "지연 중앙값(µs)", "지연 최대(µs)", "부하기 CPU 중앙값(‰)", "묶음 CPU 중앙값(‰)",
    "PC 전체 CPU 중앙값(‰)", "PC 전체 CPU 최소(‰)", "PC 전체 CPU 최대(‰)", "스왑 최대−최소(바이트)",
]

print("| " + " | ".join(HEAD) + " |")
print("|" + "---|" * len(HEAD))
for p in sorted(glob.glob(os.path.join(HERE, "*.csv"))):
    print("| " + " | ".join(str(x) for x in one(p)) + " |")
