"""Apply the predeclared common evidence gate, without using any outcome to select cases."""
import argparse
import json
from pathlib import Path


def main(inp,out):
    base=[json.loads(line) for line in (inp/"rows.jsonl").read_text().splitlines()]
    history=[json.loads(line) for line in (inp/"witness.jsonl").read_text().splitlines()]
    assert len(base)==len(history)==320
    out.mkdir(parents=True,exist_ok=True)
    with (out/"rows.jsonl").open("w",encoding="ascii",newline="\n") as f:
        for i,(r,h) in enumerate(zip(base,history)):
            assert r["id"]==h["id"]==f"file:{i}"
            # Neither arm is inspected to decide admissibility.
            common = h["authority"]=="admitted" and h["history"][-1][1] is not None
            if not common:
                # The gated candidate uses exactly the measured continue arm, not a fictional free read.
                # Preserve all actually paid baseline costs, including failed source probes.
                r["refresh_cost"]=r["baseline_cost"]
                r["refresh_completed"]=r["baseline_completed"]
            r["admissible"]=common
            f.write(json.dumps(r,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n")


if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--in",dest="input",type=Path,required=True)
    ap.add_argument("--out",type=Path,required=True)
    p=ap.parse_args()
    main(p.input,p.out)
