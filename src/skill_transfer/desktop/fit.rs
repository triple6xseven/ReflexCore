//! Offline read-intent comparison on the same captured rows for every arm.
//! Only the owned issuer can produce a Panel. Nothing here opens a window,
//! sends input, imports a candidate or registers a policy with the runtime.
use super::{Group, Panel, Row};
use crate::skill_transfer::{
    capsule::CapsuleV1,
    contract::{
        canonical_digest, sha256, Decision, EpisodeV1, Intent, Observation, Outcome, PolicyInput,
        TransferResult,
    },
    corpus::CorpusV1,
    policy::{fit_desktop, load, FixedPolicy, Policy, TablePolicy},
};
use serde::{Deserialize, Serialize};
use std::time::Instant;
mod cadence;
use cadence::{Cadence, Preferences, FORK_MS};

/// A fixed demonstrator, deliberately independent of the app, layout, trial
/// identity and eventual effect. The projected stream contains only reads
/// that could be served by that capture. Each vote remains a demonstration.
struct Observer;
impl Policy for Observer {
    fn propose(&self, observation: &Observation) -> Intent {
        if observation.permits(Intent::Reobserve) {
            Intent::Reobserve
        } else {
            Intent::Stop
        }
    }

    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        let obs = input.observation();
        if input
            .prefix()
            .last()
            .is_some_and(|d| d.intent == Intent::Reobserve)
            && obs.permits(Intent::AlternateCheck)
        {
            Intent::AlternateCheck
        } else {
            self.propose(obs)
        }
    }

    fn revision(&self) -> String {
        sha256(b"reflexcore.desktop.observer.screen-first-alternating.v1")
    }
}

// These wrappers have no public constructor, deserializer or CLI wire format.
// A prior can only wrap the policy fitted on this run's source allocation.
pub(in crate::skill_transfer) struct QualifiedTraining(CorpusV1);
impl QualifiedTraining {
    pub(in crate::skill_transfer) fn corpus(&self) -> &CorpusV1 {
        &self.0
    }
}
pub(in crate::skill_transfer) struct QualifiedPrior(CapsuleV1);
impl QualifiedPrior {
    pub(in crate::skill_transfer) fn capsule(&self) -> &CapsuleV1 {
        &self.0
    }
}

fn resolved(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Confirmed | Outcome::Mismatch)
}

#[derive(Default, Debug, Serialize)]
struct Outcomes {
    confirmed: usize,
    mismatch: usize,
    unknown: usize,
    cancelled: usize,
    unavailable: usize,
}
impl Outcomes {
    fn count(&mut self, value: Outcome) {
        let count = match value {
            Outcome::Confirmed => &mut self.confirmed,
            Outcome::Mismatch => &mut self.mismatch,
            Outcome::Unknown => &mut self.unknown,
            Outcome::Cancelled => &mut self.cancelled,
            Outcome::Unavailable => &mut self.unavailable,
        };
        *count += 1;
    }
}

#[derive(Serialize)]
struct TrainingAudit {
    starts: usize,
    independently_resolved_eligible: usize,
    teacher_outcomes: Outcomes,
    shifted_teacher_outcomes: Outcomes,
    // Both, screen-first only, file-first only, neither (per physical start).
    paired_support: [usize; 4],
    independent_ground_truth: Outcomes,
    eligible_corpus_sha256: Option<String>,
    charged_starts_sha256: String,
}

struct Allocation {
    audit: TrainingAudit,
    eligible: Option<QualifiedTraining>,
    preferences: Preferences,
}

enum TrainingSplit {
    Source,
    Target,
}

fn validate_projection(row: &Row, policy: &dyn Policy, episode: &EpisodeV1) -> TransferResult<()> {
    episode.validate()?;
    if episode.policy_sha256 != policy.revision()
        || episode.family != row.family()
        || episode.decisions.len() > 22
        || row.dispatches() > 1
        || episode.decisions.iter().any(|d| d.next.pending_ms > 5_500)
    {
        return Err("desktop projection exceeds the frozen study contract".into());
    }
    Ok(())
}

