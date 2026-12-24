"""Study36 phase coordinator. The sealed test execution may only follow a freeze."""
from __future__ import annotations
import itertools, json, hashlib, random, argparse, collections, math, sys, os
from pathlib import Path
D = Path(__file__).resolve().parent
PARTS = {'train':128,'adapt':64,'cal':48,'test':96}
DOMAINS=('file','sql')
BUDGETS=(4,7)
COST=.05
PRE=40
ADAPT=20
BASE=0x5D36202612240000
ARMS=('all_t','constant','empirical','warm','scratch','native','blind','guard','no_read')
PROB_ARMS=('constant','empirical','warm','scratch','native','blind')

def encode(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()+b'\n'
def sha_bytes(x):return hashlib.sha256(x).hexdigest()
def save(path,v):
    p=D/path;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(encode(v));return sha_bytes(p.read_bytes())
def load(path):return json.loads((D/path).read_bytes())
def hashfile(path):return sha_bytes((D/path).read_bytes())

def adapter(c):
    if c['domain']=='file':from file_adapter import open_case
    else:from sql_adapter import open_case
    return open_case(c)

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

def cases():
    out=[]; seen={d:set() for d in DOMAINS}
    for di,d in enumerate(DOMAINS):
        for si,(split,n) in enumerate(PARTS.items()):
            for i in range(n):
                seed=BASE+(di<<20)+(si<<16)+i
                rng=random.Random(seed ^ 0xA19436)
                while True:
                    routes=[]
                    for r in range(2):
                        kinds=rng.sample(range(3),3 if split=='test' else 2)
                        routes.append({'hint':rng.randrange(3),'coherence':rng.randrange(3),'facts':[{'kind':k,'hint':rng.randrange(3),'cost':1+rng.randrange(2)} for k in kinds]})
                    sig=tuple(sorted((r['hint'],r['coherence'],tuple(sorted((f['kind'],f['hint'],f['cost']) for f in r['facts']))) for r in routes))
                    if sig not in seen[d]: seen[d].add(sig);break
                out.append({'id':f'{d}-{split}-{i:03d}','seed':seed,'domain':d,'split':split,'routes':routes})
    assert len({c['seed'] for c in out})==len(out)==672
    return out

def acquire_route(c,r,order,terminal_allowed):
    steps=[];terminal=None
    with adapter(c) as a:
        for f in order:
            y=a.query(r,f);assert y in ('T','F','U');steps.append({'route':r,'fact':f,'outcome':y})
            if y!='T':break
        else:
            if terminal_allowed:
                terminal=a.verify(r);assert terminal in ('T','F','U')
    return {'case_id':c['id'],'route':r,'order':list(order),'steps':steps,'terminal':terminal}

def acquire(cs):
    traces=[]
    for c in cs:
        if c['split'] not in ('train','adapt'):continue
        for r,route in enumerate(c['routes']):
            natural=tuple(range(len(route['facts'])))
            for order in itertools.permutations(natural):
                traces.append(acquire_route(c,r,order,order==natural))
    return traces

def fit(cs,traces):
    import local_model as local,settlement_model as sm
    reg={c['id']:c for c in cs}; local_rows=[]; terminal_rows=[]
    for t in traces:
        c=reg[t['case_id']];prior=[]
        for s in t['steps']:
            local_rows.append({'case':c,'route':t['route'],'fact':s['fact'],'prior':list(prior),'outcome':s['outcome']})
            if s['outcome']=='T':prior.append(s['fact'])
        if t['terminal'] is not None:terminal_rows.append({'case':c,'route':t['route'],'outcome':t['terminal']})
    models={}; exposure=[]
    for target in DOMAINS:
        source=next(d for d in DOMAINS if d!=target)
        get=lambda d,s:[x for x in terminal_rows if x['case']['domain']==d and x['case']['split']==s]
        src,tgt,adapt=get(source,'train'),get(target,'train'),get(target,'adapt')
        wi=sm.fit(src,epochs=PRE); ni=sm.fit(tgt,epochs=PRE); bi=sm.fit(src,epochs=PRE,blind=True)
        ts=tgt+adapt; count=[sum(x['outcome']==v for x in ts) for v in ('T','F','U')]
        models[target]={'local':local.empirical_fit([x for x in local_rows if x['case']['domain']==target]),'constant':[(v+1)/(sum(count)+3) for v in count],
            'empirical':sm.empirical_fit(ts),'warm':sm.fit(adapt,epochs=ADAPT,initial=wi),'scratch':sm.fit(adapt,epochs=ADAPT),
            'native':sm.fit(adapt,epochs=ADAPT,initial=ni),'blind':sm.fit(adapt,epochs=ADAPT,initial=bi,blind=True)}
        for arm,pre in [('warm',src),('scratch',[]),('native',tgt),('blind',src)]:
            m=models[target][arm]; assert m['training']['sample_presentations']==len(adapt)*ADAPT
            exposure.append({'domain':target,'arm':arm,'pretrain_rows':[[x['case']['id'],x['route']] for x in pre],'adapt_rows':[[x['case']['id'],x['route']] for x in adapt],
                'pretrain_presentations':len(pre)*PRE,'target_presentations':len(adapt)*ADAPT,'target_updates':ADAPT})
    return models,exposure

def pp(c,r,arm,models):
    import settlement_model as sm
    m=models[c['domain']]
    if arm=='all_t':return (1.,0.,0.)
    if arm=='constant':return m[arm]
    if arm=='empirical':return sm.empirical_predict(m[arm],c,r)
    return sm.predict(m[arm],c,r)

def plan_for(c,budget,arm,models):
    import local_model as local,settlement_planner as planner
    if arm=='no_read':return []
    m=models[c['domain']]['local']
    pred=lambda r,f,p:local.empirical_predict(m,c,r,f,p)
    a,o,b,q=planner.plan(c,budget,pred,lambda r:pp(c,r,arm,models)[0],COST)
    return [[r,list(order)] for r,order in ((a,o),(b,q)) if r is not None]

def summarize(rows, census, predictions):
    result={}; pr={(x['case_id'],x['route']):x['probabilities'] for x in predictions}
    for domain in DOMAINS:
        xs=[r for r in rows if r['case_id'].startswith(domain+'-')]
        cs=[r for r in census if r['case_id'].startswith(domain+'-') and r['terminal'] is not None]
        result[domain]={'panels':{},'contrast':{a:contrasts(xs,'empirical',a) for a in ARMS if a!='empirical'},'census_count':len(cs),'census_outcomes':dict(collections.Counter(r['terminal'] for r in cs)),
            'brier':{a:sum(sum((v-int(r['terminal']==label))**2 for v,label in zip(pr[r['case_id'],r['route']][a],('T','F','U'))) for r in cs)/len(cs) for a in PROB_ARMS}}
        for b in BUDGETS:
            result[domain]['panels'][str(b)]={}
            for a in ARMS:
                ys=[r for r in xs if r['budget']==b and r['arm']==a]
                result[domain]['panels'][str(b)][a]={'n':len(ys),'T':sum(r['terminal']=='T' for r in ys),'F':sum(r['terminal']=='F' for r in ys),'U':sum(r['terminal']=='U' for r in ys),'spent':sum(r['spent'] for r in ys)}
    return result

def freeze():
    if any((D/p).exists() for p in ('freeze.json','evaluation.json','census.json','acquisition.json')):raise RuntimeError('refuse overwrite')
    files=['PROTOCOL.md','study.py','file_adapter.py','sql_adapter.py','local_model.py','settlement_model.py','settlement_planner.py','settlement_planner.rs']
    save('pre-acquisition.json',{p:hashfile(p) for p in files})
    cs=cases();save('cases.json',cs)
    tr=acquire(cs);save('acquisition.json',tr)
    models,ex=fit(cs,tr);save('models.json',models);save('fit-exposure.json',ex)
    cal=[]
    for c in cs:
        if c['split']!='cal':continue
        for b in BUDGETS:
            for a in ARMS:
                if a!='guard':cal.append(execution(c,b,a,plan_for(c,b,a,models)))
    guards={}
    for d in DOMAINS:
        x=contrasts([r for r in cal if r['case_id'].startswith(d+'-')],'empirical','warm');guards[d]={'admit_warm':x['lower']>0 and x['losses']==0,'calibration':x}
    save('calibration.json',cal);save('guards.json',guards)
    choices=[];predictions=[]
    for c in cs:
        if c['split']!='test':continue
        for r in range(2):predictions.append({'case_id':c['id'],'route':r,'probabilities':{a:list(pp(c,r,a,models)) for a in PROB_ARMS}})
        for b in BUDGETS:
            for a in ARMS:
                chosen=('warm' if guards[c['domain']]['admit_warm'] else 'empirical') if a=='guard' else a
                choices.append({'case_id':c['id'],'budget':b,'arm':a,'plan':plan_for(c,b,chosen,models)})
    save('choices.json',choices);save('census_predictions.json',predictions)
    files+=['pre-acquisition.json','cases.json','acquisition.json','models.json','fit-exposure.json','calibration.json','guards.json','choices.json','census_predictions.json']
    save('freeze.json',{'files':{p:hashfile(p) for p in files},'guard':guards})
    print(json.dumps({'freeze':hashfile('freeze.json'),'cases':len(cs),'acquisition':len(tr),'terminal':sum(r['terminal'] is not None for r in tr),'plans':len(choices),'census_plans':len(predictions),'guards':guards}))

def evaluate():
    if any((D/p).exists() for p in ('evaluation.json','census.json')):raise RuntimeError('refuse overwrite')
    for p,d in load('freeze.json')['files'].items():assert hashfile(p)==d,p
    cs=load('cases.json');reg={c['id']:c for c in cs}
    rows=[execution(reg[x['case_id']],x['budget'],x['arm'],x['plan']) for x in load('choices.json')]
    census=[acquire_route(reg[x['case_id']],x['route'],tuple(range(len(reg[x['case_id']]['routes'][x['route']]['facts']))),True) for x in load('census_predictions.json')]
    save('evaluation.json',rows);save('census.json',census);save('summary.json',summarize(rows,census,load('census_predictions.json')))
    print(json.dumps({'rows':len(rows),'census':len(census),'witnessed':sum(r['terminal'] is not None for r in census),'summary':load('summary.json')}))

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('stage',choices=['freeze','evaluate']);args=parser.parse_args();globals()[args.stage]()
