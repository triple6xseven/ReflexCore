"""Frozen offline typed-fact acquisition study; dependency-free."""
import argparse, hashlib, json, random, statistics, math
from pathlib import Path
from dataclasses import dataclass

BASE=0x32C420261224
T,F,U,C="true","false","unknown","conflict"
P="pending"
YES,NO,REFUSE,BUDGET="yes","no","refuse","budget_refuse"
@dataclass(frozen=True)
class Query:
 id:str
 scope:frozenset
 cost:int
@dataclass(frozen=True)
class View:
 # Goal clauses: OR of ANDs over typed authoritative leaves.
 deps:tuple
 facts:tuple # indexed (fact i -> record set)
 queries:tuple
 # no truth, seed or simulator references here

def leaf_status(record_ids,evidence):
 vals=[evidence[i] for i in record_ids if i in evidence]
 seen=set(vals)
 if C in seen or (T in seen and F in seen):return C
 if len(vals)!=len(record_ids):return P
 if U in seen:return U
 if seen=={T}:return T
 if seen=={F}:return F
 raise ValueError("unscoped or invalid record values")

def state(view,ev):
 return tuple(leaf_status(r,ev) for r in view.facts)
def kleene(deps,s,unknown_as):
 # F < U < T, partial leaves P replaced by F/T lower/upper.
 vals={F:0,U:1,C:1,T:2,P:unknown_as}
 return max((min((vals[s[i]] for i in cl),default=2) for cl in deps),default=0)
def certificate(deps,s):
 lo,hi=kleene(deps,s,0),kleene(deps,s,2)
 if lo!=hi:return None
 return (NO,REFUSE,YES)[lo]
def oracle(view,truth):
 # Independent complete semantics: collect all canonical source records,
 # then directly check every alternative, not using selector/certificate.
 statuses=[]
 for ids in view.facts:
  v={truth[r] for r in ids}
  if C in v or {T,F}<=v:statuses.append(C)
  elif U in v:statuses.append(U)
  elif v=={T}:statuses.append(T)
  elif v=={F}:statuses.append(F)
  else:raise ValueError("invalid authoritative record")
 blocked=0
 for cl in view.deps:
  v={statuses[i] for i in cl}
  if not v or v=={T}:return YES
  if F in v:blocked+=1
 return NO if blocked==len(view.deps) else REFUSE
def relevant(view,s):
 # Eliminate known-false alternatives. A subset clause absorbs a superset
 # in Kleene DNF even with finalized unknown/conflict literals.
 active=[frozenset(c) for c in view.deps if not any(s[f]==F for f in c)]
 active=[c for c in active if not any(d<c for d in active)]
 fs={f for clause in active for f in clause if s[f]==P}
 return set.union(set(),*(set(view.facts[f]) for f in fs))
def all_goal_records(view):
 return set.union(set(),*(set(view.facts[i]) for i in {x for c in view.deps for x in c}))
def cover(view,need,excluded=frozenset()):
 # deterministic complete fallback; cheapest of marginal cover and full
 rem=set(need)
 if not rem:return ()
 qs=[q for q in view.queries if q.id not in excluded]
 fallback_full=min((q for q in qs if rem<=q.scope),key=lambda q:(q.cost,q.id),default=None)
 chosen=[]
 while rem:
  candidates=[q for q in qs if rem&q.scope]
  if not candidates:
   return (fallback_full,) if fallback_full else None
  q=min(candidates,key=lambda q:(-len(q.scope&rem)/q.cost,q.cost,q.id))
  rem-=q.scope;chosen.append(q);qs.remove(q)
 if fallback_full and sum(q.cost for q in chosen)>=fallback_full.cost:return (fallback_full,)
 return tuple(chosen)
def cost(qs):return sum(q.cost for q in qs) if qs is not None else math.inf
def preserve(need,prior,excluded):
 if prior is None:return None
 rem=set(need);chosen=[]
 for q in prior:
  if q.id not in excluded and rem&q.scope:
   chosen.append(q);rem-=q.scope
 return tuple(chosen) if not rem else None
def best_cover(view,need,excluded,prior=None):
 a=cover(view,need,excluded);b=preserve(need,prior,excluded)
 return b if cost(b)<cost(a) else a
class Reader:
 def __init__(self,view,truth,budget):
  self.__truth=truth;self.view=view;self.budget=budget
  self.ev={};self.used=set();self.work=0;self.read_records=0;self.trace=[]
 def query(self,q):
  if q not in self.view.queries or q.id in self.used or self.work+q.cost>self.budget:
   raise ValueError("invalid query or budget")
  self.used.add(q.id);self.work+=q.cost;self.read_records+=len(q.scope)
  new={r:self.__truth[r] for r in q.scope}
  if any(k in self.ev and self.ev[k]!=v for k,v in new.items()):raise ValueError("changed pinned generation")
  self.ev.update(new);self.trace.append(q.id)
 def record(self,answer):
  return dict(answer=answer,work=self.work,queries=len(self.used),records=self.read_records,
              unique_records=len(self.ev),duplicate_records=self.read_records-len(self.ev),trace=self.trace[:])

