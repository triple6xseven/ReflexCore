"""Shadow-only horizon-stall study. No game connection, inputs or domain identifiers.
Predeclared: 8 canonical consecutive samples; at H=4 ticks predict no new
verified progress. Action threshold p>=.75; cost = 3 false stalls + 1 miss.
Compare against last-two unchanged, median cadence, source+target, and matched
shuffled-source+target. Extra target-only same-total-update control and source
retention reported. Positive evidence requires >=10% target cost reduction
against every control, <= their false stalls and no source cost regression
vs source-only. Scenarios, schedules, split sizes and thresholds frozen.
"""
import json, math, random, sqlite3, statistics, time, sys
from collections import Counter
from dataclasses import dataclass
from hashlib import sha256
W,H = 8,4
DOMS = ("queue","db")
EVAL=640
TRAIN={"queue":512,"db":48}

@dataclass(frozen=True)
class Sample:
    run: int
    generation: int
    seq: int
    tick: int
    done: int
    session: int=1
    goal: str="complete-batch"
    total: int=100
    status: str="verified"
    evidence: str="independent_readback"
    valid: bool=True
    stopped: bool=False

def features(s):
    if any(v.stopped for v in s): return "Stop", None
    if len(s)!=W or not all(v.valid for v in s): return "Unknown", None
    if any(not (0 <= v.done <= v.total) or v.total<=0 or v.status!="verified" or v.evidence!="independent_readback" for v in s): return "Unknown",None
    if any((v.run,v.session,v.generation,v.goal,v.total)!=(s[0].run,s[0].session,s[0].generation,s[0].goal,s[0].total) for v in s): return "Unknown",None
    if any(b.seq != a.seq+1 or b.tick-a.tick!=1 or b.done<a.done for a,b in zip(s,s[1:])): return "Unknown",None
    inc = [b.done-a.done for a,b in zip(s,s[1:])]
    hits = [i for i,v in enumerate(inc) if v]
    age = 6-hits[-1] if hits else 7
    gaps=[b-a for a,b in zip(hits,hits[1:])]
    cadence=statistics.median(gaps) if gaps else 4
    return "Known",(1.,age/7,len(hits)/7,min(3,sum(inc[-3:]))/3,
                       len(gaps)/6,min(1.,age/(2*cadence)),min(3,max(inc))/3)

def rand(seed,i): return random.Random(seed+100003*i)

