import copy
import json
import math
import unittest
import settlement_model as m


def case(c=1, h=1, n=2):
    route={"coherence":c,"hint":h,"facts":[{"kind":k,"hint":1,"cost":1} for k in range(n)]}
    return {"routes":[route,copy.deepcopy(route)]}


def row(c, y, h=1, n=2):
    return {"case":case(c,h,n),"route":0,"outcome":y}


class TerminalPrediction(unittest.TestCase):
    def test_artifact_and_order_independent_training(self):
        rows=[row(0,"F"),row(1,"U"),row(2,"T"),row(0,"F")]
        a=m.fit(rows,9)
        self.assertEqual(a,m.fit(reversed(rows),9))
        self.assertEqual(a,json.loads(json.dumps(a,allow_nan=False)))
        self.assertEqual(sum(map(len,a["weights"])),36)
        self.assertEqual(a["training"],{"samples":4,"gradient_updates":9,"sample_presentations":36})
        p=m.predict(a,case(n=3),1)
        self.assertEqual(len(p),3); self.assertAlmostEqual(sum(p),1.0)
        self.assertTrue(all(0<v<1 for v in p))

    def test_only_predecision_symmetric_selected_route(self):
        a=case(2,0,3); b=copy.deepcopy(a)
        b.update({"id":"different","seed":443,"split":"test","domain":"other","outcome":"U"})
        b["routes"][0]["facts"].reverse()
        b["routes"][0]["result"]="false oracle"
        b["routes"][1]={"inaccessible":True}
        self.assertEqual(m.features(a,0),m.features(b,0))
        self.assertNotEqual(m.features(a,0),m.features(case(1,0,3),0))
        self.assertEqual(m.features(a,0,True),m.features(case(1,0,3),0,True))

    def test_blind_ablation_same_budget_distinct_outcomes(self):
        rows=[row(c, ("F","U","T")[c]) for c in range(3)]*8
        visible=m.fit(rows,80)
        blind=m.fit(rows,80,blind=True)
        for c,outcome in enumerate(("F","U","T")):
            p=m.predict(visible,case(c),0)
            self.assertGreater(p[m.LABELS.index(outcome)],.76)
            for x in m.predict(blind,case(c),0):
                self.assertAlmostEqual(x,1/3)
        self.assertEqual(visible["training"],blind["training"])

    def test_adaptation_and_source_immutable(self):
        source=m.fit([row(0,"F"),row(2,"T")],5)
        checkpoint=copy.deepcopy(source)
        rows=[row(0,"F"),row(0,"U"),row(1,"T")]
        warm=m.fit(rows,6,initial=source)
        self.assertEqual(warm["training"],m.fit(rows,6)["training"])
        self.assertNotEqual(warm["weights"],source["weights"])
        self.assertEqual(source,checkpoint)
        self.assertEqual(m.fit(rows,0,source)["weights"],source["weights"])
        with self.assertRaises(ValueError): m.fit(rows,2,source,True)

    def test_reference_gradient(self):
        rows=[row(0,"F"),row(1,"U"),row(2,"T"),row(2,"T")]
        w=[[0.0]*m.DIM for _ in range(3)]
        for epoch in range(4):
            new_grad=[[0.0]*m.DIM for _ in range(3)]
            for s in rows:
                x=m.features(s["case"],s["route"])
                score=[sum(wk[j]*z for j,z in enumerate(x)) for wk in w]
                ex=[math.exp(e) for e in score]; p=[v/sum(ex) for v in ex]
                for k,lab in enumerate("TFU"):
                    for j,z in enumerate(x):
                        new_grad[k][j]+=(p[k]-(lab==s["outcome"]))*z/len(rows)
            w=[[v-m.RATE*(new_grad[k][j]+(m.L2*v if j else 0)) for j,v in enumerate(wk)]
               for k,wk in enumerate(w)]
        a=m.fit(rows,4)
        for wk,sk in zip(w,a["weights"]):
            for x,y in zip(wk,sk): self.assertAlmostEqual(x,y,places=14)

    def test_empirical_exclusive_backoff(self):
        rows=[row(1,"U",1)]*2+[row(1,"F",2)]*3+[row(0,"T",0)]*4
        mod=m.empirical_fit(rows)
        self.assertEqual(sum(v for g in mod["counts"] for r in g for v in r),9)
        p0=(5/7,1/7,1/7)
        p1=tuple((s+6*v)/9 for s,v in zip((0,3,0),p0))
        expected=tuple((s+6*v)/8 for s,v in zip((0,0,2),p1))
        self.assertEqual(m.empirical_predict(mod,case(1,1),0),expected)
        for c in range(3):
            for h in range(3): self.assertAlmostEqual(sum(m.empirical_predict(mod,case(c,h),0)),1)

    def test_no_fabricated_missing_and_bad_cases(self):
        for fit in (m.fit,m.empirical_fit):
            for rows in ([],[row(1,"skipped")],[row(1,None)],[{"case":case(),"route":0}]):
                with self.assertRaises(ValueError): fit(rows)
            for field,value in (("cost",True),("kind",3),("hint",3)):
                r=row(1,"T");r["case"]["routes"][0]["facts"][1][field]=value
                with self.assertRaises(ValueError): fit([r])
            r=row(0,"F");r["case"]["routes"][0]["facts"][1]["kind"]=0
            with self.assertRaises(ValueError): fit([r])
            r=row(0,"F");r["route"]=True
            with self.assertRaises(ValueError): fit([r])
            with self.assertRaises(ValueError): fit([row(True,"U")])
        for bad in (True,-1,501,1.5):
            with self.assertRaises(ValueError): m.fit([row(1,"T")],epochs=bad)

    def test_artifact_corruption_and_numerical_stability(self):
        good=m.fit([row(0,"T")],epochs=0)
        for bad in (float("nan"),float("inf"),False,"1",float("-inf")):
            model=copy.deepcopy(good);model["weights"][0][0]=bad
            with self.assertRaises(ValueError): m.predict(model,case(),0)
        model=copy.deepcopy(good);model["weights"][0][0]=10000.0
        self.assertEqual(m.predict(model,case(),0),(1.0,0.0,0.0))
        model=copy.deepcopy(good);model["weights"][2].pop()
        with self.assertRaises(ValueError): m.predict(model,case(),0)
        emp=m.empirical_fit([row(0,"U")]);emp["counts"][0][0][2]=-1
        with self.assertRaises(ValueError): m.empirical_predict(emp,case(),0)

if __name__=="__main__":
    unittest.main()
