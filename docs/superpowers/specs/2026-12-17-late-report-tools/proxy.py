# 부하기->컨트롤러 방향만 늦추는 TCP 중계기. 지연(ms)은 파일에서 읽는다(순서 보존).
import asyncio,sys,time
LP,UP,F=int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]
def d():
    try: return float(open(F).read() or 0)/1000
    except Exception: return 0.0
async def slow(r,w):
    q=asyncio.Queue()
    async def rd():
        while (b:=await r.read(65536)): await q.put((time.monotonic(),b))
        await q.put((time.monotonic(),b''))
    t=asyncio.create_task(rd())
    while True:
        at,b=await q.get()
        while (rem:=at+d()-time.monotonic())>0: await asyncio.sleep(min(rem,0.02))
        if not b: break
        w.write(b); await w.drain()
    w.close()
async def fast(r,w):
    while (b:=await r.read(65536)): w.write(b); await w.drain()
    w.close()
async def h(r,w):
    ur,uw=await asyncio.open_connection('127.0.0.1',UP)
    await asyncio.gather(slow(r,uw),fast(ur,w),return_exceptions=True)
async def main():
    s=await asyncio.start_server(h,'127.0.0.1',LP); await s.serve_forever()
asyncio.run(main())
