//! Offline selection of verified demonstrations on owned TRAIN cases only.
//! Every branch is independently executed and charged. Policy choices see
//! only the restricted observation; post-run selection is not an acting policy.
use super::*;
use crate::skill_transfer::{
    capsule::CapsuleV1,
    contract::{sha256, Intent, Observation},
};

const SLOTS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Collector {
    ReobserveFirst,
    AlternateFirst,
}
impl Policy for Collector {
    fn propose(&self, observation: &Observation) -> Intent {
        if *self == Self::AlternateFirst && observation.permits(Intent::AlternateCheck) {
            Intent::AlternateCheck
        } else if observation.permits(Intent::Reobserve) {
            Intent::Reobserve
        } else {
            Intent::Stop
        }
    }

    fn revision(&self) -> String {
        sha256(match self {
            Self::ReobserveFirst => b"reflexcore.transfer.fixture-acquire.reobserve-first.v1",
            Self::AlternateFirst => b"reflexcore.transfer.fixture-acquire.alternate-first.v1",
        })
    }
}

fn revisions() -> [String; SLOTS] {
    [
        TeacherPolicy.revision(),
        Collector::ReobserveFirst.revision(),
        Collector::AlternateFirst.revision(),
    ]
}

fn eligible(e: &EpisodeV1) -> bool {
    e.interventions == 0
        && !e.decisions.is_empty()
        && matches!(e.terminal, Outcome::Confirmed | Outcome::Mismatch)
}

// Select only verified resolutions; contradiction resolves uncertainty but
// is not task confirmation. Conflicting verified outcomes on the SAME reset
// configuration violate this fixture's independent effect contract. Do not
// pick the more favorable outcome. Unresolved-only cases keep Teacher's
// original record so the denominator is never silently shortened.
fn choose_slot(episodes: [&EpisodeV1; SLOTS]) -> TransferResult<usize> {
    let mut verified = None;
    let mut best = None;
    for (slot, e) in episodes.into_iter().enumerate() {
        if !eligible(e) {
            continue;
        }
        if verified.is_some_and(|outcome| outcome != e.terminal) {
            return Err("conflicting verified findings across a reset training case".into());
        }
        verified = Some(e.terminal);
        let key = (e.decisions.len(), slot);
        if best.is_none_or(|old| key < old) {
            best = Some(key);
        }
    }
    Ok(best.map_or(0, |(_, slot)| slot))
}

#[derive(Debug, Serialize)]
struct SelectedCase {
    case: usize,
    case_id: String,
    configuration_sha256: String,
    selected_slot: usize,
    episode_id: String,
    outcome: Outcome,
    decisions: usize,
    eligible: bool,
}

fn select(panels: [&CorpusV1; SLOTS]) -> TransferResult<(CorpusV1, Vec<SelectedCase>)> {
    let revisions = revisions();
    for (panel, revision) in panels.iter().zip(&revisions) {
        if panel.episodes.len() != TARGET_TRAIN as usize {
            return Err("incomplete acquisition panel; all starts are required".into());
        }
        validate_panel(panel, Domain::Target, Split::Train, revision)?;
    }
    let mut episodes = Vec::with_capacity(TARGET_TRAIN as usize);
    let mut selections = Vec::with_capacity(TARGET_TRAIN as usize);
    for case in 0..TARGET_TRAIN as usize {
        let options = [
            &panels[0].episodes[case],
            &panels[1].episodes[case],
            &panels[2].episodes[case],
        ];
        let slot = choose_slot(options)?;
        let chosen = options[slot];
        // Copy the original receipt unchanged. Each row remains bound to
        // its actual collector, not one synthetic mixed-policy revision.
        selections.push(SelectedCase {
            case,
            case_id: fixture_case_id(Domain::Target, Split::Train, case as u16),
            configuration_sha256: fixture_config_id(Domain::Target, Split::Train, case as u16),
            selected_slot: slot,
            episode_id: chosen.episode_id.clone(),
            outcome: chosen.terminal,
            decisions: chosen.decisions.len(),
            eligible: eligible(chosen),
        });
        episodes.push(chosen.clone());
    }
    Ok((CorpusV1::new(episodes)?, selections))
}

#[derive(Debug, Serialize)]
struct CollectorEvidence {
    name: &'static str,
    arm: Arm,
    // Preserve all actual receipts, including discarded/unknown branches,
    // rather than report only winning trajectories. Bounded by 3 × 16.
    corpus: CorpusV1,
}

#[derive(Debug, Serialize)]
pub(super) struct AcquisitionSet {
    pub(super) target_only: Arm,
    pub(super) adapted: Arm,
    pub(super) adapted_vs_fixed: Paired,
    pub(super) adapted_vs_parent: Paired,
    pub(super) adapted_vs_target_only: Paired,
    pub(super) adapted_vs_teacher_fit: Paired,
}

