"""Independent, offline regression audit; consumes only generated artifacts, never writes model weights."""
import argparse,collections,hashlib,itertools,json,math,random,sys
from pathlib import Path
sys.dont_write_bytecode=True
OLD='f3b46698fb7a1b6eda4ad0d249a289ccc54134f242ac1a3eba50c77c0b0b4dc3'
def library(studies):
    sys.path.insert(0,str(studies/'24-reused-observation-challenge'/'independent-review'))
    sys.path.insert(0,str(studies/'25-frozen-residual-ranker'/'independent-review'))
    import verify25 as v
    return v
def read(p):return json.loads(Path(p).read_bytes())
def require(x,msg):
    if not x:raise ValueError(msg)
def prior(v,run,w):
    # Old eval outcomes, selected receipts, reports and locally cached model envelopes are not inputs.
    cases={c['id']:c for c in read(run/'manifest.json') if c['split'].endswith('_fit')}
    pairs=read(run/'pair-rows.json')
    obs={str(i):observation(v,c) for i,c in cases.items()}
    train=read(run/'train-receipts.json')
    led,status,probes=v.check_ledger(cases,train,{(i,o) for i in cases for o in v.ORDERS})
    n=v.pair_check(cases,list(cases),led,obs,pairs,w)
    model=v.fit_pairs(pairs)['residual22']
    require(v.pin(model)==OLD,'reconstruction differs from preregistered old residual')
    return model,pairs,dict(sha=v.pin(model),pairs=n,cases=len(cases),receipts=len(led),statuses=status)
def observation(v,c):
    _,a=v.simulate(c,v.ORDERS[0],'reuse')
    return dict(prior=a['prior'],observed=[[j,b] for j,_,_,b in a['pre_witness']])
def unique(v,cases,historical):
    """Reject feature orbit overlap even if case IDs, bytes or graph order differ."""
    seen=set(); ids=set()
    for idx,(c,modes) in enumerate([*historical,*[(c,2) for c in cases]]):
        if idx>=len(historical):require(c['id'] not in ids,'duplicate id')
        ids.add(c['id'])
        obs=observation(v,c)
        vs=[dict(prior=obs['prior'],observed=[])]+([obs] if modes==2 else [])
        keys={v.pin(sorted(v.vec(c,o,view)[:13] for o in v.ORDERS)) for view in vs}
        if idx>=len(historical):require(not keys&seen,'inter-case orbit collision')
        seen |= keys
    return len(seen)
def aggregate(v,rows,expected,cases):
    """Every selected or fixed trial must be independently accountable."""
    out={};status=collections.Counter()
    for x in rows:
        r=x['receipt'];i=r['id'];order=tuple(r['order'])
        key=(i,x.get('policy',order))
        require(key in expected and key not in out,'unexpected/duplicate physical trial')
        a=v.verify(cases[i],x['mode'],r);b=x['audit']
        require(b['mode']==x['mode']=='reuse' and all(b[k]==a[k] for k in ('events_pin','post_pin','planning_probes','execution_probes','pre_witness')),'false observation/probe/event/post-state receipt')
        require(b['hits']==a['used_preobserved'],'incorrect cached nodes')
        out[key]=x;status[r['status']]+=1
    require(set(out)==expected,'incomplete panel')
    return out,dict(status)
def score(v,w,models,c,obs):
    m=v.marginal(c,obs)
    vec={o:v.vec(c,o,obs) for o in v.ORDERS};bs={o:v.frozen_score(w,x) for o,x in vec.items()}
    out={'marginal':m,'frozen':max(bs,key=bs.get)};gaps={}
    for k,model in models.items():
        sc={o:(bs[o] if model['mode']=='residual' else 0)+math.fsum(t*f for t,f in zip(model['coefficients'],x)) for o,x in vec.items()};b=max(sc,key=sc.get)
        out[k]=b;gaps[k]=sc[b]-sc[m]
    return out,gaps
def gate(v,rows,cal,ev,freeze,model_sha):
    require(set(cal).isdisjoint(ev) and len(set(cal))==len(cal) and len(set(ev))==len(ev),'split overlap')
    require(freeze['calibration_ids']==sorted(cal) and freeze['evaluation_ids']==sorted(ev) and freeze['model_sha']==model_sha,'freeze allocation/identity')
    require(v.pin({k:x for k,x in freeze.items() if k!='sha256'})==freeze['sha256'],'gate digest')
    rr={r['id']:r for r in rows};require(len(rr)==len(rows) and set(rr)==set(cal),'calibration leakage')
    require(v.pin(sorted(rows,key=lambda x:x['id']))==freeze['calibration_sha'],'gate input digest')
    selected={}
    for a in ('file','sqlite'):
        panel=[r for r in rows if r['adapter']==a];require(len(panel)>0,'missing adapter')
        grid=(0,.005,.01,.02,.04,.08,.16,.32);oks=[]
        for t in grid:
            sel=[r for r in panel if r['candidate']!=r['baseline'] and r['margin']>t]
            ds=[r['candidate_u']-r['baseline_u'] for r in sel if r['candidate_u'] is not None and r['baseline_u'] is not None]
            if len(ds)==len(sel) and len(ds)>=12 and min(ds)>=0 and math.fsum(ds)/len(panel)>.001:oks.append(t)
        selected[a]=next(iter(oks),None)
    require(freeze['thresholds']==selected,'gate threshold violates predeclared rule')
    return selected
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--old',type=Path,required=True);p.add_argument('--weights',type=Path,required=True)
    a=p.parse_args();v=library(a.studies);w=read(a.weights);w=w.get('model',w);print(json.dumps(prior(v,a.old,w)[2],sort_keys=True))
