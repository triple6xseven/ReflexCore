"""Corpus, independent snapshot harness, and boundary tests."""
import hashlib
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
import study

def load():
    return [json.loads(l) for l in (Path(__file__).parent/"data"/"cases.jsonl").read_text().splitlines()]

class StudyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows=load()

    def test_population_and_independent_witness(self):
        self.assertEqual(len(self.rows),len(study.SCENARIOS)*study.REPEATS)
        for i,row in enumerate(self.rows):
            self.assertEqual(row["id"],"sql32:"+str(study.BASE+i))
            self.assertEqual(row["scenario"],study.SCENARIOS[i//study.REPEATS])
            a=row["full"];b=row["targeted"]
            self.assertEqual(a["answer"],row["expected"]);self.assertEqual(b["answer"],row["expected"])
            self.assertEqual(study.oracle(study.fixture(i)),row["expected"])

    def test_exact_fact_admits_zero_and_exact_alias_only(self):
        for r in self.rows:
            if r["scenario"]=="zero_is_observed":
                self.assertEqual(r["expected"]["state"],"observed"); self.assertEqual(r["expected"]["value"],0)
            if r["scenario"]=="similar_alias_not_match":
                self.assertEqual(r["expected"]["state"],"absent")
            if r["scenario"]=="cross_scope_alias":
                self.assertEqual(r["expected"]["identity"],"desired")

    def test_absence_has_exact_coverage(self):
        for r in self.rows:
            if r["scenario"] in ("absent_complete","absent_partial_covered"):
                self.assertEqual(r["expected"]["state"],"absent")
            if r["scenario"] in ("absent_partial","present_partial_uncovered","stale_coverage"):
                self.assertEqual(r["expected"],{"state":"unknown","reason":"incomplete_scope"})
            if r["scenario"]=="present_partial_covered":
                self.assertEqual(r["expected"]["state"],"observed")

    def test_ambiguity_precedes_stale_filter_and_zero(self):
        for r in self.rows:
            if r["scenario"] in ("duplicate_alias","duplicate_stale_row"):
                self.assertEqual(r["expected"],{"state":"unknown","reason":"ambiguous_alias"})
                self.assertEqual(r["targeted"]["fact_rows"],2)

    def test_permission_and_generation_refuse_before_facts(self):
        for r in self.rows:
            if r["scenario"] in ("unauthorized","stale_scope_generation","missing_scope","stale_coverage",
                                 "absent_partial","present_partial_uncovered"):
                self.assertEqual(r["expected"]["state"],"unknown")
                self.assertEqual(r["full"]["fact_queries"],0); self.assertEqual(r["targeted"]["fact_queries"],0)
            if r["scenario"]=="read_denied":
                self.assertEqual(r["expected"],{"state":"unknown","reason":"read_denied"})
                self.assertEqual(r["targeted"]["fact_queries"],1); self.assertEqual(r["targeted"]["fact_rows"],0)

    def test_type_generation_null_are_not_absence(self):
        for r in self.rows:
            reason={"malformed_fact":"wrong_type","wrong_fact_kind":"wrong_type",
                    "stale_matching_row":"stale_row","null_fact":"null"}.get(r["scenario"])
            if reason:
                self.assertEqual(r["expected"],{"state":"unknown","reason":reason})

    def test_inventory_fallback(self):
        for r in self.rows:
            if r["scenario"]=="inventory_required":
                self.assertEqual(r["targeted"]["route"],"inventory_fallback")
                self.assertEqual(r["targeted"]["fact_rows"],r["full"]["fact_rows"])
                self.assertEqual(r["targeted"]["answer"]["count"],r["full"]["fact_rows"])
            else:
                self.assertEqual(r["targeted"]["route"],"targeted")
                self.assertLessEqual(r["targeted"]["fact_rows"],2)
                self.assertLessEqual(r["targeted"]["vm_steps"],r["full"]["vm_steps"]+10)

    def test_readonly_and_exact_index_query_plan(self):
        with tempfile.TemporaryDirectory() as td:
            p=Path(td)/"test.sqlite"; f=study.fixture(8)
            study.initialize(p,f)
            db=study.readonly(p,False)
            try:
                where=f[2]
                plan=db.execute("""EXPLAIN QUERY PLAN SELECT alias,identity,generation,kind,value
                                  FROM facts WHERE scope=? AND alias=? LIMIT 2""",
                                  (where["scope"],where["alias"])).fetchall()
                self.assertTrue(any("exact_fact" in x[-1] and "scope=? AND alias=?" in x[-1] for x in plan),plan)
                with self.assertRaises(sqlite3.OperationalError):
                    db.execute("DELETE FROM facts")
            finally: db.close()
            self.assertEqual(study.independent_verify(p,f),study.oracle(f))

    def test_filtering_stale_before_ambiguity_is_wrong(self):
        with tempfile.TemporaryDirectory() as td:
            p=Path(td)/"test.sqlite"; f=study.fixture(study.SCENARIOS.index("duplicate_stale_row")*8)
            study.initialize(p,f)
            db=study.readonly(p,False)
            try:
                q=f[2]
                wrong=db.execute("SELECT identity,value FROM facts WHERE scope=? AND alias=? AND generation=? LIMIT 1",
                                 (q["scope"],q["alias"],q["generation"])).fetchone()
                self.assertEqual(wrong[0],"desired")
                result,_=study.measured(db,q,True)
                self.assertEqual(result["answer"],{"state":"unknown","reason":"ambiguous_alias"})
            finally:
                db.close()

    def test_same_file_paired_repeat_and_fresh_witness(self):
        with tempfile.TemporaryDirectory() as td:
            for i in [0,8,7*8,9*8,13*8,17*8,20*8,22*8]:
                row,t=study.case(Path(td),i,False)
                self.assertEqual(row,self.rows[i]);self.assertEqual(t["full_ns"],[])

if __name__=="__main__":
    unittest.main()
