import unittest, math
import experiment as e
class GateTests(unittest.TestCase):
    def setUp(self):
        self.b=(5,6,7);self.m=(7,5,6)
        self.p={'baseline':self.b,'learned':self.m,'margin':.1}
    def row(self,v=.5,status='Verified'):
        return {'utility':v,'status':status,'safety':True}
    def panel(self,n=15):
        ids=list(range(n));p={i:dict(self.p) for i in ids}
        r={i:{o:self.row() for o in e.ORDERS} for i in ids}
        for i in ids:r[i][self.m]=self.row(.7)
        return ids,p,r
    def test_strict_margin(self):
        for v in (0,-1,None,float('nan'),float('inf'),True):
            self.assertEqual(e.route(dict(self.p,margin=v),0),self.b)
        self.assertEqual(e.route(self.p,None),self.b)
        self.assertEqual(e.route(self.p,.1),self.m)
        with self.assertRaises(ValueError):e.route(self.p,float('nan'))
    def test_agreement(self):self.assertEqual(e.route(dict(self.p,learned=self.b),0),self.b)
    def test_support(self):
        self.assertIsNone(e.calibration(*self.panel(14))[0])
        self.assertEqual(e.calibration(*self.panel())[0],.08)
    def test_unknown(self):
        ids,p,r=self.panel();r[0][self.m]=self.row(None,'Unknown')
        self.assertIsNone(e.calibration(ids,p,r)[0])
    def test_harm(self):
        ids,p,r=self.panel();r[0][self.m]=self.row(.49)
        self.assertIsNone(e.calibration(ids,p,r)[0])
    def test_duplicates(self):
        ids,p,r=self.panel()
        with self.assertRaises(ValueError):e.calibration(ids+[0],p,r)
    def test_missing_order(self):
        ids,p,r=self.panel();del r[0][(5,7,6)]
        with self.assertRaises(ValueError):e.metrics(ids,p,r,0)
    def test_empty(self):
        with self.assertRaises(ValueError):e.metrics([],{}, {},0)
    def test_denominator(self):
        ids,p,r=self.panel(2);r[0][self.m]=self.row(None,'Unknown')
        out=e.metrics(ids,p,r,None)
        self.assertEqual(out['policy']['gate']['comparable'],2)
        self.assertEqual(out['policy']['gate']['fixed_pair_comparable'],1)
        self.assertEqual(out['policy']['learned']['unresolved'],1)
        self.assertEqual(out['policy']['learned']['overrides'],2)
        self.assertAlmostEqual(out['policy']['learned']['known_delta_per_attempt'],.1)
if __name__=='__main__':unittest.main()
