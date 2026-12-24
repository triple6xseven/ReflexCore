//! Fixed active-sensing protocol, with matched memoryless and history
//! continuations fitted on exactly the same executed TRAIN branches.
use super::*;
use crate::skill_transfer::policy::probe::{self as backend, Mode, Row};
use std::collections::BTreeMap;

const PROTOCOL:&str="alternate check then wait when legal; at immediate third decision compare every legal non-Stop read with frozen parent; no repeated root; history uses only initial primary freshness";
const MAX_NEW_STARTS: usize = 48 * (1 + 2);
#[derive(Debug, Serialize)]
struct Case {
    case: u16,
    configuration_sha256: String,
    probe_baseline: EpisodeV1,
    branches: Vec<BranchReceipt>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Contrast {
    Resolution,
    Efficiency,
    Neutral,
    Adverse,
    Unknown,
}
fn compare(a: &EpisodeV1, b: &EpisodeV1) -> TransferResult<Contrast> {
    match (eligible(a), eligible(b)) {
        (false, true) => Ok(Contrast::Resolution),
        (true, false) => Ok(Contrast::Adverse),
        (false, false) => Ok(Contrast::Unknown),
        (true, true) => {
            if a.terminal != b.terminal {
                return Err("conflicting verified probe outcomes".into());
            }
            let x = a.decisions.last().unwrap().next;
            let y = b.decisions.last().unwrap().next;
            if b.decisions.len() > a.decisions.len()
                || y.pending_ms > x.pending_ms
                || y.remaining_reads < x.remaining_reads
            {
                Ok(Contrast::Adverse)
            } else if b.decisions.len() < a.decisions.len()
                || y.pending_ms < x.pending_ms
                || y.remaining_reads > x.remaining_reads
            {
                Ok(Contrast::Efficiency)
            } else {
                Ok(Contrast::Neutral)
            }
        }
    }
}
#[derive(Debug, Serialize)]
struct Evidence {
    case: u16,
    configuration_sha256: String,
    comparison: Contrast,
    sibling_veto: bool,
}
#[derive(Debug, Serialize)]
struct Audit {
    row: Row,
    evidence: Vec<Evidence>,
    blocked_configurations: Vec<String>,
    qualified: bool,
    selected: bool,
}
fn infer(cases: &[Case], mode: Mode) -> TransferResult<(Vec<Audit>, Vec<Row>)> {
    let mut groups = BTreeMap::new();
    let mut config_outcomes = BTreeMap::new();
    for c in cases {
        for e in std::iter::once(&c.probe_baseline).chain(c.branches.iter().map(|b| &b.episode)) {
            if eligible(e)
                && config_outcomes
                    .insert(&c.configuration_sha256, e.terminal)
                    .is_some_and(|x| x != e.terminal)
            {
                return Err(
                    "conflicting verified outcomes across repeated probe configurations".into(),
                );
            }
        }
        let base = &c.probe_baseline;
        // All cases that reached the declared site were tested, including
        // unresolved and adverse outcomes. No hindsight selection of case.
        if !backend::ready(base.decisions.get(..2).unwrap_or(&[])) {
            continue;
        }
        let Some(d) = base.decisions.get(2) else {
            continue;
        };
        let f = if mode == Mode::InitialPrimaryFreshness {
            Some(base.decisions[0].observation.freshness)
        } else {
            None
        };
        for branch in &c.branches {
            let alternative = branch.spec.alternative;
            let order = if alternative == Intent::Reobserve {
                0
            } else {
                1
            };
            let k = (backend::key(&d.observation, f), order);
            let audit = groups.entry(k).or_insert_with(|| Audit {
                row: Row {
                    observation: d.observation,
                    initial_primary_freshness: f,
                    baseline: d.intent,
                    alternative,
                    resolution_configurations: vec![],
                    efficiency_configurations: vec![],
                    neutral_configurations: vec![],
                },
                evidence: vec![],
                blocked_configurations: vec![],
                qualified: false,
                selected: false,
            });
            if audit.row.baseline != d.intent {
                return Err("mixed probe baseline intent".into());
            }
            let mut sibling_veto = false;
            for sibling in c.branches.iter().filter(|s| s.spec != branch.spec) {
                if matches!(
                    compare(&sibling.episode, &branch.episode)?,
                    Contrast::Adverse | Contrast::Unknown
                ) {
                    sibling_veto = true;
                }
            }
            audit.evidence.push(Evidence {
                case: c.case,
                configuration_sha256: c.configuration_sha256.clone(),
                comparison: compare(base, &branch.episode)?,
                sibling_veto,
            });
        }
    }
    let mut audits: Vec<_> = groups.into_values().collect();
    let mut qualified = BTreeMap::new();
    for a in &mut audits {
        let mut configs: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for e in &a.evidence {
            configs
                .entry(e.configuration_sha256.clone())
                .or_default()
                .push(e);
        }
        for (id, es) in configs {
            if es.iter().any(|e| {
                e.sibling_veto || matches!(e.comparison, Contrast::Adverse | Contrast::Unknown)
            }) {
                a.blocked_configurations.push(id);
            } else if es.iter().all(|e| e.comparison == Contrast::Resolution) {
                a.row.resolution_configurations.push(id);
            } else if es.iter().all(|e| e.comparison == Contrast::Efficiency) {
                a.row.efficiency_configurations.push(id);
            } else {
                a.row.neutral_configurations.push(id);
            }
        }
        a.qualified = a.blocked_configurations.is_empty()
            && (a.row.resolution_configurations.len() >= 2
                || a.row.efficiency_configurations.len() >= 2);
        if a.qualified {
            *qualified
                .entry(backend::key(
                    &a.row.observation,
                    a.row.initial_primary_freshness,
                ))
                .or_insert(0usize) += 1;
        }
    }
    let mut rows = vec![];
    for a in &mut audits {
        if a.qualified
            && qualified[&backend::key(&a.row.observation, a.row.initial_primary_freshness)] == 1
        {
            a.selected = true;
            rows.push(a.row.clone());
        }
    }
    Ok((audits, rows))
}

#[derive(Debug, Serialize)]
struct AliasAudit {
    current_keys: usize,
    complete_prefix_keys: usize,
    pareto_conflicting_current_keys: usize,
    pareto_conflicting_prefix_keys: usize,
}
fn aliases(forks: &PreparedForks) -> TransferResult<AliasAudit> {
    let mut current: BTreeMap<_, Vec<Contrast>> = BTreeMap::new();
    let mut history: BTreeMap<_, Vec<Contrast>> = BTreeMap::new();
    for c in &forks.cases {
        for b in &c.branches {
            let d = &c.baseline.decisions[b.spec.index];
            let key = canonical_digest(
                "reflexcore.transfer.alias-current.v1",
                &(d.observation, d.intent, b.spec.alternative),
            )?;
            let h = canonical_digest(
                "reflexcore.transfer.alias-prefix.v1",
                &(&key, &c.baseline.decisions[..b.spec.index]),
            )?;
            let contrast = compare(&c.baseline, &b.episode)?;
            current.entry(key).or_default().push(contrast);
            history.entry(h).or_default().push(contrast);
        }
    }
    let conflicts = |v: &Vec<Contrast>| {
        v.contains(&Contrast::Adverse)
            && (v.contains(&Contrast::Efficiency) || v.contains(&Contrast::Resolution))
    };
    Ok(AliasAudit {
        current_keys: current.len(),
        complete_prefix_keys: history.len(),
        pareto_conflicting_current_keys: current.values().filter(|v| conflicts(v)).count(),
        pareto_conflicting_prefix_keys: history.values().filter(|v| conflicts(v)).count(),
    })
}
pub(in crate::skill_transfer::evaluation) struct Prepared {
    alias: AliasAudit,
    cases: Vec<Case>,
    evidence_sha256: String,
    baseline: CapsuleV1,
    memoryless: CapsuleV1,
    history: CapsuleV1,
    memoryless_audit: Vec<Audit>,
    history_audit: Vec<Audit>,
    charged_starts: usize,
    charged_decisions: usize,
    train_parent: Arm,
}
pub(in crate::skill_transfer::evaluation) fn prepare(
    forks: &PreparedForks,
    parent: &CapsuleV1,
) -> TransferResult<Prepared> {
    if forks.capsules.parent_sha256 != parent.digest()?
        || forks.evidence_sha256
            != canonical_digest("reflexcore.transfer.fork-evidence.v1", &forks.cases)?
    {
        return Err("probe study received mismatched sealed fork evidence".into());
    }
    let alias = aliases(forks)?;
    let train_parent = Arm::from_corpus(
        &CorpusV1::new(forks.cases.iter().map(|c| c.baseline.clone()).collect())?,
        Domain::Target,
        Split::Train,
        &parent.digest()?,
    )?;
    // The control policy is frozen before collecting any new outcome.
    let protocol_digest = canonical_digest(
        "reflexcore.transfer.probe-protocol.v1",
        &(PROTOCOL, parent.digest()?),
    )?;
    let baseline = backend::build(parent, &protocol_digest, Mode::ObservationOnly, vec![])?;
    let frozen = load(&baseline)?;
    let mut cases = Vec::new();
    let mut charged_starts = 0usize;
    let mut charged_decisions = 0usize;
    for case in 0..TRAIN_CASES {
        let base = run_episode(Domain::Target, Split::Train, case, &frozen)?;
        validate_base(&frozen, case, &base)?;
        let mut branches = vec![];
        if backend::ready(base.decisions.get(..2).unwrap_or(&[])) {
            if let Some(d) = base.decisions.get(2) {
                if d.intent != Intent::Stop {
                    for alternative in [Intent::Reobserve, Intent::AlternateCheck] {
                        if alternative != d.intent && d.observation.permits(alternative) {
                            branches.push(run_fork(
                                &frozen,
                                case,
                                &base,
                                ForkSpec {
                                    index: 2,
                                    alternative,
                                },
                            )?);
                        }
                    }
                }
            }
        }
        charged_starts += 1 + branches.len();
        charged_decisions += base.decisions.len()
            + branches
                .iter()
                .map(|b| b.episode.decisions.len())
                .sum::<usize>();
        cases.push(Case {
            case,
            configuration_sha256: fixture_config_id(Domain::Target, Split::Train, case),
            probe_baseline: base,
            branches,
        });
    }
    if charged_starts > MAX_NEW_STARTS {
        return Err("probe study exceeded fixed reset budget".into());
    }
    let evidence_sha256 = canonical_digest(
        "reflexcore.transfer.probe-evidence.v1",
        &(protocol_digest, &cases),
    )?;
    let (memoryless_audit, memoryless_rows) = infer(&cases, Mode::ObservationOnly)?;
    let (history_audit, history_rows) = infer(&cases, Mode::InitialPrimaryFreshness)?;
    let memoryless = backend::build(
        parent,
        &evidence_sha256,
        Mode::ObservationOnly,
        memoryless_rows,
    )?;
    let history = backend::build(
        parent,
        &evidence_sha256,
        Mode::InitialPrimaryFreshness,
        history_rows,
    )?;
    Ok(Prepared {
        alias,
        cases,
        evidence_sha256,
        baseline,
        memoryless,
        history,
        memoryless_audit,
        history_audit,
        charged_starts,
        charged_decisions,
        train_parent,
    })
}

#[derive(Debug, Serialize)]
struct Panel {
    ordinals: Vec<u16>,
    parent: Arm,
    probe_only: Arm,
    memoryless: Arm,
    history: Arm,
    history_vs_parent: Paired,
    history_vs_probe_only: Paired,
    history_vs_memoryless: Paired,
    history_cost: Cost,
    parent_cost: Cost,
    probe_cost: Cost,
    memoryless_cost: Cost,
}
#[derive(Debug, Serialize)]
struct Cost {
    decisions: usize,
    charged_reads: usize,
    simulated_ms: u64,
}
fn cost(a: &Arm) -> TransferResult<Cost> {
    let traces = a.checked_traces()?;
    Ok(Cost {
        decisions: a.totals.decisions,
        charged_reads: traces
            .iter()
            .flat_map(|t| t.iter())
            .filter(|d| matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck))
            .count(),
        simulated_ms: traces
            .iter()
            .filter_map(|t| t.last())
            .map(|d| u64::from(d.next.pending_ms))
            .sum(),
    })
}
fn panel(
    domain: Domain,
    split: Split,
    ordinals: Vec<u16>,
    policies: [&dyn Policy; 4],
) -> TransferResult<Panel> {
    if split == Split::Holdout {
        let old: BTreeSet<_> = (0..96)
            .map(|i| fixture_config_id(domain, Split::Holdout, i))
            .chain((0..48).map(|i| fixture_config_id(domain, Split::Train, i)))
            .collect();
        let new: BTreeSet<_> = ordinals
            .iter()
            .map(|&i| fixture_config_id(domain, split, i))
            .collect();
        if new.len() != ordinals.len() || !old.is_disjoint(&new) {
            return Err("probe holdout overlaps prior configurations".into());
        }
    }
    let arms = policies
        .into_iter()
        .map(|p| collect_arm(domain, split, &ordinals, p))
        .collect::<TransferResult<Vec<_>>>()?;
    let arms: [Arm; 4] = arms.try_into().map_err(|_| "missing probe arms")?;
    panel_from_arms(ordinals, arms)
}
fn collect_arm(
    domain: Domain,
    split: Split,
    ordinals: &[u16],
    p: &dyn Policy,
) -> TransferResult<Arm> {
    let corpus = CorpusV1::new(
        ordinals
            .iter()
            .map(|&case| run_episode(domain, split, case, p))
            .collect::<TransferResult<_>>()?,
    )?;
    Arm::from_ordinals(&corpus, domain, split, &p.revision(), ordinals)
}
fn panel_from_arms(
    ordinals: Vec<u16>,
    [parent, probe_only, memoryless, history]: [Arm; 4],
) -> TransferResult<Panel> {
    let mut report = Panel {
        ordinals,
        history_vs_parent: paired(&history, &parent)?,
        history_vs_probe_only: paired(&history, &probe_only)?,
        history_vs_memoryless: paired(&history, &memoryless)?,
        history_cost: cost(&history)?,
        parent_cost: cost(&parent)?,
        probe_cost: cost(&probe_only)?,
        memoryless_cost: cost(&memoryless)?,
        parent,
        probe_only,
        memoryless,
        history,
    };
    for arm in [
        &mut report.parent,
        &mut report.probe_only,
        &mut report.memoryless,
        &mut report.history,
    ] {
        arm.release_traces();
    }
    Ok(report)
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer::evaluation) struct Report {
    schema: &'static str,
    scope: &'static str,
    protocol: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    alias: AliasAudit,
    charged_starts: usize,
    max_charged_starts: usize,
    charged_decisions: usize,
    reused_train_baseline_starts: usize,
    train_replay_starts: usize,
    holdout_starts: usize,
    evidence_sha256: String,
    cases: Vec<Case>,
    memoryless_audit: Vec<Audit>,
    history_audit: Vec<Audit>,
    baseline: CapsuleV1,
    memoryless: CapsuleV1,
    history: CapsuleV1,
    train: Panel,
    source: Panel,
    target: Panel,
}
pub(in crate::skill_transfer::evaluation) fn study(
    prepared: Prepared,
    parent: &CapsuleV1,
) -> TransferResult<Report> {
    let Prepared {
        alias,
        cases,
        evidence_sha256,
        baseline,
        memoryless,
        history,
        memoryless_audit,
        history_audit,
        charged_starts,
        charged_decisions,
        train_parent,
    } = prepared;
    for c in [&baseline, &memoryless, &history] {
        if c.parent_sha256.as_deref() != Some(parent.digest()?.as_str()) {
            return Err("probe evaluation parent mismatch".into());
        }
    }
    let protocol_digest = canonical_digest(
        "reflexcore.transfer.probe-protocol.v1",
        &(PROTOCOL, parent.digest()?),
    )?;
    if baseline.corpus_sha256 != protocol_digest
        || evidence_sha256
            != canonical_digest(
                "reflexcore.transfer.probe-evidence.v1",
                &(protocol_digest, &cases),
            )?
    {
        return Err("probe study evidence or fixed protocol changed after acquisition".into());
    }
    if memoryless.corpus_sha256 != evidence_sha256
        || history.corpus_sha256 != evidence_sha256
        || train_parent.policy_sha256 != parent.digest()?
    {
        return Err("probe evaluation evidence mismatch".into());
    }
    let p = load(parent)?;
    let b = load(&baseline)?;
    let m = load(&memoryless)?;
    let h = load(&history)?;
    let policies: [&dyn Policy; 4] = [&p, &b, &m, &h];
    // Freeze candidate identities and the two panels before collecting outcomes.
    let ordinals: Vec<_> = (96..144).filter(|c| c % 8 != 5).collect();
    let train_ordinals: Vec<_> = (0..TRAIN_CASES).collect();
    let probe_corpus = CorpusV1::new(cases.iter().map(|c| c.probe_baseline.clone()).collect())?;
    let train_probe = Arm::from_ordinals(
        &probe_corpus,
        Domain::Target,
        Split::Train,
        &b.revision(),
        &train_ordinals,
    )?;
    let train_memoryless = collect_arm(Domain::Target, Split::Train, &train_ordinals, &m)?;
    let train_history = collect_arm(Domain::Target, Split::Train, &train_ordinals, &h)?;
    let train = panel_from_arms(
        train_ordinals,
        [train_parent, train_probe, train_memoryless, train_history],
    )?;
    let source = panel(Domain::Source, Split::Holdout, ordinals.clone(), policies)?;
    let target = panel(Domain::Target, Split::Holdout, ordinals, policies)?;
    let safe = |p: &Paired| {
        p.resolution_losses == 0 && p.confirmed_losses == 0 && p.new_intervened_starts == 0
    };
    let gain = |p: &Paired| safe(p) && p.resolution_wins > 0;
    let passed = history_audit.iter().any(|a| a.selected)
        && target
            .history_vs_memoryless
            .different_intent_same_observation
            > 0
        && safe(&source.history_vs_parent)
        && safe(&train.history_vs_parent)
        && gain(&target.history_vs_parent)
        && gain(&target.history_vs_probe_only)
        && gain(&target.history_vs_memoryless)
        && source.history.totals.interventions == 0
        && target.history.totals.interventions == 0;
    Ok(Report{schema:"reflexcore.transfer.probe-report.v1",scope:"owned fixtures only; fixed speculative read protocol, candidate inactive; primary freshness is observed history, not hidden scenario; alias keys include current observation, baseline and alternate intent; memoryless refers to the third decision only; costs count charged read intents and simulated milliseconds; efficiency measured separately; probe-only corpus digest identifies protocol, learned capsules bind sealed probe evidence; no authority or live game",protocol:PROTOCOL,
        verdict:if passed{"fixture_transfer_signal"}else{"not_proven"},active_in_core:false,auto_approved:false,
        alias,charged_starts,max_charged_starts:MAX_NEW_STARTS,charged_decisions,reused_train_baseline_starts:train.ordinals.len()*2,train_replay_starts:train.ordinals.len()*2,
        holdout_starts:(source.ordinals.len()+target.ordinals.len())*4,evidence_sha256,cases,memoryless_audit,history_audit,
        baseline,memoryless,history,train,source,target})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_probe_splits_visible_history_but_does_not_remove_hidden_timing_conflict() {
        let corpus = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let parent = fit(None, &corpus).unwrap();
        let forks = super::super::prepare(&parent).unwrap();
        let p = prepare(&forks, &parent).unwrap();
        assert_eq!(p.alias.current_keys, 25);
        assert_eq!(p.alias.complete_prefix_keys, 25);
        assert_eq!(
            p.alias.pareto_conflicting_current_keys,
            p.alias.pareto_conflicting_prefix_keys
        );
        assert_eq!(p.charged_starts, 78);
        let at = |case: usize| &p.cases[case].probe_baseline.decisions[2].observation;
        assert_eq!(at(2), at(4));
        assert_eq!(at(4), at(12));
        let base = |case: usize| &p.cases[case].probe_baseline;
        assert_ne!(
            base(2).decisions[0].observation.freshness,
            base(4).decisions[0].observation.freshness
        );
        assert_eq!(base(4).decisions[..2], base(12).decisions[..2]);
        let contrast =
            |case: usize| compare(base(case), &p.cases[case].branches[0].episode).unwrap();
        assert_eq!(contrast(4), Contrast::Efficiency);
        assert_eq!(contrast(12), Contrast::Adverse);
        assert!(p.history_audit.iter().all(|a| !a.selected));
        assert!(p.memoryless_audit.iter().all(|a| !a.selected));
        // Structural positive control only: a hand-built test row with
        // synthetic digests must match only the explicit history, not current
        // observation. It is not a fitted/evidence-qualified candidate.
        let row = Row {
            observation: *at(4),
            initial_primary_freshness: Some(base(4).decisions[0].observation.freshness),
            baseline: base(4).decisions[2].intent,
            alternative: Intent::Reobserve,
            resolution_configurations: vec![],
            efficiency_configurations: vec!["a".repeat(64), "b".repeat(64)],
            neutral_configurations: vec![],
        };
        let test_capsule = backend::build(
            &parent,
            &"c".repeat(64),
            Mode::InitialPrimaryFreshness,
            vec![row.clone()],
        )
        .unwrap();
        let loaded = load(&test_capsule).unwrap();
        let propose = |case: usize| {
            loaded.propose_history(PolicyInput::new(at(case), &base(case).decisions[..2]).unwrap())
        };
        assert_eq!(propose(4), Intent::Reobserve);
        assert_eq!(propose(2), row.baseline);
        assert_eq!(
            propose(4),
            Intent::Reobserve,
            "no state retained from another episode"
        );
        assert_eq!(
            loaded.propose(at(4)),
            row.baseline,
            "omitted history must not arm probe"
        );
        let mut tampered = base(4).decisions[..2].to_vec();
        tampered[1].sequence += 1;
        assert!(PolicyInput::new(at(4), &tampered).is_err());
        assert!(
            PolicyInput::new(at(4), &base(4).decisions).is_err(),
            "no terminal or future history"
        );
        let bad = Observation {
            pending_ms: at(4).pending_ms + 1,
            ..*at(4)
        };
        assert!(PolicyInput::new(&bad, &base(4).decisions[..2]).is_err());
        let mut invalid = row.clone();
        invalid.efficiency_configurations[1] = invalid.efficiency_configurations[0].clone();
        assert!(backend::build(
            &parent,
            &"c".repeat(64),
            Mode::InitialPrimaryFreshness,
            vec![invalid]
        )
        .is_err());
        assert!(
            backend::build(&parent, &"c".repeat(64), Mode::ObservationOnly, vec![row]).is_err()
        );
        assert!(backend::build(
            &test_capsule,
            &"c".repeat(64),
            Mode::ObservationOnly,
            vec![]
        )
        .is_err());
    }
}
