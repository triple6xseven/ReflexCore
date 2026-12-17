//! Interpret only the selected reader's current English labels. A phase can
//! withdraw an opening proposal, never authorize one or settle a score.
use super::strategy::{
    ruler::Ruler,
    timeline::{Clock, Event, Phase},
};
use super::{Delta, Label, Packet};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Scene {
    #[default]
    Unknown,
    Army,
    Searching,
    Preparation,
    Battle,
    Replay,
    Result,
    Prompt,
    Conflict,
    Closed,
}

#[derive(Default, Debug, Serialize)]
pub(super) struct Context {
    pub phase: Scene,
    // One-based ordinals. Studio rechecks these boxes against the displayed
    // image. Neither raw strings nor a second copy of the count cross the pipe.
    pub(super) words: Vec<u8>,
    planning_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) battle_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) change: Option<super::field_slots::Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reserve: Option<super::field_slots::Reserve>,
    pitch_tenths: u16,
    quantities: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) meter: Option<super::field_progress::Meter>,
}

impl Context {
    pub fn classify(labels: &[Label], delta: &Delta, packet: Packet) -> Self {
        use Scene::*;
        let mut seen = Self::default();
        if let Some(i) = delta.prompt_word() {
            seen.phase = Prompt;
            seen.words.push(i);
            return seen;
        }
        let top = |w: &Label| w.top * 5 < packet.size.height * 2;
        let is = |w: &Label, text: &str| {
            w.text
                .trim_matches(|c: char| c.is_ascii_punctuation())
                .eq_ignore_ascii_case(text)
        };
        let find = |name: &str| labels.iter().position(|w| top(w) && is(w, name));
        let pair = |first: &str, second: &str| -> Option<[usize; 2]> {
            labels.iter().enumerate().find_map(|(i, w)| {
                let left = delta.previous_word(i)?;
                (is(w, second) && is(&labels[left], first)).then_some([left, i])
            })
        };
        let mut mark = |phase: Scene, indices: &[usize]| {
            if seen.phase != Unknown && seen.phase != phase {
                seen.phase = Conflict;
            } else {
                seen.phase = phase;
            }
            seen.words.extend(indices.iter().map(|&i| (i + 1) as u8));
        };
        if let (Some([a, b]), Some(c)) = (
            pair("my", "army"),
            find("saved").or_else(|| find("recipes")),
        ) {
            if top(&labels[a]) && top(&labels[b]) {
                mark(Army, &[a, b, c]);
            }
        }
        if let Some(ab) = pair("searching", "for") {
            mark(Searching, &ab);
        }
        if let Some(i) = find("replay") {
            mark(Replay, &[i]);
        }
        if let Some(ab) = pair("play", "again").or_else(|| pair("return", "home")) {
            mark(Result, &ab);
        }
        for (verb, phase) in [("starts", Preparation), ("ends", Battle)] {
            if let Some([a, b]) = pair("battle", verb) {
                let first = &labels[a];
                let width = packet.size.width;
                if top(first) && first.left * 4 >= width && labels[b].right * 4 <= width * 3 {
                    mark(phase, &[a, b]);
                }
            }
        }
        seen
    }

    pub fn overlay(&self) -> bool {
        !matches!(
            self.phase,
            Scene::Unknown | Scene::Preparation | Scene::Battle
        )
    }

