"""Recompute the fits from sufficient statistics, not the trainer's SGD loops."""
import hashlib, json, math, random, sys
from pathlib import Path
from audit import lines, paired, req, exact


def embed(x):return [1,*x,x[1]*x[2],x[2]*x[6],x[3]*x[7],x[6]*x[7]]
def dot(u,v):return sum(a*b for a,b in zip(u,v))
def fit(rows,steps,initial=None,shuffle=False):
    group=[r for r in rows if r['split']=='train' and r['admissible'] and r['verified']]
    x=[embed(r['features']) for r in group]
    y=[[r['refresh_completed']-r['baseline_completed'],r['refresh_cost']-r['baseline_cost']] for r in group]
    if shuffle:random.Random(0x31B51).shuffle(y)
    n=len(x);k=len(x[0])
    # Compute mean Hessian and constant gradient term once.
    xt=list(zip(*x));yt=list(zip(*y));q=[[dot(a,b)/n+int(i==j and i!=0)*.005
        for j,b in enumerate(xt)] for i,a in enumerate(xt)]
    z=[[dot(vec,col)/n for vec in xt] for col in yt]
    w=[u[:] for u in initial] if initial else [[0.]*k for _ in yt]
    for _ in range(steps):
        w=[[old[j]-.075*(dot(row,old)-z[h][j]) for j,row in enumerate(q)] for h,old in enumerate(w)]
    return w

def fixed(v,x):
    if v[0] in ('never','always'):return v[0]=='always'
    f,p,a,g,r,c,u,w=x
    vals=[a,g,p,u,1-c,(p+g)/2,(p+g+a+u)/4-c,min(p,a),min(p,g),min(g,u),min(a,u),min(g,a)]
    return vals[v[1]]>v[2]

def run(rows,proof):
    get=lambda f:json.loads((proof/(f+'.json')).read_text())
    mods, ds, rep, seal=get('models'),get('decisions'),get('report'),get('freeze')
    for f,h in seal.items():req(hashlib.sha256((proof/(f+'.json')).read_bytes()).hexdigest()==h)
    all_out={}
    for d,other in [('file','sql'),('sql','file')]:
        u=mods[d]
        weights={name:fit(rows[d],16,fit(rows[other],48,shuffle=(name=='shuffled')) if name!='scratch' else None)
                 for name in ['warm','shuffled','scratch']}
        weights['native']=fit(rows[d],48)
        error=0;count=0
        for name,head in weights.items():
            for kind in ['point','conservative']:
                for i in [0,1]:
                    for a,b in zip(head[i],u[f'{name}_{kind}'][f'w{i}']):
                        err=abs(a-b);req(err<1e-12);error=max(error,err);count+=1
        cal=[r for r in rows[d] if r['split']=='calibration']
        def cal_score(rule):
            sel=[bool(r['admissible'] and fixed(rule,r['features'])) for r in cal]
            return (paired(cal,sel,[False]*len(cal))['lower'],-sum(sel))
        candidates=[('never',0,0.),('always',0,0.)]+[('rule',i,j/10) for i in range(12) for j in range(-10,11)]
        winner=max(candidates,key=cal_score);req(list(winner)==u['rule'])
        e=sorted((r for r in rows[d] if r['split']=='eval'),key=lambda r:r['id'])
        decision={r['id']:r for r in ds[d]}
        for r in e:
            x=embed(r['features']); chosen=decision[r['id']]['choices'];req(not r['admissible'] or sum(type(c)!=bool for c in chosen.values())==0)
            for name,m in u.items():
                if name=='rule': use=fixed(m,r['features'])
                else:
                    v=max(-1,min(1,dot(x,m['w0'])))-dot(x,m['w1'])
                    use=m['margin'] is not None and v>m['residual']+m['margin']
                req(chosen[name]==bool(r['admissible'] and use))
            req(chosen['always']==r['admissible'] and chosen['never']==False)
        # Recompute endpoint-wise paired bootstrap on independently reconstructed per-case intervals.
        M=2000; N=len(e); rng=random.Random(310099+N)
        ix=[[rng.randrange(N) for _ in range(N)] for _ in range(M)]; errs={}
        for name,comp in rep[d]['conservative_warm_comparisons'].items():
            low=[]; high=[]
            for r in e:
                c=decision[r['id']]['choices']; p=paired([r],[c['warm_conservative']],[c[name]])
                low.append(p['lower']);high.append(p['upper'])
            ci=[sorted(sum(vec[i] for i in inds)/N for inds in ix)[math.ceil(M*p)-1] for vec,p in ((low,.025),(high,.975))]
            err=max(abs(a-b) for a,b in zip(ci,comp['paired_bootstrap_95']));req(err<1e-12);errs[name]=ci
        all_out[d]=dict(verified_weight_entries_including_repeated_point_and_conservative=count,
            max_observed_error=error,verified_choice_entries=N*len(next(iter(decision.values()))['choices']),
            paired_bootstrap_endpoints=errs,verified_calibration_rule=winner,rule_candidates=len(candidates))
    return all_out

if __name__=='__main__':print(json.dumps(run({'file':lines(sys.argv[1]),'sql':lines(sys.argv[2])},Path(sys.argv[3])),indent=2,sort_keys=True))
