import os
import unittest
from pathlib import Path
from review_storage_v3 import historical_review, pinned

ROOT = Path(os.environ["REFLEX_V3_RESULT_DIR"])

class Historical(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = historical_review(ROOT)

    def test_exact_frozen_receipt_and_result_identity(self):
        r=self.result
        self.assertTrue(r["evaluation_reproduced_exactly"])
        self.assertEqual(r["all_frozen_choice_receipt_records_matched"],1280)
        self.assertTrue(r["phase_commitments_consistent"])
        self.assertEqual(r["normalized_result_sha256"],"347d45c027e52234cafaa903616ed1f41552f63869c56d0c70ae51836d0e3168")

    def test_identical_decisions_changed_weights_and_missing_not_eligible(self):
        r=self.result
        self.assertEqual(r["verdict"],"DECLINED")
        self.assertEqual(r["original_descriptive_verdict"],"REVIEW_ONLY")
        self.assertTrue(r["original_descriptive_review_only"])
        self.assertFalse(r["eligible_for_review"])
        self.assertFalse(r["admitted"])
        self.assertFalse(r["activate"])
        self.assertTrue(all(w["target_transfer"]!=w["source_frozen"] and w["target_transfer"]!=w["target_scratch"] for w in r["weights"]))
        self.assertEqual(set(r["strongest_target_baselines_tied"]),{"heuristic","source_frozen","target_scratch"})
        self.assertEqual(r["candidate_target_mean"],r["strongest_target_mean"])
        for name in ("target_transfer_vs_frozen","target_transfer_vs_heuristic","target_transfer_vs_scratch"):
            c=r["comparisons"][name]
            self.assertEqual(c["observed_family_floor"],0)
            self.assertFalse(c["observed_strict_target_improvement"])
            self.assertEqual((c["same_action_all"], c["verified_pairs"], c["unavailable"]),(128,114,14))
            self.assertEqual(c["wins_losses_ties"],[0,0,114])
            self.assertFalse(c["complete_coverage"])
            self.assertIn(name+": no strictly positive observed family floor",r["observed_non_improvement_reasons"])
            self.assertIn(name+": missing full paired verified coverage",r["incomplete_requirements"])
        c=r["comparisons"]["source_retention"]
        self.assertTrue(c["observed_source_nondecrease"])
        self.assertFalse(c["complete_coverage"])
        self.assertEqual(c["status_matrix"]["Unknown"]["Unknown"],8)
        self.assertEqual(c["status_matrix"]["Interrupted"]["Interrupted"],6)
        c=r["comparisons"]["target_transfer_vs_untrained"]
        self.assertGreater(c["mean_paired_delta"],0)
        self.assertEqual(c["wins_losses_ties"],[34,2,78])
        self.assertFalse(r["eligible_for_review"])

if __name__=="__main__": unittest.main()
