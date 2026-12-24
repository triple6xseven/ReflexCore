"""Independent contract tests for the Study 35 model (synthetic only)."""

import copy
import json
import math
import unittest

import model as m


def case(split="train"):
    return {
        "id": "example",
        "seed": 31,
        "domain": "file",
        "split": split,
        "routes": [
            {
                "hint": 1,
                "facts": [
                    {"kind": 0, "hint": 0, "cost": 1},
                    {"kind": 1, "hint": 2, "cost": 2},
                    {"kind": 2, "hint": 1, "cost": 1},
                    {"kind": 2, "hint": 0, "cost": 2},
                ],
            },
            {"hint": 0, "facts": [{"kind": 0, "hint": 2, "cost": 1}]},
        ],
    }


def sample(c, outcome="T", prior=(), fact=2, route=0):
    return {"case": c, "route": route, "fact": fact, "prior": list(prior), "outcome": outcome}


def controlled_queries(c):
    # Synthetic independent query oracle. The two prerequisite observations
    # always return T, and the final one depends only on witnessed prerequisites.
    # Call the prerequisite oracle before each final query; no label is supplied
    # for any unmade query. Hold query metadata fixed across conditions.
    def query(fact, witnessed):
        if fact in (0, 1):
            return "T"
        if fact == 2:
            return ("F", "T", "U")[len(witnessed)]
        raise AssertionError("the fixture must not query any other fact")

    for _ in range(24):
        for history in ((), (0,), (0, 1)):
            observed = []
            for i in history:
                if query(i, observed) != "T":
                    raise AssertionError("fixture history contains non-T witness")
                observed.append(i)
            yield sample(c, query(2, observed), observed)


