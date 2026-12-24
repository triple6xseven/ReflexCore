//! Read a single structural Goal event. Status is diagnostic evidence, not
//! authority to replay a task or proof that an external effect occurred.
use super::Result;
use crate::local_files;
use serde::{Deserialize, Serialize};
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read},
    path::Path,
    time::SystemTime,
};

const EVENT_BYTES: u64 = 4096;
const MAX_SKILLS: usize = 2048;
const INVALID_EVENT: &str = "Invalid Goal Agent event. Check the task receipt before retrying.";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredEvent {
    schema: String,
    run_id: String,
    phase: String,
    completed_skills: usize,
    total_skills: usize,
    elapsed_ms: u128,
}

fn event_name(name: &OsStr) -> Option<(&str, usize)> {
    let (run, number) = name.to_str()?.strip_suffix(".json")?.split_once('-')?;
    if run.len() != 56
        || !run
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        || number.len() != 5
        || !number.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let number: usize = number.parse().ok()?;
    (number <= MAX_SKILLS).then_some((run, number))
}

fn decode_event(name: &OsStr, bytes: &[u8]) -> Result<StoredEvent> {
    let (run, number) = event_name(name).ok_or(INVALID_EVENT)?;
    if bytes.is_empty() || bytes.len() as u64 > EVENT_BYTES {
        return Err(INVALID_EVENT.into());
    }
    // Never echo parser diagnostics containing unknown user-controlled field
    // names or arbitrary source text.
    let event: StoredEvent = serde_json::from_slice(bytes).map_err(|_| INVALID_EVENT)?;
    let total = event.total_skills;
    let completed = event.completed_skills;
    if event.schema != "reflexcore.agent.event.v1"
        || event.run_id != run
        || total > MAX_SKILLS
        || completed > total
        || number > total.max(1)
    {
        return Err(INVALID_EVENT.into());
    }
    // Every non-initial event records the outcome of that numbered step.
    // A zero-step goal can only be verified/unverified after observation.
    let consistent = if number == 0 {
        completed == 0 && event.phase == if total == 0 { "unverified" } else { "running" }
    } else {
        match event.phase.as_str() {
            "verified" => completed == total && number == total.max(1),
            "running" => completed == number && number < total,
            "cancelled" | "failed" | "unverified" => completed + 1 == number,
            _ => false,
        }
    };
    if !consistent {
        return Err(INVALID_EVENT.into());
    }
    Ok(event)
}

pub(super) fn latest(directory: &Path) -> Result<Option<StoredEvent>> {
    // Pin ordinary ancestry for enumeration and readback. A missing event
    // directory is normal on a fresh install, but ambiguous access is not.
    let dir = match local_files::Directory::owned_parent(directory) {
        Ok(dir) => dir,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    dir.check_index_path(local_files::UNSAFE_ATTRIBUTES)?;
    let mut last: Option<(SystemTime, OsString)> = None;
    for entry in fs::read_dir(&dir.path)? {
        let entry = entry?;
        let name = entry.file_name();
        // Ignore unrelated JSON and incomplete stage files, without reading
        // their contents. Preserve the existing modified-time tie-breaker.
        if event_name(&name).is_none() {
            continue;
        }
        let candidate = (entry.metadata()?.modified()?, name);
        if last.as_ref().is_none_or(|old| &candidate > old) {
            last = Some(candidate);
        }
    }
    let Some((modified, name)) = last else {
        return Ok(None);
    };
    // A recognized but invalid newest record must fail closed; never present
    // an older successful event as if it were the newest outcome.
    let file = local_files::open(&dir.path.join(&name), true, 1)?;
    if !local_files::ordinary_single_link(&file)? {
        return Err(INVALID_EVENT.into());
    }
    let metadata = file.metadata()?;
    let size = metadata.len();
    if metadata.modified()? != modified || !(1..=EVENT_BYTES).contains(&size) {
        return Err(INVALID_EVENT.into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(EVENT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err(INVALID_EVENT.into());
    }
    Ok(Some(decode_event(&name, &bytes)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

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
        assert!(latest(&f.root)?.is_none());
        let event = f.record("verified", 1, 1);
        f.write(1, &event)?;
        // A later unrelated file would otherwise outrank the real event.
        fs::write(
            f.root.join("zzz-unrelated.json"),
            b"synthetic private marker",
        )?;
        let actual = latest(&f.root)?.unwrap();
        assert_eq!(serde_json::to_value(actual)?, event);
        Ok(())
    }

    #[test]
    fn recognized_corrupt_latest_is_not_replaced_by_older_success() -> Result<()> {
        let f = Fixture::create()?;
        let old = f.record("verified", 1, 1);
        f.write(1, &old)?;
        let mut bad = f.record("verified", 2, 2);
        bad["unrelated_text"] = json!("synthetic private marker");
        f.write(2, &bad)?;
        assert_eq!(latest(&f.root).err().unwrap().to_string(), INVALID_EVENT);
        assert_eq!(serde_json::from_slice::<Value>(&fs::read(f.path(1))?)?, old);
        fs::write(f.path(2), vec![b'x'; EVENT_BYTES as usize + 1])?;
        assert_eq!(latest(&f.root).err().unwrap().to_string(), INVALID_EVENT);
        Ok(())
    }

    #[test]
    fn hard_link_is_not_an_ordinary_goal_event() -> Result<()> {
        let f = Fixture::create()?;
        let source = f.root.join("owned-unrelated.bin");
        let bytes = serde_json::to_vec_pretty(&f.record("verified", 1, 1))?;
        fs::write(&source, &bytes)?;
        fs::hard_link(&source, f.path(1))?;
        assert_eq!(latest(&f.root).err().unwrap().to_string(), INVALID_EVENT);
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
            (0, "unverified", 0, 0),
            (1, "verified", 0, 0),
            (1, "failed", 0, 0),
        ] {
            let event = f.record(phase, completed, total);
            let actual = decode_event(&f.name(number), &serde_json::to_vec(&event)?)?;
            assert_eq!(serde_json::to_value(actual)?, event);
        }
        let mut wrong = f.record("verified", 1, 1);
        wrong["run_id"] = json!("b".repeat(56));
        assert!(decode_event(&f.name(1), &serde_json::to_vec(&wrong)?).is_err());
        let wrong = f.record("verified", 0, 1);
        assert!(decode_event(&f.name(1), &serde_json::to_vec(&wrong)?).is_err());
        let wrong = f.record("running", 0, 1);
        assert!(decode_event(&f.name(1), &serde_json::to_vec(&wrong)?).is_err());
        Ok(())
    }
}
