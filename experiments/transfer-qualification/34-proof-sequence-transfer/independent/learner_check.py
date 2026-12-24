"""Independent Study34 model recovery from weighted sufficient stats and frozen evaluation audit."""
import argparse,hashlib,itertools,json,math,random,collections
from pathlib import Path
from trace_check import paired_bounds

PLANS=('abcd','abdc','bacd','badc','cdab','cdba','dcab','dcba','none')
BUDGETS=(4,7)
NAMES=('young','old','reliable','unreliable','uncertain','certain','small','large','cheap','quality','urgency','quality_cost','urgency_cost','reliability_cost')
MARGINS=(0.,.025,.05,.1,.2,.4,None)
NEVER=('none','cheap',0);CHEAP=('cheap','cheap',0)
NBOOT=2000


def dot(a,b):return sum(x*y for x,y in zip(a,b))
def mean(v):return sum(v)/len(v)
def key(r):return r['id'],r['budget']
def load(p):return json.loads(p.read_bytes())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def bundle(p):return 'abcd'.index(p[0])//2
def charge(r,p):return [r['costs']['abcd'.index(i)] for i in p]
def paircost(r,i):return sum(r['costs'][2*i:2*i+2])
def allowed(r,i):return not r['settled'] and r['eligible'][i] and paircost(r,i)<=r['budget']
def feasible(r):return [p for p in PLANS if p=='none' or allowed(r,bundle(p))]
def basis(r,p):
    i=bundle(p);j=1-i
    f=r['features'][4*i:4*i+4];s=r['features'][4*j:4*j+4]
    a,b,c,d=charge(r,p);cap=r['budget']
    x=[1]+f+s+[a/3,b/3,c/3,d/3,cap/7,int(p[0] in 'ac'),int(p[2] in 'ac'),int(r['eligible'][j]),
                int(a+c+d<=cap),int(a+b+c+d<=cap),(a+b)/8,(c+d)/8,
                f[1]*(1-f[2]),s[1]*(1-s[2]),f[0]*f[2],int(min(a,b)+c+d<=cap)]
    assert len(x)==25
    return x


def gram(rows,shuffled):
    groups=collections.defaultdict(list)
    for r in sorted(rows,key=key):
        for p in feasible(r):
            if p=='none':continue
            v=r['results'][p]
            if v['verified']:groups[r['id']].append((basis(r,p),[int(v['completed']),v['cost']/8],r['budget']))
    allplans=[(x,y,b,1/len(v)) for i,v in sorted(groups.items()) for x,y,b in v]
    if shuffled:
        rng=random.Random(0x34B51)
        for budget in BUDGETS:
            ix=[i for i,(_,_,b,_) in enumerate(allplans) if b==budget];labels=[allplans[i][1] for i in ix];rng.shuffle(labels)
            for i,y in zip(ix,labels):
                x,_,b,w=allplans[i];allplans[i]=x,y,b,w
    # Sufficient statistics of weighted objective, an independently structured implementation.
    n=len(groups);x=[x for x,_,_,_ in allplans];rw=[w for *_,w in allplans]
    ys=[y for _,y,*_ in allplans]
    total_weights=sum(1/len(v)*len(v) for v in groups.values());assert abs(total_weights-n)<1e-12
    cols=list(zip(*x));weighted=[[v*w for v,w in zip(c,rw)] for c in cols];targets=list(zip(*ys))
    G=[[dot(a,b)/n+int(i==j and i!=0)*.005 for j,b in enumerate(cols)] for i,a in enumerate(weighted)]
    J=[[dot(a,b)/n for a in weighted] for b in targets]
    return (G,J),{'eligible_train_episodes':n,'eligible_plan_labels':len(allplans),'weight_sum':total_weights}


def update(stats,steps,initial=None):
    G,J=stats
    w=[row[:] for row in initial] if initial else [[0.]*25,[0.]*25]
    for _ in range(steps):
        w=[[v-.075*(dot(row,z)-J[head][i]) for i,(v,row) in enumerate(zip(z,G))] for head,z in enumerate(w)]
    return w


def weight(m):return [m['w0'],m['w1']]
def output(w,r,p):
    if p=='none':return [0.,0.]
    x=basis(r,p);a,b=[dot(v,x) for v in w]
    return [min(1,max(0,a)),min(r['budget']/8,max(0,b))]
