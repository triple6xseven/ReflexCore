//! Single-use GX1 sensor. This process has no access to the emulator or the pointer.
//! The inherited pipes carry normalized frames in and numeric observations out.
//! Only the signed owner consumes local pixel geometry. Studio gets a coarse diagram.
#![allow(dead_code)]
#[allow(unused_imports)]
#[path = "../lib.rs"]
mod strategy;
// Experimental uses the same silhouette algorithm with a local floor mask.
// Never reverse-map the public observer's lossy diagram to mouse coordinates.
mod assault;
#[path = "../silhouette.rs"]
mod boundary;
mod line;
mod wing;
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
        (c.width.saturating_sub(5).max(25), (c.width + 6).min(86))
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

fn adjacent(a: &strategy::Site, b: &strategy::Site) -> bool {
    a[0].abs_diff(b[0]) <= 9
        && a[1].abs_diff(b[1]) <= 9
        && a[2].abs_diff(b[2]) <= 11
        && a[3].abs_diff(b[3]) <= 11
}

fn map_cell(x: u16, y: u16) -> Option<[u16; 2]> {
    ((100..850).contains(&x) && (40..440).contains(&y)).then(|| [(x - 100) / 25, (y - 40) / 25])
}

fn put(row: &mut [u32; 16], x: u16, y: u16) {
    if let Some([col, line]) = map_cell(x, y) {
        row[usize::from(line)] |= 1 << col;
    }
}

#[derive(Clone, Debug)]
struct Entry {
    point: strategy::Site,
    units: u16,
}

// Both the plan and the current frame must independently contain the
// same measured approach. Never substitute a neighbor based on bearing.
// The forecast may hold units for comparing later options. A live attack
// commits all of them now, using only entries already verified below.
fn commit_opening(entries: &mut [Entry], held: u16, stock: u16) -> Option<()> {
    if entries.is_empty() || entries.iter().map(|e| e.units).sum::<u16>() + held != stock {
        return None;
    }
    for _ in 0..held {
        entries.iter_mut().min_by_key(|e| e.units)?.units += 1;
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.units));
    Some(())
}

#[test]
fn fallback_commits_the_full_stack_without_new_points() {
    let a = Entry {
        point: [232, 221, 268, 221, 98, 19],
        units: 6,
    };
    let mut one = [a.clone()];
    commit_opening(&mut one, 2, 8).unwrap();
    assert_eq!(one[0].units, 8);
    let mut pair = [
        a,
        Entry {
            point: [350, 217, 380, 221, 98, 19],
            units: 1,
        },
    ];
    commit_opening(&mut pair, 1, 8).unwrap();
    assert_eq!(pair.map(|e| e.units), [6, 2]);
    assert!(commit_opening(&mut one, 1, 8).is_none());
    assert!(commit_opening(&mut [], 8, 8).is_none());
}

fn assign(
    sites: &[strategy::Site],
    prior: &[strategy::Site],
    evidence: &strategy::Evidence,
    cap: &strategy::outlook::Capacity,
) -> Option<Vec<Entry>> {
    let mut result: Vec<Entry> = Vec::new();
    for (group, &units) in cap.groups.iter().enumerate() {
        if units == 0 {
            continue;
        }
        let point = sites
            .iter()
            .find(|p| cap.matches_site(evidence, group, p))?;
        if !line::valid(point, prior)
            || result
                .iter()
                .any(|e| e.point[0].abs_diff(point[0]) + e.point[1].abs_diff(point[1]) < 60)
        {
            return None;
        }
        result.push(Entry {
            point: *point,
            units,
        });
    }
    commit_opening(&mut result, cap.held, cap.count)?;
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
    let lower = c.bottom.saturating_sub(c.width * 8 / 10).min(507);
    let upper = c.bottom.saturating_sub(c.width * 16 / 10 + 6).max(423);
    selection_band(px, c, upper, lower)
}

