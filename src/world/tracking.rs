//! Bounded in-process lifecycle state over trusted fixture streams.
use super::{
    compatibility, elapsed_us, new_id, observer, task_integrity, Duration, Entity, Fact, Facts,
    FlowLock, Frame, Freshness, Instant, OwnedFixture, Presence, Reason, Result, Serialize, Setup,
    Stream, ValueFinding,
};
use std::collections::VecDeque;

const MAX_ENTITIES: usize = 16;
const MAX_CHANGES: usize = 32;
const OUTPUT_LIMIT: usize = 24 * 1024;
const SCHEMA: &str = "reflexcore.world.tracking.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    AwaitingObservation,
    Present,
    TemporarilyUnobserved,
    Disappeared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Appeared,
    PropertiesChanged,
    ObservationLost,
    ObservationRecovered,
    Disappeared,
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Serialize)]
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

impl Serialize for PropertyMask {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(
            PROPERTIES
                .into_iter()
                .enumerate()
                .filter_map(|(i, property)| ((self.0 & (1 << i)) != 0).then_some(property)),
        )
    }
}

struct Entry {
    stream: Stream,
    generation: u64,
    state: State,
    confirmed_at: [Option<Instant>; 6],
}

#[derive(Serialize)]
struct Current<'a> {
    entity: &'a Entity,
    generation: u64,
    state: State,
    sequence: Option<u64>,
    capture_offset_us: Option<u64>,
    capture_unix_ms: Option<u64>,
    facts: Option<Facts>,
    latest_blockage: Option<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_disk_blockage: Option<Reason>,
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

    fn latest_disk_blockage(&self) -> Option<Reason> {
        let facts = self.stream.last.as_ref()?.facts;
        blockage(facts.independent_disk).or_else(|| blockage(facts.owned_artifact))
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
            latest_disk_blockage: self.latest_disk_blockage(),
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
            profile: super::SourceProfile::Winforms,
            entity,
            id: self.session.clone(),
            epoch: now,
            watermark: now,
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

struct History<'a>(&'a Index);
struct Entities<'a>(&'a Index, Instant);

impl Serialize for History<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.changes())
    }
}

impl Serialize for Entities<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0
                .entries
                .iter()
                .map(|entry| entry.current(self.0.epoch, self.1)),
        )
    }
}

#[derive(Serialize)]
struct Limits {
    entities: usize,
    transitions: usize,
    output_bytes: usize,
}

#[derive(Serialize)]
struct Report<'a> {
    schema: &'static str,
    session: &'a str,
    source_compatibility: &'static str,
    limits: Limits,
    entities: Entities<'a>,
    changes: History<'a>,
    expired_value: Fact<ValueFinding>,
    replacement_starts_empty: bool,
    replacement_disk: Option<Fact<super::DiskFinding>>,
    retired_frame_refused: bool,
    foreground_preserved: bool,
    model_calls: u8,
    startup_us: &'a [u64],
    samples: &'a [Timings],
}

#[derive(Serialize)]
struct Timings {
    owned_window_observed: bool,
    capture_us: u64,
    update_ns: u128,
    query_ns: u128,
}
fn pulse(
    index: &mut Index,
    slot: usize,
    fixture: &mut OwnedFixture,
    timings: &mut Vec<Timings>,
) -> Result<()> {
    let frame = fixture.observe(&index.entries[slot].stream)?;
    let capture_us = frame.capture_us;
    let owned_window_observed = matches!(frame.facts.owned_window, Fact::Known { .. });
    let start = Instant::now();
    index.ingest(frame, start)?;
    let update_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    std::hint::black_box(index.query(slot, start)?);
    timings.push(Timings {
        owned_window_observed,
        capture_us,
        update_ns,
        query_ns: start.elapsed().as_nanos(),
    });
    Ok(())
}

fn start(
    index: &mut Index,
    logical: Option<usize>,
    setup: Setup,
    startup_us: &mut Vec<u64>,
) -> Result<(usize, OwnedFixture)> {
    let at = Instant::now();
    let fixture = index.open(logical, at, |entity| {
        OwnedFixture::prepare_entity(setup, entity)
    })?;
    startup_us.push(elapsed_us(at.elapsed()));
    Ok(fixture)
}

fn tear_down(fixture: &mut OwnedFixture) -> Result<()> {
    fixture.process.child.kill()?;
    fixture.process.child.wait()?;
    Ok(())
}

pub(super) fn run() -> Result<()> {
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut index = Index::new(
        Freshness {
            value_ms: 500,
            ..Freshness::default()
        },
        Instant::now(),
    )?;
    let (mut setup_us, mut timings) = (Vec::with_capacity(3), Vec::with_capacity(8));
    let (slot, mut first) = start(&mut index, None, Setup::Matching, &mut setup_us)?;
    pulse(&mut index, slot, &mut first, &mut timings)?;
    pulse(&mut index, slot, &mut first, &mut timings)?;
    let waits_from = Instant::now();
    while waits_from.elapsed() <= Duration::from_millis(510) {
        task_integrity::check_cancel()?;
        std::thread::sleep(Duration::from_millis(20));
    }
    let expired_value = index
        .query(slot, Instant::now())?
        .facts
        .ok_or("Missing tracked facts")?
        .output_value;
    pulse(&mut index, slot, &mut first, &mut timings)?;
    let delayed = first.observe(&index.entries[slot].stream)?;
    tear_down(&mut first)?;
    pulse(&mut index, slot, &mut first, &mut timings)?;
    drop(first);

    let (slot, mut replacement) = start(&mut index, Some(slot), Setup::Mismatching, &mut setup_us)?;
    let replacement_starts_empty = index.query(slot, Instant::now())?.facts.is_none();
    let retired_refused = index.ingest(delayed, Instant::now()).is_err();
    pulse(&mut index, slot, &mut replacement, &mut timings)?;
    let replacement_disk = index
        .query(slot, Instant::now())?
        .facts
        .map(|facts| facts.independent_disk);
    tear_down(&mut replacement)?;
    pulse(&mut index, slot, &mut replacement, &mut timings)?;
    drop(replacement);

    let (second, mut other) = start(&mut index, None, Setup::Empty, &mut setup_us)?;
    pulse(&mut index, second, &mut other, &mut timings)?;
    let now = Instant::now();
    let report = Report {
        schema: SCHEMA,
        session: &index.session,
        source_compatibility: compatibility(),
        limits: Limits {
            entities: MAX_ENTITIES,
            transitions: MAX_CHANGES,
            output_bytes: OUTPUT_LIMIT,
        },
        entities: Entities(&index, now),
        changes: History(&index),
        expired_value,
        replacement_starts_empty,
        replacement_disk,
        retired_frame_refused: retired_refused,
        foreground_preserved: foreground == observer::foreground_window(),
        model_calls: 0,
        startup_us: &setup_us,
        samples: &timings,
    };
    task_integrity::check_cancel()?;
    let json = serde_json::to_string(&report)?;
    if json.len() > OUTPUT_LIMIT {
        return Err("World tracking report exceeds its byte limit".into());
    }
    println!("{json}");
    Ok(())
}

#[cfg(test)]
#[path = "tracking/tests.rs"]
mod tests;

#[path = "tracking/reconcile.rs"]
pub(super) mod reconcile;