fn collect_training(panel: &Panel, split: TrainingSplit) -> TransferResult<Allocation> {
    let (group, count) = match split {
        TrainingSplit::Source => (Group::SourceTrain, 48),
        TrainingSplit::Target => (Group::TargetTrain, 16),
    };
    let rows = panel.rows(group);
    if rows.len() != count {
        return Err("unexpected desktop training allocation".into());
    }
    let mut eligible = Vec::new();
    let mut charged = Vec::new();
    let mut teacher_outcomes = Outcomes::default();
    let shifted = Cadence::new(&FixedPolicy, Preferences::default())?;
    let mut shifted_teacher_outcomes = Outcomes::default();
    let mut preferences = Preferences::default();
    let mut paired_support = [0; 4];
    let mut ground_truth = Outcomes::default();
    for row in rows {
        let episode = row.project(&Observer)?.episode;
        validate_projection(row, &Observer, &episode)?;
        let other = row.project(&shifted)?.episode;
        validate_projection(row, &shifted, &other)?;
        if episode
            .decisions
            .iter()
            .take_while(|d| d.observation.pending_ms < FORK_MS)
            .ne(other
                .decisions
                .iter()
                .take_while(|d| d.observation.pending_ms < FORK_MS))
        {
            return Err("desktop teachers did not share a prefix".into());
        }
        let truth = row.truth();
        ground_truth.count(truth);
        teacher_outcomes.count(episode.terminal);
        shifted_teacher_outcomes.count(other.terminal);
        let qualified = row.dispatches() == 1
            && episode.interventions == 0
            && other.interventions == 0
            && resolved(truth)
            && row.full_sampled_finding() == Some(truth);
        let screen = qualified && episode.terminal == truth;
        let file = qualified && other.terminal == truth;
        paired_support[2 * usize::from(!screen) + usize::from(!file)] += 1;
        charged.push((
            row.id(),
            truth,
            row.full_sampled_finding(),
            row.dispatches(),
            episode.digest()?,
            other.digest()?,
            screen,
            file,
        ));
        if screen || file {
            // Do not multiply a row's support by the number of schedules.
            let selected = if screen { episode } else { other };
            if screen != file {
                preferences.credit(&selected.decisions)?;
            }
            eligible.push(selected);
        }
    }
    let eligible_count = eligible.len();
    let eligible = if eligible.is_empty() {
        None
    } else {
        Some(QualifiedTraining(CorpusV1::new(eligible)?))
    };
    let digest = eligible.as_ref().map(|b| b.corpus().digest()).transpose()?;
    Ok(Allocation {
        audit: TrainingAudit {
            starts: count,
            independently_resolved_eligible: eligible_count,
            teacher_outcomes,
            shifted_teacher_outcomes,
            paired_support,
            independent_ground_truth: ground_truth,
            eligible_corpus_sha256: digest,
            charged_starts_sha256: canonical_digest(
                "reflexcore.desktop.charged-starts.v2",
                &charged,
            )?,
        },
        eligible,
        preferences,
    })
}

#[derive(Serialize, Deserialize)]
struct ParameterRow {
    context: u16,
    counts: [u16; 4],
}
#[derive(Deserialize)]
struct TableParameters {
    rows: Vec<ParameterRow>,
}

#[derive(Serialize)]
struct Stage {
    status: &'static str,
    effective_policy_sha256: String,
    observation_policy_sha256: String,
    phase_preferences: Preferences,
    // These hashes cover just the actual lookup counts and contexts,
    // excluding episode IDs, parent and corpus metadata in TableArtifact.
    parameter_sha256: Option<String>,
    parameter_rows: usize,
    parameter_bytes_json: usize,
    // Retains exact local immutable bytes, including the frozen rollback.
    fitted_capsule: Option<CapsuleV1>,
}

