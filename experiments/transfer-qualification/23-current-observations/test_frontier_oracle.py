import os
import unittest
from itertools import product
from pathlib import Path
from frontier_oracle import estimates, estimated_orders, pick_order, ORDERS

GRAPH = [(),(),(),(),(),(0,1),(0,2),(1,3)]
W = [4,3,2]
ZERO = [False]*8


def slow(graph,weights,cap,state,order):
    """Independent set/worklist implementation; tracks actual visits, not scope formula."""
    def closure(node):
        found=set();remain=[node]
        while remain:
            n=remain.pop()
            if n not in found:
                found.add(n)
                remain.extend(graph[n])
        return found
    now=list(state);seen=set();writes=0
    for goal in order:
        dep=closure(goal);seen|=dep
        needed=[i for i in sorted(dep) if not now[i]]
        if writes+len(needed)<=cap:
            for i in needed:
                assert all(now[p] for p in graph[i])
                now[i]=True
            writes+=len(needed)
    weight=sum(weights[g-5] for g in (5,6,7) if all(now[i] for i in closure(g)))/sum(weights)
    return weight,writes,len(seen)


class EstimatorTests(unittest.TestCase):
    def test_reference(self):
        for state in product((False,True),repeat=8):
            for cap in (1,3,5,8):
                table=estimates(GRAPH,W,cap,state,[])
                for o,r in table.items():
                    weight,writes,reads=slow(GRAPH,W,cap,state,o)
                    self.assertEqual((r["weighted_complete"],r["writes"],r["probes"]),(weight,writes,reads))
                    self.assertAlmostEqual(r["utility"],weight-writes/(4*cap)-reads/32)
    def test_observation_cost(self):
        no=estimates(GRAPH,W,3,ZERO,[]);yes=estimates(GRAPH,W,3,ZERO,{0:False,1:False})
        for o in ORDERS:
            self.assertEqual(yes[o]["observation_probes"],2)
            self.assertAlmostEqual(no[o]["utility"]-yes[o]["utility"],2/32)
            self.assertEqual(no[o]["probes"],yes[o]["probes"])
    def test_update_changes_choice(self):
        prior=[True,False,True,False,False,False,False,True]
        obs=[(2,False),(5,True)];now=[True,False,False,False,False,True,False,True]
        self.assertEqual(pick_order(GRAPH,W,2,prior,[]),(6,5,7))
        self.assertEqual(pick_order(GRAPH,W,2,prior,obs),(5,6,7))
        reality=estimated_orders(GRAPH,W,2,now,[])
        self.assertAlmostEqual(reality[(5,6,7)]-reality[(6,5,7)],1/3)
    def test_partial_is_not_omniscient(self):
        opt=[]
        for node3 in (False,True):
            true=[False,False,False,node3,False,False,True,True]
            self.assertEqual((true[0],true[1]),(False,False))
            scores=estimated_orders(GRAPH,W,2,true,[])
            opt.append({o for o in ORDERS if scores[o]==max(scores.values())})
        self.assertFalse(opt[0]&opt[1])
    def test_malformed_observations(self):
        for obs in ([(0,True)],[(1,False)]*2,[(4,False),(1,True)],[(True,True),(2,False)],[(0,1),(1,False)]):
            with self.assertRaises(ValueError):estimates(GRAPH,W,2,ZERO,obs)
    def test_invalid_graph_and_weights(self):
        for args in (([()]*7,W,3,ZERO,[]),([(),(1,)]+GRAPH[2:],W,3,ZERO,[]),(GRAPH,(0,1,1),2,ZERO,[]),(GRAPH,W,True,ZERO,[]),(GRAPH,W,2,[0]*8,[])):
            with self.assertRaises(ValueError):estimates(*args)
    def test_tie(self):
        self.assertEqual(pick_order(GRAPH,W,2,[True]*8,[]),(5,6,7))
    def test_mutation_free(self):
        prior=ZERO.copy();counts=estimates(GRAPH,W,2,prior,[(1,True),(0,True)])
        self.assertEqual(prior,ZERO)
        self.assertEqual(counts,estimates(GRAPH,W,2,prior,[(0,True),(1,True)]))

if __name__=="__main__":unittest.main()
