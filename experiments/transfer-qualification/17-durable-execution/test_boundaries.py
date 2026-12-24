import pathlib,sqlite3,tempfile,unittest
from unittest.mock import patch
import durable as d
task='boundary-control';version='v1';grant=d.NODES
class Boundaries(unittest.TestCase):
 def make(self):
  t=tempfile.TemporaryDirectory();self.addCleanup(t.cleanup)
  root=pathlib.Path(t.name)/'root';self.assertEqual(d.init(root,task,version,grant)['status'],'Ready');return root
 def test_transitive_drift_before_dispatch(self):
  root=self.make()
  for n in ('a','b'):self.assertEqual(d.run(root,task,version,grant,n)['status'],'Verified')
  def hook(fault,phase):
   if phase=='after-reserve':
    src=root/'source.bin';replacement=root/'fixture-new-source';replacement.write_bytes(src.read_bytes());replacement.replace(src)
  with patch.object(d,'crash',side_effect=hook):
   self.assertEqual(d.run(root,task,version,grant,'c')['status'],'Unknown')
  self.assertFalse((root/'c.bin').exists());self.assertEqual(d.inspect(root)['status'],'Unknown')
 def test_missing_reservation_at_settlement(self):
  root=self.make()
  def hook(fault,phase):
   if phase=='after-effect':
    with sqlite3.connect(root/'execution.sqlite') as c:c.execute("DELETE FROM operations WHERE node='a'")
  with patch.object(d,'crash',side_effect=hook):
   self.assertEqual(d.run(root,task,version,grant,'a')['status'],'Unknown')
  self.assertTrue((root/'a.bin').exists());self.assertEqual(d.inspect(root)['status'],'Stale')
if __name__=='__main__':unittest.main()
