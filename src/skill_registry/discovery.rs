use super::{saved_text, Capability, Operation, Skill, SKILLS};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

const LIMIT: u64 = 4096;
pub(super) const FIXTURE: &str = "reflexcore.document-preview-fixture.v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    schema: String,
    applications: Vec<String>,
    operation: String,
    capabilities: Vec<Capability>,
    verifier: String,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum InputPort {
    OwnedSavedFile,
    ExpectedText,
}

fn validate(descriptor: &Descriptor) -> crate::Result<&'static Skill> {
    if descriptor.schema != "reflexcore.discovery.descriptor.v1" {
        return Err("Unsupported discovery descriptor schema".into());
    }
    if descriptor.applications.as_slice() != [FIXTURE] {
        return Err("Discovery requires one recognized fixture application".into());
    }
    let skill = SKILLS
        .iter()
        .find(|skill| {
            skill.operation == Operation::VerifySavedText && skill.id == descriptor.operation
        })
        .ok_or("Unsupported fixture operation")?;
    if descriptor.capabilities.len() != skill.requires.len()
        || !skill
            .requires
            .iter()
            .all(|cap| descriptor.capabilities.contains(cap))
    {
        return Err("Capability declaration does not match the registry contract".into());
    }
    if descriptor.verifier != skill.verifier {
        return Err("An independent registered verifier is required".into());
    }
    Ok(skill)
}

fn read_request() -> crate::Result<Vec<u8>> {
    crate::task_integrity::check_cancel()?;
    let mut bytes = Vec::new();
    io::stdin().lock().take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Discovery descriptor or candidate exceeds 4096 bytes".into());
    }
    // Windows PowerShell can prefix piped UTF-8 with a byte-order mark.
    if bytes.starts_with(b"\xef\xbb\xbf") { bytes.drain(..3); }
    Ok(bytes)
}

pub(crate) fn run() -> crate::Result<()> {
    println!("{}", discover(&read_request()?)?);
    Ok(())
}

pub(super) fn discover(request: &[u8]) -> crate::Result<serde_json::Value> {
    let descriptor = serde_json::from_slice(request)?;
    let skill = validate(&descriptor)?;
    let binding = saved_text::bind(skill.id, skill.version, saved_text::Adapter::Winforms, true)?;
    let observed = crate::flow::observe_discovery_fixture()?;
    crate::task_integrity::check_cancel()?;
    Ok(candidate(skill, binding, observed))
}

pub(super) fn candidate(skill: &Skill, binding: &saved_text::Binding, observed: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
            "schema": "reflexcore.discovery.candidate.v1",
            "status": "candidate",
            "application": FIXTURE,
            "binding": binding,
            "binding_evidence": "owned_window_value_readback_v1",
            "operation": {"id": skill.id, "version": skill.version},
            "inputs": [InputPort::OwnedSavedFile, InputPort::ExpectedText],
            "output": "reflexcore.skill.evidence.v1",
            "capabilities": skill.requires,
            "verifier": skill.verifier,
            "effect_verification": "pending",
            "model_calls": 0,
            "observation_metrics": observed,
    })
}

#[derive(Serialize)]
pub(super) struct Qualification<'a> {
    schema: &'static str,
    pub(super) candidate_sha256: String,
    run_id: &'a str,
    verifier: &'static str,
    matching_trial_id: &'a str,
    mismatching_trial_id: &'a str,
    pub(super) matching: saved_text::Evidence<'a>,
    pub(super) mismatching: saved_text::Evidence<'a>,
    pub(super) elapsed_us: u128,
    model_calls: u8,
    admission_authority: bool,
}

impl Qualification<'_> {
    pub(super) fn matches_run(&self, ids: &RunIds, verifier: &str) -> bool {
        self.run_id == ids.run && self.matching_trial_id == ids.matching
            && self.mismatching_trial_id == ids.mismatching
            && self.verifier == verifier && self.model_calls == 0 && !self.admission_authority
    }
}

