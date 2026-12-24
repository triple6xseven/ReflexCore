"""Generate exact Content sampler/query fixture with a host physical-handle seam."""
from pathlib import Path
import argparse,subprocess,re
BASE="b604223f92fa3badcb3fac6b9eb2aa2946b49032"
TARGET="src/file_intelligence/content.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    p=checkout/TARGET;p.parent.mkdir(parents=True);before=source(TARGET);p.write_text(before)
    patch=Path(__file__).with_name("content-sample-order.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    after=p.read_text()
    store=source("src/file_intelligence/store.rs")
    root=source("src/file_intelligence.rs")
    common=sub(root,'#[derive(Serialize)]\nstruct Scope','struct SqlScan')+sub(root,'#[derive(Serialize)]\nstruct Entry','fn search(db:')
    common+=sub(root,'fn live_scope(', 'pub(crate) struct PinnedEntry')
    common+=sub(root,'fn decode<T: DeserializeOwned>', 'fn read_skill(')
    common+=sub(root,'fn check_preview(', 'fn publish_first_page(')
    common+=sub(store,"const SCHEMA:","#[cfg(test)]").replace("const SCHEMA:", "pub const SCHEMA:")
    (src/"common.rs").write_text(common)
    (src/"store.rs").write_text("use super::*;\n"+sub(store,"pub(super) fn interruptible","pub(super) fn prepare_parent_search")+sub(store,"pub(super) fn has_parent_search","fn size("))
    win=source("src/file_intelligence/windows.rs")
    w='''use super::*;
pub use crate::host::{scope,observe_handle};
use crate::host::FileIdentity;
'''+sub(win,"pub(super) fn physical_file_id(","pub(super) fn observe_handle(")+sub(win,"pub(super) fn excluded","fn wide(")
    (src/"windows.rs").write_text(w)
    local=source("src/local_files.rs")
    (src/"local_files.rs").write_text("pub(crate) use crate::host::{Directory,object_identity,open,unique_link};\n"+sub(local,"fn safe_name(","pub(super) fn relative("))
    (src/"keywords.rs").write_text(source("src/file_intelligence/keywords.rs"))
    framed=source("src/file_intelligence/framed_session.rs")
    (src/"framed_session.rs").write_text("use super::*;\n"+sub(framed,"pub(super) fn check","/// Keep the two existing"))
    for name,text in (("before",before),("after",after)):
        body=text[text.index("#[derive(Deserialize)]"):]
        # Keep production metadata comparisons, parent admission, bounded read
        # and recheck. Replace only the Windows native reopen with a held-FD
        # Linux reopen, and record bytes in the fixture.
        a=body.index("    let handle = unsafe {");b=body.index("    if !matches_metadata(entry, &file)?",a)
        body=body[:a]+"    let file = host::reopen(&attributes)?;\n"+body[b:]
        body=body.replace("    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;","    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;\n    host::record_bytes(bytes.len());")
        body=body.replace("pub(super) fn query(input: &[u8]) -> Result<Json> {","pub fn query(db:&mut Connection,input:&[u8],cancel:Arc<AtomicBool>,deadline:Instant)->Result<Json> {")
        a=body.index("    let cancel = until_input_closes();");b=body.index("    let stopped = Arc::clone(&cancel);",a)
        body=body[:a]+body[b:]
        body=body.replace("&mut reader.db,", "db,").replace("selected_scope(&reader.db,", "selected_scope(db,")
        if name=="before":
            sample=sub(text,"            let entries = {","            tx.commit()?;")
            sample=sample.replace("let entries = {","let entries = {",1).replace("tx.prepare(","db.prepare(")
            wrapper="\npub fn sample(db:&Connection,scope:&Scope)->Result<Vec<(Entry,String)>>{\n"+sample+"\nOk(entries)\n}\n"
        else:wrapper="\npub fn sample(db:&Connection,scope:&Scope)->Result<Vec<(Entry,String)>>{sampled_entries(db,scope)}\n"
        (src/(name+".rs")).write_text("use super::*;\nuse keywords::{normalize,summarize,MAX_FILES,MAX_FILE_BYTES};\n"+body+wrapper)
    (src/"host.rs").write_text(Path(__file__).with_name("host.rs").read_text())
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="content-sample-order-fixture"
version="0.1.0"
edition="2021"
[dependencies]
rusqlite={version="=0.43.0",features=["bundled","hooks"]}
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
