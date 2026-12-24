"""Physical matched sessions; no weights, no user files, never publish payloads.

Run with --studies (root qualification directory), --out (new local JSON).
Benchmark complete independent sessions, including temp fixture setup and cleanup,
and measure probe/repair time via an identical wrapper on both legs.
"""
import argparse
import collections
import hashlib
import importlib.util
import itertools
import json
import math
import os
from pathlib import Path
import statistics
import sys
import tempfile
import time
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode=True
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);x=importlib.util.module_from_spec(spec);spec.loader.exec_module(x);return x
def digest(v):
    return hashlib.sha256(json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()
def stats(xs):
    if not xs: return None
    s=sorted(xs);return dict(samples=len(s),p50_us=s[math.ceil(.5*len(s))-1]/1000,
        p95_us=s[math.ceil(.95*len(s))-1]/1000,mean_us=statistics.mean(s)/1000)
class APICount:
    """Count adapter-executed Python os APIs, not implicit kernel syscalls."""
    OPS={'open','close','read','write','stat','fstat','scandir','ftruncate','replace','unlink','fsync'}
    def __init__(self):self.c=collections.Counter()
    def __getattr__(self,name):
        f=getattr(os,name)
        if name not in self.OPS:return f
        def call(*args,**kwargs):
            self.c[name]+=1
            r=f(*args,**kwargs)
            if name=='read':self.c['read_bytes']+=len(r)
            elif name=='write':self.c['write_bytes']+=r
            return r
        return call

def main():
    p=argparse.ArgumentParser()
    p.add_argument('--studies',type=Path,required=True)
    p.add_argument('--out',type=Path,required=True)
    p.add_argument('--temporary-parent',type=Path,default=Path('/tmp'))
    p.add_argument('--candidate',choices=('openat2','prepared','names'),default='openat2')
    p.add_argument('--reverse-first',action='store_true')
    a=p.parse_args()
    d=a.studies.resolve()
    sys.path[:0]=[str(d/'16-goal-order-transfer'),str(d/'24-reused-observation-challenge'),str(d/'26-bounded-continual-replay')]
    import experiment as e,file_adapter,fast_file_adapter as fast,prepared_file_adapter as prep,panel26,session24,integrity
    root=a.temporary_parent.resolve()
    if a.candidate=='openat2':
        if fast._syscall is None:raise SystemExit('Linux x86_64 openat2 not qualified')
        # Prove the actual optimized path is available; reject mislabeled fallback.
        fd=fast._openat2(os.fsencode(root));os.close(fd)
    cases,proof=panel26.build(d)
    tasks=[c for c in cases if c['engine']=='file'];assert len(tasks)==192
    # Physically measure old bits, using original materialization, once outside timing.
    priors={}
    for c in tasks:
        tmp=tempfile.TemporaryDirectory(prefix='reflex28-prior-',dir=root)
        w=None
        try:
            w=file_adapter.FileAdapter(Path(tmp.name),list(c['expected']),list(c['prior']))
            src=w.read_source();dst=w.read_current()
            raw=integrity.pairs(Path(tmp.name),'file',range(8))
            assert src==c['expected'] and dst==c['prior'] and list(zip(src,dst))==raw
            priors[c['id']]=[s==b for s,b in raw]
            assert priors[c['id']]==c['old']
        finally:
            if w is not None:w.close()
            tmp.cleanup()
    class NamesOnly(prep.PreparedLayoutFileAdapter):
        _read=file_adapter.FileAdapter._read
    arms={'before':file_adapter.FileAdapter,'after':{'openat2':fast.FastFileAdapter,'prepared':prep.PreparedLayoutFileAdapter,'names':NamesOnly}[a.candidate]}
    def run(c,o,kind,mode,timing=None,api=None,independent=None):
        def materialize(x):
            z=tempfile.TemporaryDirectory(prefix='reflex28-session-',dir=root)
            try:w=kind(Path(z.name),list(x['expected']),list(x['initial']))
            except BaseException:z.cleanup();raise
            if timing is not None:
                for name in ('probe','repair'):
                    f=getattr(w,name)
                    def wrapped(*args,f=f,name=name,**kw):
                        t=time.perf_counter_ns()
                        try:return f(*args,**kw)
                        finally:timing[name].append(time.perf_counter_ns()-t)
                    setattr(w,name,wrapped)
            return z,w
        eng=SimpleNamespace(closure=e.closure,materialize=materialize)
        if api is None:
            return session24.run(eng,integrity,c,priors[c['id']],lambda _:o,mode=mode)
        underlying=fast._openat2
        def counted_openat2(path):
            api.c['openat2']+=1
            return underlying(path)
        def pairs(root,engine,indices):
            # The independent verifier remains exactly the study24 implementation.
            actual=integrity.pairs(root,engine,indices)
            independent['calls']+=1;independent['pairs']+=len(actual)
            independent['bytes']+=sum(len(s)+len(b) for s,b in actual)
            return actual
        checked=SimpleNamespace(pairs=pairs,sha=integrity.sha,pin=integrity.pin)
        with patch.object(file_adapter,'os',api),patch.object(fast,'os',api),patch.object(prep,'os',api),patch.object(fast,'_openat2',counted_openat2):
            return session24.run(eng,checked,c,priors[c['id']],lambda _:o,mode=mode)
    full=[(c,o,'reuse') for c in tasks for o in session24.ORDERS]
    # Include stale/reread controls on a preselected first ordinal subset of each split.
    control=[(c,session24.ORDERS[c['ordinal']%6],m) for c in tasks if c['ordinal']<8 for m in ('stale','reread')]
    work=full+control
    # Warm both paths on the same first three fixtures; not measured.
    for c,o,mode in work[:3]:
        for kind in arms.values():run(c,o,kind,mode)
    ts={s:{'session':[],'probe':[],'repair':[]} for s in arms}
    counts={s:collections.Counter() for s in arms}
    # Alternate which implementation goes first. Every matched pair materializes
    # an independent physical workspace and receives the same order+fault.
    evidence=[]
    for i,(c,o,m) in enumerate(work):
        got={}
        for s in (('before','after') if (i+int(a.reverse_first))%2==0 else ('after','before')):
            t=time.perf_counter_ns();got[s]=run(c,o,arms[s],m,timing=ts[s]);ts[s]['session'].append(time.perf_counter_ns()-t)
            r,_=got[s]; counts[s].update(statuses=1,logical_probes=r['probes'],effect_reads=r['effect_reads'],writes=r['writes'])
            counts[s]['status_'+r['status']]+=1
        assert got['before']==got['after'], (c['id'],o,m)
        evidence.append(got['before'])
    # Separate instrumented replay, same exact observations and effects. No API
    # instrumentation in timing phase. Record exact count of verifier reads too.
    api={s:APICount() for s in arms};ind={s:collections.Counter() for s in arms}
    for i,(c,o,m) in enumerate(work):
        for s in (('after','before') if (i+int(a.reverse_first))%2==0 else ('before','after')):
            r=run(c,o,arms[s],m,api=api[s],independent=ind[s])
            assert r==evidence[i]
    ac={s:dict(v.c) for s,v in api.items()}
    for op in ('read','read_bytes','write','write_bytes','fstat','stat','scandir','ftruncate','replace','unlink','fsync'):
        assert ac['before'].get(op,0)==ac['after'].get(op,0),op
    assert ind['before']==ind['after'] and counts['before']==counts['after']
    if a.candidate=='openat2':assert ac['after']['openat2']>0 and ac['before'].get('openat2',0)==0
    else:assert ac['after']==ac['before']
    report={
      'qualification':'RESEARCH_ONLY_LINUX_X86_64','candidate':a.candidate,'reverse_first':a.reverse_first,'temporary_parent_depth':len(root.parts),
      'cases':len(tasks),'order_trials':len(full),'control_trials':len(control),'matched_pairs_per_phase':len(work),
      'physical_session_runs':len(work)*4,'timing_runs':len(work)*2,'instrumented_runs':len(work)*2,
      'input_manifest_sha':digest([e.case_manifest(c) for c in tasks]),
      'receipt_and_audit_sha':digest(evidence),'all_session_receipts_audits_equal':True,
      'counts':{s:dict(c) for s,c in counts.items()},
      'adapter_api_calls':ac,'independent_verifier':{s:dict(c) for s,c in ind.items()},
      'latency':{s:{k:stats(v) for k,v in x.items()} for s,x in ts.items()},
      'note':'Adapter API invocations including direct openat2, not strace kernel counts; fixture setup/cleanup and independent verification in session timing; no fsync introduced.'
    }
    with a.out.open('x') as f:json.dump(report,f,indent=2,sort_keys=True);f.write('\n')
    print(json.dumps(report,indent=2,sort_keys=True))
if __name__=='__main__':main()
