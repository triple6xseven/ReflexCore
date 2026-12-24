//! Review-only portable progress evidence. No actuator, no training or authority.
//! A trusted owner must establish scope and independent readback outside this module.
use serde::{Deserialize, Serialize};

pub const MAX_SAMPLES: usize = 256;
pub const MAX_LABEL_BYTES: usize = 32 * 1024;
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub run_id: String,
    pub session_id: String,
    pub generation: u64,
    pub goal_id: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status { Verified, Observed, Pending, Unknown, Cancelled }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provenance { IndependentReadback, AdapterStatus }
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub scope: Scope,
    /// Scheduler attempt ordinal (not the camera frame number).
    pub seq: u64,
    pub source_seq: Option<u64>,
    pub captured_ms: u64,
    pub available_ms: u64,
    /// Optional exact same-clock source timestamps. Keep QPC precision through
    /// threshold comparisons; the millisecond projections are conservative.
    pub captured_100ns: Option<u64>,
    pub available_100ns: Option<u64>,
    pub total: u32,
    pub completed: Option<u32>,
    // Optional bounded identity of the verified completed set, not raw content.
    pub state_token: Option<u64>,
    pub status: Status,
    pub provenance: Provenance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind { Independent, ShadowOnly }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub min_samples: usize,
    pub min_plateau_ms: u64,
    pub max_gap_ms: u64,
    pub max_age_ms: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WindowSeal {
    pub scope: Scope,
    pub decision_cutoff_ms: u64,
    pub first_seq: u64,
    pub last_seq: u64,
    pub attempted: usize,
    pub closed_at_ms: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    Advancing, ObservedPlateau, CompleteObserved, ShortOrUnanchored,
    ChangedWithoutGain, Regressed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    InvalidPolicy, InvalidScope, TooFewOrMany, Cancelled, Unsettled,
    WrongProvenance, ScopeChanged, Clock, Stale, Gap, Order, InvalidCount,
    IncompleteStateToken, SealMismatch,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    pub kind: EvidenceKind,
    pub observation: Observation,
    pub observed_elapsed_ms: u64,
    pub observations: usize,
    pub initial_completed: u32,
    pub latest_completed: u32,
    pub total: u32,
    pub last_sequence: u64,
    pub membership_tracked: bool,
    // Facts only. Neither a recovery permission nor a future-outcome label.
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
}
fn valid_scope(s: &Scope) -> bool {
    s.generation != 0 && valid_id(&s.run_id) && valid_id(&s.session_id) && valid_id(&s.goal_id)
}
fn exact_times(s:&Sample)->Result<(u128,u128),Refusal>{
    match (s.captured_100ns,s.available_100ns) {
        (None,None)=>Ok((s.captured_ms as u128*10_000,s.available_ms as u128*10_000)),
        (Some(c),Some(a)) if c/10_000==s.captured_ms && a.div_ceil(10_000)==s.available_ms => Ok((c as u128,a as u128)),
        _=>Err(Refusal::Clock),
    }
}
pub fn review(
    expected: &Scope, policy: Policy, decision_cutoff_ms: u64,
    kind: EvidenceKind, seal: WindowSeal, samples: &[Sample],
) -> Result<Review, Refusal> {
    if !valid_scope(expected) { return Err(Refusal::InvalidScope); }
    if policy.min_samples < 2 || policy.min_samples > MAX_SAMPLES
        || policy.min_plateau_ms == 0 || policy.max_gap_ms == 0 || policy.max_age_ms == 0 {
        return Err(Refusal::InvalidPolicy);
    }
    if !(policy.min_samples..=MAX_SAMPLES).contains(&samples.len()) {return Err(Refusal::TooFewOrMany);}
    // Stop anywhere for this exact run/goal dominates progress, even if a
    // producer later appends an "observed" frame. External owner latches Stop.
    if samples.iter().any(|s| &s.scope == expected && s.status == Status::Cancelled) {
        return Err(Refusal::Cancelled);
    }
    // This is a supplied owner seal, not a cryptographic attestation.
    // The independently owned scheduler must count every attempted reading.
    if &seal.scope != expected || seal.decision_cutoff_ms != decision_cutoff_ms || seal.attempted != samples.len() || seal.first_seq != samples[0].seq
        || seal.last_seq != samples[samples.len()-1].seq
        || seal.closed_at_ms != decision_cutoff_ms
        || seal.closed_at_ms < samples[samples.len()-1].available_ms
        || seal.last_seq.checked_sub(seal.first_seq).and_then(|n| n.checked_add(1)) != Some(seal.attempted as u64) {
        return Err(Refusal::SealMismatch);
    }
    let mut previous: Option<(&Sample,u32)> = None;
    let mut observed_change = false;
    let mut observed_regression = false;
    let mut observed_gain = false;
    let mut last_gain = None;
    let cutoff=decision_cutoff_ms as u128*10_000;
    let max_age=policy.max_age_ms as u128*10_000;
    let max_gap=policy.max_gap_ms as u128*10_000;
    for s in samples {
        if &s.scope != expected { return Err(Refusal::ScopeChanged); }
        match (kind,s.provenance,s.status) {
            (EvidenceKind::Independent,Provenance::IndependentReadback,Status::Verified) |
            (EvidenceKind::ShadowOnly,Provenance::AdapterStatus,Status::Observed) => (),
            (_,_,Status::Pending | Status::Unknown | Status::Cancelled) => return Err(Refusal::Unsettled),
            _ => return Err(Refusal::WrongProvenance),
        }
        let count = s.completed.ok_or(Refusal::InvalidCount)?;
        if s.total==0 || count>s.total || s.total!=samples[0].total {return Err(Refusal::InvalidCount);}
        // Availability by decision cutoff is distinct from capture.
        let (captured,available)=exact_times(s)?;
        if captured>available || available>cutoff {return Err(Refusal::Clock);}
        if available-captured>max_age {return Err(Refusal::Stale);}
        if s.captured_100ns.is_some()!=samples[0].captured_100ns.is_some(){return Err(Refusal::Clock);}
        if s.source_seq.is_some()!=samples[0].source_seq.is_some() {return Err(Refusal::Order);}
        if s.state_token.is_some()!=samples[0].state_token.is_some() {return Err(Refusal::IncompleteStateToken);}
        if let Some((p,earlier))=previous {
            let (prior_capture,prior_available)=exact_times(p)?;
            if captured<=prior_capture || available<prior_available || s.seq<=p.seq {return Err(Refusal::Order);}
            if p.source_seq.zip(s.source_seq).is_some_and(|(a,b)|b<=a) {return Err(Refusal::Order);}
            if p.seq.checked_add(1)!=Some(s.seq) || captured-prior_capture>max_gap {return Err(Refusal::Gap);}
            if count<earlier {observed_regression=true;}
            if count>earlier {observed_gain=true;last_gain=Some(captured);}
            if count==earlier && s.state_token!=p.state_token {observed_change=true;}
        }
        previous=Some((s,count));
    }
    let (last,count)=previous.expect("bounded nonempty");
    let (last_capture,_)=exact_times(last)?;
    if cutoff-last_capture>max_age {return Err(Refusal::Stale);}
    let elapsed_ticks=last_capture-last_gain.unwrap_or(exact_times(&samples[0])?.0);
    let elapsed=(elapsed_ticks/10_000) as u64;
    let observation=if observed_regression {Observation::Regressed}
        else if observed_change {Observation::ChangedWithoutGain}
        else if count==last.total {Observation::CompleteObserved}
        else if elapsed_ticks>=policy.min_plateau_ms as u128*10_000 {Observation::ObservedPlateau}
        else if observed_gain {Observation::Advancing}
        else {Observation::ShortOrUnanchored};
    Ok(Review{kind,observation,observed_elapsed_ms:elapsed,observations:samples.len(),initial_completed:samples[0].completed.unwrap(),latest_completed:count,total:last.total,last_sequence:last.seq,membership_tracked:last.state_token.is_some()})
}

