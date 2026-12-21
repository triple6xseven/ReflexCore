"""Live CPU-only World State acceptance in disposable roots on an unlocked desktop."""
import argparse
import ctypes
from ctypes import wintypes
import importlib.util
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time

import psutil

REPO = Path(__file__).resolve().parents[1]
EXE = REPO / "target/release/reflexcore.exe"
STAMP = "20261129000000000-" + "1" * 32


def monitor_fixture(root, command, *, interrupt=None, interrupt_at=1, family="world", timeout=20, sample_ollama=False):
    env = dict(os.environ)
    if interrupt == "cancel":
        env["REFLEXCORE_QUEUE_MANIFEST"] = STAMP + ".job"
        bridge = root / "data/bridge"
        (bridge / "running").mkdir(parents=True, exist_ok=True)
        (bridge / "queue-requests").mkdir(exist_ok=True)
        (bridge / "running" / (STAMP + ".job")).touch()
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.GetWindowThreadProcessId.argtypes = (wintypes.HWND, ctypes.POINTER(wintypes.DWORD))
    prior_foreground = user32.GetForegroundWindow()
    foreground_tree_samples = 0
    other_foreground_transitions = 0
    start = time.perf_counter()
    with (tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors,
          subprocess.Popen([str(EXE), family, *command], cwd=root, env=env,
                           stdout=output, stderr=errors, creationflags=subprocess.CREATE_NO_WINDOW) as child):
        process = psutil.Process(child.pid)
        last_cpu = {}
        ollama_cpu = {}
        ollama_peak = 0
        ollama_working_peak = 0
        host_free_min = None
        ollama_next = start
        peak = 0
        requests = {}
        interrupted = False
        try:
            while child.poll() is None:
                assert time.perf_counter() - start < timeout, "Fixture observation exceeded test deadline"
                try:
                    tree = [process, *process.children(recursive=True)]
                except psutil.NoSuchProcess:
                    break
                foreground = user32.GetForegroundWindow()
                foreground_pid = wintypes.DWORD()
                if foreground:
                    user32.GetWindowThreadProcessId(foreground, ctypes.byref(foreground_pid))
                if any(p.pid == foreground_pid.value for p in tree):
                    foreground_tree_samples += 1
                elif foreground != prior_foreground:
                    other_foreground_transitions += 1
                prior_foreground = foreground
                private = 0
                for member in tree:
                    try:
                        private += member.memory_info().private
                        cpu = member.cpu_times()
                        last_cpu[member.pid] = cpu.user + cpu.system
                        if member.pid == child.pid or member.pid in requests:
                            continue
                        args = member.cmdline()
                        if len(args) > 4 and args[1] == "uia-act-worker":
                            envelope = json.loads(args[4])
                            request = envelope["payload"]
                            assert request["action"] == "assert-value" and request["execute"] is False
                            assert request["require_foreground"] is False and request["fixture_owner"] > 0
                            requests[member.pid] = request
                            if len(requests) == interrupt_at and interrupt == "stall":
                                member.suspend()
                                interrupted = True
                            if len(requests) == interrupt_at and interrupt == "cancel":
                                (bridge / "queue-requests" / (STAMP + ".cancel")).touch()
                                interrupted = True
                    except (psutil.AccessDenied, psutil.NoSuchProcess):
                        continue
                peak = max(peak, private)
                if sample_ollama and time.perf_counter() >= ollama_next:
                    ollama_next = time.perf_counter() + .06
                    sampled = 0
                    working = 0
                    available = psutil.virtual_memory().available
                    host_free_min = available if host_free_min is None else min(host_free_min, available)
                    for service in psutil.process_iter(["pid", "name"]):
                        if not (service.info["name"] or "").lower().startswith("ollama"):
                            continue
                        try:
                            cpu = service.cpu_times()
                            total = cpu.user + cpu.system
                            first, _ = ollama_cpu.get(service.pid, (total, total))
                            ollama_cpu[service.pid] = first, total
                            mem = service.memory_info()
                            sampled += mem.private
                            working += mem.rss
                        except (psutil.NoSuchProcess, psutil.AccessDenied):
                            continue
                    ollama_peak = max(ollama_peak, sampled)
                    ollama_working_peak = max(ollama_working_peak, working)
                time.sleep(.005)
            child.wait(timeout=4)
            output.seek(0)
            errors.seek(0)
            stdout, stderr = output.read(), errors.read()
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
    if interrupt == "cancel" and family == "world":
        assert interrupted and child.returncode != 0 and not stdout, (stdout, stderr)
        assert b"Cancelled" in stderr or b"operator_cancelled" in stderr, stderr
        return None
    assert child.returncode == 0, stderr
    metrics = dict(bytes=len(stdout.rstrip()), wall_ms=round((time.perf_counter()-start)*1000, 1),
                   foreground_tree_samples=foreground_tree_samples, other_foreground_transitions=other_foreground_transitions,
                   sampled_tree_private_bytes=peak, sampled_tree_cpu_ms=round(sum(last_cpu.values())*1000, 1))
    if sample_ollama:
        metrics.update(ollama_private_bytes=ollama_peak,
                       ollama_working_set_bytes=ollama_working_peak, host_min_available_bytes=host_free_min,
                       ollama_cpu_ms=round(sum(last-first for first, last in ollama_cpu.values())*1000, 1))
    return stdout, len(requests), interrupted, metrics


