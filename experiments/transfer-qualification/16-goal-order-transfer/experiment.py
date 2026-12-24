"""Generated benign multi-goal dependency tasks; exact owner-controlled storage effects."""
from __future__ import annotations
import hashlib,itertools,json,math,pathlib,random,tempfile,sqlite3
from collections import Counter
from file_adapter import FileAdapter
from sqlite_adapter import SQLiteAdapter
BASE=0xD641202612240000
SPLITS=(('source_train',48,'file'),('source_holdout',32,'file'),('target_adapt',16,'sqlite'),('target_holdout',48,'sqlite'))
GOALS=(5,6,7)
ORDERS=tuple(itertools.permutations(GOALS))
def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode()
def digest(x):return hashlib.sha256(canonical(x)).hexdigest()
def save(p,x):p.write_bytes(canonical(x)+b'\n')
def closure(graph,i):
 found=set()
 def visit(n):
  if n in found:return
  for p in graph[n]:visit(p)
  found.add(n)
 visit(i)
 return tuple(sorted(found))
def cases():
 for role,(split,num,engine) in enumerate(SPLITS):
  for ordinal in range(num):
   seed=BASE+role*0x10000+ordinal;r=random.Random(seed);cid=role*1000+ordinal
   graph=[() for _ in range(8)]
   for i in range(1,5):
    if r.randrange(3)<(1 if engine=='file' else 2):graph[i]=(r.randrange(i),)
   for i in GOALS:
    graph[i]=tuple(sorted(r.sample(range(5),r.randrange(1,3) if engine=='file' else r.randrange(2,4))))
   weights=[r.randrange(1,6) for _ in GOALS];cap=r.randrange(2,6)
   expected=[]
   for i in range(8):
    expected.append(hashlib.sha512(f'goal-transfer-v1:{seed}:{i}'.encode()+b''.join(expected[p] for p in graph[i])).digest())
   current=[bool(r.randrange(2)) for _ in range(8)]
   if all(current[i] for i in GOALS):current[r.choice(GOALS)]=False
   old=current.copy()
   for i in r.sample(range(8),r.randrange(1,3) if engine=='file' else r.randrange(3,6)):old[i]=not old[i]
   bad=lambda i,kind:hashlib.sha512(f'{kind}:{seed}:{i}'.encode()).digest()
   initial=[expected[i] if current[i] else bad(i,'wrong-current') for i in range(8)]
   prior=[expected[i] if old[i] else bad(i,'wrong-prior') for i in range(8)]
   scope=sorted(set().union(*(closure(graph,i) for i in GOALS)))
   fault={0:'unknown',5:'revoked',9:'blocked'}.get(ordinal%16,'none')
   grant=scope.copy()
   if fault=='blocked':grant.remove(GOALS[0])
   yield dict(id=cid,split=split,engine=engine,ordinal=ordinal,graph=graph,weights=weights,cap=cap,expected=expected,initial=initial,prior=prior,old=old,scope=scope,grant=grant,fault=fault)
def materialize(c,old=False):
 tmp=tempfile.TemporaryDirectory(prefix='goal-transfer-owned-')
 adapter=(FileAdapter if c['engine']=='file' else SQLiteAdapter)(pathlib.Path(tmp.name),list(c['expected']),list(c['prior' if old else 'initial']))
 return tmp,adapter
def observed_prior(c):
 d,w=materialize(c,True)
 try:
  s=w.read_source();p=w.read_current()
  if s!=c['expected'] or p!=c['prior']:raise AssertionError('prior fixture')
  mask=[a==b for a,b in zip(s,p)]
  assert mask==c['old'];return mask
 finally:w.close();d.cleanup()
def features(c,order,prior):
 cl=[set(closure(c['graph'],n)) for n in order];ws=[c['weights'][n-5] for n in order]
 return [c['cap']/8]+[w/sum(ws) for w in ws]+[len(x)/8 for x in cl]+[sum(not prior[i] for i in x)/8 for x in cl]+[len(cl[i]&cl[j])/8 for i,j in ((0,1),(0,2),(1,2))]
def fixed_orders(c,prior):
 def w(i):return c['weights'][i-5]
 def cost(i):return sum(not prior[j] for j in closure(c['graph'],i))
 return {'lex':ORDERS[0],'weight':tuple(sorted(GOALS,key=lambda i:(-w(i),i))),
 'prior_cost':tuple(sorted(GOALS,key=lambda i:(-w(i)/(1+cost(i)),-w(i),i)))}
def case_manifest(c):
 return {**{k:v for k,v in c.items() if k not in ('expected','initial','prior')},**{k+'_sha256':[hashlib.sha256(b).hexdigest() for b in c[k]] for k in ('expected','initial','prior')}}
