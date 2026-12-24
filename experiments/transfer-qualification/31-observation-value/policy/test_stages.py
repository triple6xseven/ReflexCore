"""Post-freeze metamorphic tests: never used to choose a model or threshold."""
import json, tempfile, unittest
from pathlib import Path
import policy as p

class Stages(unittest.TestCase):
 def inputs(self, dom, negate=False):
  for i in range(320):
   split="train" if i<128 else "calibration" if i<192 else "eval"
   x=[((i//3+j*13)%31)/30 for j in range(8)]
   missing=i%17==0
   # Deliberately invert every evaluation outcome but keep every observable fixed.
   value=(x[1]>.6)^(split=="eval" and negate)
   yield dict(id=f"{dom}:{i}",split=split,features=x,admissible=i%7!=0,verified=not missing,
      baseline_completed=None if missing else .5,
      refresh_completed=None if missing else float(value),
      baseline_cost=.0625, refresh_cost=.09375)
 def pair(self,root,negate):
  root.mkdir()
  for dom in p.DOMS:
   (root/dom).write_bytes(b"".join(p.enc(r) for r in self.inputs(dom,negate)))
  out=root/"output";p.stage(out,root/"file",root/"sql");p.train(out);p.predict(out)
  return out
 def test_future_outcomes_cannot_change_predictions(self):
  with tempfile.TemporaryDirectory() as t:
   path=Path(t);d0=self.pair(path/"pos",False);d1=self.pair(path/"neg",True)
   for artifact in ("dev","blind","models","decisions"):
    self.assertEqual(p.sha(d0/(artifact+".json")),p.sha(d1/(artifact+".json")),artifact)
   self.assertNotEqual(p.sha(d0/"sealed.json"),p.sha(d1/"sealed.json"))
 def test_post_freeze_changes_rejected(self):
  with tempfile.TemporaryDirectory() as t:
   out=self.pair(Path(t)/"p",False)
   (out/"sealed.json").write_bytes((out/"sealed.json").read_bytes()+b" ")
   with self.assertRaisesRegex(ValueError,"post-freeze"):p.score(out)
 def test_blind_schema_is_closed(self):
  with tempfile.TemporaryDirectory() as t:
   out=self.pair(Path(t)/"p",False);v=p.get(out/"blind.json")
   v["sql"][0]["refresh_completed"]=42;p.put(out/"blind.json",v)
   with self.assertRaisesRegex(ValueError,"unapproved"):p.predict(out)
 def test_no_unknown_row_learns_hidden_completion(self):
  r=dict(verified=True,admissible=True,features=[.4]*8,baseline_completed=.5, refresh_completed=1.,baseline_cost=.25, refresh_cost=.4)
  hidden=dict(r,verified=False,baseline_completed=None, refresh_completed=None)
  self.assertEqual(p.fit([r]),p.fit([r,hidden]))
