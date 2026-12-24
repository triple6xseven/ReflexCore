"""Measure persistent local planner IPC, including identical framing and Python/Rust computation."""
import argparse,hashlib,json,math,os,pathlib,random,resource,statistics,subprocess,sys,time
from protocol import *
from python_worker import process
def metrics(xs):return dict(n=len(xs),p50_us=statistics.median(xs)/1000,p95_us=sorted(xs)[math.ceil(.95*len(xs))-1]/1000)
def frames(run):
    manifest=json.loads((run/'manifest.json').read_bytes());obs=json.loads((run/'observations.json').read_bytes())
    assert len(manifest)==512
    actual=[request(c,obs[str(c['id'])]['prior'],obs[str(c['id'])]['observed']) for c in manifest]
    rng=random.Random(29024);fresh=[]
    for i in range(256):
        graph=[tuple(j for j in range(k) if rng.randrange(3)==0) for k in range(8)]
        if i%7==0:graph=[tuple(range(k)) for k in range(8)]
        if i%11==0:graph=[()]*8
        scope=set()
        def visit(j):
            if j in scope:return
            scope.add(j)
            for k in graph[j]:visit(k)
        for g in (5,6,7):visit(g)
        observed=[] if i%3==0 else [(j,bool(rng.randrange(2))) for j in rng.sample(sorted(scope),2)]
        weights=[0xffffffff]*3 if i%5==0 else [rng.randint(1,0xffffffff) for _ in range(3)]
        c={'id':90000+i,'graph':graph,'weights':weights,'cap':1+i%8}
        fresh.append(request(c,[bool(rng.randrange(2)) for _ in range(8)],observed,impute=i%8==0))
    return actual,fresh
def invalid_requests(f):
    tests=[]
    for offset,value in ((0,0),(37,1),(36,2),(12,1),(32,0),(32,9),(34,1),(35,255)):
        b=bytearray(f);b[offset]=value
        if offset==34:b[35]=0
        if offset==35:b[34]=0
        tests.append(bytes(b))
    b=bytearray(f);b[20:24]=b'\0'*4;tests.append(bytes(b))
    return tests
def read_exact(f,n):
    b=bytearray()
    while len(b)<n:
        s=f.read(n-len(b))
        if not s:raise RuntimeError('worker exited or truncated response')
        b.extend(s)
    return bytes(b)
def memory(pid):
    # Linux process-resident measurements (not allocation counts). Read while
    # worker alive; includes interpreter/runtime/linked pages, not only heap.
    fields={}
    for line in pathlib.Path(f'/proc/{pid}/status').read_text().splitlines():
        if line.startswith(('VmRSS:','VmHWM:','VmSize:')):
            key,value,_=line.split();fields[key[:-1]]=int(value)
    return fields
def child_cpu():
    r=resource.getrusage(resource.RUSAGE_CHILDREN);return r.ru_utime+r.ru_stime
def evaluate(cmd,fs,expected,*,timed):
    before=child_cpu();t0=time.perf_counter_ns()
    p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
    def exchange(f):
        p.stdin.write(f);p.stdin.flush();res=read_exact(p.stdout,RESPONSE.size);unpack_response(res);return res
    try:
        # First response timing includes startup; not a hot latency.
        got=exchange(fs[0]);assert got==expected[0]
        startup=time.perf_counter_ns()-t0
        times=[]
        for i,(f,exp) in enumerate(zip(fs,expected)):
            t=time.perf_counter_ns();got=exchange(f);elapsed=time.perf_counter_ns()-t
            assert got==exp,(i,cmd);times.append(elapsed)
        mem=memory(p.pid)
        p.stdin.close();assert p.wait(timeout=5)==0,p.stderr.read()
        assert p.stdout.read()==b''
        return dict(startup_first_us=startup/1000,hot=metrics(times),child_cpu_ms=(child_cpu()-before)*1000,rss_kib=mem,checked=len(fs))
    finally:
        if p.poll() is None:p.kill();p.wait()
def main():
    a=argparse.ArgumentParser();a.add_argument('--run',type=pathlib.Path,required=True);a.add_argument('--native',type=pathlib.Path,required=True);a.add_argument('--out',type=pathlib.Path,required=True);a.add_argument('--rounds',type=int,default=5);a=a.parse_args()
    actual,stress=frames(a.run);bad=invalid_requests(actual[0]);ref=[process(f) for f in actual+stress+bad]
    assert all(unpack_response(b)[1]==0 for b in ref[:-len(bad)]) and all(unpack_response(b)[1]==1 for b in ref[-len(bad):])
    cmds={'python':[sys.executable,str(pathlib.Path(__file__).with_name('python_worker.py'))],'native':[str(a.native.resolve())]}
    for cmd in cmds.values():
        results=evaluate(cmd,actual+stress+bad,ref,timed=False)
        # Truncated frame and EOF: leave zero output, exit 2.
        p=subprocess.run(cmd,input=actual[0][:-1],capture_output=True,timeout=5);assert p.returncode==2 and not p.stdout
        p=subprocess.run(cmd,input=b'',capture_output=True,timeout=5);assert p.returncode==0 and not p.stdout
    rounds={k:[] for k in cmds}
    # All request/response exchanges awaited sequentially; no queue/batch
    # advantage and no subprocess launch per request. Use identical rotation.
    for j in range(a.rounds):
        fs=actual[j:]+actual[:j];fs=fs*4;expected=[process(f) for f in fs]
        for k in (list(cmds) if j%2==0 else list(reversed(cmds))):
            rounds[k].append(evaluate(cmds[k],fs,expected,timed=True))
    out=dict(qualification='REVIEW_ONLY',actual_cases=len(actual),stress_cases=len(stress),malformed_cases=len(bad),all_exact=True,request_bytes=REQUEST.size,response_bytes=RESPONSE.size,
             fixture_sha=hashlib.sha256(b''.join(actual+stress+bad)).hexdigest(),response_sha=hashlib.sha256(b''.join(ref)).hexdigest(),rounds=rounds,
             summary={k:{'median_hot_p50_us':statistics.median([r['hot']['p50_us'] for r in v]),'median_hot_p95_us':statistics.median([r['hot']['p95_us'] for r in v]),'median_startup_first_us':statistics.median([r['startup_first_us'] for r in v]),'median_child_cpu_ms':statistics.median([r['child_cpu_ms'] for r in v]),'median_VmRSS_KiB':statistics.median([r['rss_kib']['VmRSS'] for r in v]),'median_VmHWM_KiB':statistics.median([r['rss_kib']['VmHWM'] for r in v])} for k,v in rounds.items()},
             note='whole request/response IPC p50/p95 includes parent validation equally, child CPU includes one warmup+startup; process RSS and HWM from Linux /proc while idle, no file effects or runtime installation')
    a.out.write_text(json.dumps(out,indent=2,sort_keys=True)+'\n');print(json.dumps(out['summary'],indent=2))
if __name__=='__main__':main()
