//! Bounded structural Goal journal shared by execution and exact status.
#[cfg(windows)]
mod exact;
use super::Result;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

pub(super) const EVENT_DIR: &str = "data/agent/events";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Event<'a> {
    pub(super) schema: &'a str,
    pub(super) run_id: String,
    pub(super) phase: &'a str,
    pub(super) completed_skills: usize,
    pub(super) total_skills: usize,
    pub(super) elapsed_ms: u128,
}

pub(super) fn log_event(event: &Event, number: usize) -> Result<()> {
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

pub(super) fn valid_run_id(id: &str) -> bool {
    id.len() == 56
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(super) fn event_name(name: &str) -> Option<(&str, u32)> {
    let (id, step) = name.strip_suffix(".json")?.split_once('-')?;
    if !valid_run_id(id) || step.len() != 5 || !step.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let step = step.parse().ok()?;
    (step <= 2048).then_some((id, step))
}

pub(super) fn latest_name(directory: &Path, requested: Option<&str>) -> Result<Option<String>> {
    #[cfg(windows)]
    if let Some(id) = requested {
        return exact::latest(directory, id);
    }
    let entries = fs::read_dir(directory)?;
    // IDs start with a fixed-width creation timestamp. Within one run the
    // fixed-width sequence is authoritative, never a restored/copied mtime.
    let mut latest: Option<String> = None;
    for entry in entries {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        if event_name(name).is_some_and(|(id, _)| requested.is_none_or(|wanted| wanted == id))
            && latest.as_deref().is_none_or(|previous| name > previous)
        {
            latest = Some(name.to_owned());
        }
    }
    Ok(latest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_integrity;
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
