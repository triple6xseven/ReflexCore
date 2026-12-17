//! Local, precommitted five-second forecasts of one visible HUD percentage.
//! Nothing here identifies an actor, attributes an effect or settles a result.
use super::super::{elapsed_us, recognize, Geometry, OcrEngine, Reading};
use super::{field_context::Scene, strategy::timeline::Phase, Delta, Label, Packet};
use serde::Serialize;
use std::time::Instant;

pub(super) const HORIZON: u64 = 5_000;
pub(super) const LATEST: u64 = HORIZON + 650;
pub(super) const MAX_PAIR_GAP: u64 = 1_300;

// Keep both pace targets on the same clock. Rounding each interval
// separately would fabricate a deficit for a slow but steady meter.
pub(super) fn pace_target(base: u8, budget: u32, at: u64) -> u8 {
    let needed = (u64::from(100 - base) * at).div_ceil(u64::from(budget));
    base + needed as u8
}

#[derive(Debug, Serialize)]
pub(super) struct Meter {
    // One-based caption and value references into the same validated frame.
    labels: [u8; 3],
    #[serde(skip)]
    pub(super) sample: ([Track; 2], u8),
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<Window>,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Window {
    start: u8,
    base: u8,
    elapsed_ms: u16,
    ahead_ms: u16,
    pace: u8,
    hold: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    prior: Option<Check>,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Check {
    start: u8,
    pace: u8,
    hold: bool,
    observed: u8,
    elapsed_ms: u16,
}

#[derive(Default)]
pub(super) struct Watch(Option<Series>);

type Track = (u64, u8);

// The full-page OCR engine can drop a small isolated number when unrelated
// scenery changes. Re-read only an empty strip under one current caption.
// Never repair fragments, resolve conflicts or bring forward an older token.
fn empty_strip(size: Geometry, labels: &[Label]) -> Option<(u32, u32, u32)> {
    let (w, h) = (size.width, size.height);
    if !(480..=960).contains(&w) || !(240..=540).contains(&h) || (w * 9).abs_diff(h * 16) > 85 {
        return None;
    }
    let one = |text: &str| {
        let mut words = labels.iter().filter(|l| l.text.eq_ignore_ascii_case(text));
        let word = words.next()?;
        words.next().is_none().then_some(word)
    };
    let (battle, ends) = (one("battle")?, one("ends")?);
    let (a, b) = (one("overall")?, one("damage")?);
    let left = w * 2 / 3;
    let top = a.bottom.max(b.bottom);
    let end = (top + h / 6).min(h * 9 / 10);
    if battle.top > h / 3
        || ends.top > h / 3
        || battle.right > ends.left
        || a.left < left
        || a.top < h / 2
        || a.right > b.left
        || a.top >= b.bottom
        || b.top >= a.bottom
        || top + 12 > end
        || labels
            .iter()
            .any(|l| l.right > left && l.top < end && l.bottom > top)
    {
        return None;
    }
    Some((left, top, end))
}

pub(in super::super) fn read_missing_value(
    engine: &OcrEngine,
    size: Geometry,
    pixels: &[u8],
    reading: &mut Reading,
) {
    let Some((left, top, end)) = empty_strip(size, &reading.labels) else {
        return;
    };
    let before = Instant::now();
    let strip = Geometry {
        width: size.width - left,
        height: end - top,
    };
    let stride = size.width as usize * 4;
    let mut crop = Vec::with_capacity((strip.width * strip.height * 4) as usize);
    for row in pixels
        .chunks_exact(stride)
        .skip(top as usize)
        .take(strip.height as usize)
    {
        crop.extend_from_slice(&row[left as usize * 4..]);
    }
    let focused = recognize(engine, strip, &crop, true, false);
    crop.fill(0);
    let elapsed = elapsed_us(before.elapsed());
    let ocr = focused.as_ref().map_or(elapsed, |r| r.recognize_us);
    reading.prepare_us += elapsed.saturating_sub(ocr);
    reading.recognize_us += ocr;
    let Ok(mut focused) = focused else { return };
    if focused.clipped || focused.rejected != 0 || focused.labels.len() != 1 {
        return;
    }
    let mut value = focused.labels.pop().unwrap();
    if !value.text.ends_with('%')
        || !super::super::counters::eligible(&value.text)
        || value.left <= 1
        || value.top <= 1
        || value.right + 1 >= strip.width
        || value.bottom + 1 >= strip.height
    {
        return;
    }
    value.left += left;
    value.right += left;
    value.top += top;
    value.bottom += top;
    reading.labels.push(value);
}

impl Meter {
    // Freeze the selected rate from an already completed interval. A missing
    // window is different from a genuine zero-growth forecast.
    pub(super) fn previous_gain(&self) -> Option<u8> {
        self.window
            .map(|w| if w.hold { 0 } else { w.pace - w.base })
    }
}

struct Series {
    caption: [Track; 2],
    last: u64,
    latest: u8,
    since: u64,
    start: u8,
    frozen: Option<Window>,
}

impl Series {
    fn new(caption: [Track; 2], at: u64, value: u8) -> Self {
        Self {
            caption,
            last: at,
            latest: value,
            since: at,
            start: value,
            frozen: None,
        }
    }

    fn observe(&mut self, caption: [Track; 2], at: u64, value: u8) -> Option<Window> {
        if self.caption != caption
            || at <= self.last
            || at - self.last > MAX_PAIR_GAP
            || value < self.latest
            || at - self.since > LATEST
        {
            *self = Self::new(caption, at, value);
            return None;
        }
        let elapsed = at - self.since;
        self.last = at;
        self.latest = value;
        if elapsed >= HORIZON {
            // Score the forecasts made at the PREVIOUS boundary, including the
            // alternative we did not choose. Never move the prediction forward.
            let prior = self.frozen.map(|w| Check {
                start: self.start,
                pace: w.pace,
                hold: w.hold,
                observed: value,
                elapsed_ms: elapsed as u16,
            });
            let hold = prior.is_some_and(|p| {
                let steady = value.abs_diff(p.start);
                let moving = value.abs_diff(p.pace);
                steady < moving || (steady == moving && p.hold)
            });
            let gain = (u64::from(value - self.start) * HORIZON + elapsed / 2) / elapsed;
            self.frozen = Some(Window {
                start: self.start,
                base: value,
                elapsed_ms: elapsed as u16,
                ahead_ms: HORIZON as u16,
                pace: (u64::from(value) + gain).min(100) as u8,
                hold,
                prior,
            });
            self.since = at;
            self.start = value;
        }
        // A 100% in-battle label is still not a verified final. Never predict
        // another interval at the upper limit.
        self.frozen.filter(|_| value < 100).map(|w| Window {
            ahead_ms: (HORIZON - (at - self.since)) as u16,
            ..w
        })
    }
}

// One heading in the lower right, one unambiguous counter beneath it.
// The ordinal is not stable across readings. The caption tracks must be.
fn locate(packet: Packet, labels: &[Label], delta: &Delta) -> Option<([usize; 3], [Track; 2], u8)> {
    let h = packet.size.height;
    let w = packet.size.width;
    let mut headings = labels.iter().enumerate().filter_map(|(i, b)| {
        let j = delta.previous_word(i)?;
        let a = &labels[j];
        (a.text.eq_ignore_ascii_case("overall")
            && b.text.eq_ignore_ascii_case("damage")
            && a.left * 3 >= 2 * w
            && a.top * 2 >= h
            && b.bottom * 10 < 9 * h)
            .then_some((j, i))
    });
    let (a, b) = headings.next()?;
    if headings.next().is_some() {
        return None;
    }
    let bottom = labels[a].bottom.max(labels[b].bottom);
    let mut nearby = labels.iter().enumerate().filter(|(_, l)| {
        l.top >= bottom
            && (l.top - bottom) * 10 <= h
            && l.left * 3 >= 2 * w
            && l.bottom * 10 <= 9 * h
            && l.text.contains('%')
    });
    let (i, label) = nearby.next()?;
    let center = label.left + label.right;
    if nearby.next().is_some() || center < 2 * labels[a].left || center > 2 * labels[b].right {
        return None;
    }
    let digits = label.text.strip_suffix('%')?;
    if !(1..=3).contains(&digits.len())
        || (digits.len() > 1 && digits.starts_with('0'))
        || !digits.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let value = digits.parse::<u8>().ok().filter(|n| *n <= 100)?;
    Some(([a, b, i], [delta.track(a)?, delta.track(b)?], value))
}

impl Watch {
    // A changed digit needs another frame. Only retain a pending comparison
    // while the same caption is still present in the running observation.
    pub(super) fn tracking(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn observe(
        &mut self,
        scene: Scene,
        words: &[u8],
        packet: Packet,
        labels: &[Label],
        delta: &Delta,
        clock: Phase,
    ) -> Option<Meter> {
        // A witnessed opening is necessary for a forecast. A late attachment
        // can still report a repeated current reading without inferred time.
        if scene != Scene::Battle
            || !matches!(clock, Phase::Battle | Phase::Invalid)
            || words.len() != 2
            || !words.iter().all(|&n| delta.repeated(usize::from(n - 1)))
        {
            self.0 = None;
            return None;
        }
        let Some((ids, caption, value)) = locate(packet, labels, delta) else {
            self.0 = None;
            return None;
        };
        if !delta.repeated(ids[2]) {
            // The first frame of a changed percentage is not a measurement.
            // Retain a possible comparison only over a short confirmation gap.
            return None;
        }
        let at = packet.captured as u64 / 10_000;
        let window = if clock == Phase::Battle {
            match &mut self.0 {
                Some(track) => track.observe(caption, at, value),
                None => {
                    self.0 = Some(Series::new(caption, at, value));
                    None
                }
            }
        } else {
            self.0 = None;
            None
        };
        Some(Meter {
            labels: ids.map(|i| (i + 1) as u8),
            sample: (caption, value),
            window,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: [Track; 2] = [(1, 2), (1, 3)];

    #[test]
    fn focused_read_needs_an_empty_area_below_one_current_caption() {
        let size = Geometry {
            width: 960,
            height: 540,
        };
        let word = |left, top, text: &str| Label {
            left,
            top,
            right: left + 35,
            bottom: top + 15,
            text: text.into(),
        };
        let mut labels = vec![
            word(400, 40, "Battle"),
            word(450, 40, "ends"),
            word(710, 356, "Overall"),
            word(758, 356, "Damage"),
        ];
        assert_eq!(empty_strip(size, &labels), Some((640, 371, 461)));
        assert!(empty_strip(
            Geometry {
                width: 882,
                height: 496
            },
            &labels
        )
        .is_some());
        assert!(empty_strip(
            Geometry {
                width: 800,
                height: 530
            },
            &labels
        )
        .is_none());
        for token in ["18%", "2", "%", "8O", "Damage"] {
            labels.push(word(745, 402, token));
            assert!(empty_strip(size, &labels).is_none());
            labels.pop();
        }
        labels.swap_remove(0);
        assert!(empty_strip(size, &labels).is_none());
    }

    #[test]
    fn compare_frozen_choices_then_change_only_the_next_forecast() {
        let mut series = Series::new(KEY, 0, 10);
        for sec in 1..5 {
            assert!(series.observe(KEY, sec * 1000, 11).is_none());
        }
        let w = series.observe(KEY, 5000, 20).unwrap();
        assert_eq!((w.start, w.base, w.pace, w.hold), (10, 20, 30, false));
        assert!(w.prior.is_none());
        for sec in 6..10 {
            let frozen = series.observe(KEY, sec * 1000, 21).unwrap();
            assert_eq!(frozen.pace, 30);
            assert_eq!(frozen.ahead_ms as u64, 10000 - sec * 1000);
        }
        let w = series.observe(KEY, 10000, 22).unwrap();
        let scored = w.prior.unwrap();
        assert_eq!((scored.start, scored.pace, scored.observed), (20, 30, 22));
        assert_eq!((w.hold, w.base, w.pace), (true, 22, 24));
        for sec in 11..15 {
            series.observe(KEY, sec * 1000, 23);
        }
        let next = series.observe(KEY, 15000, 24).unwrap();
        assert!(next.prior.unwrap().hold);
        assert!(!next.hold);
        assert_eq!(next.pace, 26);
    }

    #[test]
    fn no_backfill_on_a_gap_regression_overshoot_or_caption_change() {
        for (at, value, track) in [
            (5000, 31, KEY),
            (6301, 31, KEY),
            (5500, 19, KEY),
            (5500, 30, [(3, 2), (3, 3)]),
            (5500, 100, KEY),
        ] {
            let mut s = Series::new(KEY, 0, 10);
            for sec in 1..=4 {
                s.observe(KEY, sec * 1000, 15);
            }
            assert!(s.observe(KEY, 5000, 20).is_some());
            assert!(s.observe(track, at, value).is_none());
        }
        let mut s = Series::new(KEY, 0, 60);
        for t in (1000..=4000).step_by(1000) {
            s.observe(KEY, t, 70);
        }
        let f = s.observe(KEY, 5200, 95).unwrap();
        assert_eq!(f.pace, 100);
        for t in (6200..=10200).step_by(1000).take(4) {
            s.observe(KEY, t, 97);
        }
        s.observe(KEY, 9800, 98);
        assert!(s.observe(KEY, 10900, 99).is_none());
    }
}