    // Only the elapsed interval between a corroborated departure screen
    // and a timed preview can start a local planning bound. A new camera,
    // a late attach or a missing timer is not a new 30-second opportunity.
    pub fn advance(&mut self, clock: &mut Clock, packet: Packet, delta: &Delta, edge: bool) {
        use Scene::*;
        let at = packet.captured as u64 / 10_000;
        let stable = self
            .words
            .iter()
            .all(|i| delta.repeated(usize::from(*i - 1)));
        let event = match self.phase {
            Army | Searching if stable => Some(Event::Transit),
            Preparation if edge => Some(Event::Preview),
            // If we attached during play there is no bound to resume. Keep
            // the opening closed even if the running caption then disappears.
            Battle if matches!(clock.state(), Phase::Waiting | Phase::ObservedLate) => {
                clock.interrupt();
                None
            }
            Battle => Some(Event::Running),
            Replay => Some(Event::Replay),
            Result => Some(Event::Final),
            Prompt | Conflict => {
                clock.interrupt();
                None
            }
            _ => None,
        };
        if let Some(event) = event {
            clock.update(at, event);
        }
        if self.phase == Preparation && stable && edge && clock.state() == Phase::Scouting {
            self.planning_ms = Some(clock.planning_ms(at) as u32);
        }
        if self.phase == Battle && stable && clock.state() == Phase::Battle {
            self.battle_ms = clock.remaining(at).filter(|&v| v > 0).map(|v| v as u32);
        }
        // Once the opening has closed, a momentarily missing caption must not
        // bring it back. A late observation may still compare untimed geometry.
        if matches!(self.phase, Unknown | Preparation) && clock.opening_closed(at) {
            self.planning_ms = None;
            self.phase = Closed;
        }
    }

    // Never add counters or infer their role. Test one visible stack under
    // an explicit interchangeable-resource assumption. Equal counts use
    // the leftmost interval. A missing transition cannot start the study.
    pub(super) fn capacity(&self, labels: &[Label]) -> Option<(u8, u16)> {
        if self.phase != Scene::Preparation || self.planning_ms? == 0 {
            return None;
        }
        let mut largest = None;
        for &id in &self.quantities {
            let n = labels[usize::from(id - 1)]
                .text
                .strip_prefix(['x', 'X', '×'])?
                .parse::<u16>()
                .ok()?;
            if (2..=999).contains(&n) && largest.is_none_or(|(_, old)| n > old) {
                largest = Some((id, n));
            }
        }
        largest
    }

