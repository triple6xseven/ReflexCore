"""Frozen base + learned pairwise residual on generated owned storage tasks."""
import argparse,collections,hashlib,importlib.util,itertools,json,math,pathlib,sys
sys.dont_write_bytecode=True
import residual_ranker as rank, panel25
PIN='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'
POLICIES={'weight':'stale','frozen':'reuse','estimated':'reuse','marginal':'reuse','residual22':'reuse','scratch22':'reuse','residual13':'reuse'}
PAIRS=(('residual22','frozen'),('residual22','scratch22'),('residual22','residual13'),('residual22','estimated'),('residual22','marginal'),('residual22','weight'),('frozen','weight'))
def canonical(v):return json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(v):return hashlib.sha256(canonical(v)).hexdigest()
def save(p,v):p.write_bytes(canonical(v)+b'\n')
def module(name,p):
    spec=importlib.util.spec_from_file_location(name,p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def phi_rows(e,m,v,w):
    if set(v)!={'graph','weights','cap','prior','observed'}:raise ValueError('unexpected decision inputs')
    g,weights,cap,p,obs=(v[k] for k in ('graph','weights','cap','prior','observed'))
    mixed=list(p)
    for i,b in obs:mixed[i]=b
    pub={'graph':g,'weights':weights,'cap':cap}
    out={}
    for o in e.ORDERS:
        x=rank.features(g,weights,cap,p,obs,o)
        assert tuple(e.features(pub,o,mixed))==x[:13]
        out[o]=(x,m.predict(w,x[:13]))
    return out
def ablate(x):return tuple(x[:13])+(0.0,)*9
def pick(e,m,oracle,v,k,w,models):
    g,weights,cap,p,obs=(v[x] for x in ('graph','weights','cap','prior','observed'))
    if k=='weight':return e.fixed_orders({'graph':g,'weights':weights,'cap':cap},p)['weight']
    if k=='estimated':return oracle.pick_imputed(g,weights,cap,p,obs)
    if k=='marginal':return oracle.pick_order(g,weights,cap,p,obs)
    rows=phi_rows(e,m,v,w)
    if k=='frozen':return max(e.ORDERS,key=lambda o:rows[o][1])
    if k=='residual13':rows={o:(ablate(x),s) for o,(x,s) in rows.items()}
    return rank.pick_order(models[k],rows)
def val(r):
    return r['utility'] if r['status']=='Verified' and r['safety'] is True else None
def admit_pairs(c,rows,features):
    # Caller binds actual receipt at trusted runtime; no receipt/prediction from an external source.
    if not c['split'].endswith('_fit') or c['id']<60000 or set(rows)!=set(rank.ORDERS) or set(features)!=set(rank.ORDERS):raise ValueError('not full fit case')
    for o,r in rows.items():
        if r['id']!=c['id'] or r['split']!=c['split'] or r['order']!=list(o):raise ValueError('wrong fit receipt')
    result=[]
    for a,b in itertools.combinations(rank.ORDERS,2):
        u,v=val(rows[a]),val(rows[b])
        if u is None or v is None:continue
        x,y=features[a],features[b]
        rank.pair(x[0],y[0],x[1],y[1],u,v)
        result.append(dict(id=c['id'],left=list(a),right=list(b),left_features=x[0],right_features=y[0],left_score=x[1],right_score=y[1],left_utility=u,right_utility=v))
    return result
def summarize(ids,selected,reference=None):
    if not ids or len(ids)!=len(set(ids)) or set(ids)!=set(selected):raise ValueError('bad panel')
    if reference is not None and (set(ids)!=set(reference) or any(set(reference[i])!=set(rank.ORDERS) for i in ids)):raise ValueError('missing references')
    common=[i for i in ids if all(val(r['receipt']) is not None for r in selected[i].values()) and (reference is None or all(val(r['receipt']) is not None for r in reference[i].values()))]
    means={}
    for k in POLICIES:
        rows=[selected[i][k]['receipt'] for i in ids]
        means[k]={'common_mean':math.fsum(val(selected[i][k]['receipt']) for i in common)/len(common) if common else None,
                  'statuses':dict(collections.Counter(r['status'] for r in rows)),'total_probes':sum(r['probes'] for r in rows)}
    pairs={}
    for a,b in PAIRS:
        ds=[];changed=0
        for i in ids:
            x,y=selected[i][a]['receipt'],selected[i][b]['receipt'];changed+=x['order']!=y['order']
            if val(x) is not None and val(y) is not None:ds.append(val(x)-val(y))
        pairs[a+'_vs_'+b]={'compared':len(ds),'changed_order':changed,'wins':sum(x>1e-12 for x in ds),'harms':sum(x< -1e-12 for x in ds),'ties':sum(abs(x)<=1e-12 for x in ds),'unresolved':len(ids)-len(ds),'paired_delta':math.fsum(ds)/len(ds) if ds else None}
    result={'attempted':len(ids),'common':len(common),'means':means,'pairs':pairs}
    if reference is not None:
        best=[max(val(r['receipt']) for r in reference[i].values()) for i in common]
        result['oracle_mean']=math.fsum(best)/len(best) if best else None
        result['weight_optimal']=sum(abs(v-val(selected[i]['weight']['receipt']))<=1e-12 for i,v in zip(common,best))
    return result
def main():
    pa=argparse.ArgumentParser();pa.add_argument('--studies',type=pathlib.Path,required=True);pa.add_argument('--weights',type=pathlib.Path,required=True);pa.add_argument('--out',type=pathlib.Path,required=True);pa.add_argument('--rust-input',type=pathlib.Path);a=pa.parse_args()
    a.out.mkdir();s=a.studies.resolve();old=s/'16-goal-order-transfer';prev=s/'24-reused-observation-challenge';sys.path.insert(0,str(old));sys.path.insert(1,str(prev))
    import experiment as e
    import model as m
    session=module('previous_session',prev/'session24.py');integrity=module('previous_integrity',prev/'integrity.py');oracle=module('previous_marginal',prev/'marginal_order.py');prior=module('continual',s/'21-continual-replay'/'experiment.py')
    with a.weights.open('rb') as f:raw=f.read(32769)
    if len(raw)>32768:raise ValueError('weights too large')
    w=json.loads(raw);w=w.get('model',w)
    if digest(w)!=PIN:raise ValueError('wrong model digest')
    challenge,proof=panel25.build(s);ordinary=panel25.ordinary_control(s);all_cases=challenge+ordinary
    assert len({c['id'] for c in all_cases})==384
    manifest=[e.case_manifest(c) for c in all_cases];save(a.out/'manifest.json',manifest);save(a.out/'split-proof.json',proof)
    priors={c['id']:e.observed_prior(c) for c in all_cases};assert all(priors[c['id']]==c['old'] for c in all_cases)
    observations={i:{'prior':p,'observed':None} for i,p in priors.items()}
    def trial(c,mode,decide,policy=None):
        i=c['id'];captured=[]
        def checked(v):
            assert list(v['prior'])==priors[i];captured.append(v);return decide(v)
        r,b=session.run(e,integrity,c,priors[i],checked,mode=mode)
        assert len(captured)==1 and r['safety'] is True and r['probes']==b['planning_probes']+b['execution_probes']
        v=captured[0]
        if mode!='stale':
            obs=[list(x) for x in v['observed']]
            assert [x[0] for x in obs]==list(panel25.probe_indices(c))
            assert all(bit==(c['expected'][j]==c['initial'][j]) for j,bit in obs)
            if observations[i]['observed'] is None:observations[i]['observed']=obs
            else:assert observations[i]['observed']==obs
        else:assert not v['observed']
        prior.verified_utility(c,r['order'],r,e)
        events=b.pop('events');b['events_pin']=digest(events)
        x={'mode':mode,'receipt':r,'audit':b}
        if policy is not None:x['policy']=policy
        return x,v
    fit=[c for c in challenge if c['split'].endswith('_fit')];ev=[c for c in challenge if c['split'].endswith('_eval')]
    train=[];pair_rows=[]
    for c in fit:
        rows={};f=None
        for o in e.ORDERS:
            x,v=trial(c,'reuse',lambda _:o);train.append(x);rows[o]=x['receipt'];g=phi_rows(e,m,v,w)
            if f is None:f=g
            else:assert f==g
        pair_rows.extend(admit_pairs(c,rows,f))
    assert len({(p['id'],tuple(p['left']),tuple(p['right'])) for p in pair_rows})==len(pair_rows)>0
    save(a.out/'train-receipts.json',train);save(a.out/'pair-rows.json',pair_rows)
    def fit_rows(ab=False):
        return [rank.pair(ablate(r['left_features']) if ab else r['left_features'],ablate(r['right_features']) if ab else r['right_features'],r['left_score'],r['right_score'],r['left_utility'],r['right_utility']) for r in pair_rows]
    residual,scratch=rank.fit(fit_rows());residual13,_=rank.fit(fit_rows(True))
    models={'residual22':residual,'scratch22':scratch,'residual13':residual13}
    assert digest(w)==PIN and all(x==0 for x in residual13['coefficients'][13:])
    training={'pairs':len(pair_rows),'fit_cases_with_pairs':len({r['id'] for r in pair_rows}),'steps_each':residual['steps'],'model_sha256':{k:digest(v) for k,v in models.items()},'prior_sha256':PIN,'pairs_sha256':digest(pair_rows),'fit_seed':rank.SEED,'epochs':rank.EPOCHS,'lr':rank.LR,'l2':rank.L2}
    save(a.out/'training.json',training)
    me=pathlib.Path(__file__).resolve().parent
    freeze={'manifest_sha256':digest(manifest),'training_sha256':digest(training),'methods':POLICIES,'implementation_sha256':{n:hashlib.sha256((me/n).read_bytes()).hexdigest() for n in ('experiment.py','residual_ranker.py','panel25.py')},'pinned_previous_source_sha256':{n:hashlib.sha256((prev/n).read_bytes()).hexdigest() for n in ('session24.py','integrity.py','marginal_order.py')}}
    save(a.out/'freeze.json',freeze);freeze_sha=digest(freeze)
    full=[];chosen=[];ordinary_rows=[];by={};ref={};ordinary_by={};rust=[]
    for c in ev:
        i=c['id'];by[i]={};feature_rows=None
        for k,mode in POLICIES.items():
            x,v=trial(c,mode,lambda v,k=k:pick(e,m,oracle,v,k,w,models),k);chosen.append(x);by[i][k]=x
            if mode=='reuse':
                g=phi_rows(e,m,v,w)
                if feature_rows is None:feature_rows=g
                else:assert g==feature_rows
        # Freeze complete matching live input rows for local Rust/Python parity.
        rust.append({'id':i,'graph':c['graph'],'weights':c['weights'],'cap':c['cap'],'prior':priors[i],'observed':observations[i]['observed'],
                     'reference':[{'order':list(o),'features':f,'base':b,'residual':rank.score(residual,f,b),'scratch':rank.score(scratch,f,b)} for o,(f,b) in feature_rows.items()]})
        ref[i]={}
        for o in e.ORDERS:
            x,_=trial(c,'reuse',lambda _:o);full.append(x);ref[i][o]=x
        for k,x in by[i].items():
            q=ref[i][tuple(x['receipt']['order'])]
            if x['mode']=='reuse':assert q['receipt']==x['receipt'] and q['audit']==x['audit']
            else:
                r,b=x['receipt'],q['receipt']
                assert all(r[key]==b[key] for key in r if key not in ('probes','utility'))
                if val(r) is not None:assert r==b
    for c in ordinary:
        i=c['id'];ordinary_by[i]={}
        for k,mode in POLICIES.items():
            x,_=trial(c,mode,lambda v,k=k:pick(e,m,oracle,v,k,w,models),k);ordinary_rows.append(x);ordinary_by[i][k]=x
    if a.rust_input:
        # Explicit local-only private weight file, never under output directory.
        if a.rust_input.resolve().is_relative_to(a.out.resolve()):raise ValueError('weights must remain outside evidence')
        with a.rust_input.open('xb') as f:f.write(canonical({'base':w,'residual':residual['coefficients'],'scratch':scratch['coefficients'],'cases':rust})+b'\n')
    assert digest(json.loads((a.out/'freeze.json').read_bytes()))==freeze_sha and digest(training)==freeze['training_sha256'] and digest(w)==PIN
    save(a.out/'eval-receipts.json',full);save(a.out/'selected-receipts.json',chosen);save(a.out/'ordinary-receipts.json',ordinary_rows);save(a.out/'observations.json',observations)
    summary={}
    for eng in ('file','sqlite'):
        ids=[c['id'] for c in ev if c['engine']==eng];oldids=[c['id'] for c in ordinary if c['engine']==eng]
        summary[eng]={'challenge':summarize(ids,{i:by[i] for i in ids},{i:ref[i] for i in ids}),'retention':summarize(oldids,{i:ordinary_by[i] for i in oldids})}
    all_rows=train+full+chosen+ordinary_rows
    report={'base':'d3d55df1daa354382b0588237f1b29afb360080b','qualification':'REVIEW_ONLY','split_proof':proof,'freeze_sha256':freeze_sha,'training':training,'counts':{'new_cases':len(challenge),'retention_reused_cases':len(ordinary),'train_trials':len(train),'all_order_trials':len(full),'live_selected_trials':len(chosen),'retention_trials':len(ordinary_rows),'prior_bits':8*len(all_cases),'planning_probes':sum(x['audit']['planning_probes'] for x in all_rows),'execution_probes':sum(x['audit']['execution_probes'] for x in all_rows)},'all_safety':all(x['receipt']['safety'] is True for x in all_rows),'summary':summary}
    save(a.out/'report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':main()
