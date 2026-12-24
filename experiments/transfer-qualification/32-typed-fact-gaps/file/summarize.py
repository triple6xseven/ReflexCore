"""Recompute exact logical counts from all matched receipts."""
import collections
import json
import math
import statistics
from pathlib import Path

ROOT=Path(__file__).absolute().parent


def read(name):
    return [json.loads(k) for k in (ROOT/name).read_text().splitlines()]


def summarize():
    rows=read("proof/rows.jsonl"); fair=read("fair/rows.jsonl"); wall=read("proof/wall.jsonl")
    assert len(rows)==len(fair)==len(wall)==288
    groups={}
    for mode in ("exact_path","identity_exists","unique_path","all"):
        t=[]
        for r,q,w in zip(rows,fair,wall):
            assert r["id"]==q["id"]==w["id"]
            assert r["expected"]==q["expected"]
            assert r["full"]["answer"]==r["targeted"]["answer"]==q["scan_first"]["answer"]==r["expected"]["answer"]
            if mode=="all" or r["mode"]==mode:
                t.append((r,q,w))
        counts={}
        for arm in ("full","scan_first","targeted"):
            p=1 if arm=="scan_first" else 0
            counts[arm]={k:sum(z[p][arm]["counters"][k] for z in t) for k in t[0][p][arm]["counters"]}
        timing={}
        for arm in ("full","targeted"):
            vals=sorted(w[arm+"_ns"] for _,_,w in t)
            timing[arm]=dict(p50_ns=statistics.median(vals),p95_ns=vals[math.ceil(.95*len(vals))-1])
        groups[mode]=dict(cases=len(t),
             answer_histogram=dict(collections.Counter(r["expected"]["answer"]["status"] for r,_,_ in t)),
             no_read_wrong=sum(r["no_read_answer"]!=r["expected"]["answer"] for r,_,_ in t),
             counters=counts, wall=timing,
             targeted_zero_listing=sum(r["targeted"]["counters"]["list_attempts"]==0 for r,_,_ in t),
             targeted_bytes_vs_fair=dict(cheaper=sum(r["targeted"]["counters"]["bytes_read"]<q["scan_first"]["counters"]["bytes_read"] for r,q,_ in t),
                                         equal=sum(r["targeted"]["counters"]["bytes_read"]==q["scan_first"]["counters"]["bytes_read"] for r,q,_ in t),
                                         dearer=sum(r["targeted"]["counters"]["bytes_read"]>q["scan_first"]["counters"]["bytes_read"] for r,q,_ in t)))
    return groups


if __name__=="__main__":
    print(json.dumps(summarize(),sort_keys=True,indent=2))
