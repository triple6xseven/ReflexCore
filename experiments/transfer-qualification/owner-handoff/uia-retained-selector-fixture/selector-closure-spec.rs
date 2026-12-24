
fn inspect_worker_receipt(report:&serde_json::Value, include_prior:Option<u64>)->(Outcome,Reason,Option<bool>,router::Route,router::Why) {
    let base=Instant::now();
    let mut index=Index::new(Freshness{value_ms:100,element_ms:100,..Freshness::default()},base).unwrap();
    let slot=open(&mut index,None,base);
    let (at,seq)=if let Some(ms)=include_prior{
       index.ingest(frame(&index,slot,1,base,facts(true)),base).unwrap();
       (base+Duration::from_millis(ms),2)
    }else{(base,1)};
    let (element,value)=classify_ui(report["status"].as_str());
    let current=Facts{output_element:element,output_value:value,..facts(true)};
    index.ingest(frame(&index,slot,seq,at,current),at).unwrap();
    let p=inspect(&mut index,slot,at,Goal::ConfirmExpected);
    let applicable=if p.route.is_some(){Applicability::CurrentForInspection}else{Applicability::NoProposal};
    let route=router::policy(&p,applicable);
    println!("status={}, raw UI={value:?}, prior={include_prior:?}, outcome={:?}, reason={:?}, reconciliation={:?}, router={:?}/{:?}",report["status"],p.outcome,p.reason,p.reconciliation,route.outcome,route.reason);
    if p.outcome!=Outcome::GoalAlreadySatisfied{assert!(p.route.is_none())}
    (p.outcome,p.reason,p.input.map(|f| f.truth),route.outcome,route.reason)
}
#[test]
fn metadata_errors_are_unknown_and_never_derive_truth_on_new_owner_patch() {
    for case in ["current_name_failure","possible_duplicate","direct_metadata_failure","id_failure","kind_failure"] {
       let (receipt, reads)=crate::worker::report_for_case(case);
       assert_eq!(receipt["status"],"scan_incomplete");
       assert_eq!(receipt["scan_complete"],false);
       assert_eq!(reads,0);
       let (element,value)=classify_ui(receipt["status"].as_str());
       assert_eq!(element,Fact::Unknown{reason:ObservationReason::TraversalBudget});
       assert_eq!(value,Fact::Unknown{reason:ObservationReason::TraversalBudget});
       for prior in [None,Some(99),Some(101)]{
          let (outcome,reason,truth,route,why)=inspect_worker_receipt(&receipt,prior);
          assert_eq!(outcome,Outcome::FreshObservationRequired);
          assert_eq!(reason,Reason::InsufficientEvidence);
          assert_eq!(truth,None);
          match prior {
             Some(101)=>assert_eq!((route,why),(router::Route::RefreshObservation,router::Why::EvidenceExpired)),
             _=>assert_eq!((route,why),(router::Route::Blocked,router::Why::MissingEvidence))
          }
       }
    }
}
#[test]
fn healthy_ui_observation_controls_and_ambiguous_generation_policy_stay_separate() {
    for case in ["verified","different","missing","ambiguous"]{
       let (receipt,_)=crate::worker::report_for_case(case);
       for prior in [None,Some(99),Some(101)]{
          let (outcome,reason,truth,route,why)=inspect_worker_receipt(&receipt,prior);
          match case {
            "verified"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::GoalAlreadySatisfied,Reason::ExpectedConfirmed,Some(true),router::Route::ReflexSatisfied,router::Why::Satisfied)),
            "different"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::PlanningBlocked,Reason::ReconciliationConflict,None,router::Route::Blocked,router::Why::EvidenceConflict)),
            "ambiguous"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::PlanningBlocked,Reason::AmbiguousEvidence,None,router::Route::Blocked,router::Why::AmbiguousOwner)),
            "missing"=>{assert_eq!(truth,None);assert!(outcome!=Outcome::GoalAlreadySatisfied)},
            _=>unreachable!()
          }
       }
    }
}
#[test]
fn independent_selector_drift_counterexample_after_metadata_patch() {
    for case in ["name_changes_during_label","name_fails_during_label"]{
       let (receipt, reads)=crate::worker::report_for_case(case);
       println!("drift baseline status={}, diagnostics name={}, readbacks={reads}",receipt["status"],receipt["matches"][0]["name"]);
       assert_eq!(receipt["status"],"scan_incomplete","own observed identity changed before verification");
       assert_eq!(reads,0);
    }
}
#[test]
fn independent_selector_drift_exposes_current_planning_impact_and_proposed_recheck() {
    for case in ["name_changes_during_label","name_fails_during_label"]{
       let (receipt, reads)=crate::worker::report_for_case(case);
       assert_eq!(receipt["status"],"assertion_passed");
       assert_eq!(reads,1);
       assert_eq!(inspect_worker_receipt(&receipt,None).0,Outcome::GoalAlreadySatisfied);
       let (refused,reads)=crate::worker_with_recheck::report_for_case(case);
       println!("recheck candidate status={}, readbacks={reads}",refused["status"]);
       assert_eq!(refused["status"],"scan_incomplete");
       assert_eq!(reads,0);
       assert_eq!(inspect_worker_receipt(&refused,None).0,Outcome::FreshObservationRequired);
    }
}
