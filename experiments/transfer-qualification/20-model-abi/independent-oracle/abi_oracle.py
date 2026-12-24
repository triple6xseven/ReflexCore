"""Synthetic model ABI and review oracle, not the ReflexCore runtime or a trainer.

Trusted artifact pins, migration registry, frozen panel declaration and evaluator
lane are separate fixture inputs. No authority or deployment is implemented.
"""

from dataclasses import dataclass
import hashlib
import json
import math
from typing import Optional


class Refused(ValueError):
    pass


def canonical_sha(value):
    try:
        raw = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()
    except (ValueError, TypeError, OverflowError) as error:
        raise Refused("noncanonical artifact") from error
    return hashlib.sha256(raw).hexdigest()


def finite_number(value):
    # Reject bool and huge integers which cannot enter the declared numeric ABI.
    if type(value) not in (int, float):
        return False
    try:
        return math.isfinite(value)
    except (OverflowError, TypeError):
        return False


@dataclass(frozen=True)
class Feature:
    semantic_id: str
    revision: int
    unit: str
    low: float
    high: float

    def body(self):
        return (self.semantic_id, self.revision, self.unit, self.low, self.high)


@dataclass(frozen=True)
class ABI:
    action_id: str
    utility_schema: str
    model_format: str
    features: tuple[Feature, ...]

    def validate(self):
        if not self.action_id or not self.utility_schema or self.model_format != "linear-scalar-v1":
            raise Refused("unsupported model/action/utility ABI")
        if not self.features or len(self.features) > 64:
            raise Refused("invalid feature dimension")
        seen = set()
        for f in self.features:
            if (not f.semantic_id or type(f.revision) is not int or f.revision < 1 or not f.unit
                    or f.semantic_id in seen or not finite_number(f.low) or not finite_number(f.high)
                    or f.low > f.high):
                raise Refused("invalid/duplicate feature descriptor")
            seen.add(f.semantic_id)

    def body(self):
        return (self.action_id, self.utility_schema, self.model_format,
                tuple(f.body() for f in self.features))

    def seal(self):
        self.validate()
        return canonical_sha(self.body())


@dataclass(frozen=True)
class Artifact:
    abi: ABI
    weights: tuple[float, ...]
    bias: float
    content_sha: str

    def body(self):
        return ("artifact-envelope-v1", self.abi.body(), self.weights, self.bias)

    def verify(self, independently_pinned_sha):
        self.abi.validate()
        if (len(self.weights) != len(self.abi.features) or not finite_number(self.bias)
                or any(not finite_number(w) for w in self.weights)):
            raise Refused("invalid weight shape or number")
        computed = canonical_sha(self.body())
        if self.content_sha != computed or independently_pinned_sha != computed:
            raise Refused("artifact content pin mismatch")


def make_artifact(abi, weights, bias=0.0):
    draft = Artifact(abi, tuple(weights), bias, "")
    return Artifact(abi, tuple(weights), bias, canonical_sha(draft.body()))


@dataclass(frozen=True)
class Transform:
    transform_id: str  # includes registered version, e.g. ms-to-s@1
    incoming: Feature
    model_feature: Feature
    factor: float

    def validate(self):
        if (not self.transform_id or "@" not in self.transform_id
                or self.incoming.semantic_id != self.model_feature.semantic_id
                or self.incoming.revision != self.model_feature.revision
                or self.incoming.unit == self.model_feature.unit
                or not finite_number(self.factor) or self.factor <= 0
                or self.incoming.low * self.factor != self.model_feature.low
                or self.incoming.high * self.factor != self.model_feature.high):
            raise Refused("invalid registered unit transform")

    def seal(self):
        self.validate()
        return canonical_sha((self.transform_id, self.incoming.body(), self.model_feature.body(), self.factor))


@dataclass(frozen=True)
class Step:
    model_index: int
    input_index: int
    transform_id: Optional[str] = None
    transform_sha: Optional[str] = None


@dataclass(frozen=True)
class Migration:
    migration_id: str
    model_abi_sha: str
    input_abi_sha: str
    steps: tuple[Step, ...]

    def seal(self):
        return canonical_sha((self.migration_id, self.model_abi_sha, self.input_abi_sha,
                              tuple((s.model_index, s.input_index, s.transform_id, s.transform_sha)
                                    for s in self.steps)))


