//! Bounded spatial readback for the existing World State frame gate.
//! A correspondence relates two observed text boxes. It cannot identify
//! a control, confer authority, or prove that a quantity or scene is real.
use super::{labels::Label, FrameObservation, Geometry, Packet, Signal, MAX_AGE_100NS};
use reflexcore::rvf1::Header;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::Instant;

#[path = "row_motion.rs"]
mod row_motion;

const COLS: usize = 16;
const ROWS: usize = 12;
const TILES: usize = ROWS * COLS;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Boundary {
    First,
    Geometry,
    Gap,
    Changed,
    Prompt,
    Partial,
    Compared,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Cue {
    Reconnect,
    Inactivity,
    Retry,
    Connection,
}

// The identity is local to the source, generation and OCR reader. "seen"
// counts consecutive matched observations, not elapsed time or confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Anchor {
    first: u64,
    ordinal: u8,
    seen: u32,
    cell: u8,
    number_like: bool,
    // Optional one-based index, within this response only.
    right_of: Option<u8>,
    // No predecessor and competing equally near predecessors are distinct
    // internal observations, even though both omit the ordinal on the wire.
    #[serde(skip)]
    ambiguous_left: bool,
}

pub(in crate::flow::world) const MAX_FIELDS: usize = 6;

pub(in crate::flow::world) fn valid_field_label(name: &str) -> bool {
    name.len() <= 40
        && name.split(' ').count() <= 3
        && name
            .split(' ')
            .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::flow::world) enum FieldUnit {
    Number,
    Percent,
    Quantity,
}

// Ordinals reference this reading only. No extra copy of the value or OCR
// vocabulary is sent over the observation pipe.
#[derive(Debug, Serialize)]
struct FieldGroup {
    words: Vec<u8>,
    value: u8,
    unit: FieldUnit,
}

fn same_left_relation(a: Anchor, old: Anchor, current: &[Anchor], previous: &[Anchor]) -> bool {
    let identity = |item: &Anchor| (item.first, item.ordinal);
    !old.ambiguous_left
        && !a.ambiguous_left
        && old.right_of.map(|n| identity(&previous[n as usize - 1]))
            == a.right_of.map(|n| identity(&current[n as usize - 1]))
}

// A repeated word and a repeated relation are different evidence. Reuse
// the already established reciprocal mapping; don't scan history for each
// candidate caption/value edge.
fn repeated_relations(current: &[Anchor], previous: &[Anchor], old_indices: &[Option<u8>]) -> u64 {
    current
        .iter()
        .zip(old_indices)
        .enumerate()
        .fold(0, |mask, (i, (a, j))| {
            if i < 64
                && j.is_some_and(|j| {
                    same_left_relation(*a, previous[usize::from(j)], current, previous)
                })
            {
                mask | (1u64 << i)
            } else {
                mask
            }
        })
}

struct Candidate {
    words: [u8; 3],
    word_count: u8,
    name: [u8; 40],
    name_len: u8,
    value: u8,
    unit: FieldUnit,
    eligible: bool,
    caption_repeated: bool,
}
impl Candidate {
    fn words(&self) -> &[u8] {
        &self.words[..usize::from(self.word_count)]
    }
    fn name(&self) -> &[u8] {
        &self.name[..usize::from(self.name_len)]
    }
}
fn collect_candidates(
    labels: &[Label],
    current: &[Anchor],
    qualifies: impl Fn(usize) -> bool,
) -> Vec<Candidate> {
    let mut candidates = Vec::<Candidate>::new();
    for (i, anchor) in current.iter().enumerate() {
        if !anchor.number_like {
            continue;
        }
        let value_repeated = qualifies(i);
        let mut caption_repeated = true;
        let mut words = [0; 3];
        let mut word_count = 0;
        let mut next = anchor.right_of;
        while let Some(ordinal) = next {
            let item = current[ordinal as usize - 1];
            if item.number_like {
                break;
            }
            if word_count == words.len() {
                word_count = 0;
                break;
            }
            caption_repeated &= qualifies(ordinal as usize - 1);
            words[word_count] = ordinal;
            word_count += 1;
            next = item.right_of;
        }
        if word_count == 0 {
            continue;
        }
        words[..word_count].reverse();
        let mut name = [0; 40];
        let mut name_len = 0;
        let mut too_long = false;
        for (j, ordinal) in words[..word_count].iter().enumerate() {
            let text = labels[*ordinal as usize - 1].text.as_bytes();
            let separator = usize::from(j != 0);
            let end = name_len + separator + text.len();
            if end > name.len() {
                too_long = true;
                break;
            }
            if separator != 0 {
                name[name_len] = b' ';
            }
            name[name_len + separator..end].copy_from_slice(text);
            name_len = end;
        }
        if too_long || !std::str::from_utf8(&name[..name_len]).is_ok_and(valid_field_label) {
            continue;
        }
        let text = &labels[i].text;
        let unit = if text.ends_with('%') {
            FieldUnit::Percent
        } else if text.starts_with(['x', 'X', '×']) {
            FieldUnit::Quantity
        } else {
            FieldUnit::Number
        };
        candidates.push(Candidate {
            words,
            word_count: word_count as u8,
            name,
            name_len: name_len as u8,
            value: (i + 1) as u8,
            unit,
            eligible: value_repeated && caption_repeated,
            caption_repeated,
        });
    }
    candidates
}

fn current_candidates(
    labels: &[Label],
    current: &[Anchor],
    previous: &[Anchor],
    relations: Option<u64>,
) -> Vec<Candidate> {
    let edge_repeated = |i: usize| {
        if let Some(mask) = relations {
            return mask & (1u64 << i) != 0;
        }
        let a = current[i];
        previous
            .iter()
            .find(|old| (old.first, old.ordinal) == (a.first, a.ordinal))
            .is_some_and(|old| same_left_relation(a, *old, current, previous))
    };
    collect_candidates(labels, current, |i| {
        current[i].seen >= 2 && edge_repeated(i)
    })
}

fn candidate_conflict(candidates: &[Candidate], i: usize) -> bool {
    let group = &candidates[i];
    candidates.iter().enumerate().any(|(j, other)| {
        i != j
            && (group.name().eq_ignore_ascii_case(other.name())
                || group
                    .words()
                    .iter()
                    .any(|word| other.words().contains(word)))
    })
}

fn confirmed_fields(labels: &[Label], candidates: &[Candidate]) -> Vec<FieldGroup> {
    // A changed numeric value may lose its repeated anchor while the
    // competing label relation remains present. It still vetoes a claim of
    // unique identity, but is never admitted as a confirmed field itself.
    let mut count = 0;
    for (i, group) in candidates.iter().enumerate() {
        if !group.eligible {
            continue;
        }
        count += 1;
        if count > MAX_FIELDS || candidate_conflict(candidates, i) {
            return Vec::new();
        }
    }
    let mut groups: Vec<_> = candidates
        .iter()
        .filter(|group| group.eligible)
        .map(|group| FieldGroup {
            words: group.words().to_vec(),
            value: group.value,
            unit: group.unit,
        })
        .collect();
    groups.sort_by_key(|g| {
        let value = &labels[g.value as usize - 1];
        (value.top, value.left)
    });
    groups
}

#[cfg(test)]
fn field_groups(
    labels: &[Label],
    current: &[Anchor],
    previous: &[Anchor],
    relations: Option<u64>,
) -> Vec<FieldGroup> {
    confirmed_fields(
        labels,
        &current_candidates(labels, current, previous, relations),
    )
}

// A pairwise hint for a future bounded reread: this is not a verified
// measurement, stable control identity, goal, action, or training label.
// Current ordinals refer to this reading; previous_value_ordinal refers only to the
// immediately preceding accepted reading identified by Delta.previous.
#[derive(Debug, Serialize)]
struct PendingFieldReobservation {
    words: Vec<u8>,
    value: u8,
    previous_value_ordinal: u8,
    unit: FieldUnit,
    reason: &'static str,
}

