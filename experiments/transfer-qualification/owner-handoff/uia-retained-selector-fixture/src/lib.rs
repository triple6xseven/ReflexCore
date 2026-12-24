
#![allow(dead_code)]
#[cfg(test)] mod worker;
#[cfg(test)] mod worker_with_recheck;
use std::{time::{Duration,Instant},collections::VecDeque};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
const MAX_ENTITIES:usize=16;
const MAX_CHANGES:usize=32;
fn compatibility()->&'static str {"owned-synthetic"}
fn new_id()->String { use std::sync::atomic::{AtomicU64,Ordering}; static N:AtomicU64=AtomicU64::new(0); N.fetch_add(1,Ordering::Relaxed).to_string() }
fn elapsed_us(duration:Duration)->u64 { duration.as_micros().min(u64::MAX as u128) as u64 }
mod task_integrity { pub fn check_cancel() -> super::Result<()> { Ok(()) } }
mod skill_registry { pub mod admission { pub const FIXTURE_DISK_VERIFIER_VERSION:u32 = 1; } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Reason {
    ProcessExited,
    WindowDestroyed,
    OwnershipLost,
    WindowCensusRefused,
    ElementMissing,
    MultipleElements,
    ProviderTimeout,
    ProviderFailure,
    TraversalBudget,
    ArtifactMissing,
    ArtifactUnreadable,
    NoIndependentMatch,
    Cancelled,
    FreshnessExpired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Fact<T> {
    Known { value: T },
    Unknown { reason: Reason },
    Unavailable { reason: Reason },
    Ambiguous { reason: Reason },
    Stale { reason: Reason },
}

impl<T: Copy> Fact<T> {
    fn known(value: T) -> Self {
        Self::Known { value }
    }

    fn has_confirmed_observation(&self) -> bool {
        matches!(
            self,
            Self::Known { .. }
                | Self::Unavailable {
                    reason: Reason::ProcessExited
                        | Reason::WindowDestroyed
                        | Reason::ElementMissing
                        | Reason::ArtifactMissing
                }
        )
    }

