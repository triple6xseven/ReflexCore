//! A registry view, not a second authority for execution. Each entry must
//! still have its source evidence at lookup. Never search operator folders
//! or select a different demonstration merely because it was recorded later.
use super::{decision, history, ledger::Capsule};
use crate::{local_files::Directory, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const SLOTS: u8 = 24;

fn slots(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    (0..SLOTS).map(move |n| {
        if n == 0 {
            root.join("study") // original Test-Decision exercise
        } else {
            root.join(format!("lesson-{n:02}"))
        }
    })
}

// Creation still uses the owner's atomic create-new operation. An existing
// failed or interrupted run occupies its own slot and is never overwritten.
pub(super) fn next_path(root: &Path) -> Result<PathBuf> {
    let root = Directory::owned_parent(root)?;
    root.require_ntfs()?;
    for path in slots(&root.path) {
        if !path.try_exists()? {
            return Ok(path);
        }
    }
    Err("Replay library full. Keep the evidence and use another library".into())
}

pub(super) struct Registry {
    lessons: Vec<history::Retained>,
    withheld: usize,
}

impl Registry {
    pub fn read(root: &Path, compatibility: &str) -> Result<Self> {
        let root = Directory::owned_parent(root)?;
        root.require_ntfs()?;
        let mut lessons = Vec::new();
        let mut withheld = 0;
        for path in slots(&root.path) {
            match path.try_exists() {
                Ok(false) => continue,
                Err(_) => {
                    withheld += 1;
                    continue;
                }
                Ok(true) => {}
            }
            match history::retained(&path, compatibility) {
                Ok(lesson) => lessons.push(lesson),
                Err(_) => withheld += 1,
            }
        }
        Ok(Self { lessons, withheld })
    }

    pub fn catalog(&self) -> Result<Value> {
        let mut entries = Vec::new();
        let mut contexts = Vec::new();
        let mut examples = 0;
        for (i, entry) in self.lessons.iter().enumerate() {
            let rule = &entry.rule;
            let audit = &entry.experience;
            let reused = self
                .lessons
                .iter()
                .enumerate()
                .any(|(j, other)| i != j && audit.overlaps(&other.experience));
            let count = if reused { 0 } else { audit.confirmed_examples };
            if count > 0 {
                // Audit has checked both selected feature vectors against
                // this function. Do not mistake clock jitter for new inputs.
                let context = decision::features(0, rule.goal, rule.goal);
                if !contexts.contains(&context) {
                    contexts.push(context);
                }
                examples += count;
            }
            entries.push(json!({
                "id":rule.id()?, "goal":history::goal_name(rule.goal),
                "revision":rule.revision,"status":"retained",
                "requires_selection":self.lessons.iter().filter(|l| l.rule.goal == rule.goal).count()>1,
                "experience":if reused { "reused_identity" } else { audit.status },
                "confirmed_examples":count,
            }));
        }
        Ok(json!({
            "schema":"reflexcore.registry.replay.retained.v1",
            "scope":"owned_windows", "lessons":entries, "withheld":self.withheld,
            "experience":{
                "confirmed_examples":examples,
                "distinct_chosen_inputs_excluding_age":contexts.len(),
            },
            "execution_authority":false,"model_updated":false
        }))
    }

    pub fn select(self, goal: u8, expected: Option<&str>) -> Result<(Capsule, Vec<u8>)> {
        let mut selected = None;
        for entry in self.lessons {
            if entry.rule.goal != goal {
                continue;
            }
            if let Some(id) = expected {
                if entry.rule.id()? != id {
                    continue;
                }
            }
            if selected.is_some() {
                return Err(
                    "multiple Replay lessons for this task, specify --expect-capsule".into(),
                );
            }
            selected = Some((entry.rule, entry.profile));
        }
        selected.ok_or_else(|| "no retained Replay lesson matches the requested task".into())
    }
}
