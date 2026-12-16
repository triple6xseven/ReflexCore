//! Optional, read-only estimates from the existing observation stream.
//! No target coordinates, OCR strings, click proposals or game outcomes.
use super::Packet;
use serde::Serialize;

#[path = "../../../games/strategy/lib.rs"]
mod strategy;

use strategy::{sensor::Source, Phase};

#[derive(Default)]
pub(super) struct Study(strategy::Observer);

#[derive(Serialize)]
pub(super) struct Field {
    state: &'static str,
    estimates: Option<Comparison>,
}

#[derive(Serialize)]
struct Comparison {
    reviewed: u16,
    limited: bool,
    retained: bool,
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

impl Study {
    pub(super) fn observe(&mut self, packet: Packet, pixels: &[u8], now: i64) -> Field {
        let age = now.saturating_sub(packet.captured);
        if !(0..=5_000_000).contains(&age) || packet.captured <= 0 {
            self.0 = Default::default();
            return Field {
                state: "late",
                estimates: None,
            };
        }
        let source = Source {
            w: packet.size.width as usize,
            h: packet.size.height as usize,
            seq: packet.sequence,
            epoch: packet.generation,
            stamp: packet.captured as u64,
            age: age as u64 / 10,
        };
        let Some((evidence, projection)) = self.0.forecast(source, pixels) else {
            return Field {
                state: "size",
                estimates: None,
            };
        };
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
        let estimates = projection.map(|p| Comparison {
            reviewed: p.reviewed,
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
        });
        Field { state, estimates }
    }
}
