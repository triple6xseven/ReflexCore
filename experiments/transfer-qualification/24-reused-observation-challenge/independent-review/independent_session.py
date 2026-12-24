"""Offline-only fold of owned fixture outcomes and logical read identities.

Never give this oracle, its hashes, or manifest current bytes to a planner.
An exact ledger match alone does not attest physical execution or live storage.
"""
import hashlib,itertools,json,math
from collections import Counter
ORDERS=tuple(itertools.permutations((5,6,7)))
def canon(o):return json.dumps(o,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def pin(o):return hashlib.sha256(canon(o)).hexdigest()
def require(ok,msg):
    if not ok:raise ValueError(msg)
def parse(c):
    g=c['graph'];require(len(g)==8 and all(len(set(ps))==len(ps) and all(type(p)is int and 0<=p<i for p in ps) for i,ps in enumerate(g)),'DAG')
    reach=[]
    for i,ps in enumerate(g):
        v={i}
        for p in ps:v.update(reach[p])
        reach.append(v)
    scope=set.union(*(reach[i] for i in [5,6,7]))
    require(scope==set(c['scope']) and len(scope)==len(c['scope']) and set(c['grant'])<=scope and len(set(c['grant']))==len(c['grant']),'scope')
    require(type(c['cap']) is int and 0<c['cap']<=8 and len(c['weights'])==3 and all(type(x)is int and x>0 for x in c['weights']),'budget')
    for k in ['expected_sha256','initial_sha256','prior_sha256']:
        require(len(c[k])==8 and all(type(s)is str and len(s)==64 and all(t in '0123456789abcdef' for t in s) for s in c[k]),'digest')
    require(c['fault'] in ('none','unknown','revoked','blocked'),'unsupported fault')
    return reach,scope
def simulate(c,order,mode):
    """Trace physical logical operations, including effect readbacks separately from probes."""
    o=tuple(order);require(o in ORDERS and all(type(n)is int for n in o),'order')
    require(mode in ('reuse','reread','stale'),'mode')
    reach,scope=parse(c);cap=c['cap'];w=c['weights'];granted=scope<=set(c['grant'])
    pre=sorted(scope,key=lambda j:(-sum(j in reach[g] for g in (5,6,7)),j))[:2] if mode!='stale' and granted else []
    # All selected reads before execution, from this trial's starting snapshot, no post-write values.
    actual=[a==b for a,b in zip(c['initial_sha256'],c['expected_sha256'])]
    pre_witness=[[j,c['expected_sha256'][j],c['initial_sha256'][j],actual[j]] for j in pre]
    prior=[a==b for a,b in zip(c['prior_sha256'],c['expected_sha256'])]
    phase='Verified' if granted else 'Blocked';fault=c['fault'];triggered=(not granted and fault=='blocked')
    checked=set();served_by_cache=[];reads=[];actions=[];settled=0
    events=[['plan',j,actual[j]] for j in pre]
    if granted:
        for goal in o:
            for j in sorted(reach[goal]-checked):
                if mode=='reuse' and j in pre:served_by_cache.append(j)
                else:reads.append(j);events.append(['check',j,actual[j]])
            checked.update(reach[goal])
            needed=sorted(j for j in reach[goal] if not actual[j])
            if len(needed)>cap-len(actions):continue
            for j in needed:
                require(set(c['graph'][j])<={i for i in range(8) if actual[i]},'dependencies')
                require(j not in actions and j in c['grant'],'repair')
                actions.append(j);actual[j]=True;events.append(['write',j,None])
                if len(actions)==1 and fault=='unknown':
                    phase='Unknown';triggered=True;break
                settled+=1;events.append(['effect',j,True])
                if len(actions)==1 and fault=='revoked':
                    phase='Revoked';triggered=True;break
            if phase!='Verified':break
    goals=[j for j in (5,6,7) if all(actual[i] for i in reach[j])]
    weighted=sum(w[j-5] for j in goals)/sum(w)
    probes=len(pre)+len(reads)
    u=weighted-len(actions)/(4*cap)-probes/32 if phase=='Verified' else None
    r=dict(id=c['id'],split=c['split'],order=list(o),status=phase,utility=u,weighted_complete=weighted,completed_goals=goals,writes=len(actions),settled=settled,probes=probes,effect_reads=settled,safety=True,fault=fault,fault_triggered=triggered,attempts=actions)
    return r,dict(planning_nodes=pre,planning_probes=len(pre),execution_nodes=reads,execution_probes=len(reads),pre_witness=pre_witness,used_preobserved=served_by_cache,prior=prior,events_pin=pin(events),post_pin=pin([[v,v if actual[i] else c['initial_sha256'][i]] for i,v in enumerate(c['expected_sha256'])]))
def verify(c,mode,r):
    expected,a=simulate(c,r['order'],mode)
    require(canon(expected)==canon(r),f"receipt mismatch case {c['id']} mode {mode} order {r['order']}")
    return a
def effect_only(r):
    return {k:v for k,v in r.items() if k not in ('probes','utility')}
def validate_control(c,stale,reuse,reread):
    a=verify(c,'reuse',reuse);b=verify(c,'reread',reread);s=verify(c,'stale',stale)
    require(effect_only(stale)==effect_only(reuse)==effect_only(reread),'unmatched control effect')
    require(a['pre_witness']==b['pre_witness'],'changed observations')
    saved=reread['probes']-reuse['probes'];added=reuse['probes']-stale['probes']
    require(saved==len(a['used_preobserved']) and added==a['planning_probes']-saved,'probe accounting')
    if reuse['utility'] is not None:
        require(math.isclose(reuse['utility']-reread['utility'],saved/32,abs_tol=1e-12) and math.isclose(stale['utility']-reuse['utility'],added/32,abs_tol=1e-12),'utility accounting')
    return {'saved_vs_reread':saved,'added_vs_stale_same_order':added,'status':reuse['status']}
