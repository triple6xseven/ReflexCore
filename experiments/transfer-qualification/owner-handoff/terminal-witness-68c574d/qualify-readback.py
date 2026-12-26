"""Extract and execute the exact candidate readback and classifier on Linux.
Windows path/handle identity and cancellation are clearly marked host seams.
The candidate itself is not changed. All physical files are generated.
"""
from pathlib import Path
import argparse
import hashlib
import subprocess

parser=argparse.ArgumentParser()
parser.add_argument("candidate", type=Path)
parser.add_argument("output", type=Path)
parser.add_argument("--baseline", type=Path, required=True)
args=parser.parse_args()
s=(args.candidate/"src/skill_registry/saved_text.rs").read_text()
e=(args.candidate/"src/skill_registry/experience.rs").read_text()
t=(args.candidate/"src/task_integrity.rs").read_text()
def section(src,a,b):
    return src[src.index(a):src.index(b,src.index(a))]
fault=section(t,"#[derive(Debug, Clone, Copy)]\npub(crate) enum Fault","pub(crate) fn run_id")
witness=section(s,"// Only the explicit admitted single-target path","#[derive(Debug, Serialize)]")
evidence=section(s,"pub(crate) struct Evidence<'a>","fn matches_text")
matches=section(s,"fn matches_text","impl Binding")
methods=section(s,"    // Qualification is the only caller","impl Evidence<'_>")
proof=section(s,"impl Evidence<'_>","pub(crate) struct VerifiedArtifact")
classify=section(e,"fn classify(run:","#[derive(Default, Serialize)]")
old=(args.baseline/"src/skill_registry/experience.rs").read_text()
old_classify=section(old,"fn classify(run:","#[derive(Default, Serialize)]").replace("fn classify(", "fn classify_old(")
finish=section(e,"    pub(super) fn finish(&mut self","    #[cfg(test)]")
store_stub=r"""
#[derive(Default)] struct Store { saved:Option<(&'static str,&'static str,Option<i64>,Option<&'static str>)> }
impl Store {
    fn finish_terminal_classified(&mut self,_run:&str,execution:&'static str,effect:&'static str,
        readback:Option<i64>,terminal:Option<&'static str>)->Result<()> {
        self.saved=Some((execution,effect,readback,terminal));Ok(())
    }
"""

