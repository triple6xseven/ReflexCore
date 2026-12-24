from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def extract(text,start,end):
    return text[text.index(start):text.index(end,text.index(start))]
# Neither publication nor Stop/receipt code may change in this handoff.
before,after=a.read_text(),b.read_text()
assert before[:before.index("fn readback(")]==after[:after.index("// Compare the reopened file")]
assert before[before.index("fn execute("):]==after[after.index("fn execute("):]
for p,name in [(a,"before"),(b,"after")]:
    s=p.read_text()
    original_limit=extract(s,"const MAX_REPORT:","#[derive(")
    bounded=extract(s,"fn bounded(","fn private_bytes(")
    readback=extract(s,"fn readback(" if name=="before" else "// Compare the reopened file", "fn execute(")
    out="#![allow(dead_code)]\nuse super::{io, Read, File, Path, scope, Result, Fault};\n"+original_limit+bounded+readback
    out+="\npub(super) fn check(p:&Path,i:&scope::FileIdentity,e:&[u8])->Result<()> {readback(p,i,e)}\n"
    if name=="after":
        out+="pub(super) fn stream(r:impl Read,e:&[u8])->io::Result<bool> {report_bytes_match(r,e)}\n"
    (outdir/(name+".rs")).write_text(out)
