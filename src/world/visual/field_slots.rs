//! Compare only corroborated visible labels in the same measured strip.
//! A smaller number describes an observation, never a deployment or its cause.
use super::{
    field_context::{Context, Scene},
    strategy::{ruler::Ruler, sensor::Source},
    Delta, Label, Packet,
};
use serde::Serialize;
use std::collections::VecDeque;

type Track = (u64, u8);
type Reading = ([Track; 2], u8);
const GAP: u64 = 1_300;
const DISPLAY: u64 = 5_000;

#[derive(Default)]
pub(super) struct Watch {
    samples: VecDeque<(Source, Ruler)>,
    row: Option<Row>,
    notice: Option<(u64, Change)>,
    turn: Option<Turn>,
}

struct Row {
    when: u64,
    reading: Option<Reading>,
    // Interval number, quantity, word identity. Intervals are internal to this strip.
    items: Vec<(u8, u16, Track)>,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Change {
    // One-based references into the current reading only.
    label: u8,
    anchor: u8,
    before: u16,
    span_ms: u16,
    age_ms: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    follow: Option<Follow>,
}

// The first confirmed later reading is immutable. A subsequent change of
// pace can adjust the unspent suggestion, never rewrite that first check.
#[derive(Clone, Copy, Debug, Serialize)]
struct Follow {
    seen: u64,
    next: u64,
    before: u8,
    at_change: u8,
    after: u8,
    elapsed_ms: u16,
    quiet_ms: u16,
    advice: &'static str,
    probe: u16,
}

struct Turn {
    seen: u64,
    before: u8,
    at_change: u8,
    first: Option<(u64, u64, u8)>,
    last: Reading,
    improved_at: u64,
    checked_at: u64,
}

impl Turn {
    fn start(seq: u64, (caption, before): Reading, sample: Reading) -> Option<Self> {
        (caption == sample.0 && before <= sample.1 && before < 100).then_some(Self {
            seen: seq,
            before,
            at_change: sample.1,
            first: None,
            last: sample,
            improved_at: 0,
            checked_at: 0,
        })
    }

    fn observe(&mut self, seq: u64, at: u64, sample: Reading, spent: u16, left: u16) -> Follow {
        let value = sample.1;
        let (next, elapsed_ms, after) = *self.first.get_or_insert((seq, at, value));
        if value > self.last.1 {
            self.improved_at = at;
        }
        self.last = sample;
        self.checked_at = at;
        let quiet_ms = at - self.improved_at;
        // A flat frame is weak evidence. Allow two seconds for movement,
        // then cap any hypothetical follow-up at half the visible balance
        // and no more than the last change. Never offer the final unit.
        let (advice, probe) = if value == 100 {
            ("done", 0)
        } else if left < 2 {
            ("hold", 0)
        } else if quiet_ms >= 2_000 {
            ("review", (left / 2).min(spent))
        } else if value > self.at_change {
            ("hold", 0)
        } else {
            ("wait", 0)
        };
        Follow {
            seen: self.seen,
            next,
            before: self.before,
            at_change: self.at_change,
            after,
            elapsed_ms: elapsed_ms as u16,
            quiet_ms: quiet_ms as u16,
            advice,
            probe,
        }
    }
}

impl Watch {
    pub(super) fn clear_progress(&mut self) {
        self.turn = None;
        if let Some(row) = &mut self.row {
            row.reading = None;
        }
    }

    pub(super) fn observe(
        &mut self,
        context: &mut Context,
        source: Source,
        pixels: &[u8],
        packet: Packet,
        labels: &[Label],
        delta: &Delta,
    ) {
        if context.phase != Scene::Battle
            || context.words.len() != 2
            || !context
                .words
                .iter()
                .all(|i| delta.repeated(usize::from(*i - 1)))
        {
            *self = Self::default();
            return;
        }
        let Some(bar) = source.read_bar(pixels) else {
            *self = Self::default();
            return;
        };
        if self.samples.iter().any(|(s, b)| {
            (s.epoch, s.w, s.h) != (source.epoch, source.w, source.h) || !bar.compatible(b)
        }) || self.samples.back().is_some_and(|(s, _)| {
            source.seq <= s.seq
                || source.stamp <= s.stamp
                || (source.stamp - s.stamp) > GAP * 10_000
        }) {
            *self = Self::default();
        }
        if self.samples.len() == 2 && source.stamp - self.samples[0].0.stamp >= 1_250_000 {
            let slot_words = context.quantities(&bar, labels, delta, packet);
            let now = source.stamp / 10_000;
            if context.battle_ms.is_some() {
                let meter = context.meter.as_ref().map(|m| m.sample);
                context.change = self.change(source.seq, now, &slot_words, labels, delta, meter);
            } else {
                // A late attachment may show a count, never an inferred transition.
                self.row = None;
                self.notice = None;
                self.turn = None;
            }
        }
        if self.samples.len() == 2 {
            self.samples.pop_front();
        }
        self.samples.push_back((source, bar));
    }

