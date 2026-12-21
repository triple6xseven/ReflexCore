"""Live Windows qualification for the inspection-only cognitive router."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader

source = Path(__file__).with_name("Test-WorldStateQualification.py")
spec = spec_from_loader("qualification", SourceFileLoader("qualification", str(source)))
qualification = module_from_spec(spec)
spec.loader.exec_module(qualification)
observation = qualification.load_test("Test-WorldObservation.py", "router_observation")
COPY = ["editor.create_document", "artifact.verify_saved_text", "artifact.derive_text", "artifact.verify_derived"]


class ExternalForegroundChange(Exception):
    """An inconclusive endpoint when the sampler observed only an outside transition."""


def verify_foreground(report, metrics):
    assert metrics["foreground_tree_samples"] == 0, metrics
    if not report["foreground_preserved"]:
        assert metrics["other_foreground_transitions"] > 0, metrics
        raise ExternalForegroundChange(metrics)


def route(root, profile, goal="derive-copy", refresh=False, interrupt=None):
    command = ["route", profile, goal] + (["--refresh"] if refresh else [])
    raw, workers, injected, metrics = observation.monitor_fixture(
        root, command, family="cognitive", interrupt=interrupt
    )
    report = json.loads(raw)
    assert report["schema"] == "reflexcore.cognitive.route.v1"
    assert report["authority"] == "inspection_only"
    assert len(raw.rstrip()) < 16384
    assert all(word not in raw for word in (b"saved.txt", b"discovery fixture v1", b"negative control v1"))
    verify_foreground(report, metrics)
    for field in ("model_calls", "input_tokens", "output_tokens"):
        assert report["limits"][field] == report["usage"][field] == 0
    assert report["usage"]["observations_started"] <= 2
    assert report["usage"]["refreshes_started"] <= 1
    assert report["usage"]["planning_iterations"] <= 2
    assert report["remaining_refreshes"] + report["usage"]["refreshes_started"] == report["limits"]["refresh_count"]
    assert workers == report["usage"]["observations_started"], (workers, report)
    if interrupt:
        assert injected
    return report, metrics


def check(report, outcome, reason, refreshes=0):
    assert report["decision"] == {"outcome": outcome, "reason": reason}, report
    assert report["usage"]["refreshes_started"] == refreshes
    plan = report["planning"]
    if outcome == "reflex_plan":
        assert [edge["id"] for edge in plan["route"]] == COPY
        assert plan["input"]["truth"] and all(edge["version"] == 1 for edge in plan["route"])
    elif outcome == "reflex_satisfied":
        assert plan["route"] == [] and plan["input"]["truth"]
    else:
        assert plan is None or plan["route"] is None


def record(report, metrics):
    t = report["timings"]
    return {
        **metrics,
        "native_us": t["observation_us"][0],
        "planning_ns": t["planning"][0]["route_ns"],
        "total_us": t["total_us"],
        "startup_us": t["fixture_startup_us"],
        "refresh_capture_us": t["observation_us"][1] or 0,
        "refresh_planning_ns": t["planning"][1]["route_ns"],
        "policy_ns": t["policy_ns"],
        "budget_ns": t["budget_ns"],
        "ownership_ns": t["ownership_ns"],
        "routing_storage_floor_bytes": report["routing_storage_floor_bytes"],
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--samples", type=int, choices=range(2, 21), default=12)
    cli.add_argument("--baseline", type=Path)
    args = cli.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexRouterAcceptance-") as directory:
        root = Path(directory)
        (root / "tools").mkdir()
        shutil.copyfile(observation.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")

        inconclusive = []
        def stable(trial):
            for _ in range(4):
                try:
                    return trial()
                except ExternalForegroundChange as error:
                    inconclusive.append(error.args[0])
                    print(json.dumps({"inconclusive_foreground": error.args[0]}), flush=True)
            raise AssertionError("No stable foreground run within four attempts")

        def direct():
            raw, workers, _, measurements = observation.monitor_fixture(root, ["plan", "matching", "derive-copy"])
            report = json.loads(raw)
            row = report["samples"][0]
            verify_foreground(report, measurements)
            assert workers == 1 and report["model_calls"] == 0, measurements
            assert [edge["id"] for edge in row["planning"]["route"]] == COPY
            return {**measurements, "native_us": row["timings"]["acquisition_us"],
                    "planning_ns": row["timings"]["route_ns"], "startup_us": report["startup_us"][0]}

        def routed():
            report, metrics = route(root, "matching")
            check(report, "reflex_plan", "trusted_plan")
            return record(report, metrics)

        def refreshed():
            report, metrics = route(root, "expired", refresh=True)
            check(report, "reflex_plan", "trusted_plan", 1)
            assert report["initial_decision"]["reason"] == "evidence_expired"
            assert report["previous_sequence"] == 1 and report["previous_applicability"] == "superseded"
            assert report["planning"]["revision"]["sequence"] == 2
            return record(report, metrics)

        data = {"direct": [], "routed": [], "refreshed": []}
        for i in range(args.samples):
            arms = [("direct", direct), ("routed", routed)]
            if i % 2:
                arms.reverse()
            for name, trial in arms + [("refreshed", refreshed)]:
                data[name].append(stable(trial))
        for name, rows in data.items():
            print(json.dumps({"arm": name, "count": len(rows),
                              **{field: qualification.percentiles(row[field] for row in rows)
                                 for field in rows[0]}}), flush=True)
        for profile, goal, refresh, outcome, reason, count in (
            ("matching", "confirm-expected", True, "reflex_satisfied", "satisfied", 0),
            ("expired", "derive-copy", False, "refresh_observation", "evidence_expired", 0),
            ("empty", "derive-copy", True, "blocked", "missing_evidence", 1),
            ("unreadable", "derive-copy", True, "blocked", "unreadable_evidence", 1),
            ("conflict", "derive-copy", True, "blocked", "evidence_conflict", 0),
            ("retired", "derive-copy", True, "blocked", "generation_retired", 0),
            ("capability", "derive-copy", True, "blocked", "missing_capabilities", 0),
            ("reasoning-policy", "derive-copy", True, "reasoning_required", "deterministic_route_unavailable", 0),
            ("budget", "derive-copy", True, "budget_exhausted", "budget_exhausted", 0),
            ("matching", "unknown-goal", True, "unsupported", "unsupported_goal", 0),
            ("matching", "execute-copy", True, "blocked", "authorization_required", 0),
        ):
            check(stable(lambda: route(root, profile, goal, refresh))[0], outcome, reason, count)
        report, _ = stable(lambda: route(root, "matching", refresh=True, interrupt="stall"))
        check(report, "reflex_plan", "trusted_plan", 1)
        assert report["initial_decision"]["reason"] == "provider_timeout", report
        report, _ = stable(lambda: route(root, "matching", refresh=True, interrupt="cancel"))
        check(report, "cancelled", "cancelled")
        def routed_report():
            return route(root, "matching")

        first, _ = stable(routed_report)
        second, _ = stable(routed_report)
        assert first["planning"]["revision"]["session"] != second["planning"]["revision"]["session"]
        assert first["planning"]["revision"]["entity"] != second["planning"]["revision"]["entity"]
        forged = {**first, "authority": "operator_approved", "execution_authorized": True}
        for i, payload in enumerate((first, forged)):
            path = root / f"route-{i}.json"
            path.write_text(json.dumps(payload), encoding="utf-8")
            result = subprocess.run([str(observation.EXE), "agent", "plan", str(path)],
                                    capture_output=True, cwd=root, timeout=5)
            assert result.returncode != 0
        denied = subprocess.run([str(observation.EXE), "agent", "compose-claimed"], cwd=root,
                                capture_output=True, timeout=5)
        assert denied.returncode != 0
        assert not list((root / "data/bridge").glob("history/*"))
        print(json.dumps({"inconclusive_foreground_total": len(inconclusive)}), flush=True)
    if args.baseline:
        qualification.check_upgrade(args.baseline.resolve())
    print("Router Windows qualification passed. Inspected UIA requests were read-only.")


if __name__ == "__main__":
    main()
