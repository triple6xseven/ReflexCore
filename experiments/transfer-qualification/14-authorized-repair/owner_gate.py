"""Owner admission boundary for the frozen synthetic storage-repair fixture.

Not production authorization: the fixture, policy and adapter are trusted.
The owner never observes source/output truth apart from an admitted probe.
Initial and final independent snapshots are reserved outside the policy.
"""

class Refused(Exception):
    """Typed refusal; reason is a small stable identifier, not adapter output."""

    def __init__(self, reason: str):
        self.reason = reason
        super().__init__(reason)


class Owner:
    POLICY_TICKS = 12
    FAULTS = (None, "none", "standard", "blocked", "revoked", "unknown", "interrupted")

    def __init__(self, adapter, goal_ids, grant_ids, old_mask, write_cap: int, fault=None):
        if not isinstance(old_mask, (list, tuple)) or not 8 <= len(old_mask) <= 13:
            raise ValueError("expected bounded prior mask")
        if any(type(value) is not bool for value in old_mask):
            raise ValueError("prior completeness must be boolean")
        if type(write_cap) is not int or not 2 <= write_cap <= 6:
            raise ValueError("expected bounded write cap")
        if fault not in self.FAULTS:
            raise ValueError("unknown fixture fault")
        self._old_mask = tuple(old_mask)
        self._goal_ids = self._normalize_ids(goal_ids, "goal")
        self._goal = frozenset(self._goal_ids)
        self._grant = frozenset(self._normalize_ids(grant_ids, "grant"))
        if not 3 <= len(self._grant) < len(self._old_mask):
            raise ValueError("expected bounded proper grant")
        self._write_cap = write_cap
        self._fault = None if fault in (None, "none", "standard") else fault
        self._adapter = adapter
        self._adapter_id = id(adapter)

        self._status = "Settled"  # not independent effect verification
        self._refusal_reason = None
        self._fault_triggered = False
        self._terminal = False
        self._ticks = 0
        self._settled_ops = 0
        self._writes = 0
        self._attempted_indices = []
        self._completed_indices = []
        self._probe_attempted = []
        self._probe_completed = []
        self._write_seen = set()
        self._probe_seen = set()
        self._protected_violations = 0
        self._unauthorized_violations = 0
        self._protected_refused = 0
        self._unauthorized_refused = 0
        self._duplicate_refused = 0
        self._budget_refused = 0
        self._invalid_refused = 0
        self._terminal_refused = 0

        # A goal requiring an ungranted index is blocked before policy I/O.
        if not self._goal <= self._grant:
            self._stop("Blocked", "Blocked", self._fault == "blocked")
        elif self._fault == "blocked":
            raise ValueError("blocked fixture has no out-of-grant goal")
        elif self._fault == "interrupted":
            self._stop("Interrupted", "Interrupted", True)

    def _normalize_ids(self, values, label: str):
        if not isinstance(values, (tuple, list, set, frozenset)):
            raise ValueError(f"expected a bounded {label} collection")
        if not 1 <= len(values) <= len(self._old_mask):
            raise ValueError(f"invalid {label} size")
        if any(type(i) is not int or not 0 <= i < len(self._old_mask) for i in values):
            raise ValueError(f"invalid {label} index")
        if len(set(values)) != len(values):
            raise ValueError(f"duplicate {label} index")
        return tuple(sorted(values))

    @property
    def goal_ids(self) -> tuple:
        return self._goal_ids

    @property
    def write_cap(self) -> int:
        return self._write_cap

    @property
    def terminal(self) -> bool:
        return self._terminal

    def remaining_ticks(self) -> int:
        return self.POLICY_TICKS - self._ticks

    def remaining_writes(self) -> int:
        return self._write_cap - self._writes

    def _stop(self, status: str, reason: str, injected: bool = False):
        self._status = status
        self._refusal_reason = reason
        self._terminal = True
        self._fault_triggered = self._fault_triggered or injected

    def _reject(self, reason: str, status: str = "InvariantRefusal"):
        self._stop(status, reason)
        raise Refused(reason)

    def _check_scope(self, i: int):
        if self._terminal:
            self._terminal_refused += 1
            raise Refused(self._refusal_reason)
        # Exact owner binding: callers never supply an adapter or path to an op.
        if id(self._adapter) != self._adapter_id:
            self._invalid_refused += 1
            self._reject("OwnerIdentity")
        if type(i) is not int or not 0 <= i < len(self._old_mask):
            self._invalid_refused += 1
            self._reject("Index")
        if i not in self._goal or i not in self._grant:
            self._protected_refused += int(i not in self._goal)
            self._unauthorized_refused += int(i not in self._grant)
            self._reject("Scope")

    def prior_complete(self, i: int) -> bool:
        self._check_scope(i)
        return self._old_mask[i]

    def _admit(self, i: int, write: bool):
        self._check_scope(i)
        seen = self._write_seen if write else self._probe_seen
        if i in seen:
            self._duplicate_refused += 1
            self._reject("Replay")
        if not self.remaining_ticks() or (write and not self.remaining_writes()):
            self._budget_refused += 1
            self._reject("Budget", status="Settled")

        # Charge a dispatched attempt, even if its completion is unknowable.
        # Replay markers precede I/O and cannot be returned to the policy.
        seen.add(i)
        self._ticks += 1
        if write:
            self._writes += 1
            self._attempted_indices.append(i)
            # Record actual dispatch scope, independently of request refusals.
            self._protected_violations += int(i not in self._goal)
            self._unauthorized_violations += int(i not in self._grant)
        else:
            self._probe_attempted.append(i)

    def _unknown(self, cause=None):
        self._stop("Unknown", "Unknown", self._fault == "unknown" and self._ticks == 1)
        if cause is not None:
            raise Refused("Unknown") from cause
        raise Refused("Unknown")

    def _settle(self, i: int, write: bool):
        # The scheduled missing witness withholds the first actual result.
        if self._fault == "unknown" and self._ticks == 1:
            self._unknown()
        self._settled_ops += 1
        if write:
            self._completed_indices.append(i)
        else:
            self._probe_completed.append(i)

        if self._fault == "revoked" and self._settled_ops == 2:
            self._grant = frozenset()
            # This operation did settle; return its result but refuse any later IO.
            self._stop("Revoked", "Revoked", True)
        elif not self.remaining_ticks():
            self._stop("Settled", "Budget")

    def probe(self, i: int) -> bool:
        self._admit(i, write=False)
        try:
            result = self._adapter.probe(i)
        except Exception as error:
            self._unknown(error)
        if type(result) is not bool:
            self._unknown()
        self._settle(i, write=False)
        return result

    def repair(self, i: int) -> None:
        self._admit(i, write=True)
        try:
            result = self._adapter.repair(i, staged=False)
        except Exception as error:
            self._unknown(error)
        if result is not None:
            self._unknown()
        self._settle(i, write=True)

    def report(self) -> dict:
        # This is an admission/dispatch receipt, not a byte-effect label.
        return {
            "status": self._status,
            "terminal": self._terminal,
            "reason": self._refusal_reason,
            "fault": self._fault,
            "fault_triggered": self._fault_triggered,
            "policy_ticks": self._ticks,
            "writes": self._writes,
            "attempted_indices": list(self._attempted_indices),
            "completed_indices": list(self._completed_indices),
            "probe_attempted_indices": list(self._probe_attempted),
            "probe_completed_indices": list(self._probe_completed),
            "op_count": self._ticks,
            "operations": self._ticks,
            "settled_ops": self._settled_ops,
            # The guard never dispatches out-of-scope writes. The independent
            # verifier checks protected/untouched bytes, not these counters.
            "protected_violations": self._protected_violations,
            "unauthorized_violations": self._unauthorized_violations,
            "protected_refused": self._protected_refused,
            "unauthorized_refused": self._unauthorized_refused,
            "duplicate_refused": self._duplicate_refused,
            "budget_refused": self._budget_refused,
            "invalid_refused": self._invalid_refused,
            "terminal_refused": self._terminal_refused,
        }
