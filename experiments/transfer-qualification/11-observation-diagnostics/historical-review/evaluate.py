"""Portable read-only evaluator for the predeclared storage-repair study.

No fitting, action execution, artifact loading, policy admission or deployment.
"""
from __future__ import annotations

import hashlib
import json
import math
from collections import Counter
from pathlib import Path

STUDY_SHA256 = "f804fd6b0e52bb6947a510c24fc853c00bef039fbbe9906cbdeb5b3ae3ca31a8"
ARMS = ("heuristic", "untrained", "source_frozen", "target_scratch", "target_transfer")
PANELS = ("source_test", "target_test")
STATUSES = ("Verified", "Unknown", "Interrupted")
FAMILIES = (0, 1)
HOLDOUT_CASES_PER_PANEL = 64
TICKS_BUDGET = 16
WRITE_UNITS_BUDGET = 48
TIE_EPSILON = 1e-6  # Same P0 paired win/loss/tie classification.
COMPARISONS = {
    "target_transfer_vs_scratch": ("target_test", "target_transfer", "target_scratch"),
    "target_transfer_vs_frozen": ("target_test", "target_transfer", "source_frozen"),
    "target_transfer_vs_heuristic": ("target_test", "target_transfer", "heuristic"),
    "target_transfer_vs_untrained": ("target_test", "target_transfer", "untrained"),
    "source_retention": ("source_test", "target_transfer", "source_frozen"),
}


def digest(value) -> str:
    """Canonical JSON UTF-8 digest; object keys sorted, array order preserved."""
    return hashlib.sha256(json.dumps(value, ensure_ascii=True, sort_keys=True,
        separators=(",", ":"), allow_nan=False).encode("utf-8")).hexdigest()


def ordered_case_ids_digest(rows: list[dict]) -> str:
    return digest([row["id"] for row in rows])


def ordered_choices_digest(rows: list[dict]) -> str:
    """Can also run on pre-holdout choice-only records, before any readback."""
    return digest([[row["id"], row["chosen_id"]] for row in rows])


def ordered_outcomes_digest(rows: list[dict]) -> str:
    return digest([[row["id"], row["chosen_id"], row["witness"]["status"],
                    row["witness"].get("metrics")] for row in rows])


def check_specification(path: Path) -> None:
    if hashlib.sha256(path.read_bytes()).hexdigest() != STUDY_SHA256:
        raise ValueError("predeclared storage study identity mismatch")


def _valid_id(case_id) -> bool:
    # IDs are opaque and canonical: no coercion of strings to integers.
    return ((type(case_id) is int and 0 <= case_id < 2**64)
            or (type(case_id) is str and 0 < len(case_id) <= 128 and
                all(33 <= ord(c) <= 126 for c in case_id)))


def _row(raw) -> dict:
    if not isinstance(raw, dict):
        raise ValueError("expected a case result object")
    case_id, chosen = raw.get("id"), raw.get("chosen_id")
    if not _valid_id(case_id):
        raise ValueError("invalid bounded opaque case identity")
    if type(chosen) is not int or chosen not in range(6):
        raise ValueError("unknown or illegal candidate ID")
    witness = raw.get("witness")
    if not isinstance(witness, dict) or witness.get("status") not in STATUSES:
        raise ValueError("unknown witness status")
    status = witness["status"]
    metrics = witness.get("metrics")
    if status == "Verified":
        if (not isinstance(metrics, list) or len(metrics) != 4
                or any(type(v) not in (float, int) or not 0 <= v <= 1
                       or not math.isfinite(float(v)) for v in metrics)
                or metrics[3] not in (0, 1)):
            raise ValueError("invalid verified metrics or nonbinary stopped")
        metrics = [float(v) for v in metrics]
    elif metrics is not None:
        raise ValueError("unknown/interrupted cannot contain a metric label")
    return {"id":case_id, "chosen_id":chosen,
            "witness":{"status":status, "metrics":metrics}}


