use facts::{Answer,Condition,Decision,FactState,Key,Need,Offer,OwnerStatus,Predicate,ReadKind,Reply,Requirement,Scope,Ticket,Witness};
use route::{Advice,Binding,Contract,FailureSeal,Hint,Letter,Limit,OwnerGate,PairAuthority,Profile,Question,ReadReceipt,ReadRequest,ReadState,Refusal,Reservation,Run,Sequence,advise,CloseReason};
use Letter::*;
const S:Scope<'static>=Scope{run:"run",session:"fixture",generation:7,goal:"import",clock:"owner-clock"};
const P:Profile<'static>=Profile{adapter:"local",semantic_revision:"rev-1",accounting:"units",frozen_candidate:"review"};
fn dec(o:u64,c:u64)->Decision<'static>{Decision{scope:S,ordinal:o,cutoff:c}}
fn cfg(cs:[u64;4],budget:u64,span:u64)->Contract<'static>{
 let qs=["asset-ab","receipt-ab","asset-cd","receipt-cd"];
 let q=std::array::from_fn(|i|Question{requirement:Requirement{key:Key{object:qs[i],read_scope:"fixture",predicate:Predicate::Presence},need:Need::Mandatory(Condition::Present),rank:0,max_age:100},owner:"owner",capability:"read",source:qs[i],kind:ReadKind::ExactObservation,max_units:cs[i],max_ticks:10});
 Contract{scope:S,revision:"owner-rev",profile:P,questions:q,authorities:[PairAuthority{owner:"owner-ab",independent_verifier:"verify-ab"},PairAuthority{owner:"owner-cd",independent_verifier:"verify-cd"}],envelope:Limit{reads:4,units:budget,ticks:64},max_capture_span:span,fallback_after_owner_seal:true}
}
fn bind(s:Sequence)->Binding<'static>{Binding{scope:S,revision:"owner-rev",profile:P,sequence:s}}
fn gate(c:Contract<'static>)->OwnerGate<'static>{OwnerGate{decision:dec(1,100),status:OwnerStatus::Active,free:c.envelope,accounting:"units",question_authorized:[true;4],pair_authorized:[true;2]}}
fn begin(c:Contract<'static>,g:OwnerGate<'static>,seq:Sequence)->Advice<'static>{advise(c,c,g,Some(Hint{binding:bind(seq),decision:g.decision}),[None,None])}
fn reserved(c:Contract<'static>)->Run<'static>{Run{reservation:Reservation{binding:bind(Sequence::Abcd),pair:[A,B],id:"ab-lock",pair_owner:c.authorities[0].owner,begin:dec(1,100),full:Limit{reads:2,units:c.questions[0].max_units+c.questions[1].max_units,ticks:20}},reads:[ReadState::NotStarted;2],failure:None,full_reservation_held:true}}
fn receipt(c:Contract<'static>,r:Run<'static>,letter:Letter,letter_index:usize,d:Decision<'static>,id:&'static str,truth:bool)->ReadReceipt<'static>{
 let q=c.questions[letter_index];
 let o=Offer{decision:d,key:q.requirement.key,capability:q.capability,source:q.source,accounting:"units",permitted:true,read_only:true,kind:q.kind,max_units:Some(q.max_units),max_ticks:Some(q.max_ticks)};
 let t=Ticket{offer:o,requirement:q.requirement,request_id:id,issued:d.cutoff};
 let v=ReadRequest{reservation_id:r.reservation.id,binding:r.reservation.binding,letter,question_owner:q.owner,ticket:t};
 let state=if truth{FactState::Known{value:Answer::Present,proof:Witness::DirectExact}}else{FactState::Known{value:Answer::Absent,proof:Witness::CompleteExact}};
 ReadReceipt{request:v,accepted:dec(d.ordinal+1,d.cutoff+2),reply:Reply{echoed:t,captured:d.cutoff+1,available:d.cutoff+2,charged_units:q.max_units,state,reconciliation_witness:false}}
}
#[test]
fn exhaustive_initial_pair_budget_and_eligibility() {
 let seqs=[(Sequence::Abcd,[A,B]),(Sequence::Abdc,[A,B]),(Sequence::Bacd,[B,A]),(Sequence::Badc,[B,A]),(Sequence::Cdab,[C,D]),(Sequence::Cdba,[C,D]),(Sequence::Dcab,[D,C]),(Sequence::Dcba,[D,C])];
 let mut comparisons=0u32;
 for a in 1..=3{for b in 1..=3{for c in 1..=3{for d in 1..=3{
  for budget in [4,7]{
   let contract=cfg([a,b,c,d],budget,64);
   for e in 0..4{
    let mut g=gate(contract);g.pair_authorized=[e&1!=0,e&2!=0];
    for (seq,pair) in seqs{
      let i=pair[0] as usize/2;
      let total=[a+b,c+d][i];
      let v=begin(contract,g,seq);
      if !g.pair_authorized[i]{assert_eq!(v,Advice::Abstain(Refusal::Revoked));}
      else if total>budget{assert_eq!(v,Advice::Abstain(Refusal::Unaffordable));}
      else {assert!(matches!(v,Advice::WouldStartPair{pair:p,full:Limit{reads:2,units,ticks:20},fallback:false,..} if p==pair&&units==total));}
      comparisons+=1;
    }
   }
  }
 }}}}
 assert_eq!(comparisons,5184);
}
#[test]
fn impossible_coherence_span_refuses_before_costly_second_observation(){
 let c=cfg([1,1,1,1],7,5);let mut g=gate(c);let mut r=reserved(c);
 g.free=Limit{reads:2,units:5,ticks:44};r.reads[0]=ReadState::Settled(receipt(c,r,A,0,dec(1,100),"a-read",true));
 g.decision=dec(3,110);
 assert_eq!(advise(c,c,g,None,[Some(r),None]),Advice::Abstain(Refusal::Stale));
}
#[test]
fn positive_receipts_never_imply_terminal_approval(){
 let c=cfg([1,1,1,1],7,30);let mut g=gate(c);let mut r=reserved(c);
 g.free=Limit{reads:2,units:5,ticks:44};let x=receipt(c,r,A,0,dec(1,100),"a-read",true);
 g.decision=x.accepted;r.reads[0]=ReadState::Settled(x);
 assert!(matches!(advise(c,c,g,None,[Some(r),None]),Advice::WouldRead{letter:B,..}));
 let y=receipt(c,r,B,1,g.decision,"b-read",true);g.decision=y.accepted;r.reads[1]=ReadState::Settled(y);
 assert!(matches!(advise(c,c,g,None,[Some(r),None]),Advice::AwaitIndependentVerifier{pair:[A,B],..}));
 r.reads[1]=ReadState::Settled(ReadReceipt{request:ReadRequest{letter:C,..y.request},..y});
 assert_eq!(advise(c,c,g,None,[Some(r),None]),Advice::Abstain(Refusal::Foreign));
}
#[test]
fn first_nontrue_requires_actual_release_before_fallback(){
 let c=cfg([1,1,2,2],7,30);let mut g=gate(c);let mut r=reserved(c);
 let x=receipt(c,r,A,0,dec(1,100),"a-read",false);
 g.decision=x.accepted;r.reads[0]=ReadState::Settled(x);g.free=Limit{reads:2,units:5,ticks:44};
 assert_eq!(advise(c,c,g,None,[Some(r),None]),Advice::AwaitFailureClosure);
 r.failure=Some(FailureSeal{reservation_id:"ab-lock",pair_owner:"owner-ab",closed:g.decision,reason:CloseReason::SettledNonTrue,reservation_released:true,fallback_authorized:true});
 r.full_reservation_held=false;g.free=Limit{reads:3,units:6,ticks:62};
 assert!(matches!(advise(c,c,g,None,[Some(r),None]),Advice::WouldStartPair{pair:[C,D],fallback:true,..}));
 // Can't reuse released funds beyond total owner envelope.
 g.free.units=7;assert_eq!(advise(c,c,g,None,[Some(r),None]),Advice::Abstain(Refusal::Unaffordable));
}
