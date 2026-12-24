"""Independent exact receipt/pair admission and residual rank comparison, offline only."""
import argparse,hashlib,itertools,json,math,random,sys
from pathlib import Path
from collections import Counter
try:
    from independent_session import ORDERS,canon,pin,require,verify,simulate,parse
except ModuleNotFoundError:
    sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'24-reused-observation-challenge'/'independent-review'))
    from independent_session import ORDERS,canon,pin,require,verify,simulate,parse
ARMS={'weight':'stale','frozen':'reuse','estimated':'reuse','marginal':'reuse','residual22':'reuse','scratch22':'reuse','residual13':'reuse'}
PRIOR='575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac'

def check_obs(c,o):
    _,a=simulate(c,ORDERS[0],'reuse')
    require(canon(o)==canon(dict(prior=a['prior'],observed=[[j,b] for j,_,_,b in a['pre_witness']])),'probed observation differs')

def vec(c,order,view):
    reach,_=parse(c);g=[reach[j] for j in order];old=view['prior'];fresh=old.copy();obs=dict(view['observed'])
    for i,b in obs.items():fresh[i]=b
    w=c['weights'];tot=sum(w)
    return [c['cap']/8]+[w[i-5]/tot for i in order]+[len(s)/8 for s in g]+[sum(not fresh[i] for i in s)/8 for s in g]+[len(g[a]&g[b])/8 for a,b in [(0,1),(0,2),(1,2)]]+[sum(i in obs for i in s)/8 for s in g]+[sum(i in obs and not obs[i] for i in s)/8 for s in g]+[sum(i in obs and old[i]!=obs[i] for i in s)/8 for s in g]

def frozen_score(w,v):
    require(pin(w)==PRIOR,'frozen source digest')
    hs=[math.tanh(math.fsum(a*b for a,b in zip(row,v[:13]))+z) for row,z in zip(w['input_weights'],w['hidden_bias'])]
    return math.fsum(a*b for a,b in zip(w['output_weights'],hs))+w['output_bias']

def check_ledger(cases,rows,expected,selected=False):
    out={};status=Counter();probe=Counter()
    for x in rows:
        m=x['mode'];r=x['receipt'];i=r['id'];o=tuple(r['order']);key=(i,x['policy']) if selected else (i,o)
        require(key in expected and key not in out,'unknown/duplicate trial')
        require(m==(ARMS[x['policy']] if selected else 'reuse'),'wrong execution mode')
        a=verify(cases[i],m,r);b=x['audit']
        require(b['planning_probes']==a['planning_probes'] and b['execution_probes']==a['execution_probes'],'logical read count')
        require(b['hits']==a['used_preobserved'] or type(b['hits']) is int and b['hits']==len(a['used_preobserved']),'cache hits')
        require(b['events_pin']==a['events_pin'] and b['post_pin']==a['post_pin'],'event/post-state pin')
        if 'pre_witness' in b:require(canon(b['pre_witness'])==canon(a['pre_witness']),'observation witness')
        out[key]=x;status[r['status']]+=1;probe['planning']+=a['planning_probes'];probe['execution']+=a['execution_probes']
    require(set(out)==expected,'missing trial')
    return out,dict(status),dict(probe)

def require_near(a,b,err):
    require(type(a) in (float,int) and math.isfinite(a) and math.isclose(a,b,rel_tol=0,abs_tol=1e-14),err)

