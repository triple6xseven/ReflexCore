"""Reproduce the recommended owner patch stack in a NEW isolated archive.

No branch, worktree, remote, build, install or user files are changed.
Requires the pinned source commit in a local repository and Python/Git.
"""
from pathlib import Path
import argparse, hashlib, json, subprocess, re
HERE=Path(__file__).resolve().parent
def sha(data): return hashlib.sha256(data).hexdigest()
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--repo",type=Path,required=True)
    parser.add_argument("--out",type=Path,required=True)
    args=parser.parse_args()
    repo=args.repo.resolve();out=args.out.resolve()
    manifest=json.loads((HERE/"series.json").read_text())
    root=HERE.parent
    if out.exists():raise SystemExit("Choose a new, non-existing output folder.")
    base=manifest["base"]
    for entry in manifest["patches"]:
        raw=(root/entry["path"]).read_bytes()
        if sha(raw)!=entry["sha256"]:raise SystemExit("Patch changed: "+entry["path"])
        actual=[x.decode() for x in re.findall(rb'^\+\+\+ b/([^\r\n]+)',raw,re.M)]
        if actual!=entry["paths"]:raise SystemExit("Unexpected patch paths")
    if subprocess.check_output(["git","-C",str(repo),"rev-parse",base+"^{commit}"],text=True).strip()!=base:
        raise SystemExit("Pinned source unavailable")
    out.mkdir(parents=True,exist_ok=False)
    archive=subprocess.Popen(["git","-C",str(repo),"archive",base],stdout=subprocess.PIPE)
    try: subprocess.run(["tar","-x","-C",str(out)],stdin=archive.stdout,check=True)
    finally:
        archive.stdout.close()
        if archive.wait()!=0:raise SystemExit("Archive failed")
    for path,entry in manifest["files"].items():
        if sha((out/path).read_bytes())!=entry["before_sha256"]:raise SystemExit("Source changed: "+path)
    for entry in manifest["patches"]:
        p=root/entry["path"]
        subprocess.run(["git","apply","--check",str(p)],cwd=out,check=True)
        subprocess.run(["git","apply",str(p)],cwd=out,check=True)
    for path,entry in manifest["files"].items():
        if sha((out/path).read_bytes())!=entry["after_sha256"]:raise SystemExit("Result changed: "+path)
    print(f"Verified {len(manifest['patches'])} patches, {len(manifest['files'])} source files in new archive")
if __name__=="__main__":main()
