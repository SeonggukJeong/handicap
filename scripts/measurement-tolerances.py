#!/usr/bin/env python3
"""handicap-verify가 쓴 raw.json 여러 개에서 항목별 차이(measured - truth)를 모아
허용 폭 상수의 근거 표를 만든다. 표준 라이브러리만 쓴다.

사용: python3 scripts/measurement-tolerances.py [--short] raw.json [raw.json ...]

표준 출력: 탭으로 구분한 두 표.
  1) 항목별 차이: 시험, 항목, 단위, 실행 수, 차이 최솟값, 차이 최댓값, 최대 |차이|
     (단위 micros는 마이크로초, millis는 밀리초, per_sec는 초당 요청 수, count는 건)
  2) 상수 도출: 상수, 시험·통계, 단위, 실측 최대 차이, 규칙, 값
  위쪽을 판정하지 않는 칸(모든 Max, timeout·conn_close·redirect 전부)의 값 열은 「판정 안 함」이다.
  응답 시간 행은 기준마다 따로 모은다: 「헤더까지 <통계>」(기준 이름이 없는 옛 raw.json의
  「<통계>」도 헤더까지)는 a_us, 「본문까지 <통계>」는 a_us_body.
표준 오류: 아래 한계를 깬 항목(응답 시간 항목은 lower, 건수 항목은 0이 아닌 차이)과
  실행 실패·판정 불일치한 건수 항목. 하나라도 있으면 종료 코드 1.
  판정이 「돌리지 않음」인 시험은 문제로 세지 않고 건너뛴다(표준 오류에 한 줄 알린다).

도출 규칙(전체 판): a_us = 그 칸 최대 차이의 3배를 100µs 단위로 올림(최소 300),
  b_ms = 본문 |차이| 최댓값의 3배 올림(최소 2),
  rate_rel = 처리량 상대 차이 최댓값의 3배를 소수 셋째 자리로 올림(최소 0.005).
짧은 판(--short): a_us(P50) = 최대 차이의 10배를 1,000µs 단위로 올림(fixed·errors·steps·fanout_vu만).
errors의 표본 셋(통과한·실패한·모든 요청)은 한 칸으로 보고 가장 큰 차이를 쓴다.

구조 시험(항목에 소제목 section이 있는 raw.json): 같은 라벨이 소제목마다 있으므로 줄을
(시험, 소제목, 라벨)로 나누고 항목 칸에 「소제목 / 라벨」을 찍는다. 응답 시간 칸은
step_a_us(시험 / 소제목 / 통계)로 따로 낸다(규칙은 a_us와 같다).
아래–위 한계로 판정하는 항목(band_lower가 있는 항목)은 차이가 아니라 판정이 「일치」인지만 본다.
「묶음 시간 」 줄은 b_ms에 섞지 않고 group_a_ms로 낸다: 최대 차이의 3배를 1ms 단위로 올림(최소 2).
「준비 응답 시간 」 줄은 위쪽을 판정하지 않으므로 상수를 내지 않는다. 두 줄 모두 아래 한계는 본다.

초별 값·표준편차(시험에 seconds 배열·「본문까지 표준편차」 줄이 있는 raw.json, 전체 판만):
  3) 표준편차: 표본 셋을 한 칸으로 보고 가장 큰 음의 차이와 가장 큰 양의 차이를 따로 낸다.
     stdev_a_us = (음의 크기, 양의 크기) 각각의 3배를 100µs 단위로 올림(최소 300).
  4) 초별: 초마다 Handicap - 정답(평균은 µs, 백분위는 ms). 검증 도구가 위쪽까지 판정하는 초만 고른다
     (표본 100개 이상, 평균은 새 연결 요청 0건, 백분위 q는 2 × 새 연결 × 1000 < 표본 × (1000 − q)).
     second_mean_a_us = 가장 큰 차이의 3배를 100µs 단위로 올림(최소 300),
     second_pct_a_ms = 가장 큰 차이의 3배를 1ms 단위로 올림(최소 1). 고른 초의 수도 찍는다.
     초별 p99는 위쪽을 판정하지 않으므로 차이만 찍고 값은 「판정 안 함」이다(아래 한계는 본다).
  아래 한계(평균 −(정답 × 0.001 + 1)µs, 백분위 −(정답 × 0.001 + 1)ms)를 깬 초는 표준 오류에 적고 종료 코드 1.
  단위가 seconds인 줄(「한계를 넘은 초」)은 건수 줄처럼 차이가 0이 아니면 문제로 센다.

유지 구간·60초를 넘는 응답(verify-timeaxis 조각 B):
  소제목 「유지 구간」의 응답 시간 줄은 같은 시험의 소제목 없는 줄과 같은 칸으로 모은다(step_a_us로 내지 않는다).
  아래–위 한계 줄(「구간 시작」)은 단위가 millis여도 b_ms에 섞지 않는다.
  기대값 줄(reference가 expected — 「잘림 표시」·over60의 최대)은 단위와 무관하게 건수 줄처럼
  차이가 0이 아니면 문제로 세고 상수를 내는 데 쓰지 않는다.
  over60의 seconds 배열로는 초별 응답 시간 차이를 내지 않는다(초별 응답 시간을 판정하지 않는 시험).
  소제목 「내보낸 파일」 줄(verify-export)은 리포트 JSON과 맞댄 줄이라 b_ms에 섞지 않는다.
"""
import json
import math
import sys
from fractions import Fraction