def pair_check(cases,fit,led,obs,rows,w):
    required=[]
    for i in fit:
        for left,right in itertools.combinations(ORDERS,2):
            l,r=(led[i,o]['receipt'] for o in (left,right))
            if l['status']!='Verified' or r['status']!='Verified':continue
            required.append((i,left,right))
    got=[]
    for row in rows:
        i=row['id'];l=tuple(row['left']);r=tuple(row['right'])
        require(i in fit,'pair leakage outside held-in fit cases')
        key=(i,l,r);got.append(key)
        require(key in required,'unwitnessed/invalid pair')
        a,b=vec(cases[i],l,obs[str(i)]),vec(cases[i],r,obs[str(i)])
        for f,truth in [('left_features',a),('right_features',b)]:
            require(len(row[f])==22 and all(type(n) in (float,int) and 0<=n<=1 and n==m for n,m in zip(row[f],truth)),f'feature mismatch {key} {f}')
        for f,truth in [('left_score',frozen_score(w,a)),('right_score',frozen_score(w,b))]:require_near(row[f],truth,f'frozen score {key} {f}')
        require(type(row['left_utility']) in (int,float) and type(row['right_utility']) in (int,float) and row['left_utility']==led[i,l]['receipt']['utility'] and row['right_utility']==led[i,r]['receipt']['utility'],'mutable/misattributed pair label')
    require(got==required,'missing/duplicate/reordered pair training rows')
    return len(required)

def marginal(c,v,impute=False):
    reach,scope=parse(c);prior=v['prior'].copy();obs=dict(v['observed'])
    for i,x in obs.items():prior[i]=x
    unknown=sorted(scope-set(obs)) if not impute else []
    totals=Counter()
    for mask in itertools.product((0,1),repeat=len(unknown)):
        before={i for i in scope if prior[i]}
        for j,b in zip(unknown,mask):
            if b:before.symmetric_difference_update([j])
        prob=3**(len(unknown)-sum(mask));budget=c['cap'];w=c['weights'];n=len(scope)
        for o in ORDERS:
            now=before.copy();writes=0
            for g in o:
                need=reach[g]-now
                if len(need)<=budget-writes:
                    writes+=len(need);now.update(need)
            complete=sum(w[j-5] for j in (5,6,7) if reach[j]<=now)
            totals[o]+=prob*(complete*32*budget-writes*8*sum(w)-n*sum(w)*budget)
    return max(ORDERS,key=totals.__getitem__)

def select(c,v,w,models=None):
    result={'weight':tuple(sorted([5,6,7],key=lambda j:(-c['weights'][j-5],j))),
            'frozen':max(ORDERS,key=lambda o:frozen_score(w,vec(c,o,v))),
            'estimated':marginal(c,v,True),'marginal':marginal(c,v)}
    if models is not None:
        for k,th in models.items():
            scores={}
            for o in ORDERS:
                f=vec(c,o,v);scores[o]=(0 if k=='scratch22' else frozen_score(w,f))+math.fsum(a*b for a,b in zip(th,f))
            result[k]=max(ORDERS,key=scores.__getitem__)
    return result

def measure(ids,selected,reference=None):
    arms=sorted({p for (i,p) in selected if i==ids[0]})
    common=[]
    for i in ids:
        if all(selected[i,p]['receipt']['status']=='Verified' for p in arms) and (reference is None or all(reference[i,o]['receipt']['status']=='Verified' for o in ORDERS)):common.append(i)
    means={};pairs={}
    for p in arms:
        xs=[selected[i,p] for i in ids];rs=[x['receipt'] for x in xs]
        vals=[selected[i,p]['receipt']['utility'] for i in common]
        means[p]={'common_mean':math.fsum(vals)/len(vals) if vals else None,'statuses':dict(Counter(r['status'] for r in rs)),
                  'total_probes':sum(r['probes'] for r in rs),'planning_probes':sum(x['audit']['planning_probes'] for x in xs),'execution_probes':sum(x['audit']['execution_probes'] for x in xs)}
        for q in arms:
            if p==q:continue
            ab=[(selected[i,p]['receipt'],selected[i,q]['receipt']) for i in ids]
            ds=[a['utility']-b['utility'] for a,b in ab if a['status']=='Verified' and b['status']=='Verified']
            # Unresolved difference conservative support [-1.5, 1.5] from verified utility [-.5,1].
            un=len(ids)-len(ds);pairs[p+'_vs_'+q]={'compared':len(ds),'changed_order':sum(a['order']!=b['order'] for a,b in ab),'wins':sum(d>1e-12 for d in ds),'harms':sum(d< -1e-12 for d in ds),'ties':sum(abs(d)<=1e-12 for d in ds),'unresolved':un,'paired_delta':math.fsum(ds)/len(ds) if ds else None,'all_attempted_delta_bound':[(math.fsum(ds)-1.5*un)/len(ids),(math.fsum(ds)+1.5*un)/len(ids)]}
    out={'attempted':len(ids),'common':len(common),'means':means,'pairs':pairs}
    if reference is not None:
        highs=[max(reference[i,o]['receipt']['utility'] for o in ORDERS) for i in common]
        out['oracle_mean']=math.fsum(highs)/len(highs) if highs else None
        out['order_sensitive']=sum(abs(max(reference[i,o]['receipt']['utility'] for o in ORDERS)-min(reference[i,o]['receipt']['utility'] for o in ORDERS))>1e-12 for i in common)
        for p in arms:out[p+'_optimal']=sum(abs(hi-selected[i,p]['receipt']['utility'])<=1e-12 for i,hi in zip(common,highs))
    return out

