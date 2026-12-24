"""Study 36 independent receipt/budget auditor. No fitting or planning code imported."""
from collections import Counter, defaultdict
from pathlib import Path
import hashlib, json, statistics, sys

Y = ("T","F","U")

def require(good, msg):
    if not good: raise ValueError(msg)

def check_cases(cases):
    ids, seeds, counts = {}, set(), Counter()
    for c in cases:
        cid, seed, dom, sp = (c[k] for k in ("id","seed","domain","split"))
        require(cid not in ids and type(seed) is int and seed not in seeds, "case/seed reused")
        require(dom in ("file","sql") and sp in ("train","adapt","cal","test"), "not a study partition")
        require(len(c["routes"])==2, "wrong routes")
        for r in c["routes"]:
            n=3 if sp=="test" else 2
            fs=r["facts"]
            require(len(fs)==n and len({f["kind"] for f in fs})==n, "family width/distinct kinds")
            require(all(type(f["kind"]) is int and 0<=f["kind"]<3 and type(f["cost"]) is int and f["cost"] in (1,2) and type(f["hint"]) is int and f["hint"] in (0,1,2) for f in fs), "fact value")
            require(all(type(r[k]) is int and r[k] in (0,1,2) for k in ("hint","coherence")), "route descriptor")
        ids[cid]=c; seeds.add(seed); counts[dom,sp]+=1
    return ids,counts

def check_plan(c,plan):
    require(type(plan) is list and len(plan)<=2, "plan shape")
    seen=set()
    for route,order in plan:
        require(type(route) is int and 0<=route<2 and route not in seen, "route duplicate or invalid")
        n=len(c["routes"][route]["facts"])
        require(type(order) is list and len(order)==n and all(type(i) is int for i in order) and set(order)==set(range(n)), "not full permutation")
        seen.add(route)

def check_receipt(c,row,cache=None):
    """Derive, rather than trust, terminal label and charged work."""
    plan=row["plan"]; budget=row["budget"]; check_plan(c,plan)
    require(type(budget) is int and budget>=0, "bad budget")
    steps=iter(row["steps"]); verdicts=iter(row["verdicts"]); spent=0; observed=[]; settled=False
    def receipt(item, route, fact):
        require(item is not None, "missing receipt")
        require(type(item["route"]) is int and item["route"]==route and item["outcome"] in Y, "wrong route/label")
        if fact is not None: require(type(item["fact"]) is int and item["fact"]==fact,"wrong fact")
        if cache is not None:
            k=(c["id"],route,fact)
            require(cache.setdefault(k,item["outcome"])==item["outcome"], "same fact/settlement disputed")
        observed.append(item["outcome"])
        return item["outcome"]
    for route,order in plan:
        fs=c["routes"][route]["facts"]
        if sum(f["cost"] for f in fs)>budget-spent: break
        for f in order:
            spent+=fs[f]["cost"]
            if receipt(next(steps,None),route,f)!="T": break
        else:
            settled=receipt(next(verdicts,None),route,None)=="T"
            break # local all-T stops even if terminal verifier returned F or U
    require(next(steps,None) is None and next(verdicts,None) is None,"unearned receipt or fallback")
    require(type(row["spent"]) is int and row["spent"]==spent, "cost mismatch")
    require(row["terminal"]==("T" if settled else "U" if "U" in observed else "F"), "unwitnessed terminal label")
    return spent

def read(p): return json.loads(p.read_bytes())
def digest(p): return hashlib.sha256(p.read_bytes()).hexdigest()

def check_frozen(folder, fields):
    freeze=read(folder/"freeze.json")["files"]
    require(set(fields)<=set(freeze), "freeze missing an analysis input")
    for p,sha in freeze.items():
        require(Path(p).name==p and len(sha)==64,"bad frozen name/hash")
        require(digest(folder/p)==sha,"frozen artifact changed: "+p)
    return digest(folder/"freeze.json")

def panel_check(registry, choices, rows, budgets, arms, split):
    expected={(c["id"],b,a) for c in registry.values() if c["split"]==split for b in budgets for a in arms}
    cache={}; actual={}; plans={}
    for choice in choices:
        k=(choice["case_id"],choice["budget"],choice["arm"])
        require(k in expected and k not in plans,"duplicate or unexpected choice"); plans[k]=choice["plan"]
    require(set(plans)==expected, "missing frozen choice")
    for row in rows:
        k=(row["case_id"],row["budget"],row["arm"])
        require(k in plans and k not in actual and row["plan"]==plans[k],"changed plan/duplicate evaluation")
        check_receipt(registry[k[0]],row,cache); actual[k]=row
    require(set(actual)==expected,"missing physical evaluation")
    return actual,cache

