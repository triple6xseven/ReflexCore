//! Learn an exact-observation preference from all sealed, single-step TRAIN
//! interventions, rather than imitating the selected trajectory's tail.
//! A candidate can repeat a correction, so paired rollout evaluation is
//! mandatory. No population inference, live data or automatic admission.
use super::*;
use crate::skill_transfer::policy::preference::{self as backend, Row, MIN_CONFIGURATIONS};
use std::collections::BTreeMap;

type Key = ((u16, u32, u8), usize, usize);
fn key(obs: &Observation, before: Intent, after: Intent) -> Key {
    let order = |intent| match intent {
        Intent::Wait => 0,
        Intent::Reobserve => 1,
        Intent::AlternateCheck => 2,
        Intent::Stop => 3,
    };
    (backend::key(obs), order(before), order(after))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Contrast {
    Resolution,
    Efficiency,
    Neutral,
    Adverse,
    Unresolved,
    Missing,
}
fn compare(base: &EpisodeV1, alternative: &EpisodeV1) -> TransferResult<Contrast> {
    match (eligible(base), eligible(alternative)) {
        (false, true) => Ok(Contrast::Resolution),
        (true, false) => Ok(Contrast::Adverse),
        (false, false) => Ok(Contrast::Unresolved),
        (true, true) => {
            if base.terminal != alternative.terminal {
                return Err("conflicting verified outcome in preference evidence".into());
            }
            let a = base.decisions.last().unwrap().next;
            let b = alternative.decisions.last().unwrap().next;
            if alternative.decisions.len() > base.decisions.len()
                || b.pending_ms > a.pending_ms
                || b.remaining_reads < a.remaining_reads
            {
                Ok(Contrast::Adverse)
            } else if alternative.decisions.len() < base.decisions.len() {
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
    index: usize,
    configuration_sha256: String,
    baseline_episode_id: String,
    alternative_episode_id: Option<String>,
    comparison: Contrast,
    // Same exact fork site: alternative must not be worse than any tested
    // sibling. This is separate from its comparison with the parent.
    sibling_veto: bool,
}

#[derive(Debug, Serialize)]
struct Audit {
    observation: Observation,
    baseline: Intent,
    alternative: Intent,
    evidence: Vec<Evidence>,
    resolution_configurations: Vec<String>,
    efficiency_configurations: Vec<String>,
    neutral_configurations: Vec<String>,
    blocked_configurations: Vec<String>,
    qualified: bool,
    selected: bool,
}
impl Audit {
    fn new(observation: Observation, baseline: Intent, alternative: Intent) -> Self {
        Self {
            observation,
            baseline,
            alternative,
            evidence: Vec::new(),
            resolution_configurations: Vec::new(),
            efficiency_configurations: Vec::new(),
            neutral_configurations: Vec::new(),
            blocked_configurations: Vec::new(),
            qualified: false,
            selected: false,
        }
    }
    fn reduce(&mut self) {
        let mut configs: BTreeMap<String, Vec<&Evidence>> = BTreeMap::new();
        for e in &self.evidence {
            configs
                .entry(e.configuration_sha256.clone())
                .or_default()
                .push(e);
        }
        for (id, entries) in configs {
            // Every visit in a config must support the same strict claim;
            // ties weaken that config to neutral, not extra votes.
            let bad = entries.iter().any(|e| {
                e.sibling_veto
                    || matches!(
                        e.comparison,
                        Contrast::Adverse | Contrast::Unresolved | Contrast::Missing
                    )
            });
            if bad {
                self.blocked_configurations.push(id);
            } else if entries.iter().all(|e| e.comparison == Contrast::Resolution) {
                self.resolution_configurations.push(id);
            } else if entries.iter().all(|e| e.comparison == Contrast::Efficiency) {
                self.efficiency_configurations.push(id);
            } else {
                self.neutral_configurations.push(id);
            }
        }
        self.qualified = self.blocked_configurations.is_empty()
            && (self.resolution_configurations.len() >= MIN_CONFIGURATIONS
                || self.efficiency_configurations.len() >= MIN_CONFIGURATIONS);
    }
}
fn infer(cases: &[CaseEvidence]) -> TransferResult<(Vec<Audit>, Vec<Row>)> {
    let mut groups = BTreeMap::new();
    let mut resolved_configs = BTreeMap::new();
    // Only the private, freshly sealed producer reaches this fitter. Never
    // deserialize arbitrary receipts as proof of a counterfactual.
    for c in cases {
        for e in std::iter::once(&c.baseline).chain(c.branches.iter().map(|b| &b.episode)) {
            if eligible(e)
                && resolved_configs
                    .insert(&c.configuration_sha256, e.terminal)
                    .is_some_and(|old| old != e.terminal)
            {
                return Err(
                    "conflicting independently resolved outcome across duplicate configurations"
                        .into(),
                );
            }
        }
        for b in &c.branches {
            let d = &c.baseline.decisions[b.spec.index];
            let k = key(&d.observation, d.intent, b.spec.alternative);
            groups
                .entry(k)
                .or_insert_with(|| Audit::new(d.observation, d.intent, b.spec.alternative));
        }
    }
    // Include ALL occurrences of an applicable key. A site omitted by the
    // acquisition budget is missing evidence, not a favourable tie.
    for c in cases {
        for (index, d) in c.baseline.decisions.iter().enumerate() {
            for alternative in ALTERNATIVES {
                if let Some(audit) = groups.get_mut(&key(&d.observation, d.intent, alternative)) {
                    let branch = c
                        .branches
                        .iter()
                        .find(|b| b.spec.index == index && b.spec.alternative == alternative);
                    let mut sibling_veto = false;
                    let comparison =
                        if let Some(b) = branch {
                            for sibling in c.branches.iter().filter(|s| {
                                s.spec.index == index && s.spec.alternative != alternative
                            }) {
                                if !eligible(&b.episode)
                                    || matches!(
                                        compare(&sibling.episode, &b.episode)?,
                                        Contrast::Adverse | Contrast::Unresolved
                                    )
                                {
                                    sibling_veto = true;
                                }
                            }
                            compare(&c.baseline, &b.episode)?
                        } else {
                            Contrast::Missing
                        };
                    audit.evidence.push(Evidence {
                        case: c.case,
                        index,
                        configuration_sha256: c.configuration_sha256.clone(),
                        baseline_episode_id: c.baseline.episode_id.clone(),
                        alternative_episode_id: branch.map(|b| b.episode.episode_id.clone()),
                        comparison,
                        sibling_veto,
                    });
                }
            }
        }
    }
    let mut audits: Vec<_> = groups.into_values().collect();
    let mut winners = BTreeMap::new();
    for a in &mut audits {
        a.reduce();
        if a.qualified {
            *winners
                .entry(backend::key(&a.observation))
                .or_insert(0usize) += 1;
        }
    }
    let mut rows = Vec::new();
    for a in &mut audits {
        if a.qualified && winners[&backend::key(&a.observation)] == 1 {
            a.selected = true;
            rows.push(Row {
                observation: a.observation,
                baseline: a.baseline,
                alternative: a.alternative,
                resolution_configurations: a.resolution_configurations.clone(),
                efficiency_configurations: a.efficiency_configurations.clone(),
                neutral_configurations: a.neutral_configurations.clone(),
            });
        }
    }
    Ok((audits, rows))
}

pub(in crate::skill_transfer::evaluation) struct Prepared {
    capsule: CapsuleV1,
    audits: Vec<Audit>,
    train_parent: Arm,
    train_candidate: Arm,
    train_comparison: Paired,
    rows: Vec<Row>,
}

pub(in crate::skill_transfer::evaluation) fn prepare(
    forks: &PreparedForks,
    parent: &CapsuleV1,
) -> TransferResult<Prepared> {
    if forks.capsules.parent_sha256 != parent.digest()?
        || forks.evidence_sha256
            != canonical_digest("reflexcore.transfer.fork-evidence.v1", &forks.cases)?
    {
        return Err("preference training evidence changed after acquisition".into());
    }
    let (audits, rows) = infer(&forks.cases)?;
    let capsule = backend::build(parent, &forks.evidence_sha256, rows.clone())?;
    let candidate = load(&capsule)?;
    let frozen = load(parent)?;
    let parent_corpus = CorpusV1::new(forks.cases.iter().map(|c| c.baseline.clone()).collect())?;
    let train_parent = Arm::from_corpus(
        &parent_corpus,
        Domain::Target,
        Split::Train,
        &frozen.revision(),
    )?;
    let candidate_corpus = collect(Domain::Target, Split::Train, TRAIN_CASES, &candidate)?;
    let train_candidate = Arm::from_corpus(
        &candidate_corpus,
        Domain::Target,
        Split::Train,
        &candidate.revision(),
    )?;
    let train_comparison = paired(&train_candidate, &train_parent)?;
    Ok(Prepared {
        capsule,
        audits,
        train_parent,
        train_candidate,
        train_comparison,
        rows,
    })
}

#[derive(Debug, Serialize)]
struct Cost {
    decisions: usize,
    charged_read_intents: usize,
    waits: usize,
    simulated_ms: u64,
}
fn cost(arm: &Arm) -> TransferResult<Cost> {
    let traces = arm.checked_traces()?;
    let ds = traces.iter().flat_map(|t| t.iter());
    Ok(Cost {
        decisions: arm.totals.decisions,
        charged_read_intents: ds
            .clone()
            .filter(|d| matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck))
            .count(),
        waits: ds.filter(|d| d.intent == Intent::Wait).count(),
        simulated_ms: traces
            .iter()
            .filter_map(|t| t.last())
            .map(|d| u64::from(d.next.pending_ms))
            .sum(),
    })
}

#[derive(Debug, Serialize)]
struct MatchedCost {
    same_verified_terminal_starts: usize,
    parent_decisions: usize,
    candidate_decisions: usize,
    parent_simulated_ms: u64,
    candidate_simulated_ms: u64,
    parent_charged_read_intents: usize,
    candidate_charged_read_intents: usize,
}
fn matched_cost(candidate: &Arm, parent: &Arm) -> TransferResult<MatchedCost> {
    paired(candidate, parent)?;
    let mut m = MatchedCost {
        same_verified_terminal_starts: 0,
        parent_decisions: 0,
        candidate_decisions: 0,
        parent_simulated_ms: 0,
        candidate_simulated_ms: 0,
        parent_charged_read_intents: 0,
        candidate_charged_read_intents: 0,
    };
    for (a, b) in candidate.cases.iter().zip(&parent.cases) {
        if a.autonomous_resolution() && b.autonomous_resolution() && a.outcome == b.outcome {
            m.same_verified_terminal_starts += 1;
            m.candidate_decisions += a.decisions;
            m.parent_decisions += b.decisions;
            m.candidate_simulated_ms += u64::from(
                a.trace()?
                    .last()
                    .ok_or("resolved case lacks decisions")?
                    .next
                    .pending_ms,
            );
            m.parent_simulated_ms += u64::from(
                b.trace()?
                    .last()
                    .ok_or("resolved case lacks decisions")?
                    .next
                    .pending_ms,
            );
            let reads = |c: &CaseScore| -> TransferResult<usize> {
                Ok(c.trace()?
                    .iter()
                    .filter(|d| matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck))
                    .count())
            };
            m.candidate_charged_read_intents += reads(a)?;
            m.parent_charged_read_intents += reads(b)?;
        }
    }
    Ok(m)
}

#[derive(Debug, Serialize)]
struct Panel {
    ordinals: Vec<u16>,
    manifest_sha256: String,
    frozen_parent: Arm,
    corrected: Arm,
    ordinary_fit: Arm,
    scratch_fit: Arm,
    baseline_only_fit: Arm,
    corrected_vs_parent: Paired,
    corrected_vs_ordinary: Paired,
    corrected_vs_scratch: Paired,
    corrected_vs_baseline_only: Paired,
    costs: BTreeMap<&'static str, Cost>,
    matched_cost_vs_parent: MatchedCost,
}

// Fixed new ordinals before any outcome: skip the exact duplicate no-effect
// family; these are unseen configurations of seven familiar holdout families,
// not unseen families or independent samples.
fn panel(domain: Domain, policies: [&dyn Policy; 5]) -> TransferResult<Panel> {
    let ordinals: Vec<_> = (48..96).filter(|c| c % 8 != 5).collect();
    let prior: BTreeSet<_> = [Split::Train, Split::Holdout]
        .into_iter()
        .flat_map(|split| (0..48).map(move |case| fixture_config_id(domain, split, case)))
        .collect();
    let configs: Vec<_> = ordinals
        .iter()
        .map(|&case| fixture_config_id(domain, Split::Holdout, case))
        .collect();
    if configs.iter().any(|id| prior.contains(id))
        || configs.iter().collect::<BTreeSet<_>>().len() != ordinals.len()
    {
        return Err(
            "new preference evaluation panel overlaps prior effective configurations".into(),
        );
    }
    let manifest_sha256 = canonical_digest(
        "reflexcore.transfer.preference-panel.v1",
        &ordinals
            .iter()
            .map(|&case| {
                (
                    case,
                    fixture_case_id(domain, Split::Holdout, case),
                    fixture_config_id(domain, Split::Holdout, case),
                )
            })
            .collect::<Vec<_>>(),
    )?;
    let mut arms = Vec::new();
    for p in policies {
        let corpus = CorpusV1::new(
            ordinals
                .iter()
                .map(|&case| run_episode(domain, Split::Holdout, case, p))
                .collect::<TransferResult<_>>()?,
        )?;
        arms.push(Arm::from_ordinals(
            &corpus,
            domain,
            Split::Holdout,
            &p.revision(),
            &ordinals,
        )?);
    }
    let costs = [
        "frozen_parent",
        "corrected",
        "ordinary_fit",
        "scratch_fit",
        "baseline_only_fit",
    ]
    .into_iter()
    .zip(arms.iter().map(cost))
    .map(|(name, result)| result.map(|c| (name, c)))
    .collect::<TransferResult<_>>()?;
    let [frozen_parent, corrected, ordinary_fit, scratch_fit, baseline_only_fit]: [Arm; 5] = arms
        .try_into()
        .map_err(|_| "missing preference comparison arm")?;
    let mut report = Panel {
        ordinals,
        manifest_sha256,
        matched_cost_vs_parent: matched_cost(&corrected, &frozen_parent)?,
        corrected_vs_parent: paired(&corrected, &frozen_parent)?,
        corrected_vs_ordinary: paired(&corrected, &ordinary_fit)?,
        corrected_vs_scratch: paired(&corrected, &scratch_fit)?,
        corrected_vs_baseline_only: paired(&corrected, &baseline_only_fit)?,
        frozen_parent,
        corrected,
        ordinary_fit,
        scratch_fit,
        baseline_only_fit,
        costs,
    };
    for arm in [
        &mut report.frozen_parent,
        &mut report.corrected,
        &mut report.ordinary_fit,
        &mut report.scratch_fit,
        &mut report.baseline_only_fit,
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
    evidence_sha256: String,
    charged_acquisition_starts: usize,
    additional_train_replay_starts: usize,
    prospective_evaluation_starts: usize,
    corrected_capsule_sha256: String,
    corrected_capsule: CapsuleV1,
    rows: Vec<Row>,
    audits: Vec<Audit>,
    train_parent: Arm,
    train_candidate: Arm,
    train_comparison: Paired,
    train_parent_cost: Cost,
    train_candidate_cost: Cost,
    train_matched_cost_vs_parent: MatchedCost,
    source: Panel,
    target: Panel,
}

pub(in crate::skill_transfer::evaluation) fn study(
    prepared: Prepared,
    forks: &PreparedForks,
    parent: &CapsuleV1,
) -> TransferResult<Report> {
    let Prepared {
        capsule,
        audits,
        train_parent,
        train_candidate,
        train_comparison,
        rows,
    } = prepared;
    if capsule.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
        || capsule.corpus_sha256 != forks.evidence_sha256
    {
        return Err("preference evaluation mixed frozen parent or evidence".into());
    }
    let frozen = load(parent)?;
    let candidate = load(&capsule)?;
    let imitation = load(&forks.adapted_capsule)?;
    let scratch = load(&forks.scratch_capsule)?;
    let baseline = load(&forks.baseline_only_capsule)?;
    let policies: [&dyn Policy; 5] = [&frozen, &candidate, &imitation, &scratch, &baseline];
    let source = panel(Domain::Source, policies)?;
    let target = panel(Domain::Target, policies)?;
    // A row learned and exercised on TRAIN does not establish transfer.
    // This is an outcome gate, not a resource-safety claim.
    // Require held-out matched changed choice, no lost resolution/confirmation
    // and strict resolution gain over all fixed controls for this verdict.
    let safe = |p: &Paired| {
        p.resolution_losses == 0 && p.confirmed_losses == 0 && p.new_intervened_starts == 0
    };
    let gain = |p: &Paired| safe(p) && p.resolution_wins > 0;
    let train_matched_cost_vs_parent = matched_cost(&train_candidate, &train_parent)?;
    let train_parent_cost = cost(&train_parent)?;
    let train_candidate_cost = cost(&train_candidate)?;
    let passed = !rows.is_empty()
        && safe(&train_comparison)
        && safe(&source.corrected_vs_parent)
        && target.corrected_vs_parent.different_intent_same_observation > 0
        && gain(&target.corrected_vs_parent)
        && gain(&target.corrected_vs_ordinary)
        && gain(&target.corrected_vs_scratch)
        && gain(&target.corrected_vs_baseline_only)
        && source.corrected.totals.interventions == 0
        && target.corrected.totals.interventions == 0;
    Ok(Report{schema:"reflexcore.transfer.preference-report.v1",
        scope:"owned deterministic fixtures; exact single-fork observation preferences; distinct configurations are not independent samples; scratch FIT shares parent-guided acquisition; capsule corpus_sha256 binds the sealed fork evidence, not an imitation corpus; no live Game X, activation or permission",
        protocol:"all TRAIN contrasts, same verified result and strictly fewer decisions without more simulated time or read consumption, or resolution gain; >=2 distinct supporting configurations of one kind, all covered sites, no adverse/censored/sibling veto, unique eligible alternative; replay complete candidate; freeze fresh 48..95 holdout ordinals excluding duplicate family 5 before outcomes; costs over all starts and same-verified-terminal pairs; elapsed is simulated time, charged read intents are not physical reads",
        verdict:if passed{"fixture_transfer_signal"}else{"not_proven"},active_in_core:false,auto_approved:false,
        evidence_sha256:forks.evidence_sha256.clone(),charged_acquisition_starts:forks.budget.charged_starts,
        additional_train_replay_starts:train_candidate.totals.starts,
        prospective_evaluation_starts:(source.ordinals.len()+target.ordinals.len())*5,
        corrected_capsule_sha256:capsule.digest()?,corrected_capsule:capsule,rows,audits,
        train_parent,train_candidate,train_comparison,train_parent_cost,train_candidate_cost,train_matched_cost_vs_parent,source,target})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn audit() -> Audit {
        Audit::new(
            Observation {
                state: crate::skill_transfer::contract::EffectState::Pending,
                freshness: crate::skill_transfer::contract::Freshness::Stale,
                pending_ms: 470,
                remaining_reads: 6,
                alternate_available: true,
            },
            Intent::AlternateCheck,
            Intent::Wait,
        )
    }
    fn e(id: &str, comparison: Contrast) -> Evidence {
        Evidence {
            case: 0,
            index: 0,
            configuration_sha256: id.into(),
            baseline_episode_id: "base".into(),
            alternative_episode_id: Some("branch".into()),
            comparison,
            sibling_veto: false,
        }
    }
    #[test]
    fn duplicate_configuration_cannot_create_support_and_conflicts_veto() {
        let mut a = audit();
        a.evidence = vec![e("a", Contrast::Efficiency), e("a", Contrast::Efficiency)];
        a.reduce();
        assert!(!a.qualified);
        assert_eq!(a.efficiency_configurations.len(), 1);
        let mut a = audit();
        a.evidence = vec![
            e("a", Contrast::Efficiency),
            e("b", Contrast::Efficiency),
            e("c", Contrast::Neutral),
        ];
        a.reduce();
        assert!(a.qualified);
        for bad in [Contrast::Adverse, Contrast::Unresolved, Contrast::Missing] {
            let mut a = audit();
            a.evidence = vec![
                e("a", Contrast::Efficiency),
                e("b", Contrast::Efficiency),
                e("a", bad),
            ];
            a.reduce();
            assert!(!a.qualified);
            assert_eq!(a.blocked_configurations, vec!["a"]);
        }
        let mut a = audit();
        let mut veto = e("c", Contrast::Efficiency);
        veto.sibling_veto = true;
        a.evidence = vec![
            e("a", Contrast::Efficiency),
            e("b", Contrast::Efficiency),
            veto,
        ];
        a.reduce();
        assert!(!a.qualified);
        let mut a = audit();
        a.evidence = vec![e("a", Contrast::Resolution), e("b", Contrast::Efficiency)];
        a.reduce();
        assert!(
            !a.qualified,
            "unrelated claims do not pool into a strict support threshold"
        );
    }
    #[test]
    fn real_training_prefers_only_supported_exact_observation_and_keeps_parent_elsewhere() {
        let source = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let parent = fit(None, &source).unwrap();
        let forks = super::super::prepare(&parent).unwrap();
        let prepared = prepare(&forks, &parent).unwrap();
        // This is the actual exact observation contrast, not a synthetic
        // demonstration vote. All 150 paid forks remain in the audit.
        let row = prepared
            .rows
            .iter()
            .find(|r| r.observation == audit().observation)
            .unwrap();
        assert_eq!(row.alternative, Intent::Wait);
        assert_eq!(row.efficiency_configurations.len(), 4);
        assert_eq!(row.neutral_configurations.len(), 2);
        let frozen = load(&parent).unwrap();
        let corrected = load(&prepared.capsule).unwrap();
        assert_eq!(frozen.propose(&row.observation), Intent::AlternateCheck);
        assert_eq!(corrected.propose(&row.observation), Intent::Wait);
        for obs in [
            Observation {
                remaining_reads: 7,
                ..row.observation
            },
            Observation {
                pending_ms: 471,
                ..row.observation
            },
            Observation {
                remaining_reads: 0,
                ..row.observation
            },
            Observation {
                alternate_available: false,
                ..row.observation
            },
        ] {
            assert_eq!(corrected.propose(&obs), frozen.propose(&obs));
        }
        assert_eq!(prepared.train_comparison.resolution_losses, 0);
        assert_eq!(prepared.train_comparison.confirmed_losses, 0);
        assert_eq!(
            prepared.capsule.digest().unwrap(),
            backend::build(&parent, &forks.evidence_sha256, prepared.rows)
                .unwrap()
                .digest()
                .unwrap()
        );
        assert!(
            fit(Some(&prepared.capsule), &source).is_err(),
            "no silent dropping of preference rules in imitation fit"
        );
    }
    #[test]
    fn explicit_ordinal_panel_rejects_repeated_reordered_and_wrong_case() {
        let episodes = CorpusV1::new(vec![
            run_episode(Domain::Source, Split::Holdout, 48, &FixedPolicy).unwrap(),
            run_episode(Domain::Source, Split::Holdout, 49, &FixedPolicy).unwrap(),
        ])
        .unwrap();
        let revision = FixedPolicy.revision();
        assert!(Arm::from_ordinals(
            &episodes,
            Domain::Source,
            Split::Holdout,
            &revision,
            &[48, 49]
        )
        .is_ok());
        for ids in [&[48, 48][..], &[49, 48], &[48, 50], &[48]] {
            assert!(
                Arm::from_ordinals(&episodes, Domain::Source, Split::Holdout, &revision, ids)
                    .is_err()
            );
        }
    }
}