fn selection_band(px: &[u8], c: Card, upper: usize, lower: usize) -> usize {
    let n = c.width * 2 / 3;
    if n < 12 || c.x < n / 2 || c.x + n / 2 >= W {
        return 0;
    }
    (upper..lower.min(H))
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

// A small selected card can have a legible multiplier but an ambiguous
// last digit. Register its white top and side rails before comparing ink.
// The badge stays in the worker. A transition is not a numeric reading.
#[derive(Clone, Copy)]
struct Badge {
    left: usize,
    top: usize,
    right: usize,
    rows: [u64; 22],
}
impl Badge {
    fn read(px: &[u8], c: Card) -> Option<Self> {
        if px.len() != BYTES || c.width < 25 || c.width > 86 || c.x < c.width || c.x >= W - c.width
        {
            return None;
        }
        let white = |x, y, cut| pixel(px, x, y).into_iter().all(|v| v >= cut);
        let half = c.width / 3;
        let y0 = c.bottom.saturating_sub(c.width * 16 / 10 + 6).max(423);
        let y1 = c.bottom.saturating_sub(c.width * 8 / 10).min(507);
        let top = (y0..y1).rev().find(|&y| {
            (c.x - half..c.x + half)
                .filter(|&x| white(x, y, 195))
                .count()
                * 5
                >= half * 9
        })?;
        // The left rail may end at the portrait. Sample just the label band
        // and look from outside in so the stem of a 1 cannot become a rail.
        let rail = |x| (3..11).filter(|dy| white(x, top + dy, 190)).count() >= 7;
        let left = (c.x - c.width * 3 / 4..c.x - c.width / 4).find(|&x| rail(x))?;
        let mut right = (c.x + c.width / 4..=c.x + c.width * 3 / 4)
            .rev()
            .find(|&x| rail(x))?;
        while right > c.x + c.width / 4 && rail(right - 1) {
            right -= 1;
        }
        let width = right - left;
        if width.abs_diff(c.width) > c.width / 4 || !(25..=92).contains(&width) {
            return None;
        }
        // Exclude the portrait, rails and the antialiased edge by the corner.
        let mut rows = [0u64; 22];
        let h = (width / 5 + 2).min(rows.len());
        let w = (width * 3 / 5).min(63);
        for (dy, row) in rows.iter_mut().take(h).enumerate() {
            for dx in 0..w {
                if white(right - 3 - dx, top + 1 + dy, 166) {
                    *row |= 1 << dx;
                }
            }
        }
        let bits: usize = rows.iter().map(|v| v.count_ones() as usize).sum();
        let occupied = rows.iter().fold(0, |v, row| v | row);
        if bits < h * 2
            || bits > h * w * 3 / 4
            || occupied.count_ones() < (h * 2 / 3) as u32
            || occupied.trailing_zeros() > (w / 4) as u32
        {
            return None;
        }
        Some(Self {
            left,
            right,
            top,
            rows,
        })
    }

    fn difference(&self, other: &Self) -> Option<u32> {
        if (self.left, self.right, self.top) != (other.left, other.right, other.top) {
            return None;
        }
        let mut changed = 0;
        let mut affected_rows = 0;
        // Only the rightmost digit region counts as evidence of spending.
        let mask = (1u64 << ((self.right - self.left) / 4)) - 1;
        for (a, b) in self.rows.iter().zip(other.rows) {
            let flip = (a ^ b) & mask;
            changed += flip.count_ones();
            affected_rows += u32::from(flip > 0);
        }
        Some(if changed > 1 && affected_rows < 2 {
            2
        } else {
            changed
        })
    }
}

#[derive(Default)]
struct StockEffect {
    before: Option<Badge>,
    candidate: Option<Badge>,
    repeats: u8,
}

impl StockEffect {
    fn observe(&mut self, mark: Option<Badge>, arm: bool) -> i32 {
        if arm {
            self.before = mark;
            self.candidate = None;
            self.repeats = 0;
        }
        let Some(delta) = self.before.zip(mark).and_then(|(a, b)| a.difference(&b)) else {
            self.candidate = None;
            self.repeats = 0;
            return -1;
        };
        if delta < 5 {
            self.candidate = None;
            self.repeats = 0;
            return 0;
        }
        let same = self
            .candidate
            .zip(mark)
            .and_then(|(a, b)| a.difference(&b))
            .is_some_and(|n| n <= 1);
        self.repeats = if same {
            self.repeats.saturating_add(1)
        } else {
            1
        };
        self.candidate = mark;
        i32::from(self.repeats)
    }
}

#[test]
fn label_changes_require_fresh_stable_ink_in_the_same_frame_of_the_card() {
    let a = Badge {
        left: 10,
        right: 50,
        top: 460,
        rows: [0b1111000; 22],
    };
    let mut b = a;
    b.rows[3] = 0b110001;
    b.rows[4] = 0b101;
    let mut watch = StockEffect::default();
    assert_eq!(watch.observe(Some(a), true), 0);
    assert_eq!(watch.observe(Some(a), false), 0);
    assert_eq!(watch.observe(Some(b), false), 1);
    assert_eq!(watch.observe(Some(Badge { top: 461, ..b }), false), -1);
    assert_eq!(watch.observe(Some(b), false), 1);
    assert_eq!(watch.observe(None, false), -1);
    for i in 1..=3 {
        assert_eq!(watch.observe(Some(b), false), i);
    }
    assert_eq!(watch.observe(Some(b), true), 0);
    assert_eq!(watch.observe(Some(b), false), 0);
}

// Count changes between consecutive observations near the inside of a
// measured approach. An animation, a moving unit or a building disappearing
// may all contribute. A static difference must not look like lasting motion.
const PATCH_WIDTH: usize = 31;
const PATCH_HEIGHT: usize = 26;
type Patch = [Pixel; PATCH_WIDTH * PATCH_HEIGHT];

struct Motion {
    x: usize,
    y: usize,
    previous: Patch,
}

impl Motion {
    fn new(frame: &[u8], s: &strategy::Site) -> Self {
        let x = (usize::from(s[2]) * 3 + 480) / 4 - 46;
        let y = (usize::from(s[3]) * 3 + 252) / 4 - 38;
        let previous = std::array::from_fn(|i| {
            pixel(frame, x + (i % PATCH_WIDTH) * 3, y + (i / PATCH_WIDTH) * 3)
        });
        Self { x, y, previous }
    }

    fn observe(&mut self, frame: &[u8]) -> u32 {
        let mut changes = 0;
        for (i, p) in self.previous.iter_mut().enumerate() {
            let at = pixel(
                frame,
                self.x + (i % PATCH_WIDTH) * 3,
                self.y + (i / PATCH_WIDTH) * 3,
            );
            changes += u32::from(difference(*p, at) > 135);
            *p = at;
        }
        changes
    }
}

#[cfg(test)]
#[test]
fn a_stopped_change_does_not_keep_attracting_the_reserve() {
    let mut px = vec![0; BYTES];
    let mut west = Motion::new(&px, &[199, 200, 235, 200, 97, 19]);
    let mut east = Motion::new(&px, &[761, 200, 725, 200, 98, 19]);
    let i = 4 * (west.y * W + west.x);
    px[i..i + 3].fill(200);
    assert_eq!(west.observe(&px), 1);
    assert_eq!(east.observe(&px), 0);
    assert_eq!(west.observe(&px), 0);
    px[i..i + 3].fill(190);
    assert_eq!(west.observe(&px), 0);
    px[i..i + 3].fill(0);
    assert_eq!(west.observe(&px), 1);
    assert!(std::mem::size_of::<Motion>() * 3 < 8192);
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

// A field opened by the operator has no army-panel portrait. Derive a
// reference from the first complete, blue troop cell. Do not select a
// later card when the left edge, card spacing or header is ambiguous.
fn first_troop(px: &[u8], ruler: &strategy::ruler::Ruler) -> Option<Card> {
    let rails = &ruler.rails;
    let pitch = (usize::from(ruler.step_tenths) + 5) / 10;
    if px.len() != BYTES || rails.len() < 5 || !(30..=87).contains(&pitch) {
        return None;
    }
    if let Some(front) = wing::wide_lead(px, ruler) {
        return Some(front);
    }
    let left = usize::from(rails[0]);
    let right = usize::from(rails[1]);
    let width = right.checked_sub(left)?;
    if !(29..=86).contains(&width)
        || left < 40
        || right > 440
        || width.abs_diff(pitch) > pitch / 6 + 1
        || usize::from(rails[2]).abs_diff(right).abs_diff(pitch) > pitch / 5 + 2
    {
        return None;
    }
    let bottom = 534;
    if !troop_header(px, left, width, bottom) {
        return None;
    }
    Some(Card {
        x: (left + right) / 2,
        bottom,
        width,
        error: 0,
        gap: 255,
    })
}

// The campaign strip can contain a single troop followed by empty slots.
// Use the same header test as the full ruler without assuming any neighbors.
fn troop_header(px: &[u8], left: usize, width: usize, bottom: usize) -> bool {
    // Use the unlettered side of the header, never the action key below it.
    let top = bottom - width * 5 / 4;
    let blue = (top.saturating_sub(6)..=top + 8)
        .filter(|&y| {
            let span = width / 3;
            let n = (left + 4..left + 4 + span)
                .filter(|&x| {
                    let [b, g, r] = pixel(px, x, y);
                    b > 110 && b.saturating_sub(r) >= 38 && g.saturating_sub(r) >= 18
                })
                .count();
            n * 4 >= span * 3
        })
        .count();
    blue >= 3
}

// Bind both the identity and the inventory read to two independent frames,
// before any selection. Sample the interior so a selection frame is ignored.
fn field_portrait(px: &[u8], c: Card) -> Thumb {
    let size = c.width - 2;
    thumb(px, c.x - size / 2, c.bottom - size, size, size)
}

#[test]
fn open_field_requires_the_first_complete_troop_cell() {
    let mut px = vec![0; BYTES];
    let mut r = strategy::ruler::Ruler {
        step_tenths: 445,
        intervals: 5,
        matched: 5,
        height: 52,
        rails: vec![160, 202, 246, 290, 334, 378],
    };
    assert!(first_troop(&px, &r).is_none());
    for x in 164..180 {
        for y in 483..492 {
            let offset = 4 * (y * W + x);
            px[offset..offset + 3].copy_from_slice(&[200, 145, 71]);
        }
    }
    assert_eq!(first_troop(&px, &r).unwrap().x, 181);
    r.rails[0] += 18;
    assert!(first_troop(&px, &r).is_none());
    r.rails.remove(0);
    assert!(first_troop(&px, &r).is_none());
}

type Ends = Option<[[u16; 2]; 2]>;

// A vote is one independently ranked main entry, never another order.
// Keep only a handful of sites from the current view. An old coordinate
// cannot be dispatched, even if it won every previous comparison.
#[derive(Default)]
struct EntryReview {
    recent: std::collections::VecDeque<(strategy::Site, Ends)>,
    last: u64,
    heroes: bool,
}

impl EntryReview {
    fn matches(latest: &(strategy::Site, Ends), site: &strategy::Site, ends: Ends) -> bool {
        adjacent(&latest.0, site)
            && match (latest.1, ends) {
                (None, None) => true,
                (Some(a), Some(b)) => a
                    .iter()
                    .flatten()
                    .zip(b.iter().flatten())
                    .all(|(p, q)| p.abs_diff(*q) <= 12),
                _ => false,
            }
    }
    fn observe(&mut self, now: u64, site: strategy::Site, heroes: bool, ends: Ends) -> [usize; 2] {
        if !(1..=8_000_000).contains(&now.saturating_sub(self.last)) {
            self.recent.clear();
        }
        self.last = now;
        self.heroes = heroes;
        if self.recent.len() == 6 {
            self.recent.pop_front();
        }
        self.recent.push_back((site, ends));
        let same = self
            .recent
            .iter()
            .filter(|p| Self::matches(p, &site, ends))
            .count();
        [same, self.recent.len()]
    }

    fn confirms(&self, now: u64, site: &strategy::Site, heroes: bool, ends: Ends) -> bool {
        (1..=8_000_000).contains(&now.saturating_sub(self.last))
            && (!self.heroes || heroes)
            && self
                .recent
                .back()
                .is_some_and(|p| Self::matches(p, site, ends))
    }
}

#[test]
fn fresh_entry_has_to_win_again_before_sealing() {
    let a = [232, 221, 268, 221, 98, 19];
    let b = [481, 240, 450, 241, 97, 20];
    let mut review = EntryReview::default();
    for i in 1..=7 {
        review.observe(i * 2_000_000, a, true, None);
    }
    assert_eq!(review.observe(16_000_000, b, true, None), [1, 6]);
    assert!(!review.confirms(17_000_000, &a, true, None));
    assert!(!review.confirms(17_000_000, &b, false, None));
    assert!(review.confirms(17_000_000, &b, true, None));
    assert!(!review.confirms(25_000_000, &b, true, None));
    assert_eq!(review.observe(25_000_000, a, false, None), [1, 1]);
    let span = Some([[201, 210], [253, 182]]);
    assert!(!review.confirms(26_000_000, &a, true, span));
    assert_eq!(review.observe(26_000_000, a, true, span), [1, 2]);
    assert!(!review.confirms(27_000_000, &a, true, Some([[218, 210], [253, 182]])));
    assert!(review.confirms(27_000_000, &a, true, span));
}

#[derive(Default)]
struct Survey {
    front: Option<assault::Front>,
    review: EntryReview,
    pending: Option<(Card, Thumb, bool)>,
    solo: Option<Card>,
    roster: Option<u8>,
    history: String,
    last_deck: wing::Deck,
    last_radius: Option<u16>,
    deck: wing::Deck,
    advance: Option<wing::Advance>,
    model: Observer,
    last_sites: Vec<strategy::Site>,
    older_sites: Vec<strategy::Site>,
    original: Option<Thumb>,
    sealed: Option<(Card, Vec<Motion>)>,
    effect: StockEffect,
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
            || (if matches!(step, 24 | 25 | 27..=33) {
                stock > 60
            } else if step == 5 {
                stock != 0
            } else {
                !(2..=60).contains(&stock)
            })
        {
            return None;
        }
        self.last_seq = source.seq;
        self.tick = source.stamp;
        let seq = source.seq;
        if matches!(step, 24 | 25) {
            if self.sealed.is_some() || self.original.is_some() {
                return None;
            }
            let (opening, front) = assault::read(source, px, stock, (step - 23) as u8);
            self.front = Some(front);
            return Some(opening);
        }
        if (27..=33).contains(&step) {
            return self.front.as_mut()?.observe(seq, (step - 27) as usize, px);
        }
        if self.front.is_some() {
            return None;
        }
        if matches!(step, 5 | 6) {
            if self.original.is_some() {
                return None;
            }
            // Strong dotted outlines can also pass a plain rail count.
            // Classify the empty slots before trying a multi-card ruler.
            if assault::home_controls(px) {
                self.pending = None;
                return Some(format!(r#"{{"seq":{seq},"card":false}}"#));
            }
            let cell = assault::single_troop(px);
            let single = cell.is_some();
            let Some(card) = cell.or_else(|| source.read_bar(px).and_then(|r| first_troop(px, &r)))
            else {
                self.pending = None;
                return Some(format!(r#"{{"seq":{seq},"card":false}}"#));
            };
            let portrait = field_portrait(px, card);
            if step == 5 {
                self.pending = Some((card, portrait, single));
            } else {
                let (previous, reference, was_single) = self.pending.take()?;
                if single != was_single
                    || previous.x.abs_diff(card.x) > 2
                    || previous.width.abs_diff(card.width) > 3
                    || distance(&reference, &portrait) > 25
                {
                    return Some(format!(r#"{{"seq":{seq},"card":false}}"#));
                }
                self.solo = single.then_some(card);
                self.original = Some(portrait);
                self.stock = stock;
            }
            let base = json_frame(seq, card, card.width, 0, 0, selection(px, card));
            return Some(format!(r#"{{{base}}}"#));
        }
        if step == 0 {
            if self.original.is_some() || self.pending.is_some() {
                return None;
            }
            let mixed = wing::wide_roster(px);
            if mixed && stock != 8 {
                return None;
            }
            // For a wide army, allow the live bar to look for one boost
            // anywhere after the heroes. The panel only confirms troops.
            self.roster = Some(if mixed { 15 } else { wing::roster(px) });
            self.original = Some(thumb(px, if mixed { 564 } else { 426 }, 160, 63, 64));
            self.stock = stock;
            return Some(format!(
                r#"{{"seq":{seq},"stock":{stock},"mixed":{mixed}}}"#
            ));
        }
        let t = self.original.as_ref()?;
        if stock != self.stock {
            return None;
        }
        if let Some((c, windows)) = &mut self.sealed {
            if step == 26 {
                return Some(self.deck.siege(seq, px));
            }
            if (wing::FIRST..=23).contains(&step) {
                // Keep the battlefield and card on the same capture. A long
                // selection wait must not freeze the activity map.
                let advance = self.advance.as_mut()?;
                advance.observe(px, source.stamp);
                if step == wing::VANGUARD {
                    return Some(self.deck.vanguard(seq, px, advance));
                }
                if step == 23 {
                    return Some(self.deck.watch(seq, px, advance));
                }
                if step >= 20 {
                    return Some(self.deck.hero(seq, px, advance, (step - 19) as usize));
                }
                self.deck.maintain_bars(px, advance);
                // Modes 13..19 read the cleanup portrait and the field on
                // one capture. Step 9 still checks the count after the order.
                if step >= wing::FINISH {
                    let path = advance.cleanup(step - wing::FINISH)?;
                    return self.deck.measure(seq, 9, px, Some(path));
                }
                return self.deck.measure(seq, step, px, None);
            }
            if !matches!(step, 3 | 4) {
                return None;
            }
            let live = if self.solo.is_some() && distance(&field_portrait(px, *c), t) <= 25 {
                *c
            } else {
                locate(px, t, c.width, Some(*c))
            };
            let stroke = selection(px, *c).max(selection(px, live));
            let shifts: Vec<_> = windows.iter_mut().map(|w| w.observe(px)).collect();
            let front = self
                .advance
                .as_mut()
                .map_or([0; 6], |a| a.observe(px, source.stamp));
            let screened = self.advance.as_ref().map_or(0, |a| a.screened);
            let lanes = self.advance.as_ref().map_or([[0; 6]; 3], |a| a.lanes());
            let alternate = self.advance.as_ref().map_or(0, |a| a.alternate(front[0]));
            let heal = self.advance.as_ref().map_or(0, |a| a.healing());
            let shortcut = self.deck.lead_shortcut(px);
            let base = json_frame(seq, live, c.width, 0, 0, stroke);
            let badge = if live.valid() && stroke >= 74 {
                Badge::read(px, *c)
            } else {
                None
            };
            let effect = self.effect.observe(badge, step == 4);
            return Some(format!(
                r#"{{{base},"change":{shifts:?},"effect":{effect},"shortcut":{shortcut},"front":{front:?},"screened":{screened},"lanes":{lanes:?},"heal":{heal},"alternate":{alternate}}}"#
            ));
        }
        if !matches!(step, 1 | 2) {
            return None;
        }
        let start = Instant::now();
        let solo_card = if let Some(bound) = self.solo {
            let Some(card) = assault::single_troop(px).filter(|c| {
                c.x.abs_diff(bound.x) <= 2
                    && c.width.abs_diff(bound.width) <= 3
                    && distance(&field_portrait(px, *c), t) <= 25
            }) else {
                self.model = Observer::default();
                self.last_sites.clear();
                self.older_sites.clear();
                let base = json_frame(seq, Card::default(), 0, 0, 0, 0);
                return Some(format!(
                    r#"{{{base},"tracked":0,"estimates":0,"compared":0,"capacity":false,"issue":2}}"#
                ));
            };
            Some(card)
        } else {
            None
        };
        let (frame, rim) = self.model.read_frame(source, px)?;
        let (ruler, card, pitch, single) = if let Some(card) = solo_card {
            let left = card.x - card.width.div_ceil(2);
            let slot = [left as u16, (left + card.width) as u16];
            (None, card, card.width, Some(slot))
        } else {
            let ruler = strategy::ruler::Ruler::from_rails(&frame.rails);
            let pitch = ruler
                .as_ref()
                .map_or(0, |r| (usize::from(r.step_tenths) + 5) / 10);
            (ruler, locate(px, t, pitch, None), pitch, None)
        };
        let base = json_frame(
            seq,
            card,
            pitch,
            frame.rows as usize,
            frame.sites.len(),
            selection(px, card),
        );
        let near_rail = |r: &strategy::ruler::Ruler| {
            r.rails.iter().any(|&x| {
                let d = usize::from(x).abs_diff(card.x);
                d.abs_diff(pitch / 2) <= (pitch / 6).max(5)
            })
        };
        let supported = |e: &strategy::Evidence| {
            card.valid() && (single.is_some() || e.bar.as_ref().is_some_and(near_rail))
        };
        let (e, forecast) = self
            .model
            .forecast_inventory(&frame, single, |e| supported(e).then_some(stock));
        let deck = ruler
            .as_ref()
            .map(|r| wing::Deck::read(px, r, card, self.roster.unwrap_or(31)))
            .unwrap_or_default();
        let radius = if deck.flags() & 24 != 0 {
            wing::reach(&frame.edge, &mut self.last_radius)
        } else {
            self.last_radius = None;
            0
        };
        let previous = std::mem::replace(&mut self.last_deck, deck);
        let prior = std::mem::replace(&mut self.last_sites, frame.sites);
        // The fixed air formation assigns its own units. The optional
        // finite split runs last in the 12 ms forecast and may expire
        // even on a stable field. Do not make it an input to a different
        // formation. Require the complete shared observation either way.
        let deck = deck.confirm(&previous);
        let flags = deck.flags();
        let older = std::mem::replace(&mut self.older_sites, prior);
        let prior = &self.older_sites;
        let options = forecast.as_ref().and_then(|f| f.capacity.as_ref());
        let waiting = |issue: u8| {
            format!(
                r#"{{{base},"tracked":{},"estimates":{},"compared":{},"capacity":{},"issue":{issue}}}"#,
                e.tracked,
                e.estimates(),
                e.compared(),
                options.is_some()
            )
        };
        let result = if e.phase != strategy::Phase::Estimates || e.compared() == 0 {
            Err(1)
        } else if !supported(&e) {
            Err(2)
        } else if (flags == 31 && stock == line::STOCK) || (deck.wide_line() && stock == 8) {
            line::plan(stock, &self.last_sites, prior, &older, e.overlay()).ok_or(3)
        } else if let Some(cap) = options {
            assign(&self.last_sites, prior, &e, cap)
                .map(|mut entries| {
                    if flags & 7 == 7 && stock >= 8 {
                        wing::funnel(&mut entries, &self.last_sites, prior);
                    }
                    (entries, line::Opening::default())
                })
                .ok_or(3)
        } else {
            Err(4)
        };
        let (entries, open) = match result {
            Ok(plan) => plan,
            Err(issue) => {
                self.review = EntryReview::default();
                return Some(waiting(issue));
            }
        };
        let main = entries.first()?.point;
        if step == 2
            && (self.roster.is_some()
                || open.ends.is_some()
                || self.review.recent.back().is_some_and(|p| p.1.is_some()))
            && !self
                .review
                .confirms(source.stamp, &main, deck.has_heroes(), open.ends)
        {
            self.review = EntryReview::default();
            return Some(waiting(5));
        }
        let votes = self
            .review
            .observe(source.stamp, main, deck.has_heroes(), open.ends);
        if step == 2 {
            if flags & 7 == 7 {
                let mut advance = wing::Advance::new(px, &entries, radius);
                advance.line = open.ends.is_some();
                self.advance = Some(advance);
            }
            self.deck = deck;
        }
        let routes: Vec<_> = entries
            .iter()
            .map(|p| [p.point[0], p.point[1], p.units])
            .collect();
        let choice = wing::timing(&self.history, flags, stock, entries.len());
        let map = diagram(&e, rim, &self.last_sites, &entries);
        let us = start.elapsed().as_micros().max(1);
        if us + u128::from(source.age) > 500_000 || e.compared() == 0 {
            return None;
        }
        if step == 2 {
            let windows = entries.iter().map(|e| Motion::new(px, &e.point)).collect();
            self.sealed = Some((card, windows));
        }
        Some(format!(
            r#"{{{base},"plan":{routes:?},"votes":{votes:?},"deck":{flags},"heroes":{},"radius":{radius},"choice":{choice:?},"reserve":0,"drops":{:?},"widths":[{},{}],"compared":{},"us":{us},"map":{map:?}}}"#,
            deck.has_heroes(),
            open.drops,
            open.points,
            open.targets,
            e.compared()
        ))
    }
}

// On a UTF-8 console, .NET Framework can flush a preamble to redirected
// stdin before the caller obtains StandardInput.BaseStream. It belongs to
// the pipe, never to an individual frame. No valid step starts with 0xef.
fn read_header(input: &mut impl Read, first: bool) -> io::Result<Option<[u8; 28]>> {
    let mut h = [0; 28];
    if input.read(&mut h[..1])? == 0 {
        return Ok(None);
    }
    if h[0] == 0xef {
        let mut tail = [0; 2];
        input.read_exact(&mut tail)?;
        if !first || tail != [0xbb, 0xbf] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        input.read_exact(&mut h[..1])?;
        if h[0] == 0xef {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    input.read_exact(&mut h[1..])?;
    Ok(Some(h))
}

#[test]
fn field_accepts_only_one_initial_transport_preamble() {
    let bom = &[0xef, 0xbb, 0xbf][..];
    let mut h = [0; 28];
    h[0] = 24;
    h[4] = 1;
    h[27] = 7;
    for prefix in [&[][..], bom] {
        let bytes = [prefix, &h, &h].concat();
        let mut pipe = bytes.as_slice();
        assert_eq!(read_header(&mut pipe, true).unwrap(), Some(h));
        assert_eq!(read_header(&mut pipe, false).unwrap(), Some(h));
        assert_eq!(read_header(&mut pipe, false).unwrap(), None);
    }
    for prefix in [bom, &[0xef], &[0xef, 0xbb], &[0xef, 0xbb, 0xba]] {
        assert!(read_header(&mut &*prefix, true).is_err());
    }
    assert!(read_header(&mut [bom, bom, &h].concat().as_slice(), true).is_err());
    assert!(read_header(&mut [bom, &h].concat().as_slice(), false).is_err());
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut survey = Survey {
        history: std::env::var("REFLEX_GAME_X_AIR").unwrap_or_default(),
        ..Survey::default()
    };
    let mut frame = vec![0u8; BYTES];
    for index in 0..1800 {
        let Some(h) = read_header(&mut input, index == 0)? else {
            return Ok(());
        };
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
