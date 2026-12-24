import copy,unittest
from audit import paired
from witness import main
from contextlib import redirect_stdout
from io import StringIO

class Tests(unittest.TestCase):
    def setUp(self):
        self.x={'admissible':True,'baseline_completed':None,'refresh_completed':None,'baseline_cost':0.125,'refresh_cost':0.25}
    def test_unknown_same_action_cancels(self):
        c=paired([self.x],[True],[True]);self.assertEqual((c['lower'],c['upper']),(0,0))
    def test_unknown_different_cost(self):
        c=paired([self.x],[True],[False]);self.assertEqual((c['lower'],c['upper']),(-1.125,.875))
    def test_partial_one_branch(self):
        c=paired([{**self.x,'baseline_completed':.5}],[True],[False]);self.assertEqual((c['lower'],c['upper']),(-.625,.375))
    def test_reversed_contrast(self):
        c=paired([self.x],[False],[True]);self.assertEqual((c['lower'],c['upper']),(-.875,1.125))
    def test_inadmissible_rejected(self):
        with self.assertRaises(ValueError):paired([{**self.x,'admissible':False}],[True],[False])
    def test_nonfinite_cost_rejected(self):
        with self.assertRaises(ValueError):paired([{**self.x,'baseline_cost':float('nan')}],[True],[False])
    def test_membership_length(self):
        with self.assertRaises(ValueError):paired([self.x],[],[False])
    def test_physical_witness(self):
        with redirect_stdout(StringIO()):main()

if __name__=='__main__':unittest.main()
