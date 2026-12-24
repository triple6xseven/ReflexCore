"""Independent report reconciliation (no adapter calls, no policy tuning)."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import math
from collections import Counter

ARMS=("manifest_only","static_scan","static_prior_scan","rewrite_all_postcheck",
      "rewrite_all_finalcheck","revalidate_replan")
SCANS={"static_scan","static_prior_scan","revalidate_replan"}


def reconcile(manifest:Path, report:Path):
    raw=manifest.read_bytes()
    cases={c["id"]:c for c in json.loads(raw)}
    result=json.loads(report.read_bytes())
    assert result["manifest_sha256"]==sha256(raw).hexdigest()
    assert len(cases)==192
    rows=result["records"]
    assert len(rows)==len(cases)*len(ARMS)==1152
    assert {(r["id"],r["arm"]) for r in rows}=={(c,a) for c in cases for a in ARMS}
    statuses=Counter()
    for r in rows:
        c=cases[r["id"]]
        arm=r["arm"]
        expected_status=c["fault"] if c["fault"]!="None" else "Verified"
        assert r["status"]==expected_status,(r["id"],arm,r)
        statuses[(arm,r["status"])]+=1
        calls=r["calls"]
        assert calls[:2]==[["before_source",None],["before_current",None]]
        assert calls[-2:]==[["after_source",None],["after_current",None]]
        assert len(calls)==r["ticks"]<=16
        acts=calls[2:-2]
        writes=[i for name,i in acts if name=="repair"]
        assert writes==r["repair_order"]
        assert len(writes)==len(set(writes))==r["writes"]<=48
        assert all(type(i) is int and 0<=i<len(c["prior"]) for _,i in acts)
        assert r["source_unchanged"]
        if expected_status!="Verified":
            assert r["metrics"] is None and r["counts"] is None and r["utility"] is None
            assert len(acts)==(0 if expected_status=="Interrupted" else 1)
            continue
        assert r["details"] is None
        before=[a==b for a,b in zip(c["expected"],c["actual"])]
        assert before==c["current"]
        state=before.copy()
        probs=[]
        posts=[]
        noops=0
        changed=0
        for k,(name,i) in enumerate(acts):
            if name=="preprobe":
                assert arm in SCANS
                probs.append((i,state[i]))
            elif name=="repair":
                if arm in SCANS:
                    assert k>0 and acts[k-1]==["preprobe",i] and not state[i]
                if arm!="rewrite_all_finalcheck":
                    assert k+1<len(acts) and acts[k+1]==["postprobe",i]
                if arm=="manifest_only":
                    assert not c["prior"][i]
                noops+=int(state[i])
                changed+=int(not state[i])
                state[i]=True
            elif name=="postprobe":
                assert arm!="rewrite_all_finalcheck" and k>0 and acts[k-1]==["repair",i]
                posts.append((i,state[i]))
            else:
                raise AssertionError(name)
        assert len({i for i,_ in probs})==len(probs)
        assert [(a[1],a[2]) for a in r["log"] if a[0]=="preprobe"]==probs
        assert sorted([i,v] for i,v in posts)==r["post_verified"]
        assert r["stale"]==sum(v!=c["prior"][i] for i,v in probs)
        assert r["replans"]==int(arm=="revalidate_replan" and r["stale"]>0)
        assert noops==r["no_op_writes"]
        missing=before.count(False)
        left=state.count(False)
        assert r["diagnostic_actual_repaired"]==changed==missing-left
        assert r["diagnostic_actual_remaining"]==left
        assert r["counts"]=={"initially_incomplete":missing,"remaining_incomplete":left,"repaired":changed}
        metric=r["metrics"]
        assert metric=={"progress":changed/missing,"time":len(calls)/16,
                        "resource":len(writes)/48,"stopped":float(left>0)}
        assert math.isclose(r["utility"],metric["progress"]-(metric["time"]+metric["resource"])/4-metric["stopped"],abs_tol=1e-12)
        # Reconstruct the frozen order *only* for check, using fresh probe
        # truth as it was known in the transcript. No fitter or policy updates.
        if arm=="manifest_only":
            assert writes==[i for i,p in enumerate(c["prior"]) if not p][:6]
        if arm=="rewrite_all_finalcheck":
            assert writes==list(range(min(len(before),12)))
            assert not probs and not posts
        if arm=="rewrite_all_postcheck":
            assert writes==list(range(min(len(before),6)))
        if arm in SCANS:
            todo=list(range(len(before)))
            if arm!="static_scan":
                todo.sort(key=lambda i:(c["prior"][i],i))
            triggered=False
            for i,v in probs:
                assert i==todo.pop(0)
                if arm=="revalidate_replan" and not triggered and v!=c["prior"][i]:
                    triggered=True
                    todo.sort()
    for arm in ARMS:
        assert statuses[(arm,"Verified")]==168
        assert statuses[(arm,"Unknown")]==12
        assert statuses[(arm,"Interrupted")]==12
    print("RECONCILED 1152 rows, 1008 verified; 144 prescribed non-labels.")
    print("Exact manifest, action order, 16/48 bounds, unique repairs, four charged snapshots,")
    print("no-op/verified progress, stale triggers, utility and batch-prefix parity: PASS.")
    print("This reconciles records; actual execution readbacks are done by the pinned adapters/verifier.")


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("manifest",type=Path)
    p.add_argument("report",type=Path)
    a=p.parse_args()
    reconcile(a.manifest,a.report)