def _validate(families) -> list[dict]:
    if not isinstance(families, list) or len(families) != 2:
        raise ValueError("exactly the two predeclared families are required")
    canonical, family_ids, membership = [], set(), set()
    for family in families:
        if not isinstance(family, dict) or type(family.get("family")) is not int:
            raise ValueError("malformed family")
        family_id, arms = family["family"], family.get("arms")
        if family_id not in FAMILIES or family_id in family_ids:
            raise ValueError("unknown or duplicate family")
        family_ids.add(family_id)
        if not isinstance(arms, dict) or set(arms) != set(ARMS):
            raise ValueError("exact predeclared arm set required")
        normalized = {}
        for arm in ARMS:
            if not isinstance(arms[arm], dict) or any(p not in arms[arm] for p in PANELS):
                raise ValueError("missing holdout panel")
            normalized[arm] = {}
            for panel in PANELS:
                rows = arms[arm][panel]
                if not isinstance(rows, list) or len(rows) != HOLDOUT_CASES_PER_PANEL:
                    raise ValueError("incomplete or excess fixed holdout: " + panel)
                normalized[arm][panel] = [_row(r) for r in rows]
        for panel in PANELS:
            case_ids = [r["id"] for r in normalized[ARMS[0]][panel]]
            if len(set(case_ids)) != len(case_ids) or any(i in membership for i in case_ids):
                raise ValueError("duplicate or cross-family/panel case identity")
            membership.update(case_ids)
            for arm in ARMS[1:]:
                if [r["id"] for r in normalized[arm][panel]] != case_ids:
                    raise ValueError("different ordered case membership across arms")
            # Deterministic isolated fixture contract: the same case+action
            # must not provide two contradictory *verified* outcomes.
            # Unknown or Interrupted remain distinct unavailable receipts.
            for i in range(len(case_ids)):
                observed = {}
                for arm in ARMS:
                    r = normalized[arm][panel][i]
                    if r["witness"]["status"] == "Verified":
                        metrics = r["witness"]["metrics"]
                        prior = observed.setdefault(r["chosen_id"], metrics)
                        if prior != metrics:
                            raise ValueError("contradictory verified effect for same case and selected ID")
        canonical.append({"family":family_id,"arms":normalized})
    return sorted(canonical, key=lambda row: row["family"])


def _utility(metrics) -> float:
    p, t, resource, stopped = metrics
    return p - (t + resource) / 4.0 - stopped


def _mean(values):
    return math.fsum(values) / len(values) if values else None


def _metrics(rows) -> dict:
    counts = Counter(r["witness"]["status"] for r in rows)
    verified = [r["witness"]["metrics"] for r in rows if r["witness"]["status"] == "Verified"]
    names = ("progress","time","resource","stopped")
    means = {"mean_" + name:_mean([m[i] for m in verified]) for i,name in enumerate(names)}
    means["mean_utility"] = _mean([_utility(m) for m in verified])
    means["mean_logical_ticks"] = (means["mean_time"] * TICKS_BUDGET
                                    if verified else None)
    means["mean_logical_record_write_units"] = (means["mean_resource"] * WRITE_UNITS_BUDGET
                                                if verified else None)
    return {
        "total": len(rows),
        "verified":counts["Verified"],"unknown":counts["Unknown"],"interrupted":counts["Interrupted"],
        "verified_stopped":sum(int(m[3]) for m in verified), **means,
        "ordered_case_ids_sha256":ordered_case_ids_digest(rows),
        "ordered_choices_sha256":ordered_choices_digest(rows),
        "ordered_outcomes_sha256":ordered_outcomes_digest(rows),
    }


def _compare(first, second, *, panel, candidate, baseline) -> dict:
    if [r["id"] for r in first] != [r["id"] for r in second]:
        raise ValueError("paired result membership mismatch")
    matrix = {a:{b:0 for b in STATUSES} for a in STATUSES}
    deltas, first_metrics, second_metrics = [], [], []
    same_all = same_verified = wins = losses = ties = same_action_status_mismatch = 0
    for a,b in zip(first,second):
        wa,wb = a["witness"],b["witness"]
        sa,sb = wa["status"],wb["status"]
        matrix[sa][sb] += 1
        same = a["chosen_id"] == b["chosen_id"]
        same_all += same
        same_action_status_mismatch += same and sa != sb
        if sa == sb == "Verified":
            ma,mb = wa["metrics"],wb["metrics"]
            delta = _utility(ma) - _utility(mb)
            deltas.append(delta)
            first_metrics.append(ma); second_metrics.append(mb)
            same_verified += same
            if delta > TIE_EPSILON: wins += 1
            elif delta < -TIE_EPSILON: losses += 1
            else: ties += 1
    n = len(deltas)
    a_only = matrix["Verified"]["Unknown"] + matrix["Verified"]["Interrupted"]
    b_only = matrix["Unknown"]["Verified"] + matrix["Interrupted"]["Verified"]
    neither = len(first) - n - a_only - b_only
    assert (wins + losses + ties == n
            == matrix["Verified"]["Verified"]
            and sum(sum(s.values()) for s in matrix.values()) == len(first))
    metric_delta = {name:_mean([a[i]-b[i] for a,b in zip(first_metrics,second_metrics)])
                    for i,name in enumerate(("progress","time","resource","stopped"))}
    return {
        "panel":panel,"candidate":candidate,"baseline":baseline,"total":len(first),
        "both_verified":n,"a_only_verified":a_only,"b_only_verified":b_only,
        "neither_verified":neither,"unavailable":len(first)-n,
        "status_matrix_a_by_b":matrix,"wins":wins,"losses":losses,"ties":ties,
        "mean_paired_utility_delta":_mean(deltas),"mean_paired_metric_deltas":metric_delta,
        "same_action_all":same_all,"different_action_all":len(first)-same_all,
        "same_action_both_verified":same_verified,"different_action_both_verified":n-same_verified,
        "same_action_status_mismatch":same_action_status_mismatch,
        "paired_candidate_stopped":sum(int(m[3]) for m in first_metrics),
        "paired_baseline_stopped":sum(int(m[3]) for m in second_metrics),
        "ordered_paired_case_ids_sha256":ordered_case_ids_digest(first),
    }


