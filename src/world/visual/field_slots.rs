//! Compare only corroborated visible labels in the same measured strip.
//! A smaller number describes an observation, never a deployment or its cause.
use super::{
    field_context::{Context, Scene},
    field_progress::{HORIZON, LATEST},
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
    opening: Option<Opening>,
    row: Option<Row>,
    notice: Option<(u64, Change)>,
    turn: Option<Turn>,
}

type Item = (u8, u16, Track);

fn amount(value: &Label) -> Option<u16> {
    let n = value
        .text
        .strip_prefix(['x', 'X', '×'])?
        .parse::<u16>()
        .ok()?;
    (1..=999).contains(&n).then_some(n)
}

fn tracked(current: &[(u8, usize)], labels: &[Label], delta: &Delta) -> Option<Vec<Item>> {
    current
        .iter()
        .map(|&(slot, i)| Some((slot, amount(labels.get(i)?)?, delta.track(i)?)))
        .collect()
}

// The opening is valid for exactly one transition, never a later attachment.
// Only the counter used by the last displayed plan can decrease. All other
// visible counters have to retain their positions, values and word identities.
struct Opening {
    plan: Origin,
    selected: usize,
    row: Row,
    first: Option<u16>,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Origin {
    frame: u64,
    held: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    prior: Option<u64>,
}

impl Opening {
    fn decrease(&self, current: &[(u8, usize)], labels: &[Label], delta: &Delta) -> Option<u16> {
        if current.len() != self.row.items.len() {
            return None;
        }
        let mut left = None;
        for (i, (&(slot, word), &(old_slot, count, key))) in
            current.iter().zip(&self.row.items).enumerate()
        {
            let value = amount(labels.get(word)?)?;
            if old_slot != slot {
                return None;
            }
            if i == self.selected && value < count {
                left = Some(value);
            } else if count != value || delta.track(word) != Some(key) {
                return None;
            }
        }
        left
    }
}

struct Row {
    when: u64,
    // Preserve the floor only for the same measured interval. The row
    // outlives the displayed advice, never a broken strip or new source.
    carry: Option<(usize, Origin)>,
    reading: Option<Reading>,
    prior_gain: Option<u8>,
    // Interval number, quantity, word identity. Intervals are internal to this strip.
    items: Vec<Item>,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Change {
    // One-based references into the current reading only.
    label: u8,
    anchor: u8,
    before: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    opening: Option<Origin>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<u8>,
    at_change: u8,
    after: u8,
    elapsed_ms: u16,
    quiet_ms: u16,
    advice: &'static str,
    probe: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    goal: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interim_probe: Option<u16>,
}

// A checkpoint belongs to a single unchanged remainder. Freeze it at the
// drop and settle it only on a later measurement inside the forecast window.
// The steady target is a pacing objective. The rate observed BEFORE the
// count changed is a separate prediction, which may be absent.
#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Reserve {
    change: Change,
    checked: u64,
    elapsed_ms: u16,
    observed: u8,
    probe: u16,
}

struct Checkpoint {
    goal: u8,
    expected: Option<u8>,
    check: Option<(u64, u64, u8)>,
}

impl Checkpoint {
    fn new(base: u8, remaining: u32, previous_gain: Option<u8>) -> Option<Self> {
        if base >= 100 || u64::from(remaining) <= LATEST {
            return None;
        }
        let required = (u64::from(100 - base) * HORIZON).div_ceil(u64::from(remaining));
        Some(Self {
            goal: base + required as u8,
            expected: previous_gain.map(|n| base.saturating_add(n).min(100)),
            check: None,
        })
    }

    // Never suggest spending against progress that has already arrived.
    // Using this bound early does not settle the five-second observation.
    fn limit(&self, base: u8, value: u8, probe: u16) -> u16 {
        let needed = u32::from(self.goal - base);
        let deficit = u32::from(self.goal.saturating_sub(value));
        (u32::from(probe) * deficit).div_ceil(needed) as u16
    }

