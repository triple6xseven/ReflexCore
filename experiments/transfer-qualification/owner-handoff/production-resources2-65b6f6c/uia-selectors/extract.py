from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def cut(text,start,end):
    return text[text.index(start):text.index(end,text.index(start))]
original,candidate=a.read_text(),b.read_text()
old=cut(original,"fn matches(","fn label(")
new=cut(candidate,"// Only immutable request text is prepared.","fn label(")
# Confirm literally no traversal, timing gate, authority, mutation or verifier
# code changes outside this one prepared-request construction and call.
assert candidate.replace(new,old).replace("    let selectors = Selectors::new(req);\n","").replace(
    "matches(&frame.element, &frame.path, &selectors)","matches(&frame.element, &frame.path, &req)"
)==original
for name,body in [("before",old),("after",new)]:
    wrap='''pub(super) fn scan(req:&Value, nodes:&[(IUIAutomationElement,String)]) -> usize {
 let mut n=0; for (e,p) in nodes { if matches(e,p,req) {n+=1}} n
}
pub(super) fn check(e:&IUIAutomationElement,p:&str,r:&Value) -> bool {matches(e,p,r)}
''' if name=="before" else '''pub(super) fn scan(req:&Value, nodes:&[(IUIAutomationElement,String)]) -> usize {
 let selectors=Selectors::new(req);let mut n=0;for(e,p)in nodes{if matches(e,p,&selectors){n+=1}}n
}
pub(super) fn check(e:&IUIAutomationElement,p:&str,r:&Value) -> bool {matches(e,p,&Selectors::new(r))}
pub(super) fn recheck(e:&mut IUIAutomationElement,req:&Value) -> (bool,bool) {
 let selectors=Selectors::new(req);let first=matches(e,"0",&selectors);e.name="other".encode_utf16().collect();
 (first,matches(e,"0",&selectors))
}
'''
    (outdir/(name+".rs")).write_text("use crate::{Value,IUIAutomationElement};\n"+body+wrap)
