use super::*;
use crate::flow::world::{Presence, SourceReads};

fn facts(ui: Fact<ValueFinding>, disk: Fact<DiskFinding>) -> Facts {
    Facts {
        owned_process: Fact::known(Presence::Present),
        owned_window: Fact::known(Presence::Present),
        output_element: Fact::known(Presence::Present),
        output_value: ui,
        owned_artifact: Fact::known(Presence::Present),
        independent_disk: disk,
    }
}

fn frame(
    index: &Index,
    slot: usize,
    sequence: u64,
    capture: u64,
    at: Instant,
    facts: Facts,
) -> Frame {
    let binding = (&index.entries[slot].stream).binding(sequence, capture);
    Frame {
        binding,
        source: (&index.entries[slot].stream).profile.compatibility(),
        capture,
        session: index.session.clone(),
        entity: index.entries[slot].stream.entity.clone(),
        sequence,
        capture_start: at,
        reads: SourceReads::instant(at, binding, facts),
        capture_unix_ms: 1,
        facts,
        capture_us: 0,
    }
}

fn open(index: &mut Index, prior: Option<usize>, at: Instant) -> usize {
    index.open(prior, at, |_| Ok(())).unwrap().0
}

fn decision(index: &mut Index, slot: usize, at: Instant) -> Decision {
    index.reconciliation(slot, at).unwrap().decision()
}

const EXPECTED_UI: Fact<ValueFinding> = Fact::Known {
    value: ValueFinding::Expected,
};
const OTHER_UI: Fact<ValueFinding> = Fact::Known {
    value: ValueFinding::Different,
};
const DISK_MATCH: Fact<DiskFinding> = Fact::Known {
    value: DiskFinding::Match,
};
const DISK_NEGATIVE: Fact<DiskFinding> = Fact::Known {
    value: DiskFinding::NegativeControl,
};

#[test]
fn compares_only_the_expected_value_predicate_and_keeps_original_findings() {
    use Explanation::*;
    use Outcome::*;
    let base = Instant::now();
    let mut index = Index::new(Freshness::default(), base).unwrap();
    let slot = open(&mut index, None, base);
    let mut history = Vec::new();
    for (i, (ui, disk, outcome, reason)) in [
        (
            EXPECTED_UI,
            DISK_NEGATIVE,
            Disagreement,
            UiMatchesDiskDiffers,
        ),
        (OTHER_UI, DISK_MATCH, Disagreement, UiDiffersDiskMatches),
        (OTHER_UI, DISK_NEGATIVE, Agreement, NeitherMatchesExpected),
        (EXPECTED_UI, DISK_MATCH, Agreement, BothMatchExpected),
    ]
    .into_iter()
    .enumerate()
    {
        let seq = i as u64 + 1;
        let at = base + Duration::from_millis(seq);
        index
            .ingest(frame(&index, slot, seq, seq, at, facts(ui, disk)), at)
            .unwrap();
        let evidence = index.reconciliation(slot, at).unwrap();
        let verdict = evidence.assess().verdict();
        assert_eq!(verdict.decision, Decision { outcome, reason });
        assert_eq!(verdict.ui.observed, ui);
        assert_eq!(verdict.disk.observed, disk);
        history.push(serde_json::to_vec(&verdict).unwrap());
    }
    assert!(String::from_utf8_lossy(&history[0]).contains("ui_matches_disk_differs"));
    assert!(String::from_utf8_lossy(&history[0]).contains("negative_control"));
    let at = Instant::now().max(base + Duration::from_millis(8));
    assert!(index
        .ingest(
            frame(&index, slot, 1, 1, at, facts(EXPECTED_UI, DISK_MATCH)),
            at
        )
        .is_err());
    // A diagnostic payload is outside the CLI's closed profile enum.
    assert!(run(&[std::str::from_utf8(&history[0]).unwrap()]).is_err());
}

