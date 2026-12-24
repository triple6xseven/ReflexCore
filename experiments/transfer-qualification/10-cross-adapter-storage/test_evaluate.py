import copy
import unittest
from evaluate import *


def fixture():
    # Generated controls only: not acquired SQLite/filesystem effects.
    families=[]
    for f in FAMILIES:
        arms={}
        for ai,arm in enumerate(ARMS):
            panels={}
            for pi,panel in enumerate(PANELS):
                rows=[]
                for i in range(HOLDOUT_CASES_PER_PANEL):
                    chosen=ai if i else 5
                    progress=0.25+ai/8 if i else 0.5
                    witness={"status":"Verified","metrics":[progress,0.5,0.25,0]}
                    rows.append({"id":f*10000+pi*100+i,"chosen_id":chosen,"witness":witness})
                panels[panel]=rows
            arms[arm]=panels
        families.append({"family":f,"arms":arms})
    return families


class Contract(unittest.TestCase):
    def test_complete_reconciles_every_pair_action_and_denominator(self):
        r=evaluate(fixture())
        self.assertEqual(r["phase_identity"]["heldout_unique_cases"],256)
        self.assertEqual(len(r["families"]),2)
        c=r["aggregation"]["comparisons"]["target_transfer_vs_frozen"]
        self.assertEqual((c["total"],c["both_verified"],c["wins"],c["losses"],c["ties"]),(128,128,126,0,2))
        self.assertEqual((c["same_action_all"],c["same_action_both_verified"]),(2,2))
        self.assertEqual(c["status_matrix_a_by_b"]["Verified"]["Verified"],128)
        self.assertEqual(c["mean_paired_utility_delta"],126*0.25/128)
        metrics=r["aggregation"]["arms"]["target_transfer"]["target_test"]
        self.assertEqual(metrics["mean_logical_ticks"],8)
        self.assertEqual(metrics["mean_logical_record_write_units"],12)
        self.assertFalse(r["review_gate"]["admitted"])
        self.assertFalse(r["review_gate"]["activate"])

    def test_missing_and_mixed_statuses_never_imputed(self):
        data=fixture()
        a=data[0]["arms"]["target_transfer"]["target_test"]
        b=data[0]["arms"]["source_frozen"]["target_test"]
        a[0]["witness"]={"status":"Unknown"} # same action, unknown vs verified
        b[1]["witness"]={"status":"Interrupted","metrics":None}
        a[2]["witness"]={"status":"Interrupted"}
        b[2]["witness"]={"status":"Unknown"}
        r=evaluate(data)
        c=r["families"][0]["comparisons"]["target_transfer_vs_frozen"]
        self.assertEqual((c["both_verified"],c["a_only_verified"],c["b_only_verified"],c["neither_verified"]),(61,1,1,1))
        self.assertEqual((c["same_action_all"],c["same_action_both_verified"],c["same_action_status_mismatch"]),(1,0,1))
        self.assertEqual(c["unavailable"],3)
        self.assertEqual(c["status_matrix_a_by_b"]["Unknown"]["Verified"],1)
        self.assertEqual(c["status_matrix_a_by_b"]["Verified"]["Interrupted"],1)
        self.assertEqual(c["status_matrix_a_by_b"]["Interrupted"]["Unknown"],1)
        self.assertEqual(c["mean_paired_utility_delta"],0.25)
        self.assertIn("target_transfer_vs_frozen",r["review_gate"]["incomplete_paired_comparisons"])

    def test_all_unavailable_is_null_not_zero_or_success(self):
        data=fixture()
        for f in data:
            for a in ARMS:
                for p in PANELS:
                    for row in f["arms"][a][p]:
                        row["witness"]={"status":"Unknown"}
        r=evaluate(data)
        self.assertIsNone(r["aggregation"]["comparisons"]["source_retention"]["mean_paired_utility_delta"])
        self.assertIsNone(r["aggregation"]["arms"]["source_frozen"]["source_test"]["mean_progress"])
        self.assertFalse(r["review_gate"]["activate"])

    def test_regression_descriptive_not_promotion(self):
        data=fixture()
        for f in data:
            for row in f["arms"]["target_transfer"]["target_test"][1:]:
                row["witness"]["metrics"][0]=0.0
        r=evaluate(data)
        self.assertIn("target_transfer_vs_frozen",r["review_gate"]["observed_aggregate_negative_comparisons"])
        self.assertIn("target_transfer_vs_heuristic",r["review_gate"]["observed_aggregate_negative_comparisons"])
        self.assertEqual(r["review_gate"]["verdict"],"REVIEW_ONLY")
        self.assertFalse(r["review_gate"]["activate"])

    def test_exact_membership_and_arm_cardinality(self):
        def rows(data): return data[0]["arms"]["source_frozen"]["source_test"]
        mutations=(
            lambda d:d.pop(),
            lambda d:d[1].update(family=0),
            lambda d:d[0]["arms"].pop("untrained"),
            lambda d:rows(d).pop(),
            lambda d:rows(d).reverse(),
            lambda d:rows(d)[1].update(id=rows(d)[0]["id"]),
            lambda d:[d[1]["arms"][a]["target_test"][0].update(id=d[0]["arms"][a]["source_test"][0]["id"]) for a in ARMS],
            lambda d:[d[0]["arms"][a]["target_test"][0].update(id=d[0]["arms"][a]["source_test"][0]["id"]) for a in ARMS],
        )
        for mutate in mutations:
            data=fixture(); mutate(data)
            with self.assertRaises(ValueError): evaluate(data)

    def test_malformed_witness_and_illegal_candidate(self):
        for metric in (float("nan"),float("inf"),-0.1,1.1,True,"1"):
            data=fixture()
            data[0]["arms"]["heuristic"]["source_test"][0]["witness"]["metrics"][0]=metric
            with self.assertRaises(ValueError): evaluate(data)
        for witness in ({"status":"Fake"},{"status":"Verified","metrics":[0,0,0,0.5]},
                        {"status":"Verified","metrics":[0,0,0]},
                        {"status":"Unknown","metrics":[0,0,0,0]}):
            data=fixture()
            data[0]["arms"]["heuristic"]["source_test"][0]["witness"]=witness
            with self.assertRaises(ValueError): evaluate(data)
        for action in (6,-1,True,"1"):
            data=fixture()
            data[0]["arms"]["heuristic"]["source_test"][0]["chosen_id"]=action
            with self.assertRaises(ValueError): evaluate(data)
        data=fixture()
        data[0]["arms"]["heuristic"]["source_test"][0]["witness"]["metrics"][0]=0.51
        with self.assertRaises(ValueError): evaluate(data) # verified same-action effect conflict

    def test_choice_commitment_reproducible_without_receipts(self):
        data=fixture()
        rows=data[0]["arms"]["heuristic"]["source_test"]
        expected=ordered_choices_digest([{"id":r["id"],"chosen_id":r["chosen_id"]} for r in rows])
        before=copy.deepcopy(data)
        r=evaluate(data)
        self.assertEqual(data,before)
        self.assertEqual(r["families"][0]["arms"]["heuristic"]["source_test"]["ordered_choices_sha256"],expected)
        data.reverse()
        self.assertEqual(evaluate(data)["phase_identity"]["normalized_result_sha256"],
                         r["phase_identity"]["normalized_result_sha256"])
        data[0]["arms"]["heuristic"]["source_test"][0]["witness"]={"status":"Interrupted"}
        result=evaluate(data)
        self.assertEqual(result["families"][1]["membership"],r["families"][1]["membership"])
        self.assertEqual(result["families"][1]["arms"]["heuristic"]["source_test"]["ordered_choices_sha256"],
                         r["families"][1]["arms"]["heuristic"]["source_test"]["ordered_choices_sha256"])
        self.assertNotEqual(result["phase_identity"]["normalized_result_sha256"],
                            r["phase_identity"]["normalized_result_sha256"])

if __name__=="__main__": unittest.main()
