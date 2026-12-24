"""Finite mathematics and negative controls; no effect execution."""
from collections import defaultdict
import hashlib, importlib.util, itertools, json, math, os, pathlib, random, sys
import unittest
import residual_ranker as m

G=[(),(),(0,1),(2,),(),(0,3),(1,4),(2,4)]
W=(5,3,3);P=[False,True,False,True,False,False,True,False]
OBS=((0,True),(4,False));O1=(5,6,7);O2=(6,7,5)
Z=[0.0]*22
def unit(i,value=1.0):
    x=Z.copy();x[i]=value;return x
def material(order,obs=OBS):
    return m.features(G,W,3,P,obs,order)
def pairs(delta=0):
    return [m.pair(material(O1),material(O2),delta,0,.4,.1),
            m.pair(material(O1),material((7,6,5)),0,.3,.2,.3),
            m.pair(material(O2),material((7,6,5)),.2,.3,.1,-.3)]
def closure(g,n):
    s={n}
    while True:
        t=s.union(*(set(g[i]) for i in s))
        if s==t:return s
        s=t
def hash_model(model):
    return hashlib.sha256(json.dumps(model,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()

class FeatureTests(unittest.TestCase):
    def test_exact_thirteen_and_nine_controls(self):
        for o in m.ORDERS:
            out=material(o)
            self.assertEqual(len(out),22);self.assertEqual(out[0],3/8)
            mixed=P.copy()
            for i,b in OBS:mixed[i]=b
            cl=[closure(G,g) for g in o];ws=[W[g-5] for g in o]
            old=[3/8]+[w/sum(ws) for w in ws]+[len(c)/8 for c in cl]+[sum(not mixed[i] for i in c)/8 for c in cl]+[len(cl[i]&cl[j])/8 for i,j in ((0,1),(0,2),(1,2))]
            self.assertEqual(list(out[:13]),old)
            self.assertEqual(out[13:16],tuple(len(c&{0,4})/8 for c in cl))
            self.assertEqual(out[16:19],tuple(len(c&{4})/8 for c in cl))
            self.assertEqual(out[19:22],tuple(len(c&{0})/8 for c in cl))
    def test_unobserved_and_zero_observation_semantics(self):
        out=material(O1,())
        self.assertEqual(out[13:],tuple([0.0]*9))
        # Same mixed mask, but prior-v-current disagreement remains explicit.
        orig=material(O1)
        p=P.copy();p[0]=True
        other=m.features(G,W,3,p,OBS,O1)
        self.assertEqual(orig[:19],other[:19]);self.assertNotEqual(orig[19:],other[19:])
    def test_feature_rejects_malformed(self):
        for obs in ([[0,True]],[(0,True),(0,True)],[(0,0),(1,True)],[(True,False),(0,True)]):
            with self.assertRaises(ValueError):material(O1,obs)
        with self.assertRaises(ValueError):m.features(G,W,3,P,OBS,(5,5,7))
        with self.assertRaises(ValueError):m.features(G,W,True,P,OBS,O1)
        g=list(G);g[3]=(3,)
        with self.assertRaises(ValueError):m.features(g,W,3,P,OBS,O1)
        g=[(),(),(),(),(),(0,),(1,),(1,)]
        with self.assertRaises(ValueError):m.features(g,W,3,P,OBS,O1)  # 4 unscoped

class RankingTests(unittest.TestCase):
    def test_gradient_exact_one_axis(self):
        # One axis; independent recurrence solves the full 20-step equation.
        row=m.pair(unit(2),Z,.25,0,.5,0)
        residual,scratch=m.fit([row])
        decay=1-2*m.LR*(1+m.L2)
        closed=lambda target:(target/(1+m.L2))*(1-decay**m.EPOCHS)
        self.assertAlmostEqual(residual['coefficients'][2],closed(.25),places=14)
        self.assertAlmostEqual(scratch['coefficients'][2],closed(.5),places=14)
        self.assertEqual(residual['steps'],20);self.assertEqual(scratch['steps'],20)
        self.assertEqual(residual['coefficients'][:2],Z[:2]);self.assertEqual(sum(abs(v) for i,v in enumerate(residual['coefficients']) if i!=2),0)
    def test_exact_schedule_and_l2_updates(self):
        ex=pairs(.15)
        train1,train2=m.fit(ex)
        rng=random.Random(25024);w=[[0.0]*22,[0.0]*22]
        for _ in range(20):
            indices=list(range(len(ex)));rng.shuffle(indices)
            for i in indices:
                x,b,y=ex[i]
                for ar,base in enumerate((b,0)):
                    pre=w[ar];pred=math.fsum(t*p for t,p in zip(pre,x))+base
                    w[ar]=[t-.02*(2*(pred-y)*p+.002*t) for t,p in zip(pre,x)]
        self.assertEqual(train1['coefficients'],w[0]);self.assertEqual(train2['coefficients'],w[1])
        self.assertEqual(train1['steps'],train2['steps']);self.assertEqual(train1['steps'],3*20)
    def test_pair_orientation_symmetry(self):
        ex=pairs(.15);ref=tuple(hash_model(x) for x in m.fit(ex))
        rev=[(tuple(-t for t in dx),-b,-y) for dx,b,y in ex]
        result=tuple(hash_model(x) for x in m.fit(rev))
        # float signed zero representations can differ; require exact value equality.
        self.assertEqual(m.fit(ex),m.fit(rev))
    def test_scratch_independent_of_frozen_offset(self):
        a,b=m.fit(pairs(0));c,d=m.fit(pairs(.5))
        self.assertEqual(b,d);self.assertNotEqual(a,c)
        self.assertEqual(m.score(b,material(O1),.2),m.score(d,material(O1),999))
        self.assertAlmostEqual(m.score(a,material(O1),1)-m.score(a,material(O1),0),1)
    def test_case_offset_cancelled(self):
        a=m.pair(material(O1),material(O2),.2,.1,.4,.1)
        b=m.pair(material(O1),material(O2),.4,.3,.6,.3)
        for x,y in zip(a,b):
            if type(x)==tuple:self.assertEqual(x,y)
            else:self.assertAlmostEqual(x,y)
    def test_identical_feature_no_equivalent_label_learning(self):
        # Equal phi gives zero gradient for pairwise label, no spurious learning.
        a,b=m.fit([m.pair(material(O1),material(O1),0,0,.5,-.5)])
        self.assertEqual(a['coefficients'],Z);self.assertEqual(b['coefficients'],Z)
    def test_pairing_validation(self):
        for v in (None,True,float('nan'),float('inf')):
            with self.assertRaises(ValueError):m.pair(Z,Z,0,0,v,0)
        for v in ([0]*21,[0]*21+[1.1],[0]*21+[True]):
            with self.assertRaises(ValueError):m.pair(v,Z,0,0,.1,.1)
        with self.assertRaises(ValueError):m.fit([])
        with self.assertRaises(ValueError):m.fit([(Z,2,float('nan'))])
        with self.assertRaises(ValueError):m.fit([(Z,0,2.1)])
        with self.assertRaises(ValueError):m.fit([(Z,0,True)])
    def test_frozen_unmodified_and_replay_stable(self):
        rows=pairs(.15);before=json.dumps(rows)
        first=m.fit(rows);second=m.fit(rows)
        self.assertEqual(tuple(hash_model(x) for x in first),tuple(hash_model(x) for x in second))
        self.assertEqual(before,json.dumps(rows))
        self.assertEqual(first,m.fit(json.loads(before)))
    def test_pick_tie_order_and_complete_mapping(self):
        a,_=m.fit([m.pair(Z,Z,0,0,0,0)])
        r={o:(Z,0.0) for o in reversed(m.ORDERS)}
        self.assertEqual(m.pick_order(a,r),m.ORDERS[0])
        r[m.ORDERS[2]]=(Z,.01)
        self.assertEqual(m.pick_order(a,r),m.ORDERS[2])
        del r[m.ORDERS[-1]]
        with self.assertRaises(ValueError):m.pick_order(a,r)
    def test_independent_l2_in_all_coordinates(self):
        # Other active axes decay at every update even on zero delta.
        w=[.4]+[0]*21
        out=m._step(w,[0]*22,42,42)
        self.assertAlmostEqual(out[0],w[0]*(1-.02*.002))
        self.assertEqual(w[0],.4)

if __name__=='__main__':unittest.main()
