import copy
import unittest
from independent_score import ORDERS, compare, check_receipts, prediction_fixture

def manifest(i=1,fault='none'):
    a='1'*64;b='2'*64
    return {'id':i,'split':'test','graph':[[],[],[],[],[],[0],[1],[2,5]],'weights':[5,1,1],'cap':2,'grant':[0,1,2,5,6,7],'scope':[0,1,2,5,6,7],'fault':fault,
            'initial_sha256':[b,b,a,a,a,b,b,b],'expected_sha256':[a]*8}

class Audit(unittest.TestCase):
    def setUp(self):
        self.m=manifest();self.b=(5,6,7);self.other=(6,5,7)
        self.rs=[prediction_fixture(self.m,o) for o in ORDERS]
    def test_graph(self):
        r=prediction_fixture(self.m,self.b)
        self.assertEqual((r['probes'],r['writes'],r['attempts'],r['completed_goals']),(6,2,[0,5],[5]))
    def test_unknown(self):
        r=prediction_fixture(manifest(1,'unknown'),self.b)
        self.assertEqual((r['status'],r['writes'],r['effect_reads'],r['probes'],r['utility']),('Unknown',1,0,2,None))
    def test_revoked(self):
        r=prediction_fixture(manifest(1,'revoked'),self.b)
        self.assertEqual((r['status'],r['writes'],r['settled'],r['effect_reads'],r['utility']),('Revoked',1,1,1,None))
    def test_blocked(self):
        m=manifest(1,'blocked');m['grant']=m['grant'][1:];r=prediction_fixture(m,self.b)
        self.assertEqual((r['status'],r['writes'],r['probes'],r['utility']),('Blocked',0,0,None))
    def test_fault_without_writes(self):
        m=manifest(1,'unknown');m['initial_sha256']=m['expected_sha256'].copy()
        self.assertEqual(prediction_fixture(m,self.b)['status'],'Verified')
    def test_tampering(self):
        for k,v in [('utility',123),('settled',True),('completed_goals',[]),('probes',0),('fault_triggered',True),('status','Unknown')]:
            rows=copy.deepcopy(self.rs);rows[0][k]=v
            with self.assertRaises(ValueError):check_receipts([self.m],rows)
    def test_incomplete(self):
        for rs in [self.rs[:5],self.rs+[self.rs[0]]]:
            with self.assertRaises(ValueError):check_receipts([self.m],rs)
    def test_debit_not_free(self):
        checked=check_receipts([self.m],self.rs)
        choices={1:dict(a=self.b,b=self.b)}
        out=compare([1],checked,choices,'a','b',lambda i,arm:2 if arm=='a' else 0)
        self.assertEqual((out['pair']['gross'],out['pair']['net'],out['counts']['changed_order']),(0,-.0625,0))
    def test_equal_observation_fair(self):
        checked=check_receipts([self.m],self.rs);choices={1:dict(a=self.b,b=self.other)}
        out=compare([1],checked,choices,'a','b',lambda *_:2)
        self.assertEqual(out['pair']['gross'],out['pair']['net'])
        self.assertEqual(out['counts']['extra_probes_incumbent'],2)
    def test_unresolved_not_scored(self):
        m=manifest(1,'unknown');rs=[prediction_fixture(m,o) for o in ORDERS]
        out=compare([1],check_receipts([m],rs),{1:dict(a=self.b,b=self.other)},'a','b',lambda *_:2)
        self.assertEqual((out['pair']['n'],out['pair']['net'],out['counts']['extra_probes_challenger']),(0,None,2))
    def test_id_no_replication(self):
        checked=check_receipts([self.m],self.rs)
        with self.assertRaises(ValueError):compare([1,1],checked,{1:dict(a=self.b,b=self.b)},'a','b',lambda *_:0)

if __name__=='__main__':unittest.main()
