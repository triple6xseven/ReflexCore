//! Bounded declarative packages for the existing owned saved-text fixture.
use super::{
    compiled, contract, current_binding, decision_line, experience, fingerprint, hex, json,
    require_console, saved_text, store_path, task_integrity, trusted_fixture, write_store,
    Compiled, Entry, Result, State, Store,
};
use crate::{local_files, skill_registry::Capability};
#[path = "sdk/effect.rs"]
mod effect;
use effect::Profile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
    time::Instant,
};

pub(super) const DDL: &str = "CREATE TABLE sdk_admission_v1 (binding_id TEXT PRIMARY KEY CHECK(length(binding_id) BETWEEN 5 AND 68), record TEXT NOT NULL CHECK(length(CAST(record AS BLOB)) BETWEEN 1 AND 8192)) WITHOUT ROWID";
pub(super) const MAX_ADMISSIONS: usize = 16;
const MAX_BYTES: usize = 32 * 1024;
const MAX_PACKAGES: usize = 8;
const MAX_DIRECT_DEPENDENCIES: usize = 4;
const SCHEMA: &str = "reflexcore.skill-package-bundle.v1";
const ABI: &str = "reflexcore.sdk.owned-saved-text.v1";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema: String,
    packages: Vec<Package>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    version: u32,
    runtime_contract: String,
    provenance: Provenance,
    dependencies: Vec<Reference>,
    skill: Skill,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Provenance {
    publisher: String,
    source_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    id: String,
    version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skill {
    id: String,
    version: u32,
    operation: Reference,
    binding: Binding,
    inputs: Vec<String>,
    outputs: Vec<String>,
    capabilities: Vec<Capability>,
    verifier: Reference,
    preconditions: Vec<String>,
    expected_effect: Profile,
    restrictions: Restrictions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    adapter: saved_text::Adapter,
    adapter_version: u32,
    contract_version: u32,
    backend: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Restrictions {
    owned_fixture_only: bool,
    nonactivating: bool,
    trials_per_run: u8,
    max_artifact_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resolved {
    package: Package,
    dependencies: Vec<PinnedDependency>,
    native_contract: Value,
    effect_implementation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinnedDependency {
    package: Reference,
    contract_sha256: String,
}

fn identity(id: &str) -> bool {
    id.len() <= 64
        && id.contains('.')
        && id.split('.').all(|label| {
            label.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && !label.ends_with('-')
        })
}

impl Package {
    fn check_identity(&self) -> Result<()> {
        if !identity(&self.id)
            || !identity(&self.skill.id)
            || self.skill.id.starts_with("sdk.")
            || !identity(&self.provenance.publisher)
            || !(hex(&self.provenance.source_revision, 40)
                || hex(&self.provenance.source_revision, 64))
            || self.version == 0
            || self.skill.version == 0
        {
            return Err("Invalid package, skill, or provenance identity".into());
        }
        if self.dependencies.len() > MAX_DIRECT_DEPENDENCIES
            || self
                .dependencies
                .iter()
                .any(|d| !identity(&d.id) || d.version == 0)
            || self
                .dependencies
                .windows(2)
                .any(|pair| pair[0].id >= pair[1].id)
        {
            return Err("Dependencies must have unique identities in sorted order".into());
        }
        Ok(())
    }

    fn check_contract(&self) -> Result<Value> {
        self.check_identity()?;
        let (skill, binding) = current_binding()?;
        let declared = &self.skill;
        if crate::skill_registry::SKILLS
            .iter()
            .any(|skill| skill.id == declared.id)
        {
            return Err("SDK skill identity collides with a built-in skill".into());
        }
        let native_binding = serde_json::to_value(binding)?;
        if self.runtime_contract != ABI {
            return Err("Unsupported SDK runtime compatibility contract".into());
        }
        if declared.operation.id != skill.id || declared.operation.version != skill.version {
            return Err("Unknown or incompatible trusted operation".into());
        }
        let reference = &declared.binding;
        if serde_json::to_value(reference.adapter)? != native_binding["adapter"]
            || reference.adapter_version != native_binding["adapter_version"]
            || reference.contract_version != native_binding["contract_version"]
            || reference.backend != binding.backend
        {
            return Err("Unknown or incompatible trusted adapter binding".into());
        }
        if declared.verifier.id != skill.verifier
            || declared.verifier.version != saved_text::VERIFIER_VERSION
        {
            return Err("Missing or incompatible trusted verifier".into());
        }
        if declared.capabilities != skill.requires {
            return Err("Package capabilities must match the trusted operation exactly".into());
        }
        if declared.inputs != ["owned_saved_file", "expected_text"]
            || declared.outputs != declared.expected_effect.outputs()
            || declared.preconditions != ["owned_nonactivating_fixture", "runtime_generated_inputs"]
        {
            return Err("Package ports or preconditions do not match its execution profile".into());
        }
        let limits = &declared.restrictions;
        if !limits.owned_fixture_only
            || !limits.nonactivating
            || limits.max_artifact_bytes != saved_text::LIMIT
            || limits.trials_per_run != declared.expected_effect.trials()
        {
            return Err("Unsupported package restrictions or resource budget".into());
        }
        Ok(contract(skill, binding))
    }
}

impl Resolved {
    fn implementation() -> &'static str {
        static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        ID.get_or_init(|| {
            format!(
                "{:x}",
                Sha256::digest(super::normalize_lines(include_bytes!("sdk/effect.rs")))
            )
        })
    }

    pub(super) fn digest(&self) -> Result<String> {
        fingerprint(&serde_json::to_value(self)?)
    }

    fn key(&self) -> String {
        format!("sdk.{}", self.package.skill.id)
    }

    pub(super) fn check_record(&self, key: &str) -> Result<bool> {
        self.package.check_identity()?;
        Ok(self.key() == key
            && hex(&self.effect_implementation, 64)
            && self.dependencies.len() == self.package.dependencies.len()
            && self
                .dependencies
                .iter()
                .zip(&self.package.dependencies)
                .all(|(pin, declared)| &pin.package == declared && hex(&pin.contract_sha256, 64)))
    }

    pub(super) fn from_contract(value: &Value) -> Result<Self> {
        Ok(Self::deserialize(value)?)
    }

    pub(super) fn compatible_with(&self, saved: &str) -> Result<bool> {
        Ok(runtime_matches(saved)?
            && self.effect_implementation == Self::implementation()
            && self
                .package
                .check_contract()
                .is_ok_and(|native| self.native_contract == native))
    }

    pub(super) fn owner(&self) -> &str {
        &self.package.id
    }
}

// A digest belongs to this immutable parsed bundle, not to the database or
// a subsequent invocation. Mutating commands still validate the live record.
#[derive(Debug, PartialEq)]
struct PinnedPackage {
    contract: Resolved,
    digest: String,
}

type Packages = BTreeMap<String, PinnedPackage>;

fn resolve(
    id: &str,
    packages: &BTreeMap<String, (Package, Value)>,
    visiting: &mut BTreeSet<String>,
    resolved: &mut Packages,
) -> Result<String> {
    if let Some(existing) = resolved.get(id) {
        return Ok(existing.digest.clone());
    }
    if !visiting.insert(id.into()) {
        return Err("SDK package dependency cycle".into());
    }
    let (package, native_contract) = packages.get(id).ok_or("Missing SDK package dependency")?;
    let mut dependencies = Vec::new();
    for reference in &package.dependencies {
        if packages.get(&reference.id).map(|(p, _)| p.version) != Some(reference.version) {
            return Err("Missing or incompatible SDK package dependency version".into());
        }
        dependencies.push(PinnedDependency {
            package: reference.clone(),
            contract_sha256: resolve(&reference.id, packages, visiting, resolved)?,
        });
    }
    visiting.remove(id);
    let result = Resolved {
        package: package.clone(),
        dependencies,
        native_contract: native_contract.clone(),
        effect_implementation: Resolved::implementation().into(),
    };
    let hash = result.digest()?;
    resolved.insert(
        id.into(),
        PinnedPackage {
            contract: result,
            digest: hash.clone(),
        },
    );
    Ok(hash)
}

fn parse(bytes: &[u8]) -> Result<Packages> {
    if bytes.len() > MAX_BYTES {
        return Err("SDK bundle exceeds the byte limit".into());
    }
    let bundle: Bundle = serde_json::from_slice(bytes).map_err(|error| {
        format!(
            "Invalid SDK manifest at line {}, column {}",
            error.line(),
            error.column()
        )
    })?;
    if bundle.schema != SCHEMA || !(1..=MAX_PACKAGES).contains(&bundle.packages.len()) {
        return Err("Unsupported SDK schema or package count".into());
    }
    let mut packages = BTreeMap::new();
    let mut skills = BTreeSet::new();
    for package in bundle.packages {
        let native = package.check_contract()?;
        if !skills.insert(package.skill.id.clone())
            || packages
                .insert(package.id.clone(), (package, native))
                .is_some()
        {
            return Err("Duplicate SDK package or skill identity".into());
        }
    }
    let mut resolved = BTreeMap::new();
    for id in packages.keys() {
        resolve(id, &packages, &mut BTreeSet::new(), &mut resolved)?;
    }
    Ok(resolved)
}

fn read(path: &str) -> Result<(File, Packages)> {
    let path = std::path::absolute(Path::new(path))?;
    let mut handle = local_files::open_for_readback(&path)?;
    saved_text::file_identity(&handle)?;
    let mut bytes = Vec::new();
    (&mut handle)
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok((handle, parse(&bytes)?))
}

fn runtime_key_for(native: &str) -> Result<String> {
    fingerprint(&(native, ABI, Resolved::implementation()))
}

fn runtime_key() -> Result<&'static str> {
    static KEY: Compiled<String> = Compiled::new();
    compiled(&KEY, || runtime_key_for(super::compatible_runtime()?)).map(String::as_str)
}

fn runtime_matches(saved: &str) -> Result<bool> {
    static LEGACY: Compiled<String> = Compiled::new();
    Ok(saved == runtime_key()?
        || saved
            == compiled(&LEGACY, || {
                runtime_key_for(super::legacy_runtime_fingerprint())
            })?)
}

pub(super) fn select_effect<'a>(
    contract: Option<&Resolved>,
    binding: &saved_text::Binding,
    run: &'a str,
    negative_control: &mut Option<saved_text::Evidence<'a>>,
) -> Result<saved_text::Evidence<'a>> {
    match contract {
        Some(contract) => effect::run(
            contract.package.skill.expected_effect,
            binding,
            run,
            negative_control,
        ),
        None => crate::flow::verify_admitted_fixture(binding, run),
    }
}

