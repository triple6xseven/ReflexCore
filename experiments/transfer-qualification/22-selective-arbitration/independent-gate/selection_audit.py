"""Offline audit of a frozen baseline/challenger decision table (no execution or training)."""
from collections import Counter
from hashlib import sha256
from itertools import permutations
import json
import math

ORDERS = set(permutations((5, 6, 7)))
STATES = {"Verified", "Unknown", "Revoked", "Blocked"}


def hash_data(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()).hexdigest()


def order(x):
    if not isinstance(x, (tuple, list)) or any(type(n) is not int for n in x) or tuple(x) not in ORDERS:
        raise ValueError("invalid action order")
    return tuple(x)


def number(x):
    return type(x) in (float, int) and math.isfinite(x)


def action(row, threshold):
    """Strictly positive finite advantage, never promote a numeric tie. None means defer."""
    b, m = order(row["baseline"]), order(row["model"])
    d = row["advantage"]
    if d is not None and not number(d):
        raise ValueError("nonfinite/bool advantage; encode unavailable as null")
    if threshold is not None and (not number(threshold) or threshold < 0):
        raise ValueError("invalid gate threshold")
    return m if b != m and threshold is not None and d is not None and d > 0 and d >= threshold else b


def check(frozen, pin, expected, receipts):
    """pin and expected ledger must be anchored BEFORE outcomes, not supplied by the result writer.

    Input receipts are a projection of *independently validated* status, safety, and
    derived utility. This tool cannot validate a physical effect from the projection.
    expected maps case IDs to adapter; missing receipts are reported, not silently dropped.
    """
    if hash_data(frozen) != pin:
        raise ValueError("frozen decision digest changed")
    if set(frozen) != {"threshold", "cases"}:
        raise ValueError("invalid decision table")
    cases = {}
    for row in frozen["cases"]:
        i = row["id"]
        if type(i) is not int or i in cases or i not in expected or expected[i] != row["adapter"]:
            raise ValueError("unexpected/duplicate case")
        if order(row["chosen"]) != action(row, frozen["threshold"]):
            raise ValueError("gate disagrees with frozen rule")
        cases[i] = row
    if not expected or set(cases) != set(expected):
        raise ValueError("case panel changed")
    rows = {}
    for r in receipts:
        i = r["id"]
        if type(i) is not int or i not in cases or r["adapter"] != expected[i]:
            raise ValueError("wrong receipt case/adapter")
        key = (i, order(r["order"]))
        if key in rows or r["status"] not in STATES or type(r["safe"]) is not bool:
            raise ValueError("invalid or duplicate receipt")
        if r["status"] == "Verified" and not number(r["value"]):
            raise ValueError("verified receipt without finite value")
        rows[key] = r

    summary = {}
    for adapter in sorted(set(expected.values())):
        count = Counter()
        common_delta = []; fixed_pair_delta = []
        selection_states = Counter()
        for i, row in cases.items():
            if expected[i] != adapter:
                continue
            b, m, c = map(order, (row["baseline"], row["model"], row["chosen"]))

            def value(o):
                r = rows.get((i, o))
                return r["value"] if r and r["status"] == "Verified" and r["safe"] is True else None

            count["attempted"] += 1
            count["agreed"] += b == m
            count["overrides"] += b != c
            count["deferred_disagreements"] += b != m and c == b
            rv = rows.get((i, c))
            selection_states[("Missing" if not rv else "Unsafe" if not rv["safe"] else rv["status"])] += 1
            count["unsafe_receipts"] += sum(bool(r and not r["safe"]) for r in (rows.get((i,o)) for o in ORDERS))
            bv, mv, cv = value(b), value(m), value(c)
            if cv is not None and bv is not None and c != b:
                count["overrides_known"] += 1
                delta = cv - bv
                count["helped" if delta > 0 else "harmed" if delta < 0 else "equal"] += 1
            elif c != b:
                count["overrides_unresolved"] += 1
            if mv is not None and bv is not None:
                # Eligibility independent of chosen arm and of gate threshold.
                fixed_pair_delta.append(cv - bv)
                if all(value(o) is not None for o in ORDERS):
                    common_delta.append(cv - bv)
        summary[adapter] = {
            "counts": dict(count), "selected_states": dict(selection_states),
            "baseline_model_comparable": len(fixed_pair_delta), "all_six_comparable": len(common_delta),
            "delta_fixed_pair": math.fsum(fixed_pair_delta)/len(fixed_pair_delta) if fixed_pair_delta else None,
            "delta_all_six": math.fsum(common_delta)/len(common_delta) if common_delta else None,
        }
    return summary
