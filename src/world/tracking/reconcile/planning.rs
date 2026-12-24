//! Read-only Goal proposals from the current owned World State frame.
use super::super::{tear_down, Index, State};
use super::{Decision, Evidence, Explanation, Outcome as VerdictOutcome, PREDICATE};
use crate::flow::world::Freshness;
use crate::flow::world::{
    compatibility, elapsed_us, observer, task_integrity, DiskVerifier, Duration, Entity, Fact,
    FlowLock, Instant, OwnedFixture, Presence, Result, Serialize, Setup, DISK_VERIFIER, UI_ADAPTER,
};
use crate::skill_registry::composition::{
    self, CopyCapabilities, CopyEdge, COPY_START, COPY_STEP_COUNT, COPY_TARGET,
};

const SCHEMA: &str = "reflexcore.world.plan.v1";
const OUTPUT_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Goal {
    #[serde(rename = "fixture.confirm_expected")]
    ConfirmExpected,
    #[serde(rename = "editor.derive_copy")]
    DeriveCopy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    GoalAlreadySatisfied,
    PlanProposed,
    FreshObservationRequired,
    PlanningBlocked,
    NoCompatibleSkillPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    ExpectedConfirmed,
    TrustedCopySelected,
    PredicateFalse,
    CopyNeedsExpected,
    ArtifactPresenceRequired,
    ReconciliationConflict,
    AmbiguousEvidence,
    InsufficientEvidence,
    IncompatibleEvidence,
    RetiredGeneration,
    MissingCapabilities,
    UnsupportedSkillContract,
    RouteUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Applicability {
    CurrentForInspection,
    NoProposal,
    Cancelled,
    ClockInvalid,
    ForeignSession,
    GenerationReplaced,
    GenerationRetired,
    IncompatibleSource,
    Superseded,
    Expired,
    ObservationUnavailable,
}

#[derive(Serialize)]
struct Revision {
    session: String,
    entity: Entity,
    sequence: u64,
    source_compatibility: &'static str,
    ui_adapter: &'static str,
    verifier: DiskVerifier,
    evaluated_us: u64,
    valid_until_us: u64,
    #[serde(skip)]
    capture: u64,
    #[serde(skip)]
    evaluated_at: Instant,
    #[serde(skip)]
    deadline: Instant,
}

impl Revision {
    fn of(evidence: &Evidence<'_>) -> Self {
        let frame = evidence.frame;
        let limits = evidence.freshness;
        let relevant_ms = [
            limits.process_ms,
            limits.window_ms,
            limits.value_ms,
            limits.artifact_ms,
        ]
        .into_iter()
        .min()
        .expect("fixed set of freshness limits");
        let deadline = frame.capture_start + Duration::from_millis(relevant_ms);
        Self {
            session: frame.session.clone(),
            entity: frame.entity.clone(),
            sequence: frame.sequence,
            source_compatibility: frame.source,
            ui_adapter: UI_ADAPTER,
            verifier: frame.reads.verifier,
            evaluated_us: elapsed_us(evidence.checked_at.duration_since(evidence.epoch)),
            valid_until_us: elapsed_us(deadline.duration_since(evidence.epoch)),
            capture: frame.capture,
            evaluated_at: evidence.checked_at,
            deadline,
        }
    }
}

#[derive(Clone, Copy, Serialize)]
struct PlanningFacts {
    predicate: &'static str,
    truth: bool,
    owned_artifact_present: bool,
    available_workflow_capabilities: CopyCapabilities,
}

struct PlannerInput<'a> {
    revision: &'a Revision,
    goal: Goal,
    facts: PlanningFacts,
}

#[derive(Serialize)]
struct Evaluation {
    schema: &'static str,
    authority: &'static str,
    revision: Revision,
    goal: Goal,
    reconciliation: Decision,
    input: Option<PlanningFacts>,
    outcome: Outcome,
    reason: Reason,
    route: Option<Vec<CopyEdge>>,
    #[serde(skip)]
    observation_blockage: Option<crate::flow::world::Reason>,
}

fn truth(decision: Decision) -> Option<bool> {
    if decision.outcome != VerdictOutcome::Agreement {
        return None;
    }
    match decision.reason {
        Explanation::BothMatchExpected => Some(true),
        Explanation::NeitherMatchesExpected => Some(false),
        _ => None,
    }
}

