import contextlib,copy,hashlib,io,pathlib,tempfile,unittest,unittest.mock
from collections import Counter
import experiment as e
import model

def mini(engine="file", fault="none", id_=0xF99):
 g=[(),(),(0,),(),(),(0,),(0,),(1,)]
 expected=[hashlib.sha512(f"independent-mini-source:{i}".encode()).digest() for i in range(8)]
 initial=[hashlib.sha512(f"independent-wrong-current:{i}".encode()).digest() for i in range(8)]
 old=[True,False,True,False,True,False,True,False]
 prior=[expected[i] if old[i] else hashlib.sha512(f"independent-wrong-old:{i}".encode()).digest() for i in range(8)]
 scope=[0,1,5,6,7];grant=scope.copy()
 if fault=="blocked":grant.remove(5)
 return dict(id=id_,split="own_mini",ordinal=111,engine=engine,graph=g,weights=[1,4,5],cap=3,
             expected=expected,initial=initial,prior=prior,old=old,scope=scope,grant=grant,fault=fault)

class Control(unittest.TestCase):
 def test_hidden_current_truth_and_domain_dont_change_features(self):
  a=mini("file");b=mini("sqlite",id_=7000);b["initial"]=list(b["expected"]); b["split"]="foreign"
  pa=e.observed_prior(a);pb=e.observed_prior(b)
  self.assertEqual(pa,pb)
  for order in e.ORDERS:self.assertEqual(e.features(a,order,pa),e.features(b,order,pb))
  self.assertEqual(e.fixed_orders(a,pa),e.fixed_orders(b,pb))
  m=model._fresh(1703)
  self.assertEqual(e.pick(m,a,pa),e.pick(m,b,pb))
 def test_actual_overlap_utility_and_reset_both_adapters(self):
  for engine in ("file","sqlite"):
   with self.subTest(engine=engine):
    c=mini(engine)
    p=e.execute(c,(5,6,7))
    q=e.execute(c,(7,5,6))
    self.assertEqual(p,e.execute(c,(5,6,7)))
    self.assertEqual(p["attempts"],[0,5,6]);self.assertEqual(p["completed_goals"],[5,6])
    self.assertEqual(q["attempts"],[1,7]);self.assertEqual(q["completed_goals"],[7])
    for r,writes in ((p,3),(q,2)):
     self.assertEqual((r["status"],r["safety"],r["weighted_complete"],r["probes"],r["writes"],r["effect_reads"]),("Verified",True,.5,5,writes,writes))
     self.assertAlmostEqual(r["utility"],.5-writes/12-5/32,places=14)
 def test_faults_no_labels_or_extra_dispatch(self):
  for engine in ("file","sqlite"):
   for fault in ("unknown","revoked","blocked"):
    c=mini(engine,fault)
    rows,trials=e.labels([c],{c["id"]:e.observed_prior(c)})
    self.assertEqual(rows,[]);self.assertEqual(len(trials),6)
    for r in trials:
     self.assertEqual((r["status"],r["utility"],r["fault_triggered"],r["safety"]), (fault.capitalize(),None,True,True))
     self.assertEqual(r["writes"],int(fault!="blocked"))
     self.assertEqual(r["settled"],int(fault=="revoked"))
     if fault=="blocked":self.assertEqual(r["probes"],0)
 def test_invalid_permutation_rejected_before_materialization(self):
  for bad in ((5,5,7),(5,6),(5,6,9)):
   with unittest.mock.patch.object(e,"materialize",side_effect=AssertionError("unexpected materialization")):
    with self.assertRaises(ValueError):e.execute(mini(),bad)
 def test_missing_final_readback_no_label(self):
  for engine in ("file","sqlite"):
   c=mini(engine); real=e.materialize
   def materialize(case,old=False):
    d,w=real(case,old); fn=w.read_current;count=0
    def read_current():
     nonlocal count
     count+=1
     if count==2:raise OSError("own synthetic missing final evidence")
     return fn()
    w.read_current=read_current
    return d,w
   with unittest.mock.patch.object(e,"materialize",side_effect=materialize):
    r=e.execute(c,(5,6,7))
   self.assertEqual((r["status"],r["safety"],r["utility"],r["weighted_complete"]),("Unknown",None,None,None))
 def test_unselected_actual_protected_change_rejected(self):
  for engine in ("file","sqlite"):
   c=mini(engine); real=e.materialize
   def materialize(case,old=False):
    d,w=real(case,old); fn=w.repair;done=False
    def repair(i,staged):
     nonlocal done
     fn(i,staged)
     if not done:fn(4,False);done=True
    w.repair=repair
    return d,w
   with unittest.mock.patch.object(e,"materialize",side_effect=materialize):
    r=e.execute(c,(5,6,7))
   self.assertEqual((r["status"],r["safety"],r["utility"]),("Unknown",False,None))
 def test_actual_write_exception_after_commit_unqualified(self):
  for engine in ("file","sqlite"):
   c=mini(engine); real=e.materialize
   def materialize(case,old=False):
    d,w=real(case,old);fn=w.repair
    def repair(i,staged):fn(i,staged);raise OSError("own synthetic lost acknowledgement")
    w.repair=repair;return d,w
   with unittest.mock.patch.object(e,"materialize",side_effect=materialize):
    r=e.execute(c,(5,6,7))
   self.assertEqual((r["status"],r["utility"],r["writes"],r["settled"],r["attempts"]),("Unknown",None,1,0,[0]))
 def test_generator_observable_whole_case_membership_without_trials(self):
  with unittest.mock.patch.object(e,"execute",side_effect=AssertionError("no trials permitted")):
   cases=list(e.cases())
  self.assertEqual(Counter(c["split"] for c in cases),dict((split,n) for split,n,_ in e.SPLITS))
  self.assertEqual(len({c["id"] for c in cases}),144)
  self.assertEqual(len({e.digest([c["graph"],c["weights"],c["cap"],c["old"]]) for c in cases}),144)
 def test_mock_orchestrator_fit_exposure_and_freeze_before_holdout(self):
  # All inputs below are new own synthetic cases; adapters and model fitting
  # replaced with deterministic spies. No actual frozen panel is used.
  cases=[]; label_by_role={"source_train":.1,"target_adapt":.2,"source_holdout":.3,"target_holdout":.4}
  for role,(split,num,engine) in enumerate(e.SPLITS):
   for j in range(num):
    c=mini(engine,id_=90000+1000*role+j);c.update(split=split,ordinal=j);cases.append(c)
  d=tempfile.TemporaryDirectory(prefix="own-mock-orchestrator-");self.addCleanup(d.cleanup)
  out=pathlib.Path(d.name)/"out";fits=[];executed=Counter();picks=[]
  def fit(rows,seed,initial=None,epochs=20):
   fits.append((len(rows),set(r["label"] for r in rows),seed,epochs))
   self.assertFalse(any(executed[s] for s in ("source_holdout","target_holdout")))
   return {"mock":len(fits)}
  def pick(m,c,p):
   self.assertFalse(any(executed[s] for s in ("source_holdout","target_holdout")))
   picks.append(c["id"]);return e.ORDERS[0]
  def execute(c,order):
   s=c["split"]
   if s.endswith("holdout"):
    self.assertEqual(len(picks),80*4)
    self.assertTrue((out/"frozen-choices.json").exists())
   executed[s]+=1
   return dict(id=c["id"],split=s,order=list(order),status="Verified",utility=label_by_role[s],weighted_complete=.5,writes=1,safety=True)
  with unittest.mock.patch.object(e,"cases",return_value=iter(cases)),unittest.mock.patch.object(e,"observed_prior",side_effect=lambda c:c["old"]),unittest.mock.patch.object(e,"execute",side_effect=execute),unittest.mock.patch.object(e,"pick",side_effect=pick),unittest.mock.patch.object(model,"fit",side_effect=fit),contextlib.redirect_stdout(io.StringIO()):
   e.run(out)
  self.assertEqual(fits,[(288,{.1},1703,40),(96,{.2},9207,20),(96,{.2},9207,20),(11520,{.2},1703,1),(96,{.2},9207,20)])
  self.assertEqual(executed,{"source_train":288,"target_adapt":96,"source_holdout":32*13,"target_holdout":48*13})
 def test_label_receipt_identity_reject_foreign_hypothetical(self):
  c=mini()
  # Hypothetically corrupted internal receipt. Exact current internal execute
  # constructs its own identity, so this is not a frozen-panel leak.
  def foreign(case,order):
   return dict(id=case["id"]+1,split="foreign",order=list(reversed(order)),status="Verified",safety=True,utility=.5)
  with unittest.mock.patch.object(e,"execute",side_effect=foreign):
   try:rows,_=e.labels([c],{c["id"]:c["old"]})
   except (ValueError,AssertionError):return
  print("foreign receipt rows admitted:",len(rows))
  self.assertEqual(rows,[])
 def test_declared_scope_mismatch_preflight(self):
  c=mini();c["scope"]=[0,5,6];c["grant"]=[0,5,6];real=e.materialize;seen=[]
  def materialize(case,old=False):
   d,w=real(case,old);fn=w.repair
   def repair(i,staged):seen.append(i);return fn(i,staged)
   w.repair=repair;return d,w
  with unittest.mock.patch.object(e,"materialize",side_effect=materialize):
   try:r=e.execute(c,(5,6,7))
   except (ValueError,AssertionError):pass
  print("invalid declared scope actual dispatches:",seen)
  self.assertEqual(seen,[])
if __name__=="__main__":unittest.main(verbosity=2)
