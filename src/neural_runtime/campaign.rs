//! Durable, process-independent reservation accounting for the checkpoint-two pilot.
pub(crate) mod console;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use std::{path::Path, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CAMPAIGN: &str = "intent-repair-v2";

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Units {
    pub(super) seconds: u32,
    pub(super) generations: u32,
    pub(super) updates: u32,
    pub(super) microbatches: u32,
}

impl Units {
    fn fits(self, cap: Self) -> bool {
        self.seconds <= cap.seconds
            && self.generations <= cap.generations
            && self.updates <= cap.updates
            && self.microbatches <= cap.microbatches
    }
}

pub(super) const CEILING: Units = Units {
    seconds: 7200,
    generations: 600,
    updates: 320,
    microbatches: 1280,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    campaign: String,
    total: Units,
    buckets: std::collections::BTreeMap<String, Units>,
}

impl Plan {
    fn compiled() -> Result<Self> {
        let plan: Self = serde_json::from_str(include_str!("intent-repair-v2.json"))?;
        let mut sum = Units {
            seconds: 0,
            generations: 0,
            updates: 0,
            microbatches: 0,
        };
        for u in plan.buckets.values() {
            sum.seconds = sum
                .seconds
                .checked_add(u.seconds)
                .ok_or("seconds overflow")?;
            sum.generations = sum
                .generations
                .checked_add(u.generations)
                .ok_or("generation overflow")?;
            sum.updates = sum
                .updates
                .checked_add(u.updates)
                .ok_or("update overflow")?;
            sum.microbatches = sum
                .microbatches
                .checked_add(u.microbatches)
                .ok_or("microbatch overflow")?;
        }
        if plan.campaign != CAMPAIGN || !sum.fits(plan.total) || !plan.total.fits(CEILING) {
            return Err("invalid cumulative allocation".into());
        }
        Ok(plan)
    }
}

pub(crate) struct Ledger(Connection);

/// Read-only qualification checks never create a database or infer a terminal
/// result from a reservation. The optional connection represents missing history.
pub(super) struct ReadEvidence(Option<Connection>);

impl ReadEvidence {
    pub(super) fn host() -> Result<Self> {
        Self::open(&ledger_root()?.join("campaign-v2.sqlite"))
    }

    fn open(path: &Path) -> Result<Self> {
        let Some(db) = existing_connection(path)? else {
            return Ok(Self(None));
        };
        db.execute_batch("BEGIN DEFERRED")?;
        let installed = has_table(&db, "evaluation_receipt")?;
        Ok(Self(installed.then_some(db)))
    }

    pub(super) fn confirmed(&self, study: &str, attempt: u64, profile: &str, sha: &str) -> Result<bool> {
        let Some(db) = &self.0 else { return Ok(false); };
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempt a JOIN evaluation_receipt e ON e.attempt=a.id
                WHERE a.id=?1 AND a.campaign=?2 AND a.profile=?3 AND a.status='ended'
                AND a.generations=1 AND e.sha256=?4)",
            params![i64::try_from(attempt)?,study,profile,sha], |r| r.get(0),
        )?)
    }
}

// A diagnostic reader must not initialize a new profile, migrate an old
// ledger, or negotiate journal mode while another process owns the writer.
fn existing_connection(path: &Path) -> Result<Option<Connection>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_millis(250))?;
    Ok(Some(db))
}

fn has_table(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name], |r| r.get(0),
    )?)
}

fn ledger_root() -> Result<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("per-user runtime root unavailable")?;
    Ok(std::path::PathBuf::from(local).join("ReflexCore").join("neural-runtime"))
}

#[derive(Debug)]
pub(crate) struct HostPressure;

impl std::fmt::Display for HostPressure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("provider admission deferred under measured host pressure")
    }
}

impl std::error::Error for HostPressure {}

/// The short SQLite transaction is complete before control returns to a caller.
pub(crate) struct SharedRequest {
    ledger: Ledger,
    id: i64,
}

impl SharedRequest {
    pub(crate) fn begin(client: &str, model: &str) -> Result<Self> {
        if model.is_empty()
            || model.len() > 128
            || !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:/-".contains(&b))
        {
            return Err("invalid provider model".into());
        }
        let sampled=super::owned::headroom()?;
        if sampled.available < 768*1024*1024 || sampled.commit < 1024*1024*1024 {
            return Err(HostPressure.into());
        }
        let ledger = Ledger::host()?;
        Self::begin_in(ledger, client, model)
    }

