"""Linux-only paired resource test for baseline and candidate Skill Transfer.

Uses the baseline's existing owned benchmark capsules. Oversize input is a
synthetic inadmissible fit envelope, not a workload admitted to training.
"""

import argparse
import json
import os
import subprocess
from pathlib import Path


from measure_wire import command, compact, measure

def run(binary, args, data=b"", *, valid=True):
    child = subprocess.run(command(binary, args), input=data, capture_output=True)
    if valid:
        if child.returncode:
            raise RuntimeError(child.stderr.decode(errors="replace"))
        return child.stdout
    if child.returncode == 0 or child.stdout:
        raise RuntimeError("inadmissible input unexpectedly returned a report or artifact")
    return child.stderr


def capsules(report):
    largest = {}

    def visit(value):
        if isinstance(value, dict):
            if value.get("schema") == "reflexcore.transfer.capsule.v1":
                k = value["backend"]
                if k not in largest or len(value["artifact"]) > len(largest[k]["artifact"]):
                    largest[k] = value
            else:
                for item in value.values():
                    visit(item)
        elif isinstance(value, list):
            for item in value:
                visit(item)

    visit(report)
    return largest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    if not hasattr(os, "wait4"):
        parser.error("requires a Unix host with wait4")
    binaries = [args.baseline.resolve(), args.candidate.resolve()]
    old, new = binaries
    cohort = capsules(json.loads(run(old, ["benchmark"])))
    if len(cohort) != 7:
        raise RuntimeError("unexpected backend coverage in owned benchmark")
    # Compare one largest actual exported capsule per backend, unchanged bytes
    # and corrupted hash. Inspect and run-fixture both exercise the loader.
    for key, capsule in cohort.items():
        good = compact(capsule)
        bad = compact(dict(capsule, artifact_sha256="0" * 64))
        for cli in (["inspect-capsule"], ["run-fixture", "target", "holdout", "0"]):
            if run(old, cli, good) != run(new, cli, good):
                raise RuntimeError(f"{key}: output changed")
            for binary in binaries:
                run(binary, cli, bad, valid=False)
    print(json.dumps(dict(backends={k: len(v["artifact"]) for k, v in cohort.items()},
                          matching_positive_pairs=14, matching_refusal_pairs=14)), flush=True)
    target = json.loads(run(old, ["fixture-corpus", "target", "16"]))
    parent = cohort["recovery.table"]

    def fit(proposed):
        data = compact(dict(schema="reflexcore.transfer.fit.v1", parent=proposed, corpus=target))
        if len(data) >= 9 * 1024 * 1024:
            raise RuntimeError("stress envelope itself exceeded the wire cap")
        return data

    late = fit(dict(parent, artifact=[0] * (64 * 1024 + 1) + ["must not decode"]))
    before, after = [run(b, ["fit"], late, valid=False) for b in binaries]
    if b"must not decode" not in before or b"transfer artifact exceeds size bound" not in after:
        raise RuntimeError("missing fail-earlier counterexample")
    stress = fit(dict(parent, artifact=[0] * 2_000_000))
    measure(binaries, "largest-valid-inspect", ["inspect-capsule"], compact(cohort["recovery.second-correction"]), None, None, None, 25)
    measure(binaries, "base-valid-inspect", ["inspect-capsule"], compact(parent), None, None, None, 25)
    measure(binaries, "oversized-nested-fit", ["fit"], stress, None, None, None, 18, valid=False)


if __name__ == "__main__":
    main()
