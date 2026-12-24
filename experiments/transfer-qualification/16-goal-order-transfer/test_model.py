import copy
import json
import math
import unittest
from unittest.mock import patch
import model

def rows(n=16):
    result=[]
    for i in range(n):
        a,b=i/(n-1), (i%4)/3
        features=[a,b,a*b,0.2,0.3,1-a,0,1,0.6,b,0.4,0.9,0.1]
        result.append({"features":features,"label":0.8*a-0.4*b-0.1})
    return result

def canonical(m):
    return json.dumps(m, sort_keys=True, separators=(",",":"), allow_nan=False)

class TestModel(unittest.TestCase):
    def test_shape_determinism_and_frozen_source(self):
        source=rows()
        source_before=copy.deepcopy(source)
        base=model._fresh(19)
        expected=model.fit(source,19,epochs=40)
        same=model.fit(source,19,epochs=40)
        self.assertEqual(source,source_before)
        self.assertEqual(canonical(expected),canonical(same))
        self.assertNotEqual(canonical(expected),canonical(base))
        self.assertEqual(8*13+8+8+1,121)
        self.assertEqual([len(v) for v in expected["input_weights"]],[13]*8)
        self.assertEqual(len(expected["hidden_bias"]),8)
        self.assertEqual(len(expected["output_weights"]),8)
        frozen=canonical(expected)
        adapted=model.fit(rows(12),79,initial=expected,epochs=20)
        scratch=model.fit(rows(12),79,epochs=20)
        self.assertEqual(canonical(expected),frozen)
        self.assertNotEqual(canonical(adapted),frozen)
        self.assertNotEqual(canonical(scratch),canonical(adapted))
        self.assertEqual(canonical(adapted),canonical(model.fit(rows(12),79,initial=expected,epochs=20)))
        # JSON roundtrip preserves predictions, not just weight hash.
        self.assertEqual(model.predict(json.loads(frozen),source[3]["features"]),
                         model.predict(expected,source[3]["features"]))

    def test_actual_equal_target_step_order_despite_initialization(self):
        target=rows(12)
        source=model.fit(rows(),7,epochs=40)
        real_step=model._step
        traces=[]
        for initial in (None,source):
            used=[]
            def trace(m,x,y):
                used.append(tuple(x))
                return real_step(m,x,y)
            with patch.object(model,"_step",side_effect=trace):
                model.fit(target,33,initial=initial,epochs=20)
            traces.append(used)
        self.assertEqual(traces[0],traces[1])
        self.assertEqual(len(traces[0]),20*len(target))
        self.assertEqual(len(set(traces[0])),len(target))

    def test_gradient_exact_preupdate_output_weights(self):
        initial=model._fresh(42)
        row=rows()[5]
        x,target=row["features"],row["label"]
        hs,pred=model._forward(initial,x)
        delta=2.0*(pred-target)
        trained=model.fit([row],13,initial=initial,epochs=1)
        for j,h in enumerate(hs):
            w2=initial["output_weights"][j]
            hidden_delta=(1-h*h)*w2*delta
            self.assertAlmostEqual(trained["output_weights"][j],w2-.03*delta*h,places=14)
            self.assertAlmostEqual(trained["hidden_bias"][j],initial["hidden_bias"][j]-.03*hidden_delta,places=14)
            for i,f in enumerate(x):
                self.assertAlmostEqual(trained["input_weights"][j][i],
                    initial["input_weights"][j][i]-.03*hidden_delta*f,places=14)
        self.assertAlmostEqual(trained["output_bias"],initial["output_bias"]-.03*delta,places=14)

    def test_training_fixture_loss_decreases_without_holdout_claim(self):
        data=rows(32)
        before=model._fresh(8)
        after=model.fit(data,8,epochs=40)
        loss=lambda m:sum((model.predict(m,r["features"])-r["label"])**2 for r in data)/len(data)
        self.assertLess(loss(after),loss(before)*.2)

    def test_linear_readout_is_not_clipped(self):
        m=model._fresh(3)
        m["output_weights"]=[0.0]*8
        m["output_bias"]=2.0
        self.assertEqual(model.predict(m,[.2]*13),2.0)

    def test_validation_refuses_bad_labels_features_and_model_without_mutation(self):
        frozen=model._fresh(8)
        before=canonical(frozen)
        for bad in (float("nan"),float("inf"),1.1,-.01,True,"0.1",10**400):
            r=rows()
            r[0]["features"][2]=bad
            with self.assertRaises(ValueError):model.fit(r,1,initial=frozen)
        for bad in (float("nan"),float("inf"),1.01,-1.01,True,"-0.1",10**400):
            r=rows()
            r[0]["label"]=bad
            with self.assertRaises(ValueError):model.fit(r,1,initial=frozen)
        for bad in ([],[{"features":[0]*12,"label":0}],[{"features":[0]*13,"label":0,"case_id":"no"}]):
            with self.assertRaises(ValueError):model.fit(bad,1,initial=frozen)
        for bad in (0,-1,257,True):
            with self.assertRaises(ValueError):model.fit(rows(),1,initial=frozen,epochs=bad)
        with self.assertRaises(ValueError):model.predict(frozen,[0]*14)
        m=copy.deepcopy(frozen);m["schema"]="foreign-schema"
        with self.assertRaises(ValueError):model.fit(rows(),1,initial=m)
        m=copy.deepcopy(frozen);m["input_weights"][0][0]=float("nan")
        with self.assertRaises(ValueError):model.predict(m,[0]*13)
        self.assertEqual(canonical(frozen),before)

if __name__=="__main__":unittest.main()
