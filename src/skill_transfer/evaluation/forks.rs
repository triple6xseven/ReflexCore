//! TRAIN-only intervention study for the owned deterministic fixtures.
//! Compare complete trajectories under one changed intent and the same frozen
//! continuation. This is not a per-action reward, a live policy, or a Game X
//! adapter. The ordinary trainer still imitates full selected verified episodes.
pub(in crate::skill_transfer) mod contextual;
pub(super) mod preference;
pub(super) mod probes;

use super::{
    acquisition::{evaluate_acquired, AcquisitionSet},
    *,
};
use crate::skill_transfer::contract::{Intent, Observation, PolicyInput};
#[cfg(test)]
use std::cell::Cell;

const TRAIN_CASES: u16 = 48;
const SITES_PER_CASE: usize = 2;
const ALTERNATIVES: [Intent; 3] = [Intent::Wait, Intent::Reobserve, Intent::AlternateCheck];
const MAX_FORKS: usize = SITES_PER_CASE * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct ForkSpec {
    // Zero-based index in the unbranched baseline.
    index: usize,
    alternative: Intent,
}

fn plan(base: &EpisodeV1) -> Vec<ForkSpec> {
    plan_sites(base, SITES_PER_CASE)
}
fn plan_sites(base: &EpisodeV1, site_limit: usize) -> Vec<ForkSpec> {
    let mut result = Vec::new();
    let mut sites = 0;
    for (index, d) in base.decisions.iter().enumerate() {
        // Stop explicitly ends the baseline. Do not fork after that
        // termination, or count a futile no-read wait as a candidate.
        if !ALTERNATIVES.contains(&d.intent) {
            continue;
        }
        let alternatives: Vec<_> = ALTERNATIVES
            .into_iter()
            .filter(|&intent| intent != d.intent && d.observation.permits(intent))
            .collect();
        if alternatives.is_empty() {
            continue;
        }
        result.extend(
            alternatives
                .into_iter()
                .map(|alternative| ForkSpec { index, alternative }),
        );
        sites += 1;
        if sites == site_limit {
            break;
        }
    }
    result
}

#[cfg(test)]
fn revision(
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<String> {
    revision_for_domain(Domain::Target, parent, case, base, spec)
}
#[cfg(test)]
fn revision_for_domain(
    domain: Domain,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<String> {
    revision_for_domain_split(domain, Split::Train, parent, case, base, spec)
}
fn revision_for_domain_split(
    domain: Domain,
    split: Split,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<String> {
    canonical_digest(
        "reflexcore.transfer.fixture-fork-policy.v1",
        &(
            parent.revision(),
            fixture_case_id(domain, split, case),
            base.digest()?,
            spec,
        ),
    )
}

// The override is never used by a deployed policy. Each instance lives for
// exactly one disposable TRAIN reset. All other steps use the frozen parent
// on the observation received in that branch.
struct ForkPolicy<'a> {
    parent: &'a dyn Policy,
    spec: ForkSpec,
    expected: &'a Decision,
    revision: String,
    prefix: &'a [Decision],
}
impl Policy for ForkPolicy<'_> {
    fn propose(&self, observation: &Observation) -> Intent {
        self.parent.propose(observation)
    }
    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        let observation = input.observation();
        let baseline = self.parent.propose_history(input);
        if input.prefix().len() != self.spec.index {
            return baseline;
        }
        if input.prefix() != self.prefix
            || *observation != self.expected.observation
            || baseline != self.expected.intent
            || !observation.permits(self.spec.alternative)
            || self.spec.alternative == baseline
        {
            return Intent::Stop;
        }
        self.spec.alternative
    }

    fn revision(&self) -> String {
        self.revision.clone()
    }
}

#[derive(Debug, Serialize)]
struct BranchReceipt {
    spec: ForkSpec,
    episode: EpisodeV1,
}

fn matches_policy(parent: &dyn Policy, e: &EpisodeV1, start: usize) -> bool {
    e.decisions.iter().enumerate().skip(start).all(|(i, d)| {
        PolicyInput::new(&d.observation, &e.decisions[..i])
            .is_ok_and(|input| parent.propose_history(input) == d.intent)
    })
}

