//! Typed contract for the synthetic pending-effect transfer study.
//!
//! These records carry no execution authority. Validation checks structure and
//! consistency, not authenticity. A live receipt or a permission grant cannot
//! be reconstructed from a serialized episode or its digest.

use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

pub type TransferResult<T> = Result<T, String>;

pub(super) const EPISODE_SCHEMA: &str = "reflexcore.transfer.episode.v1";
const CONTRACT_DOMAIN: &str = "reflexcore.transfer.contract.v1";
const MAX_STEPS: usize = 128;
pub(super) const MAX_PENDING_MS: u32 = 120_000;
pub(super) const MAX_READS: u8 = 32;

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Domain-separated digest of compact UTF-8 typed serialization.
/// Callers supply a versioned domain and a typed value with stable field order;
/// this is not a canonicalizer for arbitrary external JSON.
pub fn canonical_digest<T: Serialize>(domain: &str, item: &T) -> TransferResult<String> {
    if domain.is_empty() || domain.len() > 128 || !domain.is_ascii() {
        return Err("invalid transfer digest domain".into());
    }
    let body = serde_json::to_vec(item).map_err(|error| error.to_string())?;
    canonical_digest_bytes(domain, &body)
}
// Already serialized typed compact JSON, with the very same length framing.
pub(super) fn canonical_digest_bytes(domain: &str, body: &[u8]) -> TransferResult<String> {
    if domain.is_empty() || domain.len() > 128 || !domain.is_ascii() {
        return Err("invalid transfer digest domain".into());
    }
    let mut hash = Sha256::new();
    hash.update((domain.len() as u64).to_le_bytes());
    hash.update(domain.as_bytes());
    hash.update((body.len() as u64).to_le_bytes());
    hash.update(body);
    Ok(format!("{:x}", hash.finalize()))
}