    pub fn quantities(
        &mut self,
        bar: &Ruler,
        labels: &[Label],
        delta: &Delta,
        packet: Packet,
    ) -> Vec<(u8, usize)> {
        let mut visible = Vec::new();
        self.pitch_tenths = bar.step_tenths;
        let width = packet.size.width;
        let height = packet.size.height;
        // A pitch is not a slot count. Require a complete measured interval,
        // a single explicit xN and the same box and spelling in a second frame.
        for (index, r) in bar.rails.windows(2).enumerate() {
            if ((r[1] - r[0]) * 10).abs_diff(bar.step_tenths) > (bar.step_tenths / 10).clamp(35, 65)
            {
                continue;
            }
            let mut candidates = labels.iter().enumerate().filter(|(_, w)| {
                w.top * 540 >= 440 * height
                    && w.bottom * 540 <= 529 * height
                    && w.left * 960 >= u32::from(r[0]) * width
                    && w.right * 960 <= u32::from(r[1]) * width
                    && w.text.strip_prefix(['x', 'X', '×']).is_some_and(|s| {
                        (1..=3).contains(&s.len())
                            && !s.starts_with('0')
                            && s.bytes().all(|c| c.is_ascii_digit())
                    })
            });
            if let Some((i, _)) = candidates.next() {
                if candidates.next().is_none() {
                    visible.push(((index + 1) as u8, i));
                    if delta.repeated(i) {
                        self.quantities.push((i + 1) as u8);
                    }
                }
            }
        }
        visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::world::visual::{spatial::Layout, FrameObservation, Geometry, Signal};
    use std::time::Instant;

    fn frame(ms: i64) -> FrameObservation {
        FrameObservation {
            frame: Packet {
                status: Signal::Live,
                size: Geometry {
                    width: 960,
                    height: 540,
                },
                sequence: ms as u64,
                generation: 1,
                captured: ms * 10_000,
                received: ms * 10_000,
                marker: None,
            },
            observed: ms * 10_000,
            accepted_at: Instant::now(),
        }
    }

    fn word(left: u32, top: u32, text: &str) -> Label {
        Label {
            left,
            top,
            right: left + 24,
            bottom: top + 14,
            text: text.to_owned(),
        }
    }

    fn pair(labels: &[Label], at: i64, old: Vec<Label>) -> Delta {
        let pixels = vec![0; 960 * 540 * 4];
        let first = frame(at - 300);
        let (previous, tiles) = Layout::compare(None, first, &pixels, &old, true, false);
        let prior = Layout::retain(first, previous, old, true, tiles);
        Layout::compare(Some(&prior), frame(at), &pixels, labels, true, false).0
    }

    fn step(clock: &mut Clock, at: i64, words: &[&str], edge: bool) -> Context {
        let make = || {
            words
                .iter()
                .enumerate()
                .map(|(i, w)| word(380 + i as u32 * 30, 40, w))
                .collect::<Vec<_>>()
        };
        let labels = make();
        let delta = pair(&labels, at, make());
        let p = frame(at).frame;
        let mut c = Context::classify(&labels, &delta, p);
        c.advance(clock, p, &delta, edge);
        c
    }

    #[test]
    fn a_single_percentage_or_another_caption_cannot_be_a_live_meter() {
        use super::super::field_progress::Watch;
        let mut samples = Watch::default();
        let mut observe = |labels: &[Label], old: &[Label], clock: Phase| {
            let p = frame(1700).frame;
            let delta = pair(
                labels,
                1700,
                old.iter().map(|w| word(w.left, w.top, &w.text)).collect(),
            );
            let c = Context::classify(labels, &delta, p);
            samples.observe(c.phase, &c.words, p, labels, &delta, clock)
        };
        let scene = || {
            vec![
                word(380, 40, "Battle"),
                word(410, 40, "ends"),
                word(820, 370, "Overall"),
                word(850, 370, "Damage"),
                word(838, 392, "23%"),
            ]
        };
        let good = scene();
        assert!(observe(&good, &good, Phase::Battle).is_some());
        assert!(observe(&good, &good, Phase::Playback).is_none());
        assert!(observe(&good, &good, Phase::Ended).is_none());
        let mut old = scene();
        old[4].text = "22%".into();
        assert!(observe(&good, &old, Phase::Battle).is_none());
        for value in ["04%", "-1%", "101%", "1%2", "45", "22%%"] {
            let mut v = scene();
            v[4].text = value.to_string();
            assert!(observe(&v, &v, Phase::Battle).is_none());
        }
        let mut wrong = scene();
        wrong[3].text = "Bonus".into();
        assert!(observe(&wrong, &wrong, Phase::Battle).is_none());
        let mut both = good;
        both.push(word(915, 396, "42%"));
        assert!(observe(&both, &both, Phase::Battle).is_none());
    }

    #[test]
    fn only_a_witnessed_transition_supplies_preparation_time() {
        let mut c = Clock::default();
        let start = ["Battle", "starts", "in:"];
        assert_eq!(
            step(&mut c, 900, &["MY", "ARMY", "Recipes"], true).phase,
            Scene::Army
        );
        assert_eq!(step(&mut c, 1300, &start, false).planning_ms, None);
        assert_eq!(step(&mut c, 1700, &start, true).planning_ms, Some(27_700));
        assert_eq!(step(&mut c, 2200, &start, true).planning_ms, Some(27_200));
        assert_eq!(
            step(&mut c, 2700, &["Battle", "ends"], true).phase,
            Scene::Battle
        );
        assert_eq!(step(&mut c, 3000, &[], true).phase, Scene::Closed);
        assert_eq!(
            step(&mut Clock::default(), 3000, &start, true).planning_ms,
            None
        );
        let mut gap = Clock::default();
        step(&mut gap, 900, &["Searching", "for"], false);
        assert_eq!(step(&mut gap, 2800, &start, true).planning_ms, None);
    }

    #[test]
    fn a_missing_caption_cannot_extend_the_opening_or_invent_a_result() {
        let mut clock = Clock::default();
        step(&mut clock, 900, &["Searching", "for"], false);
        step(&mut clock, 1300, &["Battle", "starts"], true);
        clock.lose_continuity();
        assert_eq!(
            step(&mut clock, 29_399, &["Battle", "starts"], true).planning_ms,
            Some(1)
        );
        assert_eq!(step(&mut clock, 29_400, &[], true).phase, Scene::Closed);
        assert_eq!(
            step(&mut clock, 29_700, &["Battle", "starts"], true).phase,
            Scene::Closed
        );
        for words in [&["Battle", "ends"][..], &["RECONNECT"][..]] {
            let mut late = Clock::default();
            step(&mut late, 850, words, true);
            late.lose_continuity();
            assert_eq!(late.state(), Phase::Invalid);
            assert_eq!(step(&mut late, 1200, &[], true).phase, Scene::Closed);
        }
        let mut interrupted = Clock::default();
        step(&mut interrupted, 900, &["Searching", "for"], false);
        interrupted.lose_continuity();
        assert_eq!(
            step(&mut interrupted, 1350, &["Battle", "starts"], true).planning_ms,
            None
        );
        let mut other = Clock::default();
        assert_eq!(
            step(&mut other, 900, &["My", "old", "Army", "Saved"], false).phase,
            Scene::Unknown
        );
    }

    #[test]
    fn overlays_interrupt_geometry_even_when_the_edge_is_visible() {
        for (text, kind) in [
            (&["Play", "again"][..], Scene::Result),
            (&["Replay"][..], Scene::Replay),
            (&["RECONNECT"][..], Scene::Prompt),
            (&["Battle", "starts", "Battle", "ends"][..], Scene::Conflict),
        ] {
            let mut c = Clock::default();
            let found = step(&mut c, 450, text, true);
            assert_eq!(found.phase, kind);
            assert!(found.overlay());
            assert_eq!(step(&mut c, 850, &[], true).phase, Scene::Closed);
        }
    }

    fn image_with_slots() -> Vec<u8> {
        let mut pixels = vec![0u8; 960 * 540 * 4];
        for y in 468..528 {
            for x in (100..580).step_by(60) {
                let p = (y * 960 + x) * 4;
                pixels[p..p + 8].fill(255);
            }
        }
        pixels
    }

    #[test]
    fn first_counter_needs_the_planned_slot_and_a_continuous_witness() {
        use super::super::{field_progress, field_slots, strategy::sensor::Source, Stock};
        let pixels = image_with_slots();
        for (one, two, next, gap, epoch, valid) in [
            ("x12", "x27", "x12", 0, 1, true),
            ("x12", "x27", "x14", 0, 1, false),
            ("x27", "x12", "x27", 0, 1, false),
            ("x12", "x9", "x12", 0, 1, false),
            ("x12", "?", "x12", 0, 1, false),
            ("x12", "x27", "x12", 1000, 1, false),
            ("x12", "x27", "x12", 0, 2, false),
        ] {
            let mut last = None;
            let mut watch = field_slots::Watch::default();
            let mut progress = field_progress::Watch::default();
            let mut checked = false;
            let mut read = |ms: i64, prep: bool, a: &str, b: &str| {
                let mut f = frame(ms);
                if !prep {
                    f.frame.generation = epoch;
                }
                let p = f.frame;
                let source = Source {
                    w: 960,
                    h: 540,
                    seq: p.sequence,
                    epoch: p.generation,
                    stamp: p.captured as u64,
                    age: 0,
                };
                let mut labels = vec![
                    word(380, 40, "Battle"),
                    word(410, 40, if prep { "starts" } else { "ends" }),
                    word(120, 480, a),
                    word(300, 480, b),
                ];
                if !prep {
                    labels.extend([
                        word(820, 370, "Overall"),
                        word(850, 370, "Damage"),
                        word(838, 392, "23%"),
                    ]);
                }
                let (d, tiles) = Layout::compare(last.as_ref(), f, &pixels, &labels, true, false);
                let mut ctx = Context::classify(&labels, &d, p);
                if prep {
                    let ruler = source.read_bar(&pixels).unwrap();
                    let slots = ctx.quantities(&ruler, &labels, &d, p);
                    watch = field_slots::Watch::default();
                    let stock = Stock {
                        label: 3,
                        count: 27,
                        held: 9,
                        groups: [18, 0, 0],
                        bearings: [0; 3],
                        sites: [0; 16],
                        compared: 1,
                        selected: [1, 1],
                        single: [1, 1],
                        original: None,
                    };
                    watch.preview(source, &ruler, &stock, &slots, &labels, &d);
                } else {
                    if d.repeated(1) {
                        ctx.battle_ms = Some(180_000 - (ms - 1400) as u32);
                    }
                    ctx.meter =
                        progress.observe(ctx.phase, &ctx.words, p, &labels, &d, Phase::Battle);
                    if !progress.tracking() {
                        watch.clear_progress();
                    }
                    watch.observe(&mut ctx, source, &pixels, p, &labels, &d);
                }
                last = Some(Layout::retain(f, d, labels, true, tiles));
                let context = serde_json::to_value(ctx).unwrap();
                if ms == 8900 {
                    let r = &context["reserve"]["response"];
                    assert_eq!(r["previous"]["probe"], 3);
                    assert_eq!(r["revised"], 3);
                    assert_eq!(r["first"]["value"], 23);
                    assert_eq!(r["later"]["value"], 23);
                    assert_eq!(r["active"], 3);
                    checked = true;
                }
                if ms >= 12100 {
                    assert!(context["reserve"].is_null());
                }
                context["change"].clone()
            };
            read(900, true, "x27", "x27");
            read(1150, true, "x27", "x27");
            assert!(read(1400 + gap, false, one, two).is_null());
            let first = read(1650 + gap, false, next, two);
            let second = read(1900 + gap, false, next, two);
            if !valid {
                assert!(first.is_null() && second.is_null(), "{first} {second}");
                continue;
            }
            assert_eq!(first["opening"]["frame"], 1150);
            assert!(first["follow"].is_null());
            assert!(second["follow"]["before"].is_null());
            assert_eq!(second["follow"]["after"], 23);
            assert_eq!(second["follow"]["next"], 1900);
            read(2350, false, next, two);
            read(2800, false, next, two);
            read(3250, false, next, two);
            let later = read(3700, false, next, two);
            assert_eq!(later["follow"]["probe"], 3);
            assert_eq!(later["follow"]["next"], 1900);
            // The first decision must expire without freeing the protected
            // units while the same counter and independent anchor stay visible.
            for ms in (4100..=12100).step_by(400) {
                read(ms, false, next, two);
            }
            assert!(read(12300, false, "x9", two).is_null());
            let second_drop = read(12500, false, "x9", two);
            assert_eq!(second_drop["before"], 12);
            assert!(second_drop["follow"].is_null());
            read(12700, false, "x9", two);
            for ms in (13100..=14300).step_by(400) {
                read(ms, false, "x9", two);
            }
            let protected = read(14500, false, "x9", two);
            assert_eq!(protected["follow"]["probe"], 0);
            assert_eq!(protected["follow"]["advice"], "hold");
            assert_eq!(protected["follow"]["next"], 12700);
            assert_eq!(protected["follow"]["before"], 23);
            assert_eq!(protected["opening"]["prior"], 1650);
            assert_eq!(protected["opening"]["held"], 9);

            // Reaching the reserve is not a reason to forget its original
            // size. A later lower count still cannot authorize more spending.
            read(14700, false, "x8", two);
            read(14900, false, "x8", two);
            let third = read(15100, false, "x8", two);
            assert_eq!(third["opening"]["prior"], 12500);
            assert_eq!(third["follow"]["advice"], "hold");

            // A different slot must not inherit the floor, even if it once
            // had the same count. Losing the companion also ends the chain.
            read(15300, false, "x8", "x19");
            let other = read(15500, false, "x8", "x19");
            assert_eq!(other["before"], 27);
            assert!(other["opening"].is_null());
            assert!(read(16400, false, "x8", "x19").is_null());
            assert!(read(16700, false, "x8", "x19").is_null());
            assert!(checked);
        }
    }

    #[test]
    fn gain_timing_compares_the_frozen_pair_only_on_a_repeated_later_increase() {
        use super::super::{field_progress, field_slots, strategy::sensor::Source};
        let pixels = image_with_slots();
        for case in [
            "early", "tie", "late", "review", "anchor", "gap", "repeat", "another", "caption",
            "timeout",
        ] {
            let mut last = None;
            let mut watch = field_slots::Watch::default();
            let mut meter = field_progress::Watch::default();
            let mut read = |ms, count, anchor, percent| {
                let f = frame(ms);
                let p = f.frame;
                let labels = vec![
                    word(380, 40, "Battle"),
                    word(410, 40, "ends"),
                    word(120, 480, count),
                    word(300, 480, anchor),
                    word(820, 370, "Overall"),
                    word(850, 370, "Damage"),
                    word(838, 392, percent),
                ];
                let (d, tiles) = Layout::compare(last.as_ref(), f, &pixels, &labels, true, false);
                let mut ctx = Context::classify(&labels, &d, p);
                ctx.battle_ms = Some(180_000 - ms as u32);
                ctx.meter = meter.observe(ctx.phase, &ctx.words, p, &labels, &d, Phase::Battle);
                if !meter.tracking() {
                    watch.clear_progress();
                }
                let source = Source {
                    w: 960,
                    h: 540,
                    seq: p.sequence,
                    epoch: p.generation,
                    stamp: p.captured as u64,
                    age: 0,
                };
                watch.observe(&mut ctx, source, &pixels, p, &labels, &d);
                last = Some(Layout::retain(f, d, labels, true, tiles));
                let json = serde_json::to_value(ctx).unwrap();
                json["change"]
                    .get("timing")
                    .unwrap_or(&json["reserve"]["change"]["timing"])
                    .clone()
            };
            for ms in (200..=800).step_by(200) {
                read(ms, "x27", "x9", "30%");
            }
            for ms in (1000..=2000).step_by(200) {
                assert!(read(ms, "x12", "x9", if ms < 1800 { "30%" } else { "32%" }).is_null());
            }
            // Confirmed at 1200, then 2000. No offer yet. A simultaneous HUD
            // change at the second drop sets the baseline, not a zero wait.
            read(2200, "x10", "x9", "34%");
            let pair = read(2400, "x10", "x9", "34%");
            assert_eq!(
                pair,
                serde_json::json!({"seen":2400, "previous":1200, "fixed_ms":2000, "prior_ms":800})
            );
            let delay = match case {
                "early" => 800,
                "tie" => 1400,
                "late" => 2400,
                "review" => 5400,
                _ => {
                    let ms = match case {
                        "gap" => 3900,
                        "repeat" => 2400,
                        "timeout" => 12400,
                        _ => 2600,
                    };
                    if case == "timeout" {
                        for t in (2600..ms).step_by(400) {
                            assert!(read(t, "x10", "x9", "34%")["observed_ms"].is_null());
                        }
                    }
                    let count = if case == "another" { "x8" } else { "x10" };
                    let anchor = if case == "anchor" { "?" } else { "x9" };
                    let percent = if case == "caption" { "?" } else { "36%" };
                    assert!(read(ms, count, anchor, percent).is_null(), "{case}");
                    for t in [ms + 200, ms + 400] {
                        assert!(read(t, count, "x9", "36%").is_null(), "{case}");
                    }
                    continue;
                }
            };
            let at = 2400 + delay;
            for t in (2600..at - 200).step_by(200) {
                assert_eq!(read(t, "x10", "x9", "34%"), pair);
            }
            assert!(read(at - 200, "x10", "x9", "36%").is_null());
            let score = read(at, "x10", "x9", "36%");
            assert_eq!(score["observed_ms"], delay);
            assert_eq!(score["prior_error_ms"], delay - 800);
            assert_eq!(score["fixed_error_ms"], (delay - 2000).abs());
            read(at + 200, "x10", "x9", "38%");
            assert_eq!(read(at + 400, "x10", "x9", "38%"), score);
        }
    }

    #[test]
    fn running_counts_need_repeated_strip_and_stable_anchor_even_without_an_outline() {
        use super::super::{field_slots, strategy::sensor::Source};
        let pixels = image_with_slots();
        let mut prior = None;
        let mut ms = 900i64;
        let mut tracker = field_slots::Watch::default();
        let mut read = |first: &str, second: &str, extra_ms: i64, generation: u64| {
            ms += 220 + extra_ms;
            let mut f = frame(ms);
            f.frame.generation = generation;
            let p = f.frame;
            let labels = vec![
                word(380, 40, "Battle"),
                word(410, 40, "ends"),
                word(120, 480, first),
                word(300, 480, second),
            ];
            let (delta, tiles) = Layout::compare(prior.as_ref(), f, &pixels, &labels, true, false);
            let mut ctx = Context::classify(&labels, &delta, p);
            ctx.battle_ms = Some(120_000);
            let src = Source {
                w: 960,
                h: 540,
                seq: p.sequence,
                epoch: generation,
                stamp: p.captured as u64,
                age: 0,
            };
            tracker.observe(&mut ctx, src, &pixels, p, &labels, &delta);
            prior = Some(Layout::retain(f, delta, labels, true, tiles));
            serde_json::to_value(ctx).unwrap()
        };
        for _ in 0..3 {
            assert_eq!(read("x27", "x9", 0, 1)["pitch_tenths"], 0);
        }
        let stable = read("x27", "x9", 0, 1);
        assert_eq!(stable["quantities"], serde_json::json!([3, 4]));
        assert!(read("x12", "x9", 0, 1)["change"].is_null());
        let next = read("x12", "x9", 0, 1);
        assert_eq!(next["change"]["before"], 27);
        assert_eq!(next["change"]["label"], 3);
        assert_eq!(next["change"]["anchor"], 4);
        for words in [("x3", "x7"), ("x8", "x7"), ("x2", "?"), ("x2", "x7")] {
            for _ in 0..2 {
                assert!(read(words.0, words.1, 0, 1)["change"].is_null());
            }
        }
        assert!(read("x1", "x7", 1400, 1)["change"].is_null());
        for _ in 0..4 {
            assert!(read("x1", "x7", 0, 1)["change"].is_null());
        }
        for _ in 0..5 {
            assert!(read("x1", "x3", 0, 2)["change"].is_null());
        }
    }

    #[test]
    fn pitch_is_not_an_inventory_and_one_inconsistent_read_suppresses_that_slot() {
        let mut c = Context::default();
        let bar = Ruler::from_rails(&[
            [100, 102, 60],
            [160, 162, 60],
            [220, 222, 60],
            [280, 282, 60],
            [340, 342, 60],
            [400, 402, 60],
            [460, 462, 60],
        ])
        .unwrap();
        let labels = |n| {
            vec![
                word(120, 475, "x27"),
                word(180, 475, n),
                word(245, 475, "×3"),
                word(295, 475, "x5"),
                word(300, 495, "x7"),
                word(365, 24, "x84"),
                word(410, 475, "42"),
                word(150, 475, "x2"),
            ]
        };
        let latest = labels("x8");
        let delta = pair(&latest, 900, labels("x9"));
        c.quantities(&bar, &latest, &delta, frame(900).frame);
        assert_eq!(c.pitch_tenths, 600);
        assert_eq!(c.quantities, vec![1, 3]);
        assert_eq!(c.capacity(&latest), None);
        c.phase = Scene::Preparation;
        assert_eq!(c.capacity(&latest), None);
        c.planning_ms = Some(2500);
        assert_eq!(c.capacity(&latest), Some((1, 27)));
        let mut tied = latest;
        tied[2].text = "×27".to_owned();
        assert_eq!(c.capacity(&tied), Some((1, 27)));
        tied[2].text = "×35".to_owned();
        assert_eq!(c.capacity(&tied), Some((3, 35)));
        c.planning_ms = Some(0);
        assert_eq!(c.capacity(&tied), None);
    }
}