SPLITS={"train":128,"adapt":64,"cal":48,"test":96}
DOMAINS=("file","sql"); BUDGETS=(4,7)
ARMS=("all_t","constant","empirical","warm","scratch","native","blind","guard","no_read")
BASE=0x5D36202612240000

def check_partition(reg, counts):
    require(counts==Counter({(d,s):n for d in DOMAINS for s,n in SPLITS.items()}),"case denominators")
    pairs={(c["domain"],c["split"],c["seed"]) for c in reg.values()}
    require(pairs=={(d,s,BASE+(i<<20)+(j<<16)+k) for i,d in enumerate(DOMAINS) for j,(s,n) in enumerate(SPLITS.items()) for k in range(n)},"not preregistered seed ranges")

def check_acquisition(reg, traces):
    from itertools import permutations
    expected={(c["id"],r,order) for c in reg.values() if c["split"] in ("train","adapt")
              for r,rt in enumerate(c["routes"]) for order in permutations(range(len(rt["facts"])))}
    seen=set(); cache={}; labels={}; queries=Counter(); terms=Counter()
    for tr in traces:
        cid,r,o=tr["case_id"],tr["route"],tr["order"]
        require(type(r) is int and all(type(f) is int for f in o),"bad acquisition indices")
        key=(cid,r,tuple(o));require(key in expected and key not in seen,"missing/duplicate/leaked acquisition key");seen.add(key)
        st=tr["steps"]; require(0<len(st)<=len(o),"invalid acquisition length")
        for i,s in enumerate(st):
            y=s["outcome"]
            require(s["route"]==r and s["fact"]==o[i] and y in Y,"acquisition prefix mismatch")
            require(i==len(st)-1 or y=="T","acquisition after first F/U")
            queries[y]+=1
            qk=cid,r,o[i];require(cache.setdefault(qk,y)==y,"inconsistent acquisition repeat")
        require(st[-1]["outcome"]!="T" or len(st)==len(o),"unexplained truncation")
        canonical=tuple(o)==tuple(range(len(o)))
        earned=canonical and len(st)==len(o) and all(s["outcome"]=="T" for s in st)
        label=tr["terminal"]
        if earned:
            require(label in Y and (cid,r) not in labels,"missing/duplicate terminal")
            labels[cid,r]=label;terms[label]+=1
        else: require(label is None, "duplicate, skipped, inferred or unearned terminal")
    require(seen==expected,"incomplete acquisition permutations")
    return labels,{"traces":len(seen),"local_observations":dict(queries),"unique_local_facts":len(cache),
                  "unique_canonical_settlements":dict(terms)}

def pair_stats(panel, cases, base, candidate, domain=None):
    records=[]
    for (cid,b,a),x in panel.items():
        if a!=base or (domain is not None and cases[cid]["domain"]!=domain): continue
        y=panel[cid,b,candidate]
        xt,yt=x["terminal"],y["terminal"]
        d=int(yt=="T")-int(xt=="T")-.05*(y["spent"]-x["spent"])
        records.append((cid,d,d-int(xt=="U"),d+int(yt=="U"),int(yt=="T" and xt!="T"),int(xt=="T" and yt!="T")))
    require(records,"empty contrast")
    by=defaultdict(list)
    for cid,d,*_ in records:by[cid].append(d)
    require(len({len(x) for x in by.values()})==1,"missing budget in paired case")
    return {"case_count":len(by),"rows":len(records),"wins":sum(x[4] for x in records),"losses":sum(x[5] for x in records),
            "observed_delta":statistics.mean(x[1] for x in records),"lower":statistics.mean(x[2] for x in records),
            "upper":statistics.mean(x[3] for x in records)}

def independent_panels(panel, cases, split, arms):
    out={}
    for d in DOMAINS:
        out[d]={}
        for b in BUDGETS:
            out[d][str(b)]={}
            for arm in arms:
                rows=[r for (cid,budget,a),r in panel.items() if budget==b and a==arm and cases[cid]["domain"]==d]
                n=SPLITS[split]
                require(len(rows)==n,"unpaired denominator")
                counts=Counter(r["terminal"] for r in rows)
                out[d][str(b)][arm]={y:counts[y] for y in Y}|{"n":n,"spent":sum(r["spent"] for r in rows)}
    return out