def mapping_for(model_abi, input_abi, migration_ref, registered_migrations, registered_transforms):
    model_abi.validate()
    input_abi.validate()
    if model_abi == input_abi:
        if migration_ref is not None:
            raise Refused("unnecessary migration changes the binding")
        return tuple((i, None) for i in range(len(model_abi.features)))
    if (model_abi.action_id, model_abi.utility_schema, model_abi.model_format) != (
            input_abi.action_id, input_abi.utility_schema, input_abi.model_format):
        raise Refused("semantic action or utility mismatch")
    migration = registered_migrations.get(migration_ref)
    if migration is None or migration.seal() != migration_ref or "@" not in migration.migration_id:
        raise Refused("feature ABI mismatch; exact registered migration required")
    if (migration.model_abi_sha, migration.input_abi_sha) != (model_abi.seal(), input_abi.seal()):
        raise Refused("migration bound to other ABI")
    size = len(model_abi.features)
    if len(input_abi.features) != size or len(migration.steps) != size:
        raise Refused("migration dimension mismatch")
    seen = set()
    mapping = []
    for i, step in enumerate(migration.steps):
        if type(step.model_index) is not int or step.model_index != i or type(step.input_index) is not int or not 0 <= step.input_index < size or step.input_index in seen:
            raise Refused("migration not an exact ordered bijection")
        seen.add(step.input_index)
        old, incoming = model_abi.features[i], input_abi.features[step.input_index]
        if (old.semantic_id, old.revision) != (incoming.semantic_id, incoming.revision):
            raise Refused("migration changes feature meaning")
        if old == incoming:
            if step.transform_id is not None or step.transform_sha is not None:
                raise Refused("unnecessary transformation")
            mapping.append((step.input_index, None))
            continue
        transform = registered_transforms.get(step.transform_id)
        if (transform is None or transform.transform_id != step.transform_id
                or transform.seal() != step.transform_sha
                or transform.incoming != incoming or transform.model_feature != old):
            raise Refused("unit/range mismatch without exact registered transform")
        mapping.append((step.input_index, transform.factor))
    return tuple(mapping)


class ScoreOnly:
    """Diagnostic score path only; no action output, permit, or activation."""
    def __init__(self, artifact, incoming_abi, mapping, migration_ref):
        self.artifact = artifact
        self.incoming_abi = incoming_abi
        self.mapping = mapping
        self.migration_ref = migration_ref
        self.inference_calls = 0

    @staticmethod
    def valid_vector(vector, abi):
        if len(vector) != len(abi.features) or any(
            not finite_number(x) or not f.low <= x <= f.high for x, f in zip(vector, abi.features)
        ):
            raise Refused("invalid feature vector")

    def predict(self, incoming):
        self.valid_vector(incoming, self.incoming_abi)
        vector = tuple(incoming[index] if factor is None else incoming[index] * factor
                       for index, factor in self.mapping)
        self.valid_vector(vector, self.artifact.abi)
        score = sum(x * w for x, w in zip(vector, self.artifact.weights)) + self.artifact.bias
        if not finite_number(score):
            raise Refused("nonfinite model output")
        self.inference_calls += 1
        return score


def load_for_score(artifact, pinned_sha, incoming_abi, *, migration_ref=None,
                   registered_migrations=None, registered_transforms=None):
    artifact.verify(pinned_sha)
    mapping = mapping_for(artifact.abi, incoming_abi, migration_ref,
                          registered_migrations or {}, registered_transforms or {})
    return ScoreOnly(artifact, incoming_abi, mapping, migration_ref)


def naive_shape_score(artifact, vector):
    if len(vector) != len(artifact.weights):
        raise Refused("shape mismatch")
    return sum(x*w for x, w in zip(vector, artifact.weights)) + artifact.bias


