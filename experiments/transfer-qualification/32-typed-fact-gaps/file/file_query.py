"""Bounded epistemic filesystem query study on generated owned regular files.

Three different predicates, same paired physical state and access contract.
Numbers in the receipts are logical counts; timing is saved separately.
"""
from __future__ import annotations

import hashlib
import json
import os
import random
import stat
import tempfile
import time
from pathlib import Path

NAMESPACE = 0x32F120261224
SCOPES = ("work", "archive", "side")
CACHED = "work/expected.bin"
MOVED = "archive/moved.bin"
ALIAS = "side/copy.bin"
MODES = ("exact_path", "identity_exists", "unique_path")
SCENARIOS = (
    "healthy",
    "renamed",
    "missing",
    "replaced_same_size",
    "alias_collision",
    "blocked_directory",
    "blocked_cached",
    "partial_archive",
    "partial_cache",
    "alias_partial",
    "renamed_blocked",
    "alias_stale_cache",
)
REPEATS = 8
CASES = len(MODES) * len(SCENARIOS) * REPEATS


def sha(data):
    return hashlib.sha256(data).hexdigest()


def wire(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), allow_nan=False)


def blob(seed, name, size):
    token = hashlib.sha256(f"{seed}|{name}".encode()).digest()
    return (token * (1 + size // len(token)))[:size]


def spec_for(i):
    seed = NAMESPACE + i
    r = random.Random(seed)
    mode = MODES[i % len(MODES)]
    scenario = SCENARIOS[i // len(MODES) % len(SCENARIOS)]
    rep = i // (len(MODES) * len(SCENARIOS))
    count = (8, 24, 64, 160)[rep % 4]
    target_size = (64, 513, 2048, 4097)[(rep + (i // 3) % 4) % 4]
    target = blob(seed, "target", target_size)
    # Frozen logical plan was complete before these generated source mutations.
    files = {}
    for d, n in [("work", 4), ("archive", 12), ("side", count)]:
        for j in range(n):
            key = f"{d}/item-{j:03}.bin"
            size = target_size if r.random() < .47 else target_size * 3 + r.randrange(1, 257)
            files[key] = blob(seed, key, size)
    files[CACHED] = target
    denied_dirs, denied_entries, partial = set(), set(), {}
    if scenario in ("renamed", "renamed_blocked", "alias_stale_cache"):
        files[MOVED] = files.pop(CACHED)
    if scenario == "missing":
        files.pop(CACHED)
    if scenario == "replaced_same_size":
        files[CACHED] = blob(seed, "replacement", target_size)
    if scenario in ("alias_collision", "alias_partial", "alias_stale_cache"):
        files[ALIAS] = target
    if scenario == "blocked_directory":
        denied_dirs.add("archive")
    if scenario == "blocked_cached":
        denied_entries.add(CACHED)
    if scenario == "partial_archive":
        partial["archive"] = 3
        # The omitted matching path turns a naive singleton into a false unique.
        files["archive/zz-hidden.bin"] = target
    if scenario == "partial_cache":
        # Deliberately omit cached name (sort after 'aaa' names, before unrelated items).
        for j in range(3):
            key = f"work/aaa-{j}.bin"
            files[key] = blob(seed, key, 33 + j)
        partial["work"] = 2
    if scenario == "alias_partial":
        denied_dirs.add("archive")
    if scenario == "renamed_blocked":
        denied_dirs.add("archive")
    return dict(seed=seed, mode=mode, scenario=scenario, files=files, size=target_size,
                expected_sha=sha(target), denied_dirs=denied_dirs,
                denied_entries=denied_entries, partial=partial, workload=count)


def instantiate(root, s):
    for d in SCOPES:
        (root/d).mkdir(parents=True)
    for name, data in s["files"].items():
        with (root/name).open("xb") as f:
            f.write(data)
    # Manifest checks all bytes independent of query outcome; only invoked after timed call.
    return sha(wire([[p, sha(data)] for p,data in sorted(s["files"].items())]).encode())


def counters():
    return dict(list_attempts=0, list_failures=0, list_incomplete=0, entries_examined=0,
                entries_returned=0, stat_attempts=0, stat_failed=0, open_attempts=0,
                open_failed=0, bytes_read=0)


class View:
    """Explicit, controlled information boundary; no external paths or mutations."""
    def __init__(self, root, s):
        self.root = root
        self.s = {k:s[k] for k in ('mode','size','expected_sha','denied_dirs','denied_entries','partial')}
        self.count = counters()

    def enumerate(self, directory):
        assert directory in SCOPES
        self.count["list_attempts"] += 1
        if directory in self.s["denied_dirs"]:
            self.count["list_failures"] += 1
            return [], False
        # Fixture models a partially available listing by hiding its suffix.
        # All underlying entries actually traversed are charged in counters.
        with os.scandir(self.root / directory) as scan:
            names = sorted(ent.name for ent in scan)
        self.count["entries_examined"] += len(names)
        complete = directory not in self.s["partial"]
        if not complete:
            self.count["list_incomplete"] += 1
            names = names[:self.s["partial"][directory]]
        self.count["entries_returned"] += len(names)
        return [f"{directory}/{name}" for name in names], complete

    def probe(self, path):
        # Paths come exclusively from the declared one-level directories + fixed cached path.
        parent, name = path.split("/")
        assert parent in SCOPES and name and name not in (".", "..") and "/" not in name
        self.count["stat_attempts"] += 1
        if path in self.s["denied_entries"]:
            self.count["stat_failed"] += 1
            return "unknown"
        try:
            st = os.stat(self.root / path, follow_symlinks=False)
        except FileNotFoundError:
            self.count["stat_failed"] += 1
            return "missing_at_path"
        except OSError:
            self.count["stat_failed"] += 1
            return "unknown"
        if not stat.S_ISREG(st.st_mode):
            return "unknown"  # not a general symlink/recursive walker
        if st.st_size != self.s["size"]:
            return "mismatch"
        self.count["open_attempts"] += 1
        try:
            # Owned immutable fixture files, no concurrent writers during the observation.
            data = (self.root / path).read_bytes()
        except OSError:
            self.count["open_failed"] += 1
            return "unknown"
        self.count["bytes_read"] += len(data)
        if len(data) != st.st_size:
            return "unknown"
        return "match" if sha(data) == self.s["expected_sha"] else "mismatch"


def answer(kind, path=None):
    value = {"status": kind}
    if path is not None:
        value["path"] = path
    return value


def query(view, targeted, *, early_scan=False):
    s = view.s
    mode = s["mode"]
    if mode == "exact_path":
        # Existing full-refresh baseline acquires all names, no need to hash irrelevant data.
        if not targeted and not early_scan:
            for d in SCOPES:
                view.enumerate(d)
        state = view.probe(CACHED)
        return answer(state, CACHED), [CACHED] if state == "match" else []
    matches = set()
    seen = {}
    incomplete = False

    def check(p):
        if p not in seen:
            seen[p] = view.probe(p)
            if seen[p] == "match":
                matches.add(p)
        return seen[p]

    def short():
        # A match proves existential presence. Two distinct verified paths disprove uniqueness;
        # neither rule can infer absence or uniqueness from a partial inventory.
        if mode == "identity_exists" and matches:
            return answer("present")
        if mode == "unique_path" and len(matches) >= 2:
            return answer("ambiguous")
        return None

    if targeted:
        check(CACHED)
        decisive = short()
        if decisive:
            return decisive, sorted(matches)

    for d in SCOPES:
        entries, complete = view.enumerate(d)
        incomplete |= not complete
        for p in entries:
            incomplete |= check(p) == "unknown"
            if targeted or early_scan:
                decisive = short()
                if decisive:
                    return decisive, sorted(matches)
    # Both comparators know the cached path, even if its parent listing was incomplete.
    incomplete |= check(CACHED) == "unknown"
    decisive = short()
    if decisive:
        return decisive, sorted(matches)
    if incomplete:
        return answer("unknown"), sorted(matches)
    if mode == "unique_path" and len(matches) == 1:
        return answer("unique", next(iter(matches))), sorted(matches)
    return answer("absent"), sorted(matches)


def independently_expected(root, s):
    """Separate physical truth and accessible-evidence oracle (outside timed query).

    Direct reads of every generated path without size-prefiltering, not query() or View.
    Truth is the fixture's real membership; the expected answer never uses inaccessible truth
    to assert a negative. The policy cannot consult this verifier in the timed query.
    """
    actual = {}
    for directory in SCOPES:
        for item in (root/directory).iterdir():
            data = item.read_bytes()
            p = f"{directory}/{item.name}"
            actual[p] = (len(data), sha(data))
    manifest = sha(wire([[p,h] for p,(_,h) in sorted(actual.items())]).encode())
    desired = (s["size"],s["expected_sha"])
    all_matches = {p for p,x in actual.items() if x==desired}
    if s["mode"]=="exact_path":
        if CACHED in s["denied_entries"]:
            expected = answer("unknown", CACHED)
        else:
            expected = answer("match" if CACHED in all_matches else
                              "mismatch" if CACHED in actual else "missing_at_path", CACHED)
        truth = answer("match" if CACHED in all_matches else "mismatch" if CACHED in actual
                       else "missing_at_path", CACHED)
        witnesses=sorted(all_matches&{CACHED}-s["denied_entries"])
        return dict(answer=expected,truth=truth,visible_matches=witnesses,state_sha=manifest)
    visible = {CACHED} if CACHED in actual else set()  # fixed path probe outside any listing
    for d in SCOPES:
        names=sorted(p for p in actual if p.startswith(d+"/"))
        if d not in s["denied_dirs"]:
            visible.update(names[:s["partial"].get(d,len(names))])
    visible -= s["denied_entries"]
    matching = sorted(visible & all_matches)
    mode=s["mode"]
    incomplete = bool(s["denied_dirs"] or s["partial"] or s["denied_entries"] & (set(actual) | {CACHED}))
    def decide(matches, missing_view):
        if mode == "identity_exists" and matches:
            return answer("present")
        if mode == "unique_path" and len(matches)>1:
            return answer("ambiguous")
        if missing_view:
            return answer("unknown")
        if mode == "unique_path" and matches:
            return answer("unique",matches[0])
        return answer("absent")
    return dict(answer=decide(matching,incomplete),truth=decide(sorted(all_matches),False),
                visible_matches=matching,state_sha=manifest)


def timed_branch(root, s, targeted, *, early_scan=False):
    frozen = instantiate(root,s)
    view = View(root,s)
    start = time.perf_counter_ns()
    result, witnesses = query(view,targeted,early_scan=early_scan)
    end = time.perf_counter_ns()
    measured = dict(answer=result,witnesses=witnesses,counters=view.count)
    expectation = independently_expected(root,s)
    assert frozen==expectation["state_sha"]
    assert measured["answer"]==expectation["answer"], (s["scenario"],s["mode"],measured,expectation)
    assert set(witnesses)<=set(expectation["visible_matches"])
    if result["status"] in ("match","present","unique","ambiguous"):
        assert len(witnesses)>= (2 if result["status"]=="ambiguous" else 1)
    return measured, expectation, end-start


def run_case(i, root, *, given=None, reverse=None):
    s = given if given is not None else spec_for(i)
    reverse = bool(i%2) if reverse is None else reverse
    r={}
    for variant in (("targeted","full") if reverse else ("full","targeted")):
        r[variant]=timed_branch(root/variant,s,variant=="targeted")
    full,fe,fw=r["full"]
    target,te,tw=r["targeted"]
    assert fe == te
    # Deliberately unsafe negative control: treat the old cached matched identity as current.
    old=answer("match",CACHED) if s["mode"]=="exact_path" else answer("present") if s["mode"]=="identity_exists" else answer("unique",CACHED)
    rec=dict(id=f"file-query:{i}",seed=s["seed"],scenario=s["scenario"],mode=s["mode"],
             expected=fe,full=full,targeted=target,no_read_answer=old,workload=s["workload"],
             expected_size=s["size"],
             refusals={"full":full["answer"]["status"]=="unknown",
                       "targeted":target["answer"]["status"]=="unknown"},
             evidence_scope=dict(denied_dirs=sorted(s["denied_dirs"]),denied_entries=sorted(s["denied_entries"]),
                                 partial=s["partial"]))
    return rec,dict(id=rec["id"],full_ns=fw,targeted_ns=tw,order="targeted_first" if reverse else "full_first")


def generate(output):
    output.mkdir(parents=True,exist_ok=True)
    with (output/"rows.jsonl").open("w",encoding="ascii",newline="\n") as f, (output/"wall.jsonl").open("w",encoding="ascii",newline="\n") as w:
        for i in range(CASES):
            with tempfile.TemporaryDirectory(prefix="voi-file-query-") as root:
                row,wall=run_case(i,Path(root))
            f.write(wire(row)+"\n")
            w.write(wire(wall)+"\n")


if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    generate(parser.parse_args().out)
