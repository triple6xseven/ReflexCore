"""Fresh request/response equivalence and isolated child process memory/CPU."""
import argparse,copy,hashlib,json,math,os,resource,statistics,struct,subprocess,sys,time
from pathlib import Path
sys.dont_write_bytecode=True
def measure(studies,src,binary,panel):
    sys.path.insert(0,str(src));import protocol as p
    rows=json.loads(panel.read_bytes());valid=[];expected=[]
    for c in rows:
        for impute in (False,True):
            b=p.request(c,c['prior'],c['observed'],impute=impute);q=c['impute' if impute else 'exact']
            valid.append(b);expected.append((c['id'],0,q['pick'],q['denominator'],q['numerators']))
    # Minimal source-level aliases must refuse before mask conversion.
    x=copy.deepcopy(rows[1]);x['graph'][2]=[0,0]
    try:p.request(x,x['prior'],x['observed'])
    except ValueError:pass
    else:raise AssertionError('duplicate parent carried into another bit')
    for obs in ([(5,True),(5,False)],[(5,True),(6,2)],[(5,False),(6,True),(7,False)]):
        try:p.request(rows[0],rows[0]['prior'],obs)
        except ValueError:pass
        else:raise AssertionError('invalid observation encoded')
    bad=[]
    for offset,value in [(0,0),(37,1),(38,1),(39,1),(36,2),(12,1),(32,0),(32,9),(34,1),(35,1)]:
        b=bytearray(valid[0]);b[offset]=value
        if offset==35:b[34]=0
        bad.append(bytes(b))
    b=bytearray(valid[0]);b[20:24]=b'\0'*4;bad.append(bytes(b))
    # Keep errors and successful frames interleaved to prove no stale state leaks.
    for i,b in enumerate(bad):
        j=2*i+1;valid.insert(j,b);expected.insert(j,(p.REQUEST.unpack(b)[1],1,255,0,[0]*6))
    env={**os.environ,'PYTHONPATH':str(studies/'27-speed-qualification'),'PYTHONDONTWRITEBYTECODE':'1'}
    cmds={'python':[sys.executable,str(src/'python_worker.py')],'native':[str(binary)]}
    def start(kind):return subprocess.Popen(cmds[kind],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env)
    def exchange(child,b):
        child.stdin.write(b);child.stdin.flush();out=child.stdout.read(p.RESPONSE.size);assert len(out)==p.RESPONSE.size;return out
    def procmem(pid):
        raw=Path(f'/proc/{pid}/status').read_text();return {z.split()[0].rstrip(':'):int(z.split()[1]) for z in raw.splitlines() if z.startswith(('VmRSS:','VmHWM:','VmSize:'))}
    def children_cpu():
        a=resource.getrusage(resource.RUSAGE_CHILDREN);return (a.ru_utime+a.ru_stime)*1000
    def pct(xs,q):return sorted(xs)[math.ceil(len(xs)*q)-1]
    result={k:[] for k in cmds}
    for kind in cmds:
        for n in (1,39):
            c=start(kind);out,err=c.communicate(valid[0][:n]);assert c.returncode==2 and not out
        c=start(kind);out,err=c.communicate(b'');assert c.returncode==0 and not out
    def bench(kind):
        c0=children_cpu();t0=time.perf_counter_ns();child=start(kind);first=exchange(child,valid[0]);cold=(time.perf_counter_ns()-t0)/1e3
        assert p.unpack_response(first)==expected[0]
        times=[];h=hashlib.sha256()
        for b,want in zip(valid,expected):
            t=time.perf_counter_ns();out=exchange(child,b);times.append((time.perf_counter_ns()-t)/1e3)
            assert p.unpack_response(out)==want;h.update(out)
        idle_mem=procmem(child.pid);child.stdin.close();assert child.wait()==0 and child.stdout.read()==b''
        return dict(n=len(times),cold_first_us=cold,hot_us={'p50':statistics.median(times),'p95':pct(times,.95),'min':min(times),'max':max(times)},
                    idle_process_kib=idle_mem,child_cpu_ms=children_cpu()-c0,response_sha=h.hexdigest())
    for i in range(3):
        kinds=list(cmds) if i%2==0 else list(reversed(cmds))
        for kind in kinds:result[kind].append(bench(kind))
    assert len({r['response_sha'] for v in result.values() for r in v})==1
    return dict(cases=len(rows),valid_frames=2*len(rows),invalid_frames=len(bad),truncated_and_eof_controls=6,serialization_controls=4,rounds=result)
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for k in ('studies','source','binary','panel'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();print(json.dumps(measure(a.studies,a.source,a.binary,a.panel),sort_keys=True,indent=2))
