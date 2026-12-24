"""Small adversarial controls for reporting selective paired utility, not a deployment gate."""
import unittest,math
from collections import Counter

def score(rows,expected):
    """Fixed denominator, interval over missing labels, no imputed 'Unknown = 0'."""
    seen=set();counts=Counter();delta=0.;lower=0.;upper=0.
    # Actual study-16 utility Verified in [-0.5, 1]: normalized complete [0,1],
    # <=1/4 budget penalty and <=1/4 probe penalty. This bound does NOT attach
    # a utility to a failed/unsafe run, which remains in the status counts.
    for cid,override,base,policy in rows:
        if cid not in expected or cid in seen:raise ValueError('invalid case id')
        seen.add(cid);counts['overrides']+=override
        for value in (base,policy):
            if value is not None and (not math.isfinite(value) or not -.5<=value<=1):raise ValueError('invalid utility')
        blo,bhi=(-.5,1.) if base is None else (base,base)
        plo,phi=(-.5,1.) if policy is None else (policy,policy)
        lower+=plo-bhi;upper+=phi-blo
        if base is None or policy is None:counts['unresolved']+=1;continue
        d=policy-base;delta+=d;counts['paired']+=1;counts['harm']+=d<0;counts['benefit']+=d>0
    if seen!=expected or not seen:raise ValueError('incomplete panel')
    return counts,delta/counts['paired'] if counts['paired'] else None,(lower/len(seen),upper/len(seen))

class Test(unittest.TestCase):
 def test_selective_denominator(self):
    rows=[(0,True,0.,1.)]+[(i,False,1.,1.) for i in range(1,10)]
    counts,mean,limits=score(rows,set(range(10)));self.assertEqual((counts['overrides'],mean,limits),(1,.1,(.1,.1)))
 def test_unknown_not_neutral(self):
    _,mean,(lo,hi)=score([(1,True,.75,1.),(2,True,1.,None)],{1,2})
    self.assertEqual(mean,.25);self.assertEqual((lo,hi),(-.625,.125));self.assertLess(lo,0)
 def test_tied_coverage(self):
    counts,mean,_=score([(1,True,.5,.5)],{1})
    self.assertEqual(counts['overrides'],1);self.assertEqual(counts['benefit'],0);self.assertEqual(mean,0)
 def test_duplicate_id(self):
    with self.assertRaises(ValueError):score([(1,True,0,1)]*2,{1,2})
 def test_missing_case(self):
    with self.assertRaises(ValueError):score([(1,True,0,1)],{1,2})
 def test_empty_paired_panel(self):
    counts,mean,bounds=score([(0,True,None,None)],{0})
    self.assertIsNone(mean);self.assertEqual((counts['unresolved'],bounds),(1,(-1.5,1.5)))
 def test_outcome_tuned_choice(self):
    # Hidden winner flips; selecting threshold after eval can always manufacture
    # 0 positive loss by falling back on lower rows. Frozen policies both tie.
    rows=[(1,True,0.,1.),(2,True,1.,0.)]
    _,honest,_=score(rows,{1,2});_,optimistic,_=score([(i,g,b,max(b,p)) for i,g,b,p in rows],{1,2})
    self.assertEqual((honest,optimistic),(0.,.5))
if __name__=='__main__':unittest.main()
