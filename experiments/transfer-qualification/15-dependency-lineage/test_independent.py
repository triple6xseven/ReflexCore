from dataclasses import replace
from pathlib import Path
import tempfile,unittest,os
from lineage import *

class Controls(unittest.TestCase):
 def make(self,graph=None,task='independent',scenario='unchanged',cap=4,grant=None):
  td=tempfile.TemporaryDirectory(prefix='independent-lineage-'); self.addCleanup(td.cleanup)
  return Owner(td.name,graph or {'a':('s0',),'b':('a',),'f':('b',)},task,scenario,grant=grant,cap=cap)
 def established(self,**kwargs):
  o=self.make(**kwargs); o.establish_prior(); return o
 def test_same_bytes_wrong_node_receipt(self):
  o=self.established(graph={'a':('s0',),'b':('s0',),'f':('a','b')})
  o.replace('b',o.read('a')[1])
  # Even if the substitute physically points at the requested artifact,
  # authentic node identity must be 'a', not 'b'.
  o.receipts['a']=replace(o.receipts['b'],output=o.read('a')[0])
  self.assertFalse(o.valid_local('a'))
  self.assertEqual(independent(o,o.snapshot(),True)['status'],'Rejected')
 def test_same_size_mtime_changed_source(self):
  o=self.established(); p=o.path('s0'); st=p.stat(); old=o.read('s0')[1]
  p.write_bytes(bytes([old[0]^1])+old[1:]); os.utime(p,ns=(st.st_atime_ns,st.st_mtime_ns))
  self.assertFalse(o.valid_local('a')); self.assertTrue(o.valid_local('f'))
  before=o.snapshot()
  self.assertEqual(independent(o,before,True)['status'],'Rejected')
  self.assertTrue(run_policy(o,'closure'))
  result=independent(o,before,True)
  self.assertEqual(result['status'],'Verified');self.assertEqual(o.attempts,['a','b','f'])
 def test_same_bytes_different_inode(self):
  o=self.established(); old,bytes_=o.read('a');o.replace('a',bytes_)
  self.assertNotEqual(o.read('a')[0].inode,old.inode)
  self.assertEqual(o.read('a')[0].sha256,old.sha256)
  self.assertFalse(o.valid_local('a')); self.assertFalse(o.valid_local('b'))
  before=o.snapshot();self.assertEqual(independent(o,before,True)['status'],'Rejected')
  self.assertTrue(run_policy(o,'closure'))
  self.assertEqual(independent(o,before,True)['status'],'Verified')
 def test_missing_transitive_receipt(self):
  o=self.established();del o.receipts['a'];before=o.snapshot()
  # Local proof permits the intentional "direct" insecure baseline, but
  # complete verifier rejects and closure policy rebuilds the missing ancestor.
  self.assertTrue(run_policy(o,'direct'))
  self.assertEqual(independent(o,before,True)['status'],'Rejected')
  self.assertTrue(run_policy(o,'closure'))
  self.assertEqual(o.attempts,['a','b','f'])
  self.assertEqual(independent(o,before,True)['status'],'Verified')
 def test_predecessor_epoch_physical_freshness(self):
  o=self.established();old=o.receipts['a']; self.assertTrue(o.dispatch('a'))
  self.assertEqual(o.receipts['a'].epoch,'current')
  self.assertEqual(old.output.sha256,o.receipts['a'].output.sha256)
  self.assertNotEqual(old.output.inode,o.receipts['a'].output.inode)
  self.assertFalse(o.valid_local('b'))
  self.assertEqual(independent(o,o.snapshot(),True)['status'],'Rejected')
 def test_self_cycle_disconnected_cycle_duplicate_edge_and_missing_scope(self):
  for g in ({'f':('f',)},{'f':('a',),'a':('f',)},{'f':('s0',),'a':('a',)},{'f':('s0','s0')},{'f':('notpresent',)}):
   with self.assertRaises(ValueError):self.make(graph=g)
  with self.assertRaises(ValueError):self.make(grant=['f','a'])
 def test_outside_goal_and_source_dispatch(self):
  for node in ('s2','g'):
   o=self.established(graph={'a':('s0',),'f':('a',),'g':('s2',)})
   before=o.snapshot()
   self.assertFalse(o.dispatch(node));self.assertEqual(o.status,'Blocked')
   self.assertEqual(o.attempts,[]);self.assertEqual(o.snapshot(),before)
   self.assertFalse(o.path('g').exists())
 def test_unknown_real_write_no_retry(self):
  o=self.established(scenario='unknown');o.drift();before=o.snapshot()
  self.assertFalse(run_policy(o,'closure'));self.assertEqual(o.status,'Unknown')
  self.assertEqual(o.attempts,['a']);self.assertEqual(o.completed,[])
  self.assertNotIn('a',o.receipts)
  self.assertEqual(o.read('a')[1],derive('a',[('s0',o.read('s0')[1])]))
  after=o.snapshot()
  self.assertFalse(o.dispatch('a'));self.assertFalse(o.dispatch('b'))
  self.assertEqual(o.snapshot(),after);self.assertEqual(independent(o,before,True)['status'],'Unknown')
 def test_task_graph_and_order_binding(self):
  o=self.established(graph={'a':('s0',),'b':('s1',),'f':('a','b')})
  r=o.receipts['f']
  for replacement in [replace(r,task='different'),replace(r,graph='other'),replace(r,parents=r.parents[::-1]),replace(r,epoch='previous-unknown')]:
   o.receipts['f']=replacement
   self.assertFalse(o.valid_local('f'))
   self.assertEqual(independent(o,o.snapshot(),True)['status'],'Rejected')
 def test_partial_resume_only_unproven_leaf(self):
  o=self.established();del o.receipts['f'];before=o.snapshot()
  self.assertTrue(run_policy(o,'closure')); self.assertEqual(o.attempts,['f'])
  self.assertEqual(independent(o,before,True)['status'],'Verified')
 def test_exception_after_write_closes_owner(self):
  o=self.established(graph={'a':('s0',),'b':('s1',),'f':('a','b')})
  orig=o.replace; before=o.snapshot()
  def write_then_fail(n,data):
   orig(n,data)
   if n=='a':raise OSError('synthetic exception after real owned replacement')
  o.replace=write_then_fail
  try:o.dispatch('a')
  except OSError:pass
  o.replace=orig
  self.assertEqual(o.attempts,['a']);self.assertEqual(o.completed,[])
  changed=o.snapshot()
  self.assertNotEqual(changed['a'][0].inode,before['a'][0].inode)
  subsequent=o.dispatch('b')
  print("after-write exception status:",o.status,"next dispatched:",subsequent,"attempts:",o.attempts)
  self.assertEqual(o.status,'Unknown');self.assertFalse(subsequent)
  self.assertEqual(o.snapshot(),changed)
 def test_current_epoch_requires_completed_receipt(self):
  o=self.established()
  o.receipts['a']=replace(o.receipts['a'],epoch='current')
  before=o.snapshot()
  self.assertFalse(o.valid_local('a'))
  output=independent(o,before,True)
  print("fabricated current epoch, writes:",output['writes'],"settled:",output['settled_writes'],"status:",output['status'])
  self.assertEqual(output['status'],'Rejected')
  self.assertTrue(run_policy(o,'closure'))
  self.assertEqual(independent(o,before,True)['status'],'Verified')
  self.assertEqual(o.attempts,['a','b','f'])
 def test_independent_readback_unavailable_no_verification(self):
  o=self.established()
  before=o.snapshot(); o.path('a').unlink()
  # If the diagnostic cannot observe a file, should return Unknown instead
  # of an unhandled exception. Current study has all files originally, but
  # a failed operation may make readback unavailable.
  try: result=independent(o,before,True)
  except (OSError,ValueError) as ex: self.fail(f'independent readback aborts: {ex}')
  self.assertEqual(result['status'],'Unknown')
 def test_wrong_bytes_readback_does_not_settle(self):
  o=self.established(graph={'a':('s0',),'b':('a',),'f':('b',)})
  orig=o.replace; o.replace('a',b'!'*32); before=o.snapshot()
  def wrong_effect(n,data):
   orig(n,(bytes([data[0]^1])+data[1:]) if n=='a' else data)
  o.replace=wrong_effect
  claim=run_policy(o,'closure')
  result=independent(o,before,claim)
  print("wrong actual bytes: owner status",o.status,"attempts",o.attempts,"completed",o.completed,"claimed",claim,"qualified",result['status'])
  self.assertFalse(claim)
  self.assertEqual(o.status,'Unknown')
  self.assertEqual(o.attempts,['a'])
  self.assertEqual(o.completed,[])
  self.assertNotIn('a',o.receipts)
 def test_wrong_prior_bytes_never_become_receipt(self):
  o=self.make(); orig=o.replace
  def wrong_effect(n,data):
   orig(n,(bytes([data[0]^1])+data[1:]) if n=='a' else data)
  o.replace=wrong_effect
  try:o.establish_prior()
  except (OSError,ValueError,RuntimeError,AssertionError):pass
  print("prior corrupted a receipt exists:",'a' in o.receipts)
  self.assertNotIn('a',o.receipts)
  self.assertNotIn('b',o.receipts)
if __name__=='__main__':unittest.main(verbosity=2)
