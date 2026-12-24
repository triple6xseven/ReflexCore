import copy
import unittest
import json
from itertools import product

import replay_gate as g

A,B=(5,6,7),(7,6,5)
SHA='1'*64


def rows(n=16,start=0):
    return [dict(id=start+i+(n if a=='sqlite' else 0),adapter=a,margin=.1,
                 candidate=A,baseline=B,candidate_u=.45,baseline_u=.25)
            for a in ('file','sqlite') for i in range(n)]


def ids(q):return [r['id'] for r in q]


class TestGate(unittest.TestCase):
    def setUp(self):
        self.c=rows()
        self.e=rows(start=200)
    def fit(self):
        return g.calibrate(self.c,model_sha=SHA,calibration_ids=ids(self.c),evaluation_ids=ids(self.e))
    def pick(self,f,r):
        return g.choose(f,model_sha=SHA,**{k:r[k] for k in ('id','adapter','margin','candidate','baseline')})

    def test_support_boundary(self):
        for n in (11,12):
            self.c=rows(n)
            f=self.fit()
            self.assertEqual(f['thresholds'],{a:0. if n==12 else None for a in g.ADAPTERS})
    def test_zero_margin_never_overrides(self):
        f=self.fit()
        self.assertEqual(self.pick(f,{**self.e[0],'margin':0}),B)
    def test_harm_excludes_affected_threshold_only(self):
        self.c[0].update(margin=.005,candidate_u=0.)
        f=self.fit()
        self.assertEqual(f['thresholds'],dict(file=.005,sqlite=0.))
        for m,expected in ((.005,B),(.0050000001,A)):
            self.assertEqual(self.pick(f,{**self.e[0],'margin':m}),expected)
    def test_unresolved_overrides_veto_not_imputed(self):
        for k in ('candidate_u','baseline_u'):
            r=self.c[0]; old=r[k];r[k]=None
            f=self.fit()
            self.assertIsNone(f['thresholds']['file'])
            stat=f['calibration']['file'][0];self.assertEqual(stat['unresolved_overrides'],1)
            self.assertIsNone(stat['gain_per_attempt']);self.assertLess(stat['gain_bounds'][0],stat['gain_bounds'][1])
            r[k]=old
    def test_unverified_agreement_is_not_labeled(self):
        self.c[0].update(candidate=B,margin=0,baseline_u=None,candidate_u=None)
        f=self.fit()
        s=f['calibration']['file'][0]
        self.assertEqual((s['attempts'],s['overrides'],s['paired']),(16,15,15))
        self.assertAlmostEqual(s['gain_per_attempt'],.2*15/16)
    def test_eval_bounds_include_partial_missing(self):
        f=self.fit()
        self.e[0].update(candidate_u=None,baseline_u=.75)
        self.e[1].update(candidate_u=.125,baseline_u=None)
        self.e[2].update(candidate_u=None,baseline_u=None)
        s=g.measure(self.e,f,model_sha=SHA)['file']
        self.assertEqual((s['paired'],s['unresolved_pairs'],s['unresolved_overrides']),(13,3,3))
        self.assertIsNone(s['gain_per_attempt'])
        for ix,(cx,bx,cy,by) in enumerate(product((-1,1),repeat=4)):
            deltas=13*.2+(cx-.75)+(.125-bx)+(cy-by)
            self.assertLessEqual(s['gain_bounds'][0]-1e-14,deltas/16)
            self.assertGreaterEqual(s['gain_bounds'][1]+1e-14,deltas/16)
    def test_threshold_uses_attempts_not_just_successes(self):
        for r in self.c:r.update(candidate_u=.2515)
        for i in (0,1,2,3):
            self.c[i].update(candidate=B,candidate_u=.25,margin=0.)
        self.assertEqual(self.fit()['thresholds']['file'],0.)
        for r in self.c:
            if r['candidate']!=B:r['candidate_u']=.2512
        self.assertIsNone(self.fit()['thresholds']['file'])
    def test_order_and_json_stability(self):
        f=self.fit()
        self.c.reverse();self.e.reverse()
        self.assertEqual(f,self.fit())
        f=json.loads(json.dumps(f))
        self.assertEqual(self.pick(f,self.e[0]),A)
    def test_cannot_calibrate_with_eval_rows(self):
        for rows_,ca,ev in ((self.e,ids(self.c),ids(self.e)),(self.c,ids(self.c),ids(self.c)),
                         (self.c[:-1],ids(self.c),ids(self.e)),(self.c,ids(self.c),ids(self.e)+[200])):
            with self.assertRaises(ValueError):
                g.calibrate(rows_,calibration_ids=ca,evaluation_ids=ev,model_sha=SHA)
    def test_calibration_rejects_duplicate_and_unallocated(self):
        for altered in ([self.c[0]]+self.c,self.c[:-1]+[self.e[0]]):
            with self.assertRaises(ValueError):
                g.calibrate(altered,calibration_ids=ids(self.c),evaluation_ids=ids(self.e),model_sha=SHA)
    def test_freeze_changes_and_scorer_substitution_rejected(self):
        f=self.fit()
        corrupt=copy.deepcopy(f);corrupt['thresholds']['file']=None
        with self.assertRaises(ValueError): self.pick(corrupt,self.e[0])
        with self.assertRaises(ValueError): g.measure(self.e,f,model_sha='2'*64)
    def test_heldout_missing_or_repeat_rejected(self):
        f=self.fit()
        for bad in (self.e[:-1],self.e+[self.e[0]],self.e[:-1]+self.c[:1]):
            with self.assertRaises(ValueError):g.measure(bad,f,model_sha=SHA)
        with self.assertRaises(ValueError):self.pick(f,self.c[0])
    def test_rejects_invalid_labels_and_scores(self):
        for kw in ({'margin':float('nan')},{'margin':-1},{'candidate_u':False},
                   {'baseline_u':float('inf')},{'baseline_u':2},{'adapter':'unknown'},
                   {'candidate':(5,6,6)},{'candidate':B,'margin':0.},
                   {'candidate':B,'margin':0.,'candidate_u':None}):
            self.c=rows();self.c[0].update(kw)
            with self.assertRaises(ValueError):self.fit()
    def test_calibration_defer_all_has_exact_zero_contrast(self):
        for r in self.c:r.update(candidate_u=None)
        for r in self.e:r.update(candidate_u=None,baseline_u=None)
        f=self.fit();s=g.measure(self.e,f,model_sha=SHA)['file']
        self.assertEqual(s['gain_bounds'],[0.,0.])
        self.assertEqual(s['overrides'],0)
        self.assertEqual(s['paired'],0)
        self.assertIsNone(s['paired_gate_mean'])
    def test_exhaustive_decision_matches_measured(self):
        self.c[0].update(margin=.04,candidate_u=0)
        for i,r in enumerate(self.e):
            r.update(margin=(i%8)*.01,candidate_u=(i%8-3)/12)
        f=self.fit()
        s=g.measure(self.e,f,model_sha=SHA)
        for a in g.ADAPTERS:
            rr=[r for r in self.e if r['adapter']==a]
            picked=[self.pick(f,r) for r in rr]
            gain=sum((r['candidate_u']-r['baseline_u']) if o==r['candidate'] else 0 for o,r in zip(picked,rr))/len(rr)
            self.assertAlmostEqual(gain,s[a]['gain_per_attempt'])
            self.assertEqual(sum(o!=r['baseline'] for o,r in zip(picked,rr)),s[a]['overrides'])
if __name__=='__main__':unittest.main()
