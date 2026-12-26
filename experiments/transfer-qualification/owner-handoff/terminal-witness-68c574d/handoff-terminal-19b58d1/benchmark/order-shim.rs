use std::{io::{self, Read},fs::{self,File as StdFile},collections::BTreeMap,path::{Path,PathBuf},os::unix::fs::MetadataExt,time::{Instant,SystemTime},cell::Cell};
use std::fmt::Write as FmtWrite;
type AgentResult<T>=Result<T,Box<dyn std::error::Error>>;
const MAX_INPUT_BYTES:u64=1<<20;
#[derive(Clone,PartialEq,Eq)] struct Candidate {name:String, bytes:u64, identity:(u64,u64), modified:SystemTime}
struct Directory {path:PathBuf}
#[derive(Clone,Copy,PartialEq,Eq,Debug)] enum Tool {FindEmpty,FindLargest,FindDuplicateContent}
struct Finding {tool:Tool, groups:Vec<Vec<String>>}
struct File(StdFile);
thread_local!{static BYTES:Cell<u64>=const {Cell::new(0)};static READS:Cell<u64>=const {Cell::new(0)};}
impl Read for &File{fn read(&mut self, buf:&mut[u8])->io::Result<usize>{let n=(&self.0).read(buf)?;BYTES.with(|x|x.set(x.get()+n as u64)); READS.with(|x|x.set(x.get()+1));Ok(n)}}
impl File{fn metadata(&self)->io::Result<fs::Metadata>{self.0.metadata()}}
mod scope{use super::*;pub(super) fn file_identity(f:&File)->io::Result<(u64,u64)>{let m=f.metadata()?;Ok((m.dev(),m.ino()))}}
fn pin_input(boundary:&Path,p:&Path)->AgentResult<File>{if p.parent()!=Some(boundary)||!p.symlink_metadata()?.file_type().is_file(){return Err("unexpected fixture path".into());}Ok(File(StdFile::open(p)?))}
fn open_owned_input(boundary:&Path,p:&Path)->AgentResult<File>{pin_input(boundary,p)}
fn draft_inventory(root:&Directory,boundary:&Path)->AgentResult<Vec<Candidate>>{if root.path!=boundary{return Err("fixture boundary".into());}let mut rows=Vec::new();for entry in fs::read_dir(boundary)?{let e=entry?;let m=e.path().symlink_metadata()?;if !m.file_type().is_file(){return Err("nonregular fixture".into());}rows.push(Candidate{name:e.file_name().into_string().map_err(|_|"fixture name")?,bytes:m.len(),identity:(m.dev(),m.ino()),modified:m.modified()?});}rows.sort_by(|a,b|a.name.cmp(&b.name));Ok(rows)}
