"""Independent fake-owner controls; never access actual adapters or data."""
import unittest
from policies import run_policy

NAMES = (
    "stale_selective",
    "authorized_rewrite",
    "static_scan",
    "prior_first_scan",
    "adaptive_scan",
    "observe_then_repair",
)


class Refused(Exception):
    pass


class FakeOwner:
    """Trusted state used only by the fake owner, not returned to policies."""

    def __init__(self, *, ids=(5, 1, 7, 3), prior=None, current=None, ticks=12,
                 cap=4, remaining=None, refuse_at=None, terminal_at=None,
                 start_terminal=False, no_effect=False):
        self.goal_ids = ids
        self.write_cap = cap
        self.terminal = start_terminal
        self._prior = {1: True, 3: False, 5: True, 7: False} if prior is None else prior.copy()
        self._current = {1: False, 3: True, 5: False, 7: False} if current is None else current.copy()
        self._ticks = ticks
        self._writes = cap if remaining is None else remaining
        self._refuse_at = refuse_at
        self._terminal_at = terminal_at
        self._no_effect = no_effect
        self._written = set()
        self.calls = []
        self.prior_queries = []

    def prior_complete(self, i):
        if self.terminal or i not in self.goal_ids:
            raise AssertionError("prior request outside active goal")
        self.prior_queries.append(i)
        return self._prior[i]

    def remaining_ticks(self):
        if self.terminal:
            raise AssertionError("unexpected budget lookup after terminal")
        return self._ticks

    def remaining_writes(self):
        if self.terminal:
            raise AssertionError("unexpected budget lookup after terminal")
        return self._writes

    def _accept(self, kind, i):
        if self.terminal or i not in self.goal_ids or self._ticks<1:
            raise AssertionError("disallowed operation reached owner")
        if kind=="R" and (self._writes<1 or i in self._written):
            raise AssertionError("disallowed or repeated write reached owner")
        self.calls.append((kind,i))
        if self._refuse_at==len(self.calls):
            self.terminal=True
            raise Refused("fixture owner refused")
        self._ticks-=1
        if kind=="R":
            self._writes-=1
            self._written.add(i)
        if self._terminal_at==len(self.calls):
            self.terminal=True

    def probe(self, i):
        self._accept("P",i)
        return self._current[i]

    def repair(self, i):
        self._accept("R",i)
        if not self._no_effect:
            self._current[i]=True

    # No public accessors of current truth beyond probe.


class PoliciesTest(unittest.TestCase):
    def test_exact_frozen_orders_and_only_measured_wrong_repairs(self):
        expected = {
            "stale_selective":[("R",3),("R",7)],
            "authorized_rewrite":[("R",1),("R",3),("R",5),("R",7)],
            "static_scan":[("P",1),("R",1),("P",3),("P",5),("R",5),("P",7),("R",7)],
            "prior_first_scan":[("P",3),("P",7),("R",7),("P",1),("R",1),("P",5),("R",5)],
            "adaptive_scan":[("P",3),("P",1),("R",1),("P",5),("R",5),("P",7),("R",7)],
            "observe_then_repair":[("P",3),("P",7),("P",1),("P",5),("R",7),("R",1),("R",5)],
        }
        for name in NAMES:
            with self.subTest(name=name):
                owner=FakeOwner()
                self.assertIsNone(run_policy(name,owner))
                self.assertEqual(owner.calls,expected[name])
                if name in ("authorized_rewrite","static_scan"):
                    self.assertEqual(owner.prior_queries,[])
                else:
                    self.assertEqual(owner.prior_queries,[1,3,5,7])

    def test_adaptive_without_mismatch_matches_prior_first(self):
        prior={1:True,3:False,5:True,7:False}
        a=FakeOwner(prior=prior,current=prior)
        b=FakeOwner(prior=prior,current=prior)
        run_policy("prior_first_scan", a)
        run_policy("adaptive_scan", b)
        self.assertEqual(a.calls,b.calls)

    def test_stop_before_dispatch_and_immediately_after_settled_probe(self):
        for name in NAMES:
            with self.subTest(name=name):
                owner=FakeOwner(start_terminal=True)
                run_policy(name,owner)
                self.assertEqual(owner.calls,[])
                self.assertEqual(owner.prior_queries,[])
                owner=FakeOwner(terminal_at=1)
                run_policy(name,owner)
                self.assertEqual(len(owner.calls),1)
                self.assertTrue(owner.terminal)

    def test_owner_refusals_propagate_during_probe_or_write(self):
        for name in NAMES:
            with self.subTest(name=name):
                for at in (1,2):
                    owner=FakeOwner(refuse_at=at)
                    with self.assertRaisesRegex(Refused, "fixture owner refused"):
                        run_policy(name,owner)
                    self.assertEqual(len(owner.calls),at)

    def test_no_actions_without_write_allowance_or_policy_ticks(self):
        for name in NAMES:
            with self.subTest(name=name):
                for owner in (FakeOwner(cap=0),FakeOwner(ticks=0),
                              FakeOwner(cap=4,remaining=0)):
                    run_policy(name,owner)
                    self.assertEqual(owner.calls,[])

    def test_scan_reserves_potential_repair_and_caps_write_count(self):
        for name in ("static_scan","prior_first_scan","adaptive_scan"):
            owner=FakeOwner(ticks=1)
            run_policy(name,owner)
            self.assertEqual(owner.calls,[])
            owner=FakeOwner(ticks=2,cap=1,prior={1:False,3:True,5:True,7:True})
            run_policy(name,owner)
            self.assertEqual(owner.calls,[("P",1),("R",1)])

    def test_observe_then_repair_exact_frozen_quota_and_budget(self):
        owner=FakeOwner(ticks=5,cap=2)
        run_policy("observe_then_repair",owner)
        self.assertEqual(owner.calls,[("P",3),("P",7),("P",1),("R",7),("R",1)])
        # Declared full cap, not current remaining cap, sets the initial quota.
        owner=FakeOwner(ticks=5,cap=4,remaining=1)
        run_policy("observe_then_repair",owner)
        self.assertEqual(owner.calls,[("P",3)])
        owner=FakeOwner(ticks=1,cap=4)
        run_policy("observe_then_repair",owner)
        self.assertEqual(owner.calls,[("P",3)])

    def test_no_repeated_index_even_if_effect_fails_or_duplicate_goal(self):
        for name in NAMES:
            owner=FakeOwner(ids=(1,1,3,7,5,3),no_effect=True)
            run_policy(name,owner)
            writes=[i for kind,i in owner.calls if kind=="R"]
            probes=[i for kind,i in owner.calls if kind=="P"]
            self.assertEqual(len(writes),len(set(writes)))
            self.assertEqual(len(probes),len(set(probes)))

    def test_unknown_policy_cannot_dispatch(self):
        owner=FakeOwner()
        with self.assertRaises(ValueError):
            run_policy("other",owner)
        self.assertEqual(owner.calls,[])


if __name__=="__main__":
    unittest.main()
