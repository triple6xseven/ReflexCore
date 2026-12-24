import hashlib
import unittest
from effect_verifier import verify_effect


def payload(index, kind="source"):
    return hashlib.sha256(f"{kind}:{index}".encode()).digest() * 2


class EffectVerifier(unittest.TestCase):
    def setUp(self):
        self.expected = [payload(i) for i in range(6)]
        self.before = self.expected.copy()
        for i in (0, 2, 4):
            self.before[i] = payload(i, "wrong")

    def verify(self, after=None, *, source_after=None, selected=None, ticks=1, writes=1,
               evidence_status="Verified", before=None, expected=None):
        return verify_effect(
            self.expected if expected is None else expected,
            self.before if before is None else before,
            self.before.copy() if after is None else after,
            self.expected.copy() if source_after is None else source_after,
            {0} if selected is None else selected,
            ticks, writes, evidence_status,
        )

    def assert_discard(self, witness, status="Unknown", reason=None):
        self.assertEqual(witness["status"], status)
        self.assertIsNone(witness["metrics"])
        self.assertIsNone(witness["counts"])
        if reason is not None:
            self.assertEqual(witness["reason"], reason)

    def test_partial_exact_repair(self):
        after = self.before.copy()
        after[0] = self.expected[0]
        result = self.verify(after, ticks=3, writes=1)
        self.assertEqual(result["status"], "Verified")
        self.assertEqual(result["counts"], {
            "initially_incomplete": 3, "remaining_incomplete": 2, "repaired": 1})
        self.assertEqual(result["metrics"], {
            "progress": 1 / 3, "time": 3 / 16, "resource": 1 / 48, "stopped": 1.0})

    def test_complete_repair_is_not_stopped(self):
        result = self.verify(self.expected.copy(), selected={0, 2, 4}, ticks=16, writes=3)
        self.assertEqual(result["status"], "Verified")
        self.assertEqual(result["metrics"], {
            "progress": 1.0, "time": 1.0, "resource": 3 / 48, "stopped": 0.0})

    def test_unchanged_selected_wrong_is_known_no_progress(self):
        result = self.verify()
        self.assertEqual(result["status"], "Verified")
        self.assertEqual(result["reason"], "verified_no_progress")
        self.assertEqual(result["metrics"], {
            "progress": 0.0, "time": 1 / 16, "resource": 1 / 48, "stopped": 1.0})

    def test_no_attempts_can_be_known_no_progress(self):
        result = self.verify(selected=set(), ticks=0, writes=0)
        self.assertEqual(result["status"], "Verified")
        self.assertEqual(result["metrics"], {
            "progress": 0.0, "time": 0.0, "resource": 0.0, "stopped": 1.0})

    def test_rewriting_correct_output_may_be_a_verified_no_op(self):
        result = self.verify(selected={1}, ticks=1, writes=1)
        self.assertEqual(result["reason"], "verified_no_progress")
        self.assertEqual(result["metrics"]["resource"], 1 / 48)

    def test_unknown_and_interrupted_do_not_get_labels_even_when_bytes_match(self):
        for status in ("Unknown", "Interrupted"):
            self.assert_discard(
                self.verify(self.expected.copy(), selected={0, 2, 4}, ticks=4, writes=3,
                            evidence_status=status),
                status)
        self.assert_discard(self.verify(evidence_status="unknown"),
                            reason="invalid_evidence_status")

    def test_unselected_change_including_helpful_repair_is_unknown(self):
        for index, data in ((2, self.expected[2]), (1, payload(1, "corruption"))):
            after = self.before.copy()
            after[index] = data
            self.assert_discard(self.verify(after), reason="unselected_output_changed")

    def test_changed_selected_must_equal_exact_source(self):
        after = self.before.copy()
        after[0] = payload(0, "different_wrong")
        self.assert_discard(self.verify(after), reason="selected_output_not_exact_source")
        after = self.before.copy()
        after[1] = payload(1, "corruption")
        self.assert_discard(self.verify(after, selected={1}),
                            reason="selected_output_not_exact_source")

    def test_source_is_immutable(self):
        foreign = self.expected.copy()
        foreign[0] = payload(0, "source_corruption")
        self.assert_discard(self.verify(source_after=foreign), reason="source_changed")

    def test_incomplete_or_malformed_readback_is_unknown(self):
        for after in (self.before[:-1], self.before + [payload(6)],
                      [None] + self.before[1:],
                      [b""] + self.before[1:],
                      [bytearray(self.before[0])] + self.before[1:]):
            self.assert_discard(self.verify(after), reason="incomplete_or_malformed_readback")

    def test_missing_source_and_before_are_unknown(self):
        self.assert_discard(self.verify(source_after=self.expected[:-1]),
                            reason="incomplete_or_malformed_readback")
        self.assert_discard(self.verify(before=self.before[:-1]),
                            reason="incomplete_or_malformed_readback")

    def test_empty_goal_is_not_a_valid_label(self):
        self.assert_discard(self.verify(before=self.expected.copy()),
                            reason="empty_repair_goal")

    def test_invalid_selected_footprint(self):
        for selected in ({-1}, {6}, {True}, {"0"}, [0]):
            self.assert_discard(self.verify(selected=selected), reason="invalid_repair_footprint")

    def test_invalid_or_inconsistent_counters(self):
        for ticks, writes in ((-1, 0), (17, 1), (1, 49), (1, 2),
                              (True, 1), (1, False), (1.0, 1)):
            self.assert_discard(self.verify(ticks=ticks, writes=writes),
                                reason="invalid_operation_counts")
        self.assert_discard(self.verify(selected=set(), ticks=1, writes=1),
                            reason="invalid_operation_counts")
        self.assert_discard(self.verify(selected={0, 2}, ticks=1, writes=1),
                            reason="invalid_operation_counts")
        after = self.before.copy()
        after[0] = self.expected[0]
        self.assert_discard(self.verify(after, ticks=1, writes=0),
                            reason="changed_outputs_exceed_completed_writes")

    def test_exhaustive_six_record_masks_and_permitted_repairs(self):
        # 3^6-1 cases: each record either began correct, began wrong and
        # stayed wrong, or began wrong and was repaired. Independent count.
        import itertools
        verified = 0
        for states in itertools.product(range(3), repeat=6):
            wrong = {i for i, state in enumerate(states) if state != 0}
            if not wrong:
                continue
            repaired = {i for i, state in enumerate(states) if state == 2}
            before = [payload(i, "wrong") if i in wrong else self.expected[i]
                      for i in range(6)]
            after = [self.expected[i] if i in repaired else before[i] for i in range(6)]
            result = self.verify(after, before=before, selected=repaired,
                                 ticks=len(repaired), writes=len(repaired))
            self.assertEqual(result["status"], "Verified")
            self.assertEqual(result["metrics"]["progress"], len(repaired)/len(wrong))
            self.assertEqual(result["metrics"]["stopped"], float(repaired != wrong))
            verified += 1
        self.assertEqual(verified, 728)

    def test_qualification_is_pure_and_deterministic(self):
        before = self.before.copy()
        after = before.copy()
        after[0] = self.expected[0]
        selected = {0}
        source_after = self.expected.copy()
        inputs = (self.expected, before, after, source_after, selected, 1, 1, "Verified")
        frozen = (self.expected.copy(), before.copy(), after.copy(), source_after.copy(), selected.copy())
        result = verify_effect(*inputs)
        self.assertEqual(result, verify_effect(*inputs))
        self.assertEqual(inputs[:5], frozen)


if __name__ == "__main__":
    unittest.main()
