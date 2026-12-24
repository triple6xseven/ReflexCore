use facts::*;

fn scope(gen: u64) -> Scope<'static> {
    Scope{run:"run",session:"session",generation:gen,goal:"task",clock:"qpc"}
}
fn dec(gen:u64,ord:u64,cutoff:u64)->Decision<'static>{Decision{scope:scope(gen),ordinal:ord,cutoff}}
fn gate(d:Decision<'static>)->Gate<'static>{Gate{decision:d,status:OwnerStatus::Active,budget:Budget{accounting:"owner-proof",remaining_reads:1,remaining_units:4,remaining_ticks:100}}}
fn req(predicate:Predicate<'static>)->Requirement<'static>{Requirement{key:Key{object:"owned-item",read_scope:"declared-scope",predicate},need:Need::Mandatory(Condition::AnyAnswer),rank:0,max_age:20}}
fn offer(d:Decision<'static>,r:Requirement<'static>)->Offer<'static>{Offer{decision:d,key:r.key,capability:"query",source:"owner",accounting:"owner-proof",permitted:true,read_only:true,kind:ReadKind::ExactObservation,max_units:Some(4),max_ticks:Some(10)}}
fn fact(d:Decision<'static>, r:Requirement<'static>, value:Answer, proof:Witness)->Fact<'static>{Fact{decision:d,key:r.key,captured:d.cutoff,available:d.cutoff,state:FactState::Known{value,proof}}}

#[test]
fn exact_answer_witness_grid() {
    let d=dec(1,1,100);let g=gate(d);
    let mut total=0;
    for (p,valid_values) in [(Predicate::Presence,[Answer::Present,Answer::Absent]),(Predicate::Equals{expected:"sha256"},[Answer::Matches,Answer::Differs]),(Predicate::Count{unit:"path_count"},[Answer::Count(0),Answer::Count(2)])] {
        let r=req(p);let o=offer(d,r);
        for value in [Answer::Present,Answer::Absent,Answer::Matches,Answer::Differs,Answer::Count(0),Answer::Count(2)] {
            for proof in [Witness::DirectExact,Witness::CompleteExact,Witness::Partial,Witness::Unreviewed] {
                let v=fact(d,r,value,proof);
                let admissible=valid_values.contains(&value) && (proof==Witness::CompleteExact || proof==Witness::DirectExact && value!=Answer::Absent && !matches!(value,Answer::Count(_)));
                let x=select(g,&[r],&[v],&[o],&[]);
                assert_eq!(matches!(x,Advice::NoRelevantGap),admissible, "{:?} {:?} {:?} {:?}",p, value,proof,x);
                if !admissible{assert!(matches!(x,Advice::Ask{why:Gap::InsufficientWitness,..}))}
                total+=1;
            }
        }
    }
    assert_eq!(total,72);
}

#[test]
fn different_generation_blocks_complete_negative() {
    let d=dec(1,1,100);let r=req(Predicate::Presence);let o=offer(d,r);
    let g=gate(dec(2,1,100));
    assert_eq!(select(g,&[r],&[fact(d,r,Answer::Absent,Witness::CompleteExact)],&[o],&[]),Advice::Abstain(Refusal::ForeignScope));
}
#[test]
fn exact_scope_and_unit_matter() {
    let d=dec(1,1,100);let r=req(Predicate::Count{unit:"path_count"});let o=offer(d,r);
    let other=req(Predicate::Count{unit:"object_count"});
    let v=fact(d,other,Answer::Count(1),Witness::CompleteExact);
    assert!(matches!(select(gate(d),&[r],&[v],&[o],&[]),Advice::Ask{why:Gap::Unknown,..}));
}
#[test]
fn positive_and_negative_fact_at_previous_cutoff_not_reused_without_binding() {
    let d=dec(1,1,100);let r=req(Predicate::Presence);
    let n=dec(1,2,101);let o=offer(n,r);
    let v=fact(d,r,Answer::Present,Witness::CompleteExact);
    assert_eq!(select(gate(n),&[r],&[v],&[o],&[]),Advice::Abstain(Refusal::ForeignScope));
}
#[test]
fn response_cross_scope_wrong_ticket_and_budget() {
    let d=dec(1,1,100);let r=req(Predicate::Presence);let o=offer(d,r);
    let t=Ticket{offer:o,requirement:r,request_id:"attempt1",issued:101};let a=Attempt{ticket:t,status:AttemptStatus::Pending};
    let response=Reply{echoed:t,captured:102,available:103,charged_units:4,reconciliation_witness:false,state:FactState::Known{value:Answer::Absent,proof:Witness::CompleteExact}};
    let g=gate(dec(1,2,103));
    assert!(review_response(g,r,a,response).is_ok());
    assert_eq!(review_response(g,r,a,Reply{charged_units:5,..response}),Err(Refusal::ReadLimit));
    assert_eq!(review_response(g,r,a,Reply{echoed:Ticket{request_id:"wrong",..t},..response}),Err(Refusal::RequestMismatch));
    assert_eq!(review_response(gate(dec(2,2,103)),r,a,response),Err(Refusal::ForeignScope));
    assert_eq!(review_response(g,r,Attempt{status:AttemptStatus::Cancelled,..a},response),Err(Refusal::Stop));
}
#[test]
fn duplicate_at_same_decision_refused() {
    let d=dec(1,1,100);let r=req(Predicate::Presence);let o=offer(d,r);
    let t=Ticket{offer:o,requirement:r,request_id:"attempt1",issued:100};let a=Attempt{ticket:t,status:AttemptStatus::Unavailable};
    assert!(matches!(select(gate(d),&[r],&[],&[o],&[a]),Advice::MandatoryGapUnanswered{..}));
}
#[test]
fn ordinal_without_clock_advance_cannot_create_retry() {
    let d=dec(1,1,100);let r=req(Predicate::Presence);let o=offer(d,r);
    let t=Ticket{offer:o,requirement:r,request_id:"attempt1",issued:100};let a=Attempt{ticket:t,status:AttemptStatus::Unavailable};
    let n=dec(1,2,100);let next=offer(n,r);
    assert!(matches!(select(gate(n),&[r],&[],&[next],&[a]),Advice::MandatoryGapUnanswered{..}));
}
#[test]
fn direct_and_complete_singular_evidence_never_prove_coherence() {
    let d=dec(1,1,100);let g=gate(d);
    let rel=req(Predicate::Coherence{contract:"same-revision",peer:"other-item"});
    let ordinary=offer(d,rel);let rec=Offer{kind:ReadKind::IndependentReconciliation,..ordinary};
    for proof in [Witness::DirectExact,Witness::CompleteExact,Witness::Partial,Witness::Unreviewed] {
        let v=fact(d,rel,Answer::Matches,proof);
        assert!(matches!(select(g,&[rel],&[v],&[ordinary],&[]),Advice::MandatoryGapUnanswered{why:Gap::InsufficientWitness,..}));
        assert!(matches!(select(g,&[rel],&[v],&[rec],&[]),Advice::Ask{why:Gap::InsufficientWitness,..}));
    }
    let a=req(Predicate::Equals{expected:"sha256"});let b=Requirement{key:Key{object:"other-item",..a.key},..a};
    assert!(matches!(select(g,&[rel],&[fact(d,a,Answer::Matches,Witness::CompleteExact),fact(d,b,Answer::Matches,Witness::CompleteExact)],&[ordinary],&[]),Advice::MandatoryGapUnanswered{why:Gap::Unknown,..}));
    assert!(matches!(select(g,&[rel],&[fact(d,rel,Answer::Matches,Witness::ReconciledExact)],&[ordinary],&[]),Advice::NoRelevantGap));
}
#[test]
fn coherence_reply_requires_both_reconciled_proof_and_owner_witness() {
    let d=dec(1,1,100);let r=req(Predicate::Coherence{contract:"same-revision",peer:"other-item"});
    let o=Offer{kind:ReadKind::IndependentReconciliation,..offer(d,r)};
    let t=Ticket{offer:o,requirement:r,request_id:"attempt1",issued:101};let a=Attempt{ticket:t,status:AttemptStatus::Pending};
    let g=gate(dec(1,2,103));
    for proof in [Witness::DirectExact,Witness::CompleteExact,Witness::ReconciledExact,Witness::Partial,Witness::Unreviewed] {
        for owner_witness in [true,false]{
            let reply=Reply{echoed:t,captured:102,available:103,charged_units:4,reconciliation_witness:owner_witness,state:FactState::Known{value:Answer::Matches,proof}};
            assert_eq!(review_response(g,r,a,reply).is_ok(),owner_witness && proof==Witness::ReconciledExact);
        }
    }
}
