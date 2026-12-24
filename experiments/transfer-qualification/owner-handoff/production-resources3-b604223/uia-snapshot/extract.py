from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def cut(text,start,end):
    return text[text.index(start):text.index(end,text.index(start))]
original=(a/'uia_explorer.rs').read_text();candidate=(b/'uia_explorer.rs').read_text()
privacy_old=(a/'privacy.rs').read_text();privacy_new=(b/'privacy.rs').read_text()
oldstruct=cut(original,"#[derive(Serialize)]\nstruct ElementInfo","\nstruct Pending")
newstruct=cut(candidate,"// Keep the existing alphabetical JSON field ordering","\nstruct Pending")
oldworker=cut(original,"    let mut report = json!({\n        \"schema\": \"reflexcore.uia.v1\",","    Ok(())\n}")
newworker=cut(candidate,"    let bytes = snapshot_bytes(","    Ok(())\n}")
oldpending=cut(original,"struct Pending","fn walker_for(")
newpending=cut(candidate,"struct Pending","fn walker_for(")
# Confirm literally no traversal/budget/parent process/publication behavior changes
# outside private node storage and output encoding.
assert candidate.replace(newstruct,oldstruct).replace(newpending,oldpending).replace(newworker,oldworker)==original
for text,name,privacy in [(original,"before",privacy_old),(candidate,"after",privacy_new)]:
    structs=oldstruct if name=="before" else newstruct
    pending=oldpending if name=="before" else newpending
    if name=="before":
        # Exact old worker encoding lines with clock values provided by caller,
        # writer returned to harness; namespace only selects the original sanitizer.
        body=oldworker.replace("unix_ms()?","timestamp").replace("started.elapsed().as_millis()","capture")
        body=body.replace("crate::privacy::","crate::privacy_before::").replace('    fs::write(output, serde_json::to_vec_pretty(&report)?)?;','    Ok(serde_json::to_vec_pretty(&report)?)')
        encode='''fn snapshot_bytes(hwnd:usize,view:&str,nodes:&[ElementInfo],stop_reason:Option<&str>,timestamp:u128,capture:u128)->Result<Vec<u8>> {
'''+body+'''\n}
'''
    else: encode=''
    wrapper='''
pub(super) struct Prepared(Vec<ElementInfo>);
pub(super) fn prepare(rows:&[(IUIAutomationElement,String,usize,Option<usize>)]) -> Prepared {
 let nodes=rows.iter().enumerate().map(|(i,(element,path,depth,parent))| {
     let frame=Pending{element:element.clone(),path:path.clone(),depth:*depth,parent:*parent};
     describe(&frame.element,i,&frame)
 }).collect();
 Prepared(nodes)
}
pub(super) fn encode(rows:&Prepared,view:&str,stop:Option<&str>)->Result<Vec<u8>> {
 snapshot_bytes(0xaa,view,&rows.0,stop,1234,567)
}
'''
    imports="use crate::{json,IUIAutomationElement,Result};\n" if name=="before" else "use crate::{Value,json,IUIAutomationElement,Result};\n"
    (outdir/(name+".rs")).write_text(imports+"use serde::Serialize;\n"+structs+"\n"+pending+encode+wrapper)
    # Inner documentation is kept legal by changing comment marker only.
    (outdir/("privacy_"+name+".rs")).write_text(privacy)
