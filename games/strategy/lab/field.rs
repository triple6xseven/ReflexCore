//! Single-use GX1 sensor. This process has no access to the emulator or the pointer.
//! The inherited pipes carry normalized frames in and numeric observations out.
//! Only the signed owner consumes local pixel geometry. Studio gets a coarse diagram.
#![allow(dead_code)]
#[allow(unused_imports)]
#[path = "../lib.rs"]
mod strategy;
// Re-measure legal-looking ground in this private adapter. Do not reverse-map
// the public observer's deliberately lossy diagram to mouse coordinates.
#[path = "../silhouette.rs"]
mod boundary;
use std::io::{self, Read, Write};
use std::time::Instant;
use strategy::{sensor::Source, Observer};

const W: usize = 960;
const H: usize = 540;
const BYTES: usize = W * H * 4;
type Pixel = [u8; 3];
type Thumb = [Pixel; 64];

fn pixel(frame: &[u8], x: usize, y: usize) -> Pixel {
    let a = 4 * (y * W + x);
    [frame[a], frame[a + 1], frame[a + 2]]
}

fn difference(a: Pixel, b: Pixel) -> u32 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(y)))
        .sum()
}

// Measure an interior patch. Badges, hotkeys and selection borders do not
// belong to a portrait. Sample both channels of a horizontal two-pixel box.
fn thumb(frame: &[u8], x: usize, y: usize, width: usize, height: usize) -> Thumb {
    std::array::from_fn(|i| {
        let u = x + (18 + i % 8 * 9) * width / 100;
        let v = y + (19 + i / 8 * 9) * height / 100;
        let a = pixel(frame, u, v);
        let b = pixel(frame, u + 1, v);
        std::array::from_fn(|k| a[k] / 2 + b[k] / 2)
    })
}

fn distance(a: &Thumb, b: &Thumb) -> u32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| difference(*x, *y).min(260))
        .sum::<u32>()
        / 64
}

#[derive(Default, Debug, Clone, Copy)]
struct Card {
    x: usize,
    bottom: usize,
    width: usize,
    error: u32,
    gap: u32,
}

impl Card {
    fn valid(self) -> bool {
        self.x > 0 && self.error < 128 && self.gap >= 12
    }

    fn header(self) -> [usize; 4] {
        let x = self.x.saturating_sub(self.width / 2);
        let y = self
            .bottom
            .saturating_sub(self.width * 14 / 10 + 5)
            .max(433);
        [
            x,
            y,
            self.width.min(960 - x),
            (self.bottom - self.width * 68 / 100).saturating_sub(y),
        ]
    }
}

// Fit the live lead portrait by size and location, then require separation
// from other cards. The first card need not have the same ordinal in battle.
fn locate(px: &[u8], template: &Thumb, pitch: usize, locked: Option<Card>) -> Card {
    let mut best = [Card {
        error: u32::MAX,
        ..Default::default()
    }; W];
    let (a, b) = locked.map_or((18, 941), |c| (c.x.saturating_sub(7), (c.x + 8).min(941)));
    let (lo, hi) = if let Some(c) = locked {
        (c.width.saturating_sub(5), (c.width + 6).min(86))
    } else if (30..=87).contains(&pitch) {
        (pitch.saturating_sub(9).max(25), (pitch + 4).min(86))
    } else {
        (28, 78)
    };
    for width in (lo..=hi).step_by(if pitch == 0 && locked.is_none() { 5 } else { 3 }) {
        for x in (a.max(width / 2 + 1)..b.min(W - width / 2 - 2)).step_by(2) {
            for bottom in (522..=536).step_by(3) {
                for height in [width, width * 9 / 10, width * 11 / 10] {
                    let p = thumb(px, x - width / 2, bottom - height, width, height);
                    let error = distance(&p, template);
                    if error < best[x].error {
                        best[x] = Card {
                            x,
                            bottom,
                            width,
                            error,
                            gap: 0,
                        };
                    }
                }
            }
        }
    }
    let mut card = *best.iter().min_by_key(|c| c.error).unwrap();
    if card.x == 0 {
        return Card::default();
    }
    card.gap = best
        .iter()
        .filter(|c| c.x.abs_diff(card.x) > card.width * 2 / 3)
        .map(|c| c.error)
        .min()
        .unwrap_or(255)
        .min(255)
        .saturating_sub(card.error);
    card
}

fn zone(x: u16, y: u16) -> usize {
    let dx = i32::from(x) - 480;
    let dy = (i32::from(y) - 252) * 4 / 3;
    if dx.abs() > dy.abs() * 2 {
        if dx > 0 {
            1
        } else {
            5
        }
    } else if dy.abs() > dx.abs() * 2 {
        if dy > 0 {
            3
        } else {
            7
        }
    } else {
        match (dx > 0, dy > 0) {
            (true, true) => 2,
            (false, true) => 4,
            (false, false) => 6,
            _ => 8,
        }
    }
}

