"""Synthetic, outcome-independent checks for the Python/native exact planner."""

import itertools
import math
import os
import random
import shutil
import subprocess
import tempfile
import unittest
from fractions import Fraction
from pathlib import Path

from settlement_planner import ABSTAIN, plan as settlement_plan


def plan(case, budget, predict, lambda_cost=0.05):
    # The all-local-T objective is precisely the terminal=1 ablation.
    return settlement_plan(case, budget, predict, lambda r: 1.0, lambda_cost)



def make_case(costs):
    return {
        "id": "synthetic-planner-fixture", "seed": 0,
        "domain": "file", "split": "train",
        "routes": [{"hint": 0, "facts": [
            {"kind": i, "hint": i, "cost": c} for i, c in enumerate(route)
        ]} for route in costs],
    }


def keys_for(n):
    for i in range(n):
        for prior in itertools.permutations([j for j in range(n) if j != i], 0):
            yield i, prior
        for k in range(1, n):
            for prior in itertools.permutations([j for j in range(n) if j != i], k):
                yield i, prior


def all_policies(costs, budget):
    # Deliberately generates even unreachable fallback branches; enumeration
    # of actual outcomes determines expected cost and stable tie with none.
    yield ABSTAIN
    for r in range(2):
        if sum(costs[r]) > budget:
            continue
        for order in itertools.permutations(range(len(costs[r]))):
            yield (r, order, None, ())
            other = 1 - r
            if sum(costs[other]) <= budget:
                for fb in itertools.permutations(range(len(costs[other]))):
                    yield (r, order, other, fb)


def enumerate_outcomes(policy, costs, budget, table, settlement=(1,1)):
    """Independent exact enumeration of physical T/F/U response paths.

    Rather than using eligible prefix mass, enumerate each concrete response,
    charge that read, and either recurse, start the next admissible route, or
    terminate. F and U have separate branches with equal shares of not-T.
    Fractions are exact; a proposal never counts as terminal verification.
    """
    first, first_order, fallback, fallback_order = policy
    if first is None:
        return [(Fraction(1), False, 0)]
    out = []

    def start(route, order, fallback_pending, spent, mass):
        assert len(order) == len(costs[route]) and len(set(order)) == len(order)
        assert spent + sum(costs[route]) <= budget
        read(route, order, fallback_pending, 0, spent, mass)

    def read(route, order, fallback_pending, j, spent, mass):
        if mass == 0:
            return
        if j == len(order):
            # A local all-T path *always* ends the proposal. Branch on the
            # independent terminal T/F/U, without further reads or fallback.
            t = Fraction(settlement[route])
            for term, p in (("T", t), ("F", (1-t)/2), ("U", (1-t)/2)):
                if p: out.append((mass*p, term == "T", spent))
            return
        f = order[j]
        spent += costs[route][f]
        assert spent <= budget
        t = Fraction(table[route, f, order[:j]])
        for answer, p in (("T", t), ("F", (1-t)/2), ("U", (1-t)/2)):
            if p == 0:
                continue
            if answer == "T":
                read(route, order, fallback_pending, j+1, spent, mass*p)
            elif fallback_pending and spent + sum(costs[fallback]) <= budget:
                start(fallback, fallback_order, False, spent, mass*p)
            else:
                out.append((mass*p, False, spent))

    start(first, first_order, fallback is not None, 0, Fraction(1))
    assert sum(m for m, _, _ in out) == 1
    return out


def exact_best(costs, budget, table, lam, settlement):
    best_score, best = Fraction(0), ABSTAIN
    for policy in all_policies(costs, budget):
        outcome = enumerate_outcomes(policy, costs, budget, table, settlement)
        success = sum(m for m, passed, _ in outcome if passed)
        expected = sum(m * spent for m, _, spent in outcome)
        score = success - Fraction(lam) * expected
        if score > best_score:
            best_score, best = score, policy
    return best


def random_case(rng, decimal=False):
    ns = [rng.choice([2, 3]) for _ in range(2)]
    costs = [[rng.randint(1, 2) for _ in range(n)] for n in ns]
    table = {(r, f, prior): (rng.randrange(101)/100 if decimal else rng.randrange(5)/4)
             for r, n in enumerate(ns) for f, prior in keys_for(n)}
    return costs, table


def prefix_code(prior):
    result = 0
    for f in prior:
        result = 4 * result + f + 1
    return result


