"""Independent corpus audit: expected branch semantics from physical fixture declaration and receipts."""
import argparse
import hashlib
import json
from pathlib import Path

EXPECTED_PLANS=("abcd","abdc","bacd","badc","cdab","cdba","dcab","dcba","none")
def truth(fault):
    if fault=="valid": return "T"
    if fault in ("denied","duplicate","null"): return "U"
    if fault in ("stale","missing","wrong_identity","wrong_content"): return "F"
    raise AssertionError(fault)

def check(row,proof):
    assert row["id"]==proof["id"] and row["budget"]==proof["budget"]
    p=row["features"]; expected=[]
    for i,history in enumerate(proof["declared_history"]):
        expected.extend((proof["ages"][i]/20,history.count("T")/max(1,len(history)-history.count("U")),
                         history.count("U")/8,proof["workloads"][i]/24))
    assert p==expected and all(0<=v<=1 for v in p)
    assert all(type(c) is int and 1<=c<=3 for c in row["costs"])
    assert len(set(row["results"]))==9 and set(row["results"])==set(EXPECTED_PLANS)
    charges=dict(zip("abcd",row["costs"])); checks=0
    outcomes={q:truth(proof["faults"][i//2][i%2]) for i,q in enumerate("abcd")}
    for plan in EXPECTED_PLANS:
        result=row["results"][plan]; evidence=proof["plans"][plan]
        trace=[]; expenses=0; made=None
        if row["settled"]:
            status="settled_hint_verify"
        elif plan=="none":
            status="no_probe"
        else:
            status="exhausted"
            # Independent explicit bundle selection and prefix: both questions approved
            # and affordable initially; a non-true first answer prevents reading mate.
            for first,second in ((plan[0],plan[1]),(plan[2],plan[3])):
                i=0 if first in "ab" else 1
                if not row["eligible"][i] or expenses+charges[first]+charges[second]>row["budget"]:
                    continue
                trace.append(first); expenses+=charges[first]
                if outcomes[first]!="T": continue
                trace.append(second); expenses+=charges[second]
                if outcomes[second]!="T": continue
                if proof["existing"]!="none":
                    status="destination_occupied"
                else:
                    made=i; status="created"
                break
        assert expense_ok(expenses,row["budget"]) and expenses==result["cost"]
        assert trace==result["trace"]
        assert [(d["q"],d["status"],d["charged"]) for d in evidence["observed"]]==[
            (q,outcomes[q],charges[q]) for q in trace]
        assert evidence["stop"]==status and evidence["produced"]==made
        for obs in evidence["observed"]:
            want=proof["expected_sha"] if obs["status"]=="T" and obs["q"] in "ac" else None
            assert obs["payload_sha"]==want
        if proof["terminal_denied"]:
            assert evidence["terminal"]["rows"] is None
            assert result["completed"] is None and not result["verified"]
        else:
            assert result["verified"] is True
            want=(made is not None or proof["existing"]=="valid")
            assert result["completed"] is want
            actual=evidence["terminal"]["rows"]
            if made is None and proof["existing"]=="none":
                assert actual==[]
            else:
                digest=(proof["expected_sha"] if want else hashlib.sha256(b"invalid-conflicting-destination").hexdigest())
                assert actual==[[proof["fixture_goal"],proof["fixture_owner"],proof["generation"],digest,-1 if made is None else made]]
        checks+=1
    return checks

def expense_ok(x,b): return type(x) is int and 0<=x<=b

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data",type=Path,default=Path("data"))
    args=parser.parse_args()
    cases=[json.loads(l) for l in (args.data/"cases.jsonl").read_text().splitlines()]
    proofs=[json.loads(l) for l in (args.data/"receipts.jsonl").read_text().splitlines()]
    assert len(cases)==len(proofs)==400
    result={}
    verified=0; successful=0; total=0
    for i,(r,p) in enumerate(zip(cases,proofs)):
        seed=0x34D220261224+i//2
        assert r["id"]==f"sql:{seed}" and r["budget"]==(4,7)[i%2]
        split="train" if i//2<80 else "calibration" if i//2<120 else "eval"
        assert r["split"]==split
        if i%2:
            prior=cases[i-1]
            for k in ("id","split","features","costs","eligible","settled"):
                assert r[k]==prior[k]
            assert p["initial_file_sha256"]==proofs[i-1]["initial_file_sha256"]
        total+=check(r,p)
        verified+=sum(v["verified"] for v in r["results"].values())
        successful+=sum(v["completed"] is True for v in r["results"].values())
    result={"seed_count":200,"case_budget_rows":400,"plan_receipts":total,
            "verified_plan_receipts":verified,"unknown_plan_receipts":total-verified,
            "completed_plan_receipts":successful}
    for split in ("train","calibration","eval"):
        result[split]={}
        for budget in (4,7):
            panel=[r for r in cases if r["split"]==split and r["budget"]==budget]
            known=[r for r in panel if r["results"]["none"]["verified"]]
            result[split][str(budget)]={"rows":len(panel),"verified_rows":len(known),
                "unknown_rows":len(panel)-len(known),
                "settled_hints":sum(r["settled"] for r in panel),
                "both_eligible":sum(all(r["eligible"]) for r in panel),
                "any_completed_known":sum(any(a["completed"] for a in r["results"].values()) for r in known)}
    print(json.dumps(result,sort_keys=True,indent=2))

if __name__=="__main__":
    main()
