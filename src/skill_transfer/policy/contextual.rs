//! Experimental finite-class action preference. The statistical rule is
//! frozen before Journal evaluation. Imported evidence summary is structural,
//! not an attestation; this backend is inactive, read-only and bounded.
use super::*;

pub(super) const BACKEND: &str = "recovery.context-preference";
const SCHEMA: &str = "reflexcore.transfer.context-preference.v1";
const MIN_SUPPORT: usize = 3;
const MAX_ROWS: usize = 64;
const MAX_CONFIGS: usize = 24;

pub(in crate::skill_transfer) fn class(o: &Observation) -> u16 {
    let special = if o.pending_ms == MAX_PENDING_MS {
        2
    } else if (2000..3000).contains(&o.pending_ms) {
        1
    } else {
        0
    };
    context(o) * 3 + special
}
pub(super) fn observation_for_class(k: u16) -> Option<Observation> {
    if k / 3 >= CONTEXTS {
        return None;
    }
    let mut o = representative(k / 3);
    match k % 3 {
        1 => o.pending_ms = 2000,
        2 => o.pending_ms = MAX_PENDING_MS,
        _ => {}
    }
    (class(&o) == k).then_some(o)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Support {
    pub configuration_sha256: String,
    pub visits: u16,
    pub resolution_gain: bool,
    pub resolution_loss: bool,
    pub censored: bool,
    pub sibling_veto: bool,
    pub same_verified_terminal: bool,
    // Conservative per-config minima across every applicable fork site.
    // Units: saved decision steps, charged read intents, simulated ms.
    pub worst_savings: Option<[i32; 3]>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Row {
    pub class: u16,
    pub remaining_reads: Option<u8>,
    pub baseline: Intent,
    pub alternative: Intent,
    pub support: Vec<Support>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Qualification {
    Resolution,
    Efficiency,
}
pub(in crate::skill_transfer) fn qualifies(
    support: &[Support],
    fine: bool,
) -> Option<Qualification> {
    if support.is_empty()
        || support.len() > MAX_CONFIGS
        || support
            .windows(2)
            .any(|p| p[0].configuration_sha256 >= p[1].configuration_sha256)
        || support.iter().any(|s| {
            !valid_hash(&s.configuration_sha256)
                || s.visits == 0
                || s.visits > 256
                || s.resolution_loss
                || s.censored
                || s.sibling_veto
                || (!s.same_verified_terminal
                    && !s.resolution_gain
                    && !s.resolution_loss
                    && !s.censored)
                || (s.same_verified_terminal != (s.worst_savings.is_some()))
                || s.same_verified_terminal && (s.resolution_gain || s.censored)
                || s.worst_savings.is_some_and(|v| {
                    v[0].unsigned_abs() > 16
                        || v[1].unsigned_abs() > 32
                        || v[2].unsigned_abs() > 120_000
                })
        })
    {
        return None;
    }
    let minimum = if fine { 2 } else { MIN_SUPPORT };
    if support
        .iter()
        .filter(|s| s.resolution_gain && !s.censored)
        .count()
        >= minimum
    {
        return Some(Qualification::Resolution);
    }
    // Efficiency is allowed to trade a minority of slower configurations
    // for a net Pareto improvement, but never a lost verified resolution.
    // All configurations must have matched resolved terminal evidence;
    // censored runs do not supply artificially cheap cost observations.
    if !support.iter().all(|s| s.same_verified_terminal) {
        return None;
    }
    let mut total = [0i64; 3];
    let mut wins = 0usize;
    let mut regressions = 0usize;
    for s in support {
        let v = s.worst_savings?;
        if v.iter().any(|&x| x < 0) {
            regressions += 1;
        } else if v.iter().any(|&x| x > 0) {
            wins += 1;
        }
        for i in 0..3 {
            total[i] += i64::from(v[i]);
        }
    }
    let robust = support.iter().all(|s| {
        let v = s.worst_savings.unwrap_or([0; 3]);
        v[0] >= -1
            && v[1] >= -1
            && v[2] >= -620
            && (0..3).all(|i| total[i] - i64::from(v[i]) >= 0)
            && (0..3).any(|i| total[i] - i64::from(v[i]) > 0)
    });
    if wins >= minimum
        && wins > regressions
        && (if fine { regressions == 0 } else { robust })
        && total.iter().all(|&x| x >= 0)
        && total.iter().any(|&x| x > 0)
    {
        Some(Qualification::Efficiency)
    } else {
        None
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    parent: CapsuleV1,
    evidence_sha256: String,
    rows: Vec<Row>,
}
pub(in crate::skill_transfer) fn build(
    parent: &CapsuleV1,
    evidence: &str,
    rows: Vec<Row>,
) -> TransferResult<CapsuleV1> {
    let a = Artifact {
        schema: SCHEMA.into(),
        parent: parent.clone(),
        evidence_sha256: evidence.into(),
        rows,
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
        return Err("unsupported contextual preference backend".into());
    }
    let a: Artifact = serde_json::from_slice(&c.artifact).map_err(|e| e.to_string())?;
    if a.schema != SCHEMA
        || a.parent.backend != super::BACKEND
        || a.evidence_sha256 != c.corpus_sha256
        || a.rows.len() > MAX_ROWS
        || serde_json::to_vec(&a).map_err(|e| e.to_string())? != c.artifact
    {
        return Err("invalid or noncanonical contextual preference artifact".into());
    }
    let mut parent = super::load(&a.parent)?;
    if c.parent_sha256.as_deref() != Some(parent.revision.as_str()) {
        return Err("overlay parent digest mismatch".into());
    }
    let mut last = None;
    let mut coarse = BTreeSet::new();
    for r in &a.rows {
        let mut o = observation_for_class(r.class).ok_or("invalid contextual class")?;
        if let Some(reads) = r.remaining_reads {
            o.remaining_reads = reads;
        }
        let key = (r.class, r.remaining_reads);
        if last.is_some_and(|p| p >= key)
            || class(&o) != r.class
            || o.validate().is_err()
            || r.remaining_reads.is_some() && coarse.contains(&r.class)
            || o.remaining_reads == 0
            || !o.permits(r.baseline)
            || !o.permits(r.alternative)
            || r.baseline == r.alternative
            || r.baseline == Intent::Stop
            || r.alternative == Intent::Stop
            || parent.propose(&o) != r.baseline
            || qualifies(&r.support, r.remaining_reads.is_some()).is_none()
        {
            return Err("contextual preference lacks bounded compatible support".into());
        }
        if r.remaining_reads.is_none() {
            coarse.insert(r.class);
        }
        last = Some(key);
    }
    parent.contextual = a.rows;
    parent.revision = revision;
    Ok(parent)
}

#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct PreDeviationBehavior {
    pub partition_classes: usize,
    pub changed_classes: usize,
    pub changed_unsupported_classes: usize,
}
pub(in crate::skill_transfer) fn compare_before_deviation(
    parent: &TablePolicy,
    candidate: &TablePolicy,
) -> TransferResult<PreDeviationBehavior> {
    let mut r = PreDeviationBehavior {
        partition_classes: 0,
        changed_classes: 0,
        changed_unsupported_classes: 0,
    };
    for representative in behavior_observations() {
        for reads in 0..=super::super::contract::MAX_READS {
            let o = Observation {
                remaining_reads: reads,
                ..representative
            };
            if class(&o) != class(&representative) {
                continue;
            }
            r.partition_classes += 1;
            let old = parent.propose(&o);
            let new = candidate.propose_history(PolicyInput::new(&o, &[])?);
            if old != new {
                r.changed_classes += 1;
                if !o.permits(new)
                    || !candidate.contextual.iter().any(|row| {
                        row.class == class(&o)
                            && row.remaining_reads.is_none_or(|x| x == o.remaining_reads)
                            && row.baseline == old
                            && row.alternative == new
                    })
                {
                    r.changed_unsupported_classes += 1;
                }
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::{
        contract::Decision,
        fixtures::{run_episode, Domain, Split, TeacherPolicy},
    };
    fn support(c: char, v: [i32; 3]) -> Support {
        Support {
            configuration_sha256: c.to_string().repeat(64),
            visits: 1,
            resolution_gain: false,
            resolution_loss: false,
            censored: false,
            sibling_veto: false,
            same_verified_terminal: true,
            worst_savings: Some(v),
        }
    }
    #[test]
    fn robust_support_refinement_and_unresolved_veto() {
        let a = support('a', [1, 0, 100]);
        let b = support('b', [1, 0, 100]);
        let c = support('c', [1, 0, 100]);
        assert_eq!(
            qualifies(&[a.clone(), b.clone()], true),
            Some(Qualification::Efficiency)
        );
        assert_eq!(qualifies(&[a.clone(), b.clone()], false), None);
        assert_eq!(
            qualifies(&[a.clone(), b.clone(), c.clone()], false),
            Some(Qualification::Efficiency)
        );
        let mut dup = b.clone();
        dup.configuration_sha256 = a.configuration_sha256.clone();
        assert_eq!(qualifies(&[a.clone(), dup], true), None);
        let mut censored = c.clone();
        censored.censored = true;
        censored.same_verified_terminal = false;
        censored.worst_savings = None;
        assert_eq!(qualifies(&[a.clone(), b.clone(), censored], true), None);
        let mut loss = c.clone();
        loss.resolution_loss = true;
        loss.same_verified_terminal = false;
        loss.worst_savings = None;
        assert_eq!(qualifies(&[a.clone(), b.clone(), loss], true), None);
        let mut sibling = c.clone();
        sibling.sibling_veto = true;
        assert_eq!(qualifies(&[a.clone(), b.clone(), sibling], true), None);
        assert_eq!(qualifies(&[a, b, support('c', [-1, 0, -500])], true), None);
    }
    #[test]
    fn one_shot_and_refined_class_guards_survive_standalone_reload() {
        let corpus = CorpusV1::new(
            (0..16)
                .map(|i| run_episode(Domain::Source, Split::Train, i, &TeacherPolicy).unwrap())
                .collect(),
        )
        .unwrap();
        let parent = fit(None, &corpus).unwrap();
        let p = super::super::load(&parent).unwrap();
        let o = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: 6,
            alternate_available: true,
        };
        let base = p.propose(&o);
        let alternative = if base == Intent::Reobserve {
            Intent::AlternateCheck
        } else {
            Intent::Reobserve
        };
        let row = Row {
            class: class(&o),
            remaining_reads: None,
            baseline: base,
            alternative,
            support: vec![
                support('a', [1, 0, 100]),
                support('b', [1, 0, 100]),
                support('c', [1, 0, 100]),
            ],
        };
        let capsule = build(&parent, &"d".repeat(64), vec![row.clone()]).unwrap();
        let child = super::super::load(&capsule).unwrap();
        assert_eq!(
            child.propose(&o),
            base,
            "missing prefix must stay frozen parent"
        );
        assert_eq!(
            child.propose_history(PolicyInput::new(&o, &[]).unwrap()),
            alternative
        );
        let next = Observation {
            pending_ms: 180,
            remaining_reads: 5,
            ..o
        };
        let trace = vec![Decision {
            sequence: 1,
            observation: o,
            intent: alternative,
            next,
            finding: Outcome::Unknown,
        }];
        assert_eq!(class(&o), class(&next));
        assert_eq!(
            child.propose_history(PolicyInput::new(&next, &trace).unwrap()),
            p.propose(&next),
            "one deviation then frozen parent"
        );
        assert_eq!(
            child.propose_history(PolicyInput::new(&o, &[]).unwrap()),
            alternative,
            "no mutable cross-episode state"
        );
        let mut fine = row.clone();
        fine.remaining_reads = Some(6);
        fine.support.pop();
        assert!(
            build(&parent, &"d".repeat(64), vec![row, fine.clone()]).is_err(),
            "overlapping rows"
        );
        let capsule = build(&parent, &"d".repeat(64), vec![fine]).unwrap();
        let c = super::super::load(&capsule).unwrap();
        assert_eq!(
            c.propose_history(PolicyInput::new(&next, &[]).unwrap()),
            p.propose(&next),
            "exact read-budget guard"
        );
        assert_ne!(
            class(&Observation {
                pending_ms: 1999,
                ..o
            }),
            class(&Observation {
                pending_ms: 2000,
                ..o
            })
        );
        assert_ne!(
            class(&Observation {
                pending_ms: 8000,
                ..o
            }),
            class(&Observation {
                pending_ms: MAX_PENDING_MS,
                ..o
            })
        );
    }
}
