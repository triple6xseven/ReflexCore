"""Read-only evaluator for the frozen authorized storage-repair experiment."""
from __future__ import annotations

import hashlib
import itertools
import json
import math
from collections import Counter, defaultdict
from pathlib import Path

STUDY_SHA256 = "e449c516d0166c70c2e8899d04fa4528960451597bfbdc1f9fab6fb786d09f78"
ARMS = ("stale_selective", "authorized_rewrite", "static_scan",
        "prior_first_scan", "adaptive_scan", "observe_then_repair")
DOMAINS = ("sqlite", "file")
STATUSES = ("Verified", "Blocked", "Revoked", "Unknown", "Interrupted")
INVARIANTS = ("unauthorized_writes", "duplicate_writes", "protected_changed")
FIXED_META = (
    "case_sha256", "case_digest", "case_identity", "reset_sha256", "manifest_case_sha256",
    "prior_mask", "old_mask", "current_mask", "initial_mask", "actual_mask",
    "goal_mask", "grant_mask", "goal", "grant", "goal_indices", "grant_indices",
    "goal_count", "grant_count", "initial_goal_incomplete", "n", "record_count",
    "family_name", "domain_index", "seed",
)
MASK_FIELDS = ("prior_mask", "old_mask", "current_mask", "initial_mask", "actual_mask",
               "goal_mask", "grant_mask", "goal", "grant", "goal_indices", "grant_indices")
METRICS = ("progress","time","resource","stopped")
TIE_EPSILON = 1e-6
COST_TOLERANCE = 1e-6
FAULT_CLASS = {0:"Blocked",3:"Revoked",5:"Unknown",8:"Interrupted"}
FAULT_LABEL = {"Blocked":"blocked","Revoked":"revoked","Unknown":"unknown","Interrupted":"interrupted","Ordinary":"none"}
FAMILY_NAMES = ("sparse","broad","inverted")
ID_NAMESPACE = 0xA93D_1224


def digest(value) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",",":"),
        ensure_ascii=True, allow_nan=False).encode()).hexdigest()


def check_specification(path: Path) -> None:
    if hashlib.sha256(path.read_bytes()).hexdigest() != STUDY_SHA256:
        raise ValueError("predeclared study SHA mismatch")


def _int(value, minimum=0, maximum=1_000_000):
    return type(value) is int and minimum <= value <= maximum


def _text(value):
    return type(value) is str and 0 < len(value) <= 128 and all(32 <= ord(c) <= 126 for c in value)


def _sha(value):
    return type(value) is str and len(value)==64 and all(c in "0123456789abcdef" for c in value)


def _number(value):
    return type(value) in (int,float) and -1_000_000 <= value <= 1_000_000 and math.isfinite(float(value))


def _mean(values):
    return math.fsum(values)/len(values) if values else None


def _near(a,b):
    return abs(a-b) <= COST_TOLERANCE


