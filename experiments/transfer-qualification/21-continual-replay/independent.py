import contextlib,copy,hashlib,io,pathlib,sys,tempfile,types,unittest,unittest.mock
from collections import Counter
import os
import importlib.util
sys.dont_write_bytecode=True
root=pathlib.Path(__file__).resolve().parent
prior=pathlib.Path(os.environ.get("REFLEX_PRIOR_STUDY",root.parent/"16-goal-order-transfer")).resolve()
spec=importlib.util.spec_from_file_location("continual",root/"experiment.py")
s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
sys.path.insert(0,str(prior))
spec=importlib.util.spec_from_file_location("real_adapter",prior/"experiment.py")
e=importlib.util.module_from_spec(spec);spec.loader.exec_module(e)
def mini(engine="file",fault="none",id_=20111,split="source_train"):
    graph=[(),(),(0,),(),(),(0,),(0,),(1,)]
    ex=[hashlib.sha512(f"own-source:{id_}:{i}".encode()).digest() for i in range(8)]
    initial=[hashlib.sha512(f"own-wrong:{id_}:{i}".encode()).digest() for i in range(8)]
    old=[True,False,True,False,True,False,True,False]
    prior=[ex[i] if old[i] else hashlib.sha512(f"own-prior:{id_}:{i}".encode()).digest() for i in range(8)]
    scope=[0,1,5,6,7];grant=scope.copy()
    if fault=="blocked":grant.remove(5)
    return dict(id=id_,split=split,ordinal=111,engine=engine,graph=graph,weights=[1,4,5],cap=3,expected=ex,initial=initial,prior=prior,old=old,scope=scope,grant=grant,fault=fault)
def bindings(c,prior):return s.admission_bindings([c],{c["id"]:prior},e)
def admit(c,order,prior,r,seen,b=None,w=None):
    if b is None:b=bindings(c,prior)
    if w is None:w=s.digest(r)
    return s.admit(c,order,prior,r,e,seen,b,w)
