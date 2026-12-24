import unittest
import experiment as x
class TestStudy(unittest.TestCase):
    def cases(self):
        order=[5,6,7]
        def row(u=.5,stat='Verified',p=8):return {'receipt':{'status':stat,'safety':True,'utility':u,'order':order,'probes':p},'audit':{'planning_probes':2,'execution_probes':p-2}}
        selected={1:{'warm_reuse':row(),'reread_warm':row(.4375,p=10)},2:{'warm_reuse':row(),'reread_warm':row(.4375,p=10)}}
        return selected
    def test_reuse_cost(self):
        s=self.cases();a=x.summarize([{'id':1},{'id':2}],s)
        self.assertEqual(a['pairs']['warm_reuse_vs_reread_warm']['paired_delta'],.0625)
        self.assertEqual(a['pairs']['warm_reuse_vs_reread_warm']['changed_order'],0)
    def test_unknown_not_scored(self):
        s=self.cases();s[2]['reread_warm']['receipt'].update(status='Unknown',utility=None)
        a=x.summarize([{'id':1},{'id':2}],s);p=a['pairs']['warm_reuse_vs_reread_warm']
        self.assertEqual((p['compared'],p['unresolved']),(1,1))
        self.assertEqual(a['means']['reread_warm']['total_probes'],20)
    def test_unsafe(self):
        self.assertIsNone(x.val({'status':'Verified','utility':1,'safety':False}))
    def test_no_hidden_view(self):
        v={'graph':[],'weights':[],'cap':3,'prior':[False]*8,'observed':[(2,True)]}
        self.assertEqual(set(x.public(v)),{'graph','weights','cap'})
        with self.assertRaises(ValueError):x.public(dict(v,hidden=[True]*8))
        p,f=x.masks(v);self.assertEqual(sum(f),1);self.assertEqual(sum(p),0)
    def test_duplicate_panel(self):
        with self.assertRaises(AssertionError):x.summarize([{'id':1},{'id':1}],self.cases())
if __name__=='__main__':unittest.main()
