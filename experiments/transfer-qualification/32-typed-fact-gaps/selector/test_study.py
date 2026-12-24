import itertools, unittest
import study as s
def q(i,scope,cost):return s.Query(i,frozenset(scope),cost)
def simple(deps,facts,queries):
 return s.View(tuple(map(tuple,deps)),tuple(map(frozenset,facts)),tuple(queries))

class Exact(unittest.TestCase):
 def test_two_provider_partial_evidence(self):
  # A high-confidence positive from one owner cannot bind the other.
  self.assertEqual(s.leaf_status({0,1},{0:s.T}),s.P)
  self.assertEqual(s.leaf_status({0,1},{0:s.T,1:s.F}),s.C)
  self.assertEqual(s.leaf_status({0,1},{0:s.T,1:s.U}),s.U)
  self.assertEqual(s.leaf_status({0,1},{0:s.T,1:s.T}),s.T)
 def test_early_conflict_and_missing_not_false(self):
  self.assertEqual(s.leaf_status({0,1,2},{0:s.T,1:s.F}),s.C)
  self.assertEqual(s.certificate(((0,),),(s.C,)),s.REFUSE)
  self.assertEqual(s.certificate(((0,),),(s.U,)),s.REFUSE)
  self.assertEqual(s.certificate(((0,),),(s.F,)),s.NO)
 def test_or_can_prove_true_despite_conflict(self):
  self.assertEqual(s.certificate(((0,),(1,)),(s.C,s.T)),s.YES)
  self.assertEqual(s.certificate(((0,1),),(s.C,s.F)),s.NO)
 def test_empty_goals(self):
  self.assertEqual(s.certificate((),()),s.NO)
  self.assertEqual(s.certificate(((),),()),s.YES)
 def test_monotone_completion_oracle(self):
  # Exhaust every subset of reports across 3 records/2 aliased facts
  # and all 4^3 canonical source states for multiple goal graphs.
  tested=0
  for vals in itertools.product((s.T,s.F,s.U,s.C),repeat=3):
   truth=dict(enumerate(vals))
   for deps in [((0,),),((0,1),),((0,),(1,)),((0,),(0,1)),((),)]:
    v=simple(deps,({0,1},{1,2}),(q("full",{0,1,2},7),))
    expected=s.oracle(v,truth)
    for mask in range(8):
     ev={i:truth[i] for i in truth if mask&(1<<i)};ans=s.certificate(v.deps,s.state(v,ev))
     self.assertIn(ans,(None,expected))
     tested+=1
  self.assertEqual(tested,2560)
 def test_marginal_overlap_greedy_counterexample(self):
  # Five records, three required T facts; two overlapping broad reads cover
  # one needed record and both decoys. Raw scope ratio is tempted by overlap.
  facts=[{i} for i in range(5)]
  v=simple(((0,1,2),),facts,[q(f"point:{i:02}",{i},3) for i in range(5)]+
       [q("group:0",{0,3,4},5),q("group:1",{1,3,4},5),q("full",range(5),9)])
  t={i:s.T for i in range(5)}
  raw=s.run(v,t,10,"raw_overlap");new=s.run(v,t,10,"adaptive")
  self.assertEqual(raw["answer"],s.BUDGET);self.assertEqual(raw["trace"],["group:0","group:1"])
  self.assertEqual(raw["duplicate_records"],2);self.assertEqual(new["answer"],s.YES)
  self.assertEqual(new["work"],9)
 def test_relevance_eliminates_subsumed(self):
  v=simple(((0,),(0,1),(2,3)),[{i} for i in range(4)],[])
  self.assertEqual(s.relevant(v,(s.P,s.P,s.F,s.P)),{0})
 def test_reserve_witness_survives_greedy_recompute(self):
  v=simple(((0,1,2),),({0},{1},{2}),[q("a",{0},1),q("b",{1,2},3),q("c",{1},2),q("d",{2},2)])
  prior=(v.queries[0],v.queries[1]);rem={1,2}
  self.assertEqual(s.preserve(rem,prior,{"a"}),(v.queries[1],))
  self.assertEqual(s.cost(s.best_cover(v,rem,{"a"},prior)),3)
 def test_zero_budget_never_answers_unknown(self):
  v=simple(((0,),),[{0}],[q("point:00",{0},3),q("full",{0},5)])
  self.assertEqual(s.run(v,{0:s.F},0,"adaptive")["answer"],s.BUDGET)
 def test_no_scope_inflation_duplicate_or_overspend(self):
  v,t=s.generate(4);r=s.Reader(v,t,0)
  with self.assertRaises(ValueError):r.query(v.queries[0])
  r=s.Reader(v,t,v.queries[0].cost*2);r.query(v.queries[0])
  with self.assertRaises(ValueError):r.query(v.queries[0])
 def test_generated_dev(self):
  cases,report=s.panel(0,64)
  self.assertEqual(report["plan"]["adaptive"]["certified"],64)
  self.assertEqual(report["full"]["adaptive"]["certified"],64)
  self.assertLess(report["plan"]["adaptive"]["work"],report["plan"]["fixed"]["work"])
if __name__=="__main__":unittest.main()
