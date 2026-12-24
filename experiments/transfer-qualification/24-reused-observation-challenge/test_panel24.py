"""Partition tests independent of reward labels. Set STUDIES to qualification root."""
import hashlib, os, sqlite3, tempfile, unittest
from pathlib import Path
from unittest.mock import patch
import panel24 as p

class Cases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.s=Path(os.environ['STUDIES'])
        with patch.object(sqlite3,'connect',side_effect=AssertionError('no trials during selection')),patch.object(tempfile,'TemporaryDirectory',side_effect=AssertionError('no trials during selection')):
            cls.c,cls.proof=p.build(cls.s)
        cls.ref=p.load('panel24_independent_views',cls.s/'22-selective-arbitration/independent-leakage/view_guard.py')
    def test_namespace(self):
        self.assertEqual(self.proof['selected_ids_sha256'],'7bfa597897a4eb58505ee91c27a2951da00fd1897091e8055cf55b533039a8bb')
        self.assertEqual([c['id'] for c in self.c],[50000+1000*role+i for role in range(4) for i in range(64)])
        self.assertEqual(self.proof['rejected_ids'],[])
    def test_topology(self):
        for c in self.c:
            heavy=max(p.GOALS,key=lambda g:c['weights'][g-5]);pair=[g for g in p.GOALS if g!=heavy]
            closed=p.reach(c['graph']);private=closed[heavy]-{heavy}
            shared=(closed[pair[0]]&closed[pair[1]])-private
            self.assertEqual((len(private),len(shared)),(3,2))
            self.assertEqual(set(range(8)),set(c['scope']))
            self.assertLess(c['weights'][heavy-5],sum(c['weights'][g-5] for g in pair))
            self.assertTrue(all(c['weights'][g-5]<c['weights'][heavy-5] for g in pair))
            bridged=[g for g in pair if closed[g]&private]
            if c['split'].endswith('_fit'):
                self.assertEqual(bridged,[]);self.assertEqual(sum(bool(x) for x in c['graph'][:5]),0)
            else:
                self.assertEqual(len(bridged),1);self.assertEqual(len(closed[bridged[0]]&private),1)
                self.assertEqual(sorted(len(x) for x in c['graph'][:5]),[0,0,0,1,2])
    def test_prerequisites_and_budget(self):
        for c in self.c:
            self.assertIn(c['cap'],(3,4))
            self.assertTrue(all(c['expected'][g]!=c['initial'][g] for g in p.GOALS))
            self.assertEqual([(a==b) for a,b in zip(c['prior'],c['expected'])],c['old'])
            stale=sum((a==b)!=old for a,b,old in zip(c['initial'],c['expected'],c['old']))
            self.assertTrue(stale in ((1,2) if c['engine']=='file' else (3,4,5)))
    def test_rational_decontamination(self):
        e,single,double=p.historical(self.s)
        k=self.ref.visible_key
        prev={k(c,c['old']) for c in single}
        prev.update(k(c,m) for c in double for m in p.pre_effect_views(c))
        self.assertEqual(len(prev),1133)
        seen=set()
        for c in self.c:
            ks={k(c,m) for m in p.pre_effect_views(c)}
            self.assertFalse(ks&prev or ks&seen)
            seen.update(ks)
        self.assertEqual(len(seen),392)
    def test_payload_identity(self):
        for c in self.c:
            seed=p.BASE+(c['id']-50000)//1000*0x10000+c['ordinal']
            for i,parents in enumerate(c['graph']):
                self.assertEqual(c['expected'][i],hashlib.sha512(f'competing-work-v1:{seed}:{i}'.encode()+b''.join(c['expected'][n] for n in parents)).digest())
        self.assertEqual(self.proof['distinct_expected_payloads'],10112)
    def test_ordinary_is_separate(self):
        ordinary=p.ordinary_control(self.s)
        self.assertEqual(len(ordinary),128);self.assertTrue(all(c['id']<50000 and c['split'].endswith('_eval') for c in ordinary))
        self.assertNotEqual(p.stable([c['id'] for c in ordinary]),self.proof['selected_ids_sha256'])
    def test_blocked_exactly_without_current(self):
        for c in self.c:
            if c['fault']=='blocked':
                fake=dict(c,initial=None,expected=None);self.assertEqual(p.probe_indices(fake),());self.assertEqual(p.pre_effect_views(fake),(c['old'],c['old']))
        self.assertTrue(all(x['faults']=={'blocked':4,'revoked':4,'unknown':4,'none':52} for x in self.proof['panels'].values()))
    def test_selector_ignores_hidden(self):
        for c in self.c[:10]:
            self.assertEqual(p.probe_indices(c),p.probe_indices({k:c[k] for k in ('graph','scope','grant')}))
            if c['fault']!='blocked':
                idx=p.probe_indices(c);self.assertEqual(len(set(idx)),2)
                with self.assertRaises(ValueError):p.pre_effect_views(c,lambda public:idx[::-1])
    def test_double_view_duplicates(self):
        orig=p.candidate
        def dupe(role,ordinal):
            if (role,ordinal)==('file_fit',1):
                c=orig(role,2);c['id']-=1;c['ordinal']=1;return c
            return orig(role,ordinal)
        with patch.object(p,'candidate',dupe):
            _,proof=p.build(self.s)
        self.assertIn(50002,proof['rejected_ids'])
        self.assertNotEqual(proof['selected_ids_sha256'],self.proof['selected_ids_sha256'])

if __name__=='__main__':unittest.main()
