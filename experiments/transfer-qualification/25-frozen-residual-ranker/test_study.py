import unittest
import experiment as x
class TestStudy(unittest.TestCase):
 def setUp(self):
  self.c={'id':60000,'split':'file_fit'}
  self.refs={o:dict(id=60000,split='file_fit',order=list(o),status='Verified',safety=True,utility=.5) for o in x.rank.ORDERS}
  self.features={o:((.2,)*22,.5) for o in x.rank.ORDERS}
 def test_admit_15(self):
  pairs=x.admit_pairs(self.c,self.refs,self.features);self.assertEqual(len(pairs),15)
  self.assertEqual(len({(tuple(r['left']),tuple(r['right'])) for r in pairs}),15)
 def test_heldout_rejected(self):
  with self.assertRaises(ValueError):x.admit_pairs(dict(self.c,split='file_eval'),self.refs,self.features)
 def test_unverified_excluded(self):
  o=x.rank.ORDERS[0];self.refs[o].update(status='Unknown',utility=None)
  self.assertEqual(len(x.admit_pairs(self.c,self.refs,self.features)),10)
 def test_wrong_identity(self):
  self.refs[x.rank.ORDERS[0]]['id']=60001
  with self.assertRaises(ValueError):x.admit_pairs(self.c,self.refs,self.features)
 def test_missing_order(self):
  del self.refs[x.rank.ORDERS[-1]]
  with self.assertRaises(ValueError):x.admit_pairs(self.c,self.refs,self.features)
 def test_ablation_and_unknown(self):
  self.assertEqual(x.ablate((.5,)*22),(.5,)*13+(0.,)*9)
  self.assertIsNone(x.val({'status':'Verified','utility':.5,'safety':False}))
if __name__=='__main__':unittest.main()
