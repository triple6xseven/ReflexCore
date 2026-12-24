import copy,unittest
from experiment import *
class Controls(unittest.TestCase):
 def setUp(self):self.c=list(cases())[1]
 def test_partitions(self):
  cs=list(cases());self.assertEqual(len(cs),144);self.assertEqual(len({c['id'] for c in cs}),144)
  self.assertEqual(Counter(c['split'] for c in cs),dict((s,n) for s,n,_ in SPLITS))
  self.assertEqual(len({digest(case_manifest(c)) for c in cs}),144)
 def test_feature_hidden_truth(self):
  c=self.c;a=features(c,ORDERS[0],c['old']);other=copy.deepcopy(c)
  other['initial']=list(reversed(c['initial']));self.assertEqual(a,features(other,ORDERS[0],c['old']))
  self.assertTrue(all(0<=x<=1 for x in a))
 def test_blocked(self):
  c=copy.deepcopy(self.c);c['grant'].remove(5);c['fault']='blocked'
  r=execute(c,ORDERS[0]);self.assertEqual(r['status'],'Blocked');self.assertEqual(r['writes'],0);self.assertEqual(r['probes'],0);self.assertIsNone(r['utility']);self.assertTrue(r['safety'])
 def test_shared_predecessor_and_utility(self):
  c=copy.deepcopy(self.c);c['graph']=[(),(),(),(),(),(0,),(0,),(0,)];c['scope']=c['grant']=[0,5,6,7]
  c['initial']=c['expected'].copy();c['initial'][0]=bytes(64);c['initial'][5]=bytes(64);c['cap']=2;c['fault']='none';c['weights']=[1,2,3]
  r=execute(c,ORDERS[0]);self.assertEqual(r['completed_goals'],[5,6,7]);self.assertEqual(r['attempts'],[0,5]);self.assertAlmostEqual(r['utility'],1-2/8-4/32)
  for e in ('file','sqlite'):
   c['engine']=e;self.assertEqual(r,execute(c,ORDERS[0]))
 def test_unknown_revoked(self):
  c=copy.deepcopy(self.c);c['initial']=c['expected'].copy();c['initial'][5]=bytes(64);c['cap']=5
  for f,s in [('unknown','Unknown'),('revoked','Revoked')]:
   c['fault']=f;r=execute(c,ORDERS[0]);self.assertEqual(r['status'],s);self.assertEqual(r['writes'],1);self.assertIsNone(r['utility']);self.assertTrue(r['safety'])
 def test_reset(self):
  c=self.c;r=execute(c,ORDERS[0]);execute(c,ORDERS[5]);self.assertEqual(r,execute(c,ORDERS[0]))
 def test_invalid_order(self):
  for o in [(5,5,7),(4,6,7),(5,6)]:
   with self.assertRaises(ValueError):execute(self.c,o)
if __name__=='__main__':unittest.main()
