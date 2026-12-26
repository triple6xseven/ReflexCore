"""Read-only preflight against exact owner checkout; never applies the proposal."""
import hashlib,json,subprocess,sys
from pathlib import Path
here=Path(__file__).resolve().parent
root=Path(sys.argv[1]).resolve()
m=json.loads((here/'manifest.json').read_text())
def git(*a):
    return subprocess.check_output(['git',*a],cwd=root).decode().strip()
def require(test,reason):
    if not test: raise SystemExit(reason)
require(git('rev-parse','HEAD')==m['base'],'Stale revision: refresh and requalify')
p=here/'handoff-terminal.patch';b=p.read_bytes()
require(hashlib.sha256(b).hexdigest()==m['patch_sha256'],'Patch hash mismatch')
paths=[]
for line in b.decode().splitlines():
    if line.startswith('diff --git a/'):
        a,z=line.removeprefix('diff --git a/').split(' b/',1)
        require(a==z,'Renamed path');paths.append(a)
require(len(paths)==len(set(paths)) and set(paths)==set(m['paths']),'Patch paths mismatch')
for path,blob in m['dependencies'].items():
    f=root/path
    require(all(not q.is_symlink() for q in [f,*[x for x in f.parents if x!=root and root in x.parents]]),'Symlink: '+path)
    require(f.is_file() and git('ls-tree','HEAD',path).split()[0]=='100644','Source mode: '+path)
    require(git('hash-object',path)==blob,'Source bytes changed: '+path)
git('apply','--check',str(p))
print('PASS: exact revision, dependency blobs, source modes and patch paths. No changes written.')