def phi(c,r,blind):
    z=c["routes"][r]; fs=z["facts"]; n=len(fs)
    u=0. if blind else float(z["coherence"]-1)
    v=float(z["hint"]-1); h=sum(f["hint"]-1 for f in fs)/n
    return (1.,u,u*u,v,v*v,h,sum(f["hint"]==1 for f in fs)/n,
            sum(2*f["cost"]-3 for f in fs)/n,sum(f["kind"]==0 for f in fs)/n,
            sum(f["kind"]==1 for f in fs)/n,u*v,u*h)

def softmax(w,x):
    import math
    raw=[sum(a*b for a,b in zip(row,x)) for row in w]; m=max(raw)
    e=[math.exp(s-m) for s in raw]; return [v/sum(e) for v in e]

def reconstruct(rows,epochs,blind=False,initial=None):
    """Independent deterministic accumulation, matching documented operation order."""
    groups=sorted(Counter((phi(c,r,blind),Y.index(y)) for c,r,y in rows).items())
    w=[x[:] for x in initial] if initial is not None else [[0.]*12 for _ in Y]
    require(bool(rows),"zero trusted terminal rows")
    for _ in range(epochs):
        grad=[[0.]*12 for _ in Y]
        for (x,y),count in groups:
            for k,pk in enumerate(softmax(w,x)):
                err=(pk-(k==y))*count
                for j,feature in enumerate(x):grad[k][j]+=err*feature
        w=[[old-.4*(grad[k][j]/len(rows)+(.005*old if j else 0.)) for j,old in enumerate(row)] for k,row in enumerate(w)]
    return w

def replay_row(recorded, calculated, message, portable=False):
    """Only independent floating-point replay may differ across math libraries."""
    import math
    require(len(recorded)==len(calculated),message)
    error = 0.0
    for stored, result in zip(recorded, calculated):
        require(math.isfinite(stored) and math.isfinite(result),message)
        error=max(error,abs(stored-result))
    require(error <= (4*sys.float_info.epsilon if portable else 0.0),message)
    return error

def check_models(reg,labels,models,pre=40,adapt=20,*,portable=False):
    report={}; constructed={}
    for d in DOMAINS:
        get=lambda dom,sp: [(reg[cid],r,y) for (cid,r),y in labels.items() if reg[cid]["domain"]==dom and reg[cid]["split"]==sp]
        src=get(next(x for x in DOMAINS if x!=d),"train")
        native=get(d,"train"); target=get(d,"adapt")
        constructed[d]={}
        for name,pre_rows,blind in (("warm",src,False),("native",native,False),("scratch",[],False),("blind",src,True)):
            ini=reconstruct(pre_rows,pre,blind) if pre_rows else None
            w=reconstruct(target,adapt,blind,ini)
            item=models[d][name]
            message="weight reconstruction: "+d+"/"+name
            recorded=item["weights"]
            require(len(recorded)==len(w) and item["blind"] is blind,message)
            error=max(replay_row(row,calc,message,portable) for row,calc in zip(recorded,w))
            require(item["training"]=={"samples":len(target),"sample_presentations":adapt*len(target),"gradient_updates":adapt},"actual fit denominator")
            constructed[d][name]=w
            report[d+"/"+name]={"source_rows":len(pre_rows),"target_rows":len(target),
                "matching_coefficients":sum(x==y for row,calc in zip(recorded,w) for x,y in zip(row,calc))}
            if portable:
                report[d+"/"+name]["max_abs_error"]=error
        counts=[[[0]*3 for _ in range(3)] for _ in range(3)]
        for c,r,y in native+target:
            rt=c["routes"][r]; counts[rt["coherence"]][rt["hint"]][Y.index(y)]+=1
        require(models[d]["empirical"]["counts"]==counts,"empirical cells do not match independently settled labels")
    return report,constructed