fn unique_numeric_overlap(labels: &[Label], anchors: &[Anchor], needle: &Label) -> Option<usize> {
    let mut matches = labels
        .iter()
        .zip(anchors)
        .enumerate()
        .filter(|(_, (label, anchor))| anchor.number_like && overlap_matches(label, needle));
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

// A missing numeric OCR token cannot make a second visible caption unique.
// Compare complete textual chains as well as numeric-backed candidates.
// This is a conservative veto only; never use these chains to create a hint.
fn competing_caption(labels: &[Label], anchors: &[Anchor], candidate: &Candidate) -> bool {
    let own_tail = candidate.words()[usize::from(candidate.word_count - 1)];
    for (i, anchor) in anchors.iter().enumerate() {
        if anchor.number_like || (i + 1) as u8 == own_tail {
            continue;
        }
        let mut words = [0u8; 3];
        let mut len = 0;
        let mut next = Some((i + 1) as u8);
        while let Some(ordinal) = next {
            let item = &anchors[usize::from(ordinal - 1)];
            if item.number_like {
                break;
            }
            if len == words.len() {
                len = 0;
                break;
            }
            words[len] = ordinal;
            len += 1;
            next = item.right_of;
        }
        if len == 0 {
            continue;
        }
        // Compare the exact joined bytes, with ASCII case as a veto only.
        // Match the existing structural grammar, including a multiword OCR
        // token. No extra string or candidate allocation is needed.
        let mut offset = 0;
        let mut matched = true;
        for (j, ordinal) in words[..len].iter().rev().enumerate() {
            if j != 0 {
                if candidate.name().get(offset) != Some(&b' ') {
                    matched = false;
                    break;
                }
                offset += 1;
            }
            let text = labels[usize::from(*ordinal - 1)].text.as_bytes();
            let end = offset + text.len();
            if !candidate
                .name()
                .get(offset..end)
                .is_some_and(|part| part.eq_ignore_ascii_case(text))
            {
                matched = false;
                break;
            }
            offset = end;
        }
        if matched && offset == candidate.name().len() {
            return true;
        }
    }
    false
}

fn pending_fields(
    candidates: &[Candidate],
    labels: &[Label],
    anchors: &[Anchor],
    old: &Layout,
    old_indices: &[Option<u8>],
    confirmed_count: usize,
) -> Vec<PendingFieldReobservation> {
    let plausible = |candidate: &Candidate| {
        let i = usize::from(candidate.value - 1);
        candidate.caption_repeated
            && anchors[i].seen == 1
            && !anchors[i].ambiguous_left
            && old_indices[i].is_none()
    };
    // Do no historical candidate extraction on stable, missing or
    // uncorroborated captions. This list is local to this pair only.
    if !candidates.iter().any(plausible) || confirmed_count >= MAX_FIELDS {
        return Vec::new();
    }
    // A globally refused confirmed list is not evidence that the scene
    // has spare unique fields. Preserve that fail-closed boundary.
    if candidates.iter().filter(|c| c.eligible).count() != confirmed_count {
        return Vec::new();
    }
    let previous = collect_candidates(&old.labels, &old.anchors, |_| false);
    let used_old = old_indices
        .iter()
        .flatten()
        .fold(0u64, |mask, index| mask | (1u64 << index));
    let mut used_pending = 0u64;
    let mut pending = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        if !plausible(candidate)
            || candidate_conflict(candidates, index)
            || competing_caption(labels, anchors, candidate)
        {
            continue;
        }
        let i = usize::from(candidate.value - 1);
        // All numeric regions, including a duplicate without a valid
        // caption or with a different unit, participate in uniqueness.
        let Some(j) = unique_numeric_overlap(&old.labels, &old.anchors, &labels[i]) else {
            continue;
        };
        if unique_numeric_overlap(labels, anchors, &old.labels[j]) != Some(i)
            || used_old & (1u64 << j) != 0
            || labels[i].text == old.labels[j].text
        {
            continue;
        }
        let Some((old_index, prior)) = previous
            .iter()
            .enumerate()
            .find(|(_, p)| usize::from(p.value - 1) == j)
        else {
            continue;
        };
        if prior.unit != candidate.unit
            || candidate_conflict(&previous, old_index)
            || competing_caption(&old.labels, &old.anchors, prior)
            || prior.word_count != candidate.word_count
            || !candidate
                .words()
                .iter()
                .zip(prior.words())
                .all(|(word, previous_word)| {
                    old_indices[usize::from(*word - 1)] == Some(*previous_word - 1)
                })
            || !same_left_relation(anchors[i], old.anchors[j], anchors, &old.anchors)
        {
            continue;
        }
        if used_pending & (1u64 << j) != 0 || pending.len() + confirmed_count >= MAX_FIELDS {
            return Vec::new();
        }
        used_pending |= 1u64 << j;
        pending.push(PendingFieldReobservation {
            words: candidate.words().to_vec(),
            value: candidate.value,
            previous_value_ordinal: prior.value,
            unit: candidate.unit,
            reason: "numeric_reading_changed",
        });
    }
    pending.sort_by_key(|item| {
        let value = &labels[usize::from(item.value - 1)];
        (value.top, value.left)
    });
    pending
}

// Local mix-up protection while the reader still owns its label Vec.
// The capture gate establishes the source. This seal does not attest pixels,
// and is never serialized or accepted from a remote caller.
#[derive(Debug)]
struct RetentionSeal {
    packet: Packet,
    observed: i64,
    accepted_at: Instant,
    light: bool,
    digest: [u8; 32],
}

impl RetentionSeal {
    fn digest(labels: &[Label], tiles: &[u8; TILES]) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"reflexcore.world.layout_retention.v1");
        hash.update((labels.len() as u64).to_le_bytes());
        for label in labels {
            // Fixed framing and two updates per bounded label, no scratch Vec.
            let mut metadata = [0u8; 20];
            for (slot, value) in metadata.chunks_exact_mut(4).zip([
                label.left,
                label.top,
                label.right,
                label.bottom,
                label.text.len() as u32,
            ]) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
            hash.update(metadata);
            hash.update(label.text.as_bytes());
        }
        hash.update(tiles);
        hash.finalize().into()
    }

    fn new(frame: FrameObservation, labels: &[Label], light: bool, tiles: &[u8; TILES]) -> Self {
        Self {
            packet: frame.frame,
            observed: frame.observed,
            accepted_at: frame.accepted_at,
            light,
            digest: Self::digest(labels, tiles),
        }
    }

    fn matches(
        &self,
        frame: FrameObservation,
        labels: &[Label],
        light: bool,
        tiles: &[u8; TILES],
    ) -> bool {
        self.packet == frame.frame
            && self.observed == frame.observed
            && self.accepted_at == frame.accepted_at
            && self.light == light
            && self.digest == Self::digest(labels, tiles)
    }
}

// Reuse the native wire's dimensions and signed-counter limits exactly.
fn frame_payload_len(frame: FrameObservation) -> Option<usize> {
    let packet = frame.frame;
    if packet.status != Signal::Live
        || packet.captured <= 0
        || packet.captured > packet.received
        || packet.received > frame.observed
        || !frame
            .observed
            .checked_sub(packet.captured)
            .is_some_and(|age| (0..=MAX_AGE_100NS).contains(&age))
    {
        return None;
    }
    Header {
        status: packet.status,
        width: packet.size.width,
        height: packet.size.height,
        generation: packet.generation,
        sequence: packet.sequence,
        captured: packet.captured,
    }
    .payload_len()
    .ok()
}

fn valid_labels(size: Geometry, labels: &[Label]) -> bool {
    // Match the existing OCR reader's public bounds. It may add one focused
    // word only below its 48-label cap. No extra label payload survives.
    labels.len() <= 48
        && labels.iter().all(|l| {
            l.left < l.right
                && l.right <= size.width
                && l.top < l.bottom
                && l.bottom <= size.height
                && l.text.len() <= 96
                && !l.text.trim().is_empty()
                && !l.text.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
        })
}

#[derive(Serialize, Debug)]
pub(super) struct Delta {
    previous: Option<u64>,
    boundary: Boundary,
    cue: Option<Cue>,
    cue_word: Option<u8>,
    changed_tiles: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    row_motion: Option<row_motion::RowMotion>,
    unmatched: Option<u8>,
    #[serde(skip)]
    partial_input: bool,
    #[serde(skip)]
    retention: Option<RetentionSeal>,
    anchors: Vec<Anchor>,
    fields: Vec<FieldGroup>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pending_field_reobservations: Vec<PendingFieldReobservation>,
}

impl Delta {
    fn invalid(boundary: Boundary) -> Self {
        Self {
            previous: None,
            boundary,
            cue: None,
            cue_word: None,
            changed_tiles: None,
            row_motion: None,
            unmatched: None,
            partial_input: true,
            retention: None,
            anchors: Vec::new(),
            fields: Vec::new(),
            pending_field_reobservations: Vec::new(),
        }
    }

    /// False means the reader must discard the whole reading and reset
    /// downstream temporal studies, not publish a partial observed receipt.
    /// The caller's final source/freshness check is still required.
    pub(super) fn input_valid(&self) -> bool {
        self.retention.is_some()
    }

