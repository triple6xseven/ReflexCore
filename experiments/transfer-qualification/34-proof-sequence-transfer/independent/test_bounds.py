import unittest
from trace_check import verify_trace,paired_bounds

class Tests(unittest.TestCase):
    def row(self,a,b):return {'results':{'abcd':a,'none':b}}
    def test_same_unknown_cancels(self):
        r=self.row({'completed':None,'cost':2},{'completed':None,'cost':0})
        self.assertEqual(paired_bounds([r],['abcd'],['abcd'],1/8)['interval'],[0.,0.])
    def test_distinct_unknown_charged(self):
        r=self.row({'completed':None,'cost':2},{'completed':None,'cost':0})
        self.assertEqual(paired_bounds([r],['abcd'],['none'],1/8)['interval'],[-1.25,.75])
    def test_partial_unknown(self):
        r=self.row({'completed':None,'cost':2},{'completed':True,'cost':0})
        self.assertEqual(paired_bounds([r],['abcd'],['none'],1/8)['interval'],[-1.25,-.25])
    def test_unaffordable_whole_pair_refused(self):
        with self.assertRaises(AssertionError):
            verify_trace('abcd',{'completed':False,'verified':True,'cost':1,'trace':['a']},[1,3,1,1],[True,True],3,False)
    def test_cross_pair_cannot_complete(self):
        with self.assertRaises(AssertionError):
            verify_trace('abcd',{'completed':True,'verified':True,'cost':2,'trace':['a','c']},[1,1,1,1],[True,True],4,False)
    def test_settled_never_reads(self):
        with self.assertRaises(AssertionError):
            verify_trace('abcd',{'completed':None,'verified':False,'cost':1,'trace':['a']},[1,1,1,1],[True,True],4,True)
    def test_unknown_first_charged_and_distinct_pair_affordable(self):
        check=verify_trace('abcd',{'completed':True,'verified':True,'cost':4,'trace':['a','c','d']},[1,1,1,2],[True,True],4,False)
        self.assertTrue(check['fallback_attempt'])

if __name__=='__main__':unittest.main()
