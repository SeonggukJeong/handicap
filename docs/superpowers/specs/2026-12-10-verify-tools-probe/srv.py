import asyncio

conns = 0
reqs = 0


async def handle(r, w):
    global conns, reqs
    conns += 1
    try:
        while True:
            head = await r.readuntil(b"\r\n\r\n")
            reqs += 1
            path = head.split(b" ")[1].decode()
            if path.startswith("/slow"):
                await asyncio.sleep(0.010)
                n = 1 << 20
                w.write(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % n)
                await w.drain()
                chunk = n // 16
                for _ in range(16):
                    await asyncio.sleep(0.300 / 16)
                    w.write(b"x" * chunk)
                    await w.drain()
            elif path.startswith("/wait3"):
                await asyncio.sleep(3.0)
                w.write(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                await w.drain()
            elif path.startswith("/drop"):
                break
            elif path.startswith("/err"):
                w.write(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")
                await w.drain()
            elif path.startswith("/stat"):
                b = b"%d %d" % (conns, reqs)
                w.write(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(b) + b)
                await w.drain()
            else:
                await asyncio.sleep(0.020)
                w.write(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                await w.drain()
    except Exception:
        pass
    finally:
        w.close()


async def main():
    s = await asyncio.start_server(handle, "127.0.0.1", 18765)
    async with s:
        await s.serve_forever()


asyncio.run(main())
