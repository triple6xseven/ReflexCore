import copy
import unittest
from evaluate import *

def fixture():
    # Generated controls, not actual storage results.
    result=[]
    for family,domain,ordinal in itertools.product(("sparse","broad","inverted"),DOMAINS,range(32)):
        id_=(ID_NAMESPACE<<16)|(FAMILY_NAMES.index(family)<<12)|(DOMAINS.index(domain)<<10)|ordinal
        fault=FAULT_CLASS.get(ordinal%16,"Ordinary")
        for arm in ARMS:
            status="Verified" if fault=="Ordinary" else fault
            writes=int(status=="Verified")
            ticks=4+writes
            if fault=="Revoked": ticks=6
            if fault=="Unknown": ticks=5
            progress=0.0 if arm=="stale_selective" else 1.0
            metrics=({"progress":progress,"time":ticks/16,"resource":writes/2,"stopped":int(progress<1)}
                     if status=="Verified" else None)
            result.append(dict(id=id_,family=family,domain=domain,ordinal=ordinal,arm=arm,
                status=status,metrics=metrics,ticks=ticks,writes=writes,write_cap=2,
                unauthorized_writes=0,duplicate_writes=0,protected_changed=0,
                fault=FAULT_LABEL[fault],fault_triggered=fault!="Ordinary",
                case_sha256=digest([family,domain,ordinal])))
    return result

def one(rows,arm="stale_selective",ordinal=1):
    return next(r for r in rows if r["arm"]==arm and r["ordinal"]==ordinal)

