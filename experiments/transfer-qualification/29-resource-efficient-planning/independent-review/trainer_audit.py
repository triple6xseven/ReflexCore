"""Independent audit of exact compiled replay and low-memory kernel on admitted fit only."""
import argparse,importlib.util,json,math,random,statistics,struct,subprocess,sys,time,tracemalloc,gc
from pathlib import Path
sys.dont_write_bytecode=True
def load(n,p):
    spec=importlib.util.spec_from_file_location(n,p);x=importlib.util.module_from_spec(spec);sys.modules[n]=x;spec.loader.exec_module(x);return x
def setup(studies,new):
    p27=studies/'27-speed-qualification'/'trainer'
    fixture=load('fixture',p27/'fixture.py')
    r,k,args,pin=fixture.setup(studies)
    a=r._bank(k,args['current_pairs'],args['current_fit_ids'],False)
    b=r._bank(k,args['replay_pairs'],args['replay_fit_ids'],True)
    p=k._checked_model(args['prior_model'])[0]
    prev=load('compiled27',p27/'compiled_replay.py');cand=load('compiled29',new)
    if hasattr(cand,'bind'):
        import types
        cand=types.SimpleNamespace(train=cand.bind(prev))
    return r,k,a,b,p,pin,prev,cand
def raw_bank(r,n,seed):
    rng=random.Random(seed);keys=[];rows=[]
    for i in range(n):
        keys.append(r.KEY.pack(seed+i,0,1))
        x=[rng.choice([-1.,-.5,-2.**-1000,-0.,0.,0.,.5,1.]) for _ in range(22)]
        rows.append(r.VEC.pack(*x,rng.uniform(-1,1),rng.uniform(-1,1)))
    return tuple(keys),b''.join(rows),{}
def bitwise(a,b):
    if a[1]!=b[1] or set(a[0])!=set(b[0]):return False
    for k in a[0]:
        x,y=a[0][k],b[0][k]
        if {n:v for n,v in x.items() if n!='coefficients'}!={n:v for n,v in y.items() if n!='coefficients'}:return False
        if struct.pack('<22d',*x['coefficients'])!=struct.pack('<22d',*y['coefficients']):return False
    return True
def proc(pid):
    fields={}
    for line in Path(f'/proc/{pid}/status').read_text().splitlines():
        p=line.split()
        if p and p[0] in ('VmRSS:','VmHWM:'):fields[p[0][:-1]]=int(p[1])
    return fields
def child(studies,new,arm):
    r,k,a,b,p,pin,prev,cand=setup(studies,new)
    kernel=prev.train if arm=='before' else cand.train
    gc.collect()
    print('READY',flush=True)
    sys.stdin.readline()
    result=kernel(r,k,a,b,p)
    assert {n:r.digest(v) for n,v in result[0].items()}==pin['model_sha256'] and result[1]==pin['schedule_sha256']
    print('DONE',flush=True)
    sys.stdin.readline()
def rss(studies,new,arm):
    cmd=[sys.executable,__file__,'--studies',str(studies),'--candidate',str(new),'--child',arm]
    p=subprocess.Popen(cmd,text=True,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
    assert p.stdout.readline().strip()=='READY'
    start=proc(p.pid);p.stdin.write('\n');p.stdin.flush()
    # Read completion pipe nonblocking while polling true process RSS, not heap counters.
    import select
    observed=[start['VmRSS']]
    while not select.select([p.stdout],[],[],.003)[0]:observed.append(proc(p.pid)['VmRSS'])
    assert p.stdout.readline().strip()=='DONE'
    end=proc(p.pid);observed.append(end['VmRSS'])
    p.stdin.write('\n');p.stdin.flush();assert p.wait()==0
    return {'ready_kib':start,'done_kib':end,'max_sampled_rss_kib':max(observed),'samples':len(observed),'approx_sampled_increment_kib':max(observed)-start['VmRSS']}
def main(studies,new):
    r,k,a,b,p,pin,prev,cand=setup(studies,new)
    expected=r._train(k,a,b,p)
    assert {n:r.digest(v) for n,v in expected[0].items()}==pin['model_sha256'] and expected[1]==pin['schedule_sha256']
    assert bitwise(expected,prev.train(r,k,a,b,p)) and bitwise(expected,cand.train(r,k,a,b,p))
    synthetic=[]
    for j in range(9):
        x,y=raw_bank(r,j+1,72000+j*100),raw_bank(r,j+2,61000+j*100)
        prior=[(-0. if i%2 else 2.**-1000) if j==0 else ((i-11)/13.) for i in range(22)]
        actual=r._train(k,x,y,prior);assert bitwise(actual,cand.train(r,k,x,y,prior))
        synthetic.append({'current':len(x[0]),'replay':len(y[0]),'steps_each':actual[0]['warm_current']['steps']})
    cpu={'before':[],'after':[]};fs={'before':prev.train,'after':cand.train}
    for i in range(7):
        order=list(fs) if i%2==0 else list(reversed(fs))
        for arm in order:
            gc.collect();t=time.process_time_ns();x=fs[arm](r,k,a,b,p);dt=(time.process_time_ns()-t)/1e6
            assert bitwise(expected,x);cpu[arm].append(dt)
    trace={}
    for arm,kernel in fs.items():
        gc.collect();tracemalloc.start();x=kernel(r,k,a,b,p);cur,peak=tracemalloc.get_traced_memory();tracemalloc.stop()
        assert bitwise(expected,x);trace[arm]={'current_bytes':cur,'peak_bytes':peak}
    print(json.dumps(dict(synthetic_checks=synthetic,fit_only={'current':len(a[0]),'replay':len(b[0]),'base_digest':pin['prior_sha256'],'models':pin['model_sha256'],'schedule':pin['schedule_sha256'],'updates_each':pin['steps_each']},
        timing_cpu_ms={arm:dict(samples=v,median=statistics.median(v),sample_range=[min(v),max(v)]) for arm,v in cpu.items()},
        tracemalloc=trace,sampled_rss_isolated={arm:rss(studies,new,arm) for arm in fs}),sort_keys=True,indent=2))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--candidate',type=Path,required=True);p.add_argument('--child',choices=['before','after']);a=p.parse_args()
    if a.child:child(a.studies,a.candidate,a.child)
    else:main(a.studies,a.candidate)
