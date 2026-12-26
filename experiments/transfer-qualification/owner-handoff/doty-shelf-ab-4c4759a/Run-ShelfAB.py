"""Build exact same-base A/B on one disposable GitHub-hosted Windows runner."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

BASE="4c4759a50bac17a66f6dd79e4cfe92a64055e792"
CANDIDATE="fe5f9925c1ceea92a78479c08ab9a09a3a1f34c3"
PATH="src/batch/shelf/inventory/thumbnail.rs"
A_BLOB="d00131fb281b38d48d4fd49a9f079d35a164c999"
B_BLOB="de9eaae4a1fa8a58177c74865b8e2ebe9586d726"
A_TREE="5e3f748ab141449b84e3a163a8f3a9d36340f04c"
B_TREE="703f08e3ba35ddc1e272b949ad14a5d56dfa7bbb"

def require(ok,message):
    if not ok: raise RuntimeError(message)

def sha(path):
    with path.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()

def cmd(argv,cwd,timeout=60):
    return subprocess.check_output(argv,cwd=cwd,timeout=timeout).decode("utf-8").strip()

def git(root,*args):
    return cmd(["git","-c","core.autocrlf=false","-C",str(root),*args],root)

def manifest(root):
    paths=subprocess.check_output(["git","-C",str(root),"ls-files","-z"],cwd=root).decode("utf-8").split("\x00")
    out={}
    for name in paths:
        if not name: continue
        p=root/name
        require(p.is_file() and not p.is_symlink(),"Unexpected source file")
        out[name]=sha(p)
    return out

def digest(m):
    return hashlib.sha256(json.dumps(m,sort_keys=True,separators=(",",":")).encode()).hexdigest()

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    require(os.name=="nt" and os.environ.get("GITHUB_ACTIONS")=="true"
            and os.environ.get("RUNNER_OS")=="Windows"
            and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
            and os.environ.get("GITHUB_REPOSITORY")=="triple6xseven/ReflexCore","Only owned GitHub-hosted Windows runner")
    repo=args.repository.resolve(strict=True)
    require(git(repo,"remote","get-url","origin") in (
        "https://github.com/triple6xseven/ReflexCore","https://github.com/triple6xseven/ReflexCore.git"),"Unexpected origin")
    require(git(repo,"rev-parse","HEAD")==os.environ["GITHUB_SHA"],"Workflow checkout changed")
    overrides=[k for k in os.environ if k in ("CARGO_TARGET_DIR","RUSTFLAGS","CARGO_ENCODED_RUSTFLAGS","CARGO_BUILD_TARGET",
              "RUSTC_WRAPPER","RUSTC_WORKSPACE_WRAPPER","RUSTUP_TOOLCHAIN") or k.startswith("CARGO_PROFILE_")]
    require(not overrides,"Unexpected build overrides")
    root=Path(tempfile.mkdtemp(prefix="shelf-ab-",dir=os.environ["RUNNER_TEMP"]))
    a,b=root/"a",root/"b"
    git(repo,"fetch","--depth=1","origin",BASE,CANDIDATE)
    require(git(repo,"rev-parse",BASE+"^{tree}")==A_TREE
            and git(repo,"rev-parse",BASE+":"+PATH)==A_BLOB
            and git(repo,"rev-parse",CANDIDATE+":"+PATH)==B_BLOB,"Pinned source mismatch")
    git(repo,"worktree","add","--detach",str(a),BASE)
    git(repo,"worktree","add","--detach",str(b),BASE)
    git(b,"restore","--source="+CANDIDATE,"--staged","--worktree","--",PATH)
    require(git(a,"status","--porcelain")=="" and git(b,"status","--porcelain")=="M  "+PATH
            and git(a,"write-tree")==A_TREE and git(b,"write-tree")==B_TREE
            and git(b,"diff","--cached","--name-only")==PATH,"Candidate contains other changes")
    am,bm=manifest(a),manifest(b)
    require(am.keys()==bm.keys() and [q for q in am if am[q]!=bm[q]]==[PATH],"Checkout bytes differ outside patch")
    rustc=cmd(["rustc","-vV"],a); cargo=cmd(["cargo","-Vv"],a)
    require("host: x86_64-pc-windows-msvc" in rustc and cmd(["rustc","-vV"],b)==rustc
            and cmd(["cargo","-Vv"],b)==cargo,"Compiler configuration mismatch")
    # Both builds end before any measurement. No shared target dir or cache
    # artifacts beyond the runner's ordinary crate downloads/compiler cache.
    for arm,work in (("A",a),("B",b)):
        print("Building",arm,flush=True)
        subprocess.run(["cargo","build","--release","--locked","--bin","reflexcore"],cwd=work,check=True,timeout=1500)
    require(manifest(a)==am and manifest(b)==bm and git(a,"write-tree")==A_TREE
            and git(b,"write-tree")==B_TREE and git(a,"status","--porcelain")==""
            and git(b,"status","--porcelain")=="M  "+PATH,"Build modified source")
    ae,be=a/"target/release/reflexcore.exe",b/"target/release/reflexcore.exe"
    proof=dict(base=BASE,candidate_source=CANDIDATE,baseline_tree=A_TREE,candidate_tree=B_TREE,
               original_blob=A_BLOB,candidate_blob=B_BLOB,baseline_binary=sha(ae),candidate_binary=sha(be),
               baseline_source_manifest=digest(am),candidate_source_manifest=digest(bm),
               manifest_rows=len(am),changed_path=PATH,cargo_toml=am["Cargo.toml"],cargo_lock=am["Cargo.lock"],
               compiler=rustc,cargo=cargo,profile="release opt-level=3 thinLTO codegen-units=1; default flags",
               runner=dict(os=platform.platform(),version=platform.version(),machine=platform.machine(),
                           processor=platform.processor(),logical_cpus=os.cpu_count(),
                           image_os=os.environ.get("ImageOS"),image_version=os.environ.get("ImageVersion"),
                           run_id=os.environ.get("GITHUB_RUN_ID"),run_attempt=os.environ.get("GITHUB_RUN_ATTEMPT"),
                           checkout=os.environ["GITHUB_SHA"]))
    require(proof["baseline_binary"]!=proof["candidate_binary"],"Identical binaries")
    args.output.mkdir(exist_ok=False)
    pp=args.output/"provenance.json"
    pp.write_text(json.dumps(proof,indent=2)+"\n",encoding="utf-8")
    subprocess.run([sys.executable,"-B",str(Path(__file__).with_name("Measure-ShelfPreview.py")),
                    "--baseline",str(ae),"--candidate",str(be),
                    "--baseline-sha",proof["baseline_binary"],"--candidate-sha",proof["candidate_binary"],
                    "--provenance",str(pp),"--repository",str(a),
                    "--output",str(args.output/"preview-ab.json"),"--pairs","30"],check=True,timeout=300)
    # Do not delete unknown data or force-remove worktrees; the dedicated
    # GitHub-hosted VM is discarded by the provider after the job.
if __name__=="__main__":
    main()
