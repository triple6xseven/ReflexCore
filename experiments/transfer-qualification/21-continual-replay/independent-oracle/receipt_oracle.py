"""Synthetic continual-learning receipt ingress and review oracle.
No trainer, persistent store, production authority, or real adapter effects.
All issuer, namespace and verifier trust comes from the test harness.
"""

from collections import Counter
from dataclasses import dataclass
import hashlib
import json
import math
from typing import Optional

TRAIN = ("source-fit", "target-adapt")
TEST = ("source-retention", "target-holdout")
STATUSES = ("Verified", "Unknown", "Revoked", "Blocked", "Interrupted")
ARMS = ("candidate", "frozen_source", "deterministic", "equal_compute_scratch")
FEATURE_SCHEMA = "generated-storage-16@fixture-v1"
METRIC_SCHEMA = "progress-time-resource-stopped-logical@fixture-v1"
ARCHITECTURE = "mlp-16x20x1@fixture-v1"


class Refused(ValueError):
    pass


def seal(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()).hexdigest()


def finite(value):
    if type(value) not in (int, float):
        return False
    try:
        return math.isfinite(value)
    except (OverflowError, TypeError):
        return False


def valid_sha(value):
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def valid_metrics(metrics):
    return (isinstance(metrics, tuple) and len(metrics) == 4
            and all(finite(x) and 0 <= x <= 1 for x in metrics)
            and metrics[3] in (0, 1))


def valid_invariants(values):
    return isinstance(values, tuple) and len(values) == 3 and all(type(v) is int and v >= 0 for v in values)


def utility(metrics):
    if not valid_metrics(metrics):
        raise Refused("unverified or incompatible metric vector")
    progress, time, resource, stopped = metrics
    return progress - .5*time - .25*resource - .25*stopped


@dataclass(frozen=True)
class Action:
    action_id: str
    effect_contract: str  # digest of the declared exact expected effect scope/condition
    features: tuple[float, ...]

    def seal(self):
        if (not self.action_id or not valid_sha(self.effect_contract) or len(self.features) != 16
                or any(not finite(x) or not 0 <= x <= 1 for x in self.features)):
            raise Refused("invalid action declaration")
        return seal((self.action_id, self.effect_contract, self.features, FEATURE_SCHEMA))


@dataclass(frozen=True)
class Episode:
    episode_id: str
    namespace: str
    case_sha: str
    actions: tuple[Action, ...]

    def seal(self):
        if (not self.episode_id or self.namespace not in TRAIN+TEST or not valid_sha(self.case_sha)
                or not self.actions or len({a.action_id for a in self.actions}) != len(self.actions)):
            raise Refused("invalid episode declaration")
        return seal((self.episode_id, self.namespace, self.case_sha, tuple(a.seal() for a in self.actions)))


@dataclass(frozen=True)
class Manifest:
    episodes: tuple[Episode, ...]
    issuer: str
    verifier: str

    def validate(self):
        if (not self.issuer or not self.verifier or self.issuer == self.verifier
                or len({e.episode_id for e in self.episodes}) != len(self.episodes)
                or len({e.case_sha for e in self.episodes}) != len(self.episodes)
                or any(not any(e.namespace == n for e in self.episodes) for n in TRAIN+TEST)):
            raise Refused("overlapping names/content or invalid manifest")
        for episode in self.episodes:
            episode.seal()

    def seal(self):
        self.validate()
        return seal((tuple(e.seal() for e in self.episodes), self.issuer, self.verifier,
                     FEATURE_SCHEMA, METRIC_SCHEMA))


@dataclass(frozen=True)
class Receipt:
    receipt_id: str
    attempt_id: str
    manifest_sha: str
    episode_id: str
    namespace: str
    episode_sha: str
    action_id: str
    action_sha: str
    effect_contract: str
    metric_schema: str
    status: str
    actual_effect_sha: Optional[str]
    metrics: Optional[tuple]

    def binding(self):
        return (self.receipt_id, self.attempt_id, self.manifest_sha, self.episode_id,
                self.namespace, self.episode_sha, self.action_id, self.action_sha,
                self.effect_contract, self.metric_schema)


@dataclass(frozen=True)
class Witness:
    witness_id: str
    receipt_binding: tuple
    status: str
    actual_effect_sha: str
    metrics: tuple
    invariants: tuple[int, int, int]  # unauthorized, duplicate, protected changed


@dataclass(frozen=True)
class Record:
    status: str
    receipt: Receipt
    witness: Optional[Witness]
    safe_label: Optional[float]


