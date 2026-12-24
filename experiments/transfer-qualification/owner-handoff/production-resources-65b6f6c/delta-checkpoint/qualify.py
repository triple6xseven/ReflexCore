"""Generate exact before/after Delta checkpoint host fixture from pinned source."""
from pathlib import Path
import argparse,subprocess,re
BASE="65b6f6cc73829d8c43834f1a9244beb88e55a288"
TARGET="src/file_intelligence/delta.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    p=checkout/TARGET;p.parent.mkdir(parents=True);before=source(TARGET);p.write_text(before)
    patch=Path(__file__).with_name("delta-checkpoint-memory.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    after=p.read_text()
    for name,text in (("before",before),("after",after)):
        text=text[text.index("use super::*;"):]
        text=text[:text.index("pub(super) fn run(input:")]+text[text.index("#[cfg(test)]\nmod tests"):]
        text+='''
pub fn invoke(db:&mut Connection, body:Json, deadline:Instant, stop:impl FnMut()->bool+Send+'static) -> Result<Json> {
    let request:Request=serde_json::from_value(body)?;
    request.validate()?;
    let response=store::interruptible(db, stop, |db|request.execute(db,deadline))?;
    Ok(serde_json::from_str(&response)?)
}
'''
        (src/(name+".rs")).write_text(text)
    root=source("src/file_intelligence.rs")
    common='''use super::*;
'''
    common+=sub(root,'#[derive(Serialize)]\nstruct Scope','struct SqlScan')
    common+=re.search(r'^const ENTRY_TABLES:.*;$',root,re.M)[0]+"\n"
    store=source("src/file_intelligence/store.rs")
    common+=sub(store,"const SCHEMA:","#[cfg(test)]").replace("const SCHEMA:", "pub const SCHEMA:")
    # Child module private fields/functions are visible in Delta's parent,
    # so put both extracted versions and the common scope/record DB layer
    # directly in the same fixture module (crate root).
    (src/"common.rs").write_text(common.removeprefix("use super::*;\n"))
    (src/"store.rs").write_text("use super::*;\n"+sub(store,"pub(super) fn interruptible","pub(super) fn prepare_parent_search"))
    win=source("src/file_intelligence/windows.rs")
    w='pub(super) use crate::local_files::UNSAFE_ATTRIBUTES;\n'+re.search(r'const FILETIME_UNIX_MS:.*?;',win)[0]+"\n"
    w+=sub(win,"pub(super) fn milliseconds","pub(super) fn fold")
    w+=sub(win,"pub(super) fn excluded","fn wide(")
    w+=sub(win,"pub(super) fn hex_id","pub(super) fn observe_handle")
    (src/"windows.rs").write_text(w)
    local=source("src/local_files.rs")
    (src/"local_files.rs").write_text(re.search(r'const REPARSE:.*?;',local)[0]+"\n"+re.search(r'pub\(crate\) const UNSAFE_ATTRIBUTES:.*?;',local)[0]+"\n"+sub(local,"fn safe_name(","pub(super) fn relative("))
    task=source("src/task_integrity.rs")
    (src/"task_integrity.rs").write_text("use super::*; use std::sync::atomic::{AtomicU64,Ordering};\n"+re.search(r'static NEXT_ID:.*?;',task)[0]+"\n"+sub(task,"pub(crate) fn run_id","pub(crate) fn task_id"))
    shelf=source("src/batch/shelf.rs")
    (src/"shelf.rs").write_text("type Identity=(u64,[u8;16]);\n"+sub(shelf,"pub(crate) struct SavedOutput","pub(crate) fn saved_outputs")+'''
// Outside this metadata-only fixture's scope: no real receipt store/capability.
pub(crate) fn saved_outputs(_: &str,_:&[String])->Option<Vec<SavedOutput>>{None}
''')
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="delta-checkpoint-memory-fixture"
version="0.1.0"
edition="2021"
[dependencies]
rusqlite={version="=0.43.0",features=["bundled","hooks","functions"]}
serde={version="1",features=["derive"]}
serde_json="=1.0.154"
sha2="=0.10.9"
libc="=0.2.191"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("repo",type=Path);p.add_argument("out",type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
