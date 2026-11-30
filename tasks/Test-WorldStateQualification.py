"""Run the isolated queue qualification and sample its Windows process tree."""
import argparse
import ctypes
import importlib.util
from ctypes import wintypes
import json
import math
import os
from pathlib import Path
from queue import Empty, SimpleQueue
import statistics
import shutil
import tempfile
import subprocess
from threading import Thread
import time

import psutil

ROOT = Path(__file__).resolve().parents[1]
SYSTEM_PS = str(Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe")


class Sample:
    def __init__(self, arm, initial_cpu):
        self.arm = arm
        self.initial_cpu = initial_cpu
        self.cpu = {}
        self.peak = 0
        self.polls = 0

    def finish(self, row):
        assert row["arm"] == self.arm and self.polls > 0
        row["tree_sampled_cpu_ms"] = round(sum(max(0, end - self.initial_cpu.get(key, 0))
                                               for key, end in self.cpu.items()) * 1000, 2)
        row["tree_peak_private_bytes"] = self.peak
        row["tree_samples"] = self.polls
        return row


def qualify(pairs):
    messages = SimpleQueue()
    launch = [SYSTEM_PS, "-NoProfile", "-STA", "-File", str(ROOT / "tasks/Test-Handoff.ps1"),
              "-WorldStateQualification", "-Sessions", str(pairs)]
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.GetWindowThreadProcessId.argtypes = (wintypes.HWND, ctypes.POINTER(wintypes.DWORD))
    with subprocess.Popen(launch, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, creationflags=subprocess.CREATE_NO_WINDOW) as child:
        def receive():
            for line in child.stdout:
                messages.put(line.strip())
            messages.put(None)

        Thread(target=receive, daemon=True).start()
        owner = psutil.Process(child.pid)
        results = []
        other_lines = []
        current = None
        last_cpu = {}
        ending = False
        foreground_violations = 0
        deadline = time.monotonic() + 120 + pairs * 20
        try:
            while not ending:
                assert time.monotonic() < deadline, "World State qualification timed out"
                while True:
                    try:
                        message = messages.get_nowait()
                    except Empty:
                        break
                    if message is None:
                        ending = True
                        break
                    if message.startswith("WORLD_BEGIN "):
                        assert current is None
                        current = Sample(message.split()[1], last_cpu.copy())
                    elif message.startswith("WORLD_RESULT "):
                        assert current is not None
                        results.append(current.finish(json.loads(message.removeprefix("WORLD_RESULT "))))
                        current = None
                    else:
                        other_lines.append(message)
                if ending:
                    break
                try:
                    descendants = owner.children(recursive=True)
                except psutil.NoSuchProcess:
                    descendants = []
                fg = wintypes.DWORD()
                hwnd = user32.GetForegroundWindow()
                if hwnd:
                    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(fg))
                foreground_violations += int(any(process.pid == fg.value for process in descendants))
                total = 0
                for process in [owner, *descendants]:
                    try:
                        key = process.pid, process.create_time()
                        cpu = process.cpu_times()
                        total += process.memory_info().private
                        last_cpu[key] = cpu.user + cpu.system
                        if current is not None:
                            current.cpu[key] = last_cpu[key]
                    except (psutil.NoSuchProcess, psutil.AccessDenied):
                        continue
                if current is not None:
                    current.peak = max(current.peak, total)
                    current.polls += 1
                time.sleep(.012)
            assert child.wait(timeout=5) == 0, "\n".join(other_lines[-18:])
            assert current is None and len(results) == pairs * 2
            assert any(line.startswith("WORLD_NEGATIVES ") for line in other_lines)
            assert foreground_violations == 0, f"Owned child foreground samples: {foreground_violations}"
            return results
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)


def percentiles(values):
    values = sorted(values)
    return [round(statistics.median(values), 3), round(values[math.ceil(.95 * len(values)) - 1], 3)]


def load_test(filename, name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_upgrade(baseline):
    observation = load_test("Test-WorldObservation.py", "world_observation")
    sdk = load_test("Test-SkillSdk.py", "skill_sdk")
    candidate = sdk.EXE
    with tempfile.TemporaryDirectory(prefix="ReflexWorldUpgrade-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        fixture = Path("tools/ReflexCore-Fixture.ps1")
        shutil.copyfile(ROOT / fixture, root / fixture)
        observation.check_prior_admission(root, baseline)
        bundle = root / "skill-sdk.json"
        shutil.copyfile(ROOT / "examples/skill-sdk.json", bundle)
        sdk.EXE = sdk.admission_test.EXE = baseline
        for package in (sdk.PREVIEW, sdk.REGRESSION):
            sdk.console(root, "old-sdk-review", ["review", bundle, package], sdk.REVIEW_PROMPT,
                        lambda match: f"approve {match[1]}", r'"state":"admitted"')
        sdk.verify_run(root, bundle, sdk.PREVIEW)
        sdk.console(root, "old-sdk-revoke", ["revoke", "examples.saved-text-regression"], sdk.REVOKE_PROMPT,
                    lambda match: match[1], r'"state":"revoked"')
        sdk.EXE = sdk.admission_test.EXE = candidate
        active = sdk.inspect(root, bundle, sdk.PREVIEW)
        assert active["state"] == "admitted" and active["experience"]["compatible"]["verified_matches"] == 1
        assert sdk.inspect(root, bundle, sdk.REGRESSION)["state"] == "revoked"
        sdk.console(root, "revoked-sdk-reuse", ["reuse", bundle, sdk.REGRESSION], None, None,
                    "No admitted", expected_exit=1)
        sdk.verify_run(root, bundle, sdk.PREVIEW)
        assert sdk.inspect(root, bundle, sdk.PREVIEW)["experience"]["compatible"]["verified_matches"] == 2
    print("Upgrade kept the prior operator and SDK admissions, compatible experience, and revoked SDK refusal.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pairs", type=int, choices=range(1, 21), default=12)
    parser.add_argument("--baseline", type=Path, help="check prior and revoked admission with a qualified executable")
    options = parser.parse_args()
    results = qualify(options.pairs)
    fields = ("total_ms", "synthetic_operator_wait_ms", "approval_ms", "authorized_execution_ms",
              "independent_readback_ms", "receipt_bytes", "tree_sampled_cpu_ms",
              "tree_peak_private_bytes", "tree_samples")
    for arm in ("direct", "preview"):
        rows = [row for row in results if row["arm"] == arm]
        summary = {"arm": arm, "trials": len(rows), "failures": sum(row["outcome"] != "verified" for row in rows)}
        summary.update({field: percentiles(row[field] for row in rows) for field in fields})
        if arm == "preview":
            for field in ("startup_us", "preview_bytes"):
                summary[field] = percentiles(row[field] for row in rows)
            for field in rows[0]["preview_timings"]:
                summary[field] = percentiles(row["preview_timings"][field] for row in rows)
        print(json.dumps(summary), flush=True)
    print("World State queue qualification passed with no unauthorized worker, false Verified receipt or sampled foreground takeover.")
    if options.baseline:
        check_upgrade(options.baseline.resolve())


if __name__ == "__main__":
    main()
