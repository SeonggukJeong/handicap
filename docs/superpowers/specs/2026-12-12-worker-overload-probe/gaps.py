import csv

D = "/private/tmp/claude-501/s/913699038301/scratchpad/spike/"
SAT = {"self12", "self24", "ext12_io100", "ext24_io100", "ext12_quiet"}
sat = []
non = []
tkmax_all = []
for f in ["out.csv", "out2.csv", "out3.csv"]:
    for r in csv.reader(open(D + f)):
        if not r or r[0] == "label" or r[0] == "t":
            continue
        if int(r[1]) < 2:
            continue
        sys_ = float(r[7])
        tkmax_all.append((float(r[5]), r[0], f))
        (sat if r[0] in SAT else non).append((sys_, r[0], f, r[1]))
print("saturated seconds", len(sat), "lowest sys:", sorted(sat)[:3])
print("non-saturated seconds", len(non), "highest sys:", sorted(non)[-3:])
print("tk_max top5 (cpu runs):", sorted(tkmax_all)[-5:])
for f in ["mem_out.csv", "mem_out2.csv", "mem_out3.csv"]:
    rows = [r for r in csv.reader(open(D + f)) if r[0] != "sec"]
    big = [(int(r[0]), int(r[5]), r[12]) for r in rows if int(r[5]) >= 20000]
    rest = max(int(r[5]) for r in rows if int(r[5]) < 20000)
    print(f, "first swap", rows[0][12], "| seconds with tk_max>=20ms (sec,us,swap):", big, "| largest tk_max among the rest:", rest)
    print("   swap every 5s:", [(int(r[0]), r[12]) for r in rows if int(r[0]) % 5 == 0])
