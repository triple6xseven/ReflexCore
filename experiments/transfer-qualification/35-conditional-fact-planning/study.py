"""Study35 phase coordinator. The sealed test execution may only follow a freeze."""
from __future__ import annotations
import itertools, json, hashlib, random, argparse, collections, math, sys, os
from pathlib import Path
D = Path(__file__).resolve().parent
PARTS = {'train':96,'adapt':40,'cal':32,'test':80}
DOMAINS=('file','sql')
BUDGETS=(4,7)
COST=.05
PRE=40
ADAPT=20
BASE=0x5D35202612240000
ARMS=('empirical','warm','scratch','native','blind_history','conditional_guard','no_read')

def encode(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()+b'\n'
def sha_bytes(x):return hashlib.sha256(x).hexdigest()
def save(path,v):
    p=D/path;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(encode(v));return sha_bytes(p.read_bytes())
def load(path):return json.loads((D/path).read_bytes())
def hashfile(path):return sha_bytes((D/path).read_bytes())

def cases():
    out=[]
    for di,domain in enumerate(DOMAINS):
        for si,(split,n) in enumerate(PARTS.items()):
            for i in range(n):
                seed=BASE+(di<<20)+(si<<16)+i
                rng=random.Random(seed ^ 0xA1943)
                routes=[]
                for r in range(2):
                    kinds=rng.sample(range(3),3 if split=='test' else 2)
                    routes.append({'hint':rng.randrange(3),'facts':[{'kind':k,'hint':rng.randrange(3),'cost':1+rng.randrange(2)} for k in kinds]})
                out.append({'id':f'{domain}-{split}-{i:03d}','seed':seed,'domain':domain,'split':split,'routes':routes})
    assert len({c['seed'] for c in out})==len(out)==496
    return out

def adapter(c):
    if c['domain']=='file':from file_adapter import open_case
    else:from sql_adapter import open_case
    return open_case(c)

def training_acquire(cs):
    samples=[]; traces=[]
    for c in cs:
        if c['split'] not in ('train','adapt'):continue
        for r,route in enumerate(c['routes']):
            for order in itertools.permutations(range(len(route['facts']))):
                steps=[];prior=[]
                with adapter(c) as a:
                    for f in order:
                        y=a.query(r,f);assert y in ('T','F','U')
                        samples.append({'case':c,'route':r,'fact':f,'prior':list(prior),'outcome':y})
                        steps.append({'route':r,'fact':f,'outcome':y})
                        if y!='T':break
                        prior.append(f)
                traces.append({'case_id':c['id'],'route':r,'order':list(order),'steps':steps})
    return samples,traces

def plan_for(c,budget,arm,models):
    import model,planner
    if arm=='no_read':return []
    m=models[c['domain']][arm]
    pred=(lambda r,f,p:model.empirical_predict(m,c,r,f,p)) if arm=='empirical' else (lambda r,f,p:model.predict(m,c,r,f,() if arm=='blind_history' else p))
    a,o,b,q=planner.plan(c,budget,pred,COST)
    return [[r,list(order)] for r,order in ((a,o),(b,q)) if r is not None]

def execution(c,budget,arm,proposal):
    steps=[];verdicts=[];spent=0;terminal='F'
    assert len(proposal)<=2 and len({r for r,o in proposal})==len(proposal)
    with adapter(c) as a:
        for r,order in proposal:
            fs=c['routes'][r]['facts'];assert set(order)==set(range(len(fs))) and len(order)==len(fs)
            if sum(fs[f]['cost'] for f in order)>budget-spent:break
            completed=True
            for f in order:
                spent+=fs[f]['cost'];assert spent<=budget
                y=a.query(r,f);assert y in ('T','F','U');steps.append({'route':r,'fact':f,'outcome':y})
                if y!='T':completed=False;break
            if completed:
                y=a.verify(r);assert y in ('T','F','U');verdicts.append({'route':r,'outcome':y});terminal=y;break
    if terminal!='T' and any(x['outcome']=='U' for x in steps+verdicts):terminal='U'
    return {'case_id':c['id'],'budget':budget,'arm':arm,'plan':proposal,'steps':steps,'verdicts':verdicts,'terminal':terminal,'spent':spent}

def contrasts(rows,base,cand):
    by={(r['case_id'],r['budget'],r['arm']):r for r in rows}
    groups=collections.defaultdict(list);counts=collections.Counter(); observed=0;lower=0;upper=0
    for k,b,a in list(by):
        if a!=base:continue
        x,y=by[k,b,base],by[k,b,cand]
        xt,yt=x['terminal'],y['terminal'];dc=COST*(y['spent']-x['spent']);d=int(yt=='T')-int(xt=='T')-dc
        lo=d-int(xt=='U');hi=d+int(yt=='U')
        lower+=lo;upper+=hi;observed+=d;groups[k].append(d)
        counts['rows']+=1;counts['wins']+=yt=='T' and xt!='T';counts['losses']+=xt=='T' and yt!='T'
        counts['ties']+=yt==xt;counts['unknown_pairs']+='U' in (xt,yt)
    n=counts['rows'];vs=[sum(v)/len(v) for v in groups.values()];rng=random.Random(350024)
    boots=sorted(sum(rng.choice(vs) for _ in vs)/len(vs) for j in range(2000)) if vs else [0]*2000
    return dict(counts)|{'observed_delta':observed/n,'lower':lower/n,'upper':upper/n,'case_bootstrap':[boots[50],boots[1949]]}

def summarize(rows):
    result={}
    for domain in DOMAINS:
        xs=[r for r in rows if r['case_id'].startswith(domain+'-')]
        result[domain]={'panels':{},'contrast':{a:contrasts(xs,'empirical',a) for a in ARMS if a!='empirical'},'conditional_vs_blind':contrasts(xs,'blind_history','warm')}
        for b in BUDGETS:
            result[domain]['panels'][str(b)]={}
            for a in ARMS:
                ys=[r for r in xs if r['budget']==b and r['arm']==a]
                result[domain]['panels'][str(b)][a]={'n':len(ys),'T':sum(r['terminal']=='T' for r in ys),'F':sum(r['terminal']=='F' for r in ys),'U':sum(r['terminal']=='U' for r in ys),'spent':sum(r['spent'] for r in ys)}
    return result

def fit_and_calibrate(cs,samples):
    import model
    models={};exposure=[]
    for target in DOMAINS:
        source=next(d for d in DOMAINS if d!=target)
        get=lambda d,s:[x for x in samples if x['case']['domain']==d and x['case']['split']==s]
        src,tgt,adapt=get(source,'train'),get(target,'train'),get(target,'adapt')
        model_w=model.fit(src,epochs=PRE); model_n=model.fit(tgt,epochs=PRE)
        # Ablation masks previous witnessed facts, not their labels; same acquired rows.
        hide=lambda xs:[dict(x,prior=[]) for x in xs]
        blind_init=model.fit(hide(src),epochs=PRE)
        models[target]={'warm':model.fit(adapt,initial=model_w,epochs=ADAPT),'native':model.fit(adapt,initial=model_n,epochs=ADAPT),'scratch':model.fit(adapt,epochs=ADAPT),'blind_history':model.fit(hide(adapt),initial=blind_init,epochs=ADAPT),'empirical':model.empirical_fit(tgt+adapt)}
        adapt_refs=[i for i,x in enumerate(samples) if x['case']['domain']==target and x['case']['split']=='adapt']
        for a,s in [('warm',len(src)*PRE),('native',len(tgt)*PRE),('scratch',0),('blind_history',len(src)*PRE)]:
            meta=models[target][a]['training']; assert meta['sample_presentations']==len(adapt)*ADAPT and meta['gradient_updates']==ADAPT
            exposure.append({'domain':target,'candidate':a,'target_presentations':len(adapt)*ADAPT,'pretrain_presentations':s,'presentations':adapt_refs*ADAPT,'gradient_updates':ADAPT})
    cal=[]
    for c in cs:
        if c['split']!='cal':continue
        for b in BUDGETS:
            for a in ARMS:
                if a=='conditional_guard':continue
                cal.append(execution(c,b,a,plan_for(c,b,a,models)))
    guards={}
    for d in DOMAINS:
        x=contrasts([r for r in cal if r['case_id'].startswith(d+'-')],'empirical','warm')
        guards[d]={'admit_warm':x['lower']>0 and x['losses']==0,'calibration':x}
    return models,exposure,cal,guards

def frozen_choices(cs,models,guards):
    out=[]
    for c in cs:
        if c['split']!='test':continue
        for b in BUDGETS:
            for a in ARMS:
                selected=('warm' if guards[c['domain']]['admit_warm'] else 'empirical') if a=='conditional_guard' else a
                out.append({'case_id':c['id'],'budget':b,'arm':a,'plan':plan_for(c,b,selected,models)})
    return out

def stage():
    if (D/'freeze.json').exists():raise RuntimeError('freeze already exists; no refit')
    cs=cases();save('cases.json',cs)
    s,t=training_acquire(cs);save('acquisition.json',{'samples':s,'acquisition':t})
    m,e,c,g=fit_and_calibrate(cs,s);save('models.json',m);save('fit-exposure.json',e);save('calibration.json',{'evaluation':c,'guards':g})
    save('choices.json',frozen_choices(cs,m,g))
    paths=['PROTOCOL.md','study.py','file_adapter.py','sql_adapter.py','model.py','planner.py','cases.json','acquisition.json','models.json','fit-exposure.json','calibration.json','choices.json']
    freeze={p:hashfile(p) for p in paths};print('FROZEN',save('freeze.json',freeze),'acquisition rows',len(s),'traces',len(t),'guards',g,flush=True)

def evaluate():
    if (D/'evaluation.json').exists():raise RuntimeError('evaluation exists; no new fit/selection')
    freeze=load('freeze.json');assert all(hashfile(p)==h for p,h in freeze.items())
    cs={c['id']:c for c in load('cases.json')};rows=[]
    frozen=load('choices.json');assert len(frozen)==2*80*len(BUDGETS)*len(ARMS)
    for i,rec in enumerate(frozen):
        c=cs[rec['case_id']];assert c['split']=='test';rows.append(execution(c,rec['budget'],rec['arm'],rec['plan']))
        if i%240==0:print('evaluation',i,flush=True)
    save('evaluation.json',rows);r=summarize(rows);save('summary.json',r)
    print(json.dumps(r,indent=2),flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('stage',choices=['manifest','freeze','evaluate','audit-input']);args=p.parse_args()
    if args.stage=='manifest':print(save('cases.json',cases()))
    elif args.stage=='freeze':stage()
    elif args.stage=='evaluate':evaluate()
    else:
        a=load('acquisition.json');print(save('audit-input.json',{'cases':load('cases.json'),'acquisition':a['acquisition'],'samples':a['samples'],'evaluation':load('evaluation.json'),'fit_exposure':load('fit-exposure.json')}))
