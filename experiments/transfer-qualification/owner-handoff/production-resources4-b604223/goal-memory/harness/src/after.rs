//! Bounded online reliability estimates for existing, independently checked Flow skills.
use crate::{agent::Goal, flow::Inputs};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(crate) const DB: &str = "data/private/goal-memory-v1.sqlite3";
const LIMIT: i64 = 256;

// Preserve the exact compact JSON byte stream and domain, but let Serde
// write directly into the SHA-256 state rather than materializing a JSON Vec.
fn json_key(value: &impl serde::Serialize, domain: &[u8]) -> Result<[u8; 32]> {
    let mut digest = Sha256::new();
    digest.update(domain);
    serde_json::to_writer(&mut digest, value)?;
    Ok(digest.finalize().into())
}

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
        let goal_key = json_key(goal, b"")?.to_vec();
        Ok(Some(Self { db, goal_key }))
    }
    fn skill_key(goal: &Goal, slot: usize) -> Result<[u8; 32]> {
        let skill = &goal.skills[slot];
        let context = goal.guard.as_ref().map(|guard|
            (&guard.window, &guard.states[&skill.from], &guard.states[&skill.to]));
        json_key(
            &(&skill.id, skill.version.unwrap_or(1), &skill.from, &skill.to, context),
            b"reflexcore.skill-reliability.v1\0",
        )
    }

    pub(super) fn apply(&self, goal: &mut Goal, inputs: &mut Inputs) -> Result<()> {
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
                None => read(&self.goal_key, i64::try_from(slot)?, &mut query)?,
            };
            let Some((saved, passes, misses)) = history else { continue };
            let skill = &mut goal.skills[slot];
            if misses == 0 || !inputs.pin(&skill.flow).is_ok_and(|input| input.fingerprint() == Some(&saved)) {
                continue;
            }
            let penalty = skill.cost * misses.min(64) / (1 + passes.min(64));
            skill.cost = skill.cost.saturating_add(penalty.min(skill.cost * 4)).min(10_000);
        }
        Ok(())
    }

    pub(super) fn record(&mut self, goal: &Goal, slot: usize, flow: &[u8], passed: bool) -> Result<()> {
        let key = Self::skill_key(goal, slot)?;
        let tx = self.db.transaction()?;
        // Seed an unambiguous legacy row once; older versions can still read it.
        tx.execute(
            "INSERT OR IGNORE INTO routes
             SELECT ?1,0,flow,passes,misses,touched FROM routes WHERE goal=?2 AND slot=?3 AND flow=?4",
            params![key.as_slice(), self.goal_key, i64::try_from(slot)?, flow],
        )?;
        // Decay saturated histories together so a repaired skill can recover.
        tx.execute("INSERT INTO routes VALUES (?1,?2,?3,?4,?5,1+coalesce((SELECT max(touched) FROM routes),0))
            ON CONFLICT(goal,slot) DO UPDATE SET
              passes=excluded.passes+CASE WHEN flow<>excluded.flow THEN 0 WHEN passes+misses>=64 THEN passes/2 ELSE passes END,
              misses=excluded.misses+CASE WHEN flow<>excluded.flow THEN 0 WHEN passes+misses>=64 THEN misses/2 ELSE misses END,
              flow=excluded.flow,touched=excluded.touched",
            params![key.as_slice(), 0, flow, passed as i32, (!passed) as i32])?;
        tx.execute(
            "DELETE FROM routes WHERE (goal,slot) IN (
            SELECT goal,slot FROM routes ORDER BY touched DESC LIMIT -1 OFFSET ?1)",
            [LIMIT],
        )?;
        tx.commit()?;
        Ok(())
    }
}


pub(super) fn goal_hash(goal:&Goal)->Result<Vec<u8>> {
    let goal_key = json_key(goal, b"")?.to_vec();
    Ok(goal_key)
}
pub(super) fn keys(goal:&Goal)->Result<Vec<Vec<u8>>>{
    (0..goal.skills.len()).map(|slot| {
        let key=Memory::skill_key(goal,slot)?;
        let bytes:&[u8]=key.as_ref();
        Ok(bytes.to_vec())
    }).collect()
}
pub(super) fn key_batch(goal:&Goal)->Result<u64>{
    let mut total=0_u64;
    for slot in 0..goal.skills.len(){
        let key=Memory::skill_key(goal,slot)?;
        let bytes:&[u8]=key.as_ref();
        std::hint::black_box(bytes);
        total=total.wrapping_add(u64::from_le_bytes(bytes[..8].try_into().unwrap()));
    }
    Ok(total)
}
pub(super) fn memory(goal:&Goal)->Result<Memory>{
    let db=Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS routes (
                goal BLOB NOT NULL, slot INTEGER NOT NULL, flow BLOB NOT NULL,
                passes INTEGER NOT NULL, misses INTEGER NOT NULL, touched INTEGER NOT NULL,
                PRIMARY KEY(goal,slot)) WITHOUT ROWID;")?;
    Ok(Memory{db,goal_key:goal_hash(goal)?})
}
pub(super) fn rows(m:&Memory)->Result<Vec<(Vec<u8>,i64,Vec<u8>,i64,i64,i64)>>{
    let mut stmt=m.db.prepare("SELECT goal,slot,flow,passes,misses,touched FROM routes ORDER BY goal,slot")?;
    let rows=stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub(super) fn seed_legacy(m:&Memory,slot:i64,digest:&[u8],passes:i64,misses:i64)->Result<()>{
    m.db.execute("INSERT INTO routes VALUES(?1,?2,?3,?4,?5,1)",params![m.goal_key,slot,digest,passes,misses])?;
    Ok(())
}
pub(super) fn bad_row(m:&Memory,raw_key:&[u8],slot:i64,field:&str)->Result<()>{
    m.db.execute("INSERT OR REPLACE INTO routes VALUES(?1,?2,x'AB',1,1,1)",params![raw_key,slot])?;
    let sql=match field {
        "flow"=>"UPDATE routes SET flow='not a blob' WHERE goal=?1 AND slot=?2",
        "passes"=>"UPDATE routes SET passes=-1 WHERE goal=?1 AND slot=?2",
        "misses"=>"UPDATE routes SET misses=4294967296 WHERE goal=?1 AND slot=?2",
        _=>panic!("fixture field"),
    };
    m.db.execute(sql,params![raw_key,slot])?;
    Ok(())
}
pub(super) fn abort_record(m:&Memory)->Result<()>{
    m.db.execute_batch("CREATE TRIGGER stop_insert BEFORE INSERT ON routes BEGIN SELECT RAISE(ABORT,'owned fixture abort'); END;")?;
    Ok(())
}
pub(super) fn serializer_error(value:&impl serde::Serialize)->Result<Vec<u8>>{Ok(json_key(value,b"")?.to_vec())}
