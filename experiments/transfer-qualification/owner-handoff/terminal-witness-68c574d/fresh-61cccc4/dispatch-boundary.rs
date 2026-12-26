use std::{error::Error,fmt};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
type AgentResult<T> = Result<T>;
#[derive(Copy,Clone,Debug,Eq,PartialEq)] enum Fault{PreconditionFailed,CancelledUnknown,VerificationFailed,Cancelled,EffectUnknown}
impl fmt::Display for Fault{fn fmt(&self,f:&mut fmt::Formatter)->fmt::Result{write!(f,"{:?}",self)}}impl Error for Fault{}
mod task_integrity { pub fn check_cancel()->super::Result<()> {Ok(())} }
#[derive(Copy,Clone,PartialEq)] enum FixtureState {Empty,Prepared}
#[derive(PartialEq)] enum Action {Refuse,Verify}
struct Selection{action:Action,file_ids:Vec<usize>}
fn verify_transition<T>(
    ctx: &mut T,
    from: FixtureState,
    to: FixtureState,
    mut observe: impl FnMut(&mut T, FixtureState) -> Result<bool>,
    dispatch: impl FnOnce(&mut T) -> Result<()>,
) -> Result<()> {
    task_integrity::check_cancel()?;
    match observe(ctx, from) {
        Ok(true) => {}
        Ok(false) => return Err(Fault::PreconditionFailed.into()),
        Err(error) => return Err(error),
    }
    task_integrity::check_cancel()?;
    dispatch(ctx)?;
    task_integrity::check_cancel().map_err(|_| Fault::CancelledUnknown)?;
    match observe(ctx, to) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Fault::VerificationFailed.into()),
        Err(error) if matches!(error.downcast_ref::<Fault>(), Some(Fault::Cancelled | Fault::CancelledUnknown)) =>
            Err(Fault::CancelledUnknown.into()),
        Err(_) => Err(Fault::EffectUnknown.into()),
    }
}
fn checked_ids(proposal: Selection, count: usize) -> AgentResult<Vec<usize>> {
    let Selection { action, file_ids } = proposal;
    if action == Action::Refuse && file_ids.is_empty() {
        return Err("local model refused the requested verification".into());
    }
    let unique: std::collections::HashSet<_> = file_ids.iter().copied().collect();
    if action != Action::Verify
        || file_ids.is_empty()
        || unique.len() != file_ids.len()
        || file_ids.iter().any(|&id| id == 0 || id > count)
    {
        return Err("local model returned an invalid candidate selection".into());
    }
    Ok(file_ids.into_iter().map(|id| id - 1).collect())
}
#[test] fn identical_planned_step_has_distinct_execution_paths(){for (pre,post,expected_n,expected) in [(true,true,1,None),(false,true,0,Some(Fault::PreconditionFailed)),(true,false,1,Some(Fault::VerificationFailed))]{let mut n=0;let result=verify_transition(&mut n,FixtureState::Empty,FixtureState::Prepared,|_,s|Ok(if s==FixtureState::Empty{pre}else{post}),|n|{*n+=1;Ok(())}); assert_eq!(n,expected_n);assert_eq!(result.err().and_then(|e|e.downcast_ref::<Fault>().copied()),expected)}}
#[test] fn legal_wrong_or_right_file_both_pass_choice_validation(){let desired=0; for id in [1,2]{let selected=checked_ids(Selection{action:Action::Verify,file_ids:vec![id]},2).unwrap();assert_eq!(selected==vec![desired],id==1);}}

