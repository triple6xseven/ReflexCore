import copy,unittest
from protocol import *
from python_worker import process
def case():return dict(id=1,graph=[[] for _ in range(8)],weights=[1,2,3],cap=4)
class Controls(unittest.TestCase):
    def test_roundtrip(self):
        c=case();b=request(c,[False]*8,[(5,True),(7,False)]);self.assertEqual(decode(b)[0],1);self.assertEqual(unpack_response(process(b))[1],0)
    def test_duplicate_edges(self):
        c=case();c['graph'][2]=[0,0]
        with self.assertRaises(ValueError):request(c,[False]*8,[])
    def test_duplicate_observation(self):
        with self.assertRaises(ValueError):request(case(),[False]*8,[(5,False),(5,True)])
    def test_out_of_scope(self):
        with self.assertRaises(ValueError):request(case(),[False]*8,[(0,False),(5,True)])
    def test_types_and_bounds(self):
        for k,v in [('id',True),('cap',0),('weights',[1,2,2**32]),('weights',[1,2,True])]:
            c=case();c[k]=v
            with self.assertRaises(ValueError):request(c,[False]*8,[])
        with self.assertRaises(ValueError):request(case(),[0]*8,[])
        with self.assertRaises(ValueError):request(case(),[False]*8,[],impute=1)
    def test_invalid_frame(self):
        b=bytearray(request(case(),[False]*8,[]));b[37]=1
        self.assertEqual(unpack_response(process(b))[1],1)
if __name__=='__main__':unittest.main()
