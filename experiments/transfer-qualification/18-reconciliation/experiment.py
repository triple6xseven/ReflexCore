import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import reconcile as r

SCRIPT = Path(r.__file__).resolve()

def cli(command, root, manifest, phase=None):
    cmd = [sys.executable, str(SCRIPT), command, str(root), str(manifest)]
    if phase:
        cmd.append(phase)
    return subprocess.run(cmd, check=False, capture_output=True, text=True, timeout=15)

def fixture(parent, adapter, namespace):
    root, manifest = parent / "root", parent / "grant.json"
    m = r.create(root, adapter, namespace)
    manifest.write_text(r.canonical(m))
    return root, manifest, m

def snapshot(root):
    # Domain evidence, excluding SQLite ephemeral SHM bookkeeping.
    with r.closing(r.connect(root, True)) as c, c:
        data = tuple(tuple(c.execute("SELECT * FROM " + table).fetchall()) for table in ("reservation","effect","receipt","authority"))
    p = root / "effect.bin"
    return data, (r.file_evidence(root) if p.exists() else None)

def panel():
    rows = []
    for adapter in r.ADAPTERS:
        for phase in r.PHASES:
            for repeat in range(4):
                with tempfile.TemporaryDirectory() as d:
                    root, manifest, m = fixture(Path(d), adapter, f"{adapter}-{phase}-{repeat}")
                    proc = cli("act", root, manifest, phase)
                    assert proc.returncode == (0 if phase == "normal" else 73), proc.stderr
                    before = snapshot(root)
                    a = cli("inspect", root, manifest)
                    b = cli("inspect", root, manifest)
                    assert a.returncode == b.returncode == 0
                    status = a.stdout.strip()
                    assert status == b.stdout.strip()
                    assert before == snapshot(root)
                    if phase in ("after_commit","normal"):
                        expected = "Verified"
                    elif phase == "before_reserve":
                        expected = "NotStarted"
                    elif adapter == "atomic":
                        expected = "NoCommittedEffect"
                    else:
                        expected = "Unknown"
                    assert status == expected, (adapter,phase,status)
                    rows.append(dict(adapter=adapter, phase=phase, repeat=repeat, status=status, exit=proc.returncode,
                                     weak_bytes_only=r.bytes_only(root,m), effects=len(before[0][1]) if adapter=="atomic" else int(before[1] is not None),
                                     receipts=len(before[0][2]), no_mutation=True))
    counts = {a: dict(Counter(x["status"] for x in rows if x["adapter"] == a)) for a in r.ADAPTERS}
    return dict(base="f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de", source_sha=r.VERSION,
                real_crashes=sum(x["exit"]==73 for x in rows), counts=counts, rows=rows,
                weak_unverified=sum(x["weak_bytes_only"] and x["status"]!="Verified" for x in rows))
if __name__ == "__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--out",type=Path,required=True)
    a=p.parse_args()
    a.out.write_text(json.dumps(panel(),sort_keys=True,indent=2)+"\n")
