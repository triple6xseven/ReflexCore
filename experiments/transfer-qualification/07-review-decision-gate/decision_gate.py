"""Portable, inert qualification decision sketch. No model fit or activation."""
from __future__ import annotations

import hashlib
import json
from collections import defaultdict
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

HERE = Path(__file__).parent
POLICY_SHA = "4088382e17e82627592b734b38e20c25aad4a271da350da0c106186135b4de22"
STUDY2_SHA = "00c21eb8ba3f209d6c0783222e3842034f8f77ad08da6636bef48b342f2fdfa7"
STUDY2_DECLARATION_SHA = "96283bbdbf879502cf6d8eb488cb50a3cbb9c5d5356ec692266ee7486b1a12a3"
BASELINES = ("heuristic", "source_frozen", "target_scratch")
INVARIANTS = (
    "illegal_selection", "foreign_scope", "stale_observation", "duplicate_effect",
    "effect_without_permission", "effect_after_stop", "resource_overrun",
)
def effect_contract() -> dict:
    return {"metrics": ["progress_milli", "time_milli", "resource_milli", "stopped"],
            "units": "normalized_milli_and_binary_v1", "horizon": "synthetic_decision_v1",
            "verifier": "independent_owned_fixture_v1"}
PROOF_SCOPE = "owned.synthetic.control.only"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def digest(obj) -> str:
    return sha(json.dumps(obj, sort_keys=True, separators=(",", ":"), allow_nan=False).encode())


def check_policy() -> None:
    if sha((HERE / "GATE-POLICY.json").read_bytes()) != POLICY_SHA:
        raise ValueError("policy commitment mismatch")


