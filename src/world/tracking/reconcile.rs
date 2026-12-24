//! Reconcile two observations of the same expected-value predicate.
use super::{Index, State};
use crate::flow::world::{
    elapsed_us, observer, task_integrity, DiskFinding, DiskVerifier, Duration, Entity, Fact, Facts,
    FlowLock, Frame, Freshness, Instant, OwnedFixture, ReadInterval, Reason, Result, Serialize,
    Setup, ValueFinding, DISK_VERIFIER, UI_ADAPTER,
};

const SCHEMA: &str = "reflexcore.world.reconciliation.v1";
const PREDICATE: &str = "equals_fixture_expected";
const MAX_CAPTURE_MS: u64 = 750;
const MAX_REPORT_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Agreement,
    Disagreement,
    InsufficientEvidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Explanation {
    BothMatchExpected,
    NeitherMatchesExpected,
    UiMatchesDiskDiffers,
    UiDiffersDiskMatches,
    OwnershipUnconfirmed,
    OwnershipExpired,
    IncompatibleVerifier,
    EvidenceBindingMismatch,
    OutsideCaptureWindow,
    UiExpired,
    DiskExpired,
    UiUnavailable,
    ArtifactMissing,
    ArtifactUnreadable,
    DiskUnrecognized,
    DiskUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Decision {
    outcome: Outcome,
    reason: Explanation,
}

impl Decision {
    fn insufficient(reason: Explanation) -> Self {
        Self {
            outcome: Outcome::InsufficientEvidence,
            reason,
        }
    }
}

// A borrow of the latest accepted frame and its freshness projection.
// A diagnostic verdict has no path back into this type or Index::ingest.
struct Evidence<'a> {
    frame: &'a Frame,
    projected: Facts,
    freshness: Freshness,
    retired: bool,
    epoch: Instant,
    checked_at: Instant,
}

impl Index {
    fn reconciliation(&mut self, slot: usize, now: Instant) -> Result<Evidence<'_>> {
        task_integrity::check_cancel()?;
        self.check_clock(now)?;
        let entry = self.entries.get(slot).ok_or("Unknown logical entity")?;
        let frame = entry
            .stream
            .last
            .as_ref()
            .ok_or("No accepted observation")?;
        let projected = entry.effective(now).ok_or("No current fixture facts")?;
        self.watermark = now;
        Ok(Evidence {
            frame,
            projected,
            freshness: entry.stream.freshness,
            retired: entry.state == State::Disappeared,
            epoch: self.epoch,
            checked_at: now,
        })
    }
}

