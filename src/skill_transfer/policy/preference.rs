//! Inactive, exact-observation preference overlay. This is a separate backend,
//! not imitation vote compression or a new training/admission authority.
use super::*;

pub(super) const BACKEND: &str = "recovery.preference";
const SCHEMA: &str = "reflexcore.transfer.recovery-preference.v1";
pub(in crate::skill_transfer) const MIN_CONFIGURATIONS: usize = 2;
const MAX_ROWS: usize = 192;
const MAX_CONFIGURATIONS: usize = 48;

pub(in crate::skill_transfer) fn key(o: &Observation) -> (u16, u32, u8) {
    // Includes all observation fields (context encodes state/freshness/alt).
    (context(o), o.pending_ms, o.remaining_reads)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Row {
    pub observation: Observation,
    pub baseline: Intent,
    pub alternative: Intent,
    pub resolution_configurations: Vec<String>,
    pub efficiency_configurations: Vec<String>,
    pub neutral_configurations: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    // Embed the exact bounded parent for standalone offline replay.
    // Nested preference parents are expressly rejected.
    parent: CapsuleV1,
    evidence_sha256: String,
    rows: Vec<Row>,
}

pub(in crate::skill_transfer) fn build(
    parent: &CapsuleV1,
    evidence_sha256: &str,
    rows: Vec<Row>,
) -> TransferResult<CapsuleV1> {
    let a = Artifact {
        schema: SCHEMA.into(),
        parent: parent.clone(),
        evidence_sha256: evidence_sha256.into(),
        rows,
    };
    let capsule = CapsuleV1::new(
        BACKEND,
        1,
        Some(parent.digest()?),
        evidence_sha256.into(),
        serde_json::to_vec(&a).map_err(|e| e.to_string())?,
    )?;
    load(&capsule)?;
    Ok(capsule)
}

pub(super) fn load(capsule: &CapsuleV1) -> TransferResult<TablePolicy> {
    let revision = capsule.digest()?;
    if capsule.backend != BACKEND || capsule.backend_version != 1 {
        return Err("unsupported preference backend".into());
    }
    let a: Artifact = serde_json::from_slice(&capsule.artifact).map_err(|e| e.to_string())?;
    if a.schema != SCHEMA
        || a.parent.backend != super::BACKEND
        || a.evidence_sha256 != capsule.corpus_sha256
        || a.rows.len() > MAX_ROWS
        || serde_json::to_vec(&a).map_err(|e| e.to_string())? != capsule.artifact
    {
        return Err("invalid or noncanonical preference artifact".into());
    }
    let mut parent = super::load(&a.parent)?;
    if capsule.parent_sha256.as_deref() != Some(parent.revision.as_str()) {
        return Err("overlay parent digest mismatch".into());
    }
    let mut last = None;
    for row in &a.rows {
        let k = key(&row.observation);
        let all: BTreeSet<_> = row
            .resolution_configurations
            .iter()
            .chain(&row.efficiency_configurations)
            .chain(&row.neutral_configurations)
            .collect();
        let sorted =
            |v: &[String]| v.windows(2).all(|p| p[0] < p[1]) && v.iter().all(|id| valid_hash(id));
        if last.is_some_and(|p| p >= k)
            || row.observation.remaining_reads == 0
            || !row.observation.permits(row.baseline)
            || !row.observation.permits(row.alternative)
            || row.baseline == Intent::Stop
            || row.alternative == Intent::Stop
            || row.baseline == row.alternative
            || parent.propose(&row.observation) != row.baseline
            || (row.resolution_configurations.len() < MIN_CONFIGURATIONS
                && row.efficiency_configurations.len() < MIN_CONFIGURATIONS)
            || all.len()
                != row.resolution_configurations.len()
                    + row.efficiency_configurations.len()
                    + row.neutral_configurations.len()
            || all.len() > MAX_CONFIGURATIONS
            || !sorted(&row.resolution_configurations)
            || !sorted(&row.efficiency_configurations)
            || !sorted(&row.neutral_configurations)
        {
            return Err("invalid preference row, parent guard or support inventory".into());
        }
        last = Some(k);
    }
    // Structural bounds and content identity only; these hashes are NOT
    // authentication of the experimental evidence or any grant to execute.
    parent.preferences = a.rows;
    parent.revision = revision;
    Ok(parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::fixtures::{run_episode, Domain, Split, TeacherPolicy};
    fn parent() -> CapsuleV1 {
        let corpus = CorpusV1::new(
            (0..16)
                .map(|i| run_episode(Domain::Source, Split::Train, i, &TeacherPolicy).unwrap())
                .collect(),
        )
        .unwrap();
        fit(None, &corpus).unwrap()
    }
    fn row(parent: &CapsuleV1) -> Row {
        let p = super::super::load(parent).unwrap();
        let observation = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Stale,
            pending_ms: 470,
            remaining_reads: 6,
            alternate_available: true,
        };
        let baseline = p.propose(&observation);
        let alternative = INTENTS
            .into_iter()
            .find(|&i| i != baseline && i != Intent::Stop && observation.permits(i))
            .unwrap();
        Row {
            observation,
            baseline,
            alternative,
            resolution_configurations: vec![],
            efficiency_configurations: vec!["a".repeat(64), "b".repeat(64)],
            neutral_configurations: vec![],
        }
    }
    #[test]
    fn artifact_rejects_bad_parent_duplicate_support_illegal_and_unordered_rows() {
        let p = parent();
        let e = "c".repeat(64);
        let r = row(&p);
        let capsule = build(&p, &e, vec![r.clone()]).unwrap();
        let mut wrong = capsule.clone();
        wrong.parent_sha256 = Some("d".repeat(64));
        assert!(load(&wrong).is_err());
        let mut wrong = capsule.clone();
        wrong.corpus_sha256 = "d".repeat(64);
        assert!(load(&wrong).is_err());
        assert!(build(&capsule, &e, vec![]).is_err());
        assert!(build(&p, &e, vec![r.clone(), r.clone()]).is_err());
        let mut bad = r.clone();
        bad.efficiency_configurations[1] = bad.efficiency_configurations[0].clone();
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.neutral_configurations
            .push(bad.efficiency_configurations[0].clone());
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.resolution_configurations
            .push(bad.efficiency_configurations.pop().unwrap());
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.alternative = Intent::Stop;
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.baseline = r.alternative;
        bad.alternative = r.baseline;
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.observation.remaining_reads = 0;
        assert!(build(&p, &e, vec![bad]).is_err());
        let mut bad = r.clone();
        bad.observation.pending_ms = MAX_PENDING_MS;
        bad.alternative = Intent::Wait;
        assert!(build(&p, &e, vec![bad]).is_err());
    }
}
