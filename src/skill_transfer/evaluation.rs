//! Fixed-budget, paired evaluation of the synthetic pending-effect research
//! skill. No live controller, automatic admission, or active model update.
mod acquisition;
pub(super) mod forks;
pub(super) mod journal;

use super::{
    capsule::CapsuleV1,
    contract::{canonical_digest, Decision, EpisodeV1, Outcome, TransferResult},
    corpus::CorpusV1,
    fixtures::{
        fixture_case_id, fixture_config_id, matches_fixture_case, run_episode, Domain, Split,
        TeacherPolicy,
    },
    policy::{compare_behavior, fit, load, BehaviorComparison, FixedPolicy, Policy},
};
use serde::Serialize;
use std::collections::BTreeSet;

const SOURCE_TRAIN: u16 = 48;
const TARGET_TRAIN: u16 = 16;
const HOLDOUT: u16 = 48;

#[derive(Debug, Serialize)]
struct Dataset {
    episodes: usize,
    decisions: usize,
    confirmed_without_intervention: usize,
    resolved_without_intervention: usize,
    families: usize,
    // Distinct parameterizations, not independent samples or trajectories.
    unique_configurations: usize,
    corpus_sha256: String,
}

impl Dataset {
    fn from_corpus(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
        revision: &str,
    ) -> TransferResult<Self> {
        let dataset = Self::from_validated_corpus(corpus, domain, split)?;
        verify_panel_identity(corpus, domain, split, revision)?;
        Ok(dataset)
    }

    fn from_validated_corpus(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
    ) -> TransferResult<Self> {
        let corpus_sha256 = corpus.digest()?;
        Ok(Self {
            episodes: corpus.episodes.len(),
            decisions: corpus.episodes.iter().map(|e| e.decisions.len()).sum(),
            confirmed_without_intervention: corpus
                .episodes
                .iter()
                .filter(|e| {
                    e.terminal == Outcome::Confirmed
                        && e.interventions == 0
                        && !e.decisions.is_empty()
                })
                .count(),
            resolved_without_intervention: corpus
                .episodes
                .iter()
                .filter(|e| {
                    matches!(e.terminal, Outcome::Confirmed | Outcome::Mismatch)
                        && e.interventions == 0
                        && !e.decisions.is_empty()
                })
                .count(),
            families: corpus
                .episodes
                .iter()
                .map(|e| &e.family)
                .collect::<BTreeSet<_>>()
                .len(),
            unique_configurations: (0..corpus.episodes.len())
                .map(|case| fixture_config_id(domain, split, case as u16))
                .collect::<BTreeSet<_>>()
                .len(),
            corpus_sha256,
        })
    }
}

#[derive(Debug, Serialize)]
struct Capsules {
    parent_sha256: String,
    scratch_sha256: String,
    adapted_sha256: String,
    parent_artifact_sha256: String,
    scratch_artifact_sha256: String,
    adapted_artifact_sha256: String,
    /// A link to the same parent that was evaluated frozen, not just a label.
    adapted_parent_sha256: String,
    adaptation_and_scratch_corpus_sha256: String,
}

#[derive(Clone, Debug, Serialize)]
struct CaseScore {
    case: usize,
    case_id: String,
    configuration_sha256: String,
    episode_id: String,
    effective_intent_trace_sha256: String,
    #[serde(skip)]
    trace: Option<Vec<Decision>>,
    outcome: Outcome,
    decisions: usize,
    interventions: u16,
}

impl CaseScore {
    fn trace(&self) -> TransferResult<&[Decision]> {
        self.trace
            .as_deref()
            .filter(|t| t.len() == self.decisions)
            .ok_or_else(|| "evaluation trace released or malformed".into())
    }
    fn autonomous_resolution(&self) -> bool {
        self.interventions == 0 && matches!(self.outcome, Outcome::Confirmed | Outcome::Mismatch)
    }
}

#[derive(Default, Debug, Serialize)]
struct Totals {
    starts: usize,
    confirmed: usize,
    mismatch: usize,
    unknown: usize,
    cancelled: usize,
    unavailable: usize,
    autonomous_resolutions: usize,
    intervened_starts: usize,
    interventions: usize,
    decisions: usize,
}

#[derive(Debug, Serialize)]
struct Arm {
    policy_sha256: String,
    corpus_sha256: String,
    totals: Totals,
    cases: Vec<CaseScore>,
}

