import json,subprocess,sys,time,urllib.request,urllib.error,http.server,threading,os
S=sys.argv[1]
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        b=json.dumps({"items":[{"id":1,"a":1}]}).encode(); s.send_response(200); s.send_header("content-type","application/json"); s.send_header("content-length",str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(*a): pass
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1",18473),H).serve_forever,daemon=True).start()
def go(name,path):
    db=f"{S}/app-{name}.db"
    if os.path.exists(db): os.remove(db)
    p=subprocess.Popen(["./target/debug/controller","--db",db,"--rest","127.0.0.1:18471","--grpc","127.0.0.1:18472"],stdout=subprocess.DEVNULL,stderr=open(f"{S}/app-{name}.log","w"))
    try:
        for _ in range(60):
            try: urllib.request.urlopen("http://127.0.0.1:18471/api/scenarios",timeout=1); break
            except Exception: time.sleep(.2)
        y="version: 1\nname: x\nsteps:\n  - id: 0123456789ABCDEFGHJKMNPQRS\n    type: http\n    name: p\n    request: {method: GET, url: \"http://127.0.0.1:18473/\"}\n    extract:\n      - {from: body, var: t, path: \"%s\"}\n"%path
        t=time.time()
        try:
            r=urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:18471/api/test-runs",json.dumps({"scenario_yaml":y,"env":{}}).encode(),{"content-type":"application/json"}),timeout=40); d=json.load(r); out=("ok",str(d["steps"][0]["error"])[:90],d["steps"][0]["extracted"])
        except urllib.error.HTTPError as e: out=(e.code,e.read()[:200])
        except Exception as e: out=(type(e).__name__,str(e)[:80])
        time.sleep(.5); print(name,len(path),"B",f"{time.time()-t-.5:.2f}s",out,"process exit code:",p.poll(),open(f"{S}/app-{name}.log").read()[-90:].strip() if p.poll() is not None else "alive",flush=True)
    finally:
        if p.poll() is None: p.terminate(); p.wait()
        os.remove(db) if os.path.exists(db) else None
go("plain","$.items[?@.id==1].a"); go("nest14","$[?"*14+"@"+"]"*14); go("paren2000","$[?"+"("*2000+"@.a"+")"*2000+"]"); go("paren400","$[?"+"("*400+"@.a"+")"*400+"]")
