"""Portable exact-loop fault injection; not a Windows share-lock witness."""
from pathlib import Path
import tempfile,subprocess,os,json
root=Path(__file__).resolve().parent
prior=(root/"inspection.rs.prior").read_text()
patched=(root/"src/handoff/owned_agent/inspection.rs").read_text()
agent=(root/"src/handoff/owned_agent.rs").read_text()
source=(root/"measure.py").read_text()
shim=source.split("shim=r'''",1)[1].split("'''",1)[0]
old=' fn check_index_path(&self,_:u32)->AgentResult<()>{INVENTORY.fetch_add(1,Relaxed);Ok(())}'
new=''' fn check_index_path(&self,_:u32)->AgentResult<()>{
   let n=INVENTORY.fetch_add(1,Relaxed)+1;
   let at=std::env::var("FAULT_SCAN").ok().and_then(|v|v.parse::<usize>().ok());
   if at==Some(n) {
      eprintln!("FAULT_SCAN {}",n);
      if std::env::var("FAULT_KIND").ok().as_deref()==Some("cancel") {
        STOP.store(true,Relaxed);
      } else {
        std::fs::write(self.path.join("new.txt"),b"NEW!")?;
      }
   }
   Ok(())
 }'''
assert shim.count(old)==1
shim=shim.replace(old,new)
shim=shim.replace('static BOUNDED:AtomicUsize','static STOP:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);\nstatic BOUNDED:AtomicUsize',1)
old='fn admit(p:Plan,pending:&[Tool])->AgentResult<Tool>{if pending.contains(&p.0){Ok(p.0)}else{Err("unexpected".into())}}'
new='fn admit(p:Plan,pending:&[Tool])->AgentResult<Tool>{if pending.contains(&p.0){eprintln!("ADMITTED {:?}",p.0);Ok(p.0)}else{Err("unexpected".into())}}'
assert shim.count(old)==1
shim=shim.replace(old,new)
main=source.split("measure=r'''",1)[1].split("'''",1)[0]
assert main.count("||false") == 1
main=main.replace("||false","||STOP.load(Relaxed)")
extract=lambda text,start,end: text[text.index(start):text.index(end,text.index(start))]
common=extract(prior,"struct Goal {","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Plan")
common+=extract(agent,"#[derive(Debug, PartialEq, Eq)]\nstruct Candidate","#[derive(Deserialize)]\nstruct Completion")
common+=extract(agent,"fn draft_inventory(","// Standard input is a single request line")
rust=os.environ.get("RUSTC","rustc")
report={}
with tempfile.TemporaryDirectory(prefix="terminal-faults-",dir=root) as tmp:
 t=Path(tmp)
 for label,text in [("prior",prior),("candidate",patched)]:
  body=extract(text,"fn duplicates(","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview")
  run=extract(text,"pub(super) fn run(","#[cfg(test)]\nmod tests").replace("pub(super) fn run(","fn run(",1)
  program=t/f"{label}.rs";program.write_text(shim+common+body+run+main)
  exe=t/label;subprocess.run([rust,"--edition=2021","-O","-Awarnings",str(program),"-o",str(exe)],check=True)
  arm={}
  final=4 if label=="prior" else 3
  scenarios=[
    ("final_new_entry",final,"new","Find exact duplicates. If none are found, show the largest files.",b"AAAA",b"AAAA",["ADMITTED FindDuplicateContent"],"inventory changed before returning folder inspection"),
    ("final_cancel",final,"cancel","Find exact duplicates. If none are found, show the largest files.",b"AAAA",b"AAAA",["ADMITTED FindDuplicateContent"],"folder inspection stopped"),
    ("nonterminal_new_entry",3,"new","Find empty files and largest files.",b"AAAA",b"BBBB",["ADMITTED FindEmpty"],"inventory changed during folder inspection"),
    ("preadmit_new_entry",5,"new","Find exact duplicates. If none are found, show the largest files.",b"AAAA",b"BBBB",["ADMITTED FindDuplicateContent"],"inventory changed during folder inspection"),
  ]
  for name,at,kind,brief,a,b,wanted,error in scenarios:
   fixture=t/f"{label}-{name}";fixture.mkdir();(fixture/"a.txt").write_bytes(a);(fixture/"b.txt").write_bytes(b)
   r=subprocess.run([str(exe),str(fixture),brief],text=True,capture_output=True,env={**os.environ,"FAULT_SCAN":str(at),"FAULT_KIND":kind})
   assert r.returncode!=0 and r.stdout=="" and error in r.stderr,(name,r)
   admitted=[l for l in r.stderr.splitlines() if l.startswith("ADMITTED ")]
   assert admitted==wanted,(name,admitted,wanted)
   arm[name]={"fault_scan":at,"exit":r.returncode,"admitted":admitted,"stderr":r.stderr}
  report[label]=arm
print(json.dumps(report,indent=2))
(root/"terminal-fault-report.json").write_text(json.dumps(report,indent=2)+"\n")
