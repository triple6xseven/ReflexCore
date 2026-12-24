"""Small deterministic regression gates; bench_marginal covers larger panels."""
from collections import Counter
import importlib.util
import itertools
from pathlib import Path
import os
import random
import unittest

import marginal_fast as new

source=Path(os.environ['MARGINAL_STUDIES']) if 'MARGINAL_STUDIES' in os.environ else next(
    p for p in Path(__file__).resolve().parents if (p/'24-reused-observation-challenge'/'marginal_order.py').is_file())
s=importlib.util.spec_from_file_location('study24_marginal',source/'24-reused-observation-challenge'/'marginal_order.py')
old=importlib.util.module_from_spec(s);s.loader.exec_module(old)
SHARED=[()]+[(i-1,) for i in range(1,5)]+[(4,)]*3
SPARSE=[()]*8
MAXGROUPS=[()]*5+[(0,1,2),(0,3,4),(1,3)]
MIXED=[(),(),(0,),(1,),(2,3),(4,),(0,3),(2,3)]
GRAPHS=[SHARED,SPARSE,MAXGROUPS,MIXED]


class Cases(unittest.TestCase):
    def equal(self,*args,impute_only=False):
        a,b=new.scores(*args,impute_only=impute_only),old.scores(*args,impute_only=impute_only)
        self.assertEqual(a,b)
        if impute_only:self.assertEqual(new.pick_imputed(*args),old.pick_imputed(*args))
        else:self.assertEqual(new.pick_order(*args),old.pick_order(*args))

    def test_histogram_equals_original_mask_enumeration(self):
        for size in range(9):
            cls=(1<<size)-1
            for estimate in range(1<<size):
                unknown=cls & 0x55
                n=unknown.bit_count()
                counter=Counter()
                flip=unknown
                while True:
                    state=estimate^flip;counter[(cls&~state).bit_count()]+=3**(n-flip.bit_count())
                    if not flip:break
                    flip=(flip-1)&unknown
                self.assertEqual(new._class_distribution(cls,estimate,unknown),tuple(sorted(counter.items())))

    def test_all_subset_costs_equal_union_cardinalities(self):
        for graph in GRAPHS:
            masks,scope,*_=old._observed_view(graph,[7,9,13],5,[False]*8,[])
            classes=new._classes(masks)
            self.assertEqual(sum(m.bit_count() for m in classes[1:]),scope.bit_count())
            for estimate in range(256):
                a,b,c,d,e,f,g=[(cl&~estimate).bit_count() for cl in classes[1:]]
                total=a+b+c+d+e+f+g
                costs=(0,a+c+e+g,b+c+f+g,total-d,d+e+f+g,total-b,total-a,total)
                for subset in range(8):
                    mask=0
                    for bit,goal in ((1,5),(2,6),(4,7)):
                        if subset&bit:mask|=masks[goal]
                    self.assertEqual(costs[subset],(mask&~estimate).bit_count())

    def test_caps_and_incidental_completion(self):
        for graph,cap,bits in itertools.product(GRAPHS,range(1,9),(0,0x55,0xaa,0xff)):
            prior=[bool(bits&(1<<i)) for i in range(8)]
            self.equal(graph,[3,7,9],cap,prior,[])
            self.equal(graph,[3,7,9],cap,prior,[],impute_only=True)

    def test_random_observed_and_imputed(self):
        rng=random.Random(29292026)
        for i in range(256):
            graph=rng.choice(GRAPHS) if i%2 else [tuple(j for j in range(k) if rng.random()<.35) for k in range(8)]
            cap=rng.randint(1,8);weights=[rng.randrange(1,1<<54) for _ in range(3)]
            p=[bool(rng.randrange(2)) for _ in range(8)]
            _,scope,*_=old._observed_view(graph,weights,cap,p,[])
            obs={j:bool(rng.randrange(2)) for j in rng.sample([k for k in range(8) if scope&(1<<k)],2)}
            self.equal(graph,weights,cap,p,obs)
            self.equal(graph,weights,cap,p,obs,impute_only=True)

    def test_tie_breaks_in_lexicographic_order(self):
        for g in GRAPHS:
            args=(g,[1,1,1],8,[False]*8,[])
            self.assertEqual(len(set(new.scores(*args).values())),1)
            self.assertEqual(new.pick_order(*args),(5,6,7))
            self.equal(*args)

    def test_scope_and_nonobserved_garbage(self):
        a=(SPARSE,[2,3,5],2,[False]*8,[])
        b=(SPARSE,[2,3,5],2,[True]*5+[False]*3,[])
        self.assertEqual(new.scores(*a),new.scores(*b))
        self.equal(*a);self.equal(*b)

    def test_observed_bit_replaces_wrong_prior_and_charges_once(self):
        a=(SHARED,[2,3,5],4,[False]*8,[(0,True),(1,False)])
        b=(SHARED,[2,3,5],4,[True,True]+[False]*6,[(0,True),(1,False)])
        self.assertEqual(new.scores(*a),new.scores(*b))
        self.equal(*a);self.equal(*b)

    def test_counts_show_actual_enumeration_reduction(self):
        a=new.operation_counts(SHARED,[2,3,5],8,[False]*8,[])
        self.assertEqual(a['latent_masks'],256)
        self.assertEqual(a['grouped_states'],48)
        self.assertEqual(a['equal_affordable_states'],48)
        self.assertEqual(a['new_order_outcomes'],0)
        self.assertEqual(a['old_order_outcomes'],1536)

    def test_validation_contract(self):
        args=[SHARED,[2,3,5],4,[False]*8,[]]
        for index,bad in ((0,SHARED[:-1]),(0,[(0,)]+SHARED[1:]),(1,[2,3,0]),
                          (2,True),(2,9),(3,[0]*8),(4,[(0,True)]),(4,[(0,True),(0,False)]),
                          (4,[(0,0),(1,1)]),(4,[(8,True),(1,False)])):
            with self.subTest(index=index,bad=bad):
                x=args.copy();x[index]=bad
                for m in (old,new):
                    with self.assertRaises(ValueError):m.scores(*x)
        for m in (old,new):
            with self.assertRaises(ValueError):m.scores(*args,impute_only=0)


if __name__=='__main__':unittest.main()
