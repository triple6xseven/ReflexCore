"""Read-only historical application of prior conservative decision criteria.

This is NOT a qualification run, policy admission or deployment.
"""
from __future__ import annotations
import argparse
import collections
import hashlib
import json
from pathlib import Path
import evaluate

HERE = Path(__file__).parent
POLICY_SHA = "4088382e17e82627592b734b38e20c25aad4a271da350da0c106186135b4de22"
EVALUATOR_SHA = "0da1913fbf3435576d8ba723a38491b6f005453dd24c56f294cd61deb1508a36"
INPUT_SHA = {
    "report.json":"883b14d451471142156b205fc161d0047736625c2bea8be5aea57491921b02a5",
    "phase-commitment.json":"532f7dd0a0fd287a0418e24ca531ee270060e57af7b90fea51947bb149f40e3c",
    "manifest-commitment.json":"0cdb06ab507f74ecf281857d4f20f19fe04f06fcfb43067d10110bcce60ae423",
    "frozen-choices.json":"3c06c09a4476c69f28028b491e730ed931b162c893a33afb9b3121e1dd87ed63",
    "verified-holdout-receipts.json":"2bac33484dce2325a1c9ae9d3782eaeef3f5f3dc21c6c3e08de4dbfbe6d9a451",
}
TARGET_COMPARISONS = ("target_transfer_vs_heuristic","target_transfer_vs_frozen","target_transfer_vs_scratch")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pinned(dir, name):
    data = (dir/name).read_bytes()
    require(sha(data) == INPUT_SHA[name], "foreign or altered closed artifact: " + name)
    return json.loads(data)