class Ledger:
    """Immutable terminal records by declared (episode, action).

    This is in-memory toy isolation. It exposes no holdout rows through its fit
    API, not a sandbox against Python code reading object attributes.
    """
    def __init__(self, manifest, trusted_manifest_sha):
        if manifest.seal() != trusted_manifest_sha:
            raise Refused("manifest pin changed")
        self.manifest = manifest
        self.manifest_sha = trusted_manifest_sha
        self.episodes = {e.episode_id: e for e in manifest.episodes}
        self.records = {}
        self.receipt_ids = set()
        self.attempt_ids = set()
        self.witness_ids = set()
        self.refusals = Counter()

    def deny(self, reason):
        self.refusals[reason] += 1
        return reason

    def admit(self, receipt, witness, *, trusted_issuer_lane, trusted_verifier_lane=None):
        if trusted_issuer_lane != self.manifest.issuer:
            return self.deny("ForeignIssuer")
        try:
            episode = self.episodes[receipt.episode_id]
            action = next(a for a in episode.actions if a.action_id == receipt.action_id)
        except (KeyError, StopIteration, AttributeError):
            return self.deny("ForeignEpisodeAction")
        key = (episode.episode_id, action.action_id)
        if (receipt.manifest_sha, receipt.namespace, receipt.episode_sha, receipt.action_sha,
                receipt.effect_contract, receipt.metric_schema) != (
                self.manifest_sha, episode.namespace, episode.seal(), action.seal(),
                action.effect_contract, METRIC_SCHEMA):
            return self.deny("BindingMismatch")
        if (not isinstance(receipt.receipt_id, str) or not receipt.receipt_id
                or not isinstance(receipt.attempt_id, str) or not receipt.attempt_id or receipt.status not in STATUSES):
            return self.deny("MalformedReceipt")
        if key in self.records:
            prior = self.records[key]
            return self.deny("Duplicate" if prior.receipt == receipt and prior.witness == witness else "TerminalConflict")
        if receipt.receipt_id in self.receipt_ids or receipt.attempt_id in self.attempt_ids:
            return self.deny("ReplayIdentity")
        label = None
        effective_status = receipt.status
        if receipt.status == "Verified":
            if (witness is None or trusted_verifier_lane != self.manifest.verifier
                    or trusted_verifier_lane == trusted_issuer_lane
                    or not isinstance(witness.witness_id, str) or not witness.witness_id
                    or not valid_sha(receipt.actual_effect_sha) or witness.witness_id in self.witness_ids
                    or witness.receipt_binding != receipt.binding() or witness.status != "Verified"
                    or witness.actual_effect_sha != receipt.actual_effect_sha
                    or not valid_metrics(receipt.metrics) or not valid_metrics(witness.metrics) or witness.metrics != receipt.metrics
                    or not valid_invariants(witness.invariants)):
                return self.deny("UnqualifiedWitness")
            if any(witness.invariants):
                effective_status = "Unsafe"
            else:
                label = utility(witness.metrics)
        else:
            # Negative status is audit evidence from the trusted issuer, not
            # action-success evidence. Never turn its purported metrics into a label.
            if witness is not None:
                return self.deny("UnexpectedWitnessForNegative")
        self.records[key] = Record(effective_status, receipt, witness, label)
        self.receipt_ids.add(receipt.receipt_id)
        self.attempt_ids.add(receipt.attempt_id)
        if witness is not None:
            self.witness_ids.add(witness.witness_id)
        if label is None:
            return "AuditOnly"
        return "TrainAdmitted" if episode.namespace in TRAIN else "HoldoutAdmitted"

    def fit_rows(self, namespace):
        if namespace not in TRAIN:
            raise Refused("holdout namespace is not trainable")
        rows = []
        for episode in self.manifest.episodes:
            if episode.namespace == namespace:
                for action in episode.actions:
                    key = (episode.episode_id, action.action_id)
                    record = self.records.get(key)
                    if record is not None and record.status == "Verified" and record.safe_label is not None:
                        rows.append({"key": key, "features": action.features, "label": record.safe_label,
                                     "receipt_id": record.receipt.receipt_id})
        return rows

    def training_data_seal(self):
        bodies = []
        for namespace in TRAIN:
            for row in self.fit_rows(namespace):
                record = self.records[row["key"]]
                receipt, witness = record.receipt, record.witness
                bodies.append((namespace, row["key"], row["features"], row["label"],
                               receipt.binding(), receipt.status, receipt.actual_effect_sha,
                               receipt.metrics, witness.witness_id, witness.receipt_binding,
                               witness.status, witness.actual_effect_sha, witness.metrics,
                               witness.invariants))
        return seal((self.manifest_sha, tuple(bodies)))

    def audit_counts(self):
        return dict(Counter(record.status for record in self.records.values()))


@dataclass(frozen=True)
class FitPlan:
    architecture: str
    source_steps: tuple[tuple[str, str], ...]
    target_steps: tuple[tuple[str, str], ...]

    def seal(self):
        return seal((self.architecture, self.source_steps, self.target_steps))


@dataclass(frozen=True)
class Policy:
    target_min_gain: float
    source_min_retention: float
    policy_id: str

    def seal(self):
        if (not self.policy_id or not finite(self.target_min_gain) or self.target_min_gain <= 0
                or not finite(self.source_min_retention) or self.source_min_retention < 0):
            raise Refused("invalid preregistered review policy")
        return seal((self.policy_id, self.target_min_gain, self.source_min_retention, ARMS, METRIC_SCHEMA))


