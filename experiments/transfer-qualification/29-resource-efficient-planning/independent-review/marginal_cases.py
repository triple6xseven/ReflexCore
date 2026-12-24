"""Fresh input-only panel for Rust marginal audit; brute set oracle, no learned scores."""
import argparse,hashlib,itertools,json,random
ORDERS=tuple(itertools.permutations([5,6,7]))
def reach(g):
    out=[]
    for i,parents in enumerate(g):out.append({i}.union(*(out[p] for p in parents)))
    return out
def brute(g,w,cap,prior,obs,impute=False):
    c=reach(g);scope=c[5]|c[6]|c[7];initial={j for j in scope if prior[j]}
    for j,b in obs:
        if b:initial.add(j)
        else:initial.discard(j)
    unknown=[] if impute else sorted(scope-{j for j,_ in obs})
    den=32*cap*sum(w)*4**len(unknown);totals=[0]*6
    for bs in itertools.product((0,1),repeat=len(unknown)):
        start=initial.symmetric_difference({j for j,b in zip(unknown,bs) if b});mass=3**(len(bs)-sum(bs))
        for i,order in enumerate(ORDERS):
            ready=start.copy();writes=0
            for g in order:
                needed=c[g]-ready
                if len(needed)<=cap-writes:ready|=needed;writes+=len(needed)
            gain=sum(w[j-5] for j in (5,6,7) if c[j]<=ready)
            totals[i]+=mass*(gain*32*cap-writes*8*sum(w)-len(scope)*sum(w)*cap)
    return {'numerators':totals,'denominator':den,'pick':int(max(range(6),key=totals.__getitem__))}
def generate(n=384):
    r=random.Random(29_1224_2026)
    for i in range(n):
        p=r.randrange(1,10)/10
        graph=[tuple(j for j in range(k) if r.random()<p) for k in range(8)]
        if i%16==0:graph=[()]*8
        if i%16==1:graph=[tuple(range(k)) for k in range(8)]
        weights=[r.randint(1,2**32-1) if i%5==0 else r.randint(1,9) for _ in range(3)]
        if i%13==0:weights=[2**32-1]*3
        if i%13==1:weights=[1]*3
        cap=i%8+1;prior=[bool(r.getrandbits(1)) for _ in range(8)]
        cl=reach(graph);scope=cl[5]|cl[6]|cl[7]
        ranked=sorted(scope,key=lambda j:(-sum(j in cl[g] for g in (5,6,7)),j))
        # Main controls retain study selector. Include separately reversed,
        # valid arbitrary pairs to detect narrowed caller ABI if expected.
        ids=ranked[:2]
        if i%3==1:ids=list(reversed(ids))
        elif i%3==2:ids=r.sample(sorted(scope),2)
        obs=tuple((j,bool(r.getrandbits(1))) for j in ids) if i%2 else ()
        yield dict(id=i,graph=graph,weights=weights,cap=cap,prior=prior,observed=obs,exact=brute(graph,weights,cap,prior,obs),impute=brute(graph,weights,cap,prior,obs,True))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--out',required=True);a=p.parse_args()
    rows=list(generate());raw=json.dumps(rows,sort_keys=True,separators=(',',':'),allow_nan=False).encode()+b'\n'
    open(a.out,'xb').write(raw)
    print(f'{len(rows)} cases {hashlib.sha256(raw).hexdigest()}')
