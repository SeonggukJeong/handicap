"""spec §2의 숫자를 내는 스크립트. 이 폴더에서: python3 -I stats.py
초 번호 2 이상만 쓴다(첫 초는 CPU 값이 아직 안정되지 않는다)."""
import csv
import os
import statistics as st

D = os.path.dirname(os.path.abspath(__file__)) + "/"
SAT = ["self12", "self24", "ext12_io100", "ext24_io100", "ext12_quiet"]
SELF = ["self12", "self24"]
EXT = ["ext12_io100", "ext24_io100", "ext12_quiet"]
IDLE = ["quiet", "alloc4"]

rows = []  # (run, label, sec, os_p99, os_max, tk_p99, tk_max, proc, sys, refresh)
for n in (1, 2, 3):
    for r in csv.reader(open(f"{D}cpu_out{n}.csv")):
        if not r or r[0] in ("label", "t"):
            continue
        if int(r[1]) < 2:
            continue
        rows.append((n, r[0], int(r[1]), float(r[2]), float(r[3]), float(r[4]), float(r[5]), float(r[6]), float(r[7]), float(r[11])))

sat = [x for x in rows if x[1] in SAT]
non = [x for x in rows if x[1] not in SAT]
print("1) 꽉 찬 상황 초:", len(sat), "PC 전체 CPU 최소", min(x[8] for x in sat), "| 그 밖 초:", len(non), "PC 전체 CPU 최대", max(x[8] for x in non))


def med_by_run(labels, col):
    out = []
    for n in (1, 2, 3):
        for lab in labels:
            v = [x[col] for x in rows if x[0] == n and x[1] == lab]
            if v:
                out.append(st.median(v))
    return min(out), max(out)


print("2) 부하기 CPU 초별 중앙값(회차·상황마다)의 범위 — 스스로:", med_by_run(SELF, 7), "다른 프로그램:", med_by_run(EXT, 7))
print("3) self6 부하기 CPU:", med_by_run(["self6"], 7), "tk_p99:", med_by_run(["self6"], 5), "| 한가함(quiet·alloc4) tk_p99:", med_by_run(IDLE, 5))
print("   한가함(quiet·alloc4) tk_max 중앙값 범위:", med_by_run(IDLE, 6))
print("4) tk_p99 중앙값 범위 — 꽉 찬 상황:", med_by_run(SAT, 5), "| 한가함 한 초 최대:", max(x[5] for x in rows if x[1] in IDLE))
print("   os_p99 중앙값 범위 — self·ext12:", med_by_run(["self12", "self24", "ext12_io100", "ext12_quiet"], 3), "ext24:", med_by_run(["ext24_io100"], 3), "그 밖:", med_by_run([x for x in set(r[1] for r in rows) if x not in SAT], 3))
print("5) 메모리와 무관한 초", len(rows), "의 tk_max 최대(us):", max(x[6] for x in rows))
print("7) 초당 읽기(us) 최소·중앙·최대:", min(x[9] for x in rows), st.median(x[9] for x in rows), max(x[9] for x in rows))

for n in (1, 2, 3):
    m = [r for r in csv.reader(open(f"{D}mem_out{n}.csv")) if r[0] != "sec"]
    sec = [int(r[0]) for r in m]
    tkmax = [int(r[5]) for r in m]
    swap = [float(r[12]) for r in m]
    reads = [int(r[14]) for r in m]
    held = [int(r[1]) for r in m]
    stalls = [(s, t) for s, t in zip(sec, tkmax) if t >= 50000]
    first_grow = next(i for i in range(1, len(swap)) if swap[i] - swap[0] >= 0.0625)
    pre = swap[:first_grow]
    drift10 = max(abs(pre[i] - pre[j]) for i in range(len(pre)) for j in range(max(0, i - 10), i)) if len(pre) > 1 else 0.0
    grow = [round(swap[i] - swap[i - 1], 2) for i in range(first_grow, len(swap))]
    stop = next(i for i in range(1, len(held)) if held[i] == held[i - 1])
    before = st.median(reads[2:first_grow])
    after = st.median(reads[stop:])
    print(f"mem{n}: 50ms 이상 멈춤(초, us) {stalls} | 스왑이 64MiB 넘게 는 첫 초 {sec[first_grow]} | 그 전 10초 안 스왑 변화 최대 {drift10:.2f}GB | 그 뒤 초당 변화 최소 {min(grow)} 최대 {max(grow)}GB | 그 밖 초의 tk_max 최대 {max(t for t in tkmax if t < 50000)}us | 처리량 중앙값 앞 {before:.0f} → 잡기를 멈춘 뒤 {after:.0f} ({(1 - after / before) * 100:.0f}% 줄어듦)")