    pub(super) fn previous_word(&self, index: usize) -> Option<usize> {
        self.anchors
            .get(index)?
            .right_of
            .map(|n| usize::from(n - 1))
    }

    pub(super) fn repeated(&self, index: usize) -> bool {
        self.boundary == Boundary::Compared && self.anchors.get(index).is_some_and(|a| a.seen > 1)
    }

    pub(super) fn track(&self, index: usize) -> Option<(u64, u8)> {
        self.repeated(index).then(|| {
            let a = self.anchors[index];
            (a.first, a.ordinal)
        })
    }

    pub(super) fn prompt_word(&self) -> Option<u8> {
        self.cue_word
    }
}

pub(super) struct Layout {
    frame: FrameObservation,
    tiles: [u8; TILES],
    light: bool,
    cue: Option<Cue>,
    partial: bool,
    bound: bool,
    labels: Vec<Label>,
    anchors: Vec<Anchor>,
}

impl Layout {
    // Read a fixed set of patch means from the frame already borrowed for
    // OCR. Keep no image, and never use a signature match as positive proof.
    fn sample(size: Geometry, pixels: &[u8]) -> [u8; TILES] {
        let w = size.width as usize;
        let h = size.height as usize;
        std::array::from_fn(|i| {
            let mut sum = 0u32;
            for dy in [1, 3] {
                let y = ((i / COLS) * 4 + dy) * h / (ROWS * 4);
                for dx in [1, 3] {
                    let x = ((i % COLS) * 4 + dx) * w / (COLS * 4);
                    let offset = 4 * (y * w + x);
                    let p = &pixels[offset..offset + 3];
                    sum += u32::from(p[0]) + 2 * u32::from(p[1]) + u32::from(p[2]);
                }
            }
            (sum / 16) as u8
        })
    }

    pub(super) fn retain(
        frame: FrameObservation,
        delta: Delta,
        labels: Vec<Label>,
        light: bool,
        tiles: [u8; TILES],
    ) -> Self {
        let bound = delta.input_valid()
            && delta.anchors.len() == labels.len()
            && valid_labels(frame.frame.size, &labels)
            && delta
                .retention
                .as_ref()
                .is_some_and(|seal| seal.matches(frame, &labels, light, &tiles));
        if !bound {
            // Do not seed any future comparison with an invalid receipt.
            return Self {
                frame,
                light,
                tiles: [0; TILES],
                labels: Vec::new(),
                anchors: Vec::new(),
                partial: true,
                cue: None,
                bound: false,
            };
        }
        Self {
            frame,
            light,
            tiles,
            labels,
            anchors: delta.anchors,
            partial: delta.partial_input,
            cue: delta.cue,
            bound: true,
        }
    }

    pub(super) fn compare(
        old: Option<&Self>,
        frame: FrameObservation,
        pixels: &[u8],
        labels: &[Label],
        light: bool,
        partial: bool,
    ) -> (Delta, [u8; TILES]) {
        let packet = frame.frame;
        // Invalid timing, including replayed or foreign-generation history,
        // never becomes a new baseline. A valid large forward gap may seed.
        let old = old.filter(|prior| prior.bound);
        if packet.sequence == 0
            || packet.generation == 0
            || packet.captured <= 0
            || packet.captured > packet.received
            || packet.received > frame.observed
            || !frame
                .observed
                .checked_sub(packet.captured)
                .is_some_and(|age| (0..=MAX_AGE_100NS).contains(&age))
            || old.is_some_and(|prior| {
                let last = prior.frame.frame;
                packet.generation < last.generation
                    || packet.sequence <= last.sequence
                    || packet.captured <= last.captured
                    || frame.observed <= prior.frame.observed
            })
        {
            return (Delta::invalid(Boundary::Gap), [0; TILES]);
        }
        if frame_payload_len(frame) != Some(pixels.len())
            || !valid_labels(packet.size, labels)
            || old.is_some_and(|prior| {
                packet.generation == prior.frame.frame.generation
                    && packet.size != prior.frame.frame.size
            })
        {
            return (Delta::invalid(Boundary::Partial), [0; TILES]);
        }
        let tiles = Self::sample(packet.size, pixels);
        let mut anchors = Vec::with_capacity(labels.len());
        let mut cue = None;
        let mut cue_word = None;
        for (i, label) in labels.iter().enumerate() {
            let (left, ambiguous_left) = neighbor(labels, label);
            let word = clean(&label.text);
            let before = left.map(|k| clean(&labels[k].text)).unwrap_or_default();
            if cue.is_none() {
                cue = hint(before, word);
                cue_word = cue.map(|_| (i + 1) as u8);
            }
            let col = (label.left + label.right) * 3 / (2 * packet.size.width);
            let row = (label.top + label.bottom) * 3 / (2 * packet.size.height);
            anchors.push(Anchor {
                first: packet.sequence,
                ordinal: (i + 1) as u8,
                seen: 1,
                cell: (3 * row + col) as u8,
                number_like: number_like(&label.text),
                right_of: left.map(|k| (k + 1) as u8),
                ambiguous_left,
            });
        }
        let mut result = Delta {
            previous: None,
            cue,
            cue_word,
            partial_input: partial,
            retention: Some(RetentionSeal::new(frame, labels, light, &tiles)),
            boundary: Boundary::First,
            changed_tiles: None,
            row_motion: None,
            unmatched: None,
            anchors,
            fields: Vec::new(),
            pending_field_reobservations: Vec::new(),
        };
        let Some(old) = old else {
            if cue.is_some() {
                result.boundary = Boundary::Prompt;
            } else if partial {
                result.boundary = Boundary::Partial;
            }
            return (result, tiles);
        };
        let last = old.frame.frame;
        // Comparing two time stamps can delimit a historical observation.
        // Old evidence can never be returned as a current observation.
        result.boundary = if last.generation != packet.generation
            || last.size != packet.size
            || old.light != light
        {
            Boundary::Geometry
        } else if packet.captured - last.captured > MAX_AGE_100NS {
            Boundary::Gap
        } else if cue.is_some() || old.cue.is_some() {
            Boundary::Prompt
        } else if partial || old.partial {
            Boundary::Partial
        } else {
            let count = tiles
                .iter()
                .zip(old.tiles)
                .filter(|(a, b)| a.abs_diff(*b) >= 36)
                .count();
            result.changed_tiles = Some(count as u16);
            if count >= TILES / 4 {
                Boundary::Changed
            } else {
                Boundary::Compared
            }
        };
        if result.boundary == Boundary::Compared {
            result.previous = Some(last.sequence);
            // Report motion independently from identity. A displaced word
            // never inherits the authority of an old, stationary target.
            result.row_motion = row_motion::estimate(&old.labels, labels, packet.size.height);
            let mut reused = 0;
            let mut old_indices = [None; 64];
            reciprocal_matches(&old.labels, labels, |i, j| {
                if let Some(slot) = old_indices.get_mut(i) {
                    *slot = u8::try_from(j).ok();
                }
                let prior = &old.anchors[j];
                result.anchors[i].first = prior.first;
                result.anchors[i].ordinal = prior.ordinal;
                result.anchors[i].seen = prior.seen.saturating_add(1);
                reused += 1;
            });
            result.unmatched = Some((old.labels.len() - reused) as u8);
            let relations = (labels.len().max(old.labels.len()) <= old_indices.len()).then(|| {
                repeated_relations(&result.anchors, &old.anchors, &old_indices[..labels.len()])
            });
            let candidates = current_candidates(labels, &result.anchors, &old.anchors, relations);
            result.fields = confirmed_fields(labels, &candidates);
            if relations.is_some() {
                result.pending_field_reobservations = pending_fields(
                    &candidates,
                    labels,
                    &result.anchors,
                    old,
                    &old_indices[..labels.len()],
                    result.fields.len(),
                );
            }
        }
        (result, tiles)
    }
}

fn clean(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_ascii_punctuation())
}

fn number_like(s: &str) -> bool {
    let v = s
        .strip_suffix('%')
        .or_else(|| s.strip_prefix(['X', 'x', '×']))
        .unwrap_or(s);
    !v.is_empty() && v.bytes().all(|n| n.is_ascii_digit())
}

