"""Portable differential test of leaf file handles at blocked progress output.
Uses exact Rust native run/inspection control flow, a legal model stub and Linux
file-identity/open shims. This does not execute or qualify Windows share flags.
"""
from pathlib import Path
import tempfile,subprocess,os,fcntl,time,json,selectors
root=Path(__file__).resolve().parent
prior=(root/"inspection.rs.prior").read_text()
combined=(root/"inspection.rs.superseded").read_text()
corrected=(root/"src/handoff/owned_agent/inspection.rs").read_text()
src=(root/"measure.py").read_text()
shim=src.split("shim=r'''",1)[1].split("'''",1)[0]
old=''' DECISIONS.fetch_add(1,Relaxed);Ok((Plan(pending[0]),0))
'''
new=''' let n=DECISIONS.fetch_add(1,Relaxed);
 if n==1 {
   use std::io::Write;
   println!("SECOND_WAITING");
   std::io::stdout().flush()?;
   let mut line=String::new();
   std::io::stdin().read_line(&mut line)?;
 }
 Ok((Plan(pending[0]),0))
'''
assert shim.count(old)==1
shim=shim.replace(old,new)
main=src.split("measure=r'''",1)[1].split("'''",1)[0]
agent=(root/"src/handoff/owned_agent.rs").read_text()
extract=lambda text,start,end: text[text.index(start):text.index(end,text.index(start))]
common=extract(prior,"struct Goal {","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Plan")
common+=extract(agent,"#[derive(Debug, PartialEq, Eq)]\nstruct Candidate","#[derive(Deserialize)]\nstruct Completion")
common+=extract(agent,"fn draft_inventory(","// Standard input is a single request line")
rust=os.environ.get("RUSTC","rustc")
report={}
with tempfile.TemporaryDirectory(prefix="reflex-folder-stderr-",dir=root) as tmp:
 t=Path(tmp); fixture=t/"folder";fixture.mkdir();a=fixture/"a.txt";b=fixture/"b.txt";a.write_bytes(b"AAAA");b.write_bytes(b"BBBB")
 for label,text in [("prior-simple",prior),("superseded-combined",combined),("corrected",corrected)]:
  body=extract(text,"fn duplicates(","#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview")
  run=extract(text,"pub(super) fn run(","#[cfg(test)]\nmod tests").replace("pub(super) fn run(","fn run(",1)
  program=t/f"{label}.rs";program.write_text(shim+common+body+run+main)
  exe=t/label;subprocess.run([rust,"--edition=2021","-O","-Awarnings",str(program),"-o",str(exe)],check=True)
  rd,wr=os.pipe()
  try:
   fcntl.fcntl(wr,fcntl.F_SETPIPE_SZ,4096)
   child=subprocess.Popen([str(exe),str(fixture),"Find exact duplicates. If none are found, show the largest files."],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=wr,text=True,bufsize=1)
   try:
    with selectors.DefaultSelector() as sel:
     sel.register(child.stdout,selectors.EVENT_READ)
     assert sel.select(timeout=3), "child failed to reach second model wait"
    assert child.stdout.readline().strip()=="SECOND_WAITING"
    os.set_blocking(rd,False)
    while True:
     try:os.read(rd,65536)
     except BlockingIOError:break
    os.set_blocking(wr,False)
    filled=0
    while True:
     try:filled+=os.write(wr,b"x"*4096)
     except BlockingIOError:break
    os.set_blocking(wr,True)
    child.stdin.write("\n");child.stdin.flush()
    # Wait until the controlled child reaches an actual blocked pipe write.
    wait_until=time.monotonic()+2
    while child.poll() is None and time.monotonic()<wait_until:
     wchan=Path(f"/proc/{child.pid}/wchan").read_text().strip()
     if wchan=="anon_pipe_write":break
     time.sleep(.005)
    assert child.poll() is None and wchan=="anon_pipe_write"
    fds=[]
    for fd in Path(f"/proc/{child.pid}/fd").iterdir():
     try:
      target=os.readlink(fd)
      if target in [str(a),str(b)]:fds.append(Path(target).name)
     except FileNotFoundError:pass
    report[label]={"filled_bytes":filled,"child_wait":wchan,"owned_file_handles_while_stderr_blocked":sorted(fds)}
    assert len(fds)==(2 if label=="superseded-combined" else 0),report[label]
    drained=bytearray()
    until=time.monotonic()+3
    while child.poll() is None and time.monotonic()<until:
     try:drained.extend(os.read(rd,8192))
     except BlockingIOError:time.sleep(.01)
    out,_=child.communicate(timeout=3)
    assert child.returncode==0
    report[label]["finished_after_drain"]=True
   finally:
    if child.poll() is None:child.kill();child.wait()
  finally:os.close(rd);os.close(wr)
 print(json.dumps(report,indent=2))
(root/"blocked-stderr-trace.json").write_text(json.dumps(report,indent=2)+"\n")
