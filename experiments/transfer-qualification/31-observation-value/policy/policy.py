"""Reproducible, dependency-free staged learning review on generated fixtures."""
import argparse, hashlib, json, math, random, statistics as st
from pathlib import Path

DOMS = ("file", "sql")
MARGINS = (0., .01, .025, .05, .1, .2, .4, None)  # None = infinity
NBOOT = 2000
NET = "warm_conservative"
def enc(x): return (json.dumps(x, separators=(",", ":"), sort_keys=True, allow_nan=False)+"\n").encode()
def put(path,obj): path.write_bytes(enc(obj))
def get(path): return json.loads(path.read_bytes())
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def mean(xs): return sum(xs)/len(xs) if xs else None
def features(r):
    x=r["features"]
    if len(x)!=8 or not all(type(a) in (float,int) and math.isfinite(a) and 0<=a<=1 for a in x): raise ValueError("invalid feature vector")
    return x
def basis(x):return [1.,*x,x[1]*x[2],x[2]*x[6],x[3]*x[7],x[6]*x[7]]
def delta(r):return (r["refresh_completed"]-r["baseline_completed"],r["refresh_cost"]-r["baseline_cost"])
def dot(a,b):return sum(u*v for u,v in zip(a,b))
def outputs(w,x):
    b=basis(x)
    return (min(1.,max(-1.,dot(w[0],b))),dot(w[1],b))
def stage(d,fil,sql):
    d.mkdir(exist_ok=True,parents=True); dev={}; vis={}; labels={}; digest={}
    for dom,path in zip(DOMS,(fil,sql)):
        digest[dom]=sha(path); ds=[];vs=[];ls=[]
        # Mechanical projection only. Sealed eval outcomes never flow into train/cal or prediction views.
        rows=[json.loads(line) for line in path.read_text().splitlines() if line.strip()]
        for r in rows:
            x=features(r)
            if type(r["admissible"])!=bool or type(r["verified"])!=bool:raise ValueError("invalid evidence")
            if not all(type(r[k]) in (float,int) and math.isfinite(r[k]) and r[k]>=0 for k in ("baseline_cost","refresh_cost")): raise ValueError("missing or invalid receipts for work")
            for k in ("baseline_completed","refresh_completed"):
                if not (r[k] is None or (type(r[k]) in (int,float) and math.isfinite(r[k]) and 0<=r[k]<=1)):raise ValueError("invalid completion")
            if r["verified"] and None in (r["baseline_completed"],r["refresh_completed"]):raise ValueError("contradictory verified label")
            # No partial completion claims without explicit independent verification of that branch.
            if not r["verified"] and (r["baseline_completed"] is not None or r["refresh_completed"] is not None):raise ValueError("unscoped partial verification")
            v={"id":r["id"],"split":r["split"],"features":x,"admissible":r["admissible"]}
            if not isinstance(v["id"],str) or not v["id"].startswith(dom+":"):raise ValueError("bad group key")
            lab={k:r[k] for k in ("id","verified","baseline_completed","refresh_completed","baseline_cost","refresh_cost")}
            if r["split"]=="eval":vs.append(v);ls.append(lab)
            elif r["split"] in ("train","calibration"):ds.append({**v,**lab})
            else:raise ValueError("bad split")
        if len(set(r["id"] for r in ds+vs))!=len(ds+vs) or [sum(r["split"]==s for r in ds+vs) for s in ("train","calibration","eval")]!=[128,64,128]: raise ValueError("seed split not unique and complete")
        dev[dom]=ds;vis[dom]=vs;labels[dom]=ls
    for name,obj in (("dev",dev),("blind",vis),("sealed",labels),("inputs",digest)):put(d/(name+".json"),obj)
def fit(rows,init=None,steps=16,shuffled=False):
    data=[(basis(r["features"]),delta(r)) for r in rows if r["verified"] and r["admissible"]]
    if not data:raise ValueError("no verified admissible training groups")
    if shuffled:
        labels=[y for _,y in data]; random.Random(0x31B51).shuffle(labels); data=[(x,y) for (x,_),y in zip(data,labels)]
    w=[h[:] for h in init] if init is not None else [[0.]*13 for _ in range(2)]
    n=len(data)
    for _ in range(steps):
        g=[[0.]*13 for _ in range(2)]
        for x,y in data:
            for j in (0,1):
                err=dot(w[j],x)-y[j]
                for k,xx in enumerate(x):g[j][k]+=err*xx
        for j in (0,1):
            w[j]=[v-.075*(g[j][k]/n+(.005*v if k else 0)) for k,v in enumerate(w[j])]
    return w
