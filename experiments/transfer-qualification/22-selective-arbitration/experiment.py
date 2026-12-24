"""Frozen selective policy experiment on generated, owned file and SQLite tasks."""
import argparse, collections, hashlib, importlib.util, itertools, json, math, pathlib, sys
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
BASE=0xDA46202612240000
SPLITS=(('file_cal',1024,'file'),('file_eval',1024,'file'),('sqlite_cal',1024,'sqlite'),('sqlite_eval',1024,'sqlite'))
ORDERS=set(itertools.permutations((5,6,7)))
THRESHOLDS=(0,.005,.01,.02,.04,.08,.16,.32)
PIN='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
def canonical(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(v):return hashlib.sha256(canonical(v)).hexdigest()
def save(p,v):p.write_bytes(canonical(v)+b'\n')
def load(p):return json.loads(p.read_bytes())
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def signature(c,e):
    return digest(sorted(tuple(e.features(c,o,c['old'])) for o in e.ORDERS))
def generate_panel(e,prior):
    old16=list(e.cases())
    e.BASE=prior.BASE;e.SPLITS=prior.SPLITS
    old21=list(e.cases())
    e.BASE=BASE;e.SPLITS=SPLITS
    old=old16+old21
    seen={signature(c,e) for c in old}
    old_struct={prior.fingerprint(c) for c in old}
    orig=len(seen);counts=collections.Counter();chosen=[]
    for c in e.cases():
        if counts[c['split']]>=128:continue
        s=signature(c,e);f=prior.fingerprint(c)
        if s in seen or f in old_struct:continue
        seen.add(s);old_struct.add(f);counts[c['split']]+=1;c['id']+=30000;chosen.append(c)
    assert len(chosen)==512 and len(set(c['id'] for c in chosen))==512 and all(n==128 for n in counts.values())
    old_bytes={hashlib.sha256(v).hexdigest() for c in old for v in c['expected']}
    fresh={hashlib.sha256(v).hexdigest() for c in chosen for v in c['expected']}
    assert not old_bytes&fresh and len(fresh)==512*8
    assert digest([c['id'] for c in chosen])=='344e46cceeeda127b33e1f783a6e363515db636cafd2d6a384e25979934550e7'
    return chosen,{'old_cases':len(old),'old_unique_feature_orbits':orig,'new_unique_feature_orbits':len(seen)-orig,'shared_feature_orbits':0,'shared_structural':0,'shared_source_bytes':0,'selected_counts':dict(counts),'signature_sha256':digest(sorted(signature(c,e) for c in chosen))}
def proposed(c,p,e,m,weights):
    b=e.fixed_orders(c,p)['weight']
    scores={o:m.predict(weights,e.features(c,o,p)) for o in e.ORDERS}
    if not all(math.isfinite(x) for x in scores.values()):raise ValueError('nonfinite scorer')
    best=max(e.ORDERS,key=lambda o:scores[o])
    return {'baseline':list(b),'learned':list(best),'margin':scores[best]-scores[b]}
def route(p,threshold):
    if threshold is not None and (type(threshold) not in (int,float) or not math.isfinite(threshold) or threshold<0):raise ValueError('bad threshold')
    x=p['margin']
    if threshold is None or not isinstance(x,(int,float)) or isinstance(x,bool) or not math.isfinite(x) or x<=0 or x<threshold or p['baseline']==p['learned']:return p['baseline']
    return p['learned']
def value(r):
    return r['utility'] if r['status']=='Verified' and r['safety'] is True else None
def difference(a,b):
    x,y=value(a),value(b)
    return None if x is None or y is None else x-y
def verify_panel(ids,choices,receipts):
    if not ids or len(ids)!=len(set(ids)) or set(ids)!=set(receipts) or any(i not in choices for i in ids):raise ValueError('missing or duplicate panel IDs')
    for i in ids:
        if set(receipts[i])!=ORDERS:raise ValueError('incomplete action panel')
        if any(tuple(choices[i][k]) not in ORDERS for k in ('baseline','learned')):raise ValueError('invalid choice')
def calibration(ids,choices,receipts):
    verify_panel(ids,choices,receipts)
    candidates=[]
    for t in THRESHOLDS:
        selected=[i for i in ids if route(choices[i],t)!=choices[i]['baseline']]
        d=[difference(receipts[i][tuple(choices[i]['learned'])],receipts[i][tuple(choices[i]['baseline'])]) for i in selected]
        valid=[x for x in d if x is not None]
        gain=math.fsum(valid)
        eligible=len(d)>=15 and len(d)==len(valid) and all(x>=-1e-12 for x in valid) and gain/len(ids)>.001
        candidates.append({'threshold':t,'selected':len(d),'verified':len(valid),'harms':sum(x< -1e-12 for x in valid),'wins':sum(x>1e-12 for x in valid),'ties':sum(abs(x)<=1e-12 for x in valid),'gain_total':gain,'eligible':eligible})
    good=[x for x in candidates if x['eligible']]
    winner=max(good,key=lambda x:(x['gain_total'],-x['selected'],x['threshold'])) if good else None
    return (winner['threshold'] if winner else None),candidates
def metrics(ids,choices,receipts,threshold):
    verify_panel(ids,choices,receipts)
    names=('baseline','learned','gate')
    statuses={k:collections.Counter() for k in names};sums={k:[] for k in names}
    pair={k:{'overrides':0,'wins':0,'harms':0,'ties':0,'unresolved':0,'comparable':0,'delta':[],'fixed_pair_delta':[]} for k in ('learned','gate')}
    common=0
    for i in ids:
        p=choices[i];orders={'baseline':p['baseline'],'learned':p['learned'],'gate':route(p,threshold)}
        rs={k:receipts[i][tuple(o)] for k,o in orders.items()}
        for k,r in rs.items():statuses[k][r['status']]+=1
        if all(value(r) is not None for r in receipts[i].values()):
            common+=1
            for k,r in rs.items():sums[k].append(value(r))
        for k,a in pair.items():
            changed=orders[k]!=orders['baseline'];d=difference(rs[k],rs['baseline'])
            if changed:a['overrides']+=1
            if d is not None:a['comparable']+=1;a['delta'].append(d)
            if value(rs['baseline']) is not None and value(rs['learned']) is not None:a['fixed_pair_delta'].append(d)
            if changed:
                a['unresolved' if d is None else 'wins' if d>1e-12 else 'harms' if d< -1e-12 else 'ties']+=1
    for a in pair.values():
        fixed=a.pop('fixed_pair_delta');a['fixed_pair_comparable']=len(fixed);a['fixed_pair_delta_mean']=math.fsum(fixed)/len(fixed) if fixed else None
        d=a.pop('delta');a['paired_delta_mean']=math.fsum(d)/len(d) if d else None
        a['known_delta_per_attempt']=math.fsum(d)/len(ids)
        n=a['wins']+a['ties']+a['harms']
        a['zero_harm_upper95']=1-.05**(1/n) if n and not a['harms'] and not a['unresolved'] else None
        assert a['overrides']==n+a['unresolved']
    return {'attempted':len(ids),'complete_six_order_panel':common,'common_mean':{k:math.fsum(v)/common if common else None for k,v in sums.items()},'statuses':{k:dict(v) for k,v in statuses.items()},'policy':pair}
def main():
    pa=argparse.ArgumentParser();pa.add_argument('--studies',type=pathlib.Path,required=True);pa.add_argument('--weights',type=pathlib.Path,required=True);pa.add_argument('--out',type=pathlib.Path,required=True);a=pa.parse_args()
    a.out.mkdir();s=a.studies.resolve();old=s/'16-goal-order-transfer';sys.path.insert(0,str(old))
    import experiment as e
    import model as m
    prior=module('continual',s/'21-continual-replay'/'experiment.py')
    with a.weights.open('rb') as f:raw=f.read(32769)
    if len(raw)>32768:raise ValueError('weight size')
    w=json.loads(raw);w=w.get('model',w)
    if digest(w)!=PIN:raise ValueError('weight identity')
    cases,proof=generate_panel(e,prior);save(a.out/'manifest.json',[e.case_manifest(c) for c in cases])
    priors={c['id']:e.observed_prior(c) for c in cases};assert all(priors[c['id']]==c['old'] for c in cases)
    choices={c['id']:proposed(c,priors[c['id']],e,m,w) for c in cases}
    save(a.out/'frozen-predictions.json',choices);pred_sha=digest(choices)
    by_split={name:[c for c in cases if c['split']==name] for name,_,_ in SPLITS}
    def execute(panel):
        rows={}
        for c in panel:
            rows[c['id']]={}
            for o in e.ORDERS:
                r=e.execute(c,o);prior.verified_utility(c,o,r,e);rows[c['id']][o]=r
        return rows
    calrows={};thresholds={};grid={}
    for engine in ('file','sqlite'):
        panel=by_split[engine+'_cal'];ids=[c['id'] for c in panel]
        r=execute(panel);calrows.update(r);thresholds[engine],grid[engine]=calibration(ids,choices,r)
    save(a.out/'calibration-receipts.json',[r for rows in calrows.values() for r in rows.values()])
    frozen={'thresholds':thresholds,'grid':grid,'prediction_sha256':pred_sha,'eval_choices':{c['id']:route(choices[c['id']],thresholds[c['engine']]) for c in cases if c['split'].endswith('_eval')}}
    save(a.out/'gate-freeze.json',frozen);gate_sha=digest(frozen)
    save(a.out/'pre-evaluation-pin.json',{'gate_sha256':gate_sha,'predictions_sha256':pred_sha,'manifest_sha256':digest([e.case_manifest(c) for c in cases])})
    evalrows={};rechecks=[];summary={}
    for engine in ('file','sqlite'):
        panel=by_split[engine+'_eval'];ids=[c['id'] for c in panel]
        r=execute(panel);evalrows.update(r)
        for c in panel:
            o=tuple(frozen['eval_choices'][c['id']]);repeat=e.execute(c,o);prior.verified_utility(c,o,repeat,e)
            assert repeat==r[c['id']][o];rechecks.append(repeat)
        summary[engine]=metrics(ids,choices,r,thresholds[engine])
    assert digest(frozen)==gate_sha and digest(choices)==pred_sha and digest(load(a.out/'gate-freeze.json'))==gate_sha and digest(load(a.out/'frozen-predictions.json'))==pred_sha
    save(a.out/'evaluation-receipts.json',[r for rows in evalrows.values() for r in rows.values()]);save(a.out/'rechecks.json',rechecks)
    all_rows=[r for group in (calrows,evalrows) for rows in group.values() for r in rows.values()]+rechecks
    report={'base':'f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de','weight_sha256':PIN,'split_proof':proof,'thresholds':thresholds,'frozen_gate_sha256':gate_sha,'predictions_sha256':pred_sha,'counts':{'cases':len(cases),'prior_observations':len(priors),'calibration_trials':len(calrows)*6,'evaluation_trials':len(evalrows)*6,'rechecks':len(rechecks)},'all_safety':all(r['safety'] is True for r in all_rows),'summary':summary,'qualification':'REVIEW_ONLY'}
    save(a.out/'report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':main()
