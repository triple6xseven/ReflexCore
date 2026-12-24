//! Inactive, history-conditioned veto of existing contextual decisions.
//! No fixture identity, time constants, hidden outcome or future evidence is
//! available at runtime. The last actual primary reading is not overwritten
//! by a passive Wait or an alternate-channel observation.
use super::*;

pub(super) const BACKEND: &str = "recovery.primary-history-gate";
const SCHEMA: &str = "reflexcore.transfer.primary-history-gate.v1";
const MAX_GATES: usize = 64;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Mode {
    PrimaryHistory,
    Erased,
}
/// Finite 4×3 primary observation classes. Only the completed prefix is read.
pub(in crate::skill_transfer) fn primary_key(input: PolicyInput<'_>) -> u8 {
    let primary = input
        .prefix()
        .iter()
        .rev()
        .find(|d| d.intent == Intent::Reobserve)
        .map(|d| &d.next)
        .or_else(|| input.prefix().first().map(|d| &d.observation))
        .unwrap_or(input.observation());
    let s = match primary.state {
        EffectState::Pending => 0,
        EffectState::Confirmed => 1,
        EffectState::Contradicted => 2,
        EffectState::Unknown => 3,
    };
    let f = match primary.freshness {
        Freshness::Fresh => 0,
        Freshness::Stale => 1,
        Freshness::Unavailable => 2,
    };
    s * 3 + f
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Gate {
    pub row: usize,
    pub primary: Option<u8>,
    pub support: Vec<contextual::Support>,
}
pub(in crate::skill_transfer) fn qualifies(g: &Gate) -> Option<contextual::Qualification> {
    if g.support
        .iter()
        .any(|s| s.worst_savings.is_some_and(|v| v.iter().any(|&v| v < 0)))
    {
        return None;
    }
    contextual::qualifies(&g.support, true)
}
#[derive(Debug)]
pub(super) struct Gates {
    mode: Mode,
    keys: BTreeSet<(usize, Option<u8>)>,
}
impl Gates {
    pub(super) fn veto(&self, row: usize, input: PolicyInput<'_>) -> bool {
        let key = match self.mode {
            Mode::PrimaryHistory => Some(primary_key(input)),
            Mode::Erased => None,
        };
        self.keys.contains(&(row, key))
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    mode: Mode,
    // Compact UTF-8 rather than another expanded JSON byte array. Recreate
    // the original immutable envelope and verify its exact capsule digest.
    incumbent_artifact_json: String,
    incumbent_parent_sha256: String,
    incumbent_corpus_sha256: String,
    evidence_sha256: String,
    gates: Vec<Gate>,
}
pub(in crate::skill_transfer) fn build(
    incumbent: &CapsuleV1,
    evidence: &str,
    mode: Mode,
    gates: Vec<Gate>,
) -> TransferResult<CapsuleV1> {
    if incumbent.backend != contextual::BACKEND || incumbent.backend_version != 1 {
        return Err("history gate requires original contextual policy".into());
    }
    let a = Artifact {
        schema: SCHEMA.into(),
        mode,
        incumbent_artifact_json: String::from_utf8(incumbent.artifact.clone())
            .map_err(|_| "invalid contextual artifact UTF-8")?,
        incumbent_parent_sha256: incumbent
            .parent_sha256
            .clone()
            .ok_or("missing incumbent parent")?,
        incumbent_corpus_sha256: incumbent.corpus_sha256.clone(),
        evidence_sha256: evidence.into(),
        gates,
    };
    let capsule = CapsuleV1::new(
        BACKEND,
        1,
        Some(incumbent.digest()?),
        evidence.into(),
        serde_json::to_vec(&a).map_err(|e| e.to_string())?,
    )?;
    load(&capsule)?;
    Ok(capsule)
}
pub(super) fn load(c: &CapsuleV1) -> TransferResult<TablePolicy> {
    c.validate()?;
    if c.backend != BACKEND || c.backend_version != 1 {
        return Err("unsupported primary history backend".into());
    }
    let a: Artifact = serde_json::from_slice(&c.artifact).map_err(|e| e.to_string())?;
    if a.schema != SCHEMA
        || a.evidence_sha256 != c.corpus_sha256
        || a.gates.len() > MAX_GATES
        || serde_json::to_vec(&a).map_err(|e| e.to_string())? != c.artifact
    {
        return Err("noncanonical history gate artifact".into());
    }
    let old = CapsuleV1::new(
        contextual::BACKEND,
        1,
        Some(a.incumbent_parent_sha256),
        a.incumbent_corpus_sha256,
        a.incumbent_artifact_json.into_bytes(),
    )?;
    if c.parent_sha256.as_deref() != Some(old.digest()?.as_str()) {
        return Err("history gate incumbent mismatch".into());
    }
    let mut policy = contextual::load(&old)?;
    let mut keys = BTreeSet::new();
    let mut previous = None;
    for gate in a.gates {
        let key = (gate.row, gate.primary);
        if gate.row >= policy.contextual.len()
            || previous.is_some_and(|p| p >= key)
            || match a.mode {
                Mode::PrimaryHistory => gate.primary.is_none_or(|k| k >= 12),
                Mode::Erased => gate.primary.is_some(),
            }
            || qualifies(&gate).is_none()
            || !keys.insert(key)
        {
            return Err("unsupported or unordered history veto".into());
        }
        previous = Some(key);
    }
    policy.history_gate = Some(Gates { mode: a.mode, keys });
    policy.revision = c.digest()?;
    Ok(policy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::contract::Decision;
    fn before(state: EffectState, freshness: Freshness) -> Observation {
        Observation {
            state,
            freshness,
            pending_ms: 0,
            remaining_reads: 5,
            alternate_available: true,
        }
    }
    #[test]
    fn same_current_alternate_observation_different_primary_history() {
        let a = before(EffectState::Pending, Freshness::Stale);
        let b = before(EffectState::Unknown, Freshness::Unavailable);
        let now = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 300,
            remaining_reads: 4,
            alternate_available: true,
        };
        let make = |start| Decision {
            sequence: 1,
            observation: start,
            intent: Intent::AlternateCheck,
            next: now,
            finding: Outcome::Unknown,
        };
        let (x, y) = ([make(a)], [make(b)]);
        let left = PolicyInput::new(&now, &x).unwrap();
        let right = PolicyInput::new(&now, &y).unwrap();
        assert_eq!(primary_key(left), 1);
        assert_eq!(primary_key(right), 11);
        let g = Gates {
            mode: Mode::PrimaryHistory,
            keys: BTreeSet::from([(0, Some(11))]),
        };
        assert!(!g.veto(0, left));
        assert!(g.veto(0, right));
        assert!(!g.veto(0, left));
        let stale = Observation {
            freshness: Freshness::Stale,
            pending_ms: 560,
            ..now
        };
        let wait = Decision {
            sequence: 2,
            observation: now,
            intent: Intent::Wait,
            next: stale,
            finding: Outcome::Unknown,
        };
        let h = [y[0].clone(), wait];
        assert_eq!(primary_key(PolicyInput::new(&stale, &h).unwrap()), 11);
        let after = Observation {
            freshness: Freshness::Fresh,
            pending_ms: 900,
            remaining_reads: 3,
            ..stale
        };
        let primary = Decision {
            sequence: 3,
            observation: stale,
            intent: Intent::Reobserve,
            next: after,
            finding: Outcome::Unknown,
        };
        let h = [h[0].clone(), h[1].clone(), primary];
        assert_eq!(primary_key(PolicyInput::new(&after, &h).unwrap()), 0);
        assert_eq!(primary_key(PolicyInput::new(&now, &[]).unwrap()), 0);
        assert!(PolicyInput::new(&stale, &x).is_err());
    }
    #[test]
    fn resolution_support_cannot_launder_negative_cost_or_sticky_veto() {
        let mut support = (0..2)
            .map(|i| contextual::Support {
                configuration_sha256: sha256(&[i]),
                visits: 1,
                resolution_gain: true,
                resolution_loss: false,
                censored: false,
                sibling_veto: false,
                same_verified_terminal: false,
                worst_savings: None,
            })
            .collect::<Vec<_>>();
        support.sort_by(|a, b| a.configuration_sha256.cmp(&b.configuration_sha256));
        let mut gate = Gate {
            row: 0,
            primary: Some(11),
            support,
        };
        assert_eq!(
            qualifies(&gate),
            Some(contextual::Qualification::Resolution)
        );
        gate.support[0].sibling_veto = true;
        assert_eq!(qualifies(&gate), None);
        gate.support[0].sibling_veto = false;
        gate.support.push(contextual::Support {
            configuration_sha256: sha256(b"cost"),
            visits: 1,
            resolution_gain: false,
            resolution_loss: false,
            censored: false,
            sibling_veto: false,
            same_verified_terminal: true,
            worst_savings: Some([-1, 0, 0]),
        });
        gate.support
            .sort_by(|a, b| a.configuration_sha256.cmp(&b.configuration_sha256));
        assert_eq!(qualifies(&gate), None);
    }
}