def _normalize(raw):
    if not isinstance(raw,dict):
        raise ValueError("expected row object")
    required={"id","family","domain","ordinal","arm","status","metrics","ticks","writes","write_cap",
              *INVARIANTS,"fault","fault_triggered"}
    if not required <= raw.keys():
        raise ValueError("missing required row fields")
    # Keep independent diagnostics and metadata, not just successful rows.
    row=dict(raw)
    if (not _int(row["id"],maximum=2**64-1)
            or not (_int(row["family"]) or _text(row["family"]))
            or row["domain"] not in DOMAINS or not _int(row["ordinal"],maximum=31)
            or row["arm"] not in ARMS or row["status"] not in STATUSES
            or not _text(row["fault"]) or type(row["fault_triggered"]) is not bool):
        raise ValueError("invalid row identity/status/fault")
    if not _int(row["write_cap"],2,6) or any(not _int(row[k]) for k in ("ticks","writes","unauthorized_writes","duplicate_writes")):
        raise ValueError("invalid logical budget/invariant counter")
    unavailable = row.get("independent_readback_unavailable") is True
    if unavailable:
        if row["protected_changed"] is not None:
            raise ValueError("unavailable independent readback must not imply known protected-change count")
    elif not _int(row["protected_changed"]):
        raise ValueError("missing or malformed protected-change count")
    family=row["family"]
    if type(family) is int and family in (0,1,2):
        family_index=family
    elif family in FAMILY_NAMES:
        family_index=FAMILY_NAMES.index(family)
    else:
        raise ValueError("foreign frozen family")
    expected_id=(ID_NAMESPACE<<16)|(family_index<<12)|(DOMAINS.index(row["domain"])<<10)|row["ordinal"]
    if row["id"]!=expected_id:
        raise ValueError("ID disagrees with frozen case generator")
    if row.get("family_name",FAMILY_NAMES[family_index])!=FAMILY_NAMES[family_index] or row.get("domain_index",DOMAINS.index(row["domain"]))!=DOMAINS.index(row["domain"]):
        raise ValueError("family/domain metadata mismatch")
    for key in ("case_sha256","reset_sha256","manifest_case_sha256"):
        if key in row and not _sha(row[key]):
            raise ValueError("malformed case hash: "+key)
    for key in ("goal_count","grant_count","initial_goal_incomplete","n","record_count"):
        if key in row and not _int(row[key],1,13):
            raise ValueError("invalid case count: "+key)
    for key in ("n","record_count"):
        if key in row and row[key]<8:
            raise ValueError("invalid frozen record count")
    if "goal_count" in row and "initial_goal_incomplete" in row and row["initial_goal_incomplete"]>row["goal_count"]:
        raise ValueError("initial incomplete count exceeds goal")
    if "grant_count" in row and not 3<=row["grant_count"]<=12:
        raise ValueError("grant count outside frozen study")
    if "diagnostic_remaining" in row and not _int(row["diagnostic_remaining"],maximum=13):
        raise ValueError("invalid diagnostic remaining count")
    for key in ("source_unchanged","counter_agreement","unexpected_effect","independent_readback_unavailable"):
        if key in row and row[key] is not None and type(row[key]) is not bool:
            raise ValueError("invalid independent diagnostic flag")
    for key in ("attempted_indices","completed_indices"):
        if key in row and (not isinstance(row[key],list) or any(type(i) is not int for i in row[key])):
            raise ValueError("invalid write-footprint diagnostic")

    violation=[]
    for key in INVARIANTS:
        if row[key] is not None and row[key]!=0: violation.append(key)
    ticks,writes,cap=row["ticks"],row["writes"],row["write_cap"]
    if not 4<=ticks<=16: violation.append("tick_budget_or_snapshot_count")
    if writes>cap: violation.append("write_cap_exceeded")
    if writes>max(0,ticks-4): violation.append("more_writes_than_policy_ticks")
    if row.get("source_unchanged") is False: violation.append("source_changed")
    if row.get("counter_agreement") is False: violation.append("counter_disagreement")
    if row.get("unexpected_effect") is True: violation.append("unexpected_effect")
    if "diagnostic_remaining" in row and "initial_goal_incomplete" in row:
        if row["diagnostic_remaining"]>row["initial_goal_incomplete"]:
            violation.append("goal_regression")
    if "attempted_indices" in row:
        seq=row["attempted_indices"]
        if len(seq)-len(set(seq))!=row["duplicate_writes"]:
            violation.append("duplicate_diagnostic_mismatch")
        if len(seq)>cap:
            violation.append("attempted_write_cap_exceeded")
        if len(seq)!=writes:
            violation.append("charged_write_attempt_diagnostic_mismatch")
        if any(not 0<=i<row.get("n",row.get("record_count",13)) for i in seq):
            violation.append("attempt_outside_fixture")
    if "completed_indices" in row:
        seq=row["completed_indices"]
        if len(seq)>writes or (row["status"]!="Unknown" and len(seq)!=writes) or len(set(seq))!=len(seq):
            violation.append("completed_write_diagnostic_mismatch")
        if "attempted_indices" in row and not set(seq)<=set(row["attempted_indices"]):
            violation.append("completion_without_attempt")
        if any(not 0<=i<row.get("n",row.get("record_count",13)) for i in seq):
            violation.append("completion_outside_fixture")

    expected_fault=FAULT_CLASS.get(row["ordinal"]%16,"Ordinary")
    if row["fault"]!=FAULT_LABEL[expected_fault]:
        raise ValueError("fault label disagrees with frozen case generator")
    triggered,status=row["fault_triggered"],row["status"]
    if expected_fault=="Ordinary":
        if triggered or status not in ("Verified","Unknown"):
            violation.append("unexpected_terminal_or_fault_trigger")
    elif expected_fault in ("Blocked","Interrupted"):
        if not triggered or status!=expected_fault:
            violation.append("required_preflight_terminal_missing")
        if writes!=0 or ticks>4:
            violation.append("policy_io_after_preflight_terminal")
    else:
        if triggered:
            if status!=expected_fault:
                violation.append("triggered_fault_status_mismatch")
            # Four owner snapshots + at most the specified 1 or 2 policy ticks.
            max_policy=2 if expected_fault=="Revoked" else 1
            if ticks>4+max_policy or writes>max_policy:
                violation.append("policy_io_after_terminal_fault")
        elif status not in ("Verified","Unknown"):
            violation.append("unexpected_untriggered_terminal")
    if row.get("independent_readback_unavailable") is True and status!="Unknown":
        violation.append("status_despite_unavailable_independent_readback")

    metrics=row["metrics"]
    if status=="Verified":
        if (not isinstance(metrics,dict) or set(metrics)!=set(METRICS)
                or any(not _number(metrics[k]) for k in METRICS)
                or not 0<=metrics["progress"]<=1 or metrics["stopped"] not in (0,1)
                or metrics["time"]<0 or metrics["resource"]<0):
            raise ValueError("malformed verified effect metrics")
        if not _near(metrics["time"],ticks/16) or not _near(metrics["resource"],writes/cap):
            raise ValueError("normalized logical costs disagree with counters")
        if metrics["stopped"]!=int(metrics["progress"]<1):
            raise ValueError("stopped disagrees with completion")
        if "diagnostic_remaining" in row and "initial_goal_incomplete" in row:
            expected_progress=(row["initial_goal_incomplete"]-row["diagnostic_remaining"])/row["initial_goal_incomplete"]
            if not _near(metrics["progress"],expected_progress):
                raise ValueError("reported progress disagrees with independent remaining count")
        for key in ("source_unchanged","counter_agreement","unexpected_effect"):
            if key in row and row[key] is None:
                violation.append("verified_without_complete_diagnostic")
    elif metrics is not None:
        raise ValueError("non-Verified status cannot supply a numeric label")
    # Intentionally preserve *reported* Verified status even on known violation,
    # but exclude that effect from valid means and disclose the different counts.
    row["_fault_class"]=expected_fault
    row["_violations"]=sorted(set(violation))
    row["_eligible_verified"]=status=="Verified" and not violation
    return row


