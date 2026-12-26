"""Read-only inspection projection, not a Rust execution or a training adapter."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json

def run(root, n, pad):
    root.mkdir()
    for name in ('a', 'b'):
        (root/name).write_bytes(bytes([pad])*n)
    files = sorted(root.iterdir())
    data_read = 0
    buffers = []
    for f in files:
        chunks = []
        with f.open('rb') as io:
            while block := io.read(32768):
                data_read += len(block)
                chunks.append(block)
        buffers.append(b''.join(chunks))
    assert buffers[0] == buffers[1]
    tools = ['find_duplicate_content','find_largest']
    largest = max(f.stat().st_size for f in files)
    findings = [(tools[0], [[f.name for f in files]]), (tools[1], [[f.name] for f in files if f.stat().st_size == largest])]
    trace = [(1,1,len(files),0,tools,'local_model',tools[0],1,'verified'),(2,1,len(files),1,tools[1:],'deterministic',tools[1],len(findings[1][1]),'verified')]
    return (trace, findings), data_read

with TemporaryDirectory() as tmp:
    small, s = run(Path(tmp)/'small',1,65)
    large, l = run(Path(tmp)/'large',1<<20,66)
    assert small == large and (s,l)==(2,2097152)
    print(json.dumps({'cases':2,'decision_trace_projection_equal':small[0]==large[0], 'all_finding_names_groups_equal':small[1]==large[1], 'actual_content_bytes_read':[s,l], 'ratio':l//s,'unique_first_choices':len({small[0][0][4][0],large[0][0][4][0]})},sort_keys=True))
