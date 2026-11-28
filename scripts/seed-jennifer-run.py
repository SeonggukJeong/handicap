#!/usr/bin/env python3
"""끝난 run 하나에 가짜 Jennifer 표본을 DB에 직접 넣는다 (표준 라이브러리만).

컨트롤러가 꺼져 있을 때 돌린다. run_metrics는 건드리지 않는다.

예:
  python3 scripts/seed-jennifer-run.py --db /tmp/x.db --run-id <id> --domains 12 \\
    --pod-counts 24,16,12,10,8,8,6,6,4,2,2,2 --long-pod-names --slots 720 --poll-seconds 5
"""

import argparse
import gzip
import importlib.util
import json
import sqlite3
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
RECV_DELAY_MS = 1500


def load_fake():
    spec = importlib.util.spec_from_file_location("fake_jennifer", HERE / "fake-jennifer.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def build_parser():
    p = argparse.ArgumentParser(description="끝난 run에 가짜 Jennifer 표본 넣기")
    p.add_argument("--db", required=True)
    p.add_argument("--run-id", required=True)
    p.add_argument("--domains", type=int, default=12)
    p.add_argument("--pod-counts", default=None, help="도메인 순서대로 pod 수 (예: 20,10)")
    p.add_argument("--long-pod-names", action="store_true")
    p.add_argument("--hot-pod", action="store_true", help="첫 도메인 첫 pod의 procCPU를 1.5배로")
    p.add_argument("--swap-at-slot", type=int, default=None,
                   help="N번째 자리부터 첫 도메인 첫 pod를 새 이름으로 바꾼다 (--hot-pod면 그 튀는 pod)")
    p.add_argument("--slots", type=int, default=720)
    p.add_argument("--poll-seconds", type=int, default=5)
    return p


def seed(conn, run_id, args):
    fake = load_fake()
    row = conn.execute("SELECT snapshot_json FROM run_jennifer WHERE run_id = ?", (run_id,)).fetchone()
    if row is None or not row[0]:
        sys.exit(f"run {run_id}: run_jennifer.snapshot_json 이 없다")
    connection_id = json.loads(row[0]).get("connection_id")
    if connection_id is None:
        sys.exit(f"run {run_id}: snapshot_json 에 connection_id 가 없다")
    run = conn.execute("SELECT started_at FROM runs WHERE id = ?", (run_id,)).fetchone()
    if run is None:
        sys.exit(f"run {run_id} 가 없다")
    started_at = run[0]

    argv = ["--domains", str(args.domains)]
    if args.pod_counts:
        argv += ["--pod-counts", args.pod_counts]
    if args.long_pod_names:
        argv.append("--long-pod-names")
    if args.hot_pod:
        argv.append("--hot-pod")
    if args.swap_at_slot is not None:
        argv += ["--pod-swap-after", str(args.swap_at_slot * args.poll_seconds)]
    fake_args = fake.build_parser().parse_args(argv)
    clock = [0.0]
    state = fake.State(fake_args, now=lambda: clock[0])

    conn.execute("DELETE FROM run_jennifer_samples WHERE run_id = ?", (run_id,))
    inserted = 0
    for seq in range(args.slots):
        clock[0] = float(seq * args.poll_seconds)
        sent_ms = started_at + seq * args.poll_seconds * 1000
        for i in range(args.domains):
            domain_id = fake.BASE_DOMAIN_ID + i
            body = json.dumps({"result": state.instances(domain_id)}, ensure_ascii=False)
            conn.execute(
                "INSERT INTO run_jennifer_samples "
                "(run_id, connection_id, domain_id, seq, sent_ms, recv_ms, ok, error_kind, http_status, body_gz) "
                "VALUES (?, ?, ?, ?, ?, ?, 1, NULL, 200, ?)",
                (run_id, connection_id, domain_id, seq, sent_ms, sent_ms + RECV_DELAY_MS,
                 gzip.compress(body.encode("utf-8"), 6)),
            )
            inserted += 1

    ended_at = started_at + args.slots * args.poll_seconds * 1000
    domains = [{"domain_id": fake.BASE_DOMAIN_ID + i, "name": fake.domain_name(i)} for i in range(args.domains)]
    conn.execute("UPDATE runs SET ended_at = ? WHERE id = ?", (ended_at, run_id))
    conn.execute(
        "UPDATE run_jennifer SET domains_json = ?, ended_ms = ? WHERE run_id = ?",
        (json.dumps(domains, ensure_ascii=False), ended_at, run_id),
    )
    conn.commit()
    return inserted


def main():
    args = build_parser().parse_args()
    conn = sqlite3.connect(args.db)
    try:
        n = seed(conn, args.run_id, args)
    finally:
        conn.close()
    print(f"{n} rows inserted for run {args.run_id}")


if __name__ == "__main__":
    main()
