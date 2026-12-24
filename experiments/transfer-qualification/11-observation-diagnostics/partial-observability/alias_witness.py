#!/usr/bin/env python3
"""Constructed partial-observability counterexample; no frozen holdout read or fit."""
import argparse
import hashlib
import json
import pathlib
import sys
from fractions import Fraction

parser=argparse.ArgumentParser()
parser.add_argument("--study-source", type=pathlib.Path, required=True)
parser.add_argument("--report", type=pathlib.Path, required=True)
args=parser.parse_args()
sys.dont_write_bytecode=True
sys.path.insert(0,str(args.study_source.resolve()))
import study

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def make_pair(panel,n,id_base):
    # This construction is analytic, not selected from old study cases:
    # stale selective action repairs the old wrong index in A but misses B.
    old=(False,)+(True,)*(n-1)
    states=(old,(True,)*(n-1)+(False,))
    out=[]
    for j,current in enumerate(states):
        identity=id_base+j
        expected=tuple(study.payload(identity,i,"expected") for i in range(n))
        initial=tuple(expected[i] if current[i] else study.payload(identity,i,"wrong") for i in range(n))
        out.append(study.Case(99,panel,j+1,identity,1,old,current,expected,initial))
    return out

def utility(metrics):
    # All progress/stopped are binary in this witness, and logical operation
    # counts read from output metrics are exactly recoverable integers.
    p,t,r,s=metrics
    ticks,writes=round(t*study.TICKS),round(r*study.RESOURCE)
    assert abs(t-ticks/study.TICKS)<1e-12 and abs(r-writes/study.RESOURCE)<1e-12
    assert p in (0,1) and s in (0,1)
    return Fraction(int(p))-((Fraction(ticks,study.TICKS)+Fraction(writes,study.RESOURCE))/4)-int(s)

def rational(x):
    return {"exact":str(x),"decimal":float(x)}

def scenario(panel,n,id_base):
    pair=make_pair(panel,n,id_base)
    prior=[study.acquire_prior(c) for c in pair]
    observations=[study.observe(c) for c in pair]
    # The model scorer sees only the candidate features plus legal mask, not
    # case ID, current hidden mask, actual payload bytes or target metrics.
    assert observations[0]["candidates"]==observations[1]["candidates"]
    assert prior[0]["mask"]==prior[1]["mask"]==list(pair[0].old)
    assert pair[0].current!=pair[1].current
    values=[]
    rows=[]
    for c,obs,pread in zip(pair,observations,prior):
        outcomes=[study.execute(c,obs,a) for a in range(6)]
        assert all(r["witness"]["status"]=="Verified" for r in outcomes)
        assert [r["chosen_id"] for r in outcomes]==list(range(6))
        us=[utility(r["witness"]["metrics"]) for r in outcomes]
        best=max(us)
        chosen_best=min(i for i,u in enumerate(us) if u==best)
        values.append(us)
        rows.append({"case":c.manifest(),
                    "independent_prior_readback":pread,
                    "verified_outcomes":outcomes,"utilities":[rational(u) for u in us],
                    "oracle_best_with_current_truth":chosen_best,
                    "oracle_utility":rational(best)})
    bests=[max(v) for v in values]
    regrets=[[(b-u) for u in v] for b,v in zip(bests,values)]
    mean_regrets=[sum(r[a] for r in regrets)/len(regrets) for a in range(6)]
    worst_regrets=[max(r[a] for r in regrets) for a in range(6)]
    # Only lower IDs of bit-identical candidate features can be selected by
    # exact feature-only scoring and the declared lower-ID tie.
    representatives=[]
    for c in observations[0]["candidates"]:
        if not any(observations[0]["candidates"][j]["features"]==c["features"] for j in representatives):
            representatives.append(c["id"])
    shared=min(representatives,key=lambda a:(mean_regrets[a],a))
    minimax=min(representatives,key=lambda a:(worst_regrets[a],a))
    assert mean_regrets[shared]>0 and rows[0]["oracle_best_with_current_truth"]!=rows[1]["oracle_best_with_current_truth"]
    return {"backend":study.backend_for(pair[0]).__name__,"record_count":n,
            "constructed_not_frozen_panel":True,
            "same_prior_and_age":True,"observations_have_identical_candidate_features_and_legal_masks":True,
            "common_candidates":observations[0]["candidates"],"cases":rows,
            "candidate_feature_equivalence_representatives_by_lower_id":representatives,
            "mean_oracle_regret_by_shared_action":[rational(x) for x in mean_regrets],
            "worst_oracle_regret_by_shared_action":[rational(x) for x in worst_regrets],
            "minimum_mean_regret_action":shared,
            "minimum_mean_regret_equal_case_weights":rational(mean_regrets[shared]),
            "minimax_regret_action":minimax,"minimax_regret":rational(worst_regrets[minimax])}

result={
    "scope":"constructed independent owned SQLite/filesystem observation-alias controls; no model fit, no existing holdout read, no generalization",
    "source_sha256":{n:sha(args.study_source/n) for n in ("study.py","sqlite_adapter.py","file_adapter.py","effect_verifier.py")},
    "construction":"At age 1, previous incomplete set is {0}. Actual incomplete set is {0} in A, or {last} in B. Exactly one incomplete in each actual state.",
    "source_test_minimum_n":scenario("SourceTest",6,0xe741000000000001),
    "target_test_minimum_n":scenario("TargetTest",8,0xe741000000000101),
}
# Keep private host paths out of report; user sees only source file digests.
with args.report.open("x", encoding="utf-8") as f:
    json.dump(result,f,indent=2,sort_keys=True,allow_nan=False);f.write("\n")
for key in ("source_test_minimum_n","target_test_minimum_n"):
    r=result[key]
    print(key,r["backend"],"n",r["record_count"])
    print(" best action A/B",*[c["oracle_best_with_current_truth"] for c in r["cases"]])
    for c in r["cases"]:print(" utilities",*[u["exact"] for u in c["utilities"]])
    print(" shared choice",r["minimum_mean_regret_action"],
          "mean regret",r["minimum_mean_regret_equal_case_weights"],
          "minimax",r["minimax_regret"],"representatives",r["candidate_feature_equivalence_representatives_by_lower_id"])