fn read_store() -> Result<Option<Store>> {
    let path = store_path()?;
    if !path.try_exists()? {
        return Ok(None);
    }
    Store::open(&path, false)
}

fn state(
    entry: &Entry,
    expected_hash: &str,
    current: impl FnOnce() -> Result<bool>,
) -> Result<State> {
    if entry.state == State::Revoked {
        return Ok(State::Revoked);
    }
    if expected_hash != entry.proposal.contract_sha256 {
        return Ok(State::Incompatible);
    }
    Ok(runtime_state(entry.state, current()?))
}

// Catalog rows show compatibility even for revoked records. For the status
// itself revocation takes precedence and an old approval never becomes current.
fn runtime_state(recorded: State, compatible: bool) -> State {
    if compatible || recorded == State::Revoked {
        recorded
    } else {
        State::Stale
    }
}

// A command-scoped read view of the admission registry, including siblings
// not in the supplied bundle. Never pass it to review, reuse or revoke.
struct AdmissionSnapshot(BTreeMap<String, super::SdkRow>);

impl AdmissionSnapshot {
    fn read(conn: Option<&rusqlite::Connection>) -> Result<Self> {
        Ok(Self(
            conn.map(Store::sdk_entries)
                .transpose()?
                .unwrap_or_default(),
        ))
    }

