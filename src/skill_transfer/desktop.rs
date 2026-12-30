//! Offline inspection of the owned desktop export receipt. Deserializing a receipt
//! cannot enroll a training row. Only the test target contains the pinned issuer.
#[cfg(test)]
mod admission;
#[cfg(test)]
pub(super) mod fit;
#[cfg(test)]
mod study_test;
#[cfg(test)]
pub(super) use admission::{admit_owned, Group, OwnedPins, Panel, Row};

use super::contract::{sha256, valid_hash, TransferResult};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;
use std::io::Read;

const ACQUISITION: &str = "reflexcore.desktop-export.acquisition.v1";
const MAX_ROWS: usize = 160;
const MAX_EVENTS: usize = 176;
const MS: u64 = 10_000;
const HORIZON: u64 = 5500 * MS;
const FRESH: u64 = 650 * MS;
const SETTLE: u64 = 1250 * MS;

fn bytes(input: impl Read, max: usize) -> TransferResult<Vec<u8>> {
    let mut buffer = Vec::new();
    input
        .take(max as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|_| "could not read desktop evidence")?;
    if buffer.len() > max {
        return Err("desktop evidence exceeds byte limit".into());
    }
    Ok(buffer)
}

fn id(value: &str) -> bool {
    let alphanumeric = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let data = value.as_bytes();
    !data.is_empty()
        && data.len() <= 80
        && alphanumeric(data[0])
        && alphanumeric(data[data.len() - 1])
        && data.iter().all(|&b| alphanumeric(b) || b"._-".contains(&b))
}

