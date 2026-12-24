"""Reproduce cross-language exact parity and planner-only timings.

No model weights or effect receipts are needed. Rebuild the 512 actual study
views from the public input-only observation artifact; reuse Study27's panel
loader but choose an independent new stress seed/topologies. Original Python
arbitrary integers remain valid beyond the Rust domain: record explicit
refusals instead of saturating/truncating or changing tie behavior.
"""
import argparse
from collections import Counter
import hashlib
import importlib.util
import json
from pathlib import Path
import random
import statistics
import struct
import subprocess
import sys
import time

sys.dont_write_bytecode=True
MAX=2**32-1
SEED=0xE2B9202624

def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m

def wire(i,args,impute=False):
    graph,weights,cap,prior,obs=args
    assert len(graph)==8 and len(prior)==8 and len(weights)==3
    for j,parents in enumerate(graph):
        assert len(set(parents))==len(parents) and all(0<=p<j for p in parents)
    assert len(set(j for j,_ in obs))==len(obs)
    masks=[sum(1<<p for p in parents) for parents in graph]
    before=sum(1<<j for j,b in enumerate(prior) if b)
    seen=sum(1<<j for j,b in obs)
    values=sum(1<<j for j,b in obs if b)
    return ' '.join(map(str,[i,*masks,*weights,cap,before,seen,values,int(impute)]))

