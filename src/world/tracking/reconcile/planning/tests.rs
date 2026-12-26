use super::*;
use crate::flow::world::{
    DiskFinding, Facts, Frame, Reason as ObservationReason, SourceReads, ValueFinding,
};

pub(super) fn facts(truth: bool) -> Facts {
    Facts {
        owned_process: Fact::known(Presence::Present),
        owned_window: Fact::known(Presence::Present),
        output_element: Fact::known(Presence::Present),
        output_value: Fact::known(if truth {
            ValueFinding::Expected
        } else {
            ValueFinding::Different
        }),
        owned_artifact: Fact::known(Presence::Present),
        independent_disk: Fact::known(if truth {
            DiskFinding::Match
        } else {
            DiskFinding::NegativeControl
        }),
    }
}

pub(super) fn frame(index: &Index, slot: usize, seq: u64, at: Instant, facts: Facts) -> Frame {
    let binding = (&index.entries[slot].stream).binding(seq, seq);
    Frame {
        binding,
        source: (&index.entries[slot].stream).profile.compatibility(),
        capture: seq,
        session: index.session.clone(),
        entity: index.entries[slot].stream.entity.clone(),
        sequence: seq,
        capture_start: at,
        reads: SourceReads::instant(at, binding, facts),
        capture_unix_ms: 10,
        facts,
        capture_us: 0,
    }
}

pub(super) fn open(index: &mut Index, prior: Option<usize>, at: Instant) -> usize {
    index.open(prior, at, |_| Ok(())).unwrap().0
}

pub(super) fn inspect(index: &mut Index, slot: usize, at: Instant, goal: Goal) -> Evaluation {
    evaluate(
        index,
        slot,
        at,
        goal,
        CopyCapabilities::OWNED_WINFORMS_PREVIEW,
        &mut TimeParts::default(),
    )
    .unwrap()
}

#[test]
fn predicate_truth_controls_empty_plan_and_registered_copy_route() {
    let at = Instant::now();
    let mut index = Index::new(Freshness::default(), at).unwrap();
    let slot = open(&mut index, None, at);
    index
        .ingest(frame(&index, slot, 1, at, facts(true)), at)
        .unwrap();
    let satisfied = inspect(&mut index, slot, at, Goal::ConfirmExpected);
    assert_eq!(satisfied.outcome, Outcome::GoalAlreadySatisfied);
    assert!(satisfied.input.unwrap().truth);
    assert!(satisfied.route.unwrap().is_empty());
    let proposed = inspect(&mut index, slot, at, Goal::DeriveCopy);
    assert_eq!(proposed.outcome, Outcome::PlanProposed);
    assert_eq!(
        proposed.route.as_ref().unwrap(),
        &composition::preview_copy(CopyCapabilities::OWNED_WINFORMS_PREVIEW).unwrap()
    );
    assert_eq!(
        proposed.applicability(&mut index, slot, at),
        Applicability::CurrentForInspection
    );

    // Both comparisons false remains agreement and cannot satisfy the goal.
    let next = at + Duration::from_millis(10);
    index
        .ingest(frame(&index, slot, 2, next, facts(false)), next)
        .unwrap();
    let false_agreement = inspect(&mut index, slot, next, Goal::ConfirmExpected);
    assert_eq!(
        false_agreement.reconciliation.reason,
        Explanation::NeitherMatchesExpected
    );
    assert!(!false_agreement.input.unwrap().truth);
    assert_eq!(false_agreement.outcome, Outcome::NoCompatibleSkillPath);
    assert!(false_agreement.route.is_none());
    assert_eq!(
        inspect(&mut index, slot, next, Goal::DeriveCopy).reason,
        Reason::CopyNeedsExpected
    );

    let report = serde_json::to_string(&proposed).unwrap();
    assert!(report.contains("inspection_only"));
    assert!(run(&[&report]).is_err());
    let path = std::env::temp_dir().join(format!(
        "ReflexCore-plan-{}.json",
        crate::flow::world::new_id()
    ));
    std::fs::write(&path, report).unwrap();
    let old_goal_parser = crate::agent::run(&["plan".into(), path.to_string_lossy().into_owned()]);
    std::fs::remove_file(path).unwrap();
    assert!(old_goal_parser.is_err());
}