    fn change(
        &mut self,
        seq: u64,
        now: u64,
        current: &[(u8, usize)],
        labels: &[Label],
        delta: &Delta,
        reading: Option<Reading>,
    ) -> Option<Change> {
        // Never join across an absent slot or infer zero from an empty position.
        if !(2..=32).contains(&current.len())
            || self.row.as_ref().is_some_and(|r| {
                now <= r.when
                    || now - r.when > GAP
                    || r.items.iter().map(|x| x.0).ne(current.iter().map(|x| x.0))
            })
        {
            self.row = None;
            self.notice = None;
            self.turn = None;
        }
        if !(2..=32).contains(&current.len()) {
            return None;
        }
        // Permit the first, unconfirmed frame of a changed quantity. There
        // must still be a visible candidate and a continuous second anchor.
        let mut items = Vec::with_capacity(current.len());
        for &(slot, index) in current {
            let count = labels[index]
                .text
                .strip_prefix(['x', 'X', '×'])?
                .parse::<u16>()
                .ok()?;
            items.push((slot, count, delta.track(index)?));
        }
        let old = self.row.replace(Row {
            when: now,
            items,
            reading,
        })?;
        let row = self.row.as_ref()?;
        let mut changes = old
            .items
            .iter()
            .zip(&row.items)
            .enumerate()
            .filter(|(_, (a, b))| a != b);
        if let Some((i, (a, b))) = changes.next() {
            self.notice = None;
            self.turn = None;
            if a.1 <= b.1 || changes.next().is_some() {
                return None;
            }
            let support = if i == 0 { 1 } else { 0 };
            self.turn = old
                .reading
                .zip(reading)
                .and_then(|(prior, value)| Turn::start(seq, prior, value));
            self.notice = Some((
                now,
                Change {
                    label: i as u8,
                    anchor: support,
                    before: a.1,
                    span_ms: (now - old.when) as u16,
                    age_ms: 0,
                    follow: None,
                },
            ));
        }
        let (at, mut note) = self.notice?;
        if now - at >= DISPLAY {
            self.notice = None;
            self.turn = None;
            return None;
        }
        let age = now - at;
        if let (Some(turn), Some(sample)) = (&mut self.turn, reading) {
            if turn.last.0 != sample.0 || sample.1 < turn.last.1 || age - turn.checked_at > GAP {
                self.turn = None;
            } else if seq > turn.seen && age > 0 {
                let left = row.items[usize::from(note.label)].1;
                note.follow = Some(turn.observe(seq, age, sample, note.before - left, left));
            }
        }
        // OCR can reorder words. Only resolve offsets against the new frame.
        note.label = (current[usize::from(note.label)].1 + 1) as u8;
        note.anchor = (current[usize::from(note.anchor)].1 + 1) as u8;
        note.age_ms = (now - at) as u16;
        Some(note)
    }
}

#[cfg(test)]
#[test]
fn the_next_reading_is_frozen_while_the_remaining_plan_can_change() {
    let caption = [(4, 1), (4, 2)];
    let mut turn = Turn::start(8, (caption, 20), (caption, 30)).unwrap();
    let first = turn.observe(9, 400, (caption, 30), 15, 12);
    assert_eq!((first.next, first.after, first.advice), (9, 30, "wait"));
    for (seq, ms, value, action, probe) in [
        (10, 1_500, 30, "wait", 0),
        (11, 2_000, 30, "review", 6),
        (12, 2_450, 32, "hold", 0),
        (13, 3_600, 32, "hold", 0),
        (14, 4_000, 100, "done", 0),
    ] {
        let follow = turn.observe(seq, ms, (caption, value), 15, 12);
        assert_eq!((follow.next, follow.elapsed_ms, follow.after), (9, 400, 30));
        assert_eq!((follow.advice, follow.probe), (action, probe));
    }
    assert!(Turn::start(8, (caption, 25), (caption, 24)).is_none());
    assert!(Turn::start(8, (caption, 25), ([(4, 1), (5, 2)], 30)).is_none());
}