def run(view,truth,budget,policy):
 r=Reader(view,truth,budget)
 if policy=="full":
  q=next(q for q in view.queries if q.id=="full")
  if q.cost<=budget:r.query(q)
 elif policy=="fixed":
  for q in cover(view,all_goal_records(view)):
   if r.work+q.cost<=budget:r.query(q)
   else:break
 elif policy=="points":
  for fact in sorted({i for c in view.deps for i in c}):
   if certificate(view.deps,state(view,r.ev)) is not None:break
   q=next(q for q in view.queries if q.id==f"point:{fact:02}")
   if r.work+q.cost<=budget:r.query(q)
 elif policy in ("adaptive","raw_overlap"):
  witness=None
  while certificate(view.deps,state(view,r.ev)) is None:
   unresolved=relevant(view,state(view,r.ev))-r.ev.keys()
   remain=budget-r.work
   eligible=[q for q in view.queries if q.id not in r.used and q.cost<=remain and q.scope&unresolved]
   if not eligible:break
   if policy=="adaptive":
    # The complete fallback must remain feasible whenever initially feasible.
    plan=best_cover(view,unresolved,r.used,witness)
    if cost(plan)<=remain:
     feasible={}
     for q in eligible:
      suffix=best_cover(view,unresolved-q.scope,r.used|{q.id},plan)
      if q.cost+cost(suffix)<=remain:feasible[q.id]=suffix
     eligible=[q for q in eligible if q.id in feasible]
     assert eligible, "first query of reserved complete plan must remain feasible"
    else:
     feasible={}
    q=min(eligible,key=lambda q:(-len(q.scope&unresolved)/q.cost,q.cost,q.id))
    witness=feasible.get(q.id)
   else:
    # Deliberately poor heuristic: pays again for large overlap/irrelevant scope.
    q=min(eligible,key=lambda q:(-len(q.scope)/q.cost,q.cost,q.id))
   r.query(q)
 else:raise ValueError(policy)
 return r.record(certificate(view.deps,state(view,r.ev)) or BUDGET)

def generate(offset):
 r=random.Random(BASE+offset)
 ng=r.randrange(4,13);nd=r.randrange(0,13);n=ng+nd
 facts=[]; owners={0:set(),1:set(),2:set()};truth={};serial=0
 for i in range(n):
  os=r.sample(list(owners),r.choices([1,2,3],weights=[5,4,1])[0])
  base=r.choices([T,F,U,C],weights=[48,34,14,4])[0]
  rs=set()
  for o in os:
   k=serial;serial+=1;owners[o].add(k);rs.add(k)
   flip=r.random()<.1 and base in (T,F)
   truth[k]=({T:F,F:T}[base] if flip else base)
  facts.append(frozenset(rs))
 # Duplicated and overlapping alternative path dependencies; no per-case tuning.
 ncl=r.randrange(1,6)
 deps=[tuple(sorted(r.sample(range(ng),r.randrange(1,min(ng,5)+1)))) for _ in range(ncl)]
 if r.random()<.18 and ng>2:
  extra=tuple(sorted(set(deps[0])|{r.randrange(ng)}));deps.append(extra)
 # Scope costs: fixed seek overhead plus number returned (overlap charged).
 qs=[Query(f"point:{i:02}",ids,2+len(ids)) for i,ids in enumerate(facts)]
 for o,rs in owners.items():
  if rs:qs.append(Query(f"origin:{o}",frozenset(rs),3+len(rs)))
 for j in range(0,n,3):
  span=set.union(set(),*(set(g) for g in facts[max(j-1,0):min(j+4,n)]))
  qs.append(Query(f"group:{j:02}",frozenset(span),2+len(span)))
 qs.append(Query("full",frozenset(truth),4+len(truth)))
 return View(tuple(deps),tuple(facts),tuple(qs)),truth
def canonical(x):return json.dumps(x,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n"
def summarize(cases,slot,pol):
 vv=[(c["truth"],c["budgets"][slot][pol]) for c in cases]
 v=[x[1] for x in vv]
 if any(a["answer"] not in (expect,BUDGET) for expect,a in vv):raise ValueError("incorrect certificate")
 return dict(assigned=len(v),certified=sum(a["answer"]!=BUDGET for a in v),
             yes=sum(a["answer"]==YES for a in v),no=sum(a["answer"]==NO for a in v),
             refuse=sum(a["answer"]==REFUSE for a in v),budget_refuse=sum(a["answer"]==BUDGET for a in v),
             work=sum(a["work"] for a in v),queries=sum(a["queries"] for a in v),
             read_records=sum(a["records"] for a in v),duplicate_records=sum(a["duplicate_records"] for a in v))
def panel(start,stop):
 policies=("full","fixed","points","adaptive","raw_overlap")
 cases=[]
 for i in range(start,stop):
  v,t=generate(i);expect=oracle(v,t)
  fcost=next(q.cost for q in v.queries if q.id=="full")
  plan=cost(cover(v,all_goal_records(v)))
  limits=dict(quarter=plan//4,half=plan//2,plan=plan,full=fcost);out={}
  for k,b in limits.items():
   out[k]={p:run(v,t,b,p) for p in policies}
   assert all(x["work"]<=b and x["answer"] in (expect,BUDGET) for x in out[k].values())
   a=out[k]["adaptive"]
   if k in ("plan","full"):assert a["answer"]==expect
   if k=="plan":assert a["work"]<=out[k]["fixed"]["work"]
  cases.append(dict(id=i,truth=expect,limits=limits,budgets=out))
 report={k:{p:summarize(cases,k,p) for p in policies} for k in ("quarter","half","plan","full")}
 return cases,report

if __name__=="__main__":
 a=argparse.ArgumentParser();a.add_argument("out",type=Path);a.add_argument("--dev",action="store_true");o=a.parse_args()
 o.out.mkdir(exist_ok=True,parents=True)
 c,r=panel(*( (0,64) if o.dev else (256,768) ))
 rows="".join(map(canonical,c))
 (o.out/"cases.jsonl").write_text(rows)
 (o.out/"report.json").write_text(canonical(r))
 print(canonical(r))
 print("cases SHA256",hashlib.sha256(rows.encode()).hexdigest())