def value(w,r,p):a,b=output(w,r,p);return a-b
def choose(w,r):return min(feasible(r),key=lambda p:(-value(w,r,p),output(w,r,p)[1],p))
def score(r,i,name):
    age,rel,unc,load=r['features'][4*i:4*i+4];cc=paircost(r,i)/6;qua=(rel+1-age+1-unc)/3;urg=(age+unc)/2
    # Parenthesization of quality_cost ties matters; match registered math.
    qua=(rel+(1-age)+(1-unc))/3
    return dict(zip(NAMES,[1-age,age,rel,1-rel,unc,1-unc,1-load,load,1-cc,qua,urg,(qua+1-cc)/2,(urg+1-cc)/2,(rel+1-cc)/2]))[name]
def order(r,i,mode):
    pair=['ab','cd'][i];a,b=charge(r,pair)
    return pair if mode=='forward' or mode=='cheap' and a<=b or mode=='expensive' and a>=b else pair[::-1]
def rule(r,config):
    name,o,t=config
    if name=='none':return 'none'
    ok=[i for i in (0,1) if allowed(r,i)]
    if not ok:return 'none'
    i=min(ok,key=lambda i:(-score(r,i,name),paircost(r,i),i))
    if score(r,i,name)<t:return 'none'
    return order(r,i,o)+order(r,1-i,o)


def bounds(r,p,q,lam=1):
    if p==q:return (0.,0.)
    a,b=[r['results'][x] for x in (p,q)]
    cost=((a['cost']-b['cost'])/8)*lam
    lo_a=0. if a['completed'] is None else float(a['completed'])
    hi_a=1. if a['completed'] is None else float(a['completed'])
    lo_b=0. if b['completed'] is None else float(b['completed'])
    hi_b=1. if b['completed'] is None else float(b['completed'])
    return lo_a-hi_b-cost,hi_a-lo_b-cost


def best_rule(rows):
    cands=[NEVER,CHEAP]+list(itertools.product(NAMES,('cheap','expensive','forward','reverse'),(0.,.25,.5,.75)))
    def eval_conf(c):
        ps=[rule(r,c) for r in rows]
        return (mean([bounds(r,p,'none')[0] for r,p in zip(rows,ps)]),
                -sum(r['results'][p]['cost'] for r,p in zip(rows,ps)),
                -sum(len(r['results'][p]['trace']) for r,p in zip(rows,ps)))
    return max(cands,key=eval_conf)


def conservative(w,r,gate):
    p,q=choose(w,r),rule(r,gate['rule'])
    return p if gate['margin'] is not None and value(w,r,p)-value(w,r,q)>gate['residual']+gate['margin'] else q


def verify_calibration(w,gate,rows):
    residual=[];ps=[choose(w,r) for r in rows];qs=[rule(r,gate['rule']) for r in rows]
    for r,p,q in zip(rows,ps,qs):
        if p!=q and r['results'][p]['verified'] and r['results'][q]['verified']:
            residual.append(value(w,r,p)-value(w,r,q)-bounds(r,p,q)[0])
    assert len(residual)==gate['eligible_pairs']
    v=max(0.,sorted(residual)[math.ceil(.9*len(residual))-1]) if residual else 0.
    assert abs(gate['residual']-v)<1e-12
    def merit(m):
        a=[conservative(w,r,{**gate,'margin':m}) for r in rows]
        return (mean([bounds(r,p,q)[0] for r,p,q in zip(rows,a,qs)]),-sum(p!=q for p,q in zip(a,qs)),math.inf if m is None else m)
    margin=max(MARGINS,key=merit) if residual else None
    assert margin==gate['margin'],(margin,gate['margin'])


def paired_boot(rows,pp,qq,lam=1):
    lo=[];hi=[]
    for r,p,q in zip(rows,pp,qq):
        a,b=bounds(r,p,q,lam);lo.append(a);hi.append(b)
    rng=random.Random(340099+len(rows));n=len(rows)
    ix=[[rng.randrange(n) for _ in rows] for _ in range(NBOOT)]
    return [mean(lo),mean(hi)],[sorted(mean([v[i] for i in s]) for s in ix)[math.ceil(q*NBOOT)-1] for v,q in ((lo,.025),(hi,.975))]


