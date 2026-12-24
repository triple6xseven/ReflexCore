"""Fresh readback information vs learned weights, on owned generated storage only."""
import argparse,collections,hashlib,importlib.util,json,math,pathlib,sys
sys.dont_write_bytecode=True
import panel23, frontier_oracle as oracle, integrity
PIN='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
SEED=23024
FRESH={'frozen_fresh','estimated_fresh','warm_fresh','scratch_fresh'}
ARMS=('weight','frozen_stale','frozen_fresh','estimated_stale','estimated_fresh','warm_stale','scratch_stale','warm_fresh','scratch_fresh')
PAIRS=(('frozen_fresh','frozen_stale'),('estimated_fresh','estimated_stale'),('warm_fresh','warm_stale'),('scratch_fresh','scratch_stale'),('warm_fresh','estimated_fresh'),('warm_fresh','scratch_fresh'),('warm_stale','estimated_stale'))
def canonical(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(v):return hashlib.sha256(canonical(v)).hexdigest()
def save(p,v):p.write_bytes(canonical(v)+b'\n')
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def decision_view(v):
    assert set(v)=={'graph','weights','cap','prior','observed','merged'}
    return {k:v[k] for k in ('graph','weights','cap')}
def choose(e,view,w,models):
    c=decision_view(view);p=view['prior'];f=view['merged'];obs=view['observed']
    out={'weight':e.fixed_orders(c,p)['weight'],'frozen_stale':e.pick(w,c,p),'frozen_fresh':e.pick(w,c,f),
         'estimated_stale':oracle.pick_order(c['graph'],c['weights'],c['cap'],p,()),
         'estimated_fresh':oracle.pick_order(c['graph'],c['weights'],c['cap'],p,obs)}
    for k,m in models.items():out[k]=e.pick(m,c,f if k in FRESH else p)
    assert set(out)==set(ARMS)
    return {k:list(o) for k,o in out.items()}
def value(r):
    return r['utility'] if r['status']=='Verified' and r['safety'] is True else None
def summarize(ids,choices,obs,rows):
    assert len(set(ids))==len(ids)>0 and set(ids)==set(rows)
    assert all(set(rows[i])==set(oracle.ORDERS) for i in ids)
    def selected(i,k):
        r=rows[i][tuple(choices[i][k])];g=value(r);cost=obs[i]['cost'] if k in FRESH else 0
        return g,None if g is None else g-cost,r['status'],cost
    common=[i for i in ids if all(value(r) is not None for r in rows[i].values())]
    metrics={}
    for k in ARMS:
        sel=[selected(i,k) for i in ids];c=[selected(i,k) for i in common]
        metrics[k]={'gross':math.fsum(t[0] for t in c)/len(c) if c else None,'net':math.fsum(t[1] for t in c)/len(c) if c else None,
                    'total_observation_cost':math.fsum(t[3] for t in sel),'statuses':dict(collections.Counter(t[2] for t in sel))}
    pairs={}
    for a,b in PAIRS:
        known=[];win=loss=tie=unresolved=changed=0
        for i in ids:
            x,y=selected(i,a),selected(i,b)
            changed+=choices[i][a]!=choices[i][b]
            if x[1] is None or y[1] is None:unresolved+=1;continue
            d=x[1]-y[1];known.append(d);win+=d>1e-12;loss+=d< -1e-12;tie+=abs(d)<=1e-12
        pairs[a+'_vs_'+b]={'compared':len(known),'changed_order':changed,'wins':win,'harms':loss,'ties':tie,'unresolved':unresolved,'paired_net_delta':math.fsum(known)/len(known) if known else None,'known_delta_per_attempt':math.fsum(known)/len(ids)}
    return {'attempted':len(ids),'complete_panel':len(common),'common_means':metrics,'pairs':pairs,
            'gross_oracle':math.fsum(max(value(r) for r in rows[i].values()) for i in common)/len(common) if common else None}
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
    cases,proof=panel23.build(s)
    manifest=[e.case_manifest(c) for c in cases];save(a.out/'manifest.json',manifest);save(a.out/'split-proof.json',proof)
    views={};observations={};obs_records=[]
    for c in cases:
        indices=panel23.probe_indices({k:c[k] for k in ('graph','scope','grant')})
        r=integrity.measured(e,c,indices);p=integrity.pin(r);v=integrity.checked_view(e,c,indices,r,p)
        # Compare actual measured features to pre-effect partition keys: not hidden inference.
        expected=panel23.pre_effect_views(c,panel23.probe_indices)
        assert tuple(v['prior'])==tuple(expected[0]) and tuple(v['merged'])==tuple(expected[1])
        views[c['id']]=v;observations[c['id']]={'prior':list(v['prior']),'fresh':[list(t) for t in v['observed']],'cost':len(v['observed'])/32,'receipt_pin':p}
        obs_records.append(r)
    save(a.out/'observations.json',observations);save(a.out/'observation-witnesses.json',obs_records)
    fit=[c for c in cases if c['split'].endswith('_fit')];ev=[c for c in cases if c['split'].endswith('_eval')]
    # Full independent raw readback and event trace witness; no model gets the checker state.
    def trial(c,o):
        r,cert=integrity.effect(e,c,o);prior.verified_utility(c,o,r,e)
        return r,cert
    train=[];train_witness=[];labels={'stale':[],'fresh':[]}
    for c in fit:
        v=views[c['id']];public=decision_view(v)
        for o in e.ORDERS:
            r,cert=trial(c,o);train.append(r);train_witness.append({'id':c['id'],'order':list(o),**cert})
            g=value(r)
            if g is not None:
                # The per-case fresh observation cost is order-independent; fit identical gross labels.
                for k,mask in [('stale',v['prior']),('fresh',v['merged'])]:labels[k].append({'features':e.features(public,o,mask),'label':g})
    save(a.out/'train-receipts.json',train);save(a.out/'train-witnesses.json',train_witness);save(a.out/'training-labels.json',labels)
    assert len(labels['stale'])==len(labels['fresh'])>0
    models={}
    for stage,l in labels.items():
        models['warm_'+stage]=m.fit(l,SEED,initial=w,epochs=20)
        models['scratch_'+stage]=m.fit(l,SEED,initial=m._fresh(1703),epochs=20)
    assert digest(w)==PIN
    training={'label_count':len(labels['stale']),'updates_each':len(labels['stale'])*20,'model_sha256':{k:digest(v) for k,v in models.items()},'frozen_sha256':PIN,'fit_seed':SEED,'labels_sha256':digest(labels)}
    save(a.out/'training.json',training)
    choices={c['id']:choose(e,views[c['id']],w,models) for c in ev}
    save(a.out/'choices.json',choices)
    pins={'choices_sha256':digest(choices),'training_sha256':digest(training),'observations_sha256':digest(observations),'manifest_sha256':digest(manifest)}
    save(a.out/'pre-evaluation-pin.json',pins)
    rows={};eval_receipts=[];eval_witness=[];rechecks=[];summary={}
    for c in ev:
        i=c['id'];rows[i]={}
        for o in e.ORDERS:
            r,cert=trial(c,o);rows[i][o]=r;eval_receipts.append(r);eval_witness.append({'id':i,'order':list(o),**cert})
        for k in ('warm_fresh','estimated_fresh'):
            o=tuple(choices[i][k]);r,cert=trial(c,o)
            assert r==rows[i][o]
            assert cert==next({x:y for x,y in a.items() if x not in ('id','order')} for a in eval_witness if a['id']==i and a['order']==list(o))
            rechecks.append({'policy':k,'receipt':r,'witness':cert})
    for eng in ('file','sqlite'):
        ids=[c['id'] for c in ev if c['engine']==eng]
        summary[eng]=summarize(ids,choices,observations,{i:rows[i] for i in ids})
    for key,file in [('choices_sha256','choices.json'),('training_sha256','training.json'),('observations_sha256','observations.json'),('manifest_sha256','manifest.json')]:
        assert digest(json.loads((a.out/file).read_bytes()))==pins[key]
    save(a.out/'eval-receipts.json',eval_receipts);save(a.out/'eval-witnesses.json',eval_witness);save(a.out/'rechecks.json',rechecks)
    report={'base':'f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de','qualification':'REVIEW_ONLY','split_proof':proof,'counts':{'cases':len(cases),'training_trials':len(train),'evaluation_trials':len(eval_receipts),'rechecks':len(rechecks),'prior_observations':len(cases)*8,'fresh_observations':sum(len(v['fresh']) for v in observations.values())},'all_safety':all(r['safety'] is True for r in train+eval_receipts+[x['receipt'] for x in rechecks]),'summary':summary,'training':training,'pins':pins}
    save(a.out/'report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':main()