def timeline(domain,split,i):
    space=DOMS.index(domain)*1000000000+{"train":0,"eval":100000000}[split]
    # Different run identities and seed bands; no prefix+future from one episode across roles.
    seed=0x5EEDAA+space+i
    phase=rand(seed,1); steps=rand(seed,2)
    if domain=="queue":
        # A deque drained into immutable receipts; occasional duplicate work items.
        from collections import deque
        q=deque([j//2 if j%9==1 else j for j in range(100)])
        receipts=set()
        def step(n):
            for _ in range(n): receipts.add(q.popleft())
        def check(): return len(receipts)
    else:
        # Distinct committed rows; attempted duplicates leave the outcome unchanged.
        db=sqlite3.connect(":memory:")
        db.execute("create table output(id integer primary key)")
        def step(n):
            with db:
                for _ in range(n):
                    db.execute("insert or ignore into output values (?)",(steps.randrange(20),))
        def check(): return db.execute("select count(*) from output").fetchone()[0]
    interval=phase.choice((1,1,2,2,3) if domain=="queue" else (1,2,2,3,4))
    due=phase.randrange(interval)
    wait_from=phase.randrange(2,12)
    wait_until=wait_from+phase.choice((0,0,1,2,3,6,9,16))
    samples=[]; future=[]
    for t in range(W+H):
        if t>=due and not(wait_from<=t<wait_until):
            step(1+(steps.random()<(.32 if domain=="queue" else .18)))
            due=t+interval+(phase.random()<.30)
        value=check()
        if t<W: samples.append(Sample(space+i,0,t,t,value,total=100 if domain=="queue" else 20))
        else: future.append(value)
    if domain=="db": db.close()
    # Output oracle counts actual results; its input excludes schedule and fault metadata.
    truth=int(future[-1]==samples[-1].done)
    from dataclasses import replace
    if i%29==0: samples[-1]=replace(samples[-1],stopped=True)
    elif i%23==0: samples[-2]=replace(samples[-2],valid=False)
    elif i%37==0: samples[3]=replace(samples[3],generation=1)
    elif i%43==0: samples[4]=replace(samples[4],evidence="predicted")
    elif i%41==0: samples[4]=replace(samples[4],seq=9)
    state,x=features(samples)
    return state,x,truth

def dataset(domain,role):
    outs=[timeline(domain,role,i) for i in range(TRAIN[domain] if role=="train" else EVAL)]
    return [(x,y) for state,x,y in outs if state=="Known"],dict(Counter(state for state,_,_ in outs))

def prob(w,x):
    return 1/(1+math.exp(-sum(a*b for a,b in zip(w,x))))
def update(w,rows,n,seed):
    r=random.Random(seed)
    for k in range(n):
        x,y=rows[r.randrange(len(rows))]
        err=prob(w,x)-y
        for j in range(len(x)): w[j]-=.08*(err*x[j]+(.001*w[j] if j else 0))
    return w
def decide(rule,x):
    if isinstance(rule,list): return prob(rule,x)>=.75
    if rule=="age2": return x[1]*7>=2
    if rule=="cadence": return x[1]*7>=3 and x[5]>=1
    if rule=="never": return False
    raise AssertionError
def metrics(rule,rows):
    fp=fn=tp=tn=0
    for x,y in rows:
        a=decide(rule,x)
        if a and not y: fp+=1
        elif a: tp+=1
        elif y: fn+=1
        else: tn+=1
    brier=round(sum((prob(rule,x)-y)**2 for x,y in rows)/len(rows),6) if isinstance(rule,list) else None
    return dict(fp=fp,fn=fn,tp=tp,tn=tn,cost=3*fp+fn,brier=brier)
def test_gate():
    from dataclasses import replace
    s=[Sample(1,1,t,t,t) for t in range(W)]
    assert features(s)[0]=="Known"
    for patch in (dict(run=2),dict(generation=2),dict(seq=9),dict(tick=6),dict(done=-1),dict(done=0),dict(valid=False),dict(goal="other"),dict(session=2),dict(total=1),dict(total=101),dict(status="pending"),dict(evidence="self")):
        q=s.copy(); q[4]=replace(q[4],**patch); assert features(q)==("Unknown",None)
    assert features(s[:-1])==("Unknown",None)
    assert features(s[:-1]+[replace(s[-1],stopped=True,valid=False)])==("Stop",None)
def main():
    test_gate()
    sets={}; counts={}
    for d in DOMS:
        for role in ("train","eval"):
            sets[d,role],counts[d+"/"+role]=dataset(d,role)
    src=sets["queue","train"]; tar=sets["db","train"]
    shuffled=[y for _,y in src]; random.Random(2027).shuffle(shuffled)
    alt=list(zip([x for x,_ in src],shuffled))
    warm=update([0.]*7,src,2000,100)
    cold=update([0.]*7,alt,2000,100)
    rules=dict(never="never",age2="age2",cadence="cadence",source=warm,
        transferred=update(warm.copy(),tar,192,101),equal_source_shuffled=update(cold,tar,192,101),
        target_equal_compute=update(update([0.]*7,tar,2000,100),tar,192,101),target_only=update([0.]*7,tar,192,101))
    results={d:{n:metrics(rule,sets[d,"eval"]) for n,rule in rules.items()} for d in DOMS}
    res=results["db"]; cand=res["transferred"]
    checks=[k for k in rules if k!="transferred"]
    passes=all(10*cand["cost"]<=9*res[k]["cost"] and cand["fp"]<=res[k]["fp"] for k in checks)
    passes=passes and results["queue"]["transferred"]["cost"]<=results["queue"]["source"]["cost"]
    # Repeated normalized histories can occur even for disjoint episodes; disclose.
    seen={x for x,_ in src}|{x for x,_ in tar}
    seen_prefix=sum(x in seen for x,_ in sets["db","eval"])
    equiv={}
    for x,y in sets["db","eval"]: equiv.setdefault(x,set()).add(y)
    collisions=sum(len(ys)>1 for ys in equiv.values())
    weights=[round(q,9) for q in rules["transferred"]]
    return dict(counts=counts,results=results,predeclared_gate=passes,
       transferred_weights=weights,equal_exposure_updates=[2000,192],heldout_seen_feature_vectors=seen_prefix,
       heldout_distinct_feature_vectors=len(equiv),heldout_feature_vectors_with_conflicting_futures=collisions)
if __name__=="__main__": print(json.dumps(main(),sort_keys=True,indent=2))

