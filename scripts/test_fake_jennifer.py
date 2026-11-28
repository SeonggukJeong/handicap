#!/usr/bin/env python3
"""fake-jennifer.py · seed-jennifer-run.py 테스트 (표준 라이브러리 unittest).

실행: python3 scripts/test_fake_jennifer.py
"""

import gzip
import importlib.util
import json
import sqlite3
import threading
import unittest
import urllib.request
from http.server import ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, HERE / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


fake = load("fake_jennifer", "fake-jennifer.py")
seed_mod = load("seed_jennifer_run", "seed-jennifer-run.py")


def make_state(argv, now=None):
    args = fake.build_parser().parse_args(argv)
    return fake.State(args, now=now) if now else fake.State(args)


class HitCounterTest(unittest.TestCase):
    def test_hits_between(self):
        s = make_state([])
        for _ in range(10):
            s.record_hit(100.4)
        for _ in range(20):
            s.record_hit(101.9)
        self.assertEqual(s.hits_between(100, 102), 30)
        self.assertEqual(s.hits_between(101, 102), 20)

    def test_old_keys_pruned(self):
        s = make_state([])
        s.record_hit(100.0)
        s.record_hit(300.0)
        self.assertEqual(s.hits_between(0, 1000), 1)
        self.assertEqual(s.hits_between(100, 101), 0)


class FollowLoadTest(unittest.TestCase):
    def _state(self, argv, clock):
        s = make_state(argv, now=lambda: clock[0])
        for sec in range(100, 105):
            for _ in range(100):
                s.record_hit(float(sec))
        return s

    def test_follows_with_lag(self):
        clock = [112.0]
        s = self._state(
            ["--follow-load", "--tps-lag", "7", "--domains", "2", "--pod-counts", "2,2"],
            clock,
        )
        tps = [p["tps"] for p in s.instances(fake.BASE_DOMAIN_ID)]
        self.assertEqual(tps, [25.0, 25.0])
        clock[0] = 105.0
        tps = [p["tps"] for p in s.instances(fake.BASE_DOMAIN_ID)]
        self.assertEqual(tps, [0, 0])

    def test_without_follow_load_unchanged(self):
        s = make_state(["--domains", "2"], now=lambda: 50.0)
        for p in s.instances(fake.BASE_DOMAIN_ID):
            self.assertAlmostEqual(p["tps"] * 5, round(p["tps"] * 5), places=6)


class PodOptionsTest(unittest.TestCase):
    def test_pod_counts(self):
        s = make_state(["--domains", "2", "--pod-counts", "20,10"])
        self.assertEqual(len(s.instances(fake.BASE_DOMAIN_ID)), 20)
        self.assertEqual(len(s.instances(fake.BASE_DOMAIN_ID + 1)), 10)

    def test_default_pod_counts(self):
        s = make_state(["--domains", "2"])
        self.assertEqual(len(s.instances(fake.BASE_DOMAIN_ID)), 24)
        self.assertEqual(len(s.instances(fake.BASE_DOMAIN_ID + 1)), 12)

    def test_long_pod_names(self):
        s = make_state(["--domains", "2", "--long-pod-names"])
        names = [p["instanceName"] for d in (0, 1) for p in s.instances(fake.BASE_DOMAIN_ID + d)]
        self.assertTrue(names)
        self.assertTrue(all(len(n) == 63 and n.startswith("app-") for n in names))
        self.assertEqual(len(set(names)), len(names))

    def test_short_pod_names(self):
        s = make_state(["--domains", "2"])
        names = [p["instanceName"] for p in s.instances(fake.BASE_DOMAIN_ID)]
        self.assertTrue(all(len(n) == 20 for n in names))


