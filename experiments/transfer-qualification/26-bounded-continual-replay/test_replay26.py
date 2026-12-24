"""Portable bounded replay controls. Point PYTHONPATH at the study25 ranker."""
import collections
import itertools
import unittest

import replay26 as candidate
import residual_ranker as rank


def samples(count=2, base=0.2):
    alloc = {i: candidate.SPLITS[i%2] for i in range(count)}
    rows = []
    for i in alloc:
        for a,b in itertools.combinations(range(6),2):
            r={'id':i}
            for k,n in [('left',a),('right',b)]:
                r.update({k:rank.ORDERS[n],k+'_features':[(1+(n*i+j*n)%13)/16 for j in range(22)],
                          k+'_score':base*n, k+'_utility':n/6.0})
            rows.append(r)
    return rows, alloc


class ReplayControls(unittest.TestCase):
    def setUp(self):
        self.rows,self.alloc=samples()

    def bank(self,rows=None,replay=False,allocation=None):
        return candidate._bank(rank,self.rows if rows is None else rows,
                              self.alloc if allocation is None else allocation,replay)

    def test_numeric_storage_exact(self):
        k,raw,counts=self.bank()
        self.assertEqual(len(k)*24*8,len(raw))
        self.assertEqual(counts,{'file_fit':15,'sqlite_fit':15})
        r=self.rows[0]
        dx,b,y=rank.pair(r['left_features'],r['right_features'],r['left_score'],r['right_score'],r['left_utility'],r['right_utility'])
        self.assertEqual(candidate.VEC.unpack_from(raw),(*dx,b,y))

    def test_reversed_inputs_do_not_change_buffer(self):
        self.assertEqual(self.bank(),self.bank(list(reversed(self.rows))))

    def test_historical_sample_priority_cannot_use_labels(self):
        rows,alloc=samples(40)
        a=candidate._bank(rank,rows,alloc,True)
        changed=[dict(r,left_utility=-r['left_utility'],right_utility=-r['right_utility']) for r in rows]
        b=candidate._bank(rank,changed,alloc,True)
        self.assertEqual(a[0],b[0]);self.assertNotEqual(a[1],b[1])
        self.assertEqual(a[2],{'file_fit':256,'sqlite_fit':256})
        self.assertEqual(len(a[1]),98304)

    def test_duplicate_and_reversed_pair_rejected(self):
        with self.assertRaises(ValueError):self.bank(self.rows+[self.rows[0]])
        with self.assertRaises(ValueError):self.bank([dict(self.rows[0],left=self.rows[0]['right'])])

    def test_conflicting_action_rejected(self):
        changed=list(self.rows)
        changed[1]=dict(changed[1],left_score=1.0)
        with self.assertRaises(ValueError):self.bank(changed)

    def test_only_declared_fit_allocated_rows(self):
        with self.assertRaises(ValueError):self.bank(allocation={0:'file_eval',1:'sqlite_fit'})
        with self.assertRaises(ValueError):self.bank(allocation={0:'file_fit'})
        with self.assertRaises(ValueError):self.bank(self.rows[:15],replay=True)
        with self.assertRaises(ValueError):self.bank([dict(self.rows[0],status='Verified')])
        with self.assertRaises(ValueError):self.bank([dict(self.rows[0],id=False)])
        with self.assertRaises(ValueError):self.bank([dict(self.rows[0],left_score=float('nan'))])

    def test_source_maximum(self):
        with self.assertRaises(ValueError):self.bank([self.rows[0]]*(candidate.MAX_SOURCE+1))

    def test_prior_pin_mandatory(self):
        with self.assertRaisesRegex(ValueError,'wrong prior'):
            candidate.fit(rank,current_pairs=[],replay_pairs=[],current_fit_ids={},
                          replay_fit_ids={},prior_model={})

    def test_without_initial_signal_reset_equals_warm(self):
        new=self.bank()
        prior=[0.0]*22
        models,one=candidate._train(rank,new,new,prior)
        self.assertEqual(models['warm_replay'],models['reset_replay'])
        self.assertEqual(prior,[0.0]*22)
        self.assertEqual(set(m['steps'] for m in models.values()),{600})
        self.assertNotEqual(models['reset_replay']['coefficients'],models['scratch_replay']['coefficients'])
        self.assertEqual((models,one),candidate._train(rank,new,new,prior))
        for m in models.values():self.assertIsInstance(rank.score(m,[0.25]*22,0.2),float)

    def test_scratch_offset_really_zero(self):
        rows,alloc=samples(base=0.0)
        bank=candidate._bank(rank,rows,alloc,True)
        m,_=candidate._train(rank,bank,bank,[0.0]*22)
        self.assertEqual(m['reset_replay']['coefficients'],m['scratch_replay']['coefficients'])

    def test_schedule_exact_exposure_and_cross_arm_controls(self):
        # Trace update calls by role independently of implementation audit fields.
        new=self.bank()
        rows,alloc=samples(3,base=0.3)
        old=candidate._bank(rank,rows,alloc,True)
        original=candidate._update
        calls=[]
        try:
            def observe(rank,w,bank,index,scratch=False):
                calls.append((bank is old,index,scratch));return w
            candidate._update=observe
            candidate._train(rank,new,old,[0.0]*22)
        finally:candidate._update=original
        self.assertEqual(len(calls),2400)
        current=collections.Counter(); mixed=collections.Counter(); replay=collections.Counter()
        for i in range(0,len(calls),8):
            a,x,b,o,c,p,d,q=calls[i:i+8]
            self.assertEqual(a,b);self.assertEqual(b,c)
            self.assertEqual(d,(*a[:2],True));self.assertEqual(o,p)
            self.assertEqual(q,(*o[:2],True))
            self.assertFalse(a[0]);self.assertFalse(x[0]);self.assertTrue(o[0])
            current[a[1]]+=1;current[x[1]]+=1;mixed[b[1]]+=1;replay[o[1]]+=1
        self.assertEqual(set(current.values()),{20});self.assertEqual(set(mixed.values()),{10})
        self.assertLessEqual(max(replay.values())-min(replay.values()),1)


if __name__=='__main__':unittest.main()
