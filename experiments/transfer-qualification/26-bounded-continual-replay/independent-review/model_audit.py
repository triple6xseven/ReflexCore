"""Independent reimplementation of the Study 26 schedule; no runner/model imports."""
import hashlib, math, random, struct
from itertools import permutations
ORDERS=tuple(permutations((5,6,7)))
def bank(rows,allocation,limit):
    by_key={}
    for r in rows:
        k=struct.pack('<IBB',r['id'],ORDERS.index(tuple(r['left'])),ORDERS.index(tuple(r['right'])))
        if k in by_key or r['id'] not in allocation:raise ValueError('duplicate/foreign source')
        d=tuple(a-b for a,b in zip(r['left_features'],r['right_features']))+(r['left_score']-r['right_score'],r['left_utility']-r['right_utility'])
        by_key[k]=(allocation[r['id']],d)
    if limit is None:keys=sorted(by_key)
    else:
        keys=sorted(k for s in ('file_fit','sqlite_fit') for k in sorted([q for q,(kind,_) in by_key.items() if kind==s],key=lambda q:(hashlib.sha256(b'replay26-fit-buffer-v1:'+q).digest(),q))[:limit])
    return keys,[by_key[k][1] for k in keys]
def cycle(size,seed):
    rng=random.Random(seed)
    while True:
        ids=list(range(size));rng.shuffle(ids)
        yield from ids
def reconstruct(v,old,current_rows,old_rows,current_fit,old_fit):
    ck,cs=bank(current_rows,current_fit,None);ok,os=bank(old_rows,old_fit,256)
    n=20*len(cs)
    old_init=old['coefficients']
    arms={name:(old_init.copy() if name.startswith('warm') else [0.]*22) for name in ('warm_current','warm_replay','reset_replay','scratch_replay')}
    h=hashlib.sha256()
    for i,j,k,_ in zip(cycle(len(ck),26024),cycle(len(ck),26025),cycle(len(ok),26026),range(n//2)):
        h.update(ck[i]+ck[j]+ok[k])
        for name,theta in arms.items():
            for sample in (cs[i],cs[j] if name=='warm_current' else os[k]):
                x=sample[:22];bias=0 if name=='scratch_replay' else sample[22];y=sample[-1]
                err=2*(bias+math.fsum(t*f for t,f in zip(theta,x))-y)
                for a in range(22):theta[a]-=.02*(err*x[a]+.002*theta[a])
    models={k:dict(coefficients=th,steps=n,schema=old['schema'],mode='scratch' if k=='scratch_replay' else 'residual') for k,th in arms.items()}
    return models,dict(steps_each=n,replay_steps_mixed=n//2,current_steps_mixed=n//2,current_steps_pure=n,
                       buffer_rows=len(ok),buffer_cases=len({int.from_bytes(q[:4],'little') for q in ok}),
                       buffer_numeric_bytes=len(os)*192,buffer_key_bytes=len(ok)*6,
                       buffer_numeric_sha256=hashlib.sha256(b''.join(struct.pack('<24d',*r) for r in os)).hexdigest(),
                       buffer_keys_sha256=hashlib.sha256(b''.join(ok)).hexdigest(),schedule_sha256=h.hexdigest(),model_sha256={k:v.pin(x) for k,x in models.items()})
