//! Bounded online reliability estimates for existing, independently checked Flow skills.
use crate::{agent::Goal, flow::Inputs};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(crate) const DB: &str = "data/private/goal-memory-v1.sqlite3";
const LIMIT: i64 = 256;
// A full bounded scan is more costly for small goals; retain point lookups.
const SNAPSHOT_MIN_SKILLS: usize = 512;
type History = (Vec<u8>, u32, u32);
type HistorySnapshot = HashMap<Vec<u8>, HashMap<i64, History>>;

pub(super) struct Memory {
    db: Connection,
    goal_key: Vec<u8>,
}
impl Memory {
    // Planning an unseen goal stays read-only, including on a fresh installation.
    pub(super) fn open(goal: &Goal, writing: bool) -> Result<Option<Self>> {
        let path = Path::new(DB);
        if !writing && !path.exists() {
            return Ok(None);
        }
        let db = if writing {
            fs::create_dir_all(path.parent().expect("fixed database path"))?;
            Connection::open(path)?
        } else {
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?
        };
        db.busy_timeout(Duration::from_millis(100))?;
        if writing {
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS routes (
                goal BLOB NOT NULL, slot INTEGER NOT NULL, flow BLOB NOT NULL,
                passes INTEGER NOT NULL, misses INTEGER NOT NULL, touched INTEGER NOT NULL,
                PRIMARY KEY(goal,slot)) WITHOUT ROWID;",
            )?;
        }
        let goal_key = Sha256::digest(serde_json::to_vec(goal)?).to_vec();
        Ok(Some(Self { db, goal_key }))
    }
    fn skill_key(goal: &Goal, slot: usize) -> Result<Vec<u8>> {
        let skill = &goal.skills[slot];
        let context = goal.guard.as_ref().map(|guard|
            (&guard.window, &guard.states[&skill.from], &guard.states[&skill.to]));
        let identity = serde_json::to_vec(&(
            &skill.id, skill.version.unwrap_or(1), &skill.from, &skill.to, context
        ))?;
        let mut digest = Sha256::new();
        if goal.guard.is_some() {
            // Previous passes and misses were not tied to a closing window witness.
            digest.update(b"reflexcore.skill-reliability.guarded.v2\0");
        } else {
            digest.update(b"reflexcore.skill-reliability.v1\0");
        }
        digest.update(identity);
        Ok(digest.finalize().to_vec())
    }

    pub(super) fn apply(&self, goal: &mut Goal, inputs: &mut Inputs) -> Result<()> {
        if goal.skills.len() >= SNAPSHOT_MIN_SKILLS {
            match self.snapshot() {
                Ok(Some(snapshot)) => return self.apply_snapshot(goal, inputs, &snapshot),
                // Preserve the established busy/locked database refusal; do
                // not spend another busy timeout trying the point lookups.
                Err(error) if matches!(error.sqlite_error_code(), Some(
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                )) => return Err(error.into()),
                // An older, oversized or malformed table may contain records
                // irrelevant to this goal. Keep their old lookup semantics.
                _ => {}
            }
        }
        self.apply_pointwise(goal, inputs)
    }

    // Reliability history is advisory. Read one bounded, consistent snapshot
    // for a large plan and release the SQLite statement before pinning Flow
    // inputs. Never truncate history or retain a cache across invocations.
    fn snapshot(&self) -> rusqlite::Result<Option<HistorySnapshot>> {
        let mut query = self.db.prepare("SELECT goal,slot,flow,passes,misses FROM routes LIMIT ?1")?;
        let mut rows = query.query([LIMIT + 1])?;
        let mut map = HistorySnapshot::new();
        let mut count = 0;
        while let Some(row) = rows.next()? {
            count += 1;
            if count > LIMIT {
                return Ok(None);
            }
            // Never copy an unexpectedly large or wrongly typed blob from a
            // row this goal might not use. Fall back before any input is pinned.
            let (Ok(key), Ok(digest)) = (row.get_ref(0)?.as_blob(), row.get_ref(2)?.as_blob()) else {
                return Ok(None);
            };
            if key.len() != 32 || digest.len() != 32 {
                return Ok(None);
            }
            let (Ok(slot), Ok(passes), Ok(misses)) = (
                row.get::<_, i64>(1), row.get::<_, u32>(3), row.get::<_, u32>(4),
            ) else {
                return Ok(None);
            };
            let record = (digest.to_vec(), passes, misses);
            if map.entry(key.to_vec()).or_default().insert(slot, record).is_some() {
                return Ok(None);
            }
        }
        Ok(Some(map))
    }

    fn apply_snapshot(&self, goal: &mut Goal, inputs: &mut Inputs, snapshot: &HistorySnapshot) -> Result<()> {
        for slot in 0..goal.skills.len() {
            let key = Self::skill_key(goal, slot)?;
            let legacy_slot = i64::try_from(slot)?;
            let history = snapshot.get(&key).and_then(|slots| slots.get(&0))
                .or_else(|| snapshot.get(&self.goal_key).and_then(|slots| slots.get(&legacy_slot)));
            if let Some(history) = history {
                Self::apply_history(goal, slot, inputs, history);
            }
        }
        Ok(())
    }

    fn apply_pointwise(&self, goal: &mut Goal, inputs: &mut Inputs) -> Result<()> {
        let mut query = self.db.prepare(
            "SELECT flow,passes,misses FROM routes WHERE goal=?1 AND slot=?2"
        )?;
        for slot in 0..goal.skills.len() {
            let key = Self::skill_key(goal, slot)?;
            let read = |key: &[u8], slot: i64, stmt: &mut rusqlite::Statement<'_>| {
                stmt.query_row(params![key, slot], |row| {
                    Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, u32>(1)?, row.get::<_, u32>(2)?))
                }).optional()
            };
            let history = match read(&key, 0, &mut query)? {
                Some(history) => Some(history),
                None if goal.guard.is_none() => read(&self.goal_key, i64::try_from(slot)?, &mut query)?,
                None => None,
            };
            if let Some(history) = history {
                Self::apply_history(goal, slot, inputs, &history);
            }
        }
        Ok(())
    }

    fn apply_history(goal: &mut Goal, slot: usize, inputs: &mut Inputs, history: &History) {
        let (saved, passes, misses) = history;
        let skill = &mut goal.skills[slot];
        if *misses == 0 || !inputs.pin(&skill.flow).is_ok_and(|input| input.fingerprint() == Some(saved.as_slice())) {
            return;
        }
        let penalty = skill.cost * (*misses).min(64) / (1 + (*passes).min(64));
        skill.cost = skill.cost.saturating_add(penalty.min(skill.cost * 4)).min(10_000);
    }

    pub(super) fn record(&mut self, goal: &Goal, slot: usize, flow: &[u8], passed: bool) -> Result<()> {
        let key = Self::skill_key(goal, slot)?;
        let tx = self.db.transaction()?;
        // Unguarded v1 has unchanged proofs and may seed a legacy row once.
        if goal.guard.is_none() {
            tx.execute(
                "INSERT OR IGNORE INTO routes
                 SELECT ?1,0,flow,passes,misses,touched FROM routes WHERE goal=?2 AND slot=?3 AND flow=?4",
                params![key, self.goal_key, i64::try_from(slot)?, flow],
            )?;
        }
        // Decay saturated histories together so a repaired skill can recover.
        tx.execute("INSERT INTO routes VALUES (?1,?2,?3,?4,?5,1+coalesce((SELECT max(touched) FROM routes),0))
            ON CONFLICT(goal,slot) DO UPDATE SET
              passes=excluded.passes+CASE WHEN flow<>excluded.flow THEN 0 WHEN passes+misses>=64 THEN passes/2 ELSE passes END,
              misses=excluded.misses+CASE WHEN flow<>excluded.flow THEN 0 WHEN passes+misses>=64 THEN misses/2 ELSE misses END,
              flow=excluded.flow,touched=excluded.touched",
            params![key, 0, flow, passed as i32, (!passed) as i32])?;
        tx.execute(
            "DELETE FROM routes WHERE (goal,slot) IN (
            SELECT goal,slot FROM routes ORDER BY touched DESC LIMIT -1 OFFSET ?1)",
            [LIMIT],
        )?;
        tx.commit()?;
        Ok(())
    }
}

