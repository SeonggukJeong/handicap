import json,sys,time,urllib.request,statistics as st
B=sys.argv[1]; F=sys.argv[2]; delay=sys.argv[3]; VUS=int(sys.argv[4]); DUR=int(sys.argv[5]); think=int(sys.argv[6]) if len(sys.argv)>6 else 0
def req(m,p,b=None):
    r=urllib.request.Request(B+p,method=m,data=json.dumps(b).encode() if b is not None else None,headers={'content-type':'application/json'})
    return json.load(urllib.request.urlopen(r,timeout=10))
open(F,'w').write('0')
y='version: 1\nname: late\nsteps:\n  - id: 01HZ0000000000000000000001\n    type: http\n    name: a\n    request: {method: GET, url: "http://127.0.0.1:19999/"}\n'
sid=req('POST','/api/scenarios',{'yaml':y})['id']
p={'vus':VUS,'duration_seconds':DUR}
if think: p['think_time']={'min_ms':think,'max_ms':think}
rid=req('POST','/api/runs',{'scenario_id':sid,'profile':p,'env':{}})['id']
t0=time.time(); out={1:[],3:[],'edge':[]}; lag={1:[],3:[],'edge':[]}; late=0; noedge=0
while time.time()-t0<DUR-2:
    if time.time()-t0>8: open(F,'w').write(delay)
    r=req('GET',f'/api/runs/{rid}/metrics'); w=r['windows']; e=r.get('live_edge'); now=time.time()
    s={}
    for x in w: s[x['ts_second']]=s.get(x['ts_second'],0)+x['count']
    if s and time.time()-t0>14:
        m=max(s)
        late+=bool(e and e['late_workers']); noedge+=e is None
        for tr in out:
            if tr=='edge' and e is None: continue
            end=e['shown_through'] if tr=='edge' else m-tr
            k=sorted(t for t in s if t<=end)
            if len(k)>11:
                out[tr].append(s[k[-1]]/st.mean(s[t] for t in k[-11:-1])); lag[tr].append(now-k[-1])
    time.sleep(1)
open(F,'w').write('0')
for tr in out:
    v=out[tr]
    if v: print(f'delay={delay} trim={tr} n={len(v)} min={min(v):.3f} med={st.median(v):.3f} max={max(v):.3f} below0.9={sum(a<.9 for a in v)} lag_med={st.median(lag[tr]):.2f}s',flush=True)
for _ in range(20):
    r=req('GET',f'/api/runs/{rid}')
    if r['status'] not in('running','pending'): break
    time.sleep(1)
print(f'late_polls={late} no_edge_polls={noedge}')
print(rid,r['status'],r.get('message'))
