"""Pre-outcome challenge construction; fixed roots, three goals, competing repair budgets."""
from collections import Counter
import hashlib, importlib.util, itertools, json, random, sys
from pathlib import Path
BASE=0xDC50202612240000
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
    if role not in ROLES or type(ordinal)is not int or not 0<=ordinal<1000:raise ValueError('invalid case')
    rid=ROLES.index(role);seed=BASE+0x10000*rid+ordinal;r=random.Random(seed)
    eng=role.split('_')[0];fit=role.endswith('_fit')
    g=[() for _ in range(8)]
    private=sorted(r.sample(range(5),3));shared=sorted(set(range(5))-set(private))
    heavy,left,right=r.sample(GOALS,3)
    if fit:
        g[heavy]=tuple(private)
        g[left]=g[right]=tuple(shared)
    else:
        # Keep three private heavy requirements and the pair's common branch,
        # but turn both into reachable joins and add a single private/low bridge.
        g[private[2]]=tuple(private[:2]);g[shared[1]]=(shared[0],)
        g[heavy]=(private[2],);g[left]=(shared[1],)
        g[right]=tuple(sorted((shared[1],private[0])))
    # Largest need not outweigh the two smaller together; weights are integers,
    # utility ranges and the 13-feature contract are unchanged.
    high=r.randint(10,36);weights=[0]*3
    weights[heavy-5]=high
    for goal in (left,right):weights[goal-5]=r.randint(high//2+1,high-1)
    cap=r.choice((3,4));mask=[True]*5+[False]*3
    # Draw branch readiness before task execution. Both regimes are represented,
    # avoiding a benchmark where "always ignore the highest weight" is sufficient.
    regime=r.randrange(2)
    if regime==0:
        for i in r.sample(private,cap-1):mask[i]=False
        for i in r.sample(shared,r.randrange(cap-1)):mask[i]=False
    else:
        for i in shared:mask[i]=False
        # With one inexpensive heavy goal a mixed heavy/light plan may beat the pair.
        for i in r.sample(private,r.randrange(2)):mask[i]=False
    old=mask.copy()
    for i in r.sample(range(8),r.randint(1,2) if eng=='file' else r.randint(3,5)):old[i]=not old[i]
    expected=[]
    for i in range(8):
        expected.append(hashlib.sha512(f'competing-work-v1:{seed}:{i}'.encode()+b''.join(expected[p] for p in g[i])).digest())
    def bytes_for(bits,tag):return [b if good else hashlib.sha512(f'{tag}:{seed}:{i}'.encode()).digest() for i,(b,good) in enumerate(zip(expected,bits))]
    scope=sorted(set.union(*(reach(g)[j] for j in GOALS)))
    fault={0:'unknown',5:'revoked',9:'blocked'}.get(ordinal%16,'none')
    return dict(id=50000+rid*1000+ordinal,split=role,engine=eng,ordinal=ordinal,graph=g,weights=weights,cap=cap,
                expected=expected,initial=bytes_for(mask,'current'),prior=bytes_for(old,'old'),old=old,scope=scope,
                grant=[i for i in scope if fault!='blocked' or i!=5],fault=fault)
def historical(studies):
    s=Path(studies).resolve();older=s/'16-goal-order-transfer'
    sys.path.insert(0,str(older))
    try:e=load('panel24_e16',older/'experiment.py')
    finally:sys.path.pop(0)
    s21=load('panel24_s21',s/'21-continual-replay'/'experiment.py')
    s22=load('panel24_s22',s/'22-selective-arbitration'/'experiment.py')
    s23=load('panel24_s23',s/'23-current-observations'/'panel23.py')
    old16=list(e.cases());base,splits=e.BASE,e.SPLITS
    e.BASE,e.SPLITS=s21.BASE,s21.SPLITS;old21=list(e.cases());e.BASE,e.SPLITS=base,splits
    old22,_=s22.generate_panel(e,s21);old23,_=s23.build(s)
    return e,old16+old21+old22,old23
def ordinary_control(studies):
    # Reuse an existing named snapshot: these are NOT novel holdouts.
    return [c for c in historical(studies)[2] if c['split'].endswith('_eval')]
def build(studies,select_probes=probe_indices):
    e,single,double=historical(studies)
    key=lambda c,v:stable(sorted(e.features(c,o,v) for o in ORDERS))
    used={key(c,c['old']) for c in single}
    used.update(key(c,v) for c in double for v in pre_effect_views(c))
    old_n=len(used)
    if (len(single),len(double),old_n)!=(752,256,1133):raise ValueError('prior input panel changed')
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
