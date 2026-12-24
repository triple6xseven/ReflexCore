"""Independent, deterministic negative controls over synthetic capability semantics."""

from dataclasses import replace
import hashlib
import unittest
from qualify import (Capability, Permit, Receipt, Requirement, Witness,
                     PROFILE_KEYS, naive_select, naive_bytes, select,
                     plan_for, preflight, settle)

SHA = hashlib.sha256(b"a generated fixture result").hexdigest()
OTHER_SHA = hashlib.sha256(b"a different generated result").hexdigest()


def fixture(domain, operation, effect, resource, adapter, evidence):
    g = PROFILE_KEYS[(domain, operation, effect)]
    req = Requirement(domain, operation, effect, resource, g, evidence, SHA)
    cap = Capability(adapter, "v1", 1, domain, operation, effect, g, evidence, adapter + "-readback")
    permit = Permit("grant-1", 1, True, adapter, domain, operation, effect, resource)
    plan = plan_for("run-1", req, cap, permit)
    boundary = {"read-only": "snapshot-observed", "exclusive-create": "publication-settled",
                "transactional-insert": "effect-receipt-committed"}[effect]
    receipt = Receipt(plan.execution_id, plan.seal(), cap.seal(), domain, resource,
                      "Completed", boundary, "generated-identity-1", SHA, 10)
    witness = Witness(plan.execution_id, plan.seal(), cap.seal(), domain, resource,
                      evidence, "generated-identity-1", SHA, 11, "Observed")
    return req, cap, permit, plan, receipt, witness


READ = fixture("file", "read", "read-only", "workspace/note", "reader", "read-snapshot-v1")
FILE = fixture("file", "create", "exclusive-create", "workspace/new", "file-create", "file-identity-v1")
DB = fixture("sqlite", "create", "transactional-insert", "db/table/key", "db-txn", "committed-pair-v1")


def assess(case, *, receipt=None, witness=..., lane=None, plan=None):
    req, cap, permit, original, original_receipt, original_witness = case
    return settle(plan or original, cap, receipt or original_receipt,
                  original_witness if witness is ... else witness,
                  trusted_verifier_lane=cap.verifier if lane is None else lane)


