import os,pathlib,subprocess,sys,tempfile,unittest,sqlite3,shutil,json
from unittest.mock import patch
import durable as d
task="independent-fault-proof";version="v42";grant=d.NODES
script=pathlib.Path(d.__file__).resolve()

class Controls(unittest.TestCase):
 def make(self):
  t=tempfile.TemporaryDirectory(prefix="own-durable-skeptic-");self.addCleanup(t.cleanup)
  root=pathlib.Path(t.name)/"root"
  self.assertEqual(d.init(root,task,version,grant)["status"],"Ready")
  return root
 def run_node(self,root,node="a",fault="none"):
  return d.run(root,task,version,grant,node,fault)
 def cli(self,root,node="a",fault="none"):
  return subprocess.run([sys.executable,str(script),"run",str(root),"--task",task,"--version",version,"--grant",",".join(grant),"--node",node,"--fault",fault],capture_output=True,timeout=10)
 def test_own_real_process_crash_boundaries(self):
  for fault in ("before-reserve","after-reserve","after-effect","after-settle"):
   with self.subTest(fault=fault):
    root=self.make();child=self.cli(root,fault=fault)
    self.assertEqual(child.returncode,73,child.stderr)
    inspect=d.inspect(root)
    if fault=="before-reserve":
     self.assertEqual((inspect["attempts"],inspect["status"]),(0,"Ready"))
     self.assertEqual(self.run_node(root)["status"],"Verified")
    elif fault=="after-settle":
     self.assertEqual((inspect["attempts"],inspect["settled"],inspect["status"]),(1,1,"Incomplete"))
     proof=d.read(root,"a");self.assertTrue(self.run_node(root)["reused"]);self.assertEqual(d.read(root,"a"),proof)
    else:
     self.assertEqual((inspect["attempts"],inspect["settled"],inspect["status"]),(1,0,"Unknown"))
     self.assertEqual(d.path(root,"a").exists(),fault=="after-effect")
     before=d.read(root,"a") if fault=="after-effect" else None
     self.assertEqual(self.run_node(root)["status"],"Unknown")
     self.assertEqual(self.run_node(root,"b")["status"],"Unknown")
     self.assertEqual(d.inspect(root)["attempts"],1)
     if before:self.assertEqual(d.read(root,"a"),before)
 def test_live_pending_other_process_refuses(self):
  root=self.make()
  # A real child commits reservation, then waits on stdin before publication.
  # All state is generated and exclusive; no frozen panel used.
  code="""import durable as d,sys,pathlib
def barrier(fault,phase):
 if phase=='after-reserve':
  print('reserved',flush=True)
  sys.stdin.readline()
d.crash=barrier
r=d.run(pathlib.Path(sys.argv[1]),sys.argv[2],sys.argv[3],d.NODES,'a')
print(d.encode(r),flush=True)
"""
  process=subprocess.Popen([sys.executable,"-c",code,str(root),task,version],cwd=script.parent,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
  try:
   import select
   self.assertTrue(select.select([process.stdout],[],[],5)[0],"reservation barrier timed out")
   self.assertEqual(process.stdout.readline().strip(),"reserved")
   self.assertFalse(d.path(root,"a").exists())
   for node in ("a","b"):
    child=self.cli(root,node)
    self.assertEqual(child.returncode,0,child.stderr)
    r=json.loads(child.stdout);self.assertEqual((r["status"],r["attempts"],r["settled"]),("Unknown",1,0))
   self.assertFalse(d.path(root,"a").exists())
   process.stdin.write("\n");process.stdin.flush()
   rest,err=process.communicate(timeout=10)
   self.assertEqual(process.returncode,0,err)
   r=json.loads(rest);self.assertEqual((r["status"],r["attempts"],r["settled"]),("Verified",1,1))
   proof=d.read(root,"a");self.assertTrue(self.run_node(root)["reused"]);self.assertEqual(d.read(root,"a"),proof)
  finally:
   if process.poll() is None:process.kill();process.communicate()
 def test_wrong_version_task_grant_refuse_before_effect(self):
  root=self.make()
  for t,v,g,status in ((task,"v43",grant,"Incompatible"),("wrong",version,grant,"Blocked"),(task,version,("a","b"),"Blocked")):
   self.assertEqual(d.run(root,t,v,g,"a")["status"],status)
  self.assertEqual(d.inspect(root)["attempts"],0);self.assertFalse(d.path(root,"a").exists())
 def test_foreign_closed_journal_copy(self):
  a,b=self.make(),self.make();self.assertEqual(self.run_node(a)["status"],"Verified")
  # Copy A's actual bytes and journal into B without copying physical root.
  shutil.copyfile(d.path(a,"a"),d.path(b,"a"))
  shutil.copyfile(a/"execution.sqlite",b/"execution.sqlite")
  self.assertEqual(d.inspect(b)["status"],"Blocked")
  self.assertEqual(self.run_node(b)["status"],"Blocked")
  self.assertFalse(d.path(b,"b").exists())
 def test_missing_and_malformed_journal_not_reinitialized(self):
  root=self.make();self.assertEqual(self.run_node(root)["status"],"Verified")
  proof=d.read(root,"a");j=root/"execution.sqlite"
  j.unlink()
  self.assertEqual(d.inspect(root)["status"],"Blocked")
  self.assertEqual(self.run_node(root)["status"],"Blocked")
  self.assertFalse(j.exists())
  self.assertEqual(d.init(root,task,version,grant)["status"],"Blocked")
  j.write_bytes(b"not-a-sqlite-journal")
  self.assertEqual(d.inspect(root)["status"],"Blocked")
  self.assertEqual(self.run_node(root)["status"],"Blocked")
  self.assertEqual(d.read(root,"a"),proof)
 def test_same_size_time_source_mutation_and_same_bytes_pred_replacement(self):
  for node in ("source","a"):
   root=self.make();self.assertEqual(self.run_node(root)["status"],"Verified")
   path=d.path(root,node);finger,raw=d.read(root,node);st=path.stat()
   if node=="source":
    path.write_bytes(bytes([raw[0]^1])+raw[1:]);os.utime(path,ns=(st.st_atime_ns,st.st_mtime_ns))
   else:
    temp=root/"temp-replace";temp.write_bytes(raw);os.replace(temp,path)
    self.assertEqual(d.read(root,node)[0]["sha256"],finger["sha256"])
    self.assertNotEqual(d.read(root,node)[0]["ino"],finger["ino"])
   self.assertEqual(d.inspect(root)["status"],"Stale")
   self.assertEqual(self.run_node(root,"b")["status"],"Stale")
   self.assertFalse(d.path(root,"b").exists())
 def test_unmanaged_preexisting_output_no_reserve(self):
  root=self.make();d.path(root,"b").write_bytes(b"q"*32)
  self.assertEqual(self.run_node(root)["status"],"Stale")
  self.assertEqual(d.inspect(root)["attempts"],0)
  self.assertEqual(d.path(root,"b").read_bytes(),b"q"*32)
 def test_failed_publication_actual_bad_bytes_remains_reserved(self):
  root=self.make();fn=d.publish
  def bad(root,node,data):fn(root,node,bytes([data[0]^1])+data[1:])
  with patch.object(d,"publish",side_effect=bad):
   self.assertEqual(self.run_node(root)["status"],"Unknown")
  self.assertEqual((d.inspect(root)["status"],d.inspect(root)["settled"]),("Unknown",0))
  self.assertEqual(self.run_node(root)["status"],"Unknown")
 def test_transient_second_reuse_readback_not_promoted(self):
  root=self.make();self.assertEqual(self.run_node(root)["status"],"Verified")
  read=d.read;source_calls=0
  def transient(r,node):
   nonlocal source_calls
   if node=="source":
    source_calls+=1
    if source_calls==2:raise OSError("own synthetic independent readback failure")
   return read(r,node)
  with patch.object(d,"read",side_effect=transient):
   r=self.run_node(root)
  print("transient reuse result:",r.get("status"),r.get("workflow_status"),"source_reads",source_calls)
  self.assertFalse(r.get("status")=="Verified" and r.get("workflow_status") in ("Stale","Unknown"))
 def test_corrupt_settled_receipt_blocked_or_stale(self):
  root=self.make();self.assertEqual(self.run_node(root)["status"],"Verified")
  with sqlite3.connect(root/"execution.sqlite") as db:
   db.execute("UPDATE operations SET output='invalid-proof' WHERE node='a'")
  self.assertEqual(d.inspect(root)["status"],"Stale")
  self.assertEqual(self.run_node(root,"b")["status"],"Stale")
  self.assertFalse(d.path(root,"b").exists())
 def test_wal_and_full_checked(self):
  root=self.make();db=d.connect(root)
  try:
   self.assertEqual(db.execute("PRAGMA journal_mode").fetchone()[0],"wal")
   self.assertEqual(db.execute("PRAGMA synchronous").fetchone()[0],2)
  finally:db.close()
if __name__=="__main__":unittest.main(verbosity=2)