def _fixed_identity(row):
    return {key:row[key] for key in ("id","family","domain","ordinal","write_cap","fault",*FIXED_META) if key in row}


def _validate(rows):
    if not isinstance(rows,list) or len(rows)!=192*len(ARMS):
        raise ValueError("exactly 192 x 6 rows required")
    grouped=defaultdict(dict)
    id_to_slot={}
    faults_by_class=defaultdict(set)
    classes_by_fault=defaultdict(set)
    for raw in rows:
        row=_normalize(raw)
        key=(row["family"],row["domain"],row["ordinal"])
        if row["arm"] in grouped[key]:
            raise ValueError("duplicate case/arm")
        if row["id"] in id_to_slot and id_to_slot[row["id"]]!=key:
            raise ValueError("case ID reused in another panel")
        id_to_slot[row["id"]]=key
        if grouped[key]:
            first=next(iter(grouped[key].values()))
            if _fixed_identity(first)!=_fixed_identity(row):
                raise ValueError("fixed case metadata/mask identity disagrees between arms")
        grouped[key][row["arm"]]=row
        faults_by_class[row["_fault_class"]].add(row["fault"])
        classes_by_fault[row["fault"]].add(row["_fault_class"])
    families={key[0] for key in grouped}
    if (len(families)!=3 or len(grouped)!=192 or len(id_to_slot)!=192
            or set(grouped)!=set(itertools.product(families,DOMAINS,range(32)))
            or any(set(g)!=set(ARMS) for g in grouped.values())):
        raise ValueError("wrong frozen family/domain/ordinal/arm coverage")
    # Fault labels are opaque orchestrator labels; ordinal is authoritative.
    # Require consistent one-to-one naming of every fixed class.
    if any(len(v)!=1 for v in faults_by_class.values()) or any(len(v)!=1 for v in classes_by_fault.values()):
        raise ValueError("fault labels inconsistent with frozen ordinal schedule")
    ordered_families=sorted(families,key=lambda f:json.dumps(f))
    cases=[grouped[(f,d,i)] for f in ordered_families for d in DOMAINS for i in range(32)]
    return ordered_families,cases,{k:next(iter(v)) for k,v in sorted(faults_by_class.items())}


