import os,sys,unittest,copy,itertools
from pathlib import Path
from unittest import mock
import integrity as q
QUAL=Path(os.environ.get("QUALIFICATION",Path(__file__).resolve().parents[2]))
sys.path.insert(0,str(QUAL/'16-goal-order-transfer'))
import experiment as e

def top(c):
    if not set(c['scope'])<=set(c['grant']):return []
    memberships=[e.closure(c['graph'],g) for g in e.GOALS]
    return sorted(c['scope'],key=lambda i:(-sum(i in a for a in memberships),i))[:2]

class IntegrityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        all_=list(e.cases())
        cls.cases=[next(c for c in all_ if c['engine']==k and c['ordinal']==1) for k in ('file','sqlite')]
        cls.block=next(c for c in all_ if c['fault']=='blocked')
    def test_observation(self):
        for c in self.cases:
            inds=top(c);r=q.measured(e,c,inds);v=q.checked_view(e,c,inds,r,q.pin(r))
            self.assertEqual(list(v['prior']),e.observed_prior(c))
            self.assertEqual(v['observed'],tuple((i,c['initial'][i]==c['expected'][i]) for i in inds))
            self.assertEqual(set(v),{'graph','weights','cap','prior','observed','merged'})
            self.assertEqual(list(v['merged']),[c['initial'][i]==c['expected'][i] if i in inds else c['old'][i] for i in range(8)])
    def test_no_protected_task_probe(self):
        c=self.block;r=q.measured(e,c,[]);self.assertEqual(r['current'],[])
        with self.assertRaises(ValueError):q.measured(e,c,[1,2])
    def test_wrong_set_or_order(self):
        c=self.cases[0];ids=top(c)
        for ii in ([ids[0],ids[0]],ids[::-1],ids+[7],[True,1],[]):
            with self.assertRaises(ValueError):q.measured(e,c,ii)
    def test_auxiliary_uncounted_read(self):
        c=self.cases[1];r=q.measured(e,c,top(c));r['current'].append(r['prior'][0])
        with self.assertRaises(ValueError):q.checked_view(e,c,top(c),r,q.pin(r))
    def test_modified_input(self):
        c=self.cases[0];ii=top(c);r=q.measured(e,c,ii);p=q.pin(r);r['current'][0][-1]=not r['current'][0][-1]
        for h in (p,q.pin(r)):
            with self.assertRaises(ValueError):q.checked_view(e,c,ii,r,h)
    def test_receipt_identity(self):
        c=self.cases[0];ii=top(c);r=q.measured(e,c,ii);r['split']='unknown'
        with self.assertRaises(ValueError):q.checked_view(e,c,ii,r,q.pin(r))
    def test_hidden_state_invariance(self):
        for c in self.cases:
            ii=top(c);other=copy.deepcopy(c);j=next(i for i in range(8) if i not in ii)
            other['initial'][j]=(b'-'*64 if c['initial'][j]==c['expected'][j] else c['expected'][j])
            a,b=(q.measured(e,x,ii) for x in (c,other));self.assertEqual(a,b)
            self.assertEqual(q.checked_view(e,c,ii,a,q.pin(a)),q.checked_view(e,other,ii,b,q.pin(b)))
    def test_net_cost(self):
        self.assertEqual(q.net(.5,2),.4375);self.assertEqual(q.net(.5,0),.5);self.assertIsNone(q.net(None,2))
        for val,n in ((float('nan'),2),(.5,False),(.5,3),(.5,-1)):
            with self.assertRaises(ValueError):q.net(val,n)
    def test_false_counts(self):
        def fake(c,order,r,obs,rec,ev):
            r['probes']+=1
            return original(c,order,r,obs,rec,ev)
        original=q.witness
        with mock.patch.object(q,'witness',side_effect=fake):
            with self.assertRaisesRegex(ValueError,'counts'):q.effect(e,self.cases[1],(5,6,7))
    def test_footprint(self):
        def fake(c,order,r,obs,rec,ev):
            a,b=obs[-1][0];obs[-1][0]=(a,b'^'*64)
            return original(c,order,r,obs,rec,ev)
        original=q.witness
        with mock.patch.object(q,'witness',side_effect=fake):
            with self.assertRaises(ValueError):q.effect(e,self.cases[0],(7,6,5))
    def test_unknown_not_scored(self):
        c=next(c for c in e.cases() if c['fault']=='unknown' and c['engine']=='file')
        r,w=q.effect(e,c,(5,6,7));self.assertEqual(w['status'],'Unknown');self.assertIsNone(q.net(w['utility'],2))
    def test_state_only_measured(self):
        c=self.cases[0];ii=top(c);r=q.measured(e,c,ii)
        r['current'][0][3]=int(r['current'][0][3])
        with self.assertRaises(ValueError):q.checked_view(e,c,ii,r,q.pin(r))
if __name__=='__main__':unittest.main()
