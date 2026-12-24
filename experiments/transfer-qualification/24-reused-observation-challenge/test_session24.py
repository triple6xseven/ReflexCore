import importlib.util,itertools,os,pathlib,types,unittest,sys
import session24 as x
HERE=pathlib.Path(__file__).resolve().parent
STUDIES=pathlib.Path(os.environ.get('STUDIES',HERE.parent))
def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
sys.path.insert(0,str(STUDIES/'16-goal-order-transfer'))
e=load('study16fixture',STUDIES/'16-goal-order-transfer'/'experiment.py')
q=load('study23checker',STUDIES/'23-current-observations'/'integrity.py')
class Instrument:
    def __init__(self,fail=None):
        self.opened=0;self.closes=0;self.calls=[];self.fail=fail;self.closure=e.closure;self.root=None
    def materialize(self,c):
        temp,adapter=e.materialize(c);self.opened+=1;owner=self;self.root=temp.name
        class Recorded:
            def __getattr__(self,k):return getattr(adapter,k)
            def probe(self,i):
                owner.calls.append(('read',i))
                if owner.fail and owner.fail(owner.calls):raise OSError('fixture')
                return adapter.probe(i)
            def repair(self,i,staged):
                owner.calls.append(('repair',i));return adapter.repair(i,staged)
            def close(self):owner.closes+=1;adapter.close()
        return temp,Recorded()
class Sessions(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cs=list(e.cases())
    def find(self,engine,fault):
        return next(c for c in self.cs if c['engine']==engine and c['fault']==fault)
    def trial(self,c,order=(5,6,7),mode='reuse',ins=None):
        return x.run(ins or e,q,c,e.observed_prior(c),lambda v:order,mode)
    def test_exact_stale(self):
        for eng in ('file','sqlite'):
            for fault in ('none','unknown','revoked','blocked'):
                c=self.find(eng,fault)
                for order in e.ORDERS:
                    r,a=self.trial(c,order,'stale');self.assertEqual(r,e.execute(c,order))
                    self.assertEqual(a['planning_probes'],0)
    def test_reuse_verified_scope(self):
        for eng in ('file','sqlite'):
            c=self.find(eng,'none')
            for o in e.ORDERS:
                r,a=self.trial(c,o);b=e.execute(c,o)
                self.assertEqual(r,b);self.assertEqual(a['planning_probes'],2)
                self.assertEqual(r['probes'],len(c['scope']));self.assertEqual(len(a['hits']),2)
    def test_reread_control(self):
        c=self.find('sqlite','none')
        for o in e.ORDERS:
            b,a=self.trial(c,o);r,q_=self.trial(c,o,'reread')
            self.assertEqual(q_['hits'],[]);self.assertEqual(r['probes'],b['probes']+2)
            self.assertAlmostEqual(r['utility']-b['utility'],-2/32)
    def test_blocked(self):
        for eng in ('file','sqlite'):
            c=self.find(eng,'blocked');ins=Instrument();r,a=self.trial(c,ins=ins)
            self.assertEqual(ins.calls,[]);self.assertEqual(a['pre_witness'],[]);self.assertEqual(r['status'],'Blocked')
    def test_measurement_boundary(self):
        for eng in ('file','sqlite'):
            c=self.find(eng,'none');p=e.observed_prior(c);ins=Instrument();seen=[]
            def select(v):
                self.assertEqual(set(v),{'graph','weights','cap','prior','observed'})
                self.assertEqual(ins.calls,[('read',i) for i,_ in v['observed']])
                self.assertEqual(v['observed'],tuple((i,c['initial'][i]==c['expected'][i]) for i,_ in v['observed']))
                seen.append(v);return e.ORDERS[0]
            r,a=x.run(ins,q,c,p,select);self.assertEqual(len(seen),1)
            self.assertEqual((ins.opened,ins.closes),(1,1));self.assertFalse(pathlib.Path(ins.root).exists())
            self.assertEqual(sum(call=='read' for call,_ in ins.calls),r['probes']+r['effect_reads'])
            self.assertEqual([('repair' if k=='write' else 'read',i) for k,i,v in a['events']],ins.calls)
    def test_unvisited_pre_bits_are_still_paid(self):
        # Independent actual physical reads on controlled early termination.
        examples=[]
        for c in self.cs:
            if c['fault']!='revoked':continue
            for order in e.ORDERS:
                r,a=self.trial(c,order)
                if r['status']=='Revoked' and len(a['hits'])<2:
                    old=e.execute(c,order)
                    self.assertEqual(r['probes']-old['probes'],2-len(a['hits']))
                    self.assertEqual(r['settled'],old['settled']);self.assertIsNone(r['utility'])
                    examples.append((c['id'],order));break
            if examples:break
        self.assertTrue(examples)
    def test_faults_preserve_readback(self):
        for c in self.cs[:24]:
            if c['fault'] not in ('revoked','unknown'):continue
            r,a=self.trial(c);b=e.execute(c,e.ORDERS[0])
            self.assertEqual((r['status'],r['settled'],r['effect_reads'],r['attempts']),(b['status'],b['settled'],b['effect_reads'],b['attempts']))
    def test_invalid_decision_never_writes(self):
        c=self.find('file','none');ins=Instrument()
        with self.assertRaises(ValueError):self.trial(c,(5,5,7),ins=ins)
        self.assertTrue(all(k=='read' for k,_ in ins.calls));self.assertEqual(ins.closes,1)
    def test_failed_preprobe_never_decides(self):
        c=self.find('file','none');ins=Instrument(lambda calls:len(calls)==2)
        with self.assertRaises(x.ObservationUnavailable) as err:x.run(ins,q,c,e.observed_prior(c),lambda _:self.fail('policy ran'))
        self.assertEqual(err.exception.planning_probes,2);self.assertEqual(len(ins.calls),2);self.assertEqual(ins.closes,1)
    def test_failed_execution_probe(self):
        c=self.find('file','none');ins=Instrument(lambda calls:len(calls)==3)
        r,a=self.trial(c,ins=ins);self.assertEqual(r['status'],'Unknown')
        self.assertEqual(r['probes'],3);self.assertEqual(r['effect_reads'],0);self.assertEqual(ins.closes,1)
    def test_failed_effect_readback(self):
        c=next(c for c in self.cs if c['fault']=='none' and e.execute(c,e.ORDERS[0])['writes'])
        ins=Instrument(lambda calls:len(calls)>=2 and calls[-2][0]=='repair')
        r,_=self.trial(c,ins=ins);self.assertEqual(r['status'],'Unknown');self.assertEqual(r['settled'],0)
        self.assertEqual(r['effect_reads'],1);self.assertEqual(r['writes'],1);self.assertIsNone(r['utility'])
if __name__=='__main__':unittest.main()