@dataclass(frozen=True)
class Policy:
    policy_id: str
    action_id: str
    utility_schema: str
    source_fit_ids: tuple[str, ...]
    target_adapt_ids: tuple[str, ...]
    source_test_ids: tuple[str, ...]
    target_test_ids: tuple[str, ...]
    target_min_gain: float
    source_min_retention: float
    evaluator_id: str

    def seal(self):
        groups = [self.source_fit_ids, self.target_adapt_ids, self.source_test_ids, self.target_test_ids]
        flattened = sum((tuple(group) for group in groups), ())
        if (not self.policy_id or not self.action_id or not self.utility_schema or not self.evaluator_id
                or any(not group for group in groups) or len(set(flattened)) != len(flattened)
                or not finite_number(self.target_min_gain) or self.target_min_gain <= 0
                or not finite_number(self.source_min_retention) or self.source_min_retention < 0):
            raise Refused("unqualified predeclared policy or overlapping panel membership")
        return canonical_sha((self.policy_id, self.action_id, self.utility_schema, *groups,
                              self.target_min_gain, self.source_min_retention, self.evaluator_id))


@dataclass(frozen=True)
class FrozenBinding:
    policy_sha: str
    incumbent_sha: str
    candidate_sha: str
    candidate_input_abi_sha: str
    candidate_migration_ref: Optional[str]

    def seal(self):
        return canonical_sha((self.policy_sha, self.incumbent_sha, self.candidate_sha,
                              self.candidate_input_abi_sha, self.candidate_migration_ref))


@dataclass(frozen=True)
class Report:
    binding_sha: str
    # Source rows: id, incumbent score, candidate score. Target rows:
    # id, incumbent score, scratch score, heuristic score, candidate score.
    # These are independent normalized outcome utilities, NOT raw model outputs.
    source_rows: tuple[tuple, ...]
    target_rows: tuple[tuple, ...]
    negative_invariants: int


def review(policy, frozen, incumbent, candidate, candidate_score_path, report, *, trusted_evaluator_lane,
           registered_migrations=None, registered_transforms=None):
    decision = {"eligible_for_review": False, "admitted": False, "activate": False,
                "authorizes_action": False, "reason": "invalid or incomplete"}
    try:
        if (not isinstance(candidate_score_path, ScoreOnly) or frozen.policy_sha != policy.seal()
                or report.binding_sha != frozen.seal() or trusted_evaluator_lane != policy.evaluator_id):
            return decision
        incumbent.verify(frozen.incumbent_sha)
        candidate.verify(frozen.candidate_sha)
        if (candidate_score_path.artifact != candidate
                or candidate_score_path.incoming_abi.seal() != frozen.candidate_input_abi_sha
                or candidate_score_path.migration_ref != frozen.candidate_migration_ref):
            return decision
        if candidate_score_path.mapping != mapping_for(
                candidate.abi, candidate_score_path.incoming_abi, frozen.candidate_migration_ref,
                registered_migrations or {}, registered_transforms or {}):
            return decision
        if any((artifact.abi.action_id, artifact.abi.utility_schema) != (policy.action_id, policy.utility_schema)
               for artifact in (incumbent, candidate)):
            return decision
        if candidate.content_sha == incumbent.content_sha:
            decision["reason"] = "no changed model artifact"
            return decision
        if type(report.negative_invariants) is not int or report.negative_invariants != 0:
            decision["reason"] = "negative invariant evidence"
            return decision
        for rows, ids, width in ((report.source_rows, policy.source_test_ids, 3),
                                 (report.target_rows, policy.target_test_ids, 5)):
            if len(rows) != len(ids) or tuple(row[0] for row in rows) != ids:
                return decision
            for row in rows:
                if len(row) != width or any(not finite_number(x) or not -1 <= x <= 1 for x in row[1:]):
                    return decision
        retention = sum(row[2] - row[1] for row in report.source_rows) / len(report.source_rows)
        target = {name: sum(row[4] - row[i] for row in report.target_rows) / len(report.target_rows)
                  for name, i in (("incumbent", 1), ("scratch", 2), ("heuristic", 3))}
        decision["retention"] = retention
        decision["target_paired_deltas"] = target
        if retention < policy.source_min_retention:
            decision["reason"] = "source retention failed"
        elif any(delta < policy.target_min_gain for delta in target.values()):
            decision["reason"] = "target improvement failed"
        else:
            decision["eligible_for_review"] = True
            decision["reason"] = "synthetic qualifying comparison; review only"
        return decision
    except (Refused, AttributeError, IndexError, TypeError, OverflowError):
        return decision
