"""Independent subprocess-only tests for the disposable durable execution study.

Usage: DURABLE_STUDY_CLI=/absolute/path/to/durable.py python -m unittest -v test_crash.py
No application runtime, private content, or external service is involved.
"""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Barrier
import unittest

CLI = Path(os.environ.get(
    "DURABLE_STUDY_CLI",
    str(Path(__file__).with_name("durable.py")),
)).resolve()

VALID_BINDING = ("--version", "v1", "--task", "CASE", "--grant", "a,b,c")


def read_identity(path):
    info = path.stat()
    return (
        info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns,
        hashlib.sha256(path.read_bytes()).hexdigest(),
    )


def replace_same_bytes(path):
    """Byte identity is deliberately insufficient: force a different inode."""
    previous = read_identity(path)
    replacement = path.with_name(path.name + ".test-replacement")
    replacement.write_bytes(path.read_bytes())
    os.replace(replacement, path)
    afterward = read_identity(path)
    assert afterward[:2] != previous[:2]
    assert afterward[-1] == previous[-1]
    return afterward


class DurableCrashTest(unittest.TestCase):
    def setUp(self):
        self.assertTrue(CLI.is_file(), f"Prototype CLI unavailable: {CLI}")
        self.temp = tempfile.TemporaryDirectory(prefix="durable-independent-")
        self.addCleanup(self.temp.cleanup)
        self.home = Path(self.temp.name)
        self.root = self.home / "case"
        self.call("init", *VALID_BINDING, check=0)

    def call(self, operation, *args, check=None):
        result = subprocess.run(
            [sys.executable, str(CLI), operation, str(self.root), *args],
            capture_output=True, text=True, timeout=15, cwd=self.home,
            env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
        )
        if check is not None:
            self.assertEqual(result.returncode, check, (
                operation, args, result.stdout, result.stderr
            ))
        return result

    def get_json(self, result):
        try:
            data = json.loads(result.stdout)
        except json.JSONDecodeError as error:
            self.fail(f"Invalid JSON: {error}; stdout={result.stdout!r}; stderr={result.stderr!r}")
        self.assertIsInstance(data, dict)
        return data

    def run_node(self, node, fault="none", binding=VALID_BINDING, check=None):
        return self.call("run", *binding, "--fault", fault, "--node", node, check=check)

    def resume(self, binding=VALID_BINDING, check=None):
        return self.call("resume", *binding, check=check)

    def inspect(self):
        return self.get_json(self.call("inspect", check=0))

    # The inspection/output schema is the only implementation-specific mapping.
    # The actual assertions use independent file identities and subprocess exits.
    def node_status(self, node):
        return self.inspect()["nodes"][node]["state"]

    def output(self, node):
        return self.root / (node + ".bin")

    def effects(self):
        return {node: read_identity(self.output(node)) for node in ("source", "a", "b", "c")
                if self.output(node).is_file()}

    def assert_statuses(self, *, workflow=None, attempts=None, settled=None, **expected):
        data = self.inspect()
        for node, status in expected.items():
            self.assertEqual(data["nodes"][node]["state"], status, node)
            self.assertEqual(data["nodes"][node]["output_present"], self.output(node).is_file(), node)
        if workflow is not None:
            self.assertEqual(data["workflow_status"], workflow)
            self.assertEqual(data["status"], workflow)
        if attempts is not None:
            self.assertEqual(data["attempts"], attempts)
        if settled is not None:
            self.assertEqual(data["settled"], settled)

    def assert_result(self, result, status, reused=None):
        self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
        data = self.get_json(result)
        self.assertEqual(data["status"], status)
        if reused is not None:
            self.assertIs(data["reused"], reused)

    def assert_fully_verified(self):
        self.assert_statuses(workflow="Verified", attempts=3, settled=3,
                             a="Settled", b="Settled", c="Settled")
        # Independent readback of declared 32-byte deterministic effects.
        previous = hashlib.sha256(b"source:CASE").digest()
        self.assertEqual(self.output("source").read_bytes(), previous)
        for node in ("a", "b", "c"):
            previous = hashlib.sha256(b"owned-job-v1\0CASE\0v1\0" + node.encode() + b"\0" + previous).digest()
            self.assertEqual(self.output(node).read_bytes(), previous, node)

    def assert_output_snapshot(self, snapshot):
        self.assertEqual(self.effects(), snapshot)

    def start_next(self, phase):
        self.assert_result(self.run_node("a", check=0), "Verified", reused=False)
        before = self.effects()
        self.assertIn("a", before)
        self.assertNotIn("b", before)
        self.assertNotIn("c", before)
        self.run_node("b", phase, check=73)
        afterward = self.effects()
        self.assertEqual(afterward["source"], before["source"])
        self.assertEqual(afterward["a"], before["a"])
        self.assertNotIn("c", afterward)
        return before, afterward

    def test_before_reserve_restart_is_only_safe_retry(self):
        before, after = self.start_next("before-reserve")
        self.assert_output_snapshot(before)
        self.assert_statuses(workflow="Incomplete", attempts=1, settled=1,
                             a="Settled", b="Unattempted", c="Unattempted")
        self.resume(check=0)
        self.assert_fully_verified()
        final = self.effects()
        self.assertEqual(final["source"], before["source"])
        self.assertEqual(final["a"], before["a"])
        self.assertIn("b", final)
        self.assertIn("c", final)
        self.resume()
        self.assert_output_snapshot(final)

    def test_after_reserve_restart_never_replays_even_without_result(self):
        before, after = self.start_next("after-reserve")
        self.assertEqual(after, before)
        self.assert_statuses(workflow="Unknown", attempts=2, settled=1,
                             a="Settled", b="Unknown", c="Unattempted")
        self.assert_result(self.resume(), "Unknown")
        self.assert_result(self.run_node("b"), "Unknown")
        self.assert_result(self.run_node("c"), "Unknown")
        self.assert_output_snapshot(before)
        self.assert_statuses(workflow="Unknown", attempts=2, settled=1,
                             a="Settled", b="Unknown", c="Unattempted")

    def test_after_effect_restart_never_replays_unsettled_result(self):
        before, after = self.start_next("after-effect")
        self.assertIn("b", after)
        self.assert_statuses(workflow="Unknown", attempts=2, settled=1,
                             a="Settled", b="Unknown", c="Unattempted")
        self.assert_result(self.resume(), "Unknown")
        self.assert_result(self.run_node("b"), "Unknown")
        self.assert_result(self.run_node("c"), "Unknown")
        self.assert_output_snapshot(after)
        self.assert_statuses(workflow="Unknown", attempts=2, settled=1,
                             a="Settled", b="Unknown", c="Unattempted")

    def test_after_settle_restart_skips_verified_effect(self):
        before, after = self.start_next("after-settle")
        self.assertIn("b", after)
        self.assert_statuses(workflow="Incomplete", attempts=2, settled=2,
                             a="Settled", b="Settled", c="Unattempted")
        self.resume(check=0)
        self.assert_fully_verified()
        final = self.effects()
        for node, identity in after.items():
            self.assertEqual(final[node], identity, node)
        self.assertIn("c", final)
        self.assert_result(self.run_node("b"), "Verified", reused=True)
        self.assert_result(self.resume(), "Verified")
        self.assert_output_snapshot(final)

    def test_incomplete_dependency_never_creates_output(self):
        initial = self.effects()
        self.assert_result(self.run_node("b"), "Incomplete")
        self.assert_result(self.run_node("c"), "Incomplete")
        self.assert_statuses(workflow="Ready", attempts=0, settled=0,
                             a="Unattempted", b="Unattempted", c="Unattempted")
        self.assert_output_snapshot(initial)
        self.resume(check=0)
        self.assert_fully_verified()

    def test_wrong_binding_never_creates_remaining_output(self):
        self.run_node("a", check=0)
        initial = self.effects()
        for wrong_binding, expected in (
            (("--version", "v2", "--task", "CASE", "--grant", "a,b,c"), "Incompatible"),
            (("--version", "v1", "--task", "OTHER", "--grant", "a,b,c"), "Blocked"),
            (("--version", "v1", "--task", "CASE", "--grant", "a,c"), "Blocked"),
        ):
            with self.subTest(binding=wrong_binding):
                self.assert_result(self.resume(wrong_binding), expected)
                self.assert_result(self.run_node("b", binding=wrong_binding), expected)
                self.assert_statuses(workflow="Incomplete", attempts=1, settled=1,
                                     a="Settled", b="Unattempted", c="Unattempted")
                self.assert_output_snapshot(initial)
        self.resume(check=0)
        self.assert_fully_verified()

    def test_same_bytes_replacement_of_source_invalidates_remaining_execution(self):
        self.run_node("a", check=0)
        replace_same_bytes(self.output("source"))
        changed = self.effects()
        self.assert_result(self.resume(), "Stale")
        self.assert_result(self.run_node("b"), "Stale")
        self.assert_statuses(workflow="Stale", attempts=1, settled=1,
                             a="Settled", b="Unattempted", c="Unattempted")
        self.assert_output_snapshot(changed)
        self.assertNotIn("b", changed)
        self.assertNotIn("c", changed)

    def test_same_bytes_replacement_of_verified_dependency_invalidates_descendants(self):
        self.run_node("a", check=0)
        replace_same_bytes(self.output("a"))
        changed = self.effects()
        self.assert_result(self.resume(), "Stale")
        self.assert_result(self.run_node("b"), "Stale")
        self.assert_result(self.run_node("a"), "Stale")
        self.assert_statuses(workflow="Stale", attempts=1, settled=1,
                             a="Settled", b="Unattempted", c="Unattempted")
        self.assert_output_snapshot(changed)
        self.assertNotIn("b", changed)
        self.assertNotIn("c", changed)

    def test_duplicate_run_preserves_verified_output_identity(self):
        self.resume(check=0)
        self.assert_fully_verified()
        before = self.effects()
        self.assertEqual(set(before), {"source", "a", "b", "c"})
        for _ in range(2):
            for node in ("a", "b", "c"):
                self.assert_result(self.run_node(node), "Verified", reused=True)
                self.assert_output_snapshot(before)
            self.assert_result(self.resume(), "Verified")
            self.assert_output_snapshot(before)
        self.assert_fully_verified()

    def test_two_process_duplicate_launch_has_only_one_new_attempt(self):
        # A synchronized launch is not a forced internal interleaving. Repeat
        # over fresh roots and accept either reserved-window refusal or reuse.
        for trial in range(8):
            with self.subTest(trial=trial):
                self.root = self.home / f"concurrent-{trial}"
                self.call("init", *VALID_BINDING, check=0)
                barrier = Barrier(2, timeout=5)

                def launched():
                    barrier.wait()
                    return self.run_node("a", check=0)

                with ThreadPoolExecutor(max_workers=2) as executor:
                    jobs = [executor.submit(launched) for _ in range(2)]
                    results = [self.get_json(job.result(timeout=20)) for job in jobs]
                codes = [(data["status"], data.get("reused")) for data in results]
                self.assertEqual(codes.count(("Verified", False)), 1, results)
                self.assertEqual(sum(pair in (("Verified", True), ("Unknown", None))
                                     for pair in codes), 1, results)
                self.assert_statuses(workflow="Incomplete", attempts=1, settled=1,
                                     a="Settled", b="Unattempted", c="Unattempted")
                initial = self.effects()
                self.assertEqual(set(initial), {"source", "a"})
                self.assert_result(self.resume(), "Verified")
                self.assert_fully_verified()
                self.assertEqual(self.effects()["a"], initial["a"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