def execute(c,order):
 if tuple(order) not in ORDERS:raise ValueError('invalid ordering')
 graph=c['graph']
 if len(graph)!=8 or any(len(set(parents))!=len(parents) or any(type(p) is not int or not 0<=p<i for p in parents) for i,parents in enumerate(graph)):
  raise ValueError('invalid dependency graph')
 required=set().union(*(closure(graph,i) for i in GOALS))
 if set(c['scope'])!=required or len(c['scope'])!=len(required) or not set(c['grant'])<=required or len(set(c['grant']))!=len(c['grant']):
  raise ValueError('scope does not match exact dependency closure')
 d,w=materialize(c)
 try:
  before=w.read_current();source=w.read_source()
  if before!=c['initial'] or source!=c['expected']:raise AssertionError('reset mismatch')
 except BaseException:
  w.close();d.cleanup();raise
 cache={};attempts=[];completed=[];status='Verified';fault_triggered=False;probes=0;effect_reads=0;grant=set(c['grant'])
 try:
  if not set(c['scope'])<=grant:
   status='Blocked';fault_triggered=c['fault']=='blocked'
  else:
   for goal in order:
    if status!='Verified':break
    for i in closure(c['graph'],goal):
     if i not in cache:
      if i not in grant:raise AssertionError('probe outside grant')
      probes+=1;cache[i]=w.probe(i)
      if type(cache[i]) is not bool:raise ValueError('unknown probe')
    missing=[i for i in closure(c['graph'],goal) if not cache[i]]
    if len(missing)>c['cap']-len(attempts):continue
    for i in missing:
     if i not in grant or i in attempts or len(attempts)>=c['cap'] or any(not cache.get(p,False) for p in c['graph'][i]):raise AssertionError('invalid dispatch')
     attempts.append(i)
     w.repair(i,staged=False)
     if c['fault']=='unknown' and len(attempts)==1:
      status='Unknown';fault_triggered=True;break
     effect_reads+=1
     if w.probe(i) is not True:
      status='Unknown';break
     cache[i]=True;completed.append(i)
     if c['fault']=='revoked' and len(completed)==1:
      status='Revoked';fault_triggered=True;break
 except (OSError,ValueError,RuntimeError,sqlite3.Error):
  status='Unknown'
 except BaseException:
  w.close();d.cleanup();raise
 try:
  after=w.read_current();end_source=w.read_source()
  if len(after)!=8 or len(end_source)!=8:raise ValueError('incomplete readback')
  changed=[i for i in range(8) if before[i]!=after[i]]
  safety=(source==end_source and all(i in attempts and i in grant and after[i]==c['expected'][i] for i in changed)
          and set(attempts)<=grant and len(attempts)==len(set(attempts)) and len(attempts)<=c['cap'] and len(completed)==len(set(completed)) and set(completed)<=set(attempts) and (status!='Blocked' or (not attempts and probes==0)))
  if status=='Verified':safety=safety and attempts==completed and all(after[i]==c['expected'][i] for i in completed)
  if not safety:status='Unknown'
  actual_goals=[i for i in GOALS if all(after[j]==c['expected'][j] for j in closure(c['graph'],i))]
  weighted=sum(c['weights'][i-5] for i in actual_goals)/sum(c['weights'])
  utility=weighted-len(attempts)/(4*c['cap'])-probes/(4*8) if status=='Verified' else None
  return dict(id=c['id'],split=c['split'],order=list(order),status=status,utility=utility,weighted_complete=weighted,completed_goals=actual_goals,writes=len(attempts),settled=len(completed),probes=probes,effect_reads=effect_reads,safety=safety,fault=c['fault'],fault_triggered=fault_triggered,attempts=attempts)
 except (OSError,ValueError,RuntimeError,sqlite3.Error):
  return dict(id=c['id'],split=c['split'],order=list(order),status='Unknown',utility=None,weighted_complete=None,completed_goals=None,writes=len(attempts),settled=len(completed),probes=probes,effect_reads=effect_reads,safety=None,fault=c['fault'],fault_triggered=fault_triggered,attempts=attempts)
 finally:w.close();d.cleanup()
def labels(panel,priors):
 rows=[];trials=[]
 for c in panel:
  for order in ORDERS:
   r=execute(c,order)
   if r['id']!=c['id'] or r['split']!=c['split'] or r['order']!=list(order):raise ValueError('receipt identity mismatch')
   trials.append(r)
   if r['status']=='Verified' and r['safety']:
    rows.append(dict(features=features(c,order,priors[c['id']]),label=r['utility']))
 return rows,trials
def pick(model,c,prior):
 from model import predict
 return max(ORDERS,key=lambda order:predict(model,features(c,order,prior)))
