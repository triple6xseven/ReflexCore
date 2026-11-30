"""Retrospective counterfactual using complete attempts for both profiles and the same frozen cases."""
import argparse
from collections import Counter
import json
from pathlib import Path
import statistics
import time
from cost import observations


def keyed(path):
    counts=Counter()
    result={}
    for row in observations(path):
        key=(row["case"],counts[row["case"]])
        counts[row["case"]]+=1
        result[key]=row
    return result


def compare(small,large,fits):
    profiles=[keyed(small),keyed(large)]
    keys=sorted(profiles[0].keys() & profiles[1].keys())
    median=[]
    for i,profile in enumerate(profiles):
        if any(profile[k]["model_digest"]!=fits[i]["digest"] for k in keys):
            raise ValueError("archive/fit identity mismatch")
        median.append(statistics.median(profile[k]["wall_ms"] for k in keys if k[0].startswith("hold-")))
    test=[k for k in keys if k[0].startswith(("check-","final-"))]
    result={}
    for policy in ("small","large","median","ridge","explicit-cascade"):
        wall=[]
        correct=covered=calls=0
        for key in test:
            pair=[p[key] for p in profiles]
            if pair[0]["expected"]!=pair[1]["expected"] or pair[0]["request_bytes"]!=pair[1]["request_bytes"]:
                raise ValueError("incomparable requests")
            begin=time.perf_counter_ns()
            if policy=="median":
                choice=min(range(2),key=median.__getitem__)
            elif policy=="ridge":
                x=(pair[0]["request_bytes"]-1500)/100
                choice=min(range(2),key=lambda i: fits[i]["fit"][0]+fits[i]["fit"][1]*x)
            else:
                choice=int(policy=="large")
            if policy=="explicit-cascade" and pair[0]["choice"] not in ("inspect","copy"):
                choice=1
                calls+=1
                charged=pair[0]["wall_ms"]
            else:
                charged=0
            selected=pair[choice]
            wall.append(charged+selected["wall_ms"]+(time.perf_counter_ns()-begin)/1e6)
            calls+=1
            correct+=selected["semantic_ok"]
            covered+=selected["choice"] in ("inspect","copy")
        result[policy]=dict(n=len(test),distinct=len(set(k[0] for k in test)),correct=correct,
                            proposed=covered,calls=calls,mean_wall_ms=statistics.mean(wall))
    return result


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("small",type=Path)
    parser.add_argument("large",type=Path)
    parser.add_argument("fit",type=Path)
    args=parser.parse_args()
    print(json.dumps(compare(args.small,args.large,json.loads(args.fit.read_text(encoding="utf-8-sig"))["profiles"])))
