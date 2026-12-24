//! An inactive two-step observation protocol. The single experimental probe
//! is followed by one conditional decision, then the exact frozen parent.
//! History consists solely of earlier, already executed observations.
use super::*;

pub(super) const BACKEND: &str = "recovery.probe";
const SCHEMA: &str = "reflexcore.transfer.recovery-probe.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Mode {
    ObservationOnly,
    InitialPrimaryFreshness,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Row {
    pub observation: Observation,
    pub initial_primary_freshness: Option<Freshness>,
    pub baseline: Intent,
    pub alternative: Intent,
    pub resolution_configurations: Vec<String>,
    pub efficiency_configurations: Vec<String>,
    pub neutral_configurations: Vec<String>,
}

pub(in crate::skill_transfer) fn key(
    o: &Observation,
    f: Option<Freshness>,
) -> ((u16, u32, u8), u8) {
    (
        preference::key(o),
        match f {
            None => 0,
            Some(Freshness::Fresh) => 1,
            Some(Freshness::Stale) => 2,
            Some(Freshness::Unavailable) => 3,
        },
    )
}
pub(in crate::skill_transfer) fn initial(o: &Observation) -> bool {
    o.pending_ms == 0 && o.remaining_reads >= 2 && o.permits(Intent::AlternateCheck)
}
pub(in crate::skill_transfer) fn ready(prefix: &[super::super::contract::Decision]) -> bool {
    prefix.len() == 2
        && initial(&prefix[0].observation)
        && prefix[0].intent == Intent::AlternateCheck
        && prefix[1].intent == Intent::Wait
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rules {
    mode: Mode,
    rows: Vec<Row>,
}
impl Rules {
    pub(super) fn choose(&self, input: PolicyInput<'_>, baseline: Intent) -> Intent {
        let o = input.observation();
        let p = input.prefix();
        if p.is_empty() && initial(o) {
            return Intent::AlternateCheck;
        }
        if p.len() == 1
            && initial(&p[0].observation)
            && p[0].intent == Intent::AlternateCheck
            && o.remaining_reads > 0
            && o.permits(Intent::Wait)
        {
            return Intent::Wait;
        }
        if ready(p) {
            let freshness = match self.mode {
                Mode::ObservationOnly => None,
                Mode::InitialPrimaryFreshness => Some(p[0].observation.freshness),
            };
            if let Some(row) = self.rows.iter().find(|r| {
                r.observation == *o
                    && r.initial_primary_freshness == freshness
                    && r.baseline == baseline
                    && o.permits(r.alternative)
            }) {
                return row.alternative;
            }
        }
        baseline
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    parent: CapsuleV1,
    evidence_sha256: String,
    rules: Rules,
}

pub(in crate::skill_transfer) fn build(
    parent: &CapsuleV1,
    evidence: &str,
    mode: Mode,
    rows: Vec<Row>,
) -> TransferResult<CapsuleV1> {
    let a = Artifact {
        schema: SCHEMA.into(),
        parent: parent.clone(),
        evidence_sha256: evidence.into(),
        rules: Rules { mode, rows },
    };
    let c = CapsuleV1::new(
        BACKEND,
        1,
        Some(parent.digest()?),
        evidence.into(),
        serde_json::to_vec(&a).map_err(|e| e.to_string())?,
    )?;
    load(&c)?;
    Ok(c)
}
pub(super) fn load(c: &CapsuleV1) -> TransferResult<TablePolicy> {
    let revision = c.digest()?;
    if c.backend != BACKEND || c.backend_version != 1 {
        return Err("unsupported probe backend".into());
    }
    let a: Artifact = serde_json::from_slice(&c.artifact).map_err(|e| e.to_string())?;
    if a.schema != SCHEMA
        || a.parent.backend != super::BACKEND
        || a.evidence_sha256 != c.corpus_sha256
        || a.rules.rows.len() > 96
        || serde_json::to_vec(&a).map_err(|e| e.to_string())? != c.artifact
    {
        return Err("invalid or noncanonical probe artifact".into());
    }
    let mut parent = super::load(&a.parent)?;
    if c.parent_sha256.as_deref() != Some(parent.revision.as_str()) {
        return Err("overlay parent digest mismatch".into());
    }
    let mut previous = None;
    for r in &a.rules.rows {
        let k = key(&r.observation, r.initial_primary_freshness);
        let all: BTreeSet<_> = r
            .resolution_configurations
            .iter()
            .chain(&r.efficiency_configurations)
            .chain(&r.neutral_configurations)
            .collect();
        let sorted =
            |v: &[String]| v.windows(2).all(|p| p[0] < p[1]) && v.iter().all(|id| valid_hash(id));
        if previous.is_some_and(|p| p >= k)
            || (a.rules.mode == Mode::ObservationOnly) != r.initial_primary_freshness.is_none()
            || r.observation.remaining_reads == 0
            || r.observation.pending_ms == 0
            || r.observation.freshness != Freshness::Stale
            || !r.observation.alternate_available
            || !r.observation.permits(r.baseline)
            || !r.observation.permits(r.alternative)
            || r.baseline == r.alternative
            || r.baseline == Intent::Stop
            || !matches!(r.alternative, Intent::Reobserve | Intent::AlternateCheck)
            || parent.propose(&r.observation) != r.baseline
            || (r.resolution_configurations.len() < 2 && r.efficiency_configurations.len() < 2)
            || all.len()
                != r.resolution_configurations.len()
                    + r.efficiency_configurations.len()
                    + r.neutral_configurations.len()
            || all.len() > 48
            || !sorted(&r.resolution_configurations)
            || !sorted(&r.efficiency_configurations)
            || !sorted(&r.neutral_configurations)
        {
            return Err("invalid probe row or support inventory".into());
        }
        previous = Some(k);
    }
    parent.probe = Some(a.rules);
    parent.revision = revision;
    Ok(parent)
}