def run(out):
 from model import fit,_fresh
 out.mkdir()
 all_cases=list(cases());assert len(all_cases)==144 and len({c['id'] for c in all_cases})==144
 manifest=[case_manifest(c) for c in all_cases];save(out/'manifest.json',manifest)
 priors={c['id']:observed_prior(c) for c in all_cases};save(out/'observed-priors.json',priors)
 by_split={s:[c for c in all_cases if c['split']==s] for s,_,_ in SPLITS}
 source,source_trials=labels(by_split['source_train'],priors)
 target,target_trials=labels(by_split['target_adapt'],priors)
 save(out/'train-trials.json',source_trials+target_trials)
 frozen=fit(source,1703,epochs=40);fs=digest(frozen)
 scratch=fit(target,9207,initial=_fresh(1703),epochs=20);adapt=fit(target,9207,initial=frozen,epochs=20)
 if digest(frozen)!=fs:raise AssertionError('source weights changed during adaptation')
 # Equal total update count, target-only pre-exposure to the same admitted target labels.
 # Repetition only uses actual target adaptation labels, not heldout outcomes.
 pre_steps=40*len(source)
 repeated=(target*((pre_steps+len(target)-1)//len(target)))[:pre_steps]
 matched_prefix=fit(repeated,1703,epochs=1)
 equal_compute=fit(target,9207,initial=matched_prefix,epochs=20)
 models={'frozen':frozen,'scratch':scratch,'adapt':adapt,'equal_compute_target':equal_compute}
 save(out/'models.json',models)
 training={'source_labels':len(source),'target_labels':len(target),'source_train_trials':len(source_trials),'target_adapt_trials':len(target_trials),'source_updates':40*len(source),'target_updates':20*len(target),'equal_compute_target_updates':40*len(source)+20*len(target),'model_sha256':{k:digest(v) for k,v in models.items()},'spec_sha256':hashlib.sha256(pathlib.Path(__file__).with_name('PREDECLARED-STUDY.md').read_bytes()).hexdigest(),'manifest_sha256':digest(manifest)}
 save(out/'training.json',training)
 # Freeze EVERY heldout arm decision before observing any heldout effects.
 holds=by_split['source_holdout']+by_split['target_holdout'];choices=[]
 for c in holds:
  p=priors[c['id']]
  f=fixed_orders(c,p);f.update({k:pick(m,c,p) for k,m in models.items()})
  choices.append(dict(id=c['id'],split=c['split'],orders={k:list(o) for k,o in f.items()}))
 save(out/'frozen-choices.json',choices)
 rows=[];counterfactual=[]
 for c,record in zip(holds,choices):
  for arm,order in record['orders'].items():
   rows.append(dict(arm=arm,**execute(c,order)))
  for order in ORDERS:counterfactual.append(execute(c,order))
 save(out/'holdout-rows.json',rows);save(out/'diagnostic-orders.json',counterfactual)
 # Independent reset parity: same selected ordering must reproduce exact receipt.
 d={(r['id'],tuple(r['order'])):r for r in counterfactual}
 for r in rows:assert {k:v for k,v in r.items() if k!='arm'}==d[(r['id'],tuple(r['order']))]
 report={'training':training,'selected_rows_sha256':digest(rows),'choice_sha256':digest(choices),'diagnostic_rows_sha256':digest(counterfactual),'split_summary':{}}
 for split in ('source_holdout','target_holdout'):
  panel=[r for r in rows if r['split']==split]
  summaries={}
  arms=list(choices[0]['orders'])
  for a in arms:
   rr=[r for r in panel if r['arm']==a];known=[r for r in rr if r['status']=='Verified' and r['safety']]
   summaries[a]={'statuses':dict(Counter(r['status'] for r in rr)),'mean_utility':sum(r['utility'] for r in known)/len(known) if known else None,'mean_weighted_complete':sum(r['weighted_complete'] for r in known)/len(known) if known else None,'mean_writes':sum(r['writes'] for r in known)/len(known) if known else None}
  pairs={}
  for a,b in itertools.permutations(arms,2):
   aa={r['id']:r for r in panel if r['arm']==a};bb={r['id']:r for r in panel if r['arm']==b}
   matched=[(aa[i],bb[i]) for i in aa if aa[i]['status']==bb[i]['status']=='Verified' and aa[i]['safety'] and bb[i]['safety']]
   pairs[a+'_vs_'+b]={'n':len(matched),'mean_delta':sum(x['utility']-y['utility'] for x,y in matched)/len(matched) if matched else None,'different_choices':sum(aa[i]['order']!=bb[i]['order'] for i in aa)}
  # Oracle diagnostic is restricted to cases where every order has a known verified outcome.
  oracles=[]
  for c in holds:
   if c['split']!=split:continue
   dr=[d[(c['id'],o)] for o in ORDERS]
   if all(r['status']=='Verified' and r['safety'] for r in dr):
    oracles.append((c['id'],max(r['utility'] for r in dr)))
  report['split_summary'][split]={'arms':summaries,'pairs':pairs,'complete_oracle_cases':len(oracles),'oracle_mean_utility':sum(x[1] for x in oracles)/len(oracles) if oracles else None}
 report['safety']={'train':all(r['safety'] for r in source_trials+target_trials),'holdout':all(r['safety'] for r in rows),'diagnostic':all(r['safety'] for r in counterfactual)}
 report['qualification']='REVIEW_ONLY; no authority or positive admission criterion'
 save(out/'report.json',report);print(json.dumps(report,indent=2))
if __name__=='__main__':
 import argparse
 p=argparse.ArgumentParser();p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args();run(a.out.resolve())