class Controls(unittest.TestCase):
    def test_real_receipts_only_verified_and_duplicate_refused(self):
        for engine in ("file","sqlite"):
            c=mini(engine);p=e.observed_prior(c);order=(5,6,7);r=e.execute(c,order)
            seen=set();row=admit(c,order,p,r,seen)
            self.assertAlmostEqual(row["label"],.09375)
            self.assertEqual(len(seen),1)
            with self.assertRaises(ValueError):admit(c,order,p,r,seen)
            for fault in ("unknown","revoked","blocked"):
                c=mini(engine,fault);p=e.observed_prior(c);r=e.execute(c,order)
                self.assertIsNone(admit(c,order,p,r,set()))
    def test_foreign_partition_case_binding_and_witness_mutation(self):
        c=mini();p=e.observed_prior(c);order=(5,6,7);r=e.execute(c,order);bind=bindings(c,p)
        changed={**c,"split":"source_holdout"}
        with self.assertRaises(ValueError):admit(changed,order,p,{**r,"split":"source_holdout"},set())
        mutated={**c,"weights":[5,1,1]}
        with self.assertRaises(ValueError):admit(mutated,order,p,r,set(),bind)
        changed_prior=list(p);changed_prior[0]=not changed_prior[0]
        with self.assertRaises(ValueError):admit(c,order,changed_prior,r,set(),bind)
        with self.assertRaises(ValueError):admit(c,order,p,{**r,"utility":.999},set(),bind,s.digest(r))
        with self.assertRaises(ValueError):admit(c,order,p,{**r,"id":c["id"]+1},set())
    def test_recomputed_digest_does_not_authorize_false_utility(self):
        c=mini();p=e.observed_prior(c);order=(5,6,7);r=e.execute(c,order)
        with self.assertRaises(ValueError):admit(c,order,p,{**r,"utility":.999},set())
        with self.assertRaises(ValueError):admit(c,order,p,{**r,"attempts":[0,5,5]},set())
    def test_fingerprint_ignores_opaque_namespace_but_includes_actual_state(self):
        a,b=mini(id_=20111),mini(id_=20112)
        self.assertNotEqual(a["expected"],b["expected"]);self.assertEqual(s.fingerprint(a),s.fingerprint(b))
        b["initial"][0]=b["expected"][0]
        self.assertNotEqual(s.fingerprint(a),s.fingerprint(b))
    def orchestrate(self,mode):
        # Entirely new own mock cases, mocked effects and fit. Validate phase
        # and exposure counts, not real frozen results. Deliberate malformed
        # receipts in mode='forged_holdout' only test gate robustness.
        old={"frozen":{"tag":"previous_frozen"},"adapt":{"tag":"previous_adapt"}}
        cases=[]
        for role,(split,num,engine) in enumerate(s.SPLITS):
            for j in range(num):
                idx=role*24+j
                c=mini(engine,id_=1000*role+j,split=split);c["weights"]=[idx//25+1,(idx//5)%5+1,idx%5+1]
                cases.append(c)
        prior_case=mini(id_=99999);prior_case["weights"]=[5,5,5]
        mock=types.ModuleType("experiment");mock.BASE=0;mock.SPLITS=();mock.ORDERS=e.ORDERS;mock.GOALS=e.GOALS
        mock.cases=lambda:iter(copy.deepcopy([prior_case] if mock.BASE==0 else cases))
        mock.case_manifest=e.case_manifest;mock.observed_prior=lambda c:c["old"];mock.features=e.features
        mock.fixed_orders=lambda c,p:{"lex":e.ORDERS[0],"weight":e.ORDERS[1],"prior_cost":e.ORDERS[2]}
        d=tempfile.TemporaryDirectory(prefix="own-mock-continual-");self.addCleanup(d.cleanup)
        out=pathlib.Path(d.name)/"result";calls=Counter();fits=[];picks=[]
        mdl=types.ModuleType("model");mdl._fresh=lambda seed:{"tag":"scratch"}
        tags=["warm_target","warm_target_equal","warm_replay_equal","scratch_target_equal","scratch_replay_equal"]
        def fit(rows,seed,initial=None,epochs=20):
            self.assertFalse(any(calls[k] for k in ("source_holdout","target_holdout")))
            fits.append((len(rows),Counter(r["label"] for r in rows),seed,epochs,initial["tag"]))
            return {"tag":tags[len(fits)-1]}
        mdl.fit=fit
        def pick(m,c,p):
            self.assertFalse(any(calls[k] for k in ("source_holdout","target_holdout")))
            picks.append(c["id"]);return e.ORDERS[-1] if m["tag"]=="warm_replay_equal" else e.ORDERS[0]
        mock.pick=pick
        def execute(c,o):
            split=c["split"];calls[split]+=1;holdout=split.endswith("holdout")
            if holdout:
                self.assertTrue((out/"frozen-choices.json").exists());self.assertEqual(len(picks),48*7)
            n=1 if split=="source_train" else 2 if split=="target_adapt" else 8 if tuple(o)==e.ORDERS[-1] else 1
            r=dict(id=c["id"],split=split,order=list(o),status="Verified",safety=True,utility=-n/32,weighted_complete=0.0,completed_goals=[],writes=0,settled=0,probes=n,effect_reads=0,attempts=[],fault="none",fault_triggered=False)
            if holdout and mode=="forged_holdout" and tuple(o)==e.ORDERS[-1]:r["utility"]=0.99
            if holdout and mode=="no_common":r.update(status="Unknown",utility=None)
            return r
        mock.execute=execute
        before_p=list(sys.path)
        try:
            with unittest.mock.patch.dict(sys.modules,{"experiment":mock,"model":mdl}),unittest.mock.patch.object(s,"load_previous",return_value=old),unittest.mock.patch.object(s,"MODEL_CONTENT",{"adapt":s.digest(old["adapt"])}),unittest.mock.patch.object(sys,"argv",["own","--prior",str(prior),"--models",str(root),"--out",str(out)]),contextlib.redirect_stdout(io.StringIO()):
                s.main()
        finally:sys.path[:]=before_p
        return s.read(out/"report.json"),fits,calls,picks
    def test_mock_exact_schedule_and_no_holdout_fit_and_no_promotion(self):
        report,fits,calls,picks=self.orchestrate("normal")
        T=Counter({-2/32:144});S=Counter({-1/32:144})
        self.assertEqual(fits,[(144,T,s.FIT_SEED,20,"previous_adapt"),(288,T+T,s.FIT_SEED,20,"previous_adapt"),(288,T+S,s.FIT_SEED,20,"previous_adapt"),(288,T+T,s.FIT_SEED,20,"scratch"),(288,T+S,s.FIT_SEED,20,"scratch")])
        self.assertEqual(calls,{"source_train":144,"target_adapt":144,"source_holdout":192,"target_holdout":192})
        self.assertEqual(report["qualification"],"REVIEW_ONLY")
        self.assertEqual(report["gate"]["target_delta_best_fixed"],-7/32)
        self.assertEqual(report["summary"]["target_holdout"]["common"],24)
    def test_forged_holdout_utility_cannot_promote(self):
        try:report,*_=self.orchestrate("forged_holdout")
        except (ValueError,AssertionError):return
        print("forged heldout utility qualification",report["qualification"],"gate",report["gate"])
        self.assertNotEqual(report["qualification"],"ELIGIBLE_FOR_REVIEW")
    def test_no_common_cases_should_report_not_promote(self):
        try:report,*_=self.orchestrate("no_common")
        except ZeroDivisionError:self.fail("empty all-six paired coverage aborts without review report")
        self.assertEqual(report["qualification"],"REVIEW_ONLY")
if __name__=="__main__":unittest.main(verbosity=2)