def census_metrics(reg,pred,rows,weights,physical_cache,*,portable=False):
    import math, random
    expected={(c["id"],r) for c in reg.values() if c["split"]=="test" for r in range(2)}
    predictions={}
    for x in pred:
        k=x["case_id"],x["route"]
        require(k in expected and k not in predictions,"invalid census frozen row")
        predictions[k]=x["probabilities"]
        require(isinstance(predictions[k],dict) and set(predictions[k])==set(("constant","empirical","warm","scratch","native","blind")),"missing frozen probability arms")
        for a,p in predictions[k].items():
            require(len(p)==3 and all(math.isfinite(v) and 0<=v<=1 for v in p) and abs(sum(p)-1)<1e-12,"probability vector")
            if a in ("warm","native","scratch","blind"):
                c=reg[k[0]]; ours=softmax(weights[c["domain"]][a],phi(c,k[1],a=="blind"))
                replay_row(p,ours,"prediction from wrong coefficients",portable)
    require(set(predictions)==expected,"missing frozen census plans")
    seen=set();score_rows=defaultdict(list); terminal_counts=Counter()
    for tr in rows:
        k=tr["case_id"],tr["route"];require(k in expected and k not in seen,"missing/duplicate census route");seen.add(k)
        fs=reg[k[0]]["routes"][k[1]]["facts"]; order=list(range(len(fs)))
        require(tr["order"]==order,"non-canonical census order")
        st=tr["steps"]; require(0<len(st)<=len(order),"missing/excess census inputs")
        for j,s in enumerate(st):
            y=s["outcome"]
            require(s["route"]==k[1] and s["fact"]==j and y in Y and (j==len(st)-1 or y=="T"),"wrong census observation path")
            require(physical_cache.setdefault((*k,j),y)==y,"census vs policy verification mismatch")
        if st[-1]["outcome"]=="T":
            require(len(st)==len(order) and tr["terminal"] in Y,"missing physical settlement")
            t=tr["terminal"]; require(physical_cache.setdefault((*k,None),t)==t,"independent terminal disagreement")
            terminal_counts[t]+=1
            for arm,p in predictions[k].items():
                bs=sum((prob-(j==Y.index(t)))**2 for j,prob in enumerate(p))
                score_rows[arm].append((k[0],bs))
        else: require(tr["terminal"] is None,"invented census verification")
    require(seen==expected,"missing census rows")
    domains={}
    for d in DOMAINS:
        domains[d]={}
        for a,z in score_rows.items():
            ds=[v for cid,v in z if reg[cid]["domain"]==d]
            domains[d][a]={"n":len(ds),"brier":statistics.mean(ds)}
    # Bootstrap paired warm-minus-empirical Brier, clustering routes by case.
    # Includes cases with no completed route as zero count in the denominator.
    ds=defaultdict(list)
    for (cid,w),(cid2,e) in zip(score_rows["warm"],score_rows["empirical"]):
        require(cid==cid2,"mismatched scoring rows")
        ds[cid].append(w-e)
    rng=random.Random(36814); boot=[]
    groups=[[c["id"] for c in reg.values() if c["domain"]==d and c["split"]=="test"] for d in DOMAINS]
    for _ in range(2000):
        sampled=[x for g in groups for cid in rng.choices(g,k=len(g)) for x in ds[cid]]
        if sampled: boot.append(statistics.mean(sampled))
    boot.sort()
    return {"routes":len(seen),"settlements":dict(terminal_counts),"by_domain":domains,
            "brier_delta_warm_empirical":statistics.mean(x for z in ds.values() for x in z),
            "case_cluster_interval":[boot[int(.025*len(boot))],boot[int(.975*len(boot))]]}

def model_exposure(reg, acquired, labels, models, exposure):
    expected={(d,a) for d in DOMAINS for a in ('warm','scratch','native','blind')};seen=set()
    for x in exposure:
        d,a=x['domain'],x['arm'];require((d,a) in expected-seen,'duplicate or invalid fit exposure');seen.add((d,a))
        pre={k for k in labels if reg[k[0]]['domain']==(d if a=='native' else next(v for v in DOMAINS if v!=d)) and reg[k[0]]['split']=='train'} if a!='scratch' else set()
        adapt={k for k in labels if reg[k[0]]['domain']==d and reg[k[0]]['split']=='adapt'}
        for name,ids in [('pretrain_rows',pre),('adapt_rows',adapt)]:
            seq=[tuple(k) for k in x[name]];require(len(seq)==len(ids) and set(seq)==ids,'invalid, leaking or missing fit ids')
        require(x['target_updates']==20 and x['pretrain_presentations']==40*len(pre) and x['target_presentations']==20*len(adapt),'incorrect fit work')
    require(seen==expected,'missing fit manifest')
    for d in DOMAINS:
        table=defaultdict(lambda:[0,0,0]);total=0
        for tr in acquired:
            c=reg[tr['case_id']]
            if c['domain']!=d:continue
            rt=c['routes'][tr['route']];history=[]
            for st in tr['steps']:
                f=rt['facts'][st['fact']];k,h,cost=f['kind'],f['hint'],f['cost']
                z=[k,h,cost,rt['hint']]
                z1=z+[int(bool(history))]
                z2=z1+[min(len(history),2)]
                prior=sorted(history)
                levels=[['global'],['query',k,h],['query_cost',k,h,cost],['route_query']+z,['any_prior']+z1,['prior_count']+z2,['prior_kinds']+z2+[[x[0] for x in prior]],['prior_exact']+z2+[prior]]
                for key in levels:table[json.dumps(key,separators=(',',':'))][Y.index(st['outcome'])]+=1
                total+=1
                if st['outcome']=='T':history.append((k,h))
        require(total==models[d]['local']['rows'] and table==models[d]['local']['counts'],'common local predictor provenance')
        n=Counter(v for (cid,r),v in labels.items() if reg[cid]['domain']==d)
        require(models[d]['constant']==[(n[y]+1)/(sum(n.values())+3) for y in Y],'constant terminal provenance')
    return len(seen)

