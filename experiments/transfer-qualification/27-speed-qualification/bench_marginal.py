"""Reproduce the exact comparison on Study26 inputs and independent stress plans.

Uses only input-side observations, never effect receipts or utility labels.
Timing is a local Python microbenchmark (interleaved, alternating first arm),
not Windows/Studio latency. Counts reflect algebraic states/order outcomes,
not machine instructions. Actual observed views include absent probes.
"""
import argparse
import base64
from collections import Counter
import cProfile
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import pstats
import random
import statistics
import struct
import sys
import time

sys.dont_write_bytecode=True
import marginal_fast as new


def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
    return module


def load_obs(studies):
    directory=studies/'26-bounded-continual-replay'/'compact'
    meta=json.loads((directory/'index.json').read_bytes())['observations.json']
    enc=b''.join(base64.b64decode((directory/f).read_bytes().strip(),validate=True)
                 for f in meta['parts'])
    assert hashlib.sha256(enc).hexdigest()==meta['compressed_sha256']
    raw=gzip.decompress(enc)
    assert len(raw)==meta['bytes'] and hashlib.sha256(raw).hexdigest()==meta['sha256']
    return json.loads(raw),meta['sha256']


def study_panel(studies):
    panel26=load('panel26',studies/'26-bounded-continual-replay'/'panel26.py')
    panel25=load('panel25',studies/'25-frozen-residual-ranker'/'panel25.py')
    cases,_=panel26.build(studies); prior,_=panel25.build(studies)
    retention=[c for c in prior if c['split'].endswith('_eval')]
    assert len(cases)==384 and len(retention)==128
    obs,pin=load_obs(studies)
    assert set(obs)=={str(c['id']) for c in cases+retention}
    out=[];previous=[];missing=0
    for c in cases+retention:
        observed=obs[str(c['id'])];assert observed['prior']==c['old']
        actual=observed['observed']
        if not actual:missing+=1
        else:
            assert [i for i,_ in actual]==list(panel25.probe_indices(c))
            assert all(b==(c['expected'][i]==c['initial'][i]) for i,b in actual)
        args=(c['graph'],c['weights'],c['cap'],c['old'])
        out.append(args+(actual,));previous.append(args+([],))
    return out,previous,dict(cases=len(out),fresh=len(cases),retention=len(retention),
                             no_observation=missing,pin=pin)


def stress(old,n=4096):
    rng=random.Random(0x5EED2603)
    for i in range(n):
        if i%7==0:
            # Empty prerequisite groups and scope of exactly three records.
            graph=[()]*8
        elif i%7==1:
            # Fully shared five-node chain.
            graph=[()]+[(j-1,) for j in range(1,5)]+[(4,)]*3
        elif i%7==2:
            # The maximum possible number of occupied membership classes.
            graph=[()]*5+[(0,1,2),(0,3,4),(1,3)]
        else:
            p=(.1,.3,.5,.75)[i%4]
            graph=[tuple(j for j in range(k) if rng.random()<p) for k in range(8)]
        if i%11==0: weights=[rng.randrange(1,4)]*3
        elif i%11==1: weights=[rng.randrange(2**53,2**54) for _ in range(3)]
        else: weights=[rng.randrange(1,100) for _ in range(3)]
        cap=(i%8)+1
        prior=[bool(rng.randrange(2)) for _ in range(8)]
        _,scope,_,_=old._observed_view(graph,weights,cap,prior,[])
        actual=[]
        if i%2:
            actual=[(j,bool(rng.randrange(2))) for j in rng.sample([k for k in range(8) if scope&(1<<k)],2)]
        yield graph,weights,cap,prior,actual


def _lat(ns):
    s=sorted(ns);return dict(samples=len(s),p50_us=statistics.median(s)/1000,
                              p95_us=s[(len(s)*95+99)//100-1]/1000,
                              total_ms=sum(s)/1e6)


def evaluate(old,panel,rounds,impute_only=False):
    stats=Counter();t1=[];t2=[];sha=hashlib.sha256()
    for p,args in enumerate(panel):
        b=old.scores(*args,impute_only=impute_only)
        a=new.scores(*args,impute_only=impute_only)
        assert b==a,(args,b,a)
        num=max(v[0] for v in b.values())
        stats['cases_with_top_tie']+=sum(v[0]==num for v in b.values())>1
        stats['all_equal_cases']+=len(set(b.values()))==1
        bo=max(old.ORDERS,key=lambda o:b[o][0]);ao=max(new.ORDERS,key=lambda o:a[o][0]);assert bo==ao
        if impute_only: assert old.pick_imputed(*args)==new.pick_imputed(*args)==bo
        else: assert old.pick_order(*args)==new.pick_order(*args)==bo
        for o in old.ORDERS:
            bn,bd=b[o];an,ad=a[o]
            assert struct.pack('>d',bn/bd)==struct.pack('>d',an/ad)
        sha.update(repr((b,bo)).encode())
        stats.update(new.operation_counts(*args,impute_only=impute_only))
    for k in range(rounds):
        for i,args in enumerate(panel):
            funcs=(old.scores,new.scores) if (k+i)%2==0 else (new.scores,old.scores)
            for fn in funcs:
                begin=time.perf_counter_ns()
                fn(*args,impute_only=impute_only)
                dest=t1 if fn==old.scores else t2
                dest.append(time.perf_counter_ns()-begin)
    return dict(cases=len(panel),scores_equal=len(panel)*6,bitwise_float_equal=len(panel)*6,
                order_equal=len(panel),parity_sha=sha.hexdigest(),counts=dict(stats),
                before=_lat(t1),after=_lat(t2),
                p50_ratio=statistics.median(t1)/statistics.median(t2),
                p95_ratio=sorted(t1)[(len(t1)*95+99)//100-1]/sorted(t2)[(len(t2)*95+99)//100-1])


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--studies',type=Path,required=True)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--rounds',type=int,default=5)
    a=parser.parse_args()
    old=load('old_marginal',a.studies/'24-reused-observation-challenge'/'marginal_order.py')
    actual,prior,meta=study_panel(a.studies);randoms=list(stress(old))
    prof=cProfile.Profile()
    prof.enable()
    for args in actual:old.scores(*args)
    prof.disable()
    stat=pstats.Stats(prof)
    top=[]
    for key,details in sorted(stat.stats.items(),key=lambda x:x[1][2],reverse=True)[:8]:
        _,_,selftime,total,_=details
        top.append(dict(function=Path(key[0]).name+':'+str(key[1])+' '+key[2],
                        calls=details[1],self_ms=selftime*1000,cumulative_ms=total*1000))
    result=dict(meta=meta,baseline_profile=top,
                actual=evaluate(old,actual,a.rounds),prior=evaluate(old,prior,a.rounds),
                random=evaluate(old,randoms,1),imputed=evaluate(old,actual,2,impute_only=True))
    a.out.write_text(json.dumps(result,sort_keys=True,indent=2)+'\n')
    print(json.dumps(result,sort_keys=True,indent=2))


if __name__=='__main__':main()