// Private research-only compact typed fragments. There is deliberately no
// constructor from raw JSON bytes or external hashes. The borrowed value
// pins the fragment to the immutable inventory used for inference.
// The owned study has bounded case/fork/step allocations. A separate
// generous hard ceiling prevents a fragment encoder from ever accumulating
// an unbounded allocation; ordinary canonical_digest remains unchanged.
pub(super) const MAX_EVIDENCE_BYTES: usize = 64 * 1024 * 1024;
struct FragmentWriter {
    bytes: Vec<u8>,
    limit: usize,
}
impl std::io::Write for FragmentWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.bytes
            .len()
            .checked_add(data.len())
            .filter(|&n| n <= self.limit)
            .ok_or_else(|| std::io::Error::other("transfer fragment exceeds byte bound"))?;
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(super) struct CompactJson<'a, T: Serialize + ?Sized> {
    value: &'a T,
    bytes: Vec<u8>,
}
impl<'a, T: Serialize + ?Sized> CompactJson<'a, T> {
    pub(super) fn new(value: &'a T) -> TransferResult<Self> {
        let mut remaining = MAX_EVIDENCE_BYTES;
        Self::new_budgeted(value, &mut remaining)
    }
    pub(super) fn new_budgeted(value: &'a T, remaining: &mut usize) -> TransferResult<Self> {
        let mut writer = FragmentWriter {
            bytes: Vec::new(),
            limit: (*remaining).min(MAX_EVIDENCE_BYTES),
        };
        serde_json::to_writer(&mut writer, value).map_err(|e| e.to_string())?;
        *remaining = remaining
            .checked_sub(writer.bytes.len())
            .ok_or("transfer fragment budget underflow")?;
        Ok(Self {
            value,
            bytes: writer.bytes,
        })
    }
    pub(super) fn value(&self) -> &'a T {
        self.value
    }
    pub(super) fn part(&self) -> JsonPart<'_> {
        JsonPart { bytes: &self.bytes }
    }
}
// Only CompactJson can supply this byte slice. The digest below hashes the
// original compact bytes, not a hash of the fragments.
#[derive(Clone, Copy)]
pub(super) struct JsonPart<'a> {
    bytes: &'a [u8],
}
#[derive(Clone, Copy)]
pub(super) enum TupleField<'a> {
    Value(JsonPart<'a>),
    Array(&'a [JsonPart<'a>]),
}
fn array_len(lengths: impl IntoIterator<Item = usize>) -> TransferResult<usize> {
    let mut total = 2usize;
    let mut first = true;
    for len in lengths {
        total = total
            .checked_add(usize::from(!first))
            .and_then(|n| n.checked_add(len))
            .ok_or("transfer fragment length overflow")?;
        first = false;
    }
    Ok(total)
}
fn field_len(field: TupleField<'_>) -> TransferResult<usize> {
    match field {
        TupleField::Value(part) => Ok(part.bytes.len()),
        TupleField::Array(parts) => array_len(parts.iter().map(|p| p.bytes.len())),
    }
}
// serde_json's compact tuples and arrays both write literal brackets and
// comma separators. Each element was serialized by serde itself (escaping,
// enums, nested structures and skipped fields are preserved). Stream the
// same original tuple body after its exact length prefix, without copying
// shared inventories into new large buffers.
pub(super) fn canonical_tuple_digest(
    domain: &str,
    fields: &[TupleField<'_>],
) -> TransferResult<String> {
    if domain.is_empty() || domain.len() > 128 || !domain.is_ascii() {
        return Err("invalid transfer digest domain".into());
    }
    if fields.is_empty() {
        return Err("transfer evidence tuple requires at least one field".into());
    }
    let mut bytes = 2usize;
    for (i, &field) in fields.iter().enumerate() {
        let field_bytes = field_len(field)?;
        bytes = bytes
            .checked_add(usize::from(i != 0))
            .and_then(|n| n.checked_add(field_bytes))
            .ok_or("transfer fragment length overflow")?;
    }
    if bytes > MAX_EVIDENCE_BYTES {
        return Err("transfer tuple evidence exceeds byte bound".into());
    }
    let bytes = u64::try_from(bytes).map_err(|_| "transfer fragment length overflow")?;
    let mut hash = Sha256::new();
    hash.update((domain.len() as u64).to_le_bytes());
    hash.update(domain.as_bytes());
    hash.update(bytes.to_le_bytes());
    hash.update(b"[");
    for (i, field) in fields.iter().enumerate() {
        if i != 0 {
            hash.update(b",");
        }
        match field {
            TupleField::Value(part) => hash.update(part.bytes),
            TupleField::Array(parts) => {
                hash.update(b"[");
                for (j, part) in parts.iter().enumerate() {
                    if j != 0 {
                        hash.update(b",");
                    }
                    hash.update(part.bytes);
                }
                hash.update(b"]");
            }
        }
    }
    hash.update(b"]");
    Ok(format!("{:x}", hash.finalize()))
}

fn valid_id(id: &str) -> bool {
    fn alphanum(byte: u8) -> bool {
        byte.is_ascii_lowercase() || byte.is_ascii_digit()
    }
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 80
        && alphanum(bytes[0])
        && alphanum(bytes[bytes.len() - 1])
        && bytes
            .iter()
            .all(|&byte| alphanum(byte) || b"._-".contains(&byte))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    pub skill: String,
    pub version: u32,
    pub observation_schema: String,
    pub intent_schema: String,
    pub outcome_schema: String,
}

impl Contract {
    const SKILL: &'static str = "effect.resolve_pending";
    const OBSERVATION_SCHEMA: &'static str = "reflexcore.transfer.observation.v1";
    const INTENT_SCHEMA: &'static str = "reflexcore.transfer.intent.v1";
    const OUTCOME_SCHEMA: &'static str = "reflexcore.transfer.outcome.v1";

    pub fn pending() -> Self {
        Self {
            skill: Self::SKILL.into(),
            version: 1,
            observation_schema: Self::OBSERVATION_SCHEMA.into(),
            intent_schema: Self::INTENT_SCHEMA.into(),
            outcome_schema: Self::OUTCOME_SCHEMA.into(),
        }
    }

    pub fn validate(&self) -> TransferResult<()> {
        if self.version == 1
            && self.skill == Self::SKILL
            && self.observation_schema == Self::OBSERVATION_SCHEMA
            && self.intent_schema == Self::INTENT_SCHEMA
            && self.outcome_schema == Self::OUTCOME_SCHEMA
        {
            Ok(())
        } else {
            Err("unsupported transfer skill or schema version".into())
        }
    }

    pub fn digest(&self) -> TransferResult<String> {
        self.validate()?;
        canonical_digest(CONTRACT_DOMAIN, self)
    }
}

/// A descriptive identity, deliberately not an adapter registration or grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub environment: String,
    pub adapter: String,
    pub adapter_version: u32,
    pub verifier: String,
    pub verifier_version: u32,
}

