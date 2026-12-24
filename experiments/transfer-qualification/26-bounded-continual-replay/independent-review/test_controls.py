"""Artifact-based negative controls for exact ledger, partition and gate admission."""
import argparse,copy,json,sys,unittest
from pathlib import Path
import check26 as c
class Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.v=c.library(args.studies);cls.folder=args.run;cl=cls
        cl.read=staticmethod(lambda key:c.read(cl.folder/(key+'.json')))
        cl.cases={x['id']:x for x in cl.read('manifest')}
        cl.f=cl.read('train-receipts')[0];cl.key=(cl.f['receipt']['id'],tuple(cl.f['receipt']['order']))
        cl.g=cl.read('gate');cl.rows=cl.read('cal-rows')
    def aggregate(self,row):
        return c.aggregate(self.v,[row],{self.key},self.cases)
    def mutate(self,f):
        q=copy.deepcopy(self.f);f(q);self.assertRaises(ValueError,self.aggregate,q)
    def test_receipt_control(self):self.assertEqual(sum(self.aggregate(self.f)[1].values()),1)
    def test_missing_receipt(self):self.assertRaises(ValueError,c.aggregate,self.v,[],{self.key},self.cases)
    def test_duplicate_receipt(self):self.assertRaises(ValueError,c.aggregate,self.v,[self.f,self.f],{self.key},self.cases)
    def test_event(self):self.mutate(lambda q:q['audit'].update(events_pin='0'*64))
    def test_hash(self):self.mutate(lambda q:q['audit'].update(post_pin='0'*64))
    def test_status(self):self.mutate(lambda q:q['receipt'].update(status='Verified',utility=0.))
    def test_mode(self):self.mutate(lambda q:q['audit'].update(mode='stale'))
    def test_probe(self):self.mutate(lambda q:q['audit'].update(execution_probes=-1))
    def test_witness(self):self.mutate(lambda q:q['audit'].update(pre_witness=[]))
    def test_wrong_order(self):self.mutate(lambda q:q['receipt'].update(order=list(reversed(q['receipt']['order']))))
    def gate(self,x,rows=None,ev=None):
        return c.gate(self.v,self.rows if rows is None else rows,x['calibration_ids'],x['evaluation_ids'] if ev is None else ev,x,x['model_sha'])
    def test_exact_gate(self):self.assertEqual(self.gate(self.g),dict(file=None,sqlite=None))
    def test_repin_unsafe_threshold(self):
        x=copy.deepcopy(self.g);x['thresholds']['file']=0.;x['sha256']=self.v.pin({k:z for k,z in x.items() if k!='sha256'});self.assertRaises(ValueError,self.gate,x)
    def test_fit_cal_overlap(self):self.assertRaises(ValueError,self.gate,self.g,self.rows,self.g['calibration_ids'])
    def test_missing_rows(self):self.assertRaises(ValueError,self.gate,self.g,self.rows[:-1])
    def test_relabel(self):
        rows=copy.deepcopy(self.rows);rows[0]['baseline_u']=0.2;self.assertRaises(ValueError,self.gate,self.g,rows)
    def test_relabel_case(self):
        rows=copy.deepcopy(self.rows);rows[0]['id']=self.g['evaluation_ids'][0];self.assertRaises(ValueError,self.gate,self.g,rows)
    def test_orbit_identical_bytes_changed_id(self):
        a=self.cases[self.key[0]];b=dict(a,id=a['id']+123456);self.assertRaises(ValueError,c.unique,self.v,[a,b],[])
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--run',type=Path,required=True);args=p.parse_args();unittest.main(argv=[sys.argv[0]],verbosity=2)
