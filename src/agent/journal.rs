//! Bounded structural Goal journal shared by execution and exact status.
#[cfg(windows)]
mod exact;
use super::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const EVENT_DIR: &str = "data/agent/events";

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

fn valid_run_id(id: &str) -> bool {
    id.len() == 56
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn event_name(name: &str) -> Option<(&str, u32)> {
    let (id, step) = name.strip_suffix(".json")?.split_once('-')?;
    if !valid_run_id(id) || step.len() != 5 || !step.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let step = step.parse().ok()?;
    (step <= 2048).then_some((id, step))
}

fn read_status(directory: &Path, requested: Option<&str>) -> Result<Option<String>> {
    if requested.is_some_and(|id| !valid_run_id(id)) {
        return Err("Invalid Goal run ID".into());
    }
    #[cfg(windows)]
    if let Some(id) = requested {
        return exact::latest(directory, id)?
            .map(|name| read_event(directory, &name))
            .transpose();
    }
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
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
    latest.map(|name| read_event(directory, &name)).transpose()
}

fn read_event(directory: &Path, name: &str) -> Result<String> {
    let (id, number) = event_name(name).expect("filtered journal name");
    let file = crate::local_files::open_for_readback(&directory.join(name))?;
    let mut bytes = Vec::new();
    file.take(2049).read_to_end(&mut bytes)?;
    if bytes.len() > 2048 {
        return Err("Oversized Goal status event".into());
    }
    let event: Event<'_> = serde_json::from_slice(&bytes)?;
    if event.schema != "reflexcore.agent.event.v1"
        || event.run_id != id
        || event.total_skills > 2048
        || event.completed_skills > event.total_skills
        || !match event.phase {
            "verified" => {
                event.completed_skills == event.total_skills
                    && number as usize == event.total_skills.max(1)
            }
            "running" => {
                number as usize == event.completed_skills
                    && (event.completed_skills < event.total_skills || event.total_skills == 0)
            }
            "cancelled" | "failed" | "unverified" => {
                (number == 0 && event.total_skills == 0)
                    || number as usize == event.completed_skills + 1
            }
            _ => false,
        }
    {
        return Err("Goal status does not match its journal record".into());
    }
    Ok(serde_json::to_string_pretty(&event)?)
}

pub(super) fn print_status(requested: Option<&str>) -> Result<()> {
    let directory = std::env::current_dir()?.join(EVENT_DIR);
    match read_status(&directory, requested)? {
        Some(text) => println!("{text}"),
        None if requested.is_some() => return Err("No recorded Goal run with that ID".into()),
        None => println!("[ReflexCore] No previous Goal Agent runs."),
    }
    Ok(())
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