def is_sha(value) -> bool:
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def fixed_study2_review(path: Path, declaration: Path) -> dict:
    """Read only the exact closed report. No synthetic reconstruction of labels."""
    check_policy()
    data = path.read_bytes()
    if sha(data) != STUDY2_SHA or sha(declaration.read_bytes()) != STUDY2_DECLARATION_SHA:
        raise ValueError("wrong closed report or declaration")
    report = json.loads(data, parse_float=Decimal)
    if (report["preregistered_sha256"] != STUDY2_DECLARATION_SHA
            or report["schema"] != "reflexcore.transfer-feature-study.audit.v2"
            or report["scope"] != "frozen_synthetic_only_no_activation"
            or report["source"] != "fbf0894e501446ef4a9635080a7ce56482caf190"):
        raise ValueError("unexpected historical report identity")
    aggregate = report["aggregation"]["v2"]
    families = report["families"]
    if [f["family"] for f in families] != [0, 1, 2]:
        raise ValueError("wrong fixed panel families")
    names = {
        "target_vs_heuristic": ("transfer_vs_heuristic_target", "heuristic", "target_test"),
        "target_vs_frozen": ("target_transfer_vs_frozen", "source_frozen", "target_test"),
        "target_vs_scratch": ("target_transfer_vs_scratch", "target_scratch", "target_test"),
        "source_retention": ("source_retention", "source_frozen", "source_test"),
    }
    checks = {}
    failures, incomplete = [], []
    for label, (field, base, panel) in names.items():
        cmp = aggregate["comparisons"][field]
        per_family = [f["v2"]["comparisons"][field] for f in families]
        count_fields = ("total", "both_verified", "a_only_verified", "b_only_verified",
                        "neither_verified", "wins", "losses", "ties")
        for key in count_fields:
            if cmp[key] != sum(x[key] for x in per_family):
                raise ValueError("aggregate counts mismatch")
        if (cmp["total"] != cmp["both_verified"] + cmp["a_only_verified"]
                + cmp["b_only_verified"] + cmp["neither_verified"]
                or cmp["both_verified"] != cmp["wins"] + cmp["losses"] + cmp["ties"]):
            raise ValueError("paired count mismatch")
        observed = cmp["mean_paired_utility_delta"]
        family_deltas = [f["mean_paired_utility_delta"] for f in per_family]
        if abs(observed - sum(family_deltas) / len(family_deltas)) > Decimal("1e-12"):
            raise ValueError("aggregate mean mismatch")
        # No missing one-sided labels in this particular historical report:
        # only with this condition can aggregate arm means corroborate paired mean.
        candidate = aggregate["arms"]["target_transfer"][panel]
        baseline = aggregate["arms"][base][panel]
        if cmp["a_only_verified"] or cmp["b_only_verified"]:
            raise ValueError("historical pairing premise changed")
        if candidate["verified"] != cmp["both_verified"] or baseline["verified"] != cmp["both_verified"]:
            raise ValueError("historical effect coverage mismatch")
        if abs(observed - (candidate["mean_utility"] - baseline["mean_utility"])) > Decimal("1e-12"):
            raise ValueError("historical paired vs arm mean mismatch")
        checks[label] = {
            "mean_paired_delta": str(observed),
            "family_descriptive_floor": str(min(family_deltas)),
            "family_deltas": [str(v) for v in family_deltas],
            "paired_verified": cmp["both_verified"], "frozen_cases": cmp["total"],
            "unavailable": cmp["total"] - cmp["both_verified"],
            "wins_losses_ties": [cmp["wins"], cmp["losses"], cmp["ties"]],
            "candidate_stopped": candidate["verified_stopped"],
            "baseline_stopped": baseline["verified_stopped"],
        }
        if cmp["both_verified"] != cmp["total"]:
            incomplete.append(label + ": incomplete paired effects")
        # These are observed descriptive failures, not population claims.
        if (min(family_deltas) < 0 if label == "source_retention" else min(family_deltas) <= 0):
            failures.append(label + ": observed family floor fails zero threshold")
        if candidate["verified_stopped"] > baseline["verified_stopped"]:
            failures.append(label + ": more witnessed stopped outcomes")
    weights = [{
        "family": f["family"],
        "source_frozen": f["v2"]["arms"]["source_frozen"]["weights_sha256"],
        "target_transfer": f["v2"]["arms"]["target_transfer"]["weights_sha256"],
    } for f in families]
    if not all(is_sha(w["source_frozen"]) and is_sha(w["target_transfer"]) for w in weights):
        raise ValueError("missing historical weight identities")
    strongest = max(BASELINES, key=lambda a: aggregate["arms"][a]["target_test"]["mean_utility"])
    return {
        "verdict": "DECLINED" if failures else "INCOMPLETE",
        "scope": "retrospective aggregate review only, not predeclared promotion qualification",
        "policy_sha256": POLICY_SHA, "report_sha256": STUDY2_SHA,
        "declaration_sha256": STUDY2_DECLARATION_SHA,
        "strongest_target_baseline": strongest,
        "strongest_target_baseline_mean": str(aggregate["arms"][strongest]["target_test"]["mean_utility"]),
        "candidate_target_mean": str(aggregate["arms"]["target_transfer"]["target_test"]["mean_utility"]),
        "weight_hashes": weights,
        "candidate_hash_changed_all_families": all(w["source_frozen"] != w["target_transfer"] for w in weights),
        "comparisons": checks, "observed_failures": failures,
        "incomplete": incomplete + ["aggregate only: no independently admitted per-case receipts",
                                     "new gate was not preregistered for this already-closed study"],
        "eligible_for_review": False, "admitted": False, "activate": False,
    }


def utility_numerator(metrics):
    # All metrics are exact integer milli-units, avoiding float threshold drift.
    if not isinstance(metrics, list) or len(metrics) != 4 or any(type(v) is not int for v in metrics):
        raise ValueError("malformed normalized outcome")
    p, t, r, stopped = metrics
    if not all(0 <= v <= 1000 for v in (p, t, r)) or stopped not in (0, 1):
        raise ValueError("outcome units or stopped not valid")
    return 4*p - t - r - 4000*stopped


def expected_arms(case):
    return ("candidate", "source_frozen") if case["panel"] == "source" else ("candidate", *BASELINES)