impl Binding {
    pub fn validate(&self) -> TransferResult<()> {
        if !valid_id(&self.environment)
            || !valid_id(&self.adapter)
            || !valid_id(&self.verifier)
            || self.adapter_version == 0
            || self.verifier_version == 0
        {
            return Err("invalid transfer binding identity".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectState {
    Pending,
    Confirmed,
    Contradicted,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Fresh,
    Stale,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub state: EffectState,
    pub freshness: Freshness,
    pub pending_ms: u32,
    pub remaining_reads: u8,
    pub alternate_available: bool,
}

impl Observation {
    pub fn validate(&self) -> TransferResult<()> {
        if self.pending_ms > MAX_PENDING_MS || self.remaining_reads > MAX_READS {
            return Err("transfer observation exceeds the synthetic budget".into());
        }
        Ok(())
    }

    fn verified(&self) -> Option<Outcome> {
        if self.freshness != Freshness::Fresh {
            return None;
        }
        match self.state {
            EffectState::Confirmed => Some(Outcome::Confirmed),
            EffectState::Contradicted => Some(Outcome::Mismatch),
            _ => None,
        }
    }

    /// The closed intent set contains only ways of observing, waiting or
    /// stopping. In particular it cannot resend a mutation.
    pub fn permits(&self, intent: Intent) -> bool {
        if self.validate().is_err() || self.verified().is_some() {
            return false;
        }
        match intent {
            Intent::Wait => {
                self.freshness != Freshness::Unavailable && self.pending_ms < MAX_PENDING_MS
            }
            Intent::Reobserve => self.remaining_reads > 0,
            Intent::AlternateCheck => self.remaining_reads > 0 && self.alternate_available,
            Intent::Stop => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Wait,
    Reobserve,
    AlternateCheck,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Confirmed,
    Mismatch,
    Unknown,
    Cancelled,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub sequence: u16,
    pub observation: Observation,
    pub intent: Intent,
    pub next: Observation,
    pub finding: Outcome,
}

impl Decision {
    pub(super) fn validate(&self) -> TransferResult<()> {
        self.observation.validate()?;
        self.next.validate()?;
        if !self.observation.permits(self.intent) {
            return Err("unpermitted transfer decision".into());
        }
        if self.next.pending_ms < self.observation.pending_ms
            || self.next.remaining_reads > self.observation.remaining_reads
        {
            return Err("transfer decision resets budget or time".into());
        }
        if matches!(self.intent, Intent::Reobserve | Intent::AlternateCheck)
            && self.next.remaining_reads != self.observation.remaining_reads - 1
        {
            return Err("transfer read intent must consume one read".into());
        }
        // Waiting or stopping never obtains a new readback. An asynchronous
        // cancellation can clear observation validity, but passive time alone
        // cannot replenish a read budget or manufacture an effect witness.
        match self.intent {
            Intent::Wait => {
                if self.next.remaining_reads != self.observation.remaining_reads
                    || self.next.alternate_available != self.observation.alternate_available
                    || !matches!(self.finding, Outcome::Unknown | Outcome::Cancelled)
                    || (self.finding == Outcome::Unknown
                        && (self.next.state != self.observation.state
                            || self.next.freshness != Freshness::Stale))
                    || (self.finding == Outcome::Cancelled
                        && self.next.freshness != Freshness::Unavailable)
                {
                    return Err("passive wait cannot create readback evidence".into());
                }
            }
            Intent::Stop if self.next != self.observation => {
                return Err("stop cannot create a new observation".into());
            }
            _ => {}
        }
        let verified = self.next.verified();
        match self.finding {
            Outcome::Confirmed | Outcome::Mismatch
                if verified != Some(self.finding) || self.intent == Intent::Stop =>
            {
                return Err("transfer verification does not match fresh readback".into());
            }
            Outcome::Unknown | Outcome::Cancelled | Outcome::Unavailable if verified.is_some() => {
                return Err("transfer decision contradicts its fresh readback".into());
            }
            Outcome::Unavailable if self.next.freshness != Freshness::Unavailable => {
                return Err("unavailable finding requires unavailable observation".into());
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn is_terminal(&self) -> bool {
        self.intent == Intent::Stop || self.finding != Outcome::Unknown
    }
}

/// A policy sees only the completed, nonterminal decisions of this reset.
/// It never receives the episode identity, final outcome or future evidence.
#[derive(Clone, Copy)]
pub struct PolicyInput<'a> {
    observation: &'a Observation,
    prefix: &'a [Decision],
}
impl<'a> PolicyInput<'a> {
    pub fn new(observation: &'a Observation, prefix: &'a [Decision]) -> TransferResult<Self> {
        observation.validate()?;
        if prefix.len() >= MAX_STEPS {
            return Err("policy history exceeds bound".into());
        }
        for (i, d) in prefix.iter().enumerate() {
            d.validate()?;
            if usize::from(d.sequence) != i + 1
                || d.is_terminal()
                || d.next
                    != *prefix
                        .get(i + 1)
                        .map(|n| &n.observation)
                        .unwrap_or(observation)
            {
                return Err("policy history is not a continuous nonterminal prefix".into());
            }
        }
        Ok(Self {
            observation,
            prefix,
        })
    }
    pub fn observation(&self) -> &'a Observation {
        self.observation
    }
    pub fn prefix(&self) -> &'a [Decision] {
        self.prefix
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EpisodeV1 {
    pub schema: String,
    pub episode_id: String,
    pub family: String,
    pub contract: Contract,
    pub binding: Binding,
    pub policy_sha256: String,
    #[serde(deserialize_with = "bounded_decisions")]
    pub decisions: Vec<Decision>,
    pub terminal: Outcome,
    pub interventions: u16,
}

fn bounded_decisions<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Decision>, D::Error> {
    super::wire::bounded_seq(input, MAX_STEPS, "transfer episode exceeds decision limit")
}

impl EpisodeV1 {
    pub fn validate(&self) -> TransferResult<()> {
        if self.schema != EPISODE_SCHEMA
            || !valid_id(&self.episode_id)
            || !valid_id(&self.family)
            || !valid_hash(&self.policy_sha256)
            || self.decisions.len() > MAX_STEPS
            || usize::from(self.interventions) > MAX_STEPS
        {
            return Err("invalid transfer episode identity or bounds".into());
        }
        self.contract.validate()?;
        self.binding.validate()?;
        for (index, decision) in self.decisions.iter().enumerate() {
            if usize::from(decision.sequence) != index + 1 {
                return Err("transfer decision sequence is not consecutive".into());
            }
            decision.validate()?;
            if let Some(next) = self.decisions.get(index + 1) {
                if decision.is_terminal() {
                    return Err("transfer decision follows terminal evidence".into());
                }
                if next.observation != decision.next {
                    return Err("transfer observations do not chain".into());
                }
            }
        }
        match self.decisions.last() {
            Some(last) => {
                // A definitive decision cannot be relabelled; a bounded
                // episode may also end after an unresolved observation.
                if (last.is_terminal() && last.finding != self.terminal)
                    || (!last.is_terminal()
                        && matches!(self.terminal, Outcome::Confirmed | Outcome::Mismatch))
                {
                    return Err("transfer terminal conflicts with decision evidence".into());
                }
            }
            None if matches!(self.terminal, Outcome::Confirmed | Outcome::Mismatch) => {
                return Err("verified transfer terminal requires a decision".into());
            }
            None => {}
        }
        Ok(())
    }

    pub fn digest(&self) -> TransferResult<String> {
        self.validate()?;
        canonical_digest(EPISODE_SCHEMA, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation(
        state: EffectState,
        freshness: Freshness,
        pending_ms: u32,
        remaining_reads: u8,
    ) -> Observation {
        Observation {
            state,
            freshness,
            pending_ms,
            remaining_reads,
            alternate_available: true,
        }
    }

    fn episode() -> EpisodeV1 {
        EpisodeV1 {
            schema: EPISODE_SCHEMA.into(),
            episode_id: "fixture-0001".into(),
            family: "synthetic.family-1".into(),
            contract: Contract::pending(),
            binding: Binding {
                environment: "fixture-a".into(),
                adapter: "synthetic.pending".into(),
                adapter_version: 1,
                verifier: "synthetic.readback".into(),
                verifier_version: 1,
            },
            policy_sha256: sha256(b"frozen-policy"),
            decisions: vec![
                Decision {
                    sequence: 1,
                    observation: observation(EffectState::Pending, Freshness::Fresh, 0, 3),
                    intent: Intent::Wait,
                    next: observation(EffectState::Pending, Freshness::Stale, 20, 3),
                    finding: Outcome::Unknown,
                },
                Decision {
                    sequence: 2,
                    observation: observation(EffectState::Pending, Freshness::Stale, 20, 3),
                    intent: Intent::Reobserve,
                    next: observation(EffectState::Confirmed, Freshness::Fresh, 30, 2),
                    finding: Outcome::Confirmed,
                },
            ],
            terminal: Outcome::Confirmed,
            interventions: 0,
        }
    }

    #[test]
    fn typed_fragment_digest_matches_exact_canonical_tuple_and_array() {
        #[derive(Serialize)]
        struct Example<'a> {
            label: &'a str,
            unknown: Option<u32>,
            rows: Vec<Outcome>,
            #[serde(skip)]
            _scratch: usize,
        }
        let first = Example {
            label: "quote\" backslash\\ newline\n\t\0 Кириллица 😀",
            unknown: None,
            rows: vec![Outcome::Unknown, Outcome::Mismatch],
            _scratch: 123,
        };
        let second = Example {
            label: "null",
            unknown: Some(5),
            rows: vec![],
            _scratch: 456,
        };
        let items = [&first, &second, &first];
        let first_json = CompactJson::new(&first).unwrap();
        let second_json = CompactJson::new(&second).unwrap();
        let parts = [first_json.part(), second_json.part(), first_json.part()];
        let protocol = "protocol.v1";
        let mode = true;
        let none: Option<String> = None;
        let p = CompactJson::new(&protocol).unwrap();
        let m = CompactJson::new(&mode).unwrap();
        let n = CompactJson::new(&none).unwrap();
        let array = CompactJson::new(&items).unwrap();
        let domain = "reflexcore.transfer.fragment-test.v1";
        let fields = [
            TupleField::Value(p.part()),
            TupleField::Value(m.part()),
            TupleField::Array(&parts),
            TupleField::Value(n.part()),
            TupleField::Array(&[]),
        ];
        let expected =
            canonical_digest(domain, &(protocol, mode, items, &none, Vec::<u32>::new())).unwrap();
        assert_eq!(canonical_tuple_digest(domain, &fields).unwrap(), expected);
        let direct = [
            fields[0],
            fields[1],
            TupleField::Value(array.part()),
            fields[3],
            fields[4],
        ];
        assert_eq!(canonical_tuple_digest(domain, &direct).unwrap(), expected);
        let reordered = [second_json.part(), first_json.part(), first_json.part()];
        let reordered_fields = [
            fields[0],
            fields[1],
            TupleField::Array(&reordered),
            fields[3],
            fields[4],
        ];
        let reordered_hash = canonical_tuple_digest(domain, &reordered_fields).unwrap();
        assert_eq!(
            reordered_hash,
            canonical_digest(
                domain,
                &(
                    protocol,
                    mode,
                    [&second, &first, &first],
                    &none,
                    Vec::<u32>::new()
                )
            )
            .unwrap()
        );
        assert_ne!(reordered_hash, expected);
        assert_eq!(
            canonical_tuple_digest(domain, &[TupleField::Value(p.part())]).unwrap(),
            canonical_digest(domain, &(protocol,)).unwrap()
        );
        assert!(canonical_tuple_digest(domain, &[]).is_err());
        assert!(canonical_tuple_digest("", &fields).is_err());
        assert!(canonical_tuple_digest("не ASCII", &fields).is_err());
        assert!(canonical_tuple_digest(&"a".repeat(129), &fields).is_err());
        assert_ne!(canonical_tuple_digest("other", &fields).unwrap(), expected);
        assert!(array_len([usize::MAX]).is_err());
        use std::io::Write;
        let mut capped = FragmentWriter {
            bytes: Vec::new(),
            limit: 3,
        };
        capped.write_all(b"123").unwrap();
        assert!(capped.write_all(b"4").is_err());
        assert_eq!(capped.bytes, b"123");
        let mut remaining = 6;
        let _first = CompactJson::new_budgeted(&"a", &mut remaining).unwrap();
        assert_eq!(remaining, 3);
        assert!(CompactJson::new_budgeted(&"ab", &mut remaining).is_err());
        assert_eq!(remaining, 3);
        let _second = CompactJson::new_budgeted(&"b", &mut remaining).unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn typed_round_trip_and_domain_separated_digests() {
        let value = episode();
        value.validate().unwrap();
        let data = serde_json::to_vec(&value).unwrap();
        let decoded: EpisodeV1 = serde_json::from_slice(&data).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(decoded.digest().unwrap(), value.digest().unwrap());
        assert_ne!(
            canonical_digest("other", &decoded).unwrap(),
            value.digest().unwrap()
        );
        assert!(valid_hash(&value.digest().unwrap()));
        assert!(valid_hash(&Contract::pending().digest().unwrap()));
        assert!(!valid_hash(&"A".repeat(64)));
        let mut changed = value.clone();
        changed.binding.verifier_version += 1;
        assert_ne!(changed.digest().unwrap(), value.digest().unwrap());
        changed.contract.version += 1;
        assert!(changed.digest().is_err());
    }

    #[test]
    fn strict_deserialization_rejects_unknown_fields_and_intents() {
        let mut wire = serde_json::to_value(episode()).unwrap();
        wire["decisions"][0]["raw_action"] = "send".into();
        assert!(serde_json::from_value::<EpisodeV1>(wire).is_err());
        let mut wire = serde_json::to_value(episode()).unwrap();
        wire["decisions"][0]["intent"] = "resend".into();
        assert!(serde_json::from_value::<EpisodeV1>(wire).is_err());
        let mut wire = serde_json::to_value(episode()).unwrap();
        wire["authority"] = true.into();
        assert!(serde_json::from_value::<EpisodeV1>(wire).is_err());
    }

    #[test]
    fn rejects_forged_verified_terminal_and_unfresh_readback() {
        let mut value = episode();
        value.decisions[1].next.freshness = Freshness::Stale;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.terminal = Outcome::Mismatch;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[1].finding = Outcome::Unknown;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[1].intent = Intent::Stop;
        assert!(value.validate().is_err());
    }

    #[test]
    fn missing_and_interrupted_are_never_verified_success() {
        let mut value = episode();
        value.decisions.truncate(1);
        assert!(value.validate().is_err());
        for terminal in [Outcome::Unknown, Outcome::Cancelled, Outcome::Unavailable] {
            value.terminal = terminal;
            value.validate().unwrap();
        }
        value.decisions.clear();
        value.terminal = Outcome::Cancelled;
        value.validate().unwrap();
        value.terminal = Outcome::Confirmed;
        assert!(value.validate().is_err());
    }

    #[test]
    fn validates_sequence_chain_and_terminal_boundary() {
        let mut value = episode();
        value.decisions[1].sequence = 3;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[1].observation.pending_ms += 1;
        assert!(value.validate().is_err());
        let mut value = episode();
        let mut extra = value.decisions[1].clone();
        extra.sequence = 3;
        extra.observation = extra.next;
        extra.intent = Intent::Stop;
        extra.finding = Outcome::Unknown;
        value.decisions.push(extra);
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[0].intent = Intent::Stop;
        assert!(value.validate().is_err());
    }

    #[test]
    fn bounds_intents_time_and_budget() {
        let mut value = episode();
        value.decisions[1].next.remaining_reads = 3;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[1].next.pending_ms = 19;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[1].next.pending_ms = MAX_PENDING_MS + 1;
        assert!(value.validate().is_err());
        let unresolved = observation(EffectState::Unknown, Freshness::Unavailable, 0, 0);
        assert!(unresolved.permits(Intent::Stop));
        assert!(!unresolved.permits(Intent::Wait));
        assert!(!unresolved.permits(Intent::Reobserve));
        let confirmed = observation(EffectState::Confirmed, Freshness::Fresh, 0, 2);
        for intent in [
            Intent::Stop,
            Intent::Wait,
            Intent::Reobserve,
            Intent::AlternateCheck,
        ] {
            assert!(!confirmed.permits(intent));
        }
        let mut pending = observation(EffectState::Pending, Freshness::Fresh, 0, 1);
        pending.alternate_available = false;
        assert!(!pending.permits(Intent::AlternateCheck));
        pending.remaining_reads = MAX_READS + 1;
        assert!(pending.validate().is_err());
    }

    #[test]
    fn wait_and_stop_cannot_manufacture_new_evidence() {
        let mut value = episode();
        value.decisions.truncate(1);
        value.decisions[0].next.state = EffectState::Confirmed;
        value.decisions[0].next.freshness = Freshness::Fresh;
        value.decisions[0].finding = Outcome::Confirmed;
        value.terminal = Outcome::Confirmed;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions[0].next.remaining_reads -= 1;
        value.decisions[1].observation = value.decisions[0].next;
        value.decisions[1].next.remaining_reads -= 1;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions.truncate(1);
        value.decisions[0].intent = Intent::Stop;
        value.terminal = Outcome::Unknown;
        assert!(value.validate().is_err());
    }

    #[test]
    fn wire_decision_limit_refuses_before_decoding_extra_decision() {
        let value = episode();
        let mut value = serde_json::to_value(value).unwrap();
        let first = value["decisions"][0].clone();
        value["decisions"] = serde_json::Value::Array(vec![first; MAX_STEPS]);
        let exact: EpisodeV1 = serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(exact.decisions.len(), MAX_STEPS);
        // Decoding is not semantic validation: repeated sequence numbers are
        // still forbidden. The count cap must not relax that check.
        assert!(exact.validate().is_err());
        value["decisions"].as_array_mut().unwrap().push(serde_json::json!({"invalid":"extra"}));
        let error = serde_json::from_slice::<EpisodeV1>(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert!(error.to_string().contains("transfer episode exceeds decision limit"));
    }

    #[test]
    fn invalid_ids_versions_and_record_limits_fail_closed() {
        let mut value = episode();
        value.binding.adapter_version = 0;
        assert!(value.validate().is_err());
        let mut value = episode();
        value.episode_id = "../path".into();
        assert!(value.validate().is_err());
        let mut value = episode();
        value.family = "x".repeat(81);
        assert!(value.validate().is_err());
        let mut value = episode();
        value.policy_sha256 = "f".repeat(63);
        assert!(value.validate().is_err());
        let mut value = episode();
        value.decisions = vec![value.decisions[0].clone(); MAX_STEPS + 1];
        assert!(value.validate().is_err());
    }
}