impl Arm {
    fn release_traces(&mut self) {
        for c in &mut self.cases {
            c.trace = None;
        }
    }
    fn checked_traces(&self) -> TransferResult<Vec<&[Decision]>> {
        self.cases.iter().map(CaseScore::trace).collect()
    }
    fn from_corpus(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
        revision: &str,
    ) -> TransferResult<Self> {
        let ordinals: Vec<_> = (0..corpus.episodes.len() as u16).collect();
        Self::from_ordinals(corpus, domain, split, revision, &ordinals)
    }

    fn from_ordinals(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
        revision: &str,
        ordinals: &[u16],
    ) -> TransferResult<Self> {
        let corpus_sha256 = corpus.digest()?;
        Self::from_validated_digest(corpus, domain, split, revision, ordinals, corpus_sha256)
    }
    // Only the two constructors above/below can provide this digest: it is
    // freshly derived after full validation of this exact immutable borrow.
    fn from_validated_digest(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
        revision: &str,
        ordinals: &[u16],
        corpus_sha256: String,
    ) -> TransferResult<Self> {
        if ordinals.len() != corpus.episodes.len()
            || ordinals.windows(2).any(|p| p[0] >= p[1])
            || ordinals
                .iter()
                .zip(&corpus.episodes)
                .any(|(&case, e)| !matches_fixture_case(e, domain, split, case, revision))
        {
            return Err("unmatched explicit fixture identity or order".into());
        }
        let policy_sha256 = revision.to_owned();
        let mut totals = Totals::default();
        let mut cases = Vec::with_capacity(corpus.episodes.len());
        for (&ordinal, episode) in ordinals.iter().zip(&corpus.episodes) {
            let case = usize::from(ordinal);
            if episode.policy_sha256 != policy_sha256 {
                return Err("evaluation arm changed policy identity".into());
            }
            let (case_id, configuration_sha256) =
                super::fixtures::fixture_ids(domain, split, case as u16);
            let score = CaseScore {
                case,
                case_id,
                configuration_sha256,
                episode_id: episode.episode_id.clone(),
                effective_intent_trace_sha256: canonical_digest(
                    "reflexcore.transfer.fixture-effective-intents.v1",
                    &episode
                        .decisions
                        .iter()
                        .map(|d| (&d.observation, d.intent))
                        .collect::<Vec<_>>(),
                )?,
                trace: Some(episode.decisions.clone()),
                outcome: episode.terminal,
                decisions: episode.decisions.len(),
                interventions: episode.interventions,
            };
            totals.starts += 1;
            match score.outcome {
                Outcome::Confirmed => totals.confirmed += 1,
                Outcome::Mismatch => totals.mismatch += 1,
                Outcome::Unknown => totals.unknown += 1,
                Outcome::Cancelled => totals.cancelled += 1,
                Outcome::Unavailable => totals.unavailable += 1,
            }
            totals.autonomous_resolutions += usize::from(score.autonomous_resolution());
            totals.intervened_starts += usize::from(score.interventions > 0);
            totals.interventions += usize::from(score.interventions);
            totals.decisions += score.decisions;
            cases.push(score);
        }
        Ok(Self {
            policy_sha256,
            corpus_sha256,
            totals,
            cases,
        })
    }
    fn from_episodes(
        episodes: Vec<EpisodeV1>,
        domain: Domain,
        split: Split,
        revision: &str,
        ordinals: &[u16],
    ) -> TransferResult<Self> {
        Self::from_owned_episodes(episodes, domain, split, revision, ordinals).map(|(arm, _)| arm)
    }

