"""Fresh input-only marginal comparator audit and matched CPU-time benchmark."""
import argparse,hashlib,importlib.util,itertools,json,math,random,statistics,time
from pathlib import Path
ORDERS=tuple(itertools.permutations([5,6,7]))
def load(n,p):
    spec=importlib.util.spec_from_file_location(n,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def pin(x):return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()
def reach(graph):
    c=[]
    for i,parents in enumerate(graph):c.append({i}.union(*(c[p] for p in parents)))
    return c
def panel(n=160):
    r=random.Random(27_1224_2026)
    for i in range(n):
        p=r.randrange(1,10)/10
        graph=[tuple(j for j in range(k) if r.random()<p) for k in range(8)]
        if i%16==0:graph=[()]*8
        if i%16==1:graph=[tuple(range(k)) for k in range(8)]
        w=tuple(r.randint(1,2**32-1) if i%9==0 else r.randint(1,9) for _ in range(3))
        if i%13==0:w=(1,1,1)
        if i%31==0:w=(10**80+5,10**40,1)
        cap=i%8+1;prior=[bool(r.getrandbits(1)) for _ in range(8)]
        cl=reach(graph);scope=cl[5]|cl[6]|cl[7]
        obs=tuple((j,bool(r.getrandbits(1))) for j in sorted(scope,key=lambda j:(-sum(j in cl[g] for g in (5,6,7)),j))[:2]) if i%2 else ()
        yield (graph,w,cap,prior,obs)
def brute(g,w,cap,prior,obs,impute=False):
    c=reach(g);scope=c[5]|c[6]|c[7];initial={j for j in scope if prior[j]}
    for j,b in obs:
        if b:initial.add(j)
        else:initial.discard(j)
    unknown=[] if impute else sorted(scope-{j for j,_ in obs})
    den=32*cap*sum(w)*4**len(unknown);totals={o:0 for o in ORDERS}
    for bs in itertools.product((0,1),repeat=len(unknown)):
        start=initial.symmetric_difference({j for j,b in zip(unknown,bs) if b});mass=3**(len(bs)-sum(bs))
        for order in ORDERS:
            ready=start.copy();writes=0
            for g in order:
                needed=c[g]-ready
                if len(needed)<=cap-writes:ready|=needed;writes+=len(needed)
            gain=sum(w[j-5] for j in (5,6,7) if c[j]<=ready)
            totals[order]+=mass*(gain*32*cap-writes*8*sum(w)-len(scope)*sum(w)*cap)
    return {o:(s,den) for o,s in totals.items()}
def exact(old,new,rows):
    for i,row in enumerate(rows):
        for impute in (False,True):
            a=brute(*row,impute=impute);b=old.scores(*row,impute_only=impute);c=new.scores(*row,impute_only=impute)
            assert a==b==c,(i,impute)
            assert list(c)==list(ORDERS),(i,'order enumeration drift')
            assert max(a,key=lambda o:a[o][0])==(new.pick_imputed if impute else new.pick_order)(*row)
    invalid=[(-1,True),(8,False),(1,True)]
    args=list(rows[1]);args[-1]=invalid
    for m in (old,new):
        try:m.scores(*args)
        except ValueError:pass
        else:raise AssertionError('admitted invalid observation')
    return len(rows)*2*6
def bench(old,new,rows,rounds=9):
    def run(m):
        start=time.perf_counter_ns();cpu=time.process_time_ns();values=[m.scores(*r) for r in rows];cpu=time.process_time_ns()-cpu;wall=time.perf_counter_ns()-start
        return (cpu/1e6,wall/1e6),values
    expected=[old.scores(*r) for r in rows];assert run(new)[1]==expected
    result={'before':[],'after':[]}
    for rnd in range(rounds):
        order=[('before',old),('after',new)]
        if rnd%2:order.reverse()
        for k,m in order:
            t,actual=run(m);assert actual==expected;result[k].append(t)
    return {k:{'samples_ms':xs,'cpu_median_ms':statistics.median([x[0] for x in xs]),'wall_median_ms':statistics.median([x[1] for x in xs]),'cpu_range_ms':[min(x[0] for x in xs),max(x[0] for x in xs)]} for k,xs in result.items()}
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--old',type=Path,required=True);p.add_argument('--new',type=Path,required=True);p.add_argument('--rounds',type=int,default=9);a=p.parse_args()
    old,new=load('baseline',a.old),load('candidate',a.new);rows=list(panel())
    print(json.dumps({'panel_sha256':pin(rows),'cases':len(rows),'order_scores_verified':exact(old,new,rows),'benchmark':bench(old,new,rows,a.rounds)},sort_keys=True,indent=2))