STAT_LABELS = {
    "최소": "Min",
    "평균": "Mean",
    "p50": "P50",
    "p90": "P90",
    "p95": "P95",
    "p99": "P99",
    "최대": "Max",
}
SAMPLE_PREFIXES = ("통과한 요청 ", "실패한 요청 ", "모든 요청 ")
# 기준 이름 -> 상수 이름. 기준 이름이 없는 라벨(옛 raw.json)은 헤더까지.
BASES = (("본문까지 ", "a_us_body"), ("헤더까지 ", "a_us"))
GROUP_PREFIX = "묶음 시간 "
SETUP_TIME_PREFIX = "준비 응답 시간 "
# 응답 시간의 위쪽을 판정하지 않는 시험(상수를 내지 않는다).
NO_UPPER_CASES = ("timeout", "conn_close", "redirect")
# 짧은 판에서 p50 위쪽 한계를 판정하는 시험.
SHORT_P50_CASES = ("fixed", "errors", "steps", "fanout_vu", "spread", "steady")
STDEV_SUFFIX = "본문까지 표준편차"
# 응답 시간 줄을 같은 시험의 소제목 없는 줄과 같은 칸으로 모으는 소제목.
STEADY_SECTION = "유지 구간"
EXPORTS_SECTION = "내보낸 파일"
# 초별 응답 시간을 판정하지 않는 시험(seconds 배열로 초별 차이를 내지 않는다).
NO_SECOND_LATENCY_CASES = ("over60",)
# 초별 값(raw.json의 seconds): 통계 -> (정답 쪽 키, Handicap 쪽 키, 정답을 나누는 수, 백분위 q(천분율) 또는 None)
SECOND_STATS = (
    ("Mean", "mean_us", "mean_us", 1, None),
    ("P50", "p50_us", "p50_ms", 1000, 500),
    ("P95", "p95_us", "p95_ms", 1000, 950),
    ("P99", "p99_us", "p99_ms", 1000, 990),
)
MIN_SECOND_SAMPLES = 100


def second_diffs(path, cid, seconds, acc, problems):
    """초마다 Handicap - 정답. 도구와 같은 초만 위쪽 여유의 근거로 고른다.

    acc: (시험, 통계) -> 고른 초의 차이 목록. 아래 한계를 깬 초는 problems에 적는다.
    """
    for row in seconds:
        t, h = row.get("truth"), row.get("handicap")
        if not t or not t.get("n"):
            continue
        n, new_conn = t["n"], t.get("new_conn", 0)
        for st, tkey, hkey, div, q in SECOND_STATS:
            tv = fnum(t.get(tkey))
            hv = fnum(h.get(hkey)) if h else None
            where = f"{path}: {cid}: 초 {row['sec']} {st}"
            if tv is None or hv is None:
                problems.append(f"{where}: 값 없음")
                continue
            tv = tv / div
            d = hv - tv
            if d < -(tv / 1000 + 1):
                problems.append(f"{where}: 아래 한계 깸 차이={fmt(d)} 정답={fmt(tv)}")
            if n < MIN_SECOND_SAMPLES:
                continue
            if q is None:
                if new_conn != 0:
                    continue
            elif 2 * new_conn * 1000 >= n * (1000 - q):
                continue
            acc.setdefault((cid, st), []).append(d)


def fnum(v):
    return Fraction(repr(v)) if v is not None else None


def fmt(x):
    if x is None:
        return ""
    f = float(x)
    return str(int(f)) if f == int(f) else repr(f)


def ceil_to(x, unit):
    """Fraction x를 unit 단위로 올림(정수)."""
    return math.ceil(x / unit) * unit


