//! Historical experience for one trusted registry binding. Only the live
//! admitted execution path creates an attempt; public receipts are read-only.
use super::saved_text::{self, Evidence};
use crate::{local_files, task_integrity::Fault, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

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

impl Environment {
    fn detect() -> Option<Self> {
        use std::os::windows::ffi::OsStringExt;
        #[repr(C)]
        struct OsVersion {
            size: u32,
            major: u32,
            minor: u32,
            build: u32,
            platform: u32,
            service_pack: [u16; 128],
        }
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(version: *mut OsVersion) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetWindowsDirectoryW(buffer: *mut u16, len: u32) -> u32;
        }
        let mut version = OsVersion {
            size: std::mem::size_of::<OsVersion>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            service_pack: [0; 128],
        };
        if unsafe { RtlGetVersion(&mut version) } != 0 || version.build == 0 {
            return None;
        }
        let mut windows = [0; 512];
        let length =
            unsafe { GetWindowsDirectoryW(windows.as_mut_ptr(), windows.len() as u32) } as usize;
        if length == 0 || length >= windows.len() {
            return None;
        }
        let temp = local_files::Directory::local(&std::env::temp_dir()).ok()?;
        temp.require_ntfs().ok()?;
        // Use the volume mount point, including any volumes mounted in a directory.
        // No path, workstation ID or volume serial is persisted.
        let system_drive = std::ffi::OsString::from_wide(&windows[..length]);
        let system_volume = mount_point(Path::new(&system_drive))?;
        let temp_volume = mount_point(&temp.path)?;
        Some(Self {
            profile: PROFILE.into(),
            windows: [version.major, version.minor, version.build],
            architecture: std::env::consts::ARCH.into(),
            storage: if system_volume.eq_ignore_ascii_case(&temp_volume) {
                "system_volume_ntfs"
            } else {
                "other_local_volume_ntfs"
            }
            .into(),
        })
    }
}

fn mount_point(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetVolumePathNameW};
    let wide: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut answer = [0; 512];
    unsafe { GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut answer) }.ok()?;
    let length = answer.iter().position(|c| *c == 0)?;
    if length == 0 {
        return None;
    }
    String::from_utf16(&answer[..length]).ok()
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

impl Identity {
    pub(super) fn current(
        binding_id: &str,
        skill: &super::super::Skill,
        binding: &saved_text::Binding,
        contract_sha256: String,
    ) -> Result<Self> {
        Ok(Self::for_binding(skill, binding)?(
            binding_id,
            contract_sha256,
        ))
    }

    /// The binary metadata and observed host belong to one report, not a
    /// process-wide environment cache. A new review/report probes again.
    pub(super) fn for_binding(
        skill: &super::super::Skill,
        binding: &saved_text::Binding,
    ) -> Result<impl Fn(&str, String) -> Self> {
        let metadata = serde_json::to_value(binding)?;
        let mut capabilities =
            serde_json::from_value::<Vec<String>>(serde_json::to_value(skill.requires)?)?;
        capabilities.sort_unstable();
        let operation = skill.id;
        let version = skill.version;
        let verifier = skill.verifier;
        let implementation = implementation()?;
        let adapter: String = serde_json::from_value(metadata["adapter"].clone())?;
        let adapter_version = serde_json::from_value(metadata["adapter_version"].clone())?;
        let capability_contract_version =
            serde_json::from_value(metadata["contract_version"].clone())?;
        let environment = Environment::detect();
        Ok(move |binding_id: &str, contract_sha256| Self {
            binding_id: binding_id.into(),
            operation: operation.into(),
            version,
            implementation: implementation.into(),
            adapter: adapter.clone(),
            adapter_version,
            capability_contract_version,
            capabilities: capabilities.clone(),
            verifier: verifier.into(),
            verifier_version: saved_text::VERIFIER_VERSION,
            contract_sha256,
            environment: environment.clone(),
        })
    }
}

fn implementation() -> Result<&'static str> {
    static KEY: super::Compiled<String> = super::Compiled::new();
    super::compiled(&KEY, compute_implementation).map(String::as_str)
}