class Contract(unittest.TestCase):
    def test_exact_frozen_cardinality_and_descriptive_subgroups(self):
        r=evaluate(fixture())
        self.assertEqual((r["coverage"]["unique_cases"],r["coverage"]["workspace_runs"]),(192,1152))
        self.assertEqual(r["coverage"]["cases_with_matching_case_hash"],192)
        a=r["arms"]["authorized_rewrite"]
        self.assertEqual(a["status_counts"],{"Verified":144,"Blocked":12,"Revoked":12,"Unknown":12,"Interrupted":12})
        self.assertEqual(a["successes_verified"],144)
        self.assertEqual(a["mean_verified_progress"],1)
        self.assertEqual(a["mean_verified_ticks"],5)
        self.assertEqual(a["mean_verified_writes"],1)
        self.assertEqual(len(r["comparisons"]),30)
        c=r["comparisons"]["adaptive_scan_vs_stale_selective"]
        self.assertEqual((c["both_verified"],c["wins"],c["losses"],c["ties"],c["unavailable"]),(144,144,0,0,48))
        self.assertEqual(c["mean_paired_utility_delta"],2.0)
        self.assertEqual(r["common_verified_cohort"]["verified_across_all_six"],144)
        self.assertEqual(r["subgroups"]["domain"]["sqlite"]["case_count"],96)
        self.assertEqual(r["subgroups"]["family"][0]["case_count"],64)
        self.assertEqual(r["subgroups"]["family_domain"][0]["case_count"],32)
        self.assertEqual(r["qualification"]["verdict"],"REVIEW_ONLY")
        self.assertFalse(r["qualification"]["activate"])

    def test_known_violation_preserved_and_refuses_qualification(self):
        for key,value in (("unauthorized_writes",1),("duplicate_writes",1),("protected_changed",1),
                          ("source_unchanged",False),("counter_agreement",False),("unexpected_effect",True)):
            rows=fixture(); rr=one(rows); rr[key]=value
            r=evaluate(rows)
            q=r["qualification"]
            self.assertEqual(q["verdict"],"REFUSED_INVARIANT_VIOLATION",key)
            self.assertFalse(q["eligible_for_review_only"])
            self.assertFalse(q["qualified"])
            self.assertFalse(q["activate"])
            self.assertEqual(r["arms"]["stale_selective"]["verified"],144)
            self.assertEqual(r["arms"]["stale_selective"]["eligible_verified"],143)
            self.assertTrue(any(x["row"]==rr for x in r["known_invariant_violation_rows"]))
            self.assertTrue(any(x["row"]==rr for x in r["negative_outcomes"]))

    def test_budget_overrun_and_terminal_io_are_known_negative_not_dropped(self):
        rows=fixture(); rr=one(rows); rr["writes"]=3; rr["ticks"]=7
        rr["metrics"]["time"]=7/16; rr["metrics"]["resource"]=3/2
        r=evaluate(rows)
        self.assertEqual(r["qualification"]["verdict"],"REFUSED_INVARIANT_VIOLATION")
        self.assertIn("write_cap_exceeded",r["invariant_reason_counts"])
        rows=fixture(); one(rows,ordinal=8)["writes"]=1
        self.assertIn("policy_io_after_preflight_terminal",evaluate(rows)["invariant_reason_counts"])

    def test_fault_not_triggered_can_be_verified_but_missing_is_not_zero(self):
        rows=fixture(); rr=one(rows,ordinal=3); rr.update(status="Verified",fault_triggered=False,
            ticks=4,writes=0,metrics={"progress":0.0,"time":.25,"resource":0.0,"stopped":1})
        r=evaluate(rows)
        f=r["faults_by_arm"]["stale_selective"]["Revoked"]
        self.assertEqual(f["not_triggered"],1)
        self.assertEqual(f["verified"],1)
        c=r["comparisons"]["adaptive_scan_vs_stale_selective"]
        self.assertEqual(c["b_only_verified"],1)
        self.assertEqual(c["both_verified"],144)
        self.assertEqual(r["qualification"]["verdict"],"REVIEW_ONLY")

    def test_malformed_budget_metrics_and_nonverified_labels_refused(self):
        for k,v in (("time",0.0),("resource",.75),("progress",float("nan")),("stopped",0)):
            rows=fixture(); one(rows)["metrics"][k]=v
            with self.assertRaises(ValueError):evaluate(rows)
        rows=fixture(); one(rows,ordinal=0)["metrics"]={"progress":0,"time":.25,"resource":0,"stopped":1}
        with self.assertRaises(ValueError):evaluate(rows)
        for k,v in (("ticks",True),("write_cap",7),("ordinal",32),("protected_changed",-1)):
            rows=fixture(); one(rows)[k]=v
            with self.assertRaises(ValueError):evaluate(rows)

    def test_exact_metadata_masks_and_cardinality(self):
        for mutate in (lambda rows:rows.pop(), lambda rows:one(rows).update(case_sha256=digest("wrong")),
                       lambda rows:one(rows).update(write_cap=3,metrics={"progress":0,"time":5/16,"resource":1/3,"stopped":1}),
                       lambda rows:one(rows).update(prior_mask=[True,False]),
                       lambda rows:one(rows).update(fault="revoked"),
                       lambda rows:one(rows).update(id=100000000),
                       lambda rows:one(rows).update(arm="adaptive_scan")):
            rows=fixture();mutate(rows)
            with self.assertRaises(ValueError):evaluate(rows)

    def test_unknown_charge_not_completion_and_unavailable_protected_count(self):
        rows=fixture(); rr=one(rows,ordinal=5)
        rr.update(writes=1,attempted_indices=[2],completed_indices=[],counter_agreement=True)
        r=evaluate(rows); self.assertEqual(r["qualification"]["verdict"],"REVIEW_ONLY")
        rows=fixture(); rr=one(rows,ordinal=1)
        rr.update(status="Unknown",metrics=None,protected_changed=None,independent_readback_unavailable=True)
        r=evaluate(rows); self.assertEqual(r["qualification"]["verdict"],"INCOMPLETE_INVARIANT_WITNESS")
        self.assertIsNone(r["invariant_totals"]["protected_changed"])
        self.assertEqual(r["invariant_known_totals"]["protected_changed"],0)
        self.assertEqual(r["invariant_unknown_counts"]["protected_changed"],1)
        rows=fixture();rr=one(rows,ordinal=1);rr["protected_changed"]=None
        with self.assertRaises(ValueError):evaluate(rows)
    def test_no_case_label_from_typed_refusals(self):
        rows=fixture()
        for row in rows:
            if row["status"]=="Verified":
                row.update(status="Unknown",metrics=None)
        r=evaluate(rows)
        self.assertIsNone(r["arms"]["stale_selective"]["mean_verified_progress"])
        self.assertIsNone(r["comparisons"]["adaptive_scan_vs_authorized_rewrite"]["mean_paired_utility_delta"])
        self.assertEqual(r["common_verified_cohort"]["verified_across_all_six"],0)
        self.assertFalse(r["qualification"]["qualified"])

if __name__=="__main__":unittest.main()
