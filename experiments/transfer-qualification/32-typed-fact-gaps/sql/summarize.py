"""Summarize deterministic counters and separate observed host timings."""
import argparse
import json
import statistics
from pathlib import Path

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data",type=Path,default=Path("data"))
    args=parser.parse_args()
    cases=[json.loads(l) for l in (args.data/"cases.jsonl").read_text().splitlines()]
    timings={r["id"]:r for r in map(json.loads,(args.data/"timings.jsonl").read_text().splitlines())}
    result={}
    for scenario in sorted({r["scenario"] for r in cases}):
        rows=[r for r in cases if r["scenario"]==scenario]
        def summarize(route):
            medians=[statistics.median(timings[r["id"]][route+"_ns"])/1000 for r in rows if timings[r["id"]][route+"_ns"]]
            return {"fact_rows":sum(r[route]["fact_rows"] for r in rows),
                    "queries":sum(r[route]["queries"] for r in rows),
                    "vm_steps":sum(r[route]["vm_steps"] for r in rows),
                    "median_of_case_median_us":statistics.median(medians) if medians else None}
        result[scenario]={"n":len(rows),"full":summarize("full"),"targeted":summarize("targeted")}
    print(json.dumps(result,sort_keys=True,indent=2))

if __name__=="__main__":
    main()