def historical_review(directory: Path) -> dict:
    require(sha((HERE/"GATE-POLICY.json").read_bytes()) == POLICY_SHA,"prior policy changed")
    require(sha((HERE/"evaluate.py").read_bytes()) == EVALUATOR_SHA,"evaluator changed")
    r = pinned(directory,"report.json")
    phase = pinned(directory,"phase-commitment.json")
    manifest = pinned(directory,"manifest-commitment.json")
    choices = pinned(directory,"frozen-choices.json")
    receipts = pinned(directory,"verified-holdout-receipts.json")
    require(r["activation"] is False,"unexpected activation claim")
    require(r["commitments"] == phase and phase["phase"] == "choices_frozen_before_holdout"
            and manifest["phase"] == "pre_acquisition","phase record mismatch")
    for field in manifest.keys() - {"phase"}:
        require(manifest[field] == phase[field],"manifest commitment drift: "+field)
    require(evaluate.digest(choices) == phase["selection_sha256"],"choice commitment mismatch")
    require(evaluate.digest(receipts) == r["receipt_sha256"],"receipt commitment mismatch")
    # Verify the canonical hashes of the remaining committed inputs, without
    # exposing fixture bytes in the assessment.
    for name,key in (("frozen-manifest.json","manifest_sha256"),
                     ("prior-readback.json","prior_readback_sha256"),
                     ("training-and-holdout-observations.json","training_observation_sha256")):
        data=json.loads((directory/name).read_bytes())
        require(evaluate.digest(data) == phase[key],"committed input mismatch: "+name)
    require(len(receipts)==len(choices["families"])==2,"family count mismatch")
    matches=0
    choice_counts={}
    for f,c in zip(receipts,choices["families"]):
        require(f["family"]==c["family"],"frozen family mismatch")
        f_counts={}
        for arm in evaluate.ARMS:
            f_counts[arm]={}
            for panel in evaluate.PANELS:
                rows=f["arms"][arm][panel]
                selected=[{"id":x["id"],"chosen_id":x["chosen_id"]} for x in rows]
                require(selected==c["arms"][arm][panel],"choice/receipt order mismatch")
                matches+=len(selected)
                f_counts[arm][panel]=dict(collections.Counter(x["chosen_id"] for x in selected))
        choice_counts[str(f["family"])]=f_counts
    require(matches==1280,"receipt cardinality mismatch")
    # Recompute the entire result from retained raw receipts using the exact
    # previously qualified result-only evaluator. No fixture execution.
    computed=evaluate.evaluate(receipts)
    require(computed==r["evaluation"],"retained evaluation differs from recomputation")
    ag=computed["aggregation"]
    checks={}
    rejected=[]; incomplete=[]
    for name,c in ag["comparisons"].items():
        family_deltas=[f["comparisons"][name]["mean_paired_utility_delta"] for f in computed["families"]]
        floor=min(family_deltas) if None not in family_deltas else None
        row={
            "baseline":c["baseline"],"mean_paired_delta":c["mean_paired_utility_delta"],
            "observed_family_floor":floor,"observed_family_deltas":family_deltas,
            "verified_pairs":c["both_verified"],"frozen_pairs":c["total"],
            "unavailable":c["unavailable"],"status_matrix":c["status_matrix_a_by_b"],
            "wins_losses_ties":[c["wins"],c["losses"],c["ties"]],
            "same_action_all":c["same_action_all"],"same_action_both_verified":c["same_action_both_verified"],
            "candidate_stopped":c["paired_candidate_stopped"],"baseline_stopped":c["paired_baseline_stopped"],
            "observed_strict_target_improvement":(None if name=="source_retention" or floor is None else floor>0),
            "observed_source_nondecrease":(None if name!="source_retention" or floor is None else floor>=0),
            "complete_coverage":c["both_verified"]==c["total"],
        }
        checks[name]=row
        if name in TARGET_COMPARISONS and floor is not None and floor<=0:
            rejected.append(name+": no strictly positive observed family floor")
        if name=="source_retention" and floor is not None and floor<0:
            rejected.append(name+": observed source retention loss")
        if c["paired_candidate_stopped"]>c["paired_baseline_stopped"]:
            rejected.append(name+": more observed stopped outcomes")
        if c["both_verified"]!=c["total"]:
            incomplete.append(name+": missing full paired verified coverage")
    # This codec/study differs from prior toy gate's exact milli-unit fixture,
    # and result-only records cannot confer the old gate's authentic authority.
    incomplete.extend([
        "closed historical study: no preregistered positive promotion gate",
        "v3 normalized logical fractions not prior toy exact milli-unit compatibility qualification",
        "no independent complete production negative-invariant/authority witness in report",
    ])
    baseline_means={a:ag["arms"][a]["target_test"]["mean_utility"] for a in evaluate.ARMS if a!="target_transfer"}
    top=max(baseline_means.values())
    strongest=[name for name,mean in baseline_means.items() if mean==top]
    weights=[]
    for t in r["training"]:
        data=t["training"]
        weights.append({"family":t["family"],
            "source_frozen":data["source"]["final_weights_sha256"],
            "target_scratch":data["target_scratch"]["final_weights_sha256"],
            "target_transfer":data["target_transfer"]["final_weights_sha256"],
            "transfer_weights_changed":data["target_transfer"]["weights_changed"],
            "matched_target_training_receipts":data["target_scratch"]["episodes_sha256"]==data["target_transfer"]["episodes_sha256"],
            "matched_target_samples":data["target_scratch"]["samples"]==data["target_transfer"]["samples"]})
    require(all(w["source_frozen"]!=w["target_transfer"] and w["target_scratch"]!=w["target_transfer"]
                and w["transfer_weights_changed"] and w["matched_target_training_receipts"] and w["matched_target_samples"]
                for w in weights),"unexpected training identity change")
    # No path to REVIEW_ELIGIBLE: this is a retrospective read-only artifact.
    return {
        "schema":"reflexcore.storage-v3-historical-decision-review.v1",
        "scope":"historical conservative screen only; not preregistered qualification or admission",
        "policy_sha256":POLICY_SHA,"input_file_sha256":INPUT_SHA,
        "preregister_sha256":phase["preregister_sha256"],
        "canonical_choices_sha256":phase["selection_sha256"],
        "canonical_receipts_sha256":r["receipt_sha256"],
        "normalized_result_sha256":computed["phase_identity"]["normalized_result_sha256"],
        "all_frozen_choice_receipt_records_matched":matches,"evaluation_reproduced_exactly":True,
        "phase_commitments_consistent":True,
        "phase_limit":"retained commitment identities agree; this retrospective reviewer did not observe chronology",
        "strongest_target_baselines_tied":strongest,"strongest_target_mean":top,
        "candidate_target_mean":ag["arms"]["target_transfer"]["target_test"]["mean_utility"],
        "weights":weights,
        "choice_counts_by_family":choice_counts,
        "comparisons":checks,
        "observed_non_improvement_reasons":rejected,"incomplete_requirements":incomplete,
        "original_descriptive_verdict":computed["review_gate"]["verdict"],
        "original_descriptive_review_only":computed["review_gate"]["eligible_for_review_only"],
        "verdict":"DECLINED" if rejected else "INCOMPLETE",
        "eligible_for_review":False,"admitted":False,"activate":False,
        "limitations":"owned SQLite/file fixtures; logical ticks/write units; no Windows/physical speed/other domains claim",
    }


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("result_directory",type=Path)
    a=p.parse_args()
    print(json.dumps(historical_review(a.result_directory),sort_keys=True,indent=2,allow_nan=False))