    fn lookup(&self, key: &str, digest: &str) -> Result<(State, Option<&Entry>)> {
        let row = self.0.get(key);
        let status = row
            .map(|row| state(&row.entry, digest, || row.current()))
            .transpose()?
            .unwrap_or(State::Validated);
        Ok((status, row.map(|row| &row.entry)))
    }
}

fn inspect_bundle(
    packages: &Packages,
    snapshot: &AdmissionSnapshot,
    read_history: impl FnOnce(&[experience::Identity], bool) -> Result<Vec<Value>>,
) -> Result<Vec<Value>> {
    let (skill, binding) = current_binding()?;
    let scope = experience::Identity::for_binding(skill, binding)?;
    let mut scopes = Vec::with_capacity(packages.len());
    let mut entries = Vec::with_capacity(packages.len());
    for PinnedPackage { contract, digest } in packages.values() {
        let key = contract.key();
        let (status, record) = snapshot.lookup(&key, digest)?;
        scopes.push(scope(&key, digest.clone()));
        entries.push(
            json!({"binding_id":key,"contract":contract,"contract_sha256":digest,
            "state":status,"record":record}),
        );
    }
    // Admission and experience are separate databases. Experience may be
    // unavailable, but it can neither hide nor grant an admission.
    match read_history(&scopes, true) {
        Ok(reports) if reports.len() == entries.len() => {
            for (entry, report) in entries.iter_mut().zip(reports) {
                entry["experience"] = report;
            }
        }
        _ => {
            for entry in &mut entries {
                entry["experience"] = json!({"status":"unavailable"});
            }
        }
    }
    Ok(entries)
}

pub(crate) fn catalog() -> Value {
    let load = || -> Result<Value> {
        let mut entries = Vec::new();
        if let Some(store) = read_store()? {
            for row in Store::sdk_entries(&store.conn)?.into_values() {
                let compatible = row.current()?;
                let entry = row.entry;
                let status = runtime_state(entry.state, compatible);
                let package = row.resolved.package;
                entries.push(json!({"binding_id":entry.proposal.binding_id,"package_id":package.id,
                    "package_version":package.version,"skill_id":package.skill.id,"skill_version":package.skill.version,
                    "effect":package.skill.expected_effect,"state":status,
                    "adapter":package.skill.binding.adapter,"adapter_version":package.skill.binding.adapter_version,
                    "verifier":package.skill.verifier.id,"verifier_version":package.skill.verifier.version,
                    "runtime_compatible":compatible,"manifest_required_for_execution":true,
                    "contract_sha256":entry.proposal.contract_sha256,"qualification_run":entry.proposal.qualification_run,
                    "matching":entry.proposal.matching,"mismatching":entry.proposal.mismatching}));
            }
        }
        Ok(json!({"status":"available","entries":entries}))
    };
    load().unwrap_or_else(|_| json!({"status":"unavailable","entries":[]}))
}

