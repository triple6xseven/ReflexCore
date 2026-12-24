//! Bounded synthetic numeric export/recipient decoding. This is deliberately
//! not a SkillRegistry entry, runnable recipe, or admission certificate.
use super::model::{Model, PARAMETER_COUNT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const FORMAT: &str = "reflexcore.synthetic-score-transfer.v1";
const FEATURES: &str = "remaining/recent_progress/stall/freshness/effort/resource/readiness/uncertainty:unit-f32-v1";
const OUTCOMES: &str = "verified-progress/time/resource/stopped:unit-f32-v1";
#[derive(Clone, Copy)]
pub(super) enum Origin { ResourceBoard, ResourceWorkshop }
impl Origin {
    fn name(self) -> &'static str {
        match self {
            Self::ResourceBoard => "owned-synthetic-resource-board",
            Self::ResourceWorkshop => "owned-synthetic-resource-workshop",
        }
    }
}
const MAX_BYTES: usize = 8192;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    schema: String,
    feature_contract: String,
    outcome_contract: String,
    origin: String,
    training_receipts_sha256: String,
    weights_le: Vec<u8>,
    weights_sha256: String,
    envelope_sha256: String,
}

#[derive(Debug, Serialize)]
pub(super) struct Identity {
    pub schema: &'static str,
    pub byte_size: usize,
    pub training_receipts_sha256: String,
    pub weights_sha256: String,
    pub envelope_sha256: String,
}

fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn canonical_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn digest(envelope: &Envelope) -> String {
    let mut hash = Sha256::new();
    for field in [&envelope.schema, &envelope.feature_contract, &envelope.outcome_contract,
        &envelope.origin, &envelope.training_receipts_sha256, &envelope.weights_sha256] {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field.as_bytes());
    }
    hash.update((envelope.weights_le.len() as u64).to_le_bytes());
    hash.update(&envelope.weights_le);
    format!("{:x}", hash.finalize())
}

pub(super) fn export(model: &Model, receipt_hash: &str) -> Result<Vec<u8>, String> {
    export_for(model, receipt_hash, Origin::ResourceBoard)
}
pub(super) fn export_for(model: &Model, receipt_hash: &str, origin: Origin) -> Result<Vec<u8>, String> {
    if !canonical_digest(receipt_hash) { return Err("Malformed source receipt digest".into()); }
    let weights = model.weight_bytes();
    Model::from_weight_bytes(&weights)?;
    let mut envelope = Envelope {
        schema: FORMAT.into(), feature_contract: FEATURES.into(), outcome_contract: OUTCOMES.into(),
        origin: origin.name().into(), training_receipts_sha256: receipt_hash.into(),
        weights_sha256: sha(&weights), weights_le: weights, envelope_sha256: String::new(),
    };
    envelope.envelope_sha256 = digest(&envelope);
    let bytes = serde_json::to_vec(&envelope).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES { return Err("Synthetic artifact exceeds budget".into()); }
    Ok(bytes)
}

pub(super) fn import(bytes: &[u8], expected_receipt: &str) -> Result<(Model, Identity), String> {
    import_for(bytes, expected_receipt, Origin::ResourceBoard)
}
pub(super) fn import_for(bytes: &[u8], expected_receipt: &str, origin: Origin) -> Result<(Model, Identity), String> {
    if bytes.len() > MAX_BYTES || !canonical_digest(expected_receipt) {
        return Err("Invalid synthetic artifact size or expected receipt".into());
    }
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| "Invalid numeric envelope")?;
    if envelope.schema != FORMAT || envelope.feature_contract != FEATURES ||
        envelope.outcome_contract != OUTCOMES || envelope.origin != origin.name() ||
        envelope.training_receipts_sha256 != expected_receipt ||
        envelope.weights_le.len() != PARAMETER_COUNT * 4 ||
        envelope.weights_sha256 != sha(&envelope.weights_le) || envelope.envelope_sha256 != digest(&envelope) {
        return Err("Synthetic envelope contract or integrity mismatch".into());
    }
    let model = Model::from_weight_bytes(&envelope.weights_le)?;
    Ok((model, Identity {
        schema: FORMAT, byte_size: bytes.len(),
        training_receipts_sha256: envelope.training_receipts_sha256,
        weights_sha256: envelope.weights_sha256, envelope_sha256: envelope.envelope_sha256,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_numeric_roundtrip_rejects_foreign_receipt() {
        let model = Model::seeded(11);
        let receipt = "a".repeat(64);
        let bytes = export(&model, &receipt).unwrap();
        let (imported, identity) = import(&bytes, &receipt).unwrap();
        assert_eq!(model.weight_bytes(), imported.weight_bytes());
        for v in [0.0, 0.3, 1.0] { assert_eq!(model.predict([v; 8]), imported.predict([v; 8])); }
        assert_eq!(identity.weights_sha256, sha(&model.weight_bytes()));
        assert!(import(&bytes, &"b".repeat(64)).is_err());
        assert!(import_for(&bytes, &receipt, Origin::ResourceWorkshop).is_err());
        let workshop = export_for(&model, &receipt, Origin::ResourceWorkshop).unwrap();
        assert!(import(&workshop, &receipt).is_err());
        assert_eq!(import_for(&workshop, &receipt, Origin::ResourceWorkshop).unwrap().0.weight_bytes(), model.weight_bytes());
    }
    #[test]
    fn unknown_fields_tampering_and_bad_numeric_values_are_refused() {
        let model = Model::seeded(19);
        let receipt = "1".repeat(64);
        let bytes = export(&model, &receipt).unwrap();
        let mut extra: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        extra["permission"] = serde_json::json!(true);
        assert!(import(&serde_json::to_vec(&extra).unwrap(), &receipt).is_err());
        let mut changed: Envelope = serde_json::from_slice(&bytes).unwrap();
        changed.weights_le[0] ^= 1;
        assert!(import(&serde_json::to_vec(&changed).unwrap(), &receipt).is_err());
        changed.weights_le[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        changed.weights_sha256 = sha(&changed.weights_le);
        changed.envelope_sha256 = digest(&changed);
        assert!(import(&serde_json::to_vec(&changed).unwrap(), &receipt).is_err());
        assert!(import(&vec![0; MAX_BYTES + 1], &receipt).is_err());
        assert!(Model::from_weight_bytes(&vec![0; PARAMETER_COUNT * 4 - 1]).is_err());
    }
}
