import copy, os, pathlib, sys, unittest, importlib.util
HERE=pathlib.Path(__file__).resolve().parent
P=pathlib.Path(os.environ.get("REFLEX_PRIOR_STUDY",HERE.parent/"16-goal-order-transfer")).resolve()
spec=importlib.util.spec_from_file_location('new_study',HERE/'experiment.py')
s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
sys.path.insert(0,str(P))
import experiment as e
class Admission(unittest.TestCase):
    def setUp(self):
        e.BASE=s.BASE;e.SPLITS=s.SPLITS
        cases=list(e.cases())
        for c in cases:c['id']+=20000
        self.c=next(c for c in cases if c['split']=='source_train' and c['fault']=='none')
        self.h=next(c for c in cases if c['split']=='source_holdout' and c['fault']=='none')
        self.priors={self.c['id']:e.observed_prior(self.c),self.h['id']:e.observed_prior(self.h)}
        self.bind=s.admission_bindings([self.c,self.h],self.priors,e)
        self.o=e.ORDERS[0];self.r=e.execute(self.c,self.o);self.p=self.priors[self.c['id']]
        self.assertEqual(self.r['status'],'Verified')
    def admit(self,r=None,c=None,p=None,seen=None,pin=None):
        r=self.r if r is None else r
        return s.admit(self.c if c is None else c,self.o,self.p if p is None else p,r,e,set() if seen is None else seen,self.bind,s.digest(r) if pin is None else pin)
    def test_exact_receipt(self):
        q=self.admit();self.assertEqual(q['label'],self.r['utility'])
    def test_duplicate_trial(self):
        seen=set();self.admit(seen=seen)
        with self.assertRaises(ValueError):self.admit(seen=seen)
    def test_unknown_not_trainable(self):
        r=copy.deepcopy(self.r);r['status']='Unknown';self.assertIsNone(self.admit(r))
    def test_revoked_not_trainable(self):
        r=copy.deepcopy(self.r);r['status']='Revoked';self.assertIsNone(self.admit(r))
    def test_insufficient_proof(self):
        r=copy.deepcopy(self.r);r['safety']=False;self.assertIsNone(self.admit(r))
    def test_forged_receipt(self):
        r=copy.deepcopy(self.r);r['utility']+=.01
        with self.assertRaises(ValueError):self.admit(r,pin=s.digest(self.r))
        with self.assertRaises(ValueError):self.admit(r)
    def test_forged_identity(self):
        r=copy.deepcopy(self.r);r['id']+=1
        with self.assertRaises(ValueError):self.admit(r)
    def test_changed_prior(self):
        p=list(self.p);p[0]=not p[0]
        with self.assertRaises(ValueError):self.admit(p=p)
    def test_changed_case(self):
        c=copy.deepcopy(self.c);c['weights'][0]+=1
        with self.assertRaises(ValueError):self.admit(c=c)
    def test_holdout_relabelled(self):
        c=copy.deepcopy(self.h);c['split']='source_train'
        r=e.execute(c,self.o)
        with self.assertRaises(ValueError):self.admit(r,c=c,p=self.priors[self.h['id']])
    def test_holdout_utility_same_proof(self):
        r=e.execute(self.h,self.o)
        self.assertEqual(s.verified_utility(self.h,self.o,r,e),r['utility'])
        r['utility']+=.01
        with self.assertRaises(ValueError):s.verified_utility(self.h,self.o,r,e)
    def test_bool_settled_refuses(self):
        r=copy.deepcopy(self.r);r['settled']=bool(r['settled'])
        with self.assertRaises(ValueError):self.admit(r)
    def test_known_fault_cannot_be_relabelled_verified(self):
        for fault in ('unknown','revoked','blocked'):
            c=copy.deepcopy(self.c);c['fault']=fault
            if fault=='blocked':c['grant'].remove(e.GOALS[0])
            r=copy.deepcopy(self.r)
            r['fault']=fault
            if fault!='blocked' and r['writes']==0:
                r['writes']=r['settled']=r['effect_reads']=1;r['attempts']=[c['grant'][0]]
                r['utility']=r['weighted_complete']-1/(4*c['cap'])-r['probes']/32
            with self.assertRaises(ValueError):s.verified_utility(c,self.o,r,e)
    def test_mismatched_fault_receipt(self):
        r=copy.deepcopy(self.r);r['fault']='revoked'
        with self.assertRaises(ValueError):self.admit(r)
    def test_empty_common_no_promotion(self):
        gate,qualified=s.compare_gate({'warm_replay_equal':None},{'warm_replay_equal':None})
        self.assertFalse(qualified);self.assertTrue(all(v is None for v in gate.values()))
if __name__=='__main__':unittest.main()
