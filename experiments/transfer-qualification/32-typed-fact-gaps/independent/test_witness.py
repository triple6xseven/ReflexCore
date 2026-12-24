import unittest, hashlib, json
from ambiguity import measure
from sufficiency import independent_answer, fast_rule, study

class EvidenceTests(unittest.TestCase):
    def test_partial_absent_refuses(self):
        self.assertEqual(independent_answer('absent',{0,1},{0},set()),'unknown')
    def test_partial_present_proves(self):
        self.assertEqual(independent_answer('present',{0,1},{0},{0}),True)
    def test_partial_unique_refuses(self):
        self.assertEqual(independent_answer('unique',{0,1},{0},{0}),'unknown')
    def test_partial_multiple_proves(self):
        self.assertEqual(independent_answer('multiple',{0,1,2},{0,1},{0,1}),True)
    def test_complete_absent(self):
        self.assertTrue(independent_answer('absent',{0,1},{0,1},set()))
    def test_stale_refuses_even_positive(self):
        self.assertEqual(independent_answer('present',{0,1},{0,1},{0},False),'unknown')
    def test_scope_empty(self):
        self.assertTrue(independent_answer('absent',set(),set(),set()))
    def test_independent_comparison(self):
        self.assertEqual(study()['mismatches'],[])
    def test_physical(self):
        _=measure()

if __name__=='__main__':unittest.main()
