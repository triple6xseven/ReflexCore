"""Generate exact read-only evidence source plus actual ledger DDL for local host."""
from pathlib import Path
import sys
a,b,out=map(Path,sys.argv[1:])
def sub(s,lo,hi):return s[s.index(lo):s.index(hi,s.index(lo))]
for k,x in [('before',a),('after',b)]:
 s=x.read_text();f=sub(s,'/// Read-only qualification checks','#[derive(Debug)]\npub(crate) struct HostPressure')
 ddl=sub(s,'PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;','")?;\n        Ok(Self(db))')
 text='use rusqlite::{params, Connection};\nuse std::{path::Path,time::Duration};\nuse crate::Result;\n'+f+'''
pub(super) fn open(path:&Path)->Result<ReadEvidence>{ReadEvidence::open(path)}
pub(super) fn authorizer(r:&mut ReadEvidence, count:std::sync::Arc<std::sync::atomic::AtomicUsize>){
    use rusqlite::hooks::{Authorization,AuthContext};
    if let Some(db)=&mut r.0{db.authorizer(Some(move |_:AuthContext<'_>| {count.fetch_add(1,std::sync::atomic::Ordering::Relaxed);Authorization::Allow})).unwrap();}
}
pub(super) fn setup(db:&Connection)->Result<()> {db.execute_batch(r#"'''+ddl+'''"#)?;Ok(())}
'''
 (out/(k+'.rs')).write_text(text)
