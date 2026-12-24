"""Independent mutation checks; uses publicly reproducible generated fixture rows."""
import argparse,copy,json,math,sys,unittest
from pathlib import Path
import verify25 as v
class Controls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        rows=json.loads((RUN/'manifest.json').read_bytes());cls.cases={c['id']:c for c in rows};cls.obs=json.loads((RUN/'observations.json').read_bytes());cls.w=json.loads(WEIGHTS.read_bytes());cls.w=cls.w.get('model',cls.w)
        ps=json.loads((RUN/'pair-rows.json').read_bytes());cls.i=ps[0]['id'];cls.c=cls.cases[cls.i];cls.p=[p for p in ps if p['id']==cls.i]
        allrows=json.loads((RUN/'train-receipts.json').read_bytes());cls.tr=[x for x in allrows if x['receipt']['id']==cls.i];cls.led,_,_=v.check_ledger(cls.cases,cls.tr,{(cls.i,o) for o in v.ORDERS})
        cls.unknown=next(c for c in rows if c['fault']=='unknown' and c['split'].endswith('_fit'))
    def mut(self,key,fn):
        r=copy.deepcopy(self.p);r[0][key]=fn(r[0][key]);return r
    def chk(self,rows):return v.pair_check(self.cases,[self.i],self.led,self.obs,rows,self.w)
    def test_exact(self):self.assertEqual(self.chk(self.p),15)
    def test_duplicate(self):self.assertRaises(ValueError,self.chk,self.p+[self.p[0]])
    def test_missing(self):self.assertRaises(ValueError,self.chk,self.p[:-1])
    def test_reversed(self):self.assertRaises(ValueError,self.chk,self.mut('left',lambda a:self.p[0]['right']))
    def test_foreign_holdout(self):self.assertRaises(ValueError,self.chk,self.mut('id',lambda _:61001))
    def test_bad_feature(self):self.assertRaises(ValueError,self.chk,self.mut('left_features',lambda a:a[:13]+[1-a[13]]+a[14:]))
    def test_hidden_feature(self):self.assertRaises(ValueError,self.chk,self.mut('right_features',lambda a:a[:19]+[1 if a[19]==0 else 0]+a[20:]))
    def test_false_score(self):self.assertRaises(ValueError,self.chk,self.mut('left_score',lambda a:a+.1))
    def test_relabel(self):self.assertRaises(ValueError,self.chk,self.mut('right_utility',lambda a:a+.001))
    def test_unknown_pair(self):
        i=self.unknown['id'];xs=json.loads((RUN/'train-receipts.json').read_bytes());led,_,_=v.check_ledger(self.cases,[x for x in xs if x['receipt']['id']==i],{(i,o) for o in v.ORDERS})
        self.assertEqual(v.pair_check(self.cases,[i],led,self.obs,[],self.w),0)
        p=self.mut('id',lambda _:i)[0];self.assertRaises(ValueError,v.pair_check,self.cases,[i],led,self.obs,[p],self.w)
    def test_probe_accounting(self):
        xs=copy.deepcopy(self.tr);xs[0]['audit']['planning_probes']+=1
        self.assertRaises(ValueError,v.check_ledger,self.cases,xs,{(self.i,o) for o in v.ORDERS})
    def test_event_tamper(self):
        xs=copy.deepcopy(self.tr);xs[0]['audit']['events_pin']='a'*64
        self.assertRaises(ValueError,v.check_ledger,self.cases,xs,{(self.i,o) for o in v.ORDERS})
    def test_observation_tamper(self):
        o=copy.deepcopy(self.obs[str(self.i)]);o['observed'][0][1]=not o['observed'][0][1]
        self.assertRaises(ValueError,v.check_obs,self.c,o)
    def test_hidden_information_neutral(self):
        c=copy.deepcopy(self.c);o=self.obs[str(self.i)];j=next(k for k in c['scope'] if k not in dict(o['observed']));c['initial_sha256'][j]='c'*64 if c['initial_sha256'][j]==c['expected_sha256'][j] else c['expected_sha256'][j]
        for order in v.ORDERS:self.assertEqual(v.vec(self.c,order,o),v.vec(c,order,o))
    def test_observation_neutral_unobserved(self):
        a=v.fit_pairs(self.p);self.assertEqual(len(a['residual22']['coefficients']),22);self.assertEqual(a['residual13']['coefficients'][13:],[0]*9);self.assertEqual(a['scratch22']['steps'],20*len(self.p))
        p=self.mut('left_score',lambda a:a+.001);b=v.fit_pairs(p)
        self.assertEqual(v.pin(a['scratch22']),v.pin(b['scratch22']));self.assertNotEqual(v.pin(a['residual22']),v.pin(b['residual22']))
    def test_model_pin(self):
        w=copy.deepcopy(self.w);w['output_bias']+=.01
        self.assertRaises(ValueError,v.frozen_score,w,self.p[0]['left_features'])
if __name__=='__main__':
    pa=argparse.ArgumentParser();pa.add_argument('run',type=Path);pa.add_argument('--weights',type=Path,required=True);a=pa.parse_args();RUN,WEIGHTS=a.run,a.weights
    unittest.main(argv=[sys.argv[0]],verbosity=2)
