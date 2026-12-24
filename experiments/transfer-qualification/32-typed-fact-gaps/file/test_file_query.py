import json
import tempfile
import unittest
from pathlib import Path

import file_query as f

ROOT=Path(__file__).absolute().parent


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def example(mode,scenario):
    return next(f.spec_for(i) for i in range(f.CASES)
                if f.spec_for(i)["mode"]==mode and f.spec_for(i)["scenario"]==scenario)


class QueryTests(unittest.TestCase):
    def one(self, mode, scenario, **kwargs):
        s=example(mode,scenario)|kwargs
        with tempfile.TemporaryDirectory() as d:
            rec,_=f.run_case(0,Path(d),given=s)
        return rec

    def test_exact_name_not_global_identity(self):
        r=self.one("exact_path","renamed")
        self.assertEqual(r["expected"]["answer"],f.answer("missing_at_path",f.CACHED))
        self.assertEqual(r["targeted"]["counters"]["list_attempts"],0)
        e=self.one("identity_exists","renamed")
        self.assertEqual(e["expected"]["answer"],f.answer("present"))
        self.assertEqual(e["targeted"]["witnesses"],[f.MOVED])
        self.assertGreater(e["targeted"]["counters"]["list_attempts"],0)

    def test_same_size_replacement_is_not_identity(self):
        r=self.one("exact_path","replaced_same_size")
        self.assertEqual(r["targeted"]["answer"]["status"],"mismatch")
        self.assertEqual(r["targeted"]["counters"]["bytes_read"],r["expected_size"])

    def test_public_contract_not_fixture_truth_or_label(self):
        s=example("unique_path","healthy")
        with tempfile.TemporaryDirectory() as d:
            f.instantiate(Path(d),s)
            v=f.View(Path(d),s)
            self.assertEqual(set(v.s),{"mode","size","expected_sha","denied_dirs","denied_entries","partial"})
            self.assertEqual(f.query(v,True)[0],f.answer("unique",f.CACHED))

    def test_global_missing_requires_complete_inventory(self):
        s=example("identity_exists","missing")
        a=self.one("identity_exists","missing")
        b=self.one("identity_exists","missing",denied_dirs={"archive"})
        self.assertEqual(a["expected"]["answer"]["status"],"absent")
        self.assertEqual(b["expected"]["answer"]["status"],"unknown")
        self.assertEqual(b["expected"]["truth"]["status"],"absent")

    def test_global_alias_ambiguity_even_when_unrelated_area_unknown(self):
        r=self.one("unique_path","alias_partial")
        self.assertEqual(r["expected"]["answer"]["status"],"ambiguous")
        self.assertEqual(set(r["targeted"]["witnesses"]),{f.CACHED,f.ALIAS})
        self.assertEqual(r["targeted"]["counters"]["list_failures"],1)

    def test_hidden_alias_cannot_be_declared_unique(self):
        a=self.one("unique_path","partial_archive")
        self.assertEqual(a["expected"]["truth"]["status"],"ambiguous")
        self.assertEqual(a["expected"]["answer"]["status"],"unknown")
        self.assertEqual(a["expected"]["visible_matches"],[f.CACHED])
        b=self.one("identity_exists","partial_archive")
        self.assertEqual(b["expected"]["answer"]["status"],"present")
        self.assertEqual(b["targeted"]["counters"]["list_attempts"],0)

    def test_cached_path_is_valid_positive_even_if_listing_incomplete(self):
        r=self.one("identity_exists","partial_cache")
        self.assertEqual(r["targeted"]["answer"]["status"],"present")
        self.assertEqual(r["targeted"]["counters"]["list_attempts"],0)
        z=self.one("unique_path","partial_cache")
        self.assertEqual(z["expected"]["truth"]["status"],"unique")
        self.assertEqual(z["expected"]["answer"]["status"],"unknown")

    def test_blocked_exact_path_never_missing(self):
        r=self.one("exact_path","blocked_cached")
        self.assertEqual(r["expected"]["answer"]["status"],"unknown")
        self.assertEqual(r["targeted"]["counters"]["open_attempts"],0)
        self.assertEqual(r["targeted"]["counters"]["stat_failed"],1)

    def test_controlled_denial_on_absent_direct_candidate_conservative(self):
        r=self.one("unique_path","missing",denied_entries={f.CACHED})
        self.assertEqual(r["expected"]["answer"]["status"],"unknown")
        self.assertEqual(r["expected"]["truth"]["status"],"absent")

    def test_unique_healthy_requires_full_covered_scope(self):
        r=self.one("unique_path","healthy")
        self.assertEqual(r["expected"]["answer"],f.answer("unique",f.CACHED))
        self.assertEqual(r["targeted"]["counters"],r["full"]["counters"])
        self.assertEqual(r["targeted"]["counters"]["list_attempts"],len(f.SCOPES))

    def test_unique_stale_cache_fallback(self):
        r=self.one("unique_path","renamed")
        self.assertEqual(r["expected"]["answer"],f.answer("unique",f.MOVED))
        self.assertEqual(r["targeted"]["counters"]["list_attempts"],len(f.SCOPES))

    def test_order_and_counters(self):
        for i in [3,67,144,191,257,280]:
            with tempfile.TemporaryDirectory() as d:
                root=Path(d)
                a,_=f.run_case(i,root/"a",reverse=True)
                b,_=f.run_case(i,root/"b",reverse=False)
                self.assertEqual(a,b)

    def test_archived_all_paired_and_scan_first(self):
        rows=read(ROOT/"proof/rows.jsonl"); fair=read(ROOT/"fair/rows.jsonl")
        self.assertEqual(len(rows),288); self.assertEqual(len(fair),288)
        self.assertEqual(len({x["expected"]["state_sha"] for x in rows}),288)
        for i,(r,q) in enumerate(zip(rows,fair)):
            self.assertEqual(r["id"],f"file-query:{i}")
            self.assertEqual(r["id"],q["id"])
            self.assertEqual(r["seed"],f.NAMESPACE+i)
            self.assertEqual(r["expected"],q["expected"])
            a=r["expected"]["answer"]
            for variant in (r["full"],r["targeted"],q["scan_first"]):
                self.assertEqual(variant["answer"],a)
                self.assertTrue(set(variant["witnesses"])<=set(r["expected"]["visible_matches"]))
            if r["mode"]=="exact_path":
                self.assertEqual(q["scan_first"],r["targeted"])
            for observer in (r["full"],r["targeted"],q["scan_first"]):
                for v in observer["counters"].values():
                    self.assertGreaterEqual(v,0)


if __name__=="__main__":
    unittest.main()
