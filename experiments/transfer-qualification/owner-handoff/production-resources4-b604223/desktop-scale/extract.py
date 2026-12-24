from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def cut(text,start,end):
 return text[text.index(start):text.index(end,text.index(start))]
original,candidate=a.read_text(),b.read_text()
oldcode=cut(original,"fn scale_pixels(","\nfn report(")
newcode=cut(candidate,"fn scale_pixels(","\nfn report(")
# Confirm ownership, process/window checks, buffer geometry, time/Stop,
# package envelope and permission code unchanged.
assert candidate.replace(newcode,oldcode)==original
packet=cut(original,"fn report(","\nfn error_code(")
for code,name in [(oldcode,"before"),(newcode,"after")]:
 (outdir/(name+".rs")).write_text("use crate::rvf1::{Header, Signal, Wire};\nuse std::io::{self,Write};\n"+code+packet+'''
pub(super) fn scale(s:&[u8],stride:usize,sw:usize,sh:usize,d:&mut[u8],dw:usize,dh:usize){scale_pixels(s,stride,sw,sh,d,dw,dh)}
pub(super) fn encode(out:&mut impl Write,h:Header,d:&[u8])->io::Result<()> {packet(out,h,d)}
''')
