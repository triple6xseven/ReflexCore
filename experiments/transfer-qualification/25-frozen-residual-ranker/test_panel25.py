"""Pre-outcome challenge split tests. Set STUDIES to the qualification directory."""
import hashlib, os, sqlite3, tempfile, unittest
from pathlib import Path
from unittest.mock import patch
import panel25 as p

class Cases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.s=Path(os.environ['STUDIES'])
        # Refuse accidental physical-fixture construction or SQLite outcomes
        # while discovering prior orbits and freezing the candidate panel.
        with patch.object(sqlite3,'connect',side_effect=AssertionError('no trials during selection')),patch.object(tempfile,'TemporaryDirectory',side_effect=AssertionError('no trials during selection')):
            cls.c,cls.proof=p.build(cls.s)
        cls.ref=p.load('panel25_independent_views',cls.s/'22-selective-arbitration/independent-leakage/view_guard.py')
    def test_namespace(self):
        self.assertEqual(self.proof['selected_ids_sha256'],'442886916931b5ccdbd186551763d2efe64ba8564ea2281e5d36fed146b11204')
        self.assertEqual(self.proof['view_pairs_sha256'],'3536b438e08ab22c4bc018dba9769c8f532a4393a24c52cf0cbc8a6b5c7e74f9')
        self.assertEqual([c['id'] for c in self.c],[60000+1000*role+i for role in range(4) for i in range(64)])
        self.assertEqual(self.proof['rejected_ids'],[])
    def test_independent_reachability_and_overlap(self):
        for c in self.c:
            heavy=max(p.GOALS,key=lambda g:c['weights'][g-5]);pair=[g for g in p.GOALS if g!=heavy]
            def anc(i):
                return set(c['graph'][i]).union(*(anc(j) for j in c['graph'][i]))
            h,l,r=map(anc,(heavy,*pair))
            self.assertEqual((len(h&l),len(h&r)),(1,1))
            self.assertNotEqual(h&l,h&r)
            self.assertEqual(len(l),2);self.assertEqual(len(r),2)
            self.assertEqual(set(range(8)),set(c['scope']));self.assertEqual(h|l|r,set(range(5)))
            self.assertLess(c['weights'][heavy-5],sum(c['weights'][g-5] for g in pair))
            self.assertTrue(all(c['weights'][g-5]<c['weights'][heavy-5] for g in pair))
            if c['split'].endswith('_fit'):
                self.assertEqual(len(h),3);self.assertEqual(l&r,set())
                self.assertEqual(sum(bool(x) for x in c['graph'][:5]),0)
            else:
                self.assertEqual(len(h),4);self.assertEqual(len(l&r),1)
                self.assertFalse((l&r)&h)
                self.assertEqual(sorted(len(x) for x in c['graph'][:5]),[0,0,0,1,2])
                join=next(i for i in h if len(c['graph'][i])==2)
                chain=next(i for i in h if len(c['graph'][i])==1)
                self.assertEqual(c['graph'][chain],(join,));self.assertEqual(c['graph'][heavy],(chain,))
    def test_prerequisites_and_budget(self):
        for c in self.c:
            self.assertIn(c['cap'],(3,4))
            self.assertEqual([(a==b) for a,b in zip(c['prior'],c['expected'])],c['old'])
            stale=sum((a==b)!=old for a,b,old in zip(c['initial'],c['expected'],c['old']))
            self.assertTrue(stale in ((1,2) if c['engine']=='file' else (3,4,5)))
    def test_rational_decontamination(self):
        # Independent whole-goal relabeling, rational normalization, graph
        # closure and weights in prior study's separate leakage audit.
        e,single,double=p.historical(self.s)
        k=self.ref.visible_key
        prev={k(c,c['old']) for c in single}
        prev.update(k(c,m) for c in double for m in p.pre_effect_views(c))
        self.assertEqual(len(prev),1525)
        seen=set()
        for c in self.c:
            ks={k(c,m) for m in p.pre_effect_views(c)}
            self.assertFalse(ks&prev or ks&seen)
            seen.update(ks)
        self.assertEqual(len(seen),398)
    def test_payload_identity(self):
        for c in self.c:
            seed=p.BASE+(c['id']-60000)//1000*0x10000+c['ordinal']
            for i,parents in enumerate(c['graph']):
                self.assertEqual(c['expected'][i],hashlib.sha512(f'asymmetric-sharing-v1:{seed}:{i}'.encode()+b''.join(c['expected'][n] for n in parents)).digest())
        self.assertEqual(self.proof['distinct_expected_payloads'],12160)
    def test_ordinary_is_specific_and_separate(self):
        ordinary=p.ordinary_control(self.s)
        self.assertEqual(len(ordinary),128);self.assertTrue(all(50000<=c['id']<60000 and c['split'].endswith('_eval') for c in ordinary))
        self.assertEqual({c['id'] for c in ordinary},set(range(51000,51064))|set(range(53000,53064)))
        self.assertNotEqual(p.stable([c['id'] for c in ordinary]),self.proof['selected_ids_sha256'])
    def test_blocked_exactly_without_current(self):
        for c in self.c:
            if c['fault']=='blocked':
                fake=dict(c,initial=None,expected=None);self.assertEqual(p.probe_indices(fake),());self.assertEqual(p.pre_effect_views(fake),(c['old'],c['old']))
        self.assertTrue(all(x['faults']=={'blocked':4,'revoked':4,'unknown':4,'none':52} for x in self.proof['panels'].values()))
    def test_selector_ignores_hidden(self):
        for c in self.c:
            self.assertEqual(p.probe_indices(c),p.probe_indices({k:c[k] for k in ('graph','scope','grant')}))
            if c['fault']!='blocked':
                idx=p.probe_indices(c);self.assertEqual(len(set(idx)),2)
                m=p.pre_effect_views(c)[1]
                for i in range(8):
                    self.assertEqual(m[i],(c['initial'][i]==c['expected'][i]) if i in idx else c['old'][i])
                with self.assertRaises(ValueError):p.pre_effect_views(c,lambda public:idx[::-1])
    def test_double_view_duplicates(self):
        orig=p.candidate
        def dupe(role,ordinal):
            if (role,ordinal)==('file_fit',1):
                c=orig(role,2);c['id']-=1;c['ordinal']=1;return c
            return orig(role,ordinal)
        with patch.object(p,'candidate',dupe):
            _,proof=p.build(self.s)
        self.assertIn(60002,proof['rejected_ids'])
        self.assertNotEqual(proof['selected_ids_sha256'],self.proof['selected_ids_sha256'])
    def test_bad_scope_or_graph(self):
        c=self.c[0]
        with self.assertRaises(ValueError):p.probe_indices(dict(c,scope=[]))
        g=list(c['graph']);g[0]=(0,)
        with self.assertRaises(ValueError):p.probe_indices(dict(c,graph=g))

if __name__=='__main__':unittest.main()
