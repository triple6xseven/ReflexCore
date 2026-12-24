import os,pathlib,sys,unittest,copy,itertools
sys.dont_write_bytecode=True
from view_guard import visible_key,guard
from importlib.util import spec_from_file_location,module_from_spec
root=pathlib.Path(os.environ.get('QUALIFICATION',pathlib.Path(__file__).resolve().parents[2]))
sys.path.insert(0,str(root/'16-goal-order-transfer'))
import experiment as old
spec=spec_from_file_location('study21',root/'21-continual-replay'/'experiment.py')
prev=module_from_spec(spec);spec.loader.exec_module(prev)
class Test(unittest.TestCase):
 def setUp(self):
    self.c=next(old.cases());self.p=self.c['old'];self.k=visible_key(self.c,self.p)
 def test_opaque_ids(self):
    c=dict(self.c,id=9999,split='altered',ordinal=987,engine='sqlite')
    self.assertEqual(self.k,visible_key(c,self.p))
 def test_hidden_fault(self):
    c=dict(self.c,fault='none')
    self.assertNotEqual(prev.fingerprint(c),prev.fingerprint(self.c));self.assertEqual(self.k,visible_key(c,self.p))
 def test_weights_proportional(self):
    c=dict(self.c,weights=[2*x for x in self.c['weights']])
    self.assertNotEqual(prev.fingerprint(c),prev.fingerprint(self.c));self.assertEqual(self.k,visible_key(c,self.p))
    self.assertEqual([old.features(self.c,o,self.p) for o in old.ORDERS],[old.features(c,o,self.p) for o in old.ORDERS])
 def test_hidden_current(self):
    initial=list(self.c['initial']);initial[0]=b'different' if initial[0]==self.c['expected'][0] else self.c['expected'][0]
    c=dict(self.c,initial=initial)
    self.assertNotEqual(prev.fingerprint(c),prev.fingerprint(self.c));self.assertEqual(self.k,visible_key(c,self.p))
 def test_relabel_goals(self):
    c=copy.deepcopy(self.c);p=list(self.p)
    a,b=5,7;c['graph'][a],c['graph'][b]=c['graph'][b],c['graph'][a];p[a],p[b]=p[b],p[a]
    c['weights'][a-5],c['weights'][b-5]=c['weights'][b-5],c['weights'][a-5]
    self.assertEqual(self.k,visible_key(c,p))
 def test_real_cap(self):
    c=dict(self.c,cap=self.c['cap']+1);self.assertNotEqual(self.k,visible_key(c,self.p))
 def test_disjoint_enforcement(self):
    a=[(self.c,self.p)];b=[(dict(self.c,id=117,fault='none'),self.p)]
    with self.assertRaises(ValueError):guard({'fit':a,'eval':b})
    self.assertFalse(guard({'legacy':a+b},('legacy',))['fresh_collisions'])
    with self.assertRaises(ValueError):guard({'legacy':a,'new':b},('legacy',))
 def test_missing_observation(self):
    with self.assertRaises(ValueError):visible_key(self.c,[1]*8)
if __name__=='__main__':unittest.main()
