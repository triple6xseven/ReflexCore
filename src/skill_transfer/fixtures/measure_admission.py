"""Paired locked-release benchmark and exact evidence comparison.

Only owned synthetic fixtures. A changed implementation hash and recipe
envelope pin are expected; they are not changed observations or policy data.
"""
import argparse
import hashlib
import json
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from measure_wire import command

FINGERPRINTS = {"recipe_sha256", "issuer_implementation_sha256", "implementation_sha256"}


def differences(a, b, path=()):
    if type(a) is not type(b):
        raise RuntimeError(f"type difference at {path}")
    if isinstance(a, dict):
        if a.keys() != b.keys():
            raise RuntimeError(f"key difference at {path}")
        for key in a:
            yield from differences(a[key], b[key], (*path, key))
    elif isinstance(a, list):
        if len(a) != len(b):
            raise RuntimeError(f"size difference at {path}")
        for i, (left, right) in enumerate(zip(a, b)):
            yield from differences(left, right, (*path, i))
    elif a != b:
        if not (path and path[-1] in FINGERPRINTS
                and isinstance(a, str) and len(a) == len(b) == 64
                and all(c in "0123456789abcdef" for c in a + b)):
            raise RuntimeError(f"evidence changed at {path}")
        yield ".".join(map(str, path))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--pairs", type=int, default=5)
    opts = parser.parse_args()
    if not hasattr(os, "wait4") or opts.pairs < 2:
        parser.error("requires Unix wait4 and at least two pairs")
    binaries = [opts.baseline.resolve(), opts.candidate.resolve()]
    environment = dict(os.environ, REFLEXCORE_TRANSFER_WORKERS="1")
    reports = [None, None]
    samples = [[], []]
    with tempfile.TemporaryFile() as out:
        for i in range(opts.pairs + 1):
            for k in (i % 2, 1 - i % 2):
                out.seek(0)
                out.truncate()
                start = time.perf_counter_ns()
                child = subprocess.Popen(command(binaries[k], ["benchmark"]), stdin=subprocess.DEVNULL,
                                         stdout=out, env=environment)
                _, status, usage = os.wait4(child.pid, 0)
                child.returncode = os.waitstatus_to_exitcode(status)
                wall = (time.perf_counter_ns() - start) / 1e6
                if child.returncode:
                    raise RuntimeError(f"benchmark exited {child.returncode}")
                out.seek(0)
                report = out.read()
                if reports[k] is None:
                    reports[k] = report
                if report != reports[k]:
                    raise RuntimeError(f"non-deterministic report in arm {k}")
                if i:
                    samples[k].append((wall, (usage.ru_utime + usage.ru_stime) * 1000))
    changed = list(differences(*map(json.loads, reports)))
    if not changed:
        raise RuntimeError("implementation change indicator missing")
    print(json.dumps(dict(pairs=opts.pairs,
                          wall_cpu_medians_ms=[[statistics.median(c) for c in zip(*arm)] for arm in samples],
                          exact_per_arm_sha256=[hashlib.sha256(r).hexdigest() for r in reports],
                          only_changed_fingerprints=changed), indent=2))


if __name__ == "__main__":
    main()