#[test]
fn invalidates_exact_revision_when_expired_superseded_retired_or_replaced() {
    let t = Instant::now();
    let mut index = Index::new(Freshness::default(), t).unwrap();
    let slot = open(&mut index, None, t);
    index
        .ingest(frame(&index, slot, 1, t, facts(true)), t)
        .unwrap();
    let initial = inspect(&mut index, slot, t, Goal::DeriveCopy);
    let expired = initial.revision.deadline + Duration::from_micros(1);
    assert_eq!(
        initial.applicability(&mut index, slot, expired),
        Applicability::Expired
    );
    assert_eq!(
        inspect(&mut index, slot, expired, Goal::DeriveCopy).outcome,
        Outcome::FreshObservationRequired
    );
    let at = expired + Duration::from_millis(1);
    index
        .ingest(frame(&index, slot, 2, at, facts(true)), at)
        .unwrap();
    let refreshed = inspect(&mut index, slot, at, Goal::DeriveCopy);
    assert_eq!(
        initial.applicability(&mut index, slot, at),
        Applicability::Superseded
    );

    let later = at + Duration::from_millis(1);
    let retired = Facts {
        owned_window: Fact::Unavailable {
            reason: ObservationReason::WindowDestroyed,
        },
        ..facts(true)
    };
    index
        .ingest(frame(&index, slot, 3, later, retired), later)
        .unwrap();
    assert_eq!(
        refreshed.applicability(&mut index, slot, later),
        Applicability::GenerationRetired
    );
    open(&mut index, Some(slot), later);
    assert_eq!(
        refreshed.applicability(&mut index, slot, later),
        Applicability::GenerationReplaced
    );
    let mut unrelated = Index::new(Freshness::default(), later).unwrap();
    let other = open(&mut unrelated, None, later);
    assert_eq!(
        refreshed.applicability(&mut unrelated, other, later),
        Applicability::ForeignSession
    );
}

#[test]
fn blocks_conflict_ambiguity_lost_ownership_and_changed_verifier() {
    let start = Instant::now();
    let mut index = Index::new(Freshness::default(), start).unwrap();
    let slot = open(&mut index, None, start);
    index
        .ingest(frame(&index, slot, 1, start, facts(true)), start)
        .unwrap();
    let known = inspect(&mut index, slot, start, Goal::DeriveCopy);
    let conflicting = Facts {
        independent_disk: Fact::known(DiskFinding::NegativeControl),
        ..facts(true)
    };
    let at = start + Duration::from_millis(5);
    index
        .ingest(frame(&index, slot, 2, at, conflicting), at)
        .unwrap();
    assert_eq!(
        known.applicability(&mut index, slot, at),
        Applicability::Superseded
    );
    let blocked = inspect(&mut index, slot, at, Goal::DeriveCopy);
    assert_eq!(blocked.reason, Reason::ReconciliationConflict);
    assert!(blocked.input.is_none() && blocked.route.is_none());
    let at = at + Duration::from_millis(5);
    let ambiguous = Facts {
        owned_window: Fact::Ambiguous {
            reason: ObservationReason::OwnershipLost,
        },
        ..facts(true)
    };
    index
        .ingest(frame(&index, slot, 3, at, ambiguous), at)
        .unwrap();
    assert_eq!(
        inspect(&mut index, slot, at, Goal::DeriveCopy).reason,
        Reason::AmbiguousEvidence
    );

    let at = at + Duration::from_millis(5);
    let mut incompatible = frame(&index, slot, 4, at, facts(true));
    incompatible.reads.verifier.version += 1;
    index.ingest(incompatible, at).unwrap();
    assert_eq!(
        known.applicability(&mut index, slot, at),
        Applicability::IncompatibleSource
    );
    assert_eq!(
        inspect(&mut index, slot, at, Goal::DeriveCopy).reason,
        Reason::IncompatibleEvidence
    );
}

#[test]
fn route_checks_require_registered_versions_capabilities_and_stable_order() {
    let allowed = CopyCapabilities::OWNED_WINFORMS_PREVIEW;
    let trusted = composition::preview_copy(allowed).unwrap();
    let mut reversed = trusted;
    reversed.reverse();
    assert_eq!(copy_route(&reversed, &trusted, allowed).unwrap(), trusted);
    let mut foreign = trusted;
    foreign[0].id = "foreign.skill";
    assert_eq!(
        copy_route(&foreign, &trusted, allowed),
        Err(Reason::UnsupportedSkillContract)
    );
    foreign = trusted;
    foreign[0].version += 1;
    assert_eq!(
        copy_route(&foreign, &trusted, allowed),
        Err(Reason::UnsupportedSkillContract)
    );
    assert_eq!(
        copy_route(&trusted, &trusted, CopyCapabilities::VERIFY_ONLY),
        Err(Reason::MissingCapabilities)
    );

    // Equal-cost parallel edges are a synthetic Goal graph, not available in the live route.
    let graph = [
        ("z", COPY_START, COPY_TARGET, 1),
        ("a", COPY_START, COPY_TARGET, 1),
    ];
    let winner = crate::agent::plan_edges(COPY_START, COPY_TARGET, &graph).unwrap();
    assert_eq!(graph[winner[0]].0, "a");
    let reordered = [graph[1], graph[0]];
    let winner = crate::agent::plan_edges(COPY_START, COPY_TARGET, &reordered).unwrap();
    assert_eq!(reordered[winner[0]].0, "a");
}

