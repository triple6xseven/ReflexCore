import json,pathlib,subprocess,sys,tempfile,unittest
import durable as d
class VersionControls(unittest.TestCase):
 def test_source_change_demands_fresh_qualification(self):
  with tempfile.TemporaryDirectory() as name:
   parent=pathlib.Path(name);root=parent/'root';grant=('a','b','c')
   self.assertEqual(d.init(root,'version-control','v1',grant)['status'],'Ready')
   self.assertEqual(d.resume(root,'version-control','v1',grant)['status'],'Verified')
   def actual():
    return [(p.stat().st_ino,p.stat().st_mtime_ns,p.read_bytes()) for p in (root/'source.bin',root/'a.bin',root/'b.bin',root/'c.bin')]
   before=actual()
   copied=parent/'identical.py';copied.write_bytes(pathlib.Path(d.__file__).read_bytes())
   mutate=parent/'changed.py';mutate.write_bytes(copied.read_bytes()+b'\n# behavior-independent source revision control\n')
   args=['resume',str(root),'--task','version-control','--version','v1','--grant','a,b,c']
   one=json.loads(subprocess.check_output([sys.executable,str(copied),*args]))
   two=json.loads(subprocess.check_output([sys.executable,str(mutate),*args]))
   self.assertEqual(one['status'],'Verified');self.assertEqual(two['status'],'Incompatible');self.assertEqual(before,actual())
   fresh=parent/'explicit-new-root'
   args=['init',str(fresh),'--task','version-control','--version','v1','--grant','a,b,c']
   self.assertEqual(json.loads(subprocess.check_output([sys.executable,str(mutate),*args]))['status'],'Ready')
   args[0]='resume'
   self.assertEqual(json.loads(subprocess.check_output([sys.executable,str(mutate),*args]))['status'],'Verified')
if __name__=='__main__':unittest.main()