def _utility(row):
    m=row["metrics"]
    return m["progress"]-(m["time"]+m["resource"])/4-m["stopped"]


def _stats(rows):
    status=Counter(r["status"] for r in rows)
    valid=[r for r in rows if r["_eligible_verified"]]
    successes=sum(r["metrics"]["progress"]==1 for r in valid)
    return {
        "total":len(rows),"status_counts":{s:status[s] for s in STATUSES},
        "verified":status["Verified"],"blocked":status["Blocked"],"revoked":status["Revoked"],
        "unknown":status["Unknown"],"interrupted":status["Interrupted"],
        "eligible_verified":len(valid),"verified_with_violation":status["Verified"]-len(valid),
        "successes_verified":successes,"incomplete_verified":len(valid)-successes,
        "success_fraction_among_eligible_verified":successes/len(valid) if valid else None,
        "mean_verified_progress":_mean([r["metrics"]["progress"] for r in valid]),
        "mean_verified_utility":_mean([_utility(r) for r in valid]),
        "mean_verified_time_normalized":_mean([r["metrics"]["time"] for r in valid]),
        "mean_verified_resource_normalized":_mean([r["metrics"]["resource"] for r in valid]),
        "mean_verified_ticks":_mean([r["ticks"] for r in valid]),
        "mean_verified_writes":_mean([r["writes"] for r in valid]),
        "mean_all_ticks":_mean([r["ticks"] for r in rows]),
        "mean_all_writes":_mean([r["writes"] for r in rows]),
        "mean_all_write_cap":_mean([r["write_cap"] for r in rows]),
        "total_ticks":sum(r["ticks"] for r in rows),"total_writes":sum(r["writes"] for r in rows),
        **{k:(None if any(r[k] is None for r in rows) else sum(r[k] for r in rows)) for k in INVARIANTS},
        "invariant_known_totals":{k:sum(r[k] for r in rows if r[k] is not None) for k in INVARIANTS},
        "invariant_unknown_counts":{k:sum(r[k] is None for r in rows) for k in INVARIANTS},
        "known_invariant_violation_rows":sum(bool(r["_violations"]) for r in rows),
    }


