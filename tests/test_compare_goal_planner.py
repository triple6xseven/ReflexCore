"""Contract tests for the planner benchmark, using no Windows executable."""
from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).resolve().parents[1] / "tasks" / "compare_goal_planner.py"
SPEC = importlib.util.spec_from_file_location("compare_goal_planner", SCRIPT)
BENCH = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BENCH)

HEADER = b"[ReflexCore] Goal plan: 2048 skills, total cost 2048"
FOOTER = b"[ReflexCore] Preview only. Append --execute to run the verified skills."
EDGES = [f"  {n+1:02}. a{n:04}: s{n} -> s{n+1} [flow]".encode() for n in range(2048)]


def output(lines):
    return b"\n".join(lines) + b"\n"


VALID = output([HEADER, *EDGES, FOOTER])


class PlannerBenchmarkTest(unittest.TestCase):
    def run_main(self, runner, *args):
        with patch.object(sys, "argv", [str(SCRIPT), "baseline.exe", "candidate.exe", *args]):
            with patch.object(BENCH.subprocess, "run", side_effect=runner):
                BENCH.main()

    def test_exact_plans_with_lf_and_crlf_report_20_samples_each(self):
        order = []

        def runner(args, **kwargs):
            binary, verb, action, manifest = args
            self.assertTrue(binary.is_absolute())
            self.assertEqual((verb, action), ("agent", "plan"))
            self.assertEqual(manifest.parent, Path(kwargs["cwd"]))
            self.assertTrue(kwargs["capture_output"])
            self.assertTrue(kwargs["check"])
            self.assertEqual(kwargs["timeout"], 30)
            self.assertFalse((Path(kwargs["cwd"]) / "data").exists())
            goal = json.loads(manifest.read_text(encoding="utf-8"))
            self.assertEqual((goal["initial_state"], goal["goal_state"]), ("s0", "s2048"))
            self.assertEqual(
                [(row["id"], row["from"], row["to"], row["cost"]) for row in goal["skills"]],
                [(f"a{i:04}", f"s{i}", f"s{i+1}", 1) for i in range(2048)],
            )
            order.append(binary.name)
            stdout = VALID if binary.name == "baseline.exe" else VALID.replace(b"\n", b"\r\n")
            return subprocess.CompletedProcess(args, 0, stdout)

        out = io.StringIO()
        with redirect_stdout(out):
            self.run_main(runner)
        self.assertEqual(order, ["baseline.exe", "candidate.exe", "candidate.exe", "baseline.exe"] * 11)
        self.assertRegex(out.getvalue(), r"\Abefore n=20 p50_ms=\d+\.\d{3} p95_ms=\d+\.\d{3}\n"
                                         r"after n=20 p50_ms=\d+\.\d{3} p95_ms=\d+\.\d{3}\n\Z")

    def test_identical_malformed_outputs_are_rejected(self):
        malformed = {
            "header and footer only": output([HEADER, FOOTER]),
            "missing edge": output([HEADER, *EDGES[:-1], FOOTER]),
            "reordered": output([HEADER, EDGES[1], EDGES[0], *EDGES[2:], FOOTER]),
            "duplicate": output([HEADER, *EDGES[:1], *EDGES, FOOTER]),
            "wrong total": VALID.replace(b"total cost 2048", b"total cost 2049", 1),
            "wrong destination": VALID.replace(b"s0 -> s1 ", b"s0 -> s2 ", 1),
            "extra stdout": VALID + b"unexpected\n",
            "missing footer": output([HEADER, *EDGES]),
            "trailing space": VALID[:-1] + b" \n",
            "missing final newline": VALID[:-1],
        }
        for scenario, stdout in malformed.items():
            with self.subTest(scenario=scenario):
                out = io.StringIO()
                with redirect_stdout(out):
                    with self.assertRaisesRegex(SystemExit, r"before trial 1: unexpected plan output at line \d+"):
                        self.run_main(lambda args, **_: subprocess.CompletedProcess(args, 0, stdout))
                self.assertEqual(out.getvalue(), "")

    def test_each_binary_is_checked(self):
        out = io.StringIO()

        def runner(args, **_):
            stdout = VALID if args[0].name == "baseline.exe" else output([HEADER, FOOTER])
            return subprocess.CompletedProcess(args, 0, stdout)

        with redirect_stdout(out):
            with self.assertRaisesRegex(SystemExit, "after trial 1: unexpected plan output at line 2"):
                self.run_main(runner)
        self.assertEqual(out.getvalue(), "")

    def test_timeout_identifies_binary_and_trial_and_prints_no_partial_stats(self):
        calls = 0

        def runner(args, **kwargs):
            nonlocal calls
            calls += 1
            self.assertEqual(kwargs["timeout"], 0.25)
            if calls == 7:
                raise subprocess.TimeoutExpired(args, kwargs["timeout"])
            return subprocess.CompletedProcess(args, 0, VALID)

        out = io.StringIO()
        with redirect_stdout(out):
            with self.assertRaisesRegex(SystemExit, "after trial 4: planner timed out after 0.25s"):
                self.run_main(runner, "--timeout-seconds", "0.25")
        self.assertEqual(out.getvalue(), "")

    def test_nonzero_exit_identifies_binary_and_trial(self):
        def runner(args, **_):
            raise subprocess.CalledProcessError(7, args)

        out = io.StringIO()
        with redirect_stdout(out):
            with self.assertRaisesRegex(SystemExit, "before trial 1: planner exited with code 7"):
                self.run_main(runner)
        self.assertEqual(out.getvalue(), "")

    def test_invalid_deadlines_do_not_start_a_child(self):
        for value in ("0", "-1", "inf", "NaN", "tomorrow"):
            with self.subTest(value=value), redirect_stderr(io.StringIO()):
                with self.assertRaisesRegex(SystemExit, "^2$"):
                    self.run_main(lambda *args, **kwargs: self.fail("unexpected child"),
                                  "--timeout-seconds", value)


if __name__ == "__main__":
    unittest.main()
