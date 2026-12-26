"""Reproduce the two ordered owner handoffs in a new disposable archive."""
from pathlib import Path
import argparse, hashlib, json, os, re, shutil, subprocess, tarfile, tempfile

def sha(b): return hashlib.sha256(b).hexdigest()

def validate(raw, expected):
    old=re.findall(rb"^--- (.+?)\r?$",raw,re.M)
    new=re.findall(rb"^\+\+\+ (.+?)\r?$",raw,re.M)
    if old!=[b"a/"+p.encode() for p in expected] or new!=[b"b/"+p.encode() for p in expected]:
        raise ValueError("unexpected patch paths")

def snap(root):
    result={}
    for d,dirs,names in os.walk(root,followlinks=False):
        for name in sorted(dirs+names):
            p=Path(d)/name; rel=p.relative_to(root).as_posix()
            if p.is_symlink():result[rel]=("link",os.readlink(p))
            elif p.is_file():result[rel]=(p.stat().st_mode,sha(p.read_bytes()))
    return result

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo",type=Path,required=True)
    parser.add_argument("--ref",required=True)
    parser.add_argument("--resource-root",type=Path,required=True)
    parser.add_argument("--witness",type=Path,required=True)
    parser.add_argument("--out",type=Path,required=True)
    a=parser.parse_args()
    m=json.loads((Path(__file__).parent/"composed-manifest.json").read_text())
    paths=set(m["paths"]); witness=a.witness.resolve()
    patches=[]
    for entry in m["resource_patches"]:
        p=(a.resource_root/entry["path"]).resolve();raw=p.read_bytes()
        if sha(raw)!=entry["sha256"]:raise ValueError("patch digest mismatch "+entry["path"])
        validate(raw,entry["paths"]);patches.append(p)
    raw=witness.read_bytes()
    if sha(raw)!=m["witness_patch_sha256"]:raise ValueError("terminal digest mismatch")
    old=[x[2:].decode() for x in re.findall(rb"^--- (.+?)\r?$",raw,re.M)]
    validate(raw,old)
    if paths!=set(old)|{p for x in m["resource_patches"] for p in x["paths"]}:raise ValueError("path union mismatch")
    if set(m["excluded_paths"])&paths:raise ValueError("excluded path present")
    ref=subprocess.check_output(["git","-C",str(a.repo),"rev-parse","--verify",a.ref+"^{commit}"],text=True).strip()
    out=a.out.resolve()
    if subprocess.run(["git","-C",str(out.parent),"rev-parse","--git-dir"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0:
        raise ValueError("choose a new path outside a Git checkout")
    out.mkdir(exist_ok=False)
    try:
        # Keep reverse-order temporary copy outside the final output.
        with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
            reverse=Path(tmp)/"reverse"
            with subprocess.Popen(["git","-C",str(a.repo),"archive",ref],stdout=subprocess.PIPE) as archive:
                with tarfile.open(fileobj=archive.stdout,mode="r|") as tf:tf.extractall(out,filter="data")
                archive.stdout.close()
                if archive.wait()!=0:raise ValueError("archive failed")
            shutil.copytree(out,reverse,symlinks=True)
            before=snap(out)
            for p,pin in m["paths"].items():
                if before.get(p,(None,None))[1]!=pin["before_sha256"]:raise ValueError("source changed: "+p)
            for destination,order in ((out,patches+[witness]),(reverse,[witness]+patches)):
                for patch in order:
                    subprocess.run(["git","apply","--check",str(patch)],cwd=destination,check=True)
                    subprocess.run(["git","apply",str(patch)],cwd=destination,check=True)
            after=snap(out); other=snap(reverse)
            if after!=other:raise ValueError("orders diverge")
            changed={p for p in before.keys()|after.keys() if before.get(p)!=after.get(p)}
            if changed!=paths:raise ValueError("actual diff mismatch")
            for p,pin in m["paths"].items():
                if after[p][1]!=pin["after_sha256"] or before[p][0]!=after[p][0]:raise ValueError("after image/mode mismatch: "+p)
        print(json.dumps({"source_revision":ref,"paths":len(paths),"both_orders_equal":True,"native_accepted":False}))
    except BaseException:
        shutil.rmtree(out)
        raise
if __name__=="__main__":main()