fn refusal(evidence: &Evidence<'_>, decision: Decision) -> (Outcome, Reason) {
    if evidence.retired {
        return (Outcome::PlanningBlocked, Reason::RetiredGeneration);
    }
    if decision.outcome == VerdictOutcome::Disagreement {
        return (Outcome::PlanningBlocked, Reason::ReconciliationConflict);
    }
    if matches!(evidence.projected.owned_window, Fact::Ambiguous { .. })
        || matches!(evidence.projected.output_value, Fact::Ambiguous { .. })
        // Expiry of the previous conclusive observation must not erase a
        // newer explicit ambiguity in the actual frame.
        || matches!(evidence.frame.facts.owned_window, Fact::Ambiguous { .. })
        || matches!(evidence.frame.facts.output_value, Fact::Ambiguous { .. })
    {
        return (Outcome::PlanningBlocked, Reason::AmbiguousEvidence);
    }
    match decision.reason {
        Explanation::IncompatibleVerifier | Explanation::EvidenceBindingMismatch => {
            (Outcome::PlanningBlocked, Reason::IncompatibleEvidence)
        }
        _ => (
            Outcome::FreshObservationRequired,
            Reason::InsufficientEvidence,
        ),
    }
}

fn copy_route(
    candidates: &[CopyEdge],
    trusted: &[CopyEdge; COPY_STEP_COUNT],
    capabilities: CopyCapabilities,
) -> std::result::Result<Vec<CopyEdge>, Reason> {
    if candidates.len() != COPY_STEP_COUNT || candidates.iter().any(|edge| !trusted.contains(edge))
    {
        return Err(Reason::UnsupportedSkillContract);
    }
    if candidates
        .iter()
        .any(|edge| !capabilities.includes(edge.requires))
    {
        return Err(Reason::MissingCapabilities);
    }
    let edges = std::array::from_fn::<_, COPY_STEP_COUNT, _>(|i| {
        let edge = candidates[i];
        (edge.id, edge.from, edge.to, 1)
    });
    let path = crate::agent::plan_edges(COPY_START, COPY_TARGET, &edges)
        .map_err(|_| Reason::RouteUnavailable)?;
    let selected: Vec<_> = path.into_iter().map(|i| candidates[i]).collect();
    if selected.as_slice() != trusted {
        return Err(Reason::RouteUnavailable);
    }
    Ok(selected)
}

fn select(input: PlannerInput<'_>) -> (Outcome, Reason, Option<Vec<CopyEdge>>) {
    if input.revision.evaluated_at > input.revision.deadline {
        return (
            Outcome::FreshObservationRequired,
            Reason::InsufficientEvidence,
            None,
        );
    }
    match (input.goal, input.facts.truth) {
        (Goal::ConfirmExpected, true) => (
            Outcome::GoalAlreadySatisfied,
            Reason::ExpectedConfirmed,
            Some(Vec::new()),
        ),
        (Goal::ConfirmExpected, false) => {
            (Outcome::NoCompatibleSkillPath, Reason::PredicateFalse, None)
        }
        (Goal::DeriveCopy, false) => (Outcome::PlanningBlocked, Reason::CopyNeedsExpected, None),
        (Goal::DeriveCopy, true) if !input.facts.owned_artifact_present => (
            Outcome::PlanningBlocked,
            Reason::ArtifactPresenceRequired,
            None,
        ),
        (Goal::DeriveCopy, true) => {
            let capabilities = input.facts.available_workflow_capabilities;
            let Ok(trusted) = composition::preview_copy(CopyCapabilities::OWNED_WINFORMS_PREVIEW)
            else {
                return (
                    Outcome::NoCompatibleSkillPath,
                    Reason::UnsupportedSkillContract,
                    None,
                );
            };
            match copy_route(&trusted, &trusted, capabilities) {
                Ok(route) => (
                    Outcome::PlanProposed,
                    Reason::TrustedCopySelected,
                    Some(route),
                ),
                Err(reason) => (Outcome::NoCompatibleSkillPath, reason, None),
            }
        }
    }
}

#[derive(Default, Serialize)]
struct TimeParts {
    acquisition_us: u64,
    index_update_ns: u128,
    state_query_ns: u128,
    reconciliation_ns: u128,
    input_ns: u128,
    route_ns: u128,
    applicability_ns: u128,
}