#[test]
fn confirmed_absence_expires_and_failed_reads_do_not_refresh_it() {
    let absence = Fact::<DiskFinding>::Unavailable {
        reason: Reason::ArtifactMissing,
    };
    let stale = Fact::Stale {
        reason: Reason::FreshnessExpired,
    };
    assert_eq!(absence.at(Duration::from_micros(100_001), 100), stale);

    let base = Instant::now();
    let mut index = Index::new(
        Freshness {
            artifact_ms: 100,
            ..Freshness::default()
        },
        base,
    )
    .unwrap();
    let slot = open(&mut index, None, base);
    let at = |ms| base + Duration::from_millis(ms);
    let missing = Facts {
        owned_artifact: Fact::Unavailable {
            reason: Reason::ArtifactMissing,
        },
        ..facts(EXPECTED_UI, absence)
    };
    index
        .ingest(frame(&index, slot, 1, 1, at(0), missing), at(0))
        .unwrap();
    assert_eq!(
        decision(&mut index, slot, at(2)).reason,
        Explanation::ArtifactMissing
    );
    assert_eq!(
        decision(&mut index, slot, at(101)).reason,
        Explanation::DiskExpired
    );

    let failed = Facts {
        owned_artifact: Fact::Unknown {
            reason: Reason::ArtifactUnreadable,
        },
        ..facts(
            EXPECTED_UI,
            Fact::Unknown {
                reason: Reason::ArtifactUnreadable,
            },
        )
    };
    index
        .ingest(frame(&index, slot, 2, 2, at(102), failed), at(102))
        .unwrap();
    let evidence = index.reconciliation(slot, at(102)).unwrap();
    let view = evidence.assess().verdict();
    assert_eq!(view.decision.reason, Explanation::DiskExpired);
    assert_eq!(view.disk.at_assessment, stale);
    assert_eq!(view.disk.observed, failed.independent_disk);
    index
        .ingest(
            frame(&index, slot, 3, 3, at(103), facts(EXPECTED_UI, DISK_MATCH)),
            at(103),
        )
        .unwrap();
    assert_eq!(
        decision(&mut index, slot, at(103)).outcome,
        Outcome::Agreement
    );
}

#[test]
fn rejects_mixed_reads_foreign_sessions_and_retired_generations() {
    let base = Instant::now();
    let mut index = Index::new(Freshness::default(), base).unwrap();
    let first = open(&mut index, None, base);
    let second = open(&mut index, None, base);
    let values = facts(EXPECTED_UI, DISK_MATCH);
    let old = frame(&index, first, 1, 1, base, values);
    let disk = old.reads.disk;
    index.ingest(old, base).unwrap();
    let at = base + Duration::from_millis(1);
    let mut unrelated = frame(&index, second, 1, 2, at, values);
    unrelated.session.push_str("foreign");
    assert!(index.ingest(unrelated, at).is_err());

    // Valid timestamps and identical values still cannot make another
    // entity or generation's read part of this capture.
    let mut mixed = frame(&index, second, 1, 3, at, values);
    mixed.reads.disk = disk;
    mixed.reads.disk.interval = mixed.reads.ui.unwrap().interval;
    assert!(index.ingest(mixed, at).is_err());
    assert!(index.reconciliation(second, at).is_err());
    // Matching numeric identifiers are not sufficient either.
    let mut same_number = frame(&index, second, 1, 1, at, values);
    same_number.reads.disk = disk;
    same_number.reads.disk.interval = same_number.reads.ui.unwrap().interval;
    assert!(index.ingest(same_number, at).is_err());
    assert!(index.reconciliation(second, at).is_err());
    index
        .ingest(frame(&index, second, 1, 1, at, values), at)
        .unwrap();
    assert_eq!(decision(&mut index, second, at).outcome, Outcome::Agreement);
    let retired = Facts {
        owned_window: Fact::Unavailable {
            reason: Reason::WindowDestroyed,
        },
        ..values
    };
    let later = at + Duration::from_millis(1);
    index
        .ingest(frame(&index, first, 2, 4, later, retired), later)
        .unwrap();
    let retired_sample = frame(&index, first, 3, 5, later, values);
    assert_eq!(
        decision(&mut index, first, later).reason,
        Explanation::OwnershipUnconfirmed
    );
    open(&mut index, Some(first), later);
    assert!(index.ingest(retired_sample, later).is_err());
    assert!(index.reconciliation(first, later).is_err());
    let mut replacement = frame(&index, first, 1, 6, later, values);
    replacement.reads.disk = disk;
    replacement.reads.disk.interval = replacement.reads.ui.unwrap().interval;
    assert!(index.ingest(replacement, later).is_err());
    assert!(index.reconciliation(first, later).is_err());
    let mut same_number = frame(&index, first, 1, 1, later, values);
    same_number.reads.disk = disk;
    same_number.reads.disk.interval = same_number.reads.ui.unwrap().interval;
    assert!(index.ingest(same_number, later).is_err());
    index
        .ingest(frame(&index, first, 1, 1, later, values), later)
        .unwrap();
    assert_eq!(
        decision(&mut index, first, later).outcome,
        Outcome::Agreement
    );
}