const REPLAY_PER_ENVIRONMENT: i64 = 1024;

pub(crate) fn read_lab_checkpoint(id: &str) -> Result<Vec<u8>> {
    let db = Connection::open_with_flags(Path::new(DB), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let bytes: Vec<u8> = db.query_row(
        "SELECT weights FROM motion_checkpoints_v1 WHERE id = ?1 AND format = 1
         AND length(weights) <= 8192", [id], |row| row.get(0))?;
    if format!("{:x}", Sha256::digest(&bytes)) != id {
        return Err("Checkpoint digest mismatch".into());
    }
    Ok(bytes)
}

pub(crate) fn lab_reliability() -> Result<Vec<(String, String, u32, u32)>> {
    if !Path::new(DB).exists() {
        return Ok(Vec::new());
    }
    let db = Connection::open_with_flags(Path::new(DB), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master
        WHERE type='table' AND name='motion_replay_v1')", [], |row| row.get(0))?;
    if !exists { return Ok(Vec::new()); }
    let mut query = db.prepare("SELECT environment, skill, count(*), sum(json_extract(sample, '$.verified'))
        FROM motion_replay_v1 WHERE version = 1
        GROUP BY environment, skill ORDER BY environment, skill")?;
    let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn record_motion<'a>(
    samples: impl IntoIterator<Item = &'a crate::learning::Experience>,
    checkpoint: Option<(&str, &[u8])>,
    skill: &'static str,
) -> Result<()> {
    let path = Path::new(DB);
    fs::create_dir_all(path.parent().expect("fixed database path"))?;
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_millis(100))?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS motion_replay_v1 (
            seq INTEGER PRIMARY KEY, environment TEXT NOT NULL,
            skill TEXT NOT NULL, version INTEGER NOT NULL, sample TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS motion_checkpoints_v1 (
            id TEXT PRIMARY KEY, weights BLOB NOT NULL, format INTEGER NOT NULL);",
    )?;
    let mut statement = tx.prepare("INSERT INTO motion_replay_v1(environment,skill,version,sample)
        VALUES (?1, ?2, 1, ?3)")?;
    for sample in samples {
        statement.execute(params![sample.environment, skill, serde_json::to_string(sample)?])?;
    }
    drop(statement);
    for context in ["ground_v1", "arena_v1", "cs16_offline_v1"] {
        tx.execute("DELETE FROM motion_replay_v1 WHERE seq IN (
            SELECT seq FROM motion_replay_v1 WHERE environment = ?1 ORDER BY seq DESC LIMIT -1 OFFSET ?2)",
            params![context, REPLAY_PER_ENVIRONMENT])?;
    }
    if let Some((version, weights)) = checkpoint {
        tx.execute("INSERT OR IGNORE INTO motion_checkpoints_v1 VALUES (?1, ?2, 1)", params![version, weights])?;
        tx.execute("DELETE FROM motion_checkpoints_v1 WHERE rowid NOT IN
                    (SELECT rowid FROM motion_checkpoints_v1 ORDER BY rowid DESC LIMIT 4)", [])?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn record_combat_fixture(
    run_id: &str,
    scenario: &str,
    policy: &str,
    sample: &serde_json::Value,
) -> Result<()> {
    let path = Path::new(DB);
    fs::create_dir_all(path.parent().expect("fixed database path"))?;
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_millis(100))?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS combat_fixture_v1 (
            run_id TEXT PRIMARY KEY, scenario TEXT NOT NULL, policy TEXT NOT NULL,
            verifier TEXT NOT NULL, sample TEXT NOT NULL);",
    )?;
    tx.execute(
        "INSERT INTO combat_fixture_v1 VALUES (?1, ?2, ?3, 'goldsrc_weapon_trace_v1', ?4)",
        params![run_id, scenario, policy, serde_json::to_string(sample)?],
    )?;
    tx.execute(
        "DELETE FROM combat_fixture_v1 WHERE rowid IN
         (SELECT rowid FROM combat_fixture_v1 ORDER BY rowid DESC LIMIT -1 OFFSET 256)",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn synthetic_large_goal() -> Goal {
        let mut goal = crate::agent::parse(include_str!("../examples/goal_agent_demo.json")).unwrap();
        let template = goal.skills[0].clone();
        goal.skills = (0..SNAPSHOT_MIN_SKILLS).map(|i| {
            let mut skill = template.clone();
            skill.id = format!("fixture-{i}");
            skill
        }).collect();
        goal
    }

    fn memory_fixture(goal_key: Vec<u8>) -> Memory {
        let memory = Memory { db: Connection::open_in_memory().unwrap(), goal_key };
        memory.db.execute_batch("CREATE TABLE routes(goal BLOB NOT NULL,slot INTEGER NOT NULL,flow BLOB NOT NULL,passes INTEGER NOT NULL,misses INTEGER NOT NULL,touched INTEGER NOT NULL,PRIMARY KEY(goal,slot)) WITHOUT ROWID").unwrap();
        memory
    }

    fn insert_history(memory: &Memory, key: &[u8], slot: i64, digest: &[u8], passes: i64, misses: i64) {
        memory.db.execute("INSERT INTO routes VALUES(?,?,?,?,?,0)",
            params![key, slot, digest, passes, misses]).unwrap();
    }

    fn demo_fingerprint() -> Vec<u8> {
        Inputs::default().pin("demo").unwrap().fingerprint().unwrap().to_vec()
    }

    fn costs(goal: &Goal) -> Vec<u32> {
        goal.skills.iter().map(|skill| skill.cost).collect()
    }

    #[test]
    fn large_goal_snapshot_preserves_modern_legacy_priority_and_flow_binding() {
        let mut goal = synthetic_large_goal();
        goal.skills[5].flow = "examples/missing-dot-y-fixture.json".into();
        let digest = demo_fingerprint();
        // Force a stable and legacy key collision to test the slot dimension.
        let memory = memory_fixture(Memory::skill_key(&goal, 0).unwrap());
        let key = |slot| Memory::skill_key(&goal, slot).unwrap();
        insert_history(&memory, &key(0), 0, &[7; 32], 0, 3); // stale fingerprint
        insert_history(&memory, &key(1), 0, &digest, 0, 0); // present stable, no penalty
        insert_history(&memory, &memory.goal_key, 1, &digest, 0, 3); // must be suppressed
        insert_history(&memory, &key(2), 0, &digest, 0, 2);
        insert_history(&memory, &memory.goal_key, 3, &digest, 0, 3); // legacy fallback
        insert_history(&memory, &key(4), 0, &[7; 32], 0, 2);
        insert_history(&memory, &memory.goal_key, 4, &digest, 0, 9); // stale stable suppresses valid legacy
        insert_history(&memory, &key(5), 0, &digest, 0, 6); // missing flow still cannot earn penalty
        let key2 = key(2);
        let before = memory.db.query_row("SELECT count(*) FROM routes", [], |row| row.get::<_, i64>(0)).unwrap();
        assert!(memory.snapshot().unwrap().is_some());
        let mut pointwise = goal.clone();
        memory.apply_pointwise(&mut pointwise, &mut Inputs::default()).unwrap();
        memory.apply(&mut goal, &mut Inputs::default()).unwrap();
        assert_eq!(costs(&goal), costs(&pointwise));
        assert_eq!(&costs(&goal)[..6], &[1, 1, 3, 4, 1, 1]);
        assert_eq!(crate::agent::plan(&goal).unwrap(), crate::agent::plan(&pointwise).unwrap());
        assert_eq!(memory.db.query_row("SELECT count(*) FROM routes", [], |row| row.get::<_, i64>(0)).unwrap(), before);
        // A later apply sees a fresh copy; no history is retained between plans.
        memory.db.execute("UPDATE routes SET misses=0 WHERE goal=?1 AND slot=0", [key2]).unwrap();
        let mut fresh = synthetic_large_goal();
        memory.apply(&mut fresh, &mut Inputs::default()).unwrap();
        assert_eq!(fresh.skills[2].cost, 1);
    }

    #[test]
    fn large_goal_falls_back_to_original_order_for_oversized_or_malformed_history() {
        let goal = synthetic_large_goal();
        let digest = demo_fingerprint();
        let memory = memory_fixture(vec![1; 32]);
        let key = |slot| Memory::skill_key(&goal, slot).unwrap();
        insert_history(&memory, &key(0), 0, &digest, 0, 2);
        // Unrelated malformed data must not prevent pointwise planning.
        insert_history(&memory, &[2; 32], 0, &[42], 0, 9);
        assert!(memory.snapshot().unwrap().is_none());
        let mut actual = goal.clone();
        let mut expected = goal.clone();
        memory.apply(&mut actual, &mut Inputs::default()).unwrap();
        memory.apply_pointwise(&mut expected, &mut Inputs::default()).unwrap();
        assert_eq!(costs(&actual), costs(&expected));
        assert_eq!(actual.skills[0].cost, 3);
        memory.db.execute("DELETE FROM routes WHERE goal=?1", [&[2u8; 32][..]]).unwrap();
        // Older/external databases may exceed the cap. No truncated snapshot.
        for i in 0..LIMIT {
            let unrelated = Sha256::digest(format!("unrelated-{i}").as_bytes());
            insert_history(&memory, &unrelated, 0, &digest, 0, 1);
        }
        assert!(memory.snapshot().unwrap().is_none());
        let mut actual = goal.clone();
        memory.apply(&mut actual, &mut Inputs::default()).unwrap();
        assert_eq!(costs(&actual), costs(&expected));
        memory.db.execute("DELETE FROM routes WHERE goal<>?1", [key(0)]).unwrap();
        // A malformed legacy row suppressed by a modern row must not error.
        insert_history(&memory, &key(6), 0, &digest, 0, 1);
        insert_history(&memory, &memory.goal_key, 6, &digest, 0, -1);
        assert!(memory.snapshot().unwrap().is_none());
        let mut actual = goal.clone();
        memory.apply(&mut actual, &mut Inputs::default()).unwrap();
        assert_eq!(actual.skills[6].cost, 2);
        memory.db.execute("DELETE FROM routes WHERE goal<>?1", [key(0)]).unwrap();
        // A selected malformed row errors at the same slot, after prior weights.
        insert_history(&memory, &key(2), 0, &digest, 0, -1);
        assert!(memory.snapshot().unwrap().is_none());
        let mut actual = goal.clone();
        let mut expected = goal.clone();
        let old_error = memory.apply_pointwise(&mut expected, &mut Inputs::default()).unwrap_err();
        let new_error = memory.apply(&mut actual, &mut Inputs::default()).unwrap_err();
        assert_eq!(old_error.to_string(), new_error.to_string());
        assert_eq!(costs(&actual), costs(&expected));
        assert_eq!(actual.skills[0].cost, 3);
    }

    #[test]
    fn large_goal_busy_snapshot_does_not_retry_pointwise() -> Result<()> {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let root = std::env::temp_dir().join(format!("reflexcore-memory-{}-{nonce}", std::process::id()));
        fs::create_dir(&root)?;
        let path = root.join("fixture.sqlite3");
        let writer = Connection::open(&path)?;
        writer.execute_batch("CREATE TABLE routes(goal BLOB,slot INTEGER,flow BLOB,passes INTEGER,misses INTEGER,touched INTEGER,PRIMARY KEY(goal,slot))")?;
        let reader = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        reader.busy_timeout(Duration::ZERO)?;
        let memory = Memory { db: reader, goal_key: vec![1; 32] };
        writer.execute_batch("BEGIN EXCLUSIVE")?;
        let mut goal = synthetic_large_goal();
        let result = memory.apply(&mut goal, &mut Inputs::default());
        writer.execute_batch("ROLLBACK")?;
        drop(memory);
        drop(writer);
        fs::remove_file(&path)?;
        fs::remove_dir(&root)?;
        let error = result.unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()),
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)));
        assert!(goal.skills.iter().all(|skill| skill.cost == 1));
        Ok(())
    }

    #[test]
    fn guarded_routes_do_not_inherit_misses_from_the_previous_witness_contract() {
        let mut goal = crate::agent::parse(include_str!("../examples/guarded_goal.json")).unwrap();
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE routes(goal BLOB,slot INTEGER,flow BLOB,passes INTEGER,misses INTEGER,touched INTEGER,PRIMARY KEY(goal,slot))").unwrap();
        let mut db = Memory {
            db,
            goal_key: vec![73],
        };
        let skill = &goal.skills[0];
        let guard = goal.guard.as_ref().unwrap();
        let context = Some((
            &guard.window,
            &guard.states[&skill.from],
            &guard.states[&skill.to],
        ));
        let identity = serde_json::to_vec(&(
            &skill.id,
            skill.version.unwrap_or(1),
            &skill.from,
            &skill.to,
            context,
        ))
        .unwrap();
        let mut old = Sha256::new();
        old.update(b"reflexcore.skill-reliability.v1\0");
        old.update(identity);
        let old = old.finalize().to_vec();
        let current = Memory::skill_key(&goal, 0).unwrap();
        assert_ne!(old, current);
        let mut inputs = Inputs::default();
        let input = inputs.pin(&skill.flow).unwrap();
        let digest = input.fingerprint().unwrap();
        let cost = skill.cost;
        for previous in [&old, &db.goal_key] {
            db.db
                .execute(
                    "INSERT INTO routes VALUES(?1,0,?2,0,6,1)",
                    params![previous, digest],
                )
                .unwrap();
        }
        db.apply(&mut goal, &mut inputs).unwrap();
        assert_eq!(goal.skills[0].cost, cost);
        db.record(&goal, 0, digest, false).unwrap();
        let counts: (i64, i64) = db
            .db
            .query_row(
                "SELECT passes,misses FROM routes WHERE goal=?1 AND slot=0",
                [&current],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(counts, (0, 1));
        db.apply(&mut goal, &mut inputs).unwrap();
        assert_eq!(goal.skills[0].cost, 2 * cost);
    }

    #[test]
    fn failure_changes_route_and_changed_content_loses_penalty() {
        let mut goal =
            crate::agent::parse(include_str!("../examples/goal_agent_demo.json")).unwrap();
        let mut alternative = goal.skills[0].clone();
        alternative.id = "alternative".into();
        alternative.cost = 2;
        goal.skills.push(alternative);
        let mut db = Memory {
            db: Connection::open_in_memory().unwrap(),
            goal_key: vec![1],
        };
        db.db.execute_batch("CREATE TABLE routes(goal BLOB,slot INTEGER,flow BLOB,passes INTEGER,misses INTEGER,touched INTEGER,PRIMARY KEY(goal,slot))").unwrap();
        let mut inputs = Inputs::default();
        let demo = inputs.pin("demo").unwrap();
        let digest = demo.fingerprint().unwrap();
        db.record(&goal, 0, digest, false).unwrap();
        db.record(&goal, 0, digest, false).unwrap();
        let mut adapted = goal.clone();
        db.apply(&mut adapted, &mut inputs).unwrap();
        assert_eq!(crate::agent::plan(&adapted).unwrap(), vec![1]);
        let mut reordered = goal.clone();
        reordered.skills.swap(0, 1);
        reordered.skills[1].cost = 3;
        db.apply(&mut reordered, &mut inputs).unwrap();
        assert_eq!(reordered.skills[1].cost, 9);
        db.record(&goal, 0, &[42], true).unwrap();
        db.apply(&mut goal, &mut inputs).unwrap();
        assert_eq!(goal.skills[0].cost, 1);
        for slot in 0..300 {
            goal.skills[0].id = format!("skill-{slot}");
            db.record(&goal, 0, digest, true).unwrap();
        }
        assert_eq!(
            db.db
                .query_row("SELECT count(*) FROM routes", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            LIMIT
        );
    }
}
