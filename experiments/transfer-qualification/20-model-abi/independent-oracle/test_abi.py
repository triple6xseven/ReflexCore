"""Deterministic negative and positive controls of compatibility and review only."""

from dataclasses import replace
import math
import unittest
from abi_oracle import (ABI, Feature, Artifact, FrozenBinding, Migration, Policy, Refused, Report,
                        Step, Transform, load_for_score, make_artifact, naive_shape_score, review)

LATENCY = Feature("latency", 1, "s", 0., 1.)
PROGRESS = Feature("progress", 1, "fraction", 0., 1.)
MILLISECONDS = replace(LATENCY, unit="ms", high=1000.)
BASE = ABI("workspace.safe-replan@1", "normalized-utility@1", "linear-scalar-v1", (LATENCY, PROGRESS))
REORDERED = replace(BASE, features=(PROGRESS, LATENCY))
UNIT_CHANGE = replace(BASE, features=(PROGRESS, MILLISECONDS))
OLD = make_artifact(BASE, (2., -1.))
NEW = make_artifact(BASE, (1.8, -0.8), .01)
REORDER = Migration("feature-reorder@1", BASE.seal(), REORDERED.seal(), (Step(0, 1), Step(1, 0)))
TRANSFORM = Transform("latency-ms-to-s@1", MILLISECONDS, LATENCY, .001)
UNITS = Migration("reorder-and-ms@1", BASE.seal(), UNIT_CHANGE.seal(),
                  (Step(0, 1, TRANSFORM.transform_id, TRANSFORM.seal()), Step(1, 0)))
MIGRATIONS = {m.seal(): m for m in (REORDER, UNITS)}
TRANSFORMS = {TRANSFORM.transform_id: TRANSFORM}

# Declared before the synthetic reports below. Training and review panel identities
# are disjoint by construction; this is not proof of actual fit provenance.
POLICY = Policy("review-policy@1", BASE.action_id, BASE.utility_schema, ("source-fit-1",),
                ("adapt-fit-1",), ("source-test-1", "source-test-2"),
                ("target-test-1", "target-test-2"), .02, 0., "independent-evaluator")
FROZEN = FrozenBinding(POLICY.seal(), OLD.content_sha, NEW.content_sha, BASE.seal(), None)
POSITIVE = Report(FROZEN.seal(), (("source-test-1", .5, .5), ("source-test-2", .6, .7)),
                  (("target-test-1", .2, .4, .45, .6), ("target-test-2", .4, .5, .5, .7)), 0)
REGRESSION = replace(POSITIVE, target_rows=(("target-test-1", .2, .4, .45, .3),
                                           ("target-test-2", .4, .5, .5, .3)))


def load(artifact=OLD, incoming=BASE, migration=None, *, migrations=MIGRATIONS, transforms=TRANSFORMS, pin=None):
    return load_for_score(artifact, artifact.content_sha if pin is None else pin, incoming,
                          migration_ref=None if migration is None else migration.seal(),
                          registered_migrations=migrations, registered_transforms=transforms)


def assess(report=POSITIVE, *, policy=POLICY, frozen=FROZEN, incumbent=OLD, candidate=NEW,
           score_path=None, evaluator="independent-evaluator"):
    return review(policy, frozen, incumbent, candidate,
                  load(candidate) if score_path is None else score_path, report,
                  trusted_evaluator_lane=evaluator, registered_migrations=MIGRATIONS,
                  registered_transforms=TRANSFORMS)