pub(super) fn check_candidate(value: &serde_json::Value) -> crate::Result<(&'static Skill, &'static saved_text::Binding)> {
    let skill = SKILLS.iter().find(|s| s.id == saved_text::ID).ok_or("Missing saved-text operation")?;
    let binding = saved_text::bind(skill.id, skill.version, saved_text::Adapter::Winforms, true)?;
    let observed = &value["observation_metrics"];
    let metric = |key: &str| observed[key].is_null() || observed[key].is_u64();
    if !observed.as_object().is_some_and(|m| m.len()==2 && m.contains_key("uia_cpu_us")
        && m.contains_key("uia_and_parent_sampled_private_bytes"))
        || !metric("uia_cpu_us") || !metric("uia_and_parent_sampled_private_bytes")
        || *value != candidate(skill, binding, observed.clone())
    {
        return Err("Candidate does not match the supported discovery contract".into());
    }
    Ok((skill,binding))
}

pub(super) struct RunIds {
    pub run: String,
    pub matching: String,
    pub mismatching: String,
}

impl RunIds {
    pub(super) fn new() -> Self {
        use crate::task_integrity::run_id;
        Self { run: run_id(), matching: run_id(), mismatching: run_id() }
    }
}

pub(super) fn qualify_candidate<'a>(value: &serde_json::Value, ids: &'a RunIds) -> crate::Result<Qualification<'a>> {
    let (skill, binding) = check_candidate(value)?;
    let fingerprint = super::admission::fingerprint(value)?;
    let start = std::time::Instant::now();
    let (matching, mismatching) = crate::flow::qualify_discovery_fixture(
        binding, &ids.run, &ids.matching, &ids.mismatching,
    )?;
    crate::task_integrity::check_cancel()?;
    if !matching.matches_qualification(&ids.run, true) || !mismatching.matches_qualification(&ids.run, false) {
        return Err(crate::task_integrity::Fault::VerificationFailed.into());
    }
    Ok(Qualification {
        schema: "reflexcore.discovery.qualification.v1",
        candidate_sha256: fingerprint,
        run_id: &ids.run,
        verifier: skill.verifier,
        matching_trial_id: &ids.matching,
        mismatching_trial_id: &ids.mismatching,
        matching,
        mismatching,
        elapsed_us: start.elapsed().as_micros(),
        model_calls: 0,
        admission_authority: false,
    })
}

pub(crate) fn qualify() -> crate::Result<()> {
    let value = serde_json::from_slice(&read_request()?)?;
    let ids = RunIds::new();
    println!("{}", serde_json::to_string(&qualify_candidate(&value, &ids)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualification_rejects_incomplete_or_foreign_bindings_before_launch() {
        let skill = SKILLS.iter().find(|s| s.id == saved_text::ID).unwrap();
        let binding = saved_text::bind(skill.id, skill.version, saved_text::Adapter::Winforms, true).unwrap();
        let request = candidate(skill, binding, serde_json::json!({
            "uia_cpu_us": 0, "uia_and_parent_sampled_private_bytes": null
        }));
        assert!(check_candidate(&request).is_ok());
        for (path, replacement) in [
            ("/schema", serde_json::json!("old")),
            ("/operation/version", serde_json::json!(2)),
            ("/binding/adapter", serde_json::json!("notepad")),
            ("/capabilities", serde_json::json!([])),
            ("/verifier", serde_json::Value::Null),
            ("/observation_metrics", serde_json::json!({})),
            ("/effect_verification", serde_json::json!("verified")),
        ] {
            let mut foreign = request.clone();
            *foreign.pointer_mut(path).unwrap() = replacement;
            assert!(check_candidate(&foreign).is_err(), "{path}");
        }
        let mut foreign = request;
        foreign["evidence"] = serde_json::json!({"run_id":"foreign"});
        assert!(check_candidate(&foreign).is_err());
    }
}