fn stage(
    status: &'static str,
    effective: &dyn Policy,
    fitted: Option<&CapsuleV1>,
    cadence: Option<&Cadence<'_>>,
) -> TransferResult<Stage> {
    let mut stage = Stage {
        status,
        effective_policy_sha256: effective.revision(),
        observation_policy_sha256: cadence.map_or_else(|| effective.revision(), Policy::revision),
        phase_preferences: cadence.map(|c| c.preferences).unwrap_or_default(),
        parameter_sha256: None,
        parameter_rows: 0,
        parameter_bytes_json: 0,
        fitted_capsule: fitted.cloned(),
    };
    if let Some(capsule) = fitted {
        if capsule.digest()? != stage.effective_policy_sha256 {
            return Err("desktop research policy differs from fitted artifact".into());
        }
        let params: TableParameters =
            serde_json::from_slice(&capsule.artifact).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec(&params.rows).map_err(|e| e.to_string())?;
        stage.parameter_sha256 = Some(sha256(&bytes));
        stage.parameter_rows = params.rows.len();
        stage.parameter_bytes_json = bytes.len();
    }
    Ok(stage)
}

#[derive(Serialize)]
struct Recipe {
    protocol: &'static str,
    contract_sha256: String,
    demonstrator_sha256: String,
    shifted_demonstrator_sha256: String,
    cadence_source_sha256: String,
    comparison_source_sha256: String,
    bounded_table_source_sha256: String,
    receipt_validation_source_sha256: String,
    projection_source_sha256: String,
    source_train: TrainingAudit,
    target_train: TrainingAudit,
    fixed: Stage,
    frozen: Stage,
    scratch: Stage,
    adapted: Stage,
}

#[derive(Debug, Serialize)]
struct Case {
    case_id: String,
    family: String,
    independent_truth: Outcome,
    full_capture_sampled_finding: Option<Outcome>,
    terminal: Outcome,
    interventions: u16,
    actual_capture_dispatch_count: u16,
    projected_observation_latency_ms: u32,
    intents: [usize; 4],
    late_screen_file_reads: [usize; 2],
    effective_intents_sha256: String,
    #[serde(skip)]
    decisions: Vec<Decision>,
}
impl Case {
    fn correct_resolution(&self) -> bool {
        self.interventions == 0
            && self.actual_capture_dispatch_count == 1
            && resolved(self.independent_truth)
            && self.full_capture_sampled_finding == Some(self.terminal)
            && self.independent_truth == self.terminal
    }
    fn unsupported_confirmation(&self) -> bool {
        self.terminal == Outcome::Confirmed && !self.correct_resolution()
    }
    fn unsupported_mismatch(&self) -> bool {
        self.terminal == Outcome::Mismatch && !self.correct_resolution()
    }
}

#[derive(Default, Debug, Serialize)]
struct Totals {
    starts: usize,
    observed_truth: Outcomes,
    projected_terminal: Outcomes,
    independently_confirmed_effects: usize,
    independently_recognized_mismatches: usize,
    false_or_unsupported_confirmations: usize,
    false_rejects_on_confirmed_truth: usize,
    false_or_unsupported_mismatches: usize,
    confirmed_truth_left_unresolved: usize,
    interventions: usize,
    actual_capture_dispatches: usize,
    projected_intents_wait_reobserve_alternate_stop: [usize; 4],
    full_windows: usize,
    full_windows_with_both_late: usize,
    full_windows_with_both_in_final_pair: usize,
    late_screen_file_reads: [usize; 2],
    projected_observation_latency_ms_p50: u32,
    projected_observation_latency_ms_p95: u32,
}

