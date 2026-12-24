"""Fair predicate-aware scan-first comparison; no foremost cache probe.

Use exact path directly, since known-name predicates never require enumeration.
For identity predicates, stop only with a decisive positive or ambiguity. No
negative or uniqueness conclusion without complete usable scoped observations.
"""
import argparse
import json
import tempfile
from pathlib import Path

import file_query as f


def generate(output):
    output.mkdir(parents=True,exist_ok=True)
    with (output/"rows.jsonl").open("w",encoding="ascii",newline="\n") as out, (output/"wall.jsonl").open("w",encoding="ascii",newline="\n") as wall:
        for i in range(f.CASES):
            s=f.spec_for(i)
            with tempfile.TemporaryDirectory(prefix="voi-file-query-fair-") as root:
                measured,expectation,ns=f.timed_branch(Path(root)/"scan_first",s,False,early_scan=True)
            out.write(f.wire(dict(id=f"file-query:{i}",scan_first=measured,expected=expectation))+"\n")
            wall.write(f.wire(dict(id=f"file-query:{i}",scan_first_ns=ns))+"\n")


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out",type=Path,required=True)
    generate(p.parse_args().out)