fn compute_implementation() -> Result<String> {
    // Hash effect code and its execution/ownership dependencies. The registry's
    // ordering, planning costs, and the release commit are outside this key.
    let flow = include_str!("../flow.rs");
    let section = |start, end| -> Result<&str> {
        flow.split_once(start)
            .and_then(|(_, body)| body.split_once(end))
            .map(|(body, _)| body)
            .ok_or_else(|| "Fixture implementation boundary is missing".into())
    };
    let mut hash = Sha256::new();
    for input in [
        b"reflexcore.admitted-fixture.effect.v1".as_slice(),
        include_bytes!("saved_text.rs").as_slice(),
        section("struct FlowLock", "enum PendingEffect")?.as_bytes(),
        section("struct FixtureProcess", "fn demo(")?.as_bytes(),
        section("const DISCOVERY_TITLE", "fn observe_discovery_fixture")?.as_bytes(),
        section("fn start_fixture_profile", "enum FixtureState")?.as_bytes(),
        include_bytes!("../local_files.rs").as_slice(),
        include_bytes!("../task_integrity.rs").as_slice(),
        include_bytes!("../observer.rs").as_slice(),
        include_bytes!("../uia_actions.rs").as_slice(),
        include_bytes!("../uia_actions/session.rs").as_slice(),
        include_bytes!("../../tools/ReflexCore-Fixture.ps1").as_slice(),
    ] {
        let input = super::normalize_lines(input);
        hash.update((input.len() as u64).to_le_bytes());
        hash.update(input);
    }
    Ok(format!("{:x}", hash.finalize()))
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

struct Provenance {
    executable: String,
    source_commit: Option<&'static str>,
}

impl Provenance {
    fn current() -> Result<Self> {
        let mut binary = fs::File::open(std::env::current_exe()?)?;
        let mut digest = Sha256::new();
        io::copy(&mut binary, &mut digest)?;
        Ok(Self {
            executable: format!("{:x}", digest.finalize()),
            source_commit: option_env!("REFLEXCORE_SOURCE_COMMIT")
                .or(option_env!("GITHUB_SHA"))
                .filter(|value| value.len() == 40 && value.bytes().all(|c| c.is_ascii_hexdigit())),
        })
    }
}

pub(super) struct Store {
    db: Connection,
    _directory: local_files::Directory,
}

fn path() -> Result<PathBuf> {
    Ok(std::env::current_dir()?.join(crate::agent::memory::DB))
}

impl Store {
    fn open(path: &Path, write: bool) -> Result<Option<Self>> {
        if write {
            let private = path.parent().ok_or("Missing experience directory")?;
            let data = private.parent().ok_or("Missing runtime data directory")?;
            let _data = local_files::Directory::local(data)?;
            match fs::create_dir(private) {
                Ok(()) => (),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => (),
                Err(err) => return Err(err.into()),
            }
        } else if !path.try_exists()? {
            return Ok(None);
        }
        let (directory, path) = local_files::target(path)?;
        directory.require_ntfs()?;
        match local_files::open(&path, true, 7) {
            Ok(file) => {
                saved_text::file_identity(&file)?;
            }
            Err(err) if write && err.kind() == io::ErrorKind::NotFound => (),
            Err(err) => return Err(err.into()),
        }
        let mode = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let mut db = Connection::open_with_flags(path, mode | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
        db.busy_timeout(Duration::from_millis(300))?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        if write {
            db.execute_batch("PRAGMA synchronous=FULL;")?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if !Self::check_schema(&tx)? {
                tx.execute_batch(DDL)?;
            }
            tx.commit()?;
        } else if !Self::check_schema(&db)? {
            return Ok(None);
        }
        Ok(Some(Self {
            db,
            _directory: directory,
        }))
    }

    fn check_schema(db: &Connection) -> Result<bool> {
        let sql: Option<String> = db
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name='skill_experience_v1' AND type='table'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match sql {
            Some(sql) if sql == DDL => Ok(true),
            None => Ok(false),
            _ => Err("Incompatible experience table".into()),
        }
    }

    // The caller holds the Phase D admission write transaction. That existing
    // lock serializes reuse and revocation, including recovery after a crash.
    pub(super) fn start(run: &str, identity: &Identity, proposal: &str) -> Result<Self> {
        let mut store = Self::open(&path()?, true)?.ok_or("Experience storage unavailable")?;
        store.begin(run, identity, proposal, &Provenance::current()?)?;
        Ok(store)
    }

    fn begin(
        &mut self,
        run: &str,
        identity: &Identity,
        proposal: &str,
        provenance: &Provenance,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::interrupt_pending(&tx)?;
        tx.execute(
            "INSERT INTO skill_experience_v1
             VALUES (?1,?2,?3,?4,?5,'running','unknown',NULL)",
            params![
                run,
                serde_json::to_string(identity)?,
                proposal,
                provenance.executable,
                provenance.source_commit
            ],
        )?;
        tx.execute(
            "DELETE FROM skill_experience_v1 WHERE rowid IN (
                SELECT rowid FROM skill_experience_v1 ORDER BY rowid DESC LIMIT -1 OFFSET ?1
             )",
            [RETAIN as u32],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn interrupt_pending(db: &Connection) -> Result<usize> {
        Ok(db.execute(
            "UPDATE skill_experience_v1 SET execution='interrupted' WHERE execution='running'",
            [],
        )?)
    }

    pub(super) fn recover() -> Result<usize> {
        let path = path()?;
        if !path.try_exists()? {
            return Ok(0);
        }
        let mut store = Self::open(&path, true)?.ok_or("Experience storage unavailable")?;
        let tx = store
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let count = Self::interrupt_pending(&tx)?;
        tx.commit()?;
        Ok(count)
    }

    pub(super) fn finish(&mut self, run: &str, result: &Result<Evidence<'_>>) -> Result<()> {
        let (execution, effect, readback) = classify(run, result);
        self.finish_classified(run, execution, effect, readback)
    }

    fn finish_classified(
        &mut self,
        run: &str,
        execution: &str,
        effect: &str,
        readback: Option<i64>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Terminal deliveries never insert. Even an evicted run cannot be
        // recreated by replaying an old result.
        let count = tx.execute(
            "UPDATE skill_experience_v1 SET execution=?2,effect=?3,readback_us=?4
             WHERE run=?1 AND execution='running'",
            params![run, execution, effect, readback],
        )?;
        if count == 0 {
            let prior: Option<(String, String, Option<i64>)> = tx
                .query_row(
                    "SELECT execution,effect,readback_us FROM skill_experience_v1 WHERE run=?1",
                    [run],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if !prior.is_some_and(|(s, e, t)| s == execution && e == effect && t == readback) {
                return Err("No matching pending or terminal experience".into());
            }
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(test)]
    fn inspect(&self, current: &Identity, detailed: bool) -> Result<Value> {
        Ok(inspect_rows(&self.db, std::slice::from_ref(current), detailed)?.remove(0))
    }
}

// One SELECT gives every scope in a bundle the same SQLite read snapshot.
// Stream the retained rows: only the bounded recent section is kept per scope.
fn inspect_rows(db: &Connection, scopes: &[Identity], detailed: bool) -> Result<Vec<Value>> {
    let mut reports: Vec<_> = scopes.iter().map(|_| Report::default()).collect();
    let mut stmt = db.prepare(
        "SELECT run,identity,proposal,executable,source_commit,execution,effect,readback_us
         FROM skill_experience_v1 ORDER BY rowid DESC LIMIT 256",
    )?;
    let mut rows = stmt.query([])?;
    let mut ordinal = 0;
    while let Some(row) = rows.next()? {
        let identity: Identity = serde_json::from_str(&row.get::<_, String>(1)?)?;
        let execution: String = row.get(5)?;
        let effect: String = row.get(6)?;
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
            let relation = compare(&identity, current);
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
    Ok(scopes
        .iter()
        .zip(reports)
        .map(|(scope, report)| report.finish(scope))
        .collect())
}

fn classify(run: &str, result: &Result<Evidence<'_>>) -> (&'static str, &'static str, Option<i64>) {
    match result {
        Ok(proof) if proof.matches_qualification(run, true) => (
            "completed",
            "verified_match",
            Some(proof.readback_us().min(i64::MAX as u64) as i64),
        ),
        Err(error) => match error.downcast_ref::<Fault>() {
            Some(Fault::VerificationFailed) => ("failed", "verified_mismatch", None),
            Some(Fault::Cancelled | Fault::CancelledUnknown) => ("cancelled", "unknown", None),
            _ => ("failed", "unknown", None),
        },
        _ => ("failed", "unknown", None),
    }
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

pub(super) fn inspect_many(scopes: &[Identity], detailed: bool) -> Result<Vec<Value>> {
    match Store::open(&path()?, false)? {
        Some(store) => inspect_rows(&store.db, scopes, detailed),
        None => Ok(scopes
            .iter()
            .map(|scope| Report::default().finish(scope))
            .collect()),
    }
}

pub(super) fn inspect(current: &Identity, detailed: bool) -> Result<Value> {
    Ok(inspect_many(std::slice::from_ref(current), detailed)?.remove(0))
}

#[cfg(test)]
#[path = "experience/tests.rs"]
mod tests;
