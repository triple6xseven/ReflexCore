from pathlib import Path
import tempfile,subprocess,os,re,statistics,json
root=Path(__file__).resolve().parent
base=(root/"inspection.rs.prior").read_text()
patched=(root/"src/handoff/owned_agent/inspection.rs").read_text()
agent=(root/"src/handoff/owned_agent.rs").read_text()
extract=lambda text,start,end: text[text.index(start):text.index(end,text.index(start))]
common=extract(base,"struct Goal {","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Plan")
common+=extract(agent,"#[derive(Debug, PartialEq, Eq)]\nstruct Candidate","#[derive(Deserialize)]\nstruct Completion")
common+=extract(agent,"fn draft_inventory(","// Standard input is a single request line")
test=extract(patched,"    #[test]\n    fn retained_duplicate_result_", "    #[test]\n    fn retained_content_pins_")
shim=r'''
use std::{collections::{BTreeMap,HashSet}, error::Error,fs::File,io::Read,os::unix::fs::MetadataExt,path::{Path,PathBuf},time::{SystemTime,Instant,Duration},sync::atomic::{AtomicUsize,Ordering::Relaxed}};
type AgentResult<T>=Result<T,Box<dyn Error>>;
const MAX_INPUT_BYTES:u64=1024*1024;
const MAX_ENTRIES:usize=128; const MAX_FILES:usize=16; const MAX_NAME_BYTES:usize=80; const NON_LOCAL:u32=0;
const MAX_DECISIONS:usize=5;
#[allow(dead_code)]
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash)] enum Tool {FindEmpty,FindDuplicateContent,FindLargest,Other}
struct Finding {tool:Tool,groups:Vec<Vec<String>>}
struct Directory { path: PathBuf }
static BOUNDED:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
static METADATA_OPEN:AtomicUsize=AtomicUsize::new(0);
static DATA_OPEN:AtomicUsize=AtomicUsize::new(0);
static INVENTORY:AtomicUsize=AtomicUsize::new(0);
static DECISIONS:AtomicUsize=AtomicUsize::new(0);
impl Directory {
 fn owned_parent(p:&Path)->AgentResult<Self>{Ok(Self{path:p.canonicalize()?})}
 fn physical(&self)->AgentResult<PathBuf>{Ok(self.path.canonicalize()?)}
 fn check_index_path(&self,_:u32)->AgentResult<()>{INVENTORY.fetch_add(1,Relaxed);Ok(())}
}
mod scope {
 use super::*;
 pub type FileIdentity=(u64,u64);
 pub fn file_identity(file:&File)->AgentResult<FileIdentity>{let m=file.metadata()?;Ok((m.dev(),m.ino()))}
 pub fn relative(_: &str)->AgentResult<()>{Ok(())}
}
mod task_integrity { pub fn run_id()->String { format!("{:032x}",std::process::id()) } }
fn cancel()->AgentResult<()>{Ok(())}
fn pin_input(_:&Path,p:&Path)->AgentResult<File>{METADATA_OPEN.fetch_add(1,Relaxed);Ok(File::open(p)?)}
fn open_owned_input(boundary:&Path,p:&Path)->AgentResult<File>{
 let _pin=pin_input(boundary,p)?;
 DATA_OPEN.fetch_add(1,Relaxed);Ok(File::open(p)?)
}
fn bounded(mut file:File,size:u64)->AgentResult<Vec<u8>> {
 let mut data=Vec::new(); (&mut file).take(size+1).read_to_end(&mut data)?;
 BOUNDED.fetch_add(1,Relaxed);BYTES.fetch_add(data.len(),Relaxed); Ok(data)
}
struct SuggestionRequest { brief:String }
struct LocalSession;
impl LocalSession {fn acquire(_:u16)->AgentResult<Self>{Ok(Self)}}
struct Plan(Tool);
fn select(_: &SuggestionRequest,_: &Goal,files: &[Candidate],_: &[Finding],pending: &[Tool],_: &mut LocalSession,_:Instant,_:&impl Fn()->bool)->AgentResult<(Plan,u8)> {
 let slot=DECISIONS.fetch_add(1,Relaxed);
 if let Some(path)=std::env::var_os("MUTATE_FOLDER") {
    eprintln!("CHOSEN {:?}",pending[0]);
    if slot==1 {
       let root=PathBuf::from(path);
       let bytes=std::fs::read(root.join(&files[0].name))?;
       let target=root.join(&files[1].name);
       std::fs::write(&target,bytes)?;
       std::fs::File::options().write(true).open(&target)?.set_modified(files[1].modified)?;
    }
 }
 Ok((Plan(pending[0]),0))
}
fn admit(p:Plan,pending:&[Tool])->AgentResult<Tool>{if pending.contains(&p.0){eprintln!("ADMITTED {:?}",p.0);Ok(p.0)}else{Err("unexpected".into())}}
macro_rules! json{($($tt:tt)*)=>{String::new()};}
'''
# Exact actual run loops, with only external provider and JSON macro shims.
measure=r'''
fn main()->AgentResult<()> {
 let root=Directory::owned_parent(Path::new(&std::env::args().nth(1).unwrap()))?;
 let boundary=root.physical()?;
 let brief=std::env::args().nth(2).unwrap();
 let start=Instant::now();
 run(SuggestionRequest{brief},&root,&boundary,0,Instant::now()+Duration::from_secs(60),||false)?;
 println!("MEASURE {} {} {} {} {} {} {}",start.elapsed().as_micros(),BOUNDED.load(Relaxed),BYTES.load(Relaxed),METADATA_OPEN.load(Relaxed),DATA_OPEN.load(Relaxed),INVENTORY.load(Relaxed),DECISIONS.load(Relaxed));
 Ok(())
}
'''
rust=os.environ.get("RUSTC","rustc")
with tempfile.TemporaryDirectory(prefix="measure-",dir=root) as tmp:
 t=Path(tmp)
 exes={}
 for label, src in [("prior",base),("candidate",patched)]:
  body=extract(src,"fn duplicates(","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview")
  run=extract(src,"pub(super) fn run(","#[cfg(test)]\nmod tests")
  # Public path in this extract lives at binary root, adapt only visibility.
  run=run.replace("pub(super) fn run(","fn run(",1)
  text=shim+common+body+run+measure
  # Run original new test against both prior and candidate exact source.
  program=t/f"{label}.rs";program.write_text(text)
  exe=t/label
  subprocess.run([rust,"--edition=2021","-O","-Awarnings",str(program),"-o",str(exe)],check=True)
  exes[label]=exe
  testcase=t/f"{label}-test.rs"
  testcase.write_text(shim+common+body+test)
  testexe=t/f"{label}-test"
  subprocess.run([rust,"--edition=2021","--test","-Awarnings",str(testcase),"-o",str(testexe)],check=True)
  td=t/f"{label}-tmp";td.mkdir()
  subprocess.run([str(testexe)],check=True,env={**os.environ,"TMPDIR":str(td)})
 d=t/"distinct";d.mkdir();eq=t/"equal";eq.mkdir()
 block=bytearray(1024*1024)
 for i in range(16):
  block[-1]=i;(d/f"{i:02}.txt").write_bytes(block)
  block[-1]=0;(eq/f"{i:02}.txt").write_bytes(block)
 scenarios=[
 ("no_groups_fallback",d,"Find exact duplicates. If none are found, show the largest files."),
 ("duplicate_last",d,"Find empty files and exact duplicates."),
 ("group_no_fallback",eq,"Find exact duplicates. If none are found, show the largest files."),
 ("metadata_only",d,"Find empty files and largest files.")
 ]
 report={}
 for name,fixture,brief in []:
  data={k:[] for k in exes}
  for pair in range(11):
   for label in (["prior","candidate"] if pair%2==0 else ["candidate","prior"]):
    r=subprocess.run([str(exes[label]),str(fixture),brief],text=True,capture_output=True,check=True)
    line=next(l for l in r.stdout.splitlines() if l.startswith("MEASURE "))
    obs=[int(x) for x in line.split()[1:]]
    if pair>0:data[label].append(obs)
  report[name] = {label:{"median_us":statistics.median(x[0] for x in vals),"counts":[list(x) for x in sorted(set(tuple(v[1:]) for v in vals))],"raw":vals} for label,vals in data.items()}
  print(name,{label:{k:v for k,v in m.items() if k!='raw'} for label,m in report[name].items()})
 # previous benchmark report remains unchanged
 replay={}
 for label,exe in exes.items():
  fixture=t/f"restored-mtime-{label}";fixture.mkdir()
  (fixture/"a.txt").write_bytes(b"AAAA");(fixture/"b.txt").write_bytes(b"BBBB")
  r=subprocess.run([str(exe),str(fixture),"Find exact duplicates. If none are found, show the largest files."],
    text=True,capture_output=True,check=True,env={**os.environ,"MUTATE_FOLDER":str(fixture)})
  assert "reflexcore-inspection-progress:replanning" in r.stderr
  assert [l for l in r.stderr.splitlines() if l.startswith("CHOSEN ")]==[
   "CHOSEN FindDuplicateContent","CHOSEN FindLargest","CHOSEN FindDuplicateContent"]
  assert [l for l in r.stderr.splitlines() if l.startswith("ADMITTED ")]==["ADMITTED FindDuplicateContent","ADMITTED FindDuplicateContent"]
  replay[label]={"stdout":r.stdout,"stderr":r.stderr}
  print(label, replay[label])
 (root/"portable-replan-replay.json").write_text(json.dumps(replay,indent=2))