pub(super) fn evaluate_acquired(
    domain: Domain,
    held: &CorpusV1,
    baseline: &SetReport,
    scratch: &dyn Policy,
    adapted: &dyn Policy,
) -> TransferResult<AcquisitionSet> {
    let target_only = evaluate(domain, held, scratch)?;
    let adapted = evaluate(domain, held, adapted)?;
    Ok(AcquisitionSet {
        adapted_vs_fixed: paired(&adapted, &baseline.fixed)?,
        adapted_vs_parent: paired(&adapted, &baseline.frozen_parent)?,
        adapted_vs_target_only: paired(&adapted, &target_only)?,
        adapted_vs_teacher_fit: paired(&adapted, &baseline.adapted)?,
        target_only,
        adapted,
    })
}

#[derive(Debug, Serialize)]
pub(super) struct AcquisitionReport {
    schema: &'static str,
    scope: &'static str,
    selector: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    candidate_starts: usize,
    shared_teacher_starts: usize,
    additional_starts: usize,
    all_acquisition_decisions: usize,
    acquisition_interventions: usize,
    selected_dataset: Dataset,
    selections: Vec<SelectedCase>,
    collectors: Vec<CollectorEvidence>,
    acquisition_sha256: String,
    selected_corpus: CorpusV1,
    capsules: Capsules,
    // Portable research candidates only. Their exact corpus and parent
    // hashes are in Capsules. Nothing is written/activated automatically.
    adapted_capsule: CapsuleV1,
    scratch_capsule: CapsuleV1,
    behavior: BehaviorComparison,
    source: AcquisitionSet,
    target: AcquisitionSet,
    gates: Gate,
}

pub(super) struct PreparedAcquisition {
    candidate_starts: usize,
    all_acquisition_decisions: usize,
    acquisition_interventions: usize,
    selected_dataset: Dataset,
    selections: Vec<SelectedCase>,
    collectors: Vec<CollectorEvidence>,
    acquisition_sha256: String,
    selected_corpus: CorpusV1,
    capsules: Capsules,
    adapted_capsule: CapsuleV1,
    scratch_capsule: CapsuleV1,
}

/// Fit and seal the entire acquisition arm before any holdout input exists.
pub(super) fn prepare(
    parent: &CapsuleV1,
    teacher_training: &CorpusV1,
) -> TransferResult<PreparedAcquisition> {
    // Teacher's exact already executed TRAIN panel is reused, not charged
    // twice as new executions. Two additional fixed collectors on the same
    // cases run fresh fixtures. Nothing in acquisition reads a holdout.
    let first = collect(
        Domain::Target,
        Split::Train,
        TARGET_TRAIN,
        &Collector::ReobserveFirst,
    )?;
    let alternate = collect(
        Domain::Target,
        Split::Train,
        TARGET_TRAIN,
        &Collector::AlternateFirst,
    )?;
    let (selected_corpus, selections) = select([teacher_training, &first, &alternate])?;
    let revision = revisions();
    let collectors = [
        ("teacher", teacher_training.clone()),
        ("reobserve_first", first),
        ("alternate_first", alternate),
    ]
    .into_iter()
    .zip(&revision)
    .map(|((name, corpus), revision)| {
        let arm = Arm::from_corpus(&corpus, Domain::Target, Split::Train, revision)?;
        Ok(CollectorEvidence { name, arm, corpus })
    })
    .collect::<TransferResult<Vec<_>>>()?;
    let candidate_starts = collectors.iter().map(|c| c.arm.totals.starts).sum();
    let all_acquisition_decisions = collectors.iter().map(|c| c.arm.totals.decisions).sum();
    let acquisition_sha256 = canonical_digest(
        "reflexcore.transfer.acquisition.v1",
        &collectors
            .iter()
            .map(|c| (&c.name, &c.corpus))
            .collect::<Vec<_>>(),
    )?;
    // Mixed provenance is verified by select() against all three panels;
    // do not weaken the single-policy validator in ordinary evaluate().
    let selected_dataset =
        Dataset::from_validated_corpus(&selected_corpus, Domain::Target, Split::Train)?;
    let scratch_capsule = fit(None, &selected_corpus)?;
    let adapted_capsule = fit(Some(parent), &selected_corpus)?;
    let capsules = capsule_evidence(
        parent,
        &scratch_capsule,
        &adapted_capsule,
        &selected_dataset,
    )?;
    let acquisition_interventions = collectors.iter().map(|c| c.arm.totals.interventions).sum();
    Ok(PreparedAcquisition {
        candidate_starts,
        all_acquisition_decisions,
        acquisition_interventions,
        selected_dataset,
        selections,
        collectors,
        acquisition_sha256,
        selected_corpus,
        capsules,
        adapted_capsule,
        scratch_capsule,
    })
}