fn validate_base(parent: &dyn Policy, case: u16, base: &EpisodeV1) -> TransferResult<()> {
    validate_base_for_domain(Domain::Target, parent, case, base)
}
fn validate_base_for_domain(
    domain: Domain,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
) -> TransferResult<()> {
    validate_base_for_domain_split(domain, Split::Train, parent, case, base)
}
fn validate_base_for_domain_split(
    domain: Domain,
    split: Split,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
) -> TransferResult<()> {
    if !matches!(split, Split::Train | Split::ChallengeTrain) {
        return Err("held-out baseline cannot authorize acquisition".into());
    }
    base.validate()?;
    if !matches_fixture_case(base, domain, split, case, &parent.revision())
        || base.interventions != 0
        || !matches_policy(parent, base, 0)
    {
        return Err("unmatched or intervened frozen-parent training rollout".into());
    }
    Ok(())
}

fn validate_branch(
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    expected: ForkSpec,
    branch: &BranchReceipt,
) -> TransferResult<()> {
    validate_branch_for_domain(Domain::Target, parent, case, base, expected, branch)
}
fn validate_branch_for_domain(
    domain: Domain,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    expected: ForkSpec,
    branch: &BranchReceipt,
) -> TransferResult<()> {
    validate_branch_for_domain_split(domain, Split::Train, parent, case, base, expected, branch)
}
fn validate_branch_for_domain_split(
    domain: Domain,
    split: Split,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    expected: ForkSpec,
    branch: &BranchReceipt,
) -> TransferResult<()> {
    let revision = revision_for_domain_split(domain, split, parent, case, base, expected)?;
    validate_branch_bound_revision(
        domain, split, parent, case, base, expected, branch, &revision,
    )
}
fn validate_branch_bound_revision(
    domain: Domain,
    split: Split,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    expected: ForkSpec,
    branch: &BranchReceipt,
    expected_revision: &str,
) -> TransferResult<()> {
    if !matches!(split, Split::Train | Split::ChallengeTrain) {
        return Err("held-out branches cannot be acquired".into());
    }
    let e = &branch.episode;
    e.validate()?;
    let at = base
        .decisions
        .get(expected.index)
        .ok_or("fork index outside baseline")?;
    let changed = e
        .decisions
        .get(expected.index)
        .ok_or("fork did not reach declared decision")?;
    if branch.spec != expected
        || e.interventions != 0
        || !ALTERNATIVES.contains(&expected.alternative)
        || expected.alternative == at.intent
        || !at.observation.permits(expected.alternative)
        || !matches_fixture_case(e, domain, split, case, expected_revision)
        || e.decisions[..expected.index] != base.decisions[..expected.index]
        || changed.observation != at.observation
        || changed.sequence != at.sequence
        || changed.intent != expected.alternative
        || !matches_policy(parent, e, expected.index + 1)
    {
        return Err(
            "fork violated binding, prefix, single intervention or frozen continuation".into(),
        );
    }
    Ok(())
}

