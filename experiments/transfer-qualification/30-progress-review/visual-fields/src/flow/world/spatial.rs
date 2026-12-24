//! Bounded spatial readback for the existing World State frame gate.
//! A correspondence relates two observed text boxes. It cannot identify
//! a control, confer authority, or prove that a quantity or scene is real.
use super::{labels::Label, FrameObservation, Geometry, MAX_AGE_100NS};
use serde::Serialize;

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

fn field_groups(labels: &[Label], current: &[Anchor], previous: &[Anchor]) -> Vec<FieldGroup> {
    let edge_repeated = |a: Anchor| {
        let identity = |item: &Anchor| (item.first, item.ordinal);
        let Some(old) = previous.iter().find(|old| identity(old) == identity(&a)) else {
            return false;
        };
        old.right_of.map(|n| identity(&previous[n as usize - 1]))
            == a.right_of.map(|n| identity(&current[n as usize - 1]))
    };
    let mut groups: Vec<FieldGroup> = Vec::new();
    let mut names = Vec::<String>::new();
    for (i, anchor) in current.iter().enumerate() {
        if !anchor.number_like || anchor.seen < 2 || !edge_repeated(*anchor) {
            continue;
        }
        let mut words = Vec::new();
        let mut next = anchor.right_of;
        while let Some(ordinal) = next {
            let item = current[ordinal as usize - 1];
            if item.number_like {
                break;
            }
            if words.len() >= 3 || item.seen < 2 || !edge_repeated(item) {
                words.clear();
                break;
            }
            words.push(ordinal);
            next = item.right_of;
        }
        if words.is_empty() {
            continue;
        }
        words.reverse();
        let name = words
            .iter()
            .map(|n| labels[*n as usize - 1].text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if !valid_field_label(&name) {
            continue;
        }
        // A tall word may be the nearest left neighbor on two lines. Even
        // different phrases then share an anchor. Withhold the proposals,
        // keeping ordinary text available to the observer.
        if names.len() == MAX_FIELDS
            || names.iter().any(|old| old.eq_ignore_ascii_case(&name))
            || groups
                .iter()
                .any(|g| g.words.iter().any(|w| words.contains(w)))
        {
            return Vec::new();
        }
        names.push(name);
        let text = &labels[i].text;
        let unit = if text.ends_with('%') {
            FieldUnit::Percent
        } else if text.starts_with(['x', 'X', '×']) {
            FieldUnit::Quantity
        } else {
            FieldUnit::Number
        };
        groups.push(FieldGroup {
            words,
            value: (i + 1) as u8,
            unit,
        });
    }
    groups.sort_by_key(|g| {
        let value = &labels[g.value as usize - 1];
        (value.top, value.left)
    });
    groups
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
    anchors: Vec<Anchor>,
    fields: Vec<FieldGroup>,
}

impl Delta {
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
        Self {
            frame,
            light,
            tiles,
            labels,
            anchors: delta.anchors,
            partial: delta.partial_input,
            cue: delta.cue,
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
        let tiles = Self::sample(packet.size, pixels);
        let mut anchors = Vec::with_capacity(labels.len());
        let mut cue = None;
        let mut cue_word = None;
        for (i, label) in labels.iter().enumerate() {
            let left = neighbor(labels, label);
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
            });
        }
        let mut result = Delta {
            previous: None,
            cue,
            cue_word,
            partial_input: partial,
            boundary: Boundary::First,
            changed_tiles: None,
            row_motion: None,
            unmatched: None,
            anchors,
            fields: Vec::new(),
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
            for (i, label) in labels.iter().enumerate() {
                if let Some(j) = unique_match(&old.labels, label) {
                    if unique_match(labels, &old.labels[j]) == Some(i) {
                        let prior = &old.anchors[j];
                        result.anchors[i].first = prior.first;
                        result.anchors[i].ordinal = prior.ordinal;
                        result.anchors[i].seen = prior.seen.saturating_add(1);
                        reused += 1;
                    }
                }
            }
            result.unmatched = Some((old.labels.len() - reused) as u8);
            result.fields = field_groups(labels, &result.anchors, &old.anchors);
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

fn neighbor(all: &[Label], next: &Label) -> Option<usize> {
    let mut best = None;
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
            gap = distance;
        } else if distance == gap {
            best = None;
        }
    }
    best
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
#[cfg(test)]
mod review_only_counterexample {
  use super::*;
  use super::super::{Packet, Signal};
  #[test]
  fn a_changed_visible_count_is_withheld_then_reappears_not_retroactively() {
    fn emitted(values:&[u32])->Vec<bool> {
      let mut prior=None; let mut out=vec![];
      for (i,num) in values.iter().enumerate() {
        let q=(i+1) as u64; let t=(q*4_000_000) as i64;
        let f=FrameObservation{frame:Packet{status:Signal::Live,size:Geometry{width:128,height:96},generation:3,sequence:q,captured:t,received:t+5,marker:None},observed:t+6,accepted_at:std::time::Instant::now()};
        let labels=vec![Label{left:10,top:15,right:35,bottom:29,text:"Progress".into()},Label{left:42,top:15,right:53,bottom:29,text:num.to_string()}];
        let (delta,tiles)=Layout::compare(prior.as_ref(),f,&[0;128*96*4],&labels,false,false);
        out.push(!delta.fields.is_empty());
        prior=Some(Layout::retain(f,delta,labels,false,tiles));
      }
      out
    }
    assert_eq!(emitted(&[4,4,5,5]),[false,true,false,true]);
    assert_eq!(emitted(&[4,5,6,7]),[false,false,false,false]);
    assert_eq!(emitted(&[4,4,4,4]),[false,true,true,true]);
  }
}
