"""Fresh checker timing and full-session paired physical regression."""
import argparse,collections,hashlib,itertools,json,math,os,platform,sqlite3,statistics,time
from pathlib import Path
import types
from fixtures import setup,cohort
import witness_fast

def stat(xs):
    return {'samples':len(xs),'p50_us':statistics.median(xs),'p95_us':sorted(xs)[math.ceil(.95*len(xs))-1],
            'min_us':min(xs),'max_us':max(xs),'raw_us':xs}

def timed(f):
    a=time.perf_counter_ns()
    v=f()
    return v,(time.perf_counter_ns()-a)/1000

def run(studies):
    s,e,session,old,new=setup(studies)
    cases=cohort(s)
    sid=old.pin([c['id'] for c in cases])
    arms={'before':old,'after':new}
    raw={name:collections.defaultdict(list) for name in arms}
    raw_hash=hashlib.sha256()
    for c in cases:
        temp,w=e.materialize(c)
        root=Path(temp.name);eng=c['engine']
        try:
            # Raw checker microbenchmarks: both request shapes in every case.
            requests=(tuple(range(8)),tuple(range(7,-1,-1)),(7,1))
            for ids in requests:
                expected=[(c['expected'][i],c['initial'][i]) for i in ids]
                for arm in arms.values():
                    assert arm.pairs(root,eng,ids)==expected
                for repetition in range(8):
                    order=['before','after'] if repetition%2==0 else ['after','before']
                    for name in order:
                        obs,t=timed(lambda:arms[name].pairs(root,eng,ids))
                        assert obs==expected
                        raw[name][(eng,len(ids))].append(t)
                for i,(l,r) in zip(ids,expected):
                    raw_hash.update(bytes((i,))+l+r)
        finally:w.close();temp.cleanup()
    phases={name:collections.defaultdict(list) for name in arms}
    totals={name:collections.defaultdict(list) for name in arms}
    counts={name:collections.Counter() for name in arms}
    receipts=[];status=collections.Counter();snapshots=0;selected_rows=0
    pin=hashlib.sha256()
    def trial(arm,c,order):
        observations=[]
        def read(root,engine,indices):
            # Capture only duration inside read call; preserve the exact bytes
            # for paired comparison outside the timed witness path.
            ids=tuple(indices)
            t=time.perf_counter_ns()
            pairs=arm.pairs(root,engine,indices)
            elapsed=(time.perf_counter_ns()-t)/1000
            observations.append((ids,pairs,elapsed))
            return pairs
        scoped=types.SimpleNamespace(**{**vars(arm),'pairs':read})
        r,elapsed=timed(lambda:session.run(e,scoped,c,tuple(c['old']),lambda _:order,'reuse'))
        return r,observations,elapsed
    # Warm some complete runs (not counted).
    for eng in ('file','sqlite'):
        c=next(c for c in cases if c['engine']==eng and c['fault']=='none')
        for arm in arms.values():trial(arm,c,e.ORDERS[0])
    for n,(c,o) in enumerate(itertools.product(cases,e.ORDERS)):
        both={}
        for name in (['before','after'] if n%2==0 else ['after','before']):
            result,obs,t=trial(arms[name],c,o)
            both[name]=(result,[(ids,pairs) for ids,pairs,_ in obs])
            phases[name][(c['engine'],'before')].append(obs[0][2])
            phases[name][(c['engine'],'after')].append(obs[-1][2])
            if len(obs)==3:phases[name][(c['engine'],'planning')].append(obs[1][2])
            totals[name][(c['engine'],'session')].append(t)
            totals[name][(c['engine'],'witness_total')].append(sum(t for _,_,t in obs))
            counts[name][c['engine']+'_independent_reads']+=len(obs)
            counts[name][c['engine']+'_pair_rows']+=sum(len(ids) for ids,_,_ in obs)
            if c['engine']=='sqlite':
                counts[name]['sqlite_selects_from_request_shapes']+=(sum(1 if len(ids)==8 else len(ids) for ids,_,_ in obs) if name=='after' else sum(len(ids) for ids,_,_ in obs))
        assert both['before']==both['after'],(c['id'],o)
        receipt,audit=both['before'][0]
        status[(c['engine'],receipt['status'])]+=1
        receipts.append(both['before'][0])
        for ids,pairs in both['before'][1]:
            snapshots+=1;selected_rows+=len(pairs)
            pin.update(bytes(ids))
            for a,b in pairs:pin.update(a+b)
    flatten=lambda d:{name:{'/'.join(map(str,key)):stat(v) for key,v in row.items()} for name,row in d.items()}
    return dict(python=platform.python_version(),sqlite=sqlite3.sqlite_version,platform=platform.platform(),
                cpu_affinity=sorted(os.sched_getaffinity(0)),variant='full-eight-only',timer='wall perf_counter_ns, paired AB/BA per case/order; p95 nearest rank',
                reference_sha=witness_fast.REFERENCE_SHA,candidate_sha=hashlib.sha256(Path(witness_fast.__file__).read_bytes()).hexdigest(),
                case_pin=sid,cases=len(cases),orders=6,physical_sessions=2*len(receipts),
                exact_receipt_audit_pairs=len(receipts),receipt_audit_pin=old.pin(receipts),
                statuses={'/'.join(k):v for k,v in status.items()},
                matching_independent_snapshots=snapshots,matching_pair_rows=selected_rows,raw_snapshot_content_pin=pin.hexdigest(),
                raw_fixture_expected_pin=raw_hash.hexdigest(),counts={name:dict(v) for name,v in counts.items()},
                raw_checker=flatten(raw),phases=flatten(phases),session=flatten(totals))

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument('--studies',type=Path,required=True)
    p.add_argument('--out',type=Path,required=True)
    args=p.parse_args()
    if hasattr(os,"sched_getaffinity"):
        allowed=sorted(os.sched_getaffinity(0));os.sched_setaffinity(0,{allowed[-2] if len(allowed)>1 else allowed[0]})
    r=run(args.studies)
    with args.out.open('x') as out:json.dump(r,out,sort_keys=True,indent=2,allow_nan=False)
    print(json.dumps({k:v if k not in ('raw_checker','phases','session') else {name:{key:{q:t for q,t in v.items() if q!='raw_us'} for key,v in row.items()} for name,row in v.items()} for k,v in r.items()},indent=2))
