"""Generate executable source extraction on Linux. Only disposable files;
Windows file ownership and Ollama completion are explicit fixture seams."""
from pathlib import Path
import sys,hashlib
root,out=map(Path,sys.argv[1:3])
pins={
 'src/handoff/owned_agent/inspection.rs':'4037c42de4746a7d24bde9e2c46d62c3b567212d',
 'src/handoff/owned_agent.rs':'45271988fdcc69751167ee2eaf45f66af6f6bdd0',
 'src/handoff.rs':'15a2f65c142f23b7c70dcbcc74e7bb223e7c3834',
 'src/skill_registry.rs':'01313cd4c9024b2a3e7a2e2c425f79ae4e278add',
 'src/skill_registry/semantic.rs':'31df5212d1305aef4d2470bb22ea99a3e169f4fa',
}
for path,expected in pins.items():
    data=(root/path).read_bytes()
    if hashlib.sha1(f'blob {len(data)}\0'.encode()+data).hexdigest()!=expected:
        raise SystemExit('Stale input: '+path)
ins=(root/'src/handoff/owned_agent/inspection.rs').read_bytes()
i=ins.decode()
a=(root/'src/handoff/owned_agent.rs').read_text()
h=(root/'src/handoff.rs').read_text()
r=(root/'src/skill_registry.rs').read_text()
s=(root/'src/skill_registry/semantic.rs').read_text()
def part(src,start,end): return src[src.index(start):src.index(end,src.index(start))]
# Exact read-only Goal, select/admit/inspect/duplicates and execution loop.
head=r'''use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{io::{self,Read},fs::{self,File},path::{Path,PathBuf},time::{Instant,Duration,SystemTime},collections::{HashSet,BTreeMap},error::Error,os::unix::fs::MetadataExt};
type AgentResult<T>=Result<T,Box<dyn Error>>;
const NON_LOCAL:u32=0;
#[derive(Debug,PartialEq,Eq)]
struct Candidate{name:String,identity:(u64,u64),bytes:u64,modified:SystemTime}
struct Directory{path:PathBuf}
impl Directory { fn check_index_path(&self,_:u32)->AgentResult<()> {Ok(())}}
mod scope {
    use super::*;
    pub fn file_identity(file:&File)->io::Result<(u64,u64)>{let m=file.metadata()?; Ok((m.dev(),m.ino()))}
    pub fn relative(name:&str)->AgentResult<()> { if name.is_empty()||name.contains('/')||name=="."||name==".." {Err("invalid relative".into())} else {Ok(())}}
}
fn pin_input(boundary:&Path,path:&Path)->AgentResult<File> {
    let m=fs::symlink_metadata(path)?;
    if !m.is_file() || m.nlink()!=1 || !path.canonicalize()?.starts_with(boundary) { return Err("unowned".into()) }
    Ok(File::open(path)?)
}
fn open_owned_input(boundary:&Path,path:&Path)->AgentResult<File>{pin_input(boundary,path)}
fn cancel()->AgentResult<()> {Ok(())}
fn peak_private()->u64 {0}
#[derive(Deserialize)]
struct SuggestionRequest{brief:String,folder:PathBuf,model:String}
struct Skill{id:&'static str}
static D:Skill=Skill{id:"folder.find_duplicate_content"};
static E:Skill=Skill{id:"folder.find_empty"};
static L:Skill=Skill{id:"folder.find_largest"};
fn folder_skill(tool:Tool)->Option<&'static Skill>{match tool{Tool::FindDuplicateContent=>Some(&D),Tool::FindEmpty=>Some(&E),Tool::FindLargest=>Some(&L),_=>None}}
struct LocalSession{calls:usize,scenario:String,root:PathBuf}
impl LocalSession{fn acquire(_:u16)->AgentResult<Self>{Ok(Self{calls:0,scenario:std::env::var("CASE")?,root:PathBuf::from(std::env::var("FIXTURE")?)})}}
enum Purpose{Inspection}
#[derive(Serialize)]
struct RequestMetrics{eligible_count:usize,selected:String}
fn model_reply<T:serde::de::DeserializeOwned>(_:Purpose,body:&str,session:&mut LocalSession,_:Instant,cancelled:impl Fn()->bool)->AgentResult<(T,RequestMetrics)> {
    if cancelled(){return Err("cancelled".into())}
    session.calls+=1;
    let v:Value=serde_json::from_str(body)?;
    let choices=v["format"]["properties"]["next"]["enum"].as_array().unwrap();
    let choice=if session.scenario=="invalid" {"find_largest"} else {choices[0].as_str().unwrap()};
    // Deliberate mutation after planner submission and before actual inventory sampling.
    if (session.scenario=="replan"||session.scenario=="double")&&session.calls==1 {
        fs::write(session.root.join("b.bin"),b"second")?;
    }
    if session.scenario=="double"&&session.calls==2 {
        fs::write(session.root.join("b.bin"),b"third payload")?;
    }
    if session.scenario=="after_verified"&&session.calls==2 {
        fs::write(session.root.join("b.bin"),b"second")?;
    }
    Ok((serde_json::from_value(json!({"next":choice}))?,RequestMetrics{eligible_count:choices.len(),selected:choice.into()}))
}
'''
# Parse enum exactly (full operation set; only folder actions have host skill providers).
enum=part(r,'#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]','#[derive(Serialize)]\npub(crate) struct Skill').replace('pub(crate) enum Operation','enum Tool')
const='\n'.join(line.replace('pub(crate) ','').replace('MAX_COMPARISON_BYTES','MAX_INPUT_BYTES') for line in s.splitlines() if any(line.startswith('pub(crate) const '+x+':') for x in ['MAX_COMPARISON_BYTES','MAX_ENTRIES','MAX_FILES','MAX_NAME_BYTES']))
code=head+enum+const+'\n'+part(h,'fn bounded(', 'fn private_bytes')+part(a,'fn draft_inventory(', '// Standard input')+part(i,'const MAX_DECISIONS','#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview')+part(i,'pub(super) fn run(', '#[cfg(test)]').replace('pub(super) fn run','fn run')
code+=r'''
fn main() -> AgentResult<()> {
    let path=PathBuf::from(std::env::var("FIXTURE")?);
    let scenario=std::env::var("CASE")?;
    let goal=if scenario=="after_verified" {"Find empty files and exact duplicates."} else {"Find exact duplicates. If none are found, show the largest files."};
    let root=Directory{path:path.clone()};
    run(SuggestionRequest{brief:goal.into(),folder:path.clone(),model:"fixture-only".into()},&root,&path,1,Instant::now()+Duration::from_secs(5),||false)
}
'''
out.write_text(code)