fn evaluate(
    index: &mut Index,
    slot: usize,
    now: Instant,
    goal: Goal,
    capabilities: CopyCapabilities,
    timings: &mut TimeParts,
) -> Result<Evaluation> {
    let start = Instant::now();
    let evidence = index.reconciliation(slot, now)?;
    timings.state_query_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let decision = evidence.decision();
    timings.reconciliation_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let revision = Revision::of(&evidence);
    let input = truth(decision).map(|truth| PlanningFacts {
        predicate: PREDICATE,
        truth,
        owned_artifact_present: matches!(
            evidence.projected.owned_artifact,
            Fact::Known {
                value: Presence::Present
            }
        ),
        available_workflow_capabilities: capabilities,
    });
    timings.input_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let (outcome, reason, route) = match input {
        Some(facts) => select(PlannerInput {
            revision: &revision,
            goal,
            facts,
        }),
        None => {
            let (outcome, reason) = refusal(&evidence, decision);
            (outcome, reason, None)
        }
    };
    timings.route_ns = start.elapsed().as_nanos();
    task_integrity::check_cancel()?;
    Ok(Evaluation {
        schema: SCHEMA,
        authority: "inspection_only",
        revision,
        goal,
        reconciliation: decision,
        observation_blockage: super::super::blockage(evidence.frame.facts.output_value),
        input,
        outcome,
        reason,
        route,
    })
}

impl Evaluation {
    fn applicability(&self, index: &mut Index, slot: usize, now: Instant) -> Applicability {
        use Applicability::*;
        if task_integrity::cancelled() {
            return Cancelled;
        }
        if self.route.is_none() {
            return NoProposal;
        }
        let saved = &self.revision;
        if now < saved.evaluated_at || index.check_clock(now).is_err() {
            return ClockInvalid;
        }
        if index.session != saved.session {
            return ForeignSession;
        }
        // A valid query in this session observes time even when its plan is
        // already expired, superseded or retired. Never resurrect it with
        // a later backward-time inspection.
        index.watermark = now;
        let Some(entry) = index.entries.get(slot) else {
            return ObservationUnavailable;
        };
        if entry.stream.entity != saved.entity {
            return GenerationReplaced;
        }
        if entry.state == State::Disappeared {
            return GenerationRetired;
        }
        let Some(current) = entry.stream.last.as_ref() else {
            return ObservationUnavailable;
        };
        if current.source != saved.source_compatibility
            || current.reads.verifier != saved.verifier
            || current.source != compatibility()
            || current.reads.verifier != DISK_VERIFIER
        {
            return IncompatibleSource;
        }
        if current.sequence != saved.sequence || current.capture != saved.capture {
            return Superseded;
        }
        if now > saved.deadline {
            return Expired;
        }
        let Ok(evidence) = index.reconciliation(slot, now) else {
            return if task_integrity::cancelled() {
                Cancelled
            } else {
                ObservationUnavailable
            };
        };
        if truth(evidence.decision()) != self.input.map(|input| input.truth) {
            return ObservationUnavailable;
        }
        CurrentForInspection
    }
}

#[derive(Serialize)]
struct Sample {
    phase: &'static str,
    planning: Evaluation,
    applicability: Applicability,
    timings: TimeParts,
}

fn collect(index: &mut Index, slot: usize, fixture: &mut OwnedFixture) -> Result<(u64, u128)> {
    let frame = fixture.observe(&index.entries[slot].stream)?;
    let native = frame.capture_us;
    let started = Instant::now();
    index.ingest(frame, started)?;
    Ok((native, started.elapsed().as_nanos()))
}

fn sample(
    index: &mut Index,
    slot: usize,
    goal: Goal,
    phase: &'static str,
    acquisition: (u64, u128),
) -> Result<Sample> {
    let mut timings = TimeParts {
        acquisition_us: acquisition.0,
        index_update_ns: acquisition.1,
        ..TimeParts::default()
    };
    let planning = evaluate(
        index,
        slot,
        Instant::now(),
        goal,
        CopyCapabilities::OWNED_WINFORMS_PREVIEW,
        &mut timings,
    )?;
    let start = Instant::now();
    let applicability = planning.applicability(index, slot, start);
    timings.applicability_ns = start.elapsed().as_nanos();
    Ok(Sample {
        phase,
        planning,
        applicability,
        timings,
    })
}

#[derive(Serialize)]
struct Lifecycle {
    initial_after_expiry: Applicability,
    initial_after_new_frame: Applicability,
    refreshed_after_retirement: Applicability,
    refreshed_after_replacement: Applicability,
}

