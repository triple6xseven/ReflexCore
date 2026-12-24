"""Independent contract replay of the archived panel and adversarial physical fixtures."""
import collections
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import file_bundle as f

ROOT=Path(__file__).absolute().parent


def read(name):
    return [json.loads(k) for k in (ROOT/name).read_text().splitlines()]


def independently_replay(row,plan,predicates,available):
    trace=[]; chosen=None; remaining=row["budget"]; qcost=dict(zip("abcd",row["costs"]))
    if plan!="none" and not row["settled"]:
        # At each complete bundle boundary, reserve capacity before reading either atom.
        order=(plan[0:2],plan[2:4])
        for pair in order:
            bi=int(pair[0] in "cd")
            if not row["eligible"][bi] or qcost[pair[0]]+qcost[pair[1]]>remaining:
                continue
            prefix=[pair[0]]
            if predicates[pair[0]]=="T":
                prefix.append(pair[1])
            remaining-=sum(qcost[q] for q in prefix)
            trace+=prefix
            if len(prefix)==2 and predicates[pair[1]]=="T":
                chosen="AB" if bi==0 else "CD"
                break
    completed=(row["settled"] or chosen is not None) if available else None
    return dict(completed=completed,cost=row["budget"]-remaining,trace=trace,verified=available),chosen


def fixture(values, costs=(1,1,1,1), eligible=(True,True), settled=False, available=True):
    s=f.current_spec(3)
    s["descriptor"]["costs"]=list(costs)
    s["descriptor"]["eligible"]=list(eligible)
    s["descriptor"]["settled"]=settled
    s["terminal_available"]=available
    s["predicates"]=dict(zip("abcd",values))
    s["changes"]={q:("wrong_bytes" if q in "ac" else "wrong_owner") if v=="F" else "correct" for q,v in s["predicates"].items()}
    return s