def run(f,sql,proof):
    source={'file':f,'sql':sql};F=load(proof/'freeze.json');assert all(sha(proof/(n+'.json'))==h for n,h in F.items())
    dev,blind,sealed,inputs,mods,decs,rep=[load(proof/(n+'.json')) for n in ('dev','blind','sealed','inputs','models','decisions','report')]
    out={};normal={};shuffled={};exposure={}
    for d,p in source.items():
        assert sha(p)==inputs[d];rows=[json.loads(l) for l in p.read_text().splitlines()]
        vd=[r for r in sorted(rows,key=key) if r['split']!='eval'];ev=[r for r in sorted(rows,key=key) if r['split']=='eval']
        assert vd==dev[d]
        assert [{k:v for k,v in r.items() if k!='results'} for r in ev]==blind[d]
        assert [{k:r[k] for k in ('id','budget','results')} for r in ev]==sealed[d]
        t=[r for r in vd if r['split']=='train'];normal[d],exposure[d]=gram(t,False);shuffled[d],_=gram(t,True)
        out[d]={'episodes':len({r['id'] for r in rows}),'evaluation_episodes':len({r['id'] for r in ev}),'exposure':exposure[d]}
    for d,other in [('file','sql'),('sql','file')]:
        models=mods[d]
        calculated={'native':update(normal[d],48),'scratch':update(normal[d],16),'warm':update(normal[d],16,update(normal[other],48)),
                    'shuffled':update(normal[d],16,update(shuffled[other],48))}
        maxerr=0
        for k,w in calculated.items():
            for a,b in zip(w,weight(models[k])):
                for x,y in zip(a,b):
                    err=abs(x-y);maxerr=max(maxerr,err);assert err<1e-12
        out[d]['weight_entries']=200;out[d]['max_weight_error']=maxerr
        by={key(r):r for r in decs[d]};labels={key(r):r['results'] for r in sealed[d]}
        for v in blind[d]:
            r={**v,'results':labels[key(v)]};dec=by[key(v)];b=str(r['budget'])
            choices={'never':'none','cheapest':rule(r,CHEAP),'rule':rule(r,models['warm']['gates'][b]['rule'])}
            for k,m in models.items():
                w=weight(m);choices[k+'_point']=choose(w,r);choices[k+'_conservative']=conservative(w,r,m['gates'][b])
            sm=mods[other]['native'];choices['zero_shot']=conservative(weight(sm),r,sm['gates'][b])
            choices['retention']=conservative(weight(mods[other]['warm']),r,models['native']['gates'][b])
            assert choices==dec['choices'],(d,key(r),choices,dec['choices'])
            assert all(p in feasible(r) for p in choices.values())
            for p,pred in dec['warm_predictions'].items():assert max(abs(a-b) for a,b in zip(pred,output(weight(models['warm']),r,p)))<1e-12
        out[d]['choices_checked']=len(blind[d])*len(decs[d][0]['choices']);out[d]['budgets']={}
        for budget in BUDGETS:
            b=str(budget)
            cal=[r for r in dev[d] if r['split']=='calibration' and r['budget']==budget]
            conf=best_rule(cal)
            for name,m in models.items():
                assert list(conf)==m['gates'][b]['rule'],(name,b,conf,m['gates'][b])
                verify_calibration(weight(m),m['gates'][b],cal)
            rows=[{**v,'results':labels[key(v)]} for v in blind[d] if v['budget']==budget]
            C=rep[d][b]['warm_comparisons'];comp={}
            for name,c in C.items():
                pp=[by[key(r)]['choices']['warm_conservative'] for r in rows];qq=[by[key(r)]['choices'][name] for r in rows]
                bounds_i,ci=paired_boot(rows,pp,qq)
                assert max(abs(x-y) for x,y in zip(bounds_i,c['bounds']))<1e-12
                assert max(abs(x-y) for x,y in zip(ci,c['bootstrap95']))<1e-12
                comp[name]={'bounds':bounds_i,'bootstrap95':ci,'changed':sum(a!=b for a,b in zip(pp,qq))}
            out[d]['budgets'][b]={'calibration_winner':conf,'primary_comparisons':comp}
    return out


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('file','sql','proof'):p.add_argument(n,type=Path)
    a=p.parse_args();print(json.dumps(run(a.file,a.sql,a.proof),sort_keys=True,indent=2))