fn uuid(value: &str) -> bool {
    let mut nonzero = false;
    if value.len() != 32 && value.len() != 36 {
        return false;
    }
    for (i, b) in value.bytes().enumerate() {
        if value.len() == 36 && matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if b.is_ascii_digit() || (b'a'..=b'f').contains(&b) {
            nonzero |= b != b'0';
        } else {
            return false;
        }
    }
    nonzero
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Acquisition {
    schema: String,
    manifest_sha256: String,
    collector_sha256: String,
    studio_sha256: String,
    forms_sha256: String,
    wpf_sha256: String,
    #[serde(deserialize_with = "rows")]
    rows: Vec<Trial>,
}

fn rows<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Trial>, D::Error> {
    super::wire::bounded_seq(d, MAX_ROWS, "too many desktop trials")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    id: String,
    seed: u16,
    session_id: String,
    trial: u16,
    attempt_id: String,
    started_100ns: u64,
    ended_100ns: u64,
    dispatched: u16,
    interventions: u16,
    stop: Stop,
    screen_reads: u8,
    file_reads: u8,
    opens: u8,
    #[serde(deserialize_with = "events")]
    events: Vec<Event>,
    truth: Truth,
}

fn events<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Event>, D::Error> {
    super::wire::bounded_seq(d, MAX_EVENTS, "too many desktop witness events")
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
enum Stop {
    ObservationWindowEnded,
    Cancelled,
    Refused,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
enum Channel {
    Screen,
    File,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
enum State {
    #[default]
    Pending,
    Unknown,
    Cancelled,
    Mismatch,
    Confirmed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    witness: Channel,
    state: State,
    reason: String,
    from_100ns: u64,
    to_100ns: u64,
    available_100ns: u64,
    source_attempt: u8,
    generation: u64,
    sequence: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Finding {
    Match,
    Different,
    Unknown,
    Absent,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Producer {
    Fixture,
    Other,
    None,
    Unknown,
}

// Reported from the assessor's observations of the challenge. A manifest
// scenario is a plan and cannot supply this value during deserialization.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Challenge {
    Observe,
    CancelBefore,
    CancelDuring,
    Blocked,
    ForeignWriter,
    SetupFailed,
}

impl Challenge {
    fn consistent(self, row: &Trial) -> bool {
        match self {
            Self::Observe => true,
            Self::CancelBefore => row.dispatched == 0 && row.stop == Stop::Cancelled,
            Self::CancelDuring => row.dispatched == 1 && row.stop == Stop::Cancelled,
            Self::Blocked | Self::SetupFailed => {
                row.dispatched == 0 && matches!(row.stop, Stop::Refused | Stop::Cancelled)
            }
            Self::ForeignWriter => {
                row.truth.effect == "missing" && row.truth.producer == Producer::Other
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Truth {
    attempt_id: String,
    session_id: String,
    trial: u16,
    fixture: String,
    seed: u16,
    layout: String,
    effect: String,
    challenge: Challenge,
    accepted_export: u16,
    accepted_preview: u16,
    screen: Finding,
    bytes: Finding,
    producer: Producer,
    settled: bool,
}

#[derive(Clone, Copy, Default)]
struct Reading {
    state: State,
    start: u64,
}

#[derive(Default)]
struct Stream {
    discontinuities: u16,
    generation_changed: bool,
    reading: Reading,
    polarity: Option<bool>,
    samples: u16,
    attempt: u8,
    generation: u64,
    sequence: u64,
    last_from: u64,
    last_to: u64,
}

impl Stream {
    fn reset(&mut self) {
        self.reading = Reading {
            state: State::Unknown,
            ..Reading::default()
        };
        self.samples = 0;
        self.polarity = None;
    }

    fn sample(&mut self, e: &Event, positive: bool, started: u64) -> TransferResult<()> {
        let from = e.from_100ns;
        let to = e.to_100ns;
        let fresh_since = match e.witness {
            Channel::Screen => from,
            Channel::File => to,
        };
        if to - from > FRESH
            || e.available_100ns - fresh_since > FRESH
            || e.available_100ns - started >= HORIZON
            || e.sequence <= self.sequence
            || e.generation == 0
        {
            return Err("stale or reordered desktop sample".into());
        }
        let state = match e.witness {
            Channel::Screen => {
                if self.attempt == 0
                    || self.generation_changed
                    || e.source_attempt != self.attempt
                    || (self.generation != 0 && e.generation != self.generation)
                    || from <= self.last_from
                {
                    return Err("screen sample outside its capture source".into());
                }
                if self.samples > 0
                    && (e.sequence != self.sequence + 1 || from - self.last_from > FRESH)
                {
                    return Err("screen discontinuity without a recorded gap".into());
                }
                if self.polarity != Some(positive) {
                    // Even a reversal between two scheduled polls breaks
                    // the physical streak. Never reveal its value to policy.
                    if self.polarity.is_some() {
                        self.discontinuities += 1;
                    }
                    self.reset();
                    self.reading.start = from;
                }
                self.samples += 1;
                if self.samples >= 3 && from - self.reading.start >= SETTLE {
                    if positive {
                        State::Confirmed
                    } else {
                        State::Mismatch
                    }
                } else {
                    State::Pending
                }
            }
            Channel::File => {
                if e.source_attempt != 1
                    || e.sequence != self.sequence + 1
                    || from < self.last_to
                    || (self.samples > 0 && from - self.last_to > FRESH)
                    || (e.generation == self.generation && self.polarity != Some(positive))
                {
                    return Err("file sample outside its stable revision".into());
                }
                if e.generation != self.generation {
                    if self.generation.checked_add(1) != Some(e.generation) {
                        return Err("invalid desktop file revision".into());
                    }
                    self.reset();
                    self.reading.start = to;
                }
                self.samples += 1;
                if self.samples >= 2 && from.saturating_sub(self.reading.start) >= SETTLE {
                    if positive {
                        State::Confirmed
                    } else if to - started >= 4000 * MS {
                        State::Mismatch
                    } else {
                        State::Pending
                    }
                } else {
                    State::Pending
                }
            }
        };
        if state != e.state {
            return Err("desktop qualification disagrees with sample streak".into());
        }
        self.polarity = Some(positive);
        self.generation = e.generation;
        self.sequence = e.sequence;
        self.last_from = from;
        self.last_to = to;
        self.reading.state = state;
        Ok(())
    }

    fn gap(&mut self, e: &Event) -> TransferResult<()> {
        if e.state != State::Unknown {
            return Err("desktop gap carries a qualified state".into());
        }
        match (e.witness, e.reason.as_str()) {
            (Channel::Screen, "CaptureOpened" | "CaptureReopened") => {
                if e.source_attempt != self.attempt + 1
                    || e.source_attempt > 3
                    || (e.reason == "CaptureOpened") != (e.source_attempt == 1)
                    || e.generation != 0
                    || e.sequence != 0
                {
                    return Err("invalid desktop source opening".into());
                }
                self.attempt = e.source_attempt;
                self.sequence = 0;
                self.generation = 0;
                self.last_from = e.from_100ns;
                self.last_to = 0;
                self.generation_changed = false;
            }
            (
                Channel::Screen,
                "SequenceGap"
                | "CaptureGap"
                | "GenerationChanged"
                | "InvalidOrStaleFrame"
                | "ScreenReadLimit"
                | "CaptureUnavailable"
                | "Minimized"
                | "SourceLost"
                | "Unsupported"
                | "AccessDenied"
                | "GeometryUnavailable"
                | "DeviceReset"
                | "ProtocolError"
                | "Unresponsive"
                | "Stopped",
            ) if e.source_attempt == self.attempt
                && e.generation == self.generation
                && e.sequence == self.sequence =>
            {
                self.generation_changed |= e.reason == "GenerationChanged";
            }
            (
                Channel::File,
                "Absent"
                | "Unreadable"
                | "UnpublishedMatch"
                | "UnpublishedDifference"
                | "InvalidOrLateRead"
                | "FileReadGap"
                | "ReadPendingAtDeadline"
                | "NoReadAvailable",
            ) if e.source_attempt == 1
                && e.generation == self.generation
                && e.sequence >= self.sequence =>
            {
                if matches!(
                    e.reason.as_str(),
                    "Absent"
                        | "Unreadable"
                        | "UnpublishedMatch"
                        | "UnpublishedDifference"
                        | "InvalidOrLateRead"
                ) {
                    if e.sequence != self.sequence + 1 {
                        return Err("unavailable desktop file completion reused a read".into());
                    }
                    self.sequence = e.sequence;
                    if e.reason != "InvalidOrLateRead" {
                        if e.from_100ns < self.last_to
                            || e.to_100ns - e.from_100ns > FRESH
                            || e.available_100ns - e.to_100ns > FRESH
                        {
                            return Err("stale unavailable desktop file reading".into());
                        }
                        self.last_to = e.to_100ns;
                    }
                }
            }
            _ => return Err("unsupported desktop gap or source identity".into()),
        }
        self.discontinuities += 1;
        self.reset();
        Ok(())
    }
}

// A projected read can expose one raw witness value. Qualification of the
// collector's full stream must never substitute for the policy's own samples.
#[cfg(test)]
#[derive(Clone, Copy)]
struct RawSample {
    discontinuities: u16,
    generation: u64,
    positive: bool,
    from: u64,
    to: u64,
}

#[cfg(test)]
struct Update {
    when: u64,
    channel: Channel,
    sample: Option<RawSample>,
}

#[derive(Default)]
struct Timeline {
    #[cfg(test)]
    updates: Vec<Update>,
    #[cfg(test)]
    full_sampled_finding: Option<super::contract::Outcome>,
}

fn layout_name(value: &str) -> bool {
    matches!(
        value,
        "original"
            | "swapped"
            | "duplicate"
            | "absent"
            | "disabled"
            | "decoy"
            | "stale"
            | "moved"
            | "stacked"
    )
}

fn effect_name(value: &str) -> bool {
    matches!(
        value,
        "both"
            | "screen-only"
            | "file-only"
            | "neither"
            | "overwrite"
            | "early-banner"
            | "non-overlap"
            | "missing"
            | "locked"
    )
}

fn timeline(row: &Trial) -> TransferResult<Timeline> {
    let start = row.started_100ns;
    let end = row.ended_100ns;
    if !id(&row.id)
        || !uuid(&row.attempt_id)
        || !uuid(&row.session_id)
        || row.trial == 0
        || row.truth.attempt_id != row.attempt_id
        || row.truth.session_id != row.session_id
        || row.truth.trial != row.trial
        || row.truth.seed != row.seed
        || !matches!(row.truth.fixture.as_str(), "forms" | "wpf")
        || !layout_name(&row.truth.layout)
        || !effect_name(&row.truth.effect)
        || !row.truth.challenge.consistent(row)
        || row.dispatched > 1
        || row.screen_reads > 32
        || row.file_reads > 20
        || row.opens > 3
        || end < start
        || end - start > 60_000 * MS
        || end > i64::MAX as u64
        || row.interventions != u16::from(row.stop == Stop::Cancelled)
    {
        return Err("invalid desktop trial identity, boundaries or budgets".into());
    }
    if row.stop == Stop::Refused || row.events.is_empty() {
        if row.stop == Stop::ObservationWindowEnded
            || start != 0
            || end != 0
            || row.dispatched != 0
            || row.opens != 0
            || row.screen_reads != 0
            || row.file_reads != 0
            || !row.events.is_empty()
        {
            return Err("pre-observation desktop stop claims reads or a dispatch".into());
        }
        return Ok(Timeline::default());
    }
    if start == 0
        || row.events.len() < 2
        || (row.stop == Stop::ObservationWindowEnded
            && (row.dispatched != 1 || end - start < HORIZON))
    {
        return Err("completed desktop window lacks its action or horizon".into());
    }
    #[cfg(test)]
    let mut data = Timeline::default();
    #[cfg(not(test))]
    let data = Timeline::default();
    let (mut screen, mut file) = (Stream::default(), Stream::default());
    let mut last_available = start;
    let mut screen_samples = 0;
    let mut last_file_sequence = 0;
    for (index, e) in row.events.iter().enumerate() {
        if e.from_100ns < start
            || e.to_100ns < e.from_100ns
            || e.to_100ns > end
            || e.sequence > i64::MAX as u64
            || e.generation > i64::MAX as u64
            || e.available_100ns < e.to_100ns
            || e.available_100ns < last_available
            || e.available_100ns > end + 1000 * MS
            || e.available_100ns > i64::MAX as u64
        {
            return Err("invalid desktop observation or delivery interval".into());
        }
        last_available = e.available_100ns;
        let stream = match e.witness {
            Channel::Screen => &mut screen,
            Channel::File => &mut file,
        };
        if e.witness == Channel::File {
            if e.sequence > u64::from(row.file_reads) || e.sequence < last_file_sequence {
                return Err("invalid desktop file read sequence".into());
            }
            last_file_sequence = e.sequence;
        }
        if index + 2 >= row.events.len() {
            let channel = if index + 2 == row.events.len() {
                Channel::Screen
            } else {
                Channel::File
            };
            let last = match channel {
                Channel::Screen => stream.last_from,
                Channel::File => stream.last_to,
            };
            if stream.samples > 0 && end - last > FRESH {
                return Err("desktop finish omitted expiry of a stale witness".into());
            }
            let (reason, state) = if row.stop == Stop::Cancelled {
                ("Cancelled", State::Cancelled)
            } else {
                (
                    "ObservationWindowEnded",
                    match stream.reading.state {
                        State::Pending => State::Unknown,
                        state => state,
                    },
                )
            };
            if e.reason != reason
                || e.state != state
                || e.witness != channel
                || e.from_100ns != end
                || e.to_100ns != end
                || e.generation != stream.generation
                || (channel == Channel::Screen
                    && (e.source_attempt != screen.attempt || e.sequence != screen.sequence))
                || (channel == Channel::File
                    && (e.source_attempt != 1 || e.sequence != u64::from(row.file_reads)))
            {
                return Err("invalid final desktop witness pair".into());
            }
            continue;
        }
        match e.reason.as_str() {
            "MatchesExpected" | "DiffersFromExpected" => {
                stream.sample(e, e.reason == "MatchesExpected", start)?;
                screen_samples += usize::from(e.witness == Channel::Screen);
            }
            _ => stream.gap(e)?,
        }
        #[cfg(test)]
        data.updates.push(Update {
            when: e.available_100ns - start,
            channel: e.witness,
            sample: match e.reason.as_str() {
                "MatchesExpected" | "DiffersFromExpected" => Some(RawSample {
                    discontinuities: stream.discontinuities,
                    generation: e.generation,
                    positive: e.reason == "MatchesExpected",
                    from: e.from_100ns - start,
                    to: e.to_100ns - start,
                }),
                _ => None,
            },
        });
    }
    if screen.attempt != row.opens || screen_samples > usize::from(row.screen_reads) {
        return Err("desktop capture accounting mismatch".into());
    }
    #[cfg(test)]
    if row.stop == Stop::ObservationWindowEnded
        && matches!(screen.reading.state, State::Confirmed | State::Mismatch)
        && matches!(file.reading.state, State::Confirmed | State::Mismatch)
        && row.events.iter().any(|e| {
            e.witness == Channel::Screen
                && e.source_attempt == screen.attempt
                && e.generation == screen.generation
                && e.state == screen.reading.state
                && matches!(e.reason.as_str(), "MatchesExpected" | "DiffersFromExpected")
                && e.from_100ns >= screen.reading.start.max(file.reading.start)
                && e.from_100ns <= file.last_from
        })
    {
        data.full_sampled_finding = Some(
            if screen.reading.state == State::Confirmed && file.reading.state == State::Confirmed {
                super::contract::Outcome::Confirmed
            } else {
                super::contract::Outcome::Mismatch
            },
        );
    }
    Ok(data)
}

fn parse(data: &[u8]) -> TransferResult<Acquisition> {
    let a: Acquisition =
        serde_json::from_slice(data).map_err(|_| "invalid desktop acquisition JSON")?;
    if a.schema != ACQUISITION
        || a.rows.is_empty()
        || ![
            &a.manifest_sha256,
            &a.collector_sha256,
            &a.studio_sha256,
            &a.forms_sha256,
            &a.wpf_sha256,
        ]
        .into_iter()
        .all(|v| valid_hash(v))
        || a.forms_sha256 == a.wpf_sha256
    {
        return Err("unsupported desktop acquisition or build identity".into());
    }
    let (mut ids, mut seeds, mut attempts, mut trials) = (
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
    );
    for r in &a.rows {
        if !ids.insert(&r.id)
            || !seeds.insert(r.seed)
            || !attempts.insert(r.attempt_id.replace('-', ""))
            || !trials.insert((r.session_id.replace('-', ""), r.trial))
        {
            return Err("reused desktop case, attempt, seed or session trial".into());
        }
    }
    Ok(a)
}

#[derive(Serialize)]
pub(super) struct Inspection {
    schema: &'static str,
    acquisition_sha256: String,
    manifest_sha256: String,
    cases: usize,
    cancelled: usize,
    refused: usize,
    dispatched: usize,
    accepted_exports: usize,
    accepted_previews: usize,
    reported_settled_exports: usize,
    reported_screen_matches: usize,
    reported_byte_matches: usize,
    reported_other_writers: usize,
    training_admitted: bool,
    active_in_core: bool,
}

pub(super) fn inspect(input: impl Read) -> TransferResult<Inspection> {
    let data = bytes(input, 16 * 1024 * 1024)?;
    let a = parse(&data)?;
    for r in &a.rows {
        timeline(r)?;
    }
    Ok(Inspection {
        schema: "reflexcore.desktop-export.inspection.v1",
        acquisition_sha256: sha256(&data),
        manifest_sha256: a.manifest_sha256,
        cases: a.rows.len(),
        cancelled: a.rows.iter().filter(|r| r.stop == Stop::Cancelled).count(),
        refused: a.rows.iter().filter(|r| r.stop == Stop::Refused).count(),
        dispatched: a.rows.iter().map(|r| usize::from(r.dispatched)).sum(),
        accepted_exports: a
            .rows
            .iter()
            .map(|r| usize::from(r.truth.accepted_export))
            .sum(),
        accepted_previews: a
            .rows
            .iter()
            .map(|r| usize::from(r.truth.accepted_preview))
            .sum(),
        // These are claims in the supplied assessor document. Inspection
        // neither attests that document nor promotes a row to a reward.
        reported_settled_exports: a
            .rows
            .iter()
            .filter(|r| r.truth.settled && r.truth.accepted_export == 1)
            .count(),
        reported_screen_matches: a
            .rows
            .iter()
            .filter(|r| r.truth.screen == Finding::Match)
            .count(),
        reported_byte_matches: a
            .rows
            .iter()
            .filter(|r| r.truth.bytes == Finding::Match)
            .count(),
        reported_other_writers: a
            .rows
            .iter()
            .filter(|r| r.truth.producer == Producer::Other)
            .count(),
        training_admitted: false,
        active_in_core: false,
    })
}
