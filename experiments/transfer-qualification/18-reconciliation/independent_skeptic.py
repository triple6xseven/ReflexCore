import os,pathlib,subprocess,sys,tempfile,unittest,sqlite3,shutil,json,select
from unittest.mock import patch
import reconcile as r
script=pathlib.Path(r.__file__).resolve()
class Controls(unittest.TestCase):
 def make(self,adapter="atomic",namespace="skeptic"):
  d=tempfile.TemporaryDirectory(prefix="own-reconcile-");self.addCleanup(d.cleanup)
  root=pathlib.Path(d.name)/"root";m=r.create(root,adapter,namespace); manifest=root.parent/"m.json";manifest.write_text(r.canonical(m))
  return root,m,manifest
 def cli(self,root,mf,phase):
  return subprocess.run([sys.executable,str(script),"act",str(root),str(mf),phase],capture_output=True,timeout=10)
 def rows(self,root):
  with sqlite3.connect(root/"state.db") as c:
   return tuple(tuple(c.execute("SELECT * FROM "+t).fetchall()) for t in ("reservation","effect","receipt"))
 def changed_manifest(self,m,**kw):
  m=dict(m,**kw);m["op"]="write:"+m["namespace"];m["sha"]=r.digest(r.payload(m));return m
 def test_changed_namespace_after_reserved_never_dispatch(self):
  root,m,mf=self.make()
  child=self.cli(root,mf,"after_reserve");self.assertEqual(child.returncode,73,child.stderr)
  self.assertEqual(r.inspect(root,m),"NoCommittedEffect")
  old=self.rows(root)
  foreign=self.changed_manifest(m,namespace="alien")
  try:r.act(root,foreign,"normal")
  except (ValueError,TypeError,sqlite3.Error,OSError):pass
  new=self.rows(root)
  print("foreign manifest effect counts before/after",len(old[1]),len(new[1]),"reservation rows",len(new[0]))
  self.assertEqual(old,new)
 def test_changed_adapter_before_first_effect_fails(self):
  root,m,mf=self.make("atomic");old=self.rows(root)
  try:r.act(root,self.changed_manifest(m,adapter="file"),"normal")
  except (ValueError,TypeError,sqlite3.Error,OSError):pass
  self.assertEqual(self.rows(root),old)
  self.assertFalse((root/"effect.bin").exists())
 def test_two_live_readers_no_retry_atomic_and_file(self):
  for adapter in ("atomic","file"):
   root,m,mf=self.make(adapter)
   code="""import reconcile as r,sys,pathlib,json
def gate(phase,boundary):
 if boundary=='after_receipt':
  print('pending',flush=True)
  sys.stdin.readline()
r.exit_at=gate
r.act(pathlib.Path(sys.argv[1]),json.loads(pathlib.Path(sys.argv[2]).read_text()),'normal')
print('done',flush=True)
"""
   child=subprocess.Popen([sys.executable,"-c",code,str(root),str(mf)],cwd=script.parent,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
   try:
    self.assertTrue(select.select([child.stdout],[],[],5)[0],"writer barrier timed out")
    self.assertEqual(child.stdout.readline().strip(),"pending")
    rows=self.rows(root)
    self.assertEqual((len(rows[0]),len(rows[1]),len(rows[2])),(1,0,0))
    wanted="NoCommittedEffect" if adapter=="atomic" else "Unknown"
    for _ in range(2):
     p=subprocess.run([sys.executable,str(script),"inspect",str(root),str(mf)],capture_output=True,text=True,timeout=5)
     self.assertEqual(p.stdout.strip(),wanted)
    self.assertEqual(self.rows(root),rows)
    # Competing same-op dispatch is blocked by durable uniqueness. It may
    # wait on the writer and time out while the writer is alive.
    duplicate=self.cli(root,mf,"normal")
    self.assertNotEqual(duplicate.returncode,0)
    self.assertEqual(self.rows(root),rows)
    child.stdin.write("\n");child.stdin.flush()
    out,err=child.communicate(timeout=10)
    self.assertEqual(child.returncode,0,err)
    self.assertEqual(r.inspect(root,m),"Verified")
    self.assertEqual(len(self.rows(root)[2]),1)
   finally:
    if child.poll() is None:child.kill();child.communicate()
 def test_atomic_real_after_receipt_rollback_and_no_replay(self):
  root,m,mf=self.make()
  child=self.cli(root,mf,"after_receipt")
  self.assertEqual(child.returncode,73,child.stderr)
  self.assertEqual(r.inspect(root,m),"NoCommittedEffect")
  rows=self.rows(root);self.assertEqual((len(rows[0]),len(rows[1]),len(rows[2])),(1,0,0))
  self.assertNotEqual(self.cli(root,mf,"normal").returncode,0)
  self.assertEqual(self.rows(root),rows)
 def test_file_real_after_effect_unknown_even_actual_bytes_match(self):
  root,m,mf=self.make("file")
  child=self.cli(root,mf,"after_effect")
  self.assertEqual(child.returncode,73,child.stderr)
  self.assertEqual((root/"effect.bin").read_bytes(),r.payload(m))
  self.assertEqual(r.inspect(root,m),"Unknown")
  old=self.rows(root);proof=r.file_evidence(root)
  self.assertNotEqual(self.cli(root,mf,"normal").returncode,0)
  self.assertEqual(self.rows(root),old);self.assertEqual(r.file_evidence(root),proof)
 def test_atomic_post_commit_verified_no_new_dispatch(self):
  root,m,mf=self.make()
  child=self.cli(root,mf,"after_commit")
  self.assertEqual(child.returncode,73,child.stderr)
  old=self.rows(root)
  self.assertEqual(r.inspect(root,m),"Verified")
  self.assertEqual((len(old[0]),len(old[1]),len(old[2])),(1,1,1))
  self.assertNotEqual(self.cli(root,mf,"normal").returncode,0)
  self.assertEqual(self.rows(root),old)
 def test_stale_second_file_readback_rejected(self):
  root,m,mf=self.make("file");r.act(root,m,"normal")
  fn=r.file_evidence;calls=0
  def changed(root):
   nonlocal calls
   calls+=1
   if calls==2:
    p=root/"effect.bin";raw=p.read_bytes()
    p.write_bytes(bytes([raw[0]^1])+raw[1:])
   return fn(root)
  with patch.object(r,"file_evidence",side_effect=changed):
   self.assertEqual(r.inspect(root,m),"Unknown")
  self.assertEqual(calls,2)
 def test_db_copied_same_root_and_missing_fail_closed(self):
  root,m,mf=self.make();r.act(root,m,"normal")
  p=root/"state.db";old=root/"old.db";p.rename(old);shutil.copyfile(old,p)
  self.assertEqual(r.inspect(root,m),"Unknown")
  p.unlink();self.assertEqual(r.inspect(root,m),"Unknown");self.assertFalse(p.exists())
 def test_unrelated_db_effect_invalidates_receipt(self):
  root,m,mf=self.make();r.act(root,m,"normal")
  with sqlite3.connect(root/"state.db") as c:
   c.execute("INSERT INTO effect VALUES (?,?)",("foreign",b"unknown"))
  self.assertEqual(r.inspect(root,m),"Unknown")
 def test_receipt_identity_and_exact_content(self):
  root,m,mf=self.make();r.act(root,m,"normal")
  with sqlite3.connect(root/"state.db") as c:
   c.execute("UPDATE receipt SET binding=?",("{}",))
  self.assertEqual(r.inspect(root,m),"Unknown")
if __name__=="__main__":unittest.main(verbosity=2)
