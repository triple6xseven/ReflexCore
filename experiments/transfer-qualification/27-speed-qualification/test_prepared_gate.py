import copy, json, os, pathlib, unittest
from dataclasses import FrozenInstanceError
import replay_gate as g
from prepared_gate import PreparedGate
M='a'*64
def make():
    rows=[dict(id=i,adapter='file' if i<16 else 'sqlite',margin=.08,candidate=[5,6,7],baseline=[7,6,5],candidate_u=.4,baseline_u=0.) for i in range(32)]
    return g.calibrate(rows,model_sha=M,calibration_ids=range(32),evaluation_ids=range(100,132))
def prep(f):return PreparedGate.prepare(f,model_sha=M,expected_pin=f['sha256'])
def args(**kw):
    d=dict(id=100,adapter='file',margin=.08,candidate=[5,6,7],baseline=[7,6,5],model_sha=M);d.update(kw);return d
class Tests(unittest.TestCase):
    def test_exact_grid_orders(self):
        f=make();p=prep(f)
        for t in (0.,.005,.01,.02,.04,.08,.16,.32,1.):
            for a in g.ADAPTERS:
                for c in g.ORDERS:
                    for b in g.ORDERS:
                        x=args(adapter=a,margin=t if b!=c else 0.,candidate=c,baseline=b)
                        self.assertEqual(p.choose(**x),g.choose(f,**x))
    def test_null_threshold(self):
        f=make();f['thresholds']={'file':None,'sqlite':None};f['sha256']=g.digest({k:v for k,v in f.items() if k!='sha256'})
        p=prep(f);self.assertEqual(p.choose(**args()),(7,6,5))
    def test_external_pin(self):
        f=make();pin=f['sha256'];f['thresholds']['file']=None;f['sha256']=g.digest({k:v for k,v in f.items() if k!='sha256'})
        with self.assertRaises(ValueError):PreparedGate.prepare(f,model_sha=M,expected_pin=pin)
    def test_snapshot_is_immutable(self):
        f=make();p=prep(f);f['thresholds']['file']=None;f['evaluation_ids'].clear()
        self.assertEqual(p.choose(**args()),(5,6,7))
        with self.assertRaises(FrozenInstanceError):p._thresholds=()
    def test_wrong_model(self):
        p=prep(make())
        with self.assertRaises(ValueError):p.choose(**args(model_sha='b'*64))
    def test_malformed_calls(self):
        f=make();p=prep(f)
        for kw in (dict(id=4),dict(id=True),dict(adapter='other'),dict(margin=float('nan')),dict(margin=-1),dict(candidate=[5,5,7]),dict(baseline=[5,6,7])):
            for fn in (p.choose,lambda **x:g.choose(f,**x)):
                with self.assertRaises(ValueError):fn(**args(**kw))
    def test_wrong_grid(self):
        f=make();f['thresholds']['file']=.03;f['sha256']=g.digest({k:v for k,v in f.items() if k!='sha256'})
        with self.assertRaises(ValueError):prep(f)
    def test_overlap(self):
        f=make();f['evaluation_ids'].append(1);f['evaluation_ids'].sort();f['sha256']=g.digest({k:v for k,v in f.items() if k!='sha256'})
        with self.assertRaises(ValueError):prep(f)
    def test_actual_evidence(self):
        folder=pathlib.Path(os.environ['STUDY26_RUN'])
        f=json.loads((folder/'gate.json').read_text());p=PreparedGate.prepare(f,model_sha=f['model_sha'],expected_pin=f['sha256'])
        for r in json.loads((folder/'eval-rows.json').read_text()):
            x={k:r[k] for k in ('id','adapter','margin','candidate','baseline')};x['model_sha']=f['model_sha']
            self.assertEqual(p.choose(**x),g.choose(f,**x))
if __name__=='__main__':unittest.main()