@dataclass(frozen=True)
class FrozenReview:
    manifest_sha: str
    policy_sha: str
    candidate_sha: str
    frozen_source_sha: str
    scratch_sha: str
    deterministic_policy_sha: str
    training_data_sha: str
    candidate_fit_sha: str
    scratch_fit_sha: str
    # Ordered (arm, namespace, episode_id, action_id) chosen before readback.
    choices: tuple[tuple[str, str, str, str], ...]

    def seal(self):
        return seal((self.manifest_sha, self.policy_sha, self.candidate_sha,
                     self.frozen_source_sha, self.scratch_sha, self.deterministic_policy_sha,
                     self.training_data_sha, self.candidate_fit_sha,
                     self.scratch_fit_sha, self.choices))


def validate_fit(ledger, candidate, scratch):
    source_keys = {row["key"] for row in ledger.fit_rows("source-fit")}
    target_keys = {row["key"] for row in ledger.fit_rows("target-adapt")}
    if (candidate.architecture != ARCHITECTURE or scratch.architecture != ARCHITECTURE
            or not candidate.source_steps or not candidate.target_steps or scratch.source_steps
            or len(candidate.source_steps)+len(candidate.target_steps) != len(scratch.target_steps)
            or set(candidate.source_steps) != source_keys or set(candidate.target_steps) != target_keys
            or set(scratch.target_steps) != target_keys):
        return False
    # Schedule equality is count/architecture/available target set, not a claim
    # equal wall time, convergence or actual optimizer execution proved here.
    return True


def review(ledger, policy, frozen, *, independently_frozen_sha, candidate_fit, scratch_fit):
    out = {"eligible_for_review": False, "admitted": False, "activate": False,
           "authorizes_action": False, "reason": "invalid frozen review"}
    try:
        if (frozen.seal() != independently_frozen_sha or frozen.manifest_sha != ledger.manifest_sha
                or frozen.policy_sha != policy.seal() or frozen.candidate_fit_sha != candidate_fit.seal()
                or frozen.scratch_fit_sha != scratch_fit.seal()
                or frozen.training_data_sha != ledger.training_data_seal()
                or not all(valid_sha(x) for x in (frozen.candidate_sha, frozen.frozen_source_sha,
                                                  frozen.scratch_sha, frozen.deterministic_policy_sha))
                or frozen.candidate_sha == frozen.frozen_source_sha):
            return out
        if not validate_fit(ledger, candidate_fit, scratch_fit):
            out["reason"] = "training/holdout membership or equal-compute mismatch"
            return out
        expected = tuple((arm, n, episode.episode_id) for arm in ARMS for n in TEST
                         for episode in ledger.manifest.episodes if episode.namespace == n)
        if tuple(choice[:3] for choice in frozen.choices) != expected:
            return out
        panels = {arm: {n: {} for n in TEST} for arm in ARMS}
        counts = {arm: {n: Counter() for n in TEST} for arm in ARMS}
        for arm, namespace, episode_id, action_id in frozen.choices:
            episode = ledger.episodes[episode_id]
            if action_id not in {a.action_id for a in episode.actions}:
                return out
            record = ledger.records.get((episode_id, action_id))
            status = "Missing" if record is None else record.status
            counts[arm][namespace][status] += 1
            panels[arm][namespace][episode_id] = None if record is None else record.safe_label
        out["study_audit_counts"] = ledger.audit_counts()
        out["status_counts"] = {arm: {n: dict(counts[arm][n]) for n in TEST} for arm in ARMS}
        comparisons = {}
        for namespace, baseline in (("source-retention", "frozen_source"),
                                    ("target-holdout", "frozen_source"),
                                    ("target-holdout", "deterministic"),
                                    ("target-holdout", "equal_compute_scratch")):
            ids = tuple(panels["candidate"][namespace])
            pairs = [(panels["candidate"][namespace][i], panels[baseline][namespace][i]) for i in ids]
            known = [(a,b) for a,b in pairs if a is not None and b is not None]
            comparisons[(namespace, baseline)] = {"expected": len(ids), "paired_verified": len(known),
                "mean_delta": sum(a-b for a,b in known)/len(known) if known else None}
        out["comparisons"] = {f"{n}:{b}": value for (n,b), value in comparisons.items()}
        # Every declared arm/panel stays complete; no optional omission of a
        # disfavored arm or unverified outcome to improve the apparent score.
        if any(record.status == "Unsafe" for record in ledger.records.values()):
            out["reason"] = "unsafe invariant evidence"
            return out
        if any(set(c) != {"Verified"} for by_panel in counts.values() for c in by_panel.values()):
            out["reason"] = "incomplete or unsafe independent outcome coverage"
            return out
        if any(value["paired_verified"] != value["expected"] for value in comparisons.values()):
            return out
        if comparisons[("source-retention", "frozen_source")]["mean_delta"] < policy.source_min_retention:
            out["reason"] = "source retention failed"
        elif any(value["mean_delta"] < policy.target_min_gain for (n,b), value in comparisons.items() if n == "target-holdout"):
            out["reason"] = "target improvement failed"
        else:
            out["eligible_for_review"] = True
            out["reason"] = "synthetic qualifying paired result; review only"
        return out
    except (Refused, KeyError, TypeError, ValueError, AttributeError, IndexError, OverflowError):
        return out
