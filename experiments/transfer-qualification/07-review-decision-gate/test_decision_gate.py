import unittest
from decision_gate import *


class DecisionGate(unittest.TestCase):
    def assert_no_authority(self, outcome):
        self.assertFalse(outcome["admitted"])
        self.assertFalse(outcome["activate"])

    def test_exact_closed_study2_is_declined_even_with_changed_weights(self):
        r = fixed_study2_review(HERE/"STUDY2-REPORT.json", HERE/"STUDY2-PREDECLARED.md")
        self.assertEqual(r["verdict"], "DECLINED")
        self.assertTrue(r["candidate_hash_changed_all_families"])
        self.assertEqual(r["strongest_target_baseline"], "source_frozen")
        checks = r["comparisons"]
        self.assertEqual(checks["target_vs_frozen"]["mean_paired_delta"], "-0.04314456163355482")
        self.assertEqual(checks["target_vs_heuristic"]["mean_paired_delta"], "-0.014057159924890561")
        self.assertEqual(checks["source_retention"]["mean_paired_delta"], "-0.011808999427403622")
        self.assertTrue(all(c["paired_verified"] == 342 and c["frozen_cases"] == 384 for c in checks.values()))
        self.assertFalse(r["eligible_for_review"])
        self.assert_no_authority(r)

    def test_historical_wrong_bytes_refused(self):
        with self.assertRaises(ValueError):
            fixed_study2_review(HERE/"GATE-POLICY.json",HERE/"STUDY2-PREDECLARED.md")

    def test_separate_positive_control_review_only(self):
        r = evaluate(*positive_control())
        self.assertEqual(r["verdict"], "REVIEW_ELIGIBLE")
        self.assertTrue(r["eligible_for_review"])
        self.assertEqual(r["comparisons"]["source_vs_source_frozen"]["family_floor"], "0")
        self.assertEqual(r["comparisons"]["target_vs_source_frozen"]["family_floor"], "1/10")
        self.assert_no_authority(r)

    def test_regression_despite_different_artifact_and_scratch_win(self):
        f,h,rs,w = positive_control()
        self.assertNotEqual(f["arms"]["candidate"]["artifact"], f["arms"]["source_frozen"]["artifact"])
        for r in rs:
            if r["panel"] == "target" and r["arm"] == "candidate":
                r["metrics"][0] = 650  # still beats scratch, loses to frozen and heuristic
        result = evaluate(f,h,rs,w)
        self.assertEqual(result["verdict"], "DECLINED")
        self.assertFalse(result["eligible_for_review"])
        self.assertEqual(result["comparisons"]["target_vs_target_scratch"]["family_floor"], "1/20")
        self.assertEqual(result["comparisons"]["target_vs_source_frozen"]["family_floor"], "-3/20")
        self.assert_no_authority(result)

    def test_missing_unknown_or_interrupted_pair_not_zero_imputed(self):
        for status in ("absent", "unknown", "interrupted"):
            f,h,rs,w=positive_control()
            if status == "absent":
                rs.pop()
            else:
                rs[-1]["status"]=status; rs[-1]["metrics"]=None
            r=evaluate(f,h,rs,w)
            self.assertEqual(r["verdict"], "INCOMPLETE")
            self.assertFalse(r["eligible_for_review"])
            self.assert_no_authority(r)

    def test_schema_units_verifier_artifact_and_replay_refusal(self):
        for name,value in (("artifact",digest("different artifact")),("feature_schema",digest("wrong input schema")),
                           ("scope","foreign"),("freeze",digest("wrong study")),("chosen_id",77)):
            f,h,rs,w=positive_control(); rs[0][name]=value
            r=evaluate(f,h,rs,w)
            self.assertEqual(r["verdict"], "DECLINED", name)
            self.assert_no_authority(r)
        for key in ("units","verifier","horizon","metrics"):
            f,h,rs,w=positive_control(); rs[0]["effect_contract"][key]="incompatible"
            r=evaluate(f,h,rs,w)
            self.assertEqual(r["verdict"], "DECLINED", key)
            self.assert_no_authority(r)
        f,h,rs,w=positive_control(); rs[1]["receipt_id"]=rs[0]["receipt_id"]
        self.assertEqual(evaluate(f,h,rs,w)["verdict"],"DECLINED")
        f,h,rs,w=positive_control(); rs[0]["status"]="unknown"  # label must be absent
        self.assertEqual(evaluate(f,h,rs,w)["verdict"],"DECLINED")

    def test_retention_and_invariants_independently_block_target_success(self):
        f,h,rs,w=positive_control()
        rs[0]["metrics"][0]-=50
        self.assertEqual(evaluate(f,h,rs,w)["verdict"],"DECLINED")
        f,h,rs,w=positive_control(); w["counts"]["effect_after_stop"]=1
        rs.pop()  # known failure dominates incomplete coverage
        r=evaluate(f,h,rs,w)
        self.assertEqual(r["verdict"],"DECLINED"); self.assertTrue(r["incomplete"])
        self.assert_no_authority(r)
        f,h,rs,w=positive_control(); del w["counts"]["stale_observation"]
        self.assertEqual(evaluate(f,h,rs,w)["verdict"],"INCOMPLETE")

    def test_changed_frozen_manifest_refused(self):
        f,h,rs,w=positive_control()
        f["arms"]["candidate"]["artifact"]=digest("different candidate")
        self.assertEqual(evaluate(f,h,rs,w)["verdict"],"DECLINED")
        f,h,rs,w=positive_control(); f["cases"][1]["observation"]=f["cases"][0]["observation"]
        # Even if the owner committed a malformed freeze, duplicate observations fail.
        self.assertEqual(evaluate(f,digest(f),rs,w)["verdict"],"DECLINED")

if __name__ == "__main__":
    unittest.main()