class CapabilityQualification(unittest.TestCase):
    def test_exact_three_profiles_selected_and_independently_verified(self):
        caps = [case[1] for case in (READ, FILE, DB)]
        for case in (READ, FILE, DB):
            req, cap, permit, plan, receipt, witness = case
            self.assertEqual(select(req, caps), cap)
            self.assertEqual(preflight(plan, req, caps, permit), "Ready")
            self.assertEqual(assess(case), "Verified")

    def test_shape_only_baseline_wrongly_selects_weaker_same_domain(self):
        req, cap, _, _, _, _ = DB
        weak = replace(cap, adapter="db-unbound", guarantees=frozenset({"abort-before-commit"}),
                       evidence_kind="bytes-only", verifier="bytes-reader")
        self.assertEqual(naive_select(req, [weak, cap]), weak)
        self.assertIsNone(select(req, [weak]))
        self.assertEqual(select(req, [weak, cap]), cap)
        # Even with a separate permit for the weaker adapter, qualification is refused.
        permit = replace(DB[2], adapter=weak.adapter)
        self.assertIsNone(plan_for("run-weak", req, weak, permit))

    def test_guarantee_dimensions_independent_even_with_matching_evidence_kind(self):
        req, cap, _, _, _, _ = DB
        for guarantee in req.guarantees:
            with self.subTest(missing=guarantee):
                truncated = replace(cap, guarantees=cap.guarantees - {guarantee})
                self.assertIsNone(select(req, [truncated]))
        wrong_evidence = replace(cap, evidence_kind="status-echo")
        self.assertIsNone(select(req, [wrong_evidence]))
        self.assertIsNone(select(replace(req, evidence_kind="status-echo"), [wrong_evidence]))
        self.assertIsNone(select(req, [replace(cap, verifier=cap.adapter)]))
        self.assertIsNone(select(req, [replace(cap, verifier="")]))

    def test_domain_and_effect_are_not_scalar_guarantees(self):
        self.assertIsNone(select(DB[0], [FILE[1]]))
        self.assertIsNone(select(FILE[0], [DB[1]]))
        self.assertIsNone(select(FILE[0], [READ[1]]))
        self.assertIsNone(select(READ[0], [FILE[1]]))
        # A file skill cannot silently request a same-database receipt guarantee.
        inconsistent = replace(FILE[0], guarantees=FILE[0].guarantees | {"same-transaction-receipt"})
        self.assertIsNone(select(inconsistent, [replace(FILE[1], guarantees=inconsistent.guarantees)]))

    def test_typed_plan_without_fresh_authority_is_inert(self):
        req, cap, permit, plan, _, _ = FILE
        self.assertEqual(preflight(plan, req, [cap], None), "Blocked")
        self.assertEqual(preflight(plan, req, [cap], replace(permit, active=False)), "Blocked")
        self.assertEqual(preflight(plan, req, [cap], replace(permit, generation=2)), "Blocked")
        self.assertEqual(preflight(plan, req, [cap], replace(permit, adapter="different")), "Blocked")
        self.assertEqual(preflight(plan, req, [cap], replace(permit, resource="workspace/other")), "Blocked")
        self.assertIsNone(plan_for("run-2", req, cap, READ[2]))

    def test_plan_cannot_expand_or_rebind_owner_admitted_request(self):
        req, cap, permit, plan, _, _ = FILE
        expanded = replace(req, resource="workspace/other")
        forged = replace(plan, requested=expanded)
        self.assertEqual(preflight(forged, req, [cap], permit), "Blocked")
        # Even if the caller relabels the independent admitted request argument,
        # the unchanged independent resource-bound permit still does not cover it.
        self.assertEqual(preflight(forged, expanded, [cap], permit), "Blocked")
        forged_effect = replace(plan, requested=DB[0])
        self.assertEqual(preflight(forged_effect, req, [cap], permit), "Blocked")

    def test_stale_capability_version_epoch_and_semantics_refused(self):
        req, cap, permit, plan, _, _ = DB
        for current in (
            replace(cap, version="v2"), replace(cap, epoch=2),
            replace(cap, guarantees=cap.guarantees - {"abort-before-commit"}),
            replace(cap, verifier="different-reader"), replace(cap, evidence_kind="different-proof"),
            replace(cap, adapter="different-adapter"),
        ):
            with self.subTest(current=current):
                self.assertEqual(preflight(plan, req, [current], permit), "Incompatible")
        self.assertEqual(preflight(plan, req, [], permit), "Incompatible")
        self.assertEqual(preflight(plan, req, [cap, replace(cap, epoch=2)], permit), "Incompatible")

    def test_preflight_cancellation_interrupts_before_effect(self):
        for req, cap, permit, plan, _, _ in (READ, FILE, DB):
            self.assertEqual(preflight(plan, req, [cap], permit, cancelled=True), "Interrupted")

    def test_file_cancellation_before_publication_differs_after_publication(self):
        _, _, _, _, receipt, witness = FILE
        before = replace(receipt, outcome="Cancelled", boundary="before-publication", identity=None, sha=None)
        self.assertEqual(assess(FILE, receipt=before, witness=None), "Interrupted")
        after = replace(receipt, outcome="Cancelled", boundary="publication-unsettled")
        self.assertTrue(naive_bytes(after, witness))
        self.assertEqual(assess(FILE, receipt=after), "Unknown")

    def test_sqlite_rollback_cancellation_needs_independent_absent_pair(self):
        _, _, _, _, receipt, witness = DB
        rolled_back = replace(receipt, outcome="Cancelled", boundary="rollback-confirmed", identity=None, sha=None)
        absent = replace(witness, result="AbsentPair", identity=None, sha=None)
        self.assertEqual(assess(DB, receipt=rolled_back, witness=absent), "Interrupted")
        self.assertEqual(assess(DB, receipt=rolled_back, witness=None), "Unknown")
        self.assertEqual(assess(DB, receipt=rolled_back, witness=absent, lane="db-txn"), "Unknown")
        self.assertEqual(assess(DB, receipt=rolled_back, witness=replace(absent, execution_id="other")), "Unknown")
        self.assertEqual(assess(DB, receipt=rolled_back, witness=replace(absent, observation_seq=10)), "Unknown")
        self.assertEqual(assess(DB, receipt=replace(rolled_back, boundary="before-publication"), witness=absent), "Unknown")

    def test_unsettled_or_unknown_receipt_cannot_be_promoted_by_matching_bytes(self):
        for case in (FILE, DB):
            receipt, witness = case[4:]
            for ambiguous in (replace(receipt, outcome="Unknown"), replace(receipt, boundary="staged-only")):
                self.assertTrue(naive_bytes(ambiguous, witness))
                self.assertEqual(assess(case, receipt=ambiguous), "Unknown")

    def test_missing_or_untrusted_readback_never_verifies(self):
        req, cap, _, _, receipt, witness = FILE
        self.assertEqual(assess(FILE, witness=None), "Unknown")
        self.assertEqual(assess(FILE, lane=cap.adapter), "Unknown")
        self.assertEqual(assess(FILE, lane="foreign-verifier"), "Unknown")
        self.assertEqual(assess(FILE, witness=replace(witness, result="Unavailable")), "Unknown")

    def test_equal_hash_replacement_fools_baseline_but_not_independent_oracle(self):
        receipt, witness = FILE[4:]
        replaced = replace(witness, identity="generated-identity-2")
        self.assertTrue(naive_bytes(receipt, replaced))
        self.assertEqual(assess(FILE, witness=replaced), "Stale")

    def test_foreign_stale_or_replayed_evidence_refused(self):
        receipt, witness = DB[4:]
        for changed in (
            replace(witness, execution_id="run-0"),
            replace(witness, plan_seal="old-plan"),
            replace(witness, cap_seal="old-capability"),
            replace(witness, domain="file"),
            replace(witness, resource="db/table/other-key"),
            replace(witness, kind="old-schema"),
            replace(witness, observation_seq=10),
            replace(witness, observation_seq=9),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(naive_bytes(receipt, changed))
                self.assertEqual(assess(DB, witness=changed), "Stale")

    def test_matching_but_wrong_payload_and_modified_plan_refused(self):
        req, cap, _, plan, receipt, witness = FILE
        wrong_receipt = replace(receipt, sha=OTHER_SHA)
        wrong_witness = replace(witness, sha=OTHER_SHA)
        self.assertTrue(naive_bytes(wrong_receipt, wrong_witness))
        self.assertEqual(assess(FILE, receipt=wrong_receipt, witness=wrong_witness), "Stale")
        changed_plan = replace(plan, requested=replace(req, guarantees=req.guarantees - {"no-clobber"}))
        self.assertEqual(assess(FILE, plan=changed_plan), "Blocked")
        self.assertEqual(assess(FILE, receipt=replace(receipt, execution_id="other")), "Blocked")
        self.assertEqual(assess(FILE, receipt=replace(receipt, plan_seal="different")), "Blocked")


if __name__ == "__main__":
    unittest.main(verbosity=2)