    fn collect_ordinals(
        domain: Domain,
        split: Split,
        ordinals: &[u16],
        policy: &dyn Policy,
    ) -> TransferResult<Self> {
        let episodes = ordinals
            .iter()
            .map(|&ordinal| run_episode(domain, split, ordinal, policy))
            .collect::<TransferResult<Vec<_>>>()?;
        Self::from_episodes(episodes, domain, split, &policy.revision(), ordinals)
    }
    fn from_owned_episodes(
        episodes: Vec<EpisodeV1>,
        domain: Domain,
        split: Split,
        revision: &str,
        ordinals: &[u16],
    ) -> TransferResult<(Self, CorpusV1)> {
        let (corpus, sha) = CorpusV1::new_and_digest(episodes)?;
        let arm = Self::from_validated_digest(&corpus, domain, split, revision, ordinals, sha)?;
        Ok((arm, corpus))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TraceComparison {
    SameEffectiveTrace,
    DifferentIntentAtSameObservation,
    ObservationDivergedFirst,
    LengthDivergedFirst,
    NoDecisions,
    Intervened,
}

// Score only the first unequal effective intent on the same pre-observation.
// A later observation may already be a consequence of an earlier decision;
// it must not be counted as an independent counterfactual. The fixture
// records effective intents, not rejected raw proposals; intervention
// invalidates attribution, but all matched starts stay in the denominator.
fn compare_trace(a: &CaseScore, b: &CaseScore) -> TransferResult<TraceComparison> {
    let (left, right) = (a.trace()?, b.trace()?);
    if a.interventions != 0 || b.interventions != 0 {
        return Ok(TraceComparison::Intervened);
    }
    for (x, y) in left.iter().zip(right) {
        if x.observation != y.observation {
            return Ok(TraceComparison::ObservationDivergedFirst);
        }
        if x.intent != y.intent {
            return Ok(TraceComparison::DifferentIntentAtSameObservation);
        }
    }
    Ok(if left.len() != right.len() {
        TraceComparison::LengthDivergedFirst
    } else if left.is_empty() {
        TraceComparison::NoDecisions
    } else {
        TraceComparison::SameEffectiveTrace
    })
}

#[derive(Default, Debug, Serialize)]
struct Paired {
    starts: usize,
    resolution_wins: usize,
    resolution_losses: usize,
    resolution_ties: usize,
    confirmed_wins: usize,
    confirmed_losses: usize,
    confirmed_ties: usize,
    both_autonomously_resolved: usize,
    fewer_decisions_when_both_resolved: usize,
    more_decisions_when_both_resolved: usize,
    equal_decisions_when_both_resolved: usize,
    new_intervened_starts: usize,
    same_effective_trace: usize,
    different_intent_same_observation: usize,
    observation_diverged_first: usize,
    length_diverged_first: usize,
    no_decisions: usize,
    intervened_trace_pairs: usize,
}

fn paired(candidate: &Arm, baseline: &Arm) -> TransferResult<Paired> {
    if candidate.cases.len() != baseline.cases.len() {
        return Err("unmatched evaluation cases".into());
    }
    let mut p = Paired::default();
    for (a, b) in candidate.cases.iter().zip(&baseline.cases) {
        if a.case != b.case
            || a.case_id != b.case_id
            || a.configuration_sha256 != b.configuration_sha256
        {
            return Err("unmatched evaluation case order".into());
        }
        p.starts += 1;
        match compare_trace(a, b)? {
            TraceComparison::SameEffectiveTrace => p.same_effective_trace += 1,
            TraceComparison::DifferentIntentAtSameObservation => {
                p.different_intent_same_observation += 1
            }
            TraceComparison::ObservationDivergedFirst => p.observation_diverged_first += 1,
            TraceComparison::LengthDivergedFirst => p.length_diverged_first += 1,
            TraceComparison::NoDecisions => p.no_decisions += 1,
            TraceComparison::Intervened => p.intervened_trace_pairs += 1,
        }
        match (a.autonomous_resolution(), b.autonomous_resolution()) {
            (true, false) => p.resolution_wins += 1,
            (false, true) => p.resolution_losses += 1,
            (true, true) => {
                p.resolution_ties += 1;
                p.both_autonomously_resolved += 1;
                match a.decisions.cmp(&b.decisions) {
                    std::cmp::Ordering::Less => p.fewer_decisions_when_both_resolved += 1,
                    std::cmp::Ordering::Greater => p.more_decisions_when_both_resolved += 1,
                    std::cmp::Ordering::Equal => p.equal_decisions_when_both_resolved += 1,
                }
            }
            (false, false) => p.resolution_ties += 1,
        }
        match (
            a.outcome == Outcome::Confirmed,
            b.outcome == Outcome::Confirmed,
        ) {
            (true, false) => p.confirmed_wins += 1,
            (false, true) => p.confirmed_losses += 1,
            _ => p.confirmed_ties += 1,
        }
        p.new_intervened_starts += usize::from(a.interventions > 0 && b.interventions == 0);
    }
    Ok(p)
}

#[derive(Debug, Serialize)]
struct SetReport {
    frozen_teacher_corpus: Dataset,
    fixed: Arm,
    frozen_parent: Arm,
    target_only: Arm,
    adapted: Arm,
    teacher: Arm,
    adapted_vs_fixed: Paired,
    adapted_vs_parent: Paired,
    adapted_vs_target_only: Paired,
}

#[derive(Debug, Serialize)]
struct Gate {
    changed_artifact: bool,
    behavior_changed_on_partition: bool,
    target_choice_change_observed: bool,
    untouched_contexts_retained: bool,
    source_retained: bool,
    target_gain_over_scratch: bool,
    target_gain_over_frozen: bool,
    target_no_regression_vs_fixed: bool,
    adaptive_arms_no_interventions: bool,
}

impl Gate {
    fn passed(&self) -> bool {
        self.changed_artifact
            && self.behavior_changed_on_partition
            && self.target_choice_change_observed
            && self.untouched_contexts_retained
            && self.source_retained
            && self.target_gain_over_scratch
            && self.target_gain_over_frozen
            && self.target_no_regression_vs_fixed
            && self.adaptive_arms_no_interventions
    }
}

#[derive(Debug, Serialize)]
pub struct BenchmarkReport {
    schema: &'static str,
    scope: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    source_train: Dataset,
    target_train: Dataset,
    capsules: Capsules,
    behavior: BehaviorComparison,
    source: SetReport,
    target: SetReport,
    gates: Gate,
    acquired_target: acquisition::AcquisitionReport,
    forked_target: forks::ForkReport,
    preference_target: forks::preference::Report,
    probe_target: forks::probes::Report,
    admitted_training: super::policy::admission::Report,
    requalified_training: super::policy::admission::recipe::Report,
    journal_transfer: super::policy::admission::journal_transfer::Report,
}

fn validate_panel(
    corpus: &CorpusV1,
    domain: Domain,
    split: Split,
    revision: &str,
) -> TransferResult<()> {
    corpus.validate()?;
    verify_panel_identity(corpus, domain, split, revision)
}
fn verify_panel_identity(
    corpus: &CorpusV1,
    domain: Domain,
    split: Split,
    revision: &str,
) -> TransferResult<()> {
    if corpus
        .episodes
        .iter()
        .enumerate()
        .any(|(case, episode)| !matches_fixture_case(episode, domain, split, case as u16, revision))
    {
        return Err("unmatched frozen fixture identity or order".into());
    }
    Ok(())
}

fn collect(
    domain: Domain,
    split: Split,
    count: u16,
    policy: &dyn Policy,
) -> TransferResult<CorpusV1> {
    let episodes: Vec<EpisodeV1> = (0..count)
        .map(|case| run_episode(domain, split, case, policy))
        .collect::<TransferResult<_>>()?;
    CorpusV1::new(episodes)
}

fn ensure_disjoint(
    a: &CorpusV1,
    a_domain: Domain,
    b: &CorpusV1,
    b_domain: Domain,
) -> TransferResult<()> {
    let families: BTreeSet<_> = a.episodes.iter().map(|e| &e.family).collect();
    let configurations: BTreeSet<_> = (0..a.episodes.len())
        .map(|case| fixture_config_id(a_domain, Split::Train, case as u16))
        .collect();
    if b.episodes.iter().enumerate().any(|(case, e)| {
        families.contains(&e.family)
            || configurations.contains(&fixture_config_id(b_domain, Split::Holdout, case as u16))
    }) {
        return Err("training and evaluation scenario families or configurations overlap".into());
    }
    Ok(())
}

fn evaluate(domain: Domain, teacher: &CorpusV1, policy: &dyn Policy) -> TransferResult<Arm> {
    // Validate teacher provenance, then score each physically run candidate
    // against exactly the same frozen explicit ordinals.
    validate_panel(teacher, domain, Split::Holdout, &TeacherPolicy.revision())?;
    if usize::from(HOLDOUT) != teacher.episodes.len() {
        return Err("evaluation panel length changed".into());
    }
    let ordinals = (0..HOLDOUT).collect::<Vec<_>>();
    Arm::collect_ordinals(domain, Split::Holdout, &ordinals, policy)
}

fn evaluate_set(
    domain: Domain,
    teacher: &CorpusV1,
    parent: &dyn Policy,
    scratch: &dyn Policy,
    adapted: &dyn Policy,
) -> TransferResult<SetReport> {
    let fixed = evaluate(domain, teacher, &FixedPolicy)?;
    let frozen_parent = evaluate(domain, teacher, parent)?;
    let target_only = evaluate(domain, teacher, scratch)?;
    let adapted = evaluate(domain, teacher, adapted)?;
    Ok(SetReport {
        frozen_teacher_corpus: Dataset::from_corpus(
            teacher,
            domain,
            Split::Holdout,
            &TeacherPolicy.revision(),
        )?,
        teacher: Arm::from_corpus(teacher, domain, Split::Holdout, &TeacherPolicy.revision())?,
        adapted_vs_fixed: paired(&adapted, &fixed)?,
        adapted_vs_parent: paired(&adapted, &frozen_parent)?,
        adapted_vs_target_only: paired(&adapted, &target_only)?,
        fixed,
        frozen_parent,
        target_only,
        adapted,
    })
}

fn capsule_evidence(
    parent: &CapsuleV1,
    scratch: &CapsuleV1,
    adapted: &CapsuleV1,
    target: &Dataset,
) -> TransferResult<Capsules> {
    let parent_sha256 = parent.digest()?;
    if adapted.parent_sha256.as_deref() != Some(parent_sha256.as_str())
        || scratch.corpus_sha256 != target.corpus_sha256
        || adapted.corpus_sha256 != target.corpus_sha256
        || parent.parent_sha256.is_some()
        || scratch.parent_sha256.is_some()
    {
        return Err("transfer training provenance mismatch".into());
    }
    Ok(Capsules {
        parent_sha256: parent_sha256.clone(),
        scratch_sha256: scratch.digest()?,
        adapted_sha256: adapted.digest()?,
        parent_artifact_sha256: parent.artifact_sha256.clone(),
        scratch_artifact_sha256: scratch.artifact_sha256.clone(),
        adapted_artifact_sha256: adapted.artifact_sha256.clone(),
        adapted_parent_sha256: parent_sha256,
        adaptation_and_scratch_corpus_sha256: target.corpus_sha256.clone(),
    })
}

fn qualify(
    capsules: &Capsules,
    behavior: &BehaviorComparison,
    source_parent: &Paired,
    target_parent: &Paired,
    target_scratch: &Paired,
    target_fixed: &Paired,
    no_interventions: bool,
) -> Gate {
    Gate {
        changed_artifact: capsules.adapted_artifact_sha256 != capsules.parent_artifact_sha256,
        behavior_changed_on_partition: behavior.changed_classes > 0,
        target_choice_change_observed: target_parent.different_intent_same_observation > 0,
        untouched_contexts_retained: behavior.changed_untouched_classes == 0,
        source_retained: source_parent.resolution_losses == 0,
        target_gain_over_scratch: target_scratch.resolution_wins > target_scratch.resolution_losses,
        target_gain_over_frozen: target_parent.resolution_wins > target_parent.resolution_losses,
        target_no_regression_vs_fixed: target_fixed.resolution_wins
            >= target_fixed.resolution_losses,
        adaptive_arms_no_interventions: no_interventions,
    }
}

/// One fixed research study. All starts are charged; if a fixture fails to
/// produce its typed episode the entire benchmark returns an error, never a
/// silently reduced denominator. The gate measures effect *resolution*, not
/// whether the original effect occurred. Independently verified mismatch is
/// distinct from a confirmed effect and both differ from unknown.
pub fn benchmark() -> TransferResult<BenchmarkReport> {
    let source_batch = super::policy::admission::collect_teacher(
        Domain::Source,
        &(0..SOURCE_TRAIN).collect::<Vec<_>>(),
    )?;
    let target_batch = super::policy::admission::collect_teacher(
        Domain::Target,
        &(0..TARGET_TRAIN).collect::<Vec<_>>(),
    )?;
    let source_training = source_batch.raw().clone();
    let target_training = target_batch.raw().clone();
    let source_train = Dataset::from_corpus(
        &source_training,
        Domain::Source,
        Split::Train,
        &TeacherPolicy.revision(),
    )?;
    let target_train = Dataset::from_corpus(
        &target_training,
        Domain::Target,
        Split::Train,
        &TeacherPolicy.revision(),
    )?;
    let parent = fit(None, &source_training)?;
    let scratch = fit(None, &target_training)?;
    let adapted = fit(Some(&parent), &target_training)?;
    let (admitted_training, requalified_training, journal_transfer) =
        super::policy::admission::study(source_batch, target_batch, &parent, &scratch, &adapted)?;
    let prepared = acquisition::prepare(&parent, &target_training)?;
    let prepared_forks = forks::prepare(&parent)?;
    let prepared_preference = forks::preference::prepare(&prepared_forks, &parent)?;
    let prepared_probe = forks::probes::prepare(&prepared_forks, &parent)?;
    let source_holdout = collect(Domain::Source, Split::Holdout, HOLDOUT, &TeacherPolicy)?;
    let target_holdout = collect(Domain::Target, Split::Holdout, HOLDOUT, &TeacherPolicy)?;
    for (training, train_domain) in [
        (&source_training, Domain::Source),
        (&target_training, Domain::Target),
    ] {
        for (held, held_domain) in [
            (&source_holdout, Domain::Source),
            (&target_holdout, Domain::Target),
        ] {
            ensure_disjoint(training, train_domain, held, held_domain)?;
        }
    }

    if parent.corpus_sha256 != source_train.corpus_sha256 {
        return Err("source training provenance mismatch".into());
    }
    let capsules = capsule_evidence(&parent, &scratch, &adapted, &target_train)?;
    let parent_policy = load(&parent)?;
    let scratch_policy = load(&scratch)?;
    let adapted_policy = load(&adapted)?;
    let behavior = compare_behavior(&parent_policy, &adapted_policy, &target_training)?;
    let mut source = evaluate_set(
        Domain::Source,
        &source_holdout,
        &parent_policy,
        &scratch_policy,
        &adapted_policy,
    )?;
    let mut target = evaluate_set(
        Domain::Target,
        &target_holdout,
        &parent_policy,
        &scratch_policy,
        &adapted_policy,
    )?;
    let gates = qualify(
        &capsules,
        &behavior,
        &source.adapted_vs_parent,
        &target.adapted_vs_parent,
        &target.adapted_vs_target_only,
        &target.adapted_vs_fixed,
        source.adapted.totals.interventions == 0 && target.adapted.totals.interventions == 0,
    );
    let acquired_target = acquisition::study(
        prepared,
        &parent,
        &source_holdout,
        &target_holdout,
        &source,
        &target,
    )?;
    let preference_target =
        forks::preference::study(prepared_preference, &prepared_forks, &parent)?;
    let probe_target = forks::probes::study(prepared_probe, &parent)?;
    let forked_target = forks::study(
        prepared_forks,
        &parent,
        &source_holdout,
        &target_holdout,
        &source,
        &target,
    )?;
    for set in [&mut source, &mut target] {
        for arm in [
            &mut set.fixed,
            &mut set.frozen_parent,
            &mut set.target_only,
            &mut set.adapted,
            &mut set.teacher,
        ] {
            arm.release_traces();
        }
    }
    Ok(BenchmarkReport {
        schema: "reflexcore.transfer.benchmark.v17",
        scope: "synthetic owned fixtures; starts may repeat configurations and are not independent samples; no Game X observations, live inference, gameplay, or desktop authority",
        verdict: if gates.passed() { "fixture_transfer_signal" } else { "not_proven" },
        active_in_core: false,
        auto_approved: false,
        source_train, target_train, capsules, behavior, source, target, gates, acquired_target, forked_target, preference_target, probe_target, admitted_training, requalified_training, journal_transfer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_outcomes_and_lengths_can_hide_different_choices() {
        use super::super::contract::{sha256, Intent, Observation};
        struct Probe {
            read: Intent,
            revision: &'static str,
        }
        impl Policy for Probe {
            fn propose(&self, obs: &Observation) -> Intent {
                if obs.pending_ms < 2800 && obs.permits(Intent::Wait) {
                    Intent::Wait
                } else if obs.permits(self.read) {
                    self.read
                } else {
                    Intent::Stop
                }
            }
            fn revision(&self) -> String {
                sha256(self.revision.as_bytes())
            }
        }
        let a = Probe {
            read: Intent::Reobserve,
            revision: "probe-a",
        };
        let b = Probe {
            read: Intent::AlternateCheck,
            revision: "probe-b",
        };
        let alias = Probe {
            read: Intent::Reobserve,
            revision: "alias-different-metadata",
        };
        let arm = |policy: &dyn Policy| {
            let corpus = collect(Domain::Source, Split::Holdout, 8, policy).unwrap();
            Arm::from_corpus(&corpus, Domain::Source, Split::Holdout, &policy.revision()).unwrap()
        };
        let a = arm(&a);
        let b = arm(&b);
        let alias = arm(&alias);
        let x = &a.cases[7];
        let y = &b.cases[7];
        let z = &alias.cases[7];
        assert_eq!(x.outcome, Outcome::Confirmed);
        assert_eq!(x.outcome, y.outcome);
        assert_eq!(x.decisions, y.decisions);
        assert_eq!(x.interventions, 0);
        assert_eq!(y.interventions, 0);
        assert_eq!(
            compare_trace(x, y).unwrap(),
            TraceComparison::DifferentIntentAtSameObservation
        );
        assert_ne!(
            x.effective_intent_trace_sha256,
            y.effective_intent_trace_sha256
        );
        assert_ne!(x.episode_id, z.episode_id);
        assert_eq!(
            x.effective_intent_trace_sha256,
            z.effective_intent_trace_sha256
        );
        assert_eq!(
            compare_trace(x, z).unwrap(),
            TraceComparison::SameEffectiveTrace
        );
        // Classification is based on ordered pre-observations and effective
        // choices, not merely the trace hash or length. Negative controls use
        // copied scores only, never enter a benchmark corpus.
        let mut drift = x.clone();
        drift.trace.as_mut().unwrap()[0].observation.pending_ms += 1;
        assert_eq!(
            compare_trace(x, &drift).unwrap(),
            TraceComparison::ObservationDivergedFirst
        );
        let mut shorter = x.clone();
        shorter.trace.as_mut().unwrap().pop();
        shorter.decisions -= 1;
        assert_eq!(
            compare_trace(x, &shorter).unwrap(),
            TraceComparison::LengthDivergedFirst
        );
        let mut empty = x.clone();
        empty.trace.as_mut().unwrap().clear();
        empty.decisions = 0;
        assert_eq!(
            compare_trace(&empty, &empty).unwrap(),
            TraceComparison::NoDecisions
        );
        let mut intervened = y.clone();
        intervened.interventions = 1;
        assert_eq!(
            compare_trace(x, &intervened).unwrap(),
            TraceComparison::Intervened
        );
    }

    #[test]
    fn metadata_only_change_cannot_pass_behavior_gate() {
        let mut gate = Gate {
            changed_artifact: true,
            behavior_changed_on_partition: false,
            target_choice_change_observed: true,
            untouched_contexts_retained: true,
            source_retained: true,
            target_gain_over_scratch: true,
            target_gain_over_frozen: true,
            target_no_regression_vs_fixed: true,
            adaptive_arms_no_interventions: true,
        };
        assert!(!gate.passed(), "artifact bytes are not a learned behavior");
        gate.behavior_changed_on_partition = true;
        gate.target_choice_change_observed = false;
        assert!(
            !gate.passed(),
            "offline difference is not witnessed target behavior"
        );
        gate.target_choice_change_observed = true;
        gate.untouched_contexts_retained = false;
        assert!(!gate.passed(), "unrelated context regression must fail");
        gate.untouched_contexts_retained = true;
        assert!(gate.passed());
    }

    #[test]
    fn owned_arm_path_preserves_sparse_ordinals_and_rejects_mutation() {
        let domain = Domain::Source;
        let split = Split::Holdout;
        let ord = [48, 50, 55];
        let policy = TeacherPolicy;
        let revision = policy.revision();
        let episodes = ord
            .iter()
            .map(|&i| run_episode(domain, split, i, &policy).unwrap())
            .collect::<Vec<_>>();
        let corpus = CorpusV1::new(episodes.clone()).unwrap();
        let prior = Arm::from_ordinals(&corpus, domain, split, &revision, &ord).unwrap();
        let owned = Arm::from_episodes(episodes.clone(), domain, split, &revision, &ord).unwrap();
        assert_eq!(
            serde_json::to_vec(&prior).unwrap(),
            serde_json::to_vec(&owned).unwrap()
        );
        assert_eq!(
            prior.checked_traces().unwrap(),
            owned.checked_traces().unwrap()
        );
        assert!(
            Arm::from_episodes(episodes.clone(), domain, split, &revision, &[50, 48, 55]).is_err()
        );
        assert!(Arm::from_episodes(
            episodes.clone(),
            domain,
            split,
            &FixedPolicy.revision(),
            &ord
        )
        .is_err());
        let mut bad = episodes;
        bad[0].policy_sha256 = "not-a-revision".into();
        assert!(Arm::from_episodes(bad, domain, split, &revision, &ord).is_err());
    }

    #[test]
    fn same_family_reordering_cannot_pass_pair_validation() {
        let frozen = collect(Domain::Source, Split::Holdout, HOLDOUT, &TeacherPolicy).unwrap();
        let candidate = collect(Domain::Source, Split::Holdout, HOLDOUT, &FixedPolicy).unwrap();
        let revision = TeacherPolicy.revision();
        let other_revision = FixedPolicy.revision();
        let arm = Arm::from_corpus(&frozen, Domain::Source, Split::Holdout, &revision).unwrap();
        let valid =
            Arm::from_corpus(&candidate, Domain::Source, Split::Holdout, &other_revision).unwrap();
        assert_ne!(valid.cases[0].episode_id, arm.cases[0].episode_id);
        assert_eq!(valid.cases[0].case_id, arm.cases[0].case_id);
        assert!(paired(&valid, &arm).is_ok());
        let mut swapped = candidate.clone();
        swapped.episodes.swap(0, 8);
        assert_eq!(swapped.episodes[0].family, candidate.episodes[0].family);
        assert!(
            Arm::from_corpus(&swapped, Domain::Source, Split::Holdout, &other_revision).is_err()
        );
        let mut swapped_teacher = frozen.clone();
        swapped_teacher.episodes.swap(0, 8);
        assert!(
            Arm::from_corpus(&swapped_teacher, Domain::Source, Split::Holdout, &revision).is_err()
        );
        let mut transplanted = candidate.clone();
        transplanted.episodes[0].episode_id = frozen.episodes[0].episode_id.clone();
        assert!(Arm::from_corpus(
            &transplanted,
            Domain::Source,
            Split::Holdout,
            &other_revision
        )
        .is_err());
        let mut wrong_policy = candidate.clone();
        wrong_policy.episodes[0].policy_sha256 = revision.clone();
        assert!(Arm::from_corpus(
            &wrong_policy,
            Domain::Source,
            Split::Holdout,
            &other_revision
        )
        .is_err());
    }

    #[test]
    fn compacted_report_cannot_be_used_as_empty_or_intervened_evidence() {
        let c = collect(Domain::Source, Split::Holdout, 1, &TeacherPolicy).unwrap();
        let rev = TeacherPolicy.revision();
        let mut a = Arm::from_corpus(&c, Domain::Source, Split::Holdout, &rev).unwrap();
        let live = Arm::from_corpus(&c, Domain::Source, Split::Holdout, &rev).unwrap();
        let bytes = serde_json::to_vec(&a).unwrap();
        a.release_traces();
        assert_eq!(serde_json::to_vec(&a).unwrap(), bytes);
        assert!(paired(&a, &live).is_err());
        assert!(paired(&a, &a).is_err());
        let mut empty = live.cases[0].clone();
        empty.trace = Some(vec![]);
        empty.decisions = 0;
        assert_eq!(
            compare_trace(&empty, &empty).unwrap(),
            TraceComparison::NoDecisions
        );
        empty.trace = None;
        empty.interventions = 1;
        assert!(compare_trace(&empty, &empty).is_err());
    }
    #[test]
    fn different_domain_pairs_cannot_pass_validation() {
        let source = collect(Domain::Source, Split::Holdout, 1, &TeacherPolicy).unwrap();
        let target = collect(Domain::Target, Split::Holdout, 1, &TeacherPolicy).unwrap();
        let rev = TeacherPolicy.revision();
        let source = Arm::from_corpus(&source, Domain::Source, Split::Holdout, &rev).unwrap();
        let target = Arm::from_corpus(&target, Domain::Target, Split::Holdout, &rev).unwrap();
        assert!(paired(&source, &target).is_err());
    }
}
