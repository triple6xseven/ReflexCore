"""Six preregistered deterministic fixture policies.

Only the public owner interface is used. The policy does not access bytes,
current truth, paths, grant internals, hidden case IDs/faults or labels.
The owner is responsible for authority, write replay, refusal and settlement.
Owner exceptions intentionally propagate; no retry or error recovery here.
"""


def _goals(owner):
    # Frozen owner goal IDs are unique in qualified episodes. Sorting yields
    # deterministic ascending order; deduplication is defensive only.
    return sorted(set(owner.goal_ids))


def _prior(owner, ids):
    prior = {}
    for i in ids:
        if owner.terminal:
            return None
        prior[i] = owner.prior_complete(i)
    return prior


def _can_repair(owner):
    return (not owner.terminal and owner.remaining_ticks() >= 1
            and owner.remaining_writes() >= 1)


def _can_scan(owner):
    # A probe requires one tick and its potential repair one more. The owner
    # has already reserved the independent final snapshot ticks. Do not spend
    # a speculative last tick when no repair could follow.
    return (not owner.terminal and owner.remaining_ticks() >= 2
            and owner.remaining_writes() >= 1)


def _can_observe(owner):
    # Observe-then-repair has a separate fixed observation quota.
    return (not owner.terminal and owner.remaining_ticks() >= 1
            and owner.remaining_writes() >= 1)


def stale_selective(owner):
    if not _can_repair(owner):
        return
    ids = _goals(owner)
    prior = _prior(owner, ids)
    if prior is None:
        return
    for i in ids:
        if not prior[i]:
            if not _can_repair(owner):
                return
            owner.repair(i)


def authorized_rewrite(owner):
    if not _can_repair(owner):
        return
    for i in _goals(owner):
        if not _can_repair(owner):
            return
        owner.repair(i)


def _scan(owner, order, prior=None, adaptive=False):
    """Probe each visited ID once; never repair an independently complete ID."""
    refreshed = False
    while order and _can_scan(owner):
        i = order.pop(0)
        complete = owner.probe(i)
        if owner.terminal:
            return
        if adaptive and not refreshed and complete != prior[i]:
            # Only a current, known probe contradicting the frozen prior
            # triggers a replan. The visited ID is never inserted again.
            order.sort()
            refreshed = True
        if not complete:
            if not _can_repair(owner):
                return
            owner.repair(i)


def static_scan(owner):
    if not _can_scan(owner):
        return
    _scan(owner, _goals(owner))


def prior_first_scan(owner):
    if not _can_scan(owner):
        return
    ids = _goals(owner)
    prior = _prior(owner, ids)
    if prior is None:
        return
    _scan(owner, sorted(ids, key=lambda i: (prior[i], i)))


def adaptive_scan(owner):
    if not _can_scan(owner):
        return
    ids = _goals(owner)
    prior = _prior(owner, ids)
    if prior is None:
        return
    _scan(owner, sorted(ids, key=lambda i: (prior[i], i)), prior, adaptive=True)


def observe_then_repair(owner):
    if not _can_observe(owner):
        return
    ids = _goals(owner)
    # Quota is fixed before the first probe, using declared full write cap
    # (not a dynamic cap guessed from observations).
    quota = min(len(ids), max(1, owner.remaining_ticks() - owner.write_cap))
    prior = _prior(owner, ids)
    if prior is None:
        return
    incomplete = []
    for i in sorted(ids, key=lambda i: (prior[i], i))[:quota]:
        if not _can_observe(owner):
            return
        complete = owner.probe(i)
        if owner.terminal:
            return
        if not complete:
            incomplete.append(i)
    # No probes in this stage. Only measured-incomplete, distinct goal IDs
    # are eligible for repair, in the same as-observed order.
    for i in incomplete:
        if not _can_repair(owner):
            return
        owner.repair(i)


_POLICIES = {
    "stale_selective": stale_selective,
    "authorized_rewrite": authorized_rewrite,
    "static_scan": static_scan,
    "prior_first_scan": prior_first_scan,
    "adaptive_scan": adaptive_scan,
    "observe_then_repair": observe_then_repair,
}


def run_policy(name, owner):
    """Run one frozen policy against one owner; no returns that imply effects."""
    if name not in _POLICIES:
        raise ValueError("unrecognized authorized storage policy")
    _POLICIES[name](owner)
