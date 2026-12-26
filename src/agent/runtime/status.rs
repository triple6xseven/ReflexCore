//! Report a complete prefix of one Goal run. A journal is diagnostic
//! evidence and grants no authority to retry the recorded operations.
use super::super::journal::{self, Event, EVENT_DIR};
use super::Result;
use crate::local_files;
use std::{
    io::{self, Read},
    path::Path,
};

const EVENT_BYTES: u64 = 2048;
const INVALID_EVENT: &str = "Invalid Goal Agent event. Check the task receipt before retrying.";

fn read_status(directory: &Path, requested: Option<&str>) -> Result<Option<String>> {
    if requested.is_some_and(|id| !journal::valid_run_id(id)) {
        return Err("Invalid Goal run ID".into());
    }
    // Hold the entire ancestry across discovery and every record read.
    let dir = match local_files::Directory::owned_parent(directory) {
        Ok(dir) => dir,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    dir.check_index_path(local_files::UNSAFE_ATTRIBUTES)?;
    journal::latest_name(&dir.path, requested)?
        .map(|name| read_event(&dir, &name))
        .transpose()
}

fn read_event(directory: &local_files::Directory, name: &str) -> Result<String> {
    let (id, latest) = journal::event_name(name).ok_or(INVALID_EVENT)?;
    let mut previous: Option<(usize, u128)> = None;
    for number in 0..=latest as usize {
        let path = directory.path.join(format!("{id}-{number:05}.json"));
        let file = local_files::open(&path, true, 1)?;
        let size = file.metadata()?.len();
        if !(1..=EVENT_BYTES).contains(&size) || !local_files::ordinary_single_link(&file)? {
            return Err(INVALID_EVENT.into());
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(EVENT_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size {
            return Err(INVALID_EVENT.into());
        }
        let event = decode_event(id, number, &bytes)?;
        if previous.is_some_and(|(total, elapsed)| {
            event.total_skills != total || event.elapsed_ms < elapsed
        }) {
            return Err("Goal journal plan or elapsed time changed inconsistently".into());
        }
        if number == latest as usize {
            return Ok(serde_json::to_string_pretty(&event)?);
        }
        // Earlier zero-edge executions wrote "unverified" at sequence zero
        // before checking their guard. They could only publish one more event.
        let legacy_zero_start =
            number == 0 && latest == 1 && event.total_skills == 0 && event.phase == "unverified";
        if event.phase != "running" && !legacy_zero_start {
            return Err("Goal journal continued after a terminal record".into());
        }
        previous = Some((event.total_skills, event.elapsed_ms));
    }
    unreachable!("a latest journal sequence has at least one record")
}

// Parser diagnostics may contain text from the file. Only a fixed message
// crosses the CLI boundary when a record does not match the journal schema.
fn decode_event<'a>(id: &str, number: usize, bytes: &'a [u8]) -> Result<Event<'a>> {
    let event: Event<'_> = serde_json::from_slice(bytes).map_err(|_| INVALID_EVENT)?;
    if event.schema != "reflexcore.agent.event.v1"
        || event.run_id != id
        || event.total_skills > 2048
        || event.completed_skills > event.total_skills
        || !match event.phase {
            "verified" => {
                event.completed_skills == event.total_skills && number == event.total_skills.max(1)
            }
            "running" => {
                number == event.completed_skills
                    && (event.completed_skills < event.total_skills || event.total_skills == 0)
            }
            "cancelled" | "failed" | "unverified" => {
                (number == 0 && event.total_skills == 0)
                    || (number == event.completed_skills + 1
                        && (event.completed_skills < event.total_skills || event.total_skills == 0))
            }
            _ => false,
        }
    {
        return Err(INVALID_EVENT.into());
    }
    Ok(event)
}

pub(in super::super) fn print_status(requested: Option<&str>) -> Result<()> {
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
    use serde_json::{json, Value};
    use std::{ffi::OsString, fs};

    struct Fixture {
        root: std::path::PathBuf,
        run: String,
    }

    impl Fixture {
        fn create() -> Result<Self> {
            let run = crate::task_integrity::run_id();
            let root = std::env::temp_dir().join(format!("rc-agent-status-{run}"));
            fs::create_dir(&root)?;
            Ok(Self { root, run })
        }

        fn name(&self, number: usize) -> OsString {
            format!("{}-{number:05}.json", self.run).into()
        }

        fn path(&self, number: usize) -> std::path::PathBuf {
            self.root.join(self.name(number))
        }

        fn record(&self, phase: &str, completed: usize, total: usize) -> Value {
            json!({
                "schema": "reflexcore.agent.event.v1",
                "run_id": self.run,
                "phase": phase,
                "completed_skills": completed,
                "total_skills": total,
                "elapsed_ms": 42
            })
        }

        fn write(&self, number: usize, event: &Value) -> Result<()> {
            fs::write(self.path(number), serde_json::to_vec_pretty(event)?)?;
            Ok(())
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn unrelated_json_and_pending_are_not_status_evidence() -> Result<()> {
        let f = Fixture::create()?;
        fs::write(f.root.join("zzz-unrelated.json"), b"synthetic unrelated")?;
        fs::write(f.path(1).with_extension("pending"), b"incomplete")?;
        assert!(read_status(&f.root, None)?.is_none());
        f.write(0, &f.record("running", 0, 1))?;
        let event = f.record("verified", 1, 1);
        f.write(1, &event)?;
        // A later unrelated file would otherwise outrank the real event.
        fs::write(
            f.root.join("zzz-unrelated.json"),
            b"synthetic private marker",
        )?;
        let actual = read_status(&f.root, None)?.unwrap();
        assert_eq!(serde_json::from_str::<Value>(&actual)?, event);
        Ok(())
    }

    #[test]
    fn recognized_corrupt_latest_is_not_replaced_by_older_success() -> Result<()> {
        let f = Fixture::create()?;
        let older = "0".repeat(56);
        for (index, phase) in ["running", "verified"].iter().enumerate() {
            let mut record = f.record(phase, index, 1);
            record["run_id"] = json!(older);
            fs::write(
                f.root.join(format!("{older}-{index:05}.json")),
                serde_json::to_vec(&record)?,
            )?;
        }
        let old = read_status(&f.root, None)?.unwrap();
        f.write(0, &f.record("running", 0, 2))?;
        f.write(1, &f.record("running", 1, 2))?;
        let mut bad = f.record("verified", 2, 2);
        bad["unrelated_text"] = json!("synthetic private marker");
        f.write(2, &bad)?;
        assert_eq!(
            read_status(&f.root, None).err().unwrap().to_string(),
            INVALID_EVENT
        );
        assert_eq!(read_status(&f.root, Some(&older))?.unwrap(), old);
        fs::write(f.path(2), vec![b'x'; EVENT_BYTES as usize + 1])?;
        assert_eq!(
            read_status(&f.root, None).err().unwrap().to_string(),
            INVALID_EVENT
        );
        Ok(())
    }

    #[test]
    fn hard_link_is_not_an_ordinary_goal_event() -> Result<()> {
        let f = Fixture::create()?;
        f.write(0, &f.record("running", 0, 1))?;
        let source = f.root.join("owned-unrelated.bin");
        let bytes = serde_json::to_vec_pretty(&f.record("verified", 1, 1))?;
        fs::write(&source, &bytes)?;
        fs::hard_link(&source, f.path(1))?;
        assert_eq!(
            read_status(&f.root, None).err().unwrap().to_string(),
            INVALID_EVENT
        );
        assert_eq!(fs::read(&source)?, bytes);
        Ok(())
    }

    #[test]
    fn schema_identity_step_and_zero_step_state_are_bound() -> Result<()> {
        let f = Fixture::create()?;
        for (number, phase, completed, total) in [
            (0, "running", 0, 2),
            (1, "running", 1, 2),
            (2, "verified", 2, 2),
            (1, "cancelled", 0, 2),
            (2, "unverified", 1, 2),
            (0, "running", 0, 0),
            (0, "unverified", 0, 0),
            (1, "verified", 0, 0),
            (1, "failed", 0, 0),
        ] {
            let event = f.record(phase, completed, total);
            let bytes = serde_json::to_vec(&event)?;
            let actual = decode_event(&f.run, number, &bytes)?;
            assert_eq!(serde_json::to_value(actual)?, event);
        }
        let mut wrong = f.record("verified", 1, 1);
        wrong["run_id"] = json!("b".repeat(56));
        assert!(decode_event(&f.run, 1, &serde_json::to_vec(&wrong)?).is_err());
        let wrong = f.record("verified", 0, 1);
        assert!(decode_event(&f.run, 1, &serde_json::to_vec(&wrong)?).is_err());
        let wrong = f.record("running", 0, 1);
        assert!(decode_event(&f.run, 1, &serde_json::to_vec(&wrong)?).is_err());
        Ok(())
    }
}
