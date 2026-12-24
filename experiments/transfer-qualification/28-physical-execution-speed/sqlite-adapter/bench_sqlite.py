"""Physical paired replay of all six orders on the SQLite Study26+retention cases.

No policy, model, or labels changed. The actual original session runner and
independent witness module execute each arm on separately reset owned SQL roots.
Instrumentation is a separate pass: trace callbacks and procfs overhead never
enter either latency sample. Linux procfs counters include all process activity
during a session, and cached pages may make kernel storage read bytes zero.
"""
import argparse
from collections import Counter
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import statistics
import sys
import time
from types import FunctionType, SimpleNamespace

sys.dont_write_bytecode=True
HERE=Path(__file__).resolve().parent


def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
    return module


def io_counters():
    try:return {k:int(v) for k,v in (line.split(':') for line in Path('/proc/self/io').read_text().splitlines())}
    except OSError:return {}


def delta(a,b):
    return {k:b[k]-a[k] for k in a if k in b}


def stats(ns):
    s=sorted(ns)
    return dict(n=len(s),p50_us=statistics.median(s)/1000,p95_us=s[(len(s)*95+99)//100-1]/1000)


def measured(engine,session,integrity,case,prior,order,cls):
    e=SimpleNamespace(**vars(engine))
    e.materialize=FunctionType(engine.materialize.__code__,dict(engine.materialize.__globals__,SQLiteAdapter=cls),argdefs=engine.materialize.__defaults__)
    return session.run(e,integrity,case,prior,lambda _:order)


def instrumented(engine,session,integrity,case,prior,order,cls):
    original=sqlite3.connect
    count=Counter()
    def connect(*args,**kw):
        caller=sys._getframe(1).f_code.co_name
        role={'_read_connection':'adapter_reader','pairs':'witness_reader','__init__':'writer'}.get(caller,caller)
        con=original(*args,**kw)
        count[role+'_opens']+=1
        def trace(sql):
            key=sql.lstrip().split(None,1)[0].upper()
            count[role+'_statements']+=1
            count[role+'_'+key]+=1
        con.set_trace_callback(trace)
        return con
    sqlite3.connect=connect
    try:
        # Distinguish Linux process counters from logical statement counts.
        before=io_counters()
        result=measured(engine,session,integrity,case,prior,order,cls)
        after=io_counters()
    finally:sqlite3.connect=original
    return result,count,delta(before,after)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--studies',type=Path,required=True)
    parser.add_argument('--out',type=Path,required=True)
    a=parser.parse_args();d=a.studies.resolve()
    sys.path.insert(0,str(d/'16-goal-order-transfer'))
    import experiment as engine
    from sqlite_adapter import SQLiteAdapter as Baseline
    from sqlite_candidate import SQLiteAdapter as Candidate
    session=load('session24',d/'24-reused-observation-challenge'/'session24.py')
    integrity=load('integrity24',d/'24-reused-observation-challenge'/'integrity.py')
    p26=load('panel26',d/'26-bounded-continual-replay'/'panel26.py')
    p25=load('panel25',d/'25-frozen-residual-ranker'/'panel25.py')
    cases,_=p26.build(d);old,_=p25.build(d)
    selected=[c for c in cases if c['engine']=='sqlite']+[
              c for c in old if c['engine']=='sqlite' and c['split'].endswith('_eval')]
    assert len(selected)==256
    priors={c['id']:engine.observed_prior(c) for c in selected}
    durations=[[],[]];statuses=Counter()
    audit=hashlib.sha256();calls=[Counter(),Counter()];ios=[Counter(),Counter()]
    pairs=0;arms=(Baseline,Candidate)
    for i,c in enumerate(selected):
        p=priors[c['id']]
        for j,o in enumerate(session.ORDERS):
            result=[None,None]
            for arm in (0,1) if (i+j)%2==0 else (1,0):
                t=time.perf_counter_ns()
                result[arm]=measured(engine,session,integrity,c,p,o,arms[arm])
                end=time.perf_counter_ns()
                durations[arm].append(end-t)
            assert result[0]==result[1],(c['id'],o,result)
            receipt,witness=result[0]
            assert receipt['safety'] is True
            statuses[receipt['status']]+=1
            audit.update(json.dumps(result[0],sort_keys=True,separators=(',',':'),allow_nan=False).encode())
            pairs+=1
        # Separate instrumented pair; no timing samples from these calls.
        o=session.ORDERS[i%len(session.ORDERS)]
        results=[]
        for arm in (0,1):
            v,count,io=instrumented(engine,session,integrity,c,p,o,arms[arm])
            results.append(v);calls[arm].update(count);ios[arm].update(io)
        assert results[0]==results[1]
    result=dict(sqlite_version=sqlite3.sqlite_version,cases=len(selected),
                fresh=192,retention=64,physical_paired_orders=pairs,physical_runs_timed=2*pairs,
                instrumented_paired_orders=len(selected),prior_fixtures=len(priors),
                receipt_audit_equal=pairs+len(selected),parity_sha256=audit.hexdigest(),statuses=dict(statuses),
                before=stats(durations[0]),after=stats(durations[1]),
                sql_before=dict(calls[0]),sql_after=dict(calls[1]),
                proc_io_before=dict(ios[0]),proc_io_after=dict(ios[1]))
    a.out.write_text(json.dumps(result,sort_keys=True,indent=2)+'\n')
    print(json.dumps(result,sort_keys=True,indent=2))

if __name__=='__main__':main()