def observed(root, profile, *, interrupt=None):
    measured = monitor_fixture(root, ["observe", profile], interrupt=interrupt)
    if measured is None:
        return None
    stdout, request_count, interrupted, metrics = measured
    records = json.loads(stdout)
    assert len(records) == 2 and len(stdout) <= 8194, stdout
    assert request_count == 2, f"Expected two sampled read-only workers, saw {request_count}"
    first, second = records
    assert first["entity"] == second["entity"] and first["session"] == second["session"]
    assert first["sequence"] == 1 and second["sequence"] == 2
    assert first["freshness"]["capture_offset_us"] < second["freshness"]["capture_offset_us"]
    for row in records:
        assert row["foreground_preserved"] and row["provenance"]["model_calls"] == 0
        assert row["facts"]["owned_artifact"]["availability"] == ("unavailable" if profile == "empty" else "known")
        assert b"ReflexCore discovery fixture v1" not in stdout
        assert b"ReflexCore world negative control v1" not in stdout
        assert b"saved.txt" not in stdout
    if interrupt == "stall":
        assert interrupted and first["facts"]["output_value"] == {
            "availability": "unknown", "reason": "provider_timeout"
        }, first
        assert second["facts"]["output_value"]["value"] == "expected", second
        return None
    for row in records:
        facts = row["facts"]
        assert facts["owned_process"]["value"] == facts["owned_window"]["value"] == "present"
        assert facts["output_element"]["value"] == "present"
        assert facts["output_value"]["value"] == "expected"
        expected = {"empty": None, "matching": "match", "mismatching": "negative_control"}[profile]
        assert facts["independent_disk"].get("value") == expected, facts
    return dict(profile=profile, generation=first["entity"]["generation"],
                capture_us=[row["capture_us"] for row in records], **metrics)


def check_prior_admission(root, baseline):
    source = Path(__file__).with_name("Test-SkillAdmission.py")
    spec = importlib.util.spec_from_file_location("phase_d_acceptance", source)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.EXE = baseline
    module.run(root, "review", r"enter approve ([a-f0-9]{64}) within 180 seconds",
               lambda match: f"approve {match[1]}", r'"state":"admitted"')
    module.verify_reuse(root)
    before = module.state(root)
    module.EXE = EXE
    assert module.state(root) == before
    assert module.experience(root)["compatible"]["verified_matches"] == 1
    module.verify_reuse(root)
    assert module.experience(root)["compatible"]["verified_matches"] == 2
    print("Phase D admission and Phase E compatible experience survived the binary upgrade.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ReflexWorldAcceptance-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        shutil.copyfile(REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")
        observations = [observed(root, profile) for profile in ("empty", "matching", "mismatching") for _ in range(3)]
        assert len({row.pop("generation") for row in observations}) == len(observations)
        for row in observations:
            print(json.dumps(row))
        captures = [capture for row in observations for capture in row["capture_us"]]
        print(json.dumps(dict(captures=len(captures), median_us=statistics.median(captures), max_us=max(captures))))
        observed(root, "matching", interrupt="stall")
        observed(root, "matching", interrupt="cancel")
        if options.baseline:
            check_prior_admission(root, options.baseline.resolve())
    print("World State live Windows observation, timeout, cancellation and disk reconciliation passed.")


if __name__ == "__main__":
    main()