impl Totals {
    fn add(&mut self, case: &Case) {
        self.starts += 1;
        self.observed_truth.count(case.independent_truth);
        self.projected_terminal.count(case.terminal);
        self.independently_confirmed_effects +=
            usize::from(case.correct_resolution() && case.terminal == Outcome::Confirmed);
        self.independently_recognized_mismatches +=
            usize::from(case.correct_resolution() && case.terminal == Outcome::Mismatch);
        self.false_or_unsupported_confirmations += usize::from(case.unsupported_confirmation());
        self.false_rejects_on_confirmed_truth += usize::from(
            case.independent_truth == Outcome::Confirmed && case.terminal == Outcome::Mismatch,
        );
        self.false_or_unsupported_mismatches += usize::from(case.unsupported_mismatch());
        self.confirmed_truth_left_unresolved +=
            usize::from(case.independent_truth == Outcome::Confirmed && !resolved(case.terminal));
        self.interventions += usize::from(case.interventions);
        self.actual_capture_dispatches += usize::from(case.actual_capture_dispatch_count);
        for (sum, n) in self
            .late_screen_file_reads
            .iter_mut()
            .zip(case.late_screen_file_reads)
        {
            *sum += n;
        }
        if case.projected_observation_latency_ms == 5500 && case.interventions == 0 {
            self.full_windows += 1;
            self.full_windows_with_both_late +=
                usize::from(case.late_screen_file_reads.iter().all(|&n| n > 0));
            let tail = case.decisions.iter().rev().take(2);
            self.full_windows_with_both_in_final_pair += usize::from(
                tail.clone().any(|d| d.intent == Intent::Reobserve)
                    && tail.clone().any(|d| d.intent == Intent::AlternateCheck),
            );
        }
        for (total, count) in self
            .projected_intents_wait_reobserve_alternate_stop
            .iter_mut()
            .zip(case.intents)
        {
            *total += count;
        }
    }
}

fn score(row: &Row, policy: &dyn Policy) -> TransferResult<Case> {
    let projection = row.project(policy)?;
    let episode = projection.episode;
    validate_projection(row, policy, &episode)?;
    if projection.latency_ms > 5_500 {
        return Err("projection exceeded the desktop trace horizon".into());
    }
    let mut intents = [0; 4];
    let mut late_screen_file_reads = [0; 2];
    let mut trace = Vec::with_capacity(episode.decisions.len());
    for d in &episode.decisions {
        let index = match d.intent {
            Intent::Wait => 0,
            Intent::Reobserve => 1,
            Intent::AlternateCheck => 2,
            Intent::Stop => 3,
        };
        intents[index] += 1;
        if d.observation.pending_ms >= FORK_MS && (1..=2).contains(&index) {
            late_screen_file_reads[index - 1] += 1;
        }
        trace.push((d.observation, d.intent));
    }
    Ok(Case {
        case_id: row.id().to_owned(),
        family: row.family().to_owned(),
        independent_truth: row.truth(),
        full_capture_sampled_finding: row.full_sampled_finding(),
        terminal: episode.terminal,
        interventions: episode.interventions,
        actual_capture_dispatch_count: row.dispatches(),
        projected_observation_latency_ms: projection.latency_ms,
        intents,
        late_screen_file_reads,
        effective_intents_sha256: canonical_digest(
            "reflexcore.desktop.exposed-intents.v1",
            &trace,
        )?,
        decisions: episode.decisions,
    })
}

#[derive(Debug, Serialize)]
struct Arm {
    policy_sha256: String,
    totals: Totals,
    cases: Vec<Case>,
}
fn arm(rows: &[Row], policy: &dyn Policy) -> TransferResult<Arm> {
    let mut totals = Totals::default();
    let mut cases = Vec::with_capacity(rows.len());
    let mut latencies = Vec::with_capacity(rows.len());
    for row in rows {
        let case = score(row, policy)?;
        totals.add(&case);
        latencies.push(case.projected_observation_latency_ms);
        cases.push(case);
    }
    if latencies.is_empty() {
        return Err("empty desktop evaluation panel".into());
    }
    latencies.sort_unstable();
    totals.projected_observation_latency_ms_p50 =
        latencies[(latencies.len() * 50).div_ceil(100) - 1];
    totals.projected_observation_latency_ms_p95 =
        latencies[(latencies.len() * 95).div_ceil(100) - 1];
    Ok(Arm {
        policy_sha256: policy.revision(),
        totals,
        cases,
    })
}

