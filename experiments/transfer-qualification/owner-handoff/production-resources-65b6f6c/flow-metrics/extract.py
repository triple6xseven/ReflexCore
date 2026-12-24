from pathlib import Path
import sys
a,b,outdir=map(Path,sys.argv[1:])
def extract(text,start,end):
    return text[text.index(start):text.index(end,text.index(start))]
original,candidate=a.read_text(),b.read_text()
# No effect/identity/admission changes outside the isolated response collection
# and moving the retained report strings; prove exact source restoration.
helper=extract(candidate,"// The dispatch response is owned","fn execute_flow(")
old_lines=extract(original,'                    if let Some(sample) = response.get("phases")','                    if last_status == "action_error"')
new_lines='                    (last_status, last_verification) = take_attempt_report(response, &mut phases);\n'
assert candidate.replace(helper,"").replace(new_lines,old_lines).replace(
    "status: last_status,\n            verification: last_verification,",
    "status: last_status.clone(),\n            verification: last_verification.clone(),"
).replace('        let recorded = final_report.steps.last().expect("step report was just appended");\n',"").replace(
    "step.action, recorded.status, recorded.verification, attempt_count",
    "step.action, last_status, last_verification, attempt_count"
).replace("match (recorded.status.as_str(), &pending)","match (last_status.as_str(), &pending)")==original
for text,name in [(original,"before"),(candidate,"after")]:
    structs=extract(text,"#[derive(Debug, Clone, Deserialize)]","fn now_ms()")
    methods=extract(text,"fn now_ms()","// Windows named mutex")
    pending=extract(text,"#[derive(PartialEq, Eq, Debug)]","fn save_report(")
    finish=extract(text,"fn finish_report(","fn save_benchmark_report(")
    engine=extract(text,"fn execute_scoped_flow(","fn fixture_window(")
    # Exact baseline's three original statements in same lexical context.
    adapter='''fn take_attempt_report(response:serde_json::Value, phases:&mut Vec<serde_json::Value>)->(String,String) {
    let last_status;
    let last_verification;
'''+old_lines+'''    (last_status,last_verification)
}
''' if name=="before" else helper
    code='''#![allow(dead_code)]
use serde::{Deserialize,Serialize};
use std::{time::{Duration,Instant,SystemTime,UNIX_EPOCH},thread};
use crate::{task_integrity,Fault,Result};
use crate::input;
const SCHEMA:&str="reflexcore.flow.v1";
const REPORT:&str="synthetic-report";
'''+structs+methods+pending+finish+adapter+engine+'''
fn save_report(report:&FlowReport,owned:bool)->Result<()> {
    crate::save_synthetic_report(serde_json::to_value(report)?,owned)
}
pub(super) fn attempt(response:serde_json::Value,phases:&mut Vec<serde_json::Value>)->(String,String) {
    take_attempt_report(response,phases)
}
pub(super) fn run(json:&str,target:Option<(&str,u32)>,owned:bool)->Result<()> {
    execute_scoped_flow(&parse_flow(json)?,target,owned,Some(3))
}
'''
    (outdir/(name+".rs")).write_text(code)
