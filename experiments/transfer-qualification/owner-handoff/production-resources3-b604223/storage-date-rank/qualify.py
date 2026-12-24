"""Generate exact before/after Storage date ranking portable fixture."""
from pathlib import Path
import argparse,subprocess,re
BASE="b604223f92fa3badcb3fac6b9eb2aa2946b49032"
TARGET="src/file_intelligence.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    p=checkout/TARGET;p.parent.mkdir(parents=True);before=source(TARGET);p.write_text(before)
    patch=Path(__file__).with_name("storage-date-ranking.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    after=p.read_text()
    store=source("src/file_intelligence/store.rs")
    common='''use super::*;
'''
    common+=sub(before,'#[derive(Serialize)]\nstruct Scope','struct SqlScan')
    common+=sub(before,'#[derive(Serialize)]\nstruct Entry','fn search(db:')
    common+=sub(before,'fn live_scope(', 'fn index_parent(')
    common+=sub(store,"const SCHEMA:","#[cfg(test)]").replace("const SCHEMA:", "pub const SCHEMA:")
    (src/"common.rs").write_text(common.removeprefix("use super::*;\n"))
    (src/"store.rs").write_text("use super::*;\n"+sub(store,"pub(super) fn interruptible","pub(super) fn prepare_parent_search"))
    win=source("src/file_intelligence/windows.rs")
    w='''use super::*;
pub use crate::host::{scope,capacity};
use crate::host::FileIdentity;
'''+sub(win,"pub(super) fn physical_file_id(","pub(super) fn observe_handle(")
    (src/"windows.rs").write_text(w)
    for name,text in (("before",before),("after",after)):
        if name=="before": body=sub(text,"fn storage(db:", "fn read_request(")
        else:body=sub(text,"fn ranked_storage_entries(", "fn read_request(")
        body += '''
pub fn invoke(db:&mut Connection, scope:i64, stop:impl FnMut()->bool+Send+'static) -> Result<Json> {
    store::interruptible(db, stop, |db|storage(db,scope))
}
'''
        (src/(name+".rs")).write_text("use super::*;\n"+body)
    (src/"host.rs").write_text(Path(__file__).with_name("host.rs").read_text())
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="storage-date-ranking-fixture"
version="0.1.0"
edition="2021"
[dependencies]
rusqlite={version="=0.43.0",features=["bundled","hooks"]}
serde={version="1",features=["derive"]}
serde_json="=1.0.154"
libc="=0.2.191"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("repo",type=Path);p.add_argument("out",type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
