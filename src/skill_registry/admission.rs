//! The catalog admits a fixture binding, not a new operation. Proof and the
//! pending proposal never cross the operator input boundary.
use super::{discovery, saved_text, Skill};
#[path = "experience.rs"]
mod experience;
#[path = "sdk.rs"]
pub(crate) mod sdk;
use crate::{local_files, task_integrity, Result};
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant},
};

pub(crate) const FIXTURE_DISK_VERIFIER_VERSION: u32 = saved_text::VERIFIER_VERSION;

const SLOT: &str = "document-preview.saved-text";
const STORE: &str = "data/skill-admission.sqlite3";
const APPLICATION_ID: i64 = 0x52434144;
const STORE_VERSION: i64 = 1;
const CREATE_TABLE: &str = "CREATE TABLE admission (slot INTEGER PRIMARY KEY CHECK(slot=1), record TEXT NOT NULL CHECK(length(CAST(record AS BLOB))<=8192))";
const MAX_RECORD: usize = 8192;
const MAX_DB_BYTES: u64 = 512 * 1024;
const REVIEW_PERIOD: Duration = Duration::from_secs(180);
const FIXTURE_SCRIPT: &[u8] = include_bytes!("../../tools/ReflexCore-Fixture.ps1");
const DESCRIPTOR: &[u8] = include_bytes!("../../examples/discover-document-preview.json");

pub(super) fn fingerprint(value: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(value)?)))
}

const LEGACY_COMPATIBILITY: &[u8] = b"reflexcore.admission.compatibility.v1";
const OWNED_SAVED_TEXT_COMPATIBILITY: &[u8] = b"reflexcore.admission.compatibility.v2";

fn runtime_fingerprint(domain: &[u8], registry_contract: &[u8]) -> String {
    // Bind to the source that implements the effect and verifies ownership.
    // The additive observation module does not participate in skill effects.
    let flow = normalize_lines(include_bytes!("../flow.rs"));
    let flow = flow
        .strip_suffix(b"\n#[path = \"world.rs\"]\npub(crate) mod world;\n")
        .unwrap_or(&flow);
    let mut hash = Sha256::new();
    for input in [
        env!("CARGO_PKG_VERSION").as_bytes(),
        domain,
        include_bytes!("discovery.rs").as_slice(),
        include_bytes!("saved_text.rs").as_slice(),
        registry_contract,
        flow,
        include_bytes!("../local_files.rs").as_slice(),
        include_bytes!("../observer.rs").as_slice(),
        include_bytes!("../task_integrity.rs").as_slice(),
        include_bytes!("../uia_actions.rs").as_slice(),
        include_bytes!("../uia_actions/session.rs").as_slice(),
        FIXTURE_SCRIPT,
    ] {
        // Git checkouts may differ in line endings.
        let normalized = normalize_lines(input);
        hash.update((normalized.len() as u64).to_le_bytes());
        hash.update(normalized);
    }
    format!("{:x}", hash.finalize())
}

// These caches are restricted to values derived exclusively from this binary.
// Never retain a manifest, disk row, external fixture or operator decision here.
type Compiled<T> = OnceLock<std::result::Result<T, String>>;

fn compiled<T>(
    cell: &'static Compiled<T>,
    build: impl FnOnce() -> Result<T>,
) -> Result<&'static T> {
    cell.get_or_init(|| build().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|message| message.as_str().into())
}

fn legacy_runtime_fingerprint() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        runtime_fingerprint(LEGACY_COMPATIBILITY, include_bytes!("../skill_registry.rs"))
    })
}

fn owned_saved_text_fingerprint(contract: &Value) -> Result<String> {
    Ok(runtime_fingerprint(
        OWNED_SAVED_TEXT_COMPATIBILITY,
        &serde_json::to_vec(contract)?,
    ))
}

struct NativeCompatibility {
    contract: Value,
    current: String,
}

