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
const GAP: u64 = 1_300;
const DISPLAY: u64 = 5_000;

#[derive(Default)]
pub(super) struct Watch {
    samples: VecDeque<(Source, Ruler)>,
    row: Option<Row>,
    notice: Option<(u64, Change)>,
}

struct Row {
    when: u64,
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
}

impl Watch {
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
                context.change = self.change(now, &slot_words, labels, delta);
            } else {
                // A late attachment may show a count, never an inferred transition.
                self.row = None;
                self.notice = None;
            }
        }
        if self.samples.len() == 2 {
            self.samples.pop_front();
        }
        self.samples.push_back((source, bar));
    }

    fn change(
        &mut self,
        now: u64,
        current: &[(u8, usize)],
        labels: &[Label],
        delta: &Delta,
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
        let old = self.row.replace(Row { when: now, items })?;
        let row = self.row.as_ref()?;
        let mut changes = old
            .items
            .iter()
            .zip(&row.items)
            .enumerate()
            .filter(|(_, (a, b))| a != b);
        if let Some((i, (a, b))) = changes.next() {
            self.notice = None;
            if a.1 <= b.1 || changes.next().is_some() {
                return None;
            }
            let support = if i == 0 { 1 } else { 0 };
            self.notice = Some((
                now,
                Change {
                    label: i as u8,
                    anchor: support,
                    before: a.1,
                    span_ms: (now - old.when) as u16,
                    age_ms: 0,
                },
            ));
        }
        let (at, mut note) = self.notice?;
        if now - at >= DISPLAY {
            self.notice = None;
            return None;
        }
        // OCR can reorder words. Only resolve offsets against the new frame.
        note.label = (current[usize::from(note.label)].1 + 1) as u8;
        note.anchor = (current[usize::from(note.anchor)].1 + 1) as u8;
        note.age_ms = (now - at) as u16;
        Some(note)
    }
}
