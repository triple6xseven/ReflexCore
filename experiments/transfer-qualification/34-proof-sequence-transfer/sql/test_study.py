"""Proof-contract tests; extra crafted fixtures are outside all model partitions."""
import copy
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
import audit
import study


class StudyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        p=Path(__file__).parent/"data"
        cls.rows=[json.loads(l) for l in (p/"cases.jsonl").read_text().splitlines()]
        cls.proofs=[json.loads(l) for l in (p/"receipts.jsonl").read_text().splitlines()]

    def clean_synthetic(self):
        s=study.scenario(study.BASE+study.N+99)
        s.update(eligible=[True,True],settled=False,existing="none",witness_denied=False,
                 failures=[["valid","valid"],["valid","valid"]],costs=[1,1,1,1])
        return s

    def snapshot(self,p):
        """Independent owned-fixture state witness: exact non-output rows unchanged."""
        db=sqlite3.connect(p.resolve().as_uri()+"?mode=ro",uri=True)
        try:
            return {t:db.execute(f"SELECT * FROM {t} ORDER BY rowid").fetchall() for t in
                    ("goal","bundle_meta","history","workload","question_cost","source_rows","receipts")}
        finally: db.close()

    def arm(self,s,plan,budget):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"arm.sqlite";study.initialize(p,s)
            before=self.snapshot(p)
            a,e,m=study.run_arm(p,s,plan,budget)
            self.assertEqual(self.snapshot(p),before)
            return a,e

    def test_all_physical_receipts_independent_arithmetic(self):
        self.assertEqual(len(self.rows),400)
        self.assertEqual(sum(audit.check(r,p) for r,p in zip(self.rows,self.proofs)),3600)

    def test_cross_bundle_t_is_not_a_certificate(self):
        s=self.clean_synthetic()
        s["failures"]=[["valid","missing"],["missing","valid"]]
        for plan in study.PLANS:
            r,e=self.arm(s,plan,7)
            self.assertFalse(r["completed"])
            self.assertIsNone(e["produced"])
        # A and D are both true, but they are not one owner-approved pair.

    def test_second_if_first_unknown_and_budget_sufficient(self):
        s=self.clean_synthetic();s["failures"][0][0]="denied"
        r,e=self.arm(s,"abcd",4)
        self.assertEqual(r["trace"],["a","c","d"])
        self.assertEqual([o["status"] for o in e["observed"]],["U","T","T"])
        self.assertTrue(r["completed"]);self.assertEqual(e["produced"],1)

    def test_only_complete_pair_can_start(self):
        s=self.clean_synthetic();s["costs"]=[1,3,2,2]
        r,e=self.arm(s,"abcd",3)
        self.assertEqual(r["trace"],[]);self.assertEqual(r["cost"],0);self.assertFalse(r["completed"])
        s["costs"]=[1,3,1,1]
        r,e=self.arm(s,"abcd",3)
        self.assertEqual(r["trace"],["c","d"]);self.assertTrue(r["completed"])

    def test_no_attempt_for_unapproved_pair(self):
        s=self.clean_synthetic();s["eligible"]=[False,True]
        r,e=self.arm(s,"abcd",7)
        self.assertEqual(r["trace"],["c","d"]);self.assertEqual(e["produced"],1)
        s["eligible"]=[False,False]
        r,e=self.arm(s,"abcd",7)
        self.assertEqual(r["trace"],[]);self.assertFalse(r["completed"])

    def test_settled_hint_is_not_completion(self):
        s=self.clean_synthetic();s["settled"]=True;s["existing"]="invalid"
        for plan in ("abcd","none"):
            r,e=self.arm(s,plan,7)
            self.assertEqual(r["trace"],[]);self.assertFalse(r["completed"]);self.assertTrue(r["verified"])
        s["existing"]="valid"
        self.assertTrue(self.arm(s,"dcba",7)[0]["completed"])

    def test_existing_conflict_no_overwrite_or_fallback(self):
        s=self.clean_synthetic();s["existing"]="invalid"
        r,e=self.arm(s,"abcd",7)
        self.assertEqual(r["trace"],["a","b"])
        self.assertEqual(e["stop"],"destination_occupied");self.assertFalse(r["completed"])
        self.assertEqual(e["terminal"]["rows"][0][3],study.sha(b"invalid-conflicting-destination"))

    def test_terminal_unavailable_is_null_not_failure(self):
        s=self.clean_synthetic();s["witness_denied"]=True
        r,e=self.arm(s,"abcd",7)
        self.assertIsNone(r["completed"]);self.assertFalse(r["verified"])
        self.assertEqual(r["trace"],["a","b"]);self.assertEqual(e["stop"],"created")
        self.assertIsNone(e["terminal"]["rows"])

    def test_stale_duplicate_identity_and_null_are_not_true(self):
        s=self.clean_synthetic();s["eligible"]=[True,False]
        for fault in ("duplicate","null","stale","wrong_identity","wrong_content"):
            s["failures"][0]=[fault,"valid"]
            r,e=self.arm(s,"abcd",7)
            self.assertEqual(r["trace"],["a"])
            self.assertFalse(r["completed"])

    def test_fresh_copy_replay(self):
        with tempfile.TemporaryDirectory() as d:
            for i in [0,79,80,119,120,199]:
                rows,proofs=study.case(Path(d),i)
                self.assertEqual(study.dumps(rows),study.dumps(self.rows[2*i:2*i+2]))
                self.assertEqual(study.dumps(proofs),study.dumps(self.proofs[2*i:2*i+2]))

if __name__=="__main__":
    unittest.main()
