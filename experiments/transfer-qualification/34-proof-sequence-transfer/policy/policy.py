"""Study34 fixed learning protocol. Python3 stdlib, grouped seed evaluation."""
import argparse,hashlib,itertools,json,math,random,statistics as stats
from pathlib import Path
DOMS=("file","sql")
BUDGETS=(4,7)
PLANS=("abcd","abdc","bacd","badc","cdab","cdba","dcab","dcba","none")
METRIC_NAMES=("young","old","reliable","unreliable","uncertain","certain","small","large","cheap","quality","urgency","quality_cost","urgency_cost","reliability_cost")
MARGINS=(0.,.025,.05,.1,.2,.4,None)
NBOOT=2000
NET="warm_conservative"
def enc(x):return (json.dumps(x,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode()
def put(p,x):p.write_bytes(enc(x))
def get(p):return json.loads(p.read_bytes())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def mean(x):return sum(x)/len(x) if x else None
def check(cond,label):
 if not cond:raise ValueError(label)
def split_bundle(p):return 0 if p[0] in "ab" else 1
def cost_tuple(r,p):return [r["costs"]["abcd".index(q)] for q in p]
def pairs(r):return [sum(r["costs"][i:i+2]) for i in (0,2)]
def allowed(r,i):return not r["settled"] and r["eligible"][i] and pairs(r)[i]<=r["budget"]
def choices(r):return [p for p in PLANS if p=="none" or allowed(r,split_bundle(p))]
def view(r):
 x=r["features"];c=r["costs"];e=r["eligible"];b=r["budget"]
 check(len(x)==8 and all(type(y) in (float,int) and math.isfinite(y) and 0<=y<=1 for y in x),"invalid normalized features")
 check(len(c)==4 and all(type(y)==int and 1<=y<=3 for y in c),"bad costs");check(len(e)==2 and all(type(y)==bool for y in e),"invalid authority")
 check(type(r["settled"])==bool and b in BUDGETS and type(b)==int,"invalid budget or settled")
 return {k:r[k] for k in ("id","split","features","costs","eligible","settled","budget")}
def labels(r):
 result=r["results"];check(set(result)==set(PLANS),"plan panel missing")
 out={}
 for p,v in result.items():
  complete=v["completed"];verified=v["verified"];trace=v["trace"];c=v["cost"]
  check(type(verified)==bool and ((verified and type(complete)==bool) or (not verified and complete is None)),"unknown conflation")
  check(type(c)==int and c==sum(r["costs"]["abcd".index(q)] for q in trace) and 0<=c<=r["budget"],"actual work inconsistent")
  check(all(type(q)==str and len(q)==1 and q in "abcd" for q in trace) and len(set(trace))==len(trace),"bad trace")
  if p=="none" or r["settled"]:check(not trace,"none/settled trace must be empty")
  else:
   # Trace must be a prefix within each successive bundle (may omit whole bundle).
   first=split_bundle(p);remain=r["budget"];cursor=0
   for j in (0,2):
    bundle=p[j:j+2]
    selected=[q for q in trace if q in bundle]
    if selected:
     i=first if j==0 else 1-first
     check(selected==list(bundle[:len(selected)]) and selected==trace[cursor:cursor+len(selected)],"wrong order")
     check(r["eligible"][i] and sum(cost_tuple(r,bundle))<=remain,"unaffordable or unauthorized pair")
     remain-=sum(cost_tuple(r,selected));cursor+=len(selected)
   check(cursor==len(trace),"unexpected question")
  out[p]={"completed":complete,"verified":verified,"cost":c,"trace":trace}
 return out
def stage(d,f,s):
 d.mkdir(parents=True,exist_ok=True)
 ds={};bs={};ss={};digest={}
 for dom,p in zip(DOMS,(f,s)):
  digest[dom]=sha(p);dev=[];blind=[];sealed=[];ids={}
  for line in p.read_text().splitlines():
   if not line.strip():continue
   r=json.loads(line);v=view(r);lab=labels(r)
   iid=v["id"];check(isinstance(iid,str) and iid,"invalid id")
   ids.setdefault(iid,[]).append(v)
   if v["split"]=="eval":blind.append(v);sealed.append({"id":iid,"budget":v["budget"],"results":lab})
   elif v["split"] in ("train","calibration"):dev.append({**v,"results":lab})
   else:raise ValueError("unapproved split")
  splits={k:0 for k in ("train","calibration","eval")}
  for k,rr in ids.items():
   check(len(rr)==2 and {r["budget"] for r in rr}==set(BUDGETS),"duplicate/incomplete episode")
   check({k:v for k,v in rr[0].items() if k!="budget"}=={k:v for k,v in rr[1].items() if k!="budget"},"episode observable metadata inconsistent")
   splits[rr[0]["split"]]+=1
  check(splits=={"train":80,"calibration":40,"eval":80},"bad grouped split")
  sort=lambda seq:sorted(seq,key=lambda r:(r["id"],r["budget"]))
  ds[dom]=sort(dev);bs[dom]=sort(blind);ss[dom]=sort(sealed)
 for n,obj in (("dev",ds),("blind",bs),("sealed",ss),("inputs",digest)):put(d/(n+".json"),obj)
def basis(r,p):
 g=split_bundle(p);fs=r["features"];xf=fs[4*g:4*g+4];xs=fs[4*(1-g):4*(1-g)+4]
 a,b,c,d=cost_tuple(r,p);B=r["budget"]
 return [1.,*xf,*xs,a/3,b/3,c/3,d/3,B/7,float(p[0] in "ac"),float(p[2] in "ac"),
         float(r["eligible"][1-g]),float(a+c+d<=B),float(a+b+c+d<=B),(a+b)/8,(c+d)/8,
         xf[1]*(1-xf[2]),xs[1]*(1-xs[2]),xf[0]*xf[2],float(min(a,b)+c+d<=B)]
def dot(w,b):return sum(a*z for a,z in zip(w,b))
def outputs(w,r,p):
 if p=="none":return (0.,0.)
 b=basis(r,p);return (min(1.,max(0.,dot(w[0],b))),min(r["budget"]/8,max(0.,dot(w[1],b))))
def value(w,r,p):
 a,b=outputs(w,r,p);return a-b
def fit(rows,init=None,steps=16,shuffled=False):
 # group total weight, same weights independent of how many plans are admissible.
 groups={}
 for r in rows:
  for p in choices(r):
   if p=="none":continue
   v=r["results"][p]
   if v["verified"]:
    groups.setdefault(r["id"],[]).append((basis(r,p),(float(v["completed"]),v["cost"]/8),r["budget"]))
 check(bool(groups),"no trainable episodes")
 data=[(x,y,b,1/len(g)) for _,g in sorted(groups.items()) for x,y,b in g]
 if shuffled:
  rng=random.Random(0x34B51);by={b:[i for i,(_,_,budget,_) in enumerate(data) if budget==b] for b in BUDGETS}
  new=list(data)
  for ix in by.values():
   ys=[data[i][1] for i in ix];rng.shuffle(ys)
   for i,y in zip(ix,ys):
    x,_,b,w=data[i];new[i]=(x,y,b,w)
  data=new
 w=[h[:] for h in init] if init is not None else [[0.]*25,[0.]*25]
 n=len(groups)
 for _ in range(steps):
  g=[[0.]*25,[0.]*25]
  for x,y,_,weight in data:
   for j in (0,1):
    err=(dot(w[j],x)-y[j])*weight
    for k,v in enumerate(x):g[j][k]+=err*v
  for j in (0,1):
   w[j]=[z-.075*(g[j][k]/n+(.005*z if k else 0)) for k,z in enumerate(w[j])]
 return w
def interval(r,p,q,lam=1):
 if p==q:return (0.,0.)
 a,b=r["results"][p],r["results"][q]
 lo=lambda v:float(v["completed"]) if v["verified"] else 0.
 hi=lambda v:float(v["completed"]) if v["verified"] else 1.
 c=lam*(a["cost"]-b["cost"])/8
 return (lo(a)-hi(b)-c,hi(a)-lo(b)-c)
def score_first(r,i,metric):
 age,rel,unc,load=r["features"][4*i:4*i+4];pc=pairs(r)[i]/6
 quality=(rel+(1-age)+(1-unc))/3;urgency=(age+unc)/2
 return dict(young=1-age,old=age,reliable=rel,unreliable=1-rel,uncertain=unc,certain=1-unc,
             small=1-load,large=load,cheap=1-pc,quality=quality,urgency=urgency,
             quality_cost=(quality+1-pc)/2,urgency_cost=(urgency+1-pc)/2,reliability_cost=(rel+1-pc)/2)[metric]
def question_order(r,i,order):
 pair="ab" if i==0 else "cd";a,b=cost_tuple(r,pair)
 if order=="forward":return pair
 if order=="reverse":return pair[::-1]
 if order=="cheap":return pair if a<=b else pair[::-1]
 if order=="expensive":return pair if a>=b else pair[::-1]
 raise ValueError(order)
def rule(r,config):
 available=[i for i in (0,1) if allowed(r,i)]
 if not available or config[0]=="none":return "none"
 metric,order,thr=config
 i=min(available,key=lambda i:(-score_first(r,i,metric),pairs(r)[i],i))
 if score_first(r,i,metric)<thr:return "none"
 return question_order(r,i,order)+question_order(r,1-i,order)
CHEAP=("cheap","cheap",0.)
NEVER=("none","cheap",0.)
def best_rule(rows):
 candidates=[NEVER,CHEAP]+list(itertools.product(METRIC_NAMES,("cheap","expensive","forward","reverse"),(0.,.25,.5,.75)))
 def key(cfg):
  pp=[rule(r,cfg) for r in rows]
  return (mean([interval(r,p,"none")[0] for r,p in zip(rows,pp)]),
          -sum(r["results"][p]["cost"] for r,p in zip(rows,pp)),-sum(len(r["results"][p]["trace"]) for r,p in zip(rows,pp)))
 return max(candidates,key=key)
def point(w,r):
 return min(choices(r),key=lambda p:(-value(w,r,p),outputs(w,r,p)[1],p))
def conservative(w,r,gate):
 p=point(w,r);q=rule(r,gate["rule"]);m=gate["margin"]
 return p if m is not None and value(w,r,p)-value(w,r,q)>gate["residual"]+m else q
def quant(l,p):return sorted(l)[max(0,math.ceil(p*len(l))-1)]
def calibrate(w,rows,cfg):
 known=[]
 for r in rows:
  p,q=point(w,r),rule(r,cfg)
  if p!=q:
   a,b=r["results"][p],r["results"][q]
   if a["verified"] and b["verified"]:
    known.append(value(w,r,p)-value(w,r,q)-interval(r,p,q)[0])
 residual=max(0.,quant(known,.9)) if known else 0.
 base={"residual":residual,"rule":cfg,"eligible_pairs":len(known)}
 if not known:return {**base,"margin":None}
 def key(m):
  g={**base,"margin":m};p=[conservative(w,r,g) for r in rows];q=[rule(r,cfg) for r in rows]
  return (mean([interval(r,a,b)[0] for r,a,b in zip(rows,p,q)]),-sum(a!=b for a,b in zip(p,q)),float("inf") if m is None else m)
 return {**base,"margin":max(MARGINS,key=key)}
def train(d):
 dev=get(d/"dev.json")
 part=lambda dom,s:[r for r in dev[dom] if r["split"]==s]
 source={dom:fit(part(dom,"train"),steps=48) for dom in DOMS}
 shuf={dom:fit(part(dom,"train"),steps=48,shuffled=True) for dom in DOMS}
 models={}
 for dom in DOMS:
  other=next(j for j in DOMS if j!=dom);rows=part(dom,"train")
  weights={"native":source[dom],"scratch":fit(rows),"warm":fit(rows,source[other]),"shuffled":fit(rows,shuf[other])}
  cal={str(b):[r for r in part(dom,"calibration") if r["budget"]==b] for b in BUDGETS}
  rules={b:best_rule(rs) for b,rs in cal.items()}
  models[dom]={name:{"w0":w[0],"w1":w[1],"gates":{b:calibrate(w,rs,rules[b]) for b,rs in cal.items()}} for name,w in weights.items()}
 put(d/"models.json",models)
def weights(m):return [m["w0"],m["w1"]]
def predict(d):
 models=get(d/"models.json");blind=get(d/"blind.json");panel={}
 for dom,rows in blind.items():
  other=next(j for j in DOMS if j!=dom);dec=[]
  for r in rows:
   check(r==view(r),"unapproved fields in blind input")
   b=str(r["budget"]);mm=models[dom];available=choices(r)
   gg=mm["warm"]["gates"][b];sel={"never":"none","cheapest":rule(r,CHEAP),"rule":rule(r,gg["rule"])}
   for name,m in mm.items():
    w=weights(m);sel[name+"_point"]=point(w,r);sel[name+"_conservative"]=conservative(w,r,m["gates"][b])
   src=models[other]["native"];sel["zero_shot"]=conservative(weights(src),r,src["gates"][b])
   adapted=models[other]["warm"];sel["retention"]=conservative(weights(adapted),r,mm["native"]["gates"][b])
   check(all(p in available for p in sel.values()),"inadmissible")
   w=weights(mm["warm"])
   dec.append(dict(id=r["id"],budget=r["budget"],choices=sel,warm_predictions={p:outputs(w,r,p) for p in available}))
  panel[dom]=dec
 put(d/"decisions.json",panel)
 put(d/"freeze.json",{p:sha(d/(p+".json")) for p in ("inputs","dev","blind","sealed","models","decisions")})
def boot(n):
 rng=random.Random(340099+n);return [[rng.randrange(n) for _ in range(n)] for _ in range(NBOOT)]
def compare(rows,a,b,bo,lam=1):
 lo=[];hi=[];wins=loss=ties=unknown=changed=cw=cl=knownpairs=0
 for r in rows:
  p,q=r["choices"][a],r["choices"][b];x,y=interval(r,p,q,lam);lo.append(x);hi.append(y);changed+=p!=q
  vr,vs=r["results"][p],r["results"][q]
  known=vr["verified"] and vs["verified"];knownpairs+=known
  if p==q:ties+=1
  elif not known:unknown+=1
  else:
   cw+=vr["completed"] and not vs["completed"];cl+=vs["completed"] and not vr["completed"]
   if x>1e-12:wins+=1
   elif y<-1e-12:loss+=1
   else:ties+=1
 if max(lo)==min(lo) and max(hi)==min(hi):ci=[lo[0],hi[0]]
 else:ci=[quant([mean([lo[j] for j in ix]) for ix in bo],.025),quant([mean([hi[j] for j in ix]) for ix in bo],.975)]
 return dict(n=len(rows),changed=changed,common_verified_pairs=knownpairs,completion_wins=cw,completion_losses=cl,
             utility_wins=wins,utility_losses=loss,unresolved_differences=unknown,known_ties=ties,
             bounds=[mean(lo),mean(hi)],bootstrap95=ci)
def score(d):
 freeze=get(d/"freeze.json");check(set(freeze)=={"inputs","dev","blind","sealed","models","decisions"},"incomplete freeze")
 check(all(sha(d/(p+".json"))==h for p,h in freeze.items()),"post-freeze mismatch")
 dev=get(d/"dev.json");blind=get(d/"blind.json");sealed=get(d/"sealed.json");dec=get(d/"decisions.json");out={}
 for dom in DOMS:
  key=lambda r:(r["id"],r["budget"]);idx=lambda l:{key(r):r for r in l}
  bv,sv,dv=map(idx,(blind[dom],sealed[dom],dec[dom]));check(set(bv)==set(sv)==set(dv),"bad eval panel")
  seen={tuple(r["features"])+tuple(r["costs"])+tuple(r["eligible"])+(r["settled"],) for r in dev[dom]}
  report={};out[dom]=report
  for b in BUDGETS:
   rows=[{**bv[k],**sv[k],**dv[k]} for k in sorted(bv) if k[1]==b];bo=boot(len(rows));pol={}
   for name in rows[0]["choices"]:
    selected=[r["choices"][name] for r in rows]
    check(all(p in choices(r) for r,p in zip(rows,selected)),"inadmissible frozen choice")
    vv=[r["results"][p] for r,p in zip(rows,selected)];complete=sum(v["completed"] is True for v in vv);unknown=sum(not v["verified"] for v in vv)
    pol[name]=dict(chosen_reads=sum(p!="none" for p in selected),actual_reads=sum(len(v["trace"]) for v in vv),verified=len(vv)-unknown,
                   completion_bounds=[complete/len(vv),(complete+unknown)/len(vv)],verified_completion=complete,raw_cost=sum(v["cost"] for v in vv),
                   mean_cost=mean([v["cost"]/8 for v in vv]),vs_never=compare(rows,name,"never",bo))
   comp={n:compare(rows,NET,n,bo) for n in ("rule","cheapest","scratch_conservative","shuffled_conservative","zero_shot")}
   reprice={str(l):{n:compare(rows,NET,n,bo,l) for n in ("rule","cheapest","scratch_conservative","shuffled_conservative")} for l in (.25,4)}
   report[str(b)]=dict(assigned=len(rows),settled=sum(r["settled"] for r in rows),feasible=sum(len(choices(r))>1 for r in rows),
                       all_outcomes_unknown=sum(not any(x["verified"] for x in r["results"].values()) for r in rows),
                       feature_overlap=sum(tuple(r["features"])+tuple(r["costs"])+tuple(r["eligible"])+(r["settled"],) in seen for r in rows),
                       policies=pol,warm_comparisons=comp,retention=compare(rows,"retention","native_conservative",bo),repricing=reprice)
 put(d/"report.json",out)
def main():
 a=argparse.ArgumentParser();a.add_argument("phase",choices=["stage","train","predict","score"]);a.add_argument("out",type=Path);a.add_argument("inputs",nargs="*",type=Path);r=a.parse_args()
 if r.phase=="stage":stage(r.out,*r.inputs)
 else:globals()[r.phase](r.out)
if __name__=="__main__":main()
