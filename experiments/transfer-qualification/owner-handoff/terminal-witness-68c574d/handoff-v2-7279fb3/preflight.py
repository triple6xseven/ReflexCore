"""Refuse stale input, validate patch content and paths; no writes to checkout."""
from pathlib import Path
import json,sys,subprocess,hashlib
here=Path(__file__).resolve().parent; root=Path(sys.argv[1]).resolve(); m=json.loads((here/'manifest.json').read_text())
def git(*a):return subprocess.check_output(['git',*a],cwd=root).decode().strip()
def require(test,reason):
    if not test:raise SystemExit(reason)
require(git('rev-parse','HEAD')==m['base'],'Stale revision: refresh and requalify')
p=here/'handoff-v2.patch';b=p.read_bytes()
require(hashlib.sha256(b).hexdigest()==m['patch_sha256'],'Patch hash mismatch')
paths=[]
for line in b.decode().splitlines():
    if line.startswith('diff --git a/'):
        a,z=line.removeprefix('diff --git a/').split(' b/',1);require(a==z,'Renamed path');paths.append(a)
require(len(paths)==len(set(paths)) and set(paths)==set(m['paths']),'Patch paths mismatch')
for path,row in m['paths'].items():
    require(git('ls-tree','HEAD',path).split()[0]=='100644' and (root/path).is_file() and not (root/path).is_symlink(),'Unexpected source mode')
    require(git('hash-object',path)==row['before_blob'],'Source bytes changed: '+path)
git('apply','--check',str(p))
print('PASS: exact revision, patch input blobs, and paths. No changes written.')
