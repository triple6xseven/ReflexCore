"""Corpus-level independent arithmetic and mutation tests for study.py."""
import hashlib
import json
import sqlite3
import tempfile
import unittest
from collections import Counter
from pathlib import Path
import study

HERE = Path(__file__).parent / "data"

def load(name):
    return [json.loads(l) for l in (HERE/(name+".jsonl")).read_text().splitlines()]

class StudyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows=load("cases"); cls.receipts=load("receipts")

    def test_population(self):
        self.assertEqual(len(self.rows),320)
        self.assertEqual(len(set(r["id"] for r in self.rows)),320)
        self.assertEqual(Counter(r["split"] for r in self.rows),{"train":128,"calibration":64,"eval":128})
        for i,r in enumerate(self.rows):
            self.assertEqual(r["id"],f"sql:{0x31D220261224+i}")
            self.assertEqual(r["split"],"train" if i<128 else "calibration" if i<192 else "eval")

    def test_features_match_only_predecision_evidence(self):
        for r,q in zip(self.rows,self.receipts):
            h=q["header"]
            hist=h["history"]
            run=0
            j=len(hist)-1
            while j>0 and hist[j] is not None and hist[j-1]==hist[j]:
                run+=1; j-=1
            self.assertEqual(r["features"],[h["last_verified"] or 0,run/3,min(1,h["age_obs"]/4),
               h["age"]/16,h["prior"]/2, h["cost_tier"]*(h["n"]+2)/1024,
               sum(v is None for v in hist)/len(hist),h["n"]/12])
            self.assertEqual(len(r["features"]),8)

    def test_branch_pairs_and_denominator(self):
        for a,b in zip(self.rows,self.receipts):
            self.assertEqual(a["id"],b["id"]); self.assertEqual(b["initial_sha256"][0],b["initial_sha256"][1])
            n=b["header"]["n"]
            for k in ("baseline","refresh"):
                w=b[k]["verifier"]
                self.assertEqual(len(set(b[k]["wrote"])),len(b[k]["wrote"]))
                if a["verified"]:
                    self.assertEqual(w["status"],"readback")
                    self.assertTrue(set(b[k]["wrote"]).issubset(w["verified_ids"]))
                    self.assertEqual(a[k+"_completed"],len(w["verified_ids"])/n)
                else:
                    self.assertIsNone(w["verified_ids"]); self.assertIsNone(a[k+"_completed"])
                    self.assertIsNotNone(a[k+"_cost"])

    def test_unavailable_outcomes_real_denial(self):
        self.assertTrue(any(not r["verified"] for r in self.rows))
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"q.db"; plan,goal,h,*_=study.setup(p,222)
            self.assertIsNotNone(study.verify(p,goal)["completion"])
            self.assertEqual(study.verify(p,goal,True)["status"],"unavailable")

    def test_freshness_guard_never_queries_or_writes(self):
        for r,q in zip(self.rows,self.receipts):
            h=q["header"]; self.assertEqual(r["admissible"],bool(h["permission"] and not h["stopped"] and h["now"] is not None))
            if not r["admissible"]:
                for k in ("baseline","refresh"):
                    self.assertEqual(q[k]["wrote"],[]); self.assertEqual(q[k]["ledger"]["inventory_reads"],0)
                    self.assertEqual(q[k]["ledger"]["commits"],0)

    def test_cost_recomputed_and_read_denial_charged(self):
        failed=0
        for r,q in zip(self.rows,self.receipts):
            self.assertEqual(q["baseline"]["ledger"]["inventory_reads"],0)
            for k in ("baseline","refresh"):
                L=q[k]["ledger"]; h=q["header"]
                base_cost=sum(L[key] for key in ["completed_checks","commits","grant_checks","lookups"])+2*L["inserts"]
                fresh_cost=h["cost_tier"]*(L["inventory_rows"]+2*L["inventory_reads"])
                self.assertEqual(r[k+"_cost"],(base_cost+fresh_cost)/1024)
            if q["refresh"]["inventory"]=="unavailable":
                failed+=1
                self.assertTrue(r["admissible"])
                self.assertEqual(q["baseline"]["wrote"],q["refresh"]["wrote"])
                self.assertGreater(r["refresh_cost"],r["baseline_cost"])
        self.assertGreater(failed,0)

    def test_independent_readback_refuses_corrupt_or_unexpected_row(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"q.db"; _,goal,h,*_=study.setup(p,10)
            db=sqlite3.connect(p); db.execute("INSERT OR REPLACE INTO completed VALUES(1,?)",(b"wrong",));db.commit();db.close()
            with self.assertRaises(AssertionError):
                study.verify(p,goal)

    def test_observer_is_read_only(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"q.db"; study.setup(p,82)
            db=study.readonly(p)
            with self.assertRaises(sqlite3.OperationalError):
                db.execute("DELETE FROM completed")
            db.close()

    def test_mismatched_cached_handles_cannot_alias_items(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"q.db"; plan,goal,h,*_=study.setup(p,213)
            db=sqlite3.connect(p)
            db.execute("DELETE FROM completed"); db.execute("DELETE FROM catalog")
            db.execute("UPDATE grant_state SET ok=1,stopped=0,revision=1")
            # Slot 1 contains *another* correctly encoded item.
            db.execute("INSERT INTO catalog VALUES(1,2,?)",(goal[2],));db.commit();db.close()
            h["now"]=0
            out=study.branch(p,{1:1},goal,h,False,False,False)
            self.assertEqual(out["wrote"],[]); self.assertEqual(out["verifier"]["verified_ids"],[])

    def test_selected_seeds_reproduce_independent_physical_receipts(self):
        with tempfile.TemporaryDirectory() as d:
            for i in [0,127,128,191,192,319]:
                out,ev=study.case(Path(d),i)
                self.assertEqual(out,self.rows[i]);self.assertEqual(ev,self.receipts[i])

if __name__=="__main__":
    unittest.main()
