"""Contract, exact member and independent receipt checks for the file source."""
from __future__ import annotations

import hashlib
import json
import random
import tempfile
import unittest
from pathlib import Path

import file_voi as f


def fixture():
    # Keep one verified destination and three unattempted operations; source evolves.
    return dict(seed=501, n=4, order=[0, 1, 2, 3], done=1, sizes=[80, 90, 100, 110],
                extras=0, age=38, lags=[15, 11, 6, 3, 1], available=[True]*5, per_tick=[0],
                prior=0, authority="admitted", terminal=True, readable=True,
                moved=[], missing=[], damaged=[])


class FileReviewTests(unittest.TestCase):
    def one(self, **kw):
        s = fixture() | kw
        with tempfile.TemporaryDirectory() as d:
            return f.case(12, Path(d), spec=s)

    def test_exact_paired_health(self):
        row, x = self.one()
        self.assertEqual((row["baseline_completed"], row["refresh_completed"]), (1, 1))
        self.assertEqual((x["baseline_after"], x["refresh_after"]), ([0,1,2,3], [0,1,2,3]))
        self.assertGreater(row["refresh_cost"], row["baseline_cost"])

    def test_exact_paired_rename(self):
        row, x = self.one(moved=[1, 3])
        self.assertEqual((x["baseline_after"], x["refresh_after"]), ([0, 2], [0, 1, 2, 3]))
        self.assertEqual((row["baseline_completed"], row["refresh_completed"]),(0.5, 1))
        self.assertEqual(x["events"],["inventory_complete"])

    def test_corrupted_and_missing_do_not_manufacture_success(self):
        row, x = self.one(damaged=[1], missing=[2], moved=[3])
        self.assertEqual(x["baseline_after"], [0])
        self.assertEqual(x["refresh_after"], [0, 3])

    def test_budget_and_unknown_inventory_fallback(self):
        for kw, event in ((dict(extras=30), "over_budget"), (dict(readable=False), "inventory_unavailable")):
            row, x = self.one(moved=[1, 2], **kw)
            self.assertEqual(x["events"],[event])
            self.assertEqual(row["baseline_completed"],row["refresh_completed"])
            self.assertGreater(row["refresh_cost"],row["baseline_cost"])

    def test_declined_refresh_equivalent(self):
        for v in ["no_refresh","stopped","wrong_generation"]:
            row, x = self.one(moved=[1], authority=v)
            self.assertFalse(row["admissible"])
            self.assertEqual(x["events"],["review_denied"])
            self.assertEqual(x["baseline_writes"],x["refresh_writes"])
            self.assertEqual(x["scan_io"],0)
            if v != "no_refresh":
                self.assertEqual(x["refresh_writes"],[])

    def test_no_terminal_witness_is_unknown(self):
        row, x = self.one(moved=[2],terminal=False)
        self.assertFalse(row["verified"])
        self.assertIsNone(row["baseline_completed"])
        self.assertIsNone(row["refresh_completed"])
        self.assertGreater(x["refresh_io"],0)

    def test_ambiguous_source_same_observation_opposite_utility(self):
        a, rr = self.one()
        b, ss = self.one(moved=[1, 2])
        self.assertEqual(a["features"], b["features"])
        def benefit(x):
            return x["refresh_completed"] - x["baseline_completed"] - (x["refresh_cost"] - x["baseline_cost"])
        self.assertLess(benefit(a),0)
        self.assertGreater(benefit(b),0)
        self.assertNotEqual(rr["initial_state_sha"],ss["initial_state_sha"])

    def test_unknown_predecision_does_not_invent_plateau(self):
        a, rr = self.one(available=[False]*5)
        self.assertEqual(a["features"][0:3],[0,0,1])
        self.assertEqual(a["features"][6],1)
        self.assertTrue(a["admissible"]) # fixture can request an inventory; not live shadow eligibility
        self.assertIsNone(rr["history"][-1][1])

    def test_independent_witness_rejects_bad_dest(self):
        s = fixture()
        with tempfile.TemporaryDirectory() as d:
            _,dst,_,_,_ = f.make_state(Path(d),s)
            (dst/"0").write_bytes(b"corrupted")
            with self.assertRaises(ValueError):
                f.independent_witness(dst,s,True)

    def test_fresh_path_ambiguous_digest(self):
        # constructed below-layer case: two candidate files match a goal; never choose arbitrarily
        from unittest.mock import patch
        outer = f.make_state
        def bad(d,s):
            src,dst,goal,old,hist = outer(d,s)
            (src/"duplicate").write_bytes((src/"slot-1").read_bytes())
            return src,dst,goal,old,hist
        with patch.object(f,"make_state",bad):
            row, x = self.one()
        self.assertEqual(row["refresh_completed"],.75)
        self.assertEqual(x["refresh_writes"],[2,3])
        self.assertEqual(row["baseline_completed"],1)

    def test_fixture_order_invariance(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for i in [3,67,144,191,257,300]:
                a, b = f.case(i,root/f"{i}-a"), f.case(i,root/f"{i}-b",reverse=True)
                self.assertEqual(a,b)

    def test_archived_panel_full(self):
        root=Path(__file__).absolute().parent/"proof"
        rows=[json.loads(line) for line in (root/"rows.jsonl").read_text().splitlines()]
        receipts=[json.loads(line) for line in (root/"witness.jsonl").read_text().splitlines()]
        self.assertEqual(len(rows),320)
        self.assertEqual(len(receipts),320)
        self.assertEqual(len({x["initial_state_sha"] for x in receipts}),320)
        for i,(r,w) in enumerate(zip(rows,receipts)):
            self.assertEqual(r["id"],f"file:{i}")
            self.assertEqual(w["id"],r["id"])
            self.assertEqual(r["split"],"train" if i<128 else "calibration" if i<192 else "eval")
            self.assertEqual(r["admissible"],w["authority"]=="admitted")
            n=w["items"]
            snapshots=w["history"]
            k=[(t,ms) for t,ms in snapshots if ms is not None]
            last=snapshots[-1][1]
            plateau=0
            if last is not None:
                for _,prev in reversed(snapshots[:-1]):
                    if prev!=last:
                        break
                    plateau+=1
            self.assertEqual(r["features"],[
                len(k[-1][1])/n if k else 0, plateau/4, -k[-1][0]/20 if k else 1,
                w["plan_age"]/64, w["prior_refresh_count"]/3, w["pre_scan_estimate"]/1024,
                1-len(k)/5, n/12])
            for role in ["baseline","refresh"]:
                after=w[role+"_after"]
                self.assertEqual(r[role+"_cost"], w[role+"_io"]/1024)
                self.assertEqual(r[role+"_completed"], None if after is None else len(after)/n)
                if after is not None:
                    self.assertEqual(set(after),set(w["pre_verified"])|set(w[role+"_writes"]))
                self.assertEqual(len(set(w[role+"_writes"])),len(w[role+"_writes"]))
                self.assertFalse(set(w["pre_verified"])&set(w[role+"_writes"]))
            self.assertEqual(r["verified"],w["baseline_after"] is not None and w["refresh_after"] is not None)


if __name__=="__main__":
    unittest.main()
