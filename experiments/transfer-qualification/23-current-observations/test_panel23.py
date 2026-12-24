"""Independent pre-outcome checks; set STUDIES to the qualification tree."""
import hashlib
import itertools
import os
from pathlib import Path
import unittest
from unittest.mock import patch
import panel23 as p

class PartitionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root=Path(os.environ['STUDIES'])
        cls.cases,cls.proof=p.build(cls.root)
        cls.ref=p.load_at('reference_view',cls.root/'22-selective-arbitration'/'independent-leakage'/'view_guard.py')
    def test_namespace_and_full_cardinality(self):
        self.assertEqual(self.proof['selected_ids_sha256'],'f13a7b293a26a54107d6f8774591eb14196ee315211c88b97166c58bfafdd2d6')
        self.assertEqual([c['id'] for c in self.cases],[40000+1000*i+j for i in range(4) for j in range(64)])
        self.assertFalse(self.proof['rejected_ids'])
    def test_graph_family_is_reachable_and_heldout_nested(self):
        for c in self.cases:
            # Independent reach walk from all goals; inactive joins do not count.
            reached=set()
            def visit(i):
                if i not in reached:
                    reached.add(i)
                    for j in c['graph'][i]:visit(j)
            for g in p.GOALS:visit(g)
            joins={i for i in range(5) if i in reached and len(c['graph'][i])==2}
            self.assertEqual(joins, {4} if c['split'].endswith('_fit') else {3,4})
            if len(joins)==2:self.assertIn(3,c['graph'][4])
            self.assertEqual(sorted(reached),c['scope'])
    def test_expected_payloads_derived_new_graph(self):
        for c in self.cases:
            seed=p.BASE+(c['id']-40000)//1000*0x10000+c['ordinal']
            for i,parents in enumerate(c['graph']):
                b=hashlib.sha512(f'observation-shift-v1:{seed}:{i}'.encode()+b''.join(c['expected'][j] for j in parents)).digest()
                self.assertEqual(b,c['expected'][i])
                self.assertEqual(c['prior'][i]==b,c['old'][i])
    def test_double_view_rational_crosscheck(self):
        # Canonical rational weights and goal relabel symmetry, without study-16 scorer.
        seen=set();equal=0
        for c in self.cases:
            a,b=p.pre_effect_views(c,p.probe_indices)
            ks={self.ref.visible_key(c,v) for v in (a,b)}
            self.assertFalse(ks & seen);seen.update(ks);equal+=len(ks)==1
        self.assertEqual(len(seen),381);self.assertEqual(equal,131)
    def test_hidden_bits_not_in_probe_selector(self):
        c=self.cases[2]
        for key in ('initial','expected','old','prior','fault','engine','split','id'):
            other={**c,key:object()}
            self.assertEqual(p.probe_indices(other),p.probe_indices(c))
    def test_unauthorized_input_never_probed(self):
        for c in self.cases:
            if c['fault']=='blocked':
                # Must not index either byte array even for split design.
                bad={**c,'initial':None,'expected':None}
                a,b=p.pre_effect_views(bad,p.probe_indices)
                self.assertEqual(a,b);self.assertEqual((),p.probe_indices(c))
    def test_rank_mask_uses_only_two_bits(self):
        for c in self.cases:
            obs=p.probe_indices(c)
            if not obs:continue
            self.assertEqual(len(set(obs)),2);self.assertTrue(set(obs)<=set(c['grant']))
            mask=p.pre_effect_views(c,p.probe_indices)[1]
            for i in range(8):
                self.assertEqual(mask[i],c['initial'][i]==c['expected'][i] if i in obs else c['old'][i])
    def test_wrong_probe_selector_rejected(self):
        with self.assertRaises(ValueError):p.pre_effect_views(self.cases[2],lambda _:())
    def test_duplicate_orbit_across_views_refused(self):
        # Inject a fresh ID/new bytes with precisely the 0th task's two model
        # views; deterministic rejection, not an ordinary fixture counter.
        orig=p.candidate
        def dupe(role,ordinal):
            if (role,ordinal)==('file_fit',1):
                c=orig(role,0).copy();c['id']+=1;c['ordinal']=1
                mask=[x==y for x,y in zip(c['initial'],c['expected'])]
                exp=[hashlib.sha512(('duplicate-%d'%i).encode()).digest() for i in range(8)]
                c.update(expected=exp,initial=[v if b else bytes(64) for v,b in zip(exp,mask)],
                         prior=[v if b else bytes(64) for v,b in zip(exp,c['old'])])
                return c
            return orig(role,ordinal)
        with patch.object(p,'candidate',dupe):
            _,proof=p.build(self.root)
        self.assertIn(40001,proof['rejected_ids'])
        self.assertEqual(proof['panels']['file_fit']['last'],40064)
    def test_bad_topology_or_scope_rejected(self):
        c=self.cases[1];g=list(c['graph']);g[2]=(4,)
        with self.assertRaises(ValueError):p.probe_indices(dict(c,graph=g))
        with self.assertRaises(ValueError):p.probe_indices(dict(c,scope=[]))
    def test_real_graph_state_reuse_vs_legacy_independent(self):
        # Reconstruct old 16,21 and deterministic first 128 per 22 role using
        # its previously archived ID manifest pin, without consulting outcomes.
        e=p.load_at('independent_old16',self.root/'16-goal-order-transfer'/'experiment.py')
        old=list(e.cases())
        e.BASE=0xD942202612240000
        e.SPLITS=(('source_train',24,'file'),('source_holdout',24,'file'),('target_adapt',24,'sqlite'),('target_holdout',24,'sqlite'))
        old+=list(e.cases());e.BASE=0xDA46202612240000
        e.SPLITS=tuple((name,1024,eng) for eng in ('file','sqlite') for name in (eng+'_cal',eng+'_eval'))
        old22=[c for c in e.cases() if c['ordinal']<(129 if c['split']=='file_cal' else 128) and not(c['split']=='file_cal' and c['ordinal']==13)]
        self.assertEqual(p.stable([c['id']+30000 for c in old22]),'344e46cceeeda127b33e1f783a6e363515db636cafd2d6a384e25979934550e7')
        old+=old22
        refkeys={self.ref.visible_key(c,c['old']) for c in old}
        self.assertEqual(len(refkeys),752)
        for c in self.cases:
            for v in p.pre_effect_views(c,p.probe_indices):self.assertNotIn(self.ref.visible_key(c,v),refkeys)

if __name__=='__main__':unittest.main()