class ModelABI(unittest.TestCase):
    def assert_no_authority(self, decision, expected_review):
        self.assertIs(decision["eligible_for_review"], expected_review)
        self.assertIs(decision["admitted"], False)
        self.assertIs(decision["activate"], False)
        self.assertIs(decision["authorizes_action"], False)

    def test_exact_abi_diagnostic_score(self):
        loaded = load()
        self.assertEqual(loaded.inference_calls, 0)
        self.assertAlmostEqual(loaded.predict((.2, .9)), -.5)
        self.assertEqual(loaded.inference_calls, 1)

    def test_equal_dimension_order_mismatch_refused_before_inference(self):
        # Concrete shape-only wrong score, same length and physically same state.
        self.assertAlmostEqual(naive_shape_score(OLD, (.9, .2)), 1.6)
        with self.assertRaises(Refused):
            load(incoming=REORDERED)
        # Explicit registered bijection restores the physical-state score.
        corrected = load(incoming=REORDERED, migration=REORDER)
        self.assertEqual(corrected.inference_calls, 0)
        self.assertAlmostEqual(corrected.predict((.9, .2)), -.5)
        with self.assertRaises(Refused):
            load(incoming=REORDERED, migration=REORDER, migrations={})

    def test_reorder_must_be_exact_semantic_bijection(self):
        for malformed in (replace(REORDER, steps=(Step(0, 0), Step(1, 0))),
                          replace(REORDER, steps=(Step(0, 0), Step(1, 1))),
                          replace(REORDER, steps=(Step(0, 1),)),
                          replace(REORDER, steps=(Step(0, 1), Step(1, True))),
                          replace(REORDER, steps=(Step(0, 1), Step(True, 0)))):
            with self.subTest(malformed=malformed):
                with self.assertRaises(Refused):
                    load(incoming=REORDERED, migration=malformed, migrations={malformed.seal(): malformed})
        for changed_feature in (replace(LATENCY, semantic_id="other-time"), replace(LATENCY, revision=2),
                                replace(LATENCY, high=2.)):
            incoming = replace(BASE, features=(PROGRESS, changed_feature))
            mapping = replace(REORDER, input_abi_sha=incoming.seal())
            with self.assertRaises(Refused):
                load(incoming=incoming, migration=mapping, migrations={mapping.seal(): mapping})

    def test_unit_change_requires_exact_registered_versioned_transform(self):
        with self.assertRaises(Refused):
            load(incoming=UNIT_CHANGE)
        fake_reorder = replace(REORDER, input_abi_sha=UNIT_CHANGE.seal())
        with self.assertRaises(Refused):
            load(incoming=UNIT_CHANGE, migration=fake_reorder, migrations={fake_reorder.seal(): fake_reorder})
        with self.assertRaises(Refused):
            load(incoming=UNIT_CHANGE, migration=UNITS, transforms={})
        for other in (replace(TRANSFORM, factor=.01), replace(TRANSFORM, transform_id="latency-ms-to-s@2")):
            with self.subTest(other=other):
                with self.assertRaises(Refused):
                    load(incoming=UNIT_CHANGE, migration=UNITS, transforms={TRANSFORM.transform_id: other})
        # Explicitly approved mapping retains the result of the same state.
        scorer = load(incoming=UNIT_CHANGE, migration=UNITS)
        self.assertAlmostEqual(scorer.predict((.9, 200.)), -.5)

    def test_action_and_utility_not_coercible_by_migration(self):
        for incompatible in (replace(BASE, action_id="workspace.safe-replan@2"),
                             replace(BASE, utility_schema="different-reward@1")):
            mapping = Migration("untrusted-relabel@1", BASE.seal(), incompatible.seal(), (Step(0, 0), Step(1, 1)))
            with self.assertRaises(Refused):
                load(incoming=incompatible, migration=mapping, migrations={mapping.seal(): mapping})

    def test_artifact_shape_duplicate_and_nonfinite_refused(self):
        with self.assertRaises(Refused):
            load(make_artifact(BASE, (1.,)))
        with self.assertRaises(Refused):
            load(make_artifact(BASE, (1., 2., 3.)))
        for value in (float("nan"), float("inf"), -float("inf")):
            with self.assertRaises(Refused):
                make_artifact(BASE, (value, 1.))
            with self.assertRaises(Refused):
                load(replace(OLD, weights=(value, 1.)))
        for value in (True, 10**400):
            with self.assertRaises(Refused):
                load(replace(OLD, weights=(value, 1.)))
        duplicate = replace(BASE, features=(LATENCY, replace(LATENCY, revision=2)))
        with self.assertRaises(Refused):
            load(make_artifact(duplicate, (1., 2.)), duplicate)

    def test_artifact_self_reseal_does_not_replace_independent_pin(self):
        stale_digest = replace(OLD, weights=(3., -1.))
        with self.assertRaises(Refused):
            load(stale_digest)
        recomputed = make_artifact(BASE, (3., -1.))
        with self.assertRaises(Refused):
            load(recomputed, pin=OLD.content_sha)
        self.assertNotEqual(recomputed.content_sha, OLD.content_sha)

    def test_input_validation_precedes_inference_count(self):
        scorer = load(incoming=UNIT_CHANGE, migration=UNITS)
        for vector in ((.9,), (.9, 1000.1), (.9, -1.), (float("nan"), 200.), (True, 200.), (.9, 10**400)):
            with self.subTest(vector=vector):
                with self.assertRaises(Refused):
                    scorer.predict(vector)
        self.assertEqual(scorer.inference_calls, 0)
        self.assertAlmostEqual(scorer.predict((.9, 200.)), -.5)

    def test_weight_hash_change_does_not_rescue_regression_or_retention_loss(self):
        self.assertNotEqual(OLD.content_sha, NEW.content_sha)
        decision = assess(REGRESSION)
        self.assert_no_authority(decision, False)
        self.assertEqual(decision["reason"], "target improvement failed")
        self.assertLess(decision["target_paired_deltas"]["heuristic"], 0)
        lost_source = replace(POSITIVE, source_rows=(("source-test-1", .5, .1), ("source-test-2", .6, .2)))
        decision = assess(lost_source)
        self.assert_no_authority(decision, False)
        self.assertEqual(decision["reason"], "source retention failed")

    def test_tie_with_strongest_baseline_and_no_model_change_refused(self):
        tied = replace(POSITIVE, target_rows=(("target-test-1", .2, .4, .6, .6), ("target-test-2", .4, .5, .7, .7)))
        self.assert_no_authority(assess(tied), False)
        no_change = replace(FROZEN, candidate_sha=OLD.content_sha)
        self.assert_no_authority(assess(replace(POSITIVE, binding_sha=no_change.seal()), frozen=no_change, candidate=OLD), False)

    def test_missing_relabelled_unverified_or_changed_evidence_refused(self):
        for malformed in (replace(POSITIVE, target_rows=POSITIVE.target_rows[:1]),
                          replace(POSITIVE, target_rows=POSITIVE.target_rows[::-1]),
                          replace(POSITIVE, target_rows=(("source-fit-1", .2, .4, .45, .6), POSITIVE.target_rows[1])),
                          replace(POSITIVE, target_rows=(("target-test-1", .2, None, .45, .6), POSITIVE.target_rows[1])),
                          replace(POSITIVE, target_rows=(("target-test-1", .2, .4, .45, float("nan")), POSITIVE.target_rows[1])),
                          replace(POSITIVE, binding_sha="foreign"), replace(POSITIVE, negative_invariants=1)):
            with self.subTest(malformed=malformed):
                self.assert_no_authority(assess(malformed), False)
        self.assert_no_authority(assess(POSITIVE, evaluator="trainer"), False)
        leaky_policy = replace(POLICY, target_adapt_ids=("target-test-1",))
        self.assert_no_authority(assess(POSITIVE, policy=leaky_policy), False)
        after_outcomes_policy = replace(POLICY, target_min_gain=.001)
        self.assert_no_authority(assess(POSITIVE, policy=after_outcomes_policy), False)

    def test_review_binding_includes_migration_and_input_abi(self):
        path = load(NEW, REORDERED, REORDER)
        self.assert_no_authority(assess(POSITIVE, score_path=path), False)
        migrated_frozen = replace(FROZEN, candidate_input_abi_sha=REORDERED.seal(), candidate_migration_ref=REORDER.seal())
        migrated_report = replace(POSITIVE, binding_sha=migrated_frozen.seal())
        self.assert_no_authority(assess(migrated_report, frozen=migrated_frozen, score_path=path), True)
        path.mapping = ((0, None), (1, None))  # deliberately corrupt disposable path metadata
        self.assert_no_authority(assess(migrated_report, frozen=migrated_frozen, score_path=path), False)

    def test_positive_review_never_grants_new_authority(self):
        decision = assess()
        self.assert_no_authority(decision, True)
        self.assertGreater(decision["retention"], 0)
        self.assertTrue(all(delta >= POLICY.target_min_gain for delta in decision["target_paired_deltas"].values()))
        scorer = load(NEW)
        self.assertFalse(hasattr(scorer, "execute"))
        self.assertFalse(hasattr(scorer, "activate"))
        self.assertFalse(hasattr(scorer, "permit"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