def native_line(costs, table, budget, lam, settlement):
    tokens = [str(budget), repr(lam)]
    for r, c in enumerate(costs):
        tokens.extend((str(len(c)), repr(settlement[r])))
        tokens.extend(map(str, c + [0]*(3-len(c))))
        vec = [[math.nan]*3 for _ in range(16)]
        for f, prior in keys_for(len(c)):
            vec[prefix_code(prior)][f] = table[r, f, prior]
        for row in vec:
            tokens.extend(repr(p) for p in row)
    return " ".join(tokens)


def native_plan_string(proposal):
    first, order, fallback, fb = proposal
    def side(r, o):
        return "-" if r is None else ":".join(map(str, (r, *o)))
    return f"{side(first, order)} {side(fallback, fb)}"


class PlannerTests(unittest.TestCase):
    def test_given_conditional_not_marginal_or_greedy(self):
        case = make_case([[1, 1], [1, 1]])
        def predictor(r, fact, prior):
            if prior:
                return (0.2, 0.9)[r]
            return (0.55, 0.5)[r]
        # Individually larger marginals favor route 0, but its joint event
        # (=0.11) is far weaker than route 1 (=0.45). Both valid joint laws.
        self.assertEqual(plan(case, 2, predictor, 0.0), (1, (0, 1), None, ()))
        self.assertEqual(plan(case, 2, lambda r, f, prior: predictor(r,f,()), 0.0),
                         (0, (0, 1), None, ()))

    def test_expectation_cost_avoids_greedy_high_t_first(self):
        case = make_case([[1, 1], [2, 2]])
        def p(r, f, prior):
            # Marginals .25 and .8, with joint=.2 regardless of order.
            return (0.25, 0.8)[f]
        self.assertEqual(plan(case, 2, p, 0.05), (0, (0, 1), None, ()))

    def test_full_reservation_with_early_fallback(self):
        costs = [[1, 2], [2, 1]]
        table = {(r,f,prior): 0.5 for r in range(2) for f,prior in keys_for(2)}
        predictor = lambda *k: table[k]
        case = make_case(costs)
        self.assertEqual(plan(case, 2, predictor), ABSTAIN)
        self.assertEqual(plan(case, 3, predictor), (0, (0, 1), None, ()))
        policy = plan(case, 4, predictor)
        self.assertEqual(policy, (0, (0, 1), 1, (1, 0)))
        outcomes = enumerate_outcomes(policy, costs, 4, table)
        self.assertEqual(sum(m for m, s, _ in outcomes if s), Fraction(3,8))
        self.assertEqual(sum(m * spent for m, _, spent in outcomes), Fraction(3))
        # Full combined reservation is 6, but 4 allows fallback after the
        # first failed 1-unit read, never after the 3-unit failed prefix.
        self.assertEqual(max(spent for _, _, spent in outcomes), 4)

    def test_validation_and_unreachable_conditioning(self):
        case = make_case([[1, 1], [2, 2]])
        called = set()
        def zero(r,f,prior):
            self.assertEqual(r, 0)
            self.assertEqual(prior, ())
            called.add((r,f,prior))
            return 0
        self.assertEqual(plan(case, 2, zero), ABSTAIN)
        self.assertEqual(called, {(0,0,()), (0,1,())})
        for bad in (-0.1, 1.1, float("nan"), float("inf"), "0.5", True, 10**400):
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError):
                    plan(case, 2, lambda *_: bad)
        for bad in (-.1,float("nan"),float("inf"),"0.5",True,10**400):
            with self.assertRaises(ValueError):
                plan(case, 2, zero, bad)
        for bad in (-1, 1.0, False):
            with self.assertRaises(ValueError):
                plan(case, bad, zero)
        for bad in (0, 3, True, 2.0):
            with self.assertRaises(ValueError):
                plan(make_case([[bad,1],[1,1]]), 2, zero)
        for count in (0,1,4):
            with self.assertRaises(ValueError):
                plan(make_case([[1]*count,[1,1]]), 2, zero)
        with self.assertRaises(ValueError):
            plan(make_case([[1,1]]), 2, zero)
        self.assertEqual(plan(case, 2, lambda *_: 0.1, 0.2), ABSTAIN)

    def test_canonical_and_prediction_bound(self):
        case = make_case([[1,1,1],[1,1,1]])
        called = []
        def p(r, f, prior):
            self.assertNotIn((r,f,prior), called)
            called.append((r,f,prior))
            self.assertEqual(len(set(prior)), len(prior))
            self.assertNotIn(f, prior)
            return 0.5
        self.assertEqual(plan(case, 6, p, 0.0), (0, (0,1,2), 1, (0,1,2)))
        self.assertEqual(len(called), 30)
        self.assertEqual(len(list(all_policies([[1,1,1],[1,1,1]], 6))), 85)
        self.assertEqual(plan(case, 6, lambda *_: 1.0, 0.0), (0, (0,1,2), None, ()))
        self.assertEqual(plan(case, 6, lambda *_: 1.0, 1.0), ABSTAIN)

    def test_terminal_changes_order_and_is_not_a_fallback_observation(self):
        costs = [[1,1],[1,1]]
        case = make_case(costs)
        p = lambda r, f, prior: (1.0, 0.75)[r]
        self.assertEqual(plan(case, 2, p, 0.0)[0], 0)
        self.assertEqual(settlement_plan(case, 2, p, (0.25, 1).__getitem__, 0.0)[0], 1)
        # Both routes always have all local T. Despite plenty of space and a
        # nonzero chance the first terminal verifier fails, fallback cannot run.
        table = {(r,f,pr):1.0 for r in range(2) for f,pr in keys_for(2)}
        qs = (0.25, 0.125)
        selected = settlement_plan(case, 4, lambda *k:table[k], qs.__getitem__, 0)
        self.assertEqual(selected, (0,(0,1),None,()))
        pretend_fallback = (0,(0,1),1,(0,1))
        ys = enumerate_outcomes(pretend_fallback,costs,4,table,qs)
        self.assertEqual(sum(m for m,t,_ in ys if t), Fraction(1,4))
        self.assertTrue(all(cost == 2 for _,_,cost in ys))

    def test_settlement_validity_zero_lazy_unreachable_and_cache(self):
        case = make_case([[1,1,1],[1,1,1]])
        for bad in (None, float('nan'), float('inf'), -0.25, 1.25, True, '0.5', 10**400):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                settlement_plan(case, 5, lambda *_:1.0, lambda _:bad)
        with self.assertRaises(ValueError):
            settlement_plan(case, 5, lambda *_:1.0, {}.__getitem__)
        with self.assertRaises(ValueError):
            settlement_plan(case, 5, lambda *_:1.0, None)
        called = []
        def terminal(r):
            self.assertNotIn(r,called)
            called.append(r)
            return 0
        self.assertEqual(settlement_plan(case,6,lambda *_:0.5,terminal,0), ABSTAIN)
        self.assertEqual(called,[0,1])
        self.assertEqual(settlement_plan(case,6,lambda *_:0, {}.__getitem__, 0),ABSTAIN)
        self.assertEqual(settlement_plan(case,2,lambda *_:1, {}.__getitem__, 0),ABSTAIN)

    def test_exact_outcome_enumeration(self):
        rng = random.Random(361944)
        for i in range(108):
            costs, table = random_case(rng)
            budget = rng.randrange(0, 15)
            lam = rng.choice([0, 1/16, 1/8, 1/4, 1.0])
            settlement = tuple(rng.randrange(5)/4 for _ in range(2))
            self.assertEqual(settlement_plan(make_case(costs), budget, lambda *k: table[k], settlement.__getitem__, lam),
                             exact_best(costs,budget,table,lam,settlement),
                             f"independent exhaustive physical outcomes case {i}")

    def test_python_native_policy_parity(self):
        rustc = os.environ.get("RUSTC") or shutil.which("rustc")
        if rustc is None:
            self.skipTest("rustc unavailable")
        rng = random.Random(361945)
        rows, expected = [], []
        for i in range(1024):
            costs, table = random_case(rng, decimal=i % 2 == 1)
            budget = rng.randrange(0, 15)
            lam = rng.choice([0.0, 0.05, 0.1, 0.19, 0.29, 1.0])
            settlement = tuple(rng.randrange(17)/16 for _ in range(2))
            chosen = settlement_plan(make_case(costs), budget, lambda *k: table[k], settlement.__getitem__, lam)
            expected.append(native_plan_string(chosen))
            rows.append(native_line(costs, table, budget, lam, settlement))
        with tempfile.TemporaryDirectory(prefix="planner36-native-") as temp:
            exe = Path(temp)/"planner"
            source = Path(__file__).with_name("settlement_planner.rs")
            subprocess.run([rustc, "--cfg", "planner_parity", "--edition", "2021", "-O",
                            str(source), "-o", str(exe)], check=True)
            got = subprocess.run([str(exe)], input="\n".join(rows)+"\n", text=True,
                                 check=True, stdout=subprocess.PIPE).stdout.splitlines()
        self.assertEqual(len(got), len(expected))
        for i,(a,b) in enumerate(zip(got, expected)):
            self.assertEqual(a,b,f"Python/native parity case {i}")


if __name__ == "__main__":
    unittest.main()
