"""Reproduce the v22 pre-outcome case manifest and certify no repeated network view."""
import sys,os,pathlib,json,importlib.util,collections
sys.dont_write_bytecode=True
from view_guard import six_vector_key,visible_key,stable
root=pathlib.Path(os.environ.get('QUALIFICATION',pathlib.Path(__file__).resolve().parents[2]))
sys.path.insert(0,str(root/'16-goal-order-transfer'));import experiment as e
s=importlib.util.spec_from_file_location('study21',root/'21-continual-replay'/'experiment.py')
p=importlib.util.module_from_spec(s);s.loader.exec_module(p)
def verify():
    keep_base,keep_splits=e.BASE,e.SPLITS
    try:
        cases16=list(e.cases());e.BASE,e.SPLITS=p.BASE,p.SPLITS;cases21=list(e.cases())
        seen=set();reference=set();stats={};legacy=cases16+cases21
        for c in legacy:
            seen.add(six_vector_key(c,c['old'],e));reference.add(visible_key(c,c['old']))
        stats['legacy']={'cases':len(legacy),'orbits':len(seen),'rational_orbits':len(reference)}
        e.BASE=0xDA46202612240000
        e.SPLITS=tuple((name,1024,eng) for eng in ('file','sqlite') for name in (eng+'_cal',eng+'_eval'))
        accepted={name:[] for name,_,_ in e.SPLITS};rejected=collections.Counter()
        oldbytes={v for c in legacy for v in c['expected']};oldstruct={p.fingerprint(c) for c in legacy}
        for c in e.cases():
            key=c['split'];chunk=accepted[key]
            if len(chunk)>=128:continue
            k=six_vector_key(c,c['old'],e);r=visible_key(c,c['old'])
            if (k in seen)!=(r in reference):raise ValueError('inconsistent reference orbit')
            if k in seen:rejected[key]+=1;continue
            if any(v in oldbytes for v in c['expected']) or p.fingerprint(c) in oldstruct:raise ValueError('physical case equal')
            c['id']+=30000;chunk.append((c['id'],k));seen.add(k);reference.add(r)
            oldstruct.add(p.fingerprint(c));oldbytes.update(c['expected'])
        assert all(len(v)==128 for v in accepted.values())
        stats['panels']={k:{'accepted':len(v),'rejected':rejected[k],'last_id':v[-1][0],'ids_sha':stable([i for i,_ in v])} for k,v in accepted.items()}
        stats['combined']={'cases':sum(map(len,accepted.values())),'distinct_legacy_and_new':len(seen),'ids_sha':stable([i for v in accepted.values() for i,_ in v]),'distinct_expected_bytes':len(oldbytes)}
        return stats
    finally:e.BASE,e.SPLITS=keep_base,keep_splits
if __name__=='__main__':print(json.dumps(verify(),indent=2,sort_keys=True))
