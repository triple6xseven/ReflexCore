"""Windows acceptance and measurements for the read-only World State Goal preview."""
import argparse
import importlib.util
import json
import math
from pathlib import Path
import shutil
import statistics
import tempfile

SOURCE = Path(__file__).with_name("Test-WorldObservation.py")
SPEC = importlib.util.spec_from_file_location("world_acceptance", SOURCE)
observation = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(observation)

COPY = ["editor.create_document", "artifact.verify_saved_text", "artifact.derive_text", "artifact.verify_derived"]
TIMINGS = ["acquisition_us", "state_query_ns", "reconciliation_ns", "input_ns", "route_ns", "applicability_ns"]


def verify(root, profile, goal="derive-copy", interrupt=None):
    measured = observation.monitor_fixture(root, ["plan", profile, goal], interrupt=interrupt)
    if interrupt == "cancel":
        assert measured is None
        return None
    stdout, workers, interrupted, metrics = measured
    assert workers == (3 if profile == "lifecycle" else 1), workers
    assert len(stdout.rstrip()) <= 16384
    assert all(token not in stdout for token in (b"saved.txt", b"discovery fixture v1", b"negative control v1"))
    report = json.loads(stdout)
    assert report["foreground_preserved"] and report["model_calls"] == 0
    assert report["workflow_adapter"] == "winforms-background"
    observations = report["samples"]
    initial = observations[0]
    p = initial["planning"]
    assert p["schema"] == "reflexcore.world.plan.v1" and p["authority"] == "inspection_only"
    assert p["revision"]["verifier"]["version"] == 1
    if interrupt == "stall":
        assert interrupted and p["outcome"] == "fresh_observation_required"
        assert p["route"] is None and initial["applicability"] == "no_proposal"
        return None
    if profile in ("matching", "lifecycle"):
        assert p["input"]["truth"] and p["input"]["predicate"] == "equals_fixture_expected"
        assert p["input"]["owned_artifact_present"]
        assert p["revision"]["evaluated_us"] <= p["revision"]["valid_until_us"]
        assert initial["applicability"] == "current_for_inspection"
        if goal == "confirm-expected":
            assert p["outcome"] == "goal_already_satisfied" and p["route"] == []
        else:
            assert p["outcome"] == "plan_proposed"
            assert [edge["id"] for edge in p["route"]] == COPY
            assert all(edge["version"] == 1 for edge in p["route"])
            assert all(a["to"] == b["from"] for a, b in zip(p["route"], p["route"][1:]))
    else:
        assert p["input"] is None and p["route"] is None
        assert initial["applicability"] == "no_proposal"
        if profile == "mismatching":
            assert p["outcome"] == "planning_blocked" and p["reason"] == "reconciliation_conflict"
        else:
            assert p["outcome"] == "fresh_observation_required"
            assert p["reconciliation"]["reason"] == ("artifact_missing" if profile == "empty" else "artifact_unreadable")
    if profile == "lifecycle":
        assert [row["phase"] for row in observations] == ["initial", "expired", "refreshed", "replacement"]
        assert [row["planning"]["outcome"] for row in observations] == [
            "plan_proposed", "fresh_observation_required", "plan_proposed", "plan_proposed"]
        revisions = [row["planning"]["revision"] for row in observations]
        assert revisions[0]["sequence"] == revisions[1]["sequence"] == 1
        assert revisions[2]["sequence"] == 2 and revisions[3]["sequence"] == 1
        assert revisions[-1]["entity"]["id"] == revisions[0]["entity"]["id"]
        assert revisions[-1]["entity"]["generation"] != revisions[0]["entity"]["generation"]
        assert observations[1]["timings"]["acquisition_us"] == 0
        assert report["lifecycle"] == {
            "initial_after_expiry": "expired",
            "initial_after_new_frame": "superseded",
            "refreshed_after_retirement": "generation_retired",
            "refreshed_after_replacement": "generation_replaced",
        }
    return dict(initial["timings"], startup_us=report["startup_us"][0],
                plan_bytes=len(json.dumps(p, separators=(",", ":"))), **metrics)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexWorldPlanning-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        shutil.copyfile(observation.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        trials = [verify(root, "matching") for _ in range(20)]
        summary = {"samples": len(trials)}
        for field in TIMINGS:
            values = sorted(t[field] for t in trials)
            summary[field] = {"p50": statistics.median(values), "p95": values[math.ceil(.95 * len(values)) - 1]}
        for field in ["startup_us", "plan_bytes", "bytes", "wall_ms",
                      "sampled_tree_private_bytes", "sampled_tree_cpu_ms"]:
            values = [t[field] for t in trials]
            summary[field] = {"min": min(values), "max": max(values)}
        print(json.dumps(summary))
        verify(root, "matching", "confirm-expected")
        for profile in ("mismatching", "empty", "unreadable", "lifecycle"):
            verify(root, profile)
        verify(root, "matching", interrupt="stall")
        verify(root, "matching", interrupt="cancel")
        if options.baseline:
            observation.check_prior_admission(root, options.baseline.resolve())
    print("Live World State planning, read-only worker, expiry, replacement and cancellation checks passed.")


if __name__ == "__main__":
    main()