// The existing ROW1 labels receipt header. Reading and raw labels are not
// copied into the normalized record. A supplied scalar must be reviewed by
// the local owner. This bridge does NOT authenticate JSON, pixels, or a goal.
#[derive(Deserialize)]
struct LabelsHeader {
    schema: String, source: String, status: String,
    generation: u64, sequence: u64, captured: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all="snake_case")]
pub enum AdapterError { TooLarge, Malformed, Foreign, Clock, InvalidCount }
pub fn project_labels_shadow(
    bytes: &[u8], expected_source: &str, scope: &Scope,
    attempt_seq: u64, available_100ns: i64, reviewed_completed: Option<u32>, total: u32,
) -> Result<Sample,AdapterError> {
    if bytes.is_empty() || bytes.len()>MAX_LABEL_BYTES {return Err(AdapterError::TooLarge);}
    if bytes.iter().find(|b|!b.is_ascii_whitespace())!=Some(&b'{') {return Err(AdapterError::Malformed);}
    if !valid_scope(scope) || !valid_id(expected_source) || scope.session_id != expected_source {return Err(AdapterError::Foreign);}
    let frame: LabelsHeader=serde_json::from_slice(bytes).map_err(|_|AdapterError::Malformed)?;
    if frame.schema!="reflexcore.world.labels.v1" || frame.source!=expected_source || frame.generation!=scope.generation {
        return Err(AdapterError::Foreign);
    }
    if frame.captured<0 || available_100ns<frame.captured {return Err(AdapterError::Clock);}
    if total==0 || reviewed_completed.is_some_and(|v|v>total) {return Err(AdapterError::InvalidCount);}
    let (status,completed)=match frame.status.as_str(){
        "observed" if reviewed_completed.is_some() => (Status::Observed,reviewed_completed),
        "observed" | "unavailable" | "expired" => (Status::Unknown,None),
        _=>return Err(AdapterError::Malformed),
    };
    Ok(Sample{scope:scope.clone(),seq:attempt_seq,source_seq:Some(frame.sequence),captured_ms:(frame.captured/10_000) as u64,
        available_ms:(available_100ns as u64).div_ceil(10_000),captured_100ns:Some(frame.captured as u64),available_100ns:Some(available_100ns as u64),total,completed,state_token:None,status,provenance:Provenance::AdapterStatus})
}