fn lifecycle(
    index: &mut Index,
    slot: usize,
    fixture: &mut OwnedFixture,
    goal: Goal,
    reports: &mut Vec<Sample>,
    startups: &mut Vec<u64>,
) -> Result<Lifecycle> {
    let deadline = reports[0].planning.revision.deadline;
    while Instant::now() <= deadline {
        task_integrity::check_cancel()?;
        std::thread::sleep(Duration::from_millis(20));
    }
    let initial_after_expiry = reports[0]
        .planning
        .applicability(index, slot, Instant::now());
    reports.push(sample(index, slot, goal, "expired", (0, 0))?);
    let acquisition = collect(index, slot, fixture)?;
    let initial_after_new_frame = reports[0]
        .planning
        .applicability(index, slot, Instant::now());
    reports.push(sample(index, slot, goal, "refreshed", acquisition)?);
    tear_down(fixture)?;
    collect(index, slot, fixture)?;
    let refreshed_after_retirement = reports[2]
        .planning
        .applicability(index, slot, Instant::now());

    let started = Instant::now();
    let (_, mut replacement) = index.open(Some(slot), started, |entity| {
        OwnedFixture::prepare_entity(Setup::Matching, entity)
    })?;
    startups.push(elapsed_us(started.elapsed()));
    let acquisition = collect(index, slot, &mut replacement)?;
    let refreshed_after_replacement =
        reports[2]
            .planning
            .applicability(index, slot, Instant::now());
    reports.push(sample(index, slot, goal, "replacement", acquisition)?);
    Ok(Lifecycle {
        initial_after_expiry,
        initial_after_new_frame,
        refreshed_after_retirement,
        refreshed_after_replacement,
    })
}

#[derive(Serialize)]
struct Report {
    profile: &'static str,
    workflow_adapter: &'static str,
    startup_us: Vec<u64>,
    samples: Vec<Sample>,
    lifecycle: Option<Lifecycle>,
    foreground_preserved: bool,
    model_calls: u8,
}

pub(in crate::flow::world) fn run(args: &[&str]) -> Result<()> {
    const USAGE: &str = "Usage: world plan [matching|mismatching|empty|unreadable|lifecycle] [confirm-expected|derive-copy]";
    let (profile, goal) = match args {
        [] => ("matching", Goal::DeriveCopy),
        [profile] | [profile, "derive-copy"] => (*profile, Goal::DeriveCopy),
        [profile, "confirm-expected"] => (*profile, Goal::ConfirmExpected),
        _ => return Err(USAGE.into()),
    };
    let (setup, profile) = match profile {
        "matching" => (Setup::Matching, "matching"),
        "mismatching" => (Setup::Mismatching, "mismatching"),
        "empty" => (Setup::Empty, "empty"),
        "unreadable" => (Setup::Unreadable, "unreadable"),
        "lifecycle" => (Setup::Matching, "lifecycle"),
        _ => return Err(USAGE.into()),
    };
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let started = Instant::now();
    let mut index = Index::new(Freshness::default(), started)?;
    let (slot, mut fixture) = index.open(None, started, |entity| {
        OwnedFixture::prepare_entity(setup, entity)
    })?;
    let mut startup_us = vec![elapsed_us(started.elapsed())];
    let acquisition = collect(&mut index, slot, &mut fixture)?;
    let mut samples = Vec::with_capacity(4);
    samples.push(sample(&mut index, slot, goal, "initial", acquisition)?);
    let lifecycle = if profile == "lifecycle" {
        Some(lifecycle(
            &mut index,
            slot,
            &mut fixture,
            goal,
            &mut samples,
            &mut startup_us,
        )?)
    } else {
        None
    };
    let report = Report {
        profile,
        workflow_adapter: "winforms-background",
        startup_us,
        samples,
        lifecycle,
        foreground_preserved: foreground == observer::foreground_window(),
        model_calls: 0,
    };
    let json = serde_json::to_string(&report)?;
    if json.len() > OUTPUT_LIMIT {
        return Err("World planning report exceeds its byte limit".into());
    }
    task_integrity::check_cancel()?;
    println!("{json}");
    Ok(())
}

#[path = "planning/router.rs"]
mod router;
pub(in crate::flow::world) use router::route;

#[cfg(test)]
#[path = "planning/tests.rs"]
mod tests;
