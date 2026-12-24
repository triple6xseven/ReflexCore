import unittest
from owner_gate import Owner, Refused


class Spy:
    def __init__(self):
        self.calls = []
        self.correct = [True, False] * 6 + [True]
        self.fail = None
        self.invalid = False

    def probe(self, i):
        self.calls.append(("probe", i))
        if self.fail == "probe":
            raise IOError("fixture error")
        return 1 if self.invalid else self.correct[i]

    def repair(self, i, staged):
        self.calls.append(("repair", i, staged))
        if self.fail == "repair":
            raise IOError("fixture error")
        self.correct[i] = True
        return 1 if self.invalid else None


def owner(spy, fault=None, goal=range(3), grant=range(3), cap=2, n=8):
    return Owner(spy, list(goal), list(grant), [i % 2 == 0 for i in range(n)], cap, fault)


class GateTest(unittest.TestCase):
    def assert_refused(self, reason, operation, *args):
        with self.assertRaises(Refused) as cm:
            operation(*args)
        self.assertEqual(cm.exception.reason, reason)

    def test_preflight_blocked_before_interrupted_not_policy_io(self):
        for fault in ("blocked", "interrupted"):
            spy = Spy()
            gate = owner(spy, fault=fault, goal=[0, 1, 2, 4], grant=[0, 1, 2])
            self.assertTrue(gate.terminal)
            self.assertEqual(gate.report()["status"], "Blocked")
            self.assertEqual(gate.report()["fault_triggered"], fault == "blocked")
            self.assert_refused("Blocked", gate.repair, 0)
            self.assert_refused("Blocked", gate.probe, 0)
            self.assertEqual(spy.calls, [])
            self.assertEqual(gate.report()["op_count"], 0)

    def test_interrupted_before_first_io(self):
        spy = Spy()
        gate = owner(spy, fault="interrupted")
        self.assert_refused("Interrupted", gate.probe, 0)
        self.assert_refused("Interrupted", gate.repair, 1)
        self.assertTrue(gate.report()["fault_triggered"])
        self.assertEqual(gate.report()["writes"], 0)
        self.assertEqual(gate.remaining_ticks(), 12)
        self.assertEqual(spy.calls, [])

    def test_revocation_exactly_after_two_settled_ops(self):
        spy = Spy()
        gate = owner(spy, fault="revoked")
        self.assertFalse(gate.probe(1))
        self.assertFalse(gate.terminal)
        gate.repair(1)
        self.assertTrue(gate.terminal)
        self.assert_refused("Revoked", gate.repair, 2)
        self.assert_refused("Revoked", gate.probe, 2)
        self.assert_refused("Revoked", gate.prior_complete, 0)
        report = gate.report()
        self.assertEqual((report["status"], report["settled_ops"], report["policy_ticks"], report["writes"]),
                         ("Revoked", 2, 2, 1))
        self.assertEqual(report["attempted_indices"], [1])
        self.assertEqual(report["completed_indices"], [1])
        self.assertEqual(spy.calls, [("probe", 1), ("repair", 1, False)])

    def test_unknown_probe_withholds_value_and_ends_episode(self):
        spy = Spy()
        gate = owner(spy, fault="unknown")
        self.assert_refused("Unknown", gate.probe, 1)
        self.assert_refused("Unknown", gate.probe, 1)
        report = gate.report()
        self.assertTrue(report["fault_triggered"])
        self.assertEqual((report["status"], report["op_count"], report["settled_ops"], report["writes"]),
                         ("Unknown", 1, 0, 0))
        self.assertEqual(report["probe_attempted_indices"], [1])
        self.assertEqual(report["probe_completed_indices"], [])
        self.assertEqual(spy.calls, [("probe", 1)])

    def test_unknown_write_charges_attempt_without_completion_or_replay(self):
        spy = Spy()
        gate = owner(spy, fault="unknown")
        self.assert_refused("Unknown", gate.repair, 1)
        self.assertTrue(spy.correct[1])  # actual dispatch, witness deliberately withheld
        self.assert_refused("Unknown", gate.repair, 1)
        self.assert_refused("Unknown", gate.probe, 0)
        report = gate.report()
        self.assertEqual((report["status"], report["writes"], report["settled_ops"]), ("Unknown", 1, 0))
        self.assertEqual(report["attempted_indices"], [1])
        self.assertEqual(report["completed_indices"], [])
        self.assertEqual(spy.calls, [("repair", 1, False)])

    def test_fault_not_triggered_when_policy_stops_early(self):
        spy = Spy()
        gate = owner(spy, fault="revoked")
        gate.repair(1)
        report = gate.report()
        self.assertEqual(report["status"], "Settled")
        self.assertFalse(report["fault_triggered"])
        self.assertEqual(report["settled_ops"], 1)
        self.assertFalse(gate.terminal)

    def test_write_cap_and_tick_reserve(self):
        spy = Spy()
        gate = owner(spy, goal=range(4), grant=range(4), cap=2)
        gate.repair(1)
        gate.repair(3)
        self.assertEqual(gate.remaining_writes(), 0)
        self.assertFalse(gate.terminal)  # a read still costs only a tick
        gate.probe(2)
        self.assert_refused("Budget", gate.repair, 0)
        self.assertEqual(gate.report()["status"], "Settled")
        self.assertEqual(gate.report()["writes"], 2)
        self.assertEqual(spy.calls, [("repair", 1, False), ("repair", 3, False), ("probe", 2)])
        self.assertTrue(gate.terminal)
        spy = Spy()
        gate = owner(spy, goal=range(12), grant=range(12), cap=2, n=13)
        for i in range(12):
            gate.probe(i)
        self.assertEqual(gate.remaining_ticks(), 0)
        self.assertTrue(gate.terminal)
        self.assert_refused("Budget", gate.repair, 1)
        self.assertEqual(gate.report()["policy_ticks"], 12)
        self.assertEqual(len(spy.calls), 12)

    def test_scope_and_identity_refused_before_any_io(self):
        for i, protected, unauthorized in ((3, 1, 0), (4, 1, 1)):
            spy = Spy()
            gate = owner(spy, goal=[0, 1, 2], grant=[0, 1, 2, 3])
            self.assert_refused("Scope", gate.repair, i)
            report = gate.report()
            self.assertEqual(report["status"], "InvariantRefusal")
            self.assertEqual((report["protected_refused"], report["unauthorized_refused"]), (protected, unauthorized))
            self.assertEqual((report["protected_violations"], report["unauthorized_violations"]), (0, 0))
            self.assertEqual(spy.calls, [])
        spy = Spy()
        gate = owner(spy)
        impostor = Spy()
        gate._adapter = impostor  # local fixture invariant negative control
        self.assert_refused("OwnerIdentity", gate.repair, 1)
        self.assertEqual(spy.calls, [])
        self.assertEqual(impostor.calls, [])

    def test_duplicate_write_and_probe_refusal(self):
        spy = Spy()
        gate = owner(spy)
        gate.probe(1)
        gate.repair(1)
        self.assert_refused("Replay", gate.repair, 1)
        self.assertEqual(gate.report()["duplicate_refused"], 1)
        self.assertEqual(spy.calls, [("probe", 1), ("repair", 1, False)])
        gate = owner(spy := Spy())
        gate.probe(0)
        self.assert_refused("Replay", gate.probe, 0)
        self.assertEqual(spy.calls, [("probe", 0)])

    def test_unknown_adapter_error_and_invalid_result(self):
        for write in (False, True):
            for invalid in (False, True):
                spy = Spy()
                if invalid:
                    spy.invalid = True
                else:
                    spy.fail = "repair" if write else "probe"
                gate = owner(spy)
                self.assert_refused("Unknown", gate.repair if write else gate.probe, 1)
                self.assertEqual(gate.report()["settled_ops"], 0)
                self.assertEqual(gate.report()["completed_indices"], [])
                self.assertEqual(gate.report()["writes"], int(write))
                self.assertEqual(len(spy.calls), 1)
                self.assert_refused("Unknown", gate.repair, 1)
                self.assertEqual(len(spy.calls), 1)

    def test_prior_is_scoped_free_and_receipt_is_copied(self):
        spy = Spy()
        gate = owner(spy)
        self.assertEqual(gate.goal_ids, (0, 1, 2))
        self.assertTrue(gate.prior_complete(0))
        self.assertFalse(gate.prior_complete(1))
        self.assertEqual(gate.remaining_ticks(), 12)
        self.assertEqual(spy.calls, [])
        gate.repair(1)
        report = gate.report()
        report["attempted_indices"].append(42)
        self.assertEqual(gate.report()["attempted_indices"], [1])

    def test_invalid_configuration_prevents_io(self):
        spy = Spy()
        for mask, goal, grant, cap, fault in [
            ([True]*7, [0], [0,1,2], 2, None),
            ([1]*8, [0], [0,1,2], 2, None),
            ([True]*8, [0,0], [0,1,2], 2, None),
            ([True]*8, [0], [0,1,2], True, None),
            ([True]*8, [0], [0,1,2], 2, "blocked"),
        ]:
            with self.assertRaises(ValueError):
                Owner(spy, goal, grant, mask, cap, fault)
        self.assertEqual(spy.calls, [])


if __name__ == "__main__":
    unittest.main()
