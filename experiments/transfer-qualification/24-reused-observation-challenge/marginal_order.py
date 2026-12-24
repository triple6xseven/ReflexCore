"""Small exact six-order planning comparator, for isolated dependency fixtures.

A complete, fault-free execution visits all goal closures. Within one owned
session each pre-choice probe remains in the execution cache, so there is *one*
logical probe charge per distinct required record. Verification calls, invalid
events and interrupted executions remain the executor/witness's responsibility.

Hypothesis (not learned): each still-unobserved bit in scope differs from its
prior independently with probability 1/4. Marginalize over all possible such
masks, including the prior. Observed bits are held fixed. Only a fixed order
is selected, never a hindsight order for each latent mask. The estimates are
conditional on completing the task and do not predict grant/fault probability.
"""
from collections.abc import Mapping
from itertools import permutations

GOALS = (5, 6, 7)
ORDERS = tuple(permutations(GOALS))

def _observed_view(graph, weights, cap, prior, observations):
    if (len(graph) != 8 or type(cap) is not int or not 1 <= cap <= 8
            or len(weights) != 3 or any(type(w) is not int or w <= 0 for w in weights)
            or len(prior) != 8 or any(type(v) is not bool for v in prior)):
        raise ValueError("invalid bounded planning view")
    masks = []
    for i, parents in enumerate(graph):
        if (not isinstance(parents, (list, tuple)) or len(parents) > i
                or any(type(p) is not int or not 0 <= p < i for p in parents)
                or len(parents) != len(set(parents))):
            raise ValueError("expected unique earlier prerequisite nodes")
        m = 1 << i
        for parent in parents:
            m |= masks[parent]
        masks.append(m)
    scope = masks[5] | masks[6] | masks[7]
    observed = tuple(observations.items() if isinstance(observations, Mapping) else observations)
    if len(observed) not in (0, 2):
        raise ValueError("expected no probes or two distinct observed bits")
    mask = sum((1 << i) for i, bit in enumerate(prior) if bit) & scope
    seen = 0
    for i, bit in observed:
        if type(i) is not int or not 0 <= i < 8 or type(bit) is not bool:
            raise ValueError("invalid observation")
        flag = 1 << i
        if not (flag & scope) or (flag & seen):
            raise ValueError("unscoped or repeated observation")
        seen |= flag
        mask = (mask | flag) if bit else (mask & ~flag)
    return masks, scope, mask, seen

def _outcome_numerator(masks, weights, cap, scope_size, start, order):
    state = start
    writes = 0
    for goal in order:
        missing = masks[goal] & ~state
        need = missing.bit_count()
        if need <= cap - writes:
            writes += need
            state |= missing
    gain = sum(w for w, g in zip(weights, GOALS) if state & masks[g] == masks[g])
    weight_sum = sum(weights)
    return gain * 32 * cap - writes * 8 * weight_sum - scope_size * weight_sum * cap

def scores(graph, weights, cap, prior, observations, *, impute_only=False):
    """Return exact numerator/denominator per order, not calibrated confidence."""
    if type(impute_only) is not bool:
        raise ValueError("invalid comparator")
    masks, scope, estimate, seen = _observed_view(graph, weights, cap, prior, observations)
    unknown = 0 if impute_only else scope & ~seen
    n = unknown.bit_count()
    den = 32 * cap * sum(weights) * (4 ** n)
    totals = [0] * len(ORDERS)
    # Enumerate submasks; a state with k flips has mass 3^(n-k) / 4^n.
    flips = unknown
    while True:
        state = estimate ^ flips
        mass = 3 ** (n - flips.bit_count())
        for j, order in enumerate(ORDERS):
            totals[j] += mass * _outcome_numerator(masks, weights, cap, scope.bit_count(), state, order)
        if flips == 0:
            break
        flips = (flips - 1) & unknown
    return {o: (num, den) for o, num in zip(ORDERS, totals)}

def pick_order(graph, weights, cap, prior, observations):
    rows = scores(graph, weights, cap, prior, observations)
    return max(ORDERS, key=lambda o: rows[o][0])

def pick_imputed(graph, weights, cap, prior, observations):
    rows = scores(graph, weights, cap, prior, observations, impute_only=True)
    return max(ORDERS, key=lambda o: rows[o][0])