def random_cases(old):
    rng=random.Random(SEED)
    for i in range(4096):
        if i%8==0:graph=[()]*8
        elif i%8==1:graph=[()]+[(j-1,) for j in range(1,5)]+[(4,)]*3
        elif i%8==2:graph=[()]*5+[(0,1,3),(0,2,3),(1,2,3)]
        elif i%8==3:graph=[(),(),(0,1),(2,),(2,3),(4,),(0,3),(1,4)]
        elif i%8==4:graph=[tuple(range(j)) for j in range(8)]
        else:
            p=(.1,.35,.7)[i%3]
            graph=[tuple(j for j in range(k) if rng.random()<p) for k in range(8)]
        if i%13==0:weights=[MAX]*3
        elif i%13==1:weights=[MAX,MAX-1,1]
        elif i%13==2:weights=[1]*3
        elif i%13==3:weights=[rng.randrange(MAX//2,MAX+1) for _ in range(3)]
        else:weights=[rng.randrange(1,MAX+1) for _ in range(3)]
        cap=(i%8)+1
        prior=[bool(rng.randrange(2)) for _ in range(8)]
        _,scope,*_=old._observed_view(graph,weights,cap,prior,[])
        actual=[]
        if i%3:
            actual=[(j,bool(rng.randrange(2))) for j in rng.sample([k for k in range(8) if scope&(1<<k)],2)]
        yield graph,weights,cap,prior,actual

def stats(ns):
    s=sorted(ns);n=len(s)
    return dict(n=n,p50_ns=statistics.median(s),p95_ns=s[(n*95+99)//100-1])

def compare(old,fast,panel,binary,rounds,impute_only=False):
    t1=[];t2=[];expected={};ties=equal=0
    lines=[]
    for i,args in enumerate(panel):
        lines.append(wire(i,args,impute_only))
        x=old.scores(*args,impute_only=impute_only);y=fast.scores(*args,impute_only=impute_only)
        assert x==y
        den=x[old.ORDERS[0]][1]
        ns=[x[o][0] for o in old.ORDERS]
        assert all(x[o][1]==den for o in old.ORDERS)
        best=max(range(6),key=ns.__getitem__)
        ties+=sum(v==ns[best] for v in ns)>1
        equal+=len(set(ns))==1
        expected[i]=(ns,den,best)
    raw='\n'.join(lines)+'\n'
    got=subprocess.run([str(binary),'50'],input=raw,text=True,capture_output=True,check=True)
    parsed={};bench=None
    for line in got.stdout.splitlines():
        p=line.split()
        if p[0]=='S':parsed[int(p[1])]=(list(map(int,p[2:8])),int(p[8]),int(p[9]))
        elif p[0]=='B':
            valid,invalid,n=int(p[1]),int(p[2]),int(p[3])
            assert (valid,invalid)==(len(panel),0)
            bench=dict(valid=valid,n=n,p50_ns=float(p[4]),p95_ns=int(p[5]),
                       allocations=int(p[6]),reallocations=int(p[7]),allocated_bytes=int(p[8]))
        else:raise ValueError(line)
    assert parsed==expected
    assert bench['allocations']==bench['reallocations']==bench['allocated_bytes']==0
    # Bitwise converted values, though both real selectors compare integers.
    for i,(nums,den,best) in parsed.items():
        ens,ed,eb=expected[i]
        assert all(struct.pack('>d',n/den)==struct.pack('>d',en/ed) for n,en in zip(nums,ens))
    for k in range(rounds):
        for i,args in enumerate(panel):
            funcs=(old.scores,fast.scores) if (k+i)%2==0 else (fast.scores,old.scores)
            for fn in funcs:
                begin=time.perf_counter_ns()
                fn(*args,impute_only=impute_only)
                dest=t1 if fn==old.scores else t2
                dest.append(time.perf_counter_ns()-begin)
    return dict(cases=len(panel),scores_equal=len(panel)*6,bitwise_float_equal=len(panel)*6,choices_equal=len(panel),
                tied_top=ties,all_equal=equal,input_sha256=hashlib.sha256(raw.encode()).hexdigest(),
                parity_sha256=hashlib.sha256(json.dumps(parsed,sort_keys=True,separators=(',',':')).encode()).hexdigest(),
                python_baseline=stats(t1),python_fast=stats(t2),rust=bench)

def boundary(old,fast,binary):
    args=([()]*5+[(0,1),(0,2),(1,2,3)], [1,2,3], 3, [False]*8, [(0,True),(1,False)])
    panel=[]
    for bad in [MAX+1, 2**64-1, 2**64, 2**1000]:
        x=list(args);x[1]=[bad,1,1]
        assert old.scores(*x)==fast.scores(*x) # arbitrary Python int remains supported
        panel.append(x)
    # Include maximum accepted for a legal output and zero rejected.
    valid=list(args);valid[1]=[MAX]*3;panel.append(valid)
    zero=list(args);zero[1]=[0,1,1];panel.append(zero)
    raw='\n'.join(wire(i,args) for i,args in enumerate(panel))+'\n'
    got=subprocess.run([str(binary),'1'],input=raw,text=True,capture_output=True,check=True)
    lines=got.stdout.splitlines()
    assert lines[:4]==[f'E {i} InvalidWeight' for i in range(4)]
    assert lines[5]=='E 5 InvalidWeight'
    x=old.scores(*valid);n=[x[o][0] for o in old.ORDERS];den=x[old.ORDERS[0]][1]
    assert lines[4]=='S 4 '+' '.join(map(str,[*n,den,max(range(6),key=n.__getitem__)]))
    assert lines[6].split()[:4]==['B','1','5','1']
    return dict(positive_python_big_int_cases_refused=4,zero_refused=True,maximum_accepted=True,
                rejected=['2^32','2^64-1','2^64','2^1000'])

def main():
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True)
    p.add_argument('--binary',type=Path,required=True);p.add_argument('--out',type=Path,required=True)
    a=p.parse_args();d=a.studies.resolve();b=a.binary.resolve()
    old=load('baseline',d/'24-reused-observation-challenge'/'marginal_order.py')
    sys.path.insert(0,str(d/'27-speed-qualification'))
    fast=load('fast',d/'27-speed-qualification'/'marginal_fast.py')
    panel=load('panel',d/'27-speed-qualification'/'bench_marginal.py')
    actual,prior,meta=panel.study_panel(d)
    result=dict(meta=meta,stress_seed=SEED,weight_upper=MAX,
        actual=compare(old,fast,actual,b,5),
        prior=compare(old,fast,prior,b,5),
        stress=compare(old,fast,list(random_cases(old)),b,1),
        imputed=compare(old,fast,actual,b,2,True),
        weight_boundary=boundary(old,fast,b))
    a.out.write_text(json.dumps(result,sort_keys=True,indent=2)+'\n')
    print(json.dumps(result,sort_keys=True,indent=2))
if __name__=='__main__':main()
