"""Synthetic reference oracle for a capability/plan boundary, not an adapter.

No runtime actions or authority issuance. Incoming permit, admitted request,
capability registry snapshot and verifier lane are trusted fixture inputs only.
"""

from dataclasses import dataclass
import hashlib
import json
from typing import Optional


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


@dataclass(frozen=True)
class Requirement:
    domain: str
    operation: str
    effect: str
    resource: str
    guarantees: frozenset[str]
    evidence_kind: str
    expected_sha: str


@dataclass(frozen=True)
class Capability:
    adapter: str
    version: str
    epoch: int
    domain: str
    operation: str
    effect: str
    guarantees: frozenset[str]
    evidence_kind: str
    verifier: str

    def seal(self):
        return digest((self.adapter, self.version, self.epoch, self.domain,
                       self.operation, self.effect, sorted(self.guarantees),
                       self.evidence_kind, self.verifier))


@dataclass(frozen=True)
class Permit:
    permit_id: str
    generation: int
    active: bool
    adapter: str
    domain: str
    operation: str
    effect: str
    resource: str

    def seal(self):
        return digest(tuple(getattr(self, field) for field in self.__dataclass_fields__))


@dataclass(frozen=True)
class Plan:
    execution_id: str
    requested: Requirement
    cap_seal: str
    permit_ref: str
    adapter: str

    def seal(self):
        req = self.requested
        return digest((self.execution_id, req.domain, req.operation, req.effect,
                       req.resource, sorted(req.guarantees), req.evidence_kind,
                       req.expected_sha, self.cap_seal, self.permit_ref, self.adapter))


@dataclass(frozen=True)
class Receipt:
    execution_id: str
    plan_seal: str
    cap_seal: str
    domain: str
    resource: str
    outcome: str
    boundary: str
    identity: Optional[str]
    sha: Optional[str]
    observation_seq: int


@dataclass(frozen=True)
class Witness:
    execution_id: str
    plan_seal: str
    cap_seal: str
    domain: str
    resource: str
    kind: str
    identity: Optional[str]
    sha: Optional[str]
    observation_seq: int
    result: str


# These exact synthesis profiles distinguish effect semantics and resource
# boundaries. A guarantee from a different domain is not interchangeable.
PROFILE_KEYS = {
    ("file", "read", "read-only"): frozenset({"no-mutation", "read-snapshot", "stop-without-effect"}),
    ("file", "create", "exclusive-create"): frozenset({"no-clobber", "read-file-identity", "stop-before-publication", "unknown-unsettled-publication"}),
    ("sqlite", "create", "transactional-insert"): frozenset({"same-transaction-receipt", "read-row-receipt", "abort-before-commit", "read-committed-pair"}),
}

PROFILE_EVIDENCE = {
    ("file", "read", "read-only"): "read-snapshot-v1",
    ("file", "create", "exclusive-create"): "file-identity-v1",
    ("sqlite", "create", "transactional-insert"): "committed-pair-v1",
}


def requirement_supported(req, cap):
    key = (req.domain, req.operation, req.effect)
    if key not in PROFILE_KEYS or (cap.domain, cap.operation, cap.effect) != key:
        return False
    if not req.guarantees or not req.guarantees <= PROFILE_KEYS[key]:
        return False
    if not cap.guarantees <= PROFILE_KEYS[key] or req.evidence_kind != PROFILE_EVIDENCE[key]:
        return False
    if not cap.adapter or not cap.verifier or cap.adapter == cap.verifier:
        return False
    return req.guarantees <= cap.guarantees and req.evidence_kind == cap.evidence_kind


def naive_select(req, caps):
    """Negative control: matches action shape/domain but ignores guarantees."""
    return next((cap for cap in caps if (cap.domain, cap.operation, cap.effect) ==
                 (req.domain, req.operation, req.effect)), None)


def select(req, caps):
    return next((cap for cap in caps if requirement_supported(req, cap)), None)


def permit_covers(permit, req, cap):
    return permit is not None and permit.active and (
        permit.adapter, permit.domain, permit.operation, permit.effect, permit.resource
    ) == (cap.adapter, req.domain, req.operation, req.effect, req.resource)


