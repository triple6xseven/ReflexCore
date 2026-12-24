"""Mechanism assertions on physical fresh copies; not a new inference corpus."""
import unittest,tempfile,os
from pathlib import Path
import study
class Test(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.m=study.load_selector(os.environ['SELECTOR32'])
    def arm(self,s,p,b=2):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)/'state';root.mkdir()
            return study.run(self.m,study.BASE,s,b,p,root)
    def test_complementary(self):
        for p in ('none','only_identity','only_receipt','one_step'):
            self.assertFalse(self.arm('pair_needed',p)['verified'])
        for p in ('pair','corrected32','lookahead2'):
            self.assertTrue(self.arm('pair_needed',p)['verified'])
    def test_tight_budget(self):
        a,b=(self.arm('pair_needed',p,1) for p in ('corrected32','lookahead2'))
        self.assertEqual((a['verified'],a['work'],b['verified'],b['work']),(False,1,False,0))
    def test_one_known(self):
        for s in ('identity_known','receipt_known'):
            for p in ('one_step','corrected32','lookahead2'):
                r=self.arm(s,p,1);self.assertEqual((r['verified'],r['work']),(True,1))
    def test_already_settled(self):
        for p in study.POLICIES:
            r=self.arm('settled',p,0);self.assertEqual((r['terminal'],r['work']),('already_settled',0))
    def test_same_bytes_foreign_receipt(self):
        r=self.arm('foreign_same_bytes','pair');self.assertEqual((r['verified'],r['decision'],r['work']),(False,self.m.REFUSE,2))
    def test_stale_and_unknown(self):
        for s in ('receipt_stale','receipt_unknown'):
            for p in ('pair','corrected32','lookahead2'):
                r=self.arm(s,p);self.assertEqual((r['verified'],r['decision'],r['work']),(False,self.m.REFUSE,2))
    def test_final_fence(self):
        for p in ('pair','corrected32','lookahead2'):
            r=self.arm('replace_after_reads',p)
            self.assertEqual((r['decision'],r['verified'],r['terminal']),(self.m.YES,False,'changed'))
    def test_preexisting_wrong_bytes_refuses(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); f=study.Fixture(root,study.BASE,'pair_needed',self.m);f.dst.write_bytes(b'wrong')
            self.assertEqual(f.goal({0:self.m.T,1:self.m.T}),'preexisting_conflict')
            self.assertFalse(f.verify())
if __name__=='__main__':unittest.main()
