"""Refuse stale source or unexpected patch paths. Check only, never modify checkout."""
import hashlib, json, subprocess, sys
from pathlib import Path
here=Path(__file__).resolve().parent
m=json.loads((here/'fresh-manifest.json').read_text())
root=Path(sys.argv[1]).resolve()
def git(*args):
    return subprocess.check_output(['git',*args],cwd=root).decode().strip()
def require(test,reason):
    if not test: raise SystemExit(reason)
require(git('rev-parse','HEAD')==m['base'],'Stale revision: fetch and requalify')
for label, filename, digest in [
    ('witness_paths','terminal-witness-and-coverage.patch','witness_patch_sha256'),
    ('thumbnail_paths','thumbnail-wire-only.patch','thumbnail_patch_sha256')]:
    p=here/filename;b=p.read_bytes()
    require(hashlib.sha256(b).hexdigest()==m[digest],'Patch content mismatch')
    paths=[]
    for line in b.decode().splitlines():
        if line.startswith('diff --git a/'):
            old,new=line.removeprefix('diff --git a/').split(' b/',1)
            require(old==new,'Renamed path')
            paths.append(old)
    require(len(paths)==len(set(paths)) and set(paths)==set(m[label]),'Patch paths mismatch')
    for path, hashes in m[label].items():
        mode=git('ls-tree','HEAD',path).split()[0]
        require(mode=='100644' and (root/path).is_file() and not (root/path).is_symlink(),'Unexpected source mode')
        require(git('hash-object',path)==hashes['before_blob'],'Source bytes changed: '+path)
    git('apply','--check',str(p))
print('PASS: exact main, paths, input blobs and both independent patch checks.')
