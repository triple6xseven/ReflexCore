"""Generate exact before/after shipping SQLite search fixture."""
from pathlib import Path
import argparse,subprocess
BASE="86a7f616e5687d5d364f6625624a842770183b58"
TARGET="src/file_intelligence.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    p=checkout/TARGET;p.parent.mkdir(parents=True);before=source(TARGET);p.write_text(before)
    patch=Path(__file__).with_name("location-domain.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    after=p.read_text()
    store=source("src/file_intelligence/store.rs")
    windows=source("src/file_intelligence/windows.rs")
    framed=source("src/file_intelligence/framed_session.rs")
    common='''use rusqlite::{Connection,Row,OptionalExtension,params,params_from_iter,types::Value};
use serde::Serialize;
use serde_json::{json,Value as Json};
use std::time::Instant;
use std::io;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
mod live { #[derive(serde::Serialize)] pub enum Preference { Disabled } }
'''
    for name,text in (("before",before),("after",after)):
        content=common
        content+='mod framed_session { use super::*;'+sub(framed,'pub(super) fn check','/// Keep the two existing')+'}\n'
        content+='mod windows { '+sub(windows,'pub(super) fn fold','pub(super) fn excluded')+'}\n'
        content+='mod store { use super::*;'+sub(store,'pub(super) fn interruptible','pub(super) fn prepare_parent_search')+sub(store,'pub(super) fn has_parent_search','fn size(')+'}\n'
        content+='mod contract {\n'+source("src/file_intelligence/search_contract.rs")+'}\nuse contract::{Search,SearchPreview};\n'
        content+=sub(store,'const SCHEMA:', '#[cfg(test)]')
        content+=sub(text,'#[derive(Serialize)]\nstruct Scope','struct SqlScan')
        content+=sub(text,'#[derive(Serialize)]\nstruct Entry','fn decode_preview(')
        content+=sub(text,'fn search_preview_request(', 'fn publish_first_page(')
        content+='''
pub fn schema()->&'static str { SCHEMA }
pub fn invoke(db:&mut Connection, body:Json, cancel:&Arc<AtomicBool>,end:Instant,publish:&mut dyn FnMut(Json)->Result<()>)->Result<Json>{
    search_preview_request(db,serde_json::from_value(body)?,cancel,end,publish)
}
pub fn invoke_counted(db:&mut Connection,body:Json,hook:impl FnMut()->bool+Send+'static,publish:&mut dyn FnMut(Json)->Result<()>)->Result<Json>{
    let request:SearchPreview=serde_json::from_value(body)?;
    search_with_cancellation(db,request.query,hook,publish)
}
pub fn legacy(db:&mut Connection,body:Json)->Result<Json>{search(db,serde_json::from_value(body)?)}
'''
        (src/(name+".rs")).write_text(content)
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="sqlite-location-domain-fixture"
version="0.1.0"
edition="2021"
[dependencies]
rusqlite={version="=0.43.0",features=["bundled","hooks"]}
serde={version="1",features=["derive"]}
serde_json="=1.0.154"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("repo",type=Path);p.add_argument("out",type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
