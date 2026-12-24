"""Independent fit-only compiled replay equivalence and matched process CPU timing."""
import argparse,hashlib,importlib.util,json,math,random,statistics,struct,sys,time
from pathlib import Path
def load(n,p):
    spec=importlib.util.spec_from_file_location(n,p);x=importlib.util.module_from_spec(spec);spec.loader.exec_module(x);return x
def raw_bank(replay,n,seed):
    r=random.Random(seed);keys=[];rows=[]
    for i in range(n):
        keys.append(replay.KEY.pack(seed+i,0,1))
        x=[r.choice([-1.,-.5,-2.**-1000,-0.,0.,0.,.5,1.]) for _ in range(22)]
        rows.append(replay.VEC.pack(*x,r.uniform(-1,1),r.uniform(-1,1)))
    return tuple(keys),b''.join(rows),{}
def bitwise_models(a,b):
    if a[1]!=b[1] or set(a[0])!=set(b[0]):return False
    for k in a[0]:
        x,y=a[0][k],b[0][k]
        if {n:v for n,v in x.items() if n!='coefficients'}!={n:v for n,v in y.items() if n!='coefficients'}:return False
        if struct.pack('<22d',*x['coefficients'])!=struct.pack('<22d',*y['coefficients']):return False
    return True
def main(studies,src):
    replay=load('r',studies/'26-bounded-continual-replay'/'replay26.py')
    rank=load('k',studies/'25-frozen-residual-ranker'/'residual_ranker.py')
    fast=load('fast',src/'compiled_replay.py')
    parity=[]
    for j in range(7):
        a,b=raw_bank(replay,1+j,60000+j*100),raw_bank(replay,2+j,50000+j*100)
        prior=[(-0. if i%2 else 2.**-1000) if j==0 else ((i-11)/13.) for i in range(22)]
        x=replay._train(rank,a,b,prior);y=fast.train(replay,rank,a,b,prior)
        assert bitwise_models(x,y)
        parity.append({'current':len(a[0]),'replay':len(b[0]),'steps_each':x[0]['warm_current']['steps']})
    # Fit-only exact source data, same pinned original schedule. No eval/report data access.
    fixture=load('fixture',src/'fixture.py')
    r,k,args,pin=fixture.setup(studies)
    a=r._bank(k,args['current_pairs'],args['current_fit_ids'],False)
    b=r._bank(k,args['replay_pairs'],args['replay_fit_ids'],True)
    p=k._checked_model(args['prior_model'])[0]
    def separate():
        return r._train(k,a,b,p)
    def compiled():
        return fast.train(r,k,a,b,p)
    x=separate();assert bitwise_models(x,compiled()) and x[1]==pin['schedule_sha256']
    assert {k:r.digest(v) for k,v in x[0].items()}==pin['model_sha256']
    samples={'before':[],'after':[]}
    for i in range(5):
        seq=[('before',separate),('after',compiled)]
        if i%2:seq.reverse()
        for key,f in seq:
            t=time.process_time_ns();v=f();dt=(time.process_time_ns()-t)/1e6
            assert bitwise_models(x,v);samples[key].append(dt)
    print(json.dumps(dict(synthetic_controls=parity,studies_26_fit=dict(current=len(a[0]),replay=len(b[0]),steps_each=x[0]['warm_current']['steps'],model_sha256=pin['model_sha256'],schedule_sha256=pin['schedule_sha256']),
                    timing_kernel_cpu_ms={k:dict(median=statistics.median(v),samples=v) for k,v in samples.items()}),indent=2,sort_keys=True))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--source',type=Path,required=True);a=p.parse_args();main(a.studies,a.source)