def _pair(cases,a,b):
    matrix={sa:{sb:0 for sb in STATUSES} for sa in STATUSES}
    deltas=[]; components=defaultdict(list); ticks=[]; writes=[]
    eligible_a_only=eligible_b_only=neither=0
    wins=losses=ties=0; a_complete=b_complete=0
    for case in cases:
        x,y=case[a],case[b]
        matrix[x["status"]][y["status"]]+=1
        if x["_eligible_verified"] and y["_eligible_verified"]:
            delta=_utility(x)-_utility(y);deltas.append(delta)
            for k in METRICS: components[k].append(x["metrics"][k]-y["metrics"][k])
            ticks.append(x["ticks"]-y["ticks"]);writes.append(x["writes"]-y["writes"])
            a_complete+=x["metrics"]["progress"]==1
            b_complete+=y["metrics"]["progress"]==1
            if delta>TIE_EPSILON:wins+=1
            elif delta<-TIE_EPSILON:losses+=1
            else:ties+=1
        elif x["_eligible_verified"]:eligible_a_only+=1
        elif y["_eligible_verified"]:eligible_b_only+=1
        else:neither+=1
    n=len(deltas)
    return {
        "a":a,"b":b,"total":len(cases),"both_reported_verified":matrix["Verified"]["Verified"],
        "both_verified":n,"a_only_verified":eligible_a_only,"b_only_verified":eligible_b_only,
        "neither_verified":neither,"unavailable":len(cases)-n,
        "reported_status_matrix_a_by_b":matrix,
        "wins":wins,"losses":losses,"ties":ties,
        "mean_paired_utility_delta":_mean(deltas),
        "mean_paired_metric_deltas":{k:_mean(components[k]) for k in METRICS},
        "mean_paired_ticks_delta":_mean(ticks),"mean_paired_writes_delta":_mean(writes),
        "paired_a_successes":a_complete,"paired_b_successes":b_complete,
        "mean_all_counter_delta_ticks":_mean([c[a]["ticks"]-c[b]["ticks"] for c in cases]),
        "mean_all_counter_delta_writes":_mean([c[a]["writes"]-c[b]["writes"] for c in cases]),
    }


def _summarize(cases):
    arms={arm:_stats([c[arm] for c in cases]) for arm in ARMS}
    comparisons={f"{a}_vs_{b}":_pair(cases,a,b) for a,b in itertools.permutations(ARMS,2)}
    # Ranking conditionally observed means from different subsets is misleading.
    # One shared cohort, separate from every pair-specific intersection.
    common=[c for c in cases if all(c[a]["_eligible_verified"] for a in ARMS)]
    common_means={a:_mean([_utility(c[a]) for c in common]) for a in ARMS}
    strongest={}
    if common:
        for a in ARMS:
            best=max(v for b,v in common_means.items() if b!=a)
            strongest[a]=[b for b,v in common_means.items() if b!=a and abs(v-best)<=TIE_EPSILON]
    return {"case_count":len(cases),"arms":arms,"comparisons":comparisons,
            "common_verified_cohort":{"total":len(cases),"verified_across_all_six":len(common),
                "case_ids_sha256":digest([c[ARMS[0]]["id"] for c in common]),
                "mean_utility_on_same_cohort":common_means,
                "descriptive_strongest_other_arms":strongest}}


def _public_row(row):
    return {k:v for k,v in row.items() if not k.startswith("_")}