stub=r'''
use std::{io::{self, Read},path::{Path,PathBuf},time::Instant,error::Error,fmt};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
const LIMIT:usize=4096; const CONTRACT:u32=1;
const ID:&str="artifact.verify_saved_text";
#[derive(Clone,Copy,Debug,PartialEq,Eq)] enum Adapter { Winforms, Notepad }
#[derive(Clone,Copy,PartialEq)] enum TextEncoding { Utf8, BomOrUtf8 }
struct Binding { adapter:Adapter, encoding:TextEncoding, adapter_version:u32 }
mod task_integrity {
    thread_local!{pub static STOP:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
    pub fn cancelled()->bool{STOP.with(|v|v.get())}
}
mod local_files {
    use std::{io,fs,path::Path};
    pub fn open_for_readback(path:&Path)->io::Result<fs::File>{
        let meta=fs::symlink_metadata(path)?;
        if !meta.is_file() || meta.file_type().is_symlink(){return Err(io::Error::from(io::ErrorKind::InvalidInput));}
        fs::File::open(path)
    }
}
fn file_identity(file:&std::fs::File)->std::result::Result<(),Fault>{
    use std::os::unix::fs::MetadataExt;
    let m=file.metadata().map_err(|_|Fault::EffectUnknown)?;
    if !m.is_file() || m.nlink()!=1 {return Err(Fault::PreconditionFailed);}
    Ok(())
}
'''
# Public source aliases std::result::Result<Evidence, Fault>; in the host seam
# support both generic result aliases without rewriting the extracted methods.
stub=stub.replace("type Result<T> = std::result::Result<T,Box<dyn Error>>;","type Result<T,E=Box<dyn Error>> = std::result::Result<T,E>;")
tests=r'''
#[cfg(test)] mod tests {
use super::*;
use std::sync::atomic::{AtomicUsize,Ordering};
static COUNTER:AtomicUsize=AtomicUsize::new(1);
struct Owned {run:String,dir:PathBuf}
impl Owned{
 fn new()->Self{
  let run=format!("{:056x}",((std::process::id() as u128)<<64)|(COUNTER.fetch_add(1,Ordering::Relaxed) as u128));
  let dir=winforms_folder(&run).unwrap();std::fs::create_dir(&dir).unwrap();Self{run,dir}
 }
 fn path(&self)->PathBuf{self.dir.join("saved.txt")}
}
impl Drop for Owned{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.dir);}}
fn binding()->Binding{Binding{adapter:Adapter::Winforms,encoding:TextEncoding::Utf8,adapter_version:1}}
fn attempt(o:&Owned,w:&mut TerminalWitness)->Result<Evidence<'_>>{unreachable!()}
#[test] fn exact_physical_receipts(){
 for (bytes,want,fault,terminal) in [
  (Some(b"expected".as_slice()),Some(TerminalOutcome::Match),None,Some("T")),
  (Some(b"different".as_slice()),Some(TerminalOutcome::Mismatch),Some("verification_failed"),Some("F")),
  (Some(vec![b'x';LIMIT+1].as_slice()),Some(TerminalOutcome::Unknown),Some("verification_failed"),Some("U")),
  (Some(&[0xff][..]),Some(TerminalOutcome::Unknown),Some("verification_failed"),Some("U")),
  (None,Some(TerminalOutcome::Unknown),Some("effect_unknown"),Some("U"))]{
  let o=Owned::new();if let Some(b)=bytes{std::fs::write(o.path(),b).unwrap();}
  let mut w=TerminalWitness::new(&o.run);
  let result:Result<Evidence>=binding().admitted_readback(&o.run,"expected",&mut w).map_err(Into::into);
  assert_eq!(w.for_run(&o.run),want);
  assert_eq!(result.as_ref().err().map(|x|x.to_string()).as_deref(),fault);
  assert_eq!(classify(&o.run,&result,w.for_run(&o.run)).3,terminal);
 }
}
#[test] fn wrong_run_repeated_cancel_and_hardlink(){
 let x=Owned::new();let y=Owned::new();std::fs::write(x.path(),b"expected").unwrap();
 let mut w=TerminalWitness::new(&y.run);
 assert!(binding().admitted_readback(&x.run,"expected",&mut w).is_err());assert!(w.for_run(&x.run).is_none());
 let mut w=TerminalWitness::new(&x.run);
 task_integrity::STOP.with(|s|s.set(true));
 assert!(binding().admitted_readback(&x.run,"expected",&mut w).is_err());assert!(w.for_run(&x.run).is_none());
 task_integrity::STOP.with(|s|s.set(false));
 assert!(binding().admitted_readback(&x.run,"expected",&mut w).is_err());
 let mut w=TerminalWitness::new(&x.run);std::fs::hard_link(x.path(),y.path()).unwrap();
 assert!(binding().admitted_readback(&x.run,"expected",&mut w).is_err());assert!(w.for_run(&x.run).is_none());
}
#[test] fn qualification_and_generic_error_are_not_labels(){
 let o=Owned::new();std::fs::write(o.path(),b"control").unwrap();
 let receipt=binding().qualification_readback(&o.run,&o.run,"expected",Some("control")).unwrap();
 assert!(receipt.matches_qualification(&o.run,false));
 let result:Result<Evidence>=Err(Fault::VerificationFailed.into());
 assert_eq!(classify_old(&o.run,&result).1,"verified_mismatch");
 assert_eq!(classify(&o.run,&result,None).1,"unknown");
 assert_eq!(classify(&o.run,&result,None).3,None);
 let cancelled:Result<Evidence>=Err(Fault::CancelledUnknown.into());
 for v in [TerminalOutcome::Match,TerminalOutcome::Mismatch,TerminalOutcome::Unknown]{
  assert_eq!(classify(&o.run,&cancelled,Some(v)).3,None);
 }
}
#[test] fn known_late_cancel_changes_result_and_suppresses_label(){
 let o=Owned::new();std::fs::write(o.path(),b"expected").unwrap();
 let mut w=TerminalWitness::new(&o.run);
 let mut result:Result<Evidence>=binding().admitted_readback(&o.run,"expected",&mut w).map_err(Into::into);
 assert!(result.is_ok()); assert_eq!(w.for_run(&o.run),Some(TerminalOutcome::Match));
 let mut store=Store::default();
 task_integrity::STOP.with(|s|s.set(true));
 store.finish(&o.run,&mut result,&w).unwrap();
 task_integrity::STOP.with(|s|s.set(false));
 assert_eq!(result.err().unwrap().to_string(),"cancelled_effect_unknown");
 assert_eq!(store.saved,Some(("cancelled","unknown",None,None)));
}
}
'''
# Remove a redundant illustrative stub that has an ambiguous output lifetime.
tests=tests.replace("fn attempt(o:&Owned,w:&mut TerminalWitness)->Result<Evidence<'_>>{unreachable!()}\n","")
# Extracted methods close impl Binding. Host test uses a binding value that
# does not outlive the borrowed run (Evidence borrows run only).
out=stub+fault+witness+"#[derive(Debug)]\n"+evidence+matches+"impl Binding {\n"+methods+proof+classify+old_classify+store_stub+finish+"}\n"+tests
out=out.replace("pub(super) fn", "pub(crate) fn") # visibility-only crate-root host seam
args.output.write_text(out)
print(hashlib.sha256(out.encode()).hexdigest())
