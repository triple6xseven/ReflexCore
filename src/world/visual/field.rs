//! Optional, read-only estimates from the existing observation stream.
//! No target coordinates, OCR strings, click proposals or game outcomes.
use super::{Delta, Label, Packet};
#[path = "field_review.rs"]
mod field_review;
pub(crate) use field_review::review_scan;
#[path = "field_context.rs"]
mod field_context;
#[path = "field_counter.rs"]
mod field_counter;
#[path = "field_progress.rs"]
mod field_progress;
#[path = "field_slots.rs"]
mod field_slots;
use field_context::{Context, Scene};
pub(super) use field_progress::read_missing_value;
use serde::Serialize;

#[path = "../../../games/strategy/lib.rs"]
mod strategy;

use strategy::{sensor::Source, Phase};

#[derive(Default)]
pub(super) struct Study {
    observer: strategy::Observer,
    clock: strategy::timeline::Clock,
    progress: field_progress::Watch,
    slots: field_slots::Watch,
    generation: u64,
}

#[derive(Serialize)]
pub(super) struct Field {
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<Context>,
    estimates: Option<Comparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outline: Option<[u32; 16]>,
}

#[derive(Serialize)]
struct Comparison {
    reviewed: u16,
    limited: bool,
    retained: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    recheck: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    frozen: Option<Frozen>,
    #[serde(skip_serializing_if = "Option::is_none")]
    confirmation: Option<Confirmation>,
    shares: [u8; 4],
    // Typical and delayed relative work. Use the same scenarios even for
    // the single-group baseline, so a change of metric cannot win a route.
    single: [u32; 2],
    beam: [u32; 2],
    selected: [u32; 2],
    // Optional on ROW2. Older clients keep the pre-recovery comparison.
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery: Option<Recovery>,
    // Optional on ROW2. No pointer location or authority crosses this boundary.
    diagram: [[u32; 5]; 16],
    bearings: [u8; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    midpoint: Option<[u8; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    capacity: Option<Stock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adjustment: Option<field_review::Feedback>,
}

#[derive(Serialize)]
struct Frozen {
    #[serde(skip_serializing_if = "Option::is_none")]
    hold: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deferred: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prior_coverage: Option<u8>,
    anchor: u64,
    previous: u64,
    work: [u32; 2],
}

#[derive(Serialize)]
struct Confirmation {
    confirmed: bool,
    shares: [u8; 4],
    work: [u32; 2],
    covered: u8,
}

#[derive(Serialize)]
struct Stock {
    label: u8,
    count: u16,
    held: u16,
    groups: [u16; 3],
    bearings: [u8; 3],
    sites: [u32; 16],
    compared: u8,
    single: [u32; 2],
    selected: [u32; 2],
    original: Option<[u32; 2]>,
}

#[derive(Serialize)]
struct Recovery {
    features: u8,
    held: u8,
    initial: u8,
    covered: u8,
    compared: u8,
    fallback: [u8; 3],
    shares: [u8; 4],
    work: [u32; 2],
}

impl Field {
    fn empty(state: &'static str) -> Self {
        Self {
            state,
            context: None,
            estimates: None,
            outline: None,
        }
    }
}

fn compare(
    evidence: &strategy::Evidence,
    p: strategy::outlook::Outlook,
    stack: Option<(u8, u16)>,
) -> Comparison {
    Comparison {
        reviewed: p.reviewed,
        recheck: p.recheck,
        frozen: p.frozen.map(|(anchor, previous, work)| Frozen {
            hold: p.hold,
            deferred: p.deferred,
            prior_coverage: p.prior_coverage,
            anchor,
            previous,
            work,
        }),
        confirmation: p.confirmation.map(|c| Confirmation {
            confirmed: c.confirmed,
            shares: c.shares,
            work: c.work,
            covered: c.covered,
        }),
        adjustment: p
            .adjustment
            .map(|a| field_review::Feedback::from_plan(&a, stack.map(|s| s.0))),
        capacity: stack.zip(p.capacity).and_then(|((label, count), a)| {
            (a.count == count).then_some(Stock {
                label,
                count,
                held: a.held,
                groups: a.groups,
                bearings: a.bearings,
                sites: a.sites,
                compared: a.compared,
                single: a.single,
                selected: a.selected,
                original: a.original,
            })
        }),
        diagram: evidence.diagram(&p.selected.sites),
        bearings: p.bearings,
        midpoint: p
            .progress
            .map(|x| [x.features, x.single, x.ordinary, x.floor]),
        limited: p.capped,
        retained: p.base_retained,
        shares: p.support.map_or(p.selected.shares, |s| s.original),
        single: [p.greedy.nominal, p.greedy.slow],
        beam: [p.beam.nominal, p.beam.slow],
        selected: p
            .support
            .map_or([p.selected.nominal, p.selected.slow], |s| s.ordinary),
        recovery: p.support.map(|s| Recovery {
            features: s.features,
            held: s.held,
            initial: s.initial,
            covered: s.protected,
            compared: s.compared,
            fallback: s.fallback,
            shares: p.selected.shares,
            work: [p.selected.nominal, p.selected.slow],
        }),
    }
}

impl Study {
    pub(super) fn gap(&mut self) {
        self.observer = Default::default();
        self.progress = Default::default();
        self.slots = Default::default();
        self.clock.lose_continuity();
    }

    pub(super) fn observe(
        &mut self,
        packet: Packet,
        pixels: &[u8],
        labels: &[Label],
        delta: &Delta,
        now: i64,
    ) -> Field {
        let age = now.saturating_sub(packet.captured);
        if !(0..=5_000_000).contains(&age) || packet.captured <= 0 {
            self.gap();
            return Field::empty("late");
        }
        if self.generation != packet.generation {
            self.gap();
            self.generation = packet.generation;
        }
        let source = Source {
            w: packet.size.width as usize,
            h: packet.size.height as usize,
            seq: packet.sequence,
            epoch: packet.generation,
            stamp: packet.captured as u64,
            age: age as u64 / 10,
        };
        let mut context = Context::classify(labels, delta, packet);
        if context.overlay() {
            self.observer = Default::default();
            self.progress = Default::default();
            self.slots = Default::default();
            context.advance(&mut self.clock, packet, delta, false);
            return Field {
                state: "no_boundary",
                context: Some(context),
                estimates: None,
                outline: None,
            };
        }
        let closed =
            context.phase == Scene::Battle || self.clock.opening_closed(source.stamp / 10_000);
        if closed {
            // A running scene may have no perimeter. Never borrow the opening
            // diagram or deadlines. Only a continuous, remeasured strip can
            // bridge a count drop at the opening boundary.
            let started = std::time::Instant::now();
            self.observer = Default::default();
            if source.len_bgra() != Some(pixels.len()) {
                self.gap();
                return Field::empty("size");
            }
            context.advance(&mut self.clock, packet, delta, false);
            context.meter = self.progress.observe(
                context.phase,
                &context.words,
                packet,
                labels,
                delta,
                self.clock.state(),
            );
            if !self.progress.tracking() {
                self.slots.clear_progress();
            }
            self.slots
                .observe(&mut context, source, pixels, packet, labels, delta);
            if source
                .age
                .saturating_add(started.elapsed().as_micros() as u64)
                > 500_000
            {
                self.gap();
                return Field::empty("late");
            }
            return Field {
                state: "partial",
                context: Some(context),
                estimates: None,
                outline: None,
            };
        }
        self.slots = Default::default();
        self.progress = Default::default();
        let mut stack = None;
        let mut slots = Vec::new();
        let Some((evidence, projection)) = self.observer.forecast(source, pixels, |evidence| {
            if evidence.phase == Phase::Late {
                return None;
            }
            context.advance(&mut self.clock, packet, delta, evidence.sample_rows > 0);
            let bar = evidence.bar.as_ref()?;
            slots = context.quantities(bar, labels, delta, packet);
            stack = context.capacity(labels);
            stack.map(|(_, count)| count)
        }) else {
            self.gap();
            return Field::empty("size");
        };
        if evidence.phase == Phase::Late {
            self.gap();
            return Field::empty("late");
        }

        if matches!(context.phase, Scene::Battle | Scene::Closed) {
            return Field {
                state: "partial",
                context: Some(context),
                estimates: None,
                outline: None,
            };
        }
        let state = match evidence.phase {
            Phase::Invalid => "size",
            Phase::Late => "late",
            Phase::NoBoundary => "no_boundary",
            Phase::Changed => "changed",
            Phase::Observing => "observing",
            Phase::Partial => "partial",
            Phase::Estimates if projection.is_none() => "budget",
            Phase::Estimates => "compared",
        };
        let estimates = projection.map(|p| compare(&evidence, p, stack));
        // Hand off only a measured HUD strip from the final timed preview.
        // No route, coordinate, guessed role or assumed starting score crosses.
        if let (Some(bar), Some(stock)) = (
            evidence.bar.as_ref(),
            estimates
                .as_ref()
                .filter(|p| !p.limited)
                .and_then(|p| p.capacity.as_ref()),
        ) {
            self.slots
                .preview(source, bar, stock, &slots, labels, delta);
        }
        let outline = if estimates.is_none()
            && evidence.sample_rows >= 27
            && matches!(context.phase, Scene::Unknown | Scene::Preparation)
        {
            evidence.outline()
        } else {
            None
        };
        Field {
            state,
            context: Some(context),
            outline,
            estimates,
        }
    }
}