class FeatureTests(unittest.TestCase):
    def test_feature_dimension_bounds_and_invariance(self):
        c = case()
        original = m.features(c, 0, 2, [0, 1])
        self.assertEqual(len(original), len(m.FEATURE_NAMES))
        self.assertEqual(len(set(m.FEATURE_NAMES)), m.DIM)
        self.assertEqual(m.DIM, 53)
        self.assertTrue(all(-1 <= v <= 1 for v in original))
        d = copy.deepcopy(c)
        # Every forbidden metadata field differs. Split is irrelevant at
        # prediction time, but held-out labels are forbidden at fit time.
        d.update(id="sensitive-id", seed=999, domain="sql", split="test")
        # Neither the unchosen route nor the fourth never-queried fact enters
        # the feature vector; any accident accessing it would fail.
        d["routes"][1] = None
        d["routes"][0]["facts"][3] = None
        self.assertEqual(original, m.features(d, 0, 2, (1, 0)))
        # Same admitted observations and question, different indices/order.
        e = copy.deepcopy(c)
        e["routes"].reverse()
        e["routes"][1]["facts"] = [e["routes"][1]["facts"][i] for i in (2, 1, 3, 0)]
        self.assertEqual(original, m.features(e, 1, 0, [3, 1]))
        self.assertNotEqual(original, m.features(c, 0, 2, (0,)))

    def test_causally_invalid_indices(self):
        c = case()
        bad = ((0, 2, [2]), (0, 2, [0, 0]), (0, 2, [-1]), (0, 2, [4]),
               (0, 2, [True]), (0, 2, "1"), (0, 3.0, []), (2, 0, []),
               (True, 0, []), (1, 0, [3]))
        for route, fact, prior in bad:
            with self.subTest(route=route, fact=fact, prior=prior), self.assertRaises(ValueError):
                m.features(c, route, fact, prior)

    def test_malformed_observed_descriptor_rejected(self):
        for field, value in (("kind", False), ("hint", 3), ("cost", 0), ("cost", None)):
            c = case()
            c["routes"][0]["facts"][0][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                m.features(c, 0, 2, (0,))


class TrainingTests(unittest.TestCase):
    def test_reject_missing_unobserved_and_heldout_labels(self):
        c = case()
        valid = sample(c)
        bad = [dict(valid, outcome=o) for o in (None, "", "UNKNOWN", "skipped", "t", False, 0)]
        bad.extend(({k: v for k, v in valid.items() if k != key} for key in ("outcome", "prior", "route", "fact")))
        bad.extend([sample(case("test")), sample(case("cal")), dict(valid, prior=[2])])
        for fit in (m.fit, m.empirical_fit):
            for row in bad:
                with self.subTest(fit=fit.__name__, row=row), self.assertRaises(ValueError):
                    fit([row])
            with self.assertRaises(ValueError):
                fit([])

    def test_fit_deterministic_equal_budget_and_serializable(self):
        source = list(controlled_queries(case()))
        target = list(controlled_queries(case("adapt")))[:36]
        state = copy.deepcopy(source)
        base = m.fit(source, epochs=8)
        base_copy = copy.deepcopy(base)
        self.assertEqual(source, state)
        self.assertEqual(base, m.fit(reversed(source), epochs=8))
        warm = m.fit(target, initial=base, epochs=9)
        scratch = m.fit(target, epochs=9)
        self.assertEqual(base, base_copy)
        self.assertEqual(warm, m.fit(reversed(target), initial=base, epochs=9))
        self.assertNotEqual(warm["weights"], scratch["weights"])
        self.assertEqual(warm["training"]["sample_presentations"], 36 * 9)
        self.assertEqual(warm["training"]["gradient_updates"], 9)
        self.assertEqual(warm["training"]["rows"], scratch["training"]["rows"])
        self.assertEqual(warm["training"]["sample_presentations"], scratch["training"]["sample_presentations"])
        self.assertEqual(warm["weights"], json.loads(json.dumps(warm, allow_nan=False))["weights"])
        self.assertEqual(base["weights"], m.fit(target, initial=base, epochs=0)["weights"])
        self.assertEqual(m.empirical_fit(source), m.empirical_fit(reversed(source)))
        for value in (True, -1, 501, 3.5):
            with self.subTest(epochs=value), self.assertRaises(ValueError):
                m.fit(source, epochs=value)

    def test_controlled_history_vs_history_blind(self):
        c = case()
        queries = list(controlled_queries(c))
        # History-blind ablation masks prior features but preserves the
        # actually observed outcome for each of the same sampled queries.
        # Exactly 72 rows * 48 full-batch target steps = 3,456 presentations
        # per arm; the two models differ only in admitted-T context.
        conditioned = m.fit(queries)
        blind = m.fit([dict(q, prior=[]) for q in queries])
        self.assertEqual(conditioned["training"]["sample_presentations"], 3456)
        self.assertEqual(conditioned["training"]["sample_presentations"], blind["training"]["sample_presentations"])
        # Frozen model, unchanged query descriptors, three evidence contexts.
        test_case = case("test")
        contexts = [(), (0,), (0, 1)]
        true_labels = [1, 0, 2]  # class indexes F,T,U
        p = [m.predict_proba(conditioned, test_case, 0, 2, h) for h in contexts]
        p_blind = [m.predict_proba(blind, test_case, 0, 2, ()) for _ in contexts]
        q = [m.empirical_predict_proba(m.empirical_fit(queries), test_case, 0, 2, h) for h in contexts]
        for pred in (p, q):
            for probs, label in zip(pred, true_labels):
                self.assertAlmostEqual(sum(probs), 1.0, places=14)
                self.assertTrue(all(math.isfinite(x) and 0 <= x <= 1 for x in probs))
                self.assertGreater(probs[label], 0.6)
            self.assertGreater(pred[1][0], pred[0][0])
            self.assertGreater(pred[2][2], pred[2][1])
            self.assertGreater(sum(x[y] for x, y in zip(pred, true_labels)), sum(x[y] for x, y in zip(p_blind, true_labels)))
        self.assertAlmostEqual(m.predict(conditioned, test_case, 0, 2, (0,)), p[1][0])
        self.assertEqual(len(set(p_blind)), 1)
        self.assertAlmostEqual(p_blind[0][0], 1. / 3.)

    def test_bounded_predictions_and_malformed_artifacts(self):
        c = case()
        base = m.fit([sample(c, "U", (0,))], epochs=1)
        for value in (float("nan"), float("inf"), 129, True, "0", 10 ** 400):
            bad = copy.deepcopy(base)
            bad["weights"][0][0] = value
            for predict in (lambda: m.predict(bad, c, 0, 2, ()), lambda: m.fit([sample(c)], initial=bad)):
                with self.subTest(value=value), self.assertRaises(ValueError):
                    predict()
        bad = copy.deepcopy(base)
        bad["features"].reverse()
        with self.assertRaises(ValueError):
            m.predict(bad, c, 0, 2, ())
        extreme = copy.deepcopy(base)
        extreme["weights"] = [[128.0] * m.DIM, [-128.0] * m.DIM, [0.0] * m.DIM]
        probs = m.predict_proba(extreme, c, 0, 2, (0, 1))
        self.assertAlmostEqual(sum(probs), 1.0, places=15)
        self.assertTrue(all(math.isfinite(x) and 0 <= x <= 1 for x in probs))


class EmpiricalTests(unittest.TestCase):
    def test_backoff_unseen_history_and_no_duplicate_evidence(self):
        c = case()
        rows = [sample(c, "F")] * 12 + [sample(c, "T", (0,))] * 12
        model = m.empirical_fit(rows)
        known = m.empirical_predict(model, c, 0, 2, (0,))
        no_history = m.empirical_predict(model, c, 0, 2, ())
        novel = m.empirical_predict(model, c, 0, 2, (0, 1))
        self.assertGreater(known, no_history)
        self.assertGreater(novel, no_history)
        self.assertAlmostEqual(novel, known)  # same nearest supported context
        alone = m.empirical_fit([sample(c)])
        # One observation should not be amplified by eight nested keys.
        probs = m.empirical_predict_proba(alone, c, 0, 2, ())
        self.assertAlmostEqual(probs[0], 3 / 7)
        self.assertAlmostEqual(probs[1], 2 / 7)
        self.assertAlmostEqual(sum(probs), 1.0)
        self.assertEqual(model, json.loads(json.dumps(model, allow_nan=False)))
        bad = copy.deepcopy(model)
        bad["counts"][m._keys(c, 0, 2, (0,))[1]][0] = 100
        with self.assertRaises(ValueError):
            m.empirical_predict(bad, c, 0, 2, (0,))
        bad = copy.deepcopy(model)
        del bad["counts"][m._keys(c, 0, 2, (0,))[1]]
        with self.assertRaises(ValueError):
            m.empirical_predict(bad, c, 0, 2, (0,))


if __name__ == "__main__":
    unittest.main()
