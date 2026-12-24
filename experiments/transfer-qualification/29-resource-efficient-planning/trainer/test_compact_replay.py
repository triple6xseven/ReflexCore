"""Reference parity, metadata bounds, decoding schedule and fail-closed controls."""
import hashlib
import math
import os
from pathlib import Path
import random
import struct
import types
import unittest
from fixture import load
import compact_replay as fast

class CompactControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        s=Path(os.environ["STUDIES"])
        cls.rank=load('r25_test',s/'25-frozen-residual-ranker'/'residual_ranker.py')
        cls.ref=load('r26_test',next(s.glob('26-*'))/'replay26.py')
        cls.compiled=load('r27_test',next(s.glob('27-*'))/'trainer'/'compiled_replay.py')
        cls.train=staticmethod(fast.bind(cls.compiled))

    def bank(self,n,seed):
        rng=random.Random(seed)
        rows=[tuple(rng.choice((0.,-0.,.125,-.125,.75,math.ulp(0.))) for _ in range(22))+
                   (rng.uniform(-1.,1.),rng.uniform(-2.,2.)) for _ in range(n)]
        keys=tuple(self.ref.KEY.pack(i,0,1) for i in range(n))
        return keys,b''.join(self.ref.VEC.pack(*r) for r in rows),{}

    def test_exact_metadata_layout_and_decoding(self):
        for n in (1,9,512):
            bank=self.bank(n,7)
            support=fast._support(self.ref,bank,512)
            self.assertIs(type(support),bytes)
            self.assertEqual(len(support),fast.STRIDE*n)
            for i,origin in enumerate(self.ref.VEC.iter_unpack(bank[1])):
                row,indices=fast._decode(self.ref,bank,support,i)
                self.assertEqual(self.ref.VEC.pack(*origin),self.ref.VEC.pack(*row))
                self.assertEqual(indices,bytes(j for j in range(22) if origin[j]!=0.))

    def test_bounded_metadata_all_zero_and_all_nonzero(self):
        rows=[(0.,)*24,(-0.,)*24,tuple(1. if i%2 else -1. for i in range(22))+(0.,0.)]
        bank=tuple(self.ref.KEY.pack(i,0,1) for i in range(3)),b''.join(self.ref.VEC.pack(*r) for r in rows),{}
        support=fast._support(self.ref,bank,3)
        self.assertEqual(support[:46],bytes(46))
        self.assertEqual(support[46:],bytes([22])+bytes(range(22)))
        a=self.bank(4096,2);b=self.bank(512,3)
        self.assertEqual(len(fast._support(self.ref,a,4096))+len(fast._support(self.ref,b,512)),105984)
        self.assertEqual(fast.MAX_SUPPORT_BYTES,105984)
        self.assertRaises(ValueError,fast._support,self.ref,a,4095)

    def test_malformed_bank_rejected_before_decode(self):
        bank=self.bank(1,2)
        for raw in (bank[1][:-1],bytearray(bank[1]),self.ref.VEC.pack(float('nan'),*([0.]*23)),
                    self.ref.VEC.pack(1.25,*([0.]*23)),self.ref.VEC.pack(*([0.]*23),2.1)):
            self.assertRaises(ValueError,fast._support,self.ref,(bank[0],raw,{}),1)
        self.assertRaises(ValueError,fast._support,self.ref,((),b'',{}),1)

    def test_same_bitwise_vectors_and_schedule_across_sizes(self):
        for na,nb in ((1,1),(3,7),(30,45),(128,512)):
            new,old=self.bank(na,2),self.bank(nb,3)
            for w in ([0.]*22,[i/31 for i in range(22)]):
                results=[self.ref._train(self.rank,new,old,w),
                         self.compiled.train(self.ref,self.rank,new,old,w),
                         self.train(self.ref,self.rank,new,old,w)]
                self.assertEqual(len({sh for _,sh in results}),1)
                for models,_ in results:
                    self.assertEqual({name:struct.pack('<22d',*v['coefficients']) for name,v in models.items()},
                                     {name:struct.pack('<22d',*v['coefficients']) for name,v in results[0][0].items()})
                    self.assertEqual({name:self.ref.digest(v) for name,v in models.items()},
                                     {name:self.ref.digest(v) for name,v in results[0][0].items()})

    def test_shared_block_decodes_once_and_no_cached_full_rows(self):
        new,old=self.bank(1,2),self.bank(1,3)
        vec=self.ref.VEC
        counts={'support_rows':0,'unpacks':0}
        class Counting:
            size=vec.size
            def iter_unpack(self,buf):
                for v in vec.iter_unpack(buf):
                    counts['support_rows']+=1
                    yield v
            def unpack_from(self,*a):
                counts['unpacks']+=1
                return vec.unpack_from(*a)
        ref=types.SimpleNamespace(**{**vars(self.ref),'VEC':Counting()})
        w=[0.0]*22
        result=self.train(ref,self.rank,new,old,w)
        self.assertEqual(result,self.ref._train(self.rank,new,old,w))
        self.assertEqual(counts,{'support_rows':2,'unpacks':20})
        self.assertEqual(w,[0.0]*22)

    def test_reject_changed_study27_source_or_prior(self):
        self.assertRaises(ValueError,fast.bind,types.SimpleNamespace(__file__=__file__))
        self.assertRaises(ValueError,self.train,self.ref,self.rank,self.bank(1,1),self.bank(1,2),[float('inf')]*22)

if __name__=="__main__":unittest.main()