#[test]
fn rejects_lost_witness_wrong_verifier_excess_skew_and_expired_values() {
    let base = Instant::now();
    let mut index = Index::new(
        Freshness {
            value_ms: 100,
            ..Freshness::default()
        },
        base,
    )
    .unwrap();
    let slot = open(&mut index, None, base);
    let values = facts(EXPECTED_UI, DISK_MATCH);
    let mut wrong = frame(&index, slot, 1, 1, base, values);
    wrong.reads.verifier.version += 1;
    index.ingest(wrong, base).unwrap();
    assert_eq!(
        decision(&mut index, slot, base).reason,
        Explanation::IncompatibleVerifier
    );

    let at = base + Duration::from_millis(1);
    let mut changed = frame(&index, slot, 2, 2, at, values);
    changed.reads.witness_checks_passed = false;
    index.ingest(changed, at).unwrap();
    let evidence = index.reconciliation(slot, at).unwrap();
    let result = evidence.assess().verdict();
    assert_eq!(result.decision.reason, Explanation::OwnershipUnconfirmed);
    assert_eq!(result.ui.observed, EXPECTED_UI);
    assert_eq!(result.disk.observed, DISK_MATCH);

    let at = base + Duration::from_millis(2);
    index
        .ingest(frame(&index, slot, 3, 3, at, values), at)
        .unwrap();
    assert_eq!(
        decision(&mut index, slot, at + Duration::from_millis(101)).reason,
        Explanation::UiExpired
    );

    let at = base + Duration::from_millis(180);
    let mut reversed = frame(&index, slot, 4, 4, at, values);
    reversed.reads.ui.as_mut().unwrap().interval.end += Duration::from_micros(1);
    index
        .ingest(reversed, at + Duration::from_millis(1))
        .unwrap();
    assert_eq!(
        decision(&mut index, slot, at + Duration::from_millis(1)).reason,
        Explanation::OutsideCaptureWindow
    );

    let late = at + Duration::from_millis(200);
    // Use a long property TTL to isolate the whole-capture budget.
    let mut second = Index::new(Freshness::default(), late).unwrap();
    let slot = open(&mut second, None, late);
    let mut separated = frame(&second, slot, 1, 5, late, values);
    let now = late + Duration::from_millis(MAX_CAPTURE_MS + 1);
    separated.reads.ownership_at = now;
    second.ingest(separated, now).unwrap();
    assert_eq!(
        decision(&mut second, slot, now).reason,
        Explanation::OutsideCaptureWindow
    );
}

#[test]
fn cancelled_query_publishes_no_current_verdict() {
    const CHILD: &str = "REFLEX_WORLD_RECONCILE_TEST_CANCEL_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let at = Instant::now();
        let mut index = Index::new(Freshness::default(), at).unwrap();
        let slot = open(&mut index, None, at);
        index
            .ingest(
                frame(&index, slot, 1, 1, at, facts(EXPECTED_UI, DISK_MATCH)),
                at,
            )
            .unwrap();
        let error = index
            .reconciliation(slot, at)
            .err()
            .expect("Query must cancel");
        assert!(error.is::<task_integrity::Fault>());
        return;
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "flow::world::tracking::reconcile::tests::cancelled_query_publishes_no_current_verdict",
        ])
        .env(CHILD, "1")
        .env("REFLEXCORE_QUEUE_MANIFEST", "invalid-test-claim")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
