import copy,tempfile,unittest
from pathlib import Path
import policy as p
class Test(unittest.TestCase):
 def test_bounds_cancel(self):
  r=dict(verified=False,refresh_cost=.3,baseline_cost=.1)
  self.assertEqual(p.bounds(r,True,True),(0,0));self.assertAlmostEqual(p.bounds(r,True,False)[0],-1.2)
  self.assertAlmostEqual(p.bounds(r,False,True)[0],-.8)
 def test_shape(self):
  x=[i/8 for i in range(8)]; self.assertEqual(len(p.basis(x)),13)
  self.assertEqual(p.basis(x)[9:], [x[1]*x[2],x[2]*x[6],x[3]*x[7],x[6]*x[7]])
  self.assertEqual(p.outputs([[100]*13,[0]*13],x),(1,0))
 def test_exact_threshold(self):
  c=dict(w0=[.5]+[0]*12,w1=[.1]+[0]*12,residual=.15,margin=.25)
  self.assertFalse(p.sel(c,[0]*8));c["margin"]=.24;self.assertTrue(p.sel(c,[0]*8));c["margin"]=None;self.assertFalse(p.sel(c,[0]*8))
 def test_unknown_not_trainable(self):
  with self.assertRaises(ValueError):p.fit([dict(verified=False,admissible=True)])
 def test_missing_evidence(self):
  c=p.config([[0]*13,[0]*13],[dict(verified=False,admissible=False,features=[0]*8)],True)
  self.assertIsNone(c["margin"])
 def test_features(self):
  for val in [True,None,float("inf"),-0.1,1.1]:
   with self.assertRaises(ValueError): p.features(dict(features=[val]*8))
 def test_tied_utility_does_not_override(self):
  r=dict(verified=True,admissible=True,features=[0]*8,baseline_completed=1,refresh_completed=1,baseline_cost=0,refresh_cost=0)
  c=p.config([[1]+[0]*12,[0]*13],[r],False)
  self.assertFalse(p.sel(c,r["features"]));self.assertFalse(p.fixed(p.rules([r]),r["features"]))
 def test_no_treatment_when_inadmissible(self):
  bad=dict(verified=True,admissible=False,features=[1]*8,baseline_completed=0,refresh_completed=1,baseline_cost=0,refresh_cost=0)
  self.assertEqual(p.score_thr([bad],lambda x:True),(0,0))
 def test_honest_seed_ci(self):
  rows=[dict(verified=False,baseline_cost=0.,refresh_cost=.125,choices=dict(a=True,b=False))]
  out=p.compare(rows,'a','b',[[0],[0]])
  self.assertEqual(out['unresolved_differences'],1);self.assertEqual(out['paired_bootstrap_95'],[-1.125,.875])
