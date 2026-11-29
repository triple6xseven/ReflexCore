"""Live tests and measurements for the owned-fixture entity tracking demo."""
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


def verify(root, *, interrupt=None):
    measured = observation.monitor_fixture(root, ["track"], interrupt=interrupt, interrupt_at=2)
    if interrupt == "cancel":
        assert measured is None
        return None

    stdout, workers, interrupted, metrics = measured
    report = json.loads(stdout)
    assert workers == 6, workers
    assert report["schema"] == "reflexcore.world.tracking.v1"
    assert report["foreground_preserved"] and report["model_calls"] == 0
    assert report["replacement_starts_empty"] and report["retired_frame_refused"]
    assert report["expired_value"]["availability"] == "stale"
    assert report["replacement_disk"]["value"] == "negative_control"
    assert all(protected not in stdout for protected in (b"saved.txt", b"discovery fixture v1", b"world negative control v1"))
    assert len(stdout.rstrip()) <= report["limits"]["output_bytes"]
    first, second = report["entities"]
    a, b = first["entity"]["id"], second["entity"]["id"]
    assert a != b and first["generation"] == 2 and second["generation"] == 1
    assert first["state"] == "disappeared" and second["state"] == "present"
    assert second["facts"]["independent_disk"]["reason"] == "artifact_missing"
    old_events = [item for item in report["changes"] if item["entity"] == a and item["generation"] == 1]
    new_events = [item for item in report["changes"] if item["entity"] == a and item["generation"] == 2]
    assert old_events[0]["kind"] == "appeared"
    assert old_events[-1]["kind"] == "disappeared" and old_events[-1]["sequence"] == 4
    assert [item["kind"] for item in new_events] == ["replaced", "appeared", "disappeared"]
    assert any(item["entity"] == b and item["kind"] == "appeared" for item in report["changes"])
    if interrupt == "stall":
        assert interrupted
        assert any(item["kind"] == "observation_lost" and item["sequence"] == 2 for item in old_events)
        assert any(item["kind"] == "observation_recovered" and item["sequence"] == 3 for item in old_events)
        return None
    assert all(item["kind"] != "observation_lost" for item in old_events)
    assert len(report["startup_us"]) == 3 and len(report["samples"]) == 7
    return dict(startup_us=report["startup_us"], samples=report["samples"],
                largest_change_bytes=max(len(json.dumps(item, separators=(",", ":"))) for item in report["changes"]),
                **metrics)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexWorldTracking-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        shutil.copyfile(observation.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        runs = [verify(root) for _ in range(4)]
        for run in runs:
            print(json.dumps(run))
        samples = [sample for run in runs for sample in run["samples"] if sample["owned_window_observed"]]
        print(json.dumps({
            "live_acquisitions":len(samples), "capture_p50_us":statistics.median(row["capture_us"] for row in samples),
            "update_p50_ns":statistics.median(row["update_ns"] for row in samples),
            "query_p50_ns":statistics.median(row["query_ns"] for row in samples),
            "startups":sum(len(run["startup_us"]) for run in runs),
        }))
        verify(root, interrupt="stall")
        verify(root, interrupt="cancel")
        if options.baseline:
            observation.check_prior_admission(root, options.baseline.resolve())
    print("Entity tracking passed the live owned-window lifecycle, stall/recovery and cancellation.")


if __name__ == "__main__":
    main()