fn review(resolved: &Resolved) -> Result<Value> {
    let path = store_path()?;
    let key = resolved.key();
    let prior = super::previous(&path, &key)?;
    let proposal = super::qualify(&|state| println!("{}", json!({"state":state})))?
        .into_sdk(&key, resolved)?;
    let pending = proposal.propose(prior)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "state": State::PendingOperatorDecision, "proposal_fingerprint": pending.seal,
            "proposal": pending.proposal
        }))?
    );
    println!(
        "To admit this package, enter approve {} within 180 seconds.",
        pending.seal
    );
    println!("To decline, enter reject {}.", pending.seal);
    let answer = decision_line()?;
    let _fixture = trusted_fixture()?;
    let (state, persistence_us) = write_store(&path)?.decide(pending, &answer)?;
    Ok(json!({"binding_id":key,"state":state,"persistence_us":persistence_us}))
}

fn reuse(resolved: &Resolved) -> Result<Value> {
    let mut store = write_store(&store_path()?)?;
    let key = resolved.key();
    let (prior, entry) = super::active_for(&store, &key)?;
    if state(&entry, &resolved.digest()?, || entry.current())? != State::Admitted {
        return Err(
            "Package or dependency contract changed. Revoke and review the updated binding.".into(),
        );
    }
    let run = task_integrity::run_id();
    let expected = super::reuse_confirmation(&entry, &run);
    println!("This performs only the declared owned fixture profile.");
    println!("Enter {expected} to authorize this run.");
    let answer = decision_line()?;
    super::run_binding(&mut store, &key, &prior, &run, &answer, Some(resolved))
}

fn revoke(id: &str) -> Result<Value> {
    if !identity(id) {
        return Err("Invalid SDK skill identity".into());
    }
    let key = format!("sdk.{id}");
    let mut store = write_store(&store_path()?)?;
    let (prior, entry) = super::active_for(&store, &key)?;
    let expected = format!("revoke {}", entry.proposal_fingerprint);
    println!("Enter {expected} to revoke this package binding.");
    let answer = decision_line()?;
    super::revoke_for(&mut store, &key, &prior, &answer)?;
    Ok(json!({"binding_id":key,"state":State::Revoked}))
}

pub(crate) fn run(args: &[&str]) -> Result<()> {
    let result = match *args {
        ["validate", path] => {
            let started = Instant::now();
            let (_file, packages) = read(path)?;
            let validated = packages.values().map(|p| {
                json!({"package_id":p.contract.owner(),"binding_id":p.contract.key(),
                    "contract_sha256":p.digest})
            }).collect::<Vec<_>>();
            json!({"schema":SCHEMA,"state":State::Validated,"validation_us":started.elapsed().as_micros(),"packages":validated})
        }
        ["inspect", path] => {
            let (_file, packages) = read(path)?;
            let store = read_store()?;
            let snapshot = AdmissionSnapshot::read(store.as_ref().map(|s| &s.conn))?;
            let entries = inspect_bundle(&packages, &snapshot, experience::inspect_many)?;
            json!({"schema":SCHEMA,"packages":entries})
        }
        [action @ ("review" | "reuse"), path, package_id] => {
            require_console()?;
            // Keep the exact input file pinned against changes through the
            // operator decision and any effect or admission commit.
            let (_file, packages) = read(path)?;
            let resolved = &packages.get(package_id).ok_or("Package identity not in bundle")?.contract;
            if action == "review" { review(resolved)? } else { reuse(resolved)? }
        }
        ["revoke", id] => {
            require_console()?;
            revoke(id)?
        }
        _ => return Err("Usage: learning sdk <validate|inspect> <bundle> | learning sdk <review|reuse> <bundle> <package-id> | learning sdk revoke <skill-id>".into()),
    };
    println!("{result}");
    Ok(())
}

impl super::Qualified {
    fn into_sdk(mut self, key: &str, contract: &Resolved) -> Result<Self> {
        self.0.binding_id = key.into();
        self.0.contract = serde_json::to_value(contract)?;
        self.0.contract_sha256 = contract.digest()?;
        self.0.runtime_compatibility = runtime_key()?.to_owned();
        Ok(self)
    }
}

#[cfg(test)]
#[path = "sdk/tests.rs"]
mod tests;