def check_report_subset(actual,expected,path='report'):
    """Every declared field supported by independent measurement; no silently ignored pair keys."""
    if isinstance(expected,dict):
        require(isinstance(actual,dict),path+' shape')
        for k,x in expected.items():
            require(k in actual,path+' unknown key '+k);check_report_subset(actual[k],x,path+'.'+k)
    elif isinstance(expected,float):require_near(actual,expected,path)
    else:require(actual==expected,path)

def fit_pairs(rows):
    """Independent direct row differencing + three matched fixed-order SGD arms."""
    arms={}
    for key in ('residual22','scratch22','residual13'):
        samples=[]
        for p in rows:
            dx=[a-b for a,b in zip(p['left_features'],p['right_features'])]
            if key=='residual13':dx[13:]=[0.0]*9
            b=0 if key=='scratch22' else p['left_score']-p['right_score']
            samples.append((dx,b,p['left_utility']-p['right_utility']))
        theta=[0.0]*22;rng=random.Random(25024)
        for epoch in range(20):
            indices=list(range(len(samples)));rng.shuffle(indices)
            for i in indices:
                x,b,y=samples[i];g=2*(b+math.fsum(t*f for t,f in zip(theta,x))-y)
                for j in range(22):theta[j]-=.02*(g*x[j]+2*.001*theta[j])
        arms[key]={'schema':'goal-order-pairwise-linear-22-v1','mode':'scratch' if key=='scratch22' else 'residual','coefficients':theta,'steps':20*len(rows)}
    return arms

