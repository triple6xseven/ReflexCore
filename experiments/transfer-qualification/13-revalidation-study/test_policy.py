"""Independent finite policy boundary checks; not training or panel tuning."""
import unittest
from study import Budget, Operations, DecisionTrace, UnknownEffect, policy, ARMS
from study import TICK_LIMIT, WRITE_LIMIT, generated, BASE


class InertAdapter:
    """Control-only negative fixture to force known false after a write."""
    def __init__(self, complete, write_effect=True):
        self.complete = complete.copy()
        self.write_effect = write_effect
        self.actions=[]

    def probe(self, i):
        self.actions.append(("probe",i))
        return self.complete[i]

    def repair(self,i,staged):
        assert staged is False
        self.actions.append(("repair",i))
        if self.write_effect:
            self.complete[i]=True


def start(complete, *, withheld=False, effect=True):
    a=InertAdapter(complete,effect)
    budget=Budget()
    budget.charge("before_source")
    budget.charge("before_current")
    return a,budget,Operations(a,budget,withheld),DecisionTrace()


class TestPolicy(unittest.TestCase):
    def test_exact_frozen_case_ids_and_unique_seeds(self):
        cases=generated()
        self.assertEqual(len(cases),192)
        self.assertEqual(len({c["seed"] for c in cases}),192)
        self.assertTrue(all(c["seed"]>>48 == BASE>>48 for c in cases))
        self.assertEqual(sum(c["fault"]=="Unknown" for c in cases),12)
        self.assertEqual(sum(c["fault"]=="Interrupted" for c in cases),12)

    def test_dynamic_order_only_changes_after_fresh_mismatch(self):
        prior=(True,False,True,False,True,False)
        actual=[False,True,False,False,True,False]
        _, b, ops, trace=start(actual)
        policy("revalidate_replan",prior,ops,trace)
        order=[i for name,i in b.calls if name=="preprobe"]
        self.assertEqual(order[:3],[1,0,2])
        self.assertEqual(trace.replan,1)
        _, b, ops, trace=start(actual)
        policy("static_prior_scan",prior,ops,trace)
        order=[i for name,i in b.calls if name=="preprobe"]
        self.assertEqual(order[:3],[1,3,5])
        self.assertEqual(trace.replan,0)
        _, b, ops, trace=start(list(prior))
        policy("revalidate_replan",prior,ops,trace)
        self.assertEqual(trace.replan,0)

    def test_known_no_effect_refuses_repeats(self):
        for arm in ARMS:
            if arm=="rewrite_all_finalcheck":
                continue  # explicit different cadence: no per-write readback
            a,b,ops,trace=start([False]*6,effect=False)
            policy(arm,(False,)*6,ops,trace)
            self.assertEqual(trace.reason,"known_failed_postprobe")
            self.assertEqual(ops.repaired,{0})
            self.assertEqual(ops.verified_posts,{0:False})
            self.assertEqual([i for k,i in a.actions if k=="repair"],[0])
            self.assertEqual(b.writes,1)

    def test_unknown_first_response_stops_every_arm(self):
        for arm in ARMS:
            a,b,ops,trace=start([False]*6,withheld=True)
            with self.assertRaises(UnknownEffect):
                policy(arm,(False,)*6,ops,trace)
            self.assertEqual(len(a.actions),1)
            self.assertEqual(len(b.calls),3)

    def test_budget_and_unique_actions_including_batch(self):
        for arm in ARMS:
            a,b,ops,trace=start([False]*16)
            policy(arm,(False,)*16,ops,trace)
            b.charge("after_source")
            b.charge("after_current")
            self.assertLessEqual(b.ticks,TICK_LIMIT)
            self.assertLessEqual(b.writes,WRITE_LIMIT)
            self.assertEqual(len(a.actions)+4,b.ticks)
            ids=[i for k,i in a.actions if k=="repair"]
            self.assertEqual(len(ids),len(set(ids)))
            self.assertEqual(len(ids),b.writes)

    def test_batch_is_not_a_postcheck_or_verified_effect(self):
        a,b,ops,trace=start([False]*6,effect=False)
        policy("rewrite_all_finalcheck",(False,)*6,ops,trace)
        self.assertEqual(ops.repaired,set(range(6)))
        self.assertEqual(ops.verified_posts,{})
        self.assertEqual(a.complete,[False]*6)
        self.assertTrue(all(row[0]=="repair_pending_final_readback" for row in ops.log))


if __name__=="__main__":
    unittest.main()