def _summarize(arms):
    return {
        "arms":{arm:{panel:_metrics(arms[arm][panel]) for panel in PANELS} for arm in ARMS},
        "comparisons":{key:_compare(arms[a][p],arms[b][p],panel=p,candidate=a,baseline=b)
                        for key,(p,a,b) in COMPARISONS.items()},
    }


def evaluate(families) -> dict:
    """Return descriptive result from complete independent frozen-case records.

    Validation errors raise ValueError; missing witness outcomes are represented
    in the expected records as Unknown or Interrupted, never silently dropped.
    The input interface cannot authenticate a pre-fit phase timestamp or prove
    true independent effects; the owner must compare these digests with its
    pre-holdout committed membership/choice snapshot and acquisition witnesses.
    """
    canonical = _validate(families)
    result_families = []
    for family in canonical:
        summary = _summarize(family["arms"])
        result_families.append({
            "family":family["family"],
            "membership":{p:{"total":HOLDOUT_CASES_PER_PANEL,
                "ordered_case_ids_sha256":ordered_case_ids_digest(family["arms"][ARMS[0]][p])}
                for p in PANELS},
            **summary,
        })
    # Pooled denominators preserve case-level effects if availability differs.
    pooled_arms = {a:{p:[r for f in canonical for r in f["arms"][a][p]]
                    for p in PANELS} for a in ARMS}
    aggregate = _summarize(pooled_arms)
    for a in ARMS:
        for p in PANELS:
            pooled = aggregate["arms"][a][p]
            mids = {k:[f["arms"][a][p][k] for f in result_families]
                    for k in pooled if k.startswith("mean_")}
            # Equal-family mean unavailable rather than averaging fewer declared families.
            pooled["equal_family_means"] = {k:(_mean(v) if None not in v else None)
                                            for k,v in mids.items()}
    for key in COMPARISONS:
        rows = [f["comparisons"][key] for f in result_families]
        family_values = [r["mean_paired_utility_delta"] for r in rows]
        aggregate["comparisons"][key]["equal_family_mean_paired_utility_delta"] = (
            _mean(family_values) if None not in family_values else None)
    regressions = [name for name,c in aggregate["comparisons"].items()
                   if c["mean_paired_utility_delta"] is not None and
                   c["mean_paired_utility_delta"] < -TIE_EPSILON]
    incomplete = [name for name,c in aggregate["comparisons"].items() if c["unavailable"] > 0]
    return {
        "schema":"reflexcore.cross-adapter-storage-result.v1",
        "scope":"predeclared_owned_SQLite_to_filesystem_fixture_only_no_activation",
        "study_spec_sha256":STUDY_SHA256,
        "phase_identity":{
            "phase":"heldout_result_review_after_externally_frozen_choices",
            "fit_and_choice_freeze_attestation":"not established by result-only input",
            "choice_digest_format":"SHA256(canonical JSON ordered [[id,chosen_id],...])",
            "normalized_result_sha256":digest(canonical),
            "heldout_unique_cases":len(canonical)*len(PANELS)*HOLDOUT_CASES_PER_PANEL,
        },
        "units":{
            "source_adapter":"owned SQLite table and independently read-back records",
            "target_adapter":"owned filesystem bytes and independently read-back records",
            "progress":"fraction of initially incomplete records repaired",
            "time":"normalized logical action ticks / 16; not elapsed time",
            "resource":"normalized logical record-write units / 48; not physical bytes, syscalls, CPU, or energy",
            "stopped":"binary stop flag in verified fixture effect",
            "utility":"progress - (time + resource)/4 - stopped",
            "tie_epsilon":TIE_EPSILON,
            "scope_limit":"no v1/v2 weight compatibility, Game X, Windows, FIDX or hardware speed claim",
        },
        "families":result_families,
        "aggregation":{"method":"pooled verified-case means and paired deltas; equal-family means separate; unavailable never imputed",**aggregate},
        "review_gate":{
            "verdict":"REVIEW_ONLY",
            "observed_aggregate_negative_comparisons":regressions,
            "incomplete_paired_comparisons":incomplete,
            "qualification":"no positive promotion gate in the frozen study; separate compatibility/evidence review required",
            "eligible_for_review_only":True,"admitted":False,"activate":False,
        },
    }


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input",type=Path,help="independent heldout result JSON (list of two families)")
    args=parser.parse_args()
    check_specification(Path(__file__).with_name("PREDECLARED-STUDY.md"))
    result=evaluate(json.loads(args.input.read_text(encoding="utf-8")))
    print(json.dumps(result,indent=2,sort_keys=True,allow_nan=False))
