"""Generate study-23 structural shift and choose disjoint input views before effects."""
from __future__ import annotations
from collections import Counter
import hashlib
import importlib.util
import itertools
import json
from pathlib import Path
import random
import sys

BASE = 0xDB48202612240000
ROLES = ('file_fit','file_eval','sqlite_fit','sqlite_eval')
GOALS = (5,6,7)
ORDERS = tuple(itertools.permutations(GOALS))

def stable(x):
    return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()

def load_at(name, file):
    s=importlib.util.spec_from_file_location(name,file)
    m=importlib.util.module_from_spec(s);s.loader.exec_module(m);return m

def closures(graph):
    out=[]
    if len(graph)!=8: raise ValueError('eight-node fixture required')
    for n,parents in enumerate(graph):
        if len(set(parents))!=len(parents) or any(type(p)is not int or not 0<=p<n for p in parents):
            raise ValueError('not a topologically sorted DAG')
        out.append(frozenset({n}).union(*(out[p] for p in parents)))
    return out

def probe_indices(c):
    """Policy input: graph, declared scope and grant ONLY; no bytes, fault, or current mask."""
    closed=closures(c['graph']);scope=set(c['scope']);grant=set(c['grant'])
    if scope!=set.union(*(set(closed[g]) for g in GOALS)):
        raise ValueError('scope disagrees with dependency closure')
    if not scope<=grant: return ()
    return tuple(sorted(scope,key=lambda j:(-sum(j in closed[g] for g in GOALS),j))[:2])

def candidate(role,ordinal):
    if role not in ROLES or type(ordinal)is not int or not 0<=ordinal<1000:
        raise ValueError('outside case namespace')
    rid=ROLES.index(role);seed=BASE+0x10000*rid+ordinal;r=random.Random(seed)
    eng=role.split('_')[0];training=role.endswith('_fit')
    g=[() for _ in range(8)]
    # Legacy has at most one parent on every internal node. Fit contains exactly
    # one two-parent join on node 4. Evaluation contains a nested pair, 3→4.
    for i in range(1,4):
        if r.randrange(3)<(1 if eng=='file' else 2):g[i]=(r.randrange(i),)
    if training:g[4]=tuple(sorted(r.sample(range(4),2)))
    else:
        g[3]=tuple(sorted(r.sample(range(3),2)))
        g[4]=(r.randrange(3),3)
    for i in GOALS:
        count=r.randrange(1,3) if eng=='file' else r.randrange(2,4)
        g[i]=tuple(sorted(r.sample(range(5),count)))
    # Ensure joins are decision-relevant, not disconnected incidental nodes.
    if not any(4 in g[i] for i in GOALS):
        chosen=r.choice(GOALS);g[chosen]=tuple(sorted(g[chosen][1:]+(4,)))
    w=[r.randrange(1,6) for _ in GOALS];cap=r.randrange(2,6)
    exp=[]
    for i in range(8):
        exp.append(hashlib.sha512(f'observation-shift-v1:{seed}:{i}'.encode()+b''.join(exp[p] for p in g[i])).digest())
    mask=[bool(r.randrange(2)) for _ in range(8)]
    if all(mask[g] for g in GOALS):mask[r.choice(GOALS)]=False
    old=mask.copy()
    for i in r.sample(range(8),r.randrange(1,3) if eng=='file' else r.randrange(3,6)):old[i]=not old[i]
    def materialized(visible,tag):
        return [v if bit else hashlib.sha512(f'{tag}:{seed}:{i}'.encode()).digest() for i,(v,bit) in enumerate(zip(exp,visible))]
    reach=closures(g);scope=sorted(set.union(*(set(reach[i]) for i in GOALS)))
    fault={0:'unknown',5:'revoked',9:'blocked'}.get(ordinal%16,'none')
    grant=[i for i in scope if fault!='blocked' or i!=5]
    return dict(id=40000+rid*1000+ordinal,split=role,engine=eng,ordinal=ordinal,graph=g,weights=w,cap=cap,
                expected=exp,initial=materialized(mask,'initial-miss'),prior=materialized(old,'prior-miss'),old=old,
                scope=scope,grant=grant,fault=fault)

def pre_effect_views(c,selector):
    # Used solely for partition construction and never supplied as measured inputs.
    minimal={k:c[k] for k in ('graph','scope','grant')}
    indices=tuple(selector(minimal))
    if indices!=probe_indices(minimal):raise ValueError('selector does not implement frozen contract')
    old=c['old'];mixed=old.copy()
    for j in indices:mixed[j]=c['initial'][j]==c['expected'][j]
    return old,mixed

def key(c,mask,eng):
    return stable(sorted(eng.features(c,o,mask) for o in ORDERS))

def build(studies,select_probes=probe_indices):
    """Return generated cases and a before-execution audit, independent of trial outcomes."""
    studies=Path(studies).resolve();older=studies/'16-goal-order-transfer'
    sys.path.insert(0,str(older))
    try:eng=load_at('split23_engine16',older/'experiment.py')
    finally:sys.path.pop(0)
    s21=load_at('split23_study21',studies/'21-continual-replay'/'experiment.py')
    s22=load_at('split23_study22',studies/'22-selective-arbitration'/'experiment.py')
    old16=list(eng.cases());base,splits=eng.BASE,eng.SPLITS
    eng.BASE,eng.SPLITS=s21.BASE,s21.SPLITS;old21=list(eng.cases())
    eng.BASE,eng.SPLITS=base,splits;old22,_=s22.generate_panel(eng,s21)
    old=old16+old21+old22;orbits={key(c,c['old'],eng) for c in old}
    old_n=len(orbits);old_struct={s21.fingerprint(c) for c in old}
    old_bytes={v for c in old for v in c['expected']}
    if (len(old),old_n)!=(752,752):raise ValueError('changed historical baseline')
    fresh=[];stats={};all_orbits=[];rejected=[]
    for role in ROLES:
        accepted=[];coincide=0
        for ordinal in range(1000):
            c=candidate(role,ordinal);prior,mixed=pre_effect_views(c,select_probes)
            a,b=key(c,prior,eng),key(c,mixed,eng)
            if {a,b} & orbits:
                rejected.append(c['id']);continue
            if s21.fingerprint(c) in old_struct or any(v in old_bytes for v in c['expected']):
                raise ValueError('case structure or bytes collide despite distinct model orbits')
            orbits.update((a,b));old_struct.add(s21.fingerprint(c));old_bytes.update(c['expected'])
            coincide+=int(a==b);fresh.append(c);accepted.append(c['id']);all_orbits.append([a,b])
            if len(accepted)==64:break
        if len(accepted)!=64:raise ValueError('predeclared pool exhausted')
        stats[role]={'accepted':len(accepted),'first':accepted[0],'last':accepted[-1],'ids_sha256':stable(accepted),
                     'coincident_views_within_case':coincide,'faults':dict(Counter(c['fault'] for c in fresh if c['split']==role))}
    return fresh,dict(previous_cases=len(old),previous_unique_orbits=old_n,new_cases=len(fresh),
                      unique_new_orbits=len(orbits)-old_n,cross_case_overlap=0,
                      selected_ids_sha256=stable([c['id'] for c in fresh]),view_pairs_sha256=stable(all_orbits),
                      distinct_expected_payloads=len(old_bytes),rejected_ids=rejected,panels=stats)
if __name__=='__main__':
    import argparse
    parser=argparse.ArgumentParser();parser.add_argument('studies',type=Path);args=parser.parse_args()
    print(json.dumps(build(args.studies)[1],sort_keys=True,indent=2))
