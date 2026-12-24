import unittest
import experiment as x
class TestStudy(unittest.TestCase):
    def fixtures(self):
        order=[5,6,7]
        choices={1:dict.fromkeys(x.ARMS,order),2:dict.fromkeys(x.ARMS,order)}
        obs={1:{'cost':.0625},2:{'cost':.0625}}
        rows={i:{o:{'status':'Verified','utility':.5,'safety':True} for o in x.oracle.ORDERS} for i in choices}
        return choices,obs,rows
    def test_equal_routes_still_debited(self):
        c,o,r=self.fixtures();a=x.summarize([1,2],c,o,r)
        p=a['pairs']['frozen_fresh_vs_frozen_stale']
        self.assertEqual(p['changed_order'],0);self.assertEqual(p['harms'],2);self.assertEqual(p['paired_net_delta'],-.0625)
        self.assertEqual(a['pairs']['warm_fresh_vs_estimated_fresh']['paired_net_delta'],0)
    def test_unresolved_kept(self):
        c,o,r=self.fixtures();r[2][(5,6,7)]['status']='Unknown';r[2][(5,6,7)]['utility']=None
        a=x.summarize([1,2],c,o,r);p=a['pairs']['frozen_fresh_vs_frozen_stale']
        self.assertEqual(p['unresolved'],1);self.assertEqual(p['compared'],1);self.assertEqual(p['known_delta_per_attempt'],-.03125)
        self.assertEqual(a['common_means']['warm_fresh']['total_observation_cost'],.125)
    def test_missing_order_fails(self):
        c,o,r=self.fixtures();del r[1][(6,5,7)]
        with self.assertRaises(AssertionError):x.summarize([1,2],c,o,r)
    def test_duplicate_case_fails(self):
        c,o,r=self.fixtures()
        with self.assertRaises(AssertionError):x.summarize([1,1,2],c,o,r)
    def test_view_whitelist(self):
        v={'graph':[],'weights':[],'cap':1,'prior':[],'merged':[],'observed':[]}
        self.assertEqual(set(x.decision_view(v)),{'graph','weights','cap'})
        with self.assertRaises(AssertionError):x.decision_view(dict(v,current=[True]*8))
    def test_missing_readback_not_numeric(self):
        self.assertIsNone(x.value({'status':'Verified','utility':.5,'safety':False}))
if __name__=='__main__':unittest.main()