def validate_baseline_forecasts(reg,pred,models):
    for x in pred:
        c=reg[x['case_id']];m=models[c['domain']];rt=c['routes'][x['route']]
        z,h=rt['coherence'],rt['hint']; counts=m['empirical']['counts']
        other=[sum(counts[i][j][k] for i in range(3) for j in range(3) if i!=z) for k in range(3)]
        sib=[sum(counts[z][j][k] for j in range(3) if j!=h) for k in range(3)]
        p=[(v+1)/(sum(other)+3) for v in other]
        for group in (sib,counts[z][h]):
            p=[(v+6*q)/(sum(group)+6) for v,q in zip(group,p)]
        require(x['probabilities']['constant']==m['constant'] and x['probabilities']['empirical']==p,'baseline census prediction mismatch')

def check_guard_and_controls(reg,cal,test,guards):
    for d in DOMAINS:
        v=pair_stats(cal,reg,'empirical','warm',d);g=guards[d]
        require(g['admit_warm'] is (v['lower']>0 and v['losses']==0),'guard incorrectly admitted')
        compare_stats(g['calibration'],v)
    for (cid,b,a),r in test.items():
        if a=='no_read':require(r['plan']==[] and r['spent']==0 and r['terminal']=='F','no-read violation')
        elif a=='guard':
            z=test[cid,b,'warm' if guards[reg[cid]['domain']]['admit_warm'] else 'empirical']
            require(r|{'arm':z['arm']}==z,'guard changed empirical or warm path')

def compare_stats(reported,actual):
    import math
    for k in ('rows','wins','losses','observed_delta','lower','upper'):
        require(math.isclose(actual[k],reported[k],abs_tol=1e-12),'paired mismatch: '+k)

def rescore_frozen_policies(reg,models,pred,choices,guards):
    from functools import lru_cache
    from itertools import permutations
    data={(x['case_id'],x['route']):x['probabilities'] for x in pred}
    chosen={(x['case_id'],x['budget'],x['arm']):x['plan'] for x in choices}
    checked=0
    for cid,c in reg.items():
        if c['split']!='test':continue
        d=c['domain'];routes=c['routes'];tbl=models[d]['local']['counts']
        @lru_cache(None)
        def local(r,f,prior):
            rt=routes[r];fs=rt['facts'];q=fs[f];k,h,cost=q['kind'],q['hint'],q['cost']
            summary=[k,h,cost,rt['hint']]
            pattern=sorted((fs[j]['kind'],fs[j]['hint']) for j in prior)
            present=summary+[int(bool(prior))];length=present+[min(len(prior),2)]
            nodes=[['global'],['query',k,h],['query_cost',k,h,cost],['route_query']+summary,['any_prior']+present,['prior_count']+length,['prior_kinds']+length+[[p[0] for p in pattern]],['prior_exact']+length+[pattern]]
            path=[row for z in nodes if (row:=tbl.get(json.dumps(z,separators=(',',':')))) is not None];v=1/3
            for i,(par,child) in enumerate(zip(path,path[1:]+[[0,0,0]])):
                t=sum(par)-sum(child)
                if t:
                    alpha=3 if not i else 6
                    v=(par[0]-child[0])/(t+alpha)+alpha/(t+alpha)*v
            return v
        allorders=[list(permutations(range(len(rt['facts'])))) for rt in routes]
        cost=lambda r,f:routes[r]['facts'][f]['cost']
        full=[sum(cost(r,f) for f in orders[0]) for r,orders in enumerate(allorders)]
        paths={}
        for r,orders in enumerate(allorders):
            for o in orders:
                stops=[]; reach=1.;price=0.;units=0
                for j,f in enumerate(o):
                    prob=local(r,f,o[:j]);units+=cost(r,f);price+=reach*cost(r,f)
                    stops.append((units,reach*(1-prob)));reach*=prob
                paths[r,o]=reach,price,stops
        for b in BUDGETS:
            for a in ARMS:
                base_a=('warm' if guards[d]['admit_warm'] else 'empirical') if a=='guard' else a
                if base_a=='no_read':best=[]
                else:
                    probs=[(1. if base_a=='all_t' else data[cid,r][base_a][0]) for r in range(2)]
                    best_score=0.;best=[]
                    for r,orders in enumerate(allorders):
                        if full[r]>b:continue
                        for o in orders:
                            reach,price,stops=paths[r,o];win=reach*probs[r]
                            first=[[r,list(o)]];s=win-.05*price
                            if s>best_score:best_score,best=s,first
                            other=1-r;mass=sum(v for spent,v in stops if spent+full[other]<=b)
                            if not mass:continue
                            for q in allorders[other]:
                                sr,pr,_=paths[other,q]
                                s=(win+mass*(sr*probs[other]))-.05*(price+mass*pr)
                                if s>best_score:best_score,best=s,first+[[other,list(q)]]
                require(chosen[cid,b,a]==best,'non-optimal/replaced frozen proposal: %s %s %s'%(cid,b,a));checked+=1
    return checked

