"""Non-learning comparator for an 8-node dependency lab. No I/O or hidden fixture input.

The imputed snapshot equals the prior except for two authorized observed bits.
Estimates condition on no later interruption or state change. They do not prove
that an effect took place, grant authority to observe, or qualify execution.
"""
from collections.abc import Mapping
from itertools import permutations

GOALS = (5, 6, 7)
ORDERS = tuple(permutations(GOALS))
FULL = (1 << 8) - 1


def _validated(graph, weights, cap, prior, observations):
    if len(graph) != 8 or type(cap) is not int or not 1 <= cap <= 8:
        raise ValueError("expected eight nodes and an integral repair budget")
    if len(weights) != 3 or any(type(w) is not int or w <= 0 for w in weights):
        raise ValueError("expected three positive integral weights")
    if len(prior) != 8 or any(type(b) is not bool for b in prior):
        raise ValueError("prior must contain eight boolean observations")
    masks = []
    for i, parents in enumerate(graph):
        if any(type(j) is not int or not 0 <= j < i for j in parents):
            raise ValueError("parents must precede their child")
        if len(set(parents)) != len(parents):
            raise ValueError("repeated graph edge")
        ancestors = 1 << i
        for j in parents:
            ancestors |= masks[j]
        masks.append(ancestors)
    scope = masks[5] | masks[6] | masks[7]
    observed = list(observations.items() if isinstance(observations, Mapping) else observations)
    if len(observed) not in (0, 2):
        raise ValueError("use the stale control or two distinct verified probes")
    view = sum(1 << i for i,v in enumerate(prior) if v)
    visited = 0
    for i,b in observed:
        if type(i) is not int or not 0 <= i < 8 or type(b) is not bool:
            raise ValueError("invalid observed index or non-boolean result")
        bit = 1 << i
        if not (scope & bit) or visited & bit:
            raise ValueError("out-of-scope or repeated probe")
        visited |= bit
        view = (view | bit) if b else (view & ~bit)
    return masks, view, scope.bit_count(), len(observed)


def estimates(graph, weights, cap, prior, observations):
    masks, imputed, probes, observation_probes = _validated(graph, weights, cap, prior, observations)
    total_weight = sum(weights)
    out = {}
    for order in ORDERS:
        state = imputed
        for goal in order:
            missing = masks[goal] & ~state & FULL
            used = (state & ~imputed).bit_count()
            if missing.bit_count() <= cap - used:
                state |= missing
        writes = (state & ~imputed).bit_count()
        gain = sum(w for w,i in zip(weights, GOALS) if (state & masks[i]) == masks[i])
        # Exact integer numerators make ties independent of float noise.
        # Distinct execution probes cover the scope on every uninterrupted run;
        # observations are deliberately not reused by the executor.
        den = 32 * cap * total_weight
        num = gain*32*cap - writes*8*total_weight - (probes+observation_probes)*cap*total_weight
        out[order] = dict(utility=num/den, numerator=num, denominator=den,
                          writes=writes, probes=probes, observation_probes=observation_probes,
                          weighted_complete=gain/total_weight)
    return out


def estimated_orders(graph, weights, cap, prior, observations):
    return {o:r["utility"] for o,r in estimates(graph, weights, cap, prior, observations).items()}


def pick_order(graph, weights, cap, prior, observations):
    rows = estimates(graph, weights, cap, prior, observations)
    return max(ORDERS, key=lambda o: rows[o]["numerator"])
