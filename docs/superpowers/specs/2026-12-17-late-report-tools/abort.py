import json,sys,time,urllib.request
B='http://127.0.0.1:18099'; F=sys.argv[1]
def req(m,p,b=None):
    r=urllib.request.Request(B+p,method=m,data=json.dumps(b).encode() if b is not None else None,headers={'content-type':'application/json'})
    t=urllib.request.urlopen(r,timeout=10).read(); return json.loads(t) if t else None
y='version: 1\nname: late\nsteps:\n  - id: 01HZ0000000000000000000001\n    type: http\n    name: a\n    request: {method: GET, url: "http://127.0.0.1:19999/"}\n'
sid=req('POST','/api/scenarios',{'yaml':y})['id']
rid=req('POST','/api/runs',{'scenario_id':sid,'profile':{'vus':6,'duration_seconds':60},'env':{}})['id']
time.sleep(8); open(F,'w').write(sys.argv[2]); time.sleep(12)
def tail():
    s={}
    for w in req('GET',f'/api/runs/{rid}/report')['windows']: s[w['ts_second']]=s.get(w['ts_second'],0)+w['count']
    return [s[k] for k in sorted(s)][-8:]
req('POST',f'/api/runs/{rid}/abort'); t=time.time()
while True:
    r=req('GET',f'/api/runs/{rid}')['status']
    if r!='running': break
    time.sleep(.1)
print('terminal',r,round(time.time()-t,2),'s'); 
for i in range(8): print(round(time.time()-t,1),tail()); time.sleep(1)
open(F,'w').write('0')