class HotPodTest(unittest.TestCase):
    def test_hot_pod_cpu_is_one_and_a_half_times(self):
        # 같은 시각의 옵션 없는 서버와 같은 pod를 맞댄다 (pod마다 값이 달라 둘째 pod와는 못 맞댄다)
        base = make_state(["--domains", "2"], now=lambda: 3.0).instances(fake.BASE_DOMAIN_ID)
        hot = make_state(["--domains", "2", "--hot-pod"], now=lambda: 3.0).instances(fake.BASE_DOMAIN_ID)
        # 시작 시각(경과 0초)의 물결 0.5: 보통 0.2 + 3.0 × 0.5 = 1.7, 튀는 pod는 그 1.5배를 셋째 자리에서 반올림한 2.55
        self.assertEqual(base[0]["procCPU"], 1.7)
        self.assertEqual(hot[0]["procCPU"], 2.55)
        self.assertEqual(hot[1:], base[1:])
        self.assertEqual({k: v for k, v in hot[0].items() if k != "procCPU"},
                         {k: v for k, v in base[0].items() if k != "procCPU"})
        other = make_state(["--domains", "2", "--hot-pod"], now=lambda: 3.0).instances(fake.BASE_DOMAIN_ID + 1)
        self.assertEqual(other, make_state(["--domains", "2"], now=lambda: 3.0).instances(fake.BASE_DOMAIN_ID + 1))

    def test_hot_pod_is_the_swapped_pod(self):
        clock = [0.0]
        s = make_state(["--domains", "2", "--hot-pod", "--pod-swap-after", "20"], now=lambda: clock[0])
        before = [p["instanceName"] for p in s.instances(fake.BASE_DOMAIN_ID)]
        clock[0] = 25.0
        after = [p["instanceName"] for p in s.instances(fake.BASE_DOMAIN_ID)]
        self.assertNotIn(before[0], after)
        self.assertNotEqual(after[0], before[0])
        self.assertEqual(after[1:], before[1:])

    def test_seed_hot_pod_and_swap_slot(self):
        conn = sqlite3.connect(":memory:")
        self.addCleanup(conn.close)
        conn.executescript((ROOT / "crates/controller/src/store/migrations/0031_jennifer.sql").read_text())
        conn.execute("CREATE TABLE runs (id TEXT PRIMARY KEY, started_at INTEGER, ended_at INTEGER)")
        conn.execute("INSERT INTO runs (id, started_at, ended_at) VALUES ('r1', 1000000, 1001000)")
        conn.execute(
            "INSERT INTO run_jennifer (run_id, snapshot_json, started_ms) VALUES ('r1', ?, 1000000)",
            (json.dumps({"connection_id": 1}),),
        )
        args = seed_mod.build_parser().parse_args(
            ["--db", "x", "--run-id", "r1", "--domains", "1", "--slots", "4",
             "--hot-pod", "--swap-at-slot", "2"]
        )
        seed_mod.seed(conn, "r1", args)
        rows = conn.execute(
            "SELECT seq, body_gz FROM run_jennifer_samples WHERE run_id = 'r1' ORDER BY seq"
        ).fetchall()
        firsts = [json.loads(gzip.decompress(b))["result"][0] for _, b in rows]
        names = [p["instanceName"] for p in firsts]
        self.assertEqual(names[0], names[1])
        self.assertEqual(names[2], names[3])
        self.assertNotEqual(names[1], names[2])
        # 자리 seq의 시각 5·seq초, 물결 0.5 + 0.5·sin(t/7): 바꾸기 전은 튀는 pod(1.5배), 뒤의 새 pod는 보통 값
        self.assertEqual([p["procCPU"] for p in firsts], [2.55, 4.024, 3.185, 2.961])
        plain = seed_mod.build_parser().parse_args(["--db", "x", "--run-id", "r1", "--domains", "1", "--slots", "4"])
        self.assertFalse(plain.hot_pod)
        self.assertIsNone(plain.swap_at_slot)


class HitEndpointTest(unittest.TestCase):
    def test_hit_does_not_count_as_request(self):
        s = make_state([])
        server = ThreadingHTTPServer(("127.0.0.1", 0), fake.make_handler(s))
        server.daemon_threads = True
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            url = f"http://127.0.0.1:{server.server_address[1]}/hit"
            for _ in range(100):
                with urllib.request.urlopen(url) as r:
                    self.assertEqual(r.read(), b"ok")
            self.assertEqual(s.requests, 0)
            self.assertEqual(s.hits_between(0, 10**9), 100)
        finally:
            server.shutdown()
            server.server_close()


class SeedTest(unittest.TestCase):
    def test_seed(self):
        conn = sqlite3.connect(":memory:")
        self.addCleanup(conn.close)
        conn.executescript((ROOT / "crates/controller/src/store/migrations/0031_jennifer.sql").read_text())
        conn.execute("CREATE TABLE runs (id TEXT PRIMARY KEY, started_at INTEGER, ended_at INTEGER)")
        conn.execute("INSERT INTO runs (id, started_at, ended_at) VALUES ('r1', 1000000, 1001000)")
        conn.execute(
            "INSERT INTO run_jennifer (run_id, snapshot_json, started_ms) VALUES ('r1', ?, 1000000)",
            (json.dumps({"connection_id": 1}),),
        )
        conn.execute(
            "INSERT INTO run_jennifer_samples VALUES ('r1', 1, 10000, 0, 0, 0, 1, NULL, 200, NULL)"
        )
        args = seed_mod.build_parser().parse_args(
            ["--db", "x", "--run-id", "r1", "--domains", "2", "--slots", "3"]
        )
        n = seed_mod.seed(conn, "r1", args)
        self.assertEqual(n, 6)
        rows = conn.execute(
            "SELECT connection_id, seq, body_gz FROM run_jennifer_samples WHERE run_id = 'r1'"
        ).fetchall()
        self.assertEqual(len(rows), 6)
        self.assertTrue(all(r[0] == 1 for r in rows))
        self.assertEqual(sorted({r[1] for r in rows}), [0, 1, 2])
        for _, _, body in rows:
            self.assertIsInstance(json.loads(gzip.decompress(body))["result"], list)
        started, ended = conn.execute("SELECT started_at, ended_at FROM runs WHERE id = 'r1'").fetchone()
        self.assertEqual(ended - started, 15000)
        ended_ms, domains = conn.execute(
            "SELECT ended_ms, domains_json FROM run_jennifer WHERE run_id = 'r1'"
        ).fetchone()
        self.assertEqual(ended_ms, ended)
        self.assertEqual(len(json.loads(domains)), 2)

    def test_missing_snapshot_errors(self):
        conn = sqlite3.connect(":memory:")
        self.addCleanup(conn.close)
        conn.executescript((ROOT / "crates/controller/src/store/migrations/0031_jennifer.sql").read_text())
        conn.execute("CREATE TABLE runs (id TEXT PRIMARY KEY, started_at INTEGER, ended_at INTEGER)")
        conn.execute("INSERT INTO runs VALUES ('r1', 1000000, 1001000)")
        conn.execute("INSERT INTO run_jennifer (run_id, started_ms) VALUES ('r1', 1000000)")
        args = seed_mod.build_parser().parse_args(["--db", "x", "--run-id", "r1"])
        with self.assertRaises(SystemExit):
            seed_mod.seed(conn, "r1", args)


if __name__ == "__main__":
    unittest.main()