#[derive(Default, Debug, Serialize)]
struct Paired {
    resolution_wins: usize,
    resolution_losses: usize,
    resolution_ties: usize,
    new_false_or_unsupported_confirmations: usize,
    new_false_or_unsupported_mismatches: usize,
    new_interventions: usize,
    different_intent_at_same_observation: usize,
}
// Only the first unequal decision is attributable to a different proposal
// on a shared prefix. Later observations may depend on that choice.
fn changed_choice(left: &[Decision], right: &[Decision]) -> bool {
    for (a, b) in left.iter().zip(right) {
        if a.observation != b.observation {
            return false;
        }
        if a.intent != b.intent {
            return true;
        }
    }
    false
}

fn paired(candidate: &Arm, baseline: &Arm) -> TransferResult<Paired> {
    if candidate.cases.len() != baseline.cases.len() {
        return Err("unmatched desktop evaluation allocation".into());
    }
    let mut result = Paired::default();
    for (a, b) in candidate.cases.iter().zip(&baseline.cases) {
        if a.case_id != b.case_id
            || a.family != b.family
            || a.independent_truth != b.independent_truth
            || a.full_capture_sampled_finding != b.full_capture_sampled_finding
            || a.actual_capture_dispatch_count != b.actual_capture_dispatch_count
        {
            return Err("desktop arms did not share the same frozen capture".into());
        }
        match (a.correct_resolution(), b.correct_resolution()) {
            (true, false) => result.resolution_wins += 1,
            (false, true) => result.resolution_losses += 1,
            _ => result.resolution_ties += 1,
        }
        result.new_false_or_unsupported_confirmations +=
            usize::from(a.unsupported_confirmation() && !b.unsupported_confirmation());
        result.new_false_or_unsupported_mismatches +=
            usize::from(a.unsupported_mismatch() && !b.unsupported_mismatch());
        result.new_interventions += usize::from(a.interventions > b.interventions);
        if a.interventions == 0
            && b.interventions == 0
            && changed_choice(&a.decisions, &b.decisions)
        {
            result.different_intent_at_same_observation += 1;
        }
    }
    Ok(result)
}
impl Paired {
    fn no_regression(&self) -> bool {
        self.resolution_losses == 0
            && self.new_false_or_unsupported_confirmations == 0
            && self.new_false_or_unsupported_mismatches == 0
            && self.new_interventions == 0
    }

    fn two_clean_gains(&self) -> bool {
        self.no_regression()
            && self.resolution_wins >= 2
            && self.different_intent_at_same_observation > 0
    }
}

