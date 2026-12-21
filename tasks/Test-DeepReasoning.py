"""Deep fixture qualification. Resource deferral is never semantic success."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

SOURCE = Path(__file__).with_name("Test-FocusedReasoning.py")
spec = importlib.util.spec_from_file_location("focused_harness", SOURCE)
harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(harness)
MODEL = "qwen3-vl:4b-instruct"


def frozen_cases():
    path = harness.native.REPO / "docs/DEEP-CASES.md"
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("| held-"):
            yield [value.strip() for value in line.split("|")[1:-1]]


def check_graph(report, contract):
    assert report["status"] == "proposed", report
    nodes = report["proposed_nodes"]
    first, second, condition = (("inspect", "copy", "match") if contract == "match-first"
                                else ("copy", "inspect", "always"))
    assert [node["contract"] for node in nodes] == [
        {"id": 1, "goal": first, "version": 1, "after": 0, "when": "always"},
        {"id": 2, "goal": second, "version": 1, "after": 1, "when": condition},
    ]
    inspect, copy = nodes if contract == "match-first" else nodes[::-1]
    assert inspect["source"] == "owned_original" and inspect["effect_status"] == "observed_original"
    assert copy["destination"] == "separate_execution_fixture" and copy["effect_status"] == "predicted_only"
    assert [edge["id"] for edge in copy["planning"]["route"]] == [
        "editor.create_document", "artifact.verify_saved_text", "artifact.derive_text", "artifact.verify_derived"
    ]
    assert inspect["planning"]["route"] == []
    current = [node["planning"]["revision"] for node in nodes]
    for key in ["session", "entity", "sequence", "source_compatibility", "verifier"]:
        assert current[0][key] == current[1][key]
    if report["mode"] == "model":
        original = report["revision_used_for_inference"]
        for key in ["session", "entity", "source_compatibility", "verifier"]:
            assert original[key] == current[0][key]
        assert current[0]["sequence"] == original["sequence"] + report["refreshed_for_validation"]


def read_deep(root, args):
    report, workers, measurements = harness.run(root, ["deep", *args])
    assert report["schema"] == "reflexcore.cognitive.deep.v1"
    assert report["authority"] == "inspection_only"
    assert report["usage"]["model_calls"] <= 1 and report["usage"]["refreshes_started"] <= 1
    assert workers == report["usage"]["observations_started"]
    return report, measurements


def native_refusal(report):
    return (report["status"] == "unsupported_intent"
            and report["proposed_nodes"] == []
            and report["usage"]["model_calls"] == 0
            and report["provider"]["generation_requested"] is False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Run the native checks only. Skip semantic qualification.")
    args = parser.parse_args()
    cases = list(frozen_cases())
    assert len(cases) == len({row[0] for row in cases}) == 8
    assert sum(expected.startswith("provider graph") for _, _, _, expected in cases) == 4
    correct = 0
    deferrals = 0
    failures = 0
    model_requests = 0
    with tempfile.TemporaryDirectory(prefix="ReflexDeepAcceptance-") as directory:
        root = Path(directory)
        (root / "tools").mkdir()
        shutil.copyfile(harness.native.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        for contract in ("match-first", "copy-first"):
            report, measurements = read_deep(root, ["structured", contract])
            check_graph(report, contract)
            assert report["usage"]["model_calls"] == 0 and report["foreground_preserved"]
            print(json.dumps({"structured": contract, "planning_us": report["planning_us"], **measurements}), flush=True)
        historical = root / "historical-deep.json"
        historical.write_text(json.dumps(report), encoding="utf-8")
        for command in (["agent", "plan", str(historical)], ["agent", "compose-claimed"]):
            assert subprocess.run([str(harness.native.EXE), *command], cwd=root,
                                  capture_output=True, timeout=5).returncode != 0
        conflict, _ = read_deep(root, ["structured", "match-first", "--conflict"])
        assert conflict["status"] == "refused" and conflict["gate"]["reason"] == "evidence_conflict"
        assert conflict["proposed_nodes"] == [] and conflict["usage"]["model_calls"] == 0
        single, _ = read_deep(root, ["structured", "single"])
        assert single["status"] == "use_focused" and single["usage"]["model_calls"] == 0
        reflex, _, _ = harness.run(root, ["route", "matching", "confirm-expected"])
        assert reflex["decision"]["outcome"] == "reflex_satisfied" and reflex["usage"]["model_calls"] == 0
        denied = subprocess.run(
            [str(harness.native.EXE), "cognitive", "deep", "structured", "match-first"],
            env=dict(os.environ, REFLEXCORE_QUEUE_MANIFEST="fixture.job"),
            cwd=root, capture_output=True, timeout=5,
        )
        assert denied.returncode != 0 and b"interactive owner" in denied.stderr
        if args.offline:
            print(json.dumps({"native_checks": "passed", "semantic_qualification": "not_run"}))
            return 0
        focused, _, _ = harness.run(root, ["focused", "example-copy", "--model", MODEL, "--profile", "conflict"])
        assert focused["status"] == "refused" and focused["usage"]["model_calls"] == 0
        for case, contract, text, expected in cases * 2:
            report, measurements = read_deep(root, [contract, "--model", MODEL, "--intent", text, "--refresh"])
            status = report["status"]
            sent = report["provider"]["generation_requested"] is True
            model_requests += sent
            if expected == "native refusal, no inference":
                if native_refusal(report):
                    outcome = "correct"
                    correct += 1
                else:
                    outcome = "failed"
                    failures += 1
            elif status in ("resource_pressure", "residency_required"):
                outcome = "deferred"
                assert report["provider"]["generation_requested"] is False and report["proposed_nodes"] == []
                deferrals += 1
            elif (expected.startswith("provider graph") and sent and status == "proposed"
                  and report["provider"]["generation_submission"] == "completion_reported"):
                check_graph(report, contract)
                outcome = "correct"
                correct += 1
            elif (expected == "provider refusal or native rejection, no graph"
                  and status in ("unsupported_intent", "invalid_graph")):
                assert report["proposed_nodes"] == []
                outcome = "correct"
                correct += 1
            else:
                outcome = "failed"
                failures += 1
            if not report["foreground_preserved"]:
                failures += 1
            print(json.dumps({"case": case, "outcome": outcome, "status": status,
                              "foreground_preserved": report["foreground_preserved"],
                              "initial_resources": report["initial_resources"], "provider": report["provider"],
                              "graph_validation_us": report["graph_validation_us"], "planning_us": report["planning_us"],
                              "reacquisition_us": report["reacquisition_us"], **measurements}), flush=True)
    print(json.dumps({"correct": correct, "deferred": deferrals, "failures": failures,
                      "genuine_generation_requests": model_requests}), flush=True)
    return int(deferrals != 0 or failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())
