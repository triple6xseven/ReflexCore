"""Compare two release executables on the same 2,048-step read-only goal."""
import argparse
from itertools import zip_longest
import json
import math
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


STEPS = 2048
DEFAULT_TIMEOUT_SECONDS = 30
PREVIEW = "[ReflexCore] Preview only. Append --execute to run the verified skills."


def make_goal():
    return {
        "schema": "reflexcore.goal.v1",
        "name": "chain",
        "initial_state": "s0",
        "goal_state": f"s{STEPS}",
        "skills": [
            {"id": f"a{i:04}", "from": f"s{i}", "to": f"s{i+1}", "flow": "demo", "cost": 1}
            for i in range(STEPS)
        ],
    }


def expected_stdout(goal):
    skills = goal["skills"]
    cost = sum(skill["cost"] for skill in skills)
    lines = [f"[ReflexCore] Goal plan: {len(skills)} skills, total cost {cost}"]
    lines.extend(
        f"  {index:02}. {skill['id']}: {skill['from']} -> {skill['to']} [flow]"
        for index, skill in enumerate(skills, 1)
    )
    lines.append(PREVIEW)
    return ("\n".join(lines) + "\n").encode("ascii")


def validate_stdout(actual, expected):
    actual = actual.replace(b"\r\n", b"\n")
    if actual != expected:
        for index, (seen, wanted) in enumerate(
            zip_longest(actual.split(b"\n"), expected.split(b"\n")), 1
        ):
            if seen != wanted:
                raise ValueError(f"unexpected plan output at line {index}")


def positive_timeout(value):
    try:
        seconds = float(value)
    except ValueError as exc:
        raise argparse.ArgumentTypeError("expected a positive, finite number of seconds") from exc
    if not math.isfinite(seconds) or seconds <= 0:
        raise argparse.ArgumentTypeError("expected a positive, finite number of seconds")
    return seconds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument(
        "--timeout-seconds", type=positive_timeout, default=DEFAULT_TIMEOUT_SECONDS,
        help="per-invocation timeout (default: %(default)s seconds)",
    )
    args = parser.parse_args()
    binaries = [args.before.resolve(), args.after.resolve()]
    names = ["before", "after"]
    times = [[], []]
    with tempfile.TemporaryDirectory(prefix="reflex-planner-") as directory:
        goal = make_goal()
        manifest = Path(directory) / "chain.json"
        manifest.write_text(json.dumps(goal), encoding="utf-8")
        expected = expected_stdout(goal)
        for trial in range(22):
            for i in ([0, 1] if trial % 2 == 0 else [1, 0]):
                context = f"{names[i]} trial {trial + 1}"
                start = time.perf_counter_ns()
                try:
                    result = subprocess.run(
                        [binaries[i], "agent", "plan", manifest], cwd=directory,
                        capture_output=True, check=True, timeout=args.timeout_seconds,
                    )
                except subprocess.TimeoutExpired as exc:
                    raise SystemExit(f"{context}: planner timed out after {exc.timeout:g}s") from exc
                except subprocess.CalledProcessError as exc:
                    raise SystemExit(f"{context}: planner exited with code {exc.returncode}") from exc
                except OSError as exc:
                    raise SystemExit(f"{context}: could not run planner: {exc}") from exc
                ms = (time.perf_counter_ns() - start) / 1_000_000
                try:
                    validate_stdout(result.stdout, expected)
                except ValueError as exc:
                    raise SystemExit(f"{context}: {exc}") from exc
                if trial >= 2:
                    times[i].append(ms)
    for name, samples in zip(names, times):
        p95 = sorted(samples)[math.ceil(.95 * len(samples)) - 1]
        print(f"{name} n={len(samples)} p50_ms={statistics.median(samples):.3f} p95_ms={p95:.3f}")


if __name__ == "__main__":
    main()
