use portable_progress_review::*;
fn scope(id:&str)->Scope{Scope{run_id:id.into(),session_id:"x".into(),generation:1,goal_id:"g".into()}}
fn cfg()->Policy{Policy{min_samples:3,min_plateau_ms:400,max_gap_ms:250,max_age_ms:100}}
fn event(sc:&Scope,source:&str,i:u64,t:i64)->Result<Sample,AdapterError>{
 let b=serde_json::to_vec(&serde_json::json!({"schema":"reflexcore.world.labels.v1","source":source,"status":"observed","generation":1,"sequence":1+i*3,"captured":t})).unwrap();
 project_labels_shadow(&b,source,sc,i,t,Some(1),5)
}
fn receipt(s:&[Sample])->WindowSeal{let cutoff=s[2].available_ms;WindowSeal{scope:s[0].scope.clone(),decision_cutoff_ms:cutoff,first_seq:0,last_seq:2,attempted:3,closed_at_ms:cutoff}}
fn classify(s:&[Sample],seal:WindowSeal)->Result<Review,Refusal>{review(&s[0].scope,cfg(),s[2].available_ms,EvidenceKind::ShadowOnly,seal,s)}
fn three(sc:&Scope,ts:[i64;3])->Vec<Sample>{ts.into_iter().enumerate().map(|(i,t)|event(sc,"x",i as u64,t).unwrap()).collect()}
#[test] fn exact_100ns_sweep(){let mut n=0;
 for start in [0,1,1000,9999]{for span in [3_990_001,3_999_999,4_000_000,4_000_001,4_009_999]{for first_gap in [1_500_000,1_990_001,2_000_000,2_499_999,2_500_000,2_500_001,2_509_999]{
 let s=three(&scope("a"),[start,start+first_gap,start+span]);let got=classify(&s,receipt(&s)).map(|r|r.observation);
 let want=if first_gap>2_500_000||span-first_gap>2_500_000{Err(Refusal::Gap)}else if span<4_000_000{Ok(Observation::ShortOrUnanchored)}else{Ok(Observation::ObservedPlateau)};
 assert_eq!(got,want,"start {start} gap {first_gap} span {span}");n+=1;
 }}} assert_eq!(n,140);
}
#[test] fn all_three_old_acceptances_are_closed(){let sc=scope("a");let s=three(&sc,[9999,2_000_000,4_000_000]);assert_eq!(classify(&s,receipt(&s)).unwrap().observation,Observation::ShortOrUnanchored);
 let s=three(&sc,[0,2_509_999,4_000_000]);assert_eq!(classify(&s,receipt(&s)),Err(Refusal::Gap));
 let a=three(&sc,[0,2_000_000,4_000_000]);let b=three(&scope("b"),[0,2_000_000,4_000_000]);assert_eq!(classify(&b,receipt(&a)),Err(Refusal::SealMismatch));
 assert_eq!(event(&sc,"y",1,2_000_000),Err(AdapterError::Foreign));
 let mut old=receipt(&a);old.closed_at_ms-=1;assert_eq!(classify(&a,old),Err(Refusal::SealMismatch));
 let mut old=receipt(&a);old.decision_cutoff_ms-=1;assert_eq!(classify(&a,old),Err(Refusal::SealMismatch));
}
