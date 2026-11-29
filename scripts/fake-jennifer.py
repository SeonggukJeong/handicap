#!/usr/bin/env python3
"""라이브 검증용 가짜 Jennifer 서버 (표준 라이브러리만).

handicap 컨트롤러가 부르는 두 경로만 흉내 낸다:
  GET /api/domain
  GET /api/realtime/instance?domain_id=<id>
이름·값은 모두 지어낸 것이다(실제 시스템의 이름을 넣지 않는다).

예:
  python3 scripts/fake-jennifer.py --port 7900 --token tok-test-1
  python3 scripts/fake-jennifer.py --port 7900 --token tok-test-1 --delay-ms 200 --fail-every 3
  python3 scripts/fake-jennifer.py --follow-load --tps-lag 8   # GET /hit 를 부하 대상으로 쓴다
"""

import argparse
import hashlib
import json
import math
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

BASE_DOMAIN_ID = 10000
# 첫 이름은 「테스트서비스A」, 둘째 이름은 63자(극단값 확인용), 나머지는 짧다.
LONG_NAME = "테스트서비스A-" + "아주긴이름" * 11
SHORT_NAMES = [
    "테스트서비스B", "테스트서비스C", "주문", "결제", "회원", "검색",
    "알림", "정산", "배치", "관리자", "게이트웨이", "통계",
    "리포트", "인증", "파일", "메일",
]
POD_COUNTS = [24, 12, 8, 6, 4, 3, 2, 2, 1, 1, 1, 1]


def domain_name(index):
    if index == 0:
        return "테스트서비스A"
    if index == 1:
        return LONG_NAME[:63]
    return SHORT_NAMES[(index - 2) % len(SHORT_NAMES)] + (
        "" if index - 2 < len(SHORT_NAMES) else str(index)
    )


def pod_count(index, counts=None):
    counts = counts or POD_COUNTS
    return counts[index % len(counts)]


def pod_name(domain_id, n, generation=0, long_name=False):
    seed = f"{domain_id}-{n}-{generation}"
    digest = hashlib.sha1(seed.encode()).hexdigest()
    if long_name:
        digest += hashlib.sha1((seed + "-tail").encode()).hexdigest()
        return "app-" + digest[:59]
    return f"app-{digest[:10]}-{digest[10:15]}"


HIT_KEEP_SECONDS = 120
HIT_TPS_WINDOW = 5


class State:
    def __init__(self, args, now=time.monotonic):
        self.args = args
        self.now = now
        self.started = now()
        self.lock = threading.Lock()
        self.requests = 0
        self.hits = {}

    def pod_count(self, index):
        return pod_count(index, self.args.pod_counts)

    def record_hit(self, now):
        key = int(now)
        with self.lock:
            if key not in self.hits:
                for old in [k for k in self.hits if k < key - HIT_KEEP_SECONDS]:
                    del self.hits[old]
                self.hits[key] = 0
            self.hits[key] += 1

    def hits_between(self, lo, hi):
        with self.lock:
            return sum(v for k, v in self.hits.items() if lo <= k < hi)

    def next_request_number(self):
        with self.lock:
            self.requests += 1
            return self.requests

    def elapsed(self):
        return self.now() - self.started

    def domains(self):
        return [
            {
                "domainId": BASE_DOMAIN_ID + i,
                "name": domain_name(i),
                "description": "",
                "groupHierarchy": [],
                "instanceCount": {
                    "total": self.pod_count(i),
                    "live": self.pod_count(i),
                    "stopped": 0,
                    "unlicensed": 0,
                },
            }
            for i in range(self.args.domains)
        ]

    def instances(self, domain_id):
        index = domain_id - BASE_DOMAIN_ID
        if index < 0 or index >= self.args.domains:
            return []
        t = self.elapsed()
        swapped = (
            self.args.pod_swap_after is not None
            and index == 0
            and t >= self.args.pod_swap_after
        )
        followed = None
        if self.args.follow_load:
            now = self.now()
            lag = self.args.tps_lag
            hits = self.hits_between(now - lag - HIT_TPS_WINDOW, now - lag)
            pods = self.pod_count(index)
            followed = round(hits / HIT_TPS_WINDOW / self.args.domains / pods, 2)
        long_names = self.args.long_pod_names
        out = []
        for n in range(self.pod_count(index)):
            generation = 1 if (swapped and n == 0) else 0
            phase = n * 0.7 + index
            wave = 0.5 + 0.5 * math.sin(t / 7.0 + phase)
            tps = round(round((20 + 60 * wave) * 5) / 5, 1)  # 0.2의 배수
            if followed is not None:
                tps = followed
            cpu = 0.2 + 3.0 * wave
            if self.args.hot_pod and index == 0 and n == 0 and generation == 0:
                cpu *= 1.5
            out.append(
                {
                    "domainId": domain_id,
                    "instanceId": 1000 + n + generation * 100,
                    "instanceOid": 500000 + index * 100 + n + generation * 50,
                    "instanceName": pod_name(domain_id, n, generation, long_names),
                    "tps": tps,
                    "arrivalRate": round(tps * 0.98, 3),
                    "procCPU": round(cpu, 3),
                    "procMemory": round(2000 + 400 * wave + n * 3, 1),
                    "heapUsed": round(900 + 500 * wave, 1),
                    "heapCommitted": 1570.0,
                    "nonHeapUsed": round(180 + 10 * wave, 1),
                    "responseTime": round(15 + 120 * wave, 1),
                    "concurrentUser": round(3 + 40 * wave, 2),
                    "activeService": int(6 * wave),
                }
            )
        return out


