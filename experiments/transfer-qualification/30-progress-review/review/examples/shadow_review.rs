//! Offline preview only. Input must contain locally redacted metadata and the
//! owner's reviewed benign scalar, never raw OCR labels, screenshots or inputs.
use portable_progress_review::*;
use serde::Deserialize;
use std::io::Read;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema:String,source:String,status:String,generation:u64,sequence:u64,captured:i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {header:Header,attempt_seq:u64, available_100ns:i64, reviewed_completed:Option<u32>}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {scope:Scope,expected_source:String,total:u32,policy:Policy,cutoff_ms:u64,seal:WindowSeal,frames:Vec<Frame>}
fn main() -> Result<(),Box<dyn std::error::Error>>{
 let mut bytes=Vec::new();std::io::stdin().take(262_145).read_to_end(&mut bytes)?;
 if bytes.len()>262_144{return Err("preview input capped at 256KiB".into());}
 let panel:Panel=serde_json::from_slice(&bytes)?;
 if panel.frames.len()>MAX_SAMPLES{return Err("too many attempts".into());}
 let mut samples=Vec::with_capacity(panel.frames.len());
 for f in panel.frames {
  let h=f.header;
  let header=serde_json::to_vec(&serde_json::json!({"schema":h.schema,"source":h.source,"status":h.status,"generation":h.generation,"sequence":h.sequence,"captured":h.captured}))?;
  match project_labels_shadow(&header,&panel.expected_source,&panel.scope,f.attempt_seq,f.available_100ns,f.reviewed_completed,panel.total){
   Ok(s)=>samples.push(s),
   Err(reason)=>{println!("{}",serde_json::json!({"mode":"shadow_only","refusal":reason,"execution":false,"training":false}));return Ok(());}
  }
 }
 let result=review(&panel.scope,panel.policy,panel.cutoff_ms,EvidenceKind::ShadowOnly,panel.seal,&samples);
 let out=match result{Ok(r)=>serde_json::json!({"mode":"shadow_only","review":r,"execution":false,"training":false}),Err(e)=>serde_json::json!({"mode":"shadow_only","refusal":e,"execution":false,"training":false})};
 println!("{}",serde_json::to_string_pretty(&out)?);Ok(())
}
