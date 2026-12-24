//! Fixed-budget, paired evaluation of the synthetic pending-effect research
//! skill. No live controller, automatic admission, or active model update.
use super::{
    contract::{EpisodeV1, Outcome, TransferResult},
    corpus::CorpusV1,
    fixtures::{
        fixture_case_id, fixture_config_id, matches_fixture_case, run_episode, Domain, Split,
        TeacherPolicy,
    },
    policy::{fit, load, FixedPolicy, Policy},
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
        validate_panel(corpus, domain, split, revision)?;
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
            corpus_sha256: corpus.digest()?,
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

#[derive(Debug, Serialize)]
struct CaseScore {
    case: usize,
    case_id: String,
    configuration_sha256: String,
    episode_id: String,
    outcome: Outcome,
    decisions: usize,
    interventions: u16,
}

impl CaseScore {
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
    fn from_corpus(
        corpus: &CorpusV1,
        domain: Domain,
        split: Split,
        revision: &str,
    ) -> TransferResult<Self> {
        validate_panel(corpus, domain, split, revision)?;
        let corpus_sha256 = corpus.digest()?;
        let policy_sha256 = revision.to_owned();
        let mut totals = Totals::default();
        let mut cases = Vec::with_capacity(corpus.episodes.len());
        for (case, episode) in corpus.episodes.iter().enumerate() {
            if episode.policy_sha256 != policy_sha256 {
                return Err("evaluation arm changed policy identity".into());
            }
            let score = CaseScore {
                case,
                case_id: fixture_case_id(domain, split, case as u16),
                configuration_sha256: fixture_config_id(domain, split, case as u16),
                episode_id: episode.episode_id.clone(),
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
    source_retained: bool,
    target_gain_over_scratch: bool,
    target_gain_over_frozen: bool,
    target_no_regression_vs_fixed: bool,
    adaptive_arms_no_interventions: bool,
}

impl Gate {
    fn passed(&self) -> bool {
        self.changed_artifact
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
    source: SetReport,
    target: SetReport,
    gates: Gate,
}

fn validate_panel(
    corpus: &CorpusV1,
    domain: Domain,
    split: Split,
    revision: &str,
) -> TransferResult<()> {
    corpus.validate()?;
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
    let corpus = collect(domain, Split::Holdout, HOLDOUT, policy)?;
    // Validate the teacher's own episode identities and the candidate's
    // own policy-salted IDs against the same frozen ordinal/configuration.
    validate_panel(teacher, domain, Split::Holdout, &TeacherPolicy.revision())?;
    if corpus.episodes.len() != teacher.episodes.len() {
        return Err("evaluation panel length changed".into());
    }
    Arm::from_corpus(&corpus, domain, Split::Holdout, &policy.revision())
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

/// One fixed research study. All starts are charged; if a fixture fails to
/// produce its typed episode the entire benchmark returns an error, never a
/// silently reduced denominator. The gate measures effect *resolution*, not
/// whether the original effect occurred. Independently verified mismatch is
/// distinct from a confirmed effect and both differ from unknown.
pub fn benchmark() -> TransferResult<BenchmarkReport> {
    let source_training = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy)?;
    let target_training = collect(Domain::Target, Split::Train, TARGET_TRAIN, &TeacherPolicy)?;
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
    let parent_sha256 = parent.digest()?;
    if adapted.parent_sha256.as_deref() != Some(parent_sha256.as_str())
        || parent.corpus_sha256 != source_train.corpus_sha256
        || scratch.corpus_sha256 != target_train.corpus_sha256
        || adapted.corpus_sha256 != target_train.corpus_sha256
        || parent.parent_sha256.is_some()
        || scratch.parent_sha256.is_some()
    {
        return Err("transfer training provenance mismatch".into());
    }
    let capsules = Capsules {
        parent_sha256: parent_sha256.clone(),
        scratch_sha256: scratch.digest()?,
        adapted_sha256: adapted.digest()?,
        parent_artifact_sha256: parent.artifact_sha256.clone(),
        scratch_artifact_sha256: scratch.artifact_sha256.clone(),
        adapted_artifact_sha256: adapted.artifact_sha256.clone(),
        adapted_parent_sha256: parent_sha256,
        adaptation_and_scratch_corpus_sha256: target_train.corpus_sha256.clone(),
    };
    let parent_policy = load(&parent)?;
    let scratch_policy = load(&scratch)?;
    let adapted_policy = load(&adapted)?;
    let source = evaluate_set(
        Domain::Source,
        &source_holdout,
        &parent_policy,
        &scratch_policy,
        &adapted_policy,
    )?;
    let target = evaluate_set(
        Domain::Target,
        &target_holdout,
        &parent_policy,
        &scratch_policy,
        &adapted_policy,
    )?;
    let gates = Gate {
        changed_artifact: capsules.adapted_artifact_sha256 != capsules.parent_artifact_sha256,
        // No individual autonomously resolved source case may be lost.
        source_retained: source.adapted_vs_parent.resolution_losses == 0,
        target_gain_over_scratch: target.adapted_vs_target_only.resolution_wins
            > target.adapted_vs_target_only.resolution_losses,
        target_gain_over_frozen: target.adapted_vs_parent.resolution_wins
            > target.adapted_vs_parent.resolution_losses,
        target_no_regression_vs_fixed: target.adapted_vs_fixed.resolution_wins
            >= target.adapted_vs_fixed.resolution_losses,
        adaptive_arms_no_interventions: source.adapted.totals.interventions == 0
            && target.adapted.totals.interventions == 0,
    };
    Ok(BenchmarkReport {
        schema: "reflexcore.transfer.benchmark.v2",
        scope: "synthetic owned fixtures; starts may repeat configurations and are not independent samples; no Game X observations, live inference, gameplay, or desktop authority",
        verdict: if gates.passed() { "fixture_transfer_signal" } else { "not_proven" },
        active_in_core: false,
        auto_approved: false,
        source_train, target_train, capsules, source, target, gates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn all_starts_are_scored_without_forcing_a_positive_result() {
        let report = benchmark().unwrap();
        assert_eq!(report.source_train.episodes, SOURCE_TRAIN as usize);
        assert_eq!(report.target_train.episodes, TARGET_TRAIN as usize);
        assert_eq!(report.source_train.unique_configurations, 43);
        assert_eq!(report.target_train.unique_configurations, 15);
        assert_eq!(
            report.source.frozen_teacher_corpus.unique_configurations,
            43
        );
        assert_eq!(
            report.target.frozen_teacher_corpus.unique_configurations,
            43
        );
        assert_eq!(report.schema, "reflexcore.transfer.benchmark.v2");
        // Distinct starts of the same effective scenario stay charged; their
        // case identities are different, their configuration identity is not.
        let cases = &report.source.teacher.cases;
        assert_ne!(cases[5].case_id, cases[13].case_id);
        assert_eq!(
            cases[5].configuration_sha256,
            cases[13].configuration_sha256
        );
        assert_ne!(cases[0].configuration_sha256, cases[8].configuration_sha256);
        assert!(paired(&report.source.adapted, &report.target.adapted).is_err());

        assert_eq!(
            report.capsules.adaptation_and_scratch_corpus_sha256,
            report.target_train.corpus_sha256
        );
        assert_eq!(
            report.capsules.adapted_parent_sha256,
            report.capsules.parent_sha256
        );
        for set in [&report.source, &report.target] {
            assert_eq!(set.frozen_teacher_corpus.episodes, HOLDOUT as usize);
            for arm in [
                &set.fixed,
                &set.frozen_parent,
                &set.target_only,
                &set.adapted,
                &set.teacher,
            ] {
                let m = &arm.totals;
                assert_eq!(m.starts, HOLDOUT as usize);
                assert_eq!(
                    m.starts,
                    m.confirmed + m.mismatch + m.unknown + m.cancelled + m.unavailable
                );
                assert!(m.autonomous_resolutions <= m.confirmed + m.mismatch);
            }
            for p in [
                &set.adapted_vs_fixed,
                &set.adapted_vs_parent,
                &set.adapted_vs_target_only,
            ] {
                assert_eq!(p.starts, HOLDOUT as usize);
                assert_eq!(
                    p.starts,
                    p.resolution_wins + p.resolution_losses + p.resolution_ties
                );
                assert_eq!(
                    p.starts,
                    p.confirmed_wins + p.confirmed_losses + p.confirmed_ties
                );
            }
        }
        assert_eq!(
            report.verdict == "fixture_transfer_signal",
            report.gates.passed()
        );
        assert!(!report.active_in_core && !report.auto_approved);
    }
}
