//! Compare only corroborated visible labels in the same measured strip.
//! A smaller number describes an observation, never a deployment or its cause.
use super::{
    field_context::{Context, Scene},
    field_progress::{pace_target, HORIZON, LATEST, MAX_PAIR_GAP as GAP},
    strategy::{ruler::Ruler, sensor::Source},
    Delta, Label, Packet,
};
use serde::Serialize;
use std::collections::VecDeque;

type Track = (u64, u8);
type Reading = ([Track; 2], u8);
const REASSESS: u64 = 2_000;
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
    timing: Option<GainTiming>,
    #[serde(skip_serializing_if = "Option::is_none")]
    follow: Option<Follow>,
}

// Both predictions start at the confirmed drop, even if the earlier
// counter recovered too quickly to have produced a reserve offer.
#[derive(Clone, Copy, Debug, Serialize)]
struct GainTiming {
    seen: u64,
    previous: u64,
    fixed_ms: u16,
    prior_ms: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    observed_ms: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixed_error_ms: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prior_error_ms: Option<u16>,
}

impl GainTiming {
    fn new(seen: u64, previous: u64, prior_ms: u16) -> Self {
        Self {
            seen,
            previous,
            fixed_ms: REASSESS as u16,
            prior_ms,
            observed_ms: None,
            fixed_error_ms: None,
            prior_error_ms: None,
        }
    }

