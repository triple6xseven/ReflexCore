//! Content-addressed candidate envelope. Backend-specific checks and any
//! future admission are separate: successful validation checks data identity
//! and bounds only. This module has no executor, loader, or persistence.
use super::contract::{canonical_digest, sha256, valid_hash, Contract, TransferResult};
use serde::{
    de::{Error, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use std::fmt;
use std::io::Read;

const SCHEMA: &str = "reflexcore.transfer.capsule.v1";
const MAX_ARTIFACT_BYTES: usize = 64 * 1024;
// A compact JSON Vec<u8> needs at most four bytes of text per byte of payload.
// Leave space for the contract and manifest as well as reasonable whitespace.
const MAX_JSON_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapsuleV1 {
    pub schema: String,
    pub contract: Contract,
    pub backend: String,
    pub backend_version: u32,
    pub parent_sha256: Option<String>,
    pub corpus_sha256: String,
    pub artifact_sha256: String,
    #[serde(deserialize_with = "bounded_artifact")]
    pub artifact: Vec<u8>,
}

// Enforce the artifact size at the wire boundary, not just after allocating
// and decoding an entire integer array. This also applies to the nested
// capsule inside a larger fit request or an overlay artifact. Metadata and
// content-digest validation still apply to every constructed capsule.
fn bounded_artifact<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<u8>, D::Error> {
    struct BoundedArtifact;
    impl<'de> Visitor<'de> for BoundedArtifact {
        type Value = Vec<u8>;

        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(out, "a byte array of at most {MAX_ARTIFACT_BYTES} elements")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|len| len > MAX_ARTIFACT_BYTES) {
                return Err(A::Error::custom("transfer artifact exceeds size bound"));
            }
            // Do not reserve a size supplied by an external array. Grow only
            // for actual bytes, and never push the element beyond the cap.
            let mut artifact = Vec::new();
            while let Some(byte) = seq.next_element::<u8>()? {
                if artifact.len() == MAX_ARTIFACT_BYTES {
                    return Err(A::Error::custom("transfer artifact exceeds size bound"));
                }
                artifact.push(byte);
            }
            Ok(artifact)
        }
    }
    input.deserialize_seq(BoundedArtifact)
}

fn valid_backend(id: &str) -> bool {
    id.len() <= 64
        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && id.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-')
                })
        })
}

impl CapsuleV1 {
    pub fn new(
        backend: &str,
        backend_version: u32,
        parent_sha256: Option<String>,
        corpus_sha256: String,
        artifact: Vec<u8>,
    ) -> TransferResult<Self> {
        if artifact.is_empty() || artifact.len() > MAX_ARTIFACT_BYTES {
            return Err("transfer artifact exceeds size bound or is empty".into());
        }
        if !valid_backend(backend) || backend_version == 0 {
            return Err("invalid transfer capsule backend identity".into());
        }
        let capsule = Self {
            schema: SCHEMA.into(),
            contract: Contract::pending(),
            backend: backend.into(),
            backend_version,
            parent_sha256,
            corpus_sha256,
            artifact_sha256: sha256(&artifact),
            artifact,
        };
        // The artifact bytes are moved here and just hashed above. All
        // metadata checks still run; externally supplied envelopes must
        // independently verify the artifact hash via validate().
        capsule.validate_metadata()?;
        Ok(capsule)
    }

    fn validate_metadata(&self) -> TransferResult<()> {
        if self.schema != SCHEMA {
            return Err("invalid transfer capsule schema".into());
        }
        self.contract.validate()?;
        if !valid_backend(&self.backend) || self.backend_version == 0 {
            return Err("invalid transfer capsule backend identity".into());
        }
        if !valid_hash(&self.corpus_sha256)
            || !valid_hash(&self.artifact_sha256)
            || self
                .parent_sha256
                .as_deref()
                .is_some_and(|p| !valid_hash(p))
        {
            return Err("invalid transfer capsule provenance digest".into());
        }
        if self.artifact.is_empty() || self.artifact.len() > MAX_ARTIFACT_BYTES {
            return Err("transfer artifact exceeds size bound or is empty".into());
        }
        Ok(())
    }

    pub fn validate(&self) -> TransferResult<()> {
        self.validate_metadata()?;
        if sha256(&self.artifact) != self.artifact_sha256 {
            return Err("transfer artifact digest mismatch".into());
        }
        Ok(())
    }

    pub fn digest(&self) -> TransferResult<String> {
        self.validate()?;
        canonical_digest(SCHEMA, self)
    }

