use portable_progress_review::*;
fn scope(id:&str)->Scope{Scope{run_id:id.into(),session_id:"s".into(),generation:1,goal_id:"g".into()}}
fn cfg()->Policy{Policy{min_samples:3,min_plateau_ms:400,max_gap_ms:250,max_age_ms:100}}
fn event(sc:&Scope,source:&str,i:u64,t:i64)->Sample{
 let b=serde_json::to_vec(&serde_json::json!({"schema":"reflexcore.world.labels.v1","source":source,"status":"observed","generation":1,"sequence":i+1,"captured":t})).unwrap();
 project_labels_shadow(&b,source,sc,i,t,Some(1),5).unwrap()
}
fn receipt(s:&[Sample])->WindowSeal{WindowSeal{first_seq:0,last_seq:2,attempted:3,closed_at_ms:s[2].available_ms}}
fn classify(s:&[Sample],seal:WindowSeal)->Result<Review,Refusal>{review(&s[0].scope,cfg(),s[2].available_ms,EvidenceKind::ShadowOnly,seal,s)}
#[test] fn exact_elapsed_is_below_threshold_but_floor_delta_qualifies(){
 let ts=[9999,2_000_000,4_000_000]; let s:Vec<_>=ts.iter().enumerate().map(|(i,&t)|event(&scope("a"),"x",i as u64,t)).collect();
 assert!(ts[2]-ts[0]<400*10_000);assert_eq!(classify(&s,receipt(&s)).unwrap().observation,Observation::ObservedPlateau);
}
#[test] fn exact_intermediate_gap_exceeds_policy_but_floor_delta_qualifies(){
 let ts=[0,2_509_999,4_000_000]; let s:Vec<_>=ts.iter().enumerate().map(|(i,&t)|event(&scope("a"),"x",i as u64,t)).collect();
 assert!(ts[1]-ts[0]>250*10_000);assert_eq!(classify(&s,receipt(&s)).unwrap().observation,Observation::ObservedPlateau);
}
#[test] fn unrelated_owner_seal_and_mixed_raw_sources_qualify(){
 let ts=[0,2_000_000,4_000_000];let a:Vec<_>=ts.iter().enumerate().map(|(i,&t)|event(&scope("a"),"x",i as u64,t)).collect();
 let b:Vec<_>=ts.iter().enumerate().map(|(i,&t)|event(&scope("b"),if i==1{"y"}else{"x"},i as u64,t)).collect();
 assert_ne!(a[1].scope,b[1].scope);assert_eq!(classify(&b,receipt(&a)).unwrap().observation,Observation::ObservedPlateau);
}
