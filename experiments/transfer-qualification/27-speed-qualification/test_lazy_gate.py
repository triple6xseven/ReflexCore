import unittest
from test_prepared_gate import make,prep,args
import replay_gate as g
class LazyGate(unittest.TestCase):
    def disable(self):
        f=make();f['thresholds']['file']=None;f['sha256']=g.digest({k:v for k,v in f.items() if k!='sha256'});return prep(f)
    def test_disabled_no_candidate_call(self):
        p=self.disable()
        def bad():raise AssertionError('candidate callback must not execute')
        x=args()
        self.assertEqual(p.choose_lazy(id=x['id'],adapter=x['adapter'],baseline=x['baseline'],model_sha=x['model_sha'],candidate_scores=bad),tuple(x['baseline']))
    def test_enabled_exact_strict_grid(self):
        p=prep(make());x=args()
        for m in (0.,.005,.08):
            self.assertEqual(p.choose_lazy(id=x['id'],adapter=x['adapter'],baseline=x['baseline'],model_sha=x['model_sha'],candidate_scores=lambda:(x['candidate'],m)),p.choose(**dict(x,margin=m)))
    def test_invalid_identity_still_refused_when_disabled(self):
        p=self.disable();x=args()
        for v in (dict(id=41),dict(adapter='bad'),dict(baseline=[6,6,7]),dict(model_sha='b'*64)):
            y=dict(id=x['id'],adapter=x['adapter'],baseline=x['baseline'],model_sha=x['model_sha'],candidate_scores=lambda:([5,6,7],.08));y.update(v)
            with self.assertRaises(ValueError):p.choose_lazy(**y)
if __name__=='__main__':unittest.main()