    pub(crate) fn begin_in(mut ledger: Ledger, client: &str, model: &str) -> Result<Self> {
        let tx = ledger
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // A new explicit client request may clear an interrupted console
        // readback only when its original child proved the POST had ended.
        // This transaction cannot replay the old request or charge a campaign.
        console::reconcile(&tx, None)?;
        // Completed non-campaign requests have no historical spending authority.
        tx.execute(
            "DELETE FROM attempt WHERE campaign='local-provider' AND status='ended'",
            [],
        )?;
        tx.execute("INSERT INTO attempt(campaign,profile,recipe,status,seconds,generations,updates,microbatches)
            VALUES('local-provider',?1,?2,'reserved',0,0,0,0)", params![model,client])?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(Self { ledger, id })
    }

    pub(crate) fn close(mut self, terminal: bool) -> Result<()> {
        if terminal {
            self.ledger.finish(
                self.id,
                Units {
                    seconds: 0,
                    generations: 0,
                    updates: 0,
                    microbatches: 0,
                },
            )
        } else {
            self.ledger.unknown(self.id)
        }
    }
}

fn terminal_ack(mut input: impl std::io::Read) -> bool {
    // Some .NET Framework writers prepend a UTF-8 preamble to the pipe.
    matches!(console::first_byte(&mut input), Ok(b'1'))
}

/// A private pipe belongs to one cooperating client. EOF or a malformed
/// acknowledgement leaves the endpoint unavailable for subsequent heavy work.
pub(crate) fn shared_pipe(client: &str, model: &str) -> Result<()> {
    use std::io::Write;
    if !matches!(client, "vision" | "console" | "shared-control" | "benchmark") {
        return Err("unsupported client".into());
    }
    let request = SharedRequest::begin(client, model)?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "reserved")?;
    out.flush()?;
    let ended = terminal_ack(std::io::stdin().lock());
    request.close(ended)
}

pub(crate) fn recover() -> Result<()> {
    println!(
        "{}",
        serde_json::json!({"recovered":Ledger::host()?.recover_owned()?})
    );
    Ok(())
}

pub(crate) fn status() -> Result<()> {
    println!("{}", status_at(&ledger_root()?.join("campaign-v2.sqlite"))?);
    Ok(())
}