fn native_compatibility() -> Result<&'static NativeCompatibility> {
    static VALUE: Compiled<NativeCompatibility> = OnceLock::new();
    compiled(&VALUE, || {
        let (skill, binding) = current_binding()?;
        let contract = contract(skill, binding);
        Ok(NativeCompatibility {
            current: owned_saved_text_fingerprint(&contract)?,
            contract,
        })
    })
}

fn compatible_runtime() -> Result<&'static str> {
    Ok(&native_compatibility()?.current)
}

fn runtime_matches(saved: &str, native_contract: &Value) -> Result<bool> {
    // A cached key never substitutes for the caller's exact native contract.
    let native = native_compatibility()?;
    Ok(native_contract == &native.contract
        && (saved == native.current || saved == legacy_runtime_fingerprint()))
}

pub(crate) fn normalize_lines(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, byte)| *byte != b'\r' || bytes.get(index + 1) != Some(&b'\n'))
        .map(|(_, byte)| byte)
        .collect()
}

pub(crate) fn trusted_fixture() -> Result<File> {
    let path = std::env::current_dir()?.join("tools/ReflexCore-Fixture.ps1");
    let mut file = local_files::open_for_readback(&path)?;
    let mut bytes = Vec::new();
    (&mut file).take(65_537).read_to_end(&mut bytes)?;
    if normalize_lines(&bytes) != normalize_lines(FIXTURE_SCRIPT) {
        return Err("Owned fixture differs from the compiled implementation".into());
    }
    Ok(file)
}

fn contract(skill: &Skill, binding: &saved_text::Binding) -> Value {
    let mut manifest = discovery::candidate(skill, binding, Value::Null);
    let fields = manifest.as_object_mut().expect("candidate object");
    for name in [
        "observation_metrics",
        "effect_verification",
        "status",
        "model_calls",
    ] {
        fields.remove(name);
    }
    manifest["verifier_version"] = saved_text::VERIFIER_VERSION.into();
    manifest["scope"] = "owned_fixture_only".into();
    manifest
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Discovered,
    Validated,
    Qualified,
    PendingOperatorDecision,
    Admitted,
    Rejected,
    Incompatible,
    Stale,
    Revoked,
    Vacant,
    Unavailable,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Verified,
    MismatchRejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    id: String,
    outcome: Outcome,
    readback_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    binding_id: String,
    candidate_sha256: String,
    contract_sha256: String,
    contract: Value,
    runtime_compatibility: String,
    qualification_run: String,
    matching: Trial,
    mismatching: Trial,
    qualification_us: u128,
}

// These states are only constructible by the matching preceding step.
struct Discovered(Value);
struct Validated<'a> {
    candidate: &'a Value,
    skill: &'static Skill,
    binding: &'static saved_text::Binding,
}
struct Qualified(Proposal);

struct Pending {
    proposal: Proposal,
    seal: String,
    opened: Instant,
    prior: Option<String>,
}

impl Discovered {
    fn validate(&self) -> Result<Validated<'_>> {
        let (skill, binding) = discovery::check_candidate(&self.0)?;
        Ok(Validated {
            candidate: &self.0,
            skill,
            binding,
        })
    }
}

impl Validated<'_> {
    fn qualify(self) -> Result<Qualified> {
        let ids = discovery::RunIds::new();
        let evidence = discovery::qualify_candidate(self.candidate, &ids)?;
        self.proposal(&ids, evidence)
    }

    fn proposal(
        self,
        ids: &discovery::RunIds,
        proof: discovery::Qualification<'_>,
    ) -> Result<Qualified> {
        if proof.candidate_sha256 != fingerprint(self.candidate)?
            || !proof.matches_run(ids, self.skill.verifier)
            || !proof.matching.matches_qualification(&ids.run, true)
            || !proof.mismatching.matches_qualification(&ids.run, false)
        {
            return Err("Qualification evidence belongs to a different candidate or run".into());
        }
        let contract = contract(self.skill, self.binding);
        let native = native_compatibility()?;
        if native.contract != contract {
            return Err("Validated binding does not match the compiled fixture contract".into());
        }
        Ok(Qualified(Proposal {
            binding_id: SLOT.into(),
            candidate_sha256: proof.candidate_sha256,
            contract_sha256: fingerprint(&contract)?,
            runtime_compatibility: native.current.clone(),
            contract,
            qualification_run: ids.run.clone(),
            matching: Trial {
                id: ids.matching.clone(),
                outcome: Outcome::Verified,
                readback_us: proof.matching.readback_us(),
            },
            mismatching: Trial {
                id: ids.mismatching.clone(),
                outcome: Outcome::MismatchRejected,
                readback_us: proof.mismatching.readback_us(),
            },
            qualification_us: proof.elapsed_us,
        }))
    }
}

