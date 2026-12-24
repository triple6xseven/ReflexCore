"""Predeclared dependency challenge, actual same-session reuse on generated storage."""
import argparse,collections,hashlib,importlib.util,json,math,pathlib,sys
sys.dont_write_bytecode=True
import panel24,session24,marginal_order as oracle,integrity
PIN='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
SEED=24024
MODES={'weight':'stale','frozen_stale':'stale','frozen_reuse':'reuse','estimated_stale':'stale','estimated_reuse':'reuse','marginal_reuse':'reuse','warm_stale':'stale','scratch_stale':'stale','warm_reuse':'reuse','scratch_reuse':'reuse','reread_warm':'reread'}
ORDINARY=('weight','frozen_stale','frozen_reuse','warm_stale','warm_reuse','estimated_reuse','marginal_reuse')
PAIRS=(('frozen_reuse','frozen_stale'),('estimated_reuse','estimated_stale'),('warm_reuse','warm_stale'),('warm_reuse','scratch_reuse'),('warm_reuse','estimated_reuse'),('warm_reuse','marginal_reuse'),('warm_reuse','reread_warm'),('warm_reuse','weight'))
def canonical(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(v):return hashlib.sha256(canonical(v)).hexdigest()
def save(p,v):p.write_bytes(canonical(v)+b'\n')
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def public(v):
    if set(v)!={'graph','weights','cap','prior','observed'}:raise ValueError('unexpected policy input')
    return {k:v[k] for k in ('graph','weights','cap')}
def masks(v):
    p=list(v['prior']);mixed=p.copy()
    for i,b in v['observed']:mixed[i]=b
    return p,mixed
def choose(e,v,k,w,models):
    c=public(v);p,f=masks(v);obs=v['observed']
    if k=='weight':return e.fixed_orders(c,p)['weight']
    if k.startswith('estimated'):return oracle.pick_imputed(c['graph'],c['weights'],c['cap'],p,obs)
    if k=='marginal_reuse':return oracle.pick_order(c['graph'],c['weights'],c['cap'],p,obs)
    if k.startswith('frozen'):return e.pick(w,c,p if k.endswith('stale') else f)
    name='warm_reuse' if k=='reread_warm' else k
    return e.pick(models[name],c,p if name.endswith('stale') else f)
def val(r):
    return r['utility'] if r['status']=='Verified' and r['safety'] is True else None
def summarize(panel,selected,reference=None):
    ids=[c['id'] for c in panel];assert ids and len(ids)==len(set(ids))
    arms=list(selected[ids[0]])
    assert all(set(selected[i])==set(arms) for i in ids)
    common=[i for i in ids if all(val(r['receipt']) is not None for r in selected[i].values()) and (reference is None or all(val(r['receipt']) is not None for r in reference[i].values()))]
    means={}
    for k in arms:
        rows=[selected[i][k]['receipt'] for i in ids]
        means[k]={'common_mean':math.fsum(val(selected[i][k]['receipt']) for i in common)/len(common) if common else None,
                  'statuses':dict(collections.Counter(r['status'] for r in rows)),'total_probes':sum(r['probes'] for r in rows),
                  'planning_probes':sum(selected[i][k]['audit']['planning_probes'] for i in ids),'execution_probes':sum(selected[i][k]['audit']['execution_probes'] for i in ids)}
    pairs={}
    for a,b in PAIRS:
        if a not in arms or b not in arms:continue
        d=[];changed=0
        for i in ids:
            x,y=selected[i][a]['receipt'],selected[i][b]['receipt'];changed+=x['order']!=y['order']
            if val(x) is not None and val(y) is not None:d.append(val(x)-val(y))
        pairs[a+'_vs_'+b]={'compared':len(d),'changed_order':changed,'wins':sum(x>1e-12 for x in d),'harms':sum(x< -1e-12 for x in d),'ties':sum(abs(x)<=1e-12 for x in d),'unresolved':len(ids)-len(d),'paired_delta':math.fsum(d)/len(d) if d else None}
    result={'attempted':len(ids),'common':len(common),'means':means,'pairs':pairs}
    if reference is not None:
        gross=[max(val(r['receipt']) for r in reference[i].values()) for i in common]
        result['oracle_mean']=math.fsum(gross)/len(gross) if gross else None
        result['weight_optimal']=sum(abs(v-val(selected[i]['weight']['receipt']))<=1e-12 for i,v in zip(common,gross))
    return result
def main():
    pa=argparse.ArgumentParser();pa.add_argument('--studies',type=pathlib.Path,required=True);pa.add_argument('--weights',type=pathlib.Path,required=True);pa.add_argument('--out',type=pathlib.Path,required=True);a=pa.parse_args()
    a.out.mkdir();s=a.studies.resolve();old=s/'16-goal-order-transfer';sys.path.insert(0,str(old))
    import experiment as e
    import model as m
    prior=module('continual',s/'21-continual-replay'/'experiment.py')
    with a.weights.open('rb') as f:raw=f.read(32769)
    if len(raw)>32768:raise ValueError('weights too large')
    w=json.loads(raw);w=w.get('model',w)
    if digest(w)!=PIN:raise ValueError('wrong model digest')
    challenge,proof=panel24.build(s);ordinary=panel24.ordinary_control(s);all_cases=challenge+ordinary
    assert len({c['id'] for c in all_cases})==384
    manifest=[e.case_manifest(c) for c in all_cases];save(a.out/'manifest.json',manifest);save(a.out/'split-proof.json',proof)
    priors={c['id']:e.observed_prior(c) for c in all_cases};assert all(priors[c['id']]==c['old'] for c in all_cases)
    observations={i:{'prior':p,'observed':None} for i,p in priors.items()}
    def trial(c,mode,decide,policy=None):
        i=c['id'];captured=[]
        def checked(v):
            public(v);assert list(v['prior'])==priors[i];captured.append(v)
            return decide(v)
        r,b=session24.run(e,integrity,c,priors[i],checked,mode=mode)
        assert len(captured)==1 and r['safety'] is True and r['probes']==b['planning_probes']+b['execution_probes']
        v=captured[0]
        if mode!='stale':
            obs=[list(x) for x in v['observed']]
            assert [x[0] for x in obs]==list(panel24.probe_indices(c))
            assert all(bit==(c['expected'][j]==c['initial'][j]) for j,bit in obs)
            if observations[i]['observed'] is None:observations[i]['observed']=obs
            else:assert observations[i]['observed']==obs
        else:assert not v['observed']
        if mode!='reread':prior.verified_utility(c,r['order'],r,e)
        elif val(r) is not None:assert abs(val(r)-(r['weighted_complete']-r['writes']/(4*c['cap'])-r['probes']/32))<1e-12
        events=b.pop('events');b['events_pin']=digest(events)
        x={'mode':mode,'receipt':r,'audit':b}
        if policy is not None:x['policy']=policy
        return x,v
    fit=[c for c in challenge if c['split'].endswith('_fit')];ev=[c for c in challenge if c['split'].endswith('_eval')]
    train=[];labels={'stale':[],'reuse':[]}
    for c in fit:
        for o in e.ORDERS:
            x,v=trial(c,'reuse',lambda _:o);train.append(x);g=val(x['receipt'])
            if g is not None:
                p,f=masks(v);pub=public(v)
                labels['stale'].append({'features':e.features(pub,o,p),'label':g})
                labels['reuse'].append({'features':e.features(pub,o,f),'label':g})
    assert len(labels['stale'])==len(labels['reuse'])>0
    save(a.out/'train-receipts.json',train);save(a.out/'training-labels.json',labels)
    models={}
    for k,l in labels.items():
        models['warm_'+k]=m.fit(l,SEED,initial=w,epochs=20)
        models['scratch_'+k]=m.fit(l,SEED,initial=m._fresh(1703),epochs=20)
    assert digest(w)==PIN
    training={'labels':len(labels['stale']),'updates_each':len(labels['stale'])*20,'model_sha256':{k:digest(v) for k,v in models.items()},'fit_seed':SEED,'prior_sha256':PIN,'labels_sha256':digest(labels)}
    save(a.out/'training.json',training)
    me=pathlib.Path(__file__).resolve().parent
    freeze={'manifest_sha256':digest(manifest),'training_sha256':digest(training),'methods':MODES,'implementation_sha256':{n:hashlib.sha256((me/n).read_bytes()).hexdigest() for n in ('experiment.py','session24.py','marginal_order.py','panel24.py','integrity.py')}}
    save(a.out/'freeze.json',freeze);freeze_sha=digest(freeze)
    full=[];chosen=[];ordinary_rows=[];by={};ref={};ordinary_by={}
    # Actual learned decisions occur on a fresh materialization, not replayed from an outcome table.
    # Run chosen policy first, then diagnostic all-order counterfactuals.
    for c in ev:
        i=c['id'];by[i]={}
        for k,mode in MODES.items():
            x,_=trial(c,mode,lambda v,k=k:choose(e,v,k,w,models),k);chosen.append(x);by[i][k]=x
        assert by[i]['warm_reuse']['receipt']['order']==by[i]['reread_warm']['receipt']['order']
        ref[i]={}
        for mode in ('stale','reuse'):
            for o in e.ORDERS:
                x,_=trial(c,mode,lambda _:o);full.append(x);ref[i][mode,tuple(o)]=x
        for k,x in by[i].items():
            if x['mode']=='reread':
                base=by[i]['warm_reuse']['receipt'];r=x['receipt']
                assert all(base[key]==r[key] for key in base if key not in ('probes','utility'))
                if val(base) is not None:assert base['probes']+len(observations[i]['observed'])==r['probes'] and abs(val(base)-val(r)-len(observations[i]['observed'])/32)<1e-12
            else:
                q=ref[i][x['mode'],tuple(x['receipt']['order'])]
                assert q['receipt']==x['receipt'] and q['audit']==x['audit']
        for o in e.ORDERS:
            a0=ref[i]['stale',o]['receipt'];a1=ref[i]['reuse',o]['receipt']
            assert all(a0[key]==a1[key] for key in a0 if key not in ('probes','utility'))
            if val(a0) is not None:assert a0==a1
    for c in ordinary:
        i=c['id'];ordinary_by[i]={}
        for k in ORDINARY:
            x,_=trial(c,MODES[k],lambda v,k=k:choose(e,v,k,w,models),k);ordinary_rows.append(x);ordinary_by[i][k]=x
    assert digest(json.loads((a.out/'freeze.json').read_bytes()))==freeze_sha and digest(training)==freeze['training_sha256']
    save(a.out/'eval-receipts.json',full);save(a.out/'selected-receipts.json',chosen);save(a.out/'ordinary-receipts.json',ordinary_rows);save(a.out/'observations.json',observations)
    summary={}
    for k in ('file','sqlite'):
        summary[k]={'challenge':summarize([c for c in ev if c['engine']==k],by,ref),'ordinary_retention':summarize([c for c in ordinary if c['engine']==k],ordinary_by)}
    all_rows=train+full+chosen+ordinary_rows
    report={'base':'d3d55df1daa354382b0588237f1b29afb360080b','qualification':'REVIEW_ONLY','split_proof':proof,'freeze_sha256':freeze_sha,'training':training,'counts':{'new_cases':len(challenge),'ordinary_reused_cases':len(ordinary),'train_trials':len(train),'all_order_trials':len(full),'live_selected_trials':len(chosen),'ordinary_trials':len(ordinary_rows),'prior_bits':8*len(all_cases),'planning_probes':sum(x['audit']['planning_probes'] for x in all_rows),'execution_probes':sum(x['audit']['execution_probes'] for x in all_rows)},'all_safety':all(x['receipt']['safety'] is True for x in all_rows),'summary':summary}
    save(a.out/'report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':main()
