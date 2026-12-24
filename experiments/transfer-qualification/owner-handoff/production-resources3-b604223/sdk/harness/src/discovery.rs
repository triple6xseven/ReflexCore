use super::{saved_text,Skill};
use serde::Serialize;
pub(super) const FIXTURE: &str = "reflexcore.document-preview-fixture.v1";

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum InputPort {
    OwnedSavedFile,
    ExpectedText,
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

