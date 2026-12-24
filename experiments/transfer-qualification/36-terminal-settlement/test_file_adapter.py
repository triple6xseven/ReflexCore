"""Small fixed negative-seed engineering fixtures, distinct from study cohorts."""
import copy
import json
import unittest
from file_adapter import NAMES, open_case


def case(seed=-2, h=2, split="test"):
    fs = [{"kind": k, "hint": 2, "cost": 1} for k in range(3 if split=="test" else 2)]
    route = {"hint": 2, "coherence": h, "facts": fs}
    return dict(domain="file", id="engineering-fixture", split=split, seed=seed,
                routes=[route, copy.deepcopy(route)])


class FileTests(unittest.TestCase):
    def all_t(self,a, route=0):
        self.assertEqual([a.query(route,j) for j in range(3)], ["T"]*3)

    def test_terminal_requires_observed_all_t_in_one_route(self):
        with open_case(case()) as a:
            for j in (0,0,1): self.assertEqual(a.query(0,j),"T")
            with self.assertRaises(RuntimeError): a.verify(0)
            a.query(1,2)
            with self.assertRaises(RuntimeError): a.verify(0)
            self.assertEqual(a.query(0,2),"T")
            self.assertEqual(a.verify(0),"T")

    def test_no_hint_is_a_terminal_oracle(self):
        for h, data in enumerate([(-32,-2,-8),(-11,-2,-23),(-2,-3,-28)]):
            for seed,expected in zip(data,("T","F","U")):
                with self.subTest(h=h,seed=seed),open_case(case(seed,h)) as a:
                    self.all_t(a)
                    self.assertEqual(a.verify(0),expected)

    def test_local_bytes_independent_of_coherence(self):
        def read(h):
            with open_case(case(-2,h)) as a:
                self.all_t(a)
                local=(a._root/"0"/"view")
                return {p.name:p.read_bytes() for p in local.iterdir()},a.verify(0)
        first,x=read(0);second,y=read(2)
        self.assertEqual(first,second)
        self.assertEqual((x,y),("F","T"))

    def test_destination_verifier_does_not_replace_local_read(self):
        with open_case(case()) as a:
            self.all_t(a)
            dest=a._root/"0"/"applied"
            (dest/NAMES[2]).write_bytes(b"damaged")
            self.assertEqual(a.verify(0),"F")
            self.assertEqual(a.query(0,2),"T")
            (dest/NAMES[2]).unlink()
            self.assertEqual(a.verify(0),"U")

    def test_mixed_epoch_is_distinct_from_missing_seal(self):
        with open_case(case()) as a:
            self.all_t(a)
            seal=a._root/"0"/"applied"/"commit.json"
            s=json.loads(seal.read_bytes())
            s["stamps"]["2"]-=1
            seal.write_text(json.dumps(s))
            self.assertEqual(a.verify(0),"F")
            seal.write_bytes(b"truncated")
            self.assertEqual(a.verify(0),"U")

    def test_negative_recheck_revokes_local_eligibility(self):
        with open_case(case()) as a:
            self.all_t(a)
            local=a._root/"0"/"view"/NAMES[0]
            local.unlink()
            self.assertEqual(a.query(0,0),"U")
            with self.assertRaises(RuntimeError): a.verify(0)

    def test_cleanup_and_closed_guard(self):
        with open_case(case(split="train")) as a:
            root=a._root
            self.assertTrue(root.exists())
            with self.assertRaises(IndexError): a.query(0,2)
        self.assertFalse(root.exists())
        with self.assertRaises(RuntimeError): a.query(0,1)

    def test_bad_family_or_duplicate_kind_refused(self):
        for edit in ("width","kind","coherence"):
            c=case()
            if edit=="width": c["split"]="cal"
            elif edit=="kind": c["routes"][0]["facts"][1]["kind"]=0
            else: c["routes"][1]["coherence"]=True
            with self.assertRaises(ValueError),open_case(c): pass


if __name__=="__main__":
    unittest.main()
