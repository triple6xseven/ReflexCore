"""Bounded, exact conditional query planning for two read-only proof routes.

Only costs and the supplied predictor are inputs to the optimizer; outcome
receipts and terminal verification do not belong here. `predict(r, f, prior)`
receives zero-based route/fact indices and the ordered tuple of preceding T
facts in that SAME route. F and U both stop a route. The model's T probabilities
are conditional on that preceding T path; no independence between facts in
one route is assumed. The fallback route model is unchanged by observations
from the first route (the experiment's explicit cross-route assumption).

Before starting any route, its *entire* cost must fit. Actual charged cost is
only the units spent before the stop. An all-T query path ends the proposal;
this is not a terminal proof or an action authorization. The independently
executed terminal verifier remains a separate responsibility.

With <=3 facts per route, at most 85 policies including abstain are compared
and at most 30 distinct prefix/next-factor predictions are needed. Both orders
are chosen upfront. The exact model objective is P(all-T on a route) minus
lambda_cost * expected charged units. Canonical ties keep abstain, then the
first route/order in lexicographic order, then no fallback before fallback.
Binary64 arithmetic is used throughout.
"""

from itertools import permutations
from math import isfinite
from numbers import Integral, Real

ABSTAIN = (None, (), None, ())


def _checked(case, budget, lam):
    if isinstance(budget, bool) or not isinstance(budget, Integral) or budget < 0:
        raise ValueError("budget must be a nonnegative integer")
    if isinstance(lam, bool) or not isinstance(lam, Real):
        raise ValueError("lambda_cost must be a finite nonnegative real number")
    try:
        lam = float(lam)
    except (OverflowError, ValueError) as exc:
        raise ValueError("lambda_cost must be a finite nonnegative real number") from exc
    if not isfinite(lam) or lam < 0:
        raise ValueError("lambda_cost must be a finite nonnegative real number")
    try:
        routes = case["routes"]
        if len(routes) != 2:
            raise ValueError("expected exactly two routes")
        costs = tuple(tuple(f["cost"] for f in r["facts"]) for r in routes)
    except (KeyError, TypeError) as exc:
        raise ValueError("invalid routes/facts schema") from exc
    for route in costs:
        if len(route) not in (2, 3):
            raise ValueError("each route must have two or three facts")
        for c in route:
            if isinstance(c, bool) or not isinstance(c, Integral) or c not in (1, 2):
                raise ValueError("fact cost must be integer 1 or 2")
    return tuple(tuple(map(int, r)) for r in costs), int(budget), lam


def plan(case, budget, predict, lambda_cost=0.05):
    """Return (first_route, first_order, fallback_route, fallback_order).

    Orders are tuples of local fact indices. A missing route is None with an
    empty order. A non-None fallback is attempted only when the first route
    stops at F/U and the complete fallback fits the remaining charged budget.
    Invalid reachable probabilities raise ValueError (never clip or guess).
    Empirical target and trained predictors can use this same optimizer.
    """
    costs, budget, lam = _checked(case, budget, lambda_cost)
    totals = tuple(sum(r) for r in costs)
    if not callable(predict):
        raise ValueError("predict must be callable")
    # Any nonempty policy costs at least one read unit, and succeeds with at
    # most unit probability. A penalty >=1 cannot improve on abstention.
    if lam >= 1.0 or budget < min(totals):
        return ABSTAIN

    cache = {}

    def probability(r, f, prior):
        k = (r, f, prior)
        if k not in cache:
            p = predict(r, f, prior)
            if isinstance(p, bool) or not isinstance(p, Real):
                raise ValueError(f"invalid conditional T probability for {k}: {p!r}")
            try:
                p = float(p)
            except (OverflowError, ValueError) as exc:
                raise ValueError(f"invalid conditional T probability for {k}") from exc
            if not isfinite(p) or not 0 <= p <= 1:
                raise ValueError(f"invalid conditional T probability for {k}: {p!r}")
            cache[k] = p
        return cache[k]

    # Per order: all-T probability, expected charged read units, and the
    # (charged prefix units, probability) of stopping at each F/U prefix.
    def summarize(r, order):
        reach, expected, spent = 1.0, 0.0, 0
        stops = []
        for i, f in enumerate(order):
            if reach == 0.0:  # no model query for a zero-mass conditional branch
                break
            p = probability(r, f, order[:i])
            c = costs[r][f]
            spent += c
            expected += reach * c
            stops.append((spent, reach * (1.0 - p)))
            reach *= p
        return reach, expected, stops

    summaries = [
        [(o, summarize(r, o)) for o in permutations(range(len(costs[r])))]
        if totals[r] <= budget else []
        for r in range(2)
    ]
    best_score = 0.0
    best = ABSTAIN
    for r in range(2):
        other = 1 - r
        for order, (success, expected, stops) in summaries[r]:
            score = success - lam * expected
            if score > best_score:
                best_score, best = score, (r, order, None, ())
            if not summaries[other]:
                continue
            eligible_mass = 0.0
            for spent, mass in stops:
                if spent + totals[other] <= budget:
                    eligible_mass += mass
            if eligible_mass == 0.0:
                continue
            for fallback, (fb_success, fb_cost, _) in summaries[other]:
                score = (success + eligible_mass * fb_success) - lam * (
                    expected + eligible_mass * fb_cost
                )
                if score > best_score:
                    best_score, best = score, (r, order, other, fallback)
    return best
