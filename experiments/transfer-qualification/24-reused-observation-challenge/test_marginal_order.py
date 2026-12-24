"""Independent finite-state checks against a set-based, stepwise reference."""
from fractions import Fraction
from itertools import product, permutations
import unittest
import marginal_order as m

G=[(),(),(),(),(),(0,1,2),(3,),(3,)]
W=(5,3,3); ALL=tuple(permutations((5,6,7)))
B=[False]*8; OBS=((0,False),(3,False))
def close(g,i):
    a={i}
    for node in range(i,-1,-1):
        if node in a:a.update(g[node])
    return a
def actual(g,w,cap,state,o):
    found={i for i in range(8) if state[i]};repairs=0;opened=set()
    for goal in o:
        required=close(g,goal);opened.update(required)
        absent=sorted(required - found)
        if repairs+len(absent)<=cap:
            for j in absent:
                assert set(g[j])<=found
                found.add(j);repairs+=1
    gain=sum(v for i,v in enumerate(w,5) if close(g,i)<=found)
    return Fraction(gain,sum(w))-Fraction(repairs,4*cap)-Fraction(len(opened),32)
def distribution(g,prior,obs):
    obs=dict(obs)
    # Deliberately include wholly irrelevant bits; integration must cancel them.
    unknown=[i for i in range(8) if i not in obs]
    for values in product((False,True),repeat=len(unknown)):
        p=Fraction(1);state=prior.copy()
        for i,v in zip(unknown,values):
            state[i]=v;p*=Fraction(3 if prior[i]==v else 1,4)
        for i,v in obs.items():state[i]=v
        yield state,p
class Comparator(unittest.TestCase):
    def test_exact_independent_distribution(self):
        for g,c in ((G,3),([(),(),(0,1),(2,),(),(3,),(0,4),(1,4)],2)):
            for obs in ((),((0,True),(1,False))):
                prior=[False,True,True,False,False,False,True,False]
                want={o:Fraction(0) for o in ALL};mass=0
                for state,q in distribution(g,prior,obs):
                    mass+=q
                    for o in ALL:want[o]+=q*actual(g,W,c,state,o)
                self.assertEqual(mass,1)
                got=m.scores(g,W,c,prior,obs)
                self.assertEqual(want,{o:Fraction(*v) for o,v in got.items()})
    def test_imputation_and_probe_cache_account(self):
        # All true, no work except each distinct scoped node once despite 2 observations.
        prior=[True]*8;obs=((0,True),(3,True))
        for o,(num,den) in m.scores(G,W,3,prior,obs,impute_only=True).items():
            self.assertEqual(Fraction(num,den),1-Fraction(7,32));self.assertNotEqual(Fraction(num,den),1-Fraction(9,32))
    def test_marginal_not_plug_in(self):
        a,b=m.pick_imputed(G,W,3,B,OBS),m.pick_order(G,W,3,B,OBS)
        self.assertEqual(a,(5,6,7));self.assertEqual(b,(6,5,7))
        r=m.scores(G,W,3,B,OBS)
        self.assertEqual(Fraction(*r[b])-Fraction(*r[a]),Fraction(1215,22528))
    def test_ties_are_stable(self):
        g=[() for _ in range(8)];w=(1,1,1)
        self.assertEqual(m.pick_order(g,w,8,B,()),ALL[0])
    def test_observed_bit_replaces_prior(self):
        flip=B.copy();flip[0]=flip[3]=True
        self.assertEqual(m.scores(G,W,3,B,OBS),m.scores(G,W,3,flip,OBS))
    def test_irrelevant_bit_has_no_effect(self):
        flip=B.copy();flip[4]=True
        self.assertEqual(m.scores(G,W,3,B,OBS),m.scores(G,W,3,flip,OBS))
    def test_conditional_vs_hindsight(self):
        correct=max(Fraction(*v) for v in m.scores(G,W,3,B,OBS).values())
        hindsight=sum(q*max(actual(G,W,3,state,o) for o in ALL) for state,q in distribution(G,B,OBS))
        self.assertGreater(hindsight,correct)
    def test_reject_bad_observations(self):
        for obs in [[(3,False)],[(0,True),(0,True)],[(0,1),(3,True)],[(0,True),(4,False)],[(False,False),(1,False)]]:
            with self.assertRaises(ValueError):m.scores(G,W,3,B,obs)
    def test_outside_graph_or_duplicate_edge_rejected(self):
        for bad in ((6,),(1,1)):
            g=list(G);g[5]=bad
            with self.assertRaises(ValueError):m.pick_order(g,W,3,B,OBS)
    def test_observations_order_does_not_change_action(self):
        self.assertEqual(m.pick_order(G,W,3,B,OBS),m.pick_order(G,W,3,B,OBS[::-1]))
if __name__=='__main__':unittest.main()
