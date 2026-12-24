"""Study 31: an offline, explicitly owned, matched filesystem inventory fixture."""
from __future__ import annotations

import hashlib
import json
import random
import tempfile
from pathlib import Path

NAMESPACE = 0x31F120261224
COST_SCALE = 1024
MAX_SCAN_FILES = 32
FIELDS = ("verified_fraction", "plateau_ratio", "observation_age_ratio", "plan_age_ratio",
          "prior_refresh_count_normalized", "estimated_refresh_cost_ratio",
          "uncertainty_ratio", "workload_ratio")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def wire(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), allow_nan=False)


def weight(data):
    # Virtual I/O: one open + one unit per started block of 256 bytes.
    return 1 + (len(data) + 255) // 256


def content(seed, key, size):
    token = f"{seed}|{key}|".encode("ascii")
    return (token * (1 + size // len(token)))[:size]


def sample(i):
    seed = NAMESPACE + i
    r = random.Random(seed)
    n = r.randrange(4, 13)
    order = list(range(n))
    r.shuffle(order)
    done = r.randrange(1, n)
    sizes = [r.randrange(40, 1000) for _ in range(n)]
    extras = r.randrange(0, 26)
    age = r.randrange(2, 65)
    lags = sorted(r.sample(range(1, 21), 5), reverse=True)
    available = [r.random() < .80 for _ in lags]
    # The decision is immediately before one previously unattempted authorized batch.
    # Earlier copies and their count are event history, never model labels.
    per_tick = sorted(r.choices(range(5), k=done))
    prior = r.randrange(0, 4)
    state = r.choices(["admitted", "no_refresh", "stopped", "wrong_generation"],
                      [81, 10, 5, 4])[0]
    terminal = r.random() >= .045
    readable = r.random() >= .075
    # Hidden source-side churn has irreducible noise. The prior age is not a label.
    period = age / 64
    moved = []
    missing = []
    damaged = []
    for k in order[done:]:
        event = r.random()
        if event < .03 + .11 * period:
            missing.append(k)
        elif event < .06 + .13 * period:
            damaged.append(k)
        elif event < .09 + .75 * period:
            moved.append(k)
    return dict(seed=seed, n=n, order=order, done=done, sizes=sizes, extras=extras,
                age=age, lags=lags, available=available, per_tick=per_tick, prior=prior,
                authority=state, terminal=terminal, readable=readable,
                moved=moved, missing=missing, damaged=damaged)


def make_state(d, s):
    src, dst = d / "src", d / "dst"
    src.mkdir(parents=True)
    dst.mkdir()
    goal = {}
    for k, size in enumerate(s["sizes"]):
        data = content(s["seed"], f"item-{k}", size)
        goal[k] = digest(data)
        (src / f"slot-{k}").write_bytes(data)
    for k in range(s["extras"]):
        (src / f"decoy-{k}").write_bytes(content(s["seed"], f"extra-{k}", 80))
    old_scan_estimate = 2 + sum(1 + weight(p.read_bytes()) for p in src.iterdir())
    # Physical read-only predecision progress samples; declined samples stay unknown.
    history = []
    cursor = 0
    for j, (lag, available) in enumerate(zip(s["lags"], s["available"])):
        while cursor < s["done"] and s["per_tick"][cursor] == j:
            k = s["order"][cursor]
            (dst / str(k)).write_bytes((src / f"slot-{k}").read_bytes())
            cursor += 1
        vals = [int(p.name) for p in dst.iterdir() if digest(p.read_bytes()) == goal[int(p.name)]] if available else None
        history.append([-lag, sorted(vals) if vals is not None else None])
    assert cursor == s["done"]
    for k in s["moved"]:
        (src / f"slot-{k}").rename(src / f"relocated-{k}")
    for k in s["missing"]:
        (src / f"slot-{k}").unlink()
    for k in s["damaged"]:
        (src / f"slot-{k}").write_bytes(content(s["seed"], f"changed-{k}", 90))
    return src, dst, goal, old_scan_estimate, history


def features(s, estimate, hist):
    known = [(idx, t, members) for idx, (t, members) in enumerate(hist) if members is not None]
    last_frac = len(known[-1][2]) / s["n"] if known else 0
    age = -known[-1][1] / 20 if known else 1
    run = 0
    if hist[-1][1] is not None:
        for i in range(len(hist) - 2, -1, -1):
            if hist[i][1] != hist[-1][1]:
                break
            run += 1
    return [last_frac, run / 4, age, s["age"] / 64, s["prior"] / 3,
            estimate / COST_SCALE, 1 - len(known)/5, s["n"]/12]


def state_digest(src, dst):
    return digest(wire([[p.parent.name, p.name, digest(p.read_bytes())]
                        for p in sorted((*src.iterdir(), *dst.iterdir()))]).encode())


def independent_witness(dst, s, available):
    """No writer-returned count, file digest list, or claimed success accepted."""
    if not available:
        return None
    good, unexpected = [], []
    expected = {str(k): digest(content(s["seed"], f"item-{k}", s["sizes"][k])) for k in range(s["n"])}
    for entry in dst.iterdir():
        got = digest(entry.read_bytes())
        if got == expected.get(entry.name):
            good.append(int(entry.name))
        else:
            unexpected.append(entry.name)
    if unexpected:
        raise ValueError("unexpected or corrupt output")
    return sorted(good)


def branch(d, s, ask):
    src, dst, goal, estimate, hist = make_state(d, s)
    prehash = state_digest(src, dst)
    before = independent_witness(dst, s, True)
    work = list(s["order"][s["done"]:])
    rights = s["authority"]
    eligible = rights == "admitted"
    source_plan = {k: f"slot-{k}" for k in work}
    io, events, writes = 0, [], []
    scan_units = 0
    if ask and eligible:
        scan_units = 1      # issue read-only request even if source is unavailable
        if not s["readable"]:
            events.append("inventory_unavailable")
        else:
            names = sorted(src.iterdir())
            scan_units += 1 + len(names)  # listing + one entry per name, including refused/partial returns
            if len(names) > MAX_SCAN_FILES:
                events.append("over_budget")
            else:
                index = {}
                for p in names:
                    data = p.read_bytes()
                    scan_units += weight(data)
                    key = digest(data)
                    index[key] = p.name if key not in index else None
                # Only change the in-memory path for an already-approved work item.
                # An unknown/missing/ambiguous entry never widens the work list.
                source_plan = {k: index[goal[k]] for k in work if index.get(goal[k])}
                events.append("inventory_complete")
        io += scan_units
    elif ask:
        events.append("review_denied")
    if rights not in ("stopped", "wrong_generation"):
        for k in work:             # each item was never attempted in earlier batches
            if k not in source_plan:
                continue
            io += 1
            try:
                data = (src / source_plan[k]).read_bytes()
            except FileNotFoundError:
                continue
            io += weight(data) - 1
            if digest(data) != goal[k]:
                continue
            with (dst / str(k)).open("xb") as f:  # no overwrite or repeated side-effect
                f.write(data)
            writes.append(k)
            io += weight(data)
    after = independent_witness(dst, s, s["terminal"])
    return dict(pre=prehash, before=before, after=after, history=hist,
                features=features(s, estimate, hist), io=io, scan_io=scan_units, events=events,
                writes=writes, final_goal=digest(wire(goal).encode()))


def case(i, directory, *, spec=None, reverse=False):
    s = sample(i) if spec is None else spec
    ba = {}
    for b in ((True, False) if reverse else (False, True)):
        ba[b] = branch(directory / ("refresh" if b else "continue"), s, b)
    b, r = ba[False], ba[True]
    for k in ("pre", "before", "history", "features","final_goal"):
        assert b[k] == r[k], k
    for a in ba.values():
        assert not set(a["before"]).intersection(a["writes"])
        assert len(a["writes"]) == len(set(a["writes"]))
    admissible = s["authority"] == "admitted"
    if not admissible:
        assert b["after"] == r["after"] and b["io"] == r["io"] and r["scan_io"] == 0
    if s["authority"] in ("stopped", "wrong_generation"):
        assert not b["writes"] and not r["writes"]
    ok = b["after"] is not None and r["after"] is not None
    row = dict(id=f"file:{i}", split="train" if i < 128 else "calibration" if i < 192 else "eval",
               features=b["features"], baseline_completed=None if b["after"] is None else len(b["after"])/s["n"],
               refresh_completed=None if r["after"] is None else len(r["after"])/s["n"],
               baseline_cost=b["io"]/COST_SCALE, refresh_cost=r["io"]/COST_SCALE, admissible=admissible, verified=ok)
    # Member masks and costs permit independent checking without a single raw name or payload.
    rec = dict(id=row["id"],initial_state_sha=b["pre"],goal_sha=b["final_goal"], history=b["history"],items=s["n"],
               plan_age=s["age"],prior_refresh_count=s["prior"],pre_scan_estimate=round(b["features"][5]*COST_SCALE),
               pre_verified=b["before"],authority=s["authority"],events=r["events"],baseline_writes=b["writes"],
               refresh_writes=r["writes"], baseline_after=b["after"],refresh_after=r["after"],
               baseline_io=b["io"],refresh_io=r["io"],scan_io=r["scan_io"])
    return row, rec


def generate(output):
    output.mkdir(parents=True, exist_ok=True)
    with (output/"rows.jsonl").open("w",encoding="ascii",newline="\n") as f, (output/"witness.jsonl").open("w",encoding="ascii",newline="\n") as g:
        for i in range(320):
            with tempfile.TemporaryDirectory(prefix="voi-file-") as root:
                row, rec = case(i, Path(root))
            f.write(wire(row)+"\n")
            g.write(wire(rec)+"\n")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    opts=parser.parse_args()
    generate(opts.out)