#[test]
fn cancelled_planning_returns_no_proposal() {
    const TEST_CHILD: &str = "REFLEX_WORLD_PLAN_TEST_CANCEL_CHILD";
    if std::env::var_os(TEST_CHILD).is_some() {
        let at = Instant::now();
        let mut index = Index::new(Freshness::default(), at).unwrap();
        let slot = open(&mut index, None, at);
        index
            .ingest(frame(&index, slot, 1, at, facts(true)), at)
            .unwrap();
        assert!(evaluate(
            &mut index,
            slot,
            at,
            Goal::DeriveCopy,
            CopyCapabilities::OWNED_WINFORMS_PREVIEW,
            &mut TimeParts::default()
        )
        .is_err());
        return;
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "flow::world::tracking::reconcile::planning::tests::cancelled_planning_returns_no_proposal"])
        .env(TEST_CHILD, "1")
        .env("REFLEXCORE_QUEUE_MANIFEST", "invalid-test-claim")
        .status().unwrap();
    assert!(status.success());
}

#[test]
#[ignore = "optimized timing fixture"]
fn benchmark_bounded_planning() {
    use std::mem::size_of;
    const ROUNDS: usize = 4096;
    let at = Instant::now();
    let mut index = Index::new(Freshness::default(), at).unwrap();
    let slot = open(&mut index, None, at);
    index
        .ingest(frame(&index, slot, 1, at, facts(true)), at)
        .unwrap();
    let mut samples: [Vec<u128>; 5] = std::array::from_fn(|_| Vec::with_capacity(ROUNDS));
    for _ in 0..ROUNDS {
        let mut timings = TimeParts::default();
        let e = std::hint::black_box(
            evaluate(
                &mut index,
                slot,
                at,
                Goal::DeriveCopy,
                CopyCapabilities::OWNED_WINFORMS_PREVIEW,
                &mut timings,
            )
            .unwrap(),
        );
        let start = Instant::now();
        std::hint::black_box(e.applicability(&mut index, slot, at));
        for (bucket, ns) in samples.iter_mut().zip([
            timings.state_query_ns,
            timings.reconciliation_ns,
            timings.input_ns,
            timings.route_ns,
            start.elapsed().as_nanos(),
        ]) {
            bucket.push(ns);
        }
    }
    let pairs = samples.each_mut().map(|q| {
        q.sort_unstable();
        [q[ROUNDS / 2], q[ROUNDS * 95 / 100]]
    });
    let e = inspect(&mut index, slot, at, Goal::DeriveCopy);
    let bytes = serde_json::to_vec(&e).unwrap().len();
    let retained = size_of::<Evaluation>()
        + e.revision.session.capacity()
        + e.revision.entity.id.capacity()
        + e.revision.entity.generation.capacity()
        + e.route.as_ref().unwrap().capacity() * size_of::<CopyEdge>();
    println!(
        "{}",
        serde_json::json!({
            "samples":ROUNDS, "state_query_p50_p95_ns":pairs[0], "reconciliation_p50_p95_ns":pairs[1],
            "input_p50_p95_ns":pairs[2], "route_p50_p95_ns":pairs[3], "applicability_p50_p95_ns":pairs[4],
            "serialized_proposal_bytes":bytes, "retained_proposal_bytes":retained,
            "stored_proposals_in_index":0,
        })
    );
}

#[test]
fn expired_applicability_query_advances_session_clock_and_cannot_resurrect() {
    let t = Instant::now();
    let mut index = Index::new(Freshness::default(), t).unwrap();
    let slot = open(&mut index, None, t);
    index
        .ingest(frame(&index, slot, 1, t, facts(true)), t)
        .unwrap();
    let plan = inspect(&mut index, slot, t, Goal::DeriveCopy);
    let expired = plan.revision.deadline + Duration::from_micros(1);
    assert_eq!(
        plan.applicability(&mut index, slot, expired),
        Applicability::Expired
    );
    let earlier = t + Duration::from_micros(1);
    assert_eq!(
        plan.applicability(&mut index, slot, earlier),
        Applicability::ClockInvalid
    );
    assert!(index
        .ingest(frame(&index, slot, 2, earlier, facts(true)), earlier)
        .is_err());
    index
        .ingest(
            frame(
                &index,
                slot,
                2,
                expired + Duration::from_micros(1),
                facts(true),
            ),
            expired + Duration::from_micros(1),
        )
        .unwrap();
}

