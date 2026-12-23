//! Execute one pinned plan. Keep observed effects and reporting failures separate.
use super::{memory, Goal, Result};
use crate::task_integrity::{self, Fault};
use serde::Serialize;
use std::{fs, io::Write, path::Path, time::Instant};

const EVENT_DIR: &str = "data/agent/events";

#[derive(Serialize)]
struct Event {
    schema: &'static str,
    run_id: String,
    phase: &'static str,
    completed_skills: usize,
    total_skills: usize,
    elapsed_ms: u128,
}

fn log_event(event: &Event, number: usize) -> Result<()> {
    let dir = std::env::current_dir()?.join(EVENT_DIR);
    fs::create_dir_all(&dir)?;
    publish_event(&dir, event, number)
}

fn publish_event(dir: &Path, event: &Event, number: usize) -> Result<()> {
    let path = dir.join(format!("{}-{number:05}.json", event.run_id));
    let mut stage = crate::local_files::StagedFile::create(path.with_extension("pending"))?;
    stage.file.write_all(&serde_json::to_vec_pretty(event)?)?;
    stage.file.sync_all()?;
    stage.publish(&path)?;
    Ok(())
}

pub(super) fn print_status() -> Result<()> {
    let directory = Path::new(EVENT_DIR);
    if !directory.exists() {
        println!("[ReflexCore] No previous Goal Agent runs.");
        return Ok(());
    }
    let last = fs::read_dir(directory)?
        .filter_map(|item| item.ok())
        .filter(|entry| entry.path().extension().is_some_and(|s| s == "json"))
        .max_by_key(|entry| {
            (
                entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok(),
                entry.file_name(),
            )
        });
    if let Some(last) = last {
        println!("{}", fs::read_to_string(last.path())?);
    } else {
        println!("[ReflexCore] No previous Goal Agent runs.");
    }
    Ok(())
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
        phase: if total == 0 { "unverified" } else { "running" },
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
                let verify = |state: &str| -> Result<()> {
                    match target.observe(&guard.states[state]) {
                        Ok(true) => Ok(()),
                        Ok(false) => Err(Fault::VerificationFailed.into()),
                        Err(error)
                            if matches!(error.downcast_ref::<Fault>(), Some(Fault::Cancelled)) =>
                        {
                            Err(Fault::CancelledUnknown.into())
                        }
                        Err(_) => Err(Fault::EffectUnknown.into()),
                    }
                };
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
    fn event_publication_preserves_the_first_complete_record() -> Result<()> {
        let event = Event {
            schema: "reflexcore.agent.event.v1",
            run_id: "test".into(),
            phase: "verified",
            completed_skills: 1,
            total_skills: 1,
            elapsed_ms: 100,
        };
        let dir = std::env::temp_dir().join(task_integrity::run_id());
        fs::create_dir(&dir)?;
        let path = dir.join("test-00001.json");
        publish_event(&dir, &event, 1)?;
        let updated = Event {
            phase: "running",
            ..event
        };
        assert!(publish_event(&dir, &updated, 1).is_err());
        assert!(!path.with_extension("pending").try_exists()?);
        let saved = fs::read(&path)?;
        fs::remove_file(path)?;
        fs::remove_dir(dir)?;
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&saved)?,
            serde_json::json!({
                "schema": "reflexcore.agent.event.v1", "run_id": "test", "phase": "verified",
                "completed_skills": 1, "total_skills": 1, "elapsed_ms": 100
            })
        );
        Ok(())
    }
}
