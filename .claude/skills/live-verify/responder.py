#!/usr/bin/env python3
"""Latency-configurable 200 responder for handicap live verification (asyncio, HTTP/1.1).

Usage: python3 responder.py [port] [delay_ms] [close] [--body-bytes N] [--body-spread-ms M]
                            [--body-file F ...] [--content-type T]
  port      default 9999
  delay_ms  default 50  -- a non-zero delay makes report p50_ms > 0, so
            sizing / latency-phase / test-run-measure paths don't hit their
            zero-guards (the localhost sub-ms trap).
  close     optional 3rd arg. Without it the server keeps connections alive
            (mode=keepalive, default): use for normal / high-RPS / perf runs.
            With it every response carries `Connection: close` and the server
            closes the connection after it (mode=close): one new TCP connection
            per request, for connection-timing / reuse-ratio checks
            (connections_opened == requests_total, reuse_ratio = 0).
  --body-bytes N      answer with an N-byte body (`x` repeated, Content-Length: N)
                      instead of `ok`. Default: the 2-byte `ok` body.
  --body-spread-ms M  write that body in 4 pieces, sleeping M/4 ms before each, so
                      the full body arrives M ms after the headers (the headers are
                      flushed first; delay_ms still applies before them). Default 0.
  --body-file F       answer with the bytes of file F (repeat the option to rotate
                      through several bodies, one per request, in the given order).
                      `GET /__counts` then answers a JSON object {file: times served}
                      (that request is not counted). Not with --body-bytes.
  --content-type T    Content-Type of the body. Default text/plain.

A one-connection-per-request responder collapses from about a thousand req/s
(measured at 1440 req/s: 1.2% errors, p99 14.7 s) and looks like SUT
saturation, so measure throughput in keep-alive mode. macOS clamps `backlog`
to kern.ipc.somaxconn (128 by default), so close mode still hits a small accept
queue at high rates.

Any method is answered 200 text/plain `ok` (HEAD gets the headers only, with
Content-Length: 2; `--body-bytes N` answers N `x` bytes instead); request bodies (Content-Length) are read and discarded; a
request with `Transfer-Encoding: chunked` is not parsed, so the connection is
closed. Nothing is logged.
"""
import argparse
import asyncio
import json
import sys

_ap = argparse.ArgumentParser(add_help=False)
_ap.add_argument("--body-bytes", type=int, default=None)
_ap.add_argument("--body-spread-ms", type=int, default=0)
_ap.add_argument("--body-file", action="append", default=[])
_ap.add_argument("--content-type", default="text/plain")
_opts, _pos = _ap.parse_known_args(sys.argv[1:])

PORT = int(_pos[0]) if len(_pos) > 0 else 9999
DELAY_S = (int(_pos[1]) if len(_pos) > 1 else 50) / 1000.0
CLOSE = len(_pos) > 2 and _pos[2] == "close"
BODY_BYTES = _opts.body_bytes
SPREAD_S = _opts.body_spread_ms / 1000.0

CTYPE = _opts.content_type.encode()
FILES = _opts.body_file
if FILES and BODY_BYTES is not None:
    sys.exit("responder: --body-file and --body-bytes are exclusive")


def _resp(body):
    head = b"HTTP/1.1 200 OK\r\nContent-Type: %s\r\nContent-Length: %d\r\n" % (CTYPE, len(body))
    head = head + (b"Connection: close\r\n" if CLOSE else b"") + b"\r\n"
    return head, head + body, (len(body) + 3) // 4


if FILES:
    BODIES = [open(f, "rb").read() for f in FILES]
else:
    BODIES = [b"ok" if BODY_BYTES is None else b"x" * BODY_BYTES]
RESPS = [_resp(b) for b in BODIES]
COUNTS = [0] * len(BODIES)
SERVED = 0


async def handle(reader, writer):
    global SERVED
    try:
        while True:
            head = await reader.readuntil(b"\r\n\r\n")
            lines = head.split(b"\r\n")
            is_head = lines[0][:5] == b"HEAD "
            n = 0
            chunked = False
            for line in lines:
                low = line.lower()
                if low[:15] == b"content-length:":
                    n = int(line[15:].strip() or 0)
                elif low[:18] == b"transfer-encoding:" and b"chunked" in low:
                    chunked = True
            if chunked:
                break
            if n:
                await reader.readexactly(n)
            if FILES and lines[0][:16] == b"GET /__counts HT":
                body = json.dumps(dict(zip(FILES, COUNTS))).encode()
                writer.write(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n" % len(body) + body)
                await writer.drain()
                continue
            k = SERVED % len(BODIES)
            SERVED += 1
            COUNTS[k] += 1
            body = BODIES[k]
            resp_head, resp, piece = RESPS[k]
            if DELAY_S:
                await asyncio.sleep(DELAY_S)
            if is_head:
                writer.write(resp_head)
            elif SPREAD_S:
                writer.write(resp_head)
                await writer.drain()
                for i in range(4):
                    await asyncio.sleep(SPREAD_S / 4)
                    writer.write(body[i * piece:(i + 1) * piece])
                    await writer.drain()
            else:
                writer.write(resp)
            await writer.drain()
            if CLOSE or b"connection: close" in head.lower():
                break
    except (asyncio.IncompleteReadError, ConnectionError, asyncio.LimitOverrunError, ValueError):
        pass
    finally:
        writer.close()


async def main():
    srv = await asyncio.start_server(handle, "127.0.0.1", PORT, backlog=4096)
    mode = "close" if CLOSE else "keepalive"
    print(f"responder on 127.0.0.1:{PORT} delay={DELAY_S*1000:.0f}ms mode={mode} body={"/".join(str(len(b)) for b in BODIES)}B spread={SPREAD_S*1000:.0f}ms", flush=True)
    async with srv:
        await srv.serve_forever()


if __name__ == "__main__":
    asyncio.run(main())