def audit(run,expected_freeze,weights,source=None,previous=None):
    rd=lambda f:json.loads((run/f).read_bytes())
    manifest=rd('manifest.json');cases={c['id']:c for c in manifest}
    require(len(manifest)==len(cases)==384,'manifest size')
    fit=[i for i in cases if i>=60000 and cases[i]['split'].endswith('_fit')];ev=[i for i in cases if i>=60000 and cases[i]['split'].endswith('_eval')];ret=[i for i in cases if i<60000 and cases[i]['split'].endswith('_eval')]
    require(len(fit)==len(ev)==len(ret)==128 and len(set(fit+ev+ret))==len(cases),'partition')
    for name,p in [('fit',fit),('eval',ev),('retention',ret)]:require(Counter(cases[i]['engine'] for i in p)=={'file':64,'sqlite':64},name+' balance')
    require(pin(weights)==PRIOR,'prior artifact identity')
    freeze,training,report,pairs,obs=(rd(f) for f in ('freeze.json','training.json','report.json','pair-rows.json','observations.json'))
    require(pin(freeze)==expected_freeze==report['freeze_sha256'],'freeze mismatch')
    for directory,key in [(source,'implementation_sha256'),(previous,'pinned_previous_source_sha256')]:
        if directory is not None:
            for path,h in freeze[key].items():
                require(path==Path(path).name and hashlib.sha256((directory/path).read_bytes()).hexdigest()==h,'implementation source pin '+path)
    require(pin(manifest)==freeze['manifest_sha256'] and pin(training)==freeze['training_sha256'] and freeze['methods']==ARMS,'manifest/training/method pin')
    require(pin(pairs)==training['pairs_sha256'] and training['prior_sha256']==PRIOR and report['training']==training,'pair/prior/report pin')
    require(set(obs)==set(map(str,cases)),'missing observations')
    for i,c in cases.items():check_obs(c,obs[str(i)])
    train,ts,tp=check_ledger(cases,rd('train-receipts.json'),{(i,o) for i in fit for o in ORDERS})
    n=pair_check(cases,fit,train,obs,pairs,weights)
    models=fit_pairs(pairs);hashes={k:pin(v) for k,v in models.items()}
    require(hashes==training['model_sha256'],'independent coefficient model SHA mismatch')
    require(training['pairs']==n and training['fit_cases_with_pairs']==len({r['id'] for r in pairs}) and training['steps_each']==20*n and training['fit_seed']==25024 and training['epochs']==20 and training['lr']==.02 and training['l2']==.001,'training accounting')
    require(all(x==0 for x in models['residual13']['coefficients'][13:]),'ablation')
    ref,es,ep=check_ledger(cases,rd('eval-receipts.json'),{(i,o) for i in ev for o in ORDERS})
    seen,ls,lp=check_ledger(cases,rd('selected-receipts.json'),{(i,a) for i in ev for a in ARMS},True)
    kept,rs,rp=check_ledger(cases,rd('ordinary-receipts.json'),{(i,a) for i in ret for a in ARMS},True)
    for i in ev+ret:
        live=seen if i in ev else kept
        choices=select(cases[i],obs[str(i)],weights,{k:v['coefficients'] for k,v in models.items()})
        for a,o in choices.items():
            r=live[i,a]['receipt'];require(tuple(r['order'])==o,f'live decision mismatch {i} {a}: {o} / {r["order"]}')
            if i in ev:
                z=ref[i,o]['receipt']
                if a!='weight':require(canon(live[i,a]['receipt'])==canon(z) and canon(live[i,a]['audit'])==canon(ref[i,o]['audit']),'reference reproduction mismatch')
                else:
                    require({k:v for k,v in r.items() if k not in ('utility','probes')}=={k:v for k,v in z.items() if k not in ('utility','probes')},'stale effect mismatch')
                    if r['status']=='Verified':require(r==z,'verified stale effect/probe mismatch')
    summary={}
    for eng in ('file','sqlite'):
        summary[eng]={}
        for label,seq,ld,refs in [('challenge',ev,seen,ref),('retention',ret,kept,None)]:
            vals=measure([i for i in seq if cases[i]['engine']==eng],ld,refs)
            check_report_subset(vals,report['summary'][eng][label]);summary[eng][label]=vals
    count={'new_cases':len(fit+ev),'retention_reused_cases':len(ret),'train_trials':len(train),'all_order_trials':len(ref),'live_selected_trials':len(seen),'retention_trials':len(kept),'prior_bits':8*len(cases),'planning_probes':sum(p.get('planning',0) for p in (tp,ep,lp,rp)),'execution_probes':sum(p.get('execution',0) for p in (tp,ep,lp,rp))}
    require(report['counts']==count and report['all_safety'] is True and report['qualification']=='REVIEW_ONLY','report accounting or unsupported qualification')
    return {'pre_report_freeze':expected_freeze,'fit_models':hashes,'pairs':n,'counts':count,'status':{'fit':ts,'full_eval':es,'live':ls,'retention':rs},'summary':summary}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('--expected-freeze',required=True);p.add_argument('--weights',type=Path,required=True);p.add_argument('--source',type=Path);p.add_argument('--previous',type=Path)
    a=p.parse_args();w=json.loads(a.weights.read_bytes());w=w.get('model',w)
    print(json.dumps(audit(a.run,a.expected_freeze,w,a.source,a.previous),sort_keys=True,indent=2,allow_nan=False))