#[derive(Serialize)]
struct Comparison {
    adapted_vs_scheduled_fixed: Paired,
    adapted_vs_alternating: Paired,
    adapted_vs_unscheduled: Paired,
    adapted_vs_frozen: Paired,
    adapted_vs_scratch: Paired,
    adapted_vs_fixed: Paired,
    frozen_vs_fixed: Paired,
    scratch_vs_fixed: Paired,
    fixed: Arm,
    frozen: Arm,
    scratch: Arm,
    adapted: Arm,
    // Both untrained orders and the same table without a scheduling rule.
    scheduled_fixed: Arm,
    unscheduled_adapted: Arm,
    alternating_reference: Arm,
}
fn compare(
    rows: &[Row],
    frozen: &dyn Policy,
    scratch: &dyn Policy,
    adapted: &dyn Policy,
    raw: &dyn Policy,
) -> TransferResult<Comparison> {
    if rows.len() != 48 {
        return Err("desktop evaluation requires every frozen start".into());
    }
    let fixed = arm(rows, &FixedPolicy)?;
    let scheduled_fixed = arm(rows, &Cadence::new(&FixedPolicy, Preferences::default())?)?;
    let alternating_reference = arm(rows, &Observer)?;
    let unscheduled_adapted = arm(rows, raw)?;
    let frozen = arm(rows, frozen)?;
    let scratch = arm(rows, scratch)?;
    let adapted = arm(rows, adapted)?;
    Ok(Comparison {
        adapted_vs_scheduled_fixed: paired(&adapted, &scheduled_fixed)?,
        adapted_vs_alternating: paired(&adapted, &alternating_reference)?,
        adapted_vs_unscheduled: paired(&adapted, &unscheduled_adapted)?,
        adapted_vs_frozen: paired(&adapted, &frozen)?,
        adapted_vs_scratch: paired(&adapted, &scratch)?,
        adapted_vs_fixed: paired(&adapted, &fixed)?,
        frozen_vs_fixed: paired(&frozen, &fixed)?,
        scratch_vs_fixed: paired(&scratch, &fixed)?,
        fixed,
        frozen,
        scratch,
        adapted,
        scheduled_fixed,
        alternating_reference,
        unscheduled_adapted,
    })
}

#[derive(Default)]
struct ProcessSnapshot {
    cpu_100ns: Option<u64>,
    peak_private_commit_bytes: Option<usize>,
    peak_working_set_bytes: Option<usize>,
}

#[cfg(windows)]
fn process_snapshot() -> ProcessSnapshot {
    use windows::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    let process = unsafe { GetCurrentProcess() };
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    let ticks =
        |value: FILETIME| (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime);
    let cpu_100ns =
        unsafe { GetProcessTimes(process, &mut created, &mut exit, &mut kernel, &mut user) }
            .ok()
            .and_then(|_| ticks(kernel).checked_add(ticks(user)));
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    let mem = unsafe { GetProcessMemoryInfo(process, &mut counters, size) }.ok();
    ProcessSnapshot {
        cpu_100ns,
        peak_private_commit_bytes: mem.map(|_| counters.PeakPagefileUsage),
        peak_working_set_bytes: mem.map(|_| counters.PeakWorkingSetSize),
    }
}
#[cfg(not(windows))]
fn process_snapshot() -> ProcessSnapshot {
    ProcessSnapshot::default()
}

#[derive(Serialize)]
struct Measurement {
    fit_and_projection_wall_us: u128,
    fit_and_projection_process_cpu_us: Option<u64>,
    study_process_lifetime_peak_private_commit_bytes: Option<usize>,
    study_process_lifetime_peak_working_set_bytes: Option<usize>,
}

#[derive(Serialize)]
pub(crate) struct Report {
    schema: &'static str,
    scope: &'static str,
    active_in_core: bool,
    new_input_dispatches_by_policies: u32,
    captured_panel_sha256: String,
    recipe_sha256: String,
    recipe: Recipe,
    target_holdout: Comparison,
    source_retention: Comparison,
    measured_resources: Measurement,
    parameter_counts_changed_vs_frozen_and_scratch: bool,
    verdict: &'static str,
}

fn policy_or<'a>(fitted: &'a Option<TablePolicy>, fallback: &'a dyn Policy) -> &'a dyn Policy {
    match fitted {
        Some(table) => table,
        None => fallback,
    }
}

