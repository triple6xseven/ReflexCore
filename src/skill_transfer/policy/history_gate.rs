//! Inactive, history-conditioned veto of existing contextual decisions.
//! No fixture identity, time constants, hidden outcome or future evidence is
//! available at runtime. The last actual primary reading is not overwritten
//! by a passive Wait or an alternate-channel observation.
use super::*;

pub(super) const BACKEND: &str = "recovery.primary-history-gate";
const SCHEMA: &str = "reflexcore.transfer.primary-history-gate.v1";
pub(super) const PERMISSION_BACKEND: &str = "recovery.primary-history-permission";
const PERMISSION_SCHEMA: &str = "reflexcore.transfer.primary-history-permission.v1";
const MAX_GATES: usize = 64;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Mode {
    PrimaryHistory,
    Erased,
    PrimaryPermission,
    ErasedPermission,
}
impl Mode {
    pub(in crate::skill_transfer) fn uses_history(self) -> bool {
        matches!(self, Self::PrimaryHistory | Self::PrimaryPermission)
    }
    fn permission(self) -> bool {
        matches!(self, Self::PrimaryPermission | Self::ErasedPermission)
    }
    fn identity(self) -> (&'static str, &'static str) {
        if self.permission() {
            (PERMISSION_BACKEND, PERMISSION_SCHEMA)
        } else {
            (BACKEND, SCHEMA)
        }
    }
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
    primary_code(primary)
}
pub(super) fn primary_code(primary: &Observation) -> u8 {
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
    // Absent in immutable v14 veto artifacts. Positive evidence explicitly
    // identifies its strict support in independent fixture domains; this is
    // structural provenance, not authentication of an imported capsule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permission_witnesses: Vec<PermissionWitness>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct PermissionWitness {
    pub configuration_sha256: String,
    pub domain: String,
}
pub(in crate::skill_transfer) fn strict_support(
    s: &contextual::Support,
    q: contextual::Qualification,
) -> bool {
    match q {
        contextual::Qualification::Resolution => s.resolution_gain,
        contextual::Qualification::Efficiency => s
            .worst_savings
            .is_some_and(|v| v.iter().all(|&x| x >= 0) && v.iter().any(|&x| x > 0)),
    }
}
pub(in crate::skill_transfer) fn qualifies_permission(g: &Gate) -> bool {
    let Some(q) = qualifies(g) else {
        return false;
    };
    let expected = g
        .support
        .iter()
        .filter(|s| strict_support(s, q))
        .map(|s| s.configuration_sha256.as_str());
    g.permission_witnesses
        .iter()
        .map(|w| w.configuration_sha256.as_str())
        .eq(expected)
        && g.permission_witnesses
            .iter()
            .all(|w| matches!(w.domain.as_str(), "journal" | "source" | "target"))
        && g.permission_witnesses
            .iter()
            .map(|w| w.domain.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            >= 2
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
    pub(super) fn is_v14(&self) -> bool {
        self.mode == Mode::PrimaryHistory
    }
    #[cfg(test)]
    pub(super) fn veto(&self, row: usize, input: PolicyInput<'_>) -> bool {
        self.veto_with_key(row, primary_key(input))
    }
    pub(super) fn veto_with_key(&self, row: usize, primary: u8) -> bool {
        let key = self.mode.uses_history().then_some(primary);
        let matched = self.keys.contains(&(row, key));
        // Missing permission is denial, including an empty learned set.
        if self.mode.permission() {
            !matched
        } else {
            matched
        }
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
    let (backend, schema) = mode.identity();
    let a = Artifact {
        schema: schema.into(),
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
        backend,
        1,
        Some(incumbent.digest()?),
        evidence.into(),
        serde_json::to_vec(&a).map_err(|e| e.to_string())?,
    )?;
    load(&capsule)?;
    Ok(capsule)
}
pub(super) fn load(c: &CapsuleV1) -> TransferResult<TablePolicy> {
    let revision = c.digest()?;
    if !matches!(c.backend.as_str(), BACKEND | PERMISSION_BACKEND) || c.backend_version != 1 {
        return Err("unsupported primary history backend".into());
    }
    let a: Artifact = serde_json::from_slice(&c.artifact).map_err(|e| e.to_string())?;
    let (backend, schema) = a.mode.identity();
    if c.backend != backend
        || a.schema != schema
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
    let mut policy = contextual::load(&old)?;
    if c.parent_sha256.as_deref() != Some(policy.revision.as_str()) {
        return Err("history gate incumbent mismatch".into());
    }
    let mut keys = BTreeSet::new();
    let mut previous = None;
    for gate in a.gates {
        let key = (gate.row, gate.primary);
        if gate.row >= policy.contextual.len()
            || previous.is_some_and(|p| p >= key)
            || if a.mode.uses_history() {
                gate.primary
                    .is_none_or(|k| k >= 12 || a.mode.permission() && matches!(k, 3 | 6))
            } else {
                gate.primary.is_some()
            }
            || if a.mode.permission() {
                !qualifies_permission(&gate)
            } else {
                !gate.permission_witnesses.is_empty() || qualifies(&gate).is_none()
            }
            || !keys.insert(key)
        {
            return Err("unsupported or unordered history gate".into());
        }
        previous = Some(key);
    }
    policy.history_gate = Some(Gates { mode: a.mode, keys });
    policy.revision = revision;
    Ok(policy)
}

#[cfg(test)]
pub(super) fn test_gate(mode: Mode, nonempty: bool) -> Gates {
    let keys = if nonempty {
        BTreeSet::from([(0, mode.uses_history().then_some(0))])
    } else {
        BTreeSet::new()
    };
    Gates { mode, keys }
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
        let positive = Gates {
            mode: Mode::PrimaryPermission,
            keys: BTreeSet::from([(0, Some(11))]),
        };
        assert!(positive.veto(0, left));
        assert!(!positive.veto(0, right));
        assert!(positive.veto(1, right));
        assert!(Gates {
            mode: Mode::ErasedPermission,
            keys: BTreeSet::new()
        }
        .veto(0, right));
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
            permission_witnesses: vec![],
        };
        assert_eq!(
            qualifies(&gate),
            Some(contextual::Qualification::Resolution)
        );
        assert!(!qualifies_permission(&gate)); // negative-veto support is not permission evidence
        gate.permission_witnesses = gate
            .support
            .iter()
            .enumerate()
            .map(|(i, s)| PermissionWitness {
                configuration_sha256: s.configuration_sha256.clone(),
                domain: if i == 0 { "source" } else { "journal" }.into(),
            })
            .collect();
        assert!(qualifies_permission(&gate));
        gate.permission_witnesses[1].domain = "source".into();
        assert!(!qualifies_permission(&gate));
        gate.permission_witnesses[1].domain = "journal".into();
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
