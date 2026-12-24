"""Triangular, asymmetric sharing challenge for benign dependency evaluation.

All candidate generation, view decontamination and split pins precede any physical
trial. Construction mixes high-goal and cheaper-goal-favoring readiness regimes;
it does not score/rank outcomes or discard ambiguous tasks.
"""
from collections import Counter
import hashlib, importlib.util, itertools, json, random, sys
from pathlib import Path
BASE=0xDD52202612240000
ROLES=('file_fit','file_eval','sqlite_fit','sqlite_eval')
GOALS=(5,6,7)
ORDERS=tuple(itertools.permutations(GOALS))

def stable(x):return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()
def load(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def reach(g):
    v=[]
    if len(g)!=8:raise ValueError('eight-node graph required')
    for n,parents in enumerate(g):
        if len(set(parents))!=len(parents) or any(type(i)is not int or not 0<=i<n for i in parents):raise ValueError('expected topological graph')
        v.append({n}.union(*(v[p] for p in parents)))
    return v
def probe_indices(c):
    paths=reach(c['graph']);s=set(c['scope'])
    if s!=set.union(*(paths[i] for i in GOALS)):raise ValueError('scope disagrees with closure')
    if not s<=set(c['grant']):return ()
    return tuple(sorted(s,key=lambda i:(-sum(i in paths[g] for g in GOALS),i))[:2])
def pre_effect_views(c,selector=probe_indices):
    public={k:c[k] for k in ('graph','scope','grant')}
    obs=tuple(selector(public))
    if obs!=probe_indices(public):raise ValueError('non-contract observation selector')
    p=c['old'];v=p.copy()
    for i in obs:v[i]=c['initial'][i]==c['expected'][i]
    return p,v
def candidate(role,ordinal):
    if role not in ROLES or type(ordinal) is not int or not 0<=ordinal<1000:raise ValueError('invalid case')
    rid=ROLES.index(role);seed=BASE+0x10000*rid+ordinal;r=random.Random(seed)
    eng=role.split('_')[0];fit=role.endswith('_fit')
    g=[() for _ in range(8)]
    heavy,left,right=r.sample(GOALS,3)
    if fit:
        a,b,u,v,w=r.sample(range(5),5)
        g[heavy]=tuple(sorted((a,b,u)))
        g[left]=tuple(sorted((a,v)))
        g[right]=tuple(sorted((b,w)))
        # Shared nodes a,b serve distinct pairs. A third node is private to
        # each goal. Two cheap goals have no overlap with each other.
        h_private=(u,);lower_private=(v,w);wide=(a,b)
    else:
        # Draw one five-node topological numbering of roots a,b,c and a nested
        # join (a,b)->d->e. The highest-weight goal now requires all a,b,d,e.
        # Both lower goals require c; each shares a different root with H.
        perm=r.sample(range(5),5)
        chain=sorted(perm[:4]);a,b,d,e=chain[0],chain[1],chain[2],chain[3]
        if r.randrange(2):a,b=b,a
        c=perm[4]
        g[d]=tuple(sorted((a,b)));g[e]=(d,);g[heavy]=(e,)
        g[left]=tuple(sorted((a,c)));g[right]=tuple(sorted((b,c)))
        h_private=(d,e);lower_private=(c,);wide=(a,b)
    high=r.randint(9,45);weights=[0]*3
    weights[heavy-5]=high
    for goal in (left,right):weights[goal-5]=r.randint(high//2+1,high-1)
    cap=r.choice((3,4));mask=[True]*5+[False]*3
    scenario=r.randrange(3)
    if scenario==0:
        # Largest costs exactly the available write budget; all low-only
        # requirements are ready. Which order to take is consequential.
        missing=list(h_private)+r.sample(wide,cap-1-len(h_private))
        for i in missing:mask[i]=False
    elif scenario==1:
        # Largest private branch is inexpensive; low-only requirements are
        # stale. Nested eval has shared c, with a possible private write on H.
        for i in lower_private:mask[i]=False
        if not fit and cap==4:mask[r.choice(h_private)]=False
    else:
        # An independently randomized mixed regime including occasional valid
        # goal rows; source/target stale patterns still vary by adapter.
        mask=[bool(r.randrange(2)) for _ in range(8)]
    old=mask.copy()
    for i in r.sample(range(8),r.randint(1,2) if eng=='file' else r.randint(3,5)):old[i]=not old[i]
    expected=[]
    for i in range(8):
        expected.append(hashlib.sha512(f'asymmetric-sharing-v1:{seed}:{i}'.encode()+b''.join(expected[p] for p in g[i])).digest())
    def bytes_for(bits,tag):return [b if good else hashlib.sha512(f'{tag}:{seed}:{i}'.encode()).digest() for i,(b,good) in enumerate(zip(expected,bits))]
    scope=sorted(set.union(*(reach(g)[j] for j in GOALS)))
    fault={0:'unknown',5:'revoked',9:'blocked'}.get(ordinal%16,'none')
    return dict(id=60000+rid*1000+ordinal,split=role,engine=eng,ordinal=ordinal,graph=g,weights=weights,cap=cap,
                expected=expected,initial=bytes_for(mask,'current'),prior=bytes_for(old,'old'),old=old,scope=scope,
                grant=[i for i in scope if fault!='blocked' or i!=5],fault=fault)

def historical(studies):
    s=Path(studies).resolve();older=s/'16-goal-order-transfer'
    sys.path.insert(0,str(older))
    try:p24=load('panel25_s24',s/'24-reused-observation-challenge'/'panel24.py')
    finally:sys.path.pop(0)
    e,single,double=p24.historical(s)
    old24,_=p24.build(s)
    return e,single,double+old24

def ordinary_control(studies):
    # Previous challenge holdouts may assess retention. They are NOT novel
    # independent evaluation, nor permitted as new fit rows.
    return [c for c in historical(studies)[2] if c['id']>=50000 and c['split'].endswith('_eval')]

def build(studies,select_probes=probe_indices):
    e,single,double=historical(studies)
    key=lambda c,v:stable(sorted(e.features(c,o,v) for o in ORDERS))
    used={key(c,c['old']) for c in single}
    used.update(key(c,v) for c in double for v in pre_effect_views(c))
    old_n=len(used)
    if (len(single),len(double),old_n)!=(752,512,1525):raise ValueError('prior input panel changed')
    payloads={b for c in single+double for b in c['expected']}
    fresh=[];stats={};keys=[];dropped=[]
    for role in ROLES:
        selected=[]
        for i in range(1000):
            c=candidate(role,i)
            k=[key(c,v) for v in pre_effect_views(c,select_probes)]
            if set(k)&used:dropped.append(c['id']);continue
            if len(set(c['expected']))!=8 or payloads.intersection(c['expected']):raise ValueError('payload collision')
            used.update(k);keys.append(k);payloads.update(c['expected']);fresh.append(c);selected.append(c)
            if len(selected)==64:break
        if len(selected)!=64:raise ValueError('disjoint pool exhausted')
        stats[role]={'ids':[c['id'] for c in selected],'faults':dict(Counter(c['fault'] for c in selected))}
    return fresh,dict(new_cases=len(fresh),historical_cases=len(single)+len(double),historical_decision_orbits=old_n,
                     unique_new_orbits=len(used)-old_n,cross_case_overlap=0,distinct_expected_payloads=len(payloads),
                     selected_ids_sha256=stable([c['id'] for c in fresh]),view_pairs_sha256=stable(keys),rejected_ids=dropped,panels=stats)
if __name__=='__main__':print(json.dumps(build(sys.argv[1])[1],sort_keys=True,indent=2))