    pub fn read_json(input: impl Read) -> TransferResult<Self> {
        let mut bytes = Vec::new();
        input
            .take((MAX_JSON_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| "could not read transfer capsule".to_owned())?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err("transfer capsule exceeds byte limit".into());
        }
        let capsule: Self = serde_json::from_slice(&bytes)
            .map_err(|_| "invalid transfer capsule JSON".to_owned())?;
        drop(bytes); // Release the wire buffer before validating the payload.
        capsule.validate()?;
        Ok(capsule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> CapsuleV1 {
        CapsuleV1::new("recovery.table", 1, None, "a".repeat(64), b"[]".to_vec()).unwrap()
    }

    #[test]
    fn roundtrip_content_is_bound_to_exact_manifest_and_bytes() {
        let capsule = example();
        let expected = capsule.digest().unwrap();
        let text = serde_json::to_vec_pretty(&capsule).unwrap();
        let read = CapsuleV1::read_json(text.as_slice()).unwrap();
        assert_eq!(read.digest().unwrap(), expected);
        let mut changed = read.clone();
        changed.parent_sha256 = Some("b".repeat(64));
        assert_ne!(changed.digest().unwrap(), expected);
        changed = read.clone();
        changed.corpus_sha256 = "b".repeat(64);
        assert_ne!(changed.digest().unwrap(), expected);
        changed = read.clone();
        changed.artifact[0] = b'{';
        assert!(changed.validate().is_err());
        assert!(CapsuleV1::read_json(serde_json::to_vec(&changed).unwrap().as_slice()).is_err());
    }

    #[test]
    fn rejects_invalid_schema_fields_version_and_hashes() {
        let mut capsule = example();
        capsule.schema = "invalid".into();
        assert!(capsule.validate().is_err());
        let mut unsupported = example();
        unsupported.contract.version += 1;
        assert!(unsupported.validate().is_err());
        assert!(CapsuleV1::new("recovery.table", 0, None, "a".repeat(64), vec![1]).is_err());
        assert!(CapsuleV1::new("recovery.table", 1, None, "A".repeat(64), vec![1]).is_err());
        assert!(CapsuleV1::new(
            "recovery.table",
            1,
            Some("bad".into()),
            "a".repeat(64),
            vec![1]
        )
        .is_err());
        for invalid in ["", ".", "..", "Recovery", "a..b", "a/b", "c:\\b", "a\n"] {
            assert!(CapsuleV1::new(invalid, 1, None, "a".repeat(64), vec![1]).is_err());
        }
        let mut json = serde_json::to_value(example()).unwrap();
        json["activate"] = serde_json::json!(true);
        assert!(CapsuleV1::read_json(json.to_string().as_bytes()).is_err());
        json.as_object_mut().unwrap().remove("activate");
        json["artifact"] = serde_json::json!([256]);
        assert!(CapsuleV1::read_json(json.to_string().as_bytes()).is_err());
    }

    #[test]
    fn wire_artifact_limit_stops_before_decoding_the_remaining_array() {
        // Put a malformed element *after* the first out-of-budget byte. The
        // size error must occur before the decoder reaches the trailing value.
        let prefix = format!("{{\"schema\":\"{SCHEMA}\",\"artifact\":[");
        let mut wire = prefix.into_bytes();
        for _ in 0..=MAX_ARTIFACT_BYTES {
            wire.extend_from_slice(b"0,");
        }
        wire.extend_from_slice(b"\"must not decode\"]}");
        let err = serde_json::from_slice::<CapsuleV1>(&wire).unwrap_err();
        assert!(err.to_string().contains("transfer artifact exceeds size bound"));
        assert!(err.column() < wire.len());

        // The exact-boundary decode still works, independent of validation.
        let max = CapsuleV1::new(
            "recovery.table",
            1,
            None,
            "a".repeat(64),
            vec![255; MAX_ARTIFACT_BYTES],
        )
        .unwrap();
        let wire = serde_json::to_vec(&max).unwrap();
        let decoded: CapsuleV1 = serde_json::from_slice(&wire).unwrap();
        assert_eq!(decoded.artifact.len(), MAX_ARTIFACT_BYTES);
        assert_eq!(decoded.digest().unwrap(), max.digest().unwrap());
    }

    #[test]
    fn checks_artifact_and_input_caps_separately() {
        assert!(CapsuleV1::new("recovery.table", 1, None, "a".repeat(64), vec![]).is_err());
        assert!(CapsuleV1::new(
            "recovery.table",
            1,
            None,
            "a".repeat(64),
            vec![0; MAX_ARTIFACT_BYTES + 1]
        )
        .is_err());
        let max = CapsuleV1::new(
            "recovery.table",
            1,
            None,
            "a".repeat(64),
            vec![255; MAX_ARTIFACT_BYTES],
        )
        .unwrap();
        let bytes = serde_json::to_vec(&max).unwrap();
        assert!(bytes.len() <= MAX_JSON_BYTES);
        assert_eq!(
            CapsuleV1::read_json(bytes.as_slice())
                .unwrap()
                .digest()
                .unwrap(),
            max.digest().unwrap()
        );
        assert!(
            CapsuleV1::read_json(std::io::repeat(b' ').take((MAX_JSON_BYTES + 1) as u64)).is_err()
        );
    }
}
