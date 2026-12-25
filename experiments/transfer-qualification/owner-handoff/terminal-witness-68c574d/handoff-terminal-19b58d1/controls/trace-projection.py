"""Independent physical probe of the duplicate-only receipt projection (not a Rust run)."""
from itertools import product,combinations
from tempfile import TemporaryDirectory
from pathlib import Path
import subprocess
import json
from collections import defaultdict
pin='399a63f58a4c68803ca2b77f46421e564457b35e'
assert subprocess.check_output(['git','hash-object','src/handoff/owned_agent/inspection.rs'],text=True).strip()==pin
src=Path('src/handoff/owned_agent/inspection.rs').read_text()
fields=['"ordinal":decisions','"generation":generation','"files":files.len()', '"observations_used":findings.len()','"eligible_tools":pending','"source":source','row["result_groups"] = json!(result.groups.len());','row["outcome"] = json!("verified");','findings.push(result);']
assert all(x in src for x in fields)
def groups(vals):
    buckets=defaultdict(list)
    for i,b in enumerate(vals): buckets[b].append(i)
    return tuple(tuple(p) for p in buckets.values() if len(p)>1)
def ambiguous(n):
    alternatives=defaultdict(set)
    for vals in product(range(n),repeat=n):
        g=groups(vals); alternatives[len(g)].add(g)
    return any(len(v)>1 for v in alternatives.values())
assert [ambiguous(i) for i in [1,2,3]]==[False,False,True]
with TemporaryDirectory() as d:
    # All filenames, lengths and timestamps in A and B are identical.
    import os
    reports=[]
    for run,data in zip(['A','B'],[(b'a',b'a',b'b'),(b'a',b'b',b'a')]):
        root=Path(d)/run; root.mkdir()
        for name,val in zip('xyz', data):
            p=root/name; p.write_bytes(val); os.utime(p, ns=(1700000000000000000,)*2)
        paths=sorted(root.iterdir(),key=lambda x:x.name)
        gs=tuple(tuple(paths[i].name for i in g) for g in groups([p.read_bytes() for p in paths]))
        # In a forced duplicate-only goal skill/tool/eligibility are constant. All variable fields mirror candidate trace.
        row=(1,1,len(paths),0,('duplicates',),'deterministic','duplicates','duplicates',len(gs),'verified')
        reports.append((row,gs))
    assert reports[0][0]==reports[1][0] and reports[0][1]!=reports[1][1]
    print(json.dumps({'blob':pin,'equal_trace_projection':True,'A':reports[0][1],'B':reports[1][1],'minimal_same_names_lengths_count':3}))