def make_handler(state):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *a):  # 기본 접근 로그 끔 — 아래 한 줄만 찍는다
            pass

        def _send(self, status, payload, extra_headers=None):
            body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            for k, v in (extra_headers or {}).items():
                self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if urlparse(self.path).path == "/hit":
                state.record_hit(state.now())
                body = b"ok"
                self.send_response(200)
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            number = state.next_request_number()
            url = urlparse(self.path)
            auth_ok = self.headers.get("Authorization") == "Bearer " + state.args.token
            status = self._handle(url, auth_ok, number)
            print(
                f"{time.strftime('%H:%M:%S')} #{number} {url.path}"
                f"{'?' + url.query if url.query else ''} auth={'ok' if auth_ok else 'bad'} -> {status}",
                flush=True,
            )

        def _handle(self, url, auth_ok, number):
            if url.path not in ("/api/domain", "/api/realtime/instance"):
                self._send(404, {"error": "not found"})
                return 404
            if state.args.redirect:
                self._send(302, {}, {"Location": "http://127.0.0.1:9/elsewhere"})
                return 302
            if not auth_ok:
                self._send(401, {"error": "unauthorized"})
                return 401
            if state.args.delay_ms > 0:
                time.sleep(state.args.delay_ms / 1000.0)
            if state.args.fail_every and number % state.args.fail_every == 0:
                self._send(500, {"error": "boom"})
                return 500
            if url.path == "/api/domain":
                self._send(200, {"result": state.domains()})
                return 200
            raw = parse_qs(url.query).get("domain_id", [""])[0]
            try:
                domain_id = int(raw)
            except ValueError:
                self._send(400, {"error": "bad domain_id"})
                return 400
            self._send(200, {"result": state.instances(domain_id)})
            return 200

    return Handler


def parse_pod_counts(text):
    counts = [int(x) for x in text.split(",") if x.strip()]
    if not counts or any(c < 1 for c in counts):
        raise argparse.ArgumentTypeError("pod 수는 1 이상의 정수를 쉼표로 나열한다")
    return counts


def build_parser():
    p = argparse.ArgumentParser(description="라이브 검증용 가짜 Jennifer 서버")
    p.add_argument("--port", type=int, default=7900)
    p.add_argument("--token", default="tok-test-1", help="Authorization 헤더가 「Bearer <이 값>」과 다르면 401")
    p.add_argument("--delay-ms", type=int, default=1500, help="응답 지연(ms)")
    p.add_argument("--domains", type=int, default=12, help="도메인 수")
    p.add_argument("--fail-every", type=int, default=0, help="N번째 요청마다 500 (0 = 끔)")
    p.add_argument("--pod-swap-after", type=float, default=None,
                   help="S초 뒤 첫 도메인의 pod 하나를 새 이름으로 바꾼다")
    p.add_argument("--redirect", action="store_true", help="모든 요청에 302")
    p.add_argument("--follow-load", action="store_true",
                   help="tps를 GET /hit 로 받은 요청 수에서 낸다")
    p.add_argument("--tps-lag", type=float, default=0,
                   help="--follow-load일 때 tps가 실제 요청보다 늦는 초")
    p.add_argument("--pod-counts", type=parse_pod_counts, default=None,
                   help="도메인 순서대로 pod 수 (예: 20,10)")
    p.add_argument("--long-pod-names", action="store_true", help="pod 이름을 63자로")
    p.add_argument("--hot-pod", action="store_true",
                   help="첫 도메인 첫 pod의 procCPU를 1.5배로 낸다 (--pod-swap-after면 바뀌는 pod가 이 pod, 새 pod는 보통 값)")
    return p


def main():
    args = build_parser().parse_args()

    state = State(args)
    # 기본 대기열(5)로는 도메인 수십 개를 한 차례에 동시에 부를 때 연결이 거부된다.
    ThreadingHTTPServer.request_queue_size = 256
    server = ThreadingHTTPServer(("127.0.0.1", args.port), make_handler(state))
    server.daemon_threads = True
    print(
        f"fake-jennifer listening on http://127.0.0.1:{args.port} "
        f"(domains={args.domains}, delay_ms={args.delay_ms}, fail_every={args.fail_every}, "
        f"redirect={args.redirect})",
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        sys.exit(0)


if __name__ == "__main__":
    main()