fn sector_gap(a: usize, b: usize) -> usize {
    a.abs_diff(b).min(8 - a.abs_diff(b))
}

fn adjacent(a: &strategy::Site, b: &strategy::Site) -> bool {
    a[0].abs_diff(b[0]) <= 9
        && a[1].abs_diff(b[1]) <= 9
        && a[2].abs_diff(b[2]) <= 11
        && a[3].abs_diff(b[3]) <= 11
}

fn put(row: &mut [u32; 16], x: u16, y: u16) {
    if (100..850).contains(&x) && (40..440).contains(&y) {
        row[usize::from((y - 40) / 25)] |= 1 << ((x - 100) / 25);
    }
}

#[derive(Clone, Debug)]
struct Entry {
    point: strategy::Site,
    sector: usize,
    units: u16,
}

// The observer chooses a split and relative bearings. For each bearing,
// independently require a stable outer support, a clear landing patch and
// separation from the other fronts. No hardcoded village coordinates.
fn assign(
    sites: &[strategy::Site],
    prior: &[strategy::Site],
    cap: &strategy::outlook::Capacity,
) -> Option<Vec<Entry>> {
    let mut result: Vec<Entry> = Vec::new();
    for (&bearing, &units) in cap.bearings.iter().zip(&cap.groups) {
        if units == 0 {
            continue;
        }
        if !(1..=8).contains(&bearing) {
            return None;
        }
        let sector = usize::from(bearing);
        let point = sites
            .iter()
            .filter(|p| {
                (195..=765).contains(&p[0])
                    && (58..=422).contains(&p[1])
                    && p[4] >= 95
                    && p[5] >= 15
                    && prior.iter().any(|q| adjacent(q, p))
                    && sector_gap(zone(p[0], p[1]), sector) <= 1
                    && result
                        .iter()
                        .all(|e| e.point[0].abs_diff(p[0]) + e.point[1].abs_diff(p[1]) >= 60)
            })
            .min_by_key(|p| {
                let mismatch = sector_gap(zone(p[0], p[1]), sector);
                let range = p[0].abs_diff(480) + p[1].abs_diff(252) * 4 / 3;
                (mismatch, range.saturating_sub(2 * p[5] + p[4]))
            })?;
        result.push(Entry {
            point: *point,
            sector,
            units,
        });
    }
    if result.is_empty() || result.iter().map(|e| e.units).sum::<u16>() + cap.held != cap.count {
        return None;
    }
    result.sort_by_key(|e| std::cmp::Reverse(e.units));
    Some(result)
}

fn diagram(
    e: &strategy::Evidence,
    rim: [u32; 16],
    sites: &[strategy::Site],
    entries: &[Entry],
) -> [[u32; 5]; 16] {
    let mut selected = [0; 16];
    let mut possible = [0; 16];
    for p in sites {
        put(&mut possible, p[0], p[1]);
    }
    for entry in entries {
        put(&mut selected, entry.point[0], entry.point[1]);
    }
    let overlay = e.overlay();
    std::array::from_fn(|i| [i as u32, rim[i], overlay[i][0], possible[i], selected[i]])
}

// Measure a white selection stroke independently of the count ink. Adjacent
// cards and the top of the hotkey strip are outside this search band.
fn selection(px: &[u8], c: Card) -> usize {
    let n = c.width * 2 / 3;
    if n < 12 || c.x < n / 2 || c.x + n / 2 >= W {
        return 0;
    }
    let lower = c.bottom.saturating_sub(c.width * 8 / 10).min(507);
    let upper = c.bottom.saturating_sub(c.width * 16 / 10 + 6).max(423);
    (upper..lower)
        .map(|y| {
            (c.x - n / 2..c.x + n / 2)
                .filter(|&x| pixel(px, x, y).iter().all(|&b| b > 198))
                .count()
                * 100
                / n
        })
        .max()
        .unwrap_or(0)
}

// Compare registration and movement in a wedge just inside each confirmed
// approach. Large changes can include troops, effects or lost structures.
// These measurements never assert damage or identify an individual target.
fn pressure(reference: &[u8], px: &[u8], s: &strategy::Site) -> u32 {
    let cx = (usize::from(s[2]) * 3 + 480) / 4;
    let cy = (usize::from(s[3]) * 3 + 252) / 4;
    let mut n = 0;
    for y in (cy - 38..=cy + 38).step_by(3) {
        for x in (cx - 46..=cx + 46).step_by(3) {
            let a = pixel(reference, x, y);
            let d = difference(a, pixel(px, x, y));
            if d > 135 {
                n += 1;
            }
        }
    }
    n
}