#[test]
fn expired_confirmation_does_not_hide_latest_raw_ambiguity() {
    let t = Instant::now();
    let mut index = Index::new(
        Freshness {
            value_ms: 100,
            ..Freshness::default()
        },
        t,
    )
    .unwrap();
    let slot = open(&mut index, None, t);
    index
        .ingest(frame(&index, slot, 1, t, facts(true)), t)
        .unwrap();
    let later = t + Duration::from_millis(101);
    let ambiguous = Facts {
        output_element: Fact::Ambiguous {
            reason: ObservationReason::MultipleElements,
        },
        output_value: Fact::Ambiguous {
            reason: ObservationReason::MultipleElements,
        },
        ..facts(true)
    };
    index
        .ingest(frame(&index, slot, 2, later, ambiguous), later)
        .unwrap();
    let evidence = index.reconciliation(slot, later).unwrap();
    assert!(matches!(
        evidence.projected.output_value,
        Fact::Stale { .. }
    ));
    assert!(matches!(
        evidence.frame.facts.output_value,
        Fact::Ambiguous { .. }
    ));
    let plan = inspect(&mut index, slot, later, Goal::DeriveCopy);
    assert_eq!(plan.outcome, Outcome::PlanningBlocked);
    assert_eq!(plan.reason, Reason::AmbiguousEvidence);
    assert!(plan.input.is_none());
    assert!(plan.route.is_none());
}

#[test]
fn unbound_ambiguity_cannot_override_incompatible_evidence() {
    let now = Instant::now();
    for invalid_verifier in [false, true] {
        let mut index = Index::new(Freshness::default(), now).unwrap();
        let slot = open(&mut index, None, now);
        let ambiguous = Facts {
            output_value: Fact::Ambiguous {
                reason: ObservationReason::MultipleElements,
            },
            ..facts(true)
        };
        let mut f = frame(&index, slot, 1, now, ambiguous);
        if invalid_verifier {
            f.reads.verifier.version += 1;
        } else {
            // The structure is deliberately malformed inside the same
            // capture: preserve the planner's defensive refusal path.
            f.reads.disk.finding = Fact::known(DiskFinding::NegativeControl);
        }
        index.ingest(f, now).unwrap();
        let plan = inspect(&mut index, slot, now, Goal::DeriveCopy);
        assert_eq!(plan.reason, Reason::IncompatibleEvidence);
        assert!(plan.input.is_none() && plan.route.is_none());
    }
}

