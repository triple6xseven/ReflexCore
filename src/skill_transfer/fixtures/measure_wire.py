"""Linux-only paired measurement for two locked-release ReflexCore binaries.

Uses owned synthetic fixtures, no installed runtime, no profiles or live input.
The large corpus is unresolved structural evidence, never sent to fit.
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


def compact(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def command(binary, args):
    return [str(binary), "learning", "transfer", *args]


def observation(i):
    return dict(state="contradicted", freshness="stale", pending_ms=100000 + i,
                remaining_reads=32, alternate_available=False)


def measure(binaries, name, args, data, canonical_bytes, episodes, decisions, pairs, *, valid=True):
    samples = [[], []]
    expected = None
    # Same prewritten stdin bytes for each child and alternate execution order.
    # wait4 reports individual child CPU time; wall time includes process startup.
    with tempfile.TemporaryFile() as inp, tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        inp.write(data)
        inp.flush()
        for i in range(pairs + 1):  # discard one warm-up pair
            for k in (i % 2, 1 - i % 2):
                inp.seek(0)
                out.seek(0)
                out.truncate()
                err.seek(0)
                err.truncate()
                start = time.perf_counter_ns()
                child = subprocess.Popen(command(binaries[k], args), stdin=inp, stdout=out, stderr=err)
                _, status, usage = os.wait4(child.pid, 0)
                child.returncode = os.waitstatus_to_exitcode(status)
                wall_ms = (time.perf_counter_ns() - start) / 1e6
                out.seek(0)
                result = out.read()
                err.seek(0)
                if valid:
                    if child.returncode != 0:
                        raise RuntimeError(err.read().decode(errors="replace"))
                    if expected is None:
                        expected = result
                    if result != expected:
                        raise RuntimeError(f"{name}: output differs across exact paired invocations")
                elif child.returncode == 0 or result:
                    raise RuntimeError(f"{name}: bad input was not refused")
                if i:
                    samples[k].append((wall_ms, (usage.ru_utime + usage.ru_stime) * 1000))
    old, new = [[statistics.median(column) for column in zip(*arm)] for arm in samples]
    print(json.dumps(dict(test=name, wire_bytes=len(data), canonical_corpus_bytes=canonical_bytes,
                          episodes=episodes, decisions=decisions, pairs=pairs,
                          old_wall_cpu_ms=old, new_wall_cpu_ms=new,
                          both_refused=not valid,
                          same_output_sha256=hashlib.sha256(expected).hexdigest() if valid else None)), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    opts = parser.parse_args()
    if not hasattr(os, "wait4"):
        parser.error("requires a Unix host with wait4")
    binaries = [opts.baseline.resolve(), opts.candidate.resolve()]
    source = json.loads(subprocess.check_output(command(binaries[0], ["fixture-corpus", "source", "64"])))
    small = compact(source)
    # Mirror the bounded-corpus unit test. The complete trajectory is deliberately
    # unresolved; its generic IDs are not an owned training allocation.
    seed = dict(source["episodes"][0], terminal="unknown", interventions=0, family="synthetic-wire-stress")
    seed["decisions"] = [dict(sequence=i + 1, observation=observation(i), intent="wait",
                             next=observation(i + 1), finding="unknown") for i in range(128)]
    large = compact(dict(schema=source["schema"], episodes=[dict(seed, episode_id=f"wire-stress-{i}") for i in range(180)]))
    if not len(small) < len(large) < 8 * 1024 * 1024:
        raise RuntimeError("unexpected corpus size")
    padded = small + b" " * (len(large) - len(small))
    fit = compact(dict(schema="reflexcore.transfer.fit.v1", parent=None, corpus=source))
    decisions = sum(len(e["decisions"]) for e in source["episodes"])
    measure(binaries, "large-import", ["validate-corpus"], large, len(large), 180, 180 * 128, 18)
    measure(binaries, "compact-import", ["validate-corpus"], small, len(small), 64, decisions, 25)
    measure(binaries, "padded-import", ["validate-corpus"], padded, len(small), 64, decisions, 18)
    measure(binaries, "owned-fit", ["fit"], fit, len(small), 64, decisions, 25)


if __name__ == "__main__":
    main()