// Optional, conservative display hints. These are never a command to
// reconnect or an assertion about a service. Missing a cue means unknown.
fn hint(left: &str, word: &str) -> Option<Cue> {
    let pair = |a: &str, b: &str| left.eq_ignore_ascii_case(a) && word.eq_ignore_ascii_case(b);
    if word.eq_ignore_ascii_case("reconnect") {
        Some(Cue::Reconnect)
    } else if pair("still", "there") || pair("anyone", "there") || pair("to", "inactivity") {
        Some(Cue::Inactivity)
    } else if pair("try", "again") {
        Some(Cue::Retry)
    } else if pair("connection", "lost") {
        Some(Cue::Connection)
    } else {
        None
    }
}

fn span(a: u32, b: u32, c: u32, d: u32) -> u32 {
    b.min(d).saturating_sub(a.max(c))
}

fn neighbor(all: &[Label], next: &Label) -> (Option<usize>, bool) {
    let mut best = None;
    let mut ambiguous = false;
    let mut gap = u32::MAX;
    for (i, w) in all.iter().enumerate() {
        let Some(distance) = next.left.checked_sub(w.right) else {
            continue;
        };
        let height = (next.bottom - next.top).max(w.bottom - w.top);
        if distance > 2 * height || 2 * span(w.top, w.bottom, next.top, next.bottom) < height {
            continue;
        }
        if distance < gap {
            best = Some(i);
            ambiguous = false;
            gap = distance;
        } else if distance == gap {
            best = None;
            ambiguous = true;
        }
    }
    (best, ambiguous)
}

#[inline]
fn overlap_matches(l: &Label, needle: &Label) -> bool {
    let area = |l: &Label| (l.right - l.left) * (l.bottom - l.top);
    let overlap = span(l.left, l.right, needle.left, needle.right)
        * span(l.top, l.bottom, needle.top, needle.bottom);
    // Same spelling is checked separately. Require at least 75% IoU.
    4 * overlap >= 3 * (area(l) + area(needle) - overlap)
}

fn unique_match(all: &[Label], needle: &Label) -> Option<usize> {
    let area = |l: &Label| (l.right - l.left) * (l.bottom - l.top);
    let mut matching = all.iter().enumerate().filter(|(_, l)| {
        if l.text != needle.text {
            return false;
        }
        let overlap = span(l.left, l.right, needle.left, needle.right)
            * span(l.top, l.bottom, needle.top, needle.bottom);
        // Same spelling and at least 75% intersection over union in both directions.
        4 * overlap >= 3 * (area(l) + area(needle) - overlap)
    });
    let (i, _) = matching.next()?;
    matching.next().is_none().then_some(i)
}

// Only exact, reciprocal one-to-one matches inherit a previous track.
// Group by the original spelling, not a hash or a normalized word: this
// avoids comparing unrelated boxes and keeps repeated words distinct when
// the measured geometry independently identifies each occurrence.
#[inline]
fn reciprocal_legacy(old: &[Label], current: &[Label], inherit: &mut impl FnMut(usize, usize)) {
    for (i, label) in current.iter().enumerate() {
        if let Some(j) = unique_match(old, label) {
            if unique_match(current, &old[j]) == Some(i) {
                inherit(i, j);
            }
        }
    }
}

fn reciprocal_matches(old: &[Label], current: &[Label], mut inherit: impl FnMut(usize, usize)) {
    const CAP: usize = 64;
    // The full paired panel showed the strongest sorting gains at large
    // label counts; use the previous small-list path below that crossover.
    let min = old.len().min(current.len());
    if min < 32 || old.len().max(current.len()) > CAP {
        reciprocal_legacy(old, current, &mut inherit);
        return;
    }
    let dense = |labels: &[Label]| {
        labels[0].text == labels[1].text
            && overlap_matches(&labels[0], &labels[1])
            && labels[0].text == labels[labels.len() / 2].text
            && overlap_matches(&labels[0], &labels[labels.len() / 2])
    };
    let indistinguishable = |labels: &[Label]| {
        let first = &labels[0];
        labels[1..].iter().all(|other| {
            first.text == other.text
                && (first.left, first.top, first.right, first.bottom)
                    == (other.left, other.top, other.right, other.bottom)
        })
    };
    // Dense repeats already terminate quickly in the original reciprocal
    // search. In the fully identical case no match can be unique at all.
    if dense(old) && dense(current) {
        if indistinguishable(old) || indistinguishable(current) {
            return;
        }
        reciprocal_legacy(old, current, &mut inherit);
        return;
    }
    let indices = |len: usize| {
        let mut a = [0u8; CAP];
        for (i, slot) in a[..len].iter_mut().enumerate() {
            *slot = i as u8;
        }
        a
    };
    let mut before = indices(old.len());
    let mut now = indices(current.len());
    let before = &mut before[..old.len()];
    let now = &mut now[..current.len()];
    before.sort_unstable_by(|a, b| old[*a as usize].text.cmp(&old[*b as usize].text));
    now.sort_unstable_by(|a, b| current[*a as usize].text.cmp(&current[*b as usize].text));
    let range = |order: &[u8], labels: &[Label], start: usize| {
        let name = &labels[order[start] as usize].text;
        start
            + order[start..]
                .iter()
                .take_while(|i| labels[**i as usize].text == *name)
                .count()
    };
    let unique = |order: &[u8], labels: &[Label], needle: &Label| {
        let mut found = order
            .iter()
            .copied()
            .filter(|i| overlap_matches(&labels[*i as usize], needle));
        let i = found.next()?;
        found.next().is_none().then_some(i)
    };
    // Report in original OCR order, regardless of sorting or tie ordering.
    let mut matches = [None; CAP];
    let (mut a, mut b) = (0, 0);
    while a < before.len() && b < now.len() {
        let a_name = &old[before[a] as usize].text;
        let b_name = &current[now[b] as usize].text;
        match a_name.cmp(b_name) {
            std::cmp::Ordering::Less => a = range(before, old, a),
            std::cmp::Ordering::Greater => b = range(now, current, b),
            std::cmp::Ordering::Equal => {
                let a_end = range(before, old, a);
                let b_end = range(now, current, b);
                let older = &before[a..a_end];
                let newer = &now[b..b_end];
                if older.len() == 1 && newer.len() == 1 {
                    let j = older[0] as usize;
                    let i = newer[0] as usize;
                    if overlap_matches(&old[j], &current[i]) {
                        matches[i] = Some(j as u8);
                    }
                } else {
                    let identical = |labels: &[Label], group: &[u8]| {
                        let head = &labels[group[0] as usize];
                        group.len() > 1
                            && group[1..].iter().all(|i| {
                                let other = &labels[*i as usize];
                                (head.left, head.top, head.right, head.bottom)
                                    == (other.left, other.top, other.right, other.bottom)
                            })
                    };
                    if identical(old, older) || identical(current, newer) {
                        (a, b) = (a_end, b_end);
                        continue;
                    }
                    for &i in newer {
                        if let Some(j) = unique(older, old, &current[i as usize]) {
                            if unique(newer, current, &old[j as usize]) == Some(i) {
                                matches[i as usize] = Some(j);
                            }
                        }
                    }
                }
                (a, b) = (a_end, b_end);
            }
        }
    }
    for (i, j) in matches[..current.len()].iter().enumerate() {
        if let Some(j) = j {
            inherit(i, *j as usize);
        }
    }
}

#[cfg(test)]
#[path = "reobservation_budget.rs"]
mod reobservation_budget;

#[cfg(test)]
#[path = "semantic_reobservation_study.rs"]
mod semantic_reobservation_study;

#[cfg(test)]
mod tests {
    use super::super::{Packet, Signal};
    use super::*;
    use std::time::Instant;

    fn observed(seq: u64) -> FrameObservation {
        let captured = (seq * 5_000_000) as i64;
        FrameObservation {
            frame: Packet {
                status: Signal::Live,
                size: Geometry {
                    width: 128,
                    height: 96,
                },
                generation: 1,
                sequence: seq,
                captured,
                received: captured + 10,
                marker: None,
            },
            observed: captured + 20,
            accepted_at: Instant::now(),
        }
    }

    fn word(left: u32, top: u32, text: &str) -> Label {
        Label {
            left,
            top,
            right: left + 25,
            bottom: top + 12,
            text: text.to_owned(),
        }
    }

    const DARK: &[u8] = &[0; 128 * 96 * 4];
    const WHITE: &[u8] = &[255; 128 * 96 * 4];

    fn start(labels: Vec<Label>, partial: bool) -> Layout {
        let frame = observed(1);
        let (delta, tiles) = Layout::compare(None, frame, DARK, &labels, false, partial);
        Layout::retain(frame, delta, labels, false, tiles)
    }