    fn score(mut self, observed: Option<u16>) -> Self {
        self.observed_ms = observed;
        self.fixed_error_ms = observed.map(|ms| ms.abs_diff(self.fixed_ms));
        self.prior_error_ms = observed.map(|ms| ms.abs_diff(self.prior_ms));
        self
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_offer: Option<LastOffer>,
}

// One measured counter, one outstanding limit. A count change can consume
// headroom without establishing who acted or what caused a meter change.
#[derive(Clone, Copy, Debug, Serialize)]
struct LastOffer {
    frame: u64,
    limit: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_gain_ms: Option<u16>,
}

impl LastOffer {
    fn available(self, spent: u16, age: u64) -> u16 {
        // Use the last observed settling time for this counter. The new
        // five-second assessment always supersedes the earlier envelope.
        if self
            .first_gain_ms
            .is_some_and(|delay| age < u64::from(delay))
        {
            return 0;
        }
        self.limit.saturating_sub(spent)
    }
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
    // Keep the original five-second calculation for older readers.
    probe: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    response: Option<Response>,
}

impl Reserve {
    // Match the amount visible in Scout, including the wait between checks.
    // An expired assessment is unknown, not an observed zero.
    fn current_limit(self) -> Option<u16> {
        let response = self.response?;
        if response.later.is_none()
            && u64::from(self.change.age_ms - self.elapsed_ms) > REASSESS + (LATEST - HORIZON)
        {
            return None;
        }
        Some(response.active.unwrap_or(self.probe.min(response.revised)))
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Offer {
    frame: u64,
    age_ms: u16,
    probe: u16,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct ReadingPoint {
    frame: u64,
    age_ms: u16,
    value: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    probe: Option<u16>,
}

// One bounded comparison, scoped to this drop. The previous offer is
// the last actual recommendation, not a reconstruction from a later HUD.
#[derive(Clone, Copy, Debug, Serialize)]
struct Response {
    previous: Offer,
    revised: u16,
    target: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    first: Option<ReadingPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    later: Option<ReadingPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active: Option<u16>,
}

impl Response {
    fn observe(&mut self, seq: u64, age: u64, since: u64, value: u8, observed: u8, f: Follow) {
        let point = ReadingPoint {
            frame: seq,
            age_ms: age as u16,
            value,
            probe: None,
        };
        if self.first.is_none() && (1..=GAP).contains(&since) {
            self.first = Some(point);
        }
        let Some(first) = self.first else { return };
        if self.later.is_none()
            && seq > first.frame
            && (REASSESS..=REASSESS + (LATEST - HORIZON)).contains(&since)
        {
            // A gain keeps the reserve. Only a still-flat meter can reopen
            // a limited proposal, against the precommitted cumulative target.
            let probe = if value > observed {
                0
            } else {
                limit(self.target, f.at_change, value, f.probe)
            };
            self.later = Some(ReadingPoint {
                probe: Some(probe),
                ..point
            });
        }
        if let Some(later) = self.later {
            // A later gain retires the suggestion without rewriting the check.
            self.active = if value > later.value {
                Some(0)
            } else {
                later.probe
            };
        }
    }
}

struct Checkpoint {
    budget: u32,
    goal: u8,
    expected: Option<u8>,
    check: Option<(u64, u64, u8)>,
    previous: Option<Offer>,
    response: Option<Response>,
}

fn limit(target: u8, base: u8, value: u8, probe: u16) -> u16 {
    let deficit = u32::from(target.saturating_sub(value));
    (u32::from(probe) * deficit).div_ceil(u32::from(target - base)) as u16
}

impl Checkpoint {
    fn new(base: u8, remaining: u32, previous_gain: Option<u8>) -> Option<Self> {
        if base >= 100 || u64::from(remaining) <= LATEST {
            return None;
        }
        Some(Self {
            budget: remaining,
            goal: pace_target(base, remaining, HORIZON),
            expected: previous_gain.map(|n| base.saturating_add(n).min(100)),
            check: None,
            previous: None,
            response: None,
        })
    }

    fn observe(&mut self, seq: u64, value: u8, change: Change) -> Option<Reserve> {
        let age = u64::from(change.age_ms);
        let follow = change.follow?;
        if age < HORIZON || age >= HORIZON + DISPLAY || self.check.is_none() && age > LATEST {
            return None;
        }
        let probe = limit(self.goal, follow.at_change, value, follow.probe);
        if self.check.is_none() {
            self.check = Some((seq, age, value));
            if let Some(previous) = self.previous.filter(|p| {
                p.frame < seq
                    && age - u64::from(p.age_ms) <= GAP
                    && value < 100
                    && u64::from(self.budget) > age + REASSESS + (LATEST - HORIZON)
            }) {
                self.response = Some(Response {
                    previous,
                    revised: probe,
                    target: pace_target(follow.at_change, self.budget, age + REASSESS),
                    first: None,
                    later: None,
                    active: None,
                });
            }
        } else if let Some((checked, elapsed, observed)) = self.check {
            if seq <= checked || age <= elapsed || value < observed {
                return None;
            }
            if let Some(response) = self.response.as_mut() {
                response.observe(seq, age, age - elapsed, value, observed, follow);
            }
        }
        let (checked, elapsed, observed) = self.check?;
        Some(Reserve {
            change,
            checked,
            elapsed_ms: elapsed as u16,
            observed,
            probe,
            response: self.response,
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
    first_gain_ms: Option<u16>,
    previous_offer: Option<LastOffer>,
    issued: Option<LastOffer>,
}

impl Turn {
    fn offer_at(&self, age: u64) -> Option<LastOffer> {
        let issued = self.issued?;
        if self.checked_at < HORIZON {
            return (age < HORIZON).then_some(issued);
        }
        let checkpoint = self.checkpoint.as_ref()?;
        let (_, checked, _) = checkpoint.check?;
        let settled = checkpoint.response?.later.is_some();
        (age < HORIZON + DISPLAY && (settled || age <= checked + REASSESS + (LATEST - HORIZON)))
            .then_some(issued)
    }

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
            first_gain_ms: None,
            previous_offer: None,
            issued: None,
        }
    }

    fn observe(&mut self, seq: u64, at: u64, sample: Reading, spent: u16, left: u16) -> Follow {
        let value = sample.1;
        let (next, elapsed_ms, after) = *self.first.get_or_insert((seq, at, value));
        if value > self.last.1 {
            self.improved_at = at;
            self.first_gain_ms.get_or_insert(at as u16);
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
        } else if quiet_ms >= REASSESS {
            ("review", (left / 2).min(spent).min(left - self.held))
        } else if value > self.at_change {
            ("hold", 0)
        } else {
            ("wait", 0)
        };
        let previous_offer = self.previous_offer.filter(|_| at < HORIZON);
        let mut interim_probe = self
            .checkpoint
            .as_ref()
            .filter(|_| at < HORIZON && probe > 0 && value > self.at_change)
            .map(|plan| limit(plan.goal, self.at_change, value, probe));
        if let Some(prior) = previous_offer.filter(|_| probe > 0) {
            interim_probe = Some(
                interim_probe
                    .unwrap_or(probe)
                    .min(prior.available(spent, at)),
            );
        }
        let offered = interim_probe.unwrap_or(probe);
        // A wait following an earlier limit is a hold, not permission to
        // forget the cap if the count drops again before the review.
        let limited = probe > 0 || previous_offer.is_some() || self.issued.is_some();
        self.issued = (at < HORIZON && limited).then_some(LastOffer {
            frame: seq,
            limit: offered,
            first_gain_ms: self.first_gain_ms,
        });
        if let Some(plan) = self.checkpoint.as_mut().filter(|_| at < HORIZON) {
            plan.previous = Some(Offer {
                frame: seq,
                age_ms: at as u16,
                probe: offered,
            });
        }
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
            interim_probe,
            previous_offer,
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

    // Only the position comes from the previous observation. A prior
    // quantity must never supply digits for a new frame.
    pub(super) fn recent_slot(
        &self,
        packet: Packet,
        pixels: &[u8],
        word: &Label,
        padding: u32,
    ) -> Option<(u32, u32)> {
        let (source, previous) = self.samples.back()?;
        let row = self.row.as_ref()?;
        let at = u64::try_from(packet.captured).ok()?;
        if source.epoch != packet.generation
            || source.seq >= packet.sequence
            || source.stamp >= at
            || source.w != packet.size.width as usize
            || source.h != packet.size.height as usize
            || at / 10_000 <= row.when
            || at / 10_000 - row.when > GAP
            || !(2..=32).contains(&row.items.len())
        {
            return None;
        }
        let bar = source.read_bar(pixels)?;
        if !bar.compatible(previous) {
            return None;
        }
        let w = packet.size.width;
        row.items.iter().find_map(|&(slot, _, _)| {
            let i = usize::from(slot);
            let left = u32::from(*bar.rails.get(i.checked_sub(1)?)?) * w / 960;
            let right = u32::from(*bar.rails.get(i)?) * w / 960;
            (word.left >= left + padding && word.right + padding <= right).then_some((left, right))
        })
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
            let previous = self.notice.take().zip(self.turn.take());
            if a.1 <= b.1 || changes.next().is_some() {
                return None;
            }
            let support = if i == 0 { 1 } else { 0 };
            // A new drop gets a new observation window. Keep the opening
            // floor independently of any short-lived limit below.
            if let Some((slot, plan)) = old.carry {
                if slot == i {
                    origin = Some(plan);
                }
            }
            row.carry = origin.map(|mut plan| {
                plan.prior = Some(seq);
                (i, plan)
            });
            let mut timing = None;
            self.turn = match (origin, reading) {
                (Some(plan), Some(value)) if plan.prior.is_none() => {
                    Some(Turn::begin(seq, None, value, remaining, None, plan.held))
                }
                _ => old.reading.zip(reading).and_then(|(prior, value)| {
                    let mut turn = Turn::start(seq, prior, value, remaining, old.prior_gain)?;
                    turn.held = origin.map_or(0, |plan| plan.held);
                    if let Some(((start, _), last)) = previous.filter(|((start, note), last)| {
                        usize::from(note.label) == i
                            && last.last == prior
                            && last.held == turn.held
                            && start + last.checked_at == old.when
                    }) {
                        let age = now - start;
                        turn.previous_offer = last.offer_at(age).filter(|p| p.frame < seq);
                        // Keep the comparison separate from any suggested limit.
                        // A missing five-second review cannot supply a late prior.
                        if value.1 < 100
                            && age < HORIZON + DISPLAY
                            && (last.checked_at < HORIZON || turn.previous_offer.is_some())
                        {
                            timing = last
                                .first_gain_ms
                                .map(|ms| GainTiming::new(seq, last.seen, ms));
                        }
                    }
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
                    timing,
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
                note.timing = note.timing.map(|t| t.score(turn.first_gain_ms));
            }
        }
        // A changing digit is not yet a measurement. The frozen pair lives
        // in self.notice until confirmation or invalidation, never in the UI.
        if age > 0 && note.follow.is_none() {
            note.timing = None;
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
            if let Some(review) = context.reserve.as_mut() {
                if review.current_limit().is_none() {
                    review.change.timing = None;
                }
            }
            if let Some(last) = context.reserve.and_then(Reserve::current_limit) {
                turn.issued = Some(LastOffer {
                    frame: seq,
                    limit: last,
                    first_gain_ms: turn.first_gain_ms,
                });
            }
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
            timing: None,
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

// The five-second pace target is 32. Reaching it does not mean that
// the same 32 is enough two seconds later, even with no new count change.
#[test]
fn reserve_decision_uses_only_a_later_observation_of_the_same_remainder() {
    let caption = [(4, 1), (4, 2)];
    let sample = |turn: &mut Turn, seq, ms, value| {
        let follow = turn.observe(seq, ms, (caption, value), 15, 12);
        let change = Change {
            label: 3,
            anchor: 4,
            before: 27,
            opening: None,
            span_ms: 300,
            age_ms: ms as u16,
            timing: None,
            follow: Some(follow),
        };
        let report = turn
            .checkpoint
            .as_mut()
            .unwrap()
            .observe(seq, value, change);
        serde_json::to_value(report).unwrap()["response"].clone()
    };
    for (reading, offered) in [(32, 2), (33, 0), (100, 0)] {
        let mut turn = Turn::start(8, (caption, 20), (caption, 30), 179_000, None).unwrap();
        for seq in 9..=17 {
            assert!(sample(&mut turn, seq, (seq - 8) * 500, 30).is_null());
        }
        let start = sample(&mut turn, 18, 5100, 32);
        assert_eq!(start["previous"]["frame"], 17);
        assert_eq!(start["previous"]["probe"], 6);
        assert_eq!(start["revised"], 0);
        assert_eq!(start["target"], 33);
        assert!(start["first"].is_null() && start["later"].is_null());
        let next = sample(&mut turn, 19, 5600, 32);
        assert_eq!(next["first"]["frame"], 19);
        assert_eq!(next["first"]["value"], 32);
        for (seq, ms) in [(20, 6300), (21, 7099)] {
            let waiting = sample(&mut turn, seq, ms, 32);
            assert_eq!(waiting["first"], next["first"]);
            assert!(waiting["later"].is_null());
        }
        let check = sample(&mut turn, 22, 7100, reading);
        assert_eq!(check["previous"], start["previous"]);
        assert_eq!(check["first"], next["first"]);
        assert_eq!(check["later"]["frame"], 22);
        assert_eq!(check["later"]["value"], reading);
        assert_eq!(check["later"]["probe"], offered);
        assert_eq!(check["active"], offered);
        let higher = sample(&mut turn, 23, 7400, reading.saturating_add(1).min(100));
        assert_eq!(higher["later"], check["later"]);
        assert_eq!(higher["active"], 0);
        assert!(sample(&mut turn, 24, 10_000, 100).is_null());
    }
}

#[test]
fn a_new_drop_uses_only_unspent_headroom_and_waits_for_observed_lag() {
    let caption = [(3, 5), (3, 6)];
    for (spent, lag, early, settled) in [
        (4, Some(3250), 0, 2),
        (4, Some(1250), 2, 2),
        (4, None, 2, 2),
        (6, None, 0, 0),
        (7, None, 0, 0),
    ] {
        let mut turn = Turn::start(40, (caption, 32), (caption, 32), 160_000, None).unwrap();
        turn.previous_offer = Some(LastOffer {
            frame: 38,
            limit: 6,
            first_gain_ms: lag,
        });
        let mut read = |seq, age| turn.observe(seq, age, (caption, 32), spent, 12 - spent);
        assert!(read(41, 500).interim_probe.is_none());
        read(42, 1400);
        assert_eq!(read(43, 2100).interim_probe, Some(early));
        assert_eq!(read(44, 3250).interim_probe, Some(settled));
        read(45, 4300);
        let next = read(46, 5000);
        assert!(next.previous_offer.is_none() && next.interim_probe.is_none());
        assert_eq!(next.probe, (12 - spent) / 2);
    }
}

#[test]
fn a_burst_during_a_hold_cannot_renew_the_previous_limit() {
    let hud = ([(3, 5), (3, 6)], 34);
    let mut second = Turn::start(30, hud, hud, 140_000, None).unwrap();
    second.previous_offer = Some(LastOffer {
        frame: 29,
        limit: 0,
        first_gain_ms: Some(3500),
    });
    second.observe(31, 400, hud, 4, 8);
    let mut third = Turn::start(32, hud, hud, 139_000, None).unwrap();
    assert!(second.offer_at(HORIZON).is_none());
    third.previous_offer = second.offer_at(800);
    third.observe(33, 1000, hud, 2, 6);
    let flat = third.observe(34, 2100, hud, 2, 6);
    assert_eq!(flat.probe, 2);
    assert_eq!(flat.interim_probe, Some(0));
    assert_eq!(flat.previous_offer.unwrap().frame, 31);
}

#[test]
fn reserve_review_never_backfills_a_gap_or_releases_the_opening_floor() {
    let caption = [(4, 1), (4, 2)];
    for (budget, held, delay, issued) in [
        (179_000, 11, 2_650, Some(1)),
        (179_000, 12, 2_000, Some(0)),
        (179_000, 0, 2_651, None),
        (7_750, 0, 2_000, None),
    ] {
        let mut turn = Turn::begin(8, None, (caption, 30), budget, None, held);
        let mut tick = |seq, ms, value| {
            let f = turn.observe(seq, ms, (caption, value), 15, 12);
            turn.checkpoint.as_mut().unwrap().observe(
                seq,
                value,
                Change {
                    label: 3,
                    anchor: 4,
                    before: 27,
                    opening: Some(Origin {
                        frame: 5,
                        held,
                        prior: None,
                    }),
                    span_ms: 300,
                    age_ms: ms as u16,
                    timing: None,
                    follow: Some(f),
                },
            )
        };
        for s in 1..=9 {
            tick(8 + s, s * 500, 30);
        }
        let start = tick(18, 5100, 32).unwrap();
        assert_eq!(start.response.is_some(), budget > 7750);
        assert_eq!(start.current_limit(), (budget > 7750).then_some(0));
        tick(19, 5600, 32);
        tick(20, 6300, 32);
        tick(21, 7000, 32);
        let at = tick(22, 5100 + delay, 32).unwrap();
        assert_eq!(at.response.and_then(|r| r.active), issued);
        assert_eq!(at.current_limit(), issued);
        let last = tick(23, 8250, 32).unwrap();
        assert_eq!(last.response.and_then(|r| r.active), issued);
    }
}
