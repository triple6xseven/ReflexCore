import copy,itertools,unittest
from independent_session import *
def case():
    # 7 and 6 have common prerequisites 2,3; 5's leaf is separate, so an
    # early interrupt may occur before either admitted planning bit is demanded.
    g=[[],[],[],[],[],[0],[2,3],[2,3]]
    m=[False,True,False,True,False,False,False,False]
    return dict(graph=g,scope=[0,2,3,5,6,7],grant=[0,2,3,5,6,7],cap=3,weights=[5,4,4],fault='none',id=1,split='test',
       initial_sha256=['c'*64 if x else 'a'*64 for x in m],expected_sha256=['c'*64]*8,prior_sha256=['d'*64]*8)
class Audit(unittest.TestCase):
 def setUp(self):self.c=case();self.o=(5,6,7)
 def runs(self):return [simulate(self.c,self.o,t)[0] for t in ('stale','reuse','reread')]
 def test_complete_reuse(self):
    s,r,d=self.runs();self.assertEqual((s['probes'],r['probes'],d['probes']),(6,6,8));self.assertEqual(validate_control(self.c,s,r,d)['saved_vs_reread'],2)
 def test_early_interrupted(self):
    self.c['fault']='unknown';s,r,d=self.runs();self.assertEqual((s['probes'],r['probes'],d['probes']),(2,4,4));self.assertEqual(validate_control(self.c,s,r,d)['added_vs_stale_same_order'],2);self.assertIsNone(r['utility']);self.assertEqual(r['effect_reads'],0)
 def test_revoked_after_one_readback(self):
    self.c['fault']='revoked';s,r,d=self.runs();self.assertEqual(r['settled'],1);self.assertEqual(r['status'],'Revoked');validate_control(self.c,s,r,d)
 def test_blocked_zero(self):
    self.c['grant'].remove(5);self.c['fault']='blocked'
    for mode in ('reuse','stale','reread'):
      r,a=simulate(self.c,self.o,mode);self.assertEqual(r['probes'],0);self.assertEqual(r['status'],'Blocked');self.assertEqual(a['pre_witness'],[])
 def test_first_goal_shared(self):
    self.c['fault']='unknown';self.o=(6,5,7);s,r,d=self.runs();self.assertEqual(validate_control(self.c,s,r,d)['saved_vs_reread'],2)
 def test_unknown_not_triggered(self):
    self.c['cap']=1;self.c['fault']='unknown';self.c['initial_sha256']=['a'*64]*8;s,r,d=self.runs();self.assertEqual(r['status'],'Verified');self.assertEqual(r['writes'],0);validate_control(self.c,s,r,d)
 def test_tamper_charges(self):
    s,r,d=self.runs();r['probes']+=2
    with self.assertRaises(ValueError):validate_control(self.c,s,r,d)
 def test_tamper_samebyte_bool(self):
    s,r,d=self.runs();r['writes']=bool(r['writes'])
    with self.assertRaises(ValueError):validate_control(self.c,s,r,d)
 def test_invalid_scope(self):
    self.c['scope']=[0,2,5]
    with self.assertRaises(ValueError):self.runs()
 def test_all_order_utility(self):
    for o in ORDERS:
      self.o=o;s,r,d=self.runs();self.assertEqual(effect_only(s),effect_only(r));self.assertEqual(validate_control(self.c,s,r,d)['added_vs_stale_same_order'],0)
 def test_fault_grid(self):
    for fault in ('unknown','revoked','none'):
      self.c['fault']=fault
      for mask in range(256):
        self.c['initial_sha256']=['c'*64 if mask>>j&1 else 'a'*64 for j in range(8)]
        for self.o in ORDERS:validate_control(self.c,*self.runs())
if __name__=='__main__':unittest.main()
