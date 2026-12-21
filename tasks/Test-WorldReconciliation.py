"""Windows qualification for sequential UI and disk reconciliation in an isolated root."""
import argparse
import importlib.util
import json
from pathlib import Path
import shutil
import statistics
import tempfile

SOURCE = Path(__file__).with_name("Test-WorldObservation.py")
SPEC = importlib.util.spec_from_file_location("world_acceptance", SOURCE)
observation = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(observation)

EXPECTED = {
    "matching": ("agreement", "both_match_expected", "known", "match"),
    "mismatching": ("disagreement", "ui_matches_disk_differs", "known", "negative_control"),
    "empty": ("insufficient_evidence", "artifact_missing", "unavailable", None),
    "unrecognized": ("insufficient_evidence", "disk_unrecognized", "unknown", None),
    "unreadable": ("insufficient_evidence", "artifact_unreadable", "unknown", None),
}


def verify(root, profile, interrupt=None):
    measured = observation.monitor_fixture(root, ["reconcile", profile], interrupt=interrupt)
    if interrupt == "cancel":
        assert measured is None
        return None
    stdout, workers, interrupted, metrics = measured
    assert workers == 2 and len(stdout.rstrip()) <= 8192
    assert all(value not in stdout for value in (
        b"saved.txt", b"discovery fixture v1", b"world negative control v1", b"unrecognized fixture sample v1"))
    rows = json.loads(stdout)
    first, second = [row["verdict"] for row in rows]
    assert first["entity"] == second["entity"] and first["session"] == second["session"]
    assert [item["sequence"] for item in (first, second)] == [1, 2]
    outcome, reason, availability, disk_value = EXPECTED[profile]
    for number, row in enumerate(rows):
        v = row["verdict"]
        assert v["schema"] == "reflexcore.world.reconciliation.v1"
        assert v["predicate"] == "equals_fixture_expected"
        assert v["verifier"]["id"] == "bounded_ordinal_disk_readback_v1"
        assert v["verifier"]["adapter"] == "winforms" and v["verifier"]["version"] == 1
        assert row["foreground_preserved"] and row["model_calls"] == 0
        span = v["capture"]
        assert (span["start_us"] <= span["ui"]["start_us"] <= span["ui"]["end_us"] <= span["disk"]["start_us"]
                <= span["disk"]["end_us"] <= span["ownership_recheck_us"] <= span["assessed_us"])
        assert span["witness_checks_passed"]
        assert v["disk"]["observed"]["availability"] == availability
        assert v["disk"]["observed"].get("value") == disk_value
        if interrupt == "stall" and number == 0:
            assert interrupted and v["decision"]["outcome"] == "insufficient_evidence"
            assert v["ui"]["observed"]["reason"] == "provider_timeout"
            continue
        assert v["decision"] == {"outcome": outcome, "reason": reason}, v
        assert v["ui"]["observed"]["value"] == "expected"
    if interrupt is None:
        return {
            "profile": profile, "startup_us": rows[0]["startup_us"],
            "capture_us": [row["capture_us"] for row in rows],
            "query_ns": [row["query_ns"] for row in rows],
            "reconciliation_ns": [row["reconciliation_ns"] for row in rows],
            "verdict_bytes": [len(json.dumps(row["verdict"], separators=(",", ":"))) for row in rows],
            **metrics,
        }
    return None


def compare_acquisition(root, baseline):
    candidate = observation.EXE
    groups = {"checkpoint_b": [], "checkpoint_c": []}
    try:
        for _ in range(3):
            for label, executable in (("checkpoint_b", baseline), ("checkpoint_c", candidate)):
                observation.EXE = executable
                groups[label].extend(observation.observed(root, "matching")["capture_us"])
    finally:
        observation.EXE = candidate
    print(json.dumps({label: {"captures":len(values), "capture_p50_us":statistics.median(values)}
                      for label, values in groups.items()}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexWorldReconciliation-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        shutil.copyfile(observation.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        runs = [verify(root, profile) for profile in EXPECTED for _ in range(2)]
        for run in runs:
            print(json.dumps(run))
        samples = [sample for run in runs for sample in run["capture_us"]]
        print(json.dumps({
            "captures": len(samples), "commands":len(runs), "capture_p50_us":statistics.median(samples),
            "capture_max_us":max(samples),
            "query_p50_ns":statistics.median(value for run in runs for value in run["query_ns"]),
            "reconciliation_p50_ns":statistics.median(value for run in runs for value in run["reconciliation_ns"]),
        }))
        verify(root, "matching", interrupt="stall")
        verify(root, "matching", interrupt="cancel")
        if options.baseline:
            compare_acquisition(root, options.baseline.resolve())
            observation.check_prior_admission(root, options.baseline.resolve())
    print("World State reconciliation passed all five fixture profiles, timeout recovery and cancellation.")


if __name__ == "__main__":
    main()
