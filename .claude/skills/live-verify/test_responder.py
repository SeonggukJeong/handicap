#!/usr/bin/env python3
"""Tests for responder.py (run: python3 .claude/skills/live-verify/test_responder.py)."""
import os
import socket
import subprocess
import sys
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
RESPONDER = os.path.join(HERE, "responder.py")
REQ = b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def start(*args):
    port = free_port()
    proc = subprocess.Popen([sys.executable, RESPONDER, str(port)] + list(args),
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", port), timeout=0.2).close()
            return proc, port
        except OSError:
            time.sleep(0.05)
    proc.terminate()
    proc.wait()
    raise RuntimeError("responder did not start")


def read_head(sock):
    buf = b""
    while b"\r\n\r\n" not in buf:
        chunk = sock.recv(65536)
        if not chunk:
            break
        buf += chunk
    head, _, rest = buf.partition(b"\r\n\r\n")
    return head, rest


def content_length(head):
    for line in head.split(b"\r\n"):
        if line.lower().startswith(b"content-length:"):
            return int(line[15:].strip())
    raise AssertionError("no Content-Length")


def read_body(sock, rest, n):
    body = rest
    while len(body) < n:
        chunk = sock.recv(1 << 20)
        if not chunk:
            break
        body += chunk
    return body


class ResponderTest(unittest.TestCase):
    def setUp(self):
        self.proc = None

    def tearDown(self):
        if self.proc is not None:
            self.proc.terminate()
            self.proc.wait(timeout=5)

    def get(self, *args):
        self.proc, port = start(*args)
        s = socket.create_connection(("127.0.0.1", port), timeout=10)
        self.addCleanup(s.close)
        t0 = time.monotonic()
        s.sendall(REQ)
        head, rest = read_head(s)
        t_head = time.monotonic() - t0
        n = content_length(head)
        body = read_body(s, rest, n)
        return head, body, t_head, time.monotonic() - t0

    def test_default_bytes_unchanged(self):
        head, body, _, _ = self.get("0")
        self.assertEqual(
            head,
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2",
        )
        self.assertEqual(body, b"ok")

    def test_close_arg_alone(self):
        head, body, _, _ = self.get("0", "close")
        self.assertIn(b"Connection: close", head)
        self.assertEqual(body, b"ok")

    def test_close_with_body_flags(self):
        head, body, _, _ = self.get("0", "close", "--body-bytes", "1000")
        self.assertIn(b"Connection: close", head)
        self.assertEqual(content_length(head), 1000)
        self.assertEqual(body, b"x" * 1000)

    def test_body_bytes(self):
        head, body, _, _ = self.get("0", "--body-bytes", "1048576")
        self.assertEqual(content_length(head), 1048576)
        self.assertEqual(len(body), 1048576)
        self.assertEqual(body[:3], b"xxx")

    def test_body_spread_uneven_split_sizes(self):
        for n in (5, 3, 0):
            with self.subTest(body_bytes=n):
                head, body, _, _ = self.get(
                    "0", "--body-bytes", str(n), "--body-spread-ms", "20")
                self.assertEqual(content_length(head), n)
                self.assertEqual(body, b"x" * n)
                self.proc.terminate()
                self.proc.wait(timeout=5)

    def test_body_spread_delays_body_not_headers(self):
        head, body, t_head, t_done = self.get(
            "0", "--body-bytes", "1048576", "--body-spread-ms", "200")
        self.assertEqual(len(body), 1048576)
        self.assertLess(t_head, 0.15)
        self.assertGreaterEqual(t_done, 0.18)


class PerfAbResponderArgsTest(unittest.TestCase):
    def test_responder_cmd(self):
        sys.path.insert(0, os.path.join(os.path.dirname(HERE), "perf-ab"))
        import perf_ab
        base = [sys.executable, perf_ab.RESPONDER, "19997", "0"]
        self.assertEqual(perf_ab.responder_cmd(19997), base)
        self.assertEqual(
            perf_ab.responder_cmd(19997, "--body-bytes 10 --body-spread-ms 4"),
            base + ["--body-bytes", "10", "--body-spread-ms", "4"])


if __name__ == "__main__":
    unittest.main()
