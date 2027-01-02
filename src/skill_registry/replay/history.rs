//! Diagnostic readback for an ended exercise. No Choice, Settlement or
//! training sample can be constructed here. Files are local history, not
//! authentication of their author.
use super::{
    decision::{fresh, App, Phase, Provenance, Read as Reading, Scope, State, HORIZON_US},
    experience, ledger, owner,
};
use crate::{
    local_files::{self, Directory},
    skill_transfer::{matches_record, sha256},
    Result,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{io::Read, path::Path, time::Duration};

fn schema(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement =
        db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name LIMIT 20")?;
    let rows = statement.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub(super) fn inspect(path: &Path) -> Result<Value> {
    let mut study = read(path)?;
    if let Some(review) = study.interruption {
        study.report["interruption"] = json!(review);
    }
    Ok(study.report)
}

// Read the same records at interruption and on later inspection. In particular
// a check-box notification is not a second Windows Find request.
#[derive(serde::Serialize)]
pub(super) struct Interruption {
    generation: u8,
    app: App,
    phase: Phase,
    last_verified_generation: Option<u8>,
    last_record: &'static str,
}

impl Interruption {
    pub fn message(&self) -> String {
        let detail = match self.last_record {
            "toggle_without_search" => "Filter change recorded. No follow-up search recorded.",
            "matching_state" => "The saved state matches, but the action was never confirmed.",
            "last_record_unchanged" => "The last saved state is unchanged.",
            "other_change" => "The application recorded a different change.",
            _ => "The application record could not be checked.",
        };
        let previous = self
            .last_verified_generation
            .map(|n| format!("Step {n} verified. "))
            .unwrap_or_default();
        format!(
            "{previous}Step {} ({:?}) unconfirmed. {detail} No retry.",
            self.generation, self.app
        )
    }
}

pub(super) fn interrupted(db: &Connection, apps: &Directory) -> Result<Option<Interruption>> {
    // The owner still holds the original database exclusively. No reopen,
    // retry, or read of an archived lesson is needed on the failure path.
    Ok(snapshot(db, Some(apps), true, false)?.interruption)
}

struct History {
    report: Value,
    interruption: Option<Interruption>,
    archive: Option<(ledger::Capsule, Vec<u8>)>,
    bound: usize,
    experience: experience::Report,
}

pub(super) struct Retained {
    pub rule: ledger::Capsule,
    pub profile: Vec<u8>,
    pub experience: experience::Report,
}

pub(super) fn retained(path: &Path, compatibility: &str) -> Result<Retained> {
    let study = read(path)?;
    // Source, target, source retention and final target must independently
    // agree. The two teaching gestures and six controls earn no credit.
    let (rule, profile) = study
        .archive
        .filter(|(rule, _)| study.bound == 4 && rule.compatibility == compatibility)
        .ok_or("no retained lesson in this library slot")?;
    Ok(Retained {
        rule,
        profile,
        experience: study.experience,
    })
}

// At most one entry per supported intent, in the caller's order. A later
// recall, an older kit or an invalid journal must not hide an earlier lesson.
// The library is a view over the original receipts, never a second store.
pub(super) fn choices(studies: &[&str], compatibility: &str) -> Result<Value> {
    if !(1..=24).contains(&studies.len()) {
        return Err("select between one and 24 Replay studies".into());
    }
    let mut entries = Vec::new();
    let mut seen = [false; 2];
    for (index, study) in studies.iter().enumerate() {
        let Ok((rule, _)) = for_recall(Path::new(study), compatibility, None) else {
            continue;
        };
        let slot = match rule.goal {
            1 => 0,
            2 => 1,
            _ => continue,
        };
        if !seen[slot] {
            entries.push(json!({
                "input":index + 1, "id":rule.id()?, "goal":goal_name(rule.goal),
                "revision":rule.revision
            }));
            seen[slot] = true;
            if seen == [true, true] {
                break;
            }
        }
    }
    Ok(json!({
        "schema":"reflexcore.replay.choices.v1", "lessons":entries,
        "dispatch_authority":false, "model_updated":false
    }))
}

pub(super) fn goal_name(id: u8) -> &'static str {
    if id == 1 {
        "match_case"
    } else {
        "whole_word"
    }
}

pub(super) fn for_recall(
    path: &Path,
    compatibility: &str,
    expected: Option<&str>,
) -> Result<(ledger::Capsule, Vec<u8>)> {
    let matched = read(path)?
        .archive
        .filter(|(rule, _)| rule.compatibility == compatibility)
        .ok_or("no matching admitted operator lesson for this kit")?;
    if let Some(id) = expected {
        if id != matched.0.id()? {
            return Err("the selected Replay lesson changed".into());
        }
    }
    Ok(matched)
}

fn read(path: &Path) -> Result<History> {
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
    let standard = actual == schema(&reference)?;
    reference.execute(ledger::ARCHIVE, [])?;
    let archived = actual == schema(&reference)?;
    let supports_completion = standard || archived;
    if !supports_completion {
        // The first exercise wrote preview_registry before the final check.
        // Its entry can never establish a clean exit.
        reference.execute_batch(
            "DROP TABLE lesson_store; DROP VIEW preview_registry; DROP TABLE completion;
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
    snapshot(&db, apps.as_ref(), supports_completion, archived)
}

fn snapshot(
    db: &Connection,
    apps: Option<&Directory>,
    supports_completion: bool,
    archived: bool,
) -> Result<History> {
    let mut steps = Vec::new();
    let mut effects = Vec::new();
    let mut audit = experience::Audit::new(db)?;
    let mut unresolved = 0;
    let mut changed = 0;
    let mut last_read = None;
    let mut last_verified_generation = None;
    let mut interruption = None;
    if db.query_row("SELECT COUNT(*) FROM run_policy", [], |r| {
        r.get::<_, i64>(0)
    })? != 1
    {
        return Err("missing or ambiguous Replay session".into());
    }
    let scoped: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM run_policy p JOIN compatibility k ON k.digest=p.compatibility
         WHERE json_extract(k.record,'$.evidence')='scoped_candidates_v1')",
        [],
        |r| r.get(0),
    )?;
    let mut bound = 0;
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
        let context: Scope = serde_json::from_value(s.clone())?;
        let app = context.app;
        let phase = context.phase;
        let id = before["offer"]["scope"].as_str().ok_or("missing scope")?;
        let reading: Reading = serde_json::from_value(before["before"].clone())?;
        let start = reading.tick;
        let issued = before["issued"].as_u64().ok_or("missing receipt time")?;
        if usize::from(n) != steps.len() + 1
            || last_read.is_some_and(|end| start <= end)
            || !fresh(start, issued)
            || n > 12
            || unresolved != 0
            || s["generation"] != n
            || s["session"] != row.get::<_, String>(7)?
            || s["run"] != row.get::<_, String>(8)?
            || s["compatibility"] != row.get::<_, String>(9)?
            || before["before"]["scope"] != id
            || before["offer"]["options"] != json!([1, 2])
            || before["offer"]["selected"] != s["goal"]
            || before["offer"]["revision"] != s["revision"]
            || !matches_record("reflexcore.replay.scope.v1", &scope, id)
            || !matches_record("reflexcore.replay.selection.v1", &raw, &selection)
        {
            return Err("inconsistent Replay selection".into());
        }
        let candidates = if scoped || before.get("candidates").is_some() {
            let candidates = reading.candidates(context.goal)?;
            if before["candidates"] != json!(candidates)
                || (context.goal == 0) != (phase == Phase::Demonstrate)
                || !reading.state.initial(phase)
            {
                return Err("inconsistent Replay candidate identity".into());
            }
            Some(candidates)
        } else {
            None
        };
        let mut counts = None;
        let mut elapsed = None;
        let mut interrupted = None;
        let witness = match (
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ) {
            (None, None) if matches!(status.as_str(), "pending" | "unknown") => {
                // Even if a file now shows the expected result, the owner did
                // not settle it within its deadline. Never award late credit.
                unresolved += 1;
                let initial = reading.state;
                let goal = context.goal;
                let last_record = match apps.and_then(|a| owner::read_saved(a, id).ok()) {
                    Some(actual) if actual.environment == before["before"]["environment"] => {
                        after_stop(phase, goal, initial, actual.state)
                    }
                    _ => "unavailable",
                };
                interrupted = Some(last_record);
                interruption = Some(Interruption {
                    generation: n,
                    app,
                    phase,
                    last_verified_generation,
                    last_record,
                });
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
                let selected: u8 = serde_json::from_value(result["selected"].clone())?;
                let revision: u64 = serde_json::from_value(result["revision"].clone())?;
                let end: u64 = serde_json::from_value(saved["tick"].clone())?;
                let initial = reading.state;
                let after: Reading = serde_json::from_value(saved.clone())?;
                let mut expected = after.state;
                if !matches_record("reflexcore.replay.effect.v1", &body, &effect)
                    || result["selection"] != selection
                    || result["scope"] != *s
                    || result["disposition"] != status
                    || phase.outcome() != status
                    || !(1..=2).contains(&selected)
                    || revision == 0
                    || s["revision"] != if phase.teaching() { 0 } else { revision }
                    || s["goal"]
                        != if phase == Phase::Demonstrate {
                            0
                        } else {
                            selected
                        }
                    || end <= issued
                    || end - issued > HORIZON_US
                    || !initial.initial(phase)
                    || !initial.confirms(selected, phase, expected)
                    || saved["scope"] != id
                    || saved["environment"] != before["before"]["environment"]
                {
                    return Err("inconsistent Replay outcome".into());
                }
                last_read = Some(end);
                let origin = candidates
                    .map(|offer| Provenance::bind(&context, offer, &after))
                    .transpose()?;
                if result.get("provenance").cloned() != origin.as_ref().map(|p| json!(p)) {
                    return Err("inconsistent Replay witness binding".into());
                }
                audit.observe(phase, &before, &result, &effect, origin.as_ref());
                effects.push(Fact {
                    app,
                    phase,
                    selected,
                    revision,
                    effect,
                    capsule: context.capsule,
                });
                match apps.and_then(|a| owner::read_saved(a, id).ok()) {
                    None => {
                        changed += 1;
                        "unavailable"
                    }
                    Some(actual) => {
                        expected.deactivations = actual.state.deactivations;
                        if saved["environment"] == actual.environment && expected == actual.state {
                            if origin.is_some() && status == "verified" {
                                bound += 1;
                                last_verified_generation = Some(n);
                            }
                            counts = Some([initial.matches, actual.state.matches]);
                            elapsed = Some(end - issued);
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
            "witness":witness,"matches":counts,"receipt_to_readback_us":elapsed,
            "after_interruption":interrupted}),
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
    let preview = if sealed == Some(true) {
        let proof = review(db, &effects)?;
        proof.filter(|_| changed == 0 && unresolved == 0)
    } else {
        None
    };
    let mut archive = None;
    let preview = if let Some((card, rule)) = preview {
        if archived && card["gesture"] == "replay_hook" {
            let pin: String =
                db.query_row("SELECT sha256 FROM lesson_store WHERE slot=1", [], |row| {
                    row.get(0)
                })?;
            if let Some(bytes) = apps
                .and_then(|dir| owner::profile(dir).ok())
                .filter(|data| sha256(data) == pin)
            {
                archive = Some((rule, bytes));
            }
        }
        Some(card)
    } else {
        None
    };
    let experience = audit.report(sealed, changed, unresolved);
    Ok(History {
        bound,
        interruption,
        report: json!({
            "schema":"reflexcore.replay.history.v1", "steps":steps, "completion_recorded":sealed,
            "reviewed_preview":preview, "lesson_store_matches":archive.is_some(),
            "experience":experience,
            "unresolved":unresolved, "changed_or_missing":changed,
            "verified_bindings":bound,
            "dispatch_authority":false,"model_updated":false
        }),
        experience,
        archive,
    })
}

// Read the last state in the original file only. A matching state now
// cannot tell us when it changed, who changed it, or whether to retry.
pub(super) fn after_stop(phase: Phase, goal: u8, mut before: State, now: State) -> &'static str {
    if !before.initial(phase) {
        return "unavailable";
    }
    before.deactivations = now.deactivations;
    if before == now {
        return "last_record_unchanged";
    }
    if (1..=2).contains(&goal) && matches!(phase.outcome(), "verified" | "interrupted") {
        if phase == Phase::NativeFind {
            let mut notification = before;
            notification.case_changes = u8::from(goal == 1);
            notification.words_changes = u8::from(goal == 2);
            if now == notification {
                return "toggle_without_search";
            }
        }
        if before.confirms(goal, phase, now) {
            return "matching_state";
        }
    }
    "other_change"
}

// Historical facts cannot be dispatched. Rebuild the capsule from the lesson
// and its first successful use, then check every later binding in route order.
struct Fact {
    app: App,
    phase: Phase,
    selected: u8,
    revision: u64,
    effect: String,
    capsule: Option<String>,
}

fn review(db: &Connection, facts: &[Fact]) -> Result<Option<(Value, ledger::Capsule)>> {
    let mut query = db.prepare(
        "SELECT source,admit_preview,p.compatibility,k.record,c.capsule,f.content,
                c.target,c.retention,c.final_effect
         FROM run_policy p JOIN completion c USING(session)
         JOIN compatibility k ON k.digest=p.compatibility
         JOIN capsules f ON f.digest=c.capsule WHERE c.slot=1",
    )?;
    let mut rows = query.query([])?;
    let row = rows.next()?.ok_or("missing Replay proof")?;
    let source: String = row.get(0)?;
    let admit: i64 = row.get(1)?;
    let compatibility: String = row.get(2)?;
    let digest: String = row.get(4)?;
    let recall = matches!(source.as_str(), "recall" | "recall_windows");
    let route = match source.as_str() {
        "recall" | "recall_windows" => ledger::recall_route(source == "recall_windows"),
        "replay_hook" | "supplied" => ledger::route(source == "replay_hook", facts.len() == 12),
        _ => return Err("invalid Replay route".into()),
    };
    if !matches!(admit, 0 | 1)
        || (admit == 1 && facts.len() != 12)
        || facts.len() != route.len()
        || !matches_record(
            "reflexcore.replay.compatibility.v1",
            &row.get::<_, String>(3)?,
            &compatibility,
        )
    {
        return Err("invalid Replay policy or package".into());
    }
    let first = &facts[0];
    let raw: String = row.get(5)?;
    let stored: Value = serde_json::from_str(&raw)?;
    let (lesson, source_effect, target) = if recall {
        (
            serde_json::from_value(stored["lesson"].clone())?,
            serde_json::from_value(stored["source"].clone())?,
            0,
        )
    } else {
        (first.effect.clone(), facts[2].effect.clone(), 3)
    };
    let capsule = ledger::Capsule::new(
        compatibility,
        lesson,
        source_effect,
        first.selected,
        first.revision,
    );
    if digest != capsule.id()?
        || raw != serde_json::to_string(&capsule)?
        || row.get::<_, String>(6)? != facts[target].effect
        || row.get::<_, String>(7)? != facts[facts.len() - 2].effect
        || row.get::<_, String>(8)? != facts[facts.len() - 1].effect
    {
        return Err("inconsistent Replay capsule or retention proof".into());
    }
    for (i, (fact, role)) in facts.iter().zip(route).enumerate() {
        let distractor = !recall && i == 1;
        let expected = if distractor {
            3 - first.selected
        } else {
            first.selected
        };
        if (fact.app, fact.phase) != role
            || fact.selected != expected
            || (fact.revision == first.revision) == distractor
            || fact.capsule.as_ref() != (i >= target).then_some(&digest)
        {
            return Err("inconsistent Replay route".into());
        }
    }
    Ok((admit == 1).then(|| {
        (
            json!({
                "id":digest, "gesture":source,
                "goal":goal_name(first.selected),
                "revision":first.revision, "dispatch_authority":false
            }),
            capsule,
        )
    }))
}