def bounds(r,choose,other,lam=1):
    """Incremental utility vs other in realized branches. Identity cancels even if labels absent."""
    direction=int(choose)-int(other)
    if direction==0:return (0.,0.)
    c=direction*(r["refresh_cost"]-r["baseline_cost"])*lam
    if r["verified"]: a=direction*(r["refresh_completed"]-r["baseline_completed"])-c;return (a,a)
    return (-1.-c,1.-c)
def score_thr(rows,choose):
    choices=[r["admissible"] and choose(r["features"]) for r in rows]
    return (mean([bounds(r,a,False)[0] for r,a in zip(rows,choices)]),-sum(choices))
def config(w,rows,conservative):
    errs=[]
    for r in rows:
        if r["verified"] and r["admissible"]:
            y,c=delta(r); p,q=outputs(w,r["features"]);errs.append(p-q-(y-c))
    residual=max(0.,sorted(errs)[math.ceil(.9*len(errs))-1]) if errs and conservative else 0.
    if not errs:return dict(w0=w[0],w1=w[1],residual=residual,margin=None)
    def val(m):
        def choose(x):
            p,q=outputs(w,x);return m is not None and p-q>residual+m
        return (*score_thr(rows,choose),float("inf") if m is None else m)
    margin=max(MARGINS,key=val)
    return dict(w0=w[0],w1=w[1],residual=residual,margin=margin)
def fixedscore(j,x):
    frac,plateau,age,plan,prior,cost,unk,work=x
    values=[age,plan,plateau,unk,1-cost, (plateau+plan)/2,
      (plateau+plan+age+unk)/4-cost,min(plateau,age),min(plateau,plan),min(unk,plan),min(unk,age),min(plan,age)]
    return values[j]
def rules(rows):
    # Include constants, so this comparator cannot be weaker than either constant on calibration.
    candidates=[("never",0,0.),("always",0,0.)]+[("rule",j,t/10) for j in range(12) for t in range(-10,11)]
    return max(candidates,key=lambda v: score_thr(rows,lambda x:fixed(v,x)))
def fixed(v,x):return v[0]=="always" or (v[0]=="rule" and fixedscore(v[1],x)>v[2])
def sel(p,x):
    w=[p["w0"],p["w1"]]; a,b=outputs(w,x); m=p["margin"]
    return m is not None and a-b>p["residual"]+m
def train(d):
    dev=get(d/"dev.json")
    part=lambda dom,s:[r for r in dev[dom] if r["split"]==s]
    configs={}; models={}
    for dom in DOMS:
        s=part(dom,"train")
        models[dom]={"source":fit(s,steps=48),"shuffled":fit(s,steps=48,shuffled=True)}
    outcomes={}
    for dom in DOMS:
        other=next(j for j in DOMS if j!=dom)
        s=part(dom,"train");c=part(dom,"calibration")
        ws={"scratch":fit(s),"warm":fit(s,models[other]["source"]),"shuffled":fit(s,models[other]["shuffled"]),"native":models[dom]["source"]}
        configs[dom]={f"{name}_{level}":config(w,c,level=="conservative") for name,w in ws.items() for level in ("point","conservative")}
        configs[dom]["rule"]=rules(c)
        outcomes[dom]=[dict(id=r["id"],features=r["features"]) for r in dev[dom]]
    for dom in DOMS:
        other=next(j for j in DOMS if j!=dom)
        # Entire source-only decision rule transported without target calibration.
        configs[dom]["zero_shot"]=configs[other]["native_conservative"]
        # Apply target-adapted model to its old domain with its original gate. No re-calibration.
        a=configs[other][NET]; b=configs[dom]["native_conservative"]
        configs[dom]["retention"]={**a,"residual":b["residual"],"margin":b["margin"]}
    put(d/"models.json",configs)
def predict(d):
    mods=get(d/"models.json"); panel=get(d/"blind.json"); all={}
    for dom,rows in panel.items():
        cc=mods[dom];all[dom]=[]
        for r in rows:
            x=features(r)
            if set(r)!={"id","features","split","admissible"}: raise ValueError("blind evaluation received unapproved fields")
            choices={k:bool(r["admissible"] and sel(v,x)) for k,v in cc.items() if k!="rule"}
            choices.update(never=False,always=r["admissible"],rule=bool(r["admissible"] and fixed(cc["rule"],x)))
            a,b=outputs([cc[NET]["w0"],cc[NET]["w1"]],x)
            all[dom].append({"id":r["id"],"choices":choices,"warm_predictions":[a,b]})
    put(d/"decisions.json",all)
    put(d/"freeze.json",{p:sha(d/(p+".json")) for p in ("inputs","dev","blind","models","decisions","sealed")})
