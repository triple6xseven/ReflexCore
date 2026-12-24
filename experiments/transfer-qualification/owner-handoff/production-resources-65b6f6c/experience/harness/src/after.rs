use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use rusqlite::Connection;
use crate::Result;
const RETAIN: usize = 256;
const PROFILE: &str = "owned_nonactivating_winforms_v1";
const DDL: &str = "CREATE TABLE skill_experience_v1 (
    run TEXT PRIMARY KEY CHECK(length(run)=56),
    identity TEXT NOT NULL CHECK(length(CAST(identity AS BLOB))<=4096),
    proposal TEXT NOT NULL CHECK(length(proposal)=64),
    executable TEXT NOT NULL CHECK(length(executable)=64),
    source_commit TEXT CHECK(source_commit IS NULL OR length(source_commit)=40),
    execution TEXT NOT NULL CHECK(execution IN ('running','completed','failed','cancelled','interrupted')),
    effect TEXT NOT NULL CHECK(effect IN ('verified_match','verified_mismatch','unknown')),
    readback_us INTEGER CHECK(readback_us IS NULL OR readback_us>=0),
    CHECK((effect='verified_match' AND execution='completed' AND readback_us IS NOT NULL)
       OR (effect='verified_mismatch' AND execution='failed' AND readback_us IS NULL)
       OR (effect='unknown' AND execution<>'completed' AND readback_us IS NULL))
)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Environment {
    profile: String,
    windows: [u32; 3],
    architecture: String,
    storage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    binding_id: String,
    operation: String,
    version: u32,
    implementation: String,
    adapter: String,
    adapter_version: u32,
    capability_contract_version: u32,
    capabilities: Vec<String>,
    verifier: String,
    verifier_version: u32,
    contract_sha256: String,
    environment: Option<Environment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Compatibility {
    Compatible,
    UnknownEnvironment,
    DifferentEnvironment,
    DifferentVerifier,
    DifferentBinding,
    DifferentImplementation,
}

fn compare(saved: &Identity, current: &Identity) -> Compatibility {
    use Compatibility::*;
    if (saved.verifier.as_str(), saved.verifier_version)
        != (current.verifier.as_str(), current.verifier_version)
    {
        DifferentVerifier
    } else if saved.adapter != current.adapter
        || saved.adapter_version != current.adapter_version
        || saved.binding_id != current.binding_id
        || saved.operation != current.operation
        || saved.version != current.version
        || saved.capabilities != current.capabilities
        || saved.capability_contract_version != current.capability_contract_version
        || saved.contract_sha256 != current.contract_sha256
    {
        DifferentBinding
    } else if saved.implementation != current.implementation {
        DifferentImplementation
    } else {
        match (&saved.environment, &current.environment) {
            (Some(a), Some(b)) if a == b => Compatible,
            (Some(_), Some(_)) => DifferentEnvironment,
            _ => UnknownEnvironment,
        }
    }
}

// The common SQLite TEXT path needs no owned String. Keep the driver's
// original conversion (including column-index/type and UTF-8 errors) for
// non-text or malformed input rather than inventing a different error.
fn row_text<'a>(
    row: &'a rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<std::borrow::Cow<'a, str>> {
    match row.get_ref(index)?.as_str() {
        Ok(value) => Ok(std::borrow::Cow::Borrowed(value)),
        Err(_) => row.get::<_, String>(index).map(std::borrow::Cow::Owned),
    }
}

// One SELECT gives every scope in a bundle the same SQLite read snapshot.
// Stream the retained rows: only the bounded recent section and one consecutive
// exact identity are kept. Nothing carries over into another DB snapshot.
fn inspect_rows(db: &Connection, scopes: &[Identity], detailed: bool) -> Result<Vec<Value>> {
    let mut reports: Vec<_> = scopes.iter().map(|_| Report::default()).collect();
    let mut stmt = db.prepare(
        "SELECT run,identity,proposal,executable,source_commit,execution,effect,readback_us
         FROM skill_experience_v1 ORDER BY rowid DESC LIMIT 256",
    )?;
    let mut rows = stmt.query([])?;
    let mut ordinal = 0;
    let mut previous: Option<(String, Identity)> = None;
    while let Some(row) = rows.next()? {
        let raw_identity = row_text(row, 1)?;
        let identity = &match &mut previous {
            Some(cached) if cached.0 == raw_identity.as_ref() => cached,
            slot => {
                // A miss must not retain an additional decoded identity.
                drop(slot.take());
                let identity = serde_json::from_str(raw_identity.as_ref())?;
                slot.insert((raw_identity.into_owned(), identity))
            }
        }
        .1;
        let execution = row_text(row, 5)?;
        let effect = row_text(row, 6)?;
        let recent = if detailed && ordinal < 12 {
            Some(json!({
                "run_id":row.get::<_, String>(0)?, "identity":identity,
                "proposal_fingerprint":row.get::<_, String>(2)?,
                "executable_sha256":row.get::<_, String>(3)?,
                "source_commit":row.get::<_, Option<String>>(4)?,
                "execution":execution, "effect":effect, "readback_us":row.get::<_, Option<i64>>(7)?,
            }))
        } else {
            None
        };
        ordinal += 1;
        for (current, report) in scopes.iter().zip(&mut reports) {
            let relation = compare(identity, current);
            if relation == Compatibility::Compatible {
                report.counts.add(&execution, &effect);
            } else {
                report.history.add(relation);
            }
            if let Some(value) = &recent {
                let mut value = value.clone();
                value["compatibility"] = serde_json::to_value(relation)?;
                report.recent.push(value);
            }
        }
    }
    drop(previous);
    Ok(scopes
        .iter()
        .zip(reports)
        .map(|(scope, report)| report.finish(scope))
        .collect())
}

#[derive(Default, Serialize)]
struct Counts {
    sample_size: u32,
    verified_matches: u32,
    verified_mismatches: u32,
    unknown_effects: u32,
    cancelled: u32,
    interrupted: u32,
    pending: u32,
}

impl Counts {
    fn add(&mut self, execution: &str, effect: &str) {
        if execution == "running" {
            self.pending += 1;
            return;
        }
        self.sample_size += 1;
        match effect {
            "verified_match" => self.verified_matches += 1,
            "verified_mismatch" => self.verified_mismatches += 1,
            _ => self.unknown_effects += 1,
        }
        match execution {
            "cancelled" => self.cancelled += 1,
            "interrupted" => self.interrupted += 1,
            _ => (),
        }
    }
}

#[derive(Default, Serialize)]
struct History {
    unknown_environment: u32,
    different_environment: u32,
    different_verifier: u32,
    different_binding: u32,
    different_implementation: u32,
}

impl History {
    fn add(&mut self, relation: Compatibility) {
        match relation {
            Compatibility::UnknownEnvironment => self.unknown_environment += 1,
            Compatibility::DifferentEnvironment => self.different_environment += 1,
            Compatibility::DifferentVerifier => self.different_verifier += 1,
            Compatibility::DifferentBinding => self.different_binding += 1,
            Compatibility::DifferentImplementation => self.different_implementation += 1,
            Compatibility::Compatible => (),
        }
    }

    fn total(&self) -> u32 {
        self.unknown_environment
            + self.different_environment
            + self.different_verifier
            + self.different_binding
            + self.different_implementation
    }
}

#[derive(Default)]
struct Report {
    counts: Counts,
    history: History,
    recent: Vec<Value>,
}

impl Report {
    fn finish(self, current: &Identity) -> Value {
        json!({
            "schema":"reflexcore.skill.experience.v1", "status":"available", "scope":current,
            "compatible":self.counts, "history_only":self.history.total(), "history_by_reason":self.history,
            "retention_limit":RETAIN, "recent":self.recent, "legacy":"routes_and_motion_are_separate",
        })
    }
}

pub(super) fn read(db: &Connection, scopes: &[Identity], detailed: bool) -> Result<Vec<Value>> { inspect_rows(db, scopes, detailed) }
pub(super) fn ddl() -> &'static str { DDL }