// The inspection-only planner uses the reconciled predicate and current
// artifact, not an old output-element handle. Isolate each required TTL so
// a missing member of the revision's minimum cannot be hidden by a tie.
#[test]
fn each_required_freshness_deadline_is_inclusive_and_blocks_the_next_microsecond() {
    let long = Freshness {
        process_ms: 5000,
        window_ms: 5000,
        element_ms: 5000,
        value_ms: 5000,
        artifact_ms: 5000,
    };
    let cases = [
        (
            "process",
            Freshness {
                process_ms: 100,
                ..long
            },
            Explanation::OwnershipExpired,
        ),
        (
            "window",
            Freshness {
                window_ms: 100,
                ..long
            },
            Explanation::OwnershipExpired,
        ),
        (
            "value",
            Freshness {
                value_ms: 100,
                ..long
            },
            Explanation::UiExpired,
        ),
        (
            "artifact_and_disk",
            Freshness {
                artifact_ms: 100,
                ..long
            },
            Explanation::DiskExpired,
        ),
    ];
    for (name, freshness, reason) in cases {
        for goal in [Goal::ConfirmExpected, Goal::DeriveCopy] {
            let at = Instant::now();
            let mut index = Index::new(freshness, at).unwrap();
            let slot = open(&mut index, None, at);
            index
                .ingest(frame(&index, slot, 1, at, facts(true)), at)
                .unwrap();
            let held = inspect(&mut index, slot, at, goal);
            let expected = match goal {
                Goal::ConfirmExpected => Outcome::GoalAlreadySatisfied,
                Goal::DeriveCopy => Outcome::PlanProposed,
            };
            assert_eq!(held.outcome, expected, "{name}/{goal:?}");
            let deadline = at + Duration::from_millis(100);
            assert_eq!(held.revision.deadline, deadline, "{name}/{goal:?}");
            assert_eq!(held.revision.valid_until_us, 100_000, "{name}/{goal:?}");

            // The documented TTL is inclusive in the existing fact model.
            let boundary = inspect(&mut index, slot, deadline, goal);
            assert_eq!(boundary.outcome, expected, "{name}/{goal:?}");
            assert_eq!(
                held.applicability(&mut index, slot, deadline),
                Applicability::CurrentForInspection,
                "{name}/{goal:?}"
            );

            let expired = deadline + Duration::from_micros(1);
            assert_eq!(
                held.applicability(&mut index, slot, expired),
                Applicability::Expired,
                "{name}/{goal:?}"
            );
            let after_expiry = inspect(&mut index, slot, expired, goal);
            assert_eq!(after_expiry.reconciliation.reason, reason, "{name}/{goal:?}");
            assert_eq!(
                after_expiry.outcome,
                Outcome::FreshObservationRequired,
                "{name}/{goal:?}"
            );
            assert!(after_expiry.input.is_none() && after_expiry.route.is_none());

            // Recovery is a new capture, not renewal of the old proposal.
            let recovered_at = expired + Duration::from_micros(1);
            index
                .ingest(frame(&index, slot, 2, recovered_at, facts(true)), recovered_at)
                .unwrap();
            let recovered = inspect(&mut index, slot, recovered_at, goal);
            assert_eq!(recovered.outcome, expected, "{name}/{goal:?}");
            assert_eq!(
                held.applicability(&mut index, slot, recovered_at),
                Applicability::Superseded,
                "{name}/{goal:?}"
            );
        }
    }
}

#[test]
fn independent_predicate_ttl_and_capture_coherence_boundaries() {
    let long = Freshness {
        process_ms: 5000,
        window_ms: 5000,
        element_ms: 5000,
        value_ms: 5000,
        artifact_ms: 5000,
    };
    let at = Instant::now();
    let mut index = Index::new(
        Freshness {
            element_ms: 100,
            ..long
        },
        at,
    )
    .unwrap();
    let slot = open(&mut index, None, at);
    index
        .ingest(frame(&index, slot, 1, at, facts(true)), at)
        .unwrap();
    let held = inspect(&mut index, slot, at, Goal::DeriveCopy);
    let expired_element = at + Duration::from_micros(100_001);
    {
        let evidence = index.reconciliation(slot, expired_element).unwrap();
        assert!(matches!(
            evidence.projected.output_element,
            Fact::Stale {
                reason: ObservationReason::FreshnessExpired
            }
        ));
        assert_eq!(
            evidence.projected.output_value,
            Fact::known(ValueFinding::Expected)
        );
        assert_eq!(evidence.decision().reason, Explanation::BothMatchExpected);
    }
    assert_eq!(
        held.applicability(&mut index, slot, expired_element),
        Applicability::CurrentForInspection
    );
    let current = inspect(&mut index, slot, expired_element, Goal::DeriveCopy);
    assert_eq!(current.outcome, Outcome::PlanProposed);
    assert_eq!(current.revision.valid_until_us, 5_000_000);
    assert_eq!(current.authority, "inspection_only");

    // Independently of the long TTLs, the read intervals must have a
    // maximum 750 ms capture span. Check exact equality and one microsecond
    // beyond without waiting or touching a live fixture.
    for (span_us, expected) in [(750_000, true), (750_001, false)] {
        let mut index = Index::new(long, at).unwrap();
        let slot = open(&mut index, None, at);
        let mut sample = frame(&index, slot, 1, at, facts(true));
        let checked_at = at + Duration::from_micros(span_us);
        sample.reads.ownership_at = checked_at;
        sample.capture_us = span_us;
        index.ingest(sample, checked_at).unwrap();
        let plan = inspect(&mut index, slot, checked_at, Goal::DeriveCopy);
        if expected {
            assert_eq!(plan.reconciliation.reason, Explanation::BothMatchExpected);
            assert_eq!(plan.outcome, Outcome::PlanProposed);
            assert!(plan.input.is_some() && plan.route.is_some());
        } else {
            assert_eq!(plan.reconciliation.reason, Explanation::OutsideCaptureWindow);
            assert_eq!(plan.outcome, Outcome::FreshObservationRequired);
            assert!(plan.input.is_none() && plan.route.is_none());
        }
    }
}