#[ignore = "optimized timing fixture"]
fn benchmark_reconciliation() {
    use std::mem::size_of;
    const COUNT: usize = 8192;
    let at = Instant::now();
    let mut index = Index::new(Freshness::default(), at).unwrap();
    let slot = open(&mut index, None, at);
    index
        .ingest(
            frame(&index, slot, 1, 1, at, facts(EXPECTED_UI, DISK_MATCH)),
            at,
        )
        .unwrap();
    let mut queries = Vec::with_capacity(COUNT);
    let mut decisions = Vec::with_capacity(COUNT);
    for _ in 0..COUNT {
        let start = Instant::now();
        let evidence = std::hint::black_box(index.reconciliation(slot, at).unwrap());
        queries.push(start.elapsed().as_nanos());
        let start = Instant::now();
        std::hint::black_box(evidence.assess());
        decisions.push(start.elapsed().as_nanos());
    }
    queries.sort_unstable();
    decisions.sort_unstable();
    let evidence = index.reconciliation(slot, at).unwrap();
    let bytes = serde_json::to_vec(&evidence.assess().verdict())
        .unwrap()
        .len();
    println!(
        "{}",
        serde_json::json!({
            "samples":COUNT, "query_p50_ns":queries[COUNT/2], "query_p95_ns":queries[COUNT*95/100],
            "decision_p50_ns":decisions[COUNT/2], "decision_p95_ns":decisions[COUNT*95/100],
            "source_reads_inline_bytes":size_of::<SourceReads>(), "capture_tag_inline_bytes":size_of::<crate::flow::world::CaptureBinding>(),
            "verdict_json_bytes":bytes, "retained_verdicts":0, "frame_inline_bytes":size_of::<Frame>(),
        })
    );
}

#[test]
fn known_values_require_presence_of_their_actual_sources() {
    let t = Instant::now();
    for contradictory in [
        Facts {
            output_element: Fact::Unavailable {
                reason: Reason::ElementMissing,
            },
            ..facts(EXPECTED_UI, DISK_MATCH)
        },
        Facts {
            owned_artifact: Fact::Unavailable {
                reason: Reason::ArtifactMissing,
            },
            ..facts(EXPECTED_UI, DISK_MATCH)
        },
        Facts {
            output_element: Fact::Ambiguous {
                reason: Reason::MultipleElements,
            },
            ..facts(EXPECTED_UI, DISK_MATCH)
        },
    ] {
        let mut index = Index::new(Freshness::default(), t).unwrap();
        let slot = open(&mut index, None, t);
        index
            .ingest(frame(&index, slot, 1, 1, t, contradictory), t)
            .unwrap();
        assert_eq!(
            decision(&mut index, slot, t),
            Decision::insufficient(Explanation::EvidenceBindingMismatch)
        );
    }
}

#[test]
fn assessment_never_carries_a_previous_capture_decision_into_current_verdict() {
    let t = Instant::now();
    let mut index = Index::new(Freshness::default(), t).unwrap();
    let slot = open(&mut index, None, t);
    index
        .ingest(
            frame(&index, slot, 1, 1, t, facts(EXPECTED_UI, DISK_MATCH)),
            t,
        )
        .unwrap();
    let old = index.reconciliation(slot, t).unwrap().decision();
    let later = t + Duration::from_millis(1);
    index
        .ingest(
            frame(&index, slot, 2, 2, later, facts(EXPECTED_UI, DISK_NEGATIVE)),
            later,
        )
        .unwrap();
    let evidence = index.reconciliation(slot, later).unwrap();
    let verdict = evidence.assess().verdict();
    assert_eq!(old.outcome, Outcome::Agreement);
    assert_eq!(verdict.decision.outcome, Outcome::Disagreement);
    assert_eq!(verdict.disk.observed, DISK_NEGATIVE);
    assert_eq!(verdict.sequence, 2);
}
