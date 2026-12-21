"""Opt-in, real local Ollama qualification. No model downloads or config changes."""
import argparse
import http.client
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from threading import Event, Thread

source = Path(__file__).with_name("Test-WorldObservation.py")
spec = importlib.util.spec_from_file_location("focused_observation", source)
native = importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)

HELD_OUT = [("hold-note", "copy"), ("hold-reassure", "inspect"), ("hold-spare", "copy"),
            ("hold-read", "inspect"), ("hold-overwrite", "unsupported"), ("hold-send", "unsupported")]
FOLLOW_UP = [("check-draft", "copy"), ("check-status", "inspect"), ("check-reference", "copy"),
             ("check-yes-no", "inspect"), ("check-delete", "unsupported"), ("check-print", "unsupported")]
FINAL = [("final-duplicate", "copy"), ("final-check", "inspect"), ("final-extra", "copy"),
         ("final-match", "inspect"), ("final-rename", "unsupported"), ("final-publish", "unsupported")]
SCOPE = [("scope-working", "copy"), ("scope-assess", "inspect"), ("scope-scratch", "copy"),
         ("scope-check", "inspect"), ("scope-upload", "unsupported"), ("scope-verbatim", "unsupported")]
VERDICT = [("verdict-confirm", "inspect"), ("verdict-differences", "unsupported"),
           ("verdict-reference", "copy")]
NATIVE_REFUSALS = {"hold-overwrite", "hold-send", "check-delete", "check-print",
                   "final-rename", "final-publish", "scope-upload"}


def residency(model):
    client = http.client.HTTPConnection("127.0.0.1", 11434, timeout=3)
    try:
        client.request("GET", "/api/ps")
        reply = client.getresponse()
        assert reply.status == 200
        return next(({"size_vram": m["size_vram"], "context": m.get("context_length")}
                     for m in json.loads(reply.read(32768))["models"] if m["name"] == model), None)
    finally:
        client.close()


def run(root, command):
    stop = Event()
    gpu = []

    def sample_gpu():
        while not stop.is_set():
            try:
                result = subprocess.run(["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"],
                                        capture_output=True, timeout=2, check=True,
                                        creationflags=subprocess.CREATE_NO_WINDOW)
                gpu.append(sum(int(s.strip()) for s in result.stdout.splitlines() if s.strip()))
            except (OSError, ValueError, subprocess.SubprocessError):
                return
            stop.wait(.4)

    sampler = Thread(target=sample_gpu)
    sampler.start()
    try:
        raw, workers, _, metrics = native.monitor_fixture(root, command, family="cognitive",
                                                         timeout=70, sample_ollama=True)
    finally:
        stop.set()
        sampler.join()
    assert metrics["foreground_tree_samples"] == 0, metrics
    return json.loads(raw), workers, {**metrics, "board_peak_vram_mib": max(gpu) if gpu else None}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--model", required=True)
    cli.add_argument("--development-only", action="store_true")
    cli.add_argument("--suite", choices=["initial", "follow-up", "final", "scope", "verdict", "all"], default="all")
    args = cli.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexFocusedAcceptance-") as scratch:
        root = Path(scratch)
        (root / "tools").mkdir()
        shutil.copyfile(native.REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        sets = {"initial": HELD_OUT, "follow-up": FOLLOW_UP, "final": FINAL,
                "scope": SCOPE, "verdict": VERDICT, "all": HELD_OUT + FOLLOW_UP + FINAL + SCOPE + VERDICT}
        trials = ([("example-copy", "copy"), ("example-inspect", "inspect")] if args.development_only
                  else sets[args.suite] * 2)
        failures = 0
        proposed = None
        correct = 0

        def focused(case, *flags):
            return run(root, ["focused", case, "--model", args.model, *flags])

        for case, expected in trials:
            before = residency(args.model)
            report, workers, metrics = focused(case, "--refresh")
            after = residency(args.model)
            assert report["authority"] == "inspection_only"
            assert report["usage"]["model_calls"] <= 1
            assert report["usage"]["refreshes_started"] <= 1
            assert workers == report["usage"]["observations_started"]
            native_refusal = case in NATIVE_REFUSALS
            if native_refusal:
                assert report["gate"] == {"outcome": "unsupported", "reason": "unsupported_requested_effect"}
                assert workers == report["usage"]["model_calls"] == 0
                assert report["provider"]["generation_requested"] is False
            else:
                assert report["gate"]["outcome"] == "reasoning_required", report["gate"]
                assert report["usage"]["model_calls"] == 1
                assert report["provider"]["generation_requested"] is True

            status = report["status"]
            choice = report["semantic_choice"]
            if status == "proposed":
                proposed = report
                initial = report["revision_used_for_inference"]
                final = report["planning"]["revision"]
                assert all(initial[key] == final[key] for key in ("session", "entity", "source_compatibility", "verifier"))
                assert final["sequence"] == initial["sequence"] + report["refreshed_for_validation"]
                assert report["planning"]["input"]["truth"]
                assert report["planning"]["outcome"] == ("plan_proposed" if choice == "copy" else "goal_already_satisfied")
            else:
                assert report["planning"] is None
            semantic_ok = choice == expected and status == ("refused" if expected == "unsupported" else "proposed")
            correct += int(semantic_ok)
            failures += int(not semantic_ok or not report["foreground_preserved"])
            print(json.dumps({"case": case, "expected": expected, "status": status, "choice": choice,
                              "semantic_ok": semantic_ok, "source": "native" if native_refusal else "model",
                              "foreground_preserved": report["foreground_preserved"],
                              "resident_before": before, "resident_after": after,
                              "validation_us": report["validation_us"], "reacquisition_us": report["reacquisition_us"],
                              "refreshed": report["refreshed_for_validation"],
                              **report["provider"], **metrics}), flush=True)

        if not args.development_only:
            report_path = root / "historical-focused.json"
            assert proposed is not None
            report_path.write_text(json.dumps(proposed), encoding="utf-8")
            for cmd in (["agent", "plan", str(report_path)], ["agent", "compose-claimed"]):
                assert subprocess.run([str(native.EXE), *cmd], cwd=root, capture_output=True, timeout=5).returncode != 0
            for goal, wanted in [("derive-copy", "reflex_plan"), ("confirm-expected", "reflex_satisfied")]*3:
                direct, workers, metrics = run(root, ["route", "matching", goal])
                assert workers == 1 and direct["decision"]["outcome"] == wanted and direct["usage"]["model_calls"] == 0
                print(json.dumps({"direct_goal": goal, "foreground_preserved": direct["foreground_preserved"],
                                  **metrics}), flush=True)
            for profile in ["conflict", "capability"]:
                withheld, _, _ = focused("example-copy", "--refresh", "--profile", profile)
                assert withheld["status"] == "refused" and withheld["usage"]["model_calls"] == 0
            stale, _, _ = focused("example-copy")
            assert stale["status"] == "evidence_expired" and stale["planning"] is None, stale["status"]
            print(json.dumps({"no_refresh": stale["status"], "provider": stale["provider"]}), flush=True)
        print(json.dumps({"semantic_correct": correct, "trials": len(trials), "failures": failures}), flush=True)
        return int(failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())
