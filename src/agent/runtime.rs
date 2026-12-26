//! Execute one pinned plan. Keep observed effects and reporting failures separate.
use super::{
    journal::{log_event, Event},
    memory, Goal, Result,
};
use crate::task_integrity::{self, Fault};
use std::time::Instant;

mod status;
pub(super) use status::print_status;

pub(super) fn reject_unplanned(
    run_id: &str,
    started: Instant,
    error: Box<dyn std::error::Error>,
) -> Result<()> {
    let outcome: Result<()> = Err(error);
    let event = Event {
        schema: "reflexcore.agent.event.v1",
        run_id: run_id.to_owned(),
        phase: task_integrity::fault_of(&outcome)
            .expect("preparation fault")
            .outcome(),
        completed_skills: 0,
        total_skills: 0,
        elapsed_ms: started.elapsed().as_millis(),
    };
    // No action or plan exists. Do not write to a stopped/abandoned queue
    // scope merely because a caller supplied a syntactically valid task ID.
    let receipt = if task_integrity::check_cancel().is_ok() {
        task_integrity::write_goal_receipt(run_id, &outcome, None)
    } else {
        Ok(())
    };
    let result = task_integrity::with_evidence(outcome, log_event(&event, 0), "Goal event");
    task_integrity::with_evidence(result, receipt, "Goal receipt")
}

fn verify_after_action(observed: Result<bool>) -> Result<()> {
    match observed {
        Ok(true) => Ok(()),
        Ok(false) => Err(Fault::VerificationFailed.into()),
        Err(error)
            if matches!(
                error.downcast_ref::<Fault>(),
                Some(Fault::Cancelled | Fault::CancelledUnknown)
            ) =>
        {
            Err(Fault::CancelledUnknown.into())
        }
        Err(_) => Err(Fault::EffectUnknown.into()),
    }
}

pub(super) fn execute(
    goal: &Goal,
    planned: &[usize],
    inputs: &mut crate::flow::Inputs,
    mut memory: Option<&mut memory::Memory>,
    run_id: &str,
) -> Result<()> {
    let started = Instant::now();
    let total = planned.len();
    let mut event = Event {
        schema: "reflexcore.agent.event.v1",
        run_id: run_id.to_owned(),
        // Even a zero-edge plan still has to observe its guard before finishing.
        phase: "running",
        completed_skills: 0,
        total_skills: total,
        elapsed_ms: 0,
    };
    log_event(&event, 0)?;
    let mut record = |number, completed, outcome: Result<()>| {
        event.phase = match task_integrity::fault_of(&outcome) {
            Some(fault) => fault.outcome(),
            None if completed == total => "verified",
            None => "running",
        };
        event.completed_skills = completed;
        event.elapsed_ms = started.elapsed().as_millis();
        task_integrity::with_evidence(outcome, log_event(&event, number), "Goal event")
    };
    // Witness the attempt before preflight. All selected inputs must still be
    // resolved before any action, even when a later input is refused.
    let flows = match (|| -> Result<_> {
        task_integrity::check_cancel()?;
        let flows = inputs.prepare(planned.iter().map(|&i| goal.skills[i].flow.as_str()))?;
        if let Some(guard) = &goal.guard {
            for input in &flows {
                input.check_window(&guard.window)?;
            }
        }
        Ok(flows)
    })() {
        Ok(flows) => flows,
        Err(error) => return record(1, 0, Err(error)),
    };
    let target = match goal
        .guard
        .as_ref()
        .map(|g| crate::flow::GoalWindow::bind(&g.window))
        .transpose()
    {
        Ok(target) => target,
        Err(error) => return record(1, 0, Err(error)),
    };
    let guarded = target.as_ref().zip(goal.guard.as_ref());

    for (step, &index) in planned.iter().enumerate() {
        let skill = &goal.skills[index];
        println!(
            "[Agent {:02}/{}] skill={} (running verified Flow Engine)",
            step + 1,
            total,
            skill.id
        );
        let input = &flows[step];
        let outcome = if let Some((target, guard)) = guarded {
            (|| -> Result<()> {
                task_integrity::check_cancel()?;
                if !target.observe(&guard.states[&skill.from])? {
                    return Err(Fault::PreconditionFailed.into());
                }
                target.run_flow(input)?;
                task_integrity::check_cancel().map_err(|_| Fault::CancelledUnknown)?;
                let verify =
                    |state: &str| verify_after_action(target.observe(&guard.states[state]));
                verify(&skill.to)?;
                if step + 1 == total {
                    verify(&goal.goal_state)?;
                }
                Ok(())
            })()
        } else {
            input.execute()
        };
        let fault = task_integrity::fault_of(&outcome);
        if let (Some(db), Some(digest)) = (memory.as_deref_mut(), input.fingerprint()) {
            if matches!(fault, None | Some(Fault::VerificationFailed))
                && db.record(goal, index, digest, outcome.is_ok()).is_err()
            {
                eprintln!("[ReflexCore] Could not persist skill outcome.");
            }
        }
        record(step + 1, step + usize::from(outcome.is_ok()), outcome)?;
    }

    if total == 0 {
        let Some((target, guard)) = guarded else {
            return record(1, 0, Err(Fault::EffectUnknown.into()));
        };
        let observed = match target.observe(&guard.states[&goal.goal_state]) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Fault::PreconditionFailed.into()),
            Err(error) => Err(error),
        };
        return record(1, 0, observed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn post_dispatch_stop_keeps_both_the_cancellation_and_the_uncertain_effect() {
        for stopped in [Fault::Cancelled, Fault::CancelledUnknown] {
            let result = verify_after_action(Err(stopped.into()));
            let fault = task_integrity::fault_of(&result).unwrap();
            assert_eq!(fault.outcome(), "cancelled");
            assert_eq!(fault.code(), "cancelled_effect_unknown");
        }
        let fault = |r| task_integrity::fault_of(&verify_after_action(r)).map(Fault::code);
        assert_eq!(fault(Err(Fault::FocusLost.into())), Some("effect_unknown"));
        assert_eq!(fault(Ok(false)), Some("verification_failed"));
        assert_eq!(fault(Ok(true)), None);
    }
}
