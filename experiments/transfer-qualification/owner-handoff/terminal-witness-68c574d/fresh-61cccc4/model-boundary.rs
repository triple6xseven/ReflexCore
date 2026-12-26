pub mod contract;
pub mod risk_evidence;
pub mod progression_receipts;
pub mod risk_model {
 #[derive(Clone, Debug)]
 pub struct RiskSample {pub features:[f32;18], pub actual_lift:f32, pub new_stop:bool}
}
pub mod selective_policy {
 #[derive(Clone, Copy, Debug)]
 pub struct Proposal {pub baseline_id:u8, pub learned_id:u8, pub predicted_lift:f64,pub predicted_stop_delta:f64}
}
#[cfg(test)]
mod boundary {
 use super::{contract::*,risk_evidence::{PairReceipt, verify_pair},selective_policy::Proposal,progression_receipts::collect};
 use std::collections::BTreeSet;
 fn candidates()->Vec<Candidate>{vec![Candidate{id:0,legal:true,features:[0.5;8]},Candidate{id:1,legal:true,features:[0.5;8]}]}
 fn observation()->Observation{Observation{id:7,panel:Panel::TargetAdapt,candidates:candidates()}}
 fn witnessed()->Witness{Witness::Verified(Outcome{metrics:[0.5,0.5,0.5,0.0]})}
 #[test] fn identical_visible_values_without_same_run_proof(){
    // Two physically different verifier outputs. Interchange their labels without
    // changing the observed proposal; absence of a run field makes both associations
    // structurally valid. The binary indicator here is only for the finite demo,
    // not a conversion rule for real four-metric transfer.
    let folder=std::env::temp_dir().join(format!("owned-receipt-test-{}",std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let a=folder.join("owned-a"); let b=folder.join("owned-b");
    std::fs::write(&a,b"desired").unwrap();std::fs::write(&b,b"other").unwrap();
    let check=|p| {let matches=std::fs::read(p).unwrap()==b"desired"; Witness::Verified(Outcome{metrics:[if matches{1.}else{0.},0.,0.,0.]})};
    let project=|_run:u64,witness:Witness| Episode{observation:observation(),chosen_id:0,witness};
    let collect_one=|e:Episode| collect(&[e],&mut BTreeSet::new()).unwrap();
    let genuine=collect_one(project(101,check(&a)));
    let wrong=collect_one(project(101,check(&b)));
    let other=collect_one(project(202,check(&b)));
    assert_eq!((genuine.verified,wrong.verified,other.verified),(1,1,1));
    assert_ne!(genuine.receipt_sha256,wrong.receipt_sha256);
    assert_eq!(wrong.receipt_sha256,other.receipt_sha256);
    for f in [a,b]{std::fs::remove_file(f).unwrap();} std::fs::remove_dir(folder).unwrap();
 }
 #[test] fn cannot_turn_one_verified_arm_into_paired_supervision(){
    let obs=observation();
    let p= PairReceipt{observation:obs.clone(),proposal:Proposal{baseline_id:0,learned_id:1,predicted_lift:0.1,predicted_stop_delta:0.0},
    baseline:Episode{observation:obs.clone(),chosen_id:0,witness:witnessed()},
    challenger:Episode{observation:obs,chosen_id:1,witness:Witness::Unknown}};
    assert_eq!(verify_pair(&p).unwrap_err(),"Risk pair witness classes disagree");
 }
}

