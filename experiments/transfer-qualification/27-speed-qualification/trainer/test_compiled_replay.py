"""Parity and rejection controls for the prepared-row exact replay kernel."""
import math,os,random,struct,types,unittest
from pathlib import Path
import compiled_replay as fast
from fixture import load

class KernelControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        studies=Path(os.environ["STUDIES"])
        cls.rank=load('r25_test',studies/'25-frozen-residual-ranker'/'residual_ranker.py')
        cls.ref=load('r26_test',next(studies.glob('26-*'))/'replay26.py')

    def bits(self,values):
        return struct.pack('<22d',*values)

    def test_sparse_step_bitwise_fuzz(self):
        rng=random.Random(27024)
        values=(-1.0,-0.5,-0.0,0.0,0.0,0.0,0.0,math.ulp(0.),0.5,1.0)
        for _ in range(5000):
            w=[rng.choice(values) if rng.random()<.5 else rng.uniform(-5.,5.) for _ in range(22)]
            row=tuple(rng.choice(values) if rng.random()<.75 else rng.uniform(-1.,1.) for _ in range(22))+(rng.uniform(-1.,1.),rng.uniform(-2.,2.))
            q=(row,tuple(j for j in range(22) if row[j]!=0.))
            for scratch in (False,True):
                want=self.rank._step(w,row[:22],0.0 if scratch else row[22],row[23])
                got=fast._step(w,q,self.rank.LR,2*self.rank.L2,scratch)
                self.assertEqual(self.bits(want),self.bits(got))

    def test_negative_zero_and_zero_rows_still_regularized(self):
        row=tuple(-0. if j%2 else 0. for j in range(24))
        w=[math.ulp(0.) if j==0 else .5 if j%2 else -.5 for j in range(22)]
        out=fast._step(w,(row,()),.02,.002)
        self.assertNotEqual(out,w)
        self.assertEqual(self.bits(out),self.bits(self.rank._step(w,row[:22],row[22],row[23])))
        for v in (-0.0,0.0):
            row=(v,)*24;w=[v]*22
            self.assertEqual(self.bits(fast._step(w,(row,()),.02,.002)),self.bits(self.rank._step(w,row[:22],row[22],row[23])))

    def test_cancellation_sensitive_fsum(self):
        row=(1.,1.,1.)+(0.,)*19+(0.,1.)
        w=[1e16,1.,-1e16]+[0.]*19
        actual=fast._step(w,(row,(0,1,2)),.02,.002)
        self.assertEqual(actual,self.rank._step(w,row[:22],0.,1.))
        # A naive scalar accumulator loses the central 1. Python 3.12 sum
        # uses compensation; do not assume earlier sum semantics.
        naive=0.
        for a,t in zip(w,row):naive+=a*t
        self.assertEqual(naive,0.)
        self.assertEqual(math.fsum(a*t for a,t in zip(w,row)),1.)

    def test_overflow_fails_both(self):
        row=(1.0,)*22+(0.,0.)
        w=[1e308]*22
        for f in (lambda:self.rank._step(w,row[:22],row[22],row[23]),lambda:fast._step(w,(row,tuple(range(22))),.02,.002)):
            with self.assertRaises((ValueError,OverflowError)):f()
        row=(0.,)*22+(1e308,0.)
        for f in (lambda:self.rank._step([0.]*22,row[:22],row[22],row[23]),lambda:fast._step([0.]*22,(row,()),.02,.002)):
            with self.assertRaises(ValueError):f()

    def bank(self,n,seed):
        rng=random.Random(seed)
        rows=[tuple(rng.choice((0.,-0.,.125,-.125,.75)) for _ in range(22))+
                   (rng.uniform(-1.,1.),rng.uniform(-2.,2.)) for _ in range(n)]
        keys=tuple(self.ref.KEY.pack(i,0,1) for i in range(n))
        return keys,b''.join(self.ref.VEC.pack(*r) for r in rows),{}

    def test_schedule_and_full_vector_bits(self):
        for a,b in ((1,1),(3,7),(30,45),(128,512)):
            new,old=self.bank(a,2),self.bank(b,3)
            for w in ([0.]*22,[i/31 for i in range(22)]):
                o,sha=self.ref._train(self.rank,new,old,w)
                z,zh=fast.train(self.ref,self.rank,new,old,w)
                self.assertEqual(sha,zh)
                self.assertEqual({i:self.bits(v['coefficients']) for i,v in o.items()},{i:self.bits(v['coefficients']) for i,v in z.items()})
                self.assertEqual({i:self.ref.digest(v) for i,v in o.items()},{i:self.ref.digest(v) for i,v in z.items()})

    def test_exact_bounds_and_invalid_bank(self):
        new=self.bank(4096,2);old=self.bank(512,3)
        self.assertEqual(len(fast._compile(self.ref,new,4096)),4096)
        self.assertEqual(len(fast._compile(self.ref,old,512)),512)
        with self.assertRaises(ValueError):fast._compile(self.ref,new,4095)
        with self.assertRaises(ValueError):fast._compile(self.ref,(old[0],old[1][:-1],{}),512)
        with self.assertRaises(ValueError):fast._compile(self.ref,((),b'',{}),512)
        for n in (float('nan'),float('inf'),1.1):
            self.assertRaises(ValueError,fast._compile,self.ref,((b'x',),self.ref.VEC.pack(n,*([0.]*23)),{}),512)

    def test_unqualified_reference_refused(self):
        with self.assertRaises(ValueError):
            fast.verify_reference(self.ref,types.SimpleNamespace(__file__=__file__))
        with self.assertRaises(ValueError):
            fast.train(self.ref,self.rank,self.bank(1,1),self.bank(1,2),[float('nan')]*22)

if __name__=="__main__":unittest.main()