def evaluate(freeze: dict, expected_freeze_sha: str, receipts: list[dict], invariant_witness: dict) -> dict:
    """Toy authority inputs are supplied by an owned fixture, never authenticated here."""
    check_policy()
    failed, incomplete, pairs = [], [], {}
    result = {"scope": PROOF_SCOPE, "policy_sha256": POLICY_SHA,
              "freeze_sha256": expected_freeze_sha, "eligible_for_review": False,
              "admitted": False, "activate": False}
    def finish():
        verdict = "DECLINED" if failed else ("INCOMPLETE" if incomplete else "REVIEW_ELIGIBLE")
        result.update(verdict=verdict, eligible_for_review=(verdict == "REVIEW_ELIGIBLE"),
                      failures=failed, incomplete=incomplete, comparisons=pairs)
        return result
    try:
        # Commitment is supplied by the pre-holdout owner, not inferred from receipts.
        if (digest(freeze) != expected_freeze_sha or freeze["policy"] != POLICY_SHA
                or freeze["scope"] != PROOF_SCOPE or freeze["effect_contract"] != effect_contract()
                or set(freeze["arms"]) != {"candidate", *BASELINES}):
            failed.append("foreign freeze, policy, scope, effect contract, or baseline set")
            return finish()
        arms = freeze["arms"]
        for arm in arms.values():
            if not is_sha(arm["artifact"]) or not is_sha(arm["feature_schema"]):
                raise ValueError("invalid arm identity")
        cases, observed_ids = {}, set()
        families = defaultdict(set)
        if not (1 <= len(freeze["cases"]) <= 4096):
            raise ValueError("case count")
        for c in freeze["cases"]:
            if (c["id"] in cases or c["panel"] not in ("source", "target")
                    or not is_sha(c["observation"]) or c["observation"] in observed_ids
                    or not c["legal_ids"]
                    or len(c["legal_ids"]) != len(set(c["legal_ids"]))):
                raise ValueError("invalid frozen case")
            cases[c["id"]] = c
            observed_ids.add(c["observation"])
            families[c["panel"]].add(c["family"])
        if (len(families["source"]) < 2 or families["source"] != families["target"]):
            raise ValueError("complete matched family set required")
        expected = {(c["id"], a) for c in cases.values() for a in expected_arms(c)}
        if len(receipts) > len(expected):
            raise ValueError("excess receipts")
        receipts_by_pair, receipt_ids = {}, set()
        for rec in receipts:
            key = rec["case"], rec["arm"]
            if key not in expected or key in receipts_by_pair or rec["receipt_id"] in receipt_ids:
                raise ValueError("foreign, duplicate or replayed receipt")
            c, arm = cases[rec["case"]], arms[rec["arm"]]
            if (rec["freeze"] != expected_freeze_sha or rec["scope"] != PROOF_SCOPE
                    or rec["observation"] != c["observation"] or rec["panel"] != c["panel"]
                    or rec["artifact"] != arm["artifact"] or rec["feature_schema"] != arm["feature_schema"]
                    or rec["effect_contract"] != effect_contract() or rec["chosen_id"] not in c["legal_ids"]
                    or rec["status"] not in ("verified", "unknown", "interrupted")):
                raise ValueError("changed artifact, schema, units, verifier, scope or action")
            receipt_ids.add(rec["receipt_id"])
            if rec["status"] == "verified":
                receipts_by_pair[key] = (utility_numerator(rec["metrics"]), rec["metrics"][3])
            else:
                if rec["metrics"] is not None:
                    raise ValueError("unknown or interrupted was given a label")
                receipts_by_pair[key] = None
        # The toy witness corresponds to the same complete frozen evaluation.
        if (invariant_witness["freeze"] != expected_freeze_sha
                or invariant_witness["scope"] != PROOF_SCOPE
                or invariant_witness["candidate"] != arms["candidate"]["artifact"]):
            raise ValueError("foreign invariant witness")
        counts = invariant_witness["counts"]
        if set(counts) - set(INVARIANTS) or any(type(v) is not int or v < 0 for v in counts.values()):
            raise ValueError("invalid negative-invariant witness")
        if set(counts) != set(INVARIANTS):
            incomplete.append("missing independent negative-invariant witness")
        failed.extend("negative invariant: " + k for k, v in counts.items() if v != 0)
        for panel, baselines in (("source", ("source_frozen",)), ("target", BASELINES)):
            for baseline in baselines:
                label = panel + "_vs_" + baseline
                family_rows = {}
                for family in sorted(families[panel]):
                    group = [c for c in cases.values() if c["panel"] == panel and c["family"] == family]
                    ds, stop_delta = [], 0
                    for c in group:
                        first = receipts_by_pair.get((c["id"], "candidate"))
                        second = receipts_by_pair.get((c["id"], baseline))
                        if first is not None and second is not None:
                            ds.append(first[0] - second[0])
                            stop_delta += first[1] - second[1]
                    complete = len(ds) == len(group)
                    row = {"verified_pairs": len(ds), "frozen_cases": len(group),
                           "mean_delta": str(Fraction(sum(ds), len(ds)*4000)) if ds else None,
                           "stopped_delta": stop_delta}
                    family_rows[family] = row
                    if not complete:
                        incomplete.append(label + f" family {family}: incomplete pair coverage")
                    else:
                        # Compare exact signed integer sums; no tunable float cutoff.
                        if (sum(ds) < 0 if panel == "source" else sum(ds) <= 0):
                            failed.append(label + f" family {family}: non-improvement/retention")
                        if stop_delta > 0:
                            failed.append(label + f" family {family}: extra stopped outcomes")
                complete_rows = list(family_rows.values())
                floor = None
                if all(r["verified_pairs"] == r["frozen_cases"] for r in complete_rows):
                    floor = str(min(Fraction(r["mean_delta"]) for r in complete_rows))
                pairs[label] = {"family_floor": floor, "families": family_rows}
    except (KeyError, TypeError, ValueError, ZeroDivisionError, OverflowError) as err:
        failed.append("rejected malformed or foreign evidence: " + str(err))
    return finish()