class BundleTests(unittest.TestCase):
    def one(self,values,**kwargs):
        s=fixture(values,**kwargs)
        with tempfile.TemporaryDirectory() as root:
            a,b=f.run_case(3,Path(root),spec=s)
        return a,b

    def test_reserve_full_pair_before_read(self):
        a,b=self.one("TTTT",costs=(2,3,2,2))
        r=a[0]["results"]["abcd"]
        self.assertEqual(r,dict(completed=True,cost=4,trace=["c","d"],verified=True))

    def test_first_fail_charged_and_fallback_permitted(self):
        a,b=self.one("FTTT",costs=(1,2,1,2))
        self.assertEqual(a[0]["results"]["abcd"],dict(completed=True,cost=4,trace=["a","c","d"],verified=True))
        self.assertEqual(b[0]["proof"]["abcd"]["reads"],[["a","F"],["c","T"],["d","T"]])

    def test_first_true_second_failed_budget_may_not_fit_fallback(self):
        a,b=self.one("TFTT",costs=(1,2,1,2))
        self.assertEqual(a[0]["results"]["abcd"],dict(completed=False,cost=3,trace=["a","b"],verified=True))
        self.assertEqual(a[1]["results"]["abcd"],dict(completed=True,cost=6,trace=list("abcd"),verified=True))

    def test_no_cross_bundle_splice(self):
        a,b=self.one("TFFT")
        for r in a:
            self.assertTrue(all(v["completed"] is False for v in r["results"].values()))
        self.assertEqual(a[0]["results"]["abcd"]["trace"],["a","b","c"])

    def test_unknown_first_no_second_and_cost_included(self):
        a,b=self.one("UTTT",costs=(2,1,1,1))
        self.assertEqual(a[0]["results"]["abcd"],dict(completed=True,cost=4,trace=["a","c","d"],verified=True))

    def test_wrong_owner_and_cross_bundle_receipt_physical(self):
        s=fixture("TFTT")
        for mutate in ["wrong_owner","wrong_bundle","wrong_source","wrong_generation","wrong_sha","pending","missing"]:
            s["changes"]["b"]=mutate
            with tempfile.TemporaryDirectory() as d:
                r,w,truth=f.execute(Path(d)/"case",s,4,"bacd")
            self.assertEqual(w["reads"][0],["b","F"])
            self.assertEqual(w["selected_bundle"],"CD")
            self.assertEqual(truth["b"],"F")

    def test_denied_pair_not_inspected(self):
        a,b=self.one("TTTT",eligible=(False,True))
        self.assertEqual(a[0]["results"]["abcd"]["trace"],["c","d"])
        self.assertEqual(a[1]["results"]["abcd"]["trace"],["c","d"])

    def test_settled_zero_question_cost_with_fresh_terminal_readback(self):
        for available in (True,False):
            a,b=self.one("FFFF",eligible=(False,False),settled=True,available=available)
            for x in a:
                for r in x["results"].values():
                    self.assertEqual(r,dict(completed=True if available else None,cost=0,trace=[],verified=available))

    def test_terminal_unavailable_keeps_completed_null(self):
        a,b=self.one("TTTT",available=False)
        self.assertTrue(all(r["completed"] is None and not r["verified"] for x in a for r in x["results"].values()))
        self.assertTrue(all(x["output_sha"] is None for w in b for x in w["proof"].values()))

    def test_exclusive_destination_no_overwrite(self):
        s=fixture("TTTT")
        init=f.instantiate
        def add_unexpected(root,spec):
            x=init(root,spec)
            (root/"output.bin").write_bytes(b"occupied")
            return x
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)/"case"
            with patch.object(f,"instantiate",add_unexpected):
                with self.assertRaises(FileExistsError): f.execute(root,s,4,"abcd")
            self.assertEqual((root/"output.bin").read_bytes(),b"occupied")

    def test_physical_order_invariance(self):
        for i in [3,67,103,158,199]:
            with tempfile.TemporaryDirectory() as d:
                root=Path(d)
                a=f.run_case(i,root/"normal")
                b=f.run_case(i,root/"reverse",order=tuple(reversed(f.PLANS)))
                self.assertEqual(a,b)

    def test_archive_independent_replay_all_3600(self):
        rows=read("proof/rows.jsonl"); ws=read("proof/witness.jsonl")
        self.assertEqual(len(rows),400); self.assertEqual(len(ws),400)
        by=collections.defaultdict(list)
        for row,w in zip(rows,ws):
            self.assertEqual(row["id"],w["id"]); self.assertEqual(row["budget"],w["budget"])
            i=int(row["id"].split(":")[-1]); self.assertEqual(w["seed"],f.NAMESPACE+i)
            self.assertEqual(row["split"],"train" if i<80 else "calibration" if i<120 else "eval")
            d=w["descriptor"]; expected_features=[]
            for age,work,h in zip(d["ages"],d["workloads"],d["prior_histories"]):
                observed=sum(v!="U" for v in h)
                expected_features.extend([age/16, h.count("T")/observed if observed else 0,h.count("U")/8,work/16])
            self.assertEqual(row["features"],expected_features)
            self.assertTrue(all(0<=v<=1 for v in row["features"]))
            for label in ("eligible","costs","settled"):
                self.assertEqual(row[label],d[label])
            self.assertEqual(set(row["results"]),set(f.PLANS)); p=w["laboratory_predicates"]
            fps={v["initial_state_sha"] for v in w["proof"].values()}
            avail={v["terminal_available"] for v in w["proof"].values()}
            self.assertEqual(len(fps),1); self.assertEqual(len(avail),1)
            terminal_available=next(iter(avail))
            by[row["id"]].append((row["budget"],row["features"],row["costs"],row["eligible"],row["settled"],p,next(iter(fps)),terminal_available))
            for plan,r in row["results"].items():
                actual,chosen=independently_replay(row,plan,p,terminal_available)
                self.assertEqual(r,actual,(row["id"],row["budget"],plan))
                proof=w["proof"][plan]
                self.assertEqual(proof["selected_bundle"],chosen)
                self.assertEqual(proof["reads"],[[q,p[q]] for q in actual["trace"]])
                self.assertEqual(proof["output_sha"],d["expected_sha"] if actual["completed"] is True else None)
        self.assertEqual(len(by),200)
        for episode in by.values():
            self.assertEqual({x[0] for x in episode},{4,7})
            self.assertEqual(episode[0][1:],episode[1][1:])
        self.assertEqual(len({episode[0][-2] for episode in by.values()}),200)


if __name__=="__main__":
    unittest.main()