#[cfg(test)]
mod tests{
use super::*;
fn scope()->Scope{Scope{run_id:"run".into(),session_id:"fixture-source".into(),generation:1,goal_id:"goal".into()}}
fn cfg()->Policy{Policy{min_samples:3,min_plateau_ms:400,max_gap_ms:250,max_age_ms:100}}
fn verified(i:u64,n:u32)->Sample{Sample{scope:scope(),seq:i,source_seq:None,captured_ms:i*200,available_ms:i*200+20,captured_100ns:None,available_100ns:None,total:8,completed:Some(n),state_token:Some(n as u64),status:Status::Verified,provenance:Provenance::IndependentReadback}}
fn seal(s:&[Sample])->WindowSeal{WindowSeal{scope:scope(),decision_cutoff_ms:s.last().unwrap().captured_ms+30,first_seq:s[0].seq,last_seq:s.last().unwrap().seq,attempted:s.len(),closed_at_ms:s.last().unwrap().captured_ms+30}}
fn call(s:&[Sample])->Result<Review,Refusal>{review(&scope(),cfg(),s.last().unwrap().captured_ms+30,EvidenceKind::Independent,seal(s),s)}
fn p()->Vec<Sample>{(0..3).map(|i|verified(i,1)).collect()}
#[test] fn plateau_is_only_observed_fact(){let r=call(&p()).unwrap();assert_eq!(r.observation,Observation::ObservedPlateau);assert_eq!(r.observed_elapsed_ms,400);}
#[test] fn gain_resets_clock(){let s=vec![verified(0,1),verified(1,1),verified(2,2)];let r=call(&s).unwrap();assert_eq!(r.observation,Observation::Advancing);assert_eq!(r.observed_elapsed_ms,0);}
#[test] fn complete_observed_not_terminal(){let s=vec![verified(0,6),verified(1,7),verified(2,8)];assert_eq!(call(&s).unwrap().observation,Observation::CompleteObserved);}
#[test] fn shorter_flat_prefix_unanchored(){let mut c=cfg();c.min_plateau_ms=1000;assert_eq!(review(&scope(),c,430,EvidenceKind::Independent,seal(&p()),&p()).unwrap().observation,Observation::ShortOrUnanchored);}
#[test] fn regression_and_changed_set_are_distinct(){let s=vec![verified(0,2),verified(1,1),verified(2,2)];assert_eq!(call(&s).unwrap().observation,Observation::Regressed);let mut s=p();s[1].state_token=Some(99);assert_eq!(call(&s).unwrap().observation,Observation::ChangedWithoutGain);}
#[test] fn refusal_controls(){let mut s=p();s[1].status=Status::Unknown;assert_eq!(call(&s),Err(Refusal::Unsettled));s=p();s[1].status=Status::Pending;assert_eq!(call(&s),Err(Refusal::Unsettled));s=p();s[1].status=Status::Cancelled;assert_eq!(call(&s),Err(Refusal::Cancelled));s=p();s[1].scope.generation=2;assert_eq!(call(&s),Err(Refusal::ScopeChanged));s=p();s[1].seq=0;assert_eq!(call(&s),Err(Refusal::Order));s=p();s[2].seq=3;assert_eq!(call(&s),Err(Refusal::SealMismatch));s=p();s[2].captured_ms=1000;s[2].available_ms=1020;assert_eq!(call(&s),Err(Refusal::Gap));s=p();s[1].available_ms=431;assert_eq!(call(&s),Err(Refusal::Clock));s=p();s[2].available_ms=399;assert_eq!(call(&s),Err(Refusal::Clock));s=p();s[1].available_ms=301;assert_eq!(call(&s),Err(Refusal::Stale));let mut stale_seal=seal(&p());stale_seal.decision_cutoff_ms=501;stale_seal.closed_at_ms=501;assert_eq!(review(&scope(),cfg(),501,EvidenceKind::Independent,stale_seal,&p()),Err(Refusal::Stale));s=p();s[1].completed=Some(9);assert_eq!(call(&s),Err(Refusal::InvalidCount));s=p();s[1].state_token=None;assert_eq!(call(&s),Err(Refusal::IncompleteStateToken));}
fn label(i:u64,status:&str)->Vec<u8>{serde_json::to_vec(&serde_json::json!({"schema":"reflexcore.world.labels.v1","source":"fixture-source","status":status,"generation":1,"sequence":i,"captured":i*2_000_000,"reading":{"labels":[{"text":"ignored synthetic fixture"}]} })).unwrap()}
#[test] fn labels_only_shadow(){let s:Vec<_>=(0..3).map(|i|project_labels_shadow(&label(i,"observed"),"fixture-source",&scope(),i,(i*2_000_000+200_000) as i64,Some(1),8).unwrap()).collect();assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s).unwrap().observation,Observation::ObservedPlateau);assert_eq!(call(&s),Err(Refusal::WrongProvenance));assert!(!serde_json::to_string(&s).unwrap().contains("ignored"));}
#[test] fn absent_label_is_gap_not_carried_forward(){let mut s:Vec<_>=(0..3).map(|i|project_labels_shadow(&label(i,"observed"),"fixture-source",&scope(),i,(i*2_000_000+200_000) as i64,Some(1),8).unwrap()).collect();s[1]=project_labels_shadow(&label(1,"observed"),"fixture-source",&scope(),1,2_200_000,None,8).unwrap();assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s),Err(Refusal::Unsettled));assert_eq!(s[1].completed,None);assert_eq!(project_labels_shadow(&label(1,"expired"),"fixture-source",&scope(),1,2_200_000,Some(1),8).unwrap().completed,None);}
#[test] fn wrong_header_refused(){assert_eq!(project_labels_shadow(&label(0,"observed"),"foreign",&scope(),0,20,Some(1),8),Err(AdapterError::Foreign));assert_eq!(project_labels_shadow(&label(1,"observed"),"fixture-source",&scope(),0,1,Some(1),8),Err(AdapterError::Clock));assert_eq!(project_labels_shadow(&vec![0;MAX_LABEL_BYTES+1],"fixture-source",&scope(),0,1,Some(1),8),Err(AdapterError::TooLarge));}
#[test] fn omitted_attempt_and_camera_skips(){
 let original=p();let full=seal(&original);let removed=vec![original[0].clone(),original[2].clone()];
 let mut policy=cfg();policy.min_samples=2;
 assert_eq!(review(&scope(),policy,430,EvidenceKind::Independent,full,&removed),Err(Refusal::SealMismatch));
 let s:Vec<_>=(0..3).map(|i|{let mut header:serde_json::Value=serde_json::from_slice(&label(i,"observed")).unwrap();header["sequence"]=serde_json::json!(i*7+1);project_labels_shadow(&serde_json::to_vec(&header).unwrap(),"fixture-source",&scope(),i,(i*2_000_000+200_000) as i64,Some(1),8).unwrap()}).collect();
 assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s).unwrap().observation,Observation::ObservedPlateau);
 let mut s=s;s[1].source_seq=s[0].source_seq;assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s),Err(Refusal::Order));
}
#[test] fn exact_qpc_fraction_cannot_fabricate_plateau_or_gap(){
 let stamps=[9999,2_000_000,4_000_000];
 let s:Vec<_>=stamps.into_iter().enumerate().map(|(i,t)|{
  let mut h:serde_json::Value=serde_json::from_slice(&label(i as u64,"observed")).unwrap();
  h["captured"]=serde_json::json!(t);
  project_labels_shadow(&serde_json::to_vec(&h).unwrap(),"fixture-source",&scope(),i as u64,t,Some(1),8).unwrap()
 }).collect();
 assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s).unwrap().observation,Observation::ShortOrUnanchored);
 let mut s=s;s[1].captured_100ns=Some(2_509_998);s[1].available_100ns=Some(2_509_998);s[1].captured_ms=250;s[1].available_ms=251;
 // Difference from 9999 is 249.9999ms. Set just beyond 250ms.
 s[1].captured_100ns=Some(2_510_000);s[1].available_100ns=Some(2_510_000);s[1].captured_ms=251;s[1].available_ms=251;
 assert_eq!(review(&scope(),cfg(),430,EvidenceKind::ShadowOnly,seal(&s),&s),Err(Refusal::Gap));
}
#[test] fn scope_and_cutoff_seal_cannot_be_reused(){
 let s=p();let mut b=seal(&s);b.scope.goal_id="foreign".into();
 assert_eq!(review(&scope(),cfg(),430,EvidenceKind::Independent,b,&s),Err(Refusal::SealMismatch));
 let mut b=seal(&s);b.decision_cutoff_ms=431;
 assert_eq!(review(&scope(),cfg(),430,EvidenceKind::Independent,b,&s),Err(Refusal::SealMismatch));
 let mut old=seal(&s);old.closed_at_ms=400;assert_eq!(review(&scope(),cfg(),430,EvidenceKind::Independent,old,&s),Err(Refusal::SealMismatch));
 assert_eq!(project_labels_shadow(&label(1,"observed"),"other",&scope(),1,2_200_000,Some(1),8),Err(AdapterError::Foreign));
}
#[test] fn identical_prefix_cannot_decide_future(){let identical=p();let slow=[identical.clone(),vec![verified(3,2)]].concat();let stuck=[identical.clone(),vec![verified(3,1)]].concat();assert_eq!(call(&identical).unwrap().observation,Observation::ObservedPlateau);assert_eq!(call(&slow).unwrap().observation,Observation::Advancing);assert_eq!(call(&stuck).unwrap().observation,Observation::ObservedPlateau);}
}
