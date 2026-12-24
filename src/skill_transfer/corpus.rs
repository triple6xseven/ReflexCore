//! An immutable, bounded collection of typed research episodes.
//! Ingestion confers no authority, and keeps unsuccessful, interrupted and
//! unresolved episodes in the collection instead of silently filtering them.
use super::contract::{canonical_digest_bytes, EpisodeV1, TransferResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{self, Read, Write};

const SCHEMA: &str = "reflexcore.transfer.corpus.v1";
const MAX_EPISODES: usize = 256;
const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorpusV1 {
    pub schema: String,
    /// Order is part of the frozen corpus identity.
    pub episodes: Vec<EpisodeV1>,
}

impl CorpusV1 {
    pub fn new(episodes: Vec<EpisodeV1>) -> TransferResult<Self> {
        let corpus = Self {
            schema: SCHEMA.into(),
            episodes,
        };
        corpus.validate()?;
        Ok(corpus)
    }

    pub(super) fn new_and_digest(episodes: Vec<EpisodeV1>) -> TransferResult<(Self, String)> {
        let corpus = Self {
            schema: SCHEMA.into(),
            episodes,
        };
        let digest = corpus.digest()?;
        Ok((corpus, digest))
    }
    fn validate_structure(&self) -> TransferResult<()> {
        if self.schema != SCHEMA || self.episodes.is_empty() || self.episodes.len() > MAX_EPISODES {
            return Err("invalid transfer corpus schema or episode count".into());
        }
        let mut ids = BTreeSet::new();
        let mut hashes = BTreeSet::new();
        for episode in &self.episodes {
            let hash = episode.digest()?; // validates once before hashing
            if !ids.insert(episode.episode_id.as_str()) || !hashes.insert(hash) {
                return Err("duplicate transfer episode identity".into());
            }
        }

        Ok(())
    }
    pub fn validate(&self) -> TransferResult<()> {
        self.validate_structure()?;
        // Check the aggregate bound even for callers constructing a corpus
        // in memory. Do not allocate a second unbounded serialization.
        let mut size = BoundedSize(0);
        serde_json::to_writer(&mut size, self)
            .map_err(|_| "transfer corpus exceeds byte limit".to_owned())?;
        Ok(())
    }

    pub fn digest(&self) -> TransferResult<String> {
        self.validate_structure()?;
        // Serialize once into a bounded buffer; the former validate+digest
        // pair walked the entire JSON twice. Same compact bytes/framing.
        let mut bytes = BoundedBytes(Vec::new());
        serde_json::to_writer(&mut bytes, self)
            .map_err(|_| "transfer corpus exceeds byte limit".to_owned())?;
        canonical_digest_bytes(SCHEMA, &bytes.0)
    }

    pub fn read_json(input: impl Read) -> TransferResult<Self> {
        let mut bytes = Vec::new();
        input
            .take((MAX_JSON_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| "could not read transfer corpus".to_owned())?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err("transfer corpus exceeds byte limit".into());
        }
        let corpus: Self = serde_json::from_slice(&bytes)
            .map_err(|_| "invalid transfer corpus JSON".to_owned())?;
        corpus.validate()?;
        Ok(corpus)
    }
}

struct BoundedBytes(Vec<u8>);
impl Write for BoundedBytes {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .len()
            .checked_add(buf.len())
            .filter(|&n| n <= MAX_JSON_BYTES)
            .ok_or_else(|| io::Error::other("transfer corpus exceeds byte limit"))?;
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
struct BoundedSize(usize);
impl Write for BoundedSize {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_add(buf.len())
            .filter(|&n| n <= MAX_JSON_BYTES)
            .ok_or_else(|| io::Error::other("transfer corpus exceeds byte limit"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::skill_transfer::contract::{sha256, Contract};
    use serde_json::json;

    fn episode(id: &str, confirmed: bool) -> EpisodeV1 {
        let decisions = if confirmed {
            json!([{
                "sequence": 1,
                "observation": {
                    "state": "pending", "freshness": "fresh", "pending_ms": 0,
                    "remaining_reads": 2, "alternate_available": false
                },
                "intent": "reobserve",
                "next": {
                    "state": "confirmed", "freshness": "fresh", "pending_ms": 10,
                    "remaining_reads": 1, "alternate_available": false
                },
                "finding": "confirmed"
            }])
        } else {
            json!([])
        };
        serde_json::from_value(json!({
            "schema": "reflexcore.transfer.episode.v1",
            "episode_id": id,
            "family": "fixture-family-a",
            "contract": Contract::pending(),
            "binding": {
                "environment": "fixture-a", "adapter": "synthetic.pending", "adapter_version": 1,
                "verifier": "synthetic.readback", "verifier_version": 1
            },
            "policy_sha256": sha256(b"test-policy"),
            "decisions": decisions,
            "terminal": if confirmed { "confirmed" } else { "unknown" },
            "interventions": 0
        }))
        .unwrap()
    }

    #[test]
    fn single_pass_digest_matches_legacy_framing_and_rejects_mutation() {
        let (mut c, hash) =
            CorpusV1::new_and_digest(vec![episode("first", true), episode("second", false)])
                .unwrap();
        assert_eq!(
            hash,
            crate::skill_transfer::contract::canonical_digest(SCHEMA, &c).unwrap()
        );
        assert_eq!(c.digest().unwrap(), hash);
        c.episodes[0].terminal = crate::skill_transfer::contract::Outcome::Unknown;
        assert!(c.digest().is_err());
    }
    #[test]
    fn preserves_unresolved_attempt_and_order_in_frozen_identity() {
        let confirmed = episode("episode-a-1", true);
        let unknown = episode("episode-a-2", false);
        let corpus = CorpusV1::new(vec![confirmed.clone(), unknown.clone()]).unwrap();
        assert_eq!(corpus.episodes.len(), 2);

        // A JSON map can reorder keys. The ordered typed object, not the
        // source whitespace or key order, identifies the collection.
        let json = serde_json::to_value(&corpus).unwrap();
        let reread =
            CorpusV1::read_json(serde_json::to_vec_pretty(&json).unwrap().as_slice()).unwrap();
        assert_eq!(reread.digest().unwrap(), corpus.digest().unwrap());
        let reversed = CorpusV1::new(vec![unknown, confirmed]).unwrap();
        assert_ne!(reversed.digest().unwrap(), corpus.digest().unwrap());
    }

    #[test]
    fn rejects_duplicate_and_invalid_episode_without_partial_ingestion() {
        let original = episode("episode-a-1", true);
        assert!(CorpusV1::new(vec![original.clone(), original.clone()]).is_err());
        let conflicting = episode("episode-a-1", false);
        assert!(CorpusV1::new(vec![original.clone(), conflicting]).is_err());
        let mut invalid = episode("episode-a-2", true);
        invalid.policy_sha256 = "not-a-policy-digest".into();
        assert!(CorpusV1::new(vec![original.clone(), invalid]).is_err());
        assert!(CorpusV1::new(vec![original.clone(); MAX_EPISODES + 1]).is_err());

        let mut json = serde_json::to_value(CorpusV1::new(vec![original]).unwrap()).unwrap();
        json["activate"] = json!(true);
        assert!(CorpusV1::read_json(json.to_string().as_bytes()).is_err());
    }

    #[test]
    fn bounds_caller_constructed_corpus_as_well_as_wire_input() {
        use crate::skill_transfer::contract::{
            Decision, EffectState, Freshness, Intent, Observation, Outcome,
        };
        let mut episodes: Vec<_> = (0..MAX_EPISODES)
            .map(|i| episode(&format!("episode-{i}"), false))
            .collect();
        assert_eq!(
            CorpusV1::new(episodes.clone()).unwrap().episodes.len(),
            MAX_EPISODES
        );
        let observation = |step: u32| Observation {
            state: EffectState::Contradicted,
            freshness: Freshness::Stale,
            pending_ms: 100_000 + step,
            remaining_reads: 32,
            alternate_available: false,
        };
        let decisions: Vec<_> = (0..128)
            .map(|i| Decision {
                sequence: i + 1,
                observation: observation(i.into()),
                intent: Intent::Wait,
                next: observation(u32::from(i) + 1),
                finding: Outcome::Unknown,
            })
            .collect();

        // All episodes are individually valid and unique, but the complete
        // typed serialization is larger than the aggregate byte limit.
        for item in &mut episodes {
            item.decisions = decisions.clone();
            assert!(item.validate().is_ok());
        }
        let oversized = CorpusV1 {
            schema: SCHEMA.into(),
            episodes,
        };
        assert!(serde_json::to_vec(&oversized).unwrap().len() > MAX_JSON_BYTES);
        assert!(oversized.validate().is_err());
        assert!(oversized.digest().is_err());
        assert!(CorpusV1::new_and_digest(oversized.episodes).is_err());
    }

    #[test]
    fn rejects_empty_wrong_schema_and_oversized_input() {
        assert!(CorpusV1::new(Vec::new()).is_err());
        assert!(CorpusV1::read_json(&b"{\"schema\":\"wrong\",\"episodes\":[]}"[..]).is_err());
        assert!(CorpusV1::read_json(io::repeat(b' ').take((MAX_JSON_BYTES + 1) as u64)).is_err());

        let mut size = BoundedSize(MAX_JSON_BYTES - 1);
        assert!(size.write_all(b"1").is_ok());
        assert!(size.write_all(b"2").is_err());
    }
}