    #[test]
    fn reciprocal_name_buckets_match_the_original_for_dense_sparse_and_permuted_boxes() {
        let baseline = |old: &[Label], now: &[Label]| {
            now.iter()
                .enumerate()
                .filter_map(|(i, label)| {
                    let j = unique_match(old, label)?;
                    (unique_match(now, &old[j]) == Some(i)).then_some((i, j))
                })
                .collect::<Vec<_>>()
        };
        let check = |old: &[Label], now: &[Label]| {
            let mut actual = Vec::new();
            reciprocal_matches(old, now, |i, j| actual.push((i, j)));
            assert_eq!(actual, baseline(old, now));
        };
        for n in [0, 1, 4, 8, 9, 16, 24, 32, 48, 64, 65] {
            for m in [0, 1, 8, 9, 16, 32, 48, 64, 65] {
                for mode in 0..5 {
                    let labels = |len: usize, flip: bool| {
                        (0..len)
                            .map(|k| {
                                let j = if flip { len - 1 - k } else { k };
                                let name = match mode {
                                    0 => format!("Word{j}"),
                                    1 => "Same".into(),
                                    2 => "Same".into(),
                                    3 => format!("Word{}", j % 5),
                                    _ => format!("{}{}", if flip { "New" } else { "Old" }, j),
                                };
                                let x = if mode == 1 { 0 } else { (j % 8) as u32 * 40 };
                                let y = if mode == 1 { 0 } else { (j / 8) as u32 * 20 };
                                let shift = if mode == 3 && flip {
                                    (j % 3) as u32 * 4
                                } else {
                                    0
                                };
                                word(x + shift, y, &name)
                            })
                            .collect::<Vec<_>>()
                    };
                    check(&labels(n, false), &labels(m, true));
                }
            }
        }
        // Reciprocal ambiguity: one candidate can be unique in one direction
        // while the same old box matches two current boxes.
        let make = |x: u32| Label {
            left: x,
            top: 0,
            right: x + 40,
            bottom: 10,
            text: "Same".into(),
        };
        let mut old = vec![make(0), make(10)];
        let mut now = vec![make(0), make(5)];
        for i in 0..32 {
            old.push(word(100 + i * 30, 40, &format!("Other{i}")));
            now.push(word(100 + i * 30, 40, &format!("Other{i}")));
        }
        check(&old, &now);
        check(&now, &old);
        now.reverse();
        check(&old, &now);

        let mut seed = 0x7d39_29c1u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        };
        for _ in 0..1024 {
            let n = 17 + (random() % 32) as usize;
            let make = |random: &mut dyn FnMut() -> u32| {
                (0..n)
                    .map(|_| {
                        let x = random() % 100;
                        let y = random() % 70;
                        let w = 7 + random() % 24;
                        let h = 5 + random() % 18;
                        Label {
                            left: x,
                            top: y,
                            right: x + w,
                            bottom: y + h,
                            text: ["Score", "score", "Time", "Left", "Ready", "Å", "71%"]
                                [(random() % 7) as usize]
                                .into(),
                        }
                    })
                    .collect::<Vec<_>>()
            };
            check(&make(&mut random), &make(&mut random));
        }
        let edge = |shift| Label {
            left: shift,
            top: 0,
            right: shift + 7,
            bottom: 10,
            text: "Boundary".into(),
        };
        assert!(overlap_matches(&edge(0), &edge(1)));
        assert!(!overlap_matches(&edge(0), &edge(2)));
    }

    #[test]
    fn detached_layout_cannot_retain_substituted_labels_frame_mode_or_pixels() {
        let make = || vec![word(4, 3, "Score"), word(34, 3, "7")];
        for mutation in 0..10 {
            let frame = observed(1);
            let mut labels = make();
            let (delta, mut tiles) = Layout::compare(None, frame, DARK, &labels, false, false);
            let mut supplied_frame = frame;
            let mut light = false;
            match mutation {
                0 => labels[0].text = "Lives".into(),
                1 => labels.swap(0, 1),
                2 => labels[0].left += 1,
                3 => labels.pop().map(drop).unwrap(),
                4 => labels.push(word(5, 35, "Extra")),
                5 => supplied_frame.frame.sequence += 1,
                6 => supplied_frame.observed += 1,
                7 => supplied_frame.accepted_at += std::time::Duration::from_micros(1),
                8 => light = true,
                _ => tiles[0] ^= 1,
            }
            let retained = Layout::retain(supplied_frame, delta, labels, light, tiles);
            assert!(!retained.bound, "mutation {mutation}");
            assert!(retained.labels.is_empty() && retained.anchors.is_empty());
            let frame = observed(2);
            let labels = make();
            let (delta, tiles) =
                Layout::compare(Some(&retained), frame, DARK, &labels, false, false);
            assert_eq!(delta.boundary, Boundary::First);
            assert!(delta.fields.is_empty() && delta.row_motion.is_none());
            assert!(delta.anchors.iter().all(|a| a.seen == 1));
            let recovered = Layout::retain(frame, delta, labels, false, tiles);
            let latest =
                Layout::compare(Some(&recovered), observed(3), DARK, &make(), false, false).0;
            assert_eq!(latest.fields.len(), 1);
        }
    }

    #[test]
    fn empty_and_maximum_valid_readings_preserve_exact_retention() {
        for count in [0, 48] {
            let frame = observed(1);
            let labels = (0..count)
                .map(|_| word(4, 3, &"A".repeat(96)))
                .collect::<Vec<_>>();
            let (delta, tiles) = Layout::compare(None, frame, DARK, &labels, false, false);
            assert!(delta.input_valid());
            assert_eq!(delta.anchors.len(), count);
            let layout = Layout::retain(frame, delta, labels, false, tiles);
            assert!(layout.bound);
            assert_eq!(layout.labels.len(), count);
        }
    }

    #[test]
    fn malformed_layout_inputs_fail_closed_without_seeding_history() {
        let make = || vec![word(4, 3, "Score"), word(34, 3, "7")];
        let good = start(make(), false);
        for case in 0..17 {
            let mut frame = observed(2);
            let mut labels = make();
            let mut pixels = DARK.to_vec();
            match case {
                0 => frame.frame.size.width = 0,
                1 => frame.frame.size.height = 2161,
                2 => pixels.pop().map(drop).unwrap(),
                3 => pixels.push(0),
                4 => labels[0].right = labels[0].left,
                5 => labels[0].bottom = 97,
                6 => labels[0].text.clear(),
                7 => labels[0].text = "a".repeat(97),
                8 => labels[0].text = "A\u{202e}B".into(),
                9 => labels = (0..49).map(|_| word(4, 3, "Same")).collect(),
                10 => frame.frame.sequence = i64::MAX as u64 + 1,
                11 => frame.frame.generation = 0,
                12 => frame.frame.captured = 0,
                13 => frame.frame.received = frame.frame.captured - 1,
                14 => frame.observed = frame.frame.received - 1,
                15 => frame.observed = frame.frame.captured + MAX_AGE_100NS + 1,
                _ => frame.frame.status = Signal::Heartbeat,
            }
            let (delta, tiles) =
                Layout::compare(Some(&good), frame, &pixels, &labels, false, false);
            assert!(
                matches!(delta.boundary, Boundary::Gap | Boundary::Partial),
                "{case}"
            );
            assert!(!delta.input_valid() && delta.anchors.is_empty() && delta.fields.is_empty());
            let rejected = Layout::retain(frame, delta, labels, false, tiles);
            assert!(!rejected.bound);
            let next = Layout::compare(Some(&rejected), observed(3), DARK, &make(), false, false).0;
            assert_eq!(next.boundary, Boundary::First);
        }
    }

    #[test]
    fn rejected_replayed_frame_cannot_poison_the_next_genuine_observation() {
        let make = || vec![word(4, 3, "Lives"), word(34, 3, "7")];
        let authentic = start(vec![word(4, 3, "Score"), word(34, 3, "7")], false);
        let replay = observed(1);
        let labels = make();
        let (delta, tiles) = Layout::compare(Some(&authentic), replay, DARK, &labels, false, false);
        assert_eq!(delta.boundary, Boundary::Gap);
        let poisoned = Layout::retain(replay, delta, labels, false, tiles);
        let frame = observed(2);
        let labels = make();
        let (delta, tiles) = Layout::compare(Some(&poisoned), frame, DARK, &labels, false, false);
        assert_eq!(delta.boundary, Boundary::First);
        assert!(delta.fields.is_empty() && delta.anchors.iter().all(|a| a.seen == 1));
        let next = Layout::retain(frame, delta, labels, false, tiles);
        assert_eq!(
            Layout::compare(Some(&next), observed(3), DARK, &make(), false, false)
                .0
                .fields
                .len(),
            1
        );
    }

    #[test]
    fn replayed_or_backward_frames_never_confirm_an_anchor() {
        let make = || vec![word(5, 3, "Done"), word(37, 3, "71%")];
        let before = start(make(), false);
        let mut duplicate = observed(1);
        let mut backwards = observed(2);
        backwards.frame.sequence = 0;
        let mut reversed_time = observed(2);
        reversed_time.frame.captured = before.frame.frame.captured - 1;
        duplicate.frame.sequence = 2;
        for frame in [observed(1), duplicate, backwards, reversed_time] {
            let delta = Layout::compare(Some(&before), frame, DARK, &make(), false, false).0;
            assert_eq!(delta.boundary, Boundary::Gap);
            assert!(delta.fields.is_empty());
            assert!(delta.anchors.iter().all(|a| a.seen == 1));
        }
        // A stopped or coalesced reader may skip a sequence number as long
        // as the actual observation remains newer and within the age bound.
        let mut skipped = observed(2);
        skipped.frame.sequence = 3;
        let delta = Layout::compare(Some(&before), skipped, DARK, &make(), false, false).0;
        assert_eq!(delta.boundary, Boundary::Compared);
        assert_eq!(delta.fields.len(), 1);
    }

    #[test]
    fn tied_predecessor_cannot_turn_a_partial_caption_into_a_confirmed_field() {
        let make = || {
            vec![
                word(4, 4, "Time"),
                word(4, 16, "Tries"),
                word(34, 10, "left"),
                word(64, 10, "8"),
            ]
        };
        let before = start(make(), false);
        let current = make();
        let delta = Layout::compare(Some(&before), observed(2), DARK, &current, false, false).0;
        assert_eq!(delta.anchors[2].right_of, None);
        assert!(delta.anchors[2].ambiguous_left);
        assert!(delta.fields.is_empty());
        // Remove the competing prefix; the previous ambiguous root does not
        // corroborate the changed chain on its first unambiguous reading.
        let mut clean = make();
        clean.remove(1);
        let delta = Layout::compare(Some(&before), observed(2), DARK, &clean, false, false).0;
        assert!(delta.fields.is_empty());
        let next = start(clean, false);
        let current = vec![word(4, 4, "Time"), word(34, 10, "left"), word(64, 10, "8")];
        let delta = Layout::compare(Some(&next), observed(2), DARK, &current, false, false).0;
        assert_eq!(delta.fields.len(), 1);
    }

    #[test]
    fn cached_relation_mask_equals_the_previous_anchor_lookup() {
        let make = || {
            vec![
                word(4, 3, "Score"),
                word(34, 3, "7"),
                word(4, 35, "Done"),
                word(34, 35, "71%"),
            ]
        };
        let before = start(make(), false);
        for case in 0..8 {
            let mut labels = make();
            if case & 1 != 0 {
                labels[1].text = "8".into();
            }
            if case & 2 != 0 {
                labels[0].text = "Lives".into();
            }
            if case & 4 != 0 {
                labels.reverse();
            }
            let delta = Layout::compare(Some(&before), observed(2), DARK, &labels, false, false).0;
            let mut indices = [None; 64];
            reciprocal_matches(&before.labels, &labels, |i, j| indices[i] = Some(j as u8));
            let mask =
                repeated_relations(&delta.anchors, &before.anchors, &indices[..labels.len()]);
            let plain = field_groups(&labels, &delta.anchors, &before.anchors, None);
            let cached = field_groups(&labels, &delta.anchors, &before.anchors, Some(mask));
            let items = |fields: Vec<FieldGroup>| {
                fields
                    .into_iter()
                    .map(|g| (g.words, g.value, g.unit))
                    .collect::<Vec<_>>()
            };
            assert_eq!(items(plain), items(cached));
        }
    }

    #[test]
    fn changing_ocr_numbers_create_only_pairwise_reobservation_hints() {
        let make = |n: &str| vec![word(4, 3, "Progress"), word(34, 3, n)];
        let mut previous = start(make("69%"), false);
        for (seq, text, reverse) in [(2, "70%", true), (3, "71%", false)] {
            let frame = observed(seq);
            let mut labels = make(text);
            if reverse {
                labels.reverse();
            }
            let (delta, tiles) =
                Layout::compare(Some(&previous), frame, DARK, &labels, false, false);
            assert_eq!(delta.previous, Some(seq - 1));
            assert!(delta.fields.is_empty());
            assert_eq!(delta.pending_field_reobservations.len(), 1);
            let hint = &delta.pending_field_reobservations[0];
            assert_eq!(hint.words, [if reverse { 2 } else { 1 }]);
            assert_eq!(hint.value, if reverse { 1 } else { 2 });
            assert_eq!(hint.previous_value_ordinal, if reverse { 2 } else { 1 });
            assert_eq!(hint.reason, "numeric_reading_changed");
            assert_eq!(hint.unit, FieldUnit::Percent);
            assert!(!delta.repeated(usize::from(hint.value - 1)));
            previous = Layout::retain(frame, delta, labels, false, tiles);
        }
        let labels = make("71%");
        let delta = Layout::compare(Some(&previous), observed(4), DARK, &labels, false, false).0;
        assert_eq!(delta.fields.len(), 1);
        assert!(delta.pending_field_reobservations.is_empty());
    }

    #[test]
    fn pending_field_does_not_survive_missing_value_or_capture_boundary() {
        let make = |n: &str| vec![word(4, 3, "Progress"), word(34, 3, n)];
        let before = start(make("69%"), false);
        let frame = observed(2);
        let labels = make("70%");
        let (delta, tiles) = Layout::compare(Some(&before), frame, DARK, &labels, false, false);
        assert_eq!(delta.pending_field_reobservations.len(), 1);
        let prior = Layout::retain(frame, delta, labels, false, tiles);
        let frame = observed(3);
        let labels = vec![word(4, 3, "Progress")];
        let (delta, tiles) = Layout::compare(Some(&prior), frame, DARK, &labels, false, false);
        assert!(delta.pending_field_reobservations.is_empty());
        let missing = Layout::retain(frame, delta, labels, false, tiles);
        let frame = observed(4);
        let labels = make("70%");
        let (delta, tiles) = Layout::compare(Some(&missing), frame, DARK, &labels, false, false);
        assert!(delta.pending_field_reobservations.is_empty() && delta.fields.is_empty());
        let returned = Layout::retain(frame, delta, labels, false, tiles);
        let repeated = Layout::compare(
            Some(&returned),
            observed(5),
            DARK,
            &make("70%"),
            false,
            false,
        )
        .0;
        assert_eq!(repeated.fields.len(), 1);
        assert!(repeated.pending_field_reobservations.is_empty());
        for (frame, pixels, light, partial) in [
            (observed(3), DARK, false, false), // time gap
            (observed(2), WHITE, false, false),
            (observed(2), DARK, true, false),
            (observed(2), DARK, false, true),
            (observed(1), DARK, false, false),
        ] {
            let delta =
                Layout::compare(Some(&before), frame, pixels, &make("70%"), light, partial).0;
            assert!(delta.pending_field_reobservations.is_empty());
        }
    }

    #[test]
    fn pending_field_rejects_competing_labels_numbers_units_and_moved_values() {
        let simple = |n: &str| vec![word(4, 3, "Done"), word(34, 3, n)];
        let check = |old: Vec<Label>, current: Vec<Label>| {
            let before = start(old, false);
            let delta = Layout::compare(Some(&before), observed(2), DARK, &current, false, false).0;
            assert!(delta.pending_field_reobservations.is_empty());
        };
        check(simple("69%"), simple("70"));
        check(simple("69%"), vec![word(4, 3, "Lives"), word(34, 3, "70%")]);
        check(simple("69%"), vec![word(4, 3, "Done"), word(48, 3, "70%")]);
        // Duplicate names on either side, even if the competitor's number
        // changes or disappears.
        let mut duplicate = simple("69%");
        duplicate.extend([word(4, 35, "DONE"), word(34, 35, "23%")]);
        check(duplicate, simple("70%"));
        let mut duplicate = simple("70%");
        duplicate.extend([word(4, 35, "DONE"), word(34, 35, "23%")]);
        check(simple("69%"), duplicate);
        let mut missing_number = simple("70%");
        missing_number.push(word(4, 35, "DONE"));
        check(simple("69%"), missing_number);
        let mut prior_missing = simple("69%");
        prior_missing.push(word(4, 35, "DONE"));
        check(prior_missing, simple("70%"));
        let old = vec![word(4, 3, "Time"), word(34, 3, "left"), word(64, 3, "7")];
        let new = vec![
            word(4, 3, "Time"),
            word(34, 3, "left"),
            word(64, 3, "8"),
            word(4, 35, "Time left"),
        ];
        check(old, new);
        // If a former value is itself still tracked elsewhere, the donor
        // is not available as a changed-value witness for this caption.
        let old = vec![word(4, 3, "Done"), word(34, 3, "69%")];
        let current = vec![word(4, 3, "Done"), word(34, 3, "70%"), word(35, 3, "69%")];
        check(old, current);
        // Competing numeric box without a valid caption, and different unit.
        // Overlap is high; it must still veto both directions.
        let make = |n: &str| vec![word(5, 3, "Progress"), word(30, 3, n)];
        let mut competing = make("69%");
        competing.push(word(29, 3, "69"));
        check(competing, make("70%"));
        let mut competing = make("70%");
        competing.push(word(29, 3, "70"));
        check(make("69%"), competing);
        // A tied predecessor cannot become a stable leaf caption.
        let old = vec![
            word(4, 4, "Time"),
            word(4, 16, "Tries"),
            word(34, 10, "left"),
            word(64, 10, "7"),
        ];
        let current = vec![
            word(4, 4, "Time"),
            word(4, 16, "Tries"),
            word(34, 10, "left"),
            word(64, 10, "8"),
        ];
        check(old, current);
        // Exact OCR spelling is diagnostic, not arithmetic: x8/X8 may
        // merit rereading even when both parse to the same quantity.
        let prior = start(simple("x8"), false);
        let delta = Layout::compare(Some(&prior), observed(2), DARK, &simple("X8"), false, false).0;
        assert_eq!(delta.pending_field_reobservations.len(), 1);
        assert!(delta.fields.is_empty());
    }

    #[test]
    fn pending_fields_do_not_replace_confirmed_fields_or_truncate_over_limit() {
        let make = |count, changed| {
            (0..count)
                .flat_map(|i| {
                    let y = 12 * i as u32;
                    [
                        word(
                            4,
                            y,
                            ["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta"][i],
                        ),
                        word(34, y, if changed { "72%" } else { "71%" }),
                    ]
                })
                .collect::<Vec<_>>()
        };
        let before = start(make(7, false), false);
        let delta = Layout::compare(
            Some(&before),
            observed(2),
            DARK,
            &make(7, true),
            false,
            false,
        )
        .0;
        assert!(delta.pending_field_reobservations.is_empty());
        let before = start(make(6, false), false);
        let mut labels = make(6, true);
        labels[1].text = "71%".into();
        let delta = Layout::compare(Some(&before), observed(2), DARK, &labels, false, false).0;
        assert_eq!(delta.fields.len(), 1);
        assert_eq!(delta.pending_field_reobservations.len(), 5);
        assert!(delta
            .pending_field_reobservations
            .iter()
            .all(|p| p.value != delta.fields[0].value));
        // An unrelated changed field cannot escape a globally refused
        // confirmed list through the diagnostic channel.
        let make = |score| {
            vec![
                word(4, 3, "Done"),
                word(34, 3, "71%"),
                word(4, 29, "DONE"),
                word(34, 29, "23%"),
                word(4, 55, "Score"),
                word(34, 55, score),
            ]
        };
        let before = start(make("7"), false);
        let delta = Layout::compare(Some(&before), observed(2), DARK, &make("8"), false, false).0;
        assert!(delta.fields.is_empty() && delta.pending_field_reobservations.is_empty());
    }

    #[test]
    fn unchanged_value_box_does_not_confirm_a_new_caption_relationship() {
        let before = start(vec![word(4, 3, "Score"), word(34, 3, "7")], false);
        let current = vec![word(4, 3, "Lives"), word(34, 3, "7")];
        let delta = Layout::compare(Some(&before), observed(2), DARK, &current, false, false).0;
        assert_eq!(delta.anchors[1].seen, 2);
        assert!(delta.fields.is_empty());
        // Once the new caption and relation are both independently
        // repeated, the field is valid again.
        let frame = observed(2);
        let (delta, tiles) = Layout::compare(Some(&before), frame, DARK, &current, false, false);
        let retained = Layout::retain(frame, delta, current, false, tiles);
        let current = vec![word(4, 3, "Lives"), word(34, 3, "7")];
        let delta = Layout::compare(Some(&retained), observed(3), DARK, &current, false, false).0;
        assert_eq!(delta.fields.len(), 1);
    }

    #[test]
    fn case_variants_of_one_button_cannot_establish_row_motion() {
        let make = |shift: u32| vec![word(8, 24 + shift, "Start"), word(8, 52 + shift, "START")];
        assert!(row_motion::estimate(&make(0), &make(14), 96).is_none());
        let distinct = |shift: u32| vec![word(8, 24 + shift, "Lake"), word(8, 52 + shift, "Peak")];
        assert_eq!(
            row_motion::estimate(&distinct(0), &distinct(14), 96)
                .unwrap()
                .dy,
            14
        );
    }

    #[test]
    fn list_motion_requires_two_unique_rows_in_the_same_fresh_view() {
        let rows = |shift: u32, other: u32| {
            vec![
                word(10, 4, "Title"),
                word(8, 24 + shift, "Lake"),
                word(8, 52 + other, "Peak"),
                word(80, 52 + other, "Start"),
                word(80, 24 + shift, "Start"),
            ]
        };
        let old = start(rows(0, 0), false);
        let compare = |seq, labels: &[Label], partial| {
            Layout::compare(Some(&old), observed(seq), DARK, labels, false, partial).0
        };
        let moved = rows(14, 15);
        let delta = compare(2, &moved, false);
        let hint = delta.row_motion.unwrap();
        assert_eq!((hint.dy, hint.upper, hint.lower), (14, 2, 3));
        assert_eq!(delta.anchors[0].seen, 2);
        assert_eq!(delta.anchors[1].seen, 1);
        assert_eq!(
            row_motion::estimate(&moved, &old.labels, 96).unwrap().dy,
            -14
        );
        for invalid in [rows(0, 0), rows(1, 1), rows(12, 0), rows(7, 19)] {
            assert!(compare(2, &invalid, false).row_motion.is_none());
        }
        let mut scaled = rows(15, 15);
        scaled[2].right += 8;
        assert!(compare(2, &scaled, false).row_motion.is_none());
        assert!(compare(3, &moved, false).row_motion.is_none());
        assert!(compare(2, &moved, true).row_motion.is_none());
        let mut prompt = moved;
        prompt.push(word(30, 62, "Reconnect"));
        assert!(compare(2, &prompt, false).row_motion.is_none());
    }

    #[test]
    fn fields_require_repeated_edges_and_sorted_non_overlapping_labels() {
        // OCR order differs from display order. References remain local to the current reading.
        let make = || {
            vec![
                word(37, 45, "71%"),
                word(5, 45, "Done"),
                word(66, 3, "x8"),
                word(34, 3, "left"),
                word(4, 3, "Tries"),
            ]
        };
        let before = start(make(), false);
        let mut now = make();
        now.swap(0, 4);
        let check = |items: &[Label]| {
            Layout::compare(Some(&before), observed(2), DARK, items, false, false)
                .0
                .fields
        };
        let groups = check(&now);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].words, [1, 4]);
        assert_eq!(groups[0].value, 3);
        assert_eq!(groups[0].unit, FieldUnit::Quantity);
        assert_eq!(groups[1].words, [2]);
        assert_eq!(groups[1].value, 5);
        assert_eq!(groups[1].unit, FieldUnit::Percent);

        now[4].text = "70%".into();
        assert_eq!(check(&now).len(), 1);
        now[0] = word(4, 20, "Other");
        // "left" now has no preceding word. It cannot inherit "Tries left".
        assert!(check(&now).is_empty());
        assert!(
            Layout::compare(Some(&before), observed(2), DARK, &make(), false, true)
                .0
                .fields
                .is_empty()
        );
        assert!(
            Layout::compare(Some(&before), observed(3), DARK, &make(), false, false)
                .0
                .fields
                .is_empty()
        );
    }

    #[test]
    fn a_repeated_word_cannot_own_two_different_fields() {
        let make = || {
            vec![
                word(4, 8, "Time"),
                word(34, 3, "left"),
                word(64, 3, "82"),
                word(36, 13, "8"),
            ]
        };
        let (delta, _) = Layout::compare(
            Some(&start(make(), false)),
            observed(2),
            DARK,
            &make(),
            false,
            false,
        );
        assert_eq!(delta.anchors[2].right_of, Some(2));
        assert_eq!(delta.anchors[1].right_of, Some(1));
        assert_eq!(delta.anchors[3].right_of, Some(1));
        assert!(delta.fields.is_empty());
        assert!(delta.anchors.iter().all(|a| a.seen == 2));

        let mut changed = make();
        changed[3].text = "7".into();
        let delta = Layout::compare(
            Some(&start(make(), false)),
            observed(2),
            DARK,
            &changed,
            false,
            false,
        )
        .0;
        assert_eq!(delta.anchors[3].seen, 1);
        assert!(delta.fields.is_empty());
    }

    #[test]
    fn a_changed_duplicate_value_does_not_make_the_label_unique() {
        let make = || {
            vec![
                word(5, 3, "Done"),
                word(37, 3, "71%"),
                word(5, 45, "Done"),
                word(37, 45, "23%"),
            ]
        };
        let before = start(make(), false);
        let mut next = make();
        next[3].text = "24%".into();
        let compare = |items: &[Label]| {
            Layout::compare(Some(&before), observed(2), DARK, items, false, false).0
        };
        assert!(compare(&next).fields.is_empty());
        next.swap(0, 3);
        assert!(compare(&next).fields.is_empty());
    }

    #[test]
    fn inline_candidate_names_keep_the_previous_grammar_and_byte_limit() {
        let cases = [
            ("a".repeat(40), true),
            ("a".repeat(41), false),
            ("A B C".into(), true),
            ("A B C D".into(), false),
            ("A  B".into(), false),
            ("Å".into(), false),
        ];
        for (name, expected) in cases {
            let make = || vec![word(5, 3, &name), word(37, 3, "71%")];
            let before = start(make(), false);
            let delta = Layout::compare(Some(&before), observed(2), DARK, &make(), false, false).0;
            assert_eq!(delta.fields.len(), usize::from(expected), "{name:?}");
        }
    }

    #[test]
    fn ambiguous_and_excess_field_lists_are_withheld_without_truncation() {
        let check = |names: &[&str]| {
            let make = || {
                names
                    .iter()
                    .enumerate()
                    .flat_map(|(i, name)| {
                        let y = 12 * i as u32;
                        [word(5, y, name), word(36, y, "11")]
                    })
                    .collect::<Vec<_>>()
            };
            Layout::compare(
                Some(&start(make(), false)),
                observed(2),
                DARK,
                &make(),
                false,
                false,
            )
            .0
            .fields
        };
        assert_eq!(
            check(&["Open", "Free", "Used", "Coins", "Left", "Stage"]).len(),
            6
        );
        assert!(check(&["Open", "Free", "Used", "Coins", "Left", "Stage", "Goal"]).is_empty());
        assert!(check(&["Age", "AGE"]).is_empty());
        assert!(check(&["a2", "http:", "C:/file"]).is_empty());
    }

    #[test]
    fn readback_links_only_unique_nearby_words_and_keeps_counters_tentative() {
        let prev = start(
            vec![word(4, 4, "Open"), word(34, 5, "25"), word(8, 50, "Other")],
            false,
        );
        let words = vec![
            word(35, 5, "26"),
            word(5, 5, "Open"),
            word(100, 81, "Other"),
        ];
        let (delta, _) = Layout::compare(Some(&prev), observed(2), DARK, &words, false, false);
        assert_eq!(delta.boundary, Boundary::Compared);
        assert_eq!(delta.previous, Some(1));
        assert_eq!(delta.unmatched, Some(2));
        assert_eq!(delta.anchors[0].right_of, Some(2));
        assert!(delta.anchors[0].number_like);
        assert_eq!(delta.anchors[0].seen, 1);
        assert_eq!(delta.anchors[1].seen, 2);
        assert_eq!(delta.anchors[1].first, 1);
        assert_eq!(delta.anchors[1].ordinal, 1);
        assert_eq!(delta.anchors[1].cell, 0);
        assert_eq!(delta.anchors[2].cell, 8);
        assert_eq!(delta.anchors[2].seen, 1);
        assert!(number_like("0%"));
        assert!(!number_like("25GB"));
        assert!(!number_like("%"));
    }

    #[test]
    fn ambiguous_correspondence_does_not_duplicate_a_track_or_carry_hidden_text() {
        let one = start(vec![word(8, 8, "A")], false);
        let labels = vec![word(7, 8, "A"), word(9, 8, "A")];
        let (delta, _) = Layout::compare(Some(&one), observed(2), DARK, &labels, false, false);
        assert!(delta.anchors.iter().all(|a| a.seen == 1));
        let many = start(labels, false);
        let (delta, _) = Layout::compare(Some(&many), observed(2), DARK, &one.labels, false, false);
        assert_eq!(delta.anchors[0].seen, 1);
        let (blank, _) = Layout::compare(Some(&one), observed(2), DARK, &[], false, false);
        assert_eq!(blank.unmatched, Some(1));
        assert!(blank.anchors.is_empty());
    }

    #[test]
    fn transition_partial_readback_resize_and_capture_gaps_reset_correspondence() {
        let first = start(vec![word(8, 8, "A")], false);
        let second = observed(2);
        let mut reset = second;
        reset.frame.generation += 1;
        for (frame, img, mode, partial, expected) in [
            (second, WHITE, false, false, Boundary::Changed),
            (observed(3), DARK, false, false, Boundary::Gap),
            (reset, DARK, false, false, Boundary::Geometry),
            (second, DARK, true, false, Boundary::Geometry),
            (second, DARK, false, true, Boundary::Partial),
        ] {
            let (delta, _) =
                Layout::compare(Some(&first), frame, img, &first.labels, mode, partial);
            assert_eq!(delta.boundary, expected);
            assert_eq!(delta.anchors[0].first, frame.frame.sequence);
            assert!(delta.previous.is_none() && delta.unmatched.is_none());
        }
        let incomplete = start(vec![word(8, 8, "A")], true);
        let (delta, tiles) =
            Layout::compare(Some(&incomplete), second, DARK, &first.labels, false, false);
        assert_eq!(delta.boundary, Boundary::Partial);
        let complete = Layout::retain(second, delta, first.labels, false, tiles);
        let (delta, _) = Layout::compare(
            Some(&complete),
            observed(3),
            DARK,
            &complete.labels,
            false,
            false,
        );
        assert_eq!(delta.anchors[0].first, 2);
        assert_eq!(delta.anchors[0].seen, 2);
    }

    #[test]
    fn nearby_interruption_words_quarantine_both_sides_of_an_observation() {
        for (a, b, expected) in [
            ("please", "RECONNECT", Cue::Reconnect),
            ("Still", "there?", Cue::Inactivity),
            ("Anyone", "there?", Cue::Inactivity),
            ("to", "inactivity.", Cue::Inactivity),
            ("Try", "again", Cue::Retry),
            ("Connection", "lost.", Cue::Connection),
        ] {
            let clear = start(vec![word(4, 72, "Status")], false);
            let prompt = vec![word(4, 72, "Status"), word(4, 8, a), word(35, 8, b)];
            let f = observed(2);
            let (delta, tiles) = Layout::compare(Some(&clear), f, DARK, &prompt, false, false);
            assert_eq!(delta.cue, Some(expected));
            assert_eq!(delta.cue_word, Some(3));
            assert_eq!(delta.boundary, Boundary::Prompt);
            assert_eq!(delta.anchors[0].seen, 1);
            let old = Layout::retain(f, delta, prompt, false, tiles);
            let (again, _) =
                Layout::compare(Some(&old), observed(3), DARK, &clear.labels, false, false);
            assert_eq!(again.anchors[0].seen, 1);
            assert_eq!(again.boundary, Boundary::Prompt);
            assert!(again.cue.is_none());
        }
        assert!(start(vec![word(4, 8, "Try"), word(35, 78, "again")], false)
            .cue
            .is_none());
        assert!(
            start(vec![word(4, 8, "Still"), word(100, 8, "there?")], false)
                .cue
                .is_none()
        );
        assert!(start(vec![word(4, 8, "reconnecting")], false).cue.is_none());
        assert!(start(vec![word(4, 8, "there?")], false).cue.is_none());
        assert!(
            start(vec![word(4, 8, "Anyone"), word(35, 68, "there?")], false)
                .cue
                .is_none()
        );
    }
}