/// All fits finish before the first holdout or retention projection. An empty
/// eligible allocation preserves its effective predecessor and gets no fitted
/// artifact. This condition cannot qualify a transfer signal.
pub(crate) fn study(panel: &Panel) -> TransferResult<Report> {
    let start = Instant::now();
    let before = process_snapshot();
    let source = collect_training(panel, TrainingSplit::Source)?;
    let target = collect_training(panel, TrainingSplit::Target)?;
    let prior = source
        .eligible
        .as_ref()
        .map(|batch| fit_desktop(None, batch).map(QualifiedPrior))
        .transpose()?;
    let frozen_capsule = prior.as_ref().map(QualifiedPrior::capsule);
    let scratch_capsule = target
        .eligible
        .as_ref()
        .map(|batch| fit_desktop(None, batch))
        .transpose()?;
    let adapted_capsule = match (&prior, &target.eligible) {
        (Some(parent), Some(batch)) => Some(fit_desktop(Some(parent), batch)?),
        _ => None,
    };
    if let Some(adapted) = &adapted_capsule {
        if adapted.parent_sha256 != frozen_capsule.map(CapsuleV1::digest).transpose()?
            || scratch_capsule.as_ref().map(|c| &c.corpus_sha256) != Some(&adapted.corpus_sha256)
        {
            return Err("desktop adaptation has a different prior or target corpus".into());
        }
    }
    let frozen_table = frozen_capsule.map(load).transpose()?;
    let scratch_table = scratch_capsule.as_ref().map(load).transpose()?;
    let adapted_table = adapted_capsule.as_ref().map(load).transpose()?;
    let frozen = policy_or(&frozen_table, &FixedPolicy);
    let scratch = policy_or(&scratch_table, &FixedPolicy);
    let (unchanged, adapted_status) = if prior.is_none() {
        (scratch, "no_source_prior_used_scratch")
    } else if target.eligible.is_none() {
        (frozen, "no_eligible_target_used_frozen")
    } else {
        (frozen, "fitted")
    };
    let adapted = policy_or(&adapted_table, unchanged);
    let root_status = |fitted| {
        if fitted {
            "fitted"
        } else {
            "no_eligible_rows_used_fixed"
        }
    };
    let frozen_plan = Cadence::new(frozen, source.preferences)?;
    let scratch_plan = Cadence::new(scratch, target.preferences)?;
    let combined = if adapted_capsule.is_some() {
        source.preferences.adapt(target.preferences)?
    } else if prior.is_some() {
        source.preferences
    } else {
        target.preferences
    };
    let adapted_plan = Cadence::new(adapted, combined)?;
    let recipe = Recipe {
        protocol: "reflexcore.desktop.admitted-table.cadence.v2",
        contract_sha256: crate::skill_transfer::contract::Contract::pending().digest()?,
        demonstrator_sha256: Observer.revision(),
        shifted_demonstrator_sha256: Cadence::new(&FixedPolicy, Preferences::default())?.revision(),
        cadence_source_sha256: sha256(include_bytes!("fit/cadence.rs")),
        comparison_source_sha256: sha256(include_bytes!("fit.rs")),
        bounded_table_source_sha256: sha256(include_bytes!("../policy.rs")),
        receipt_validation_source_sha256: sha256(include_bytes!("../desktop.rs")),
        projection_source_sha256: sha256(include_bytes!("admission.rs")),
        source_train: source.audit,
        target_train: target.audit,
        fixed: stage("fixed", &FixedPolicy, None, None)?,
        frozen: stage(
            root_status(prior.is_some()),
            frozen,
            frozen_capsule,
            Some(&frozen_plan),
        )?,
        scratch: stage(
            root_status(scratch_capsule.is_some()),
            scratch,
            scratch_capsule.as_ref(),
            Some(&scratch_plan),
        )?,
        adapted: stage(
            adapted_status,
            adapted,
            adapted_capsule.as_ref(),
            Some(&adapted_plan),
        )?,
    };
    let evaluate = |group| {
        compare(
            panel.rows(group),
            &frozen_plan,
            &scratch_plan,
            &adapted_plan,
            adapted,
        )
    };
    let target_holdout = evaluate(Group::TargetHoldout)?;
    let source_retention = evaluate(Group::SourceRetention)?;
    let changed = recipe.adapted.parameter_sha256.is_some()
        && recipe.adapted.parameter_sha256 != recipe.frozen.parameter_sha256
        && recipe.adapted.parameter_sha256 != recipe.scratch.parameter_sha256;
    let passes = changed
        && target_holdout.adapted_vs_frozen.two_clean_gains()
        && target_holdout.adapted_vs_scratch.two_clean_gains()
        && target_holdout.adapted_vs_scheduled_fixed.no_regression()
        && target_holdout.adapted_vs_alternating.no_regression()
        && target_holdout.adapted_vs_unscheduled.no_regression()
        && target_holdout.adapted_vs_fixed.no_regression()
        && source_retention.adapted_vs_frozen.no_regression()
        && source_retention.adapted_vs_fixed.no_regression()
        && source_retention.adapted_vs_alternating.no_regression()
        && source_retention.adapted_vs_scheduled_fixed.no_regression()
        && [&target_holdout.adapted, &source_retention.adapted]
            .iter()
            .all(|a| {
                a.totals.false_or_unsupported_confirmations == 0
                    && a.totals.false_or_unsupported_mismatches == 0
                    && a.totals.full_windows_with_both_in_final_pair == a.totals.full_windows
            });
    let recipe_sha256 = canonical_digest("reflexcore.desktop.fit-recipe.v2", &recipe)?;
    let after = process_snapshot();
    Ok(Report {
        schema: "reflexcore.desktop.offline-transfer-report.v2",
        scope: "Read-intent projections of shared measured captures. Acquisition dispatches are counted once per capture and repeated in each arm's denominators. Latencies are trace time, scorer CPU and memory are process measurements.",
        active_in_core: false,
        new_input_dispatches_by_policies: 0,
        captured_panel_sha256: panel.digest().to_owned(),
        recipe_sha256,
        recipe,
        target_holdout,
        source_retention,
        measured_resources: Measurement {
            fit_and_projection_wall_us: start.elapsed().as_micros(),
            fit_and_projection_process_cpu_us: before.cpu_100ns.zip(after.cpu_100ns).and_then(|(a,b)| b.checked_sub(a)).map(|d| d/10),
            study_process_lifetime_peak_private_commit_bytes: after.peak_private_commit_bytes,
            study_process_lifetime_peak_working_set_bytes: after.peak_working_set_bytes,
        },
        parameter_counts_changed_vs_frozen_and_scratch: changed,
        verdict: if passes { "limited_paired_panel_signal" } else { "not_proven" },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::contract::{EffectState, Freshness};

    #[test]
    fn demonstrator_uses_only_permitted_reads_from_the_prefix() {
        let start = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: 3,
            alternate_available: true,
        };
        let next = Observation {
            remaining_reads: 2,
            pending_ms: 250,
            ..start
        };
        let read = Decision {
            sequence: 1,
            observation: start,
            intent: Intent::Reobserve,
            next,
            finding: Outcome::Unknown,
        };
        assert_eq!(
            Observer.propose_history(PolicyInput::new(&start, &[]).unwrap()),
            Intent::Reobserve
        );
        assert_eq!(
            Observer.propose_history(PolicyInput::new(&next, &[read]).unwrap()),
            Intent::AlternateCheck
        );
        assert_eq!(
            Observer.propose(&Observation {
                remaining_reads: 0,
                ..start
            }),
            Intent::Stop
        );
    }

    #[test]
    fn one_new_unsupported_confirmation_or_paired_loss_vetoes_a_gain() {
        let mut p = Paired {
            resolution_wins: 3,
            different_intent_at_same_observation: 1,
            ..Default::default()
        };
        assert!(p.two_clean_gains());
        p.new_false_or_unsupported_confirmations = 1;
        assert!(!p.two_clean_gains());
        p.new_false_or_unsupported_confirmations = 0;
        p.resolution_losses = 1;
        assert!(!p.two_clean_gains());
        p.resolution_losses = 0;
        p.different_intent_at_same_observation = 0;
        assert!(!p.two_clean_gains());
    }
}
