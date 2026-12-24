use super::{contract, current_binding, fingerprint, hex, saved_text, task_integrity, Entry, Result, State};
use crate::Capability;
#[path = "sdk/effect.rs"]
mod effect;
use effect::Profile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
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
    fn implementation() -> String {
        // The SDK dispatch selects the actual trial profile in this module.
        // Bind it as well as the effect implementation: an unchanged manifest
        // must not reuse approval after the dispatch implementation changes.
        let mut hash = Sha256::new();
        for input in [
            include_bytes!("sdk.rs").as_slice(),
            include_bytes!("sdk/effect.rs").as_slice(),
        ] {
            let normalized = super::normalize_lines(input);
            hash.update((normalized.len() as u64).to_le_bytes());
            hash.update(normalized);
        }
        format!("{:x}", hash.finalize())
    }

    pub(super) fn digest(&self) -> Result<String> {
        fingerprint(&serde_json::to_value(self)?)
    }

    fn key(&self) -> String {
        format!("sdk.{}", self.package.skill.id)
    }

    fn check_record(&self, key: &str) -> Result<bool> {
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
        Ok(serde_json::from_value(value.clone())?)
    }

    pub(super) fn valid_key(value: &Value, key: &str) -> Result<bool> {
        Self::from_contract(value)?.check_record(key)
    }

    pub(super) fn is_current(value: &Value) -> Result<bool> {
        let package = Self::from_contract(value)?;
        Ok(package.effect_implementation == Self::implementation()
            && package
                .package
                .check_contract()
                .is_ok_and(|native| package.native_contract == native))
    }

    pub(super) fn owner(&self) -> &str {
        &self.package.id
    }
}

fn resolve(
    id: &str,
    packages: &BTreeMap<String, (Package, Value)>,
    visiting: &mut BTreeSet<String>,
    resolved: &mut BTreeMap<String, Resolved>,
) -> Result<String> {
    if let Some(existing) = resolved.get(id) {
        return existing.digest();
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
        effect_implementation: Resolved::implementation(),
    };
    let hash = result.digest()?;
    resolved.insert(id.into(), result);
    Ok(hash)
}

fn parse(bytes: &[u8]) -> Result<BTreeMap<String, Resolved>> {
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


pub(super) fn runtime_key() -> Result<String> {
    fingerprint(&(super::compatible_runtime(), ABI, Resolved::implementation()))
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


fn state(entry: &Entry, expected: &Resolved) -> Result<State> {
    if entry.state == State::Revoked {
        return Ok(State::Revoked);
    }
    if expected.digest()? != entry.proposal.contract_sha256 {
        return Ok(State::Incompatible);
    }
    Ok(runtime_state(entry.state, entry.current()?))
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


#[cfg(test)] #[path="sdk/tests.rs"] mod tests;
