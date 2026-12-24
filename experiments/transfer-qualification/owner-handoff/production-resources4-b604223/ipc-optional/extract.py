from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def cut(text,start,end):
 return text[text.index(start):text.index(end,text.index(start))]
original,candidate=a.read_text(),b.read_text()
oldcode=cut(original,"fn frame<T: Serialize>","\npub(crate) struct Session")
newcode=cut(candidate,"fn frame<T: Serialize>","\npub(crate) struct Session")
# Confirm all original session protocol, owner, deadline and execution rules unchanged.
restored=candidate.replace(newcode,oldcode)
assert restored==original
types=cut(original,"#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]","fn frame<T: Serialize>")
validators=cut(original,"fn valid_phases(","#[cfg(test)]\nmod tests")
text="use crate::Value;\nuse serde::{Deserialize,Serialize};\nconst LIMIT:usize=262144;\n"+types+validators
# Expose the exact transport functions and private wire types inside this small
# test module. Frame wrapper is test glue only.
for code,name in [(oldcode,"before"),(newcode,"after")]:
 glue='''
#[derive(Default)]pub(crate) struct Scratch;
impl Scratch {
 pub(crate) fn send<T:Serialize>(&mut self,out:&mut impl Write,v:&T)->Result<()> {frame(out,v)}
 pub(crate) fn recv<T:DeserializeOwned>(&mut self,input:&mut impl Read)->Result<T>{receive(input)}
 pub(crate) fn capacity(&self)->usize{0}
}
'''  # Use concrete wire types from one exact definition for both transports.
 (outdir/(name+".rs")).write_text("use crate::{Result};\nuse serde::{de::DeserializeOwned,Serialize};\nuse std::io::{Read,Write};\nconst LIMIT:usize=262144;\n"+code+glue)
# Original type definitions exact; harness accesses only serde representations.
text=text.replace("struct Request {","pub(crate) struct Request {").replace("struct Reply {","pub(crate) struct Reply {").replace("fn valid_phases(","pub(crate) fn valid_phases(").replace("fn valid_result(","pub(crate) fn valid_result(")
text+='''\npub(crate) fn allowed(request:&Request)->bool{request.payload.allowed()}
pub(crate) fn header_match(request:&Request,reply:&Reply)->bool{request.header==reply.header}
'''
(outdir/'wire.rs').write_text(text)
