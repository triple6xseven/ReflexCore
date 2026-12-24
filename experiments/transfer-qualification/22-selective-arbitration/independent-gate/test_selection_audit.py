import copy, unittest
from selection_audit import ORDERS, check, hash_data, action
B, M = list(sorted(ORDERS)[0]), list(sorted(ORDERS)[1])
def row(i,d,c):return dict(id=i,adapter="file",baseline=B,model=M,advantage=d,chosen=c)
def receipt(i,o,v=.5,s="Verified",safe=True):return dict(id=i,adapter="file",order=o,value=v,status=s,safe=safe)
def table(*rows,t=0.1):return dict(threshold=t,cases=list(rows))
class Arbitration(unittest.TestCase):
    def score(self,f,rs,pin=None,expect=None):
        return check(f,pin or hash_data(f),expect or {r["id"]:r["adapter"] for r in f["cases"]},rs)["file"]
    def test_digest_mutation(self):
        f=table(row(1,.2,M));pin=hash_data(f);f["threshold"]=.3;f["cases"][0]["chosen"]=B
        with self.assertRaises(ValueError):self.score(f,[],pin=pin)
    def test_declared_choice(self):
        with self.assertRaises(ValueError):self.score(table(row(1,0.,M)),[])
    def test_nonfinite_or_boolean(self):
        for d in (float("inf"),float("nan"),False,True):
            with self.assertRaises(ValueError):action(row(1,d,M),.2)
            with self.assertRaises(ValueError):action(row(1,.2,M),d)
    def test_zero_and_unknown_and_disabled(self):
        for d,t in [(0,0),(-.1,0),(None,0),(.9,None)]:
            self.assertEqual(action(row(1,d,B),t),tuple(B))
    def test_exact_threshold(self):self.assertEqual(action(row(1,.3,M),.3),tuple(M))
    def test_empty_common_not_zero(self):
        s=self.score(table(row(1,.2,M)),[receipt(1,B,.5),receipt(1,M,None,"Unknown")])
        self.assertIsNone(s["delta_fixed_pair"]);self.assertEqual(s["counts"]["overrides_unresolved"],1)
    def test_same_size_wrong_id_and_duplicates(self):
        for f in (table(row(1,.2,M),row(1,.2,M)),table(row(1,.2,M),row(3,.2,M)),table(row(1,.2,M))):
            with self.assertRaises(ValueError):self.score(f,[],expect={1:"file",2:"file"})
    def test_duplicated_result(self):
        with self.assertRaises(ValueError):self.score(table(row(1,.2,M)),[receipt(1,M),receipt(1,M)])
    def test_unrelated_or_unsafe_or_zero_status(self):
        f=table(row(1,.2,M),row(2,.2,M),row(3,.2,M))
        s=self.score(f,[receipt(1,M,1,safe=False),receipt(2,M,1,"Revoked"),receipt(3,M,0,"Verified")])
        self.assertEqual(s["counts"]["unsafe_receipts"],1)
        self.assertEqual(s["selected_states"],{"Unsafe":1,"Revoked":1,"Verified":1})
        self.assertEqual(s["baseline_model_comparable"],0)
        with self.assertRaises(ValueError):self.score(f,[receipt(4,B)])
    def test_selected_only_denominator_cannot_fake_gain(self):
        f=table(row(1,.2,M),row(2,.0,B),row(3,.3,M))
        rs=[receipt(1,B,0),receipt(1,M,1),receipt(2,B,1),receipt(2,M,.5),
            receipt(3,B,1),receipt(3,M,None,"Unknown")]
        s=self.score(f,rs)
        self.assertEqual((s["counts"]["attempted"],s["counts"]["overrides"],s["counts"]["helped"],s["counts"]["overrides_unresolved"]),(3,2,1,1))
        self.assertEqual(s["delta_fixed_pair"],.5)
        self.assertIsNone(s["delta_all_six"])
    def test_equal_utility_distinct_actions(self):
        f=table(row(1,.5,M))
        s=self.score(f,[receipt(1,list(o),.5) for o in ORDERS])
        self.assertEqual((s["counts"]["equal"],s["counts"]["agreed"],s["all_six_comparable"]),(1,0,1))
    def test_receipt_spoofing(self):
        for r in [receipt(1,M,float("nan")),receipt(True,M),receipt(1,[True,6,7]),dict(receipt(1,M),adapter="sqlite")]:
            with self.assertRaises(ValueError):self.score(table(row(1,.5,M)),[r])
if __name__=="__main__":unittest.main()
