import copy,tempfile,unittest
from pathlib import Path
import policy as p
def row(**kw):
 r=dict(id="file:0",split="train",features=[.1,.2,.3,.4,.5,.6,.7,.8],costs=[1,2,2,3],eligible=[True,True],settled=False,budget=4)
 r.update(kw);return r
def labeled(**kw):
 r=row(**kw)
 r["results"]={pl:dict(completed=pl=="abcd",cost=0,trace=[],verified=True) for pl in p.PLANS}
 return r
class Contract(unittest.TestCase):
 def test_shape_and_roles(self):
  r=row(budget=7);b=p.basis(r,"dcba")
  self.assertEqual(len(b),25);self.assertEqual(b[1:9],[.5,.6,.7,.8,.1,.2,.3,.4])
  self.assertEqual(b[9:13],[1.,2/3,2/3,1/3]);self.assertEqual(b[14:19],[0.,0.,1.,1.,0.])
  self.assertEqual(b[19:21],[5/8,3/8])
 def test_gate_settled_or_no_affordable(self):
  self.assertEqual(p.choices(row(settled=True)),["none"])
  self.assertEqual(p.choices(row(eligible=[False,True])),["none"])
  self.assertEqual(p.choices(row()),["abcd","abdc","bacd","badc","none"])
  self.assertEqual(p.rule(row(settled=True),p.CHEAP),"none")
 def test_prediction_bounds(self):
  r=row();self.assertEqual(p.outputs([[100]*25,[100]*25],r,"abcd"),(1.,.5))
  self.assertEqual(p.outputs([[-100]*25,[-100]*25],r,"abcd"),(0.,0.))
 def test_unknown_partial_interval(self):
  r=labeled();r["results"]["none"]={"completed":None,"verified":False,"cost":0}
  r["results"]["abcd"]={"completed":True,"verified":True,"cost":2}
  self.assertEqual(p.interval(r,"abcd","none"),(-.25,.75))
  self.assertEqual(p.interval(r,"none","none"),(0.,0.))
 def test_rule_respects_whole_pair_budget(self):
  self.assertEqual(p.rule(row(),p.CHEAP),"abcd")
  self.assertEqual(p.rule(row(costs=[3,3,1,1]),p.CHEAP),"cdab")
 def test_threshold_strict(self):
  r=row();w=[[0.]*25,[0.]*25];w[0][0]=.5
  g=dict(rule=p.NEVER,residual=.25,margin=.25)
  self.assertEqual(p.conservative(w,r,g),"none")
  g["margin"]=.24
  self.assertNotEqual(p.conservative(w,r,g),"none")
 def test_unauthorized_trace_rejected(self):
  r=labeled();r["results"]["cdab"]={"completed":False,"verified":True,"cost":2,"trace":["c"]}
  with self.assertRaisesRegex(ValueError,"unaffordable"):p.labels(r)
 def test_early_failure_fallback_charged(self):
  r=labeled(budget=7);r["results"]["abcd"]={"completed":True,"verified":True,"cost":6,"trace":["a","c","d"]}
  self.assertEqual(p.labels(r)["abcd"]["cost"],6)
 def test_none_trace_rejected(self):
  r=labeled();r["results"]["none"]={"completed":False,"verified":True,"cost":1,"trace":["a"]}
  with self.assertRaisesRegex(ValueError,"empty"):p.labels(r)
 def test_unknown_excluded_fit(self):
  r=labeled();bad=copy.deepcopy(r)
  for v in bad["results"].values():v["verified"]=False;v["completed"]=None
  self.assertEqual(p.fit([r]),p.fit([r,bad]))
 def test_unknown_completion_not_false(self):
  r=labeled();r["results"]["none"]={"completed":False,"verified":False,"cost":0,"trace":[]}
  with self.assertRaisesRegex(ValueError,"unknown"):p.labels(r)
if __name__=="__main__":unittest.main()
