"""Post-freeze metamorphic split-boundary/tamper tests. Not policy tuning."""
import json,tempfile,unittest
from pathlib import Path
import policy as p
class Phases(unittest.TestCase):
 def inputs(self,dom,invert):
  for i in range(200):
   split="train" if i<80 else "calibration" if i<120 else "eval"
   x=[((i+j*13)%31)/30 for j in range(8)]
   for b in (4,7):
    results={}
    for plan in p.PLANS:
     value=plan!="none" and ((i%3)==0 or plan[0] in "ab")
     if invert and split=="eval":value=not value
     results[plan]=dict(completed=bool(value),cost=0 if plan=="none" else 2,trace=[] if plan=="none" else list(plan[:2]),verified=True)
    yield dict(id=f"{dom}:{i}",split=split,features=x,costs=[1]*4,eligible=[True,True],settled=False,budget=b,results=results)
 def dataset(self,root,invert):
  root.mkdir()
  for dom in p.DOMS:
   (root/dom).write_bytes(b"".join(p.enc(r) for r in self.inputs(dom,invert)))
  d=root/"output";p.stage(d,root/"file",root/"sql")
  return d
 def test_future_labels_cannot_change_predictions_and_frozen_tampering(self):
  with tempfile.TemporaryDirectory() as t:
   path=Path(t);d0=self.dataset(path/"orig",False);d1=self.dataset(path/"inverted",True)
   for d in (d0,d1):p.train(d);p.predict(d)
   for f in ("dev","blind","models","decisions"):self.assertEqual(p.sha(d0/(f+".json")),p.sha(d1/(f+".json")),f)
   self.assertNotEqual(p.sha(d0/"sealed.json"),p.sha(d1/"sealed.json"))
   v=p.get(d0/"sealed.json");v["file"][0]["results"]["none"]["completed"]=True;p.put(d0/"sealed.json",v)
   with self.assertRaisesRegex(ValueError,"post-freeze"):p.score(d0)
 def test_blind_schema_is_closed(self):
  with tempfile.TemporaryDirectory() as t:
   d=self.dataset(Path(t)/"p",False);p.train(d)
   v=p.get(d/"blind.json");v["sql"][0]["results"]={"leaky":True};p.put(d/"blind.json",v)
   with self.assertRaisesRegex(ValueError,"unapproved"):p.predict(d)
 def test_group_split_must_be_whole_episode(self):
  with tempfile.TemporaryDirectory() as t:
   path=Path(t);f=path/"f";s=path/"s"
   rr=list(self.inputs("file",False));rr[1]["split"]="eval"
   f.write_bytes(b"".join(p.enc(r) for r in rr));s.write_bytes(b"".join(p.enc(r) for r in self.inputs("sql",False)))
   with self.assertRaisesRegex(ValueError,"episode observable"):p.stage(path/"out",f,s)
if __name__=="__main__":unittest.main()