    fn observe(&mut self, seq: u64, value: u8, change: Change) -> Option<Reserve> {
        let age = u64::from(change.age_ms);
        let follow = change.follow?;
        if age < HORIZON || age >= HORIZON + DISPLAY || self.check.is_none() && age > LATEST {
            return None;
        }
        let (checked, elapsed, observed) = *self.check.get_or_insert((seq, age, value));
        // Compare with the flat-time policy on this SAME observation. Keep
        // every unit on pace, otherwise risk at most the still-missing share.
        // A later gain can cancel or shrink the suggestion, never a new debit.
        let probe = self.limit(follow.at_change, value, follow.probe);
        Some(Reserve {
            change,
            checked,
            elapsed_ms: elapsed as u16,
            observed,
            probe,
        })
    }
}

struct Turn {
    seen: u64,
    checkpoint: Option<Checkpoint>,
    before: Option<u8>,
    held: u16,
    at_change: u8,
    first: Option<(u64, u64, u8)>,
    last: Reading,
    improved_at: u64,
    checked_at: u64,
}

impl Turn {
    fn start(
        seq: u64,
        (caption, before): Reading,
        sample: Reading,
        remaining: u32,
        gain: Option<u8>,
    ) -> Option<Self> {
        (caption == sample.0 && before <= sample.1 && before < 100)
            .then(|| Self::begin(seq, Some(before), sample, remaining, gain, 0))
    }

    fn begin(
        seq: u64,
        before: Option<u8>,
        sample: Reading,
        remaining: u32,
        gain: Option<u8>,
        held: u16,
    ) -> Self {
        Self {
            seen: seq,
            before,
            held,
            at_change: sample.1,
            checkpoint: Checkpoint::new(sample.1, remaining, gain),
            first: None,
            last: sample,
            improved_at: 0,
            checked_at: 0,
        }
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
        } else if left < 2 || left <= self.held {
            ("hold", 0)
        } else if quiet_ms >= 2_000 {
            ("review", (left / 2).min(spent).min(left - self.held))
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
            goal: self.checkpoint.as_ref().map(|plan| plan.goal),
            expected: self.checkpoint.as_ref().and_then(|plan| plan.expected),
            interim_probe: self
                .checkpoint
                .as_ref()
                .filter(|_| at < HORIZON && probe > 0 && value > self.at_change)
                .map(|plan| plan.limit(self.at_change, value, probe)),
        }
    }
}