def stat_of(label):
    """(상수 이름, 통계) 또는 None."""
    base = label
    for p in SAMPLE_PREFIXES:
        if base.startswith(p):
            base = base[len(p):]
    const = "a_us"
    for prefix, name in BASES:
        if base.startswith(prefix):
            base = base[len(prefix):]
            const = name
            break
    st = STAT_LABELS.get(base)
    return (const, st) if st else None


def main(argv):
    short = False
    paths = []
    for a in argv:
        if a == "--short":
            short = True
        else:
            paths.append(a)
    if not paths:
        print(__doc__, file=sys.stderr)
        return 2

    rows = {}  # (case, section, label) -> {unit, diffs[], rel[]}
    order = []
    sections = []  # 소제목이 처음 나온 순서
    problems = []
    sec_acc = {}  # (case, 통계) -> 고른 초의 차이
    for p in paths:
        data = json.load(open(p, encoding="utf-8"))
        for case in data["cases"]:
            cid = case["id"]
            if case.get("verdict") == "실행 실패":
                problems.append(f"{p}: {cid}: 실행 실패: {case.get('reason')}")
                continue
            if case.get("verdict") == "돌리지 않음":
                print(f"{p}: {cid}: 돌리지 않음 — 건너뜀", file=sys.stderr)
                continue
            if case.get("seconds") and cid not in NO_SECOND_LATENCY_CASES:
                second_diffs(p, cid, case["seconds"], sec_acc, problems)
            for it in case["items"]:
                sec = it.get("section") or ""
                if sec not in sections:
                    sections.append(sec)
                name = f"{sec} / {it['label']}" if sec else it["label"]
                key = (cid, sec, it["label"])
                if key not in rows:
                    rows[key] = {
                        "unit": it["unit"],
                        "diffs": [],
                        "rel": [],
                        "band": it.get("band_lower") is not None,
                        "expected": it.get("reference") == "expected",
                    }
                    order.append(key)
                t, m = it["truth"], it["measured"]
                if m is None or t is None:
                    problems.append(f"{p}: {cid}: {name}: 측정값 없음")
                    continue
                d = fnum(m) - fnum(t)
                rows[key]["diffs"].append(d)
                if it["unit"] == "per_sec" and t:
                    rows[key]["rel"].append(abs(d) / fnum(t))
                lo = it.get("lower")
                if it.get("band_lower") is not None:
                    if it["verdict"] != "일치":
                        problems.append(
                            f"{p}: {cid}: {name}: 한계 밖 아래={fmt(it['band_lower'])} 위={fmt(it['band_upper'])} measured={fmt(m)}"
                        )
                elif it["unit"] in ("count", "seconds") or it.get("reference") == "expected":
                    if d != 0 or it["verdict"] != "일치":
                        problems.append(
                            f"{p}: {cid}: {name}: 건수 불일치 truth={fmt(t)} measured={fmt(m)}"
                        )
                elif lo is not None and d < fnum(lo) and (
                    it["unit"] == "micros"
                    or it["label"].startswith((GROUP_PREFIX, SETUP_TIME_PREFIX))
                ):
                    problems.append(
                        f"{p}: {cid}: {name}: 한계(lower) 깸 차이={fmt(d)} lower={fmt(lo)}"
                    )

    print("# 1) 항목별 차이 (measured - truth)")
    print("시험\t항목\t단위\t실행 수\t차이 최솟값\t차이 최댓값\t최대 |차이|")
    for key in order:
        r = rows[key]
        if not r["diffs"]:
            continue
        mn, mx = min(r["diffs"]), max(r["diffs"])
        item = f"{key[1]} / {key[2]}" if key[1] else key[2]
        print(
            f"{key[0]}\t{item}\t{r['unit']}\t{len(r['diffs'])}\t{fmt(mn)}\t{fmt(mx)}\t{fmt(max(abs(mn), abs(mx)))}"
        )

    print()
    print("# 2) 상수 도출")
    print("상수\t시험·통계\t단위\t실측 최대 차이\t규칙\t값")
    # 칸별 최대 차이(micros)
    cells = {}
    for (cid, sec, label), r in rows.items():
        if r["unit"] != "micros" or not r["diffs"] or r["expected"]:
            continue
        cs = stat_of(label)
        if cs is None:
            continue
        const, st = cs
        if sec == STEADY_SECTION:
            sec = ""
        if sec:
            const = "step_a_us"
        key = (const, cid, sec, st)
        cells[key] = max(cells.get(key, max(r["diffs"])), max(r["diffs"]))
    stat_order = list(STAT_LABELS.values())
    const_order = [name for _, name in reversed(BASES)] + ["step_a_us"]
    for (const, cid, sec, st) in sorted(
        cells,
        key=lambda k: (const_order.index(k[0]), k[1], sections.index(k[2]), stat_order.index(k[3])),
    ):
        mx = cells[(const, cid, sec, st)]
        where = f"{cid} / {sec} / {st}" if sec else f"{cid} {st}"
        if short:
            if st != "P50" or cid not in SHORT_P50_CASES:
                continue
            v = max(ceil_to(10 * mx, 1000), 1000)
            print(f"{const}(P50)\t{where}\tmicros\t{fmt(mx)}\t10배를 1000µs 단위 올림\t{v}")
        else:
            if st == "Max" or cid in NO_UPPER_CASES:
                v = "판정 안 함"
            else:
                v = max(ceil_to(3 * mx, 100), 300)
            print(f"{const}\t{where}\tmicros\t{fmt(mx)}\t3배를 100µs 단위 올림(최소 300)\t{v}")
    if not short:
        for (cid, sec, label), r in rows.items():
            if r["unit"] != "millis" or not label.startswith(GROUP_PREFIX) or not r["diffs"]:
                continue
            mx = max(r["diffs"])
            v = max(math.ceil(3 * mx), 2)
            print(f"group_a_ms\t{cid} {label[len(GROUP_PREFIX):]}\tmillis\t{fmt(mx)}\t3배를 1ms 단위 올림(최소 2)\t{v}")
        body = [
            abs(d)
            for (c, sec, l), r in rows.items()
            if r["unit"] == "millis"
            and not r["band"]
            and not r["expected"]
            and sec != EXPORTS_SECTION
            and not l.startswith((GROUP_PREFIX, SETUP_TIME_PREFIX))
            for d in r["diffs"]
        ]
        if body:
            mx = max(body)
            v = max(math.ceil(3 * mx), 2)
            print(f"b_ms\t본문 |차이|\tmillis\t{fmt(mx)}\t3배 올림(최소 2)\t{v}")
        rel = [x for r in rows.values() for x in r["rel"]]
        if rel:
            mx = max(rel)
            v = max(ceil_to(3 * mx, Fraction(1, 1000)), Fraction(5, 1000))
            print(f"rate_rel\t초당 요청 수 상대 차이\t비율\t{mx} = {float(mx)!r}\t3배를 소수 셋째 자리로 올림(최소 0.005)\t{float(v):.3f}")

    if not short:
        stdev = {}  # case -> 차이 목록(표본 셋이 한 칸)
        for (cid, sec, label), r in rows.items():
            if label.endswith(STDEV_SUFFIX) and r["unit"] == "micros":
                stdev.setdefault(cid, []).extend(r["diffs"])
        if stdev:
            print()
            print("# 3) 표준편차 (전체 판)")
            print("상수\t시험\t단위\t가장 큰 음의 차이\t가장 큰 양의 차이\t규칙\t(아래쪽, 위쪽)")
            for cid, diffs in stdev.items():
                neg = min(min(diffs), 0)
                pos = max(max(diffs), 0)
                lo = max(ceil_to(3 * -neg, 100), 300)
                up = max(ceil_to(3 * pos, 100), 300)
                print(
                    f"stdev_a_us\t{cid}\tmicros\t{fmt(neg)}\t{fmt(pos)}\t각 크기의 3배를 100µs 단위 올림(최소 300)\t({lo}, {up})"
                )
        if sec_acc:
            print()
            print("# 4) 초별 (전체 판, 위쪽까지 판정하는 초만)")
            print("상수\t시험·통계\t단위\t고른 초 수\t차이 최솟값\t차이 최댓값\t규칙\t값")
            stat_at = [s[0] for s in SECOND_STATS]
            for (cid, st), diffs in sorted(
                sec_acc.items(), key=lambda kv: (kv[0][0], stat_at.index(kv[0][1]))
            ):
                mx = max(diffs)
                if st == "Mean":
                    v = max(ceil_to(3 * mx, 100), 300)
                    print(
                        f"second_mean_a_us\t{cid} {st}\tmicros\t{len(diffs)}\t{fmt(min(diffs))}\t{fmt(mx)}\t3배를 100µs 단위 올림(최소 300)\t{v}"
                    )
                else:
                    # 초별 p99의 위쪽은 판정하지 않는다(차이만 보인다).
                    v = "판정 안 함" if st == "P99" else max(math.ceil(3 * mx), 1)
                    print(
                        f"second_pct_a_ms\t{cid} {st}\tmillis\t{len(diffs)}\t{fmt(min(diffs))}\t{fmt(mx)}\t3배를 1ms 단위 올림(최소 1)\t{v}"
                    )

    if problems:
        for line in problems:
            print(line, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