fn status_at(path: &Path) -> Result<serde_json::Value> {
    let Some(db) = existing_connection(path)? else {
        return Ok(serde_json::json!({"campaign":CAMPAIGN,"active":null,"provider":null,"charges":[]}));
    };
    let snapshot = db.unchecked_transaction()?;
    let mut statement=snapshot.prepare("SELECT bucket,COUNT(*),SUM(seconds),SUM(generations),SUM(updates),SUM(microbatches) FROM attempt WHERE campaign=?1 GROUP BY bucket ORDER BY bucket")?;
    let charges=statement.query_map([CAMPAIGN],|r|Ok(serde_json::json!({"bucket":r.get::<_,String>(0)?,
        "attempts":r.get::<_,i64>(1)?,"charged_seconds":r.get::<_,i64>(2)?,"generations":r.get::<_,i64>(3)?,
        "charged_updates":r.get::<_,i64>(4)?,"charged_microbatches":r.get::<_,i64>(5)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    let status = serde_json::json!({
        "campaign": CAMPAIGN, "active": active_on(&snapshot)?, "provider": console::status(&snapshot)?,
        "charges": charges,
    });
    snapshot.commit()?;
    Ok(status)
}

impl Ledger {
    pub(super) fn host() -> Result<Self> {
        Self::open(&ledger_root()?)
    }

    pub(crate) fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let db = Connection::open(root.join("campaign-v2.sqlite"))?;
        db.busy_timeout(Duration::from_millis(250))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS attempt(
            id INTEGER PRIMARY KEY, bucket TEXT NOT NULL DEFAULT 'outside', campaign TEXT NOT NULL, profile TEXT NOT NULL, recipe TEXT NOT NULL,
            status TEXT NOT NULL CHECK(status IN ('reserved','unknown','ended')),
            seconds INTEGER NOT NULL, generations INTEGER NOT NULL, updates INTEGER NOT NULL, microbatches INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS console_completion(
            attempt INTEGER PRIMARY KEY, model TEXT NOT NULL, ticket TEXT NOT NULL UNIQUE CHECK(length(ticket)=32));
            CREATE TABLE IF NOT EXISTS owned_job(attempt INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, pid INTEGER NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS evaluation_receipt(attempt INTEGER PRIMARY KEY, sha256 TEXT NOT NULL CHECK(length(sha256)=64));
            CREATE UNIQUE INDEX IF NOT EXISTS heavy_slot ON attempt((1)) WHERE status != 'ended';")?;
        Ok(Self(db))
    }

    pub(crate) fn reserve(
        &mut self,
        owner: Option<&crate::uia_actions::session::ModelOwner>,
        bucket: &str,
        profile: &str,
        recipe: &str,
        amount: Units,
        limit: Units,
    ) -> Result<i64> {
        let digest = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !digest(profile)
            || !digest(recipe)
            || !limit.fits(CEILING)
            || !amount.fits(limit)
            || amount.seconds == 0
        {
            return Err("invalid campaign reservation".into());
        }
        let plan = Plan::compiled()?;
        let allocation = *plan.buckets.get(bucket).ok_or("unknown campaign bucket")?;
        if !limit.fits(plan.total) || !amount.fits(allocation) {
            return Err("allocation exceeded".into());
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if matches!(bucket,"fit_a"|"fit_b") && tx.query_row("SELECT EXISTS(SELECT 1 FROM attempt WHERE campaign=?1 AND bucket=?2 AND recipe<>?3)",params![CAMPAIGN,bucket,recipe],|r|r.get::<_,bool>(0))? {
            return Err("substantive recipe already frozen".into());
        }
        for (caps, selected) in [(limit, None), (allocation, Some(bucket))] {
            let fits: bool = tx.query_row(
            "SELECT COALESCE(SUM(seconds),0)+?2<=?6
        AND COALESCE(SUM(generations),0)+?3<=?7 AND COALESCE(SUM(updates),0)+?4<=?8
        AND COALESCE(SUM(microbatches),0)+?5<=?9 FROM attempt WHERE campaign=?1 AND (?10 IS NULL OR bucket=?10)",
            params![
                CAMPAIGN,
                amount.seconds,
                amount.generations,
                amount.updates,
                amount.microbatches,
                caps.seconds,
                caps.generations,
                caps.updates,
                caps.microbatches, selected
            ],
            |r| r.get(0),
        )?;
            if !fits {
                return Err("campaign allowance exhausted".into());
            }
        }
        tx.execute("INSERT INTO attempt(bucket,campaign,profile,recipe,status,seconds,generations,updates,microbatches)
        VALUES(?8,?1,?2,?3,'reserved',?4,?5,?6,?7)",params![CAMPAIGN,profile,recipe,amount.seconds,amount.generations,amount.updates,amount.microbatches,bucket])?;
        let id = tx.last_insert_rowid();
        if let Some(owner) = owner {
            tx.execute(
                "INSERT INTO owned_job VALUES(?1,?2,?3,?4)",
                params![id, owner.job_name, owner.pid, i64::try_from(owner.created)?],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub(super) fn recover_owned(&mut self) -> Result<bool> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row:Option<(i64,String)>=tx.query_row("SELECT a.id,j.name FROM attempt a JOIN owned_job j ON j.attempt=a.id WHERE a.status='reserved'",[],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        let Some((id, name)) = row else {
            return Ok(false);
        };
        // The global kernel object outlives every associated process. A denied
        // open or existing object cannot prove the previously owned tree ended.
        if !crate::uia_actions::session::model_job_gone(&name)? {
            return Ok(false);
        }
        tx.execute(
            "UPDATE attempt SET status='ended' WHERE id=?1 AND status='reserved'",
            [id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    // Only the owning supervisor may call this after witnessing terminal exit.
    pub(crate) fn finish(&mut self, id: i64, observed: Units) -> Result<()> {
        self.finish_with_receipt(id, observed, None)
    }

    pub(super) fn finish_with_receipt(
        &mut self,
        id: i64,
        observed: Units,
        receipt: Option<&str>,
    ) -> Result<()> {
        if let Some(sha) = receipt {
            if observed.generations != 1 || sha.len() != 64
                || !sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("invalid evaluation receipt identity".into());
            }
        }
        let tx = self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("UPDATE attempt SET status='ended',seconds=?2,generations=?3,updates=?4,microbatches=?5
         WHERE id=?1 AND status='reserved' AND generations>=?3 AND updates>=?4 AND microbatches>=?5",
         params![id,observed.seconds,observed.generations,observed.updates,observed.microbatches])? != 1 {
            return Err("invalid or duplicate terminal accounting".into());
        }
        if let Some(sha) = receipt {
            tx.execute("INSERT INTO evaluation_receipt VALUES(?1,?2)", params![id,sha])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn unknown(&mut self, id: i64) -> Result<()> {
        if self.0.execute(
            "UPDATE attempt SET status='unknown' WHERE id=?1 AND status='reserved'",
            [id],
        )? != 1
        {
            return Err("invalid unknown termination".into());
        }
        Ok(())
    }

    pub(crate) fn active(&self) -> Result<Option<(i64, String)>> {
        active_on(&self.0)
    }
}

fn active_on(db: &Connection) -> Result<Option<(i64, String)>> {
    Ok(db.query_row(
        "SELECT id,status FROM attempt WHERE status!='ended'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_terminal_evidence_survives_reopen_without_accepting_pending_or_altered_rows() {
        let root = std::env::temp_dir().join(crate::task_integrity::run_id());
        let path = root.join("campaign-v2.sqlite");
        assert!(!ReadEvidence::open(&path).unwrap().confirmed(CAMPAIGN, 1, "", "").unwrap());
        assert!(!path.exists());
        let mut ledger = Ledger::open(&root).unwrap();
        let profile = "a".repeat(64);
        let receipt = "b".repeat(64);
        let amount = Units { seconds: 1, generations: 1, updates: 0, microbatches: 0 };
        let id = ledger.reserve(None, "protocol", &profile, &profile, amount, CEILING).unwrap();
        let pending = ReadEvidence::open(&path).unwrap();
        assert!(!pending.confirmed(CAMPAIGN, id as u64, &profile, &receipt).unwrap());
        ledger.finish_with_receipt(id, amount, Some(&receipt)).unwrap();
        assert!(!pending.confirmed(CAMPAIGN, id as u64, &profile, &receipt).unwrap());
        drop((pending, ledger));
        let reopened = ReadEvidence::open(&path).unwrap();
        assert!(reopened.confirmed(CAMPAIGN, id as u64, &profile, &receipt).unwrap());
        assert!(!reopened.confirmed("foreign", id as u64, &profile, &receipt).unwrap());
        assert!(!reopened.confirmed(CAMPAIGN, id as u64, &receipt, &receipt).unwrap());
        assert!(!reopened.confirmed(CAMPAIGN, id as u64, &profile, &profile).unwrap());
        drop(reopened);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exact_ack_accepts_an_eager_utf8_preamble_but_not_partial_or_wrong_bytes() {
        for ack in [b"1".as_slice(), b"\xef\xbb\xbf1"] {
            assert!(terminal_ack(ack));
        }
        for ack in [b"".as_slice(), b"\xef", b"\xef\xbb\xbf", b"\xef\xbb\xbf0", b"0", b" 1"] {
            assert!(!terminal_ack(ack));
        }
    }

    #[test]
    fn budgets_survive_recipes_and_unknown_termination() {
        let root = std::env::temp_dir().join(crate::task_integrity::run_id());
        let hash = "a".repeat(64);
        let caps = Units {
            seconds: 8,
            generations: 3,
            updates: 2,
            microbatches: 8,
        };
        let debit = Units {
            seconds: 4,
            generations: 2,
            updates: 0,
            microbatches: 0,
        };
        let mut a = Ledger::open(&root).unwrap();
        let id = a
            .reserve(None, "protocol", &hash, &hash, debit, caps)
            .unwrap();
        let mut other = Ledger::open(&root).unwrap();
        assert!(other
            .reserve(None, "protocol", &hash, &hash, debit, caps)
            .is_err());
        a.finish(id, debit).unwrap();
        assert!(a.finish(id, debit).is_err());
        drop(a);
        assert!(other
            .reserve(None, "protocol", &hash, &"b".repeat(64), debit, caps)
            .is_err());
        let one = Units {
            generations: 1,
            ..debit
        };
        let last = other
            .reserve(None, "protocol", &hash, &hash, one, caps)
            .unwrap();
        other.unknown(last).unwrap();
        drop(other);
        let mut reopened = Ledger::open(&root).unwrap();
        assert_eq!(reopened.active().unwrap(), Some((last, "unknown".into())));
        assert!(reopened.finish(last, one).is_err());
        drop(reopened);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod recovery_tests;
