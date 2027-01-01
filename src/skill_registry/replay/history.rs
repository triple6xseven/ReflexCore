//! Diagnostic readback for an ended exercise. No Choice, Settlement or
//! training sample can be constructed here. Files are local history, not
//! authentication of their author.
use super::{
    decision::{App, Phase, State},
    ledger, owner,
};
use crate::{
    local_files::{self, Directory},
    skill_transfer::matches_record,
    Result,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

fn schema(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement =
        db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name LIMIT 20")?;
    let rows = statement.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub(super) fn inspect(path: &Path) -> Result<Value> {
    let root = Directory::owned_parent(path)?;
    root.require_ntfs()?;
    let file = root.path.join("experience.sqlite3");
    let mut pin = local_files::open_for_readback(&file)?;
    let mut header = [0; 20];
    pin.read_exact(&mut header)?;
    if !local_files::ordinary_single_link(&pin)?
        || pin.metadata()?.len() > 1024 * 1024
        || &header[..16] != b"SQLite format 3\0"
        || header[18..] != [1, 1]
    {
        return Err("unsupported Replay history".into());
    }
    for suffix in ["-wal", "-shm", "-journal"] {
        if root
            .path
            .join(format!("experience.sqlite3{suffix}"))
            .try_exists()?
        {
            return Err("Replay history has an outstanding journal".into());
        }
    }
    let db = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.busy_timeout(Duration::ZERO)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    let reference = Connection::open_in_memory()?;
    reference.execute(owner::KIT_TABLE, [])?;
    reference.execute_batch(ledger::DDL)?;
    let actual = schema(&db)?;
    let supports_completion = actual == schema(&reference)?;
    if !supports_completion {
        // The first exercise wrote preview_registry before the final check.
        // Its entry can never establish a clean exit.
        reference.execute_batch(
            "DROP VIEW preview_registry; DROP TABLE completion;
CREATE TABLE preview_registry(
 slot INTEGER PRIMARY KEY CHECK(slot=1),
 capsule TEXT NOT NULL REFERENCES capsules(digest),
 target TEXT NOT NULL REFERENCES decisions(effect),
 retention TEXT NOT NULL REFERENCES decisions(effect)
);",
        )?;
        if actual != schema(&reference)? {
            return Err("different Replay history version".into());
        }
    }
    let apps = Directory::owned_parent(&root.path.join("apps")).ok();
    snapshot(&db, apps.as_ref(), supports_completion)
}

fn snapshot(db: &Connection, apps: Option<&Directory>, supports_completion: bool) -> Result<Value> {
    let mut steps = Vec::new();
    let mut unresolved = 0;
    let mut changed = 0;
    if db.query_row("SELECT COUNT(*) FROM run_policy", [], |r| {
        r.get::<_, i64>(0)
    })? != 1
    {
        return Err("missing or ambiguous Replay session".into());
    }
    let mut query = db.prepare(
        "SELECT generation, selection, before_json, disposition, effect, after_json,
                json_extract(before_json,'$.scope'), session, run, compatibility
         FROM decisions CROSS JOIN run_policy ORDER BY generation LIMIT 13",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let n: u8 = row.get(0)?;
        let selection: String = row.get(1)?;
        let raw: String = row.get(2)?;
        let status: String = row.get(3)?;
        let scope: String = row.get(6)?;
        let before: Value = serde_json::from_str(&raw)?;
        let s = &before["scope"];
        let app: App = serde_json::from_value(s["app"].clone())?;
        let phase: Phase = serde_json::from_value(s["phase"].clone())?;
        let id = before["offer"]["scope"].as_str().ok_or("missing scope")?;
        if usize::from(n) != steps.len() + 1
            || n > 12
            || unresolved != 0
            || s["generation"] != n
            || s["session"] != row.get::<_, String>(7)?
            || s["run"] != row.get::<_, String>(8)?
            || s["compatibility"] != row.get::<_, String>(9)?
            || !matches_record("reflexcore.replay.scope.v1", &scope, id)
            || !matches_record("reflexcore.replay.selection.v1", &raw, &selection)
        {
            return Err("inconsistent Replay selection".into());
        }
        let mut counts = None;
        let witness = match (
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ) {
            (None, None) if matches!(status.as_str(), "pending" | "unknown") => {
                // Even if a file now shows the expected result, the owner did
                // not settle it within its deadline. Never award late credit.
                unresolved += 1;
                "unconfirmed"
            }
            (Some(effect), Some(body))
                if matches!(
                    status.as_str(),
                    "learned" | "verified" | "stale" | "interrupted" | "conflict"
                ) =>
            {
                let result: Value = serde_json::from_str(&body)?;
                let saved = &result["after"];
                if !matches_record("reflexcore.replay.effect.v1", &body, &effect)
                    || result["selection"] != selection
                    || result["scope"] != *s
                    || result["disposition"] != status
                    || saved["scope"] != id
                    || saved["environment"] != before["before"]["environment"]
                {
                    return Err("inconsistent Replay outcome".into());
                }
                let mut expected: State = serde_json::from_value(saved["state"].clone())?;
                match apps.and_then(|a| owner::observe(a, id, Instant::now()).ok()) {
                    None => {
                        changed += 1;
                        "unavailable"
                    }
                    Some(actual) => {
                        expected.deactivations = actual.state.deactivations;
                        if saved["environment"] == actual.environment && expected == actual.state {
                            let initial: State =
                                serde_json::from_value(before["before"]["state"].clone())?;
                            counts = Some([initial.matches, actual.state.matches]);
                            "matches"
                        } else {
                            changed += 1;
                            "changed"
                        }
                    }
                }
            }
            _ => return Err("incomplete Replay outcome".into()),
        };
        steps.push(
            json!({"generation":n,"app":app,"phase":phase,"recorded":status,
            "witness":witness,"matches":counts}),
        );
    }
    let sealed = if supports_completion {
        Some(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM completion JOIN run_policy USING(session)
             JOIN decisions ON decisions.effect=final_effect
             WHERE generation=?1 AND disposition='verified')",
            [steps.len() as i64],
            |r| r.get::<_, bool>(0),
        )?)
    } else {
        None
    };
    Ok(json!({
        "schema":"reflexcore.replay.history.v1", "steps":steps, "completion_recorded":sealed,
        "unresolved":unresolved, "changed_or_missing":changed,
        "dispatch_authority":false,"model_updated":false
    }))
}