fn run_fork(
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<BranchReceipt> {
    run_fork_for_domain(Domain::Target, parent, case, base, spec)
}
fn run_fork_for_domain(
    domain: Domain,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<BranchReceipt> {
    run_fork_for_domain_split(domain, Split::Train, parent, case, base, spec)
}
fn run_fork_for_domain_split(
    domain: Domain,
    split: Split,
    parent: &dyn Policy,
    case: u16,
    base: &EpisodeV1,
    spec: ForkSpec,
) -> TransferResult<BranchReceipt> {
    let expected = base
        .decisions
        .get(spec.index)
        .ok_or("fork index outside baseline")?;
    let policy = ForkPolicy {
        parent,
        spec,
        expected,
        revision: revision_for_domain_split(domain, split, parent, case, base, spec)?,
        prefix: &base.decisions[..spec.index],
    };
    let owned =
        crate::skill_transfer::fixtures::issue_research_fork_receipt(domain, split, case, &policy)?;
    owned.verify_research_case(domain, split, case, &policy.revision())?;
    let branch = BranchReceipt {
        spec,
        episode: owned.episode().clone(),
    };
    // The local ForkPolicy revision was just computed from this exact
    // baseline/spec. Repeat all branch checks, without serializing and
    // hashing the immutable baseline a second time in the same call.
    validate_branch_bound_revision(
        domain,
        split,
        parent,
        case,
        base,
        spec,
        &branch,
        &policy.revision,
    )?;
    Ok(branch)
}

fn eligible(e: &EpisodeV1) -> bool {
    e.interventions == 0
        && !e.decisions.is_empty()
        && matches!(e.terminal, Outcome::Confirmed | Outcome::Mismatch)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Selection {
    Baseline,
    ResolvedFromUnresolved,
    ShorterSameResolution,
}

// Slot 0 is the baseline; later slots are the fixed plan order (index then
// intent order). Ties keep baseline or the earliest equivalent branch.
// Check all independently verified outcomes, even rejected candidates.
fn select(base: &EpisodeV1, branches: &[BranchReceipt]) -> TransferResult<(usize, Selection)> {
    let mut status = None;
    let mut best = None;
    for (slot, e) in std::iter::once(base)
        .chain(branches.iter().map(|b| &b.episode))
        .enumerate()
    {
        if !eligible(e) {
            continue;
        }
        if status.is_some_and(|s| s != e.terminal) {
            return Err("conflicting independent fork verification under identical reset".into());
        }
        status = Some(e.terminal);
        let rank = (e.decisions.len(), slot);
        if best.is_none_or(|old| rank < old) {
            best = Some(rank);
        }
    }
    let slot = best.map_or(0, |(_, slot)| slot);
    Ok((
        slot,
        if slot == 0 {
            Selection::Baseline
        } else if eligible(base) {
            Selection::ShorterSameResolution
        } else {
            Selection::ResolvedFromUnresolved
        },
    ))
}

#[derive(Debug, Serialize)]
struct CaseEvidence {
    case: u16,
    case_id: String,
    configuration_sha256: String,
    baseline: EpisodeV1,
    branches: Vec<BranchReceipt>,
    selected_slot: usize,
    selected_episode_id: String,
    selection: Selection,
}

fn seal_case(
    parent: &dyn Policy,
    case: u16,
    baseline: EpisodeV1,
    branches: Vec<BranchReceipt>,
) -> TransferResult<CaseEvidence> {
    validate_base(parent, case, &baseline)?;
    let expected = plan(&baseline);
    if expected.len() > MAX_FORKS || expected.len() != branches.len() {
        return Err("incomplete or excessive declared fork panel".into());
    }
    for (expected, actual) in expected.into_iter().zip(&branches) {
        validate_branch(parent, case, &baseline, expected, actual)?;
    }
    let (selected_slot, selection) = select(&baseline, &branches)?;
    let selected_episode_id = if selected_slot == 0 {
        &baseline
    } else {
        &branches[selected_slot - 1].episode
    }
    .episode_id
    .clone();
    Ok(CaseEvidence {
        case,
        case_id: fixture_case_id(Domain::Target, Split::Train, case),
        configuration_sha256: fixture_config_id(Domain::Target, Split::Train, case),
        baseline,
        branches,
        selected_slot,
        selected_episode_id,
        selection,
    })
}

#[derive(Debug, Serialize)]
struct ForkBudget {
    baseline_starts: usize,
    fork_starts: usize,
    charged_starts: usize,
    max_charged_starts: usize,
    executed_decisions: usize,
    deliberate_single_action_overrides: usize,
    confirmed: usize,
    mismatch: usize,
    unknown: usize,
    cancelled: usize,
    unavailable: usize,
    baseline_retained: usize,
    resolved_from_unresolved: usize,
    shorter_same_resolution: usize,
}

pub(super) struct PreparedForks {
    cases: Vec<CaseEvidence>,
    budget: ForkBudget,
    evidence_sha256: String,
    selected_corpus: CorpusV1,
    selected_dataset: Dataset,
    baseline_only_dataset: Dataset,
    baseline_only_capsule: CapsuleV1,
    scratch_capsule: CapsuleV1,
    adapted_capsule: CapsuleV1,
    capsules: Capsules,
}

pub(super) fn prepare(parent: &CapsuleV1) -> TransferResult<PreparedForks> {
    let frozen = load(parent)?;
    let mut cases = Vec::new();
    let mut selected = Vec::new();
    let mut budget = ForkBudget {
        baseline_starts: 0,
        fork_starts: 0,
        charged_starts: 0,
        max_charged_starts: TRAIN_CASES as usize * (1 + MAX_FORKS),
        executed_decisions: 0,
        deliberate_single_action_overrides: 0,
        confirmed: 0,
        mismatch: 0,
        unknown: 0,
        cancelled: 0,
        unavailable: 0,
        baseline_retained: 0,
        resolved_from_unresolved: 0,
        shorter_same_resolution: 0,
    };
    for case in 0..TRAIN_CASES {
        let baseline = run_episode(Domain::Target, Split::Train, case, &frozen)?;
        validate_base(&frozen, case, &baseline)?;
        let branches = plan(&baseline)
            .into_iter()
            .map(|spec| run_fork(&frozen, case, &baseline, spec))
            .collect::<TransferResult<Vec<_>>>()?;
        let evidence = seal_case(&frozen, case, baseline, branches)?;
        budget.baseline_starts += 1;
        budget.fork_starts += evidence.branches.len();
        budget.deliberate_single_action_overrides += evidence.branches.len();
        for e in
            std::iter::once(&evidence.baseline).chain(evidence.branches.iter().map(|b| &b.episode))
        {
            match e.terminal {
                Outcome::Confirmed => budget.confirmed += 1,
                Outcome::Mismatch => budget.mismatch += 1,
                Outcome::Unknown => budget.unknown += 1,
                Outcome::Cancelled => budget.cancelled += 1,
                Outcome::Unavailable => budget.unavailable += 1,
            }
        }
        budget.executed_decisions += evidence.baseline.decisions.len()
            + evidence
                .branches
                .iter()
                .map(|b| b.episode.decisions.len())
                .sum::<usize>();
        match evidence.selection {
            Selection::Baseline => budget.baseline_retained += 1,
            Selection::ResolvedFromUnresolved => budget.resolved_from_unresolved += 1,
            Selection::ShorterSameResolution => budget.shorter_same_resolution += 1,
        }
        let chosen = if evidence.selected_slot == 0 {
            &evidence.baseline
        } else {
            &evidence.branches[evidence.selected_slot - 1].episode
        };
        selected.push(chosen.clone());
        cases.push(evidence);
    }
    budget.charged_starts = budget.baseline_starts + budget.fork_starts;
    if budget.charged_starts > budget.max_charged_starts {
        return Err("fork acquisition exceeded predeclared attempt budget".into());
    }
    let evidence_sha256 = canonical_digest("reflexcore.transfer.fork-evidence.v1", &cases)?;
    let selected_corpus = CorpusV1::new(selected)?;
    let selected_dataset =
        Dataset::from_validated_corpus(&selected_corpus, Domain::Target, Split::Train)?;
    // Equal target-case exposure negative control: no hindsight selection,
    // just the exact 48 parent rollouts already paid for above.
    let baseline_only_corpus =
        CorpusV1::new(cases.iter().map(|case| case.baseline.clone()).collect())?;
    let baseline_only_dataset = Dataset::from_corpus(
        &baseline_only_corpus,
        Domain::Target,
        Split::Train,
        &frozen.revision(),
    )?;
    let baseline_only_capsule = fit(Some(parent), &baseline_only_corpus)?;
    let scratch_capsule = fit(None, &selected_corpus)?;
    let adapted_capsule = fit(Some(parent), &selected_corpus)?;
    let capsules = capsule_evidence(
        parent,
        &scratch_capsule,
        &adapted_capsule,
        &selected_dataset,
    )?;
    Ok(PreparedForks {
        cases,
        budget,
        evidence_sha256,
        selected_corpus,
        selected_dataset,
        baseline_only_dataset,
        baseline_only_capsule,
        scratch_capsule,
        adapted_capsule,
        capsules,
    })
}

#[derive(Debug, Serialize)]
struct CreditAudit {
    selected_forks: usize,
    child_chooses_selected_alternative: usize,
    scratch_chooses_selected_alternative: usize,
}

#[derive(Debug, Serialize)]
pub(super) struct ForkReport {
    schema: &'static str,
    scope: &'static str,
    protocol: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    budget: ForkBudget,
    evidence_sha256: String,
    cases: Vec<CaseEvidence>,
    selected_dataset: Dataset,
    selected_corpus: CorpusV1,
    baseline_only_dataset: Dataset,
    baseline_only_capsule: CapsuleV1,
    source_baseline_only: Arm,
    target_baseline_only: Arm,
    source_vs_baseline_only: Paired,
    target_vs_baseline_only: Paired,
    fork_selection_gain_over_equal_case_baseline: bool,
    capsules: Capsules,
    scratch_capsule: CapsuleV1,
    adapted_capsule: CapsuleV1,
    credit_audit: CreditAudit,
    behavior: BehaviorComparison,
    source: AcquisitionSet,
    target: AcquisitionSet,
    gates: Gate,
}

pub(super) fn study(
    prepared: PreparedForks,
    parent: &CapsuleV1,
    source_held: &CorpusV1,
    target_held: &CorpusV1,
    source_baseline: &SetReport,
    target_baseline: &SetReport,
) -> TransferResult<ForkReport> {
    let PreparedForks {
        cases,
        budget,
        evidence_sha256,
        selected_corpus,
        selected_dataset,
        baseline_only_dataset,
        baseline_only_capsule,
        scratch_capsule,
        adapted_capsule,
        capsules,
    } = prepared;
    if capsules.parent_sha256 != parent.digest()? {
        return Err("fork parent changed after training".into());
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
    let mut credit_audit = CreditAudit {
        selected_forks: 0,
        child_chooses_selected_alternative: 0,
        scratch_chooses_selected_alternative: 0,
    };
    for evidence in &cases {
        if evidence.selected_slot == 0 {
            continue;
        }
        let chosen = &evidence.branches[evidence.selected_slot - 1];
        let obs = &evidence.baseline.decisions[chosen.spec.index].observation;
        credit_audit.selected_forks += 1;
        credit_audit.child_chooses_selected_alternative +=
            usize::from(child.propose(obs) == chosen.spec.alternative);
        credit_audit.scratch_chooses_selected_alternative +=
            usize::from(scratch.propose(obs) == chosen.spec.alternative);
    }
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
    let baseline_only = load(&baseline_only_capsule)?;
    let source_baseline_only = evaluate(Domain::Source, source_held, &baseline_only)?;
    let target_baseline_only = evaluate(Domain::Target, target_held, &baseline_only)?;
    let source_vs_baseline_only = paired(&source.adapted, &source_baseline_only)?;
    let target_vs_baseline_only = paired(&target.adapted, &target_baseline_only)?;
    let fork_selection_gain_over_equal_case_baseline = target_vs_baseline_only.resolution_wins
        > target_vs_baseline_only.resolution_losses
        && source_vs_baseline_only.resolution_losses == 0;
    let gates = qualify(
        &capsules,
        &behavior,
        &source.adapted_vs_parent,
        &target.adapted_vs_parent,
        &target.adapted_vs_target_only,
        &target.adapted_vs_fixed,
        source.adapted.totals.interventions == 0 && target.adapted.totals.interventions == 0,
    );
    Ok(ForkReport {
        schema:"reflexcore.transfer.fork-report.v1",
        scope:"owned deterministic TRAIN resets, one changed legal observation intent and common frozen continuation; whole-episode imitation, not per-action reward or proof of generalization; historical holdout reused; no live game, permission grant, or activation",
        protocol:"48 target/train cases; first two non-Stop baseline sites with alternatives; all legal non-Stop alternatives in fixed order; verified resolution preferred, then fewer decisions, then baseline/ordinal/intent order",
        verdict:if gates.passed() && fork_selection_gain_over_equal_case_baseline {"fixture_transfer_signal"} else {"not_proven"},
        active_in_core:false,auto_approved:false,budget,evidence_sha256,cases,selected_dataset,
        selected_corpus, baseline_only_dataset, baseline_only_capsule, source_baseline_only, target_baseline_only, source_vs_baseline_only, target_vs_baseline_only, fork_selection_gain_over_equal_case_baseline, capsules,scratch_capsule,adapted_capsule,credit_audit,behavior,source,target,gates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_single_fork_prefix_and_suffix_are_checked() {
        let source = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let parent = load(&fit(None, &source).unwrap()).unwrap();
        let base = run_episode(Domain::Target, Split::Train, 0, &parent).unwrap();
        let specs = plan(&base);
        assert!(!specs.is_empty());
        let branches: Vec<_> = specs
            .iter()
            .map(|&s| run_fork(&parent, 0, &base, s).unwrap())
            .collect();
        assert_eq!(branches.len(), specs.len());
        let spec = specs[0];
        let branch = &branches[0];
        assert_eq!(
            branch.episode.decisions[..spec.index],
            base.decisions[..spec.index]
        );
        assert_ne!(
            branch.episode.decisions[spec.index].intent,
            base.decisions[spec.index].intent
        );
        let mut wrong = BranchReceipt {
            spec,
            episode: branch.episode.clone(),
        };
        wrong.episode.episode_id = base.episode_id.clone();
        assert!(validate_branch(&parent, 0, &base, spec, &wrong).is_err());
        let mut wrong = BranchReceipt {
            spec,
            episode: branch.episode.clone(),
        };
        wrong.episode.decisions[spec.index].observation.pending_ms += 1;
        assert!(validate_branch(&parent, 0, &base, spec, &wrong).is_err());
        assert!(validate_branch(&parent, 8, &base, spec, branch).is_err());
        assert!(seal_case(&parent, 0, base.clone(), Vec::new()).is_err());
        let valid = seal_case(&parent, 0, base, branches).unwrap();
        assert!(!valid.branches.is_empty());
    }
    #[test]
    fn actual_training_case_has_divergent_suffix_and_shorter_verified_branch() {
        let source = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let parent = load(&fit(None, &source).unwrap()).unwrap();
        let base = run_episode(Domain::Target, Split::Train, 4, &parent).unwrap();
        let spec = ForkSpec {
            index: 0,
            alternative: Intent::AlternateCheck,
        };
        assert!(plan(&base).contains(&spec));
        let branch = run_fork(&parent, 4, &base, spec).unwrap();
        assert_eq!(base.terminal, Outcome::Mismatch);
        assert_eq!(branch.episode.terminal, Outcome::Mismatch);
        assert_eq!(base.decisions.len(), 4);
        assert_eq!(branch.episode.decisions.len(), 3);
        assert_eq!(branch.episode.decisions[1].intent, Intent::Wait);
        assert_ne!(base.decisions[1].intent, branch.episode.decisions[1].intent);
        // Produce an independently executed legal second override. Merely
        // checking prefix/terminal would accept it as a valid single fork.
        struct Double<'a> {
            parent: &'a dyn Policy,
            calls: Cell<usize>,
            revision: String,
        }
        impl Policy for Double<'_> {
            fn propose(&self, obs: &Observation) -> Intent {
                let i = self.calls.get();
                self.calls.set(i + 1);
                if i < 2 {
                    [Intent::AlternateCheck, Intent::Reobserve][i]
                } else {
                    self.parent.propose(obs)
                }
            }
            fn revision(&self) -> String {
                self.revision.clone()
            }
        }
        let policy = Double {
            parent: &parent,
            calls: Cell::new(0),
            revision: revision(&parent, 4, &base, spec).unwrap(),
        };
        let double = BranchReceipt {
            spec,
            episode: run_episode(Domain::Target, Split::Train, 4, &policy).unwrap(),
        };
        assert_eq!(double.episode.interventions, 0);
        assert_eq!(double.episode.decisions[0], branch.episode.decisions[0]);
        assert!(validate_branch(&parent, 4, &base, spec, &double)
            .unwrap_err()
            .contains("frozen continuation"));
        let tie = ForkSpec {
            index: 1,
            alternative: Intent::Reobserve,
        };
        let tied = run_fork(&parent, 4, &base, tie).unwrap();
        assert_eq!(tied.episode.terminal, base.terminal);
        assert_eq!(tied.episode.decisions.len(), base.decisions.len());
        assert_eq!(select(&base, &[tied]).unwrap(), (0, Selection::Baseline));
        // An actual shorter cancelled trajectory is not reward.
        let cancelled = run_episode(Domain::Target, Split::Train, 6, &parent).unwrap();
        let short = run_fork(
            &parent,
            6,
            &cancelled,
            ForkSpec {
                index: 0,
                alternative: Intent::Wait,
            },
        )
        .unwrap();
        assert_eq!(cancelled.terminal, Outcome::Cancelled);
        assert_eq!(short.episode.terminal, Outcome::Cancelled);
        assert!(short.episode.decisions.len() < cancelled.decisions.len());
        assert_eq!(
            select(&cancelled, &[short]).unwrap(),
            (0, Selection::Baseline)
        );
    }

    #[test]
    fn complete_budget_and_unchanged_receipt_are_enforced() {
        let source = collect(Domain::Source, Split::Train, SOURCE_TRAIN, &TeacherPolicy).unwrap();
        let parent = fit(None, &source).unwrap();
        let prepared = prepare(&parent).unwrap();
        assert_eq!(prepared.budget.baseline_starts, TRAIN_CASES as usize);
        assert_eq!(
            prepared.budget.charged_starts,
            prepared.budget.baseline_starts + prepared.budget.fork_starts
        );
        assert!(prepared.budget.charged_starts <= prepared.budget.max_charged_starts);
        assert_eq!(
            prepared.selected_corpus.episodes.len(),
            TRAIN_CASES as usize
        );
        assert_eq!(prepared.budget.charged_starts, 198);
        assert_eq!(prepared.budget.executed_decisions, 1084);
        assert_eq!(prepared.budget.deliberate_single_action_overrides, 150);
        assert_eq!(
            prepared.budget.charged_starts,
            prepared.budget.confirmed
                + prepared.budget.mismatch
                + prepared.budget.unknown
                + prepared.budget.cancelled
                + prepared.budget.unavailable
        );

        assert_eq!(prepared.budget.resolved_from_unresolved, 0);
        assert_eq!(prepared.budget.shorter_same_resolution, 8);
        assert_eq!(prepared.baseline_only_dataset.decisions, 256);
        assert_eq!(prepared.selected_dataset.decisions, 248);
        assert_eq!(prepared.selected_dataset.unique_configurations, 43);
        assert_eq!(
            prepared.baseline_only_capsule.corpus_sha256,
            prepared.baseline_only_dataset.corpus_sha256
        );
        for (case, e) in prepared.cases.iter().enumerate() {
            let selected = if e.selected_slot == 0 {
                &e.baseline
            } else {
                &e.branches[e.selected_slot - 1].episode
            };
            assert_eq!(selected, &prepared.selected_corpus.episodes[case]);
            if e.selected_slot != 0 {
                assert!(eligible(selected));
                if eligible(&e.baseline) {
                    assert_eq!(selected.terminal, e.baseline.terminal);
                    assert!(selected.decisions.len() < e.baseline.decisions.len());
                }
            }
        }
        assert_eq!(
            prepared.scratch_capsule.corpus_sha256,
            prepared.adapted_capsule.corpus_sha256
        );
        assert_eq!(
            prepared.adapted_capsule.parent_sha256,
            Some(parent.digest().unwrap())
        );
    }
}
