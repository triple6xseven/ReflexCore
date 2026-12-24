"""Independent pre-outcome checks for the study 26 input cohorts."""
import hashlib
import itertools
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import panel26 as p


class PanelTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.studies = Path(os.environ["STUDIES"])
        no_io = AssertionError("selection cannot inspect adapter outcomes")
        with patch.object(sqlite3,"connect",side_effect=no_io), patch.object(tempfile,"TemporaryDirectory",side_effect=no_io):
            cls.rows, cls.proof = p.build(cls.studies)
        cls.p25, _, cls.single, cls.double = p.historical(cls.studies)
        cls.audit = p.load("panel26_guard",cls.studies/"22-selective-arbitration/independent-leakage/view_guard.py")

    def test_exact_input_freeze(self):
        self.assertEqual(self.proof["selected_ids_sha256"],"8cf7bd85644e9b018e2a6bef3f9d6f5df9b4fd93c5ea2d1b88ed3a3b98210b1c")
        self.assertEqual(self.proof["view_pairs_sha256"],"eea906aca27ee8a6a9958d8dacb89a27939a58a258206b992fb3ed251be5b81e")
        self.assertEqual(self.proof["rejected_ids"],[])

    def test_rational_orbits_disjoint_over_all_roles_and_history(self):
        key = self.audit.visible_key
        prev = {key(c,c["old"]) for c in self.single}
        prev.update(key(c,v) for c in self.double for v in self.p25.pre_effect_views(c))
        self.assertEqual((len(self.single)+len(self.double),len(prev)),(1520,1923))
        new = set()
        for c in self.rows:
            ks = {key(c,v) for v in self.p25.pre_effect_views(c)}
            self.assertFalse(ks.intersection(prev|new))
            new.update(ks)
        self.assertEqual(len(new),580)

    def test_fit_cal_eval_do_not_switch_adapters_or_ids(self):
        for i,role in enumerate(p.ROLES):
            batch = [c for c in self.rows if c["split"]==role]
            self.assertEqual([c["id"] for c in batch], list(range(70000+1000*i,70064+1000*i)))
            self.assertEqual({c["engine"] for c in batch},{role.split("_")[0]})
            self.assertEqual(self.proof["panels"][role]["faults"],{"none":52,"blocked":4,"unknown":4,"revoked":4})
            self.assertEqual({c["cap"] for c in batch},{2,3,4,5})

    def test_input_distribution_by_unlabelled_shape(self):
        def shape(c):
            graph=c["graph"]
            def closure(i):
                self.assertTrue(all(0<=j<i for j in graph[i]))
                return {i}.union(*(closure(j) for j in graph[i]))
            sets=[closure(g)-{g} for g in p.GOALS]
            self.assertEqual(set.union(*sets),set(range(5)))
            return (tuple(sorted(map(len,sets))),
                    tuple(sorted(len(a&b) for a,b in itertools.combinations(sets,2))),
                    len(set.intersection(*sets)),
                    tuple(sorted(len(edges) for edges in graph[:5])))
        fitted=((3,3,3),(1,2,2),1,(0,0,0,1,1))
        shifted=((3,4,4),(2,3,3),2,(0,1,1,1,2))
        for c in self.rows:
            self.assertEqual(shape(c),fitted if c["split"].endswith("_fit") else shifted)

    def test_generated_dag_payloads_and_prior_bits(self):
        known = {payload for c in self.single+self.double for payload in c["expected"]}
        ids = {c["id"] for c in self.single+self.double}
        for c in self.rows:
            self.assertNotIn(c["id"],ids)
            ids.add(c["id"])
            seed = p.BASE + p.ROLES.index(c["split"])*0x10000 + c["ordinal"]
            built=[]
            for n,parents in enumerate(c["graph"]):
                built.append(hashlib.sha512(f"interlocking-work-v1/{seed}/{n}:".encode()+b"".join(built[q] for q in parents)).digest())
            self.assertEqual(built,c["expected"])
            self.assertFalse(known.intersection(built))
            known.update(built)
            self.assertEqual([old==valid for old,valid in zip(c["prior"],built)],c["old"])
            self.assertIn(sum((x==valid)!=b for x,valid,b in zip(c["initial"],built,c["old"])),
                          (1,2) if c["engine"]=="file" else (3,4,5))
        self.assertEqual(len(known),self.proof["distinct_expected_payloads"])

    def test_negative_view_collision_different_bytes_and_ids(self):
        original=p.candidate
        def counterexample(role,i):
            c = original(role,i)
            if role=="file_cal" and i==0:
                twin = original("sqlite_fit",0)
                c.update({k:twin[k] for k in ("graph","old","scope","grant","weights","cap")})
                # ID, generated payload and phase all differ, but prior-orbit
                # is identical. If accepted now, later genuine twin is rejected.
            return c
        with patch.object(p,"candidate",counterexample):
            _,audit=p.build(self.studies)
        self.assertIn(original("sqlite_fit",0)["id"],audit["rejected_ids"])

    def test_blocked_views_never_probe_hidden_input(self):
        for c in self.rows:
            if c["fault"]=="blocked":
                fake=dict(c,initial=None,expected=None)
                self.assertEqual(self.p25.pre_effect_views(fake),(c["old"],c["old"]))
            else:
                ids=self.p25.probe_indices(c)
                self.assertEqual(len(set(ids)),2)
                self.assertTrue(set(ids)<=set(c["grant"]))

    def test_input_errors(self):
        for role,i in (("bad",0),("file_fit",-1),("file_eval",False),("sqlite_cal",1000)):
            with self.assertRaises(ValueError):p.candidate(role,i)


if __name__=="__main__":
    unittest.main()
