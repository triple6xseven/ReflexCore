//! Runs on generated fixture receipts only. Virtual ticks represent completed
//! synchronous fixture reads (availability == capture). No external authority.
use portable_progress_review::*;
use serde_json::{Value,json};
use std::collections::BTreeMap;
fn sample(v:&Value,is_file:bool)->Sample {
 let strv=|k:&str|v[k].as_str().unwrap().to_owned();
 let u=|k:&str|v[k].as_u64().unwrap();
 let status=match v["status"].as_str().unwrap(){"verified"=>Status::Verified,"cancelled"=>Status::Cancelled,"unknown"=>Status::Unknown,_=>Status::Pending};
 Sample{scope:Scope{run_id:strv("run_id"),session_id:strv("session_id"),goal_id:strv("goal_id"),generation:u("generation")},seq:u("seq"),source_seq:None,captured_ms:u("tick_ms"),available_ms:u("tick_ms"),captured_100ns:None,available_100ns:None,total:u("total").try_into().unwrap(),completed:v["completed"].as_u64().map(|n|n.try_into().unwrap()),state_token:if is_file{v["member_mask"].as_u64()}else{None},status,provenance:match v["provenance"].as_str(){Some("independent_readback")=>Provenance::IndependentReadback,_=>Provenance::AdapterStatus}}
}
fn at(samples:&[Sample],policy:Policy)->Value{
 if samples.is_empty(){return json!({"refusal":"empty_fixture"});}
 let s=&samples[0].scope;let last=samples.last().unwrap();
 let seal=WindowSeal{scope:s.clone(),decision_cutoff_ms:last.available_ms,first_seq:samples[0].seq,last_seq:last.seq,attempted:samples.len(),closed_at_ms:last.available_ms};
 match review(s,policy,last.available_ms,EvidenceKind::Independent,seal,samples){Ok(r)=>json!({"review":r}),Err(e)=>json!({"refusal":e})}
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args=std::env::args().skip(1).collect::<Vec<_>>();assert_eq!(args.len(),2,"generated file receipts and SQL frames");
 let files:Value=serde_json::from_slice(&std::fs::read(&args[0])?)?;
 let mut file_results=Vec::new();
 for row in files["rows"].as_array().unwrap() {
  let ss=row["observations"].as_array().unwrap().iter().map(|v|sample(v,true)).collect::<Vec<_>>();
  let policy=Policy{min_samples:3,min_plateau_ms:400,max_gap_ms:500,max_age_ms:100};
  file_results.push(json!({"scenario":row["scenario"],"strategy":row["strategy"],"first_three":at(&ss[..ss.len().min(3)],policy),"final":at(&ss,policy),"fixture_success":row["success"]}));
 }
 let mut groups=BTreeMap::<String,Vec<Sample>>::new();
 for line in std::fs::read_to_string(&args[1])?.lines(){let v:Value=serde_json::from_str(line)?;groups.entry(v["task"].as_str().unwrap().to_owned()).or_default().push(sample(&v,false));}
 let mut sql=Vec::new();
 for (key,ss) in groups {let policy=Policy{min_samples:3,min_plateau_ms:300,max_gap_ms:150,max_age_ms:100};sql.push(json!({"fixture_case":key,"first_four":at(&ss[..ss.len().min(4)],policy),"final":at(&ss,policy)}));}
 println!("{}",serde_json::to_string_pretty(&json!({"scope":"owned-generated-fixtures, synchronous virtual availability; not training evidence from Game X","file_count":file_results.len(),"sql_count":sql.len(),"files":file_results,"sql":sql}))?);Ok(())
}
