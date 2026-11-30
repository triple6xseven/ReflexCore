//! Reflex-first advice over process-local World State. No mutation dispatch.
use super::*;
use crate::flow::world::{
    Reason as ObservationReason, WORKER_EXIT_ALLOWANCE_MS, WORKER_TIMEOUT_MS,
};

#[path = "deep.rs"]
mod deep;
#[path = "focused.rs"]
mod focused;

const SCHEMA: &str = "reflexcore.cognitive.route.v1";
const CAPTURE_ALLOWANCE_MS: u64 = WORKER_TIMEOUT_MS + WORKER_EXIT_ALLOWANCE_MS + 100;
const DEADLINE_MS: u64 = 6_000;
const MAX_REFRESH: u8 = 1;
const MAX_PLANS: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Route {
    ReflexSatisfied,
    ReflexPlan,
    RefreshObservation,
    ReasoningRequired,
    Blocked,
    Unsupported,
    BudgetExhausted,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Why {
    Satisfied,
    TrustedPlan,
    EvidenceExpired,
    ProviderTimeout,
    ProviderUnavailable,
    MissingEvidence,
    UnreadableEvidence,
    IncoherentEvidence,
    EvidenceConflict,
    AmbiguousOwner,
    OwnershipUnavailable,
    GenerationRetired,
    GenerationReplaced,
    IncompatibleEvidence,
    Superseded,
    PreconditionsUnmet,
    MissingCapabilities,
    UnsupportedGoal,
    UnsupportedContract,
    UnsupportedRequestedEffect,
    AuthorizationRequired,
    DeterministicRouteUnavailable,
    SemanticPreference,
    AcquisitionFailed,
    BudgetExhausted,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
struct Decision {
    outcome: Route,
    reason: Why,
}

impl Decision {
    const CANCELLED: Self = Self::new(Route::Cancelled, Why::Cancelled);
    const EXHAUSTED: Self = Self::new(Route::BudgetExhausted, Why::BudgetExhausted);

    const fn new(outcome: Route, reason: Why) -> Self {
        Self { outcome, reason }
    }

    const fn blocked(reason: Why) -> Self {
        Self::new(Route::Blocked, reason)
    }
}

#[derive(Clone, Copy, Serialize)]
struct Limits {
    deadline_ms: u64,
    capture_allowance_ms: u64,
    refresh_count: u8,
    planning_iterations: u8,
    model_calls: u8,
    input_tokens: u32,
    output_tokens: u32,
}

#[derive(Default, Serialize)]
struct Usage {
    observations_started: u8,
    refreshes_started: u8,
    planning_iterations: u8,
    model_calls: u8,
    input_tokens: u32,
    output_tokens: u32,
}

struct Budget {
    deadline: Instant,
    limits: Limits,
    used: Usage,
}

impl Budget {
    fn new(start: Instant, allow_refresh: bool) -> Self {
        Self {
            deadline: start + Duration::from_millis(DEADLINE_MS),
            limits: Limits {
                deadline_ms: DEADLINE_MS,
                capture_allowance_ms: CAPTURE_ALLOWANCE_MS,
                refresh_count: u8::from(allow_refresh).min(MAX_REFRESH),
                planning_iterations: MAX_PLANS,
                model_calls: 0,
                input_tokens: 0,
                output_tokens: 0,
            },
            used: Usage::default(),
        }
    }

    fn check(&self, now: Instant, cancelled: bool) -> std::result::Result<(), Decision> {
        if cancelled {
            Err(Decision::CANCELLED)
        } else if now >= self.deadline {
            Err(Decision::EXHAUSTED)
        } else {
            Ok(())
        }
    }

    fn reserve_observation(
        &mut self,
        now: Instant,
        cancelled: bool,
        refresh: bool,
    ) -> std::result::Result<(), Decision> {
        self.check(now, cancelled)?;
        let expected_prior = u8::from(refresh);
        if self.used.observations_started != expected_prior
            || (refresh && self.used.refreshes_started >= self.limits.refresh_count)
            || self.deadline.duration_since(now)
                < Duration::from_millis(self.limits.capture_allowance_ms)
        {
            return Err(Decision::EXHAUSTED);
        }
        self.used.observations_started += 1;
        self.used.refreshes_started += expected_prior;
        Ok(())
    }

    fn reserve_plan(&mut self, now: Instant, cancelled: bool) -> std::result::Result<(), Decision> {
        self.check(now, cancelled)?;
        if self.used.planning_iterations >= self.limits.planning_iterations {
            return Err(Decision::EXHAUSTED);
        }
        self.used.planning_iterations += 1;
        Ok(())
    }
}

fn refusal_for_applicability(state: Applicability) -> Decision {
    match state {
        Applicability::Cancelled => Decision::CANCELLED,
        Applicability::GenerationReplaced => Decision::blocked(Why::GenerationReplaced),
        Applicability::GenerationRetired => Decision::blocked(Why::GenerationRetired),
        Applicability::Superseded => Decision::blocked(Why::Superseded),
        Applicability::Expired => Decision::new(Route::RefreshObservation, Why::EvidenceExpired),
        Applicability::ObservationUnavailable => Decision::blocked(Why::OwnershipUnavailable),
        _ => Decision::blocked(Why::IncompatibleEvidence),
    }
}

fn policy(planning: &Evaluation, applicability: Applicability) -> Decision {
    let blocked = Decision::blocked;
    let refresh = |reason| Decision::new(Route::RefreshObservation, reason);
    match planning.reason {
        Reason::ExpectedConfirmed | Reason::TrustedCopySelected => {
            if applicability != Applicability::CurrentForInspection {
                return refusal_for_applicability(applicability);
            }
            if !planning.input.is_some_and(|facts| facts.truth) {
                return blocked(Why::PreconditionsUnmet);
            }
            match planning.outcome {
                Outcome::GoalAlreadySatisfied => {
                    Decision::new(Route::ReflexSatisfied, Why::Satisfied)
                }
                Outcome::PlanProposed => Decision::new(Route::ReflexPlan, Why::TrustedPlan),
                _ => blocked(Why::IncompatibleEvidence),
            }
        }
        Reason::InsufficientEvidence => match planning.reconciliation.reason {
            Explanation::OwnershipExpired | Explanation::UiUnavailable | Explanation::UiExpired
                if planning.observation_blockage == Some(ObservationReason::ProviderTimeout) =>
            {
                refresh(Why::ProviderTimeout)
            }
            Explanation::OwnershipExpired
            | Explanation::UiExpired
            | Explanation::DiskExpired
            | Explanation::BothMatchExpected => refresh(Why::EvidenceExpired),
            Explanation::ArtifactMissing => refresh(Why::MissingEvidence),
            Explanation::ArtifactUnreadable => refresh(Why::UnreadableEvidence),
            Explanation::OutsideCaptureWindow => refresh(Why::IncoherentEvidence),
            Explanation::UiUnavailable => match planning.observation_blockage {
                Some(ObservationReason::ProviderFailure) => refresh(Why::ProviderUnavailable),
                _ => blocked(Why::MissingEvidence),
            },
            Explanation::OwnershipUnconfirmed => blocked(Why::OwnershipUnavailable),
            _ => blocked(Why::MissingEvidence),
        },
        Reason::ReconciliationConflict => blocked(Why::EvidenceConflict),
        Reason::AmbiguousEvidence => blocked(Why::AmbiguousOwner),
        Reason::RetiredGeneration => blocked(Why::GenerationRetired),
        Reason::IncompatibleEvidence => blocked(Why::IncompatibleEvidence),
        Reason::MissingCapabilities => blocked(Why::MissingCapabilities),
        Reason::UnsupportedSkillContract => {
            Decision::new(Route::Unsupported, Why::UnsupportedContract)
        }
        Reason::RouteUnavailable => unresolved_route(
            planning.goal,
            planning
                .input
                .is_some_and(|facts| facts.truth && facts.owned_artifact_present),
        ),
        Reason::PredicateFalse | Reason::CopyNeedsExpected | Reason::ArtifactPresenceRequired => {
            blocked(Why::PreconditionsUnmet)
        }
    }
}

fn unresolved_route(goal: Goal, compatible_preconditions: bool) -> Decision {
    if goal == Goal::DeriveCopy && compatible_preconditions {
        Decision::new(Route::ReasoningRequired, Why::DeterministicRouteUnavailable)
    } else {
        Decision::new(Route::Unsupported, Why::UnsupportedContract)
    }
}

#[derive(Default, Serialize)]
struct RoutingTimes {
    fixture_startup_us: u64,
    total_us: u64,
    policy_ns: u128,
    budget_ns: u128,
    ownership_ns: u128,
    observation_us: [Option<u64>; 2],
    planning: [TimeParts; 2],
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    authority: &'static str,
    profile: &'static str,
    supported_goal: Option<Goal>,
    decision: Decision,
    initial_decision: Option<Decision>,
    planning: Option<Evaluation>,
    previous_sequence: Option<u64>,
    previous_applicability: Option<Applicability>,
    limits: Limits,
    usage: Usage,
    remaining_refreshes: u8,
    remaining_ms: u64,
    timings: RoutingTimes,
    routing_storage_floor_bytes: usize,
    foreground_preserved: bool,
}

struct Session {
    index: Index,
    fixture: OwnedFixture,
    slot: usize,
    goal: Goal,
    budget: Budget,
    times: RoutingTimes,
}

impl Session {
    fn ownership(&mut self, revision: &Revision) -> std::result::Result<(), Decision> {
        let start = Instant::now();
        let entry = &self.index.entries[self.slot];
        let result = if self.index.session != revision.session {
            Err(Decision::blocked(Why::IncompatibleEvidence))
        } else if entry.stream.entity != revision.entity || self.fixture.entity != revision.entity {
            Err(Decision::blocked(Why::GenerationReplaced))
        } else if entry.state == State::Disappeared {
            Err(Decision::blocked(Why::GenerationRetired))
        } else if !entry
            .stream
            .last
            .as_ref()
            .is_some_and(|frame| frame.sequence == revision.sequence)
        {
            Err(Decision::blocked(Why::Superseded))
        } else {
            match self.fixture.identity().1 {
                Fact::Known { .. } => Ok(()),
                Fact::Ambiguous { .. } => Err(Decision::blocked(Why::AmbiguousOwner)),
                Fact::Unavailable { .. } => Err(Decision::blocked(Why::GenerationRetired)),
                _ => Err(Decision::blocked(Why::OwnershipUnavailable)),
            }
        };
        self.times.ownership_ns += start.elapsed().as_nanos();
        result
    }

    fn capture(&mut self, refresh: bool) -> std::result::Result<(), Decision> {
        let cancelled = task_integrity::cancelled();
        let start = Instant::now();
        let permission = self.budget.reserve_observation(start, cancelled, refresh);
        self.times.budget_ns += start.elapsed().as_nanos();
        permission?;
        let collected = collect(&mut self.index, self.slot, &mut self.fixture);
        self.budget
            .check(Instant::now(), task_integrity::cancelled())?;
        let (native, update) = collected.map_err(|_| Decision::blocked(Why::AcquisitionFailed))?;
        self.times.observation_us[usize::from(refresh)] = Some(native);
        self.times.planning[usize::from(refresh)].index_update_ns = update;
        Ok(())
    }

    fn assess(
        &mut self,
        ordinal: usize,
        capabilities: CopyCapabilities,
    ) -> std::result::Result<(Decision, Evaluation), Decision> {
        let cancelled = task_integrity::cancelled();
        let start = Instant::now();
        let permission = self.budget.reserve_plan(start, cancelled);
        self.times.budget_ns += start.elapsed().as_nanos();
        permission?;
        let timing = &mut self.times.planning[ordinal];
        let assessment = evaluate(
            &mut self.index,
            self.slot,
            Instant::now(),
            self.goal,
            capabilities,
            timing,
        );
        self.budget
            .check(Instant::now(), task_integrity::cancelled())?;
        let evaluation = assessment.map_err(|_| Decision::blocked(Why::IncompatibleEvidence))?;
        let at = Instant::now();
        let applicability = evaluation.applicability(&mut self.index, self.slot, at);
        timing.applicability_ns = at.elapsed().as_nanos();
        let at = Instant::now();
        let mut decision = policy(&evaluation, applicability);
        self.times.policy_ns += at.elapsed().as_nanos();
        if matches!(
            decision.outcome,
            Route::ReflexSatisfied
                | Route::ReflexPlan
                | Route::RefreshObservation
                | Route::ReasoningRequired
        ) {
            if let Err(refusal) = self.ownership(&evaluation.revision) {
                decision = refusal;
            } else if matches!(
                decision.outcome,
                Route::ReflexSatisfied | Route::ReflexPlan | Route::ReasoningRequired
            ) && Instant::now() > evaluation.revision.deadline
            {
                decision = Decision::new(Route::RefreshObservation, Why::EvidenceExpired);
            }
        }
        self.budget
            .check(Instant::now(), task_integrity::cancelled())?;
        Ok((decision, evaluation))
    }
}

pub(in crate::flow::world) fn route(args: &[String]) -> Result<()> {
    const USAGE: &str = "Usage: cognitive route [matching|empty|unreadable|conflict|expired|retired|capability|budget|reasoning-policy] [derive-copy|confirm-expected|execute-copy] [--refresh]";
    if args.first().is_some_and(|command| command == "focused") {
        return focused::run(&args[1..]);
    }
    if args.first().is_some_and(|command| command == "deep") {
        return deep::run(&args[1..]);
    }
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let Some(("route", params)) = args.split_first().map(|(s, p)| (*s, p)) else {
        return Err(USAGE.into());
    };
    let (params, refresh) = if params.last() == Some(&"--refresh") {
        (&params[..params.len() - 1], true)
    } else {
        (params, false)
    };
    let (profile, requested) = match params {
        [] => ("matching", "derive-copy"),
        [profile] => (*profile, "derive-copy"),
        [profile, goal] => (*profile, *goal),
        _ => return Err(USAGE.into()),
    };
    let (profile, setup) = match profile {
        "matching" => ("matching", Setup::Matching),
        "expired" => ("expired", Setup::Matching),
        "retired" => ("retired", Setup::Matching),
        "capability" => ("capability", Setup::Matching),
        "budget" => ("budget", Setup::Matching),
        "reasoning-policy" => ("reasoning-policy", Setup::Matching),
        "empty" => ("empty", Setup::Empty),
        "unreadable" => ("unreadable", Setup::Unreadable),
        "conflict" => ("conflict", Setup::Mismatching),
        _ => return Err(USAGE.into()),
    };
    let goal = match requested {
        "derive-copy" | "execute-copy" => Some(Goal::DeriveCopy),
        "confirm-expected" => Some(Goal::ConfirmExpected),
        _ => None,
    };
    let foreground = observer::foreground_window();
    let start = Instant::now();
    let mut report = Report {
        schema: SCHEMA,
        authority: "inspection_only",
        profile,
        supported_goal: goal,
        decision: Decision::CANCELLED,
        initial_decision: None,
        planning: None,
        previous_sequence: None,
        previous_applicability: None,
        limits: Budget::new(start, refresh).limits,
        usage: Usage::default(),
        remaining_refreshes: u8::from(refresh),
        remaining_ms: DEADLINE_MS,
        timings: RoutingTimes::default(),
        routing_storage_floor_bytes: std::mem::size_of::<Session>() + std::mem::size_of::<Report>(),
        foreground_preserved: false,
    };
    if !task_integrity::cancelled() {
        report.decision = match goal {
            None => Decision::new(Route::Unsupported, Why::UnsupportedGoal),
            Some(_) if requested == "execute-copy" => Decision::blocked(Why::AuthorizationRequired),
            // Explicitly synthetic policy demonstration. It emits no planning evidence.
            Some(goal) if profile == "reasoning-policy" => unresolved_route(goal, true),
            Some(_) if profile == "budget" => {
                report.limits.deadline_ms = 0;
                report.remaining_ms = 0;
                let mut exhausted = Budget {
                    deadline: start,
                    limits: report.limits,
                    used: Usage::default(),
                };
                exhausted
                    .reserve_observation(Instant::now(), task_integrity::cancelled(), false)
                    .unwrap_err()
            }
            Some(goal) => run_owned(profile, setup, goal, refresh, &mut report)?,
        };
    }
    if task_integrity::cancelled() {
        report.decision = Decision::CANCELLED;
    }
    if let Some(plan) = &mut report.planning {
        if !matches!(
            report.decision.outcome,
            Route::ReflexSatisfied | Route::ReflexPlan
        ) {
            plan.route = None;
        }
        report.routing_storage_floor_bytes += plan.revision.session.capacity()
            + plan.revision.entity.id.capacity()
            + plan.route.as_ref().map_or(0, |route| {
                route.capacity() * std::mem::size_of::<CopyEdge>()
            });
    }
    report.timings.total_us = elapsed_us(start.elapsed());
    report.foreground_preserved = observer::foreground_window() == foreground;
    let json = serde_json::to_string(&report)?;
    if json.len() > OUTPUT_LIMIT {
        return Err("Cognitive route report exceeds its byte limit".into());
    }
    println!("{json}");
    Ok(())
}

fn open_fixture(setup: Setup) -> Result<Option<(Index, usize, OwnedFixture, u64)>> {
    let start = Instant::now();
    let mut index = Index::new(Freshness::default(), start)?;
    let prepared = index.open(None, start, |entity| {
        OwnedFixture::prepare_entity(setup, entity)
    });
    if task_integrity::cancelled() {
        return Ok(None);
    }
    let (slot, fixture) = prepared?;
    Ok(Some((index, slot, fixture, elapsed_us(start.elapsed()))))
}

fn run_owned(
    profile: &str,
    setup: Setup,
    goal: Goal,
    refresh: bool,
    report: &mut Report,
) -> Result<Decision> {
    let _lock = FlowLock::acquire()?;
    let Some((index, slot, fixture, startup)) = open_fixture(setup)? else {
        return Ok(Decision::CANCELLED);
    };
    let mut session = Session {
        index,
        fixture,
        slot,
        goal,
        budget: Budget::new(Instant::now(), refresh),
        times: RoutingTimes {
            fixture_startup_us: startup,
            ..RoutingTimes::default()
        },
    };
    let decision = evaluate_owned(profile, refresh, report, &mut session);
    report.remaining_ms = session
        .budget
        .deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u64;
    report.remaining_refreshes =
        session.budget.limits.refresh_count - session.budget.used.refreshes_started;
    report.limits = session.budget.limits;
    report.usage = session.budget.used;
    report.timings = session.times;
    match decision {
        Ok(decision) | Err(decision) => Ok(decision),
    }
}

fn evaluate_owned(
    profile: &str,
    refresh: bool,
    report: &mut Report,
    session: &mut Session,
) -> std::result::Result<Decision, Decision> {
    session.capture(false)?;
    if profile == "expired" {
        let deadline = session.index.entries[session.slot]
            .stream
            .last
            .as_ref()
            .expect("a successful capture establishes the frame")
            .capture_start
            + Duration::from_millis(
                session
                    .index
                    .freshness
                    .process_ms
                    .min(session.index.freshness.window_ms)
                    .min(session.index.freshness.value_ms)
                    .min(session.index.freshness.artifact_ms),
            );
        while Instant::now() <= deadline {
            session
                .budget
                .check(Instant::now(), task_integrity::cancelled())?;
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let capabilities = if profile == "capability" {
        CopyCapabilities::VERIFY_ONLY
    } else {
        CopyCapabilities::OWNED_WINFORMS_PREVIEW
    };
    let (decision, plan) = session.assess(0, capabilities)?;
    report.planning = Some(plan);
    let plan = report.planning.as_ref().expect("assessment retained");
    if profile == "retired" {
        tear_down(&mut session.fixture).map_err(|_| Decision::blocked(Why::AcquisitionFailed))?;
        session
            .budget
            .check(Instant::now(), task_integrity::cancelled())?;
        return Ok(session
            .ownership(&plan.revision)
            .err()
            .unwrap_or(Decision::blocked(Why::IncompatibleEvidence)));
    }
    if decision.outcome != Route::RefreshObservation || !refresh {
        return Ok(decision);
    }
    report.initial_decision = Some(decision);
    report.previous_sequence = Some(plan.revision.sequence);
    session.ownership(&plan.revision)?;
    session.capture(true)?;
    // collect accepted the next frame in the same stream.
    report.previous_applicability = Some(Applicability::Superseded);
    // A new frame invalidates the old proposal even when the new facts agree.
    report.planning = None;
    let (mut decision, plan) = session.assess(1, capabilities)?;
    if decision.outcome == Route::RefreshObservation {
        decision.outcome = Route::Blocked;
    }
    report.planning = Some(plan);
    Ok(decision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::world::tracking::reconcile::planning::tests::{facts, frame, inspect, open};

    #[test]
    fn decisions_preserve_truth_capabilities_and_refusal_precedence() {
        let now = Instant::now();
        let mut index = Index::new(Freshness::default(), now).unwrap();
        let slot = open(&mut index, None, now);
        index
            .ingest(frame(&index, slot, 1, now, facts(true)), now)
            .unwrap();
        let mut plan = inspect(&mut index, slot, now, Goal::DeriveCopy);
        let decide = |plan: &Evaluation| policy(plan, Applicability::CurrentForInspection);
        assert_eq!(
            decide(&plan),
            Decision::new(Route::ReflexPlan, Why::TrustedPlan)
        );
        assert_eq!(decide(&plan), decide(&plan));
        assert_eq!(policy(&plan, Applicability::Cancelled), Decision::CANCELLED);
        assert_eq!(
            policy(&plan, Applicability::GenerationReplaced),
            Decision::blocked(Why::GenerationReplaced)
        );
        assert_eq!(
            policy(&plan, Applicability::Superseded),
            Decision::blocked(Why::Superseded)
        );
        let denied = evaluate(
            &mut index,
            slot,
            now,
            Goal::DeriveCopy,
            CopyCapabilities::VERIFY_ONLY,
            &mut TimeParts::default(),
        )
        .unwrap();
        assert_eq!(decide(&denied), Decision::blocked(Why::MissingCapabilities));
        // Synthetic planner failure. The current Windows fixture graph has a deterministic route.
        plan.route = None;
        plan.outcome = Outcome::NoCompatibleSkillPath;
        plan.reason = Reason::RouteUnavailable;
        assert_eq!(
            decide(&plan),
            Decision::new(Route::ReasoningRequired, Why::DeterministicRouteUnavailable)
        );
        assert_eq!(Budget::new(now, true).limits.model_calls, 0);
        let next = now + Duration::from_millis(1);
        index
            .ingest(frame(&index, slot, 2, next, facts(false)), next)
            .unwrap();
        let neither = inspect(&mut index, slot, next, Goal::ConfirmExpected);
        assert_eq!(decide(&neither), Decision::blocked(Why::PreconditionsUnmet));
    }

    #[test]
    fn one_budget_cannot_retry_reset_or_override_cancellation() {
        let now = Instant::now();
        let mut budget = Budget::new(now, true);
        assert_eq!(
            budget.reserve_observation(now, false, true),
            Err(Decision::EXHAUSTED)
        );
        budget.reserve_observation(now, false, false).unwrap();
        assert_eq!(
            budget.reserve_observation(now, true, true),
            Err(Decision::CANCELLED)
        );
        assert_eq!(budget.used.refreshes_started, 0);
        budget.reserve_observation(now, false, true).unwrap();
        assert_eq!(
            budget.reserve_observation(now, false, true),
            Err(Decision::EXHAUSTED)
        );
        let late = now + Duration::from_millis(DEADLINE_MS);
        assert_eq!(budget.reserve_plan(late, true), Err(Decision::CANCELLED));
        assert_eq!(budget.reserve_plan(late, false), Err(Decision::EXHAUSTED));
        for _ in 0..MAX_PLANS {
            budget.reserve_plan(now, false).unwrap();
        }
        assert_eq!(budget.reserve_plan(now, false), Err(Decision::EXHAUSTED));
        let mut nearly_expired = Budget::new(now, true);
        let at = late - Duration::from_millis(CAPTURE_ALLOWANCE_MS - 1);
        assert_eq!(
            nearly_expired.reserve_observation(at, false, false),
            Err(Decision::EXHAUSTED)
        );
    }

    #[test]
    #[ignore = "requires an unlocked Windows desktop"]
    fn live_router_ambiguity_refuses_refresh_and_prior_revision() {
        let _lock = FlowLock::acquire().unwrap();
        let foreground = observer::foreground_window();
        let now = Instant::now();
        let mut index = Index::new(Freshness::default(), now).unwrap();
        let (slot, fixture) = index
            .open(None, now, |entity| {
                OwnedFixture::prepare_entity(Setup::Matching, entity)
            })
            .unwrap();
        let mut session = Session {
            index,
            fixture,
            slot,
            goal: Goal::DeriveCopy,
            budget: Budget::new(Instant::now(), true),
            times: RoutingTimes::default(),
        };
        session.capture(false).unwrap();
        // This test binary is a Rust test harness, so UIA cannot start a
        // CLI worker here. The release CLI qualification covers actual plans.
        let (_, original) = session
            .assess(0, CopyCapabilities::OWNED_WINFORMS_PREVIEW)
            .unwrap();
        assert_eq!(session.ownership(&original.revision), Ok(()));
        let foreign = crate::flow::world::tests::same_title_fixture();
        assert_eq!(
            session.ownership(&original.revision),
            Err(Decision::blocked(Why::AmbiguousOwner))
        );
        assert_eq!(session.budget.used.refreshes_started, 0);
        drop(foreign);
        // Provisioning and lifecycle probes are outside the routing request.
        tear_down(&mut session.fixture).unwrap();
        assert_eq!(
            session.ownership(&original.revision),
            Err(Decision::blocked(Why::GenerationRetired))
        );
        collect(&mut session.index, slot, &mut session.fixture).unwrap();
        let (_, replacement) = session
            .index
            .open(Some(slot), Instant::now(), |entity| {
                OwnedFixture::prepare_entity(Setup::Matching, entity)
            })
            .unwrap();
        session.fixture = replacement;
        assert_eq!(
            session.ownership(&original.revision),
            Err(Decision::blocked(Why::GenerationReplaced))
        );
        assert_eq!(foreground, observer::foreground_window());
    }
}