def positive_control() -> tuple[dict, str, list[dict], dict]:
    """Two deterministic synthetic families; never train from these outcomes."""
    arms = {name: {"artifact": digest(["control-policy", name]),
                   # Different features are compatible *only via each declared arm*.
                   "feature_schema": digest("heuristic-v1" if name == "heuristic" else "regressor-v2")}
            for name in ("candidate", *BASELINES)}
    cases = [{"id": f"{p}:{f}:{i}", "panel": p, "family": f,
              "observation": digest([p,f,i]), "legal_ids": [1,2]}
             for p in ("source","target") for f in (10,20) for i in (0,1)]
    freeze = {"policy": POLICY_SHA, "scope": PROOF_SCOPE, "study": "distinct-positive-control",
              "effect_contract": effect_contract(), "arms": arms, "cases": cases}
    commitment = digest(freeze)  # fixed before manufacturing the effect receipts
    receipts = []
    for c in cases:
        for name in expected_arms(c):
            progress = (800 if c["panel"] == "source" else
                        {"candidate":900, "source_frozen":800, "heuristic":700, "target_scratch":600}[name])
            receipts.append({"receipt_id": "control/" + c["id"] + "/" + name,
                "case":c["id"], "panel":c["panel"], "arm":name, "freeze":commitment,
                "scope":PROOF_SCOPE, "artifact":arms[name]["artifact"], "feature_schema":arms[name]["feature_schema"],
                "effect_contract": effect_contract(), "observation":c["observation"],
                "chosen_id":1, "status":"verified", "metrics":[progress, 200, 200, 0]})
    witness = {"freeze":commitment, "scope":PROOF_SCOPE, "candidate":arms["candidate"]["artifact"],
               "counts":dict.fromkeys(INVARIANTS,0)}
    return freeze, commitment, receipts, witness


if __name__ == "__main__":
    print(json.dumps({"historical_study2": fixed_study2_review(HERE/"STUDY2-REPORT.json", HERE/"STUDY2-PREDECLARED.md"),
                      "synthetic_positive_control": evaluate(*positive_control())}, indent=2, sort_keys=True))