def run(folder,*,portable=False):
    import math
    reg,counts=check_cases(read(folder/'cases.json'));check_partition(reg,counts)
    require(check_frozen(folder,('choices.json','census_predictions.json','models.json','guards.json','calibration.json','acquisition.json','fit-exposure.json','cases.json','study.py','file_adapter.py','sql_adapter.py','PROTOCOL.md','pre-acquisition.json','settlement_planner.rs','settlement_planner.py','settlement_model.py','local_model.py'))=='fc4a71d5197cadc7303e9ee6a69c99a721f71d3f6989d44e12b03e86f0689181','freeze differs from witnessed pre-outcome hash')
    traces=read(folder/'acquisition.json');labs,meta=check_acquisition(reg,traces)
    models=read(folder/'models.json');report,weights=check_models(reg,labs,models,portable=portable)
    model_exposure(reg,traces,labs,models,read(folder/'fit-exposure.json'))
    cal=read(folder/'calibration.json');cal,_=panel_check(reg,cal,cal,BUDGETS,tuple(a for a in ARMS if a!='guard'),'cal')
    selected,cache=panel_check(reg,read(folder/'choices.json'),read(folder/'evaluation.json'),BUDGETS,ARMS,'test')
    guards=read(folder/'guards.json');require(guards==read(folder/'freeze.json')['guard'],'guard changed')
    check_guard_and_controls(reg,cal,selected,guards)
    p=read(folder/'census_predictions.json');validate_baseline_forecasts(reg,p,models)
    rescored=rescore_frozen_policies(reg,models,p,read(folder/'choices.json'),guards)
    cm=census_metrics(reg,p,read(folder/'census.json'),weights,cache,portable=portable)
    pans=independent_panels(selected,reg,'test',ARMS);summ=read(folder/'summary.json')
    for d in DOMAINS:
        require(pans[d]==summ[d]['panels'],'summary denominators/outcomes/spent mismatch')
        for a,v in summ[d]['contrast'].items():compare_stats(v,pair_stats(selected,reg,'empirical',a,d))
        for a,by in cm['by_domain'][d].items():
            require(by['n']==summ[d]['census_count'] and math.isclose(by['brier'],summ[d]['brier'][a],abs_tol=1e-12),'census summary mismatch')
    return {'registration':len(reg),'calibration':len(cal),'test_replays':len(selected),'plans_rescored':rescored,'acquisition':meta,
            'reconstruction':report,'census':cm,'freeze':digest(folder/'freeze.json')}

if __name__=='__main__':
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder",nargs="?",type=Path,default=Path(__file__).parent)
    parser.add_argument("--portable",action="store_true",help="Report bounded numerical differences on replay. Frozen bytes and choices must still match exactly.")
    args=parser.parse_args()
    print(json.dumps(run(args.folder,portable=args.portable),sort_keys=True))