impl Evidence<'_> {
    fn decision(&self) -> Decision {
        use Explanation::*;
        let frame = self.frame;
        let reads = &frame.reads;
        let facts = self.projected;

        if reads.verifier != DISK_VERIFIER {
            return Decision::insufficient(IncompatibleVerifier);
        }
        let disk = reads.disk;
        // A value cannot be known independently of its source's observed
        // presence. Check the original capture, not a TTL projection that
        // could hide a contradictory producer before future adapters reuse it.
        if (matches!(frame.facts.output_value, Fact::Known { .. })
            && !matches!(frame.facts.output_element, Fact::Known { .. }))
            || (matches!(frame.facts.independent_disk, Fact::Known { .. })
                && !matches!(frame.facts.owned_artifact, Fact::Known { .. }))
            || !reads.bound_to(frame.binding)
            || disk.finding != frame.facts.independent_disk
            || reads
                .ui
                .is_some_and(|ui| ui.finding != frame.facts.output_value)
        {
            return Decision::insufficient(EvidenceBindingMismatch);
        }
        if self.retired || !reads.witness_checks_passed {
            return Decision::insufficient(OwnershipUnconfirmed);
        }
        if matches!(facts.owned_window, Fact::Stale { .. })
            || matches!(facts.owned_process, Fact::Stale { .. })
        {
            return Decision::insufficient(OwnershipExpired);
        }
        if !matches!(facts.owned_window, Fact::Known { .. })
            || !matches!(facts.owned_process, Fact::Known { .. })
        {
            return Decision::insufficient(OwnershipUnconfirmed);
        }

        let ui_matches = match facts.output_value {
            Fact::Known { value } => value == ValueFinding::Expected,
            Fact::Stale { .. } => return Decision::insufficient(UiExpired),
            _ => return Decision::insufficient(UiUnavailable),
        };
        let disk_matches = match facts.independent_disk {
            Fact::Known { value } => value == DiskFinding::Match,
            Fact::Stale { .. } => return Decision::insufficient(DiskExpired),
            Fact::Unavailable {
                reason: Reason::ArtifactMissing,
            } => return Decision::insufficient(ArtifactMissing),
            Fact::Unknown {
                reason: Reason::ArtifactUnreadable,
            } => return Decision::insufficient(ArtifactUnreadable),
            Fact::Unknown {
                reason: Reason::NoIndependentMatch,
            } => return Decision::insufficient(DiskUnrecognized),
            _ => return Decision::insufficient(DiskUnavailable),
        };

        let coherent = reads.ui.is_some_and(|ui| {
            let ui = ui.interval;
            let disk = disk.interval;
            frame.capture_start <= ui.start
                && ui.start <= ui.end
                && ui.end <= disk.start
                && disk.start <= disk.end
                && disk.end <= reads.ownership_at
                && reads.ownership_at <= self.checked_at
                && reads.ownership_at.duration_since(frame.capture_start)
                    <= Duration::from_millis(MAX_CAPTURE_MS)
        });
        if !coherent {
            return Decision::insufficient(OutsideCaptureWindow);
        }

        let (outcome, reason) = match (ui_matches, disk_matches) {
            (true, true) => (Outcome::Agreement, BothMatchExpected),
            (false, false) => (Outcome::Agreement, NeitherMatchesExpected),
            (true, false) => (Outcome::Disagreement, UiMatchesDiskDiffers),
            (false, true) => (Outcome::Disagreement, UiDiffersDiskMatches),
        };
        Decision { outcome, reason }
    }
}

// Only this child module can construct the assessment. Its decision is
// computed once from the same immutable Evidence used to publish the view.
mod assessed {
    use super::*;

    pub(super) struct Assessment<'view, 'frame> {
        evidence: &'view Evidence<'frame>,
        decision: Decision,
    }

    impl<'frame> Evidence<'frame> {
        pub(super) fn assess(&self) -> Assessment<'_, 'frame> {
            Assessment {
                evidence: self,
                decision: self.decision(),
            }
        }
    }

    impl<'view, 'frame> Assessment<'view, 'frame> {
        pub(super) fn verdict(&self) -> Verdict<'frame> {
            let evidence = self.evidence;

            let offset =
                |instant: Instant| elapsed_us(instant.saturating_duration_since(evidence.epoch));
            let interval = |span: ReadInterval| Offsets {
                start_us: offset(span.start),
                end_us: offset(span.end),
            };
            let frame = evidence.frame;
            Verdict {
                schema: SCHEMA,
                predicate: PREDICATE,
                session: &frame.session,
                entity: &frame.entity,
                sequence: frame.sequence,
                capture_unix_ms: frame.capture_unix_ms,
                scope: "owned_discovery_fixture_only",
                source_compatibility: frame.source,
                ui_adapter: UI_ADAPTER,
                verifier: frame.reads.verifier,
                capture: Capture {
                    start_us: offset(frame.capture_start),
                    ui: frame.reads.ui.map(|reading| interval(reading.interval)),
                    disk: interval(frame.reads.disk.interval),
                    ownership_recheck_us: offset(frame.reads.ownership_at),
                    witness_checks_passed: frame.reads.witness_checks_passed,
                    assessed_us: offset(evidence.checked_at),
                    max_capture_ms: MAX_CAPTURE_MS,
                },
                freshness_limits: evidence.freshness,
                ui: Pair {
                    observed: frame.facts.output_value,
                    at_assessment: evidence.projected.output_value,
                },
                disk: Pair {
                    observed: frame.facts.independent_disk,
                    at_assessment: evidence.projected.independent_disk,
                },
                artifact: Pair {
                    observed: frame.facts.owned_artifact,
                    at_assessment: evidence.projected.owned_artifact,
                },
                decision: self.decision,
            }
        }
    }
}