def quant(l,p):return sorted(l)[max(0,math.ceil(p*len(l))-1)]
def boot_indices(n):
    rng=random.Random(310099+n);return [[rng.randrange(n) for _ in range(n)] for _ in range(NBOOT)]
def compare(rows,a,b,boot,lam=1):
    lo=[];hi=[];wins=loss=ties=unknown=changed=0
    for r in rows:
        c1,c0=r["choices"][a],r["choices"][b]; l,h=bounds(r,c1,c0,lam);lo.append(l);hi.append(h);changed+=c1!=c0
        if not r["verified"] and c1!=c0:unknown+=1
        elif l>1e-12:wins+=1
        elif h < -1e-12:loss+=1
        else:ties+=1
    # Totals across ALL allocated seeds, not just comparable cases. CI is descriptive.
    if max(lo)==min(lo) and max(hi)==min(hi):ci=[lo[0],hi[0]]
    else:ci=[quant([mean([lo[j] for j in ix]) for ix in boot],.025),quant([mean([hi[j] for j in ix]) for ix in boot],.975)]
    return dict(n=len(rows),changed=changed,verified_wins=wins,verified_losses=loss,unresolved_differences=unknown,known_ties=ties,
                paired_identification_bounds=[mean(lo),mean(hi)],paired_bootstrap_95=ci)
def score(d):
    freeze=get(d/"freeze.json")
    if any(sha(d/(p+".json"))!=h for p,h in freeze.items()):raise ValueError("post-freeze hash mismatch")
    if not all(p in freeze for p in ("inputs","dev","blind","models","decisions","sealed")):raise ValueError("incomplete freeze")
    sealed=get(d/"sealed.json"); panel=get(d/"blind.json");dec=get(d/"decisions.json");dev=get(d/"dev.json");report={}
    for dom in DOMS:
        by=lambda a:{r["id"]:r for r in a}
        sg,vg,dg=map(by,[sealed[dom],panel[dom],dec[dom]])
        if set(sg)!=set(vg) or set(sg)!=set(dg):raise ValueError("unaligned held-out seeds")
        rows=[{**vg[k],**sg[k],**dg[k]} for k in sorted(vg)]
        bo=boot_indices(len(rows)); here={}
        for name in rows[0]["choices"]:
            if any(r["choices"][name] and not r["admissible"] for r in rows):raise ValueError("unauthorized recommendation")
            key=lambda r,k: ("refresh_" if r["choices"][name] else "baseline_")+k
            known=[r for r in rows if r["verified"]]
            here[name]=dict(recommend=sum(r["choices"][name] for r in rows),verified_pairs=len(known),
                mean_completion_known=mean([r[key(r,"completed")] for r in known]),
                mean_cost_all=mean([r[key(r,"cost")] for r in rows]),completion_regressions_from_never=sum(r["choices"][name] and r["refresh_completed"]<r["baseline_completed"] for r in known),
                vs_never=compare(rows,name,"never",bo))
        comparisons={c:compare(rows,NET,c,bo) for c in ("rule","scratch_conservative","shuffled_conservative","always","zero_shot")}
        repricing={str(l):{c:compare(rows,NET,c,bo,l) for c in ("never","rule","scratch_conservative","shuffled_conservative")} for l in (.25,4)}
        seen=set(tuple(r["features"]) for r in dev[dom])
        report[dom]=dict(assigned=len(rows),admissible=sum(r["admissible"] for r in rows),unknown_pairs=sum(not r["verified"] for r in rows),
               feature_overlap_with_native_development=sum(tuple(r["features"]) in seen for r in rows),
               policies=here,conservative_warm_comparisons=comparisons,retention_vs_source=compare(rows,"retention","native_conservative",bo),
               frozen_repricing=repricing)
    put(d/"report.json",report)
def main():
    p=argparse.ArgumentParser();p.add_argument("phase",choices=["stage","train","predict","score"]);p.add_argument("out",type=Path);p.add_argument("input",type=Path,nargs="*");a=p.parse_args()
    if a.phase=="stage":stage(a.out,*a.input)
    else:globals()[a.phase](a.out)
if __name__=="__main__":main()