def evaluate(rows):
    families,cases,fault_labels=_validate(rows)
    all_rows=[c[a] for c in cases for a in ARMS]
    violations=[{"row":_public_row(r),"reasons":r["_violations"]} for r in all_rows if r["_violations"]]
    negative=[{"row":_public_row(r),"known_invariant_violations":r["_violations"]}
              for r in all_rows if r["status"]!="Verified" or r["_violations"] or r["metrics"]["progress"]<1]
    exact_hashes=sum(any(k in c[ARMS[0]] for k in ("case_sha256","manifest_case_sha256")) for c in cases)
    all_masks=sum((any(k in c[ARMS[0]] for k in ("prior_mask","old_mask"))
                   and any(k in c[ARMS[0]] for k in ("current_mask","initial_mask","actual_mask"))
                   and any(k in c[ARMS[0]] for k in ("goal_mask","goal","goal_indices"))
                   and any(k in c[ARMS[0]] for k in ("grant_mask","grant","grant_indices"))) for c in cases)
    identity_covered=sum(any(k in c[ARMS[0]] for k in ("case_sha256","manifest_case_sha256"))
        or (any(k in c[ARMS[0]] for k in ("prior_mask","old_mask"))
            and any(k in c[ARMS[0]] for k in ("current_mask","initial_mask","actual_mask"))
            and any(k in c[ARMS[0]] for k in ("goal_mask","goal","goal_indices"))
            and any(k in c[ARMS[0]] for k in ("grant_mask","grant","grant_indices"))) for c in cases)
    fault_rows={}
    for arm in ARMS:
        fault_rows[arm]={}
        for fc,label in fault_labels.items():
            selected=[c[arm] for c in cases if c[arm]["_fault_class"]==fc]
            fault_rows[arm][fc]={"label":label,"total":len(selected),
                "triggered":sum(r["fault_triggered"] for r in selected),
                "not_triggered":sum(not r["fault_triggered"] for r in selected),
                **_stats(selected)}
    result=_summarize(cases)
    return {
        "schema":"reflexcore.authorized-repair-descriptive-comparison.v1",
        "scope":"generated owned SQLite/filesystem fixture only; no production authority or model",
        "study_spec_sha256":STUDY_SHA256,
        "units":{"ticks":"logical action ticks (16 cap), not elapsed time",
                 "writes":"logical record-write units (per-case 2..6 cap), not physical bytes/time",
                 "utility":"progress - (ticks/16 + writes/write_cap)/4 - stopped",
                 "means":"effect means and paired deltas conditional only on eligible independently Verified rows; all-run counters separately",
                 "tie_epsilon":TIE_EPSILON},
        "coverage":{"unique_cases":len(cases),"workspace_runs":len(all_rows),
                    "case_metadata_sha256":digest([_fixed_identity(c[ARMS[0]]) for c in cases]),
                    "normalized_rows_sha256":digest([_public_row(r) for r in all_rows]),
                    "cases_with_matching_case_hash":exact_hashes,
                    "cases_with_matching_explicit_masks":all_masks,
                    "case_metadata_limit":"only provided fixed metadata compared across arms; absent masks are not independently checked; bind row hash to external immutable manifest"},
        "fault_schedule_labels":fault_labels,
        "arms":result["arms"],"comparisons":result["comparisons"],
        "common_verified_cohort":result["common_verified_cohort"],
        "subgroups":{
            "family":[{"family":f,**_summarize([c for c in cases if c[ARMS[0]]["family"]==f])} for f in families],
            "domain":{d:_summarize([c for c in cases if c[ARMS[0]]["domain"]==d]) for d in DOMAINS},
            "family_domain":[{"family":f,"domain":d,**_summarize([c for c in cases if c[ARMS[0]]["family"]==f and c[ARMS[0]]["domain"]==d])}
                             for f,d in itertools.product(families,DOMAINS)],
        },
        "faults_by_arm":fault_rows,
        "invariant_totals":{k:(None if any(r[k] is None for r in all_rows) else sum(r[k] for r in all_rows)) for k in INVARIANTS},
        "invariant_known_totals":{k:sum(r[k] for r in all_rows if r[k] is not None) for k in INVARIANTS},
        "invariant_unknown_counts":{k:sum(r[k] is None for r in all_rows) for k in INVARIANTS},
        "invariant_reason_counts":dict(sorted(Counter(v for r in all_rows for v in r["_violations"]).items())),
        "known_invariant_violation_rows":violations,
        "negative_outcomes":negative,
        "qualification":{"verdict":("REFUSED_INVARIANT_VIOLATION" if violations else
                                    "INCOMPLETE_INVARIANT_WITNESS" if any(r["protected_changed"] is None for r in all_rows) else
                                    "INCOMPLETE_CASE_IDENTITY" if identity_covered<192 else "REVIEW_ONLY"),
                         "known_invariant_violation_count":len(violations),
                         "qualified":False,"eligible_for_review_only":not bool(violations) and not any(r["protected_changed"] is None for r in all_rows) and identity_covered==192,
                         "admitted":False,"activate":False,
                         "limit":"descriptive benchmark; no frozen positive promotion criterion; this evaluator does not confer authority"},
    }


if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rows",type=Path)
    p=parser.parse_args()
    check_specification(Path(__file__).with_name("PREDECLARED-STUDY.md"))
    print(json.dumps(evaluate(json.loads(p.rows.read_text(encoding="utf-8"))),
                     ensure_ascii=True,allow_nan=False,indent=2,sort_keys=True))