#[derive(Serialize)]
struct Offsets {
    start_us: u64,
    end_us: u64,
}

#[derive(Serialize)]
struct Capture {
    start_us: u64,
    ui: Option<Offsets>,
    disk: Offsets,
    ownership_recheck_us: u64,
    witness_checks_passed: bool,
    assessed_us: u64,
    max_capture_ms: u64,
}

#[derive(Serialize)]
struct Pair<T> {
    observed: Fact<T>,
    at_assessment: Fact<T>,
}

#[derive(Serialize)]
struct Verdict<'a> {
    schema: &'static str,
    predicate: &'static str,
    session: &'a str,
    entity: &'a Entity,
    sequence: u64,
    capture_unix_ms: u64,
    scope: &'static str,
    source_compatibility: &'static str,
    ui_adapter: &'static str,
    verifier: DiskVerifier,
    capture: Capture,
    freshness_limits: Freshness,
    ui: Pair<ValueFinding>,
    disk: Pair<DiskFinding>,
    artifact: Pair<crate::flow::world::Presence>,
    decision: Decision,
}

#[derive(Serialize)]
struct Sample<'a> {
    setup: Setup,
    startup_us: u64,
    capture_us: u64,
    query_ns: u128,
    reconciliation_ns: u128,
    foreground_preserved: bool,
    model_calls: u8,
    verdict: Verdict<'a>,
}

pub(in crate::flow::world) fn run(args: &[&str]) -> Result<()> {
    let setup = match args {
        [] | ["matching"] => Setup::Matching,
        ["mismatching"] => Setup::Mismatching,
        ["empty"] => Setup::Empty,
        ["unrecognized"] => Setup::Unrecognized,
        ["unreadable"] => Setup::Unreadable,
        _ => {
            return Err(
                "Usage: world reconcile [matching|mismatching|empty|unrecognized|unreadable]"
                    .into(),
            )
        }
    };
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let started = Instant::now();
    let mut index = Index::new(Freshness::default(), started)?;
    let (slot, mut fixture) = index.open(None, started, |entity| {
        OwnedFixture::prepare_entity(setup, entity)
    })?;
    let startup_us = elapsed_us(started.elapsed());
    let mut output = Vec::with_capacity(4096);
    output.push(b'[');
    for sample_index in 0..2 {
        let frame = fixture.observe(&index.entries[slot].stream)?;
        let capture_us = frame.capture_us;
        index.ingest(frame, Instant::now())?;
        let start_query = Instant::now();
        let evidence = index.reconciliation(slot, start_query)?;
        let query_ns = start_query.elapsed().as_nanos();
        let start_reconciliation = Instant::now();
        let assessment = std::hint::black_box(evidence.assess());
        let reconciliation_ns = start_reconciliation.elapsed().as_nanos();

        if sample_index != 0 {
            output.push(b',');
        }
        serde_json::to_writer(
            &mut output,
            &Sample {
                setup,
                startup_us,
                capture_us,
                query_ns,
                reconciliation_ns,
                foreground_preserved: foreground == observer::foreground_window(),
                model_calls: 0,
                verdict: assessment.verdict(),
            },
        )?;
    }
    output.push(b']');
    task_integrity::check_cancel()?;
    if output.len() > MAX_REPORT_BYTES {
        return Err("World reconciliation report exceeds its byte limit".into());
    }
    println!("{}", std::str::from_utf8(&output)?);
    Ok(())
}

#[cfg(test)]
#[path = "reconcile/tests.rs"]
mod tests;

#[path = "reconcile/planning.rs"]
pub(in crate::flow::world) mod planning;