pub(super) fn study(
    prepared: PreparedAcquisition,
    parent: &CapsuleV1,
    source_held: &CorpusV1,
    target_held: &CorpusV1,
    source_baseline: &SetReport,
    target_baseline: &SetReport,
) -> TransferResult<AcquisitionReport> {
    let PreparedAcquisition {
        candidate_starts,
        all_acquisition_decisions,
        acquisition_interventions,
        selected_dataset,
        selections,
        collectors,
        acquisition_sha256,
        selected_corpus,
        capsules,
        adapted_capsule,
        scratch_capsule,
    } = prepared;
    if capsules.parent_sha256 != parent.digest()? {
        return Err("acquisition parent identity changed after training".into());
    }
    ensure_disjoint(
        &selected_corpus,
        Domain::Target,
        source_held,
        Domain::Source,
    )?;
    ensure_disjoint(
        &selected_corpus,
        Domain::Target,
        target_held,
        Domain::Target,
    )?;
    let frozen = load(parent)?;
    let scratch = load(&scratch_capsule)?;
    let child = load(&adapted_capsule)?;
    let behavior = compare_behavior(&frozen, &child, &selected_corpus)?;
    let source = evaluate_acquired(
        Domain::Source,
        source_held,
        source_baseline,
        &scratch,
        &child,
    )?;
    let target = evaluate_acquired(
        Domain::Target,
        target_held,
        target_baseline,
        &scratch,
        &child,
    )?;
    let gates = qualify(
        &capsules,
        &behavior,
        &source.adapted_vs_parent,
        &target.adapted_vs_parent,
        &target.adapted_vs_target_only,
        &target.adapted_vs_fixed,
        acquisition_interventions == 0
            && source.adapted.totals.interventions == 0
            && target.adapted.totals.interventions == 0,
    );
    Ok(AcquisitionReport {
        schema: "reflexcore.transfer.acquisition-report.v1",
        scope: "offline TRAIN-only verified demonstration selection; reuses prior holdout, not independent confirmation; same selected target corpus for scratch and adapted; three candidate trials cost more than teacher-only; no live game, independent samples or activation",
        selector: "resolved without intervention, then fewer decisions, then fixed teacher/reobserve/alternate order; otherwise original unresolved teacher",
        verdict: if gates.passed() { "fixture_transfer_signal" } else { "not_proven" },
        active_in_core: false, auto_approved: false,
        candidate_starts,
        shared_teacher_starts: TARGET_TRAIN as usize,
        additional_starts: candidate_starts - TARGET_TRAIN as usize,
        all_acquisition_decisions, acquisition_interventions, selected_dataset, selections, collectors,
        acquisition_sha256, selected_corpus, capsules, adapted_capsule, scratch_capsule,
        behavior, source, target, gates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acquisition_rejects_reordered_and_wrong_policy_panels() {
        let teacher = collect(Domain::Target, Split::Train, TARGET_TRAIN, &TeacherPolicy).unwrap();
        let first = collect(
            Domain::Target,
            Split::Train,
            TARGET_TRAIN,
            &Collector::ReobserveFirst,
        )
        .unwrap();
        let alternate = collect(
            Domain::Target,
            Split::Train,
            TARGET_TRAIN,
            &Collector::AlternateFirst,
        )
        .unwrap();
        let (selected, picks) = select([&teacher, &first, &alternate]).unwrap();
        assert_eq!(picks.len(), TARGET_TRAIN as usize);
        let panels = [&teacher, &first, &alternate];
        for (i, pick) in picks.iter().enumerate() {
            assert_eq!(selected.episodes[i], panels[pick.selected_slot].episodes[i]);
            assert_eq!(pick.eligible, eligible(&selected.episodes[i]));
            // Independent oracle from the actual three receipts, not from
            // choose_slot. A strictly shorter verified alternate must win.
            let expected = panels
                .iter()
                .enumerate()
                .filter(|(_, panel)| eligible(&panel.episodes[i]))
                .map(|(slot, panel)| (panel.episodes[i].decisions.len(), slot))
                .min()
                .map_or(0, |(_, slot)| slot);
            assert_eq!(pick.selected_slot, expected);
        }
        assert_eq!(picks[4].selected_slot, 2);
        assert_eq!(teacher.episodes[4].decisions.len(), 4);
        assert_eq!(selected.episodes[4].decisions.len(), 3);
        assert_eq!(picks[11].selected_slot, 2);
        assert_eq!(teacher.episodes[11].decisions.len(), 5);
        assert_eq!(selected.episodes[11].decisions.len(), 4);
        let mut contradictory = alternate.clone();
        let other = &mut contradictory.episodes[4];
        other.terminal = Outcome::Confirmed;
        let last = other.decisions.last_mut().unwrap();
        last.finding = Outcome::Confirmed;
        last.next.state = crate::skill_transfer::contract::EffectState::Confirmed;
        other.validate().unwrap();
        assert!(select([&teacher, &first, &contradictory])
            .unwrap_err()
            .contains("conflicting verified findings"));
        let mut reordered = first.clone();
        reordered.episodes.swap(0, 8);
        assert!(select([&teacher, &reordered, &alternate]).is_err());
        assert!(select([&teacher, &alternate, &first]).is_err());
        let mut incomplete = alternate.clone();
        incomplete.episodes.pop();
        assert!(select([&teacher, &first, &incomplete]).is_err());
        let holdout = collect(
            Domain::Target,
            Split::Holdout,
            TARGET_TRAIN,
            &Collector::AlternateFirst,
        )
        .unwrap();
        assert!(select([&teacher, &first, &holdout]).is_err());
    }

    #[test]
    fn acquisition_study_charges_every_rollout_and_freezes_the_same_corpus() {
        let source = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let teacher = collect(Domain::Target, Split::Train, TARGET_TRAIN, &TeacherPolicy).unwrap();
        let parent = fit(None, &source).unwrap();
        let prepared = prepare(&parent, &teacher).unwrap();
        assert_eq!(prepared.candidate_starts, 48);
        assert_eq!(prepared.all_acquisition_decisions, 247);
        assert_eq!(prepared.acquisition_interventions, 0);
        assert_eq!(prepared.selected_dataset.episodes, 16);
        assert_eq!(prepared.selected_dataset.unique_configurations, 15);
        assert_eq!(prepared.selected_dataset.families, 8);
        assert_eq!(prepared.selected_dataset.decisions, 78);
        assert_eq!(prepared.selected_dataset.resolved_without_intervention, 10);
        assert_eq!(
            prepared.collectors[0].corpus.digest().unwrap(),
            teacher.digest().unwrap()
        );
        assert_eq!(
            prepared.scratch_capsule.corpus_sha256,
            prepared.selected_corpus.digest().unwrap()
        );
        assert_eq!(
            prepared.adapted_capsule.corpus_sha256,
            prepared.scratch_capsule.corpus_sha256
        );
        assert_eq!(
            prepared.adapted_capsule.parent_sha256,
            Some(parent.digest().unwrap())
        );
        assert_eq!(
            prepared
                .selections
                .iter()
                .filter(|s| s.selected_slot != 0)
                .count(),
            2
        );
        // Repeat selection, not execution, on the immutable three panels.
        let (again, _) = select([
            &prepared.collectors[0].corpus,
            &prepared.collectors[1].corpus,
            &prepared.collectors[2].corpus,
        ])
        .unwrap();
        assert_eq!(
            again.digest().unwrap(),
            prepared.selected_corpus.digest().unwrap()
        );
    }

    #[test]
    fn selector_keeps_denominator_and_rejects_conflicting_findings() {
        let teacher = collect(Domain::Target, Split::Train, TARGET_TRAIN, &TeacherPolicy).unwrap();
        let resolved = teacher
            .episodes
            .iter()
            .find(|e| eligible(e))
            .unwrap()
            .clone();
        let mut unresolved = resolved.clone();
        unresolved.terminal = Outcome::Unknown;
        unresolved.decisions.clear();
        let mut assisted = resolved.clone();
        assisted.interventions = 1;
        assert_eq!(choose_slot([&unresolved, &assisted, &resolved]).unwrap(), 2);
        assert_eq!(
            choose_slot([&unresolved, &assisted, &unresolved]).unwrap(),
            0
        );
        assert_eq!(choose_slot([&resolved, &resolved, &resolved]).unwrap(), 0);
        let mut conflict = resolved.clone();
        conflict.terminal = if resolved.terminal == Outcome::Confirmed {
            Outcome::Mismatch
        } else {
            Outcome::Confirmed
        };
        let last = conflict.decisions.last_mut().unwrap();
        last.finding = conflict.terminal;
        last.next.state = if conflict.terminal == Outcome::Confirmed {
            crate::skill_transfer::contract::EffectState::Confirmed
        } else {
            crate::skill_transfer::contract::EffectState::Contradicted
        };
        conflict.validate().unwrap();
        assert!(choose_slot([&resolved, &conflict, &resolved]).is_err());
    }
}