impl Qualified {
    fn propose(self, prior: Option<String>) -> Result<Pending> {
        let seal = fingerprint(&self.0)?;
        Ok(Pending {
            proposal: self.0,
            seal,
            opened: Instant::now(),
            prior,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    state: State,
    proposal_fingerprint: String,
    proposal: Proposal,
    decision: Decision,
    revocation: Option<String>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Decision {
    Approved,
    Rejected,
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn current_binding() -> Result<(&'static Skill, &'static saved_text::Binding)> {
    let skill = super::SKILLS
        .iter()
        .find(|skill| skill.id == saved_text::ID)
        .ok_or("Missing admitted fixture operation")?;
    let binding = saved_text::bind(skill.id, skill.version, saved_text::Adapter::Winforms, true)?;
    Ok((skill, binding))
}

impl Entry {
    fn valid_fields(&self) -> Result<bool> {
        let p = &self.proposal;
        let state_valid = match self.state {
            State::Admitted => self.decision == Decision::Approved && self.revocation.is_none(),
            State::Rejected => self.decision == Decision::Rejected && self.revocation.is_none(),
            State::Revoked => {
                self.decision == Decision::Approved
                    && self.revocation.as_deref().is_some_and(|run| hex(run, 56))
            }
            _ => false,
        };
        Ok(state_valid
            && hex(&p.candidate_sha256, 64)
            && hex(&p.runtime_compatibility, 64)
            && hex(&p.qualification_run, 56)
            && hex(&p.matching.id, 56)
            && hex(&p.mismatching.id, 56)
            && p.matching.id != p.mismatching.id
            && p.qualification_run != p.matching.id
            && p.qualification_run != p.mismatching.id
            && p.matching.outcome == Outcome::Verified
            && p.mismatching.outcome == Outcome::MismatchRejected
            && p.contract_sha256 == fingerprint(&p.contract)?
            && self.proposal_fingerprint == fingerprint(p)?)
    }

    fn current(&self) -> Result<bool> {
        if self.proposal.binding_id != SLOT {
            return sdk::Resolved::from_contract(&self.proposal.contract)?
                .compatible_with(&self.proposal.runtime_compatibility);
        }
        runtime_matches(
            &self.proposal.runtime_compatibility,
            &self.proposal.contract,
        )
    }
}

// Scoped to one registry read; callers must reload inside their write
// transaction before making a decision. A report never becomes authority.
struct SdkRow {
    raw: String,
    entry: Entry,
    resolved: sdk::Resolved,
}

impl SdkRow {
    fn current(&self) -> Result<bool> {
        self.resolved
            .compatible_with(&self.entry.proposal.runtime_compatibility)
    }
}

#[derive(Default)]
struct SdkRows {
    present: bool,
    rows: BTreeMap<String, SdkRow>,
}

enum RegistryRows {
    Native(Option<(String, Entry)>),
    Sdk(SdkRows),
}

impl RegistryRows {
    fn read(conn: &Connection, key: &str) -> Result<Self> {
        if key == SLOT {
            Ok(Self::Native(Store::existing(conn)?))
        } else {
            Ok(Self::Sdk(Store::sdk_rows(conn)?))
        }
    }

    fn current(&self, key: &str) -> Option<(&str, &Entry)> {
        match self {
            Self::Native(current) => current.as_ref().map(|(raw, entry)| (raw.as_str(), entry)),
            Self::Sdk(entries) => entries
                .rows
                .get(key)
                .map(|row| (row.raw.as_str(), &row.entry)),
        }
    }

    fn save(self, conn: &Connection, entry: &Entry) -> Result<()> {
        let payload = serde_json::to_string(entry)?;
        if payload.len() > MAX_RECORD || !entry.valid_fields()? {
            return Err("Invalid admission record".into());
        }
        match self {
            Self::Sdk(entries) if entry.proposal.binding_id != SLOT => {
                let resolved = sdk::Resolved::from_contract(&entry.proposal.contract)?;
                if !resolved.check_record(&entry.proposal.binding_id)? {
                    return Err("Invalid SDK binding key or resolved contract".into());
                }
                let mut replaces = false;
                for (key, old) in &entries.rows {
                    let same_key = key == &entry.proposal.binding_id;
                    if same_key != (old.resolved.owner() == resolved.owner()) {
                        return Err(
                            "SDK skill or package identity already belongs to another binding"
                                .into(),
                        );
                    }
                    replaces |= same_key;
                }
                if !replaces && entries.rows.len() >= sdk::MAX_ADMISSIONS {
                    return Err("SDK registry capacity reached".into());
                }
                if !entries.present {
                    conn.execute_batch(sdk::DDL)?;
                }
                conn.execute(
                    "INSERT INTO sdk_admission_v1(binding_id,record) VALUES(?1,?2)
                     ON CONFLICT(binding_id) DO UPDATE SET record=excluded.record",
                    params![entry.proposal.binding_id, payload],
                )?;
            }
            Self::Native(_) if entry.proposal.binding_id == SLOT => {
                conn.execute(
                    "INSERT INTO admission(slot,record) VALUES(1,?1)
                     ON CONFLICT(slot) DO UPDATE SET record=excluded.record",
                    params![payload],
                )?;
            }
            _ => return Err("Admission record targets a different registry".into()),
        }
        Ok(())
    }
}

// One fresh lookup inside a write transaction. The consumed snapshot cannot
// be reused for another write or carried across an operator's decision.
struct AdmissionWrite<'a, 'conn> {
    txn: &'a Transaction<'conn>,
    key: String,
    rows: RegistryRows,
}

impl<'a, 'conn> AdmissionWrite<'a, 'conn> {
    fn read(txn: &'a Transaction<'conn>, key: &str) -> Result<Self> {
        Ok(Self {
            txn,
            key: key.into(),
            rows: RegistryRows::read(txn, key)?,
        })
    }

    fn current(&self) -> Option<(&str, &Entry)> {
        self.rows.current(&self.key)
    }

    fn replace(self, entry: &Entry) -> Result<()> {
        if self.key != entry.proposal.binding_id {
            return Err("Admission changed binding identity".into());
        }
        self.rows.save(self.txn, entry)
    }
}

// One SQLite write lock covers fixture and SDK admissions and their experience writes.
struct Store {
    conn: Connection,
    _directory: local_files::Directory,
}

impl Store {
    fn open(path: &Path, write: bool) -> Result<Option<Self>> {
        let (directory, path) = local_files::target(path)?;
        directory.require_ntfs()?;
        match local_files::open(&path, true, 7) {
            Ok(file) => {
                saved_text::file_identity(&file)?;
                if file.metadata()?.len() > MAX_DB_BYTES {
                    return Err("Admission registry exceeds its size limit".into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound && !write => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        // Both read and review can see an uncommitted journal only through
        // SQLite's own rollback protocol. Keep its configuration bounded.
        let flags = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let mut conn = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
        conn.busy_timeout(Duration::from_millis(700))?;
        conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
        if write {
            conn.execute_batch("PRAGMA synchronous=FULL;")?;
            let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let app: i64 = transaction.pragma_query_value(None, "application_id", |r| r.get(0))?;
            let version: i64 =
                transaction.pragma_query_value(None, "user_version", |r| r.get(0))?;
            let objects: i64 =
                transaction.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
            if app == 0 && version == 0 && objects == 0 {
                transaction.execute_batch(CREATE_TABLE)?;
                transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
                transaction.pragma_update(None, "user_version", STORE_VERSION)?;
            } else {
                Self::check_schema(&transaction)?;
            }
            transaction.commit()?;
            let page_size: i64 = conn.pragma_query_value(None, "page_size", |r| r.get(0))?;
            conn.pragma_update(None, "max_page_count", MAX_DB_BYTES as i64 / page_size)?;
        }
        let store = Self {
            conn,
            _directory: directory,
        };
        Self::check_schema(&store.conn)?;
        Ok(Some(store))
    }

    fn check_schema(conn: &Connection) -> Result<()> {
        let app: i64 = conn.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let objects: i64 =
            conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
        let sql: String = conn.query_row(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name='admission'",
            [],
            |r| r.get(0),
        )?;
        let valid_objects = match objects {
            1 => true,
            2 => Self::sdk_table(conn)?,
            _ => false,
        };
        if app != APPLICATION_ID
            || version != STORE_VERSION
            || !valid_objects
            || sql != CREATE_TABLE
        {
            return Err("Incompatible admission registry".into());
        }
        Ok(())
    }

    fn sdk_table(conn: &Connection) -> Result<bool> {
        let mut query = conn.prepare(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name='sdk_admission_v1'",
        )?;
        let mut rows = query.query([])?;
        let Some(row) = rows.next()? else {
            return Ok(false);
        };
        if row.get::<_, String>(0)? != sdk::DDL {
            return Err("Incompatible SDK admission schema".into());
        }
        Ok(true)
    }

    fn sdk_entries(conn: &Connection) -> Result<BTreeMap<String, SdkRow>> {
        Ok(Self::sdk_rows(conn)?.rows)
    }

    fn sdk_rows(conn: &Connection) -> Result<SdkRows> {
        if conn.is_autocommit() {
            // Schema and rows must come from the same SQLite read snapshot.
            let txn = conn.unchecked_transaction()?;
            let result = Self::read_sdk_rows(&txn)?;
            txn.commit()?;
            Ok(result)
        } else {
            Self::read_sdk_rows(conn)
        }
    }

    fn read_sdk_rows(conn: &Connection) -> Result<SdkRows> {
        if !Self::sdk_table(conn)? {
            return Ok(SdkRows::default());
        }
        let mut statement = conn.prepare(
            "SELECT binding_id, CASE WHEN length(CAST(record AS BLOB)) BETWEEN 1 AND 8192
             THEN record END FROM sdk_admission_v1 ORDER BY binding_id LIMIT 17",
        )?;
        let entries = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut bindings = BTreeMap::new();
        let mut owners = std::collections::BTreeSet::new();
        for row in entries {
            let (key, raw) = row?;
            let entry: Entry = serde_json::from_str(&raw)?;
            let resolved = sdk::Resolved::from_contract(&entry.proposal.contract)?;
            if entry.proposal.binding_id != key
                || !resolved.check_record(&key)?
                || !entry.valid_fields()?
                || !owners.insert(resolved.owner().to_owned())
                || bindings.len() >= sdk::MAX_ADMISSIONS
            {
                return Err("Incompatible SDK registry record".into());
            }
            bindings.insert(
                key,
                SdkRow {
                    raw,
                    entry,
                    resolved,
                },
            );
        }
        Ok(SdkRows {
            present: true,
            rows: bindings,
        })
    }

    fn existing_for(conn: &Connection, key: &str) -> Result<Option<(String, Entry)>> {
        if key == SLOT {
            return Self::existing(conn);
        }
        Ok(Self::sdk_entries(conn)?
            .remove(key)
            .map(|row| (row.raw, row.entry)))
    }

    fn existing(conn: &Connection) -> Result<Option<(String, Entry)>> {
        let mut statement = conn.prepare(
            "SELECT slot, length(CAST(record AS BLOB)), CASE WHEN length(CAST(record AS BLOB))<=8192
             THEN record END FROM admission ORDER BY slot LIMIT 2"
        )?;
        let mut rows = statement.query([])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let slot: i64 = row.get(0)?;
        let size: i64 = row.get(1)?;
        if slot != 1 || !(1..=MAX_RECORD as i64).contains(&size) {
            return Err("Incompatible admission registry record".into());
        }
        let raw: String = row.get(2)?;
        let entry: Entry = serde_json::from_str(&raw)?;
        if rows.next()?.is_some() || entry.proposal.binding_id != SLOT || !entry.valid_fields()? {
            return Err("Incompatible admission registry record".into());
        }
        Ok(Some((raw, entry)))
    }

    #[cfg(test)]
    fn save(conn: &Connection, entry: &Entry) -> Result<()> {
        // Test fixture setup may bypass operator decisions, never record validation.
        RegistryRows::read(conn, &entry.proposal.binding_id)?.save(conn, entry)
    }

    fn decide(&mut self, pending: Pending, answer: &str) -> Result<(State, u128)> {
        let start = Instant::now();
        let decision = if answer == format!("approve {}", pending.seal) {
            Decision::Approved
        } else if answer == format!("reject {}", pending.seal) {
            Decision::Rejected
        } else {
            return Err("No decision for the exact proposal".into());
        };
        if pending.opened.elapsed() >= REVIEW_PERIOD
            || fingerprint(&pending.proposal)? != pending.seal
        {
            return Err("Proposal changed or expired during review".into());
        }
        let txn = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let write = AdmissionWrite::read(&txn, &pending.proposal.binding_id)?;
        let current = write.current();
        if current.map(|(raw, _)| raw) != pending.prior.as_deref()
            || current
                .as_ref()
                .is_some_and(|(_, entry)| entry.state == State::Admitted)
        {
            return Err("Admission changed or is already active".into());
        }
        let state = if decision == Decision::Approved {
            State::Admitted
        } else {
            State::Rejected
        };
        let entry = Entry {
            state,
            proposal_fingerprint: pending.seal,
            proposal: pending.proposal,
            decision,
            revocation: None,
        };
        if !entry.current()? {
            return Err("Proposal became incompatible".into());
        }
        write.replace(&entry)?;
        if pending.opened.elapsed() >= REVIEW_PERIOD {
            return Err("Proposal expired before commit".into());
        }
        task_integrity::check_cancel()?;
        txn.commit()?;
        Ok((state, start.elapsed().as_micros()))
    }
}

fn store_path() -> Result<PathBuf> {
    Ok(std::env::current_dir()?.join(STORE))
}

fn write_store(path: &Path) -> Result<Store> {
    let parent = path.parent().ok_or("Missing registry directory")?;
    let _root = local_files::Directory::local(parent.parent().ok_or("Missing runtime directory")?)?;
    match fs::create_dir(parent) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Store::open(path, true)?.ok_or_else(|| "Admission registry unavailable".into())
}

fn status(path: &Path) -> Result<Value> {
    if !path
        .parent()
        .ok_or("Missing registry directory")?
        .try_exists()?
    {
        return Ok(json!({"binding_id":SLOT,"state":State::Vacant}));
    }
    let entry = match Store::open(path, false)? {
        Some(store) => Store::existing(&store.conn)?,
        None => None,
    };
    let Some((_, entry)) = entry else {
        return Ok(json!({"binding_id":SLOT,"state":State::Vacant}));
    };
    let (skill, binding) = current_binding()?;
    let native_contract = contract(skill, binding);
    let state = if entry.state == State::Revoked {
        State::Revoked
    } else if entry.proposal.contract != native_contract {
        State::Incompatible
    } else if !runtime_matches(&entry.proposal.runtime_compatibility, &native_contract)? {
        State::Stale
    } else {
        entry.state
    };
    Ok(json!({"binding_id":SLOT,"state":state,"record":entry}))
}

pub(crate) fn catalog() -> Value {
    store_path()
        .and_then(|path| status(&path))
        .unwrap_or_else(|_| json!({"binding_id":SLOT,"state":State::Unavailable}))
}

pub(crate) fn inspect() -> Result<()> {
    println!("{}", status(&store_path()?)?);
    Ok(())
}

// No admission, revocation or reuse entrypoint is reachable via redirected
// input, MCP or the queue. A console user must enter the reviewed fingerprint.
fn require_console() -> Result<()> {
    if !io::stdin().is_terminal()
        || !io::stdout().is_terminal()
        || std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some()
    {
        return Err("Run this command in an interactive operator console".into());
    }
    task_integrity::check_cancel()
}

fn decision_line() -> Result<String> {
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().take(128).read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err("Operator decision was missing or too long".into());
    }
    Ok(line.trim_end_matches(['\r', '\n']).into())
}

fn previous(path: &Path, key: &str) -> Result<Option<String>> {
    task_integrity::check_cancel()?;
    let prior = if path.try_exists()? {
        // A restarted operator review gives SQLite a writable connection
        // to recover a transaction interrupted by application termination.
        Store::existing_for(&write_store(path)?.conn, key)?
    } else {
        None
    };
    if prior
        .as_ref()
        .is_some_and(|(_, entry)| entry.state == State::Admitted)
    {
        return Err("An admission already exists. Inspect or revoke it first".into());
    }
    Ok(prior.map(|(raw, _)| raw))
}

fn qualify(state: &impl Fn(State)) -> Result<Qualified> {
    let _fixture = trusted_fixture()?;
    let found = Discovered(discovery::discover(DESCRIPTOR)?);
    state(State::Discovered);
    let validated = found.validate()?;
    state(State::Validated);
    let qualified = validated.qualify()?;
    state(State::Qualified);
    Ok(qualified)
}

fn stage(path: &Path, state: impl Fn(State)) -> Result<Pending> {
    let prior = previous(path, SLOT)?;
    qualify(&state)?.propose(prior)
}

pub(crate) fn review() -> Result<()> {
    require_console()?;
    let path = store_path()?;
    let pending = stage(&path, |state| println!("{}", json!({"state":state})))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "state": State::PendingOperatorDecision,
            "proposal_fingerprint": pending.seal,
            "proposal": pending.proposal
        }))?
    );
    println!(
        "To admit this fixture binding, enter approve {} within 180 seconds.",
        pending.seal
    );
    println!("To decline, enter reject {}.", pending.seal);
    let answer = decision_line()?;
    let _fixture = trusted_fixture()?;
    let mut store = write_store(&path)?;
    let (state, persistence_us) = store.decide(pending, &answer)?;
    println!("{}", json!({"state":state,"persistence_us":persistence_us}));
    Ok(())
}

fn active(store: &Store) -> Result<(String, Entry)> {
    active_for(store, SLOT)
}

fn active_for(store: &Store, key: &str) -> Result<(String, Entry)> {
    Store::existing_for(&store.conn, key)?
        .filter(|(_, entry)| entry.state == State::Admitted)
        .ok_or_else(|| "No admitted fixture binding".into())
}

pub(crate) fn revoke() -> Result<()> {
    require_console()?;
    let mut store = write_store(&store_path()?)?;
    let (prior, entry) = active(&store)?;
    let expected = format!("revoke {}", entry.proposal_fingerprint);
    println!("Enter {expected} to revoke the current fixture binding.");
    let answer = decision_line()?;
    revoke_binding(&mut store, &prior, &answer)?;
    println!("{}", json!({"state":State::Revoked}));
    Ok(())
}

fn revoke_binding(store: &mut Store, prior: &str, answer: &str) -> Result<()> {
    revoke_for(store, SLOT, prior, answer)
}

fn revoke_for(store: &mut Store, key: &str, prior: &str, answer: &str) -> Result<()> {
    let txn = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let write = AdmissionWrite::read(&txn, key)?;
    let (current, entry) = write.current().ok_or("No admitted binding")?;
    if current != prior
        || entry.state != State::Admitted
        || answer != format!("revoke {}", entry.proposal_fingerprint)
    {
        return Err("Revocation did not match the active binding".into());
    }
    let mut entry = entry.clone();
    entry.state = State::Revoked;
    entry.revocation = Some(task_integrity::run_id());
    write.replace(&entry)?;
    task_integrity::check_cancel()?;
    txn.commit()?;
    Ok(())
}

pub(crate) fn reuse() -> Result<()> {
    require_console()?;
    let mut store = write_store(&store_path()?)?;
    let (prior, entry) = active(&store)?;
    if !entry.current()? {
        return Err("Admitted binding is incompatible".into());
    }
    let run = task_integrity::run_id();
    let expected = reuse_confirmation(&entry, &run);
    println!("This performs one owned fixture save and verified readback.");
    println!("Enter {expected} to authorize this run.");
    let answer = decision_line()?;
    println!("{}", run_reuse(&mut store, &prior, &run, &answer)?);
    Ok(())
}

fn reuse_confirmation(entry: &Entry, run: &str) -> String {
    format!("run {} {}", entry.proposal_fingerprint, run)
}

fn run_reuse(store: &mut Store, prior: &str, run: &str, answer: &str) -> Result<Value> {
    run_binding(store, SLOT, prior, run, answer, None)
}

fn run_binding(
    store: &mut Store,
    key: &str,
    prior: &str,
    run: &str,
    answer: &str,
    resolved: Option<&sdk::Resolved>,
) -> Result<Value> {
    let _fixture = trusted_fixture()?;
    let txn = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (current, entry) = Store::existing_for(&txn, key)?.ok_or("No admitted binding")?;
    let contract_matches = match resolved {
        Some(package) => key != SLOT && package.digest()? == entry.proposal.contract_sha256,
        None => key == SLOT,
    };
    if !contract_matches
        || current != prior
        || entry.state != State::Admitted
        || !entry.current()?
        || answer != reuse_confirmation(&entry, run)
    {
        return Err("Reuse did not match the active binding and fresh run".into());
    }
    task_integrity::check_cancel()?;
    let (skill, binding) = current_binding()?;
    let identity =
        experience::Identity::current(key, skill, binding, entry.proposal.contract_sha256)?;
    let started = Instant::now();
    let mut experience = experience::Store::start(run, &identity, &entry.proposal_fingerprint)?;
    let start_us = started.elapsed().as_micros();
    let mut negative_control = None;
    let result =
        sdk::select_effect(resolved, binding, run, &mut negative_control).and_then(|evidence| {
            if !evidence.matches_qualification(run, true) {
                return Err(task_integrity::Fault::EffectUnknown.into());
            }
            if task_integrity::cancelled() {
                return Err(task_integrity::Fault::CancelledUnknown.into());
            }
            Ok(evidence)
        });
    let finished = Instant::now();
    let recorded = experience.finish(run, &result).is_ok();
    let write_us = start_us + finished.elapsed().as_micros();
    if !recorded {
        eprintln!("Skill experience could not be finalized; the next recovery will report an unknown effect.");
    }
    let evidence = result?;
    txn.commit()?;
    let mut receipt = json!({"binding_id":key,"state":State::Admitted,"run_id":run,"effect":evidence,
        "experience_recorded":recorded,"experience_write_us":write_us});
    if let Some(control) = negative_control {
        receipt["negative_control"] = serde_json::to_value(control)?;
    }
    Ok(receipt)
}

fn read_experience(detailed: bool) -> Result<Value> {
    let (skill, binding) = current_binding()?;
    let key = fingerprint(&contract(skill, binding))?;
    experience::inspect(
        &experience::Identity::current(SLOT, skill, binding, key)?,
        detailed,
    )
}

pub(crate) fn experience_catalog() -> Value {
    read_experience(false).unwrap_or_else(|_| json!({"status":"unavailable"}))
}

pub(crate) fn inspect_experience() -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&read_experience(true)?)?);
    Ok(())
}

pub(crate) fn recover_experience() -> Result<()> {
    require_console()?;
    let path = store_path()?;
    if !path.try_exists()? {
        return Err("No admission store to recover from".into());
    }
    let mut store = write_store(&path)?;
    let guard = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let interrupted = experience::Store::recover()?;
    guard.commit()?;
    println!("{}", json!({"interrupted_recovered":interrupted}));
    Ok(())
}

#[cfg(test)]
mod tests;