impl Watch {
    pub(super) fn preview(
        &mut self,
        source: Source,
        bar: &Ruler,
        stock: &super::Stock,
        current: &[(u8, usize)],
        labels: &[Label],
        delta: &Delta,
    ) {
        if !(2..=32).contains(&current.len()) || stock.held >= stock.count {
            return;
        }
        let Some(items) = tracked(current, labels, delta) else {
            return;
        };
        let Some(selected) = current
            .iter()
            .position(|&(_, i)| i + 1 == usize::from(stock.label))
        else {
            return;
        };
        if items[selected].1 != stock.count {
            return;
        }
        self.opening = Some(Opening {
            plan: Origin {
                frame: source.seq,
                held: stock.held,
                prior: None,
            },
            selected,
            row: Row {
                when: source.stamp / 10_000,
                carry: None,
                reading: None,
                prior_gain: None,
                items,
            },
            first: None,
        });
        self.samples.push_back((source, bar.clone()));
    }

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
        let stable = context
            .words
            .iter()
            .all(|i| delta.repeated(usize::from(*i - 1)));
        if context.phase != Scene::Battle
            || context.words.len() != 2
            || !stable && self.opening.is_none()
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
        // The first battle caption is not repeated yet. Read the strip into
        // a temporary context only. Publish nothing from a single frame.
        let mut opening = self.opening.take();
        if !stable {
            if let Some(mut pending) = opening.take().filter(|o| o.first.is_none()) {
                let current = Context::default().quantities(&bar, labels, delta, packet);
                if let Some(left) = pending.decrease(&current, labels, delta) {
                    pending.first = Some(left);
                    self.opening = Some(pending);
                    self.samples.push_back((source, bar));
                    return;
                }
            }
            *self = Self::default();
            return;
        }
        if self.samples.len() == 2 && source.stamp - self.samples[0].0.stamp >= 1_250_000 {
            let slot_words = context.quantities(&bar, labels, delta, packet);
            let now = source.stamp / 10_000;
            if context.battle_ms.is_some() {
                context.change = self.change(
                    source.seq,
                    now,
                    &slot_words,
                    labels,
                    delta,
                    context,
                    opening,
                );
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
        context: &mut Context,
        opening: Option<Opening>,
    ) -> Option<Change> {
        let remaining = context.battle_ms?;
        let reading = context.meter.as_ref().map(|m| m.sample);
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
        let items = tracked(current, labels, delta)?;
        let mut origin = None;
        let old = self
            .row
            .replace(Row {
                when: now,
                carry: None,
                prior_gain: context.meter.as_ref().and_then(|m| m.previous_gain()),
                items,
                reading,
            })
            .or_else(|| {
                let open = opening?;
                let first = open.first?;
                if reading.is_none()
                    || now <= open.row.when
                    || now - open.row.when > GAP
                    || open.decrease(current, labels, delta) != Some(first)
                {
                    return None;
                }
                origin = Some(open.plan);
                Some(open.row)
            })?;
        let row = self.row.as_mut()?;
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
            // A new drop gets a new observation window. Carry only the
            // original protection, never the prior gain or recommendation.
            if let Some((slot, plan)) = old.carry {
                if slot == i {
                    origin = Some(plan);
                }
            }
            row.carry = origin.map(|mut plan| {
                plan.prior = Some(seq);
                (i, plan)
            });
            self.turn = match (origin, reading) {
                (Some(plan), Some(value)) if plan.prior.is_none() => {
                    Some(Turn::begin(seq, None, value, remaining, None, plan.held))
                }
                _ => old.reading.zip(reading).and_then(|(prior, value)| {
                    let mut turn = Turn::start(seq, prior, value, remaining, old.prior_gain)?;
                    turn.held = origin.map_or(0, |plan| plan.held);
                    Some(turn)
                }),
            };
            self.notice = Some((
                now,
                Change {
                    label: i as u8,
                    anchor: support,
                    before: a.1,
                    opening: origin,
                    span_ms: (now - old.when) as u16,
                    age_ms: 0,
                    follow: None,
                },
            ));
        } else {
            row.carry = old.carry;
        }
        let (at, mut note) = self.notice?;
        if now - at >= HORIZON + DISPLAY {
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
        note.age_ms = age as u16;
        // Preserve the five-second Change message. Older readers ignore the
        // optional assessment and cannot mistake it for another drop.
        if age < HORIZON {
            return Some(note);
        }
        if let (Some(turn), Some((_, value))) = (&mut self.turn, reading) {
            context.reserve = turn.checkpoint.as_mut()?.observe(seq, value, note);
        }
        None
    }
}

#[cfg(test)]
#[test]
fn the_next_reading_is_frozen_while_the_remaining_plan_can_change() {
    let caption = [(4, 1), (4, 2)];
    let mut turn = Turn::start(8, (caption, 20), (caption, 30), 175_000, None).unwrap();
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
    assert!(Turn::start(8, (caption, 25), (caption, 24), 120_000, None).is_none());
    assert!(Turn::start(8, (caption, 25), ([(4, 1), (5, 2)], 30), 120_000, None).is_none());
}

#[cfg(test)]
#[test]
fn the_same_drop_changes_the_unspent_amount_only_after_a_fresh_check() {
    let caption = [(4, 1), (4, 2)];
    let turn = |gain| Turn::start(8, (caption, 20), (caption, 30), 170_000, gain).unwrap();
    let evaluate = |t: &mut Turn, seq, ms, value| {
        let follow = t.observe(seq, ms, (caption, value), 15, 12);
        let note = Change {
            label: 3,
            anchor: 4,
            before: 27,
            opening: None,
            span_ms: 300,
            age_ms: ms as u16,
            follow: Some(follow),
        };
        t.checkpoint.as_mut().unwrap().observe(seq, value, note)
    };
    for (outcome, probe) in [(30, 6), (31, 4), (32, 2), (33, 0), (35, 0)] {
        let mut t = turn(Some(7));
        assert!(evaluate(&mut t, 9, 400, 30).is_none());
        for seq in 10..=12 {
            assert!(evaluate(&mut t, seq, (seq - 9) * 1000, outcome).is_none());
        }
        let early = t.observe(13, 4000, (caption, outcome), 15, 12);
        assert_eq!(early.interim_probe, (outcome > 30).then_some(probe));
        assert_eq!(early.probe, 6);
        assert!(t.checkpoint.as_ref().unwrap().check.is_none());
        let verdict = evaluate(&mut t, 14, 5100, outcome).unwrap();
        let initial = verdict.change.follow.unwrap();
        assert_eq!((initial.next, initial.after), (9, 30));
        assert_eq!((initial.goal, initial.expected), (Some(33), Some(37)));
        assert_eq!(initial.probe, 6);
        assert!(initial.interim_probe.is_none());
        assert_eq!(verdict.probe, probe);
        let again = evaluate(&mut t, 15, 6050, 40).unwrap();
        assert_eq!(
            (again.checked, again.observed, again.probe),
            (14, outcome, 0)
        );
        assert_eq!(again.elapsed_ms, 5100);
    }
    let mut late = turn(None);
    assert!(evaluate(&mut late, 9, 400, 30).is_none());
    assert!(evaluate(&mut late, 14, 5651, 30).is_none());
    assert!(evaluate(&mut late, 15, 6100, 30).is_none());
    assert!(Checkpoint::new(100, 175_000, None).is_none());
    assert!(Checkpoint::new(95, 5650, None).is_none());
}
