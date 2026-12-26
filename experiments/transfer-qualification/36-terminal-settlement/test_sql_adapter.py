"""Portable contract controls. All negative seeds below are toy fixtures, not a study partition."""
import sqlite3
import unittest
from contextlib import closing
from unittest.mock import patch

from sql_adapter import open_case


def case(seed, coherence=1, wide=False):
    kinds = (0, 1, 2) if wide else (0, 1)
    return {"id": "sql36-contract", "domain": "sql", "split": "test" if wide else "train",
            "seed": seed, "routes": [
                {"hint": 1, "coherence": coherence,
                 "facts": [{"kind": k, "hint": 1, "cost": 1} for k in kinds]}
                for _ in range(2)]}


def row(adapter, route, width):
    local = tuple(adapter.query(route, i) for i in range(width))
    return local, adapter.verify(route)


class SqlSettlementTests(unittest.TestCase):
    def test_partial_crossroute_and_duplicate_queries_never_open_verifier(self):
        with open_case(case(-3)) as adapter:
            with patch("sql_adapter._read_only", side_effect=AssertionError("premature verify")):
                self.assertEqual(adapter.verify(0), "U")
                self.assertEqual(adapter.query(0, 0), "T")
                self.assertEqual(adapter.query(0, 0), "T")
                adapter.query(1, 1)
                self.assertEqual(adapter.verify(0), "U")
            self.assertEqual(adapter.query(0, 1), "T")
            self.assertEqual(adapter.verify(0), "T")

    def test_fixed_visible_contract_has_all_three_independent_settlements(self):
        for wide in (False, True):
            n = 3 if wide else 2
            for seed, terminal in ((-3, "T"), (-8, "F"), (-9, "U")):
                with self.subTest(wide=wide, seed=seed), open_case(case(seed, 1, wide)) as a:
                    self.assertEqual(row(a, 0, n), (("T",)*n, terminal))

    def test_counterfactual_health_only_changes_destination_artifacts(self):
        seen = []
        for h in (0, 1, 2):
            with open_case(case(-114, h, True)) as a:
                # Compare the entire physical projection logically, not solely the query strings.
                projection = tuple(a._db.iterdump())
                local, end = row(a, 0, 3)
                seen.append((projection, local, end))
        self.assertEqual(len({x[0] for x in seen}), 1)
        self.assertEqual([x[1] for x in seen], [("T",)*3]*3)
        self.assertEqual([x[2] for x in seen], ["U", "F", "T"])

    def test_destination_read_is_independent_and_fresh(self):
        with open_case(case(-3, wide=True)) as a:
            self.assertEqual(row(a, 0, 3), (("T",)*3, "T"))
            with closing(sqlite3.connect(a._evidence)) as writer, writer:
                writer.execute("UPDATE content_receipt SET bytes=? WHERE route=0", (b"other",))
            self.assertEqual(row(a, 0, 3), (("T",)*3, "F"))
            with closing(sqlite3.connect(a._evidence)) as writer, writer:
                writer.execute("DELETE FROM commit_seal WHERE route=0")
            self.assertEqual(row(a, 0, 3), (("T",)*3, "U"))

    def test_projection_is_read_only(self):
        with open_case(case(-3)) as a, self.assertRaises(sqlite3.OperationalError):
            a._db.execute("DELETE FROM origin")

    def test_missing_and_contradiction_are_distinct(self):
        with open_case(case(-111, wide=True)) as a:
            self.assertEqual([a.query(0, f) for f in range(3)], ["U","F","T"])
            with patch("sql_adapter._read_only", side_effect=AssertionError("ineligible verify")):
                self.assertEqual(a.verify(0), "U")

    def test_test_family_needs_independent_third_check(self):
        with open_case(case(-3, wide=True)) as a:
            self.assertEqual([a.query(0, f) for f in range(2)], ["T","T"])
            self.assertEqual(a.verify(0), "U")
        with open_case(case(-14, wide=True)) as a:
            self.assertEqual(row(a, 0, 3), (("T","T","U"), "U"))

    def test_fresh_open_reverse_order_and_fact_permutation(self):
        c = case(-8, wide=True)
        def run(case, order):
            with open_case(case) as a:
                observed = {(r, case["routes"][r]["facts"][f]["kind"]): a.query(r,f)
                            for r in range(2) for f in order}
                return observed, tuple(a.verify(r) for r in range(2))
        baseline=run(c, (0,1,2))
        self.assertEqual(baseline,run(c, (2,1,0)))
        for route in c["routes"]:
            route["facts"] = route["facts"][::-1]
        self.assertEqual(baseline, run(c, (0,1,2)))

    def test_close_cleans_all_owned_files_and_refuses_reuse(self):
        with open_case(case(-3)) as a:
            evidence = a._evidence
            self.assertTrue(evidence.is_file())
            with self.assertRaises(IndexError):
                a.query(-1, 0)
            with self.assertRaises(IndexError):
                a.query(0, True)
        self.assertFalse(evidence.parent.exists())
        with self.assertRaises(RuntimeError):
            a.verify(0)

    def test_invalid_coherence_and_mismatched_family_refused(self):
        for h in (True, 1.0, -1, 3):
            with self.subTest(h=h), self.assertRaises(ValueError):
                with open_case(case(-3,h)):
                    pass
        c=case(-3); c["split"]="test"
        with self.assertRaises(ValueError):
            with open_case(c):
                pass


if __name__ == "__main__":
    unittest.main()
