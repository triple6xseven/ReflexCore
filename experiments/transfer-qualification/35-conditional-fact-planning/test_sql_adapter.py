"""Contract checks use independent toy IDs/seeds; no study evaluation panel."""
import sqlite3
import unittest
from contextlib import closing
from sql_adapter import open_case


def case(seed, kinds=((0, 1), (1, 2)), split="train"):
    return {"id": "sql-contract-only-" + str(seed), "seed": seed, "domain": "sql", "split": split,
            "routes": [{"hint": 1, "facts": [{"kind": k, "hint": 1, "cost": 1} for k in ks]}
                       for ks in kinds]}


class SqlAdapterTests(unittest.TestCase):
    def test_partial_or_cross_route_success_cannot_verify(self):
        with open_case(case(0)) as adapter:
            self.assertEqual(adapter.verify(0), "U")
            self.assertEqual(adapter.query(0, 0), "T")
            self.assertEqual(adapter.query(1, 1), "T")
            self.assertEqual(adapter.verify(0), "U")
            self.assertEqual(adapter.query(0, 1), "T")
            self.assertEqual(adapter.verify(0), "T")

    def test_locally_true_but_wrong_revision(self):
        with open_case(case(0)) as adapter:
            self.assertEqual([adapter.query(1, i) for i in [0, 1]], ["T", "T"])
            self.assertEqual(adapter.verify(1), "F")

    def test_locally_true_but_unsealed(self):
        with open_case(case(7)) as adapter:
            self.assertEqual([adapter.query(0, i) for i in [0, 1]], ["T", "T"])
            self.assertEqual(adapter.verify(0), "U")

    def test_first_fact_failure_and_missing_are_distinct(self):
        for seed, route, expected in [(2, 0, "F"), (2, 1, "U")]:
            with open_case(case(seed)) as adapter:
                self.assertEqual(adapter.query(route, 0), expected)
                self.assertEqual(adapter.verify(route), "U")

    def test_fresh_open_order_invariance(self):
        c = case(31, ((2, 1, 0), (1, 0, 2)), "test")
        def collect(order):
            with open_case(c) as adapter:
                vals = {(r, f): adapter.query(r, f) for r in range(2) for f in order}
                return vals, tuple(adapter.verify(r) for r in range(2))
        self.assertEqual(collect([0, 1, 2]), collect([2, 1, 0]))

    def test_shifted_family_cannot_skip_third(self):
        with open_case(case(0, ((0, 1, 2), (0, 1, 2)), "test")) as adapter:
            adapter.query(0, 0)
            adapter.query(0, 1)
            self.assertEqual(adapter.verify(0), "U")
        with self.assertRaises(ValueError):
            with open_case(case(0, split="test")):
                pass

    def test_shifted_content_check_can_fail_after_identity_and_coverage_pass(self):
        with open_case(case(2, ((0, 1, 2), (0, 1, 2)), "test")) as adapter:
            self.assertEqual([adapter.query(0, i) for i in range(3)], ["T", "T", "F"])
            self.assertEqual(adapter.verify(0), "U")

    def test_separate_terminal_evidence_is_fresh_and_projection_is_read_only(self):
        with open_case(case(0)) as adapter:
            self.assertEqual([adapter.query(0, i) for i in (0, 1)], ["T", "T"])
            self.assertEqual(adapter.verify(0), "T")
            with self.assertRaises(sqlite3.OperationalError):
                adapter._db.execute("DELETE FROM origin")
            # Deliberately perturb the private test fixture's independent source,
            # without changing projection or the planner's already-observed facts.
            with closing(sqlite3.connect(adapter._evidence)) as source, source:
                source.execute("DELETE FROM commit_seal WHERE route=0")
            self.assertEqual(adapter.verify(0), "U")
            self.assertEqual([adapter.query(0, i) for i in (0, 1)], ["T", "T"])

    def test_bounds_and_cleanup(self):
        with open_case(case(6)) as adapter:
            path = adapter._evidence
            self.assertTrue(path.is_file())
            with self.assertRaises(IndexError):
                adapter.query(-1, 0)
            with self.assertRaises(IndexError):
                adapter.query(0, 2)
        self.assertFalse(path.parent.exists())
        with self.assertRaises(RuntimeError):
            adapter.verify(1)


if __name__ == "__main__":
    unittest.main()
