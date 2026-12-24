"""Linux-only paired measurement of Skill Transfer collection bounds.

The oversized requests are synthetically invalid, and must never train or
produce a report. Positive fixtures come from the baseline's owned adapter.
"""

import argparse
import json
import os
import subprocess
from pathlib import Path

from measure_wire import command, compact, measure


def run(binary, args, data=None, *, valid=True):
    p = subprocess.run(command(binary, args), input=data or b"", capture_output=True)
    if valid:
        if p.returncode != 0:
            raise RuntimeError(p.stderr.decode(errors="replace"))
        return p.stdout
    if p.returncode == 0 or p.stdout:
        raise RuntimeError("inadmissible input unexpectedly returned evidence")
    return p.stderr


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    if not hasattr(os, "wait4"):
        parser.error("requires a Unix host with wait4")
    binaries = [args.baseline.resolve(), args.candidate.resolve()]
    old, new = binaries
    source = json.loads(run(old, ["fixture-corpus", "source", "64"]))
    compact_source = compact(source)
    seed = dict(source["episodes"][0], terminal="unknown", interventions=0,
                decisions=[], family="wire-stress")

    def observation(i):
        return dict(state="contradicted", freshness="stale", pending_ms=100000 + i,
                    remaining_reads=32, alternate_available=False)

    def decision(i):
        return dict(sequence=i + 1, observation=observation(i), intent="wait",
                    next=observation(i + 1), finding="unknown")

    def corpus(episodes):
        return dict(schema=source["schema"], episodes=episodes)

    def fit(doc):
        data = compact(dict(schema="reflexcore.transfer.fit.v1", parent=None, corpus=doc))
        if len(data) >= 9 * 1024 * 1024:
            raise RuntimeError("stress envelope itself exceeded wire cap")
        return data

    late_episode = corpus([dict(seed, episode_id=f"wire-{i}") for i in range(256)] +
                          [{"must_not_decode": True}])
    late_decision = corpus([dict(seed, episode_id="wire-decisions",
                                 decisions=[decision(i) for i in range(128)] +
                                 [{"must_not_decode": True}])])
    for doc, error in [(late_episode, b"transfer corpus exceeds episode limit"),
                       (late_decision, b"transfer episode exceeds decision limit")]:
        data = fit(doc)
        before, after = [run(b, ["fit"], data, valid=False) for b in binaries]
        if b"must_not_decode" not in before or error not in after:
            raise RuntimeError("missing fail-earlier counterexample")
    print(json.dumps(dict(early_rejection_counterexamples=2)), flush=True)

    many_episodes = corpus([dict(seed, episode_id=f"wire-{i}") for i in range(6000)])
    many_decisions = corpus([dict(seed, episode_id="wire-decisions",
                                 decisions=[decision(i) for i in range(20000)])])
    # Both versions are expected to reject each oversized request. Positive
    # control compares the exact validated result and scratch capsule.
    count = sum(len(e["decisions"]) for e in source["episodes"])
    measure(binaries, "valid-owned-import", ["validate-corpus"], compact_source,
            len(compact_source), 64, count, 25)
    measure(binaries, "valid-owned-fit", ["fit"], fit(source),
            len(compact_source), 64, count, 25)
    measure(binaries, "oversized-episode-count", ["fit"], fit(many_episodes),
            None, 6000, 0, 18, valid=False)
    measure(binaries, "oversized-decision-count", ["fit"], fit(many_decisions),
            None, 1, 20000, 18, valid=False)


if __name__ == "__main__":
    main()
