"""Reproduce the two trace-provenance counterexamples. Pass the pinned #396
handoff-control binary (scripted model / POSIX pins, NOT a native Windows run).
No real user data; no retained paths, process IDs, or file digests.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()

def run_at(root, scenario, contents):
    root.mkdir()
    for name, value in contents.items():
        (root/name).write_bytes(value)
    env = dict(os.environ, FIXTURE=str(root), CASE=scenario)
    return json.loads(subprocess.run(
        [exe],env=env,capture_output=True,check=True,timeout=10).stdout)

def reopen_groups(root):
    by_content = {}
    for f in sorted(root.iterdir()):
        raw = f.read_bytes()
        if raw:
            by_content.setdefault(raw, []).append(f.name)
    return sorted(names for names in by_content.values() if len(names) >= 2)

def require(condition):
    if not condition:
        raise ValueError("unexpected control result")

with tempfile.TemporaryDirectory(prefix='scope-control-') as td:
    results=[]
    for i, middle in enumerate([(b'alpha!', b'other!'),(b'other!', b'alpha!')]):
        root=Path(td)/str(i)
        receipt=run_at(root,'duplicates',{
            'a.bin':b'alpha!','b.bin':middle[0],'c.bin':middle[1],
            'largest.bin':b'longer payload',
        })
        groups=reopen_groups(root)
        require(receipt['results'][0]['groups']==groups and len(groups)==1)
        results.append((receipt['decision_trace'],groups))
    require(results[0][0]==results[1][0] and results[0][1]!=results[1][1])
    root=Path(td)/'superseded'
    contents={'a.bin':b'first!','b.bin':b'','empty.bin':b'','largest.bin':b'larger payload'}
    # Mutation in the fixture transport writes b.bin after the second proposal.
    before=sorted([[name] for name,body in contents.items() if not body])
    receipt=run_at(root,'after_verified',contents)
    after=sorted([[f.name] for f in root.iterdir() if not f.read_bytes()])
    trace=receipt['decision_trace']
    require([x['outcome'] for x in trace]==['verified','superseded','verified','verified'])
    require([x['generation'] for x in trace]==[1,1,2,2])
    require(len(before)==2 and len(after)==1 and receipt['results'][0]['groups']==after)
    require(trace[0]['result_groups']==len(before) and trace[2]['result_groups']==len(after))
    print(json.dumps({'cross_run_whole_trace_collision':True,'physical_terminal_groups_differ':True,
          'changed_generations':2,'decision_attempts':len(trace),'verified_dispatches':3,
          'final_generation_findings':2,'first_generation_empty_count':len(before),
          'final_generation_empty_count':len(after),'native_windows':False,'learned_choice':False}))
