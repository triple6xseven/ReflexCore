import sys,pathlib
root=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[3]);out.mkdir(exist_ok=True,parents=True)
base=pathlib.Path(sys.argv[2]).read_text()
store=(root/'src/file_intelligence/store.rs').read_text()
windows=(root/'src/file_intelligence/windows.rs').read_text()
search=(root/'src/file_intelligence/search_contract.rs').read_text()
def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
lib='''#![allow(dead_code)]
use rusqlite::{Connection,Row,OptionalExtension,params,params_from_iter,types::Value};
use serde::Serialize;
use serde_json::{json,Value as Json};
use std::time::Instant;
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
mod live { #[derive(serde::Serialize)] pub enum Preference { Disabled } }
'''
lib+="use std::io; use std::sync::atomic::AtomicBool;\n"
framed=(root/'src/file_intelligence/framed_session.rs').read_text()
lib+='mod framed_session { use super::*;'+sub(framed,'pub(super) fn check','/// Keep the two existing')+'}\n'
lib+='mod windows { '+sub(windows,'pub(super) fn fold','pub(super) fn excluded')+'}\n'
lib+='mod store { use super::*;'+sub(store,'pub(super) fn interruptible','pub(super) fn prepare_parent_search')+sub(store,'pub(super) fn has_parent_search','fn size(')+'}\n'
lib+='mod contract {\n'+search+'}\nuse contract::{Search,SearchPreview};\n'
lib+=sub(store,'const SCHEMA:', '#[cfg(test)]')
lib+=sub(base,'#[derive(Serialize)]\nstruct Scope','struct SqlScan')
lib+=sub(base,'#[derive(Serialize)]\nstruct Entry','fn decode_preview(')
lib+=sub(base,'fn search_preview_request(', 'fn publish_first_page(')
(out/'main.rs').write_text(lib+pathlib.Path(__file__).with_name('fixture.rs.txt').read_text())