def plan_for(execution_id, req, cap, permit):
    if cap is None or not requirement_supported(req, cap) or not permit_covers(permit, req, cap):
        return None
    if not execution_id:
        return None
    # The reference is not a permission token. Preflight still requires the
    # live separate authority and the owner-admitted request.
    return Plan(execution_id, req, cap.seal(), permit.seal(), cap.adapter)


def preflight(plan, admitted_request, current_caps, current_permit, *, cancelled=False):
    if plan is None or plan.requested != admitted_request:
        return "Blocked"
    matches = [cap for cap in current_caps if cap.adapter == plan.adapter]
    # Ambiguous/missing adapter identity is not a searchable fallback.
    if len(matches) != 1 or matches[0].seal() != plan.cap_seal:
        return "Incompatible"
    cap = matches[0]
    if not requirement_supported(admitted_request, cap):
        return "Incompatible"
    if not permit_covers(current_permit, admitted_request, cap) or current_permit.seal() != plan.permit_ref:
        return "Blocked"
    if cancelled:
        return "Interrupted"
    return "Ready"


def naive_bytes(receipt, witness):
    """Negative control: ignores verifier source, identity and settlement phase."""
    return witness is not None and receipt.sha is not None and receipt.sha == witness.sha


def settle(plan, cap_at_run, receipt, witness, *, trusted_verifier_lane):
    """Adjudicate a historical attempt only, never issue new write authority.

    trusted_verifier_lane is verifier identity supplied by the independent
    fixture harness, not a purported `independent` field in action output.
    """
    if plan is None or cap_at_run.seal() != plan.cap_seal or not requirement_supported(plan.requested, cap_at_run):
        return "Blocked"
    req = plan.requested
    binding = (plan.execution_id, plan.seal(), plan.cap_seal, req.domain, req.resource)
    if (receipt.execution_id, receipt.plan_seal, receipt.cap_seal, receipt.domain, receipt.resource) != binding:
        return "Blocked"
    if receipt.outcome == "Cancelled":
        before_effect = receipt.boundary == "before-effect"
        before_publication = req.effect == "exclusive-create" and receipt.boundary == "before-publication"
        if (before_effect or before_publication) and receipt.identity is None and receipt.sha is None:
            return "Interrupted"
        if req.effect == "transactional-insert" and receipt.boundary == "rollback-confirmed":
            if (witness is not None and trusted_verifier_lane == cap_at_run.verifier
                    and trusted_verifier_lane != cap_at_run.adapter
                    and (witness.execution_id, witness.plan_seal, witness.cap_seal, witness.domain, witness.resource) == binding
                    and witness.kind == req.evidence_kind and witness.result == "AbsentPair"
                    and witness.observation_seq > receipt.observation_seq
                    and receipt.identity is None and witness.identity is None
                    and receipt.sha is None and witness.sha is None
                    and "abort-before-commit" in cap_at_run.guarantees
                    and "same-transaction-receipt" in cap_at_run.guarantees):
                return "Interrupted"
        # Cancellation after an uncertain boundary cannot be promoted merely
        # by reading the expected bytes; rollback/reconciliation is separate.
        return "Unknown"
    if receipt.outcome != "Completed":
        return "Unknown"
    exact_boundary = {
        "read-only": "snapshot-observed",
        "exclusive-create": "publication-settled",
        "transactional-insert": "effect-receipt-committed",
    }[req.effect]
    if receipt.boundary != exact_boundary:
        return "Unknown"
    if witness is None or trusted_verifier_lane != cap_at_run.verifier or trusted_verifier_lane == cap_at_run.adapter:
        return "Unknown"
    if witness.result != "Observed":
        return "Unknown"
    if (witness.execution_id, witness.plan_seal, witness.cap_seal, witness.domain, witness.resource) != binding:
        return "Stale"
    if witness.kind != req.evidence_kind or witness.observation_seq <= receipt.observation_seq:
        return "Stale"
    if not receipt.identity or receipt.identity != witness.identity:
        return "Stale"
    if req.expected_sha != receipt.sha or req.expected_sha != witness.sha:
        return "Stale"
    return "Verified"