    fn at(self, age: Duration, ttl_ms: u64) -> Self {
        if self.has_confirmed_observation() && age > Duration::from_millis(ttl_ms) {
            Self::Stale {
                reason: Reason::FreshnessExpired,
            }
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Presence {
    Present,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum ValueFinding {
    Expected,
    Different,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum DiskFinding {
    Match,
    NegativeControl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Setup {
    Empty,
    Matching,
    Mismatching,
    Unrecognized,
    Unreadable,
}

#[derive(Clone, Copy)]
struct Freshness {
    process_ms: u64,
    window_ms: u64,
    element_ms: u64,
    value_ms: u64,
    artifact_ms: u64,
}

impl Default for Freshness {
    fn default() -> Self {
        Self {
            process_ms: 800,
            window_ms: 800,
            element_ms: 1600,
            value_ms: 1200,
            artifact_ms: 3000,
        }
    }
}

impl Freshness {
    fn bounded(self) -> bool {
        [
            self.process_ms,
            self.window_ms,
            self.element_ms,
            self.value_ms,
            self.artifact_ms,
        ]
        .into_iter()
        .all(|n| (100..=5000).contains(&n))
    }
}

#[derive(Clone, Copy)]
struct Facts {
    owned_process: Fact<Presence>,
    owned_window: Fact<Presence>,
    output_element: Fact<Presence>,
    output_value: Fact<ValueFinding>,
    owned_artifact: Fact<Presence>,
    independent_disk: Fact<DiskFinding>,
}

impl Facts {
    fn at(self, age: Duration, limit: Freshness) -> Self {
        Self {
            owned_process: self.owned_process.at(age, limit.process_ms),
            owned_window: self.owned_window.at(age, limit.window_ms),
            output_element: self.output_element.at(age, limit.element_ms),
            output_value: self.output_value.at(age, limit.value_ms),
            owned_artifact: self.owned_artifact.at(age, limit.artifact_ms),
            independent_disk: self.independent_disk.at(age, limit.artifact_ms),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entity {
    id: String,
    generation: String,
}

#[derive(Clone, Copy)]
struct ReadInterval {
    start: Instant,
    end: Instant,
}

#[derive(Clone, Copy)]
struct Reading<T> {
    capture: u64,
    interval: ReadInterval,
    finding: Fact<T>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DiskVerifier {
    id: &'static str,
    version: u32,
    adapter: &'static str,
}

const DISK_VERIFIER: DiskVerifier = DiskVerifier {
    id: "bounded_ordinal_disk_readback_v1",
    version: skill_registry::admission::FIXTURE_DISK_VERIFIER_VERSION,
    adapter: "winforms",
};
const UI_ADAPTER: &str = "isolated_windows_uia";

#[derive(Clone, Copy)]
struct SourceReads {
    ui: Option<Reading<ValueFinding>>,
    disk: Reading<DiskFinding>,
    ownership_at: Instant,
    witness_checks_passed: bool,
    verifier: DiskVerifier,
}

#[cfg(test)]
impl SourceReads {
    fn instant(at: Instant, capture: u64, facts: Facts) -> Self {
        let interval = ReadInterval { start: at, end: at };
        Self {
            ui: Some(Reading {
                capture,
                interval,
                finding: facts.output_value,
            }),
            disk: Reading {
                capture,
                interval,
                finding: facts.independent_disk,
            },
            ownership_at: at,
            witness_checks_passed: true,
            verifier: DISK_VERIFIER,
        }
    }
}

struct Frame {
    source: &'static str,
    capture: u64,
    session: String,
    entity: Entity,
    sequence: u64,
    capture_start: Instant,
    reads: SourceReads,
    capture_unix_ms: u64,
    facts: Facts,
    capture_us: u64,
}

struct Stream {
    id: String,
    entity: Entity,
    epoch: Instant,
    last: Option<Frame>,
    freshness: Freshness,
}

impl Stream {
    fn accept(&mut self, frame: Frame, now: Instant) -> Result<()> {
        let next = self.last.as_ref().map_or(1, |prior| prior.sequence + 1);
        if frame.source != compatibility()
            || frame.session != self.id
            || frame.entity != self.entity
            || frame.sequence != next
            || frame.capture_start < self.epoch
            || frame.capture_start > now
            || self
                .last
                .as_ref()
                .is_some_and(|prior| frame.capture_start <= prior.capture_start)
            || now.duration_since(frame.capture_start) > Duration::from_secs(5)
        {
            return Err("World observation is foreign, stale or out of order".into());
        }
        self.last = Some(frame);
        Ok(())
    }

}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum State {
    AwaitingObservation,
    Present,
    TemporarilyUnobserved,
    Disappeared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Kind {
    Appeared,
    PropertiesChanged,
    ObservationLost,
    ObservationRecovered,
    Disappeared,
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Property {
    OwnedProcess,
    OwnedWindow,
    OutputElement,
    OutputValue,
    OwnedArtifact,
    IndependentDisk,
}

const PROPERTIES: [Property; 6] = [
    Property::OwnedProcess,
    Property::OwnedWindow,
    Property::OutputElement,
    Property::OutputValue,
    Property::OwnedArtifact,
    Property::IndependentDisk,
];

#[derive(Clone, Copy)]
struct Change {
    slot: usize,
    generation: u64,
    sequence: Option<u64>,
    offset_us: u64,
    kind: Kind,
    changed: u8,
}


struct ChangeView<'a> {
    entity: &'a str,
    generation: u64,
    sequence: Option<u64>,
    offset_us: u64,
    kind: Kind,
    properties: PropertyMask,
}

#[derive(Clone, Copy)]
struct PropertyMask(u8);

struct Entry {
    stream: Stream,
    generation: u64,
    state: State,
    confirmed_at: [Option<Instant>; 6],
}


struct Current<'a> {
    entity: &'a Entity,
    generation: u64,
    state: State,
    sequence: Option<u64>,
    capture_offset_us: Option<u64>,
    capture_unix_ms: Option<u64>,
    facts: Option<Facts>,
    latest_blockage: Option<Reason>,
}

struct Index {
    session: String,
    epoch: Instant,
    watermark: Instant,
    freshness: Freshness,
    entries: Vec<Entry>,
    changes: VecDeque<Change>,
}

fn unavailable_ownership(fact: Fact<Presence>) -> bool {
    matches!(
        fact,
        Fact::Unavailable {
            reason: Reason::ProcessExited | Reason::WindowDestroyed
        }
    )
}

fn blockage<T>(fact: Fact<T>) -> Option<Reason> {
    match fact {
        Fact::Unknown { reason } | Fact::Ambiguous { reason } => Some(reason),
        _ => None,
    }
}

impl Entry {
    fn latest_blockage(&self) -> Option<Reason> {
        let facts = self.stream.last.as_ref()?.facts;
        blockage(facts.owned_process)
            .or_else(|| blockage(facts.owned_window))
            .or_else(|| blockage(facts.output_element))
            .or_else(|| blockage(facts.output_value))
    }

    fn update_timestamps(&mut self, facts: Facts, at: Instant) {
        fn remember<T: Copy>(timestamp: &mut Option<Instant>, fact: Fact<T>, at: Instant) {
            if fact.has_confirmed_observation() {
                *timestamp = Some(at);
            }
        }
        remember(&mut self.confirmed_at[0], facts.owned_process, at);
        remember(&mut self.confirmed_at[1], facts.owned_window, at);
        remember(&mut self.confirmed_at[2], facts.output_element, at);
        remember(&mut self.confirmed_at[3], facts.output_value, at);
        remember(&mut self.confirmed_at[4], facts.owned_artifact, at);
        remember(&mut self.confirmed_at[5], facts.independent_disk, at);
    }

    fn effective(&self, now: Instant) -> Option<Facts> {
        let facts = self.stream.last.as_ref()?.facts;
        let limit = self.stream.freshness;
        let age = |index: usize, ttl| {
            self.confirmed_at[index]
                .is_some_and(|at| now.saturating_duration_since(at) > Duration::from_millis(ttl))
        };
        fn expired<T>(fact: Fact<T>, expired: bool) -> Fact<T> {
            if expired {
                Fact::Stale {
                    reason: Reason::FreshnessExpired,
                }
            } else {
                fact
            }
        }
        Some(Facts {
            owned_process: expired(facts.owned_process, age(0, limit.process_ms)),
            owned_window: expired(facts.owned_window, age(1, limit.window_ms)),
            output_element: expired(facts.output_element, age(2, limit.element_ms)),
            output_value: expired(facts.output_value, age(3, limit.value_ms)),
            owned_artifact: expired(facts.owned_artifact, age(4, limit.artifact_ms)),
            independent_disk: expired(facts.independent_disk, age(5, limit.artifact_ms)),
        })
    }

    fn current(&self, epoch: Instant, now: Instant) -> Current<'_> {
        let frame = self.stream.last.as_ref();
        Current {
            entity: &self.stream.entity,
            generation: self.generation,
            state: self.state,
            sequence: frame.map(|frame| frame.sequence),
            capture_offset_us: frame
                .map(|frame| elapsed_us(frame.capture_start.duration_since(epoch))),
            capture_unix_ms: frame.map(|frame| frame.capture_unix_ms),
            facts: self.effective(now),
            latest_blockage: self.latest_blockage(),
        }
    }
}

fn property_changes(before: Option<Facts>, after: Facts) -> u8 {
    let Some(before) = before else {
        return 0b11_1111;
    };
    let changed = [
        before.owned_process != after.owned_process,
        before.owned_window != after.owned_window,
        before.output_element != after.output_element,
        before.output_value != after.output_value,
        before.owned_artifact != after.owned_artifact,
        before.independent_disk != after.independent_disk,
    ];
    changed
        .into_iter()
        .enumerate()
        .fold(0, |mask, (i, changed)| mask | (u8::from(changed) << i))
}

impl Index {
    fn new(freshness: Freshness, now: Instant) -> Result<Self> {
        if !freshness.bounded() {
            return Err("World tracking freshness is outside trusted bounds".into());
        }
        Ok(Self {
            session: new_id(),
            epoch: now,
            watermark: now,
            freshness,
            entries: Vec::new(),
            changes: VecDeque::new(),
        })
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.stream.entity.id == id)
    }

    fn check_clock(&self, now: Instant) -> Result<()> {
        if now < self.watermark {
            return Err("World tracking clock moved backwards".into());
        }
        Ok(())
    }

    // Only this supervisor opens a generation. There is no registration
    // path from a frame, report, serialized identity, or previous generation.
    fn open<T>(
        &mut self,
        logical: Option<usize>,
        now: Instant,
        prepare: impl FnOnce(Entity) -> Result<T>,
    ) -> Result<(usize, T)> {
        self.check_clock(now)?;
        let (slot, id, generation) = if let Some(slot) = logical {
            let prior = self.entries.get(slot).ok_or("Unknown logical entity")?;
            if prior.state != State::Disappeared {
                return Err("Cannot replace a generation without confirmed disappearance".into());
            }
            let generation = prior
                .generation
                .checked_add(1)
                .ok_or("Generation sequence exhausted")?;
            (slot, prior.stream.entity.id.clone(), generation)
        } else {
            if self.entries.len() == MAX_ENTITIES {
                return Err("Entity index capacity reached".into());
            }
            (self.entries.len(), new_id(), 1)
        };
        let entity = Entity {
            id,
            generation: new_id(),
        };
        let fixture = prepare(entity.clone())?;
        let stream = Stream {
            entity,
            id: self.session.clone(),
            epoch: now,
            last: None,
            freshness: self.freshness,
        };
        let entry = Entry {
            stream,
            generation,
            state: State::AwaitingObservation,
            confirmed_at: [None; 6],
        };
        if logical.is_some() {
            self.entries[slot] = entry;
            self.push_change(slot, None, Kind::Replaced, 0, now);
        } else {
            self.entries.push(entry);
        }
        self.watermark = now;
        Ok((slot, fixture))
    }

    fn push_change(
        &mut self,
        slot: usize,
        sequence: Option<u64>,
        kind: Kind,
        changed: u8,
        at: Instant,
    ) {
        if self.changes.len() == MAX_CHANGES {
            self.changes.pop_front();
        }
        self.changes.push_back(Change {
            slot,
            generation: self.entries[slot].generation,
            sequence,
            kind,
            changed,
            offset_us: elapsed_us(at.duration_since(self.epoch)),
        });
    }

    fn ingest(&mut self, frame: Frame, now: Instant) -> Result<()> {
        self.check_clock(now)?;
        let slot = self
            .find(&frame.entity.id)
            .ok_or("Foreign logical entity")?;
        let entry = &mut self.entries[slot];
        if entry.stream.entity != frame.entity || entry.state == State::Disappeared {
            return Err("Invalid or retired fixture generation".into());
        }
        let before = entry.effective(now);
        let at = frame.capture_start;
        let sequence = frame.sequence;
        let raw = frame.facts;
        entry.stream.accept(frame, now)?;
        entry.update_timestamps(raw, at);
        let after = entry.effective(now).ok_or("Accepted frame was missing")?;
        let changed = property_changes(before, after);
        let state = if unavailable_ownership(raw.owned_process)
            || unavailable_ownership(raw.owned_window)
        {
            State::Disappeared
        } else if !matches!(raw.owned_window, Fact::Known { .. })
            || entry.latest_blockage().is_some()
        {
            State::TemporarilyUnobserved
        } else {
            State::Present
        };
        let kind = match (entry.state, state) {
            (_, State::Disappeared) => Some(Kind::Disappeared),
            (State::AwaitingObservation, State::Present) => Some(Kind::Appeared),
            (State::TemporarilyUnobserved, State::Present) => Some(Kind::ObservationRecovered),
            (prior, State::TemporarilyUnobserved) if prior != state => Some(Kind::ObservationLost),
            _ if changed != 0 => Some(Kind::PropertiesChanged),
            _ => None,
        };
        entry.state = state;
        self.watermark = now;
        if let Some(kind) = kind {
            self.push_change(slot, Some(sequence), kind, changed, now);
        }
        Ok(())
    }

    fn query(&mut self, slot: usize, now: Instant) -> Result<Current<'_>> {
        self.check_clock(now)?;
        let entry = self.entries.get(slot).ok_or("Unknown logical entity")?;
        self.watermark = now;
        Ok(entry.current(self.epoch, now))
    }

    fn changes(&self) -> impl Iterator<Item = ChangeView<'_>> {
        self.changes.iter().map(|event| ChangeView {
            entity: &self.entries[event.slot].stream.entity.id,
            generation: event.generation,
            sequence: event.sequence,
            offset_us: event.offset_us,
            kind: event.kind,
            properties: PropertyMask(event.changed),
        })
    }
}


mod reconcile {use super::*; type Outcome=VerdictOutcome; const MAX_CAPTURE_MS:u64=750;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub enum VerdictOutcome {
    Agreement,
    Disagreement,
    InsufficientEvidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub enum Explanation {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub(super) outcome: Outcome,
    pub(super) reason: Explanation,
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
pub struct Evidence<'a> {
    pub(super) frame: &'a Frame,
    pub(super) projected: Facts,
    pub(super) freshness: Freshness,
    pub(super) retired: bool,
    pub(super) epoch: Instant,
    pub(super) checked_at: Instant,
}

impl Index {
    pub fn reconciliation(&mut self, slot: usize, now: Instant) -> Result<Evidence<'_>> {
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
    pub fn decision(&self) -> Decision {
        use Explanation::*;
        let frame = self.frame;
        let reads = &frame.reads;
        let facts = self.projected;

        if reads.verifier != DISK_VERIFIER {
            return Decision::insufficient(IncompatibleVerifier);
        }
        let disk = reads.disk;
        if disk.capture != frame.capture
            || disk.finding != frame.facts.independent_disk
            || reads.ui.is_some_and(|ui| {
                ui.capture != frame.capture || ui.finding != frame.facts.output_value
            })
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
}

mod agent { use super::Result; use std::{cmp::Reverse,collections::{BinaryHeap,HashMap}};
pub(crate) fn plan_edges(
    initial: &str,
    target: &str,
    skills: &[(&str, &str, &str, u32)],
) -> Result<Vec<usize>> {
    if initial == target {
        return Ok(Vec::new());
    }
    let mut best = HashMap::from([(initial, (0u64, 0usize))]);
    let mut predecessor: HashMap<&str, (&str, usize)> = HashMap::new();
    let mut queue = BinaryHeap::from([Reverse((0u64, 0usize, initial))]);

    let mut indexes: Vec<usize> = (0..skills.len()).collect();
    indexes.sort_by(|&left, &right| skills[left].0.cmp(skills[right].0));

    let mut outgoing: HashMap<&str, Vec<usize>> = HashMap::new();
    for index in indexes {
        outgoing.entry(skills[index].1).or_default().push(index);
    }
    while let Some(Reverse((cost, hops, state))) = queue.pop() {
        if best.get(state) != Some(&(cost, hops)) {
            continue;
        }
        if state == target {
            break;
        }
        let Some(edges) = outgoing.get(state) else {
            continue;
        };
        for &index in edges {
            let (_, _, to, edge_cost) = skills[index];
            let next_cost = cost + u64::from(edge_cost);
            let next_hops = hops + 1;
            let candidate = (next_cost, next_hops);
            if best.get(to).is_none_or(|old| candidate < *old) {
                best.insert(to, candidate);
                predecessor.insert(to, (state, index));
                queue.push(Reverse((next_cost, next_hops, to)));
            }
        }
    }
    if !best.contains_key(target) {
        return Err("No verified skill path reaches the requested goal".into());
    }
    let mut path = Vec::new();
    let mut cursor = target;
    while cursor != initial {
        let (previous, index) = predecessor
            .get(cursor)
            .ok_or("Planner predecessor chain is incomplete")?;
        path.push(*index);
        cursor = previous;
    }
    path.reverse();
    Ok(path)
}

}

fn unknown_ui(reason: Reason) -> (Fact<Presence>, Fact<ValueFinding>) {
    (Fact::Unknown { reason }, Fact::Unknown { reason })
}

fn blocked_ui(window: Fact<Presence>) -> (Fact<Presence>, Fact<ValueFinding>) {
    match window {
        Fact::Ambiguous { reason } => (Fact::Ambiguous { reason }, Fact::Ambiguous { reason }),
        Fact::Unavailable { reason } => {
            (Fact::Unavailable { reason }, Fact::Unavailable { reason })
        }
        Fact::Unknown { reason } => unknown_ui(reason),
        _ => unknown_ui(Reason::ProviderFailure),
    }
}

fn classify_ui(status: Option<&str>) -> (Fact<Presence>, Fact<ValueFinding>) {
    match status {
        Some("assertion_passed") => (
            Fact::known(Presence::Present),
            Fact::known(ValueFinding::Expected),
        ),
        Some("assertion_failed") => (
            Fact::known(Presence::Present),
            Fact::known(ValueFinding::Different),
        ),
        Some("assertion_error") => (
            Fact::known(Presence::Present),
            Fact::Unknown {
                reason: Reason::ProviderFailure,
            },
        ),
        Some("not_found") => (
            Fact::Unavailable {
                reason: Reason::ElementMissing,
            },
            Fact::Unavailable {
                reason: Reason::ElementMissing,
            },
        ),
        Some("ambiguous") => (
            Fact::Ambiguous {
                reason: Reason::MultipleElements,
            },
            Fact::Ambiguous {
                reason: Reason::MultipleElements,
            },
        ),
        Some("cancelled") => unknown_ui(Reason::Cancelled),
        Some("scan_incomplete") => unknown_ui(Reason::TraversalBudget),
        _ => unknown_ui(Reason::ProviderFailure),
    }
}


mod planning {
use super::*;
use super::reconcile::{Decision,Evidence,Explanation,VerdictOutcome};
use composition::{CopyCapabilities,CopyEdge,COPY_START,COPY_TARGET,COPY_STEP_COUNT};
const SCHEMA:&str="reflexcore.world.plan.v1";
const PREDICATE:&str="equals_fixture_expected";
// Not exercised: the new healthy control is ConfirmExpected, and both
// insufficient DeriveCopy cases return before proposal construction.
mod composition {
 use super::Result;
 #[derive(Clone,Copy,Debug,PartialEq,Eq)]
 pub struct CopyCapabilities(u8);
 impl CopyCapabilities { pub const OWNED_WINFORMS_PREVIEW:Self=Self(31); pub fn includes(self,required:Self)->bool{self.0&required.0==required.0} }
 #[derive(Clone,Copy,Debug,PartialEq,Eq)]
 pub struct CopyEdge {pub id:&'static str,pub version:u8,pub from:&'static str,pub to:&'static str,pub requires:CopyCapabilities}
 pub const COPY_START:&str="new_owned_fixture";
 pub const COPY_TARGET:&str="checked_derived_copy";
 pub const COPY_STEP_COUNT:usize=4;
 pub fn preview_copy(_:CopyCapabilities)->Result<[CopyEdge;COPY_STEP_COUNT]> {panic!("proposal creation outside this test's scope")}
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {

    ConfirmExpected,

    DeriveCopy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Outcome {
    GoalAlreadySatisfied,
    PlanProposed,
    FreshObservationRequired,
    PlanningBlocked,
    NoCompatibleSkillPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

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


struct Revision {
    session: String,
    entity: Entity,
    sequence: u64,
    source_compatibility: &'static str,
    ui_adapter: &'static str,
    verifier: DiskVerifier,
    evaluated_us: u64,
    valid_until_us: u64,

    capture: u64,

    evaluated_at: Instant,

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

#[derive(Clone, Copy)]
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

    observation_blockage: Option<crate::Reason>,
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
    // Expiring an older confirmed fact must not erase a current identity
    // refusal. The projected facts still describe freshness for the report.
    if matches!(evidence.frame.facts.owned_window, Fact::Ambiguous { .. })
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

#[derive(Default)]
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
        observation_blockage: super::blockage(evidence.frame.facts.output_value),
        input,
        outcome,
        reason,
        route,
    })
}


mod router { use super::*; type ObservationReason = crate::Reason;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]

pub(super) enum Route {
    ReflexSatisfied,
    ReflexPlan,
    RefreshObservation,
    ReasoningRequired,
    Blocked,
    Unsupported,
    BudgetExhausted,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]

pub(super) enum Why {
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Decision {
    pub(super) outcome: Route,
    pub(super) reason: Why,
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

pub(super) fn policy(planning: &Evaluation, applicability: Applicability) -> Decision {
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


}

#[cfg(test)] mod tests {use super::*; use crate::Reason as ObservationReason;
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
    Frame {
        source: compatibility(),
        capture: seq,
        session: index.session.clone(),
        entity: index.entries[slot].stream.entity.clone(),
        sequence: seq,
        capture_start: at,
        reads: SourceReads::instant(at, seq, facts),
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
fn latest_ambiguity_blocks_even_if_last_confirmation_expired() {
    for age_ms in [99, 101] {
        for ambiguous_window in [false, true] {
            let start = Instant::now();
            let mut index = Index::new(
                Freshness {
                    window_ms: 100,
                    element_ms: 100,
                    value_ms: 100,
                    ..Freshness::default()
                },
                start,
            )
            .unwrap();
            let slot = open(&mut index, None, start);
            index
                .ingest(frame(&index, slot, 1, start, facts(true)), start)
                .unwrap();
            let prior = inspect(&mut index, slot, start, Goal::ConfirmExpected);
            assert_eq!(prior.outcome, Outcome::GoalAlreadySatisfied);

            let at = start + Duration::from_millis(age_ms);
            let reason = if ambiguous_window {
                ObservationReason::WindowCensusRefused
            } else {
                ObservationReason::MultipleElements
            };
            let current = Facts {
                owned_window: if ambiguous_window {
                    Fact::Ambiguous { reason }
                } else {
                    Fact::known(Presence::Present)
                },
                output_element: Fact::Ambiguous { reason },
                output_value: Fact::Ambiguous { reason },
                ..facts(true)
            };
            let mut observed = frame(&index, slot, 2, at, current);
            if ambiguous_window {
                observed.reads.witness_checks_passed = false;
            }
            index.ingest(observed, at).unwrap();
            let assessment = inspect(&mut index, slot, at, Goal::DeriveCopy);
            assert_eq!(assessment.outcome, Outcome::PlanningBlocked);
            assert_eq!(assessment.reason, Reason::AmbiguousEvidence);
            assert!(assessment.input.is_none() && assessment.route.is_none());
        }
    }
}

#[test]
fn expired_confirmation_with_a_provider_timeout_requests_refresh() {
    let start = Instant::now();
    let mut index = Index::new(
        Freshness {
            value_ms: 100,
            ..Freshness::default()
        },
        start,
    )
    .unwrap();
    let slot = open(&mut index, None, start);
    index
        .ingest(frame(&index, slot, 1, start, facts(true)), start)
        .unwrap();
    let at = start + Duration::from_millis(101);
    let unknown = Facts {
        output_element: Fact::Unknown {
            reason: ObservationReason::ProviderTimeout,
        },
        output_value: Fact::Unknown {
            reason: ObservationReason::ProviderTimeout,
        },
        ..facts(true)
    };
    index.ingest(frame(&index, slot, 2, at, unknown), at).unwrap();
    let assessment = inspect(&mut index, slot, at, Goal::DeriveCopy);
    assert_eq!(assessment.reconciliation.reason, Explanation::UiExpired);
    assert_eq!(assessment.outcome, Outcome::FreshObservationRequired);
    assert_eq!(assessment.reason, Reason::InsufficientEvidence);
    assert!(assessment.input.is_none() && assessment.route.is_none());
}


fn inspect_worker_receipt(report:&serde_json::Value, include_prior:Option<u64>)->(Outcome,Reason,Option<bool>,router::Route,router::Why) {
    let base=Instant::now();
    let mut index=Index::new(Freshness{value_ms:100,element_ms:100,..Freshness::default()},base).unwrap();
    let slot=open(&mut index,None,base);
    let (at,seq)=if let Some(ms)=include_prior{
       index.ingest(frame(&index,slot,1,base,facts(true)),base).unwrap();
       (base+Duration::from_millis(ms),2)
    }else{(base,1)};
    let (element,value)=classify_ui(report["status"].as_str());
    let current=Facts{output_element:element,output_value:value,..facts(true)};
    index.ingest(frame(&index,slot,seq,at,current),at).unwrap();
    let p=inspect(&mut index,slot,at,Goal::ConfirmExpected);
    let applicable=if p.route.is_some(){Applicability::CurrentForInspection}else{Applicability::NoProposal};
    let route=router::policy(&p,applicable);
    println!("status={}, raw UI={value:?}, prior={include_prior:?}, outcome={:?}, reason={:?}, reconciliation={:?}, router={:?}/{:?}",report["status"],p.outcome,p.reason,p.reconciliation,route.outcome,route.reason);
    if p.outcome!=Outcome::GoalAlreadySatisfied{assert!(p.route.is_none())}
    (p.outcome,p.reason,p.input.map(|f| f.truth),route.outcome,route.reason)
}
#[test]
fn metadata_errors_are_unknown_and_never_derive_truth_on_new_owner_patch() {
    for case in ["current_name_failure","possible_duplicate","direct_metadata_failure","id_failure","kind_failure"] {
       let (receipt, reads)=crate::worker_with_recheck::report_for_case(case);
       assert_eq!(receipt["status"],"scan_incomplete");
       assert_eq!(receipt["scan_complete"],false);
       assert_eq!(reads,0);
       let (element,value)=classify_ui(receipt["status"].as_str());
       assert_eq!(element,Fact::Unknown{reason:ObservationReason::TraversalBudget});
       assert_eq!(value,Fact::Unknown{reason:ObservationReason::TraversalBudget});
       for prior in [None,Some(99),Some(101)]{
          let (outcome,reason,truth,route,why)=inspect_worker_receipt(&receipt,prior);
          assert_eq!(outcome,Outcome::FreshObservationRequired);
          assert_eq!(reason,Reason::InsufficientEvidence);
          assert_eq!(truth,None);
          match prior {
             Some(101)=>assert_eq!((route,why),(router::Route::RefreshObservation,router::Why::EvidenceExpired)),
             _=>assert_eq!((route,why),(router::Route::Blocked,router::Why::MissingEvidence))
          }
       }
    }
}
#[test]
fn healthy_ui_observation_controls_and_ambiguous_generation_policy_stay_separate() {
    for case in ["verified","different","missing","ambiguous"]{
       let (receipt,_)=crate::worker_with_recheck::report_for_case(case);
       for prior in [None,Some(99),Some(101)]{
          let (outcome,reason,truth,route,why)=inspect_worker_receipt(&receipt,prior);
          match case {
            "verified"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::GoalAlreadySatisfied,Reason::ExpectedConfirmed,Some(true),router::Route::ReflexSatisfied,router::Why::Satisfied)),
            "different"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::PlanningBlocked,Reason::ReconciliationConflict,None,router::Route::Blocked,router::Why::EvidenceConflict)),
            "ambiguous"=>assert_eq!((outcome,reason,truth,route,why),(Outcome::PlanningBlocked,Reason::AmbiguousEvidence,None,router::Route::Blocked,router::Why::AmbiguousOwner)),
            "missing"=>{assert_eq!(truth,None);assert!(outcome!=Outcome::GoalAlreadySatisfied)},
            _=>unreachable!()
          }
       }
    }
}
#[test]
fn retained_selector_refuses_independent_drift_counterexample() {
    for case in ["name_changes_during_label","name_fails_during_label"]{
       let (receipt, reads)=crate::worker_with_recheck::report_for_case(case);
       println!("retained selector candidate status={}, diagnostics name={}, readbacks={reads}",receipt["status"],receipt["matches"][0]["name"]);
       assert_eq!(receipt["status"],"scan_incomplete","own observed identity changed before verification");
       assert_eq!(reads,0);
    }
}
#[test]
fn independent_selector_drift_exposes_current_planning_impact_and_proposed_recheck() {
    for case in ["name_changes_during_label","name_fails_during_label"]{
       let (receipt, reads)=crate::worker::report_for_case(case);
       assert_eq!(receipt["status"],"assertion_passed");
       assert_eq!(reads,1);
       assert_eq!(inspect_worker_receipt(&receipt,None).0,Outcome::GoalAlreadySatisfied);
       let (refused,reads)=crate::worker_with_recheck::report_for_case(case);
       println!("recheck candidate status={}, readbacks={reads}",refused["status"]);
       assert_eq!(refused["status"],"scan_incomplete");
       assert_eq!(reads,0);
       assert_eq!(inspect_worker_receipt(&refused,None).0,Outcome::FreshObservationRequired);
    }
}

}
}