fn json_frame(seq: u64, c: Card, pitch: usize, edge: usize, n: usize, stroke: usize) -> String {
    format!(
        r#""seq":{seq},"x":{},"y":{},"width":{},"header":{:?},"fit":{},"gap":{},"card":{},"pitch":{pitch},"edge":{edge},"points":{n},"stroke":{stroke}"#,
        c.x,
        c.bottom.saturating_sub(c.width / 2),
        c.width,
        c.header(),
        c.error,
        c.gap,
        c.valid()
    )
}

#[derive(Default)]
struct Survey {
    model: Observer,
    last_sites: Vec<strategy::Site>,
    original: Option<Thumb>,
    sealed: Option<(Card, Vec<Entry>, Vec<u8>)>,
    last_seq: u64,
    tick: u64,
    stock: u16,
}
impl Survey {
    fn sample(&mut self, step: u32, source: Source, stock: u16, px: &[u8]) -> Option<String> {
        if px.len() != BYTES
            || source.seq <= self.last_seq
            || source.stamp <= self.tick
            || source.age > 500_000
            || !(2..=60).contains(&stock)
        {
            return None;
        }
        self.last_seq = source.seq;
        self.tick = source.stamp;
        let seq = source.seq;
        if step == 0 {
            if self.original.is_some() {
                return None;
            }
            self.original = Some(thumb(px, 426, 160, 63, 64));
            self.stock = stock;
            return Some(format!(r#"{{"seq":{seq},"stock":{stock}}}"#));
        }
        let t = self.original.as_ref()?;
        if stock != self.stock {
            return None;
        }
        if let Some((c, entries, anchor)) = &self.sealed {
            if step != 3 {
                return None;
            }
            let live = locate(px, t, c.width, Some(*c));
            let stroke = selection(px, *c).max(selection(px, live));
            let shifts: Vec<_> = entries
                .iter()
                .map(|e| pressure(anchor, px, &e.point))
                .collect();
            let base = json_frame(seq, live, c.width, 0, 0, stroke);
            return Some(format!(r#"{{{base},"change":{shifts:?}}}"#));
        }
        if !matches!(step, 1 | 2) {
            return None;
        }
        let start = Instant::now();
        let ruler = source.read_bar(px);
        let pitch = ruler
            .as_ref()
            .map_or(0, |r| (usize::from(r.step_tenths) + 5) / 10);
        let card = locate(px, t, pitch, None);
        let mut rim = [0; 16];
        let (sites, _, edge, _) = boundary::entries(px, &mut rim);
        let base = json_frame(seq, card, pitch, edge, sites.len(), selection(px, card));
        let near_rail = |r: &strategy::ruler::Ruler| {
            r.rails.iter().any(|&x| {
                let d = usize::from(x).abs_diff(card.x);
                d.abs_diff(pitch / 2) <= (pitch / 6).max(5)
            })
        };
        let (e, forecast) = self.model.forecast(source, px, |e| {
            (card.valid() && e.bar.as_ref().is_some_and(near_rail)).then_some(stock)
        })?;
        let prior = std::mem::replace(&mut self.last_sites, sites);
        let options = forecast.as_ref().and_then(|f| f.capacity.as_ref());
        let Some((cap, entries)) =
            options.and_then(|cap| assign(&self.last_sites, &prior, cap).map(|e| (cap, e)))
        else {
            return Some(format!(
                r#"{{{base},"tracked":{},"estimates":{},"compared":{},"capacity":{}}}"#,
                e.tracked,
                e.estimates(),
                e.compared(),
                options.is_some()
            ));
        };
        let routes: Vec<_> = entries
            .iter()
            .map(|p| [p.point[0], p.point[1], p.units])
            .collect();
        let map = diagram(&e, rim, &self.last_sites, &entries);
        let us = start.elapsed().as_micros().max(1);
        if us + u128::from(source.age) > 500_000 || e.compared() == 0 {
            return None;
        }
        if step == 2 {
            self.sealed = Some((card, entries, px.to_vec()));
        }
        Some(format!(
            r#"{{{base},"plan":{routes:?},"reserve":{},"compared":{},"us":{us},"map":{map:?}}}"#,
            cap.held,
            e.compared()
        ))
    }
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut survey = Survey::default();
    let mut frame = vec![0u8; BYTES];
    for _ in 0..1800 {
        let mut h = [0; 28];
        if input.read(&mut h[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut h[1..])?;
        let word = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        let source = Source {
            w: W,
            h: H,
            epoch: 1,
            seq: u64::from_le_bytes(h[4..12].try_into().unwrap()),
            stamp: u64::from_le_bytes(h[12..20].try_into().unwrap()),
            age: u64::from(word(20)),
        };
        let count = u16::try_from(word(24)).map_err(|_| io::ErrorKind::InvalidInput)?;
        input.read_exact(&mut frame)?;
        let reply = survey
            .sample(word(0), source, count, &frame)
            .ok_or(io::ErrorKind::InvalidData)?;
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Err(io::ErrorKind::InvalidData.into())
}
