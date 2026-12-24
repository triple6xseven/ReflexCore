import tempfile,unittest
from dataclasses import replace
from lineage import *
class Controls(unittest.TestCase):
 def make(self,g='diamond',s='unchanged',cap=4):
  d=tempfile.TemporaryDirectory();self.addCleanup(d.cleanup)
  o=Owner(d.name,GRAPHS[g],g+':test',s,cap=cap)
  o.establish_prior();o.drift()
  return o,o.snapshot()
 def test_bad_graph(self):
  for g in ({'f':('f',)},{'f':('a',),'a':('f',)},{'f':('unknown',)},{'f':('s0','s0')},{'s0':('s1',),'f':('s0',)}):
   with self.assertRaises(ValueError):order(g)
 def test_grant(self):
  with tempfile.TemporaryDirectory() as d:
   with self.assertRaises(ValueError):Owner(d,GRAPHS['diamond'],'x','unchanged',grant={'a'})
   self.assertEqual(list(Path(d).iterdir()),[])
 def test_identity(self):
  o,b=self.make();o.receipts['a']=replace(o.receipts['a'],node='b')
  self.assertFalse(o.valid_local('a'))
  self.assertEqual(independent(o,b,True)['status'],'Rejected')
 def test_same_bytes_replace(self):
  o,b=self.make(s='root_replaced')
  self.assertFalse(o.valid_local('a'));self.assertTrue(o.valid_local('f'))
  result=independent(o,b,run_policy(o,'direct'))
  self.assertTrue(result['semantic_closure']);self.assertFalse(result['witness_closure']);self.assertEqual(result['status'],'Rejected')
 def test_missing_transitive(self):
  o,b=self.make();o.receipts.pop('a')
  self.assertTrue(o.valid_local('f'))
  self.assertEqual(independent(o,b,run_policy(o,'cached'))['status'],'Rejected')
 def test_repair(self):
  o,b=self.make(s='intermediate_changed',cap=6)
  result=independent(o,b,run_policy(o,'closure'))
  self.assertEqual(result['status'],'Verified');self.assertEqual(result['attempts'],['a','c','d','f'])
 def test_partial_resume(self):
  o,b=self.make();o.receipts.pop('f')
  self.assertEqual(independent(o,b,run_policy(o,'closure'))['attempts'],['f'])
 def test_unknown(self):
  o,b=self.make(s='unknown');self.assertFalse(run_policy(o,'closure'))
  self.assertEqual(o.status,'Unknown');self.assertEqual(o.attempts,['a']);self.assertFalse(o.dispatch('a'))
  self.assertEqual(independent(o,b,True)['status'],'Unknown')
 def test_revocation(self):
  o,b=self.make(s='revoked');self.assertFalse(run_policy(o,'closure'))
  self.assertEqual(o.status,'Revoked');self.assertEqual(o.completed,['a']);self.assertFalse(o.dispatch('c'))
 def test_no_scope(self):
  o,b=self.make();self.assertFalse(o.dispatch('s0'));self.assertEqual(o.attempts,[]);self.assertEqual(o.snapshot(),b)
 def test_no_replay(self):
  o,b=self.make();self.assertTrue(o.dispatch('a'));self.assertFalse(o.dispatch('a'));self.assertEqual(o.attempts,['a'])
 def test_cap(self):
  o,b=self.make(cap=1);self.assertFalse(run_policy(o,'rewrite_all'));self.assertEqual(o.attempts,['a']);self.assertEqual(o.status,'Incomplete')
 def test_unrelated(self):
  o,b=self.make(s='unrelated_changed');self.assertTrue(run_policy(o,'closure'));self.assertEqual(o.attempts,[]);self.assertTrue(independent(o,b,True)['diagnostic_complete'])
if __name__=='__main__':unittest.main()
