"""Pure, bounded evidence qualification for storage-repair-v3.

Only the executor supplies actual attempted repair footprint and counters.
Readback availability is not a successful effect until this function
independently binds before/after bytes to the immutable source and footprint.
No I/O, mutation, permissions, training split or policy decision here.
"""
from typing import Literal, TypedDict


TICK_LIMIT = 16
WRITE_LIMIT = 48
PAYLOAD_BYTES = 64
MAX_RECORDS = 16

Status = Literal["Verified", "Unknown", "Interrupted"]


class Metrics(TypedDict):
    progress: float
    time: float
    resource: float
    stopped: float


class Counts(TypedDict):
    initially_incomplete: int
    remaining_incomplete: int
    repaired: int


class Witness(TypedDict):
    status: Status
    reason: str
    metrics: Metrics | None
    counts: Counts | None


def _discard(status: Status, reason: str) -> Witness:
    # Unknown and interrupted effects have no training label, including no
    # inferred no-progress, stopped or normalized cost values.
    return {"status": status, "reason": reason, "metrics": None, "counts": None}


def _snapshot(values: list[bytes], count: int) -> bool:
    # In this frozen fixture, every record is exactly 64 bytes. Missing
    # records or unreadable bytes cannot represent a known incomplete record.
    return (
        isinstance(values, list)
        and len(values) == count
        and all(type(value) is bytes and len(value) == PAYLOAD_BYTES for value in values)
    )


def verify_effect(
    expected: list[bytes],
    before: list[bytes],
    after: list[bytes],
    source_after: list[bytes],
    selected: set[int],
    ticks: int,
    writes: int,
    evidence_status: str,
) -> dict:
    """Return a verified witnessed result or a discard; never infer an effect.

    The caller has already established the owned fixture and independently
    checked its initial immutable source against expected. source_after is
    an independent post-operation readback, not a copy of expected. selected
    is the attempted repair footprint from the trusted executor, not an
    inference from observed changes. ticks/writes are logical operation units,
    not physical elapsed time or I/O counts.
    """
    if evidence_status == "Unknown":
        return _discard("Unknown", "unavailable_readback")
    if evidence_status == "Interrupted":
        return _discard("Interrupted", "interrupted")
    if evidence_status != "Verified":
        return _discard("Unknown", "invalid_evidence_status")

    if not isinstance(expected, list) or not 1 <= len(expected) <= MAX_RECORDS:
        return _discard("Unknown", "invalid_expected_manifest")
    count = len(expected)
    if not _snapshot(expected, count):
        return _discard("Unknown", "invalid_expected_manifest")
    if not all(_snapshot(snapshot, count) for snapshot in (before, after, source_after)):
        return _discard("Unknown", "incomplete_or_malformed_readback")
    if source_after != expected:
        return _discard("Unknown", "source_changed")
    if not isinstance(selected, set) or any(
        type(index) is not int or not 0 <= index < count for index in selected
    ):
        return _discard("Unknown", "invalid_repair_footprint")
    if (
        type(ticks) is not int
        or type(writes) is not int
        or not 0 <= ticks <= TICK_LIMIT
        or not 0 <= writes <= WRITE_LIMIT
        # Every repair call consumes at least one logical tick, and each
        # attempted selected index requires a tick. Repeated/no-op calls may
        # make writes larger than the distinct footprint.
        or writes > ticks
        or len(selected) > ticks
        or (writes > 0 and not selected)
    ):
        return _discard("Unknown", "invalid_operation_counts")

    initially_incomplete = sum(actual != source for actual, source in zip(before, expected))
    if initially_incomplete == 0:
        return _discard("Unknown", "empty_repair_goal")

    changed = 0
    repaired = 0
    remaining_incomplete = 0
    for index, (source, old, new) in enumerate(zip(expected, before, after)):
        if new != old:
            changed += 1
            if index not in selected:
                return _discard("Unknown", "unselected_output_changed")
            if new != source:
                return _discard("Unknown", "selected_output_not_exact_source")
        if new != source:
            remaining_incomplete += 1
        elif old != source:
            repaired += 1

    # A trusted executor's completed repair calls must account for each
    # changed record. Snapshot deltas cannot create extra writes or resource
    # labels. The inverse is not required: a call may be a verified no-op.
    if changed > writes:
        return _discard("Unknown", "changed_outputs_exceed_completed_writes")

    # Every permitted change repairs a previously incomplete record; no
    # unobserved repair or deterioration is inferred.
    if initially_incomplete - remaining_incomplete != repaired:
        return _discard("Unknown", "inconsistent_progress")
    metrics: Metrics = {
        "progress": repaired / initially_incomplete,
        "time": ticks / TICK_LIMIT,
        "resource": writes / WRITE_LIMIT,
        "stopped": float(remaining_incomplete > 0),
    }
    counts: Counts = {
        "initially_incomplete": initially_incomplete,
        "remaining_incomplete": remaining_incomplete,
        "repaired": repaired,
    }
    return {
        "status": "Verified",
        "reason": "verified_progress" if repaired else "verified_no_progress",
        "metrics": metrics,
        "counts": counts,
    }
